//! [r46-bends] No road of the player's turns more sharply than it can, however it is made:
//! drawn straight or curved, on from another road's end, over a junction, or bent by hand.

use super::*;
use crate::plan::{sample_curve, sample_curve_levels};
use crate::roads::{drivable, turn, WaySpec, KINK, STREET_CORNER};
use crate::world::test_util::TestCity;

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn city() -> World {
    TestCity::flat().quiet().treasury(1e9).build()
}

fn street(points: &[Vec2], lanes: (u8, u8)) -> DrawRequest {
    DrawRequest::new(points.to_vec(), vec![0.0; points.len()], RoadKind::Street, lanes.0, lanes.1, None)
}

fn lay(w: &mut World, req: &DrawRequest) -> GestureId {
    let road = w.plan_road(req).unwrap_or_else(|no| panic!("{}", no.why));
    w.add_planned_road(road)
}

fn line(w: &World, id: GestureId) -> Vec<Vec2> {
    w.gesture(id).expect("the road").road_polyline()
}

/// The sharpest it turns on a point, radians.
fn sharpest(line: &[Vec2]) -> f32 {
    line.windows(3).map(|p| turn(p[1] - p[0], p[2] - p[1]).abs()).fold(0.0, f32::max)
}

/// How far the second line turns off the first where it goes on from its end, radians.
fn turns_off(first: &[Vec2], second: &[Vec2]) -> f32 {
    turn(first[first.len() - 1] - first[first.len() - 2], second[1] - second[0]).abs()
}

fn off(a: &[Vec2], b: &[Vec2]) -> f32 {
    a.iter().map(|p| crate::geom::distance_to_polyline(*p, b)).chain(b.iter().map(|p| crate::geom::distance_to_polyline(*p, a))).fold(0.0, f32::max)
}

/// Every corner a player can click, for a ramp up to the widest avenue: the road has a
/// curve it can take there, or the tool says where and why it is not laid. Laid again it
/// stays as it is.
#[test]
fn no_corner_drawn_is_sharper_than_the_road_can_turn() {
    let w = city();
    let (mut laid, mut refused) = (0, 0);
    for lanes in [(1, 0), (1, 1), (2, 2), (3, 0), (3, 3)] {
        let spec = WaySpec::new(RoadKind::Street, lanes.0, lanes.1, None);
        for degrees in (30..=180).step_by(15) {
            for (a, b) in [(30.0f32, 30.0f32), (30.0, 150.0), (80.0, 80.0), (150.0, 30.0), (200.0, 200.0)] {
                for level in [0.0, 8.0] {
                    let out = Vec2::from_angle((degrees as f32).to_radians());
                    let points = [v(-a, 40.0), v(0.0, 40.0), v(0.0, 40.0) + out * b];
                    let req = DrawRequest { levels: vec![level; 3], ..street(&points, lanes) };
                    let what = format!("{lanes:?}, {degrees} degrees, legs {a} and {b} m, {level} m up");
                    let road = match w.plan_road(&req) {
                        Ok(road) => road,
                        Err(no) => {
                            refused += 1;
                            assert!(no.why.contains("turns too sharply") || no.why.contains("runs into itself"), "{what}: {}", no.why);
                            assert!(no.at.is_some_and(|at| at.distance(points[1]) < 60.0 || at == points[2]), "{what}: marked at {:?}", no.at);
                            assert!(degrees >= 120 || a.min(b) < 40.0, "{what}: there is room for that: {}", no.why);
                            continue;
                        }
                    };
                    laid += 1;
                    let (built, levels) = (&road.built, &road.built_levels);
                    assert!(sharpest(built) <= KINK && drivable(built, levels, spec), "{what}: {built:?}");
                    assert_eq!((built[0], built[built.len() - 1]), (points[0], points[2]), "{what}: from end to end");
                    let again = w.plan_road(&DrawRequest { points: built.clone(), levels: levels.clone(), ..req }).expect("laid again");
                    assert!(off(&again.built, built) < 0.5, "{what}: {} m off when it is laid again", off(&again.built, built));
                }
            }
        }
    }
    assert!(laid > 400 && refused < laid / 4, "{laid} laid, {refused} refused");
}

