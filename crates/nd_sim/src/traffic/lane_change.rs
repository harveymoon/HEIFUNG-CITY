//! Lane changes: for the next turn, to overtake, and swaps between two
//! cars that each want the other's lane.

use super::*;

/// [r42-transit] How far before the end of its lane a vehicle that is not a
/// bus may move over into the bus lane it turns right from (meters): room
/// for the change before the junction's solid line, no more.
const BUS_LANE_TURN_IN: f32 = SOLID_LINE_MAX + 20.0;

/// [r45-apart] A driver who has not found a gap by the time they would have to
/// brake for the end of their lane this hard (m/s²) puts the change off.
const PUT_OFF_BRAKE: f32 = 1.5;
/// But only while this much of the street is left to change lanes on, meters:
/// the last stretch before a junction, where the line is solid, and room for a
/// change before it.
const PUT_OFF_ROOM: f32 = SOLID_LINE_MAX + 30.0;

impl Traffic {
    /// [r42-transit] May car `id` move over into `target` now, if that is a
    /// bus lane: a bus and lights and sirens always; anyone else only where
    /// its route leaves this piece of street from there (a right turn) or
    /// stops at the curb, and only for the last stretch before it.
    fn may_enter_bus_lane(&self, id: CarId, target: LaneId) -> bool {
        if !self.net.has_bus_lanes || !self.net.lanes[target as usize].bus {
            return true;
        }
        let c = &self.cars[id];
        if c.bus.is_some() || c.siren {
            return true;
        }
        if c.route.get(c.idx + 1) != Some(&target) {
            return false;
        }
        let left = if c.idx + 2 == c.route.len() { c.s_end } else { self.net.lanes[c.route[c.idx] as usize].length } - c.s;
        left <= BUS_LANE_TURN_IN
    }

    /// [r46-bends] What a driver meets who has to change lanes on `route[k]`, `dist` from its
    /// front to the end of that lane, and stays in its own till it can: how far that goes on over
    /// the joints of a curve with the one it wants beside it; and the tail of whoever is ahead of
    /// it there. (It saw the end of its own piece alone: on a curve, three meters off.)
    pub(super) fn own_lane(&self, car: &Car, k: usize, dist: f32) -> (f32, Option<(f32, CarId)>) {
        let (lanes, route) = (&self.net.lanes, &car.route);
        let joint = |c: Option<&LaneId>| c.copied().filter(|&c| lanes[c as usize].joint);
        let (mut own, mut wanted, mut end) = (route[k], k + 1, dist);
        while end < LOOKAHEAD {
            while route.get(wanted + 1).is_some_and(|&l| lanes[route[wanted] as usize].is_beside(l)) {
                wanted += 1;
            }
            let (Some(over), Some(_)) = (joint(lanes[own as usize].next.first()), joint(route.get(wanted + 1))) else { break };
            let on = lanes[over as usize].next[0];
            for l in [over, on] {
                if let Some((tail, who)) = self.last_on(l, car) {
                    return (f32::MAX, Some((end + tail, who)));
                }
                end += lanes[l as usize].length;
            }
            (own, wanted) = (on, wanted + 2);
        }
        (end, None)
    }

