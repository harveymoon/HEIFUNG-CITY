//! [r45-cars] What working trucks carry behind the cab, near and up close:
//! the garbage truck's packer with its hopper, the tipper's bed and its heap, the
//! tow truck's deck, boom and hook, the drinks truck's bays, the cap
//! over a tractor's cab. Drawn with the cabs' tools ([`super::cab`]).

use super::cab::{half_rect, notched, Box5, Lines, Out, Shell};
use super::face::{inset, rail, walls};
use super::near::*;
use super::skin::*;
use super::*;
use glam::Quat;
use std::f32::consts::FRAC_PI_2;

/// What moves on a working truck is this yellow.
pub(super) const YELLOW: [f32; 3] = [0.72, 0.42, 0.02];
/// A tow truck's deck, plated.
pub(super) const TOW_DECK: [f32; 3] = [0.24, 0.245, 0.25];
/// Between which heights a garbage truck's hopper is open.
pub(super) const MOUTH: (f32, f32) = (0.98, 1.98);

/// The bottom of the hopper: worn steel in the dark.
pub(super) fn trough() -> [f32; 4] {
    part([0.10, 0.095, 0.085], kind::ROUGH, 0.16)
}

fn flat(v: f32) -> Curve {
    Curve::new(&[(0.0, v), (9.0, v)])
}

/// Draws a shell's faces with `f` on its five sheets.
fn on(s: &Shell, close: bool, step: f32, f: impl FnOnce(&Box5)) {
    let l = Lines::of(s, close);
    let dist = |q: Vec3| s.d(q);
    let skin = Skin { d: &dist };
    let bx = Box5::with_step(s, &l, &skin, close, step);
    f(&bx);
}

/// The wind deflector over a tractor's cab from `x.0` to `x.1`, `y.0` to
/// `y.1`.
pub(super) fn fairing(b: &mut B, x: (f32, f32), y: (f32, f32), hw: f32, col: [f32; 3]) {
    let Some(d) = b.near else { return };
    let long = x.1 - x.0;
    let s = Shell {
        nose: Curve::new(&[(y.0, x.1), (lerp(y.0, y.1, 0.25), x.1 - long * 0.16), (y.1, x.1 - long * 0.72)]),
        tail: Curve::new(&[(y.0, x.0), (y.1, x.0 + 0.02)]),
        wide: Curve::new(&[(y.0, hw), (y.1, hw - 0.04)]),
        roof: Curve::new(&[(x.0, y.1), (x.1, y.1 - 0.02)]),
        hw,
        y0: y.0,
        bow: 0.24,
        bow_back: 0.0,
        crown: 0.05,
        rf: 0.20,
        re: 0.14,
        rb: 0.03,
    };
    on(&s, d.close(), if d.close() { 0.17 } else { 0.7 }, |bx| {
        let mut o = Out::default();
        let c = paint(col);
        bx.hull(&mut o, c, c);
        // A ridge along the side where the two shells of it meet.
        if d.close() {
            let y1 = lerp(y.0, y.1, 0.10);
            let p: Vec<Vec2> = lines(x.0 + 0.10, bx.l.side_front(y1) - 0.03, 0.12).into_iter().map(|v| Vec2::new(v, y1)).collect();
            rail(&bx.side, &mut o.body, &p, 0.008, -0.002, 0.0012, GAP);
        }
        o.both(b);
    });
}

