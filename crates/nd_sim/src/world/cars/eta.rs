//! [r26-traffic] (PT31-23) What a drive will take, the way a navigation
//! app says it: when someone weighs taking the car, the route is planned
//! on the lane graph with the drivers' own search (the very route the car
//! then follows when it pulls out) and timed at the speeds the roads make
//! now (`Traffic::route_eta_seconds`), plus the walk to the car and the
//! parking at the far end, planned too: the driver's own space, a car park
//! with room within a few minutes' walk, a free kerb slot by the door, and
//! only where none of those is there the hunt (what parking has cost
//! drivers there lately). This replaced the town-wide "drive overhead"
//! learned from finished drives (`CarStats::drive_overhead`, now a report
//! only): a few pathological drives (cars circling for hours, a delivered
//! pickup) poisoned it to two hours on Harvey's DC2, and almost nobody
//! drove.
//!
//! ETAs are kept a few clock minutes by the 100 m cells of the two ends
//! (`EtaCache`), so the many trips setting off from one block to another
//! in the same minutes plan one route between them.

use super::*;
use crate::vehicle::EtaKey;

/// The cells the ETA cache keys on, metres.
const ETA_CELL: f32 = 100.0;
/// How long a worked-out ETA stands, clock minutes (ticks).
pub(in crate::world) const ETA_TTL: u64 = 5;
/// The furthest walk from a car park a driver plans on, metres: about
/// five minutes on foot.
pub(in crate::world) const PLAN_LOT_WALK: f32 = 400.0;
/// Clock minutes to pull out, pull in and get out of the car.
const PARK_MINUTES: f32 = 4.0;
/// Clock minutes to make for a free kerb slot seen by the door (it may
/// be taken by the time they get there).
const KERB_FIND: f32 = 3.0;
/// The most minutes one parking adds to what parking is learned to cost
/// at a place, and the most a driver plans on losing to it: a hunt that
/// ran for hours is an accident, not what parking there costs.
pub(in crate::world) const PARKING_LEARN_CAP: f32 = 60.0;

/// [r26-traffic] Where a drive will end and what parking there costs.
#[derive(Clone, Copy, Debug)]
pub(in crate::world) struct ParkPlan {
    /// The point on a street the car drives to: the destination's own
    /// stop, or a car park's gate.
    pub stop: (SegmentId, Vec2),
    /// The car park it drives into (`Errand::ToLot`); `None`: the
    /// destination's own space, a kerb slot, or the hunt.
    pub lot: Option<BuildingId>,
    /// Clock minutes: pulling in and out, any hunt expected, and the walk
    /// from where it parks to the door.
    pub minutes: f32,
    /// The fee there.
    pub fee: f32,
}

/// [r26-traffic] ETAs worked out while weighing a trip, kept once the
/// choice is made (`World::keep_etas`).
pub(in crate::world) type EtaFresh = Vec<(EtaKey, f32)>;

fn eta_cell(p: Vec2) -> (i32, i32) {
    ((p.x / ETA_CELL).floor() as i32, (p.y / ETA_CELL).floor() as i32)
}

impl World {
    /// [r26-traffic] Where `driver` going to `target` (its door `door`)
    /// will park, as planned before setting off: the building's own space
    /// (or the car park it keeps), else whichever costs them less of a car
    /// park with room within `PLAN_LOT_WALK` (the walk and the fee) and a
    /// free kerb slot within `KERB_WALK` of the door; with neither, the
    /// destination's stop and the hunt there. `lots`: false keeps to the
    /// destination's stop (a school run's stop on the way, a car to a bus
    /// stop). `None` when the destination has no street to drive to.
    /// `leaving`: the car park the car stands in now (never planned: a
    /// drive out of a car park and back into it goes nowhere).
    pub(in crate::world) fn plan_parking(&self, driver: CitizenId, target: BuildingId, door: Vec2, lots: bool, leaving: Option<BuildingId>) -> Option<ParkPlan> {
        let lot = self.building_lot(target)?;
        let stop = (lot.car_segment?, lot.car_point);
        let walk = self.config.walk_speed.max(0.1);
        let on_foot = |p: Vec2| p.distance(door) * 1.25 / walk;
        // The building's own space, or its car park (as `private_arrived`).
        let own = self.park_car_park_for(target).unwrap_or(target);
        if let Some(at) = self.own_space_at(own) {
            let from = if at == target { door } else { self.building_lot(at).map_or(door, |l| l.center) };
            return Some(ParkPlan { stop, lot: None, minutes: PARK_MINUTES + on_foot(from), fee: 0.0 });
        }
        let money_w = self.money_weight(driver);
        let kerb = self.free_kerb_near(door, KERB_WALK).map(|k| KERB_FIND + PARK_MINUTES + on_foot(k.pos));
        let best_lot = if lots {
            self.buildings
                .iter()
                .filter_map(|(id, b)| {
                    let c = self.lots.get(b.lot)?.center;
                    (Some(id) != leaving && c.distance(door) <= PLAN_LOT_WALK && (self.lot_open(id) || self.spaces_to_let(id) > 0)).then(|| (id, PARK_MINUTES + on_foot(c), self.parking_fee_at(id)))
                })
                .min_by(|a, b| (a.1 + a.2 * money_w).total_cmp(&(b.1 + b.2 * money_w)))
                .and_then(|(id, minutes, fee)| Some(ParkPlan { stop: self.truck_stop(id)?, lot: Some(id), minutes, fee }))
        } else {
            None
        };
        Some(match (kerb, best_lot) {
            (Some(k), Some(l)) if l.minutes + l.fee * money_w < k => l,
            (Some(k), _) => ParkPlan { stop, lot: None, minutes: k, fee: 0.0 },
            (None, Some(l)) => l,
            (None, None) => {
                let own = self.citizens.get(driver).map_or(2.0, |c| 2.0 + c.commute.parking_pain * 10.0);
                ParkPlan { stop, lot: None, minutes: PARK_MINUTES + self.expected_parking(door, own), fee: 0.0 }
            }
        })
    }

