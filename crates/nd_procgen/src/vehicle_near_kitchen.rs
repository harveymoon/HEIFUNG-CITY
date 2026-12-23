//! [r45-cars] Food trucks and carts: the serving hatch with its flap, the
//! kitchen behind it, the trade's sign on the roof, a cart's display case
//! and canopy. The truck itself is a van (`cab`). `VehicleModel::boxed` 1
//! is a truck open for business, its hatch up.

use super::marks::{letters, side_sign};
use super::near::*;
use super::skin::*;
use super::*;
use glam::Quat;

const WARM: [f32; 3] = [2.1, 1.7, 1.1];
const BULB: [f32; 3] = [2.8, 2.1, 1.0];

fn stainless(ao: f32) -> [f32; 4] {
    part([0.52, 0.525, 0.535], kind::ALLOY, ao)
}

/// What a truck of this kind sells, on its signs.
pub(super) fn trade(k: u8) -> &'static str {
    ["ICE CREAM", "TACOS", "NOODLES", "KEBAB", "COFFEE", "HOT DOGS", "FRESH FRUIT"][k as usize % 7]
}

/// A truck's serving hatch: along the truck, and its lower and upper edge.
pub(super) const HATCH: ((f32, f32), (f32, f32)) = ((-2.0, 0.6), (1.15, 2.10));

/// A patch seen from both sides.
fn cloth(m: &mut MeshData, q: [Vec3; 4], c: [f32; 4]) {
    let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Y);
    for n in [n, -n] {
        strip4(m, q.map(|p| (p, n)), c);
    }
}

/// The scalloped edge of an awning from `a` to `b`, `drop` deep, its flaps
/// in two colors by turns.
fn valance(m: &mut MeshData, a: Vec3, b: Vec3, drop: f32, one: [f32; 4], two: [f32; 4]) {
    let n = ((b - a).length() / 0.20).round().max(3.0) as usize;
    for i in 0..n {
        let at = |t: f32, d: f32| a.lerp(b, (i as f32 + t) / n as f32) - Vec3::Y * d * drop;
        let c = if i % 2 == 0 { one } else { two };
        cloth(m, [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 0.62), at(0.0, 0.62)], c);
        cloth(m, [at(0.0, 0.62), at(1.0, 0.62), at(0.82, 0.90), at(0.18, 0.90)], c);
        cloth(m, [at(0.18, 0.90), at(0.82, 0.90), at(0.62, 1.0), at(0.38, 1.0)], c);
    }
}

/// Bulbs on a cable from `a` to `b`.
fn bulbs(b: &mut B, from: Vec3, to: Vec3, n: usize, close: bool) {
    let at = |t: f32| from.lerp(to, t) - Vec3::Y * 0.035 * (t * n as f32 * std::f32::consts::PI).sin().abs();
    if close {
        let line: Vec<(Vec3, f32)> = (0..=n * 4).map(|i| (at(i as f32 / (n * 4) as f32) + Vec3::Y * 0.03, 0.004)).collect();
        hose(&mut b.body, &line, 4, false, plastic(1.0));
    }
    for i in 0..=n {
        let p = at(i as f32 / n as f32);
        puff(&mut b.lights, p - Vec3::Y * 0.012, ID, Vec3::new(0.026, 0.032, 0.026), 0.024, 1, c4(BULB));
    }
}

