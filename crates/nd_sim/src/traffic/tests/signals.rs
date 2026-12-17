//! Signals and lane arrows.

use super::*;

#[test]
fn a_one_way_exit_gets_no_green_phase() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 0.0)], 1, 1);
    // The north arm leaves the junction one way: nothing ever arrives from it.
    roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 200.0)], 1, 0);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let centre = net.intersections.iter().position(|i| roads.node(i.node).pos.distance(Vec2::ZERO) < 1.0).expect("centre");
    let inter = &net.intersections[centre];
    assert_eq!(inter.approaches, 4);
    assert!(inter.signalized);
    assert_eq!(inter.phases.len(), 2, "east and west share a phase, south has its own: {:?}", inter.phases);
    // Over a whole cycle every incoming approach gets a green, and at
    // no time is the junction red for everyone during a green window.
    let cycle = GREEN_SECONDS + CLEARANCE_SECONDS;
    let mut greens_seen = std::collections::HashSet::new();
    for step in 0..(2.0 * cycle) as usize {
        net.update_signals(1.0);
        let inter = &net.intersections[centre];
        if inter.timer < GREEN_SECONDS - 1.0 {
            let green: Vec<usize> = inter.connectors.iter().filter(|(l, _)| net.lanes[*l as usize].green).map(|(_, ap)| *ap).collect();
            assert!(!green.is_empty(), "nobody has the green at {step}s");
            greens_seen.extend(green);
        }
    }
    assert_eq!(greens_seen.len(), 3);
    // The cycle is two phases long, not four.
    let inter = &net.intersections[centre];
    assert_eq!(inter.phase, 0, "back at the first phase after two greens");
}

#[test]
fn a_busy_four_way_signal_never_deadlocks() {
    let (spawned, on_time, order) = busy_junction();
    assert_eq!(spawned, 300);
    assert_eq!(on_time, spawned, "every car arrives, none times out");
    // Deterministic: the same arrivals in the same order.
    let (_, _, again) = busy_junction();
    assert_eq!(order, again);
}

#[test]
fn lane_arrows_default_from_demand_and_can_be_set() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let west = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0;
    let (inner, outer) = (lane_of(&t, west, Vec2::X, 0), lane_of(&t, west, Vec2::X, 1));
    let node = t.net.lanes[outer as usize].end_node;
    // The shared straight-and-right lane takes both movements without a change.
    for to in [Vec2::new(300.0, 1.5 * w), Vec2::new(-0.5 * w, 150.0)] {
        let (route, _, _) = t.net.find_route(west, Vec2::new(-300.0, 1.5 * w), roads.nearest_street(to).unwrap().0, to).unwrap();
        assert_eq!(route[0], outer);
        assert!(!t.net.lanes[outer as usize].is_beside(route[1]), "no lane change from the straight-and-right lane: {route:?}");
    }
    // Straight on from the left-only lane moves over first.
    let (route, _, _) = t.net.find_route(west, Vec2::new(-300.0, 0.5 * w), roads.nearest_street(Vec2::new(300.0, 0.0)).unwrap().0, Vec2::new(300.0, 1.5 * w)).unwrap();
    assert_eq!(&route[..2], &[inner, outer]);

    // The player makes it left-and-straight plus right only.
    assert!(t.set_lane_use(&roads, west, node, Some(vec![LEFT, LEFT])).is_err(), "nothing would go straight or right");
    assert!(t.set_lane_use(&roads, west, node, Some(vec![LEFT])).is_err(), "two lanes need two arrows");
    t.set_lane_use(&roads, west, node, Some(vec![LEFT | STRAIGHT, RIGHT])).unwrap();
    let permitted = |l: LaneId| t.net.lanes[l as usize].next.iter().filter(|&&c| t.net.lanes[c as usize].permitted).map(|&c| t.net.lanes[c as usize].turn).collect::<Vec<i8>>();
    assert_eq!(permitted(outer), vec![1]);
    assert!(permitted(inner).contains(&0) && permitted(inner).contains(&-1));
    // It survives a rebuild of the network and can be cleared.
    t.rebuild(&roads);
    assert_eq!(t.net.lanes[inner as usize].arrows, LEFT | STRAIGHT);
    // [r39-crash] A refused change leaves the setting as it was, after a
    // rebuild too (the stored one was dropped before the new was checked).
    for bad in [vec![LEFT, LEFT], vec![LEFT], vec![STRAIGHT | RIGHT, LEFT]] {
        assert!(t.set_lane_use(&roads, west, node, Some(bad)).is_err());
        t.rebuild(&roads);
        assert_eq!((t.lanes_set(), t.net.lanes[inner as usize].arrows), (1, LEFT | STRAIGHT));
    }
    t.set_lane_use(&roads, west, node, None).unwrap();
    assert_eq!(t.net.lanes[inner as usize].arrows, LEFT);

    // Demand: a quiet left shares its lane with straight traffic, a
    // busy one on a wide avenue gets two lanes.
    let all = LEFT | STRAIGHT | RIGHT;
    assert_eq!(default_arrows(2, all, Some(0.1), None), vec![LEFT | STRAIGHT, STRAIGHT | RIGHT]);
    assert_eq!(default_arrows(2, all, Some(0.5), None), vec![LEFT, STRAIGHT | RIGHT]);
    assert_eq!(default_arrows(4, all, Some(0.5), None), vec![LEFT, LEFT, STRAIGHT, STRAIGHT | RIGHT]);
    assert_eq!(default_arrows(4, all, Some(0.1), None), vec![LEFT, STRAIGHT, STRAIGHT, STRAIGHT | RIGHT]);
    assert_eq!(default_arrows(2, LEFT | RIGHT, None, None), vec![LEFT, RIGHT], "a T junction");
    // Counted traffic revises the default.
    let ai = t.net.lanes[outer as usize].approach as usize;
    t.net.approaches[ai].counts = [2.0, 40.0, 8.0];
    t.adapt_arrows();
    assert_eq!(t.net.lanes[inner as usize].arrows, LEFT | STRAIGHT, "few lefts: the left lane is shared");
}

