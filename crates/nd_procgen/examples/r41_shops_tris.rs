//! [r41-shops] Triangles per building kind and distance band for the shops,
//! downtown and towers family: base (always), Mid (700 m), Near (320 m),
//! Close (140 m), averaged over three seeds at the viewer's lot sizes and
//! heights. Run on main and on the branch to compare.
//! `cargo run --profile fast -p nd_procgen --features probes --example r41_shops_tris [-- Style,Style]`

use nd_procgen::buildings::{generate_styled_extras, BuildingRules, Style};
use nd_procgen::surface::Lod;
use nd_procgen::{Extras, Palette};
use nd_sim::roads::{NodeId, SegmentId};
use nd_sim::{LandUse, Lot, Tier, Vec2};

fn lot(w: f32, d: f32, land_use: LandUse) -> Lot {
    let (hw, hd) = (w * 0.5, d * 0.5);
    let c = [Vec2::new(-hw, -hd), Vec2::new(hw, -hd), Vec2::new(hw, hd), Vec2::new(-hw, hd)];
    Lot {
        zone: Default::default(),
        land_use,
        polygon: c.to_vec(),
        corners: c,
        front_edge: [c[0], c[1]],
        center: Vec2::ZERO,
        front_dir: Vec2::new(0.0, -1.0),
        front_segment: SegmentId(0),
        front_t: 0.5,
        access_node: NodeId(0),
        building: None,
        landlocked: false,
        footfall_today: 0,
        footfall_hour: 0,
        car_segment: Some(SegmentId(0)),
        car_point: Vec2::new(0.0, -hd - 3.0),
        park: None,
        shore: Default::default(),
    }
}

/// The family: (style, land use, floors, lot w, lot d).
fn family() -> Vec<(Style, LandUse, u8, f32, f32)> {
    use LandUse::*;
    use Style::*;
    let street = (44.0, 46.0);
    let big = (48.0, 44.0);
    let huge = (75.0, 65.0);
    let mut v = Vec::new();
    for (s, lu, fl, (w, d)) in [
        (Shophouse, Commercial, 3, street),
        (MarketHall, Commercial, 1, huge),
        (RetailBlock, Commercial, 4, street),
        (PodiumOffice, Commercial, 12, street),
        (SlabTower, Commercial, 30, street),
        (TwistTower, Commercial, 30, street),
        (CantileverMall, Commercial, 5, street),
        (PencilTower, Commercial, 20, street),
        (TwinSlab, Commercial, 20, street),
        (GlassTerraces, Commercial, 20, street),
        (Fortress, Commercial, 10, street),
        (Megastructure, Commercial, 30, (130.0, 110.0)),
        (NeonTower, Entertainment, 12, street),
        (NightMarket, Entertainment, 3, street),
        (StripMall, Commercial, 1, huge),
        (Mall, Commercial, 3, huge),
        (MegaMall, Commercial, 4, (130.0, 110.0)),
        (Diner, Commercial, 2, street),
        (NoodleBar, Commercial, 3, street),
        (PizzaPlace, Commercial, 3, street),
        (DriveThrough, Commercial, 1, big),
        (FoodHallShed, Commercial, 2, big),
        (StreetFoodLot, Commercial, 1, big),
        (FineDining, Commercial, 2, street),
        (BubbleTea, Commercial, 2, street),
        (Pub, Entertainment, 3, street),
        (KaraokeBoxes, Entertainment, 4, street),
        (Multiplex, Entertainment, 3, big),
        (Theatre, Entertainment, 3, big),
        (MusicHall, Entertainment, 3, big),
        (BowlingAlley, Entertainment, 2, big),
        (GameArcade, Entertainment, 2, street),
        (Gym, Commercial, 2, street),
        (ComedyClub, Entertainment, 2, street),
        (ShackBar, Entertainment, 1, street),
        (Club, Entertainment, 3, street),
        (Cinema, Entertainment, 3, huge),
        (Casino, Entertainment, 6, huge),
        (LuxeTower, Commercial, 30, street),
        (PoolTower, Commercial, 30, street),
        (TwinTowers, Commercial, 30, (40.0, 36.0)),
        (HelipadTower, Commercial, 30, street),
        (MallPodium, Entertainment, 6, street),
        (BoutiqueRow, Commercial, 3, street),
        (AtriumOffice, Commercial, 8, street),
        (DecoSetback, Commercial, 30, (60.0, 60.0)),
        (Bodega, Commercial, 3, street),
        (ChromeDiner, Commercial, 1, street),
        (Arena, Entertainment, 4, huge),
        (CapsuleHotel, Commercial, 6, street),
        (FoodMarket, Commercial, 1, big),
        (SkyVilla, Residential, 2, huge),
        (StudioBlock, Commercial, 3, big),
        (ResearchLab, Commercial, 5, big),
        (ServerHall, Commercial, 2, big),
        (StartupSheds, Commercial, 2, street),
    ] {
        v.push((s, lu, fl, w, d));
    }
    v
}