/// Everything on a food truck's box: the band is drawn already.
pub(super) fn truck(b: &mut B, k: u8, hw: f32, top: f32, col: [f32; 3], accent: [f32; 3], sign: [f32; 3], open: bool) {
    let ((x0, x1), (y0, y1)) = HATCH;
    let (mid, half) = ((x0 + x1) * 0.5, (x1 - x0) * 0.5);
    side_sign(b, mid, 2.42, hw, 2.9, 0.36, accent, sign, trade(k));
    let Some(d) = b.near else {
        far_truck(b, k, hw, top, col, accent, sign, open);
        return;
    };
    let close = d.close();
    let flap = paint(mul(accent, 0.90));
    // The gutter over it, its frame.
    puff(&mut b.body, Vec3::new(mid, y1 + 0.075, hw + 0.012), ID, Vec3::new(half + 0.10, 0.014, 0.034), 0.010, 1, stainless(1.0));
    for (c, h) in [
        (Vec3::new(mid, y0 - 0.025, hw), Vec3::new(half + 0.05, 0.026, 0.016)),
        (Vec3::new(mid, y1 + 0.025, hw), Vec3::new(half + 0.05, 0.026, 0.016)),
        (Vec3::new(x0 - 0.025, (y0 + y1) * 0.5, hw), Vec3::new(0.026, (y1 - y0) * 0.5, 0.016)),
        (Vec3::new(x1 + 0.025, (y0 + y1) * 0.5, hw), Vec3::new(0.026, (y1 - y0) * 0.5, 0.016)),
    ] {
        puff(&mut b.body, c, ID, h, 0.008, 1, stainless(1.0));
    }
    if open {
        // The flap up on its struts: an awning with a scalloped edge.
        let (inner, outer) = (Vec3::new(mid, y1 + 0.075, hw + 0.03), Vec3::new(mid, y1 + 0.41, hw + 1.20));
        let along = outer - inner;
        let tilt = Quat::from_rotation_x(-(along.y).atan2(along.z));
        let c = (inner + outer) * 0.5;
        puff(&mut b.body, c, tilt, Vec3::new(half + 0.04, 0.014, along.length() * 0.5), 0.010, 1, flap);
        let edge = |x: f32| Vec3::new(x, outer.y - 0.005, outer.z + 0.004);
        valance(&mut b.body, edge(x0 - 0.04), edge(x1 + 0.04), 0.17, paint(accent), paint(mix(col, [0.8, 0.78, 0.72], 0.6)));
        for x in [x0 + 0.03, x1 - 0.03] {
            let (foot, head) = (Vec3::new(x, y1 - 0.34, hw + 0.01), Vec3::new(x, inner.y + along.y * 0.62 - 0.02, inner.z + along.z * 0.62));
            hose(&mut b.body, &[(foot, 0.016), (foot.lerp(head, 0.55), 0.016)], 6, true, plastic(1.0));
            hose(&mut b.body, &[(foot.lerp(head, 0.5), 0.008), (head, 0.008)], 6, true, stainless(1.0));
        }
        bulbs(b, Vec3::new(x0, outer.y - 0.06, outer.z - 0.05), Vec3::new(x1, outer.y - 0.06, outer.z - 0.05), 8, close);
        // The shelf out over the sidewalk, on its brackets.
        puff(&mut b.body, Vec3::new(mid, y0 - 0.02, hw + 0.21), ID, Vec3::new(half + 0.03, 0.016, 0.19), 0.008, 1, stainless(1.0));
        for x in [x0 + 0.2, mid, x1 - 0.2] {
            hose(&mut b.body, &[(Vec3::new(x, y0 - 0.26, hw + 0.01), 0.010), (Vec3::new(x, y0 - 0.04, hw + 0.33), 0.010)], 5, true, stainless(0.9));
        }
        if close {
            kitchen(b, k, hw, accent, sign);
        } else {
            let q = |x: f32, y: f32| (Vec3::new(x, y, hw + 0.010), Vec3::Z);
            strip4(&mut b.body, [q(x0, y0), q(x1, y0), q(x1, y1), q(x0, y1)], part([0.10, 0.09, 0.08], kind::TRIM, 0.4));
            strip4(&mut b.lights, [q(x0 + 0.1, y1 - 0.30), q(x1 - 0.1, y1 - 0.30), q(x1 - 0.1, y1 - 0.06), q(x0 + 0.1, y1 - 0.06)].map(|(p, n)| (p + n * 0.004, n)), c4(mul(WARM, 0.55)));
        }
    } else {
        // Shut: the flap on its hinge with two pressed fields and its
        // latches, the shelf folded down under it.
        puff(&mut b.body, Vec3::new(mid, (y0 + y1) * 0.5, hw + 0.016), ID, Vec3::new(half - 0.006, (y1 - y0) * 0.5 - 0.006, 0.014), 0.012, 1, flap);
        hose(&mut b.body, &[(Vec3::new(x0, y1 - 0.004, hw + 0.032), 0.011), (Vec3::new(x1, y1 - 0.004, hw + 0.032), 0.011)], 6, true, stainless(0.9));
        for (a, z) in [(x0 + 0.10, mid - 0.07), (mid + 0.07, x1 - 0.10)] {
            for y in lines(y0 + 0.16, y1 - 0.16, 0.13) {
                puff(&mut b.body, Vec3::new((a + z) * 0.5, y, hw + 0.030), ID, Vec3::new((z - a) * 0.5, 0.012, 0.007), 0.006, 1, flap);
            }
        }
        for x in [x0 + 0.30, x1 - 0.30] {
            puff(&mut b.body, Vec3::new(x, y0 + 0.055, hw + 0.036), ID, Vec3::new(0.055, 0.030, 0.012), 0.008, 1, stainless(1.0));
        }
        puff(&mut b.body, Vec3::new(mid, y0 - 0.20, hw + 0.022), ID, Vec3::new(half - 0.02, 0.145, 0.012), 0.008, 1, stainless(1.0));
    }
    // ── the road side: the trade in big letters ──
    letters(&mut b.body, Vec3::new(mid, 1.72, -hw - 0.004), -Vec3::Z, 3.0, 0.62, trade(k), accent);
    // ── the roof: air conditioning, a vent, the sign ──
    puff(&mut b.body, Vec3::new(-1.9, top + 0.105, 0.0), ID, Vec3::new(0.36, 0.125, 0.40), 0.035, if close { 2 } else { 1 }, part([0.60, 0.60, 0.61], kind::TRIM, 1.0));
    if close {
        turned(&mut b.body, Vec3::new(-1.9, top + 0.225, 0.0), Vec3::Y, &[(0.0, 0.25, true), (0.012, 0.25, true), (0.012, 0.225, true), (-0.02, 0.21, true), (-0.02, 0.0, false)], 24, plastic(0.4));
        for a in 0..4 {
            let r = Quat::from_rotation_y(a as f32 * std::f32::consts::FRAC_PI_4);
            puff(&mut b.body, Vec3::new(-1.9, top + 0.232, 0.0), r, Vec3::new(0.235, 0.004, 0.006), 0.003, 1, plastic(1.0));
        }
    }
    if k != 0 {
        turned(&mut b.body, Vec3::new(-1.0, top - 0.05, -0.55), Vec3::Y, &[(0.0, 0.075, false), (0.34, 0.075, true), (0.34, 0.13, true), (0.37, 0.13, true), (0.43, 0.02, false), (0.43, 0.0, false)], if close { 16 } else { 7 }, stainless(1.0));
    }
    roof_sign(b, k, top, accent, sign, close);
}

