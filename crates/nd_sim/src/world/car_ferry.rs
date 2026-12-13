//! [r18-ferries] The car ferry's real traffic: residents' own cars and
//! emergency units cross to and from the islands on its deck.
//!
//! - **The queue**: a vehicle for the car ferry drives to the terminal (a
//!   trip like any other) and at the ramp leaves the road for the
//!   marshalling lanes (`Ports::car_queue`): rows beside the hall, nose to
//!   the water, the first in line nearest the boat (`lane_slot`). A boat
//!   for the far terminal takes them in order, emergency units first, as
//!   many as its deck holds besides the lorries (`ferry_load_cars`); the
//!   rest wait for the next. At the far pier each drives off the deck and
//!   on to where it was going (`ferry_unload_cars`). The lorries for the
//!   islands keep their own queue (`Ports::ferry_freight`) and are drawn
//!   in the lanes after the cars.
//! - **Residents' cars**: an islander (or a mainlander bound for an
//!   island) with the car parked near weighs driving it across
//!   (`car_ferry_option`: the drive to the ramp, the wait and sailing, the
//!   drive on, the car fare) against walking on. The driver sits in the car
//!   in the lanes and on the deck (`Activity::OnFerry`); the car is parked
//!   at the terminal (`ParkKind::Ferry`) while it waits, and aboard.
//! - **Emergency units**: a call on an island with no road from any free
//!   unit sends the nearest that can reach a car ferry across
//!   (`unit_ferry_route`), lights on to the ramp; a unit in the lanes gets
//!   a boat at once, day or night (`sailing_gap`), and goes aboard first.
//!   Back home, and with a patient for a hospital over the water, the same.
//!
//! Nothing here draws from the world's stream.

use super::*;
use crate::ports::{CarBound, Crossing, QueuedCar, RampUnit};
use crate::transit::{TransitLeg, TransitTrip};
use crate::citizens::TripMode;
use crate::ports::{self, ShipKind};
use crate::vehicle::{CarPlace, ParkKind, ParkSpot, VehicleId};

/// [r18-ferries] Metres between cars in a marshalling lane, lanes across,
/// and lanes on each side of the hall.
const LANE_PITCH: f32 = 5.6;
const LANE_GAP: f32 = 3.4;
const LANES_A_SIDE: usize = 3;
/// [r18-ferries] Minutes of marshalling and driving aboard the planner adds.
const RAMP_MINUTES: f32 = 4.0;
/// [r18-ferries] A car driven aboard that slot: on the deck (not drawn in
/// the lanes).
pub const ABOARD_SLOT: u16 = u16::MAX;

/// [r18-ferries] What stands in a terminal's lanes, for the renderer.
#[derive(Clone, Copy, Debug)]
pub enum LaneVehicle {
    /// A resident's car (drawn as parked: `ParkKind::Ferry`).
    Car(VehicleId),
    /// An emergency unit.
    Unit(crate::services::UnitId),
    /// A lorry for an island (`Ports::ferry_freight`, by index).
    Lorry(usize),
}

impl World {
    // ── the lanes ────────────────────────────────────────────────────────

    /// [r18-ferries] Place `k` in terminal `b`'s marshalling lanes: where
    /// a vehicle stands and its heading (nose to the water). The lanes run
    /// from the water's edge inland in rows on either side of the hall;
    /// past them the queue backs up along the access road.
    pub fn lane_slot(&self, b: BuildingId, k: usize) -> Option<(Vec2, f32)> {
        let p = self.ports.port_of(b)?;
        let (w, d) = p.kind.size();
        let nose = p.seaward.y.atan2(p.seaward.x);
        let per_lane = ((d - 8.0) / LANE_PITCH).floor().max(1.0) as usize;
        let lanes = 2 * LANES_A_SIDE;
        if k < per_lane * lanes {
            let lane = k / per_lane;
            let slot = k % per_lane;
            // Outermost lane first on the right, then the left.
            let side = if lane < LANES_A_SIDE { 1.0 } else { -1.0 };
            let u = side * (w * 0.5 - 2.5 - (lane % LANES_A_SIDE) as f32 * LANE_GAP);
            let v = d * 0.5 - 4.0 - slot as f32 * LANE_PITCH;
            return Some((p.center + p.along * u + p.seaward * v, nose));
        }
        // Backed up along the access road, inland from the gate.
        let [s0, s1] = p.road_line();
        let dir = (s1 - s0).normalize_or_zero();
        let back = (k - per_lane * lanes) as f32 * (LANE_PITCH + 0.6);
        let left = Vec2::new(-dir.y, dir.x);
        Some((s0 + dir * (4.0 + back) - left * 1.8, (-dir).y.atan2((-dir).x)))
    }

