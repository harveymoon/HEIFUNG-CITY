//! [r25-site] Stage 2 of real places: cover and climate from the site's
//! data, the checks the New Game screen shows, land bought out to the
//! site's edge, seasonal rivers left dry, and generated maps as they were.

use super::test_util::*;
use super::*;
use crate::landscape::site_info;
use crate::landscape::{ring_tiles, tile_rect, tile_ring, Climate, LandClass, Landscape, LandscapeParams, LandscapePreset, SiteStart, LAND_HALF, MAX_RING, SITE_MAX_RING, TILE};
use crate::weather::{self, Weather};

fn example(size: f64) -> wi_site::Site {
    wi_site::example_site(size)
}

fn land_on(site: &wi_site::Site, offset: [f32; 2], scale: f32) -> Landscape {
    Landscape::from_site(&site.to_bytes().unwrap(), &SiteStart { offset, vertical_scale: scale, ..SiteStart::default() }).expect("a landscape on the site")
}

fn node(site: &wi_site::Site, i: u32, j: u32) -> (f32, f32) {
    let (x, y) = site.height.spec.pos(i, j);
    (x as f32, y as f32)
}

/// A site with a block of forest, a block of fields and a block of snow
/// painted on the example's land.
fn painted() -> wi_site::Site {
    let mut s = example(10_800.0);
    for j in 700..800 {
        for i in 200..300 {
            s.tree_cover.set(i, j, 90);
            s.land_cover.set(i, j, wi_site::land_cover::TREES);
            s.tree_cover.set(i + 200, j, 0);
            s.land_cover.set(i + 200, j, wi_site::land_cover::CROPLAND);
            // Fields say "trees 80%" too: the cover holds them down.
            s.tree_cover.set(i + 400, j, 80);
            s.land_cover.set(i + 400, j, wi_site::land_cover::SNOW_ICE);
        }
    }
    s
}

#[test]
fn cover_is_read_from_the_site_the_right_way_round() {
    let site = painted();
    for offset in [[0.0, 0.0], [900.0, -600.0]] {
        let land = land_on(&site, offset, 1.0);
        let g = land.site_ground().unwrap();
        let at = |i: u32, j: u32| {
            let (e, n) = node(&site, i, j);
            land.site_cover(g.to_game(e, n)).expect("inside the site")
        };
        let forest = at(250, 750);
        assert_eq!(forest.class, LandClass::Trees);
        assert!((forest.tree - 0.9).abs() < 1e-4, "{}", forest.tree);
        assert_eq!(at(450, 750).class, LandClass::Crops);
        assert!(at(450, 750).tree < 0.01);
        assert_eq!(at(650, 750).class, LandClass::Snow);
        // Every node's class is the file's.
        for j in (5..1075).step_by(53) {
            for i in (5..1075).step_by(47) {
                assert_eq!(at(i, j).class, LandClass::from_code(site.land_cover.get(i, j)), "node ({i}, {j})");
            }
        }
        // Past the site's square there is no cover data.
        let (lo, hi) = g.bounds();
        assert!(land.site_cover(hi + Vec2::splat(50.0)).is_none() && land.site_cover(lo - Vec2::splat(50.0)).is_none());
        // The same function, owned (the renderer's forest field keeps it).
        let f = land.site_cover_fn().unwrap();
        let p = g.to_game(node(&site, 250, 750).0, node(&site, 250, 750).1);
        assert_eq!(f(p), land.site_cover(p));
    }
    // A generated map has none.
    let made = Landscape::new(&LandscapeParams::preset(LandscapePreset::Coast, 3));
    assert!(made.site_cover(Vec2::ZERO).is_none() && made.site_cover_fn().is_none() && made.site_climate().is_none());
    assert_eq!(made.base_level(), 0.0);
}

