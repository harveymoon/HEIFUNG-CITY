//! [r25-site2] The follow-ups to real places: the plan guard (the arctic
//! site hang), the water rules' version, the one water derivation behind
//! the New Game screen, compass names on a site, offsets that are not
//! numbers, and autosaves that keep the site file apart.

use super::test_util::*;
use super::*;
use crate::landscape::site::SiteWater;
use crate::landscape::{site_info, tile_direction, Landscape, MapEdge, SiteStart};

fn example(size: f64) -> wi_site::Site {
    wi_site::example_site(size)
}

fn land_on(site: &wi_site::Site, offset: [f32; 2], scale: f32) -> Landscape {
    Landscape::from_site(&site.to_bytes().unwrap(), &SiteStart { offset, vertical_scale: scale, ..SiteStart::default() }).expect("a landscape on the site")
}

fn flat_world() -> World {
    World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

fn rail(points: Vec<Vec2>) -> Gesture {
    Gesture::Road { points, lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: RoadKind::Rail, elevation: Vec::new(), car_only: None }
}

fn street(points: Vec<Vec2>) -> Gesture {
    Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None }
}

/// The hang itself: track whose line doubles straight back on itself (what
/// the junction mend's trial plan held on the arctic site) was eased to a
/// point billions of metres away and then sampled every 30 m, for ever.
#[test]
fn track_that_doubles_back_is_eased_within_its_own_length() {
    let net = RoadNetwork::default();
    for back in [Vec2::new(0.0, 0.0), Vec2::new(60.0, 0.0), Vec2::new(100.0, 0.0)] {
        let drawn = [Vec2::new(0.0, 0.0), Vec2::new(200.0, 0.0), back, Vec2::new(150.0, 0.0), Vec2::new(400.0, 0.0)];
        let built = crate::rail::smooth_track(&drawn, &net);
        assert!(built.len() < 2000, "{} points", built.len());
        assert!(built.iter().all(|p| p.is_finite() && p.x.abs() < 1000.0 && p.y.abs() < 1000.0), "a point left the line: {built:?}");
    }
    // The very line of the arctic site (two of its points and the mend's
    // doubled pair between them).
    let (a, b, q) = (Vec2::new(276.9427, 230.1619), Vec2::new(247.00299, 284.4276), Vec2::new(249.92053, 278.918));
    let built = crate::rail::smooth_track(&[Vec2::new(291.91254, 205.83588), a, b, a, q, b, Vec2::new(218.93452, 342.4358)], &net);
    assert!(built.iter().all(|p| p.is_finite() && p.length() < 1000.0), "{built:?}");
}

#[test]
fn a_line_that_is_not_on_the_map_is_named_as_a_fault() {
    use crate::plan::{line_fault, LINE_LIMIT};
    assert!(line_fault(&[Vec2::ZERO, Vec2::new(4000.0, -9000.0)]).is_none());
    assert!(line_fault(&[]).is_none());
    assert!(line_fault(&[Vec2::ZERO, Vec2::new(f32::NAN, 0.0)]).unwrap().contains("not a place"));
    assert!(line_fault(&[Vec2::ZERO, Vec2::new(0.0, f32::INFINITY)]).unwrap().contains("not a place"));
    assert!(line_fault(&[Vec2::new(LINE_LIMIT * 2.0, 0.0)]).unwrap().contains("km from the middle"));
    assert!(line_fault(&vec![Vec2::ZERO; crate::plan::LINE_MAX_POINTS + 1]).unwrap().contains("points"));
}

