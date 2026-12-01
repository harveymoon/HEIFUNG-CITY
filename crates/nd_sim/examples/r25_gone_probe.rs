//! [r25-flagsb] (PT30-16) Counts the vehicles taken off the road in a game
//! day of a saved city: at the map edge, driving in at a gate, or simply
//! gone at the kerb (lorries and the rest apart), with population, treasury
//! and seconds a day. `r25_gone_probe <save.ron> [days]`
use nd_minds::RuleBasedMind;
use nd_sim::World;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    for d in 1..=days {
        let t0 = std::time::Instant::now();
        // (edge, drove in, on the road) for lorries and for the rest.
        let (mut lorry, mut rest) = ([0u32; 3], [0u32; 3]);
        let mut bodies: BTreeMap<String, u32> = BTreeMap::new();
        for _ in 0..1440 {
            w.tick(&mut m);
            for g in std::mem::take(&mut w.traffic.gone) {
                let k = if g.drove_in { 1 } else if w.landscape.beyond_map_edge(g.pos, -150.0) { 0 } else { 2 };
                if g.lorry { lorry[k] += 1 } else { rest[k] += 1 }
                if k == 2 {
                    *bodies.entry(format!("{}{:?}", if g.lorry { "lorry " } else { "" }, g.body)).or_default() += 1;
                }
            }
        }
        let secs = t0.elapsed().as_secs_f32();
        println!("day {d}: population {} treasury {:.0} | {secs:.0}s ({:.1} ms a tick)", w.citizens.len(), w.economy.treasury, secs * 1000.0 / 1440.0);
        println!("  lorries off the road: {} at the map edge, {} driving in at a gate, {} gone at the kerb", lorry[0], lorry[1], lorry[2]);
        println!("  other vehicles: {} at the map edge, {} driving in at a gate, {} gone at the kerb (cars parking, cabs and service vehicles at their base among them)", rest[0], rest[1], rest[2]);
        let mut top: Vec<(u32, String)> = bodies.into_iter().map(|(k, n)| (n, k)).collect();
        top.sort_by(|a, b| b.cmp(a));
        println!("  gone at the kerb by body: {}", top.iter().take(12).map(|(n, k)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
    }
}
