//! [r19-fix1] Probe: load a save and run it on, printing the grid every
//! hour (supply, demand, import, batteries, buildings dark) and a day's
//! summary: population, treasury, peak MW short, battery charge at 19:00,
//! buildings dark at the worst hour.
//!
//! cargo run --profile fast -p nd_sim --example power_r19 -- saves/city.ron 1

use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let days: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    println!(
        "start: day {} {:02}:{:02} pop {} treasury {:.0} batteries {} charge {:.0}/{:.0} MWh",
        w.clock.day(),
        w.clock.hour(),
        w.clock.minute_of_day() % 60,
        w.citizens.len(),
        w.economy.treasury,
        w.economy.power.batteries,
        w.economy.power.battery_charge_mwh,
        w.economy.power.battery_capacity_mwh,
    );
    for _ in 0..days {
        let (mut peak_short, mut peak_at, mut worst_dark, mut worst_at, mut at19) = (0.0f32, 0u32, 0u32, 0u32, -1.0f32);
        let mut dark_hours = 0u32;
        loop {
            w.tick(&mut minds);
            w.drain_events();
            let m = w.clock.minute_of_day();
            if m % 60 == 0 {
                let p = &w.economy.power;
                let delivered = p.served * p.demand_mw;
                let short = (p.demand_mw - delivered).max(0.0);
                if short > peak_short {
                    peak_short = short;
                    peak_at = (m / 60) as u32;
                }
                if p.unpowered_buildings as u32 > worst_dark {
                    worst_dark = p.unpowered_buildings as u32;
                    worst_at = (m / 60) as u32;
                }
                if p.served < 0.98 {
                    dark_hours += 1;
                }
                if m == 19 * 60 {
                    at19 = p.battery_charge_mwh;
                }
                println!(
                    "  {:02}h demand {:6.0} supply {:6.0} import {:4.0} (grid charge {:3.0}) bat in {:4.0} out {:4.0} charge {:5.0} mode {:?} | short {:5.0} dark {:5} served {:3.0}%",
                    m / 60,
                    p.demand_mw,
                    p.supply_mw,
                    p.imported_mw,
                    p.battery_grid_charge_mw,
                    p.battery_in_mw,
                    p.battery_out_mw,
                    p.battery_charge_mwh,
                    p.battery_mode,
                    short,
                    p.unpowered_buildings,
                    p.served * 100.0
                );
            }
            if m == 1439 {
                break;
            }
        }
        println!(
            "day {}: pop {} treasury {:.0} | peak short {:.0} MW at {:02}h | battery at 19:00 {:.0} MWh | worst dark {} at {:02}h | short hours {}",
            w.clock.day(),
            w.citizens.len(),
            w.economy.treasury,
            peak_short,
            peak_at,
            at19,
            worst_dark,
            worst_at,
            dark_hours
        );
    }
}
