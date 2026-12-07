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
/// boulevard's. Harvey (2026-12-06): "keep + list them" (built roads). A
/// city laid by it keeps that road as built (`legacy_ways`, laid before
/// `RULES_R30`), the end as drawn stays in the plan, Bulldoze shows the
/// road built, the load lists it; redrawn, it is laid as drawn.
#[test]
fn a_road_end_a_ring_moved_is_kept_as_built_and_listed_in_an_old_city() {
    let (mut w, id) = nested_rings();
    let moves = w.effective_plan().ring_moved_ends();
    let mv = moves.iter().find(|m| m.0 == id).copied().expect("the old rule moved the avenue's end");
    let out = Vec2::new(0.64, 0.77).normalize();
    assert!(mv.2.distance(out * 120.0) < 1.0, "onto the boulevard's join on the outer ring: {mv:?}");
    let reaches = |w: &World, p: Vec2| w.roads.alive_segments().filter(|(_, s)| s.way == Some(id.0)).any(|(sid, _)| { let (a, b) = w.roads.segment_points(sid); a.distance(p) < 1.0 || b.distance(p) < 1.0 });
    w.implement();
    let Some(Gesture::Road { points, .. }) = w.gesture(id) else { panic!() };
    assert!(!reaches(&w, mv.2), "today's rules end it at the outer ring");
    // Saved as laid by rules 1 (as Harvey's cities were) and loaded: the
    // built avenue is laid as the old rule laid it, nothing comes down,
    // and the load lists it.
    w.laid_by = 1;
    let loaded = World::from_ron(&w.to_ron().unwrap()).expect("loads");
    assert!(reaches(&loaded, mv.2), "built as the old rule built it");
    assert_eq!(*points.last().unwrap(), mv.1, "the end as drawn stays in the plan");
    let r = loaded.load_report.clone().expect("a load report");
    assert!(r.relay.as_ref().is_some_and(|x| x.demolished.is_empty()), "{:?}", r.relay);
    let kept = r.ring_kept.iter().find(|k| k.way == id).expect("the load lists the avenue");
    assert_eq!((kept.drawn, kept.built, kept.project.as_ref()), (mv.1, mv.2, None));
    // It runs across the middle ring (the ring it was drawn to is not
    // counted); a move along the ring it was drawn to is worded so.
    assert!(kept.rings_crossed == 1 && kept.line().contains("built 234 m on across 1 ring") && kept.line().contains("redraw to fix"), "{}", kept.line());
    let along = RingKept { rings_crossed: 0, ..kept.clone() };
    assert!(along.line().contains("moved 234 m along the ring to"), "{}", along.line());
    // Bulldoze shows every piece built for it.
    let total = loaded.road_length(id).unwrap();
    assert!(loaded.road_piece_lines(id, (0.0, total)).iter().any(|(a, b)| a.distance(mv.2) < 1.0 || b.distance(mv.2) < 1.0), "Bulldoze shows it built across the rings");
    // Saved by today's rules, the next load lists nothing and keeps it.
    let again = World::from_ron(&loaded.to_ron().unwrap()).expect("loads again");
    assert!(again.load_report.as_ref().unwrap().ring_kept.is_empty());
    assert!(reaches(&again, mv.2), "still kept as built");
    // Redrawn (a project touches it): the preview and the build lay it as
    // drawn, ending at the outer ring.
    let mut w = loaded;
    let mut g = w.gesture(id).expect("the avenue");
    g.move_point(1, points[1] + Vec2::new(1.0, 0.0));
    w.set_gesture(id, g, true);
    let Some(Gesture::Road { points: redrawn, elevation, .. }) = w.gesture(id) else { panic!() };
    let pv = w.lay_preview(Some(id), &redrawn, &elevation, WaySpec::street(2, 2));
    assert!(!pv.pieces().iter().any(|(a, b)| a.distance(mv.2) < 1.0 || b.distance(mv.2) < 1.0), "the redrawn preview ends at the outer ring");
    w.implement();
    assert!(!w.legacy_ways.as_ref().unwrap().before(id, RULES_R30), "redrawn, it is laid by today's rules");
    assert!(!reaches(&w, mv.2), "redrawn, it no longer runs on to the boulevard's join");
}

