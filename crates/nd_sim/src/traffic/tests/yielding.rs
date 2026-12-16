//! [r27-yield] (PT31-26) Giving way only to vehicles whose movement
//! crosses or merges into one's own. Harvey's DC2 (day 57): a car going
//! straight through the Lotus Skyway ramp terminal stood 50 s "giving way"
//! to a motorcycle queued in the junction on a turn the other way.

use super::*;

/// Harvey's junction, small: Nakamura Boulevard (two lanes each way)
/// east-west through (0,0), and a one-way off-ramp from the south ending
/// there (a T: the ramp traffic turns left or right onto the boulevard).
fn ramp_terminal() -> RoadNetwork {
    let mut net = RoadNetwork::default();
    net.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    let ramp = net.add_polyline(&[Vec2::new(0.0, -250.0), Vec2::new(0.0, 0.0)], 1, 0);
    for s in ramp {
        net.segments[s.0 as usize].ramp = true;
    }
    net
}

/// The connectors of the junction at the origin: (id, approach, turn, start, end).
fn connectors(t: &Traffic) -> Vec<(LaneId, usize, i8, Vec2, Vec2)> {
    let k = t.net.node_intersection.iter().copied().find(|&k| k != usize::MAX && t.net.intersections[k].approaches >= 3).expect("junction");
    t.net.intersections[k].connectors.iter().map(|&(l, ap)| {
        let lane = &t.net.lanes[l as usize];
        (l, ap, lane.turn, lane.start(), lane.end())
    }).collect()
}

/// Put a car on `lane` (a road lane or a connector) at `s`, speed `v`,
/// driving `route` from there (the lane first).
fn put(t: &mut Traffic, route: Vec<LaneId>, s: f32, v: f32) -> CarId {
    let end = t.net.lanes[*route.last().expect("route") as usize].length - 1.0;
    let id = t.spawn_car(CitizenId::default(), None, route.clone(), s, end, 0);
    for l in t.net.lanes.iter_mut() {
        l.cars.retain(|&c| c != id);
    }
    let (pos, dir) = t.net.lanes[route[0] as usize].point_at(s);
    let c = &mut t.cars[id];
    (c.entering, c.s, c.v, c.pos, c.heading) = (false, s, v, pos, dir.y.atan2(dir.x));
    t.insert_sorted(route[0], id);
    id
}

/// The road lane feeding connector `c`, and the lane it leads to.
fn ends(t: &Traffic, c: LaneId) -> (LaneId, LaneId) {
    let l = &t.net.lanes[c as usize];
    (l.prev[0], l.next[0])
}

/// A car 12 m before the line on the lane feeding `conn`, about to take it.
fn approaching(t: &mut Traffic, conn: LaneId) -> CarId {
    let (inc, out) = ends(t, conn);
    let s = t.net.lanes[inc as usize].length - 12.0;
    put(t, vec![inc, conn, out], s, 5.0)
}

fn waits(t: &Traffic, car: CarId) -> Wait {
    let c = &t.cars[car];
    t.lookahead(c, &t.net.lanes[c.route[c.idx] as usize]).2
}

#[test]
fn the_conflict_table_knows_crossings_merges_and_movements_that_never_meet() {
    let roads = ramp_terminal();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let cs = connectors(&t);
    let ramp: Vec<_> = cs.iter().filter(|c| c.3.y < -1.0 && c.3.x.abs() < 3.0).collect();
    assert!(ramp.len() >= 2, "the ramp turns both ways: {cs:?}");
    let straight: Vec<_> = cs.iter().filter(|c| c.2 == 0).collect();
    assert_eq!(straight.len(), 4, "two lanes straight on each way");
    let (mut cross, mut merge, mut never) = (0, 0, 0);
    for r in &ramp {
        for s in &straight {
            match t.net.meet(s.0, r.0).map(|m| m.kind) {
                Some(ConflictKind::Cross) => cross += 1,
                Some(ConflictKind::Merge) => merge += 1,
                None => never += 1,
            }
            // Symmetric: both ends know of it.
            assert_eq!(t.net.meet(s.0, r.0).is_some(), t.net.meet(r.0, s.0).is_some());
        }
    }
    assert!(cross > 0 && merge > 0 && never > 0, "crossings {cross}, merges {merge}, never meet {never}");
}

/// Harvey's case: straight on along the boulevard while a vehicle stands
/// queued in the junction on a ramp turn that never meets it: no wait.
/// (Before r27 it waited.)
#[test]
fn a_straight_car_does_not_wait_for_a_turn_that_never_meets_it() {
    let roads = ramp_terminal();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let cs = connectors(&t);
    let ramp: Vec<_> = cs.iter().filter(|c| c.3.y < -1.0 && c.3.x.abs() < 3.0).copied().collect();
    let (s, r) = cs
        .iter()
        .filter(|c| c.2 == 0)
        .flat_map(|s| ramp.iter().map(move |r| (s.0, r.0)))
        .find(|&(s, r)| t.net.meet(s, r).is_none())
        .expect("a straight movement and a ramp turn that never meet");
    // The motorcycle on the ramp turn, queued (standing a few seconds) in the box.
    let (_, rout) = ends(&t, r);
    let moto = put(&mut t, vec![r, rout], 1.0, 0.0);
    t.cars[moto].stalled = 5.0;
    t.cars[moto].hold = 60.0;
    let car = approaching(&mut t, s);
    assert_ne!(waits(&t, car), Wait::Yield, "no giving way to a vehicle whose path never meets it");
    t.yield_legacy = true;
    assert_eq!(waits(&t, car), Wait::Yield, "the old rule (anyone in the box) held it: the test shows Harvey's case");
    t.yield_legacy = false;
    // And driven: it goes through without standing.
    let mut stood = 0.0;
    for _ in 0..40 {
        t.step(0.5, 2);
        let Some(c) = t.cars.get(car) else { break };
        if c.v < 0.5 {
            stood += 0.5;
        }
        if c.idx >= 2 {
            break;
        }
    }
    assert!(t.cars.get(car).is_none_or(|c| c.idx >= 2), "it went through");
    assert!(stood < 1.0, "it never stood ({stood} s)");
}

