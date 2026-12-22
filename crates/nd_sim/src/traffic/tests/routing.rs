//! Routes, replans, gridlocks and the kerb.

use super::*;

#[test]
fn a_stalled_vehicle_is_replanned_never_removed() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_street(Vec2::new(-150.0, 0.0)).unwrap().0;
    let north = roads.nearest_street(Vec2::new(0.0, 150.0)).unwrap().0;
    let (route, s0, s1) = t.net.find_route(west, Vec2::new(-150.0, -2.0), north, Vec2::new(2.0, 150.0)).expect("route");
    let goal = *route.last().unwrap();
    let bus = t.spawn_car(CitizenId::default(), None, route.clone(), s0, s1, 0);
    t.cars[bus].bus = Some(Bus { route: crate::transit::RouteId::default(), next_stop: 1, passengers: Vec::new(), to_depot: false, retiring: false, depot: BuildingId::default() });
    let car = t.spawn_car(CitizenId::default(), None, route, s0 + 20.0, s1, 0);
    // Both have been out far too long; neither has moved.
    t.cars[bus].age = REPLAN_AFTER + 1.0;
    t.cars[car].age = REPLAN_AFTER + 1.0;
    let arrived = t.step(1.0, 1);
    assert!(!arrived.contains(&car) && t.cars.contains_key(car), "[carlife] a private car never gives up and vanishes");
    assert!(t.cars[car].age < 2.0, "it looked for another way");
    assert!(!arrived.contains(&bus), "nor does the bus");
    let b = &t.cars[bus];
    assert!(b.age < 2.0, "its clock restarted");
    assert_eq!(b.idx, 0);
    assert_eq!(*b.route.last().unwrap(), goal, "still bound for the same stop");
    assert!((b.s_end - s1).abs() < 1e-4);
    assert!(t.net.lanes[b.route[0] as usize].cars.contains(&bus), "and still on its lane");
    // A bus whose stop is behind it on its own lane cannot be replanned
    // (lanes are one way): it is already past it, nothing more.
    let east = roads.nearest_street(Vec2::new(150.0, 0.0)).unwrap().0;
    let (lane, s, _) = t.net.nearest_lane_on(east, Vec2::new(150.0, 2.0)).unwrap();
    let stuck = t.spawn_car(CitizenId::default(), None, vec![lane], s, s - 20.0, 0);
    t.cars[stuck].bus = Some(Bus { route: crate::transit::RouteId::default(), next_stop: 1, passengers: Vec::new(), to_depot: false, retiring: false, depot: BuildingId::default() });
    t.cars[stuck].age = REPLAN_AFTER + 1.0;
    t.step(1.0, 1);
    assert!(t.cars.contains_key(stuck), "past its stop it arrives where it stands; nothing is deleted");
}

#[test]
fn a_gridlock_ring_is_found_and_broken() {
    // A two-by-two grid of blocks; fill the four lanes round the
    // north-east block with cars that each want the next lane round.
    let mut roads = RoadNetwork::default();
    for c in [-100.0, 0.0, 100.0] {
        roads.add_polyline(&[Vec2::new(-100.0, c), Vec2::new(100.0, c)], 1, 1);
        roads.add_polyline(&[Vec2::new(c, -100.0), Vec2::new(c, 100.0)], 1, 1);
    }
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let corners = [Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0), Vec2::new(100.0, 100.0), Vec2::new(0.0, 100.0)];
    let ring: Vec<LaneId> = (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let seg = roads.nearest_street((a + b) * 0.5).unwrap().0;
            lane_of(&t, seg, (b - a).normalize(), 0)
        })
        .collect();
    let conn = |a: LaneId, b: LaneId| *t.net.lanes[a as usize].next.iter().find(|&&c| t.net.lanes[c as usize].next[0] == b).expect("connector");
    let mut placed: Vec<(Vec<LaneId>, f32, f32)> = Vec::new();
    for i in 0..4 {
        let (l0, l1, l2) = (ring[i], ring[(i + 1) % 4], ring[(i + 2) % 4]);
        let route = vec![l0, conn(l0, l1), l1, conn(l1, l2), l2];
        let len = t.net.lanes[l0 as usize].length;
        let n = ((len - 6.5) / 6.5).floor() as usize + 1;
        let step = (len - 6.5) / (n - 1) as f32;
        for k in 0..n {
            placed.push((route.clone(), 5.0 + k as f32 * step, t.net.lanes[l2 as usize].length * 0.5));
        }
    }
    let cars: Vec<CarId> = placed.into_iter().map(|(route, s, s_end)| t.spawn_car(CitizenId::default(), None, route, s, s_end, 0)).collect();
    assert!(cars.iter().all(|&c| !t.cars[c].entering), "all placed on the road");
    let locks = t.gridlocks();
    assert_eq!(locks.len(), 1, "one ring");
    assert_eq!(locks[0].junctions.len(), 4);
    assert_eq!(locks[0].vehicles, cars.len());
    let mut on_time = 0;
    for _ in 0..1200 {
        for id in t.step(2.0, 4) {
            on_time += (t.cars[id].age < REPLAN_AFTER) as usize;
            t.remove_car(id);
        }
        if t.cars.is_empty() {
            break;
        }
    }
    assert_eq!(on_time, cars.len(), "the ring was broken by drivers taking another way, nobody timed out");
}

