//! [r42-density] Podium towers on the `World` (`crate::podium`): which land
//! builds them and how high, whether the town would fill one, the site one
//! needs, and putting one up on empty plots or in place of low buildings.
//!
//! Expensive, busy land in a high-rise district goes to 30-60 floors at once.
//! (Every new building there was a walk-up or a mid-rise: the tier's 2-15
//! floors, then a step of the densifying developers', then another. A
//! 40-day Hong Kong stood 10-25 floors high on lawns.) What it is for
//! follows the town, not the zone's name alone: shop land where the offices
//! have floors to spare takes apartments over the shops, so a business district
//! has people living in it.
//!
//! No draws from the world's stream.

use super::*;
use crate::podium::{floors_for_score, score, MAX_LOTS, MAX_OLD_FLOORS, MIN_FLOORS, MIN_SITE_M2, WANT_SITE_M2};

/// A developer puts up apartments for the people the town will have when they
/// open: this many days of today's growth ...
const LOOK_AHEAD_DAYS: f32 = 10.0;
/// ... or, in a town that has stopped growing because its homes are full,
/// the people its open jobs and empty desks would bring; either way no more
/// than this share of the homes it has (2.5% a day over those days: a
/// spurt of growth is not taken for the next ten days') and this many (what
/// the town's builders take on at once) ...
const COMING_FOR_WORK: f32 = 0.25;
const COMING_MAX: f32 = 1500.0;
/// ... and this share of the homes standing empty, for people to move.
const SPARE_HOMES: f32 = 0.08;
/// Offices go up while the desks the town could still put in the offices it
/// has are under this share of its jobs.
const SPARE_DESKS: f32 = 0.25;
/// An empty home plot waits this many days for a tower, from the first
/// builder who came for it; then it takes the building any other plot would.
/// (It waited for good: on day 40 a new town's most expensive streets had
/// 116 plots standing empty for towers nobody would fill.)
pub(in crate::world) const TOWER_WAIT_DAYS: u64 = 10;
/// A podium is at least this wide and deep, m.
const MIN_SIDE: f32 = 16.0;

impl World {
    /// Floors land here builds in one go: a podium tower's height from the
    /// land's value, the district's architecture and the life on its street
    /// (`podium::score`), under every height limit and no higher than a town
    /// this size carries; `None` where the land builds no towers (cheap or
    /// quiet land, low looks, small towns, under a deck or by a mansion).
    pub fn tall_floors_at(&self, lot: LotId) -> Option<u8> {
        let l = self.lots.get(lot)?;
        if !matches!(l.land_use, LandUse::Residential | LandUse::Commercial) || !l.usable() || !l.car_access() {
            return None;
        }
        if !self.pressure_active() || (!self.skyline.always && self.citizens.len() < crate::towers::TOWER_MIN_POP) {
            return None;
        }
        let s = score(self.lot_value(lot), self.district_look_for(lot, l.land_use), self.land_density_at(l.center))?;
        let want = floors_for_score(s)?;
        if self.estate.in_nimby(l.center) || self.district_frozen(lot) || self.under_a_deck(lot) || self.lot_on_track(lot) {
            return None;
        }
        let limit = self.height_limit_at(lot).unwrap_or(f32::MAX).min(if self.skyline.always { crate::towers::TOWER_MAX_M } else { crate::towers::height_for_population(self.citizens.len()) });
        let cap = (limit / crate::towers::FLOOR_M[l.land_use.index()]).floor().clamp(0.0, 255.0) as u8;
        (cap >= MIN_FLOORS).then_some(want.min(cap))
    }

    /// Homes a developer would still put up: what the town's growth takes
    /// while they are built, or the work it has for more people than it can
    /// house, and a few standing empty, less the homes free and going up.
    pub fn homes_wanted(&self) -> f32 {
        let e = &self.economy;
        let per_home = if e.households > 0 { (e.population as f32 / e.households as f32).max(1.0) } else { 2.0 };
        let growth = e.growth_per_day.max(0.0) * e.population as f32 / per_home * LOOK_AHEAD_DAYS;
        let adults = if e.households > 0 { (e.working_age as f32 / e.households as f32).clamp(0.5, 3.0) } else { 1.3 };
        let work = (e.posts_room + e.jobs_free) as f32 - e.unemployed as f32;
        let coming = growth.max(work.max(0.0) / adults).min(COMING_FOR_WORK * e.homes_total as f32).min(COMING_MAX);
        coming + SPARE_HOMES * e.homes_total as f32 + e.unhoused as f32 / per_home - e.homes_open() as f32 - e.homes_building as f32
    }

    /// Would the town use another office tower: are the desks its offices
    /// could still put in few against its jobs?
    pub fn offices_wanted(&self) -> bool {
        let e = &self.economy;
        (e.posts_room + e.jobs_free) as f32 <= SPARE_DESKS * e.jobs_permanent as f32
    }

