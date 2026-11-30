//! [r18-detail] The near model's detail for lorries, vans and buses.
//!
//! r17-cars gave the near lorries and buses only real wheels, mirrors, a
//! grille and plates over their extruded shells. Here they get the parts
//! that say what they are from a few metres away: on a cab the windscreen
//! pillars and rubber, door shut lines, handles, steps and grab rails, a
//! sun visor and roof marker lamps, a chunky bumper with fog lamps, wheel
//! arches over the front wheels; under it the chassis' side guards, fuel
//! tank, air tanks and battery box, mudguards and mud flaps, a rear
//! under-run bar and lamp clusters; on a box body corner posts, top and rub
//! rails, panel seams, rear doors with lock bars and hinges, side marker
//! lamps; on a tanker dished ends, a ladder, a hand rail and the valves;
//! on a flatbed stake pockets and a ribbed headboard; on a bus window
//! pillars, glass doors on the kerb side (+z, the right), wheel arches,
//! bumpers, a roof air-conditioning pod and the engine louvres.
//!
//! All of it is drawn only into the near model (`b.near` is set), in the
//! vehicle's frame (+x forward, +y up, +z the right side).

use super::near::{GRILLE, PLATE, UNDER};
use super::{B, AMBER, CHROME, GLASS, TAIL, TRIM};
use crate::color::{mul, rgba as c4};
use glam::Vec3;

/// Matte black rubber and plastic (the trim colour the paint tags as trim).
const RUBBER: [f32; 3] = TRIM;
/// Galvanised steel: rails, guards, lock bars.
const STEEL: [f32; 3] = [0.4, 0.4, 0.42];
/// Reversing lamps.
const WHITE_LAMP: [f32; 3] = [1.6, 1.6, 1.5];
/// Fog lamps.
const FOG: [f32; 3] = [1.4, 1.35, 1.1];

/// A lorry or van cab to dress: its front face at `fx`, its back at `cr`,
/// the sill (bottom of the doors) and roof heights, half its width, and
/// the windscreen from its bottom `(x, y)` to its top.
#[derive(Clone, Copy)]
pub(super) struct Cab {
    pub fx: f32,
    pub cr: f32,
    pub sill: f32,
    pub roof: f32,
    pub hw: f32,
    pub screen: ((f32, f32), (f32, f32)),
    /// The door's side window: middle x, middle y, width, height.
    pub window: (f32, f32, f32, f32),
}

/// A mudguard arc over a wheel at `x` (radius `r`) on both sides, its
/// outer edge at `|z| = hw`, `w` wide: a curved strip from behind the
/// wheel over the top to the front.
pub(super) fn arch(b: &mut B, x: f32, r: f32, hw: f32, w: f32, col: [f32; 3]) {
    let n = 7;
    let rr = r + 0.09;
    for s in [-1.0f32, 1.0] {
        let (zo, zi) = (s * (hw + 0.03), s * (hw - w));
        for k in 0..n {
            let a0 = std::f32::consts::PI * (0.08 + 0.84 * k as f32 / n as f32);
            let a1 = std::f32::consts::PI * (0.08 + 0.84 * (k + 1) as f32 / n as f32);
            let p = |a: f32, z: f32| Vec3::new(x + rr * a.cos(), r + rr * a.sin(), z);
            let mid = (a0 + a1) * 0.5;
            let out = Vec3::new(mid.cos(), mid.sin(), 0.0);
            b.body.quad_facing([p(a0, zi), p(a1, zi), p(a1, zo), p(a0, zo)], out, c4(col));
            // The outer lip, a thin band facing out sideways.
            let lip = Vec3::Z * s;
            let q = |a: f32, d: f32| Vec3::new(x + (rr - d) * a.cos(), r + (rr - d) * a.sin(), zo);
            b.body.quad_facing([q(a0, 0.0), q(a1, 0.0), q(a1, 0.08), q(a0, 0.08)], lip, c4(col));
        }
    }
}

