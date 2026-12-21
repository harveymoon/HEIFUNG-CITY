//! [r4-tiles] Buying land round the city: the bought ground is the far
//! land the horizon showed, the starting map is untouched, roads and trips
//! run across the seam, saves keep only which tiles are owned.

use super::*;
use crate::landscape::far::FarLand;
use crate::landscape::{outer_tiles, tile_of, tile_rect, LandscapeParams, LandscapePreset, GROWN_HALF, LAND_HALF};

fn world(preset: LandscapePreset, seed: u64) -> World {
    World::new(WorldConfig { emergencies: false, landscape: LandscapeParams::preset(preset, seed), ..WorldConfig::default() })
}

/// Points on the raster's 10 m grid in the ring of tiles (where heights are
/// stored exactly, not interpolated), every `step` metres.
fn ring_points(step: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    let mut y = -GROWN_HALF;
    while y <= GROWN_HALF {
        let mut x = -GROWN_HALF;
        while x <= GROWN_HALF {
            let p = Vec2::new(x, y);
            // (Not the outermost row: the raster's edge reads a hair in.)
            if p.x.abs().max(p.y.abs()) > LAND_HALF && p.x.abs().max(p.y.abs()) < GROWN_HALF - 1.0 {
                out.push(p);
            }
            x += step;
        }
        y += step;
    }
    out
}

#[test]
fn bought_ground_is_the_far_land_the_horizon_showed_and_the_start_map_is_untouched() {
    for (preset, seed) in [(LandscapePreset::Coast, 7), (LandscapePreset::RiverValley, 11), (LandscapePreset::Delta, 3), (LandscapePreset::Islands, 5), (LandscapePreset::Plains, 9)] {
        let w = world(preset, seed);
        let before: &Landscape = &w.landscape;
        let grown = before.with_tiles(&[(2, 0)]);
        assert!(grown.is_grown() && grown.land_half() == GROWN_HALF);
        let far = FarLand::new(before);
        // Past the map: the far ground as drawn (the map's ground plus the
        // far land's `extra`) is the bought ground, to the millimetre.
        let mut worst = 0.0f32;
        for p in ring_points(50.0) {
            let seen = before.height(p) + far.extra(p);
            let got = grown.height(p);
            worst = worst.max((seen - got).abs());
        }
        assert!(worst < 1e-3, "{preset:?}: bought ground off the horizon's by {worst} m");
        // The water: where the far landscape drew water, bought land has it.
        let pts = ring_points(30.0);
        let wrong = pts.iter().filter(|p| far.water_distance(**p).abs() > 2.0 && (far.water_distance(**p) < 0.0) != grown.is_water(**p)).count();
        assert!(wrong * 1000 <= pts.len(), "{preset:?}: {wrong} of {} points wet on one and dry on the other", pts.len());
        // The starting map: the same heights and water, every 10 m cell
        // (short of its last row, which the old raster read a hair in from).
        let mut y = -LAND_HALF;
        while y < LAND_HALF {
            let mut x = -LAND_HALF;
            while x < LAND_HALF {
                let p = Vec2::new(x, y);
                assert_eq!(before.height(p).to_bits(), grown.height(p).to_bits(), "{preset:?}: height moved at {p:?}");
                assert_eq!(before.water_distance(p).to_bits(), grown.water_distance(p).to_bits(), "{preset:?}: water moved at {p:?}");
                assert_eq!(before.is_water(p), grown.is_water(p), "{preset:?}: water at {p:?}");
                x += 10.0;
            }
            y += 10.0;
        }
        // And across the seam the ground runs on: no step between the last
        // cell of the map and the first of the tile.
        for k in -17..=17 {
            let y = k as f32 * 100.0;
            let (a, b) = (grown.height(Vec2::new(LAND_HALF - 10.0, y)), grown.height(Vec2::new(LAND_HALF + 10.0, y)));
            assert!((a - b).abs() < 8.0, "{preset:?}: a {:.1} m step across the seam at y {y}", (a - b).abs());
        }
    }
}

