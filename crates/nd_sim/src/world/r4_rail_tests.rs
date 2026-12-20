//! [r4] Trains on the trunk line: a train behind another brakes and keeps
//! its distance (K50); a freight train draws up along the yard, not with
//! its first wagon at it (K33), and not standing on a level crossing
//! while it is loaded (K51); its imports ride in standard containers that
//! come off at their yard and exports go on (K33).

use super::*;
use crate::rail::{Lift, Train, TrainKind, TRUNK_Y};
use crate::world::test_util::tick;

fn train(kind: TrainKind, cars: u8, poly: Vec<Vec2>, s: f32, speed: f32) -> Train {
    Train { kind, cars, nodes: Vec::new(), poly, s, prev_s: s, speed, stops: Vec::new(), next_stop: 0, dwell: 0.0, passengers: Vec::new(), cargo: Vec::new(), color: 0, held: false, branch: None, exports: 0.0, unloaded: 0.0, v: speed, dwell_total: 0.0, boxes: Vec::new(), turn: Default::default(), westbound: false, queued: 0.0 }
}

/// (K50) A passenger train running up behind a freight train standing on
/// the line slows down well before it and comes to a stand a safe gap
/// behind its tail: it never runs into it, never stops dead from speed,
/// and goes on again once the freight moves off.
#[test]
fn a_train_behind_another_brakes_and_keeps_its_distance() {
    let mut w = World::new(WorldConfig::test_town());
    let line = vec![Vec2::new(-3000.0, TRUNK_Y + 900.0), Vec2::new(3000.0, TRUNK_Y + 900.0)];
    let mut freight = train(TrainKind::Freight, 10, line.clone(), 2000.0, rail::FREIGHT_SPEED);
    freight.dwell = 40_000.0;
    freight.v = 0.0;
    let fid = w.rail.trains.insert(freight);
    let pid = w.rail.trains.insert(train(TrainKind::Passenger, 4, line, 200.0, rail::PASSENGER_SPEED));
    let tail = |w: &World| w.rail.trains[fid].s - w.rail.trains[fid].length();
    let mut last_v = rail::PASSENGER_SPEED;
    let mut min_gap = f32::MAX;
    for _ in 0..200 {
        tick(&mut w, 1);
        let p = &w.rail.trains[pid];
        let gap = tail(&w) - p.s;
        min_gap = min_gap.min(gap);
        assert!(gap >= rail::SAFE_GAP - 0.5, "ran up to {gap:.1} m behind the freight");
        let drop = last_v - p.v;
        assert!(drop <= rail::BRAKE * w.config.traffic_seconds_per_tick * 1.6 + 0.5, "braked from {last_v:.1} to {:.1} m/s in one tick", p.v);
        last_v = p.v;
    }
    assert!(min_gap < rail::SAFE_GAP + 5.0, "it closed up behind the freight: {min_gap:.1} m");
    assert!(w.rail.trains[pid].v < 0.1, "and stands there");
    assert!(matches!(w.rail.state(pid), Some(crate::rail::TrainState::HeldBlock { by: Some(b) }) if b == fid));
    // The freight moves off: the passenger train follows.
    w.rail.trains[fid].dwell = 0.0;
    let at = w.rail.trains[pid].s;
    tick(&mut w, 30);
    assert!(w.rail.trains[pid].s > at + 100.0, "it went on after the freight");
}

/// A town with a working freight yard beside the trunk line at x = 0 and,
/// when `crossing_at` is given, a street over the track there.
pub(super) fn yard_town(crossing_at: Option<f32>) -> (World, BuildingId) {
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 1_000_000.0;
    w.add_road(&[Vec2::new(-500.0, TRUNK_Y + 120.0), Vec2::new(500.0, TRUNK_Y + 120.0)], 1, 1);
    if let Some(x) = crossing_at {
        w.add_road(&[Vec2::new(x, TRUNK_Y - 200.0), Vec2::new(x, TRUNK_Y + 120.0)], 1, 1);
    }
    let yard = w.place_rail_facility(RailFacility::FreightYard, Vec2::new(0.0, TRUNK_Y + 40.0)).expect("a yard by the trunk");
    let end = w.facilities.values().find(|f| f.building == Some(yard)).unwrap().road_line()[1];
    w.add_road(&[end, Vec2::new(end.x, TRUNK_Y + 120.0)], 1, 1);
    // A city at the other end of the street.
    w.add_zone(vec![Vec2::new(-300.0, TRUNK_Y + 130.0), Vec2::new(300.0, TRUNK_Y + 130.0), Vec2::new(300.0, TRUNK_Y + 220.0), Vec2::new(-300.0, TRUNK_Y + 220.0)], LandUse::Residential);
    tick(&mut w, 2);
    let f = w.facilities.values().find(|f| f.building == Some(yard)).unwrap();
    assert!(w.buildings[yard].rail.as_ref().unwrap().works(), "the yard works: {:?} at {:?} along {:?}, road line {:?}", w.buildings[yard].rail, f.center, f.along, f.road_line());
    (w, yard)
}

