//! [r22-hills] Where the steep hills of a save are, and what the Topology
//! aware draw method (`World::hill_route_along`) gives up each of them.
//!
//! `cargo run --profile fast -p nd_sim --example topology_probe -- <save> [half] [step]`
//! scans the land (±half, default 2500 m, every `step` m, default 50) for
//! the steepest 250 m legs on dry land and tries a local street, an avenue
//! and a path up the ten steepest.
//! `... -- <save> leg x0 y0 x1 y1` tries one leg.

use nd_sim::roads::RoadKind;
use nd_sim::{Vec2, World};

fn try_leg(w: &World, p: Vec2, q: Vec2) {
    let land = &w.landscape;
    println!("leg ({:.0},{:.0}) {:.0} m -> ({:.0},{:.0}) {:.0} m, {:.0} m apart, land climbs {:.0}% at most", p.x, p.y, land.height(p), q.x, q.y, land.height(q), p.distance(q), w.land_climb(p, q) * 100.0);
    for (name, kind, f, b) in [("local street", RoadKind::Street, 1u8, 1u8), ("avenue", RoadKind::Street, 2, 2), ("path", RoadKind::Path, 0, 0)] {
        let t = std::time::Instant::now();
        let r = w.hill_route_along(&[p, q], &[0.0, 0.0], nd_sim::roads::WaySpec::new(kind, f, b, None));
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        match r {
            None => println!("  {name}: none needed ({ms:.0} ms); straight refused: {:?}", w.road_refusal(&[p, q], &[0.0, 0.0], nd_sim::roads::WaySpec::new(kind, f, b, None))),
            Some(Ok(r)) => {
                println!("  {name}: {} ({} points, {ms:.0} ms)", r.summary(), r.points.len());
                println!("     refused as laid: {:?}", w.road_refusal(&r.points, &r.levels, nd_sim::roads::WaySpec::new(kind, f, b, None)));
            }
            Some(Err(why)) => println!("  {name}: NO ROUTE ({ms:.0} ms): {why}"),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = World::read_save(&a[1]).expect("load");
    // `... -- <save> grades x y r`: the steepest any built street piece
    // within r of (x, y) climbs, as the network laid it.
    if a.get(2).map(String::as_str) == Some("grades") {
        let n = |i: usize| a[i].parse::<f32>().unwrap();
        let (c, r) = (Vec2::new(n(3), n(4)), n(5));
        let mut worst = (0.0f32, 0usize, 0usize, 0.0f32);
        for (sid, s) in w.roads.alive_segments() {
            let (p, q) = w.roads.segment_points(sid);
            if p.distance(c) > r && q.distance(c) > r {
                continue;
            }
            let len = p.distance(q).max(0.1);
            let g = (w.road_height(sid, 1.0) - w.road_height(sid, 0.0)).abs() / len;
            let off = [0.0f32, 1.0].iter().map(|&t| (w.road_height(sid, t) - w.landscape.height(p.lerp(q, t))).abs()).fold(0.0, f32::max);
            worst.1 += 1;
            if g > worst.0 {
                worst = (g, worst.1, sid.0 as usize, off);
            }
            let _ = s;
        }
        println!("{} pieces; steepest s{} climbs {:.1}% (ends {:.1} m off the land)", worst.1, worst.2, worst.0 * 100.0, worst.3);
        return;
    }
    if a.get(2).map(String::as_str) == Some("leg") {
        let n = |i: usize| a[i].parse::<f32>().unwrap();
        try_leg(&w, Vec2::new(n(3), n(4)), Vec2::new(n(5), n(6)));
        return;
    }
    let half: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(2500.0);
    let step: f32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(50.0);
    let land = &w.landscape;
    let mut legs: Vec<(f32, Vec2, Vec2)> = Vec::new();
    let mut y = -half;
    while y <= half {
        let mut x = -half;
        while x <= half {
            let p = Vec2::new(x, y);
            if !land.is_water(p) {
                for d in [Vec2::new(250.0, 0.0), Vec2::new(0.0, 250.0), Vec2::new(177.0, 177.0), Vec2::new(177.0, -177.0)] {
                    let q = p + d;
                    if land.is_water(q) {
                        continue;
                    }
                    let rise = (land.height(q) - land.height(p)).abs();
                    legs.push((rise, p, q));
                }
            }
            x += step;
        }
        y += step;
    }
    legs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut picked: Vec<(f32, Vec2, Vec2)> = Vec::new();
    for l in legs {
        if picked.iter().all(|p| p.1.distance(l.1) > 400.0) {
            picked.push(l);
        }
        if picked.len() >= 10 {
            break;
        }
    }
    for (rise, p, q) in picked {
        println!("--- rise {rise:.0} m over 250 m");
        try_leg(&w, p, q);
    }
}
