//! [r42-transit] Bus lanes: who drives them, what they cost, and that they
//! outlast an edit and a save.

use super::*;
use crate::roads::LANE_WIDTH as W;
use crate::traffic::{Bus, CarId, LaneId, Traffic};

/// Two 2+2 avenues crossing at the middle.
fn cross() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-600.0, 0.0), Vec2::new(600.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 2, 2);
    w.economy.treasury = 1_000_000.0;
    w
}

fn way_at(w: &World, p: Vec2) -> (SegmentId, u64) {
    let sid = w.roads.nearest_street(p).unwrap().0;
    (sid, w.roads.segment(sid).way.unwrap())
}

/// The lanes at `x` on the west arm, eastbound: inner, curb.
fn eastbound(w: &World, x: f32) -> (LaneId, LaneId) {
    let (sid, _) = way_at(w, Vec2::new(x, 0.0));
    let at = |y: f32| w.traffic.net.nearest_lane_on(sid, Vec2::new(x, y)).unwrap().0;
    (at(0.5 * W), at(1.5 * W))
}

/// Drive `car`: the lanes it used, with where on each it got to.
fn drive(t: &mut Traffic, car: CarId, secs: usize) -> (Vec<(LaneId, f32)>, bool) {
    let mut used: Vec<(LaneId, f32)> = Vec::new();
    for _ in 0..secs {
        let done = t.step(1.0, 4).contains(&car);
        let c = &t.cars[car];
        let (l, s) = (c.route[c.idx], c.s);
        match used.last_mut() {
            Some(u) if u.0 == l => u.1 = s,
            _ => used.push((l, s)),
        }
        if done {
            return (used, true);
        }
    }
    (used, false)
}

#[test]
fn cars_keep_out_of_a_bus_lane_but_to_turn_right() {
    let mut w = cross();
    let (_, way) = way_at(&w, Vec2::new(-300.0, 0.0));
    let (inner, curb) = eastbound(&w, -300.0);
    let route = |w: &World, from: Vec2, to: Vec2| {
        let (a, b) = (w.roads.nearest_street(from).unwrap().0, w.roads.nearest_street(to).unwrap().0);
        w.traffic.net.find_route(a, from, b, to).expect("a way")
    };
    let start = Vec2::new(-560.0, 1.5 * W);
    let ahead = Vec2::new(500.0, 1.5 * W);
    w.set_bus_lane(way, true).expect("a bus lane");
    assert!(w.traffic.net.lanes[curb as usize].bus && !w.traffic.net.lanes[inner as usize].bus);
    // Straight on, from the curb: over into the lane beside, and straight
    // on from there (its arrows let it, a two-lane approach).
    let (r, s0, s1) = route(&w, start, ahead);
    let on_bus_lane: Vec<LaneId> = r.iter().copied().filter(|&l| w.traffic.net.lanes[l as usize].bus).collect();
    assert!(r.contains(&inner), "in the lane beside: {r:?}");
    assert!(on_bus_lane.iter().all(|l| *l == r[0] || Some(l) == r.last()), "the bus lane only where it starts and stops: {on_bus_lane:?} of {r:?}");
    let car = w.traffic.spawn_car(CitizenId::default(), None, r, s0, s1, 0);
    let (used, arrived) = drive(&mut w.traffic, car, 400);
    assert!(arrived && used.iter().any(|u| u.0 == inner), "{used:?}");
    w.traffic.remove_car(car);
    // Not even past a jam in the lane beside it.
    let mut jam = Vec::new();
    for k in 0..38 {
        jam.push(w.traffic.spawn_car(CitizenId::default(), None, vec![inner], 560.0 - k as f32 * 14.0, 565.0, 0));
    }
    let (r, ..) = route(&w, Vec2::new(-560.0, 0.5 * W), Vec2::new(500.0, 0.5 * W));
    assert!(!r.contains(&curb), "it queues with the others: {r:?}");
    for c in jam {
        w.traffic.remove_car(c);
    }
    // Turning right at the crossing: it stays beside the bus lane until the
    // last stretch, then turns from it.
    let right = Vec2::new(-0.5 * W, 300.0);
    let right = if route(&w, start, right).0.iter().any(|&l| w.traffic.net.lanes[l as usize].turn > 0) { right } else { Vec2::new(1.5 * W, -300.0) };
    let from = Vec2::new(-560.0, 0.5 * W);
    let (r, s0, s1) = route(&w, from, right);
    assert!(r.contains(&curb), "right turns are made from the curb lane: {r:?}");
    let car = w.traffic.spawn_car(CitizenId::default(), None, r, s0, s1, 0);
    let mut joined = None;
    for _ in 0..400 {
        w.traffic.step(1.0, 4);
        let c = &w.traffic.cars[car];
        if c.route[c.idx] == curb {
            joined = Some(w.traffic.net.lanes[curb as usize].length - c.s);
            break;
        }
    }
    let left = joined.expect("it turned from the bus lane");
    assert!(left < 90.0, "and moved over only for the turn: {left:.0} m before the end");
}

