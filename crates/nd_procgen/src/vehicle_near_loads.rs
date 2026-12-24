//! [r45-cars] What the site trucks and the flask carrier carry, near: the
//! mixer's drum and its frame, the loader crane folded behind a flatbed's
//! cab, the loads on its deck, the fuel cask on its saddles.

use super::near::*;
use super::skin::*;
use super::*;
use glam::Quat;
use nd_sim::vehicle::Load;
use std::f32::consts::{FRAC_PI_2, PI, TAU};


/// A rod of `r` between two points.
fn rod(m: &mut MeshData, a: Vec3, b: Vec3, r: f32, sides: usize, c: [f32; 4]) {
    hose(m, &[(a, r), (b, r)], sides, true, c);
}

/// A box between two points, `w` wide and `h` high.
fn beam(m: &mut MeshData, a: Vec3, b: Vec3, w: f32, h: f32, c: [f32; 4]) {
    let d = b - a;
    let rot = Quat::from_rotation_arc(Vec3::X, d.normalize_or(Vec3::X));
    puff(m, (a + b) * 0.5, rot, Vec3::new(d.length() * 0.5, h * 0.5, w * 0.5), 0.010, 1, c);
}

// ── the mixer ───────────────────────────────────────────────────────────────

/// The drum from its hub `a` to its mouth `z`, `profile` (along, radius):
/// smooth steel with its welds, a track for the rollers, two starts of
/// spiral fins, the mouth with the blades inside, splashes at its rim.
pub(super) fn drum(d: NearDetail, a: Vec3, z: Vec3, profile: &[(f32, f32)], col: [f32; 3], fin: [f32; 3]) -> MeshData {
    let close = d.close();
    let mut m = MeshData::default();
    let axis = (z - a).normalize();
    let long = (z - a).length();
    let curve = Curve::new(profile);
    let sides = if close { 48 } else { 18 };
    let skin = paint(col);
    let n = if close { 18 } else { 8 };
    let mut prof: Vec<(f32, f32, bool)> = vec![(0.0, 0.0, true)];
    prof.extend((0..=n).map(|i| i as f32 / n as f32).map(|t| (t * long, curve.at(t), t == 0.0)));
    turned(&mut m, a, axis, &prof, sides, skin);
    // The welds between its sheets, the track.
    let band = |m: &mut MeshData, t: f32, w: f32, h: f32, c: [f32; 4]| {
        let (x, r) = (t * long, |x: f32| curve.at(x / long));
        turned(m, a, axis, &[(x - w, r(x - w), true), (x - w * 0.8, r(x - w) + h, true), (x + w * 0.8, r(x + w) + h, true), (x + w, r(x + w), true)], sides, c);
    };
    if close {
        for t in [0.20, 0.40, 0.62] {
            band(&mut m, t, 0.012, 0.004, skin);
        }
    }
    band(&mut m, 0.80, 0.055, 0.050, steel(0.9));
    // The fins, a flat bar on edge along each helix.
    let p1 = axis.cross(Vec3::Y).normalize();
    let p2 = axis.cross(p1).normalize();
    let segs = if close { 60 } else { 20 };
    for start in 0..2 {
        let at = |t: f32| -> (Vec3, Vec3) {
            let th = start as f32 * PI + t * 1.5 * TAU;
            let out = p1 * th.cos() + p2 * th.sin();
            (a + axis * t * long + out * curve.at(t), out)
        };
        let (w, h) = (0.034, 0.060);
        let mut faces: [Vec<Vec<(Vec3, Vec3)>>; 3] = Default::default();
        for i in 0..=segs {
            let t = 0.08 + 0.68 * i as f32 / segs as f32;
            let ((p, out), (q, _)) = (at(t), at(t + 0.004));
            let side = (q - p).normalize_or(axis).cross(out).normalize_or(axis);
            let (l0, r0) = (p - side * w - out * 0.03, p + side * w - out * 0.03);
            let (l1, r1) = (p - side * w * 0.7 + out * h, p + side * w * 0.7 + out * h);
            faces[0].push(vec![(l0, -side), (l1, -side)]);
            faces[1].push(vec![(l1, out), (r1, out)]);
            faces[2].push(vec![(r1, side), (r0, side)]);
        }
        for f in &faces {
            grid(&mut m, f, paint(fin));
        }
    }
    // The mouth: a rolled rim, gray with old concrete, dark inside.
    let rim = curve.at(1.0);
    let ring: Vec<(Vec3, f32)> = (0..=sides).map(|i| i as f32 / sides as f32 * TAU).map(|t| (z + (p1 * t.cos() + p2 * t.sin()) * rim, 0.028)).collect();
    hose(&mut m, &ring, 6, false, part([0.34, 0.335, 0.32], kind::ROUGH, 1.0));
    turned(&mut m, z, axis, &[(-0.02, rim - 0.012, false), (-0.30, rim * 0.98, false), (-0.62, rim * 0.72, true), (-0.62, 0.0, false)], sides, part([0.16, 0.155, 0.145], kind::ROUGH, 0.35));
    if close {
        // Splashes that ran down from it.
        for i in 0..14 {
            let th = dice(3, i) * TAU;
            let (t0, w) = (0.985, 0.03 + 0.05 * dice(5, i));
            let len = 0.03 + 0.10 * dice(7, i);
            let on = |t: f32, th: f32| {
                let out = p1 * th.cos() + p2 * th.sin();
                (a + axis * t * long + out * (curve.at(t) + 0.003), out)
            };
            strip4(&mut m, [on(t0, th - w), on(t0, th + w), on(t0 - len, th + w * 0.35), on(t0 - len, th - w * 0.35)], part([0.36, 0.355, 0.34], kind::ROUGH, 1.0));
        }
        for i in 0..2 {
            // The blades' ends.
            let th = i as f32 * PI + 0.7;
            let (o, e) = (p1 * th.cos() + p2 * th.sin(), p1 * (th + 0.9).cos() + p2 * (th + 0.9).sin());
            let q = [z - axis * 0.04 + o * rim * 0.97, z - axis * 0.04 + o * rim * 0.62, z - axis * 0.34 + e * rim * 0.62, z - axis * 0.34 + e * rim * 0.97];
            let nn = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(axis);
            for nn in [nn, -nn] {
                strip4(&mut m, q.map(|p| (p, nn)), part([0.30, 0.295, 0.28], kind::ROUGH, 0.6));
            }
        }
    }
    m
}

