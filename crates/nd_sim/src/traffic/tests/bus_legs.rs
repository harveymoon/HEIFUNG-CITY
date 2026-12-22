//! [r25-buses] Bus lines never turn back (Harvey's flag 2 of 2026-12-01: a
//! bus U-turned under the highway between two stops), lanes straight on
//! over a short link to the lane the next junction's turn needs, and a bus
//! leaving a stop just before a left turn gets into the turn lane.

use super::*;
use crate::transit::{BusStop, LineProblem, Transit};

/// Two 2+2 avenues crossing (a signalled four-way with U-turns), ending in
/// dead ends, and a street round the north-west block: (0, 200) west to
/// (-300, 200) and south to the west arm at (-300, 0).
fn avenues_and_block() -> RoadNetwork {
    let mut net = RoadNetwork::default();
    net.add_polyline(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 2, 2);
    net.add_polyline(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 2, 2);
    net.add_polyline(&[Vec2::new(0.0, 200.0), Vec2::new(-300.0, 200.0), Vec2::new(-300.0, 0.0)], 1, 1);
    net
}

fn turns_back(t: &Traffic, route: &[LaneId]) -> bool {
    route.iter().any(|&l| t.net.lanes[l as usize].uturn || t.net.lanes[l as usize].turnaround)
}

/// A stop on `lane` at `s`.
fn stop_on(t: &Traffic, lane: LaneId, s: f32) -> BusStop {
    let LaneKind::Road { segment, .. } = t.net.lanes[lane as usize].kind else { panic!("a road lane") };
    BusStop { segment, pos: t.net.lanes[lane as usize].point_at(s).0, stats: Default::default(), back: false }
}

/// A car on `route` made a bus (its line and depot are only ids here).
fn bus_on(t: &mut Traffic, route: Vec<LaneId>, s0: f32, s1: f32) -> CarId {
    let car = t.spawn_car(CitizenId::default(), None, route, s0, s1, 0);
    t.cars[car].bus = Some(Bus { route: Default::default(), next_stop: 1, passengers: Vec::new(), to_depot: false, retiring: false, depot: Default::default() });
    car
}

#[test]
fn a_bus_goes_round_the_block_where_a_car_would_u_turn() {
    let roads = avenues_and_block();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    // East along the west arm from x = -200, to x = -350 going west: the
    // U-turn at the lights is far the shorter way.
    let west = roads.nearest_street(Vec2::new(-150.0, 0.0)).unwrap().0;
    let far_west = roads.nearest_street(Vec2::new(-350.0, 0.0)).unwrap().0;
    let from = lane_of(&t, west, Vec2::X, 1);
    let to = lane_of(&t, far_west, -Vec2::X, 1);
    let (s0, _) = t.net.lanes[from as usize].project(Vec2::new(-200.0, 0.0));
    let (s1, _) = t.net.lanes[to as usize].project(Vec2::new(-350.0, 0.0));
    let (car_way, _, _) = t.net.route_lanes(from, s0, to, s1).expect("a car's way");
    assert!(car_way.iter().any(|&l| t.net.lanes[l as usize].uturn), "a car U-turns at the lights: {car_way:?}");
    // The bus line's leg: round the block.
    let (a, b) = (stop_on(&t, from, s0), stop_on(&t, to, s1));
    let ((lanes, _, _), back) = t.net.find_bus_leg(a.segment, a.pos, b.segment, b.pos).expect("a leg");
    assert!(!back && !turns_back(&t, &lanes), "no U-turn, no turning circle: {lanes:?}");
    let metres = crate::geom::path_length(&t.net.polyline(&lanes, s0, s1));
    let (legal, _) = t.net.legal_metres(from, s0, to, s1).expect("a legal way");
    assert!(metres > 700.0 && metres < legal * 1.3, "round the block ({metres:.0} m, the shortest legal {legal:.0} m)");
    // (The way back, b to a, has only the west dead end's circle: said.)
    assert!(Transit::check_stops(&t.net, &[a, b]).iter().all(|p| p.leg() != Some(0) || !matches!(p, LineProblem::TurnsBack { .. } | LineProblem::Detour { .. })));
    // Driven, and re-planned from a stall: still no U-turn.
    let bus = bus_on(&mut t, lanes.clone(), s0, s1);
    let (used, _, arrived) = drive(&mut t, bus);
    assert!(arrived && !turns_back(&t, &used), "it drove round and arrived: {used:?}");
    let bus = bus_on(&mut t, lanes, s0, s1);
    let found = t.route_from_here(bus, to, s1).expect("a way from here");
    assert!(!turns_back(&t, &found), "a bus's way from where it stands never turns back");
    assert!(t.net.route_replan_bus(from, s0, to, s1, &[], None).is_some_and(|r| !turns_back(&t, &r.0)));
}