    /// [r18-ferries] Everything in terminal `b`'s lanes in queue order
    /// (emergency units, then cars by when they came, then lorries).
    pub fn lane_vehicles(&self, b: BuildingId) -> Vec<LaneVehicle> {
        let mut q: Vec<&QueuedCar> = self.ports.car_queue.iter().filter(|q| q.at == b && !q.aboard).collect();
        q.sort_by_key(|q| (!q.is_unit(), q.since));
        let mut out: Vec<LaneVehicle> = q
            .into_iter()
            .map(|q| match q.who {
                Crossing::Resident { car, .. } => LaneVehicle::Car(car),
                Crossing::Unit { unit, .. } => LaneVehicle::Unit(unit),
            })
            .collect();
        if self.ports.kind_of(b).is_some_and(|k| k.car_deck() > 0) {
            out.extend(self.ports.ferry_freight.iter().enumerate().filter(|(_, l)| l.at == b).map(|(i, _)| LaneVehicle::Lorry(i)));
        }
        out
    }

    /// [r18-ferries] Each lane vehicle of terminal `b` with its place (a
    /// lorry takes two).
    pub fn lane_poses(&self, b: BuildingId) -> Vec<(LaneVehicle, Vec2, f32)> {
        let mut k = 0;
        let mut out = Vec::new();
        for v in self.lane_vehicles(b) {
            let Some((p, h)) = self.lane_slot(b, k) else { break };
            out.push((v, p, h));
            k += if matches!(v, LaneVehicle::Lorry(_)) { 2 } else { 1 };
        }
        out
    }

    /// [r18-ferries] What lorry `i` of `Ports::ferry_freight` looks like
    /// standing in the lanes (as it will drive off the deck).
    pub fn lane_lorry_model(&self, i: usize) -> Option<crate::vehicle::VehicleModel> {
        let l = self.ports.ferry_freight.get(i)?;
        let to_site = self.buildings.get(l.cargo.to).is_some_and(|b| b.construction.is_some());
        let mut rng = crate::vehicle::model_rng(l.since, slotmap::Key::data(&l.cargo.to).as_ffi());
        Some(crate::vehicle::VehicleModel::for_cargo(l.cargo.resource, None, to_site, true, &mut rng))
    }

    /// [r18-ferries] Move everyone in terminal `b`'s lanes up to their
    /// places (after the front of the queue drove aboard, or one joined).
    fn relayout_lanes(&mut self, b: BuildingId) {
        for (v, p, h) in self.lane_poses(b) {
            match v {
                LaneVehicle::Car(vid) => {
                    if let Some(CarPlace::Parked(s)) = self.vehicles.cars.get_mut(vid).map(|c| &mut c.place) {
                        s.pos = p;
                        s.heading = h;
                    }
                }
                LaneVehicle::Unit(uid) => {
                    if let Some(u) = self.services.units.get_mut(uid) {
                        u.pos = p;
                        u.heading = h;
                    }
                }
                LaneVehicle::Lorry(_) => {}
            }
        }
        let n = self.ports.car_queue.iter().filter(|q| q.at == b && !q.aboard).count() as u32;
        let s = &mut self.ports.stats;
        s.car_queue_peak_today = s.car_queue_peak_today.max(n);
    }

    /// [r18-ferries] Join terminal `b`'s lanes for the boat to `to`.
    fn join_lanes(&mut self, at: BuildingId, to: BuildingId, who: Crossing) {
        let since = self.clock.tick;
        self.ports.car_queue.push(QueuedCar { at, to, since, who, aboard: false, ship: None });
        self.relayout_lanes(at);
    }

