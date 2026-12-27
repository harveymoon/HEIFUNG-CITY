//! [r45-polish] What rolls along the sidewalk and what flies: the delivery
//! robot, the air taxi, the police and the rescue helicopters. (They were
//! blocks at every distance, and the robot is what people meet from two
//! meters.) A robot is pressed of rounded outlines one over the other
//! ([`pressed`]); an aircraft is a [`Hull`] of cross-sections one behind the
//! other, with its windows, doors and stripes laid on it ([`Sheet`]), and
//! wings, fins and blades ([`wing`]).

use super::cab::groove;
use super::marks::letters;
use super::near::*;
use super::skin::*;
use super::*;

const WHITE: [f32; 3] = [0.62, 0.62, 0.60];

// ── the delivery robot ──────────────────────────────────────────────────────

/// Half the robot's length and width, and how round its corners are.
const ROBOT: (f32, f32, f32) = (0.42, 0.27, 0.11);
/// Its wheels: the axles, their radius, their middle from the robot's.
const AXLES: [f32; 3] = [0.28, 0.0, -0.28];
const WHEEL: f32 = 0.10;
const TRACK: f32 = 0.235;
/// Where its lid closes, and its top.
const LID: f32 = 0.40;
const TOP: f32 = 0.60;

/// Rounded rectangles one over the other: `base` is half the length, half
/// the width and the corners' radius; `prof` how high, how far in from that
/// outline, and whether the edge there is sharp. Only the part of the outline
/// ahead of `from`; the top closed where `lid`.
fn pressed(m: &mut MeshData, base: (f32, f32, f32), prof: &[(f32, f32, bool)], n: usize, from: Option<f32>, lid: bool, c: [f32; 4]) {
    use std::f32::consts::FRAC_PI_2;
    let (a, w, r) = base;
    // The outline as the middles of its corners and the ways out of them.
    let mut ring: Vec<(Vec2, Vec2)> = Vec::new();
    for k in 0..4 {
        let s = [Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0), Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0)][k];
        ring.extend((0..=n).map(|i| (s, Vec2::from_angle((k as f32 + i as f32 / n as f32) * FRAC_PI_2))));
    }
    match from {
        // From the straight side at `from` around the front to the other one.
        Some(x) => {
            let q = (n + 1) as i32;
            let cut = |s: f32| (Vec2::new(x / (a - r), s), Vec2::new(0.0, s));
            let around = (-q..q).map(|i| ring[i.rem_euclid(4 * q) as usize]);
            ring = std::iter::once(cut(-1.0)).chain(around).chain(std::iter::once(cut(1.0))).collect();
        }
        None => ring.push(ring[0]),
    }
    let at = |i: usize| -> Vec<Vec3> {
        let (y, d, _) = prof[i];
        let round = (r - d).max(0.004);
        ring.iter().map(|(s, o)| *s * Vec2::new((a - d - round).max(0.0), (w - d - round).max(0.0)) + *o * round).map(|p| Vec3::new(p.x, y, p.y)).collect()
    };
    let flat = |i: usize| Vec2::new(prof[i + 1].0 - prof[i].0, prof[i + 1].1 - prof[i].1).normalize_or(Vec2::Y);
    for i in 0..prof.len() - 1 {
        let na = if i > 0 && !prof[i].2 { (flat(i) + flat(i - 1)).normalize_or(flat(i)) } else { flat(i) };
        let nb = if i + 2 < prof.len() && !prof[i + 1].2 { (flat(i) + flat(i + 1)).normalize_or(flat(i)) } else { flat(i) };
        let row = |k: usize, nn: Vec2| -> Vec<(Vec3, Vec3)> { at(k).into_iter().zip(&ring).map(|(p, (_, o))| (p, Vec3::new(o.x * nn.x, nn.y, o.y * nn.x).normalize_or(Vec3::Y))).collect() };
        grid(m, &[row(i, na), row(i + 1, nb)], c);
    }
    if lid {
        let mut top = at(prof.len() - 1);
        top.pop();
        fan(m, &top, Vec3::Y, c);
    }
}

/// The colors of a robot: its hull its fleet's, the lid light.
fn robot_paint(b: &B, col: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (col, mix(WHITE, [0.30, 0.29, 0.27], 0.06 * b.m.wear as f32))
}

/// The robot from afar.
fn far_robot(b: &mut B, col: [f32; 3]) {
    let (hull, lid) = robot_paint(b, col);
    let (a, w, _) = ROBOT;
    b.ext(&[(-a + 0.05, 0.14), (a - 0.05, 0.14), (a, 0.27), (a, LID), (-a, LID), (-a, 0.27)], w, hull);
    b.ext(&[(-a, LID), (a, LID), (a - 0.03, 0.54), (a - 0.12, TOP), (-a + 0.12, TOP), (-a + 0.03, 0.54)], w - 0.01, lid);
    for x in AXLES {
        b.note_axle(Vec3::new(x, WHEEL, TRACK));
        for s in [-1.0f32, 1.0] {
            b.body.pipe(Vec2::new(x, s * (TRACK + 0.008)), Vec2::Y, 0.07, WHEEL, WHEEL, 6, c4(TIRE));
        }
    }
    b.body.decal(Vec3::new(a + 0.004, 0.338, 0.0), Vec3::Z, Vec3::Y, 0.38, 0.09, Vec3::X, c4(GLOSS_BLACK));
    b.bx((-0.3, TOP + 0.55, 0.2), (0.015, 1.1, 0.015), [0.7, 0.7, 0.7]);
    for s in [-1.0f32, 1.0] {
        b.body.decal(Vec3::new(-0.2, 1.55, 0.2), Vec3::X, Vec3::Y, 0.2, 0.14, Vec3::Z * s, c4(FLAG));
    }
    b.lights.boxed(Vec3::new(-0.3, 1.71, 0.2), Vec3::splat(0.035), 0.0, c4(AMBER));
}