/// A garbage truck's packer behind the cab: the ribbed body from `x1` back
/// to the tailgate, its floor at `y0`, the hopper, the lift for the bins.
pub(super) fn packer(b: &mut B, rx: f32, (x1, y0): (f32, f32), hw: f32, col: [f32; 3]) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let step = if close { 0.35 } else { 0.9 };
    let c = paint(col);
    let xg = rx + 0.95;
    let body = Shell {
        nose: flat(x1),
        tail: flat(xg),
        wide: Curve::new(&[(y0, hw - 0.02), (y0 + 0.25, hw), (9.0, hw)]),
        roof: Curve::new(&[(xg, 3.10), (xg + 0.35, 3.34), (x1 - 0.45, 3.35), (x1, 3.05)]),
        hw,
        y0,
        bow: 0.0,
        bow_back: 0.0,
        crown: 0.06,
        rf: 0.05,
        re: 0.16,
        rb: 0.04,
    };
    on(&body, close, step, |bx| {
        let mut o = Out::default();
        bx.hull(&mut o, c, c);
        // Ribs up the sides, a belt at the foot and one under the roof.
        let n = ((x1 - xg) / 0.62).round().max(2.0) as usize;
        for i in 0..=n {
            let x = lerp(xg + 0.10, x1 - 0.10, i as f32 / n as f32);
            let y1 = bx.l.side_top(x);
            rail(&bx.side, &mut o.body, &[Vec2::new(x, y0 + 0.08), Vec2::new(x, (y0 + y1) * 0.5), Vec2::new(x, y1)], 0.070, -0.004, 0.020, c);
        }
        for y in [y0 + 0.10, y0 + 0.36] {
            let p: Vec<Vec2> = lines(xg + 0.06, x1 - 0.06, 0.8).into_iter().map(|x| Vec2::new(x, y)).collect();
            rail(&bx.side, &mut o.body, &p, 0.080, -0.004, 0.022, c);
        }
        o.both(b);
    });
    // The frame it stands on.
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, Vec3::new((x1 + xg) * 0.5, (y0 + 0.70) * 0.5, s * 0.42), ID, Vec3::new((x1 - xg) * 0.5, (y0 - 0.70) * 0.5 + 0.02, 0.05), 0.012, 1, plastic(0.4));
    }
    // ── the tailgate with the hopper ──
    let gate = Shell {
        nose: flat(xg - 0.02),
        tail: Curve::new(&[(0.62, rx + 0.02), (1.05, rx), (2.0, rx + 0.02), (2.9, rx + 0.34), (3.3, rx + 0.60)]),
        wide: flat(hw - 0.05),
        roof: Curve::new(&[(rx, 3.12), (xg, 3.22)]),
        hw: hw - 0.05,
        y0: 0.62,
        bow: 0.0,
        bow_back: 0.0,
        crown: 0.03,
        rf: 0.03,
        re: 0.09,
        rb: 0.05,
    };
    let gc = paint(mul(col, 0.78));
    on(&gate, close, step, |bx| {
        let (mut o, mut one) = (Out::default(), Out::default());
        let mouth = half_rect(hw - 0.24, hw - 0.24, MOUTH, 0.05);
        let end = bx.l.end(gate.y0, false);
        bx.side.panel(&mut o.body, &dense(&bx.l.side(gate.y0, &[], close), bx.seg), gc, 0.0, None, false);
        bx.front.panel(&mut o.body, &dense(&bx.l.end(gate.y0, true), bx.seg), gc, 0.0, None, false);
        bx.back.panel(&mut o.body, &dense(&notched(&end, &[&mouth]), bx.seg), gc, 0.0, close.then_some(Hem::lip(0.006, 0.030, None)), false);
        bx.top.panel(&mut o.body, &dense(&bx.l.roof(), bx.seg), gc, 0.0, None, false);
        bx.bends(&mut o.body, gc, gc, gc, false);
        // The trough: worn steel, darker the deeper.
        let ring = dense(&mouth, bx.seg);
        let q: Vec<Vec2> = ring.iter().map(|p| p.q).collect();
        let small: Vec<Pt> = inset(&q, 0.03).iter().map(|q| open(q.x.max(0.0), q.y)).collect();
        bx.back.panel(&mut o.body, &small, trough(), -0.55, None, false);
        walls(&bx.back, &mut o.body, &ring, 0.0, 0.56, part([0.16, 0.155, 0.145], kind::ALLOY, 0.35));
        o.both(b);
        // The blade, half way down, on its two rams.
        puff(&mut one.body, Vec3::new(rx + 0.40, 1.72, 0.0), Quat::from_rotation_z(-0.5), Vec3::new(0.035, 0.34, hw - 0.30), 0.02, 1, part([0.20, 0.19, 0.17], kind::ALLOY, 0.5));
        for s in [-1.0f32, 1.0] {
            hose(&mut one.body, &[(Vec3::new(rx + 0.12, 2.35, s * (hw - 0.02)), 0.045), (Vec3::new(rx + 0.42, 1.20, s * (hw - 0.02)), 0.045)], if close { 10 } else { 5 }, true, plastic(0.9));
            hose(&mut one.body, &[(Vec3::new(rx + 0.42, 1.20, s * (hw - 0.02)), 0.026), (Vec3::new(rx + 0.50, 0.90, s * (hw - 0.02)), 0.026)], if close { 8 } else { 4 }, true, part([0.62, 0.63, 0.65], kind::CHROME, 0.9));
        }
        one.once(b);
    });
    // ── the lip, the lift with its comb, grab rails and steps ──
    let yellow = part(YELLOW, kind::PAINT, 1.0);
    puff(&mut b.body, Vec3::new(rx - 0.03, 0.95, 0.0), ID, Vec3::new(0.050, 0.055, hw - 0.14), 0.018, 1, steel(0.9));
    puff(&mut b.body, Vec3::new(rx - 0.11, 1.06, 0.0), ID, Vec3::new(0.030, 0.045, hw - 0.26), 0.012, 1, yellow);
    if close {
        for z in lines(-(hw - 0.30), hw - 0.30, 0.16) {
            puff(&mut b.body, Vec3::new(rx - 0.115, 1.12, z), ID, Vec3::new(0.014, 0.055, 0.022), 0.008, 1, yellow);
        }
    }
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, Vec3::new(rx - 0.05, 0.80, s * (hw - 0.34)), ID, Vec3::new(0.05, 0.24, 0.035), 0.012, 1, yellow);
        hose(&mut b.body, &[(Vec3::new(rx - 0.01, 1.35, s * (hw - 0.12)), 0.014), (Vec3::new(rx - 0.10, 1.38, s * (hw - 0.12)), 0.014), (Vec3::new(rx - 0.09, 1.95, s * (hw - 0.12)), 0.014), (Vec3::new(rx + 0.01, 2.0, s * (hw - 0.12)), 0.014)], if close { 7 } else { 4 }, false, yellow);
        puff(&mut b.body, Vec3::new(rx + 0.02, 0.40, s * (hw - 0.22)), ID, Vec3::new(0.16, 0.018, 0.20), 0.010, 1, steel(0.9));
        hose(&mut b.body, &[(Vec3::new(rx + 0.10, 0.40, s * (hw - 0.22)), 0.022), (Vec3::new(rx + 0.14, 0.70, s * (hw - 0.22)), 0.022)], 6, false, plastic(0.8));
    }
    packer_warning(b, rx, hw);
}

