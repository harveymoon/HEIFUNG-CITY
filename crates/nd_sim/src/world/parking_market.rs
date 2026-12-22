//! [r18-parking] The World side of the parking market (`crate::parking_market`):
//! noting where drivers could not park near where they went, the daily
//! roll, businesses and landlords buying the plot behind (or beside) them
//! for a car park of their own, and how car-light each neighbourhood is.
//!
//! Hooks elsewhere (one line each): `cars/parking_hunt.rs` (`finish_park`)
//! notes each car parked; `develop.rs` runs [`World::daily_parking_market`]
//! at midnight and opens lots on the demand (`world/parking.rs`,
//! `maybe_open_parking`); arriving cars use a building's own car park
//! (`own_space_at`); `trips/travel.rs` and `trips/household.rs` weigh the
//! car-light neighbourhoods.
//!
//! Deterministic: no draws from the world's stream; picks by score with
//! ties to the lower id.

use super::*;
use crate::hash::mix;
use crate::parking_market::{light_cell_of, AlleyTrial, Verdict, LIGHT_CELL};
use crate::vehicle::{ParkKind, ParkSpot};

/// A driver who parked further than this from where they were going missed.
pub const MISS_WALK: f32 = 180.0;
/// Misses a day (smoothed) at one building before it buys a car park.
pub const BACK_LOT_MISSES: f32 = 2.0;
/// Car parks bought across the town in a day, at most.
pub const BACK_LOTS_PER_DAY: usize = 4;
/// [r19-fix4] (NR3) Buildings that may look for a back lot in a night, at
/// most (each look scans the plots round it), whether or not they buy.
pub const BACK_LOT_LOOKS_PER_NIGHT: usize = 16;
/// [r19-fix4] (NR3) Alleys tried in a night, at most: each trial is a
/// rebuild of a copy of the whole city (`alley_fits`). A building whose alley waits
/// keeps its misses and tries another night.
pub const ALLEY_TRIALS_PER_NIGHT: usize = 1;
/// A plot smaller than this makes no car park, m².
pub const BACK_LOT_MIN_AREA: f32 = 120.0;
/// What a business pays to pave a space.
pub const PAVE_PER_SPACE: f32 = 12.0;
/// A neighbourhood at least this car-light gets no new car parks of
/// businesses (people there walk, ride and take transit).
pub const LIGHT_NO_CAR_PARKS: f32 = 0.6;

/// [r33-play] The minute of the day the parking market buys its back lots
/// (`World::buy_back_lots`): in the quiet of the night, clear of midnight's
/// work and of the hourly jobs.
pub const BACK_LOTS_MINUTE: u64 = 3 * 60 + 46;
/// [r38-load] When the night's alley trial, begun at [`BACK_LOTS_MINUTE`], is
/// read: time enough at any speed for its thread to be done (most of a
/// second on a city of 27,000), so the tick does not wait.
pub const ALLEY_MINUTE: u64 = 4 * 60 + 8;

impl World {
    /// [r18-parking] A car just parked at `spot` (`tries` rounds of the
    /// block): if it is squeezed in or further than [`MISS_WALK`] from where
    /// its driver was going, the parking there fell short.
    pub(in crate::world) fn note_parked(&mut self, driver: CitizenId, spot: &ParkSpot, tries: u8) {
        let to = match self.citizens.get(driver).map(|c| &c.activity) {
            Some(Activity::Driving { to: Some(b), .. }) => *b,
            _ => return,
        };
        if spot.building.is_some_and(|b| self.vehicles.market.is_private(b)) {
            self.vehicles.market.stats.back_lot_parked_today += 1;
        }
        let Some(door) = self.building_entrance(to) else { return };
        let far = spot.pos.distance(door) > MISS_WALK;
        let weight = if spot.kind == ParkKind::Overflow || far {
            1.0
        } else if tries >= 2 {
            0.3
        } else {
            return;
        };
        self.vehicles.market.note_miss(door, Some(to), weight);
    }

    /// [r18-parking] Where a driver going to `b` parks without a hunt: a
    /// space of the building's own, else of the car park it keeps on the
    /// plot behind. The building whose space it is. [r39-cars] A business
    /// renting a unit (a mall's shop, an office in a tower, a terminal's
    /// cafe) has none of its own: its customers and staff park where the
    /// rest of the building's do, at its host's, else in a car park the
    /// business bought itself. [r40-parking] `for_home`: the driver lives
    /// there; anyone else leaves the residents their share
    /// (`kept_for_residents`).
    pub(in crate::world) fn own_space_at(&self, b: BuildingId, for_home: bool) -> Option<BuildingId> {
        let host = self.host_of(b);
        let keep = if for_home { 0 } else { self.kept_for_residents(host) };
        if self.buildings.get(host).is_some_and(|x| !x.is_parking() && x.parking_free() > keep) {
            return Some(host);
        }
        let room = |of: BuildingId| self.vehicles.market.car_park_of(of).filter(|p| self.buildings.get(*p).is_some_and(|x| x.operating() && x.parking_free() > 0));
        room(b).or_else(|| if host != b { room(host) } else { None })
    }

