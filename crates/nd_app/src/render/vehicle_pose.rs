//! [r31-vehicles] (PT31-4) How a vehicle on the road is posed through a
//! turn: a bicycle (Ackermann) model drawn from the sim's path.
//!
//! The sim moves each car's front point along its lanes (`Car::pose_at`);
//! the body used to be drawn half a length behind that point along the
//! path's tangent there, so it turned about its own middle and slid round
//! corners. Here the front axle runs along the path and the rear axle
//! follows it the way a real one does: it can only roll along the body, so
//! each step it is dragged toward the front axle (a tractrix). The back of
//! the car swings in through a turn, the front wheels steer by the angle
//! between the path and the body, and an articulated lorry's trailer
//! follows its kingpin the same way (off-tracking: it cuts inside the
//! tractor's path). Drawing only: the sim's positions and timing are not
//! touched, and on a straight road the body stands exactly where it did.

use bevy::math::Vec2;
use nd_procgen::vehicles::Gear;

/// The most the front wheels turn (rad): about a real car's lock.
pub(super) const MAX_STEER: f32 = 0.65;
/// [r45-cars] The most they are drawn turned: swung further, a wheel stood
/// out of its arch by half a tire.
pub(super) const LOCK: f32 = 0.5;
/// The most a trailer folds against its tractor (rad) before it is held.
pub(super) const MAX_HITCH: f32 = 1.3;
/// A front axle that moves further than this in one frame jumped (a load,
/// a move to a bay): the pose starts again, straight. A lorry at 64x
/// covers about 20 m a frame and is still followed.
const JUMP: f32 = 40.0;
/// The longest drag step (m): a fast-forwarded car moves several metres a
/// frame, and a tractrix taken in one long step cuts the corner.
const STEP: f32 = 0.5;
/// [r33-fixes] (r31 review (t)) How fast a bike's lean settles to the turn
/// (s, the time to close ~63% of the gap): per time, not per frame, so it
/// leans as fast at 30 fps as at 144. 0.075 s is the old fifth a frame at
/// 60 fps.
pub(super) const LEAN_TAU: f32 = 0.075;
/// [r45-apart] How long one that has pulled in takes to come to stand along the
/// curb (seconds of the game, the time to close ~63% of the gap).
const CURB_TAU: f32 = 0.8;

/// One vehicle's following state and what it was drawn with.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Follow {
    /// Front axle and rear axle (world xz), the trailer's axle.
    front: Vec2,
    rear: Vec2,
    trailer: Option<Vec2>,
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
    let v = lead - back;
    let h = if v.length_squared() > 1e-8 { v.y.atan2(v.x) } else { heading };
    let rel = wrap(heading - h);
    if rel.abs() <= max {
        return (lead - dir(h) * len, h);
    }
    let h = wrap(heading - rel.clamp(-max, max));
    (lead - dir(h) * len, h)
}

impl Follow {
    /// Pose a vehicle whose body middle the sim would draw at `centre`
    /// facing `heading` (the path's tangent at its front): carry on from
    /// `last` (or start straight), with `gear` its running gear and `v` its
    /// speed (m/s, for a bike's lean). `bike`: two wheels, so it leans.
    /// `dt`: seconds since `last` was drawn (the lean eases by time).
    pub(crate) fn step(last: Option<&Follow>, centre: Vec2, heading: f32, gear: &Gear, v: f32, bike: bool, dt: f32) -> Follow {
        let wb = gear.wheelbase();
        let front = centre + dir(heading) * gear.front;
        let fresh = || {
            let rear = front - dir(heading) * wb;
            let trailer = gear.joint.map(|j| centre + dir(heading) * j.axle);
            Follow { front, rear, trailer, motion: heading, heading, centre, steer: 0.0, hitch: 0.0, lean: 0.0 }
        };
        let Some(last) = last.filter(|l| l.front.distance(front) < JUMP && l.front.is_finite() && l.rear.is_finite()) else { return fresh() };
        // The front wheels point the way the front axle moves (backward
        // when reversing); standing, they stay as they were.
        let moved = front - last.front;
        let backing = moved.length_squared() > 1e-4 && wrap(moved.y.atan2(moved.x) - last.heading).abs() > std::f32::consts::FRAC_PI_2;
        let motion = if moved.length_squared() > 1e-4 {
            let m = moved.y.atan2(moved.x);
            if backing { wrap(m + std::f32::consts::PI) } else { m }
        } else {
            last.motion
        };
        let rear = if backing { push_back(last.rear, last.front, front, wb) } else { drag(last.rear, last.front, front, wb) };
        let (rear, hb) = hold(front, rear, motion, wb, MAX_STEER);
        // The body's middle from its rear axle.
        let mid = rear - dir(hb) * gear.rear;
        let steer = wrap(motion - hb);
        let (trailer, hitch) = match (gear.joint, last.trailer) {
            (Some(j), Some(t)) => {
                let len = (j.pivot - j.axle).max(0.5);
                let king_then = last.centre + dir(last.heading) * j.pivot;
                let king = mid + dir(hb) * j.pivot;
                let t = drag(t, king_then, king, len);
                let (t, ht) = hold(king, t, hb, len, MAX_HITCH);
                (Some(t), wrap(ht - hb))
            }
            (Some(j), None) => (Some(mid + dir(hb) * j.axle), 0.0),
            _ => (None, 0.0),
        };
        // A bike leans into the turn: tan(lean) = v^2 k / g, the path's
        // curvature k from the steering angle; eased, so a jerky tick does
        // not flick the rider.
        let lean = if bike {
            let k = steer.tan() / wb;
            let want = (v * v * k / 9.81).atan().clamp(-0.6, 0.6);
            last.lean + (want - last.lean) * (1.0 - (-dt.max(0.0) / LEAN_TAU).exp())
        } else {
            0.0
        };
        Follow { front, rear, trailer, motion, heading: hb, centre: mid, steer, hitch, lean }
    }

