//! The kerb: cars set off from it, pull in to it and pull out of it into
//! a gap in the lane.

use super::*;

impl Traffic {
    pub(crate) fn insert_sorted(&mut self, lane: LaneId, car: CarId) {
        let s = self.cars[car].s;
        let list = &mut self.net.lanes[lane as usize].cars;
        let pos = list.iter().position(|&other| self.cars[other].s > s).unwrap_or(list.len());
        list.insert(pos, car);
    }

    pub fn spawn_car(&mut self, citizen: CitizenId, cargo: Option<Cargo>, route: Vec<LaneId>, s_start: f32, s_end: f32, color: u8) -> CarId {
        self.spawn_vehicle(crate::vehicle::VehicleRole::Unset, citizen, cargo, route, s_start, s_end, color)
    }

    /// [r33-traffic] (Step 8.2) Every vehicle comes onto the road here,
    /// with its role (`VehicleRole`; unset for a fleet that does not set
    /// one yet: `World::vehicle_role` works it out).
    pub fn spawn_vehicle(&mut self, role: crate::vehicle::VehicleRole, citizen: CitizenId, cargo: Option<Cargo>, route: Vec<LaneId>, s_start: f32, s_end: f32, color: u8) -> CarId {
        let lane = route[0];
        let (pos, dir) = self.net.lanes[lane as usize].point_at(s_start);
        let heading = dir.y.atan2(dir.x);
        let id = self.cars.insert(Car { citizen, cargo, route, idx: 0, s: s_start, s_end, v: 0.0, pos, heading, prev_pos: pos, prev_heading: heading, color, age: 0.0, bus: None, hold: 0.0, lateral: 0.0, stalled: 0.0, wait: Wait::Free, reason: StopReason::Moving, cooldown: 0.0, entering: false, blocked_by: None, replans: 0, avoided: Vec::new(), passing: false, turn_wait: 0.0, yielded: 0.0, siren: false, model: Default::default(), owned: None, role, errand: Default::default(), drive: DriveState::default(), toll_booth: 0, toll_paid: false, occupants: Vec::new(), glide_from: 0.0, glide_len: 0.0, glide_done: 0.0, stranded: false, bay: false, unit: None });
        // [r15-freight] (photo 2026-11-20 F2) Setting off from the kerb
        // where others already wait to pull out (lorries sent off from one
        // depot's gate, cars from one door): behind them, never on top of
        // them. Up to 36 lorries stood on one point at a cargo hub's gate.
        // (Lorries only: cars leave from their own spaces.)
        // [r37-merge] By the load, not `Car::heavy` (audit #21): the body is
        // set by the caller after the spawn, so here only the load is known.
        if cargo.is_some() {
            let s = self.kerb_room(lane, id);
            if (s - s_start).abs() > 0.01 {
                let (p, d) = self.net.lanes[lane as usize].point_at(s);
                let c = &mut self.cars[id];
                c.s = s;
                c.pos = p;
                c.prev_pos = p;
                c.heading = d.y.atan2(d.x);
                c.prev_heading = c.heading;
                if c.route.len() == 1 && c.s_end < s {
                    c.s_end = s;
                }
            }
        }
        self.pull_out(id);
        // [toll-inspect] Did it set off round a booth? (The world looks,
        // once it knows whether this is a bus or a city vehicle.)
        if self.net.tolls {
            self.toll_checks.push((id, s_start));
        }
        id
    }

    /// Pull a vehicle standing in its lane over to the kerb for `secs`
    /// (a lorry unloading, a van at a job): out of the lane so traffic
    /// passes, drawn at the kerb, and afterwards it pulls out like a car
    /// leaving a space. Its route from here must already be set.
    pub fn pull_in(&mut self, id: CarId, secs: f32) {
        self.pull_in_at(id, secs, false);
    }

    /// [r4-flags-look] (flag day 13 at (-589,89), "stacked trucks") As
    /// `pull_in`, for a lorry unloading at a site's kerb: it pulls in behind
    /// (or ahead of) whoever already stands there, never on top of them
    /// (every lorry for one site stopped at the same spot, eight drawn as
    /// one). A lorry pulled in again (stranded, retrying) moves off one it
    /// was left standing on, so old stacks part. Other stops keep their
    /// exact spot: a bus at its stop, a tow truck at its wreck, a car at
    /// its space are found there by reach.
    pub fn pull_in_queued(&mut self, id: CarId, secs: f32) {
        self.pull_in_at(id, secs, true);
    }

