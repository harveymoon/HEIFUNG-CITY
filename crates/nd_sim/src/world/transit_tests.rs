//! [pt-transit] Bus lines that always get buses (or say why not), buses
//! that keep to the line, spaced departures, the lines' books, the railway
//! out of town from a single station, and metro riders on the platform.

use super::*;
use crate::mind::IdleMind;
use crate::transit::{self, LineProblem};

/// A block of streets (two east-west, two north-south) and an industrial
/// strip south of it for a depot.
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

/// The clockwise loop round the block, stops on the kerb it drives along.
fn block_line(w: &mut World) -> RouteId {
    let route = w.add_bus_route();
    for p in [Vec2::new(-200.0, 4.0), Vec2::new(200.0, 4.0), Vec2::new(296.0, 70.0), Vec2::new(200.0, 136.0), Vec2::new(-200.0, 136.0), Vec2::new(-296.0, 70.0)] {
        w.add_bus_stop(route, p).expect("stop snaps to the street");
    }
    route
}

fn depot(w: &mut World) -> BuildingId {
    let lot = w.lots.iter().find(|(_, l)| l.usable() && l.building.is_none() && l.land_use == LandUse::Industrial && l.area() >= transit::DEPOT_MIN_AREA).map(|(id, _)| id).expect("industrial lot");
    w.build_depot(lot).expect("depot built")
}

fn buses_on(w: &World, route: RouteId) -> Vec<CarId> {
    w.traffic.cars.iter().filter(|(_, c)| c.bus.as_ref().is_some_and(|b| b.route == route)).map(|(id, _)| id).collect()
}

/// Run to `minute` of the day.
fn run_to(w: &mut World, minute: u32) {
    let mut minds = IdleMind;
    while w.clock.minute_of_day() as u32 != minute {
        w.tick(&mut minds);
    }
}

#[test]
fn a_line_no_depot_can_reach_says_so_and_does_not_hold_up_the_others() {
    let mut w = block_town();
    // An island street far off, joined to nothing: its line can never be
    // reached from the depot. It is made first, so the dispatcher meets it
    // first (it used to try only the first line short of buses, and with
    // that one unreachable, no line ever got a bus: F3, F4).
    w.add_road(&[Vec2::new(-400.0, 600.0), Vec2::new(400.0, 600.0)], 1, 1);
    let island = w.add_bus_route();
    w.add_bus_stop(island, Vec2::new(-200.0, 604.0)).unwrap();
    w.add_bus_stop(island, Vec2::new(200.0, 604.0)).unwrap();
    let line = block_line(&mut w);
    // No depot yet: both lines say so.
    assert!(w.line_problems(line).contains(&LineProblem::NoDepot), "{:?}", w.line_problems(line));
    depot(&mut w);
    run_to(&mut w, 8 * 60);
    let mut minds = IdleMind;
    for _ in 0..30 {
        w.tick(&mut minds);
    }
    assert!(!buses_on(&w, line).is_empty(), "the reachable line got its bus");
    assert!(buses_on(&w, island).is_empty());
    let problems = w.line_problems(island);
    assert!(problems.contains(&LineProblem::DepotUnreachable), "the island line says why: {problems:?}");
    assert!(problems.iter().any(|p| p.blocks()) && problems.iter().all(|p| !p.to_string().is_empty()));
    assert!(!w.line_problems(line).iter().any(|p| p.blocks()), "the running line is fine: {:?}", w.line_problems(line));
    // At night the line says the buses are home, and when they come out.
    run_to(&mut w, 23 * 60 + 45);
    let night = w.line_problems(line);
    assert!(night.iter().any(|p| matches!(p, LineProblem::OutOfService { .. })) && night.iter().any(|p| p.to_string().contains("05:30")), "{night:?}");
}

