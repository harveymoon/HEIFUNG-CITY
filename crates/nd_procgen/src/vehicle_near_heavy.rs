//! [r45-cars] What stands behind a truck's cab, near and up close: the frame
//! with its axles, tank, battery box and guards, the fenders, the bar and
//! the plate at the back ([`chassis`]); a box body with aluminum edges and
//! its doors ([`box_body`]); a tanker's barrel ([`tank`]); a flat deck
//! ([`deck`]); the lamps of everything that is not coachwork ([`lamp`]). The
//! cab is [`super::cab`]'s.
//!
//! All of it is drawn only into the near levels (`b.near` is set), in the
//! vehicle's frame (+x forward, +y up, +z the right side).

use super::cab::{notched, rect, tail_lamp, Box5, Lines, Out, Shell};
use super::face::{bowl, cover, plate, rail, tube, walls};
use super::near::*;
use super::skin::*;
use super::*;
use glam::Quat;
use std::f32::consts::{PI, TAU};

/// A frame's black paint.
fn black(ao: f32) -> [f32; 4] {
    part([0.022, 0.022, 0.024], kind::ROUGH, ao)
}

/// A drawing in `(z, y)` on an upright board across the vehicle at `x`,
/// seen from behind (`dir` -1) or from ahead (1).
pub(super) fn on_board(x: f32, dir: f32, draw: impl FnOnce(&Sheet)) {
    let d = move |p: Vec3| (p.x - x) * dir;
    let skin = Skin { d: &d };
    let sheet = Sheet::new(&skin, move |q| (Vec3::new(x + dir, q.y, q.x), Vec3::X * -dir), lines(-1.4, 1.4, 1.4), flat_rows(lines(0.0, 4.0, 2.0)));
    draw(&sheet);
}

/// A lamp on a flat back or front: `w` by `h` around `(y, z)` at `x`,
/// looking along `dir`.
#[allow(clippy::too_many_arguments)]
pub(super) fn lamp(b: &mut B, x: f32, y: f32, z: f32, w: f32, h: f32, dir: f32, col: [f32; 3]) {
    let Some(d) = b.near else { return };
    let (close, seg) = (d.close(), if d.close() { 0.09 } else { 0.4 });
    let mut o = Out::default();
    let ring = rect((z - w * 0.5, z + w * 0.5), (y - h * 0.5, y + h * 0.5), (h * 0.3).min(0.02));
    let x = x + dir * 0.012;
    if col == AMBER || h.max(w) < 0.13 {
        // A marker lamp: a lit lens on a rubber foot.
        puff(&mut o.body, Vec3::new(x - dir * 0.012, y, z), Quat::IDENTITY, Vec3::new(0.014, h * 0.5 + 0.010, w * 0.5 + 0.010), 0.008, 1, plastic(0.9));
        puff(&mut o.lights, Vec3::new(x, y, z), Quat::IDENTITY, Vec3::new(0.012, h * 0.5, w * 0.5), 0.008, 1, c4(col));
        o.once(b);
        return;
    }
    // The box it sits in, open to the front.
    let deep = 0.050;
    let t = 0.010;
    let rim = plastic(0.85);
    if close {
        for s in [-1.0f32, 1.0] {
            puff(&mut o.body, Vec3::new(x - dir * deep * 0.5, y + s * (h * 0.5 + t * 0.4), z), Quat::IDENTITY, Vec3::new(deep * 0.5 + 0.004, t, w * 0.5 + t), 0.005, 1, rim);
            puff(&mut o.body, Vec3::new(x - dir * deep * 0.5, y, z + s * (w * 0.5 + t * 0.4)), Quat::IDENTITY, Vec3::new(deep * 0.5 + 0.004, h * 0.5 + t, t), 0.005, 1, rim);
        }
    } else {
        puff(&mut o.body, Vec3::new(x - dir * 0.032, y, z), Quat::IDENTITY, Vec3::new(0.030, h * 0.5 + 0.012, w * 0.5 + 0.012), 0.010, 1, rim);
    }
    on_board(x, dir, |sheet| {
        if col == TAIL && w < 1.0 {
            tail_lamp(close, seg, sheet, &mut o, &ring);
            return;
        }
        let ring = dense(&ring, seg);
        if !close {
            sheet.panel(&mut o.lights, &ring, c4(col), 0.002, None, false);
            return;
        }
        // A bar of light across the whole width, or a pair of bowls.
        let red = col == TAIL;
        let tray = if red { [0.10, 0.008, 0.008] } else { [0.030, 0.031, 0.034] };
        sheet.panel(&mut o.body, &ring, part(tray, kind::GLOSS_BLACK, 0.5), -deep, None, false);
        walls(sheet, &mut o.body, &ring, 0.005, deep, part(mul(tray, 0.8), kind::GLOSS_BLACK, 0.6));
        if w > h * 4.0 {
            tube(sheet, &mut o.lights, &(0..=8).map(|i| Vec2::new(z + (i as f32 / 8.0 - 0.5) * (w - 0.05), y)).collect::<Vec<_>>(), (h * 0.22).min(0.016), 0.022, col);
        } else {
            let n = if w > h * 1.7 { 2 } else { 1 };
            let r = (h * 0.40).min(w / n as f32 * 0.42);
            for i in 0..n {
                let zi = z + (i as f32 - (n - 1) as f32 * 0.5) * w * 0.46;
                bowl(&mut o.body, &mut o.lights, Vec3::new(x - dir * 0.030, y, zi), Vec3::X * dir, r, col);
            }
        }
        let c = if red { cover([0.26, 0.006, 0.006], 0.42) } else { cover([0.02, 0.022, 0.025], 0.05) };
        sheet.panel(&mut o.glass, &ring, c, -0.002, None, false);
    });
    o.once(b);
}

