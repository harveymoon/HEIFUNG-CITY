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
/// [r18-motion] How fast a standing rider's spread (`spread_target`) comes
/// and goes, metres per second of game time: it eased in a tick, and the
/// rider slid sideways as it set off.
pub const SPREAD_RATE: f32 = 0.25;

/// The pose a person is drawn at `f` (0..1) of the way through the tick:
/// a rider along the path ridden this tick, facing along it; anyone else
/// (and a rider whose path changed under it) on the chord, the heading
/// eased between the two ticks'.
pub fn drawn_pose(c: &Citizen, f: f32) -> (SVec2, f32) {
    if let Some(p) = ride_pose(c, f) {
        return p;
    }
    let moved = c.prev_pos.distance(c.pos);
    let pos = if moved < JUMP { c.prev_pos.lerp(c.pos, f) } else { c.pos };
    // [r18-motion] A rider on the chord (just set off from a door, its
    // path changed under it) faces the way it goes: eased from the heading
    // it had on foot, it rode a tick sideways (the motion probe's arrows).
    if c.mode == TravelMode::Bike && c.activity.is_traveling() && (0.05..JUMP).contains(&moved) {
        let d = c.pos - c.prev_pos;
        return (pos, d.y.atan2(d.x));
    }
    (pos, lerp_angle(c.prev_heading, c.heading, f))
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

fn point_at(pts: &[SVec2], s: f32) -> SVec2 {
    let mut left = s.max(0.0);
    for w in pts.windows(2) {
        let l = w[0].distance(w[1]);
        if left <= l {
            return if l > 1e-6 { w[0].lerp(w[1], left / l) } else { w[1] };
        }
        left -= l;
    }
    *pts.last().unwrap_or(&SVec2::ZERO)
}

fn ride_pose(c: &Citizen, f: f32) -> Option<(SVec2, f32)> {
    let pts = round_corners(&ridden(c)?);
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if total < 1e-3 {
        return None;
    }
    let s = total * f.clamp(0.0, 1.0);
    let at = point_at(&pts, s);
    let (a, b) = (point_at(&pts, (s - HEADING_SPAN).max(0.0)), point_at(&pts, (s + HEADING_SPAN).min(total)));
    let d = b - a;
    let heading = if d.length() > 1e-3 { d.y.atan2(d.x) } else { c.heading };
    Some((at, heading))
}

/// [r18-bikes] (flag 3) The height a person outdoors is drawn at, about
/// their feet: the way they are on (a viaduct, an elevated path, a tunnel's
/// floor) or the ground, plus the climb up a footbridge's stairs and deck.
/// Harvey's people on a footbridge 6 m up were picked (and ringed) by a box
/// on the ground under the bridge.
pub fn drawn_height(w: &World, c: &Citizen, pos: SVec2) -> f32 {
    w.walker_way_height(c, pos).unwrap_or_else(|| w.surface_height(pos)) + w.walker_level(c, pos)
}

/// The angle `t` of the way from `a` to `b`, the short way round.
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    a + d * t
}

/// [r17-fixes] (photo 2026-11-24 F9) Riders standing at a red (or in any
/// queue) are drawn spread across the stop box: each a little to one side
/// and a little back or forward by its id, so a dozen waiting riders do
/// not stand inside one another. Draw-only.
/// [r18-motion] Only standing still (a rider creeping up a queue was
/// spread by how little it moved, so its offset changed every tick: it
/// stepped sideways tick by tick). Eased in and out by `ease_spread`.
pub fn spread_target(id: CitizenId, prev: SVec2, now: SVec2, heading: f32) -> SVec2 {
    if prev.distance(now) >= 0.05 {
        return SVec2::ZERO;
    }
    rider_spread(id, prev, now, heading)
}

/// [r18-motion] How far apart two riders abreast are drawn, metres.
pub const ABREAST: f32 = 0.8;

/// [r18-motion] Where a rider is drawn across its line: the second place
/// abreast (`World::rider_slot`) a little to its left (out from the kerb on
/// a street), so two riding side by side, and one going round another, are
/// drawn beside each other and not through. Eased like the spread.
pub fn lane_offset(w: &World, id: CitizenId, heading: f32) -> SVec2 {
    if w.rider_slot(id) == 0 {
        return SVec2::ZERO;
    }
    let (s, c) = heading.sin_cos();
    SVec2::new(c, s).perp() * ABREAST
}

/// [r18-motion] The spread drawn now, `cur`, moved towards `target` by at
/// most `SPREAD_RATE` a second over `secs` of game time.
pub fn ease_spread(cur: SVec2, target: SVec2, secs: f32) -> SVec2 {
    let d = target - cur;
    let step = SPREAD_RATE * secs.max(0.0);
    if d.length() <= step {
        target
    } else {
        cur + d.normalize_or_zero() * step
    }
}

/// [r18-bikes] A rider standing (or barely moving) is drawn a little to
/// one side and back of its sim point, so a stack at a stop line reads as
/// riders side by side rather than one figure.
pub fn rider_spread(id: CitizenId, prev: SVec2, now: SVec2, heading: f32) -> SVec2 {
    let moved = prev.distance(now);
    if moved >= 1.0 {
        return SVec2::ZERO;
    }
    let k = slotmap::Key::data(&id).as_ffi();
    let h = crate::hash::finish(k ^ 0x5B1D_E5A7);
    let lane = (h % 4) as f32 - 1.5;
    let back = ((h >> 8) % 3) as f32 - 1.0;
    let (s, c) = heading.sin_cos();
    let fwd = SVec2::new(c, s);
    (fwd.perp() * (lane * 0.22) + fwd * (back * 0.45)) * (1.0 - moved)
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

    /// [r18-motion] The spread comes and goes at `SPREAD_RATE`.
    #[test]
    fn the_standing_spread_eases() {
        let t = SVec2::new(0.4, 0.0);
        let a = ease_spread(SVec2::ZERO, t, 1.0);
        assert!((a.x - SPREAD_RATE).abs() < 1e-5);
        assert_eq!(ease_spread(a, t, 10.0), t);
    }
}
