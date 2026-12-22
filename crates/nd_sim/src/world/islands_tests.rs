//! [ferry-islands] Islands reached only by ferry: a town on one bank of a
//! river, homes on the other with no bridge, a ferry terminal on each.

use super::*;
use crate::landscape::{LandscapeParams, LandscapePreset};
use crate::mind::IdleMind;
use crate::ports::PortKind;
use crate::transit::TransitLeg;
use crate::citizens::TripMode;
use crate::world::test_util::{river_spot, tick};

/// Tick on to minute `m` of the day.
pub(super) fn until(w: &mut World, m: u32) {
    let mut minds = IdleMind;
    while w.clock.minute_of_day() as u32 != m {
        w.tick(&mut minds);
    }
}

pub(super) struct Isle {
    pub(super) w: World,
    /// Terminals: on the town's bank and on the island's.
    pub(super) town: BuildingId,
    pub(super) isle: BuildingId,
    /// A home on the island and a shop in town, both open.
    pub(super) home: BuildingId,
    pub(super) shop: BuildingId,
    /// The island's side (unit vector away from the town).
    pub(super) out: Vec2,
    pub(super) at: Vec2,
    pub(super) flow: Vec2,
}

fn lot_near(w: &World, p: Vec2, lu: LandUse) -> Option<LotId> {
    w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == lu && l.building.is_none()).min_by(|a, b| a.1.center.distance(p).total_cmp(&b.1.center.distance(p))).map(|(id, _)| id)
}

/// A street on the bank along the river with zones on its far side from
/// the water, and a terminal on the shore in front, joined to it.
fn bank(w: &mut World, p: Vec2, flow: Vec2, side: Vec2, width: f32, kind: PortKind, lu: [LandUse; 2]) -> BuildingId {
    let road_at = p + side * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    w.add_zone(vec![road_at + side * 10.0 - flow * 280.0, road_at + side * 10.0 - flow * 20.0, road_at + side * 90.0 - flow * 20.0, road_at + side * 90.0 - flow * 280.0], lu[0]);
    w.add_zone(vec![road_at + side * 10.0 + flow * 20.0, road_at + side * 10.0 + flow * 280.0, road_at + side * 90.0 + flow * 280.0, road_at + side * 90.0 + flow * 20.0], lu[1]);
    let click = p + side * (width * 0.5 + 20.0 + if kind == PortKind::FerryTerminalLarge { 16.0 } else { 0.0 });
    let id = w.place_port(kind, click).expect("a terminal on the river bank");
    let [s0, s1] = w.ports.port_of(id).unwrap().road_line();
    // The access road's free end straight on to the street.
    let end = road_at + flow * (s1 - road_at).dot(flow).clamp(-280.0, 280.0);
    w.add_road(&[s1, end], 1, 1);
    let _ = s0;
    id
}

fn isle_with(kind: PortKind) -> Isle {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
    w.economy.treasury = 1_000_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let town = bank(&mut w, p, flow, n, width, kind, [LandUse::Residential, LandUse::Commercial]);
    let isle = bank(&mut w, p, flow, -n, width, kind, [LandUse::Residential, LandUse::Residential]);
    w.refresh_port_links();
    // Homes and a shop in town, a home on the island: open.
    let town_at = p + n * (width * 0.5 + 160.0);
    let isle_at = p - n * (width * 0.5 + 160.0);
    let mut homes = Vec::new();
    for k in 0..3 {
        let l = lot_near(&w, town_at - flow * (60.0 + 70.0 * k as f32), LandUse::Residential).expect("a home lot in town");
        w.build_on(l);
        homes.push(w.lots[l].building.unwrap());
    }
    let sl = lot_near(&w, town_at + flow * 80.0, LandUse::Commercial).expect("a shop lot in town");
    w.build_on(sl);
    let shop = w.lots[sl].building.unwrap();
    let hl = lot_near(&w, isle_at, LandUse::Residential).expect("a home lot on the island");
    w.build_on(hl);
    let home = w.lots[hl].building.unwrap();
    for b in homes.into_iter().chain([shop, home]) {
        w.finish_construction(b);
    }
    w.refresh_port_links();
    w.refresh_connectivity();
    Isle { w, town, isle, home, shop, out: -n, at: p, flow }
}

pub(super) fn isle() -> Isle {
    isle_with(PortKind::FerryTerminal)
}

/// Someone at home on the island, on foot (moved in by hand: the test town
/// has no road in from elsewhere).
fn islander(s: &mut Isle) -> CitizenId {
    let w = &mut s.w;
    let door = w.building_entrance(s.home).unwrap();
    let tick = w.clock.tick;
    let mut c = Citizen::newcomer("Ida Strand".into(), 0x15_1A4D, 34, Some(s.home), None, door, tick);
    c.inside = Some(s.home);
    c.activity = Activity::AtHome;
    c.savings = 80.0;
    c.income = 100.0;
    c.next_decision_tick = u64::MAX;
    let id = w.citizens.insert(c);
    w.buildings[s.home].residents.push(id);
    id
}

/// Keep `id` from deciding anything of their own while a test drives them.
fn hold(w: &mut World, id: CitizenId) {
    if let Some(c) = w.citizens.get_mut(id) {
        c.next_decision_tick = u64::MAX;
        c.asleep = false;
        c.wakefulness = 1.0;
    }
}

