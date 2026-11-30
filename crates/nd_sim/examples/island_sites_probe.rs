//! [r22-islands] Building sites no road reaches (islands with no ferry
//! yet): their progress, deliveries and how loads get there, day by day;
//! with population and treasury. Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --example island_sites_probe -- <save.ron> [days] [all]`
//! `all`: every site, not only the cut-off ones.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;

fn report(w: &World, label: &str, watch: &[nd_sim::buildings::BuildingId]) {
    let e = &w.economy;
    println!("{label}: day {} {} pop {} treasury {:.0}", w.clock.day() + 1, format!("{:02}:{:02}", w.clock.hour(), w.clock.minute_of_day() % 60), e.population, e.treasury);
    for &id in watch {
        let Some(b) = w.buildings.get(id) else {
            println!("  {id:?} gone");
            continue;
        };
        let at = w.lots.get(b.lot).map_or(glam::Vec2::ZERO, |l| l.center);
        match b.construction.as_ref() {
            Some(c) => {
                let stages: Vec<String> = w.site_materials(id).iter().map(|s| format!("{}:{}", s.stage.label(), s.state.key())).collect();
                println!(
                    "  {} ({:.0},{:.0}) {:.1}% deliveries {} blocked {:?} reach {} due {} delivered {} [{}]{}",
                    b.name,
                    at.x,
                    at.y,
                    c.progress * 100.0,
                    c.deliveries,
                    c.blocked.map(|x| x.key()),
                    w.builders_can_reach(id),
                    c.due.len(),
                    c.delivered.len(),
                    stages.join(" "),
                    w.site_barge_note(id).map_or(String::new(), |n| format!(" | {n}")),
                );
            }
            None => println!("  {} ({:.0},{:.0}) OPEN (operating {})", b.name, at.x, at.y, b.operating()),
        }
    }
    println!("  {}", w.barge_summary());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let all = args.iter().any(|a| a == "all");
    let mut watch: Vec<nd_sim::buildings::BuildingId> = w
        .buildings
        .iter()
        .filter(|(id, b)| b.construction.is_some() && (all || !w.builders_can_reach(*id) || b.construction.as_ref().is_some_and(|c| c.blocked.is_some()) || w.island_site(*id)))
        .map(|(id, _)| id)
        .collect();
    watch.sort();
    report(&w, "loaded", &watch);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    // [r23-islands] ND_BARGES=1: every change in the barges and the lorries
    // on their way to a quay, as it happens.
    let trace = std::env::var_os("ND_BARGES").is_some();
    let mut last = String::new();
    for d in 0..days {
        for h in 0..24 {
            for _ in 0..60 {
                w.tick(&mut minds);
                if trace {
                    let now = w.barge_summary();
                    let key = now.split("; out:").nth(1).unwrap_or("").to_string() + &w.boats.barge_feeders.len().to_string();
                    if key != last {
                        println!("    {:02}:{:02} d{} {now}", w.clock.hour(), w.clock.minute_of_day() % 60, w.clock.day() + 1);
                        last = key;
                    }
                }
            }
            if trace {
                let waiting = w.boats.crew_rides.iter().filter(|r| r.until == 0).count();
                println!("      h{h} ferry freight {} ships {} crew to quay {} crew aboard {} cars {}", w.ports.ferry_freight.len(), w.ports.ships.len(), waiting, w.boats.crew_rides.len() - waiting, w.traffic.cars.len());
            }
            if std::env::var_os("ND_HOURLY").is_some() && h % 4 == 3 {
                report(&w, &format!("  +{}h", d * 24 + h + 1), &watch);
            }
        }
        report(&w, &format!("after {} day(s)", d + 1), &watch);
        if trace {
            let name = |b: nd_sim::buildings::BuildingId| w.buildings.get(b).map_or("?".to_string(), |x| x.name.clone());
            for l in &w.ports.ferry_freight {
                println!("    freight at {} for {} -> {} age {} min", name(l.at), name(l.to), name(l.cargo.to), w.clock.tick - l.since);
            }
            for s in w.ports.ships.values() {
                println!("    ship {:?} port {} to {:?} docked {} dwell {} cargo {} home {}", s.kind, name(s.port), s.to.map(name), s.docked, s.dwell, s.cargo.len(), s.home);
            }
            for r in &w.boats.crew_rides {
                println!("    crew ride {:?}", r);
            }
        }
    }
}