/// The stripes under a garbage truck's hopper.
pub(super) fn packer_warning(b: &mut B, rx: f32, hw: f32) {
    super::marks::chevrons(b, rx + 0.004, 0.78, hw * 1.3, 0.26, [0.55, 0.03, 0.02], [0.70, 0.70, 0.68]);
}

/// A steel bed from `x.0` to `x.1`, its floor at `y.0` and rim at `y.1`:
/// posts along the sides, a guard over the cab, the tailgate on its pins,
/// and a heap of `load` in it.
pub(super) fn tipper_bed(b: &mut B, x: (f32, f32), y: (f32, f32), hw: f32, col: [f32; 3], load: [f32; 3]) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let c = paint(col);
    let ((x0, x1), (y0, y1)) = (x, y);
    let mid = (x0 + x1) * 0.5;
    let half = (x1 - x0) * 0.5;
    let mut m = MeshData::default();
    puff(&mut b.body, Vec3::new(mid, y0, 0.0), ID, Vec3::new(half, 0.06, hw - 0.02), 0.015, 1, c);
    // Side wall, its rim, the posts.
    puff(&mut m, Vec3::new(mid, (y0 + y1) * 0.5, hw - 0.055), ID, Vec3::new(half, (y1 - y0) * 0.5, 0.022), 0.010, 1, c);
    puff(&mut m, Vec3::new(mid, y1, hw - 0.040), ID, Vec3::new(half + 0.03, 0.045, 0.050), 0.018, if close { 2 } else { 1 }, c);
    puff(&mut m, Vec3::new(mid, y0 + 0.02, hw - 0.030), ID, Vec3::new(half, 0.075, 0.040), 0.015, 1, c);
    let n = ((x1 - x0) / 0.66).round().max(2.0) as usize;
    for i in 0..=n {
        let x = lerp(x0 + 0.05, x1 - 0.05, i as f32 / n as f32);
        puff(&mut m, Vec3::new(x, (y0 + y1) * 0.5, hw - 0.022), ID, Vec3::new(0.045, (y1 - y0) * 0.5, 0.030), 0.012, 1, c);
    }
    // The tailgate's pins and hinges.
    for y in [y0 + 0.04, y1 - 0.02] {
        turned(&mut m, Vec3::new(x0 - 0.05, y, hw - 0.10), Vec3::Z, &[(0.0, 0.0, false), (0.0, 0.035, true), (0.10, 0.035, true), (0.10, 0.0, false)], if close { 12 } else { 6 }, steel(0.9));
    }
    both(&mut b.body, &m);
    puff(&mut b.body, Vec3::new(x0 - 0.015, (y0 + y1) * 0.5 + 0.01, 0.0), ID, Vec3::new(0.022, (y1 - y0) * 0.5, hw - 0.10), 0.010, 1, c);
    for z in lines(-(hw - 0.25), hw - 0.25, 0.55) {
        puff(&mut b.body, Vec3::new(x0 - 0.045, (y0 + y1) * 0.5, z), ID, Vec3::new(0.020, (y1 - y0) * 0.5 - 0.04, 0.035), 0.010, 1, c);
    }
    // The front wall and the guard over the cab.
    puff(&mut b.body, Vec3::new(x1, (y0 + y1) * 0.5 + 0.18, 0.0), ID, Vec3::new(0.030, (y1 - y0) * 0.5 + 0.18, hw - 0.03), 0.012, 1, c);
    puff(&mut b.body, Vec3::new(x1 + 0.10, y1 + 0.36, 0.0), Quat::from_rotation_z(0.12), Vec3::new(0.14, 0.018, hw - 0.05), 0.010, 1, c);
    // The ram under its front.
    let r = if close { 14 } else { 6 };
    turned(&mut b.body, Vec3::new(x1 - 0.14, 0.62, 0.0), Vec3::Y, &[(0.0, 0.0, false), (0.0, 0.10, true), (0.30, 0.10, true), (0.30, 0.075, true), (y0 - 0.65, 0.075, false)], r, plastic(0.7));
    // ── the heap ──
    let (nx, nz) = if close { (34, 16) } else { (12, 7) };
    let (hx, hz) = (half - 0.05, hw - 0.085);
    let bump = |x: f32, z: f32| 0.045 * (x * 3.1 + 0.7).sin() * (z * 4.3 + 1.1).cos() + 0.020 * (x * 11.0 + z * 7.0).sin() + 0.012 * (x * 23.0 - z * 19.0).cos();
    let top = |x: f32, z: f32| -> f32 {
        // Two cones run together, below the rim along the walls.
        let cone = |cx: f32, h: f32| h - 0.62 * ((x - cx).powi(2) + (z * 1.05).powi(2) + 0.05).sqrt();
        let v = cone(mid - half * 0.42, y1 + 0.42).max(cone(mid + half * 0.40, y1 + 0.50));
        v.max(y1 - 0.34) + bump(x, z)
    };
    let c = part(load, kind::ROUGH, 1.0);
    let rows: Vec<Vec<(Vec3, Vec3)>> = (0..=nx)
        .map(|i| {
            let x = mid + hx * (i as f32 / nx as f32 * 2.0 - 1.0);
            (0..=nz)
                .map(|j| {
                    let z = hz * (j as f32 / nz as f32 * 2.0 - 1.0);
                    let e = 0.02;
                    let n = Vec3::new(top(x - e, z) - top(x + e, z), 2.0 * e, top(x, z - e) - top(x, z + e)).normalize();
                    (Vec3::new(x, top(x, z), z), n)
                })
                .collect()
        })
        .collect();
    grid(&mut b.body, &rows, c);
}

