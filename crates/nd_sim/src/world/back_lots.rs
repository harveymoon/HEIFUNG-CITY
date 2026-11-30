//! [r23-backlots] Neighbours grow onto the landlocked plots behind them
//! (Harvey 2026-11-30: "Nearby businesses should be able to use that land
//! anyway if they are next to it and they buy it to expand their
//! business"). A plot with no street or path at any edge cannot be built
//! on alone; until now only open-ground trades, industry rebuilding over
//! it and r18's car parks ever took one, so most stayed meadows.
//!
//! Once a night a few such plots (hash picks) are offered to the
//! buildings whose plots touch them, whatever they are zoned (works stay
//! off homes' plots). A business open a few days and not losing money
//! buys one when it has the cash, and uses it without closing:
//!
//! - **extension**: a firm doing well and short of room (`wants_to_expand`)
//!   puts a low wing over it: more jobs (`Building::back_jobs`);
//! - **yard**: works, workshops, yard trades and shops: open storage and
//!   loading;
//! - **terrace**: places to eat or go out, and hotels: tables outside;
//! - **garden**: offices and civic halls; a block of homes, mostly let,
//!   takes one as its residents' courtyard garden.
//!
//! The land is paid at a quarter of its street value (`World::back_land_price`): the business
//! puts [`LAND_DEPOSIT`](super::land_assembly::LAND_DEPOSIT) down (the bank
//! lends the rest, out of town), a wing's build on top; a garden is
//! bought by the building's landlord (out of town). Car parks stay r18's
//! (`buy_back_lots`). No draws from the world's stream.

use super::*;
use crate::estate::{grows_in_place, lots_touch, BackLot, BackUse};
use crate::hash::hash01;

/// Towns smaller than this are still filling their road plots: backland
/// waits (in the demo's fast growth a business's deposit and wing cost
/// pushed late unemployment from under 8% to 8.9%).
pub const BACK_LOTS_FROM_PEOPLE: usize = 5000;
/// Backland plots looked at a night, at most, and taken a night.
pub const BACK_LOT_LOOKS: usize = 60;
pub const BACK_LOTS_A_NIGHT: usize = 10;
/// Of those, gardens at most: a business that wants the room goes first
/// (gardens cost the landlord nothing and used to fill the night).
pub const BACK_GARDENS_A_NIGHT: usize = 3;
/// Days of books a buyer is judged on: a week, so one slack day (a
/// restock, a wage day, a rainy day) does not rule a sound firm out.
pub const BACK_LOT_BOOK_DAYS: usize = 7;
/// Backland with no way in sells for this share of what the same ground
/// on a street fetches (`World::land_price`): only a neighbour can use it.
pub const BACK_LAND_SHARE: f64 = 0.25;
/// The chance a night a given meadow is offered.
pub const BACK_LOT_CHANCE: f32 = 0.25;
/// A business open at least this many days may buy.
pub const BACK_LOT_MIN_DAYS: u16 = 5;
/// Back plots one building may hold.
pub const BACK_LOTS_EACH: usize = 2;
/// A wing's build per m² of the plot, on top of the deposit.
pub const BACK_WING_COST_M2: f64 = 4.0;
/// Floor area a job in a wing (55% of the plot covered): works halls are
/// roomier than shop and office floors.
pub const BACK_WING_M2_PER_JOB: f32 = 30.0;
pub const BACK_WING_M2_PER_JOB_WORKS: f32 = 60.0;
pub const BACK_WING_MAX_JOBS: u16 = 40;
/// How far apart two lots' centres may be and still touch (a quick cut).
const TOUCH_REACH: f32 = 170.0;
const SALT: u64 = 0xBAC_C107;

/// A neighbour of a back plot and what it would make of it: `why_not`
/// is None when it would buy tonight if offered.
#[derive(Clone, Debug)]
pub struct BackNeighbour {
    pub building: BuildingId,
    pub name: String,
    pub use_: BackUse,
    pub why_not: Option<String>,
}