#[test]
fn routes_are_checked_before_they_are_built() {
    let mut w = block_town();
    w.add_road(&[Vec2::new(-400.0, 600.0), Vec2::new(400.0, 600.0)], 1, 1);
    let snap = |w: &World, p: Vec2| w.transit.stop_for_click(&w.roads, p).unwrap();
    let good = [snap(&w, Vec2::new(-200.0, 4.0)), snap(&w, Vec2::new(200.0, 4.0)), snap(&w, Vec2::new(200.0, 136.0))];
    assert!(Transit::check_stops(&w.traffic.net, &good).is_empty(), "{:?}", Transit::check_stops(&w.traffic.net, &good));
    assert_eq!(Transit::check_stops(&w.traffic.net, &good[..1]), vec![LineProblem::TooFewStops]);
    // A stop on the island street: no road to it, and none back.
    let bad = [good[0], good[1], snap(&w, Vec2::new(0.0, 604.0))];
    let problems = Transit::check_stops(&w.traffic.net, &bad);
    assert!(problems.contains(&LineProblem::NoRoad { leg: 1 }) && problems.contains(&LineProblem::NoRoad { leg: 2 }), "{problems:?}");
    assert_eq!(problems.iter().filter_map(|p| p.leg()).collect::<Vec<_>>(), vec![1, 2]);
    // Stops on the far kerb from the way round: each leg has to go all
    // the way round the block to come back past its stop.
    let back = [snap(&w, Vec2::new(-200.0, -4.0)), snap(&w, Vec2::new(-100.0, -4.0)), snap(&w, Vec2::new(0.0, -4.0))];
    let problems = Transit::check_stops(&w.traffic.net, &back);
    assert!(problems.iter().any(|p| matches!(p, LineProblem::LongWayRound { .. })), "{problems:?}");
}

#[test]
fn the_lines_warn_when_the_depots_hold_fewer_buses_than_they_want() {
    let mut w = block_town();
    let a = block_line(&mut w);
    let b = w.add_bus_route();
    for p in [Vec2::new(-200.0, 4.0), Vec2::new(200.0, 4.0)] {
        w.add_bus_stop(b, p).unwrap();
    }
    depot(&mut w);
    w.set_route_buses(a, 8);
    w.set_route_buses(b, 6);
    assert_eq!(w.fleet_balance().0, 14);
    assert!(w.line_problems(a).iter().any(|p| matches!(p, LineProblem::FleetShort { wanted: 14, .. })), "{:?}", w.line_problems(a));
    w.set_route_buses(b, 1);
    assert!(!w.line_problems(a).iter().any(|p| matches!(p, LineProblem::FleetShort { .. })));
}

#[test]
fn buses_leave_the_depot_a_headway_apart_and_keep_to_the_drawn_line() {
    let mut w = block_town();
    let line = block_line(&mut w);
    w.set_route_buses(line, 3);
    depot(&mut w);
    let mut minds = IdleMind;
    let mut seen: Vec<(CarId, u64)> = Vec::new();
    let mut first_stop: std::collections::HashMap<CarId, usize> = std::collections::HashMap::new();
    let mut followed = 0usize;
    let mut departed: std::collections::HashMap<CarId, usize> = std::collections::HashMap::new();
    for _ in 0..(10 * 60) {
        w.tick(&mut minds);
        for id in buses_on(&w, line) {
            if !seen.iter().any(|s| s.0 == id) {
                seen.push((id, w.clock.tick));
                first_stop.insert(id, w.traffic.cars[id].bus.as_ref().unwrap().next_stop);
            }
            // Leaving a stop: the bus drives the leg as drawn.
            if let Some(&(k, _)) = w.transit.departures.get(&id) {
                if departed.insert(id, k) != Some(k) {
                    let car = &w.traffic.cars[id];
                    let drawn = w.transit.routes[line].leg_lanes[k].as_ref().expect("a leg with a road");
                    assert_eq!(car.route, drawn.0, "bus {id:?} leaving stop {k} drives the drawn leg");
                    followed += 1;
                }
            }
        }
    }
    assert_eq!(seen.len(), 3, "three buses out");
    let gap = w.transit.routes[line].release_gap(w.config.traffic_seconds_per_tick);
    assert!(gap > transit::DISPATCH_GAP, "a loop of the block takes a while: {gap}");
    for pair in seen.windows(2) {
        assert!(pair[1].1 - pair[0].1 >= gap - 1, "a headway apart: {seen:?} (gap {gap})");
    }
    // And they joined the loop at stops spread round it.
    let starts: Vec<usize> = seen.iter().filter_map(|(id, _)| first_stop.get(id).copied()).collect();
    assert_eq!(starts, vec![0, 2, 4], "spread round the six stops");
    assert!(followed >= 6, "buses left several stops: {followed}");
}

