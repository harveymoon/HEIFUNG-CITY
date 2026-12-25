//! [r45-cars] The near vehicles' road wheels: a tire with a tread, a
//! rounded shoulder and a bulging sidewall, a rim with depth (spokes, a
//! plastic cover, a truck's steel disc with its ring of nuts), the brake
//! disc behind it and the caliper that stays with the body.
//!
//! A wheel is built around its own axle (along z, the outer face toward its
//! side) and turned by the renderer. It stands [`SINK`] into the road: a
//! loaded tire is flat where it meets the ground, and cut off by the road
//! it looks that way.

use super::near::*;
use super::skin::*;
use super::*;
use std::f32::consts::TAU;

/// How far a tire's curve goes under the road: its footprint is
/// `2 sqrt(2 r SINK)` long, 14 cm on a car.
pub(super) const SINK: f32 = 0.007;

/// A tire on the road: blacker than the asphalt under it.
const RUBBER_BLACK: [f32; 3] = [0.019, 0.019, 0.020];

/// How a wheel's face looks.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Face {
    /// Spokes: how many, in pairs or not, half their width at the hub and at
    /// the rim (of the rim's radius), how far they twist (radians).
    Spokes { n: usize, pair: bool, hub: f32, rim: f32, twist: f32 },
    /// A steel disc with hand holes and a ring of nuts; `deep` on the
    /// doubled wheels of a drive axle, proud of the rim on the others.
    Truck { deep: bool },
}

/// The face, its color, and whether its edges are bright on dark.
fn face_of(m: &VehicleModel) -> (Face, [f32; 3]) {
    let h = look_hash(m) / 13;
    let s = |n, pair, hub, rim, twist| Face::Spokes { n, pair, hub, rim, twist };
    if m.tuned {
        let c = if h % 2 == 0 { DARK_ALLOY } else { [0.62, 0.63, 0.66] };
        return ([s(5, true, 0.085, 0.060, 0.0), s(9, false, 0.075, 0.050, 0.35), s(6, false, 0.14, 0.085, 0.0)][(h / 2 % 3) as usize], c);
    }
    match m.class {
        // A plastic cover on a steel wheel.
        VehicleClass::Cheap => ([s(8, false, 0.16, 0.225, 0.0), s(6, false, 0.18, 0.30, 0.0), s(10, false, 0.12, 0.165, 0.12)][(h % 3) as usize], STEEL),
        VehicleClass::Mid => ([s(5, true, 0.080, 0.058, 0.0), s(10, false, 0.075, 0.055, 0.0), s(7, false, 0.105, 0.080, 0.10), s(5, false, 0.17, 0.115, 0.0)][(h % 4) as usize], if h % 5 == 0 { DARK_ALLOY } else { ALLOY }),
        VehicleClass::Expensive => ([s(15, false, 0.050, 0.034, 0.0), s(10, true, 0.050, 0.030, 0.0), s(9, false, 0.080, 0.052, 0.42), s(5, true, 0.090, 0.070, 0.0)][(h % 4) as usize], if h % 3 == 0 { DARK_ALLOY } else { ALLOY }),
    }
}

/// One spoke from the hub (`r0`, at angle `a0`) to the rim (`r1`, `a1`),
/// its crown `z0` and `z1` out along the axle, `t` thick.
#[allow(clippy::too_many_arguments)]
fn spoke(m: &mut MeshData, s: f32, (r0, a0, w0, z0): (f32, f32, f32, f32), (r1, a1, w1, z1): (f32, f32, f32, f32), t: f32, fine: bool, c: [f32; 4]) {
    let n = if fine { 4 } else { 1 };
    let out = Vec3::Z * s;
    let rows: Vec<([Vec3; 5], Vec3, Vec3)> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let (r, a) = (lerp(r0, r1, u), lerp(a0, a1, u));
            // Narrowest a little before the rim, where it spreads again.
            let w = lerp(w0, w1, step(0.0, 0.8, u)) + 0.35 * w1 * step(0.80, 1.0, u);
            let z = lerp(z0, z1, u * u * (1.8 - 0.8 * u));
            let (dir, side) = (Vec3::new(a.cos(), a.sin(), 0.0), Vec3::new(-a.sin(), a.cos(), 0.0));
            let p = dir * r;
            ([p - side * w + out * (z - t), p - side * w * 0.90 + out * (z - 0.004), p + out * z, p + side * w * 0.90 + out * (z - 0.004), p + side * w + out * (z - t)], side, dir)
        })
        .collect();
    for r in rows.windows(2) {
        let ((a, sa, _), (b, sb, _)) = (&r[0], &r[1]);
        // How the crown slopes along the spoke.
        let e = (b[2] - a[2]).normalize_or_zero();
        let up = (out - e * out.dot(e)).normalize_or(out);
        let dark = shade(c, 0.45);
        strip4(m, [(a[0], -*sa), (b[0], -*sb), (b[1], -*sb), (a[1], -*sa)], dark);
        strip4(m, [(a[1], (up - *sa * 0.25).normalize()), (b[1], (up - *sb * 0.25).normalize()), (b[2], up), (a[2], up)], c);
        strip4(m, [(a[2], up), (b[2], up), (b[3], (up + *sb * 0.25).normalize()), (a[3], (up + *sa * 0.25).normalize())], c);
        strip4(m, [(a[3], *sa), (b[3], *sb), (b[4], *sb), (a[4], *sa)], dark);
    }
}

