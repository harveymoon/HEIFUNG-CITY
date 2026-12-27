//! [r45-raised] What leaves a highway or a street stays on its surface until it
//! is clear of it, and is no steeper than it must be from there.

use super::way_ends::{mean, taut, Town};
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

/// `Town::settle` for it on flat land.
fn settled(roads: &RoadNetwork, z: &mut [f32]) -> super::way_ends::Inner {
    let land = flat_world().landscape;
    let crossings = roads.grade_crossings();
    let to_clear: Vec<_> = crossings.iter().map(|c| (c, 4.5)).collect();
    let least = vec![f32::NEG_INFINITY; z.len()];
    Town { land: &land, roads, least: &least, floor: 0.0, crossings: &to_clear }.settle(z, None)
}

/// The heights along the exit then.
fn laid(roads: &RoadNetwork, z: &mut Vec<f32>, n: NodeId) -> Vec<(f32, Vec2, f32)> {
    let ends: Vec<(usize, f32)> = z.iter().copied().enumerate().filter(|&(k, _)| roads.street_degree(NodeId(k as u32)) != 2).collect();
    let inner = settled(roads, z);
    for (k, was) in ends {
        assert_eq!(z[k], was, "a junction or an end stays where it is");
    }
    let height = |sid: SegmentId, t: f32| crate::landscape::height_between(z[roads.segment(sid).a.0 as usize], inner.get(&sid).map_or(&[], |v| v.as_slice()), z[roads.segment(sid).b.0 as usize], t);
    along(roads, &height, n)
}

/// It follows a highway that climbs, whatever its own points were given. The
/// less room there is, the steeper it gets, and past `RAMP`'s most it leaves the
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
    // Back along the ramp, 10 degrees off it (so that they part only where the
    // street climbs already), climbing 10%.
    let far = Vec2::new(100.0, 117.0);
    roads.add_polyline(&[far, end, Vec2::new(500.0, 120.0)], 1, 1);
    let street = |p: Vec2| 18.0 + 0.10 * p.distance(end);
    let z0 = |p: Vec2| rest.iter().find(|r| r.0.distance(p) < 0.5).map_or(if p.y > 100.0 { if p.x > end.x { 18.0 } else { street(p) } } else { 20.0 + 0.05 * p.x }, |r| r.1);
    let mut z: Vec<f32> = roads.nodes.iter().map(|n| z0(n.pos)).collect();
    let n = roads.node_near(Vec2::ZERO, 0.5).unwrap();
    // [r46-tables] The street as it is laid itself: level by the junction, and
    // on its own heights again further on.
    let junction = roads.node_near(end, 0.5).unwrap();
    let sid = roads.streets_at(junction).find(|&s| roads.away_dir(s, junction).dot((far - end).normalize()) > 0.999).expect("the street");
    let (inner, seg) = (settled(&roads, &mut z.clone()), roads.segment(sid));
    let height = |t: f32| crate::landscape::height_between(z0(roads.node(seg.a).pos), inner.get(&sid).map_or(&[], |v| v.as_slice()), z0(roads.node(seg.b).pos), t);
    let way = laid(&roads, &mut z, n);
    let (mut beside, mut climbs) = (0, 0.0f32);
    for (s, p, z) in &way {
        let (a, b) = roads.segment_points(sid);
        let (t, q) = project_on_segment(*p, a, b);
        if q.distance(*p) < 3.5 + RAMP {
            beside += 1;
            climbs = climbs.max(height(t) - 18.0);
            assert!((z - height(t)).abs() < 0.06, "{s:.0} m along at {p:?}: {:+.2} m off the street", z - height(t));
        }
    }
    assert!(beside > 12 && climbs > 0.1, "{beside} m beside it, where it climbs {climbs:.2} m");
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
    let inner = Town { land: &flat_world().landscape, roads: &roads, least: &least, floor: 0.0, crossings: &[] }.settle(&mut z, None);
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