/// A tool locker with `n` doors, `c` its middle and `h` half its size, its
/// doors on the side it lies on.
fn locker(b: &mut B, c: Vec3, h: Vec3, n: usize, col: [f32; 3], close: bool) {
    puff(&mut b.body, c, ID, h, 0.018, 1, paint(col));
    let s = c.z.signum();
    let w = h.x * 2.0 / n as f32;
    for i in 0..n {
        let x = c.x - h.x + w * (i as f32 + 0.5);
        let at = Vec3::new(x, c.y, c.z + s * h.z);
        // The door's shadow gap, the door, its folding handle.
        puff(&mut b.body, at, ID, Vec3::new(w * 0.5 - 0.030, h.y - 0.030, 0.004), 0.003, 1, GAP);
        puff(&mut b.body, at + Vec3::Z * s * 0.003, ID, Vec3::new(w * 0.5 - 0.035, h.y - 0.035, 0.005), 0.004, 1, paint(col));
        if close {
            let q = at + Vec3::new(0.0, h.y * 0.45, s * 0.010);
            puff(&mut b.body, q, ID, Vec3::new(0.060, 0.030, 0.003), 0.002, 1, plastic(0.5));
            puff(&mut b.body, q + Vec3::Z * s * 0.006, ID, Vec3::new(0.040, 0.009, 0.006), 0.005, 1, part([0.62, 0.63, 0.65], kind::CHROME, 1.0));
        }
    }
}

