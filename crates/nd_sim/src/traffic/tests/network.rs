//! The lane network: lanes, connectors, ramps, junction room.

use super::*;

#[test]
fn lanes_and_connectors_are_generated() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let road_lanes = t.net.lanes.iter().filter(|l| !l.is_connector()).count();
    let connectors = t.net.lanes.iter().filter(|l| l.is_connector()).count();
    assert_eq!(road_lanes, 8);
    // Centre: 4 incoming lanes x 3 outgoing (no U-turn) = 12; dead ends: 4 U-turns.
    assert_eq!(connectors, 16);
    assert!(t.net.intersections.iter().any(|i| i.signalized));
}

#[test]
fn lanes_keep_right_and_turns_stay_inside_junctions() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    // Eastbound lane (a -> b with +x direction) must sit on the +y side in
    // sim coordinates, which is the driver's right once y maps to world z.
    for lane in t.net.lanes.iter().filter(|l| !l.is_connector()) {
        let d = (lane.end() - lane.start()).normalize_or_zero();
        let mid = (lane.start() + lane.end()) * 0.5;
        // Perpendicular offset of the lane from the segment centreline.
        let centre_offset = if d.x.abs() > 0.5 { mid.y } else { mid.x };
        let right = Vec2::new(-d.y, d.x);
        let side = if d.x.abs() > 0.5 { right.y } else { right.x };
        assert!(centre_offset * side > 0.0, "lane {:?} is on the left of its direction", lane.kind);
    }
    for lane in t.net.lanes.iter().filter(|l| l.is_connector()) {
        let node = roads.node(lane.end_node).pos;
        let r = t.net.node_radius[lane.end_node.0 as usize];
        for p in &lane.points {
            assert!(p.distance(node) <= r * 1.6 + 0.5, "connector swings {:.1} m out of a {:.1} m junction", p.distance(node), r);
        }
    }
}

#[test]
fn a_car_drives_across_the_intersection() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_on_network(Vec2::new(-150.0, 0.0)).unwrap().0;
    let north = roads.nearest_on_network(Vec2::new(0.0, 150.0)).unwrap().0;
    let (route, s0, s1) = t.net.find_route(west, Vec2::new(-150.0, -2.0), north, Vec2::new(2.0, 150.0)).expect("route");
    assert!(route.len() >= 3);
    let citizen = CitizenId::default();
    let car = t.spawn_car(citizen, None, route, s0, s1, 0);
    let mut arrived = false;
    for _ in 0..240 {
        if t.step(1.0, 2).contains(&car) {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "car should arrive within four minutes");
    assert!(t.cars[car].pos.distance(Vec2::new(2.0, 150.0)) < 6.0);
}

#[test]
fn ramps_merge_without_signals_and_bends_keep_speed() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    // A one-way ramp joining at a shallow angle.
    roads.add_polyline(&[Vec2::new(-150.0, 60.0), Vec2::new(-20.0, 2.0)], 1, 0);
    // A two-way side street.
    roads.add_polyline(&[Vec2::new(150.0, 200.0), Vec2::new(150.0, 3.0)], 1, 1);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let merge = net.intersections.iter().find(|i| roads.node(i.node).pos.distance(Vec2::new(-20.0, 0.0)) < 1.0).expect("merge junction");
    assert_eq!(merge.approaches, 3);
    assert!(!merge.signalized, "a one-way ramp yields instead of getting a signal");
    let t = net.intersections.iter().find(|i| roads.node(i.node).pos.distance(Vec2::new(150.0, 0.0)) < 1.0).expect("T junction");
    assert!(t.signalized, "three two-way roads get signals");

    // A curved road is a chain of short straight pieces; its bends run at road speed.
    let curve = crate::plan::sample_curve(&[Vec2::new(0.0, -300.0), Vec2::new(60.0, -200.0), Vec2::new(0.0, -100.0)]);
    assert!(curve.len() > 10);
    let mut roads2 = RoadNetwork::default();
    roads2.add_polyline(&curve, 1, 1);
    let mut net2 = LaneNetwork::default();
    net2.rebuild(&roads2);
    // Only the bends: dead ends keep their slow U-turn connectors.
    let bend_connectors: Vec<&Lane> = net2.lanes.iter().filter(|l| matches!(l.kind, LaneKind::Connector { node, .. } if roads2.node(node).segments.len() == 2)).collect();
    assert!(!bend_connectors.is_empty());
    assert!(bend_connectors.iter().all(|l| l.speed_limit >= ROAD_SPEED - 0.01), "bends do not slow traffic to junction speed");
}

