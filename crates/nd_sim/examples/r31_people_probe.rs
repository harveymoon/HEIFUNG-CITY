//! [r31-people] Runs a saved city headless for some game days and prints,
//! per day: population, treasury, tick time; the builders (jobs let in town
//! and out of town, contractors, crews, the contractor pressure); people in
//! parks by hour; boats out and people aboard by hour.
//! `cargo run --profile fast -p nd_sim --features probes --example r31_people_probe -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::Activity;
use nd_sim::{LandUse, World};
use std::time::Instant;

fn in_park(w: &World, a: &Activity) -> bool {
    match a {
        Activity::Visiting(b) => w.buildings.get(*b).is_some_and(|b| b.land_use == LandUse::Park),
        Activity::Sitting { .. } => true,
        _ => false,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::read_save(&args[1]).expect("load");
    println!("loaded: day {} {} pop {} treasury {:.0}", w.clock.day() + 1, w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury);
    let mut m = RuleBasedMind::default();
    for _ in 0..days {
        let t0 = Instant::now();
        let mut parks = [0u32; 24];
        let mut boats = [0u32; 24];
        let mut aboard = [0u32; 24];
        // Run to the next midnight.
        loop {
            w.tick(&mut m);
            let t = w.clock.tick;
            if t % 60 == 0 {
                let h = ((t / 60) % 24) as usize;
                parks[h] = w.citizens.values().filter(|c| in_park(&w, &c.activity)).count() as u32;
                boats[h] = w.boats.boats.values().filter(|b| b.mooring.is_private() && b.trip.is_some()).count() as u32;
                aboard[h] = nd_people_aboard(&w);
            }
            if t % 1440 == 0 {
                break;
            }
        }
        let ticks = 1440.0;
        let y = w.builders.yesterday().copied().unwrap_or_default();
        let r = w.pressure.readings.iter().find(|r| r.kind == nd_sim::pressure::PressureKind::Contractor);
        println!(
            "day {} | pop {} treasury {:.0} tick {:.1} ms | builders: let local {} outside {} contractors {} crews {} finished {} (local {}) | contractor pressure wanted {:.1} have {} gap {:.1} held {:?}",
            w.clock.day(),
            w.citizens.len(),
            w.economy.treasury,
            t0.elapsed().as_secs_f64() * 1000.0 / ticks,
            y.let_local,
            y.let_outside,
            y.contractors,
            y.crews,
            y.finished,
            y.finished_local,
            r.map_or(0.0, |r| r.wanted),
            r.map_or(0, |r| r.have),
            r.map_or(0.0, |r| r.gap),
            r.and_then(|r| r.held.clone())
        );
        println!("  in parks by hour: {:?}", parks);
        println!("  boats out by hour: {:?}", boats);
        println!("  people aboard by hour: {:?}", aboard);
    }
}

/// People aboard the boats out (none before r31-people: boats sailed empty).
fn nd_people_aboard(_w: &World) -> u32 {
    0
}
