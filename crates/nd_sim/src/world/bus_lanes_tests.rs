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

/// An empty bus lane is no way past a jam, and nobody goes straight on down
/// one he is in. The middle block of an avenue has the bus lane, the blocks
/// before and after it have none.
#[test]
fn a_bus_lane_is_no_way_past_a_jam_nor_straight_on() {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, ..WorldConfig::test_town() });
    for (x0, x1) in [(-1100.0, -600.0), (-600.0, 0.0), (0.0, 600.0)] {
        w.add_road(&[Vec2::new(x0, 0.0), Vec2::new(x1, 0.0)], 2, 2);
    }
    for x in [-600.0, 0.0] {
        w.add_road(&[Vec2::new(x, -300.0), Vec2::new(x, 300.0)], 1, 1);
    }
    w.economy.treasury = 1_000_000.0;
    let (_, way) = way_at(&w, Vec2::new(-300.0, 0.0));
    let ((before, _), (inner, curb), (after, after_curb)) = (eastbound(&w, -900.0), eastbound(&w, -300.0), eastbound(&w, 300.0));
    // A jam in the inner lane, seven meters a car. A driver who looks for
    // another way counts each of them for `REPLAN_QUEUE_COST` meters: more
    // than the curb lane's own meters weigh for him.
    let n = (w.traffic.net.lanes[inner as usize].length / 7.0) as usize - 2;
    for k in 0..n {
        let s = (n - k) as f32 * 7.0;
        w.traffic.spawn_car(CitizenId::default(), None, vec![inner], s, s + 5.0, 0);
    }
    let around = |w: &World| w.traffic.net.route_replan(before, 100.0, after, 400.0, &[], None).expect("a way").0;
    assert!(around(&w).contains(&curb), "without a bus lane he passes the jam: {:?}", around(&w));
    w.set_bus_lane(way, true).unwrap();
    let r = around(&w);
    assert!(!r.contains(&curb) && r.contains(&inner), "with one he queues with the others: {r:?}");
    // In the bus lane himself, no jam beside him, and straight on along a
    // curb lane without one: over into the lane beside, then straight on.
    for c in w.traffic.cars.keys().collect::<Vec<_>>() {
        w.traffic.remove_car(c);
    }
    let r = w.traffic.net.route_replan(curb, 60.0, after_curb, 400.0, &[], None).expect("a way").0;
    assert_eq!(r[..2], [curb, inner], "out of the bus lane before the crossing: {r:?}");
}

/// The lane beside a bus lane goes straight on as well as left, however many
/// turn left there: with a left-only lane everyone going straight on had to
/// go down the bus lane.
#[test]
fn the_lane_beside_a_bus_lane_goes_straight_on() {
    use crate::traffic::{LEFT, RIGHT, STRAIGHT};
    let mut w = cross();
    let (sid, way) = way_at(&w, Vec2::new(-300.0, 0.0));
    let ai = w.traffic.net.approaches.iter().position(|a| a.segment == sid && a.lanes.len() == 2 && w.roads.node(a.node).pos.length() < 1.0).expect("the west arm's lanes at the crossing");
    let arrows = |w: &World| w.traffic.net.approaches[ai].arrows.clone();
    // Nine in ten turn left, and a minute's drive for the counts to be used.
    let lefts = |w: &mut World| {
        w.traffic.net.approaches[ai].counts = [900.0, 50.0, 50.0];
        for _ in 0..1000 {
            w.traffic.step(1.0, 4);
        }
        assert!(w.traffic.net.approaches[ai].counts[0] < 900.0, "the counts were used");
    };
    lefts(&mut w);
    assert_eq!(arrows(&w), vec![LEFT, STRAIGHT | RIGHT], "without a bus lane, a lane for the left turns");
    w.set_bus_lane(way, true).unwrap();
    assert_eq!(arrows(&w), vec![LEFT | STRAIGHT, STRAIGHT | RIGHT], "as soon as it is marked");
    lefts(&mut w);
    assert_eq!(arrows(&w), vec![LEFT | STRAIGHT, STRAIGHT | RIGHT], "and whatever turns are counted");
}