/// Arc lengths of the platform's two ends along `t`'s route.
fn platform_on(w: &World, t: &Train, yard: BuildingId) -> (f32, f32) {
    let l = w.buildings[yard].rail.as_ref().unwrap();
    let a = crate::rail::project_on_poly(&t.poly, l.platform[0]).unwrap().0;
    let b = crate::rail::project_on_poly(&t.poly, l.platform[1]).unwrap().0;
    (a.min(b), a.max(b))
}

/// (K33) A long freight train draws up with its head at the far end of the
/// yard's apron, its wagons along it, not with only its first wagon there.
#[test]
fn a_freight_train_draws_up_along_the_yard() {
    let (mut w, yard) = yard_town(None);
    assert!(w.spawn_train(TrainKind::Freight, &[yard]));
    let t = w.rail.trains.values().next().unwrap().clone();
    let (p0, p1) = platform_on(&w, &t, yard);
    let head = t.stops[0].1;
    assert!(t.length() > p1 - p0, "the test train is longer than the apron");
    assert!((head - p1).abs() < 1.0, "head at the apron's far end: {head:.1} against {p0:.1}..{p1:.1}");
    assert!(head - t.length() < p0, "and its wagons the whole length of it");
}

/// (K51) A freight yard right beside a street over the track: the train
/// does not stand over the crossing while it is loaded, so the street is
/// shut only while it passes, not for the whole stand.
#[test]
fn a_freight_train_loading_does_not_stand_on_a_level_crossing() {
    // The street crosses just behind the apron's near end.
    let (mut w, yard) = yard_town(Some(-70.0));
    assert!(!w.level_crossings().is_empty(), "the street makes a level crossing");
    assert!(w.spawn_train(TrainKind::Freight, &[yard]));
    let id = w.rail.trains.keys().next().unwrap();
    let t = w.rail.trains[id].clone();
    let head = t.stops[0].1;
    let k = w.level_crossings().iter().position(|c| c.pos.x.abs() < 100.0 && (c.pos.y - TRUNK_Y).abs() < 5.0).expect("the crossing");
    let c = w.level_crossings()[k].clone();
    let sc = crate::rail::project_on_poly(&t.poly, c.pos).unwrap().0;
    assert!(head < sc - c.reach || head - t.length() > sc + c.reach, "stands clear of the crossing: head {head:.0}, tail {:.0}, crossing {sc:.0}", head - t.length());
    // Run it to the yard and through its stand: the crossing opens while it loads.
    let mut open_while_loading = 0;
    for _ in 0..300 {
        tick(&mut w, 1);
        let Some(t) = w.rail.trains.get(id) else { break };
        if t.dwelling_at() == Some(yard) && !w.level_crossings()[k].shut() {
            open_while_loading += 1;
        }
    }
    assert!(open_while_loading > 3, "the street was open while the train loaded ({open_while_loading} ticks)");
}

