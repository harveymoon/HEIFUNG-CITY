//! [r25-walled] Street kit probe: load a save and count what the kits draw.
//! `cargo run --profile fast -p nd_procgen --example kit_probe -- saves/big82.ron`
use nd_procgen::street::{generate_street_dressed, StreetInput, StreetLayer};
fn main() {
    let path = std::env::args().nth(1).expect("save path");
    let w = nd_sim::World::read_save(&path).expect("load");
    let pal = nd_procgen::Palette::default();
    let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
    let inp = StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner: if w.relief { &w.road_inner } else { &[] }, layer: StreetLayer::Surface, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[] };
    let t = std::time::Instant::now();
    let (g, d) = generate_street_dressed(&inp, Some(&w.districts));
    let ms = t.elapsed().as_millis();
    let t = std::time::Instant::now();
    let plain = nd_procgen::street::generate_street(&inp);
    println!("dressed {ms} ms, plain {} ms", t.elapsed().as_millis());
    let mut keys: Vec<_> = d.lamp_tones.iter().map(|(k, t)| (k.0 / 10, k.1 / 10, t.k)).collect();
    keys.sort_by_key(|k| (k.0, k.1));
    for k in keys.iter().step_by((keys.len() / 12).max(1)) {
        println!("tone at {} {} k {}", k.0, k.1, k.2);
    }
    println!("lamps {} (plain {}), tones {}, cells {}, cell tris {}, puddle verts {}, street tris {} (plain {})", g.lamps.len(), plain.lamps.len(), d.lamp_tones.len(), d.cells.len(), d.cells.iter().map(|c| c.triangle_count()).sum::<usize>(), d.puddles.positions.len(), g.triangle_count(), plain.triangle_count());
}
#[allow(dead_code)]
fn _unused() {}
