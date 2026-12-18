//! [r40-hunt] Damages a saved city the way a cut, hand-edited or half-written
//! save could (things removed without their references, numbers out of
//! range), loads it again through the save path and plays it a while: any
//! panic is a crash the load repair missed. Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r40_damage_probe -- <save.ron> [trials] [ticks]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;

/// A small deterministic generator (no world RNG).
struct Mix(u64);
impl Mix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() as usize) % n }
    }
}

fn damage(w: &mut World, trial: u64, m: &mut Mix) -> String {
    let share = 1 + (trial % 5) as usize; // percent of each kind taken out
    let mut said = Vec::new();
    match trial % 6 {
        0 => {
            let ids: Vec<_> = w.citizens.keys().collect();
            let n = ids.len() * share / 100;
            for _ in 0..n {
                let id = ids[m.pick(ids.len())];
                w.citizens.remove(id);
            }
            said.push(format!("{n} citizens cut"));
        }
        1 => {
            let ids: Vec<_> = w.buildings.keys().collect();
            let n = ids.len() * share / 100;
            for _ in 0..n {
                let id = ids[m.pick(ids.len())];
                w.buildings.remove(id);
            }
            said.push(format!("{n} buildings cut"));
        }
        2 => {
            let ids: Vec<_> = w.households.keys().collect();
            let n = ids.len() * share / 100;
            for _ in 0..n {
                let id = ids[m.pick(ids.len())];
                w.households.remove(id);
            }
            said.push(format!("{n} households cut"));
        }
        3 => {
            let ids: Vec<_> = w.lots.keys().collect();
            let n = ids.len() * share / 100;
            for _ in 0..n {
                let id = ids[m.pick(ids.len())];
                w.lots.remove(id);
            }
            said.push(format!("{n} lots cut"));
        }
        4 => {
            let ids: Vec<_> = w.traffic.cars.keys().collect();
            let n = ids.len() * share / 100;
            for _ in 0..n {
                let id = ids[m.pick(ids.len())];
                w.traffic.cars.remove(id);
            }
            said.push(format!("{n} cars cut"));
        }
        _ => {
            // Everything a little.
            let c: Vec<_> = w.citizens.keys().collect();
            let b: Vec<_> = w.buildings.keys().collect();
            let h: Vec<_> = w.households.keys().collect();
            let l: Vec<_> = w.lots.keys().collect();
            let v: Vec<_> = w.traffic.cars.keys().collect();
            for _ in 0..share * 3 {
                w.citizens.remove(c[m.pick(c.len())]);
                w.buildings.remove(b[m.pick(b.len())]);
                w.households.remove(h[m.pick(h.len())]);
                w.lots.remove(l[m.pick(l.len())]);
                if !v.is_empty() {
                    w.traffic.cars.remove(v[m.pick(v.len())]);
                }
            }
            said.push(format!("{} of each kind cut", share * 3));
        }
    }
    said.join(", ")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let trials: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(12);
    let ticks: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(240);
    let stores = vec![std::path::Path::new(&args[1]).parent().unwrap().join("sites")];
    let base = World::read_save(&args[1]).expect("load");
    let ron = base.to_ron().unwrap();
    drop(base);
    let mut bad = 0;
    for trial in 0..trials {
        let mut m = Mix(trial * 7919 + 13);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut w = World::from_save_bytes_with(ron.as_bytes(), &stores).expect("reload");
            let what = damage(&mut w, trial, &mut m);
            let damaged = w.to_ron().unwrap();
            drop(w);
            let mut w = match World::from_save_bytes_with(damaged.as_bytes(), &stores) {
                Ok(w) => w,
                Err(e) => return format!("{what}: refused: {}", e.chars().take(200).collect::<String>()),
            };
            let mut minds = HybridMind::new(Box::new(MockBackend::default()));
            for _ in 0..ticks {
                w.tick(&mut minds);
                w.drain_events();
            }
            // And saved and loaded once more.
            let again = w.to_ron().unwrap();
            let w2 = World::from_save_bytes_with(again.as_bytes(), &stores).expect("second reload");
            format!("{what}: ok, pop {} -> {}", w.citizens.len(), w2.citizens.len())
        }));
        match r {
            Ok(s) => println!("trial {trial}: {s}"),
            Err(e) => {
                bad += 1;
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                println!("trial {trial}: PANIC {msg}");
            }
        }
    }
    println!("{bad} of {trials} trials panicked");
}