/// `-- census <save.ron>...`: how many buildings of each of the family's
/// styles stand in each city.
fn census(paths: &[String]) {
    let rules = BuildingRules::default();
    let fam: Vec<Style> = family().iter().map(|f| f.0).collect();
    for p in paths {
        let w = nd_sim::World::from_save_bytes(&std::fs::read(p).unwrap()).expect("load");
        let mut n = std::collections::BTreeMap::<String, usize>::new();
        let mut all = std::collections::BTreeMap::<String, usize>::new();
        for (id, _) in w.buildings.iter() {
            let Some(s) = nd_procgen::buildings::building_style(&w, id, &rules, None) else { continue };
            *all.entry(format!("{s:?}")).or_default() += 1;
            if fam.contains(&s) {
                *n.entry(format!("{s:?}")).or_default() += 1;
                let b = &w.buildings[id];
                if let Some(l) = w.lots.get(b.lot) {
                    if std::env::var("ND_LIST").is_ok_and(|x| x.split(',').any(|y| y == format!("{s:?}"))) {
                        println!("  {s:?} {id:?} floors {} at {:.1},{:.1} front {:.3},{:.3} w {:.0} d {:.0}", b.floors, l.center.x, l.center.y, l.front_dir.x, l.front_dir.y, l.width(), l.depth());
                    }
                }
            }
        }
        let mut v: Vec<_> = n.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        println!("{p}: {} buildings; family: {v:?}", w.buildings.len());
        let mut v: Vec<_> = all.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        println!("  top styles: {:?}", &v[..v.len().min(40)]);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "census") {
        census(&args[2..]);
        return;
    }
    let only: Option<Vec<String>> = std::env::args().nth(1).map(|a| a.split(',').map(|s| s.to_string()).collect());
    let rules = BuildingRules::default();
    let pal = Palette::default();
    println!("{:<16} {:>4} {:>8} {:>8} {:>8} {:>8} {:>8}", "style", "fl", "base", "mid", "near", "close", "total");
    for (style, lu, floors, w, d) in family() {
        if only.as_ref().is_some_and(|o| !o.iter().any(|x| x == &format!("{style:?}"))) {
            continue;
        }
        let lot = lot(w, d, lu);
        let mut sum = [0usize; 4];
        let seeds = [11u64, 12, 13];
        for &seed in &seeds {
            for tier in [Tier::Mid, Tier::High] {
                let ex = Extras { powered: 1.0, dynamic_lights: true, ..Extras::default() };
                let g = generate_styled_extras(&lot, lu, floors, tier, 0.6, seed, style, &rules, &pal, &ex);
                sum[0] += g.base_triangle_count();
                sum[1] += g.detail_triangle_count(Lod::Mid);
                sum[2] += g.detail_triangle_count(Lod::Near);
                sum[3] += g.detail_triangle_count(Lod::Close);
            }
        }
        let n = seeds.len() * 2;
        let a: Vec<usize> = sum.iter().map(|s| s / n).collect();
        println!("{:<16} {:>4} {:>8} {:>8} {:>8} {:>8} {:>8}", format!("{style:?}"), floors, a[0], a[1], a[2], a[3], a.iter().sum::<usize>());
    }
}
