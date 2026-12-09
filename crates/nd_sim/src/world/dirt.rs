//! [dirty-industry] Dirty industry and its neighbours: mines, oil wells,
//! refineries and chemical works, smelters and factory farms (coal plants
//! carry their own pollution figures, `PowerPlantKind::pollution`).
//!
//! - The dirty plants (dirty *industry*: power plants keep their own
//!   pollution figures) are read off the buildings every hour into
//!   `World::dirty` ([`World::refresh_dirty`]): where each is, how dirty
//!   it is right now and how far its neighbours feel it.
//! - Every neighbour suffers by the compatibility table
//!   (`industry::sensitivity`): farms, fishing, homes, shops and clean tech
//!   hate a dirty plant next door, manufacturing and logistics shrug, the
//!   dirty kinds tolerate each other. What one suffers is its *exposure*,
//!   `0..1` ([`World::building_exposure`]).
//! - Exposure costs land value and so rent and tier (`World::lot_value`,
//!   [`ADJACENCY_VALUE_HIT`]), food output ([`ADJACENCY_OUTPUT_HIT`], in
//!   `World::industry_hourly`), and the chance homes and shops are built
//!   next door at all (`develop`, [`ADJACENCY_BUILD_HIT`]); new industry
//!   picks its kind away from it (`industry::weights`).
//! - Residents of exposed or poisoned homes lose a little mood each day and
//!   some say so (Noise & pollution), [`World::daily_dirt`]; parks slowly
//!   clean the ground they stand on, and the player can pay to have
//!   ground cleaned up ([`World::remediate`]).
//!
//! Nothing here draws a random number.

use super::*;
use crate::industry::{self, DirtySource, IndustryKind, Neighbour};

/// Land value a lot loses at full exposure to dirty industry.
pub const ADJACENCY_VALUE_HIT: f32 = 0.3;
/// Share of a farm's or fishery's output lost at full exposure.
pub const ADJACENCY_OUTPUT_HIT: f32 = 0.5;
/// How much less likely homes and shops are built at full exposure.
pub const ADJACENCY_BUILD_HIT: f32 = 0.85;
/// Share of the contamination under a park that its plants and soil take
/// out each day, on top of the ground's own slow recovery.
pub const PARK_CLEANUP_PER_DAY: f32 = 0.03;
/// What cleaning up one cell's worth of full contamination costs.
pub const CLEANUP_COST: f32 = 450.0;
/// The widest area one clean-up order covers, metres.
pub const CLEANUP_MAX_RADIUS: f32 = 300.0;
/// The smallest clean-up the Bulldoze tool orders, metres.
pub const CLEANUP_MIN_RADIUS: f32 = 20.0;

/// [dirty-industry] A clean-up crew at work: paid for when ordered, it digs
/// out the ground from the middle outwards over `hours`, so the stain
/// shrinks ring by ring (`World::hourly_cleanups`).
/// [r34-builders] The job is let as a building site is: to a contractor in
/// town with a crew free (its crew, real people, muster at `anchor` and
/// dig in the working day, at the pace of the hands there), else to a firm
/// from out of town (`firm`) whose own men drive in, slower.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CleanupJob {
    pub id: u32,
    pub center: Vec2,
    pub radius: f32,
    pub start_tick: u64,
    /// [r34-builders] Working hours of digging it takes (round-the-clock
    /// hours before; migration 19 turns an older save's into working hours).
    pub hours: u32,
    /// Hours dug so far.
    pub done: u32,
    pub cost: f32,
    /// Contamination it was ordered to remove (cells of full contamination).
    pub amount: f32,
    /// [r34-builders] The contractor in town doing it, if one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contractor: Option<BuildingId>,
    /// [r34-builders] The firm from out of town doing it, if none in town.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub firm: String,
    /// [r34-builders] Where its crew report for work: the building nearest
    /// the dig (they go to it as to a site, and dig from there).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<BuildingId>,
    /// [r34-builders] Part of the next hour dug (the hands' pace).
    #[serde(default)]
    pub part: f32,
    /// [r34-builders] Which of its contractor's crews is on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crew: Option<u8>,
}

impl CleanupJob {
    /// `0..1`: how far the dig has got.
    pub fn progress(&self) -> f32 {
        (self.done as f32 / self.hours.max(1) as f32).clamp(0.0, 1.0)
    }

    /// Radius dug out so far: the area grows evenly with the hours.
    pub fn dug_radius(&self) -> f32 {
        self.radius * self.progress().sqrt()
    }

