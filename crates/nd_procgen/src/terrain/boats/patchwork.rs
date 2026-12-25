//! The ferry of a patchwork district, kept going with what there was: an old
//! hull under odd plates and many tires, the body of a bus for a saloon, a
//! tarp on crooked poles, and right aft a shack of sheet metal with the wheel
//! in a box on its roof.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::light::lit;
use super::model::*;
use super::sheet::*;
use super::QUAY;
use crate::color::{mix, mul, rgba};
use crate::hash::hash2;
use crate::surface::{Lod, Surface};
use glam::Vec3;
use nd_sim::livery::{Livery, Paint};

/// What the hull is plated with.
const SKIN: Surface = Surface::Rust;

fn hull() -> Hull {
    Hull {
        len: 26.6,
        beam: 7.3,
        draft: 1.4,
        deck: 1.24,
        waist: 0.84,
        bow: End { full: 3.6, round: 0.60, square: 0.30, rake: 1.6, rise: 0.50 },
        stern: End { full: 6.0, round: 0.55, square: 0.68, rake: 0.4, rise: 0.10 },
    }
}

/// What sheets one finds.
pub(super) fn scrap(p: &Paint, n: u64) -> Rgb {
    let of = [p.body, [0.30, 0.135, 0.070], p.upper, [0.36, 0.37, 0.36], [0.16, 0.29, 0.19], p.accent, [0.42, 0.33, 0.20], [0.22, 0.20, 0.19]];
    mul(of[(n % 8) as usize], 0.80 + (n >> 8 & 31) as f32 * 0.012)
}

