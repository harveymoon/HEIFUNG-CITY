//! [driving] Driver profiles, drink, rage, crashes and stunts.

use super::*;

/// [inspector] The slow–normal–reckless reading of a driver.
#[test]
fn boldness_runs_from_slow_to_reckless() {
    let ordinary = DriverProfile::for_driver(40, 0.5, 0.3, 0.0, 0.5, 0.0).boldness();
    let careful_old = DriverProfile::for_driver(85, 0.95, 0.05, 0.0, 0.5, 0.0).boldness();
    let rebel = DriverProfile::for_driver(21, 0.05, 0.95, 0.0, 0.5, 0.0).boldness();
    let drunk_rebel = DriverProfile::for_driver(21, 0.05, 0.95, 1.0, 0.5, 0.0).boldness();
    assert!(ordinary.abs() < 0.25, "ordinary {ordinary}");
    assert!(careful_old < -0.25, "careful pensioner {careful_old}");
    assert!(rebel > 0.45, "rebel {rebel}");
    assert!(drunk_rebel >= rebel);
    assert!(DriverProfile::professional(0.0).boldness().abs() < 0.25);
    assert_eq!(DriverProfile::default().boldness(), 0.0, "unassigned reads as normal");
    assert!(DriverProfile::for_driver(40, 0.5, 0.3, 0.0, 0.5, 0.0).angry(1.0).boldness() > ordinary, "anger shows");
}

#[test]
fn driver_profiles_change_speed_and_following_distance() {
    let old = DriverProfile::for_driver(82, 0.9, 0.2, 0.0, 0.5, 0.1);
    let ordinary = DriverProfile::for_driver(40, 0.5, 0.5, 0.0, 0.5, 0.2);
    let reckless = DriverProfile::for_driver(20, 0.05, 0.95, 0.0, 0.5, 0.3);
    let (v_old, gap_old) = cruise(old);
    let (v_ord, gap_ord) = cruise(ordinary);
    let (v_rec, gap_rec) = cruise(reckless);
    assert!(v_old < 0.85 * ROAD_SPEED, "the old drive slowly: {v_old:.1}");
    assert!(v_rec > 1.12 * ROAD_SPEED, "reckless youth over the limit: {v_rec:.1}");
    assert!(v_old < v_ord && v_ord < v_rec, "{v_old:.1} {v_ord:.1} {v_rec:.1}");
    assert!(gap_rec < gap_ord && gap_ord < gap_old, "closer behind the leader the more reckless: {gap_rec:.1} {gap_ord:.1} {gap_old:.1}");
    assert!(reckless.compliance < ordinary.compliance && ordinary.compliance < 1.0);
    assert!(old.reaction > ordinary.reaction && reckless.aggression > ordinary.aggression);
    // The unassigned default drives the plain model.
    assert!(!DriverProfile::default().assigned && DriverProfile::default().weave_amplitude() == 0.0);
}

#[test]
fn drunk_drivers_swerve_more_and_crash_more_often() {
    let (mut drunk_crashes, mut sober_crashes) = (0, 0);
    let (mut drunk_weave, mut sober_weave) = (0.0f32, 0.0f32);
    for seed in 1..=4 {
        let (c, _, wv, _) = drink_trial(0.85, seed);
        drunk_crashes += c;
        drunk_weave = drunk_weave.max(wv);
        let (c, _, wv, _) = drink_trial(0.0, seed);
        sober_crashes += c;
        sober_weave = sober_weave.max(wv);
    }
    assert!(drunk_weave > 0.9 && sober_weave < 0.25, "drunks drift over the lines: {drunk_weave:.2} vs {sober_weave:.2}");
    assert!(drunk_crashes >= 3 * sober_crashes.max(1), "drunk {drunk_crashes} crashes vs sober {sober_crashes}");
    // Seeded: the same night twice.
    assert_eq!(drink_trial(0.85, 3), drink_trial(0.85, 3));
}