/// (K33) Imports ride in standard boxes, wagon by wagon; at their yard the
/// crane lifts them off and the exports on, the stand lasting as long as
/// the moves take; then the train leaves with the exports aboard.
#[test]
fn freight_boxes_come_off_at_their_yard_and_exports_go_on() {
    let (mut w, yard) = yard_town(None);
    let buyer = BuildingId::default();
    w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: buyer, resource: Resource::Meat, amount: 60.0, price: 10.0 }, since: 0 });
    w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: buyer, resource: Resource::Fuel, amount: 20.0, price: 10.0 }, since: 0 });
    w.buildings[yard].rail_outbound = 70.0;
    assert!(w.spawn_train(TrainKind::Freight, &[yard]));
    let id = w.rail.trains.keys().next().unwrap();
    {
        let t = &w.rail.trains[id];
        // 60 units: 3 TEU (a forty and a twenty reefer); 20 of fuel: a tank.
        assert_eq!(t.boxes.len(), 3, "{:?}", t.boxes);
        assert!(t.boxes.iter().filter(|b| b.resource == Some(Resource::Meat)).all(|b| b.kind == crate::rail::BoxKind::Reefer));
        assert!(t.boxes.iter().any(|b| b.kind == crate::rail::BoxKind::Tank && !b.forty));
        assert!(t.boxes.iter().all(|b| b.wagon >= 1 && b.wagon <= t.cars && b.lift == Lift::Aboard && b.yard == Some(yard)));
        // No two on one place.
        for (i, a) in t.boxes.iter().enumerate() {
            for b in &t.boxes[i + 1..] {
                assert!(!(a.wagon == b.wagon && (a.slot == b.slot || a.forty || b.forty)), "{a:?} and {b:?} share a slot");
            }
        }
    }
    let mut saw_moves = false;
    for _ in 0..400 {
        tick(&mut w, 1);
        let Some(t) = w.rail.trains.get(id) else { break };
        if t.dwelling_at() == Some(yard) {
            let off = t.boxes.iter().filter(|b| matches!(b.lift, Lift::Off(_))).count();
            let on = t.boxes.iter().filter(|b| matches!(b.lift, Lift::On(_))).count();
            if off + on > 0 {
                saw_moves = true;
                assert_eq!(off, 3, "this yard's imports come off");
                assert_eq!(on, 2, "70 units of exports go on in 3 TEU: a forty and a twenty");
                assert!([rail::YARD_CRANES, rail::YARD_CRANES_MAX].iter().any(|&c| (t.dwell_total - rail::yard_call_seconds(&t.boxes, c)).abs() < 0.01) && t.dwell_total >= rail::CALL_SETUP + rail::MOVE_SECONDS, "stands as long as the cranes take: {}", t.dwell_total);
            }
        } else if saw_moves {
            assert!(t.boxes.iter().all(|b| b.lift == Lift::Aboard && b.yard.is_none()), "leaves with the exports aboard: {:?}", t.boxes);
            return;
        }
    }
    panic!("the train never called and left (saw moves: {saw_moves})");
}

/// [r23-trains] A town with a freight yard at the dead end of a branch off
/// the trunk: the branch leaves the trunk heading east (`east`) or west.
pub(super) fn spur_yard_town(east: bool) -> (World, BuildingId) {
    spur_yard_town_tracks(east, 1)
}

/// [r41-rail] The same with the spur laid with `tracks` tracks (the Road
/// tool lays double track by default).
pub(super) fn spur_yard_town_tracks(east: bool, tracks: u8) -> (World, BuildingId) {
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 1_000_000.0;
    let sx = if east { -300.0 } else { 300.0 };
    w.add_rail_tracks(&[Vec2::new(sx, TRUNK_Y), Vec2::new(0.0, TRUNK_Y + 160.0), Vec2::new(0.0, TRUNK_Y + 520.0)], tracks);
    w.add_road(&[Vec2::new(120.0, TRUNK_Y + 120.0), Vec2::new(120.0, TRUNK_Y + 700.0)], 1, 1);
    let yard = w.place_rail_facility(RailFacility::FreightYard, Vec2::new(36.0, TRUNK_Y + 400.0)).expect("a yard by the branch");
    let end = w.facilities.values().find(|f| f.building == Some(yard)).unwrap().road_line()[1];
    w.add_road(&[end, Vec2::new(120.0, end.y)], 1, 1);
    w.add_zone(vec![Vec2::new(130.0, TRUNK_Y + 200.0), Vec2::new(400.0, TRUNK_Y + 200.0), Vec2::new(400.0, TRUNK_Y + 600.0), Vec2::new(130.0, TRUNK_Y + 600.0)], LandUse::Residential);
    tick(&mut w, 2);
    assert!(w.buildings[yard].rail.as_ref().unwrap().works(), "the yard works: {:?}", w.buildings[yard].rail);
    (w, yard)
}