#[test]
fn a_bus_trip_is_timed_from_its_last_stop() {
    let mut w = block_town();
    let line = block_line(&mut w);
    depot(&mut w);
    run_to(&mut w, 12 * 60);
    let id = buses_on(&w, line)[0];
    let (elapsed, expected) = w.car_trip_minutes(id).expect("timed");
    assert!(elapsed <= expected * 3.0 + 10.0, "a bus out since the morning is timed on its leg: {elapsed} of {expected}");
    let j = w.car_journey(id).unwrap();
    assert!(j.from.label.starts_with("stop "), "from the last stop: {}", j.from.label);
}

#[test]
fn lines_take_stops_in_between_and_share_kerbs() {
    let mut w = block_town();
    let line = block_line(&mut w);
    let at = w.insert_bus_stop(line, Some(1), Vec2::new(0.0, 4.0)).unwrap();
    assert_eq!(at, 1);
    let r = &w.transit.routes[line];
    assert_eq!(r.stops.len(), 7);
    assert!(r.stops[1].pos.x.abs() < 1.0 && r.stops[2].pos.x > 150.0, "between the first and the old second");
    assert!(r.runnable());
    // Another line clicking on that stop shares it.
    let other = w.add_bus_route();
    w.add_bus_stop(other, Vec2::new(3.0, 6.0)).unwrap();
    assert_eq!(w.transit.routes[other].stops[0].pos, w.transit.routes[line].stops[1].pos, "the same kerb");
}

#[test]
fn each_line_keeps_books_and_sets_its_fare() {
    let mut w = block_town();
    let line = block_line(&mut w);
    depot(&mut w);
    w.set_route_fare(line, 99.0).unwrap();
    assert_eq!(w.transit.routes[line].fare, transit::MAX_FARE);
    w.set_route_fare(line, 1.5).unwrap();
    assert!(w.set_route_fare(line, f32::NAN).is_err());
    run_to(&mut w, 0);
    run_to(&mut w, 0);
    let r = &w.transit.routes[line];
    // One bus out the whole service day: about one bus-day of upkeep.
    assert!((r.upkeep_yesterday - transit::BUS_UPKEEP_PER_DAY).abs() < transit::BUS_UPKEEP_PER_DAY * 0.2, "upkeep {}", r.upkeep_yesterday);
    assert_eq!(r.bus_minutes_today, 0, "rolled over");
}

#[test]
fn a_single_station_brings_people_in_from_out_of_town() {
    use crate::rail::RailFacility;
    let mut w = World::new(WorldConfig::test_town());
    w.economy.treasury = 500_000.0;
    w.add_rail(&[Vec2::new(-200.0, TRUNK_Y), Vec2::new(-100.0, -400.0), Vec2::new(-40.0, -300.0), Vec2::new(0.0, -200.0), Vec2::new(0.0, -60.0), Vec2::new(900.0, -60.0)]);
    w.add_road(&[Vec2::new(-100.0, 0.0), Vec2::new(1000.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(120.0, 0.0), Vec2::new(120.0, 120.0)], 1, 1);
    w.add_zone(vec![Vec2::new(150.0, 10.0), Vec2::new(500.0, 10.0), Vec2::new(500.0, 90.0), Vec2::new(150.0, 90.0)], LandUse::Commercial);
    let station = w.place_rail_facility(RailFacility::Station, Vec2::new(240.0, -45.0)).expect("station");
    let stub_end = w.facilities.values().find(|f| f.building == Some(station)).unwrap().road_line()[1];
    w.add_road(&[stub_end, Vec2::new(stub_end.x, 0.0)], 1, 1);
    assert!(w.buildings[station].rail.as_ref().unwrap().works());
    assert_eq!(w.stations.len(), 1, "one station: no trip within the town by train");
    // Shops beside it with jobs and nobody to fill them.
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.land_use == LandUse::Commercial).map(|(id, _)| id).take(3).collect();
    for lot in lots {
        w.build_on(lot);
        if let Some(b) = w.lots[lot].building {
            w.finish_construction(b);
        }
    }
    let mut minds = IdleMind;
    let mut came = 0;
    for _ in 0..(36 * 60) {
        w.tick(&mut minds);
        came = came.max(w.rail.stats.from_out_of_town_today);
        if came > 0 && w.rail.stats.riders_today > 0 {
            break;
        }
    }
    assert!(came > 0, "commuters came in by train to a town with one station");
    assert!(w.rail.stats.riders_today > 0 && w.rail.stats.fares_today > 0.0, "and are the station's riders");
    assert!(w.tourism.tourists.values().any(|t| t.commuter.is_some() && t.via == crate::tourism::Arrival::Rail), "commuters off the train");
}