/// The inspector's "why is it standing there": a queue behind a wreck
/// names the car in front of each, and the chain leads back to the
/// wreck at its head.
#[test]
fn a_queue_explains_itself_back_to_the_wreck_at_its_head() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let head = send(&mut t, &roads, Vec2::new(-300.0, 0.5 * w), Vec2::new(150.0, 0.5 * w));
    for _ in 0..3 {
        t.step(1.0, 4);
    }
    t.crash(vec![head], CrashCause::OffRoad, 25.0);
    t.crashes.clear();
    let mut queue = Vec::new();
    for _ in 0..3 {
        queue.push(send(&mut t, &roads, Vec2::new(-340.0, 0.5 * w), Vec2::new(150.0, 0.5 * w)));
        for _ in 0..12 {
            t.step(1.0, 4);
        }
    }
    for _ in 0..20 {
        t.step(1.0, 4);
    }
    assert_eq!(t.stop_reason(head), StopReason::Crashed { wrecked: true });
    let last = *queue.last().unwrap();
    assert_eq!(t.stop_reason(last), StopReason::Queued { behind: queue[1] });
    assert!(t.stop_reason(last).text(|_| "X".into()).contains("queued behind X"));
    let chain = t.jam_chain(last);
    assert!(!chain.cycle);
    assert_eq!(chain.head(), Some(head), "the chain leads to the wreck: {:?}", chain.cars);
    assert_eq!(chain.cars, vec![queue[2], queue[1], queue[0], head]);
    assert!(t.stop_reason(head).is_good(), "a wreck is a reason");
}

#[test]
fn road_rage_starts_late_for_the_patient_and_is_deterministic() {
    // On time, or a little late: no anger.
    assert_eq!(road_rage(10.0, 10.0, 0.5, 0.5), 0.0);
    assert_eq!(road_rage(18.0, 10.0, 0.5, 0.5), 0.0, "late, but shrugged off");
    // A short hop doubling is not worth getting angry about.
    assert_eq!(road_rage(4.0, 2.0, 0.0, 1.0), 0.0);
    // Far over: angry, more so for the impatient and hot-headed.
    let (impatient, patient) = (road_rage(30.0, 10.0, 0.1, 0.8), road_rage(30.0, 10.0, 0.9, 0.2));
    assert!(impatient > 0.5, "{impatient}");
    assert!(patient < impatient, "{patient} vs {impatient}");
    assert_eq!(road_rage(32.0, 10.0, 0.9, 0.2), road_rage(32.0, 10.0, 0.9, 0.2), "deterministic");
    // It builds with time and is capped; the even-tempered cap lower.
    let mut last = 0.0;
    for m in 0..200 {
        let a = road_rage(m as f32, 10.0, 0.3, 0.6);
        assert!(a >= last && a <= 1.0);
        last = a;
    }
    assert!(road_rage(1000.0, 10.0, 0.5, 0.0) < road_rage(1000.0, 10.0, 0.5, 1.0));
    // Anger makes a driver tailgate, floor it, push in and misjudge.
    let calm = DriverProfile::for_driver(35, 0.6, 0.4, 0.0, 0.7, 0.3);
    assert_eq!(calm.angry(0.0), calm);
    let mad = calm.angry(1.0);
    assert!(mad.headway < calm.headway && mad.accel > calm.accel && mad.aggression > calm.aggression);
    assert!(mad.skill < calm.skill && mad.compliance < calm.compliance && mad.speed > calm.speed);
}