    /// Leader on `lane` ahead of position `s` and the follower behind it
    /// (looking back onto the lanes feeding it), as `(id, gap)` measured for
    /// a vehicle of length `len` standing at `s`. ([r46-bends] Both of them over the
    /// joints of a curve as well: its pieces are shorter than a car.)
    pub(super) fn neighbours_at(&self, lane: LaneId, s: f32, len: f32, skip: CarId) -> (Option<(CarId, f32)>, Option<(CarId, f32)>) {
        let tl = &self.net.lanes[lane as usize];
        // The first ahead of `s`, and the last before that one.
        let (mut ahead, mut behind) = (None, None);
        for &o in tl.cars.iter().filter(|&&c| c != skip) {
            if self.cars[o].s > s {
                ahead = Some(o);
                break;
            }
            behind = Some(o);
        }
        // ([r45-apart] Or the tail of one who has driven on.)
        let over = || self.tails.get(&lane).copied().filter(|t| t.1 != skip && self.cars.contains_key(t.1)).map(|(tail, c)| (c, tail - s));
        let lanes = &self.net.lanes;
        let further = || {
            let (mut end, mut at) = (tl.length - s, tl);
            while end < LOOKAHEAD {
                let conn = *at.next.first().filter(|&&c| lanes[c as usize].joint)?;
                for l in [conn, lanes[conn as usize].next[0]] {
                    if let Some((tail, c)) = self.last_on(l, self.cars.get(skip)?) {
                        return Some((c, end + tail));
                    }
                    end += lanes[l as usize].length;
                    at = &lanes[l as usize];
                }
            }
            None
        };
        let leader = ahead.map(|l| (l, self.cars[l].s - s - self.cars[l].length())).or_else(over).or_else(further);
        let follower = if let Some(f) = behind {
            Some((f, s - self.cars[f].s - len))
        } else {
            let (mut back, mut at) = (s, tl);
            loop {
                let last = |&p: &LaneId| {
                    let pl = &lanes[p as usize];
                    pl.cars.last().filter(|&&f| f != skip).map(|&f| (f, back + pl.length - self.cars[f].s - len))
                };
                let found = at.prev.iter().filter_map(last).min_by(|a, b| a.1.total_cmp(&b.1));
                let joined = at.joint || at.prev.first().is_some_and(|&p| lanes[p as usize].joint);
                let [p] = at.prev[..] else { break found };
                if found.is_some() || !joined || back > LOOKAHEAD {
                    break found;
                }
                (back, at) = (back + lanes[p as usize].length, &lanes[p as usize]);
            }
        };
        (leader, follower)
    }

    /// Can the car move across into `target` (beside its lane) right now
    /// without itself or its new follower braking harder than `brake`?
    /// Returns its acceleration there.
    pub(super) fn change_ok(&self, id: CarId, target: LaneId, brake: f32) -> Option<f32> {
        let c = &self.cars[id];
        let tl = &self.net.lanes[target as usize];
        let s = self.along(id, target);
        let (leader, follower) = self.neighbours_at(target, s, c.length(), id);
        let acc = match leader {
            Some((l, gap)) => {
                if gap < IDM_MIN_GAP * 0.5 {
                    return None;
                }
                c.idm(c.desired_speed(tl.limit_at(s)), gap, c.v - self.cars[l].v)
            }
            None => c.idm(c.desired_speed(tl.limit_at(s)), tl.length - s + LOOKAHEAD, 0.0),
        };
        if acc < -brake {
            return None;
        }
        if let Some((f, gap)) = follower {
            let fc = &self.cars[f];
            if gap < IDM_MIN_GAP * 0.5 {
                return None;
            }
            if fc.idm(fc.desired_speed(tl.limit_at(fc.s)), gap, fc.v - c.v) < -brake {
                return None;
            }
        }
        Some(acc)
    }

    /// [r46-bends] Is there room between `leader` and `follower` (`neighbours_at`) for one who
    /// has waited so long that it goes: `least` meters to each, and whoever comes can still stop?
    pub(super) fn room_to_commit(&self, (leader, follower): (Option<(CarId, f32)>, Option<(CarId, f32)>), least: f32) -> bool {
        leader.is_none_or(|(_, gap)| gap >= least) && follower.is_none_or(|(f, gap)| gap >= least && self.cars[f].v.powi(2) <= 2.0 * LC_FORCED_BRAKE * gap)
    }

    /// [r47-small] Can car `id` drive over into `target` from where it is? One that stands
    /// needs a few meters to go on there: it can't slide over on the spot.
    fn can_steer_over(&self, id: CarId, target: LaneId) -> bool {
        let c = &self.cars[id];
        // One change after the other: it is out of the lane it came from first. (On its way
        // over two lanes it began the second change at once, and hopped into the lane between.)
        if c.glide_from != 0.0 && self.aside_in(id, target).abs() > LANE_WIDTH + c.clear_of_the_lane_it_left().max(LANE_WIDTH * 0.5) {
            return false;
        }
        let room = ROOM_TO_STEER - c.v * GLIDE_SECONDS;
        let s = self.along(id, target);
        room <= 0.0 || self.neighbours_at(target, s, c.length(), id).0.is_none_or(|(l, gap)| gap + self.cars[l].v * GLIDE_SECONDS >= room)
    }