/// [r42-hkbugs] (B16) A ring around one block, packed solid, where every
/// driver's destination is on the full road ahead of them (the block by the
/// harbor tunnel in the Hong Kong run stood for five hours): to go around
/// that road was no way to a place on it, so nobody ever moved. They go
/// around the block instead, and everyone gets there.
#[test]
fn a_ring_of_drivers_bound_for_the_full_roads_themselves_is_broken() {
    // A block whose lanes hold a whole number of cars: with a car's length
    // to spare the queues close up, the heads slip in and it is no ring.
    let (first, gap) = (5.5, CAR_LENGTH + IDM_MIN_GAP);
    let grid = |g: f32| {
        let mut roads = RoadNetwork::default();
        for c in [-g, 0.0, g, 2.0 * g] {
            roads.add_polyline(&[Vec2::new(-g, c), Vec2::new(2.0 * g, c)], 1, 1);
            roads.add_polyline(&[Vec2::new(c, -g), Vec2::new(c, 2.0 * g)], 1, 1);
        }
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let corners = [Vec2::new(0.0, 0.0), Vec2::new(g, 0.0), Vec2::new(g, g), Vec2::new(0.0, g)];
        let ring: Vec<LaneId> = (0..4)
            .map(|i| {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                lane_of(&t, roads.nearest_street((a + b) * 0.5).unwrap().0, (b - a).normalize(), 0)
            })
            .collect();
        (t, ring)
    };
    let spare = |t: &Traffic, l: LaneId| (t.net.lanes[l as usize].length - 1.0 - first).rem_euclid(gap);
    let (mut t, ring) = (0..60).map(|k| grid(100.0 + k as f32 * 0.25)).find(|(t, ring)| ring.iter().all(|&l| spare(t, l) < 1.0)).expect("a block that fits");
    let conn = |t: &Traffic, a: LaneId, b: LaneId| *t.net.lanes[a as usize].next.iter().find(|&&c| t.net.lanes[c as usize].next[0] == b).expect("connector");
    let mut cars: Vec<CarId> = Vec::new();
    for i in 0..4 {
        let (l0, l1) = (ring[i], ring[(i + 1) % 4]);
        let n = ((t.net.lanes[l0 as usize].length - 1.0 - first) / gap) as usize + 1;
        let route = vec![l0, conn(&t, l0, l1), l1];
        let s_end = t.net.lanes[l1 as usize].length - 3.0;
        for k in 0..n {
            cars.push(t.spawn_car(CitizenId::default(), None, route.clone(), first + k as f32 * gap, s_end, 0));
        }
    }
    assert!(cars.iter().all(|&c| !t.cars[c].entering), "all placed on the road");
    let mut on_time = 0;
    for k in 0..900 {
        // (Half a minute: before anyone looks for another way.)
        if k == 15 {
            assert_eq!(t.gridlocks().len(), 1, "one ring");
            assert!(ring.iter().all(|&l| t.in_lane_ring(l)));
        }
        for id in t.step(2.0, 4) {
            on_time += (t.cars[id].age < REPLAN_AFTER) as usize;
            t.remove_car(id);
        }
    }
    assert_eq!(on_time, cars.len(), "everyone found a way within half an hour of traffic: {:?}", t.gridlocks());
}

