//! [r22-fix] Harvey's flag 2 of 2026-11-29: Habitat 19-E 1052:1, a "glass
//! residence tower" of three floors, drawn as a corner kiosk on its lot.
//! For one building (or, with `all`, every building in the save) prints
//! the style, the lot and how much of the lot the drawn building covers
//! (its bounding box over the lot's area, and its height), and with `all`
//! the buildings drawn far smaller than their lot.
//!
//! `cargo run -p nd_procgen --example r22_lot_fit_probe --profile fast -- <save> [idx:ver | all]`
use nd_procgen::buildings::choose_style;
use nd_procgen::{generate_building, style_extras, BuildingRules, Palette};
use nd_sim::{BuildingId, World};
use slotmap::KeyData;

/// Footprint area (m²) of the drawn mesh's bounding box and its height.
fn drawn(w: &World, b: BuildingId, rules: &BuildingRules, pal: &Palette) -> Option<(String, f32, f32, f32, usize)> {
    let bld = w.buildings.get(b)?;
    let lot = w.footprint(b)?;
    let extras = style_extras(w, b, &[]);
    let style = choose_style(&lot, bld.land_use, bld.floors, bld.tier, bld.seed, rules, &extras);
    let g = generate_building(&lot, bld.land_use, bld.floors, bld.tier, bld.condition, bld.seed, rules, pal, &extras);
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut tris = 0;
    for m in &g.parts {
        tris += m.indices.len() / 3;
        for p in &m.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let base = w.ground_height(lot.center);
    let _ = base;
    Some((style.label().to_string(), (hi[0] - lo[0]).max(0.0) * (hi[2] - lo[2]).max(0.0), lot.area(), hi[1] - lo[1], tris))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = World::read_save(&a[1]).expect("load");
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let which = a.get(2).map(String::as_str).unwrap_or("1052:1");
    if which == "all" {
        let mut small = Vec::new();
        let mut n = 0;
        for (id, b) in w.buildings.iter() {
            if !b.operating() || b.floors < 2 || b.homes + b.jobs == 0 {
                continue;
            }
            let Some((style, bbox, area, h, _)) = drawn(&w, id, &rules, &pal) else { continue };
            n += 1;
            // Drawn on under a fifth of a lot of 150 m² or more, and low.
            if area >= 150.0 && bbox < area * 0.2 && h < 3.5 * b.floors as f32 * 0.6 {
                small.push((id, style, bbox, area, h, b.floors));
            }
        }
        println!("{} of {} buildings drawn on under a fifth of their lot and short of their floors:", small.len(), n);
        for s in small.iter().take(40) {
            println!("  {:?} {} drawn {:.0} m2 of {:.0} m2, {:.1} m tall for {} floors", s.0, s.1, s.2, s.3, s.4, s.5);
        }
        let mut by: std::collections::BTreeMap<String, usize> = Default::default();
        for s in &small {
            *by.entry(s.1.clone()).or_default() += 1;
        }
        println!("by style: {by:?}");
        return;
    }
    let (i, v) = which.split_once(':').map(|(x, y)| (x.parse::<u64>().unwrap(), y.parse::<u64>().unwrap())).unwrap();
    let id: BuildingId = KeyData::from_ffi((v << 32) | i).into();
    let b = &w.buildings[id];
    let lot = w.footprint(id).unwrap();
    println!("{} floors {} tier {:?} lot polygon {:?}", b.name, b.floors, b.tier, lot.polygon);
    println!("{:?}", drawn(&w, id, &rules, &pal));
}
