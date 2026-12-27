//! Lane-graph pathfinding (A*) and the cars' routes: planning, replanning
//! and rerouting a stalled car.

use super::*;
use std::sync::atomic::Ordering as Mem;
#[cfg(any(test, feature = "probes"))]
use std::sync::atomic::AtomicU64;

/// [r28-hygiene] A probe counter bumped: only with the `probes` feature (and
/// in tests); the game and the other builds skip the atomics.
macro_rules! probe_add {
    ($c:ident, $n:expr) => {
        #[cfg(any(test, feature = "probes"))]
        $c.fetch_add($n as u64, Mem::Relaxed);
    };
}

/// [r23-roads] Route searches run, and those that gave up at the expansion
/// cap, since the process started: for probes (`route_search_stats`).
/// Counting only; nothing in the sim reads them.
#[cfg(any(test, feature = "probes"))]
static SEARCHES: AtomicU64 = AtomicU64::new(0);
#[cfg(any(test, feature = "probes"))]
static CAP_HITS: AtomicU64 = AtomicU64::new(0);
#[cfg(any(test, feature = "probes"))]
static EXPANDED: AtomicU64 = AtomicU64::new(0);

/// [r23-roads] (searches, searches that hit the cap, lanes expanded) so far.
#[cfg(any(test, feature = "probes"))]
pub fn route_search_stats() -> (u64, u64, u64) {
    (SEARCHES.load(Mem::Relaxed), CAP_HITS.load(Mem::Relaxed), EXPANDED.load(Mem::Relaxed))
}

/// [r24-routing] Searches by the landmark bound (ALT, `landmarks.rs`);
/// off, by the crow line alone exactly as before. On unless
/// `ND_LANE_LANDMARKS=0`; probes switch it with [`set_lane_landmarks`].
/// Both find a cheapest route, so the sim plays the same either way but
/// where two routes cost the same to the last bit.
static ALT_ON: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();

fn alt_flag() -> &'static std::sync::atomic::AtomicBool {
    ALT_ON.get_or_init(|| std::sync::atomic::AtomicBool::new(std::env::var("ND_LANE_LANDMARKS").map_or(true, |v| v != "0")))
}

/// [r24-routing] Are lane route searches using landmarks?
pub fn lane_landmarks() -> bool {
    alt_flag().load(Mem::Relaxed)
}

/// [r24-routing] Switch the lane landmarks on or off (for probes that
/// compare the two searches; the sim never calls it).
pub fn set_lane_landmarks(on: bool) {
    alt_flag().store(on, Mem::Relaxed);
}

/// [r24-routing] Probes: record every search's lanes expanded and time.
#[cfg(any(test, feature = "probes"))]
static RECORD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(any(test, feature = "probes"))]
static SAMPLES: std::sync::Mutex<Vec<(u32, f32)>> = std::sync::Mutex::new(Vec::new());
/// [r24-routing] Landmark builds and their total microseconds.
#[cfg(any(test, feature = "probes"))]
static LM_BUILDS: AtomicU64 = AtomicU64::new(0);
#[cfg(any(test, feature = "probes"))]
static LM_BUILD_US: AtomicU64 = AtomicU64::new(0);

/// [r24-routing] Start (or stop) recording each search's lanes expanded
/// and microseconds; [`take_route_samples`] hands them over.
#[cfg(any(test, feature = "probes"))]
pub fn record_route_searches(on: bool) {
    RECORD.store(on, Mem::Relaxed);
}

/// [r24-routing] The recorded searches since the last call: (lanes
/// expanded, microseconds) each.
#[cfg(any(test, feature = "probes"))]
pub fn take_route_samples() -> Vec<(u32, f32)> {
    SAMPLES.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}

/// [r24-routing] Searches found to have no route by the look back from
/// the goal (`Landmarks::reaches_back`), without a search.
#[cfg(any(test, feature = "probes"))]
static NO_WAY_BACK: AtomicU64 = AtomicU64::new(0);
/// [r24-routing] Probes: the searches that hit the cap (start, goal, lanes
/// avoided, a step avoided, start in a pocket, plain or re-plan weights).
#[cfg(any(test, feature = "probes"))]
static CAPPED: std::sync::Mutex<Vec<(LaneId, LaneId, usize, bool, bool, bool)>> = std::sync::Mutex::new(Vec::new());

/// [r24-routing] Searches with no route found by the look back from the
/// goal so far.
#[cfg(any(test, feature = "probes"))]
pub fn no_way_back_stats() -> u64 {
    NO_WAY_BACK.load(Mem::Relaxed)
}

/// [r24-routing] The searches that hit the cap while recording, since the
/// last call: (start, goal, lanes avoided, a step avoided, start in a
/// pocket, re-plan weights).
#[cfg(any(test, feature = "probes"))]
pub fn take_capped_searches() -> Vec<(LaneId, LaneId, usize, bool, bool, bool)> {
    CAPPED.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}

/// [r24-routing] (landmark builds, total milliseconds) so far.
#[cfg(any(test, feature = "probes"))]
pub fn landmark_build_stats() -> (u64, f64) {
    (LM_BUILDS.load(Mem::Relaxed), LM_BUILD_US.load(Mem::Relaxed) as f64 / 1000.0)
}

impl LaneNetwork {
    /// Closest lane of a segment to a point: `(lane, s, distance)`. [r47-small] For a place that
    /// lies in no lane (a gate beside the street, a spot on its middle line) the closest one at
    /// the curb: that is where one stops for it and sets off from it. (The way to a house across
    /// a one-way street or on a footpath ended in the second lane. One in ten trucks in
    /// Washington city stood there, was at the curb the next moment, or gone.)
    pub fn nearest_lane_on(&self, segment: SegmentId, p: Vec2) -> Option<(LaneId, f32, f32)> {
        // [r30-junctions] A piece taken into a junction: the lanes of the
        // street arriving in its place (`lanes_on`).
        let lanes = self.lanes_on(&segment)?;
        let closest = |at_curb: bool| {
            let mut best: Option<(LaneId, f32, f32)> = None;
            for &lid in lanes.iter().filter(|&&l| !at_curb || self.lanes[l as usize].right.is_none()) {
                let (s, d) = self.lanes[lid as usize].project(p);
                if best.map_or(true, |b| d < b.2) {
                    best = Some((lid, s, d));
                }
            }
            best
        };
        let (lane, _, off) = closest(false)?;
        let l = &self.lanes[lane as usize];
        closest(l.right.is_some() && !l.highway && !l.ramp && off > LANE_WIDTH * 0.5 - 0.05)
    }

    /// The polyline a route drives, for drawing.
    pub fn polyline(&self, lanes: &[LaneId], s0: f32, s1: f32) -> Vec<Vec2> {
        let mut out: Vec<Vec2> = Vec::new();
        // Where the drive enters each lane: a lane change is drawn a few
        // metres after the car joined the lane it leaves.
        let mut a = s0;
        for (k, &l) in lanes.iter().enumerate() {
            let lane = &self.lanes[l as usize];
            let changes = lanes.get(k + 1).is_some_and(|&n| lane.is_beside(n));
            let b = if k + 1 == lanes.len() {
                s1
            } else if changes {
                (a + 10.0).min(lane.length)
            } else {
                lane.length
            };
            for p in lane.points_between(a, b) {
                if out.last().is_none_or(|q| q.distance(p) > 0.05) {
                    out.push(p);
                }
            }
            a = if changes { b } else { 0.0 };
        }
        out
    }

    /// [r25-buses] The shortest drive in metres from `s0` along `start` to
    /// `s1` along `goal` by the rules of the road: permitted turns only, no
    /// U-turn, no dead end's turning circle, lane changes only where there
    /// is room before the junction's solid line (`CHANGE_ROOM_MIN`). With
    /// the lanes it drives (lane changes included). What a bus line's leg
    /// is measured against for a detour (`Transit::refresh_legs`). `start`
    /// is entered again only as the goal (a leg round the block).
    pub fn legal_metres(&self, start: LaneId, s0: f32, goal: LaneId, s1: f32) -> Option<(f32, Vec<LaneId>)> {
        if start == goal && s1 >= s0 {
            return Some((s1 - s0, vec![start]));
        }
        let n = self.lanes.len();
        let (start_u, goal_u) = (start as usize, goal as usize);
        if start_u >= n || goal_u >= n {
            return None;
        }
        let rooms = self.room.get(self);
        // [r34-offroad] A bus line keeps off the tracks.
        let tracks = self.track_rule(start, goal, false);
        // Metres to the end of each lane reached, and the lane before.
        let mut dist = vec![f32::INFINITY; n];
        let mut came = vec![LaneId::MAX; n];
        let mut heap: BinaryHeap<std::cmp::Reverse<(u64, LaneId)>> = BinaryHeap::new();
        dist[start_u] = (self.lanes[start_u].length - s0).max(0.0);
        heap.push(std::cmp::Reverse(((dist[start_u] * 100.0) as u64, start)));
        let mut best: Option<(f32, LaneId)> = None;
        while let Some(std::cmp::Reverse((_, l))) = heap.pop() {
            let d = dist[l as usize];
            if best.is_some_and(|(b, _)| d >= b) {
                break;
            }
            let lane = &self.lanes[l as usize];
            let ahead = lane.next.iter().filter(|&&c| {
                let c = &self.lanes[c as usize];
                c.permitted && !c.uturn && !c.turnaround && (!tracks.any || tracks.step(c).is_some())
            });
            let steps = ahead.map(|&c| (c, self.lanes[c as usize].length, false));
            let (ring, room) = rooms.lanes.get(l as usize).copied().unwrap_or_else(|| self.lane_room(l));
            let may_change = ring || room >= CHANGE_ROOM_MIN;
            let beside = [lane.left, lane.right].into_iter().flatten().filter(|_| may_change).map(|b| (b, (self.lanes[b as usize].length - lane.length).max(0.0), true));
            for (c, add, _) in steps.chain(beside) {
                let nd = d + add;
                if c == goal {
                    let at = nd - (self.lanes[goal_u].length - s1);
                    // Onto the goal beside the start: not behind where it is.
                    let behind = l == start && self.lanes[start_u].is_beside(goal) && s1 < s0 + 1.0;
                    if !behind && at >= 0.0 && best.is_none_or(|(b, _)| at < b) {
                        best = Some((at, l));
                    }
                }
                if c == start || self.trap.get(c as usize).copied().unwrap_or(false) && !self.trap.get(start_u).copied().unwrap_or(false) {
                    continue;
                }
                if nd < dist[c as usize] - 0.01 {
                    dist[c as usize] = nd;
                    came[c as usize] = l;
                    heap.push(std::cmp::Reverse(((nd * 100.0) as u64, c)));
                }
            }
        }
        let (metres, last) = best?;
        let mut route = vec![goal, last];
        let mut cur = last;
        while cur != start {
            cur = came[cur as usize];
            if cur == LaneId::MAX || route.len() > n {
                return None;
            }
            route.push(cur);
        }
        route.reverse();
        Some((metres, route))
    }