#[test]
fn paths_carry_no_car_lanes_and_do_not_make_junctions() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    let path = roads.add_polyline_kind(&[Vec2::new(0.0, 150.0), Vec2::new(0.0, 3.0)], 0, 0, crate::roads::RoadKind::Path);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    assert!(path.iter().all(|s| !net.segment_lanes.contains_key(s)), "paths have no lanes");
    let node = roads.nodes.iter().position(|n| n.pos.distance(Vec2::new(0.0, 0.0)) < 0.5).unwrap();
    let inter = net.intersections.iter().find(|i| i.node.0 as usize == node).unwrap();
    assert_eq!(inter.approaches, 2, "a path joining a street is not a junction for cars");
    assert!(!inter.signalized);
    assert!(roads.path(crate::roads::NodeId(node as u32), roads.segment(path[0]).a).is_some(), "walkers can use the path");
}

#[test]
fn turning_connectors_follow_an_arc_inside_the_junction() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let mut turns = 0;
    for lane in t.net.lanes.iter().filter(|l| l.is_connector() && l.turn != 0) {
        let (a, b) = (lane.start(), lane.end());
        let chord = a.distance(b);
        // The middle of the curve bows well away from the chord: no
        // more straight diagonals across the corner.
        let mid = lane.point_at(lane.length * 0.5).0;
        let (_, q) = project_on_segment(mid, a, b);
        assert!(mid.distance(q) > 0.15 * chord, "turn {:?} is nearly a straight chord ({:.2} m off a {:.1} m chord)", lane.kind, mid.distance(q), chord);
        // Tangent to both lanes: no kink where it joins them.
        let into = t.net.lanes[lane.prev[0] as usize].end_dir();
        let out = t.net.lanes[lane.next[0] as usize].start_dir();
        assert!(lane.start_dir().dot(into) > 0.99 && lane.end_dir().dot(out) > 0.99, "connector meets its lanes at an angle");
        turns += 1;
    }
    assert!(turns >= 8);
}

#[test]
fn turning_cars_stay_in_their_lane_through_a_junction() {
    let roads = avenue_cross();
    let w = LANE_WIDTH;
    // In-lane: the car's sides stay inside the lane's 3.5 m band.
    let in_lane = (LANE_WIDTH - CAR_WIDTH) * 0.5;
    // Right turn (west arm to north arm), left turn (east arm to north arm) and a bus.
    let cases = [
        (Vec2::new(-300.0, 1.5 * w), Vec2::new(-0.5 * w, 150.0), false),
        (Vec2::new(300.0, -0.5 * w), Vec2::new(-0.5 * w, 150.0), false),
        (Vec2::new(-300.0, 1.5 * w), Vec2::new(-0.5 * w, 150.0), true),
    ];
    let mut bus_swing = 0.0;
    for (from, to, bus) in cases {
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let car = send(&mut t, &roads, from, to);
        if bus {
            t.cars[car].bus = Some(Bus { route: crate::transit::RouteId::default(), next_stop: 0, passengers: Vec::new(), to_depot: false, retiring: false, depot: BuildingId::default() });
        }
        let (drawn, blend, arrived) = turn_drawn(&mut t, car);
        assert!(arrived, "the car got through");
        if bus {
            bus_swing = drawn;
            assert!(drawn > 0.5 && drawn < 1.3, "a bus swings wide through the turn, within reason: {drawn:.2} m");
            continue;
        }
        assert!(drawn < in_lane, "drawn {drawn:.2} m off the lane centre (limit {in_lane:.2})");
        // The old drawing (a straight blend over a 4 s tick) cut the corner by metres.
        assert!(blend > 1.5, "the straight blend should cut the corner: {blend:.2}");
    }
    assert!(bus_swing > 0.0);
}

