//! [r30-water] Water probe (not part of the game).
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r30_water_probe -- <cmd> ...`
//! - `maps <out_dir> <site.hfsite>...`: the game's water on each site under
//!   the water rules 2 (before) and 3 (after) as PPM pictures (sea blue,
//!   lake green, river cyan, stream light, land grey), and the counts.
//! - `port <save.ron> [stores_dir]`: load a save (its migrations run), then
//!   try a shipping port along every shore point of its river water; the
//!   first that works and the refusals counted.
//! - `lots <save.ron> [stores_dir]`: cut the parcels afresh against the old
//!   (stair-stepped, sites only) and the new water outlines: waterside
//!   parcels, slivers, shards, how far their shore side is from the drawn
//!   waterline, area over the water.
use nd_sim::landscape::site::SiteWater;
use nd_sim::landscape::WaterKind;
use nd_sim::ports::{Port, PortKind};
use nd_sim::zoning::{generate_parcels_with, Parcel, WaterMask};
use nd_sim::{Vec2, World};
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("maps") => maps(&args[2], &args[3..]),
        Some("port") => port(&load(&args[2], args.get(3))),
        Some("lots") => lots(&load(&args[2], args.get(3))),
        _ => eprintln!("usage: maps <out_dir> <site>... | port <save> [stores] | lots <save> [stores]"),
    }
}

fn load(path: &str, stores: Option<&String>) -> World {
    let t = std::time::Instant::now();
    let bytes = std::fs::read(path).expect("read save");
    let dirs: Vec<std::path::PathBuf> = stores.map(|s| vec![std::path::PathBuf::from(s)]).unwrap_or_default();
    let w = World::from_save_bytes_with(&bytes, &dirs).expect("load");
    println!("loaded {path} in {:.1} s: pop {}, lots {}, version {}", t.elapsed().as_secs_f32(), w.citizens.len(), w.lots.len(), w.version);
    if let Some(r) = &w.load_report {
        println!("  migrations: {:?}", r.migrations);
    }
    if let Some(s) = w.landscape.site_ground() {
        println!("  site {} rules {}; {} rivers, {} lakes", s.label, s.rules, w.landscape.rivers.len(), w.landscape.lakes.len());
        for n in &s.notes {
            println!("  note: {n}");
        }
    }
    w
}

fn maps(out: &str, sites: &[String]) {
    std::fs::create_dir_all(out).ok();
    for path in sites {
        let bytes = std::fs::read(path).expect("site");
        let site = nd_sim::landscape::site_file::Site::from_bytes(&bytes).expect("site file");
        let name = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().to_string();
        let mut counts = Vec::new();
        for (tag, rules) in [("before", 2u32), ("after", 3)] {
            let w = SiteWater::of_rules(&site, rules);
            let n = w.n;
            let mut c = [0usize; 5];
            for &k in &w.kind {
                c[k as usize] += 1;
            }
            counts.push(c);
            // Site node (i, j) is east i, north j: the picture north up.
            let mut f = std::fs::File::create(format!("{out}/{name}_{tag}.ppm")).unwrap();
            write!(f, "P6\n{n} {n}\n255\n").unwrap();
            let mut px = Vec::with_capacity(n * n * 3);
            for row in (0..n).rev() {
                for i in 0..n {
                    let k = row * n + i;
                    let land = site.height.data[k];
                    let g = (90.0 + land.clamp(0.0, 120.0)).min(220.0) as u8;
                    let rgb = match w.kind[k] {
                        SiteWater::SEA => [30, 70, 160],
                        SiteWater::LAKE => [40, 150, 70],
                        SiteWater::RIVER => [40, 200, 230],
                        SiteWater::STREAM => [150, 220, 240],
                        _ => [g, g, g],
                    };
                    px.extend_from_slice(&rgb);
                }
            }
            f.write_all(&px).unwrap();
        }
        // The river lines a new game here gets (rules 3), in site metres
        // (east, north) for the picture.
        if let Ok(land) = nd_sim::landscape::Landscape::from_site(&bytes, &nd_sim::landscape::SiteStart::default()) {
            let mut f = std::fs::File::create(format!("{out}/{name}_lines.txt")).unwrap();
            for r in &land.rivers {
                let pts: Vec<String> = r.points.iter().map(|p| format!("{:.0},{:.0}", p.x, -p.y)).collect();
                writeln!(f, "{:.0} {}", r.width, pts.join(";")).unwrap();
            }
        }
        let ha = |c: usize| c as f32 * 100.0 / 10_000.0;
        println!("{name}: before sea {:.0} ha, lake {:.0} ha, river {:.0} ha, stream {:.0} ha | after sea {:.0} ha, lake {:.0} ha, river {:.0} ha, stream {:.0} ha", ha(counts[0][1]), ha(counts[0][2]), ha(counts[0][3]), ha(counts[0][4]), ha(counts[1][1]), ha(counts[1][2]), ha(counts[1][3]), ha(counts[1][4]));
    }
}

fn port(w: &World) {
    let land = &w.landscape;
    let half = land.land_half() - 60.0;
    let (mut tried, mut works, mut ok): (usize, usize, Vec<(Vec2, bool, f32)>) = (0, 0, Vec::new());
    let mut why: std::collections::BTreeMap<String, usize> = Default::default();
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    let step = 40.0;
    let mut reach = [0usize; 2];
    let mut y = -half;
    while y < half {
        let mut x = -half;
        while x < half {
            let p = Vec2::new(x, y);
            if let Some(s) = land.nearest_shore(p, 30.0) {
                if s.distance > 15.0 {
                    *kinds.entry(format!("{:?}", s.water.kind)).or_default() += 1;
                    if matches!(s.water.kind, WaterKind::River | WaterKind::Lake) && s.water.width > 200.0 {
                        tried += 1;
                        match Port::plan(PortKind::ShippingPort, p, land) {
                            Ok(port) => {
                                works += 1;
                                let out = land.water_route(port.berth, None).is_some();
                                reach[out as usize] += 1;
                                if ok.len() < 5 || (out && ok.iter().all(|(_, o, _)| !*o)) {
                                    ok.push((p, out, s.water.width));
                                }
                            }
                            Err(e) => *why.entry(e).or_default() += 1,
                        }
                    }
                }
            }
            x += step;
        }
        y += step;
    }
    println!("shore points by water: {kinds:?}");
    println!("shipping port tried at {tried} points by wide river/lake water; worked at {works}");
    println!("  of those, ships reach {} from off the map, {} not", reach[1], reach[0]);
    for (p, out, wd) in ok.iter().take(8) {
        println!("  works at ({:.0}, {:.0}), water {:.0} m wide, ships reach it from off the map: {out}", p.x, p.y, wd);
    }
    for (e, n) in why.iter().take(12) {
        println!("  refused {n}: {e}");
    }
    for (i, r) in land.rivers.iter().enumerate().filter(|(_, r)| r.width > 100.0) {
        println!("  river {i}: {:.0} m wide, current {:.2} m/s, {} points, {:?} -> {:?}", r.width, r.current, r.points.len(), r.points.first(), r.points.last());
    }
}

/// Numbers for the parcels cut against one set of water outlines.
fn measure(w: &World, polys: &[(Vec<Vec2>, Vec<Vec<Vec2>>)], tag: &str) {
    let land = &w.landscape;
    let mask = WaterMask::new(polys);
    let h = w.parcel_half();
    let shore = w.shore.reach_water.then_some(nd_sim::zoning::SHORE_REACH);
    let t = std::time::Instant::now();
    let parcels: Vec<Parcel> = generate_parcels_with(&w.roads, &mask, Some((Vec2::splat(-h), Vec2::splat(h))), shore);
    let cut_s = t.elapsed().as_secs_f32();
    let side: Vec<&Parcel> = parcels.iter().filter(|p| p.water_frontage > 0.5 || mask.touches(&p.polygon, 1.2)).collect();
    let perim = |p: &[Vec2]| (0..p.len()).map(|k| p[k].distance(p[(k + 1) % p.len()])).sum::<f32>();
    let slivers = side.iter().filter(|p| p.area >= 150.0 && 4.0 * std::f32::consts::PI * p.area / perim(&p.polygon).powi(2) < 0.2).count();
    let shards = side.iter().filter(|p| p.area < 150.0).count();
    if std::env::var_os("ND_SLIVERS").is_some() {
        for p in side.iter().filter(|p| p.area >= 150.0 && 4.0 * std::f32::consts::PI * p.area / perim(&p.polygon).powi(2) < 0.2) {
            let long = (0..p.polygon.len()).map(|k| p.polygon[k].distance(p.polygon[(k + 1) % p.polygon.len()])).fold(0.0, f32::max);
            println!("    sliver at ({:.0}, {:.0}): {:.0} m², {:.0} m long, ~{:.1} m deep, street {} awkward {} rough {}, water frontage {:.0} m", p.center.x, p.center.y, p.area, long, p.area / long.max(1.0), p.street_frontage, p.awkward, p.rough, p.water_frontage);
        }
    }
    // The shore side: vertices within 6 m of the drawn waterline.
    let (mut offs, mut wet_area, mut verts, mut front) = (Vec::new(), 0.0f32, 0usize, 0.0f32);
    let mut worst: Vec<(f32, Vec2, f32)> = Vec::new();
    let mut teeth = 0usize;
    for p in &side {
        verts += p.polygon.len();
        front += p.water_frontage;
        let m = p.polygon.len();
        for (k, q) in p.polygon.iter().enumerate() {
            let d = land.water_distance(*q);
            if d.abs() < 6.0 {
                offs.push(d);
                // A tooth: a sharp turn between two shore-side edges.
                let (a, c) = (p.polygon[(k + m - 1) % m], p.polygon[(k + 1) % m]);
                let (u, v) = ((*q - a).normalize_or_zero(), (c - *q).normalize_or_zero());
                if land.water_distance(a).abs() < 6.0 && land.water_distance(c).abs() < 6.0 && u.dot(v) < 35f32.to_radians().cos() {
                    teeth += 1;
                }
            }
        }
        // Area over the water: a 2 m grid inside the outline.
        let before = wet_area;
        let (lo, hi) = nd_sim::geom::bounds(&p.polygon);
        let mut y = lo.y + 1.0;
        while y < hi.y {
            let mut x = lo.x + 1.0;
            while x < hi.x {
                let q = Vec2::new(x, y);
                if nd_sim::geom::point_in_polygon(q, &p.polygon) && land.is_water(q) {
                    wet_area += 4.0;
                }
                x += 2.0;
            }
            y += 2.0;
        }
        worst.push((wet_area - before, p.center, p.area));
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    if std::env::var_os("ND_WORST").is_some() {
        for (a, c, ar) in worst.iter().take(8) {
            println!("    {a:.0} m² of a {ar:.0} m² parcel at ({:.0}, {:.0}) over the water", c.x, c.y);
        }
    }
    let n = offs.len().max(1) as f32;
    let mean_abs = offs.iter().map(|d| d.abs()).sum::<f32>() / n;
    let over = offs.iter().filter(|d| **d < -1.0).count();
    let gap = offs.iter().filter(|d| **d > 1.0).count();
    println!(
        "  {tag}: {} parcels ({cut_s:.1} s), waterside {} ({:.0} m of water frontage), slivers {slivers}, shards {shards}, {:.1} corners per 100 m of frontage, {teeth} saw teeth (turns over 35° on the shore side); shore-side corners {} off the drawn waterline by {:.2} m on average ({} over 1 m into the water, {} over 1 m short of it); {:.0} m² of waterside parcels over the water",
        parcels.len(),
        side.len(),
        front,
        verts as f32 * 100.0 / front.max(1.0),
        offs.len(),
        mean_abs,
        over,
        gap,
        wet_area
    );
}

fn lots(w: &World) {
    let land = &w.landscape;
    #[cfg(feature = "probes")]
    if let Some(old) = land.site_water_polygons_stair() {
        let v: usize = old.iter().map(|p| p.0.len() + p.1.iter().map(|h| h.len()).sum::<usize>()).sum();
        println!("  old outlines: {} pieces, {v} points", old.len());
        measure(w, &old, "before (stair-stepped outlines)");
    }
    let new = land.water_polygons();
    let v: usize = new.iter().map(|p| p.0.len() + p.1.iter().map(|h| h.len()).sum::<usize>()).sum();
    println!("  new outlines: {} pieces, {v} points", new.len());
    let bad = new.iter().filter(|p| p.0.len() < 3 || nd_sim::geom::self_intersects(&p.0)).count();
    println!("  new outlines dropped by the mask (crossing themselves): {bad}");
    if let Ok(at) = std::env::var("ND_AT") {
        let v: Vec<f32> = at.split(',').filter_map(|x| x.parse().ok()).collect();
        let q = Vec2::new(v[0], v[1]);
        println!("  at {q}: is_water {}, d {:.1}, new mask {}", land.is_water(q), land.water_distance(q), WaterMask::new(&new).contains(q));
        {
            use nd_sim::landscape::shoreline::*;
            let base = (q / 10.0).floor() * 10.0 - Vec2::splat(300.0);
            let v = |i: usize, j: usize| land.water_distance(base + Vec2::new(i as f32, j as f32) * 10.0);
            let rings = trace_block(0, 0, 60, 60, base, 10.0, &v);
            for r in &rings {
                let sm = smooth(r, base, base + Vec2::splat(600.0));
                println!("    traced ring {} pts area {:.0} (smoothed {} pts area {:.0}) holds the point {} / {}", r.pts.len(), area(&r.pts), sm.pts.len(), area(&sm.pts), nd_sim::geom::point_in_polygon(q, &r.pts), nd_sim::geom::point_in_polygon(q, &sm.pts));
            }
        }
        for l in land.site_shore_debug(q) {
            println!("    site block: {l}");
        }
        for (o, h) in &new {
            let (lo, hi) = nd_sim::geom::bounds(o);
            if q.x >= lo.x && q.y >= lo.y && q.x <= hi.x && q.y <= hi.y {
                println!("    poly {} pts, {} holes, inside {}, crosses itself {}, area {:.0}", o.len(), h.len(), nd_sim::geom::point_in_polygon(q, o), nd_sim::geom::self_intersects(o), nd_sim::landscape::shoreline::area(o));
            }
        }
    }
    measure(w, &new, if land.site_ground().is_some() { "after (smooth waterline)" } else { "generated map (outlines unchanged)" });
    // The lots as saved: how many front the water.
    let mask = WaterMask::new(&new);
    let saved = w.lots.values().filter(|l| mask.touches(&l.polygon, 1.2)).count();
    println!("  saved lots touching the water: {saved} of {}", w.lots.len());
}