/// A bus leaves a depot onto a lane saturated by a stream queuing at a
/// signal: the next driver lets it out with room for all 12 m of it,
/// it commits, and nothing ever waits on anything in a cycle. (The
/// courtesy gap used to be a car's length: the follower stopped 7.5 m
/// short of what the bus needed and both waited for ever.)
#[test]
fn a_bus_pulls_out_of_a_depot_beside_a_saturated_lane() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let mut bus = None;
    let mut out_at = None;
    for tick in 0..900 {
        send(&mut t, &roads, Vec2::new(-380.0, 0.5 * w), Vec2::new(380.0, 0.5 * w));
        if tick == 120 {
            let id = send(&mut t, &roads, Vec2::new(-100.0, 0.5 * w), Vec2::new(300.0, 0.5 * w));
            t.cars[id].bus = Some(Bus { route: crate::transit::RouteId::default(), next_stop: 0, passengers: Vec::new(), to_depot: false, retiring: false, depot: BuildingId::default() });
            if !t.cars[id].entering {
                // Out of the depot gate, not yet on the road.
                let lane = t.cars[id].route[0];
                t.net.lanes[lane as usize].cars.retain(|&c| c != id);
                t.cars[id].entering = true;
            }
            bus = Some(id);
        }
        for id in t.step(2.0, 4) {
            t.remove_car(id);
        }
        if let Some(b) = bus {
            if out_at.is_none() && t.cars.get(b).is_none_or(|c| !c.entering) {
                out_at = Some(tick);
            }
        }
        let cycles = t.wait_cycles();
        assert!(cycles.is_empty(), "vehicles waiting on each other at {}s: {:?}", tick * 2, cycles.iter().map(|g| &g.points).collect::<Vec<_>>());
    }
    let west = roads.nearest_street(Vec2::new(-100.0, 0.0)).unwrap().0;
    let queued = t.net.lanes[lane_of(&t, west, Vec2::X, 0) as usize].cars.len();
    assert!(queued > 20, "the lane was saturated ({queued} vehicles)");
    let out = out_at.expect("the bus got out of the depot");
    assert!(out - 120 < 150, "within five minutes, took {}s", (out - 120) * 2);
    let worst = t.cars.values().filter(|c| !c.entering).map(|c| c.stalled).fold(0.0, f32::max);
    assert!(worst < 600.0, "the queue keeps moving (longest stand {worst:.0}s)");
}

#[test]
fn vehicles_waiting_on_each_other_are_a_gridlock() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let a = send(&mut t, &roads, Vec2::new(-200.0, 0.5 * w), Vec2::new(300.0, 0.5 * w));
    let b = send(&mut t, &roads, Vec2::new(-150.0, 0.5 * w), Vec2::new(300.0, 0.5 * w));
    for (x, y) in [(a, b), (b, a)] {
        let c = &mut t.cars[x];
        c.blocked_by = Some(y);
        c.stalled = stuck::rung_after(stuck::StuckRole::Vehicle, Rung::Standing).0 + 1.0;
    }
    let locks = t.gridlocks();
    assert_eq!(locks.len(), 1);
    assert_eq!(locks[0].cycle.len(), 2);
    t.cars[b].stalled = 0.0;
    assert!(t.gridlocks().is_empty(), "a car that has just moved is not in a knot");
}