/// Half a fender over a wheel at `x`: a thin arch of dark plastic.
fn fender(m: &mut MeshData, x: f32, r: f32, hw: f32, close: bool) {
    let rr = r + 0.07;
    let n = if close { 14 } else { 6 };
    let at = |i: usize| lerp(PI * 0.05, PI * 0.95, i as f32 / n as f32);
    let p = |a: f32, z: f32, d: f32| Vec3::new(x + (rr + d) * a.cos(), r + (rr + d) * a.sin(), z);
    let (zo, zi) = (hw - 0.005, hw - 0.40);
    for i in 0..n {
        let (a, c) = (at(i), at(i + 1));
        let out = |a: f32| Vec3::new(a.cos(), a.sin(), 0.0);
        let q = plastic(0.8);
        strip4(m, [(p(a, zi, 0.0), out(a)), (p(c, zi, 0.0), out(c)), (p(c, zo, 0.0), out(c)), (p(a, zo, 0.0), out(a))], q);
        strip4(m, [(p(a, zi, -0.012), -out(a)), (p(c, zi, -0.012), -out(c)), (p(c, zo, -0.012), -out(c)), (p(a, zo, -0.012), -out(a))], plastic(0.35));
        // The lip.
        strip4(m, [(p(a, zo, 0.0), Vec3::Z), (p(c, zo, 0.0), Vec3::Z), (p(c, zo, -0.045), Vec3::Z), (p(a, zo, -0.045), Vec3::Z)], q);
    }
}

/// What a frame rides on in front.
pub(super) enum Ahead {
    /// Its own steered axle at this `x`.
    Axle(f32),
    /// A tractor, whose last axle is at this `x`: it is a trailer.
    Tractor(f32),
}