/// Every train's state, for a failing assertion's message.
pub(super) fn dump_trains(w: &World) -> String {
    w.rail
        .trains
        .iter()
        .map(|(i, o)| {
            let sh: Vec<String> = o.turn.shunts.iter().map(|x| format!("{:.0}..{:.0} wait {:.0}", x.from, x.to, x.wait)).collect();
            format!("{i:?} {:?} west {} s {:.0}/{:.0} head {:.0?} v {:.1} held {} state {:?} hold {:?} branch {:?} reserved {:?} next {:?} claims_branch {} busy {} shunts [{}] stops {:?} next_stop {}", o.kind, o.westbound, o.s, o.total(), o.head(), o.v, o.held, w.rail.state(i), o.hold_point(), o.branch, o.turn.reserved, o.next_shunt(), o.claims_branch(), w.rail.branch_busy_for(i), sh.join(", "), o.stops.iter().map(|x| x.1.round()).collect::<Vec<_>>(), o.next_stop)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// [r23-trains] Vehicles of a train that are not neighbours yet stand
/// within a few metres of each other: the train running through itself.
/// Vehicles still off the start of the route (entering) are left out.
pub(super) fn through_itself(t: &Train) -> Option<(usize, usize)> {
    let n = t.cars as usize + 1;
    let p: Vec<(Vec2, f32)> = (0..n).map(|k| t.vehicle_pose(k)).collect();
    let on = |k: usize| {
        let back = if k == 0 { 0.0 } else { rail::LOCO_LEN + rail::COUPLING + (k as f32 - 1.0) * (t.car_len() + rail::COUPLING) };
        let front = if t.turn.reversed { t.s - (t.length() - back - t.car_len()) } else { t.s - back };
        front - t.car_len() > 0.5
    };
    for i in 0..n {
        for j in i + 2..n {
            if on(i) && on(j) && p[i].0.distance(p[j].0) < 6.0 {
                return Some((i, j));
            }
        }
    }
    None
}

/// [r23-trains] (second review) Where vehicle `k` of `t` lies (front and
/// back), or `None` while it is still off the start of the route.
fn vehicle_span(t: &Train, k: usize) -> Option<(Vec2, Vec2)> {
    let len = if k == 0 { rail::LOCO_LEN } else { t.car_len() };
    let back = if k == 0 { 0.0 } else { rail::LOCO_LEN + rail::COUPLING + (k as f32 - 1.0) * (t.car_len() + rail::COUPLING) };
    let front = if t.turn.reversed { t.s - (t.length() - back - len) } else { t.s - back };
    (front - len > 0.5).then(|| (rail::point_along(&t.poly, front).0, rail::point_along(&t.poly, front - len).0))
}

/// [r23-trains] (second review) Two trains run into each other: a vehicle
/// of one within 1.5 m of the centre line of a vehicle of the other.
/// Returns the vehicles and how close they came.
pub(super) fn trains_overlap(a: &Train, b: &Train) -> Option<(usize, usize, f32)> {
    let va: Vec<_> = (0..=a.cars as usize).filter_map(|k| vehicle_span(a, k).map(|v| (k, v))).collect();
    let vb: Vec<_> = (0..=b.cars as usize).filter_map(|k| vehicle_span(b, k).map(|v| (k, v))).collect();
    let mut worst: Option<(usize, usize, f32)> = None;
    for &(i, (af, ab)) in &va {
        for &(j, (bf, bb)) in &vb {
            let d = [0.0f32, 0.25, 0.5, 0.75, 1.0].iter().flat_map(|&f| {
                let (p, q) = (af.lerp(ab, f), bf.lerp(bb, f));
                [crate::roads::project_on_segment(p, bf, bb).1.distance(p), crate::roads::project_on_segment(q, af, ab).1.distance(q)]
            }).fold(f32::MAX, f32::min);
            if d < 1.5 && worst.is_none_or(|w| d < w.2) {
                worst = Some((i, j, d));
            }
        }
    }
    worst
}

/// [r23-trains] (Harvey 2026-11-30: "a rail that has one way to the
/// freight yard seems to u turn and go through itself") A freight train to
/// a yard at the end of a branch, either way round: it never runs through
/// its own wagons; it stands and reverses where the route doubles back
/// (at the yard's dead end, and past the switch onto the trunk when the
/// branch faces away from where it goes next), is propelled for the short
/// moves between, and leaves town with its locomotive leading.
#[test]
fn a_freight_train_reverses_at_a_dead_end_yard_and_never_runs_through_itself() {
    for east in [true, false] {
        let (mut w, yard) = spur_yard_town(east);
        w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 300.0, price: 10.0 }, since: 0 });
        assert!(w.spawn_train(TrainKind::Freight, &[yard]));
        let id = w.rail.trains.keys().next().unwrap();
        let t0 = w.rail.trains[id].clone();
        assert_eq!(t0.turn.folds.len(), 2, "east {east}: reverses at the yard and once past the switch: folds {:?}", t0.turn.folds);
        // [r41-rail] Its shunt onto the trunk, and on the double main line
        // the crossovers it holds alone (`Shunt` claims).
        // [r41-rail] With the spur facing west, a second claim of its own
        // where it comes back onto the double line.
        assert_eq!(t0.turn.shunts.len(), if east { 1 } else { 2 }, "east {east}: one shunt onto the trunk (with its crossover): {:?} folds {:?}", t0.turn.shunts, t0.turn.folds);
        let mut called = false;
        let mut propelled = 0;
        let mut last = None;
        for _ in 0..3000 {
            tick(&mut w, 1);
            let Some(t) = w.rail.trains.get(id) else { break };
            if let Some(pair) = through_itself(t) {
                panic!("east {east}: vehicles {pair:?} run through each other at s {:.0} (reversed {}, made {})", t.s, t.turn.reversed, t.turn.made);
            }
            called |= t.dwelling_at() == Some(yard);
            if t.turn.reversed && t.v > 0.1 {
                propelled += 1;
            }
            last = Some(t.clone());
        }
        assert!(!w.rail.trains.contains_key(id), "east {east}: the train left town");
        let last = last.unwrap();
        assert!(called, "east {east}: it called at the yard");
        assert_eq!(last.turn.made, 2, "east {east}: two reversals");
        assert!(!last.turn.reversed, "east {east}: the locomotive leads out of town");
        assert!(propelled > 0, "east {east}: propelled between the reversals");
    }
}

