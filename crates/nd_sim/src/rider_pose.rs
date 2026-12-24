//! [r18-bikes] Where a person is drawn between two ticks, and how high.
//! [r18-motion] Moved here from nd_app so headless probes (`motion_probe`)
//! read exactly the pose the renderer draws.
//!
//! A cyclist rides 18 m a tick (4.5 m/s, 4 s ticks): drawn on the straight
//! chord from where it was to where it is, it cut every corner it turned
//! in that tick, and with the heading eased from the last leg's it slid
//! sideways round junctions (todo "Render: a cyclist is drawn on the
//! straight chord", Harvey's flag 4 of 2026-11-25: "a bike doesn't do
//! that"). [`drawn_pose`] follows the path the rider rode this tick (the
//! vertices it passed, found back from its path index) and faces along it.
//! The figure, the selection ring and the click all use it, so the ring
//! sits under the figure and a click lands on it.

use crate::citizens::{CitizenId, TravelMode};
use crate::{Activity, Citizen, Vec2 as SVec2, World};

/// More than this between two ticks is a jump (a building left, a stop
/// reached): drawn where it is now.
const JUMP: f32 = 30.0;
/// Most vertices passed in one tick that are followed (a junction curve
/// is a handful).
const MAX_PASSED: usize = 24;
/// Half the stretch the heading is read over, metres: round a curve the
/// rider faces along it, not along one short facet.
const HEADING_SPAN: f32 = 1.2;
/// [r18-motion] Radius a rider's corner is drawn round at most, metres: the
/// path turns on a point (a bend in the bike line, the corner of a
/// junction), and a bike drawn on it pivoted there, facing the old way and
/// then the new; rounded, it leans round the corner facing the way it goes.
const CORNER_R: f32 = 3.0;
/// [r18-motion] Points a rounded corner is drawn with.
const CORNER_STEPS: usize = 6;
/// [r18-motion] How fast a rider goes over to the other place abreast
/// (`lane_offset`), meters per second of game time.
pub const SPREAD_RATE: f32 = 0.25;

/// [r45-crowd] Where someone outdoors is drawn between two ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnAt {
    pub pos: SVec2,
    pub heading: f32,
    /// The point of their path they are on the way to there.
    pub leg: usize,
}

/// The pose a person is drawn at `f` (0..1) of the way through the tick:
/// a rider along the path ridden this tick, facing along it; a walker as
/// `Stepped` has them; a rider whose path changed under it on the chord.
pub fn drawn_at(c: &Citizen, f: f32) -> DrawnAt {
    if let Some(d) = ride_pose(c, f) {
        return d;
    }
    let (path, leg): (&[SVec2], usize) = match &c.activity {
        Activity::Traveling { path, idx, .. } => (path, *idx),
        _ => (&[], 0),
    };
    let moved = c.prev_pos.distance(c.pos);
    // [r18-motion] A rider on the chord (just set off from a door, its
    // path changed under it) faces the way it goes: eased from the heading
    // it had on foot, it rode a tick sideways (the motion probe's arrows).
    if c.mode == TravelMode::Bike && c.activity.is_traveling() && (0.05..JUMP).contains(&moved) {
        let d = c.pos - c.prev_pos;
        return DrawnAt { pos: c.prev_pos.lerp(c.pos, f), heading: d.y.atan2(d.x), leg };
    }
    Stepped { path, leg, passed: c.passed, from: c.prev_pos, to: c.pos, headings: (c.prev_heading, c.heading) }.at(f)
}

/// `drawn_at`'s place and heading.
pub fn drawn_pose(c: &Citizen, f: f32) -> (SVec2, f32) {
    let d = drawn_at(c, f);
    (d.pos, d.heading)
}

/// [r45-crowd] Someone on foot (or standing) between two ticks.
pub struct Stepped<'a> {
    pub path: &'a [SVec2],
    /// The point of it they are going to at the tick's end, and how many of
    /// its points they passed in the tick.
    pub leg: usize,
    pub passed: u8,
    pub from: SVec2,
    pub to: SVec2,
    pub headings: (f32, f32),
}