/// The running gear from `ahead` back to the axles `rears`, the wheels `r`
/// in radius: the frame, axles and springs, guard rails between the wheels,
/// fenders with flaps; under a truck the tank on the left, battery box and
/// air tanks on the right, under a trailer the legs it is set down on; with
/// `rear` (the back and the height of the lamps) the bar and the plate there.
pub(super) fn chassis(b: &mut B, ahead: Ahead, rears: &[f32], r: f32, hw: f32, rear: Option<(f32, f32)>) {
    let Some(d) = b.near else { return };
    let (fa, truck) = match ahead {
        Ahead::Axle(x) => (x, true),
        Ahead::Tractor(x) => (x, false),
    };
    if rears.is_empty() {
        return;
    }
    let close = d.close();
    let id = Quat::IDENTITY;
    let (last, first) = rears.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
    let back = rear.map_or(last - r - 0.35, |v| v.0 + 0.05);
    let mut m = MeshData::default();
    let mut one = MeshData::default();
    // ── the frame ──
    let (x1, fy) = (if truck { fa + r * 0.7 } else { fa - r - 0.25 }, 0.61);
    puff(&mut m, Vec3::new((back + x1) * 0.5, fy, 0.42), id, Vec3::new((x1 - back) * 0.5, 0.105, 0.032), 0.010, 1, black(0.45));
    if close {
        for x in lines(back + 0.10, x1 - 0.2, 1.15) {
            puff(&mut one, Vec3::new(x, fy, 0.0), id, Vec3::new(0.035, 0.075, 0.40), 0.010, 1, black(0.3));
        }
        if truck {
            hose(&mut one, &[(Vec3::new(first, r + 0.02, 0.0), 0.05), (Vec3::new(fa - 0.5, fy + 0.02, 0.0), 0.05)], 8, false, black(0.35));
        }
    }
    for (i, &x) in rears.iter().enumerate() {
        hose(&mut one, &[(Vec3::new(x, r, -hw + 0.36), 0.075), (Vec3::new(x, r, -0.18), 0.070), (Vec3::new(x, r, 0.18), 0.070), (Vec3::new(x, r, hw - 0.36), 0.075)], if close { 10 } else { 5 }, false, black(0.4));
        if close {
            // The gears in the middle of a driven axle, its springs.
            if truck && (i + 1 == rears.len() || rears.len() < 3) {
                puff(&mut one, Vec3::new(x + 0.03, r + 0.01, 0.0), id, Vec3::new(0.19, 0.18, 0.16), 0.13, 2, black(0.4));
            }
            puff(&mut m, Vec3::new(x, r + 0.105, 0.46), id, Vec3::new(0.48, 0.022, 0.038), 0.008, 1, black(0.4));
            turned(&mut m, Vec3::new(x - 0.24, r + 0.06, 0.40), Vec3::Y, &[(0.0, 0.085, true), (0.05, 0.105, false), (0.10, 0.085, false), (0.15, 0.105, false), (0.20, 0.085, true)], 12, black(0.4));
        }
        // The inner tire of a doubled wheel.
        turned(&mut m, Vec3::new(x, r, hw - 0.62), Vec3::Z, &[(0.0, r * 0.6, false), (0.0, r - 0.02, false), (0.03, r - 0.006, false), (0.24, r - 0.006, false), (0.27, r - 0.02, false)], if close { 26 } else { 10 }, part([0.017, 0.017, 0.018], kind::TIRE, 0.35));
    }
    if truck {
        hose(&mut one, &[(Vec3::new(fa, r - 0.06, -hw + 0.34), 0.055), (Vec3::new(fa, r - 0.10, 0.0), 0.055), (Vec3::new(fa, r - 0.06, hw - 0.34), 0.055)], if close { 8 } else { 4 }, false, black(0.4));
    }
    // ── between the wheels ──
    let (g0, g1) = (first + r + 0.20, fa - r - if truck { 0.50 } else { 0.25 });
    // Where the guard rails end, on the right and on the left.
    let mut ends = [g1 - 0.35; 2];
    let fine = if close { 3 } else { 1 };
    if !truck {
        // The legs, drawn up, with their braces and the crank's shaft.
        let x = g1 - 0.15;
        puff(&mut m, Vec3::new(x, 0.70, 0.66), id, Vec3::new(0.062, 0.24, 0.062), 0.010, 1, steel(0.65));
        puff(&mut m, Vec3::new(x, 0.41, 0.66), id, Vec3::new(0.046, 0.12, 0.046), 0.008, 1, steel(0.9));
        puff(&mut m, Vec3::new(x, 0.285, 0.66), id, Vec3::new(0.13, 0.014, 0.11), 0.008, 1, steel(0.7));
        hose(&mut m, &[(Vec3::new(x - 0.04, 0.52, 0.66), 0.022), (Vec3::new(x - 0.42, 0.88, 0.52), 0.022)], 5, false, steel(0.6));
        hose(&mut one, &[(Vec3::new(x, 0.60, -0.62), 0.018), (Vec3::new(x, 0.60, hw - 0.30), 0.018)], 5, false, steel(0.6));
    }
    if truck && g1 - g0 > 0.7 {
        let tl = ((g1 - g0) * 0.55).clamp(0.6, 1.35);
        let tx = g1 - tl * 0.5;
        // The tank: brushed aluminum in two straps, its cap on the outside.
        let zt = -(hw - 0.32);
        puff(&mut one, Vec3::new(tx, 0.66, zt), id, Vec3::new(tl * 0.5, 0.27, 0.27), 0.10, fine, part([0.50, 0.505, 0.515], kind::ALLOY, 0.95));
        for k in [-0.30f32, 0.30] {
            puff(&mut one, Vec3::new(tx + k * tl, 0.66, zt), id, Vec3::new(0.030, 0.277, 0.277), 0.105, fine, black(0.8));
        }
        if close {
            turned(&mut one, Vec3::new(tx + tl * 0.40, 0.86, zt - 0.20), Vec3::new(0.0, 0.7, -0.7).normalize(), &[(0.0, 0.055, true), (0.075, 0.055, true), (0.080, 0.045, false), (0.080, 0.0, false)], 14, plastic(1.0));
        }
        // The battery box with its lid, two air tanks behind it.
        let xb = g1 - 0.34;
        puff(&mut one, Vec3::new(xb, 0.64, hw - 0.28), id, Vec3::new(0.32, 0.20, 0.23), 0.025, 1, plastic(0.9));
        puff(&mut one, Vec3::new(xb, 0.845, hw - 0.28), id, Vec3::new(0.335, 0.020, 0.245), 0.012, 1, plastic(1.0));
        let at = xb - 0.42;
        if at - g0 > 0.75 {
            for (y, z) in [(0.52, hw - 0.20), (0.79, hw - 0.24)] {
                turned(&mut one, Vec3::new(at - 0.62, y, z), Vec3::X, &[(0.0, 0.0, false), (0.012, 0.075, false), (0.045, 0.115, false), (0.575, 0.115, false), (0.608, 0.075, false), (0.62, 0.0, false)], if close { 16 } else { 7 }, black(0.85));
            }
        }
        ends = [if at - g0 > 0.75 { at - 0.66 } else { xb - 0.36 }, tx - tl * 0.5 - 0.04];
    }
    if g1 - g0 > 0.7 {
        // Guard rails from the rear wheels up to those.
        for (s, end) in [(1.0f32, ends[0]), (-1.0, ends[1])] {
            if end - g0 < 0.35 {
                continue;
            }
            for y in [0.50f32, 0.83] {
                puff(&mut one, Vec3::new((g0 + end) * 0.5, y, s * (hw - 0.018)), id, Vec3::new((end - g0) * 0.5, 0.050, 0.014), 0.010, 1, steel(1.0));
            }
            let posts = (((end - g0) / 1.3).ceil() as usize).max(1);
            for i in 0..=posts {
                let x = lerp(g0 + 0.06, end - 0.06, i as f32 / posts as f32);
                puff(&mut one, Vec3::new(x, 0.66, s * (hw - 0.055)), id, Vec3::new(0.022, 0.215, 0.022), 0.006, 1, steel(0.7));
            }
        }
        // Amber lamps along the side.
        let n = ((g1 - g0) / 1.9).round().max(1.0) as usize;
        for i in 0..n {
            let x = lerp(g0, g1, (i as f32 + 0.5) / n as f32);
            for s in [-1.0f32, 1.0] {
                puff(&mut b.lights, Vec3::new(x, 0.96, s * (hw + 0.004)), id, Vec3::new(0.045, 0.020, 0.010), 0.008, 1, c4(mul(AMBER, 0.6)));
            }
        }
    }
    // ── fenders and flaps ──
    for &x in rears {
        fender(&mut m, x, r, hw, close);
    }
    puff(&mut m, Vec3::new(last - r - 0.13, r * 0.78, hw - 0.20), id, Vec3::new(0.006, r * 0.52, 0.19), 0.004, 1, plastic(0.7));
    // ── the back ──
    if let Some((rx, lamp_y)) = rear {
        puff(&mut one, Vec3::new(rx + 0.03, 0.46, 0.0), id, Vec3::new(0.045, 0.060, hw - 0.06), 0.018, fine, steel(1.0));
        puff(&mut m, Vec3::new(rx + 0.09, 0.56, 0.42), id, Vec3::new(0.05, 0.12, 0.03), 0.010, 1, black(0.6));
        // Diagonal tape on the bar.
        if close {
            for i in 0..8 {
                let z = (i as f32 - 3.5) * hw * 0.24;
                on_board(rx - 0.015, -1.0, |s| rail(s, &mut one, &[Vec2::new(z - 0.03, 0.42), Vec2::new(z + 0.03, 0.50)], 0.075, -0.001, 0.0015, part([0.55, 0.02, 0.02], kind::GLOSS_BLACK, 1.0)));
            }
        }
        let look = look_hash(b.m);
        on_board(rx - 0.004, -1.0, |s| plate(s, &mut one, Vec2::new(0.0, lamp_y + 0.06), true, look));
    }
    both(&mut b.body, &m);
    b.body.append(&one);
}

