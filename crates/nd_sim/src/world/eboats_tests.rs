//! [r18-eboats] Emergency boats: a station on the water keeps one; a call
//! across the water goes by boat when the boat is quicker, by road when
//! the road is; a fireboat fights a waterfront fire and a burning boat
//! from the water; a water ambulance carries its patient to hospital; the
//! islands' cover names the quickest way.

use super::*;
use crate::boats::*;
use crate::landscape::{LandscapeParams, LandscapePreset};
use crate::mind::IdleMind;
use crate::ports::PortKind;
use crate::services::{ServiceKind, Stage, Via};
use super::eboats::ISLAND_QUICK;

/// A point on the main river near the middle, its flow, the unit vector
/// towards the middle, and its width.
fn river_spot(w: &World) -> (Vec2, Vec2, Vec2, f32) {
    let r = &w.landscape.rivers[0];
    let p = *r.points.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap();
    let (seg, _, _) = r.nearest(p);
    let flow = r.flow(seg);
    let mut n = Vec2::new(-flow.y, flow.x);
    if n.dot(-p) < 0.0 {
        n = -n;
    }
    (p, flow, n, r.width)
}

struct Town {
    w: World,
    /// The river bank point, its flow, the town's side, the width.
    p: Vec2,
    flow: Vec2,
    n: Vec2,
    width: f32,
    /// A home on the far bank (an island: a passenger ferry only).
    island_home: BuildingId,
    /// A building by the water on the far bank.
    island_front: BuildingId,
    /// A home in town, near the stations.
    town_home: BuildingId,
}

fn lot_near(w: &World, p: Vec2, lu: LandUse, front: bool) -> Option<LotId> {
    w.lots
        .iter()
        .filter(|(_, l)| l.usable() && l.land_use == lu && l.building.is_none() && (!front || l.shore.is_waterfront()))
        .min_by(|a, b| a.1.center.distance(p).total_cmp(&b.1.center.distance(p)))
        .map(|(id, _)| id)
}

/// A street on each bank with zones behind it and a strip between it and
/// the water, a passenger ferry terminal on each bank.
fn bank(w: &mut World, p: Vec2, flow: Vec2, side: Vec2, width: f32, front: LandUse) -> BuildingId {
    let road_at = p + side * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 400.0, road_at + flow * 400.0], 1, 1);
    w.add_zone(vec![road_at + side * 10.0 - flow * 380.0, road_at + side * 10.0 - flow * 20.0, road_at + side * 90.0 - flow * 20.0, road_at + side * 90.0 - flow * 380.0], LandUse::Residential);
    w.add_zone(vec![road_at + side * 10.0 + flow * 20.0, road_at + side * 10.0 + flow * 380.0, road_at + side * 90.0 + flow * 380.0, road_at + side * 90.0 + flow * 20.0], LandUse::Residential);
    // Between the street and the water, away from the terminal.
    // A quay street near the water, with lots between it and the bank.
    let edge = p + side * (width * 0.5 - 2.0);
    let quay = p + side * (width * 0.5 + 45.0);
    for (a, b, k) in [(40.0f32, 110.0f32, 1.0f32), (-40.0, -110.0, -1.0)] {
        w.add_road(&[road_at + flow * b, quay + flow * b, quay + flow * a], 1, 1);
        w.add_zone(vec![quay - side * 7.0 + flow * a, quay - side * 7.0 + flow * (b - 8.0 * k), edge + flow * (b - 8.0 * k), edge + flow * a], front);
    }
    let click = p + side * (width * 0.5 + 20.0);
    let id = w.place_port(PortKind::FerryTerminal, click).expect("a terminal on the bank");
    let [_, s1] = w.ports.port_of(id).unwrap().road_line();
    let end = road_at + flow * (s1 - road_at).dot(flow).clamp(-380.0, 380.0);
    w.add_road(&[s1, end], 1, 1);
    id
}

fn finished(w: &mut World, l: LotId) -> BuildingId {
    w.build_on(l);
    let b = w.lots[l].building.expect("built");
    w.finish_construction(b);
    b
}