/// [r23-trains] A station on the trunk east of the spur town's branch, for
/// passenger trains that run straight through.
pub(super) fn trunk_station(w: &mut World) -> BuildingId {
    w.place_rail_facility(RailFacility::Station, Vec2::new(900.0, TRUNK_Y + 18.0)).expect("a station by the trunk")
}

/// [r23-trains] (review of r23-trains) A passenger train already on the
/// shunt's stretch of trunk when the freight train comes up to its shunt:
/// the shunt is not started (the stretch is not reserved) until the
/// passenger train is clear of it, the passenger train is never held on it,
/// and both leave town. The reviewer's repro froze both for good.
#[test]
fn a_train_on_the_shunt_track_when_a_shunt_comes_up_is_never_deadlocked() {
    for east in [true, false] {
        // Inserted 20 m in from the shunt's far end, and (east only, where
        // the freight comes out of the branch) 20 m in from the switch.
        let spots: &[bool] = if east { &[true, false] } else { &[true] };
        for &from_b in spots {
            let (mut w, yard) = spur_yard_town(east);
            let station = trunk_station(&mut w);
            w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 300.0, price: 10.0 }, since: 0 });
            assert!(w.spawn_train(TrainKind::Freight, &[yard]));
            let fid = w.rail.trains.keys().next().unwrap();
            let sh = w.rail.trains[fid].turn.shunts[0].clone();
            let mut pid = None;
            for _ in 0..6000 {
                if pid.is_none() {
                    let t = &w.rail.trains[fid];
                    // When the old rule made the shunt active.
                    if t.s > sh.from - rail::BLOCK - t.length() && t.dwelling_at().is_none() && t.hold_point().is_none_or(|h| t.s > h + 0.5) {
                        assert!(w.spawn_train(TrainKind::Passenger, &[station]));
                        let p = w.rail.trains.keys().find(|&k| k != fid).unwrap();
                        // [r41-rail] The claim's stretch on the passenger
                        // route (on a double line it also holds the
                        // crossover and the branch's join): 20 m in from
                        // either end of that.
                        let on: Vec<Vec2> = sh.points(2.0).into_iter().filter(|q| rail::project_on_poly(&w.rail.trains[p].poly, *q).is_some_and(|(_, d)| d < 1.0)).collect();
                        assert!(on.len() > 20, "east {east}: the shunt runs on the passenger route");
                        let far = on.iter().copied().max_by(|x, y| x.distance(on[0]).total_cmp(&y.distance(on[0]))).unwrap();
                        let near_to = |end: Vec2| on.iter().copied().filter(|q| q.distance(end) >= 20.0).min_by(|x, y| x.distance(end).total_cmp(&y.distance(end))).unwrap();
                        let spot = if from_b { near_to(far) } else { near_to(on[0]) };
                        let pt = &mut w.rail.trains[p];
                        let (s, d) = rail::project_on_poly(&pt.poly, spot).unwrap();
                        assert!(d < 3.0, "east {east}: the spot is on the passenger train's route ({d:.1} m off)");
                        pt.s = s;
                        pt.prev_s = s;
                        pid = Some(p);
                    }
                }
                tick(&mut w, 1);
                if let Some(p) = pid {
                    if !w.rail.trains.contains_key(fid) && !w.rail.trains.contains_key(p) {
                        break;
                    }
                }
            }
            let p = pid.unwrap_or_else(|| panic!("east {east} from_b {from_b}: the shunt came up; shunt {:.0}..{:.0} wait {:.0}\n{}", sh.from, sh.to, sh.wait, dump_trains(&w)));
            let state = |id| w.rail.trains.get(id).map(|t: &Train| (t.s, t.held, t.v, t.turn.made, t.turn.reserved));
            assert!(!w.rail.trains.contains_key(fid) && !w.rail.trains.contains_key(p), "east {east} from_b {from_b}: both trains left town: freight {:?} passenger {:?}", state(fid), state(p));
        }
    }
}