/// What carries the drum: rails, the gearbox under its hub, the rollers
/// under its track, the hopper over the mouth, the chutes, a ladder, the
/// water tank behind the cab.
#[allow(clippy::too_many_arguments)]
pub(super) fn mixer_frame(b: &mut B, rx: f32, cr: f32, a: Vec3, z: Vec3, track: f32, rim: f32, tank: [f32; 3], col: [f32; 3]) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let v = Vec3::new;
    let axis = (z - a).normalize();
    let long = (z - a).length();
    let frame = part([0.075, 0.077, 0.082], kind::PAINT, 0.8);
    let m = &mut b.body;
    for s in [-1.0f32, 1.0] {
        puff(m, v((rx + cr) * 0.5 - 0.05, 0.86, s * 0.44), ID, v((cr - rx) * 0.5 - 0.15, 0.12, 0.05), 0.012, 1, frame);
    }
    for x in lines(rx + 0.35, cr - 0.30, 1.1) {
        puff(m, v(x, 0.88, 0.0), ID, v(0.045, 0.08, 0.42), 0.010, 1, frame);
    }
    // The gearbox and its stand.
    let hub = a - axis * 0.02;
    for s in [-1.0f32, 1.0] {
        beam(m, v(a.x + 0.16, 0.95, s * 0.36), v(a.x + 0.04, 1.86, s * 0.20), 0.05, 0.22, frame);
    }
    puff(m, v(a.x + 0.10, 1.05, 0.0), ID, v(0.22, 0.05, 0.42), 0.012, 1, frame);
    turned(m, hub + axis * 0.02, -axis, &[(0.0, 0.0, false), (0.0, 0.26, true), (0.10, 0.26, true), (0.14, 0.20, true), (0.30, 0.18, true), (0.30, 0.10, true), (0.42, 0.09, true), (0.42, 0.0, false)], if close { 20 } else { 8 }, part([0.05, 0.10, 0.20], kind::PAINT, 0.9));
    // The rollers' stand at the back.
    let under = a + axis * track * long;
    let r = rim;
    for s in [-1.0f32, 1.0] {
        let roll = v(under.x + 0.04, under.y - r * 0.80, s * r * 0.60);
        turned(m, roll - axis * 0.09, axis, &[(0.0, 0.0, false), (0.0, 0.10, true), (0.18, 0.10, true), (0.18, 0.0, false)], if close { 18 } else { 8 }, steel(0.8));
        beam(m, v(roll.x - 0.10, 0.95, s * 0.50), v(roll.x - 0.02, roll.y - 0.08, s * r * 0.62), 0.07, 0.16, frame);
        beam(m, v(rx + 0.34, 0.95, s * 0.50), v(roll.x - 0.05, roll.y - 0.10, s * r * 0.62), 0.06, 0.10, frame);
        // Up beside the drum to the hopper.
        let knee = v(z.x + 0.06, z.y + 0.20, s * 0.74);
        beam(m, v(roll.x - 0.06, roll.y - 0.05, s * 0.80), knee, 0.05, 0.08, frame);
        beam(m, knee, v(z.x - 0.10, z.y + rim + 0.22, s * 0.40), 0.05, 0.08, frame);
    }
    // ── the hopper: four sloping sheets over the mouth ──
    let c = paint(mul(col, 0.9));
    let top = z.y + rim + 0.52;
    let (hx, y0) = (z.x - 0.16, z.y + rim + 0.02);
    let rim_c = |x: f32, zz: f32| v(hx + x, top, zz);
    let low = |x: f32, zz: f32| v(hx + 0.10 + x, y0, zz);
    let (o, i) = ([rim_c(-0.42, -0.50), rim_c(0.42, -0.50), rim_c(0.42, 0.50), rim_c(-0.42, 0.50)], [low(-0.16, -0.20), low(0.16, -0.20), low(0.16, 0.20), low(-0.16, 0.20)]);
    for k in 0..4 {
        let j = (k + 1) % 4;
        let q = [i[k], i[j], o[j], o[k]];
        let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(Vec3::Y);
        let n = if n.dot(q[0] - v(hx, q[0].y, 0.0)) < 0.0 { -n } else { n };
        strip4(m, q.map(|p| (p, n)), c);
        strip4(m, q.map(|p| (p - n * 0.006, -n)), part([0.30, 0.295, 0.28], kind::ROUGH, 0.6));
        rod(m, o[k], o[j], 0.016, 5, c);
    }
    // ── the chutes: half pipes, one under the mouth, one swung out ──
    let chute = |m: &mut MeshData, p: Vec3, q: Vec3, r: f32| {
        let along = (q - p).normalize();
        let side = along.cross(Vec3::Y).normalize_or(Vec3::Z);
        let down = side.cross(along).normalize();
        let down = if down.y > 0.0 { -down } else { down };
        let n = if close { 10 } else { 5 };
        let row = |at: Vec3, inside: bool| -> Vec<(Vec3, Vec3)> {
            (0..=n).map(|i| i as f32 / n as f32 * PI).map(|t| side * t.cos() + down * t.sin()).map(|o| (at + o * (r - if inside { 0.006 } else { 0.0 }), if inside { -o } else { o })).collect()
        };
        grid(m, &[row(p, false), row(q, false)], c);
        grid(m, &[row(p, true), row(q, true)], part([0.34, 0.335, 0.32], kind::ROUGH, 0.8));
        for s in [-1.0f32, 1.0] {
            rod(m, p + side * s * r, q + side * s * r, 0.011, 5, c);
        }
    };
    let mouth = v(z.x - 0.02, z.y - rim * 0.72, 0.0);
    let bend = v(rx + 0.12, 1.62, 0.0);
    chute(m, mouth, bend, 0.24);
    chute(m, bend + v(0.02, -0.10, 0.0), v(rx + 0.02, 1.22, 0.62), 0.20);
    turned(m, v(rx + 0.24, 0.92, 0.0), Vec3::Y, &[(0.0, 0.05, true), (0.62, 0.05, true), (0.62, 0.0, false)], 10, steel(0.8));
    // ── ladder and platform on the left ──
    for s in [-1.0f32, 1.0] {
        rod(m, v(rx + 0.16, 0.66, -0.80 + s * 0.19), v(z.x - 0.10, z.y + rim + 0.40, -0.80 + s * 0.19), 0.016, 6, steel(1.0));
    }
    let n = 8;
    for i in 0..n {
        let k = (i as f32 + 0.5) / n as f32;
        let (x, y) = (lerp(rx + 0.16, z.x - 0.10, k), lerp(0.66, z.y + rim + 0.40, k));
        rod(m, v(x, y, -0.99), v(x, y, -0.61), 0.013, 5, steel(1.0));
    }
    // ── the water tank across the frame, its straps, a gauge ──
    let wt = cr - 0.33;
    let t = paint(tank);
    turned(m, v(wt, 1.50, -0.92), Vec3::Z, &[(0.0, 0.0, false), (0.0, 0.15, false), (0.035, 0.25, false), (0.10, 0.29, false), (1.74, 0.29, false), (1.805, 0.25, false), (1.84, 0.15, false), (1.84, 0.0, false)], if close { 28 } else { 12 }, t);
    for z in [-0.52f32, 0.52] {
        turned(m, v(wt, 1.50, z - 0.025), Vec3::Z, &[(0.0, 0.291, true), (0.0, 0.299, true), (0.05, 0.299, true), (0.05, 0.291, true)], if close { 28 } else { 12 }, steel(0.9));
        puff(m, v(wt, 1.10, z), ID, v(0.20, 0.13, 0.05), 0.012, 1, frame);
    }
    if close {
        rod(m, v(wt - 0.16, 1.30, 0.932), v(wt - 0.16, 1.70, 0.932), 0.009, 6, part([0.10, 0.22, 0.30], kind::GLOSS_BLACK, 1.0));
        // A hose on its reel at the back right.
        let reel = v(rx + 0.62, 1.22, 0.86);
        for i in 0..4 {
            let r = 0.12 + 0.018 * i as f32;
            let pts: Vec<(Vec3, f32)> = (0..=16).map(|k| k as f32 / 16.0 * TAU).map(|t| (reel + v(t.cos() * r, t.sin() * r, 0.012 * (i % 2) as f32), 0.012)).collect();
            hose(m, &pts, 5, false, part([0.40, 0.06, 0.03], kind::TRIM, 0.9));
        }
        turned(m, reel - Vec3::Z * 0.03, Vec3::Z, &[(0.0, 0.09, true), (0.07, 0.09, true), (0.07, 0.0, false)], 12, plastic(0.8));
        puff(m, v(rx + 0.62, 1.02, 0.80), ID, v(0.10, 0.09, 0.05), 0.012, 1, plastic(0.8));
    }
}