#[test]
fn what_grows_is_held_down_by_the_cover() {
    // Forest and mangrove grow all the tree cover says; fields, bare
    // ground, snow and real towns a few trees at most.
    assert_eq!(LandClass::Trees.tree_cap(), 1.0);
    assert!(LandClass::Crops.tree_cap() < 0.25, "no forest in a field");
    assert!(LandClass::BuiltUp.tree_cap() < 0.42, "a real town's trees are scattered, never a grove");
    assert_eq!(LandClass::Snow.tree_cap(), 0.0);
    assert_eq!(LandClass::Water.tree_cap(), 0.0);
    for c in wi_site::land_cover::ALL {
        // Every code of the file has a class; only "no data" is unknown.
        assert_eq!(LandClass::from_code(c) == LandClass::Unknown, c == wi_site::land_cover::NO_DATA, "code {c}");
    }
}

fn climate(code: &str, t: f32, swing: f32, rain: f32, wind: f32, solar: f32, sun_h: f32) -> wi_site::Climate {
    wi_site::Climate {
        koppen_class: wi_site::koppen_class(code).unwrap(),
        koppen_code: code.into(),
        t_mean_c: [t; 12],
        t_min_c: [t - swing; 12],
        t_max_c: [t + swing; 12],
        precip_mm: [rain / 12.0; 12],
        snow_swe_mm: [0.0; 12],
        wind_ms: [wind; 12],
        solar_wm2: [solar; 12],
        sunshine_h: [sun_h; 12],
        ..wi_site::Climate::default()
    }
}

#[test]
fn the_weather_follows_the_places_normals() {
    let desert = climate("BWh", 27.0, 8.0, 60.0, 3.5, 270.0, 10.0);
    let rainy = climate("Af", 26.5, 3.0, 3200.0, 2.0, 170.0, 4.0);
    let cold = climate("Dfc", -6.0, 5.0, 450.0, 4.5, 95.0, 4.0);
    let mild = climate("Cfb", 10.5, 4.0, 800.0, 5.0, 115.0, 4.2);
    assert_eq!(site_info::game_climate(&desert), Climate::Desert);
    assert_eq!(site_info::game_climate(&rainy), Climate::Tropical);
    assert_eq!(site_info::game_climate(&cold), Climate::Arctic);
    assert_eq!(site_info::game_climate(&mild), Climate::Temperate);
    // A continental place whose year averages below freezing looks Arctic
    // whatever its letters; one above does not.
    assert_eq!(site_info::game_climate(&climate("Dfb", -3.0, 5.0, 500.0, 4.0, 110.0, 5.0)), Climate::Arctic);
    assert_eq!(site_info::game_climate(&climate("Dfb", 5.0, 5.0, 500.0, 4.0, 110.0, 5.0)), Climate::Temperate);

    let p = |c: &wi_site::Climate| weather::site_profile(c, site_info::game_climate(c), 0.0);
    let (d, r, c, m) = (p(&desert), p(&rainy), p(&cold), p(&mild));
    // Temperature and its daily swing are the place's.
    assert!((d.mean_temp_c - 27.0).abs() < 0.01 && (c.mean_temp_c + 6.0).abs() < 0.01);
    assert!((d.daily_swing_c - 8.0).abs() < 0.01 && (r.daily_swing_c - 3.0).abs() < 0.01);
    // The desert sky is clear, the rainforest's and the oceanic one grey.
    assert!(d.cloud < 0.15, "{}", d.cloud);
    assert!(r.cloud > 0.4 && m.cloud > 0.4, "{} {}", r.cloud, m.cloud);
    // Wind at turbine height follows the 10 m wind.
    assert!(m.mean_wind_ms > r.mean_wind_ms * 1.8);
    // The sun on a clear day: strong in the desert and the tropics, weak
    // up north (the cloud is taken back out of the all-sky radiation).
    assert!(d.sun > 0.95 && r.sun > 0.85 && c.sun < 0.65 && m.sun < 0.8, "{} {} {} {}", d.sun, r.sun, c.sun, m.sun);
    // No heat waves where it is never warm, no cold snaps where it never
    // gets cold.
    assert_eq!(c.heat_wave, 0.0);
    assert_eq!(r.cold_snap, 0.0);
    assert!(d.heat_wave > 0.0 && c.cold_snap > 0.0);
    // Higher than the normals' cell is colder (6.5 °C a km).
    let up = weather::site_profile(&mild, Climate::Temperate, 1000.0);
    assert!((m.mean_temp_c - up.mean_temp_c - 6.5).abs() < 0.01);

    // A city on a site runs on it: over a year of hours the temperature
    // averages the place's, not the game climate's table.
    let mut site = example(10_800.0);
    site.climate = rainy.clone();
    let land = land_on(&site, [0.0, 0.0], 1.0);
    assert_eq!(land.params.climate, Climate::Tropical);
    let want = land.site_profile().expect("a site has a profile");
    assert!((want.mean_temp_c - 26.5).abs() < 1.0, "lapsed a little to the city's height: {}", want.mean_temp_c);
    let mut w = Weather::for_land(&land);
    assert_eq!(w.normals, Some(want));
    use rand::SeedableRng;
    let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(5);
    let (mut temp, mut cloud) = (0.0, 0.0);
    let hours = 24 * 300u64;
    for h in 0..hours {
        w.step(&mut rng, land.params.climate, h, 99);
        temp += w.temp_c;
        cloud += w.cloud;
    }
    let (temp, cloud) = (temp / hours as f32, cloud / hours as f32);
    assert!((temp - want.mean_temp_c).abs() < 1.5, "{temp} vs {}", want.mean_temp_c);
    assert!(cloud > weather::profile(Climate::Tropical).cloud + 0.1, "greyer than the table's tropics: {cloud}");
    assert!((weather::land_profile(&land).sun - want.sun).abs() < 1e-6);
    // The save keeps it, and a generated map's weather has none (its
    // saved text is as it was).
    let text = ron::to_string(&w).unwrap();
    assert!(text.contains("normals"));
    let back: Weather = ron::from_str(&text).unwrap();
    assert_eq!(back.normals, w.normals);
    let made = Weather::for_land(&Landscape::new(&LandscapeParams::preset(LandscapePreset::Coast, 3)));
    assert!(made.normals.is_none() && !ron::to_string(&made).unwrap().contains("normals"));
}

