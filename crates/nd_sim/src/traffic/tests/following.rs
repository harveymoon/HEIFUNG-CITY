//! Following and passing: what drivers see ahead.

use super::*;

#[test]
fn the_lookahead_sees_a_bus_as_long_as_it_is() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_street(Vec2::new(-100.0, 0.0)).unwrap().0;
    let east = roads.nearest_street(Vec2::new(100.0, 0.0)).unwrap().0;
    // Both points on the eastbound (right-hand, +y) side.
    let (route, s0, s1) = t.net.find_route(west, Vec2::new(-30.0, 2.0), east, Vec2::new(150.0, 2.0)).expect("route");
    assert_eq!(route.len(), 3, "lane, bend connector, lane");
    // A bus standing just past the start of the far lane.
    let bus_route = vec![route[2]];
    let bus = t.spawn_car(CitizenId::default(), None, bus_route, 6.0, 150.0, 0);
    t.cars[bus].bus = Some(Bus { route: crate::transit::RouteId::default(), next_stop: 0, passengers: Vec::new(), to_depot: false, retiring: false, depot: BuildingId::default() });
    let car = t.spawn_car(CitizenId::default(), None, route.clone(), s0, s1, 0);
    let lane = &t.net.lanes[route[0] as usize];
    let (gap, lead_v, _, _, _) = t.lookahead(&t.cars[car], lane);
    let expected = (lane.length - s0) + t.net.lanes[route[1] as usize].length + 6.0 - BUS_LENGTH;
    assert!((gap - expected).abs() < 1e-3, "gap {gap} vs {expected}: the bus is {BUS_LENGTH} m, not a car");
    assert_eq!(lead_v, 0.0);
}

#[test]
fn a_car_passes_a_waiting_left_turner_on_the_right() {
    let a = pass_scene();
    assert_eq!(a, pass_scene(), "deterministic");
}

/// [r39-cars] A truck longer than the loop it turns around in comes by its
/// own tail. It drives on: it took that tail for a vehicle standing ahead
/// and waited for itself, for hours (a bus, a semi and an articulated bus on
/// the short pieces of one junction in the middle of Harvey's DC2).
#[test]
fn a_long_truck_does_not_queue_behind_itself() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::new(5.0, 0.0)).unwrap().0;
    let (there, back) = (lane_of(&t, seg, Vec2::X, 0), lane_of(&t, seg, -Vec2::X, 0));
    let turn = |t: &Traffic, a: LaneId, b: LaneId| *t.net.lanes[a as usize].next.iter().find(|&&c| t.net.lanes[c as usize].next.first() == Some(&b)).expect("a turn at the dead end");
    // As short as the pieces between two carriageways of a junction.
    for l in [there, back] {
        t.net.lanes[l as usize].length = 3.0;
    }
    let (c1, c2) = (turn(&t, there, back), turn(&t, back, there));
    let round = t.net.lanes[there as usize].length + t.net.lanes[c1 as usize].length + t.net.lanes[back as usize].length + t.net.lanes[c2 as usize].length;
    let long = crate::vehicle::semi_length(crate::vehicle::CHASSIS_40);
    assert!(round < long + IDM_MIN_GAP, "the loop is shorter than the truck: {round:.1} m");
    let id = t.spawn_car(CitizenId::default(), None, vec![there, c1, back, c2, there], 1.0, 3.0, 0);
    t.cars[id].model.body = crate::vehicle::BodyType::Semi;
    t.cars[id].model.boxed = crate::vehicle::CHASSIS_40;
    for _ in 0..60 {
        t.step(1.0, 4);
        if t.cars.get(id).is_none_or(|c| c.idx == 4) {
            return;
        }
        assert_ne!(t.cars[id].blocked_by, Some(id), "waiting for itself");
    }
    panic!("still at {} of 5 after a minute: {:?}", t.cars[id].idx, t.stop_reason(id));
}
