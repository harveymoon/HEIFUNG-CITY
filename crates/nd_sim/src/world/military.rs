//! [r34-offroad] The military base, the systems (`crate::military` holds the
//! data and its layout): placing it on the ground behind a street, stepping
//! it up (each step grows its footprint back and sideways from its gate,
//! buying out what grew there, as an airport's field takes its ground), its
//! lot in every rebuild, the fee it pays the city, its civilian jobs (real
//! jobs the job search fills; the forces pay the wages), its noise on the
//! land round it, the motor pool's runs into town, and the day's events
//! (convoys out to the map edge and back, exercises, Chinook flyovers).
//! The emergency airlift's Chinook takes off from and returns to its pads
//! when there is a base (`world/airlift.rs`).
//!
//! No draws from the world's stream: the day's event and the runs are
//! picked by hash.

use crate::world::vehicles::VehicleProfile;
use super::*;
use crate::military::{Base, EventKind, Flight, PartKind, MAX_EARTHWORK, PLACE_COST};
use crate::traffic::LaneId;
use crate::vehicle::{BodyType, Errand, Livery, VehicleClass, VehicleModel, VehicleRole};

/// Salt for the base's hashes.
const SALT: u64 = 0x3a11_7a2e;
/// The chance a day of each event by the base's step (more at a bigger
/// base): a convoy, an exercise, a flyover; otherwise a routine day.
const CONVOY_CHANCE: [f32; 4] = [0.08, 0.12, 0.16, 0.2];
const EXERCISE_CHANCE: [f32; 4] = [0.04, 0.06, 0.08, 0.1];
const FLYOVER_CHANCE: [f32; 4] = [0.1, 0.14, 0.18, 0.22];
/// The motor pool's runs into town an hour, 07:00 to 18:00, at each step
/// (an exercise doubles them).
const RUNS_PER_HOUR: [u8; 4] = [1, 1, 2, 3];
/// A convoy's lorries (and two more a step), when it leaves and comes back.
const CONVOY_LORRIES: u8 = 3;
const CONVOY_OUT_HOUR: u64 = 9;
const CONVOY_BACK_HOUR: u64 = 15;
/// When a flyover (and an exercise's sortie) takes off.
const FLYOVER_HOUR: u64 = 11;
const SORTIE_HOUR: u64 = 14;
/// Names for the base (fictional).
const NAMES: [&str; 10] = ["Camp Halvard", "Fort Ashby", "Camp Redmere", "Fort Calder", "Camp Thornfield", "Fort Ballard", "Camp Westerholt", "Fort Garrick", "Camp Eskdale", "Fort Morrow"];

/// [r34-offroad] The base's card for the inspector and the remote API.
#[derive(Clone, Debug, Serialize)]
pub struct BaseReport {
    pub name: String,
    pub step: u8,
    pub step_name: &'static str,
    pub size_m: [f32; 2],
    pub jobs: u16,
    pub workers: u16,
    pub fee_per_day: f32,
    pub fee_today: f32,
    pub fee_total: f32,
    pub noise_reach_m: f32,
    pub noise_weight: f32,
    pub fleet: u8,
    pub vehicles_out: usize,
    pub chinooks: u8,
    pub chinooks_up: usize,
    pub event: &'static str,
    pub runs_today: u32,
    pub runs_total: u32,
    pub convoys_total: u32,
    pub exercises_total: u32,
    pub flyovers_total: u32,
    pub upgrade_cost: Option<f32>,
    pub next_step: Option<&'static str>,
    pub upgrade_problem: Option<String>,
    /// [r42-hkbugs] What the next step buys out, for how much, and who
    /// must move, on top of `upgrade_cost`.
    pub upgrade_takes: Option<String>,
    pub placed_day: u64,
}

impl World {
    // ── placing and stepping up ─────────────────────────────────────────────