/// The far model's hatch, shelf and roof.
#[allow(clippy::too_many_arguments)]
fn far_truck(b: &mut B, k: u8, hw: f32, top: f32, col: [f32; 3], accent: [f32; 3], sign: [f32; 3], open: bool) {
    let ((x0, x1), (y0, y1)) = HATCH;
    let (mid, ym) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let pale = [0.62, 0.63, 0.66];
    if open {
        b.body.decal(Vec3::new(mid, ym, hw + 0.012), Vec3::X, Vec3::Y, x1 - x0, y1 - y0, Vec3::Z, c4([0.10, 0.09, 0.08]));
        b.lights.decal(Vec3::new(mid, y1 - 0.20, hw + 0.016), Vec3::X, Vec3::Y, x1 - x0 - 0.2, 0.26, Vec3::Z, c4(mul(WARM, 0.55)));
        b.bx((mid, y0, hw + 0.2), (x1 - x0 + 0.1, 0.06, 0.42), pale);
        let q = [Vec3::new(x0 - 0.04, y1 + 0.075, hw), Vec3::new(x1 + 0.04, y1 + 0.075, hw), Vec3::new(x1 + 0.04, y1 + 0.41, hw + 1.2), Vec3::new(x0 - 0.04, y1 + 0.41, hw + 1.2)];
        b.body.quad_facing(q, Vec3::new(0.0, 0.95, -0.3), c4(accent));
        b.body.quad_facing(q.map(|p| p - Vec3::Y * 0.02), Vec3::new(0.0, -0.95, 0.3), c4(mul(accent, 0.6)));
        let skirt = [q[3], q[2], q[2] - Vec3::Y * 0.15, q[3] - Vec3::Y * 0.15];
        b.body.quad_facing(skirt, Vec3::Z, c4(mix(accent, col, 0.5)));
        b.lights.boxed(Vec3::new(mid, y1 + 0.33, hw + 1.15), Vec3::new(x1 - x0, 0.05, 0.05), 0.0, c4(mul(BULB, 0.6)));
    } else {
        b.body.decal(Vec3::new(mid, ym, hw + 0.012), Vec3::X, Vec3::Y, x1 - x0, y1 - y0, Vec3::Z, c4(mul(accent, 0.85)));
        b.body.decal(Vec3::new(mid, y0 - 0.20, hw + 0.016), Vec3::X, Vec3::Y, x1 - x0, 0.29, Vec3::Z, c4(pale));
    }
    b.bx((-1.9, top + 0.12, 0.0), (0.7, 0.24, 0.8), [0.7, 0.7, 0.72]);
    match k {
        // A giant cone and a scoop.
        0 => {
            b.body.cylinder(Vec2::new(0.6, 0.0), 0.08, 0.32, top, top + 0.8, 8, c4([0.78, 0.55, 0.25]));
            b.body.cylinder(Vec2::new(0.6, 0.0), 0.36, 0.2, top + 0.8, top + 1.1, 8, c4([0.95, 0.75, 0.82]));
        }
        // A noodle bowl.
        2 => b.body.cylinder(Vec2::new(0.4, 0.0), 0.22, 0.42, top, top + 0.3, 8, c4(accent)),
        // A spit: the kebab cone.
        3 => b.body.cylinder(Vec2::new(0.4, 0.0), 0.12, 0.26, top, top + 0.6, 8, c4([0.5, 0.25, 0.1])),
        // A lit sign board on the roof.
        _ => b.lights.boxed(Vec3::new(0.3, top + 0.35, 0.0), Vec3::new(1.4, 0.5, 0.08), 0.0, c4(sign)),
    }
}

