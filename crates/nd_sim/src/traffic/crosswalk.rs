//! Pedestrians in the lane network: walk lights, drivers giving way at
//! crossings, and cars that went over one with someone on it.
//!
//! - Walk lights (`PedTraffic::walk`): the crosswalk across an arm of a
//!   signalised junction shows walk while the vehicles running parallel to
//!   it have their green (any phase that does not include that arm), after
//!   any protected left arrow, until `PED_CLEARANCE` seconds before the
//!   green ends (when another phase is waiting for it). Turning cars that
//!   cross that crosswalk give way to whoever is on it.
//! - Walkers waiting at (or on) a crosswalk call its walk phase
//!   (`PedTraffic::calls`), so a signal never skips it and does not cut it
//!   short while someone is crossing.
//! - Holds (`PedTraffic::holds`): the world marks every crossing someone is
//!   on (or stepping onto) as a stop point on the lanes that pass over it;
//!   a driver who can still stop comfortably stops short of it. At a
//!   signalised crosswalk the stop line (`PedTraffic::stop_lines`) also
//!   keeps cars waiting at a red off the zebra.
//! - Conflicts (`PedTraffic::conflicts`): a car that drives over an
//!   occupied crossing at speed, for the world to turn into a near miss or,
//!   rarely, someone hurt.
//!
//! Kept apart from the car-following code in `traffic.rs`: `step` calls
//! `ped_demand`, `update_walk`, `crosswalk_gap` and `crosswalk_conflicts`.

use super::*;
use std::collections::BTreeMap;

/// Last seconds of a vehicle green in which nobody starts across.
pub const PED_CLEARANCE: f32 = 4.0;
/// [r29-cycling] Seconds of walk light before the turning traffic of the
/// parallel green gets its green, when someone waits at the junction's
/// crosswalks (3-7 s in practice). A tick's worth, so a walker deciding
/// once a tick always sees one moment of it.
pub const LEADING_WALK_S: f32 = 4.0;
/// Hardest a driver brakes to give way to a walker, m/s per s.
const PED_BRAKE: f32 = 5.0;
/// An emergency stop for someone in the road where there is no crosswalk:
/// only a driver who can still stop this hard does.
const PED_EMERGENCY_BRAKE: f32 = 8.0;
/// A car still going this fast over an occupied crossing is a conflict.
pub const CONFLICT_SPEED: f32 = 3.0;
/// How far ahead (metres) a driver looks for someone on a crossing.
const PED_LOOKAHEAD: f32 = 60.0;
/// [r19-crash] Most lanes a driver looks ahead (and a walker looks back)
/// for that: short pieces of street are many lanes to `PED_LOOKAHEAD`.
const FEEDER_DEPTH: usize = LANES_AHEAD;
/// [services] Walkers hear and see lights and sirens this far up the road
/// (along the lanes leading to the crossing) and keep the crossing clear.
pub const SIREN_WARNING: f32 = 90.0;
/// Past this far beyond the start of a crossing a vehicle is over it.
const HOLD_DEPTH_MAX: f32 = 8.0;

/// A stop point on a lane in front of a crossing.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    /// Distance along the lane where the crossing begins (less a margin).
    pub s: f32,
    /// Depth of the crossing along the lane.
    pub depth: f32,
    /// Index into `WalkGraph::crossings`.
    pub crossing: u32,
}

