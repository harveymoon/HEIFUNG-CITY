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
pub(crate) struct AtKerb {
    tail: f32,
    front: f32,
    id: CarId,
    leaving: bool,
    /// Pulling away already.
    away: bool,
}

/// By lane, everyone at its curb or just pulling away from it.
pub(crate) type KerbLine = crate::hash::FastMap<LaneId, Vec<AtKerb>>;

/// [r47-small] The curb of a street as one line, as far as the street runs on without a corner:
/// its lanes at the curb, each with where it begins along it (m; the one asked for at 0). A bend
/// lies in pieces of 4 m, and a footpath cuts a street in two: whoever looked for a place on the
/// last piece of its way alone found none there, or one its tail stuck out of.
type Curb = Vec<(LaneId, f32)>;

/// The room one leaves to whoever stands before and behind it as it comes out
/// to the curb, meters.
const CLEAR: f32 = 0.5;
/// How far to the side of its lane one at the curb is drawn, meters.
const AT_CURB: f32 = LANE_WIDTH * 0.6;
/// How far along the curb one that stops there looks for a free place, meters.
const PLACE_REACH: f32 = 60.0;
/// [r47-small] ...and before the lane it stops on: over how many pieces of its way, and how
/// many seconds it is until it is asked again (`World::aim_for_curbs`).
const PIECES_AHEAD: usize = 6;
const ASKED_EVERY: f32 = 4.0;
/// The room between those who stand at the curb, meters.
const GAP: f32 = 1.0;
/// [r47-small] Free curb behind a place that one rolls into nose first, meters: its tail
/// passes whoever stands there only once it is well on its way in.
const ROLLS_IN: f32 = 7.0;
/// ...and how much further than the nearest free place a driver goes for that, meters.
const FOR_ROOM: f32 = 25.0;

impl Car {
    /// [r45-apart] At the curb, and along it: a lane change it was in the middle
    /// of is over. (It kept the turn of that moment, up to 31 degrees, for as
    /// long as it stood there.)
    fn settle_at_curb(&mut self) {
        (self.lateral, self.glide_from) = (AT_CURB, 0.0);
        (self.drive.side, self.drive.slant, self.drive.place, self.drive.rolled) = (None, 0.0, None, 0.0);
    }

    /// [r47-small] The lane at the end of its way, if there is a place at the curb there that it
    /// is going to roll into.
    pub(crate) fn has_its_place(&self) -> Option<LaneId> {
        self.drive.place.filter(|&(lane, s)| self.route.last() == Some(&lane) && s == self.s_end).map(|(lane, _)| lane)
    }

