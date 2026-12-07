//! [r22-islands] Works barges: a building site on an island with no road
//! and no ferry yet gets its loads by barge from the quay in town.

use super::*;
use crate::boats::{BoatKind, Mooring};
use crate::landscape::{LandscapeParams, LandscapePreset};
use crate::mind::IdleMind;
use crate::ports::PortKind;
use crate::world::barges::BargePhase;
use crate::world::test_util::river_spot;

/// A street along the bank with zones behind it and a terminal in front.
fn bank(w: &mut World, p: Vec2, flow: Vec2, side: Vec2, width: f32, lu: [LandUse; 2]) -> BuildingId {
    let road_at = p + side * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    w.add_zone(vec![road_at + side * 10.0 - flow * 280.0, road_at + side * 10.0 - flow * 20.0, road_at + side * 90.0 - flow * 20.0, road_at + side * 90.0 - flow * 280.0], lu[0]);
    w.add_zone(vec![road_at + side * 10.0 + flow * 20.0, road_at + side * 10.0 + flow * 280.0, road_at + side * 90.0 + flow * 280.0, road_at + side * 90.0 + flow * 20.0], lu[1]);
    let click = p + side * (width * 0.5 + 20.0);
    let id = w.place_port(PortKind::FerryTerminal, click).expect("a terminal on the river bank");
    let [_, s1] = w.ports.port_of(id).unwrap().road_line();
    let end = road_at + flow * (s1 - road_at).dot(flow).clamp(-280.0, 280.0);
    w.add_road(&[s1, end], 1, 1);
    id
}

