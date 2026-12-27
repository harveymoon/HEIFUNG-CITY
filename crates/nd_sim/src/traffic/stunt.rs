//! [driving] Stunts and blocked junctions: cars taken off the lanes for a
//! manoeuvre of their own, and put back.

use super::*;

impl Traffic {
    /// Close (or reopen) every movement through the junction at `node`.
    pub fn set_blocked(&mut self, node: NodeId, on: bool) {
        let Some(&i) = self.net.node_intersection.get(node.0 as usize) else { return };
        let Some(inter) = self.net.intersections.get(i) else { return };
        let conns: Vec<LaneId> = inter.connectors.iter().map(|&(l, _)| l).collect();
        for l in conns {
            self.net.lanes[l as usize].blocked = on;
        }
    }

    /// Take a car off the lanes into a takeover show.
    pub fn begin_stunt(&mut self, id: CarId, kind: StuntKind) {
        let Some(c) = self.cars.get(id) else { return };
        let lane = c.route[c.idx];
        self.net.lanes[lane as usize].cars.retain(|&o| o != id);
        let c = &mut self.cars[id];
        let (was, half) = (c.by_its_middle(), 0.5 * c.length());
        let angle = match kind {
            StuntKind::Donut { centre, .. } => {
                let d = c.pos - centre;
                d.y.atan2(d.x)
            }
            StuntKind::Ring { .. } | StuntKind::Manoeuvre { .. } => 0.0,
        };
        c.drive.stunt = Some(Stunt { kind, angle, settled: false });
        c.drive.path = Vec::new();
        if let Some(g) = c.drive.gang.as_mut() {
            g.phase = GangPhase::Show;
        }
        (c.entering, c.inside) = (false, false);
        c.passing = false;
        c.lateral = 0.0;
        c.wait = Wait::Free;
        if c.by_its_middle() != was {
            c.shift(if was { half } else { -half });
        }
        if let StuntKind::Ring { .. } = kind {
            c.drive.path = way_in(kind, (c.pos, c.heading), half, &[]);
        }
    }

    /// Back onto the lanes from a stunt, on a new route. It stands where it is until there is a
    /// gap beside it, and then drives over to its lane from there.
    pub fn end_stunt(&mut self, id: CarId, route: Vec<LaneId>, s0: f32, s_end: f32) {
        let Some(c) = self.cars.get_mut(id) else { return };
        let Some(lane) = route.first().map(|&l| &self.net.lanes[l as usize]) else { return };
        if c.by_its_middle() {
            c.shift(0.5 * c.length());
        }
        // [r47-small] (It was put into its lane, or at the curb, at once.)
        let (p, d) = lane.point_at(s0);
        c.lateral = (c.pos - p).dot(Vec2::new(-d.y, d.x));
        (c.glide_from, c.glide_len, c.glide_done) = (c.lateral, (3.0 * c.lateral.abs()).max(GLIDE_MIN), 0.0);
        c.drive.side = None;
        c.drive.stunt = None;
        c.drive.path.clear();
        if let Some(g) = c.drive.gang.as_mut() {
            g.phase = GangPhase::Leaving;
        }
        c.route = route;
        c.idx = 0;
        c.s = s0;
        c.s_end = s_end;
        c.age = 0.0;
        c.v = 0.0;
        (c.entering, c.wait) = (true, Wait::Entering);
        c.stalled = 0.0;
        self.pull_out(id);
    }
}

/// How far (rad) the front wheels of a vehicle off the lanes turn, and how far apart (m) its axles are.
const LOCK: f32 = 0.6;
const AXLES: f32 = 3.2;
/// It lines up with its place from behind: this share of what is left ahead of it, and so much
/// (m) at most.
const LINES_UP: f32 = 0.7;
const LINES_UP_FROM: f32 = 12.0;
/// Speed (m/s) to a place in the ring, and to where a donut begins and around it (rad/s).
const RING_SPEED: f32 = 5.0;
const DONUT_SPEED: f32 = 6.0;
const DONUT_SPIN: f32 = 2.4;

