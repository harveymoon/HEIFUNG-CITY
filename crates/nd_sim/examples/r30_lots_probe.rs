//! [r30-junctions] (PT31-32, PT31-33) Lots of a saved city: the lots and
//! buildings at the given points (floors, rooftop storeys, split, pad,
//! land, water, front street), then every built lot whose pad lies under
//! the water surface.
//! `cargo run --profile fast -p nd_sim --features probes --example r30_lots_probe -- <save.ron> [x,y ...]`

use nd_sim::{Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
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
    let under = w.lots_under_water();
    for &lid in under.iter().take(if std::env::var_os("ALL").is_some() { usize::MAX } else { 12 }) {
        let lot = &w.lots[lid];
        println!("UNDER WATER lot {:?} at ({:.1},{:.1}) {:?} pad {:.2} land {:.2} front street at {:.2}", lid, lot.center.x, lot.center.y, lot.land_use, w.lot_pad(lid), w.landscape.height(lot.center), w.road_height(lot.front_segment, lot.front_t));
    }
    // Before r30 the pads followed the street down (`lot_pads_by_street`).
    let docks: std::collections::HashSet<nd_sim::LotId> = w.ports.ports.values().filter_map(|p| p.lot).collect();
    let before = w.lots.iter().filter(|(id, l)| l.building.is_some() && !docks.contains(id) && nd_sim::landscape::lot_pads_by_street(&w.roads, &w.road_z, &w.road_inner, l, &w.landscape).0 < nd_sim::landscape::WATER_LEVEL).count();
    println!("built lots {built}, pad under the water surface {} (levelled as before r30: {before})", under.len());
}