    /// [r45-apart] It stands at the curb since `secs` more: its back comes in
    /// after its nose until it stands along the curb, facing `heading`. (Its
    /// front axle moves over to the curb and stops there; only dragged behind
    /// that, a car stood across the curb at up to 50 degrees for as long as it
    /// stayed, with its tail in the lane, and a truck's trailer beside it.)
    pub(crate) fn settle(&mut self, heading: f32, gear: &Gear, secs: f32) {
        let k = 1.0 - (-secs.max(0.0) / CURB_TAU).exp();
        let turned = |h: f32| wrap(h + wrap(heading - h) * k);
        (self.motion, self.heading) = (turned(self.motion), turned(self.heading));
        (self.steer, self.hitch) = (wrap(self.motion - self.heading), self.hitch * (1.0 - k));
        // Around its front axle, which stays where it is.
        let along = dir(self.heading);
        self.rear = self.front - along * gear.wheelbase();
        self.centre = self.rear - along * gear.rear;
        if let Some(j) = gear.joint {
            let king = self.centre + along * j.pivot;
            self.trailer = Some(king - dir(self.heading + self.hitch) * (j.pivot - j.axle).max(0.5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_procgen::vehicles::Joint;

    fn car() -> Gear {
        Gear { front: 1.4, rear: -1.3, ..Gear::default() }
    }

    /// Drive the front of the path round a quarter circle of radius `r`
    /// (centre (0, r), from (0, 0) heading +x), in steps of `ds`, and
    /// return every pose.
    fn round(gear: &Gear, r: f32, ds: f32, lead_in: f32) -> Vec<Follow> {
        let mut out: Vec<Follow> = Vec::new();
        let arc = r * std::f32::consts::FRAC_PI_2;
        let steps = ((arc + 20.0 + lead_in) / ds).ceil() as usize;
        let ds = (arc + 20.0 + lead_in) / steps as f32;
        for k in 0..=steps {
            let s = -lead_in + k as f32 * ds;
            let (p, h) = if s < 0.0 {
                (Vec2::new(s, 0.0), 0.0)
            } else if s < arc {
                let a = s / r;
                (Vec2::new(r * a.sin(), r - r * a.cos()), a)
            } else {
                (Vec2::new(r, r + (s - arc)), std::f32::consts::FRAC_PI_2)
            };
            out.push(Follow::step(out.last(), p, h, gear, 8.0, false, 1.0 / 60.0));
        }
        out
    }

    #[test]
    fn straight_road_poses_as_before() {
        let g = car();
        let mut last = None;
        for k in 0..50 {
            let c = Vec2::new(k as f32 * 0.4, 3.0);
            let f = Follow::step(last.as_ref(), c, 0.0, &g, 10.0, false, 1.0 / 60.0);
            assert!(f.centre.distance(c) < 1e-3 && f.heading.abs() < 1e-4 && f.steer.abs() < 1e-4, "{k}: {f:?}");
            last = Some(f);
        }
    }

    #[test]
    fn the_back_swings_in_and_the_wheels_steer_through_a_turn() {
        let g = car();
        let poses = round(&g, 10.0, 0.3, 5.0);
        // Mid-turn: the body lags the path (heading below the tangent),
        // the wheels turn left (+), and the middle is inside the arc.
        let mid = poses.iter().max_by(|a, b| a.steer.total_cmp(&b.steer)).unwrap();
        // Steady on a circle: sin(steer) = wheelbase / the front axle's radius.
        let want = (g.wheelbase() / (100.0f32 + g.front * g.front).sqrt()).asin();
        assert!(mid.steer > want * 0.7 && mid.steer < MAX_STEER, "steer {} want ~{want}", mid.steer);
        // Out of the turn it straightens up.
        let end = poses.last().unwrap();
        assert!((end.heading - std::f32::consts::FRAC_PI_2).abs() < 0.02 && end.steer.abs() < 0.02, "{end:?}");
        // The rear axle cut inside the circle the front axle drove.
        let inside = poses.iter().map(|p| p.rear.distance(Vec2::new(0.0, 10.0))).fold(f32::MAX, f32::min);
        assert!(inside < 9.9, "rear stayed at {inside}");
    }

    #[test]
    fn the_same_turn_in_big_steps_lands_close() {
        let g = car();
        let fine = round(&g, 12.0, 0.1, 5.0);
        let coarse = round(&g, 12.0, 3.0, 5.0);
        let (a, b) = (fine.last().unwrap(), coarse.last().unwrap());
        assert!(a.centre.distance(b.centre) < 0.3 && wrap(a.heading - b.heading).abs() < 0.05, "{a:?} vs {b:?}");
    }

    /// [r45-apart] Its front moves over to the curb and stops: a moment later the
    /// whole vehicle stands along the curb, a trailer too, and it stays there.
    #[test]
    fn one_that_pulled_in_stands_along_the_curb() {
        let truck = Gear { front: 7.5, rear: 3.5, joint: Some(nd_procgen::vehicles::Joint { pivot: 3.8, axle: -6.0 }), ..car() };
        for gear in [car(), truck] {
            let mut f = Follow::step(None, Vec2::ZERO, 0.0, &gear, 0.0, false, 0.05);
            for k in 1..=100 {
                let over = 2.1 * (k as f32 / 10.0).min(1.0);
                f = Follow::step(Some(&f), Vec2::new(0.0, over), 0.0, &gear, 0.0, false, 0.05);
                if k == 10 {
                    assert!(f.heading > 0.3, "it turns in with its nose first: {:.2}", f.heading);
                }
                f.settle(0.0, &gear, 0.05);
            }
            assert!(f.heading.abs() < 0.02 && f.hitch.abs() < 0.02 && f.steer.abs() < 0.02, "along the curb: {f:?}");
            assert!(f.centre.distance(Vec2::new(0.0, 2.1)) < 0.05, "where the simulation has it: {:?}", f.centre);
            assert!(f.trailer.is_none_or(|t| (t.y - 2.1).abs() < 0.2), "its trailer too: {:?}", f.trailer);
        }
    }

    #[test]
    fn a_trailer_follows_its_kingpin_and_cuts_inside() {
        let g = Gear { front: 7.5, rear: 3.5, joint: Some(Joint { pivot: 3.8, axle: -6.0 }), ..Gear::default() };
        let poses = round(&g, 15.0, 0.4, 20.0);
        // Turning left, the trailer lags to the right of the tractor.
        let most = poses.iter().map(|p| -p.hitch).fold(0.0f32, f32::max);
        assert!(most > 0.2 && most <= MAX_HITCH, "hitch {most}");
        // Straight again after the turn.
        let end = poses.last().unwrap();
        assert!(end.hitch.abs() < 0.08, "{end:?}");
        // The trailer's axle ran inside the tractor's.
        let c = Vec2::new(0.0, 15.0);
        let t_in = poses.iter().filter_map(|p| p.trailer).map(|t| t.distance(c)).fold(f32::MAX, f32::min);
        let r_in = poses.iter().map(|p| p.rear.distance(c)).fold(f32::MAX, f32::min);
        assert!(t_in < r_in - 0.5, "trailer {t_in} tractor {r_in}");
    }

    #[test]
    fn a_jump_starts_straight_and_a_hairpin_is_held_at_full_lock() {
        let g = car();
        let a = Follow::step(None, Vec2::ZERO, 0.0, &g, 0.0, false, 1.0 / 60.0);
        let b = Follow::step(Some(&a), Vec2::new(100.0, 0.0), 1.0, &g, 0.0, false, 1.0 / 60.0);
        assert!((b.heading - 1.0).abs() < 1e-5 && b.steer == 0.0);
        // The path turns back on itself in one step: held at the lock.
        let c = Follow::step(Some(&a), Vec2::new(0.2, 0.0), 3.0, &g, 0.0, false, 1.0 / 60.0);
        assert!(c.steer.abs() <= MAX_STEER + 1e-4, "{c:?}");
    }

    #[test]
    fn a_bike_leans_into_the_turn() {
        let g = Gear { front: 0.7, rear: -0.7, ..Gear::default() };
        let mut last: Option<Follow> = None;
        for k in 0..80 {
            let a = k as f32 * 0.03;
            let p = Vec2::new(15.0 * a.sin(), 15.0 - 15.0 * a.cos());
            last = Some(Follow::step(last.as_ref(), p, a, &g, 12.0, true, 1.0 / 60.0));
        }
        let l = last.unwrap().lean;
        // tan(lean) = v^2 / (g r) = 144 / 147: about 44 degrees, held at 0.6.
        assert!(l > 0.4 && l <= 0.6, "lean {l}");
    }

    /// [r33-fixes] (r31 review (t)) The lean settles by time: after the
    /// same half second it leans as far at 30 fps as at 144 fps.
    #[test]
    fn a_bikes_lean_settles_by_time_not_frames() {
        let g = Gear { front: 0.7, rear: -0.7, ..Gear::default() };
        let lean_after = |fps: f32| {
            let dt = 1.0 / fps;
            let mut last: Option<Follow> = None;
            let n = (0.5 * fps) as usize;
            for k in 0..=n {
                // The same arc, ridden at 12 m/s whatever the frame rate.
                let s = k as f32 * 12.0 * dt;
                let a = s / 15.0;
                let p = Vec2::new(15.0 * a.sin(), 15.0 - 15.0 * a.cos());
                last = Some(Follow::step(last.as_ref(), p, a, &g, 12.0, true, dt));
            }
            last.unwrap().lean
        };
        let (slow, fast) = (lean_after(30.0), lean_after(144.0));
        assert!(slow > 0.3 && (slow - fast).abs() < 0.05, "30 fps {slow} vs 144 fps {fast}");
    }

    /// [r33-fixes] (r31 review (t)) Backing out of a bay: the rear axle
    /// rolls back along the body's own line, so backing in a curve swings
    /// the rear to the side the front wheels point away from, and backing
    /// straight keeps it straight.
    #[test]
    fn reversing_rolls_the_rear_axle_along_the_body() {
        let g = car();
        let wb = g.wheelbase();
        // Straight back: the body slides back on its own line.
        let a = Follow::step(None, Vec2::new(10.0, 0.0), 0.0, &g, 0.0, false, 1.0 / 60.0);
        let mut last = a;
        for k in 1..=20 {
            last = Follow::step(Some(&last), Vec2::new(10.0 - k as f32 * 0.2, 0.0), 0.0, &g, -2.0, false, 1.0 / 60.0);
        }
        assert!(last.heading.abs() < 1e-3 && last.rear.y.abs() < 1e-3, "{last:?}");
        assert!((last.front.distance(last.rear) - wb).abs() < 1e-3);
        // Backing with the front swinging to +y: the rear goes to -y (a car
        // reversing with its wheels turned swings its back the other way),
        // and every step the rear moved along the body's line.
        let mut f = a;
        for k in 1..=20 {
            let prev = f;
            let front_centre = Vec2::new(10.0 - k as f32 * 0.2, k as f32 * 0.05);
            f = Follow::step(Some(&prev), front_centre, 0.0, &g, -2.0, false, 1.0 / 60.0);
            let along = (prev.front - prev.rear).normalize();
            let moved = f.rear - prev.rear;
            if moved.length() > 1e-4 && f.steer.abs() < MAX_STEER - 1e-3 {
                assert!(moved.normalize().dot(along).abs() > 0.99, "step {k}: the rear slid sideways {moved:?} vs body {along:?}");
            }
        }
        assert!(f.rear.y < 0.0, "the back swung away from the front's side: {f:?}");
    }
}