/// The cab's dressing (see the module notes).
pub(super) fn cab(b: &mut B, c: Cab, col: [f32; 3]) {
    let Cab { fx, cr, sill, roof, hw, screen, window } = c;
    let ((sx0, sy0), (sx1, sy1)) = screen;
    // Windscreen pillars and the rubber round the glass.
    for s in [-1.0f32, 1.0] {
        let z = s * (hw - 0.07);
        b.body.beam(Vec3::new(sx0 + 0.02, sy0, z), Vec3::new(sx1 + 0.02, sy1, z), 0.1, c4(col));
    }
    b.body.beam(Vec3::new(sx0 + 0.03, sy0 + 0.02, -hw + 0.12), Vec3::new(sx0 + 0.03, sy0 + 0.02, hw - 0.12), 0.05, c4(RUBBER));
    b.body.beam(Vec3::new(sx1 + 0.03, sy1 - 0.02, -hw + 0.12), Vec3::new(sx1 + 0.03, sy1 - 0.02, hw - 0.12), 0.05, c4(RUBBER));
    // Wipers parked at the bottom of the screen.
    for z in [-hw * 0.45, hw * 0.15] {
        b.body.beam(Vec3::new(sx0 + 0.05, sy0 + 0.05, z), Vec3::new(sx0 + 0.04 + (sx1 - sx0) * 0.05, sy0 + 0.07, z + hw * 0.5), 0.025, c4(RUBBER));
    }
    // A sun visor over the screen and marker lamps on the roof's front.
    b.bx((sx1 + 0.05, sy1 + 0.04, 0.0), (0.14, 0.05, hw * 1.9), RUBBER);
    for z in [-hw * 0.6, -hw * 0.2, hw * 0.2, hw * 0.6] {
        b.lights.boxed(Vec3::new(sx1 - 0.05, roof + 0.04, z), Vec3::new(0.08, 0.06, 0.14), 0.0, c4(AMBER));
    }
    // The door: shut lines, the window's rubber, a handle; steps below
    // and a grab rail behind it.
    let (wx, wy, ww, wh) = window;
    let (d0, d1) = (wx - ww * 0.5 - 0.12, (wx + ww * 0.5 + 0.08).min(fx - 0.1));
    for s in [-1.0f32, 1.0] {
        let z = s * (hw + 0.004);
        let face = Vec3::Z * s;
        let line = |b: &mut B, x: f32, y0: f32, y1: f32| b.body.decal(Vec3::new(x, (y0 + y1) * 0.5, z), Vec3::X, Vec3::Y, 0.022, y1 - y0, face, c4(mul(col, 0.35)));
        line(b, d0, sill + 0.05, wy + wh * 0.5 + 0.06);
        line(b, d1, sill + 0.05, wy + wh * 0.5 + 0.06);
        b.body.decal(Vec3::new((d0 + d1) * 0.5, sill + 0.06, z), Vec3::X, Vec3::Y, d1 - d0, 0.022, face, c4(mul(col, 0.35)));
        b.body.decal(Vec3::new(wx, wy, s * (hw + 0.002)), Vec3::X, Vec3::Y, ww + 0.07, wh + 0.07, face, c4(RUBBER));
        b.body.decal(Vec3::new(wx, wy, s * (hw + 0.006)), Vec3::X, Vec3::Y, ww, wh, face, c4(GLASS));
        b.body.boxed(Vec3::new(d0 + 0.18, wy - wh * 0.5 - 0.18, s * (hw + 0.02)), Vec3::new(0.2, 0.05, 0.04), 0.0, c4(CHROME));
        for (k, y) in [(0, sill - 0.12), (1, sill - 0.42)] {
            if y < 0.3 {
                continue;
            }
            b.body.boxed(Vec3::new((d0 + d1) * 0.5, y, s * (hw - 0.1 - k as f32 * 0.05)), Vec3::new((d1 - d0) * 0.8, 0.05, 0.28), 0.0, c4(STEEL));
        }
        b.body.beam(Vec3::new(d0 - 0.07, sill + 0.1, s * (hw + 0.04)), Vec3::new(d0 - 0.07, wy + wh * 0.4, s * (hw + 0.04)), 0.035, c4(CHROME));
    }
    // A chunky bumper with fog lamps and a step in it, a tow eye.
    let by = (sill * 0.5).max(0.42);
    b.bx((fx + 0.02, by, 0.0), (0.16, 0.3, hw * 2.0 - 0.04), RUBBER);
    for s in [-1.0f32, 1.0] {
        b.lamp(fx + 0.09, by, s * (hw - 0.3), 0.18, 0.1, 1.0, FOG);
    }
    b.body.decal(Vec3::new(fx + 0.105, by + 0.05, 0.0), Vec3::Z, Vec3::Y, 0.5, 0.11, Vec3::X, c4(PLATE));
    // Air horns on the roof behind the visor.
    for z in [-0.15f32, 0.15] {
        b.body.tube_capped(Vec3::new(cr + 0.5, roof + 0.08, z), Vec3::new(cr + 1.0, roof + 0.08, z), 0.05, 6, true, true, c4(CHROME));
    }
}