    // ── to the ramp ──────────────────────────────────────────────────────

    /// [r18-ferries] A vehicle at the end of its route that was driving to
    /// a terminal for the car ferry: off the road into the lanes. True when
    /// it was (called first in `step_traffic`).
    pub(in crate::world) fn car_reached_ramp(&mut self, car_id: crate::traffic::CarId) -> bool {
        if self.ports.car_bound.is_empty() && self.ports.ramp_units.is_empty() {
            return false;
        }
        // An emergency unit.
        if let Some(uid) = self.services.unit_of_car(car_id) {
            let Some(k) = self.ports.ramp_units.iter().position(|r| r.unit == uid) else { return false };
            let r = self.ports.ramp_units.remove(k);
            self.services.by_car.remove(&car_id);
            let Some(car) = self.traffic.remove_car(car_id) else { return true };
            if let Some(u) = self.services.units.get_mut(uid) {
                u.car = None;
                u.pos = car.pos;
                u.heading = car.heading;
            }
            if !self.buildings.contains_key(r.board) || !self.buildings.contains_key(r.alight) {
                // [RS5] A terminal went while it drove here: on to where it
                // was going by another way, else home. Not "on scene" at
                // the ramp, across the water from the call.
                if !self.drive_unit(uid, r.dest, r.siren) {
                    self.send_home(uid);
                }
                return true;
            }
            self.join_lanes(r.board, r.alight, Crossing::Unit { unit: uid, dest: r.dest, siren: r.siren });
            return true;
        }
        // A resident's own car.
        let Some(car) = self.traffic.cars.get(car_id) else { return false };
        let (cid, vid) = (car.citizen, car.owned);
        let Some(vid) = vid.filter(|v| self.vehicles.cars.contains_key(*v)) else { return false };
        let Some(board) = self.citizens.get(cid).and_then(|c| match c.activity {
            Activity::Driving { car, to: Some(b), .. } if car == car_id => Some(b),
            _ => None,
        }) else {
            return false;
        };
        let Some(k) = self.ports.car_bound.iter().position(|t| t.citizen == cid && t.board == board) else { return false };
        let t = self.ports.car_bound.remove(k);
        if !self.buildings.contains_key(t.alight) || !self.buildings.contains_key(t.target) {
            return false;
        }
        let Some(car) = self.traffic.remove_car(car_id) else { return true };
        let spot = ParkSpot { kind: ParkKind::Ferry, building: Some(board), pos: car.pos, heading: car.heading, since: self.clock.tick, ..Default::default() };
        self.park_at(vid, spot);
        let tick = self.clock.tick;
        if let Some(c) = self.citizens.get_mut(cid) {
            if c.commute.drive_since > 0 {
                c.commute.drive_minutes = tick.saturating_sub(c.commute.drive_since) as f32;
                c.commute.drive_since = 0;
            }
            c.pos = car.pos;
            c.prev_pos = car.pos;
            c.inside = None;
            c.activity = Activity::OnFerry { from: board, to: t.alight };
            c.transit = Some(TransitTrip { leg: TransitLeg::Ferry { board, alight: t.alight }, target: t.target, purpose: t.purpose, since: tick, bike: false });
            c.thought = "In the lanes for the car ferry.".to_string();
        }
        self.join_lanes(board, t.alight, Crossing::Resident { citizen: cid, car: vid });
        true
    }

    // ── on and off the deck ──────────────────────────────────────────────

