//! [r25-site] A city on a real site (`landscape::site`, `world::site_ways`):
//! the ground is the site's, the water comes from its data, a save carries
//! the site and loads the same ground bit for bit, generated maps are as
//! they were.

use super::test_util::*;
use super::*;
use crate::landscape::{Landscape, LandscapeParams, LandscapePreset, SiteStart, WaterKind, LAND_HALF, SITE_KEEP_LEVEL, SITE_LAND_MIN};

/// The made-up example site of the site crate: sea to the south, a lake
/// north-east of the middle, a river down the middle, far land.
fn example(size: f64) -> wi_site::Site {
    wi_site::example_site(size)
}

fn land_on(site: &wi_site::Site, offset: [f32; 2], scale: f32) -> Landscape {
    Landscape::from_site(&site.to_bytes().unwrap(), &SiteStart { offset, vertical_scale: scale, ..SiteStart::default() }).expect("a landscape on the site")
}

/// Site node (i, j)'s place east and north of the site's centre.
fn node(site: &wi_site::Site, i: u32, j: u32) -> (f32, f32) {
    let (x, y) = site.height.spec.pos(i, j);
    (x as f32, y as f32)
}

#[test]
fn heights_are_the_sites_and_north_is_minus_y() {
    let site = example(10_800.0);
    for (offset, scale) in [([0.0, 0.0], 1.0), ([1200.0, -630.0], 1.0), ([-2400.0, 900.0], 2.0)] {
        let land = land_on(&site, offset, scale);
        let g = land.site_ground().unwrap();
        assert!(!land.is_flat());
        let mut checked = 0;
        for j in (3..1078).step_by(41) {
            for i in (3..1078).step_by(37) {
                if site.water.get(i, j) != wi_site::WaterKind::Land as u8 {
                    continue;
                }
                let (e, n) = node(&site, i, j);
                let p = g.to_game(e, n);
                // East stays +x; north is -y (the game's compass).
                assert_eq!(p, Vec2::new(e - offset[0], offset[1] - n));
                let want = (site.height.get(i, j) * scale).max(SITE_LAND_MIN);
                if land.water_distance(p) < 20.0 {
                    continue; // a river line's own channel
                }
                assert_eq!(land.height(p).to_bits(), want.to_bits(), "site node ({i}, {j}) at {p} with offset {offset:?}");
                checked += 1;
            }
        }
        assert!(checked > 300, "{checked}");
        // The example's sea is along the site's south: the game's +y.
        let south = g.to_game(0.0, -5000.0);
        assert!(south.y > 0.0 || offset[1] < -5000.0);
        assert_eq!(land.water_at(south).map(|w| w.kind), Some(WaterKind::Sea));
        assert!(land.in_sea(south) && land.height(south) < 0.0);
        assert!(!land.is_water(g.to_game(-3000.0, 4000.0)));
    }
}

