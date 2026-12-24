//! [r45-cars] TEMPORARY: a small software renderer to look at vehicle models
//! without the game. `car_preview <out.ppm> <w> <h> <spec>...`, spec =
//! `body,class,paint,wear,tuned,livery,step,view` (view: f34 r34 side front
//! back top cab or `x:y:z:tx:ty:tz:fov`).
use glam::{Mat4, Vec2, Vec3, Vec4};
use nd_procgen::vehicles::*;
use nd_sim::vehicle::*;
use rayon_lite::par;

mod rayon_lite {
    pub fn par<T: Send, F: Fn(usize) -> T + Sync>(n: usize, f: F) -> Vec<T> {
        let k = 6;
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out = std::sync::Mutex::new((0..n).map(|_| None).collect::<Vec<Option<T>>>());
        std::thread::scope(|s| {
            for _ in 0..k {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let v = f(i);
                    out.lock().unwrap()[i] = Some(v);
                });
            }
        });
        out.into_inner().unwrap().into_iter().map(|v| v.unwrap()).collect()
    }
}

fn env(d: Vec3) -> Vec3 {
    if std::env::var_os("ZEBRA").is_some() {
        // Stripes across and along the car: a dent bends them.
        let a = (d.x.atan2(d.y.abs().max(1e-4)) * 14.0 / std::f32::consts::PI).rem_euclid(1.0) < 0.5;
        return if d.y < 0.0 { Vec3::splat(0.05) } else if a { Vec3::splat(1.6) } else { Vec3::splat(0.02) };
    }
    // A street: sky strip overhead, house fronts at the sides, road below.
    if d.y < 0.0 {
        return Vec3::splat(0.16) * (1.0 + d.y * 0.5);
    }
    let wall = 0.75;
    if d.y / d.z.abs().max(1e-3) > wall || d.y > 0.82 {
        let t = d.y.clamp(0.0, 1.0);
        return Vec3::new(0.75, 0.85, 1.0).lerp(Vec3::new(0.35, 0.52, 0.85), t) * 1.5;
    }
    let u = d.x / d.z.abs().max(1e-3) * 3.0;
    let v = d.y / d.z.abs().max(1e-3) * 7.0;
    let win = (u.rem_euclid(1.0) - 0.5).abs() < 0.28 && (v.rem_euclid(1.0) - 0.5).abs() < 0.3;
    let base = if d.z > 0.0 { Vec3::new(0.50, 0.40, 0.32) } else { Vec3::new(0.33, 0.33, 0.36) };
    if win { base * 0.35 } else { base }
}

struct Tri { p: [Vec3; 3], n: [Vec3; 3], c: [Vec4; 3], uv: [Vec2; 3], layer: u8 }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let specs: Vec<String> = a[4..].to_vec();
    let imgs = par(specs.len(), |i| shot(&specs[i], w, h));
    for (i, im) in imgs.iter().enumerate() {
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        out.extend_from_slice(im);
        std::fs::write(a[1].replace("%", &i.to_string()), out).unwrap();
    }
}