/// The running gear's dressing under a lorry from its front axle `fa`
/// back: side guards between the axles, a fuel tank on the left and air
/// tanks and a battery box on the right, mudguards and flaps over the
/// rear axles, the rear under-run bar and lamp clusters at `rx`.
pub(super) fn chassis(b: &mut B, fa: f32, rears: &[f32], r: f32, hw: f32, rear: Option<(f32, f32)>) {
    let Some(&first_rear) = rears.iter().max_by(|a, b| a.total_cmp(b)) else { return };
    let (g0, g1) = (first_rear + r + 0.2, fa - r - 0.2);
    if g1 - g0 > 0.6 {
        // Fuel tank (left, -z) and air tanks / battery box (right).
        let tl = (g1 - g0 - 0.3).min(1.4);
        let tx = g1 - 0.15 - tl * 0.5;
        b.body.tube_capped(Vec3::new(tx - tl * 0.5, 0.75, -hw + 0.28), Vec3::new(tx + tl * 0.5, 0.75, -hw + 0.28), 0.26, 12, true, true, c4([0.62, 0.63, 0.66]));
        for k in [-1.0f32, 1.0] {
            b.body.beam(Vec3::new(tx + k * tl * 0.3, 1.03, -hw + 0.28), Vec3::new(tx + k * tl * 0.3, 0.47, -hw + 0.28), 0.04, c4(RUBBER));
        }
        b.body.tube_capped(Vec3::new(tx - tl * 0.5, 0.62, hw - 0.3), Vec3::new(tx + tl * 0.5, 0.62, hw - 0.3), 0.15, 10, true, true, c4(UNDER));
        b.bx((tx, 0.86, hw - 0.28), (0.6, 0.36, 0.42), RUBBER);
        // Side guards: two rails on posts, behind and ahead of the tanks.
        for s in [-1.0f32, 1.0] {
            for y in [0.45f32, 0.78] {
                b.body.boxed(Vec3::new((g0 + g1) * 0.5, y, s * (hw - 0.03)), Vec3::new(g1 - g0, 0.09, 0.03), 0.0, c4(STEEL));
            }
            for x in [g0 + 0.05, g1 - 0.05] {
                b.body.boxed(Vec3::new(x, 0.62, s * (hw - 0.1)), Vec3::new(0.05, 0.42, 0.14), 0.0, c4(STEEL));
            }
            // Amber side markers along the guard.
            let n = ((g1 - g0) / 1.6).ceil().max(1.0) as usize;
            for i in 0..n {
                let x = g0 + (g1 - g0) * (i as f32 + 0.5) / n as f32;
                b.lights.decal(Vec3::new(x, 0.95, s * (hw + 0.01)), Vec3::X, Vec3::Y, 0.09, 0.05, Vec3::Z * s, c4(AMBER));
            }
        }
    }
    // Mudguards over the rear axles (one flat wing per side over the
    // group) and flaps behind the last.
    let (lo, hi) = rears.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
    for s in [-1.0f32, 1.0] {
        b.body.boxed(Vec3::new((lo + hi) * 0.5, 2.0 * r + 0.1, s * (hw - 0.17)), Vec3::new(hi - lo + 2.0 * r + 0.25, 0.04, 0.38), 0.0, c4(RUBBER));
        b.body.boxed(Vec3::new(lo - r - 0.12, r * 0.75, s * (hw - 0.17)), Vec3::new(0.02, r * 1.3, 0.4), 0.0, c4(RUBBER));
    }
    // The rear under-run bar and the lamp clusters (stop, indicator,
    // reversing) on it, the number plate between.
    let Some((rx, lamp_y)) = rear else { return };
    b.bx((rx - 0.04, 0.5, 0.0), (0.12, 0.12, hw * 1.9), STEEL);
    for s in [-1.0f32, 1.0] {
        let z = s * (hw - 0.3);
        b.bx((rx - 0.05, lamp_y, z), (0.1, 0.16, 0.5), RUBBER);
        b.lights.decal(Vec3::new(rx - 0.106, lamp_y, z + s * 0.14), Vec3::Z, Vec3::Y, 0.14, 0.11, -Vec3::X, c4(TAIL));
        b.lights.decal(Vec3::new(rx - 0.106, lamp_y, z), Vec3::Z, Vec3::Y, 0.12, 0.11, -Vec3::X, c4(AMBER));
        b.lights.decal(Vec3::new(rx - 0.106, lamp_y, z - s * 0.14), Vec3::Z, Vec3::Y, 0.1, 0.11, -Vec3::X, c4(WHITE_LAMP));
    }
    b.body.decal(Vec3::new(rx - 0.1, lamp_y, 0.0), Vec3::Z, Vec3::Y, 0.5, 0.12, -Vec3::X, c4(PLATE));
}