/// A junction whose exit has room for one car behind a standing tail
/// takes one car, not every car that sees that room: the ones already
/// in the junction count.
#[test]
fn cars_in_the_junction_count_against_the_room_on_its_exit() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0;
    let east = roads.nearest_street(Vec2::new(200.0, 0.0)).unwrap().0;
    let (into, out) = (lane_of(&t, west, Vec2::X, 0), lane_of(&t, east, Vec2::X, 0));
    let conn = *t.net.lanes[into as usize].next.iter().find(|&&c| t.net.lanes[c as usize].next[0] == out).expect("straight on");
    // A tail standing 10 m into the exit: room for one more car.
    let tail = t.spawn_car(CitizenId::default(), None, vec![out], 10.0, 300.0, 0);
    t.cars[tail].hold = 1000.0;
    let next = t.spawn_car(CitizenId::default(), None, vec![into, conn, out], 100.0, 300.0, 0);
    assert!(!t.exit_blocked(&t.net.lanes[conn as usize], out, true, &t.cars[next]), "room for one");
    let inside = t.spawn_car(CitizenId::default(), None, vec![conn, out], 4.0, 300.0, 0);
    assert_eq!(t.net.lanes[conn as usize].cars, vec![inside]);
    assert!(t.exit_blocked(&t.net.lanes[conn as usize], out, true, &t.cars[next]), "that room is taken by the car already in the junction");
}

/// [r4-flags-sim] Harvey's "stacked trucks" (day 13): a two-way street
/// whose two ends meet only one-way streets pointing into it. Its lanes
/// turn round at those ends (no way on but back), the pocket is marked a
/// trap, and no route from the rest of the roads goes into it.
#[test]
fn a_pocket_fed_only_by_one_way_streets_is_never_routed_into() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-100.0, 0.0), Vec2::new(-100.0, 100.0)], 1, 0);
    let pocket = roads.add_polyline(&[Vec2::new(-100.0, 100.0), Vec2::new(100.0, 100.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(100.0, 0.0), Vec2::new(100.0, 100.0)], 1, 0);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let pocket_lanes: Vec<LaneId> = pocket.iter().flat_map(|s| net.segment_lanes[s].clone()).collect();
    assert!(!pocket_lanes.is_empty());
    // Before: the pocket's lanes ran into its ends and stopped dead.
    assert!(pocket_lanes.iter().all(|&l| !net.lanes[l as usize].next.is_empty()), "the pocket's lanes turn round at its ends");
    assert!(pocket_lanes.iter().all(|&l| net.trap[l as usize]), "no way out of the pocket");
    let main = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0;
    let main_lanes = net.segment_lanes[&main].clone();
    assert!(main_lanes.iter().all(|&l| !net.trap[l as usize]));
    for &m in &main_lanes {
        for &p in &pocket_lanes {
            assert!(net.route_lanes(m, 0.0, p, 1.0).is_none(), "never routed into the pocket");
        }
    }
    // A vehicle already in there still finds its way about it.
    assert!(net.route_lanes(pocket_lanes[0], 0.0, pocket_lanes[1], 1.0).is_some());
    // [r15-lots] (F10) A building site's lorry may go in (Clucky's
    // Drive-Thru, waiting for days on "no deliveries"); nothing else.
    let p = net.lanes[pocket_lanes[0] as usize].points[0].lerp(net.lanes[pocket_lanes[0] as usize].points[1], 0.5);
    assert!(net.find_route(main, Vec2::new(-200.0, 0.0), pocket[0], p).is_none());
    assert!(net.find_route_into_pocket(main, Vec2::new(-200.0, 0.0), pocket[0], p).is_some(), "the site's lorry gets in");
    // Into a pocket only when the goal is in one: a goal on the main road
    // is never reached through a pocket.
    let (r, _, _) = net.find_route_into_pocket(main, Vec2::new(-200.0, 0.0), main, Vec2::new(250.0, 0.0)).unwrap();
    assert!(r.iter().all(|&l| !net.trap[l as usize]));
}