#[test]
fn a_crash_stops_both_cars_and_a_minor_one_clears() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let a = send(&mut t, &roads, Vec2::new(-300.0, 0.5 * w), Vec2::new(-100.0, 0.5 * w));
    let b = send(&mut t, &roads, Vec2::new(-280.0, 0.5 * w), Vec2::new(-100.0, 0.5 * w));
    for _ in 0..5 {
        t.step(1.0, 4);
    }
    t.crash(vec![a, b], CrashCause::RearEnd, 3.0);
    let r = t.crashes.pop().expect("filed");
    assert!(r.severity < BAD_CRASH, "a slow bump is minor");
    let follower = send(&mut t, &roads, Vec2::new(-340.0, 0.5 * w), Vec2::new(-100.0, 0.5 * w));
    for _ in 0..20 {
        t.step(1.0, 4);
    }
    assert!(t.cars[a].crashed() && t.cars[a].v == 0.0 && t.cars[b].v == 0.0);
    assert_eq!(t.cars[follower].wait, Wait::Leader, "traffic backs up behind");
    for _ in 0..200 {
        t.step(1.0, 4);
    }
    assert!(!t.cars.get(a).is_some_and(|c| c.crashed()), "a minor crash drives on after a while");
    // A bad one is written off and stays.
    let c = send(&mut t, &roads, Vec2::new(-300.0, -0.5 * w + w), Vec2::new(-100.0, 0.5 * w));
    t.crash(vec![c], CrashCause::OffRoad, 25.0);
    assert!(t.crashes.pop().unwrap().severity >= BAD_CRASH);
    for _ in 0..400 {
        t.step(1.0, 4);
    }
    assert!(t.cars[c].drive.crash.is_some_and(|s| s.wrecked));
}

#[test]
fn a_blocked_junction_holds_traffic_and_stunts_leave_the_lanes() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let w = LANE_WIDTH;
    let node = t.net.intersections.iter().find(|i| roads.node(i.node).pos.length() < 1.0).unwrap().node;
    t.set_blocked(node, true);
    let car = send(&mut t, &roads, Vec2::new(-200.0, 0.5 * w), Vec2::new(200.0, 0.5 * w));
    for _ in 0..60 {
        t.step(2.0, 4);
    }
    let c = &t.cars[car];
    assert_eq!(c.idx, 0, "never entered the junction");
    assert_eq!(c.wait, Wait::Blocked);
    // Into a donut: off the lane, spinning on the spot.
    t.begin_stunt(car, StuntKind::Donut { centre: Vec2::new(0.0, 0.0), radius: 2.4, dir: 1.0 });
    assert!(t.net.lanes.iter().all(|l| !l.cars.contains(&car)));
    let mut headings = Vec::new();
    for _ in 0..30 {
        t.step(2.0, 4);
        headings.push(t.cars[car].heading);
    }
    let c = &t.cars[car];
    assert!(c.pos.length() < 3.0, "spinning in the junction: {:?}", c.pos);
    assert!(headings.windows(2).any(|h| (h[1] - h[0]).abs() > 0.5), "it turns");
    t.set_blocked(node, false);
    let (route, s0, s1) = t.net.find_route(roads.nearest_street(Vec2::new(100.0, 0.0)).unwrap().0, Vec2::new(5.0, 0.5 * w), roads.nearest_street(Vec2::new(200.0, 0.0)).unwrap().0, Vec2::new(200.0, 0.5 * w)).unwrap();
    t.end_stunt(car, route, s0, s1);
    let mut arrived = false;
    for _ in 0..100 {
        if t.step(2.0, 4).contains(&car) {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "back on the lanes and away");
}