/// No plan can make the build run without end: a road with a point that
/// is not on the map is refused in words, and the city is as it was.
#[test]
fn a_plan_with_a_point_off_the_map_is_refused_not_built() {
    let mut w = flat_world();
    w.start_project();
    w.add_gesture(street(vec![Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)]));
    w.implement();
    let (segments, plan) = (w.roads.alive_segments().count(), w.master.gestures.len());
    assert!(segments > 0);
    for bad in [Vec2::new(f32::NAN, 50.0), Vec2::new(f32::INFINITY, 0.0), Vec2::new(3.0e9, -2.0e9)] {
        w.start_project();
        w.add_gesture(rail(vec![Vec2::new(-300.0, 100.0), Vec2::new(0.0, 120.0), bad]));
        let t = std::time::Instant::now();
        let said = w.try_implement();
        assert!(t.elapsed().as_secs_f32() < 5.0);
        let why = said.expect_err("refused");
        assert!(why.contains("cannot be built"), "{why}");
        assert_eq!(w.implement_refused.as_deref(), Some(why.as_str()));
        assert_eq!((w.roads.alive_segments().count(), w.master.gestures.len()), (segments, plan), "nothing was built or planned");
        w.discard_project();
    }
    // A sane plan after it builds as ever.
    w.start_project();
    w.add_gesture(street(vec![Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)]));
    assert!(w.try_implement().is_ok());
    assert!(w.roads.alive_segments().count() > segments);
    assert!(w.roads.faults.is_empty());
}

/// A road already in the plan that cannot be laid (it never happens to a
/// plan drawn in the game; a damaged save could hold one) is left out
/// with a line saying so, and the rest is built.
#[test]
fn a_road_that_cannot_be_laid_is_left_out_with_a_warning() {
    let mut w = flat_world();
    w.start_project();
    w.add_gesture(street(vec![Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)]));
    w.implement();
    let segments = w.roads.alive_segments().count();
    let id = GestureId(w.next_gesture);
    w.next_gesture += 1;
    w.master.gestures.insert(id, rail(vec![Vec2::new(-300.0, 100.0), Vec2::new(f32::NAN, 120.0), Vec2::new(300.0, 100.0)]));
    let t = std::time::Instant::now();
    w.rebuild_from_plan();
    assert!(t.elapsed().as_secs_f32() < 5.0);
    assert_eq!(w.roads.alive_segments().count(), segments);
    assert_eq!(w.roads.faults.len(), 1, "{:?}", w.roads.faults);
    assert!(w.roads.faults[0].contains("railway was not laid"), "{:?}", w.roads.faults);
}

/// The demo district on the example site at many start squares: each is
/// laid, runs and saves (the sweep over the real sites is the probe
/// `real_site_sweep`; this keeps the path under test).
#[test]
fn the_demo_district_is_laid_at_every_start_square_of_the_example() {
    let site = example(10_800.0);
    let water = SiteWater::of(&site);
    let mut laid = 0;
    for o in [[0.0f32, 2400.0], [1500.0, 900.0], [-900.0, 1500.0], [2400.0, 2400.0], [-3000.0, 600.0], [600.0, 3000.0]] {
        if !site_info::start_checks_with(&site, &water, o).ok() {
            continue;
        }
        let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, o, 1.0));
        let t = std::time::Instant::now();
        crate::scenarios::demo_district(&mut w);
        assert!(t.elapsed().as_secs_f32() < 60.0, "offset {o:?}");
        assert!(w.lots.len() > 20, "offset {o:?}: {} lots", w.lots.len());
        assert!(w.roads.faults.is_empty(), "offset {o:?}: {:?}", w.roads.faults);
        laid += 1;
    }
    assert!(laid >= 3, "{laid} start squares of the example passed the checks");
}

