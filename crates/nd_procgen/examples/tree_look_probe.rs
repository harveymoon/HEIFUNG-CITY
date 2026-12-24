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
    if a[2] == "bodies" {
        use nd_procgen::terrain::forest::{draw_model, ModelKey};
        for sp in ["broadleaf", "oak", "plane", "birch", "fig", "banyan", "conifer", "pine", "palm", "acacia", "yucca", "bush", "ball", "dead", "cactus"] {
            for shape in 0..4u8 {
                let g = draw_model(&pal, ModelKey { species: species(sp), variant: 1, shape, burnt: false });
                let m = Model::of(&g);
                let b = Body::of(&m);
                println!("{sp:10} {shape} triangles {:5} across {:5.1} high {:5.1} from 45 degrees {:5.1} center {:.1}", m.triangles(), b.radius * 2.0, b.half * 2.0, (b.radius + b.half) * 1.414, b.center);
            }
        }
        return;
    }
    if a[2] == "pictures" {
        return pictures(&a, &atlas, &pal);
    }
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
        let film = shoot(&m, &v, [n * ss, n * ss], &atlas, Lens::Near);
        // The sun's own shot: its shadows.
        let sv = View::from(sun, center, radius);
        let sn = 900;
        let sf = shoot(&m, &sv, [sn, sn], &atlas, Lens::Near);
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

