//! [r45-raised] What leaves a highway stays on its surface until it is clear of
//! it, and is no steeper than it must be from there.

use super::ramp_heights::{mean, off_highways, taut};
use super::*;
use crate::geom::project_on_segment;
use crate::landscape::LandscapeParams;
use crate::roads::{RoadNetwork, SHOULDER};

const LANES: f32 = 6.0; // From the middle of a three-lane highway to its edge line,
const RAMP: f32 = 2.5; // and of a ramp of one lane.

fn flat_world() -> World {
    World::new(WorldConfig { landscape: LandscapeParams::flat(), ..WorldConfig::default() })
}

fn build(w: &mut World, points: &[Vec2], lanes: (u8, u8), levels: &[f32]) {
    w.project = None;
    w.economy.treasury = 1e9;
    w.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd: lanes.0, lanes_bwd: lanes.1, curved: false, kind: RoadKind::Street, elevation: levels.to_vec(), car_only: None });
    w.try_implement().expect("built");
}

/// The way off the highway at `n`, meter by meter: how far along it, where, how
/// high, and how steep over the next 4 m.
fn along(roads: &RoadNetwork, height: &dyn Fn(SegmentId, f32) -> f32, n: NodeId) -> Vec<(f32, Vec2, f32)> {
    let (mut from, mut sid, mut start, mut out) = (n, roads.gore_ramp(n).expect("an exit"), 0.0, Vec::new());
    loop {
        let s = roads.segment(sid);
        let (to, (a, b)) = (if s.a == from { s.b } else { s.a }, roads.segment_points(sid));
        let len = a.distance(b);
        for k in 0..len as usize {
            let t = if s.a == from { k as f32 / len } else { 1.0 - k as f32 / len };
            out.push((start + k as f32, a.lerp(b, t), height(sid, t)));
        }
        start += len;
        let next: Vec<SegmentId> = roads.streets_at(to).filter(|&o| o != sid).collect();
        let [on] = next[..] else {
            out.push((start, roads.node(to).pos, height(sid, if s.a == from { 1.0 } else { 0.0 })));
            return out;
        };
        (from, sid) = (to, on);
    }
}

/// The steepest it is over any 4 m, and the most its grade changes from 4 m to
/// the next.
fn steepest(way: &[(f32, Vec2, f32)]) -> (f32, f32) {
    let grade: Vec<f32> = (0..way.len().saturating_sub(4)).map(|i| (way[i + 4].2 - way[i].2) / (way[i + 4].0 - way[i].0)).collect();
    let bend = (4..grade.len()).map(|i| (grade[i] - grade[i - 4]).abs()).fold(0.0, f32::max);
    (grade.iter().map(|g| g.abs()).fold(0.0, f32::max), bend)
}

/// Exits and entries of a highway on a deck 8 m up: over its lanes a ramp lies
/// on them, then it comes down to the street evenly. (It fell from the
/// highway's very middle, and was 2.6 m under its lanes where it left them.)
#[test]
fn a_ramp_keeps_to_the_highway_until_it_is_clear_of_it() {
    let mut w = flat_world();
    build(&mut w, &[Vec2::new(-700.0, 0.0), Vec2::new(700.0, 0.0)], (3, 0), &[8.0, 8.0]);
    w.add_road(&[Vec2::new(-600.0, -230.0), Vec2::new(600.0, -230.0)], 1, 1);
    w.add_road(&[Vec2::new(-300.0, -5.0), Vec2::new(-150.0, -60.0), Vec2::new(-80.0, -230.0)], 1, 0);
    w.add_road(&[Vec2::new(80.0, -230.0), Vec2::new(150.0, -60.0), Vec2::new(300.0, -5.0)], 1, 0);
    let height = |sid: SegmentId, t: f32| w.road_height(sid, t);
    let exits: Vec<NodeId> = (0..w.roads.nodes.len() as u32).map(NodeId).filter(|&n| w.roads.gore_ramp(n).is_some()).collect();
    assert_eq!(exits.len(), 2, "one off, one on");
    for n in exits {
        let way = along(&w.roads, &height, n);
        let over: Vec<_> = way.iter().filter(|p| p.1.y.abs() < LANES + RAMP + SHOULDER).collect();
        assert!(over.len() > 25, "it lies over the lanes for a while: {} m", over.len());
        for (s, p, z) in over {
            assert!((z - 8.0).abs() < 0.02, "{s:.0} m along, at {p:?}: {:+.2} m off the highway", z - 8.0);
        }
        assert!(way.last().unwrap().2.abs() < 0.01, "down on the street");
        let (steep, bend) = steepest(&way);
        assert!(steep < 0.075, "no steeper than a ramp may be, with this much room: {:.1}%", steep * 100.0);
        assert!(bend < 0.05, "its grade changes gently: by {:.1}% from 4 m to the next", bend * 100.0);
    }
}