    /// What a tower on `lot` would be: offices where they are wanted, apartments
    /// over shops where homes are (on shop land too, but for ground the
    /// player set aside for offices); `None` while neither is.
    pub fn tower_use_at(&self, lot: LotId) -> Option<LandUse> {
        let lu = self.lots.get(lot)?.land_use;
        if lu == LandUse::Commercial && self.offices_wanted() {
            return Some(LandUse::Commercial);
        }
        if self.commercial_sub_set(lot) == Some(crate::commercial::CommercialSub::Offices) {
            return None;
        }
        (self.homes_wanted() > 0.0).then_some(LandUse::Residential)
    }

    /// The plots a podium tower on `primary` would stand on: the plots next
    /// door joined, empty first and then the cheapest, while they make one
    /// block; a building there is bought if it is low and nobody lives in
    /// it. `None` when the block stays too small or too narrow.
    pub fn podium_site(&self, primary: LotId) -> Option<Vec<LotId>> {
        let p = self.lots.get(primary)?;
        let tick = self.clock.tick;
        let owner = p.building.and_then(|b| self.buildings.get(b)).and_then(|b| b.plot.owner);
        let joins = |l: LotId| -> bool {
            if self.estate.rezoned.contains_key(&l) || self.district_frozen(l) {
                return false;
            }
            let Some(b) = self.lots.get(l).and_then(|x| x.building) else { return true };
            let Some(o) = self.buildings.get(b) else { return false };
            o.operating() && o.plot.form.is_none() && o.households.is_empty() && tick.saturating_sub(o.built_tick) >= 3 * 1440 && o.redev_offer.is_none() && o.notice_until.is_none() && !self.in_densify_deal(b)
        };
        let mut ours = vec![primary];
        let mut area = p.area();
        while ours.len() < MAX_LOTS && area < WANT_SITE_M2 {
            let next = self.plots_next_to(&ours, p.land_use, MAX_OLD_FLOORS, owner).into_iter().map(|(_, l)| l).filter(|l| joins(*l)).find(|l| {
                let others: Vec<&Lot> = ours.iter().skip(1).chain(std::iter::once(l)).filter_map(|i| self.lots.get(*i)).collect();
                merged_lot_within(p, &others, MERGE_HULL_SLACK).is_some()
            });
            let Some(l) = next else { break };
            area += self.lots[l].area();
            ours.push(l);
        }
        let others: Vec<&Lot> = ours.iter().skip(1).filter_map(|i| self.lots.get(*i)).collect();
        let whole = merged_lot_within(p, &others, MERGE_HULL_SLACK)?;
        (area >= MIN_SITE_M2 && whole.width() >= MIN_SIDE && whole.depth() >= MIN_SIDE).then_some(ours)
    }