/// [r4-timetable] A commuter timetable on a one-bus line: a second bus
/// joins it for the morning rush and goes home when the rush is over (its
/// riders set down at a stop on the way), and the line's books charge the
/// extra bus-minutes.
#[test]
fn a_rush_hour_timetable_sends_extra_buses_out_and_home_again() {
    use crate::timetable::{LineRef, Part, Preset};
    let mut w = block_town();
    let line = block_line(&mut w);
    depot(&mut w);
    let t = w.set_line_preset(LineRef::Bus(line), Preset::Commuter).unwrap();
    assert_eq!((t.value(Part::MorningRush), t.value(Part::Day), t.value(Part::Evening)), (2, 1, 1));
    assert_eq!(w.transit.routes[line].buses, 1, "the day's fleet");
    let out = |w: &World| buses_on(w, line).into_iter().filter(|id| !w.traffic.cars[*id].bus.as_ref().unwrap().to_depot).count();
    run_to(&mut w, 5 * 60 + 50);
    assert_eq!(out(&w), 1, "before the rush: one bus");
    run_to(&mut w, 6 * 60 + 40);
    assert_eq!(out(&w), 2, "the rush: a second bus out");
    assert_eq!(w.transit.routes[line].buses_at(7 * 60), 2);
    run_to(&mut w, 10 * 60);
    assert_eq!(out(&w), 1, "after the rush the extra bus went home");
    assert!(buses_on(&w, line).len() <= 2);
    // The day's books: more than one bus-day for the line, less than two.
    run_to(&mut w, 0);
    let r = &w.transit.routes[line];
    assert!(r.upkeep_yesterday > transit::BUS_UPKEEP_PER_DAY * 1.2 && r.upkeep_yesterday < transit::BUS_UPKEEP_PER_DAY * 2.0, "upkeep {}", r.upkeep_yesterday);
    // The timeline counted buses out by the hour: two in the rush.
    let tl = &r.timeline.yesterday;
    assert_eq!(tl.len(), 24);
    assert!(tl[7].runs > tl[12].runs && tl[12].runs > 0, "buses out by the hour: rush {} midday {}", tl[7].runs, tl[12].runs);
    assert_eq!(tl[3].runs, 0, "nothing at night");
}

/// [r4-timetable] A night service keeps a bus out through the small hours
/// (and costs a full bus-day), and its riders do not give up at the old
/// end of service.
#[test]
fn a_24_hour_bus_line_runs_through_the_night_and_pays_for_it() {
    use crate::timetable::{LineRef, Preset};
    let mut w = block_town();
    let line = block_line(&mut w);
    depot(&mut w);
    w.set_line_preset(LineRef::Bus(line), Preset::Hours24).unwrap();
    run_to(&mut w, 2 * 60);
    run_to(&mut w, 3 * 60);
    assert_eq!(buses_on(&w, line).len(), 1, "a bus out at 03:00");
    assert!(!w.line_problems(line).iter().any(|p| matches!(p, LineProblem::OutOfService { .. })));
    let leg = TransitLeg::Bus { route: line, board: 0, alight: 2 };
    assert!(!w.leg_service_over(&leg, 3 * 60), "the night bus is coming");
    run_to(&mut w, 0);
    run_to(&mut w, 0);
    let r = &w.transit.routes[line];
    // Round the clock: 1440 bus-minutes over the 1080 a service day has.
    assert!(r.upkeep_yesterday > transit::BUS_UPKEEP_PER_DAY * 1.25, "upkeep {}", r.upkeep_yesterday);
    // Back to the standard: night riders give up again.
    w.set_line_timetable(LineRef::Bus(line), None).unwrap();
    assert!(w.leg_service_over(&leg, 3 * 60));
}