    /// [r18-ferries] Car ferry `sid` at `at` sailing for `to`: the vehicles
    /// in the lanes for there drive aboard, emergency units first, then in
    /// the order they came, as many as the deck holds (the lorries already
    /// on it count). Drivers pay the car fare; their waits are timed.
    pub(in crate::world) fn ferry_load_cars(&mut self, sid: crate::ports::ShipId, at: BuildingId, to: BuildingId) {
        if self.ports.car_queue.is_empty() {
            return;
        }
        let Some(ship) = self.ports.ships.get(sid) else { return };
        if ship.kind != ShipKind::CarFerry {
            return;
        }
        let deck = self.ports.port_of(ship.port).map_or(0, |p| p.kind.car_deck());
        let room = deck.saturating_sub(ship.cars) as usize;
        if room == 0 {
            return;
        }
        let mut order: Vec<usize> = (0..self.ports.car_queue.len()).filter(|&i| {
            let q = &self.ports.car_queue[i];
            !q.aboard && q.at == at && q.to == to
        }).collect();
        if order.is_empty() {
            return;
        }
        order.sort_by_key(|&i| (!self.ports.car_queue[i].is_unit(), self.ports.car_queue[i].since, i));
        order.truncate(room);
        let tick = self.clock.tick;
        let hour = self.clock.minute_of_day() as u32 / 60;
        let name = self.buildings.get(at).map(|b| b.name.clone()).unwrap_or_default();
        let mut waits = Vec::new();
        for &i in &order {
            let q = &mut self.ports.car_queue[i];
            q.aboard = true;
            q.ship = Some(sid);
            let waited = tick.saturating_sub(q.since) as u32;
            waits.push(waited);
            match q.who {
                Crossing::Resident { citizen, car } => {
                    self.pay_city(Account::Person(citizen), Flow::BusFares, ports::CAR_FERRY_FARE, Some(Item::Building(at)));
                    self.ports.stats.ferry_fares_today += ports::CAR_FERRY_FARE;
                    self.ports.stats.resident_cars_ferried_today += 1;
                    self.ports.stats.own_trips_today += 1;
                    if let Some(c) = self.citizens.get_mut(citizen) {
                        c.remember(tick, format!("Drove onto the car ferry at {name}."));
                        c.thought = "On the car deck.".to_string();
                    }
                    if let Some(CarPlace::Parked(s)) = self.vehicles.cars.get_mut(car).map(|c| &mut c.place) {
                        s.slot = ABOARD_SLOT;
                        s.building = Some(to);
                    }
                }
                Crossing::Unit { .. } => self.ports.stats.units_ferried_today += 1,
            }
        }
        let n = order.len() as u32;
        self.ports.stats.cars_ferried_today += n;
        self.ports.stats.car_wait_min_today += waits.iter().sum::<u32>();
        if let Some(port) = self.ports.ports.values_mut().find(|p| p.building == Some(at)) {
            for w in waits {
                port.timeline.board(hour, 1, w);
            }
        }
        if let Some(s) = self.ports.ships.get_mut(sid) {
            s.cars += n;
        }
        self.relayout_lanes(at);
    }

    /// [r18-ferries] Car ferry `sid` alongside at `at`: the vehicles for
    /// here drive off the deck and on.
    pub(in crate::world) fn ferry_unload_cars(&mut self, sid: crate::ports::ShipId, at: BuildingId) {
        if self.ports.car_queue.is_empty() {
            return;
        }
        let (off, keep): (Vec<QueuedCar>, Vec<QueuedCar>) = std::mem::take(&mut self.ports.car_queue).into_iter().partition(|q| q.aboard && q.ship == Some(sid) && q.to == at);
        self.ports.car_queue = keep;
        if let Some(s) = self.ports.ships.get_mut(sid) {
            s.cars = s.cars.saturating_sub(off.len() as u32);
        }
        for q in off {
            self.drive_off_deck(q, at);
        }
    }

    /// [r18-ferries] A boat done (`step_ships`): anything still on its deck
    /// drives off at `port`.
    pub(in crate::world) fn ferry_deck_left(&mut self, sid: crate::ports::ShipId, port: BuildingId) {
        if !self.ports.car_queue.iter().any(|q| q.ship == Some(sid)) {
            return;
        }
        let (off, keep): (Vec<QueuedCar>, Vec<QueuedCar>) = std::mem::take(&mut self.ports.car_queue).into_iter().partition(|q| q.ship == Some(sid));
        self.ports.car_queue = keep;
        for q in off {
            self.drive_off_deck(q, port);
        }
    }