    fn pull_in_at(&mut self, id: CarId, secs: f32, queue: bool) {
        let Some(c) = self.cars.get(id) else { return };
        // [r5-fixes] A car in a stunt is off the lanes already and goes
        // back on only by `end_stunt`. Pulled in here (a takeover car that
        // hit a walker), it was marked waiting at the kerb, so the kerb
        // pulled it out into its lane list while it carried on with the
        // show; `end_stunt` then listed it on its new lane too, and the
        // old entry outlived the car: the "invalid SlotMap key" crash at a
        // crossing's siren look-up on fresh generated cities (day 5-6).
        if c.in_stunt() {
            return;
        }
        let lane = c.route[c.idx];
        let kerb = self.net.lanes[lane as usize].right.is_none();
        if !c.entering {
            self.net.lanes[lane as usize].cars.retain(|&o| o != id);
        }
        // [r39-cars] On an inner lane too: a truck leaving a bay for a turn
        // ahead waits to pull out there, and four stood in one.
        if queue {
            let s = self.kerb_room(lane, id);
            let c = &mut self.cars[id];
            c.s = s;
            // [r5-fixes] Lined up past the end of its route (Harvey's day-63
            // lorries stood at 14 m on a route ending at 4 m): it has
            // arrived where it stands, not short of a point behind it.
            if c.idx + 1 >= c.route.len() && c.s_end < s {
                c.s_end = s;
            }
        }
        let c = &mut self.cars[id];
        c.entering = true;
        c.v = 0.0;
        c.hold = c.hold.max(secs);
        c.stalled = 0.0;
        c.wait = Wait::Dwell;
        c.reason = c.dwell_reason();
        c.blocked_by = None;
        if kerb {
            c.lateral = LANE_WIDTH * 0.6;
        }
    }

    /// A new car joins its first lane only where there is room (no overlap
    /// with the vehicles there, nobody forced to brake hard); otherwise it
    /// waits at the kerb and tries again every step. After `COURTESY_AFTER`
    /// the next driver stops short for it (see the claims in `step`) and it
    /// commits as soon as its spot is physically clear; if standing traffic
    /// keeps the spot covered for `KERB_SLIDE_AFTER` it pulls out into the
    /// nearest real gap behind instead. So the kerb can never deadlock.
    pub(super) fn pull_out(&mut self, id: CarId) -> bool {
        // [r5-fixes] Off the lanes in a stunt: only `end_stunt` (which
        // ends it first) puts it back.
        if self.cars[id].in_stunt() {
            return false;
        }
        let lane = self.cars[id].route[self.cars[id].idx];
        let (len, s) = (self.cars[id].length(), self.cars[id].s);
        // [services] Lights and sirens pull straight out; traffic yields.
        let mut room = self.cars[id].siren || self.change_ok(id, lane, LC_SAFE_BRAKE).is_some();
        let (leader, follower) = self.neighbours_at(lane, s.min(self.net.lanes[lane as usize].length), len, id);
        if !room && self.cars[id].stuck_at(Rung::LetIn) {
            // Committed: only real overlap, or a follower too fast to stop, holds it.
            let clear_ahead = leader.is_none_or(|(_, g)| g >= 0.5);
            let clear_behind = follower.is_none_or(|(f, g)| g >= 0.5 && self.cars[f].v * self.cars[f].v <= 2.0 * LC_FORCED_BRAKE * g);
            room = clear_ahead && clear_behind;
        }
        if !room && self.cars[id].stuck_at(Rung::KerbSlide) {
            if let Some(at) = self.kerb_gap(lane, s, len, id) {
                self.cars[id].s = at;
                room = true;
            }
        }
        let blocker = match (leader, follower) {
            (Some((l, g)), _) if g < 0.5 => Some(l),
            (_, Some((f, _))) => Some(f),
            (Some((l, _)), None) => Some(l),
            _ => None,
        };
        let kerb = self.net.lanes[lane as usize].right.is_none();
        let c = &mut self.cars[id];
        if room {
            if c.entering {
                c.entering = false;
                c.cooldown = LC_COOLDOWN;
            }
            c.blocked_by = None;
            if c.wait == Wait::Entering {
                c.reason = StopReason::AtKerb { waiting_for: None };
            }
            // [r5-fixes] Listed once, on the lane it drives.
            if !self.net.lanes[lane as usize].cars.contains(&id) {
                self.insert_sorted(lane, id);
            }
        } else {
            c.blocked_by = blocker;
            c.reason = StopReason::AtKerb { waiting_for: blocker };
            if !c.entering {
                c.entering = true;
                c.wait = Wait::Entering;
                // Drawn pulled in at the kerb until it can go.
                if kerb {
                    c.lateral = LANE_WIDTH * 0.6;
                }
            }
        }
        room
    }

