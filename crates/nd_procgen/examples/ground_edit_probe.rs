//! [r44-ground] (this round's) What a redraw of the ground costs, part by
//! part, on a saved city: as it stands, over hours of growth, after a road.
use nd_procgen::terrain::{coast::Coast, LandscapeTiles};
use nd_sim::World;
use std::time::Instant;

fn t<T>(name: &str, f: impl Fn() -> T) -> T {
    let mut best = f64::MAX;
    let mut out = None;
    for _ in 0..3 {
        let a = Instant::now();
        out = Some(f());
        best = best.min(a.elapsed().as_secs_f64() * 1e3);
    }
    println!("  {name:<28} {best:7.1} ms");
    out.unwrap()
}

fn parts(w: &World, tiles: &LandscapeTiles) {
    let pal = nd_procgen::palette::default_palette();
    t("cleared_ground_key", || w.cleared_ground_key());
    t("holes_key", || nd_procgen::holes::holes_key(w));
    t("built_key", || nd_procgen::terrain::coast::built_key(w));
    t("Coast::of", || Coast::of(w));
    let probe = nd_procgen::lot_ground::TerrainProbe::new(w);
    t("TerrainProbe::new", || nd_procgen::lot_ground::TerrainProbe::new(w));
    t("bench_holes", || nd_procgen::holes::bench_holes(w));
    t("earthwork_holes", || nd_procgen::terrain::earthwork_holes(w));
    t("lot_holes", || nd_procgen::lot_ground::lot_holes(w, &probe));
    t("water_holes (warm probe)", || nd_procgen::water_edge::water_holes(&probe));
    t("shore_lines", || nd_procgen::water_edge::shore_lines(&w.landscape));
    t("ground_holes", || nd_procgen::holes::ground_holes(w));
    t("tiles.drawn", || tiles.drawn(w));
    t("waterworks", || nd_procgen::terrain::waterworks(w, pal));
    t("  lot_ground", || nd_procgen::lot_ground::lot_ground(w, pal));
    t("  water_edges", || { let mut g = nd_procgen::Geometry::default(); nd_procgen::water_edge::water_edges(w, pal, &mut g) });
    t("ground_works (own probe)", || nd_procgen::terrain::ground_works(w, pal, &nd_procgen::lot_ground::TerrainProbe::new(w), &|| false));
    let g = nd_procgen::terrain::ground_works(w, pal, &nd_procgen::lot_ground::TerrainProbe::new(w), &|| false).unwrap();
    println!("  {} works of {} triangles", g.len(), g.iter().map(|g| g.triangle_count()).sum::<usize>());
    t("  their fingerprints", || nd_procgen::par::par_map(&g, 2, |g| g.fingerprint()));
    t("retaining_walls", || nd_procgen::terrain::retaining_walls(w, pal));
    t("bridges", || nd_procgen::bridges::bridges(w, pal));
}

fn streets(w: &World) {
    let pal = nd_procgen::palette::default_palette();
    let closed = w.closed_crosswalks();
    let midblock = w.midblock_zebras();
    let joined: Vec<_> = w.walk.footbridges.iter().filter_map(|f| f.path_join.map(|(_, r, n)| (r, n))).collect();
    let inp = |layer| nd_procgen::street::StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: pal, seed: w.config.seed, heights: &w.road_z, inner: &w.road_inner, layer, closed: &closed, joined_ramps: &joined, keep_clear: &[], midblock: &midblock };
    t("streets in cells", || nd_procgen::street::street_cells(&inp(nd_procgen::street::StreetLayer::Surface), Some(&w.districts), 384.0, None, &|| false, |c| c.geo.fingerprint()));
    t("streets in cells, marked, all known", || nd_procgen::street::street_cells(&inp(nd_procgen::street::StreetLayer::Surface), Some(&w.districts), 384.0, Some(&|_, _| true), &|| false, |c| c.geo.fingerprint()));
    let (g, d) = t("streets surface", || nd_procgen::street::generate_street_dressed(&inp(nd_procgen::street::StreetLayer::Surface), Some(&w.districts)));
    t("streets underground", || nd_procgen::street::generate_street_dressed(&inp(nd_procgen::street::StreetLayer::Underground), None));
    t("ground detail", || { let mut s = nd_procgen::ground_detail::Sites::default(); nd_procgen::ground_detail::collect(&g, nd_procgen::ground_detail::Owner { land_use: None, wear: 0.4, seed: w.config.seed }, &mut s); s.binned(64.0).len() });
    println!("  {} triangles in {} surfaces, {} dressing cells, {} of them", g.triangle_count(), g.iter().count(), d.cells.len(), d.cells.iter().map(|c| c.triangle_count()).sum::<usize>());
}