    /// [r40-parking] The spaces of an apartment building with shops or
    /// offices that its residents keep: the homes' share of its spaces (its
    /// spaces come from its homes and its jobs, `recompute_capacity`), held
    /// free of shoppers and staff, the main business's and the tenants'
    /// alike. In round 39 shoppers took them (big82: 192 -> 170 residents
    /// parked at home at midnight). 0 in a building with no homes.
    pub(in crate::world) fn kept_for_residents(&self, host: BuildingId) -> u16 {
        let Some(x) = self.buildings.get(host) else { return 0 };
        if x.homes == 0 {
            return 0;
        }
        // (`jobs` counts every floor's, the rented units' too.)
        let all = x.homes as u32 + x.jobs as u32;
        ((x.parking_capacity as u32 * x.homes as u32).div_ceil(all)) as u16
    }

    /// [r18-parking] A space in a building's own car park: on its plot (the
    /// car stands in the bays, not at the street).
    pub(in crate::world) fn car_park_spot(&self, kind: ParkKind, p: BuildingId) -> Option<ParkSpot> {
        let mut s = self.building_spot(kind, p)?;
        if let Some(l) = self.building_lot(p) {
            s.pos = l.center;
        }
        Some(s)
    }

    /// [r18-parking] Midnight: the day's misses into the demand, car parks
    /// that are gone forgotten, buildings short of parking buy the plot
    /// behind them, and the car-light map worked out again.
    pub(super) fn daily_parking_market(&mut self) {
        self.vehicles.market.roll_day();
        let buildings = &self.buildings;
        self.vehicles.market.serves.retain(|p, o| buildings.get(*p).is_some_and(|x| x.is_parking()) && buildings.contains_key(*o));
        self.vehicles.market.missed_at.retain(|b, _| buildings.contains_key(*b));
        // [r33-play] The back lots are bought at `BACK_LOTS_MINUTE`, not here.
        self.vehicles.market.light = None;
        crate::prof!("pm.car_light", self.refresh_car_light());
    }

    /// [r18-parking] Buildings whose visitors, staff or residents keep
    /// failing to park near them (`missed_at`), with none of their own or
    /// too few, buy an empty plot touching theirs (the backland behind
    /// first) and make it their car park; [`BACK_LOTS_PER_DAY`] at most.
    /// [r33-play] Run at [`BACK_LOTS_MINUTE`] (from the day's misses rolled at
    /// midnight): on a night with an alley trial it was ~600 ms of DC2's
    /// 1.3 s midnight tick, on top of the rest of the day's work.
    /// [r38-load] An alley trial runs on a thread of its own from here, and
    /// is answered at [`ALLEY_MINUTE`] (`end_alley_trial`).
    pub(super) fn buy_back_lots(&mut self) {
        let mut want: Vec<(BuildingId, f32)> = self.vehicles.market.missed_at.iter().filter(|(_, m)| **m >= BACK_LOT_MISSES).map(|(b, m)| (*b, *m)).collect();
        want.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut bought = 0;
        // [r19-fix4] (NR3) Failed tries count too: a night once ran a trial
        // alley (a copy of the city) for every building wanting one.
        let mut budget = BackLotBudget { looks: BACK_LOT_LOOKS_PER_NIGHT, alleys: AlleyBudget::Tonight(ALLEY_TRIALS_PER_NIGHT) };
        for (bid, _) in want {
            if bought >= BACK_LOTS_PER_DAY || budget.looks == 0 {
                break;
            }
            if self.buy_back_lot_within(bid, &mut budget).is_some() {
                bought += 1;
            }
        }
    }

    /// [r38-load] The night's alley trial answered: if it fits (and the
    /// ground about it lies as it did), it is cut and the car park bought; if
    /// not, the misses build up again first.
    pub(super) fn end_alley_trial(&mut self) {
        let Some(t) = self.vehicles.market.trial.take() else { return };
        if !t.fits.wait() {
            self.vehicles.market.stats.alleys_refused_total += 1;
            self.vehicles.market.missed_at.remove(&t.owner);
            return;
        }
        self.buy_back_lot_within(t.owner, &mut BackLotBudget { looks: 1, alleys: AlleyBudget::Tried(t) });
    }

    /// [r38-load] How the ground about `at` lies: every plot near by, its
    /// outline and what stands on it, and the city's plan.
    fn ground_about(&self, at: Vec2) -> u64 {
        // [r42-density] The plan by the drawings in it: its version moves
        // with every load, and a trial that fits was thrown away after one.
        let mut h = self.master.gestures.keys().fold(self.roads.alive_segments().count() as u64, |h, g| mix(h, g.0 as u64));
        for (id, l) in self.lots.iter().filter(|(_, l)| l.center.distance(at) < 250.0) {
            h = mix(h, slotmap::Key::data(&id).as_ffi());
            h = mix(h, l.building.map_or(0, |b| slotmap::Key::data(&b).as_ffi()));
            for p in &l.polygon {
                h = mix(h, (p.x.to_bits() as u64) << 32 | p.y.to_bits() as u64);
            }
        }
        h
    }