fn shot(spec: &str, w: usize, h: usize) -> Vec<u8> {
    let s: Vec<&str> = spec.split(',').collect();
    let (name, code) = s[0].split_once('*').map_or((s[0], None), |(a, b)| (a, Some(b)));
    let body = BodyType::ALL.into_iter().find(|b| format!("{b:?}").eq_ignore_ascii_case(name)).expect("body");
    let class = [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive][s[1].parse::<usize>().unwrap()];
    let livery = Livery::ALL.into_iter().chain([Livery::Police, Livery::Ambulance, Livery::Fire, Livery::Military, Livery::FoodTruck(1), Livery::FoodTruck(2), Livery::FoodTruck(3), Livery::FoodTruck(5), Livery::FoodTruck(6)]).find(|b| format!("{b:?}").eq_ignore_ascii_case(s[5])).unwrap_or(Livery::None);
    let m = VehicleModel { body, class, paint: s[2].parse().unwrap(), wear: s[3].parse().unwrap(), tuned: s[4] == "1", livery, boxed: code.map_or_else(|| std::env::var("BOXED").map_or(0, |v| v.parse().unwrap()), |v| v.parse().unwrap()), ..Default::default() };
    let step: u8 = s[6].parse().unwrap();
    let t0 = std::time::Instant::now();
    let pal = nd_procgen::palette::default_palette();
    let v = if step == 0 { vehicle_mesh_with(&m, pal) } else { vehicle_mesh_near(&m, pal, if step >= 5 { NearDetail::Close } else { NearDetail::Near }).unwrap() };
    let dt = t0.elapsed();
    for c in crossed_outlines() {
        eprintln!("  crossed: {c}");
    }
    let body = v.body_with_wheels();
    eprintln!("{spec}: body {} verts {} tris, glass {} tris, lights {} tris, wheels {}, {:?}", v.body.positions.len(), v.body.indices.len() / 3, v.glass.indices.len() / 3, v.lights.indices.len() / 3, v.wheel_meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>(), dt);
    if let Ok(q) = std::env::var("BOX") {
        let q: Vec<f32> = q.split(',').map(|x| x.parse().unwrap()).collect();
        for t in v.glass.indices.chunks_exact(3) {
            let p = [0, 1, 2].map(|k| v.glass.positions[t[k] as usize]);
            let c = [0, 1, 2].map(|j| (p[0][j] + p[1][j] + p[2][j]) / 3.0);
            if (0..3).all(|j| c[j] > q[j * 2] && c[j] < q[j * 2 + 1]) {
                eprintln!("glass {:.3?} n {:.2?}", p, [0, 1, 2].map(|k| v.glass.normals[t[k] as usize]));
            }
        }
        for t in v.body.indices.chunks_exact(3) {
            let p = [0, 1, 2].map(|k| v.body.positions[t[k] as usize]);
            let c = [0, 1, 2].map(|j| (p[0][j] + p[1][j] + p[2][j]) / 3.0);
            if (0..3).all(|j| c[j] > q[j * 2] && c[j] < q[j * 2 + 1]) {
                eprintln!("body {} {:.3?} n {:.2?}", v.body.uvs[t[0] as usize][0], p, v.body.normals[t[0] as usize]);
            }
        }
    }
    let mut tris: Vec<Tri> = Vec::new();
    let mut add = |m: &nd_procgen::mesh::MeshData, layer: u8| {
        for t in m.indices.chunks_exact(3) {
            let i = [t[0] as usize, t[1] as usize, t[2] as usize];
            tris.push(Tri { p: i.map(|k| Vec3::from(m.positions[k])), n: i.map(|k| Vec3::from(m.normals[k])), c: i.map(|k| Vec4::from(m.colors[k])), uv: i.map(|k| m.uvs.get(k).map_or(Vec2::ZERO, |u| Vec2::from(*u))), layer });
        }
    };
    add(&body, 0);
    add(&v.lights, 1);
    if let Ok(who) = std::env::var("WHO") {
        use nd_procgen::people_near::*;
        let k: u8 = who.parse().unwrap();
        for (i, s) in v.seats.iter().enumerate() {
            let i = i as u8;
            let child = i == 3;
            let base = nd_procgen::people::PersonKey { style: (k + i * 3) % 7, outfit: (k * 2 + i) % 7, build: (k + i) % 3, child, skin: (k * 5 + i * 3) % nd_procgen::people::SKIN_STEPS, hair: (k + i) % 6, fav: [(k * 3 + i) % 22, (k + i * 7) % 22], wear: 1, ride: false, tourist: false, sit: 0, bike: 0 };
            let mut m = seated_person_mesh(&NearKey { base, extras: NearExtras { carry: Carry::None, umbrella: false, hood_up: false, old: false } }, if child { 0.66 } else { [1.0, 0.9, 1.1][(k as usize + i as usize) % 3] }, s);
            for u in &mut m.uvs {
                *u = [8.0, 0.0];
            }
            for c in &mut m.colors {
                c[3] = 0.8;
            }
            add(&m, 0);
        }
    }
    let slots = std::env::var("SLOTS").is_ok();
    add(&v.glass, if slots { 1 } else { 2 });
    if slots {
        // Windows shut, the cabin in magenta: what is seen of it is a slot.
        let n = v.glass.indices.len() / 3;
        let l = tris.len();
        for (i, t) in tris.iter_mut().enumerate() {
            if i >= l - n {
                t.c = [Vec4::new(0.0, 0.08, 0.35, 1.0); 3];
            } else if t.layer == 0 && matches!(t.uv[0].x.round() as u8, 8 | 9) {
                t.layer = 1;
                t.c = [Vec4::new(4.0, 0.0, 4.0, 1.0); 3];
            }
        }
    }
    let l = drawn_length(&m);
    let k = l / 4.6;
    let (eye, at, fov) = match s[7] {
        "f34" => (Vec3::new(3.6, 1.65, 3.3) * k.max(1.0), Vec3::new(0.15, 0.62, 0.0), 40f32),
        "r34" => (Vec3::new(-3.7, 1.65, 3.2) * k.max(1.0), Vec3::new(-0.15, 0.62, 0.0), 40.0),
        "side" => (Vec3::new(0.0, 1.1, 6.6 * k), Vec3::new(0.0, 0.68, 0.0), 40.0),
        "left" => (Vec3::new(0.0, 1.5, -6.6 * k), Vec3::new(0.0, 0.68, 0.0), 40.0),
        "front" => (Vec3::new(l * 0.5 + 4.0, 1.2, 0.0), Vec3::new(0.0, 0.7, 0.0), 32.0),
        "back" => (Vec3::new(-l * 0.5 - 4.0, 1.2, 0.0), Vec3::new(0.0, 0.7, 0.0), 32.0),
        "top" => (Vec3::new(-0.01, 8.0 * k, 0.0), Vec3::ZERO, 40.0),
        "nose" => (Vec3::new(l * 0.5 + 1.3, 1.25, 1.5), Vec3::new(l * 0.5 - 0.35, 0.55, 0.45), 45.0),
        "tail" => (Vec3::new(-l * 0.5 - 1.3, 1.25, 1.5), Vec3::new(-l * 0.5 + 0.35, 0.65, 0.45), 45.0),
        "door" => (Vec3::new(0.3, 1.6, 2.6), Vec3::new(-0.1, 0.85, 0.0), 45.0),
        "drv" => (Vec3::new(1.2, 1.7, -2.3), Vec3::new(0.0, 0.85, 0.0), 45.0),
        o => {
            let v: Vec<f32> = o.split(':').map(|x| x.parse().unwrap()).collect();
            (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]), v[6])
        }
    };
    let ss = 3usize;
    let pix = std::env::var("PIX").ok().map(|v| { let q: Vec<usize> = v.split(',').map(|x| x.parse().unwrap()).collect(); (q[0], q[1]) });
    let (ww, hh) = (w * ss, h * ss);
    let proj = Mat4::perspective_rh(fov.to_radians(), w as f32 / h as f32, 0.05, 100.0);
    let up = if (at - eye).normalize().y.abs() > 0.98 { Vec3::X } else { Vec3::Y };
    let vp = proj * Mat4::look_at_rh(eye, at, up);
    let mut z = vec![f32::MAX; ww * hh];
    let mut img = vec![Vec3::ZERO; ww * hh];
    let sun = Vec3::new(0.45, 0.75, 0.55).normalize();
    // Background: ground and sky.
    let inv = vp.inverse();
    for y in 0..hh {
        for x in 0..ww {
            let q = Vec2::new((x as f32 + 0.5) / ww as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / hh as f32 * 2.0);
            let p = inv.project_point3(Vec3::new(q.x, q.y, 0.9));
            let d = (p - eye).normalize();
            img[y * ww + x] = if d.y < 0.0 {
                let t = -eye.y / d.y;
                let g = eye + d * t;
                // A soft shadow under the car.
                let e = Vec2::new((g.x.abs() - l * 0.47).max(0.0), (g.z.abs() - 0.8).max(0.0)).length();
                Vec3::splat(0.23) * (0.25 + 0.75 * (e / 0.35).clamp(0.0, 1.0)) + if ((g.x * 1.0).rem_euclid(1.0) < 0.02) || ((g.z * 1.0).rem_euclid(1.0) < 0.02) { Vec3::splat(0.02) } else { Vec3::ZERO }
            } else {
                Vec3::new(0.5, 0.56, 0.62)
            };
        }
    }
    let mut glass: Vec<(f32, usize)> = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        if t.layer == 2 {
            let c = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
            glass.push((-(c - eye).length(), i));
        }
    }
    glass.sort_by(|a, b| a.0.total_cmp(&b.0));
    let order: Vec<usize> = (0..tris.len()).filter(|&i| tris[i].layer != 2).chain(glass.iter().map(|g| g.1)).collect();
    for i in order {
        let t = &tris[i];
        let c = t.p.map(|p| vp * p.extend(1.0));
        if c.iter().any(|c| c.w < 0.05) {
            continue;
        }
        let q = c.map(|c| Vec3::new((c.x / c.w + 1.0) * 0.5 * ww as f32, (1.0 - c.y / c.w) * 0.5 * hh as f32, c.w));
        let ar = (q[1] - q[0]).truncate().perp_dot((q[2] - q[0]).truncate());
        let holes = std::env::var("HOLES").is_ok();
        if holes && t.layer == 2 {
            continue;
        }
        let behind = ar >= 0.0;
        if behind && !(holes && t.layer == 0 && !matches!(t.uv[0].x.round() as u8, 8 | 9)) {
            continue; // seen from behind
        }
        let lo = q[0].min(q[1]).min(q[2]).max(Vec3::ZERO);
        let hi = q[0].max(q[1]).max(q[2]);
        for y in lo.y as usize..=(hi.y as usize).min(hh - 1) {
            for x in lo.x as usize..=(hi.x as usize).min(ww - 1) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = (q[1].truncate() - p).perp_dot(q[2].truncate() - p) / ar;
                let w1 = (q[2].truncate() - p).perp_dot(q[0].truncate() - p) / ar;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let iw = w0 / q[0].z + w1 / q[1].z + w2 / q[2].z;
                let d = 1.0 / iw;
                let k = y * ww + x;
                if d >= z[k] {
                    continue;
                }
                if pix == Some((x / ss, y / ss)) && x % ss == 0 && y % ss == 0 {
                    eprintln!("pixel: layer {} kind {} depth {d:.3} {:.3?} c {:.3?}", t.layer, t.uv[0].x, t.p, t.c[0]);
                }
                let b = [w0 / q[0].z * d, w1 / q[1].z * d, w2 / q[2].z * d];
                let pos = t.p[0] * b[0] + t.p[1] * b[1] + t.p[2] * b[2];
                let n = (t.n[0] * b[0] + t.n[1] * b[1] + t.n[2] * b[2]).normalize_or_zero();
                let col = t.c[0] * b[0] + t.c[1] * b[1] + t.c[2] * b[2];
                let uv = t.uv[0];
                if behind {
                    z[k] = d;
                    img[k] = Vec3::new(0.1, 3.0, 0.1);
                    continue;
                }
                if t.layer == 1 {
                    z[k] = d;
                    img[k] = col.truncate();
                    continue;
                }
                let v = (eye - pos).normalize();
                let r = 2.0 * n.dot(v) * n - v;
                let kind = uv.x.round() as u8;
                let fres = |f0: f32| f0 + (1.0 - f0) * (1.0 - n.dot(v).max(0.0)).powi(5);
                let nl = n.dot(sun).max(0.0);
                let amb = Vec3::new(0.52, 0.58, 0.68) * (0.6 + 0.4 * n.y);
                let ao = if t.layer == 2 { 1.0 } else { col.w };
                let e = env(r);
                let spec = |k: f32| Vec3::splat(6.0 * r.dot(sun).max(0.0).powf(k));
                let diff = col.truncate() * (Vec3::splat(1.15 * nl) * ao.min(1.0) + amb * 0.55 * ao);
                let out = match kind {
                    0 => diff * 0.9 + (e + spec(900.0)) * fres(0.045) * ao,
                    1 => (e + spec(2000.0)) * fres(0.05),
                    3 => col.truncate() * (e + spec(200.0)) * 0.9 * ao,
                    5 => diff * 0.4 + col.truncate() * (e * 0.7 + spec(40.0) * 0.3) * ao,
                    7 | 10 => diff + (e + spec(600.0)) * fres(0.04) * ao,
                    _ => diff + e * fres(0.03) * 0.15 * ao,
                };
                if t.layer == 2 {
                    let a = 1.0 - (1.0 - col.w) * (1.0 - fres(0.05));
                    img[k] = img[k] * (1.0 - a) + out + col.truncate() * 0.4 * col.w;
                } else {
                    z[k] = d;
                    img[k] = out;
                }
            }
        }
    }
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let mut c = Vec3::ZERO;
            for j in 0..ss {
                for i in 0..ss {
                    let v = img[(y * ss + j) * ww + x * ss + i];
                    c += v / (Vec3::ONE + v * 0.35);
                }
            }
            c /= (ss * ss) as f32;
            for k in 0..3 {
                out[(y * w + x) * 3 + k] = (c[k].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            }
        }
    }
    out
}
