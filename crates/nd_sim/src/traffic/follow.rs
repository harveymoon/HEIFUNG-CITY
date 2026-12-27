//! Car following: the intelligent driver model, what a driver sees ahead
//! (signals, junctions, rail crossings, the car in front) and passing a
//! waiting left-turner.

use super::*;

/// The intelligent driver model with a driver's own headway and acceleration.
pub(super) fn idm_with(v: f32, v0: f32, gap: f32, dv: f32, headway: f32, accel: f32) -> f32 {
    let gap = gap.max(0.1);
    let s_star = IDM_MIN_GAP + (v * headway + v * dv / (2.0 * (accel * IDM_BRAKE).sqrt())).max(0.0);
    // Over the desired speed the free-road term brakes firmly, not
    // without limit (see `FREE_BRAKE`).
    let free = (accel * (1.0 - (v / v0.max(0.1)).powi(4))).max(-FREE_BRAKE);
    free - accel * (s_star / gap).powi(2)
}

impl Traffic {
    /// [r39-cars] The last vehicle on `lane` other than `me`. A route around
    /// a short loop (the 4-6 m pieces inside a big junction, a turn back)
    /// comes by the lane a driver is still on: a bus saw its own tail there,
    /// waited behind it for hours and locked the middle of Harvey's DC2.
    pub(super) fn tail_on(&self, lane: LaneId, me: &Car) -> Option<CarId> {
        self.net.lanes[lane as usize].cars.iter().copied().find(|&c| !std::ptr::eq(&self.cars[c], me))
    }

    /// Would the car `me` entering the connector `conn` find no room on `exit`?
    /// Room is measured with the real vehicles on the exit lane: a bus
    /// takes nearly three cars' worth. `strict` (a real junction, where a
    /// car left in the box blocks cross traffic) also counts a stopped
    /// tail right at the start of the exit as no room.
    pub(super) fn exit_blocked(&self, conn: &Lane, exit: LaneId, strict: bool, me: &Car) -> bool {
        let el = &self.net.lanes[exit as usize];
        // ([r45-apart] One that reaches back over it from beyond takes up its end.)
        let over = self.tail_over(exit, me).map_or(0.0, |(tail, _)| el.length - tail.max(0.0));
        let queue: f32 = over + el.cars.iter().map(|&c| &self.cars[c]).filter(|c| !std::ptr::eq(*c, me)).map(|c| c.length() + IDM_MIN_GAP).sum::<f32>();
        let last = self.last_on(exit, me).map(|(tail, c)| (tail, self.cars[c].v));
        // Its tail is at the very start and the lane is packed, or that
        // tail is not moving off.
        let blocked = last.is_some_and(|(tail, v)| tail < IDM_MIN_GAP + 1.0 && (queue > el.length - conn.length || (strict && v < 0.5)));
        let tail_near = last.is_some_and(|(tail, _)| tail < 0.5);
        if strict && !conn.cars.is_empty() {
            // Room left at the start of the exit for the cars already in
            // the junction heading there, while its tail stands: counting
            // only the exit's own queue let a run of cars into the box
            // behind one another, and the last of them stood in it.
            let in_box: f32 = conn.cars.iter().map(|&c| self.cars[c].length() + IDM_MIN_GAP).sum();
            if last.is_some_and(|(tail, v)| v < 0.5 && tail < in_box + CAR_LENGTH + IDM_MIN_GAP) {
                return true;
            }
        }
        blocked || (tail_near && !conn.cars.is_empty())
    }

