//! [r45-apart] Vehicles keep off each other: a tail that reaches back over the
//! lanes it came along, the parked cars, whoever stands at the curb.

use super::*;
use crate::vehicle::BodyType;

/// Someone of `body` standing for good on the first lane of `way`, its front at `s`.
fn standing(t: &mut Traffic, way: Vec<LaneId>, s: f32, body: BodyType) -> CarId {
    let (lane, end) = (way[0], t.net.lanes[*way.last().unwrap() as usize].length - 5.0);
    let id = t.spawn_car(CitizenId::default(), None, way, s, end, 0);
    let c = &mut t.cars[id];
    c.model.body = body;
    (c.hold, c.v, c.lateral) = (1e6, 0.0, 0.0);
    if std::mem::replace(&mut c.entering, false) {
        c.inside = false;
        t.insert_sorted(lane, id);
    }
    id
}

/// How far along `way` the front of `id` is.
fn along(t: &Traffic, way: &[LaneId], id: CarId) -> f32 {
    let c = &t.cars[id];
    let k = way.iter().position(|&l| l == c.route[c.idx]).expect("on the way");
    way[..k].iter().map(|&l| t.net.lanes[l as usize].length).sum::<f32>() + c.s
}

/// A street of two pieces with a bend between them, `lanes` each way: the lanes
/// east of the first piece and the second, from the middle out.
fn bent(lanes: u8) -> (Traffic, Vec<LaneId>, Vec<LaneId>) {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-150.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(300.0, 20.0)], lanes, lanes);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let of = |p: Vec2| (0..lanes).map(|k| lane_of(&t, roads.nearest_street(p).unwrap().0, Vec2::X, k)).collect();
    let (first, second) = (of(Vec2::new(-75.0, 0.0)), of(Vec2::new(150.0, 10.0)));
    (t, first, second)
}

/// The short lane over the joint from `a` to `b`.
fn joint(t: &Traffic, a: LaneId, b: LaneId) -> LaneId {
    *t.net.lanes[a as usize].next.iter().find(|&&c| t.net.lanes[c as usize].next.contains(&b)).expect("runs on")
}

/// A truck standing across the joint of two pieces of street: whoever comes up
/// behind stops short of its tail, not of the piece its front is on.
#[test]
fn a_tail_across_a_joint_is_stopped_behind() {
    let (mut t, first, second) = bent(1);
    let (a, b) = (first[0], second[0]);
    let way = vec![a, joint(&t, a, b), b];
    let truck = standing(&mut t, vec![b], 4.0, BodyType::Semi);
    let from = t.net.lanes[a as usize].length - 80.0;
    let car = t.spawn_car(CitizenId::default(), None, way.clone(), from, 200.0, 0);
    for _ in 0..60 {
        t.step(1.0, 4);
    }
    let gap = along(&t, &way, truck) - t.cars[truck].length() - along(&t, &way, car);
    assert!((0.5..6.0).contains(&gap), "stands behind its tail: {gap:.1} m");
}

/// A truck stuck in the middle of a junction, its trailer still back over the stop
/// line: one behind it who turns off there stops behind the trailer too.
#[test]
fn a_tail_over_the_stop_line_is_seen_by_one_who_turns_off() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let at = |x: f32, y: f32| roads.nearest_street(Vec2::new(x, y)).unwrap().0;
    let (route, s0, s1) = t.net.find_route(at(-200.0, 0.0), Vec2::new(-150.0, 0.5 * w), at(0.0, 200.0), Vec2::new(-0.5 * w, 150.0)).expect("route");
    let (approach, right) = (route[0], route[1]);
    assert_eq!(t.net.lanes[right as usize].turn, 1, "a right turn");
    let straight = *t.net.lanes[approach as usize].next.iter().find(|&&c| t.net.lanes[c as usize].turn == 0).expect("straight on");
    let on = t.net.lanes[straight as usize].next[0];
    let truck = standing(&mut t, vec![straight, on], 6.0, BodyType::Semi);
    let car = t.spawn_car(CitizenId::default(), None, route, s0, s1, 0);
    let mut green = 0;
    for _ in 0..150 {
        t.step(1.0, 4);
        green += (t.net.lanes[right as usize].green && t.cars[car].v < 0.1) as u32;
    }
    assert!(green > 10, "its light was green for a while ({green} s)");
    assert_eq!(t.cars[car].route[t.cars[car].idx], approach, "it has not turned off");
    let gap = t.net.lanes[approach as usize].length + 6.0 - t.cars[truck].length() - t.cars[car].s;
    assert!((0.5..6.0).contains(&gap), "stands behind the trailer: {gap:.1} m");
}