    /// The podium tower `primary` would get today: its use, floors and
    /// plots; or why it gets none (the land, the town's need, what stands
    /// there, the site).
    pub fn podium_plan(&self, primary: LotId) -> Result<(LandUse, u8, Vec<LotId>), &'static str> {
        let want = self.tall_floors_at(primary).ok_or("not land for towers")?;
        let lu = self.tower_use_at(primary).ok_or("the town has homes and offices to spare")?;
        let old = self.lots.get(primary).and_then(|l| l.building).and_then(|b| self.buildings.get(b));
        if old.is_some_and(|b| !b.households.is_empty()) {
            return Err("people live there");
        }
        if old.is_some_and(|b| b.plot.form.is_some_and(|f| f != Form::Merged)) {
            return Err("a building of its own kind stands there");
        }
        let plots = self.podium_site(primary).ok_or("the plots next door cannot be had")?;
        let area: f32 = plots.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
        let floors = want.min(crate::towers::floors_for_plot(area, lu, true));
        if floors < MIN_FLOORS {
            return Err("the site is too small");
        }
        Ok((lu, floors, plots))
    }

    /// A builder comes for the empty home plot `lot`, on land for a tower
    /// the town would not fill yet: does the plot go on waiting for one?
    pub(in crate::world) fn waits_for_tower(&mut self, lot: LotId) -> bool {
        let day = self.clock.day();
        day < *self.estate.tower_waits.entry(lot).or_insert(day) + TOWER_WAIT_DAYS
    }

    /// Once a day: plots built on since, or gone, wait no more.
    pub(in crate::world) fn forget_tower_waits(&mut self) {
        let lots = &self.lots;
        self.estate.tower_waits.retain(|l, _| lots.get(*l).is_some_and(|x| x.building.is_none()));
    }

    /// What an empty plot on land for towers waits for, for its card.
    pub fn tower_note(&self, lot: LotId) -> Option<String> {
        let floors = self.tall_floors_at(lot).filter(|_| self.lots[lot].building.is_none())?;
        Some(match self.podium_plan(lot) {
            Ok((lu, floors, plots)) => format!("land for a tower: {floors} floors of {} over shops on {} plot{}, as soon as a developer takes it", if lu == LandUse::Commercial { "offices" } else { "apartments" }, plots.len(), if plots.len() == 1 { "" } else { "s" }),
            Err(why) => {
                let until = self.estate.tower_waits.get(&lot).map(|d| format!("; from day {} it takes an ordinary building", d + TOWER_WAIT_DAYS));
                format!("land for a tower of about {floors} floors: {why}{}", until.unwrap_or_default())
            }
        })
    }

    /// A developer puts a podium tower on `primary` and the plots around it:
    /// on empty ground, or in place of a building nobody lives in. `None`
    /// where [`World::podium_plan`] or the sums say no.
    pub fn raise_podium(&mut self, primary: LotId, rng: &mut SimRng) -> Option<BuildingId> {
        let (lu, floors, plots) = self.podium_plan(primary).ok()?;
        let old = self.lots[primary].building;
        let area: f32 = plots.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
        let value = self.lot_value(primary);
        let look = self.district_look_for(primary, lu);
        let mut tier = Tier::for_land_value(value);
        if lu == LandUse::Residential {
            tier = self.residential_tier(tier);
        }
        if let Some(l) = look {
            tier = self.look_tier_on(l, lu, tier, primary);
        }
        let rest = plots[1..].to_vec();
        // Every plot at its price against the tower.
        let price = self.plots_price(&plots);
        let mut b = Building::new(primary, lu, floors, tier, self.stream_seed(Stream::Estate), String::new(), self.clock.tick, value);
        b.plot.form = Some(Form::PodiumTower);
        b.plot.extra_lots = rest.clone();
        b.ground = area;
        b.recompute_capacity();
        // Not a tower whose apartments would stand empty.
        if lu == LandUse::Residential && b.homes as f32 > self.homes_wanted() + b.homes as f32 * 0.5 {
            return None;
        }
        if Self::worth_new(area, value, &b) < price * 1.2 {
            return None;
        }
        let dev = self.builder_for(primary, rng);
        let dev_name = self.estate.owners.get(dev).map(|o| o.name.clone()).unwrap_or_default();
        // Offices go by a firm's name, apartments by a building's.
        let name = if lu == LandUse::Commercial { names::business_name(BusinessKind::Office, rng.random()) } else { None }.unwrap_or_else(|| names::building_name(rng, LandUse::Residential));
        let memory = format!("{dev_name} bought the block for {name}, {floors} floors. We had to go.");
        let bid = match old {
            Some(bid) => {
                if self.buildings.get(bid).is_some_and(|b| b.business().is_some()) {
                    self.pack_business(bid, &format!("{dev_name}'s new tower"));
                }
                self.settle_sale_to(bid, Some(dev));
                // (Plots it was merged over already stay its own.)
                self.buildings[bid].plot.form = Some(Form::PodiumTower);
                self.redevelop_with(bid, tier, floors, value, memory.clone(), false);
                self.tag_demolition(bid, crate::buildings::DemolitionReason::Assembly);
                let b = &mut self.buildings[bid];
                b.land_use = lu;
                b.name = name.clone();
                bid
            }
            None => {
                b.plot.extra_lots.clear();
                b.name = name.clone();
                b.seed = self.fresh_seed();
                b.construction = Some(Construction::new(Construction::days_for(floors, tier)));
                b.recompute_capacity();
                let bid = self.buildings.insert(b);
                self.lots[primary].building = Some(bid);
                self.events.push(SimEvent::BuildingBuilt(bid));
                self.order_materials(bid);
                bid
            }
        };
        self.buildings[bid].look = look;
        self.buildings[bid].prime_site = true;
        self.take_plots_for(bid, &rest, &memory, crate::buildings::DemolitionReason::Assembly);
        self.measure_ground(bid);
        let office = lu == LandUse::Commercial;
        let posts = self.buildings[bid].planned_capacity().1;
        self.set_business(bid, office.then(|| Business::new(BusinessKind::Office, posts)));
        // Counted at once: the next developer today knows of it.
        self.economy.homes_building += self.buildings[bid].planned_capacity().0 as u32;
        self.economy.jobs_building += posts as u32;
        self.give_to(bid, dev, price);
        self.estate.stats.podium_towers_total += 1;
        self.estate.stats.assembled_lots_total += plots.len() as u32;
        let (tick, pos) = (self.clock.tick, self.lots[primary].center);
        let what = if office { "offices" } else { "apartments" };
        self.skyline.push_news(tick, format!("{dev_name} starts {name}: {floors} floors of {what} over shops on {} plots", plots.len()), pos, Some(bid));
        self.events.push(SimEvent::BuildingChanged(bid));
        self.events.push(SimEvent::LotsChanged);
        Some(bid)
    }

    /// The ground under `bid`, all its plots together, measured again
    /// (`Building::ground`: its floor area and its posts go by it).
    pub(in crate::world) fn measure_ground(&mut self, bid: BuildingId) {
        // [r46-estates] An estate's block goes by what its design covers.
        let m2 = match self.housing_of(bid) {
            Some((_, e, _)) if !e.design.plan.is_house() => e.design.storey_m2(),
            _ => self.plot_area(bid),
        };
        if let Some(b) = self.buildings.get_mut(bid).filter(|b| !b.is_tenant()) {
            b.ground = m2;
        }
    }

    /// Once a day: plots cut or joined since (a road through a corner, a
    /// parcel edited) change the floor area, and the posts with it.
    pub(in crate::world) fn measure_grounds(&mut self) {
        let ids: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| !b.is_special()).map(|(id, _)| id).collect();
        for bid in ids {
            let was = self.buildings[bid].ground;
            self.measure_ground(bid);
            let b = &mut self.buildings[bid];
            if (b.ground - was).abs() > 0.01 * was.max(1.0) && b.operating() && b.units.is_empty() {
                b.recompute_capacity();
            }
        }
    }
}