    /// [r47-small] Where along `target`, a lane beside its own, car `id` is: right beside where it
    /// is now, and past the end of this piece as far as it has driven. (The lanes of a curve are
    /// not equally long, and its pieces are shorter than half a second's way: a car changing lanes
    /// there lost up to six meters and stood still for a moment.)
    pub(super) fn along(&self, id: CarId, target: LaneId) -> f32 {
        let c = &self.cars[id];
        let here = &self.net.lanes[c.route[c.idx] as usize];
        self.net.lanes[target as usize].project(here.point_at(c.s).0).0 + (c.s - here.length).max(0.0)
    }

    /// How far (m) car `id` is to the side of the middle of `target`, a lane beside its own.
    fn aside_in(&self, id: CarId, target: LaneId) -> f32 {
        let c = &self.cars[id];
        c.lateral + if self.net.lanes[c.route[c.idx] as usize].right == Some(target) { -LANE_WIDTH } else { LANE_WIDTH }
    }

    /// Move a car into the lane beside it, on its route's next step or on a
    /// new route that starts there.
    pub(super) fn change_lane(&mut self, id: CarId, target: LaneId, new_route: Option<Vec<LaneId>>) {
        let old = self.cars[id].route[self.cars[id].idx];
        self.net.lanes[old as usize].cars.retain(|&c| c != id);
        let (s, aside) = (self.along(id, target), self.aside_in(id, target));
        let c = &mut self.cars[id];
        match new_route {
            Some(r) => c.go_by(&self.net, r),
            None => c.idx += 1,
        }
        c.s = s;
        let was = c.lateral;
        c.lateral = aside;
        c.drive.side = c.drive.side.map(|side| side + c.lateral - was);
        // A glide across, longer the faster the car goes and the further it is over.
        c.glide_from = c.lateral;
        c.glide_len = (GLIDE_SECONDS * c.v).clamp(GLIDE_MIN, GLIDE_MAX) * (c.lateral.abs() / LANE_WIDTH).max(1.0);
        c.glide_done = 0.0;
        // [driving] Eager drivers change again sooner.
        c.cooldown = LC_COOLDOWN * (1.5 - c.drive.profile.aggression).max(0.3);
        // [r47-small] A truck that got over only past its gate stops as soon as it can. (It was
        // set back to the gate, by up to 26 m.)
        if c.cargo.is_some() && c.bus.is_none() && c.idx + 1 == c.route.len() && c.s_end < s {
            c.s_end = (s + c.v * c.v / (2.0 * IDM_BRAKE)).min(self.net.lanes[target as usize].length);
        }
        self.insert_sorted(target, id);
    }