/// The New Game picture and checks read the water the game derives: the
/// same function, so every node agrees with the landscape started there.
#[test]
fn the_new_game_water_is_the_games_own() {
    let mut site = example(10_800.0);
    // A pond the quick rule used to drop and the game keeps (river water
    // with no line through it whose bed lies above 3 m), and a high lake
    // the game drops.
    for j in 816..830 {
        for i in 296..310 {
            site.water.set(i, j, wi_site::WaterKind::Land as u8);
            site.height.set(i, j, 3.3);
        }
    }
    for j in 820..826 {
        for i in 300..306 {
            site.water.set(i, j, wi_site::WaterKind::River as u8);
            site.height.set(i, j, 3.2);
        }
    }
    let water = SiteWater::of(&site);
    let n = site.height.spec.nx as usize;
    assert_eq!(water.n, n);
    for offset in [[0.0f32, 2400.0], [1500.0, 900.0]] {
        let land = land_on(&site, offset, 1.0);
        let g = land.site_ground().unwrap();
        let (mut wet, mut all) = (0, 0);
        for j in (3..n - 3).step_by(7) {
            for i in (3..n - 3).step_by(5) {
                let (e, nn) = site.height.spec.pos(i as u32, j as u32);
                let p = g.to_game(e as f32, nn as f32);
                assert_eq!(water.wet(j * n + i), land.is_water(p), "node ({i}, {j}) at {p}");
                all += 1;
                wet += water.wet(j * n + i) as usize;
            }
        }
        assert!(wet > all / 50 && wet < all, "{wet} of {all} wet");
    }
    // The vertical scale does not change what is water.
    let tall = land_on(&site, [0.0, 2400.0], 3.0);
    let g = tall.site_ground().unwrap();
    for j in (3..n - 3).step_by(11) {
        for i in (3..n - 3).step_by(13) {
            let (e, nn) = site.height.spec.pos(i as u32, j as u32);
            assert_eq!(water.wet(j * n + i), tall.is_water(g.to_game(e as f32, nn as f32)), "node ({i}, {j})");
        }
    }
    // The picture colours the kept pond as water (blue beats red there).
    let px = 540;
    let img = site_info::preview_rgba_with(&site, &water, px);
    let at = |i: usize, j: usize| {
        let (col, row) = (i * (px - 1) / (n - 1), px - 1 - j * (px - 1) / (n - 1));
        let o = (row * px + col) * 4;
        (img[o], img[o + 1], img[o + 2])
    };
    let pond = at(303, 823);
    assert_eq!(water.wet(823 * n + 303), pond.2 > pond.0 && pond.2 > 150, "the picture shows the pond as the game has it: {pond:?}");
    let sea = at(540, 40);
    assert!(water.wet(40 * n + 540) && sea.2 > sea.0, "the sea is water in both: {sea:?}");
}

/// A stream no wider than 12 m may run through the middle of the start;
/// a river may not.
#[test]
fn a_narrow_stream_through_the_centre_is_allowed() {
    let with_river = |width: f32| {
        let mut s = example(10_800.0);
        // A straight reach, west to east, through (0, 2400) of the site.
        let pts: Vec<wi_site::RiverPoint> = (0..=40).map(|k| wi_site::RiverPoint { x: -1000.0 + k as f32 * 50.0, y: 2400.0, width_m: width, surface_m: 0.5, bed_m: -0.5 }).collect();
        let mut r = s.rivers[0].clone();
        r.points = pts;
        r.stream = width <= 12.0;
        s.rivers.push(r);
        let spec = s.height.spec;
        for i in 0..spec.nx {
            let (x, _) = spec.pos(i, 0);
            if (-1000.0..=1000.0).contains(&(x as f32)) {
                let j = ((2400.0 - spec.origin_y) / spec.spacing_m).round() as u32;
                s.water.set(i, j, wi_site::WaterKind::River as u8);
            }
        }
        s
    };
    let stream = with_river(8.0);
    let water = SiteWater::of(&stream);
    let checks = site_info::start_checks_with(&stream, &water, [0.0, 2400.0]);
    assert!(checks.dry_centre && checks.ok(), "{:?}", checks.problems);
    assert!(checks.warnings.iter().any(|w| w.contains("stream runs through the middle")), "{:?}", checks.warnings);
    let land = Landscape::from_site(&stream.to_bytes().unwrap(), &SiteStart { offset: [0.0, 2400.0], ..SiteStart::default() }).expect("a start on the stream");
    assert!(land.is_water(Vec2::ZERO), "the stream is there");
    // And the city starts and lays its demo district across it.
    let mut w = World::new_on_site(WorldConfig::default(), land);
    crate::scenarios::demo_district(&mut w);
    assert!(w.lots.len() > 20);
    assert!(w.roads.alive_segments().any(|(_, s)| s.bridge), "the grid bridges the stream");

    let river = with_river(40.0);
    let water = SiteWater::of(&river);
    let checks = site_info::start_checks_with(&river, &water, [0.0, 2400.0]);
    assert!(!checks.dry_centre && !checks.ok());
    assert!(Landscape::from_site(&river.to_bytes().unwrap(), &SiteStart { offset: [0.0, 2400.0], ..SiteStart::default() }).is_err());
}