/// A footpath from a street to a deck, or up a hill: over the street and its
/// sidewalk it lies on them, and its stairs begin behind them. (They stood in
/// the middle of the lanes, and were 5 m up at the curb.)
#[test]
fn a_paths_stairs_begin_behind_the_sidewalk() {
    let mut w = flat_world();
    w.add_road(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    let deck = [Vec2::new(0.0, 0.0), Vec2::new(0.0, 28.0), Vec2::new(0.0, 90.0)];
    // One that crosses the street at a slant, 20 degrees off it.
    let slant = Vec2::from_angle(20f32.to_radians());
    let along = [Vec2::new(60.0, 0.0), Vec2::new(60.0, 0.0) + slant * 60.0, Vec2::new(60.0, 0.0) + slant * 60.0 + Vec2::new(0.0, 60.0)];
    for points in [&deck, &along] {
        w.project = None;
        w.economy.treasury = 1e9;
        w.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: RoadKind::Path, elevation: vec![0.0, 7.0, 7.0], car_only: None });
        w.try_implement().expect("built");
        let n = w.roads.node_near(points[0], 0.5).expect("its end");
        let first = w.roads.node(n).segments.iter().copied().find(|&s| w.roads.segment(s).alive && w.roads.segment(s).kind == RoadKind::Path).expect("the path");
        let (seg, (a, b)) = (w.roads.segment(first).clone(), w.roads.segment_points(first));
        let corridor = w.roads.streets_at(n).map(|s| w.roads.segment(s).corridor_half_width()).fold(0.0, f32::max);
        let (len, forward) = (a.distance(b), seg.a == n);
        let height = |d: f32| w.road_height(first, if forward { d / len } else { 1.0 - d / len });
        let (mut over, mut steepest) = (0, 0.0f32);
        for k in 0..(len * 2.0) as i32 {
            let d = k as f32 * 0.5;
            let p = if forward { a.lerp(b, d / len) } else { b.lerp(a, d / len) };
            if p.y.abs() < corridor {
                over += 1;
                assert!(height(d).abs() < 0.02, "{d} m along, {:.1} m from the middle of the street, it is {:+.2} m over it", p.y, height(d));
            }
            steepest = steepest.max((height(d + 0.5) - height(d)) / 0.5);
        }
        assert!(over > 8, "{over}");
        let room = len - corridor / ((b - a) / len).y.abs();
        assert!((height(len) - 7.0).abs() < 0.01 && steepest < 1.25 * 7.0 / room, "evenly up to the deck, {steepest:.2} at the steepest over {room:.0} m");
    }
}