/// A block of the avenue with a car standing in the lane beside the curb (a
/// cab letting someone off), a queue behind it and more traffic coming, all
/// going straight on: where they may they pass it by the curb lane, those in
/// the queue and those still to come, and a bus is stuck among them. With a
/// bus lane none of them is ever in it, and the bus drives past.
#[test]
fn a_bus_in_its_lane_passes_the_queue() {
    let run = |bus_lane: bool| {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-1100.0, 0.0), Vec2::new(600.0, 0.0)], 2, 2);
        w.add_road(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 2, 2);
        w.add_road(&[Vec2::new(-600.0, -300.0), Vec2::new(-600.0, 300.0)], 1, 1);
        w.economy.treasury = 1_000_000.0;
        let (block, way) = way_at(&w, Vec2::new(-300.0, 0.0));
        if bus_lane {
            w.set_bus_lane(way, true).unwrap();
        }
        let (inner, curb) = eastbound(&w, -300.0);
        let len = w.traffic.net.lanes[inner as usize].length;
        let cab = w.traffic.spawn_car(CitizenId::default(), None, vec![inner], len - 150.0, len - 20.0, 0);
        w.traffic.cars[cab].hold = 2000.0;
        let far = way_at(&w, Vec2::new(500.0, 0.0)).0;
        let queue = (0..24).map(|k| (block, -170.0 - k as f32 * 10.0));
        let coming = (0..14).map(|k| (way_at(&w, Vec2::new(-900.0, 0.0)).0, -640.0 - k as f32 * 16.0));
        for (from, x) in queue.chain(coming).collect::<Vec<_>>() {
            let (r, s0, s1) = w.traffic.net.find_route(from, Vec2::new(x, 0.5 * W), far, Vec2::new(560.0, 0.5 * W)).unwrap();
            w.traffic.spawn_car(CitizenId::default(), None, r, s0, s1, 0);
        }
        let bus = w.traffic.spawn_car(CitizenId::default(), None, vec![curb], 12.0, len - 45.0, 0);
        w.traffic.cars[bus].bus = Some(Bus { route: Default::default(), next_stop: 0, passengers: Vec::new(), to_depot: false, retiring: false, depot: Default::default() });
        let mut in_its_lane = std::collections::BTreeSet::new();
        for secs in 1..=900 {
            let there = w.traffic.step(1.0, 4).contains(&bus);
            in_its_lane.extend(w.traffic.cars.iter().filter(|(_, c)| c.bus.is_none() && c.route[c.idx] == curb).map(|(id, _)| id));
            if there {
                return (secs, in_its_lane.len());
            }
        }
        panic!("the bus never got to its stop (bus lane {bus_lane})");
    };
    let ((with, beside), (without, among)) = (run(true), run(false));
    assert!(among > 12, "drivers pass by the curb lane when they may: {among} of 38");
    assert_eq!(beside, 0, "and keep out of the buses'");
    assert!(with as f32 <= without as f32 * 0.8, "with a bus lane {with} s, without {without} s");
}

