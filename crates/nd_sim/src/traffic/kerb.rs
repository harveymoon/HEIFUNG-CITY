//! The curb: vehicles set off from it, pull in to it and pull out of it into
//! a gap in the lane.
//!
//! [r45-crew] Two never stand in one another there. One that sets off waits
//! inside (`Car::inside`: a garage, a yard, beyond the map's edge) until the
//! place before its gate is free, so they come out one at a time; one that
//! pulls in stands behind or ahead of those there, and inside where the curb
//! has no place left.

use super::*;
use crate::vehicle::DisplayClass;

/// Who takes up the curb of a lane: from its tail to its front along it, and
/// whether it leaves as soon as it can (or stands there on purpose).
struct AtKerb {
    tail: f32,
    front: f32,
    id: CarId,
    leaving: bool,
}

/// By lane, everyone at its curb or just pulling away from it.
type KerbLine = crate::hash::FastMap<LaneId, Vec<AtKerb>>;

/// The room one leaves to whoever stands before and behind it as it comes out
/// to the curb, meters.
const CLEAR: f32 = 0.5;
/// How far to the side of its lane one at the curb is drawn, meters.
const AT_CURB: f32 = LANE_WIDTH * 0.6;
/// How far along the curb one that stops there looks for a free place, meters.
const PLACE_REACH: f32 = 60.0;

