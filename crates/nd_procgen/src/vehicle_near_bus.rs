//! [r45-cars] City buses near and up close: a low-floor body as coachwork
//! ([`Shell`]) with a band of windows, glass doors on the right, a tall
//! windshield with its line in lamps over it; behind the glass the
//! driver's place, seats two and two, poles and the lit ceiling.

use super::cab::{groove, half_rect, notched, rect, tail_lamp, Box5, Eyes, Lamp, Lines, Out, Shell, Window};
use super::cabin::{seat, steering, Seat, SteeringWheel, Trim};
use super::face::{badge, cover, plate, rail, Fill, Opening};
use super::near::*;
use super::skin::*;
use super::*;
use glam::Quat;

/// Half the width, the sill, the floor and the roof of a city bus.
pub(super) const HW: f32 = 1.27;
pub(super) const SILL: f32 = 0.32;
const FLOOR: f32 = 0.37;
pub(super) const ROOF: f32 = 3.06;
/// How far the front falls back from its foremost point, and the back from
/// its hindmost, by height.
pub(super) const NOSE: [(f32, f32); 6] = [(SILL, 0.10), (0.62, 0.0), (1.10, 0.0), (1.90, 0.06), (2.55, 0.22), (ROOF, 0.55)];
pub(super) const REAR: [(f32, f32); 5] = [(SILL, 0.06), (0.70, 0.0), (1.90, 0.01), (2.60, 0.09), (ROOF, 0.30)];
/// The board for its line when it cannot be read: as bright as the letters up
/// close are over the whole of it.
const SIGN: [f32; 3] = [0.46, 0.23, 0.03];
/// In the back: half the width of the window and of the engine's louvers,
/// their lower and upper edges.
const BACK_WINDOW: (f32, (f32, f32)) = (0.86, (1.55, 2.36));
const LOUVERS: (f32, (f32, f32)) = (0.72, (0.72, 1.18));
/// The windows' lower and upper edge.
const PANES: (f32, f32) = (1.08, 2.42);

/// One section of a bus, from `x0` (back) to `x1` (front).
pub(super) struct Section<'a> {
    pub x0: f32,
    pub x1: f32,
    /// Whether it has the bus's front, and its back.
    pub front: bool,
    pub back: bool,
    pub axles: &'a [f32],
    /// The middles of its doors, all on the right.
    pub doors: &'a [f32],
}

/// [sc-vehicles] 275/70 R22.5 tires: 0.96 m across.
const TIRE: f32 = 0.48;

/// Half the width of a door's opening.
const DOOR: f32 = 0.63;