/// A street laid in short pieces: a bus lies over several of them, and those behind
/// it see its tail from as far back.
#[test]
fn a_bus_over_several_short_pieces_is_stopped_behind() {
    let mut points = vec![Vec2::new(-120.0, 0.0)];
    points.extend((0..8).map(|k| Vec2::new(k as f32 * 9.0, if k % 2 == 0 { 0.0 } else { 0.8 })));
    points.push(Vec2::new(250.0, 0.0));
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&points, 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let y = 0.5 * LANE_WIDTH;
    let at = |x: f32| roads.nearest_street(Vec2::new(x, y)).unwrap().0;
    let (way, s0, s1) = t.net.find_route(at(-60.0), Vec2::new(-90.0, y), at(200.0), Vec2::new(200.0, y)).expect("route");
    // (Its front on the fourth short piece.)
    let k = way.iter().position(|&l| t.net.lanes[l as usize].start().x > 26.0 && !t.net.lanes[l as usize].is_connector()).expect("a piece");
    let bus = standing(&mut t, way[k..].to_vec(), 3.0, BodyType::ArticulatedBus);
    let car = t.spawn_car(CitizenId::default(), None, way.clone(), s0, s1, 0);
    for _ in 0..60 {
        t.step(1.0, 4);
    }
    let gap = along(&t, &way, bus) - t.cars[bus].length() - along(&t, &way, car);
    assert!((0.5..6.0).contains(&gap), "stands behind its tail: {gap:.1} m");
}

/// Given a new way, a vehicle keeps the lanes its body still lies on behind it.
#[test]
fn a_new_way_keeps_the_lanes_under_the_body() {
    let (mut t, first, second) = bent(1);
    let way = vec![first[0], joint(&t, first[0], second[0]), second[0]];
    let truck = standing(&mut t, way.clone(), 100.0, BodyType::Semi);
    let mut c = t.cars[truck].clone();
    (c.idx, c.s) = (2, 5.0);
    c.go_by(&t.net, vec![second[0]]);
    assert_eq!((&c.route, c.idx), (&way, 2), "its trailer is still on the first piece");
    c.s = 60.0;
    c.go_by(&t.net, vec![second[0]]);
    assert_eq!((c.route, c.idx), (vec![second[0]], 0), "all of it is on the second");
}

/// Nobody changes lanes onto the tail of one whose front is on the next piece.
#[test]
fn nobody_changes_lanes_onto_a_tail() {
    let (mut t, first, second) = bent(2);
    let (left, right) = (first[0], first[1]);
    let truck = standing(&mut t, vec![second[0]], 3.0, BodyType::Semi);
    let len = t.net.lanes[left as usize].length;
    let car = t.spawn_car(CitizenId::default(), None, vec![right, left], len - 6.0, len - 1.0, 0);
    t.find_tails();
    assert!(t.change_ok(car, left, LC_SAFE_BRAKE).is_none(), "the trailer is there");
    t.remove_car(truck);
    t.find_tails();
    assert!(t.change_ok(car, left, LC_SAFE_BRAKE).is_some(), "free with the truck gone");
}

/// A wreck pushed to the edge is out of the way of those behind, its tail as well.
#[test]
fn a_wreck_at_the_edge_has_no_tail_in_the_way() {
    let (mut t, first, second) = bent(1);
    let (a, b) = (first[0], second[0]);
    let way = vec![a, joint(&t, a, b), b];
    let wreck = standing(&mut t, way, 60.0, BodyType::Sedan);
    let c = &mut t.cars[wreck];
    (c.idx, c.s, c.hold) = (2, 2.0, 0.0);
    t.net.lanes[a as usize].cars.clear();
    t.insert_sorted(b, wreck);
    t.find_tails();
    assert!(t.tails.contains_key(&a), "its tail is over the joint");
    t.crash(vec![wreck], CrashCause::OffRoad, 30.0);
    assert!(t.push_aside(wreck));
    t.find_tails();
    assert!(!t.tails.contains_key(&a), "all of it is at the edge");
}

