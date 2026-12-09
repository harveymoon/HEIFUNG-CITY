//! [r34-builders] The construction labour market, measured: runs a saved
//! city (or `demo[:seed]`) headless for some game days and prints, per day:
//! population, treasury, tick time (mean, p95, max); sites let to firms in
//! town and out of town, sites under way by each, mean build days;
//! contractors, crews and their staff; the town's unemployed; and the
//! labour market's own counters (`r34` lines, the build with it only).
//! `cargo run --profile fast -p nd_sim --features probes --example r34_builders_probe -- <save.ron|demo[:seed]> [days] [slump]`
//! `slump`: from day 3 on no new site starts on a vacant lot
//! (`max_builds_per_interval` 0), to see the trade shrink.

use nd_minds::RuleBasedMind;
use nd_sim::market::BusinessKind;
use nd_sim::{World, WorldConfig};
use std::time::Instant;

fn load(city: &str) -> World {
    if let Some(rest) = city.strip_prefix("demo") {
        let seed = rest.strip_prefix(':').and_then(|s| s.parse().ok()).unwrap_or(WorldConfig::default().seed);
        let mut w = World::new(WorldConfig { seed, ..WorldConfig::default() });
        w.drain_events();
        nd_sim::scenarios::demo_district(&mut w);
        return w;
    }
    World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let slump = args.iter().any(|a| a == "slump");
    let mut w = load(&args[1]);
    println!("loaded {}: day {} {} pop {} treasury {:.0}", args[1], w.clock.day() + 1, w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury);
    let mut m = RuleBasedMind::default();
    for d in 0..days {
        if slump && d == 2 {
            stop_growth(&mut w);
        }
        let mut times: Vec<f64> = Vec::with_capacity(1440);
        let mut crewed = String::new();
        loop {
            let t0 = Instant::now();
            w.tick(&mut m);
            times.push(t0.elapsed().as_secs_f64() * 1000.0);
            w.drain_events();
            if w.clock.tick % 1440 == 11 * 60 {
                crewed = crewed_now(&w);
            }
            if w.clock.tick % 1440 == 0 {
                break;
            }
        }
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        times.sort_by(f64::total_cmp);
        let p95 = times[(times.len() - 1) * 95 / 100];
        let max = times[times.len() - 1];
        let y = w.builders.yesterday().copied().unwrap_or_default();
        let staff: usize = w.buildings.values().filter(|b| b.operating() && b.business().is_some_and(|z| z.kind == BusinessKind::Contractor && !z.closed)).map(|b| b.workers.len()).sum();
        let jobs: u32 = w.buildings.values().filter(|b| b.operating() && b.business().is_some_and(|z| z.kind == BusinessKind::Contractor && !z.closed)).map(|b| b.jobs as u32).sum();
        let local_sites = w.buildings.values().filter(|b| b.construction.as_ref().and_then(|c| c.contract.as_ref()).is_some_and(|k| k.local().is_some())).count();
        let out_sites = w.buildings.values().filter(|b| b.construction.as_ref().and_then(|c| c.contract.as_ref()).is_some_and(|k| k.local().is_none())).count();
        let site_hands: usize = w.buildings.values().filter(|b| b.construction.is_some() && b.demolition.is_none()).map(|b| b.workers.len()).sum();
        println!(
            "day {} | pop {} treasury {:.0} | tick mean {:.2} p95 {:.1} max {:.1} ms | let local {} outside {} | under way local {} outside {} | finished {} (local {}) mean {:.1} d | contractors {} crews {} staff {} posts {} | gate hands {} | unemployed {} ({:.1}%)",
            w.clock.day(),
            w.citizens.len(),
            w.economy.treasury,
            mean,
            p95,
            max,
            y.let_local,
            y.let_outside,
            local_sites,
            out_sites,
            y.finished,
            y.finished_local,
            y.mean_build_days(),
            y.contractors,
            y.crews,
            staff,
            jobs,
            site_hands,
            w.economy.unemployed,
            w.economy.unemployment_share() * 100.0
        );
        labour_line(&w);
        println!("  at 11:00 {crewed}");
    }
}

/// Sites at work at 11:00: those with hands on them now, of the sites
/// under way not waiting for materials.
fn crewed_now(w: &World) -> String {
    let (mut local, mut local_on, mut out, mut out_on, mut hands) = (0, 0, 0, 0, 0u32);
    for (id, b) in w.buildings.iter() {
        let Some(c) = b.construction.as_ref().filter(|c| !c.waiting_for_materials() && b.demolition.is_none()) else { continue };
        let Some(k) = c.contract.as_ref() else { continue };
        let h = w.site_hands(id);
        hands += h as u32;
        if k.local().is_some() {
            local += 1;
            local_on += (h > 0) as u32;
        } else {
            out += 1;
            out_on += (h > 0) as u32;
        }
    }
    format!("sites working: local {local_on}/{local}, out of town {out_on}/{out}; hands on them {hands}")
}

/// Stop new sites starting: nothing more is built on a vacant lot.
fn stop_growth(w: &mut World) {
    w.config.max_builds_per_interval = 0;
}

/// The labour market's own counters.
fn labour_line(w: &World) {
    if let Some(y) = w.builders.yesterday() {
        println!("  r34 | hired crews {} let go {} | laid off {} | came for building work {} | commuting out {} | moved away {} | sites standing (no crew) {}", y.crews_hired, y.crews_let_go, y.laid_off, y.moved_in_for_work, w.commuting_out(), y.moved_away, y.no_crew_sites);
    }
}
