//! [r34-trees] Trees kept by a new suburb drawn into a forest, before and
//! after the round's clearing rules. A temperate map; a 400 x 260 m grid
//! of streets with houses on every lot is laid where the wild density is
//! highest. Counted over the suburb's box:
//!
//! - wild: the trees the open land grows there with nothing built;
//! - before: what the old rules left (every zone cleared whole, every way
//!   40 m either side, the forest thinned by half within 110 m of a way or
//!   a zone);
//! - after: the forest left off the built lots and the ways' corridors
//!   (and no longer thinned near the city), plus the trees each
//!   built lot kept (`forest::draw_kept`, low houses keep 60 %).
//!
//! `cargo run --profile fast -p nd_procgen --features probes --example tree_keep_probe [seed]`
//! (`LOW=1`: one-storey low-tier houses, else two-storey mid; `KEEP=0..1`
//! sets the share every lot keeps, as the district dial does).

use glam::Vec2;
use nd_procgen::buildings::{generate_building, Extras};
use nd_procgen::climate::{palette_for, Flora};
use nd_procgen::terrain::forest::{draw_kept, forest_spots, ForestField, ForestInput, Species, TreeSpot};
use nd_procgen::{BuildingRules, Palette};
use nd_sim::buildings::{Building, Tier};
use nd_sim::landscape::{Climate, LandscapeParams};
use nd_sim::{LandUse, World, WorldConfig};

fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(11);
    let pal = palette_for(&Palette::default(), Climate::Temperate);
    assert_eq!(pal.flora, Flora::Leafy);
    let field = ForestField::new(seed, pal.flora);
    // The densest 400 x 260 m window of the map's noise.
    let (mut best, mut at) = (f32::MIN, Vec2::ZERO);
    for j in -8..=8 {
        for i in -8..=8 {
            let c = Vec2::new(i as f32 * 90.0, j as f32 * 90.0);
            let d: f32 = (0..25).map(|k| field.noise(c + Vec2::new((k % 5) as f32 * 80.0 - 160.0, (k / 5) as f32 * 52.0 - 104.0))).sum();
            if d > best {
                best = d;
                at = c;
            }
        }
    }
    let mut w = World::new(WorldConfig { seed, emergencies: false, society: false, landscape: LandscapeParams { climate: Climate::Temperate, ..LandscapeParams::flat() }, ..WorldConfig::default() });
    w.economy.treasury = 1e7;
    let (x0, y0, x1, y1) = (at.x - 200.0, at.y - 130.0, at.x + 200.0, at.y + 130.0);
    for k in 0..3 {
        let y = y0 + k as f32 * 130.0;
        w.add_road(&[Vec2::new(x0, y), Vec2::new(x1, y)], 1, 1);
    }
    for k in 0..5 {
        let x = x0 + k as f32 * 100.0;
        w.add_road(&[Vec2::new(x, y0), Vec2::new(x, y1)], 1, 1);
    }
    w.add_zone(vec![Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)], LandUse::Residential);
    let ids: Vec<_> = w.lots.keys().collect();
    for (k, id) in ids.iter().enumerate() {
        let b = w.buildings.insert(Building::new(*id, LandUse::Residential, if std::env::var("LOW").is_ok() { 1 } else { 2 }, if std::env::var("LOW").is_ok() { Tier::Low } else { Tier::Mid }, 100 + k as u64, format!("House {k}"), 0, 0.8));
        w.lots[*id].building = Some(b);
    }
    let lo = Vec2::new(x0, y0);
    let hi = Vec2::new(x1, y1);
    let inside = |p: Vec2| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
    let ground = |_: Vec2| (0.0f32, 1e4f32);
    let draw_y = |_: Vec2| 0.0f32;
    let half = 2400.0;
    let count = |spots: &[TreeSpot]| spots.iter().filter(|s| s.species != Species::Bush && inside(s.p)).count();
    let near_road = |p: Vec2, reach: f32| w.roads.alive_segments().any(|(sid, _)| {
        let (a, b) = w.roads.segment_points(sid);
        nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < reach
    });
    let in_zone = |p: Vec2| w.zones.values().any(|z| nd_sim::zoning::point_in_polygon(p, &z.polygon));
    let open = |_: Vec2| true;
    let never = |_: Vec2| false;
    let wild = forest_spots(&field, seed, &ForestInput { half, ground: &ground, draw_y: &draw_y, clear: &open, near_city: &never });
    // The old rules.
    let old_clear = |p: Vec2| !in_zone(p) && !near_road(p, 40.0);
    let old_near = |p: Vec2| near_road(p, 110.0) || in_zone(p);
    let before = forest_spots(&field, seed, &ForestInput { half, ground: &ground, draw_y: &draw_y, clear: &old_clear, near_city: &old_near });
    // The new: the corridors and the built lots.
    let built: Vec<Vec<Vec2>> = w.built_lot_outlines();
    let new_clear = |p: Vec2| {
        !built.iter().any(|poly| nd_sim::zoning::point_in_polygon(p, poly))
            && !w.roads.alive_segments().any(|(sid, seg)| {
                let (a, b) = w.roads.segment_points(sid);
                nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < seg.corridor_half_width() + nd_sim::vegetation::ROAD_MARGIN
            })
    };
    let after = forest_spots(&field, seed, &ForestInput { half, ground: &ground, draw_y: &draw_y, clear: &new_clear, near_city: &never });
    let rules = BuildingRules::default();
    let lot_inp = ForestInput { half, ground: &ground, draw_y: &draw_y, clear: &open, near_city: &never };
    let mut kept = 0;
    let on_lots = wild.iter().filter(|s| s.species != Species::Bush && built.iter().any(|poly| nd_sim::zoning::point_in_polygon(s.p, poly))).count();
    for id in &ids {
        let lot = w.lots[*id].clone();
        let b = &w.buildings[lot.building.unwrap()];
        let mut g = generate_building(&lot, b.land_use, b.floors, b.tier, b.condition, b.seed, &rules, &pal, &Extras::default());
        let share = std::env::var("KEEP").ok().and_then(|k| k.parse().ok()).unwrap_or(w.keep_trees_share(*id));
        kept += draw_kept(&mut g, &pal, &field, seed, &lot_inp, &lot.polygon, share);
    }
    let (n_wild, n_before, n_after) = (count(&wild), count(&before), count(&after));
    println!("seed {seed}: suburb {} lots, {:.0} x {:.0} m at ({:.0}, {:.0})", ids.len(), hi.x - lo.x, hi.y - lo.y, at.x, at.y);
    println!("wild trees there with nothing built: {n_wild}");
    println!("before (zones cleared, 40 m by every way, thinned near the city): {n_before} ({:.0} %)", 100.0 * n_before as f32 / n_wild.max(1) as f32);
    println!("wild trees on the lots: {on_lots}; low houses keep 60 %");
    println!("after: {n_after} open ground + {kept} kept on the lots = {} ({:.0} %)", n_after + kept, 100.0 * (n_after + kept) as f32 / n_wild.max(1) as f32);
}