/// A car taking such an exit stays on the lanes while it is over them.
#[test]
fn a_car_taking_the_exit_stays_on_the_road() {
    let mut w = flat_world();
    build(&mut w, &[Vec2::new(-700.0, 0.0), Vec2::new(700.0, 0.0)], (3, 0), &[8.0, 8.0]);
    w.add_road(&[Vec2::new(-600.0, -230.0), Vec2::new(600.0, -230.0)], 1, 1);
    w.add_road(&[Vec2::new(-300.0, -5.0), Vec2::new(-150.0, -60.0), Vec2::new(-80.0, -230.0)], 1, 0);
    let (from, to) = (Vec2::new(-600.0, 3.5), Vec2::new(-20.0, -231.75));
    let at = |p: Vec2| w.roads.nearest_street(p).unwrap().0;
    let (route, s0, s1) = w.traffic.net.find_route(at(from), from, at(to), to).unwrap();
    let id = w.traffic.spawn_car(CitizenId::default(), None, route, s0, s1, 0);
    let (mut over, mut last) = (0, None);
    for _ in 0..600 {
        if w.traffic.step(0.25, 1).contains(&id) {
            break;
        }
        let (p, z) = (w.traffic.cars[id].pos, w.car_height(&w.traffic.cars[id]));
        if p.x > -300.0 && p.y.abs() < LANES {
            over += 1;
            assert!((z - 8.0).abs() < 0.02, "at {p:?} it is {:+.2} m off the lanes", z - 8.0);
        }
        if let Some((q, y)) = last.replace((p, z)) {
            let d: f32 = Vec2::distance(p, q);
            assert!((z - y).abs() < 0.10 * d + 0.05, "from {q:?} to {p:?} it goes from {y:.2} to {z:.2}");
        }
    }
    assert!(over > 3, "it was seen leaving the highway: {over}");
}

/// A network with heights given by hand: a highway climbing 5% to the east, and
/// an exit off it at (0, 0) through points `lead` on to `rest`.
fn by_hand(rest: &[(Vec2, f32)]) -> (RoadNetwork, Vec<f32>, NodeId) {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 3, 0);
    let points: Vec<Vec2> = std::iter::once(Vec2::ZERO).chain(rest.iter().map(|r| r.0)).collect();
    roads.add_polyline(&points, 1, 0);
    let z = roads.nodes.iter().map(|n| rest.iter().find(|r| r.0.distance(n.pos) < 0.5).map_or(20.0 + 0.05 * n.pos.x, |r| r.1)).collect();
    let n = roads.node_near(Vec2::ZERO, 0.5).expect("the exit");
    (roads, z, n)
}

/// `off_highways` for it on flat land: the heights along the exit.
fn laid(roads: &RoadNetwork, z: &mut Vec<f32>, n: NodeId) -> Vec<(f32, Vec2, f32)> {
    let land = flat_world().landscape;
    let crossings = roads.grade_crossings();
    let to_clear: Vec<_> = crossings.iter().map(|c| (c, 4.5)).collect();
    let least = vec![f32::NEG_INFINITY; z.len()];
    let ends: Vec<(usize, f32)> = z.iter().copied().enumerate().filter(|&(k, _)| roads.street_degree(NodeId(k as u32)) != 2).collect();
    let inner = off_highways(&land, roads, z, &least, 0.0, &to_clear);
    for (k, was) in ends {
        assert_eq!(z[k], was, "a junction or an end stays where it is");
    }
    let height = |sid: SegmentId, t: f32| crate::landscape::height_between(z[roads.segment(sid).a.0 as usize], inner.get(&sid).map_or(&[], |v| v.as_slice()), z[roads.segment(sid).b.0 as usize], t);
    along(roads, &height, n)
}