/// [r30-junctions] (PT31-31) A T of wide streets (four lanes each way)
/// whose arms run on as short pieces, as a curving tunnel is drawn (and as
/// Harvey's tunnel junction in DC2 was left after he took its fourth arm
/// away): the pieces are taken into the junction, the lanes end where its
/// room ends, and no turn loops round or starts past where the lane it
/// turns into begins. Before, the lanes were cut back to a third of the
/// room, the kerb lanes of two arms crossed, and every right turn from the
/// kerb lane was a loop (a connector turning 240-260 degrees).
#[test]
fn a_junction_on_short_pieces_turns_without_loops() {
    let mut roads = RoadNetwork::default();
    let through: Vec<Vec2> = [-60.0f32, -53.0, -46.0, -39.0, -32.0, -25.0, -18.0, -11.0, 0.0, 11.0, 18.0, 25.0, 32.0, 39.0, 46.0, 53.0, 60.0].iter().map(|&x| Vec2::new(x, 0.0)).collect();
    roads.add_polyline(&through, 4, 4);
    // The stem leaves at 107 degrees to one arm, in 7 m pieces.
    let dir = Vec2::from_angle(107f32.to_radians());
    let stem: Vec<Vec2> = (0..10).map(|k| dir * (7.0 * k as f32)).collect();
    roads.add_polyline(&stem, 4, 4);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let inter = t.net.intersections.iter().find(|i| i.approaches >= 3).expect("the T");
    assert_eq!(inter.approaches, 3);
    // Built at the junction's own node, where the player's rules find it.
    assert!(roads.node(inter.node).pos.length() < 0.01, "the T is built at its node, not at {:?}", roads.node(inter.node).pos);
    assert!(!t.net.swallowed.is_empty(), "the short pieces at the T are taken into it");
    let mut turns = 0;
    for lane in t.net.lanes.iter().filter(|l| l.is_connector() && l.end_node == inter.node) {
        let mut sweep = 0.0f32;
        for k in 1..lane.points.len().saturating_sub(1) {
            let (d0, d1) = (lane.points[k] - lane.points[k - 1], lane.points[k + 1] - lane.points[k]);
            sweep += d0.perp_dot(d1).atan2(d0.dot(d1));
        }
        let max = if lane.uturn { 200.0 } else { 120.0 };
        assert!(sweep.to_degrees().abs() <= max, "connector (turn {}) sweeps {:.0} degrees: {:?}", lane.turn, sweep.to_degrees(), lane.points);
        turns += (lane.turn != 0) as usize;
    }
    assert!(turns >= 4);
    // The player's rules still hold there: no left turn from the east.
    let node = inter.node;
    let east = |t: &Traffic| {
        t.net.approaches.iter().find(|a| a.node == node && roads.away_dir(t.net.arm_at(&roads, a.segment, node), node).dot(Vec2::X) > 0.9).expect("the east approach").exits
    };
    assert_ne!(east(&t) & LEFT, 0, "a left from the east before the ban");
    t.set_junction_rule(&roads, crate::junctions::JunctionSettings { no_left: vec![Vec2::X], ..crate::junctions::JunctionSettings::new(Vec2::ZERO) });
    assert_eq!(east(&t) & LEFT, 0, "no left from the east once banned");
    // A car may still be sent to a lot on a piece taken into the junction.
    let piece = *t.net.swallowed.keys().next().unwrap();
    let (a, b) = roads.segment_points(piece);
    assert!(t.net.nearest_lane_on(piece, (a + b) * 0.5).is_some());
}

