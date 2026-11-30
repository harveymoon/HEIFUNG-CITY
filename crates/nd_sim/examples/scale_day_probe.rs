//! [sc-people] Before/after probe for the scale pass's sim change (walking
//! pace by age): load a save, run to the next midnight, then one full game
//! day, and print the day's numbers: population, treasury, trips by mode,
//! and the walkers' pace (share of the standard) by age band.
//!
//! cargo run --profile fast -p nd_sim --example scale_day_probe -- saves/city.ron

use nd_sim::citizens::TripMode;
use std::collections::BTreeMap;

fn main() {
    let path = std::env::args().nth(1).expect("a save path");
    let t0 = std::time::Instant::now();
    let mut w = nd_sim::World::read_save(&path).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    println!("loaded {path}: day {} hour {}, {} citizens, treasury {:.0} ({:.0}s)", w.clock.day(), w.clock.hour(), w.citizens.len(), w.economy.treasury, t0.elapsed().as_secs_f32());
    let start_day = w.clock.day();
    while w.clock.day() == start_day {
        w.tick(&mut minds);
    }
    let day = w.clock.day();
    let treasury0 = w.economy.treasury;
    let mut pace: BTreeMap<&str, (f64, u32)> = BTreeMap::new();
    let mut samples = 0u64;
    while w.clock.day() == day {
        w.tick(&mut minds);
        if w.clock.tick % 30 == 0 {
            for (id, wk) in w.peds.walkers.iter() {
                let Some(c) = w.citizens.get(*id) else { continue };
                let band = match c.age {
                    0..=5 => "a 0-5",
                    6..=11 => "b 6-11",
                    12..=59 => "c 12-59",
                    60..=69 => "d 60-69",
                    70..=79 => "e 70-79",
                    _ => "f 80+",
                };
                let e = pace.entry(band).or_default();
                e.0 += wk.pace as f64;
                e.1 += 1;
                samples += 1;
            }
        }
    }
    let s = &w.vehicles.stats;
    println!("full day {day}: population {}, treasury {:.0} -> {:.0} ({:+.0})", w.citizens.len(), treasury0, w.economy.treasury, w.economy.treasury - treasury0);
    let modes: Vec<String> = TripMode::ALL.iter().map(|m| format!("{m:?} {}", s.trips_yesterday[m.index()])).collect();
    println!("trips that day: {}", modes.join(", "));
    println!("car trips/day {}", s.trips_yesterday[TripMode::Car.index()]);
    println!("walker pace samples {samples}:");
    for (band, (sum, n)) in &pace {
        println!("  {band}: {:.3} over {n}", sum / *n as f64);
    }
    eprintln!("done in {:.0}s", t0.elapsed().as_secs_f32());
}