#[test]
fn offsets_that_are_not_numbers_are_refused_in_words() {
    let site = example(10_800.0);
    let bytes = site.to_bytes().unwrap();
    for bad in [[f32::NAN, 0.0], [0.0, f32::INFINITY], [f32::NEG_INFINITY, f32::NAN]] {
        let e = Landscape::from_site(&bytes, &SiteStart { offset: bad, ..SiteStart::default() }).err().expect("refused");
        assert!(e.contains("not a number"), "{e}");
        let c = site_info::start_checks(&site, bad);
        assert!(!c.ok() && c.problems[0].contains("not a number"), "{:?}", c.problems);
        assert_eq!(site_info::snap_offset(&site, bad).map(|v| v.is_finite()), [true, true]);
        assert!(site_info::best_start(&site, bad).is_none());
    }
    let e = Landscape::from_site(&bytes, &SiteStart { vertical_scale: f32::NAN, ..SiteStart::default() }).err().expect("refused");
    assert!(e.contains("vertical scale"), "{e}");
}

/// North is -y on a real site: the tile on the -y side is the north one,
/// and the +y side of the map is its south side. Generated maps keep the
/// names they had.
#[test]
fn tiles_and_sides_are_named_by_the_real_compass_on_a_site() {
    let site = example(10_800.0);
    let land = land_on(&site, [0.0, 2400.0], 1.0);
    assert_eq!(land.tile_direction((0, -2)), "north");
    assert_eq!(land.tile_direction((0, 2)), "south");
    assert_eq!(land.tile_direction((2, 0)), "east");
    assert_eq!(land.tile_direction((-2, -2)), "north-west");
    assert_eq!(land.tile_direction((2, 1)), "east (south end)");
    assert_eq!(land.edge_label(MapEdge::North), "south");
    assert_eq!(land.edge_label(MapEdge::South), "north");
    assert_eq!(land.edge_label(MapEdge::East), "east");
    // The site's north really is game -y.
    let g = land.site_ground().unwrap();
    assert!(g.to_game(0.0, 2400.0 + 1500.0).y < 0.0);
    let made = Landscape::generate(&crate::landscape::LandscapeParams::default());
    assert_eq!(made.tile_direction((0, 2)), tile_direction((0, 2)));
    assert_eq!(made.tile_direction((0, 2)), "north");
    assert_eq!(made.edge_label(MapEdge::North), "north");
}

/// The water rules' version: a city saved by the first builds (rules 1)
/// with true heights moves to today's rules with the same ground; one
/// whose rules gave other water keeps the water it was saved with.
#[test]
fn saves_from_the_first_site_builds_keep_their_water() {
    let site = example(3600.0);
    let w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 0.0], 1.0));
    assert_eq!(w.landscape.site_ground().unwrap().rules, crate::landscape::site::rules_now());
    assert!(crate::landscape::site::rules_now() >= 2);
    let text = w.to_save_ron().unwrap();
    let now = format!("rules: {},", crate::landscape::site::rules_now());
    assert!(text.contains(&now), "the save names its rules");
    let old = text.replacen(&now, "rules: 1,", 1);
    let back = World::from_ron(&old).expect("the older save loads");
    assert_eq!(back.landscape.site_ground().unwrap().rules, crate::landscape::site::rules_now(), "the same water either way: it moves to today's rules");
    assert!(back.landscape.check_site().is_ok());
    for k in 0..4000u64 {
        let p = Vec2::new((crate::hash::mix(k, 1) % 3600) as f32 - 1800.0, (crate::hash::mix(k, 2) % 3600) as f32 - 1800.0);
        assert_eq!(back.landscape.height(p).to_bits(), w.landscape.height(p).to_bits(), "height at {p}");
        assert_eq!(back.landscape.water_distance(p).to_bits(), w.landscape.water_distance(p).to_bits(), "water at {p}");
    }
    // A save without the field at all (it was always written, but the
    // default must not claim today's rules for an unknown save's water).
    let bare = text.replacen(&now, "", 1);
    assert!(World::from_ron(&bare).is_ok());
}

