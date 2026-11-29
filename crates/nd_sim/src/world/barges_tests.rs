//! [r22-islands] Works barges: a building site on an island with no road
//! and no ferry yet gets its loads by barge from the quay in town.

use super::*;
use crate::boats::{BoatKind, Mooring};
use crate::landscape::{LandscapeParams, LandscapePreset};
use crate::mind::IdleMind;
use crate::ports::PortKind;
use crate::world::barges::BargePhase;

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
    // Run: its loads come by barge, and the site builds.
    let mut minds = IdleMind;
    let mut saw = (false, false, false);
    for _ in 0..(4 * 1440) {
        w.tick(&mut minds);
        for b in w.boats.boats.values().filter(|b| b.mooring == Mooring::Works) {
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