    /// [r18-parking] The plot `bid` would make its car park: touching its
    /// plot(s), clear to build on (backland too), not a park or the city's,
    /// big enough; empty, or (Harvey: "they can buy adjacent plots of land
    /// around them to turn into parking lots") holding a low building that
    /// is no home and the market may buy. Empty first, the plot behind (no
    /// street of its own) first among those, then the larger.
    pub fn back_lot_for(&self, bid: BuildingId) -> Option<LotId> {
        let b = self.buildings.get(bid)?;
        let ours: Vec<&Lot> = b.plot.lots(b.lot).iter().filter_map(|l| self.lots.get(*l)).collect();
        let home = ours.first()?;
        let mut cands: Vec<(bool, bool, f32, LotId)> = self
            .lots
            .iter()
            // [r19-midnight] The cheap tests first (near, big enough,
            // touching), the costly ones only for those: 16 looks a night
            // over every lot were ~110 ms of Harvey's day-82 midnight.
            .filter(|(_, l)| l.center.distance(home.center) < 150.0 && l.area() >= BACK_LOT_MIN_AREA)
            .filter(|(_, l)| ours.iter().any(|m| crate::estate::lots_touch(m, l)))
            .filter(|(id, l)| self.plot_for_car_park(bid, l.building) && !matches!(l.land_use, LandUse::Park | LandUse::Civic) && self.site_clear(*id, SiteRule::ANY) && !self.under_a_deck(*id))
            // A plot behind only with a way for an alley to it.
            .filter(|(id, l)| !l.landlocked || self.alley_way(bid, *id).is_some())
            .map(|(id, l)| (l.building.is_some(), !l.landlocked, -l.area(), id))
            .collect();
        cands.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2)).then(a.3.cmp(&b.3)));
        cands.first().map(|c| c.3)
    }

    /// [r18-parking] May `bid` take a plot holding `on` for its car park:
    /// empty, or a low building (at most [`ALLEY_MAX_FLOORS_BOUGHT`]
    /// floors) that is no home, no car park, not its own owner's, and the
    /// market may buy.
    fn plot_for_car_park(&self, bid: BuildingId, on: Option<BuildingId>) -> bool {
        let Some(o) = on else { return true };
        let Some(x) = self.buildings.get(o) else { return false };
        let owner = self.buildings.get(bid).and_then(|b| b.plot.owner);
        o != bid && self.neighbour_building_ok(o, &super::estate::PlotBar { max_floors: ALLEY_MAX_FLOORS_BOUGHT, not_owner: owner, ..super::estate::PlotBar::ANY }) && self.simple_plot(o) && x.homes == 0 && !x.is_parking()
    }

    /// [r37-econ] (audit item 50) Has `bid` a car park of its own already:
    /// a plot bought next door and paved (r18, a parking building of its
    /// own) or a back plot paved as its car park (r26, `BackUse::CarPark`)?
    /// Neither buyer takes a second one of the other kind.
    pub fn has_own_car_park(&self, bid: BuildingId) -> bool {
        self.vehicles.market.car_park_of(bid).is_some() || self.estate.backlots.values().any(|r| r.by == bid && r.use_ == crate::estate::BackUse::CarPark)
    }

    /// [r18-parking] Does `bid` want (and may it have) a car park of its
    /// own? An ordinary building that stands and trades, reached by car,
    /// with no car park yet, out of a car-light neighbourhood.
    fn may_buy_back_lot(&self, bid: BuildingId) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        if !b.operating() || b.is_special() || b.is_parking() || b.is_derelict() || b.land_use == LandUse::Park {
            return false;
        }
        if b.business().is_some_and(|z| z.closed) || (b.business().is_none() && b.homes == 0) {
            return false;
        }
        if self.has_own_car_park(bid) {
            return false;
        }
        let Some(l) = self.lots.get(b.lot) else { return false };
        l.car_segment.is_some() && self.car_light_at(l.center) < LIGHT_NO_CAR_PARKS
    }

    /// [r18-parking] `bid` buys its back lot and paves it: a car park of its
    /// own (a parking business of no staff that charges nothing, kept for
    /// the building's visitors, staff and residents). A business pays the
    /// deposit on the land and the paving from its till (the bank lends the
    /// rest, as for any plot it buys); a landlord's from out of town. When
    /// the plot has no street, an alley is cut to it (`cut_alley`).
    pub fn buy_back_lot(&mut self, bid: BuildingId) -> Option<BuildingId> {
        self.buy_back_lot_within(bid, &mut BackLotBudget { looks: usize::MAX, alleys: AlleyBudget::Now })
    }

    /// [r19-fix4] (NR3) [`World::buy_back_lot`] within the night's
    /// `budget` of looks and alley trials.
    fn buy_back_lot_within(&mut self, bid: BuildingId, budget: &mut BackLotBudget) -> Option<BuildingId> {
        if !self.may_buy_back_lot(bid) {
            return None;
        }
        budget.looks = budget.looks.saturating_sub(1);
        let mut lot_id = crate::prof!("pm.back_lot_for", self.back_lot_for(bid))?;
        if crate::parking_layout::surface_capacity(&self.lots[lot_id]) < 4 {
            return None;
        }
        let has_till = self.business_account(bid).is_some();
        let cost = (self.plot_price(lot_id) * super::land_assembly::LAND_DEPOSIT) as f32 + crate::parking_layout::surface_capacity(&self.lots[lot_id]) as f32 * PAVE_PER_SPACE;
        let alley = if self.lots[lot_id].landlocked { self.alley_way(bid, lot_id).map_or(0.0, |w| self.alley_cost(w)) } else { 0.0 };
        if has_till && self.buildings[bid].business().map_or(0.0, |z| z.money) < cost + alley + 200.0 {
            return None;
        }
        // The plot behind has no street: the alley first (the ground is
        // re-cut along it), then the car park on what the plot became.
        let landlocked = self.lots[lot_id].landlocked;
        if landlocked {
            let at = self.lots[lot_id].center;
            let about = self.ground_about(at);
            let cut = match &mut budget.alleys {
                // [r19-fix4] (NR3) No trials left tonight: another night (the
                // misses kept).
                AlleyBudget::Tonight(0) => return None,
                AlleyBudget::Tonight(n) => {
                    let Some((way, line)) = self.alley_line(bid, lot_id) else {
                        // No way to lay one: as an alley that does not fit,
                        // and the night's trial is left for the next buyer.
                        self.vehicles.market.missed_at.remove(&bid);
                        return None;
                    };
                    *n -= 1;
                    let copy = crate::prof!("alley.keep", self.exact_copy());
                    let tried = line.clone();
                    let fits = Verdict::ask(move || copy.alley_fits(bid, lot_id, way, &tried));
                    self.vehicles.market.trial = Some(AlleyTrial { owner: bid, line, about, fits });
                    return None;
                }
                // The ground moved since: another night.
                AlleyBudget::Tried(t) if t.about != about || self.alley_line(bid, lot_id).is_none_or(|(_, line)| line != t.line) => return None,
                AlleyBudget::Tried(_) => self.cut_tried_alley(bid, lot_id),
                AlleyBudget::Now => self.cut_alley(bid, lot_id),
            };
            if !cut || !self.buildings.contains_key(bid) {
                // Not again tomorrow (each try is a trial rebuild): the
                // misses build up again first.
                self.vehicles.market.missed_at.remove(&bid);
                return None;
            }
            lot_id = self.recut_car_park_lot(at)?;
        }
        let spaces = crate::parking_layout::surface_capacity(&self.lots[lot_id]);
        if spaces < 4 {
            return None;
        }
        if has_till {
            self.transfer(Account::Business(bid), Account::Outside, cost, Kind::PropertySale);
        }
        // What stood there is bought out and cleared.
        if let Some(old) = self.lots[lot_id].building {
            let by = self.buildings[bid].name.clone();
            self.pack_business(old, &format!("{by}'s new car park"));
            self.buy_out(old, lot_id, None, &format!("Sold up to {by}: they wanted the plot for a car park."));
            self.tag_demolition(old, crate::buildings::DemolitionReason::CityTakeover);
            if self.buildings.get(old).is_some_and(|x| x.demolition.is_some()) {
                self.finish_demolition(old);
            }
            if self.lots.get(lot_id).is_some_and(|l| l.building.is_some()) {
                return None;
            }
            self.vehicles.market.stats.plots_bought_out_total += 1;
        }
        let name = format!("{} car park", self.buildings[bid].name);
        let owner = self.buildings[bid].plot.owner;
        let tier = self.buildings[bid].tier.min(Tier::Mid);
        let land_use = self.buildings[bid].land_use;
        let park = self.place_special(lot_id, name.clone(), 0, spaces, |b| {
            b.tier = tier;
            b.floors = 0;
            b.put_business(Some(Business::new(BusinessKind::Parking, 0)));
            b.parking_price = 0.0;
            b.land_use = if matches!(land_use, LandUse::Residential | LandUse::Commercial | LandUse::Industrial | LandUse::Entertainment) { land_use } else { LandUse::Commercial };
            b.plot.owner = owner;
        });
        self.vehicles.market.serves.insert(park, bid);
        self.vehicles.market.missed_at.remove(&bid);
        self.vehicles.market.stats.back_lots_total += 1;
        let tick = self.clock.tick;
        let pos = self.lots[lot_id].center;
        let what = if landlocked { "the plot behind, with an alley to it," } else { "the plot next door" };
        self.social.push_news(tick, format!("🅿 {} bought {what} for a car park of its own ({spaces} spaces).", self.buildings[bid].name), pos, None);
        let by = self.buildings[bid].name.clone();
        if let Some(z) = self.buildings[park].business_mut() {
            z.origin = Some(format!("Bought by {by} for its own people: they kept circling for a space."));
        }
        Some(park)
    }

    /// [r18-parking] How car-light the neighbourhood of `p` is, 0 to 1.
    pub fn car_light_at(&self, p: Vec2) -> f32 {
        // Worked out at midnight and on the hour after a load
        // (`refresh_car_light`); never here, in the hot path.
        self.vehicles.market.light.as_ref().and_then(|(_, m)| m.get(&light_cell_of(p)).copied()).unwrap_or(0.0)
    }

    /// [r18-parking] Work the car-light map out again if it is stale.
    pub(super) fn refresh_car_light(&mut self) {
        let day = self.clock.day();
        if self.vehicles.market.light.as_ref().is_some_and(|(d, _)| *d == day) {
            return;
        }
        let m = self.car_light_map();
        self.vehicles.market.light = Some((day, m));
    }

    /// [r18-parking] Each neighbourhood's car-lightness (Harvey: "in some
    /// designed places I might make a more bike friendly town that doesnt
    /// have a lot of car parks, (for example many paths in its design) then
    /// citizens in that area may just priortize using transit or bike"):
    /// the paths laid there (metres of path per hectare, over the cell and
    /// its neighbours), transit within a walk (bus stops, metro and rail
    /// stations), and how few spaces there are for its homes (home spaces,
    /// lots and legal kerbs per home). Paths are the design: with none it is
    /// at most a quarter car-light, however short of parking.
    pub fn car_light_map(&self) -> std::collections::BTreeMap<(i32, i32), f32> {
        use std::collections::BTreeMap;
        let mut path_m: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        for (_, s) in self.roads.alive_segments() {
            if s.kind != RoadKind::Path {
                continue;
            }
            let (a, b) = (self.roads.node(s.a).pos, self.roads.node(s.b).pos);
            *path_m.entry(light_cell_of((a + b) * 0.5)).or_default() += a.distance(b);
        }
        let mut transit: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        for r in self.transit.routes.values() {
            for st in &r.stops {
                *transit.entry(light_cell_of(st.pos)).or_default() += 0.5;
            }
        }
        let mut homes: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        let mut spaces: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        for (id, b) in self.buildings.iter() {
            let Some(l) = self.lots.get(b.lot) else { continue };
            let k = light_cell_of(l.center);
            if b.metro || self.stations.contains(&id) {
                *transit.entry(k).or_default() += 2.0;
            }
            if b.homes > 0 {
                *homes.entry(k).or_default() += b.homes as f32;
            }
            if b.is_parking() || b.homes > 0 {
                *spaces.entry(k).or_default() += b.parking_capacity as f32;
            }
        }
        for (sid, s) in self.roads.alive_segments() {
            let n = self.kerb_slots(sid) as f32 * ((s.lanes_fwd > 0) as u8 + (s.lanes_bwd > 0) as u8) as f32;
            if n > 0.0 {
                let (a, b) = (self.roads.node(s.a).pos, self.roads.node(s.b).pos);
                *spaces.entry(light_cell_of((a + b) * 0.5)).or_default() += n;
            }
        }
        let hectares = LIGHT_CELL * LIGHT_CELL / 10_000.0;
        let around = |m: &BTreeMap<(i32, i32), f32>, k: (i32, i32)| -> f32 {
            let mut t = 0.0;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let w = if dx == 0 && dy == 0 { 1.0 } else { 0.25 };
                    t += m.get(&(k.0 + dx, k.1 + dy)).copied().unwrap_or(0.0) * w;
                }
            }
            t / 3.0
        };
        let mut out = BTreeMap::new();
        for (&k, &h) in &homes {
            if h < 10.0 {
                continue;
            }
            // 60 m of path a hectare (a path every block or so) is a lot.
            let paths = (around(&path_m, k) / hectares / LIGHT_PATHS_PER_HA).clamp(0.0, 1.0);
            let transit_near = (around(&transit, k) / 2.0).clamp(0.0, 1.0);
            // Half a space a home or more is plenty.
            let scarce = 1.0 - (spaces.get(&k).copied().unwrap_or(0.0) / h / 0.5).clamp(0.0, 1.0);
            let light = paths * (0.55 + 0.25 * transit_near + 0.2 * scarce) + (1.0 - paths) * 0.25 * scarce * transit_near;
            if light > 0.02 {
                out.insert(k, light.clamp(0.0, 1.0));
            }
        }
        out
    }
}