/// What closes a box body behind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Doors {
    /// Two doors with lock rods.
    Swing,
    /// A shutter of slats.
    Roller,
}

impl Doors {
    /// Their sheet, on a box in color `col`.
    fn sheet(self, col: [f32; 3]) -> [f32; 4] {
        match self {
            Doors::Swing => part(col, kind::PAINT, 1.0),
            Doors::Roller => part(mix(col, [0.5, 0.5, 0.5], 0.35), kind::ALLOY, 0.95),
        }
    }
}

/// The doors behind a box body between two heights: half their width, their
/// lower and upper edge.
fn doorway((y0, top): (f32, f32), hw: f32) -> (f32, (f32, f32)) {
    (hw - 0.080, (y0 + 0.07, top - 0.17))
}

/// The colors a box body's edges and its roof come in. [r34-offroad] A
/// military truck's canvas is olive all over: bright steel read as a white box.
fn trimmings(m: &VehicleModel, col: [f32; 3]) -> ([f32; 4], [f32; 4]) {
    if m.livery == Livery::Military {
        (paint(mul(col, 0.8)), part(col, kind::FABRIC, 1.0))
    } else {
        (steel(1.0), paint(mix(col, [0.55, 0.55, 0.54], 0.7)))
    }
}

/// [r45-polish] A box body from afar: walls, rails, roof and doors in the
/// colors they have near.
fn far_box(b: &mut B, x: (f32, f32), y: (f32, f32), hw: f32, col: [f32; 3], sides: Walls, doors: Doors) {
    let ((x0, x1), (y0, top)) = (x, y);
    let (edge, roof) = trimmings(b.m, col);
    b.made_of(if sides == Walls::Curtain { kind::FABRIC } else { kind::PAINT }, |b| b.ext(&[(x0, y0), (x1, y0), (x1, top), (x0, top)], hw, col));
    let (mid, long) = ((x0 + x1) * 0.5, x1 - x0);
    for s in [-1.0f32, 1.0] {
        for (y, h) in [(top - 0.065, 0.085), (y0 + 0.070, 0.140)] {
            b.body.decal(Vec3::new(mid, y, s * (hw + 0.012)), Vec3::X, Vec3::Y, long, h, Vec3::Z * s, edge);
        }
    }
    b.body.decal(Vec3::new(mid, top + 0.012, 0.0), Vec3::X, Vec3::Z, long, hw * 2.0, Vec3::Y, roof);
    let (zd, d) = doorway(y, hw);
    b.back(x0, y, 0.0, hw * 2.0, edge);
    b.back(x0 - 0.006, d, 0.0, zd * 2.0, doors.sheet(col));
    if doors == Doors::Swing {
        b.back(x0 - 0.012, d, 0.0, 0.04, plastic(0.5));
    }
}