impl Car {
    /// [r45-apart] At the curb, and along it: a lane change it was in the middle
    /// of is over. (It kept the turn of that moment, up to 31 degrees, for as
    /// long as it stood there.)
    fn settle_at_curb(&mut self) {
        (self.lateral, self.glide_from) = (AT_CURB, 0.0);
        (self.drive.side, self.drive.slant) = (None, 0.0);
    }
}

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
        let id = self.cars.insert(Car { citizen, cargo, route, idx: 0, s: s_start, s_end, v: 0.0, pos, heading, prev_pos: pos, prev_heading: heading, color, age: 0.0, bus: None, hold: 0.0, lateral: 0.0, stalled: 0.0, wait: Wait::Free, reason: StopReason::Moving, cooldown: 0.0, entering: false, blocked_by: None, replans: 0, avoided: Vec::new(), passing: false, turn_wait: 0.0, yielded: 0.0, siren: false, model: Default::default(), owned: None, role, errand: Default::default(), inside: false, drive: DriveState::default(), toll_booth: 0, toll_paid: false, occupants: Vec::new(), glide_from: 0.0, glide_len: 0.0, glide_done: 0.0, stranded: false, bay: false, unit: None });
        // [r45-crew] A car drives straight off if it can. Whatever may be longer
        // waits inside for the next substep: its body, and with that its length,
        // is set by the caller after the spawn. (Lined up along the curb as if
        // they were cars, trucks 16 m long stood 5.5 m apart; and all the cars of
        // one garage, or 167 from out of town, stood on one spot.)
        let car = cargo.is_none() && role.display_class() == DisplayClass::Car && !self.at_gate(id).is_some_and(|a| a.leaving);
        if !(car && self.pull_out(id)) {
            let c = &mut self.cars[id];
            (c.entering, c.inside, c.wait, c.lateral) = (true, true, Wait::Entering, 0.0);
            c.reason = StopReason::Inside { waiting_for: c.blocked_by };
        }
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

    /// [r45-apart] As `pull_in`, at the free place at the curb nearest to where it
    /// is; with none near, right there.
    pub fn pull_over(&mut self, id: CarId, secs: f32) {
        if let Some(s) = self.place_near(id) {
            self.cars[id].s = s;
        }
        self.pull_in_at(id, secs, false);
    }

    /// The free place at the curb nearest to where `id` is, as the place of its
    /// front along its lane.
    fn place_near(&self, id: CarId) -> Option<f32> {
        let c = self.cars.get(id).filter(|c| !c.in_stunt())?;
        let lane = c.route[c.idx];
        let l = &self.net.lanes[lane as usize];
        if l.right.is_some() || l.is_connector() {
            return None;
        }
        self.kerb_room(lane, c.s, id).filter(|s| (s - c.s).abs() <= PLACE_REACH)
    }

    /// [r45-apart] Where `id` stands at the curb once it is off the lanes (a cab at
    /// a rank, a police car at a call): its middle and which way it faces. Nobody
    /// else takes that place from now on. None where nothing is free, unless it
    /// `must` stand here.
    pub(crate) fn stand_at_curb(&mut self, id: CarId, must: bool) -> Option<(Vec2, f32)> {
        let place = self.place_near(id);
        if place.is_none() && !must {
            return None;
        }
        let c = self.cars.get(id)?;
        let (lane, s, len, wid) = (c.route[c.idx], place.unwrap_or(c.s), c.length(), super::hazard::body_width(c));
        let (p, d) = self.net.lanes[lane as usize].point_at(s - len * 0.5);
        let aside = if self.net.lanes[lane as usize].right.is_none() { AT_CURB } else { 0.0 };
        let (at, heading) = (p + d.perp() * aside, d.y.atan2(d.x));
        self.parked.lanes.entry(lane).or_default().push((s - len, s));
        self.curb_taken(lane, SceneZone::new(at, heading, len * 0.5, wid * 0.5));
        Some((at, heading))
    }

    /// `zone` stands at the curb of `lane` as of now.
    pub(crate) fn curb_taken(&mut self, lane: LaneId, zone: SceneZone) {
        if let LaneKind::Road { segment, .. } = self.net.lanes[lane as usize].kind {
            self.at_curbs.entry(segment).or_default().push(zone);
        }
    }

    /// [r45-apart] One about to stop at the curb at the end of its way drives on to
    /// (or stops short at) a place that is free there, as long as it can still
    /// stop at it: the one nearest to where it was going.
    pub(crate) fn aim_for_curb(&mut self, id: CarId) {
        let c = &self.cars[id];
        let lane = c.route[c.idx];
        let l = &self.net.lanes[lane as usize];
        if c.idx + 1 != c.route.len() || c.entering || l.right.is_some() || l.is_connector() || !(0.0..PLACE_REACH).contains(&(c.s_end - c.s)) {
            return;
        }
        let from = c.s + c.v * c.v / (2.0 * IDM_BRAKE) + 1.0;
        if let Some(s) = self.free_place(lane, c.s_end, id, from) {
            self.cars[id].s_end = s;
        }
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
        // [r45-crew] With no place left at the curb, or in a lane without one (a
        // truck leaving a bay for a turn ahead), it stands in the yard.
        let place = if queue && kerb { self.kerb_room(lane, self.cars[id].s, id) } else { None };
        let c = &mut self.cars[id];
        let seen = !c.out_of_sight();
        c.inside = if queue { place.is_none() } else { c.entering && c.inside };
        // [r45-apart] Seen turning in there.
        if seen && c.inside && kerb {
            let len = c.length();
            let to = DriveIn::onto_the_lot(c.pos, c.heading, len, LANE_WIDTH + SHOULDER + len.max(8.0));
            self.drive_ins.push(DriveIn { car: id, from: c.pos, heading: c.heading, to, length: len });
        }
        if let Some(s) = place {
            c.s = s;
            // [r5-fixes] Lined up past the end of its route (Harvey's day-63
            // lorries stood at 14 m on a route ending at 4 m): it has
            // arrived where it stands, not short of a point behind it.
            if c.idx + 1 >= c.route.len() && c.s_end < s {
                c.s_end = s;
            }
        }
        c.entering = true;
        c.v = 0.0;
        c.hold = c.hold.max(secs);
        c.stalled = 0.0;
        c.wait = Wait::Dwell;
        c.reason = c.dwell_reason();
        c.blocked_by = None;
        c.glide_from = 0.0;
        if kerb {
            c.settle_at_curb();
        }
        if kerb && !c.inside {
            let (half, wid) = (c.length() * 0.5, super::hazard::body_width(c) * 0.5);
            let (p, d) = self.net.lanes[lane as usize].point_at(c.s - half);
            self.curb_taken(lane, SceneZone::new(p + d.perp() * AT_CURB, d.y.atan2(d.x), half, wid));
        }
    }

    /// [r45-crew] What car `c` takes up at the curb of its lane, if it is there:
    /// waiting to pull out, stopped on purpose, or just pulling away.
    fn at_kerb(&self, id: CarId, c: &Car) -> Option<(LaneId, AtKerb)> {
        let &lane = c.route.get(c.idx)?;
        let away = c.lateral > AT_CURB * 0.5 && self.net.lanes[lane as usize].right.is_none();
        if c.bay || c.in_stunt() || c.out_of_sight() || !(c.entering || away) {
            return None;
        }
        let leaving = if c.entering { c.hold <= 0.0 } else { !c.crashed() };
        Some((lane, AtKerb { tail: c.s - c.length(), front: c.s, id, leaving }))
    }

    fn kerb_line(&self) -> KerbLine {
        let mut line = KerbLine::default();
        for (lane, at) in self.cars.iter().filter_map(|(id, c)| self.at_kerb(id, c)) {
            line.entry(lane).or_default().push(at);
        }
        line
    }

    /// Who stands before the gate `id` waits behind: one who will leave before
    /// one who stays.
    fn before_gate<'a>(&self, id: CarId, line: &'a KerbLine) -> Option<&'a AtKerb> {
        let c = &self.cars[id];
        let (tail, front) = (c.s - c.length() - CLEAR, c.s + CLEAR);
        line.get(&c.route[c.idx])?.iter().filter(|a| a.id != id && a.tail < front && a.front > tail).max_by_key(|a| a.leaving)
    }

    /// The same for one vehicle alone, setting off now.
    fn at_gate(&self, id: CarId) -> Option<AtKerb> {
        let mut line = self.kerb_line();
        let k = self.before_gate(id, &line)?.id;
        line.remove(&self.cars[id].route[self.cars[id].idx])?.into_iter().find(|a| a.id == k)
    }

    /// Is the curb free where `id` sets off, so that it is seen pulling away from it?
    pub(crate) fn curb_is_free(&self, id: CarId) -> bool {
        let c = &self.cars[id];
        self.at_gate(id).is_none() && !self.parked_between(c.route[c.idx], c.s - c.length(), c.s)
    }

    /// [r45-apart] Is a car parked at the curb of `lane` between `tail` and `front`?
    pub(super) fn parked_between(&self, lane: LaneId, tail: f32, front: f32) -> bool {
        self.parked.lanes.get(&lane).is_some_and(|p| p.iter().any(|&(t, f)| t < front && f > tail))
    }

    /// [r45-apart] Everyone at the curb of a street but the parked cars, for
    /// whoever looks for a place to park there (`Traffic::at_curbs`).
    pub(super) fn find_at_curbs(&self) -> crate::hash::FastMap<SegmentId, Vec<SceneZone>> {
        let mut by = crate::hash::FastMap::<SegmentId, Vec<SceneZone>>::default();
        for &(segment, zone) in &self.parked.others {
            by.entry(segment).or_default().push(zone);
        }
        for (id, c) in self.cars.iter() {
            let Some((lane, _)) = self.at_kerb(id, c) else { continue };
            if let LaneKind::Road { segment, .. } = self.net.lanes[lane as usize].kind {
                by.entry(segment).or_default().push(c.zone());
            }
        }
        by
    }

    /// Does an engine stand at a fire where one with its front at `front` on
    /// `lane` would stand at the curb?
    fn scene_at_curb(&self, lane: LaneId, front: f32, len: f32) -> bool {
        let (p, d) = self.net.lanes[lane as usize].point_at(front - len * 0.5);
        self.scenes.iter().any(|z| z.stands_in(p + d.perp() * AT_CURB, (len * 0.5 + CLEAR, 1.2)))
    }

    /// One waiting inside comes out to the curb once nobody stands before its
    /// gate, and pulls out from there like any other. It waits for whoever is
    /// about to leave that place (`None`); past one who stays there (a truck
    /// unloading, an engine at a fire), with its siren on, and into a lane
    /// without a curb it goes straight out into a gap. True when it is on its way.
    fn come_out(&mut self, id: CarId, line: &mut KerbLine) -> Option<bool> {
        let c = &self.cars[id];
        let (lane, siren) = (c.route[c.idx], c.siren);
        let kerb = self.net.lanes[lane as usize].right.is_none() && !self.scene_at_curb(lane, c.s, c.length()) && !self.parked_between(lane, c.s - c.length(), c.s);
        let before = self.before_gate(id, line).map(|a| (a.id, a.leaving));
        if let Some((other, _)) = before.filter(|b| b.1 && !siren) {
            self.cars[id].blocked_by = Some(other);
            return None;
        }
        let out = self.pull_out(id);
        if before.is_none() && kerb {
            // Seen from now on, at the curb or pulling away from it.
            let (p, d) = self.net.lanes[lane as usize].point_at(self.cars[id].s);
            let c = &mut self.cars[id];
            c.inside = false;
            c.settle_at_curb();
            // [r47-small] It is there when it comes into sight: it does not slide
            // over from the middle of the lane, where it was kept behind its gate.
            (c.pos, c.heading) = (p + d.perp() * AT_CURB, d.y.atan2(d.x));
            (c.prev_pos, c.prev_heading) = (c.pos, c.heading);
            (c.drive.wake, c.drive.poses) = (0, Vec::new());
            let at = AtKerb { tail: c.s - c.length(), front: c.s, id, leaving: true };
            line.entry(lane).or_default().push(at);
        }
        Some(out)
    }

    /// Cars at the curb pull out into a gap, or wait (counting the stall); then
    /// those inside, who have waited longest first.
    pub(super) fn pull_out_waiting(&mut self, dt: f32) {
        // [r5-fixes] Not a car in a stunt: `end_stunt` puts it back.
        let (mut inside, mut waiting): (Vec<CarId>, Vec<CarId>) = self.cars.iter().filter(|(_, c)| c.entering && !c.in_stunt()).map(|(id, _)| id).partition(|&id| self.cars[id].inside);
        inside.sort_by(|&a, &b| self.cars[b].stalled.total_cmp(&self.cars[a].stalled));
        let mut line = None;
        waiting.append(&mut inside);
        for id in waiting {
            // Standing there on purpose (unloading): not waiting yet.
            if self.cars[id].hold > 0.0 {
                let c = &mut self.cars[id];
                c.hold -= dt;
                c.v = 0.0;
                c.stalled = 0.0;
                c.wait = Wait::Dwell;
                c.reason = c.dwell_reason();
                continue;
            }
            let out = if self.cars[id].inside {
                let mut now = line.take().unwrap_or_else(|| self.kerb_line());
                let out = self.come_out(id, &mut now);
                line = Some(now);
                out
            } else {
                Some(self.pull_out(id))
            };
            if out != Some(true) {
                let c = &mut self.cars[id];
                c.stalled += dt;
                c.wait = Wait::Entering;
                c.reason = c.waiting_reason();
                // (Not behind another who is stuck there: that one first.)
                if out.is_some() && c.stuck_at(Rung::KerbTurn) {
                    self.kerb_turn_round(id);
                }
            }
        }
    }

    /// Curb spots where one has waited long enough to be let in, for
    /// `kerb_claims`: not one inside who waits for another to leave first.
    pub(super) fn let_in(&self) -> impl Iterator<Item = (CarId, &Car)> {
        let long = |c: &Car| c.entering && c.stuck_at(Rung::LetIn);
        let line = if self.cars.values().any(|c| c.inside && long(c)) { self.kerb_line() } else { KerbLine::default() };
        self.cars.iter().filter(move |&(id, c)| long(c) && !(c.inside && self.before_gate(id, &line).is_some_and(|a| a.leaving)))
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
        // Committed: only real overlap, or a follower too fast to stop, holds it.
        room = room || self.cars[id].stuck_at(Rung::LetIn) && self.room_to_commit((leader, follower), 0.5);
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
                (c.entering, c.inside) = (false, false);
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
            c.reason = c.waiting_reason();
            if !c.entering {
                c.entering = true;
                c.wait = Wait::Entering;
                // Drawn pulled in at the kerb until it can go.
                if kerb {
                    c.settle_at_curb();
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
        let opposite = self.net.across(here, c.s);
        // Its own kerb queue counts too: it waits there no longer for a
        // way that went on along this lane.
        self.cars[id].stalled = 0.0;
        let Some((opp, across)) = opposite else { return false };
        // [r45-crew] (To where nobody stands on that side.)
        let Some(s_opp) = self.kerb_room(opp, across, id).filter(|s| (s - across).abs() <= KERB_SLIDE_REACH) else { return false };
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
        c.inside = false;
        c.settle_at_curb();
        c.blocked_by = None;
        c.replans = c.replans.saturating_add(1).min(8);
        c.age = 0.0;
        true
    }

    /// [r4-flags-look] Where on `lane` vehicle `id` can stand pulled in at
    /// the curb by `s` (the position of its front) without overlapping the
    /// others already standing there: right there if that is clear, else the
    /// nearest clear spot behind it (a meter apart), else ahead of them, else
    /// nowhere (a lane too short for all of them).
    fn kerb_room(&self, lane: LaneId, s: f32, id: CarId) -> Option<f32> {
        self.free_place(lane, s, id, f32::MIN)
    }

    /// As `kerb_room`, no further back than `from`.
    fn free_place(&self, lane: LaneId, s: f32, id: CarId, from: f32) -> Option<f32> {
        const GAP: f32 = 1.0;
        // (What a spot right behind one's tail may be off by rounding.)
        const SLACK: f32 = 0.01;
        let len = self.cars[id].length();
        let lane_len = self.net.lanes[lane as usize].length;
        // (Not one that is already pulling away; a wreck left there, yes.)
        let there = |(o, c): (CarId, &Car)| self.at_kerb(o, c).filter(|(l, a)| o != id && *l == lane && (c.entering || !a.leaving)).map(|(_, a)| (a.tail, a.front));
        let mut taken: Vec<(f32, f32)> = self.cars.iter().filter_map(there).collect();
        // [r45-apart] Nor in a parked car.
        taken.extend(self.parked.lanes.get(&lane).into_iter().flatten());
        // Nor in an engine at a fire.
        let (p, d) = self.net.lanes[lane as usize].point_at(s);
        taken.extend(self.scenes.iter().map(|z| (z.pos - p, z.half_len)).filter(|(q, _)| (0.0..4.0).contains(&q.dot(d.perp())) && q.dot(d).abs() < KERB_SLIDE_REACH).map(|(q, half)| (s + q.dot(d) - half, s + q.dot(d) + half)));
        if taken.is_empty() {
            return Some(s);
        }
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let clear = |f: f32| taken.iter().all(|&(t0, t1)| f - len >= t1 + GAP - SLACK || f + GAP - SLACK <= t0);
        if clear(s) {
            return Some(s);
        }
        // Behind: just short of the tail of each one standing behind us.
        let mut back: Vec<f32> = taken.iter().map(|&(t0, _)| t0 - GAP).filter(|&f| f <= s && f >= len.max(from)).collect();
        back.sort_by(|a, b| b.total_cmp(a));
        if let Some(f) = back.into_iter().find(|&f| clear(f)) {
            return Some(f);
        }
        let mut ahead: Vec<f32> = taken.iter().map(|&(_, t1)| t1 + GAP + len).filter(|&f| f >= s && f <= lane_len).collect();
        ahead.sort_by(|a, b| a.total_cmp(b));
        ahead.into_iter().find(|&f| clear(f))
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
