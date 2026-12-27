//! [r19-hills] Per-point road heights (Harvey 2026-11-27: "can we adjust
//! each dot of the road instead of the whole length of road?"): one point
//! set on its own changes only the legs either side of it, a junction
//! moves as one, the grade warnings follow, and a two-leg connector between
//! roads at different heights is brought within grade by its middle point.

use super::*;
use crate::roads::RoadKind;

fn flat() -> World {
    World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

fn road(points: &[Vec2], levels: &[f32]) -> Gesture {
    Gesture::Road { points: points.to_vec(), lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: levels.to_vec(), car_only: None }
}

fn build(w: &mut World, gs: &[Gesture]) -> Vec<GestureId> {
    w.project = None;
    let ids = gs.iter().map(|g| w.add_gesture(g.clone())).collect();
    w.try_implement().expect("implemented");
    ids
}

/// The built road's height at `p` (on a piece passing within half a metre).
fn height_at(w: &World, p: Vec2) -> Option<f32> {
    w.roads.alive_segments().find_map(|(sid, _)| {
        let (a, b) = w.roads.segment_points(sid);
        let (t, q) = crate::geom::project_on_segment(p, a, b);
        (q.distance(p) < 0.5).then(|| w.road_height(sid, t))
    })
}

/// Set the point at `at` (a junction with every road there) to `level`,
/// as the Edit tool does, and build it.
fn set_level(w: &mut World, at: Vec2, level: f32) -> Vec<GestureId> {
    let plan = w.effective_plan().clone();
    let j = w.joint_at(&plan, at, 1.5).expect("a point there");
    let changes = w.reshaped(w.hold(&j).leveled(level)).expect("no turn is made sharper");
    let ids = changes.iter().map(|(id, _)| *id).collect();
    w.set_gestures(changes, true);
    w.try_implement().expect("implemented");
    ids
}

#[test]
fn one_points_height_changes_only_the_legs_touching_it() {
    let mut w = flat();
    let p = [Vec2::new(-300.0, 0.0), Vec2::new(-100.0, 0.0), Vec2::new(100.0, 0.0), Vec2::new(300.0, 0.0), Vec2::new(500.0, 0.0)];
    let id = build(&mut w, &[road(&p, &[])])[0];
    let probe = |w: &World| [-200.0f32, 0.0, 200.0, 400.0].map(|x| height_at(w, Vec2::new(x, 0.0)).expect("road there"));
    let before = probe(&w);
    set_level(&mut w, p[1], 6.0);
    assert_eq!(w.master.gestures[&id].level(1), 6.0);
    assert_eq!((0..5).map(|i| w.master.gestures[&id].level(i)).collect::<Vec<_>>(), vec![0.0, 6.0, 0.0, 0.0, 0.0], "only that point's level is set");
    let after = probe(&w);
    assert!(after[0] > before[0] + 2.0 && after[1] > before[1] + 2.0, "the legs either side rise: {before:?} -> {after:?}");
    assert!((after[2] - before[2]).abs() < 0.01 && (after[3] - before[3]).abs() < 0.01, "the legs beyond stay: {before:?} -> {after:?}");
    assert!((height_at(&w, p[1]).unwrap() - 6.0).abs() < 0.3, "the point stands 6 m up");
}

#[test]
fn a_junction_moves_as_one() {
    let mut w = flat();
    let o = Vec2::ZERO;
    let ids = build(&mut w, &[road(&[Vec2::new(-200.0, 0.0), o], &[]), road(&[o, Vec2::new(200.0, 0.0)], &[]), road(&[o, Vec2::new(0.0, 200.0)], &[])]);
    let moved = set_level(&mut w, o, 4.0);
    assert_eq!(moved.len(), 3, "every road at the junction is set");
    for id in &ids {
        let g = &w.master.gestures[id];
        let i = g.points().iter().position(|q| q.distance(o) < 0.5).unwrap();
        assert_eq!(g.level(i), 4.0);
        assert_eq!(g.level(1 - i), 0.0, "its far end stays");
    }
    let n = w.roads.node_near(o, 1.0).expect("the junction");
    let node = w.roads.node(n);
    assert_eq!(node.level, 4.0);
    assert_eq!(node.segments.iter().filter(|&&s| w.roads.try_segment(s).is_some()).count(), 3, "still one junction of three roads");
    // A road running through the junction gets a point there and moves too.
    let mut w = flat();
    let ids = build(&mut w, &[road(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], &[]), road(&[o, Vec2::new(0.0, 200.0)], &[])]);
    let moved = set_level(&mut w, o, 4.0);
    assert_eq!(moved.len(), 2);
    assert_eq!(w.master.gestures[&ids[0]].points().len(), 3, "a point put in where the junction is");
    let n = w.roads.node_near(o, 1.0).expect("the junction");
    assert_eq!(w.roads.node(n).level, 4.0);
    assert_eq!(w.roads.node(n).segments.iter().filter(|&&s| w.roads.try_segment(s).is_some()).count(), 3);
}