/// Two streets that part at a sharp angle, the one climbing and the other
/// falling away: as long as they overlap the lesser lies on the greater, and
/// further on it has its own heights again. (It lay across the other's lanes
/// like a step.)
#[test]
fn streets_that_part_at_a_sharp_angle_share_their_surface() {
    let out = Vec2::from_angle(25f32.to_radians());
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::ZERO, Vec2::new(200.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::ZERO, out * 40.0, out * 80.0, out * 160.0, out * 240.0], 1, 1);
    let greater = |x: f32| 10.0 + 0.06 * x;
    let mut z: Vec<f32> = roads.nodes.iter().map(|n| if n.pos.y.abs() < 0.5 { greater(n.pos.x) } else { 10.0 - 0.06 * n.pos.length() }).collect();
    let before = z.clone();
    let n = roads.node_near(Vec2::ZERO, 0.5).unwrap();
    let least = vec![f32::NEG_INFINITY; z.len()];
    let inner = Town { land: &flat_world().landscape, roads: &roads, least: &least, floor: 0.0, crossings: &[] }.settle(&mut z, None);
    for (k, node) in roads.nodes.iter().enumerate() {
        if node.pos.y.abs() < 0.5 || node.pos.length() > 159.0 {
            assert_eq!(z[k], before[k], "the greater street, and the lesser from 160 m on, stay as they were: {:?}", node.pos);
        }
    }
    let first = roads.streets_at(n).find(|&s| roads.away_dir(s, n).dot(out) > 0.99).expect("the lesser street");
    // The greater one as it is laid now: level by the junction.
    let beside = roads.streets_at(n).find(|&s| roads.away_dir(s, n).dot(Vec2::X) > 0.999).expect("the greater street");
    let greater = |x: f32| {
        let (seg, (a, b)) = (roads.segment(beside), roads.segment_points(beside));
        crate::landscape::height_between(z[seg.a.0 as usize], inner.get(&beside).map_or(&[], |v| v.as_slice()), z[seg.b.0 as usize], project_on_segment(Vec2::new(x, 0.0), a, b).0)
    };
    let on = |s: f32| {
        // Along its first two pieces, 40 m each.
        let sid = if s < 40.0 { first } else { roads.streets_at(roads.node_near(out * 40.0, 0.5).unwrap()).find(|&o| o != first).unwrap() };
        let (a, b) = roads.segment_points(sid);
        let (t, seg) = (project_on_segment(out * s, a, b).0, roads.segment(sid));
        crate::landscape::height_between(z[seg.a.0 as usize], inner.get(&sid).map_or(&[], |v| v.as_slice()), z[seg.b.0 as usize], t)
    };
    for k in 0..64 {
        let s = k as f32 * 0.5;
        assert!((on(s) - greater((out * s).x)).abs() < 0.03, "{s} m along it is {:+.2} m off the greater street beside it", on(s) - greater((out * s).x));
    }
    let steepest = (0..76).map(|k| (on(k as f32 + 4.0) - on(k as f32)).abs() / 4.0).fold(0.0, f32::max);
    assert!(steepest < 0.15, "a little steeper than it was: {steepest:.3}");
}

/// How high the arms of junction `n` lie over it `s` meters out, each with how
/// far it is to be level.
fn arms_at(w: &World, n: NodeId, s: f32) -> Vec<(SegmentId, f32, f32)> {
    let roads = &w.roads;
    let over = |sid: SegmentId| {
        let ((a, b), from_a) = (roads.segment_points(sid), roads.segment(sid).a == n);
        let t = s / a.distance(b);
        w.road_height(sid, if from_a { t } else { 1.0 - t }) - w.road_height(sid, if from_a { 0.0 } else { 1.0 })
    };
    roads.streets_at(n).map(|sid| (sid, over(sid), crate::walk::level_reach(roads, n, sid))).collect()
}

/// [r46-tables] Where two streets cross on a hillside the junction is level as
/// far as its corners and crosswalks go; its streets climb from there, a little
/// steeper than the land for a while, and lie on it again further on. (They
/// climbed from the very middle, each at its own grade: at a corner they share,
/// one lay up to 2.8 m over the other.)
#[test]
fn a_junction_on_a_hill_is_level_to_its_corners() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.2);
    w.add_road(&[at - Vec2::Y * 130.0, at + Vec2::Y * 130.0], 1, 1);
    w.add_road(&[at - Vec2::X * 130.0, at + Vec2::X * 130.0], 2, 2);
    let n = w.roads.node_near(at, 1.0).expect("the junction");
    assert_eq!(w.roads.street_degree(n), 4);
    for s in 0..20 {
        for (sid, over, level) in arms_at(&w, n, s as f32) {
            assert!(level > 12.0, "past the corners and the crosswalks: {level}");
            assert!(s as f32 > level || over.abs() < 0.02, "{sid:?} is {over:+.2} m over the junction {s} m out");
        }
    }
    let up = w.roads.streets_at(n).filter(|&s| w.roads.away_dir(s, n).x.abs() < 0.1).collect::<Vec<_>>();
    assert_eq!(up.len(), 2);
    for sid in up {
        let ((a, b), from_a) = (w.roads.segment_points(sid), w.roads.segment(sid).a == n);
        let h = |s: f32| w.road_height(sid, if from_a { s / a.distance(b) } else { 1.0 - s / a.distance(b) });
        let steepest = (0..126).map(|k| (h(k as f32 + 4.0) - h(k as f32)).abs() / 4.0).fold(0.0, f32::max);
        assert!((0.2..0.31).contains(&steepest), "a little steeper than the land: {steepest:.3}");
        let p = w.roads.node(n).pos.lerp(if from_a { b } else { a }, 100.0 / a.distance(b));
        assert!((h(100.0) - w.landscape.height(p)).abs() < 0.3, "100 m on it lies on the land again: {:+.2}", h(100.0) - w.landscape.height(p));
    }
}