impl World {
    /// A backland meadow: true backland (landlocked for want of a street
    /// or path at any edge, not for its shape: a narrow or sharp street
    /// plot is no one's back garden), on sound ground (not under water,
    /// on a cliff or too steep), empty, not rubble, a park or a beach,
    /// nobody's promised it, and nobody uses it.
    pub fn back_lot_free(&self, lid: LotId) -> bool {
        let Some(l) = self.lots.get(lid) else { return false };
        l.landlocked
            && l.building.is_none()
            && l.park.is_none()
            && l.land_use != LandUse::Park
            && !l.shore.beach
            && !self.estate.reserved.contains_key(&lid)
            && !self.estate.backlots.contains_key(&lid)
            && !self.services.is_rubble(lid)
            && !self.under_facility(l.center)
            && self.landscape.lot_ground_problem(&l.polygon, l.center).is_none()
            && crate::zoning::landlocked_why(l.land_use, &l.polygon, &self.roads) == Some("no_frontage")
    }

    /// The neighbour's use of back plot `lid`, if a living one holds it.
    pub fn back_lot_use(&self, lid: LotId) -> Option<&BackLot> {
        let r = self.estate.backlots.get(&lid)?;
        let b = self.buildings.get(r.by)?;
        // The plot is still a back plot: empty, landlocked, not made a
        // park or a beach (what the renderer draws it as).
        let plot = self.lots.get(lid).is_some_and(|l| l.building.is_none() && l.landlocked && l.park.is_none() && l.land_use != LandUse::Park && !l.shore.beach);
        (b.demolition.is_none() && plot).then_some(r)
    }

    /// What the building at `bid` would make of a back plot zoned `lu`
    /// (None: it takes none). A wing only on plot `lid` when it is busy
    /// and one fits there ([`crate::estate::back_wing_rect`], the test the
    /// renderer draws by); with no plot (a parcel), no wing.
    pub(crate) fn back_use_for(&self, bid: BuildingId, lu: LandUse, lid: Option<LotId>) -> Option<BackUse> {
        let b = self.buildings.get(bid)?;
        if b.is_special() || b.is_tenant() || b.is_city_structure() || b.plot.tower.is_some() || b.plot.megablock.is_some() || b.is_parking() {
            return None;
        }
        let Some(z) = &b.business else {
            return (b.homes > 0 && b.land_use == LandUse::Residential).then_some(BackUse::Garden);
        };
        let kind = z.kind;
        // Pits, fields and car parks spread over it themselves.
        if grows_in_place(kind) {
            return None;
        }
        let works = b.land_use == LandUse::Industrial || kind.industry().is_some();
        // No works' yard on a plot zoned for homes.
        if works && lu == LandUse::Residential {
            return None;
        }
        if b.jobs > 0 && (self.wants_to_expand(bid) || self.back_busy(bid)) && lid.is_some_and(|l| self.back_wing_area(bid, l).is_some()) {
            return Some(BackUse::Extension);
        }
        Some(if kind.is_eat_or_go_out() || matches!(kind, BusinessKind::Hotel | BusinessKind::Venue | BusinessKind::Cafe | BusinessKind::Bakery) || b.land_use == LandUse::Entertainment {
            BackUse::Terrace
        } else if works || crate::companies::yard_trade(kind) {
            BackUse::Yard
        } else if kind == BusinessKind::Office || b.land_use == LandUse::Civic {
            BackUse::Garden
        } else {
            BackUse::Yard
        })
    }

    /// Its last [`BACK_LOT_BOOK_DAYS`] closed days: revenue, spend.
    fn back_week(z: &crate::market::Business) -> (f32, f32) {
        z.books.iter().rev().take(BACK_LOT_BOOK_DAYS).fold((0.0, 0.0), |(r, s), d| (r + d.revenue, s + d.spend))
    }