/// On a short piece of street before the turning, the drivers on the piece before it
/// leave a gap for one who has to get over, or they push in where those can still stop. They
/// saw them only when beside them, and the one waiting stood there for as long as the stream
/// went on.
#[test]
fn one_on_a_short_piece_is_let_in_by_those_on_the_piece_before() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(22.0, 1.0), Vec2::new(300.0, 1.0)], 2, 0);
    roads.add_polyline(&[Vec2::new(22.0, 1.0), Vec2::new(22.0, 200.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let of = |x: f32, k: u8| lane_of(&t, roads.nearest_street(Vec2::new(x, 0.0)).unwrap().0, Vec2::X, k);
    let (left, right, before, after) = (of(8.0, 0), of(8.0, 1), of(-150.0, 1), of(200.0, 1));
    let len = |l: LaneId| t.net.lanes[l as usize].length;
    assert!(len(left) < 20.0, "a short piece: {:.1} m", len(left));
    let turn = *t.net.lanes[right as usize].next.iter().find(|&&c| t.net.lanes[c as usize].turn == 1).expect("a right turn");
    let way = vec![left, right, turn, t.net.lanes[turn as usize].next[0]];
    let stream = vec![before, joint(&t, before, right), right, joint(&t, right, after), after];
    let (at, end) = (len(left) - 1.5, len(after) - 20.0);
    let drive_on = |t: &mut Traffic| t.spawn_car(CitizenId::default(), None, stream.clone(), 5.0, end, 0);
    for _ in 0..40 {
        drive_on(&mut t);
        for id in [t.step(1.0, 4), t.step(1.0, 4)].concat() {
            t.remove_car(id);
        }
    }
    let one = t.spawn_car(CitizenId::default(), None, way.clone(), at, 100.0, 0);
    let mut turned = None;
    for tick in 0..240 {
        if tick % 2 == 0 {
            drive_on(&mut t);
        }
        for id in t.step(1.0, 4) {
            t.remove_car(id);
        }
        if t.cars.get(one).is_none_or(|c| c.idx >= 2) {
            turned = Some(tick);
            break;
        }
    }
    assert!(turned.is_some_and(|s| s < 90), "let in: {turned:?}");
}

/// Kept out of the next lane by the queue in it, a car goes on over the joint in its
/// own and changes further on; it stood at the end of the piece, with everyone behind.
#[test]
fn a_change_that_does_not_fit_is_put_off_to_the_next_piece() {
    let (mut t, first, second) = bent(2);
    let (left, right) = (first[0], first[1]);
    let len = t.net.lanes[left as usize].length;
    for k in 0..12 {
        standing(&mut t, vec![left], len - 1.0 - 7.0 * k as f32, BodyType::Sedan);
    }
    let way = vec![right, left, joint(&t, left, second[0]), second[0]];
    // (Beside the queue: before it, there would be room to change behind it.)
    let car = t.spawn_car(CitizenId::default(), None, way, len - 60.0, 250.0, 0);
    let (mut stood, mut arrived): (f32, bool) = (0.0, false);
    for _ in 0..90 {
        arrived = t.step(1.0, 4).contains(&car);
        if arrived {
            break;
        }
        stood = stood.max(t.cars[car].stalled);
    }
    assert!(stood < 4.0, "it never stood waiting: {stood:.0} s");
    assert!(arrived, "and got where it was going");
    let c = &t.cars[car];
    assert_eq!(c.route[c.idx], second[0], "in the lane it wanted");
}

/// One street with these cars parked along its eastbound lane, from tail to front.
fn parked_street(parked: Vec<(f32, f32)>) -> (Traffic, LaneId) {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let lane = lane_of(&t, roads.nearest_street(Vec2::ZERO).unwrap().0, Vec2::X, 0);
    t.parked.lanes.insert(lane, parked);
    (t, lane)
}

/// Cars parked all along the street, one every 6.5 m.
fn full_curb() -> Vec<(f32, f32)> {
    (0..46).map(|k| 6.5 * k as f32).map(|s| (s, s + 4.8)).collect()
}

fn clear_of_parked(t: &Traffic, lane: LaneId, tail: f32, front: f32) -> bool {
    t.parked.lanes[&lane].iter().all(|&(a, b)| a >= front || b <= tail)
}

/// A truck unloads in a gap between the parked cars; where there is none it turns in
/// at the gate.
#[test]
fn a_truck_unloads_between_the_parked_cars() {
    let (mut t, lane) = parked_street(vec![(88.0, 92.8), (94.5, 99.3), (112.0, 116.8), (118.5, 123.3)]);
    let truck = standing(&mut t, vec![lane], 98.0, BodyType::PanelTruck);
    t.pull_in_queued(truck, 45.0);
    let c = &t.cars[truck];
    assert!(c.entering && !c.inside, "at the curb");
    assert!(clear_of_parked(&t, lane, c.s - c.length(), c.s) && (c.s - 98.0).abs() < 25.0, "in the gap near its door: {:.1}", c.s);
    let (mut t, lane) = parked_street(full_curb());
    let truck = standing(&mut t, vec![lane], 98.0, BodyType::PanelTruck);
    t.pull_in_queued(truck, 45.0);
    assert!(t.cars[truck].inside && t.drive_ins.iter().any(|d| d.car == truck), "no gap: seen turning in at the gate");
}

/// One that pulls in while it is still moving over from the lane beside stands
/// along the curb all the same.
#[test]
fn one_that_pulls_in_halfway_across_stands_along_the_curb() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], 2, 2);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let street = roads.nearest_street(Vec2::ZERO).unwrap().0;
    let (inner, outer) = (lane_of(&t, street, Vec2::X, 0), lane_of(&t, street, Vec2::X, 1));
    let van = t.spawn_car(CitizenId::default(), None, vec![inner], 60.0, 200.0, 0);
    t.cars[van].v = 6.0;
    t.change_lane(van, outer, Some(vec![outer]));
    while t.cars[van].lateral.abs() > LANE_WIDTH * 0.5 {
        t.step(0.5, 1);
    }
    let turned = |t: &Traffic| t.cars[van].heading.sin().abs();
    assert!(turned(&t) > 0.1, "in the middle of its lane change: {:.2}", turned(&t));
    t.pull_in_queued(van, 45.0);
    t.step(1.0, 2);
    let c = &t.cars[van];
    assert!(c.entering && turned(&t) < 0.02, "along the curb: {:.2}", turned(&t));
    assert!((c.pos.y.abs() - t.net.lanes[outer as usize].start().y.abs() - LANE_WIDTH * 0.6).abs() < 0.1, "at the curb: {:?}", c.pos);
}

