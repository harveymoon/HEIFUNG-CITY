//! [r25-dense] The demo town, one seed, to day 22: the unemployment of
//! `dense_sweep` taken apart (adults, idle, job places open, filled,
//! businesses open, demolitions started by cause, job places standing in
//! buildings being pulled down or built). Uses only what main has too, so
//! the same file runs on both. `dense_diag <seed>`. Not part of the game.
use nd_minds::RuleBasedMind;
use nd_sim::{BuildingId, LandUse, World};
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::new(nd_sim::WorldConfig { seed, ..nd_sim::WorldConfig::default() });
    w.drain_events();
    nd_sim::scenarios::demo_district(&mut w);
    let mut minds = RuleBasedMind::default();
    let mut down: BTreeSet<BuildingId> = BTreeSet::new();
    let mut started: BTreeMap<String, u32> = BTreeMap::new();
    let mut late = 0.0f32;
    for day in 1..=22 {
        loop {
            w.tick(&mut minds);
            w.events.clear();
            for (id, b) in w.buildings.iter() {
                match &b.demolition {
                    Some(d) => {
                        if down.insert(id) {
                            let use_ = format!("{:?}", b.land_use);
                            *started.entry(format!("{:?}/{}", d.reason, &use_[..3])).or_default() += 1;
                        }
                    }
                    None => {
                        down.remove(&id);
                    }
                }
            }
            if w.clock.minute_of_day() == 0 {
                break;
            }
        }
        let adults = w.citizens.values().filter(|c| c.can_work()).count().max(1);
        let idle = w.citizens.values().filter(|c| c.can_work() && c.work.is_none()).count();
        let (mut jobs, mut filled, mut jobs_down, mut homes) = (0u32, 0u32, 0u32, 0u32);
        for b in w.buildings.values() {
            if b.operating() && b.construction.is_none() {
                jobs += b.jobs as u32;
                filled += b.workers.len() as u32;
                if b.land_use == LandUse::Residential {
                    homes += b.homes as u32;
                }
            } else {
                jobs_down += b.jobs as u32;
            }
        }
        let open = w.buildings.values().filter_map(|b| b.business.as_ref()).filter(|z| !z.closed).count();
        if day >= 18 {
            late += idle as f32 / adults as f32 / 5.0;
        }
        if day >= 6 {
            println!(
                "seed {seed} day {day}: pop {} adults {adults} idle {idle} ({:.1}%) jobs {jobs} filled {filled} jobs_offline {jobs_down} homes {homes} open {open} closed_total {}",
                w.citizens.len(),
                idle as f32 / adults as f32 * 100.0,
                w.economy.market.closed_total
            );
        }
    }
    println!("seed {seed} late {:.1}% demolitions {started:?}", late * 100.0);
}