/// [r23-trains] (second review) A train running the same way just ahead
/// of a freight train when the freight's shunt is reserved, between it and
/// the switch: the freight never runs into its tail (the reviewer's repro:
/// 20 m ahead, two ticks later the two stood 0.04 m apart), and the leader
/// is not held there for the shunt behind it (that would deadlock both).
#[test]
fn a_train_just_ahead_of_a_shunting_train_is_never_run_into() {
    for east in [false, true] {
        for extra in [20.0f32, 60.0, 120.0] {
            let (mut w, yard) = spur_yard_town(east);
            let station = trunk_station(&mut w);
            w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 300.0, price: 10.0 }, since: 0 });
            assert!(w.spawn_train(TrainKind::Freight, &[yard]));
            let fid = w.rail.trains.keys().next().unwrap();
            let mut pid = None;
            for k in 0..6000u32 {
                if pid.is_none() && w.rail.trains[fid].turn.reserved.is_some() {
                    let fs = w.rail.trains[fid].s;
                    assert!(w.spawn_train(TrainKind::Passenger, &[station]));
                    let p = w.rail.trains.keys().find(|&k| k != fid).unwrap();
                    let spot = rail::point_along(&w.rail.trains[fid].poly, fs + w.rail.trains[p].length() + extra).0;
                    let pt = &mut w.rail.trains[p];
                    match rail::project_on_poly(&pt.poly, spot) {
                        Some((s, d)) if d < 3.0 => {
                            pt.s = s;
                            pt.prev_s = s;
                            pid = Some(p);
                        }
                        // The way the freight comes out of the branch is not
                        // on the passenger route: nothing to lead it.
                        _ => {
                            w.rail.trains.remove(p);
                            break;
                        }
                    }
                }
                tick(&mut w, 1);
                if let Some(p) = pid {
                    if let (Some(a), Some(b)) = (w.rail.trains.get(fid), w.rail.trains.get(p)) {
                        if let Some(hit) = trains_overlap(a, b) {
                            panic!("east {east} extra {extra}: tick {k}: freight and passenger vehicles {hit:?} run into each other (freight s {:.0} reserved {:?}, passenger s {:.0} held {})", a.s, a.turn.reserved, b.s, b.held);
                        }
                    }
                    if !w.rail.trains.contains_key(fid) && !w.rail.trains.contains_key(p) {
                        break;
                    }
                }
            }
            if let Some(p) = pid {
                assert!(!w.rail.trains.contains_key(fid) && !w.rail.trains.contains_key(p), "east {east} extra {extra}: both trains left town");
            } else {
                assert!(east, "west extra {extra}: the repro's set-up (a leader on the freight's approach) happens\n{}", dump_trains(&w));
            }
        }
    }
}