/// [r18-parking] Metres of path per hectare (around a neighbourhood) that
/// count as all the paths it could have.
pub const LIGHT_PATHS_PER_HA: f32 = 60.0;

/// [r18-parking] The owner's plot keeps at least this much frontage beside
/// its alley, m (an alley's ground is a one-lane-each-way street and its
/// pavement, about 17 m: only a wide plot can give it; a narrower one buys
/// the plot next door for it instead).
pub const ALLEY_MIN_BUILDING: f32 = 16.0;
/// How far into the plot behind the alley runs, m (to its middle at most):
/// far enough that the plot is re-cut as ground fronting it.
pub const ALLEY_INTO_PLOT: f32 = 30.0;
/// A building next door bought out for an alley has at most this many
/// floors (a shed, a shop, a two-storey works), and is no home.
pub const ALLEY_MAX_FLOORS_BOUGHT: u8 = 2;

/// [r18-parking] Where an alley to the plot behind runs: inside the
/// owner's own wide plot, or across the plot next door, bought for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlleyWay {
    /// Along the inside of the owner's side (front corner, back corner,
    /// inward direction).
    Own(Vec2, Vec2, Vec2),
    /// Down the middle of the plot next door (bought, cleared).
    NextDoor(LotId),
}

impl World {
    /// [r18-parking] How an alley from `owner`'s street can reach `plot`
    /// behind it, if at all: its own plot if wide enough, else the
    /// cheapest plot next door that also touches `plot` and is empty or
    /// holds a low building that is no home and the market may buy.
    pub fn alley_way(&self, owner: BuildingId, plot: LotId) -> Option<AlleyWay> {
        let fl = self.building_lot(owner)?;
        fl.car_segment.filter(|s| self.roads.try_segment(*s).is_some_and(|g| g.is_street() && !g.is_highway()))?;
        let p = self.lots.get(plot)?;
        if self.alley_room(owner) {
            let c = fl.corners;
            let sides = [(c[0], c[3], (c[1] - c[0]).normalize_or_zero()), (c[1], c[2], (c[0] - c[1]).normalize_or_zero())];
            let mid = |s: &(Vec2, Vec2, Vec2)| s.0.lerp(s.1, 0.5);
            let side = if mid(&sides[0]).distance(p.center) <= mid(&sides[1]).distance(p.center) { sides[0] } else { sides[1] };
            return Some(AlleyWay::Own(side.0, side.1, side.2));
        }
        let owner_lot = self.buildings.get(owner)?.lot;
        let mut cands: Vec<(f64, LotId)> = self
            .lots
            .iter()
            .filter(|(id, l)| *id != owner_lot && *id != plot && !l.landlocked && l.car_segment.is_some_and(|s| self.roads.try_segment(s).is_some_and(|g| g.is_street() && !g.is_highway())))
            .filter(|(_, l)| l.center.distance(fl.center) < 80.0 && crate::estate::lots_touch(fl, l) && crate::estate::lots_touch(p, l))
            .filter(|(_, l)| l.corners[0].distance(l.corners[1]) >= alley_inset() * 2.0 - 1.0)
            .filter(|(_, l)| self.plot_for_car_park(owner, l.building))
            .map(|(id, _)| (self.plot_price(id), id))
            .collect();
        cands.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        cands.first().map(|c| AlleyWay::NextDoor(c.1))
    }

