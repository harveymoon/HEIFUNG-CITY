//! [r31-faraway] (r25-flags review) Surface parking lots in a save: the
//! spaces each has with the bay layout before r25-flags (copied below) and
//! with today's (`parking_layout::surface_capacity`, what a load sets).
//! Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r31_lot_bays_probe -- <save.ron>...`
use glam::Vec2;
use nd_sim::World;

fn old_bays_local(poly: &[Vec2]) -> Vec<(Vec2, f32)> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let mut ring = poly.to_vec();
    if nd_sim::geom::polygon_area(&ring) < 0.0 {
        ring.reverse();
    }
    let inner = nd_sim::geom::inset_ring(&ring, nd_sim::parking_layout::EDGE);
    if inner.len() < 3 {
        return Vec::new();
    }
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for p in &inner {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let inside = |p: Vec2, along_v: bool| {
        // A bay's four corners inside the outline.
        let (hu, hv) = if along_v { (nd_sim::parking_layout::BAY_D * 0.5, nd_sim::parking_layout::BAY_W * 0.5) } else { (nd_sim::parking_layout::BAY_W * 0.5, nd_sim::parking_layout::BAY_D * 0.5) };
        [Vec2::new(-hu, -hv), Vec2::new(hu, -hv), Vec2::new(hu, hv), Vec2::new(-hu, hv)].iter().all(|o| nd_sim::geom::point_in_polygon(p + *o, &inner))
    };
    let mut best: Vec<(Vec2, f32)> = Vec::new();
    // Rows along u (bays deep in v), or along v (bays deep in u).
    for along_v in [false, true] {
        let (a0, a1, b0, b1) = if along_v { (lo.y, hi.y, lo.x, hi.x) } else { (lo.x, hi.x, lo.y, hi.y) };
        let module = nd_sim::parking_layout::BAY_D * 2.0 + nd_sim::parking_layout::AISLE;
        for shift_a in [0.0, 0.25, 0.5, 0.75] {
            for shift_b in [0.0, 1.0, 2.0, 3.0] {
                let mut out = Vec::new();
                let mut m = 0;
                loop {
                    let r0 = b0 + shift_b + m as f32 * module;
                    if r0 > b1 {
                        break;
                    }
                    for side in 0..2 {
                        let r = r0 + if side == 0 { nd_sim::parking_layout::BAY_D * 0.5 } else { nd_sim::parking_layout::BAY_D * 1.5 + nd_sim::parking_layout::AISLE };
                        if r + nd_sim::parking_layout::BAY_D * 0.5 > b1 + 0.01 {
                            continue;
                        }
                        // A car faces the aisle beside its row.
                        let face = if side == 0 { 1.0 } else { -1.0 };
                        let mut k = 0;
                        loop {
                            let a = a0 + (k as f32 + 0.5 + shift_a) * nd_sim::parking_layout::BAY_W;
                            if a + nd_sim::parking_layout::BAY_W * 0.5 > a1 + 0.01 {
                                break;
                            }
                            let p = if along_v { Vec2::new(r, a) } else { Vec2::new(a, r) };
                            if inside(p, along_v) {
                                let yaw = if along_v { if face > 0.0 { 0.0 } else { std::f32::consts::PI } } else if face > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
                                out.push((p, yaw));
                            }
                            k += 1;
                        }
                    }
                    m += 1;
                }
                if out.len() > best.len() {
                    best = out;
                }
            }
        }
    }
    best
}


fn old_capacity(lot: &nd_sim::zoning::Lot) -> usize {
    let along = (lot.corners[1] - lot.corners[0]).normalize_or_zero();
    let inward = Vec2::new(-along.y, along.x);
    let center = (lot.corners[0] + lot.corners[1] + lot.corners[2] + lot.corners[3]) * 0.25;
    let local: Vec<Vec2> = lot.polygon.iter().map(|p| {
        let d = *p - center;
        Vec2::new(d.dot(along), d.dot(inward))
    }).collect();
    old_bays_local(&local).len()
}

fn main() {
    for path in std::env::args().skip(1) {
        let w = World::read_save(&path).expect("load");
        let (mut lots, mut old, mut new, mut more, mut fewer, mut worst) = (0, 0usize, 0usize, 0, 0, 0i64);
        let ids: Vec<_> = w.buildings.iter().filter(|(_, b)| b.is_parking() && b.floors == 0 && b.construction.is_none()).map(|(id, _)| id).collect();
        for id in ids {
            let Some(l) = w.footprint(id) else { continue };
            let (o, n) = (old_capacity(&l).max(1), nd_sim::parking_layout::surface_capacity(&l).max(1) as usize);
            lots += 1;
            old += o;
            new += n;
            if n > o { more += 1; }
            if n < o { fewer += 1; worst = worst.min(n as i64 - o as i64); }
        }
        println!("{path}: {lots} surface lots, spaces {old} with the old layout -> {new} now ({:+.1}%); {more} lots gained, {fewer} lost (worst {worst})", if old > 0 { (new as f64 / old as f64 - 1.0) * 100.0 } else { 0.0 });
    }
}