/// The trade's sign on the roof: a cone, a bowl, a spit, or a lit board.
fn roof_sign(b: &mut B, k: u8, top: f32, accent: [f32; 3], sign: [f32; 3], close: bool) {
    let n = if close { 28 } else { 10 };
    let gloss = |c: [f32; 3]| part(c, kind::GLOSS_BLACK, 1.0);
    let dome = |r: f32, h: f32, from: f32| -> Vec<(f32, f32, bool)> { (0..=6).map(|i| lerp(from, 1.0, i as f32 / 6.0)).map(|t| (h * t, r * (1.0 - (t * t).min(1.0)).max(0.0).sqrt(), false)).collect() };
    match k {
        0 => {
            let at = Vec3::new(0.6, top - 0.02, 0.0);
            // The wafer, its lip and the lattice pressed into it.
            turned(&mut b.body, at, Vec3::Y, &[(0.0, 0.0, true), (0.0, 0.09, true), (0.70, 0.30, true), (0.72, 0.335, true), (0.86, 0.35, true), (0.86, 0.30, false)], n, part([0.55, 0.33, 0.12], kind::ROUGH, 1.0));
            if close {
                for s in [-1.0f32, 1.0] {
                    for i in 0..9 {
                        let line: Vec<(Vec3, f32)> = (0..=8).map(|j| j as f32 / 8.0).map(|t| {
                            let a = (i as f32 / 9.0 + s * t * 0.33) * std::f32::consts::TAU;
                            (at + Vec3::new(a.cos() * lerp(0.09, 0.30, t), t * 0.70, a.sin() * lerp(0.09, 0.30, t)), 0.007)
                        }).collect();
                        hose(&mut b.body, &line, 4, false, part([0.40, 0.22, 0.07], kind::ROUGH, 0.8));
                    }
                }
            }
            for (y, r, c) in [(0.84, 0.35, [0.80, 0.42, 0.52]), (1.02, 0.25, [0.82, 0.76, 0.62])] {
                turned(&mut b.body, at + Vec3::Y * y, Vec3::Y, &dome(r, r * 0.86, -0.12), n, gloss(c));
            }
            turned(&mut b.lights, at + Vec3::Y * 1.21, Vec3::Y, &dome(0.055, 0.055, -0.9), n / 2, c4(mul(sign, 0.8)));
        }
        2 => {
            let at = Vec3::new(0.4, top - 0.02, 0.0);
            turned(&mut b.body, at, Vec3::Y, &[(0.0, 0.20, true), (0.05, 0.20, true), (0.06, 0.24, false), (0.18, 0.38, false), (0.32, 0.435, true), (0.325, 0.415, true), (0.27, 0.39, false), (0.27, 0.0, false)], n, gloss(accent));
            turned(&mut b.body, at + Vec3::Y * 0.245, Vec3::Y, &[(0.0, 0.442, true), (0.022, 0.444, true)], n, gloss([0.70, 0.62, 0.40]));
            for i in 0..if close { 9 } else { 4 } {
                let w = i as f32;
                let line: Vec<(Vec3, f32)> = (0..=14).map(|j| j as f32 / 14.0 * std::f32::consts::TAU).map(|t| {
                    let r = 0.13 + 0.17 * ((w * 1.7).sin() * 0.5 + 0.5);
                    (at + Vec3::new((t + w).cos() * r + 0.05 * (w * 2.3).sin(), 0.29 + 0.035 * (t * 2.0 + w).sin(), (t + w).sin() * r + 0.05 * (w * 3.1).cos()), 0.018)
                }).collect();
                hose(&mut b.body, &line, 5, false, gloss([0.74, 0.55, 0.22]));
            }
            for z in [-0.035f32, 0.05] {
                hose(&mut b.body, &[(at + Vec3::new(0.16, 0.27, z * 0.4), 0.010), (at + Vec3::new(-0.42, 0.62, z * 2.0), 0.017)], 6, true, gloss([0.35, 0.05, 0.03]));
            }
            // A neon ring under the rim.
            let ring: Vec<(Vec3, f32)> = (0..=24).map(|i| i as f32 / 24.0 * std::f32::consts::TAU).map(|t| (at + Vec3::new(t.cos() * 0.425, 0.205, t.sin() * 0.425), 0.009)).collect();
            hose(&mut b.lights, &ring, 5, false, c4(mul(sign, 0.7)));
        }
        3 => {
            let at = Vec3::new(0.4, top - 0.02, 0.0);
            turned(&mut b.body, at, Vec3::Y, &[(0.0, 0.24, true), (0.03, 0.24, true), (0.035, 0.0, false)], n, stainless(1.0));
            let mut meat: Vec<(f32, f32, bool)> = vec![(0.05, 0.0, true)];
            meat.extend((0..=12).map(|i| i as f32 / 12.0).map(|t| (0.05 + 0.53 * t, lerp(0.12, 0.25, t) + if (t * 12.0) as i32 % 2 == 0 { 0.012 } else { -0.010 }, false)));
            meat.push((0.585, 0.0, false));
            turned(&mut b.body, at, Vec3::Y, &meat, n, part([0.30, 0.115, 0.040], kind::ROUGH, 0.9));
            hose(&mut b.body, &[(at + Vec3::Y * 0.55, 0.012), (at + Vec3::Y * 0.70, 0.012)], 6, true, stainless(1.0));
        }
        _ => {
            let c = Vec3::new(0.3, top + 0.35, 0.0);
            for x in [-0.45f32, 0.45] {
                hose(&mut b.body, &[(c + Vec3::new(x, -0.38, 0.0), 0.018), (c + Vec3::new(x, -0.20, 0.0), 0.018)], 6, false, plastic(1.0));
            }
            board(b, c, Vec3::new(0.70, 0.25, 0.045), trade(k), accent, sign);
        }
    }
}

/// A lit board along the vehicle with `text` on both faces.
fn board(b: &mut B, c: Vec3, h: Vec3, text: &str, accent: [f32; 3], sign: [f32; 3]) {
    puff(&mut b.body, c, ID, h, 0.018, 1, part(accent, kind::GLOSS_BLACK, 1.0));
    let ink = crate::logo::Paint { brand: [0.012; 3], deep: [0.012; 3], accent: [0.012; 3], light: [0.012; 3], dark: [0.012; 3] };
    for s in [-1.0f32, 1.0] {
        let q = |u: f32, v: f32| (c + Vec3::new(u * (h.x - 0.035), v * (h.y - 0.035), s * (h.z + 0.002)), Vec3::Z * s);
        strip4(&mut b.lights, [q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0), q(-1.0, 1.0)], c4(mul(sign, 0.62)));
        crate::logo::sign_line(&mut b.lights, c + Vec3::Z * s * (h.z + 0.0035), Vec3::X * s, Vec3::Z * s, h.x * 2.0 - 0.20, h.y * 2.0 - 0.16, None, text, &ink, crate::logo::Ink::Brand);
    }
}