    /// [r18-ferries] Vehicle `q` off the deck at terminal `at`, on its way.
    fn drive_off_deck(&mut self, q: QueuedCar, at: BuildingId) {
        let Some((gate, heading)) = self.lane_slot(at, 0).or_else(|| self.building_entrance(at).map(|p| (p, 0.0))) else {
            self.lost_from_lanes(q);
            return;
        };
        match q.who {
            Crossing::Resident { citizen, car } => {
                if let Some(CarPlace::Parked(s)) = self.vehicles.cars.get_mut(car).map(|c| &mut c.place) {
                    *s = ParkSpot { kind: ParkKind::Ferry, building: Some(at), pos: gate, heading, since: self.clock.tick, ..Default::default() };
                }
                let Some(c) = self.citizens.get_mut(citizen) else { return };
                c.pos = gate;
                c.prev_pos = gate;
                c.inside = None;
                c.activity = Activity::Idle;
                let trip = c.transit.take();
                let Some(trip) = trip.filter(|t| self.buildings.contains_key(t.target)) else {
                    self.car_left_at_terminal(car, gate);
                    self.citizens[citizen].next_decision_tick = self.clock.tick + 1;
                    return;
                };
                if self.start_drive(citizen, car, trip.target, trip.purpose) {
                    return;
                }
                // No road on from here (the trip goes on by another boat,
                // or the street is cut): plan again from the terminal,
                // with the car standing there.
                self.travel_with(citizen, Some(trip.target), trip.purpose, true, false, true);
                if self.vehicles.cars.get(car).and_then(|c| c.spot()).is_some_and(|s| s.kind == ParkKind::Ferry && !self.ports.car_bound.iter().any(|b| b.citizen == citizen)) {
                    self.car_left_at_terminal(car, gate);
                }
            }
            Crossing::Unit { unit, dest, siren } => {
                let Some(u) = self.services.units.get_mut(unit) else { return };
                u.pos = gate;
                u.heading = heading;
                // A responder goes to the call as it is now.
                let to = match (u.state, u.incident) {
                    (crate::services::UnitState::Responding, Some(i)) => self.incident_access(i).unwrap_or(dest),
                    _ => dest,
                };
                if !self.drive_unit(unit, to, siren) {
                    self.park_at_station(unit);
                }
            }
        }
    }

    /// [r18-ferries] A resident's car that stays at the terminal (the
    /// driver went on another way): at the kerb nearby, else left in the
    /// terminal's lanes as it stands (still drawn there, still drivable).
    fn car_left_at_terminal(&mut self, car: VehicleId, at: Vec2) {
        if let Some(k) = self.free_kerb_near(at, 80.0) {
            let spot = self.kerb_spot(k);
            self.unpark(car);
            self.park_at(car, spot);
        } else if let Some(CarPlace::Parked(s)) = self.vehicles.cars.get_mut(car).map(|c| &mut c.place) {
            s.slot = 0;
        }
    }

    /// [r18-ferries] A vehicle whose terminal (or boat) is gone: a car
    /// stays where it stands and its driver goes on; a unit is back at
    /// its station.
    fn lost_from_lanes(&mut self, q: QueuedCar) {
        match q.who {
            Crossing::Resident { citizen, car } => {
                let pos = self.vehicles.cars.get(car).and_then(|c| c.spot()).map(|s| s.pos);
                if let Some(p) = pos {
                    self.car_left_at_terminal(car, p);
                }
                if let Some(c) = self.citizens.get_mut(citizen) {
                    c.transit = None;
                    c.activity = Activity::Idle;
                    c.next_decision_tick = self.clock.tick + 1;
                }
            }
            Crossing::Unit { unit, .. } => {
                if self.services.units.contains_key(unit) {
                    self.park_at_station(unit);
                }
            }
        }
    }

    /// [RS2] The longest an emergency unit (boats sail for it at once) and
    /// a resident (overnight, from the last boat to the first) wait in the
    /// lanes before they give up.
    pub(in crate::world) const LANES_UNIT_MAX: u64 = 6 * 60;
    pub(in crate::world) const LANES_RESIDENT_MAX: u64 = 12 * 60;

