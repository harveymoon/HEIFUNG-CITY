//! [r45-cars] Signs and warning lights on vehicles, far and near: the lit
//! box on a taxi's or a delivery car's roof with its word on it, beacons,
//! light bars, the lit panel and the lettering on a van's side.

use super::near::*;
use super::skin::*;
use super::*;
use crate::logo::{sign_line, Ink, Paint};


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

/// The box of a roof sign shining, with `text` on its two faces, `over` so
/// much larger than the box that is dark.
fn shining(near: Option<NearDetail>, c: Vec3, size: Vec3, text: &str, sign: [f32; 3], over: f32) -> MeshData {
    let mut m = MeshData::default();
    let h = size * 0.5 + Vec3::splat(over);
    let Some(d) = near else {
        m.boxed(c, h * 2.0, 0.0, c4(sign));
        return m;
    };
    puff(&mut m, c, ID, h, (size.x * 0.375).min(0.045), if d.close() { 3 } else { 1 }, c4(mul(sign, 0.85)));
    word(&mut m, c, h.x, size, text, None);
    m
}

/// A roof sign's word on the faces of its box, `x` from the middle `c`: in
/// paint of a color, or black against the light.
fn word(m: &mut MeshData, c: Vec3, x: f32, size: Vec3, text: &str, paint: Option<[f32; 4]>) {
    for s in [-1.0f32, 1.0] {
        let mut one = MeshData::default();
        sign_line(&mut one, Vec3::new(c.x + s * (x + 0.001), c.y + 0.010, 0.0), -Vec3::Z * s, Vec3::X * s, size.z - 0.08, size.y - 0.055, None, text, &ink([0.012, 0.012, 0.014]), Ink::Brand);
        if let Some(p) = paint {
            one.colors.iter_mut().for_each(|v| *v = p);
        }
        m.append(&one);
    }
}

/// A box across a roof, its foot at `at` and `size` thick (x), high and
/// wide, with `text` on its two faces: always `lit`, or dark with its
/// shining self for the renderer to switch on.
pub(super) fn roof_sign(b: &mut B, at: Vec3, size: Vec3, text: &str, sign: [f32; 3], lit: bool) {
    let h = size * 0.5;
    let c = at + Vec3::Y * (h.y + 0.025);
    if lit {
        b.lights.append(&shining(b.near, c, size, text, sign, 0.0));
    } else {
        b.switched.push(shining(b.near, c, size, text, sign, 0.003));
    }
    // Its plastic with the lamp off.
    let top = sign.iter().fold(0.1f32, |a, v| a.max(*v));
    let off = sign.map(|v| 0.10 + 0.34 * v / top);
    let Some(d) = b.near else {
        if b.detail {
            b.bx((at.x, at.y + 0.012, 0.0), (size.x * 1.1, 0.03, size.z * 0.7), TRIM);
        }
        if !lit {
            b.body.boxed(c, size, 0.0, c4(off));
        }
        return;
    };
    puff(&mut b.body, Vec3::new(at.x, at.y + 0.010, 0.0), ID, Vec3::new(h.x * 1.10, 0.017, h.z * 0.78), 0.010, 1, plastic(1.0));
    // A dark frame along the foot.
    puff(&mut b.body, c - Vec3::Y * (h.y - 0.014), ID, Vec3::new(h.x + 0.006, 0.016, h.z + 0.006), 0.010, 1, plastic(1.0));
    if !lit {
        puff(&mut b.body, c, ID, h, (h.x * 0.75).min(0.045), if d.close() { 3 } else { 1 }, part(off, kind::GLOSS_BLACK, 1.0));
        word(&mut b.body, c, h.x, size, text, Some(part([0.015, 0.015, 0.017], kind::GLOSS_BLACK, 1.0)));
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

/// The plastic of a warning lamp of color `c` that is off.
pub(super) fn unlit(c: [f32; 3]) -> [f32; 3] {
    let top = c.iter().fold(0.1f32, |a, v| a.max(*v));
    c.map(|v| 0.015 + 0.40 * v / top)
}

/// A light bar across a roof at `(x, y)`, `w` wide: a dark base on feet,
/// three lenses to a side in the colors of its lamps. They are always `lit`,
/// or dark with their shining halves for the renderer to flash.
pub(super) fn light_bar(b: &mut B, x: f32, y: f32, w: f32, left: [f32; 3], right: [f32; 3], lit: bool) {
    let sides = [(-1.0f32, left), (1.0, right)];
    let Some(d) = b.near else {
        b.bx((x, y + 0.03, 0.0), (0.24, 0.05, w), TRIM);
        for (s, c) in sides {
            let (at, size) = (Vec3::new(x, y + 0.095, s * w * 0.25), Vec3::new(0.22, 0.08, w * 0.48));
            if lit {
                b.lights.boxed(at, size, 0.0, c4(c));
            } else {
                b.body.boxed(at, size, 0.0, c4(unlit(c)));
                let mut on = MeshData::default();
                on.boxed(at, size + Vec3::splat(0.012), 0.0, c4(c));
                b.switched.push(on);
            }
        }
        return;
    };
    let n = if d.close() { 2 } else { 1 };
    puff(&mut b.body, Vec3::new(x, y + 0.042, 0.0), ID, Vec3::new(0.125, 0.014, w * 0.5), 0.010, 1, plastic(1.0));
    for (s, c) in sides {
        puff(&mut b.body, Vec3::new(x, y + 0.012, s * w * 0.36), ID, Vec3::new(0.05, 0.026, 0.035), 0.010, 1, plastic(1.0));
        let mut on = MeshData::default();
        for (at, h) in lenses(x, y, w, s) {
            if lit {
                puff(&mut b.lights, at, ID, h, 0.022, n, c4(mul(c, 0.8)));
            } else {
                puff(&mut b.body, at, ID, h, 0.022, n, part(unlit(c), kind::GLOSS_BLACK, 1.0));
                puff(&mut on, at, ID, h + Vec3::splat(0.004), 0.022, 1, c4(c));
            }
        }
        if !lit {
            b.switched.push(on);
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
        sign_line(&mut b.lights, at(0.0365), Vec3::X * s, Vec3::Z * s, w - 0.22, h - (h * 0.30).min(0.20), None, text, &ink([0.012, 0.012, 0.014]), Ink::Brand);
    }
}

/// Slanted bands in two colors on a flat back at `x` around `(y, z = 0)`.
pub(super) fn chevrons(b: &mut B, x: f32, y: f32, w: f32, h: f32, one: [f32; 3], two: [f32; 3]) {
    if b.near.is_none() {
        // The two run into one from afar.
        b.back(x, (y - h * 0.5, y + h * 0.5), 0.0, w, part(mix(one, two, 0.5), kind::GLOSS_BLACK, 1.0));
        return;
    }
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
