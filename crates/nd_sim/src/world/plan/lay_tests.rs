//! [r30-roads] Tests for laying a way (`lay.rs`): the preview of a road is
//! the road built, and roads drawn to nested rings (PT31-29).

use super::*;
use crate::roads::WaySpec;

fn flat() -> World {
    World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

/// Every road of `w`'s plan previewed on the city without it, against
/// what the plan builds for it: the roads whose preview is not the road
/// built, in words.
fn mismatches(w: &World, tol: f32) -> Vec<String> {
    let ids: Vec<GestureId> = w.master.gestures.iter().filter(|(_, g)| g.is_road()).map(|(id, _)| *id).collect();
    ids.into_iter()
        .filter_map(|id| {
            let c = w.preview_vs_build(id)?;
            (!c.matches(tol)).then(|| format!("road {}: {c:?}", id.0))
        })
        .collect()
}

#[test]
fn the_preview_of_every_road_is_the_road_built() {
    let mut demo = World::new(WorldConfig::default());
    crate::scenarios::demo_district(&mut demo);
    let legacy = World::from_ron(&crate::world::legacy_save_text()).expect("legacy loads");
    for (name, w) in [("demo", &demo), ("legacy town", &legacy)] {
        let bad = mismatches(w, 1.5);
        assert!(bad.is_empty(), "{name}: {} of the roads preview otherwise than they are built:\n{}", bad.len(), bad.join("\n"));
    }
}
/// Three nested rings round (0, 0) (radius 120, 69 and 22, as on Harvey's
/// DC2 at day 63), a boulevard from the inner ring out across the other
/// two, and an avenue coming up out of a cutting to the outer ring.
fn nested_rings() -> (World, GestureId) {
    let mut w = flat();
    for r in [120.0, 69.0, 22.0] {
        w.add_gesture(Gesture::Roundabout { center: Vec2::ZERO, radius: r, lanes: 2, level: 0.0 });
    }
    let out = Vec2::new(0.64, 0.77).normalize();
    w.add_gesture(Gesture::Road { points: vec![out * 22.0, out * 400.0], lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(false) });
    w.implement();
    // The avenue: from an underpass 4 m down, up to the ground, to the
    // outer ring's circle (where the tool puts a point dropped on it).
    let dir = Vec2::new(-0.25, -0.97).normalize();
    let end = dir * 120.0;
    let id = w.add_gesture(Gesture::Road {
        points: vec![dir * 300.0 + Vec2::new(30.0, 0.0), dir * 200.0, end],
        lanes_fwd: 2,
        lanes_bwd: 2,
        curved: false,
        kind: RoadKind::Street,
        elevation: vec![-4.0, 0.0, 0.0],
        car_only: Some(false),
    });
    (w, id)
}

#[test]
fn a_road_drawn_to_the_outer_ring_ends_there() {
    let (mut w, id) = nested_rings();
    let Some(Gesture::Road { points, .. }) = w.gesture(id) else { panic!("the avenue") };
    let end = *points.last().unwrap();
    // The preview (the hologram) and the road built end at the outer ring.
    let pv = w.lay_preview(Some(id), &points, &[-4.0, 0.0, 0.0], WaySpec::street(2, 2));
    let (pts, _) = pv.lines().pop().expect("laid");
    // (A road that passes the ring by, at another level somewhere, joins it
    // at the ring's node nearest the point drawn, within `SNAP_RADIUS`.)
    let shown = *pts.last().unwrap();
    assert!(shown.distance(end) <= crate::roads::SNAP_RADIUS, "the preview ends at the ring: {shown:?}");
    w.implement();
    let mine: Vec<(Vec2, Vec2)> = w.roads.alive_segments().filter(|(_, s)| s.way == Some(id.0)).map(|(sid, _)| w.roads.segment_points(sid)).collect();
    assert!(!mine.is_empty());
    for &(a, b) in &mine {
        for p in [a, b] {
            assert!(p.length() > 120.0 - 1.6, "a piece of the avenue at {p:?} runs inside the outer ring ({:.1} m from the centre)", p.length());
        }
    }
    // It joins the ring at the point drawn.
    let near = w.roads.node_near(shown, 0.5).expect("built where the preview ends");
    assert!(w.roads.ring_of_node(near).is_some(), "the avenue joins the outer ring");
    // Bulldoze takes and shows every piece built for it.
    let total = w.road_length(id).unwrap();
    let shown = w.road_piece_lines(id, (0.0, total));
    assert_eq!(shown.len(), mine.len(), "Bulldoze shows every piece built for the road");
    // And the preview of each road there is the road built.
    let bad = mismatches(&w, 1.5);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// [r30-roads] The old rule moved the avenue's end (it passes the outer
/// ring by: a point below the ground) to the ring's nearest join, the
/// boulevard's; a city laid by it keeps that road as built when loaded
/// (`keep_ring_moved_ends`, a save migration), so nothing comes down.
#[test]
fn a_road_end_a_ring_moved_is_kept_where_it_was_built_in_an_old_city() {
    let (mut w, id) = nested_rings();
    let moves = w.effective_plan().ring_moved_ends();
    let mv = moves.iter().find(|m| m.0 == id).copied().expect("the old rule moved the avenue's end");
    let out = Vec2::new(0.64, 0.77).normalize();
    assert!(mv.2.distance(out * 120.0) < 1.0, "onto the boulevard's join on the outer ring: {mv:?}");
    w.implement();
    w.keep_ring_moved_ends();
    let Some(Gesture::Road { points, .. }) = w.gesture(id) else { panic!() };
    assert_eq!(*points.last().unwrap(), mv.2);
    assert!(w.master.ring_moved_ends().is_empty());
}