#[test]
fn a_coast_runs_on_into_bought_land_and_its_sea_is_the_sea() {
    let w = world(LandscapePreset::Coast, 7);
    let grown = w.landscape.with_tiles(&[(2, -1)]);
    let far = FarLand::new(&w.landscape);
    // Down the east tile at x = 2400: sea in the south, land in the north,
    // the shore where the far land had it.
    let wet: Vec<bool> = (0..60).map(|k| grown.is_water(Vec2::new(2400.0, -2900.0 + k as f32 * 40.0))).collect();
    assert!(wet[0] && !wet[59], "sea to the south, land to the north: {wet:?}");
    let hit = grown.water_at(Vec2::new(2400.0, -2900.0)).expect("the sea");
    assert_eq!(hit.kind, crate::landscape::WaterKind::Sea);
    assert!(far.is_sea(Vec2::new(2400.0, -2900.0)));
    assert!(grown.nearest_shore(Vec2::new(2400.0, 0.0), 3000.0).is_some_and(|s| s.water.kind == crate::landscape::WaterKind::Sea));
}

#[test]
fn buying_a_tile_takes_the_money_and_opens_the_next_ones() {
    let mut w = world(LandscapePreset::RiverValley, 11);
    let tiles = w.land_tiles();
    assert_eq!(tiles.len(), 16);
    assert_eq!(tiles.iter().filter(|t| t.buyable).count(), 12, "the twelve beside the map, not the corners");
    let east = tiles.iter().find(|t| t.tile() == (2, 0)).unwrap().clone();
    assert!(east.highway, "the highway runs out east: {}", east.summary());
    assert!(east.price >= 5_000.0 && !east.summary().is_empty());
    assert!(w.tile_offer((2, 2)).unwrap_err().contains("beside"), "a corner first needs a side");
    assert!(w.tile_offer((3, 0)).is_err() && w.tile_offer((1, 0)).is_err());
    w.economy.treasury = east.price - 1.0;
    assert!(w.buy_tile((2, 0)).unwrap_err().contains("treasury"));
    w.economy.treasury = 1_000_000.0;
    let paid = w.buy_tile((2, 0)).expect("bought");
    assert_eq!(paid, east.price);
    assert!((w.economy.treasury - (1_000_000.0 - paid)).abs() < 1.0);
    assert!(w.landscape.owns(Vec2::new(2500.0, 0.0)) && w.landscape.owns_tile((2, 0)));
    assert!(w.tile_offer((2, 0)).unwrap_err().contains("already"));
    // The corners beside it open; each later tile costs more.
    let after = w.land_tiles();
    assert!(after.iter().any(|t| t.tile() == (2, 1) && t.buyable));
    let north = after.iter().find(|t| t.tile() == (0, 2)).unwrap();
    let north_before = tiles.iter().find(|t| t.tile() == (0, 2)).unwrap();
    assert!(north.price > north_before.price, "{} then {}", north_before.price, north.price);
    // The grids reach over the new land.
    assert!(w.land_value.half >= GROWN_HALF - 1.0 && w.estate.pressure.half >= GROWN_HALF - 1.0);
    assert!(w.contamination.half >= GROWN_HALF);
}