/// A wheel around its axle, its outer face toward `s` (+1 right), of radius
/// `r` and width `w`.
fn wheel(d: NearDetail, r: f32, w: f32, s: f32, m: &VehicleModel, truck: Option<bool>) -> MeshData {
    let mut o = MeshData::default();
    let (close, n) = (d.close(), d.wheel_sides());
    let out = Vec3::Z * s;
    let h = w * 0.5;
    let (face, color) = match truck {
        Some(deep) => (Face::Truck { deep }, if m.class == VehicleClass::Expensive { ALLOY } else { STEEL }),
        None => face_of(m),
    };
    let ratio = if truck.is_some() { 0.60 } else { 0.665 + if m.class == VehicleClass::Cheap { -0.045 } else { 0.02 } };
    let rr = r * ratio;
    let tire = |ao: f32| part(RUBBER_BLACK, kind::TIRE, ao);
    // ── the tire: inner shoulder, tread, outer shoulder, sidewall ──
    let side = r - rr;
    if close {
        turned(&mut o, Vec3::ZERO, out, &[(-h * 0.90, rr + side * 0.35, false), (-h, rr + side * 0.62, false), (-h * 0.95, r - 0.022, false), (-h * 0.80, r - 0.002, true)], n, tire(0.6));
        // Ribs, and under all of them the floor of the grooves between (one
        // floor to each groove let the street show through beside it).
        turned(&mut o, Vec3::ZERO, out, &[(-h * 0.80, r - 0.006, false), (h * 0.80, r - 0.006, false)], n, tire(0.18));
        for v in [[-0.80f32, -0.46], [-0.38, -0.05], [0.05, 0.38], [0.46, 0.80]] {
            turned(&mut o, Vec3::ZERO, out, &[(v[0] * h, r, false), (v[1] * h, r, false)], n, tire(0.9));
        }
        // The shoulder, its edge, the bulging sidewall with a rib around it
        // and the one that keeps the rim off the curb.
        let at = |t: f32| rr + side * t;
        turned(&mut o, Vec3::ZERO, out, &[(h * 0.80, r, false), (h * 0.915, r - 0.006, false), (h * 0.985, r - 0.021, true), (h * 0.972, r - 0.025, true), (h + 0.003, at(0.64), false), (h + 0.004, at(0.50), false), (h + 0.002, at(0.31), true), (h + 0.006, at(0.285), false), (h + 0.006, at(0.235), false), (h * 0.985, at(0.20), true), (h * 0.93, at(0.05), false), (h * 0.90, rr, false)], n, tire(1.0));
        // Raised letters: two words across from each other.
        let bits = look_hash(m) as u32 | 0x1111;
        for word in 0..2 {
            for i in 0..9u32 {
                let a = word as f32 * std::f32::consts::PI + 0.6 + i as f32 * 0.092;
                let k = bits.rotate_right(i * 3 + word);
                // Each a few strokes: an upright, and bars at its ends.
                let mut stroke = |a0: f32, a1: f32, t0: f32, t1: f32| {
                    let p = |a: f32, t: f32| (Vec3::new(a.cos(), a.sin(), 0.0) * at(t) + out * (h + 0.0052), out);
                    strip4(&mut o, [p(a + a0, t0), p(a + a1, t0), p(a + a1, t1), p(a + a0, t1)], part([0.050, 0.050, 0.052], kind::TIRE, 1.0));
                };
                stroke(0.0, 0.016, 0.42, 0.60);
                if k & 1 != 0 { stroke(0.0, 0.056, 0.57, 0.60) }
                if k & 2 != 0 { stroke(0.0, 0.056, 0.42, 0.45) }
                if k & 4 != 0 { stroke(0.040, 0.056, 0.42, 0.60) }
                if k & 3 == 0 { stroke(0.0, 0.050, 0.495, 0.525) }
            }
        }
    } else {
        turned(&mut o, Vec3::ZERO, out, &[(-h * 0.9, r - 0.03, false), (-h * 0.75, r, false), (h * 0.80, r, false), (h, r - side * 0.32, false), (h * 0.90, rr, false)], n, tire(0.9));
    }
    // ── the rim's edge and its barrel ──
    let metal = part(color, kind::ALLOY, 1.0);
    let lip = h * 0.90;
    let deep = part(mul(color, 0.8), kind::ALLOY, 0.35);
    if close {
        turned(&mut o, Vec3::ZERO, out, &[(lip - 0.004, rr + 0.003, false), (lip + 0.004, rr + 0.001, false), (lip + 0.004, rr - 0.006, false), (lip - 0.003, rr - 0.013, true)], n, metal);
        turned(&mut o, Vec3::ZERO, out, &[(lip - 0.003, rr - 0.013, false), (lip - 0.05, rr - 0.020, false), (-h * 0.75, rr - 0.030, false)], n, deep);
    } else {
        turned(&mut o, Vec3::ZERO, out, &[(lip, rr + 0.004, true), (lip, rr - 0.012, true), (-h * 0.4, rr - 0.025, false)], n, shade(metal, 0.8));
    }
    match face {
        Face::Spokes { n: count, pair, hub, rim, twist } => {
            // The disc behind, and the dark behind that.
            let disc_z = lip - 0.105;
            let steel = part(DISC, kind::ALLOY, 0.55);
            let rd = rr * 0.80;
            turned(&mut o, Vec3::ZERO, out, &[(disc_z, rd, true), (disc_z, rr * 0.42, true), (disc_z + 0.035, rr * 0.40, true), (disc_z + 0.035, 0.0, false)], n, steel);
            turned(&mut o, Vec3::ZERO, out, &[(disc_z - 0.030, rr, true), (disc_z - 0.030, rd * 0.9, false)], n, part(UNDER, kind::ROUGH, 0.1));
            let (r0, r1) = (rr * 0.17, rr - 0.012);
            let (z0, z1) = (lip - 0.034, lip - 0.006);
            for i in 0..count {
                let a = i as f32 / count as f32 * TAU + 0.3;
                if pair {
                    let split = TAU / count as f32 * 0.15;
                    for q in [-1.0f32, 1.0] {
                        spoke(&mut o, s, (r0, a + q * 0.06, hub * rr * 0.8, z0), (r1, a + q * split + twist, rim * rr, z1), 0.034, close, metal);
                    }
                } else {
                    spoke(&mut o, s, (r0, a, hub * rr, z0), (r1, a + twist, rim * rr, z1), 0.034, close, metal);
                }
            }
            // The hub: its face, the nuts, the cap.
            let rh = rr * 0.255;
            if close {
                turned(&mut o, Vec3::ZERO, out, &[(z0 - 0.034, rh, true), (z0 + 0.001, rh, false), (z0 + 0.003, rh * 0.94, false), (z0 - 0.002, rh * 0.50, true)], 24, metal);
                let nut = part([0.30, 0.30, 0.31], kind::ALLOY, 0.8);
                for i in 0..5 {
                    let a = i as f32 / 5.0 * TAU + 0.3 + TAU * 0.1;
                    let p = Vec3::new(a.cos(), a.sin(), 0.0) * rh * 0.72 + out * (z0 - 0.004);
                    turned(&mut o, p, out, &[(0.0, 0.0088, false), (0.011, 0.0082, true), (0.012, 0.0, false)], 6, nut);
                }
                turned(&mut o, Vec3::ZERO, out, &[(z0 - 0.003, rh * 0.48, false), (z0 + 0.006, rh * 0.45, false), (z0 + 0.008, 0.0, false)], 16, if color == STEEL { metal } else { part(GLOSS_BLACK, kind::GLOSS_BLACK, 0.9) });
            } else {
                turned(&mut o, Vec3::ZERO, out, &[(z0 + 0.002, rh, true), (z0 + 0.002, 0.0, false)], 8, metal);
            }
        }
        Face::Truck { deep } => {
            // The disc: out past the rim in front, far in behind.
            let (zo, zi) = if deep { (lip - 0.075, lip - 0.175) } else { (lip - 0.055, lip + 0.030) };
            let (ra, rb) = (rr - 0.020, rr * 0.56);
            let disc = if deep { shade(metal, 0.7) } else { metal };
            turned(&mut o, Vec3::ZERO, out, &[(zo, ra, false), (lerp(zo, zi, 0.75), rr * 0.70, false), (zi, rb, false), (zi, rr * 0.36, true)], n, disc);
            let hub = if deep { 0.17 } else { 0.075 };
            turned(&mut o, Vec3::ZERO, out, &[(zi, rr * 0.36, true), (zi + hub * 0.8, rr * 0.33, false), (zi + hub, rr * 0.22, false), (zi + hub, 0.0, false)], if close { 20 } else { 8 }, shade(disc, 0.9));
            let holes = 8;
            for i in 0..holes {
                let a = (i as f32 + 0.5) / holes as f32 * TAU;
                let dir = Vec3::new(a.cos(), a.sin(), 0.0);
                let slope = (Vec2::new(lerp(zo, zi, 0.75) - zo, rr * 0.70 - ra)).normalize_or_zero();
                let nn = (out * -slope.y + dir * slope.x).normalize_or(out);
                let nn = if nn.dot(out) < 0.0 { -nn } else { nn };
                let c = dir * lerp(ra, rr * 0.70, 0.55) + out * (lerp(zo, lerp(zo, zi, 0.75), 0.55) + 0.003);
                let (u, v) = (nn.cross(dir).normalize_or(Vec3::X), dir);
                let k = if close { 12 } else { 6 };
                let ring: Vec<Vec3> = (0..k).map(|j| j as f32 / k as f32 * TAU).map(|t| c + u * (t.cos() * rr * 0.105) + v * (t.sin() * rr * 0.085)).collect();
                fan(&mut o, &ring, nn, part(UNDER, kind::ROUGH, 0.1));
            }
            if close {
                for i in 0..10 {
                    let a = i as f32 / 10.0 * TAU;
                    let p = Vec3::new(a.cos(), a.sin(), 0.0) * rr * 0.46 + out * (zi - 0.002);
                    turned(&mut o, p, out, &[(0.0, 0.0165, true), (0.022, 0.0155, true), (0.030, 0.008, true), (0.030, 0.0, false)], 6, part([0.36, 0.36, 0.37], kind::ALLOY, 0.8));
                }
            }
        }
    }
    o
}

