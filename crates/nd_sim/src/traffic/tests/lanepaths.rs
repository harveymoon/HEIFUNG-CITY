//! [r26-lanepaths] Lane paths and highway diverges.

use super::*;

/// A three-lane highway heading east (one way) with a one-lane off-ramp
/// to the right (+y) at x = 0, and the highway going on.
fn diverge_roads() -> RoadNetwork {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-900.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(900.0, 0.0)], 3, 0);
    roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(150.0, 30.0), Vec2::new(400.0, 200.0)], 1, 0);
    roads
}

/// The highway lanes arriving at the diverge (leftmost first) and the
/// streets they reach there.
fn reached(t: &Traffic, roads: &RoadNetwork) -> Vec<Vec<SegmentId>> {
    let node = roads.nodes.iter().position(|n| n.pos.distance(Vec2::ZERO) < 0.5).map(|i| NodeId(i as u32)).expect("the diverge");
    let inc = roads.segments.iter().enumerate().find(|(_, s)| s.alive && s.b == node && s.lanes_fwd == 3).map(|(i, _)| SegmentId(i as u32)).expect("the highway in");
    (0..3u8)
        .map(|k| {
            let l = lane_of(t, inc, Vec2::X, k);
            let mut v: Vec<SegmentId> = t.net.lanes[l as usize].next.iter().filter_map(|&c| t.net.exit_segment(c)).collect();
            v.sort();
            v.dedup();
            v
        })
        .collect()
}

#[test]
fn only_the_nearside_lane_of_a_highway_takes_the_off_ramp() {
    let roads = diverge_roads();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let ramp = roads.nearest_street(Vec2::new(150.0, 30.0)).unwrap().0;
    assert!(roads.segment(ramp).ramp || !roads.segment(ramp).is_highway(), "a slip road");
    let r = reached(&t, &roads);
    assert!(!r[0].contains(&ramp) && !r[1].contains(&ramp), "the left and middle lanes go straight on only: {r:?}");
    assert!(r[2].contains(&ramp), "the right lane may exit: {r:?}");
    assert!(r.iter().all(|x| x.iter().any(|s| *s != ramp)), "every lane may go on: {r:?}");
}

/// Traffic on all three lanes, a third of it for the ramp, starting in
/// any lane: the exit traffic moves over ahead of the gore, nobody
/// queues in the through lanes, and everyone gets where they are going.
#[test]
fn a_highway_diverge_keeps_the_through_lanes_moving() {
    let roads = diverge_roads();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let lanes = [0.5 * w, 1.5 * w, 2.5 * w].map(|d| d - 1.5 * w);
    let mut spawned = 0;
    let mut arrived = 0;
    let mut through_stall: f32 = 0.0;
    for tick in 0..900 {
        if tick < 300 && tick % 3 == 0 {
            let k = (tick / 3) % 3;
            let to = if (tick / 3) % 3 == 1 { Vec2::new(390.0, 193.0) } else { Vec2::new(850.0, lanes[(tick / 9) % 3]) };
            send(&mut t, &roads, Vec2::new(-850.0, lanes[k]), to);
            spawned += 1;
        }
        for id in t.step(1.0, 4) {
            arrived += 1;
            t.remove_car(id);
        }
        // Cars on the highway before the gore: never stood for long.
        for c in t.cars.values().filter(|c| !c.entering) {
            let l = &t.net.lanes[c.route[c.idx] as usize];
            if l.highway && c.pos.x < -40.0 {
                through_stall = through_stall.max(c.stalled);
            }
        }
        if tick > 300 && t.cars.is_empty() {
            break;
        }
    }
    assert_eq!(arrived, spawned, "everyone arrives");
    assert!(through_stall < 10.0, "no queue on the highway before the exit ({through_stall:.0}s stood)");
}

/// A three-lane highway with an on-ramp from the right: the ramp joins
/// the right lane, not across the through lanes.
#[test]
fn an_on_ramp_joins_the_nearside_lane() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-900.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(900.0, 0.0)], 3, 0);
    roads.add_polyline(&[Vec2::new(-400.0, 200.0), Vec2::new(-150.0, 30.0), Vec2::new(0.0, 0.0)], 1, 0);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let ramp = roads.nearest_street(Vec2::new(-75.0, 15.0)).unwrap().0;
    let out = roads.nearest_street(Vec2::new(300.0, 0.0)).unwrap().0;
    let l = *t.net.segment_lanes[&ramp].iter().find(|&&l| t.net.lanes[l as usize].next.iter().any(|&c| t.net.exit_segment(c) == Some(out))).expect("the ramp lane");
    let into: Vec<u8> = t.net.lanes[l as usize].next.iter().filter_map(|&c| t.net.lanes[c as usize].next.first()).filter_map(|&o| match t.net.lanes[o as usize].kind { LaneKind::Road { index, .. } => Some(index), _ => None }).collect();
    assert_eq!(into, vec![2], "into the right lane only");
}

#[test]
fn automatic_arrows_never_cross() {
    for n in 1..=5 {
        for exits in 1..8u8 {
            for share in [None, Some(0.1), Some(0.35), Some(0.6)] {
                let a = default_arrows(n, exits, share, None);
                assert_eq!(arrows_cross(&a), None, "{n} lanes, exits {exits}: {a:?}");
            }
        }
    }
    assert_eq!(arrows_cross(&[STRAIGHT, LEFT | STRAIGHT | RIGHT]), Some((0, 1)));
    assert_eq!(arrows_cross(&[LEFT | STRAIGHT, STRAIGHT | RIGHT]), None);
    assert_eq!(arrows_cross(&[LEFT | STRAIGHT | RIGHT, STRAIGHT]), Some((0, 1)));
    assert_eq!(ranks_cross(&[vec![0, 1], vec![1], vec![1, 2]]), None);
}