/// A tow truck's back: a plated deck with its edges, lockers, the boom
/// with its cable and hook, the lift for a wheel pair, warning boards.
#[allow(clippy::too_many_arguments)]
pub(super) fn tow_deck(b: &mut B, rx: f32, cr: f32, hw: f32, deck: f32, col: [f32; 3], lockers: f32, tip: (f32, f32), heavy: bool) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let round = if close { 12 } else { 6 };
    let (x0, x1) = (rx + 0.02, cr - 0.12);
    let mid = (x0 + x1) * 0.5;
    let half = (x1 - x0) * 0.5;
    let plate = part(TOW_DECK, kind::ALLOY, 1.0);
    puff(&mut b.body, Vec3::new(mid, deck, 0.0), ID, Vec3::new(half, 0.045, hw - 0.06), 0.012, 1, plate);
    if close {
        // Tread bars across it: ridges of two slopes.
        for (i, x) in lines(x0 + 0.08, x1 - lockers - 0.05, 0.085).into_iter().enumerate() {
            for (j, z) in lines(-(hw - 0.22), hw - 0.22, 0.17).into_iter().enumerate() {
                let turn = if (i + j) % 2 == 0 { 0.7f32 } else { -0.7 };
                let (along, across) = (Vec3::new(turn.cos(), 0.0, turn.sin()) * 0.028, Vec3::new(-turn.sin(), 0.0, turn.cos()) * 0.009);
                let (c, top) = (Vec3::new(x, deck + 0.0455, z), Vec3::Y * 0.006);
                for s in [-1.0f32, 1.0] {
                    let n = (across * s + Vec3::Y * 0.012).normalize();
                    strip4(&mut b.body, [(c - along + across * s, n), (c + along + across * s, n), (c + along * 0.7 + top, n), (c - along * 0.7 + top, n)], plate);
                }
            }
        }
    }
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, Vec3::new(mid, deck - 0.01, s * (hw - 0.05)), ID, Vec3::new(half + 0.01, 0.075, 0.045), 0.018, if close { 2 } else { 1 }, paint(mul(col, 0.9)));
        locker(b, Vec3::new(cr - 0.15 - lockers * 0.5, deck + 0.38, s * (hw - 0.24)), Vec3::new(lockers * 0.5, 0.32, 0.21), if heavy { 3 } else { 2 }, col, close);
        // Under the deck, where nothing turns.
        for (i, z) in [0.42f32].into_iter().enumerate() {
            let _ = i;
            puff(&mut b.body, Vec3::new(mid, deck - 0.13, s * z), ID, Vec3::new(half - 0.05, 0.075, 0.035), 0.012, 1, plastic(0.45));
        }
    }
    // ── the boom ──
    let foot = Vec3::new(cr - 0.42, deck + 0.10, 0.0);
    let end = Vec3::new(tip.0 + 0.05, tip.1, 0.0);
    let dir = (end - foot).normalize();
    let lean = Quat::from_rotation_z(dir.y.atan2(dir.x));
    let long = foot.distance(end);
    let red = part([0.055, 0.056, 0.060], kind::PAINT, 1.0);
    let w = if heavy { 0.17 } else { 0.12 };
    puff(&mut b.body, foot + dir * long * 0.34, lean, Vec3::new(long * 0.34, w, w * 0.85), 0.02, 1, red);
    puff(&mut b.body, foot + dir * long * 0.72, lean, Vec3::new(long * 0.27, w * 0.76, w * 0.62), 0.016, 1, part([0.62, 0.38, 0.02], kind::PAINT, 1.0));
    puff(&mut b.body, foot + dir * long * 0.68, lean, Vec3::new(0.05, w * 1.12, w * 0.97), 0.014, 1, red);
    // Its turret with the winch drum, the ram that raises it.
    turned(&mut b.body, Vec3::new(foot.x + 0.05, deck + 0.03, 0.0), Vec3::Y, &[(0.0, 0.30, true), (0.10, 0.30, true), (0.12, 0.22, true), (0.34, 0.20, true), (0.34, 0.0, false)], round + 6, red);
    turned(&mut b.body, Vec3::new(foot.x + 0.10, deck + 0.52, -0.20), Vec3::Z, &[(0.0, 0.0, false), (0.0, 0.13, true), (0.02, 0.13, true), (0.02, 0.09, true), (0.38, 0.09, true), (0.38, 0.13, true), (0.40, 0.13, true), (0.40, 0.0, false)], round + 4, steel(0.9));
    let on_boom = foot + dir * long * 0.45 - Vec3::Y * w;
    hose(&mut b.body, &[(Vec3::new(foot.x - 0.42, deck + 0.05, 0.0), 0.060), (Vec3::new(foot.x - 0.42, deck + 0.05, 0.0).lerp(on_boom, 0.55), 0.060)], round, true, plastic(0.9));
    hose(&mut b.body, &[(Vec3::new(foot.x - 0.42, deck + 0.05, 0.0).lerp(on_boom, 0.5), 0.034), (on_boom, 0.034)], round, false, part([0.62, 0.63, 0.65], kind::CHROME, 0.9));
    // The sheave, the cable and the hook under it.
    turned(&mut b.body, end + Vec3::new(0.0, -0.02, -0.035), Vec3::Z, &[(0.0, 0.0, false), (0.0, 0.115, true), (0.02, 0.115, true), (0.030, 0.092, false), (0.040, 0.092, false), (0.050, 0.115, true), (0.070, 0.115, true), (0.070, 0.0, false)], round + 6, steel(1.0));
    let drop = Vec3::new(end.x - 0.10, deck + 0.52, 0.0);
    hose(&mut b.body, &[(foot + Vec3::new(0.05, 0.52, 0.0), 0.007), (end + Vec3::new(0.05, 0.10, 0.0), 0.007), (end + Vec3::new(-0.10, 0.0, 0.0), 0.007), (drop, 0.007)], 5, false, steel(1.0));
    let yellow = part(YELLOW, kind::PAINT, 1.0);
    puff(&mut b.body, drop - Vec3::Y * 0.07, ID, Vec3::new(0.055, 0.085, 0.035), 0.02, 1, yellow);
    let hook: Vec<(Vec3, f32)> = (0..=10).map(|i| i as f32 / 10.0 * 4.1).map(|t| (drop + Vec3::new(0.055 * (t - 0.3).sin(), -0.235 + 0.060 * (t - 0.3).cos(), 0.0), 0.017 - 0.0009 * t)).collect();
    hose(&mut b.body, &hook, 7, true, steel(1.0));
    // ── the wheel lift, folded up behind ──
    puff(&mut b.body, Vec3::new(rx + 0.22, 0.42, 0.0), ID, Vec3::new(0.34, 0.065, 0.085), 0.015, 1, plastic(0.8));
    puff(&mut b.body, Vec3::new(rx - 0.05, 0.42, 0.0), ID, Vec3::new(0.060, 0.060, hw * 0.72), 0.018, 1, yellow);
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, Vec3::new(rx - 0.07, 0.46, s * hw * 0.62), Quat::from_rotation_z(0.25 * FRAC_PI_2), Vec3::new(0.11, 0.035, 0.040), 0.012, 1, yellow);
    }
    // Outriggers at the back corners of the big one.
    if heavy {
        for s in [-1.0f32, 1.0] {
            puff(&mut b.body, Vec3::new(rx + 0.42, deck - 0.30, s * (hw - 0.13)), ID, Vec3::new(0.16, 0.30, 0.11), 0.02, 1, yellow);
            puff(&mut b.body, Vec3::new(rx + 0.42, deck - 0.64, s * (hw - 0.13)), ID, Vec3::new(0.19, 0.022, 0.13), 0.010, 1, plastic(0.9));
        }
    }
    tow_warning(b, rx, deck, hw);
}