    /// A* over lanes from a point on one segment to a point on another.
    pub fn find_route(&self, from_seg: SegmentId, from: Vec2, to_seg: SegmentId, to: Vec2) -> Option<(Vec<LaneId>, f32, f32)> {
        let (start, s_start, _) = self.nearest_lane_on(from_seg, from)?;
        let (goal, s_end, _) = self.nearest_lane_on(to_seg, to)?;
        self.route_lanes(start, s_start, goal, s_end)
    }

    /// [r15-lots] (F10) `find_route` that may go into a pocket of streets
    /// with no way out when the goal is in it: the materials lorry for a
    /// building site there (Clucky's Drive-Thru on Cinder Street, whose
    /// only ways in are one-way ramps down off the circus viaducts). Every
    /// other vehicle keeps out (`mark_traps`); the lorry is taken off the
    /// road once it has delivered.
    pub fn find_route_into_pocket(&self, from_seg: SegmentId, from: Vec2, to_seg: SegmentId, to: Vec2) -> Option<(Vec<LaneId>, f32, f32)> {
        let (start, s_start, _) = self.nearest_lane_on(from_seg, from)?;
        let (goal, s_end, _) = self.nearest_lane_on(to_seg, to)?;
        self.route_search(start, s_start, goal, s_end, &Detour { into_traps: true, ..Detour::PLAIN })
    }

    /// [r25-buses] A bus's drive (a line's leg; [r37-traffic] (audit #67)
    /// and every other drive a bus makes or is measured by: out of the
    /// depot, a line's health, a suggested line): `find_route`, and where
    /// the goal lies behind the start on its own lane (which `find_route`
    /// never routes: it does not re-enter its start lane), the drive off
    /// the end of the lane and round the block back onto it; never turning
    /// back (no U-turn, no dead end's turning circle) where there is any
    /// other way; else the way that does, and `true` with it (the line says
    /// so: `LineProblem::TurnsBack`).
    pub fn find_bus_leg(&self, from_seg: SegmentId, from: Vec2, to_seg: SegmentId, to: Vec2) -> Option<(BusWay, bool)> {
        self.or_turn_back(self.find_route_round_by(from_seg, from, to_seg, to, true), || self.find_route_round_by(from_seg, from, to_seg, to, false))
    }

    /// [r42-transit] A bus's drive around the end of its line: from the last
    /// stop out to the first one back, or from the last one back to the first.
    /// As `find_bus_leg`, unless turning around saves it `BUS_TURN_SAVES`: at
    /// lights or in a dead end's circle, or in the street at either stop (the
    /// way then begins or ends on the curb lane across from it: `across`). A
    /// line ending past the last side street drove 5 to 8 km to the edge of
    /// the map and back to face the other way. Harvey's rule that buses make
    /// no U-turns (2026-12-01) stands everywhere else on the line.
    pub fn find_end_leg(&self, from_seg: SegmentId, from: Vec2, to_seg: SegmentId, to: Vec2) -> Option<(BusWay, bool)> {
        let around = self.find_bus_leg(from_seg, from, to_seg, to);
        let meters = |w: &BusWay| self.route_metres(&w.0, w.1, w.2, 0.0);
        if around.as_ref().is_some_and(|(w, _)| meters(w) <= BUS_TURN_SAVES) {
            return around;
        }
        let (start, s0, _) = self.nearest_lane_on(from_seg, from)?;
        let (goal, s1, _) = self.nearest_lane_on(to_seg, to)?;
        let way = |a: LaneId, sa: f32, b: LaneId, sb: f32| self.route_search(a, sa, b, sb, &Detour { no_turnback: true, ..Detour::BUS });
        let at_start = self.across(start, s0).and_then(|(o, s)| way(o, s, goal, s1));
        let at_end = self.across(goal, s1).and_then(|(o, s)| way(start, s0, o, s));
        // Lights or a circle rather than the street, where they are as near.
        let best = [(self.find_route_round_by(from_seg, from, to_seg, to, false), 0.0), (at_start, 200.0), (at_end, 200.0)]
            .into_iter()
            .filter_map(|(w, more)| w.map(|w| (meters(&w) + more, w)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match (around, best) {
            (Some((w, back)), Some((m, t))) => Some(if m + BUS_TURN_SAVES < meters(&w) { (t, true) } else { (w, back) }),
            (None, Some((_, t))) => Some((t, true)),
            (w, None) => w,
        }
    }

    /// [r42-transit] The curb lane across the street from `lane` and the
    /// place on it level with `s`: where a vehicle that turns around in the
    /// street goes on from. None on a one-way street, a highway, a slip road
    /// or a roundabout.
    pub fn across(&self, lane: LaneId, s: f32) -> Option<(LaneId, f32)> {
        let l = self.lanes.get(lane as usize)?;
        let LaneKind::Road { segment, forward, .. } = l.kind else { return None };
        if l.highway || l.ramp || self.rings.circulating.contains(&lane) {
            return None;
        }
        let opp = self.lanes_on(&segment)?.iter().copied().find(|&o| {
            let o = &self.lanes[o as usize];
            matches!(o.kind, LaneKind::Road { forward: f, .. } if f != forward) && o.right.is_none()
        })?;
        let along = (s / l.length.max(0.1)).clamp(0.0, 1.0);
        Some((opp, self.lanes[opp as usize].length * (1.0 - along)))
    }

    /// A bus's way `around`, never turning back, else the way `back` that does
    /// (and `true` with it).
    fn or_turn_back(&self, around: Option<BusWay>, back: impl FnOnce() -> Option<BusWay>) -> Option<(BusWay, bool)> {
        around.map(|w| (w, false)).or_else(|| back().map(|w| (w, true)))
    }

    fn find_route_round_by(&self, from_seg: SegmentId, from: Vec2, to_seg: SegmentId, to: Vec2, no_turnback: bool) -> Option<(Vec<LaneId>, f32, f32)> {
        let (start, s_start, _) = self.nearest_lane_on(from_seg, from)?;
        let (goal, s_end, _) = self.nearest_lane_on(to_seg, to)?;
        let lanes = |a: LaneId, sa: f32| self.route_search(a, sa, goal, s_end, &Detour { no_turnback, ..Detour::BUS });
        if let Some(r) = lanes(start, s_start) {
            return Some(r);
        }
        if start != goal {
            return None;
        }
        self.back_onto(start, no_turnback, |n| lanes(n, 0.0)).map(|route| (route, s_start, s_end))
    }

    /// Off the end of `start` and around the block back onto it: the shortest of the ways that
    /// `way` finds from the lanes ahead.
    fn back_onto(&self, start: LaneId, no_turnback: bool, way: impl Fn(LaneId) -> Option<(Vec<LaneId>, f32, f32)>) -> Option<Vec<LaneId>> {
        let mut best: Option<(f32, Vec<LaneId>)> = None;
        for &n in &self.lanes.get(start as usize)?.next {
            let nl = &self.lanes[n as usize];
            if !nl.permitted || (no_turnback && (nl.uturn || nl.turnaround)) {
                continue;
            }
            let Some((rest, _, _)) = way(n) else { continue };
            let len: f32 = rest.iter().map(|&l| self.lanes[l as usize].length).sum();
            if best.as_ref().is_none_or(|(b, _)| len < *b) {
                best = Some((len, rest));
            }
        }
        best.map(|(_, rest)| std::iter::once(start).chain(rest).collect())
    }

    /// A* over lanes from `s_start` along `start` to `s_end` along `goal`;
    /// the route begins with `start`. A goal behind the start on the same
    /// lane has no route: lanes are one way and the start is never re-entered.
    pub fn route_lanes(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32) -> Option<(Vec<LaneId>, f32, f32)> {
        self.route_avoiding(start, s_start, goal, s_end, None, None)
    }

    /// `route_lanes` that never enters `avoid_lane` and never takes the
    /// step `avoid_step` (from, to): a car looking for another way round a
    /// full exit or a lane change it cannot make.
    ///
    /// Lane changes are steps between parallel lanes, costed at
    /// `LANE_CHANGE_COST`; every vehicle already on a lane adds
    /// `QUEUE_COST`, so routes spread over lanes and around queues.
    pub fn route_avoiding(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, avoid_lane: Option<LaneId>, avoid_step: Option<(LaneId, LaneId)>) -> Option<(Vec<LaneId>, f32, f32)> {
        let lanes: Vec<LaneId> = avoid_lane.into_iter().collect();
        self.route_search(start, s_start, goal, s_end, &Detour { lanes: &lanes, step: avoid_step, ..Detour::PLAIN })
    }

    /// [r2-traffic] A re-plan from where a stalled car stands: never into
    /// `avoid` (the full exit, and the ways round it the car already tried),
    /// never the step `avoid_step`; queues weigh `REPLAN_QUEUE_COST` a
    /// vehicle and turning back costs `TURNBACK_COST` (a dead end's
    /// turning circle or a junction U-turn), so the car is not sent out and
    /// back down the nearest stub into the same jam (K52).
    pub fn route_replan(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, avoid: &[LaneId], avoid_step: Option<(LaneId, LaneId)>) -> Option<(Vec<LaneId>, f32, f32)> {
        self.route_search(start, s_start, goal, s_end, &Detour { lanes: avoid, step: avoid_step, queue_cost: REPLAN_QUEUE_COST, turnback_cost: TURNBACK_COST, ..Detour::PLAIN })
    }

    /// [r25-buses] `route_replan` for a bus: never a U-turn or a turning
    /// circle while another way exists (Harvey 2026-12-01: "busses should
    /// never do u-turns in their route"); with none, the plain re-plan.
    pub fn route_replan_bus(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, avoid: &[LaneId], avoid_step: Option<(LaneId, LaneId)>) -> Option<(Vec<LaneId>, f32, f32)> {
        let way = |no_turnback: bool| self.route_search(start, s_start, goal, s_end, &Detour { lanes: avoid, step: avoid_step, queue_cost: REPLAN_QUEUE_COST, turnback_cost: TURNBACK_COST, no_turnback, ..Detour::BUS });
        self.or_turn_back(way(true), || way(false)).map(|(w, _)| w)
    }

    /// [r25-buses] `route_lanes` for a bus: no U-turn, no dead end's turning
    /// circle, while there is another way.
    pub fn route_lanes_bus(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32) -> Option<(Vec<LaneId>, f32, f32)> {
        let way = |no_turnback: bool| self.route_search(start, s_start, goal, s_end, &Detour { no_turnback, ..Detour::BUS });
        self.or_turn_back(way(true), || way(false)).map(|(w, _)| w)
    }

    /// The A* behind `route_avoiding`.
    pub(super) fn route_search(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, d: &Detour) -> Option<(Vec<LaneId>, f32, f32)> {
        if start == goal && s_end >= s_start {
            return Some((vec![start], s_start, s_end));
        }
        self.route_search_by(start, s_start, goal, s_end, d, lane_landmarks()).0.map(|(r, _)| (r, s_start, s_end))
    }

    /// [r24-routing] [`Self::route_search`] with the landmark bound or
    /// without: the route and its cost, and whether it gave up at the cap.
    pub(super) fn route_search_by(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, d: &Detour, alt: bool) -> (Option<(Vec<LaneId>, f32)>, bool) {
        if start == goal && s_end >= s_start {
            return (Some((vec![start], 0.0)), false);
        }
        let Some(goal_lane) = self.lanes.get(goal as usize) else { return (None, false) };
        let to = goal_lane.point_at(s_end).0;
        #[cfg(any(test, feature = "probes"))]
        let t0 = RECORD.load(Mem::Relaxed).then(std::time::Instant::now);
        let (found, _expansions, capped) = SEARCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            scratch.begin(self.lanes.len());
            let mut open = std::mem::take(&mut scratch.open);
            open.clear();
            let found = self.route_search_in(&mut scratch, &mut open, start, s_start, goal, s_end, to, d, alt);
            scratch.open = open;
            found
        });
        #[cfg(test)]
        LAST_EXPANDED.with(|c| c.set(_expansions as u32));
        #[cfg(any(test, feature = "probes"))]
        if let Some(t0) = t0 {
            let us = t0.elapsed().as_secs_f32() * 1e6;
            if let Ok(mut v) = SAMPLES.lock() {
                v.push((_expansions as u32, us));
            }
        }
        if alt && crate::walk::verify_routes() {
            self.check_alt(start, s_start, goal, s_end, d, &found, capped);
        }
        (found, capped)
    }