#[test]
fn the_wind_field_reads_height_above_the_sites_low_ground() {
    // The same ground lifted 600 m (a plateau city): the wind's site
    // factor is unchanged (it used to max out "altitude" everywhere).
    let low = example(10_800.0);
    let mut high = low.clone();
    for h in high.height.data.iter_mut() {
        *h += 600.0;
    }
    for w in high.water.data.iter_mut() {
        *w = wi_site::WaterKind::Land as u8;
    }
    let mut low_dry = low.clone();
    for (k, w) in low_dry.water.data.iter_mut().enumerate() {
        if *w != wi_site::WaterKind::Land as u8 {
            *w = wi_site::WaterKind::Land as u8;
            low_dry.height.data[k] = low_dry.height.data[k].max(0.3);
        }
    }
    low_dry.rivers.clear();
    high.rivers.clear();
    let (a, b) = (land_on(&low_dry, [0.0, 2000.0], 1.0), land_on(&high, [0.0, 2000.0], 1.0));
    assert!(b.base_level() > 500.0 && a.base_level() < 60.0, "{} {}", a.base_level(), b.base_level());
    let mut top = 0.0f32;
    for k in 0..40 {
        let p = Vec2::new(-1500.0 + k as f32 * 77.0, 1300.0 - k as f32 * 61.0);
        top = top.max(weather::wind_site(&b, p));
    }
    assert!(top < 1.75, "a plateau is not all mountain top: {top}");
}