#[test]
fn bought_tiles_are_saved_and_loaded_and_an_old_save_loads_as_the_start_map() {
    let mut w = world(LandscapePreset::Coast, 7);
    let old = w.to_ron().unwrap();
    assert!(!old.contains("tiles"), "a save with no land bought is written as before");
    let back = World::from_ron(&old).unwrap();
    assert!(back.landscape.tiles.is_empty() && back.landscape.land_half() == LAND_HALF);
    w.economy.treasury = 1_000_000.0;
    w.buy_tile((0, 2)).unwrap();
    w.buy_tile((1, 2)).unwrap();
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    assert_eq!(back.landscape.tiles, vec![(0, 2), (1, 2)]);
    for p in [Vec2::new(100.0, 2600.0), Vec2::new(1300.0, 2900.0), Vec2::new(-2600.0, 0.0)] {
        assert_eq!(back.landscape.height(p).to_bits(), w.landscape.height(p).to_bits(), "{p:?}");
    }
    // Only the tile list is saved, not its ground: the landscape as saved
    // grew by a few bytes (the city's grids grew with the land).
    let land_old = ron::to_string(&*World::from_ron(&old).unwrap().landscape).unwrap();
    let land_new = ron::to_string(&*w.landscape).unwrap();
    assert!(land_new.len() < land_old.len() + 100, "{} then {}", land_old.len(), land_new.len());
    assert!(back.landscape.owns(Vec2::new(1300.0, 2900.0)) && !back.landscape.owns(Vec2::new(-1300.0, 2900.0)));
}

/// A dry row of land for a road from the map into the east tile.
fn dry_row(w: &World) -> f32 {
    let land = w.landscape.with_tiles(&[(2, 0)]);
    (0..20)
        .map(|k| -300.0 + k as f32 * 30.0)
        .filter(|y| (*y - crate::landscape::HIGHWAY_Y).abs() > 80.0 && (*y - crate::rail::TRUNK_Y).abs() > 80.0)
        .find(|&y| (0..=60).all(|i| !land.is_water(Vec2::new(1300.0 + i as f32 * 25.0, y)) && !land.is_water(Vec2::new(1300.0 + i as f32 * 25.0, y + 60.0))))
        .expect("a dry row")
}

#[test]
fn a_road_and_a_trip_run_across_the_seam() {
    let mut w = world(LandscapePreset::Plains, 9);
    let y = dry_row(&w);
    w.economy.treasury = 1_000_000.0;
    w.buy_tile((2, 0)).unwrap();
    // Straight across the seam, ending inside the bought tile: an ordinary
    // road, not a way to elsewhere.
    w.add_road(&[Vec2::new(1300.0, y), Vec2::new(2800.0, y)], 1, 1);
    let ends: Vec<Vec2> = w.roads.leaf_nodes().into_iter().map(|n| w.roads.node(n).pos).collect();
    assert!(ends.iter().any(|p| p.distance(Vec2::new(2800.0, y)) < 1.0), "the road ends in the tile: {ends:?}");
    // Parcels on both sides of the seam; zoning makes lots in the tile.
    assert!(w.parcels.parcels.iter().any(|p| p.center.x > LAND_HALF + 50.0), "parcels on the bought land");
    w.add_zone(vec![Vec2::new(1350.0, y + 5.0), Vec2::new(2750.0, y + 5.0), Vec2::new(2750.0, y + 60.0), Vec2::new(1350.0, y + 60.0)], LandUse::Residential);
    assert!(w.lots.values().any(|l| l.center.x > LAND_HALF + 50.0), "lots on the bought land");
    assert!(w.lots.values().any(|l| l.center.x < LAND_HALF - 50.0), "and on the map");
    // A drive and a walk from the map to the tile.
    let near = |w: &World, x: f32| w.roads.nearest_where(Vec2::new(x, y), |s| s.is_street()).unwrap();
    let (a, _, pa) = near(&w, 1400.0);
    let (b, _, pb) = near(&w, 2700.0);
    let (lanes, _, _) = w.traffic.net.find_route(a, pa, b, pb).expect("a drive across the seam");
    assert!(!lanes.is_empty(), "{lanes:?}");
    assert!(w.walk.route(pa, pb).is_some(), "a walk across the seam");
    // The ground is graded under it on both sides.
    let z = |x: f32| w.ground.height(&w.landscape, Vec2::new(x, y));
    assert!(z(LAND_HALF - 5.0).is_finite() && (z(LAND_HALF - 5.0) - z(LAND_HALF + 5.0)).abs() < 2.0);
    // A road drawn to the tile's far edge leads on elsewhere.
    w.add_road(&[Vec2::new(2700.0, y), Vec2::new(GROWN_HALF - 20.0, y)], 1, 1);
    assert!(w.roads.leaf_nodes().into_iter().any(|n| w.roads.node(n).pos.x >= crate::landscape::WAY_REACH - 1.0 && (w.roads.node(n).pos.y - y).abs() < 1.0), "on out to elsewhere");
    // And people get there: tick a while with homes in the tile.
    let tile_lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.center.x > LAND_HALF + 50.0).map(|(id, _)| id).take(4).collect();
    assert!(!tile_lots.is_empty());
    for lot in tile_lots {
        w.build_on(lot);
        if let Some(b) = w.lots[lot].building {
            w.finish_construction(b);
        }
    }
    assert!(w.link_to_highway(Vec2::new(1300.0, y)));
    let mut minds = crate::mind::IdleMind;
    for _ in 0..1500 {
        w.tick(&mut minds);
        if w.citizens.values().any(|c| c.home.and_then(|b| w.building_entrance(b)).is_some_and(|p| p.x > LAND_HALF)) {
            break;
        }
    }
    assert!(w.citizens.values().any(|c| c.home.and_then(|b| w.building_entrance(b)).is_some_and(|p| p.x > LAND_HALF)), "people moved into homes on the bought land");
}

