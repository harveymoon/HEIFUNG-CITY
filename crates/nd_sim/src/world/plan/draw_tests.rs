//! [r30-roads] `World::plan_road`, the one drawing sequence the Road tool,
//! the remote API and the hologram share.

use super::*;
use crate::world::test_util::TestCity;

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn points(r: &PlannedRoad) -> Vec<Vec2> {
    r.points_levels().0
}

/// A straight street's sharp bend is rounded; a corner snapped onto a road
/// is kept as drawn, and what is laid is laid the same again.
#[test]
fn a_sharp_street_corner_is_rounded_unless_on_a_road() {
    let w = TestCity::flat().quiet().build();
    let pts = vec![v(0.0, 0.0), v(200.0, 0.0), v(200.0, 200.0)];
    let req = DrawRequest::new(pts.clone(), vec![0.0; 3], RoadKind::Street, 1, 1, None);
    let round = w.plan_road(&req).expect("planned");
    assert!(points(&round).len() > 3, "the corner is rounded: {:?}", points(&round));
    assert!(!points(&round).contains(&v(200.0, 0.0)));
    assert_eq!(round.built, points(&round), "a straight road is laid through its points");
    let keep = DrawRequest { snapped: vec![false, true, false], ..req.clone() };
    assert_eq!(points(&w.plan_road(&keep).expect("planned")), pts);
    let again = DrawRequest::new(points(&round), vec![0.0; points(&round).len()], RoadKind::Street, 1, 1, None);
    assert_eq!(points(&w.plan_road(&again).expect("planned")), points(&round));
    // Snapped flags out of step with the points name no point.
    let stale = DrawRequest { snapped: vec![false, true], ..req.clone() };
    assert!(points(&w.plan_road(&stale).expect("planned")).len() > 3);
    // Paths are never rounded; a curve bends through its points.
    let path = DrawRequest::new(pts.clone(), vec![0.0; 3], RoadKind::Path, 1, 1, Some(true));
    let p = w.plan_road(&path).expect("planned");
    assert_eq!(points(&p), pts);
    assert!(matches!(p.gesture, Gesture::Road { lanes_fwd: 0, lanes_bwd: 0, car_only: None, .. }), "a path has no lanes or use: {:?}", p.gesture);
    let curve = w.plan_road(&DrawRequest { curved: true, ..req }).expect("planned");
    assert_eq!(points(&curve), pts);
    assert!(curve.built.len() > pts.len(), "the curve is sampled as it is laid");
    assert!(matches!(curve.gesture, Gesture::Road { curved: true, .. }));
}

/// A refused road says why and still comes back laid out, for the
/// hologram to draw; the refusal is the rules' own.
#[test]
fn a_refused_road_comes_back_with_its_layout() {
    let mut w = TestCity::flat().quiet().build();
    w.add_road(&[v(-200.0, 0.0), v(200.0, 0.0)], 1, 1);
    let pts = vec![v(-60.0, -80.0), v(-60.0, 120.0)];
    let req = DrawRequest::new(pts.clone(), vec![4.0, 4.0], RoadKind::Path, 0, 0, None);
    let no = w.plan_road(&req).expect_err("a path 4 m over the street is refused");
    assert_eq!(Some(no.why.clone()), w.road_refusal(&pts, &[4.0, 4.0], req.spec()));
    assert_eq!(no.road.points_levels(), (pts.clone(), vec![4.0, 4.0]));
    assert!(no.road.warnings.contains(&no.why), "the warnings carry the refusal: {:?}", no.road.warnings);
    let ok = w.plan_road(&DrawRequest { levels: vec![8.0, 8.0], ..req }).expect("clear at 8 m");
    assert_eq!(ok.path, None);
}

/// A path at the tunnel level comes up at its free ends (portals); an end
/// snapped onto another way keeps its level.
#[test]
fn a_tunnel_path_comes_up_at_its_free_ends() {
    let w = TestCity::flat().quiet().build();
    let t = crate::roads::TUNNEL_DEPTH;
    let pts = vec![v(0.0, 0.0), v(300.0, 0.0)];
    let req = DrawRequest::new(pts.clone(), vec![t, t], RoadKind::Path, 0, 0, None);
    let r = w.plan_road(&req).expect("planned");
    assert_eq!(r.path, Some(PathLevel::Portals));
    let (_, l) = r.points_levels();
    assert_eq!((l[0], l[l.len() - 1]), (0.0, 0.0), "both ends up at grade: {l:?}");
    let kept = w.plan_road(&DrawRequest { snapped: vec![true, false], ..req }).expect("planned");
    let (_, l) = kept.points_levels();
    assert_eq!((l[0], l[l.len() - 1]), (t, 0.0), "the snapped end keeps its level: {l:?}");
}