/// Pedestrian state of the lane network, refreshed by the world every tick.
#[derive(Clone, Debug, Default)]
pub struct PedTraffic {
    /// Per intersection, per approach: the walk light on the crosswalk
    /// across that arm.
    pub walk: Vec<Vec<bool>>,
    /// Per intersection, per approach: someone waiting at or crossing it.
    pub calls: Vec<Vec<bool>>,
    /// [r29-cycling] Per intersection, the approaches (a bit each) whose
    /// crosswalk someone on foot (or a rider crossing as one) calls: the
    /// leading walk interval's (`Intersection::lpi`). A bike at its stop
    /// line calls its own phase (`bikes`) and crosses no crosswalk.
    pub walk_calls: Vec<u64>,
    /// [fourth fix pass] Per intersection, per approach: the riders a
    /// detector loop at its stop line counts (waiting there, riding up to it,
    /// and the queue standing behind them: `World::feet_end`). The signals
    /// weigh them as demand (`LaneNetwork::step_signals`).
    pub bikes: Vec<Vec<u16>>,
    /// Occupied crossings, per lane passing over them.
    pub holds: BTreeMap<LaneId, Vec<Hold>>,
    /// Unmarked crossings someone is on (a roundabout's lanes, a dead end,
    /// jaywalking): drivers do not stop for them, but a car that goes over
    /// one with someone on it is still a near miss or worse.
    pub watch: BTreeMap<LaneId, Vec<Hold>>,
    /// [r27-crossings] The lanes someone is in right now (not merely about
    /// to step into): a car going over one of these at speed is a near
    /// miss or worse (`conflicts`).
    pub in_lane: BTreeMap<LaneId, Vec<Hold>>,
    /// Stop lines before signalised crosswalks, per incoming lane: where
    /// a car waiting at a red stops. [r32-ids] Bound to its lane network.
    pub stop_lines: super::NetBound<crate::hash::FastMap<LaneId, f32>>,
    /// Cars that went over an occupied crossing at speed since the world
    /// last drained this: (car, crossing, speed).
    pub conflicts: Vec<(CarId, u32, f32)>,
    /// (car, crossing) reported this tick and last, not to report twice.
    seen: Vec<(CarId, u32, u8)>,
}

impl PedTraffic {
    /// Is the walk light on across `approach` of intersection `inter`?
    pub fn walk_shown(&self, inter: usize, approach: usize) -> bool {
        self.walk.get(inter).and_then(|w| w.get(approach)).copied().unwrap_or(false)
    }
}

impl Traffic {
    /// The world's pedestrians for the next step: occupied crossings and
    /// walk calls. Conflicts already reported last tick are forgotten.
    pub fn set_pedestrians(&mut self, holds: BTreeMap<LaneId, Vec<Hold>>, calls: Vec<Vec<bool>>) {
        self.peds.holds = holds;
        self.peds.watch.clear();
        self.peds.in_lane.clear();
        self.peds.calls = calls;
        self.peds.seen.retain_mut(|x| {
            x.2 += 1;
            x.2 < 2
        });
    }

    /// [r29-cycling] The crosswalks called on foot this step (see
    /// `PedTraffic::walk_calls`); set after `set_pedestrians`.
    pub fn set_walk_calls(&mut self, walk_calls: Vec<u64>) {
        self.peds.walk_calls = walk_calls;
    }

    /// [fourth fix pass] The riders at each approach's stop line (see
    /// `PedTraffic::bikes`).
    pub fn set_bike_queue(&mut self, bikes: Vec<Vec<u16>>) {
        self.peds.bikes = bikes;
    }

    /// The unmarked crossings in use this step (see `PedTraffic::watch`);
    /// set after `set_pedestrians`.
    pub fn set_unmarked(&mut self, watch: BTreeMap<LaneId, Vec<Hold>>) {
        self.peds.watch = watch;
    }

    /// [r27-crossings] The lanes someone is in now (see
    /// `PedTraffic::in_lane`); set after `set_pedestrians`.
    pub fn set_in_lane(&mut self, in_lane: BTreeMap<LaneId, Vec<Hold>>) {
        self.peds.in_lane = in_lane;
    }

    /// Walkers waiting at a crosswalk call every phase that would give
    /// them the walk light.
    pub(super) fn ped_demand(&self, demand: &mut [SignalDemand]) {
        for (k, calls) in self.peds.calls.iter().enumerate() {
            let (Some(inter), Some(d)) = (self.net.intersections.get(k), demand.get_mut(k)) else { continue };
            if !inter.signalized || d.any.len() < inter.approaches {
                continue;
            }
            for (a, _) in calls.iter().enumerate().filter(|(_, &c)| c) {
                for g in inter.phases.iter().filter(|g| !g.contains(&a)) {
                    for &ap in g {
                        if let Some(x) = d.any.get_mut(ap) {
                            *x = true;
                        }
                    }
                }
            }
        }
    }

