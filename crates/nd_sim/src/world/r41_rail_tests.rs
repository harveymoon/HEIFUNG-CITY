//! [r41-rail] Double track: the main line has a track each way, trains run
//! both ways on it at once, riders go back the way they came, level
//! crossings span both tracks, and an older save's single track is doubled
//! in place when it loads.

use super::r4_rail_tests::{dump_trains, spur_yard_town, spur_yard_town_tracks, through_itself, trains_overlap, trunk_station};
use super::*;
use crate::rail::{TrainKind, TRUNK_Y};
use crate::world::test_util::tick;

/// The test town's trunk with a station at each end of the town, by it.
fn trunk_town() -> (World, BuildingId, BuildingId) {
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 1_000_000.0;
    let a = w.place_rail_facility(RailFacility::Station, Vec2::new(-400.0, TRUNK_Y + 18.0)).expect("a station by the trunk");
    let b = w.place_rail_facility(RailFacility::Station, Vec2::new(500.0, TRUNK_Y + 18.0)).expect("another station by the trunk");
    tick(&mut w, 2);
    (w, a, b)
}

/// The trunk's pieces, and how many tracks each has.
fn trunk_tracks(w: &World) -> Vec<u8> {
    w.roads.segments.iter().filter(|s| s.alive && s.is_rail()).filter(|s| w.on_trunk(w.roads.node(s.a).pos) && w.on_trunk(w.roads.node(s.b).pos)).map(|s| s.tracks()).collect()
}

/// A new city's main line is double, and a train each way runs on its own
/// track: 2 m off the line's center, on opposite sides (4 m apart), with
/// the westbound train's stops in the order it reaches them.
#[test]
fn the_main_line_is_double_and_each_way_has_its_own_track() {
    let (mut w, a, b) = trunk_town();
    let tracks = trunk_tracks(&w);
    assert!(!tracks.is_empty() && tracks.iter().all(|&t| t == 2), "every trunk piece is double: {tracks:?}");
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], false));
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], true));
    let ids: Vec<_> = w.rail.trains.keys().collect();
    let side = |id| {
        let t = &w.rail.trains[id];
        // Away from the stations.
        let ys: Vec<f32> = (0..(t.total() / 10.0) as usize).map(|k| rail::point_along(&t.poly, k as f32 * 10.0).0).filter(|p| p.x > 0.0 && p.x < 200.0).map(|p| p.y - TRUNK_Y).collect();
        assert!(!ys.is_empty());
        for y in &ys {
            assert!((y.abs() - rail::TRACK_OFFSET).abs() < 0.3, "{:?} train {id:?} runs {y:.2} m off the centre", t.westbound);
        }
        ys[0].signum()
    };
    let (e, wb) = if w.rail.trains[ids[0]].westbound { (ids[1], ids[0]) } else { (ids[0], ids[1]) };
    assert_ne!(side(e), side(wb), "the two ways run on opposite tracks");
    let west = &w.rail.trains[wb];
    assert_eq!(west.stops.iter().map(|s| s.0).collect::<Vec<_>>(), vec![b, a], "westbound: the east station first");
    assert!(west.stops.windows(2).all(|p| p[0].1 < p[1].1));
    // Both run through town and leave without meeting.
    for _ in 0..2000 {
        tick(&mut w, 1);
        if let (Some(x), Some(y)) = (w.rail.trains.get(e), w.rail.trains.get(wb)) {
            assert!(trains_overlap(x, y).is_none(), "the two trains meet\n{}", dump_trains(&w));
        }
        if w.rail.trains.is_empty() {
            break;
        }
    }
    assert!(w.rail.trains.is_empty(), "both left town\n{}", dump_trains(&w));
}

