//! [r18-transit] Line health and suggestions, buses on their way home put
//! back into service, and rides reckoned at the line's own timed speed.

use super::line_health::{Grade, Suggestion};
use super::*;
use crate::mind::IdleMind;
use crate::transit;

/// A block of streets (two east-west, two north-south) and an industrial
/// strip south of it for a depot (as `transit_tests`).
fn block_town() -> World {
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 500_000.0;
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, 140.0), Vec2::new(400.0, 140.0)], 1, 1);
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(-300.0, 140.0)], 1, 1);
    w.add_road(&[Vec2::new(300.0, 0.0), Vec2::new(300.0, 140.0)], 1, 1);
    w.add_zone(vec![Vec2::new(-100.0, -150.0), Vec2::new(100.0, -150.0), Vec2::new(100.0, -10.0), Vec2::new(-100.0, -10.0)], LandUse::Industrial);
    w
}

fn line(w: &mut World, pts: &[Vec2]) -> RouteId {
    let route = w.add_bus_route();
    for &p in pts {
        w.add_bus_stop(route, p).expect("stop snaps to the street");
    }
    route
}

/// The clockwise loop round the block.
fn block_line(w: &mut World) -> RouteId {
    line(w, &[Vec2::new(-200.0, 4.0), Vec2::new(200.0, 4.0), Vec2::new(296.0, 70.0), Vec2::new(200.0, 136.0), Vec2::new(-200.0, 136.0), Vec2::new(-296.0, 70.0)])
}

fn depot(w: &mut World) -> BuildingId {
    let lot = w.lots.iter().find(|(_, l)| l.usable() && l.building.is_none() && l.land_use == LandUse::Industrial && l.area() >= transit::DEPOT_MIN_AREA).map(|(id, _)| id).expect("industrial lot");
    w.build_depot(lot).expect("depot built")
}

fn buses_on(w: &World, route: RouteId) -> Vec<CarId> {
    w.traffic.cars.iter().filter(|(_, c)| c.bus.as_ref().is_some_and(|b| b.route == route)).map(|(id, _)| id).collect()
}

fn run_to(w: &mut World, minute: u32) {
    let mut minds = IdleMind;
    while w.clock.minute_of_day() as u32 != minute {
        w.tick(&mut minds);
    }
}

#[test]
fn a_line_reports_its_round_trip_headway_and_what_would_help() {
    let mut w = block_town();
    let route = block_line(&mut w);
    w.transit.routes[route].buses = 1;
    w.transit.routes[route].timetable = None;
    let h = w.line_health(route).expect("a line");
    assert_eq!(h.stops, 6);
    assert!(h.length_m > 1300.0 && h.length_m < 1700.0, "the block is about 1.5 km round: {}", h.length_m);
    assert!(h.round_trip_min > 20.0, "round trip {}", h.round_trip_min);
    assert!((h.headway_min - h.round_trip_min).abs() < 1e-3, "one bus: a bus every round trip");
    let e = h.end_to_end.expect("an end-to-end ride");
    assert!(e.ride_min > 0.0 && e.drive_min > 0.0 && e.metres > 300.0, "{e:?}");
    // One bus on a loop of over twenty minutes: more buses, with the count.
    let add = h.suggestions.iter().find_map(|s| if let Suggestion::AddBuses { to, headway } = s { Some((*to, *headway)) } else { None }).unwrap_or_else(|| panic!("{:?}", h.suggestions));
    assert!(add.0 >= 2 && add.1 as f32 <= line_health::GOOD_HEADWAY + 0.5, "{add:?}");
    assert_ne!(h.grade, Grade::Good);
    // With those buses the line is frequent and the tip goes.
    w.transit.routes[route].buses = add.0 as u8;
    let h = w.line_health(route).unwrap();
    assert!(!h.suggestions.iter().any(|s| matches!(s, Suggestion::AddBuses { .. })), "{:?}", h.suggestions);
    assert!(h.headway_min <= line_health::GOOD_HEADWAY + 0.5);
}

#[test]
fn stops_too_close_and_too_far_apart_are_pointed_out() {
    let mut w = block_town();
    // Along the south street: two stops 80 m apart, then a 520 m gap.
    let route = line(&mut w, &[Vec2::new(-260.0, 4.0), Vec2::new(-180.0, 4.0), Vec2::new(340.0, 4.0)]);
    w.set_bus_route_two_way(route, true).unwrap();
    let h = w.line_health(route).unwrap();
    assert!(h.suggestions.iter().any(|s| matches!(s, Suggestion::StopsClose { leg: 0, .. })), "{:?}", h.suggestions);
    assert!(h.suggestions.iter().any(|s| matches!(s, Suggestion::Gap { leg: 1, .. })), "{:?}", h.suggestions);
    // Every tip reads as a sentence with the stops it is about.
    for s in &h.suggestions {
        assert!(!s.to_string().is_empty() && !s.kind().is_empty());
    }
}

#[test]
fn a_line_along_another_says_how_much_they_share() {
    let mut w = block_town();
    let a = block_line(&mut w);
    let b = block_line(&mut w);
    let h = w.line_health(b).unwrap();
    let o = h.overlaps.iter().find(|o| o.route == a).expect("shares the block with the first line");
    assert!(o.share > 0.8, "{o:?}");
    assert!(h.suggestions.iter().any(|s| matches!(s, Suggestion::Overlaps { .. })));
}