    /// [r40-crossing] (BH40-1) Metres of road on `car`'s route past the
    /// connector at route index `k` (a level crossing's) before the first
    /// place it may have to stop there: the tail of a vehicle ahead, or the
    /// stop line of a junction not open to it now (red, closed by a
    /// takeover or a crossing). A junction it may enter now is counted
    /// through, with the road beyond. Its journey ending on the way is room
    /// enough (it leaves the road there).
    pub(super) fn room_past(&self, car: &Car, k: usize) -> f32 {
        let need = car.length() + IDM_MIN_GAP;
        let mut room = 0.0;
        let mut prev = car.route[k];
        for &l in car.route.iter().skip(k + 1) {
            let lane = &self.net.lanes[l as usize];
            if self.net.lanes[prev as usize].is_beside(l) {
                // A lane change: the lane beside runs alongside.
                prev = l;
                continue;
            }
            if lane.is_connector() && (!lane.green || lane.blocked || lane.rail_closed) {
                return room;
            }
            if let Some((tail, _)) = self.last_on(l, car) {
                return room + tail.max(0.0);
            }
            room += lane.length;
            if room >= need {
                return room;
            }
            prev = l;
        }
        need
    }

    /// A connector inside a junction of three or more streets (not a bend).
    pub(super) fn at_junction(&self, conn: &Lane) -> bool {
        let LaneKind::Connector { node, .. } = conn.kind else { return false };
        self.net.node_intersection.get(node.0 as usize).and_then(|&i| self.net.intersections.get(i)).is_some_and(|i| i.approaches >= 3)
    }

    /// The speed limit a driver drives to: the limit where it is, or lower
    /// when a lane ahead on its route has a lower one it must brake for
    /// now to meet it at `ANTICIPATE_BRAKE` (a ramp easing down, a turn).
    pub(super) fn limit_ahead(&self, car: &Car, lane: &Lane) -> f32 {
        // [r4-hillside] Slower up (and down) a steep street; a bus or a
        // lorry slower still. A unit on a call under its siren keeps its
        // foot down: everyone else gives way to it on the hill.
        let share = if car.siren { 1.0 } else { lane.climb_share(car.bus.is_some() || car.heavy()) };
        let mut limit = lane.limit_at(car.s) * share;
        // The end of this lane (a ramp lane easing down).
        let to_end = (lane.length - car.s).max(0.0);
        limit = limit.min((lane.limit_end * lane.limit_end + 2.0 * ANTICIPATE_BRAKE * to_end).sqrt());
        let mut dist = to_end;
        let mut prev = lane;
        for &next in car.route.iter().skip(car.idx + 1).take(LANES_AHEAD) {
            if dist > ANTICIPATE_REACH {
                break;
            }
            let nl = &self.net.lanes[next as usize];
            if prev.is_beside(next) {
                // A lane change: the lane beside runs alongside, no farther.
                prev = nl;
                continue;
            }
            let reach = |v: f32, d: f32| (v * v + 2.0 * ANTICIPATE_BRAKE * d).sqrt();
            limit = limit.min(reach(nl.speed_limit, dist)).min(reach(nl.limit_end, dist + nl.length));
            dist += nl.length;
            prev = nl;
        }
        limit
    }