const FLAG: [f32; 3] = [0.80, 0.20, 0.03];
const EYES: [f32; 3] = [0.6, 2.2, 2.6];

/// The robot at any distance.
pub(super) fn robot(b: &mut B, col: [f32; 3]) {
    let accent = at(&b.pal.vehicle_neon, b.m.paint as usize);
    let (a, w, _) = ROBOT;
    match b.near {
        None => far_robot(b, col),
        Some(d) => near_robot(b, d, col),
    }
    let near = b.near.is_some();
    let mut lit = |at: Vec3, half: Vec3, c: [f32; 3]| if near { puff(&mut b.lights, at, ID, half, half.min_element(), 1, c4(c)) } else { b.lights.boxed(at, half * 2.0, 0.0, c4(c)) };
    // Its eyes, the lamp behind, a line of its company's light on the lid.
    for s in [-1.0f32, 1.0] {
        lit(Vec3::new(a + 0.005, 0.345, s * 0.095), Vec3::new(0.004, 0.015, 0.034), EYES);
        lit(Vec3::new(0.0, 0.452, s * (w - 0.003)), Vec3::new(0.20, 0.006, 0.004), accent);
    }
    lit(Vec3::new(-a - 0.001, 0.33, 0.0), Vec3::new(0.004, 0.010, 0.12), TAIL);
    b.underglow(0.9, 0.32, mul(accent, 0.35));
}

fn near_robot(b: &mut B, d: NearDetail, col: [f32; 3]) {
    let close = d.close();
    let n = if close { 6 } else { 3 };
    let (hull, lid) = robot_paint(b, col);
    let (hull, lid) = (part(hull, kind::PAINT, 1.0), part(lid, kind::PAINT, 1.0));
    let trim = part(TRIM, kind::TRIM, 1.0);
    let black = part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0);
    let v = Vec3::new;
    let m = &mut b.body;
    // The floor between the wheels, the skirt over them, the hull, the seam,
    // the lid.
    pressed(m, (0.35, 0.185, 0.07), &[(0.118, 0.05, false), (0.126, 0.015, false), (0.150, 0.0, false), (0.245, 0.0, false)], n, None, false, trim);
    fan(m, &[v(0.29, 0.119, 0.13), v(-0.29, 0.119, 0.13), v(-0.29, 0.119, -0.13), v(0.29, 0.119, -0.13)], -Vec3::Y, trim);
    pressed(m, ROBOT, &[(0.240, 0.13, true), (0.214, 0.040, false), (0.214, 0.022, false), (0.224, 0.005, false), (0.246, 0.0, true)], n, None, false, trim);
    pressed(m, ROBOT, &[(0.246, 0.0, true), (0.249, 0.0035, false), (0.262, 0.0035, false), (0.300, 0.0, false), (LID - 0.010, 0.0, false), (LID - 0.006, 0.004, true)], n, None, false, hull);
    pressed(m, ROBOT, &[(LID - 0.006, 0.004, true), (LID - 0.004, 0.012, true), (LID + 0.002, 0.012, true)], n, None, false, GAP);
    let dome = [(LID + 0.002, 0.012, true), (LID + 0.003, 0.002, false), (LID + 0.009, 0.0, false), (0.47, 0.003, false), (0.520, 0.014, false), (0.556, 0.034, false), (0.580, 0.064, false), (0.593, 0.105, false), (TOP, 0.16, false)];
    pressed(m, ROBOT, &dome, n, None, true, lid);
    // The black glass around its front, cameras and lamps behind it.
    pressed(m, ROBOT, &[(0.294, 0.0, true), (0.2965, -0.0035, false), (0.3835, -0.0035, false), (0.386, 0.0, true)], n, Some(0.20), false, black);
    let lens = |m: &mut MeshData, at: Vec3, dir: Vec3, r: f32| {
        turned(m, at, dir, &[(0.0, r, true), (0.004, r, false), (0.005, r * 0.82, true), (0.002, r * 0.62, false)], if close { 14 } else { 8 }, part([0.10, 0.10, 0.11], kind::ALLOY, 1.0));
        turned(m, at, dir, &[(0.0025, r * 0.66, false), (0.0045, r * 0.40, false), (0.0052, 0.0, false)], if close { 14 } else { 8 }, black);
    };
    lens(m, v(0.4235, 0.340, 0.0), Vec3::X, 0.021);
    for s in [-1.0f32, 1.0] {
        lens(m, v(0.16, 0.356, s * 0.269), Vec3::Z * s, 0.012);
        lens(m, v(-0.27, 0.356, s * 0.269), Vec3::Z * s, 0.012);
        letters(m, v(-0.055, 0.327, s * 0.2708), Vec3::Z * s, 0.30, 0.044, "COURIER", WHITE);
        // The rockers its wheels hang on.
        for pts in [&[(0.28, 0.100), (0.215, 0.150), (0.140, 0.172), (0.065, 0.150), (0.0, 0.100)][..], &[(-0.28, 0.100), (-0.235, 0.145), (-0.16, 0.176)][..]] {
            hose(m, &pts.iter().map(|(x, y)| (v(*x, *y, s * 0.193), 0.013)).collect::<Vec<_>>(), if close { 8 } else { 5 }, true, part([0.16, 0.16, 0.17], kind::ALLOY, 0.8));
        }
    }
    if close {
        // The lid's lock and hinges, a grip sunk in it, a label at the back.
        puff(m, v(0.395, 0.424, 0.0), ID, v(0.006, 0.010, 0.030), 0.004, 1, trim);
        for z in [-0.12f32, 0.12] {
            puff(m, v(-0.422, 0.402, z), ID, v(0.008, 0.016, 0.026), 0.005, 1, trim);
        }
        puff(m, v(0.06, 0.5995, 0.0), ID, v(0.022, 0.0025, 0.066), 0.002, 1, trim);
        puff(m, v(-0.4215, 0.285, 0.0), ID, v(0.0015, 0.018, 0.052), 0.001, 1, part([0.60, 0.60, 0.55], kind::ROUGH, 1.0));
    }
    // The flag on its whip, a lamp on top.
    let whip: Vec<(Vec3, f32)> = [(0.572, 0.0050), (0.9, 0.0045), (1.3, 0.0038), (1.70, 0.0030)].map(|(y, r)| (v(-0.300 - 0.010 * (y - 0.572f32).powi(2), y, 0.2), r)).to_vec();
    hose(m, &whip, if close { 6 } else { 4 }, true, part([0.50, 0.50, 0.50], kind::ALLOY, 1.0));
    turned(m, v(-0.300, 0.570, 0.2), Vec3::Y, &[(0.0, 0.020, false), (0.012, 0.018, false), (0.022, 0.010, true), (0.060, 0.008, true), (0.060, 0.0, false)], if close { 12 } else { 6 }, trim);
    let cloth = |y0: f32, y1: f32, lift: f32, c: [f32; 3], m: &mut MeshData| {
        for s in [-1.0f32, 1.0] {
            let rows: Vec<Vec<(Vec3, Vec3)>> = [y0, y1]
                .map(|y| {
                    (0..=6)
                        .map(|i| i as f32 / 6.0)
                        .map(|u| {
                            let (sway, turn) = ((u * 5.2 + 0.4).sin() * 0.014 * u, (u * 5.2 + 0.4).cos() * 0.36 * u);
                            let n = v(-turn, 0.0, 1.0).normalize();
                            (v(-0.308 + 0.205 * u, y - 0.010 * u * u, 0.2 + sway) + n * s * (0.0006 + lift), n * s)
                        })
                        .collect()
                })
                .to_vec();
            grid(m, &rows, part(c, kind::FABRIC, 1.0));
        }
    };
    cloth(1.48, 1.62, 0.0, FLAG, m);
    cloth(1.535, 1.565, 0.0008, WHITE, m);
    puff(&mut b.lights, v(-0.313, 1.712, 0.2), ID, v(0.012, 0.014, 0.012), 0.011, 1, c4(AMBER));
    for x in AXLES {
        for s in [1.0f32, -1.0] {
            b.own_wheel(v(x, WHEEL, s * TRACK), WHEEL, robot_wheel(close, s));
        }
    }
}