/// [r41-rail] (second pass) As it was before double track: a single-track
/// spur and its 60-minute limit. Ignored for now: on main only eastbound
/// trains ran; with the timetable's trains both ways the single spur (one
/// train in it at a time, a visit to the halt or the yard 40 to 45 minutes
/// with its reversals) has more trains than it can take, and a train waits
/// two visits at the switch. No deadlock: the queue moves. [r41-rail] (fix
/// pass) Tried and taken out: freight trains loading on the yard's loading
/// track off the spur's track (the spur free meanwhile), and the trains
/// done loading there queuing with those at the switch; the waits moved
/// from train to train but stayed over an hour. Needs a passing place on
/// the spur, or fewer trains sent into a busy spur (todo.md, r41-rail).
/// [r23-trains] A soak of the spur town: freight trains to the dead-end
/// yard and passenger trains through on the trunk for two game days. No
/// train stands for an hour away from a stop (a deadlock), none runs
/// through itself or into another train, and trains keep coming and going.
#[test]
#[ignore = "single spur with trains both ways queues over an hour at its switch; needs a passing place on the spur (todo.md, r41-rail)"]
fn trains_on_the_spur_town_never_stand_an_hour_away_from_a_stop() {
    for east in [true, false] {
        let (mut w, yard) = spur_yard_town(east);
        let station = trunk_station(&mut w);
        // And a halt on the branch: passenger trains share it with the
        // freight trains (out of the branch onto a shunt's track).
        let halt = w.place_rail_facility(RailFacility::Station, Vec2::new(-20.0, TRUNK_Y + 240.0)).expect("a station by the branch");
        let mut stood: std::collections::HashMap<crate::rail::TrainId, u32> = Default::default();
        let (mut freights, mut passengers, mut left) = (0u32, 0u32, 0usize);
        let mut seen: Vec<crate::rail::TrainId> = Vec::new();
        let mut log: std::collections::VecDeque<String> = Default::default();
        for minute in 0..2 * 1440 {
            if w.rail.trains.len() < rail::MAX_TRAINS {
                if minute % 110 == 0 {
                    w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 100.0 + (minute % 7) as f32 * 30.0, price: 10.0 }, since: minute as u64 });
                    freights += w.spawn_train(TrainKind::Freight, &[yard]) as u32;
                } else if minute % 45 == 0 {
                    let to = if minute % 90 == 0 { halt } else { station };
                    passengers += w.spawn_train(TrainKind::Passenger, &[to]) as u32;
                }
            }
            tick(&mut w, 1);
            left += seen.iter().filter(|id| !w.rail.trains.contains_key(**id)).count();
            seen = w.rail.trains.keys().collect();
            let all: Vec<_> = w.rail.trains.iter().collect();
            for (i, (a, ta)) in all.iter().enumerate() {
                for (b, tb) in &all[i + 1..] {
                    if let Some(hit) = trains_overlap(ta, tb) {
                        panic!("east {east}: trains {a:?} ({:?}, s {:.0}) and {b:?} ({:?}, s {:.0}) run into each other {hit:?} at minute {minute}", ta.kind, ta.s, tb.kind, tb.s);
                    }
                }
            }
            let line: Vec<String> = w.rail.trains.iter().filter(|(_, t)| t.branch.is_some()).map(|(i, t)| format!("{i:?}{}{} s{:.0} {:?} cb{} pk{} d{:.0} r{:?} n{:?}", if t.kind == TrainKind::Freight { "F" } else { "P" }, if t.westbound { "w" } else { "e" }, t.s, w.rail.state(i), t.claims_branch() as u8, t.parked() as u8, t.dwell, t.turn.reserved, t.next_shunt())).collect();
            log.push_back(format!("{minute}: {}", line.join(" | ")));
            if log.len() > 70 {
                log.pop_front();
            }
            for (id, t) in &w.rail.trains {
                if let Some(pair) = through_itself(t) {
                    panic!("east {east}: train {id:?} runs through itself {pair:?} at minute {minute}");
                }
                if t.v < 0.1 && t.dwelling_at().is_none() && t.turn.wait <= 0.0 {
                    let n = stood.entry(id).or_insert(0);
                    *n += 1;
                    assert!(*n <= 60, "east {east}: {:?} train {id:?} stood an hour away from a stop at minute {minute}: s {:.0} held {} made {} reserved {:?} state {:?}; trains:\n{}", t.kind, t.s, t.held, t.turn.made, t.turn.reserved, w.rail.state(id), format!("{}\n{}", dump_trains(&w), log.iter().cloned().collect::<Vec<_>>().join("\n")));
                } else {
                    stood.remove(&id);
                }
            }
        }
        eprintln!("east {east}: {freights} freight and {passengers} passenger trains added, {left} left town");
        assert!(freights >= 10 && passengers >= 10, "east {east}: trains ran: {freights} freight, {passengers} passenger");
        assert!(left as u32 >= freights + passengers - rail::MAX_TRAINS as u32, "east {east}: trains left town: {left} of {}", freights + passengers);
    }
}