/// [r47-small] And where a street up a hillside crosses a track, it is level as far as the
/// ballast and the stop lines go. (It climbed on across the rails, which lay in the asphalt
/// on one side and over it on the other.)
#[test]
fn a_street_on_a_hill_is_level_across_a_track() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    for (angle, lanes) in [(90.0f32, 1u8), (62.0, 2), (118.0, 1)] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, 0.15);
        let (cos, d) = (angle.to_radians().cos().abs(), Vec2::from_angle(angle.to_radians()));
        w.add_gesture(Gesture::Road { points: vec![at - Vec2::X * 150.0, at + Vec2::X * 150.0], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Rail, elevation: Vec::new(), car_only: None });
        w.implement();
        w.add_road(&[at - d * 140.0, at + d * 140.0], lanes, lanes);
        let n = w.roads.node_near(at, 1.0).expect("the crossing");
        assert!(crate::level_crossing::at(&w.roads, n).is_some(), "a street over a track");
        let half = crate::level_crossing::rail_half_at(&w.roads, n);
        for s in 0..20 {
            let arms = arms_at(&w, n, s as f32);
            assert_eq!(arms.len(), 2);
            for (sid, over, level) in arms {
                let ballast = (half + w.roads.segment(sid).corridor_half_width() * cos) / d.y;
                assert!(level > ballast - 0.01 && level > (half + 3.2) / d.y, "past the ballast ({ballast:.1} m) and the stop line: {level:.1}");
                assert!(s as f32 > level || over.abs() < 0.03, "at {angle} degrees the street is {over:+.2} m over the track {s} m out");
            }
        }
        assert!(arms_at(&w, n, 60.0).iter().all(|a| a.1.abs() > 4.0), "and climbs from there");
    }
}

/// [r47-small] Also where a curve begins right behind the track and ends beside a greater
/// street, at a sharp angle. (The street was laid from there, but not as far back as the
/// track: at DC2's crossing it fell away under the rails by 0.8 m.)
#[test]
fn a_street_that_curves_away_from_a_track_is_level_there() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.1);
    let toward = |deg: f32| Vec2::from_angle(deg.to_radians());
    let mut line = vec![at - Vec2::Y * 120.0, at + Vec2::Y * 2.0];
    for k in 1..=5 {
        line.push(line[k] + toward(90.0 + k as f32 * 10.0) * 5.5);
    }
    let fork = line[6] + toward(140.0) * 75.0;
    line.push(fork);
    w.add_gesture(Gesture::Road { points: vec![at - Vec2::X * 150.0, at + Vec2::X * 150.0], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Rail, elevation: Vec::new(), car_only: None });
    w.implement();
    w.add_road(&[fork - Vec2::X * 130.0, fork + Vec2::X * 130.0], 2, 2);
    w.add_road(&line, 1, 1);
    let fork = w.roads.node_near(fork, 1.0).expect("the fork");
    assert_eq!(w.roads.street_degree(fork), 3);
    let n = w.roads.node_near(at, 0.5).expect("the crossing");
    let level = w.roads.streets_at(n).map(|s| crate::walk::level_reach(&w.roads, n, s)).fold(f32::MAX, f32::min);
    assert!(level > 8.0, "past the ballast and the stop line: {level:.1}");
    line[0] = at;
    let z = |s: f32| {
        let (sid, t, _) = w.roads.nearest_street(crate::geom::point_along(&line, s).0).expect("the street");
        w.road_height(sid, t)
    };
    for s in (0..level as i32).map(|s| s as f32) {
        assert!((z(s) - z(0.0)).abs() < 0.03, "{s} m along the curve it is {:+.2} m over the track, level for {level:.1}", z(s) - z(0.0));
    }
    assert!(z(50.0) - z(0.0) > 1.5, "and climbs from there: {:+.2}", z(50.0) - z(0.0));
}

