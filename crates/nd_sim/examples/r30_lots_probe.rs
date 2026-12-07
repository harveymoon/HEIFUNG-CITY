//! [r30-junctions] (PT31-32, PT31-33) Lots of a saved city: the lots and
//! buildings at the given points (floors, rooftop storeys, split, pad,
//! land, water, front street), then every built lot whose pad lies under
//! the water surface.
//! `cargo run --profile fast -p nd_sim --features probes --example r30_lots_probe -- <save.ron> [x,y ...]`

use nd_sim::{Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    for a in &args[2..] {
        // `x,y` (lots within 6 m) or `b<index>` (the lot of that building).
        let by_building = a.strip_prefix('b').map(|i| format!("BuildingId({i}v"));
        let p = a.split_once(',').map(|(x, y)| Vec2::new(x.parse().unwrap(), y.parse().unwrap()));
        for (lid, lot) in w.lots.iter() {
            let hit = match (&by_building, p) {
                (Some(k), _) => lot.building.is_some_and(|b| format!("{b:?}").starts_with(k.as_str())),
                (None, Some(p)) => lot.center.distance(p) <= 6.0,
                _ => false,
            };
            if !hit {
                continue;
            }
            let seg = w.roads.try_segment(lot.front_segment);
            println!("lot {:?} at ({:.1},{:.1}) use {:?} pad {:.2} land(center) {:.2} ground {:.2} water(center) {} front seg {} tunnel {:?} bridge {:?} way {:.2}", lid, lot.center.x, lot.center.y, lot.land_use, w.lot_pad(lid), w.landscape.height(lot.center), w.ground_height(lot.center), w.landscape.is_water(lot.center), lot.front_segment.0, seg.map(|s| s.tunnel), seg.map(|s| s.bridge), w.road_height(lot.front_segment, lot.front_t));
            let lands: Vec<String> = lot.polygon.iter().map(|q| format!("{:.1}{}", w.landscape.height(*q), if w.landscape.is_water(*q) { "w" } else { "" })).collect();
            println!("   corners land {}", lands.join(" "));
            if let Some(b) = lot.building.and_then(|b| w.buildings.get(b).map(|x| (b, x))) {
                let (bid, b) = b;
                println!("   building {:?} {:?} floors {} rooftop {} split {} tier {:?} homes {} seed {} construction {}", bid, b.name, b.floors, b.rooftop, b.split, b.tier, b.homes, b.seed, b.construction.is_some());
            }
        }
    }
    let built = w.lots.values().filter(|l| l.building.is_some()).count();
    // After: the built ground under the lot against the water beside it.
    let under = w.lots_under_water();
    for &lid in under.iter().take(if std::env::var_os("ALL").is_some() { usize::MAX } else { 12 }) {
        let lot = &w.lots[lid];
        let samples: Vec<String> = lot.polygon.iter().map(|p| p.lerp(lot.center, 0.25)).map(|p| format!("({:.0},{:.0}) g {:.2}{}", p.x, p.y, w.ground_height(p), if w.landscape.is_water(p) { " w" } else { "" })).collect();
        println!("   samples {}", samples.join(" "));
        println!("UNDER WATER lot {:?} at ({:.1},{:.1}) {:?} pad {:.2} ground {:.2} land {:.2} front street at {:.2}", lid, lot.center.x, lot.center.y, lot.land_use, w.lot_pad(lid), w.ground_height(lot.center), w.landscape.height(lot.center), w.road_height(lot.front_segment, lot.front_t));
    }
    // Before r30 every lot was levelled to its street's carriageway.
    let docks: std::collections::HashSet<nd_sim::LotId> = w.ports.ports.values().filter_map(|p| p.lot).collect();
    let (mut old_low, mut old_wet) = (0, 0);
    for (id, l) in w.lots.iter() {
        if l.building.is_none() || docks.contains(&id) {
            continue;
        }
        let street = nd_sim::landscape::way_height(&w.roads, &w.road_z, &w.road_inner, l.front_segment, l.front_t);
        let bridge = w.roads.try_segment(l.front_segment).is_none_or(|s| s.bridge);
        let old = if bridge { continue } else { nd_sim::landscape::lot_pads_at(&w.landscape, l, street).0 };
        if old >= nd_sim::landscape::WATER_LEVEL {
            continue;
        }
        old_low += 1;
        let reach = l.polygon.iter().map(|p| p.distance(l.center)).fold(0.0f32, f32::max) + 20.0;
        let wet = w.landscape.water_distance(l.center) <= reach;
        old_wet += wet as usize;
        if std::env::var_os("LIST").is_some() {
            let b = l.building.and_then(|b| w.buildings.get(b));
            println!(
                "OLD LOW lot {:?} at ({:.1},{:.1}) {:?} {:?} old pad {:.2} now {:.2} (+{:.1}) land {:.2} water {:.0} m {} front {} sunken {}",
                id, l.center.x, l.center.y, l.land_use, b.map(|b| b.name.clone()), old, w.lot_pad(id), w.lot_pad(id) - old, w.landscape.height(l.center), w.landscape.water_distance(l.center), if wet { "BY WATER" } else { "inland" }, l.front_segment.0, nd_sim::landscape::sunken_front(&w.roads, l.front_segment)
            );
        }
    }
    println!("built lots {built}; under the water beside them now (built ground): {}; levelled as before r30: {old_low} with the pad under the water level, {old_wet} of them by the water", under.len());
}