    /// [r18-ferries] After a load (the boats are not saved) and every half
    /// hour: vehicles on a deck whose boat is gone drive off at the far
    /// terminal; those for a terminal that is gone leave the lanes; trips
    /// to a ramp that never got there are forgotten.
    pub(in crate::world) fn car_queue_after_load(&mut self) {
        let tick = self.clock.tick;
        if !self.ports.car_queue.is_empty() {
            let ships = &self.ports.ships;
            let buildings = &self.buildings;
            // [RS2] And those in the lanes for a crossing that no longer
            // runs (no car link between the two terminals now), or that
            // have waited far too long: they would wait for ever.
            let links = &self.ports.links;
            let stale = |q: &QueuedCar| !q.aboard && (!links.iter().any(|l| l.cars && l.other(q.at) == Some(q.to)) || tick > q.since + if q.is_unit() { Self::LANES_UNIT_MAX } else { Self::LANES_RESIDENT_MAX });
            let (land, keep): (Vec<QueuedCar>, Vec<QueuedCar>) = std::mem::take(&mut self.ports.car_queue).into_iter().partition(|q| q.aboard && q.ship.is_none_or(|s| !ships.contains_key(s)) || !buildings.contains_key(q.at) || !buildings.contains_key(q.to) || stale(q));
            self.ports.car_queue = keep;
            for q in land {
                if q.aboard && self.buildings.contains_key(q.to) {
                    self.drive_off_deck(q, q.to);
                } else {
                    self.lost_from_lanes(q);
                }
            }
        }
        let citizens = &self.citizens;
        self.ports.car_bound.retain(|t| tick < t.since + 8 * 60 && citizens.get(t.citizen).is_some_and(|c| matches!(c.activity, Activity::Driving { .. } | Activity::Traveling { .. })));
        let units = &self.services.units;
        let traffic = &self.traffic;
        let driving = |r: &crate::ports::RampUnit| units.get(r.unit).is_some_and(|u| u.car.is_some_and(|c| traffic.cars.contains_key(c)));
        // [RS5] (r19-fix5) A unit still on the road to the ramp after 8 h
        // gives the crossing up and sets off again (on to its call another
        // way, else home): with its entry simply forgotten it drove on to
        // the ramp and was "on scene" there, across the water from the call.
        let late: Vec<crate::ports::RampUnit> = self.ports.ramp_units.iter().filter(|r| tick >= r.since + 8 * 60 && driving(r)).copied().collect();
        self.ports.ramp_units.retain(|r| tick < r.since + 8 * 60 && driving(r));
        for r in late {
            let Some(car_id) = self.services.units.get(r.unit).and_then(|u| u.car) else { continue };
            self.services.by_car.remove(&car_id);
            let car = self.traffic.remove_car(car_id);
            if let Some(u) = self.services.units.get_mut(r.unit) {
                u.car = None;
                if let Some(car) = car {
                    u.pos = car.pos;
                    u.heading = car.heading;
                }
            }
            if !self.drive_unit(r.unit, r.dest, r.siren) {
                self.send_home(r.unit);
            }
        }
    }

    /// [r18-ferries] Is unit `u` in a car ferry's lanes or on its deck (not
    /// free for another call meanwhile)? Matched by its kind, number and
    /// station, which no two units share.
    pub(in crate::world) fn unit_crossing_ref(&self, u: &crate::services::Unit) -> bool {
        self.ports.car_queue.iter().any(|q| matches!(q.who, Crossing::Unit { unit, .. } if self.services.units.get(unit).is_some_and(|x| x.number == u.number && x.station == u.station && x.kind == u.kind)))
    }

    // ── planning ─────────────────────────────────────────────────────────