/// The 30-minute replan swaps the route and resets `idx`: the end-of-
/// route test must read the new index, not one taken before the swap.
/// A car on the connector, its old `idx` 1 on a 3-lane route, must not
/// be taken for one on the last lane of its new 2-lane route.
#[test]
fn a_replan_mid_route_does_not_arrive_the_car_early() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_on_network(Vec2::new(-150.0, 0.0)).unwrap().0;
    let north = roads.nearest_on_network(Vec2::new(0.0, 150.0)).unwrap().0;
    let (route, s0, _) = t.net.find_route(west, Vec2::new(-150.0, -2.0), north, Vec2::new(2.0, 150.0)).expect("route");
    // Mid-route at `k`, where the replanned route (the rest of this
    // one) is `k + 1` lanes long: the old index reads as its last lane.
    assert!(route.len() >= 3 && route.len() % 2 == 1, "route of {} lanes", route.len());
    let k = (route.len() - 1) / 2;
    let car = t.spawn_car(CitizenId::default(), None, route.clone(), s0, 1.0, 0);
    // Put it near the end of lane `k`, and make the trip stale.
    t.net.lanes[route[0] as usize].cars.retain(|&c| c != car);
    let len = t.net.lanes[route[k] as usize].length;
    {
        let c = &mut t.cars[car];
        c.idx = k;
        c.s = len - 0.2;
        c.age = REPLAN_AFTER + 1.0;
    }
    t.insert_sorted(route[k], car);
    let arrived = t.step(0.05, 1);
    assert!(!arrived.contains(&car), "arrived on lane {k} of {}, short of its goal", route.len());
    let c = &t.cars[car];
    assert_eq!(c.route.len(), route.len() - k, "replanned from lane {k}");
    assert!(c.idx + 1 < c.route.len(), "not on its last lane yet");
}

/// A car waiting at the kerb is in no lane list; a reroute must not
/// put it in one, or `pull_out` lists it twice.
#[test]
fn rerouting_a_car_at_the_kerb_lists_it_once() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_on_network(Vec2::new(-150.0, 0.0)).unwrap().0;
    let north = roads.nearest_on_network(Vec2::new(0.0, 150.0)).unwrap().0;
    let (route, s0, s1) = t.net.find_route(west, Vec2::new(-150.0, -2.0), north, Vec2::new(2.0, 150.0)).expect("route");
    let car = t.spawn_car(CitizenId::default(), None, route.clone(), s0, s1, 0);
    t.pull_in(car, 0.0);
    assert!(t.cars[car].entering);
    // A new route from another lane (from the south arm).
    let south = roads.nearest_on_network(Vec2::new(0.0, -150.0)).unwrap().0;
    let (other, o0, o1) = t.net.find_route(south, Vec2::new(-2.0, -150.0), north, Vec2::new(-2.0, 150.0)).expect("route");
    assert_ne!(other[0], route[0]);
    t.reroute(car, other, o0, o1);
    let listed = |t: &Traffic| t.net.lanes.iter().map(|l| l.cars.iter().filter(|&&c| c == car).count()).sum::<usize>();
    assert_eq!(listed(&t), 0, "still at the kerb");
    for _ in 0..20 {
        t.step(0.5, 1);
        assert!(listed(&t) <= 1, "listed {} times", listed(&t));
    }
    assert_eq!(listed(&t), 1, "pulled out");
}

