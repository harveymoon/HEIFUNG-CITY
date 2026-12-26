//! [r19-hills] The Road tool never just clears the player's plan: a road
//! refused on Enter keeps its points, with the reason and what would work.

use super::*;
use nd_sim::roads::RoadKind;
use nd_sim::Vec2 as SVec2;

#[test]
fn a_refused_road_keeps_its_points() {
    let mut sim = super::ramp_tests::ramp_town();
    let mut t = ToolState::default();
    t.tool = Tool::Road;
    t.kind = RoadKind::Street;
    (t.lanes_fwd, t.lanes_bwd) = (1, 1);
    // 3 m up across the street at grade along y = 0: too close to pass
    // over it, too far off to meet it.
    t.elevation = 3.0;
    t.click_road_point(&sim, SVec2::new(50.0, -60.0), 3.0);
    t.click_road_point(&sim, SVec2::new(50.0, 60.0), 3.0);
    assert_eq!(t.points.len(), 2);
    let before = sim.world.effective_plan().gestures.len();
    super::road::finish_road(&mut sim, &mut t);
    assert!(t.status.starts_with("Not added"), "{}", t.status);
    assert!(t.status.contains("points are kept"), "{}", t.status);
    assert_eq!(t.points.len(), 2, "the plan is kept");
    assert_eq!(t.levels(), vec![3.0, 3.0]);
    assert_eq!(sim.world.effective_plan().gestures.len(), before, "nothing added");
    // Lowered to the street's level it is laid, and the points go.
    t.point_levels = vec![0.0, 0.0];
    super::road::finish_road(&mut sim, &mut t);
    assert!(t.status.contains("added to project"), "{}", t.status);
    assert!(t.points.is_empty());
}

/// A way up offered for a road drawn from (0, -900) to (0, -700): a zig-zag
/// around two sharp bends, as `World::hill_route_along` gives one.
fn offered(t: &mut ToolState) -> Vec<SVec2> {
    let v = |x: f32, y: f32| SVec2::new(x, y);
    let zigzag = [v(0.0, -900.0), v(160.0, -860.0), v(-160.0, -800.0), v(160.0, -740.0), v(0.0, -700.0)];
    let spec = nd_sim::roads::WaySpec::new(RoadKind::Street, 1, 1, None);
    let pts = nd_sim::roads::around_corners(&nd_sim::roads::Drawn { points: &zigzag, ..Default::default() }, spec).points;
    assert!(pts.len() > 20, "around its bends: {pts:?}");
    let route = nd_sim::HillRoute { points: pts.clone(), levels: vec![0.0; pts.len()], length: 1000.0, rise: 40.0, steepest: 0.2, grade: 0.25, hairpins: 2, earthwork: 0.0, buildings: 0 };
    t.hill_request = Some(HillRequest { points: vec![v(0.0, -900.0), v(0.0, -700.0)], levels: vec![0.0, 0.0], kind: RoadKind::Street, lanes_fwd: 1, lanes_bwd: 1, car_only: None });
    t.switchback = Some(pts.clone());
    t.hill = Some(Ok(route));
    pts
}