/// [r47-small] A vehicle that drives off the lanes (a car into its place in a takeover's ring, a
/// tow truck at work) goes where it points, or straight back; it gets to its place from
/// wherever it comes, and stands there right without having turned much on the spot.
#[test]
fn off_the_lanes_a_vehicle_goes_where_it_points() {
    use crate::geom::wrap_angle;
    let roads = street_cross();
    let mut left = Vec::new();
    for k in 0..64 {
        let mut t = Traffic::default();
        t.rebuild(&roads);
        let car = send(&mut t, &roads, Vec2::new(-200.0, 0.5 * LANE_WIDTH), Vec2::new(200.0, 0.5 * LANE_WIDTH));
        for _ in 0..12 {
            t.step(0.5, 1);
        }
        let (face, from) = (k as f32 * 0.7, t.cars[car].pos);
        let to = from + Vec2::from_angle(k as f32 * 2.4) * (4.0 + (k % 8) as f32 * 3.0);
        let work = k % 2 == 1;
        match work {
            true => t.begin_manoeuvre(car, vec![to], face, 2.0),
            false => t.begin_stunt(car, StuntKind::Ring { at: to, face }),
        }
        // Where its rear axle is: that one rolls the way it points.
        let half = t.cars[car].length() * 0.5;
        let axle = |t: &Traffic| {
            let c = &t.cars[car];
            (c.pos + Vec2::from_angle(c.heading) * (if work { 0.0 } else { half } - 3.2), c.heading)
        };
        let settled = |t: &Traffic| t.cars[car].drive.stunt.is_some_and(|s| s.settled);
        let (mut last, mut steps) = (axle(&t), 0);
        while !settled(&t) {
            t.step(0.5, 1);
            let now = axle(&t);
            let (went, turned) = (now.0 - last.0, wrap_angle(now.1 - last.1));
            let rolled = 0.5 * t.cars[car].v;
            assert!(turned.abs() < 0.02 + rolled * 0.18, "{k}: it turns by {:.0} degrees in {rolled:.1} m", turned.to_degrees());
            // (A step in which it turns back is part one way and part the other.)
            if went.length() > if work { 0.9 } else { 2.2 } {
                let along = went.normalize().dot(Vec2::from_angle(last.1 + turned * 0.5));
                assert!(along.abs() > 0.94, "{k}: it goes {:.0} degrees from where it points", along.abs().acos().to_degrees());
            }
            (last, steps) = (now, steps + 1);
            assert!(steps < 120, "{k}: a minute later it is not there");
        }
        left.push(wrap_angle(face - t.cars[car].heading).abs().to_degrees());
        for _ in 0..8 {
            t.step(0.5, 1);
        }
        let c = &t.cars[car];
        let place = if work { c.pos } else { c.pos + Vec2::from_angle(c.heading) * half - Vec2::from_angle(face) * half };
        assert!(place.distance(to) < 0.5 && wrap_angle(c.heading - face).abs() < 0.1, "{k}: {:?} {:.2} for {to:?} {face:.2}", c.pos, c.heading);
    }
    left.sort_by(f32::total_cmp);
    assert!(left[48] < 35.0, "a quarter of them turn by {:.0} degrees or more on the spot", left[48]);
}

/// [r5-fixes] The day 5-6 crash on fresh generated cities ("invalid
/// SlotMap key" at a crossing's siren look-up): a takeover car in its
/// show hit a walker and was pulled in to the kerb; the kerb then pulled
/// it out into its old lane's list while it carried on with the show, the
/// end of the show listed it on its new lane too, and the old entry
/// outlived the car. A car in a stunt now stays off every lane list until
/// `end_stunt`, and is listed once, on the lane it drives.
#[test]
fn a_car_in_a_stunt_pulled_in_stays_off_the_lanes_and_leaves_no_stale_entry() {
    let roads = cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let west = roads.nearest_street(Vec2::new(-100.0, 0.0)).unwrap().0;
    let north = roads.nearest_street(Vec2::new(0.0, 100.0)).unwrap().0;
    let (a, b) = (lane_of(&t, west, Vec2::X, 0), lane_of(&t, north, Vec2::Y, 0));
    let car = t.spawn_car(CitizenId::default(), None, vec![a], 50.0, 150.0, 0);
    let listed = |t: &Traffic| -> Vec<usize> { t.net.lanes.iter().enumerate().filter(|(_, l)| l.cars.contains(&car)).map(|(i, _)| i).collect() };
    assert_eq!(listed(&t), vec![a as usize]);
    t.begin_stunt(car, StuntKind::Ring { at: Vec2::new(-20.0, 5.0), face: 0.0 });
    assert!(listed(&t).is_empty(), "off the lanes for the show");
    // A walker hit: the world pulls the car in.
    t.pull_in(car, 150.0);
    assert!(!t.cars[car].entering, "not waiting at the kerb: it is in the show");
    for _ in 0..20 {
        t.step(1.0, 4);
    }
    assert!(listed(&t).is_empty(), "the kerb never pulls a car in a show into a lane: {:?}", listed(&t));
    // The show ends on a new route: listed there only.
    t.end_stunt(car, vec![b], 20.0, 150.0);
    assert!(listed(&t) == vec![b as usize] || (t.cars[car].entering && listed(&t).is_empty()), "{:?}", listed(&t));
    for _ in 0..5 {
        t.step(1.0, 4);
    }
    assert!(listed(&t).len() <= 1, "listed once: {:?}", listed(&t));
    // Removed: no lane names it, and the crossings' look-ups hold.
    t.remove_car(car);
    assert!(listed(&t).is_empty());
    assert!(!t.siren_near(a, 100.0));
    // Even an id left behind by some other slip is only skipped.
    t.net.lanes[a as usize].cars.push(car);
    assert!(!t.siren_near(a, 100.0) && !t.siren_near(b, 10.0));
    assert!(t.time_to_crossing(a, 100.0, 3.0).is_infinite());
    t.step(1.0, 4);
    assert!(listed(&t).is_empty(), "the next step drops it");
}