#[test]
fn land_not_bought_takes_no_parcels_and_says_why() {
    let mut w = world(LandscapePreset::Plains, 9);
    let y = dry_row(&w);
    w.economy.treasury = 1_000_000.0;
    w.buy_tile((0, 2)).unwrap();
    // The ring is generated now, but the east tile is not the city's.
    w.add_road(&[Vec2::new(1300.0, y), Vec2::new(2800.0, y)], 1, 1);
    assert!(!w.parcels.parcels.iter().any(|p| p.center.x > LAND_HALF + 10.0), "no parcels on land not bought");
    let why = w.no_parcel_why(Vec2::new(2500.0, y + 20.0)).unwrap_or("");
    assert!(why.contains("not bought"), "{why}");
}

#[test]
fn positions_at_the_far_edge_stay_precise() {
    // The farthest a position on the city's land can be, and past it where
    // ways run on: an f32 there resolves well under a millimetre.
    for v in [GROWN_HALF, crate::landscape::WAY_REACH] {
        let next = f32::from_bits(v.to_bits() + 1);
        assert!(next - v < 0.001, "{v}: {}", next - v);
    }
    // A short road at the far corner keeps its length and its lots.
    let mut w = world(LandscapePreset::Plains, 9);
    w.economy.treasury = 10_000_000.0;
    for t in [(2, 0), (2, 1), (2, 2)] {
        w.buy_tile(t).unwrap();
    }
    let land = &w.landscape;
    let corner = Vec2::splat(GROWN_HALF - 160.0);
    assert!(land.owns(corner) && tile_of(corner) == (2, 2));
    let a = corner - Vec2::new(300.0, 0.0);
    let b = corner;
    let gid = w.add_road(&[a, b], 1, 1);
    let _ = gid;
    let sid = w.roads.nearest_where(corner - Vec2::new(150.0, 0.0), |s| s.is_street()).unwrap().0;
    let (p, q) = w.roads.segment_points(sid);
    assert!((p.distance(q) - (q - p).length()).abs() < 1e-3);
    let (lo, hi) = tile_rect((2, 2));
    assert!(p.x >= lo.x - 1.0 && q.x <= hi.x + 1.0);
    assert!(w.parcels.parcels.iter().any(|x| x.center.distance(corner) < 400.0), "parcels at the far corner");
    // Every tile of the ring is surveyed and none is the flat map's.
    assert_eq!(w.tile_grounds().len(), outer_tiles().len());
}

// ── [r24-tiles] bought tiles work like the start map ──────────────────────