/// [r4-timetable] Mode choice asks each line's timetable whether it runs
/// when the rider reaches the stop: a line whose evening ends early is not
/// offered after it ends, the others still are.
#[test]
fn riders_are_not_offered_a_bus_line_that_has_stopped() {
    use crate::timetable::{LineRef, Preset};
    let mut w = block_town();
    let line = block_line(&mut w);
    depot(&mut w);
    let (from, to) = (Vec2::new(-200.0, 20.0), Vec2::new(200.0, 20.0));
    let mut t = Preset::AllDay.timetable(crate::timetable::Kind::Bus, 1);
    t.end = 20 * 60;
    w.set_line_timetable(LineRef::Bus(line), Some(t)).unwrap();
    let walk = w.config.walk_speed;
    let now = |m: u32| move |r: &transit::BusRoute, d: f32| r.buses_at(m + (d * 1.25 / walk).ceil() as u32) > 0;
    assert_eq!(w.transit.plan_trip_when(from, to, &now(12 * 60)).map(|p| p.0), Some(line));
    assert_eq!(w.transit.plan_trip_when(from, to, &now(19 * 60 + 59)), None, "the line stops at 20:00, before the rider gets to the stop");
    assert_eq!(w.transit.plan_trip_when(from, to, &now(21 * 60)), None);
    assert!(w.transit.plan_trip(from, to).is_some(), "the route itself still serves the trip");
    // The give-up follows the line's hours too.
    let leg = TransitLeg::Bus { route: line, board: 0, alight: 1 };
    assert!(w.leg_service_over(&leg, 20 * 60 + 40) && !w.leg_service_over(&leg, 20 * 60 + 10));
}

/// [r15-freight] (photo 2026-11-20 F15: Harvey's five lines ran a bus every
/// 36-69 minutes, 5-7 buses on loops of 3-8 hours, and riders cycled
/// instead) A line with too few buses for its loop says so, with its
/// headway; enough buses and it does not.
#[test]
fn a_line_with_too_few_buses_for_its_loop_says_how_rarely_they_come() {
    let mut w = block_town();
    let line = block_line(&mut w);
    depot(&mut w);
    let secs = w.config.traffic_seconds_per_tick;
    let loop_min = w.transit.routes[line].loop_minutes(secs);
    assert!(loop_min > transit::INFREQUENT_HEADWAY as f32, "the loop takes {loop_min} min");
    w.transit.routes[line].buses = 1;
    w.transit.routes[line].timetable = None;
    let p = w.line_problems(line);
    let rare = p.iter().find(|p| matches!(p, LineProblem::Infrequent { .. })).unwrap_or_else(|| panic!("{p:?}"));
    assert!(!rare.blocks() && rare.to_string().contains("a bus only every"), "{rare}");
    w.transit.routes[line].buses = (loop_min / 10.0).ceil() as u8 + 1;
    assert!(!w.line_problems(line).iter().any(|p| matches!(p, LineProblem::Infrequent { .. })), "{:?}", w.line_problems(line));
}

/// Somebody in town, standing by the west corner of the block.
fn someone(w: &mut World) -> CitizenId {
    w.citizens.insert(Citizen::newcomer("Bo Lindqvist".into(), 77, 34, None, None, Vec2::new(-290.0, 5.0), 0))
}