    /// [r18-ferries] The car ferry crossings (board, alight, sailing
    /// minutes) a vehicle at `from` (a street point) could take to reach
    /// `to` (a street point) by road at both ends: car decks at both
    /// terminals, both working and on the roads. With the drive to the
    /// ramp's route; the nearest crossing first.
    fn car_crossings(&self, from: (SegmentId, Vec2), to: (SegmentId, Vec2), profile: crate::world::vehicles::VehicleProfile) -> Vec<(BuildingId, BuildingId, f32, (Vec<crate::traffic::LaneId>, f32, f32))> {
        let mut out = Vec::new();
        let road = |b: BuildingId| self.ports.port_of(b).is_some_and(|p| p.works() && p.road_connected);
        for l in self.ports.links.iter().filter(|l| l.cars) {
            for (x, y) in [(l.a, l.b), (l.b, l.a)] {
                if !road(x) || !road(y) {
                    continue;
                }
                let (Some(sx), Some(sy)) = (self.truck_stop(x), self.truck_stop(y)) else { continue };
                // [RS9] Streets apart (the far bank): no search.
                if !self.may_drive_between(from.0, sx.0) || !self.may_drive_between(sy.0, to.0) {
                    continue;
                }
                let Some(there) = self.plan_route(crate::world::vehicles::RouteRequest { from: (from.0, from.1), to: (sx.0, sx.1), profile: profile }) else { continue };
                if self.plan_route(crate::world::vehicles::RouteRequest { from: (sy.0, sy.1), to: (to.0, to.1), profile: profile }).is_none() {
                    continue;
                }
                out.push((x, y, self.sail_minutes(l.metres), there));
            }
        }
        out.sort_by(|a, b| a.3 .0.len().cmp(&b.3 .0.len()));
        out
    }

    /// [RS9] False only when the two street pieces lie on street networks
    /// that do not join (`drive_component`), so no route search between
    /// them can succeed: a whole-network failing search saved.
    pub(in crate::world) fn may_drive_between(&self, a: SegmentId, b: SegmentId) -> bool {
        let comp = |s: SegmentId| self.roads.try_segment(s).filter(|x| x.is_street()).and_then(|x| self.drive_component(x.a));
        // [r23-fix] And one way along the lanes: joined at the nodes is not
        // always drivable (a one-way slip off an island and no way back on).
        match (comp(a), comp(b)) {
            (Some(x), Some(y)) => x == y && self.traffic.net.may_reach(a, b),
            _ => true,
        }
    }

    /// [r18-ferries] Taking the car across: the walk to it, the drive to
    /// the ramp, the lanes, the wait and the sailing, the drive on, the car
    /// fare. Only where no road joins the car to the trip's end (an island)
    /// and a car ferry does.
    pub(in crate::world) fn car_ferry_option(&self, id: CitizenId, q: &crate::world::trips::TripQuery, car: VehicleId, at: Vec2) -> Option<crate::world::trips::ModeOption> {
        if !self.ports.links.iter().any(|l| l.cars) {
            return None;
        }
        let c = self.citizens.get(id)?;
        let spot = *self.vehicles.cars.get(car)?.spot()?;
        let from = self.spot_exit(&spot)?;
        let lot = self.building_lot(q.target)?;
        let to = (lot.car_segment?, lot.car_point);
        // A road there: no ferry wanted.
        // [r37-traffic] (#18) As this car may drive (`VehicleProfile`).
        let profile = crate::world::vehicles::VehicleProfile::of(crate::vehicle::VehicleRole::Private, self.vehicles.cars.get(car)?.model.body, None, false);
        if self.may_drive_between(from.0, to.0) && self.plan_route(crate::world::vehicles::RouteRequest { from: (from.0, from.1), to: (to.0, to.1), profile: profile }).is_some() {
            return None;
        }
        let secs = self.config.traffic_seconds_per_tick;
        let walk = self.config.walk_speed.max(0.1);
        let now = self.clock.minute_of_day() as u32;
        let mut best: Option<(f32, BuildingId, BuildingId)> = None;
        for (x, y, sail, _) in self.car_crossings(from, to, profile) {
            let (Some(px), Some(py)) = (self.building_entrance(x), self.building_entrance(y)) else { continue };
            let first = at.distance(q.from) / walk + spot.pos.distance(px) * 1.3 / (9.0 * secs);
            let Some(mut wait) = self.ferry_wait(x, y, now + first.ceil() as u32) else { continue };
            // A full deck's worth already in the lanes: the boat after.
            let deck = self.ports.kind_of(x).map_or(1, |k| k.car_deck().max(1));
            let ahead = self.ports.car_queue.iter().filter(|q| q.at == x && q.to == y && !q.aboard).count() as u32;
            wait += (ahead / deck) as f32 * self.ports.port_of(x).and_then(|p| p.ferry_headway_at(now)).unwrap_or(ports::FERRY_HEADWAY) as f32;
            let minutes = first + RAMP_MINUTES + wait + sail + py.distance(q.to) * 1.3 / (9.0 * secs) + 3.0;
            if best.is_none_or(|b| minutes < b.0) {
                best = Some((minutes, x, y));
            }
        }
        let (minutes, board, alight) = best?;
        if !matches!(q.purpose, Purpose::Home | Purpose::Work) && minutes > 150.0 {
            return None;
        }
        let [_, ambition, hedonism, _, _] = crate::vehicle::traits_of(c.seed);
        let money = ports::CAR_FERRY_FARE + q.from.distance(q.to) / 1000.0 * 0.5;
        let comfort = -4.0 - 8.0 * hedonism;
        let pain = c.commute.pain_of(TripMode::Ferry);
        let cost = trips::option_cost(minutes, trips::time_weight(ambition), money, self.money_weight(id), comfort, pain);
        Some(crate::world::trips::ModeOption { mode: TripMode::Ferry, minutes, money, comfort, pain, cost, plan: crate::world::trips::ModePlan::CarFerry { car, at, board, alight } })
    }