    /// [r18-parking] What cutting the alley costs the owner: the plot next
    /// door's deposit (its price, the bank lending the rest).
    pub fn alley_cost(&self, way: AlleyWay) -> f32 {
        match way {
            AlleyWay::Own(..) => 0.0,
            AlleyWay::NextDoor(l) => {
                (self.plot_price(l) * super::land_assembly::LAND_DEPOSIT) as f32
            }
        }
    }

    /// [r18-parking] Cut an alley from `owner`'s street to `plot` behind it
    /// (which has no street): a one-lane-each-way street along the inside of
    /// the owner's plot when it is wide enough, else down the middle of the
    /// plot next door, bought for it (what stood there is bought out and
    /// pulled down); into the plot a little way, so the plot fronts it. A
    /// real road: cars route on it. Built as a road gesture (the plan holds
    /// it, as if the player had drawn it). The owner's plot may be re-cut
    /// along it; the owner stays. Tried first (`alley_fits`). False if it
    /// could not be built.
    pub(super) fn cut_alley(&mut self, owner: BuildingId, plot: LotId) -> bool {
        let Some((way, line)) = self.alley_line(owner, plot) else { return false };
        if !self.exact_copy().alley_fits(owner, plot, way, &line) {
            self.vehicles.market.stats.alleys_refused_total += 1;
            return false;
        }
        self.cut_tried_alley(owner, plot)
    }