/// A robot's wheel about its own middle, its outer face toward `s` z.
fn robot_wheel(close: bool, s: f32) -> MeshData {
    let mut m = MeshData::default();
    let sides = if close { 28 } else { 12 };
    let out = Vec3::Z * s;
    turned(&mut m, Vec3::ZERO, out, &[(-0.033, 0.064, true), (-0.033, 0.086, false), (-0.026, WHEEL, false), (0.026, WHEEL, false), (0.033, 0.086, false), (0.033, 0.068, true), (0.024, 0.064, true)], sides, part(TIRE, kind::TIRE, 1.0));
    turned(&mut m, Vec3::ZERO, out, &[(-0.030, 0.0, true), (-0.030, 0.064, true)], sides, part(TRIM, kind::TRIM, 0.6));
    turned(&mut m, Vec3::ZERO, out, &[(0.024, 0.066, true), (0.020, 0.050, false), (0.026, 0.026, false), (0.031, 0.020, true), (0.034, 0.012, false), (0.035, 0.0, false)], sides, part([0.44, 0.45, 0.47], kind::ALLOY, 1.0));
    // Holes around the hub, and blocks of tread.
    for i in 0..5 {
        let a = i as f32 * std::f32::consts::TAU / 5.0;
        let at = out * 0.0236 + Vec3::new(a.cos(), a.sin(), 0.0) * 0.044;
        let hole: Vec<Vec3> = (0..if close { 10 } else { 5 }).map(|k| k as f32 / if close { 10.0 } else { 5.0 } * std::f32::consts::TAU).map(|t| at + Vec3::new(t.cos(), t.sin(), 0.0) * 0.0105 + out * 0.0008).collect();
        fan(&mut m, &hole, out, GAP);
    }
    if close {
        for i in 0..18 {
            let a = i as f32 * std::f32::consts::TAU / 18.0;
            for z in [-0.013f32, 0.013] {
                let a = a + if z > 0.0 { std::f32::consts::TAU / 36.0 } else { 0.0 };
                puff(&mut m, Vec3::new(a.cos() * WHEEL, a.sin() * WHEEL, z), glam::Quat::from_rotation_z(a), Vec3::new(0.0028, 0.0095, 0.0115), 0.002, 1, part(TIRE, kind::TIRE, 1.0));
            }
        }
    }
    m
}

// ── hulls and wings ─────────────────────────────────────────────────────────

/// An aircraft's body by its cross-sections: its top, its foot and half its
/// width along `x`, each section an oval as square as `e`.
struct Hull {
    top: Curve,
    foot: Curve,
    wide: Curve,
    ends: (f32, f32),
    e: f32,
}

impl Hull {
    /// From `(x, foot, top, half width)` keys from the tail to the nose.
    fn new(keys: &[(f32, f32, f32, f32)], e: f32) -> Hull {
        let of = |f: fn(&(f32, f32, f32, f32)) -> f32| Curve::new(&keys.iter().map(|k| (k.0, f(k))).collect::<Vec<_>>());
        Hull { foot: of(|k| k.1), top: of(|k| k.2), wide: of(|k| k.3), ends: (keys[0].0, keys[keys.len() - 1].0), e }
    }

    /// The middle, half the height and half the width of the section at `x`.
    fn section(&self, x: f32) -> (f32, f32, f32) {
        let (t, f) = (self.top.at(x), self.foot.at(x));
        ((t + f) * 0.5, ((t - f) * 0.5).max(0.01), self.wide.at(x).max(0.01))
    }