/// It follows a highway that climbs, whatever its own points were given. The
/// less room there is, the steeper it gets, and past `STEEPEST` it leaves the
/// highway's surface sooner.
#[test]
fn a_ramp_follows_a_climbing_highway_and_a_short_one_leaves_it_sooner() {
    for (far, down, on_it) in [(300.0f32, 6.0f32, 1.0), (110.0, 6.0, 1.0), (70.0, 6.0, 0.5)] {
        let rest = [(Vec2::new(40.0, 11.0), 13.0), (Vec2::new(far * 0.6, 30.0), 25.0), (Vec2::new(far, 60.0), 20.0 + 0.05 * far - down)];
        let (roads, mut z, n) = by_hand(&rest);
        let way = laid(&roads, &mut z, n);
        let clear = way.iter().position(|p| p.1.y > LANES + RAMP + SHOULDER).unwrap();
        for (s, p, z) in &way[..(clear as f32 * on_it) as usize] {
            let hw = 20.0 + 0.05 * p.x;
            assert!((z - hw).abs() < 0.05, "a ramp to {far} m, {s:.0} m along at {p:?}: {:+.2} m off the highway", z - hw);
        }
        let (steep, _) = steepest(&way);
        let room = (way.last().unwrap().0 - clear as f32).max(1.0);
        assert!(steep < 0.175 && steep < (0.075f32).max(1.35 * (down + 1.0) / room), "a ramp to {far} m gets {:.1}% steep", steep * 100.0);
    }
}

/// A street the ramp passes over keeps its headroom, also where the ramp has
/// only just left the highway.
#[test]
fn a_ramp_still_clears_what_it_crosses() {
    let rest = [(Vec2::new(40.0, 11.0), 22.0), (Vec2::new(100.0, 40.0), 21.0), (Vec2::new(200.0, 90.0), 14.0), (Vec2::new(260.0, 130.0), 10.0)];
    let (mut roads, _, _) = by_hand(&rest);
    roads.add_polyline(&[Vec2::new(100.0, 25.0), Vec2::new(100.0, 200.0)], 1, 1);
    let height = |p: Vec2| rest.iter().find(|r| r.0.distance(p) < 0.5).map_or(if (p.x - 100.0).abs() < 0.5 && p.y > 20.0 { 16.0 } else { 20.0 + 0.05 * p.x }, |r| r.1);
    let mut z: Vec<f32> = roads.nodes.iter().map(|n| height(n.pos)).collect();
    let n = roads.node_near(Vec2::ZERO, 0.5).unwrap();
    assert_eq!(roads.grade_crossings().len(), 1, "it passes over the street");
    let way = laid(&roads, &mut z, n);
    let over = way.iter().min_by(|a, b| a.1.distance(Vec2::new(100.0, 40.0)).total_cmp(&b.1.distance(Vec2::new(100.0, 40.0)))).unwrap();
    assert!(over.2 >= 16.0 + 4.5, "{:.2} m over the street", over.2 - 16.0);
}

/// Where it comes down beside a street it joins at a sharp angle, it lies on
/// that too: a street that climbs away from the junction does not stand over
/// the ramp's lane.
#[test]
fn a_ramp_that_joins_a_street_at_a_sharp_angle_lies_beside_it() {
    let end = Vec2::new(300.0, 120.0);
    let rest = [(Vec2::new(40.0, 11.0), 22.0), (Vec2::new(150.0, 90.0), 20.0), (end, 18.0)];
    let (mut roads, _, _) = by_hand(&rest);
    // Back along the ramp, 24 degrees off it, climbing 10%.
    let far = Vec2::new(100.0, 105.0) + Vec2::new(-10.0, 62.0);
    roads.add_polyline(&[far, end, Vec2::new(500.0, 120.0)], 1, 1);
    let street = |p: Vec2| 18.0 + 0.10 * p.distance(end);
    let z0 = |p: Vec2| rest.iter().find(|r| r.0.distance(p) < 0.5).map_or(if p.y > 100.0 { if p.x > end.x { 18.0 } else { street(p) } } else { 20.0 + 0.05 * p.x }, |r| r.1);
    let mut z: Vec<f32> = roads.nodes.iter().map(|n| z0(n.pos)).collect();
    let n = roads.node_near(Vec2::ZERO, 0.5).unwrap();
    let way = laid(&roads, &mut z, n);
    let mut beside = 0;
    for (s, p, z) in &way {
        let (_, q) = project_on_segment(*p, far, end);
        if q.distance(*p) < 3.5 + RAMP {
            beside += 1;
            assert!((z - street(q)).abs() < 0.06, "{s:.0} m along at {p:?}: {:+.2} m off the street", z - street(q));
        }
    }
    assert!(beside > 12, "{beside} m beside it");
}

