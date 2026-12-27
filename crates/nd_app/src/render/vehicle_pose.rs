//! [r31-vehicles] (PT31-4) How a vehicle on the road is posed through a
//! turn: a bicycle (Ackermann) model drawn from the sim's path.
//!
//! The sim moves each car's nose along its lanes (`Car::pose_on`);
//! the body used to be drawn half a length behind that point along the
//! path's tangent there, so it turned about its own middle and slid around
//! corners. Here the front axle runs along the path and the rear axle
//! follows it the way a real one does: it can only roll along the body, so
//! each step it is dragged toward the front axle (a tractrix). The back of
//! the car swings in through a turn, the front wheels steer by the angle
//! between the path and the body, and an articulated lorry's trailer
//! follows its kingpin the same way (off-tracking: it cuts inside the
//! tractor's path). Drawing only: the sim's positions and timing are not
//! touched, and on a straight road the body stands exactly where it did.
//!
//! [r47-small] A body follows the way its vehicle has really driven (`Way`),
//! never the straight line from one frame to the next: with the game running
//! fast a car goes around a corner between two frames, and along that line
//! the whole city skidded across the streets and drove on tail first. What is
//! drawn depends on the way alone, and not on how many frames show it.

use bevy::math::Vec2;
use nd_procgen::vehicles::Gear;

/// The most the front wheels turn (rad): about a real car's lock.
pub(super) const MAX_STEER: f32 = 0.65;
/// [r45-cars] The most they are drawn turned: swung further, a wheel stood
/// out of its arch by half a tire.
pub(super) const LOCK: f32 = 0.5;
/// The most a trailer folds against its tractor (rad) before it is held.
pub(super) const MAX_HITCH: f32 = 1.3;
/// A nose that moves further than this at once jumped (a load, a move to a
/// bay): the pose starts again, straight.
const JUMP: f32 = 40.0;
/// The longest drag step (m): a tractrix taken in one long step cuts the
/// corner.
const STEP: f32 = 0.5;
/// [r47-small] The way through a bend is followed in pieces that turn by no more
/// than this (rad).
const FINE: f32 = 0.14;
/// [r47-small] How much of the way behind it a body still shows, in lengths from
/// an axle to the one that follows it (e^-4 of a turn is left).
const REMEMBERS: f32 = 4.0;
/// [r47-small] Seconds from one moment of a way to the next (the simulation's
/// `traffic_seconds_per_tick` over its `traffic_substeps`).
const MOMENT: f32 = 0.5;
/// [r45-apart] Moved to the side (over to the curb, out of a siren's way) a
/// vehicle goes nose first: how long its back takes to come after it (seconds of
/// the game, the time to close ~63% of the gap).
const COMES_AFTER: f32 = 0.8;
/// [r33-fixes] (r31 review (t)) How fast a bike's lean settles to the turn
/// (s, the time to close ~63% of the gap): per time, not per frame, so it
/// leans as fast at 30 fps as at 144. 0.075 s is the old fifth a frame at
/// 60 fps.
pub(super) const LEAN_TAU: f32 = 0.075;

/// [r47-small] The way a vehicle has driven lately, counted in the moments the
/// simulation wrote down (`Car::way`): `behind` of them before its last step
/// `step`, `legs` in it. `at` tells where its nose was at each and which way it
/// faced; the picture is at `now`.
pub(crate) struct Way<F: Fn(f32) -> (Vec2, f32)> {
    pub(crate) step: u64,
    pub(crate) behind: f32,
    pub(crate) legs: f32,
    pub(crate) now: f32,
    pub(crate) at: F,
}

/// [r47-small] What follows it: its running gear, how far its middle is behind its
/// nose (m), how fast it goes (m/s), and whether it leans (two wheels).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rig {
    pub(crate) gear: Gear,
    pub(crate) nose: f32,
    pub(crate) v: f32,
    pub(crate) bike: bool,
}