// ── the flatbed ─────────────────────────────────────────────────────────────

/// A loader crane folded across the frame at `x`: the column, two booms
/// one over the other, rams, legs, levers.
pub(super) fn crane(b: &mut B, x: f32, hw: f32, col: [f32; 3]) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let v = Vec3::new;
    let (c, dark) = (paint(col), part([0.055, 0.056, 0.060], kind::PAINT, 0.9));
    let n = if close { 18 } else { 8 };
    let m = &mut b.body;
    // Foot, outriggers with their legs up.
    puff(m, v(x, 0.94, 0.0), ID, v(0.26, 0.20, 0.44), 0.02, 1, dark);
    puff(m, v(x, 0.92, 0.0), ID, v(0.085, 0.075, hw - 0.04), 0.012, 1, c);
    for s in [-1.0f32, 1.0] {
        turned(m, v(x, 0.50, s * (hw - 0.07)), Vec3::Y, &[(0.0, 0.0, false), (0.0, 0.11, true), (0.03, 0.11, true), (0.045, 0.035, true), (0.22, 0.035, true), (0.22, 0.062, true), (0.98, 0.062, true), (0.98, 0.0, false)], n, dark);
    }
    // The column on its slewing ring.
    turned(m, v(x, 1.12, 0.0), Vec3::Y, &[(0.0, 0.24, true), (0.07, 0.24, true), (0.07, 0.17, true), (0.70, 0.15, true), (0.70, 0.0, false)], n + 4, c);
    puff(m, v(x, 1.92, 0.0), ID, v(0.15, 0.20, 0.17), 0.03, 1, c);
    // Two booms, each a box of steel plate; the outer one's sections drawn in.
    let (za, zb) = (hw - 0.20, -(hw - 0.16));
    let (y1, y2) = (2.16f32, 2.46f32);
    beam(m, v(x - 0.12, y1 - 0.05, -0.12), v(x - 0.12, y1, za), 0.15, 0.20, c);
    beam(m, v(x + 0.10, y2, za), v(x + 0.10, y2, zb + 0.40), 0.16, 0.22, c);
    for (i, (z, s)) in [(zb + 0.30, 0.14), (zb + 0.18, 0.115), (zb + 0.08, 0.09)].into_iter().enumerate() {
        beam(m, v(x + 0.10, y2, zb + 0.42), v(x + 0.10, y2, z), s, s + 0.05, if i % 2 == 0 { steel(0.9) } else { c });
    }
    // The knuckle.
    turned(m, v(x - 0.21, y1 + 0.12, za - 0.02), Vec3::X, &[(0.0, 0.0, false), (0.0, 0.13, true), (0.42, 0.13, true), (0.42, 0.0, false)], n, dark);
    beam(m, v(x + 0.02, y1 + 0.02, za), v(x + 0.02, y2 - 0.02, za), 0.24, 0.16, c);
    // Rams and hoses.
    let ram = |m: &mut MeshData, a: Vec3, z: Vec3| {
        rod(m, a, a.lerp(z, 0.62), 0.045, n / 2 + 3, dark);
        rod(m, a.lerp(z, 0.55), z, 0.026, n / 2 + 3, part(CHROME, kind::CHROME, 0.9));
    };
    ram(m, v(x - 0.12, 1.55, 0.13), v(x - 0.12, y1 - 0.12, 0.62));
    ram(m, v(x + 0.10, y2 - 0.17, zb + 0.55), v(x + 0.10, y2 - 0.13, za - 0.10));
    if close {
        for i in 0..4 {
            let q = 0.018 * i as f32;
            hose(m, &[(v(x + 0.17, 1.30, -0.06 + q), 0.008), (v(x + 0.20, 1.80, -0.05 + q), 0.008), (v(x + 0.16, y1 + 0.10, 0.12 + q), 0.008), (v(x - 0.02, y1 + 0.13, za * 0.6), 0.008), (v(x - 0.02, y1 + 0.13 + q, za - 0.10), 0.008)], 5, false, plastic(0.9));
        }
        // The levers on the curb side, a warning triangle of paint on the boom.
        puff(m, v(x, 1.24, hw - 0.20), ID, v(0.19, 0.060, 0.055), 0.010, 1, dark);
        for i in 0..6 {
            let p = v(x - 0.15 + 0.06 * i as f32, 1.30, hw - 0.20);
            rod(m, p, p + v(0.0, 0.12, 0.012), 0.006, 5, steel(1.0));
            puff(m, p + v(0.0, 0.135, 0.014), ID, v(0.012, 0.018, 0.012), 0.011, 1, part([[0.50, 0.03, 0.02], [0.02, 0.02, 0.022]][i % 2], kind::GLOSS_BLACK, 1.0));
        }
        for i in 0..5 {
            let z = 0.36 - i as f32 * 0.16;
            strip4(m, [(0.0, -0.10), (0.08, -0.10), (0.16, 0.10), (0.08, 0.10)].map(|(dz, dy)| (v(x + 0.183, y2 + dy, z - dz), Vec3::X)), part([0.02, 0.02, 0.022], kind::GLOSS_BLACK, 1.0));
        }
    }
    // The hook, hung in its rest.
    let h = v(x + 0.10, y2 - 0.12, zb + 0.02);
    puff(m, h, ID, v(0.035, 0.07, 0.03), 0.015, 1, part([0.60, 0.38, 0.02], kind::PAINT, 1.0));
    let hook: Vec<(Vec3, f32)> = (0..=8).map(|i| i as f32 / 8.0 * 4.0).map(|t| (h + v(0.045 * (t - 0.3).sin(), -0.12 + 0.045 * (t - 0.3).cos(), 0.0), 0.013)).collect();
    hose(m, &hook, 6, true, steel(1.0));
}