    /// The walk lights, from the signal state after this substep.
    pub(super) fn update_walk(&mut self, demand: &[SignalDemand]) {
        let n = self.net.intersections.len();
        self.peds.walk.resize(n, Vec::new());
        for (k, inter) in self.net.intersections.iter().enumerate() {
            let w = &mut self.peds.walk[k];
            w.clear();
            w.resize(inter.approaches, false);
            if !inter.signalized || inter.phases.is_empty() {
                continue;
            }
            let green_end = inter.green_end();
            if inter.timer < inter.arrow || inter.timer >= green_end {
                continue;
            }
            // Will this green end soon? Only if another phase wants it.
            let others = demand.get(k).filter(|d| d.any.len() >= inter.approaches).is_none_or(|d| inter.phases.iter().enumerate().any(|(p, g)| p != inter.phase && g.iter().any(|&ap| d.any[ap])));
            if others && inter.timer >= green_end - PED_CLEARANCE {
                continue;
            }
            let group = &inter.phases[inter.phase];
            for (ap, x) in w.iter_mut().enumerate() {
                *x = !group.contains(&ap);
            }
        }
    }

    /// The gap (for the car-following model) to the nearest crossing ahead
    /// that someone is on, if the driver can still stop for it; and to a
    /// signalised crosswalk's stop line when the light ahead is red.
    ///
    /// [r27-yield] With the reason: `Wait::Yield` for people on or at a
    /// crossing, `Wait::Signal` for the stop line before a crossing while
    /// the way on is red (a red light, not giving way: it was counted as
    /// giving way, a large part of the 28% of stopped time "Yield").
    /// With the stop reason: the crossing whose people hold it (`None`
    /// for a stop line: a red light).
    pub(super) fn crosswalk_gap(&self, car: &Car) -> Option<(f32, Wait, Option<StopReason>)> {
        let stop_lines = self.peds.stop_lines.get(&self.net);
        if self.peds.holds.is_empty() && self.peds.watch.is_empty() && stop_lines.is_none_or(|m| m.is_empty()) {
            return None;
        }
        let can_stop = |dist: f32, brake: f32| car.v * car.v <= 2.0 * brake * dist.max(0.0) + 0.25;
        let mut base = -car.s;
        let mut best: Option<(f32, Wait, Option<StopReason>)> = None;
        let mut take = |dist: f32, brake: f32, why: Wait, reason: Option<StopReason>| {
            if dist >= -0.3 && dist < PED_LOOKAHEAD && can_stop(dist, brake) {
                let g = dist.max(0.0) + IDM_MIN_GAP;
                if best.is_none_or(|(b, _, _)| g < b) {
                    best = Some((g, why, reason));
                }
            }
        };
        // [r19-crash] Out to `PED_LOOKAHEAD` metres along the route, however
        // many lanes that is: three lanes of a street drawn in short pieces
        // was 10-25 m, and drivers saw a walker on the zebra too late to stop
        // (most of the people hit in Harvey's 9.5k city).
        let mut prev_base = base;
        for k in car.idx..(car.idx + FEEDER_DEPTH).min(car.route.len()) {
            let l = car.route[k];
            if k > car.idx && self.net.lanes[car.route[k - 1] as usize].is_beside(l) {
                // [r27-crossings] A lane change ahead: the lane it moves
                // into runs beside this one, so someone on a crossing over
                // it is as far on. Drivers looked only down their own lane
                // and changed lanes over a crosswalk into someone walking
                // there (most of the people hit on crosswalks once drivers
                // stopped holding every lane of a crossing).
                if let Some(hs) = self.peds.holds.get(&l) {
                    for h in hs {
                        take(prev_base + h.s, PED_BRAKE, Wait::Yield, Some(StopReason::Pedestrians { crossing: Some(h.crossing) }));
                    }
                }
                if let Some(hs) = self.peds.watch.get(&l) {
                    for h in hs {
                        take(prev_base + h.s, PED_EMERGENCY_BRAKE, Wait::Yield, Some(StopReason::Jaywalker { crossing: Some(h.crossing) }));
                    }
                }
                break;
            }
            if let Some(hs) = self.peds.holds.get(&l) {
                for h in hs {
                    take(base + h.s, PED_BRAKE, Wait::Yield, Some(StopReason::Pedestrians { crossing: Some(h.crossing) }));
                }
            }
            // Someone actually in the road off a crosswalk: an emergency stop
            // if there is still room for one, else they are run into.
            if let Some(hs) = self.peds.watch.get(&l) {
                for h in hs {
                    take(base + h.s, PED_EMERGENCY_BRAKE, Wait::Yield, Some(StopReason::Jaywalker { crossing: Some(h.crossing) }));
                }
            }
            // Lights and sirens go through the red, but not through people.
            if let Some(&s) = stop_lines.and_then(|m| m.get(&l)).filter(|_| !car.siren) {
                // Only while the way on is red: a car on green drives over.
                let red = car.route.get(k + 1).is_some_and(|&n| {
                    let nl = &self.net.lanes[n as usize];
                    nl.is_connector() && !nl.green
                });
                if red && car.drive.running != car.route.get(k + 1).copied() {
                    if self.legacy_rules() {
                        take(base + s, PED_BRAKE, Wait::Yield, Some(StopReason::RedLight));
                    } else {
                        take(base + s, PED_BRAKE, Wait::Signal, None);
                    }
                }
            }
            prev_base = base;
            base += self.net.lanes[l as usize].length;
            if base > PED_LOOKAHEAD {
                break;
            }
        }
        best
    }

