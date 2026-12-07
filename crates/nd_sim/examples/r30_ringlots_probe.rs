//! [r30-ringlots] (PT31-30) Parcels round ring roads in a saved city as it
//! loads: parcels and usable (home-zonable) area within each group of rings
//! and over the whole map, parcels with zoning planned, what covers the
//! bands between nested rings, the Zone tool's hover cost where there is no
//! parcel (uncached, and with the app's cache), the bare land a whole cut
//! would parcel, and (`PROBE_EDITS=n`) road edits on copies of the city
//! with the bare land each leaves.
//! `cargo run --profile fast -p nd_sim --features probes --example r30_ringlots_probe -- <save.ron>...`
use glam::Vec2;
use nd_sim::World;
use std::time::Instant;

fn load(path: &str) -> World {
    // As the game loads it: a real-place save finds its `sites/` beside it.
    World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"))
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
        if std::env::var_os("PROBE_EDIT_ONLY").is_some() {
            recut_edits(w);
            continue;
        }
        println!("  load {:.1} s; migrations {:?}; relay {:?}", t.elapsed().as_secs_f64(), w.load_report.as_ref().map(|r| r.migrations.clone()), w.load_report.as_ref().and_then(|r| r.relay.as_ref().map(|x| x.line())));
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
        let crossed: Vec<&nd_sim::zoning::Parcel> = w.parcels.parcels.iter().filter(|p| nd_sim::geom::self_intersects(&p.polygon)).collect();
        println!("  self-crossing parcel outlines: {} ({:.0} m2){}", crossed.len(), crossed.iter().map(|p| p.area).sum::<f32>(), crossed.iter().take(5).map(|p| format!(" ({:.0},{:.0}) {} pts", p.center.x, p.center.y, p.polygon.len())).collect::<String>());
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
            let polys = w.landscape.water_polygons();
            let water = if w.landscape.is_flat() { nd_sim::zoning::WaterMask::default() } else { nd_sim::zoning::WaterMask::new(&polys) };
            let clip = Some((Vec2::splat(-h), Vec2::splat(h)));
            let shore = w.shore.reach_water.then_some(nd_sim::zoning::SHORE_REACH);
            // The hover with the app's cache (kept outside the World), as
            // the screen asks it every frame while the sim publishes a new
            // copy of the world after every batch: the copy changes
            // nothing the cache is keyed on.
            let cache = nd_sim::zoning::GapCache::default();
            let mut miss = Vec::new();
            let mut hit = Vec::new();
            for p in &pts {
                let t = Instant::now();
                let _ = w.no_parcel_why_cached(*p, &cache);
                miss.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            let copy = w.clone();
            for p in pts.iter().rev().take(20) {
                let t = Instant::now();
                let _ = copy.no_parcel_why_cached(*p, &cache);
                hit.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            if !miss.is_empty() {
                let mean = |v: &[f64]| if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 };
                let mut sorted = miss.clone();
                sorted.sort_by(f64::total_cmp);
                println!("  hover, app cache: new cell mean {:.2} ms p95 {:.1} ms max {:.1} ms; recent cell on the next batch's copy mean {:.3} ms max {:.3} ms", mean(&miss), sorted[sorted.len() * 95 / 100], sorted.last().unwrap(), mean(&hit), hit.iter().cloned().fold(0.0, f64::max));
            }
            // Land within reach of a road that no parcel or lot covers,
            // over the whole map, by the reason the Zone tool gives.
            let t = Instant::now();
            let fresh = nd_sim::zoning::generate_parcels_with(&w.roads, &water, clip, shore);
            let lots: Vec<&[Vec2]> = w.lots.values().map(|l| l.polygon.as_slice()).collect();
            let covered: Vec<&[Vec2]> = w.parcels.parcels.iter().map(|p| p.polygon.as_slice()).chain(lots).collect();
            let gaps = nd_sim::zoning::parcel_gaps(&w.roads, &water, clip, shore, &covered, None);
            let mut by: Vec<(String, usize, f32)> = Vec::new();
            let mut bare_total = (0f32, 0f32);
            for g in &gaps {
                let at = nd_sim::zoning::inner_center(&g.outline);
                let said = if nd_sim::zoning::point_in_polygon(at, &g.outline) { what_at(&w, at) } else { format!("(no point inside) {}", g.why) };
                match by.iter_mut().find(|b| b.0 == said) {
                    Some(b) => {
                        b.1 += 1;
                        b.2 += g.area;
                    }
                    None => by.push((said.clone(), 1, g.area)),
                }
                if said == nd_sim::zoning::GAP_RECUT {
                    let deck = w.deck_cap_of(&g.outline) == Some(0) || w.pillars_on(&g.outline);
                    let covered = fresh.iter().filter(|p| nd_sim::zoning::point_in_polygon(at, &p.polygon)).count();
                    bare_total.0 += g.area;
                    if covered > 0 {
                        bare_total.1 += g.area;
                    }
                    println!("    bare land {:.0} m2, inside at ({:.0},{:.0}){}; a whole cut puts {} parcel(s) there", g.area, at.x, at.y, if deck { " under a low deck" } else { "" }, covered);
                }
            }
            println!("  bare land (Zone tool: no parcels cut here yet): {:.0} m2, of which a whole cut would parcel {:.0} m2", bare_total.0, bare_total.1);
            // What the load step added (parcels on land the tool called bare).
            if let Some(r) = &w.load_report {
                println!("  load step ran: {}", r.migrations.contains(&"parcels on land a recut left bare"));
            }
            println!("  land with no parcel, whole map ({:.1} s): {}", t.elapsed().as_secs_f64(), by.iter().map(|(k, n, a)| format!("{n} x {k} ({a:.0} m2)")).collect::<Vec<_>>().join("; "));
        }
        // BRANCH-ONLY-END
        if std::env::var_os("PROBE_EDITS").is_some() {
            recut_edits(w);
        }
    }
}