    /// How far `p` is outside (seen from the middle of its section).
    fn d(&self, p: Vec3) -> f32 {
        let (y, h, w) = self.section(p.x.clamp(self.ends.0, self.ends.1));
        let q = Vec2::new(p.y - y, p.z);
        let l = q.length();
        let r = ((q.x.abs() / h).powf(self.e) + (q.y.abs() / w).powf(self.e)).powf(1.0 / self.e);
        let over = if r < 1e-3 { -h.min(w) } else { l - l / r };
        over.max(p.x - self.ends.1).max(self.ends.0 - p.x)
    }

    /// The place at `x` where a ray from the middle at `t` around from the
    /// right (a quarter turn is the top) comes out.
    fn at(&self, x: f32, t: f32) -> Vec3 {
        let (y, h, w) = self.section(x);
        let (s, c) = t.sin_cos();
        let k = |v: f32| v.signum() * v.abs().powf(2.0 / self.e);
        Vec3::new(x, y + h * k(s), w * k(c).max(0.0))
    }

    /// The right half between the angles `a` and `b` at the sections `xs`.
    fn skin(&self, m: &mut MeshData, xs: &[f32], (a, b): (f32, f32), n: usize, c: [f32; 4]) {
        let d = |p: Vec3| self.d(p);
        let skin = Skin { d: &d };
        let rows: Vec<Vec<(Vec3, Vec3)>> = xs
            .iter()
            .map(|x| {
                (0..=n)
                    .map(|i| self.at(*x, lerp(a, b, i as f32 / n as f32)))
                    .map(|p| {
                        let q = skin.normal(p + Vec3::X * (if p.x > self.ends.1 - 0.01 { -0.004 } else if p.x < self.ends.0 + 0.01 { 0.004 } else { 0.0 }));
                        (p, if p.z < 1e-4 { q.with_z(0.0).normalize_or(q) } else { q })
                    })
                    .collect()
            })
            .collect();
        grid(m, &rows, c);
    }
}

/// A wing, a fin or a blade: at each place `(leading edge, chord back from
/// it, half its thickness)` a rounded nose and a thin tail, its faces toward
/// `up` and away from it, both its ends closed.
fn wing(m: &mut MeshData, at: &[(Vec3, Vec3, f32)], up: Vec3, c: [f32; 4]) {
    const U: [(f32, f32); 5] = [(0.0, 0.0), (0.05, 0.62), (0.25, 1.0), (0.62, 0.72), (1.0, 0.10)];
    let ring: Vec<(f32, f32)> = U.iter().copied().chain(U.iter().skip(1).rev().map(|(u, t)| (*u, -*t))).chain([U[0]]).collect();
    let place = |s: usize, k: usize| at[s].0 + at[s].1 * ring[k].0 + up * at[s].2 * ring[k].1;
    let n = ring.len();
    let rows: Vec<Vec<(Vec3, Vec3)>> = (0..at.len())
        .map(|s| {
            (0..n)
                .map(|k| {
                    let along = place((s + 1).min(at.len() - 1), k) - place(s.saturating_sub(1), k);
                    let (p, q) = (place(s, if k == 0 { n - 2 } else { k - 1 }), place(s, if k + 1 == n { 1 } else { k + 1 }));
                    let out = (q - p).cross(along).normalize_or(up);
                    let mid = at[s].0 + at[s].1 * 0.4;
                    let at_ = place(s, k);
                    (at_, if out.dot(at_ - mid) < 0.0 { -out } else { out })
                })
                .collect()
        })
        .collect();
    grid(m, &rows, c);
    for (row, out) in [(&rows[0], at[0].0 - at[1].0), (&rows[at.len() - 1], at[at.len() - 1].0 - at[at.len() - 2].0)] {
        fan(m, &row[..n - 1].iter().map(|v| v.0).collect::<Vec<_>>(), out.normalize_or(Vec3::Y), c);
    }
}

/// Everything laid on the right side of a hull and mirrored to the left.
struct Dress<'a> {
    hull: &'a Hull,
    skin: &'a Skin<'a>,
    cell: f32,
    half: MeshData,
}

impl<'a> Dress<'a> {
    fn side(&self) -> Sheet<'a> {
        let (a, b) = self.hull.ends;
        Sheet::side(self.skin, 1.6, lines(a, b, self.cell), flat_rows(lines(0.4, 3.0, self.cell)))
    }

    /// The front view `(z, y)`.
    fn front(&self) -> Sheet<'a> {
        let x = self.hull.ends.1 + 0.3;
        Sheet::new(self.skin, move |q| (Vec3::new(x, q.y, q.x), -Vec3::X), lines(0.0, 1.0, self.cell), flat_rows(lines(0.4, 3.0, self.cell)))
    }

    fn panel(&mut self, sheet: &Sheet, ring: &[Pt], c: [f32; 4], lift: f32) {
        sheet.panel(&mut self.half, &dense(ring, self.cell), c, lift, None, false);
    }

    /// A window with its seal around it.
    fn window(&mut self, sheet: &Sheet, ring: &[Pt]) {
        let ring = dense(ring, self.cell);
        sheet.panel(&mut self.half, &ring, part(GLASS, kind::GLASS, 1.0), 0.008, None, false);
        sheet.band(&mut self.half, &ring, 0.022, part(RUBBER, kind::TRIM, 1.0), 0.0095);
    }

    /// The gap around a door.
    fn door(&mut self, sheet: &Sheet, ring: &[(f32, f32)]) {
        let q = rounded(&ring.iter().map(|(x, y)| pt(*x, *y)).collect::<Vec<_>>(), &[0.09]);
        let path: Vec<Vec2> = q.iter().chain(q.first()).map(|p| p.q).collect();
        groove(sheet, &mut self.half, &path);
    }

    /// `text` around `(x, y)` on both sides, readable on both.
    fn letters(&self, m: &mut MeshData, (x, y): (f32, f32), (w, h): (f32, f32), text: &str, c: [f32; 3]) {
        for s in [-1.0f32, 1.0] {
            let mut one = MeshData::default();
            letters(&mut one, Vec3::new(x, y, 0.0), Vec3::Z * s, w, h, text, c);
            for i in 0..one.positions.len() {
                let p = self.skin.hit(Vec3::new(one.positions[i][0], one.positions[i][1], 1.6), -Vec3::Z);
                let n = self.skin.normal(p);
                let (p, n) = (p + n * 0.010, n);
                one.positions[i] = [p.x, p.y, p.z * s];
                one.normals[i] = [n.x, n.y, n.z * s];
            }
            m.append(&one);
        }
    }
}