/// Two that stop at one place in the same minute stand one behind the other; where
/// nothing is free, one on its beat gets no place and one at a call stands there.
#[test]
fn two_stopping_at_one_place_stand_apart() {
    let (mut t, lane) = parked_street(vec![(94.5, 99.3)]);
    let mut at = Vec::new();
    for _ in 0..2 {
        let id = standing(&mut t, vec![lane], 100.0, BodyType::Sedan);
        let len = t.cars[id].length();
        at.push((t.stand_at_curb(id, false).expect("a free place").0.x, len));
        t.remove_car(id);
    }
    assert!((at[0].0 - at[1].0).abs() > at[0].1, "apart: {at:?}");
    for (x, len) in at {
        let s = x - t.net.lanes[lane as usize].start().x;
        assert!(s - len * 0.5 >= 99.3 || s + len * 0.5 <= 94.5, "not in the parked car: {s:.1}");
    }
    let (mut t, lane) = parked_street(full_curb());
    let id = standing(&mut t, vec![lane], 100.0, BodyType::Sedan);
    assert!(t.stand_at_curb(id, false).is_none(), "nowhere to stop on its beat");
    assert!(t.stand_at_curb(id, true).is_some(), "at a call it stops all the same");
}

/// Coming up to where it will stop, a driver aims for a place that is free there.
#[test]
fn one_about_to_stop_aims_for_a_free_place() {
    let (mut t, lane) = parked_street(vec![(94.5, 99.3), (101.0, 105.8), (107.5, 112.3)]);
    let car = t.spawn_car(CitizenId::default(), None, vec![lane], 60.0, 104.0, 0);
    t.cars[car].v = 8.0;
    t.aim_for_curbs(vec![car], vec![]);
    let c = &t.cars[car];
    assert!(clear_of_parked(&t, lane, c.s_end - c.length(), c.s_end), "a free place: {:.1}", c.s_end);
    assert!(c.s_end > 60.0 + 8.0 * 8.0 / (2.0 * IDM_BRAKE), "that it can still stop at: {:.1}", c.s_end);
    // Too late for the place before it: on to the one after.
    let late = t.spawn_car(CitizenId::default(), None, vec![lane], 85.0, 104.0, 0);
    t.cars[late].v = 9.0;
    t.aim_for_curbs(vec![late], vec![]);
    assert!(t.cars[late].s_end > 112.3, "the next one along: {:.1}", t.cars[late].s_end);
}

