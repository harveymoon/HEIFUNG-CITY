//! [rail-crossing] Level crossings: the arms come down before a train and
//! go up after it, vehicles wait at the stop line and go on after, small
//! streets get lights only, it all runs the same twice, and saves load.

use super::*;
use crate::level_crossing::{CrossingGuard, CrossingPhase, LevelCrossings};
use crate::rail::{Train, TrainKind, TRUNK_Y};
use crate::traffic::{CarId, LaneKind, Wait};
use crate::world::test_util::tick;

/// A plain town with a street of `fwd`+`bwd` lanes over the trunk line at
/// x = 0, and the crossing it makes.
fn town(fwd: u8, bwd: u8) -> (World, usize) {
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 1_000_000.0;
    w.add_road(&[Vec2::new(0.0, TRUNK_Y - 300.0), Vec2::new(0.0, TRUNK_Y + 300.0)], fwd, bwd);
    tick(&mut w, 1);
    let k = w.level_crossings().iter().position(|c| c.pos.distance(Vec2::new(0.0, TRUNK_Y)) < 8.0).expect("a level crossing where the street meets the trunk line");
    (w, k)
}

/// A passenger train running east along the track through crossing `k`,
/// its head `before` metres short of the crossing's centre.
fn send_train(w: &mut World, k: usize, before: f32) -> crate::rail::TrainId {
    let c = &w.level_crossings()[k];
    let d = if c.rail_dir.x >= 0.0 { c.rail_dir } else { -c.rail_dir };
    let poly = vec![c.pos - d * 1500.0, c.pos + d * 1500.0];
    let s = 1500.0 - before;
    w.rail.trains.insert(Train { kind: TrainKind::Passenger, cars: 3, nodes: Vec::new(), poly, s, prev_s: s, speed: rail::PASSENGER_SPEED, stops: Vec::new(), next_stop: 0, dwell: 0.0, passengers: Vec::new(), cargo: Vec::new(), color: 0, held: false, branch: None, exports: 0.0, unloaded: 0.0, v: rail::PASSENGER_SPEED, dwell_total: 0.0, boxes: Vec::new(), turn: Default::default(), westbound: false, queued: 0.0 })
}

/// A car driving north over the crossing from `south` metres south of it.
fn send_car(w: &mut World, south: f32) -> CarId {
    let from = Vec2::new(0.0, TRUNK_Y - south);
    let to = Vec2::new(0.0, TRUNK_Y + 250.0);
    let (fs, _, fq) = w.roads.nearest_where(from, |s| s.is_street()).unwrap();
    let (ts, _, tq) = w.roads.nearest_where(to, |s| s.is_street()).unwrap();
    let (route, s0, s1) = w.traffic.net.find_route(fs, fq, ts, tq).expect("a route over the crossing");
    w.traffic.spawn_car(CitizenId::default(), None, route, s0, s1, 0)
}

/// The crossing's box: its connector lanes.
fn box_lanes(w: &World, k: usize) -> Vec<u32> {
    let node = w.level_crossings()[k].node;
    w.traffic.net.lanes.iter().enumerate().filter(|(_, l)| matches!(l.kind, LaneKind::Connector { node: n, .. } if n == node)).map(|(i, _)| i as u32).collect()
}

/// Where the train's head and tail are against the crossing's box, along
/// the track: (head past the near edge, tail past the far edge).
fn train_at(w: &World, id: crate::rail::TrainId, k: usize) -> Option<(bool, bool)> {
    let t = w.rail.trains.get(id)?;
    let c = &w.level_crossings()[k];
    let (s, _) = crate::rail::project_on_poly(&t.poly, c.pos)?;
    Some((t.s >= s - c.reach, t.s - t.length() > s + c.reach))
}

