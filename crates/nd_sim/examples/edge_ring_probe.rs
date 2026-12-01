//! [r24-edge] A saved city as it is, or grown to ring `r` of tiles (4 is
//! 10.8 km across, 6 is 15.6 km): load time, the time to take the land in,
//! the edge ring, the ways' far ends, tick time (mean and p99) over some
//! ticks and the save's size. Not part of the game.
//! `cargo run --profile fast -p nd_sim --example edge_ring_probe -- <save.ron> [ring] [ticks] [out.ron]`
//! (`out.ron`: the grown city written there, gzipped, for the game to load.)
//! (ring 0 or 1: the land as saved.) Peak memory: run it under PowerShell's
//! `Start-Process -PassThru -Wait` and read `PeakWorkingSet64`.

use nd_minds::RuleBasedMind;
use nd_sim::World;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ring: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let ticks: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(120);
    let t0 = Instant::now();
    let bytes = std::fs::read(&args[1]).expect("read");
    let mut w = World::from_save_bytes(&bytes).expect("load");
    println!("load {:.2} s ({} MB text), population {}, tiles {:?}", t0.elapsed().as_secs_f64(), bytes.len() / 1_000_000, w.citizens.len(), w.landscape.tiles);
    if ring > 1 {
        let mut tiles = Vec::new();
        for j in -ring..=ring {
            for i in -ring..=ring {
                if i.abs().max(j.abs()) > 1 {
                    tiles.push((i, j));
                }
            }
        }
        let t = Instant::now();
        w.grant_tiles(&tiles);
        println!("grant to ring {ring}: {:.2} s", t.elapsed().as_secs_f64());
    }
    let e = w.landscape.edge_ring();
    println!("owned half {:.0}, land half {:.0}, edge ring {e:?}", w.landscape.owned_half(), w.landscape.land_half());
    let ends: Vec<_> = w.roads.leaf_nodes().into_iter().chain(w.roads.rail_leaf_nodes()).map(|n| w.roads.node(n).pos).filter(|p| w.landscape.is_elsewhere(*p)).collect();
    let nearest = ends.iter().map(|p| p.x.abs().max(p.y.abs())).fold(f32::MAX, f32::min);
    println!("ways to elsewhere: {} ends, nearest {:.0} m out; highway ends {:?}", ends.len(), nearest, { let (a, b) = w.highway_ends(); (a.len(), b.len()) });
    let mut m = RuleBasedMind::default();
    let mut times = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let t = Instant::now();
        w.tick(&mut m);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(|a, b| a.total_cmp(b));
    let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
    let p99 = times.get(((times.len() as f64) * 0.99) as usize).or(times.last()).copied().unwrap_or(0.0);
    println!("tick over {ticks}: mean {mean:.1} ms, p99 {p99:.1} ms; through cars {}", w.through_cars());
    let t = Instant::now();
    let text = w.to_save_ron().expect("save");
    let ms = t.elapsed().as_secs_f64();
    let mut gz = Vec::new();
    w.write_ron_gz(&mut gz).expect("gz");
    println!("save {ms:.2} s, {} MB text, {} MB gzipped", text.len() / 1_000_000, gz.len() / 1_000_000);
    if let Some(out) = args.get(4) {
        std::fs::write(out, &gz).expect("write save");
        println!("wrote {out}");
    }
}