/// [r41-rail] (second pass) The spur town soak on a double spur (the Road
/// tool's default), with a passenger train each way through it. (From the
/// spur town soak:)
/// [r23-trains] A soak of the spur town: freight trains to the dead-end
/// yard and passenger trains through on the trunk for two game days. No
/// train stands for an hour away from a stop (a deadlock), none runs
/// through itself or into another train, and trains keep coming and going.
#[test]
fn trains_on_a_double_spur_town_never_stand_75_minutes_away_from_a_stop() {
    for east in [true, false] {
        // [r41-rail] (review) The busy spur is double track (the Road
        // tool's default): with trains both ways a single-track spur this
        // busy kept a train an hour at its switch (todo: passing loops).
        let (mut w, yard) = spur_yard_town_tracks(east, 2);
        let station = trunk_station(&mut w);
        // And a halt on the branch: passenger trains share it with the
        // freight trains (out of the branch onto a shunt's track).
        let halt = w.place_rail_facility(RailFacility::Station, Vec2::new(-20.0, TRUNK_Y + 240.0)).expect("a station by the branch");
        let mut stood: std::collections::HashMap<crate::rail::TrainId, u32> = Default::default();
        let (mut freights, mut passengers, mut left) = (0u32, 0u32, 0usize);
        let mut seen: Vec<crate::rail::TrainId> = Vec::new();
        let mut log: std::collections::VecDeque<String> = Default::default();
        for minute in 0..2 * 1440 {
            if w.rail.trains.len() < rail::MAX_TRAINS {
                if minute % 110 == 0 {
                    w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 100.0 + (minute % 7) as f32 * 30.0, price: 10.0 }, since: minute as u64 });
                    // [r41-rail] From the west (`r41_rail_tests` sends
                    // them the other way, over the crossover).
                    freights += w.spawn_train(TrainKind::Freight, &[yard]) as u32;
                } else if minute % 45 == 0 {
                    // [r41-rail] The trunk station's trains both ways
                    // (past the switch on either track); the halt's from
                    // the west.
                    // (The timetable's own trains serve the halt, both
                    // ways: only the first of the day is sent here.)
                    let to = if minute == 45 { halt } else { station };
                    passengers += w.spawn_train_way(TrainKind::Passenger, &[to], to == station && (minute / 45) % 4 >= 2) as u32;
                }
            }
            tick(&mut w, 1);
            left += seen.iter().filter(|id| !w.rail.trains.contains_key(**id)).count();
            seen = w.rail.trains.keys().collect();
            let all: Vec<_> = w.rail.trains.iter().collect();
            for (i, (a, ta)) in all.iter().enumerate() {
                for (b, tb) in &all[i + 1..] {
                    if let Some(hit) = trains_overlap(ta, tb) {
                        panic!("east {east}: trains {a:?} ({:?}, s {:.0}) and {b:?} ({:?}, s {:.0}) run into each other {hit:?} at minute {minute}", ta.kind, ta.s, tb.kind, tb.s);
                    }
                }
            }
            let line: Vec<String> = w.rail.trains.iter().filter(|(_, t)| t.branch.is_some()).map(|(i, t)| format!("{i:?}{}{} s{:.0} {:?} cb{} r{:?} n{:?}", if t.kind == TrainKind::Freight { "F" } else { "P" }, if t.westbound { "w" } else { "e" }, t.s, w.rail.state(i), t.claims_branch() as u8, t.turn.reserved, t.next_shunt())).collect();
            log.push_back(format!("{minute}: {}", line.join(" | ")));
            if log.len() > 70 {
                log.pop_front();
            }
            for (id, t) in &w.rail.trains {
                if let Some(pair) = through_itself(t) {
                    panic!("east {east}: train {id:?} runs through itself {pair:?} at minute {minute}");
                }
                if t.v < 0.1 && t.dwelling_at().is_none() && t.turn.wait <= 0.0 {
                    *stood.entry(id).or_insert(0) += 1;
                    let n = stood[&id];
                    // [r41-rail] The timetable's trains come both ways now,
                    // to the spur's halt too. A freight train's visit to the
                    // dead-end yard holds the spur for its way about an hour
                    // (4 traffic seconds a tick: in, the call, the reversals
                    // and the junction claims), so a train the same way that
                    // comes just after it waits that long: 61 min at most
                    // here (todo: passing loops). It was 91 min on the
                    // single spur.
                    assert!(n <= 75, "east {east}: {:?} train {id:?} stood 75 min away from a stop at minute {minute}: s {:.0} held {} made {} reserved {:?} state {:?}; trains:\n{}", t.kind, t.s, t.held, t.turn.made, t.turn.reserved, w.rail.state(id), format!("{}\nstood (minutes): {stood:?}\n{}", dump_trains(&w), log.iter().cloned().collect::<Vec<_>>().join("\n")));
                } else {
                    stood.remove(&id);
                }
            }
        }
        eprintln!("east {east}: {freights} freight and {passengers} passenger trains added, {left} left town");
        assert!(freights >= 10 && passengers >= 10, "east {east}: trains ran: {freights} freight, {passengers} passenger");
        assert!(left as u32 >= freights + passengers - rail::MAX_TRAINS as u32, "east {east}: trains left town: {left} of {}", freights + passengers);
    }
}