/// A box body from `x0` (back) to `x1` (front), floor `y0`, roof `top`:
/// corner posts, top and rub rails, panel seams, rear doors with four
/// lock bars, hinges and a header, marker lamps.
pub(super) fn box_body(b: &mut B, x0: f32, x1: f32, y0: f32, top: f32, hw: f32, col: [f32; 3]) {
    let post = mul(col, 0.7);
    for x in [x0 + 0.04, x1 - 0.04] {
        for s in [-1.0f32, 1.0] {
            b.body.boxed(Vec3::new(x, (y0 + top) * 0.5, s * (hw - 0.03)), Vec3::new(0.1, top - y0, 0.1), 0.0, c4(post));
        }
    }
    for s in [-1.0f32, 1.0] {
        let z = s * (hw + 0.005);
        b.body.boxed(Vec3::new((x0 + x1) * 0.5, top - 0.06, z), Vec3::new(x1 - x0, 0.12, 0.04), 0.0, c4(post));
        b.body.boxed(Vec3::new((x0 + x1) * 0.5, y0 + 0.12, z), Vec3::new(x1 - x0, 0.16, 0.05), 0.0, c4(STEEL));
        // Panel seams.
        let n = ((x1 - x0) / 1.25).round().max(2.0) as usize;
        for i in 1..n {
            let x = x0 + (x1 - x0) * i as f32 / n as f32;
            b.body.decal(Vec3::new(x, (y0 + top) * 0.5, s * (hw + 0.008)), Vec3::X, Vec3::Y, 0.03, top - y0 - 0.3, Vec3::Z * s, c4(mul(col, 0.82)));
        }
        // Marker lamps high at the corners.
        b.lights.decal(Vec3::new(x0 + 0.2, top - 0.2, s * (hw + 0.01)), Vec3::X, Vec3::Y, 0.08, 0.06, Vec3::Z * s, c4(AMBER));
        b.lights.decal(Vec3::new(x1 - 0.2, top - 0.2, s * (hw + 0.01)), Vec3::X, Vec3::Y, 0.08, 0.06, Vec3::Z * s, c4(AMBER));
    }
    // The rear doors: the split, lock bars with their keepers and handles,
    // the hinges, the header.
    let back = x0 - 0.012;
    let face = -Vec3::X;
    b.body.decal(Vec3::new(back, (y0 + top) * 0.5, 0.0), Vec3::Z, Vec3::Y, 0.03, top - y0 - 0.25, face, c4(mul(col, 0.4)));
    b.bx((x0 - 0.02, top - 0.1, 0.0), (0.06, 0.18, hw * 2.0), post);
    for z in [-hw * 0.62, -hw * 0.14, hw * 0.14, hw * 0.62] {
        b.body.beam(Vec3::new(x0 - 0.05, y0 + 0.2, z), Vec3::new(x0 - 0.05, top - 0.25, z), 0.035, c4(STEEL));
        for y in [y0 + 0.25, top - 0.3] {
            b.body.boxed(Vec3::new(x0 - 0.04, y, z), Vec3::new(0.05, 0.07, 0.08), 0.0, c4(STEEL));
        }
        b.body.boxed(Vec3::new(x0 - 0.09, y0 + (top - y0) * 0.4, z + 0.06), Vec3::new(0.04, 0.03, 0.14), 0.0, c4(STEEL));
    }
    for s in [-1.0f32, 1.0] {
        for t in [0.15f32, 0.5, 0.85] {
            b.body.boxed(Vec3::new(x0 - 0.03, y0 + (top - y0) * t, s * (hw - 0.04)), Vec3::new(0.06, 0.1, 0.1), 0.0, c4(STEEL));
        }
    }
}

