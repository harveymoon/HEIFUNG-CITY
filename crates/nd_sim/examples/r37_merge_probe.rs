//! [r37-merge] One game day before/after for the round 37 merge fix: loads
//! each save, runs it on for `--hours` game hours (default 24) with the
//! mock minds and prints population, treasury, unemployment, students and
//! the campus roll, police crime calls by kind, offences, murders, arrests,
//! births, deaths, emigration and tick mean/p95/max. Written to build on
//! main ba59f9d2 as well (the "before"), so it reads only fields both have.
//!
//! ```text
//! cargo run --profile fast -p nd_sim --features probes --example r37_merge_probe -- [--hours N] <save.ron>...
//! ```

use nd_minds::{HybridMind, MockBackend};
use nd_sim::services::IncidentKind;
use nd_sim::{MindProvider, World};
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let mut hours: u64 = 24;
    let mut cities: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--hours" => hours = args.next().and_then(|v| v.parse().ok()).expect("--hours N"),
            _ => cities.push(a),
        }
    }
    for city in &cities {
        let mut minds: Box<dyn MindProvider> = Box::new(HybridMind::new(Box::new(MockBackend::default())));
        let mut w = World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"));
        let roll = |w: &World| w.corps.campuses.iter().map(|k| k.students.len()).sum::<usize>();
        let studying = |w: &World| w.citizens.values().filter(|c| c.can_work() == false && c.age >= 18 && c.age < c.studies_until).count();
        let unemployment = |w: &World| {
            let adults = w.citizens.values().filter(|c| c.can_work()).count();
            let idle = w.citizens.values().filter(|c| c.can_work() && c.work.is_none()).count();
            (idle, adults, idle as f32 * 100.0 / adults.max(1) as f32)
        };
        let (pop0, treas0, roll0, stud0, un0) = (w.citizens.len(), w.economy.treasury, roll(&w), studying(&w), unemployment(&w));
        let off0 = w.society.crime.stats.offences_total;
        let (arr0, killed0) = (w.society.crime.stats.arrests_total, w.society.crime.stats.killed_total);
        let life0 = {
            let (t, d) = (&w.society.life.total, &w.society.life.today);
            nd_sim::life::LifeCounts { births: t.births + d.births, deaths: [t.deaths[0] + d.deaths[0], t.deaths[1] + d.deaths[1], t.deaths[2] + d.deaths[2]], couples: t.couples + d.couples, graduated: t.graduated + d.graduated, ..Default::default() }
        };
        let emig0 = w.economy.emigrated_total;
        let why0: Vec<u32> = nd_sim::economy::LeaveReason::ALL.iter().map(|r| w.economy.left_for(*r)).collect();
        let mut last_id = w.services.incidents.iter().map(|i| i.id).max().unwrap_or(0);
        let mut calls: BTreeMap<String, u32> = BTreeMap::new();
        let mut times: Vec<f64> = Vec::with_capacity((hours * 60) as usize);
        for _ in 0..hours * 60 {
            let t = Instant::now();
            w.tick(&mut *minds);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            w.drain_events();
            for i in w.services.incidents.iter().filter(|i| i.id > last_id) {
                let k = match (i.kind, i.crime) {
                    (IncidentKind::Crime, Some(c)) => format!("crime:{}", c.label()),
                    (k, _) => k.label().to_string(),
                };
                *calls.entry(k).or_default() += 1;
            }
            last_id = w.services.incidents.iter().map(|i| i.id).max().unwrap_or(last_id).max(last_id);
        }
        // Life events so far: the rolled total plus today's.
        let life = |w: &World| {
            let (t, d) = (&w.society.life.total, &w.society.life.today);
            (t.births + d.births, t.deaths.iter().sum::<u32>() + d.deaths.iter().sum::<u32>(), t.couples + d.couples, t.graduated + d.graduated)
        };
        let (l0, l1) = ((life0.births, life0.deaths.iter().sum::<u32>(), life0.couples, life0.graduated), life(&w));
        let off = w.society.crime.stats.offences_total;
        let offences: Vec<String> = nd_sim::crime::Offence::ALL.iter().map(|o| format!("{} {}", o.key(), off[o.index()] - off0[o.index()])).collect();
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        let mut s = times.clone();
        s.sort_by(f64::total_cmp);
        let (p95, max) = if s.is_empty() { (0.0, 0.0) } else { (s[(s.len() - 1) * 95 / 100], s[s.len() - 1]) };
        let un = unemployment(&w);
        println!("{city}: pop {pop0} -> {} | treasury {treas0:.0} -> {:.0} | tick mean {mean:.1} ms p95 {p95:.1} max {max:.1}", w.citizens.len(), w.economy.treasury);
        println!("  unemployment {:.2}% ({} of {}) -> {:.2}% ({} of {})", un0.2, un0.0, un0.1, un.2, un.0, un.1);
        println!("  studying {stud0} -> {} | campus roll {roll0} -> {}", studying(&w), roll(&w));
        println!("  offences: {} | murders {} | arrests {}", offences.join(", "), w.society.crime.stats.killed_total - killed0, w.society.crime.stats.arrests_total - arr0);
        println!("  calls: {}", calls.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "));
        println!("  births {} deaths {} couples {} graduated {} | emigrated households {}", l1.0 - l0.0, l1.1 - l0.1, l1.2 - l0.2, l1.3 - l0.3, w.economy.emigrated_total - emig0);
        let why: Vec<String> = nd_sim::economy::LeaveReason::ALL.iter().zip(&why0).map(|(r, b)| format!("{r:?} {}", w.economy.left_for(*r) - b)).collect();
        println!("  left town by reason: {}", why.join(", "));
    }
}