#[test]
fn an_island_with_a_ferry_is_not_stranded() {
    let s = isle();
    let w = &s.w;
    assert_eq!(w.ports.links.len(), 1, "one crossing between the two terminals: {:?}", w.ports.links);
    let pi = w.ports.port_of(s.isle).unwrap();
    let pt = w.ports.port_of(s.town).unwrap();
    assert!(pi.works(), "the island terminal carries people: island road {} walk {} out {}; town road {} walk {}", pi.road_connected, pi.walk_connected, pi.reaches_elsewhere, pt.road_connected, pt.walk_connected);
    let islands = &w.connectivity.islands;
    assert_eq!(islands.len(), 1, "the far bank is an island: {islands:?}");
    assert_eq!(islands[0].terminals, vec![s.isle]);
    assert_eq!(islands[0].mainland, vec![s.town]);
    assert!(islands[0].buildings.contains(&s.home));
    let home_lot = w.buildings[s.home].lot;
    assert!(!w.lot_cut_off(home_lot, connectivity::Net::Walk), "not stranded");
    assert!(!w.stranded_areas().iter().any(|a| a.buildings.contains(&s.home)), "no stranded area for the island: {:?}", w.stranded_areas().iter().map(|a| a.describe(w)).collect::<Vec<_>>());
    let lines = w.lot_link_warnings(home_lot);
    assert!(lines.iter().any(|l| l.contains("on an island") && l.contains("passenger ferry")), "the inspector says how it is reached: {lines:?}");
    let info = w.islands();
    assert_eq!(info.len(), 1);
    assert!(info[0].sail_minutes > 0.0 && !info[0].fire, "{:?}", info[0]);
}

#[test]
fn an_islander_goes_to_town_by_ferry_and_back() {
    let mut s = isle();
    let id = islander(&mut s);
    until(&mut s.w, 8 * 60);
    hold(&mut s.w, id);
    let w = &mut s.w;
    let fares = w.ports.stats.ferry_fares_today;
    w.travel_to(id, Some(s.shop), Purpose::Shop(Resource::Goods));
    assert!(matches!(w.citizens[id].transit.map(|t| t.leg), Some(TransitLeg::Ferry { board, alight }) if board == s.isle && alight == s.town), "plans the crossing: {:?} ({})", w.citizens[id].transit, w.citizens[id].thought);
    assert!(matches!(w.citizens[id].activity, Activity::Traveling { purpose: Purpose::ToStop, .. }), "walks to the pier first");
    let (mut waited, mut sailed, mut there) = (false, false, false);
    let mut minds = IdleMind;
    for _ in 0..600 {
        w.tick(&mut minds);
        hold(w, id);
        match w.citizens[id].activity {
            Activity::Waiting { .. } => waited = true,
            Activity::OnFerry { from, to } => {
                assert_eq!((from, to), (s.isle, s.town));
                sailed = true;
            }
            _ => {}
        }
        if w.citizens[id].inside == Some(s.shop) {
            there = true;
            break;
        }
    }
    assert!(waited && sailed && there, "waited {waited}, sailed {sailed}, at the shop {there}: {} ({})", w.citizens[id].activity.label(), w.citizens[id].thought);
    assert!(w.ports.stats.own_trips_today >= 1 && w.ports.stats.ferry_fares_today > fares, "the crossing counted and paid");
    assert!(w.citizens[id].commute.trips[TripMode::Ferry.index()] > 0.0, "remembered as a ferry trip");
    // And home again the same way.
    w.travel_to(id, Some(s.home), Purpose::Home);
    assert!(matches!(w.citizens[id].transit.map(|t| t.leg), Some(TransitLeg::Ferry { board, alight }) if board == s.town && alight == s.isle), "home by ferry: {:?}", w.citizens[id].transit);
    let mut home = false;
    for _ in 0..600 {
        w.tick(&mut minds);
        hold(w, id);
        if w.citizens[id].inside == Some(s.home) {
            home = true;
            break;
        }
    }
    assert!(home, "home on the island: {} ({})", w.citizens[id].activity.label(), w.citizens[id].thought);
}

#[test]
fn after_the_last_boat_a_rider_waits_on_the_pier_for_the_first() {
    let mut s = isle();
    let id = islander(&mut s);
    // In town late: the boats stopped at ten.
    until(&mut s.w, 22 * 60 + 40);
    hold(&mut s.w, id);
    let w = &mut s.w;
    let door = w.building_entrance(s.shop).unwrap();
    {
        let c = &mut w.citizens[id];
        c.inside = Some(s.shop);
        c.activity = Activity::Visiting(s.shop);
        c.pos = door;
        c.prev_pos = door;
    }
    let wait = w.ferry_wait(s.town, s.isle, w.clock.minute_of_day() as u32).expect("a boat in the morning");
    assert!(wait > 6.0 * 60.0, "the first boat is hours off: {wait}");
    w.travel_to(id, Some(s.home), Purpose::Home);
    assert!(matches!(w.citizens[id].transit.map(|t| t.leg), Some(TransitLeg::Ferry { .. })), "the ferry is the only way home: {}", w.citizens[id].thought);
    let mut minds = IdleMind;
    let mut told = false;
    let mut boarded_at = None;
    for _ in 0..(10 * 60) {
        w.tick(&mut minds);
        hold(w, id);
        if w.citizens[id].thought.contains("last boat") {
            told = true;
        }
        if matches!(w.citizens[id].activity, Activity::OnFerry { .. }) {
            boarded_at = Some(w.clock.minute_of_day() as u32);
            break;
        }
    }
    assert!(told, "said the last boat had gone");
    let m = boarded_at.expect("took the first boat of the morning");
    assert!((6 * 60..8 * 60).contains(&m), "on the first boats: {m}");
}

