//! [r19-fix4] (NR3) The midnight tick of a saved city: how long it takes
//! and what the back-lot buying did (alleys tried, cut, refused; car parks
//! bought). Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --example r19_midnight_probe -- <save.ron> [ticks]`
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = nd_sim::World::read_save(&args[1]).expect("load");
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1441);
    let mut minds = nd_minds::RuleBasedMind::default();
    let want = |w: &nd_sim::World| w.vehicles.market.missed_at.values().filter(|m| **m >= 2.0).count();
    for _ in 0..ticks {
        let midnight = w.clock.tick % 1440 == 0;
        let s0 = w.vehicles.market.stats.clone();
        let wanting = want(&w);
        let t = Instant::now();
        w.tick(&mut minds);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        if midnight || ms > 1000.0 {
            let s = &w.vehicles.market.stats;
            println!(
                "tick {} day {} {}: {ms:.0} ms; wanting a car park {wanting}; alleys cut {} refused {}; car parks bought {}",
                w.clock.tick,
                w.clock.day() + 1,
                w.clock.format_hhmm(),
                s.alleys_total - s0.alleys_total,
                s.alleys_refused_total - s0.alleys_refused_total,
                s.back_lots_total - s0.back_lots_total
            );
        }
    }
    println!("pop {} treasury {:.0} cars {}", w.citizens.len(), w.economy.treasury, w.traffic.cars.len());
}