/// [r5-fixes] A lorry lined up along the kerb behind (or ahead of) others
/// unloading at the same spot is never left standing past the end of its
/// route (Harvey's day-63 lorries stood at 14 m on routes ending at 4 m),
/// and one with nowhere to go shows as stranded, not unloading.
#[test]
fn a_lorry_lined_up_at_the_kerb_never_stands_past_its_route_end() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::ZERO).unwrap().0;
    let lane = lane_of(&t, seg, Vec2::X, 0);
    let ids: Vec<CarId> = (0..4).map(|_| t.spawn_car(CitizenId::default(), None, vec![lane], 4.3, 4.3, 0)).collect();
    for &id in &ids {
        t.cars[id].model.body = crate::vehicle::BodyType::BoxVan;
        t.pull_in_queued(id, 60.0);
    }
    for &id in &ids {
        let c = &t.cars[id];
        assert!(c.s <= c.s_end + 0.01, "s {} past its route end {}", c.s, c.s_end);
    }
    assert_eq!(t.stop_reason(ids[0]), StopReason::Unloading);
    t.cars[ids[0]].set_stranded();
    assert_eq!(t.stop_reason(ids[0]), StopReason::Stranded);
    assert!(t.stop_reason(ids[0]).text(|_| String::new()).starts_with("stranded at the kerb"));
}

/// [r45-crew] A street of `length` meters with one lane each way: its eastbound
/// lane.
fn long_street(length: f32) -> (Traffic, LaneId) {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::ZERO, Vec2::new(length, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::new(length * 0.5, 0.0)).unwrap().0;
    let lane = lane_of(&t, seg, Vec2::X, 0);
    (t, lane)
}

/// A loaded truck 16 m long sets off from `s` on `lane`; as in the city its body
/// is known only after the spawn.
fn send_semi(t: &mut Traffic, lane: LaneId, s: f32) -> CarId {
    let load = Some(Cargo { from: BuildingId::default(), to: BuildingId::default(), resource: crate::market::Resource::Goods, amount: 1.0, price: 0.0 });
    let end = t.net.lanes[lane as usize].length - 1.0;
    let id = t.spawn_car(CitizenId::default(), load, vec![lane], s, end, 0);
    t.cars[id].model.body = crate::vehicle::BodyType::Semi;
    t.cars[id].model.boxed = crate::vehicle::CHASSIS_40;
    id
}

/// Who of `ids` is seen standing at the curb. None of them stands in another.
fn at_the_curb(t: &Traffic, ids: &[CarId]) -> Vec<CarId> {
    let seen: Vec<CarId> = ids.iter().copied().filter(|&id| t.cars.get(id).is_some_and(|c| c.entering && !c.out_of_sight())).collect();
    for (i, &a) in seen.iter().enumerate() {
        for &b in &seen[i + 1..] {
            let (ca, cb) = (&t.cars[a], &t.cars[b]);
            let same = ca.route[ca.idx] == cb.route[cb.idx];
            assert!(!same || ca.s - ca.length() >= cb.s - 0.02 || cb.s - cb.length() >= ca.s - 0.02, "one from {:.1} to {:.1} stands in one from {:.1} to {:.1}", ca.s - ca.length(), ca.s, cb.s - cb.length(), cb.s);
        }
    }
    seen
}

