//! What raised streets stand on (`deck.rs`), on streets laid at just the
//! heights and angles that matter: junctions, exits and ends in the air.

use super::*;
use crate::mesh::MeshData;
use crate::terrain::StreetTops;

/// A road network of streets (each its points, its lanes each way, and whether
/// it is a highway's ramp), its nodes at the heights `z` gives them, every
/// piece of it raised; as it is drawn, and the decks under it.
struct Raised {
    roads: RoadNetwork,
    /// The lanes, and the sidewalks.
    asphalt: StreetTops,
    paving: StreetTops,
    decks: Geometry,
    tops: StreetTops,
}

/// A street: its points, its lanes each way, and whether it is a highway's ramp.
type Way<'a> = (&'a [Vec2], u8, u8, bool);

impl Raised {
    fn new(ways: &[Way], z: impl Fn(Vec2) -> f32) -> Self {
        Self::some(ways, z, |_| true)
    }

    /// With only the pieces whose middle is `up` raised.
    fn some(ways: &[Way], z: impl Fn(Vec2) -> f32, up: impl Fn(Vec2) -> bool) -> Self {
        let mut roads = RoadNetwork::default();
        for (points, fwd, bwd, _) in ways {
            roads.add_polyline(points, *fwd, *bwd);
        }
        for k in 0..roads.segments.len() {
            let (a, b) = roads.segment_points(SegmentId(k as u32));
            let mid = (a + b) * 0.5;
            let ramp = ways.iter().any(|w| w.3 && w.0.windows(2).any(|l| nd_sim::roads::project_on_segment(mid, l[0], l[1]).1.distance(mid) < 0.1));
            let s = &mut roads.segments[k];
            (s.viaduct, s.ramp, s.car_only) = (up(mid), ramp, if ramp { Some(true) } else { s.car_only });
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let heights: Vec<f32> = roads.nodes.iter().map(|n| z(n.pos)).collect();
        let (lv, pal) = (LandValue::new(400.0, 40.0), Palette::default());
        let inp = StreetInput { roads: &roads, net: &net, land_value: &lv, palette: &pal, seed: 4, heights: &heights, inner: &[], layer: StreetLayer::Surface, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None };
        let (drawn, decks) = (generate_street(&inp), street_decks(&inp));
        // (Steep pieces too: a corner between two slopes has some.)
        let tops = |g: &Geometry, surfaces: &[Surface]| {
            let mut tops = StreetTops::default();
            surfaces.iter().for_each(|&s| tops.add(g.get(s), 0.2));
            tops
        };
        let (asphalt, paving) = (tops(&drawn, &[Asphalt, WornAsphalt]), tops(&drawn, &[Paving, WornPaving]));
        let tops = tops(&decks, &[Concrete, Matte]);
        Raised { roads, asphalt, paving, decks, tops }
    }

    /// Every quarter square meter within `r` of `at`. (Off the round meters,
    /// where the streets' own edges lie.)
    fn spots(at: Vec2, r: f32) -> impl Iterator<Item = Vec2> {
        let n = (r / 0.5) as i32;
        (-n..=n).flat_map(move |x| (-n..=n).map(move |y| at + Vec2::new(x as f32 + 0.13, y as f32 + 0.17) * 0.5)).filter(move |p| p.distance(at) <= r)
    }

    /// Within `r` of `at` no piece of a deck stands over the lanes.
    fn clear(&self, at: Vec2, r: f32, what: &str) {
        let (mut over, mut seen) = (Vec::new(), 0);
        for p in Self::spots(at, r) {
            let Some(street) = self.asphalt.over(p).max_by(f32::total_cmp).filter(|_| self.on_lanes(p, 0.1)) else { continue };
            seen += 1;
            over.extend(self.tops.over(p).filter(|d| *d > street && *d < street + 2.0).max_by(f32::total_cmp).map(|d| (p, d - street)));
        }
        assert!(seen > 100, "{what}: only {seen} places looked at");
        assert!(over.is_empty(), "{what}: {} of {seen} places on the lanes under a deck, e.g. {:?}", over.len(), &over[..over.len().min(4)]);
    }

    /// Within `r` of `at` everything drawn, lanes and sidewalks, has the slab
    /// right under it (but for the hair between two pieces of it, which one
    /// lone place may fall in). How many places were looked at, of each.
    fn carried(&self, at: Vec2, r: f32, what: &str) -> [usize; 2] {
        let (mut bare, mut seen) = (Vec::new(), [0, 0]);
        for p in Self::spots(at, r) {
            for (k, tops) in [&self.asphalt, &self.paving].into_iter().enumerate() {
                let Some(street) = tops.over(p).max_by(f32::total_cmp) else { continue };
                seen[k] += 1;
                if !self.tops.over(p).any(|d| (0.02..0.75).contains(&(street - d))) {
                    bare.push((p, street, self.tops.over(p).collect::<Vec<_>>()));
                }
            }
        }
        let bare: Vec<_> = bare.iter().filter(|(p, ..)| bare.iter().any(|(q, ..)| (0.1..0.8).contains(&p.distance(*q)))).collect();
        assert!(bare.is_empty(), "{what}: {} of {seen:?} places with no slab under them, e.g. {:?}", bare.len(), &bare[..bare.len().min(4)]);
        seen
    }

    /// How far it is from `eye` along `d` to a parapet, up to `reach`.
    fn wall(&self, eye: Vec3, d: Vec2, reach: f32) -> Option<f32> {
        let hit = |m: &MeshData| {
            let dir = Vec3::new(d.x, 0.0, d.y);
            let corner = |k: u32| Vec3::from(m.positions[k as usize]);
            m.indices.chunks_exact(3).filter_map(|t| met(eye, dir, [corner(t[0]), corner(t[1]), corner(t[2])])).fold(f32::MAX, f32::min)
        };
        Some(hit(self.decks.get(Concrete))).filter(|t| *t < reach)
    }

    /// Is `p` on the lanes of one of the streets, `margin` within their edge?
    fn on_lanes(&self, p: Vec2, margin: f32) -> bool {
        self.roads.alive_segments().any(|(s, seg)| {
            let (a, b) = self.roads.segment_points(s);
            let (t, on) = nd_sim::roads::project_on_segment(p, a, b);
            t > 0.0 && t < 1.0 && on.distance(p) < seg.half_width() - margin
        })
    }

    /// Looking out level in every direction from the middle of the junction at
    /// `at` (its streets level at `z`): a parapet closes the view, but along
    /// the streets themselves (within 8 degrees of one), and it does not stand
    /// on their lanes.
    fn closed_around(&self, at: Vec2, z: f32, what: &str) {
        let n = self.roads.node_near(at, 0.5).expect("the junction");
        let arms: Vec<Vec2> = self.roads.node(n).segments.iter().map(|&s| self.roads.segment(s)).filter(|s| s.alive).map(|s| (self.roads.node(if s.a == n { s.b } else { s.a }).pos - at).normalize()).collect();
        let eye = Vec3::new(at.x, z + 0.24, at.y);
        let mut open = Vec::new();
        for k in 0..360 {
            let d = Vec2::from_angle((k as f32 + 0.3).to_radians());
            if arms.iter().any(|a| a.dot(d) > 8f32.to_radians().cos()) {
                continue;
            }
            match self.wall(eye, d, 110.0) {
                None => open.push(k),
                Some(t) => assert!(!self.on_lanes(at + d * t, 0.1), "{what}: a parapet on the lanes at {:?}", at + d * t),
            }
        }
        assert!(open.is_empty(), "{what}: open toward {} of 360 degrees: {open:?}", open.len());
    }
}

/// How far along a look from `eye` toward `dir` it meets the triangle.
fn met(eye: Vec3, dir: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = (eye - a) / det;
    let q = s.cross(e1);
    let (u, v, t) = (s.dot(p), dir.dot(q), e2.dot(q));
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-4).then_some(t)
}

