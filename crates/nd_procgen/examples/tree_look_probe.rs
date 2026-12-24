//! [r46-trees] TEMPORARY (removed before the lane reports): draws plants in
//! software to look at them without the game.
//! `tree_look_probe <out dir> <species> [h] [canopy] [seed x] [size]`
use glam::{Vec2, Vec3};
use nd_procgen::tree_pictures::*;
use nd_procgen::trees::{self, Species};
use nd_procgen::{Geometry, Palette};

fn species(s: &str) -> Species {
    use Species::*;
    match s {
        "conifer" => Conifer, "pine" => Pine, "oak" => Oak, "broadleaf" => Broadleaf, "plane" => Plane, "birch" => Birch, "fig" => Fig, "banyan" => Banyan,
        "palm" => Palm, "acacia" => Acacia, "yucca" => Yucca, "bush" => Bush, "ball" => Ball, "dead" => Dead, _ => Cactus,
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = |i: usize, d: f32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (sp, h, canopy, x, n) = (species(&a[2]), f(3, 7.0), f(4, 1.4), f(5, 3.3), f(6, 420.0) as usize);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/textures/foliage");
    let (c, no) = (std::fs::read(root.join("albedo.dds")).unwrap(), std::fs::read(root.join("normal.dds")).unwrap());
    let (c, no) = (nd_textures::parse(&c).unwrap(), nd_textures::parse(&no).unwrap());
    let atlas = LeafAtlas::new(c.width as usize, c.height as usize, &nd_textures::decode_rgba8(&c), &nd_textures::decode_rgba8(&no));
    let pal = Palette::default();
    let mut g = Geometry::default();
    let w = Vec2::new(x, 7.1);
    trees::tree(&mut g, w, 0.0, sp, h, canopy, pal.bark, [0.2, 0.36, 0.12]);
    let m = Model::of(&g);
    let (lo, hi) = m.bounds();
    let center = (lo + hi) * 0.5;
    let radius = (hi - lo).length() * 0.5;
    println!("{sp:?} h {h} canopy {canopy}: {} triangles, bounds {lo} {hi}", m.triangles());
    let views = [("side", Vec3::new(0.3, 0.05, 1.0)), ("side2", Vec3::new(1.0, 0.1, -0.2)), ("above", Vec3::new(0.4, 0.8, 0.8)), ("top", Vec3::new(0.05, 1.0, 0.05)), ("below", Vec3::new(0.35, -0.9, 0.3))];
    let views: Vec<_> = match std::env::var("VIEWS") { Ok(v) => views.into_iter().filter(|x| v.split(',').any(|y| y == x.0)).collect(), _ => views.to_vec() };
    let ss = 3;
    let mut img = vec![[0.0f32; 3]; n * views.len() * n];
    let wide = n * views.len();
    let sun = Vec3::new(0.45, 0.75, 0.5).normalize();
    for (vi, (_, d)) in views.iter().enumerate() {
        let v = View::from(d.normalize(), center, radius);
        let film = shoot(&m, &v, n * ss, &atlas);
        // The sun's own shot: its shadows.
        let sv = View::from(sun, center, radius);
        let sn = 900;
        let sf = shoot(&m, &sv, sn, &atlas);
        for y in 0..n {
            for x in 0..n {
                let mut sum = Vec3::ZERO;
                for sy in 0..ss {
                    for sx in 0..ss {
                        let i = (y * ss + sy) * n * ss + x * ss + sx;
                        sum += match film.point(&m, i) {
                            None => Vec3::new(0.45, 0.52, 0.6),
                            Some(p) => {
                                let (col, nor) = m.look(&film, i, &atlas);
                                let q = p + nor * 0.03 - center;
                                let (qx, qy, qz) = (q.dot(sv.right) / radius, q.dot(sv.up) / radius, q.dot(sv.to) / radius);
                                let (ix, iy) = (((qx + 1.0) * 0.5 * sn as f32) as usize, ((qy + 1.0) * 0.5 * sn as f32) as usize);
                                let lit = if ix < sn && iy < sn && sf.depth[iy * sn + ix] > qz + 0.01 { 0.0 } else { 1.0 };
                                col * (0.35 + 0.25 * nor.y + 1.5 * lit * nor.dot(sun).max(0.0))
                            }
                        };
                    }
                }
                img[(n - 1 - y) * wide + vi * n + x] = (sum / (ss * ss) as f32).to_array();
            }
        }
    }
    let mut out = format!("P6\n{wide} {n}\n255\n").into_bytes();
    for p in &img {
        out.extend(p.map(|v| ((v.max(0.0) / (1.0 + 0.25 * v)).powf(1.0 / 2.2) * 255.0).min(255.0) as u8));
    }
    let path = format!("{}/{}_{h}_{canopy}_{x}.ppm", a[1], a[2]);
    std::fs::write(&path, out).unwrap();
    println!("{path}");
}
