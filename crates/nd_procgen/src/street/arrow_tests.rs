use super::*;
use nd_sim::traffic::{LEFT, RIGHT, STRAIGHT};

/// A plain crossroads of two-lane-each-way streets: every arriving lane
/// gets a painted arrow, in the paint surface (not the dimmed glow), and
/// the arrows are big enough to read from above (wider than a lane line).
#[test]
fn junction_lanes_get_readable_arrows() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 2, 2);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let g = lane_arrows(&roads, &net, &[], &[], &[], &Palette::default());
    assert!(g.get(Glow).is_empty(), "arrows are paint, not glow");
    let paint = g.get(Paint);
    assert!(!paint.is_empty());
    let approach_lanes: usize = net.approaches.iter().map(|a| a.arrows.iter().filter(|&&x| x != 0).count()).sum();
    assert!(approach_lanes >= 8, "{approach_lanes}");
    // Bright: markedly brighter than the plain lane marker.
    let pal = Palette::default();
    assert!(paint.colors.iter().all(|c| c[0] > pal.lane_marker[0]));
}

/// The heads follow the movements: a left-only arrow reaches out to the
/// driver's left, a right-only one to the right, a straight one only ahead.
#[test]
fn arrow_heads_follow_the_allowed_movements() {
    let d = Vec2::X;
    let right = Vec2::new(-d.y, d.x);
    let extent = |a: u8| {
        let mut m = crate::mesh::MeshData::default();
        lane_arrow(&mut m, Vec2::ZERO, d, a, 0.0, [1.0; 4]);
        let side: Vec<f32> = m.positions.iter().map(|p| Vec2::new(p[0], p[2]).dot(right)).collect();
        (side.iter().cloned().fold(f32::MAX, f32::min), side.iter().cloned().fold(f32::MIN, f32::max))
    };
    let (l0, l1) = extent(LEFT);
    let (r0, r1) = extent(RIGHT);
    let (s0, s1) = extent(STRAIGHT);
    assert!(l0 < -0.9 && l1 < 0.7, "left reaches left: {l0} {l1}");
    assert!(r1 > 0.9 && r0 > -0.7, "right reaches right: {r0} {r1}");
    assert!(s0 > -0.7 && s1 < 0.7, "straight stays in line: {s0} {s1}");
    let (b0, b1) = extent(LEFT | STRAIGHT | RIGHT);
    assert!(b0 < -0.9 && b1 > 0.9);
}

/// [r27-crossings] A crosswalk the player placed a few metres past a
/// junction's setback gets no arrow painted over it (the arrows used to
/// know only the junctions' own crosswalks).
#[test]
fn no_arrow_is_painted_over_a_placed_crosswalk() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 2, 2);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let plain = lane_arrows(&roads, &net, &[], &[], &[], &Palette::default());
    // The arm out east and where its arrows lie (the nearest to the
    // junction, on that arm's lanes).
    let east = (0..roads.segments.len()).map(|i| nd_sim::roads::SegmentId(i as u32)).find(|&s| {
        let (a, b) = roads.segment_points(s);
        roads.segment(s).alive && a.y.abs() < 0.1 && b.y.abs() < 0.1 && a.x.min(b.x) > -0.1
    }).expect("the east arm");
    let (a, b) = roads.segment_points(east);
    let x = plain.get(Paint).positions.iter().filter(|p| p[0] > 1.0 && p[2].abs() < 8.0).map(|p| p[0]).fold(f32::INFINITY, f32::min);
    assert!(x.is_finite() && x < 40.0, "an arrow on the east arm near the junction: {x}");
    let at = Vec2::new(x + 2.0, 0.0);
    let t = (at - a).dot(b - a) / a.distance_squared(b);
    let placed = lane_arrows(&roads, &net, &[], &[], &[(east, t)], &Palette::default());
    let over: Vec<f32> = placed.get(Paint).positions.iter().filter(|p| p[2].abs() < 8.0 && (p[0] - at.x).abs() < 1.5).map(|p| p[0]).collect();
    assert!(over.is_empty(), "paint over the crosswalk at x {:.1}: {over:?}", at.x);
    assert!(placed.get(Paint).positions.iter().any(|p| p[0] > 1.0 && p[2].abs() < 8.0), "the arrows moved back, not gone");
}

/// [r42-transit] A bus lane is surfaced and lettered along the curb lane, and
/// only there; without one nothing is drawn but the arrows.
#[test]
fn a_bus_lane_is_painted_on_the_curb_lane() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 2, 2);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let pal = Palette::default();
    assert!(lane_arrows(&roads, &net, &[], &[], &[], &pal).get(Asphalt).is_empty());
    assert!(net.apply_bus_lanes(|_| true));
    let g = lane_arrows(&roads, &net, &[], &[], &[], &pal);
    let (coat, paint) = (g.get(Asphalt), g.get(Paint));
    assert!(!coat.is_empty() && !paint.is_empty());
    let w = nd_sim::roads::LANE_WIDTH;
    assert!(coat.positions.iter().all(|p| p[2].abs() > w && p[2].abs() < 2.0 * w), "on the curb lanes, both ways");
    assert!(coat.colors.iter().all(|c| c[0] > 1.5 * c[2]), "red");
    assert!(coat.positions.iter().all(|p| p[1] < MARK_Y) && paint.positions.iter().all(|p| p[1] >= MARK_Y), "the lettering lies on it");
}