    /// [r45-apart] Has a driver stood `secs` or more at the start of the right turn
    /// out of `approach` of intersection `k`, for the riders going straight on beside
    /// it (over crossing `crossing`), with room to drive on once they let it?
    pub(crate) fn right_turn_held(&self, k: usize, approach: usize, crossing: u32, secs: f32) -> bool {
        let Some(inter) = self.net.intersections.get(k) else { return false };
        inter.connectors.iter().filter(|x| x.1 == approach).any(|&(l, _)| {
            let turn = &self.net.lanes[l as usize];
            let held = |id: CarId| {
                let c = &self.cars[id];
                c.v < 0.5 && c.stalled >= secs && self.stop_reason(id) == StopReason::Pedestrians { crossing: Some(crossing) } && !turn.next.first().is_some_and(|&e| self.exit_blocked(turn, e, false, c))
            };
            // (Up to the start of its turn, or just into it.)
            turn.turn > 0 && (turn.cars.iter().any(|&c| held(c)) || turn.prev.iter().filter_map(|&p| self.net.lanes[p as usize].cars.last()).any(|&c| self.cars[c].route.get(self.cars[c].idx + 1) == Some(&l) && held(c)))
        })
    }

    /// Cars driving over an occupied crossing at speed, after a substep.
    pub(super) fn crosswalk_conflicts(&mut self) {
        // [r27-crossings] Only over a lane someone is in now: a driver no
        // longer stops on every lane of a crossing, and going over a lane
        // the person has not reached (or has left) is no near miss.
        if self.peds.in_lane.is_empty() {
            return;
        }
        let mut found: Vec<(CarId, u32, f32)> = Vec::new();
        for (&lane, hs) in self.peds.in_lane.iter() {
            let Some(l) = self.net.lanes.get(lane as usize) else { continue };
            for h in hs {
                for &cid in &l.cars {
                    // [r5-fixes] A stale id is skipped, never a panic.
                    let Some(c) = self.cars.get(cid) else { continue };
                    if c.s > h.s + 0.3 && c.s < h.s + h.depth + c.length() * 0.5 && c.v > CONFLICT_SPEED && !c.crashed() {
                        found.push((cid, h.crossing, c.v));
                    }
                }
            }
        }
        for (cid, cr, v) in found {
            if self.peds.seen.iter().any(|x| x.0 == cid && x.1 == cr) {
                continue;
            }
            self.peds.seen.push((cid, cr, 0));
            self.peds.conflicts.push((cid, cr, v));
        }
    }

    /// [services] A vehicle with lights and sirens on `lane` short of the
    /// crossing at `s`, or on the lanes leading to it, within
    /// `SIREN_WARNING` metres (one already over the crossing does not count).
    pub fn siren_near(&self, lane: LaneId, s: f32) -> bool {
        let Some(l) = self.net.lanes.get(lane as usize) else { return false };
        if l.cars.iter().filter_map(|&c| self.cars.get(c)).any(|c| c.siren && c.s <= s + HOLD_DEPTH_MAX && s - c.s < SIREN_WARNING) {
            return true;
        }
        let mut frontier: Vec<(LaneId, f32)> = l.prev.iter().map(|&p| (p, s)).collect();
        for _ in 0..12 {
            let mut next = Vec::new();
            for (p, ahead) in frontier {
                let pl = &self.net.lanes[p as usize];
                if pl.cars.iter().filter_map(|&c| self.cars.get(c)).any(|c| c.siren && pl.length - c.s + ahead < SIREN_WARNING) {
                    return true;
                }
                if pl.length + ahead < SIREN_WARNING {
                    next.extend(pl.prev.iter().map(|&q| (q, pl.length + ahead)));
                }
            }
            frontier = next;
        }
        false
    }