    /// [r34-builders] Radius dug out by `progress` (`0..1`).
    pub fn radius_at(&self, progress: f32) -> f32 {
        self.radius * progress.clamp(0.0, 1.0).sqrt()
    }

    /// [r34-builders] Working days of digging left at a full crew's pace.
    pub fn days_left(&self) -> f32 {
        self.hours.saturating_sub(self.done) as f32 / crate::clock::WORK_HOURS_PER_DAY
    }

    /// [r34-builders] Who is doing it: the contractor in town, else the firm
    /// from out of town (still to be let: None).
    pub fn is_let(&self) -> bool {
        self.contractor.is_some() || !self.firm.is_empty()
    }
}

/// [dirty-industry] What a clean-up order would be, before it is placed:
/// the Bulldoze tool's hover label and the click both read it.
#[derive(Clone, Debug, PartialEq)]
pub struct CleanupQuote {
    pub center: Vec2,
    pub radius: f32,
    /// Contamination under it, cells of full contamination.
    pub amount: f32,
    /// Stained cells under it.
    pub cells: usize,
    pub cost: f32,
    /// Days the crew will dig.
    pub days: u32,
}
/// A home this exposed (or on ground this contaminated) feels it.
pub const HOME_EXPOSED: f32 = 0.12;
/// Mood a resident loses a day at full exposure.
pub const DIRT_MOOD: f32 = 0.04;
/// Homes heard from per day about dirty neighbours, at most.
const DIRT_VOICES: usize = 16;

/// A dirty plant as one neighbour sees it, for the inspector.
#[derive(Clone, Debug, PartialEq)]
pub struct DirtyNeighbour {
    pub source: BuildingId,
    pub name: String,
    /// What it is ("smelter", "coal plant").
    pub what: String,
    pub distance: f32,
    /// What it alone does to the neighbour, `0..1`.
    pub hit: f32,
}

impl World {
    /// Read the dirty plants off the buildings: every business of a dirty
    /// kind (shut ones still scar the place, at half).
    pub fn refresh_dirty(&mut self) {
        let mut out = Vec::new();
        let any_policy = self.any_district_policy();
        for (id, b) in self.buildings.iter() {
            if !b.operating() {
                continue;
            }
            let Some(l) = self.lots.get(b.lot) else { continue };
            // (Coal plants carry their own pollution and nuisance figures,
            // `PowerPlantKind::pollution`; the table is about industry.)
            let (as_kind, d, activity) = if let Some(z) = &b.business() {
                let Some(k) = z.kind.industry() else { continue };
                let d = z.kind.dirtiness();
                if d < industry::DIRTY {
                    continue;
                }
                let staffing = if b.jobs == 0 { 0.0 } else { (b.workers.len() as f32 / b.jobs as f32).clamp(0.0, 1.0) };
                let activity = if z.closed || b.is_derelict() { 0.35 } else { 0.6 + 0.4 * staffing };
                (k, d, activity)
            } else {
                continue;
            };
            // [stories] A district's pollution levy pays for filters.
            let filters = if any_policy { self.district_filters(id) } else { 1.0 };
            out.push(DirtySource { building: id, pos: l.center, as_kind, level: d * activity * filters, reach: industry::dirt_reach(d) });
        }
        // [r5-trash] The tip, the furnace and the sheds.
        out.extend(self.waste_dirt());
        self.dirty = out;
    }

    /// Who the building is as a neighbour: its industry kind, else its
    /// land use.
    pub fn neighbour_use(&self, b: BuildingId) -> Option<Neighbour> {
        let bld = self.buildings.get(b)?;
        Some(match bld.business().and_then(|z| z.kind.industry()) {
            Some(k) => Neighbour::Industry(k),
            None => Neighbour::Land(bld.land_use),
        })
    }

    /// Each dirty plant's hit on `who` at `p` (not counting `exclude`):
    /// index into `World::dirty`, the hit and the distance.
    fn dirt_hits(&self, p: Vec2, who: Neighbour, exclude: Option<BuildingId>) -> Vec<(usize, f32, f32)> {
        self.dirty
            .iter()
            .enumerate()
            .filter(|(_, s)| Some(s.building) != exclude)
            .filter_map(|(i, s)| {
                let d = s.pos.distance(p);
                let h = industry::hit(s.level, s.reach, industry::sensitivity(who, s.as_kind), d);
                (h > 0.0).then_some((i, h, d))
            })
            .collect()
    }