#[test]
fn a_leg_with_no_way_but_turning_back_keeps_it_and_says_where() {
    // The avenues alone: from the west arm going east back to it going
    // west there is no way but the U-turn (or a dead end's circle).
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 2, 2);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0;
    let from = lane_of(&t, west, Vec2::X, 1);
    let to = lane_of(&t, west, -Vec2::X, 1);
    let (s0, _) = t.net.lanes[from as usize].project(Vec2::new(-200.0, 0.0));
    let (s1, _) = t.net.lanes[to as usize].project(Vec2::new(-300.0, 0.0));
    let (a, b) = (stop_on(&t, from, s0), stop_on(&t, to, s1));
    let ((lanes, _, _), back) = t.net.find_bus_leg(a.segment, a.pos, b.segment, b.pos).expect("a leg all the same");
    assert!(back && turns_back(&t, &lanes), "it turns back, and knows it: {lanes:?}");
    let problems = Transit::check_stops(&t.net, &[a, b]);
    let at: Vec<(usize, Vec2)> = problems.iter().filter_map(|p| match p {
        LineProblem::TurnsBack { leg, at, .. } => Some((*leg, *at)),
        _ => None,
    }).collect();
    assert_eq!(at.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0, 1], "both legs say so: {problems:?}");
    assert!(at.iter().all(|x| x.1.x < 10.0 && x.1.y.abs() < 410.0), "with where: {at:?}");
    assert!(problems.iter().all(|p| !p.blocks() && !p.is_note()), "a warning: the line still runs");
}

/// A 2+2 main street from the east ending in a T on a 2+2 street at
/// x = -`gap`, and a side street off it at x = 0 to the side that is left
/// for traffic heading west (`side` y): Harvey's two junctions 24 m apart.
fn short_link(gap: f32, side: f32) -> RoadNetwork {
    let mut net = RoadNetwork::default();
    net.add_polyline(&[Vec2::new(400.0, 0.0), Vec2::new(-gap, 0.0)], 2, 2);
    net.add_polyline(&[Vec2::new(-gap, -300.0), Vec2::new(-gap, 300.0)], 2, 2);
    net.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 300.0 * side)], 1, 1);
    net
}

/// The westbound approach to the junction at x = 0: its lanes, leftmost first.
fn westbound_at_zero(t: &Traffic) -> &Approach {
    t.net.approaches.iter().find(|a| t.net.lanes[a.lanes[0] as usize].end().distance(Vec2::ZERO) < 25.0 && t.net.lanes[a.lanes[0] as usize].end().x > 0.0 && (t.net.lanes[a.lanes[0] as usize].end() - t.net.lanes[a.lanes[0] as usize].start()).x < 0.0).expect("the westbound approach at x = 0")
}