#[test]
fn building_sites_on_the_island_get_their_materials_by_ferry() {
    let mut s = isle_with(PortKind::FerryTerminalLarge);
    let w = &mut s.w;
    assert!(w.ports.links.first().is_some_and(|l| l.cars), "two large terminals: a car ferry crossing");
    let l = lot_near(w, s.at + s.out * 140.0 + s.flow * 120.0, LandUse::Residential).expect("another island lot");
    w.build_on(l);
    let site = w.lots[l].building.unwrap();
    w.refresh_connectivity();
    assert!(w.island_supplied(site), "the island is reached by ferry");
    until(w, 7 * 60);
    let mut minds = IdleMind;
    let mut lorry = false;
    let mut loads = 0;
    for _ in 0..(3 * 1440) {
        w.tick(&mut minds);
        lorry |= w.ports.stats.lorries_ferried_today > 0;
        loads = loads.max(w.ports.stats.loads_ferried_today);
        if w.buildings.get(site).is_none_or(|b| b.construction.is_none()) {
            break;
        }
    }
    let b = &w.buildings[site];
    assert!(b.construction.as_ref().is_none_or(|c| c.blocked.is_none()), "never held up: {:?}", b.construction.as_ref().and_then(|c| c.blocked));
    assert!(b.construction.as_ref().is_none_or(|c| c.deliveries > 0), "materials reached it");
    assert!(loads > 0 && lorry, "loads crossed ({loads}) and lorries drove off the car ferry on the island");
}

#[test]
fn a_rider_aboard_when_the_city_is_saved_steps_off_after_the_load() {
    let mut s = isle();
    let id = islander(&mut s);
    let w = &mut s.w;
    w.citizens[id].inside = None;
    w.citizens[id].activity = Activity::OnFerry { from: s.isle, to: s.town };
    w.citizens[id].transit = Some(crate::transit::TransitTrip { leg: TransitLeg::Ferry { board: s.isle, alight: s.town }, target: s.shop, purpose: Purpose::Shop(Resource::Goods), since: 1, bike: false });
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    let c = &back.citizens[id];
    assert!(!matches!(c.activity, Activity::OnFerry { .. }), "set down: {}", c.activity.label());
    assert!(!back.ports.links.is_empty(), "the crossing is worked out again on load");
}

#[test]
fn the_ferry_sim_replays_the_same() {
    let run = || {
        let mut s = isle();
        let id = islander(&mut s);
        until(&mut s.w, 7 * 60 + 30);
        s.w.travel_to(id, Some(s.shop), Purpose::Shop(Resource::Goods));
        tick(&mut s.w, 400);
        let c = &s.w.citizens[id];
        (c.pos.x.to_bits(), c.pos.y.to_bits(), c.activity.label(), s.w.ports.stats.ferry_riders_today, s.w.ports.stats.own_trips_today, s.w.ports.ships.len())
    };
    assert_eq!(run(), run());
}

#[test]
fn an_island_home_suits_retirees_and_island_workers_more_than_long_commuters() {
    let s = isle();
    let w = &s.w;
    let retirees = [(70u8, 11u64, None, 300.0), (72, 12, None, 300.0)];
    let commuter = [(30u8, 11u64, Some(s.shop), 500.0)];
    let a = w.island_appeal(&retirees, s.home);
    let b = w.island_appeal(&commuter, s.home);
    assert!(a > b, "retirees {a} vs a commuter {b}");
    assert_eq!(w.island_appeal(&commuter, s.shop), 1.0, "a mainland home is no question");
}

#[test]
fn islanders_out_in_town_head_home_for_the_last_boat() {
    let mut s = isle();
    let id = islander(&mut s);
    until(&mut s.w, 19 * 60 + 30);
    let w = &mut s.w;
    let door = w.building_entrance(s.shop).unwrap();
    {
        let c = &mut w.citizens[id];
        c.inside = Some(s.shop);
        c.activity = Activity::Visiting(s.shop);
        c.pos = door;
        c.prev_pos = door;
        c.next_decision_tick = u64::MAX;
    }
    let mut minds = IdleMind;
    let mut home = false;
    for _ in 0..240 {
        w.tick(&mut minds);
        if w.citizens[id].inside == Some(s.home) {
            home = true;
            break;
        }
    }
    assert!(home, "home on the last boats: {} at {} ({})", w.citizens[id].activity.label(), w.clock.format_hhmm(), w.citizens[id].thought);
}

// ── [r18-ferries] the car ferry's real traffic ─────────────────────────

/// An islander with a car parked by their home (large terminals: a car
/// ferry runs).
fn islander_with_car(s: &mut Isle) -> (CitizenId, crate::vehicle::VehicleId) {
    let id = islander(s);
    let door = s.w.building_entrance(s.home).unwrap();
    let car = s.w.give_car_parked(id, door);
    (id, car)
}