    /// Where `owner`'s alley to `plot` runs, and its middle line.
    fn alley_line(&self, owner: BuildingId, plot: LotId) -> Option<(AlleyWay, Vec<Vec2>)> {
        let way = self.alley_way(owner, plot)?;
        let seg = self.building_lot(owner)?.car_segment?;
        let (to, poly) = self.lots.get(plot).map(|l| (l.center, &l.polygon))?;
        let (front, back, street) = match way {
            AlleyWay::Own(f, b, inward) => (f + inward * alley_inset(), b + inward * alley_inset(), seg),
            AlleyWay::NextDoor(n) => {
                let l = &self.lots[n];
                (l.front_edge[0].lerp(l.front_edge[1], 0.5), l.corners[2].lerp(l.corners[3], 0.5), l.car_segment.unwrap_or(seg))
            }
        };
        let (a, b) = self.roads.segment_points(street);
        let start = crate::geom::project_on_segment(front, a, b).1;
        // Into the plot a little way, so the plot fronts it.
        let edge = (0..poly.len()).map(|i| crate::geom::project_on_segment(back, poly[i], poly[(i + 1) % poly.len()]).1).min_by(|a, b| a.distance(back).total_cmp(&b.distance(back))).unwrap_or(back);
        let entry = edge + (to - edge).normalize_or_zero() * ALLEY_INTO_PLOT.min(edge.distance(to));
        Some((way, if back.distance(entry) > 6.0 { vec![start, back, entry] } else { vec![start, entry] }))
    }