/// [r15-freight] (photo 2026-11-20 F2: 11 lorries at one exact point at a
/// cargo hub's gate; 36 at another on Harvey's day-80 save) Trucks sent off
/// one after another from the same gate, faster than they can pull out into
/// the lane, never stand in one another. [r45-crew] They come out to the curb
/// one at a time, the others wait inside, out of sight. (Lined up along the curb
/// as if each were a car, trucks 16 m long stood 5.5 m apart.) Once the lane is
/// free they all get away.
#[test]
fn trucks_setting_off_from_one_gate_come_out_one_at_a_time() {
    let (mut t, lane) = long_street(400.0);
    // A queue already in the lane at the gate, so nobody can pull out yet.
    let blocker = t.spawn_car(CitizenId::default(), None, vec![lane], 150.0, 399.0, 0);
    t.cars[blocker].hold = 1.0e6;
    let ids: Vec<CarId> = (0..8).map(|_| send_semi(&mut t, lane, 150.0)).collect();
    for _ in 0..12 {
        assert!(at_the_curb(&t, &ids).len() <= 1);
        t.step(1.0, 4);
    }
    let seen = at_the_curb(&t, &ids);
    assert_eq!(seen.len(), 1, "one stands before the gate");
    for &id in ids.iter().filter(|&&id| id != seen[0]) {
        assert_eq!(t.stop_reason(id), StopReason::Inside { waiting_for: Some(seen[0]) });
    }
    t.cars[blocker].hold = 0.0;
    for _ in 0..200 {
        for id in t.step(1.0, 4) {
            t.remove_car(id);
        }
        assert!(at_the_curb(&t, &ids).len() <= 1);
    }
    assert!(ids.iter().all(|&id| t.cars.get(id).is_none_or(|c| !c.entering)), "all of them on their way");
}

/// [r45-crew] A truck that unloads right before a gate does not lock it: whoever
/// comes out drives straight into the lane past it, and none is drawn in it.
#[test]
fn a_truck_unloading_before_a_gate_does_not_lock_it() {
    let (mut t, lane) = long_street(400.0);
    let truck = send_semi(&mut t, lane, 150.0);
    t.pull_in_queued(truck, 1.0e6);
    let mut ids = vec![truck, send_semi(&mut t, lane, 150.0)];
    ids.extend((0..4).map(|_| t.spawn_car(CitizenId::default(), None, vec![lane], 150.0, 399.0, 0)));
    for _ in 0..120 {
        assert_eq!(at_the_curb(&t, &ids), vec![truck]);
        for id in t.step(1.0, 4) {
            t.remove_car(id);
        }
    }
    assert!(ids[1..].iter().all(|&id| t.cars.get(id).is_none_or(|c| !c.entering)), "all of them on their way");
}

/// [r45-crew] Trucks called in at one spot stand along the curb in a line, each as
/// long as it is; whoever finds no place there any more stands in the yard.
#[test]
fn trucks_called_in_at_one_spot_never_stand_in_one_another() {
    for (length, places) in [(400.0, 6), (70.0, 3)] {
        let (mut t, lane) = long_street(length);
        let ids: Vec<CarId> = (0..6)
            .map(|_| {
                let id = send_semi(&mut t, lane, length * 0.5);
                t.pull_in_queued(id, 600.0);
                at_the_curb(&t, &[id]);
                id
            })
            .collect();
        for _ in 0..20 {
            assert_eq!(at_the_curb(&t, &ids).len(), places, "of six on a street {length} m long");
            t.step(1.0, 4);
        }
    }
}