#[test]
fn an_islanders_own_car_crosses_on_the_car_ferry() {
    let mut s = isle_with(PortKind::FerryTerminalLarge);
    assert!(s.w.ports.links.iter().any(|l| l.cars), "a car ferry crossing");
    let (id, car) = islander_with_car(&mut s);
    until(&mut s.w, 8 * 60);
    hold(&mut s.w, id);
    let w = &mut s.w;
    // The planner offers the car across (no road joins the island).
    let from = w.building_entrance(s.home).unwrap();
    let to = w.building_entrance(s.shop).unwrap();
    let q = crate::world::trips::TripQuery { from, to, target: s.shop, purpose: Purpose::Shop(Resource::Goods), allow_transit: true, allow_car: true, allow_bike: true };
    let at = w.vehicles.cars[car].spot().unwrap().pos;
    let opt = w.car_ferry_option(id, &q, car, at).expect("the car across is an option");
    assert!(matches!(opt.plan, crate::world::trips::ModePlan::CarFerry { board, alight, .. } if board == s.isle && alight == s.town), "{:?}", opt.plan);
    let fares = w.ports.stats.ferry_fares_today;
    w.leave_building(id);
    assert!(w.set_off_by_car_ferry(id, car, at, s.isle, s.town, s.shop, Purpose::Shop(Resource::Goods), from), "sets off for the ramp");
    let (mut lanes, mut deck, mut driving_on, mut there) = (false, false, false, false);
    let mut minds = IdleMind;
    for _ in 0..900 {
        w.tick(&mut minds);
        hold(w, id);
        if let Some(q) = w.ports.car_queue.iter().find(|q| matches!(q.who, crate::ports::Crossing::Resident { citizen, .. } if citizen == id)) {
            assert_eq!((q.at, q.to), (s.isle, s.town));
            if q.aboard {
                deck = true;
            } else {
                lanes = true;
                assert_eq!(w.vehicles.cars[car].spot().map(|s| s.kind), Some(crate::vehicle::ParkKind::Ferry), "parked in the lanes");
            }
        }
        if deck && matches!(w.citizens[id].activity, Activity::Driving { .. }) {
            driving_on = true;
        }
        if w.citizens[id].inside == Some(s.shop) {
            there = true;
            break;
        }
    }
    assert!(lanes && deck && driving_on && there, "lanes {lanes}, deck {deck}, drove on {driving_on}, at the shop {there}: {} ({})", w.citizens[id].activity.label(), w.citizens[id].thought);
    assert!(w.ports.stats.resident_cars_ferried_today >= 1 && w.ports.stats.ferry_fares_today >= fares + crate::ports::CAR_FERRY_FARE, "carried and paid");
    let spot = w.vehicles.cars[car].spot().copied().expect("parked in town");
    assert!(spot.pos.distance(to) < spot.pos.distance(from) && spot.kind != crate::vehicle::ParkKind::Ferry, "the car is in town now: {:?}", spot);
    assert!(w.ports.car_queue.is_empty() && w.ports.car_bound.is_empty());
}

#[test]
fn an_emergency_unit_crosses_by_car_ferry_at_once() {
    let mut s = isle_with(PortKind::FerryTerminalLarge);
    // Out of hours: the boats have stopped, but an emergency gets one.
    until(&mut s.w, 23 * 60);
    let w = &mut s.w;
    let start = w.building_entrance(s.shop).unwrap();
    let uid = w.services.units.insert(crate::services::Unit { kind: crate::services::UnitKind::Ambulance, station: s.shop, number: 1, state: crate::services::UnitState::Returning, car: None, incident: None, pos: start, heading: 0.0, hospital: None, patrol_until: 0, leaving: false, packing_until: 0 });
    let lot = w.building_lot(s.home).unwrap();
    let dest = w.lot_access(lot).expect("the island home's street");
    let here = w.roads.nearest_street(start).map(|(seg, _, q)| (seg, q)).unwrap();
    assert!(w.siren_route(here, dest).is_none(), "no road to the island");
    assert!(w.drive_unit(uid, dest, true), "on the road to the ramp");
    assert!(w.ports.ramp_units.iter().any(|r| r.unit == uid && r.board == s.town && r.alight == s.isle));
    let (mut lanes, mut over, mut extra, mut ferried) = (false, false, false, false);
    let mut minds = IdleMind;
    for _ in 0..400 {
        w.tick(&mut minds);
        // (Seen as it happens: the day's counters start fresh at midnight, [RS3].)
        extra |= w.ports.stats.extra_sailings_today >= 1 && w.ports.stats.extra_sailing_cost_today > 0.0;
        ferried |= w.ports.stats.units_ferried_today >= 1;
        if w.ports.car_queue.iter().any(|q| !q.aboard && matches!(q.who, crate::ports::Crossing::Unit { unit, .. } if unit == uid)) {
            lanes = true;
        }
        let u = &w.services.units[uid];
        let p = u.car.and_then(|c| w.traffic.cars.get(c)).map_or(u.pos, |c| c.pos);
        if ferried && p.distance(dest.1) < p.distance(start) && u.car.is_some() {
            over = true;
            break;
        }
    }
    assert!(lanes && over, "in the lanes {lanes}, driving on the island {over}");
    assert!(extra, "an extra sailing, paid for");
}

#[test]
fn two_crossings_when_no_boat_goes_straight_there() {
    let mut s = isle();
    let w = &mut s.w;
    // A second island down the river with its own terminal and street.
    let (p, flow, n, width) = river_spot(w);
    let along = p + flow * 650.0;
    let isle2 = bank(w, along, flow, -n, width, PortKind::FerryTerminal, [LandUse::Residential, LandUse::Residential]);
    w.refresh_port_links();
    w.refresh_connectivity();
    let from = w.building_entrance(s.home).unwrap();
    let to = w.building_entrance(isle2).unwrap();
    until(w, 9 * 60);
    // No boat between the two islands: only by way of the town.
    w.ports.links.retain(|l| l.other(s.isle) != Some(isle2));
    let plan = w.plan_ferry_trip(CitizenId::default(), from, to, &|_| 0).expect("two crossings by the town");
    assert_eq!((plan.board, plan.alight), (s.isle, s.town), "the first boat to town: {plan:?}");
    let direct = w.plan_ferry_trip(CitizenId::default(), from, w.building_entrance(s.shop).unwrap(), &|_| 0).unwrap();
    assert!(plan.sail > direct.sail, "both sailings counted: {} vs {}", plan.sail, direct.sail);
}