impl Stepped<'_> {
    /// Where they are drawn `f` (0..1) of the way through the tick: around
    /// the corners of their path they passed in it, not through the building
    /// there (or a spiral stair's column); else straight on, the heading
    /// eased between the two ticks'.
    pub fn at(&self, f: f32) -> DrawnAt {
        let moved = self.from.distance(self.to);
        if self.passed > 0 && (0.05..JUMP).contains(&moved) {
            if let Some(way) = self.around() {
                return along(&way, f, self.headings.1);
            }
        }
        DrawnAt { pos: if moved < JUMP { self.from.lerp(self.to, f) } else { self.to }, heading: lerp_angle(self.headings.0, self.headings.1, f), leg: self.leg }
    }

    /// The way they went through the corners passed, as far to the side of
    /// each leg as they walk: points, each with the leg that leads to it.
    fn around(&self) -> Option<Vec<(SVec2, usize)>> {
        let (path, last) = (self.path, self.leg);
        let first = last.checked_sub(self.passed as usize)?;
        if last >= path.len() {
            return None;
        }
        let dir = |k: usize| (path[k] - if k == 0 { self.from } else { path[k - 1] }).normalize_or_zero();
        let aside = |k: usize, p: SVec2| if k == 0 { 0.0 } else { (p - path[k - 1]).dot(dir(k).perp()) };
        let (s0, s1) = (aside(first, self.from), aside(last, self.to));
        let side = |k: usize| s0 + (s1 - s0) * (k - first) as f32 / (last - first) as f32;
        let mut way = vec![(self.from, first)];
        for k in first..last {
            let (d1, d2) = (dir(k), dir(k + 1));
            let (n1, n2) = (d1.perp() * side(k), d2.perp() * side(k + 1));
            // Where the lines walked either side of the corner meet (nearly
            // straight on: half way between them).
            let turn = d1.perp_dot(d2);
            let on = if turn.abs() < 0.3 { f32::NAN } else { (n2 - n1).perp_dot(d2) / turn };
            let p = path[k] + if on.abs() < 3.0 { n1 + d1 * on } else { (n1 + n2) * 0.5 };
            // Never back the way they came (around the inside of a corner).
            if way.last().is_some_and(|q| (p - q.0).dot(d1) > 0.0) {
                way.push((p, k));
            }
        }
        if way.len() > 1 && way.last().is_some_and(|q| (self.to - q.0).dot(dir(last)) < 0.0) {
            way.pop();
        }
        way.push((self.to, last));
        Some(way)
    }
}

/// `f` (0..1) of the way along `way` (points, each with the leg that leads
/// to it), facing along it; `still` when it goes nowhere.
fn along(way: &[(SVec2, usize)], f: f32, still: f32) -> DrawnAt {
    let total: f32 = way.windows(2).map(|w| w[0].0.distance(w[1].0)).sum();
    let s = total * f.clamp(0.0, 1.0);
    let (pos, leg) = point_at(way, s);
    let d = point_at(way, (s + HEADING_SPAN).min(total)).0 - point_at(way, (s - HEADING_SPAN).max(0.0)).0;
    DrawnAt { pos, heading: if d.length() > 1e-3 { d.y.atan2(d.x) } else { still }, leg }
}