#[test]
fn a_car_waits_at_a_full_exit_rather_than_take_a_huge_detour() {
    // [rage] F18: rerouted round every full exit it came to, a driver went
    // in loops for a day on an hour's drive. The only other way here is a
    // loop kilometres long: it waits for the exit to clear.
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(0.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(600.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(600.0, 0.0), Vec2::new(900.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 1000.0), Vec2::new(600.0, 1000.0), Vec2::new(600.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_street(Vec2::new(-150.0, 0.0)).unwrap().0;
    let mid = roads.nearest_street(Vec2::new(300.0, 0.0)).unwrap().0;
    let east = roads.nearest_street(Vec2::new(750.0, 0.0)).unwrap().0;
    let (w_lane, goal) = (lane_of(&t, west, Vec2::X, 0), lane_of(&t, east, Vec2::X, 0));
    let len = t.net.lanes[w_lane as usize].length;
    let s1 = t.net.lanes[goal as usize].length * 0.5;
    let (route, _, _) = t.net.route_lanes(w_lane, len - 2.0, goal, s1).expect("route");
    let exit = route[2];
    assert_eq!(exit, lane_of(&t, mid, Vec2::X, 0), "straight on along the street: {route:?}");
    // The exit is full of stopped cars from its start.
    for k in 0..6 {
        let id = t.spawn_car(CitizenId::default(), None, vec![exit], 5.0 + 7.0 * k as f32, t.net.lanes[exit as usize].length - 1.0, 0);
        if t.cars[id].entering {
            t.cars[id].entering = false;
            t.insert_sorted(exit, id);
        }
    }
    let car = t.spawn_car(CitizenId::default(), None, route.clone(), len - 2.0, s1, 0);
    if t.cars[car].entering {
        t.cars[car].entering = false;
        t.insert_sorted(w_lane, car);
    }
    t.cars[car].stalled = stuck::rung_after(stuck::StuckRole::Vehicle, Rung::GoRound).0 + 5.0;
    assert!(t.exit_blocked(&t.net.lanes[route[1] as usize], exit, true, &t.cars[car]), "the exit is full");
    let other = t.net.route_avoiding(w_lane, len - 2.0, *route.last().unwrap(), s1, Some(exit), None);
    assert!(other.is_some(), "the long way round exists");
    t.reroute_stalled(1.0);
    assert_eq!(t.cars[car].route, route, "it waits its turn instead of a loop of kilometres");
}

/// [r4-flags-look] (flag day 13 at (-589,89), "stacked trucks") Vehicles
/// pulling in at one kerb spot line up along it instead of standing on top
/// of each other.
#[test]
fn vehicles_pulling_in_at_one_spot_line_up_along_the_kerb() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_on_network(Vec2::new(-150.0, 0.0)).unwrap().0;
    let north = roads.nearest_on_network(Vec2::new(0.0, 150.0)).unwrap().0;
    let (route, s0, s1) = t.net.find_route(west, Vec2::new(-120.0, -2.0), north, Vec2::new(2.0, 150.0)).expect("route");
    let mut cars = Vec::new();
    for _ in 0..3 {
        let car = t.spawn_car(CitizenId::default(), None, route.clone(), s0, s1, 0);
        assert!(!t.cars[car].entering, "set off into the lane");
        t.pull_in_queued(car, 60.0);
        cars.push(car);
    }
    for _ in 0..4 {
        t.step(0.5, 1);
    }
    for (i, &a) in cars.iter().enumerate() {
        for &b in &cars[i + 1..] {
            let (ca, cb) = (&t.cars[a], &t.cars[b]);
            let apart = ca.pos.distance(cb.pos);
            assert!(apart >= ca.length().min(cb.length()), "two vehicles at the kerb {apart:.2} m apart");
        }
    }
}

/// [r24-routing] A square grid of streets `blocks` blocks of `block`
/// metres a side, centred on the origin: every fourth line an avenue (two
/// lanes each way), a few one-way streets.
pub(super) fn street_grid(blocks: usize, block: f32) -> RoadNetwork {
    let mut roads = RoadNetwork::default();
    let half = blocks as f32 * block * 0.5;
    for i in 0..=blocks {
        let c = -half + i as f32 * block;
        let (f, b) = match i % 8 {
            0 | 4 => (2, 2),
            2 => (1, 0),
            6 => (0, 1),
            _ => (1, 1),
        };
        roads.add_polyline(&[Vec2::new(-half, c), Vec2::new(half, c)], f, b);
        roads.add_polyline(&[Vec2::new(c, -half), Vec2::new(c, half)], b.max(1), f.max(1));
    }
    roads
}

/// [r24-routing] Road lanes of the network picked by a fixed sequence.
fn sample_lanes(t: &Traffic, n: usize, seed: u64) -> Vec<LaneId> {
    let road: Vec<LaneId> = (0..t.net.lanes.len() as LaneId).filter(|&l| !t.net.lanes[l as usize].is_connector()).collect();
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            road[(x >> 33) as usize % road.len()]
        })
        .collect()
}

/// [r24-routing] Lanes expanded by the last search on this thread.
fn last_expanded() -> u32 {
    crate::traffic::routing::LAST_EXPANDED.with(|c| c.get())
}

