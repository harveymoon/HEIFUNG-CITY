//! [r18-water] Private boats on a saved city: what the waterfront holds
//! (marinas, jetties, beaches, households living on the water) and, with a
//! tick count, a run reporting the boats out hour by hour, trips, the
//! tick cost of `step_private_boats`, population and treasury.
//!
//! cargo run --profile fast -p nd_sim --features profile --example boats_probe -- <save.ron> [ticks] [fine]
//!
//! `fine`: hold the weather fine (sunny, 24 C, light wind) for the run, to
//! see a good boating day whatever the save's weather.

use nd_minds::RuleBasedMind;
use nd_sim::{Tier, World};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let t0 = Instant::now();
    let mut w = World::read_save(&args[1]).expect("load");
    println!("loaded in {:.1}s: day {} {} pop {} treasury {:.0}", t0.elapsed().as_secs_f32(), w.clock.day() + 1, w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury);
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    for p in w.ports.ports.values() {
        *kinds.entry(format!("{:?}", p.kind)).or_default() += 1;
    }
    println!("ports: {kinds:?}");
    let mut jk: std::collections::BTreeMap<String, usize> = Default::default();
    for j in w.shore.jetties.values() {
        *jk.entry(format!("{:?}", j.kind)).or_default() += 1;
    }
    println!("jetties: {jk:?}; beaches {}", w.shore.beaches.len());
    let mut by_tier = [0usize; 3];
    let mut lots = 0;
    for l in w.lots.values() {
        if !l.shore.is_waterfront() || l.land_use != nd_sim::LandUse::Residential {
            continue;
        }
        let Some(b) = l.building else { continue };
        lots += 1;
        for (_, hh) in w.households.iter().filter(|(_, h)| h.home == Some(b)) {
            let (s, n) = hh.members.iter().filter_map(|m| w.citizens.get(*m)).filter(|c| c.income > 0.0).fold((0.0, 0), |a, c| (a.0 + c.income, a.1 + 1));
            let t = Tier::for_income(if n == 0 { 0.0 } else { s / n as f32 });
            by_tier[t as usize] += 1;
        }
    }
    println!("waterfront homes: {lots} lots, households by tier (low, mid, high) {by_tier:?}");
    println!("weather: {:?} cloud {:.2} temp {:.1} wind {:.1} m/s", w.weather.spell, w.weather.cloud, w.weather.temp_c, w.weather.wind_ms());
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let fine = args.iter().any(|a| a == "fine");
    if ticks == 0 {
        return;
    }
    let mut minds = RuleBasedMind::default();
    let _ = nd_sim::prof::take();
    let mut cost = 0.0f64;
    let mut total = 0.0f64;
    let mut most = 0;
    for _ in 0..ticks {
        if fine {
            w.weather.spell = nd_sim::weather::Spell::Normal;
            w.weather.cloud = 0.15;
            w.weather.temp_c = 24.0;
            w.weather.wind = 0.25;
        }
        let t = Instant::now();
        w.tick(&mut minds);
        total += t.elapsed().as_secs_f64();
        for (n, e) in nd_sim::prof::take() {
            if n == "step_private_boats" {
                cost += e.total;
            }
        }
        let out = w.boats.out();
        most = most.max(out);
        if w.clock.minute_of_day() % 60 == 0 {
            println!("{} day {} boats {} out {} trips today {} | pop {} treasury {:.0}", w.clock.format_hhmm(), w.clock.day() + 1, w.boats.boats.len(), out, w.boats.trips_today, w.citizens.len(), w.economy.treasury);
        }
    }
    println!("ticks {ticks}: mean tick {:.2} ms; step_private_boats {:.4} ms/tick ({:.3}% of the tick); most out {most}", total * 1000.0 / ticks as f64, cost * 1000.0 / ticks as f64, cost / total * 100.0);
    let mut kinds: std::collections::BTreeMap<&str, usize> = Default::default();
    for b in w.boats.boats.values() {
        *kinds.entry(b.kind.label()).or_default() += 1;
    }
    println!("boats by kind {kinds:?}; trips yesterday {} today {}", w.boats.trips_yesterday, w.boats.trips_today);
    for b in w.boats.boats.values().take(12) {
        println!("  {} ({}) trips {} {}", b.name, b.kind.label(), b.trips, b.trip.as_ref().map_or(String::new(), |t| format!("out: {} to {}", t.purpose.label(), t.to)));
    }
    println!("fingerprint-ish: pop {} treasury {:.2} tick {}", w.citizens.len(), w.economy.treasury, w.clock.tick);
}