/// Draws a section of a bus in color `col`.
pub(super) fn section(b: &mut B, s: &Section, col: [f32; 3]) {
    let m = *b.m;
    // The color of its route.
    let accent = livery_colors(Livery::Transit, m.paint, b.pal).map_or(at(&b.pal.vehicle_neon, 0), |l| l.2);
    if b.near.is_none() {
        far(b, s, col, accent);
    }
    for &x in s.axles {
        b.axle(x, HW - 0.04, TIRE, 0.3);
    }
    let Some(d) = b.near else { return };
    let close = d.close();
    let nose: Vec<(f32, f32)> = if s.front { NOSE.iter().map(|v| (v.0, s.x1 - v.1)).collect() } else { vec![(SILL, s.x1), (ROOF, s.x1)] };
    let tail: Vec<(f32, f32)> = if s.back { REAR.iter().map(|v| (v.0, s.x0 + v.1)).collect() } else { vec![(SILL, s.x0), (ROOF, s.x0)] };
    let shell = Shell {
        nose: Curve::new(&nose),
        tail: Curve::new(&tail),
        wide: Curve::new(&[(SILL, HW - 0.03), (0.55, HW), (2.10, HW), (2.60, HW - 0.03), (ROOF, HW - 0.09)]),
        roof: Curve::new(&[(s.x0, ROOF), (s.x1, ROOF)]),
        hw: HW,
        y0: SILL,
        bow: if s.front { 0.20 } else { 0.0 },
        bow_back: if s.back { 0.08 } else { 0.0 },
        crown: 0.07,
        rf: if s.front { 0.17 } else { 0.05 },
        re: 0.16,
        rb: if s.back { 0.14 } else { 0.05 },
    };
    let l = Lines::of(&shell, close);
    let dist = |q: Vec3| shell.d(q);
    let skin = Skin { d: &dist };
    let bx = Box5::new(&shell, &l, &skin, close);
    let look = look_hash(&m);
    let paint = part(col, kind::PAINT, 1.0);
    let gloss = part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0);
    let black = part(TRIM, kind::TRIM, 1.0);
    let arches: Vec<(f32, f32, f32)> = s.axles.iter().map(|&x| (x, TIRE + 0.012, TIRE + 0.075)).collect();
    // ── the two sides ──
    let front_end = l.side_front(1.7) - if s.front { 0.10 } else { 0.0 };
    let back_end = l.side_back(1.7) + if s.back { 0.34 } else { 0.0 };
    let outline = l.side(SILL, &arches, close);
    for right in [true, false] {
        let mut o = Out::default();
        let doors: Vec<f32> = if right { s.doors.to_vec() } else { vec![] };
        // The stretches between the doors, cut into windows.
        let mut spans = Vec::new();
        let mut from = back_end;
        let mut at: Vec<f32> = doors.clone();
        at.sort_by(f32::total_cmp);
        for &c in &at {
            spans.push((from, c - DOOR - 0.09));
            from = c + DOOR + 0.09;
        }
        spans.push((from, front_end));
        let mut windows = Vec::new();
        for (a, z) in spans {
            if z - a < 0.30 {
                continue;
            }
            let n = ((z - a) / 1.42).round().max(1.0);
            let w = (z - a) / n;
            for i in 0..n as usize {
                let (x0, x1) = (a + w * i as f32 + 0.035, a + w * (i + 1) as f32 - 0.035);
                // The driver's window reaches lower.
                let low = if !right && s.front && x1 > front_end - 0.1 { PANES.0 - 0.10 } else { PANES.0 };
                windows.push(Window { ring: rect((x0, x1), (low, PANES.1), 0.06), dark: 0.38, print: 0.030 });
            }
        }
        let openings: Vec<Vec<Pt>> = doors.iter().map(|&c| rect((c - DOOR, c + DOOR), (SILL + 0.045, PANES.1 + 0.06), 0.035)).collect();
        // The skin: paint, with a black band where the windows are.
        let mut holes: Vec<Vec<Pt>> = openings.clone();
        if close {
            holes.extend(windows.iter().map(|w| w.ring.clone()));
        }
        for q in carve(&outline, &holes) {
            let (low, rest) = cut_level(&q, PANES.0 - 0.07);
            for p in low {
                bx.side.panel(&mut o.body, &dense(&p, bx.seg), paint, 0.0, close.then_some(Hem::CUT), false);
            }
            for p in rest {
                let (band, top) = cut_level(&p, PANES.1 + 0.07);
                for p in band {
                    bx.side.panel(&mut o.body, &dense(&p, bx.seg), gloss, 0.0, close.then_some(Hem::CUT), false);
                }
                for p in top {
                    bx.side.panel(&mut o.body, &dense(&p, bx.seg), paint, 0.0, close.then_some(Hem::CUT), false);
                }
            }
        }
        for w in &windows {
            if close {
                bx.pane(&bx.side, &mut o, w);
            } else {
                bx.side.panel(&mut o.body, &dense(&w.ring, bx.seg), part(GLASS, kind::GLASS, 1.0), 0.004, None, false);
            }
        }
        for (&c, ring) in doors.iter().zip(&openings) {
            door(&bx, &mut o, c, ring);
        }
        for &a in &arches {
            rail(&bx.side, &mut o.body, &arch_line(a, SILL, 0.016, close), 0.040, -0.010, 0.010, black);
            super::cab::well(&bx, &mut o.body, a);
        }
        // Panels of the skirt, a line in the route's color over the windows.
        if close {
            for x in lines(back_end, front_end, 1.42) {
                let clear = arches.iter().all(|a| (x - a.0).abs() > a.2 + 0.06) && doors.iter().all(|c| (x - c).abs() > DOOR + 0.06);
                if clear {
                    groove(&bx.side, &mut o.body, &[Vec2::new(x, SILL + 0.01), Vec2::new(x, 0.93)]);
                }
            }
        }
        let y = PANES.1 + 0.115;
        let run: Vec<Vec2> = lines(back_end, front_end, if close { 0.4 } else { 1.5 }).into_iter().map(|x| Vec2::new(x, y)).collect();
        rail(&bx.side, &mut o.lights, &run, 0.022, -0.002, 0.004, c4(mul(accent, 0.6)));
        let run: Vec<Vec2> = lines(back_end - 0.2, front_end, 0.10).into_iter().map(|x| Vec2::new(x, 0.80)).collect();
        for w in run.windows(2) {
            let mid = (w[0].x + w[1].x) * 0.5;
            if arches.iter().all(|a| (mid - a.0).abs() > a.2 + 0.02 + 0.05) && doors.iter().all(|c| (mid - c).abs() > DOOR + 0.07) {
                rail(&bx.side, &mut o.body, w, 0.085, -0.002, 0.0015, part(mul(accent.map(|v| v.min(1.0)), 0.45), kind::PAINT, 1.0));
            }
        }
        if close {
            // The lining, open at windows and doors.
            let t = Trim::of(&m);
            for q in carve(&l.side(SILL + 0.02, &[], false), &openings) {
                bx.lining(&bx.side, &mut o.body, &q, &windows, PANES.0 - 0.05, part([0.20, 0.21, 0.225], kind::LEATHER, 0.7), t.liner);
            }
        }
        if right {
            o.once(b);
        } else {
            mirrored(&mut b.body, &o.body);
            mirrored(&mut b.lights, &o.lights);
            mirrored(&mut b.glass, &o.glass);
        }
    }
    // ── the ends, the roof, the bends ──
    let (mut o, mut one) = (Out::default(), Out::default());
    if s.front {
        b.board = face(&bx, &mut o, &mut one, look, paint, gloss, black);
    } else {
        for inside in [false, true] {
            bx.front.panel(&mut o.body, &dense(&l.end(SILL, true), 0.5), black, if inside { -0.02 } else { 0.0 }, None, inside);
        }
    }
    if s.back {
        rump(&bx, &mut o, &mut one, look, paint, black);
    } else {
        for inside in [false, true] {
            bx.back.panel(&mut o.body, &dense(&l.end(SILL, false), 0.5), black, if inside { -0.02 } else { 0.0 }, None, inside);
        }
    }
    bx.top.panel(&mut o.body, &dense(&l.roof(), bx.seg), paint, 0.0, None, false);
    bx.bends(&mut o.body, paint, paint, paint, false);
    // Pods on the roof: air conditioning, batteries; a hatch.
    let pod = part(mix(col, [0.5, 0.5, 0.5], 0.4), kind::PAINT, 1.0);
    let n = if close { 3 } else { 1 };
    for (x, long) in pods(s) {
        puff(&mut one.body, Vec3::new(x, ROOF + 0.07, 0.0), Quat::IDENTITY, Vec3::new(long, 0.13, 0.74), 0.07, n, pod);
        for z in [-0.36f32, 0.36] {
            for k in [-0.45f32, 0.45] {
                turned(&mut one.body, Vec3::new(x + k * long, ROOF + 0.194, z), Vec3::Y, &[(0.0, 0.24, true), (0.016, 0.235, false), (0.018, 0.19, true), (0.006, 0.18, true), (0.006, 0.0, false)], if close { 22 } else { 8 }, black);
            }
        }
    }
    // The floor under it.
    let under = part(UNDER, kind::ROUGH, 0.25);
    for xs in lines(l.side_back(SILL), l.side_front(SILL) + 0.05, 1.2).windows(2) {
        let near = xs.iter().chain(&[(xs[0] + xs[1]) * 0.5]).any(|x| arches.iter().any(|a| (x - a.0).abs() < a.2 + 0.05));
        let z = if near { HW - 0.47 } else { HW - 0.05 };
        let q = |x: f32, z: f32| (Vec3::new(x, SILL + 0.015, z), -Vec3::Y);
        strip4(&mut o.body, [q(xs[0], 0.0), q(xs[1], 0.0), q(xs[1], z), q(xs[0], z)], under);
    }
    o.both(b);
    one.once(b);
    if close {
        inside(b, s, &bx);
    }
}