/// Land a whole cut of today's roads parcels that no parcel or lot covers,
/// sampled every 4 m in the box `lo`..`hi` (m2).
fn bare_in(w: &World, lo: Vec2, hi: Vec2) -> f32 {
    let h = w.parcel_half();
    let polys = w.landscape.water_polygons();
    let water = if w.landscape.is_flat() { nd_sim::zoning::WaterMask::default() } else { nd_sim::zoning::WaterMask::new(&polys) };
    let shore = w.shore.reach_water.then_some(nd_sim::zoning::SHORE_REACH);
    let fresh = nd_sim::zoning::generate_parcels_with(&w.roads, &water, Some((Vec2::splat(-h), Vec2::splat(h))), shore);
    let inb = |o: &[Vec2]| o.iter().any(|v| v.x >= lo.x - 80.0 && v.y >= lo.y - 80.0 && v.x <= hi.x + 80.0 && v.y <= hi.y + 80.0);
    let fresh: Vec<&Vec<Vec2>> = fresh.iter().map(|p| &p.polygon).filter(|o| inb(o)).collect();
    let lots: Vec<&Vec<Vec2>> = w.lots.values().map(|l| &l.polygon).filter(|o| inb(o)).collect();
    let mut n = 0;
    let mut y = lo.y;
    while y < hi.y {
        let mut x = lo.x;
        while x < hi.x {
            let p = Vec2::new(x, y);
            let pip = |o: &&Vec<Vec2>| nd_sim::zoning::point_in_polygon(p, o);
            if fresh.iter().any(pip) && w.parcels.at(p).is_none() && !w.under_facility(p) && !lots.iter().any(pip) {
                n += 1;
            }
            x += 4.0;
        }
        y += 4.0;
    }
    if std::env::var_os("PROBE_BARE_DUMP").is_some() {
        // BRANCH-ONLY-BEGIN
        let lots: Vec<&[Vec2]> = w.lots.values().map(|l| l.polygon.as_slice()).collect();
        let covered: Vec<&[Vec2]> = w.parcels.parcels.iter().map(|p| p.polygon.as_slice()).chain(lots).collect();
        for g in nd_sim::zoning::parcel_gaps(&w.roads, &water, Some((Vec2::splat(-h), Vec2::splat(h))), shore, &covered, Some((lo, hi))) {
            if g.area >= 100.0 {
                let c = nd_sim::zoning::inner_center(&g.outline);
                let (a, b) = nd_sim::geom::bounds(&g.outline);
                let deck = w.deck_cap_of(&g.outline) == Some(0) || w.pillars_on(&g.outline);
                println!("      gap {:.0} m2 at ({:.0},{:.0}) box ({:.0},{:.0})-({:.0},{:.0}){}: {} / tool says {:?}", g.area, c.x, c.y, a.x, a.y, b.x, b.y, if deck { " UNDER A LOW DECK" } else { "" }, g.why, w.no_parcel_why(c));
            }
        }
        // BRANCH-ONLY-END
    }
    n as f32 * 16.0
}