/// Behind an open hatch: walls of steel, a hood over the stove, shelves, a
/// menu, the counter with what stands on it.
fn kitchen(b: &mut B, k: u8, hw: f32, accent: [f32; 3], sign: [f32; 3]) {
    let ((x0, x1), (y0, _)) = HATCH;
    let (a, z) = (x0 - 0.38, x1 + 0.24);
    let (fl, ce) = (0.64, 2.62);
    let (back, front) = (-0.93f32, hw - 0.05);
    let wall = stainless(0.42);
    let mut plane = |q: [Vec3; 4], n: Vec3, c: [f32; 4]| strip4(&mut b.body, q.map(|p| (p, n)), c);
    let v = Vec3::new;
    // Steel sheets along the back, a joint between each two.
    for w in lines(a, z, 0.72).windows(2) {
        plane([v(w[0] + 0.004, fl, back), v(w[1] - 0.004, fl, back), v(w[1] - 0.004, ce, back), v(w[0] + 0.004, ce, back)], Vec3::Z, wall);
    }
    plane([v(a, fl, back), v(a, fl, front), v(a, ce, front), v(a, ce, back)], Vec3::X, wall);
    plane([v(z, fl, back), v(z, fl, front), v(z, ce, front), v(z, ce, back)], -Vec3::X, wall);
    plane([v(a, ce, back), v(z, ce, back), v(z, ce, front), v(a, ce, front)], -Vec3::Y, part([0.55, 0.55, 0.54], kind::TRIM, 0.5));
    plane([v(a, fl, back), v(z, fl, back), v(z, fl, front), v(a, fl, front)], Vec3::Y, part([0.10, 0.06, 0.05], kind::ROUGH, 0.3));
    // The curb side's own lining, under and over the hatch.
    plane([v(a, fl, front), v(z, fl, front), v(z, y0 - 0.05, front), v(a, y0 - 0.05, front)], -Vec3::Z, wall);
    let mid = (a + z) * 0.5;
    let half = (z - a) * 0.5;
    let m = &mut b.body;
    // The counter inside the hatch; the bench along the back with doors.
    puff(m, v((x0 + x1) * 0.5, y0 - 0.02, hw - 0.17), ID, v((x1 - x0) * 0.5 + 0.06, 0.018, 0.17), 0.010, 1, stainless(0.9));
    puff(m, v(mid, fl + 0.84, back + 0.29), ID, v(half - 0.02, 0.022, 0.29), 0.010, 1, stainless(0.7));
    for (i, w) in lines(a + 0.04, z - 0.04, 0.6).windows(2).enumerate() {
        puff(m, v((w[0] + w[1]) * 0.5, fl + 0.43, back + 0.26), ID, v((w[1] - w[0]) * 0.5 - 0.008, 0.36, 0.26), 0.012, 1, stainless(0.45));
        puff(m, v(w[if i % 2 == 0 { 1 } else { 0 }] + if i % 2 == 0 { -0.06 } else { 0.06 }, fl + 0.60, back + 0.535), ID, v(0.008, 0.07, 0.012), 0.006, 1, plastic(0.6));
    }
    let bench = fl + 0.862;
    // A hood over the hot end, a shelf of jars over the cold one.
    let hot = (a + 0.10, a + 1.30);
    let hx = (hot.0 + hot.1) * 0.5;
    puff(m, v(hx, 2.34, back + 0.30), ID, v(0.62, 0.15, 0.30), 0.03, 1, stainless(0.7));
    puff(m, v(hx, 2.17, back + 0.31), ID, v(0.60, 0.025, 0.29), 0.008, 1, plastic(0.4));
    let cold = (hot.1 + 0.14, z - 0.10);
    for y in [1.86f32, 2.18] {
        puff(m, v((cold.0 + cold.1) * 0.5, y, back + 0.14), ID, v((cold.1 - cold.0) * 0.5, 0.012, 0.13), 0.006, 1, stainless(0.6));
        let n = ((cold.1 - cold.0) / 0.155) as usize;
        for i in 0..n {
            let h = mix_hash(k as u64, i as u64 + (y * 10.0) as u64);
            let c = [[0.55, 0.06, 0.03], [0.62, 0.42, 0.05], [0.10, 0.30, 0.08], [0.58, 0.55, 0.48], [0.25, 0.13, 0.06], [0.75, 0.73, 0.68]][(h % 6) as usize];
            let (r, t) = (0.045 + 0.012 * ((h >> 8) % 3) as f32, 0.12 + 0.03 * ((h >> 12) % 3) as f32);
            let at = v(cold.0 + 0.09 + i as f32 * 0.155, y + 0.012, back + 0.14);
            turned(m, at, Vec3::Y, &[(0.0, r, false), (t * 0.8, r, true), (t * 0.82, r * 0.8, true), (t, r * 0.8, true), (t, 0.0, false)], 9, part(c, kind::GLOSS_BLACK, 0.55));
        }
    }
    // What cooks.
    match k {
        0 => {
            // The soft-serve machine and the tubs.
            puff(m, v(hx - 0.1, bench + 0.36, back + 0.30), ID, v(0.30, 0.36, 0.26), 0.03, 2, stainless(0.8));
            for x in [-0.12f32, 0.0, 0.12] {
                turned(m, v(hx - 0.1 + x, bench + 0.30, back + 0.60), Vec3::Y, &[(0.0, 0.014, false), (0.05, 0.028, false), (0.09, 0.030, true), (0.09, 0.0, false)], 10, part(CHROME, kind::CHROME, 0.8));
            }
            for (i, c) in [[0.80, 0.42, 0.52], [0.82, 0.76, 0.62], [0.20, 0.10, 0.05], [0.42, 0.62, 0.38]].into_iter().enumerate() {
                puff(m, v(hx + 0.42 + i as f32 * 0.24, bench + 0.06, back + 0.30), ID, v(0.10, 0.07, 0.17), 0.03, 1, part(c, kind::ROUGH, 0.7));
            }
        }
        2 => {
            // Three tall pots.
            for i in 0..3 {
                let at = v(hx - 0.40 + i as f32 * 0.40, bench, back + 0.30);
                turned(m, at, Vec3::Y, &[(0.0, 0.165, false), (0.30, 0.165, true), (0.305, 0.178, true), (0.315, 0.178, true), (0.315, 0.150, true), (0.27, 0.150, true), (0.27, 0.0, false)], 20, stainless(0.8));
                for s in [-1.0f32, 1.0] {
                    puff(m, at + v(s * 0.185, 0.24, 0.0), ID, v(0.022, 0.012, 0.045), 0.008, 1, stainless(0.8));
                }
            }
        }
        3 => {
            // The spit before its glowing plates.
            let at = v(hx, bench, back + 0.34);
            let mut meat: Vec<(f32, f32, bool)> = vec![(0.06, 0.0, true)];
            meat.extend((0..=8).map(|i| i as f32 / 8.0).map(|t| (0.06 + 0.52 * t, lerp(0.09, 0.17, t) + if (t * 8.0) as i32 % 2 == 0 { 0.008 } else { -0.006 }, false)));
            meat.push((0.585, 0.0, false));
            turned(m, at, Vec3::Y, &meat, 18, part([0.30, 0.115, 0.040], kind::ROUGH, 0.8));
            hose(m, &[(at, 0.010), (at + Vec3::Y * 0.68, 0.010)], 6, true, stainless(0.9));
            puff(m, v(hx, bench + 0.32, back + 0.06), ID, v(0.24, 0.32, 0.05), 0.02, 1, plastic(0.6));
            for y in [0.14f32, 0.30, 0.46] {
                puff(&mut b.lights, v(hx, bench + y, back + 0.115), ID, v(0.19, 0.045, 0.004), 0.003, 1, c4([1.5, 0.32, 0.06]));
            }
        }
        _ => {
            // A griddle with what lies on it, a fryer.
            puff(m, v(hx, bench + 0.07, back + 0.30), ID, v(0.52, 0.07, 0.26), 0.012, 1, plastic(0.7));
            for i in 0..8 {
                let h = mix_hash(17, i);
                turned(m, v(hx - 0.42 + i as f32 * 0.115, bench + 0.141, back + 0.20 + 0.18 * ((h % 100) as f32 / 100.0)), Vec3::Y, &[(0.0, 0.052, false), (0.012, 0.050, true), (0.014, 0.0, false)], 10, part([[0.52, 0.36, 0.14], [0.26, 0.10, 0.04]][(h >> 9) as usize % 2], kind::ROUGH, 0.8));
            }
        }
    }
    // On the counter: bottles, a napkin box, a tray.
    for (i, c) in [[0.55, 0.03, 0.02], [0.70, 0.45, 0.02], [0.72, 0.70, 0.62]].into_iter().enumerate() {
        turned(m, v(x1 - 0.22 - i as f32 * 0.075, y0 - 0.002, hw - 0.10), Vec3::Y, &[(0.0, 0.028, false), (0.13, 0.028, false), (0.145, 0.018, true), (0.185, 0.006, true), (0.185, 0.0, false)], 10, part(c, kind::GLOSS_BLACK, 0.9));
    }
    puff(m, v(x0 + 0.32, y0 + 0.055, hw - 0.13), ID, v(0.085, 0.058, 0.055), 0.010, 1, stainless(0.9));
    puff(m, v(x0 + 0.32, y0 + 0.118, hw - 0.13), ID, v(0.055, 0.010, 0.030), 0.004, 1, part([0.78, 0.77, 0.74], kind::ROUGH, 1.0));
    puff(m, v((x0 + x1) * 0.5 + 0.1, y0 + 0.006, hw - 0.16), ID, v(0.24, 0.008, 0.13), 0.006, 1, part(mul(accent, 0.8), kind::TRIM, 0.9));
    // The menu over the bench, and the lamp under the ceiling.
    let c = v((cold.0 + cold.1) * 0.5, 2.44, back + 0.035);
    puff(m, c, ID, v(0.58, 0.115, 0.02), 0.008, 1, plastic(0.8));
    let ink = crate::logo::Paint { brand: mul(sign, 0.55), deep: [0.0; 3], accent: [0.0; 3], light: [0.0; 3], dark: [0.0; 3] };
    crate::logo::sign_line(&mut b.lights, c + v(0.0, 0.0, 0.024), Vec3::X, Vec3::Z, 1.02, 0.17, None, trade(k), &ink, crate::logo::Ink::Brand);
    puff(&mut b.lights, v((x0 + x1) * 0.5, ce - 0.03, hw - 0.42), ID, v(0.95, 0.018, 0.045), 0.010, 1, c4(WARM));
}