fn deg(d: f32) -> Vec2 {
    Vec2::from_angle(d.to_radians())
}

/// Arms of 120 m out from the origin toward `angles` (degrees).
fn arms(angles: &[f32]) -> Vec<Vec<Vec2>> {
    angles.iter().map(|a| vec![deg(*a) * 120.0, deg(*a) * 60.0, Vec2::ZERO]).collect()
}

fn streets(points: &[Vec<Vec2>], fwd: u8, bwd: u8, ramp: bool) -> Vec<Way<'_>> {
    points.iter().map(|p| (p.as_slice(), fwd, bwd, ramp)).collect()
}

/// Raised junctions of every shape, level and on slopes: nothing of any arm's
/// deck stands over the lanes of another, all of the junction has a slab under
/// it, and its edge is closed from arm to arm.
#[test]
fn a_raised_junction_keeps_its_lanes_clear_and_its_edges_closed() {
    let shapes: [&[f32]; 8] = [&[0.0, 90.0, 180.0], &[0.0, 90.0, 180.0, 270.0], &[0.0, 120.0, 240.0], &[0.0, 55.0, 180.0], &[0.0, 140.0, 180.0], &[10.0, 100.0, 170.0, 250.0], &[0.0, 38.0, 180.0], &[0.0, 72.0, 144.0, 216.0, 288.0]];
    for angles in shapes {
        for lanes in [1, 2] {
            let what = format!("{angles:?} deg, {lanes} lanes each way");
            let points = arms(angles);
            let ways = streets(&points, lanes, lanes, false);
            let level = Raised::new(&ways, |_| 9.0);
            level.clear(Vec2::ZERO, 60.0, &what);
            let [lanes_seen, walks_seen] = level.carried(Vec2::ZERO, 60.0, &what);
            assert!(lanes_seen > 1000 && walks_seen > 300, "{what}: {lanes_seen} and {walks_seen} places");
            level.closed_around(Vec2::ZERO, 9.0, &what);
            // The first arm climbs, the second falls, a third climbs less.
            let grades = [0.09, -0.09, 0.04, 0.0, -0.05];
            let z = |p: Vec2| 20.0 + angles.iter().zip(grades).filter(|(a, _)| p.length() > 1.0 && deg(**a).dot(p.normalize()) > 0.999).map(|(_, g)| g * p.length()).sum::<f32>();
            let (sloped, what) = (Raised::new(&ways, z), format!("{what}, on slopes"));
            sloped.clear(Vec2::ZERO, 60.0, &what);
            sloped.carried(Vec2::ZERO, 60.0, &what);
        }
    }
}

