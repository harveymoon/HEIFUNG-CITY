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
            assert!((y.abs() - rail::TRACK_OFFSET).abs() < 0.3, "{:?} train {id:?} runs {y:.2} m off the center", t.westbound);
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

/// [r42-bridges] And its bridges with it: their decks carry two tracks (they
/// stood as wide as for one), so a piece of the line bulldozed on land is
/// not charged for wider bridges.
#[test]
fn the_doubled_main_lines_bridges_are_as_wide_as_it_is() {
    use crate::landscape::{LandscapeParams, LandscapePreset};
    let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 3), ..WorldConfig::default() });
    make_trunk_single(&mut w);
    let ron = w.to_ron().unwrap();
    let mut lines: Vec<&str> = ron.lines().collect();
    let ver = lines.iter().position(|l| l.trim_start().starts_with("version: ")).unwrap();
    lines[ver] = "    version: 28,";
    let mut old = World::from_ron(&lines.join("\n")).expect("a round-40 save loads");
    let b = old.bridges.spans.iter().find(|b| b.crossing.way == RoadKind::Rail).expect("the main line crosses the river").clone();
    let track = old.roads.segment(b.pieces[0].0);
    assert!(track.lanes_fwd == 1 && (b.crossing.hw - crate::bridges::deck_half(track)).abs() < 0.01, "{} m either side", b.crossing.hw);
    let id = GestureId(b.way.unwrap());
    let len = old.road_length(id).unwrap();
    let at = crate::plan::arc_of(&old.gesture(id).unwrap().road_polyline(), b.crossing.middle);
    let from = if at > len * 0.5 { len * 0.3 } else { len * 0.7 };
    assert_eq!(old.remove_road_piece(id, from, from + 20.0), 2);
    let check = old.active_project_check();
    assert!(check.refusal.is_none() && check.cost.total() < 1.0, "{:?} {:?}", check.refusal, check.cost);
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
        // [r41-rail] (third pass) A single-track spur's yard is served from
        // the west end only (`World::on_single_branch`): no westbound
        // freight train is sent to it. A double spur takes them.
        let (mut w, yard) = spur_yard_town(east);
        w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 200.0, price: 10.0 }, since: 0 });
        assert!(!w.spawn_train_way(TrainKind::Freight, &[yard], true), "east {east}: no westbound freight train into a single spur");
        assert!(w.spawn_train_way(TrainKind::Freight, &[yard], false), "east {east}: an eastbound one");
        let (mut w, yard) = spur_yard_town_tracks(east, 2);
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

/// [r41-rail] (review blocker) A main line that is single track all the
/// way (an old save's one track, or the tool's Single laid over it): the
/// reviewer's repro froze 12 trains coming both ways. [r41-rail] (second
/// pass) Worked both ways now: a train holds the whole single stretch for
/// its way (a westbound one waits at the end of the line, off the map,
/// while an eastbound one holds it), nobody meets head on, both ways run
/// and every train leaves town.
#[test]
fn a_single_track_main_line_never_freezes_trains_coming_both_ways() {
    let (mut w, a, b) = single_trunk_town();
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], true), "a westbound train onto the single main line");
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], false), "and an eastbound one");
    w.rail.trains.clear();
    let (seen, east, west) = run_a_day_checked(&mut w, 900);
    assert!(east >= 4 && west >= 4, "both ways ran: east {east} west {west}");
    // Every train but the last couple to set off has left town.
    let out = seen.iter().filter(|id| w.rail.trains.contains_key(**id)).count();
    assert!(out <= 3, "{out} trains still out\n{}", dump_trains(&w));
}

/// `minutes` of the timetable: no two trains meet, no train stands an
/// hour away from a call. The trains seen, and how many ran each way.
fn run_a_day_checked(w: &mut World, minutes: u32) -> (Vec<rail::TrainId>, usize, usize) {
    let mut seen: Vec<rail::TrainId> = Vec::new();
    let (mut east, mut west) = (0, 0);
    let mut stood: std::collections::HashMap<rail::TrainId, u32> = Default::default();
    for minute in 0..minutes {
        tick(w, 1);
        for (id, t) in &w.rail.trains {
            if !seen.contains(&id) {
                seen.push(id);
                if t.westbound { west += 1 } else { east += 1 }
            }
            if t.v < 0.1 && t.dwelling_at().is_none() && t.turn.wait <= 0.0 && !t.entering() {
                *stood.entry(id).or_insert(0) += 1;
                assert!(stood[&id] <= 60, "{id:?} stood an hour away from a call at minute {minute}\n{}", dump_trains(w));
            } else {
                stood.remove(&id);
            }
        }
        let all: Vec<_> = w.rail.trains.iter().collect();
        for (i, (x, tx)) in all.iter().enumerate() {
            for (y, ty) in &all[i + 1..] {
                assert!(trains_overlap(tx, ty).is_none(), "trains {x:?} and {y:?} meet at minute {minute}\n{}", dump_trains(w));
            }
        }
    }
    (seen, east, west)
}

