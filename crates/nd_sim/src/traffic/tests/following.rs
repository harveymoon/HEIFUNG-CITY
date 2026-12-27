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

/// The line of a street around these corners, as the road tool lays it.
pub(super) fn curved(corners: &[Vec2], lanes: u8) -> Vec<Vec2> {
    let spec = crate::roads::WaySpec::new(crate::roads::RoadKind::Street, lanes, lanes, None);
    crate::roads::around_corners(&crate::roads::Drawn { points: corners, ..Default::default() }, spec).points
}

/// [r46-bends] A curve is laid in many short pieces. A red light or a queue behind one is
/// seen as far off as on a straight street, and nobody stands on the brakes. (Drivers looked
/// four lanes ahead, however short: the light came into sight 10 m before it.)
#[test]
fn a_light_behind_a_curve_is_seen_in_time() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&curved(&[Vec2::new(-400.0, 0.0), Vec2::ZERO, Vec2::new(0.0, 300.0)], 1), 1, 1);
    roads.add_polyline(&[Vec2::new(-200.0, 50.0), Vec2::new(200.0, 50.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let side = LANE_WIDTH * 0.5;
    let (mut around, mut hardest, mut stops): (Vec<(CarId, Option<f32>)>, f32, usize) = (Vec::new(), 0.0, 0);
    for quarter in 0..4 * 600 {
        if quarter % 32 == 0 {
            around.push((send(&mut t, &roads, Vec2::new(-380.0, side), Vec2::new(-side, 280.0)), None));
        }
        if quarter % 36 == 0 {
            send(&mut t, &roads, Vec2::new(-190.0, 50.0 + side), Vec2::new(190.0, 50.0 + side));
            send(&mut t, &roads, Vec2::new(190.0, 50.0 - side), Vec2::new(-190.0, 50.0 - side));
        }
        for id in t.step(0.25, 1) {
            t.remove_car(id);
            around.retain(|x| x.0 != id);
        }
        for (id, before) in &mut around {
            let c = &t.cars[*id];
            if c.entering {
                continue;
            }
            if let Some(v) = before.replace(c.v) {
                hardest = hardest.max((v - c.v) * 4.0);
                stops += (c.v < 0.1 && v >= 0.1) as usize;
            }
        }
    }
    assert!(stops > 10, "the light stopped only {stops}");
    assert!(hardest < 4.5, "somebody braked with {hardest} m/s²");
}

/// [r46-bends] As many cars come out of a queue around a curve as down a straight street.
/// (They stopped at every joint of it until the piece behind was free.)
#[test]
fn a_curve_lets_as_many_through_as_a_straight_street() {
    let through = |line: &[Vec2], lanes: u8| {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(line, lanes, lanes);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let (n, side) = (line.len(), LANE_WIDTH * 0.5);
        let (first, last) = ((line[1] - line[0]).normalize(), (line[n - 1] - line[n - 2]).normalize());
        let (from, to) = (line[0] + first * 12.0 + first.perp() * side, line[n - 1] - last * 5.0 + last.perp() * side);
        let (a, b) = (roads.nearest_street(from).unwrap().0, roads.nearest_street(to).unwrap().0);
        let (route, s, end) = t.net.find_route(a, from, b, to).expect("route");
        // Sixty of them, standing one behind the other up to where the curves begin.
        for k in 0..60 {
            let at = s + 420.0 - 7.0 * k as f32;
            let id = t.spawn_car(CitizenId::default(), None, route.clone(), at, end, 0);
            for lane in &mut t.net.lanes {
                lane.cars.retain(|&c| c != id);
            }
            let c = &mut t.cars[id];
            (c.entering, c.inside, c.s, c.v, c.lateral) = (false, false, at, 0.0, 0.0);
            t.net.lanes[route[0] as usize].cars.insert(0, id);
        }
        let (mut quarter, mut gone) = (0, Vec::new());
        while gone.len() < 60 && quarter < 4 * 900 {
            quarter += 1;
            for id in t.step(0.25, 1) {
                t.remove_car(id);
                gone.push(quarter);
            }
        }
        assert_eq!(gone.len(), 60, "all of them come through");
        3600.0 * 40.0 / ((gone[50] - gone[10]) as f32 * 0.25)
    };
    let p = Vec2::new;
    for lanes in 1..=2 {
        let straight = through(&[p(-450.0, 0.0), p(300.0, 0.0)], lanes);
        for corners in [&[p(-450.0, 0.0), p(0.0, 0.0), p(0.0, 300.0)][..], &[p(-450.0, 0.0), p(0.0, 0.0), p(0.0, 70.0), p(70.0, 70.0), p(70.0, 300.0)]] {
            let around = through(&curved(corners, lanes), lanes);
            assert!(around > straight * 0.9, "{around} an hour around {corners:?}, {straight} straight on, {lanes} lanes");
        }
    }
}