#[test]
fn water_comes_from_the_sites_data() {
    let site = example(3600.0);
    let land = land_on(&site, [0.0, 0.0], 1.0);
    let g = land.site_ground().unwrap();
    // The lake (0.25, 0.3 of the half side east and north of the middle).
    let lake = g.to_game(450.0, 540.0);
    let hit = land.water_at(lake).expect("the lake");
    assert_eq!(hit.kind, WaterKind::Lake);
    assert_eq!(land.lakes.len(), 1);
    assert!(crate::geom::point_in_polygon(lake, &land.lakes[0].outline), "the lake's outline holds its middle");
    assert!(land.water_distance(lake) < -50.0 && land.height(lake) < -1.0);
    // The river: its line is water, flowing north to south (towards +y).
    assert!(!land.rivers.is_empty());
    let r = &land.rivers[0];
    let mid = r.points[r.points.len() / 3];
    let hit = land.water_at(mid).expect("the river");
    assert_eq!(hit.kind, WaterKind::River);
    assert!(hit.flow.y > 0.3, "it flows south: {:?}", hit.flow);
    assert!(r.width >= 30.0 && r.current > 0.1);
    // The sea: south, with a shore the land can find.
    let dry = g.to_game(-900.0, -600.0);
    assert!(!land.is_water(dry));
    let shore = land.nearest_shore(g.to_game(-900.0, -880.0), 150.0).expect("a shore within 150 m");
    assert_eq!(shore.water.kind, WaterKind::Sea);
    assert!(shore.seaward.y > 0.5 && land.water_distance(shore.point).abs() < 3.0, "{shore:?}");
    let sea = land.sea.as_ref().expect("a sea");
    assert!(sea.coast.len() >= 2, "the coast runs off the site, so it is an open shore");
    // Out to sea is south (+y), where the far land shows open water.
    let out = sea.exit_at(Vec2::new(0.0, 1500.0), 5000.0);
    assert!(out.y > 4000.0, "{out}");
    // The outlines for cutting lots say what the water queries say.
    let mask = crate::zoning::WaterMask::new(&land.water_polygons());
    let (mut wet, mut agreed, mut all) = (0, 0, 0);
    for k in 0..6000u64 {
        let p = Vec2::new((crate::hash::mix(k, 1) % 3500) as f32 - 1750.0, (crate::hash::mix(k, 2) % 3500) as f32 - 1750.0);
        if land.water_distance(p).abs() < 9.0 {
            continue;
        }
        all += 1;
        wet += land.is_water(p) as usize;
        agreed += (mask.contains(p) == land.is_water(p)) as usize;
    }
    // (All but a handful beside the 600 m blocks' seams and thin reaches.)
    assert!(wet > 400 && agreed * 500 >= all * 499, "{agreed} of {all} agree ({wet} wet)");
}

#[test]
fn water_above_the_sea_is_dropped_not_flooded() {
    let mut site = example(3600.0);
    // The lake stands 12 m up, on a bed 6 m below that; the river's upper
    // half runs above the keep level.
    site.lakes[0].level_m = 12.0;
    let n = site.height.spec.nx;
    for j in 0..n {
        for i in 0..n {
            if site.water.get(i, j) == wi_site::WaterKind::Lake as u8 {
                let h = site.height.get(i, j);
                site.height.set(i, j, h + 12.0);
            }
        }
    }
    let count = site.rivers[0].points.len();
    for (k, p) in site.rivers[0].points.iter_mut().enumerate() {
        if k < count / 2 {
            p.surface_m = SITE_KEEP_LEVEL + 5.0;
            p.bed_m = SITE_KEEP_LEVEL + 3.0;
        }
    }
    let land = land_on(&site, [0.0, 0.0], 1.0);
    let g = land.site_ground().unwrap();
    let lake = g.to_game(450.0, 540.0);
    assert!(!land.is_water(lake), "a lake 12 m up is a dry hollow");
    assert!(land.lakes.is_empty());
    assert!((land.height(lake) - 6.0).abs() < 1.0, "its bed is kept as ground: {}", land.height(lake));
    let upper = g.to_game(site.rivers[0].points[1].x, site.rivers[0].points[1].y);
    let lower = g.to_game(site.rivers[0].points[count - 3].x, site.rivers[0].points[count - 3].y);
    assert!(!land.is_water(upper), "the high reach is a dry gully");
    assert!(land.height(upper) >= SITE_LAND_MIN);
    assert!(land.is_water(lower) || land.in_sea(lower), "the low reach still runs");
    let notes = g.notes.join(" | ");
    assert!(notes.contains("1 lakes") && notes.contains("dry hollows") && notes.contains("dry gullies"), "{notes}");
}