/// The test town with its trunk laid as `parts` instead: (points, tracks)
/// drawings, in the order and direction given.
fn town_with_trunk(parts: &[(&[Vec2], u8)]) -> World {
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 1_000_000.0;
    let ids: Vec<GestureId> = w.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Rail, .. })).map(|(id, _)| *id).collect();
    for id in ids {
        w.master.gestures.remove(&id);
    }
    w.relay_roads_after_load();
    for (pts, tracks) in parts {
        w.add_rail_tracks(pts, *tracks);
    }
    w
}

/// [r41-rail] (second pass) A main line double at both ends with a single
/// stretch 1.2 km long in the middle (a passing loop at each end of it),
/// and stations on the double track at both ends and on the single stretch.
/// (The stretch is made single where it lies, as an older line's track
/// would be: a single drawing in line with the double one would leave and
/// rejoin it through turnouts, a branch beside it.)
fn single_stretch_town() -> (World, [BuildingId; 3]) {
    let y = TRUNK_Y;
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 1_000_000.0;
    let s = [-1100.0f32, 0.0, 1100.0].map(|x| w.place_rail_facility(RailFacility::Station, Vec2::new(x, y + 18.0)).expect("a station by the line"));
    // Paths over the line at both ends of the stretch: nodes there.
    for x in [-600.0f32, 600.0] {
        w.add_path(&[Vec2::new(x, y - 60.0), Vec2::new(x, y + 60.0)]);
    }
    let roads = &mut *w.roads;
    let mut n = 0;
    for i in 0..roads.segments.len() {
        let sg = &roads.segments[i];
        let (a, b) = (roads.node(sg.a).pos, roads.node(sg.b).pos);
        if sg.alive && sg.is_rail() && a.x.max(b.x) <= 600.5 && a.x.min(b.x) >= -600.5 {
            (roads.segments[i].lanes_fwd, roads.segments[i].lanes_bwd) = (0, 0);
            n += 1;
        }
    }
    assert!(n > 0);
    roads.version += 1;
    w.refresh_rail_links();
    tick(&mut w, 2);
    let tracks = trunk_tracks(&w);
    assert!(tracks.contains(&1) && tracks.contains(&2), "single and double stretches: {tracks:?}");
    (w, s)
}

/// [r41-rail] (second pass) A single stretch between two double sections,
/// a day of the timetable (a train each way every departure, meeting about
/// the single stretch): no train meets another head on or freezes, both
/// ways run and call at every station, and every train leaves town.
#[test]
fn a_single_stretch_between_double_sections_is_worked_both_ways() {
    let (mut w, s) = single_stretch_town();
    w.rail.trains.clear();
    assert!(w.spawn_train_way(TrainKind::Passenger, &s, true), "a westbound train runs over the single stretch");
    let t = w.rail.trains.values().next().unwrap();
    assert_eq!(t.turn.singles.len(), 1, "one single stretch on its way: {:?}", t.turn.singles);
    assert_eq!(t.stops.iter().map(|x| x.0).collect::<Vec<_>>(), vec![s[2], s[1], s[0]], "westbound: every station, east first");
    w.rail.trains.clear();
    // Calls each way at the station on the single stretch.
    let (mut met_at_loop, mut calls) = (0u32, [0u32; 2]);
    let mut seen: Vec<(rail::TrainId, u32)> = Vec::new();
    let mut stood: std::collections::HashMap<rail::TrainId, u32> = Default::default();
    for minute in 0..1440u32 {
        tick(&mut w, 1);
        for (id, t) in &w.rail.trains {
            if !seen.iter().any(|x| x.0 == id) {
                seen.push((id, minute));
            }
            if t.dwelling_at() == Some(s[1]) && t.dwell >= t.dwell_total - w.config.traffic_seconds_per_tick {
                calls[t.westbound as usize] += 1;
            }
            if t.waiting_single() && t.v < 0.1 && t.s > 1.0 {
                met_at_loop += 1;
            }
            if t.v < 0.1 && t.dwelling_at().is_none() && t.turn.wait <= 0.0 && !t.entering() {
                *stood.entry(id).or_insert(0) += 1;
                assert!(stood[&id] <= 60, "{id:?} stood an hour away from a call at minute {minute}\n{}", dump_trains(&w));
            } else {
                stood.remove(&id);
            }
        }
        let all: Vec<_> = w.rail.trains.iter().collect();
        for (i, (x, tx)) in all.iter().enumerate() {
            for (y, ty) in &all[i + 1..] {
                assert!(trains_overlap(tx, ty).is_none(), "trains {x:?} and {y:?} meet at minute {minute}\n{}", dump_trains(&w));
            }
        }
    }
    assert!(calls[0] >= 5 && calls[1] >= 5, "calls at the single stretch's station: east {} west {}", calls[0], calls[1]);
    assert!(met_at_loop > 0, "trains each way met: one waited at a passing loop");
    // Every train that set off more than three hours before the end has
    // left town.
    let out: Vec<_> = seen.iter().filter(|(id, m)| *m < 1440 - 180 && w.rail.trains.contains_key(*id)).collect();
    assert!(out.is_empty(), "{out:?} still out\n{}", dump_trains(&w));
}