/// [r47-small] One that stops at the curb steers over while it still rolls, into a place with
/// room to: nobody is set over there from the middle of the lane.
#[test]
fn who_stops_at_the_curb_rolls_in() {
    for body in [BodyType::Sedan, BodyType::PanelTruck, BodyType::Semi] {
        let (mut t, lane) = parked_street(vec![(60.0, 64.8), (118.0, 122.8)]);
        let id = t.spawn_car(CitizenId::default(), None, vec![lane], 20.0, 125.0, 0);
        t.cars[id].model.body = body;
        let slides = |t: &Traffic, most: f32| {
            for p in t.cars[id].drive.last_step().windows(2) {
                let went = p[1].0 - p[0].0;
                assert!(went.y.abs() <= 0.05 + most * went.x, "{body:?} goes {:.2} m to the side on {:.2} m at {:.0}", went.y, went.x, p[1].0.x);
            }
        };
        let arrived = (0..30).any(|_| {
            t.aim_for_curbs(vec![id], vec![]);
            let there = t.step(4.0, 8).contains(&id);
            slides(&t, 0.45);
            there
        });
        let c = &t.cars[id];
        let (tail, front) = (c.s - c.length(), c.s);
        assert!(arrived && (front < 117.1 && tail > 71.0 || tail > 129.0), "{body:?} stops clear of the parked cars: {tail:.1} to {front:.1}");
        assert!((c.lateral - LANE_WIDTH * 0.6).abs() < 0.25, "{body:?} at the curb as it stops: {:.2}", c.lateral);
        t.pull_in_queued(id, 45.0);
        let was = t.cars[id].pos;
        t.step(4.0, 8);
        assert!(t.cars[id].pos.distance(was) < 0.3, "{body:?} and stays there: {:.2}", t.cars[id].pos.distance(was));
    }
}

/// [r47-small] Who makes room for something beside the street steers over gently, and back: one
/// that has to stop on the way does not stand askew. Nor does a drunk who crawls along in a queue.
#[test]
fn who_makes_room_does_not_stand_askew() {
    for drunk in [0.0, 1.0] {
        let (mut t, lane) = parked_street(vec![]);
        let id = t.spawn_car(CitizenId::default(), None, vec![lane], 110.0, 280.0, 0);
        t.cars[id].drive.profile = DriverProfile { assigned: true, drunk, ..Default::default() };
        if drunk == 0.0 {
            t.scenes = vec![SceneZone::new(Vec2::new(0.0, 3.35), 0.0, 4.0, 1.1)];
        }
        let (mut askew, mut aside) = (0.0f32, 0.0f32);
        for _ in 0..90 {
            t.cars[id].v = t.cars[id].v.min(1.5);
            t.step(0.5, 1);
            let c = &t.cars[id];
            (askew, aside) = (askew.max(c.heading.to_degrees().abs()), aside.max((c.pos.y - LANE_WIDTH * 0.5).abs()));
        }
        assert!(askew < 12.0, "drunk {drunk}: {askew:.0} degrees off its lane");
        assert!(aside > if drunk == 0.0 { 0.7 } else { 0.3 }, "drunk {drunk}: goes over, by {aside:.2} m");
        let c = &t.cars[id];
        assert!(c.s > 170.0 && c.drive.dodge.abs() < 0.05, "past it at {:.0} m, and back in its lane: {:.2}", c.s, c.drive.dodge);
    }
}

