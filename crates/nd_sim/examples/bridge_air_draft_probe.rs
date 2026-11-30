//! [sc-cross] Do ships and boats pass under the road bridges, and with how
//! much room? Loads a saved city, lists its bridges over water (deck height
//! above the water) and runs it for some ticks, noting every ship and boat
//! seen on the water under a bridge deck, by kind, with the clearance there
//! and the kind's air draft (`ShipKind::air_draft`, `BoatKind::air_draft`).
//!
//! `cargo run --profile fast -p nd_sim --example bridge_air_draft_probe -- <save.ron> [ticks]`

use nd_minds::RuleBasedMind;
use nd_sim::landscape::WATER_LEVEL;
use nd_sim::World;
use std::collections::{BTreeMap, BTreeSet};

/// Distance from a point to segment ab, and how far along it (0..1).
fn seg_dist(p: glam::Vec2, a: glam::Vec2, b: glam::Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p.distance(a + ab * t), t)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1440);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    // Bridge segments with a point over water: (id, a, b, half width).
    let bridges: Vec<_> = w
        .roads
        .alive_segments()
        .filter(|(_, s)| s.bridge)
        .map(|(id, s)| {
            let (a, b) = w.roads.segment_points(id);
            (id, a, b, s.half_width())
        })
        .filter(|(_, a, b, _)| (0..16).any(|k| w.landscape.is_water(a.lerp(*b, (k as f32 + 0.5) / 16.0))))
        .collect();
    let decks: Vec<f32> = bridges.iter().map(|(id, ..)| w.road_height(*id, 0.5) - WATER_LEVEL).collect();
    println!("bridge segments over water: {}; deck above water min {:.2} max {:.2} m", bridges.len(), decks.iter().cloned().fold(f32::MAX, f32::min), decks.iter().cloned().fold(f32::MIN, f32::max));
    let mut m = RuleBasedMind::default();
    // kind -> (ids seen under a bridge, least clearance, air draft)
    let mut under: BTreeMap<String, (BTreeSet<String>, f32, f32)> = BTreeMap::new();
    let mut seen: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut check = |kind: String, id: String, p: glam::Vec2, air: f32, w: &World, under: &mut BTreeMap<String, (BTreeSet<String>, f32, f32)>| {
        seen.entry(kind.clone()).or_default().insert(id.clone());
        if !w.landscape.is_water(p) {
            return;
        }
        for (sid, a, b, hw) in &bridges {
            let (d, t) = seg_dist(p, *a, *b);
            if d < *hw + 1.0 {
                // The underside: the deck less its structure (`BRIDGE_DECK`).
                let clear = w.road_height(*sid, t) - 1.4 - WATER_LEVEL;
                let e = under.entry(kind.clone()).or_insert((BTreeSet::new(), f32::MAX, air));
                e.0.insert(id.clone());
                e.1 = e.1.min(clear);
            }
        }
    };
    for _ in 0..ticks {
        w.tick(&mut m);
        let ships: Vec<_> = w.ports.ships.iter().map(|(id, s)| (format!("ship {:?}", s.kind), format!("{id:?}"), s.pose().0, s.kind.air_draft())).collect();
        for (k, id, p, air) in ships {
            check(k, id, p, air, &w, &mut under);
        }
        let boats: Vec<_> = w.boats.boats.iter().filter(|(_, b)| b.trip.is_some()).map(|(id, b)| (format!("boat {:?}", b.kind), format!("{id:?}"), b.pose(1.0).0, b.kind.air_draft())).collect();
        for (k, id, p, air) in boats {
            check(k, id, p, air, &w, &mut under);
        }
    }
    println!("after {ticks} ticks:");
    for (k, ids) in &seen {
        match under.get(k) {
            Some((u, clear, air)) => println!("  {k}: {} seen, {} under a bridge, least clearance {:.2} m, air draft {:.1} m{}", ids.len(), u.len(), clear, air, if air > clear { "  <-- HITS" } else { "" }),
            None => println!("  {k}: {} seen, none under a bridge", ids.len()),
        }
    }
}
