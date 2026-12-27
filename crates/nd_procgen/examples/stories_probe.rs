//! [r25-stories] A save's district stories, end to end, as one fingerprint:
//! every building's style and mesh (as the game draws it), the street mesh
//! and its kits, then `days` game days of the sim (the world's fingerprint,
//! population, treasury and the mean tick time). Two builds that print the
//! same hashes draw and simulate the city the same. Uses only what main has
//! too, so the same file runs on both.
//! `cargo run --profile fast -p nd_procgen --example stories_probe -- <save.ron> [days] [nomesh]`

use nd_minds::RuleBasedMind;
use nd_procgen::buildings::{building_style, generate_building, style_extras, BuildingRules};
use nd_procgen::street::{generate_street_dressed, StreetInput, StreetLayer};
use nd_procgen::Palette;
use std::time::Instant;

fn feed(h: &mut u64, x: u64) {
    *h = nd_sim::hash::mix(*h, x);
}

fn mesh_hash(h: &mut u64, m: &nd_procgen::mesh::MeshData) {
    feed(h, m.positions.len() as u64);
    for (p, c) in m.positions.iter().zip(&m.colors) {
        for v in p.iter().chain(c.iter()) {
            feed(h, v.to_bits() as u64);
        }
    }
    for i in &m.indices {
        feed(h, *i as u64);
    }
}

fn geo_hash(h: &mut u64, g: &nd_procgen::surface::Geometry) {
    for m in g.parts.iter().chain(g.detail.iter().flatten()) {
        mesh_hash(h, m);
    }
    feed(h, g.lamps.len() as u64);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("a save");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let meshes = !args.iter().any(|a| a == "nomesh");
    let mut w = nd_sim::World::read_save(path).expect("load");
    let (rules, pal) = (BuildingRules::default(), Palette::default());
    println!("{path}: day {}, {} buildings, {} districts, stories {:?}", w.clock.day(), w.buildings.len(), w.districts.list.len(), w.districts.list.iter().map(|d| d.story_label()).collect::<Vec<_>>());
    let mut styles = 0u64;
    for (id, _) in w.buildings.iter() {
        let s = building_style(&w, id, &rules, None);
        feed(&mut styles, nd_sim::hash::fnv_bytes(format!("{id:?}{s:?}").bytes()));
    }
    println!("styles {styles:016x}");
    if meshes {
        let t = Instant::now();
        let mut mh = 0u64;
        let mut n = 0;
        for (id, b) in w.buildings.iter() {
            if b.is_tenant() {
                continue;
            }
            let Some(lot) = w.footprint(id) else { continue };
            let ex = style_extras(&w, id, &[]);
            let g = generate_building(&lot, b.land_use, b.floors, b.tier, b.condition, b.seed, &rules, &pal, &ex);
            geo_hash(&mut mh, &g);
            n += 1;
        }
        println!("building meshes {mh:016x} ({n} in {:.1} s)", t.elapsed().as_secs_f32());
        let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
        let inp = StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner: if w.relief { &w.road_inner } else { &[] }, layer: StreetLayer::Surface, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None };
        let (g, d) = generate_street_dressed(&inp, Some(&w.districts));
        let mut sh = 0u64;
        geo_hash(&mut sh, &g);
        for c in &d.cells {
            geo_hash(&mut sh, c);
        }
        mesh_hash(&mut sh, &d.puddles);
        feed(&mut sh, d.lamp_tones.len() as u64);
        println!("streets {sh:016x}");
    }
    if days == 0 {
        return;
    }
    let mut m = RuleBasedMind::default();
    let end = w.clock.day() + days;
    let t = Instant::now();
    let mut ticks = 0u64;
    while w.clock.day() < end {
        w.tick(&mut m);
        w.events.clear();
        ticks += 1;
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / ticks.max(1) as f64;
    let (h, n) = w.fingerprint().expect("fingerprint");
    println!("day {} pop {} treasury {:.0} tick {ms:.2} ms fingerprint {h:016x} ({n} bytes)", w.clock.day(), w.citizens.len(), w.economy.treasury);
}