    /// How exposed `who` at `p` is to the dirty plants around, `0..1`.
    pub fn dirt_exposure_at(&self, p: Vec2, who: Neighbour, exclude: Option<BuildingId>) -> f32 {
        if self.dirty.is_empty() {
            return 0.0;
        }
        industry::combine(self.dirt_hits(p, who, exclude).into_iter().map(|h| h.1))
    }

    /// How exposed a building is to the dirty plants around it.
    pub fn building_exposure(&self, b: BuildingId) -> f32 {
        let (Some(who), Some(l)) = (self.neighbour_use(b), self.building_lot(b)) else { return 0.0 };
        self.dirt_exposure_at(l.center, who, Some(b))
    }

    /// The dirty plants a building suffers from, worst first.
    pub fn unhappy_neighbours(&self, b: BuildingId) -> Vec<DirtyNeighbour> {
        let (Some(who), Some(l)) = (self.neighbour_use(b), self.building_lot(b)) else { return Vec::new() };
        let mut v: Vec<DirtyNeighbour> = self
            .dirt_hits(l.center, who, Some(b))
            .into_iter()
            .filter_map(|(i, hit, distance)| {
                let s = &self.dirty[i];
                let src = self.buildings.get(s.building)?;
                let what = match (&src.business(), src.plant) {
                    (Some(z), _) => z.kind.label().to_string(),
                    (None, Some(k)) => k.label().to_string(),
                    _ => src.service.map_or("plant", |s| s.kind.label()).to_string(),
                };
                Some(DirtyNeighbour { source: s.building, name: src.name.clone(), what, distance, hit })
            })
            .collect();
        v.sort_by(|a, b| b.hit.total_cmp(&a.hit).then(a.distance.total_cmp(&b.distance)));
        v
    }

    /// What the dirty neighbours cost a building, in words: "food output
    /// −30%, land value −0.09" (`None` when it does not suffer).
    pub fn adjacency_cost(&self, b: BuildingId) -> Option<String> {
        let e = self.building_exposure(b);
        if e < 0.01 {
            return None;
        }
        let mut parts = Vec::new();
        if self.buildings.get(b).and_then(|x| x.business()).is_some_and(|z| feels_in_output(z.kind)) {
            parts.push(format!("food output −{:.0}%", 100.0 * ADJACENCY_OUTPUT_HIT * e));
        }
        parts.push(format!("land value −{:.2}", ADJACENCY_VALUE_HIT * e));
        Some(parts.join(", "))
    }

    /// The output factor of a business from its dirty neighbours (1: none).
    pub(super) fn adjacency_output_factor(&self, b: BuildingId) -> f32 {
        match self.buildings.get(b).and_then(|x| x.business()) {
            Some(z) if feels_in_output(z.kind) => 1.0 - ADJACENCY_OUTPUT_HIT * self.building_exposure(b),
            _ => 1.0,
        }
    }

    /// Once a day: parks clean the ground under them a little, and the
    /// residents of exposed or poisoned homes lose some mood; a few say so.
    pub(super) fn daily_dirt(&mut self) {
        // Parks.
        if !self.contamination.cells.is_empty() {
            let parks: Vec<(Vec2, f32)> = self
                .buildings
                .values()
                .filter(|b| b.land_use == LandUse::Park && b.operating())
                .filter_map(|b| self.lots.get(b.lot).map(|l| (l.center, l.polygon.iter().map(|q| q.distance(l.center)).fold(0.0, f32::max))))
                .collect();
            for (c, r) in parks {
                self.contamination.scale_within(c, r, 1.0 - PARK_CLEANUP_PER_DAY);
            }
        }
        // Homes.
        if self.dirty.is_empty() && self.contamination.cells.is_empty() {
            return;
        }
        let day = self.clock.tick / 1440;
        let mut homes: Vec<(BuildingId, f32, Option<DirtyNeighbour>, f32)> = Vec::new();
        for (id, b) in self.buildings.iter() {
            if b.land_use != LandUse::Residential || !b.operating() || b.residents.is_empty() {
                continue;
            }
            let Some(l) = self.lots.get(b.lot) else { continue };
            let e = self.dirt_exposure_at(l.center, Neighbour::Land(LandUse::Residential), Some(id));
            let soil = self.contamination.at(l.center);
            let felt = industry::combine([e, soil]);
            if felt < HOME_EXPOSED {
                continue;
            }
            let worst = if e > 0.0 { self.unhappy_neighbours(id).into_iter().next() } else { None };
            homes.push((id, felt, worst, soil));
        }
        // A different few speak up each day.
        homes.sort_by_key(|(id, ..)| crate::hash::quick_by(slotmap::Key::data(id).as_ffi(), day, crate::hash::PHI32 as u64));
        let tick = self.clock.tick;
        let mut said = 0;
        for (id, felt, worst, soil) in homes {
            let residents = self.buildings[id].residents.clone();
            for &c in &residents {
                if let Some(x) = self.citizens.get_mut(c) {
                    x.mood = (x.mood - DIRT_MOOD * felt).max(0.0);
                }
            }
            if said >= DIRT_VOICES {
                continue;
            }
            let Some(&p) = residents.first() else { continue };
            let text = match &worst {
                Some(n) if n.hit >= soil => format!("{} is {:.0} m from my door. The kids cough all winter and nothing grows out back.", n.name, n.distance),
                _ => "The soil round here is poison. You can't grow a tomato and the tap water tastes of metal.".to_string(),
            };
            let Some(cz) = self.citizens.get(p) else { continue };
            self.concerns.said(tick, p, cz, crate::concerns::Concern::Noise, (0.25 + 0.5 * felt).min(0.9), text);
            said += 1;
        }
    }