/// [r41-rail] (second pass) Riders plan only a ride a train runs: a ride
/// back west is planned while the westbound trains run (`Rail::runs`), and
/// not once none would (it was planned anyway and the rider waited for a
/// train that never came, on a single main line).
#[test]
fn riders_plan_only_rides_a_train_runs() {
    let (mut w, _, a, b, _) = super::tests::rail_city();
    let (pa, pb) = (w.building_entrance(a).unwrap(), w.building_entrance(b).unwrap());
    let ab = |w: &World| w.plan_rail_trip(pa, pb).map(|x| (x.0, x.1));
    let ba = |w: &World| w.plan_rail_trip(pb, pa).map(|x| (x.0, x.1));
    assert!(w.rail.serves(a, b) && w.rail.serves(b, a), "trains run both ways: {:?}", w.rail.runs);
    assert_eq!((ab(&w), ba(&w)), (Some((a, b)), Some((b, a))));
    // No westbound train: the ride east is planned, the ride west is not.
    w.rail.runs[1].clear();
    assert_eq!((ab(&w), ba(&w)), (Some((a, b)), None));
    // Worked out again with the station list.
    w.refresh_facility_cache();
    assert_eq!(ba(&w), Some((b, a)));
}

/// [r41-rail] (second pass) Two double-track drawings that meet head to
/// head (the line extended by drawing towards it): each way keeps its own
/// track across the joint (the side came from each drawing's direction,
/// and a train jumped tracks there with nothing held), on opposite
/// tracks, and both run through town without meeting.
#[test]
fn two_drawings_meeting_head_to_head_keep_each_way_on_its_own_track() {
    let e = crate::landscape::MAP_EDGE;
    let y = TRUNK_Y;
    let mut w = town_with_trunk(&[(&[Vec2::new(-e, y), Vec2::new(0.0, y)], 2), (&[Vec2::new(e, y), Vec2::new(0.0, y)], 2)]);
    let a = w.place_rail_facility(RailFacility::Station, Vec2::new(-700.0, y + 18.0)).expect("a station");
    let b = w.place_rail_facility(RailFacility::Station, Vec2::new(700.0, y + 18.0)).expect("a station");
    tick(&mut w, 2);
    assert!(trunk_tracks(&w).iter().all(|&t| t == 2));
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], false));
    assert!(w.spawn_train_way(TrainKind::Passenger, &[a, b], true));
    // (Where the second drawing meets the first, the line eases through
    // the joint's turnout lead: measured from the line itself.)
    let mut sides = Vec::new();
    for t in w.rail.trains.values() {
        let offs: Vec<(f32, f32)> = (0..(t.total() / 5.0) as usize)
            .map(|k| rail::point_along(&t.poly, k as f32 * 5.0).0)
            .filter(|p| p.x.abs() < 1500.0)
            .filter_map(|p| w.roads.nearest_rail(p).map(|(_, _, q)| (p.x, (p - q).y.signum() * p.distance(q))))
            .collect();
        assert!(offs.len() > 100);
        let side = offs[0].1.signum();
        for (x, v) in &offs {
            assert!((v - side * rail::TRACK_OFFSET).abs() < 0.35, "westbound {}: at x {x:.0} {v:.2} m off the line, on the {side} side before", t.westbound);
        }
        sides.push(side);
    }
    assert_ne!(sides[0], sides[1], "the two ways on opposite tracks");
    let (_, east, west) = run_a_day_checked(&mut w, 300);
    assert!(east >= 1 && west >= 1);
}