    /// [r26-traffic] The route a car pulling out at `from` takes to `to`:
    /// exactly as `drive_from_spot_with` plans it (`either`: off either
    /// side of a two-way street, to either side at the far end).
    pub(in crate::world) fn drive_route(&self, from: (SegmentId, Vec2), to: (SegmentId, Vec2), either: bool) -> Option<(Vec<LaneId>, f32, f32)> {
        let best = if either { self.route_either_side(from.0, from.1, to.0, to.1) } else { None };
        best.or_else(|| self.route_any_lane(from.0, from.1, to.0, to.1))
    }

    /// [r26-traffic] Seconds to drive from `from` to `to` now, by the
    /// route the car would take (`drive_route`) at the roads' speeds now;
    /// a few minutes' old answer for the same two 100 m cells stands
    /// (`EtaCache`, and `fresh`: the ones worked out for this trip so far).
    /// `None`: no route.
    pub(in crate::world) fn drive_eta_secs(&self, from: (SegmentId, Vec2), to: (SegmentId, Vec2), either: bool, fresh: &mut EtaFresh) -> Option<f32> {
        let key = (eta_cell(from.1), eta_cell(to.1));
        if let Some(&(t, s)) = self.vehicles.eta.map.get(&key) {
            if self.clock.tick.saturating_sub(t) < ETA_TTL {
                return Some(s);
            }
        }
        if let Some(&(_, s)) = fresh.iter().find(|(k, _)| *k == key) {
            return Some(s);
        }
        let (route, s0, s1) = self.drive_route(from, to, either)?;
        let s = self.traffic.route_eta_seconds(&route, s0, s1);
        fresh.push((key, s));
        Some(s)
    }

    /// [r26-traffic] A drive in `driver`'s car `vid` (parked) to `target`
    /// (door `door`): the clock minutes at the wheel to where it will park,
    /// and the parking plan. `None` when no route reaches the destination.
    /// `lots` and `either` as `start_drive` will drive it (`plan_parking`,
    /// `drive_route`).
    pub(in crate::world) fn car_trip_eta(&self, driver: CitizenId, vid: VehicleId, target: BuildingId, door: Vec2, lots: bool, either: bool, fresh: &mut EtaFresh) -> Option<(f32, ParkPlan)> {
        let spot = *self.vehicles.cars.get(vid)?.spot()?;
        let from = self.spot_exit(&spot)?;
        let either = either && spot.kind != ParkKind::Ferry;
        let secs = self.config.traffic_seconds_per_tick.max(0.1);
        let plan = self.plan_parking(driver, target, door, lots, spot.building)?;
        if let Some(s) = self.drive_eta_secs(from, plan.stop, either, fresh) {
            return Some((s / secs, plan));
        }
        // No way into that car park: to the destination's stop, and the hunt.
        if plan.lot.is_some() {
            let plan = self.plan_parking(driver, target, door, false, None)?;
            return self.drive_eta_secs(from, plan.stop, either, fresh).map(|s| (s / secs, plan));
        }
        None
    }

    /// [r26-traffic] Seconds to drive from a point by a street (`from`,
    /// on the nearest street cars use) to `target`'s stop: a cab's ride.
    pub(in crate::world) fn point_eta_secs(&self, from: (SegmentId, Vec2), target: BuildingId, fresh: &mut EtaFresh) -> Option<f32> {
        let to = self.car_stop(target)?;
        self.drive_eta_secs(from, to, true, fresh)
    }

    /// [r26-traffic] Keep the ETAs a mode choice worked out, and once every
    /// `ETA_TTL` minutes forget the stale ones.
    pub(in crate::world) fn keep_etas(&mut self, fresh: EtaFresh) {
        let tick = self.clock.tick;
        let cache = &mut self.vehicles.eta;
        if tick.saturating_sub(cache.pruned) >= ETA_TTL {
            cache.map.retain(|_, v| tick.saturating_sub(v.0) < ETA_TTL);
            cache.pruned = tick;
        }
        for (k, s) in fresh {
            cache.map.insert(k, (tick, s));
        }
    }
}