/// A webbing strap over a load `h` high and `w` to either side of the
/// middle, with its ratchet.
fn strap(m: &mut MeshData, x: f32, deck: f32, h: f32, w: f32, edge: f32, c: [f32; 4]) {
    let v = Vec3::new;
    puff(m, v(x, deck + h + 0.004, 0.0), ID, v(0.026, 0.003, w), 0.002, 1, c);
    for s in [-1.0f32, 1.0] {
        beam(m, v(x, deck + 0.02, s * edge), v(x, deck + h, s * (w + 0.003)), 0.006, 0.052, c);
    }
    puff(m, v(x, deck + 0.24, edge + 0.010), ID, v(0.034, 0.075, 0.018), 0.008, 1, steel(1.0));
}

/// The load on a deck from `d0` to `d1` at `deck`.
pub(super) fn load(b: &mut B, l: Load, d0: f32, d1: f32, deck: f32, hw: f32) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let v = Vec3::new;
    let m = &mut b.body;
    let (mid, long) = ((d0 + d1) * 0.5, d1 - d0 - 0.4);
    let web = part([0.62, 0.24, 0.02], kind::FABRIC, 1.0);
    let wood = |k: f32| part(mul([0.42, 0.29, 0.155], k), kind::ROUGH, 1.0);
    let bearers = |m: &mut MeshData, x0: f32, x1: f32| {
        for x in [x0 + 0.3, x1 - 0.3] {
            puff(m, v(x, deck + 0.055, 0.0), ID, v(0.045, 0.040, hw - 0.20), 0.006, 1, wood(0.55));
        }
    };
    match l {
        Load::Timber => {
            for i in 0..3usize {
                let (x0, x1) = (d0 + 0.3 + i as f32 * long / 3.0, d0 + 0.18 + (i + 1) as f32 * long / 3.0);
                bearers(m, x0, x1);
                let (nz, ny) = if close { (8usize, 9usize) } else { (3, 3) };
                let (w, h) = ((hw - 0.18) * 2.0 / nz as f32, 0.80 / ny as f32);
                for a in 0..nz {
                    for q in 0..ny {
                        if a > 0 && a + 1 < nz && q > 0 && q + 1 < ny && !close {
                            continue;
                        }
                        let k = 0.85 + 0.35 * dice((i * 97 + a) as u64, q as u64);
                        let out = 0.05 * dice((i * 31 + a) as u64, 40 + q as u64);
                        m.boxed(v((x0 + x1) * 0.5 + out - 0.02, deck + 0.095 + (q as f32 + 0.5) * h, -(hw - 0.18) + (a as f32 + 0.5) * w), v(x1 - x0 - 0.05, h - 0.006, w - 0.006), 0.0, wood(k));
                    }
                }
                strap(m, (x0 + x1) * 0.5, deck, 0.90, hw - 0.18, hw - 0.02, web);
            }
        }
        Load::Steel => {
            // Beams side by side, a second layer on battens.
            let c = part([0.20, 0.175, 0.165], kind::ALLOY, 0.9);
            bearers(m, d0, d1);
            for (y, n) in [(0.09f32, 4usize), (0.57, 3)] {
                for k in 0..n {
                    let z = (k as f32 - (n as f32 - 1.0) * 0.5) * hw * 0.48;
                    let x = mid + 0.10 * (dice(9, (k * 3 + n) as u64) - 0.5);
                    for (yy, hh, ww) in [(0.011f32, 0.022f32, 0.21f32), (0.215, 0.39, 0.016), (0.419, 0.022, 0.21)] {
                        m.boxed(v(x, deck + y + yy, z), v(long, hh, ww), 0.0, c);
                    }
                }
            }
            for x in [mid - long * 0.3, mid + long * 0.3] {
                puff(m, v(x, deck + 0.545, 0.0), ID, v(0.04, 0.022, hw * 0.86), 0.006, 1, wood(0.6));
                strap(m, x + 0.12, deck, 1.01, hw * 0.60, hw - 0.02, web);
            }
        }
        Load::Rebar => {
            let rust = part([0.21, 0.085, 0.036], kind::ROUGH, 0.9);
            bearers(m, d0, d1);
            for k in 0..3usize {
                let zc = (k as f32 - 1.0) * hw * 0.60;
                let bars = if close { 26 } else { 9 };
                for i in 0..bars {
                    // Packed around a middle.
                    let (r, t) = (0.030 + 0.165 * ((i as f32 + 0.5) / bars as f32).sqrt(), i as f32 * 2.4);
                    let (y, z) = (deck + 0.095 + 0.20 + r * t.sin() * 0.9, zc + r * t.cos());
                    let out = 0.12 * (dice(k as u64, i as u64) - 0.5);
                    let sag = 0.012 * dice(k as u64 + 5, i as u64);
                    hose(m, &[(v(mid - long * 0.5 + out, y, z), 0.013), (v(mid, y - sag, z), 0.013), (v(mid + long * 0.5 + out, y, z), 0.013)], 5, true, rust);
                }
                for x in lines(mid - long * 0.42, mid + long * 0.42, 1.2) {
                    let ring: Vec<(Vec3, f32)> = (0..=12).map(|i| i as f32 / 12.0 * TAU).map(|t| (v(x, deck + 0.295 + 0.200 * t.sin(), zc + 0.212 * t.cos()), 0.005)).collect();
                    hose(m, &ring, 4, false, steel(0.8));
                }
            }
            strap(m, mid, deck, 0.50, hw * 0.80, hw - 0.02, web);
        }
        Load::BrickPallets => {
            let n = ((long / 1.2).floor() as i32).max(2);
            for i in 0..n {
                let x = d0 + 0.3 + (i as f32 + 0.5) * long / n as f32;
                for (j, z) in [-hw * 0.5, hw * 0.5].into_iter().enumerate() {
                    for k in 0..3 {
                        m.boxed(v(x, deck + 0.05, z + (k as f32 - 1.0) * 0.42), v(1.0, 0.08, 0.09), 0.0, wood(0.7));
                    }
                    for k in 0..5 {
                        m.boxed(v(x + (k as f32 - 2.0) * 0.22, deck + 0.105, z), v(0.12, 0.022, 1.0), 0.0, wood(0.9));
                    }
                    // Courses, the headers turned by turns.
                    let courses = if close { 10 } else { 4 };
                    let h = 0.80 / courses as f32;
                    for k in 0..courses {
                        let t = 0.80 + 0.35 * dice((i * 2) as u64 + j as u64, k as u64);
                        m.boxed(v(x, deck + 0.12 + (k as f32 + 0.5) * h, z), v(0.95 - 0.012 * (k % 2) as f32, h - 0.008, 0.95 - 0.012 * ((k + 1) % 2) as f32), 0.0, part(mul([0.31, 0.098, 0.058], t), kind::ROUGH, 1.0));
                    }
                    if close {
                        for s in [-1.0f32, 1.0] {
                            for q in [-0.24f32, 0.24] {
                                m.boxed(v(x + q, deck + 0.52, z + s * 0.478), v(0.018, 0.81, 0.004), 0.0, plastic(1.0));
                            }
                        }
                    }
                }
            }
        }
        Load::Glass => {
            // An A-frame with panes leaning on both sides.
            let c = part([0.10, 0.20, 0.36], kind::PAINT, 1.0);
            for x in lines(mid - long * 0.46, mid + long * 0.46, 1.3) {
                for s in [-1.0f32, 1.0] {
                    beam(m, v(x, deck + 0.03, s * 0.62), v(x, deck + 1.80, s * 0.06), 0.05, 0.05, c);
                    beam(m, v(x, deck + 0.10, s * 0.10), v(x, deck + 0.10, s * 0.88), 0.05, 0.07, c);
                }
            }
            beam(m, v(mid - long * 0.48, deck + 1.82, 0.0), v(mid + long * 0.48, deck + 1.82, 0.0), 0.08, 0.06, c);
            for s in [-1.0f32, 1.0] {
                let panes = if close { 5 } else { 2 };
                for k in 0..panes {
                    let o = 0.045 + 0.026 * k as f32;
                    let half = long * 0.45 - 0.09 * k as f32;
                    let (p, q) = (v(0.0, deck + 0.16, s * (0.62 + o)), v(0.0, deck + 1.70 - 0.05 * k as f32, s * (0.11 + o)));
                    let n = v(0.0, 0.30, s).normalize();
                    let ring = [p - Vec3::X * half, p + Vec3::X * half, q + Vec3::X * half, q - Vec3::X * half].map(|r| r + Vec3::X * mid);
                    let last = k + 1 == panes;
                    let sheet = part([0.030, 0.060, 0.055], kind::GLASS, if close { 0.16 } else { 1.0 });
                    if close {
                        strip4(&mut b.glass, ring.map(|r| (r, n)), sheet);
                    } else if last {
                        strip4(m, ring.map(|r| (r, n)), sheet);
                    }
                    // The green of its edges.
                    let e = part([0.10, 0.34, 0.26], kind::GLOSS_BLACK, 1.0);
                    beam(m, ring[3], ring[2], 0.010, 0.006, e);
                    beam(m, ring[1], ring[2], 0.010, 0.006, e);
                    beam(m, ring[0], ring[3], 0.010, 0.006, e);
                }
            }
        }
        Load::Pipe => {
            let c = part([0.60, 0.59, 0.55], kind::TRIM, 1.0);
            bearers(m, d0, d1);
            let r = 0.155;
            for (row, n) in [(0usize, 6usize), (1, 5), (2, 4)] {
                for k in 0..n {
                    let z = (k as f32 - (n as f32 - 1.0) * 0.5) * r * 2.04;
                    let at = v(d0 + 0.22 + 0.09 * dice(row as u64, k as u64), deck + 0.095 + r + row as f32 * r * 1.76, z);
                    turned(m, at, Vec3::X, &[(0.45, 0.0, true), (0.45, r - 0.014, true), (0.0, r - 0.014, true), (0.0, r, true), (long, r, true), (long, r - 0.014, true), (long - 0.45, r - 0.014, true), (long - 0.45, 0.0, true)], if close { 18 } else { 8 }, c);
                }
            }
            for s in [-1.0f32, 1.0] {
                for x in [mid - long * 0.32, mid + long * 0.32] {
                    puff(m, v(x, deck + 0.45, s * (hw - 0.10)), ID, v(0.04, 0.45, 0.035), 0.010, 1, plastic(0.9));
                }
            }
            for x in [mid - long * 0.22, mid + long * 0.22] {
                strap(m, x, deck, 0.94, r * 4.0, hw - 0.02, web);
            }
        }
        Load::Scrap => {
            // A heap of plate, pipe and sheet.
            let n = if close { 64 } else { 22 };
            for i in 0..n {
                let q = |k: u64| dice(100 + i, k);
                let (x, z) = (mid + (q(0) - 0.5) * long * 0.94, (q(1) - 0.5) * hw * 1.5);
                let top = 0.62 * (1.0 - (z / hw).powi(2)) * (1.0 - ((x - mid) / (long * 0.55)).powi(2)).max(0.1);
                let at = v(x, deck + 0.08 + top * q(2), z);
                let rot = Quat::from_euler(glam::EulerRot::YXZ, q(3) * TAU, (q(4) - 0.5) * 1.1, (q(5) - 0.5) * 1.1);
                let c = [[0.24, 0.105, 0.048], [0.16, 0.075, 0.040], [0.26, 0.26, 0.27], [0.13, 0.15, 0.17], [0.34, 0.30, 0.22]][(q(6) * 4.99) as usize];
                let c = part(mul(c, 0.7 + 0.5 * q(7)), if q(8) < 0.3 { kind::ALLOY } else { kind::ROUGH }, 0.85);
                if i % 3 == 0 {
                    let dir = rot * Vec3::X * (0.35 + 0.55 * q(9));
                    rod(m, at - dir, at + dir, 0.03 + 0.05 * q(10), 7, c);
                } else {
                    puff(m, at, rot, v(0.20 + 0.40 * q(9), 0.012 + 0.03 * q(10), 0.14 + 0.24 * q(11)), 0.008, 1, c);
                }
            }
        }
        Load::Crates => {
            let n = 3usize;
            for i in 0..n {
                let (w, h) = (long * 0.86 / n as f32, if i % 2 == 0 { 1.0 } else { 0.82 });
                let x = mid + (i as f32 - 1.0) * (w + 0.06);
                let half = v(w * 0.5, h * 0.5, hw * 0.78);
                let c = v(x, deck + 0.10 + h * 0.5, 0.0);
                for z in [-half.z * 0.7, half.z * 0.7] {
                    puff(m, v(x, deck + 0.05, z), ID, v(half.x, 0.048, 0.05), 0.006, 1, wood(0.6));
                }
                let boards = if close { 6 } else { 2 };
                for k in 0..boards {
                    let bh = h / boards as f32;
                    m.boxed(v(c.x, deck + 0.10 + (k as f32 + 0.5) * bh, 0.0), v(half.x * 2.0, bh - 0.008, half.z * 2.0), 0.0, wood(0.95 + 0.25 * dice(i as u64, k as u64)));
                }
                // Battens around it.
                for sx in [-1.0f32, 0.0, 1.0] {
                    for s in [-1.0f32, 1.0] {
                        puff(m, c + v(sx * (half.x - 0.05), 0.0, s * (half.z + 0.010)), ID, v(0.045, half.y, 0.012), 0.005, 1, wood(0.8));
                    }
                }
                for y in [-1.0f32, 1.0] {
                    for s in [-1.0f32, 1.0] {
                        puff(m, c + v(0.0, y * (half.y - 0.05), s * (half.z + 0.012)), ID, v(half.x, 0.045, 0.012), 0.005, 1, wood(0.85));
                    }
                }
                for k in 0..5 {
                    m.boxed(v(c.x, c.y + half.y + 0.010, (k as f32 - 2.0) * half.z * 0.4), v(half.x * 2.0, 0.020, half.z * 0.38), 0.0, wood(0.9 + 0.2 * dice(i as u64 + 9, k)));
                }
                strap(m, x, deck, h + 0.12, half.z + 0.02, hw - 0.02, web);
            }
        }
        Load::Logs => logs(m, d0, d1, deck, hw, close),
    }
}