/// [r47-small] So does one whose stop lies right behind a corner: it looks for its place before
/// it is around it, and does not stop with its tail in the junction.
#[test]
fn who_stops_behind_a_corner_rolls_in_too() {
    let (roads, w) = (street_cross(), LANE_WIDTH);
    for to in [Vec2::new(9.0, 0.5 * w), Vec2::new(-0.5 * w, 9.0)] {
        for body in [BodyType::Sedan, BodyType::PanelTruck, BodyType::Semi] {
            let mut t = Traffic::default();
            t.rebuild(&roads);
            let id = send(&mut t, &roads, Vec2::new(-150.0, 0.5 * w), to);
            t.cars[id].model.body = body;
            let arrived = (0..40).any(|_| {
                t.aim_for_curbs(vec![id], vec![]);
                let there = t.step(4.0, 8).contains(&id);
                for p in t.cars[id].drive.last_step().windows(2) {
                    let ahead = Vec2::from_angle(crate::geom::lerp_angle(p[0].1, p[1].1, 0.5));
                    let (on, aside) = ((p[1].0 - p[0].0).dot(ahead), (p[1].0 - p[0].0).perp_dot(ahead).abs());
                    assert!(aside <= 0.15 + 0.45 * on, "{body:?} goes {aside:.2} m to the side on {on:.2} m at {:.0}", p[1].0);
                }
                there
            });
            let c = &t.cars[id];
            assert!(arrived && c.s - c.length() > 0.5, "{body:?} stops clear of the junction: its front at {:.1} m", c.s);
            assert!((c.lateral - w * 0.6).abs() < 0.25, "{body:?} at the curb as it stops: {:.2}", c.lateral);
        }
    }
}

/// `id` drives to the end of its way and stops at the curb there; on the way it goes to the side
/// no faster than it can steer.
fn rolls_to_the_curb(t: &mut Traffic, id: CarId, what: &str) {
    let arrived = (0..60).any(|_| {
        t.aim_for_curbs(vec![id], vec![]);
        let there = t.step(4.0, 8).contains(&id);
        for p in t.cars[id].drive.last_step().windows(2) {
            let ahead = Vec2::from_angle(crate::geom::lerp_angle(p[0].1, p[1].1, 0.5));
            let (on, aside) = ((p[1].0 - p[0].0).dot(ahead), (p[1].0 - p[0].0).perp_dot(ahead).abs());
            assert!(aside <= 0.2 + 0.5 * on, "{what}: {aside:.2} m to the side on {on:.2} m at {:.0}", p[1].0);
        }
        there
    });
    let c = &t.cars[id];
    assert!(arrived, "{what}: there");
    assert!((c.lateral - LANE_WIDTH * 0.6).abs() < 0.25, "{what}: at the curb as it stops: {:.2}", c.lateral);
}

/// [r47-small] A bend lies in pieces of some 4 m: the curb goes on along all of them, and who is
/// to stop on one of them rolls to it over the ones before, and past the cars parked there.
#[test]
fn who_stops_in_a_bend_rolls_in_along_its_pieces() {
    let w = LANE_WIDTH;
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&super::following::curved(&[Vec2::new(-300.0, 0.0), Vec2::ZERO, Vec2::new(0.0, 300.0)], 1), 1, 1);
    for body in [BodyType::Sedan, BodyType::PanelTruck, BodyType::Semi] {
        for parked in [false, true] {
            let mut t = Traffic::default();
            t.rebuild(&roads);
            let whole = send(&mut t, &roads, Vec2::new(-200.0, 0.5 * w), Vec2::new(-0.5 * w, 200.0));
            let way = t.cars[whole].route.clone();
            t.remove_car(whole);
            let pieces: Vec<usize> = (0..way.len()).filter(|&k| !t.net.lanes[way[k] as usize].is_connector()).collect();
            let k = pieces[pieces.len() / 2];
            assert!(pieces.len() >= 5 && t.net.lanes[way[k] as usize].length < 12.0, "a short piece in the middle of the bend: {}", t.net.lanes[way[k] as usize].length);
            if parked {
                t.parked.lanes.insert(way[k], vec![(0.0, t.net.lanes[way[k] as usize].length)]);
            }
            let s_end = t.net.lanes[way[k] as usize].length * 0.5;
            let id = t.spawn_car(CitizenId::default(), None, way[..=k].to_vec(), 150.0, s_end, 0);
            t.cars[id].model.body = body;
            let what = format!("{body:?}, a car parked there {parked}");
            rolls_to_the_curb(&mut t, id, &what);
            let on = *t.cars[id].route.last().unwrap();
            assert!(way.contains(&on) && (!parked || on != way[k]), "{what}: on its way, not in the parked car");
        }
    }
}