/// [r41-rail] (plan F1) Up to sixteen trains at once (six before: a train
/// each way per departure needs twice the room), and the timetable fills
/// it with trains both ways.
#[test]
fn more_than_six_trains_run_at_once_both_ways() {
    assert_eq!(rail::MAX_TRAINS, 16);
    let (mut w, a, b) = trunk_town();
    let mut added = 0;
    for k in 0..10 {
        added += w.spawn_train_way(TrainKind::Passenger, &[a, b], k % 2 == 1) as usize;
        tick(&mut w, 2);
    }
    assert_eq!(added, 10);
    assert!(w.rail.trains.len() > 6, "{} trains out at once", w.rail.trains.len());
    // The timetable: a day's departures run both ways, never more than
    // MAX_TRAINS at once.
    w.rail.trains.clear();
    let (mut east, mut west, mut most) = (0usize, 0usize, 0usize);
    let mut seen: Vec<rail::TrainId> = Vec::new();
    for _ in 0..1440 {
        tick(&mut w, 1);
        most = most.max(w.rail.trains.len());
        assert!(w.rail.trains.len() <= rail::MAX_TRAINS);
        for (id, t) in &w.rail.trains {
            if !seen.contains(&id) {
                seen.push(id);
                if t.westbound { west += 1 } else { east += 1 }
            }
        }
        let all: Vec<_> = w.rail.trains.iter().collect();
        for (i, (x, tx)) in all.iter().enumerate() {
            for (y, ty) in &all[i + 1..] {
                assert!(trains_overlap(tx, ty).is_none(), "trains {x:?} and {y:?} meet\n{}", dump_trains(&w));
            }
        }
    }
    assert!(east >= 5 && west >= 5 && east.abs_diff(west) <= 1, "a day's passenger trains each way: east {east} west {west}");
    eprintln!("a day: {east} east, {west} west, at most {most} out at once");
}

/// [r41-rail] A level crossing over the double line closes across both
/// tracks: its band (walkers and the stop lines kept off) is a track's
/// spacing wider than over a single track.
#[test]
fn a_level_crossing_over_the_double_line_spans_both_tracks() {
    let (mut w, _, _) = trunk_town();
    w.add_road(&[Vec2::new(150.0, TRUNK_Y - 120.0), Vec2::new(150.0, TRUNK_Y + 120.0)], 1, 1);
    w.add_rail(&[Vec2::new(-1100.0, TRUNK_Y + 300.0), Vec2::new(-700.0, TRUNK_Y + 300.0)]);
    w.add_road(&[Vec2::new(-900.0, TRUNK_Y + 200.0), Vec2::new(-900.0, TRUNK_Y + 400.0)], 1, 1);
    let band = |w: &World, p: Vec2, what: &str| {
        let c = (0..w.roads.nodes.len()).map(|i| crate::roads::NodeId(i as u32)).filter(|&n| w.roads.node(n).pos.distance(p) < 10.0).find_map(|n| crate::level_crossing::at(&w.roads, n));
        c.unwrap_or_else(|| panic!("a level crossing over the {what} track")).band
    };
    let (double, single) = (band(&w, Vec2::new(150.0, TRUNK_Y), "double"), band(&w, Vec2::new(-900.0, TRUNK_Y + 300.0), "single"));
    assert!((single - crate::level_crossing::WALK_BAND).abs() < 0.01, "single track: {single}");
    assert!(double >= single + 0.9, "double track {double} against single {single}");
}