#[test]
fn a_wide_street_gets_barriers_and_a_two_lane_one_lights_only() {
    let (w, k) = town(2, 2);
    let c = &w.level_crossings()[k];
    assert_eq!(c.guard, CrossingGuard::Barriers, "2+2 lanes: half-barriers");
    assert_eq!(c.arms.len(), 2);
    assert!(c.arms.iter().all(|a| a.lanes_in == 2 && a.stop > crate::roads::RAIL_HALF_WIDTH + 2.0), "{:?}", c.arms);
    let (w, k) = town(1, 1);
    assert_eq!(w.level_crossings()[k].guard, CrossingGuard::Lights, "1+1 lanes: lights and the bell, no barrier");
    assert!(!w.level_crossings()[k].guard.has_arms());
    let (w, k) = town(2, 1);
    assert_eq!(w.level_crossings()[k].guard, CrossingGuard::Barriers, "three lanes in all is more than two");
}

#[test]
fn the_lanes_stop_short_of_the_track() {
    let (w, k) = town(2, 2);
    let c = w.level_crossings()[k].clone();
    // Every lane arriving at the crossing ends at its stop line, clear of
    // the track's bed.
    for l in &w.traffic.net.lanes {
        if let LaneKind::Road { .. } = l.kind {
            if l.end_node == c.node {
                let from_track = (l.end() - c.pos).dot(Vec2::new(-c.rail_dir.y, c.rail_dir.x)).abs();
                assert!(from_track > crate::roads::RAIL_HALF_WIDTH + 2.5, "lane ends {from_track:.1} m from the track centre");
            }
        }
    }
}

#[test]
fn barriers_come_down_before_the_train_and_go_up_after_it_clears() {
    let (mut w, k) = town(2, 2);
    let train = send_train(&mut w, k, 900.0);
    let mut log = Vec::new();
    let mut was_over = false;
    let mut cleared_tick = None;
    for _ in 0..40 {
        tick(&mut w, 1);
        let c = &w.level_crossings()[k];
        let at = train_at(&w, train, k);
        log.push((c.phase, c.arm, at));
        if let Some((head_in, tail_out)) = at {
            if head_in && !tail_out {
                was_over = true;
                assert_eq!(c.phase, CrossingPhase::Closed, "the train is on the crossing only with the arms down: {log:?}");
                assert_eq!(c.arm, 1.0);
            }
            if tail_out && cleared_tick.is_none() {
                cleared_tick = Some(w.clock.tick);
            }
        }
        if cleared_tick.is_some_and(|t| w.clock.tick > t + 3) {
            break;
        }
    }
    assert!(was_over, "the train went over: {log:?}");
    let c = &w.level_crossings()[k];
    assert_eq!(c.phase, CrossingPhase::Open, "up again once the train has gone: {log:?}");
    assert_eq!(c.arm, 0.0);
    assert!(log.iter().any(|x| x.0 == CrossingPhase::Warning || x.0 == CrossingPhase::Lowering), "lights first, then the arms: {log:?}");
    assert_eq!(c.trains_total, 1);
    assert_eq!(c.closures, 1);
    assert_eq!(c.trains_held, 0, "the arms were down in time: the train never waited");
    assert!(c.trains_last_hour(w.clock.tick) == 1);
}

/// One run of a car meeting a train at the crossing: per tick, the phase,
/// the car's position and why it waits. Panics if the car is ever in the
/// box while the train is over it.
fn car_meets_train() -> (Vec<(CrossingPhase, Option<(Vec2, Wait)>)>, World, usize) {
    let (mut w, k) = town(2, 2);
    let boxed = box_lanes(&w, k);
    let car = send_car(&mut w, 200.0);
    let train = send_train(&mut w, k, 420.0);
    let mut log = Vec::new();
    for _ in 0..30 {
        tick(&mut w, 1);
        let c = &w.level_crossings()[k];
        let over = train_at(&w, train, k).is_some_and(|(i, o)| i && !o);
        let car_now = w.traffic.cars.get(car).map(|x| (x.pos, x.wait));
        if over {
            for &l in &boxed {
                assert!(w.traffic.net.lanes[l as usize].cars.is_empty(), "no vehicle on the crossing with the train over it");
            }
        }
        log.push((c.phase, car_now));
    }
    (log, w, k)
}