/// A wall of odd sheets from `a` to `z`, about `h` high, no two alike.
fn sheets(b: &mut BoatModel, p: &Paint, a: Vec3, z: Vec3, h: f32, out: Vec3, seed: u64) {
    let n = (a.distance(z) / 0.95).round().max(1.0) as u64;
    for k in 0..n {
        let r = hash2(seed, k);
        let lap = 0.05;
        let (q0, q1) = (a.lerp(z, (k as f32 - lap) / n as f32), a.lerp(z, (k as f32 + 1.0 + lap) / n as f32));
        let o = out * (0.012 + 0.014 * (k % 2) as f32);
        let top = h + ((r >> 16 & 31) as f32 - 15.0) * 0.004;
        let surface = if r >> 24 & 7 == 0 { Surface::Wood } else { Surface::Metal };
        let c = scrap(p, r);
        let m = b.geo.part(surface);
        m.quad_facing([q0 + o, q1 + o, q1 + o + Vec3::Y * top, q0 + o + Vec3::Y * (top + 0.02)], out, rgba(c));
        m.quad_facing([q0 - o, q1 - o, q1 - o + Vec3::Y * top, q0 - o + Vec3::Y * (top + 0.02)], -out, rgba(mul(c, 0.7)));
    }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    h.clad(b.geo.part(SKIN), 38, &bands(&h, [0.20, 0.055, 0.035], [0.30, 0.13, 0.06], p.body), Grain::Up, Wear { grime: 1.0, streak: RUST, seed: 0x9A7C });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 38, -0.30, 0.16, 0.10, mul(p.wood, 0.7)));
    scuppers(&mut b, &h, SKIN, [-12.0, 12.0], 1.5, 0.34, RUST, 0x9A);
    h.floor(b.geo.part(Surface::Wood), 38, 0.0, 0.03, mul(p.wood, 0.85));
    let rim = Bulwark { high: 0.80, surface: Surface::Rust, grain: Grain::Up, paint: [mix(p.body, p.upper, 0.22), mix(p.body, [0.3; 3], 0.6)], cap: mul(p.wood, 0.9), gates: super::gates(Livery::Patchwork), gate: 0.8, quay: QUAY, wood: p.wood, iron: mul(p.trim, 0.9) };
    bulwark(&mut b, &h, &rim);
    // Plates welded over the holes, and sheets over the bulwark's.
    for s in [1.0f32, -1.0] {
        for k in 0..9u64 {
            let r = hash2(0x9A7C, k * 2 + u64::from(s > 0.0));
            let t = -0.86 + 1.68 * (k as f32 + 0.3 + 0.4 * (r % 100) as f32 * 0.01) / 9.0;
            let (y, w, tall) = (0.42 + (r >> 8 & 31) as f32 * 0.008, 0.5 + (r >> 14 & 31) as f32 * 0.02, 0.24 + (r >> 20 & 31) as f32 * 0.009);
            let half = w / h.len;
            let rows: Vec<Vec<Vec3>> = [0.0f32, 1.0].iter().map(|u| (0..=3).map(|i| h.skin(t - half + 2.0 * half * i as f32 / 3.0, y + tall * u, s) + Vec3::Z * 0.022 * s).collect()).collect();
            sheet(b.geo.part(Surface::Rust), &rows, Grain::Up, |_| Vec3::Z * s, |_, _, _| scrap(p, r >> 26));
        }
        for (k, (x0, x1)) in [(-11.8f32, -10.1f32), (-8.6, -7.0), (-3.0, -1.7), (0.9, 2.9), (5.0, 6.1), (8.0, 9.6)].into_iter().enumerate() {
            let r = hash2(0x9A7D, k as u64 * 2 + u64::from(s > 0.0));
            if r % 4 == 0 {
                continue;
            }
            let line = h.side(s, x0, x1, 0.0, 0.10, 0.35);
            let up = moved(&line, 0.0, 0.62 + (r >> 9 & 31) as f32 * 0.008);
            sheet(b.geo.part(Surface::Metal), &[line, up], Grain::Up, |_| Vec3::Z * s, |_, _, _| scrap(p, r >> 3));
        }
        for k in 0..9u64 {
            let r = hash2(0x71BE, k * 2 + u64::from(s > 0.0));
            let x = -12.2 + 2.72 * k as f32 + (r % 100) as f32 * 0.008;
            if (x + 5.2).abs() > 0.9 {
                tire(&mut b.geo, h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0] + Vec3::new(0.0, -0.30 - (r >> 8 & 31) as f32 * 0.009, 0.09 * s), Vec3::Z * s, 0.36);
            }
        }
        bitts(&mut b, Vec3::new(11.3, h.sheer(11.3) + 0.03, 1.35 * s), 0.0);
        bitts(&mut b, Vec3::new(-12.6, h.deck + 0.10, 2.7 * s), 0.0);
    }

    bus(&mut b, &h, p);
    shack(&mut b, &h, p);

    // ── the tarp on its crooked poles, between the two ──
    let y0 = h.deck + 0.03;
    let poles = [Vec3::new(-8.3, 3.95, 3.05), Vec3::new(-5.0, 3.62, 3.22), Vec3::new(-2.0, 3.88, 3.10), Vec3::new(-8.3, 4.05, -3.0), Vec3::new(-5.2, 3.80, -3.2), Vec3::new(-2.1, 3.66, -3.05)];
    let m = b.geo.part(Surface::Trim);
    for (k, q) in poles.iter().enumerate() {
        let lean = Vec3::new(0.10 * (k as f32 * 2.1).sin(), 0.0, 0.08 * (k as f32 * 3.3).cos());
        m.beam(Vec3::new(q.x, y0, q.z) + lean, *q, 0.10, rgba(mul(p.wood, 0.8 + 0.08 * (k % 3) as f32)));
    }
    let row = |z: usize| -> Vec<Vec3> { (0..3).map(|k| poles[z * 3 + k]).collect() };
    // It sags between them, up a little along a rope down its middle.
    let cloth: Vec<Vec<Vec3>> = (0..=8)
        .map(|r| {
            let t = r as f32 / 8.0;
            let ridge = 0.34 * (1.0 - (2.0 * t - 1.0).abs());
            (0..=10).map(|c| { let u = c as f32 / 10.0 * 2.0; let i = (u as usize).min(1); let f = u - i as f32; let sag = 0.16 * 4.0 * f * (1.0 - f); let (a, z) = (row(0), row(1)); a[i].lerp(a[i + 1], f).lerp(z[i].lerp(z[i + 1], f), t) + Vec3::Y * (ridge - sag) }).collect()
        })
        .collect();
    sheet(b.geo.part(Surface::Tarp), &cloth, Grain::Up, |_| Vec3::Y, |_, _, _| p.canvas);
    let under: Vec<Vec<Vec3>> = cloth.iter().map(|r| r.iter().map(|q| *q - Vec3::Y * 0.02).collect()).collect();
    sheet(b.geo.part(Surface::Tarp), &under, Grain::Up, |_| -Vec3::Y, |_, _, _| mul(p.canvas, 0.6));
    benches(&mut b, &Rows { x: [-7.5, -2.6], pitch: 1.3, aisles: &[0.0], aisle: 1.2, clear: &[(-5.2, 0.8)] }, &|_| y0, &|_| 2.75, p.wood, SOOT);

    // ── what lies about ──
    b.geo.lod(Lod::Near, |g| {
        for (k, (x, z, w)) in [(11.0f32, -0.5f32, 0.62f32), (11.5, 0.3, 0.54), (11.0, 0.35, 0.60), (-9.2, 3.0, 0.50), (-9.2, -3.05, 0.55), (9.4, 2.5, 0.60)].into_iter().enumerate() {
            let y = h.sheer(x) + 0.03;
            g.part(Surface::Wood).boxed(Vec3::new(x, y + w * 0.4, z), Vec3::new(w, w * 0.8, w * 0.9), k as f32 * 0.5, rgba(mul(p.wood, 0.9 + 0.1 * (k % 3) as f32)));
        }
        // Drums, one of them red.
        for (x, z, c) in [(10.1f32, 1.6f32, [0.42, 0.05, 0.03]), (9.9, -2.0, p.body), (-9.4, 2.3, [0.16, 0.29, 0.19])] {
            let y = h.sheer(x) + 0.03;
            swept(g.part(Surface::Rust), &[(Vec3::new(x, y, z), 0.28), (Vec3::new(x, y + 0.84, z), 0.28), (Vec3::new(x, y + 0.84, z), 0.02)], 12, c);
        }
        // The washing, out to dry between the wheel's box and a pole.
        let (a, z) = (Vec3::new(-8.72, 5.77, 0.9), Vec3::new(-1.35, 4.95, 2.4));
        g.part(Surface::Trim).beam(Vec3::new(-1.5, y0, 2.65), z + Vec3::Y * 0.10, 0.075, rgba(mul(p.wood, 0.9)));
        g.part(Surface::Matte).wire(a, z, 0.35, 0.010, rgba(ROPE));
        for k in 0..7 {
            let t = 0.14 + 0.12 * k as f32;
            let q = a.lerp(z, t) - Vec3::Y * 0.35 * 4.0 * t * (1.0 - t);
            let c = [[0.62, 0.62, 0.58], p.accent, p.body, [0.66, 0.52, 0.20], [0.50, 0.12, 0.16], [0.62, 0.62, 0.58], [0.20, 0.30, 0.24]][k];
            let d = (z - a).with_y(0.0).normalize();
            let (w, l) = (0.26 + 0.05 * (k % 3) as f32, 0.55 + 0.12 * (k % 2) as f32);
            for f in [-1.0f32, 1.0] {
                let o = Vec3::new(-d.z, 0.0, d.x) * f;
                g.part(Surface::Tarp).quad_facing([q - d * w + o * 0.004, q + d * w + o * 0.004, q + d * w * 0.9 - Vec3::Y * l + o * 0.004, q - d * w * 0.9 - Vec3::Y * l + o * 0.004], o, rgba(c));
            }
        }
    });
    life_ring(&mut b.geo, Vec3::new(-8.774, 2.5, 1.9), Vec3::X);
    for (x, z) in [(10.2f32, 2.55f32), (10.4, -2.6), (12.4, 0.7), (12.4, -0.8), (-8.4, 2.4), (-8.4, -2.4), (9.3, -2.9)] {
        stand(&mut b, Vec3::new(x, h.sheer(x) + 0.03, z), if x > 12.0 { Vec3::X } else { Vec3::Z * z.signum() });
    }
    // Bare bulbs under the tarp and on a line forward.
    lamps(&mut b, &[-7.0, -3.4], &[-1.0, 1.0], 3.66, y0 + 0.02, [-2.9, 2.9], [mul(p.wood, 0.85), p.canvas], p.lamp, 0.048, &[-5.2]);
    bulbs(&mut b.geo, Vec3::new(9.0, 3.95, -0.6), Vec3::new(12.7, 3.0, 0.0), 0.25, 0.7, p.lamp);
    let m = b.geo.part(Surface::Trim);
    m.beam(Vec3::new(12.7, h.sheer(12.7), 0.0), Vec3::new(12.75, 3.05, 0.0), 0.08, rgba(p.wood));
    b
}