/// The stripes along the back edge of a tow truck's deck.
pub(super) fn tow_warning(b: &mut B, rx: f32, deck: f32, hw: f32) {
    super::marks::chevrons(b, rx + 0.010, deck - 0.01, hw * 1.75, 0.14, [0.55, 0.03, 0.02], [0.72, 0.60, 0.05]);
}

/// The bays of a drinks truck between `x.0` and `x.1`: shutters down or
/// rolled up, and behind an open one kegs and crates.
pub(super) fn drinks_bays(b: &mut B, x: (f32, f32), y: (f32, f32), hw: f32, col: [f32; 3], bays: usize) {
    let Some(d) = b.near else { return };
    let close = d.close();
    let ((x0, x1), (y0, top)) = (x, y);
    let mid = (x0 + x1) * 0.5;
    let half = (x1 - x0) * 0.5;
    let c = paint(col);
    let post = paint(mul(col, 0.85));
    // Floor, roof, the walls at the ends and the middle one.
    puff(&mut b.body, Vec3::new(mid, y0, 0.0), ID, Vec3::new(half, 0.07, hw), 0.02, 1, post);
    puff(&mut b.body, Vec3::new(mid, top, 0.0), ID, Vec3::new(half + 0.01, 0.085, hw + 0.01), 0.035, if close { 3 } else { 1 }, c);
    for x in [x0 + 0.05, x1 - 0.05] {
        puff(&mut b.body, Vec3::new(x, (y0 + top) * 0.5, 0.0), ID, Vec3::new(0.05, (top - y0) * 0.5, hw), 0.02, 1, c);
    }
    puff(&mut b.body, Vec3::new(mid, (y0 + top) * 0.5, 0.0), ID, Vec3::new(half, (top - y0) * 0.5, 0.02), 0.005, 1, part([0.20, 0.20, 0.20], kind::ALLOY, 0.35));
    let bw = (x1 - x0) / bays as f32;
    let (lo, hi) = (y0 + 0.07, top - 0.085);
    let slat = part(mix(col, [0.6, 0.6, 0.6], 0.25), kind::PAINT, 1.0);
    for k in 0..=bays {
        for s in [-1.0f32, 1.0] {
            puff(&mut b.body, Vec3::new(x0 + k as f32 * bw, (y0 + top) * 0.5, s * (hw - 0.05)), ID, Vec3::new(0.055, (top - y0) * 0.5, 0.055), 0.015, 1, post);
        }
    }
    for k in 0..bays {
        let xm = x0 + (k as f32 + 0.5) * bw;
        let w = bw * 0.5 - 0.055;
        for s in [-1.0f32, 1.0] {
            if (k % 2 == 0) == (s < 0.0) {
                // Down: slats, a foot bar with its handle.
                let n = if close { ((hi - lo) / 0.11).round() as usize } else { 5 };
                for i in 0..n {
                    let ym = lerp(lo, hi, (i as f32 + 0.5) / n as f32);
                    puff(&mut b.body, Vec3::new(xm, ym, s * (hw - 0.040)), ID, Vec3::new(w, (hi - lo) / n as f32 * 0.5, 0.012), 0.010, 1, slat);
                }
                puff(&mut b.body, Vec3::new(xm, lo + 0.05, s * (hw - 0.026)), ID, Vec3::new(w, 0.045, 0.014), 0.008, 1, steel(1.0));
                hose(&mut b.body, &[(Vec3::new(xm - 0.12, lo + 0.05, s * (hw - 0.014)), 0.009), (Vec3::new(xm - 0.10, lo + 0.05, s * (hw + 0.016)), 0.009), (Vec3::new(xm + 0.10, lo + 0.05, s * (hw + 0.016)), 0.009), (Vec3::new(xm + 0.12, lo + 0.05, s * (hw - 0.014)), 0.009)], 6, true, plastic(1.0));
                continue;
            }
            // Rolled up; the stock behind it.
            turned(&mut b.body, Vec3::new(xm - w, hi - 0.13, s * (hw - 0.17)), Vec3::X, &[(0.0, 0.0, false), (0.0, 0.115, true), (w * 2.0, 0.115, true), (w * 2.0, 0.0, false)], if close { 14 } else { 6 }, slat);
            let shelf = lo + 0.80;
            puff(&mut b.body, Vec3::new(xm, shelf, s * (hw * 0.5 - 0.04)), ID, Vec3::new(w, 0.020, hw * 0.5 - 0.06), 0.008, 1, steel(0.6));
            let n = ((w * 2.0) / 0.43).floor().max(1.0) as usize;
            for i in 0..n {
                let x = xm + (i as f32 - (n as f32 - 1.0) * 0.5) * 0.43;
                keg(&mut b.body, Vec3::new(x, lo, s * (hw - 0.30)), close);
            }
            let crates = [[0.10, 0.26, 0.09], [0.55, 0.36, 0.05], [0.44, 0.07, 0.05], [0.06, 0.12, 0.34]];
            let n = ((w * 2.0) / 0.42).floor().max(1.0) as usize;
            for i in 0..n {
                for j in 0..2 {
                    let at = Vec3::new(xm + (i as f32 - (n as f32 - 1.0) * 0.5) * 0.42, shelf + 0.17 + j as f32 * 0.30, s * (hw - 0.27));
                    crate_of(&mut b.body, at, s, crates[(i + j * 2 + k) % 4], close);
                }
            }
        }
    }
}