#[test]
fn a_bus_in_its_lane_passes_the_queue() {
    // The same avenue with a queue standing in the lane beside the curb and,
    // without a bus lane, in both; a bus from the west end to the crossing.
    let minutes = |bus_lane: bool| {
        let mut w = cross();
        let (_, way) = way_at(&w, Vec2::new(-300.0, 0.0));
        if bus_lane {
            w.set_bus_lane(way, true).unwrap();
        }
        let (inner, curb) = eastbound(&w, -300.0);
        let len = w.traffic.net.lanes[inner as usize].length;
        // Traffic going straight on, planned as drivers plan: it fills
        // whatever lanes it may use.
        let (a, b) = (way_at(&w, Vec2::new(-300.0, 0.0)).0, way_at(&w, Vec2::new(500.0, 0.0)).0);
        for k in 0..36 {
            let x = -40.0 - k as f32 * 14.0;
            let (r, s0, s1) = w.traffic.net.find_route(a, Vec2::new(x, 0.5 * W), b, Vec2::new(560.0, 0.5 * W)).unwrap();
            w.traffic.spawn_car(CitizenId::default(), None, r, s0, s1, 0);
        }
        let s_end = len - 45.0;
        let bus = w.traffic.spawn_car(CitizenId::default(), None, vec![curb], 12.0, s_end, 0);
        w.traffic.cars[bus].bus = Some(Bus { route: Default::default(), next_stop: 0, passengers: Vec::new(), to_depot: false, retiring: false, depot: Default::default() });
        let (_, arrived) = drive(&mut w.traffic, bus, 900);
        assert!(arrived, "the bus got to its stop (bus lane {bus_lane})");
        w.traffic.cars[bus].age
    };
    let (with, without) = (minutes(true), minutes(false));
    assert!(with < without * 0.8, "with a bus lane {with:.0} s, without {without:.0} s");
}

#[test]
fn a_bus_lane_is_paid_for_and_outlasts_an_edit_and_a_save() {
    let mut w = cross();
    w.add_road(&[Vec2::new(300.0, 0.0), Vec2::new(300.0, 300.0)], 1, 1);
    let (sid, way) = way_at(&w, Vec2::new(-300.0, 0.0));
    let (_, narrow) = way_at(&w, Vec2::new(300.0, 200.0));
    assert!(w.set_bus_lane(narrow, true).unwrap_err().contains("two lanes"), "no room on a two-lane street");
    let info = w.bus_lane_info(sid).expect("an avenue can have one");
    assert!(!info.on && (info.metres - 2400.0).abs() < 5.0, "both curbs of 1,200 m: {info:?}");
    let before = w.economy.treasury;
    w.set_bus_lane(way, true).unwrap();
    assert!((before - w.economy.treasury - info.cost).abs() < 1.0);
    assert!(w.set_bus_lane(way, true).is_err(), "it has one already");
    let marked = |w: &World| w.traffic.net.lanes.iter().filter(|l| l.bus).map(|l| l.length).sum::<f32>();
    let m = marked(&w);
    assert!(m > 2000.0, "{m}");
    // A side street added: the pieces it cuts keep the bus lane.
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(-300.0, -300.0)], 1, 1);
    assert!(marked(&w) > m - 60.0 && w.traffic.net.has_bus_lanes, "after an edit: {} of {m}", marked(&w));
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert!((marked(&back) - marked(&w)).abs() < 0.1, "after a save");
    w.set_bus_lane(way, false).unwrap();
    assert!(marked(&w) == 0.0 && !w.traffic.net.has_bus_lanes);
}