/// [r42-transit] When the buses stop for the night a bus with riders aboard
/// sets them down at their stop before it goes home (it drove them to the
/// depot, and in Hong Kong's queues until morning).
#[test]
fn the_last_bus_sets_its_riders_down_before_it_goes_home() {
    let mut w = block_town();
    let line = block_line(&mut w);
    depot(&mut w);
    run_to(&mut w, 23 * 60 + 10);
    let id = *buses_on(&w, line).first().expect("a bus out");
    // A rider on it for the stop after next.
    let rider = someone(&mut w);
    let next = w.traffic.cars[id].bus.as_ref().unwrap().next_stop;
    let alight = (next + 1) % w.transit.routes[line].stops.len();
    let target = w.buildings.keys().next().unwrap();
    w.citizens[rider].inside = None;
    w.citizens[rider].activity = Activity::Riding { bus: id };
    w.citizens[rider].transit = Some(TransitTrip { leg: TransitLeg::Bus { route: line, board: next, alight }, target, purpose: Purpose::Wander, since: 1, bike: false });
    w.traffic.cars[id].bus.as_mut().unwrap().passengers = vec![rider];
    // The service ends now.
    let mut t = crate::timetable::Timetable::flat(crate::timetable::Kind::Bus, 1);
    t.end = 23 * 60 + 15;
    w.set_line_timetable(crate::timetable::LineRef::Bus(line), Some(t)).unwrap();
    let mut minds = IdleMind;
    let mut down = None;
    for _ in 0..240 {
        w.tick(&mut minds);
        if !matches!(w.citizens[rider].activity, Activity::Riding { .. }) {
            down = Some(w.citizens[rider].pos);
            break;
        }
        assert!(!w.traffic.cars[id].bus.as_ref().unwrap().to_depot, "not home with a rider aboard");
    }
    let at = down.expect("set down");
    assert!(at.distance(w.transit.routes[line].stops[alight].pos) < 60.0, "at their stop: {at}");
    for _ in 0..240 {
        w.tick(&mut minds);
    }
    assert!(buses_on(&w, line).iter().all(|b| w.traffic.cars[*b].bus.as_ref().unwrap().to_depot), "and then home");
}

/// (R3) [r42-transit] A two-way line along one long street that ends past
/// its last corner: at each end the bus turns around at the stop and comes
/// back, instead of driving to the far end of the street.
#[test]
fn a_bus_turns_around_at_the_end_of_its_line() {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, ..WorldConfig::test_town() });
    w.economy.treasury = 500_000.0;
    // Long arms either side of town; the only blocks to go around are at
    // the far ends, a kilometer and more from the line.
    w.add_road(&[Vec2::new(-1900.0, 0.0), Vec2::new(1900.0, 0.0)], 1, 1);
    for x in [-1800.0f32, 1600.0] {
        w.add_road(&[Vec2::new(x, 0.0), Vec2::new(x, 200.0), Vec2::new(x + 200.0, 200.0), Vec2::new(x + 200.0, 0.0)], 1, 1);
    }
    w.add_zone(vec![Vec2::new(-100.0, -150.0), Vec2::new(100.0, -150.0), Vec2::new(100.0, -10.0), Vec2::new(-100.0, -10.0)], LandUse::Industrial);
    depot(&mut w);
    let line = w.add_bus_route();
    for x in [-300.0, 0.0, 300.0] {
        w.add_bus_stop(line, Vec2::new(x, 4.0)).unwrap();
    }
    w.set_bus_route_two_way(line, true).unwrap();
    let r = &w.transit.routes[line];
    let around: f32 = (0..r.stops.len()).map(|i| r.leg_length(i)).sum();
    assert!(r.stops.len() == 4 && around < 1500.0, "out and back, not to the ends of the street: {around:.0} m");
    let ends: Vec<LineProblem> = w.line_problems(line).into_iter().filter(|p| matches!(p, LineProblem::TurnsBack { .. })).collect();
    assert!(ends.len() == 2 && ends.iter().all(|p| p.is_note() && p.to_string().starts_with("end of the line")), "it says so, as a note: {ends:?}");
    run_to(&mut w, 6 * 60 + 30);
    let mut minds = IdleMind;
    let mut calls = 0;
    let mut last = usize::MAX;
    for _ in 0..600 {
        w.tick(&mut minds);
        for id in buses_on(&w, line) {
            let c = &w.traffic.cars[id];
            assert!(c.pos.x.abs() < 700.0, "the bus never leaves the line for the end of the street: {}", c.pos);
            let n = c.bus.as_ref().unwrap().next_stop;
            if n != last {
                calls += 1;
                last = n;
            }
        }
    }
    assert!(calls >= 8, "around the line twice and more: {calls} calls");
}