/// [r19-hillx] The pane's button lays the way up offered as it was found.
/// (Harvey 2026-11-29: the X key for it is gone.)
#[test]
fn the_button_lays_the_way_up_as_found() {
    {
        let mut sim = super::ramp_tests::ramp_town();
        let mut t = ToolState::default();
        t.tool = Tool::Road;
        t.kind = RoadKind::Street;
        (t.lanes_fwd, t.lanes_bwd) = (1, 1);
        t.click_road_point(&sim, SVec2::new(0.0, -900.0), 0.0);
        t.click_road_point(&sim, SVec2::new(0.0, -700.0), 0.0);
        let route = offered(&mut t);
        t.switchback_asked = true;
        assert!(super::road::zigzag_asked(&sim.world, &mut t), "the button takes the way up");
        assert_eq!(t.points, route);
        let rp = sim.world.plan_road(&t.draw_request(&t.points.clone(), &t.levels())).map_or_else(|r| r.road, |r| r).points_levels().0;
        assert_eq!(rp, route, "the way up as it was found");
        let before = sim.world.effective_plan().gestures.len();
        super::road::finish_road(&mut sim, &mut t);
        assert!(t.status.contains("added to project"), "{}", t.status);
        let plan = sim.world.effective_plan();
        assert_eq!(plan.gestures.len(), before + 1);
        match plan.gestures.last_key_value().map(|(_, g)| g) {
            Some(nd_sim::Gesture::Road { points, .. }) => assert_eq!(*points, route, "laid as found"),
            g => panic!("not a road: {g:?}"),
        }
        assert!(!t.status.contains("(the Road pane's way up)"), "the way up is not told to zig-zag again: {}", t.status);
    }
    // A road drawn by hand still has its sharp bends rounded.
    let sim = super::ramp_tests::ramp_town();
    let mut t = ToolState::default();
    t.tool = Tool::Road;
    t.kind = RoadKind::Street;
    (t.lanes_fwd, t.lanes_bwd) = (1, 1);
    let v = |x: f32, y: f32| SVec2::new(x, y);
    t.points = vec![v(0.0, -900.0), v(200.0, -900.0), v(200.0, -700.0)];
    t.point_levels = vec![0.0; 3];
    let rp = sim.world.plan_road(&t.draw_request(&t.points.clone(), &t.levels())).map_or_else(|r| r.road, |r| r).points_levels().0;
    assert!(rp.len() > 3, "a hand-drawn corner is rounded");
}

/// [r19-hillx] The button with no steep leg says so; nothing is laid
/// unless it is asked for, and not in another tool.
#[test]
fn the_button_without_an_offer_says_why() {
    let sim = super::ramp_tests::ramp_town();
    let mut t = ToolState::default();
    t.tool = Tool::Road;
    t.click_road_point(&sim, SVec2::new(0.0, -900.0), 0.0);
    t.click_road_point(&sim, SVec2::new(0.0, -700.0), 0.0);
    t.switchback_asked = true;
    assert!(!super::road::zigzag_asked(&sim.world, &mut t));
    assert!(t.status.starts_with("No way up is needed"), "{}", t.status);
    offered(&mut t);
    assert!(!super::road::zigzag_asked(&sim.world, &mut t), "not asked for: nothing laid");
    t.tool = Tool::Inspect;
    t.switchback_asked = true;
    assert!(!super::road::zigzag_asked(&sim.world, &mut t));
    t.tool = Tool::Road;
    t.switchback_asked = true;
    assert!(super::road::zigzag_asked(&sim.world, &mut t));
}

/// [r19-hillx] One steep leg gives one clear message in the Road pane (the
/// grade, the land's climb, the cutting and the refusal used to be four
/// lines with contradicting advice), and a refusal with a way up offered
/// says only to click it.
#[test]
fn a_steep_leg_gives_one_message() {
    let mut t = ToolState::default();
    t.tool = Tool::Road;
    t.grade_warnings = vec![
        "too steep between points 1 and 2: 40% over 200 m (at most 25%): a ramp needs 320 m for 80 m at 25%".into(),
        "between points 1 and 2 it cuts into the land up to 9 m: it will run in a walled cutting; follow the slope, or use a tunnel there".into(),
        "between points 1 and 2 the land climbs 40%: steeper than a local street takes (25% at most); it will be eased onto cuttings and fills; zig-zag up the slope (the Road pane's way up)".into(),
        "between points 1 and 2 the land rises above it by 30 m: too much to cut at grade (at most 24 m); follow the slope, or raise or lower the road there (a tunnel)".into(),
        "meets a road 2 m below or above it at grade: raise or lower it 3 m more to pass over or under".into(),
    ];
    let rest: Vec<&String> = t.grade_warnings.iter().filter(|m| !super::road::is_steep_warning(m)).collect();
    assert_eq!(rest.len(), 1, "only the crossing is left beside the steep line: {rest:?}");
    // No offer and none asked for (a curve): the first steep message, once.
    let (line, offer) = super::road::steep_line(&t).expect("a steep line");
    assert!(!offer && line.starts_with("Too steep ("), "{line}");
    // Straight, waiting for the pointer to rest: the button finds it.
    offered(&mut t);
    let (line, offer) = super::road::steep_line(&t).unwrap();
    assert!(offer);
    assert_eq!(line, "Too steep: click here to lay a zig-zag up the hill");
    let mut all = t.grade_warnings.clone();
    super::road::fold_steep(&mut all);
    assert_eq!(all.len(), 2, "{all:?}");
    // None fits: why, once, not clickable.
    t.hill = Some(Err("the hill is ringed by water".into()));
    let (line, offer) = super::road::steep_line(&t).unwrap();
    assert!(!offer && line.contains("no zig-zag fits: the hill is ringed by water"), "{line}");
}