/// [r41-rail] An older save's single-track main line is doubled in place
/// when it loads (migration 29): the same buildings and lots, its stations
/// still on the railway, and trains both ways on it after.
#[test]
fn an_old_saves_single_main_line_is_doubled_in_place_on_load() {
    let (mut w, a, b) = trunk_town();
    w.add_road(&[Vec2::new(150.0, TRUNK_Y - 120.0), Vec2::new(150.0, TRUNK_Y + 120.0)], 1, 1);
    make_trunk_single(&mut w);
    let (buildings, lots) = (w.buildings.len(), w.lots.values().filter(|l| l.usable()).count());
    let ron = w.to_ron().unwrap();
    let mut lines: Vec<String> = ron.lines().map(String::from).collect();
    let ver = lines.iter().position(|l| l.trim_start().starts_with("version: ")).unwrap();
    lines[ver] = "    version: 28,".into();
    let mut old = World::from_ron(&lines.join("\n")).expect("a round-40 save loads");
    assert!(old.load_report.as_ref().unwrap().migrations.contains(&"main line doubled in place"), "{:?}", old.load_report);
    tick(&mut old, 1);
    let tracks = trunk_tracks(&old);
    assert!(!tracks.is_empty() && tracks.iter().all(|&t| t == 2), "doubled: {tracks:?}");
    assert_eq!(old.buildings.len(), buildings, "no building lost");
    assert_eq!(old.lots.values().filter(|l| l.usable()).count(), lots, "no lot lost");
    for s in [a, b] {
        let l = old.buildings[s].rail.as_ref().unwrap();
        assert!(l.rail_connected && l.double, "station still on the (double) railway: {l:?}");
    }
    assert!(old.level_crossings.list.is_empty() || old.level_crossings.list.iter().all(|c| c.band > crate::level_crossing::WALK_BAND + 0.9));
    assert!(old.spawn_train_way(TrainKind::Passenger, &[a, b], true), "a westbound train runs on it");
    // (review) Laid again from the plan, it stays double: the drawings
    // were doubled with the pieces.
    old.relay_roads_after_load();
    let tracks = trunk_tracks(&old);
    assert!(!tracks.is_empty() && tracks.iter().all(|&t| t == 2), "double after a relay: {tracks:?}");
}

/// [r41-rail] Freight trains from the east to a yard on a spur off the
/// near side of the double line, the spur facing either way: they cross
/// over from their own (far) track to the switch and back, holding the
/// crossover alone, while passenger trains run past both ways. Nobody runs
/// into anybody or through itself, the freight calls at the yard, and
/// every freight train leaves town.
#[test]
fn westbound_freight_crosses_over_to_a_spur_yard_and_back() {
    for east in [true, false] {
        let (mut w, yard) = spur_yard_town(east);
        let station = trunk_station(&mut w);
        let mut freight = Vec::new();
        let mut called = false;
        for minute in 0..720u32 {
            if minute % 120 == 0 && minute < 480 {
                w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 200.0, price: 10.0 }, since: minute as u64 });
                assert!(w.spawn_train_way(TrainKind::Freight, &[yard], true), "east {east}: a westbound freight train");
                freight.extend(w.rail.trains.iter().filter(|(_, t)| t.kind == TrainKind::Freight).map(|(id, _)| id).filter(|id| !freight.contains(id)).collect::<Vec<_>>());
            } else if minute % 30 == 0 && minute < 480 {
                w.spawn_train_way(TrainKind::Passenger, &[station], minute % 60 == 0);
            }
            tick(&mut w, 1);
            called |= freight.iter().any(|id| w.rail.trains.get(*id).is_some_and(|t| t.dwelling_at() == Some(yard)));
            let all: Vec<_> = w.rail.trains.iter().collect();
            for (i, (a, ta)) in all.iter().enumerate() {
                if let Some(pair) = through_itself(ta) {
                    panic!("east {east}: {a:?} runs through itself {pair:?} at minute {minute}");
                }
                for (b, tb) in &all[i + 1..] {
                    if let Some(hit) = trains_overlap(ta, tb) {
                        panic!("east {east}: {a:?} and {b:?} run into each other {hit:?} at minute {minute}\n{}", dump_trains(&w));
                    }
                }
            }
        }
        assert!(freight.len() >= 4 && called, "east {east}: {} freight trains, called at the yard {called}", freight.len());
        // (The timetable's own trains keep coming.)
        assert!(freight.iter().all(|id| !w.rail.trains.contains_key(*id)), "east {east}: every freight train left town\n{}", dump_trains(&w));
    }
}