/// What its sides are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Walls {
    /// Smooth sheets with seams.
    Sheet,
    /// A tarpaulin curtain on straps.
    Curtain,
}

/// A box body from `x.0` (back) to `x.1` (front), `y.0` (floor) to `y.1`
/// (roof): its walls in aluminum edges, tape along the foot, marker lamps,
/// its doors.
pub(super) fn box_body(b: &mut B, x: (f32, f32), y: (f32, f32), hw: f32, col: [f32; 3], sides: Walls, doors: Doors) {
    let Some(d) = b.near else { return far_box(b, x, y, hw, col, sides, doors) };
    let close = d.close();
    let ((x0, x1), (y0, top)) = (x, y);
    let r = 0.030;
    let shell = Shell::boxed(x, y, hw, r);
    let l = Lines::of(&shell, close);
    let dist = |q: Vec3| shell.d(q);
    let skin = Skin { d: &dist };
    let bx = Box5::with_step(&shell, &l, &skin, close, 0.62);
    let paint = part(col, kind::PAINT, 1.0);
    let (edge, roof) = trimmings(b.m, col);
    let mut o = Out::default();
    let seg = 0.5;
    if sides == Walls::Sheet {
        bx.side.panel(&mut o.body, &dense(&l.side(y0, &[], false), seg), paint, 0.0, None, false);
    } else {
        curtain(&mut o.body, (x0 + r, x1 - r), (y0 + 0.10, top - r - 0.05), hw, col, close);
    }
    bx.top.panel(&mut o.body, &dense(&l.roof(), seg), roof, 0.0, None, false);
    bx.front.panel(&mut o.body, &dense(&l.end(y0, true), seg), paint, 0.0, None, false);
    bx.bends(&mut o.body, edge, edge, edge, false);
    // ── the edges' flanges on the side, seams between the sheets ──
    let line = |m: &mut MeshData, a: (f32, f32), z: (f32, f32), w: f32, hi: f32, c: [f32; 4]| rail(&bx.side, m, &[Vec2::new(a.0, a.1), Vec2::new((a.0 + z.0) * 0.5, (a.1 + z.1) * 0.5), Vec2::new(z.0, z.1)], w, -0.002, hi, c);
    line(&mut o.body, (x0 + r, top - r - 0.035), (x1 - r, top - r - 0.035), 0.085, 0.0035, edge);
    line(&mut o.body, (x0 + r, y0 + 0.070), (x1 - r, y0 + 0.070), 0.140, 0.0070, edge);
    for x in [x0 + r + 0.030, x1 - r - 0.030] {
        line(&mut o.body, (x, y0 + 0.14), (x, top - r - 0.07), 0.070, 0.0032, edge);
    }
    let n = if sides == Walls::Curtain { 0 } else { ((x1 - x0) / 1.22).round().max(2.0) as usize };
    for i in 1..n {
        let x = lerp(x0, x1, i as f32 / n as f32);
        line(&mut o.body, (x, y0 + 0.14), (x, top - r - 0.075), 0.050, 0.0022, paint);
    }
    if close {
        // Tape that shines in headlights, red and white by turns.
        let k = ((x1 - x0 - 0.3) / 0.31).floor() as usize;
        for i in 0..k {
            let x = x0 + 0.16 + i as f32 * 0.31;
            let c = if i % 2 == 0 { [0.55, 0.03, 0.025] } else { [0.66, 0.66, 0.65] };
            rail(&bx.side, &mut o.body, &[Vec2::new(x, y0 + 0.070), Vec2::new(x + 0.295, y0 + 0.070)], 0.052, 0.0065, 0.0082, part(c, kind::GLOSS_BLACK, 1.0));
        }
    }
    for x in [x0 + 0.20, x1 - 0.20] {
        puff(&mut o.lights, Vec3::new(x, top - 0.065, hw + 0.006), Quat::IDENTITY, Vec3::new(0.040, 0.017, 0.010), 0.007, 1, c4(mul(AMBER, 0.8)));
    }
    // ── the back ──
    let (zd, (d0, d1)) = doorway(y, hw);
    let end = l.end(y0, false);
    let mut door = rounded(&[pt(0.0, d0), pt(zd, d0), pt(zd, d1), pt(0.0, d1)], &[0.0, 0.015, 0.015, 0.0]);
    door.iter_mut().for_each(|p| p.hem = true);
    bx.back.panel(&mut o.body, &dense(&notched(&end, &[&door]), seg), edge, 0.0, None, false);
    match doors {
        Doors::Swing => {
            bx.back.panel(&mut o.body, &dense(&door, seg), paint, -0.004, close.then_some(Hem::CUT), false);
            // Rods with their guides, cams and handles; hinges.
            for z in [0.16, zd - 0.24] {
                let xr = x0 - 0.026;
                hose(&mut o.body, &[(Vec3::new(xr, d0 - 0.02, z), 0.013), (Vec3::new(xr, d1 + 0.05, z), 0.013)], if close { 8 } else { 4 }, true, edge);
                if close {
                    for t in [0.02f32, 0.30, 0.62, 0.98] {
                        puff(&mut o.body, Vec3::new(x0 - 0.016, lerp(d0, d1, t), z), Quat::IDENTITY, Vec3::new(0.018, 0.030, 0.045), 0.006, 1, edge);
                    }
                    let y = y0 + 0.55 + if z < 0.3 { 0.0 } else { 0.12 };
                    let s = if z < 0.3 { 1.0 } else { -1.0 };
                    hose(&mut o.body, &[(Vec3::new(xr - 0.004, y, z), 0.010), (Vec3::new(xr - 0.020, y - 0.01, z + s * 0.06), 0.010), (Vec3::new(xr - 0.016, y - 0.02, z + s * 0.34), 0.010)], 6, true, edge);
                    puff(&mut o.body, Vec3::new(x0 - 0.012, y - 0.02, z + s * 0.27), Quat::IDENTITY, Vec3::new(0.012, 0.030, 0.022), 0.005, 1, edge);
                }
            }
            for t in [0.08f32, 0.36, 0.64, 0.92] {
                puff(&mut o.body, Vec3::new(x0 - 0.010, lerp(d0, d1, t), zd - 0.02), Quat::IDENTITY, Vec3::new(0.014, 0.030, 0.070), 0.006, 1, edge);
            }
        }
        Doors::Roller => {
            let slat = doors.sheet(col);
            let n = ((d1 - d0) / if close { 0.105 } else { 0.42 }).round().max(3.0) as usize;
            for i in 0..n {
                let (a, c) = (lerp(d0, d1, i as f32 / n as f32), lerp(d0, d1, (i + 1) as f32 / n as f32));
                let ym = (a + c) * 0.5;
                rail(&bx.back, &mut o.body, &[Vec2::new(0.0, ym), Vec2::new(zd, ym)], c - a - 0.004, -0.030, -0.018, slat);
            }
            bx.back.panel(&mut o.body, &dense(&door, seg), black(0.4), -0.029, None, false);
            walls(&bx.back, &mut o.body, &dense(&door, seg), 0.004, 0.030, edge);
            // Its foot bar and the strap that pulls it down.
            puff(&mut o.body, Vec3::new(x0 + 0.004, d0 + 0.045, zd * 0.5), Quat::IDENTITY, Vec3::new(0.018, 0.045, zd * 0.5 - 0.004), 0.008, 1, edge);
            if close {
                hose(&mut o.body, &[(Vec3::new(x0 - 0.018, d0 + 0.05, 0.10), 0.010), (Vec3::new(x0 - 0.045, d0 + 0.05, 0.14), 0.010), (Vec3::new(x0 - 0.045, d0 + 0.05, 0.30), 0.010), (Vec3::new(x0 - 0.018, d0 + 0.05, 0.34), 0.010)], 6, true, black(1.0));
            }
        }
    }
    // Lamps in the header.
    for z in [0.0f32, 0.16, zd - 0.06] {
        let c = if z > 0.2 { AMBER } else { mul(TAIL, 0.8) };
        puff(&mut o.lights, Vec3::new(x0 - 0.004, top - 0.085, z), Quat::IDENTITY, Vec3::new(0.010, 0.016, 0.040), 0.007, 1, c4(c));
    }
    o.both(b);
}