/// A tanker's barrel from `a` (front) to `z` (back), radius `r`: dished
/// ends, a ladder at the back, a hand rail on posts along the top and the
/// valves underneath at the back.
pub(super) fn tank(b: &mut B, a: Vec3, z: Vec3, r: f32, col: [f32; 3]) {
    for (p, d) in [(a, 1.0f32), (z, -1.0)] {
        b.body.tube_capped(p, p + Vec3::X * d * 0.12, r * 0.92, 14, false, true, c4(mul(col, 0.92)));
    }
    // Rings round the barrel.
    for t in [0.25f32, 0.5, 0.75] {
        let p = a.lerp(z, t);
        b.body.tube_capped(p - Vec3::X * 0.04, p + Vec3::X * 0.04, r + 0.025, 14, false, false, c4(mul(col, 0.8)));
    }
    // The ladder up the back.
    let lx = z.x - 0.2;
    for s in [-1.0f32, 1.0] {
        b.body.beam(Vec3::new(lx, z.y - r * 0.9, s * 0.2), Vec3::new(lx + 0.05, z.y + r + 0.05, s * 0.2), 0.035, c4(STEEL));
    }
    let rungs = ((r * 2.0) / 0.3) as usize;
    for i in 0..rungs {
        let y = z.y - r * 0.8 + i as f32 * 0.3;
        b.body.beam(Vec3::new(lx, y, -0.2), Vec3::new(lx, y, 0.2), 0.03, c4(STEEL));
    }
    // The hand rail on posts.
    let ry = a.y + r + 0.15;
    b.body.beam(Vec3::new(a.x - 0.3, ry, 0.35), Vec3::new(z.x + 0.3, ry, 0.35), 0.03, c4(AMBER));
    let posts = ((a.x - z.x) / 1.4) as usize + 1;
    for i in 0..=posts {
        let x = z.x + 0.3 + (a.x - z.x - 0.6) * i as f32 / posts as f32;
        b.body.beam(Vec3::new(x, a.y + r * 0.95, 0.35), Vec3::new(x, ry, 0.35), 0.03, c4(AMBER));
    }
    // Valves and the discharge pipe at the back, under the barrel.
    b.body.tube_capped(Vec3::new(z.x + 0.6, z.y - r - 0.15, 0.0), Vec3::new(z.x - 0.15, z.y - r - 0.15, 0.0), 0.08, 8, true, true, c4(STEEL));
    b.bx((z.x + 0.1, z.y - r - 0.15, 0.0), (0.12, 0.18, 0.18), RUBBER);
}

/// A flatbed's deck from `d0` to `d1` at `deck`: stake pockets down the
/// sides and the headboard's ribs at the front.
pub(super) fn deck(b: &mut B, d0: f32, d1: f32, deck: f32, hw: f32, col: [f32; 3]) {
    let n = ((d1 - d0) / 0.8) as usize;
    for i in 0..=n {
        let x = d0 + 0.1 + (d1 - d0 - 0.2) * i as f32 / n.max(1) as f32;
        for s in [-1.0f32, 1.0] {
            b.body.boxed(Vec3::new(x, deck - 0.12, s * (hw + 0.01)), Vec3::new(0.1, 0.16, 0.04), 0.0, c4(mul(col, 0.45)));
        }
    }
    for k in 0..4 {
        let z = -hw * 0.75 + k as f32 * hw * 0.5;
        b.body.boxed(Vec3::new(d1 + 0.12, deck + 0.6, z), Vec3::new(0.06, 1.2, 0.06), 0.0, c4(mul(col, 0.5)));
    }
    b.body.boxed(Vec3::new(d1 + 0.12, deck + 1.2, 0.0), Vec3::new(0.08, 0.08, hw * 2.0), 0.0, c4(mul(col, 0.5)));
}