/// The trunk relaid single (an old save's one track, or the tool's "Single
/// track" laid over the main line).
fn make_trunk_single(w: &mut World) {
    let ids: Vec<GestureId> = w.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Rail, .. })).map(|(id, _)| *id).collect();
    for id in &ids {
        if let Some(Gesture::Road { lanes_fwd, lanes_bwd, .. }) = w.master.gestures.get_mut(id) {
            (*lanes_fwd, *lanes_bwd) = (0, 0);
        }
    }
    w.relay_roads_after_load();
    w.refresh_rail_links();
    tick(w, 2);
    assert!(trunk_tracks(w).iter().all(|&t| t == 1), "single");
}

fn single_trunk_town() -> (World, BuildingId, BuildingId) {
    let (mut w, a, b) = trunk_town();
    make_trunk_single(&mut w);
    (w, a, b)
}

/// [r41-rail] (review blocker) A main line that is single track runs its
/// trains one way only: a westbound train is not sent onto it (it would
/// meet an eastbound one head on and both would stand for good: the
/// reviewer's repro froze 12 trains), and a day of the timetable's trains
/// all get through town and leave.
#[test]
fn a_single_track_main_line_never_freezes_trains_coming_both_ways() {
    let (mut w, a, b) = single_trunk_town();
    assert!(!w.spawn_train_way(TrainKind::Passenger, &[a, b], true), "no westbound train onto the single main line");
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], false), "eastbound trains still run");
    w.rail.trains.clear();
    let mut seen: Vec<rail::TrainId> = Vec::new();
    for minute in 0..900u32 {
        tick(&mut w, 1);
        for (id, t) in &w.rail.trains {
            assert!(!t.westbound, "a westbound train on the single main line");
            if !seen.contains(&id) {
                seen.push(id);
            }
        }
        let all: Vec<_> = w.rail.trains.iter().collect();
        for (i, (x, tx)) in all.iter().enumerate() {
            for (y, ty) in &all[i + 1..] {
                assert!(trains_overlap(tx, ty).is_none(), "trains {x:?} and {y:?} meet at minute {minute}\n{}", dump_trains(&w));
            }
        }
    }
    assert!(seen.len() >= 5, "{} trains ran", seen.len());
    // Every train but the last couple to set off has left town.
    let out = seen.iter().filter(|id| w.rail.trains.contains_key(**id)).count();
    assert!(out <= 2, "{out} trains still out\n{}", dump_trains(&w));
}

/// [r41-rail] (review) MAX_TRAINS is a cap: a passenger departure (a train
/// each way) and a freight train falling due in the same minute with one
/// place left send one train, not three.
#[test]
fn max_trains_holds_when_a_departure_each_way_and_freight_fall_due_at_once() {
    let (mut w, yard) = spur_yard_town(true);
    let station = trunk_station(&mut w);
    tick(&mut w, 1);
    w.rail.trains.clear();
    for k in 0..rail::MAX_TRAINS - 1 {
        assert!(w.spawn_train_way(TrainKind::Passenger, &[station], k % 2 == 1));
    }
    w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 200.0, price: 10.0 }, since: 0 });
    w.rail.last_passenger_tick = 0;
    w.rail.last_freight_tick = 0;
    w.clock.tick += rail::FREIGHT_HEADWAY * 3;
    let minute = w.clock.minute_of_day() as u32;
    assert!(rail::Rail::in_service(minute), "in service at {minute}");
    assert!(w.freight_due());
    w.step_rail();
    assert!(w.rail.trains.len() <= rail::MAX_TRAINS, "{} trains out, the cap is {}", w.rail.trains.len(), rail::MAX_TRAINS);
}