/// A three-wheeler cart behind its little cab: a counter with a glass case
/// on it, a canopy over it with the trade's board.
#[allow(clippy::too_many_arguments)]
pub(super) fn cart(b: &mut B, k: u8, x: (f32, f32), hw: f32, col: [f32; 3], accent: [f32; 3], sign: [f32; 3], open: bool) {
    let mid = (x.0 + x.1) * 0.5;
    let half = (x.1 - x.0) * 0.5;
    let (y0, y1, y2, top) = (0.47, 1.02, 1.56, 2.12);
    let Some(d) = b.near else {
        b.bx((mid, 1.02, 0.0), (half * 2.0, 1.08, hw * 2.0), col);
        b.bx((mid + 0.1, 0.40, 0.0), (half * 2.0, 0.12, 0.7), TRIM);
        for s in [-1.0f32, 1.0] {
            b.body.decal(Vec3::new(mid, 1.27, s * (hw + 0.012)), Vec3::X, Vec3::Y, half * 1.7, 0.46, Vec3::Z * s, c4(GLASS));
            b.body.decal(Vec3::new(mid, 0.74, s * (hw + 0.012)), Vec3::X, Vec3::Y, half * 1.95, 0.16, Vec3::Z * s, c4(accent));
        }
        if open {
            b.lights.decal(Vec3::new(mid, 1.27, hw + 0.02), Vec3::X, Vec3::Y, half * 1.6, 0.40, Vec3::Z, c4([1.6, 1.3, 0.8]));
        }
        for (px, pz) in [(x.0 + 0.05, hw - 0.05), (x.1 - 0.05, hw - 0.05), (x.0 + 0.05, -hw + 0.05), (x.1 - 0.05, -hw + 0.05)] {
            b.bx((px, 1.84, pz), (0.05, 0.54, 0.05), TRIM);
        }
        b.bx((mid, top, 0.0), (half * 2.0 + 0.16, 0.07, hw * 2.0 + 0.10), accent);
        b.lights.boxed(Vec3::new(mid, top + 0.20, 0.0), Vec3::new(1.4, 0.26, 0.07), 0.0, c4(sign));
        return;
    };
    let close = d.close();
    let v = Vec3::new;
    let (c, white) = (paint(col), part([0.74, 0.72, 0.66], kind::GLOSS_BLACK, 1.0));
    // ── the box ──
    puff(&mut b.body, v(mid, (y0 + y1) * 0.5, 0.0), ID, v(half, (y1 - y0) * 0.5, hw), 0.035, if close { 3 } else { 1 }, c);
    puff(&mut b.body, v(mid, y1 + 0.012, 0.0), ID, v(half + 0.015, 0.018, hw + 0.015), 0.010, 1, stainless(1.0));
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, v(mid, 0.74, s * hw), ID, v(half - 0.06, 0.075, 0.006), 0.004, 1, paint(accent));
        letters(&mut b.body, v(mid, 0.74, s * (hw + 0.008)), Vec3::Z * s, half * 1.6, 0.17, trade(k), if accent.iter().sum::<f32>() > 0.75 { [0.05, 0.035, 0.03] } else { [0.80, 0.78, 0.72] });
        for x in [x.0 + 0.10, x.1 - 0.10] {
            puff(&mut b.body, v(x, 0.56, s * hw), ID, v(0.035, 0.018, 0.008), 0.005, 1, part([0.62, 0.20, 0.015], kind::GLOSS_BLACK, 1.0));
        }
    }
    // Under it the frame, the axle, flaps before and behind the wheels.
    puff(&mut b.body, v(mid + 0.10, 0.405, 0.0), ID, v(half, 0.055, 0.34), 0.015, 1, plastic(0.6));
    hose(&mut b.body, &[(v(-1.05, 0.26, -hw + 0.14), 0.035), (v(-1.05, 0.26, hw - 0.14), 0.035)], 8, false, plastic(0.6));
    for s in [-1.0f32, 1.0] {
        beam(&mut b.body, v(-0.55, 0.40, s * 0.30), v(-1.05, 0.27, s * 0.52), plastic(0.7));
        for dx in [-0.33f32, 0.33] {
            puff(&mut b.body, v(-1.05 + dx, 0.36, s * (hw - 0.10)), Quat::from_rotation_z(-dx * 0.5), v(0.008, 0.14, 0.11), 0.005, 1, plastic(1.0));
        }
    }
    // ── the case ──
    let (a, z, w) = (x.0 + 0.06, x.1 - 0.06, hw - 0.05);
    for (px, pz) in [(a, w), (z, w), (a, -w), (z, -w)] {
        hose(&mut b.body, &[(v(px, y1, pz), 0.016), (v(px, top - 0.02, pz), 0.016)], 6, false, part(CHROME, kind::CHROME, 1.0));
    }
    puff(&mut b.body, v(mid, y2, 0.0), ID, v(half - 0.05, 0.016, w + 0.01), 0.008, 1, stainless(1.0));
    if close {
        let pane = |m: &mut MeshData, q: [Vec3; 4], n: Vec3| strip4(m, q.map(|p| (p, n)), part([0.012, 0.016, 0.018], kind::GLASS, 0.06));
        for s in [-1.0f32, 1.0] {
            pane(&mut b.glass, [v(a, y1 + 0.03, s * w), v(z, y1 + 0.03, s * w), v(z, y2, s * w), v(a, y2, s * w)], Vec3::Z * s);
        }
        for (px, n) in [(a, -Vec3::X), (z, Vec3::X)] {
            pane(&mut b.glass, [v(px, y1 + 0.03, -w), v(px, y1 + 0.03, w), v(px, y2, w), v(px, y2, -w)], n);
        }
        goods(b, k, (a + 0.08, z - 0.08), y1 + 0.03, w - 0.10);
        if open {
            puff(&mut b.lights, v(mid, y2 - 0.028, 0.0), ID, v(half - 0.30, 0.010, 0.030), 0.006, 1, c4(WARM));
        }
    } else {
        for s in [-1.0f32, 1.0] {
            let q = |x: f32, y: f32| (v(x, y, s * w), Vec3::Z * s);
            strip4(&mut b.body, [q(a, y1 + 0.02), q(z, y1 + 0.02), q(z, y2), q(a, y2)], part(GLASS, kind::GLASS, 1.0));
        }
    }
    // ── the canopy ──
    puff(&mut b.body, v(mid, top, 0.0), ID, v(half + 0.08, 0.030, hw + 0.05), 0.026, if close { 3 } else { 1 }, paint(accent));
    let q = |x: f32, z: f32| v(x, top - 0.01, z);
    let (e0, e1, ez) = (x.0 - 0.085, x.1 + 0.085, hw + 0.055);
    for (from, to) in [(q(e0, ez), q(e1, ez)), (q(e1, -ez), q(e0, -ez)), (q(e0, -ez), q(e0, ez)), (q(e1, ez), q(e1, -ez))] {
        valance(&mut b.body, from, to, 0.15, paint(accent), white);
    }
    board(b, v(mid, top + 0.20, 0.0), v(0.70, 0.13, 0.035), trade(k), accent, sign);
    for x in [-0.4f32, 0.4] {
        hose(&mut b.body, &[(v(mid + x, top + 0.02, 0.0), 0.014), (v(mid + x, top + 0.09, 0.0), 0.014)], 6, false, plastic(1.0));
    }
}