/// Logs between stanchions: bark with its ridges, sawn ends with rings.
fn logs(m: &mut MeshData, d0: f32, d1: f32, deck: f32, hw: f32, close: bool) {
    let v = Vec3::new;
    let sides = if close { 16 } else { 7 };
    let rows: [(f32, usize); 3] = [(0.34, 3), (0.90, 2), (1.42, 1)];
    for (y, n) in rows {
        for k in 0..n {
            let r = 0.32 + 0.03 * ((k + n) % 3) as f32;
            let z = (k as f32 - (n as f32 - 1.0) * 0.5) * hw * 0.62;
            let (a, e) = (v(d0 + 0.08 + 0.10 * dice(n as u64, k as u64), deck + y, z), v(d1 - 0.12, deck + y - 0.01, z + 0.02));
            let dir = (e - a).normalize();
            let long = a.distance(e);
            let bark = part(mul([0.105, 0.070, 0.045], 0.85 + 0.35 * dice(k as u64, n as u64)), kind::ROUGH, 0.9);
            let wave: Vec<(f32, f32, bool)> = (0..=10).map(|i| i as f32 / 10.0).map(|t| (t * long, r * (1.04 - 0.10 * t) + 0.012 * (t * 23.0 + k as f32).sin(), false)).collect();
            turned(m, a, dir, &wave, sides, bark);
            for (at, dir, r) in [(a, -dir, wave[0].1), (e, dir, wave[10].1)] {
                // Rings of the cut.
                for (r0, r1, c) in [(0.0, 0.28, [0.40, 0.255, 0.130]), (0.28, 0.62, [0.52, 0.355, 0.185]), (0.62, 0.91, [0.46, 0.305, 0.155])] {
                    turned(m, at, dir, &[(0.004, r * r1, true), (0.004, r * r0, true)], sides, part(c, kind::ROUGH, 1.0));
                }
                turned(m, at, dir, &[(0.0, r, true), (0.004, r * 0.91, true)], sides, bark);
            }
        }
    }
    let n = 4;
    for i in 0..n {
        let x = d0 + 0.3 + (d1 - d0 - 0.6) * i as f32 / (n - 1) as f32;
        for s in [-1.0f32, 1.0] {
            puff(m, v(x, deck + 0.95, s * (hw - 0.05)), ID, v(0.055, 0.95, 0.045), 0.012, 1, plastic(1.0));
        }
    }
    for i in [0, n - 1] {
        let x = d0 + 0.45 + (d1 - d0 - 0.9) * i as f32 / (n - 1) as f32;
        let over: Vec<(Vec3, f32)> = [(-hw + 0.04, 0.05), (-hw * 0.62, 0.72), (-0.34, 1.30), (0.0, 1.76), (0.34, 1.30), (hw * 0.62, 0.72), (hw - 0.04, 0.05)].into_iter().map(|(z, y)| (v(x, deck + y, z), 0.010)).collect();
        hose(m, &over, 5, false, steel(0.9));
    }
}