#[test]
fn cars_stop_at_the_line_wait_for_the_train_and_go_on_after() {
    let (log, w, k) = car_meets_train();
    let waited = log.iter().any(|(_, c)| c.is_some_and(|(_, why)| why == Wait::RailCrossing));
    assert!(waited, "the car stopped for the crossing: {log:?}");
    // Stopped south of the track, short of the stop line.
    let stop = w.level_crossings()[k].arms.iter().map(|a| a.stop).fold(0.0, f32::max);
    for (_, c) in &log {
        if let Some((p, Wait::RailCrossing)) = c {
            assert!(p.y < TRUNK_Y - crate::roads::RAIL_HALF_WIDTH - 1.0, "waits clear of the track ({:.1} m from it, stop line at {stop:.1})", TRUNK_Y - p.y);
        }
    }
    // And went on over once the crossing opened.
    let crossed = log.iter().any(|(ph, c)| *ph == CrossingPhase::Open && c.is_none_or(|(p, _)| p.y > TRUNK_Y + 10.0));
    assert!(crossed, "drove on over after the train: {log:?}");
    let c = &w.level_crossings()[k];
    assert!(c.vehicles_held >= 1 && c.average_wait() > 0.0, "counted: {} held, {:.1} s average", c.vehicles_held, c.average_wait());
}

#[test]
fn level_crossings_are_deterministic() {
    let (a, wa, _) = car_meets_train();
    let (b, wb, _) = car_meets_train();
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    assert_eq!(wa.clock.tick, wb.clock.tick);
}

#[test]
fn walkers_wait_at_a_closed_crossing() {
    let (mut w, k) = town(1, 1);
    let train = send_train(&mut w, k, 300.0);
    tick(&mut w, 1);
    assert!(w.level_crossings()[k].shut(), "lights on");
    let c = w.level_crossings()[k].clone();
    let n = Vec2::new(-c.rail_dir.y, c.rail_dir.x);
    // Walking over the track along the pavement: stopped at the band.
    let a = c.pos - n * 10.0 + c.rail_dir * (c.arms[0].half_width + 1.5);
    let b = c.pos + n * 10.0 + c.rail_dir * (c.arms[0].half_width + 1.5);
    let (_, stop) = w.rail_stop(a, b).expect("stopped short of the track");
    assert!((stop - c.pos).dot(n).abs() >= crate::level_crossing::WALK_BAND, "at the edge of the band");
    // One already on it walks off.
    assert!(w.rail_stop(c.pos - n * 0.5, b).is_none());
    let _ = train;
}

#[test]
fn the_crossing_state_round_trips_and_old_saves_load() {
    let (mut w, k) = town(2, 2);
    send_train(&mut w, k, 300.0);
    tick(&mut w, 2);
    assert!(w.level_crossings()[k].shut());
    // (Its barriers stand where the roads have them from the start, wherever the save says.)
    let line = std::mem::take(&mut w.level_crossings.list[k].arms[0].line);
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    w.level_crossings.list[k].arms[0].line = line;
    assert!(line != Vec2::ZERO && back.level_crossings()[k].arms[0].line == line, "{line}: {}", back.level_crossings()[k].arms[0].line);
    assert_eq!(back.level_crossings.list.len(), w.level_crossings.list.len());
    assert_eq!(back.level_crossings.list[k].phase, w.level_crossings.list[k].phase);
    assert_eq!(back.level_crossings.list[k].closures, 1);
    // A save from before level crossings, or with a crossing missing
    // fields, loads with the defaults.
    let old: LevelCrossings = ron::from_str("()").unwrap();
    assert!(old.list.is_empty());
    let partial: LevelCrossings = ron::from_str("(list: [(phase: Closed, closures: 3)])").unwrap();
    assert_eq!(partial.list[0].phase, CrossingPhase::Closed);
    assert_eq!(partial.list[0].arm, 0.0);
    // The train is saved too: the crossing goes on as it would have.
    let mut back = back;
    assert_eq!(back.rail.trains.len(), w.rail.trains.len());
    for _ in 0..12 {
        tick(&mut w, 1);
        tick(&mut back, 1);
        assert_eq!(back.level_crossings()[k].phase, w.level_crossings()[k].phase);
    }
}