/// A ramp that leaves a raised highway (and one that joins it) at a sharp
/// angle: its deck begins with its own lane, not in the middle of the highway;
/// the lane that widens out to it and the hatched gore have a slab under them;
/// the highway's parapet leaves the opening, and the ramp's outer one takes
/// over.
#[test]
fn an_exit_from_a_raised_highway_is_open_to_its_ramp() {
    for turn in [9.0f32, 13.0, -13.0, 20.0] {
        for (fall, joins) in [(0.0f32, false), (-0.06, false), (0.05, false), (0.0, true)] {
            let what = format!("{turn} deg, grade {fall}, joins {joins}");
            let highway = [Vec2::new(-200.0, 0.0), Vec2::ZERO, Vec2::new(200.0, 0.0)];
            let mut ramp = [Vec2::ZERO, deg(turn) * 100.0, deg(turn) * 180.0];
            if joins {
                ramp.reverse();
            }
            let r = Raised::new(&[(&highway, 3, 0, false), (&ramp, 1, 0, true)], |p| 20.0 + if p.y == 0.0 { 0.0 } else { fall * p.length() });
            let n = r.roads.node_near(Vec2::ZERO, 0.5).unwrap();
            assert!(gore_ramp(&r.roads, n).is_some(), "{what}: an exit");
            r.clear(Vec2::new(40.0, 0.0), 75.0, &what);
            assert!(r.carried(Vec2::new(40.0, 0.0), 75.0, &what)[0] > 1000);
            if fall != 0.0 {
                continue;
            }
            // Level: out to both sides from every lane, a parapet, and none on
            // the lanes on the way there.
            let out = turn.signum();
            for x in (-30..=120).map(|x| x as f32) {
                let ramp_at = deg(turn) * x.max(0.0);
                for (from, d) in [(Vec2::new(x, 0.0), -out), (Vec2::new(x, 0.0), out), (ramp_at, out)] {
                    let (eye, d) = (Vec3::new(from.x, 20.24, from.y), Vec2::new(0.0, d));
                    let Some(t) = r.wall(eye, d, 45.0) else { panic!("{what}: no parapet out from {from:?} toward {d:?}") };
                    assert!(!r.on_lanes(from + d * t, 0.1), "{what}: a parapet on the lanes at {:?}", from + d * t);
                }
            }
            // From the highway's middle right into the ramp's lane.
            for s in [30.0f32, 50.0] {
                let to = deg(turn) * s;
                let from = Vec2::new(s - 45.0, 0.0);
                let d = to - from;
                assert!(r.wall(Vec3::new(from.x, 20.24, from.y), d.normalize(), 75.0).is_none_or(|t| t > d.length()), "{what}: a parapet across the exit before {to:?}");
            }
        }
    }
}

/// Ramps that meet in the air, with no sidewalk to carry the edge around: the
/// deck's edge and its parapet run on from the one to the next.
#[test]
fn ramps_that_meet_in_the_air_have_an_edge_between_them() {
    for angles in [[0.0f32, 160.0, 200.0], [0.0, 90.0, 180.0], [0.0, 120.0, 240.0], [0.0, 30.0, 190.0]] {
        let what = format!("ramps at {angles:?} deg");
        let points = arms(&angles);
        let r = Raised::new(&streets(&points, 1, 0, true), |_| 9.0);
        r.clear(Vec2::ZERO, 50.0, &what);
        assert!(r.carried(Vec2::ZERO, 50.0, &what)[0] > 500);
        r.closed_around(Vec2::ZERO, 9.0, &what);
    }
}