    /// [r34-offroad] Where a base for a click at `p` would stand: behind the
    /// street nearest `p` (within 150 m), its gate on that street, reaching
    /// back towards `p`. Err says why not.
    pub fn plan_military_base(&self, p: Vec2) -> Result<Base, String> {
        if self.military.base.is_some() {
            return Err("the city has its military base already: upgrade it instead".into());
        }
        let (sid, _, q) = self.roads.nearest_where(p, |s| s.is_street() && !s.fronts_nothing() && !s.bridge).ok_or("no street to put its gate on")?;
        if q.distance(p) > 150.0 {
            return Err("click within 150 m of a street: the gate goes on it".into());
        }
        let (a, b) = self.roads.segment_points(sid);
        let mut along = (b - a).normalize_or(Vec2::X);
        if (p - q).dot(Vec2::new(-along.y, along.x)) < 0.0 {
            along = -along;
        }
        let half = self.roads.segment(sid).corridor_half_width();
        let back = Vec2::new(-along.y, along.x);
        let h = crate::hash::mix(self.config.seed ^ SALT, ((q.x as i64 as u64) << 20) ^ (q.y as i64 as u64));
        let base = Base::new(NAMES[(h % NAMES.len() as u64) as usize].to_string(), q + back * (half + 1.0), along, self.clock.day());
        if let Some(why) = self.base_site_problem(&base, 1) {
            return Err(why);
        }
        if let Some(why) = self.cannot_pay("military base", PLACE_COST, &self.buy_outs_under(&base.footprint())) {
            return Err(format!("{why} (the city's share: its road, mains and land)"));
        }
        Ok(base)
    }