/// (R3) A stop clicked on the wrong side of an avenue goes on the side the
/// line drives, and so does the line's first stop.
#[test]
fn a_new_stop_goes_on_the_side_the_line_drives() {
    let mut w = cross();
    let r = w.add_bus_route();
    // Both clicked on the north curb (-y), which buses drive west; the line
    // is drawn eastward: its first stop crosses the street with the second.
    w.add_bus_stop(r, Vec2::new(-500.0, -1.5 * W)).unwrap();
    w.add_bus_stop(r, Vec2::new(-200.0, -1.5 * W)).unwrap();
    w.add_bus_stop(r, Vec2::new(300.0, -1.5 * W)).unwrap();
    let stops: Vec<Vec2> = w.transit.routes[r].stops.iter().map(|s| s.pos).collect();
    assert!(stops.iter().all(|p| p.y > 0.0), "all on the eastbound curb: {stops:?}");
    let leg = |w: &World, i: usize| w.transit.routes[r].leg_length(i);
    assert!(leg(&w, 0) < 320.0 && leg(&w, 1) < 520.0, "straight along the street: {} and {} m", leg(&w, 0), leg(&w, 1));
    // The player's own choice stands: dragged across, it stays across.
    assert!(w.move_bus_stop(r, 1, Vec2::new(-200.0, -1.5 * W)));
    assert!(w.transit.routes[r].stops[1].pos.y < 0.0);
}

/// (R3) A two-way line that ends past the last side street, on a street
/// that runs on for kilometers: the bus turns at the lights it passed
/// rather than drive to the far end and back.
#[test]
fn a_line_turns_near_its_end_not_at_the_edge_of_the_map() {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, ..WorldConfig::test_town() });
    // An avenue with one signaled crossing at x = 0, on east to a block far off.
    w.add_road(&[Vec2::new(-900.0, 0.0), Vec2::new(1300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 2, 2);
    w.add_road(&[Vec2::new(1000.0, 0.0), Vec2::new(1000.0, 300.0), Vec2::new(1250.0, 300.0), Vec2::new(1250.0, 0.0)], 1, 1);
    let leg = |w: &World| {
        let (a, b) = (Vec2::new(-150.0, 1.5 * W), Vec2::new(-300.0, -1.5 * W));
        let sid = w.roads.nearest_street(a).unwrap().0;
        let ((lanes, s0, s1), back) = w.traffic.net.find_end_leg(sid, a, w.roads.nearest_street(b).unwrap().0, b).expect("a leg");
        (w.traffic.net.route_metres(&lanes, s0, s1, 0.0), back)
    };
    let (metres, back) = leg(&w);
    assert!(back && metres < 700.0, "it turns at the lights: {metres:.0} m, turning back {back}");
    // Along the line a bus never turns back where there is a way around.
    let (a, b) = (Vec2::new(-150.0, 1.5 * W), Vec2::new(-300.0, -1.5 * W));
    let (sa, sb) = (w.roads.nearest_street(a).unwrap().0, w.roads.nearest_street(b).unwrap().0);
    let ((lanes, s0, s1), back) = w.traffic.net.find_bus_leg(sa, a, sb, b).expect("a leg");
    assert!(!back && w.traffic.net.route_metres(&lanes, s0, s1, 0.0) > 2000.0, "around the far block");
}
