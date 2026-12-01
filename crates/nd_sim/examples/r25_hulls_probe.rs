//! [r25-flagsb] (PT30-14) Counts overlapping hulls over some game days of a
//! saved city: per kind pair, moving or moored, with the first few places.
//! `cargo run --profile fast -p nd_sim --example r25_hulls_probe -- <save.ron> [days] [show]`
use nd_minds::RuleBasedMind;
use nd_sim::World;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let show: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(12);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    println!("hulls {} (ships {}, boats {}, trawlers {})", w.hulls(1.0).len(), w.ports.ships.len(), w.boats.boats.len(), w.fishing.fleets.values().map(|f| f.boats.len()).sum::<usize>());
    for d in 1..=days {
        let mut kinds: BTreeMap<(String, &str), (u32, u32)> = BTreeMap::new();
        let mut pairs: BTreeMap<(nd_sim::world::HullId, nd_sim::world::HullId), u32> = BTreeMap::new();
        let (mut pair_ticks, mut shown) = (0u32, 0usize);
        let t0 = std::time::Instant::now();
        for _ in 0..1440 {
            w.tick(&mut m);
            for (a, b) in w.hull_overlaps(4) {
                pair_ticks += 1;
                let state = match (a.moving, b.moving) {
                    (true, true) => "both under way",
                    (false, false) => "both lying still",
                    _ => "one under way",
                };
                let (x, y) = if a.what <= b.what { (a.what, b.what) } else { (b.what, a.what) };
                let e = kinds.entry((format!("{x} / {y}"), state)).or_default();
                e.0 += 1;
                let first = pairs.insert((a.id, b.id), 1).is_none();
                if first {
                    e.1 += 1;
                    if shown < show {
                        shown += 1;
                        println!("  tick {} {:?} / {:?}", w.clock.tick, a.id, b.id);
                        println!("  day {} {:02}:{:02} {} at ({:.0},{:.0}) / {} at ({:.0},{:.0}) {state}", w.clock.day(), w.clock.minute_of_day() / 60, w.clock.minute_of_day() % 60, a.what, a.at.x, a.at.y, b.what, b.at.x, b.at.y);
                    }
                }
            }
        }
        println!("day {d}: overlapping pair-ticks {pair_ticks}, distinct pairs {} | population {} treasury {:.0} | {:.0}s", pairs.len(), w.citizens.len(), w.economy.treasury, t0.elapsed().as_secs_f32());
        for ((k, state), (ticks, n)) in &kinds {
            println!("    {k:<44} {state:<18} pair-ticks {ticks:>6} pairs {n}");
        }
    }
}