#[test]
fn a_network_beside_a_terminal_is_served_by_it() {
    let mut s = isle();
    let w = &mut s.w;
    // A path of its own a few metres from the island terminal's gate,
    // joined to nothing (Harvey's Neo York "Ironbank" side, in small).
    let gate = w.building_entrance(s.isle).unwrap();
    let a = gate + s.flow * 40.0 + s.out * 10.0;
    w.add_path(&[a, a + s.flow * 30.0]);
    w.refresh_port_links();
    w.refresh_connectivity();
    let mid = a + s.flow * 15.0;
    let c = w.walk_comp_at(mid).expect("the path is a network");
    assert_ne!(Some(c), w.walk_comp_at(gate), "not the gate's own network");
    assert!(w.terminal_comps(s.isle).contains(&c), "the terminal serves it: {:?}", w.terminal_comps(s.isle));
    let plan = w.plan_ferry_trip(CitizenId::default(), mid, w.building_entrance(s.shop).unwrap(), &|_| 0);
    assert!(plan.is_some_and(|p| p.board == s.isle), "the ferry serves it: {plan:?}");
    assert!(w.connectivity.islands.iter().any(|i| i.comp == c), "an island, not stranded");
}

#[test]
fn the_next_boat_knows_a_crowd_on_the_pier() {
    let mut s = isle();
    until(&mut s.w, 10 * 60);
    let w = &mut s.w;
    // A crowd on the island pier for town.
    let stop = w.pier_spot(s.isle, 1).unwrap();
    for k in 0..crate::world::islands::EXTRA_SAILING_CROWD {
        let door = w.building_entrance(s.home).unwrap();
        let mut c = Citizen::newcomer(format!("Rider {k}"), 0x5EED + k as u64, 30, Some(s.home), None, door, w.clock.tick);
        c.pos = stop;
        c.activity = Activity::Waiting { at: stop };
        c.transit = Some(crate::transit::TransitTrip { leg: TransitLeg::Ferry { board: s.isle, alight: s.town }, target: s.shop, purpose: Purpose::Shop(Resource::Goods), since: w.clock.tick, bike: false });
        c.next_decision_tick = u64::MAX;
        w.citizens.insert(c);
    }
    let net = w.water_net();
    let info = w.line_infos(&net, s.isle).into_iter().find(|i| i.end == crate::world::ferry_routes::LineEnd::Terminal(s.town)).unwrap();
    assert_eq!(info.waiting, crate::world::islands::EXTRA_SAILING_CROWD);
    assert_ne!(info.next_why, crate::world::ferry_routes::Sailing::Turn, "called or extra: {:?}", info.next_why);
}

#[test]
fn a_unit_whose_ferry_terminal_goes_is_not_on_scene_at_the_ramp() {
    // [RS5] The far terminal is bulldozed while an ambulance drives to the
    // ramp for an island call: it must not "arrive" at the ramp.
    let mut s = isle_with(PortKind::FerryTerminalLarge);
    until(&mut s.w, 23 * 60);
    let w = &mut s.w;
    let start = w.building_entrance(s.shop).unwrap();
    let uid = w.services.units.insert(crate::services::Unit { kind: crate::services::UnitKind::Ambulance, station: s.shop, number: 1, state: crate::services::UnitState::Responding, car: None, incident: None, pos: start, heading: 0.0, hospital: None, patrol_until: 0, leaving: false, packing_until: 0 });
    let iid = w.open_incident(crate::services::IncidentKind::Medical, s.home, None, None, 0);
    {
        let i = w.services.incident_mut(iid).unwrap();
        i.stage = crate::services::Stage::Dispatched;
        i.unit = Some(uid);
    }
    w.services.units[uid].incident = Some(iid);
    let lot = w.building_lot(s.home).unwrap();
    let dest = w.lot_access(lot).expect("the island home's street");
    assert!(w.drive_unit(uid, dest, true), "on the road to the ramp");
    assert!(w.ports.ramp_units.iter().any(|r| r.unit == uid));
    w.bulldoze_building(s.isle).expect("the island terminal bulldozed");
    let mut minds = IdleMind;
    for _ in 0..400 {
        w.tick(&mut minds);
        if !w.ports.ramp_units.iter().any(|r| r.unit == uid) {
            break;
        }
    }
    assert!(!w.ports.ramp_units.iter().any(|r| r.unit == uid), "it reached the ramp");
    assert_ne!(w.services.units[uid].state, crate::services::UnitState::OnScene, "not on scene at the ramp");
    let i = w.services.incident(iid).unwrap();
    assert!(i.arrived.is_none() && i.stage != crate::services::Stage::OnScene, "no arrival booked: {:?}", i.stage);
}