/// [r47-small] One that has to change into the lane at the curb first does that, and then rolls
/// in, in one go or one after the other.
#[test]
fn who_changes_lanes_first_rolls_in_too() {
    for body in [BodyType::Sedan, BodyType::PanelTruck, BodyType::Semi] {
        for on in [30.0, 45.0, 90.0] {
            let mut roads = RoadNetwork::default();
            roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
            let mut t = Traffic::default();
            t.rebuild(&roads);
            let seg = roads.alive_segments().next().unwrap().0;
            let (inner, curb) = (lane_of(&t, seg, Vec2::X, 0), lane_of(&t, seg, Vec2::X, 1));
            let id = t.spawn_car(CitizenId::default(), None, vec![inner, curb], 100.0, 100.0 + on, 0);
            t.cars[id].model.body = body;
            t.cars[id].v = 6.0;
            rolls_to_the_curb(&mut t, id, &format!("{body:?}, {on} m"));
        }
    }
}

/// [r47-small] A house across a one-way street, or on a footpath off the street: its place on
/// the street is at the curb, not in the second lane.
#[test]
fn a_way_ends_at_the_curb() {
    let (l, r) = (Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0));
    for (fwd, bwd) in [(2, 0), (2, 2), (1, 1), (3, 3)] {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[l, r], fwd, bwd);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let seg = roads.alive_segments().next().unwrap().0;
        let half = roads.segment(seg).half_width();
        for y in [half + 1.0, -half - 1.0, 0.0] {
            let (lane, _, _) = t.net.nearest_lane_on(seg, Vec2::new(10.0, y)).unwrap();
            let l = &t.net.lanes[lane as usize];
            assert!(l.right.is_none(), "{fwd}+{bwd}, a place {y} m to the side");
            assert!(bwd == 0 || y * l.start_dir().x >= 0.0, "{fwd}+{bwd}: on the side of the place");
        }
        // One that drives there is in the lane it is in.
        for &lane in t.net.lanes_on(&seg).unwrap() {
            let at = t.net.lanes[lane as usize].point_at(50.0).0;
            assert_eq!(t.net.nearest_lane_on(seg, at).unwrap().0, lane);
        }
    }
}

/// In its last step `id` has gone no way backward.
fn nobody_goes_back(t: &Traffic, id: CarId, what: &str) {
    for p in t.cars[id].drive.last_step().windows(2) {
        let on = (p[1].0 - p[0].0).dot(Vec2::from_angle(p[1].1));
        assert!(on > -0.1, "{what}: {:.1} m back at {:.0}", -on, p[1].0);
    }
}

/// [r47-small] A truck that gets over to the curb only past its gate stops there. (It was set
/// back to the gate.)
#[test]
fn a_truck_past_its_gate_is_not_set_back() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.alive_segments().next().unwrap().0;
    let (inner, curb) = (lane_of(&t, seg, Vec2::X, 0), lane_of(&t, seg, Vec2::X, 1));
    let load = Some(Cargo { from: Default::default(), to: Default::default(), resource: crate::market::Resource::Parts, amount: 1.0, price: 1.0 });
    let truck = t.spawn_car(CitizenId::default(), load, vec![inner], 100.0, 400.0, 0);
    t.step(4.0, 8);
    assert!(!t.cars[truck].entering && t.cars[truck].v > 2.0, "under way");
    let s = t.cars[truck].s;
    t.cars[truck].s_end = s - 15.0;
    t.change_lane(truck, curb, Some(vec![curb]));
    let there = (0..10).any(|_| {
        let there = t.step(4.0, 8).contains(&truck);
        nobody_goes_back(&t, truck, "past its gate");
        there
    });
    assert!(there && t.cars[truck].s >= s, "there, {:.1} m on", t.cars[truck].s - s);
}