fn town() -> Town {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
    w.economy.treasury = 1_000_000.0;
    w.set_waterfront_parcels(true);
    let (p, flow, n, width) = river_spot(&w);
    bank(&mut w, p, flow, n, width, LandUse::Civic);
    bank(&mut w, p, flow, -n, width, LandUse::Commercial);
    w.refresh_port_links();
    let isle_at = p - n * (width * 0.5 + 160.0);
    let hl = lot_near(&w, isle_at, LandUse::Residential, false).expect("a home lot on the island");
    let island_home = finished(&mut w, hl);
    let fl = lot_near(&w, p - n * (width * 0.5 + 20.0) + flow * 70.0, LandUse::Commercial, false).expect("a lot by the water on the island");
    let island_front = finished(&mut w, fl);
    let tl = lot_near(&w, p + n * (width * 0.5 + 160.0) + flow * 120.0, LandUse::Residential, false).expect("a home lot in town");
    let town_home = finished(&mut w, tl);
    w.refresh_port_links();
    w.refresh_connectivity();
    Town { w, p, flow, n, width, island_home, island_front, town_home }
}

/// A crewed station of `kind` on a waterfront lot in town.
fn station(t: &mut Town, kind: ServiceKind) -> BuildingId {
    let w = &mut t.w;
    let at = t.p + t.n * (t.width * 0.5 + 20.0) + t.flow * 70.0;
    let lot = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Civic && l.building.is_none() && l.shore.is_waterfront()).min_by(|a, b| a.1.center.distance(at).total_cmp(&b.1.center.distance(at))).map(|(id, _)| id).expect("a waterfront civic lot");
    let s = w.build_service(lot, kind, Tier::Mid).expect("a station on the water");
    w.finish_construction(s);
    for k in 0..6u64 {
        let door = w.building_entrance(s).unwrap();
        let mut c = Citizen::newcomer(format!("Crew {k}"), 0xC4E0 + k, 30, None, None, door, 0);
        c.work = Some(s);
        c.next_decision_tick = u64::MAX / 2;
        let id = w.citizens.insert(c);
        w.buildings[s].workers.push(id);
    }
    tick(w, 12);
    s
}

fn tick(w: &mut World, n: u32) {
    let mut minds = IdleMind;
    for _ in 0..n {
        w.tick(&mut minds);
    }
}

fn station_boat(w: &World, s: BuildingId) -> Option<BoatId> {
    w.boats.boats.iter().find(|(_, b)| b.mooring == Mooring::Station && b.dock == s).map(|(id, _)| id)
}

/// Someone at home in `b`.
fn resident(w: &mut World, b: BuildingId, seed: u64) -> CitizenId {
    let door = w.building_entrance(b).unwrap();
    let mut c = Citizen::newcomer("Rita Shore".into(), seed, 44, Some(b), None, door, w.clock.tick);
    c.inside = Some(b);
    c.activity = Activity::AtHome;
    c.next_decision_tick = u64::MAX / 2;
    let id = w.citizens.insert(c);
    w.buildings[b].residents.push(id);
    id
}

/// Run until incident `id` is resolved (or `n` ticks), noting how help
/// went and whether the boat was seen on the call.
fn run_call(w: &mut World, id: u32, n: u32) -> (Option<Via>, Vec<DutyPhase>) {
    let mut minds = IdleMind;
    let mut phases = Vec::new();
    let mut via = None;
    for _ in 0..n {
        w.tick(&mut minds);
        let Some(i) = w.services.incident(id) else { break };
        if i.stage != Stage::Reported && i.stage != Stage::Unreported && via.is_none() {
            via = Some(i.via);
        }
        for b in w.boats.boats.values() {
            if let Some(d) = b.duty.as_ref().filter(|d| d.incident == id) {
                if phases.last() != Some(&d.phase) {
                    phases.push(d.phase);
                }
            }
        }
        if !i.active() {
            break;
        }
    }
    (via, phases)
}