/// A bubble bus section from `rx` to `fx`: window pillars in the glass
/// band, glass doors on the right, arches over the wheels at `axles`,
/// bumpers at the rounded ends, the roof pod and the engine louvres.
pub(super) fn bus(b: &mut B, fx: f32, rx: f32, hw: f32, axles: &[f32], r: f32, front: bool, back: bool, col: [f32; 3]) {
    // Window pillars down the glass band (1.2..2.55), skipping the doors.
    // [sc-vehicles] The front door ahead of the front axle (in the 2.8 m
    // overhang, as on every low-floor bus) and one between the axles; an
    // artic's trailer has its door just behind the joint.
    let doors: Vec<f32> = if front { vec![fx - 1.35, (fx + rx) * 0.5 - 0.6] } else { vec![fx - 1.4] };
    let n = ((fx - rx - 1.2) / 1.15) as usize;
    for i in 0..=n {
        let x = rx + 0.6 + (fx - rx - 1.2) * i as f32 / n.max(1) as f32;
        for s in [-1.0f32, 1.0] {
            if s > 0.0 && doors.iter().any(|d| (x - d).abs() < 0.8) {
                continue;
            }
            b.body.decal(Vec3::new(x, 1.88, s * (hw + 0.022)), Vec3::X, Vec3::Y, 0.09, 1.38, Vec3::Z * s, c4(mul(col, 0.25)));
        }
    }
    for &d in &doors {
        // A pair of glass doors: dark frames, a lit edge.
        // [sc-cross] A low-floor bus's entrance floor is 320-360 mm over
        // the road with no step (UNECE R107 Annex 8 practice for Class I,
        // e.g. Citaro 320 mm, Lion's City 340 mm), so the doors open from
        // 0.34 m: they used to start at 0.55 m over a step at 0.42 m.
        let z = hw + 0.024;
        b.body.decal(Vec3::new(d, 1.445, z), Vec3::X, Vec3::Y, 1.3, 2.21, Vec3::Z, c4(RUBBER));
        for k in [-1.0f32, 1.0] {
            b.body.decal(Vec3::new(d + k * 0.32, 1.47, z + 0.004), Vec3::X, Vec3::Y, 0.52, 1.99, Vec3::Z, c4(GLASS));
        }
        b.lights.decal(Vec3::new(d, 2.6, z + 0.006), Vec3::X, Vec3::Y, 1.25, 0.04, Vec3::Z, c4([0.4, 1.4, 0.6]));
    }
    // Arches over the wheels on the skirt.
    for &x in axles {
        arch(b, x, r, hw + 0.01, 0.06, RUBBER);
    }
    if front {
        b.bx((fx - 0.02, 0.5, 0.0), (0.2, 0.28, hw * 1.8), RUBBER);
        b.body.decal(Vec3::new(fx + 0.085, 0.52, 0.0), Vec3::Z, Vec3::Y, 0.5, 0.11, Vec3::X, c4(PLATE));
        // Bus mirrors on arms out over the front corners.
        for s in [-1.0f32, 1.0] {
            let base = Vec3::new(fx - 0.7, 2.75, s * (hw - 0.05));
            let tip = Vec3::new(fx + 0.15, 2.55, s * (hw + 0.25));
            b.body.beam(base, tip, 0.04, c4(RUBBER));
            b.body.boxed(tip - Vec3::Y * 0.25, Vec3::new(0.08, 0.45, 0.22), 0.0, c4(RUBBER));
        }
    }
    if back {
        b.bx((rx + 0.02, 0.5, 0.0), (0.2, 0.28, hw * 1.8), RUBBER);
        // Engine louvres on the back.
        for i in 0..5 {
            b.body.decal(Vec3::new(rx - 0.02, 1.0 + i as f32 * 0.12, 0.0), Vec3::Z, Vec3::Y, hw * 1.2, 0.05, -Vec3::X, c4(GRILLE));
        }
    }
    // The roof pod: air conditioning with its fan grilles.
    let px = (fx + rx) * 0.5;
    b.bx((px, 3.3, 0.0), (2.2, 0.22, hw * 1.2), mul(col, 0.9));
    for k in [-0.5f32, 0.5] {
        b.body.decal(Vec3::new(px + k, 3.412, 0.0), Vec3::X, -Vec3::Z, 0.6, 0.6, Vec3::Y, c4(GRILLE));
    }
}