/// [r41-rail] (second pass) A station with lots right across the double
/// line (dc2's Clinic Station): no far platform, an island platform
/// between the tracks instead, the near track bent out round it. Trains
/// each way call at it from their own track, each 1.65 m from an edge of
/// it, the island between them: nobody crosses a running track to board.
#[test]
fn a_station_with_no_room_across_the_line_gets_an_island_platform() {
    let (mut w, a, _) = trunk_town();
    // A lot right across the line from it.
    let lot = w.buildings[a].lot;
    let mut across = w.lots[lot].clone();
    let shift = Vec2::new(0.0, -2.0 * (w.lots[lot].center.y - TRUNK_Y));
    for p in across.polygon.iter_mut().chain(across.corners.iter_mut()) {
        *p += shift;
    }
    across.center += shift;
    across.building = None;
    w.lots.insert(across);
    w.refresh_rail_links();
    let l = w.buildings[a].rail.clone().unwrap();
    assert!(l.island() && !l.far_platform, "{l:?}");
    assert_eq!(w.roads.rail_bends.len(), 1, "its near track is bent: {:?}", w.roads.rail_bends);
    let [ia, ib] = l.island_line().unwrap();
    let out = l.out();
    let mid = (ia + ib) * 0.5;
    let line_mid = (l.line_ends()[0] + l.line_ends()[1]) * 0.5;
    // Both ways call there; where each stands, how far across the line.
    let mut across_at: Vec<f32> = Vec::new();
    for west in [false, true] {
        w.rail.trains.clear();
        assert!(w.spawn_train_way(TrainKind::Passenger, &[a], west));
        let t = w.rail.trains.values().next().unwrap();
        let (s, _) = rail::project_on_poly(&t.poly, mid).unwrap();
        let p = rail::point_along(&t.poly, s).0;
        across_at.push((p - line_mid).dot(out));
    }
    let island = (mid - line_mid).dot(out);
    across_at.sort_by(f32::total_cmp);
    let (far, near) = (across_at[0], across_at[1]);
    assert!((far + rail::TRACK_OFFSET).abs() < 0.2, "the far track where it was: {far:.2}");
    assert!((near - rail::TRACK_OFFSET - rail::ISLAND_SHIFT).abs() < 0.2, "the near track bent out: {near:.2}");
    assert!(far < island && island < near, "the island between the trains: {far:.2} {island:.2} {near:.2}");
    for edge in [island - rail::ISLAND_HALF, island + rail::ISLAND_HALF] {
        let gap = (edge - far).abs().min((edge - near).abs());
        assert!((gap - 1.65).abs() < 0.2, "a platform edge 1.65 m from its track: {gap:.2}");
    }
    // The line's corridor holds it: the bent track stays on the station's
    // side, the far one where it was.
    assert!(near + crate::roads::RAIL_HALF_WIDTH <= (w.lots[lot].center - line_mid).dot(out) + 1.0);
    // [r45-crowd] Who waits for a train there stands on it. (They stood on
    // the ground under it, their heads out of its floor.)
    let waits: Vec<_> = (0..8).map(|k| w.citizens.insert(crate::citizens::Citizen::newcomer(format!("Passenger {k}"), 40 + k, 30, None, None, mid, 0))).collect();
    let tick = w.clock.tick;
    for &id in &waits {
        let c = &mut w.citizens[id];
        (c.activity, c.inside, c.pos, c.prev_pos) = (Activity::Waiting { at: mid }, None, mid, mid);
        c.transit = Some(TransitTrip { leg: TransitLeg::Rail { board: a, alight: a }, target: a, purpose: Purpose::ToStop, since: tick, bike: false });
    }
    w.step_standing(waits.clone());
    let floor = w.lot_pad(lot) + rail::PLATFORM_TOP;
    for id in waits {
        let c = &w.citizens[id];
        let (_, on) = crate::geom::project_on_segment(c.pos, ia, ib);
        assert!(on.distance(c.pos) <= rail::ISLAND_HALF, "on the island: {} m off its middle", on.distance(c.pos));
        assert_eq!(w.person_level(c, c.pos).height(), Some(floor), "at {}", c.pos);
    }
}