/// [r47-small] And a track that climbs lies level across a street, out to the back of its
/// sidewalks, and is back at its own height some way on. (Its rails ended up to 0.2 m over
/// or under those that lie in the road.)
#[test]
fn a_track_that_climbs_is_level_across_a_street() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    for angle in [90.0f32, 62.0] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, 0.02);
        let d = Vec2::from_angle((90.0 - angle).to_radians());
        w.add_gesture(Gesture::Road { points: vec![at - Vec2::Y * 150.0, at + Vec2::Y * 150.0], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Rail, elevation: Vec::new(), car_only: None });
        w.implement();
        w.add_road(&[at - d * 140.0, at + d * 140.0], 2, 2);
        let n = w.roads.node_near(at, 1.0).expect("the crossing");
        let street = w.roads.streets_at(n).next().expect("its street");
        let back = (w.roads.segment(street).corridor_half_width() + crate::level_crossing::rail_half_at(&w.roads, n) * d.y.abs()) / d.x;
        let z = |s: f32| {
            let p = at + Vec2::Y * s;
            let here = |sid: SegmentId| {
                let (a, b) = w.roads.segment_points(sid);
                let (t, q) = project_on_segment(p, a, b);
                (q.distance(p) < 0.1).then(|| w.road_height(sid, t))
            };
            w.roads.alive_segments().filter(|(_, r)| r.is_rail()).find_map(|(sid, _)| here(sid)).expect("the track")
        };
        for side in [-1.0f32, 1.0] {
            for s in (0..100).map(|s| s as f32) {
                let (over, on) = (z(side * s) - z(0.0), z(side * (s + 1.0)) - z(side * s));
                assert!(s > back || over.abs() < 0.01, "at {angle} degrees it is {over:+.2} m over the street {s} m out, of {back:.1}");
                assert!(on.abs() < 0.032, "no steeper than trains climb: {on:+.3} at {s} m");
            }
            let far = z(side * 90.0) - z(0.0);
            assert!((far - side * 1.8).abs() < 0.05, "back at its own height: {far:+.2}");
        }
    }
}

/// [r46-tables] And in a town of short blocks up a hill, where a street has
/// little room between its junctions: nobody's lane steps down at a corner, and
/// no block gets so steep that a car cannot climb it.
#[test]
fn short_blocks_on_a_hill_have_no_steps_in_their_junctions() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.18);
    for k in -2..=2 {
        let o = k as f32 * 60.0;
        w.add_road(&[at + Vec2::new(o, -120.0), at + Vec2::new(o, 120.0)], 1, 1);
        w.add_road(&[at + Vec2::new(-120.0, o), at + Vec2::new(120.0, o)], 1, 1);
    }
    let mut junctions = 0;
    for (k, node) in w.roads.nodes.iter().enumerate().filter(|(_, x)| x.pos.distance(at) < 200.0) {
        let n = NodeId(k as u32);
        if w.roads.street_degree(n) < 3 {
            continue;
        }
        junctions += 1;
        // At the corners, half a street's width out (and a little).
        let over: Vec<f32> = arms_at(&w, n, 5.5).into_iter().map(|a| a.1).collect();
        let (lo, hi) = over.iter().fold((f32::MAX, f32::MIN), |r, h| (r.0.min(*h), r.1.max(*h)));
        assert!(hi - lo < 0.1, "a step of {:.2} m at the corner of {:?}: {over:.2?}", hi - lo, node.pos);
        for (sid, ..) in arms_at(&w, n, 0.0) {
            let (a, b) = w.roads.segment_points(sid);
            let len = a.distance(b);
            let steepest = (0..(len / 2.0) as usize).map(|k| k as f32 * 2.0).map(|s| (w.road_height(sid, ((s + 2.0) / len).min(1.0)) - w.road_height(sid, s / len)).abs() / 2.0).fold(0.0, f32::max);
            assert!(steepest < 0.3, "a block of {len:.0} m climbs {:.0}%", steepest * 100.0);
        }
    }
    assert!(junctions >= 16, "{junctions}");
}

