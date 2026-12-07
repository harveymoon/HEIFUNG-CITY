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
/// The most a trailer folds against its tractor (rad) before it is held.
pub(super) const MAX_HITCH: f32 = 1.3;
/// A front axle that moves further than this in one frame jumped (a load,
/// a move to a bay): the pose starts again, straight. A lorry at 64x
/// covers about 20 m a frame and is still followed.
const JUMP: f32 = 40.0;
/// The longest drag step (m): a fast-forwarded car moves several metres a
/// frame, and a tractrix taken in one long step cuts the corner.
const STEP: f32 = 0.5;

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
    pub(crate) fn step(last: Option<&Follow>, centre: Vec2, heading: f32, gear: &Gear, v: f32, bike: bool) -> Follow {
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
        let motion = if moved.length_squared() > 1e-4 {
            let m = moved.y.atan2(moved.x);
            if wrap(m - last.heading).abs() > std::f32::consts::FRAC_PI_2 { wrap(m + std::f32::consts::PI) } else { m }
        } else {
            last.motion
        };
        let rear = drag(last.rear, last.front, front, wb);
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
            last.lean + (want - last.lean) * 0.2
        } else {
            0.0
        };
        Follow { front, rear, trailer, motion, heading: hb, centre: mid, steer, hitch, lean }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_procgen::vehicles::Joint;

    fn car() -> Gear {
        Gear { front: 1.4, rear: -1.3, joint: None }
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
            out.push(Follow::step(out.last(), p, h, gear, 8.0, false));
        }
        out
    }

    #[test]
    fn straight_road_poses_as_before() {
        let g = car();
        let mut last = None;
        for k in 0..50 {
            let c = Vec2::new(k as f32 * 0.4, 3.0);
            let f = Follow::step(last.as_ref(), c, 0.0, &g, 10.0, false);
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

    #[test]
    fn a_trailer_follows_its_kingpin_and_cuts_inside() {
        let g = Gear { front: 7.5, rear: 3.5, joint: Some(Joint { pivot: 3.8, axle: -6.0 }) };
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
        let a = Follow::step(None, Vec2::ZERO, 0.0, &g, 0.0, false);
        let b = Follow::step(Some(&a), Vec2::new(100.0, 0.0), 1.0, &g, 0.0, false);
        assert!((b.heading - 1.0).abs() < 1e-5 && b.steer == 0.0);
        // The path turns back on itself in one step: held at the lock.
        let c = Follow::step(Some(&a), Vec2::new(0.2, 0.0), 3.0, &g, 0.0, false);
        assert!(c.steer.abs() <= MAX_STEER + 1e-4, "{c:?}");
    }

    #[test]
    fn a_bike_leans_into_the_turn() {
        let g = Gear { front: 0.7, rear: -0.7, joint: None };
        let mut last: Option<Follow> = None;
        for k in 0..80 {
            let a = k as f32 * 0.03;
            let p = Vec2::new(15.0 * a.sin(), 15.0 - 15.0 * a.cos());
            last = Some(Follow::step(last.as_ref(), p, a, &g, 12.0, true));
        }
        let l = last.unwrap().lean;
        // tan(lean) = v^2 / (g r) = 144 / 147: about 44 degrees, held at 0.6.
        assert!(l > 0.4 && l <= 0.6, "lean {l}");
    }
}
