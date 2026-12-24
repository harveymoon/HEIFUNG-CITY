//! [r31-faraway] (P25-3, far towns float) Where the neighbouring towns
//! stand and the ground under them, from a save. Not part of the game.
//!
//! `cargo run --profile fast -p nd_procgen --features probes --example far_towns_probe -- <save.ron>...`
//!
//! Per town: its place and distance from the centre, the height the
//! renderer stands it at, the far land's natural height there, the
//! drawn far ground (the ring mesh's triangle under it, with the seam left
//! empty as the outer rings do not reach it), and the spread of the ground
//! under its footprint (what the skyline's blocks are set on).
use glam::Vec2;
use nd_procgen::horizon::{self, towns, ways, FarLand, Seam};
use nd_procgen::palette::Palette;
use nd_sim::World;

/// The far ground mesh's height under `p`: the triangle that holds it.
fn mesh_height(meshes: &[nd_procgen::MeshData], p: Vec2) -> Option<f32> {
    for m in meshes {
        for t in m.indices.chunks(3) {
            let v = |k: usize| m.positions[t[k] as usize];
            let (a, b, c) = (v(0), v(1), v(2));
            let (a2, b2, c2) = (Vec2::new(a[0], a[2]), Vec2::new(b[0], b[2]), Vec2::new(c[0], c[2]));
            let lo = a2.min(b2).min(c2);
            let hi = a2.max(b2).max(c2);
            if p.x < lo.x || p.y < lo.y || p.x > hi.x || p.y > hi.y {
                continue;
            }
            let d = (b2 - a2).perp_dot(c2 - a2);
            if d.abs() < 1e-6 {
                continue;
            }
            let u = (p - a2).perp_dot(c2 - a2) / d;
            let v_ = (b2 - a2).perp_dot(p - a2) / d;
            if u >= -1e-4 && v_ >= -1e-4 && u + v_ <= 1.0 + 1e-4 {
                return Some(a[1] + u * (b[1] - a[1]) + v_ * (c[1] - a[1]));
            }
        }
    }
    None
}

fn main() {
    for path in std::env::args().skip(1) {
        let w = World::read_save(&path).expect("load");
        let far = FarLand::new(&w.landscape);
        let height = |p: Vec2| w.ground_height(p) + far.extra(p);
        let ends = ways::way_ends(&w);
        let exits: Vec<Vec2> = ends.iter().map(|e| e.dir).collect();
        let list = towns::place(&far, &exits, &height);
        let site = w.landscape.site_ground().is_some();
        println!("{path}: site {site}, base level {:.1}, land half {:.0}, {} towns", w.landscape.base_level(), w.landscape.land_half(), list.len());
        let seam = Seam::from_meshes(std::iter::empty(), w.landscape.land_half(), 8.0);
        let near = |p: Vec2| w.ground_height(p);
        let ground = horizon::far_ground(&far, &near, &ways::way_pieces(&w), &seam, &Palette::default(), &|| false).expect("not halted");
        for t in &list {
            let drawn = mesh_height(&ground.ground, t.pos);
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            let mut worst = 0.0f32;
            for k in 0..64 {
                let a = k as f32 / 64.0 * std::f32::consts::TAU;
                for r in [0.3, 0.6, 1.0] {
                    let p = t.pos + Vec2::new(a.cos(), a.sin()) * t.radius * r;
                    let h = height(p);
                    lo = lo.min(h);
                    hi = hi.max(h);
                    if let Some(m) = mesh_height(&ground.ground, p) {
                        worst = worst.max((m - h).abs());
                    }
                }
            }
            println!(
                "  town at ({:7.0},{:7.0}) {:5.0} m out, r {:4.0}, peak {:4.0}: stood at {:7.1}, natural {:7.1}, drawn ground {:?}, footprint ground {:.0}..{:.0}, worst drawn-vs-true {:.1} m, data edge {:.0}",
                t.pos.x,
                t.pos.y,
                t.pos.length(),
                t.radius,
                t.peak,
                t.ground,
                far.natural(t.pos),
                drawn.map(|d| (d * 10.0).round() / 10.0),
                lo,
                hi,
                worst,
                w.landscape.site_data_edge(t.pos).min(1e6)
            );
        }
    }
}