/// [r42-transit] The red of a bus lane, its line and its lettering end at the
/// stop line like every other lane line: at streets that cross at an angle
/// they ran on past the crosswalk and left loose patches in the junction.
#[test]
fn a_bus_lane_ends_at_the_stop_line() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::new(-120.0, -160.0), Vec2::new(120.0, 160.0)], 2, 2);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    assert!(net.apply_bus_lanes(|_| true));
    let node = (0..roads.nodes.len()).map(|i| nd_sim::roads::NodeId(i as u32)).find(|&n| roads.node(n).pos.length() < 0.5 && roads.node(n).segments.len() == 4).expect("the crossing");
    let arms = mouths(&roads, &net, node);
    assert_eq!(arms.len(), 4);
    let g = lane_arrows(&roads, &net, &[], &[], &[], &Palette::default());
    let along = |m: &junction::Mouth, p: Vec2| if p.perp_dot(m.dir).abs() < m.hw { p.dot(m.dir) } else { f32::NEG_INFINITY };
    for part in [Asphalt, Paint] {
        let at: Vec<Vec2> = g.get(part).positions.iter().map(|p| Vec2::new(p[0], p[2])).collect();
        for m in &arms {
            let inside: Vec<Vec2> = at.iter().copied().filter(|&p| along(m, p) > 0.0 && along(m, p) < m.marks - 0.1).collect();
            assert!(inside.is_empty(), "past the stop line at {:.1} m, toward {:?}: {:?}", m.marks, m.dir, &inside[..inside.len().min(4)]);
        }
    }
    // And they reach it, on every arm.
    let red: Vec<Vec2> = g.get(Asphalt).positions.iter().map(|p| Vec2::new(p[0], p[2])).collect();
    for m in &arms {
        let first = red.iter().map(|&p| along(m, p)).filter(|&a| a > 0.0).fold(f32::INFINITY, f32::min);
        assert!((first - m.marks).abs() < 0.2, "the red begins at the stop line: {first:.1} of {:.1} m", m.marks);
    }
}

/// [r42-transit] The same where a street drawn in short pieces leaves the other
/// at an angle and then runs close beside it, so that they overlap past its
/// first piece and past its own stop line (Shore Road in Hong Kong): no red on
/// another street's lanes. And around its bends the red runs on without a gap.
#[test]
fn a_bus_lane_keeps_to_its_own_street_and_runs_on_around_bends() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 2, 2);
    let d = |deg: f32| Vec2::from_angle(deg.to_radians());
    let mut arm = vec![Vec2::ZERO];
    for (k, deg) in [40.0, 10.0, 10.0, 10.0, 10.0, 14.0, 18.0, 22.0, 26.0, 30.0, 34.0, 38.0, 42.0, 46.0].into_iter().enumerate() {
        arm.push(arm[k] + d(deg) * 11.0);
    }
    roads.add_polyline(&arm, 2, 2);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let long: Vec<bool> = (0..roads.segments.len()).map(|i| roads.segments[i].alive && { let (a, b) = roads.segment_points(nd_sim::roads::SegmentId(i as u32)); a.y.abs().max(b.y.abs()) < 0.1 }).collect();
    let on = |p: Vec2, main: bool| {
        (0..long.len()).filter(|&i| roads.segments[i].alive && long[i] == main).any(|i| {
            let (a, b) = roads.segment_points(nd_sim::roads::SegmentId(i as u32));
            nd_sim::geom::project_on_segment(p, a, b).1.distance(p) < roads.segments[i].half_width() - 0.1
        })
    };
    // The bent street alone has the bus lane.
    assert!(net.apply_bus_lanes(|s| !long[s.0 as usize]));
    let g = lane_arrows(&roads, &net, &[], &[], &[], &Palette::default());
    let red = g.get(Asphalt);
    let at = |i: u32| Vec2::new(red.positions[i as usize][0], red.positions[i as usize][2]);
    let stray: Vec<Vec2> = (0..red.positions.len() as u32).map(at).filter(|&p| on(p, true) || !on(p, false)).collect();
    assert!(stray.is_empty(), "red off its street or on the other: {:?}", &stray[..stray.len().min(4)]);
    // Both curb lanes, without a gap: as much red as a lane's width along them
    // from the first piece clear of the crossing to the dead end.
    let area: f32 = red.indices.chunks(3).map(|t| (at(t[1]) - at(t[0])).perp_dot(at(t[2]) - at(t[0])).abs() * 0.5).sum();
    let reach = red.positions.iter().map(|p| Vec2::new(p[0], p[2]).length()).fold(f32::INFINITY, f32::min);
    let along = area / (2.0 * (nd_sim::roads::LANE_WIDTH - 0.24));
    assert!((along - (14.0 * 11.0 - reach)).abs() < 12.0, "{along:.0} m of red each way, from {reach:.0} m out of 154 m");
}