    /// [r24-routing] `ND_VERIFY_ROUTES`: a landmark search's route against
    /// the plain search's. Both find a cheapest route (where several cost
    /// the same the two may pick different ones), and the landmark search
    /// finds one wherever the plain one does.
    #[allow(clippy::too_many_arguments)]
    fn check_alt(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, d: &Detour, found: &Option<(Vec<LaneId>, f32)>, capped: bool) {
        let (want, plain_capped) = self.route_search_by(start, s_start, goal, s_end, d, false);
        match (found, &want) {
            (Some((_, a)), Some((_, b))) => assert!((a - b).abs() <= 1e-4 * b.max(1.0), "lane route search by landmarks costs {a} against {b} for the plain search ({start} -> {goal})"),
            (None, Some((_, b))) => panic!("the landmark search found no route {start} -> {goal} (capped {capped}); the plain one did, cost {b}"),
            (Some(_), None) => assert!(plain_capped, "the landmark search found a route {start} -> {goal} the plain one says is not there"),
            (None, None) => {}
        }
    }

    /// [`Self::route_search`] on reused scratch (the costs and parents of
    /// the lanes reached, by lane index).
    #[allow(clippy::too_many_arguments)]
    /// The route and its cost, the lanes expanded, and whether it gave up
    /// at the cap.
    #[allow(clippy::too_many_arguments)]
    fn route_search_in(&self, sc: &mut SearchScratch, open: &mut BinaryHeap<Open>, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, to: Vec2, d: &Detour, alt: bool) -> (Option<(Vec<LaneId>, f32)>, usize, bool) {
        let tolls = d.tolls;
        // [r34-offroad] Who may drive the tracks on this search.
        let tracks = self.track_rule(start, goal, d.offroad);
        // [r15-lots] (F10) Or the goal is in a pocket and the caller may go in.
        let start_trapped = self.trap.get(start as usize).copied().unwrap_or(false) || (d.into_traps && self.trap.get(goal as usize).copied().unwrap_or(false));
        probe_add!(SEARCHES, 1);
        let rooms = self.room.get(self);
        // [r24-routing] Goals no search can reach, known without one (the
        // plain search combed every lane it could reach, up to the cap,
        // before it gave up): behind the start on its own lane (the start
        // is never entered again), or in a pocket the car may not go into.
        if alt && ((start == goal && s_end < s_start) || (!start_trapped && self.trap.get(goal as usize).copied().unwrap_or(false))) {
            return (None, 0, false);
        }
        // [r23-roads] (GAP-1) Costs are time, in metres of street at the
        // street limit (so the queue, lane-change and U-turn weights keep
        // their sense): the crow line at the network's top limit never
        // overestimates, so A* still finds the quickest route.
        let h = ROAD_SPEED / rooms.top.max(ROAD_SPEED);
        // [r24-routing] And the landmark bound, where it is higher; a lane
        // it shows cannot reach the goal is never queued.
        // Their steps are those of a search from outside a pocket.
        let lm_arc = if alt && !start_trapped { Some(rooms.landmarks(self)) } else { None };
        let lm = lm_arc.as_deref().and_then(|l| l.as_ref());
        let goal_row = lm.map(|l| l.goal(goal));
        let bound = |n: LaneId| -> f32 {
            let end = rooms.ends.get(n as usize).copied().unwrap_or_else(|| self.lanes[n as usize].end());
            let crow = h * end.distance(to);
            match (lm, &goal_row) {
                (Some(l), Some(g)) => crow.max(l.bound(n, g)),
                _ => crow,
            }
        };
        // [r24-routing] A goal behind the lanes a re-plan avoids (or one
        // the landmarks cannot tell from the start): looked for backwards
        // from it first, a little way for a plain search, further for a
        // re-plan round something.
        // The steps never taken: the one avoided, and the change from the
        // start onto the goal beside it when the goal is behind.
        let start_lane = &self.lanes[start as usize];
        let no_steps = [d.step, (start_lane.is_beside(goal) && s_end < s_start + 1.0).then_some((start, goal))];
        // [r24-routing] With the landmarks, a goal out of reach is found by
        // the look back, so a search that goes on is one with a route: it
        // may comb up to every lane twice (a car round a jam weighs its
        // queues, which the landmarks do not see).
        let cap = if lm.is_some() { ROUTE_EXPANSION_CAP.max(2 * self.lanes.len()) } else { ROUTE_EXPANSION_CAP };
        if let Some(l) = lm {
            let budget = if d.lanes.is_empty() && d.step.is_none() { REACH_BACK_PLAIN } else { REACH_BACK_DETOUR };
            if l.reaches_back(start, goal, d.lanes, no_steps, budget) == Some(false) {
                probe_add!(NO_WAY_BACK, 1);
                return (None, 0, false);
            }
        }
        let start_cost = self.drive_cost(&self.lanes[start as usize], self.lanes[start as usize].length - s_start);
        let start_h = bound(start);
        if start_h == f32::INFINITY {
            return (None, 0, false);
        }
        sc.set(start, start_cost, None);
        open.push(Open { f: start_cost + start_h, g: start_cost, lane: start, expanded: 0, tie: 0.0 });
        let verify = crate::walk::verify_routes();
        let mut expansions = 0usize;
        while let Some(Open { lane, expanded, g: popped_g, .. }) = open.pop() {
            // A lane reached again more cheaply leaves its older entry in
            // the heap: skip it rather than expand it (and count it toward
            // the cap) a second time.
            if popped_g > sc.g(lane).expect("a lane on the heap has a cost") {
                continue;
            }
            if lane == goal && expanded > 0 {
                probe_add!(EXPANDED, expansions);
                let mut route = vec![goal];
                let mut cur = goal;
                while let Some(prev) = sc.came(cur) {
                    route.push(prev);
                    if prev == start {
                        break;
                    }
                    cur = prev;
                }
                route.reverse();
                return (Some((route, popped_g)), expansions, false);
            }
            expansions += 1;
            // [r24-routing] A long search: is the goal there at all? (Every
            // lane that leads to it, looked at backwards.)
            if expansions == REACH_BACK_AT {
                if let Some(l) = lm {
                    if l.reaches_back(start, goal, d.lanes, no_steps, usize::MAX) == Some(false) {
                        probe_add!(NO_WAY_BACK, 1);
                        probe_add!(EXPANDED, expansions);
                        return (None, expansions, false);
                    }
                }
            }
            if expansions > cap {
                probe_add!(CAP_HITS, 1);
                #[cfg(any(test, feature = "probes"))]
                if RECORD.load(Mem::Relaxed) {
                    if let Ok(mut v) = CAPPED.lock() {
                        v.push((start, goal, d.lanes.len(), d.step.is_some(), start_trapped, d.queue_cost != QUEUE_COST));
                    }
                }
                probe_add!(EXPANDED, expansions);
                return (None, expansions, true);
            }
            let gl = sc.g(lane).expect("a lane on the heap has a cost");
            let here = &self.lanes[lane as usize];
            // The step onto lane `n` ahead, `fixed` its cost whatever the
            // traffic; None: not to be taken.
            // [tolls] A toll counts as the detour a driver would take to avoid it.
            let ahead = |n: LaneId, fixed: f32| {
                let l = &self.lanes[n as usize];
                if !l.permitted || (d.no_turnback && (l.uturn || l.turnaround)) {
                    return None;
                }
                let back = if d.turnback_cost > 0.0 && (l.uturn || l.turnaround) { d.turnback_cost } else { 0.0 };
                // [r2-traffic] A U-turn is slow and waits on the oncoming
                // traffic: worth it only when it saves a real detour.
                let back = back + if l.uturn { UTURN_COST } else { 0.0 };
                // [r2-traffic] And a U-turn into a queue is worse than none:
                // every vehicle on the lane it turns back into counts more.
                let back = back + if l.uturn { l.next.first().map_or(0.0, |&e| self.lanes[e as usize].cars.len() as f32 * UTURN_QUEUE_COST) } else { 0.0 };
                Some(fixed + rooms.ring_busy(self, n) + self.rings.penalty(n) + back + if tolls { self.toll_penalty(n) } else { 0.0 })
            };
            // Room on this piece before the solid line of the junction
            // ahead (`change_cost`).
            let (ring, room) = rooms.lanes.get(lane as usize).copied().unwrap_or_else(|| self.lane_room(lane));
            if verify {
                assert_eq!((ring, room.to_bits()), { let (r, m) = self.lane_room(lane); (r, m.to_bits()) }, "lane room cache is stale for lane {lane}");
            }
            let (late, short) = change_cost(ring, room);
            let onward = here.next.len();
            for k in 0..onward + 2 {
                let beside = k >= onward;
                let Some(next) = (if beside { [here.left, here.right][k - onward] } else { Some(here.next[k]) }) else { continue };
                // [r23-roads] The drive and the junction's wait, worked
                // out once per network (`Rooms::step`).
                let fixed = if beside {
                    LANE_CHANGE_COST + short
                } else {
                    let fixed = match rooms.step.get(next as usize) {
                        Some(&c) if !c.is_nan() => c,
                        _ => self.step_cost(lane, next),
                    };
                    if verify {
                        assert_eq!(fixed.to_bits(), self.step_cost(lane, next).to_bits(), "step cost cache is stale for lane {next}");
                    }
                    fixed
                };
                // [r44-tick] Reached for no more than that already: nothing
                // the traffic adds (never less than 0) makes this way better.
                if sc.g(next).is_some_and(|old| old <= gl + fixed) {
                    debug_assert!(beside || ahead(next, fixed).is_none_or(|step| step >= fixed), "a step cheaper than its fixed part");
                    continue;
                }
                let step = if beside {
                    fixed + CUT_IN_COST * late * self.lanes[next as usize].cars.len() as f32
                } else {
                    let Some(step) = ahead(next, fixed) else { continue };
                    step
                };
                if next == start || d.lanes.contains(&next) || Some((lane, next)) == d.step {
                    continue;
                }
                // [r4-flags-sim] Never into a pocket with no way out.
                if !start_trapped && self.trap.get(next as usize).copied().unwrap_or(false) {
                    continue;
                }
                // [r34-offroad] Onto a gravel road or dirt track only as the
                // vehicle and its trip allow.
                let track_k = if tracks.any {
                    let Some(k) = tracks.step(&self.lanes[next as usize]) else { continue };
                    k
                } else {
                    1.0
                };
                // Changing onto the goal lane from the start puts the car
                // level with where it is: the goal must not be behind that.
                if lane == start && next == goal && here.is_beside(next) && s_end < s_start + 1.0 {
                    continue;
                }
                // [r42-transit] Bus lanes are for the buses.
                let keep_out = if self.has_bus_lanes && !d.bus { self.bus_lane_cost(here, next, d.queue_cost) } else { 0.0 };
                let cost = gl + step * track_k + keep_out + d.queue_cost * self.lanes[next as usize].cars.len() as f32;
                if sc.g(next).map_or(true, |old| cost < old) {
                    let hn = bound(next);
                    if hn == f32::INFINITY {
                        continue;
                    }
                    sc.set(next, cost, Some(lane));
                    open.push(Open { f: cost + hn, g: cost, lane: next, expanded: expanded + 1, tie: if lm.is_some() { cost } else { 0.0 } });
                }
            }
        }
        probe_add!(EXPANDED, expansions);
        (None, expansions, false)
    }

