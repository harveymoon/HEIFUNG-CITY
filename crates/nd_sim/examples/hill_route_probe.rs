//! [r19-hills] The way up a hill (`World::hill_route`) and the tunnel
//! offer, measured on a save or a generated mountain map.
//!
//! `cargo run --profile fast -p nd_sim --example hill_route_probe -- save <path> x0 y0 x1 y1`
//! `cargo run --profile fast -p nd_sim --example hill_route_probe -- gen <seed> x0 y0 x1 y1`
//! (gen: river valley, relief 1). Prints, for a local street, an avenue, a
//! highway and a path: whether a route is needed, its summary, points and
//! search time; and the tunnel, if one is offered.

use nd_sim::roads::RoadKind;
use nd_sim::{Vec2, World};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |i: usize| a.get(i).and_then(|s| s.parse::<f32>().ok()).expect("x0 y0 x1 y1");
    let w = match a.get(1).map(String::as_str) {
        Some("save") => World::read_save(&a[2]).expect("load"),
        _ => {
            let seed: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(11);
            let mut land = nd_sim::LandscapeParams::preset(nd_sim::landscape::LandscapePreset::RiverValley, seed);
            land.relief = 1.0;
            World::new(nd_sim::WorldConfig { landscape: land, ..Default::default() })
        }
    };
    let (p, q) = (Vec2::new(num(3), num(4)), Vec2::new(num(5), num(6)));
    println!("from {p:?} ({:.0} m) to {q:?} ({:.0} m), {:.0} m apart; land climbs {:.0}%", w.landscape.height(p), w.landscape.height(q), p.distance(q), w.land_climb(p, q) * 100.0);
    for (name, kind, f, b) in [("local street", RoadKind::Street, 1u8, 1u8), ("avenue", RoadKind::Street, 2, 2), ("highway", RoadKind::Street, 3, 0), ("path", RoadKind::Path, 0, 0)] {
        let t = std::time::Instant::now();
        let r = w.hill_route(p, q, nd_sim::roads::WaySpec::new(kind, f, b, None));
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        match r {
            None => println!("{name}: no route needed ({ms:.0} ms); refused straight: {:?}", w.road_refusal(&[p, q], &[], nd_sim::roads::WaySpec::new(kind, f, b, None))),
            Some(Ok(r)) => {
                println!("{name}: {} ({} points, {ms:.0} ms)", r.summary(), r.points.len());
                println!("   {:?}", r.points.iter().map(|v| (v.x.round() as i32, v.y.round() as i32)).collect::<Vec<_>>());
                println!("   refused: {:?}; warnings: {:?}", w.road_refusal(&r.points, &[], nd_sim::roads::WaySpec::new(kind, f, b, None)), w.road_grade_warnings(&r.points, &[], nd_sim::roads::WaySpec::new(kind, f, b, None)));
            }
            Some(Err(why)) => println!("{name}: none ({ms:.0} ms): {why}"),
        }
        if let Some((tp, tl)) = w.hill_tunnel(p, q, nd_sim::roads::WaySpec::new(kind, f, b, None)) {
            println!("   tunnel: {:?} levels {:?}", tp.iter().map(|v| (v.x.round() as i32, v.y.round() as i32)).collect::<Vec<_>>(), tl);
        }
    }
}