/// [r30-roads] Only built roads keep the old rule: a road of an open
/// project in a city laid by older rules is not built yet, and it is laid
/// by today's rules (its hologram and the build end at the outer ring).
#[test]
fn a_projects_road_in_an_old_city_is_laid_by_todays_rules() {
    let (mut w, id) = nested_rings();
    let moves = w.effective_plan().ring_moved_ends();
    let mv = moves.iter().find(|m| m.0 == id).copied().expect("the old rule moved the avenue's end");
    w.laid_by = 1;
    let mut w = World::from_ron(&w.to_ron().unwrap()).expect("loads");
    assert!(!w.master.gestures.contains_key(&id), "the avenue is a project's road");
    assert!(!w.legacy_ways.as_ref().is_some_and(|l| l.0.contains_key(&id)), "a project's road is not marked laid by the old rules");
    assert!(w.load_report.as_ref().unwrap().ring_kept.iter().all(|k| k.way != id), "nor listed");
    let Some(Gesture::Road { points, elevation, .. }) = w.gesture(id) else { panic!() };
    let pv = w.lay_preview(Some(id), &points, &elevation, WaySpec::street(2, 2));
    assert!(!pv.pieces().iter().any(|(a, b)| a.distance(mv.2) < 1.0 || b.distance(mv.2) < 1.0), "the hologram ends at the outer ring");
    w.implement();
    let reaches = w.roads.alive_segments().filter(|(_, s)| s.way == Some(id.0)).any(|(sid, _)| { let (a, b) = w.roads.segment_points(sid); a.distance(mv.2) < 1.0 || b.distance(mv.2) < 1.0 });
    assert!(!reaches, "built as its hologram showed it");
}

/// [r30-roads] A save from before r30 lists its ways from before the scale
/// pass as a set; it loads as laid by rules 0 (old clearance).
#[test]
fn the_old_list_of_ways_loads_as_laid_by_rules_0() {
    let old: Option<LaidBy> = ron::from_str("Some([(3), (7)])").expect("the old set");
    let old = old.unwrap();
    assert!(old.before(GestureId(3), RULES_FULL_HEADROOM) && old.before(GestureId(7), RULES_R30) && !old.before(GestureId(4), RULES_R30));
    let mut m = old.clone();
    m.mark(GestureId(9), 1);
    let back: Option<LaidBy> = ron::from_str(&ron::to_string(&Some(m.clone())).unwrap()).expect("the map");
    assert_eq!(back, Some(m));
}

/// [r30-roads] Flag 31: a ramp drawn from a deck down to a ring "jumped on
/// Apply" to another spot on the ring. The same rule as PT31-29: a road
/// with a raised point passes the ring by, so the old layout moved its end
/// on the ring's circle to the ring's nearest join (here the boulevard's,
/// a quarter of the ring away). The ramp now ends where it was aimed, in
/// the preview and as built, and the old rule is what moved it.
#[test]
fn a_ramp_from_a_deck_down_to_a_ring_lands_where_it_was_aimed() {
    let mut w = flat();
    w.add_gesture(Gesture::Roundabout { center: Vec2::ZERO, radius: 60.0, lanes: 2, level: 0.0 });
    w.add_gesture(Gesture::Road { points: vec![Vec2::new(60.0, 0.0), Vec2::new(400.0, 0.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(false) });
    w.implement();
    let aim = Vec2::new(0.0, -60.0);
    let pts = vec![Vec2::new(0.0, -330.0), Vec2::new(0.0, -200.0), aim];
    let levels = vec![8.0, 4.0, 0.0];
    let id = w.add_gesture(Gesture::Road { points: pts.clone(), lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: levels.clone(), car_only: Some(false) });
    // The old rule moved it onto the boulevard's join.
    let moved = w.effective_plan().ring_moved_ends();
    assert!(moved.iter().any(|m| m.0 == id && m.2.distance(Vec2::new(60.0, 0.0)) < 1.0), "the old layout moved the ramp's end to the boulevard's join: {moved:?}");
    let pv = w.lay_preview(Some(id), &pts, &levels, WaySpec::street(1, 1));
    let (shown, _) = pv.lines().pop().expect("laid");
    let shown = *shown.last().unwrap();
    assert!(shown.distance(aim) <= crate::roads::SNAP_RADIUS, "the preview lands where it was aimed: {shown:?}");
    w.implement();
    let ends: Vec<Vec2> = w.roads.alive_segments().filter(|(_, s)| s.way == Some(id.0)).flat_map(|(sid, _)| { let (a, b) = w.roads.segment_points(sid); [a, b] }).collect();
    assert!(!ends.is_empty(), "the ramp is built");
    let nearest = ends.iter().map(|p| p.distance(aim)).fold(f32::INFINITY, f32::min);
    assert!(nearest <= crate::roads::SNAP_RADIUS, "built down to the point aimed at ({nearest:.1} m off)");
    assert!(ends.iter().all(|p| p.distance(Vec2::new(60.0, 0.0)) > 20.0), "no piece runs on to the boulevard's join");
    let node = w.roads.node_near(shown, 0.5).expect("built where the preview ends");
    assert!(w.roads.ring_of_node(node).is_some(), "the ramp joins the ring there");
}