    /// [r42-transit] What a step from lane `here` onto `next` costs a vehicle
    /// that is not a bus for the bus lanes in it: its meters again
    /// `BUS_LANE_WEIGHT` times over (or `BUS_LANE_STEP` to move over into
    /// one), as long a queue as the lane beside it has (an empty bus lane
    /// beside a jam is not a way past it: a third of the traffic in Hong
    /// Kong's bus lanes drove straight on down them), and `BUS_LANE_STRAIGHT`
    /// for going straight on from one.
    fn bus_lane_cost(&self, here: &Lane, next: LaneId, queue_cost: f32) -> f32 {
        let n = &self.lanes[next as usize];
        if n.bus {
            let beside = n.left.map_or(0, |l| self.lanes[l as usize].cars.len());
            let queue = queue_cost * beside.saturating_sub(n.cars.len()) as f32;
            return queue + if here.is_beside(next) { BUS_LANE_STEP } else { n.length * BUS_LANE_WEIGHT };
        }
        if here.bus && n.is_connector() && n.turn == 0 { BUS_LANE_STRAIGHT } else { 0.0 }
    }

    /// [r24-routing] The landmarks the route searches use on this network
    /// (built now if no search has yet): (their lanes, bytes, build
    /// milliseconds). None on a small network or with them switched off.
    pub fn landmark_summary(&self) -> Option<(Vec<LaneId>, usize, f32)> {
        if !lane_landmarks() {
            return None;
        }
        let rooms = self.room.get(self);
        let lm = rooms.landmarks(self);
        lm.as_ref().as_ref().map(|l| (l.lanes.clone(), l.bytes(), l.build_ms))
    }

    /// [r23-roads] (GAP-1) What a search pays to go from `here` onto lane
    /// `n`: its drive time and the wait at the junction it enters. A
    /// roundabout keeps its metres: its lane choice is tuned in metres
    /// (`rings.penalty`) and its slow ring is the same for every way
    /// through it.
    pub(super) fn step_cost(&self, here: LaneId, n: LaneId) -> f32 {
        let l = &self.lanes[n as usize];
        let on_ring = self.rings.circulating.contains(&n) || matches!(l.kind, LaneKind::Connector { node, .. } if self.rings.nodes.contains_key(&node));
        let drive = if on_ring { l.length } else { self.drive_cost(l, l.length) };
        drive + self.junction_cost(&self.lanes[here as usize], n)
    }

    /// [r23-roads] (GAP-1) The time to drive `len` metres of `lane` at its
    /// limit (the mean of a ramp's two), as metres of street at the street
    /// limit: a highway metre costs about half a street metre, a slow
    /// turn through a junction about double.
    pub(super) fn drive_cost(&self, lane: &Lane, len: f32) -> f32 {
        let v = (0.5 * (lane.speed_limit + lane.limit_end)).max(CONNECTOR_SPEED * 0.5);
        len * ROAD_SPEED / v
    }