/// [r47-small] Drivers wait clear of a track, also where the street curves right in front of
/// it, in pieces shorter than the room they need: a lane ended half a meter from the
/// middle of the rails. And the line they stop at, the posts and the barriers follow the
/// curve.
#[test]
fn drivers_stop_clear_of_a_track_in_a_curve() {
    use crate::{level_crossing::find, roads::RoadKind};
    let track = crate::roads::RAIL_HALF_WIDTH;
    for (k, bend, lanes) in (0..6).flat_map(|k| [-12.0f32, 0.0, 12.0].into_iter().flat_map(move |b| [(k, b, 1u8), (k, b, 2)])) {
        let mut roads = RoadNetwork::default();
        roads.add_polyline_kind(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 0, 0, RoadKind::Rail);
        let dir = |k: i32| Vec2::from_angle((80.0 + bend * k as f32).to_radians());
        let mut line = vec![dir(0) * -(k as f32) * 0.9];
        for k in 1..5 {
            line.insert(0, line[0] - dir(-k) * if k == 4 { 60.0 } else { 5.5 });
            line.push(line[line.len() - 1] + dir(k - 1) * if k == 4 { 60.0 } else { 5.5 });
        }
        roads.add_polyline(&line, lanes, lanes);
        let what = format!("{lanes} lanes, a turn of {bend} degrees every 5.5 m, {k}");
        let [c] = &find(&roads)[..] else { panic!("{what}: one crossing") };
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let inter = &net.intersections[net.node_intersection[c.node.0 as usize]];
        assert_eq!(inter.incoming.len(), 2 * lanes as usize, "{what}");
        for l in net.lanes.iter().filter(|l| !l.is_connector()) {
            let near = l.points.iter().map(|p| p.y.abs()).fold(f32::MAX, f32::min);
            assert!(near > track + 2.5, "{what}: a lane {near:.1} m from the middle of the track");
        }
        let far = inter.incoming.iter().map(|&(l, _)| net.lanes[l as usize].end().y.abs()).fold(0.0, f32::max);
        assert!(far < track + 10.0, "{what}: they stop {far:.1} m away");
        for a in &c.arms {
            let (post, off) = (a.pivot(c.pos), |p: Vec2| crate::geom::distance_to_polyline(p, &line));
            // (Inside a curve the street's middle comes nearer again on either side.)
            assert!((off(post) - a.half_width - 0.55).abs() < 0.3, "{what}: the barrier stands {:.1} m from the middle of the street", off(post));
            assert!(post.y.abs() > track && off(a.middle(c.pos, a.stop)) < 0.3, "{what}: the stop line {:?}", a.middle(c.pos, a.stop));
        }
    }
}

/// [r30-junctions] (review) Two T junctions of wide streets 28 m apart,
/// joined by 7 m pieces: each takes in the short pieces on its side, never
/// a node the other has taken in, so they stay two junctions (not merged
/// into one), each at its own node, and every piece taken in stands for a
/// piece that has lanes.
#[test]
fn two_junctions_a_few_short_pieces_apart_stay_two() {
    let mut roads = RoadNetwork::default();
    let through: Vec<Vec2> = [-60.0f32, 0.0, 7.0, 14.0, 21.0, 28.0, 88.0].iter().map(|&x| Vec2::new(x, 0.0)).collect();
    roads.add_polyline(&through, 4, 4);
    for x in [0.0f32, 28.0] {
        let stem: Vec<Vec2> = (0..6).map(|k| Vec2::new(x, 7.0 * k as f32)).collect();
        roads.add_polyline(&stem, 4, 4);
    }
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let ts: Vec<_> = t.net.intersections.iter().filter(|i| i.approaches >= 3).collect();
    assert_eq!(ts.len(), 2, "two junctions, not one: {:?}", ts.iter().map(|i| (roads.node(i.node).pos, i.approaches)).collect::<Vec<_>>());
    for x in [0.0f32, 28.0] {
        assert!(ts.iter().any(|i| roads.node(i.node).pos.distance(Vec2::new(x, 0.0)) < 0.01 && i.approaches == 3), "the T at x {x} is built at its node with three arms");
    }
    assert!(!t.net.swallowed.is_empty(), "the short pieces are taken in");
    for (&piece, &keeper) in &t.net.swallowed {
        assert!(t.net.segment_lanes.contains_key(&keeper), "piece {} stands for piece {}, which has lanes", piece.0, keeper.0);
        assert!(t.net.lanes_on(&piece).is_some_and(|l| !l.is_empty()));
    }
    // Every connector turns sensibly at both.
    for inter in &ts {
        for lane in t.net.lanes.iter().filter(|l| l.is_connector() && l.end_node == inter.node) {
            let mut sweep = 0.0f32;
            for k in 1..lane.points.len().saturating_sub(1) {
                let (d0, d1) = (lane.points[k] - lane.points[k - 1], lane.points[k + 1] - lane.points[k]);
                sweep += d0.perp_dot(d1).atan2(d0.dot(d1));
            }
            let max = if lane.uturn { 200.0 } else { 120.0 };
            assert!(sweep.to_degrees().abs() <= max, "connector (turn {}) sweeps {:.0} degrees", lane.turn, sweep.to_degrees());
        }
    }
}