#[test]
fn the_car_lanes_empty_when_the_crossing_stops_running() {
    // [RS2] A unit in the lanes for a crossing with no car link (or waiting
    // far too long) leaves them, and brings no endless extra sailings.
    let mut s = isle_with(PortKind::FerryTerminalLarge);
    until(&mut s.w, 23 * 60);
    let w = &mut s.w;
    let start = w.building_entrance(s.shop).unwrap();
    let uid = w.services.units.insert(crate::services::Unit { kind: crate::services::UnitKind::Ambulance, station: s.shop, number: 1, state: crate::services::UnitState::Returning, car: None, incident: None, pos: start, heading: 0.0, hospital: None, patrol_until: 0, leaving: false, packing_until: 0 });
    let lot = w.building_lot(s.home).unwrap();
    let dest = w.lot_access(lot).expect("the island home's street");
    let queued = |since: u64| crate::ports::QueuedCar { at: s.town, to: s.isle, since, who: crate::ports::Crossing::Unit { unit: uid, dest, siren: true }, aboard: false, ship: None };
    let in_lanes = |w: &World| w.ports.car_queue.iter().any(|q| matches!(q.who, crate::ports::Crossing::Unit { unit, .. } if unit == uid));
    let tick = w.clock.tick;
    w.ports.car_queue.push(queued(tick));
    let port = w.ports.port_of(s.town).unwrap().clone();
    let queues = w.ferry_demand();
    assert_eq!(w.sailing_gap(&port, s.town, 23 * 60, &queues).map(|g| g.0), Some(0), "a boat at once while the crossing runs");
    w.car_queue_after_load();
    assert!(in_lanes(w), "still waiting while the crossing runs");
    // The water route goes (the link with it): no boat called, out of the lanes.
    let links = std::mem::take(&mut w.ports.links);
    assert_eq!(w.sailing_gap(&port, s.town, 23 * 60, &queues), None, "no boat out of hours for a crossing that does not run");
    w.car_queue_after_load();
    assert!(!in_lanes(w), "out of the lanes");
    assert!(w.services.units.get(uid).is_none_or(|u| u.incident.is_none() && u.state != crate::services::UnitState::Responding), "off the call");
    // With the link back, a unit waiting more than six hours gives up too.
    w.ports.links = links;
    w.ports.car_queue.push(queued(tick - 7 * 60));
    w.car_queue_after_load();
    assert!(!in_lanes(w), "gave up after hours in the lanes");
}

#[test]
fn a_unit_eight_hours_on_the_road_to_a_ramp_sets_off_again() {
    // [RS5] (r19-fix5) Its ramp entry is dropped after 8 h: the unit gives
    // the crossing up and is routed afresh, instead of driving on to the
    // ramp with no entry and being "on scene" there.
    let mut s = isle_with(PortKind::FerryTerminalLarge);
    until(&mut s.w, 23 * 60);
    let w = &mut s.w;
    let start = w.building_entrance(s.shop).unwrap();
    let uid = w.services.units.insert(crate::services::Unit { kind: crate::services::UnitKind::Ambulance, station: s.shop, number: 1, state: crate::services::UnitState::Responding, car: None, incident: None, pos: start, heading: 0.0, hospital: None, patrol_until: 0, leaving: false, packing_until: 0 });
    let lot = w.building_lot(s.home).unwrap();
    let dest = w.lot_access(lot).expect("the island home's street");
    assert!(w.drive_unit(uid, dest, true), "on the road to the ramp");
    let old_car = w.services.units[uid].car.expect("driving");
    // Eight hours and more on the way.
    let tick = w.clock.tick;
    for r in w.ports.ramp_units.iter_mut().filter(|r| r.unit == uid) {
        r.since = tick - 8 * 60 - 1;
    }
    w.car_queue_after_load();
    assert!(!w.traffic.cars.contains_key(old_car), "the old drive is over");
    let u = &w.services.units[uid];
    assert!(u.car.is_some_and(|c| c != old_car) || u.state != crate::services::UnitState::Responding, "set off again, or home: {:?}", u.state);
    // If it heads for the ramp again, it is a fresh entry: the ramp knows it.
    if let Some(c) = u.car {
        assert!(w.services.unit_of_car(c) == Some(uid));
        assert!(w.ports.ramp_units.iter().filter(|r| r.unit == uid).all(|r| r.since == tick), "a fresh ramp entry, not the stale one");
    }
}