/// (square, mark, what was drawn) of all streets.
fn cells(w: &World) -> std::collections::BTreeMap<(i32, i32), (u64, u64)> {
    let pal = nd_procgen::palette::default_palette();
    let (closed, midblock) = (w.closed_crosswalks(), w.midblock_zebras());
    let inp = nd_procgen::street::StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: pal, seed: w.config.seed, heights: &w.road_z, inner: &w.road_inner, layer: nd_procgen::street::StreetLayer::Surface, closed: &closed, joined_ramps: &[], keep_clear: &[], midblock: &midblock };
    let v = nd_procgen::street::street_cells(&inp, Some(&w.districts), 384.0, Some(&|_, _| false), &|| false, |c| c.dress.cells.iter().map(|g| g.fingerprint()).chain([c.dress.puddles.fingerprint()]).fold(c.geo.fingerprint(), nd_procgen::hash::hash2)).unwrap();
    v.into_iter().map(|c| (c.key, (c.mark, c.done.unwrap()))).collect()
}

fn edits(w: &mut World) {
    let mut was = cells(w);
    let ends: Vec<nd_sim::Vec2> = w.roads.alive_segments().filter(|(_, s)| s.is_street()).map(|(id, _)| w.roads.segment_points(id).0).collect();
    for k in 0..24usize {
        let p = ends[k * ends.len() / 24];
        let q = p + nd_sim::Vec2::from_angle(k as f32 * 1.7) * (40.0 + 30.0 * (k % 5) as f32);
        let what = if k % 3 == 2 {
            let s = ends.len() / 24 * k;
            let (sid, way, at) = w.roads.alive_segments().filter(|(_, s)| s.is_street()).filter_map(|(id, g)| { let (a, b) = w.roads.segment_points(id); Some((id, nd_sim::plan::GestureId(g.way?), a.lerp(b, 0.5))) }).nth(s).unwrap();
            if let Some((a, b)) = w.road_piece_span(way, Some(sid), at) {
                println!("  piece {way:?} {a} {b} left {}", w.remove_road_piece(way, a, b));
            }
            "removed"
        } else {
            w.add_road(&[p, q], 1 + (k % 2) as u8, 1);
            "added"
        };
        w.implement();
        let now = cells(w);
        let marked = now.iter().filter(|(k, v)| was.get(k).is_none_or(|w| w.0 != v.0)).count();
        let drawn = now.iter().filter(|(k, v)| was.get(k).is_none_or(|w| w.1 != v.1)).count();
        let missed = now.iter().filter(|(k, v)| was.get(k).is_some_and(|w| w.0 == v.0 && w.1 != v.1)).count();
        println!("  {what} near {p:?}: marks changed {marked}, drawings changed {drawn}, MISSED {missed} of {}", now.len());
        was = now;
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("save");
    let hours: u64 = std::env::args().nth(2).map_or(0, |v| v.parse().unwrap());
    let mut w = World::read_save(&path).expect("load");
    let pal = nd_procgen::palette::default_palette();
    println!("{path}: half {} lots {} segs {} buildings {}", w.landscape.land_half(), w.lots.len(), w.roads.alive_segments().count(), w.buildings.len());
    if std::env::args().nth(3).is_some() {
        return edits(&mut w);
    }
    let mut tiles = LandscapeTiles::new(&w, pal, 8.0);
    parts(&w, &tiles);
    streets(&w);
    let a = Instant::now();
    let n = tiles.update(&w).len();
    println!("  update, nothing changed      {:7.1} ms ({n} tiles of {})", a.elapsed().as_secs_f64() * 1e3, tiles.len());
    if hours > 0 {
        let mut mind = nd_minds::HybridMind::new(Box::new(nd_minds::MockBackend::default()));
        let mut last = (0, 0, 0, 0, 0);
        for k in 0..hours * 60 {
            w.tick(&mut mind);
            w.drain_events();
            let key = (w.roads.version, w.ground.version(), w.lots.len(), nd_procgen::holes::holes_key(&w), w.cleared_ground_key());
            if key != last {
                let what = [key.0 != last.0, key.1 != last.1, key.2 != last.2, key.3 != last.3, key.4 != last.4];
                last = key;
                let a = Instant::now();
                let n = tiles.update(&w).len();
                println!("  tick {k}: roads/ground/lots/holes/cleared {what:?} {n} tiles {:.1} ms", a.elapsed().as_secs_f64() * 1e3);
            }
        }
    }
    if hours == 0 {
        use nd_sim::Vec2;
        for x in [-1400.0f32, -1270.0] {
            let a = Instant::now();
            w.add_gesture(nd_sim::Gesture::Road { points: vec![Vec2::new(x, -1050.0), Vec2::new(x + 60.0, -1030.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: nd_sim::roads::RoadKind::Street, elevation: Vec::new(), car_only: None });
            let r = w.implement();
            println!("  road laid {:.0} ms", a.elapsed().as_secs_f64() * 1e3);
            let _ = r;
            let a = Instant::now();
            let n = tiles.update(&w).len();
            println!("  update {:7.1} ms ({n} tiles of {})", a.elapsed().as_secs_f64() * 1e3, tiles.len());
        }
    }
}