/// [r46-tables] A street that goes up a hill in hairpins is level as far as its
/// two legs lie on one another inside each bend, and climbs between them: whoever
/// takes the inside is as high before the middle of the bend as behind it. (The
/// two legs lay at the heights each had by itself: a car jumped up to 2.4 m.)
#[test]
fn a_street_up_a_hill_is_level_inside_its_hairpins() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    for (lanes, across, up) in [(1u8, 45.0f32, 30.0f32), (2, 60.0, 45.0)] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, 0.2);
        let points: Vec<Vec2> = (0..6).map(|k| at + Vec2::new(if k % 2 == 0 { -across } else { across }, (k as f32 - 2.5) * up)).collect();
        w.add_road(&points, lanes, lanes);
        let half = lanes as f32 * crate::roads::LANE_WIDTH + SHOULDER;
        for p in &points[1..5] {
            let n = w.roads.node_near(*p, 1.0).expect("a bend");
            let legs: Vec<SegmentId> = w.roads.streets_at(n).collect();
            let &[a, b] = legs.as_slice() else { panic!("{} streets at {p:?}", legs.len()) };
            let (u, v) = (w.roads.away_dir(a, n), w.roads.away_dir(b, n));
            let middle = (u + v).normalize();
            // Where a car as far to the inside as this passes from the one to the other.
            for k in 0..=10 {
                let side = half * k as f32 / 10.0;
                let q = *p + middle * (side / middle.perp_dot(u).abs());
                let [za, zb] = [a, b].map(|sid| {
                    let (from, to) = w.roads.segment_points(sid);
                    w.road_height(sid, project_on_segment(q, from, to).0)
                });
                assert!((za - zb).abs() < 0.1, "{lanes} lanes each way: {side:.1} m to the inside the legs of the bend at {p:?} are {:.2} m apart", za - zb);
            }
            for sid in [a, b] {
                let (from, to) = w.roads.segment_points(sid);
                let len = from.distance(to);
                let steepest = (0..(len / 2.0) as usize).map(|k| k as f32 * 2.0).map(|s| (w.road_height(sid, ((s + 2.0) / len).min(1.0)) - w.road_height(sid, s / len)).abs() / 2.0).fold(0.0, f32::max);
                assert!((0.06..0.18).contains(&steepest), "and a leg of {len:.0} m climbs {:.0}%", steepest * 100.0);
            }
        }
    }
}