    /// [r18-ferries] Set off to take the car across: to the car (on foot,
    /// if it is not right here), then drive to `board`'s ramp. False when
    /// the car cannot get there after all.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn set_off_by_car_ferry(&mut self, id: CitizenId, car: VehicleId, at: Vec2, board: BuildingId, alight: BuildingId, target: BuildingId, purpose: Purpose, from: Vec2) -> bool {
        let since = self.clock.tick;
        self.ports.car_bound.retain(|t| t.citizen != id);
        self.ports.car_bound.push(CarBound { citizen: id, board, alight, target, purpose, since });
        if at.distance(from) > 25.0 {
            self.walk_to_car(id, car, at, board, Purpose::ToStop, from);
            return true;
        }
        if self.start_drive(id, car, board, Purpose::ToStop) {
            return true;
        }
        self.ports.car_bound.retain(|t| t.citizen != id);
        false
    }

    /// [r18-ferries] For an emergency unit from `from` to `to` with no road
    /// between: the drive to a car ferry's ramp that has a road on from the
    /// far side (route, start, end), and the crossing (board, alight).
    pub(in crate::world) fn unit_ferry_route(&self, from: (SegmentId, Vec2), to: (SegmentId, Vec2)) -> Option<(Vec<crate::traffic::LaneId>, f32, f32, BuildingId, BuildingId)> {
        if !self.ports.links.iter().any(|l| l.cars) {
            return None;
        }
        let (x, y, _, (lanes, s0, s1)) = self.car_crossings(from, to, crate::world::vehicles::VehicleProfile::of_role(crate::vehicle::VehicleRole::Emergency)).into_iter().next()?;
        (!lanes.is_empty()).then_some((lanes, s0, s1, x, y))
    }

    /// [r18-ferries] Unit `uid` has just been put on the road to a ramp:
    /// note where it is going on from there.
    pub(in crate::world) fn unit_to_ramp(&mut self, uid: crate::services::UnitId, board: BuildingId, alight: BuildingId, dest: (SegmentId, Vec2), siren: bool) {
        let since = self.clock.tick;
        self.ports.ramp_units.retain(|r| r.unit != uid);
        self.ports.ramp_units.push(RampUnit { unit: uid, board, alight, dest, siren, since });
    }

    /// [r18-ferries] Unit `uid` given a new route (or off the road): no
    /// longer on its way to a ramp, nor waiting in a lane.
    pub(in crate::world) fn unit_off_ramp(&mut self, uid: crate::services::UnitId) {
        self.ports.ramp_units.retain(|r| r.unit != uid);
        let before = self.ports.car_queue.len();
        let mut freed = Vec::new();
        self.ports.car_queue.retain(|q| {
            let mine = !q.aboard && matches!(q.who, Crossing::Unit { unit, .. } if unit == uid);
            if mine {
                freed.push(q.at);
            }
            !mine
        });
        if self.ports.car_queue.len() != before {
            for b in freed {
                self.relayout_lanes(b);
            }
        }
    }
}