#[test]
fn the_checks_say_what_a_start_square_is_like() {
    let site = example(10_800.0);
    let s = site_info::summary(&site, "fp").unwrap();
    assert_eq!(s.size_m, 10_800.0);
    assert_eq!(s.room_m, 3600.0);
    assert_eq!(s.rings, 4, "a 10.8 km site holds ring 4 from its centre");
    assert_eq!(site_info::summary(&example(15_600.0), "").unwrap().rings, 6);
    assert_eq!(site_info::summary(&example(3600.0), "").unwrap().rings, 1);
    assert!(s.label.contains('°') && !s.label.to_lowercase().contains("hong"), "coordinates, never a name: {}", s.label);
    assert!(s.land_share > 0.3 && s.land_share < 1.0);
    assert_eq!(s.credits.len(), site.credits.len());
    assert!(s.credits.iter().zip(&site.credits).all(|(a, b)| a.line == b.line), "credit lines are the file's, word for word");
    assert!(s.climate_lines.iter().any(|l| l.contains(&site.climate.koppen_code)));
    assert_eq!(site_info::credits_of(&site.to_bytes().unwrap()).len(), site.credits.len());

    // On the land north of the coast: fine.
    let good = site_info::start_checks(&site, [0.0, 2400.0]);
    assert!(good.ok() && good.fits && good.dry_centre && good.dry_share > 0.5, "{good:?}");
    assert!(good.sides_by_land >= 2, "{good:?}");
    // Out in the sea to the south: refused, in words.
    let wet = site_info::start_checks(&site, [0.0, -3600.0]);
    assert!(!wet.ok() && (!wet.dry_centre || wet.dry_share < site_info::MIN_DRY_SHARE), "{wet:?}");
    assert!(wet.problems.iter().any(|p| p.contains("water") || p.contains("dry land")), "{:?}", wet.problems);
    // Past the room: does not fit.
    let out = site_info::start_checks(&site, [4000.0, 0.0]);
    assert!(!out.fits && !out.ok());
    // The checks agree with the start itself.
    for o in [[0.0, 2400.0], [0.0, -3600.0], [-2400.0, 3000.0], [3600.0, -3600.0]] {
        let c = site_info::start_checks(&site, o);
        let made = Landscape::from_site(&site.to_bytes().unwrap(), &SiteStart { offset: o, ..SiteStart::default() });
        if c.ok() {
            assert!(made.is_ok(), "the checks pass at {o:?} but the start fails: {:?}", made.err());
        }
        if !c.dry_centre {
            assert!(made.is_err(), "a wet centre at {o:?} must not start");
        }
    }
    // "Find a good start" lands on a square that passes, and the snap
    // holds an offset inside the room on whole cells.
    let o = site_info::best_start(&site, [0.0, -3600.0]).expect("the example has dry land");
    assert!(site_info::start_checks(&site, o).ok());
    assert_eq!(site_info::snap_offset(&site, [99_999.0, -1234.4]), [3600.0, -1230.0]);
    // An all-sea site has none.
    let mut sea = example(3600.0);
    for w in sea.water.data.iter_mut() {
        *w = wi_site::WaterKind::Sea as u8;
    }
    assert!(site_info::best_start(&sea, [0.0, 0.0]).is_none());
    assert!(!site_info::start_checks(&sea, [0.0, 0.0]).ok());

    // The picture: north up (the example's sea, along the south, is blue
    // at the bottom), the right size, opaque.
    let px = 64;
    let img = site_info::preview_rgba(&site, px);
    assert_eq!(img.len(), px * px * 4);
    let at = |col: usize, row: usize| [img[(row * px + col) * 4], img[(row * px + col) * 4 + 1], img[(row * px + col) * 4 + 2]];
    let bottom = at(px / 2, px - 2);
    let top = at(px / 4, 2);
    assert!(bottom[2] > bottom[0] + 30 && bottom[2] > bottom[1], "sea at the bottom: {bottom:?}");
    assert!(top[1] >= top[2], "land at the top: {top:?}");
    assert!(img.chunks(4).all(|p| p[3] == 255));
}