    /// Seconds before the first moving vehicle reaches the stretch
    /// `[s, s + depth]` of `lane`, looking back along the routes that lead
    /// onto it (`PED_LOOKAHEAD * 1.5` metres, up to `FEEDER_DEPTH` lanes);
    /// 0 when one is on it. Standing vehicles
    /// (at a red, giving way) do not count. Lights and sirens count as four
    /// times nearer: walkers keep out of their way.
    pub fn time_to_crossing(&self, lane: LaneId, s: f32, depth: f32) -> f32 {
        self.time_to_crossing_above(lane, s, depth, 0.5)
    }

    /// [emergency] `time_to_crossing`, counting only vehicles moving at
    /// `min_v` or more: with the walk light on, a jam crawling across the
    /// crossing is something to weave through, not to wait for.
    pub fn time_to_crossing_above(&self, lane: LaneId, s: f32, depth: f32, min_v: f32) -> f32 {
        let siren = |c: &Car| if c.siren { 0.25 } else { 1.0 };
        let mut best = f32::INFINITY;
        let Some(l) = self.net.lanes.get(lane as usize) else { return best };
        for &cid in &l.cars {
            let Some(c) = self.cars.get(cid) else { continue };
            if c.v < min_v || c.s > s + depth + c.length() {
                continue;
            }
            let t = if c.s >= s - 0.3 { 0.0 } else { (s - c.s) / c.v };
            best = best.min(t * siren(c));
        }
        // Feeders: cars whose route runs onto this lane from up to
        // `FEEDER_DEPTH` lanes back, out to `PED_LOOKAHEAD * 1.5` metres.
        // [r19-crash] By distance, not by lanes: it looked two lanes back,
        // and a street drawn in short pieces (8.9 m, 3.4 m lanes at Harvey's
        // zebras) hid a car 20 m off at 13 m/s, so walkers stepped out in
        // front of it with a "clear" road.
        let reach = PED_LOOKAHEAD * 1.5;
        // (upstream lane, the lane after it on the way, metres from the
        // upstream lane's start to the crossing, lanes back)
        let mut stack: Vec<(LaneId, LaneId, f32, usize)> = l.prev.iter().map(|&p| (p, lane, self.net.lanes[p as usize].length + s, 1)).collect();
        let mut seen: Vec<LaneId> = vec![lane];
        while let Some((p, after, to_crossing, back)) = stack.pop() {
            if seen.contains(&p) {
                continue;
            }
            seen.push(p);
            let pl = &self.net.lanes[p as usize];
            for &cid in &pl.cars {
                let Some(c) = self.cars.get(cid) else { continue };
                if c.v < min_v || c.route.get(c.idx + 1) != Some(&after) || c.route.get(c.idx + back) != Some(&lane) {
                    continue;
                }
                let d = to_crossing - c.s;
                if back == 1 || d < reach {
                    best = best.min(d / c.v * siren(c));
                }
            }
            if back < FEEDER_DEPTH && to_crossing < reach && (back > 1 || pl.length <= PED_LOOKAHEAD) {
                stack.extend(pl.prev.iter().map(|&q| (q, p, self.net.lanes[q as usize].length + to_crossing, back + 1)));
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traffic::tests::send;

    fn roads(cross: bool) -> RoadNetwork {
        let mut net = RoadNetwork::default();
        net.add_polyline(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        if cross {
            net.add_polyline(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 1, 1);
        }
        net
    }

    #[test]
    fn off_a_crosswalk_drivers_only_brake_if_they_still_can_and_running_someone_down_counts() {
        let roads = roads(false);
        let w = LANE_WIDTH;
        let setup = || {
            let mut t = Traffic::default();
            t.rebuild(&roads);
            let car = send(&mut t, &roads, Vec2::new(-300.0, 0.5 * w), Vec2::new(300.0, 0.5 * w));
            let lane = t.cars[car].route[t.cars[car].idx];
            let hold = t.net.lanes[lane as usize].project(Vec2::new(0.0, 0.5 * w)).0 - 1.5;
            let watch: BTreeMap<LaneId, Vec<Hold>> = [(lane, vec![Hold { s: hold, depth: 3.0, crossing: 7 }])].into_iter().collect();
            (t, car, lane, hold, watch)
        };
        // Far off: an emergency stop short of the person in the road, and the
        // reason says there was no crosswalk.
        let (mut t, car, lane, hold, watch) = setup();
        for _ in 0..60 {
            t.set_pedestrians(BTreeMap::new(), Vec::new());
            t.set_unmarked(watch.clone());
            t.step(1.0, 4);
        }
        let c = &t.cars[car];
        assert!(c.route[c.idx] == lane && c.s <= hold + 0.05 && c.v < 0.1, "braked short of them: s {} hold {hold}", c.s);
        assert_eq!(t.stop_reason(car).key(), "jaywalker");
        // Too close and too fast to stop: through, and it counts.
        let (mut t, car, _, hold, watch) = setup();
        t.cars[car].s = hold - 6.0;
        t.cars[car].v = 13.0;
        for _ in 0..4 {
            t.set_pedestrians(BTreeMap::new(), Vec::new());
            t.set_unmarked(watch.clone());
            // [r27-crossings] They are in this lane: a car over it counts.
            t.set_in_lane(watch.clone());
            t.step(1.0, 4);
        }
        assert!(t.peds.conflicts.iter().any(|c| c.0 == car && c.1 == 7), "ran into them: {:?}", t.peds.conflicts);
    }

    #[test]
    fn a_driver_stops_for_someone_on_a_crossing_and_drives_on_after() {
        let roads = roads(false);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let w = LANE_WIDTH;
        let car = send(&mut t, &roads, Vec2::new(-300.0, 0.5 * w), Vec2::new(300.0, 0.5 * w));
        let lane = t.cars[car].route[t.cars[car].idx];
        let hold = t.net.lanes[lane as usize].project(Vec2::new(0.0, 0.5 * w)).0 - 1.5;
        let holds: BTreeMap<LaneId, Vec<Hold>> = [(lane, vec![Hold { s: hold, depth: 3.0, crossing: 0 }])].into_iter().collect();
        for _ in 0..60 {
            t.set_pedestrians(holds.clone(), Vec::new());
            t.step(1.0, 4);
        }
        let c = &t.cars[car];
        assert!(c.route[c.idx] == lane && c.s <= hold + 0.05 && c.v < 0.1, "stopped short of the crossing: s {} v {} hold {hold}", c.s, c.v);
        assert!(t.peds.conflicts.is_empty(), "nobody was run over");
        t.set_pedestrians(BTreeMap::new(), Vec::new());
        let mut gone = false;
        for _ in 0..40 {
            gone |= !t.step(1.0, 4).is_empty() || t.cars[car].s > hold + 5.0;
        }
        assert!(gone, "drives on once the crossing is clear");
    }

    /// [r19-crash] A street drawn in short pieces (a curve, a hill: 9 m
    /// lanes) is many lanes to the zebra. The driver looked three lanes
    /// ahead and the walker two lanes back, so a car 20-40 m off at city
    /// speed was unseen by both: the walker stepped out, the driver saw them
    /// too late to stop, and most people hit in Harvey's city were hit so.
    #[test]
    fn on_a_street_of_short_pieces_walker_and_driver_see_each_other_in_time() {
        let mut roads = RoadNetwork::default();
        let pts: Vec<Vec2> = (0..=60).map(|i| Vec2::new(-300.0 + 10.0 * i as f32, 0.0)).collect();
        roads.add_polyline(&pts, 1, 1);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let w = LANE_WIDTH;
        let car = send(&mut t, &roads, Vec2::new(-290.0, 0.5 * w), Vec2::new(290.0, 0.5 * w));
        t.cars[car].drive.profile = DriverProfile::professional(0.3);
        let at = Vec2::new(4.0, 0.5 * w);
        let zebra = t.cars[car].route.iter().copied().find(|&l| t.net.lanes[l as usize].project(at).1 < 1.0).expect("a lane over the zebra");
        let hold = t.net.lanes[zebra as usize].project(at).0;
        assert!(t.net.lanes[zebra as usize].length < 12.0, "short pieces");
        // Up to speed, 40 m short of the zebra.
        for _ in 0..400 {
            t.step(0.5, 1);
            if t.cars[car].pos.x > at.x - 40.0 {
                break;
            }
        }
        let v = t.cars[car].v;
        assert!(v > 9.0 && t.cars[car].pos.x < at.x - 30.0, "coming at speed: v {v} x {}", t.cars[car].pos.x);
        // The walker at the kerb sees it coming, about 3-4 s off.
        let gap = t.time_to_crossing(zebra, hold, 3.0);
        assert!(gap < 5.0, "the walker sees the car: {gap}");
        // Someone on the zebra anyway: the driver stops short of them.
        let holds: BTreeMap<LaneId, Vec<Hold>> = [(zebra, vec![Hold { s: hold, depth: 3.0, crossing: 3 }])].into_iter().collect();
        for _ in 0..40 {
            t.set_pedestrians(holds.clone(), Vec::new());
            t.step(0.5, 1);
        }
        assert!(t.peds.conflicts.is_empty(), "nobody run over: {:?}", t.peds.conflicts);
        let c = &t.cars[car];
        assert!(c.v < 0.1 && c.pos.x < at.x, "stopped short: x {} v {}", c.pos.x, c.v);
    }

    #[test]
    fn a_turning_car_gives_way_on_the_crosswalk_it_turns_into() {
        let roads = roads(true);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let w = LANE_WIDTH;
        // Eastbound, turning right into the street going +y.
        let car = send(&mut t, &roads, Vec2::new(-200.0, 0.5 * w), Vec2::new(-0.5 * w, 200.0));
        let route = t.cars[car].route.clone();
        let k = route.iter().position(|&l| t.net.lanes[l as usize].is_connector()).expect("a turn");
        assert_eq!(t.net.lanes[route[k] as usize].turn, 1, "a right turn");
        let exit = route[k + 1];
        let holds: BTreeMap<LaneId, Vec<Hold>> = [(exit, vec![Hold { s: 0.8, depth: 3.0, crossing: 0 }])].into_iter().collect();
        let mut waited = false;
        for _ in 0..90 {
            t.set_pedestrians(holds.clone(), Vec::new());
            t.step(1.0, 4);
            let c = &t.cars[car];
            let on = c.route[c.idx];
            assert!(on != exit || c.s <= 0.85, "onto the crosswalk with someone on it: s {}", c.s);
            waited |= c.v < 0.1 && c.idx >= k;
        }
        assert!(waited, "the car waited for the walker");
        assert!(t.peds.conflicts.is_empty());
    }

    #[test]
    fn the_walk_light_shows_only_while_parallel_traffic_has_the_green() {
        let roads = roads(true);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let w = LANE_WIDTH;
        let k = t.net.intersections.iter().position(|i| i.signalized).expect("a signalised junction");
        let n = t.net.intersections[k].approaches;
        let mut shown = vec![false; n];
        for step in 0..240 {
            if step % 5 == 0 {
                send(&mut t, &roads, Vec2::new(-300.0, 0.5 * w), Vec2::new(300.0, 0.5 * w));
                send(&mut t, &roads, Vec2::new(0.5 * w, 300.0), Vec2::new(0.5 * w, -300.0));
            }
            // Someone waits at every crosswalk.
            let calls: Vec<Vec<bool>> = t.net.intersections.iter().map(|i| vec![true; i.approaches]).collect();
            t.set_pedestrians(BTreeMap::new(), calls);
            for id in t.step(1.0, 4) {
                t.remove_car(id);
            }
            let inter = &t.net.intersections[k];
            for ap in 0..n {
                if t.peds.walk_shown(k, ap) {
                    shown[ap] = true;
                    // Nothing from this arm may drive over its crosswalk.
                    for &(l, a) in &inter.connectors {
                        assert!(a != ap || !t.net.lanes[l as usize].green, "walk across approach {ap} while it has a green");
                    }
                }
            }
        }
        assert!(shown.iter().all(|&s| s), "every crosswalk got its walk light: {shown:?}");
    }
}