/// [r41-rail] (second pass) A yard beside the double main line: freight
/// trains from both ends stand on the yard's own loading track under the
/// crane (`RailLink::loading_track`: 4.6 m beyond the near track), not on
/// the running lines, and get there over the crossover; passenger trains
/// run past both ways meanwhile, nobody meets, and every freight train
/// calls and leaves.
#[test]
fn freight_both_ways_stand_on_the_yards_loading_track() {
    let (mut w, yard) = super::r4_rail_tests::yard_town(None);
    let station = trunk_station(&mut w);
    let l = w.buildings[yard].rail.clone().unwrap();
    assert!(l.double);
    let lot = w.lots[w.buildings[yard].lot].polygon.clone();
    let track = l.loading_track(&lot).expect("a loading track");
    let line_mid = (l.line_ends()[0] + l.line_ends()[1]) * 0.5;
    let want = rail::TRACK_OFFSET + rail::YARD_SIDING_SPACING;
    let mid_track = track[track.len() / 2];
    let across = (mid_track - line_mid).dot(l.out());
    assert!(across >= want - 0.3, "the loading track {across:.2} m across, {want:.1} m wanted");
    let mut freight: Vec<(rail::TrainId, bool)> = Vec::new();
    let mut stood_at: std::collections::HashMap<rail::TrainId, f32> = Default::default();
    let mut held_passenger = 0u32;
    for minute in 0..720u32 {
        if minute % 90 == 0 && minute < 540 {
            w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 200.0, price: 10.0 }, since: minute as u64 });
            let west = (minute / 90) % 2 == 1;
            assert!(w.spawn_train_way(TrainKind::Freight, &[yard], west), "a freight train west {west}");
            freight.extend(w.rail.trains.iter().filter(|(_, t)| t.kind == TrainKind::Freight).map(|(id, t)| (id, t.westbound)).filter(|x| !freight.contains(x)).collect::<Vec<_>>());
        } else if minute % 20 == 0 && minute < 540 {
            w.spawn_train_way(TrainKind::Passenger, &[station], minute % 40 == 0);
        }
        tick(&mut w, 1);
        for (id, t) in &w.rail.trains {
            if t.dwelling_at() == Some(yard) {
                // (The middle of the train: its ends may stand where the
                // loading track starts to curve back, still clear.)
                let mid = rail::point_along(&t.poly, t.s - t.length() * 0.5).0;
                stood_at.insert(id, (mid - line_mid).dot(l.out()));
            }
            if t.kind == TrainKind::Passenger && t.held {
                held_passenger += 1;
            }
        }
        let all: Vec<_> = w.rail.trains.iter().collect();
        for (i, (a, ta)) in all.iter().enumerate() {
            assert!(through_itself(ta).is_none(), "{a:?} runs through itself at minute {minute}");
            for (b, tb) in &all[i + 1..] {
                assert!(trains_overlap(ta, tb).is_none(), "{a:?} and {b:?} meet at minute {minute}\n{}", dump_trains(&w));
            }
        }
    }
    for (id, west) in &freight {
        let at = stood_at.get(id).copied();
        // On the loading track, clear of the near track by more than a
        // wagon's width.
        assert!(at.is_some_and(|a| a >= want - 0.5 && a <= across + 0.5), "freight train {id:?} (west {west}) stood on the loading track: {at:?} m across (it runs {want:.1}..{across:.1})");
        assert!(!w.rail.trains.contains_key(*id), "freight train {id:?} left town\n{}", dump_trains(&w));
    }
    assert!(freight.iter().any(|f| f.1) && freight.iter().any(|f| !f.1));
    eprintln!("passenger train-minutes held: {held_passenger}");
}