/// [r24-routing] The landmark search (ALT) finds routes that cost what the
/// plain search finds, on a few hundred trips across a 3 km grid with
/// queues on its lanes, and expands far fewer lanes doing it.
#[test]
fn landmark_routes_cost_the_same_as_the_plain_search() {
    let roads = street_grid(20, 150.0);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    // Some queues for the search to weigh.
    for (k, l) in sample_lanes(&t, 300, 9).into_iter().enumerate() {
        t.net.lanes[l as usize].cars.extend((0..k % 5).map(|_| CarId::default()));
    }
    let (lms, bytes, _) = t.net.landmark_summary().expect("landmarks on a grid this size");
    assert!(lms.len() >= 4, "landmarks round the edge: {lms:?}");
    assert!(bytes > 0);
    let from = sample_lanes(&t, 250, 1);
    let to = sample_lanes(&t, 250, 2);
    let (mut plain_exp, mut alt_exp, mut found, mut same_route) = (0u64, 0u64, 0, 0);
    for (&a, &b) in from.iter().zip(&to) {
        for d in [Detour::PLAIN, Detour { queue_cost: REPLAN_QUEUE_COST, turnback_cost: TURNBACK_COST, ..Detour::PLAIN }] {
            let (sa, sb) = (t.net.lanes[a as usize].length * 0.5, t.net.lanes[b as usize].length * 0.5);
            let (p, p_cap) = t.net.route_search_by(a, sa, b, sb, &d, false);
            plain_exp += last_expanded() as u64;
            let (q, q_cap) = t.net.route_search_by(a, sa, b, sb, &d, true);
            alt_exp += last_expanded() as u64;
            assert!(!p_cap && !q_cap);
            match (&p, &q) {
                (Some((pr, pc)), Some((qr, qc))) => {
                    assert!((pc - qc).abs() <= 1e-4 * pc.max(1.0), "{a} -> {b}: landmarks cost {qc}, plain {pc}");
                    found += 1;
                    same_route += (pr == qr) as usize;
                }
                (None, None) => {}
                _ => panic!("{a} -> {b}: plain {:?} landmarks {:?}", p.as_ref().map(|r| r.1), q.as_ref().map(|r| r.1)),
            }
        }
    }
    assert!(found > 400, "most trips have a route ({found})");
    assert!(same_route * 10 >= found * 8, "mostly the very same route ({same_route} of {found})");
    assert!(alt_exp * 3 < plain_exp, "landmarks expand {alt_exp} lanes against {plain_exp} for the plain search");
}

/// [r24-routing] On a road grid 10.8 km across (the planned map size),
/// corner to corner: the plain search gives up at the expansion cap; the
/// landmark search finds the route well under it.
#[test]
fn a_long_trip_across_a_big_map_stays_under_the_cap() {
    let roads = street_grid(54, 200.0);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let near = |p: Vec2| {
        let seg = roads.nearest_street(p).unwrap().0;
        t.net.nearest_lane_on(seg, p).unwrap()
    };
    let (a, sa, _) = near(Vec2::new(-5350.0, -5390.0));
    let (b, sb, _) = near(Vec2::new(5350.0, 5390.0));
    let (q, q_cap) = t.net.route_search_by(a, sa, b, sb, &Detour::PLAIN, true);
    let alt = last_expanded();
    assert!(!q_cap, "the landmark search does not give up");
    let (route, cost) = q.expect("a route across the map");
    assert!(route.len() > 200, "a long route ({} lanes)", route.len());
    eprintln!("corner to corner on 10.8 km: {} lanes, landmarks expanded {alt}", route.len());
    assert!((alt as usize) < ROUTE_EXPANSION_CAP / 2, "expanded {alt} lanes");
    let len = t.net.route_length(&route, sa);
    assert!(len > 21_000.0 && len < 24_000.0, "about the grid distance: {len} m, cost {cost}");
    let (_, p_cap) = t.net.route_search_by(a, sa, b, sb, &Detour::PLAIN, false);
    assert!(p_cap, "the plain search hits the cap on this trip (why the landmarks)");
}

