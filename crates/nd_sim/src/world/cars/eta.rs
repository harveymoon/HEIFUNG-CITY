//! [r26-traffic] (PT31-23) What a drive will take, the way a navigation
//! app says it: when someone weighs taking the car, the route is planned
//! on the lane graph with the drivers' own search (the route the car then
//! follows when it pulls out, or a shorter one off the far side of a quiet
//! street) and timed at the speeds the roads make
//! now (`Traffic::route_eta_seconds`), plus the walk to the car and the
//! parking at the far end, planned too: the driver's own space, a car park
//! with room within a few minutes' walk, a free kerb slot by the door, and
//! only where none of those is there the hunt (what parking has cost
//! drivers there lately). This replaced the town-wide "drive overhead"
//! learned from finished drives (deleted in r28-hygiene): a few pathological drives (cars circling for hours, a delivered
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
pub(in crate::world) const ETA_TTL: u64 = 10;
/// Clock minutes to pull out, pull in and get out of the car.
const PARK_MINUTES: f32 = 4.0;
/// The most minutes one parking adds to what parking is learned to cost
/// at a place, and the most a driver plans on losing to it: a hunt that
/// ran for hours is an accident, not what parking there costs.
pub(in crate::world) const PARKING_LEARN_CAP: f32 = 60.0;