/// The line drawn taut between what it must pass over and under.
#[test]
fn a_taut_line_bends_only_where_it_must() {
    let s: Vec<f32> = (0..=10).map(|k| k as f32 * 10.0).collect();
    let free = (f32::NEG_INFINITY, f32::INFINITY);
    let mut band = vec![free; 11];
    (band[0], band[10]) = ((0.0, 0.0), (10.0, 10.0));
    assert!(taut(&s, &band).iter().zip(&s).all(|(z, s)| (z - s * 0.1).abs() < 1e-4), "straight with nothing in the way");
    band[3] = (6.0, f32::INFINITY);
    band[7] = (f32::NEG_INFINITY, 5.0);
    let z = taut(&s, &band);
    assert!((z[3] - 6.0).abs() < 1e-4 && (z[7] - 5.0).abs() < 1e-4, "over the one and under the other: {z:?}");
    assert!((z[1] - 2.0).abs() < 1e-4 && (z[5] - 5.5).abs() < 1e-4 && (z[8] - 20.0 / 3.0).abs() < 1e-4, "straight between them: {z:?}");
    // A bend, evened out over as much to either side.
    let (s, v) = ([0.0, 10.0, 20.0], [0.0, 0.0, 10.0]);
    assert!((mean(&s, &v, 10.0, 6.0) - 1.5).abs() < 1e-4 && mean(&s, &v, 4.0, 6.0).abs() < 1e-4 && (mean(&s, &v, 16.0, 4.0) - 6.0).abs() < 1e-4);
}

/// A street that leaves the highway is laid by the same rule beside it, and has
/// its own heights again as soon as it can: it is not the ramp to regrade a
/// whole hillside street for.
#[test]
fn a_street_off_the_highway_is_left_alone_further_on() {
    let far: Vec<(Vec2, f32)> = (1..=14).map(|k| (Vec2::new(4.0 * k as f32, 40.0 * k as f32), if k < 7 { 12.0 } else { 12.0 + 9.0 * (k - 7) as f32 })).collect();
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 3, 0);
    let points: Vec<Vec2> = std::iter::once(Vec2::ZERO).chain(far.iter().map(|r| r.0)).collect();
    roads.add_polyline(&points, 1, 1);
    let mut z: Vec<f32> = roads.nodes.iter().map(|n| far.iter().find(|r| r.0.distance(n.pos) < 0.5).map_or(20.0, |r| r.1)).collect();
    let before = z.clone();
    let n = roads.node_near(Vec2::ZERO, 0.5).unwrap();
    let first = roads.off_highway(n).next().expect("the street");
    let least = vec![f32::NEG_INFINITY; z.len()];
    let inner = off_highways(&flat_world().landscape, &roads, &mut z, &least, 0.0, &[]);
    let height = |sid: SegmentId, t: f32| crate::landscape::height_between(z[roads.segment(sid).a.0 as usize], inner.get(&sid).map_or(&[], |v| v.as_slice()), z[roads.segment(sid).b.0 as usize], t);
    let forward = roads.segment(first).a == n;
    let len = far[0].0.length();
    for k in 0..=8 {
        let t = k as f32 / len;
        assert!((height(first, if forward { t } else { 1.0 - t }) - 20.0).abs() < 0.02, "level with the highway {k} m along");
    }
    // 8 m down at 11% takes some 73 m from there.
    for (k, r) in far.iter().enumerate() {
        let i = roads.node_near(r.0, 0.5).unwrap().0 as usize;
        if k >= 2 {
            assert_eq!(z[i], before[i], "point {k} of the street, {:.0} m from the highway, stays at {}", r.0.length(), before[i]);
        }
    }
}