/// How many buildings around a scrap of ground, and how high on average,
/// make it a court inside a dense block.
const COURT_BUILDINGS: u32 = 5;
const COURT_FLOORS: f32 = 4.0;
/// They stand within this of its edge, m, and it is no bigger than this, m2.
const COURT_REACH: f32 = 36.0;
const COURT_MAX_M2: f32 = 9_000.0;

/// The buildings of a city by where they stand, for asking whether a piece
/// of ground lies in a dense block ([`World::dense_ground`]).
pub struct DenseGround {
    cells: std::collections::HashMap<(i32, i32), Vec<(Vec2, u8)>>,
}

impl DenseGround {
    const CELL: f32 = 40.0;

    /// Is the ground around `p`, `area` m2 of it, inside a dense block:
    /// homes, shops and offices of some height on every side of it?
    pub fn encloses(&self, p: Vec2, area: f32) -> bool {
        if area > COURT_MAX_M2 {
            return false;
        }
        let r = (area.max(0.0) / std::f32::consts::PI).sqrt() + COURT_REACH;
        let k = (r / Self::CELL).ceil() as i32;
        let (cx, cy) = ((p.x / Self::CELL).floor() as i32, (p.y / Self::CELL).floor() as i32);
        let (mut n, mut floors, mut sides) = (0u32, 0u32, [false; 4]);
        for y in cy - k..=cy + k {
            for x in cx - k..=cx + k {
                for (q, f) in self.cells.get(&(x, y)).map_or(&[][..], |v| v) {
                    let d = *q - p;
                    if d.length() <= r {
                        n += 1;
                        floors += *f as u32;
                        sides[(d.x > 0.0) as usize * 2 + (d.y > 0.0) as usize] = true;
                    }
                }
            }
        }
        n >= COURT_BUILDINGS && floors as f32 >= COURT_FLOORS * n as f32 && sides.iter().filter(|s| **s).count() >= 3
    }
}

impl World {
    /// Where the city's homes, shops, offices and halls stand (the open
    /// ones and what is going up in their place), for [`DenseGround::encloses`].
    pub fn dense_ground(&self) -> DenseGround {
        let mut cells: std::collections::HashMap<(i32, i32), Vec<(Vec2, u8)>> = std::collections::HashMap::new();
        for b in self.buildings.values().filter(|b| !b.is_tenant() && !b.is_parking() && !b.being_demolished() && matches!(b.land_use, LandUse::Residential | LandUse::Commercial | LandUse::Entertainment | LandUse::Civic)) {
            for l in std::iter::once(b.lot).chain(b.plot.extra_lots.iter().copied()).filter_map(|l| self.lots.get(l)) {
                let c = l.center;
                cells.entry(((c.x / DenseGround::CELL).floor() as i32, (c.y / DenseGround::CELL).floor() as i32)).or_default().push((c, b.floors));
            }
        }
        DenseGround { cells }
    }

    /// The leftover ground inside dense blocks: parcels with no street and
    /// no lot (indices into `World::parcels`). Nobody mows a lawn there:
    /// it is drawn as a paved court or a pocket park.
    pub fn court_parcels(&self) -> Vec<usize> {
        let dense = self.dense_ground();
        self.parcels.parcels.iter().enumerate().filter(|(_, p)| p.lot.is_none() && p.landlocked() && !p.rough && p.water_frontage <= 0.0 && p.area >= 30.0 && dense.encloses(p.center, p.area)).map(|(i, _)| i).collect()
    }
}
