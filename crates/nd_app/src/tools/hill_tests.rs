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
