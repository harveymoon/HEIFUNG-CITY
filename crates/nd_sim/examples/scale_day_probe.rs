//! [sc-people] Before/after probe for the scale pass's sim change (walking
//! pace by age): load a save, run to the next midnight, then `days` full
//! game days, and print each day's numbers (population, treasury, trips by
//! mode) plus the trips started by age band and mode over all the days and
//! the walkers' pace (share of the standard) by age band. With a CSV path,
//! writes each citizen's trip starts by mode, to match up two runs.
//!
//! cargo run --profile fast -p nd_sim --example scale_day_probe -- saves/city.ron [days] [out.csv]

use nd_sim::citizens::TripMode;
use slotmap::Key;
use std::collections::BTreeMap;
use std::io::Write;

fn band(age: u8) -> &'static str {
    match age {
        0..=1 => "a 0-1",
        2..=5 => "b 2-5",
        6..=9 => "c 6-9",
        10..=59 => "d 10-59",
        60..=69 => "e 60-69",
        70..=79 => "f 70-79",
        _ => "g 80+",
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a save path");
    let days: u32 = args.next().map_or(2, |d| d.parse().expect("days"));
    let csv = args.next();
    let t0 = std::time::Instant::now();
    let mut w = nd_sim::World::read_save(&path).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    println!("loaded {path}: day {} hour {}, {} citizens, treasury {:.0} ({:.0}s)", w.clock.day(), w.clock.hour(), w.citizens.len(), w.economy.treasury, t0.elapsed().as_secs_f32());
    let start_day = w.clock.day();
    while w.clock.day() == start_day {
        w.tick(&mut minds);
    }
    let n = TripMode::ALL.len();
    let mut pace: BTreeMap<&str, (f64, u32)> = BTreeMap::new();
    let mut by_band: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    let mut per: BTreeMap<u64, (u8, Vec<u32>)> = BTreeMap::new();
    let mut was: BTreeMap<u64, bool> = BTreeMap::new();
    let mut totals = vec![0u64; n];
    for _ in 0..days {
        let day = w.clock.day();
        let treasury0 = w.economy.treasury;
        while w.clock.day() == day {
            w.tick(&mut minds);
            for (id, c) in w.citizens.iter() {
                let key = id.data().as_ffi();
                let on = c.commute.mode;
                let before = was.insert(key, on.is_some()).unwrap_or(false);
                if let (Some(m), false) = (on, before) {
                    let e = per.entry(key).or_insert_with(|| (c.age, vec![0; n]));
                    e.0 = c.age;
                    e.1[m.index()] += 1;
                    by_band.entry(band(c.age)).or_insert_with(|| vec![0; n])[m.index()] += 1;
                }
            }
            if w.clock.tick % 30 == 0 {
                for (id, wk) in w.peds.walkers.iter() {
                    let Some(c) = w.citizens.get(*id) else { continue };
                    let e = pace.entry(band(c.age)).or_default();
                    e.0 += wk.pace as f64;
                    e.1 += 1;
                }
            }
        }
        let s = &w.vehicles.stats;
        println!("day {day}: population {}, treasury {:.0} -> {:.0} ({:+.0})", w.citizens.len(), treasury0, w.economy.treasury, w.economy.treasury - treasury0);
        let modes: Vec<String> = TripMode::ALL.iter().map(|m| format!("{m:?} {}", s.trips_yesterday[m.index()])).collect();
        println!("  trips: {}", modes.join(", "));
        for m in TripMode::ALL {
            totals[m.index()] += s.trips_yesterday[m.index()] as u64;
        }
    }
    let modes: Vec<String> = TripMode::ALL.iter().map(|m| format!("{m:?} {}", totals[m.index()])).collect();
    println!("trips over {days} days: {}", modes.join(", "));
    println!("trip starts by age band over {days} days (Walk Bike Bus Train Car Subway Taxi Ferry Cable):");
    for (b, v) in &by_band {
        println!("  {b}: {:?}", v);
    }
    println!("walker pace by age band:");
    for (b, (sum, k)) in &pace {
        println!("  {b}: {:.3} over {k}", sum / *k as f64);
    }
    if let Some(csv) = csv {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&csv).expect("csv"));
        let head: Vec<String> = TripMode::ALL.iter().map(|m| format!("{m:?}")).collect();
        writeln!(f, "id,age,{}", head.join(",")).unwrap();
        for (k, (age, v)) in &per {
            let cols: Vec<String> = v.iter().map(|x| x.to_string()).collect();
            writeln!(f, "{k},{age},{}", cols.join(",")).unwrap();
        }
    }
    eprintln!("done in {:.0}s", t0.elapsed().as_secs_f32());
}