/// One vehicle's following state and what it was drawn with.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Follow {
    /// Where on its way it was drawn: in which step, how far into it, and how
    /// long that step was.
    step: u64,
    now: f32,
    legs: f32,
    /// Its nose there, and which way it faced.
    pub(super) nose: Vec2,
    pub(super) facing: f32,
    /// Front axle and rear axle (world xz), the trailer's axle.
    front: Vec2,
    rear: Vec2,
    trailer: Option<Vec2>,
    /// How far (rad) it and its trailer are still turned because its nose was moved
    /// to the side and the back is yet to come.
    askew: [f32; 2],
    /// Which way the front axle last moved (rad): the way its wheels point.
    motion: f32,
    /// The body's heading and middle as drawn, the front wheels' angle
    /// (+: turning toward the body's left, the heading increasing), the
    /// trailer's heading against the body, and a bike's lean (rad, + into
    /// a left turn).
    pub(crate) heading: f32,
    pub(crate) centre: Vec2,
    pub(crate) steer: f32,
    pub(crate) hitch: f32,
    pub(crate) lean: f32,
}

fn dir(h: f32) -> Vec2 {
    Vec2::new(h.cos(), h.sin())
}

pub(super) fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    let a = (a + std::f32::consts::PI).rem_euclid(t) - std::f32::consts::PI;
    if a.is_finite() { a } else { 0.0 }
}

/// Drag a trailing axle at `back` toward a leading point moving from `from`
/// to `to`, `len` behind it: in short steps, each pulling the trailing axle
/// along the line to the leading point (it can only roll along its body).
pub(super) fn drag(back: Vec2, from: Vec2, to: Vec2, len: f32) -> Vec2 {
    let d = from.distance(to);
    let n = ((d / STEP).ceil() as usize).clamp(1, 96);
    let mut b = back;
    for k in 1..=n {
        let p = from.lerp(to, k as f32 / n as f32);
        let v = p - b;
        let l = v.length();
        b = if l > 1e-4 { p - v / l * len } else { p - (to - from).normalize_or(Vec2::X) * len };
    }
    b
}

/// [r33-fixes] (r31 review (t)) A rear axle when reversing: it can still
/// only roll along the body, so as the front axle backs from `from` to
/// `to` the rear axle moves along the body's own line (toward its back),
/// by just as much as keeps it `len` from the front. (`drag` pulls it
/// along the line to the front axle's new place: right when that axle
/// leads, but backing up it slewed the rear sideways the wrong way.)
pub(super) fn push_back(back: Vec2, from: Vec2, to: Vec2, len: f32) -> Vec2 {
    let d = from.distance(to);
    let n = ((d / STEP).ceil() as usize).clamp(1, 96);
    let mut b = back;
    let mut prev = from;
    for k in 1..=n {
        let p = from.lerp(to, k as f32 / n as f32);
        let u = (prev - b).normalize_or(Vec2::X);
        let q = p - b;
        let qu = q.dot(u);
        let disc = qu * qu - q.length_squared() + len * len;
        b = if disc >= 0.0 {
            // The root nearest no move at all.
            let r = disc.sqrt();
            let s = if (qu - r).abs() <= (qu + r).abs() { qu - r } else { qu + r };
            b + u * s
        } else {
            let l = q.length();
            if l > 1e-4 { p - q / l * len } else { b }
        };
        prev = p;
    }
    b
}

/// The trailing axle held within `max` of `heading` behind `lead`.
fn hold(lead: Vec2, back: Vec2, heading: f32, len: f32, max: f32) -> (Vec2, f32) {
    let h = angle(lead - back).unwrap_or(heading);
    let rel = wrap(heading - h);
    if rel.abs() <= max {
        return (lead - dir(h) * len, h);
    }
    let h = wrap(heading - rel.clamp(-max, max));
    (lead - dir(h) * len, h)
}

/// Which way `v` points, if it has a length.
fn angle(v: Vec2) -> Option<f32> {
    (v.length_squared() > 1e-8).then(|| v.y.atan2(v.x))
}

impl Follow {
    /// Straight behind its nose at `nose`, facing `facing`.
    pub(super) fn straight(nose: Vec2, facing: f32, rig: &Rig) -> Follow {
        let ahead = dir(facing);
        let centre = nose - ahead * rig.nose;
        let trailer = rig.gear.joint.map(|j| centre + ahead * j.axle);
        Follow { nose, facing, front: centre + ahead * rig.gear.front, rear: centre + ahead * rig.gear.rear, trailer, motion: facing, heading: facing, centre, ..Follow::default() }
    }

