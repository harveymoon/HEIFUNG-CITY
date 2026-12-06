//! [r30-ringlots] (PT31-30) Parcels round ring roads in a saved city as it
//! loads: parcels and usable (home-zonable) area within each group of rings
//! and over the whole map, parcels with zoning planned, what covers the
//! bands between nested rings, the Zone tool's hover cost where there is no
//! parcel, and (this branch only) the time of a whole cut with and without
//! the per-chunk refill.
//! `cargo run --profile fast -p nd_sim --features probes --example r30_ringlots_probe -- <save.ron>...`
use glam::Vec2;
use nd_sim::World;
use std::time::Instant;

fn load(path: &str) -> World {
    let mut text = String::new();
    let bytes = std::fs::read(path).expect("read");
    if bytes.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut text).expect("gunzip");
    } else {
        text = String::from_utf8(bytes).expect("utf8");
    }
    World::from_ron(&text).expect("load")
}

fn stats(w: &World, within: impl Fn(Vec2) -> bool) -> (usize, f32, usize, f32) {
    let ps: Vec<_> = w.parcels.parcels.iter().filter(|p| within(p.center)).collect();
    let usable: Vec<_> = ps.iter().filter(|p| p.path_frontage && !p.rough && !p.under_deck).collect();
    (ps.len(), ps.iter().map(|p| p.area).sum(), usable.len(), usable.iter().map(|p| p.area).sum())
}

/// What lies at `p`: a parcel, a road's surface, or the Zone tool's reason.
fn what_at(w: &World, p: Vec2) -> String {
    if w.parcels.at(p).is_some() {
        return "parcel".into();
    }
    if let Some((sid, _, q)) = w.roads.nearest_where(p, |_| true) {
        if q.distance(p) <= w.roads.segment(sid).half_width() + 0.5 {
            return "road surface".into();
        }
    }
    if let Some(y) = w.no_parcel_why(p) {
        return y.to_string();
    }
    // No reason given: say what the ground is.
    if let Some((sid, _, q)) = w.roads.nearest_where(p, |_| true) {
        let s = w.roads.segment(sid);
        if q.distance(p) <= s.half_width() + nd_sim::zoning::SIDEWALK + 0.5 {
            return "none: sidewalk".into();
        }
        if q.distance(p) <= s.corridor_half_width() + 0.5 {
            return "none: road corridor (verge)".into();
        }
    }
    if w.roads.nodes.iter().any(|n| n.segments.len() >= 3 && n.pos.distance(p) < 30.0) {
        return "none: within 30 m of a junction".into();
    }
    if w.lots.values().any(|l| nd_sim::zoning::point_in_polygon(p, &l.polygon)) {
        return "none: on a lot".into();
    }
    if std::env::var_os("PROBE_DUMP").is_some() {
        eprintln!("unexplained at ({:.1},{:.1})", p.x, p.y);
    }
    "none: other".into()
}

/// `PROBE_SPOT=x,y`: the roads round a point and what the ground is.
fn spot(w: &World) {
    let Some(v) = std::env::var("PROBE_SPOT").ok() else { return };
    for xy in v.split(';') {
        let mut it = xy.split(',').map(|t| t.trim().parse::<f32>().unwrap_or(0.0));
        let p = Vec2::new(it.next().unwrap_or(0.0), it.next().unwrap_or(0.0));
        println!("  spot ({:.0},{:.0}): {} water {} owned {} parcels within 60 m {}", p.x, p.y, what_at(w, p), w.landscape.is_water(p), w.landscape.owns(p), w.parcels.parcels.iter().filter(|q| q.center.distance(p) < 60.0).count());
        let (lo, hi) = (p - Vec2::splat(90.0), p + Vec2::splat(90.0));
        for sid in w.roads.segments_in_box(lo, hi) {
            let s = w.roads.segment(sid);
            let (a, b) = w.roads.segment_points(sid);
            println!("    seg {:?} {:?} {}+{} ({:.0},{:.0})-({:.0},{:.0}) lvl {:.1}/{:.1} bridge {} viaduct {} tunnel {} ring {} ramp {} rail {} fronts_nothing {}", sid, s.kind, s.lanes_fwd, s.lanes_bwd, a.x, a.y, b.x, b.y, w.roads.node(s.a).level, w.roads.node(s.b).level, s.bridge, s.viaduct, s.tunnel, s.ring, s.ramp, s.is_rail(), s.fronts_nothing());
        }
    }
}