#[test]
fn a_start_must_fit_and_be_dry() {
    let site = example(10_800.0);
    let bytes = site.to_bytes().unwrap();
    let at = |offset: [f32; 2]| Landscape::from_site(&bytes, &SiteStart { offset, ..SiteStart::default() });
    assert!(at([3600.0, 3600.0]).is_ok());
    let err = at([3700.0, 0.0]).err().expect("off the site");
    assert!(err.contains("does not fit"), "{err}");
    // The example's sea is its south fifth.
    let err = at([0.0, -3500.0]).err().expect("in the sea");
    assert!(err.contains("under water") && err.contains("nearest dry ground"), "{err}");
    assert!(Landscape::from_site(b"not a site", &SiteStart::default()).is_err());
    // A 3.6 km site has no land round it to buy; a 10.8 km one has.
    assert!(land_on(&example(3600.0), [0.0, 0.0], 1.0).buyable_tiles().is_empty());
    let land = land_on(&site, [0.0, 0.0], 1.0);
    assert_eq!(land.buyable_tiles().len(), 12);
    // Moved 600 m east, the easternmost tiles no longer fit in the site.
    let moved = land_on(&site, [3600.0, 0.0], 1.0);
    assert!(moved.buyable_tiles().iter().all(|t| t.0 <= 1), "{:?}", moved.buyable_tiles());
    // Land bought is the site's ground too, the same as it was seen.
    let grown = land.with_tiles(&[(2, 0)]);
    assert!(grown.site_ground().is_some());
    for k in 0..400u64 {
        let p = Vec2::new(1800.0 + (crate::hash::mix(k, 5) % 1200) as f32, (crate::hash::mix(k, 6) % 1200) as f32 - 600.0);
        // (To the float's last bits: the 10 m grid of the land owned is
        // read from another corner than the site's.)
        assert!((grown.height(p) - land.height(p)).abs() < 1e-3, "{p}: {} {}", grown.height(p), land.height(p));
        assert_eq!(grown.is_water(p), land.is_water(p), "{p}");
    }
}

#[test]
fn a_save_carries_the_site_and_loads_the_same_ground() {
    let site = example(3600.0);
    let bytes = site.to_bytes().unwrap();
    let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 0.0], 1.0));
    crate::scenarios::demo_district(&mut w);
    run(&mut w, 30);
    let mut gz = Vec::new();
    w.write_ron_gz(&mut gz).unwrap();
    let back = World::from_save_bytes(&gz).expect("the save loads");
    let (a, b) = (w.landscape.site_ground().unwrap(), back.landscape.site_ground().expect("the site came back"));
    assert_eq!(a.file_bytes(), &bytes[..], "the site file is embedded as it was");
    assert_eq!(b.file_bytes(), a.file_bytes());
    assert_eq!((b.offset, b.vertical_scale, &b.fingerprint, &b.label), (a.offset, a.vertical_scale, &a.fingerprint, &a.label));
    assert_eq!((b.highway.len(), b.trunk.len()), (a.highway.len(), a.trunk.len()));
    assert!(back.landscape.check_site().is_ok());
    // The same ground and water, bit for bit, on the map and far past it.
    for k in 0..20_000u64 {
        let reach = if k % 2 == 0 { 3600 } else { 30_000 };
        let p = Vec2::new((crate::hash::mix(k, 1) % reach) as f32 - reach as f32 * 0.5, (crate::hash::mix(k, 2) % reach) as f32 - reach as f32 * 0.5);
        assert_eq!(back.landscape.height(p).to_bits(), w.landscape.height(p).to_bits(), "height at {p}");
        assert_eq!(back.landscape.water_distance(p).to_bits(), w.landscape.water_distance(p).to_bits(), "water at {p}");
        assert_eq!(back.landscape.water_at(p), w.landscape.water_at(p), "{p}");
    }
    assert_eq!(format!("{:?}", back.landscape.rivers), format!("{:?}", w.landscape.rivers));
    assert_eq!(format!("{:?}", back.landscape.sea), format!("{:?}", w.landscape.sea));
    // And the loaded city saves to the same bytes of world.
    assert_eq!(ron::to_string(&*back.landscape).unwrap(), ron::to_string(&*w.landscape).unwrap());
    assert_eq!((back.lots.len(), back.roads.alive_segments().count(), back.buildings.len()), (w.lots.len(), w.roads.alive_segments().count(), w.buildings.len()));
    // A save whose site data is damaged says so.
    let text = w.to_save_ron().unwrap();
    let at = text.find("file: \"").expect("the site file in the save") + 7;
    let mut bad = text.clone();
    bad.replace_range(at + 400..at + 420, "AAAAAAAAAAAAAAAAAAAA");
    match World::from_ron(&bad) {
        Ok(w2) => assert!(w2.landscape.check_site().is_err(), "damaged site data is noticed"),
        Err(_) => {}
    }
}