// ── the fuel cask ───────────────────────────────────────────────────────────

/// The cask from `c0` to `c1` over a deck at `deck`: a finned steel body
/// between two white shock absorbers, on its saddles, tied down.
pub(super) fn cask(b: &mut B, c0: f32, c1: f32, deck: f32, r: f32, hw: f32) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let v = Vec3::new;
    let n = if close { 40 } else { 14 };
    let y = deck + 0.25 + r;
    let at = v(c0, y, 0.0);
    let long = c1 - c0;
    let m = &mut b.body;
    let white = part([0.66, 0.66, 0.64], kind::PAINT, 1.0);
    let body = part([0.38, 0.395, 0.42], kind::ALLOY, 1.0);
    let yellow = part([0.72, 0.46, 0.02], kind::PAINT, 1.0);
    let cap = 0.62;
    turned(m, at, Vec3::X, &[(0.0, 0.0, false), (0.0, r - 0.12, true), (0.10, r, true), (cap - 0.05, r, true), (cap, r - 0.05, true), (cap, r - 0.14, false)], n, white);
    turned(m, at, Vec3::X, &[(long - cap, r - 0.14, false), (long - cap, r - 0.05, true), (long - cap + 0.05, r, true), (long - 0.10, r, true), (long, r - 0.12, true), (long, 0.0, false)], n, white);
    // The body and its fins, a smooth stretch in the middle for the bands.
    turned(m, at, Vec3::X, &[(cap - 0.02, r - 0.16, true), (long - cap + 0.02, r - 0.16, true)], n, body);
    let (a, z, mid) = (cap + 0.12, long - cap - 0.12, long * 0.5);
    for x in lines(a, z, if close { 0.085 } else { 0.30 }) {
        if (x - mid).abs() < 0.42 {
            continue;
        }
        let w = if close { 0.012 } else { 0.05 };
        turned(m, at, Vec3::X, &[(x - w, r - 0.17, true), (x - w, r - 0.065, true), (x + w, r - 0.065, true), (x + w, r - 0.17, true)], n, body);
    }
    for x in [0.30, mid, long - 0.30] {
        let s = if (x - mid).abs() < 0.1 { r - 0.150 } else { r + 0.004 };
        turned(m, at, Vec3::X, &[(x - 0.10, s, true), (x + 0.10, s, true)], n, yellow);
    }
    // Bolts around the caps.
    if close {
        for (x, s) in [(0.0f32, -1.0f32), (long, 1.0)] {
            for i in 0..16 {
                let t = i as f32 / 16.0 * TAU;
                turned(m, at + v(x, t.sin() * (r - 0.22), t.cos() * (r - 0.22)), Vec3::X * s, &[(0.0, 0.028, true), (0.018, 0.028, true), (0.018, 0.0, false)], 6, steel(1.0));
            }
        }
    }
    // Trunnions, saddles, ties.
    for x in [c0 + cap + 0.10, c1 - cap - 0.10] {
        for s in [-1.0f32, 1.0] {
            turned(m, v(x, y, s * (r - 0.20)), Vec3::Z * s, &[(0.0, 0.13, true), (0.26, 0.13, true), (0.26, 0.16, true), (0.31, 0.16, true), (0.31, 0.0, false)], if close { 18 } else { 8 }, steel(1.0));
            beam(m, v(x - 0.42, deck + 0.12, s * (hw - 0.10)), v(x, y - 0.04, s * (r + 0.02)), 0.035, 0.09, yellow);
            beam(m, v(x + 0.42, deck + 0.12, s * (hw - 0.10)), v(x, y - 0.04, s * (r + 0.02)), 0.035, 0.09, yellow);
        }
        // A saddle cut to the cask's curve.
        let k = 9;
        for w in (0..=k).map(|i| lerp(-1.0, 1.0, i as f32 / k as f32)).collect::<Vec<_>>().windows(2) {
            let top = |t: f32| y - (r - 0.16) * (1.0 - (t * 0.80).powi(2)).sqrt() - 0.01;
            let zz = |t: f32| t * (r - 0.16) * 0.80;
            let h = (top(w[0]) + top(w[1])) * 0.5;
            m.boxed(v(x, (deck + 0.10 + h) * 0.5, (zz(w[0]) + zz(w[1])) * 0.5), v(0.26, h - deck - 0.10, (zz(w[1]) - zz(w[0])).abs() + 0.002), 0.0, plastic(0.8));
        }
    }
    // The placard: a square on its corner, a black edge, its class.
    for s in [-1.0f32, 1.0] {
        let c = v((c0 + c1) * 0.5, y, s * (r - 0.06));
        let turn = Quat::from_rotation_z(FRAC_PI_2 * 0.5);
        puff(m, c, turn, v(0.21, 0.21, 0.010), 0.006, 1, part([0.02, 0.02, 0.022], kind::GLOSS_BLACK, 1.0));
        puff(m, c + Vec3::Z * s * 0.004, turn, v(0.19, 0.19, 0.010), 0.006, 1, yellow);
        super::marks::letters(m, c + v(0.0, -0.11, s * 0.016), Vec3::Z * s, 0.16, 0.14, "7", [0.02, 0.02, 0.022]);
        // Three blades about a dot.
        let o = c + v(0.0, 0.055, s * 0.0155);
        turned(m, o, Vec3::Z * s, &[(0.0, 0.016, true), (0.0, 0.0, false)], 12, part([0.02, 0.02, 0.022], kind::GLOSS_BLACK, 1.0));
        for i in 0..3 {
            let t0 = i as f32 / 3.0 * TAU + FRAC_PI_2 - PI / 6.0;
            for j in 0..4 {
                let p = |k: f32, r: f32| {
                    let t = t0 + (j as f32 + k) / 4.0 * PI / 3.0;
                    (o + v(t.cos() * r, t.sin() * r, 0.0), Vec3::Z * s)
                };
                strip4(m, [p(0.0, 0.026), p(1.0, 0.026), p(1.0, 0.088), p(0.0, 0.088)], part([0.02, 0.02, 0.022], kind::GLOSS_BLACK, 1.0));
            }
        }
    }
}