/// A vehicle in the box whose path crosses this one, moving towards the
/// point: the car still gives way. A merge into its exit lane likewise.
#[test]
fn a_real_crossing_and_a_merge_still_give_way() {
    let roads = ramp_terminal();
    for kind in [ConflictKind::Cross, ConflictKind::Merge] {
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let cs = connectors(&t);
        let (s, r, m) = cs
            .iter()
            .filter(|c| c.2 == 0)
            .flat_map(|s| cs.iter().map(move |r| (s.0, r.0)))
            .filter(|&(s, r)| s != r)
            .find_map(|(s, r)| t.net.meet(s, r).filter(|m| m.kind == kind && m.other_at > 2.5).map(|m| (s, r, *m)))
            .unwrap_or_else(|| panic!("a {kind:?}"));
        let (_, rout) = ends(&t, r);
        let other = put(&mut t, vec![r, rout], (m.other_at - 2.5).max(0.0), 4.0);
        let car = approaching(&mut t, s);
        assert_eq!(waits(&t, car), Wait::Yield, "{kind:?}: gives way to a vehicle coming into its path");
        // Past the point: no longer in the way.
        let past = m.other_at + t.cars[other].length() + 2.0;
        if past < t.net.lanes[r as usize].length {
            t.net.lanes[r as usize].cars.retain(|&c| c != other);
            t.cars[other].s = past;
            t.insert_sorted(r, other);
            assert_ne!(waits(&t, car), Wait::Yield, "{kind:?}: not once it is past");
        }
    }
}

/// A vehicle queued and standing in the box short of the crossing point
/// (its exit full) does not hold the cross traffic; one standing in the
/// conflict area does.
#[test]
fn a_queued_vehicle_short_of_the_point_does_not_hold_cross_traffic() {
    let roads = ramp_terminal();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let cs = connectors(&t);
    let (s, r, m) = cs
        .iter()
        .filter(|c| c.2 == 0)
        .flat_map(|s| cs.iter().map(move |r| (s.0, r.0)))
        .find_map(|(s, r)| t.net.meet(s, r).filter(|m| m.kind == ConflictKind::Cross && m.other_at > 6.0).map(|m| (s, r, *m)))
        .expect("a crossing with room before its point");
    let (_, rout) = ends(&t, r);
    let queued = put(&mut t, vec![r, rout], m.other_at - 4.0, 0.0);
    t.cars[queued].stalled = 10.0;
    let car = approaching(&mut t, s);
    assert_ne!(waits(&t, car), Wait::Yield, "a standing vehicle short of the point is not in the way");
    // Standing on the point: there is no way through.
    t.net.lanes[r as usize].cars.retain(|&c| c != queued);
    t.cars[queued].s = m.other_at + 1.0;
    t.insert_sorted(r, queued);
    assert_eq!(waits(&t, car), Wait::Yield, "a vehicle standing in the conflict area is");
}

/// A side road onto a main road lets by only main-road traffic whose
/// movement meets its own: turning right into the near carriageway it
/// does not wait for a car going straight along the far one.
#[test]
fn a_side_road_waits_only_for_main_road_traffic_it_meets() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    t.set_junction_rule(&roads, crate::junctions::JunctionSettings { signal: crate::junctions::SignalMode::Unsignalised, ..crate::junctions::JunctionSettings::new(Vec2::ZERO) });
    let cs = connectors(&t);
    // The side street's approaches give way; find a side turn and a main
    // straight movement that do not meet, and one that does.
    let side: Vec<_> = cs.iter().filter(|c| t.net.control_of(&t.net.lanes[ends(&t, c.0).0 as usize]) == Control::GiveWay).copied().collect();
    let main: Vec<_> = cs.iter().filter(|c| c.2 == 0 && t.net.control_of(&t.net.lanes[ends(&t, c.0).0 as usize]) == Control::Major).copied().collect();
    assert!(!side.is_empty() && !main.is_empty());
    let pair = |meets: bool| side.iter().flat_map(|a| main.iter().map(move |b| (a.0, b.0))).find(|&(a, b)| t.net.meet(a, b).is_some() == meets);
    let (free_side, far_main) = pair(false).expect("a side movement the main road never meets");
    let (held_side, near_main) = pair(true).expect("a side movement the main road meets");
    for (side_conn, main_conn, should) in [(free_side, far_main, false), (held_side, near_main, true)] {
        let mut t = t.clone();
        let (minc, mout) = ends(&t, main_conn);
        let s = t.net.lanes[minc as usize].length - 20.0;
        put(&mut t, vec![minc, main_conn, mout], s, ROAD_SPEED * 0.9);
        let car = approaching(&mut t, side_conn);
        assert_eq!(waits(&t, car) == Wait::Yield, should, "side {side_conn} / main {main_conn}");
    }
}