#[test]
fn the_district_grid_grows_over_bought_land_and_keeps_every_cell() {
    let mut w = world(LandscapePreset::Coast, 7);
    let a = w.create_district(Some("Old Town".into())).unwrap();
    let b = w.create_district(None).unwrap();
    w.paint_district_circle(Vec2::new(-300.0, 200.0), 250.0, a).unwrap();
    w.paint_district_polygon(&[Vec2::new(1500.0, -1700.0), Vec2::new(1755.0, -1700.0), Vec2::new(1755.0, -1400.0), Vec2::new(1500.0, -1400.0)], b).unwrap();
    // A save with no land bought writes the grid as it always did.
    let old = w.to_ron().unwrap();
    assert!(!old.contains("col0") && !old.contains("row0"), "the start map's grid saves as before");
    let start = w.districts.grid.clone();
    assert_eq!((start.cols, start.rows), (220, 220));
    w.economy.treasury = 10_000_000.0;
    w.buy_tile((2, 0)).unwrap();
    w.buy_tile((2, -1)).unwrap();
    let g = &w.districts.grid;
    assert!(g.cols > start.cols && g.rows > start.rows, "it grew: {}x{}", g.cols, g.rows);
    let (lo, hi) = g.bounds();
    let (olo, ohi) = w.landscape.owned_bounds();
    assert!(lo.x <= olo.x && lo.y <= olo.y && hi.x >= ohi.x && hi.y >= ohi.y, "{lo:?}..{hi:?} covers {olo:?}..{ohi:?}");
    // Every cell of the start map: the same id, the same centre to the bit.
    for r in 0..start.rows {
        for c in 0..start.cols {
            let p = start.center(c, r);
            let (gc, gr) = g.cell_of(p).unwrap();
            assert_eq!(g.center(gc, gr).to_array().map(f32::to_bits), p.to_array().map(f32::to_bits));
            assert_eq!(g.get(gc, gr), start.get(c, r));
        }
    }
    assert_eq!(w.districts.grid.extents()[&a].cells, start.extents()[&a].cells);
    assert_eq!(w.districts.grid.extents()[&a].sum.to_array().map(f32::to_bits), start.extents()[&a].sum.to_array().map(f32::to_bits));
    // Districts paint on the bought land, and not on land not bought.
    let on_tile = Vec2::new(2400.0, -900.0);
    assert!(w.paint_district_circle(on_tile, 200.0, b).unwrap() > 400);
    assert_eq!(w.districts.grid.at(on_tile), b);
    assert!(w.districts.at(on_tile).is_some_and(|d| d.id == b));
    let not_bought = Vec2::new(2400.0, 1500.0);
    if w.districts.grid.cell_of(not_bought).is_some() {
        w.paint_district_circle(not_bought, 150.0, b).unwrap();
        assert_eq!(w.districts.grid.at(not_bought), 0, "land not bought takes no district");
    }
    // Saved and loaded grown; the old save loads unchanged.
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.districts.grid, w.districts.grid);
    let old_back = World::from_ron(&old).unwrap();
    assert_eq!(old_back.districts.grid, start);
}

#[test]
fn an_old_save_with_land_bought_grows_its_districts_on_load() {
    let mut w = world(LandscapePreset::Plains, 9);
    let a = w.create_district(None).unwrap();
    w.economy.treasury = 10_000_000.0;
    w.buy_tile((2, 0)).unwrap();
    // A save from before the grid grew: land bought, the start map's grid.
    w.districts.grid = crate::districts::DistrictGrid::default();
    w.districts.paint_circle(Vec2::new(1700.0, 0.0), 120.0, a);
    let start = w.districts.grid.clone();
    let text = w.to_ron().unwrap();
    assert!(!text.contains("col0"));
    let back = World::from_ron(&text).unwrap();
    let mut want = start.clone();
    let (lo, hi) = back.landscape.owned_bounds();
    assert!(want.grow_to(lo, hi));
    assert_eq!(back.districts.grid, want, "grown on load, every district cell where it was");
    assert!(back.districts.grid.cols > start.cols);
    assert_eq!(back.districts.grid.at(Vec2::new(1700.0, 0.0)), a);
    // A grid that does not hold the start map (corrupt) loads empty, as before.
    let bad: crate::districts::DistrictGrid = ron::from_str("(cols:7,rows:220,runs:[(1,1540)])").unwrap();
    assert_eq!(bad, crate::districts::DistrictGrid::default());
    let shifted: crate::districts::DistrictGrid = ron::from_str("(cols:230,rows:220,col0:20,runs:[(1,50600)])").unwrap();
    assert_eq!(shifted, crate::districts::DistrictGrid::default(), "the start map's square must fit where it belongs");
}