/// [r40-crossing] (BH40-1) A town with a street of 1+1 lanes over the trunk
/// line at x = 0 and a cross street `north` metres north of the track, so
/// the lane past the crossing is short; the crossing and the junction's node.
fn town_with_junction(north: f32) -> (World, usize, crate::roads::NodeId) {
    let (mut w, k) = town(1, 1);
    w.add_road(&[Vec2::new(-200.0, TRUNK_Y + north), Vec2::new(200.0, TRUNK_Y + north)], 1, 1);
    tick(&mut w, 1);
    let k = w.level_crossings().iter().position(|c| c.pos.distance(Vec2::new(0.0, TRUNK_Y)) < 8.0).unwrap_or(k);
    let j = (0..w.roads.nodes.len()).map(|i| crate::roads::NodeId(i as u32)).find(|&n| w.roads.street_degree(n) >= 3 && w.roads.node(n).pos.distance(Vec2::new(0.0, TRUNK_Y + north)) < 3.0).expect("the junction north of the crossing");
    (w, k, j)
}

/// The lane past the crossing for traffic heading north: its length.
fn exit_past(w: &World, k: usize) -> f32 {
    let node = w.level_crossings()[k].node;
    let net = &w.traffic.net;
    let conn = net.lanes.iter().find(|l| matches!(l.kind, LaneKind::Connector { node: n, .. } if n == node) && l.end().y > l.points[0].y).expect("a northbound connector");
    net.lanes[conn.next[0] as usize].length
}

/// [r40-crossing] (BH40-1) A long vehicle never stands on the track: with a
/// short lane past the crossing and the junction beyond it closed, a lorry
/// waits short of the crossing, not on it; once the junction opens it goes
/// on over. Before, it drove on (the exit lane was empty), stopped with its
/// nose at the junction and its body over the track.
#[test]
fn a_lorry_waits_short_of_a_crossing_with_no_room_past_it() {
    // The lorry of BH40-1: a 7.6 m panel truck.
    let len = crate::vehicle::road_length(crate::vehicle::BodyType::PanelTruck, 0);
    // The cross street as close as leaves a lane past the crossing shorter
    // than the lorry.
    let (mut w, k, j) = [12.0, 14.0, 16.0, 18.0, 20.0, 22.0]
        .into_iter()
        .map(town_with_junction)
        .find(|(w, k, _)| (0.5..len - 1.0).contains(&exit_past(w, *k)))
        .expect("a lane past the crossing shorter than the lorry");
    let exit = exit_past(&w, k);
    let car = send_car(&mut w, 150.0);
    w.traffic.cars[car].model = crate::vehicle::VehicleModel::new(crate::vehicle::VehicleClass::Cheap, crate::vehicle::BodyType::PanelTruck);
    assert_eq!(w.traffic.cars[car].length(), len, "lane past the crossing {exit:.1} m");
    w.traffic.set_blocked(j, true);
    let band = crate::roads::RAIL_HALF_WIDTH;
    let mut log = Vec::new();
    // (It starts on the far lane: down to the dead end, round and back.)
    for _ in 0..30 {
        tick(&mut w, 1);
        let c = &w.traffic.cars[car];
        let rear = c.pos - Vec2::from_angle(c.heading) * len;
        log.push((c.pos, c.v, c.wait));
        assert!(rear.y > TRUNK_Y + band || c.pos.y < TRUNK_Y - band, "the lorry stands on the track: nose {:?} rear {rear:?} ({log:?})", c.pos);
    }
    let c = &w.traffic.cars[car];
    assert!(c.v < 0.5 && c.pos.y < TRUNK_Y - band && c.wait == Wait::ExitFull, "waits short of the crossing: {log:?}");
    w.traffic.set_blocked(j, false);
    let moved = (0..6).any(|_| {
        tick(&mut w, 1);
        w.traffic.cars.get(car).is_none_or(|c| c.pos.y > TRUNK_Y + 26.0)
    });
    assert!(moved, "went on over once the junction opened (lane past the crossing {exit:.1} m): {log:?}");
}