/// A curtain between `x` and `y` at `hw`: canvas in soft folds, the straps
/// that hold it with their ratchets.
fn curtain(m: &mut MeshData, x: (f32, f32), y: (f32, f32), hw: f32, col: [f32; 3], close: bool) {
    let c = part(col, kind::FABRIC, 1.0);
    // Folds: two lengths of wave over each other, drawn tight at the foot.
    let wave = |v: f32, k: f32| k * (0.0075 * (v * 11.0).sin() + 0.0045 * (v * 27.0 + 1.3).sin());
    let xs = lines(x.0, x.1, if close { 0.055 } else { 0.6 });
    let ys = [(y.0, 0.35f32), (lerp(y.0, y.1, 0.12), 1.0), (lerp(y.0, y.1, 0.85), 1.0), (y.1, 0.2)];
    let rows: Vec<Vec<(Vec3, Vec3)>> = ys
        .iter()
        .map(|&(yy, k)| {
            xs.iter()
                .map(|&v| {
                    let d = (wave(v + 0.004, k) - wave(v - 0.004, k)) / 0.008;
                    (Vec3::new(v, yy, hw - 0.008 + wave(v, k)), Vec3::new(-d, 0.0, 1.0).normalize())
                })
                .collect()
        })
        .collect();
    grid(m, &rows, c);
    let strap = part([0.030, 0.030, 0.032], kind::FABRIC, 1.0);
    for v in lines(x.0 + 0.35, x.1 - 0.35, 0.70) {
        let z = hw + 0.007;
        strip4(m, [(Vec3::new(v - 0.022, y.0 - 0.02, z), Vec3::Z), (Vec3::new(v + 0.022, y.0 - 0.02, z), Vec3::Z), (Vec3::new(v + 0.022, y.0 + 0.55, z), Vec3::Z), (Vec3::new(v - 0.022, y.0 + 0.55, z), Vec3::Z)], strap);
        if close {
            puff(m, Vec3::new(v, y.0 + 0.13, z + 0.010), Quat::IDENTITY, Vec3::new(0.030, 0.060, 0.012), 0.006, 1, steel(1.0));
        }
    }
}