    /// Gap, leader speed and the reason for a car with no leader on its
    /// own lane: look down the route for the next car or a red light.
    /// With the stop reason where this decides it (who it gives way to;
    /// `None`: the reason follows from the wait and the blocker).
    pub(super) fn lookahead(&self, car: &Car, lane: &Lane) -> (f32, f32, Wait, Option<LaneId>, Option<StopReason>) {
        let mut dist = lane.length - car.s;
        let route = &car.route;
        let mut prev = route[car.idx];
        let mut ring_go = false;
        let mut run = None;
        for (k, &next) in route.iter().enumerate().skip(car.idx + 1).take(LANES_AHEAD) {
            if self.net.lanes[prev as usize].is_beside(next) {
                // A lane change further on; the car deals with it there, and
                // comes up to it in its own lane.
                if let (_, Some((tail, who))) = self.own_lane(car, k - 1, dist) {
                    return (tail, self.cars[who].v, Wait::Leader, run, Some(StopReason::Queued { behind: who }));
                }
                break;
            }
            let nl = &self.net.lanes[next as usize];
            if nl.is_connector() && nl.blocked {
                // [driving] A takeover holds the junction.
                return (dist - 1.0 + IDM_MIN_GAP, 0.0, Wait::Blocked, None, Some(StopReason::Takeover));
            }
            if nl.is_connector() && !nl.green {
                // [driving] Late ambers and reds, by temperament.
                if car.drive.running == Some(next) || (run.is_none() && Self::runs_red(car, nl, dist)) {
                    run = Some(next);
                } else {
                    // Stop line just before the lane ends; the min gap keeps the nose clear.
                    return (dist - 1.0 + IDM_MIN_GAP, 0.0, Wait::Signal, None, None);
                }
            }
            // Do not enter a junction unless the exit lane has room: this is
            // what keeps a saturated grid from locking up.
            if nl.is_connector() && !lane.is_connector() && k == car.idx + 1 {
                if let LaneKind::Connector { node, approach } = nl.kind {
                    // Roundabouts: entries give way to the ring, the ring has priority.
                    let ring = self.net.rings.nodes.contains_key(&node);
                    if ring {
                        match self.ring_wait(car, next, dist) {
                            roundabout::RingCall::Wait(gap, v, why) => return (gap, v, why, None, (why == Wait::Yield).then_some(StopReason::Roundabout)),
                            roundabout::RingCall::Go => ring_go = true,
                        }
                    }
                    if let Some(inter) = self.net.node_intersection.get(node.0 as usize).and_then(|&i| self.net.intersections.get(i)) {
                        // Merging traffic yields; the highway mainline does not.
                        // [r27-yield] (PT31-26) Only to vehicles whose
                        // movement crosses or merges into this one's
                        // (`traffic/conflict.rs`).
                        let barging = run.is_some() || car.drive.profile.ignores_signals;
                        if !barging && Self::gives_way_here(ring, inter, lane) && (self.legacy_rules() || dist < Self::give_way_reach(car)) {
                            if let Some((rule, to)) = self.give_way_at(car, lane, next, inter, approach) {
                                let why = if ring {
                                    StopReason::Roundabout
                                } else if rule == super::conflict::YieldRule::Oncoming { StopReason::TurningLeft { to } } else { StopReason::GiveWay { to } };
                                return (dist - 1.0 + IDM_MIN_GAP, 0.0, Wait::Yield, None, Some(why));
                            }
                        }
                    }
                }
                // [r40-crossing] (BH40-1) Onto a level crossing only with
                // room past it for the whole vehicle ("keep the box clear"):
                // a lorry drove onto one with 2 m of road before a red
                // light, stood on the track and held a train for days.
                if nl.rail_box {
                    if self.room_past(car, k) < car.length() + IDM_MIN_GAP {
                        return (dist - 1.0 + IDM_MIN_GAP, 0.0, Wait::ExitFull, None, None);
                    }
                } else if let Some(&exit) = route.get(k + 1).filter(|_| !ring_go && !nl.joint) {
                    if self.exit_blocked(nl, exit, self.at_junction(nl), car) {
                        return (dist - 1.0 + IDM_MIN_GAP, 0.0, Wait::ExitFull, None, None);
                    }
                }
            }
            // [r47-small] Where its way ends it stops, and brakes for that before it is on that
            // piece of street. (It saw its stop only once it was there: in a bend, on pieces of
            // 4 m, or right behind a corner it ran past it and was set back by a meter.) A stop
            // at the very start of a piece: just into it, or it never quite gets there.
            let to_stop = if k + 1 == route.len() { dist + car.s_end.max(1.0) + IDM_MIN_GAP } else { f32::MAX };
            if let Some((tail, first)) = self.last_on(next, car).filter(|t| dist + t.0 < to_stop) {
                return (dist + tail, self.cars[first].v, Wait::Leader, run, None);
            }
            if to_stop < f32::MAX {
                return (to_stop, 0.0, Wait::Arriving, run, None);
            }
            dist += nl.length;
            if dist > LOOKAHEAD {
                break;
            }
            prev = next;
        }
        (LOOKAHEAD * 2.0, ROAD_SPEED, Wait::Free, run, None)
    }