    /// Lane changes for one physics step: cars whose route steps into the
    /// lane beside them change as soon as it is safe; others overtake a
    /// vehicle holding them up when a parallel lane is better and the
    /// route from there is no real detour.
    pub(super) fn lane_changes(&mut self) {
        let ids: Vec<CarId> = self.cars.keys().collect();
        for id in ids {
            let c = &self.cars[id];
            if c.hold > 0.0 || c.entering || c.crashed() || c.in_stunt() {
                continue;
            }
            let lane = &self.net.lanes[c.route[c.idx] as usize];
            if lane.is_connector() {
                continue;
            }
            // [driving] How eagerly this driver changes lanes.
            let aggr = c.drive.profile.aggression;
            let safe_brake = LC_SAFE_BRAKE + 2.0 * (aggr - 0.5).max(0.0);
            if lane.left.is_none() && lane.right.is_none() {
                // One lane: squeeze past a waiting left turner on the right.
                let k = lane.cars.iter().position(|&o| o == id);
                let lead = k.and_then(|k| lane.cars.get(k + 1)).copied();
                if c.passing {
                    if !lead.is_some_and(|l| self.next_turn(&self.cars[l]) == Some(-1)) {
                        self.cars[id].passing = false;
                    }
                } else if let (Some(l), Some(_)) = (lead, Self::pass_offset(lane)) {
                    let gap = self.cars[l].s - c.s - self.cars[l].length();
                    let through = self.next_turn(c).is_some_and(|t| t >= 0) && self.net.lanes[c.route[c.idx + 1] as usize].permitted;
                    let at_junction = self.net.node_intersection.get(lane.end_node.0 as usize).and_then(|&i| self.net.intersections.get(i)).is_some_and(|i| i.approaches >= 3);
                    // ([r45-apart] Not where cars are parked along the way there.)
                    let free = !self.parked_between(c.route[c.idx], c.s - c.length(), lane.length);
                    if c.bus.is_none() && through && at_junction && free && c.v < PASS_MAX_SPEED && gap < 30.0 && c.s < lane.length - CROSSING_SETBACK - 6.0 && self.waiting_left(lane, l) {
                        self.cars[id].passing = true;
                    }
                }
                continue;
            }
            // The solid line before a junction: no changing lanes there.
            let zone = if self.net.rings.circulating.contains(&c.route[c.idx]) { SOLID_LINE_MIN } else { (SOLID_LINE_SECONDS * c.v).clamp(SOLID_LINE_MIN, SOLID_LINE_MAX) };
            // ([services] Lights and sirens cross the line: a missed turn
            // would cost an ambulance minutes.)
            // ([pt-transit] Nor does a bus give up its turn there: it waits
            // for its gap, so it keeps to its line instead of finding
            // another way round the blocks.)
            // [r26-lanepaths] (PT31-24) On a highway a bus too goes on to the
            // next exit rather than stop in a through lane for its gap.
            let solid = !c.siren && (c.bus.is_none() || lane.highway) && self.net.to_junction(&c.route, c.idx, c.s, zone + 1.0) <= zone;
            if let Some(target) = c.change_pending(&self.net) {
                // [r42-transit] Not into the bus lane till it is time to turn.
                if !self.may_enter_bus_lane(id, target) {
                    continue;
                }
                // (Retried every `SOLID_RETRY` when there was no other way;
                // a longer back-off from elsewhere does not hold it at the
                // line.)
                // [r45-apart] No gap by the end of this piece of the street, whose
                // lanes go on side by side: it drives on and changes there.
                let retrying = c.cooldown > 0.0 && c.cooldown <= SOLID_RETRY;
                let near_end = solid || lane.length - c.s < c.v * c.v / (2.0 * PUT_OFF_BRAKE) + 8.0;
                if near_end && !((!solid || retrying) && self.change_ok(id, target, safe_brake).is_some()) {
                    if let Some(way) = self.put_off(id, PUT_OFF_ROOM) {
                        self.cars[id].go_by(&self.net, way);
                        continue;
                    }
                }
                let c = &self.cars[id];
                if solid && !retrying {
                    // Not in the lane its turn needs by the solid line: it
                    // carries on in its own lane and finds another way (it
                    // misses the turn) rather than stopping at the line to
                    // wait for a gap. Two cars there each wanting the
                    // other's lane used to stand side by side for good.
                    let here = c.route[c.idx];
                    let (goal, s_end, s) = (*c.route.last().expect("route[idx] is there"), c.s_end, c.s);
                    // [r2-traffic] Not back into ways it gave up on, queues
                    // and turning back weighed (out and back down a dead
                    // end into the same jam: K52).
                    let avoid: Vec<LaneId> = c.avoided.iter().map(|&(l, _)| l).filter(|&l| l != goal).collect();
                    let mut found = self.net.route_replan(here, s, goal, s_end, &avoid, Some((here, target)));
                    if found.is_none() && !avoid.is_empty() {
                        found = self.net.route_replan(here, s, goal, s_end, &[], Some((here, target)));
                    }
                    match found {
                        Some((route, _, _)) => {
                            // [r26-lanepaths] Counted (probes): how often and how far.
                            let c = &self.cars[id];
                            let extra = (self.net.route_length(&route, s) - self.net.route_length(&c.route[c.idx..], s)) as f64;
                            let m = &mut self.missed_turns;
                            m.count += 1;
                            m.extra_m += extra;
                            if lane.highway {
                                m.highway += 1;
                                m.highway_extra_m += extra;
                            }
                            m.buses += c.bus.is_some() as u64;
                            let c = &mut self.cars[id];
                            c.go_by(&self.net, route);
                            c.remember_avoided(target);
                            continue;
                        }
                        // No other way at all: as a last resort it waits
                        // for its gap (let in by the zip, or a swap).
                        None => self.cars[id].cooldown = SOLID_RETRY,
                    }
                }
                let c = &self.cars[id];
                let forced = lane.length - c.s < 8.0 && c.v < 1.0;
                // [r46-bends] One who has stood there long enough to be let in goes as from the
                // curb (`pull_out`). (Beside a stream at full speed nobody ever leaves so much room
                // that no one has to brake hard: they stood there for minutes.)
                let commits = || forced && c.stuck_at(Rung::LetIn) && self.room_to_commit(self.neighbours_at(target, self.along(id, target), c.length(), id), IDM_MIN_GAP * 0.5);
                if self.can_steer_over(id, target) && (self.change_ok(id, target, if forced { LC_FORCED_BRAKE.max(safe_brake) } else { safe_brake }).is_some() || commits()) {
                    self.change_lane(id, target, None);
                } else if forced && c.stuck_at(Rung::Swap) {
                    self.swap_lanes(id, target);
                }
                continue;
            }
            if solid || c.cooldown > 0.0 || lane.length - c.s < 12.0 || (c.idx + 1 == c.route.len() && c.s_end - c.s < 40.0) {
                continue;
            }
            // Held up by a vehicle that is slow on its own account?
            let Some(k) = lane.cars.iter().position(|&o| o == id) else { continue };
            let Some(&lead) = lane.cars.get(k + 1) else { continue };
            let l = &self.cars[lead];
            let gap = l.s - c.s - l.length();
            let v0 = c.desired_speed(lane.limit_at(c.s));
            // A bus at a stop, a slower truck, or a left turner about to wait
            // for a gap in the oncoming traffic.
            // [driving] A crashed car is in the way too; an aggressive driver
            // weaves past anyone a little slower than they would like.
            let slow = l.hold > 0.0 || l.crashed() || (l.wait == Wait::Free && l.v < 0.9 * v0) || (aggr > 0.7 && l.v < 0.95 * v0) || (self.waiting_left(lane, lead) && self.next_turn(c) != Some(-1));
            if gap > 35.0 + 40.0 * (aggr - 0.5).max(0.0) || !slow {
                continue;
            }
            let acc_here = c.idm(v0, gap, c.v - l.v);
            let gain = OVERTAKE_GAIN * ((1.2 - aggr) / 0.7).max(0.15);
            let (goal, s_end, s) = (*c.route.last().expect("route[idx] is there"), c.s_end, c.s);
            let old_len = self.net.route_length(&c.route[c.idx..], s);
            for target in [lane.left, lane.right].into_iter().flatten().filter(|&t| self.may_enter_bus_lane(id, t) && self.can_steer_over(id, t)) {
                let Some(acc) = self.change_ok(id, target, safe_brake) else { continue };
                if acc - acc_here < gain {
                    continue;
                }
                let Some((route, _, _)) = self.net.route_lanes(target, s, goal, s_end) else { continue };
                if self.net.route_length(&route, s) > old_len + 3.0 * LANE_CHANGE_COST + 20.0 {
                    continue;
                }
                self.change_lane(id, target, Some(route));
                break;
            }
        }
    }