fn main() {
    for path in std::env::args().skip(1) {
        println!("== {path}");
        let t = Instant::now();
        let w = load(&path);
        spot(&w);
        if std::env::var_os("PROBE_SPOT_ONLY").is_some() {
            continue;
        }
        println!("  load {:.1} s; migrations {:?}", t.elapsed().as_secs_f64(), w.load_report.as_ref().map(|r| r.migrations.clone()));
        // Groups of rings sharing a centre (nested), each with its radii.
        let mut groups: Vec<(Vec2, Vec<f32>)> = Vec::new();
        for r in &w.roads.rings {
            match groups.iter_mut().find(|g| g.0.distance(r.center) < 10.0) {
                Some(g) => g.1.push(r.radius),
                None => groups.push((r.center, vec![r.radius])),
            }
        }
        for g in &mut groups {
            g.1.sort_by(f32::total_cmp);
        }
        groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(b.1.last().unwrap().total_cmp(a.1.last().unwrap())));
        let mut tot = (0usize, 0f32, 0usize, 0f32);
        for (c, radii) in &groups {
            let r = *radii.last().unwrap();
            let s = stats(&w, |p| p.distance(*c) < r + 70.0);
            tot = (tot.0 + s.0, tot.1 + s.1, tot.2 + s.2, tot.3 + s.3);
            if radii.len() >= 2 {
                println!("  rings x{} at ({:.0},{:.0}) r {:?}: parcels {}, usable {} ({:.0} m2)", radii.len(), c.x, c.y, radii.iter().map(|r| r.round()).collect::<Vec<_>>(), s.0, s.2, s.3);
                // Each band between two rings: what covers it.
                for pair in radii.windows(2) {
                    let (r0, r1) = (pair[0], pair[1]);
                    let mut counts: Vec<(String, usize)> = Vec::new();
                    let mut n = 0;
                    for k in 1..=4 {
                        let rr = r0 + (r1 - r0) * k as f32 / 5.0;
                        for a in 0..72 {
                            let p = *c + Vec2::from_angle(a as f32 / 72.0 * std::f32::consts::TAU) * rr;
                            let what = what_at(&w, p);
                            n += 1;
                            match counts.iter_mut().find(|(k, _)| *k == what) {
                                Some(e) => e.1 += 1,
                                None => counts.push((what, 1)),
                            }
                        }
                    }
                    counts.sort_by(|a, b| b.1.cmp(&a.1));
                    println!("    band r {:.0}-{:.0} ({n} points): {}", r0, r1, counts.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join("; "));
                }
            }
        }
        println!("  round all {} ring groups: parcels {}, usable {} ({:.0} m2)", groups.len(), tot.0, tot.2, tot.3);
        let a = stats(&w, |_| true);
        let zoned = w.parcels.parcels.iter().filter(|p| p.land_use.is_some()).count();
        println!("  whole map: parcels {}, usable {} ({:.0} m2), all parcel area {:.0} m2, with zoning planned {}", a.0, a.2, a.3, a.1, zoned);
        println!("  lots {}, buildings {}", w.lots.len(), w.buildings.len());
        for q in [Vec2::new(-733.0, -1360.0), Vec2::new(-700.0, -1300.0)] {
            println!("  at ({:.0},{:.0}): {}", q.x, q.y, what_at(&w, q));
        }
        // The Zone tool's hover where no parcel is, near a street: a new
        // 48 m cell each time (a cache miss on this branch), then the same
        // point again (a hit).
        let h = w.parcel_half();
        let mut pts = Vec::new();
        let mut y = -h + 24.0;
        while y < h && pts.len() < 300 {
            let mut x = -h + 24.0;
            while x < h && pts.len() < 300 {
                let p = Vec2::new(x, y);
                if w.parcels.at(p).is_none() && w.roads.nearest_where(p, |_| true).is_some_and(|(_, _, q)| q.distance(p) < 60.0) {
                    pts.push(p);
                }
                x += 48.0 * 3.0;
            }
            y += 48.0 * 3.0;
        }
        let mut miss = Vec::new();
        let mut hit = Vec::new();
        for p in &pts {
            let t = Instant::now();
            let _ = w.no_parcel_why(*p);
            miss.push(t.elapsed().as_secs_f64() * 1000.0);
            let t = Instant::now();
            let _ = w.no_parcel_why(*p);
            hit.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        if !miss.is_empty() {
            let first = miss[0];
            let rest = &miss[1..];
            let mean = |v: &[f64]| if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 };
            let max = rest.iter().cloned().fold(0.0, f64::max);
            println!("  hover where no parcel ({} points): first {:.1} ms, new cell mean {:.2} ms max {:.1} ms, same point again mean {:.3} ms", pts.len(), first, mean(rest), max, mean(&hit));
            let slow = miss.iter().filter(|&&m| m > 16.0).count();
            let mut worst: Vec<(f64, Vec2)> = miss.iter().copied().zip(pts.iter().copied()).collect();
            worst.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!("    over 16 ms: {slow}; slowest {}", worst.iter().take(4).map(|(m, p)| format!("{m:.0} ms at ({:.0},{:.0})", p.x, p.y)).collect::<Vec<_>>().join(", "));
        }
        // BRANCH-ONLY-BEGIN
        {
            use std::sync::atomic::Ordering;
            let t = Instant::now();
            let polys = w.landscape.water_polygons();
            let t_polys = t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            let water = if w.landscape.is_flat() { nd_sim::zoning::WaterMask::default() } else { nd_sim::zoning::WaterMask::new(&polys) };
            println!("  water mask: outlines {:.1} ms ({} outlines), mask {:.1} ms", t_polys, polys.len(), t.elapsed().as_secs_f64() * 1000.0);
            let clip = Some((Vec2::splat(-h), Vec2::splat(h)));
            let shore = w.shore.reach_water.then_some(nd_sim::zoning::SHORE_REACH);
            let mut fresh = Vec::new();
            for off in [true, false, true, false] {
                nd_sim::zoning::GAP_REFILL_OFF.store(off, Ordering::Relaxed);
                nd_sim::zoning::GAP_REFILLS.store(0, Ordering::Relaxed);
                let t = Instant::now();
                let cut = nd_sim::zoning::cut_parcels_uncached(&w.roads, &water, clip, shore);
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let area: f32 = cut.iter().map(|p| p.area).sum();
                if !off {
                    fresh = cut.clone();
                }
                println!("  whole cut, refill {}: {:.0} ms, {} parcels, {:.0} m2, chunks refilled {}", if off { "off" } else { "on " }, ms, cut.len(), area, nd_sim::zoning::GAP_REFILLS.load(Ordering::Relaxed));
            }
            nd_sim::zoning::GAP_REFILL_OFF.store(false, Ordering::Relaxed);
            // Land within reach of a road that no parcel or lot covers,
            // over the whole map, by the reason the Zone tool gives.
            let t = Instant::now();
            let lots: Vec<&[Vec2]> = w.lots.values().map(|l| l.polygon.as_slice()).collect();
            let covered: Vec<&[Vec2]> = w.parcels.parcels.iter().map(|p| p.polygon.as_slice()).chain(lots).collect();
            let gaps = nd_sim::zoning::parcel_gaps(&w.roads, &water, clip, shore, &covered, None);
            let mut by: Vec<(String, usize, f32)> = Vec::new();
            let mut bare_total = (0f32, 0f32);
            for g in &gaps {
                // What the Zone tool says inside it (a station, a tile not
                // bought and the water come first).
                let at = nd_sim::zoning::inner_center(&g.outline);
                let said = if nd_sim::zoning::point_in_polygon(at, &g.outline) { what_at(&w, at) } else { format!("(no point inside) {}", g.why) };
                match by.iter_mut().find(|b| b.0 == said) {
                    Some(b) => {
                        b.1 += 1;
                        b.2 += g.area;
                    }
                    None => by.push((said.clone(), 1, g.area)),
                }
                if said.contains("without parcels") {
                    let deck = w.deck_cap_of(&g.outline) == Some(0) || w.pillars_on(&g.outline);
                    // Would a whole cut of today's roads parcel it? (Then
                    // a local recut left it bare.)
                    let covered = fresh.iter().filter(|p| nd_sim::zoning::point_in_polygon(at, &p.polygon)).count();
                    bare_total.0 += g.area;
                    if covered > 0 {
                        bare_total.1 += g.area;
                    }
                    println!("    bare land {:.0} m2, inside at ({:.0},{:.0}){}; a whole cut puts {} parcel(s) there", g.area, at.x, at.y, if deck { " under a low deck" } else { "" }, covered);
                }
            }
            println!("  bare land (Zone tool: 'a road change left without parcels'): {:.0} m2, of which a whole cut would parcel {:.0} m2", bare_total.0, bare_total.1);
            println!("  land with no parcel, whole map ({:.1} s): {}", t.elapsed().as_secs_f64(), by.iter().map(|(k, n, a)| format!("{n} x {k} ({a:.0} m2)")).collect::<Vec<_>>().join("; "));
        }
        // BRANCH-ONLY-END
    }
}