#[test]
fn generated_maps_and_their_saves_are_as_they_were() {
    let w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Coast, 5), ..WorldConfig::default() });
    assert!(w.landscape.site_ground().is_none());
    let text = w.to_save_ron().unwrap();
    let land = ron::to_string(&*w.landscape).unwrap();
    assert!(!land.contains("site") && !land.contains("more_coasts"), "nothing new is written for a generated map: {land}");
    // The straight trunk line and highway, where they always were.
    assert!(w.on_trunk(Vec2::new(300.0, TRUNK_Y)) && !w.on_trunk(Vec2::new(300.0, TRUNK_Y + 5.0)));
    let (entries, exits) = w.highway_ends();
    assert_eq!((entries.len(), exits.len()), (2, 2));
    // An old save has no site field at all: it loads as a generated map.
    let back = World::from_ron(&text).unwrap();
    assert!(back.landscape.site_ground().is_none());
    let p = Vec2::new(321.0, -777.0);
    assert_eq!(back.landscape.height(p).to_bits(), w.landscape.height(p).to_bits());
}

#[test]
fn the_ways_to_elsewhere_are_routed_over_the_ground() {
    let site = example(10_800.0);
    let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 1800.0], 1.0));
    let g = w.landscape.site_ground().unwrap().clone();
    assert!(g.highway.len() >= 2 && g.trunk.len() >= 2, "{:?}", g.notes);
    let (entries, exits) = w.highway_ends();
    assert_eq!((entries.len(), exits.len()), (2, 2), "two carriageways from elsewhere to elsewhere");
    // Both leave by land, clear of the middle, and never cross each other.
    for line in [&g.highway, &g.trunk] {
        for end in [line[0], line[line.len() - 1]] {
            assert!(!w.landscape.is_water(end), "an end in the water at {end}");
            assert!(end.x.abs().max(end.y.abs()) > w.landscape.way_reach() - 100.0);
        }
        assert!(crate::geom::distance_to_polyline(Vec2::ZERO, line) > 200.0);
    }
    for a in g.highway.windows(2) {
        for b in g.trunk.windows(2) {
            assert!(!crate::geom::segments_cross(a[0], a[1], b[0], b[1]), "the railway crosses the highway");
        }
    }
    // [r42-hkbugs] A main line: double track all along.
    assert!(w.roads.alive_segments().filter(|(_, s)| s.is_rail()).all(|(_, s)| s.lanes_fwd == 1 && s.lanes_bwd == 1));
    // The trunk line is known as the trunk.
    let mid = g.trunk[g.trunk.len() / 2];
    assert!(w.on_trunk(mid) && !w.on_trunk(mid + Vec2::new(40.0, 40.0)));
    assert!(w.roads.rail_leaf_nodes().iter().filter(|&&n| w.on_trunk(w.roads.node(n).pos)).count() >= 2);
    // The demo district joins the highway and people can move in.
    crate::scenarios::demo_district(&mut w);
    assert!(w.has_way_in(), "the demo district is joined to the routed highway");
}