/// [r46-tables] Whoever goes around a bend of a hill street, gentle or sharp, in a
/// lane or on the sidewalk, on the inside or the outside, goes evenly up or down.
/// (Everybody was as high as the nearer leg: in the middle of the bend that is
/// another one from one step to the next, and they hopped by up to half a meter in
/// a gentle bend and up to 2.4 m in a sharp one.)
#[test]
fn whoever_goes_around_a_bend_on_a_hill_goes_evenly_up_or_down() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    let mut most = 0.0f32;
    for (turn, lanes) in [(12.0f32, 1u8), (35.0, 1), (55.0, 1), (55.0, 2), (80.0, 1), (130.0, 2)] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, 0.12);
        let (d0, d1) = (Vec2::Y, Vec2::from_angle(turn.to_radians()).rotate(Vec2::Y));
        w.add_road(&[at - d0 * 120.0, at, at + d1 * 120.0], lanes, lanes);
        let n = w.roads.node_near(at, 1.0).expect("a bend");
        assert_eq!(w.roads.street_degree(n), 2);
        let half = lanes as f32 * crate::roads::LANE_WIDTH + SHOULDER;
        for side in [1.75, half - SHOULDER * 0.5, half + crate::zoning::SIDEWALK * 0.55].into_iter().flat_map(|o| [o, -o]) {
            // The line so far to the right: around the outside, or to where the
            // lines beside the two legs meet on the inside.
            let beside = |d: Vec2, along: f32| at + d * along + d.perp() * side;
            let meet = side * (turn.to_radians() * 0.5).tan();
            let line = [beside(d0, -60.0), beside(d0, -meet.max(0.0)), beside(d1, meet.max(0.0)), beside(d1, 60.0)];
            let mut last: Option<(Vec2, f32)> = None;
            for leg in line.windows(2) {
                let steps = (leg[0].distance(leg[1]) / 0.25).ceil().max(1.0) as usize;
                for p in (0..=steps).map(|k| leg[0].lerp(leg[1], k as f32 / steps as f32)) {
                    let z = w.paved_at(p, w.ground_height(p)).expect("on the street").0;
                    if let Some((q, before)) = last.replace((p, z)) {
                        let hop = (z - before).abs();
                        most = most.max(hop / q.distance(p).max(0.25));
                        assert!(hop < 0.4 * q.distance(p).max(0.05), "a turn of {turn} degrees, {side:.1} m beside the middle: {hop:.2} m from {q:?} to {p:?}");
                    }
                }
            }
        }
    }
    assert!(most > 0.1, "it climbs: {most:.2}");
}

/// [r46-bends] And on a street as the road tool lays it, its corners curves: one bend or a
/// zigzag up the hill, on every line along it from the one sidewalk to the other.
#[test]
fn a_street_laid_by_the_road_tool_is_climbed_evenly_around_its_bends() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    use crate::{roads::RoadKind, world::DrawRequest};
    let bend = |turn: f32| vec![Vec2::Y * -120.0, Vec2::ZERO, Vec2::from_angle(turn.to_radians()).rotate(Vec2::Y) * 120.0];
    let zigzag = |across: f32, up: f32| (0..6).map(|k| Vec2::new(if k % 2 == 0 { -across } else { across }, (k as f32 - 2.5) * up)).collect::<Vec<_>>();
    for (clicks, lanes, slope) in [(bend(35.0), 1u8, 0.15f32), (bend(90.0), 1, 0.15), (bend(130.0), 1, 0.15), (bend(165.0), 1, 0.12), (bend(130.0), 2, 0.1), (zigzag(45.0, 30.0), 1, 0.2), (zigzag(70.0, 60.0), 2, 0.15)] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, slope);
        let points: Vec<Vec2> = clicks.iter().map(|p| at + *p).collect();
        let what = format!("{lanes} lanes each way, {clicks:?}, a slope of {slope}");
        let road = w.plan_road(&DrawRequest::new(points.clone(), vec![0.0; points.len()], RoadKind::Street, lanes, lanes, None)).unwrap_or_else(|no| panic!("{what}: {}", no.why));
        let line = road.built.clone();
        w.add_planned_road(road);
        w.implement();
        // Where the lines so far to the right of two pieces meet, at every point.
        let way = |k: usize| (line[k + 1] - line[k]).normalize();
        let beside = |side: f32| -> Vec<Vec2> {
            let last = line.len() - 1;
            (0..=last)
                .map(|k| {
                    let (u, v) = (way(k.saturating_sub(1)), way(k.min(last - 1)));
                    line[k] + (u.perp() + v.perp()) * (side / (1.0 + u.dot(v)))
                })
                .collect()
        };
        let half = lanes as f32 * crate::roads::LANE_WIDTH + SHOULDER;
        let mut climbs = (f32::MAX, f32::MIN);
        for side in [0.0, 1.75, half - SHOULDER * 0.5, half + crate::zoning::SIDEWALK * 0.55].into_iter().flat_map(|o| [o, -o]) {
            let mut last: Option<(Vec2, f32)> = None;
            for leg in beside(side).windows(2) {
                let steps = (leg[0].distance(leg[1]) / 0.25).ceil().max(1.0) as usize;
                for p in (0..=steps).map(|k| leg[0].lerp(leg[1], k as f32 / steps as f32)) {
                    // (About as high as a step before, as whoever walks there is: the widest
                    // zigzag runs along the edge of the deep cutting the map's own tracks lie in
                    // under this hill, and right beside it the ground is meters lower.)
                    let about = last.map_or_else(|| w.ground_height(line[0]), |l| l.1);
                    let z = w.paved_at(p, about).unwrap_or_else(|| panic!("{what}: no street at {p:?}")).0;
                    climbs = (climbs.0.min(z), climbs.1.max(z));
                    if let Some((q, before)) = last.replace((p, z)) {
                        let hop = (z - before).abs();
                        assert!(hop < 0.45 * q.distance(p).max(0.05), "{what}: {side:.1} m beside the middle it goes {hop:.2} m up or down from {q:?} to {p:?}");
                    }
                }
            }
        }
        let rise = points.iter().map(|p| slope * (p.y - at.y)).fold((f32::MAX, f32::MIN), |a, z| (a.0.min(z), a.1.max(z)));
        assert!(climbs.1 - climbs.0 > 0.7 * (rise.1 - rise.0), "{what}: it climbs the hill: {climbs:?} for {rise:?}");
    }
}