#[test]
fn a_big_airport_fits_on_bought_land() {
    let mut w = world(LandscapePreset::Plains, 9);
    w.economy.treasury = 1e9;
    let size = crate::airport::AirportSize::International;
    // Sites on the east strip of tiles: off the map before any land is bought.
    // (North of the highway, which runs out east with the railway.)
    let sites: Vec<Vec2> = (0..9).flat_map(|i| (0..9).map(move |j| Vec2::new(2150.0 + i as f32 * 80.0, 1350.0 + j as f32 * 100.0))).collect();
    for p in sites.iter().take(3) {
        let e = w.plan_airport(size, *p, Some(90.0)).unwrap_err();
        assert!(e.contains("off the map"), "{e}");
    }
    for t in [(2, 0), (2, 1), (2, 2)] {
        w.buy_tile(t).unwrap();
    }
    let a = sites.iter().find_map(|p| w.plan_airport(size, *p, Some(90.0)).ok());
    let a = a.unwrap_or_else(|| panic!("an international airport fits on the bought strip: {:?}", sites.iter().map(|p| w.plan_airport(size, *p, Some(90.0)).unwrap_err()).collect::<Vec<_>>()));
    assert!(a.footprint().iter().all(|c| c.x > crate::landscape::LAND_HALF), "on the bought land: {:?}", a.footprint());
    // A site reaching over land not bought (a notch) is refused.
    let mut notch = world(LandscapePreset::Plains, 9);
    notch.economy.treasury = 1e9;
    notch.buy_tile((2, 0)).unwrap();
    notch.buy_tile((2, 1)).unwrap();
    let e = notch.plan_airport(size, a.center, Some(90.0)).unwrap_err();
    assert!(e.contains("off the map"), "{e}");
}

/// A river crossing on a tile to buy: the tile, a point on the river, the
/// way across it and the river's width.
fn bought_river_spot(w: &World) -> Option<(crate::landscape::Tile, Vec2, Vec2, f32)> {
    let land = w.landscape.with_tiles(&outer_tiles());
    for r in land.rivers.iter().filter(|r| !r.stream && r.width < 120.0) {
        for seg in r.points.windows(2) {
            let flow = (seg[1] - seg[0]).normalize_or_zero();
            let n = Vec2::new(-flow.y, flow.x);
            let steps = (seg[0].distance(seg[1]) / 20.0).ceil().max(1.0) as usize;
            for k in 0..steps {
                let p = seg[0].lerp(seg[1], k as f32 / steps as f32);
                let t = tile_of(p);
                let cheb = p.x.abs().max(p.y.abs());
                if cheb < LAND_HALF + 250.0 || cheb > GROWN_HALF - 250.0 || t.0.abs() == t.1.abs() {
                    continue;
                }
                if (p.y - crate::landscape::HIGHWAY_Y).abs() < 250.0 || (p.y - crate::rail::TRUNK_Y).abs() < 250.0 {
                    continue;
                }
                let reach = r.width * 0.5 + 90.0;
                let (a, b) = (p + n * reach, p - n * reach);
                if land.is_water(a) || land.is_water(b) || tile_of(a) != t || tile_of(b) != t {
                    continue;
                }
                return Some((t, p, n, r.width));
            }
        }
    }
    None
}