/// The low deck under it: steel plate on two deep beams, the neck up to
/// the tractor, lashing rings.
pub(super) fn low_deck(b: &mut B, rx: f32, cr: f32, deck: f32, hw: f32) {
    let Some(d) = b.near else { return };
    let v = Vec3::new;
    let m = &mut b.body;
    let c = part([0.055, 0.060, 0.070], kind::PAINT, 1.0);
    let (x0, x1) = (rx + 0.02, cr - 0.68);
    puff(m, v((x0 + x1) * 0.5, deck + 0.075, 0.0), ID, v((x1 - x0) * 0.5, 0.045, hw), 0.012, 1, part([0.17, 0.175, 0.18], kind::ALLOY, 1.0));
    for s in [-1.0f32, 1.0] {
        puff(m, v((x0 + x1) * 0.5, deck + 0.02, s * (hw - 0.02)), ID, v((x1 - x0) * 0.5, 0.105, 0.035), 0.012, 1, c);
        puff(m, v(cr - 0.42, deck + 0.24, s * 0.44), ID, v(0.40, 0.16, 0.09), 0.02, 1, c);
        if d.close() {
            for x in lines(x0 + 0.4, x1 - 0.4, 1.1) {
                let ring: Vec<(Vec3, f32)> = (0..=10).map(|i| i as f32 / 10.0 * TAU).map(|t| (v(x + 0.045 * t.cos(), deck + 0.02 + 0.045 * t.sin(), s * (hw + 0.022)), 0.008)).collect();
                hose(m, &ring, 5, false, steel(1.0));
            }
        }
    }
    puff(m, v(cr - 0.42, deck + 0.42, 0.0), ID, v(0.36, 0.035, hw * 0.78), 0.012, 1, c);
}
