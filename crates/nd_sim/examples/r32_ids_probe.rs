//! [r32-ids] Round 32 lane-id and lot-key probe (deleted when the round merges).
//!
//! ```text
//! cargo run --profile fast -p nd_sim --features probes --example r32_ids_probe -- keep <save.ron>
//!     the learned lane times (EtaCache) before and after adding a street away from the rest
//! cargo run --profile fast -p nd_sim --features probes --example r32_ids_probe -- day <save.ron> [hours]
//!     one game day: population, treasury, tick mean / p95 / max
//! ```

use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;
use std::time::Instant;

fn counts(w: &World) -> (usize, usize) {
    let net = &w.traffic.net;
    let e = &w.vehicles.eta;
    (e.usual.get(net).map_or(0, |m| m.len()), e.lanes.get(net).map_or(0, |m| m.len()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");
    let save = args.get(1).expect("a save");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let mut w = World::read_save(save).unwrap_or_else(|e| panic!("{save}: {e}"));
    match mode {
        "keep" => {
            for _ in 0..120 {
                w.tick(&mut minds);
                w.drain_events();
            }
            let before = counts(&w);
            let (lanes, v0) = (w.traffic.net.lanes.len(), w.traffic.net.version);
            // A short street on open ground, away from every road: an edit
            // that keeps every road there was.
            let e = w.config.half_extent * 0.9;
            let far = |p: nd_sim::Vec2| w.roads.nodes.iter().all(|n| n.pos.distance(p) > 150.0);
            let spot = (0..40).flat_map(|i| (0..40).map(move |j| nd_sim::Vec2::new(-e + 2.0 * e * i as f32 / 39.0, -e + 2.0 * e * j as f32 / 39.0))).find(|&p| far(p)).expect("open ground");
            let t = Instant::now();
            w.add_road(&[spot, spot + nd_sim::Vec2::new(60.0, 0.0)], 1, 1);
            let relay = t.elapsed().as_secs_f64();
            w.tick(&mut minds);
            let after = counts(&w);
            println!("{save}: lanes {lanes} -> {} (network {v0} -> {}) | usual times {} -> {} | fresh times {} -> {} | edit {relay:.1} s", w.traffic.net.lanes.len(), w.traffic.net.version, before.0, after.0, before.1, after.1);
        }
        "day" => {
            let hours: u64 = args.get(2).and_then(|h| h.parse().ok()).unwrap_or(24);
            let mut times = Vec::new();
            for _ in 0..hours * 60 {
                let t = Instant::now();
                w.tick(&mut minds);
                times.push(t.elapsed().as_secs_f64() * 1000.0);
                w.drain_events();
            }
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            times.sort_by(f64::total_cmp);
            let p95 = times[(times.len() - 1) * 95 / 100];
            println!("{save}: day {} pop {} treasury {:.0} | tick mean {mean:.1} ms p95 {p95:.1} max {:.1}", w.clock.day() + 1, w.citizens.len(), w.economy.treasury, times[times.len() - 1]);
        }
        _ => panic!("keep | day"),
    }
}