/// [r47-small] Where the street before a gate is full, one who comes out goes into a gap further
/// back, and is not drawn sliding there.
#[test]
fn who_comes_out_further_back_is_there_at_once() {
    for (gate_taken, what) in [(false, "at the curb"), (true, "inside")] {
        let (mut t, lane) = parked_street(Vec::new());
        for k in (0..30).filter(|k| *k != 11 && *k != 12) {
            standing(&mut t, vec![lane], 40.0 + 7.0 * k as f32, BodyType::Sedan);
        }
        if gate_taken {
            let van = standing(&mut t, vec![lane], 166.0, BodyType::BoxVan);
            t.pull_in(van, 1e6);
        }
        let id = t.spawn_car(CitizenId::default(), None, vec![lane], 166.0, 290.0, 0);
        assert!(t.cars[id].inside, "{what}: no room");
        for _ in 0..40 {
            t.step(4.0, 8);
            assert!(t.cars[id].inside == (gate_taken && t.cars[id].entering), "{what}: waits there");
            nobody_goes_back(&t, id, what);
        }
        let c = &t.cars[id];
        assert!(!c.entering && c.s < 140.0, "{what}: in the gap behind: {:.1}", c.s);
    }
}

/// [r47-small] The place somebody rolls into is not another's.
#[test]
fn two_rolling_in_take_two_places() {
    let (mut t, lane) = parked_street(Vec::new());
    let ids = [90.0, 78.0].map(|s| {
        let id = t.spawn_car(CitizenId::default(), None, vec![lane], s, 130.0, 0);
        t.cars[id].v = 6.0;
        id
    });
    for id in ids {
        t.aim_for_curbs(vec![id], vec![]);
    }
    let [a, b] = ids.map(|id| t.cars[id].s_end);
    assert!((a - 130.0).abs() < 0.1 && b < a - t.cars[ids[0]].length(), "one behind the other: {a:.1}, {b:.1}");
}

/// Behind a left turner nobody squeezes past where cars are parked along the lane.
#[test]
fn nobody_passes_a_left_turner_through_the_parked_cars() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let lane = lane_of(&t, roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0, Vec2::X, 0);
    warm_up(&mut t, &roads, false);
    // (Up to the junction: past the last of them there would be room.)
    t.parked.lanes.insert(lane, (30..62).map(|k| 6.5 * k as f32).map(|s| (s, s + 4.8)).collect());
    let turner = send(&mut t, &roads, Vec2::new(-60.0, 0.5 * w), Vec2::new(0.5 * w, -150.0));
    let follower = send(&mut t, &roads, Vec2::new(-100.0, 0.5 * w), Vec2::new(150.0, 0.5 * w));
    for tick in 0..120 {
        if tick % 2 == 0 {
            send(&mut t, &roads, Vec2::new(300.0, -0.5 * w), Vec2::new(-300.0, -0.5 * w));
        }
        for id in t.step(1.0, 4) {
            if id != follower && id != turner {
                t.remove_car(id);
            }
        }
        let Some(f) = t.cars.get(follower).filter(|f| f.route[f.idx] == lane) else { break };
        assert!(!f.passing && f.lateral < 0.5, "stays in the lane: {:.1} m to the side", f.lateral);
    }
}

/// [r47-small] To a place behind it on its own lane one drives around the block, and stops at
/// the curb there. (A container truck past the gate it was sent to came back in the second lane.)
#[test]
fn a_place_behind_on_its_own_lane_is_reached_around_the_block() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let (seg, _, _) = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap();
    let lane = lane_of(&t, seg, Vec2::X, 1);
    assert!(t.net.lanes[lane as usize].right.is_none(), "the lane at the curb");
    let id = t.spawn_car(CitizenId::default(), None, vec![lane], 200.0, 300.0, 0);
    assert!(!t.redirect(id, lane, 100.0), "nobody drives backward to it");
    assert!(t.redirect_around(id, 100.0), "there is a way around");
    let c = &t.cars[id];
    assert!(c.route.len() > 3 && c.route[c.idx] == lane && c.route.last() == Some(&lane), "off the end of its lane and back onto it: {:?}", c.route);
    assert!((0..600).any(|_| t.step(1.0, 4).contains(&id)), "it gets there");
    let c = &t.cars[id];
    assert!(c.idx + 1 == c.route.len() && (c.s - 100.0).abs() < 1.5, "at {} on {} of {}", c.s, c.idx, c.route.len());
}
