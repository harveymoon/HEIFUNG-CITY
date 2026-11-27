//! [r18-eboats] A day (or more) on a copy of a city, for the emergency
//! boats before/after: population, treasury, calls answered by road, car
//! ferry, boat, air and the next town; response times on the islands by
//! kind; boat calls, fireboat help, fires aboard; each island's quickest
//! reach.
//!
//! `r18_eboats_probe <save.ron> [days]`. `ND_NO_EBOATS=1` runs with the
//! boats off (as before). `ND_EBOATS_SETUP=1` first puts a police
//! station, a fire station and a hospital on the mainland waterfront
//! nearest the islands (the same lots either way), so a city without a
//! station on the water has one. `ND_SAVE_OUT=<path>` writes the city
//! after the run. Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::buildings::Tier;
use nd_sim::services::{ServiceKind, Via};
use nd_sim::World;

fn median(v: &mut [u16]) -> Option<u16> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(v[v.len() / 2])
}

/// Stations on the mainland waterfront nearest the islands (or the
/// middle of the map when there are none).
fn setup(w: &mut World) {
    let target = w.islands().first().map_or(nd_sim::Vec2::ZERO, |i| i.center);
    let mut cands: Vec<(f32, nd_sim::zoning::LotId)> = w
        .lots
        .iter()
        .filter(|(_, l)| l.usable() && l.shore.is_waterfront() && l.car_access() && l.area() >= 500.0)
        // On water a boat can work (not a stream).
        .filter(|(_, l)| w.landscape.nearest_shore(l.center, 60.0).is_some_and(|s| nd_sim::shore::navigable(s.water.kind, s.water.width) && s.water.width > 40.0))
        .filter(|(_, l)| l.building.is_none_or(|b| w.buildings.get(b).is_some_and(|x| x.service.is_none() && x.port.is_none() && x.plant.is_none())))
        .filter(|(id, l)| !w.connectivity.island_lots.contains_key(id) && !w.connectivity.islands.iter().any(|i| l.center.x > i.lo.x - 40.0 && l.center.y > i.lo.y - 40.0 && l.center.x < i.hi.x + 40.0 && l.center.y < i.hi.y + 40.0))
        .map(|(id, l)| (l.center.distance(target), id))
        .collect();
    cands.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut placed = 0;
    for (kind, tier) in [(ServiceKind::Police, Tier::Mid), (ServiceKind::Fire, Tier::Mid), (ServiceKind::Health, Tier::Mid)] {
        while let Some((d, lot)) = (!cands.is_empty()).then(|| cands.remove(0)) {
            match w.build_service(lot, kind, tier) {
                Ok(b) => {
                    w.finish_construction(b);
                    w.refresh_connectivity();
                    if w.island_of(b).is_some() {
                        let _ = w.bulldoze_building(b);
                        continue;
                    }
                    println!("  setup: {} '{}' on the waterfront {:.0} m from the first island", kind.label(), w.buildings[b].name, d);
                    placed += 1;
                    break;
                }
                Err(_) => continue,
            }
        }
    }
    println!("  setup: {placed} stations placed");
    w.refresh_connectivity();
    for (_, b) in w.buildings.iter().filter(|(_, b)| b.service.is_some_and(|s| matches!(s.kind, ServiceKind::Police | ServiceKind::Fire | ServiceKind::Health))) {
        let lot = b.lot;
        println!("    station '{}' island_lots {:?}", b.name, w.connectivity.island_lots.get(&lot));
    }
    for (k, i) in w.connectivity.islands.iter().enumerate() {
        println!("    island {k}: {} lots, center {:?}", i.lots.len(), i.center);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let off = std::env::var("ND_NO_EBOATS").is_ok();
    w.config.emergency_boats = !off;
    w.refresh_connectivity();
    if std::env::var("ND_EBOATS_SETUP").is_ok() {
        setup(&mut w);
    }
    println!("{} day {} {:02}:{:02} pop {} treasury {:.0}", if off { "BOATS OFF" } else { "BOATS ON" }, w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    let waterfront: Vec<String> = w
        .buildings
        .iter()
        .filter(|(_, b)| b.service.is_some_and(|s| matches!(s.kind, ServiceKind::Police | ServiceKind::Fire | ServiceKind::Health)))
        .filter(|(_, b)| w.lots.get(b.lot).is_some_and(|l| l.shore.is_waterfront()))
        .map(|(_, b)| b.name.clone())
        .collect();
    println!("  stations on the water: {waterfront:?}");
    for _ in 0..12 {
        w.tick(&mut HybridMind::new(Box::new(MockBackend::default())));
    }
    for (id, b) in w.buildings.iter() {
        if let Some(why) = w.station_boat_why(id).filter(|_| w.lots.get(b.lot).is_some_and(|l| l.shore.is_waterfront())) {
            println!("  no boat at '{}': {why}", b.name);
        }
    }
    for i in w.islands() {
        println!("  island '{}': {} buildings, {} live, car ferry {}, police {} fire {} health {}", i.name, i.buildings, i.residents, i.car_ferry, i.police, i.fire, i.health);
    }
    if std::env::var("ND_LIST_ISLAND").is_ok() {
        for (k, isl) in w.connectivity.islands.iter().enumerate() {
            for b in &isl.buildings {
                let Some(l) = w.building_lot(*b) else { continue };
                let s = w.landscape.nearest_shore(l.center, 200.0).map(|s| (s.distance, nd_sim::shore::navigable(s.water.kind, s.water.width)));
                let ffi = slotmap::Key::data(b).as_ffi();
                println!("  island {k} building {}:{} '{}' at ({:.0},{:.0}) shore {:?} res {}", ffi & 0xffff_ffff, ffi >> 32, w.buildings[*b].name, l.center.x, l.center.y, s, w.buildings[*b].residents.len());
            }
        }
    }
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for _ in 0..days {
        let t0 = w.economy.treasury;
        let mut stats = None;
        let mut most_on_calls = 0;
        // Boat calls: (minutes the dispatcher reckoned, minutes it took) to the scene.
        let mut est: Vec<(u64, u64)> = Vec::new();
        let mut seen: std::collections::BTreeSet<u32> = Default::default();
        for _ in 0..1440u32 {
            w.tick(&mut minds);
            most_on_calls = most_on_calls.max(w.boats.boats.values().filter(|b| b.duty.is_some()).count());
            for b in w.boats.boats.values() {
                if let Some(d) = b.duty.as_ref().filter(|d| !d.support && matches!(d.phase, nd_sim::boats::DutyPhase::OnScene | nd_sim::boats::DutyPhase::Fighting)) {
                    if seen.insert(d.incident) {
                        est.push((d.eta - d.sent, w.clock.tick - d.sent));
                    }
                }
            }
            if w.clock.minute_of_day() == 1439 {
                stats = Some(w.services.stats.clone());
            }
        }
        let s = stats.unwrap_or_default();
        let by: Vec<String> = Via::ALL.iter().map(|v| format!("{} {}", v.key(), s.by_via_today[*v as usize])).collect();
        println!(
            "day {} pop {} treasury {:.0} (day {:+.0}) | answered: {} | unanswered {} unreachable {} mutual aid {} out of town {} | boat calls {} fire help {} boat fires {} boats burned {} | most boats on calls {}",
            w.clock.day(),
            w.citizens.len(),
            w.economy.treasury,
            w.economy.treasury - t0,
            by.join(", "),
            s.unanswered_today,
            s.unreachable_today,
            s.mutual_aid_today,
            s.out_of_town_calls_today,
            s.boat_calls_today,
            s.fireboat_support_today,
            s.boat_fires_today,
            s.boats_burned_total,
            most_on_calls,
        );
        if !est.is_empty() {
            let n = est.len() as f32;
            let road: Vec<String> = Vec::new();
            let _ = road;
            println!("  boat calls reckoned {:.1} min, took {:.1} min (mean over {})", est.iter().map(|e| e.0 as f32).sum::<f32>() / n, est.iter().map(|e| e.1 as f32).sum::<f32>() / n, est.len());
        }
        println!("  incidents today {:?} resolved {:?} active now {}", s.incidents_today, s.resolved_today, w.services.active().count());
        for (k, name) in ["fire", "police", "ambulance"].iter().enumerate() {
            let mut all: Vec<u16> = s.response_min_today[k].clone();
            let mut isl: Vec<u16> = s.island_responses_today.iter().filter(|r| r.0 as usize == k).map(|r| r.2).collect();
            let ways: Vec<String> = Via::ALL.iter().map(|v| (v, s.island_responses_today.iter().filter(|r| r.0 as usize == k && r.1 == *v as u8).count())).filter(|x| x.1 > 0).map(|(v, n)| format!("{} {n}", v.key())).collect();
            let mean = |v: &[u16]| if v.is_empty() { None } else { Some((v.iter().map(|x| *x as f32).sum::<f32>() / v.len() as f32 * 10.0).round() / 10.0) };
            println!(
                "  {name}: all calls {} answered, mean {:?} median {:?} | on islands {} answered, mean {:?} median {:?} max {:?} ({})",
                all.len(),
                mean(&all),
                median(&mut all),
                isl.len(),
                mean(&isl),
                median(&mut isl),
                isl.iter().max(),
                ways.join(", ")
            );
        }
        for b in w.boats.boats.values().filter(|b| b.mooring == nd_sim::boats::Mooring::Station) {
            println!("  boat {} at {} ({}), calls {}", b.name, w.buildings.get(b.dock).map_or("?".to_string(), |x| x.name.clone()), if b.port.is_some() { "at a dock" } else { "own jetty" }, b.trips);
        }
        for c in w.island_cover() {
            println!("  cover '{}' ({} live): {}{}", c.name, c.residents, c.text(), if c.slow().is_empty() { "" } else { "  << ALERT" });
        }
    }
    if let Ok(out) = std::env::var("ND_SAVE_OUT") {
        // Saved with the boats on (the game's default), whichever way it ran.
        w.config.emergency_boats = true;
        std::fs::write(&out, w.to_ron().unwrap()).unwrap();
        println!("saved {out}");
    }
}
