//! [r18-bikes] Where a person is drawn between two ticks, and how high.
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

use nd_sim::citizens::TravelMode;
use nd_sim::{Activity, Citizen, Vec2 as SVec2, World};

/// More than this between two ticks is a jump (a building left, a stop
/// reached): drawn where it is now.
const JUMP: f32 = 30.0;
/// Most vertices passed in one tick that are followed (a junction curve
/// is a handful).
const MAX_PASSED: usize = 24;
/// Half the stretch the heading is read over, metres: round a curve the
/// rider faces along it, not along one short facet.
const HEADING_SPAN: f32 = 1.2;

/// The pose a person is drawn at `f` (0..1) of the way through the tick:
/// a rider along the path ridden this tick, facing along it; anyone else
/// (and a rider whose path changed under it) on the chord, the heading
/// eased between the two ticks'.
pub(crate) fn drawn_pose(c: &Citizen, f: f32) -> (SVec2, f32) {
    if let Some(p) = ride_pose(c, f) {
        return p;
    }
    let pos = if c.prev_pos.distance(c.pos) < JUMP { c.prev_pos.lerp(c.pos, f) } else { c.pos };
    (pos, crate::overlay::shapes::lerp_angle(c.prev_heading, c.heading, f))
}

/// The way a rider went this tick, `prev_pos` to `pos`, through the path's
/// vertices it passed. None when it did not move, jumped, or its path
/// changed under it (no leg of the path holds `prev_pos`).
pub(crate) fn ridden(c: &Citizen) -> Option<Vec<SVec2>> {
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
        if nd_sim::geom::project_on_segment(c.prev_pos, v, here).1.distance(c.prev_pos) < 0.05 {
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
    let pts = ridden(c)?;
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
pub(crate) fn drawn_height(w: &World, c: &Citizen, pos: SVec2) -> f32 {
    w.walker_way_height(c, pos).unwrap_or_else(|| w.surface_height(pos)) + w.walker_level(c, pos)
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
        c.activity = Activity::Traveling { to: None, purpose: nd_sim::Purpose::Wander, path, idx: 2 };
        let (mid, h) = drawn_pose(&c, 0.5);
        // Halfway along the 18 m ridden: 9 m along the first leg.
        assert!(mid.distance(SVec2::new(9.0, 0.0)) < 0.01, "{mid}");
        assert!(h.abs() < 0.3, "facing along the first leg: {h}");
        let (late, h2) = drawn_pose(&c, 0.9);
        assert!((late.x - 10.0).abs() < 0.01 && late.y > 5.0, "{late}");
        assert!((h2 - std::f32::consts::FRAC_PI_2).abs() < 0.3, "facing along the second leg: {h2}");
        // Stopped: where it is.
        c.prev_pos = c.pos;
        assert_eq!(drawn_pose(&c, 0.5).0, c.pos);
    }
}