#[test]
fn a_protected_left_arrow_ends_starvation() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    warm_up(&mut t, &roads, false);
    let turner = send(&mut t, &roads, Vec2::new(-40.0, 0.5 * w), Vec2::new(0.5 * w, -150.0));
    let node = t.net.lanes[t.cars[turner].route[0] as usize].end_node;
    let inter = t.net.node_intersection[node.0 as usize];
    let mut arrows_seen = 0;
    let mut turned_at = None;
    for tick in 0..600 {
        // Constant oncoming traffic and nobody on the cross street: the
        // green never has to end, the case that used to starve lefts.
        if tick % 2 == 0 {
            send(&mut t, &roads, Vec2::new(300.0, -0.5 * w), Vec2::new(-300.0, -0.5 * w));
        }
        for id in t.step(1.0, 4) {
            if id != turner {
                t.remove_car(id);
            }
        }
        let i = &t.net.intersections[inter];
        if i.arrow > 0.0 && i.timer < i.arrow {
            arrows_seen += 1;
        }
        let c = &t.cars[turner];
        if t.net.lanes[c.route[c.idx] as usize].is_connector() && turned_at.is_none() {
            turned_at = Some(tick);
            break;
        }
    }
    let turned_at = turned_at.expect("the left turner got through");
    assert!(arrows_seen > 0, "on a protected arrow");
    assert!(turned_at < 60, "soon after starving, not at the trip timeout ({turned_at}s)");
    let (mean, max, n) = t.left_wait_stats();
    assert_eq!(n, 1);
    assert!(mean > 0.0 && max == mean);
    assert!(t.net.intersections[inter].left_turns == 1 && t.net.intersections[inter].left_wait_max > 0.0);
}