/// [r41-rail] (second pass) A double line's bridge deck stays inside the
/// land the line takes (it was 0.6 m wider each side, over the lots beside
/// it), and still covers both tracks' sleepers.
#[test]
fn a_double_track_bridge_deck_stays_inside_the_rail_corridor() {
    for tracks in [1u8, 2] {
        let n = u8::from(tracks == 2);
        let w = crate::roads::WaySpec::new(RoadKind::Rail, n, n, None).widths();
        let sleepers = if tracks == 2 { rail::TRACK_OFFSET } else { 0.0 } + 1.3;
        assert!(w.deck <= w.corridor + 1e-4, "{tracks} track(s): deck {} corridor {}", w.deck, w.corridor);
        assert!(w.deck >= sleepers, "{tracks} track(s): the deck {} covers the sleepers ({sleepers})", w.deck);
    }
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

/// [r41-rail] (fix pass) The longest freight train (12 wagons, 200 m)
/// stands wholly on the yard's loading track, clear of both turnouts: the
/// loading track runs on past the yard's 110 m lot along the corridor
/// (`RailLink::loading`). Passenger trains each way run past while it
/// loads: none is held on the line during its call. (The loading track was
/// kept to the lot, 90 m between its turnouts: the train's tail stood on
/// the running line for its whole call and trains behind it waited up to
/// 30 minutes on dc2_d68.)
#[test]
fn the_longest_freight_train_stands_wholly_on_a_yards_loading_track() {
    let (mut w, yard) = super::r4_rail_tests::yard_town(None);
    let station = trunk_station(&mut w);
    let l = w.buildings[yard].rail.clone().unwrap();
    let lot = w.lots[w.buildings[yard].lot].polygon.clone();
    let longest = rail::LOCO_LEN + rail::MAX_WAGONS as f32 * (rail::WAGON_LEN + rail::COUPLING);
    let room = l.loading_room(&lot).unwrap();
    assert!(l.loading.is_some() && room >= longest, "the loading track takes the longest train: room {room:.0} m for {longest:.0} m ({:?})", l.loading);
    for west in [false, true] {
        w.rail.trains.clear();
        w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 600.0, price: 10.0 }, since: 0 });
        assert!(w.spawn_train_way(TrainKind::Freight, &[yard], west));
        let fid = w.rail.trains.keys().next().unwrap();
        assert_eq!(w.rail.trains[fid].cars, rail::MAX_WAGONS, "west {west}: the longest train");
        let (mut called, mut held_while_loading, mut loading) = (false, Vec::<String>::new(), false);
        for minute in 0..600u32 {
            if minute % 15 == 0 && w.rail.trains.len() < 6 {
                w.spawn_train_way(TrainKind::Passenger, &[station], minute % 30 == 0);
            }
            tick(&mut w, 1);
            let Some(f) = w.rail.trains.get(fid) else { break };
            if f.dwelling_at() == Some(yard) {
                called = true;
                assert_eq!(f.on_loading_track(), Some(yard), "west {west}: the whole train on the loading track at minute {minute}\n{}", dump_trains(&w));
                // (From its first minute standing there: the minute it
                // drew in, its tail still held the way in.)
                if loading {
                    held_while_loading.extend(w.rail.trains.iter().filter(|(id, t)| *id != fid && t.kind == TrainKind::Passenger && t.held).map(|(id, t)| format!("minute {minute}: {id:?} west {} s {:.0} {:?}", t.westbound, t.s, w.rail.state(id))));
                }
                loading = true;
            } else {
                loading = false;
            }
        }
        assert!(called && !w.rail.trains.contains_key(fid), "west {west}: it called and left\n{}", dump_trains(&w));
        assert!(held_while_loading.is_empty(), "west {west}: passenger trains held while it loaded: {held_while_loading:?}\n{}", dump_trains(&w));
    }
}

/// [r41-rail] (fix pass) A yard hemmed in by lots at both ends along the
/// line keeps its loading track to its own lot (it runs through no
/// neighbor), and the freight trains calling there are made short enough
/// to stand on it clear of the running line.
#[test]
fn a_yard_hemmed_in_along_the_line_gets_trains_that_fit_its_loading_track() {
    let (mut w, yard) = super::r4_rail_tests::yard_town(None);
    let lot_id = w.buildings[yard].lot;
    let l = w.buildings[yard].rail.clone().unwrap();
    let along = l.along();
    let len = w.lots[lot_id].polygon.iter().map(|p| p.dot(along)).fold(f32::MIN, f32::max) - w.lots[lot_id].polygon.iter().map(|p| p.dot(along)).fold(f32::MAX, f32::min);
    for k in [-1.0f32, 1.0] {
        let mut n = w.lots[lot_id].clone();
        let shift = along * (len + 0.5) * k;
        for p in n.polygon.iter_mut().chain(n.corners.iter_mut()) {
            *p += shift;
        }
        n.center += shift;
        n.building = None;
        w.lots.insert(n);
    }
    w.refresh_rail_links();
    let l = w.buildings[yard].rail.clone().unwrap();
    let lot = w.lots[lot_id].polygon.clone();
    let track = l.loading_track(&lot).unwrap();
    let (lo, hi) = lot.iter().map(|p| p.dot(along)).fold((f32::MAX, f32::MIN), |(a, b), s| (a.min(s), b.max(s)));
    assert!(track.iter().all(|p| p.dot(along) >= lo - 2.5 && p.dot(along) <= hi + 2.5), "the loading track stays by its lot");
    let room = l.loading_room(&lot).unwrap();
    for west in [false, true] {
        w.rail.trains.clear();
        w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 600.0, price: 10.0 }, since: 0 });
        assert!(w.spawn_train_way(TrainKind::Freight, &[yard], west));
        let fid = w.rail.trains.keys().next().unwrap();
        let t = &w.rail.trains[fid];
        assert!(t.length() <= room && t.cars < rail::MAX_WAGONS, "west {west}: {} wagons, {:.0} m for {room:.0} m of loading track", t.cars, t.length());
        let mut called = false;
        for _ in 0..400 {
            tick(&mut w, 1);
            let Some(f) = w.rail.trains.get(fid) else { break };
            if f.dwelling_at() == Some(yard) {
                called = true;
                assert_eq!(f.on_loading_track(), Some(yard), "west {west}: clear of the running line");
            }
        }
        assert!(called, "west {west}: it called");
    }
}