/// [r47-small] The way of a vehicle off the lanes from `at` (its place and the way it faces) by
/// `path` to where it is to stand (`kind`): straight on from there, or by a point behind its
/// place, whichever has it stand right with the least left to turn on the spot, and the least to
/// drive. Each is driven ahead of time (all of them in a fifth of a millisecond).
pub(super) fn way_in(kind: StuntKind, at: (Vec2, f32), half: f32, path: &[Vec2]) -> Vec<Vec2> {
    let (to, face) = match kind {
        StuntKind::Ring { at, face } => (at, face),
        StuntKind::Manoeuvre { to, face, .. } => (to, face),
        StuntKind::Donut { .. } => return path.to_vec(),
    };
    let (ahead, side) = (Vec2::from_angle(face), Vec2::from_angle(face).perp());
    let behind = [4.0, 8.0, 12.0, 16.0].into_iter().flat_map(|b| [0.0, -6.0, 6.0].map(|s| Some(to - ahead * b + side * s)));
    let ways = std::iter::once(None).chain(behind).map(|by| path.iter().copied().chain(by).collect::<Vec<_>>());
    let costs = |way: &[Vec2]| {
        let (mut st, mut left, mut at, mut gone) = (Stunt { kind, angle: 0.0, settled: false }, way.to_vec(), at, 0.0);
        for _ in 0..120 {
            let (pos, heading, v) = step_stunt(&mut st, &mut left, at, half, 0.5);
            (at, gone) = ((pos, heading), gone + v * 0.5);
            if st.settled {
                return gone + 30.0 * crate::geom::wrap_angle(face - heading).abs().max(0.15);
            }
        }
        f32::MAX
    };
    ways.map(|way| (costs(&way), way)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(path.to_vec(), |best| best.1)
}

/// [r47-small] `meters` on toward `place` by a vehicle that drives off the lanes, its nose at
/// `nose`, so that it comes in facing `face`: it goes where its wheels point and comes around on
/// them; where it aims lies inside the circle it turns on, it backs off first. (It went straight
/// there and turned on the way, sideways or tail first.) Its nose then, the way it faces, and how
/// far it went.
fn steer_to(place: Vec2, face: Option<f32>, (mut nose, mut heading): (Vec2, f32), meters: f32) -> (Vec2, f32, f32) {
    const PIECE: f32 = 0.25;
    for k in 0..(meters / PIECE).ceil() as usize {
        let done = k as f32 * PIECE;
        let (ds, left) = ((meters - done).min(PIECE), nose.distance(place));
        if left <= ds {
            return (place, heading, done + left);
        }
        let aim = face.map_or(place, |f| place - Vec2::from_angle(f) * (left * LINES_UP).min(LINES_UP_FROM));
        let off = crate::geom::wrap_angle((aim - nose).y.atan2((aim - nose).x) - heading);
        let (ahead, side) = (Vec2::from_angle(heading), off.signum());
        let middle = nose - ahead * AXLES + Vec2::new(-ahead.y, ahead.x) * side * (AXLES / LOCK.tan());
        let inside = off.abs() > LOCK && middle.distance(aim) < 0.98 * AXLES / LOCK.sin();
        let (wheels, ds) = if inside { (-side * LOCK, -ds) } else { (off.clamp(-LOCK, LOCK), ds) };
        nose += Vec2::from_angle(heading + wheels) * ds;
        heading = crate::geom::wrap_angle(heading + ds * wheels.sin() / AXLES);
    }
    (nose, heading, meters)
}

/// One substep of a vehicle off the lanes: along its way (`path`) to its place and there into
/// position, or around a donut. `half`: half its length. Its new pose (in a show that of its
/// middle, at work of its nose) and its speed.
pub(super) fn step_stunt(st: &mut Stunt, path: &mut Vec<Vec2>, (pos, heading): (Vec2, f32), half: f32, dt: f32) -> (Vec2, f32, f32) {
    let (last, speed, face, lead) = match st.kind {
        StuntKind::Donut { centre, radius, dir } if st.settled => {
            // Round the circle with the tail flung out: the nose points
            // inside the direction of travel.
            st.angle += dir * DONUT_SPIN * dt;
            let want = st.angle + dir * (std::f32::consts::FRAC_PI_2 + 0.85);
            let turns = 2.0 * DONUT_SPIN * dt;
            return (centre + Vec2::from_angle(st.angle) * radius, heading + crate::geom::wrap_angle(want - heading).clamp(-turns, turns), DONUT_SPEED);
        }
        StuntKind::Donut { centre, radius, .. } => (centre + Vec2::from_angle(st.angle) * (radius - half), DONUT_SPEED, None, half),
        StuntKind::Ring { at, face } => (at + Vec2::from_angle(face) * half, RING_SPEED, Some(face), half),
        StuntKind::Manoeuvre { to, face, speed } => (to, speed, Some(face), 0.0),
    };
    let nose = pos + Vec2::from_angle(heading) * lead;
    if st.settled {
        let heading = face.map_or(heading, |f| lerp_angle(heading, f, (dt * 1.2).min(1.0)));
        return (nose - Vec2::from_angle(heading) * lead, heading, 0.0);
    }
    let (place, face) = path.first().map_or((last, face), |&p| (p, None));
    let (nose, heading, gone) = steer_to(place, face, (nose, heading), speed * dt);
    if nose.distance(place) < 0.3 {
        match path.is_empty() {
            true => st.settled = true,
            false => drop(path.remove(0)),
        }
    }
    (nose - Vec2::from_angle(heading) * lead, heading, gone / dt)
}