    /// Its nose has gone on to `nose`, facing `facing` there, in `secs` seconds
    /// of the game.
    fn gone_on(&self, nose: Vec2, facing: f32, secs: f32, rig: &Rig) -> Follow {
        let gear = &rig.gear;
        let wb = gear.wheelbase();
        let went = nose - self.nose;
        if went.length() > JUMP || !(self.front + self.rear).is_finite() {
            return Follow::straight(nose, facing, rig);
        }
        // A vehicle rolls the way it faces, on or back; what else the simulation
        // has moved it is to the side (more to the side than it could steer: all of
        // it): its nose first, and its back comes after it. (Only dragged after its
        // nose it stood across the curb at up to 50 degrees, or across the lane it
        // had changed to in a standing queue, for as long as it did not roll.)
        let along = dir(self.facing + wrap(facing - self.facing) * 0.5);
        let roll = Some(went.dot(along)).filter(|r| r.abs() > 0.7 * went.length()).unwrap_or(0.0);
        let to_the_side = went - along * roll;
        let from = self.front + to_the_side;
        let shifted = to_the_side.length_squared() > 1e-6 || self.askew != [0.0; 2];
        let comes = if shifted { 1.0 - (-secs / COMES_AFTER).exp() } else { 0.0 };
        let turned = |lead: Vec2, back: Vec2, was: f32, askew: f32| {
            if !shifted {
                return (was, 0.0);
            }
            let h = angle(lead - back).unwrap_or(was);
            let askew = askew + wrap(h - was);
            (h - askew * comes, askew * (1.0 - comes))
        };
        let (h, askew) = turned(from, self.rear, self.heading, self.askew[0]);
        let rear = from - dir(h) * wb;
        let front = nose - dir(facing) * (rig.nose - gear.front);
        let backing = roll < 0.0;
        // The front wheels point the way the front axle rolls (backward when
        // reversing); standing, they stay as they were.
        let rolled = angle(if backing { from - front } else { front - from }).filter(|_| roll.abs() > 2e-3);
        let motion = rolled.map_or(wrap(self.motion + wrap(facing - self.facing)), |m| wrap(facing + wrap(m - facing).clamp(-MAX_STEER, MAX_STEER)));
        let rear = if backing { push_back(rear, from, front, wb) } else { drag(rear, from, front, wb) };
        let (rear, heading) = hold(front, rear, motion, wb, MAX_STEER);
        // The body's middle from its rear axle.
        let centre = rear - dir(heading) * gear.rear;
        // What it rolls brings its back in as well.
        let rolls_in = |len: f32| if shifted { (-roll.abs() / len).exp() } else { 0.0 };
        let mut askew = [askew * rolls_in(wb), 0.0];
        let (mut trailer, mut hitch) = (None, 0.0);
        if let Some((j, t)) = gear.joint.zip(self.trailer) {
            let len = (j.pivot - j.axle).max(0.5);
            let king_then = from + dir(h) * (j.pivot - gear.front);
            let (th, left) = turned(king_then, t, self.heading + self.hitch, self.askew[1]);
            let king = centre + dir(heading) * j.pivot;
            let t = drag(king_then - dir(th) * len, king_then, king, len);
            let (t, th) = hold(king, t, heading, len, MAX_HITCH);
            (trailer, hitch, askew[1]) = (Some(t), wrap(th - heading), left * rolls_in(len));
        }
        Follow { nose, facing, front, rear, trailer, askew, motion, heading, centre, steer: wrap(motion - heading), hitch, ..*self }
    }