#[test]
fn a_bus_lane_is_paid_for_and_outlasts_an_edit_and_a_save() {
    let mut w = cross();
    w.add_road(&[Vec2::new(300.0, 0.0), Vec2::new(300.0, 300.0)], 1, 1);
    let (sid, way) = way_at(&w, Vec2::new(-300.0, 0.0));
    let (_, narrow) = way_at(&w, Vec2::new(300.0, 200.0));
    assert!(w.set_bus_lane(narrow, true).unwrap_err().contains("two lanes"), "no room on a two-lane street");
    let info = w.bus_lane_info(sid).expect("an avenue can have one");
    assert!(!info.on && (info.meters - 2400.0).abs() < 5.0, "both curbs of 1,200 m: {info:?}");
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

/// A block bulldozed out of a street takes that block's bus lane and no more:
/// the street past the gap is a way of its own from then on, with the lane it
/// had. So it is through undo and redo, a save, and a lane marked or given
/// back while the cut is still waiting in the project.
#[test]
fn a_street_cut_in_two_keeps_its_bus_lane_on_both_parts() {
    // The avenue in three blocks: 300 m, 300 m and 600 m.
    let town = || {
        let mut w = cross();
        w.add_road(&[Vec2::new(-300.0, -300.0), Vec2::new(-300.0, 300.0)], 1, 1);
        w
    };
    let way = way_at(&town(), Vec2::new(-450.0, 0.0)).1;
    // Meters of bus lane, both curbs, of the street before and past the gap.
    let sides = |w: &World| [-450.0, 300.0].map(|x| w.bus_lane_info(way_at(w, Vec2::new(x, 0.0)).0).filter(|i| i.on).map_or(0.0, |i| i.meters));
    let near = |a: [f32; 2], b: [f32; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 5.0);
    let cut = |w: &mut World| {
        let click = Vec2::new(-150.0, 0.0);
        let (s0, s1) = w.road_piece_span(GestureId(way), w.roads.nearest_street(click).map(|n| n.0), click).expect("a block");
        assert!((s0 - 300.0).abs() < 2.0 && (s1 - 600.0).abs() < 2.0, "the inner block: {s0}..{s1}");
        assert_eq!(w.remove_road_piece(GestureId(way), s0, s1), 2);
    };
    let built = |w: &mut World| {
        w.implement();
        assert_ne!(way_at(w, Vec2::new(300.0, 0.0)).1, way, "past the gap it is a way of its own");
        assert!(w.roads.nearest_street(Vec2::new(-150.0, 0.0)).is_none_or(|n| w.roads.segment(n.0).way != Some(way) || n.2.distance(Vec2::new(-150.0, 0.0)) > 5.0), "the block is gone");
        sides(w)
    };

    let mut w = town();
    w.set_bus_lane(way, true).unwrap();
    assert!(near(sides(&w), [2400.0, 2400.0]), "one street: {:?}", sides(&w));
    let paid = w.economy.treasury;
    cut(&mut w);
    let s = built(&mut w);
    assert!(near(s, [600.0, 1200.0]), "only the block's own 600 m are gone: {s:?}");
    assert_eq!(w.economy.treasury, paid, "and nothing is paid twice");

    // Undone, the street is whole; redone, it is cut as before.
    let mut w = town();
    w.set_bus_lane(way, true).unwrap();
    cut(&mut w);
    assert!(w.undo());
    w.implement();
    assert!(near(sides(&w), [2400.0, 2400.0]), "undone: {:?}", sides(&w));
    cut(&mut w);
    assert!(w.undo() && w.redo());
    let s = built(&mut w);
    assert!(near(s, [600.0, 1200.0]), "redone: {s:?}");

    // Marked while the cut is waiting, through a save: both parts have it.
    let mut w = town();
    cut(&mut w);
    let mut w = World::from_ron(&w.to_ron().unwrap()).unwrap();
    w.set_bus_lane(way, true).unwrap();
    let s = built(&mut w);
    assert!(near(s, [600.0, 1200.0]), "marked after the cut: {s:?}");

    // Given back while the cut is undone: redone, neither part has it.
    let mut w = town();
    w.set_bus_lane(way, true).unwrap();
    cut(&mut w);
    assert!(w.undo());
    w.set_bus_lane(way, false).unwrap();
    assert!(w.redo());
    let s = built(&mut w);
    assert!(near(s, [0.0, 0.0]) && !w.traffic.net.has_bus_lanes, "given back: {s:?}");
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
    let (meters, back) = leg(&w);
    assert!(back && meters < 700.0, "it turns at the lights: {meters:.0} m, turning back {back}");
    // Along the line a bus never turns back where there is a way around.
    let (a, b) = (Vec2::new(-150.0, 1.5 * W), Vec2::new(-300.0, -1.5 * W));
    let (sa, sb) = (w.roads.nearest_street(a).unwrap().0, w.roads.nearest_street(b).unwrap().0);
    let ((lanes, s0, s1), back) = w.traffic.net.find_bus_leg(sa, a, sb, b).expect("a leg");
    assert!(!back && w.traffic.net.route_metres(&lanes, s0, s1, 0.0) > 2000.0, "around the far block");
}