/// The pair of wheels of an axle at `x`, their outer faces `z` out to the
/// sides, and the brake calipers behind their spokes.
pub(super) fn axle(b: &mut B, d: NearDetail, x: f32, r: f32, z: f32, w: f32) {
    pair(b, d, x, r, z, w, None);
}

/// The same with a truck's steel wheels; `deep` on a drive or trailer axle.
pub(super) fn truck_axle(b: &mut B, d: NearDetail, x: f32, r: f32, z: f32, w: f32, deep: bool) {
    pair(b, d, x, r, z, w, Some(deep));
}

/// The one wheel under the nose of a three-wheeler.
pub(super) fn single(b: &mut B, d: NearDetail, x: f32, r: f32, w: f32) {
    let m = *b.m;
    b.note_axle(x);
    let mesh = wheel(d, r, w, 1.0, &m, None);
    b.own_wheel(Vec3::new(x, r - SINK, 0.0), r, mesh);
}

fn pair(b: &mut B, d: NearDetail, x: f32, r: f32, z: f32, w: f32, truck: Option<bool>) {
    let m = *b.m;
    for s in [1.0f32, -1.0] {
        let mesh = wheel(d, r, w, s, &m, truck);
        b.own_wheel(Vec3::new(x, r - SINK, s * (z - w * 0.5)), r, mesh);
        if d.close() && truck.is_none() {
            let rr = r * 0.66;
            let c = if m.tuned { at(&b.pal.vehicle_neon, m.paint as usize).map(|v| (v * 0.35).min(0.9)) } else if m.class == VehicleClass::Expensive && look_hash(&m) % 2 == 0 { [0.42, 0.030, 0.022] } else { [0.16, 0.16, 0.165] };
            // Ahead of the axle on the rear wheels; on top of the disc on
            // the front ones, where it hardly moves as they steer (it stays
            // with the body, which does not).
            let (at, turn) = if x > 0.0 { (Vec2::new(-0.02, 0.70), 0.03) } else { (Vec2::new(0.62, 0.22), 0.0) };
            let (half, tilt) = if x > 0.0 { (Vec3::new(0.062, 0.032, 0.034), turn) } else { (Vec3::new(0.034, 0.075, 0.036), -0.35) };
            puff(&mut b.body, Vec3::new(x + at.x * rr, r + at.y * rr, s * (z - w * 0.05 - 0.112)), glam::Quat::from_rotation_z(tilt), half, 0.014, 1, part(c, kind::GLOSS_BLACK, 0.5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wheel is round to a millimeter, stands inside its width, and every
    /// design leaves its brake disc in view.
    #[test]
    fn wheels_are_round_and_as_wide_as_asked() {
        for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
            for paint in 0..8 {
                for tuned in [false, true] {
                    let m = VehicleModel { body: BodyType::Sedan, class, paint, tuned, ..Default::default() };
                    for s in [1.0f32, -1.0] {
                        let o = wheel(NearDetail::Close, 0.33, 0.22, s, &m, None);
                        let far = o.positions.iter().map(|p| Vec2::new(p[0], p[1]).length()).fold(0.0f32, f32::max);
                        assert!((far - 0.33).abs() < 1e-3, "{far}");
                        for p in &o.positions {
                            assert!(p[2] * s < 0.11 + 0.010 && p[2] * s > -0.12, "{p:?}");
                        }
                    }
                }
            }
        }
    }
}