/// [r19-hillx] The offer stays while the pointer drifts a few metres (the
/// request used to change, and the offer go, every frame the mouse moved).
#[test]
fn the_hill_request_holds_while_the_pointer_drifts() {
    let v = |x: f32, y: f32| SVec2::new(x, y);
    let r = |end: SVec2| HillRequest { points: vec![v(0.0, 0.0), end], levels: vec![0.0, 0.0], kind: RoadKind::Street, lanes_fwd: 1, lanes_bwd: 1, car_only: None };
    let a = r(v(0.0, 300.0));
    assert!(a.near(&r(v(2.0, 301.5))), "a small drift keeps it");
    assert!(!a.near(&r(v(0.0, 340.0))), "a real move looks again");
    let mut avenue = r(v(0.0, 300.0));
    avenue.lanes_fwd = 2;
    assert!(!a.near(&avenue), "another kind of road looks again");
}

/// [r19-hillx] The Topology aware draw method lays a leg too steep for a
/// local street up the hill by itself (no X): on a generated river valley
/// (relief 1, seed 11) the straight 400 m leg from (-1000, 0) to
/// (-1400, 0) climbs ~99 m at 39%; laid, it is the way up, every leg within
/// the street's grade on the land. Straight keeps the leg as drawn.
#[test]
fn topology_aware_lays_a_steep_leg_up_the_hill() {
    let mut land = nd_sim::LandscapeParams::preset(nd_sim::LandscapePreset::RiverValley, 11);
    land.relief = 1.0;
    let (a, b) = (SVec2::new(-1000.0, 0.0), SVec2::new(-1400.0, 0.0));
    for topology in [true, false] {
        let mut sim = Sim::new();
        let mut w = nd_sim::World::new(nd_sim::WorldConfig { landscape: land.clone(), ..Default::default() });
        w.economy.treasury = 1e9;
        sim.world.replace(w);
        let mut t = ToolState::default();
        t.tool = Tool::Road;
        t.kind = RoadKind::Street;
        (t.lanes_fwd, t.lanes_bwd) = (1, 1);
        t.set_draw(if topology { DrawMethod::Topology } else { DrawMethod::Straight });
        assert_eq!(t.draw_method() == DrawMethod::Topology, topology);
        t.points = vec![a, b];
        t.point_levels = vec![0.0, 0.0];
        let route = sim.world.hill_route_along(&t.points, &t.levels(), nd_sim::roads::WaySpec::new(RoadKind::Street, 1, 1, None));
        let Some(Ok(route)) = route else { panic!("no way up the valley side: {route:?}") };
        let before = sim.world.effective_plan().gestures.len();
        super::road::finish_road(&mut sim, &mut t);
        let plan = sim.world.effective_plan();
        if topology {
            assert!(t.status.contains("added to project"), "{}", t.status);
            assert_eq!(plan.gestures.len(), before + 1);
            let Some(nd_sim::Gesture::Road { points, .. }) = plan.gestures.last_key_value().map(|(_, g)| g) else { panic!("no road laid") };
            assert_eq!(*points, route.points, "laid along the way up, as found");
            assert!(points.len() > 2);
            assert!(route.steepest <= route.grade + 1e-3, "every leg within grade: {} > {}", route.steepest, route.grade);
        } else {
            // Straight: the steep leg itself (refused or warned), never the route.
            if let Some((_, nd_sim::Gesture::Road { points, .. })) = plan.gestures.last_key_value() {
                assert!(plan.gestures.len() == before || points.len() == 2, "straight keeps the leg as drawn");
            }
        }
    }
    assert_eq!(DrawMethod::parse("topology"), Some(DrawMethod::Topology));
    assert_eq!(DrawMethod::parse("Topology aware"), Some(DrawMethod::Topology));
}