/// `tree_look_probe <out dir> pictures <species> <shape> <grid> <w> <h> <fine> <steps> <pixels high>`:
/// a model beside its pictures, from the directions farthest from any picture.
fn pictures(a: &[String], atlas: &LeafAtlas, pal: &Palette) {
    use nd_procgen::terrain::forest::{draw_model, ModelKey};
    let f = |i: usize, d: usize| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (shape, grid, w, h, fine, steps, tall) = (f(4, 1), GRID.max(f(5, 0) * 0), f(6, 64), f(7, 128), f(8, 2), f(9, 1), f(10, 120));
    let g = draw_model(pal, ModelKey { species: species(&a[3]), variant: 0, shape: shape as u8, burnt: false });
    let m = Model::of(&g);
    let t = std::time::Instant::now();
    let body = Body::of(&m);
    let [w, h] = if w == 0 { body.size() } else { [w, h] };
    let mut p = Pictures::sized(&m, atlas, body, [w, h], fine);
    let how = std::env::var("PACK").unwrap_or_default();
    if !how.is_empty() {
        use nd_textures::{decode_rgba8, encode_bc3, encode_bc5, Dds, Format};
        let back = |data: &[u8], w: usize, h: usize, format| decode_rgba8(&Dds { width: w as u32, height: h as u32, mips: 1, format, data });
        for (l, c) in p.color.iter_mut().enumerate() {
            let (w, h) = ((w * GRID) >> l, (h * GRID) >> l);
            *c = back(&encode_bc3(c, w, h), w, h, Format::Bc3Srgb);
        }
        for (l, c) in p.shape.iter_mut().enumerate() {
            let (w, h) = ((w * GRID) >> (l + 1), (h * GRID) >> (l + 1));
            if how == "bc3" {
                *c = back(&encode_bc3(c, w, h), w, h, Format::Bc3Srgb);
            } else {
                let (a, b) = (back(&encode_bc5(c, w, h, [0, 1]), w, h, Format::Bc5), back(&encode_bc5(c, w, h, [2, 3]), w, h, Format::Bc5));
                for (i, t) in c.chunks_mut(4).enumerate() {
                    t.copy_from_slice(&[a[i * 4], a[i * 4 + 1], b[i * 4], b[i * 4 + 1]]);
                }
            }
        }
    }
    let ms = t.elapsed().as_secs_f32() * 1000.0;
    let b = p.body;
    let e45 = (b.radius + b.half) * std::f32::consts::FRAC_1_SQRT_2 * 2.0;
    println!("rim {:.2} of the square; {} {} triangles, radius {:.1} height {:.1}: taken in {ms:.0} ms, {:.1} x {:.1} texels a meter", { let r = p.rim; (0..6).map(|i| { let (a, b) = (r[i], r[(i + 1) % 6]); a[0] * b[1] - b[0] * a[1] }).sum::<f32>() * 0.5 }, a[3], m.triangles(), b.radius, b.half * 2.0, w as f32 / (2.0 * b.radius * BORDER), h as f32 / (e45 * BORDER));
    let tint = Vec3::new(0.115, 0.17, 0.06);
    let sun = Vec3::new(0.5, 0.7, 0.4).normalize();
    let light = |c: Vec3, n: Vec3, leaf: f32| c * (Vec3::ONE.lerp(tint, leaf)) * (0.35 + 0.2 * n.y + 1.6 * n.dot(sun).max(0.0));
    let sky = Vec3::new(0.20, 0.17, 0.11);
    // Middles of the grid's triangles at three heights over the ground.
    let mid = |i: usize, j: usize| (direction([i, j]) + direction([i + 1, j]) + direction([i + 1, j + 1])).normalize();
    let k = grid - 1;
    let dirs = [mid(k - 1, k / 2), mid(k - 1, 0), mid(k - 2, k / 2 + 1), mid(k / 2 + 1, k / 2 + 1), mid(k / 2, k / 2), direction([k, k / 2])];
    // Pixels a meter: so that the whole plant is `tall` pixels.
    let q = tall as f32 / (2.0 * b.half);
    let n = ((b.half.max(b.radius) * 2.3 * q) as usize).div_ceil(2) * 2;
    let ss = 4;
    let (wide, high) = (n * dirs.len(), n * 2);
    let mut img = vec![Vec3::ZERO; wide * high];
    let lod = ((w * h) as f32 / (2.0 * b.radius * BORDER * e45 * BORDER) / (q * q)).log2() * 0.5 - 0.5;
    let mut sums = [0.0f64; 5];
    for (di, d) in dirs.iter().enumerate() {
        let v = View::from(*d, b.center, n as f32 * 0.5 / q);
        let film = shoot(&m, &v, [n * ss, n * ss], atlas, Lens::Far(ss as f32));
        for y in 0..n {
            for x in 0..n {
                let (mut truth, mut pic, mut cover, mut pover) = (Vec3::ZERO, Vec3::ZERO, 0.0, 0.0);
                for sy in 0..ss {
                    for sx in 0..ss {
                        let (px, py) = (x * ss + sx, y * ss + sy);
                        let i = py * n * ss + px;
                        truth += match film.part(&m, i) {
                            None => sky,
                            Some(part) => { let (c, nn) = m.look(&film, i, atlas); cover += 1.0; light(c, nn, matches!(part, Part::Leaf | Part::Core) as u8 as f32) }
                        };
                        let at = Vec2::new((px as f32 + 0.5) / ss as f32 - n as f32 * 0.5, (py as f32 + 0.5) / ss as f32 - n as f32 * 0.5) / q;
                        let s = p.seen(*d, at, lod, steps);
                        pic += sky.lerp(light(s.wood, s.normal, 0.0) + light(s.leaf, s.normal, 1.0), s.share.min(1.0));
                        pover += s.share;
                    }
                }
                let s = 1.0 / (ss * ss) as f32;
                let (truth, pic) = (truth * s, pic * s);
                if cover + pover > 0.0 {
                    sums[0] += 1.0;
                    sums[1] += ((truth - pic).length() / 1.732) as f64;
                    sums[2] += (cover * s) as f64;
                    sums[3] += (pover * s) as f64;
                    sums[4] += ((cover - pover) * s).abs() as f64;
                }
                img[(n - 1 - y) * wide + di * n + x] = truth;
                img[(2 * n - 1 - y) * wide + di * n + x] = pic;
            }
        }
    }
    println!("  lod {lod:.2}; difference {:.4}, covered {:.3} of the picture's box, by the pictures {:.3}, off by {:.3}", sums[1] / sums[0], sums[2] / sums[0], sums[3] / sums[0], sums[4] / sums[0]);
    let up = (360 / n).max(1);
    let mut out = format!("P6\n{} {}\n255\n", wide * up, high * up).into_bytes();
    for y in 0..high * up {
        for x in 0..wide * up {
            out.extend(img[y / up * wide + x / up].to_array().map(|v| ((v * 1.6).powf(1.0 / 2.2) * 255.0).clamp(0.0, 255.0) as u8));
        }
    }
    let path = format!("{}/pic_{}_{shape}_{grid}_{w}x{h}_{steps}_{tall}.ppm", a[1], a[3]);
    std::fs::write(&path, out).unwrap();
    println!("{path}");
}