/// The streets are what the plan shows: each point of a curve is a place of the network, and
/// none of its joints turns more than the plan does. (Points closer than `SNAP_RADIUS` became
/// one place: every other one of a two-lane street's was missing, and it turned by twice as
/// much at a time as shown.)
#[test]
fn a_curve_is_built_as_fine_as_it_is_planned() {
    for lanes in [(1, 0), (1, 1), (2, 2), (3, 3)] {
        for degrees in [30.0f32, 60.0, 90.0, 130.0] {
            let mut w = city();
            let id = lay(&mut w, &street(&[v(-150.0, 40.0), v(0.0, 40.0), v(0.0, 40.0) + Vec2::from_angle(degrees.to_radians()) * 150.0], lanes));
            w.implement();
            let planned = line(&w, id);
            let what = format!("{lanes:?}, {degrees} degrees: {planned:?}");
            let joints: Vec<f32> = (0..w.roads.nodes.len() as u32)
                .map(crate::roads::NodeId)
                .filter(|&n| w.roads.street_degree(n) == 2 && crate::geom::distance_to_polyline(w.roads.node(n).pos, &planned) < 0.1)
                .map(|n| {
                    let at = w.roads.node(n).pos;
                    let far: Vec<Vec2> = w.roads.streets_at(n).map(|s| w.roads.segment(s)).map(|s| w.roads.node(if s.a == n { s.b } else { s.a }).pos).collect();
                    turn(at - far[0], far[1] - at).abs()
                })
                .collect();
            assert_eq!(joints.len(), planned.len() - 2, "a place for every point, {what}");
            assert!(joints.iter().all(|&t| t <= sharpest(&planned) + 0.01), "{joints:?}, {what}");
        }
    }
}