#[test]
fn over_a_short_link_the_lane_the_next_turn_needs_is_reached_straight_on() {
    // Which side is left for traffic heading west.
    let side = {
        let roads = short_link(200.0, 1.0);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let ap = westbound_at_zero(&t);
        let branch_left = ap.lanes.iter().flat_map(|&l| t.net.lanes[l as usize].next.iter()).any(|&c| t.net.lanes[c as usize].turn < 0);
        if branch_left { 1.0 } else { -1.0 }
    };
    // Far apart: the plain default, a left-only lane.
    let roads = short_link(200.0, side);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    assert_eq!(westbound_at_zero(&t).arrows, vec![LEFT, STRAIGHT], "far apart: left-only and straight");
    // 30 m apart: the left lane goes straight on too, into the lane the
    // left turn at the next junction is made from.
    let roads = short_link(30.0, side);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let ap = westbound_at_zero(&t).clone();
    assert_eq!(ap.arrows, vec![LEFT | STRAIGHT, STRAIGHT], "a short link: the left lane may go straight on");
    // The bus from a stop on the westbound kerb at x = 200 to the street
    // at x = -30 to the left of it: straight on in the left lane, left,
    // no U-turn, about the direct way.
    let east = roads.nearest_street(Vec2::new(200.0, 0.0)).unwrap().0;
    let from = lane_of(&t, east, -Vec2::X, 1);
    let (s0, _) = t.net.lanes[from as usize].project(Vec2::new(200.0, 0.0));
    let arm = roads.nearest_street(Vec2::new(-30.0, 150.0 * side)).unwrap().0;
    let to = lane_of(&t, arm, Vec2::new(0.0, side), 1);
    let (s1, _) = t.net.lanes[to as usize].project(Vec2::new(-30.0, 150.0 * side));
    let (a, b) = (stop_on(&t, from, s0), stop_on(&t, to, s1));
    let ((lanes, _, _), back) = t.net.find_bus_leg(a.segment, a.pos, b.segment, b.pos).expect("a leg");
    assert!(!back && !turns_back(&t, &lanes), "{lanes:?}");
    assert!(lanes.iter().any(|&l| t.net.lanes[l as usize].turn < 0), "a left turn");
    let metres = crate::geom::path_length(&t.net.polyline(&lanes, s0, s1));
    assert!(metres < 420.0, "the direct way: {metres:.0} m");
    let bus = bus_on(&mut t, lanes, s0, s1);
    let (used, _, arrived) = drive(&mut t, bus);
    assert!(arrived && used.iter().any(|&l| t.net.lanes[l as usize].turn < 0) && !turns_back(&t, &used), "driven: {used:?}");
    // The player's own arrows stand as they are set.
    let mut t2 = Traffic::default();
    t2.rebuild(&roads);
    t2.set_lane_use(&roads, ap.segment, ap.node, Some(vec![LEFT, STRAIGHT])).expect("the player's arrows");
    assert_eq!(westbound_at_zero(&t2).arrows, vec![LEFT, STRAIGHT]);
}

#[test]
fn a_bus_leaving_a_stop_just_before_a_left_turn_gets_into_the_turn_lane() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 2, 2);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    // The stop on the eastbound kerb 70 m before the junction; the next
    // stop on the arm to the left.
    let west = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0;
    let from = lane_of(&t, west, Vec2::X, 1);
    let (s0, _) = t.net.lanes[from as usize].project(Vec2::new(-70.0, 0.0));
    let left = t.net.lanes[from as usize].left.expect("a lane beside");
    let turn = *t.net.lanes[left as usize].next.iter().find(|&&c| t.net.lanes[c as usize].turn < 0 && !t.net.lanes[c as usize].uturn).expect("a left turn");
    let arm_lane = t.net.lanes[turn as usize].next[0];
    let LaneKind::Road { segment: arm, .. } = t.net.lanes[arm_lane as usize].kind else { panic!() };
    let dir = (t.net.lanes[arm_lane as usize].end() - t.net.lanes[arm_lane as usize].start()).normalize();
    let to = lane_of(&t, arm, dir, 1);
    let s1 = 150.0;
    let (a, b) = (stop_on(&t, from, s0), stop_on(&t, to, s1));
    let ((lanes, s0, s1), back) = t.net.find_bus_leg(a.segment, a.pos, b.segment, b.pos).expect("a leg");
    assert!(!back && lanes.contains(&left) && lanes.contains(&turn), "into the left lane, then left: {lanes:?}");
    let bus = bus_on(&mut t, lanes, s0, s1);
    let (used, _, arrived) = drive(&mut t, bus);
    assert!(arrived && used.contains(&turn) && !turns_back(&t, &used), "it got into the turn lane and turned: {used:?}");
}