/// The saloon: a bus body on baulks, a little off the middle.
fn bus(b: &mut BoatModel, h: &Hull, p: &Paint) {
    let (x0, x1, off) = (-1.2f32, 8.9f32, -0.55f32);
    let y = h.sheer(5.0) + 0.22;
    let (cream, paint) = (mul(p.upper, 1.15), p.accent);
    let ring = |up: f32, inset: f32| -> Vec<Vec3> { round_rect([x0 + inset * 1.2, x1 - inset * 1.2], 2.56 - 2.0 * inset, (0.34 - inset * 0.5).max(0.08), y + up).into_iter().map(|q| q + Vec3::Z * off).collect() };
    let away = outward(&ring(0.0, 0.0));
    let (sill, head) = (1.06f32, 1.88f32);
    let rust = |c: Rgb, q: Vec3| mix(c, RUST, 0.55 * ((q.x * 2.3 + q.z).sin() * (q.x * 5.1).cos()).max(0.0) * (1.0 - (q.y - y) / 0.9).clamp(0.0, 1.0));
    let m = b.geo.part(Surface::Matte);
    sheet(m, &[ring(0.0, 0.03), ring(0.30, 0.0), ring(0.72, 0.0)], Grain::Along, |c| away[c], |q, _, _| rust(paint, q));
    sheet(m, &[ring(0.72, 0.0), ring(0.80, 0.0)], Grain::Along, |c| away[c], |_, _, _| mul(cream, 0.9));
    sheet(m, &[ring(0.80, 0.0), ring(sill, 0.0)], Grain::Along, |c| away[c], |q, _, _| rust(cream, q));
    sheet(m, &[ring(head, 0.05), ring(2.16, 0.10), ring(2.36, 0.28), ring(2.46, 0.62), ring(2.48, 1.2)], Grain::Along, |c| away[c], |q, _, _| mix(cream, RUST, 0.25 * (q.x * 3.7).sin().max(0.0)));
    sheet(b.geo.part(Surface::Trim), &[ring(0.12, 0.06), ring(sill, 0.06)], Grain::Along, |c| -away[c], |_, _, _| mul(cream, 0.6));
    let n = away.len() - 1;
    b.geo.part(Surface::Matte).cap(&ring(0.12, 0.06)[..n], Vec3::Y, rgba([0.16, 0.16, 0.16]));
    let m = b.geo.part(Surface::Trim);
    m.cap(&ring(2.18, 0.12)[..n], -Vec3::Y, rgba(mul(cream, 0.75)));
    // The windows' sill, and the wall over them, inside.
    sheet(m, &[ring(sill, 0.0), ring(sill, 0.06)], Grain::Along, |_| Vec3::Y, |_, _, _| mul(cream, 0.7));
    sheet(m, &[ring(head, 0.05), ring(2.18, 0.12)], Grain::Along, |c| -away[c], |_, _, _| mul(cream, 0.6));
    panes(b, &ring(sill, 0.0), &ring(head, 0.05), 1.15, 0.07, mul(cream, 0.85), mul(p.lamp, 0.5));
    let floor = y + 0.13;
    let m = b.geo.part(Surface::Wood);
    for k in 0..5 {
        // (The deck rises toward the bow, the bus stands level.)
        let x = x0 + 0.6 + 2.2 * k as f32;
        let (lo, hi) = (h.sheer(x) + 0.01, y + 0.02);
        m.boxed(Vec3::new(x, (lo + hi) * 0.5, off), Vec3::new(0.22, hi - lo, 2.7), 0.0, rgba(mul(p.wood, 0.6)));
    }
    // Seats in pairs either side of the way through.
    for k in 0..10 {
        let x = x0 + 0.9 + 0.86 * k as f32;
        for s in [-1.0f32, 1.0] {
            bench(b, Vec3::new(x, floor, off + 0.72 * s), 0.0, 0.86, 2, mix(p.body, [0.1; 3], 0.3), STEEL);
        }
    }
    b.geo.lod(Lod::Near, |g| {
        // Its face: lamps, a bumper, the box where the route was.
        let m = g.part(Surface::Matte);
        for s in [-1.0f32, 1.0] {
            swept(m, &[(Vec3::new(x1 - 0.02, y + 0.50, off + 0.86 * s), 0.13), (Vec3::new(x1 + 0.05, y + 0.50, off + 0.86 * s), 0.12), (Vec3::new(x1 + 0.05, y + 0.50, off + 0.86 * s), 0.0)], 10, WHITISH);
        }
        m.boxed(Vec3::new(x1 + 0.07, y + 0.20, off), Vec3::new(0.10, 0.16, 2.3), 0.0, rgba([0.45, 0.45, 0.44]));
        m.boxed(Vec3::new(x1 - 0.06, y + 2.02, off), Vec3::new(0.10, 0.20, 1.3), 0.0, rgba(SOOT));
        // The door, folded back, by the way aboard.
        m.boxed(Vec3::new(x0 - 0.02, y + 1.02, off + 0.45), Vec3::new(0.05, 1.8, 0.8), 0.0, rgba(SOOT));
        // A roof rack with what does not fit inside.
        let rack = |x: f32, z: f32| Vec3::new(x, y + 2.56, off + z);
        for s in [-0.72f32, 0.72] {
            rod(m, rack(x0 + 1.0, s), rack(x1 - 2.2, s), 0.02, 5, STEEL);
        }
        for k in 0..9 {
            let x = x0 + 1.1 + 0.8 * k as f32;
            rod(m, rack(x, -0.72), rack(x, 0.72), 0.014, 4, STEEL);
            if k % 2 == 0 {
                [-0.72f32, 0.72].into_iter().for_each(|s| rod(m, rack(x, s) - Vec3::Y * 0.17, rack(x, s), 0.016, 4, STEEL));
            }
        }
        for (k, (x, w)) in [(0.9f32, 0.9f32), (2.2, 0.7), (3.3, 1.1), (5.2, 0.8)].into_iter().enumerate() {
            let c = [p.canvas, mul(p.wood, 1.1), [0.30, 0.31, 0.24], [0.42, 0.10, 0.06]][k];
            g.part(if k % 2 == 0 { Surface::Tarp } else { Surface::Wood }).boxed(Vec3::new(x, y + 2.78, off + 0.1 * k as f32 - 0.15), Vec3::new(w, 0.42, 0.95), 0.12 * k as f32, rgba(c));
        }
    });
    // One headlamp still works, and a lamp hangs inside.
    lamp(b, Vec3::new(2.0, y + 2.14, off), p.lamp, 0.038);
    lamp(b, Vec3::new(5.8, y + 2.14, off), p.lamp, 0.038);
    glimmer(b, Vec3::new(4.0, y + 1.9, off), p.lamp, 0.096);
    lit(b, [x0 + 0.2, x1 - 0.3], [off - 1.15, off + 1.15], floor, true, [0.16; 3]);
}