    /// Busy and short of room, on a week's books: open a week, took a
    /// tenth more than it paid out over it, mostly staffed. (The estate's
    /// `wants_to_expand` needs each of the last three days 10% up, which
    /// one restocking day spoils.)
    fn back_busy(&self, bid: BuildingId) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        let Some(z) = &b.business else { return false };
        if z.closed || !b.operating() || b.is_derelict() || (z.days_open as usize) < BACK_LOT_BOOK_DAYS || z.books.len() < BACK_LOT_BOOK_DAYS {
            return false;
        }
        let (rev, spend) = Self::back_week(z);
        rev > 0.0 && rev >= spend * 1.1 && b.jobs > 0 && b.staffing() >= 0.7
    }

    /// The floor area of the wing that fits back plot `lid` for the
    /// building at `bid` (None: none fits, it is a yard).
    fn back_wing_area(&self, bid: BuildingId, lid: LotId) -> Option<f32> {
        let l = self.lots.get(lid)?;
        let toward = self.buildings.get(bid).and_then(|b| self.lots.get(b.lot)).map_or(l.center, |o| o.center);
        crate::estate::back_wing_rect(&l.polygon, toward).map(|(_, half, _)| 4.0 * half.x * half.y)
    }

    /// What backland `lid` sells for: [`BACK_LAND_SHARE`] of its land at
    /// street value.
    pub fn back_land_price(&self, lid: LotId) -> f64 {
        self.land_price(lid) * BACK_LAND_SHARE
    }

    /// What back plot `lid` costs the building at `bid` for `use_` now
    /// (paid by a business; a residents' garden is the landlord's).
    pub fn back_lot_cost(&self, lid: LotId, use_: BackUse) -> f64 {
        let land = self.back_land_price(lid) * super::land_assembly::LAND_DEPOSIT;
        let build = if use_ == BackUse::Extension { self.lots.get(lid).map_or(0.0, |l| l.area() as f64 * BACK_WING_COST_M2) } else { 0.0 };
        land + build
    }

    /// Why the building at `bid` does not buy back plot `lid` for `use_`
    /// tonight, in plain words; None if it would.
    fn back_lot_why_not(&self, bid: BuildingId, lid: LotId, use_: BackUse) -> Option<String> {
        let b = self.buildings.get(bid)?;
        if !b.operating() {
            return Some("it is being built or pulled down".into());
        }
        if b.is_derelict() {
            return Some("it is run down".into());
        }
        if self.estate.backlots.values().filter(|r| r.by == bid).count() >= BACK_LOTS_EACH {
            return Some(format!("it already uses {BACK_LOTS_EACH} back plots"));
        }
        let Some(z) = &b.business else {
            return (b.households.len() * 4 < b.homes as usize * 3).then(|| "its flats are not mostly let".to_string());
        };
        if z.closed {
            return Some("it is closed".into());
        }
        if z.days_open < BACK_LOT_MIN_DAYS || z.books.len() < 3 {
            return Some(format!("it has been open under {BACK_LOT_MIN_DAYS} days"));
        }
        let (rev, spend) = Self::back_week(z);
        if rev < spend {
            return Some(format!("it lost money over its last {} days", z.books.len().min(BACK_LOT_BOOK_DAYS)));
        }
        // An office's or hall's garden is its landlord's to buy.
        let cost = self.back_lot_cost(lid, use_);
        if use_ != BackUse::Garden && (z.money as f64) < cost + 200.0 {
            return Some(format!("it has ${:.0} and needs ${:.0}", z.money.max(0.0), cost + 200.0));
        }
        None
    }

    /// The buildings whose plots touch back plot `lid` and what each would
    /// make of it, the ready ones first (an extension before other uses,
    /// a business before homes), then by id.
    pub fn back_lot_neighbours(&self, lid: LotId) -> Vec<BackNeighbour> {
        let Some(l) = self.lots.get(lid) else { return Vec::new() };
        let mut seen: Vec<BuildingId> = Vec::new();
        for (_, m) in self.lots.iter() {
            let Some(bid) = m.building else { continue };
            if seen.contains(&bid) || m.center.distance(l.center) > TOUCH_REACH || !lots_touch(l, m) {
                continue;
            }
            seen.push(bid);
        }
        let mut out: Vec<BackNeighbour> = seen
            .into_iter()
            .filter_map(|bid| {
                let use_ = self.back_use_for(bid, l.land_use, Some(lid))?;
                Some(BackNeighbour { building: bid, name: self.buildings[bid].name.clone(), use_, why_not: self.back_lot_why_not(bid, lid, use_) })
            })
            .collect();
        let rank = |n: &BackNeighbour| (n.why_not.is_some(), n.use_ != BackUse::Extension, self.buildings[n.building].business.is_none());
        out.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.building.cmp(&b.building)));
        out
    }

    /// Jobs a wing over back plot `lid` adds to the building at `bid`.
    fn back_wing_jobs(&self, bid: BuildingId, lid: LotId) -> u16 {
        let Some(area) = self.back_wing_area(bid, lid) else { return 0 };
        let works = self.buildings.get(bid).is_some_and(|b| b.land_use == LandUse::Industrial);
        let per = if works { BACK_WING_M2_PER_JOB_WORKS } else { BACK_WING_M2_PER_JOB };
        ((area / per) as u16).clamp(2, BACK_WING_MAX_JOBS)
    }

    /// The building at `bid` buys back plot `lid` and uses it as `use_`.
    pub fn take_back_lot(&mut self, bid: BuildingId, lid: LotId, use_: BackUse) -> bool {
        if !self.back_lot_free(lid) || !self.buildings.contains_key(bid) {
            return false;
        }
        // No wing fits: its stock stands out in a yard (what is drawn).
        let use_ = if use_ == BackUse::Extension && self.back_wing_area(bid, lid).is_none() { BackUse::Yard } else { use_ };
        let cost = self.back_lot_cost(lid, use_);
        if self.buildings[bid].business.is_some() && use_ != BackUse::Garden {
            // [ledger] The deposit to the seller and the wing's build, out of
            // town; the bank lends the rest of the land.
            let land = (self.back_land_price(lid) * super::land_assembly::LAND_DEPOSIT) as f32;
            self.transfer(Account::Business(bid), Account::Outside, land, Kind::PropertySale);
            if cost as f32 > land {
                self.transfer(Account::Business(bid), Account::Outside, cost as f32 - land, Kind::Building);
            }
        }
        let jobs = if use_ == BackUse::Extension { self.back_wing_jobs(bid, lid) } else { 0 };
        let day = self.clock.day();
        self.estate.backlots.insert(lid, BackLot { by: bid, use_, since_day: day, jobs });
        let b = &mut self.buildings[bid];
        if jobs > 0 {
            b.back_jobs = b.back_jobs.saturating_add(jobs);
            b.recompute_capacity();
        }
        let name = b.name.clone();
        let i = BackUse::ALL.iter().position(|u| *u == use_).unwrap_or(0);
        self.estate.stats.back_lots_by_use[i] += 1;
        self.estate.stats.back_lot_jobs_total += jobs as u32;
        if let Some(o) = self.buildings[bid].plot.owner.filter(|o| self.estate.owners.contains_key(*o)) {
            self.note_owner(o, format!("bought the plot behind {name} for its {}", use_.label()));
        }
        self.events.push(SimEvent::BuildingChanged(bid));
        true
    }

    /// Once a night, in a big enough town (the prune,
    /// `World::prune_back_lots`, runs every night before it): offer a few
    /// meadows to their neighbours.
    pub(super) fn use_back_lots(&mut self) {
        let day = self.clock.day();
        let offered: Vec<LotId> = self
            .lots
            .iter()
            .filter(|(id, _)| hash01(slotmap::Key::data(id).as_ffi(), day, SALT) < BACK_LOT_CHANCE)
            .map(|(id, _)| id)
            .filter(|id| self.back_lot_free(*id))
            .take(BACK_LOT_LOOKS)
            .collect();
        // The ready buyer of each, a wing first, then a yard or terrace,
        // then a garden (gardens capped a night); in offer order within.
        let mut picks: Vec<(u8, LotId, BuildingId, BackUse)> = offered
            .into_iter()
            .filter_map(|lid| {
                let n = self.back_lot_neighbours(lid).into_iter().find(|n| n.why_not.is_none())?;
                let rank = match n.use_ {
                    BackUse::Extension => 0,
                    BackUse::Garden => 2,
                    _ => 1,
                };
                Some((rank, lid, n.building, n.use_))
            })
            .collect();
        picks.sort_by_key(|p| p.0);
        let (mut taken, mut gardens) = (0, 0);
        for (_, lid, bid, use_) in picks {
            if taken >= BACK_LOTS_A_NIGHT {
                break;
            }
            if use_ == BackUse::Garden && gardens >= BACK_GARDENS_A_NIGHT {
                continue;
            }
            // Judged again: an earlier pick tonight may have spent its cash
            // or taken its last place.
            if self.back_lot_why_not(bid, lid, use_).is_some() {
                continue;
            }
            if self.take_back_lot(bid, lid, use_) {
                taken += 1;
                gardens += (use_ == BackUse::Garden) as usize;
            }
        }
    }

    /// Uses whose plot is gone or built on, or whose building is gone or
    /// coming down, are dropped; every building's wing jobs follow what it
    /// still holds.
    pub(super) fn prune_back_lots(&mut self) {
        let dead: Vec<LotId> = self.estate.backlots.keys().copied().filter(|l| self.back_lot_use(*l).is_none()).collect();
        for l in dead {
            self.estate.backlots.remove(&l);
        }
        let mut want: BTreeMap<BuildingId, u16> = BTreeMap::new();
        for r in self.estate.backlots.values() {
            *want.entry(r.by).or_default() += r.jobs;
        }
        let fix: Vec<BuildingId> = self.buildings.iter().filter(|(id, b)| b.back_jobs != want.get(id).copied().unwrap_or(0)).map(|(id, _)| id).collect();
        for bid in fix {
            let b = &mut self.buildings[bid];
            b.back_jobs = want.get(&bid).copied().unwrap_or(0);
            b.recompute_capacity();
            self.events.push(SimEvent::BuildingChanged(bid));
        }
    }

    /// [r23-backlots] The lot card's line on a landlocked plot: whose it is
    /// and what for, or who could use it and why it is still empty, or
    /// that nobody touches it and what would open it.
    pub fn back_lot_note(&self, lid: LotId) -> Option<String> {
        let l = self.lots.get(lid)?;
        if let Some(r) = self.back_lot_use(lid) {
            let name = &self.buildings[r.by].name;
            let jobs = if r.jobs > 0 { format!(", {} jobs", r.jobs) } else { String::new() };
            return Some(format!("{name}'s {} (bought day {}{jobs})", r.use_.label(), r.since_day + 1));
        }
        if !self.back_lot_free(lid) || l.building.is_some() {
            return None;
        }
        let near = self.back_lot_neighbours(lid);
        let price = self.back_land_price(lid);
        Some(match near.first() {
            None => "no street or path along any edge, and no building next door that could take it in: a road or footpath to it, or a business or block built beside it, would open it".to_string(),
            Some(n) if n.why_not.is_none() => format!("{} next door would buy it for its {} (land ${:.0}): businesses and blocks beside backland take it in as they grow", n.name, n.use_.label(), price),
            Some(n) => {
                let more = if near.len() > 1 { format!(" ({} neighbours could)", near.len()) } else { String::new() };
                format!("{} next door could use it as its {}, but {}{more}", n.name, n.use_.label(), n.why_not.as_deref().unwrap_or(""))
            }
        })
    }

    /// [r23-backlots] The Zone tool's line on an unzoned landlocked parcel:
    /// whose building it lies behind (and the use to zone it so they can
    /// take it in), or that nothing touches it.
    pub fn parcel_back_note(&self, i: usize) -> Option<String> {
        let p = self.parcels.parcels.get(i)?;
        if p.lot.is_some() || !p.landlocked() || p.rough {
            return None;
        }
        let mut best: Option<(BuildingId, LandUse)> = None;
        for (_, m) in self.lots.iter() {
            let Some(bid) = m.building else { continue };
            if m.center.distance(p.center) > TOUCH_REACH || crate::geom::shared_boundary(&p.polygon, &m.polygon) < 3.0 {
                continue;
            }
            // Only a building that really could buy (no car park, tower,
            // pit or city building), as the night pass judges it.
            if self.back_use_for(bid, m.land_use, None).is_none() {
                continue;
            }
            let b = &self.buildings[bid];
            let biz = b.business.is_some();
            if best.is_none_or(|(o, _)| (biz && self.buildings[o].business.is_none()) || (biz == self.buildings[o].business.is_some() && bid < o)) {
                best = Some((bid, m.land_use));
            }
        }
        Some(match best {
            Some((bid, lu)) => format!("backland behind {}: zone it {} and {} can buy it as it grows", self.buildings[bid].name, lu.label().to_lowercase(), self.buildings[bid].name),
            None => "backland nothing is built beside: zoned, it waits as a meadow until a road, a footpath or a neighbour's building reaches it".to_string(),
        })
    }

    /// For probes: back plots in use, by use, and the wing jobs.
    #[doc(hidden)]
    pub fn backland_summary(&self) -> String {
        let mut n = [0u32; 4];
        let mut jobs = 0u32;
        for r in self.estate.backlots.values() {
            n[BackUse::ALL.iter().position(|u| *u == r.use_).unwrap_or(0)] += 1;
            jobs += r.jobs as u32;
        }
        let total = self.estate.stats.back_lots_by_use;
        format!(
            "in use {} (extension {}, yard {}, terrace {}, garden {}; wing jobs {jobs}); bought in all extension {} yard {} terrace {} garden {}",
            n.iter().sum::<u32>(),
            n[0],
            n[1],
            n[2],
            n[3],
            total[0],
            total[1],
            total[2],
            total[3]
        )
    }
}