/// `PROBE_EDITS=n`: road edits at `n` streets spread over the city, each
/// on a copy of the loaded city: a 45 m dead-end street into the block
/// (then taken away again), or a roundabout at a crossroads. The bare land
/// (a whole cut parcels it, no parcel or lot covers it) round each edit
/// before and after.
fn recut_edits(w: World) {
    let n: usize = std::env::var("PROBE_EDITS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    let mut streets: Vec<(nd_sim::roads::SegmentId, Vec2, Vec2)> = w
        .roads
        .alive_segments()
        .filter(|(sid, s)| s.is_street() && !s.ring && !s.bridge && !s.viaduct && !s.tunnel && !s.ramp && !s.fronts_nothing() && !w.roads.spans_lots(*sid))
        .map(|(sid, _)| {
            let (a, b) = w.roads.segment_points(sid);
            (sid, a, b)
        })
        .filter(|(_, a, b)| a.distance(*b) > 50.0)
        .collect();
    streets.sort_by(|x, y| (x.1.x, x.1.y).partial_cmp(&(y.1.x, y.1.y)).unwrap());
    let crossroads: Vec<Vec2> = {
        let mut v: Vec<Vec2> = w.roads.nodes.iter().filter(|nd| nd.segments.len() == 4 && nd.segments.iter().all(|&s| w.roads.segment(s).is_street() && !w.roads.segment(s).ring)).map(|nd| nd.pos).collect();
        v.sort_by(|a, b| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap());
        v
    };
    // `PROBE_TWISTED=1`: the dead ends go from the street nearest each
    // self-crossing parcel into it (a recut then takes it).
    if std::env::var_os("PROBE_TWISTED").is_some() {
        let mut twisted: Vec<Vec2> = w.parcels.parcels.iter().filter(|p| nd_sim::geom::self_intersects(&p.polygon)).map(|p| p.center).collect();
        twisted.sort_by(|a, b| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap());
        streets = twisted
            .iter()
            .filter_map(|&c| {
                let (sid, _, q) = w.roads.nearest_where(c, |s| s.is_street() && !s.ring && !s.bridge && !s.viaduct && !s.tunnel)?;
                let d = (c - q).normalize_or_zero();
                // A segment `a`-`b` whose mid point is `q` and whose side
                // points at the parcel.
                let t = Vec2::new(d.y, -d.x);
                Some((sid, q - t * 10.0, q + t * 10.0))
            })
            .collect();
    }
    let mut tot = [0f32; 3];
    let mut done = 0;
    for k in 0..n {
        let Some(&(sid, a, b)) = streets.get(k * streets.len().max(1) / n.max(1)) else { break };
        if std::env::var("PROBE_EDIT_ONLY").ok().is_some_and(|v| v != k.to_string()) {
            continue;
        }
        let hw = w.roads.segment(sid).half_width();
        let mid = a.lerp(b, 0.5);
        let side = Vec2::new(-(b - a).y, (b - a).x).normalize_or_zero();
        let start = mid + side * (hw + 0.5);
        let end = mid + side * (hw + 45.0);
        let (lo, hi) = (mid - Vec2::splat(160.0), mid + Vec2::splat(160.0));
        let mut c = w.clone();
        let before = bare_in(&c, lo, hi);
        let segs = c.roads.alive_segments().count();
        let t = Instant::now();
        let g = c.add_road(&[mid, end], 1, 1);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let _ = start;
        if c.roads.alive_segments().count() == segs {
            println!("    edit {k}: dead end at ({:.0},{:.0}) refused", mid.x, mid.y);
            continue;
        }
        let added = bare_in(&c, lo, hi);
        c.remove_gesture(g);
        c.implement();
        let removed = bare_in(&c, lo, hi);
        println!("    edit {k}: dead end at ({:.0},{:.0}) ({ms:.0} ms): bare {before:.0} -> {added:.0} m2 with it, {removed:.0} m2 once taken away", mid.x, mid.y);
        tot[0] += before;
        tot[1] += added;
        tot[2] += removed;
        done += 1;
    }
    let mut rb = [0f32; 2];
    for k in 0..(n / 2) {
        let Some(&p) = crossroads.get(k * crossroads.len().max(1) / (n / 2).max(1)) else { break };
        let (lo, hi) = (p - Vec2::splat(160.0), p + Vec2::splat(160.0));
        let mut c = w.clone();
        let before = bare_in(&c, lo, hi);
        if c.add_roundabout(p, 20.0, 1).is_err() {
            println!("    roundabout {k} at ({:.0},{:.0}) refused", p.x, p.y);
            continue;
        }
        c.implement();
        let after = bare_in(&c, lo, hi);
        println!("    roundabout {k} at ({:.0},{:.0}): bare {before:.0} -> {after:.0} m2", p.x, p.y);
        rb[0] += before;
        rb[1] += after;
    }
    println!("  edits: {done} dead ends: bare {:.0} -> {:.0} m2 with them -> {:.0} m2 taken away; roundabouts: bare {:.0} -> {:.0} m2", tot[0], tot[1], tot[2], rb[0], rb[1]);
}
