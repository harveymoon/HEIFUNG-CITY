//! [r25-keep] (PT30-13) Buildings keep their place: what a project would
//! pull down, told before it is built (`PlanImpact`), and the buildings
//! left standing on ground zoned for another use (`estate.rezoned`).
//!
//! Harvey, playtest 2026-11-30: "i put a road into a street then suddenly
//! a whole length of buildings on the other side of the road (the side I
//! didnt' touch) started going down for demolition, it didn't tell me".
//! The rebuild now holds every built lot the works do not take
//! (`World::lots_to_hold`), a rezoning pulls nothing down, and the plan
//! lists what would go.

use super::*;
use crate::estate::Rezoned;

/// One building a project touches, as the plan lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactRow {
    pub building: BuildingId,
    pub name: String,
    /// Where it stands (its lot's centre).
    pub at: Vec2,
    pub land_use: LandUse,
    pub homes: u32,
    pub jobs: u32,
    /// People living there, who would have to move.
    pub residents: u32,
    /// People working there.
    pub workers: u32,
    /// [r42-hkbugs] Households living there.
    pub households: u32,
    /// What buying it out costs the treasury (`World::buy_out_price`), as
    /// implementing charges it; 0 for one that stays.
    pub value: f64,
    /// Why it would go, or what it is rezoned to.
    pub why: String,
}

/// What implementing a project does to the buildings that stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanImpact {
    /// Buildings that would come down.
    pub lost: Vec<ImpactRow>,
    /// Buildings on ground the project rezones: they stay, non-conforming.
    pub staying: Vec<ImpactRow>,
    /// [r25-roadfix] (A5) How many of `lost` stand `FAR_LOSS` or more from
    /// the roads the project changes, and the farthest (name, metres).
    pub far: usize,
    pub farthest: Option<(String, f32)>,
}

impl PlanImpact {
    /// (homes, jobs, residents, value) over `rows`.
    pub fn totals(rows: &[ImpactRow]) -> (u32, u32, u32, f64) {
        rows.iter().fold((0, 0, 0, 0.0), |t, r| (t.0 + r.homes, t.1 + r.jobs, t.2 + r.residents, t.3 + r.value))
    }

    /// "3 buildings would be demolished: 12 homes, 8 jobs, 12 households
    /// (31 people) must move, buy-out $84.0K" (None when nothing would).
    pub fn lost_line(&self) -> Option<String> {
        if self.lost.is_empty() {
            return None;
        }
        let (homes, jobs, people, value) = Self::totals(&self.lost);
        let n = self.lost.len();
        let households: u32 = self.lost.iter().map(|r| r.households).sum();
        let moves = if people == 0 { "0 people displaced".to_string() } else { crate::world::estate::must_move(households as usize, people as usize) };
        Some(format!("{n} building{} would be demolished: {homes} homes, {jobs} jobs, {moves}, buy-out {}", if n == 1 { "" } else { "s" }, money(value)))
    }

    /// [r25-roadfix] (A5) "3 of them stand 40 m or more from the roads you
    /// changed (Onyx Habitat, 95 m): ..." (None when none).
    pub fn far_line(&self) -> Option<String> {
        let (name, d) = self.farthest.as_ref()?;
        let n = self.far;
        Some(format!(
            "{n} of them stand{} {:.0} m or more from the roads you changed (the farthest: {name}, {d:.0} m): laying the roads again reaches further than the edit. Check the red outlines, or make the edit smaller.",
            if n == 1 { "s" } else { "" },
            super::FAR_LOSS
        ))
    }

    /// "Rezoning: 14 buildings (40 homes, 96 people, 12 jobs) stay as they
    /// are until sold, abandoned or redeveloped" (None when none).
    pub fn staying_line(&self) -> Option<String> {
        if self.staying.is_empty() {
            return None;
        }
        let (homes, jobs, people, _) = Self::totals(&self.staying);
        let n = self.staying.len();
        Some(format!("Rezoning: {n} building{} ({homes} homes, {people} people, {jobs} jobs) stay{} as non-conforming until sold, abandoned or redeveloped; nothing is demolished", if n == 1 { "" } else { "s" }, if n == 1 { "s" } else { "" }))
    }
}

pub use crate::fmt::money;

impl World {
    /// The row the plan lists for building `bid`.
    pub fn impact_row(&self, bid: BuildingId, why: String) -> Option<ImpactRow> {
        let b = self.buildings.get(bid)?;
        let (homes, jobs) = b.planned_capacity();
        Some(ImpactRow {
            building: bid,
            name: b.name.clone(),
            at: self.lots.get(b.lot).map_or(Vec2::ZERO, |l| l.center),
            land_use: b.land_use,
            homes: homes as u32,
            jobs: jobs as u32,
            residents: b.residents.len() as u32,
            workers: b.workers.len() as u32,
            households: b.households.len() as u32,
            value: self.buy_out_price(bid),
            why,
        })
    }

