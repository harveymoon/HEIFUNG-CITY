//! [r47-small] The way of a truck over the port's own road, from the street to its loading bay
//! and out again: its middle goes along the line, around the corners in curves, and it points
//! the way it goes. (It turned on the spot at every corner, drove into its bay nose first and
//! then stood there tail first.)
//!
//! Where a truck has to turn back it does so as real ones do: on either way it may back up at
//! the start, and points exactly the other way meanwhile.

use bevy::math::Vec2;
use nd_sim::geom::{path_length, point_along, project_on_segment};
use nd_sim::rider_pose::round_corners;

/// How far before a corner one begins to turn, meters. (The stacks stand close to them.)
const TURNS_WITHIN: f32 = 7.0;
/// One passes in front of the bays this far out of the gates, still on the port's level ground.
const IN_FRONT: f32 = 2.0;
/// How far one backs up beyond a corner before it goes on forward.
const BACKS_UP: f32 = 12.0;
/// From its middle to about its axles: it points from one to the other.
const AXLE: f32 = 3.0;
/// Under the crane it stands for this share of its time.
const UNDER_THE_CRANE: f32 = 0.2;

pub struct TruckWay {
    line: Vec<Vec2>,
    /// The first so many meters it goes backward.
    backs: f32,
    /// Where it stops on the way, meters from the start, and for what share of its time.
    stop: (f32, f32),
}

impl TruckWay {
    fn new(back: &[Vec2], to_the_stop: &[Vec2], on: &[Vec2], share: f32) -> Self {
        let [back, first, then] = [back, to_the_stop, on].map(|pts| round_corners(pts, TURNS_WITHIN));
        let backs = path_length(&back);
        let stop = (backs + path_length(&first), share);
        Self { line: [back, first, then].concat(), backs, stop }
    }

    /// Along the port's `road` (in-gate, quay, crane, quay, out-gate) into the bay at `bay`,
    /// from the street, where it stands `at`: its middle, and the way it points there.
    pub fn into_bay(road: &[Vec2], at: (Vec2, f32), bay: Vec2) -> Self {
        let out = (road[0] - road[1]).normalize_or_zero();
        let gate = road[0] + out * IN_FRONT;
        let (ahead, there) = (Vec2::from_angle(at.1), (gate - at.0).normalize_or_zero());
        let mut back = vec![at.0];
        let mut first = Vec::new();
        if let Some(corner) = in_line(at, gate, out) {
            if ahead.dot(out) > 0.0 {
                // It faces the street: back to the front of the port, its tail away from the gate.
                back.extend([corner, corner - (gate - corner).normalize_or_zero() * BACKS_UP]);
            } else {
                first.extend([at.0, corner]);
            }
        } else if ahead.dot(there) < 0.0 {
            // Past the gate already.
            back.push(gate + there * BACKS_UP);
        }
        if first.is_empty() {
            first.push(back[back.len() - 1]);
        }
        first.extend([gate, road[1], road[2]]);
        let (_, beside) = project_on_segment(bay, road[3], road[4]);
        Self::new(&back, &first, &[road[2], road[3], beside, bay], UNDER_THE_CRANE)
    }

    /// Out of the bay at `bay`, backward up the lane beside it, then out by the gate to where it
    /// stands on the street (`to`), or as far as the gate.
    pub fn out_of_bay(road: &[Vec2], bay: Vec2, to: Option<(Vec2, f32)>) -> Self {
        let out = (road[4] - road[3]).normalize_or_zero();
        let gate = road[4] + out * IN_FRONT;
        let (_, beside) = project_on_segment(bay, road[3], road[4]);
        let up = beside - out * BACKS_UP;
        let mut on = vec![up, gate];
        if let Some(at) = to {
            on.extend(in_line(at, gate, out));
            on.push(at.0);
        }
        Self::new(&[bay, beside, up], &[up], &on, 0.0)
    }