#[test]
fn a_bridge_on_bought_land_is_paid_for_and_one_that_came_with_it_is_not() {
    let found = (1..12).find_map(|seed| {
        let w = world(LandscapePreset::RiverValley, seed);
        bought_river_spot(&w).map(|s| (w, s))
    });
    let (mut w, (t, p, n, width)) = found.unwrap_or_else(|| {
        let w = world(LandscapePreset::RiverValley, 3);
        let land = w.landscape.with_tiles(&outer_tiles());
        panic!("a river on a tile to buy: {:?}", land.rivers.iter().map(|r| (r.stream, r.width, r.points.len(), r.points.first().copied(), r.points.last().copied())).collect::<Vec<_>>())
    });
    w.economy.treasury = 10_000_000.0;
    let treasury = w.economy.treasury;
    let price = w.tile_offer(t).unwrap();
    w.buy_tile(t).unwrap();
    // Ways to elsewhere already bridging water on it came with the land.
    assert!((treasury - price - w.economy.treasury).abs() < 1.0, "buying the tile cost the tile");
    let treasury = w.economy.treasury;
    let reach = width * 0.5 + 30.0;
    let mut req = DrawRequest::new(vec![p + n * reach, p - n * reach], Vec::new(), RoadKind::Street, 1, 1, None);
    req.bridge = Some(crate::bridges::BridgeKind::Girder);
    let road = w.plan_road(&req).expect("a bridge fits");
    let price = road.cost.bridges;
    let id = w.add_planned_road(road);
    w.try_implement().expect("built and paid for");
    let deck: f32 = w.bridges.spans.iter().filter(|b| b.way == Some(id.0)).map(|b| b.len()).sum();
    assert!(deck >= width * 0.8, "a bridge over the river on the bought tile: {deck} m (river {width} m)");
    let spent = treasury - w.economy.treasury;
    assert!(price > 0.0 && spent >= price * 0.9, "the deck is paid for: spent {spent:.0} for {deck:.0} m priced {price:.0}");
}

#[test]
fn a_street_on_bought_land_follows_its_own_ground() {
    // Inner heights were read at the start map's edge for a street out on a
    // bought tile: it bent towards the height of the edge (x = 1800) in its
    // middle instead of lying on its own ground.
    let mut found = None;
    'search: for (preset, seed) in [(LandscapePreset::RiverValley, 11), (LandscapePreset::Coast, 7), (LandscapePreset::RiverValley, 3), (LandscapePreset::Delta, 3), (LandscapePreset::Plains, 9), (LandscapePreset::Plains, 4)] {
        let w = world(preset, seed);
        let land = w.landscape.with_tiles(&[(2, 0)]);
        for k in 0..30 {
            let y = -560.0 + k as f32 * 37.0;
            if (y - crate::landscape::HIGHWAY_Y).abs() < 80.0 || (y - crate::rail::TRUNK_Y).abs() < 80.0 {
                continue;
            }
            let edge = land.height(Vec2::new(LAND_HALF, y));
            for x0 in [2000.0f32, 2150.0, 2300.0, 2450.0] {
                let (a, b) = (Vec2::new(x0, y), Vec2::new(x0 + 400.0, y));
                if (0..=40).any(|i| land.is_water(a.lerp(b, i as f32 / 40.0))) {
                    continue;
                }
                let pts: Vec<f32> = (0..=20).map(|i| land.height(a.lerp(b, i as f32 / 20.0))).collect();
                let steep = pts.windows(2).any(|v| (v[1] - v[0]).abs() / 20.0 > super::water::STREET_GRADE * 1.2);
                if !steep && (pts[10] - edge).abs() > 8.0 {
                    found = Some((w, a, b));
                    break 'search;
                }
            }
        }
    }
    let (mut w, a, b) = found.expect("a gentle street on the east tile well off the height of the map's edge");
    w.economy.treasury = 10_000_000.0;
    w.buy_tile((2, 0)).unwrap();
    w.add_road(&[a, b], 1, 1);
    let mut worst = 0.0f32;
    for k in 1..20 {
        let at = a.lerp(b, k as f32 / 20.0);
        let (sid, _, _) = w.roads.nearest_where(at, |s| s.is_street()).unwrap();
        let (p, q) = w.roads.segment_points(sid);
        let t = ((at - p).dot(q - p) / p.distance_squared(q)).clamp(0.0, 1.0);
        let ground = w.landscape.height(p.lerp(q, t)).max(crate::landscape::BANK_HEIGHT);
        worst = worst.max((w.road_height(sid, t) - ground).abs());
    }
    assert!(worst < 3.0, "the street stands up to {worst:.1} m off its ground from {a:?} to {b:?}");
}