fn ring(p: &[(f32, f32)], r: f32) -> Vec<Pt> {
    rounded(&p.iter().map(|(x, y)| pt(*x, *y)).collect::<Vec<_>>(), &[r])
}

/// A landing skid on the right: a tube, turned up at the front, on two bows.
fn skid(m: &mut MeshData, (x0, x1): (f32, f32), z: f32, r: f32, bows: &[(f32, f32, f32)], n: usize, c: [f32; 4]) {
    let v = Vec3::new;
    let tube = [v(x1 + 0.42, r + 0.26, z), v(x1 + 0.28, r + 0.10, z), v(x1 + 0.10, r + 0.015, z), v(x1 - 0.10, r, z), v(x0, r, z)];
    hose(m, &tube.map(|p| (p, r)), n, true, c);
    for &(x, y, inner) in bows {
        hose(m, &[(0.0, 1.0), (0.12, 0.92), (0.45, 0.62), (0.80, 0.20), (1.0, 0.0)].map(|(t, up)| (v(x, r + (y - r) * (1.0 - up), lerp(z, inner, t)), r * 0.85)), n, true, c);
    }
}

// ── the helicopters ─────────────────────────────────────────────────────────

/// An air ambulance (white with red) or a police helicopter (dark with white),
/// drawn after a light twin with a shrouded tail rotor. The main rotor turns
/// by itself ([`super::rotor_mesh`]).
pub(super) fn helicopter(b: &mut B, d: NearDetail, col: [f32; 3]) {
    let close = d.close();
    let (cell, n) = if close { (0.10, 12) } else { (0.26, 5) };
    let rescue = b.m.paint == 3;
    let v = Vec3::new;
    let paint = part(col, kind::PAINT, 1.0);
    let trim = part(TRIM, kind::TRIM, 1.0);
    let metal = part([0.30, 0.30, 0.31], kind::ALLOY, 0.9);
    let hull = Hull::new(&[(-2.30, 1.78, 2.14, 0.17), (-1.75, 1.34, 2.32, 0.54), (-1.10, 0.76, 2.42, 0.88), (-0.40, 0.56, 2.48, 0.95), (1.20, 0.55, 2.42, 0.95), (1.85, 0.60, 2.14, 0.84), (2.35, 0.76, 1.70, 0.56), (2.62, 0.95, 1.36, 0.26), (2.70, 1.08, 1.18, 0.06)], 2.7);
    let dist = |p: Vec3| hull.d(p);
    let skin = Skin { d: &dist };
    let mut xs = lines(-2.30, 2.35, cell);
    xs.extend([2.46, 2.55, 2.62, 2.67, 2.70]);
    let mut w = Dress { hull: &hull, skin: &skin, cell, half: MeshData::default() };
    let quarter = std::f32::consts::FRAC_PI_2;
    hull.skin(&mut w.half, &xs, (-quarter, quarter), n * 2, paint);
    let (side, front) = (w.side(), w.front());
    // ── a stripe from the nose up onto the boom, and the word on it ──
    let (stripe, word, ink) = if rescue { ([0.52, 0.016, 0.014], "AIR RESCUE", WHITE) } else { (WHITE, "POLICE", [0.016, 0.024, 0.070]) };
    let band = |k: f32| -> Vec<(f32, f32)> { [(2.56, 1.06), (1.90, 1.02), (0.90, 1.00), (-0.10, 1.03), (-0.90, 1.22), (-1.60, 1.60), (-2.20, 1.92)].iter().map(|(x, y)| (*x, y + k * lerp(0.055, 0.125, step(2.56, 1.4, *x)) * lerp(1.0, 0.55, step(-0.4, -2.2, *x)))).collect() };
    let mut line: Vec<(f32, f32)> = band(-1.0);
    line.extend(band(1.0).into_iter().rev());
    w.panel(&side, &ring(&line, 0.0), part(stripe, kind::PAINT, 1.0), 0.004);
    // ── glass ──
    w.window(&side, &ring(&[(1.34, 1.36), (2.06, 1.32), (2.10, 1.46), (1.92, 1.82), (1.66, 2.06), (1.34, 2.16)], 0.07));
    w.window(&side, &ring(&[(0.18, 1.38), (1.08, 1.37), (1.08, 2.17), (0.18, 2.20)], 0.11));
    w.window(&side, &ring(&[(-1.02, 1.50), (-0.14, 1.40), (-0.14, 2.18), (-0.90, 2.10)], 0.11));
    w.window(&front, &ring(&[(0.030, 1.33), (0.34, 1.34), (0.56, 1.52), (0.62, 1.80), (0.52, 2.06), (0.26, 2.20), (0.030, 2.22)], 0.05));
    w.window(&front, &ring(&[(0.09, 0.86), (0.28, 0.88), (0.36, 1.10), (0.09, 1.13)], 0.04));
    // ── doors, a grip on each ──
    w.door(&side, &[(1.27, 0.74), (1.95, 0.80), (2.16, 1.26), (2.16, 1.48), (1.96, 1.88), (1.68, 2.14), (1.27, 2.24)]);
    w.door(&side, &[(-0.05, 0.72), (1.18, 0.72), (1.18, 2.24), (-0.05, 2.27)]);
    for x in [1.36, 0.10] {
        let (p, _) = side.at(Vec2::new(x, 1.27));
        puff(&mut w.half, p + v(0.0, 0.0, 0.014), ID, v(0.065, 0.013, 0.010), 0.008, 1, trim);
    }
    // The rail the door slides on.
    super::face::rail(&side, &mut w.half, &[Vec2::new(-1.25, 1.31), Vec2::new(-0.12, 1.31)], 0.035, -0.004, 0.012, metal);
    // ── engines, with an exhaust each ──
    let cowl = Hull::new(&[(-2.05, 2.30, 2.44, 0.12), (-1.60, 2.20, 2.66, 0.40), (-0.70, 2.20, 2.82, 0.52), (0.10, 2.20, 2.80, 0.46), (0.52, 2.30, 2.62, 0.28), (0.70, 2.38, 2.48, 0.08)], 2.6);
    let mut cx = lines(-2.05, 0.52, cell);
    cx.extend([0.60, 0.66, 0.70]);
    cowl.skin(&mut w.half, &cx, (0.0, quarter), n, paint);
    hose(&mut w.half, &[(v(-1.10, 2.62, 0.30), 0.13), (v(-1.62, 2.64, 0.34), 0.125), (v(-1.86, 2.67, 0.39), 0.120)], if close { 14 } else { 8 }, false, metal);
    fan(&mut w.half, &(0..10).map(|i| i as f32 * std::f32::consts::TAU / 10.0).map(|t| v(-1.80, 2.665 + 0.112 * t.sin(), 0.378 + 0.112 * t.cos())).collect::<Vec<_>>(), -Vec3::X, GAP);
    // An intake: a black slot with bars.
    let coat = |p: Vec3| cowl.d(p);
    let coat = Skin { d: &coat };
    let engine = Sheet::side(&coat, 1.2, lines(-1.0, 0.4, cell), flat_rows(lines(2.2, 2.9, cell)));
    engine.panel(&mut w.half, &dense(&ring(&[(-0.62, 2.50), (0.02, 2.50), (0.02, 2.68), (-0.62, 2.68)], 0.05), cell), GAP, 0.004, None, false);
    if close {
        for y in [2.535, 2.575, 2.615, 2.655] {
            super::face::rail(&engine, &mut w.half, &[Vec2::new(-0.60, y), Vec2::new(0.0, y)], 0.012, 0.0, 0.010, metal);
        }
    }
    // ── skids ──
    skid(&mut w.half, (-1.35, 1.62), 0.92, 0.042, &[(1.05, 0.62, 0.42), (-0.62, 0.64, 0.42)], if close { 10 } else { 6 }, trim);
    super::face::rail(&side, &mut w.half, &[Vec2::new(-0.05, 0.70), Vec2::new(1.9, 0.72)], 0.05, -0.002, 0.030, trim);
    // ── the lamps on its flanks ──
    both(&mut b.body, &w.half);
    w.letters(&mut b.body, (0.62, 1.005), (1.05, 0.135), word, ink);
    for (s, c) in [(-1.0f32, NAV_RED), (1.0, NAV_GREEN)] {
        puff(&mut b.lights, v(0.2, 1.24, s * 0.965), ID, v(0.050, 0.018, 0.022), 0.012, 1, c4(c));
    }
    puff(&mut b.lights, v(-0.4, 2.84, 0.0), ID, v(0.050, 0.030, 0.040), 0.024, 1, c4(NAV_RED));
    puff(&mut b.lights, v(-TAIL_X - 0.10, 3.30, 0.0), ID, v(0.030, 0.030, 0.026), 0.022, 1, c4(STROBE));
    // ── mast, boom, tail ──
    let m = &mut b.body;
    let sides = if close { 18 } else { 9 };
    turned(m, v(0.0, 2.74, 0.0), Vec3::Y, &[(0.0, 0.26, false), (0.05, 0.17, false), (0.10, 0.09, true), (0.27, 0.075, true), (0.27, 0.0, false)], sides, trim);
    hose(m, &[(v(-1.75, 1.90, 0.0), 0.32), (v(-2.30, 1.95, 0.0), 0.235), (v(-3.2, 1.98, 0.0), 0.200), (v(-5.0, 2.01, 0.0), 0.160), (v(-6.45, 2.05, 0.0), 0.125)], sides, true, paint);
    let hub = v(-TAIL_X + 0.02, 2.30, 0.0);
    turned(m, hub, Vec3::Z, &[(-0.13, 0.475, true), (-0.13, 0.545, false), (-0.07, 0.585, false), (0.07, 0.585, false), (0.13, 0.545, false), (0.13, 0.475, true), (0.05, 0.455, false), (-0.05, 0.455, false), (-0.13, 0.475, true)], sides * 2, paint);
    turned(m, hub, Vec3::Z, &[(-0.10, 0.0, false), (-0.09, 0.09, false), (0.09, 0.09, false), (0.10, 0.0, false)], sides, trim);
    for i in 0..10 {
        let a = i as f32 * std::f32::consts::TAU / 10.0;
        let (r, t) = (v(a.cos(), a.sin(), 0.0), v(-a.sin(), a.cos(), 0.0));
        let chord = t * 0.052 + Vec3::Z * 0.034;
        wing(m, &[(hub + r * 0.08 - chord * 0.5, chord, 0.006), (hub + r * 0.452 - chord * 0.5, chord, 0.004)], chord.cross(r).normalize(), trim);
    }
    // The fin over it and the small one under it.
    let back = v(-1.0, 0.0, 0.0);
    wing(m, &[(v(-6.62, 2.80, 0.0), back * 0.72, 0.055), (v(-6.79, 3.04, 0.0), back * 0.53, 0.046), (v(-6.88, 3.17, 0.0), back * 0.44, 0.040), (v(-6.94, 3.24, 0.0), back * 0.36, 0.032), (v(-7.00, 3.27, 0.0), back * 0.24, 0.020)], Vec3::Z, paint);
    wing(m, &[(v(-6.72, 1.76, 0.0), back * 0.46, 0.045), (v(-6.88, 1.56, 0.0), back * 0.26, 0.028)], Vec3::Z, paint);
    // A tailplane with a plate at each end, in the stripe's color.
    wing(m, &[(v(-5.30, 2.00, -1.0), back * 0.34, 0.024), (v(-5.24, 2.00, 0.0), back * 0.40, 0.030), (v(-5.30, 2.00, 1.0), back * 0.34, 0.024)], Vec3::Y, paint);
    for s in [-1.0f32, 1.0] {
        wing(m, &[(v(-5.30, 1.72, s * 1.02), back * 0.36, 0.016), (v(-5.22, 2.02, s * 1.02), back * 0.52, 0.020), (v(-5.40, 2.42, s * 1.02), back * 0.34, 0.014)], Vec3::Z, part(stripe, kind::PAINT, 1.0));
    }
    // ── under the nose: the searchlight on its ring ──
    turned(m, v(2.02, 0.62, 0.0), -Vec3::Y, &[(0.0, 0.15, true), (0.05, 0.15, true), (0.05, 0.0, true)], sides, trim);
    let look = v(1.0, -0.22, 0.0).normalize();
    turned(m, v(2.02, 0.43, 0.0) - look * 0.16, look, &[(0.0, 0.0, false), (0.02, 0.10, false), (0.08, 0.145, false), (0.28, 0.155, true), (0.28, 0.135, true), (0.22, 0.12, false)], sides, trim);
    let lens = v(2.02, 0.43, 0.0) + look * 0.10;
    let across = Vec3::Z.cross(look);
    fan(&mut b.lights, &(0..sides).map(|i| i as f32 / sides as f32 * std::f32::consts::TAU).map(|t| lens + Vec3::Z * t.cos() * 0.130 + across * t.sin() * 0.130).collect::<Vec<_>>(), look, c4(HEAD));
    if rescue {
        // A hoist over the right door.
        hose(m, &[(v(0.55, 2.42, 0.60), 0.055), (v(0.55, 2.50, 0.95), 0.050), (v(0.55, 2.47, 1.22), 0.045)], sides, true, trim);
        turned(m, v(0.38, 2.46, 1.10), Vec3::X, &[(0.0, 0.0, false), (0.0, 0.10, true), (0.34, 0.10, true), (0.34, 0.0, false)], sides, metal);
        hose(m, &[(v(0.55, 2.42, 1.22), 0.006), (v(0.55, 2.02, 1.22), 0.006)], 4, true, metal);
        puff(m, v(0.55, 1.98, 1.22), ID, v(0.018, 0.045, 0.018), 0.014, 1, part([0.50, 0.32, 0.02], kind::ROUGH, 1.0));
    } else {
        // The camera ball beside it, and a loudspeaker.
        turned(m, v(1.35, 0.52, 0.0), -Vec3::Y, &[(0.0, 0.10, true), (0.06, 0.16, false), (0.20, 0.18, false), (0.32, 0.12, false), (0.36, 0.0, false)], sides, part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0));
    }
}