    /// [r23-roads] (GAP-6) Is a car coming along the main road into
    /// intersection `inter` (on an approach other than `approach`) that a
    /// side-road driver must let by: moving, and at the line within
    /// `GIVE_WAY_SECONDS` (looking one lane back as well).
    pub(super) fn main_road_coming(&self, inter: &Intersection, approach: usize) -> bool {
        let lanes = &self.net.lanes;
        let coming = |c: CarId, to_line: f32| {
            let c = &self.cars[c];
            c.v > 1.0 && !c.crashed() && to_line < (c.v * GIVE_WAY_SECONDS).max(8.0)
        };
        inter.incoming.iter().any(|&(lid, ap)| {
            let lane = &lanes[lid as usize];
            if ap == approach || self.net.control_of(lane) != Control::Major {
                return false;
            }
            if let Some(&h) = lane.cars.last() {
                return coming(h, lane.length - self.cars[h].s);
            }
            lane.prev.iter().any(|&p| {
                let pl = &lanes[p as usize];
                pl.cars.last().is_some_and(|&h| coming(h, lane.length + pl.length - self.cars[h].s))
            })
        })
    }

    /// [rail-crossing] The gap to the stop line of a level crossing ahead
    /// on the route whose lights are on, or `None`: none ahead, the car is
    /// on the crossing already (it drives off), or it is too close to stop
    /// at [`RAIL_STOP_BRAKE`] (it goes on over and clears it, as drivers do
    /// when the lights come on just in front of them).
    pub(super) fn rail_gap(&self, car: &Car, lane: &Lane) -> Option<f32> {
        if lane.is_connector() {
            return None;
        }
        let mut dist = lane.length - car.s;
        let mut prev = car.route[car.idx];
        for &next in car.route.iter().skip(car.idx + 1).take(LANES_AHEAD) {
            if self.net.lanes[prev as usize].is_beside(next) {
                prev = next;
                continue;
            }
            let nl = &self.net.lanes[next as usize];
            if nl.is_connector() && nl.rail_closed {
                let stop = dist - RAIL_STOP_SHORT;
                // Already braking for it: carries on braking (the decision
                // is not taken again at every step).
                if car.wait != Wait::RailCrossing && car.v * car.v > 2.0 * RAIL_STOP_BRAKE * stop.max(0.0) {
                    return None;
                }
                return Some(stop + IDM_MIN_GAP);
            }
            dist += nl.length;
            if dist > LOOKAHEAD {
                break;
            }
            prev = next;
        }
        None
    }

    /// The turn of the connector a car on a road lane takes next, if any.
    pub(super) fn next_turn(&self, car: &Car) -> Option<i8> {
        let here = &self.net.lanes[car.route[car.idx] as usize];
        if here.is_connector() {
            return None;
        }
        let next = &self.net.lanes[*car.route.get(car.idx + 1)? as usize];
        next.is_connector().then_some(next.turn)
    }

    /// A left turner at the head of its lane, close to the stop line and
    /// slow: someone the car behind may pass on the right.
    pub(super) fn waiting_left(&self, lane: &Lane, id: CarId) -> bool {
        let c = &self.cars[id];
        lane.cars.last() == Some(&id) && c.v < 3.0 && lane.length - c.s < 25.0 && self.next_turn(c) == Some(-1)
    }

    /// How far right of its lane centre a car can squeeze past another on
    /// this lane without touching the kerb, if there is room at all.
    pub(super) fn pass_offset(lane: &Lane) -> Option<f32> {
        let room = LANE_WIDTH * 0.5 + SHOULDER - CAR_WIDTH * 0.5 - 0.15;
        let need = CAR_WIDTH + 0.25;
        (lane.right.is_none() && room >= need).then_some(need)
    }
}