/// The same from afar: the body in one color with a band of glass.
fn far(b: &mut B, s: &Section, col: [f32; 3], accent: [f32; 3]) {
    // The side view between two heights, the ends `out` proud.
    let profile = |lo: f32, hi: f32, out: f32| -> Vec<(f32, f32)> {
        let end = |edge: &[(f32, f32)], x: f32, dir: f32, round: bool| -> Vec<(f32, f32)> {
            let line = Curve::new(edge);
            let mut ys = vec![lo];
            ys.extend(edge.iter().map(|e| e.0).filter(|y| *y > lo + 0.01 && *y < hi - 0.01));
            ys.push(hi);
            ys.into_iter().map(|y| (if round { x - dir * (line.at(y) - out) } else { x }, y)).collect()
        };
        let mut p = end(&NOSE, s.x1, 1.0, s.front);
        let mut q = end(&REAR, s.x0, -1.0, s.back);
        q.reverse();
        p.extend(q);
        p
    };
    b.ext(&profile(SILL, ROOF, 0.0), HW, col);
    let mut band = profile(PANES.0 - 0.07, PANES.1 + 0.07, 0.012);
    if s.back {
        // [r45-polish] It ends short of the corners: the back is painted, a
        // window and the engine's louvers in it. (The band went around it
        // and over the lamps.)
        band.iter_mut().for_each(|p| p.0 = p.0.max(s.x0 + 0.30));
    }
    if s.front {
        band.iter_mut().for_each(|p| p.0 = p.0.min(s.x1 - 0.24));
    }
    ext_into(&mut b.body, &band, HW + 0.012, GLASS);
    let (mid, len) = ((s.x0 + s.x1) * 0.5, s.x1 - s.x0);
    b.sides(mid, 0.80, HW, len - 1.0, 0.09, mul(accent.map(|v| v.min(1.0)), 0.45));
    b.lit_sides(mid, PANES.1 + 0.115, HW, len - 1.0, 0.025, mul(accent, 0.6));
    for &c in s.doors {
        b.body.decal(Vec3::new(c, (SILL + PANES.1) * 0.5, HW + 0.025), Vec3::X, Vec3::Y, DOOR * 2.0, PANES.1 - SILL, Vec3::Z, c4(TRIM));
        for k in [-0.5f32, 0.5] {
            b.body.decal(Vec3::new(c + k * DOOR, 1.45, HW + 0.03), Vec3::X, Vec3::Y, 0.5, 1.7, Vec3::Z, c4(GLASS));
        }
    }
    for (x, long) in pods(s) {
        b.bx((x, ROOF + 0.07, 0.0), (long * 2.0, 0.26, 1.48), mix(col, [0.5, 0.5, 0.5], 0.4));
    }
    if s.front {
        b.lamps(s.x1, 0.78, HW - 0.36, 0.30, 0.15, 1.0, HEAD);
        b.lamp(s.x1 - 0.18, 2.52, 0.0, 1.6, 0.16, 1.0, SIGN);
        // The windshield between the painted corners, on over the sign.
        let nose = Curve::new(&NOSE);
        for y in [(1.02, 1.10), (1.10, 1.90), (1.90, 2.55), (2.55, 2.86)] {
            let at = |y: f32| (s.x1 - nose.at(y), y);
            slope_quad(&mut b.body, at(y.0), at(y.1), HW - 0.19, GLASS);
        }
    }
    if s.back {
        let tail = Curve::new(&REAR);
        for (z, (y0, y1), c) in [(BACK_WINDOW.0, BACK_WINDOW.1, part(GLASS, kind::GLASS, 1.0)), (LOUVERS.0, LOUVERS.1, plastic(0.4))] {
            let at = |y: f32, z: f32| Vec3::new(s.x0 + tail.at(y) - 0.012, y, z);
            b.body.quad_facing([at(y0, -z), at(y0, z), at(y1, z), at(y1, -z)], -Vec3::X, c);
        }
        b.lamps(s.x0, 1.13, HW - 0.24, 0.12, 0.60, -1.0, TAIL);
    }
}

/// The units on the roof: where, and half their length.
fn pods(s: &Section) -> Vec<(f32, f32)> {
    let (mid, long) = ((s.x0 + s.x1) * 0.5, (s.x1 - s.x0) * 0.17);
    if s.x1 - s.x0 > 8.0 { vec![(mid - long * 1.5, long), (mid + long * 1.35, long)] } else { vec![(mid, long)] }
}

