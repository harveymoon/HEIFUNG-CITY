//! [r23-market] Why does mood sit near 0? Runs a saved city some game days
//! headless and prints, for grown-ups, mood by tenths, what the low-mood
//! ones have in common (rent stress, no income, crime heat at home), and the
//! mood changes seen per tick, by size and by hour, split into drops and
//! rises (a drop at 0 is not seen: the clamp eats it).
//! `cargo run --profile fast -p nd_sim --example mood_probe -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::LifeStage;
use nd_sim::World;
use std::collections::BTreeMap;

fn profile(w: &World, label: &str) {
    let mut tenths = [0u32; 10];
    // Nightly nuisances at the low-mood grown-ups' homes: crime heat (fear
    // costs 0.012 x heat, capped at 5), their own bin overflowing, other
    // overflowing bins within 40 m (0.01 each), dirt felt (0.04 x felt).
    let (mut heat_sum, mut own_bin, mut near_bins, mut dirt_sum, mut dirt_n) = (0.0f32, 0u32, 0u32, 0.0f32, 0u32);
    let over: Vec<(nd_sim::BuildingId, glam::Vec2)> = w.society.trash.bins.iter().filter(|(_, b)| b.overflow() > 0.0).filter_map(|(id, _)| Some((*id, w.lots.get(w.buildings.get(*id)?.lot)?.center))).collect();
    let bins = &w.society.trash.bins;
    let ob: Vec<_> = bins.values().filter(|b| b.overflow() > 0.0).collect();
    println!(
        "{label}: bins {} overflowing {} (in a depot's reach {}, private hauler {}, neither {}; overflowing 7+ days {})",
        bins.len(),
        ob.len(),
        ob.iter().filter(|b| b.covered).count(),
        ob.iter().filter(|b| b.private).count(),
        ob.iter().filter(|b| !b.covered && !b.private).count(),
        ob.iter().filter(|b| b.overflow_days >= 7).count()
    );
    let (mut low, mut stressed, mut no_income, mut hot, mut homeless, mut jobless) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for c in w.citizens.values() {
        if c.stage() == LifeStage::Child {
            continue;
        }
        tenths[((c.mood * 10.0) as usize).min(9)] += 1;
        if c.mood >= 0.1 {
            continue;
        }
        low += 1;
        let hh = c.household.and_then(|h| w.households.get(h));
        if c.rent_stress_days > 0 {
            stressed += 1;
        }
        if let Some(hh) = hh {
            let inc: f32 = hh.members.iter().filter_map(|m| w.citizens.get(*m)).map(|x| x.income).sum();
            if inc <= 0.0 {
                no_income += 1;
            }
        }
        match c.home {
            None => homeless += 1,
            Some(h) => {
                if let Some(l) = w.buildings.get(h).and_then(|b| w.lots.get(b.lot)) {
                    let heat = w.society.crime.heat_at(l.center, nd_sim::crime::FEAR_RADIUS);
                    if heat >= 0.5 {
                        hot += 1;
                        heat_sum += heat.min(nd_sim::crime::FEAR_CAP);
                    }
                    if over.iter().any(|(b, _)| *b == h) {
                        own_bin += 1;
                    }
                    near_bins += over.iter().filter(|(b, p)| *b != h && p.distance(l.center) <= nd_sim::trash::SMELL_RADIUS).count() as u32;
                    let felt = nd_sim::industry::combine([w.dirt_exposure_at(l.center, nd_sim::industry::Neighbour::Land(nd_sim::LandUse::Residential), Some(h)), w.contamination.at(l.center)]);
                    if felt >= 0.12 {
                        dirt_sum += felt;
                        dirt_n += 1;
                    }
                }
            }
        }
        if c.work.is_none() && c.can_work() {
            jobless += 1;
        }
    }
    println!("{label}: adult mood by tenths {tenths:?}; under 0.1: {low} (rent stressed {stressed}, household income 0 {no_income}, crime heat >= 0.5 at home {hot}, homeless {homeless}, jobless {jobless}); nightly: fear mean {:.3} over the {hot}, own bin overflowing {own_bin}, other overflowing bins near {near_bins}, dirt felt by {dirt_n} (mean cost {:.3})", 0.012 * heat_sum / hot.max(1) as f32, 0.04 * dirt_sum / dirt_n.max(1) as f32);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    profile(&w, "day 0");
    for d in 1..=days {
        let mut prev: BTreeMap<_, f32> = w.citizens.iter().map(|(k, c)| (k, c.mood)).collect();
        let mut by_size: BTreeMap<i32, (u32, f32)> = BTreeMap::new();
        let mut by_hour = [(0.0f32, 0.0f32); 24];
        let mut midnight: BTreeMap<i32, (u32, f32)> = BTreeMap::new();
        for t in 0..1440u32 {
            let day0 = w.clock.day();
            w.tick(&mut m);
            w.events.clear();
            let at_midnight = w.clock.day() != day0;
            for (k, c) in w.citizens.iter() {
                let Some(p) = prev.get_mut(&k) else { continue };
                let dm = c.mood - *p;
                if dm.abs() > 1e-5 {
                    let e = if at_midnight { midnight.entry((dm * 200.0).round() as i32).or_default() } else { by_size.entry((dm * 200.0).round() as i32).or_default() };
                    e.0 += 1;
                    e.1 += dm;
                    let h = &mut by_hour[(t / 60) as usize];
                    if dm < 0.0 {
                        h.0 += dm;
                    } else {
                        h.1 += dm;
                    }
                }
                *p = c.mood;
            }
            for (k, c) in w.citizens.iter() {
                prev.entry(k).or_insert(c.mood);
            }
        }
        profile(&w, &format!("day {d}"));
        let sizes: Vec<String> = by_size.iter().map(|(k, (n, s))| format!("{:+.3}: {n} ({s:+.0})", *k as f32 / 200.0)).collect();
        println!("  changes by size, day (count, sum): {}", sizes.join(" | "));
        let sizes: Vec<String> = midnight.iter().map(|(k, (n, s))| format!("{:+.3}: {n} ({s:+.0})", *k as f32 / 200.0)).collect();
        println!("  changes by size, midnight tick (count, sum): {}", sizes.join(" | "));
        let hours: Vec<String> = by_hour.iter().enumerate().map(|(h, (dn, up))| format!("{h:02}h {dn:.0}/{up:+.0}")).collect();
        println!("  by hour (drops/rises): {}", hours.join(" "));
    }
}