    /// [r45-apart] The way of car `id` with the lane change it is waiting to make
    /// put off to the next piece of the street, if its own lane goes on there
    /// beside the one it wants, with this much room left to change. A
    /// highway is laid in pieces of ten to forty meters: drivers stopped at the
    /// end of one of them, in the lane, for a gap beside them, and of two who
    /// wanted each other's lane each drove through the other.
    pub(super) fn put_off(&self, id: CarId, least: f32) -> Option<Vec<LaneId>> {
        let c = &self.cars[id];
        let (net, here) = (&self.net, c.route[c.idx]);
        if net.rings.circulating.contains(&here) {
            return None;
        }
        // Past the lanes it steps into beside, and over the joint after them.
        let after = |mut k: usize| {
            while net.lanes[c.route[k - 1] as usize].is_beside(*c.route.get(k)?) {
                k += 1;
            }
            Some((k + 1, *c.route.get(k + 1)?))
        };
        let (first, on) = after(c.idx + 1)?;
        let (over, steps) = net.over_the_joint(here, on)?;
        let (mut own, mut k, mut to, mut room) = (steps[0], first, on, 0.0);
        while own != to {
            let last = k + 1 == c.route.len();
            room += if last { c.s_end } else { net.lanes[to as usize].length };
            if room >= least {
                break;
            }
            let (k2, to2) = after(k + 1)?;
            own = net.over_the_joint(own, to2)?.1[0];
            (k, to) = (k2, to2);
        }
        let mut way = vec![here, over];
        way.extend(steps);
        way.extend_from_slice(&c.route[first + 1..]);
        Some(way)
    }