/// The folds over the joint of an articulated bus between `x.0` and `x.1`.
pub(super) fn bellows(b: &mut B, x: (f32, f32), hw: f32) {
    let (y0, y1) = (0.50, 2.93);
    let rubber = [0.045, 0.045, 0.050];
    let Some(d) = b.near else {
        b.ext(&[(x.0, y0), (x.1, y0), (x.1, y1), (x.0, y1)], hw, rubber);
        if b.detail {
            for k in [0.25f32, 0.6] {
                b.sides(lerp(x.0, x.1, k), (y0 + y1) * 0.5, hw, 0.04, y1 - y0 - 0.1, [0.16, 0.16, 0.17]);
            }
        }
        return;
    };
    // A round-cornered loop, wide and narrow by turns.
    let ring: Vec<Vec2> = rounded(&[pt(-hw, y0), pt(hw, y0), pt(hw, y1), pt(-hw, y1)], &[0.22]).iter().map(|p| p.q).collect();
    let n = ((x.1 - x.0) / if d.close() { 0.055 } else { 0.16 }).round().max(2.0) as usize;
    let deep = 0.050;
    let loops: Vec<Vec<Vec2>> = (0..=n).map(|i| if i % 2 == 0 { ring.clone() } else { super::face::inset(&ring, deep) }).collect();
    let step = (x.1 - x.0) / n as f32;
    let k = ring.len();
    for i in 0..n {
        let (a, c) = (&loops[i], &loops[i + 1]);
        let lean = if i % 2 == 0 { deep } else { -deep };
        for j in 0..k {
            let e = (ring[(j + 1) % k] - ring[j]).normalize_or(Vec2::X);
            let nn = Vec3::new(lean, -e.x * step, e.y * step).normalize();
            let p = |v: Vec2, i: usize| Vec3::new(x.0 + step * i as f32, v.y, v.x);
            strip4(&mut b.body, [(p(a[j], i), nn), (p(a[(j + 1) % k], i), nn), (p(c[(j + 1) % k], i + 1), nn), (p(c[j], i + 1), nn)], part(rubber, kind::TRIM, 0.9));
        }
    }
}

/// A pair of glass doors in their opening.
fn door(bx: &Box5, o: &mut Out, c: f32, ring: &[Pt]) {
    let sheet = &bx.side;
    let black = part(TRIM, kind::TRIM, 0.9);
    // (Its leaves run in under the opening's edge on the three sides.)
    let y = (SILL + 0.035, PANES.1 + 0.07);
    if !bx.close {
        sheet.panel(&mut o.body, &dense(ring, bx.seg), black, -0.012, None, false);
        for k in [-1.0f32, 1.0] {
            let leaf = rect((c + k * DOOR * 0.5 - 0.26, c + k * DOOR * 0.5 + 0.26), (y.0 + 0.11, y.1 - 0.09), 0.04);
            sheet.panel(&mut o.body, &dense(&leaf, bx.seg), part(GLASS, kind::GLASS, 1.0), -0.006, None, false);
        }
        return;
    }
    for k in [-1.0f32, 1.0] {
        let x = (c + k * DOOR * 0.5 - DOOR * 0.5 + 0.006, c + k * DOOR * 0.5 + DOOR * 0.5 - 0.006);
        let leaf = rect(if k < 0.0 { (x.0 - 0.020, x.1) } else { (x.0, x.1 + 0.020) }, y, 0.03);
        let pane = rect((x.0 + 0.052, x.1 - 0.052), (y.0 + 0.105, y.1 - 0.085), 0.05);
        for q in carve(&leaf, &[pane.clone()]) {
            sheet.panel(&mut o.body, &dense(&q, bx.seg), black, -0.022, Some(Hem::lip(0.006, 0.030, None)), false);
            sheet.panel(&mut o.body, &dense(&q, 0.3), black, -0.040, None, true);
        }
        let g = cover([0.012, 0.016, 0.018], 0.22);
        sheet.panel(&mut o.glass, &dense(&pane, bx.seg), part([g[0], g[1], g[2]], kind::GLASS, 0.22), -0.026, None, false);
        // The rubber where the leaves meet, a bar across the inside.
        let xm = c + k * 0.008;
        rail(sheet, &mut o.body, &[Vec2::new(xm, y.0), Vec2::new(xm, (y.0 + y.1) * 0.5), Vec2::new(xm, y.1)], 0.018, -0.024, -0.012, part(RUBBER, kind::TRIM, 0.8));
        let (a, _) = sheet.at(Vec2::new(x.0 + 0.10, 1.15));
        let (z, _) = sheet.at(Vec2::new(x.1 - 0.10, 1.05));
        hose(&mut o.body, &[(a - Vec3::Z * 0.10, 0.014), (z - Vec3::Z * 0.10, 0.014)], 6, true, yellow());
    }
    // The step's bright edge.
    let q = |x: f32, z: f32| (Vec3::new(x, FLOOR + 0.004, z), Vec3::Y);
    strip4(&mut o.body, [q(c - DOOR, HW - 0.12), q(c + DOOR, HW - 0.12), q(c + DOOR, HW - 0.05), q(c - DOOR, HW - 0.05)], part([0.55, 0.42, 0.03], kind::ROUGH, 0.9));
}

fn yellow() -> [f32; 4] {
    part([0.60, 0.42, 0.02], kind::GLOSS_BLACK, 0.8)
}

/// The board of lamps over a bus's windshield, dark until the renderer writes
/// the bus's line on it: which one it drives only the sim knows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    /// The middle of its face, which looks forward.
    pub at: Vec3,
    pub wide: f32,
    pub high: f32,
}

impl Board {
    /// Room for writing on it: across, and up its height.
    fn room(&self) -> (f32, f32) {
        (self.wide - 0.08, self.high * 0.80)
    }