/// Autosaves and history snapshots keep the site file apart: written once
/// into the store, left out of the save, put back on load. A save made by
/// hand carries it.
#[test]
fn an_autosave_keeps_the_site_file_apart_and_loads_with_it() {
    let site = example(3600.0);
    let bytes = site.to_bytes().unwrap();
    let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 0.0], 1.0));
    crate::scenarios::demo_district(&mut w);
    run(&mut w, 20);
    let dir = std::env::temp_dir().join(format!("nd_site_store_{}_{}", std::process::id(), crate::hash::mix(w.clock.tick, 77)));
    let saves = dir.join("saves");
    let store = saves.join(crate::landscape::site::SITE_STORE);
    let entry = saves.join("history").join("game1").join("1-day1.ron");
    std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
    let mut whole = Vec::new();
    w.write_ron_gz(&mut whole).unwrap();
    let mut apart = Vec::new();
    w.write_ron_gz_apart(&mut apart, &store).unwrap();
    assert!(apart.len() + bytes.len() / 2 < whole.len(), "the autosave is smaller by about the site file: {} against {} (site {})", apart.len(), whole.len(), bytes.len());
    let name = w.landscape.site_ground().unwrap().store_name().expect("a name from the fingerprint");
    assert_eq!(std::fs::read(store.join(&name)).unwrap(), bytes, "the site file is in the store, as it was");
    // Twice: the store is not written again, the save is the same.
    let stamp = std::fs::metadata(store.join(&name)).unwrap().modified().unwrap();
    let mut again = Vec::new();
    w.write_ron_gz_apart(&mut again, &store).unwrap();
    assert_eq!(std::fs::metadata(store.join(&name)).unwrap().modified().unwrap(), stamp);
    // The autosave beside the store and the snapshot two folders below it
    // both load, with the same ground and the whole file in memory again.
    std::fs::write(saves.join("autosave.ron"), &apart).unwrap();
    std::fs::write(&entry, &apart).unwrap();
    for path in [saves.join("autosave.ron"), entry.clone()] {
        let back = World::read_save(&path).expect("loads");
        assert!(back.landscape.check_site().is_ok(), "{}", path.display());
        assert_eq!(back.landscape.site_ground().unwrap().file_bytes(), &bytes[..]);
        for k in 0..2000u64 {
            let p = Vec2::new((crate::hash::mix(k, 1) % 3600) as f32 - 1800.0, (crate::hash::mix(k, 2) % 3600) as f32 - 1800.0);
            assert_eq!(back.landscape.height(p).to_bits(), w.landscape.height(p).to_bits(), "height at {p}");
            assert_eq!(back.landscape.is_water(p), w.landscape.is_water(p), "water at {p}");
        }
        assert_eq!((back.lots.len(), back.buildings.len(), back.citizens.len()), (w.lots.len(), w.buildings.len(), w.citizens.len()));
        // Saved by hand from there, it is whole again.
        let mut by_hand = Vec::new();
        back.write_ron_gz(&mut by_hand).unwrap();
        assert!(World::from_save_bytes(&by_hand).unwrap().landscape.check_site().is_ok());
    }
    assert!(World::from_save_bytes_with(&apart, &[store.clone()]).unwrap().landscape.check_site().is_ok());
    // Without the store the load says which file is missing.
    let lost = World::from_save_bytes(&apart).expect("the city itself is read");
    let why = lost.landscape.check_site().expect_err("the place's data is missing");
    assert!(why.contains(&name) && why.contains("missing"), "{why}");
    // A wrong file under the right name is not taken.
    std::fs::write(store.join(&name), example(3600.0 + 1200.0).to_bytes().unwrap()).unwrap();
    assert!(World::read_save(saves.join("autosave.ron")).unwrap().landscape.check_site().is_err());
    // The save made by hand never needed the store.
    assert!(World::from_save_bytes(&whole).unwrap().landscape.check_site().is_ok());
    // A generated map's autosave is the plain save.
    let made = flat_world();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    made.write_ron_gz(&mut a).unwrap();
    made.write_ron_gz_apart(&mut b, &store).unwrap();
    assert_eq!(a, b);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Dry beds (seasonal rivers) are drawn as bare ground, and one that ends