/// [r41-rail] (review) When the freight train due from one end cannot be
/// sent (its route refused), the one from the other end goes instead, and
/// the service keeps its trains a day.
#[test]
fn freight_falls_back_to_the_other_way_when_one_way_is_refused() {
    let (mut w, yard) = spur_yard_town(true);
    make_trunk_single(&mut w);
    assert!(w.buildings[yard].rail.as_ref().unwrap().works(), "the yard works: {:?}", w.buildings[yard].rail);
    let mut sent = 0;
    for _ in 0..6 {
        w.rail.trains.clear();
        w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 100.0, price: 10.0 }, since: w.clock.tick });
        // Westbound is due (every other train), and refused on the single line.
        w.rail.stats.freight_trains_today = 1;
        w.rail.last_freight_tick = w.clock.tick;
        w.clock.tick += rail::FREIGHT_HEADWAY * 3;
        w.step_rail();
        sent += w.rail.trains.values().filter(|t| t.kind == TrainKind::Freight).count();
    }
    assert_eq!(sent, 6, "a freight train every time one fell due");
}

/// [r41-rail] (review) A double-track branch (the tool's default) to a
/// dead-end yard, the branch facing either way: freight trains both ways
/// with passenger trains on the trunk. A claim on the way to the branch
/// that lies short of its hold point must be granted (`reserve_shunts`'
/// `sh.to < h`): without it 4 freight trains never left. The yard beside
/// the double branch works.
#[test]
fn freight_both_ways_on_a_double_branch_to_a_dead_end_yard_all_leave() {
    for east in [true, false] {
        let (mut w, yard) = spur_yard_town_tracks(east, 2);
        let station = trunk_station(&mut w);
        let mut freight = Vec::new();
        let mut met = None;
        for minute in 0..720u32 {
            if minute % 60 == 0 && minute < 480 {
                w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 200.0, price: 10.0 }, since: minute as u64 });
                if w.spawn_train_way(TrainKind::Freight, &[yard], (minute / 60) % 2 == 1) {
                    freight.extend(w.rail.trains.iter().filter(|(_, t)| t.kind == TrainKind::Freight).map(|(id, _)| id).filter(|id| !freight.contains(id)).collect::<Vec<_>>());
                }
            } else if minute % 30 == 0 && minute < 480 {
                w.spawn_train_way(TrainKind::Passenger, &[station], minute % 120 == 30);
            }
            tick(&mut w, 1);
            let all: Vec<_> = w.rail.trains.iter().collect();
            for (i, (a, ta)) in all.iter().enumerate() {
                if met.is_none() {
                    if let Some(p) = through_itself(ta) {
                        met = Some(format!("{a:?} through itself {p:?} at {minute}"));
                    }
                }
                for (b, tb) in &all[i + 1..] {
                    if met.is_none() {
                        if let Some(hit) = trains_overlap(ta, tb) {
                            met = Some(format!("{a:?} {b:?} meet {hit:?} at {minute} at {:?}\n{}", ta.vehicle_pose(hit.0 as usize).0, dump_trains(&w)));
                        }
                    }
                }
            }
        }
        let left = freight.iter().filter(|id| w.rail.trains.contains_key(**id)).count();
        assert!(freight.len() >= 6, "east {east}: {} freight trains", freight.len());
        assert!(met.is_none() && left == 0, "east {east}: met {met:?}, freight still out {left}\n{}", dump_trains(&w));
    }
}