    /// [r47-small] How far to the side it should be by now on its way in to the curb (m), if it
    /// rolls to a place there (`Traffic::aim_for_curb`) and no corner or lane change lies before
    /// it: an S over some 12 to 18 m, the longer the longer it is, and straight on for its last
    /// half length.
    pub(super) fn rolls_in(&self, net: &LaneNetwork) -> Option<f32> {
        self.has_its_place()?;
        let mut rest = self.s_end - self.s;
        for w in self.route[self.idx..].windows(2) {
            let (l, next) = (&net.lanes[w[0] as usize], &net.lanes[w[1] as usize]);
            if !l.joint && !next.joint {
                return None;
            }
            rest += l.length;
        }
        let half = self.length() * 0.5;
        let on = 1.0 - (rest - half) / (10.0 + half);
        Some(AT_CURB * 0.5 * (1.0 - (on.clamp(0.0, 1.0) * std::f32::consts::PI).cos()))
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

    /// The curb along `lane`, `back` meters behind its start and `on` meters past it at least,
    /// as far as there is any.
    fn curb_along(&self, lane: LaneId, back: f32, on: f32) -> Curb {
        let lanes = &self.net.lanes;
        // The next piece of it over the joint `j`.
        let piece = |j: Option<&LaneId>, ahead: bool, curb: &Curb| {
            let j = &lanes[*j? as usize];
            let l = *if ahead { j.next.first() } else { j.prev.first() }?;
            (j.joint && lanes[l as usize].right.is_none() && curb.iter().all(|c| c.0 != l)).then_some((l, j.length))
        };
        let mut curb = vec![(lane, 0.0)];
        while let Some((l, gap)) = Some(curb[0]).filter(|c| c.1 > -back).and_then(|(l, _)| piece(lanes[l as usize].prev.first(), false, &curb)) {
            curb.insert(0, (l, curb[0].1 - gap - lanes[l as usize].length));
        }
        let end = |c: (LaneId, f32)| c.1 + lanes[c.0 as usize].length;
        while let Some((l, gap)) = curb.last().copied().filter(|&c| end(c) < on).and_then(|(l, _)| piece(lanes[l as usize].next.first(), true, &curb)) {
            let at = end(curb[curb.len() - 1]) + gap;
            curb.push((l, at));
        }
        curb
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

    /// [r45-apart] Those about to stop at the curb at the end of their way, and [r47-small]
    /// those about to park, each with the middle of its parking place.
    pub(crate) fn aim_for_curbs(&mut self, stop: Vec<CarId>, park: Vec<(CarId, Vec2)>) {
        let mut line = self.kerb_line();
        for id in stop {
            self.aim_for_curb(id, &mut line);
        }
        for (id, slot) in park {
            self.aim_for_slot(id, slot, &mut line);
        }
    }

    /// [r45-apart] One about to stop at the curb at the end of its way drives on to
    /// (or stops short at) a place that is free there, as long as it can still
    /// stop at it: the one nearest to where it was going. [r47-small] Best one it can roll
    /// into nose first, and nobody's tail stands in the junction behind. (`line`: who stands at
    /// the curbs, `kerb_line`.)
    fn aim_for_curb(&mut self, id: CarId, line: &mut KerbLine) {
        let Some((lane, at, stops)) = self.about_to_stop(id) else { return };
        let (c, lanes) = (&self.cars[id], &self.net.lanes);
        let curb = self.curb_along(lane, (-at).max(0.0) + c.length() + ROLLS_IN, c.s_end + PLACE_REACH);
        let was = curb.iter().position(|c| c.0 == lane).expect("the curb goes along it");
        // How many pieces before that one its way leads along this curb as well.
        let last = c.route.len() - 1;
        let back = (0..=was).take_while(|k| last >= c.idx + 2 * k && c.route[last - 2 * k] == curb[was - k].0).last().unwrap_or(0);
        // (The first place behind a corner: with its tail out of the junction.)
        let corner = lanes[curb[0].0 as usize].prev.iter().any(|&p| lanes[p as usize].is_connector() && !lanes[p as usize].joint);
        let first = |behind: f32| if corner { curb[0].1 + c.length() + behind } else { f32::MIN };
        let from = stops.max(curb[was - back].1);
        let near = self.free_place(&curb, line, c.s_end.max(first(GAP)), id, from.max(first(GAP)), GAP);
        // To roll in it needs some way: to change lanes first, if it must, and to steer over.
        let changes = c.route[c.idx..].windows(2).any(|w| lanes[w[0] as usize].is_beside(w[1]));
        let steers = if c.glide_from != 0.0 { c.glide_len - c.glide_done } else if changes { FOR_ROOM } else { 0.0 };
        let half_in = c.drive.rolled > 0.3 && c.has_its_place().is_some();
        let (behind, on) = if half_in { (GAP, 0.0) } else { (ROLLS_IN, steers + AT_CURB / STEERS_ASIDE + c.length() * 0.5) };
        let from = from.max(first(behind)).max(at + on);
        let roomy = self.free_place(&curb, line, c.s_end.max(from), id, from, behind).filter(|s| near.is_none_or(|n| (s - n).abs() <= FOR_ROOM + steers));
        let Some(s) = roomy.or(near) else { return };
        // Its way ends on that piece of the curb now.
        let now = curb.iter().rposition(|c| c.1 <= s + 0.01).unwrap_or(0).max(was - back);
        let (lane, s) = (curb[now].0, (s - curb[now].1).clamp(0.0, lanes[curb[now].0 as usize].length));
        let c = &mut self.cars[id];
        c.route.truncate(last + 1 - 2 * was.saturating_sub(now));
        c.route.extend((was..now).flat_map(|k| [lanes[curb[k].0 as usize].next[0], curb[k + 1].0]));
        c.s_end = s;
        c.drive.place = roomy.map(|_| (lane, s));
        self.keep_in_line(id, line);
    }

    /// The place `id` looks for or has now is its own in `line` too.
    fn keep_in_line(&self, id: CarId, line: &mut KerbLine) {
        line.values_mut().for_each(|at| at.retain(|a| a.id != id));
        if let Some((lane, at)) = self.at_kerb(id, &self.cars[id]) {
            line.entry(lane).or_default().push(at);
        }
    }

    /// [r47-small] One about to park rolls right into its place, with its middle at `slot`, if
    /// the curb behind that is free.
    fn aim_for_slot(&mut self, id: CarId, slot: Vec2, line: &mut KerbLine) {
        let Some((lane, _, stops)) = self.about_to_stop(id) else { return };
        let l = &self.net.lanes[lane as usize];
        let front = l.project(slot).0 + self.cars[id].length() * 0.5;
        let curb = self.curb_along(lane, PLACE_REACH, l.length);
        if (stops..l.length).contains(&front) && self.free_place(&curb, line, front, id, stops, ROLLS_IN) == Some(front) {
            let c = &mut self.cars[id];
            c.s_end = front;
            c.drive.place = Some((lane, front));
            self.keep_in_line(id, line);
        }
    }

    /// Is `id` about to stop at the curb at the end of its way? Then the lane there, where it
    /// is along it, and from where on it can still stop. [r47-small] They look for a place before
    /// they turn into that street too: a stop right behind the corner is there in a second.
    fn about_to_stop(&self, id: CarId) -> Option<(LaneId, f32, f32)> {
        let c = &self.cars[id];
        let last = c.route.len() - 1;
        let l = &self.net.lanes[c.route[last] as usize];
        if c.entering || l.right.is_some() || l.is_connector() || last - c.idx > PIECES_AHEAD {
            return None;
        }
        // Where it is, as if that lane began behind it already.
        let on = |k: usize| &self.net.lanes[c.route[k] as usize];
        let before: f32 = (c.idx..last).filter(|&k| !on(k).is_beside(c.route[k + 1])).map(|k| on(k).length).sum();
        let at = c.s - before;
        let near = (0.0..PLACE_REACH + if last > c.idx { c.v * ASKED_EVERY } else { 0.0 }).contains(&(c.s_end - at));
        near.then(|| (c.route[last], at, at + c.v * c.v / (2.0 * IDM_BRAKE) + 1.0))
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
    /// waiting to pull out, stopped on purpose, or just pulling away. [r47-small] The place
    /// it rolls into is its own already.
    fn at_kerb(&self, id: CarId, c: &Car) -> Option<(LaneId, AtKerb)> {
        if let Some(lane) = c.has_its_place() {
            return Some((lane, AtKerb { tail: c.s_end - c.length(), front: c.s_end, id, leaving: false, away: false }));
        }
        let &lane = c.route.get(c.idx)?;
        let away = c.lateral > AT_CURB * 0.5 && self.net.lanes[lane as usize].right.is_none();
        if c.bay || c.in_stunt() || c.out_of_sight() || !(c.entering || away) {
            return None;
        }
        let leaving = if c.entering { c.hold <= 0.0 } else { !c.crashed() };
        Some((lane, AtKerb { tail: c.s - c.length(), front: c.s, id, leaving, away: leaving && !c.entering }))
    }

    pub(crate) fn kerb_line(&self) -> KerbLine {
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
            let Some((lane, at)) = self.at_kerb(id, c) else { continue };
            let zone = if c.has_its_place().is_none() {
                c.zone()
            } else if c.errand == crate::vehicle::Errand::ToKerb {
                // (A driver on the way into a parking place asks for it once more there.)
                continue;
            } else {
                let (p, d) = self.net.lanes[lane as usize].point_at((at.tail + at.front) * 0.5);
                SceneZone::new(p + d.perp() * AT_CURB, d.y.atan2(d.x), c.length() * 0.5, super::hazard::body_width(c) * 0.5)
            };
            if let LaneKind::Road { segment, .. } = self.net.lanes[lane as usize].kind {
                by.entry(segment).or_default().push(zone);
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
            let c = &mut self.cars[id];
            c.inside = false;
            c.settle_at_curb();
            let at = AtKerb { tail: c.s - c.length(), front: c.s, id, leaving: true, away: false };
            line.entry(lane).or_default().push(at);
        }
        let c = &mut self.cars[id];
        if !c.inside {
            // [r47-small] It is there when it comes into sight: it does not slide
            // over from the middle of the lane, where it was kept behind its gate.
            c.is_put_there(&self.net.lanes[lane as usize]);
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
                let c = &mut self.cars[id];
                c.s = at;
                c.is_put_there(&self.net.lanes[lane as usize]);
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
        let c = &mut self.cars[id];
        c.route = route;
        c.idx = 0;
        c.s = s_opp;
        if c.route.len() == 1 && c.s_end < s_opp {
            c.s_end = s_opp;
        }
        c.inside = false;
        c.settle_at_curb();
        c.is_put_there(&self.net.lanes[opp as usize]);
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
        let l = self.net.lanes[lane as usize].length;
        let curb = self.curb_along(lane, self.cars[id].length() + GAP, l + self.cars[id].length() + GAP);
        self.free_place(&curb, &self.kerb_line(), s, id, 0.0, GAP).filter(|&f| f == s || (0.0..=l).contains(&f))
    }

    /// As `kerb_room`, anywhere along `curb`, no further back than `from`, and with `behind`
    /// meters of it free behind.
    fn free_place(&self, curb: &Curb, line: &KerbLine, s: f32, id: CarId, from: f32, behind: f32) -> Option<f32> {
        // (What a spot right behind one's tail may be off by rounding.)
        const SLACK: f32 = 0.01;
        let len = self.cars[id].length();
        let piece = |&(l, at): &(LaneId, f32)| (at, at + self.net.lanes[l as usize].length);
        let ends = (curb[0].1, curb.last().map_or(0.0, |c| piece(c).1));
        let mut taken: Vec<(f32, f32)> = Vec::new();
        for &(l, at) in curb {
            // (Not one that is already pulling away; a wreck left there, yes.)
            taken.extend(line.get(&l).into_iter().flatten().filter(|a| a.id != id && !a.away).map(|a| (at + a.tail, at + a.front)));
            // [r45-apart] Nor in a parked car.
            taken.extend(self.parked.lanes.get(&l).into_iter().flatten().map(|&(t, f)| (at + t, at + f)));
        }
        // Nor in an engine at a fire.
        let &(lane, at) = curb.iter().rfind(|c| c.1 <= s).unwrap_or(&curb[0]);
        let (p, d) = self.net.lanes[lane as usize].point_at(s - at);
        taken.extend(self.scenes.iter().map(|z| (z.pos - p, z.half_len)).filter(|(q, _)| (0.0..4.0).contains(&q.dot(d.perp())) && q.dot(d).abs() < KERB_SLIDE_REACH).map(|(q, half)| (s + q.dot(d) - half, s + q.dot(d) + half)));
        // (Its front on a piece of the curb, not in the bend between two of them.)
        let on_one = |f: f32| curb.iter().map(piece).any(|(a, b)| (a - SLACK..=b + 0.5).contains(&f));
        let clear = |f: f32| on_one(f) && taken.iter().all(|&(t0, t1)| f - len >= t1 + behind - SLACK || f + GAP - SLACK <= t0);
        if clear(s) {
            return Some(s);
        }
        // Behind: just short of the tail of each one standing behind us.
        let mut back: Vec<f32> = taken.iter().map(|t| t.0 - GAP).chain(curb.iter().map(|c| piece(c).1)).filter(|&f| f <= s && f >= from.max(ends.0 + len)).collect();
        back.sort_by(|a, b| b.total_cmp(a));
        if let Some(f) = back.into_iter().find(|&f| clear(f)) {
            return Some(f);
        }
        let mut ahead: Vec<f32> = taken.iter().map(|t| t.1 + behind + len).chain(curb.iter().map(|c| c.1)).filter(|&f| f >= s && f <= ends.1).collect();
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