#[test]
fn a_ferry_line_from_bought_land_is_drawn_out_to_where_it_leaves_sight() {
    use crate::world::ferry_routes::{sight_of, LineEnd, LineKind, WaterLine, SIGHT_MARGIN, VISIBLE_HALF};
    let w = world(LandscapePreset::Coast, 7);
    assert_eq!(sight_of(&w.landscape), (Vec2::splat(-VISIBLE_HALF), Vec2::splat(VISIBLE_HALF)), "the start map's sight as before");
    let grown = w.landscape.with_tiles(&[(2, 0)]);
    let sight = sight_of(&grown);
    assert_eq!(sight.1.x, 3000.0 + SIGHT_MARGIN);
    // A route from a pier on the east tile, out past it.
    let path = vec![Vec2::new(2400.0, 0.0), Vec2::new(2700.0, 100.0), Vec2::new(5000.0, 100.0)];
    let old = WaterLine { kind: LineKind::Ferry, from: BuildingId::default(), to: LineEnd::Elsewhere, path, running: true, color: 0, sight: (Vec2::splat(-VISIBLE_HALF), Vec2::splat(VISIBLE_HALF)) };
    assert!(old.visible().is_empty(), "cut off at the start map: not drawn at all");
    let l = WaterLine { sight, ..old };
    let v = l.visible();
    assert_eq!(v.len(), 3, "{v:?}");
    assert!((v[2].x - sight.1.x).abs() < 1.0, "{v:?}");
}


/// [r24-tiles] The district grid's cost at today's size and grown to ring 4
/// (10.8 km): `cargo test --profile fast -p nd_sim --lib district_grid_cost -- --ignored --nocapture`.
#[test]
#[ignore]
fn district_grid_cost() {
    use crate::districts::Districts;
    for half in [1800.0f32, 3000.0, 5400.0, 7800.0] {
        let mut d = Districts::default();
        let a = d.create(None, 1, 0).unwrap();
        let b = d.create(None, 1, 0).unwrap();
        d.grow_to(Vec2::splat(-half), Vec2::splat(half));
        // A dozen districts' worth of paint spread over the land.
        for k in 0..12 {
            let p = Vec2::new((k as f32 * 0.37).sin(), (k as f32 * 0.61).cos()) * half * 0.8;
            d.paint_circle(p, 350.0, if k % 2 == 0 { a } else { b });
        }
        let t = std::time::Instant::now();
        let ext = d.grid.extents();
        let ext_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let borders = d.grid.borders().len();
        let bord_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let text = ron::to_string(&d).unwrap();
        let ser_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let back: Districts = ron::from_str(&text).unwrap();
        let de_ms = t.elapsed().as_secs_f64() * 1e3;
        assert_eq!(back.grid, d.grid);
        eprintln!(
            "half {half:>6} m: {}x{} cells, {:.2} MB, extents {ext_ms:.2} ms ({} ids), borders {bord_ms:.2} ms ({borders}), saved {} bytes, save {ser_ms:.2} ms, load {de_ms:.2} ms",
            d.grid.cols,
            d.grid.rows,
            d.grid.ids.len() as f64 * 2.0 / 1e6,
            ext.len(),
            text.len()
        );
    }
}