/// [r40-crossing] (BH40-1) A vehicle whose nose is just past the crossing
/// with its body back over the track keeps the box from being clear: a
/// train waits for it (it was listed only on the lane its nose is on).
#[test]
fn a_body_hanging_back_over_the_track_is_in_the_box() {
    let (mut w, k) = town(1, 1);
    let car = send_car(&mut w, 150.0);
    w.traffic.cars[car].model = crate::vehicle::VehicleModel::new(crate::vehicle::VehicleClass::Cheap, crate::vehicle::BodyType::PanelTruck);
    let c = w.level_crossings()[k].clone();
    assert!(w.crossing_box_clear(&c), "nothing near the crossing yet");
    // Its nose 2 m into the lane past the crossing.
    let node = c.node;
    let net = &w.traffic.net;
    let conn = net.lanes.iter().position(|l| matches!(l.kind, LaneKind::Connector { node: n, .. } if n == node)).unwrap() as u32;
    let exit = net.lanes[conn as usize].next[0];
    let from = w.traffic.cars[car].route[w.traffic.cars[car].idx];
    w.traffic.net.lanes[from as usize].cars.retain(|&x| x != car);
    w.traffic.net.lanes[exit as usize].cars.push(car);
    let x = &mut w.traffic.cars[car];
    x.route = vec![conn, exit];
    x.idx = 1;
    x.s = 2.0;
    x.v = 0.0;
    assert!(!w.crossing_box_clear(&c), "a 7.6 m lorry 2 m past the crossing is still on it");
    // Its rear past the band, on the end of the connector short of the
    // lane past it: clear of the track.
    let band_out = w.traffic.net.lanes[conn as usize].length * 0.5 + c.band + 0.5;
    w.traffic.cars[car].s = 7.6 - (w.traffic.net.lanes[conn as usize].length - band_out);
    assert!(w.crossing_box_clear(&c), "its rear clear of the track's band: clear");
    w.traffic.cars[car].s = 9.0;
    assert!(w.crossing_box_clear(&c), "all of it past: clear");
}

/// [r40-crossing] (BH40-1) No junction lays its crosswalk on the track of a
/// level crossing just past it: every crosswalk stays out of the band
/// walkers keep off while the crossing is shut (a walker stopped there
/// stood in a lorry's lane). The cross street at 10 to 16 m from the track.
#[test]
fn a_junction_next_to_a_crossing_lays_its_crosswalk_off_the_track() {
    // [r41-rail] The town's main line is double: its band is a meter wider
    // than a single track's, and so is each case.
    let wider = crate::roads::RAIL_CORRIDOR - crate::roads::RAIL_HALF_WIDTH;
    for north in [10.0, 12.0, 14.0, 16.0].map(|d| d + wider) {
        let (w, k, _) = town_with_junction(north);
        let c = &w.level_crossings()[k];
        let band = c.band;
        let n = Vec2::new(-c.rail_dir.y, c.rail_dir.x);
        let mut seen = 0;
        for x in w.walk.crossings.iter().filter(|x| x.kind == crate::walk::CrossingKind::Junction) {
            let (a, b) = (w.walk.nodes[x.a as usize].pos, w.walk.nodes[x.b as usize].pos);
            if a.distance(c.pos) > 30.0 {
                continue;
            }
            seen += 1;
            // Its corners (the line, half its width either side) clear of the band.
            let u = (b - a).normalize_or_zero();
            let side = Vec2::new(-u.y, u.x) * crate::walk::CROSSWALK_HALF;
            let near = [a + side, a - side, b + side, b - side].map(|p| (p - c.pos).dot(n).abs()).into_iter().fold(f32::MAX, f32::min);
            assert!(near >= band, "cross street {north} m off: the crosswalk {a:?}-{b:?} is {near:.1} m from the track, inside the band ({band} m)");
            assert!(c.entry(a, b).is_none() && c.entry(b, a).is_none(), "cross street {north} m off: the crosswalk crosses the band");
        }
        assert!(seen > 0, "the junction's crosswalk across the arm to the crossing");
    }
}