/// [r19-fix7] SR1: with civic sites on, a terminal placed on an island is a
/// building site that does not yet link the island; its builders come by
/// water, so it is never held as "builders can't reach".
#[test]
fn a_ferry_terminal_site_on_an_island_is_not_held_for_want_of_a_road() {
    let mut w = World::new(WorldConfig { emergencies: false, civic_sites: true, landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
    w.economy.treasury = 1_000_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let town = bank(&mut w, p, flow, n, width, PortKind::FerryTerminal, [LandUse::Residential, LandUse::Commercial]);
    let isle = bank(&mut w, p, flow, -n, width, PortKind::FerryTerminal, [LandUse::Residential, LandUse::Residential]);
    w.refresh_port_links();
    w.refresh_connectivity();
    assert!(w.buildings[isle].is_civic_site(), "a terminal opens as a building site");
    assert!(!w.island_supplied(isle), "the island is not linked while its terminal is a site");
    // The city's way in: the town bank's street.
    let (seg, _) = w.truck_stop(town).expect("the town terminal is on a street");
    let node = w.roads.segment(seg).a;
    let nets: std::collections::HashSet<u32> = w.drive_component(node).into_iter().collect();
    assert!(!nets.is_empty());
    assert!(w.builders_reach(town, &nets), "the town terminal is on the city's streets");
    assert!(w.builders_reach(isle, &nets), "the island terminal is built from the water");
}

/// [r25-flags] (PT30-9, Harvey: "these people are waiting in the water
/// beside the pier instead of on it") Riders wait on the pier's deck: well
/// in from its edges, on both sides of its middle (they stood in one file
/// on the edge: the side came from four bits of a hash read as 24), and
/// the renderer is told the deck's height there (it stood them on the
/// water under the deck).
#[test]
fn riders_wait_on_the_pier_not_beside_it() {
    for kind in [PortKind::FerryTerminal, PortKind::FerryTerminalLarge] {
        let mut s = isle_with(kind);
        s.w.relief = true;
        let w = &s.w;
        let port = w.ports.port_of(s.isle).unwrap().clone();
        let [root, tip] = port.pier;
        let (len, width) = kind.pier();
        let axis = (tip - root).normalize();
        let (mut left, mut right) = (0, 0);
        for who in 0..400u64 {
            let p = w.pier_spot(s.isle, who).unwrap();
            let t = (p - root).dot(axis);
            let side = (p - root).dot(port.along);
            assert!(t > 1.0 && t < len - 1.0, "along the pier: {t} of {len}");
            assert!(side.abs() <= width * 0.5 - crate::world::islands::PIER_EDGE_CLEAR + 0.01, "{side} from the middle of a {width} m pier");
            assert!(port.on_pier(p));
            if side < -0.25 {
                left += 1
            } else if side > 0.25 {
                right += 1
            }
            if w.relief && !w.landscape.is_flat() {
                // [r25-viewdeck] Or on the bank where it stands higher.
                assert_eq!(w.pier_deck_at(p), Some(port.deck_height().max(w.ground_height(p))), "on the deck");
            }
        }
        assert!(left > 100 && right > 100, "spread over the deck: {left} left, {right} right");
        // Beside the pier is not on it.
        let beside = root.lerp(tip, 0.5) + port.along * (width * 0.5 + 1.5);
        assert!(!port.on_pier(beside) && w.pier_deck_at(beside).is_none());
        // Someone waiting there is drawn on the deck.
        if w.relief && !w.landscape.is_flat() {
            let stop = w.pier_spot(s.isle, 7).unwrap();
            let door = w.building_entrance(s.home).unwrap();
            let mut c = Citizen::newcomer("Rider".into(), 0x5EED, 30, Some(s.home), None, door, w.clock.tick);
            c.pos = stop;
            c.activity = Activity::Waiting { at: stop };
            assert_eq!(w.walker_way_height(&c, stop), Some(port.deck_height()));
            assert!(port.deck_height() > w.surface_height(stop) + 0.3, "the deck is over the water");
        }
    }
}

/// [r25-viewdeck] (r25-flags review) At the pier's root the bank can stand
/// above the deck: whoever stands there is on the higher of the two, not
/// sunk into the bank at the deck's height.
#[test]
fn the_pier_root_stands_on_the_bank_where_it_is_higher() {
    let mut s = isle_with(PortKind::FerryTerminal);
    s.w.relief = true;
    if s.w.landscape.is_flat() {
        return;
    }
    let pid = s.w.ports.ports.iter().find(|(_, p)| p.building == Some(s.isle)).map(|(id, _)| id).unwrap();
    let port = s.w.ports.ports[pid].clone();
    let deck = port.deck_height();
    let [root, tip] = port.pier;
    let axis = (tip - root).normalize();
    // Along the deck: the higher of the deck and the ground, everywhere.
    for k in 0..=20 {
        let p = root.lerp(tip, k as f32 / 20.0);
        let want = deck.max(s.w.ground_height(p));
        assert_eq!(s.w.pier_deck_at(p), Some(want), "at {k}/20 along");
    }
    // A pier whose root runs up onto the bank, where the ground stands
    // over the deck: the root is the ground's height.
    let inland = (1..80).map(|m| root - axis * m as f32).find(|p| s.w.ground_height(*p) > deck + 0.3);
    let Some(high) = inland else { return };
    s.w.ports.ports[pid].pier[0] = high;
    let ground = s.w.ground_height(high);
    assert_eq!(s.w.pier_deck_at(high), Some(ground), "on the bank, not {deck} under it");
    assert!(ground > deck);
}

/// [r25-viewdeck] (PT30-4, Harvey: "usually they have some commercial
/// space in the ground floor") A ferry terminal is let in two ground-floor
/// units, a cafe and a kiosk, at real sizes; a business let one sells to
/// the riders who come to wait for the boat.
#[test]
fn a_ferry_terminal_lets_a_cafe_and_a_kiosk_that_sell_to_its_riders() {
    use crate::buildings::Occupant;
    use crate::market::{Business, BusinessKind, Resource};
    let mut s = isle_with(PortKind::FerryTerminal);
    let w = &mut s.w;
    w.plan_units(s.town, false);
    let units = w.buildings[s.town].units.clone();
    assert_eq!(units.len(), 2, "a cafe and a kiosk");
    assert!(units.iter().all(|u| u.shopfront && u.vacant() && u.lo == 0 && u.hi == 0));
    assert!((units[0].area - 48.0).abs() < 0.1 && (units[1].area - 16.0).abs() < 0.1);
    let jobs = w.buildings[s.town].jobs;
    assert!(jobs > 0, "the terminal keeps its own staff");
    // The menu for its units: a cafe's trades and a kiosk's.
    let cafe = w.open_tenant(s.town, 0, Business::new(BusinessKind::Cafe, units[0].jobs), None).expect("let");
    assert_eq!(w.buildings[s.town].units[0].occupant, Occupant::Tenant(cafe));
    assert_eq!(w.buildings[s.town].jobs, jobs, "the terminal's own jobs untouched");
    // It pays rent for its 48 m², and the terminal is the city's: the rent
    // goes to the treasury (r25-viewdeck review: it went to the private
    // landlords' pool).
    assert!(w.shop_rent(cafe) > 0.0, "a tenant in a terminal pays rent");
    assert!(w.city_owns(s.town));
    w.buildings[cafe].business_mut().unwrap().add(Resource::BakedGoods, 200.0);
    w.clock.tick = 10 * 60;
    let door = w.building_entrance(s.home).unwrap();
    let mut sold = 0;
    for k in 0..60u64 {
        let mut c = Citizen::newcomer(format!("Rider {k}"), 0xF00D + k * 7919, 30, Some(s.home), None, door, w.clock.tick);
        c.savings = 500.0;
        let id = w.citizens.insert(c);
        let before = w.buildings[cafe].business().unwrap().stock_of(Resource::BakedGoods);
        w.ferry_concession(id, s.town);
        if w.buildings[cafe].business().unwrap().stock_of(Resource::BakedGoods) < before {
            sold += 1;
        }
        w.clock.tick += 1;
    }
    assert!((5..=35).contains(&sold), "about a third of riders buy something: {sold} of 60");
    // Not at another terminal's cafe, nor when it is shut.
    let mut none = 0;
    for k in 0..30u64 {
        let c = Citizen::newcomer(format!("Late {k}"), 0xBEEF + k, 30, Some(s.home), None, door, w.clock.tick);
        let id = w.citizens.insert(c);
        let before = w.buildings[cafe].business().unwrap().stock_of(Resource::BakedGoods);
        w.ferry_concession(id, s.isle);
        none += usize::from(w.buildings[cafe].business().unwrap().stock_of(Resource::BakedGoods) < before);
    }
    assert_eq!(none, 0);
}

/// [r25-viewdeck] (r25-viewdeck review) A save from before r25-flags left
/// riders waiting in the water beside the pier, off its edge. On load
/// (`riders_onto_the_deck`) they step onto the deck, so the sim (and
/// `inspect`, and the bicycle they wheel) has them there, not only the
/// drawing. A rider held back at the gate on dry land stays put.
#[test]
fn an_old_save_rider_in_the_water_steps_onto_the_deck() {
    use crate::transit::TransitTrip;
    let mut s = isle_with(PortKind::FerryTerminal);
    s.w.relief = true;
    let port = s.w.ports.port_of(s.isle).unwrap().clone();
    let [root, tip] = port.pier;
    let width = port.kind.pier().1;
    let door = s.w.building_entrance(s.home).unwrap();
    let gate = s.w.building_entrance(s.isle).unwrap();
    let mut riders = Vec::new();
    // Off the edge by 0.5, 2 and 5 m, halfway along, either side; and one
    // at the gate.
    let spots = [root.lerp(tip, 0.5) + port.along * (width * 0.5 + 0.5), root.lerp(tip, 0.6) - port.along * (width * 0.5 + 2.0), root.lerp(tip, 0.4) + port.along * (width * 0.5 + 5.0), gate];
    for (k, at) in spots.iter().enumerate() {
        let mut c = Citizen::newcomer(format!("Old rider {k}"), 0xA11 + k as u64 * 977, 30, Some(s.home), None, door, s.w.clock.tick);
        c.pos = *at;
        c.activity = Activity::Waiting { at: *at };
        let id = s.w.citizens.insert(c);
        s.w.citizens[id].transit = Some(TransitTrip { leg: TransitLeg::Ferry { board: s.isle, alight: s.town }, target: s.shop, purpose: Purpose::Wander, since: 1, bike: false });
        riders.push(id);
    }
    for at in &spots[..3] {
        assert!(!port.on_pier(*at), "the old spot is off the deck: {at}");
    }
    s.w.riders_onto_the_deck();
    for (k, id) in riders.iter().enumerate() {
        let c = &s.w.citizens[*id];
        let Activity::Waiting { at } = c.activity else { panic!("still waiting") };
        if k < 3 {
            assert!(port.on_pier(at) && port.on_pier(c.pos), "rider {k} on the deck now: {at}");
            assert_eq!(at, s.w.pier_spot(s.isle, c.seed).unwrap());
        } else {
            assert_eq!(at, gate, "the gate queue stays at the gate");
        }
    }
}

/// [r25-viewdeck] (review: 1 of 12 terminal units let in 4 days on the
/// island city) A terminal lets its cafe and kiosk within days, on its own
/// allowance: not waiting on the town's demand for shops nor behind the
/// town's 8 lets a day.
#[test]
fn a_ferry_terminal_lets_its_units_within_days() {
    let mut s = isle_with(PortKind::FerryTerminal);
    let w = &mut s.w;
    for t in [s.town, s.isle] {
        w.plan_units(t, false);
    }
    // Whatever the market would open there (a tiny test town may carry none).
    let viable = w.shop_for_unit(s.town, 3, 1, crate::buildings::UnitRole::Shop).is_some();
    if !viable {
        return;
    }
    let vacant = |w: &World| [s.town, s.isle].iter().map(|t| w.buildings[*t].vacant_units()).sum::<usize>();
    assert_eq!(vacant(w), 4);
    // The first goes within days, whatever the town's demand for shops
    // (the tiny test town's market carries no second trade once it is
    // let: the rest stay empty, as the market decides).
    let mut days = 0;
    while vacant(w) == 4 && days < 30 {
        w.clock.tick += 1440;
        w.let_units();
        days += 1;
    }
    assert!(days <= 4, "the first unit let after {days} days");
}