/// [r46-tables] A ramp from a junction to a deck makes up what it lies level at the junction
/// all the way up. (It did right behind the crosswalk: drawn at 7% it began with 14.)
#[test]
fn a_ramp_from_a_junction_climbs_evenly() {
    for lanes in [1u8, 2] {
        for len in [100.0f32, 140.0] {
            let mut w = flat_world();
            build(&mut w, &[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], (1, 1), &[]);
            build(&mut w, &[Vec2::ZERO, Vec2::new(0.0, len), Vec2::new(0.0, len + 100.0)], (lanes, lanes), &[0.0, 7.0, 7.0]);
            let height = |y: f32| {
                let (sid, t, _) = w.roads.nearest_street(Vec2::new(0.0, y)).expect("the ramp");
                w.road_height(sid, t)
            };
            assert!((height(len) - 7.0).abs() < 0.3 && height(8.0) < 0.05, "from the ground to its deck: {} {}", height(8.0), height(len));
            let steepest = (0..len as usize - 4).map(|y| (height(y as f32 + 4.0) - height(y as f32)) / 4.0).fold(0.0, f32::max);
            assert!(steepest < 1.2 * 7.0 / (len - 14.0), "{lanes} lanes each way, {len} m: {:.1}%", steepest * 100.0);
        }
    }
}

/// [r46-tables] Between two turns right back on itself a street climbs with its hill. (It
/// was level nearly all the way from the one to the other, and up to 6 m off the land.)
#[test]
fn a_street_that_turns_right_back_climbs_with_its_hill() {
    use crate::world::hillside_tests::{dry_spot, hilly_world, plane};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.2);
    let points: Vec<Vec2> = (0..6).map(|k| at + Vec2::new(if k % 2 == 0 { -45.0 } else { 45.0 }, (k as f32 - 2.5) * 7.9)).collect();
    w.add_road(&points, 1, 1);
    for p in &points {
        let n = w.roads.node_near(*p, 1.0).expect("a turn");
        let off = w.road_z[n.0 as usize] - w.landscape.height(*p);
        assert!(off.abs() < 1.2, "{off:+.2} m off the land at {p:?}");
    }
}