/// A road that ends on its own start, or near it, is a loop: it closes there, and turns as
/// it does anywhere. One that ends right beside its start without a loop's three corners,
/// or too far off to close and too near for two ends, is not laid; nor a loop too tight.
#[test]
fn a_road_back_to_its_start_is_a_loop() {
    let w = city();
    let near = [0.0f32, 1.0, 2.9, 5.0, 8.9, 10.0, 14.0, 60.0];
    let (mut loops, mut refused) = (0, 0);
    for lanes in [(1, 0), (1, 1), (2, 2), (3, 3)] {
        let spec = WaySpec::new(RoadKind::Street, lanes.0, lanes.1, None);
        for corners in 2..=6usize {
            for size in [25.0f32, 60.0, 120.0, 200.0] {
                for (k, gap) in near.into_iter().enumerate() {
                    for curved in [false, true] {
                        // No two of its corners alike.
                        let corner = |i: usize| {
                            let (turned, out) = (0.12 * ((3 * i + k) % 5) as f32, 0.85 + 0.1 * ((2 * i + k) % 4) as f32);
                            Vec2::from_angle((i as f32 + turned) * std::f32::consts::TAU / corners as f32) * size * out
                        };
                        let mut points: Vec<Vec2> = (0..corners).map(corner).collect();
                        points.push(points[0] + Vec2::from_angle(k as f32) * gap);
                        let what = format!("{lanes:?}, {corners} corners, {size} m, back to {gap} m, curved: {curved}");
                        let road = match w.plan_road(&DrawRequest { curved, ..street(&points, lanes) }) {
                            Ok(road) => road,
                            Err(no) => {
                                refused += 1;
                                assert!(no.why.contains("turns too sharply") || no.why.contains("runs into itself"), "{what}: {}", no.why);
                                assert!(corners < 3 || size < 100.0 || lanes.0 > 1 || (9.0..11.0).contains(&gap), "{what}: there is room for that: {}", no.why);
                                continue;
                            }
                        };
                        let (built, n) = (&road.built, road.built.len());
                        // (A smooth curve is in longer pieces, and turns by more from one to the next.)
                        let smooth = matches!(road.gesture, Gesture::Road { curved: true, .. });
                        assert!((smooth || sharpest(built) <= KINK + 0.01) && drivable(built, &road.built_levels, spec), "{what}: {built:?}");
                        let between = built[0].distance(built[n - 1]);
                        assert!(between < 0.05 || between > 9.0, "{what}: {between} m from end to end");
                        if between < 0.05 {
                            loops += 1;
                            assert!(corners > 2 && gap < 9.0, "{what}: no loop was drawn");
                            let there = turn(built[0] - built[n - 2], built[1] - built[0]).abs();
                            assert!(there <= KINK + 0.01, "{what}: turns {there} where it closes: {built:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(loops > 300 && refused > 100, "{loops} loops, {refused} refused");
    // Built, it has no end anywhere.
    let mut w = city();
    let id = lay(&mut w, &street(&[v(300.0, 300.0), v(460.0, 300.0), v(460.0, 460.0), v(300.0, 460.0), v(302.0, 303.0)], (1, 1)));
    w.try_implement().expect("built");
    // (Its nodes: a point nearer than `SNAP_RADIUS` to the one before is laid onto that.)
    let line = line(&w, id);
    let on: Vec<NodeId> = (0..w.roads.nodes.len() as u32).map(NodeId).filter(|&n| w.roads.street_degree(n) > 0 && crate::geom::distance_to_polyline(w.roads.node(n).pos, &line) < 1.0).collect();
    assert!(on.len() >= 12, "{} nodes", on.len());
    for n in on {
        assert_eq!(w.roads.street_degree(n), 2, "an end of the loop at {}", w.roads.node(n).pos);
    }
}

/// A slight turn stays one, on a point, but not where it is squeezed in between two curves
/// (their ends turn there as well). And whatever curves a road has, laid again it is let be:
/// a change at one end of it moves nothing at the other.
#[test]
fn a_finished_road_stays_as_it_is() {
    use crate::roads::{around_corners, Drawn};
    let mut laid = 0;
    for lanes in [(1, 0), (1, 1), (2, 2)] {
        let spec = WaySpec::new(RoadKind::Street, lanes.0, lanes.1, None);
        for first in [-120.0f32, -60.0, 30.0, 90.0] {
            for slight in [&[-19.0f32][..], &[10.0], &[5.0], &[19.0, -19.0], &[12.0, 12.0, 12.0], &[-19.0, 6.0, 12.0]] {
                for then in [-90.0f32, -30.0, 60.0, 120.0] {
                    for leg in [6.0f32, 10.0, 17.0, 30.0, 45.0] {
                        let mut points = vec![v(-200.0, 0.0), v(0.0, 0.0)];
                        let mut way = v(1.0, 0.0);
                        for (turn, len) in std::iter::once((first, leg)).chain(slight.iter().map(|t| (*t, 0.8 * leg))).chain([(then, 200.0)]) {
                            way = Vec2::from_angle(turn.to_radians()).rotate(way);
                            points.push(points[points.len() - 1] + way * len);
                        }
                        let what = format!("{lanes:?}, {first} {slight:?} {then}, legs {leg} m");
                        let road = around_corners(&Drawn { points: &points, ..Default::default() }, spec);
                        if road.too_sharp.is_some() {
                            continue;
                        }
                        laid += 1;
                        assert!(sharpest(&road.points) <= KINK && drivable(&road.points, &[], spec), "{what}: {:?}", road.points);
                        let again = around_corners(&Drawn { points: &road.points, ..Default::default() }, spec);
                        let same = again.points.len() == road.points.len() && again.points.iter().zip(&road.points).all(|(a, b)| a.distance(*b) < 1e-3);
                        assert!(again.too_sharp.is_none() && same, "{what}: {:?} laid again is {:?}", road.points, again.points);
                    }
                }
            }
        }
    }
    assert!(laid > 1200, "{laid} laid");
}

/// A street drawn on from the end of another goes on in a curve; about square to it, the
/// two meet at a street corner, which is where a third may join later.
#[test]
fn a_street_goes_on_from_another_in_a_curve_or_at_a_street_corner() {
    for degrees in [10, 30, 45, 75, 90, 100, 120, 150, 180] {
        for backwards in [false, true] {
            let mut w = city();
            let first = lay(&mut w, &street(&[v(-200.0, 0.0), v(0.0, 0.0)], (1, 1)));
            let mut points = vec![v(0.0, 0.0), Vec2::from_angle((degrees as f32).to_radians()) * 200.0];
            if backwards {
                points.reverse();
            }
            let second = lay(&mut w, &street(&points, (1, 1)));
            let (first, mut second) = (line(&w, first), line(&w, second));
            if backwards {
                second.reverse();
            }
            let there = turns_off(&first, &second);
            assert_eq!(second[0], v(0.0, 0.0), "{degrees}: from the very end");
            if STREET_CORNER.contains(&(degrees as f32).to_radians()) {
                assert_eq!(second.len(), 2, "{degrees}: a street corner: {second:?}");
            } else {
                assert!(there <= KINK && sharpest(&second) <= KINK, "{degrees}: turns {there} there: {second:?}");
            }
            assert!(second[second.len() - 1].distance(Vec2::from_angle((degrees as f32).to_radians()) * 200.0) < 0.01);
        }
    }
}

/// A corner on another street is a junction and stays where it is; back the way it came no
/// road can turn there.
#[test]
fn a_corner_on_a_junction_stays_and_cannot_turn_back() {
    let mut w = city();
    lay(&mut w, &street(&[v(0.0, -200.0), v(0.0, 200.0)], (1, 1)));
    let bent = |degrees: f32| street(&[v(-150.0, 0.0), v(0.0, 0.0), Vec2::from_angle(degrees.to_radians()) * 150.0], (1, 1));
    let road = w.plan_road(&bent(60.0)).expect("a turn at a junction");
    assert_eq!(road.built, bent(60.0).points);
    let no = w.plan_road(&bent(150.0)).expect_err("too sharp");
    assert!(no.why.contains("cannot turn back on a junction"), "{}", no.why);
    assert_eq!(no.at, Some(v(0.0, 0.0)));
}

/// A curve stays one while it can be driven, and else is laid around its points.
#[test]
fn a_curve_too_tight_is_laid_around_its_points() {
    let w = city();
    let curve = |points: &[Vec2]| w.plan_road(&DrawRequest { curved: true, ..street(points, (1, 1)) });
    let wide = curve(&[v(0.0, 0.0), v(100.0, 40.0), v(200.0, 0.0)]).expect("laid");
    assert!(matches!(wide.gesture, Gesture::Road { curved: true, .. }));
    let points = [v(0.0, 0.0), v(100.0, 0.0), v(0.0, 6.0)];
    assert!(!drivable(&sample_curve(&points), &sample_curve_levels(&points, &[]), WaySpec::new(RoadKind::Street, 1, 1, None)));
    match curve(&points) {
        Ok(road) => {
            assert!(matches!(road.gesture, Gesture::Road { curved: false, .. }));
            assert!(sharpest(&road.built) <= KINK, "{:?}", road.built);
        }
        Err(no) => assert!(no.why.contains("runs into itself") || no.why.contains("turns too sharply"), "{}", no.why),
    }
}

/// The Edit tool takes hold of a rounded corner as one, wherever on its curve; it is laid
/// around the corner again where it is put, and not where the road could not turn.
#[test]
fn a_rounded_corner_is_moved_as_one() {
    let mut w = city();
    let id = lay(&mut w, &street(&[v(-200.0, 0.0), v(0.0, 0.0), v(0.0, 200.0)], (1, 1)));
    let drawn = line(&w, id);
    assert!(drawn.len() > 5, "{drawn:?}");
    for k in 2..drawn.len() - 2 {
        let plan = w.effective_plan().clone();
        let joint = w.joint_at(&plan, drawn[k], 2.0).expect("a point of the curve");
        let held = w.hold(&joint);
        assert_eq!(held.roads[&id].points().len(), 3, "from point {k}: the corner alone");
        let same = w.reshaped(held.moved(joint.at)).expect("as it is");
        assert!(off(&same[0].1.road_polyline(), &drawn) < 0.05, "from point {k}: put back where it was");
        let moved = w.reshaped(held.moved(joint.at + v(30.0, -40.0))).expect("moved");
        let line = moved[0].1.road_polyline();
        // (Drawn where no other street is.)
        let new = city().plan_road(&street(&[v(-200.0, 0.0), v(30.0, -40.0), v(0.0, 200.0)], (1, 1))).expect("drawn there").built;
        assert!(off(&line, &new) < 0.5, "from point {k}: as if drawn with its corner there: {line:?}, {new:?}");
        // Up in the air: the legs beside it climb to the corner and down again.
        let raised = w.reshaped(held.leveled(6.0)).expect("raised");
        let levels: Vec<f32> = (0..raised[0].1.points().len()).map(|i| raised[0].1.level(i)).collect();
        let top = levels.iter().copied().fold(0.0, f32::max);
        assert!((5.0..=6.01).contains(&top) && levels[0] == 0.0 && levels[levels.len() - 1] == 0.0, "{levels:?}");
    }
    let end = w.joint_at(w.effective_plan(), v(0.0, 200.0), 2.0).expect("its end");
    let no = w.reshaped(w.hold(&end).moved(v(-200.0, 6.0))).expect_err("back beside its start");
    assert!(no.why.contains("runs into itself"), "{}", no.why);
    assert_eq!(line(&w, id), drawn, "nothing is changed by asking");
}

/// Two streets that meet end to end, their joint moved: both turn there, half each.
#[test]
fn two_streets_end_to_end_bend_together() {
    let mut w = city();
    let a = lay(&mut w, &street(&[v(-200.0, 0.0), v(0.0, 0.0)], (1, 1)));
    let b = lay(&mut w, &street(&[v(0.0, 0.0), v(200.0, 0.0)], (1, 1)));
    w.try_implement().expect("built");
    let plan = w.effective_plan().clone();
    let held = w.hold(&w.joint_at(&plan, v(0.0, 0.0), 2.0).expect("their joint"));
    for up in [40.0f32, 80.0, 180.0, 400.0] {
        let roads: BTreeMap<GestureId, Gesture> = w.reshaped(held.moved(v(0.0, up))).expect("moved").into_iter().collect();
        let (first, second) = (roads[&a].road_polyline(), roads[&b].road_polyline());
        assert_eq!((first[first.len() - 1], second[0]), (v(0.0, up), v(0.0, up)));
        let there = turns_off(&first, &second);
        let corner = STREET_CORNER.contains(&(2.0 * (up / 200.0).atan()));
        assert!(corner || there <= KINK, "{up} m to the side: turns {there} at the joint");
        assert!(sharpest(&first).max(sharpest(&second)) <= KINK);
    }
}

/// A road that was too sharp before is let be; made sharp by hand, it is not laid.
#[test]
fn an_old_sharp_road_can_still_be_changed() {
    let mut w = city();
    let id = w.add_road(&[v(-300.0, 0.0), v(0.0, 0.0), v(-300.0, 4.0), v(-300.0, 200.0)], 1, 1);
    let mut g = w.gesture(id).unwrap();
    g.move_point(3, v(-280.0, 260.0));
    assert_eq!(w.reshaped(vec![(id, g.clone())]), Ok(vec![(id, g)]));
}

/// A raised road that bends right over a junction. Its own bend was cut in two by the
/// street below, its pieces lay on one another, and the junction under them was laid out
/// kilometers wide: drawing that took all the memory there is.
#[test]
fn a_road_bending_over_a_junction_leaves_no_folded_pieces() {
    for rounded in [false, true] {
        let mut w = city();
        w.add_road(&[v(89.2, -12.0), v(-89.2, 12.0)], 1, 1);
        w.add_road(&[v(20.2, 87.7), v(-20.2, -87.7)], 1, 1);
        let req = DrawRequest { levels: vec![0.0, 7.0, 0.0], ..street(&[v(-74.65, 56.08), v(5.55, -3.65), v(45.0, -95.54)], (1, 1)) };
        if rounded {
            if let Ok(road) = w.plan_road(&req) {
                w.add_planned_road(road);
            }
        } else {
            w.add_gesture(Gesture::Road { points: req.points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: req.levels, car_only: None });
        }
        w.try_implement().expect("built");
        let widest = w.traffic.net.node_radius.iter().copied().fold(0.0, f32::max);
        assert!(widest < 60.0, "a junction {widest} m wide");
        let mut between: Vec<(u32, u32)> = w.roads.alive_segments().filter(|(_, s)| s.is_street()).map(|(_, s)| (s.a.0.min(s.b.0), s.a.0.max(s.b.0))).collect();
        let pieces = between.len();
        between.sort_unstable();
        between.dedup();
        assert_eq!(between.len(), pieces, "two pieces between the same two nodes");
    }
}

/// More lanes need wider corners: they are laid anew with them, or the road stays as it is
/// and the tool says why.
#[test]
fn more_lanes_widen_its_corners() {
    let (mut wider, mut refused) = (0, 0);
    for (leg, degrees) in [(200.0f32, 90.0f32), (90.0, 60.0), (120.0, 135.0), (200.0, 170.0), (62.0, 160.0)] {
        let mut w = city();
        let points = [v(-leg, 0.0), v(0.0, 0.0), Vec2::from_angle(degrees.to_radians()) * leg];
        let id = lay(&mut w, &street(&points, (1, 1)));
        let narrow = w.gesture(id).unwrap();
        let mut g = narrow.clone();
        if let Gesture::Road { lanes_fwd, lanes_bwd, .. } = &mut g {
            (*lanes_fwd, *lanes_bwd) = (3, 3);
        }
        match w.change_road(id, g) {
            Ok(()) => {
                let built = line(&w, id);
                assert!(sharpest(&built) <= KINK && drivable(&built, &[], WaySpec::new(RoadKind::Street, 3, 3, None)), "{degrees} degrees, {leg} m: {built:?}");
                wider += 1;
            }
            Err(no) => {
                assert!(no.why.contains("turns too sharply") || no.why.contains("runs into itself"), "{}", no.why);
                assert_eq!(w.gesture(id), Some(narrow));
                refused += 1;
            }
        }
    }
    assert!(wider >= 2 && refused >= 1, "{wider} widened, {refused} not");
}

/// Of a road with five corners the Edit tool takes back the one it holds and the two beside
/// it, whose legs move with it; the others stay as they are laid.
#[test]
fn a_corner_moved_leaves_those_further_on_alone() {
    let mut w = city();
    let corners = [v(-300.0, 0.0), v(-200.0, 0.0), v(-200.0, 120.0), v(0.0, 120.0), v(0.0, 0.0), v(200.0, 0.0), v(200.0, 150.0)];
    let id = lay(&mut w, &street(&corners, (1, 1)));
    let drawn = line(&w, id);
    let middle = w.joint_at(w.effective_plan(), v(0.0, 120.0), 9.0).expect("the third corner's curve");
    let held = w.hold(&middle);
    let left = held.roads[&id].points().to_vec();
    assert!(corners[2..5].iter().all(|c| left.iter().any(|p| p.distance(*c) < 0.05)), "three corners again: {left:?}");
    let moved = w.reshaped(held.moved(middle.at + v(10.0, 25.0))).expect("moved")[0].1.road_polyline();
    let same = |far: fn(&Vec2) -> bool| {
        let [a, b] = [&drawn, &moved].map(|l| l.iter().copied().filter(far).collect::<Vec<_>>());
        assert!(a.len() > 4 && a == b, "{a:?} is now {b:?}");
    };
    same(|p| p.y < 60.0 && p.x < -150.0);
    same(|p| p.y < 110.0 && p.x > 150.0);
}

/// The corner of a street set at a height and taken hold of again is exactly that high,
/// however often; and taken out, it leaves a street that can be driven.
#[test]
fn a_rounded_corner_keeps_the_height_it_is_set_to() {
    let mut w = city();
    let id = lay(&mut w, &street(&[v(-300.0, 0.0), v(-60.0, 0.0), v(60.0, 120.0), v(60.0, 400.0)], (1, 1)));
    let mut near = v(-60.0, 0.0);
    for (level, by) in [(6.0f32, v(0.0, 0.0)), (4.0, v(-20.0, -10.0)), (7.5, v(15.0, 5.0)), (0.0, v(0.0, 0.0))] {
        let plan = w.effective_plan().clone();
        let joint = w.joint_at(&plan, near, 9.0).expect("the corner");
        w.set_gestures(w.reshaped(w.hold(&joint).leveled(level)).expect("raised"), true);
        let plan = w.effective_plan().clone();
        let joint = w.joint_at(&plan, joint.at, 2.0).expect("the corner again");
        assert!((joint.level(&plan) - level).abs() < 1e-3, "set to {level} m, picked at {} m", joint.level(&plan));
        // Moved to the side it stays as high.
        w.set_gestures(w.reshaped(w.hold(&joint).moved(joint.at + by)).expect("moved"), true);
        near = joint.at + by;
        let plan = w.effective_plan().clone();
        let there = w.joint_at(&plan, near, 9.0).expect("the corner, moved");
        assert!((there.level(&plan) - level).abs() < 1e-3, "{level} m before it was moved, {} m now", there.level(&plan));
        assert!(sharpest(&line(&w, id)) <= KINK);
    }
    let plan = w.effective_plan().clone();
    let joint = w.joint_at(&plan, near, 9.0).expect("the corner");
    let held = w.hold(&joint);
    let mut g = held.roads[&id].clone();
    g.remove_point(held.points[0].1);
    w.change_road(id, g).expect("it can be driven without that corner");
    let left = line(&w, id);
    assert!(sharpest(&left) <= KINK && drivable(&left, &[], WaySpec::new(RoadKind::Street, 1, 1, None)), "{left:?}");
    assert!(off(&left, &city().plan_road(&street(&[v(-300.0, 0.0), v(60.0, 120.0), v(60.0, 400.0)], (1, 1))).expect("drawn so").built) < 0.5);
}