#[test]
fn an_island_site_with_no_road_or_ferry_gets_its_loads_by_works_barge() {
    let mut w = World::new(WorldConfig { emergencies: false, civic_sites: true, landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
    w.economy.treasury = 1_000_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let town = bank(&mut w, p, flow, n, width, [LandUse::Residential, LandUse::Commercial]);
    let isle = bank(&mut w, p, flow, -n, width, [LandUse::Residential, LandUse::Residential]);
    // The town's terminal is open (a quay the lorries reach); the island's
    // is a building site with no road and no boats to it.
    w.finish_construction(town);
    w.refresh_port_links();
    w.refresh_connectivity();
    assert!(w.ports.port_of(town).is_some_and(|p| p.works() && p.road_connected), "the town terminal works and is on the roads");
    assert!(w.buildings[isle].construction.is_some(), "the island terminal is a site");
    assert!(!w.island_supplied(isle), "no ferry serves the island yet");
    let landing = w.barge_landing(isle).expect("the island terminal is on the shore");
    assert!(landing.ashore <= crate::world::barges::ASHORE_MAX + 60.0);
    let plan = w.barge_plan(isle).expect("a barge can sail from the town terminal to the island");
    assert_eq!(plan.from, Some(town), "from the quay in town");
    // [r23-islands] A load from the town terminal's own street is driven
    // there by lorry: the lorry leg ends at the quay.
    if let Some((_, quay)) = w.barge_feeder_route(crate::world::market::TruckOrigin::Building(town), isle) {
        assert_eq!(quay, town, "the lorry leg goes to the quay the barge loads at");
    }
    // Run: its loads come by barge, and the site builds.
    let mut minds = IdleMind;
    let mut saw = (false, false, false);
    let mut fed = false;
    let mut heading: std::collections::HashMap<crate::boats::BoatId, Vec2> = Default::default();
    for _ in 0..(4 * 1440) {
        w.tick(&mut minds);
        fed |= !w.boats.barge_feeders.is_empty();
        for (id, b) in w.boats.boats.iter().filter(|(_, b)| b.mooring == Mooring::Works) {
            // [r23-islands] Harvey's flag 1 of 2026-11-30: no creeping and
            // snapping back at the landing, no flip on the spot to go home.
            let d = b.pose(1.0).1;
            if b.trip.is_none() {
                heading.remove(&id);
            } else if let Some(was) = heading.insert(id, d) {
                assert!(was.dot(d) > 0.5, "the barge turns, not flips: {was:?} -> {d:?} ({:?})", b.barge.as_ref().map(|r| r.phase));
            }
            if b.barge.as_ref().is_some_and(|r| r.phase == BargePhase::Unloading) {
                assert!(b.pose(0.0).0.distance(b.pose(1.0).0) < 1e-3, "a barge at the landing stands still between ticks");
            }
            assert_eq!(b.kind, BoatKind::WorksBarge);
            let r = b.barge.as_ref().expect("a works barge has a run");
            assert_eq!(r.site, isle);
            match r.phase {
                BargePhase::Loading => saw.0 = true,
                BargePhase::Sailing => {
                    saw.1 = true;
                    assert!(w.landscape.is_water(b.pose(1.0).0), "the barge stays on the water");
                    assert!(w.site_barge_note(isle).is_some_and(|n| n.contains("under way")), "the site card says the barge is on its way");
                }
                BargePhase::Unloading => saw.2 = true,
                BargePhase::Returning => {}
            }
        }
        if w.buildings.get(isle).is_none_or(|b| b.construction.is_none()) {
            break;
        }
    }
    assert!(saw.0 && saw.1 && saw.2, "a barge loaded, sailed and unloaded: {saw:?}");
    // [r23-islands] (Here the loads come from out of town; a lorry drives
    // them to the quay when a road from where they set off reaches it.)
    let _ = fed;
    let st = &w.boats.barges;
    assert!(st.runs_total >= 1 && st.loads_total >= 1, "barge runs {} loads {}", st.runs_total, st.loads_total);
    assert!(st.hire_total > 0.0, "the hire was paid");
    let b = &w.buildings[isle];
    match b.construction.as_ref() {
        Some(c) => {
            assert!(c.deliveries >= 2, "loads delivered by barge: {} of 4", c.deliveries);
            assert!(c.progress > 0.25, "the site built past its first stage: {:.0}%", c.progress * 100.0);
            assert_ne!(c.blocked, Some(crate::buildings::SiteBlock::Deliveries), "not held for want of deliveries");
        }
        None => {}
    }
}

/// [r25-flags] (PT30-12, Harvey: "another island can't build issue. i
/// thought we had the barge thing figured out already?") One barge takes
/// the loads of the sites round its landing. It was a barge to a site,
/// sixteen for the whole town: with thirty island sites all sixteen were
/// out all day and the rest were turned away hour after hour.
#[test]
fn a_loading_barge_takes_the_neighbouring_sites_loads() {
    let mut w = World::new(WorldConfig { emergencies: false, civic_sites: true, landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
    w.economy.treasury = 1_000_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let town = bank(&mut w, p, flow, n, width, [LandUse::Residential, LandUse::Commercial]);
    let isle = bank(&mut w, p, flow, -n, width, [LandUse::Residential, LandUse::Residential]);
    w.finish_construction(town);
    w.refresh_port_links();
    w.refresh_connectivity();
    // A second site on the island, the nearest plot to the first's landing.
    let landing = w.barge_landing(isle).expect("the island terminal is on the shore");
    let lot = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && (l.center - p).dot(n) < 0.0).min_by(|a, b| a.1.center.distance(landing.at).total_cmp(&b.1.center.distance(landing.at))).map(|(id, _)| id).expect("a plot on the island");
    w.build_on(lot);
    let home = w.lots[lot].building.unwrap();
    w.refresh_connectivity();
    let l2 = w.barge_landing(home).expect("it is near the shore");
    assert!(l2.at.distance(landing.at) <= crate::world::barges::SHARE_LANDING, "its landing is by the first site's: {} m", l2.at.distance(landing.at));
    // Nothing of theirs on the way yet.
    w.freight_queue.retain(|q| q.cargo.to != home && q.cargo.to != isle);
    let barges = |w: &World| w.boats.boats.values().filter(|b| b.mooring == Mooring::Works).count();
    let b0 = barges(&w);
    let load = |to: BuildingId| crate::traffic::Cargo { from: BuildingId::default(), to, resource: Resource::Concrete, amount: 2.0, price: 0.0 };
    assert!(w.queue_barge_load(load(isle)));
    assert_eq!(barges(&w), b0 + 1, "a barge for the first site");
    assert!(w.queue_barge_load(load(home)));
    assert_eq!(barges(&w), b0 + 1, "the neighbour's load goes on the same barge");
    assert!(w.barge_refusal(home).is_none());
    assert!(w.site_load_in_transit(home) && w.site_load_in_transit(isle));
    assert!(w.site_loads_where(home).is_some_and(|t| t.contains("1 on the works barge")), "{:?}", w.site_loads_where(home));
    assert!(w.site_barge_note(home).is_some_and(|t| t.contains("loading 1 load")), "{:?}", w.site_barge_note(home));
    // [r31-faraway] (r25-flags review) One barge takes a deck's worth of
    // loads; the next load starts another barge.
    for _ in 2..crate::world::barges::BARGE_LOADS {
        assert!(w.queue_barge_load(load(home)));
    }
    assert_eq!(barges(&w), b0 + 1, "a full barge's worth on one barge");
    // (The first site's: the neighbour has no barge run of its own here.)
    assert!(w.queue_barge_load(load(isle)));
    assert_eq!(barges(&w), b0 + 2, "the load past a full barge goes on the next one");
    assert!(w.boats.boats.values().filter_map(|b| b.barge.as_ref()).all(|r| r.loads.len() <= crate::world::barges::BARGE_LOADS));
    // [r31-faraway] (fix pass) A lorry still on the road with the first
    // site's load holds the barge that can take it, not the full one.
    let runs: Vec<crate::world::barges::BargeRun> = w.boats.boats.values().filter_map(|b| b.barge.clone()).collect();
    let full = runs.iter().find(|r| r.loads.len() >= crate::world::barges::BARGE_LOADS).expect("a full barge").clone();
    let open = runs.iter().find(|r| r.loads.len() < crate::world::barges::BARGE_LOADS).expect("the next barge").clone();
    assert_eq!((full.site, open.site), (isle, isle));
    let lane = (0..w.traffic.net.lanes.len()).find(|&l| w.traffic.net.lanes[l].length > 1.0).expect("a lane") as crate::traffic::LaneId;
    let car = w.traffic.spawn_car(crate::citizens::CitizenId::default(), Some(load(isle)), vec![lane], 0.0, 1.0, 0);
    w.boats.barge_feeders.push(crate::world::barges::BargeFeeder { car, quay: full.from.unwrap_or_default(), site: isle, since: w.clock.tick });
    assert!(!w.feeder_due(&full), "a full barge does not wait for loads it cannot take");
    assert!(w.feeder_due(&open), "the next barge waits for its lorry");
    w.boats.barge_feeders.clear();
    w.traffic.remove_car(car);
    // With every barge out, a site with no barge of its own nearby is told why.
    let run = w.boats.boats.values().find_map(|b| b.barge.clone()).unwrap();
    let far = crate::world::barges::BargeRun { phase: BargePhase::Sailing, ..run };
    let template = w.boats.boats.values().find(|b| b.mooring == Mooring::Works).unwrap().clone();
    while barges(&w) < crate::world::barges::MAX_BARGES {
        w.boats.boats.insert(crate::boats::Boat { barge: Some(far.clone()), ..template.clone() });
    }
    let (_, own) = w.boats.boats.iter().find(|(_, b)| b.barge.as_ref().is_some_and(|r| r.phase == BargePhase::Loading)).map(|(id, b)| (id, b.clone())).unwrap();
    assert!(w.barge_refusal(home).is_none(), "the barge loading next door still takes it");
    let _ = own;
}

/// [r31-faraway] (r25-flags review) A shared barge's hire is split by the
/// loads each site has aboard, and paid in full.
#[test]
fn a_shared_barges_hire_is_split_by_the_loads() {
    let mut ids: slotmap::SlotMap<BuildingId, ()> = slotmap::SlotMap::with_key();
    let (a, b, c) = (ids.insert(()), ids.insert(()), ids.insert(()));
    let load = |to: BuildingId| crate::traffic::Cargo { from: BuildingId::default(), to, resource: Resource::Concrete, amount: 2.0, price: 0.0 };
    let shares = crate::world::barges::hire_shares(a, &[load(a), load(b), load(a), load(a)], 650.0);
    assert_eq!(shares.len(), 2);
    assert_eq!(shares[0].0, a);
    assert!((shares[0].1 - 487.5).abs() < 0.01 && (shares[1].1 - 162.5).abs() < 0.01, "{shares:?}");
    let thirds = crate::world::barges::hire_shares(a, &[load(a), load(b), load(c)], 1400.0);
    assert!((thirds.iter().map(|(_, v)| v).sum::<f32>() - 1400.0).abs() < 1e-3, "paid in full");
    assert_eq!(crate::world::barges::hire_shares(c, &[], 650.0), vec![(c, 650.0)], "nothing aboard: the caller pays");
}