/// [r29-cycling] A leading walk interval: with walkers waiting at the
/// junction, a green starts with its straight lanes going and its turning
/// lanes held `LEADING_WALK_S`, while the walk light is already on.
#[test]
fn turning_traffic_waits_out_the_leading_walk_interval() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let centre = net.intersections.iter().position(|i| roads.node(i.node).pos.distance(Vec2::ZERO) < 1.0).expect("centre");
    assert!(net.intersections[centre].signalized);
    let state = |net: &LaneNetwork| {
        let inter = &net.intersections[centre];
        let group = &inter.phases[inter.phase];
        let mine = |l: LaneId| inter.connectors.iter().any(|&(c, ap)| c == l && group.contains(&ap));
        let (mut straight, mut turning) = (false, false);
        for &(l, _) in &inter.connectors {
            let lane = &net.lanes[l as usize];
            if mine(l) && lane.green {
                if lane.turn == 0 { straight = true } else { turning = true }
            }
        }
        (inter.timer, straight, turning)
    };
    // Without anyone at a crosswalk, turners go with the green.
    for _ in 0..(2.0 * (GREEN_SECONDS + CLEARANCE_SECONDS)) as usize {
        net.update_signals(0.5);
        let (timer, straight, turning) = state(&net);
        if timer > 0.6 && timer < 3.0 {
            assert!(straight && turning, "no walkers: everyone goes at {timer} s");
        }
    }
    net.intersections[centre].lpi = u64::MAX;
    let (mut held, mut later) = (0, 0);
    for _ in 0..(2.0 * (GREEN_SECONDS + CLEARANCE_SECONDS)) as usize {
        net.update_signals(0.5);
        let (timer, straight, turning) = state(&net);
        if timer > 0.6 && timer < LEADING_WALK_S - 0.2 {
            assert!(straight && !turning, "walkers waiting: straight on goes, turners wait at {timer} s");
            held += 1;
        }
        if timer > LEADING_WALK_S + 0.2 && timer < GREEN_SECONDS - 1.0 {
            assert!(turning, "after the leading walk the turners go at {timer} s");
            later += 1;
        }
    }
    assert!(held > 0 && later > 0);
}

/// [r29-cycling] The leading walk interval holds only the turns out over a
/// crosswalk someone waits at: with walkers at one arm alone, the turns out
/// by the other arms go with the green.
#[test]
fn the_leading_walk_interval_holds_only_turns_over_the_called_crosswalk() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let centre = net.intersections.iter().position(|i| roads.node(i.node).pos.distance(Vec2::ZERO) < 1.0).expect("centre");
    let out_of = |net: &LaneNetwork, l: LaneId| {
        let inter = &net.intersections[centre];
        net.lanes[l as usize].next.first().and_then(|&o| match net.lanes[o as usize].kind {
            LaneKind::Road { segment, .. } => inter.arms.iter().position(|&s| s == segment),
            _ => None,
        })
    };
    // Walkers at the first arm that is not in the first phase.
    let called = (0..net.intersections[centre].approaches).find(|a| !net.intersections[centre].phases[0].contains(a)).expect("a cross arm");
    net.intersections[centre].lpi = 1 << called;
    let (mut held, mut free) = (0, 0);
    for _ in 0..(2.0 * (GREEN_SECONDS + CLEARANCE_SECONDS)) as usize {
        net.update_signals(0.5);
        let inter = &net.intersections[centre];
        if inter.phase != 0 || inter.timer <= inter.arrow + 0.6 || inter.timer >= inter.arrow + LEADING_WALK_S - 0.2 {
            continue;
        }
        for &(l, ap) in &inter.connectors {
            let lane = &net.lanes[l as usize];
            if lane.turn == 0 || !inter.phases[0].contains(&ap) || lane.uturn || lane.turnaround {
                continue;
            }
            if out_of(&net, l) == Some(called) {
                assert!(!lane.green, "a turn out over the called crosswalk waits");
                held += 1;
            } else {
                assert!(lane.green, "a turn out by another arm goes");
                free += 1;
            }
        }
    }
    assert!(held > 0 && free > 0, "held {held} free {free}");
}

/// [fourth fix pass] Riders are demand: a bike queue keeps its green from
/// being cut short, and while the cross street waits the green runs on as
/// long as the queue needs to leave (`bike_green`), never past `MAX_GREEN`.
#[test]
fn a_bike_queue_holds_and_stretches_its_green() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
    // The seconds the first green runs (with its clearance) for `bikes`
    // riders at its stop lines and a car waiting across.
    let first_green = |bikes: u16| {
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let centre = net.intersections.iter().position(|i| roads.node(i.node).pos.distance(Vec2::ZERO) < 1.0).expect("centre");
        let (n, phase) = (net.intersections[centre].approaches, net.intersections[centre].phase);
        let mine = net.intersections[centre].phases[phase].clone();
        let demand: Vec<SignalDemand> = (0..net.intersections.len())
            .map(|k| {
                let mut d = SignalDemand { any: vec![false; n], left_queue: vec![0; n], left_starved: vec![false; n], dedicated: vec![false; n], left_yielding: vec![false; n], bikes: vec![0; n] };
                if k == centre {
                    for ap in 0..n {
                        d.any[ap] = !mine.contains(&ap) || bikes > 0;
                        d.bikes[ap] = if mine.contains(&ap) { bikes } else { 0 };
                    }
                }
                d
            })
            .collect();
        let mut t = 0.0;
        while net.intersections[centre].phase == phase && t < 200.0 {
            net.step_signals(0.5, Some(&demand));
            t += 0.5;
        }
        t
    };
    let none = first_green(0);
    assert!(none <= MIN_GREEN + CLEARANCE_SECONDS + 1.0, "nobody to serve: cut short ({none} s)");
    let few = first_green(3);
    assert!((GREEN_SECONDS..=GREEN_SECONDS + CLEARANCE_SECONDS + 1.0).contains(&few), "a few riders: the set green ({few} s)");
    let queue = first_green(40);
    assert!(queue >= bike_green(40) + CLEARANCE_SECONDS - 1.0 && queue > few + 10.0, "a queue of 40 keeps its green until it has left ({queue} s)");
    let huge = first_green(500);
    assert!(huge <= MAX_GREEN + CLEARANCE_SECONDS + 1.0, "never past the longest green ({huge} s)");
}