/// The ways through junctions and bends that turn back on themselves: their
/// turning is more than 60 degrees off the angle between their two lanes.
fn turning_back(net: &LaneNetwork) -> Vec<String> {
    net.lanes
        .iter()
        .filter(|l| l.is_connector() && !l.uturn && !l.turnaround)
        .filter_map(|l| {
            let (from, to) = (&net.lanes[l.prev[0] as usize], &net.lanes[l.next[0] as usize]);
            let turned: f32 = l.points.windows(3).map(|p| (p[1] - p[0]).angle_to(p[2] - p[1])).filter(|a| a.is_finite()).sum();
            let angle = from.end_dir().angle_to(to.start_dir());
            ((turned - angle).abs() > 60f32.to_radians()).then(|| format!("{:.0} degrees for a turn of {:.0}: {:?}", turned.to_degrees(), angle.to_degrees(), l.points))
        })
        .collect()
}

/// The lanes side by side that do not begin and end level.
fn uneven(net: &LaneNetwork) -> Vec<String> {
    let along = |l: &Lane| (l.start(), l.start_dir(), l.length);
    net.lanes
        .iter()
        .enumerate()
        .filter_map(|(k, l)| l.right.map(|r| (k, l, r)))
        .filter_map(|(k, l, r)| {
            let ((p, d, len), (q, _, other)) = (along(l), along(&net.lanes[r as usize]));
            let off = (q - p).dot(d);
            (off.abs() > 0.05 || (len - other).abs() > 0.05).then(|| format!("{k} and {r}: {off:.1} m apart, {len:.1} and {other:.1} m long"))
        })
        .collect()
}

/// [r39-roads] (PT31-5) A street meeting a one-way ring of short pieces at
/// a sharp angle, as Harvey's roundabout at Cinder Circus was left after
/// his edits: the curb lane ended past where the ring's lane began, and
/// cars went right round on the spot to get onto the circle. And a wide
/// street curving in short pieces, whose inner lanes overlapped at every
/// joint.
#[test]
fn no_way_through_a_junction_turns_back_on_itself() {
    let mut roads = RoadNetwork::default();
    let ring: Vec<Vec2> = (0..8).map(|k| Vec2::from_angle(-0.15 * k as f32 + 0.5) * 66.0).collect();
    roads.add_polyline(&ring, 2, 0);
    let (n, on) = (ring[4], (ring[5] - ring[4]).normalize());
    for side in [37f32, -37.0] {
        let arm = Vec2::from_angle(on.y.atan2(on.x) + side.to_radians());
        roads.add_polyline(&[n + arm * 70.0, n + arm * 10.0, n], 2, 2);
    }
    let mut t = Traffic::default();
    t.rebuild(&roads);
    assert!(t.net.intersections.iter().any(|i| i.approaches >= 3), "the arms meet the ring");
    assert_eq!(turning_back(&t.net), Vec::<String>::new());
    assert_eq!(uneven(&t.net), Vec::<String>::new());

    let mut roads = RoadNetwork::default();
    let (mut p, mut a) = (Vec2::ZERO, 0.0f32);
    let mut curve = vec![p];
    for _ in 0..8 {
        p += Vec2::from_angle(a) * 7.0;
        a += 17f32.to_radians();
        curve.push(p);
    }
    roads.add_polyline(&curve, 4, 4);
    t.rebuild(&roads);
    assert_eq!(turning_back(&t.net), Vec::<String>::new());
    assert_eq!(uneven(&t.net), Vec::<String>::new());
}