/// A steel keg standing at `at`.
fn keg(m: &mut MeshData, at: Vec3, close: bool) {
    let c = part([0.52, 0.525, 0.535], kind::ALLOY, 0.7);
    if !close {
        turned(m, at, Vec3::Y, &[(0.0, 0.170, true), (0.18, 0.197, false), (0.42, 0.197, false), (0.60, 0.160, true), (0.56, 0.0, false)], 7, c);
        return;
    }
    turned(
        m,
        at,
        Vec3::Y,
        &[(0.0, 0.170, true), (0.06, 0.172, false), (0.07, 0.182, false), (0.16, 0.190, false), (0.18, 0.197, false), (0.20, 0.190, false), (0.40, 0.190, false), (0.42, 0.197, false), (0.44, 0.190, false), (0.52, 0.178, false), (0.53, 0.168, false), (0.60, 0.166, true), (0.60, 0.150, true), (0.55, 0.148, true), (0.56, 0.0, false)],
        20,
        c,
    );
}

/// A crate of bottles, its open side out along `s`.
fn crate_of(m: &mut MeshData, at: Vec3, s: f32, c: [f32; 3], close: bool) {
    let p = part(c, kind::TRIM, 0.7);
    if !close {
        puff(m, at, ID, Vec3::new(0.195, 0.135, 0.15), 0.01, 1, p);
        return;
    }
    puff(m, at - Vec3::Y * 0.06, ID, Vec3::new(0.195, 0.075, 0.15), 0.012, 1, p);
    for x in [-0.185f32, 0.185] {
        puff(m, at + Vec3::new(x, 0.05, 0.0), ID, Vec3::new(0.010, 0.085, 0.15), 0.006, 1, p);
    }
    puff(m, at + Vec3::new(0.0, 0.125, s * 0.142), ID, Vec3::new(0.195, 0.012, 0.010), 0.006, 1, p);
    for i in 0..5 {
        for z in [0.09f32, -0.03] {
            let b = at + Vec3::new((i as f32 - 2.0) * 0.072, 0.0, s * z);
            turned(m, b, Vec3::Y, &[(0.055, 0.028, false), (0.090, 0.012, false), (0.134, 0.012, true), (0.134, 0.0, false)], 6, part([0.055, 0.035, 0.012], kind::GLOSS_BLACK, 0.7));
        }
    }
}
