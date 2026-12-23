//! [r45-cars] Signs and warning lights on vehicles, far and near: the lit
//! box on a taxi's or a delivery car's roof with its word on it, beacons,
//! light bars, the lit panel and the lettering on a van's side.

use super::near::*;
use super::skin::*;
use super::*;
use crate::logo::{sign_line, Ink, Paint};
use glam::Quat;

const ID: Quat = Quat::IDENTITY;

fn plastic(ao: f32) -> [f32; 4] {
    part(TRIM, kind::TRIM, ao)
}

/// The word a trade's vehicles carry.
pub(super) fn trade(l: Livery) -> &'static str {
    match l.base() {
        Livery::Taxi => "TAXI",
        Livery::Pizza => "PIZZA",
        Livery::Parcels => "PARCELS",
        Livery::Grocery => "GROCERY",
        Livery::Construction => "BUILDERS",
        Livery::Utility => "CITY WORKS",
        Livery::Drinks => "DRINKS",
        Livery::Medical => "MEDICAL",
        Livery::Fashion => "FASHION",
        _ => "EXPRESS",
    }
}

/// One color for every ink of a sign.
fn ink(c: [f32; 3]) -> Paint {
    Paint { brand: c, deep: c, accent: c, light: c, dark: c }
}

/// `text` on a flat face around `at` that looks along `n`, in paint of
/// color `c`, no wider than `w` and `h` high.
pub(super) fn letters(m: &mut MeshData, at: Vec3, n: Vec3, w: f32, h: f32, text: &str, c: [f32; 3]) {
    let mut one = MeshData::default();
    sign_line(&mut one, at, Vec3::Y.cross(n), n, w, h, None, text, &ink(c), Ink::Brand);
    one.colors.iter_mut().for_each(|v| *v = part(c, kind::PAINT, 1.0));
    m.append(&one);
}

/// A lit box across a roof, its foot at `at` and `size` thick (x), high and
/// wide, with `text` on its two faces; a pale dark box while not `lit`.
pub(super) fn roof_sign(b: &mut B, at: Vec3, size: Vec3, text: &str, sign: [f32; 3], lit: bool) {
    let h = size * 0.5;
    let c = at + Vec3::Y * (h.y + 0.025);
    // Its plastic with the lamp off.
    let top = sign.iter().fold(0.1f32, |a, v| a.max(*v));
    let off = sign.map(|v| 0.10 + 0.34 * v / top);
    let Some(d) = b.near else {
        if b.detail {
            b.bx((at.x, at.y + 0.012, 0.0), (size.x * 1.1, 0.03, size.z * 0.7), TRIM);
        }
        if lit {
            b.lights.boxed(c, size, 0.0, c4(sign));
        } else {
            b.body.boxed(c, size, 0.0, c4(off));
        }
        return;
    };
    let n = if d.close() { 3 } else { 1 };
    puff(&mut b.body, Vec3::new(at.x, at.y + 0.010, 0.0), ID, Vec3::new(h.x * 1.10, 0.017, h.z * 0.78), 0.010, 1, plastic(1.0));
    let r = (h.x * 0.75).min(0.045);
    if lit {
        puff(&mut b.lights, c, ID, h, r, n, c4(mul(sign, 0.85)));
    } else {
        puff(&mut b.body, c, ID, h, r, n, part(off, kind::GLOSS_BLACK, 1.0));
    }
    // A dark frame along the foot, and the word.
    puff(&mut b.body, c - Vec3::Y * (h.y - 0.014), ID, Vec3::new(h.x + 0.003, 0.016, h.z + 0.003), 0.010, 1, plastic(1.0));
    for s in [-1.0f32, 1.0] {
        let at = Vec3::new(c.x + s * (h.x + 0.001), c.y + 0.010, 0.0);
        let mut one = MeshData::default();
        sign_line(&mut one, at, -Vec3::Z * s, Vec3::X * s, size.z - 0.08, size.y - 0.055, None, text, &ink([0.012, 0.012, 0.014]), Ink::Brand);
        if !lit {
            one.colors.iter_mut().for_each(|v| *v = part([0.015, 0.015, 0.017], kind::GLOSS_BLACK, 1.0));
            b.body.append(&one);
        } else {
            b.lights.append(&one);
        }
    }
}

/// An amber beacon on a roof, its foot at `at`.
pub(super) fn beacon(b: &mut B, at: Vec3) {
    let Some(d) = b.near else {
        b.lights.boxed(at + Vec3::Y * 0.09, Vec3::new(0.15, 0.16, 0.15), 0.0, c4(AMBER));
        return;
    };
    let n = if d.close() { 18 } else { 8 };
    turned(&mut b.body, at - Vec3::Y * 0.02, Vec3::Y, &[(0.0, 0.085, true), (0.045, 0.080, true), (0.052, 0.066, true), (0.052, 0.0, false)], n, plastic(1.0));
    turned(&mut b.lights, at + Vec3::Y * 0.032, Vec3::Y, &[(0.0, 0.062, false), (0.075, 0.056, false), (0.105, 0.036, false), (0.113, 0.0, false)], n, c4(mul(AMBER, 0.8)));
}

/// The lenses of a light bar's right half (`s` 1) or left one (-1): where,
/// and their half sizes.
fn lenses(x: f32, y: f32, w: f32, s: f32) -> [(Vec3, Vec3); 3] {
    let each = (w * 0.5 - 0.07) / 3.0;
    [0, 1, 2].map(|i| (Vec3::new(x, y + 0.092, s * (0.07 + each * (i as f32 + 0.5))), Vec3::new(0.105 - 0.012 * (i == 2) as u8 as f32, 0.038, each * 0.5 - 0.004)))
}