/// A tanker's barrel from `a` (front) to `z` (back), radius `r`: domed ends,
/// weld rings, the walkway with its hatches and rail, a ladder up the back,
/// the discharge pipe under it.
pub(super) fn tank(b: &mut B, a: Vec3, z: Vec3, r: f32, col: [f32; 3]) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let sides = if close { 48 } else { 18 };
    let id = Quat::IDENTITY;
    let len = a.x - z.x;
    let skin = part(col, kind::PAINT, 1.0);
    // Along the barrel: a dome, the shell, a dome.
    let mut prof: Vec<(f32, f32, bool)> = Vec::new();
    let nd = if close { 7 } else { 3 };
    for i in 0..=nd {
        let t = i as f32 / nd as f32 * PI * 0.5;
        prof.push((-0.20 * t.cos(), r * t.sin().max(0.0), false));
    }
    for i in (0..=nd).rev() {
        let t = i as f32 / nd as f32 * PI * 0.5;
        prof.push((len + 0.20 * t.cos(), r * t.sin().max(0.0), false));
    }
    turned(&mut b.body, z, Vec3::X, &prof, sides, skin);
    for t in lines(0.06, len - 0.06, 1.45) {
        turned(&mut b.body, z + Vec3::X * t, Vec3::X, &[(-0.030, r - 0.002, true), (-0.022, r + 0.014, false), (0.022, r + 0.014, false), (0.030, r - 0.002, true)], sides, part(mul(col, 0.9), kind::PAINT, 1.0));
    }
    // ── the walkway ──
    let y = a.y + r + 0.05;
    puff(&mut b.body, Vec3::new((a.x + z.x) * 0.5, y, 0.0), id, Vec3::new(len * 0.5 - 0.25, 0.016, 0.30), 0.006, 1, steel(1.0));
    if close {
        for x in lines(z.x + 0.35, a.x - 0.35, 0.12) {
            puff(&mut b.body, Vec3::new(x, y + 0.020, 0.0), id, Vec3::new(0.008, 0.006, 0.29), 0.003, 1, steel(1.0));
        }
    }
    let hatches = (len / 2.4).round().max(2.0) as usize;
    for i in 0..hatches {
        let x = lerp(z.x, a.x, (i as f32 + 0.5) / hatches as f32);
        turned(&mut b.body, Vec3::new(x, y, 0.0), Vec3::Y, &[(0.0, 0.25, true), (0.10, 0.25, true), (0.10, 0.27, true), (0.13, 0.27, true), (0.155, 0.20, false), (0.165, 0.0, false)], if close { 24 } else { 9 }, steel(1.0));
        if close {
            for k in 0..5 {
                let t = k as f32 / 5.0 * TAU;
                puff(&mut b.body, Vec3::new(x + 0.275 * t.cos(), y + 0.115, 0.275 * t.sin()), Quat::from_rotation_y(-t), Vec3::new(0.030, 0.022, 0.014), 0.006, 1, plastic(1.0));
            }
        }
    }
    // Rail on posts, the ladder behind.
    let round = if close { 8 } else { 4 };
    let ry = y + 0.30;
    let rail_c = part([0.62, 0.46, 0.03], kind::PAINT, 1.0);
    hose(&mut b.body, &[(Vec3::new(a.x - 0.3, y, 0.36), 0.016), (Vec3::new(a.x - 0.36, ry, 0.36), 0.016), (Vec3::new(z.x + 0.3, ry, 0.36), 0.016), (Vec3::new(z.x + 0.24, y, 0.36), 0.016)], round, false, rail_c);
    for x in lines(z.x + 1.2, a.x - 1.2, 1.3) {
        hose(&mut b.body, &[(Vec3::new(x, y, 0.36), 0.013), (Vec3::new(x, ry, 0.36), 0.013)], round, false, rail_c);
    }
    let lx = z.x - 0.30;
    for s in [-0.20f32, 0.20] {
        hose(&mut b.body, &[(Vec3::new(lx, z.y - r * 0.95, s), 0.016), (Vec3::new(lx, z.y + r * 0.9, s), 0.016), (Vec3::new(lx + 0.16, y + 0.10, s), 0.016), (Vec3::new(z.x + 0.35, y + 0.06, s), 0.016)], round, false, steel(1.0));
    }
    for i in 0..((r * 1.9 / 0.29) as usize) {
        let y = z.y - r * 0.85 + i as f32 * 0.29;
        hose(&mut b.body, &[(Vec3::new(lx, y, -0.2), 0.012), (Vec3::new(lx, y, 0.2), 0.012)], round, false, steel(1.0));
    }
    // ── the pipe under it ──
    let yp = z.y - r - 0.13;
    hose(&mut b.body, &[(Vec3::new(a.x - 0.6, yp, 0.10), 0.055), (Vec3::new(z.x + 0.5, yp, 0.10), 0.055), (Vec3::new(z.x + 0.05, yp - 0.04, 0.10), 0.055), (Vec3::new(z.x - 0.22, yp - 0.10, 0.10), 0.060)], round + 2, true, steel(0.8));
    puff(&mut b.body, Vec3::new(z.x + 0.20, yp + 0.02, 0.10), id, Vec3::new(0.055, 0.10, 0.09), 0.02, 1, part([0.45, 0.03, 0.02], kind::GLOSS_BLACK, 0.9));
}