/// [r45-crew] Cars that nobody lets out of their garage turn round one by one, each
/// to a free place across the street, although that side does not move either.
#[test]
fn cars_turning_round_never_stand_in_one_another() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-200.0, 100.0), Vec2::new(200.0, 100.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-100.0, -100.0), Vec2::new(-100.0, 200.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(100.0, -100.0), Vec2::new(100.0, 200.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::new(0.0, 0.0)).unwrap().0;
    let [east, west] = [Vec2::X, -Vec2::X].map(|d| lane_of(&t, seg, d, 0));
    let goal = lane_of(&t, roads.nearest_street(Vec2::new(0.0, 100.0)).unwrap().0, Vec2::X, 0);
    let len = t.net.lanes[east as usize].length;
    for lane in [east, west] {
        let mut s = CAR_LENGTH + 1.0;
        while s < len - 1.0 {
            let b = t.spawn_car(CitizenId::default(), None, vec![lane], s, len - 0.5, 0);
            t.cars[b].hold = 1.0e6;
            s += CAR_LENGTH + 2.0;
        }
    }
    let goal_s = t.net.lanes[goal as usize].length * 0.5;
    let (route, _, _) = t.net.route_lanes(east, len * 0.5, goal, goal_s).expect("a way round the block");
    let ids: Vec<CarId> = (0..5).map(|_| t.spawn_car(CitizenId::default(), None, route.clone(), len * 0.5, goal_s, 0)).collect();
    let across = |t: &Traffic| ids.iter().filter(|&&id| t.cars[id].route[0] == west).count();
    let mut most = 0;
    for _ in 0..((stuck::rung_after(stuck::StuckRole::Vehicle, Rung::KerbTurn).0 + 60.0) / 2.0) as usize {
        t.step(2.0, 4);
        at_the_curb(&t, &ids);
        most = most.max(across(&t));
    }
    assert!(most >= 3, "only {most} of five turned round");
}

/// [r15-freight] (photo 2026-11-20 F2: lorries drawn inside one another)
/// A lorry takes its own length on the road: a queue of semis stands
/// nose to tail, not cab through trailer, while cars keep a car's length.
#[test]
fn a_queue_of_lorries_keeps_their_own_lengths() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::ZERO).unwrap().0;
    let lane = lane_of(&t, seg, Vec2::X, 0);
    let len = t.net.lanes[lane as usize].length;
    // A stopped car at the far end; semis come up behind it one by one.
    let stop = t.spawn_car(CitizenId::default(), None, vec![lane], len - 20.0, len - 1.0, 0);
    t.cars[stop].hold = 1.0e6;
    let mut ids = Vec::new();
    for k in 0..4 {
        let id = t.spawn_car(CitizenId::default(), None, vec![lane], 20.0 + k as f32 * 2.0, len - 1.0, 0);
        t.cars[id].model.body = crate::vehicle::BodyType::Semi;
        t.cars[id].model.boxed = crate::vehicle::CHASSIS_40;
        ids.push(id);
        for _ in 0..30 {
            t.step(1.0, 4);
        }
    }
    let semi = crate::vehicle::semi_length(crate::vehicle::CHASSIS_40);
    assert!((t.cars[ids[0]].length() - semi).abs() < 0.01 && t.cars[stop].length() == CAR_LENGTH);
    let mut s: Vec<f32> = ids.iter().map(|&id| t.cars[id].s).collect();
    s.sort_by(|a, b| b.total_cmp(a));
    for p in s.windows(2) {
        assert!(p[0] - p[1] >= semi, "semis {:.1} m apart, each {semi:.1} m long", p[0] - p[1]);
    }
}