/// A bus still driving home empty when its line wants buses again turns
/// back into service instead of a fresh one leaving the depot.
#[test]
fn a_bus_on_its_way_home_rejoins_the_line() {
    let mut w = block_town();
    let route = block_line(&mut w);
    w.transit.routes[route].buses = 1;
    w.transit.routes[route].timetable = None;
    depot(&mut w);
    run_to(&mut w, 8 * 60);
    let buses = buses_on(&w, route);
    assert_eq!(buses.len(), 1);
    let id = buses[0];
    // As if last night's run had not got home yet.
    {
        let b = w.traffic.cars[id].bus.as_mut().unwrap();
        b.to_depot = true;
        b.passengers.clear();
    }
    run_to(&mut w, 8 * 60 + 30);
    assert_eq!(buses_on(&w, route), vec![id], "the same bus, no second one");
    let b = w.traffic.cars[id].bus.as_ref().unwrap();
    assert!(!b.to_depot && b.next_stop < 6, "back on the line: {b:?}");
}

/// Riders reckon a ride at the line's timed legs, not a flat 7 m/s.
#[test]
fn a_ride_is_reckoned_at_the_lines_own_speed() {
    let mut w = block_town();
    let route = block_line(&mut w);
    let secs = w.config.traffic_seconds_per_tick;
    let r = &mut w.transit.routes[route];
    let free = r.ride_minutes(0, 2, secs);
    assert!((free - (r.leg_minutes(0, secs).0 + r.leg_minutes(1, secs).0)).abs() < 1e-3);
    r.stops[0].stats.time_leg(60.0);
    r.stops[1].stats.time_leg(40.0);
    assert!((r.ride_minutes(0, 2, secs) - 100.0).abs() < 1e-3, "timed: {}", r.ride_minutes(0, 2, secs));
    assert_eq!(r.ride_minutes(3, 3, secs), 0.0);
}

#[test]
fn bus_stops_keep_their_figures_and_way_back_through_a_road_edit_and_a_load() {
    // [QA13] (r19-fix5) Every rebuild of the roads (each road edit, and
    // every load) snapped the stops afresh: yesterday's riders went to 0
    // on every bus line, and a two-way line's way back became stops out.
    let mut w = block_town();
    let route = line(&mut w, &[Vec2::new(-260.0, 4.0), Vec2::new(-100.0, 4.0), Vec2::new(100.0, 4.0), Vec2::new(260.0, 4.0)]);
    w.set_bus_route_two_way(route, true).unwrap();
    let backs = w.transit.routes[route].stops.iter().filter(|s| s.back).count();
    assert!(backs >= 1, "a way back");
    for (k, s) in w.transit.routes[route].stops.iter_mut().enumerate() {
        s.stats.on_yesterday = 10 + k as u32;
        s.stats.off_yesterday = 3;
        s.stats.on_today = 2;
    }
    let yday = w.transit.routes[route].boardings_yesterday();
    // A road somewhere else: the roads are rebuilt.
    w.add_road(&[Vec2::new(-400.0, 400.0), Vec2::new(400.0, 400.0)], 1, 1);
    let r = &w.transit.routes[route];
    assert_eq!(r.boardings_yesterday(), yday, "kept through a road edit");
    assert_eq!(r.stops.iter().filter(|s| s.back).count(), backs, "the way back is still the way back");
    // Saved and loaded.
    let bytes = w.to_save_ron().unwrap();
    let w2 = World::from_save_bytes(bytes.as_bytes()).unwrap();
    let r2 = w2.transit.routes.values().next().expect("the line");
    assert_eq!(r2.boardings_yesterday(), yday, "kept through a load");
    assert_eq!(r2.stops.iter().filter(|s| s.back).count(), backs);
    assert!(r2.stops.iter().all(|s| s.stats.on_today == 2));
}

/// [QA3-9] A stop clicked on a junction stands at the kerb of the nearest
/// leg, out of the junction box (its shelter stood in the carriageway at
/// the corner in Demo Bay).
#[test]
fn a_stop_clicked_on_a_junction_stands_off_the_junction_box() {
    let mut w = World::new(WorldConfig::test_town());
    w.add_road(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
    let route = w.add_bus_route();
    w.add_bus_stop(route, Vec2::new(1.0, 2.0)).expect("a stop near the junction");
    let s = &w.transit.routes[route].stops[0];
    let hw = w.roads.segment(s.segment).half_width();
    // Out of the crossing street's carriageway along both axes: past its
    // half width and the shelter's half length.
    assert!(s.pos.x.abs() > hw + 2.0 || s.pos.y.abs() > hw + 2.0, "off the junction box: {:?} (half width {hw})", s.pos);
    assert!(s.pos.x.abs().min(s.pos.y.abs()) > hw - 2.0, "at a kerb, not in the carriageway: {:?}", s.pos);
    // A click mid-block stays where it was clicked.
    w.add_bus_stop(route, Vec2::new(100.0, 3.0)).expect("a stop mid-block");
    assert!((w.transit.routes[route].stops[1].pos.x - 100.0).abs() < 0.5);
}