/// [r39-merge] Two streets running side by side from a ring to the next
/// one, as on Harvey's day-63 city: their lines meet far down both, and
/// cutting them back to there left 2 m of lane on each.
#[test]
fn streets_side_by_side_keep_their_lanes() {
    let mut roads = RoadNetwork::default();
    let at = |p: &[(f32, f32)]| p.iter().map(|&(x, y)| Vec2::new(x, y) + Vec2::new(700.0, 1200.0)).collect::<Vec<Vec2>>();
    roads.add_polyline(&at(&[(-704.6, -1179.3), (-696.2, -1184.8), (-688.3, -1191.0), (-680.9, -1197.8), (-674.1, -1205.2)]), 2, 0);
    roads.add_polyline(&at(&[(-730.3, -1224.9), (-722.1, -1230.8), (-714.9, -1237.8), (-708.7, -1245.7)]), 2, 0);
    for end in [(-722.1, -1230.8), (-714.9, -1237.8)] {
        roads.add_polyline(&at(&[end, (-688.3, -1191.0)]), 2, 2);
    }
    roads.add_polyline(&at(&[(-688.3, -1191.0), (-562.0, -1042.7)]), 2, 2);
    roads.add_polyline(&at(&[(-752.6, -1266.5), (-722.1, -1230.8)]), 2, 2);
    for s in roads.segments.iter_mut().filter(|s| s.lanes_bwd == 0) {
        s.ring = true;
    }
    for (x, y, radius) in [(-768.2, -1285.1, 123.4), (-767.2, -1284.8, 70.4)] {
        roads.rings.push(crate::roads::Ring { center: at(&[(x, y)])[0], radius, lanes: 2, level: 0.0 });
    }
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let between: Vec<f32> = t.net.lanes.iter().filter(|l| matches!(l.kind, LaneKind::Road { segment, .. } if { let (a, b) = roads.segment_points(segment); (50.0..56.0).contains(&a.distance(b)) })).map(|l| l.length).collect();
    assert_eq!(between.len(), 8, "both streets, two lanes each way: {between:?}");
    assert!(between.iter().all(|&l| l > 20.0), "{between:?}");
}