/// [r41-rail] (fix pass) An island platform where the line curves past its
/// end (dc2_d68's Clinic Station): the bent near track eases back along the
/// line as laid, so a train's path steps no more than half a meter sideways
/// between meter samples. (The shift was measured along the straight
/// between the platform's ends and fell to nothing in one step where the
/// line curved more than a meter off it: a 2 m dog-leg in the track and
/// the trains' path.)
#[test]
fn an_island_platform_on_a_curving_line_eases_its_track_without_a_jog() {
    let y = TRUNK_Y;
    let pts = [Vec2::new(-3000.0, y), Vec2::new(-340.0, y), Vec2::new(-240.0, y + 30.0), Vec2::new(-140.0, y + 90.0), Vec2::new(200.0, y + 420.0), Vec2::new(1500.0, y + 1800.0)];
    let mut w = town_with_trunk(&[(&pts, 2)]);
    let a = w.place_rail_facility(RailFacility::Station, Vec2::new(-410.0, y + 18.0)).expect("a station by the line");
    tick(&mut w, 2);
    let lot = w.buildings[a].lot;
    let mut across = w.lots[lot].clone();
    let shift = Vec2::new(0.0, -2.0 * (w.lots[lot].center.y - y));
    for p in across.polygon.iter_mut().chain(across.corners.iter_mut()) {
        *p += shift;
    }
    across.center += shift;
    across.building = None;
    w.lots.insert(across);
    w.refresh_rail_links();
    let l = w.buildings[a].rail.clone().unwrap();
    assert!(l.island(), "an island station: {l:?}");
    assert_eq!(w.roads.rail_bends.len(), 1);
    let bend = w.roads.rail_bends[0].clone();
    // The case: the line curves more than a meter off the platform's
    // straight within the ease.
    let [la, lb] = l.line_ends();
    let d = (lb - la).normalize();
    let off_straight = bend.line.iter().map(|p| ((*p - la) - d * (*p - la).dot(d)).length()).fold(0.0f32, f32::max);
    assert!(off_straight > 1.0, "the line curves within the ease: {off_straight:.2} m off the straight");
    let (blo, bhi) = bend.bounds();
    for west in [false, true] {
        w.rail.trains.clear();
        assert!(w.spawn_train_way(TrainKind::Passenger, &[a], west));
        let t = w.rail.trains.values().next().unwrap();
        let mut last: Option<f32> = None;
        let mut s = 0.0f32;
        let mut worst = 0.0f32;
        while s < t.total() {
            let p = rail::point_along(&t.poly, s).0;
            if p.cmpge(blo - Vec2::splat(5.0)).all() && p.cmple(bhi + Vec2::splat(5.0)).all() {
                let lat = w.roads.nearest_rail(p).map_or(0.0, |(_, _, q)| q.distance(p));
                if let Some(x) = last {
                    worst = worst.max((lat - x).abs());
                }
                last = Some(lat);
            } else {
                last = None;
            }
            s += 1.0;
        }
        assert!(worst < 0.5, "west {west}: the path steps {worst:.2} m sideways in a meter by the island");
    }
}