    /// The trial of an alley, on a copy of the city (used up): a new street
    /// re-cuts the plots along both its sides, and an alley that would take
    /// anyone else's building (or set the owner rebuilding) is not cut. On
    /// Harvey's save the first alleys pulled whole blocks down.
    /// [r19-midnight] The plot next door is cleared and the alley laid only
    /// as far as the lots and buildings (`add_road_unchecked`, trial). The
    /// check is the project check's own (a structure of the city's taken is a
    /// building lost; a column with no room is a gap on the alley).
    fn alley_fits(mut self, owner: BuildingId, plot: LotId, way: AlleyWay, pts: &[Vec2]) -> bool {
        let to = self.lots[plot].center;
        let next_door = match way {
            AlleyWay::NextDoor(n) => self.lots[n].building,
            AlleyWay::Own(..) => None,
        };
        let gaps_before = self.pillar_gaps.clone();
        let outlines: HashMap<LotId, Vec<Vec2>> = self.lots.iter().map(|(id, l)| (id, l.polygon.clone())).collect();
        let standing: Vec<BuildingId> = self.buildings.iter().filter(|(id, b)| Some(*id) != next_door && b.demolition.is_none() && b.construction.is_none()).map(|(id, _)| id).collect();
        self.clear_for_alley(owner, way);
        self.vehicles.market.keep_through_works.insert(owner);
        crate::prof!("alley.trial", self.add_road_unchecked(pts, 1, 1, true));
        let gap = self.pillar_gaps.iter().any(|g| Self::gap_touches(g, &[pts]) && !gaps_before.iter().any(|o| o.a.distance(g.a) < 3.0 && o.b.distance(g.b) < 3.0));
        // [r25-keep] (PT30-13) Neighbours' lots are held through road works
        // now: an alley that would cut a strip off one is not cut either.
        let strip = self.lots.iter().any(|(id, l)| l.building.is_some_and(|b| Some(b) != next_door && !self.vehicles.market.keep_through_works.contains(&b)) && outlines.get(&id).is_some_and(|o| *o != l.polygon));
        let lost = gap || strip || standing.into_iter().any(|id| self.buildings.get(id).is_none_or(|x| x.demolition.is_some() || x.construction.is_some()));
        // And the plot, re-cut along the alley, must still hold a car park
        // (else the alley would lead to nothing).
        let fits = !lost && self.recut_car_park_lot(to).is_some_and(|l| crate::parking_layout::surface_capacity(&self.lots[l]) >= 4);
        drop_elsewhere(self);
        fits
    }

    /// Cut an alley its trial found to fit.
    fn cut_tried_alley(&mut self, owner: BuildingId, plot: LotId) -> bool {
        let Some((way, pts)) = self.alley_line(owner, plot) else { return false };
        // [r19-fix4] (NR7) Paid for only once the alley is built (below):
        // the road needs the plot clear first, but an owner whose alley
        // does not build pays nothing (the trial, run the same way, makes
        // that all but never happen).
        let cost = self.alley_cost(way);
        self.clear_for_alley(owner, way);
        let segs_before = self.roads.alive_segments().count();
        self.vehicles.market.keep_through_works.insert(owner);
        let gid = crate::prof!("alley.build", self.add_road_unchecked(&pts, 1, 1, false));
        self.vehicles.market.keep_through_works.clear();
        // Built: there are more ways than before.
        let built = self.roads.alive_segments().count() > segs_before;
        if built {
            self.vehicles.market.alleys.insert(gid.0, owner);
            self.vehicles.market.stats.alleys_total += 1;
            if matches!(way, AlleyWay::NextDoor(_)) && self.business_account(owner).is_some() {
                self.transfer(Account::Business(owner), Account::Outside, cost, Kind::PropertySale);
            }
        }
        built && self.buildings.contains_key(owner)
    }

    /// [r18-parking] The plot next door an alley runs over: bought, and what
    /// stood there pulled down (`cut_alley`, its trial the same).
    fn clear_for_alley(&mut self, owner: BuildingId, way: AlleyWay) {
        if let AlleyWay::NextDoor(n) = way {
            if let Some(old) = self.lots[n].building {
                let name = self.buildings[owner].name.clone();
                self.pack_business(old, &format!("{name}'s new alley"));
                self.buy_out(old, n, None, &format!("Sold up to {name}: they wanted the plot for an alley to their car park."));
                self.tag_demolition(old, crate::buildings::DemolitionReason::CityTakeover);
            }
        }
    }
}

/// [r19-midnight] Let a whole city copy go on a thread of its own (freeing
/// one is ~100 ms on Harvey's city); here if no thread can start. Freeing
/// memory changes nothing the sim reads, so this stays deterministic.
fn drop_elsewhere(w: World) {
    // On failure the closure, and the world in it, is dropped right here.
    let _ = std::thread::Builder::new().name("nd-drop-world".into()).spawn(move || drop(w));
}