    /// [r23-roads] (GAP-1) The wait a driver expects going from road lane
    /// `from` into connector `conn` (a junction of three or more streets),
    /// as metres of street: a signal's red, giving way or stopping on a
    /// side road, and a left turn across oncoming traffic. Nothing along a
    /// highway or on a bend. Round a roundabout only the give way onto the
    /// ring (`RING_ENTRY_DELAY`, the same for every entry lane: its lane
    /// choice is `rings.penalty`'s). The queues come on top
    /// (`Detour::queue_cost`).
    pub(super) fn junction_cost(&self, from: &Lane, conn_id: LaneId) -> f32 {
        let conn = &self.lanes[conn_id as usize];
        let LaneKind::Connector { node, .. } = conn.kind else { return 0.0 };
        if from.highway || from.is_connector() {
            return 0.0;
        }
        if let Some(rn) = self.rings.nodes.get(&node) {
            // [r23-roads review] Free roundabouts drew the routes that every
            // other junction's wait now pushed off: one in Harvey's big city
            // jammed with its entries stood for 20 minutes.
            return if rn.entries.contains(&conn_id) { RING_ENTRY_DELAY * ROAD_SPEED } else { 0.0 };
        }
        let Some(inter) = self.node_intersection.get(node.0 as usize).and_then(|&i| self.intersections.get(i)) else { return 0.0 };
        if inter.approaches < 3 {
            return 0.0;
        }
        let left = if conn.turn < 0 { LEFT_TURN_DELAY } else { 0.0 };
        let secs = if inter.signalized {
            SIGNAL_DELAY + left
        } else {
            match self.control_of(from) {
                Control::Major => left,
                Control::Open => OPEN_DELAY,
                Control::GiveWay => GIVE_WAY_DELAY,
                Control::Stop => STOP_DELAY,
            }
        };
        secs * ROAD_SPEED
    }

    /// [r6-perf] Is `lane` on a roundabout's ring, and the room along it
    /// before the solid line of the junction ahead (the line may begin
    /// pieces back, round bends; on a ring it is the shortest there is).
    /// What a route search reads of a lane's shape, the same for every
    /// search on this network ([`RoomCache`]). [r46-bends] The pieces of a curve count
    /// as one, as far as it matters: a change goes on over their joints
    /// (`Traffic::put_off`). (Each was too short for one by itself, and to change
    /// lanes on a street drawn as one long curve counted as a kilometer's detour.)
    pub(super) fn lane_room(&self, lane: LaneId) -> (bool, f32) {
        let ring = self.rings.circulating.contains(&lane);
        let line = if ring { SOLID_LINE_MIN } else { SOLID_LINE_MAX };
        let (mut last, mut room) = (lane, self.lanes[lane as usize].length);
        while !ring && room < line + SHORT_CHANGE_LEN {
            let Some(over) = self.lanes[last as usize].next.first().map(|&c| &self.lanes[c as usize]).filter(|c| c.joint) else { break };
            last = over.next[0];
            room += over.length + self.lanes[last as usize].length;
        }
        (ring, room - (line - self.junction_after(last, line)).max(0.0))
    }

    /// Does this road lane end at a junction (three or more streets, or a
    /// roundabout junction with arms), not at a bend? Where the solid line
    /// before it forbids lane changes.
    pub fn ends_at_junction(&self, lane: LaneId) -> bool {
        let Some(l) = self.lanes.get(lane as usize) else { return false };
        if l.is_connector() {
            return false;
        }
        let node = l.end_node;
        self.node_intersection.get(node.0 as usize).and_then(|&i| self.intersections.get(i)).is_some_and(|i| i.approaches >= 3)
            || self.rings.nodes.get(&node).is_some_and(|n| !n.entries.is_empty() || !n.exits.is_empty())
    }

    /// Metres from the end of `lane` to the next junction straight on
    /// (through bends, where a lane has one way on), up to `limit`.
    pub fn junction_after(&self, lane: LaneId, limit: f32) -> f32 {
        let mut d = 0.0;
        let mut l = lane;
        for _ in 0..16 {
            if self.ends_at_junction(l) {
                return d;
            }
            let here = &self.lanes[l as usize];
            let [conn] = here.next[..] else { return limit };
            let Some(&n) = self.lanes[conn as usize].next.first() else { return limit };
            d += self.lanes[conn as usize].length + self.lanes[n as usize].length;
            if d >= limit {
                return limit;
            }
            l = n;
        }
        limit
    }

    /// Metres from `s` along `route[idx]` to the next junction on the
    /// route (`ends_at_junction`), up to `limit`; lane changes on the way
    /// add nothing (the lane beside runs alongside).
    pub fn to_junction(&self, route: &[LaneId], idx: usize, s: f32, limit: f32) -> f32 {
        let mut d = 0.0;
        let mut k = idx;
        let mut from = s;
        while let Some(&l) = route.get(k) {
            let lane = &self.lanes[l as usize];
            if route.get(k + 1).is_some_and(|&n| lane.is_beside(n)) {
                k += 1;
                continue;
            }
            d += (lane.length - from).max(0.0);
            if self.ends_at_junction(l) || d >= limit {
                return d.min(limit);
            }
            from = 0.0;
            k += 1;
        }
        limit
    }

    /// [r45-apart] The way on from road lane `from`, in its own lane, onto the
    /// piece of street that `to` is a lane of: the connector over the joint, and
    /// the lanes side by side from where that comes out to `to`.
    pub(super) fn over_the_joint(&self, from: LaneId, to: LaneId) -> Option<(LaneId, Vec<LaneId>)> {
        let piece = |l: LaneId| match self.lanes[l as usize].kind {
            LaneKind::Road { segment, forward, .. } => Some((segment, forward)),
            LaneKind::Connector { .. } => None,
        };
        let there = piece(to)?;
        let ways = self.lanes[from as usize].next.iter().filter(|&&c| self.lanes[c as usize].permitted);
        ways.filter_map(|&c| {
            let first = *self.lanes[c as usize].next.first()?;
            (piece(first) == Some(there)).then(|| self.lanes_across(first, to)).flatten().map(|steps| (c, steps))
        })
        .min_by_key(|(_, steps)| steps.len())
    }

    /// The lanes side by side from `from` to `to`, both of them included.
    fn lanes_across(&self, from: LaneId, to: LaneId) -> Option<Vec<LaneId>> {
        const MOST: usize = 6;
        let walk = |step: fn(&Lane) -> Option<LaneId>| {
            let mut steps = vec![from];
            while *steps.last()? != to {
                steps.push(step(&self.lanes[*steps.last()? as usize]).filter(|_| steps.len() < MOST)?);
            }
            Some(steps)
        };
        walk(|l| l.right).or_else(|| walk(|l| l.left))
    }

    /// Metres left to drive on `route` from `s` along its first lane (to
    /// the end of its last), a lane change counted `LANE_CHANGE_COST`.
    pub fn route_length(&self, route: &[LaneId], s: f32) -> f32 {
        self.lanes_metres(route, s, LANE_CHANGE_COST)
    }

    /// [r37-traffic] (audit #66) The one measure of a drive: metres along
    /// `route` from `s0` on its first lane to `s1` on its last, each lane
    /// change beside counted `lane_change` metres (the drive goes on level
    /// along the lane beside; never that lane's whole length). Never less
    /// than 0. `LANE_CHANGE_COST` where a route is weighed as it is
    /// searched; 0 for the plain distance.
    pub fn route_metres(&self, route: &[LaneId], s0: f32, s1: f32, lane_change: f32) -> f32 {
        let Some(&last) = route.last() else { return 0.0 };
        let tail = (self.lanes[last as usize].length - s1).max(0.0);
        (self.lanes_metres(route, s0, lane_change) - tail).max(0.0)
    }

    fn lanes_metres(&self, route: &[LaneId], s: f32, lane_change: f32) -> f32 {
        let mut total = 0.0;
        for (k, &l) in route.iter().enumerate() {
            let lane = &self.lanes[l as usize];
            total += if k == 0 {
                lane.length - s
            } else if self.lanes[route[k - 1] as usize].is_beside(l) {
                lane_change
            } else {
                lane.length
            };
        }
        total
    }
}

/// A bus's way: its lanes, `s` on the first and on the last.
pub type BusWay = (Vec<LaneId>, f32, f32);

/// [r42-transit] How much shorter turning around must make a bus's drive at
/// the end of its line before it does (`find_end_leg`), meters: the drive
/// around a few blocks, no more.
pub const BUS_TURN_SAVES: f32 = 800.0;

/// [r2-traffic] What a route search steers clear of and how it weighs
/// queues and turning back.
#[derive(Clone, Copy, Debug)]
pub struct Detour<'a> {
    /// Lanes never entered.
    pub lanes: &'a [LaneId],
    /// A step (from, to) never taken.
    pub step: Option<(LaneId, LaneId)>,
    /// Cost (m) of every vehicle already on a lane entered.
    pub queue_cost: f32,
    /// Extra cost (m) of a U-turn or a dead end's turning circle.
    pub turnback_cost: f32,
    /// False: searched as if no road were tolled.
    pub tolls: bool,
    /// [r15-lots] (F10) May go into a pocket with no way out when the goal
    /// is in it (a lorry with a building site's materials: it is taken off
    /// the road when it has delivered, `send_truck_back`).
    pub into_traps: bool,
    /// [r25-buses] Never a U-turn nor a dead end's turning circle (a bus
    /// line's legs and a bus's re-plans).
    pub no_turnback: bool,
    /// [r34-offroad] An off-road capable vehicle (`vehicle::offroad_capable`):
    /// it may drive gravel roads and dirt tracks (`Lane::track`) like any
    /// street. Any other keeps off them unless it starts or ends on one,
    /// and then drives as little of them as it can (`TRACK_ACCESS_COST`).
    pub offroad: bool,
    /// [r42-transit] A bus: it drives the bus lanes (`Lane::bus`) as any
    /// lane. Any other vehicle pays for every meter of one.
    pub bus: bool,
}