/// A flat deck from `d0` to `d1` at height `deck`: planks, a steel edge with
/// stake pockets and lashing rings, the headboard's frame.
pub(super) fn deck(b: &mut B, d0: f32, d1: f32, deck: f32, hw: f32, col: [f32; 3]) {
    const WOOD: [f32; 3] = [0.17, 0.115, 0.070];
    let Some(d) = b.near else {
        // The planks run into one from afar.
        b.body.decal(Vec3::new((d0 + d1) * 0.5, deck + 0.012, 0.0), Vec3::X, Vec3::Z, d1 - d0 - 0.04, hw * 2.0 - 0.14, Vec3::Y, part(mul(WOOD, 0.92), kind::ROUGH, 1.0));
        return;
    };
    let id = Quat::IDENTITY;
    let frame = part(mul(col, 0.5), kind::PAINT, 1.0);
    // Planks, each its own brown.
    let n = if d.close() { 11 } else { 5 };
    let w = (hw * 2.0 - 0.14) / n as f32;
    for i in 0..n {
        let z = -hw + 0.07 + (i as f32 + 0.5) * w;
        let k = 0.75 + 0.35 * ((i * 7 + 3) % 5) as f32 / 4.0;
        puff(&mut b.body, Vec3::new((d0 + d1) * 0.5, deck + 0.004, z), id, Vec3::new((d1 - d0) * 0.5 - 0.02, 0.012, w * 0.5 - 0.004), 0.004, 1, part(mul(WOOD, k), kind::ROUGH, 1.0));
    }
    let mut m = MeshData::default();
    puff(&mut m, Vec3::new((d0 + d1) * 0.5, deck - 0.06, hw - 0.03), id, Vec3::new((d1 - d0) * 0.5, 0.085, 0.035), 0.012, 1, frame);
    if d.close() {
        for x in lines(d0 + 0.18, d1 - 0.18, 0.8) {
            puff(&mut m, Vec3::new(x, deck - 0.055, hw + 0.012), id, Vec3::new(0.050, 0.062, 0.018), 0.006, 1, frame);
            hose(&mut m, &[(Vec3::new(x + 0.34, deck - 0.02, hw + 0.004), 0.007), (Vec3::new(x + 0.37, deck - 0.085, hw + 0.012), 0.007), (Vec3::new(x + 0.43, deck - 0.085, hw + 0.012), 0.007), (Vec3::new(x + 0.46, deck - 0.02, hw + 0.004), 0.007)], 5, false, steel(1.0));
        }
    }
    // The headboard: posts and rails before the sheet.
    for z in [0.28, 0.74, hw - 0.04] {
        puff(&mut m, Vec3::new(d1 + 0.015, deck + 0.60, z), id, Vec3::new(0.030, 0.62, 0.032), 0.010, 1, frame);
    }
    both(&mut b.body, &m);
    puff(&mut b.body, Vec3::new(d1 + 0.03, deck + 1.20, 0.0), id, Vec3::new(0.050, 0.045, hw), 0.015, 1, frame);
}