/// [r42-transit] The mode choice goes by how long trips really take: a mode
/// whose trips take twice what is reckoned is offered at twice the minutes.
#[test]
fn the_choice_knows_how_long_trips_by_each_mode_really_take() {
    use crate::citizens::TripMode;
    let mut w = block_town();
    let id = someone(&mut w);
    let target = depot(&mut w);
    let from = w.citizens[id].pos;
    let q = super::trips::TripQuery { from, to: from + Vec2::new(400.0, 0.0), target, purpose: Purpose::Wander, allow_transit: false, allow_car: false, allow_bike: true };
    let walk = |w: &World| w.mode_options(id, &q).into_iter().find(|o| o.mode == TripMode::Walk).map(|o| (o.minutes, o.cost)).unwrap();
    let before = walk(&w);
    let m = TripMode::Walk.index();
    // A few trips say nothing yet; a day of them does.
    (w.vehicles.stats.trip_took[m], w.vehicles.stats.trip_reckoned[m]) = (200.0, 100.0);
    assert_eq!(w.mode_pace(TripMode::Walk), 1.0);
    (w.vehicles.stats.trip_took[m], w.vehicles.stats.trip_reckoned[m]) = (12_000.0, 6_000.0);
    let after = walk(&w);
    assert!((after.0 - 2.0 * before.0).abs() < 0.01 && after.1 > before.1, "{before:?} then {after:?}");
    // And a trip finished adds what it took to what was reckoned.
    w.begin_trip(id, TripMode::Walk, 400.0);
    w.citizens[id].commute.expected = 60.0;
    w.clock.tick += 90;
    w.log_arrived(id, None);
    assert_eq!((w.vehicles.stats.trip_took[m], w.vehicles.stats.trip_reckoned[m]), (12_090.0, 6_060.0));
}

/// [r44-tick] When the last bus has gone, everyone left at the stops walks
/// on: their ways are looked up side by side first, and each of them finds
/// theirs there when they set off (no walk is searched for twice, or for a
/// spot they do not set off from).
#[test]
fn those_left_by_the_last_bus_find_their_walks_looked_up() {
    let mut w = block_town();
    let line = block_line(&mut w);
    let target = depot(&mut w);
    run_to(&mut w, 0);
    while w.clock.tick % 10 != 0 || !w.leg_service_over(&TransitLeg::Bus { route: line, board: 0, alight: 2 }, w.clock.minute_of_day() as u32) {
        w.tick(&mut IdleMind);
    }
    let left: Vec<CitizenId> = [Vec2::new(-95.0, -8.0), Vec2::new(-55.0, -8.0), Vec2::new(55.0, -8.0), Vec2::new(95.0, -8.0)]
        .into_iter()
        .map(|at| {
            let id = someone(&mut w);
            let c = &mut w.citizens[id];
            (c.pos, c.prev_pos, c.inside) = (at, at, None);
            c.activity = Activity::Waiting { at };
            c.transit = Some(TransitTrip { leg: TransitLeg::Bus { route: line, board: 0, alight: 2 }, target, purpose: Purpose::Work, since: w.clock.tick, bike: false });
            id
        })
        .collect();
    let mut searched = |f: &mut dyn FnMut(&mut World)| {
        crate::work::enable(true);
        crate::work::take();
        f(&mut w);
        crate::work::take().get("walk_searches").copied().unwrap_or(0)
    };
    let n = searched(&mut |w| w.look_up_walks_on(&left));
    assert!((1..=4).contains(&n), "a walk each, those from one spot shared: {n}");
    assert_eq!(searched(&mut |w| w.step_transit()), 0, "and none again to set off");
    for id in left {
        assert!(matches!(w.citizens[id].activity, Activity::Traveling { .. }), "walking: {:?}", w.citizens[id].activity);
    }
}