/// A raised street that just stops has a slab under the sidewalk across its
/// end, and a parapet around it.
#[test]
fn a_raised_street_that_stops_is_closed_at_its_end() {
    let points = [Vec2::new(-120.0, 10.0), Vec2::new(-60.0, 10.0), Vec2::new(0.0, 10.0)];
    let r = Raised::new(&[(&points, 1, 1, false)], |_| 9.0);
    let end = Vec2::new(0.0, 10.0);
    r.clear(end, 40.0, "the end");
    assert!(r.carried(end, 40.0, "the end")[1] > 100);
    r.closed_around(end, 9.0, "the end");
}

/// A raised street that gains a lane where it bends and climbs, and one that
/// comes down to the ground at a bend: the slab lies under all of what is
/// raised, and over nothing.
#[test]
fn a_deck_follows_its_street_around_a_bend() {
    for turn in [50.0f32, -70.0] {
        let (a, b) = ([Vec2::new(-150.0, 0.0), Vec2::ZERO], [Vec2::ZERO, deg(turn) * 80.0, deg(turn) * 160.0]);
        let climb = |p: Vec2| 20.0 + if p.x < -1.0 { 0.0 } else { 0.08 * p.length() };
        let r = Raised::new(&[(&a, 1, 1, false), (&b, 2, 1, false)], climb);
        r.clear(Vec2::ZERO, 45.0, &format!("a lane more past {turn} deg"));
        assert!(r.carried(Vec2::ZERO, 45.0, &format!("a lane more past {turn} deg"))[0] > 1000);
        let r = Raised::some(&[(&a, 1, 1, false), (&b, 1, 1, false)], climb, |mid| mid.x > 0.0);
        let on = |along: f32, side: f32| deg(turn) * along + deg(turn).perp() * side;
        r.clear(Vec2::ZERO, 45.0, &format!("the foot at {turn} deg"));
        for (along, side) in [(3.0, 0.0), (12.0, 2.5), (12.0, -2.5), (30.0, 5.0), (30.0, -5.0)] {
            assert!(r.carried(on(along, side), 1.4, "past the foot").iter().sum::<usize>() > 15);
        }
    }
}

/// Where a raised street comes down to a junction on the ground, its parapets
/// end at its own mouth, off the lanes of the others.
#[test]
fn a_ramps_foot_leaves_the_junction_open() {
    let points = arms(&[0.0, 90.0, 180.0]);
    let r = Raised::some(&streets(&points, 1, 1, false), |p| if p.y > 1.0 { 0.08 * p.y } else { 0.0 }, |mid| mid.y > 1.0);
    r.clear(Vec2::ZERO, 60.0, "the foot");
    let rails: Vec<Vec2> = r.decks.get(Matte).positions.iter().map(|p| Vec2::new(p[0], p[2])).collect();
    assert!(rails.len() > 16, "the ramp has rails");
    for p in rails {
        assert!(!r.on_lanes(p, 0.0) && p.y > 5.0, "a rail in the junction at {p:?}");
    }
}

/// Where a raised ramp climbs away from a highway on the ground, the paved gore
/// between the two ends where the ramp's parapet begins: it went on for 40 m, a
/// wall of asphalt from the one up to the other.
#[test]
fn the_gore_beside_a_raised_ramp_is_short() {
    for turn in [13.0f32, -9.0] {
        let highway = [Vec2::new(-200.0, 0.0), Vec2::ZERO, Vec2::new(200.0, 0.0)];
        let ramp = [Vec2::ZERO, deg(turn) * 100.0, deg(turn) * 180.0];
        let z = |p: Vec2| 20.0 + if p.y == 0.0 { 0.0 } else { 0.06 * p.length() };
        let ways: [Way; 2] = [(&highway, 3, 0, false), (&ramp, 1, 0, true)];
        for raised in [false, true] {
            let r = Raised::some(&ways, z, |mid| raised && mid.y != 0.0);
            // Halfway between the two edge lines, 3 m apart and more.
            let paved = (30..95).map(|s| s as f32).filter(|&s| {
                let n = r.roads.node_near(Vec2::ZERO, 0.5).unwrap();
                let gl = gore_lines(&r.roads, n, gore_ramp(&r.roads, n).unwrap()).unwrap();
                gl.out(s, gl.er(s)) > 3.0 && r.asphalt.over((gl.eh(s) + gl.er(s)) * 0.5).next().is_some()
            });
            let paved = paved.count();
            assert!(if raised { paved == 0 } else { paved > 10 }, "{turn} deg, raised {raised}: paved at {paved} places");
        }
    }
}