#[test]
fn an_island_start_says_it_cannot_be_connected() {
    let mut site = example(3600.0);
    let spec = site.height.spec;
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let (x, y) = spec.pos(i, j);
            let r = ((x * x + y * y) as f32).sqrt();
            if r > 1300.0 {
                site.water.set(i, j, wi_site::WaterKind::Sea as u8);
                site.lake_id.set(i, j, 0);
                site.height.set(i, j, -6.0);
            } else if site.water.get(i, j) != wi_site::WaterKind::Land as u8 {
                site.water.set(i, j, wi_site::WaterKind::Land as u8);
                site.lake_id.set(i, j, 0);
                site.height.set(i, j, 3.0);
            }
        }
    }
    site.lakes.clear();
    site.rivers.clear();
    if let Some(far) = site.far.as_mut() {
        for v in far.water.data.iter_mut() {
            *v = wi_site::WaterKind::Sea as u8;
        }
        for v in far.height.data.iter_mut() {
            *v = -20.0;
        }
    }
    let w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 0.0], 1.0));
    let g = w.landscape.site_ground().unwrap();
    assert!(g.highway.is_empty() && g.trunk.is_empty());
    let notes = g.notes.join(" | ");
    assert!(notes.contains("no highway could be laid") && notes.contains("causeway or a ferry"), "{notes}");
    assert_eq!(w.roads.alive_segments().count(), 0, "nothing is laid across the sea");
    assert!(LAND_HALF > 1300.0);
}

#[test]
fn two_cities_on_one_site_are_the_same_after_a_day() {
    let site = example(3600.0);
    let make = || {
        let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 0.0], 1.0));
        crate::scenarios::demo_district(&mut w);
        run(&mut w, 1440);
        w
    };
    let (a, b) = (make(), make());
    assert_eq!(a.fingerprint().unwrap(), b.fingerprint().unwrap());
    assert!(a.buildings.len() > 3, "the demo district is building: {}", a.buildings.len());
}

/// [r30-water] (PT31-20) A lake that a river runs into and that runs off
/// the site is river water (a channel down it, navigable, a shipping port
/// on it); a lake neither joined nor at the edge stays a lake and a port
/// on it says which rule refused.
#[test]
fn a_lake_a_river_runs_through_off_the_site_is_river() {
    let mut site = example(3600.0);
    let half = 1800.0f64;
    // A wide water at the north edge round the river's first stretch.
    site.lakes.push(wi_site::Lake { id: 2, level_m: 0.0, area_m2: 0.0, max_depth_m: 4.0, source: "test".into() });
    let n = site.height.spec.nx;
    let rx = -0.1 * half;
    for j in 0..n {
        for i in 0..n {
            let (x, y) = site.height.spec.pos(i, j);
            if y > 0.7 * half && (x - rx).abs() < 350.0 {
                site.water.set(i, j, wi_site::WaterKind::Lake as u8);
                site.lake_id.set(i, j, 2);
                site.height.set(i, j, -3.0);
            }
        }
    }
    let land = land_on(&site, [0.0, 0.0], 1.0);
    let g = land.site_ground().unwrap();
    let p = g.to_game(rx as f32, (0.85 * half) as f32);
    let w = land.water_at(p).expect("the wide water is water");
    assert_eq!(w.kind, WaterKind::River, "{w:?}");
    assert!(w.width > 300.0, "as wide as the water: {}", w.width);
    assert!(land.lakes[1].outline.is_empty(), "the lake that became river keeps its place with no outline");
    assert!(land.water_route(p, None).is_some(), "ships reach it from off the map");
    assert!(g.notes.iter().any(|n| n.contains("are river water")), "{:?}", g.notes);
    // The example's own lake (not at the edge, no river into it) stays.
    assert!(!land.lakes[0].outline.is_empty());
    assert!(land.lake_rule(0).contains("does not reach the map's edge"), "{}", land.lake_rule(0));
    // The old rules (a save before r30) still see a lake there.
    let old = crate::landscape::site::SiteWater::of_rules(&site, 2);
    let now = crate::landscape::site::SiteWater::of_rules(&site, 3);
    let (i, j) = (((rx + half) / 10.0) as usize, ((0.85 * half + half) / 10.0) as usize);
    let k = j * old.n + i;
    assert_eq!((old.kind[k], now.kind[k]), (crate::landscape::site::SiteWater::LAKE, crate::landscape::site::SiteWater::RIVER));
}