/// [r18-motion] `pts` with each turn rounded (a quadratic curve from
/// `CORNER_R` before the turn to as far after, less where a leg is short:
/// at most half of each leg, so the ends stay where they are and a tick
/// meets the next where it left off).
pub fn round_corners(pts: &[SVec2]) -> Vec<SVec2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for i in 1..pts.len() - 1 {
        let (a, v, b) = (pts[i - 1], pts[i], pts[i + 1]);
        let (la, lb) = (a.distance(v), v.distance(b));
        if la < 1e-3 || lb < 1e-3 {
            out.push(v);
            continue;
        }
        let (da, db) = ((v - a) / la, (b - v) / lb);
        if da.dot(db) > 0.985 {
            out.push(v);
            continue;
        }
        let r = CORNER_R.min(la * 0.5).min(lb * 0.5);
        let (p0, p2) = (v - da * r, v + db * r);
        for k in 0..=CORNER_STEPS {
            let t = k as f32 / CORNER_STEPS as f32;
            let u = 1.0 - t;
            out.push(p0 * (u * u) + v * (2.0 * u * t) + p2 * (t * t));
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// The way a rider went this tick, `prev_pos` to `pos`, through the path's
/// vertices it passed. None when it did not move, jumped, or its path
/// changed under it (no leg of the path holds `prev_pos`).
pub fn ridden(c: &Citizen) -> Option<Vec<SVec2>> {
    if c.mode != TravelMode::Bike {
        return None;
    }
    let Activity::Traveling { path, idx, .. } = &c.activity else { return None };
    let moved = c.prev_pos.distance(c.pos);
    if !(0.05..JUMP).contains(&moved) {
        return None;
    }
    let mut back: Vec<SVec2> = vec![c.pos];
    let mut k = (*idx).min(path.len());
    let mut run = 0.0;
    loop {
        let here = *back.last()?;
        if k == 0 {
            return None;
        }
        let v = path[k - 1];
        if crate::geom::project_on_segment(c.prev_pos, v, here).1.distance(c.prev_pos) < 0.05 {
            break;
        }
        run += here.distance(v);
        if run > JUMP * 2.0 || back.len() > MAX_PASSED {
            return None;
        }
        back.push(v);
        k -= 1;
    }
    back.push(c.prev_pos);
    back.reverse();
    back.dedup_by(|a, b| a.distance(*b) < 1e-3);
    Some(back)
}

fn point_at(way: &[(SVec2, usize)], s: f32) -> (SVec2, usize) {
    let mut left = s.max(0.0);
    for w in way.windows(2) {
        let l = w[0].0.distance(w[1].0);
        if left <= l {
            return (if l > 1e-6 { w[0].0.lerp(w[1].0, left / l) } else { w[1].0 }, w[1].1);
        }
        left -= l;
    }
    *way.last().unwrap_or(&(SVec2::ZERO, 0))
}

fn ride_pose(c: &Citizen, f: f32) -> Option<DrawnAt> {
    let Activity::Traveling { idx, .. } = &c.activity else { return None };
    let ridden = ridden(c)?;
    let way: Vec<(SVec2, usize)> = round_corners(&ridden).into_iter().map(|p| (p, 0)).collect();
    if way.windows(2).map(|w| w[0].0.distance(w[1].0)).sum::<f32>() < 1e-3 {
        return None;
    }
    // Which leg that is on: as far along the way as laid out in the path.
    let first = (idx + 2).saturating_sub(ridden.len());
    let laid: Vec<(SVec2, usize)> = ridden.iter().enumerate().map(|(k, p)| (*p, (first + k).saturating_sub(1))).collect();
    Some(DrawnAt { leg: along(&laid, f, 0.0).leg, ..along(&way, f, c.heading) })
}

/// [r18-bikes] (flag 3) The height of the feet of a person drawn at `d`: on
/// the way they are on (a viaduct, an elevated path, a tunnel's floor), on
/// the deck or the step of a footbridge, or on the ground. Harvey's people on
/// a footbridge 6 m up were picked (and ringed) by a box on the ground under
/// the bridge.
pub fn feet_height(w: &World, c: &Citizen, d: &DrawnAt) -> f32 {
    w.footing(c, d).height().unwrap_or_else(|| w.surface_height_near(d.pos, w.ground_height(d.pos)) + crate::walk::GROUND_TOP)
}

/// The same of someone at `pos` on the leg of their path they are on now.
pub fn drawn_height(w: &World, c: &Citizen, pos: SVec2) -> f32 {
    let leg = if let Activity::Traveling { idx, .. } = &c.activity { *idx } else { 0 };
    feet_height(w, c, &DrawnAt { pos, heading: c.heading, leg })
}

/// [r22-fix] Spacing of the points a route ahead is drawn through, metres:
/// close enough that it follows a ramp, a flight of stairs or a bridge's
/// hump as the figure will, not straight from node to node.
pub const ROUTE_STEP: f32 = 2.0;

/// [r22-fix] Harvey's flags 22-23 of 2026-11-28: the route a walker or
/// rider still has to go, from where they are drawn (`here`) along the
/// rest of their path, as points with the height they will be drawn at
/// there (`World::footing_on`, the figure's own), every `ROUTE_STEP` meters.
/// The line was drawn through the path's nodes only, each at a height
/// worked out its own way (the deck, the ground), so it jumped on and off
/// an elevated path the person walked level along. Empty when they are not
/// travelling.
pub fn route_ahead(w: &World, c: &Citizen, here: SVec2) -> Vec<(SVec2, f32)> {
    let Activity::Traveling { path, idx, .. } = &c.activity else { return Vec::new() };
    let idx = *idx;
    if idx >= path.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut leg = |k: usize, start: SVec2, first: bool| {
        let to = path[k];
        let n = ((start.distance(to) / ROUTE_STEP).ceil() as usize).max(1);
        for i in (if first { 0 } else { 1 })..=n {
            let p = start.lerp(to, i as f32 / n as f32);
            out.push((p, w.footing_on(c.mode, path, k, p).height().unwrap_or_else(|| w.surface_height_near(p, w.ground_height(p)))));
        }
    };
    leg(idx, here, true);
    for k in idx + 1..path.len() {
        leg(k, path[k - 1], false);
    }
    out
}

/// The angle `t` of the way from `a` to `b`, the short way round.
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    a + d * t
}

/// [r18-motion] How far apart two riders abreast are drawn, metres.
pub const ABREAST: f32 = 0.8;

/// [r18-motion] Where a rider is drawn across its line: of the two places
/// abreast (`World::rider_slot`) the first to its left (out from the curb on
/// a street), the second to its right, so two riding side by side, and one
/// going around another, are drawn beside each other and not through. Eased
/// by `ease_spread`. [r45-crowd] Each half of `ABREAST` off the line: the
/// second rode the curb's edge. And over a footbridge, where the bike is
/// wheeled, where they walk (`World::rider_side`).
pub fn lane_offset(w: &World, id: CitizenId, heading: f32) -> SVec2 {
    SVec2::from_angle(heading).perp() * w.rider_side(id)
}

/// [r45-crowd] How far to the right of the line place `slot` abreast is.
pub fn side_of(slot: u8) -> f32 {
    if slot == 0 { -0.5 * ABREAST } else { 0.5 * ABREAST }
}

/// [r45-crowd] The same as an offset, of a rider who faces `fwd`.
pub fn abreast(slot: u8, fwd: SVec2) -> SVec2 {
    fwd.perp() * side_of(slot)
}

/// [r18-motion] The offset drawn now, `cur`, moved toward `target` by at most
/// `SPREAD_RATE` a second over `secs` of game time.
pub fn ease_spread(cur: SVec2, target: SVec2, secs: f32) -> SVec2 {
    let d = target - cur;
    let step = SPREAD_RATE * secs.max(0.0);
    if d.length() <= step {
        target
    } else {
        cur + d.normalize_or_zero() * step
    }
}

/// [r29-cycling] The cars on the road (`World::traffic`), by 8 m cell:
/// (front, unit heading, length, half the width), for `clear_of_cars`.
pub type CarCells = crate::hash::FastMap<(i32, i32), Vec<(SVec2, SVec2, f32, f32)>>;

/// [r29-cycling] The cars on the road, gathered once a frame.
/// [third fix pass] And the cars parked at the kerb: the review's queue shot
/// at DC2 (-27,-588) had riders on the roofs of four cars parked along the
/// kerb (the remote `find cars` there found no traffic car), where the bike
/// line runs over the parking strip.
pub fn road_cars(w: &World) -> CarCells {
    let mut cells = CarCells::default();
    // (In every cell its middle line passes, a bus's rear too.)
    let mut add = |front: SVec2, fwd: SVec2, len: f32, half: f32| {
        let mut last = None;
        for k in 0..=(len / 4.0).ceil() as i32 {
            let cell = ((front - fwd * (k as f32 * 4.0).min(len)) / 8.0).floor().as_ivec2();
            if last != Some(cell) {
                cells.entry((cell.x, cell.y)).or_default().push((front, fwd, len, half));
                last = Some(cell);
            }
        }
    };
    for (_, car) in w.traffic.cars.iter() {
        if !car.entering {
            add(car.pos, SVec2::from_angle(car.heading), car.length(), crate::traffic::hazard_width(car) * 0.5);
        }
    }
    for (_, car) in w.vehicles.cars.iter() {
        if let Some(spot) = car.spot().filter(|s| s.kind.on_street()) {
            let fwd = SVec2::from_angle(spot.heading);
            add(spot.pos + fwd * (PARKED_LEN * 0.5), fwd, PARKED_LEN, PARKED_HALF);
        }
    }
    cells
}

/// [third fix pass] A parked car's length and half its width for
/// `clear_of_cars` (a car or van at the kerb, about its middle), metres.
const PARKED_LEN: f32 = 4.8;
const PARKED_HALF: f32 = 0.95;

/// [r29-cycling] The handlebars: how far they reach to either side of a rider,
/// with a hand's width of air, and how far ahead of them they are, meters.
const BARS_HALF: f32 = 0.35;
const BARS_AHEAD: f32 = 0.35;
/// [r45-crowd] How far apart two riders are who go around a car side by side,
/// and how far before its end they start to, meters.
const AROUND_APART: f32 = 0.55;
const AROUND_FROM: f32 = 4.0;

/// [r29-cycling] Where a rider at `pos`, `side` meters to the right of its
/// line (`lane_offset`), is drawn clear of the cars beside it: the offset to
/// add. Drawing only. [r45-crowd] Riders wait behind cars and pass them with
/// room to spare by themselves (`world/beside_cars.rs`), and where cars may
/// park their line runs outside them (`route_path`); this is for the cars
/// left at the curb of streets where nobody may park, whole rows of them
/// along some avenues. A line around those at half the width costs the
/// riders' queues more than the streets have. They go by on the curb's side
/// of such a car, the two abreast still beside each other (they were pushed
/// into one), and start to in good time (they jumped).
pub fn clear_of_cars(cars: &CarCells, pos: SVec2, heading: f32, side: f32) -> SVec2 {
    let (cx, cy) = ((pos.x / 8.0).floor() as i32, (pos.y / 8.0).floor() as i32);
    // The curb is on the riders' right.
    let ahead = SVec2::from_angle(heading);
    let right = ahead.perp();
    let mut most = 0.0f32;
    let mut push = SVec2::ZERO;
    for dx in -1..=1 {
        for dy in -1..=1 {
            for &(front, fwd, len, half) in cars.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                let across = if fwd.perp().dot(right) >= 0.0 { fwd.perp() } else { -fwd.perp() };
                let rel = pos - front;
                let (along, lat) = (rel.dot(fwd), rel.dot(across));
                // (Half the car and the bars, across it and along it.)
                let (a, b) = (ahead.dot(fwd).abs(), ahead.dot(across).abs());
                let (wide, long) = (half + BARS_HALF * a + BARS_AHEAD * b, BARS_AHEAD * a + BARS_HALF * b);
                let past = (along - long).max(-len - long - along).max(0.0) / AROUND_FROM;
                if past >= 1.0 || lat.abs() >= wide + AROUND_APART {
                    continue;
                }
                // Where their line runs over the car, the other of two
                // abreast goes by further out.
                let line = lat - side;
                let apart = if line.abs() < half * 0.75 { AROUND_APART } else { 0.0 };
                let out = |to_the_right: f32| wide + apart * (0.5 + to_the_right * side / ABREAST).clamp(0.0, 1.0);
                let to = if line > -0.1 { (out(1.0) - lat).max(0.0) } else { (-out(-1.0) - lat).min(0.0) };
                let by = to * (1.0 - past * past * (3.0 - 2.0 * past));
                if by.abs() > most {
                    most = by.abs();
                    push = across * by;
                }
            }
        }
    }
    push
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rider_round_a_corner_is_drawn_on_the_path_not_the_chord() {
        // Rode from (0,0) through the corner (10,0) to (10,8) this tick.
        let path = vec![SVec2::new(-10.0, 0.0), SVec2::new(10.0, 0.0), SVec2::new(10.0, 20.0)];
        let mut c = Citizen::newcomer("Test Rider".into(), 7, 30, None, None, SVec2::new(10.0, 8.0), 0);
        c.mode = TravelMode::Bike;
        c.prev_pos = SVec2::ZERO;
        c.activity = Activity::Traveling { to: None, purpose: crate::Purpose::Wander, path, idx: 2 };
        let (mid, h) = drawn_pose(&c, 0.5);
        // Halfway along the ride (18 m, a little less round the rounded
        // corner): about 8.4 m along, just into the curve (from 7 m).
        assert!(mid.y.abs() < 0.5 && (8.0..9.0).contains(&mid.x), "{mid}");
        assert!(h > -0.05 && h < 0.7, "facing along the first leg, turning: {h}");
        let (late, h2) = drawn_pose(&c, 0.9);
        assert!((late.x - 10.0).abs() < 0.01 && late.y > 5.0, "{late}");
        assert!((h2 - std::f32::consts::FRAC_PI_2).abs() < 0.3, "facing along the second leg: {h2}");
        // [r18-motion] Round the corner the heading turns a little a frame
        // and always faces the way the figure moves.
        let frames: Vec<(SVec2, f32)> = (0..=60).map(|k| drawn_pose(&c, k as f32 / 60.0)).collect();
        for w in frames.windows(3) {
            assert!((w[2].1 - w[1].1).abs() < 0.35, "turned {} in a frame", w[2].1 - w[1].1);
            let m = w[2].0 - w[0].0;
            let off = (m.y.atan2(m.x) - w[1].1 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            assert!(off.abs() < 0.3, "faces {} off the way it moves", off);
        }
        // Stopped: where it is.
        c.prev_pos = c.pos;
        assert_eq!(drawn_pose(&c, 0.5).0, c.pos);
    }

    /// [r18-motion] Set off from a door (no leg holds where it was): faces
    /// the way it rides, not the way it faced on foot.
    #[test]
    fn a_rider_off_its_path_faces_the_way_it_moves() {
        let path = vec![SVec2::new(0.0, 10.0), SVec2::new(0.0, 40.0)];
        let mut c = Citizen::newcomer("Test Rider".into(), 7, 30, None, None, SVec2::new(0.0, 12.0), 0);
        c.mode = TravelMode::Bike;
        c.prev_pos = SVec2::new(3.0, 0.0);
        c.prev_heading = 0.0;
        c.heading = 0.0;
        c.activity = Activity::Traveling { to: None, purpose: crate::Purpose::Wander, path, idx: 1 };
        let d = c.pos - c.prev_pos;
        let (_, h) = drawn_pose(&c, 0.3);
        assert!((h - d.y.atan2(d.x)).abs() < 1e-4, "{h}");
    }

    /// [r45-crowd] A walker who turned a corner this tick is drawn around it.
    #[test]
    fn a_walker_goes_around_the_corner_it_turned() {
        let path = vec![SVec2::new(0.0, -20.0), SVec2::ZERO, SVec2::new(20.0, 0.0)];
        let mut c = Citizen::newcomer("Test Walker".into(), 7, 30, None, None, SVec2::new(3.0, 0.5), 0);
        (c.mode, c.prev_pos, c.passed) = (TravelMode::Walk, SVec2::new(-0.5, -3.0), 1);
        c.activity = Activity::Traveling { to: None, purpose: crate::Purpose::Wander, path, idx: 2 };
        assert!(drawn_pose(&c, 0.5).0.distance(SVec2::new(-0.5, 0.5)) < 0.1, "{:?}", drawn_pose(&c, 0.5).0);
        assert_eq!((drawn_pose(&c, 0.0).0, drawn_pose(&c, 1.0).0), (c.prev_pos, c.pos));
        assert_eq!((drawn_at(&c, 0.2).leg, drawn_at(&c, 0.8).leg), (1, 2));
        // Straight on: on the chord.
        (c.prev_pos, c.passed) = (SVec2::new(-0.5, 0.5), 0);
        assert!((drawn_pose(&c, 0.5).0 - (c.prev_pos + c.pos) * 0.5).length() < 1e-5);
    }

    /// [r45-crowd] Around a spiral stair of short legs, never through its
    /// column, whichever side of the line they walk.
    #[test]
    fn a_walker_goes_around_a_spiral_stair() {
        let at = |k: usize, r: f32| SVec2::from_angle(k as f32 * 0.5) * r;
        let path: Vec<SVec2> = (0..14).map(|k| at(k, 1.1)).collect();
        for r in [0.9, 1.3] {
            let way = Stepped { path: &path, leg: 11, passed: 9, from: at(1, r).lerp(at(2, r), 0.5), to: at(10, r).lerp(at(11, r), 0.5), headings: (0.0, 0.0) };
            let mut last = 2;
            for k in 0..=50 {
                let d = way.at(k as f32 / 50.0);
                assert!((d.pos.length() - r).abs() < 0.12, "{k}: {} from the column at {r}", d.pos.length());
                assert!(d.leg >= last && d.leg <= 11);
                last = d.leg;
            }
            assert_eq!(last, 11);
        }
    }

    /// [r18-motion] The place abreast is taken and left at `SPREAD_RATE`.
    #[test]
    fn a_change_of_places_eases() {
        let t = SVec2::new(0.4, 0.0);
        let a = ease_spread(SVec2::ZERO, t, 1.0);
        assert!((a.x - SPREAD_RATE).abs() < 1e-5);
        assert_eq!(ease_spread(a, t, 10.0), t);
    }

    /// [r29-cycling] A rider standing on a car is drawn beside it; one
    /// clear of every car is drawn where it is. [r45-crowd] Two abreast are
    /// drawn beside each other there too, and nobody jumps: riding by, they
    /// swing out and back.
    #[test]
    fn riders_are_drawn_around_a_car_not_on_it() {
        let mut cars = CarCells::default();
        cars.entry((0, 0)).or_default().push((SVec2::new(5.0, 1.0), SVec2::X, 4.5, 0.95));
        // (Their line is 0.4 m to the curb's side of the car's middle.)
        let drawn = |x: f32, slot: u8| {
            let on = SVec2::new(x, 1.4 + side_of(slot));
            on + clear_of_cars(&cars, on, 0.0, side_of(slot))
        };
        let (left, right) = (drawn(3.0, 0), drawn(3.0, 1));
        assert!(left.y - 1.0 >= 0.95 + BARS_HALF - 1e-4, "clear of the car: {left}");
        assert!((right.y - left.y - AROUND_APART).abs() < 1e-4, "beside each other: {left} and {right}");
        assert_eq!(clear_of_cars(&cars, SVec2::new(3.0, 4.0), 0.0, 0.4), SVec2::ZERO);
        // With a meter of room between a parked car and one in the lane:
        // straight on.
        let mut both = CarCells::default();
        both.entry((0, 0)).or_default().extend([(SVec2::new(5.0, 3.13), SVec2::X, 4.8, 0.95), (SVec2::new(5.0, 0.4), SVec2::X, 4.5, 0.95)]);
        assert!(clear_of_cars(&both, SVec2::new(3.0, 1.8), 0.0, 0.4).length() < 0.04, "no pushing about in between");
        assert!((drawn(-4.5, 0).y - 1.0).abs() < 1e-5, "well behind the car");
        for slot in [0, 1] {
            let way: Vec<SVec2> = (0..=400).map(|k| drawn(-6.0 + k as f32 * 0.05, slot)).collect();
            let steepest = way.windows(2).map(|w| (w[1].y - w[0].y).abs() / 0.05).fold(0.0, f32::max);
            assert!(steepest < 0.6, "place {slot} swerves by {steepest} m a meter");
        }
    }
}