/// Ticks (clock minutes) a lane's driven time stays news: after that the
/// lane is read from the cars on it now alone.
pub(in crate::world) const LANE_FRESH: u64 = 30;
/// Weight of each vehicle's time in its lane's running mean, and in its
/// usual time.
const LANE_RATE: f32 = 0.35;
const USUAL_RATE: f32 = 0.05;
/// How much a lane's usual time counts where it has no fresh one.
const USUAL_WEIGHT: f32 = 0.5;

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
    /// (or the car park it keeps), else whichever costs them less
    /// (`ParkOption::decide`, the cost and reach used on arrival) of a car park with room within
    /// `LOT_WALK` and a free kerb slot within `KERB_WALK` of the door; with neither, the
    /// destination's stop and the hunt there. `lots`: false keeps to the
    /// destination's stop (a school run's stop on the way, a car to a bus
    /// stop). `None` when the destination has no street to drive to.
    /// `leaving`: the car park the car stands in now (never planned: a
    /// drive out of a car park and back into it goes nowhere).
    pub(in crate::world) fn plan_parking(&self, driver: CitizenId, target: BuildingId, door: Vec2, lots: bool, leaving: Option<BuildingId>) -> Option<ParkPlan> {
        let lot = self.building_lot(target)?;
        let stop = (lot.car_segment?, lot.car_point);
        let for_home = self.citizens.get(driver).is_some_and(|c| c.home == Some(target));
        if let Some(at) = self.own_space_for(target, for_home) {
            let from = if at == self.host_of(target) { door } else { self.building_lot(at).map_or(door, |l| l.center) };
            return Some(ParkPlan { stop, lot: None, minutes: PARK_MINUTES + self.park_walk(from, door), fee: 0.0 });
        }
        // The kerb first: it wins a tie. (The drive to each is the rest of
        // the trip's ETA, planned to the one picked.)
        let kerb = self.free_kerb_near(door, KERB_WALK).map(|k| self.kerb_option(k, door, false));
        let car_parks = lots.then(|| self.lots_near(door, leaving, for_home)).into_iter().flatten();
        Some(match ParkOption::decide(kerb.into_iter().chain(car_parks).map(|o| (o, 0.0, ())), self.money_weight(driver)) {
            Some((o, ())) => {
                let (stop, lot) = match o.place {
                    ParkPlace::Kerb(_) => (stop, None),
                    ParkPlace::Lot(b, gate) => (gate, Some(b)),
                };
                ParkPlan { stop, lot, minutes: PARK_MINUTES + o.walk + o.risk, fee: o.fee }
            }
            None => {
                let own = self.citizens.get(driver).map_or(2.0, |c| 2.0 + c.commute.parking_pain * 10.0);
                ParkPlan { stop, lot: None, minutes: PARK_MINUTES + self.expected_parking(door, own), fee: 0.0 }
            }
        })
    }

    /// [r26-traffic] The route a private car pulling out at `from` takes
    /// to `to` (`either`: it may use either side of the street): the one
    /// `plan_route` gives the ETA and the drive alike. (Tests compare the
    /// ETA's route with it.)
    #[cfg(test)]
    pub(in crate::world) fn drive_route(&self, from: (SegmentId, Vec2), to: (SegmentId, Vec2), either: bool) -> Option<(Vec<LaneId>, f32, f32)> {
        self.plan_route(RouteRequest { from, to, profile: VehicleProfile::of(crate::vehicle::VehicleRole::Private, crate::vehicle::BodyType::Sedan, None, either) })
    }

    /// [r26-traffic] Every tick: the lanes the vehicles on the road drove
    /// end to end since the last, timed (`EtaCache::lanes`). What the ETA
    /// reads besides the cars on each lane now: the queues that discharge
    /// slowly, the gaps at a give-way, the pedestrians at the crossings,
    /// the jam that will have built by the time the driver gets there.
    pub(in crate::world) fn clock_lanes(&mut self) {
        self.follow_lanes();
        let tick = self.clock.tick;
        let secs = self.config.traffic_seconds_per_tick;
        let net = &self.traffic.net;
        let cache = &mut self.vehicles.eta;
        // Bound to the network as built now (`follow_lanes`).
        let seen_on = std::mem::take(cache.on.for_net(net));
        let lanes = cache.lanes.for_net(net);
        let usual = cache.usual.for_net(net);
        let mut on = std::collections::BTreeMap::new();
        for (id, c) in self.traffic.cars.iter() {
            let Some(&lane) = c.route.get(c.idx) else { continue };
            let seen = seen_on.get(&id).copied();
            let entry = match seen {
                Some((l, t, whole)) if l == lane => (l, t, whole),
                Some((l, t, whole)) => {
                    // Onto the next lane of its route: the last one timed,
                    // when it was driven from its start (not changed into
                    // beside, not pulled out onto, not left mid-way).
                    let next = net.lanes.get(l as usize).is_some_and(|x| x.next.contains(&lane));
                    if whole && next && !c.entering && !c.bay {
                        let took = (tick.saturating_sub(t)) as f32 * secs;
                        let e = lanes.entry(l).or_insert((took, tick));
                        e.0 += (took - e.0) * LANE_RATE;
                        e.1 = tick;
                        let u = usual.entry(l).or_insert(took);
                        *u += (took - *u) * USUAL_RATE;
                    }
                    (lane, tick, next)
                }
                None => (lane, tick, false),
            };
            on.insert(id, entry);
        }
        *cache.on.for_net(net) = on;
        if tick % LANE_FRESH == 0 {
            lanes.retain(|_, v| tick.saturating_sub(v.1) < LANE_FRESH);
        }
    }

    /// [r32-ids] (#16) The learned lane times follow the lanes as built
    /// now: after a rebuild each lane's times (fresh and usual), and each
    /// vehicle's timing of the lane it is on, go to the new lane with the
    /// same lasting key (`LaneNetwork::lane_ways`: the same street piece,
    /// way and lane, or the same turn between them); those of lanes that
    /// are gone are forgotten. Maps not yet bound (a game just loaded) are
    /// this network's as they are. Run when the lanes are built on a load
    /// and before each tick's timing (`clock_lanes`).
    pub(in crate::world) fn follow_lanes(&mut self) {
        use crate::traffic::{LaneWay, RoadLaneWay};
        let net = &self.traffic.net;
        let cache = &mut self.vehicles.eta;
        if cache.ways.version() == Some(net.version) {
            return;
        }
        // [r38-traffic] A turn ends where the street after it begins: what
        // the junction at that street's far end looks like is no part of it
        // (a change there made the turn's learned time start afresh).
        let turn = |w: LaneWay| match w {
            LaneWay::Turn(a, b) => LaneWay::Turn(a, RoadLaneWay { end: Default::default(), ..b }),
            w => w,
        };
        let new_ways: Vec<LaneWay> = net.lane_ways(&self.roads).into_iter().map(turn).collect();
        let new_id = crate::traffic::new_index(&new_ways);
        let mut old_ways = Vec::new();
        cache.ways.rebind(net, |old| {
            old_ways = old;
            new_ways.clone()
        });
        let to_new = |l: crate::traffic::LaneId| old_ways.get(l as usize).and_then(|w| new_id.get(w)).copied();
        if cache.lanes.version().is_some() {
            cache.lanes.rebind(net, |old| old.into_iter().filter_map(|(l, v)| Some((to_new(l)?, v))).collect());
        }
        if cache.usual.version().is_some() {
            cache.usual.rebind(net, |old| old.into_iter().filter_map(|(l, v)| Some((to_new(l)?, v))).collect());
        }
        if cache.on.version().is_some() {
            cache.on.rebind(net, |old| old.into_iter().filter_map(|(car, (l, t, whole))| Some((car, (to_new(l)?, t, whole)))).collect());
        }
        cache.lanes.for_net(net);
        cache.usual.for_net(net);
        cache.on.for_net(net);
    }

    /// [r26-traffic] Seconds to drive `route` now: each lane at the
    /// speeds and queues on it now (`Traffic::route_eta_seconds`), blended
    /// with the time vehicles lately took to drive it end to end, the
    /// fresher the more (`clock_lanes`).
    pub(in crate::world) fn route_eta(&self, route: &[LaneId], s0: f32, s1: f32) -> f32 {
        let live = self.traffic.route_eta_seconds(route, s0, s1);
        let tick = self.clock.tick;
        let net = &self.traffic.net;
        // Lane times learned on another network (rebuilt this tick, before
        // `clock_lanes` carries them over) are for other lanes.
        let eta = &self.vehicles.eta;
        let (Some(lanes), Some(usual)) = (eta.lanes.get(net), eta.usual.get(net)) else {
            return live;
        };
        let last = route.len().saturating_sub(1);
        let mut adjust = 0.0;
        for (k, &l) in route.iter().enumerate() {
            let Some(lane) = net.lanes.get(l as usize) else { continue };
            if k > 0 && net.lanes[route[k - 1] as usize].is_beside(l) {
                continue;
            }
            // A fresh time, the fresher the more; else the lane's usual
            // time, half trusted; else the cars on it now alone.
            let fresh = lanes.get(&l).filter(|(_, at)| tick.saturating_sub(*at) < LANE_FRESH).map(|&(took, at)| (took, 1.0 - tick.saturating_sub(at) as f32 / LANE_FRESH as f32));
            let Some((took, w)) = fresh.or_else(|| usual.get(&l).map(|&u| (u, USUAL_WEIGHT))) else { continue };
            let from = if k == 0 { s0 } else { 0.0 };
            let to = if k == last { s1.min(lane.length) } else { lane.length };
            let share = ((to - from) / lane.length.max(1.0)).clamp(0.0, 1.0);
            let now = self.traffic.route_eta_seconds(&[l], from, to) + if k < last { self.traffic.lane_queue_secs(l, from) } else { 0.0 };
            adjust += w * (took * share - now);
        }
        (live + adjust).max(live * 0.5)
    }

    /// [r26-traffic] Seconds to drive from `from` to `to` now, by the
    /// route the car would take (`drive_route`) at the roads' speeds now;
    /// a few minutes' old answer for the same two 100 m cells stands
    /// (`EtaCache`, and `fresh`: the ones worked out for this trip so far).
    /// `None`: no route.
    pub(in crate::world) fn drive_eta_secs(&self, from: (SegmentId, Vec2), to: (SegmentId, Vec2), profile: VehicleProfile, fresh: &mut EtaFresh) -> Option<f32> {
        let key = (eta_cell(from.1), eta_cell(to.1), profile.key());
        if let Some(&(t, s)) = self.vehicles.eta.drives.get(&key) {
            if self.clock.tick.saturating_sub(t) < ETA_TTL {
                return Some(s);
            }
        }
        if let Some(&(_, s)) = fresh.iter().find(|(k, _)| *k == key) {
            return Some(s);
        }
        // [r33-traffic] (Step 8.3, #17) The route the vehicle will drive,
        // from the same plan as the drive itself.
        let (route, s0, s1) = crate::prof!("eta_route", self.plan_route(RouteRequest { from, to, profile }))?;
        let s = crate::prof!("eta_time", self.route_eta(&route, s0, s1));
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
        let body = self.vehicles.cars.get(vid).map_or(crate::vehicle::BodyType::Sedan, |c| c.model.body);
        let profile = VehicleProfile::of(crate::vehicle::VehicleRole::Private, body, Some(spot.kind), either);
        let secs = self.config.traffic_seconds_per_tick.max(0.1);
        let plan = crate::prof!("plan_parking", self.plan_parking(driver, target, door, lots, spot.building))?;
        if let Some(s) = self.drive_eta_secs(from, plan.stop, profile, fresh) {
            return Some((s / secs, plan));
        }
        // No way into that car park: to the destination's stop, and the hunt.
        if plan.lot.is_some() {
            let plan = self.plan_parking(driver, target, door, false, None)?;
            return self.drive_eta_secs(from, plan.stop, profile, fresh).map(|s| (s / secs, plan));
        }
        None
    }

    /// [r26-traffic] Seconds to drive from a point by a street (`from`,
    /// on the nearest street cars use) to `target`'s stop: a cab's ride.
    pub(in crate::world) fn point_eta_secs(&self, from: (SegmentId, Vec2), target: BuildingId, fresh: &mut EtaFresh) -> Option<f32> {
        let to = self.car_stop(target)?;
        // A cab pulls out off the near lane, as it will drive; which cab
        // comes is not known yet, so it is timed off the tracks
        // (`VehicleProfile::of_role`).
        self.drive_eta_secs(from, to, VehicleProfile::of_role(crate::vehicle::VehicleRole::Taxi), fresh)
    }

    /// [r26-traffic] Keep the ETAs a mode choice worked out, and once every
    /// `ETA_TTL` minutes forget the stale ones.
    pub(in crate::world) fn keep_etas(&mut self, fresh: EtaFresh) {
        let tick = self.clock.tick;
        let cache = &mut self.vehicles.eta;
        if tick.saturating_sub(cache.pruned) >= ETA_TTL {
            cache.drives.retain(|_, v| tick.saturating_sub(v.0) < ETA_TTL);
            cache.pruned = tick;
        }
        for (k, s) in fresh {
            cache.drives.insert(k, (tick, s));
        }
    }
}
