//! [r25-flags] Where a building site's loads are: for every site named
//! (or every site that has stood still), its stages, what is due, and each
//! place a due load can be (the lorry queue, a lorry on the road, a ferry
//! pier, a ship's hold, a works barge, a rail order), hour by hour or day
//! by day. Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --example r25_site_supply_probe -- <save.ron> [days] [name-part ...]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::buildings::BuildingId;
use nd_sim::World;

fn where_loads(w: &World, id: BuildingId) -> String {
    let queued = w.freight_queue.iter().filter(|q| q.cargo.to == id).count();
    let held = w.freight_queue.iter().filter(|q| q.cargo.to == id && q.held > 0).count();
    let road = w.traffic.cars.values().filter(|c| c.cargo.is_some_and(|k| k.to == id && k.amount > 0.0)).count();
    let pier = w.ports.ferry_freight.iter().filter(|l| l.cargo.to == id).count();
    let hold: usize = w.ports.ships.values().map(|s| s.cargo.iter().filter(|k| k.to == id).count()).sum();
    let barge: usize = w.boats.boats.values().filter_map(|b| b.barge.as_ref()).map(|r| r.loads.iter().filter(|k| k.to == id).count()).sum();
    let feeders = w.boats.barge_feeders.iter().filter(|f| f.site == id).count();
    let rail = w.rail.orders.iter().filter(|o| o.cargo.to == id).count();
    format!("queue {queued} (held {held}) road {road} pier {pier} hold {hold} barge {barge} feeders {feeders} rail {rail}")
}

fn report(w: &World, label: &str, watch: &[BuildingId], verbose: bool) {
    let e = &w.economy;
    println!("{label}: day {} {:02}:{:02} pop {} treasury {:.0} sites {}", w.clock.day() + 1, w.clock.hour(), w.clock.minute_of_day() % 60, e.population, e.treasury, w.buildings.values().filter(|b| b.construction.is_some()).count());
    for &id in watch {
        let Some(b) = w.buildings.get(id) else {
            println!("  {id:?} gone");
            continue;
        };
        let at = w.lots.get(b.lot).map_or(glam::Vec2::ZERO, |l| l.center);
        let Some(c) = b.construction.as_ref() else {
            println!("  {} ({:.0},{:.0}) OPEN", b.name, at.x, at.y);
            continue;
        };
        let stages: Vec<String> = w.site_materials(id).iter().map(|s| format!("{}:{}", s.stage.label(), s.state.key())).collect();
        println!(
            "  {} {:?} ({:.0},{:.0}) {:.1}% deliveries {} ordered {} retry_at {} blocked {:?} reach {} off_roads {} island {:?} due {:?} [{}] | {}",
            b.name,
            id,
            at.x,
            at.y,
            c.progress * 100.0,
            c.deliveries,
            c.ordered,
            c.retry_at,
            c.blocked.map(|x| x.key()),
            w.builders_can_reach(id),
            w.site_off_the_roads(id),
            w.island_of(id),
            c.due.iter().map(|d| (d.good, d.qty, d.via)).collect::<Vec<_>>(),
            stages.join(" "),
            where_loads(w, id),
        );
        if c.blocked.is_some() || verbose {
            println!("      barge refusal {:?}; {}", w.barge_refusal(id), w.barge_summary());
        }
        if verbose {
            for l in w.site_reach_debug(id).iter().take(8) {
                println!("      {l}");
            }
            println!("      barge landing {:?}", w.barge_landing(id).map(|l| (l.at, l.ashore)));
            println!("      barge plan {:?}", w.barge_plan(id).map(|p| (p.from_name, p.path.len())));
        }
    }
}

fn pick(w: &World, names: &[String]) -> Vec<BuildingId> {
    let tick = w.clock.tick;
    let mut watch: Vec<BuildingId> = w
        .buildings
        .iter()
        .filter(|(_, b)| b.construction.is_some())
        .filter(|(_, b)| {
            if names.is_empty() {
                // Stood still: no progress with the job let over two days ago.
                b.construction.as_ref().is_some_and(|c| c.contract.as_ref().is_some_and(|k| tick.saturating_sub(k.since) > 2880) && (c.progress < 0.01 || c.waiting_for_materials()))
            } else {
                names.iter().any(|n| b.name.to_lowercase().contains(n))
            }
        })
        .map(|(id, _)| id)
        .collect();
    watch.sort();
    if std::env::var_os("ND_LOST").is_some() {
        watch = w.buildings.iter().filter(|(id, b)| b.construction.as_ref().is_some_and(|c| !c.due.is_empty()) && where_loads(w, *id).split(' ').filter_map(|t| t.trim_matches(|ch: char| !ch.is_ascii_digit()).parse::<u32>().ok()).sum::<u32>() == 0).map(|(id, _)| id).collect();
        watch.sort();
    }
    watch
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let names: Vec<String> = args.iter().skip(3).map(|s| s.to_lowercase()).collect();
    let mut watch = pick(&w, &names);
    report(&w, "loaded", &watch, true);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let hourly = std::env::var_os("ND_HOURLY").is_some();
    for d in 0..days {
        for h in 0..24 {
            for _ in 0..60 {
                w.tick(&mut minds);
            }
            if hourly {
                report(&w, &format!("  +{}h", d * 24 + h + 1), &watch, false);
            }
        }
        for id in pick(&w, &names) {
            if !watch.contains(&id) {
                watch.push(id);
            }
        }
        report(&w, &format!("after {} day(s)", d + 1), &watch, std::env::var_os("ND_VERBOSE").is_some());
    }
}