/// [r40-junction] (PT31-5) A street meeting a ring at a sharp angle against
/// its direction through a short piece behind a joint, as at Harvey's
/// rebuilt junction at (-781,574) on the island (its nodes): the arm's
/// lanes could slide no further back than the joint, and the turn from
/// the curb lane onto the ring went right round. And a one-way slip road
/// of short pieces whose right turn doubles back alongside it, as in the
/// big city. The lanes slide on past the joint where the street runs
/// straight on; the next piece keeps room for a car to wait on.
#[test]
fn a_short_piece_behind_a_joint_turns_without_loops() {
    let mut roads = RoadNetwork::default();
    let centre = Vec2::new(-838.5, 563.0);
    let on_ring = |deg: f32| centre + Vec2::from_angle(deg.to_radians()) * 62.6;
    let mut ring = vec![on_ring(76.0), on_ring(62.0)];
    ring.extend([(-797.7, 610.5), (-790.6, 603.3), (-784.7, 595.0), (-780.3, 585.9), (-777.3, 576.2), (-776.0, 566.2)].map(|(x, y)| Vec2::new(x, y)));
    ring.extend([on_ring(-6.0), on_ring(-15.0)]);
    roads.add_polyline(&ring, 2, 0);
    for s in roads.segments.iter_mut() {
        s.ring = true;
    }
    roads.rings.push(crate::roads::Ring { center: centre, radius: 62.6, lanes: 2, level: 0.0 });
    let far = Vec2::new(-749.8, 563.0);
    roads.add_polyline(&[Vec2::new(-780.3, 585.9), Vec2::new(-772.6, 580.1), far], 2, 2);
    roads.add_polyline(&[Vec2::new(-731.7, 549.4), far], 2, 2);
    roads.add_polyline(&[Vec2::new(-756.8, 628.0), far], 1, 0);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    assert!(t.net.intersections.iter().any(|i| i.approaches == 3 && roads.node(i.node).pos.distance(Vec2::new(-780.3, 585.9)) < 0.1), "the arm meets the ring");
    assert_eq!(turning_back(&t.net), Vec::<String>::new());
    assert_eq!(uneven(&t.net), Vec::<String>::new());
    let long = t.net.lanes.iter().filter(|l| matches!(l.kind, LaneKind::Road { segment, .. } if { let (a, b) = roads.segment_points(segment); a.distance(b) > 25.0 && a.distance(b) < 30.0 })).map(|l| l.length).collect::<Vec<_>>();
    assert_eq!(long.len(), 4);
    assert!(long.iter().all(|&l| l > 5.0), "the piece behind the joint keeps room to wait on: {long:?}");

    let mut roads = RoadNetwork::default();
    let at = Vec2::new(922.4, 498.7);
    let slip: Vec<Vec2> = [60.0f32, 45.0, 37.5, 29.7, 22.5, 15.1, 7.3, 0.0].iter().map(|&x| at + Vec2::new(x, 0.0)).collect();
    roads.add_polyline(&slip, 1, 0);
    roads.add_polyline(&[at + Vec2::new(-131.9, 2.0), at, at + Vec2::new(-57.2, 189.1)], 2, 2);
    roads.add_polyline(&[at, at + Vec2::new(94.4, -38.6)], 2, 2);
    for s in roads.segments.iter_mut().filter(|s| s.lanes_bwd == 0) {
        s.ramp = true;
    }
    t.rebuild(&roads);
    assert!(t.net.intersections.iter().any(|i| i.approaches >= 3), "the slip road meets the junction");
    assert_eq!(turning_back(&t.net), Vec::<String>::new());
    assert_eq!(uneven(&t.net), Vec::<String>::new());
}

/// [r39-roads] A car changing lanes moves across the street and not along
/// it, also where the lanes were drawn back from a sharp corner (they were
/// drawn back one by one at first, and cars jumped up to 17 m).
#[test]
fn a_lane_change_never_moves_a_car_along_the_street() {
    // A three-lane street bending sharply in short pieces, then meeting a
    // street at a sharp angle.
    let mut roads = RoadNetwork::default();
    let mut curve = vec![Vec2::ZERO];
    for k in 0..8 {
        curve.push(*curve.last().unwrap() + Vec2::from_angle(17f32.to_radians() * k as f32) * if k == 4 { 60.0 } else { 7.0 });
    }
    roads.add_polyline(&curve, 3, 3);
    let end = *curve.last().unwrap();
    roads.add_polyline(&[end + Vec2::new(-80.0, 25.0), end, end + Vec2::new(80.0, -25.0)], 2, 2);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let pairs: Vec<(LaneId, LaneId)> = (0..t.net.lanes.len() as LaneId).flat_map(|l| [t.net.lanes[l as usize].left, t.net.lanes[l as usize].right].into_iter().flatten().map(move |o| (l, o))).collect();
    assert!(pairs.len() > 20);
    for (from, to) in pairs {
        let (len, dir) = (t.net.lanes[from as usize].length, t.net.lanes[from as usize].start_dir());
        for share in [0.1, 0.5, 0.95] {
            let id = t.spawn_car(CitizenId::default(), None, vec![from], share * len, len, 0);
            let before = t.net.lanes[from as usize].start() + dir * t.cars[id].s;
            t.change_lane(id, to, Some(vec![to]));
            let after = t.net.lanes[to as usize].start() + dir * t.cars[id].s;
            assert!((after - before).dot(dir).abs() < 0.1, "{from} to {to} at {:.1} of {len:.1}: {:.1} m along", share * len, (after - before).dot(dir));
            t.remove_car(id);
        }
    }
}