/// The main rotor, its hub at the origin.
pub(super) fn rotor() -> MeshData {
    let mut m = MeshData::default();
    let (dark, tip) = (c4([0.045, 0.046, 0.050]), c4([0.50, 0.34, 0.03]));
    for k in 0..4 {
        let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        let (r, t) = (Vec3::new(c, 0.0, s), Vec3::new(-s, 0.0, c));
        let blade = |x: f32, chord: f32, thick: f32| (r * x - t * chord * 0.3 - Vec3::Y * 0.0016 * x * x, t * chord, thick);
        hose(&mut m, &[(r * 0.08, 0.055), (r * 0.42, 0.050), (r * 0.62, 0.038)], 6, true, c4(TRIM));
        wing(&mut m, &[blade(0.55, 0.12, 0.022), blade(0.95, 0.29, 0.020), blade(2.6, 0.29, 0.016), blade(4.55, 0.29, 0.013)], Vec3::Y, dark);
        wing(&mut m, &[blade(4.55, 0.29, 0.013), blade(4.90, 0.28, 0.012), blade(5.10, 0.16, 0.006)], Vec3::Y, tip);
    }
    turned(&mut m, Vec3::Y * -0.10, Vec3::Y, &[(0.0, 0.0, false), (0.0, 0.11, true), (0.12, 0.13, false), (0.20, 0.09, false), (0.23, 0.0, false)], 12, c4(TRIM));
    m
}