    /// Two stopped cars side by side, each waiting at the end of its lane
    /// to move into the other's, can never make room for each other: each
    /// stands in the gap the other needs. They squeeze past at a crawl and
    /// swap places, each taking the other's spot (so nobody else in either
    /// lane is overlapped).
    pub(super) fn swap_lanes(&mut self, id: CarId, target: LaneId) {
        let c = &self.cars[id];
        let here = c.route[c.idx];
        let s = c.s;
        let other = self.net.lanes[target as usize].cars.iter().copied().filter(|&o| o != id).min_by(|&a, &b| (self.cars[a].s - s).abs().total_cmp(&(self.cars[b].s - s).abs()));
        let Some(o) = other else { return };
        let oc = &self.cars[o];
        if oc.v >= 0.5 || oc.entering || oc.hold > 0.0 || oc.crashed() || (oc.s - s).abs() > 3.0 || oc.change_pending(&self.net) != Some(here) {
            return;
        }
        let (s_a, s_b) = (s, oc.s);
        self.change_lane(id, target, None);
        self.change_lane(o, here, None);
        self.cars[id].s = s_b.min(self.net.lanes[target as usize].length);
        self.cars[o].s = s_a.min(self.net.lanes[here as usize].length);
        for l in [here, target] {
            let mut cars = std::mem::take(&mut self.net.lanes[l as usize].cars);
            cars.sort_by(|a, b| self.cars[*a].s.total_cmp(&self.cars[*b].s));
            self.net.lanes[l as usize].cars = cars;
        }
    }

    /// A lane change at the very end of a route, on a lane that leads
    /// nowhere (a carriageway running off the map), is pointless: the car
    /// is gone at the end whichever lane it is in. Routes to a map exit end
    /// on one chosen lane, so a car in another lane that could not merge on
    /// the way stopped at the map's edge to squeeze in, and the queue behind
    /// it stood for minutes (found in a player's save: the highway's three
    /// lanes funnelled into one at both ends of the map, cars standing up to
    /// five minutes). A car standing at the end of such a lane for
    /// `Rung::DeadEndGiveUp` seconds drops the change and leaves in its own
    /// lane. Only then: a car that merges on the way, as nearly all do,
    /// drives exactly as before.
    pub(super) fn drop_dead_end_changes(&mut self) {
        let lanes = &self.net.lanes;
        for car in self.cars.values_mut() {
            let n = car.route.len();
            if car.entering || n < 2 || car.idx + 2 != n || car.v >= 0.5 || !car.stuck_at(Rung::DeadEndGiveUp) {
                continue;
            }
            let (here, to) = (car.route[n - 2], car.route[n - 1]);
            let Some(l) = lanes.get(here as usize) else { continue };
            if l.next.is_empty() && l.is_beside(to) && car.s >= l.length - 3.0 {
                car.route.pop();
                car.s_end = car.s_end.min(l.length - 0.5).max(car.s.min(l.length - 0.5));
            }
        }
    }
}