/// [r42-transit] What a meter of bus lane weighs for a vehicle that is not
/// a bus, on top of the meter itself, and what moving over into one does:
/// enough to drive in the lane beside it and move over only on the piece
/// where it turns right or stops at the curb, never to go around the block.
pub const BUS_LANE_WEIGHT: f32 = 2.0;
pub const BUS_LANE_STEP: f32 = 4.0;
/// [r42-transit] And going straight on from one: it is for turning right.
pub const BUS_LANE_STRAIGHT: f32 = 120.0;

impl Detour<'static> {
    /// The plain search: nothing avoided, the usual weights.
    pub const PLAIN: Detour<'static> = Detour { lanes: &[], step: None, queue_cost: QUEUE_COST, turnback_cost: 0.0, tolls: true, into_traps: false, no_turnback: false, offroad: false, bus: false };
    /// [r42-transit] The search for a bus: the bus lanes are its own.
    pub const BUS: Detour<'static> = Detour { bus: true, ..Detour::PLAIN };
}

/// [r34-offroad] What a search may make of a gravel road's or dirt track's
/// lanes (`Lane::track`): every vehicle off-road capable drives them as any
/// street (bar their low limit); any other only when the trip starts or
/// ends on one (a home or farm up a track), weighed `TRACK_ACCESS_COST`
/// times, so it drives the least of them it can and never cuts through.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TrackRule {
    /// Some lane of the network is a track (`LaneNetwork::has_tracks`):
    /// when none is the searches never read `Lane::track`.
    pub(crate) any: bool,
    /// None: never onto a track; else the weight of a step onto one.
    on_track: Option<f32>,
}

/// [r34-offroad] The weight on a track step for a vehicle that is not off-road
/// capable going to or from a place on one.
pub const TRACK_ACCESS_COST: f32 = 4.0;

impl TrackRule {
    /// The weight of a step onto `lane` (1 for any lane not a track), or
    /// None where it may not go.
    #[inline]
    pub(crate) fn step(&self, lane: &Lane) -> Option<f32> {
        if lane.track { self.on_track } else { Some(1.0) }
    }
}

impl LaneNetwork {
    /// [r34-offroad] The track rule of a search from `start` to `goal`.
    pub(crate) fn track_rule(&self, start: LaneId, goal: LaneId, offroad: bool) -> TrackRule {
        if !self.has_tracks {
            return TrackRule { any: false, on_track: Some(1.0) };
        }
        let on = |l: LaneId| self.lanes.get(l as usize).is_some_and(|l| l.track);
        TrackRule {
            any: true,
            on_track: if offroad {
                Some(1.0)
            } else if on(start) || on(goal) {
                Some(TRACK_ACCESS_COST)
            } else {
                None
            },
        }
    }

    /// [r34-offroad] `find_route` for a vehicle that may (`offroad`) drive
    /// the gravel roads and dirt tracks.
    pub fn find_route_for(&self, from_seg: SegmentId, from: Vec2, to_seg: SegmentId, to: Vec2, offroad: bool) -> Option<(Vec<LaneId>, f32, f32)> {
        if !offroad {
            return self.find_route(from_seg, from, to_seg, to);
        }
        let (start, s_start, _) = self.nearest_lane_on(from_seg, from)?;
        let (goal, s_end, _) = self.nearest_lane_on(to_seg, to)?;
        self.route_search(start, s_start, goal, s_end, &Detour { offroad: true, ..Detour::PLAIN })
    }

    /// [r34-offroad] `route_lanes` for a vehicle that may (`offroad`) drive
    /// the tracks.
    pub fn route_lanes_for(&self, start: LaneId, s_start: f32, goal: LaneId, s_end: f32, offroad: bool) -> Option<(Vec<LaneId>, f32, f32)> {
        self.route_search(start, s_start, goal, s_end, &Detour { offroad, ..Detour::PLAIN })
    }
}

thread_local! {
    /// [r24-routing] Lanes expanded by the last search on this thread (for
    /// tests).
    #[cfg(test)]
    pub(super) static LAST_EXPANDED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// [review] Scratch for the lane A*, reused across searches instead of
    /// two fresh hash maps per call.
    static SEARCH: std::cell::RefCell<SearchScratch> = std::cell::RefCell::new(SearchScratch::default());
}

/// [r6-perf] [`LaneNetwork::lane_room`] of every lane, kept while the
/// network keeps its version, size, junctions and roundabouts (the
/// shape it is worked out from is only built by `rebuild`): looked up a
/// million times a game hour by the route searches, it walked the lanes
/// ahead to the next junction every time. A clone starts empty.
#[derive(Default)]
pub(crate) struct RoomCache(std::sync::Mutex<Option<(RoomStamp, std::sync::Arc<Rooms>)>>);

/// What [`RoomCache`] keeps: every lane's room, and [r23-roads] the top
/// speed limit on the network (for the search's time heuristic).
#[derive(Default)]
pub(crate) struct Rooms {
    lanes: Vec<(bool, f32)>,
    /// [r44-tick] Where each lane ends (`Lane::end`), side by side: every
    /// lane a search reaches is weighed by how far that is from the goal.
    ends: Vec<Vec2>,
    top: f32,
    /// [r23-roads] Each lane's `step_cost` from the one lane that leads
    /// into it (NaN where several do: worked out in the search).
    step: Vec<f32>,
    /// [r23-roads] Each roundabout entry's ring (an index into
    /// `ring_lanes`; `u32::MAX` for every other lane).
    entry_ring: Vec<u32>,
    /// [r23-roads] Each ring's lanes and connectors, and their length.
    ring_lanes: Vec<(Vec<LaneId>, f32)>,
    /// [r24-routing] The landmarks, built by the first search that wants
    /// them (none on a small network), for the network's `arrows_version`
    /// (new arrows open and close turns).
    alt: std::sync::Mutex<Option<(u64, std::sync::Arc<Option<super::landmarks::Landmarks>>)>>,
}

impl Rooms {
    /// [r24-routing] The landmarks over this network's fixed step costs
    /// (what a search pays on top is never negative), over the turns the
    /// arrows permit and outside the pockets with no way out: the steps a
    /// search from outside a pocket may take, so a goal they cannot reach
    /// is known at once. Built again when the arrows change.
    pub(crate) fn landmarks(&self, net: &LaneNetwork) -> std::sync::Arc<Option<super::landmarks::Landmarks>> {
        let Ok(mut m) = self.alt.lock() else { return Default::default() };
        if let Some((v, lm)) = m.as_ref() {
            if *v == net.arrows_version {
                return lm.clone();
            }
        }
        let trap = |l: LaneId| net.trap.get(l as usize).copied().unwrap_or(false);
        let ahead = |u: LaneId, n: LaneId| {
            if !net.lanes[n as usize].permitted || trap(u) || trap(n) {
                return None;
            }
            Some(match self.step.get(n as usize) {
                Some(&c) if !c.is_nan() => c,
                _ => net.step_cost(u, n),
            })
        };
        let beside = |u: LaneId, n: LaneId| {
            if trap(u) || trap(n) {
                return None;
            }
            let (ring, room) = self.lanes.get(u as usize).copied().unwrap_or_else(|| net.lane_room(u));
            Some(LANE_CHANGE_COST + change_cost(ring, room).1)
        };
        let lm = super::landmarks::Landmarks::build(net, ahead, beside);
        #[cfg(any(test, feature = "probes"))]
        if let Some(l) = &lm {
            LM_BUILDS.fetch_add(1, Mem::Relaxed);
            LM_BUILD_US.fetch_add((l.build_ms * 1000.0) as u64, Mem::Relaxed);
        }
        let lm = std::sync::Arc::new(lm);
        *m = Some((net.arrows_version, lm.clone()));
        lm
    }

    /// [r23-roads] What entering ring entry `lane` costs on top of its
    /// give way (`RING_ENTRY_DELAY`): the fuller the ring, the longer the
    /// wait for a gap, up to `RING_FULL_DELAY` seconds on a packed ring
    /// (square of the share of its length taken by cars). Free roundabouts
    /// drew routes until they jammed (Harvey's big city, (690,-60), with
    /// the scale pass's longer lorries and buses).
    fn ring_busy(&self, net: &LaneNetwork, lane: LaneId) -> f32 {
        let Some(&r) = self.entry_ring.get(lane as usize).filter(|&&r| r != u32::MAX) else { return 0.0 };
        let (lanes, len) = &self.ring_lanes[r as usize];
        let cars: usize = lanes.iter().map(|&l| net.lanes[l as usize].cars.len()).sum();
        let fill = (cars as f32 * RING_CAR_ROOM / len.max(1.0)).min(1.0);
        fill * fill * RING_FULL_DELAY * ROAD_SPEED
    }
}

/// The network's version, sizes and [r23-roads] `signals_version` (a
/// junction rule's change of signals or priority changes the step costs).
type RoomStamp = (u64, usize, usize, usize, usize, usize, u64);

impl Clone for RoomCache {
    /// Empty, but for [`crate::versioned::exact_clone`]: the same rooms.
    fn clone(&self) -> Self {
        if crate::versioned::cloning_exact() {
            if let Ok(m) = self.0.lock() {
                return RoomCache(std::sync::Mutex::new(m.clone()));
            }
        }
        RoomCache::default()
    }
}

impl std::fmt::Debug for RoomCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RoomCache")
    }
}