#[test]
fn grade_warnings_follow_a_points_height() {
    let w = flat();
    let pts = [Vec2::new(0.0, 0.0), Vec2::new(40.0, 0.0), Vec2::new(200.0, 0.0)];
    let steep = |levels: &[f32]| w.road_grade_warnings(&pts, levels, crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).into_iter().filter(|m| m.starts_with("too steep")).collect::<Vec<_>>();
    assert!(steep(&[0.0, 0.0, 0.0]).is_empty());
    let up = steep(&[0.0, 8.0, 0.0]);
    assert_eq!(up.len(), 1, "8 m over 40 m is too steep, 8 m over 160 m is not: {up:?}");
    assert!(up[0].contains("between points 1 and 2"), "{up:?}");
    assert!(steep(&[0.0, 2.0, 0.0]).is_empty(), "2 m over 40 m keeps within 7%");
}

/// Harvey's case: two roads at different heights (one at grade, one 10 m
/// up) joined by a two-leg road; its middle point raised to halfway brings
/// both legs within grade.
#[test]
fn a_two_leg_connector_is_brought_within_grade_by_its_middle_point() {
    let mut w = flat();
    let low_end = Vec2::new(0.0, 0.0);
    let high_end = Vec2::new(250.0, 0.0);
    build(&mut w, &[road(&[Vec2::new(-200.0, 0.0), low_end], &[]), road(&[high_end, Vec2::new(450.0, 0.0)], &[10.0, 10.0])]);
    let mid = Vec2::new(125.0, 60.0);
    let pts = [low_end, mid, high_end];
    let steep = |w: &World, m: f32| w.road_grade_warnings(&pts, &[0.0, m, 10.0], crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).into_iter().filter(|x| x.starts_with("too steep")).count();
    assert_eq!(steep(&w, 0.0), 1, "the middle on the ground: the second leg climbs 10 m in 139 m");
    assert_eq!(steep(&w, 5.0), 0, "halfway up: both legs 5 m in 139 m");
    w.project = None;
    let id = w.add_gesture(road(&pts, &[0.0, 0.0, 10.0]));
    w.try_implement().expect("implemented");
    set_level(&mut w, mid, 5.0);
    // (It goes around its corner in a curve, which is as high in its middle.)
    let g = &w.master.gestures[&id];
    let i = g.grips()[g.points().len() / 2];
    assert!(g.points()[i].distance(mid) < 3.0 && (g.level(i) - 5.0).abs() < 0.01, "{g:?}");
    let n = w.roads.node_near(g.points()[i], 0.5).expect("the middle point");
    assert!((w.roads.node(n).level - 5.0).abs() < 0.01);
    let hi = w.roads.node_near(high_end, 1.0).expect("the high junction");
    assert_eq!(w.roads.node(hi).level, 10.0, "the raised road stays up");
    let lo = w.roads.node_near(low_end, 1.0).expect("the low junction");
    assert_eq!(w.roads.node(lo).level, 0.0, "the road at grade stays down");
}
