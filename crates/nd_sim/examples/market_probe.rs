//! [r23-market] Runs a saved city some game days headless and prints, each
//! day, the numbers GAP-5 (liveability) and GAP-8 (rents, wages) move:
//! population, households, treasury, homeless, arrivals and departures by
//! reason, vacancy and mean rent by tier, mean wage, and (with the market
//! code) the city's appeal, its parts and the pull.
//! `cargo run --profile fast -p nd_sim --example market_probe -- <save.ron> [days]`
//! Uses only fields that main has too, apart from the `market` block.

use nd_minds::RuleBasedMind;
use nd_sim::{LandUse, Tier};
use nd_sim::World;
use std::time::Instant;

fn tiers(w: &World) -> ([u32; 3], [u32; 3], [f32; 3]) {
    let (mut homes, mut free, mut rent) = ([0u32; 3], [0u32; 3], [0.0f32; 3]);
    for b in w.buildings.values() {
        if b.land_use == LandUse::Residential && b.homes > 0 && b.operating() {
            let t = b.tier.index();
            homes[t] += b.homes as u32;
            free[t] += b.free_homes() as u32;
            rent[t] += b.rent * b.homes as f32;
        }
    }
    for t in 0..3 {
        rent[t] /= homes[t].max(1) as f32;
    }
    (homes, free, rent)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    let left = |w: &World| -> Vec<u32> { nd_sim::economy::LeaveReason::ALL.iter().map(|r| w.economy.left_for(*r)).collect() };
    let show = |w: &World, label: &str| {
        let (homes, free, rent) = tiers(w);
        let workers: Vec<f32> = w.citizens.values().filter(|c| c.work.is_some()).map(|c| c.income).collect();
        let wage = workers.iter().sum::<f32>() / workers.len().max(1) as f32;
        println!(
            "{label}: population {} households {} treasury {:.0} homeless {} unemployed {} | vacancy L {:.1}% M {:.1}% H {:.1}% (free {:?} of {:?}) | rent/home L {:.1} M {:.1} H {:.1} | mean worker income {:.1}",
            w.citizens.len(),
            w.households.len(),
            w.economy.treasury,
            w.homeless_people(),
            w.economy.unemployed,
            100.0 * free[0] as f32 / homes[0].max(1) as f32,
            100.0 * free[1] as f32 / homes[1].max(1) as f32,
            100.0 * free[2] as f32 / homes[2].max(1) as f32,
            free,
            homes,
            rent[0],
            rent[1],
            rent[2],
            wage
        );
    };
    show(&w, "day 0");
    let mut left0 = left(&w);
    for d in 1..=days {
        let t0 = Instant::now();
        let mut arrived = 0u32;
        for _ in 0..1440 {
            w.tick(&mut m);
            arrived += w.events.iter().filter(|e| matches!(e, nd_sim::SimEvent::CitizenArrived(_))).count() as u32;
            w.events.clear();
        }
        let now = left(&w);
        let gone: Vec<String> = nd_sim::economy::LeaveReason::ALL.iter().zip(now.iter().zip(&left0)).map(|(r, (a, b))| format!("{} {}", r.key(), a - b)).collect();
        left0 = now;
        show(&w, &format!("day {d}"));
        println!("  arrived {arrived} people; left: {} | {:.0}s", gone.join(", "), t0.elapsed().as_secs_f32());
        // MARKET-BEGIN
        let l = &w.liveability;
        let parts: Vec<String> = nd_sim::world::LiveFactor::ALL.iter().map(|f| format!("{} {:.2}", f.key(), l.parts.get(f.index()).copied().unwrap_or(0.0))).collect();
        let lb: Vec<String> = nd_sim::world::LiveFactor::ALL.iter().filter(|f| l.left_by.get(f.index()).copied().unwrap_or(0) > 0).map(|f| format!("{} {}", f.lack(), l.left_by[f.index()])).collect();
        let cf: Vec<String> = nd_sim::world::LiveFactor::ALL.iter().filter(|f| l.came_for.get(f.index()).copied().unwrap_or(0) > 0).map(|f| format!("{} {}", f.draw(), l.came_for[f.index()])).collect();
        println!(
            "  market: appeal {:.3} pull {:.2} unhappy households {} | parts {} | left unhappy (cum) [{}] moved to better {} | came for (cum, households {} with job {}) [{}] | rent adj L {:+.3} M {:+.3} H {:+.3} | wage adj {:?}",
            l.appeal,
            l.pull,
            l.unhappy_now,
            parts.join(" "),
            lb.join(", "),
            l.moved_better,
            l.arrived_households,
            l.came_with_job,
            cf.join(", "),
            l.rent_adj_mean[0],
            l.rent_adj_mean[1],
            l.rent_adj_mean[2],
            l.wage_adj.iter().map(|x| (x * 1000.0).round() / 1000.0).collect::<Vec<_>>()
        );
        let mut hist = [0u32; 10];
        let mut moods = [0u32; 10];
        for (hid, hh) in w.households.iter() {
            let Some(home) = hh.home else { continue };
            let parts = w.household_live_parts(hid, home);
            let s = nd_sim::world::liveability::score_of(&parts);
            hist[((s * 10.0) as usize).min(9)] += 1;
            if let Some(md) = parts[0] {
                moods[((md * 10.0) as usize).min(9)] += 1;
            }
        }
        println!("  household score by tenths {hist:?} | adult mood by tenths {moods:?}");
        // MARKET-END
        let _ = Tier::Low;
    }
}