impl RoomCache {
    fn get(&self, net: &LaneNetwork) -> std::sync::Arc<Rooms> {
        let stamp = (net.version, net.lanes.len(), net.intersections.len(), net.node_intersection.len(), net.rings.circulating.len(), net.rings.nodes.len(), net.signals_version);
        let Ok(mut m) = self.0.lock() else { return Default::default() };
        if let Some((s, rooms)) = m.as_ref() {
            if *s == stamp {
                return rooms.clone();
            }
        }
        let lanes = (0..net.lanes.len() as LaneId).map(|l| net.lane_room(l)).collect::<Vec<_>>();
        let top = net.lanes.iter().map(|l| l.speed_limit.max(l.limit_end)).fold(ROAD_SPEED, f32::max);
        let step = (0..net.lanes.len() as LaneId)
            .map(|n| match net.lanes[n as usize].prev[..] {
                [p] => net.step_cost(p, n),
                _ => f32::NAN,
            })
            .collect();
        // [r23-roads] The rings: each entry to its ring's lanes.
        let mut entry_ring = vec![u32::MAX; net.lanes.len()];
        let mut by_ring: std::collections::BTreeMap<usize, (Vec<LaneId>, Vec<LaneId>)> = Default::default();
        for rn in net.rings.nodes.values() {
            let e = by_ring.entry(rn.ring).or_default();
            e.0.extend(rn.ring_in.iter().chain(&rn.through));
            e.1.extend(&rn.entries);
        }
        let mut ring_lanes = Vec::with_capacity(by_ring.len());
        for (_, (mut lanes, entries)) in by_ring {
            lanes.sort_unstable();
            lanes.dedup();
            let len = lanes.iter().map(|&l| net.lanes[l as usize].length).sum::<f32>();
            for e in entries {
                if let Some(x) = entry_ring.get_mut(e as usize) {
                    *x = ring_lanes.len() as u32;
                }
            }
            ring_lanes.push((lanes, len));
        }
        let rooms = std::sync::Arc::new(Rooms { lanes, ends: net.lanes.iter().map(Lane::end).collect(), top, step, entry_ring, ring_lanes, alt: Default::default() });
        *m = Some((stamp, rooms.clone()));
        rooms
    }
}

/// Per-lane cost and parent, valid for the lanes stamped with the current
/// search's number (so nothing is cleared between searches).
#[derive(Default)]
pub(super) struct SearchScratch {
    search: u32,
    /// By lane: the search that reached it last, its cost and its parent.
    lanes: Vec<(u32, f32, LaneId)>,
    /// The lanes to look at, kept for its room.
    open: BinaryHeap<Open>,
}

impl SearchScratch {
    const NONE: LaneId = LaneId::MAX;

    fn begin(&mut self, lanes: usize) {
        if self.lanes.len() < lanes {
            self.lanes.resize(lanes, (0, 0.0, Self::NONE));
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            // Wrapped: forget every old stamp.
            self.lanes.iter_mut().for_each(|s| s.0 = 0);
            self.search = 1;
        }
    }

    fn g(&self, lane: LaneId) -> Option<f32> {
        let (search, cost, _) = self.lanes[lane as usize];
        (search == self.search).then_some(cost)
    }

    fn came(&self, lane: LaneId) -> Option<LaneId> {
        let (search, _, parent) = self.lanes[lane as usize];
        (search == self.search && parent != Self::NONE).then_some(parent)
    }

    fn set(&mut self, lane: LaneId, cost: f32, parent: Option<LaneId>) {
        self.lanes[lane as usize] = (self.search, cost, parent.unwrap_or(Self::NONE));
    }
}

/// [r24-routing] Lanes looked at backwards from the goal before a search
/// (`Landmarks::reaches_back`): a plain search, and one that avoids lanes;
/// and after this many lanes expanded, every lane that leads to the goal.
const REACH_BACK_PLAIN: usize = 256;
const REACH_BACK_DETOUR: usize = 4096;
const REACH_BACK_AT: usize = 2000;

/// [r24-routing] What a lane change off a lane costs for its shape: (how
/// late the change is, 0 to 1, for the cut-in cost; the cost of a change
/// short of the junction's solid line). `ring` and `room` are
/// [`LaneNetwork::lane_room`]'s.
fn change_cost(ring: bool, room: f32) -> (f32, f32) {
    // Room on this piece before the solid line of the junction ahead (the
    // line may begin pieces back, round bends). On a roundabout, slow and
    // with arms close together, the line is the shortest there is and
    // changing between arms is how the ring is driven: only a change
    // inside the line costs.
    let late = if ring { 0.0 } else { (1.0 - room / SHORT_CHANGE_LEN).max(0.0) };
    let short = if room <= 0.0 || (!ring && room < CHANGE_ROOM_MIN) {
        SOLID_CHANGE_COST
    } else if ring {
        0.0
    } else {
        SHORT_CHANGE_COST * late
    };
    (late, short)
}

#[derive(PartialEq)]
pub(super) struct Open {
    pub(super) f: f32,
    /// The cost to reach `lane` when this entry was pushed (stale when
    /// the lane has since been reached for less).
    pub(super) g: f32,
    pub(super) lane: LaneId,
    pub(super) expanded: u32,
    /// [r24-routing] Between equal `f`, the entry with the larger `tie`
    /// first: `g` for a landmark search (the one further along: on a
    /// regular grid many ways cost exactly the same), 0 for the plain one.
    pub(super) tie: f32,
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.total_cmp(&self.f).then_with(|| self.tie.total_cmp(&other.tie)).then_with(|| other.lane.cmp(&self.lane))
    }
}

impl Traffic {
    /// Send a car on a new route from where it stands: a bus leaving a stop.
    /// If the new route starts on the car's current lane it keeps its place;
    /// otherwise it is moved to the start of the new route.
    pub fn reroute(&mut self, id: CarId, route: Vec<LaneId>, s_start: f32, s_end: f32) {
        if route.is_empty() {
            return;
        }
        self.note_replan(id, crate::insight::Why::NewRoute, None, Some(&route));
        self.cars[id].stranded = false;
        let old_lane = self.cars[id].route[self.cars[id].idx];
        if route[0] == old_lane {
            let car = &mut self.cars[id];
            car.go_by(&self.net, route);
            car.s_end = s_end;
            car.age = 0.0;
            return;
        }
        if let Some(l) = self.net.lanes.get_mut(old_lane as usize) {
            l.cars.retain(|&c| c != id);
        }
        let first = route[0];
        let off_lanes = {
            let car = &mut self.cars[id];
            car.route = route;
            car.idx = 0;
            car.s = s_start;
            car.s_end = s_end;
            car.age = 0.0;
            car.entering || car.in_stunt()
        };
        // A car at the kerb (or in a stunt) is in no lane list: `pull_out`
        // (or `end_stunt`) puts it in. Inserting it here too listed it twice.
        if !off_lanes {
            self.insert_sorted(first, id);
        }
    }

    /// Route a stalled car afresh from the lane it stands on to the same
    /// destination, keeping its place in the lane. False when no route
    /// exists (the destination is behind it on its own lane, say).
    pub(super) fn replan_from_here(&mut self, id: CarId) -> bool {
        let (here, s, goal, s_end, avoid, bus, offroad) = {
            let c = &self.cars[id];
            (c.route[c.idx], c.s, *c.route.last().expect("route[idx] is there"), c.s_end, c.avoided.iter().map(|&(l, _)| l).collect::<Vec<_>>(), c.bus.is_some(), c.offroad())
        };
        // [r2-traffic] Queues weighed, turning back costed, and not back
        // into what it gave up on (with no way round those, any way).
        // [r25-buses] A bus never turns back while another way exists.
        // [r34-offroad] An off-road vehicle may go round by the tracks.
        let replan = if bus {
            self.net.route_replan_bus(here, s, goal, s_end, &avoid, None)
        } else if offroad {
            self.net.route_search(here, s, goal, s_end, &Detour { lanes: &avoid, queue_cost: REPLAN_QUEUE_COST, turnback_cost: TURNBACK_COST, offroad: true, ..Detour::PLAIN })
        } else {
            self.net.route_replan(here, s, goal, s_end, &avoid, None)
        };
        let found = replan.or_else(|| self.net.route_lanes_for(here, s, goal, s_end, offroad));
        // [insight] For the history.
        self.note_replan(id, crate::insight::Why::Stuck, None, found.as_ref().map(|r| &r.0[..]));
        let Some((route, _, _)) = found else { return false };
        let car = &mut self.cars[id];
        car.go_by(&self.net, route);
        car.age = 0.0;
        true
    }

    /// [carlife] Send a car from where it stands to a new goal (`goal` lane
    /// at `s_end`), keeping its place in its lane: a driver going on to a
    /// parking space, a truck heading back to base. False when there is no
    /// way from here (the car keeps its old route).
    pub fn redirect(&mut self, id: CarId, goal: LaneId, s_end: f32) -> bool {
        match self.route_from_here(id, goal, s_end) {
            Some(route) => self.follow(id, route, s_end),
            None => false,
        }
    }

    /// [r47-small] `redirect` to a place behind it on its own lane: around the block.
    pub(crate) fn redirect_around(&mut self, id: CarId, s_end: f32) -> bool {
        let Some(c) = self.cars.get(id) else { return false };
        let here = c.route[c.idx];
        let way = self.net.back_onto(here, false, |n| self.net.route_lanes_for(n, 0.0, here, s_end, c.offroad()));
        way.is_some_and(|way| self.follow(id, way, s_end))
    }

    /// [carlife] The route a car would take from where it stands to `goal`
    /// at `s_end`, beginning with its own lane.
    /// [r25-buses] A bus's route never turns back while another way exists.
    pub fn route_from_here(&self, id: CarId, goal: LaneId, s_end: f32) -> Option<Vec<LaneId>> {
        let c = self.cars.get(id)?;
        let (here, s) = (c.route[c.idx], c.s);
        let bus = c.bus.is_some().then(|| self.net.route_lanes_bus(here, s, goal, s_end)).flatten();
        // [r34-offroad] An off-road vehicle may take the tracks.
        bus.or_else(|| self.net.route_lanes_for(here, s, goal, s_end, c.offroad())).map(|r| r.0)
    }