/// [r24-routing] A goal no road leads to: the landmark search knows at
/// once (no lane expanded); the plain search combs every lane it reaches.
/// A goal behind the start on its own lane likewise.
#[test]
fn an_unreachable_goal_is_known_without_a_search() {
    let mut roads = street_grid(8, 150.0);
    // A separate street far away.
    roads.add_polyline(&[Vec2::new(3000.0, 0.0), Vec2::new(3400.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let island = roads.nearest_street(Vec2::new(3200.0, 0.0)).unwrap().0;
    let (goal, s_end, _) = t.net.nearest_lane_on(island, Vec2::new(3200.0, -2.0)).unwrap();
    let start = sample_lanes(&t, 1, 5)[0];
    let (p, _) = t.net.route_search_by(start, 1.0, goal, s_end, &Detour::PLAIN, false);
    let plain = last_expanded();
    let (q, q_cap) = t.net.route_search_by(start, 1.0, goal, s_end, &Detour::PLAIN, true);
    let alt = last_expanded();
    assert!(p.is_none() && q.is_none() && !q_cap);
    assert!(plain > 500, "the plain search expanded {plain}");
    assert_eq!(alt, 0, "the landmark search expanded none");
    // Behind the start on its own lane: never routed (lanes are one way).
    let (r, _) = t.net.route_search_by(start, 30.0, start, 10.0, &Detour::PLAIN, true);
    assert!(r.is_none());
    assert_eq!(last_expanded(), 0);
}

/// [r24-routing] The landmarks follow the roads: a new road that opens a
/// shortcut is used at once, and the routes still cost what the plain
/// search finds.
#[test]
fn landmarks_are_rebuilt_when_roads_change() {
    let mut roads = street_grid(10, 150.0);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let near = |t: &Traffic, roads: &RoadNetwork, p: Vec2| {
        let seg = roads.nearest_street(p).unwrap().0;
        t.net.nearest_lane_on(seg, p).unwrap()
    };
    let (a, sa, _) = near(&t, &roads, Vec2::new(-740.0, -751.0));
    let (b, sb, _) = near(&t, &roads, Vec2::new(740.0, 749.0));
    let (before, _) = t.net.route_search_by(a, sa, b, sb, &Detour::PLAIN, true);
    let lms_before = t.net.landmark_summary().unwrap().0;
    // A diagonal avenue from corner to corner.
    roads.add_polyline(&[Vec2::new(-750.0, -750.0), Vec2::new(750.0, 750.0)], 2, 2);
    t.rebuild(&roads);
    let (a, sa, _) = near(&t, &roads, Vec2::new(-740.0, -751.0));
    let (b, sb, _) = near(&t, &roads, Vec2::new(740.0, 749.0));
    let (after, _) = t.net.route_search_by(a, sa, b, sb, &Detour::PLAIN, true);
    let (plain, _) = t.net.route_search_by(a, sa, b, sb, &Detour::PLAIN, false);
    let lms_after = t.net.landmark_summary().unwrap().0;
    assert_ne!(lms_before, lms_after, "new lanes, new landmarks");
    let (after, plain, before) = (after.unwrap().1, plain.unwrap().1, before.unwrap().1);
    assert!((after - plain).abs() <= 1e-4 * plain, "{after} against {plain}");
    assert!(after < before * 0.9, "the diagonal is taken: {after} against {before} before");
}

/// [r24-routing] New arrows close turns: the landmarks follow (built again
/// for the new arrows), routes still cost what the plain search finds, and
/// a goal the arrows cut off is known without a search.
#[test]
fn landmarks_follow_the_arrows() {
    let roads = street_grid(12, 150.0);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let from = sample_lanes(&t, 150, 3);
    let to = sample_lanes(&t, 150, 4);
    let _ = t.net.landmark_summary();
    let built = landmark_build_stats().0;
    // Every second approach: straight on only (where it can go straight).
    for ai in (0..t.net.approaches.len()).step_by(2) {
        let ap = &t.net.approaches[ai];
        if ap.exits & STRAIGHT != 0 {
            let n = ap.lanes.len();
            t.net.set_arrows(ai, vec![STRAIGHT; n]);
        }
    }
    let _ = t.net.landmark_summary();
    assert!(landmark_build_stats().0 > built, "built again for the new arrows");
    let mut found = 0;
    for (&a, &b) in from.iter().zip(&to) {
        let (sa, sb) = (t.net.lanes[a as usize].length * 0.5, t.net.lanes[b as usize].length * 0.5);
        let (p, _) = t.net.route_search_by(a, sa, b, sb, &Detour::PLAIN, false);
        let (q, _) = t.net.route_search_by(a, sa, b, sb, &Detour::PLAIN, true);
        match (&p, &q) {
            (Some((_, pc)), Some((_, qc))) => {
                assert!((pc - qc).abs() <= 1e-4 * pc.max(1.0), "{a} -> {b}: landmarks cost {qc}, plain {pc}");
                found += 1;
            }
            (None, None) => {}
            _ => panic!("{a} -> {b}: plain {:?} landmarks {:?}", p.as_ref().map(|r| r.1), q.as_ref().map(|r| r.1)),
        }
    }
    assert!(found > 50, "{found} routes found");
}

/// [r24-routing] A re-plan round the only way into a dead end its goal is
/// down: no route, known by looking back from the goal before any search
/// (the plain search combed every lane it could reach first).
#[test]
fn a_goal_behind_an_avoided_lane_is_known_without_a_search() {
    let mut roads = street_grid(8, 150.0);
    // A dead-end street off the east edge, with a bend half way.
    roads.add_polyline(&[Vec2::new(600.0, 75.0), Vec2::new(800.0, 75.0), Vec2::new(950.0, 120.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let near = |p: Vec2| {
        let seg = roads.nearest_street(p).unwrap().0;
        (seg, t.net.nearest_lane_on(seg, p).unwrap())
    };
    // The way in (eastbound, on the first piece) and the goal on the far piece.
    let (first, _) = near(Vec2::new(700.0, 75.0));
    let way_in = lane_of(&t, first, Vec2::X, 0);
    let (_, (goal, s_end, _)) = near(Vec2::new(900.0, 102.0));
    assert_ne!(way_in, goal);
    let start = sample_lanes(&t, 1, 11)[0];
    let d = Detour { lanes: &[way_in], ..Detour::PLAIN };
    let (found, _) = t.net.route_search_by(start, 1.0, goal, s_end, &Detour::PLAIN, true);
    assert!(found.is_some(), "a way in when nothing is avoided");
    let (p, _) = t.net.route_search_by(start, 1.0, goal, s_end, &d, false);
    let plain = last_expanded();
    let (q, q_cap) = t.net.route_search_by(start, 1.0, goal, s_end, &d, true);
    assert!(p.is_none() && q.is_none() && !q_cap);
    assert!(plain > 300, "the plain search expanded {plain}");
    assert_eq!(last_expanded(), 0, "no search");
}

/// [r37-traffic] (audit #66) One measure of a drive: a lane change beside
/// counts what the caller weighs it at, never the lane's whole length, and
/// the drive runs from `s0` on the first lane to `s1` on the last.
#[test]
fn a_route_is_measured_one_way() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0;
    let a = lane_of(&t, seg, Vec2::X, 0);
    let b = lane_of(&t, seg, Vec2::X, 1);
    assert!(t.net.lanes[a as usize].is_beside(b), "two lanes side by side");
    let len = t.net.lanes[b as usize].length;
    assert!((t.net.route_metres(&[a], 10.0, 60.0, 8.0) - 50.0).abs() < 1e-3);
    // Over into the lane beside and on to 60 m along it: 50 m, plus the
    // change at what it is weighed.
    assert!((t.net.route_metres(&[a, b], 10.0, 60.0, 0.0) - (t.net.lanes[a as usize].length - 10.0 - (len - 60.0))).abs() < 1e-3);
    assert!((t.net.route_metres(&[a, b], 10.0, 60.0, 8.0) - t.net.route_metres(&[a, b], 10.0, 60.0, 0.0) - 8.0).abs() < 1e-3);
    assert!(t.net.route_metres(&[a, b], 10.0, 60.0, 8.0) < len, "never the lane's length for the change");
    assert_eq!(t.net.route_metres(&[], 0.0, 0.0, 8.0), 0.0);
}