    /// Where its middle is at `t` of its time (0 to 1), and which way it points.
    pub fn at(&self, t: f32) -> (Vec2, f32) {
        let (len, (stop, share)) = (path_length(&self.line), self.stop);
        let drives = len / (1.0 - share);
        let s = (t * drives).min(stop).max((t - share) * drives).clamp(0.0, len);
        let back = s < self.backs;
        let (from, to) = if back { (0.0, self.backs) } else { (self.backs, len) };
        let at = |s: f32| point_along(&self.line, s.clamp(from, to)).0;
        let d = (at(s + AXLE) - at(s - AXLE)) * if back { -1.0 } else { 1.0 };
        (at(s), d.y.atan2(d.x))
    }
}

/// Where the line one stands on (`at`: its place, and the way it points) meets the one along the
/// port's front, which passes through `gate` and faces `out`. None for one beside it.
fn in_line(at: (Vec2, f32), gate: Vec2, out: Vec2) -> Option<Vec2> {
    let ahead = Vec2::from_angle(at.1);
    let facing = ahead.dot(out);
    (facing.abs() > 0.5).then(|| at.0 + ahead * ((gate - at.0).dot(out) / facing))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    /// [r47-small] A truck in the port goes the way it points at every moment, or straight back
    /// while it backs up; it turns as it rolls, never on the spot; and it comes from where it
    /// stood on the street, and ends in its bay the way it stands there.
    #[test]
    fn a_truck_in_the_port_goes_the_way_it_points() {
        let road = [(0.0, 0.0), (0.0, 42.0), (53.0, 42.0), (84.0, 42.0), (84.0, 0.0)].map(|(x, y)| Vec2::new(x, y));
        // On the street that ends in the middle of the port's front, having gone around its end or
        // not; on one along the front, to the left and to the right.
        let places = [(44.0, -11.0, -FRAC_PI_2), (40.0, -11.0, FRAC_PI_2), (40.0, -9.0, PI), (40.0, -9.0, 0.0)].map(|(x, y, h)| (Vec2::new(x, y), h));
        for bay in [(62.0, 3.2), (62.0, 16.4), (44.0, 7.6)].map(|(x, y)| Vec2::new(x, y)) {
            for (k, &place) in places.iter().enumerate() {
                let ways = [("in", TruckWay::into_bay(&road, place, bay)), ("out", TruckWay::out_of_bay(&road, bay, Some(place))), ("to the gate", TruckWay::out_of_bay(&road, bay, None))];
                for (what, way) in &ways {
                    let mut last = way.at(0.0);
                    for i in 1..=4000 {
                        let (p, h) = way.at(i as f32 / 4000.0);
                        let (went, turned) = (p - last.0, nd_sim::geom::wrap_angle(h - last.1).abs());
                        let on = went.length();
                        assert!(on < 0.2, "{what} {k}, {i}: it jumps {on:.1} m");
                        if on > 0.02 {
                            let off = went.normalize().dot(Vec2::from_angle(h)).clamp(-1.0, 1.0).acos().to_degrees();
                            let off = if off > 90.0 { 180.0 - off } else { off };
                            // (The middle of a vehicle that turns as sharply as it can goes 19 degrees off its axis.)
                            assert!(off < 15.0, "{what} {k}, {i}: at {p:?} it goes {off:.0} degrees from where it points");
                        }
                        assert!(turned < 0.02 + on * 0.4, "{what} {k}, {i}: at {p:?} it turns by {:.0} degrees in {on:.2} m", turned.to_degrees());
                        last = (p, h);
                    }
                }
                let points = |h: f32, to: f32| nd_sim::geom::wrap_angle(h - to).abs().to_degrees();
                let ((from, h0), (end, h1)) = (ways[0].1.at(0.0), ways[0].1.at(1.0));
                assert!(from.distance(place.0) < 0.1 && points(h0, place.1) < 35.0, "in {k}: {from:?} {h0} at the start");
                assert!(end.distance(bay) < 0.1 && points(h1, PI) < 1.0, "in {k}: {end:?} {h1} in its bay");
                let ((from, h0), (end, h1)) = (ways[1].1.at(0.0), ways[1].1.at(1.0));
                assert!(from.distance(bay) < 0.1 && points(h0, PI) < 1.0, "out {k}: {from:?} {h0} in its bay");
                assert!(end.distance(place.0) < 0.1 && (k > 0 || points(h1, place.1) < 5.0), "out {k}: {end:?} {h1} on the street");
            }
        }
    }
}