    /// `text` on it in lamps.
    pub fn says(&self, text: &str) -> MeshData {
        let led = [1.9, 0.95, 0.12];
        let ink = crate::logo::Paint { brand: led, deep: led, accent: led, light: led, dark: led };
        let (mut m, (w, h)) = (MeshData::default(), self.room());
        crate::logo::sign_line(&mut m, self.at, -Vec3::Z, Vec3::X, w, h, None, text, &ink, crate::logo::Ink::Light);
        m
    }

    /// The name of a line in the parts the board shows one after the other:
    /// each as many words as go on it in letters one can read from across the
    /// street, and a part of its own for each end of "Old Town - Harbor".
    pub fn pages(&self, name: &str) -> Vec<String> {
        let (w, h) = self.room();
        let fits = |text: &str| crate::logo::text_w(text, h * 0.55, crate::logo::Type { slant: 0.0, weight: 0.14, underline: false }) <= w;
        // (Nobody has to be told by a bus that it is one.)
        let name = name.to_uppercase();
        let name = name.trim_end_matches(" BUS LINE");
        let (mut pages, mut on): (Vec<String>, bool) = (Vec::new(), false);
        for word in name.split_whitespace() {
            if !word.contains(char::is_alphanumeric) {
                on = false;
                continue;
            }
            match pages.last_mut() {
                Some(p) if on && fits(&format!("{p} {word}")) => *p = format!("{p} {word}"),
                _ => pages.push(word.to_string()),
            }
            on = true;
        }
        if pages.is_empty() {
            pages.push(name.to_string());
        }
        pages
    }
}

/// The opening of a bus's windshield, and of the window in its back.
fn windshield(l: &Lines) -> Vec<Pt> {
    l.screen(1.02, 0.075, 0.015, 0.12)
}
fn back_window() -> Vec<Pt> {
    half_rect(BACK_WINDOW.0, BACK_WINDOW.0 - 0.06, BACK_WINDOW.1, 0.09)
}

/// The front: a windshield from the driver's knees to the roof with the board
/// for the line in it, lamps, a dark bumper.
fn face(bx: &Box5, o: &mut Out, one: &mut Out, look: u64, paint: [f32; 4], gloss: [f32; 4], black: [f32; 4]) -> Option<Board> {
    let (l, sheet, close) = (bx.l, &bx.front, bx.close);
    let ys = 1.02;
    let screen = Window { ring: windshield(l), dark: 0.14, print: 0.05 };
    let zf = l.front_side(0.8);
    let no = (look / 3 % 3) as usize;
    let lamp = Lamp { z: (zf - [0.36, 0.30, 0.42][no], zf - 0.02), y: [(0.70, 0.86), (0.66, 0.88), (0.74, 0.86)][no], slant: [0.02, 0.0, 0.03][no], eyes: [Eyes::Slim, Eyes::Twin, Eyes::Slim][no] };
    let outline = l.end(SILL, true);
    let mut board = None;
    if close {
        for q in carve(&notched(&outline, &[&screen.ring]), &[lamp.ring()]) {
            // Dark below, in the bus's color above.
            let (low, high) = cut_level(&q, 0.56);
            for (parts, c) in [(low, black), (high, paint)] {
                for q in parts {
                    sheet.panel(&mut o.body, &dense(&q, bx.seg), c, 0.0, Some(Hem::lip(0.004, 0.014, None)), false);
                }
            }
        }
        bx.pane(sheet, o, &screen);
        groove(sheet, &mut o.body, &[Vec2::new(0.0, 0.56), Vec2::new(zf, 0.56)]);
        groove(sheet, &mut o.body, &[Vec2::new(0.0, 0.94), Vec2::new(zf - 0.02, 0.94)]);
        let grille = Opening { ring: half_rect(0.46, 0.46, (0.40, 0.50), 0.02), depth: 0.05, fill: Fill::Mesh(0.03), bars: black, frame: None };
        grille.draw(sheet, &mut o.body, close, bx.seg);
        badge(sheet, &mut one.body, Vec2::new(0.0, 0.80), 0.055, look);
        // Two long wipers.
        for s in [-1.0f32, 1.0] {
            let at = |z: f32, y: f32, off: f32| {
                let (q, n) = sheet.at(Vec2::new(z.abs(), y));
                let v = q + n * off;
                Vec3::new(v.x, v.y, z)
            };
            let blade: Vec<(Vec3, f32)> = (0..=5).map(|i| i as f32 / 5.0).map(|t| (at(s * lerp(0.10, 0.92, t), ys + 0.05 + 0.05 * t, 0.008), 0.008)).collect();
            hose(&mut one.body, &blade, 4, true, black);
            hose(&mut one.body, &[(at(s * 0.95, ys - 0.05, 0.02), 0.016), (at(s * 0.55, ys + 0.075, 0.022), 0.009)], 5, true, black);
        }
        // The board for its line, behind the glass.
        let (y, high, wide) = (2.52, 0.24, 1.70);
        let x = bx.s.front(y + high * 0.5, wide * 0.5) - 0.06;
        puff(&mut one.body, Vec3::new(x - 0.03, y, 0.0), Quat::IDENTITY, Vec3::new(0.025, high * 0.5 + 0.03, wide * 0.5 + 0.04), 0.01, 1, gloss);
        board = Some(Board { at: Vec3::new(x, y, 0.0), wide, high });
    } else {
        sheet.panel(&mut o.body, &dense(&outline, bx.seg), paint, 0.0, None, false);
        sheet.panel(&mut o.body, &dense(&screen.ring, bx.seg), part(GLASS, kind::GLASS, 1.0), 0.006, None, false);
        let sign = [open(0.0, 2.44), open(0.80, 2.44), open(0.78, 2.60), open(0.0, 2.60)];
        sheet.panel(&mut o.lights, &dense(&sign, 0.5), c4(SIGN), 0.010, None, false);
        let low = [open(0.0, SILL + 0.005), open(zf, SILL + 0.005), open(zf, 0.56), open(0.0, 0.56)];
        sheet.panel(&mut o.body, &dense(&low, 0.5), black, 0.004, None, false);
    }
    lamp.draw(bx, sheet, o);
    plate(sheet, &mut one.body, Vec2::new(0.0, 0.68), false, look);
    // Mirrors hung from the roof's corners like ears.
    let zc = l.gut[0].z;
    let (base, n) = bx.top.at(Vec2::new(l.gut[0].x - 0.05, zc - 0.05));
    let tip = Vec3::new(l.gut[0].x + 0.52, 2.38, HW + 0.12);
    let sides = if close { 7 } else { 4 };
    hose(&mut o.body, &[(base + n * 0.005, 0.030), (Vec3::new(base.x + 0.34, base.y + 0.02, HW - 0.02), 0.028), (Vec3::new(tip.x + 0.02, base.y - 0.20, tip.z), 0.026), (tip + Vec3::Y * 0.10, 0.024)], sides, true, black);
    puff(&mut o.body, tip - Vec3::Y * 0.10, Quat::from_rotation_y(-0.25), Vec3::new(0.045, 0.20, 0.105), 0.035, if close { 2 } else { 1 }, black);
    let c = tip - Vec3::Y * 0.10 - Vec3::X * 0.047;
    let (u, v) = (Vec3::new(0.25, 0.0, 0.97) * 0.088, Vec3::Y * 0.182);
    let back = Vec3::new(-0.97, 0.0, 0.25);
    strip4(&mut o.body, [(c - u - v, back), (c + u - v, back), (c + u + v, back), (c - u + v, back)], part([0.62, 0.65, 0.68], kind::CHROME, 1.0));
    board
}