#[test]
fn a_station_on_the_water_keeps_a_boat_and_loses_it_with_the_station() {
    let mut t = town();
    let s = station(&mut t, ServiceKind::Police);
    let w = &mut t.w;
    let id = station_boat(w, s).expect("a police boat at the station on the water");
    let b = &w.boats.boats[id];
    assert_eq!(b.kind, BoatKind::PoliceBoat);
    assert!(w.landscape.is_water(b.berth), "it lies on the water");
    assert!(b.jetty.is_some(), "at the station's own jetty");
    assert_eq!(w.free_boats(), [0, 1, 0], "ready for a police call");
    // Not counted with the residents' boats.
    assert_eq!(w.boats.out(), 0);
    w.bulldoze_building(s).expect("bulldozed");
    tick(w, 12);
    assert!(station_boat(w, s).is_none(), "gone with its station");
}

#[test]
fn an_island_call_goes_by_boat_when_no_road_reaches_it() {
    let mut t = town();
    let s = station(&mut t, ServiceKind::Police);
    let home = t.island_home;
    let w = &mut t.w;
    resident(w, home, 0x15A1);
    let id = w.report_crime(crate::services::CrimeKind::Theft, home, None, None).expect("a crime on the island");
    let (via, phases) = run_call(w, id, 400);
    assert_eq!(via, Some(Via::Boat), "by boat: no road to the island and no car ferry");
    assert!(phases.starts_with(&[DutyPhase::Sailing, DutyPhase::Ashore, DutyPhase::OnScene]), "sailed, crew ashore, on scene: {phases:?}");
    let i = w.services.incident(id).unwrap();
    assert!(!i.active() && i.arrived.is_some(), "answered and closed: {:?}", i.outcome);
    assert!(i.unit_name.as_deref().is_some_and(|n| n.starts_with("Marine 1")), "{:?}", i.unit_name);
    assert_eq!(w.services.stats.boat_calls_today, 1);
    // Home again.
    let boat = station_boat(w, s).unwrap();
    for _ in 0..300 {
        if w.boats.boats[boat].trip.is_none() {
            break;
        }
        tick(w, 1);
    }
    let b = &w.boats.boats[boat];
    assert!(b.trip.is_none() && b.duty.is_none(), "back at its berth");
}

#[test]
fn a_call_near_the_station_goes_by_road() {
    let mut t = town();
    station(&mut t, ServiceKind::Police);
    let home = t.town_home;
    let w = &mut t.w;
    resident(w, home, 0x7A1);
    let id = w.report_crime(crate::services::CrimeKind::Theft, home, None, None).unwrap();
    let (via, _) = run_call(w, id, 200);
    assert_eq!(via, Some(Via::Road), "the road is quicker on the station's own bank");
}

#[test]
fn a_fireboat_fights_a_waterfront_fire_from_the_water() {
    let mut t = town();
    let s = station(&mut t, ServiceKind::Fire);
    let front = t.island_front;
    let w = &mut t.w;
    let id = w.start_fire(front).expect("a fire on the island's waterfront");
    let (via, phases) = run_call(w, id, 600);
    assert_eq!(via, Some(Via::Boat));
    assert!(phases.contains(&DutyPhase::Fighting), "monitors on it from the water: {phases:?}");
    let i = w.services.incident(id).unwrap();
    assert!(!i.active(), "the fire is over: {:?} at {:.2}", i.stage, i.intensity);
    assert_eq!(i.outcome, Some(crate::services::Outcome::Extinguished), "put out");
    assert!(w.buildings.contains_key(front), "the building stands");
    let _ = s;
}

#[test]
fn a_water_ambulance_takes_an_island_patient_to_its_hospital() {
    let mut t = town();
    let h = station(&mut t, ServiceKind::Health);
    let home = t.island_home;
    let w = &mut t.w;
    let p = resident(w, home, 0xA1B);
    let id = w.fall_ill(p).expect("taken ill on the island");
    let (via, phases) = run_call(w, id, 600);
    assert_eq!(via, Some(Via::Boat));
    assert!(phases.contains(&DutyPhase::Rejoining) && phases.contains(&DutyPhase::Returning), "carried down to the boat and home: {phases:?}");
    let i = w.services.incident(id).unwrap();
    assert_eq!(i.outcome, Some(crate::services::Outcome::Admitted), "{:?}", i.outcome);
    assert!(w.services.admissions.iter().any(|a| a.citizen == p && a.hospital == h), "in a bed at its hospital");
}

