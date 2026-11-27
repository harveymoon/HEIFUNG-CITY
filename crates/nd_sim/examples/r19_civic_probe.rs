//! [r19-civic] The city's own buildings go up as building sites: on a copy
//! of a city, place a clinic, a coal plant, a park (a plaza or a grand
//! park) and a rail station, then run `days` and report each site's
//! progress, when it opened, the grid's "under construction" line,
//! population and treasury each day.
//!
//! `r19_civic_probe <save.ron> [days]`. `ND_NO_PLACE=1` runs the same days
//! without placing anything (the baseline). `ND_SAVE_OUT=<path>` writes the
//! city after placing (for screenshots of the sites); `ND_SAVE_END=<path>`
//! after the run. Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::buildings::Tier;
use nd_sim::power::PowerPlantKind;
use nd_sim::services::{Placeable, ServiceKind};
use nd_sim::zoning::LandUse;
use nd_sim::{BuildingId, World};

/// The vacant (or plain grown) lots with a street, nearest the city's middle first.
fn candidates(w: &World, min_area: f32, uses: &[LandUse]) -> Vec<nd_sim::zoning::LotId> {
    let mid = {
        let n = w.citizens.len().max(1) as f32;
        w.citizens.values().map(|c| c.pos).fold(nd_sim::Vec2::ZERO, |a, p| a + p) / n
    };
    let mut v: Vec<(f32, nd_sim::zoning::LotId)> = w
        .lots
        .iter()
        .filter(|(_, l)| l.usable() && l.car_access() && l.area() >= min_area && uses.contains(&l.land_use))
        .filter(|(_, l)| l.building.is_none())
        .map(|(id, l)| (l.center.distance(mid), id))
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    v.into_iter().map(|(_, id)| id).collect()
}

fn place(w: &mut World, what: Placeable, uses: &[LandUse], min_area: f32) -> Option<BuildingId> {
    for lot in candidates(w, min_area, uses).into_iter().take(200) {
        if w.placement_problem(what, lot).is_some() {
            continue;
        }
        if let Ok(id) = w.place_on_lot(what, lot) {
            let c = w.lots[w.buildings[id].lot].center;
            println!("  placed {} '{}' at ({:.0}, {:.0}): site {}, {:.1} days of work", what.label(), w.buildings[id].name, c.x, c.y, w.buildings[id].construction.is_some(), w.buildings[id].construction.as_ref().map_or(0.0, |c| c.days));
            return Some(id);
        }
    }
    println!("  no lot took {}", what.label());
    None
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let none = std::env::var("ND_NO_PLACE").is_ok();
    println!("{} day {} pop {} treasury {:.0}", if none { "BASELINE" } else if std::env::var("ND_INSTANT").is_ok() { "PLACED, OPEN AT ONCE (old rule)" } else { "PLACED" }, w.clock.day(), w.citizens.len(), w.economy.treasury);
    let mut ids: Vec<BuildingId> = Vec::new();
    // The same purse either way, so the runs compare (`ND_NO_TOPUP=1` keeps the save's).
    if std::env::var("ND_NO_TOPUP").is_err() {
        w.grant_treasury(400_000.0 - w.economy.treasury.min(400_000.0));
    }
    // `ND_INSTANT=1`: the old rule (everything placed opens at once), for
    // the before/after comparison on the same placements.
    if std::env::var("ND_INSTANT").is_ok() {
        w.config.civic_sites = false;
    }
    if !none {
        let t0 = w.economy.treasury;
        let any = [LandUse::Civic, LandUse::Commercial, LandUse::Residential, LandUse::Industrial, LandUse::Entertainment];
        ids.extend(place(&mut w, Placeable::Service(ServiceKind::Health, Tier::Low), &any, 420.0));
        ids.extend(place(&mut w, Placeable::Plant(PowerPlantKind::Coal), &[LandUse::Industrial], 600.0));
        ids.extend(place(&mut w, Placeable::Service(ServiceKind::Monument, Tier::Mid), &any, 420.0));
        ids.extend(place(&mut w, Placeable::Service(ServiceKind::GrandPark, Tier::Mid), &any, 300.0));
        ids.extend(place(&mut w, Placeable::Rail(nd_sim::rail::RailFacility::Station), &any, 300.0));
        println!("  treasury paid {:.0} for {} placements", t0 - w.economy.treasury, ids.len());
        if let Ok(p) = std::env::var("ND_SAVE_OUT") {
            std::fs::write(&p, w.to_save_ron().expect("ron")).expect("save");
        }
    }
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for _ in 0..days {
        let t0 = w.economy.treasury;
        for _ in 0..1440 {
            w.tick(&mut minds);
        }
        let (mw, opens) = w.power_under_construction();
        println!("day {} pop {} treasury {:.0} (day {:+.0}) | grid supply {:.0} MW, {mw:.0} MW under construction{}", w.clock.day(), w.citizens.len(), w.economy.treasury, w.economy.treasury - t0, w.economy.power.supply_mw, opens.map_or(String::new(), |d| format!(", opens day {}", d + 1)));
        let flows: Vec<String> = nd_sim::economy::Flow::ALL.iter().zip(w.economy.ledger.yesterday.iter()).filter(|(_, v)| v.abs() >= 1.0).map(|(f, v)| format!("{} {:+.0}", f.label(), v)).collect();
        println!("    books: {}", flows.join(", "));
        let (items, rest) = nd_sim::economy::Ledger::items_of(&w.economy.ledger.items_yesterday, &w.economy.ledger.yesterday, nd_sim::economy::Flow::ServiceUpkeep);
        let top: Vec<String> = items.iter().take(8).map(|e| format!("{:?} {:+.0}", e.item, e.amount)).collect();
        println!("    service upkeep items: {} (not itemised {rest:+.0})", top.join("; "));
        for &id in &ids {
            let Some(b) = w.buildings.get(id) else { continue };
            let state = match (&b.demolition, &b.construction) {
                (Some(d), _) => format!("clearing {:.0}%", d.progress * 100.0),
                (None, Some(c)) => format!("site {:.0}% ({} of 4 deliveries, builder {})", c.progress * 100.0, c.deliveries, c.contract.as_ref().map_or("none yet", |k| if k.local().is_some() { "local" } else { "out of town" })),
                (None, None) => format!("OPEN, {} jobs, {} staff", b.jobs, b.workers.len()),
            };
            println!("    {}: {state}", b.name);
        }
    }
    if let Ok(p) = std::env::var("ND_SAVE_END") {
        std::fs::write(&p, w.to_save_ron().expect("ron")).expect("save");
    }
}