/// in a marked sink (tapering to 2 m) thins out towards its end instead
/// of stopping at full width.
#[test]
fn a_dry_bed_is_bare_ground_and_fades_out_at_a_marked_sink() {
    let mut s = example(10_800.0);
    // Grass everywhere on the land first, so the bed shows.
    let spec = s.height.spec;
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            s.land_cover.set(i, j, wi_site::land_cover::GRASSLAND);
            s.tree_cover.set(i, j, 40);
        }
    }
    // A bed 30 m wide running east at y = 3600 for 1 km, then tapering to
    // 2 m over its last 200 m (the mark of a sink).
    let mut r = s.rivers[0].clone();
    r.seasonal = true;
    r.stream = true;
    r.points = (0..=60).map(|k| {
        let x = 1500.0 + k as f32 * 20.0;
        let width = if x <= 2500.0 { 30.0 } else { 30.0 - 28.0 * (x - 2500.0) / 200.0 };
        wi_site::RiverPoint { x, y: 3600.0, width_m: width, surface_m: 5.0, bed_m: 5.0 }
    }).collect();
    s.rivers.push(r);
    let land = land_on(&s, [0.0, 2400.0], 1.0);
    let g = land.site_ground().unwrap();
    let bare_share = |x0: f32, x1: f32| {
        let (mut bare, mut all) = (0, 0);
        let mut x = x0;
        while x <= x1 {
            let p = g.to_game(x, 3600.0);
            assert!(!land.is_water(p), "a dry bed is never water");
            all += 1;
            bare += (land.site_cover(p).unwrap().class == crate::landscape::LandClass::Bare) as usize;
            x += 10.0;
        }
        bare as f32 / all as f32
    };
    assert!(bare_share(1600.0, 2480.0) > 0.99, "the bed is bare along its line: {}", bare_share(1600.0, 2480.0));
    let (mid, end) = (bare_share(2510.0, 2600.0), bare_share(2640.0, 2700.0));
    assert!(end < 0.75 && end <= mid, "it thins out towards the sink: {mid} then {end}");
    // Off the bed the grass is as it was, and trees do not stand in it.
    assert_eq!(land.site_cover(g.to_game(2000.0, 3700.0)).unwrap().class, crate::landscape::LandClass::Grass);
    assert!(land.site_cover(g.to_game(2000.0, 3600.0)).unwrap().tree < 0.05);
}

/// [r25-site2] Buying a tile on a real place keeps the city as it stands:
/// a second tile of a ring the land already reaches leaves the built ground
/// exactly as a full regrade would make it (the regrade is skipped), and
/// the roads and lots are untouched.
#[test]
fn a_tile_bought_inside_the_lands_square_keeps_the_ground_and_the_city() {
    let site = example(10_800.0);
    let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 2400.0], 1.0));
    crate::scenarios::demo_district(&mut w);
    w.economy.treasury = 1e12;
    w.buy_tile((2, 0)).expect("the first ring 2 tile");
    let (lots, segs, roads_v) = (w.lots.len(), w.roads.alive_segments().count(), w.roads.version);
    let half = w.landscape.land_half();
    let t = std::time::Instant::now();
    w.buy_tile((2, 1)).expect("a second ring 2 tile");
    let took = t.elapsed();
    assert_eq!(w.landscape.land_half(), half, "the square did not grow");
    assert_eq!((w.lots.len(), w.roads.alive_segments().count()), (lots, segs), "the city is as it stood");
    assert_eq!(w.roads.version, roads_v, "the roads are not drawn again: nothing on them moved");
    let mut full = w.clone();
    full.rebuild_ground();
    let g = w.ground_half();
    for k in 0..400 {
        let p = Vec2::new(-g + (k % 20) as f32 * g / 10.0 + 7.0, -g + (k / 20) as f32 * g / 10.0 + 7.0);
        assert_eq!(w.ground_height(p).to_bits(), full.ground_height(p).to_bits(), "ground at {p:?}");
    }
    assert_eq!(w.road_z, full.road_z);
    assert!(took.as_secs_f32() < 5.0, "{took:?}");
}