/// A half of a light bar shining, to flash over its dark lenses.
pub(super) fn bar_half(x: f32, y: f32, w: f32, s: f32, c: [f32; 3]) -> MeshData {
    let mut m = MeshData::default();
    for (at, h) in lenses(x, y, w, s) {
        puff(&mut m, at, ID, h + Vec3::splat(0.004), 0.022, 1, c4(c));
    }
    m
}

/// A light bar across a roof at `(x, y)`, `w` wide: a dark base on feet,
/// three lenses to a side in the colors of its lamps, off; `lit` ones shine.
pub(super) fn light_bar(b: &mut B, x: f32, y: f32, w: f32, left: [f32; 3], right: [f32; 3], lit: bool) {
    let dark = |c: [f32; 3]| {
        let top = c.iter().fold(0.1f32, |a, v| a.max(*v));
        c.map(|v| 0.015 + 0.40 * v / top)
    };
    let Some(d) = b.near else {
        b.bx((x, y + 0.03, 0.0), (0.24, 0.05, w), TRIM);
        for (s, c) in [(-1.0f32, left), (1.0, right)] {
            let (at, size) = (Vec3::new(x, y + 0.095, s * w * 0.25), Vec3::new(0.22, 0.08, w * 0.48));
            if lit {
                b.lights.boxed(at, size, 0.0, c4(c));
            } else {
                b.body.boxed(at, size, 0.0, c4(dark(c)));
            }
        }
        return;
    };
    let n = if d.close() { 2 } else { 1 };
    puff(&mut b.body, Vec3::new(x, y + 0.042, 0.0), ID, Vec3::new(0.125, 0.014, w * 0.5), 0.010, 1, plastic(1.0));
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, Vec3::new(x, y + 0.012, s * w * 0.36), ID, Vec3::new(0.05, 0.026, 0.035), 0.010, 1, plastic(1.0));
        let c = if s < 0.0 { left } else { right };
        for (at, h) in lenses(x, y, w, s) {
            if lit {
                puff(&mut b.lights, at, ID, h, 0.022, n, c4(mul(c, 0.8)));
            } else {
                puff(&mut b.body, at, ID, h, 0.022, n, part(dark(c), kind::GLOSS_BLACK, 1.0));
            }
        }
    }
    // The middle: a white lamp to each end, a cap on it.
    puff(&mut b.body, Vec3::new(x, y + 0.090, 0.0), ID, Vec3::new(0.100, 0.036, 0.062), 0.012, 1, plastic(1.0));
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, Vec3::new(x + s * 0.099, y + 0.090, 0.0), ID, Vec3::new(0.005, 0.022, 0.048), 0.004, 1, part([0.62, 0.64, 0.66], kind::CHROME, 1.0));
    }
}

/// The lit panel on both sides of a van or a box: a frame in the accent
/// color, a pale lit face, the trade's word on it.
#[allow(clippy::too_many_arguments)]
pub(super) fn side_sign(b: &mut B, x: f32, y: f32, hw: f32, w: f32, h: f32, accent: [f32; 3], sign: [f32; 3], text: &str) {
    if b.near.is_none() {
        b.sides(x, y, hw, w, h, accent);
        b.lit_sides(x, y, hw + 0.005, w - 0.12, h - 0.12, sign);
        return;
    }
    for s in [-1.0f32, 1.0] {
        let at = |out: f32| Vec3::new(x, y, s * (hw + out));
        puff(&mut b.body, at(0.012), ID, Vec3::new(w * 0.5, h * 0.5, 0.022), 0.012, 1, part(accent, kind::GLOSS_BLACK, 1.0));
        let q = |u: f32, v: f32| (at(0.0355) + Vec3::new(u * (w * 0.5 - 0.05), v * (h * 0.5 - 0.05), 0.0), Vec3::Z * s);
        strip4(&mut b.lights, [q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0), q(-1.0, 1.0)], c4(mul(sign, 0.8)));
        sign_line(&mut b.lights, at(0.0365), Vec3::X * s, Vec3::Z * s, w - 0.22, h - 0.20, None, text, &ink([0.012, 0.012, 0.014]), Ink::Brand);
    }
}

/// Slanted bands in two colors on a flat back at `x` around `(y, z = 0)`.
pub(super) fn chevrons(b: &mut B, x: f32, y: f32, w: f32, h: f32, one: [f32; 3], two: [f32; 3]) {
    let n = (w / 0.32).round().max(4.0) as i32;
    let step = w / n as f32;
    let (y0, y1) = (y - h * 0.5, y + h * 0.5);
    for i in -(n / 2 + 2)..=(n / 2 + 2) {
        for s in [-1.0f32, 1.0] {
            // Up toward the middle on either side.
            let z = |k: f32, yy: f32| ((i as f32 + k) * step * 0.5 - (yy - y) * 0.55).clamp(0.0, w * 0.5) * s;
            let q = [Vec3::new(x, y0, z(0.0, y0)), Vec3::new(x, y0, z(1.0, y0)), Vec3::new(x, y1, z(1.0, y1)), Vec3::new(x, y1, z(0.0, y1))];
            if (q[0].z - q[1].z).abs() + (q[2].z - q[3].z).abs() < 1e-3 {
                continue;
            }
            strip4(&mut b.body, q.map(|p| (p, -Vec3::X)), part(if i.rem_euclid(2) == 0 { one } else { two }, kind::GLOSS_BLACK, 1.0));
        }
    }
}