// ── the air taxi ────────────────────────────────────────────────────────────

/// Where its four fans stand.
const FANS: (f32, f32) = (2.25, 2.1);

pub(super) fn air_taxi(b: &mut B, d: NearDetail, col: [f32; 3]) {
    let close = d.close();
    let (cell, n) = if close { (0.09, 12) } else { (0.24, 6) };
    let accent = at(&b.pal.vehicle_neon, b.m.paint as usize);
    let v = Vec3::new;
    let paint = part(col, kind::PAINT, 1.0);
    let dark = part(mul(col, 0.55), kind::PAINT, 1.0);
    let trim = part(TRIM, kind::TRIM, 1.0);
    let hull = Hull::new(&[(-1.78, 1.12, 1.26, 0.20), (-1.45, 0.76, 1.58, 0.52), (-0.95, 0.57, 1.80, 0.73), (-0.20, 0.53, 1.87, 0.80), (0.60, 0.54, 1.83, 0.80), (1.20, 0.58, 1.58, 0.70), (1.60, 0.68, 1.28, 0.48), (1.84, 0.82, 1.08, 0.22), (1.92, 0.92, 1.00, 0.06)], 2.6);
    let dist = |p: Vec3| hull.d(p);
    let skin = Skin { d: &dist };
    let mut xs = lines(-1.78, 1.60, cell);
    xs.extend([1.70, 1.78, 1.84, 1.89, 1.92]);
    let mut w = Dress { hull: &hull, skin: &skin, cell, half: MeshData::default() };
    let quarter = std::f32::consts::FRAC_PI_2;
    hull.skin(&mut w.half, &xs, (-quarter, quarter), n * 2, paint);
    let (side, front) = (w.side(), w.front());
    // Dark along the foot, glass all around over the waist.
    w.panel(&side, &ring(&[(-1.42, 0.86), (-1.02, 0.66), (1.22, 0.66), (1.62, 0.80), (1.62, 0.84), (1.10, 0.80), (-0.98, 0.80), (-1.42, 0.94)], 0.0), dark, 0.004);
    w.window(&side, &ring(&[(0.10, 1.17), (1.14, 1.12), (1.18, 1.24), (0.86, 1.52), (0.52, 1.66), (0.10, 1.69)], 0.07));
    w.window(&side, &ring(&[(-1.12, 1.30), (-0.94, 1.19), (0.0, 1.17), (0.0, 1.69), (-0.72, 1.66), (-1.06, 1.50)], 0.07));
    w.window(&front, &ring(&[(0.022, 1.15), (0.34, 1.16), (0.52, 1.32), (0.55, 1.50), (0.40, 1.66), (0.022, 1.74)], 0.05));
    w.door(&side, &[(-0.98, 0.72), (0.05, 0.72), (0.05, 1.75), (-0.98, 1.72)]);
    w.door(&side, &[(0.05, 0.72), (1.05, 0.72), (1.24, 1.10), (1.24, 1.26), (0.90, 1.57), (0.05, 1.75)]);
    for x in [-0.86, 0.16] {
        let (p, _) = side.at(Vec2::new(x, 1.06));
        puff(&mut w.half, p + v(0.0, 0.0, 0.012), ID, v(0.060, 0.012, 0.009), 0.007, 1, trim);
    }
    skid(&mut w.half, (-1.35, 1.10), 0.70, 0.036, &[(0.80, 0.60, 0.36), (-0.80, 0.62, 0.36)], if close { 10 } else { 6 }, trim);
    both(&mut b.body, &w.half);
    w.letters(&mut b.body, (0.05, 0.945), (0.95, 0.10), "AIR TAXI", if Vec3::from(col).dot(Vec3::new(0.3, 0.5, 0.2)) > 0.25 { [0.03, 0.03, 0.035] } else { WHITE });
    // A line of light along the waist.
    let mut line = MeshData::default();
    super::face::rail(&side, &mut line, &lines(-1.30, 1.40, 0.18).into_iter().map(|x| Vec2::new(x, 0.845 + 0.02 * x * x * 0.3)).collect::<Vec<_>>(), 0.022, -0.002, 0.006, c4(accent));
    both(&mut b.lights, &line);
    // ── the fans on their arms ──
    let sides = if close { 40 } else { 18 };
    for (sx, sz) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let hub = v(sx * FANS.0, 1.50, sz * FANS.1);
        let m = &mut b.body;
        // (From the edge of the roof to the ring.)
        let (root, tip) = (v(sx * 0.62, 1.66, sz * 0.34), v(sx * (FANS.0 - 0.66), 1.60, sz * (FANS.1 - 0.62)));
        let nose = v(0.17, 0.0, 0.0);
        wing(m, &[(root + nose * 1.5, -nose * 3.0, 0.062), (root.lerp(tip, 0.5) + nose, -nose * 2.0, 0.050), (tip + nose, -nose * 2.0, 0.044)], Vec3::Y, dark);
        turned(m, hub - Vec3::Y * 0.06, Vec3::Y, &[(0.0, 0.875, true), (0.0, 0.905, true), (0.02, 0.955, false), (0.13, 0.985, false), (0.25, 0.972, false), (0.31, 0.930, false), (0.30, 0.885, false), (0.20, 0.862, false), (0.0, 0.875, true)], sides, paint);
        turned(m, hub, Vec3::Y, &[(-0.10, 0.0, false), (-0.09, 0.09, false), (0.08, 0.11, false), (0.16, 0.06, false), (0.18, 0.0, false)], sides / 2, trim);
        for i in 0..6 {
            let a = i as f32 * std::f32::consts::TAU / 6.0 + 0.3 * sx * sz;
            let (r, t) = (v(a.cos(), 0.0, a.sin()), v(-a.sin(), 0.0, a.cos()) * sx * sz);
            let blade = |x: f32, chord: f32, pitch: f32| (hub + r * x - (t * pitch.cos() - Vec3::Y * pitch.sin()) * chord * 0.5 + Vec3::Y * 0.06, (t * pitch.cos() - Vec3::Y * pitch.sin()) * chord, 0.008);
            let along = [blade(0.09, 0.10, 0.60), blade(0.45, 0.15, 0.36), blade(0.84, 0.11, 0.22)];
            wing(m, if close { &along } else { &along[1..] }, Vec3::Y, trim);
            if i % 2 == 0 {
                hose(m, &[(hub + r * 0.08 - Vec3::Y * 0.05, 0.016), (hub + r * 0.875 - Vec3::Y * 0.04, 0.014)], 5, false, trim);
            }
        }
        puff(&mut b.lights, hub + v(sx * 0.67, 0.20, sz * 0.67), ID, v(0.034, 0.030, 0.034), 0.024, 1, c4(accent));
    }
    for (s, c) in [(-1.0f32, NAV_RED), (1.0, NAV_GREEN)] {
        puff(&mut b.lights, v(-0.1, 1.76, s * 0.52), ID, v(0.050, 0.016, 0.020), 0.012, 1, c4(c));
    }
    puff(&mut b.lights, v(-1.79, 1.22, 0.0), ID, v(0.022, 0.034, 0.034), 0.020, 1, c4(STROBE));
    puff(&mut b.lights, v(1.86, 0.93, 0.0), ID, v(0.040, 0.034, 0.110), 0.022, 1, c4(HEAD));
}