/// [r39-cars] (PT31-15, and the fire engines of the sc-vehicles note) So do
/// the rest: rigid trucks, garbage trucks, vans, tow trucks and the units of
/// the emergency services stand in a line as long as they are drawn. With a
/// car's 4.5 m each, a mixer stood 1.5 m into the one ahead.
#[test]
fn every_truck_and_unit_in_a_line_keeps_its_own_length() {
    use crate::services::UnitKind;
    use crate::vehicle::{body_length, BodyType as B};
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::ZERO).unwrap().0;
    let lane = lane_of(&t, seg, Vec2::X, 0);
    let len = t.net.lanes[lane as usize].length;
    let stop = t.spawn_car(CitizenId::default(), None, vec![lane], len - 20.0, len - 1.0, 0);
    t.cars[stop].hold = 1.0e6;
    let line: [(B, Option<UnitKind>, f32); 8] = [
        (B::Mixer, None, body_length(B::Mixer)),
        (B::GarbageTruck, None, body_length(B::GarbageTruck)),
        (B::PanelTruck, None, body_length(B::PanelTruck)),
        (B::Tipper, None, body_length(B::Tipper)),
        (B::HeavyTow, None, body_length(B::HeavyTow)),
        (B::BoxVan, None, body_length(B::BoxVan)),
        (B::Sedan, Some(UnitKind::FireEngine), 10.0),
        (B::Sedan, Some(UnitKind::Ambulance), 6.7),
    ];
    let mut ids = vec![stop];
    for (k, &(body, unit, _)) in line.iter().enumerate() {
        let id = t.spawn_car(CitizenId::default(), None, vec![lane], 20.0 + k as f32 * 2.0, len - 1.0, 0);
        t.cars[id].model.body = body;
        t.cars[id].unit = unit;
        ids.push(id);
        for _ in 0..40 {
            t.step(1.0, 4);
        }
    }
    for _ in 0..200 {
        t.step(1.0, 4);
    }
    for (k, p) in ids.windows(2).enumerate().skip(1) {
        let (body, unit, long) = line[k - 1];
        let gap = t.cars[p[0]].s - long - t.cars[p[1]].s;
        assert!((0.5..8.0).contains(&gap), "{gap:.1} m clear behind {body:?} {unit:?}, {long} m long");
    }
}

/// [r19-jams] A car at the kerb beside a queue that never moves (Harvey's
/// day-81 save: 10-17 h on Monsoon Drive) pulls out the other way after
/// `KERB_TURN_AFTER`, across the street, and drives on from there.
#[test]
fn a_car_the_queue_never_lets_out_turns_round() {
    // A block: two streets east-west, two north-south.
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-200.0, 100.0), Vec2::new(200.0, 100.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-100.0, -100.0), Vec2::new(-100.0, 200.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(100.0, -100.0), Vec2::new(100.0, 200.0)], 1, 1);
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let seg = roads.nearest_street(Vec2::new(0.0, 0.0)).unwrap().0;
    let east = lane_of(&t, seg, Vec2::X, 0);
    let west = lane_of(&t, seg, -Vec2::X, 0);
    let goal = lane_of(&t, roads.nearest_street(Vec2::new(0.0, 100.0)).unwrap().0, Vec2::X, 0);
    let len = t.net.lanes[east as usize].length;
    // A queue packed nose to tail that stands for good, the length of the
    // street (no gap behind to slide into).
    let mut s = CAR_LENGTH + 1.0;
    while s < len - 1.0 {
        let b = t.spawn_car(CitizenId::default(), None, vec![east], s, len - 0.5, 0);
        t.cars[b].hold = 1.0e6;
        s += CAR_LENGTH + 2.0;
    }
    let goal_s = t.net.lanes[goal as usize].length * 0.5;
    let (route, _, _) = t.net.route_lanes(east, len * 0.5, goal, goal_s).expect("a way round the block");
    let car = t.spawn_car(CitizenId::default(), None, route, len * 0.5, goal_s, 0);
    assert!(t.cars[car].entering, "no room: it waits at the kerb");
    let mut turned = false;
    for _ in 0..((stuck::rung_after(stuck::StuckRole::Vehicle, Rung::KerbTurn).0 + 40.0) / 4.0) as usize {
        t.step(4.0, 4);
        if t.cars[car].route[0] == west {
            turned = true;
            break;
        }
    }
    assert!(turned, "it turned round, out into the lane the other way");
    let c = &t.cars[car];
    assert!(c.pos.distance(t.net.lanes[west as usize].point_at(c.s).0) < LANE_WIDTH, "across the street, by the lane the other way");
    assert_eq!(*c.route.last().unwrap(), goal, "still bound where it was going");
    for _ in 0..10 {
        t.step(4.0, 4);
    }
    assert!(!t.cars[car].entering, "and pulled out into the empty lane");
}