    /// [dirty-industry] What cleaning up within `radius` of `center` would
    /// take: `Err` (why not) where the ground is clean, a crew is already
    /// at work or the treasury cannot pay. Read by the tool's hover label
    /// and by [`World::start_cleanup`], so the two always agree.
    pub fn cleanup_quote(&self, center: Vec2, radius: f32) -> Result<CleanupQuote, String> {
        let radius = radius.clamp(self.contamination.cell * 0.5, CLEANUP_MAX_RADIUS);
        if let Some(j) = self.cleanups.iter().find(|j| j.center.distance(center) < j.radius + radius * 0.5) {
            return Err(format!("a crew is already cleaning up here ({:.0}% done)", j.progress() * 100.0));
        }
        let amount = self.contamination.within(center, radius);
        if amount < 0.01 {
            return Err("the ground here is clean".into());
        }
        let cells = self.contamination.cells_over_within(center, radius, 0.02);
        let cost = amount * CLEANUP_COST;
        let days = (1.0 + amount / 20.0 + radius / 150.0).ceil().clamp(2.0, 6.0) as u32;
        let quote = CleanupQuote { center, radius, amount, cells, cost, days };
        if self.economy.treasury < cost {
            return Err(format!("cleaning up costs {cost:.0}; the treasury has {:.0}", self.economy.treasury));
        }
        Ok(quote)
    }

    /// [dirty-industry] Order a clean-up: paid now, dug over the quoted days
    /// by a crew on site. Returns the quote it was placed on.
    pub fn start_cleanup(&mut self, center: Vec2, radius: f32) -> Result<CleanupQuote, String> {
        let q = self.cleanup_quote(center, radius)?;
        self.economy.debit_item(Flow::Construction, q.cost, Item::Named(format!("ground clean-up, {:.0} m round ({:.0}, {:.0})", q.radius, center.x, center.y)));
        let id = self.cleanups.iter().map(|j| j.id + 1).max().unwrap_or(1);
        let hours = (q.days as f32 * crate::clock::WORK_HOURS_PER_DAY) as u32;
        self.cleanups.push(CleanupJob { id, center, radius: q.radius, start_tick: self.clock.tick, hours, done: 0, cost: q.cost, amount: q.amount, contractor: None, firm: String::new(), anchor: None, part: 0.0, crew: None });
        self.let_cleanup(id);
        Ok(q)
    }