/// [r41-rail] (review) A station on the double line with no room for a
/// platform across it: trains from the far track cross over to its one
/// platform and back (the crossovers drawn either side,
/// `RailLink::crossovers`), so riders board either way at a platform.
/// Trains each way run all day and never meet, and all leave town.
#[test]
fn trains_from_the_far_track_cross_over_to_a_one_platform_station() {
    let (mut w, a, b) = trunk_town();
    let link = w.buildings.get_mut(a).unwrap().rail.as_mut().unwrap();
    link.far_platform = false;
    let (mid, reach, xs) = link.crossovers().expect("crossovers at a one-platform station");
    let platform = (link.platform[0] + link.platform[1]) * 0.5;
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], true));
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], false));
    for (_, t) in &w.rail.trains {
        // Along the platform it runs on the near track (the platform's side).
        let (s, _) = rail::project_on_poly(&t.poly, mid).unwrap();
        for k in -5..=5 {
            let p = rail::point_along(&t.poly, s + k as f32 * 10.0).0;
            let near = (p - mid).dot((platform - mid).normalize());
            assert!((near - rail::TRACK_OFFSET).abs() < 0.3, "westbound {}: {near:.2} m toward the platform", t.westbound);
        }
        // And on its own track again beyond the crossovers.
        let p = rail::point_along(&t.poly, s - reach - rail::TRACK_BLEND - 30.0).0;
        let own = (p - mid).dot((platform - mid).normalize());
        assert!((own.abs() - rail::TRACK_OFFSET).abs() < 0.3);
        // The westbound train runs over the drawn crossovers.
        if t.westbound {
            for x in xs {
                for q in [x[0], x[1], x[0].lerp(x[1], 0.5)] {
                    assert!(rail::project_on_poly(&t.poly, q).is_some_and(|(_, d)| d < 0.5), "the train runs over the crossover at {q:?}");
                }
            }
        }
    }
    w.rail.trains.clear();
    let mut called = [false, false];
    let mut seen: Vec<rail::TrainId> = Vec::new();
    for minute in 0..1000u32 {
        tick(&mut w, 1);
        for (id, t) in &w.rail.trains {
            if !seen.contains(&id) {
                seen.push(id);
            }
            if t.dwelling_at() == Some(a) {
                called[t.westbound as usize] = true;
            }
        }
        let all: Vec<_> = w.rail.trains.iter().collect();
        for (i, (x, tx)) in all.iter().enumerate() {
            assert!(through_itself(tx).is_none());
            for (y, ty) in &all[i + 1..] {
                assert!(trains_overlap(tx, ty).is_none(), "trains {x:?} and {y:?} meet at minute {minute}\n{}", dump_trains(&w));
            }
        }
    }
    assert!(called[0] && called[1], "trains each way called: {called:?}");
    let out = seen.iter().filter(|id| w.rail.trains.contains_key(**id)).count();
    assert!(seen.len() >= 10 && out <= 2, "{} trains, {out} still out\n{}", seen.len(), dump_trains(&w));
}

/// [r41-rail] (review) A train waiting at its branch's hold point stands
/// clear of a level crossing: on island_d108 a freight train held there
/// across one kept it shut 339 s.
#[test]
fn a_train_held_for_its_branch_stands_clear_of_a_level_crossing() {
    let (mut w, yard) = spur_yard_town(true);
    w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 300.0, price: 10.0 }, since: 0 });
    assert!(w.spawn_train(TrainKind::Freight, &[yard]));
    let t = w.rail.trains.values().next().unwrap().clone();
    let h = t.hold_point().expect("a hold point");
    // A street across the line under the middle of the train standing there.
    let p = rail::point_along(&t.poly, h - t.length() * 0.5).0;
    w.add_road(&[Vec2::new(p.x, TRUNK_Y - 150.0), Vec2::new(p.x, TRUNK_Y + 150.0)], 1, 1);
    tick(&mut w, 2);
    assert!(!w.level_crossings.list.is_empty(), "a level crossing");
    w.rail.trains.clear();
    w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 300.0, price: 10.0 }, since: 0 });
    assert!(w.spawn_train(TrainKind::Freight, &[yard]));
    let t = w.rail.trains.values().next().unwrap();
    let h = t.hold_point().unwrap();
    for r in w.crossings_on(t) {
        assert!(r.s_out < h - t.length() || r.s_in > h, "held at {h:.0} ({:.0}..{h:.0}) over the crossing {:.0}..{:.0}", h - t.length(), r.s_in, r.s_out);
    }
}