    /// Pose a vehicle on its way: on from how it was drawn `last`, or, seen for the
    /// first time or after more of its way than is known, from as far back as its
    /// body remembers. `dt`: seconds since `last` was drawn (a bike's lean eases by
    /// time).
    pub(crate) fn along<F: Fn(f32) -> (Vec2, f32)>(last: Option<&Follow>, way: &Way<F>, rig: &Rig, dt: f32) -> Follow {
        // Where on this way was it drawn last? In this step, in the one before, or
        // it has stood since where the way begins.
        let known = last.and_then(|l| {
            let there = match way.step.wrapping_sub(l.step) {
                0 => l.now,
                1 => l.now - l.legs,
                _ => -way.behind,
            };
            let there = there.max(-way.behind);
            (there <= way.now && (way.at)(there).0.distance(l.nose) < 0.3).then_some((there, l))
        });
        let mut body = Follow::from_the_way(known, way, rig);
        // A bike leans into the turn: tan(lean) = v^2 k / g, the path's
        // curvature k from the steering angle; eased, so a jerky tick does
        // not flick the rider.
        if rig.bike {
            let k = body.steer.tan() / rig.gear.wheelbase();
            let want = (rig.v * rig.v * k / 9.81).atan().clamp(-0.6, 0.6);
            let was = last.map_or(0.0, |l| l.lean);
            body.lean = was + (want - was) * (1.0 - (-dt.max(0.0) / LEAN_TAU).exp());
        }
        Follow { step: way.step, now: way.now, legs: way.legs, ..body }
    }

    /// Its body where the way is now: on from `known` (how far along it was drawn,
    /// and how), or from as far back as it remembers.
    fn from_the_way<F: Fn(f32) -> (Vec2, f32)>(known: Option<(f32, &Follow)>, way: &Way<F>, rig: &Rig) -> Follow {
        let (nose, facing) = (way.at)(way.now);
        let ahead = dir(facing);
        let begins = known.map_or(-way.behind, |k| k.0);
        let reach = REMEMBERS * rig.gear.joint.map_or(0.0, |j| j.pivot - j.axle).max(rig.gear.wheelbase());
        let (mut x, mut p, mut h) = (way.now, nose, facing);
        let (mut gone, mut straight) = (0.0, true);
        while x > begins && gone < reach {
            x = ((x - 1e-3).ceil() - 1.0).max(begins);
            let (q, i) = (way.at)(x);
            straight &= wrap(i - facing).abs() < 0.004 && (q - nose).perp_dot(ahead).abs() < 0.02;
            gone += p.distance(q);
            (p, h) = (q, i);
        }
        let last = known.filter(|k| x <= k.0).map(|k| k.1);
        // A straight road, as nearly always.
        if straight && last.is_none_or(|l| l.lies_straight(facing)) {
            return Follow::straight(nose, facing, rig);
        }
        // Moment by moment, and those in a bend in pieces.
        let mut body = last.copied().unwrap_or_else(|| Follow::straight(p, h, rig));
        while x < way.now {
            let to = ((x + 1e-3).floor() + 1.0).min(way.now);
            let (q, i) = if to < way.now { (way.at)(to) } else { (nose, facing) };
            // (A bend's chord leaves the way it begins by half of what it turns.)
            let across = (q - p).perp_dot(dir(h)).abs() / p.distance(q).max(0.2);
            let n = (wrap(i - h).abs().max(2.0 * across) / FINE).ceil().clamp(1.0, 24.0);
            for k in 1..=n as usize {
                let (nose, facing) = if k as f32 == n { (q, i) } else { (way.at)(x + (to - x) * k as f32 / n) };
                body = body.gone_on(nose, facing, (to - x) / n * MOMENT, rig);
            }
            (x, p, h) = (to, q, i);
        }
        body
    }

    /// As it lies, but setting out on another way (step 0 of it).
    pub(super) fn starts_anew(self) -> Follow {
        Follow { step: 0, now: 0.0, ..self }
    }