/// The back: the engine's louvers, a window over them, lamps upright at the
/// corners, a bumper.
fn rump(bx: &Box5, o: &mut Out, one: &mut Out, look: u64, paint: [f32; 4], black: [f32; 4]) {
    let (l, sheet, close) = (bx.l, &bx.back, bx.close);
    let outline = l.end(SILL, false);
    let zw = l.back_side();
    let lamp = rect((zw - 0.135, zw - 0.012), (0.82, 1.44), 0.03);
    let louvers = Opening { ring: half_rect(LOUVERS.0, LOUVERS.0, LOUVERS.1, 0.04), depth: 0.05, fill: Fill::Bars(0.050), bars: black, frame: None };
    let pane = Window { ring: back_window(), dark: 0.55, print: 0.05 };
    if close {
        for q in carve(&notched(&outline, &[&louvers.ring, &pane.ring]), &[lamp.clone()]) {
            let (low, high) = cut_level(&q, 0.56);
            for (parts, c) in [(low, black), (high, paint)] {
                for q in parts {
                    sheet.panel(&mut o.body, &dense(&q, bx.seg), c, 0.0, Some(Hem::lip(0.004, 0.014, None)), false);
                }
            }
        }
        bx.pane(sheet, o, &pane);
        groove(sheet, &mut o.body, &[Vec2::new(0.0, 0.56), Vec2::new(zw, 0.56)]);
        groove(sheet, &mut o.body, &[Vec2::new(0.0, 1.46), Vec2::new(zw - 0.15, 1.46), Vec2::new(zw - 0.15, 0.60)]);
    } else {
        sheet.panel(&mut o.body, &dense(&outline, bx.seg), paint, 0.0, None, false);
        sheet.panel(&mut o.body, &dense(&pane.ring, bx.seg), part(GLASS, kind::GLASS, 1.0), 0.006, None, false);
    }
    louvers.draw(sheet, &mut o.body, close, bx.seg);
    tail_lamp(close, bx.seg, sheet, o, &lamp);
    plate(sheet, &mut one.body, Vec2::new(0.0, 1.34), true, look);
    // A bumper bar, a third brake lamp over the window.
    let x = bx.s.tail.at(0.46);
    puff(&mut one.body, Vec3::new(x + 0.005, 0.45, 0.0), Quat::IDENTITY, Vec3::new(0.055, 0.075, HW - 0.16), 0.025, if close { 2 } else { 1 }, black);
    let (q, _) = sheet.at(Vec2::new(0.0, 2.46));
    puff(&mut one.body, q, Quat::IDENTITY, Vec3::new(0.012, 0.018, 0.18), 0.008, 1, part([0.26, 0.010, 0.010], kind::GLOSS_BLACK, 0.9));
}

/// A passenger's seat: a molded shell with a cushion and a back of cloth, a
/// grip on its corner.
fn bench(m: &mut MeshData, hip: Vec3, aisle: f32, cloth: [f32; 4], shell: [f32; 4]) {
    let lean = Quat::from_rotation_z(0.16);
    puff(m, hip + Vec3::new(0.12, -0.155, 0.0), Quat::from_rotation_z(0.06), Vec3::new(0.215, 0.045, 0.205), 0.030, 1, cloth);
    puff(m, hip + lean * Vec3::new(-0.150, 0.265, 0.0), lean, Vec3::new(0.035, 0.330, 0.200), 0.030, 1, cloth);
    puff(m, hip + lean * Vec3::new(-0.195, 0.255, 0.0), lean, Vec3::new(0.018, 0.360, 0.212), 0.016, 1, shell);
    hose(m, &[(hip + lean * Vec3::new(-0.19, 0.48, aisle * 0.205), 0.011), (hip + lean * Vec3::new(-0.215, 0.60, aisle * 0.225), 0.011), (hip + lean * Vec3::new(-0.19, 0.66, aisle * 0.12), 0.011)], 5, true, yellow());
}