/// [r39-crash] Two streets leaving a junction 8 degrees apart each keep their
/// own settings: the lanes, the green, the priority and the left ban (one's
/// replaced the other's, or a rebuild gave both to the same street).
#[test]
fn streets_side_by_side_keep_their_own_settings() {
    let build = |turn: f32| {
        let mut roads = RoadNetwork::default();
        let out = |deg: f32| Vec2::from_angle((deg + turn).to_radians()) * 400.0;
        for (deg, lanes) in [(180.0, 2), (4.0, 2), (-4.0, 2), (90.0, 1), (-90.0, 1)] {
            roads.add_polyline(&[Vec2::ZERO, out(deg)], lanes, lanes);
        }
        roads
    };
    let roads = build(0.0);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let arm = |t: &Traffic, roads: &RoadNetwork, deg: f32| {
        let want = Vec2::from_angle(deg.to_radians());
        let a = t.net.approaches.iter().filter(|a| roads.node(a.node).pos.length() < 1.0).max_by(|a, b| exit_dir(roads, a.segment, a.node).dot(want).total_cmp(&exit_dir(roads, b.segment, b.node).dot(want))).unwrap();
        (a.segment, a.node, a.arrows.clone())
    };
    let (upper, lower) = (vec![LEFT | STRAIGHT, STRAIGHT | RIGHT], vec![LEFT | STRAIGHT, RIGHT]);
    for (deg, arrows) in [(4.0, &upper), (-4.0, &lower)] {
        let (s, n, _) = arm(&t, &roads, deg);
        t.set_lane_use(&roads, s, n, Some(arrows.clone())).unwrap();
    }
    assert_eq!(t.lanes_set(), 2);
    let mut rule = t.junction_rule(Vec2::ZERO).unwrap().clone();
    let dir = |deg: f32| Vec2::from_angle(deg.to_radians());
    rule.set_green(dir(4.0), Some(20.0));
    rule.set_green(dir(-4.0), Some(50.0));
    rule.set_priority(dir(4.0), crate::junctions::ApproachPriority::Stop);
    rule.set_left_forbidden(dir(-4.0), true);
    t.set_junction_rule(&roads, rule);
    let check = |t: &Traffic, roads: &RoadNetwork, turn: f32| {
        let r = t.junction_rule(Vec2::ZERO).unwrap();
        let (a, b) = (dir(4.0 + turn), dir(-4.0 + turn));
        assert_eq!((r.green_for(a), r.green_for(b)), (Some(20.0), Some(50.0)), "turned {turn}");
        assert_eq!((r.priority_for(a), r.priority_for(b)), (crate::junctions::ApproachPriority::Stop, crate::junctions::ApproachPriority::Auto));
        assert_eq!((r.left_forbidden(a), r.left_forbidden(b)), (false, true));
        assert_eq!(t.lanes_set(), 2);
        assert_eq!(arm(t, roads, 4.0 + turn).2, upper);
        // (Its left is banned: off the arrows.)
        assert!(arm(t, roads, -4.0 + turn).2.iter().all(|x| x & LEFT == 0));
    };
    check(&t, &roads, 0.0);
    t.rebuild(&roads);
    check(&t, &roads, 0.0);
    // The whole junction turned a little: still each its own.
    let roads = build(3.0);
    t.rebuild(&roads);
    check(&t, &roads, 3.0);
}
