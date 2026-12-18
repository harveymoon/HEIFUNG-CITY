//! [r41-districts] Triangles per building kind and band for the district
//! styles and the Hong Kong kinds that draw with `buildings/hk.rs`: mean over
//! three tiers, three heights and three seeds on the largest test lot. Uses
//! only what main has too, so the same file runs before and after.
//!
//! cargo run --profile fast -p nd_procgen --features probes --example r41_district_tris

use glam::Vec2;
use nd_procgen::buildings::{generate_styled_extras, BuildingRules, Extras, Style};
use nd_procgen::{Lod, Palette};
use nd_sim::{LandUse, Lot, Tier};

fn lot(lu: LandUse) -> Lot {
    use nd_sim::roads::RoadNetwork;
    use nd_sim::zoning::{generate_lots, Zone, ZoneId};
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, -40.0), Vec2::new(300.0, -40.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-120.0, -300.0), Vec2::new(60.0, 300.0)], 1, 1);
    let zone = Zone { polygon: vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)], land_use: lu };
    let mut lots = slotmap::SlotMap::with_key();
    generate_lots(ZoneId::default(), &zone, &roads, &mut lots, &[]);
    let mut v: Vec<Lot> = lots.values().filter(|l| l.usable()).cloned().collect();
    v.sort_by(|a, b| nd_sim::geom::polygon_area(&b.polygon).abs().total_cmp(&nd_sim::geom::polygon_area(&a.polygon).abs()));
    v.swap_remove(0)
}

fn main() {
    let hk = [Style::WalledCity, Style::PencilTower, Style::TwinSlab, Style::Megastructure, Style::FusedBlock, Style::ClinicRow];
    let arch = [Style::LedgeHouse, Style::PrairieHall, Style::HillChapel, Style::SkySlab, Style::FanLibrary, Style::CultureHouse];
    let dirty = [Style::Smelter, Style::Feedlot, Style::ChemicalWorks];
    let brick = [Style::BrickRow, Style::WarehouseLoft, Style::MillLofts, Style::BrickWorkshop, Style::CornerPub, Style::UnionHall, Style::LoftEstate];
    let mut all: Vec<(Style, LandUse)> = Vec::new();
    all.extend(hk.iter().map(|s| (*s, LandUse::Residential)));
    all.extend(Style::LANTERN.iter().chain(Style::OLD_STONE.iter()).chain(Style::SOLARPUNK.iter()).chain(Style::PATCHWORK.iter()).chain(Style::AFTERGLOW.iter()).chain(brick.iter()).chain(arch.iter()).map(|s| (*s, LandUse::Residential)));
    all.extend(dirty.iter().map(|s| (*s, LandUse::Industrial)));
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = [(LandUse::Residential, lot(LandUse::Residential)), (LandUse::Industrial, lot(LandUse::Industrial))];
    println!("{:<34} {:>8} {:>8} {:>8} {:>8} {:>8}", "style", "base", "mid", "near", "close", "total");
    for (style, lu) in all {
        let l = &lots.iter().find(|(u, _)| *u == lu).unwrap().1;
        let mut s = [0usize; 4];
        let mut n = 0;
        for tier in [Tier::Low, Tier::Mid, Tier::High] {
            for floors in [3u8, 6, 12] {
                for seed in [3u64, 17, 41] {
                    let g = generate_styled_extras(l, lu, floors, tier, 0.6, seed, style, &rules, &pal, &Extras { dynamic_lights: true, ..Extras::default() });
                    s[0] += g.base_triangle_count();
                    s[1] += g.detail_triangle_count(Lod::Mid);
                    s[2] += g.detail_triangle_count(Lod::Near);
                    s[3] += g.detail_triangle_count(Lod::Close);
                    n += 1;
                }
            }
        }
        let m: Vec<usize> = s.iter().map(|x| x / n).collect();
        println!("{:<34} {:>8} {:>8} {:>8} {:>8} {:>8}", format!("{style:?}"), m[0], m[1], m[2], m[3], m.iter().sum::<usize>());
    }
}