    /// [r19-jams] A vehicle at the kerb that the queue beside it has not
    /// let in for `KERB_TURN_AFTER` (a queue standing for hours: the kerb
    /// courtesy and the slide into a gap behind need it to move) pulls out
    /// the other way instead, from the kerb across the street, and finds
    /// its way from there. On Harvey's day-81 save cars stood at the kerb
    /// of Monsoon Drive and the streets by it for 10-17 h. True when it
    /// turned round; with no kerb lane the other way, or no way on from
    /// there, it waits on (and tries again after as long).
    pub(super) fn kerb_turn_round(&mut self, id: CarId) -> bool {
        let c = &self.cars[id];
        if !c.entering || c.hold > 0.0 || !c.stuck_at(Rung::KerbTurn) || c.siren || c.bus.is_some() || c.bay || c.in_stunt() {
            return false;
        }
        let here = c.route[c.idx];
        let (goal, s_end) = (*c.route.last().expect("route[idx] is there"), c.s_end);
        let lane = &self.net.lanes[here as usize];
        let LaneKind::Road { segment, forward, .. } = lane.kind else { return false };
        let along = (c.s / lane.length.max(0.1)).clamp(0.0, 1.0);
        let opposite = self.net.lanes_on(&segment).and_then(|ls| {
            ls.iter().copied().find(|&l| {
                let o = &self.net.lanes[l as usize];
                matches!(o.kind, LaneKind::Road { forward: f, .. } if f != forward) && o.right.is_none()
            })
        });
        // Its own kerb queue counts too: it waits there no longer for a
        // way that went on along this lane.
        self.cars[id].stalled = 0.0;
        let Some(opp) = opposite else { return false };
        let s_opp = self.net.lanes[opp as usize].length * (1.0 - along);
        let avoid: Vec<LaneId> = if here == goal { Vec::new() } else { vec![here] };
        let found = self.net.route_replan(opp, s_opp, goal, s_end, &avoid, None).or_else(|| self.net.route_lanes(opp, s_opp, goal, s_end));
        self.note_replan(id, crate::insight::Why::Stuck, Some(here), found.as_ref().map(|r| &r.0[..]));
        let Some((route, _, _)) = found else { return false };
        let (p, d) = self.net.lanes[opp as usize].point_at(s_opp);
        let c = &mut self.cars[id];
        c.route = route;
        c.idx = 0;
        c.s = s_opp;
        if c.route.len() == 1 && c.s_end < s_opp {
            c.s_end = s_opp;
        }
        c.pos = p;
        c.heading = d.y.atan2(d.x);
        c.blocked_by = None;
        c.replans = c.replans.saturating_add(1).min(8);
        c.age = 0.0;
        true
    }

    /// [r4-flags-look] Where on `lane` vehicle `id` can stand pulled in at
    /// the kerb (the position of its front) without overlapping the others
    /// already standing there: where it is if that is clear, else the
    /// nearest clear spot behind it (a metre apart), else ahead of them, else
    /// where it is (a lane too short for all of them).
    pub(super) fn kerb_room(&self, lane: LaneId, id: CarId) -> f32 {
        const GAP: f32 = 1.0;
        let (s, len) = (self.cars[id].s, self.cars[id].length());
        let lane_len = self.net.lanes[lane as usize].length;
        let mut taken: Vec<(f32, f32)> = self
            .cars
            .iter()
            .filter(|&(o, c)| o != id && c.entering && !c.bay && c.route.get(c.idx) == Some(&lane))
            .map(|(_, c)| (c.s - c.length(), c.s))
            .collect();
        if taken.is_empty() {
            return s;
        }
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let clear = |f: f32| taken.iter().all(|&(t0, t1)| f - len >= t1 + GAP || f + GAP <= t0);
        if clear(s) {
            return s;
        }
        // Behind: just short of the tail of each one standing behind us.
        let mut back: Vec<f32> = taken.iter().map(|&(t0, _)| t0 - GAP).filter(|&f| f <= s && f >= len).collect();
        back.sort_by(|a, b| b.total_cmp(a));
        if let Some(f) = back.into_iter().find(|&f| clear(f)) {
            return f;
        }
        let mut ahead: Vec<f32> = taken.iter().map(|&(_, t1)| t1 + GAP + len).filter(|&f| f >= s && f <= lane_len).collect();
        ahead.sort_by(|a, b| a.total_cmp(b));
        ahead.into_iter().find(|&f| clear(f)).unwrap_or(s)
    }

    /// The nearest place behind `s` on `lane` (within `KERB_SLIDE_REACH`)
    /// where a vehicle of `len` fits between standing or slow traffic with
    /// half a metre each side, as the position of its front.
    pub(super) fn kerb_gap(&self, lane: LaneId, s: f32, len: f32, skip: CarId) -> Option<f32> {
        let l = &self.net.lanes[lane as usize];
        let cars: Vec<&Car> = l.cars.iter().filter(|&&c| c != skip).map(|&c| &self.cars[c]).collect();
        // Spaces between consecutive vehicles (and before the first), back to front.
        let mut ahead_tail = f32::MAX;
        for k in (0..=cars.len()).rev() {
            let (behind_front, behind_v) = if k == 0 { (0.0f32, 0.0) } else { (cars[k - 1].s, cars[k - 1].v) };
            let front = (ahead_tail - 0.5).min(s).min(l.length);
            if front <= s && s - front <= KERB_SLIDE_REACH && front - len - 0.5 >= behind_front && behind_v < 2.0 && front >= len {
                return Some(front);
            }
            if k > 0 {
                ahead_tail = cars[k - 1].s - cars[k - 1].length();
                if s - ahead_tail > KERB_SLIDE_REACH + len {
                    break;
                }
            }
        }
        None
    }
}