/// The crew's shack, and the wheel in the box on top of it.
fn shack(b: &mut BoatModel, h: &Hull, p: &Paint) {
    let y0 = h.deck + 0.02;
    let (x0, x1, w, tall) = (-12.3f32, -8.8f32, 2.55f32, 2.35f32);
    let at = |x: f32, z: f32| Vec3::new(x, y0, z);
    sheets(b, p, at(x0, w), at(x1, w), tall, Vec3::Z, 1);
    sheets(b, p, at(x0, -w), at(x1, -w), tall - 0.05, -Vec3::Z, 2);
    sheets(b, p, at(x0, -w), at(x0, w), tall, -Vec3::X, 3);
    sheets(b, p, at(x1, -w), at(x1, -0.1), tall, Vec3::X, 4);
    sheets(b, p, at(x1, 0.8), at(x1, w), tall, Vec3::X, 5);
    // Its roof, sheets lapped over each other, stones to hold them.
    for k in 0..5u64 {
        let z = -w - 0.2 + (2.0 * w + 0.4) * (k as f32 + 0.5) / 5.0;
        // (No two end in line.)
        let (r, up, odd) = (hash2(0x5A, k), y0 + tall + 0.02 * (k % 2) as f32, 0.03 * (k * 2 % 5) as f32);
        b.geo.part(Surface::Metal).slab(Vec3::new(x0 - 0.25 - odd, up + 0.04, z), Vec3::new(x1 + 0.30 - odd, up + 0.10, z), (2.0 * w + 0.4) / 5.0 + 0.10, 0.03, rgba(scrap(p, r)));
    }
    b.geo.lod(Lod::Near, |g| {
        for (x, z) in [(-12.2f32, 1.9f32), (-9.0, 2.2), (-12.1, -2.1), (-8.9, -1.8)] {
            let on = stood(g, Vec3::new(x, y0 + tall + 0.3, z), 0.0);
            g.part(Surface::Stone).boxed(on + Vec3::Y * 0.07, Vec3::new(0.26, 0.16, 0.20), x, rgba([0.30, 0.30, 0.29]));
        }
        // A window that came from a house.
        for s in [-1.0f32, 1.0] {
            g.part(Surface::Trim).boxed(Vec3::new(-10.7, y0 + 1.45, (w + 0.03) * s), Vec3::new(1.05, 0.80, 0.05), 0.0, rgba(p.upper));
        }
    });
    for s in [-1.0f32, 1.0] {
        let m = b.geo.part(Surface::Glass);
        m.boxed(Vec3::new(-10.7, y0 + 1.45, (w + 0.045) * s), Vec3::new(0.86, 0.62, 0.05), 0.0, rgba([0.035, 0.050, 0.058]));
        let glow = b.geo.part(Surface::Glow);
        let from = glow.positions.len();
        glow.decal(Vec3::new(-10.7, y0 + 1.45, (w + 0.074) * s), Vec3::X, Vec3::Y, 0.84, 0.60, Vec3::Z * s, rgba(mul(p.lamp, 0.32)));
        glow.colors[from..].iter_mut().for_each(|c| c[3] = crate::NIGHT_MARK);
    }
    // The wheel's box: boards below, three old windows, a slanted lid.
    let floor = y0 + tall + 0.14;
    let (cx, cz) = (-10.25f32, -0.35f32);
    let box_line: Vec<Vec3> = [(1.15f32, 1.15f32), (1.15, -1.15), (-1.15, -1.15), (-1.15, 1.15), (1.15, 1.15)].iter().map(|(x, z)| Vec3::new(cx + x, floor, cz + z)).collect();
    let sides = [Vec3::X, -Vec3::Z, -Vec3::X, Vec3::Z];
    for (k, d) in sides.into_iter().enumerate() {
        let (a, z) = (box_line[k], box_line[k + 1]);
        let c = [mul(p.wood, 1.1), scrap(p, 4), mul(p.wood, 0.9), scrap(p, 1)][k];
        let m = b.geo.part(if k % 2 == 0 { Surface::Wood } else { Surface::Metal });
        let back = k == 2;
        let up = if back { 1.95 } else { 0.95 };
        // (Down to the sheets of the roof it stands on.)
        let low = Vec3::Y * 0.11;
        m.quad_facing([a - low, z - low, z + Vec3::Y * up, a + Vec3::Y * up], d, rgba(c));
        m.quad_facing([a - d * 0.03, z - d * 0.03, z - d * 0.03 + Vec3::Y * up, a - d * 0.03 + Vec3::Y * up], -d, rgba(mul(c, 0.8)));
        if !back {
            panes(b, &[a + Vec3::Y * 0.95, a.lerp(z, 0.5) + Vec3::Y * 0.95, z + Vec3::Y * 0.95], &[a + Vec3::Y * 1.78, a.lerp(z, 0.5) + Vec3::Y * 1.80, z + Vec3::Y * 1.78], 0.9, 0.08, p.upper, mul(p.lamp, 0.35));
        }
    }
    b.geo.part(Surface::Metal).slab(Vec3::new(cx - 1.45, floor + 1.90, cz), Vec3::new(cx + 1.55, floor + 2.04, cz), 2.8, 0.04, rgba(scrap(p, 1)));
    b.geo.part(Surface::Wood).cap(&box_line[..4], Vec3::Y, rgba(mul(p.wood, 0.7)));
    helm(b, Vec3::new(cx - 0.1, floor + 0.01, cz), 0.0, p.wood, mul(p.wood, 0.8));
    let crown = floor + 1.97;
    side_lights(&mut b.geo, cx + 0.6, floor + 0.80, 1.55);
    // A stovepipe with its hat, an aerial, a dish.
    let foot = Vec3::new(-11.9, y0 + tall, 1.5);
    let m = b.geo.part(Surface::Rust);
    swept(m, &[(foot, 0.13), (foot + Vec3::new(0.05, 1.5, 0.0), 0.13), (foot + Vec3::new(-0.06, 2.75, 0.05), 0.13)], 9, [0.12, 0.085, 0.065]);
    let hat = foot + Vec3::new(-0.06, 2.88, 0.05);
    swept(m, &[(hat, 0.26), (hat + Vec3::Y * 0.02, 0.26), (hat + Vec3::Y * 0.20, 0.02)], 9, [0.12, 0.085, 0.065]);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        for k in 0..3 {
            let (s, c) = (k as f32 * 2.1).sin_cos();
            rod(m, hat - Vec3::new(c * 0.13, 0.18, s * 0.13), hat + Vec3::new(c * 0.13, 0.12, s * 0.13), 0.012, 4, SOOT);
        }
        let pole = Vec3::new(cx - 0.9, crown, cz - 0.8);
        for (y, w) in [(0.55f32, 0.62f32), (0.72, 0.48), (0.88, 0.36)] {
            rod(m, pole + Vec3::new(-w * 0.5, y, 0.0), pole + Vec3::new(w * 0.5, y, 0.0), 0.010, 4, STEEL);
        }
        let dish = Vec3::new(cx + 0.7, crown + 0.42, cz + 0.8);
        let face = Vec3::new(0.35, 0.55, 0.75).normalize();
        swept(m, &[(dish, 0.02), (dish + face * 0.05, 0.22), (dish + face * 0.13, 0.36), (dish + face * 0.12, 0.35), (dish + face * 0.02, 0.02)], 12, WHITISH);
        rod(m, Vec3::new(dish.x, crown, dish.z), dish, 0.02, 5, STEEL);
    });
    mast(&mut b.geo, Vec3::new(cx - 0.9, crown - 0.02, cz - 0.8), 7.05 - crown, 0.03, STEEL);
    lamp(b, Vec3::new(-8.64, y0 + tall - 0.05, 0.35), p.lamp, 0.042);
}