    /// Why `base` cannot stand at step `step` (None: it can): off the map,
    /// in the water, too hilly, a road across it, another structure or a
    /// city building on it. (Less what a street widened along it took, as its lot is:
    /// a base on a street of three lanes each way could never step up.)
    pub(in crate::world) fn base_site_problem(&self, base: &Base, step: u8) -> Option<String> {
        let fp = crate::zoning::beside_the_streets(base.corners_at(step), &self.roads).to_vec();
        let land = &self.landscape;
        let (label, w, d) = crate::military::STEPS[(step.clamp(1, 4) - 1) as usize];
        let mut heights = Vec::new();
        for i in 0..=8 {
            for j in 0..=6 {
                let q = base.world(Vec2::new(-w * 0.5 + w * i as f32 / 8.0, d * j as f32 / 6.0));
                if land.beyond_map_edge(q, -10.0) || (!land.is_flat() && !land.owns(q)) {
                    return Some(format!("a {} needs {w:.0} x {d:.0} m: it runs off the city's land here", label.to_lowercase()));
                }
                if !land.is_flat() && land.water_at(q).is_some() {
                    return Some(format!("the site runs into the water at ({:.0}, {:.0})", q.x, q.y));
                }
                heights.push(land.height(q));
            }
        }
        if !land.is_flat() {
            let (lo, hi) = heights.iter().fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(*h), hi.max(*h)));
            if hi - lo > MAX_EARTHWORK * 2.0 {
                return Some(format!("too hilly: the ground falls {:.0} m across the site (at most {:.0})", hi - lo, MAX_EARTHWORK * 2.0));
            }
        }
        if let Some(why) = self.road_under(crate::world::over_roads::Footprint::Area(&fp), "base", true) {
            return Some(why);
        }
        if self.facilities.values().any(|f| polygons_overlap(&f.footprint(), &fp)) || self.ports.ports.values().any(|o| polygons_overlap(&o.footprint(), &fp)) || self.airports.airports.values().any(|o| polygons_overlap(&o.footprint(), &fp)) {
            return Some("it would overlap a station, yard, dock or airport".into());
        }
        if !self.pillars.is_empty() && self.pillars_on(&fp) {
            return Some("a column of a raised road stands on the site".into());
        }
        let own = base.building;
        if let Some(b) = self.buildings_under(&fp).iter().filter(|(id, _)| Some(*id) != own).filter_map(|(id, _)| self.buildings.get(*id)).find(|b| Self::is_civic_structure(b)) {
            return Some(format!("{} stands on the site; bulldoze it first", b.name));
        }
        None
    }

    /// [r34-offroad] Put the military base down behind the street nearest
    /// `p` (see [`World::plan_military_base`]): what grew on the site is
    /// bought out, the city pays its share, and the base opens with its
    /// first step's jobs.
    pub fn place_military_base(&mut self, p: Vec2) -> Result<BuildingId, String> {
        let base = self.plan_military_base(p)?;
        // Its lot first: nothing is bought out or paid for a base that
        // finds no street to front.
        if self.base_lot_for(&base).is_none() {
            return Err("the base found no street to front".into());
        }
        for (_, lot) in self.buildings_under(&base.footprint()) {
            self.take_over_lot(lot, "a military base")?;
        }
        let name = base.name.clone();
        self.military.base = Some(base);
        self.relay_for_base();
        let Some(lot) = self.military.base.as_ref().and_then(|b| b.lot) else {
            self.military.base = None;
            self.relay_for_base();
            return Err("the base found no street to front".into());
        };
        // Paid once it stands.
        self.economy.debit_item(Flow::Construction, PLACE_COST, Item::Named("Military base".to_string()));
        let jobs = crate::military::JOBS[0];
        let id = self.place_special(lot, name, jobs, 0, |b| {
            b.military = true;
            b.floors = 2;
        });
        if let Some(b) = self.military.base.as_mut() {
            b.building = Some(id);
        }
        self.events.push(SimEvent::LotsChanged);
        Ok(id)
    }

    /// [r34-offroad] Step the base up: its footprint grows back and sideways
    /// from its gate (what grew there bought out), its jobs, fee, fleet,
    /// Chinooks and noise with it. The city pays its share
    /// (`military::UPGRADE_COST`).
    pub fn upgrade_military_base(&mut self) -> Result<String, String> {
        let base = self.military.base.as_ref().ok_or("there is no military base")?;
        let cost = base.upgrade_cost().ok_or("the base is at its last step")?;
        let (next, fp, own) = (base.step + 1, base.corners_at(base.step + 1).to_vec(), base.building);
        if let Some(why) = self.base_upgrade_problem() {
            return Err(why);
        }
        // The bigger lot first: nothing is bought out or paid for a step
        // that finds no street to front.
        let mut trial = self.military.base.clone().expect("the base");
        trial.step = next;
        if self.base_lot_for(&trial).is_none() {
            return Err("the bigger base would front no street".into());
        }
        for (id, lot) in self.buildings_under(&fp) {
            if Some(id) != own {
                self.take_over_lot(lot, "the military base")?;
            }
        }
        if let Some(b) = self.military.base.as_mut() {
            b.step = next;
        }
        self.relay_for_base();
        if self.military.base.as_ref().is_none_or(|b| b.lot.is_none()) {
            // Back to the step it was, on its old lot; nothing paid.
            if let Some(b) = self.military.base.as_mut() {
                b.step = next - 1;
            }
            self.relay_for_base();
            return Err("the bigger base would front no street".into());
        }
        self.economy.debit_item(Flow::Construction, cost, Item::Named("Military base upgrade".to_string()));
        let (lot, jobs, name, step) = {
            let b = self.military.base.as_ref().expect("the base");
            (b.lot, b.jobs(), b.name.clone(), b.step_name())
        };
        // Its building onto the bigger lot, with the step's jobs.
        if let (Some(bid), Some(lot)) = (own, lot) {
            if let Some(old) = self.buildings.get(bid).map(|b| b.lot).filter(|o| *o != lot) {
                if let Some(l) = self.lots.get_mut(old).filter(|l| l.building == Some(bid)) {
                    l.building = None;
                }
            }
            if let Some(b) = self.buildings.get_mut(bid) {
                b.lot = lot;
                b.jobs = jobs;
            }
            if let Some(l) = self.lots.get_mut(lot) {
                l.building = Some(bid);
            }
        }
        self.events.push(SimEvent::LotsChanged);
        Ok(format!("{name} stepped up to a {} for {cost:.0}: {jobs} civilian jobs", step.to_lowercase()))
    }

    /// Why the base cannot step up now (None: it can).
    pub fn base_upgrade_problem(&self) -> Option<String> {
        let base = self.military.base.as_ref()?;
        if base.step >= 4 {
            return Some("the base is at its last step".into());
        }
        // [r42-hkbugs] (B11) With what its new ground buys out.
        self.base_site_problem(base, base.step + 1).or_else(|| self.cannot_pay("bigger base", base.upgrade_cost()?, &self.base_upgrade_buys_out()))
    }

    /// [r42-hkbugs] The buildings on the ground the base's next step grows
    /// over.
    fn base_upgrade_buys_out(&self) -> Vec<BuildingId> {
        self.military.base.as_ref().filter(|b| b.step < 4).map_or(Vec::new(), |b| self.buy_outs_under(&b.corners_at(b.step + 1)))
    }

    /// The network and lots laid again round the base (a project, if any,
    /// set aside meanwhile, as placing an airport does).
    fn relay_for_base(&mut self) {
        let had_project = self.project.take();
        self.rebuild_from_master();
        self.project = had_project;
    }

    /// [r34-offroad] The lot the base stands on: its whole footprint,
    /// fronting its street at the gate (for the rebuild).
    pub(in crate::world) fn base_lot(&self) -> Option<Lot> {
        self.base_lot_for(self.military.base.as_ref()?)
    }

    /// The lot `base` would stand on (`base_lot`), for a base not yet set:
    /// less what a street widened along it took.
    fn base_lot_for(&self, base: &Base) -> Option<Lot> {
        let corners = crate::zoning::beside_the_streets(base.corners(), &self.roads);
        let probe = base.front - base.back() * 2.0;
        let (front_segment, front_t, q) = self.roads.nearest_street(probe)?;
        let car_point = self.roads.curb_toward(front_segment, q, probe);
        if q.distance(probe) > 40.0 {
            return None;
        }
        let half = base.size().0 * 0.5;
        let gate = corners.iter().map(|c| base.local(*c).y).fold(f32::MAX, f32::min);
        Some(Lot {
            zone: ZoneId::default(),
            land_use: LandUse::Civic,
            polygon: corners.to_vec(),
            corners,
            front_edge: [base.world(Vec2::new(-half, gate)), base.world(Vec2::new(half, gate))],
            center: base.center(),
            front_dir: -base.back(),
            front_segment,
            front_t,
            access_node: self.roads.nearest_endpoint(front_segment, front_t),
            building: None,
            landlocked: false,
            footfall_today: 0,
            footfall_hour: 0,
            car_segment: Some(front_segment),
            car_point,
            park: None,
            shore: Default::default(),
        })
    }

    /// [r34-offroad] Pull the base down: its vehicles drive off the map,
    /// the ground goes back to the plan.
    pub(in crate::world) fn bulldoze_base(&mut self, bid: BuildingId) -> Result<String, String> {
        let base = self.military.base.take().ok_or("no military base")?;
        for car in base.out {
            if self.traffic.cars.contains_key(car) {
                self.retire_vehicle(car);
            }
        }
        self.demolish(bid);
        self.relay_for_base();
        self.events.push(SimEvent::LotsChanged);
        Ok(format!("{} closed and cleared", base.name))
    }

    /// Is building `bid` the military base?
    pub fn is_military_base(&self, bid: BuildingId) -> bool {
        self.military.base.as_ref().is_some_and(|b| b.building == Some(bid))
    }

    fn base_open(&self) -> Option<BuildingId> {
        self.military.base.as_ref()?.building.filter(|b| self.buildings.get(*b).is_some_and(|x| x.operating()))
    }

    // ── the day ─────────────────────────────────────────────────────────────

    /// [r34-offroad] Midnight: the fee for the day into the treasury, and
    /// today's event drawn (by hash).
    pub(super) fn daily_military(&mut self) {
        let Some(bid) = self.base_open() else { return };
        let (day, seed) = (self.clock.day(), self.config.seed);
        let Some(base) = self.military.base.as_mut() else { return };
        let fee = base.fee_per_day();
        base.fee_today = fee;
        base.fee_total += fee;
        base.runs_today = 0;
        let i = (base.step.clamp(1, 4) - 1) as usize;
        let r = crate::hash::unit(crate::hash::mix(seed ^ SALT, day));
        base.event = if r < CONVOY_CHANCE[i] {
            EventKind::Convoy
        } else if r < CONVOY_CHANCE[i] + EXERCISE_CHANCE[i] {
            EventKind::Exercise
        } else if r < CONVOY_CHANCE[i] + EXERCISE_CHANCE[i] + FLYOVER_CHANCE[i] {
            EventKind::Flyover
        } else {
            EventKind::Routine
        };
        base.event_day = day;
        let (event, name, at) = (base.event, base.name.clone(), base.gate());
        // In lieu of rates (the forces' ground is not taxed): its own
        // ledger line, itemised under the base.
        self.economy.credit_item(Flow::Fees, fee, Item::Building(bid));
        if event != EventKind::Routine {
            self.events.push(SimEvent::Airlift { at, text: format!("{name}: {} today.", event.label().to_lowercase()) });
        }
    }

    /// [r34-offroad] The hour (at :31): the motor pool's runs into town, a
    /// convoy out or back, a Chinook up; the fleet's list kept.
    pub(super) fn hourly_military(&mut self) {
        let Some(bid) = self.base_open() else { return };
        let hour = self.clock.minute_of_day() / 60;
        let tick = self.clock.tick;
        let Some(base) = self.military.base.as_mut() else { return };
        let (event, step) = (base.event, base.step);
        // Forget vehicles no longer on the road and flights landed.
        let cars = &self.traffic.cars;
        base.out.retain(|c| cars.get(*c).is_some_and(|x| x.role == VehicleRole::Military));
        base.flights.retain(|f| tick < f.end_tick());
        // Routine runs into town and back.
        if (7..18).contains(&hour) {
            let n = RUNS_PER_HOUR[(step.clamp(1, 4) - 1) as usize] * if event == EventKind::Exercise { 2 } else { 1 };
            for k in 0..n {
                self.send_base_run(bid, k as u64);
            }
        }
        if matches!(event, EventKind::Convoy | EventKind::Exercise) && hour == CONVOY_OUT_HOUR {
            let sent = self.send_convoy_out(bid, CONVOY_LORRIES + 2 * step);
            if let Some(b) = self.military.base.as_mut().filter(|_| sent > 0) {
                b.convoy_back = Some((sent, (CONVOY_BACK_HOUR * 60) as u32));
                b.convoys_total += 1;
                if event == EventKind::Exercise {
                    b.exercises_total += 1;
                }
            }
        }
        let back_due = self.military.base.as_ref().and_then(|b| b.convoy_back).is_some_and(|(_, at)| hour * 60 >= at as u64);
        if back_due {
            self.recall_base_convoy();
        }
        if (event == EventKind::Flyover && hour == FLYOVER_HOUR) || (event == EventKind::Exercise && hour == SORTIE_HOUR) {
            self.base_flyover();
        }
    }

    /// One of the motor pool's vehicles out to a business in town (picked
    /// by hash) and back to the base (`Errand::Haul`, then `send_back`).
    /// True when it set off.
    fn send_base_run(&mut self, bid: BuildingId, k: u64) -> bool {
        let Some(base) = self.military.base.as_ref() else { return false };
        if base.out.len() >= base.fleet() as usize {
            return false;
        }
        let Some(from) = self.truck_stop(bid) else { return false };
        let n = self.buildings.len();
        if n < 2 {
            return false;
        }
        let h = crate::hash::mix(self.config.seed ^ SALT ^ 0x52_55_4e, self.clock.tick.wrapping_mul(31).wrapping_add(k));
        let start = (h % n as u64) as usize;
        let Some(dest) = self.buildings.iter().cycle().skip(start).take(n.min(64)).find(|(id, b)| *id != bid && b.operating() && b.business().is_some()).map(|(id, _)| id) else { return false };
        let Some(to) = self.truck_stop(dest) else { return false };
        // [r37-traffic] (#18) As the motor pool may drive (`VehicleProfile`).
        let offroad = VehicleProfile::of_role(VehicleRole::Military).offroad;
        let Some((route, s0, s1)) = self.traffic.net.find_route_for(from.0, from.1, to.0, to.1, offroad) else { return false };
        self.put_military_vehicle(route, s0, s1, h % 3 == 0, Errand::Haul { base: Some(bid) }, h);
        if let Some(b) = self.military.base.as_mut() {
            b.runs_today += 1;
            b.runs_total += 1;
        }
        true
    }

    /// A military lorry (or a utility 4x4) on `route`, drab olive, kept on
    /// the base's list.
    fn put_military_vehicle(&mut self, route: Vec<LaneId>, s0: f32, s1: f32, lorry: bool, errand: Errand, h: u64) -> CarId {
        let car = self.traffic.spawn_vehicle(VehicleRole::Military, CitizenId::default(), None, route, s0, s1, 0);
        let body = match (lorry, h % 2) {
            (true, 0) => BodyType::Curtainsider,
            (true, _) => BodyType::Flatbed,
            (false, _) => BodyType::Suv,
        };
        let mut m = VehicleModel::new(VehicleClass::Mid, body);
        m.livery = Livery::Military;
        m.wear = (h % 2) as u8;
        if let Some(c) = self.traffic.cars.get_mut(car) {
            c.model = m;
            c.errand = errand;
        }
        if let Some(b) = self.military.base.as_mut() {
            b.out.push(car);
        }
        car
    }

    /// [r34-offroad] A motor-pool vehicle at the end of its route: from a
    /// run in town it heads back to the gate; back at the gate it drives
    /// into its bay (off the road; `parked_base_vehicles` draws it). Never
    /// counted in a business's fleet (`Vehicles::fleet_parked`). A
    /// convoy gone off the map goes by its errand (false).
    pub(in crate::world) fn military_car_arrived(&mut self, car_id: CarId) -> bool {
        let Some(car) = self.traffic.cars.get(car_id) else { return true };
        match car.errand {
            Errand::Haul { base } => {
                self.send_back(car_id, base);
                true
            }
            Errand::Return(_) => {
                self.traffic.remove_car(car_id);
                true
            }
            _ => false,
        }
    }

    /// A convoy of `n` lorries from the gate out to the nearest map exit
    /// (gone off the map there, `Errand::Out`). How many set off.
    fn send_convoy_out(&mut self, bid: BuildingId, n: u8) -> u8 {
        let Some(from) = self.truck_stop(bid) else { return 0 };
        let Some((route, s0, s1)) = self.route_out(from, from.1, VehicleProfile::of_role(VehicleRole::Military).offroad) else { return 0 };
        for k in 0..n {
            // One behind the other down the first lane.
            let s = (s0 - 14.0 * k as f32).max(0.0);
            self.put_military_vehicle(route.clone(), s, s1, true, Errand::Out, k as u64 * 2);
        }
        n
    }

    /// The convoy's `n` lorries in from the map edge nearest the base,
    /// back to the gate (`Errand::Return`).
    fn bring_convoy_back(&mut self, bid: BuildingId, n: u8) {
        let Some(to) = self.truck_stop(bid) else { return };
        let (entries, _) = self.highway_ends();
        let mut starts: Vec<(f32, SegmentId, Vec2)> = entries.iter().map(|&(nd, s)| (self.roads.node(nd).pos.distance(to.1), s, self.roads.node(nd).pos)).collect();
        // Or any road end at the city's edge.
        for (nd, s) in self.street_leaves() {
            starts.push((self.roads.node(nd).pos.distance(to.1) + 1.0, s, self.roads.node(nd).pos));
        }
        starts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let offroad = VehicleProfile::of_role(VehicleRole::Military).offroad;
        let Some((route, s0, s1)) = starts.iter().find_map(|&(_, s, p)| self.traffic.net.find_route_for(s, p, to.0, to.1, offroad)) else { return };
        for k in 0..n {
            let s = (s0 - 14.0 * k as f32).max(0.0);
            self.put_military_vehicle(route.clone(), s, s1, true, Errand::Return(bid), k as u64 * 2);
        }
    }

    /// A Chinook up from a free pad on a loop over the town and back. True
    /// when one took off.
    pub fn base_flyover(&mut self) -> bool {
        let Some((pad, _)) = self.free_base_pad() else { return false };
        // Over two places in town and its middle, by hash.
        let lots: Vec<Vec2> = self.lots.values().map(|l| l.center).collect();
        if lots.is_empty() {
            return false;
        }
        let mid = lots.iter().fold(Vec2::ZERO, |a, p| a + *p) / lots.len() as f32;
        let h = crate::hash::mix(self.config.seed ^ SALT ^ 0xF1, self.clock.tick);
        let pick = |k: u64| lots[(crate::hash::mix(h, k) % lots.len() as u64) as usize];
        let waypoints = vec![pick(1), mid, pick(2)];
        let tick = self.clock.tick;
        let Some(b) = self.military.base.as_mut() else { return false };
        b.flights.push(Flight { pad, started: tick, waypoints });
        b.flyovers_total += 1;
        true
    }

    /// The Chinooks standing on their pads now: (pad index, where).
    pub fn parked_chinooks(&self) -> Vec<(usize, Vec2)> {
        let Some(base) = self.military.base.as_ref() else { return Vec::new() };
        if self.base_open().is_none() {
            return Vec::new();
        }
        let tick = self.clock.tick;
        base.pads()
            .into_iter()
            .enumerate()
            .filter(|(k, _)| !base.flights.iter().any(|f| f.pad as usize == *k && tick < f.end_tick()) && !self.airlifts.iter().any(|a| a.pad == Some(*k as u8)))
            .collect()
    }

    /// How many of the motor pool's vehicles are in their bays now (the
    /// fleet less those out): the first that many of `Base::bays`.
    pub fn base_vehicles_home(&self) -> usize {
        self.military.base.as_ref().map_or(0, |b| (b.fleet() as usize).saturating_sub(b.out.len()))
    }

    /// The motor pool's vehicles in their bays now: (where, heading, a
    /// lorry? `military::bay_holds_lorry`).
    pub fn parked_base_vehicles(&self) -> Vec<(Vec2, f32, bool)> {
        let Some(base) = self.military.base.as_ref() else { return Vec::new() };
        base.bays().into_iter().take(self.base_vehicles_home()).enumerate().map(|(i, (p, h))| (p, h, crate::military::bay_holds_lorry(i))).collect()
    }

    /// A free pad and its Chinook (None: no base, or every Chinook is up).
    pub(in crate::world) fn free_base_pad(&self) -> Option<(u8, Vec2)> {
        self.parked_chinooks().into_iter().next().map(|(k, p)| (k as u8, p))
    }

    /// [r34-offroad] The base's noise on the land round it.
    pub(super) fn splat_military(&self, b: &mut LandValueBuilder) {
        if self.base_open().is_none() {
            return;
        }
        let Some(base) = self.military.base.as_ref() else { return };
        let (r, w) = base.noise();
        b.channel(crate::land_value::Channel::Other);
        b.splat_nuisance(base.center(), r, w);
    }

    /// [r34-offroad] The base's card.
    pub fn base_report(&self) -> Option<BaseReport> {
        let b = self.military.base.as_ref()?;
        let workers = b.building.and_then(|x| self.buildings.get(x)).map_or(0, |x| x.workers.len() as u16);
        let (r, w) = b.noise();
        let up = (b.chinooks() as usize).saturating_sub(self.parked_chinooks().len());
        Some(BaseReport {
            name: b.name.clone(),
            step: b.step,
            step_name: b.step_name(),
            size_m: [b.size().0, b.size().1],
            jobs: b.jobs(),
            workers,
            fee_per_day: b.fee_per_day(),
            fee_today: b.fee_today,
            fee_total: b.fee_total,
            noise_reach_m: r,
            noise_weight: w,
            fleet: b.fleet(),
            vehicles_out: b.out.len(),
            chinooks: b.chinooks(),
            chinooks_up: up,
            event: b.event.label(),
            runs_today: b.runs_today,
            runs_total: b.runs_total,
            convoys_total: b.convoys_total,
            exercises_total: b.exercises_total,
            flyovers_total: b.flyovers_total,
            upgrade_cost: b.upgrade_cost(),
            next_step: (b.step < 4).then(|| crate::military::STEPS[b.step as usize].0),
            upgrade_problem: self.base_upgrade_problem().filter(|_| b.step < 4),
            upgrade_takes: self.takes_line(&self.base_upgrade_buys_out()),
            placed_day: b.placed_day,
        })
    }

    /// [r34-offroad] Set today's event now (the remote API): a convoy or an
    /// exercise sets off on the next hour it is due, a flyover now.
    pub fn set_base_event(&mut self, kind: EventKind) -> Result<(), String> {
        let day = self.clock.day();
        let b = self.military.base.as_mut().ok_or("there is no military base")?;
        b.event = kind;
        b.event_day = day;
        if kind == EventKind::Flyover && !self.base_flyover() {
            return Err("every Chinook is up".into());
        }
        Ok(())
    }

    /// [r34-offroad] A convoy out now (the remote API): its lorries leave
    /// the gate for the map edge and come back two hours on.
    pub fn send_base_convoy(&mut self) -> Result<u8, String> {
        let b = self.military.base.as_ref().ok_or("there is no military base")?;
        let (bid, step) = (b.building.ok_or("the base has no building")?, b.step);
        let n = self.send_convoy_out(bid, CONVOY_LORRIES + 2 * step);
        if n == 0 {
            return Err("no road from the gate to the map edge".into());
        }
        let back = (self.clock.minute_of_day() / 60 + 2).min(23);
        if let Some(b) = self.military.base.as_mut() {
            b.convoy_back = Some((n, (back * 60) as u32));
            b.convoys_total += 1;
        }
        Ok(n)
    }

    /// [r34-offroad] The convoy due back, now. How many lorries.
    pub fn recall_base_convoy(&mut self) -> u8 {
        let Some(bid) = self.military.base.as_ref().and_then(|b| b.building) else { return 0 };
        let Some((n, _)) = self.military.base.as_mut().and_then(|b| b.convoy_back.take()) else { return 0 };
        self.bring_convoy_back(bid, n);
        n
    }

    /// Where the base's parts stand, for the renderer: (kind, centre, size,
    /// yaw of its frame, storeys) in the world.
    pub fn base_parts(&self) -> Vec<(PartKind, Vec2, Vec2, f32, u8)> {
        let Some(b) = self.military.base.as_ref() else { return Vec::new() };
        let yaw = b.along.y.atan2(b.along.x);
        b.layout().into_iter().map(|p| (p.kind, b.world(p.at), p.size, yaw, p.floors)).collect()
    }
}