/// [r31-faraway] (r25-site2 review) A save from before the ring-4 cap that
/// already owns ring 5 tiles keeps them through a save and load; land
/// past the cap is still not for sale beside them.
#[test]
fn a_save_owning_land_past_the_ring_cap_keeps_it() {
    use crate::landscape::{tile_ring, LAND_HALF, SITE_MAX_RING, TILE};
    let site = example(15_600.0);
    let land = land_on(&site, [0.0, 0.0], 1.0);
    let past = SITE_MAX_RING + 1;
    let row: Vec<_> = (2..=past).map(|i| (i, 0)).collect();
    let w = World::new_on_site(WorldConfig::default(), land.with_tiles(&row));
    assert!(w.landscape.owns_tile((past, 0)), "the old save's tile past the cap is owned");
    let back = World::from_ron(&w.to_save_ron().unwrap()).expect("loads");
    for &t in &row {
        assert!(back.landscape.owns_tile(t), "{t:?} kept through the load");
    }
    assert!(back.landscape.owned_half() >= LAND_HALF + TILE * (past - 1) as f32 - 1.0);
    assert_eq!(back.landscape.land_half(), w.landscape.land_half());
    // Beside it, but past the cap: refused, and not offered.
    let next = (past + 1, 0);
    let err = back.tile_offer(next).unwrap_err();
    assert!(err.contains("site"), "{err}");
    assert!(back.land_tiles().iter().all(|t| tile_ring(t.tile()) <= SITE_MAX_RING || back.landscape.owns_tile(t.tile())), "nothing past the cap is for sale");
    assert!(back.tile_offer((past, 1)).is_err(), "ring {past} beside owned land is past the cap too");
}

/// [r31-faraway] (r25-site2 review) A first-builds save whose water only
/// the old rules give (a seasonal river kept as water) stays on rules 1,
/// and says so in the save: the next load does not derive the site's
/// water twice to find that out again.
#[test]
fn a_save_kept_on_the_first_rules_is_settled_once() {
    let mut site = example(10_800.0);
    site.rivers.clear();
    for w in site.water.data.iter_mut() {
        if *w == wi_site::WaterKind::River as u8 {
            *w = wi_site::WaterKind::Land as u8;
        }
    }
    let pts: Vec<wi_site::RiverPoint> = (0..60).map(|k| wi_site::RiverPoint { x: -1500.0 + k as f32 * 50.0, y: 2400.0, width_m: 30.0, surface_m: 1.0, bed_m: -0.5 }).collect();
    let river = |seasonal: bool| wi_site::River { source_id: 7, stream: false, order: 2, mean_flow_m3s: 12.0, upstream_area_km2: 300.0, points: pts.clone(), seasonal, next_down: 0 };
    site.rivers = vec![river(false)];
    let wet = land_on(&site, [0.0, 3000.0], 1.0);
    site.rivers = vec![river(true)];
    let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 3000.0], 1.0));
    assert!(w.landscape.rivers.is_empty(), "today's rules: a dry wash");
    // As the first builds saved it: the seasonal river was water.
    w.landscape.rivers = wet.rivers.clone();
    let now = format!("rules: {},", crate::landscape::site::rules_now());
    let text = w.to_save_ron().unwrap();
    assert!(!text.contains("rules_kept_by"), "not written while 0");
    let old = text.replacen(&now, "rules: 1,", 1);
    let back = World::from_ron(&old).expect("the old save loads");
    let g = back.landscape.site_ground().unwrap();
    assert_eq!((g.rules, g.rules_kept_by), (1, 2), "kept on the old rules, and marked with the settle rule that kept it");
    let mid = g.to_game(0.0, 2400.0);
    assert!(back.landscape.is_water(mid), "its river is still water");
    // Saved again: the mark goes with it, and the next load keeps rules 1
    // without settling again.
    let again = back.to_save_ron().unwrap();
    assert!(again.contains("rules_kept_by: 2"));
    let third = World::from_ron(&again).expect("loads");
    let g3 = third.landscape.site_ground().unwrap();
    assert_eq!((g3.rules, g3.rules_kept_by), (1, 2));
    // Should the settle rule move on, the mark no longer matches it and the
    // save is checked again.
    let stale = again.replacen("rules_kept_by: 2", "rules_kept_by: 1", 1);
    assert_eq!(World::from_ron(&stale).expect("loads").landscape.site_ground().unwrap().rules_kept_by, 2, "re-checked under today's rule");
    assert!(third.landscape.is_water(mid));
}