    /// Does all of it point the way of a road that leads toward `facing`?
    fn lies_straight(&self, facing: f32) -> bool {
        let same = |h: f32| wrap(h - facing).abs() < 0.002;
        same(self.facing) && same(self.heading) && self.hitch.abs() < 0.002 && self.askew.iter().all(|a| a.abs() < 0.002)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_procgen::vehicles::Joint;
    use std::f32::consts::{FRAC_PI_2, PI};

    fn car() -> Rig {
        Rig { gear: Gear { front: 1.4, rear: -1.3, ..Gear::default() }, nose: 2.25, v: 8.0, bike: false }
    }

    fn truck() -> Rig {
        Rig { gear: Gear { front: 7.5, rear: 3.5, joint: Some(Joint { pivot: 3.8, axle: -6.0 }), ..Gear::default() }, nose: 8.2, v: 8.0, bike: false }
    }

    fn motorbike() -> Rig {
        Rig { gear: Gear { front: 0.7, rear: -0.7, ..Gear::default() }, nose: 1.0, v: 12.0, bike: true }
    }

    /// A road of straight pieces and bends, (length, radius: 0 = straight, + = to
    /// the left), from (0, 0) heading +x: its place and direction `s` meters on.
    fn road(pieces: &[(f32, f32)], s: f32) -> (Vec2, f32) {
        let (mut p, mut h, mut left) = (Vec2::ZERO, 0.0, s);
        for (k, &(len, r)) in pieces.iter().enumerate() {
            let last = k + 1 == pieces.len();
            let go = if k == 0 && s < 0.0 { s } else if last { left } else { left.min(len) };
            if r == 0.0 {
                p += dir(h) * go;
            } else {
                let c = p + dir(h + FRAC_PI_2) * r;
                h += go / r;
                p = c - dir(h + FRAC_PI_2) * r;
            }
            left -= go;
            if left <= 0.0 {
                break;
            }
        }
        (p, wrap(h))
    }

    /// Everything drawn of a vehicle driving along `at` (seconds -> nose and
    /// direction) as the game shows it: the simulation writes down eight moments a
    /// step, a frame shows `per_frame` seconds of it. With the second of each frame.
    fn film(rig: &Rig, seconds: f32, per_frame: f32, at: impl Fn(f32) -> (Vec2, f32)) -> Vec<(f32, Follow)> {
        let step_long = 8.0 * MOMENT;
        let mut out: Vec<(f32, Follow)> = Vec::new();
        for k in 0..=(seconds / per_frame) as usize {
            let t = k as f32 * per_frame;
            let step = (t / step_long).floor();
            let way = Way { step: step as u64, behind: (step * 8.0).min(16.0), legs: 8.0, now: (t - step * step_long) / MOMENT, at: |x| at(step * step_long + x * MOMENT) };
            let drawn = Follow::along(out.last().map(|l| &l.1), &way, rig, 1.0 / 60.0);
            out.push((t, drawn));
        }
        out
    }

    /// Around a quarter circle of radius `r` at 8 m/s, five meters in every frame's
    /// worth of `per_frame` seconds.
    fn around(rig: &Rig, r: f32, per_frame: f32) -> Vec<Follow> {
        let way = [(24.0, 0.0), (r * FRAC_PI_2, r), (40.0, 0.0)];
        let long = (24.0 + r * FRAC_PI_2 + 40.0) / 8.0;
        film(rig, long, per_frame, |t| road(&way, t * 8.0)).into_iter().map(|f| f.1).collect()
    }

    #[test]
    fn straight_road_poses_as_before() {
        for rig in [car(), truck()] {
            for (_, f) in film(&rig, 20.0, 0.3, |t| (Vec2::new(t * 10.0, 3.0), 0.0)) {
                let c = f.nose - Vec2::X * rig.nose;
                assert!(f.centre.distance(c) < 1e-3 && f.heading.abs() < 1e-4 && f.steer.abs() < 1e-4 && f.hitch.abs() < 1e-4, "{f:?}");
            }
        }
    }

    #[test]
    fn the_back_swings_in_and_the_wheels_steer_through_a_turn() {
        let rig = car();
        let poses = around(&rig, 10.0, 0.04);
        // Mid-turn: the body lags the path (heading below the tangent),
        // the wheels turn left (+), and the middle is inside the arc.
        let mid = poses.iter().max_by(|a, b| a.steer.total_cmp(&b.steer)).unwrap();
        // Steady on a circle: sin(steer) = wheelbase / the front axle's radius.
        let want = (rig.gear.wheelbase() / (100.0f32 + (rig.nose - rig.gear.front).powi(2)).sqrt()).asin();
        assert!((want * 0.95..want * 1.3).contains(&mid.steer), "steer {} want ~{want}", mid.steer);
        // Out of the turn it straightens up.
        let end = poses.last().unwrap();
        assert!((end.heading - FRAC_PI_2).abs() < 0.02 && end.steer.abs() < 0.02, "{end:?}");
        // The rear axle cut inside the circle the front axle drove.
        let c = Vec2::new(24.0, 10.0);
        let inside = |of: fn(&Follow) -> Vec2| poses.iter().map(|p| of(p).distance(c)).fold(f32::MAX, f32::min);
        assert!(inside(|p| p.rear) < inside(|p| p.front) - 0.2, "rear stayed at {}", inside(|p| p.rear));
    }

    /// [r47-small] Harvey: "all the cars and trucks were flipping around and
    /// skidding, and looked like they were moving sideways". Around the blocks of a
    /// city, back at the end of a street and over to the next lane every vehicle faces
    /// the way it drives, and lies the same at any speed of the game and any frame rate.
    #[test]
    fn a_body_follows_the_way_it_drives_at_any_speed_and_frame_rate() {
        let blocks = [(30.0, 0.0), (6.0 * FRAC_PI_2, 6.0), (12.0, 0.0), (7.0 * FRAC_PI_2, -7.0), (50.0, 0.0), (5.0 * PI, 5.0), (20.0, 0.0), (6.0 * FRAC_PI_2, 6.0), (6.0 * FRAC_PI_2, -6.0), (400.0, 0.0)];
        for (name, rig) in [("a car", car()), ("a truck", truck()), ("a motorbike", motorbike())] {
            // (A truck's streets are twice as wide.)
            let wide = if rig.gear.joint.is_some() { 2.0 } else { 1.0 };
            let blocks = blocks.map(|(len, r)| (len * wide, r * wide));
            let seen = |per_frame: f32| film(&rig, 60.0, per_frame, |t| road(&blocks, t * 7.0));
            let slow = seen(1.0 / 240.0);
            // 16, 64, 240 and 1024 seconds of the city in one of ours, at 60 and at 25 frames.
            for per_frame in [16.0 / 60.0, 16.0 / 25.0, 64.0 / 60.0, 64.0 / 25.0, 240.0 / 60.0, 240.0 / 25.0, 1024.0 / 60.0] {
                for (t, f) in seen(per_frame) {
                    let off = wrap(f.heading - f.facing).abs();
                    assert!(off < 2.0 * MAX_STEER, "{name}, {per_frame:.2} s a frame, at {t:.1} s: drawn {:.0} degrees off the way it drives", off.to_degrees());
                    let same = &slow[((t * 240.0).round() as usize).min(slow.len() - 1)].1;
                    let (turned, moved) = (wrap(f.heading - same.heading).abs(), f.centre.distance(same.centre));
                    assert!(turned < 0.1 && moved < 0.35, "{name}, {per_frame:.2} s a frame, at {t:.1} s: {:.0} degrees and {moved:.2} m off how it lies in slow motion", turned.to_degrees());
                }
            }
        }
    }

    /// [r45-apart] Its nose is moved over to the curb and stops: a moment later the
    /// whole vehicle stands along the curb, a trailer too, and it stays there.
    #[test]
    fn one_that_pulled_in_stands_along_the_curb() {
        for (name, rig) in [("a car", car()), ("a truck", truck())] {
            // Two meters over in the last half second of its way.
            let at = |t: f32| if t < 6.0 { (Vec2::new(t * 6.0, 0.0), 0.0) } else { (Vec2::new(36.0, 2.1 * ((t - 6.0) / 0.5).min(1.0)), 0.0) };
            for per_frame in [0.05, 0.7] {
                let poses = film(&rig, 16.0, per_frame, at);
                let most = poses.iter().map(|p| p.1.heading).fold(0.0, f32::max);
                assert!(per_frame > 0.1 || most > 0.15 && most < 0.6, "{name} turns in with its nose first: {most:.2}");
                let f = poses.last().unwrap().1;
                assert!(f.heading.abs() < 0.02 && f.hitch.abs() < 0.02 && f.steer.abs() < 0.02, "{name} stands along the curb: {f:?}");
                assert!(f.centre.distance(Vec2::new(36.0 - rig.nose, 2.1)) < 0.05, "{name} is where the simulation has it: {:?}", f.centre);
                assert!(f.trailer.is_none_or(|t| (t.y - 2.1).abs() < 0.2), "its trailer too: {:?}", f.trailer);
            }
        }
    }

    /// [r47-small] Edging over to the next lane in a queue that stands, one is never
    /// turned across the street, and stands along its new lane in the end.
    #[test]
    fn one_that_edges_over_while_it_stands_is_not_turned_across_the_street() {
        let over = |t: f32| 1.75 * (1.0 - (PI * (t / 10.0).min(1.0)).cos());
        let slope = |t: f32| if t < 10.0 { (3.5 * 0.5 * PI / 8.0 * (PI * t / 10.0).sin()).atan() } else { 0.0 };
        for rig in [car(), truck()] {
            let poses = film(&rig, 16.0, 0.27, |t| (Vec2::new(0.0, over(t)), slope(t)));
            let most = poses.iter().map(|p| p.1.heading.abs()).fold(0.0, f32::max);
            assert!(most < slope(5.0), "turned by {:.0} degrees", most.to_degrees());
            let end = poses.last().unwrap().1;
            assert!(end.heading.abs() < 0.03 && (end.centre.y - 3.5).abs() < 0.1, "{end:?}");
        }
    }

    #[test]
    fn a_trailer_follows_its_kingpin_and_cuts_inside() {
        let poses = around(&truck(), 15.0, 0.05);
        // Turning left, the trailer lags to the right of the tractor.
        let most = poses.iter().map(|p| -p.hitch).fold(0.0f32, f32::max);
        assert!(most > 0.2 && most <= MAX_HITCH, "hitch {most}");
        // Straight again after the turn.
        let end = poses.last().unwrap();
        assert!(end.hitch.abs() < 0.08, "{end:?}");
        // The trailer's axle ran inside the tractor's.
        let c = Vec2::new(24.0, 15.0);
        let t_in = poses.iter().filter_map(|p| p.trailer).map(|t| t.distance(c)).fold(f32::MAX, f32::min);
        let r_in = poses.iter().map(|p| p.rear.distance(c)).fold(f32::MAX, f32::min);
        assert!(t_in < r_in - 0.5, "trailer {t_in} tractor {r_in}");
    }

    #[test]
    fn a_jump_starts_straight_and_a_hairpin_is_held_at_full_lock() {
        let rig = car();
        let a = Follow::straight(Vec2::ZERO, 0.0, &rig);
        let b = a.gone_on(Vec2::new(100.0, 0.0), 1.0, 0.5, &rig);
        assert!((b.heading - 1.0).abs() < 1e-5 && b.steer == 0.0);
        // The path turns back on itself in one step: held at the lock.
        let c = a.gone_on(Vec2::new(0.2, 0.0), 3.0, 0.5, &rig);
        assert!(c.steer.abs() <= MAX_STEER + 1e-4, "{c:?}");
    }

    /// [r33-fixes] (r31 review (t)) A bike leans into the turn, and as far at 30
    /// frames a second as at 144: by time.
    #[test]
    fn a_bike_leans_into_the_turn_by_time_not_frames() {
        let bend = [(1.0, 0.0), (400.0, 15.0)];
        let lean_after = |fps: f32| {
            let (mut last, n): (Option<Follow>, usize) = (None, fps as usize);
            for k in 0..=n {
                let way = Way { step: 0, behind: 0.0, legs: 8.0, now: k as f32 / fps / MOMENT, at: |x| road(&bend, x * MOMENT * 12.0) };
                last = Some(Follow::along(last.as_ref(), &way, &motorbike(), 1.0 / fps));
            }
            last.unwrap().lean
        };
        let (slow, fast) = (lean_after(30.0), lean_after(144.0));
        // tan(lean) = v^2 / (g r) = 144 / 147: about 44 degrees, held at 0.6.
        assert!(slow > 0.4 && slow <= 0.6 && (slow - fast).abs() < 0.05, "30 fps {slow} vs 144 fps {fast}");
    }

    /// [r33-fixes] (r31 review (t)) Backing around a corner a car goes tail first
    /// and still faces the other way: its rear axle rolls back along the body's own
    /// line. [r47-small] And it drives on nose first after it.
    #[test]
    fn reversing_rolls_the_rear_axle_along_the_body() {
        let rig = car();
        let corner = [(40.0, 0.0), (9.0 * FRAC_PI_2, 9.0), (60.0, 0.0)];
        // Back at 2 m/s for ten seconds from two meters after the corner, then on again.
        let s = |t: f32| 56.0 - 2.0 * t.min(10.0) + 6.0 * (t - 10.0).max(0.0);
        let poses = film(&rig, 20.0, 0.1, |t| road(&corner, s(t)));
        for w in poses.windows(2) {
            let ((t, a), (_, b)) = (w[0], w[1]);
            assert!(wrap(b.heading - b.facing).abs() < 2.0 * MAX_STEER, "at {t:.1} s: {b:?}");
            let (body, went) = ((a.front - a.rear).normalize(), b.rear - a.rear);
            if t < 9.8 && went.length() > 1e-3 && b.steer.abs() < MAX_STEER - 0.01 {
                assert!(went.normalize().dot(body) < -0.98, "at {t:.1} s its rear slid sideways: {went:?} against {body:?}");
            }
        }
    }

    /// [r47-small] The same in a town where people really drive: nobody is drawn
    /// sideways or tail first at any speed of the game.
    #[test]
    fn nobody_in_a_town_is_drawn_driving_sideways() {
        use nd_minds::{HybridMind, MockBackend};
        let mut w = nd_sim::World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let mut minds = HybridMind::new(Box::new(MockBackend::default()));
        while w.traffic.cars.len() < 60 {
            w.tick(&mut minds);
        }
        let pal = nd_procgen::Palette::default();
        let mut gears = std::collections::HashMap::new();
        for speed in [4.0, 16.0, 64.0, 256.0] {
            let (mut drawn, mut acc, mut seen) = (std::collections::HashMap::<nd_sim::CarId, Follow>::new(), 0.0f32, 0u32);
            for _ in 0..240 {
                acc += speed / 30.0 / 4.0;
                while acc >= 1.0 {
                    w.tick(&mut minds);
                    acc -= 1.0;
                }
                for (id, c) in w.traffic.cars.iter().filter(|(_, c)| !c.bay && !c.out_of_sight() && !c.in_stunt()) {
                    let key = nd_procgen::vehicles::variant_key(&c.model);
                    let gear = *gears.entry(key).or_insert_with(|| nd_procgen::vehicles::vehicle_mesh_with(&key, &pal).gear);
                    let (behind, legs) = c.way();
                    let way = Way { step: w.traffic.steps, behind, legs, now: acc * legs, at: |x| c.pose_on(x) };
                    let last = drawn.get(&id).copied();
                    let f = Follow::along(last.as_ref(), &way, &Rig { gear, nose: c.length() * 0.5, v: c.v, bike: false }, 1.0 / 30.0);
                    let off = wrap(f.heading - f.facing).abs().to_degrees();
                    assert!(off < 75.0, "{speed}x: {:?} at {:?} is drawn {off:.0} degrees off the way it drives", c.model.body, f.centre);
                    // Slow enough to see it roll: the way it faces.
                    if let Some(l) = last.filter(|l| (0.3..2.0).contains(&l.centre.distance(f.centre))) {
                        seen += 1;
                        assert!((f.centre - l.centre).dot(dir(f.heading)) > -0.3, "{speed}x: {:?} at {:?} rolls backward: {l:?} -> {f:?}", c.model.body, f.centre);
                    }
                    drawn.insert(id, f);
                }
                drawn.retain(|id, _| w.traffic.cars.contains_key(*id));
            }
            assert!(speed > 100.0 || seen > 100, "{speed}x: only {seen} seen rolling");
        }
    }
}