    /// [carlife] Metres a car would drive on `route` (from where it stands
    /// on the first lane to `s_end` on the last).
    pub fn route_metres(&self, id: CarId, route: &[LaneId], s_end: f32) -> f32 {
        let s = self.cars.get(id).map_or(0.0, |c| c.s);
        self.net.route_metres(route, s, s_end, LANE_CHANGE_COST)
    }

    /// [carlife] Follow `route` (from `route_from_here`) from where the car
    /// stands; false if it does not start on the car's lane.
    pub fn follow(&mut self, id: CarId, route: Vec<LaneId>, s_end: f32) -> bool {
        let Some(car) = self.cars.get_mut(id) else { return false };
        if route.first() != Some(&car.route[car.idx]) {
            return false;
        }
        // [insight] For the history (the world names the errand).
        self.note_replan(id, crate::insight::Why::Redirect, None, Some(&route));
        let Some(car) = self.cars.get_mut(id) else { return false };
        car.go_by(&self.net, route);
        car.s_end = s_end;
        car.age = 0.0;
        car.stranded = false;
        true
    }

    /// Cars stalled at the head of their lane for `REROUTE_AFTER` seconds
    /// because their exit is full (a gridlock ring, a jammed street) or
    /// because they cannot get into the lane their turn needs look for
    /// another way from where they stand.
    ///
    /// [r2-traffic] The new way never goes back into what the car gave up
    /// on in the last `AVOID_SECONDS` (`Car::avoided`) and weighs queues and
    /// turning back (`route_replan`). A car held at the line before a U-turn
    /// (its way back full, or no gap in the oncoming stream) gives the
    /// U-turn up. A tow truck going to a crash never goes round it. (Waiting
    /// out a missed turn in a jam instead of re-planning was tried: on
    /// Harvey's city it made drivers angrier and trips longer.)
    pub(super) fn reroute_stalled(&mut self, seconds: f32) {
        let ids: Vec<CarId> = self.cars.keys().collect();
        for &id in &ids {
            self.bail_off_ring(id);
            let c = &mut self.cars[id];
            if !c.avoided.is_empty() {
                c.avoided.retain_mut(|(_, t)| {
                    *t -= seconds;
                    *t > 0.0
                });
            }
        }
        for id in ids {
            let c = &self.cars[id];
            if !c.stuck_at(Rung::Rethink) || c.cooldown > 0.0 || c.hold > 0.0 || c.entering || c.idx + 1 >= c.route.len() {
                continue;
            }
            let here = c.route[c.idx];
            let lane = &self.net.lanes[here as usize];
            if lane.is_connector() || lane.cars.last() != Some(&id) || lane.length - c.s > 6.0 {
                continue;
            }
            let next = c.route[c.idx + 1];
            // A crash in the junction (or just beyond it) on the way: go round it.
            let nl = &self.net.lanes[next as usize];
            let wreck_ahead = nl.cars.iter().any(|&o| self.cars[o].crashed())
                || c.route.get(c.idx + 2).is_some_and(|&e| self.net.lanes[e as usize].cars.first().is_some_and(|&o| self.cars[o].crashed() && self.cars[o].s < 2.0 * CAR_LENGTH));
            // [pt-transit] A bus keeps to its line: it waits for the lane
            // change (swapping in at the end of the lane, if need be) and
            // for a full exit to clear, and only goes another way after
            // `BUS_DETOUR_AFTER`, or round a crash.
            let mut full_exit = false;
            // [r42-hkbugs] (B16) Held in a ring of full lanes: waiting its
            // turn clears nothing, so any way out will do, however long, and
            // it goes on looking.
            let mut ring = false;
            let mut stuck = false;
            let (avoid_lane, avoid_step) = if lane.is_beside(next) {
                if !c.stuck_at(Rung::GiveUpLaneChange) {
                    continue;
                }
                (None, Some((here, next)))
            } else if nl.uturn && matches!(c.wait, Wait::ExitFull | Wait::Yield) {
                // [r2-traffic] Held at the line before a U-turn (its way
                // back full, or no gap in the oncoming stream): it gives
                // the U-turn up rather than hold its lane at the lights;
                // turning back into a queue is what jammed Harvey's avenue.
                (Some(next), None)
            } else if wreck_ahead && matches!(c.errand, crate::vehicle::Errand::Recover(_)) {
                // [r2-traffic] A tow truck going to a crash does not go
                // round it: it is where it is going (K21).
                continue;
            } else if wreck_ahead && c.stuck_at(Rung::GoRoundCrash) && nl.is_connector() {
                (Some(next), None)
            } else if !c.stuck_at(Rung::GoRound) {
                continue;
            } else {
                match c.route.get(c.idx + 2) {
                    Some(&exit) if self.exit_blocked(&self.net.lanes[next as usize], exit, true, c) => {
                        full_exit = true;
                        ring = self.in_lane_ring(here);
                        // [r42-hkbugs] Its destination is on the full road
                        // itself: not by this turn, but around the block (to
                        // go around the road was no way there at all, and
                        // the car never moved).
                        (Some(if c.route.last() == Some(&exit) { next } else { exit }), None)
                    }
                    // [r19-jams] Two hours at the head of its lane giving
                    // way, or behind a car in the junction that does not
                    // move (a ring packed solid, a knot of cars waiting on
                    // each other in the box): any way but this move.
                    _ if c.stuck_at(Rung::AnyWay) && nl.is_connector() && matches!(c.wait, Wait::Yield | Wait::Leader) => {
                        stuck = true;
                        (Some(next), None)
                    }
                    _ => continue,
                }
            };
            let (goal, s_end, s) = (*c.route.last().expect("route[idx] is there"), c.s_end, c.s);
            let mut avoid: Vec<LaneId> = c.avoided.iter().map(|&(l, _)| l).filter(|&l| l != goal).collect();
            avoid.extend(avoid_lane);
            // [r25-buses] A bus never turns back while another way exists.
            let replan = |avoid: &[LaneId]| if c.bus.is_some() { self.net.route_replan_bus(here, s, goal, s_end, avoid, avoid_step) } else { self.net.route_replan(here, s, goal, s_end, avoid, avoid_step) };
            let mut found = replan(&avoid);
            if found.is_none() && !c.avoided.is_empty() {
                // Every way left goes back into one it gave up on before:
                // then only the one ahead now is avoided.
                found = replan(&avoid[avoid.len() - avoid_lane.iter().count()..]);
            }
            // [rage] Round a full exit only by a modest detour; otherwise it
            // waits its turn in the queue (the exit clears). [r2-traffic]
            // A turn it cannot get into likewise.
            // [r19-jams] Not for one stood there two hours already: a jam
            // that long is not clearing, and any way out of it beats it
            // (heads of queues on Harvey's day-81 save stood four to six
            // hours at a full exit before the half-day replan moved them).
            if full_exit && !ring && !c.stuck_at(Rung::AnyWay) {
                let left = self.net.route_length(&c.route[c.idx..], s);
                let cap = REROUTE_DETOUR_M.max(left * REROUTE_DETOUR_SHARE);
                if found.as_ref().is_some_and(|r| self.net.route_length(&r.0, s) > left + cap) {
                    found = None;
                }
            }
            // [r45-apart] Nor by the lane beside, without a gap there for it now:
            // of two side by side in a queue, each took the other's lane for the
            // way round, and there they went through one another.
            let beside = found.as_ref().and_then(|r| r.0.get(1).copied()).filter(|&l| lane.is_beside(l));
            if beside.is_some_and(|l| self.change_ok(id, l, LC_FORCED_BRAKE).is_none()) {
                found = None;
            }
            // What it gave up on: the exit, or the lane it could not get into.
            let gave_up = avoid_lane.or(avoid_step.map(|(_, to)| to));
            // [insight] For the history: why, what it went round, and how
            // much further the new way is (none found: it stays). A U-turn
            // given up counts as its exit being full.
            let uturn_off = avoid_lane.is_some_and(|l| self.net.lanes[l as usize].uturn);
            let why = if full_exit || uturn_off { crate::insight::Why::FullExit } else if stuck { crate::insight::Why::Stuck } else if avoid_step.is_some() { crate::insight::Why::LaneChange } else { crate::insight::Why::Crash };
            self.note_replan(id, why, gave_up, found.as_ref().map(|r| &r.0[..]));
            let c = &mut self.cars[id];
            // Back off: a car that keeps standing tries again ever more rarely.
            let most = if ring { stuck::rung_after(stuck::StuckRole::Vehicle, Rung::GoRound).0 } else { REROUTE_BACKOFF_MAX };
            c.cooldown = (stuck::rung_after(stuck::StuckRole::Vehicle, Rung::Rethink).0 * 2f32.powi(c.replans as i32)).min(most);
            c.replans = c.replans.saturating_add(1).min(8);
            if let Some((route, _, _)) = found {
                c.go_by(&self.net, route);
                if let Some(l) = gave_up {
                    c.remember_avoided(l);
                }
            }
        }
    }
}

impl Car {
    /// [r2-traffic] Remember a way given up on for `AVOID_SECONDS`.
    pub(super) fn remember_avoided(&mut self, lane: LaneId) {
        self.avoided.retain(|&(l, _)| l != lane);
        if self.avoided.len() >= AVOID_MAX {
            self.avoided.remove(0);
        }
        self.avoided.push((lane, AVOID_SECONDS));
    }
}