#[test]
fn a_site_game_buys_land_out_to_the_sites_edge_and_a_generated_one_stays_at_ring_two() {
    assert!(SITE_MAX_RING > MAX_RING);
    // A generated map: as before.
    let made = Landscape::new(&LandscapeParams::preset(LandscapePreset::Coast, 3));
    assert_eq!(made.max_ring(), MAX_RING);
    assert_eq!(made.outer_tiles(), crate::landscape::outer_tiles());
    assert_eq!(made.outer_tiles().len(), 16);
    assert_eq!(made.max_half(), crate::landscape::GROWN_HALF);

    // A 10.8 km site from its centre: rings 2 to 4, all of it.
    let site = example(10_800.0);
    let land = land_on(&site, [0.0, 0.0], 1.0);
    let tiles = land.outer_tiles();
    let want = ring_tiles(4).into_iter().filter(|t| tile_ring(*t) <= SITE_MAX_RING).count();
    assert_eq!(tiles.len(), want.min(tiles.len()));
    let top = tiles.iter().map(|t| tile_ring(*t)).max().unwrap();
    assert_eq!(top, 4.min(SITE_MAX_RING));
    assert_eq!(land.max_half(), LAND_HALF + TILE * (top - 1) as f32);
    let (lo, hi) = land.site_ground().unwrap().bounds();
    for t in &tiles {
        let (a, b) = tile_rect(*t);
        assert!(a.x >= lo.x - 0.5 && a.y >= lo.y - 0.5 && b.x <= hi.x + 0.5 && b.y <= hi.y + 0.5, "tile {t:?} is outside the site");
    }
    // Off centre, only the tiles the site holds: more to one side.
    let off = land_on(&site, [2400.0, 0.0], 1.0);
    let t = off.outer_tiles();
    let east = t.iter().map(|t| t.0).max().unwrap();
    let west = t.iter().map(|t| t.0).min().unwrap();
    assert!(-west > east, "the site reaches farther west of a start east of its centre: {west} {east}");

    // In a city: buy outwards ring by ring; the land, the ground and the
    // ways keep up, and nothing past the site can be bought.
    let mut w = World::new_on_site(WorldConfig::default(), land_on(&site, [0.0, 1200.0], 1.0));
    w.economy.treasury = 1e12;
    let offered = w.land_tiles().len();
    assert_eq!(offered, w.landscape.outer_tiles().len());
    assert!(offered > 16, "more than a generated map's ring: {offered}");
    // The start is 1.2 km north of the site's centre: east along row 0 the
    // site holds tiles out to ring 4.
    let far = (4.min(SITE_MAX_RING), 0);
    assert!(w.landscape.outer_tiles().contains(&far));
    if far.0 > 2 {
        assert!(w.tile_offer(far).is_err(), "not next to the city's land yet");
    }
    for i in 2..=far.0 {
        w.buy_tile((i, 0)).unwrap_or_else(|e| panic!("buying ({i}, 0): {e}"));
    }
    assert!(w.landscape.owns_tile(far));
    assert!(w.landscape.owned_half() >= LAND_HALF + TILE * (far.0 - 1) as f32 - 1.0);
    // The bought ground is the site's own.
    let g = w.landscape.site_ground().unwrap().clone();
    let c = crate::landscape::tile_center(far);
    let (e, n) = g.to_site(c);
    let spec = site.height.spec;
    let (i, j) = (((e as f64 - spec.origin_x) / spec.spacing_m).round() as u32, ((n as f64 - spec.origin_y) / spec.spacing_m).round() as u32);
    if site.water.get(i, j) == wi_site::WaterKind::Land as u8 && w.landscape.water_distance(c) > 20.0 {
        assert_eq!(w.landscape.height(c), site.height.get(i, j).max(crate::landscape::SITE_LAND_MIN));
    }
    // Past the site's edge: refused, with the reason.
    let beyond = (far.0 + 1, 0);
    let err = w.tile_offer(beyond).unwrap_err();
    assert!(err.contains("site"), "{err}");
    // The ways to elsewhere still end out of sight of the land owned.
    assert!(w.landscape.way_reach() > w.landscape.owned_half());
    run(&mut w, 120);
}