#[test]
fn a_burning_boat_out_on_the_water_gets_the_fireboat() {
    let mut t = town();
    station(&mut t, ServiceKind::Fire);
    let w = &mut t.w;
    // A runabout lying out in the river, out on a trip.
    let at = t.p + t.flow * 40.0;
    assert!(w.landscape.is_water(at));
    let owner = w.households.insert(crate::citizens::Household { money: 1e5, ..Default::default() });
    let dock = t.island_front;
    let trip = Trip { purpose: crate::boats::Purpose::Cruise, to: "the river".into(), path: vec![at, at + t.flow * 30.0], turn_by: u64::MAX, stay: 500, leg: Leg::Stay, ..Default::default() };
    let boat = w.boats.boats.insert(Boat { kind: BoatKind::Runabout, name: "Sea Breeze".into(), owner, dock, berth: at, seed: 5, trip: Some(trip), ..Default::default() });
    w.boats.synced_day = Some(u64::MAX);
    w.boats.key = w.boats_key();
    let id = w.start_boat_fire(boat).expect("a fire aboard");
    let (via, phases) = run_call(w, id, 600);
    assert_eq!(via, Some(Via::Boat), "only a fireboat reaches it");
    assert!(phases.contains(&DutyPhase::Fighting), "alongside, monitors on: {phases:?}");
    let i = w.services.incident(id).unwrap();
    assert!(!i.active());
    assert!(w.services.fires().next().is_none(), "no building was ever on fire");
}

#[test]
fn island_cover_names_the_quickest_way() {
    let mut t = town();
    tick(&mut t.w, 2);
    let before = t.w.island_cover();
    assert!(!before.is_empty(), "the far bank is an island");
    assert!(before[0].best.iter().all(|b| b.is_none()), "nothing reaches it yet: {:?}", before[0].best);
    assert_eq!(before[0].slow(), vec![0, 1, 2]);
    station(&mut t, ServiceKind::Police);
    let after = t.w.island_cover();
    let (m, via) = after[0].best[1].expect("police reach it by boat");
    assert_eq!(via, Via::Boat);
    assert!(m < ISLAND_QUICK, "quickly: {m:.1} min");
    assert_eq!(after[0].slow(), vec![0, 2], "still no fire or ambulance cover");
}

#[test]
fn without_emergency_boats_nothing_changes() {
    let mut t = town();
    t.w.config.emergency_boats = false;
    station(&mut t, ServiceKind::Police);
    let w = &t.w;
    assert!(w.boats.boats.values().all(|b| b.mooring != Mooring::Station), "no boats when they are off");
}


#[test]
fn a_support_fireboat_there_first_counts_as_answered_by_water() {
    // [RS11] An engine is on its way (Dispatched, by road); a support
    // fireboat that reaches the fire first books the arrival by boat.
    let mut t = town();
    station(&mut t, ServiceKind::Fire);
    let front = t.island_front;
    let w = &mut t.w;
    let id = w.start_fire(front).expect("a fire on the waterfront");
    {
        let i = w.services.incident_mut(id).unwrap();
        i.stage = Stage::Dispatched;
        i.dispatched = Some(w.clock.tick);
        i.reported = Some(w.clock.tick);
        i.via = Via::Road;
    }
    let o = w.boat_offer(id, None).expect("the fireboat can reach it");
    let boat = o.boat;
    w.send_boat(id, o, None, true);
    assert!(w.boats.boats[boat].duty.as_ref().is_some_and(|d| d.support));
    let mut minds = IdleMind;
    for _ in 0..300 {
        w.tick(&mut minds);
        if w.services.incident(id).is_some_and(|i| i.arrived.is_some()) {
            break;
        }
    }
    let i = w.services.incident(id).unwrap();
    assert!(i.arrived.is_some(), "the boat got there");
    assert_eq!(i.via, Via::Boat, "answered by water");
}