/// [r40-crossing] (BH40-1) The last safety net: a lorry dead on a crossing
/// (it never moves again) with a train waiting. The crossing stands down
/// after `BOX_STUCK_S` and says what stood there; at the next one the lorry,
/// still there, is lifted off; the train goes over and the crossing opens.
/// Before, the train and the closed crossing waited for good.
#[test]
fn a_crossing_whose_box_will_not_clear_is_cleared_in_the_end() {
    use crate::level_crossing::{BOX_STUCK_S, STAND_DOWN_S};
    let (mut w, k) = town(1, 1);
    let car = send_car(&mut w, 150.0);
    w.traffic.cars[car].model = crate::vehicle::VehicleModel::new(crate::vehicle::VehicleClass::Cheap, crate::vehicle::BodyType::PanelTruck);
    // Onto the middle of the crossing's northbound connector, and dead there.
    let node = w.level_crossings()[k].node;
    let net = &w.traffic.net;
    let conn = net.lanes.iter().position(|l| matches!(l.kind, LaneKind::Connector { node: n, .. } if n == node) && l.end().y > l.points[0].y).unwrap() as u32;
    let exit = net.lanes[conn as usize].next[0];
    let half = net.lanes[conn as usize].length * 0.5;
    let from = w.traffic.cars[car].route[w.traffic.cars[car].idx];
    w.traffic.net.lanes[from as usize].cars.retain(|&x| x != car);
    w.traffic.net.lanes[conn as usize].cars.push(car);
    let x = &mut w.traffic.cars[car];
    (x.route, x.idx, x.s, x.v, x.hold) = (vec![conn, exit], 0, half, 0.0, f32::MAX);
    let train = send_train(&mut w, k, 600.0);
    let dt = w.config.traffic_seconds_per_tick;
    let mut said: Vec<String> = Vec::new();
    let (mut went_over, mut open_after) = (false, false);
    let mut longest = 0.0f32;
    for _ in 0..((4.0 * (BOX_STUCK_S + STAND_DOWN_S) / dt) as u32 + 200) {
        tick(&mut w, 1);
        said.extend(w.drain_events().into_iter().filter_map(|e| match e {
            SimEvent::CrossingCleared { text, .. } => Some(text),
            _ => None,
        }));
        let c = &w.level_crossings()[k];
        longest = longest.max(if c.shut() { c.closure_seconds } else { 0.0 });
        went_over |= train_at(&w, train, k).is_some_and(|(i, o)| i && !o);
        if went_over && c.phase == CrossingPhase::Open {
            open_after = true;
            break;
        }
    }
    let c = &w.level_crossings()[k];
    assert!(went_over && open_after, "the train went over and the crossing opened: {said:?}, stand-downs {}, lifted {}", c.stand_downs, c.lifted);
    assert!(c.stand_downs >= 2 && c.lifted == 1, "stood down, then the lorry was lifted off: {said:?}");
    assert!(w.traffic.cars.get(car).is_none(), "the lorry is off the road");
    assert!(said.first().is_some_and(|t| t.contains("level crossing") || t.contains("Level crossing")), "said what stood there: {said:?}");
    assert!(longest <= BOX_STUCK_S + 2.0 * dt, "never shut longer than the safety net allows ({longest:.0} s)");
}