    /// [r34-builders] Let clean-up `id` as a site is let: to the nearest
    /// contractor in town with a crew free (paid the job's price, as the
    /// city's contractor; its crew report at the building nearest the
    /// dig), else to a firm from out of town.
    pub(super) fn let_cleanup(&mut self, id: u32) {
        let Some(j) = self.cleanups.iter().find(|j| j.id == id) else { return };
        if j.is_let() {
            return;
        }
        let (center, cost) = (j.center, j.cost);
        let anchor = self.buildings.iter().filter(|(_, b)| b.operating() && b.unit_of.is_none()).filter_map(|(bid, b)| self.lots.get(b.lot).map(|l| (bid, l.center.distance_squared(center)))).min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))).map(|(b, _)| b);
        let yard = anchor.and_then(|_| self.free_contractor(center));
        if let Some(y) = yard {
            self.builders.today.let_local += 1;
            self.transfer(Account::Outside, Account::Business(y), cost, crate::bank::Kind::Building);
            if let Some(z) = self.buildings.get_mut(y).and_then(|b| b.business_mut()) {
                z.revenue_today += cost;
                z.deals += 1;
            }
            self.builders.today.contracts_paid += cost;
        } else {
            self.builders.today.let_outside += 1;
        }
        if let Some(j) = self.cleanups.iter_mut().find(|j| j.id == id) {
            j.anchor = anchor;
            match yard {
                Some(y) => j.contractor = Some(y),
                None => j.firm = crate::builders::out_of_town_name(crate::hash::mix(id as u64, 0xC1EA)),
            }
        }
        if let Some(y) = yard {
            self.assign_crews(y);
        }
    }

    /// [r34-builders] Hands at work on clean-up `id` now: its contractor's
    /// crew at the muster point, or a firm from out of town's own crew (a
    /// full one, in the working day).
    pub fn cleanup_hands(&self, id: u32) -> u16 {
        let Some(j) = self.cleanups.iter().find(|j| j.id == id) else { return 0 };
        match (j.contractor, j.anchor) {
            (Some(_), Some(a)) => self.cleanup_crew(id).into_iter().filter(|m| self.at_work_on(*m, a)).count() as u16,
            _ if self.clock.is_work_hours() => crate::builders::CREW_SIZE,
            _ => 0,
        }
    }

    /// [r34-builders] How fast clean-up `id` digs now (1 = a full crew).
    pub fn cleanup_pace(&self, id: u32) -> f32 {
        let Some(j) = self.cleanups.iter().find(|j| j.id == id) else { return 0.0 };
        // A firm from out of town is the slower fallback once the town has a
        // trade of its own (as on a building site, `World::outside_pace`).
        let firm = if j.contractor.is_none() && self.has_local_trade() { Construction::OUT_OF_TOWN_PACE } else { 1.0 };
        crate::builders::hands_pace(self.cleanup_hands(id)) * firm
    }

    /// [dirty-industry] An hour's digging: each crew clears out to the
    /// radius it has reached (what seeped back in too) and leaves when done.
    pub(super) fn hourly_cleanups(&mut self) {
        if self.cleanups.is_empty() {
            return;
        }
        // [r34-builders] Let (again, if its contractor shut), then dug in the
        // working day at the pace of the hands at work.
        let ids: Vec<u32> = self.cleanups.iter().map(|j| j.id).collect();
        for &id in &ids {
            let gone = self.cleanups.iter().find(|j| j.id == id).and_then(|j| j.contractor).is_some_and(|y| !self.is_contractor(y));
            if gone {
                if let Some(j) = self.cleanups.iter_mut().find(|j| j.id == id) {
                    j.contractor = None;
                    j.crew = None;
                }
            }
            self.let_cleanup(id);
        }
        let paces: Vec<f32> = ids.iter().map(|&id| self.cleanup_pace(id)).collect();
        let mut jobs = std::mem::take(&mut self.cleanups);
        for (j, pace) in jobs.iter_mut().zip(paces) {
            j.part += pace;
            while j.part >= 1.0 && j.done < j.hours {
                j.part -= 1.0;
                j.done += 1;
            }
            self.contamination.scale_within(j.center, j.dug_radius(), 0.0);
        }
        jobs.retain(|j| j.done < j.hours);
        self.cleanups = jobs;
    }

    /// Clean up the ground within `radius` of `center`: the contamination
    /// there is dug out and hauled off, paid from the treasury at
    /// [`CLEANUP_COST`] per cell of full contamination. Returns the cost
    /// and the contamination removed (in cells).
    pub fn remediate(&mut self, center: Vec2, radius: f32) -> Result<(f32, f32), String> {
        let radius = radius.clamp(self.contamination.cell * 0.5, CLEANUP_MAX_RADIUS);
        let amount = self.contamination.within(center, radius);
        if amount < 0.01 {
            return Err("the ground there is clean".into());
        }
        let cost = amount * CLEANUP_COST;
        if self.economy.treasury < cost {
            return Err(format!("cleaning up costs {cost:.0}; the treasury has {:.0}", self.economy.treasury));
        }
        self.contamination.scale_within(center, radius, 0.0);
        self.economy.debit_item(Flow::Construction, cost, Item::Named(format!("ground clean-up, {:.0} m round ({:.0}, {:.0})", radius, center.x, center.y)));
        Ok((cost, amount))
    }
}

/// Farms, fisheries and the food chain feel dirty neighbours in their output.
fn feels_in_output(k: BusinessKind) -> bool {
    k.is_food() && matches!(k.industry(), Some(IndustryKind::Farming | IndustryKind::Fishing))
}

#[cfg(test)]
#[path = "dirt_tests.rs"]
mod tests;