/// [r19-fix4] (NR3) What a night's back-lot buying may still spend:
/// buildings that may look for a plot, and alley trials.
#[derive(Debug)]
pub(super) struct BackLotBudget {
    pub looks: usize,
    pub alleys: AlleyBudget,
}

/// [r38-load] How a buyer whose plot needs an alley gets it.
#[derive(Debug)]
pub(super) enum AlleyBudget {
    /// Tried off the tick, this many more tonight.
    Tonight(usize),
    /// This one has been tried, and fits.
    Tried(AlleyTrial),
    /// Tried and cut at once (asked for by hand).
    Now,
}

/// [r18-parking] Parking demand in a line, for the Demand window and the
/// pressures list (`World::parking_demand`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParkingDemand {
    /// 0 to 1: one full bar is a neighbourhood missing twice what opens a lot.
    pub strength: f32,
    /// Drivers yesterday who could not park near where they went.
    pub missed_yesterday: u32,
    /// Neighbourhoods missing enough to open a lot, and the worst's misses a day.
    pub hot_cells: usize,
    pub worst: f32,
    /// Paid spaces (parking businesses and the city's lots): used now and all.
    pub paid_used: u32,
    pub paid_capacity: u32,
    pub paid_lots: u32,
    /// Spaces buildings let to the public yesterday.
    pub let_yesterday: u32,
    pub lots_opened: u32,
    pub garages_opened: u32,
    pub back_lots: u32,
    pub alleys: u32,
}

impl World {
    /// [r18-parking] How much the town wants parking, and what it has.
    pub fn parking_demand(&self) -> ParkingDemand {
        let m = &self.vehicles.market;
        let hot = m.hot_cells(super::parking::PARKING_DEMAND_CELL);
        let worst = m.demand.values().copied().fold(0.0, f32::max);
        let (mut used, mut cap, mut n) = (0u32, 0u32, 0u32);
        for (id, b) in self.buildings.iter() {
            if b.is_parking() && b.operating() && !m.is_private(id) {
                used += b.parking_used as u32;
                cap += b.parking_capacity as u32;
                n += 1;
            }
        }
        ParkingDemand {
            strength: (worst / (super::parking::PARKING_DEMAND_CELL * 2.0)).clamp(0.0, 1.0),
            missed_yesterday: m.stats.missed_yesterday,
            hot_cells: hot.len(),
            worst,
            paid_used: used,
            paid_capacity: cap,
            paid_lots: n,
            let_yesterday: m.stats.let_yesterday,
            lots_opened: m.stats.lots_opened_total,
            garages_opened: m.stats.garages_opened_total,
            back_lots: m.stats.back_lots_total,
            alleys: m.stats.alleys_total,
        }
    }
}

impl World {
    /// [r18-parking] A building on one plot of its own: not over merged or
    /// pending plots, no arcology, tower or mall, nothing special.
    pub fn simple_plot(&self, bid: BuildingId) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        b.plot.extra_lots.is_empty() && b.plot.pending_lots.is_empty() && b.plot.megablock.is_none() && b.plot.tower.is_none() && !b.is_special() && !matches!(b.plot.form, Some(crate::estate::Form::Mall | crate::estate::Form::MegaMall | crate::estate::Form::MegaBlock | crate::estate::Form::Tower))
    }
}

/// [r18-parking] How far inside the owner's plot an alley's centre line
/// runs: its carriageway and pavement stay on the owner's ground.
pub fn alley_inset() -> f32 {
    crate::roads::WaySpec::street(1, 1).widths().corridor + 0.3
}

impl World {
    /// [r18-parking] Is `bid`'s plot wide enough for an alley beside its
    /// building (and reached from a street, not a highway)?
    pub fn alley_room(&self, bid: BuildingId) -> bool {
        // Never through a building over several plots (an arcology, a
        // tower's podium, a mall, a works spread over the plots round it):
        // the road works re-cut all of them, and on Harvey's save an alley
        // through an arcology's plot pulled its whole block down to rebuild.
        if !self.simple_plot(bid) {
            return false;
        }
        let Some(l) = self.building_lot(bid) else { return false };
        l.car_segment.is_some_and(|s| self.roads.try_segment(s).is_some_and(|g| g.is_street() && !g.is_highway())) && l.corners[0].distance(l.corners[1]) >= alley_inset() * 2.0 + ALLEY_MIN_BUILDING
    }
}

impl World {
    /// [r18-parking] The empty plot with a street that the plot behind
    /// became, at `at`, once an alley re-cut it: the biggest within 35 m.
    pub(super) fn recut_car_park_lot(&self, at: Vec2) -> Option<LotId> {
        self.lots
            .iter()
            .filter(|(_, l)| l.building.is_none() && l.car_segment.is_some() && (l.contains(at) || l.center.distance(at) < 35.0))
            .max_by(|a, b| crate::parking_layout::surface_capacity(a.1).cmp(&crate::parking_layout::surface_capacity(b.1)).then(b.1.center.distance(at).total_cmp(&a.1.center.distance(at))).then(b.0.cmp(&a.0)))
            .map(|(id, _)| id)
    }
}