    /// What `check` (a `project_check`) found, as rows with homes, jobs,
    /// people and the buy-out: the list the plan bar and the remote API
    /// show before implementing.
    pub fn plan_impact(&self, check: &ProjectCheck) -> PlanImpact {
        let far = |bid: &BuildingId| check.far_lost.iter().find(|(b, _)| b == bid).map(|(_, d)| *d);
        let why = |bid: &BuildingId| match far(bid) {
            _ if check.unzoned.contains(bid) => "its zoning is erased".to_string(),
            Some(d) => format!("road works, {d:.0} m from the roads changed"),
            None => "road works".to_string(),
        };
        let mut lost: Vec<ImpactRow> = check.lost.iter().filter_map(|b| self.impact_row(*b, why(b))).collect();
        lost.sort_by(|a, b| b.residents.cmp(&a.residents).then(b.jobs.cmp(&a.jobs)).then(a.building.cmp(&b.building)));
        let mut staying: Vec<ImpactRow> = check.rezoned.iter().filter_map(|(b, to)| self.impact_row(*b, format!("rezoned {}", to.label()))).map(|r| ImpactRow { value: 0.0, ..r }).collect();
        staying.sort_by(|a, b| b.residents.cmp(&a.residents).then(b.jobs.cmp(&a.jobs)).then(a.building.cmp(&b.building)));
        let farthest = check.far_lost.iter().max_by(|a, b| a.1.total_cmp(&b.1)).and_then(|(b, d)| self.buildings.get(*b).map(|x| (x.name.clone(), *d)));
        PlanImpact { lost, staying, far: check.far_lost.len(), farthest }
    }

    /// What `plan`'s zoning does to the grown buildings that stand, with
    /// no rebuild: those whose ground it leaves unzoned (they come down:
    /// erasing a zone clears it) and those it zones for another use (they
    /// stay, with what the ground is zoned to). As `lots_to_hold` and
    /// `build_lots_from_parcels` decide it.
    pub(in crate::world) fn zoning_effects(&self, plan: &Plan) -> (Vec<BuildingId>, Vec<(BuildingId, LandUse)>) {
        let now = parcel_zoning(&self.parcels, &self.master);
        let then = parcel_zoning(&self.parcels, plan);
        // Per lot: zoned today, and the first use the plan gives it.
        let mut of: HashMap<LotId, (bool, Option<LandUse>)> = HashMap::new();
        for (i, p) in self.parcels.parcels.iter().enumerate() {
            let Some(l) = p.lot else { continue };
            let e = of.entry(l).or_insert((false, None));
            e.0 |= now[i].is_some();
            if e.1.is_none() {
                e.1 = then[i].map(|(lu, _)| lu);
            }
        }
        let (mut unzoned, mut rezoned) = (Vec::new(), Vec::new());
        for (bid, b) in self.buildings.iter() {
            if b.is_city_structure() || b.demolition.is_some() {
                continue;
            }
            let Some(l) = self.lots.get(b.lot).filter(|l| l.building == Some(bid)) else { continue };
            match of.get(&b.lot) {
                Some((true, None)) => unzoned.push(bid),
                Some((_, Some(lu))) if *lu != l.land_use && l.land_use != LandUse::Park && self.estate.rezoned.get(&b.lot).is_none_or(|r| r.to != *lu) => rezoned.push((bid, *lu)),
                _ => {}
            }
        }
        (unzoned, rezoned)
    }

    /// The zoning building `bid` no longer conforms to, and since when
    /// (None: it conforms).
    pub fn rezoned_of(&self, bid: BuildingId) -> Option<Rezoned> {
        let b = self.buildings.get(bid)?;
        self.estate.rezoned.get(&b.lot).copied()
    }

    /// "non-conforming: zoned Commercial since day 12" for the building
    /// card (None: it conforms).
    pub fn rezoned_note(&self, bid: BuildingId) -> Option<String> {
        let r = self.rezoned_of(bid)?;
        Some(format!("non-conforming: zoned {} since day {}", r.to.label(), r.day))
    }

    /// Midnight: a rezoned lot whose building has gone (or is coming down
    /// with nothing to follow) takes its new zone, as it is: its outline
    /// stays, its frontage is judged for the new use. This is how the new
    /// use arrives: through the sale, abandonment, fire or buy-out that
    /// took the old building. (A lot rezoned to park waits for the next
    /// rebuild, which lays the park out.)
    pub(in crate::world) fn settle_rezoned_lots(&mut self) {
        if self.estate.rezoned.is_empty() {
            return;
        }
        let all: Vec<(LotId, Rezoned)> = self.estate.rezoned.iter().map(|(l, r)| (*l, *r)).collect();
        let mut changed = false;
        for (lid, r) in all {
            let Some(l) = self.lots.get(lid) else {
                self.estate.rezoned.remove(&lid);
                continue;
            };
            let free = match l.building.and_then(|b| self.buildings.get(b)) {
                None => true,
                Some(b) => b.demolition.as_ref().is_some_and(|d| d.clear_lot),
            };
            if !free || r.to == LandUse::Park {
                continue;
            }
            self.estate.rezoned.remove(&lid);
            let rough = self.landscape.lot_ground_problem(&l.polygon, l.center).is_some();
            let zid = self.zones.insert(Zone { polygon: l.polygon.clone(), land_use: r.to });
            let fresh = make_lot(zid, r.to, l.polygon.clone(), l.center, &self.roads);
            let lot = &mut self.lots[lid];
            lot.zone = zid;
            lot.land_use = r.to;
            if let Some(f) = fresh {
                lot.corners = f.corners;
                lot.front_edge = f.front_edge;
                lot.front_dir = f.front_dir;
                lot.front_segment = f.front_segment;
                lot.front_t = f.front_t;
                lot.access_node = f.access_node;
                lot.car_segment = f.car_segment;
                lot.car_point = f.car_point;
                lot.landlocked = f.landlocked || rough;
            }
            for p in self.parcels.parcels.iter_mut().filter(|p| p.lot == Some(lid)) {
                p.land_use = Some(r.to);
            }
            changed = true;
        }
        if changed {
            // The app redraws lots and zoning on these.
            self.parcels.version += 1;
            self.events.push(SimEvent::LotsChanged);
        }
    }
}