fn beam(m: &mut MeshData, a: Vec3, b: Vec3, c: [f32; 4]) {
    hose(m, &[(a, 0.026), (b, 0.026)], 6, true, c);
}

/// What a cart sells, laid out in its case.
fn goods(b: &mut B, k: u8, x: (f32, f32), y: f32, w: f32) {
    let v = Vec3::new;
    let m = &mut b.body;
    let mid = (x.0 + x.1) * 0.5;
    match k % 7 {
        4 => {
            // The machine, a grinder, cups in stacks, a row of cakes.
            puff(m, v(mid - 0.42, y + 0.19, 0.0), ID, v(0.30, 0.18, 0.24), 0.035, 2, part([0.55, 0.05, 0.03], kind::GLOSS_BLACK, 0.8));
            puff(m, v(mid - 0.42, y + 0.05, 0.30), ID, v(0.28, 0.045, 0.10), 0.012, 1, part(CHROME, kind::CHROME, 0.7));
            for i in 0..2 {
                turned(m, v(mid - 0.54 + i as f32 * 0.24, y + 0.18, 0.29), Vec3::Z, &[(-0.02, 0.0, false), (-0.02, 0.045, true), (0.035, 0.045, true), (0.035, 0.0, false)], 14, part(CHROME, kind::CHROME, 0.8));
            }
            turned(m, v(mid + 0.06, y, 0.0), Vec3::Y, &[(0.0, 0.10, true), (0.24, 0.085, true), (0.24, 0.05, false), (0.40, 0.095, true), (0.41, 0.0, false)], 14, part([0.05, 0.05, 0.052], kind::GLOSS_BLACK, 0.8));
            for i in 0..4 {
                turned(m, v(mid + 0.28 + (i % 2) as f32 * 0.11, y, -0.10 + (i / 2) as f32 * 0.16), Vec3::Y, &[(0.0, 0.032, true), (0.24 + 0.05 * (i % 3) as f32, 0.044, true), (0.24 + 0.05 * (i % 3) as f32, 0.0, false)], 12, part([0.76, 0.75, 0.72], kind::ROUGH, 0.9));
            }
            for s in [-1.0f32, 1.0] {
                puff(m, v(mid + 0.68, y + 0.012, s * w * 0.55), ID, v(0.28, 0.010, w * 0.30), 0.006, 1, stainless(0.8));
                for i in 0..5 {
                    puff(m, v(mid + 0.48 + i as f32 * 0.10, y + 0.05, s * w * 0.55), ID, v(0.036, 0.030, 0.045), 0.028, 1, part([0.38, 0.19, 0.07], kind::ROUGH, 0.8));
                }
            }
        }
        5 => {
            // Sausages on rollers, buns, bottles of sauce.
            for i in 0..12 {
                let z = -w * 0.8 + i as f32 / 11.0 * w * 1.6;
                hose(m, &[(v(mid - 0.80, y + 0.05, z), 0.017), (v(mid + 0.10, y + 0.05, z), 0.017)], 8, true, part(CHROME, kind::CHROME, 0.7));
                if i % 2 == 0 && i < 11 {
                    for j in 0..4 {
                        let x = mid - 0.76 + j as f32 * 0.22;
                        hose(m, &[(v(x, y + 0.085, z + w * 0.07), 0.013), (v(x + 0.02, y + 0.085, z + w * 0.07), 0.020), (v(x + 0.15, y + 0.085, z + w * 0.07), 0.020), (v(x + 0.17, y + 0.085, z + w * 0.07), 0.013)], 7, true, part([0.42, 0.09, 0.035], kind::GLOSS_BLACK, 0.8));
                    }
                }
            }
            for i in 0..12 {
                puff(m, v(mid + 0.30 + (i % 4) as f32 * 0.17, y + 0.04 + 0.055 * (i / 12) as f32, -w * 0.62 + (i / 4) as f32 * w * 0.62), ID, v(0.075, 0.038, 0.10), 0.036, 1, part([0.60, 0.36, 0.13], kind::ROUGH, 0.8));
            }
        }
        _ => {
            // Fruit in heaps by its kind, each in its tray.
            let kinds: [([f32; 3], f32); 6] = [([0.66, 0.26, 0.02], 0.044), ([0.50, 0.03, 0.03], 0.040), ([0.68, 0.52, 0.04], 0.038), ([0.20, 0.40, 0.06], 0.042), ([0.60, 0.10, 0.08], 0.030), ([0.62, 0.42, 0.06], 0.048)];
            let n = kinds.len();
            for (i, (c, r)) in kinds.into_iter().enumerate() {
                let cx = lerp(x.0, x.1, (i as f32 + 0.5) / n as f32);
                let wide = (x.1 - x.0) / n as f32 * 0.5 - 0.02;
                puff(m, v(cx, y + 0.03, 0.0), ID, v(wide, 0.030, w), 0.010, 1, part([0.30, 0.19, 0.09], kind::ROUGH, 0.8));
                for layer in 0..3 {
                    let (iw, il) = (wide - 0.03 - layer as f32 * r * 0.9, w - 0.04 - layer as f32 * r * 1.3);
                    if iw < r * 0.5 {
                        break;
                    }
                    let (nx, nz) = ((iw / r).floor().max(1.0) as i32, (il / r).floor().max(1.0) as i32);
                    for a in 0..nx {
                        for q in 0..nz {
                            // (What lies under the next layer's middle is not seen.)
                            if layer < 2 && a > 1 && a + 2 < nx && q > 1 && q + 2 < nz {
                                continue;
                            }
                            let p = v(cx + (a as f32 - (nx - 1) as f32 * 0.5) * r * 2.0, y + 0.06 + r * 0.8 + layer as f32 * r * 1.35, (q as f32 - (nz - 1) as f32 * 0.5) * r * 2.0);
                            turned(m, p, Vec3::Y, &[(-r * 0.6, r * 0.78, false), (0.0, r, false), (r * 0.62, r * 0.76, false), (r * 0.96, 0.0, false)], 7, part(mul(c, 0.86 + 0.28 * dice(i as u64, (a * 31 + q) as u64)), kind::GLOSS_BLACK, 0.8));
                        }
                    }
                }
            }
        }
    }
}