/// Floor, ceiling, the driver's place, seats and poles.
fn inside(b: &mut B, s: &Section, bx: &Box5) {
    let l = bx.l;
    let t = Trim::of(b.m);
    let zi = HW - 0.08;
    let (x0, x1) = (s.x0 + 0.10, s.x1 - if s.front { 0.16 } else { 0.10 });
    let up = Vec3::Y;
    let id = Quat::IDENTITY;
    let q = |x: f32, z: f32| (Vec3::new(x, FLOOR, z), up);
    strip4(&mut b.body, [q(x0, -zi), q(x1, -zi), q(x1, zi), q(x0, zi)], part([0.055, 0.057, 0.062], kind::ROUGH, 0.55));
    // ── the ceiling and its light ──
    let mut m = MeshData::default();
    let roof: Vec<Pt> = l.roof().into_iter().map(|q| Pt { hem: false, ..q }).collect();
    bx.top.panel(&mut m, &dense(&roof, 0.6), t.liner, -0.09, None, true);
    bx.bends(&mut m, t.liner, t.liner, t.liner, true);
    // The ends, around the windshield and the window in the back.
    for (sheet, front, ring) in [(&bx.front, true, windshield(l)), (&bx.back, false, back_window())] {
        if !(if front { s.front } else { s.back }) {
            continue;
        }
        let end: Vec<Pt> = notched(&l.end(FLOOR - 0.03, front), &[&ring]).into_iter().map(|q| Pt { hem: false, ..q }).collect();
        let (low, high) = cut_level(&end, 1.0);
        for (parts, c) in [(low, t.dash), (high, t.liner)] {
            for q in parts {
                sheet.panel(&mut m, &dense(&q, 0.3), c, -super::cab::LINING, None, true);
            }
        }
    }
    both(&mut b.body, &m);
    let y = ROOF - 0.20;
    for z in [-0.62f32, 0.62] {
        let q = |x: f32, dz: f32| (Vec3::new(x, y, z + dz), -Vec3::Y);
        let (a, c) = (x0 + 0.5, x1 - if s.front { 1.6 } else { 0.5 });
        strip4(&mut b.lights, [q(a, -0.07), q(c, -0.07), q(c, 0.07), q(a, 0.07)], c4([0.62, 0.64, 0.60]));
    }
    // ── boxes over the wheels, open to the outside ──
    let shell = part([0.16, 0.17, 0.185], kind::LEATHER, 0.7);
    let lid = TIRE * 2.0 + 0.10;
    let mut m = MeshData::default();
    for &x in s.axles {
        let (w, zo, zi) = (TIRE + 0.14, HW - 0.07, HW - 0.51);
        let v = Vec3::new;
        for (n, q) in [
            (up, [(x - w, lid, zi), (x + w, lid, zi), (x + w, lid, zo), (x - w, lid, zo)]),
            (-Vec3::Z, [(x - w, FLOOR, zi), (x + w, FLOOR, zi), (x + w, lid, zi), (x - w, lid, zi)]),
            (Vec3::X, [(x + w, FLOOR, zi), (x + w, FLOOR, zo), (x + w, lid, zo), (x + w, lid, zi)]),
            (-Vec3::X, [(x - w, FLOOR, zi), (x - w, FLOOR, zo), (x - w, lid, zo), (x - w, lid, zi)]),
        ] {
            strip4(&mut m, q.map(|(x, y, z)| (v(x, y, z), n)), shell);
        }
    }
    both(&mut b.body, &m);
    // ── the driver, in front on the left ──
    let ceiling = 2.46;
    if s.front {
        let hip = Vec3::new(s.x1 - 1.02, FLOOR + 0.80, -0.70);
        let floor = FLOOR + 0.26;
        puff(&mut b.body, Vec3::new(s.x1 - 0.86, FLOOR + 0.13, -0.76), id, Vec3::new(0.72, 0.13, 0.44), 0.02, 1, shell);
        seat(&mut b.body, hip, 0.50, 0.16, &t, true);
        puff(&mut b.body, Vec3::new(hip.x + 0.08, floor + 0.12, hip.z), id, Vec3::new(0.19, 0.13, 0.18), 0.03, 1, t.black);
        let wheel = SteeringWheel { center: hip + Vec3::new(0.46, 0.20, 0.0), radius: 0.225, tilt: 1.02 };
        steering(&mut b.body, &wheel, s.x1 - 0.42, &t);
        b.seats.push(Seat { hip, recline: 0.16, feet: 0.62, floor, ceiling, wheel: Some(wheel), aft: false });
        // The dash: a deep one on the driver's side, a shelf across.
        puff(&mut b.body, Vec3::new(s.x1 - 0.40, 0.98, -0.62), id, Vec3::new(0.17, 0.10, 0.50), 0.05, 2, t.dash);
        puff(&mut b.body, Vec3::new(s.x1 - 0.30, 0.86, 0.0), id, Vec3::new(0.10, 0.07, 1.02), 0.03, 1, t.dash);
        let c = Vec3::new(s.x1 - 0.575, 1.035, hip.z);
        strip4(&mut b.lights, [(c + Vec3::new(0.0, -0.045, -0.16), -Vec3::X), (c + Vec3::new(0.0, -0.045, 0.16), -Vec3::X), (c + Vec3::new(0.02, 0.045, 0.16), -Vec3::X), (c + Vec3::new(0.02, 0.045, -0.16), -Vec3::X)], c4([0.30, 0.42, 0.50]));
        // The half door beside the driver and the wall behind, glazed above.
        let wall = part([0.17, 0.18, 0.195], kind::LEATHER, 0.75);
        puff(&mut b.body, Vec3::new(s.x1 - 1.02, FLOOR + 0.56, -0.27), id, Vec3::new(0.46, 0.55, 0.016), 0.012, 1, wall);
        puff(&mut b.body, Vec3::new(s.x1 - 1.62, FLOOR + 0.75, -0.72), id, Vec3::new(0.018, 0.75, 0.46), 0.014, 1, wall);
        let g = |y: f32, z: f32, n: f32| (Vec3::new(s.x1 - 1.62, y, z), Vec3::X * n);
        for n in [-1.0f32, 1.0] {
            strip4(&mut b.glass, [g(FLOOR + 1.50, -1.18, n), g(FLOOR + 1.50, -0.26, n), g(2.62, -0.26, n), g(2.62, -1.10, n)], part([0.012, 0.016, 0.018], kind::GLASS, 0.35));
        }
        // The ticket machine by the door.
        puff(&mut b.body, Vec3::new(s.x1 - 0.78, 1.28, -0.20), id, Vec3::new(0.08, 0.12, 0.07), 0.02, 1, t.black);
        strip4(&mut b.lights, [(Vec3::new(s.x1 - 0.83, 1.25, -0.128), Vec3::Z), (Vec3::new(s.x1 - 0.73, 1.25, -0.128), Vec3::Z), (Vec3::new(s.x1 - 0.73, 1.36, -0.128), Vec3::Z), (Vec3::new(s.x1 - 0.83, 1.36, -0.128), Vec3::Z)], c4([0.15, 0.45, 0.35]));
    }
    // ── the seats, two and two, clear of the doors ──
    let cloths = [[0.030, 0.055, 0.130], [0.120, 0.030, 0.035], [0.028, 0.095, 0.085], [0.080, 0.050, 0.110]];
    let cloth = part(cloths[(look_hash(b.m) / 5 % 4) as usize], kind::FABRIC, 0.75);
    let first = s.x1 - if s.front { 2.25 } else { 0.75 };
    let last = s.x0 + if s.back { 0.75 } else { 0.70 };
    let rows = ((first - last) / 0.79) as usize;
    let mut places: Vec<(bool, Vec3)> = Vec::new();
    for i in 0..=rows {
        let x = last + i as f32 * 0.79;
        for (side, out) in [(1.0f32, 0.90f32), (-1.0, 0.90), (1.0, 0.46), (-1.0, 0.46)] {
            if side > 0.0 && s.doors.iter().any(|d| (x + 0.12 - d).abs() < DOOR + 0.30) {
                continue;
            }
            let over = s.axles.iter().any(|a| (x + 0.10 - a).abs() < TIRE + 0.38);
            // (Its cushion lies on the lid of the box.)
            let up = if over { lid + 0.16 - FLOOR - 0.47 } else { 0.0 };
            places.push((out > 0.8, Vec3::new(x, FLOOR + 0.47 + up, side * out)));
        }
    }
    for &(_, hip) in &places {
        let aisle = -hip.z.signum();
        bench(&mut b.body, hip, aisle, cloth, shell);
    }
    // Their pedestals, one to a pair (not where a wheel's box carries them).
    for &(outer, hip) in &places {
        if outer && hip.y < lid {
            puff(&mut b.body, Vec3::new(hip.x + 0.10, (FLOOR + hip.y - 0.20) * 0.5, hip.z.signum() * 0.68), id, Vec3::new(0.10, (hip.y - 0.20 - FLOOR) * 0.5, 0.30), 0.02, 1, shell);
        }
    }
    // Those by the windows fill first, spread along the bus.
    let spread = |outer: bool| -> Vec<Vec3> {
        let v: Vec<Vec3> = places.iter().filter(|p| p.0 == outer).map(|p| p.1).collect();
        let n = v.len();
        let step = [7usize, 5, 3, 1].into_iter().find(|k| n % k != 0 || *k == 1).unwrap_or(1);
        (0..n).map(|i| v[i * step % n]).collect()
    };
    for hip in spread(true).into_iter().chain(spread(false)) {
        let feet = 0.40;
        let floor = hip.y - 0.47;
        b.seats.push(Seat { hip, recline: 0.14, feet, floor, ceiling, wheel: None, aft: false });
    }
    // ── poles and the rails under the ceiling ──
    let y1 = 2.62;
    for (i, x) in lines(last + 0.30, first + 0.35, 1.58).into_iter().enumerate() {
        let z = if i % 2 == 0 { 0.30 } else { -0.30 };
        hose(&mut b.body, &[(Vec3::new(x, FLOOR, z), 0.016), (Vec3::new(x, y1, z), 0.016)], 7, false, yellow());
    }
    for d in s.doors {
        for k in [-1.0f32, 1.0] {
            hose(&mut b.body, &[(Vec3::new(d + k * (DOOR + 0.04), FLOOR, HW - 0.26), 0.016), (Vec3::new(d + k * (DOOR + 0.04), y1, HW - 0.26), 0.016)], 7, false, yellow());
        }
    }
    for z in [-0.34f32, 0.34] {
        let c = x1 - if s.front { 2.1 } else { 0.4 };
        hose(&mut b.body, &[(Vec3::new(x0 + 0.5, 2.20, z), 0.015), (Vec3::new(c, 2.20, z), 0.015)], 7, true, yellow());
        // Loops to hold on to.
        for x in lines(x0 + 0.9, c - 0.3, 0.62) {
            hose(&mut b.body, &[(Vec3::new(x, 2.19, z), 0.006), (Vec3::new(x - 0.025, 2.05, z), 0.006), (Vec3::new(x - 0.045, 1.98, z), 0.008), (Vec3::new(x + 0.045, 1.98, z), 0.008), (Vec3::new(x + 0.025, 2.05, z), 0.006), (Vec3::new(x, 2.19, z), 0.006)], 4, false, t.black);
        }
    }
}