#[test]
fn a_seasonal_river_is_a_dry_wash_never_water() {
    // A low river across dry land: water when perennial, a dry wash (with
    // a note and a line in the dropped list) when seasonal.
    let mut site = example(10_800.0);
    site.rivers.clear();
    for w in site.water.data.iter_mut() {
        if *w == wi_site::WaterKind::River as u8 {
            *w = wi_site::WaterKind::Land as u8;
        }
    }
    let pts: Vec<wi_site::RiverPoint> = (0..60).map(|k| wi_site::RiverPoint { x: -1500.0 + k as f32 * 50.0, y: 2400.0, width_m: 30.0, surface_m: 1.0, bed_m: -0.5 }).collect();
    let river = |seasonal: bool| wi_site::River { source_id: 7, stream: false, order: 2, mean_flow_m3s: 12.0, upstream_area_km2: 300.0, points: pts.clone(), seasonal, next_down: 0 };
    let mid = |land: &Landscape| land.site_ground().unwrap().to_game(0.0, 2400.0);

    site.rivers = vec![river(false)];
    let wet = land_on(&site, [0.0, 3000.0], 1.0);
    assert!(wet.is_water(mid(&wet)), "a perennial low river is water");
    assert_eq!(wet.rivers.len(), 1);

    site.rivers = vec![river(true)];
    let dry = land_on(&site, [0.0, 3000.0], 1.0);
    assert!(!dry.is_water(mid(&dry)), "a seasonal river must not be dug into a channel");
    assert!(dry.rivers.is_empty());
    assert!(dry.height(mid(&dry)) >= crate::landscape::SITE_LAND_MIN);
    let g = dry.site_ground().unwrap();
    assert!(g.notes.iter().any(|n| n.contains("seasonal")), "{:?}", g.notes);
    assert!(g.dropped.iter().any(|d| d.contains("seasonal dry wash") && d.contains("source 7")), "{:?}", g.dropped);
}

#[test]
fn the_vertical_scale_does_not_change_what_is_water() {
    let site = example(10_800.0);
    let wet = |scale: f32| {
        let land = land_on(&site, [0.0, 0.0], scale);
        let mut out = Vec::new();
        for j in (-170..=170).step_by(7) {
            for i in (-170..=170).step_by(7) {
                out.push(land.is_water(Vec2::new(i as f32 * 10.0, j as f32 * 10.0)));
            }
        }
        (out, land.rivers.len(), land.lakes.len())
    };
    let one = wet(1.0);
    assert_eq!(one, wet(3.0), "scale 3");
    assert_eq!(one, wet(0.25), "scale 0.25");
}

#[test]
fn dropped_water_is_listed_item_by_item() {
    // Lift the example's lake out of reach of the sea: one line names it.
    let mut site = example(10_800.0);
    assert!(!site.lakes.is_empty());
    site.lakes[0].level_m = 40.0;
    let land = land_on(&site, [0.0, 0.0], 1.0);
    let g = land.site_ground().unwrap();
    assert!(g.dropped.iter().any(|d| d.starts_with("lake 1:") && d.contains("40.0 m")), "{:?}", g.dropped);
    // The list is for the log, not the save.
    let text = ron::to_string(g).unwrap();
    assert!(!text.contains("dry hollow\""), "the dropped list is not saved");
    // An old site save without the newer fields still reads.
    let cut = text.replace(&format!("label:{:?},", g.label), "").replace(&format!("rules:{},", crate::landscape::site::rules_now()), "");
    if cut != text {
        let back: crate::landscape::SiteGround = ron::from_str(&cut).expect("a site without label or rules loads");
        assert_eq!(back.rules, 1);
        assert_eq!(back.vertical_scale, g.vertical_scale);
    }
}

#[test]
fn a_site_citys_ships_route_and_the_water_key_is_short() {
    // The route cache's key on a site is its fingerprint and placement,
    // not a print of the whole traced sea.
    let site = example(10_800.0);
    let land = land_on(&site, [0.0, 0.0], 1.0);
    assert!(land.sea_now().is_some(), "the example has a sea");
    let (a, b) = (Vec2::new(-900.0, 3300.0), Vec2::new(900.0, 3350.0));
    assert!(land.in_sea(a) && land.in_sea(b), "two points off the south coast");
    let t = std::time::Instant::now();
    for _ in 0..200 {
        let way = land.sea_way(a, b);
        assert!(way.len() >= 2, "a ship can sail between them");
    }
    assert!(t.elapsed().as_secs_f32() < 5.0, "200 cached routes took {:?}", t.elapsed());
}