/// [r41-rail] (third pass) No train stands held over a level crossing: a
/// street crosses the line just short of a yard's way in, where a freight
/// train waits for the way in while another loads in the yard (on dc2_d68
/// the wait point for Yard 21's way in lay 7 m past the crossing at
/// (908,-57), and freight trains stood on it 5 to 24 minutes, shutting
/// the street up to 147 s at a time). The second train, and any held
/// behind it, waits with its whole body short of the crossing or past it.
#[test]
fn no_held_train_stands_over_a_level_crossing_by_a_yards_way_in() {
    for west in [false, true] {
        let (mut w, yard) = super::r4_rail_tests::yard_town(None);
        let order = |w: &mut World| w.rail.orders.push(crate::rail::RailOrder { cargo: Cargo { from: yard, to: BuildingId::default(), resource: Resource::Parts, amount: 600.0, price: 10.0 }, since: 0 });
        order(&mut w);
        assert!(w.spawn_train_way(TrainKind::Freight, &[yard], west));
        // The wait point for the way in: the claim that runs into the
        // loading track.
        let t = w.rail.trains.values().next().unwrap().clone();
        let (lo, _, _) = t.turn.yards[0];
        let sh = t.turn.shunts.iter().filter(|sh| sh.from < lo).last().expect("a claim into the loading track").clone();
        // A street across the line under the middle of a train standing
        // with its head at that wait point.
        let p = rail::point_along(&t.poly, sh.wait - t.length() * 0.5).0;
        w.rail.trains.clear();
        w.add_road(&[Vec2::new(p.x, TRUNK_Y - 150.0), Vec2::new(p.x, TRUNK_Y + 100.0)], 1, 1);
        tick(&mut w, 2);
        assert!(!w.level_crossings.list.is_empty(), "west {west}: a level crossing at x {:.0}", p.x);
        let mut over: Vec<String> = Vec::new();
        let mut spawned = 0;
        let mut held_any = false;
        for minute in 0..360u32 {
            if spawned < 3 && minute % 5 == 0 {
                order(&mut w);
                if w.spawn_train_way(TrainKind::Freight, &[yard], west) {
                    spawned += 1;
                }
            }
            tick(&mut w, 1);
            for (id, t) in w.rail.trains.iter() {
                if !t.held || t.dwelling_at().is_some() {
                    continue;
                }
                held_any = true;
                for r in w.crossings_on(t) {
                    if t.s > r.s_in && t.s - t.length() < r.s_out {
                        over.push(format!("minute {minute}: {id:?} s {:.0} ({:.0}..{:.0}) over {:.0}..{:.0}", t.s, t.s - t.length(), t.s, r.s_in, r.s_out));
                    }
                }
            }
        }
        assert!(spawned >= 2 && held_any, "west {west}: {spawned} freight trains, one held behind another");
        assert!(over.is_empty(), "west {west}: held trains over the crossing: {:?}\n{}", &over[..over.len().min(8)], dump_trains(&w));
    }
}

/// [r41-rail] (third pass) An island station with a street crossing the
/// line 30 m past its platform's end: the bent near track eases back
/// before the street, so trains cross the level crossing on the track in
/// its place, where the crossing's rails and walk band are drawn. (The
/// ease ran up to 40 m past the platform's end, through the crossing, up
/// to 4.6 m off the line's center.)
#[test]
fn an_island_station_next_to_a_level_crossing_eases_its_track_before_the_street() {
    // Where the station's platform ends in the trunk town.
    let (w0, a0, _) = trunk_town();
    let x = w0.buildings[a0].rail.as_ref().unwrap().platform.iter().map(|p| p.x).fold(f32::MIN, f32::max) + 30.0;
    // The same town with a street across the line 30 m past it (within
    // the 40 m the ease takes where it has room).
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 1_000_000.0;
    w.add_road(&[Vec2::new(x, TRUNK_Y - 150.0), Vec2::new(x, TRUNK_Y + 100.0)], 1, 1);
    let a = w.place_rail_facility(RailFacility::Station, Vec2::new(-400.0, TRUNK_Y + 18.0)).expect("a station by the trunk");
    tick(&mut w, 2);
    // A lot right across the line from it.
    let lot = w.buildings[a].lot;
    let mut across = w.lots[lot].clone();
    let shift = Vec2::new(0.0, -2.0 * (w.lots[lot].center.y - TRUNK_Y));
    for p in across.polygon.iter_mut().chain(across.corners.iter_mut()) {
        *p += shift;
    }
    across.center += shift;
    across.building = None;
    w.lots.insert(across);
    w.refresh_rail_links();
    let (x, reach) = w.level_crossings.list.iter().map(|c| (c.pos.x, c.reach)).find(|c| (c.0 - x).abs() < 4.0).unwrap_or_else(|| panic!("a level crossing at x {x:.0}: {:?}", w.level_crossings.list.iter().map(|c| c.pos).collect::<Vec<_>>()));
    // An island still, eased the other way.
    assert!(w.buildings[a].rail.as_ref().unwrap().island(), "an island station: {:?}", w.buildings[a].rail);
    let l = w.buildings[a].rail.clone().unwrap();
    for west in [false, true] {
        w.rail.trains.clear();
        assert!(w.spawn_train_way(TrainKind::Passenger, &[a], west));
        let t = w.rail.trains.values().next().unwrap();
        let mut worst = 0.0f32;
        let mut s = 0.0;
        while s < t.total() {
            let p = rail::point_along(&t.poly, s).0;
            // Over the crossing's box.
            if (p.x - x).abs() < reach {
                worst = worst.max(((p.y - TRUNK_Y).abs() - rail::TRACK_OFFSET).abs());
            }
            s += 0.5;
        }
        assert!(worst < 0.05, "west {west}: the train crosses the street {worst:.2} m off its track (island {}, ease {:?})", l.island(), l.island_ease);
    }
}
