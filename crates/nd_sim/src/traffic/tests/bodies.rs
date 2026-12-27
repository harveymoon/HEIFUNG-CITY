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
    t.aim_for_curb(car);
    let c = &t.cars[car];
    assert!(clear_of_parked(&t, lane, c.s_end - c.length(), c.s_end), "a free place: {:.1}", c.s_end);
    assert!(c.s_end > 60.0 + 8.0 * 8.0 / (2.0 * IDM_BRAKE), "that it can still stop at: {:.1}", c.s_end);
    // Too late for the place before it: on to the one after.
    let late = t.spawn_car(CitizenId::default(), None, vec![lane], 85.0, 104.0, 0);
    t.cars[late].v = 9.0;
    t.aim_for_curb(late);
    assert!(t.cars[late].s_end > 112.3, "the next one along: {:.1}", t.cars[late].s_end);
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
