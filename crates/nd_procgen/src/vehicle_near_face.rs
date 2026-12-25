//! [r45-cars] The fronts and backs of the near cars: four of each, their
//! bumpers, grilles, lamps, plates and badges, all invented. Which a car
//! wears comes from its variant ([`super::form::Form::face`],
//! [`super::form::Form::tail_no`]), so cars in a line do not share a face.
//!
//! A lamp close up is a bowl let into the body: a dark housing, reflectors
//! or lenses, a line of light, and a clear (or red) cover flush with the
//! metal. What glows is in the `lights` mesh, as on every other model.

use super::coach::Kit;
use super::near::*;
use super::skin::*;
use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// A lamp's outline in the unrolled view, side by side.
#[derive(Clone, Default)]
pub(super) struct Lamp {
    /// Inner corner to outer corner.
    pub top: Vec<Vec2>,
    /// Down the outer end, without its corners.
    pub outer: Vec<Vec2>,
    /// Outer corner to inner corner.
    pub low: Vec<Vec2>,
    /// Up the inner end, without its corners.
    pub inner: Vec<Vec2>,
}

impl Lamp {
    fn ring(&self) -> Vec<Pt> {
        self.top.iter().chain(&self.outer).chain(&self.low).chain(&self.inner).map(|q| pt(q.x, q.y)).collect()
    }

    /// The outline drawn in by `d`.
    fn drawn_in(&self, d: f32) -> Vec<Vec2> {
        inset(&self.ring().iter().map(|p| p.q).collect::<Vec<_>>(), d)
    }

    /// A point inside: `s` from the inner to the outer end, `t` from the
    /// lower to the upper edge.
    fn at(&self, s: f32, t: f32) -> Vec2 {
        let on = |v: &[Vec2], s: f32| -> Vec2 {
            let x = s.clamp(0.0, 1.0) * (v.len() - 1) as f32;
            let i = (x as usize).min(v.len() - 2);
            v[i].lerp(v[i + 1], x - i as f32)
        };
        let mut low = self.low.clone();
        low.reverse();
        on(&low, s).lerp(on(&self.top, s), t)
    }

    /// Its height at `s`.
    fn tall(&self, s: f32) -> f32 {
        self.at(s, 1.0).distance(self.at(s, 0.0))
    }
}

/// A closed outline drawn in by `d` all the way around.
pub(super) fn inset(q: &[Vec2], d: f32) -> Vec<Vec2> {
    let mut q = q.to_vec();
    if area(&q) < 0.0 {
        q.reverse();
    }
    let n = q.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (q[(i + n - 1) % n], q[i], q[(i + 1) % n]);
            let s = (b - a).normalize_or_zero().perp() + (c - b).normalize_or_zero().perp();
            let l = s.length();
            if l < 0.3 { b } else { b + s / l * (d / (l * 0.5)).min(d * 1.8) }
        })
        .collect()
}

/// Where a horizontal (`flat`) or upright line at `at` runs inside an
/// outline: its widest stretch.
fn span(ring: &[Pt], at: f32, flat: bool) -> Option<(f32, f32)> {
    let n = ring.len();
    let g = |q: Vec2| if flat { (q.y, q.x) } else { (q.x, q.y) };
    let mut x: Vec<f32> = (0..n)
        .filter_map(|i| {
            let (a, b) = (g(ring[i].q), g(ring[(i + 1) % n].q));
            ((a.0 > at) != (b.0 > at)).then(|| a.1 + (at - a.0) / (b.0 - a.0) * (b.1 - a.1))
        })
        .collect();
    x.sort_by(f32::total_cmp);
    x.chunks_exact(2).map(|c| (c[0], c[1])).max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
}

/// What fills an opening.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fill {
    /// Bars across, so far apart.
    Bars(f32),
    /// Upright bars.
    Upright(f32),
    /// A mesh of thin slats both ways.
    Mesh(f32),
    /// Left dark.
    Dark,
}

/// An opening in a bumper.
pub(super) struct Opening {
    pub ring: Vec<Pt>,
    pub depth: f32,
    pub fill: Fill,
    pub bars: [f32; 4],
    /// A frame around it.
    pub frame: Option<[f32; 4]>,
}

fn chrome() -> [f32; 4] {
    part(CHROME, kind::CHROME, 1.0)
}

/// Clear glass or plastic: how much of what is behind it it holds back.
pub(super) fn cover(c: [f32; 3], a: f32) -> [f32; 4] {
    part(c, kind::LENS, a)
}

impl Opening {
    /// Cut through the middle line where it reaches over it.
    fn halves(&self) -> Vec<Pt> {
        let mut out = Vec::new();
        for p in &self.ring {
            out.push(*p);
        }
        // An edge on the middle line is no edge of the opening.
        let n = out.len();
        for i in 0..n {
            if out[i].q.x.abs() < 1e-4 && out[(i + 1) % n].q.x.abs() < 1e-4 {
                out[i].hem = false;
            }
        }
        out
    }

    pub fn draw(&self, sheet: &Sheet, m: &mut MeshData, close: bool, seg: f32) {
        let ring = dense(&self.halves(), seg);
        let dark = part(GRILLE, kind::TRIM, 0.22);
        if !close {
            sheet.panel(m, &ring, part(GRILLE, kind::GLOSS_BLACK, 0.5), 0.0015, None, false);
            return;
        }
        sheet.panel(m, &ring, dark, -self.depth, None, false);
        walls(sheet, m, &ring, 0.012, self.depth, plastic(0.4));
        let (lo, hi) = ring.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |r, p| (r.0.min(p.q), r.1.max(p.q)));
        let bar = |m: &mut MeshData, flat: bool, at: f32, w: f32, back: f32| {
            let Some((a, b)) = span(&ring, at, flat) else { return };
            let (a, b) = (if a < 1e-3 { a } else { a + 0.003 }, b - 0.003);
            if b - a < 0.03 {
                return;
            }
            let n = ((b - a) / 0.09).ceil().max(1.0) as usize;
            let path: Vec<Vec2> = (0..=n).map(|i| lerp(a, b, i as f32 / n as f32)).map(|v| if flat { Vec2::new(v, at) } else { Vec2::new(at, v) }).collect();
            rail(sheet, m, &path, w, -back - 0.018, -back, self.bars);
        };
        let rows = |pitch: f32, a: f32, b: f32| -> Vec<f32> {
            let n = ((b - a) / pitch).round().max(1.0) as usize;
            (1..n).map(|i| lerp(a, b, i as f32 / n as f32)).collect()
        };
        match self.fill {
            Fill::Bars(p) => {
                for y in rows(p, lo.y, hi.y) {
                    bar(m, true, y, p * 0.36, 0.010);
                }
            }
            Fill::Upright(p) => {
                for a in rows(p, lo.x - p * 0.5, hi.x) {
                    bar(m, false, a, p * 0.34, 0.010);
                }
            }
            Fill::Mesh(p) => {
                for y in rows(p, lo.y, hi.y) {
                    bar(m, true, y, 0.0055, 0.014);
                }
                for a in rows(p * 1.7, lo.x, hi.x) {
                    bar(m, false, a, 0.0055, 0.017);
                }
            }
            Fill::Dark => {}
        }
        if let Some(c) = self.frame {
            // Around it, but not along the middle line.
            let n = ring.len();
            let start = (0..n).find(|&i| !ring[(i + n - 1) % n].hem && ring[i].hem).unwrap_or(0);
            let closed = ring.iter().all(|p| p.hem);
            let mut path = Vec::new();
            for j in 0..n + usize::from(closed) {
                let p = ring[(start + j) % n];
                path.push(p.q);
                if !p.hem {
                    break;
                }
            }
            rail(sheet, m, &path, 0.013, -0.010, 0.005, c);
        }
    }
}

/// The walls of an opening: from `lo` to `hi` deep, facing its middle.
pub(super) fn walls(s: &Sheet, m: &mut MeshData, out: &[Pt], lo: f32, hi: f32, c: [f32; 4]) {
    let n = out.len();
    let mid = out.iter().map(|p| p.q).sum::<Vec2>() / n as f32;
    for i in 0..n {
        if !out[i].hem {
            continue;
        }
        let (a, b) = (s.at(out[i].q), s.at(out[(i + 1) % n].q));
        let toward = s.at((out[i].q + out[(i + 1) % n].q) * 0.5 + (mid - out[i].q).normalize_or_zero() * 0.01).0;
        let e = (b.0 - a.0).normalize_or_zero();
        let mut inw = a.1.cross(e).normalize_or_zero();
        if inw.dot(toward - a.0) < 0.0 {
            inw = -inw;
        }
        strip4(m, [(a.0 - a.1 * lo, inw), (b.0 - b.1 * lo, inw), (b.0 - b.1 * hi, inw), (a.0 - a.1 * hi, inw)], c);
    }
}

/// A bar laid along `path` of a sheet: `w` wide, its face `hi` off the
/// skin, its foot at `lo`.
pub(super) fn rail(s: &Sheet, m: &mut MeshData, path: &[Vec2], w: f32, lo: f32, hi: f32, c: [f32; 4]) {
    let n = path.len();
    if n < 2 {
        return;
    }
    let pn: Vec<(Vec3, Vec3)> = path.iter().map(|&q| s.at(q)).collect();
    let rings: Vec<([Vec3; 4], Vec3)> = (0..n)
        .map(|i| {
            let (p, nn) = pn[i];
            let t = (pn[(i + 1).min(n - 1)].0 - pn[i.saturating_sub(1)].0).normalize_or(Vec3::X);
            let b = nn.cross(t).normalize_or(Vec3::Y);
            ([p + nn * lo - b * w * 0.5, p + nn * hi - b * w * 0.34, p + nn * hi + b * w * 0.34, p + nn * lo + b * w * 0.5], b)
        })
        .collect();
    for i in 0..n - 1 {
        let ((a, ab), (b, bb)) = (&rings[i], &rings[i + 1]);
        let (na, nb) = (pn[i].1, pn[i + 1].1);
        let side = |v: Vec3, n: Vec3, k: f32| (v * k + n * 0.35).normalize_or(n);
        let face = |v: Vec3, n: Vec3, k: f32| (n + v * k * 0.35).normalize_or(n);
        strip4(m, [(a[0], side(*ab, na, -1.0)), (b[0], side(*bb, nb, -1.0)), (b[1], side(*bb, nb, -1.0)), (a[1], side(*ab, na, -1.0))], c);
        strip4(m, [(a[1], face(*ab, na, -1.0)), (b[1], face(*bb, nb, -1.0)), (b[2], face(*bb, nb, 1.0)), (a[2], face(*ab, na, 1.0))], c);
        strip4(m, [(a[2], side(*ab, na, 1.0)), (b[2], side(*bb, nb, 1.0)), (b[3], side(*bb, nb, 1.0)), (a[3], side(*ab, na, 1.0))], c);
    }
    for (r, out) in [(&rings[0].0, pn[0].0 - pn[1].0), (&rings[n - 1].0, pn[n - 1].0 - pn[n - 2].0)] {
        let o = out.normalize_or_zero();
        strip4(m, [(r[0], o), (r[1], o), (r[2], o), (r[3], o)], c);
    }
}

/// A flat round light facing `out`.
pub(super) fn dot(m: &mut MeshData, at: Vec3, out: Vec3, r: f32, sides: usize, c: [f32; 3]) {
    let u = if out.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = (u - out * u.dot(out)).normalize();
    let v = out.cross(u);
    let ring: Vec<Vec3> = (0..sides).map(|i| i as f32 / sides as f32 * TAU).map(|t| at + (u * t.cos() + v * t.sin()) * r).collect();
    fan(m, &ring, out, c4(c));
}

/// A lens in a bezel with the light behind it, around `c`, looking `out`.
pub(super) fn projector(m: &mut MeshData, lights: &mut MeshData, c: Vec3, out: Vec3, r: f32, lit: [f32; 3]) {
    turned(m, c, out, &[(-0.02, r * 1.42, false), (0.016, r * 1.36, true), (0.018, r * 1.16, true), (0.002, r, false)], 18, part([0.30, 0.31, 0.33], kind::CHROME, 0.8));
    turned(m, c, out, &[(0.002, r, false), (0.010, r * 0.86, false), (0.016, r * 0.60, false), (0.019, r * 0.30, false), (0.020, 0.0, false)], 16, part([0.10, 0.11, 0.13], kind::CHROME, 0.9));
    dot(lights, c + out * 0.0212, out, r * 0.62, 12, lit);
}

/// A reflector: a faceted bright bowl with a bulb in it.
pub(super) fn bowl(m: &mut MeshData, lights: &mut MeshData, c: Vec3, out: Vec3, r: f32, lit: [f32; 3]) {
    let prof: Vec<(f32, f32, bool)> = [(0.006, 1.10), (0.0, 1.0), (-0.018, 0.86), (-0.032, 0.62), (-0.040, 0.32), (-0.042, 0.10)].iter().map(|&(a, b)| (a, b * r, true)).collect();
    turned(m, c, out, &prof, 12, part([0.80, 0.81, 0.84], kind::CHROME, 0.9));
    turned(m, c - out * 0.042, out, &[(0.0, 0.009, false), (0.026, 0.008, true), (0.030, 0.0, false)], 8, part([0.5, 0.5, 0.52], kind::ALLOY, 0.8));
    dot(lights, c - out * 0.010, out, r * 0.34, 10, lit);
}

/// A thin line of light along `path` of the drawing, `deep` under the skin.
pub(super) fn tube(s: &Sheet, lights: &mut MeshData, path: &[Vec2], r: f32, deep: f32, c: [f32; 3]) {
    let pts: Vec<(Vec3, f32)> = path
        .iter()
        .map(|&q| {
            let (p, n) = s.at(q);
            (p - n * deep, r)
        })
        .collect();
    hose(lights, &pts, 5, true, c4(c));
}

/// A plate on a sheet at `q`: its frame, its bracket, and a face the paint
/// shader writes the car's number on. It leans with the skin behind it and
/// stands clear of it all over.
pub(super) fn plate(s: &Sheet, m: &mut MeshData, q: Vec2, back: bool, look: u64) {
    let (p, n) = s.at(q);
    let ahead = Vec3::X * n.x.signum();
    let (w, h) = (0.44f32, 0.112f32);
    let skin = |at: Vec3, out: Vec3| s.skin.hit(at + out * 0.20, -out);
    let (low, top) = (skin(p - Vec3::Y * h * 0.5, ahead), skin(p + Vec3::Y * h * 0.5, ahead));
    let lean = ((top.x - low.x) / (top.y - low.y).max(0.02)).clamp(-0.3, 0.3);
    let out = Vec3::new(ahead.x, -ahead.x * lean, 0.0).normalize();
    let up = (Vec3::Y - out * out.y).normalize();
    let right = up.cross(out);
    let mut lift = 0.0f32;
    for (u, v) in (0..15).map(|i| ((i % 3) as f32 * 0.5 - 0.5, (i / 3) as f32 * 0.25 - 0.5)) {
        let at = p + right * (u * w) + up * (v * h);
        lift = lift.max((skin(at, out) - at).dot(out));
    }
    plate_at(m, p + out * (lift + if back { 0.006 } else { 0.012 }), out, (w, h), look);
}

/// A plate by itself, `size` wide and high around `c`, looking `out`: its
/// frame, and the face the shader writes on.
pub(super) fn plate_at(m: &mut MeshData, c: Vec3, out: Vec3, (w, h): (f32, f32), look: u64) {
    let up = (Vec3::Y - out * out.y).normalize();
    let right = up.cross(out);
    let rot = glam::Quat::from_mat3(&glam::Mat3::from_cols(out, up, -right));
    puff(m, c - out * 0.004, rot, Vec3::new(0.007, h * 0.5 + 0.008, w * 0.5 + 0.008), 0.004, 1, plastic(0.9));
    let face = c + out * 0.0045;
    // Its own drawing coordinates, for the shader.
    let base = m.positions.len() as u32;
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let p = face + right * ((u - 0.5) * w) + up * ((v - 0.5) * h);
        push(m, p, out, part([u, v, (look % 3) as f32], kind::PLATE, 1.0));
    }
    // (`right`, `up` and `out` are a right-handed set: this side faces out.)
    m.indices.extend([0, 1, 2, 0, 2, 3].map(|j| base + j));
}

/// A small invented badge: one of five shapes in a ring.
pub(super) fn badge(s: &Sheet, m: &mut MeshData, q: Vec2, r: f32, look: u64) {
    let (p, n) = s.at(q);
    let up = (Vec3::Y - n * n.y).normalize();
    let right = up.cross(n);
    let c = chrome();
    let sides = [3usize, 4, 5, 6, 8][(look / 7 % 5) as usize];
    let at = |t: f32, r: f32, h: f32| p + n * h + right * (t.cos() * r * 1.35) + up * (t.sin() * r);
    // A ring of round wire, and a faceted shape in it.
    let wire: Vec<(Vec3, f32)> = (0..=18).map(|i| i as f32 / 18.0 * TAU).map(|t| (at(t, r, 0.003), 0.0028)).collect();
    hose(m, &wire, 5, false, c);
    let turn = (look / 35 % 2) as f32 * std::f32::consts::PI / sides as f32 + FRAC_PI_2;
    let top = p + n * 0.007;
    for i in 0..sides {
        let (t0, t1) = (turn + i as f32 / sides as f32 * TAU, turn + (i + 1) as f32 / sides as f32 * TAU);
        let (a, b) = (at(t0, r * 0.72, 0.001), at(t1, r * 0.72, 0.001));
        let f = (b - a).cross(top - a).normalize_or(n);
        let f = if f.dot(n) < 0.0 { -f } else { f };
        strip4(m, [(a, f), (b, f), (top, f), (top, f)], c);
    }
}

/// An invented model name in small raised letters on the tail, laid along
/// the metal.
fn script(k: &mut Kit, a: f32, y: f32) {
    use crate::logo::{sign_line, Ink, Paint};
    const NAMES: [&str; 12] = ["VELA", "ORBIT S", "KITE 2", "MARO", "TAZU", "SOLEN", "NIMO XE", "HARU", "ELVANE", "LYRA GT", "PICO", "TOVAR"];
    let mut text = MeshData::default();
    let ink = Paint { brand: CHROME, deep: CHROME, accent: CHROME, light: CHROME, dark: CHROME };
    sign_line(&mut text, Vec3::ZERO, Vec3::X, Vec3::Z, 0.16, 0.026, None, NAMES[(k.look / 11 % 12) as usize], &ink, Ink::Brand);
    // (Satin: a mirror's letters would vanish into what they reflect.)
    for c in &mut text.colors {
        *c = part([0.60, 0.61, 0.63], kind::ALLOY, 1.0);
    }
    super::kit::press(&mut k.whole, text, 1.0, 0.0025, |q| k.wrap.at(Vec2::new(a - q.x, y + q.y)));
}

// ── fronts ──────────────────────────────────────────────────────────────────

/// One of the fronts.
pub(super) struct Front {
    no: u8,
    /// Bottom of the bumper and top of its face on the middle line.
    y0: f32,
    y1: f32,
    /// Height at which the bumper meets the fender at the wheel arch.
    pub cut: f32,
    pub lamp: Lamp,
    openings: Vec<Opening>,
    pockets: Vec<Opening>,
    plate: f32,
    cheap: bool,
    upscale: bool,
}

impl Front {
    pub fn of(k: &Kit, m: &VehicleModel) -> Front {
        let f = k.f;
        let CarDims { fx, hw, tall, hood, r, .. } = f.d;
        let (y0, y1) = (f.sill.at(fx), hood - 0.075);
        let y = |t: f32| lerp(y0, y1, t);
        let w = hw / 0.89;
        let (cheap, upscale) = (m.class == VehicleClass::Cheap, m.class == VehicleClass::Expensive);
        let big = if tall { 1.3 } else { 1.0 };
        // ── the lamp: under the brow from `ai` around the corner, its lower
        // edge by height under the brow ──
        let (ai, reach, slant, low): (f32, f32, f32, &[(f32, f32)]) = match f.face {
            0 => (0.46, 0.56, 0.05, &[(0.0, 0.055), (0.22, 0.088), (0.62, 0.118), (0.86, 0.112), (1.0, 0.060)]),
            1 => (0.47, 0.42, 0.0, &[(0.0, 0.108), (0.5, 0.124), (0.88, 0.120), (1.0, 0.095)]),
            2 => (0.40, 0.50, 0.03, &[(0.0, 0.042), (0.55, 0.058), (1.0, 0.050)]),
            _ => (0.45, 0.38, 0.0, &[(0.0, 0.165), (0.45, 0.172), (0.85, 0.160), (1.0, 0.125)]),
        };
        let (ai, ao) = (ai * w, k.g.along(fx - reach));
        let brow = |a: f32| k.brow(a).y;
        let n = if k.close { 9 } else { 4 };
        let depth = Curve::new(low);
        let top: Vec<Vec2> = (0..=n).map(|i| lerp(ai, ao, i as f32 / n as f32)).map(|a| Vec2::new(a, brow(a) - 0.001)).collect();
        let bottom: Vec<Vec2> = (0..=n)
            .rev()
            .map(|i| {
                let s = i as f32 / n as f32;
                // The lower edge starts farther out and ends earlier.
                let a = lerp(ai + slant, ao - 0.05, s);
                Vec2::new(a, brow(a) - depth.at(s) * big)
            })
            .collect();
        let lamp = Lamp { top, outer: vec![], low: bottom, inner: vec![] };
        // ── openings from the middle line, and pockets ──
        let mid = |t0: f32, t1: f32, top_w: f32, low_w: f32| -> Vec<Pt> {
            let ring = [open(0.0, y(t0)), pt(low_w * w, y(t0)), pt(top_w * w, y(t1)), pt(0.0, y(t1))];
            let mut r = rounded(&[pt(0.0, y(t0)), ring[1], ring[2], open(0.0, y(t1))], &[0.0, 0.028, 0.028, 0.0]);
            let l = r.len();
            r[l - 1].hem = false;
            r
        };
        let hole = |a: [f32; 4], t: [f32; 2], round: f32| -> Vec<Pt> { rounded(&[pt(a[0] * w, y(t[0])), pt(a[1] * w, y(t[0])), pt(a[2] * w, y(t[1])), pt(a[3] * w, y(t[1]))], &[round]) };
        let bright = if upscale { chrome() } else { part(GLOSS_BLACK, kind::GLOSS_BLACK, 0.9) };
        let black = part(GLOSS_BLACK, kind::GLOSS_BLACK, 0.8);
        let o = |ring: Vec<Pt>, fill: Fill, bars: [f32; 4], frame: Option<[f32; 4]>| Opening { ring, depth: 0.055, fill, bars, frame };
        let (openings, pockets, plate) = match f.face {
            0 => (
                vec![o(mid(0.44, 0.93, 0.40, 0.31), Fill::Bars(0.036), bright, (!cheap).then(chrome)), o(mid(0.08, 0.23, 0.40, 0.46), Fill::Mesh(0.026), black, None)],
                vec![o(hole([0.63, 0.80, 0.76, 0.66], [0.12, 0.40], 0.02), Fill::Dark, black, Some(black))],
                y(0.335),
            ),
            1 => (
                vec![o(mid(0.80, 0.92, 0.42, 0.41), Fill::Dark, black, upscale.then(chrome)), o(mid(0.10, 0.44, 0.46, 0.55), Fill::Mesh(0.030), black, None)],
                vec![],
                y(0.60),
            ),
            2 => (
                vec![o(mid(0.09, 0.27, 0.52, 0.46), Fill::Bars(0.030), black, None)],
                vec![o(hole([0.62, 0.86, 0.90, 0.60], [0.36, 0.56], 0.03), Fill::Dark, black, None)],
                y(0.45),
            ),
            _ => (
                vec![o(mid(0.40, 0.95, 0.35, 0.37), if m.paint % 2 == 0 { Fill::Upright(0.040) } else { Fill::Mesh(0.034) }, bright, Some(chrome())), o(mid(0.08, 0.21, 0.44, 0.48), Fill::Mesh(0.026), black, None)],
                vec![o(hole([0.60, 0.84, 0.82, 0.63], [0.12, 0.31], 0.025), Fill::Dark, black, None)],
                y(0.31),
            ),
        };
        let cut = (r + f.arch * 0.60).min(lamp.low[0].y - 0.015);
        Front { no: f.face, y0, y1, cut, lamp, openings, pockets, plate, cheap, upscale }
    }

    /// The bumper with its openings, from the wheel arch's front foot
    /// (`arch` runs up from it to the cut) around to the middle.
    pub fn draw(&self, k: &mut Kit, paint: [f32; 4], foot: f32, arch: &[Vec2]) {
        let g = k.g;
        let CarDims { ax_f, fx, .. } = k.f.d;
        let l = &self.lamp;
        let mut p = vec![pt(0.0, self.y0), pt(0.4, self.y0 + 0.004), pt(0.75, self.y0 + 0.012), pt(g.along(ax_f + k.f.arch + 0.10), foot)];
        p.extend(arch.iter().map(|v| pt(g.along(v.x), v.y)));
        p.extend(l.low.iter().map(|q| pt(q.x, q.y)));
        p.extend(l.inner.iter().map(|q| pt(q.x, q.y)));
        p.push(pt(l.top[0].x, l.top[0].y));
        for i in (1..7).rev() {
            let a = l.top[0].x * i as f32 / 7.0;
            p.push(pt(a, k.brow(a).y));
        }
        p.push(open(0.0, k.brow(0.0).y));
        // The middle openings, notched in from the middle line downward.
        for o in &self.openings {
            let mut h = o.ring.clone();
            h.reverse();
            let n = h.len();
            for (i, q) in h.iter().enumerate() {
                p.push(if i + 1 == n { open(q.q.x, q.q.y) } else { pt(q.q.x, q.q.y) });
            }
        }
        let holes: Vec<Vec<Pt>> = self.pockets.iter().map(|o| o.ring.clone()).collect();
        for part in carve(&p, &holes) {
            let out = dense(&part, k.seg);
            k.wrap.panel(&mut k.body, &out, paint, 0.0, k.hem, false);
        }
        for o in self.openings.iter().chain(&self.pockets) {
            o.draw(&k.wrap, &mut k.body, k.close, k.seg);
        }
        // The lip under it, black plastic standing out a little.
        let (a1, h) = (g.along(fx - 0.30), if self.cheap || k.f.d.tall { 0.24 } else { 0.05 } * (self.y1 - self.y0));
        let h = if self.openings.iter().any(|o| o.ring.iter().any(|q| q.q.y < self.y0 + h + 0.01)) { 0.028 } else { h };
        let lip = [pt(0.0, self.y0 + 0.003), pt(0.75, self.y0 + 0.015), pt(a1, foot + 0.004), pt(a1 - 0.05, foot + h * 0.8), pt(0.7, self.y0 + 0.012 + h), Pt { hem: false, ..pt(0.0, self.y0 + h) }];
        k.wrap.panel(&mut k.body, &dense(&lip, k.seg), plastic(0.9), 0.004, k.close.then_some(Hem::lip(0.003, 0.004, None)), false);
        plate(&k.wrap, &mut k.whole, Vec2::new(0.0, self.plate), false, k.look);
        if k.close {
            let y = match self.no {
                0 | 3 => lerp(self.y0, self.y1, 0.965),
                1 => lerp(self.y0, self.y1, 0.86),
                _ => lerp(self.y0, self.y1, 0.84),
            };
            badge(&k.wrap, &mut k.whole, Vec2::new(0.0, y), if self.no == 1 { 0.026 } else { 0.030 }, k.look);
        }
        self.lamps(k);
    }

    fn lamps(&self, k: &mut Kit) {
        let l = &self.lamp;
        let ring = dense(&l.ring(), k.seg);
        // Lit as on the other models: the headlamp's white.
        let white = HEAD;
        if !k.close {
            k.wrap.panel(&mut k.body, &ring, part([0.22, 0.23, 0.25], kind::CHROME, 0.7), 0.001, None, false);
            let lit: Vec<Pt> = l.drawn_in(l.tall(0.5) * 0.20).iter().map(|q| open(q.x, q.y)).collect();
            k.wrap.panel(&mut k.lights, &dense(&lit, 0.3), c4(white), 0.005, None, false);
            return;
        }
        let deep = 0.075;
        let house = part([0.030, 0.031, 0.034], kind::GLOSS_BLACK, 0.45);
        k.wrap.panel(&mut k.body, &ring, house, -deep, None, false);
        walls(&k.wrap, &mut k.body, &ring, 0.010, deep, part([0.055, 0.056, 0.060], kind::GLOSS_BLACK, 0.6));
        let drl = [2.1, 2.25, 2.5];
        // What is inside, by design.
        match (self.no, self.cheap) {
            (_, true) => {
                // One big faceted bowl with a bulb, and an amber corner.
                let r = l.tall(0.36) * 0.44;
                self.bowl(k, l.at(0.36, 0.5), r, white);
                self.amber(k, 0.84);
            }
            (0, _) => {
                self.projector(k, l.at(0.36, 0.54), 0.034, white);
                self.projector(k, l.at(0.62, 0.56), 0.037, white);
                // A line of light along the lower edge, turned up at the end.
                let path = l.drawn_in(0.013);
                self.edge(k, &path, l.at(0.02, 0.0), l.at(0.97, 0.8), drl);
            }
            (1, _) => {
                self.projector(k, l.at(0.30, 0.42), 0.036, white);
                self.bowl(k, l.at(0.62, 0.44), 0.040, white);
                let path = (0..=8).map(|i| l.at(0.05 + 0.90 * i as f32 / 8.0, 0.88)).collect::<Vec<_>>();
                tube(&k.wrap, &mut k.lights, &path, 0.0055, 0.016, drl);
                self.amber(k, 0.88);
            }
            (2, _) => {
                // Four small square cells, and a line across the nose.
                for i in 0..4 {
                    let q = l.at(0.18 + 0.19 * i as f32, 0.40);
                    self.cell(k, q, 0.015, white);
                }
                let path = (0..=8).map(|i| l.at(0.03 + 0.94 * i as f32 / 8.0, 0.88)).collect::<Vec<_>>();
                tube(&k.wrap, &mut k.lights, &path, 0.004, 0.012, drl);
            }
            _ => {
                // Two round eyes in rings of light, one over the other's side.
                for (s, t) in [(0.29, 0.56), (0.68, 0.52)] {
                    let r = l.tall(s) * 0.30;
                    self.projector(k, l.at(s, t), r * 0.72, white);
                    self.ring(k, l.at(s, t), r, drl);
                }
            }
        }
        k.wrap.panel(&mut k.glass, &ring, cover([0.02, 0.022, 0.025], 0.05), -0.0015, None, false);
        // Fog lamps in the pockets.
        if self.no >= 2 {
            for o in &self.pockets {
                let c = o.ring.iter().map(|p| p.q).sum::<Vec2>() / o.ring.len() as f32;
                self.bowl(k, c, 0.034, mul(white, 0.55));
            }
        }
        if self.no == 2 && self.upscale {
            // The line of light goes on across the nose.
            let a1 = l.top[0].x - 0.012;
            let y = |a: f32| k.brow(a).y - 0.030;
            let path: Vec<Vec2> = (0..=6).map(|i| a1 * i as f32 / 6.0).map(|a| Vec2::new(a, y(a))).collect();
            let c = part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0);
            rail(&k.wrap, &mut k.body, &path, 0.016, -0.004, 0.0015, c);
            rail(&k.wrap, &mut k.lights, &path, 0.005, -0.004, 0.0025, c4(mul(drl, 0.8)));
        }
    }

    /// Where a lamp's part at `q` stands: `deep` behind the cover, and the
    /// way it looks (mostly ahead).
    fn seat(&self, k: &Kit, q: Vec2, deep: f32) -> (Vec3, Vec3) {
        let (p, n) = k.wrap.at(q);
        let out = Vec3::new(1.0, 0.0, 0.0) * 0.75 + n * 0.45;
        (p - n * deep, out.normalize())
    }

    fn projector(&self, k: &mut Kit, q: Vec2, r: f32, lit: [f32; 3]) {
        let (c, out) = self.seat(k, q, 0.050);
        projector(&mut k.body, &mut k.lights, c, out, r, lit);
    }

    fn bowl(&self, k: &mut Kit, q: Vec2, r: f32, lit: [f32; 3]) {
        let (c, out) = self.seat(k, q, 0.028);
        bowl(&mut k.body, &mut k.lights, c, out, r, lit);
    }

    /// A small square cell.
    fn cell(&self, k: &mut Kit, q: Vec2, r: f32, lit: [f32; 3]) {
        let (c, out) = self.seat(k, q, 0.030);
        turned(&mut k.body, c, out, &[(0.010, r * 1.6, true), (0.0, r * 1.1, true), (-0.010, r * 0.4, true)], 4, part([0.55, 0.56, 0.60], kind::CHROME, 0.8));
        dot(&mut k.lights, c + out * 0.001, out, r, 4, lit);
    }

    fn ring(&self, k: &mut Kit, q: Vec2, r: f32, lit: [f32; 3]) {
        let (c, out) = self.seat(k, q, 0.026);
        let u = (Vec3::Y - out * out.y).normalize();
        let v = out.cross(u);
        let pts: Vec<(Vec3, f32)> = (0..=18).map(|i| i as f32 / 18.0 * TAU).map(|t| (c + (u * t.cos() + v * t.sin()) * r * 1.16, 0.0042)).collect();
        hose(&mut k.lights, &pts, 5, false, c4(lit));
    }

    /// The turn signal in the outer end.
    fn amber(&self, k: &mut Kit, s: f32) {
        let l = &self.lamp;
        // Narrow ribs of amber plastic, stepped back one behind the other.
        for i in 0..4 {
            let (s0, s1) = (lerp(s, 0.97, i as f32 / 4.0), lerp(s, 0.97, (i as f32 + 0.78) / 4.0));
            let ring: Vec<Pt> = [(s0, 0.24), (s1, 0.26), (s1, 0.68), (s0, 0.70)].iter().map(|&(s, t)| l.at(s, t)).map(|q| open(q.x, q.y)).collect();
            k.wrap.panel(&mut k.body, &dense(&ring, k.seg), part([0.36, 0.105, 0.010], kind::GLOSS_BLACK, 0.75), -0.026 + 0.004 * (i % 2) as f32, None, false);
        }
    }

    /// A line of light along the outline drawn in, from near `a` to near `b`.
    fn edge(&self, k: &mut Kit, ring: &[Vec2], a: Vec2, b: Vec2, lit: [f32; 3]) {
        let near = |q: Vec2| (0..ring.len()).min_by(|&i, &j| ring[i].distance(q).total_cmp(&ring[j].distance(q))).unwrap_or(0);
        let (i, j) = (near(a), near(b));
        let n = ring.len();
        let walk = |i: usize, j: usize| -> Vec<Vec2> { (0..=(j + n - i) % n).map(|k| ring[(i + k) % n]).collect() };
        let (p, q) = (walk(i, j), walk(j, i));
        // The way along the lower edge.
        let low = |v: &[Vec2]| v.iter().map(|q| q.y - k.brow(q.x).y).sum::<f32>() / v.len() as f32;
        let path = if low(&p) < low(&q) { p } else { q };
        tube(&k.wrap, &mut k.lights, &path, 0.005, 0.016, lit);
    }
}

// ── backs ───────────────────────────────────────────────────────────────────

/// One of the backs.
pub(super) struct Tail {
    no: u8,
    /// Bottom of the bumper, its cut to the quarter panel at the arch, the
    /// lower edge of the lid.
    y0: f32,
    pub cut: f32,
    lid: f32,
    /// Half the lid's width (as `a` from the front).
    al: f32,
    pub lamp: Lamp,
    plate: f32,
    cheap: bool,
    upscale: bool,
}

impl Tail {
    pub fn of(k: &Kit, m: &VehicleModel) -> Tail {
        let f = k.f;
        let g = k.g;
        let CarDims { rx, hw, rear_top, r, .. } = f.d;
        let trunk = matches!(m.body, BodyType::Sedan | BodyType::Coupe);
        let w = hw / 0.89;
        let y0 = f.sill.at(rx);
        let y1 = rear_top + 0.03;
        let y = |t: f32| lerp(y0, y1, t);
        // The lamp by design: its inner end from the middle, how far around
        // the corner it reaches, its lower and upper edge (inner, corner,
        // outer).
        let (inner, reach, low, high): (f32, f32, [f32; 3], [f32; 3]) = match f.tail_no {
            // Wide and slim.
            0 => (0.36, 0.30, [0.70, 0.68, 0.72], [0.86, 0.88, 0.87]),
            // A block, higher outside.
            1 => (0.50, 0.24, [0.62, 0.60, 0.64], [0.86, 0.89, 0.90]),
            // Slim, joined by a band across the lid.
            2 => (0.44, 0.34, [0.73, 0.72, 0.75], [0.87, 0.88, 0.88]),
            // Upright at the corner.
            _ => (0.60, 0.17, [0.48, 0.47, 0.50], [0.88, 0.90, 0.91]),
        };
        let lid = y(if trunk { 0.52 } else { 0.42 });
        let (ai, ao) = (g.rear(inner * w), g.along(rx + reach));
        let ac = g.along(rx + 0.42) + 0.33;
        let n = if k.close { 8 } else { 4 };
        // Inner end to outer end; the corner's height at the corner.
        let line = |v: [f32; 3], under: f32| -> Vec<Vec2> {
            let c = Curve::new(&[(-ai, v[0]), (-ac, v[1]), (-ao, v[2])]);
            (0..=n).map(|i| lerp(ai, ao, i as f32 / n as f32)).map(|a| Vec2::new(a, y(c.at(-a)).min(k.brow(a).y - under))).collect()
        };
        let top = line(high, 0.010);
        let mut bottom = line(low, 0.07);
        bottom.reverse();
        let lamp = Lamp { top, outer: vec![], low: bottom, inner: vec![] };
        let cut = (r + f.arch * 0.55).min(lamp.low[0].y - 0.03);
        Tail { no: f.tail_no, y0, cut, lid: lid.min(lamp.low[n].y - 0.02), al: ai, lamp, plate: if trunk && f.tail_no != 1 { y(0.62) } else { y(0.36) }, cheap: m.class == VehicleClass::Cheap, upscale: m.class == VehicleClass::Expensive }
    }

    /// Bumper, lid and what stands over the lamps. `arch` runs from the
    /// cut down to the arch's rear foot.
    pub fn draw(&self, k: &mut Kit, paint: [f32; 4], foot: f32, arch: &[Vec2]) {
        let g = k.g;
        let rx = k.f.d.rx;
        let (end, l) = (g.end(), &self.lamp);
        let n = l.top.len();
        // ── the bumper ──
        let mut p: Vec<Pt> = arch.iter().map(|v| pt(g.along(v.x), v.y)).collect();
        // (Behind the arch, however short the tail.)
        let heel = arch.last().map_or(rx + 0.45, |v| v.x.min(rx + 0.47) - 0.02);
        p.extend([pt(g.along(heel), foot), pt(g.rear(0.6), self.y0), open(end, self.y0), pt(end, self.lid), pt(self.al, self.lid)]);
        // Up the lid's side to the lamp, and along under it.
        p.extend(l.low.iter().rev().map(|q| pt(q.x, q.y)));
        k.wrap.panel(&mut k.body, &dense(&p, k.seg), paint, 0.0, k.hem, false);
        // ── the lid's face ──
        let mut p = vec![pt(end, self.lid), open(end, k.brow(end).y)];
        p[0].hem = false;
        for i in 1..7 {
            let a = lerp(end, self.al, i as f32 / 7.0);
            p.push(open(a, k.brow(a).y));
        }
        p.push(pt(self.al, k.brow(self.al).y));
        p.push(pt(self.al, self.lid));
        k.wrap.panel(&mut k.body, &dense(&p, k.seg), paint, 0.0, k.hem, false);
        // ── over the lamp ──
        let mut p: Vec<Pt> = l.top.iter().map(|q| pt(q.x, q.y)).collect();
        p[n - 1].hem = false;
        for i in 0..=6 {
            let a = lerp(l.top[n - 1].x, l.top[0].x, i as f32 / 6.0);
            p.push(open(a, k.brow(a).y));
        }
        let e = p.len();
        p[e - 1].hem = true;
        k.wrap.panel(&mut k.body, &dense(&p, k.seg), paint, 0.0, k.hem, false);
        // ── the skirt under the bumper ──
        let h = if self.cheap || k.f.d.tall { 0.16 } else { 0.085 };
        let skirt = [pt(g.along(heel - 0.03), foot + 0.004), pt(g.rear(0.6), self.y0 + 0.004), open(end, self.y0 + 0.004), pt(end, self.y0 + h), pt(g.rear(0.50), self.y0 + h), pt(g.rear(0.62), self.y0 + h * 0.75)];
        k.wrap.panel(&mut k.body, &dense(&skirt, k.seg), plastic(0.9), 0.004, k.close.then_some(Hem::lip(0.003, 0.004, None)), false);
        plate(&k.wrap, &mut k.whole, Vec2::new(end, self.plate), true, k.look);
        if k.close {
            // The badge over the plate, or over the band of light.
            let over = if self.no == 2 { self.band_y(k) + 0.012 } else { (self.plate + 0.07).max(self.lid + 0.02) };
            let y = lerp(over, k.brow(end).y, if self.no == 2 { 0.5 } else { 0.55 });
            badge(&k.wrap, &mut k.whole, Vec2::new(end, y), 0.028, k.look);
            script(k, g.rear(0.40).max(self.al + 0.10), self.lid + 0.045);
            // Exhaust tips under the skirt.
            let tips = if self.upscale { 0.52 } else { 0.0 };
            if tips > 0.0 {
                let (p, _) = k.wrap.at(Vec2::new(g.rear(tips), self.y0 + 0.05));
                let c = chrome();
                turned(&mut k.body, p + Vec3::X * 0.05, -Vec3::X, &[(0.0, 0.040, false), (0.070, 0.040, true), (0.071, 0.034, true), (0.0, 0.034, false)], 14, c);
                dot(&mut k.body, p + Vec3::X * 0.045, -Vec3::X, 0.034, 10, UNDER);
            }
            // Reflectors in the bumper's corners.
            let y = lerp(self.y0, self.lid, 0.42);
            let ring: Vec<Pt> = [(0.62f32, y), (0.74, y + 0.004), (0.74, y + 0.026), (0.62, y + 0.022)].iter().map(|&(z, y)| pt(g.rear(z), y)).collect();
            k.wrap.panel(&mut k.body, &dense(&ring, k.seg), part([0.34, 0.012, 0.010], kind::GLOSS_BLACK, 0.95), 0.0015, None, false);
        }
        self.lamps(k);
    }

    fn lamps(&self, k: &mut Kit) {
        let l = &self.lamp;
        let ring = dense(&l.ring(), k.seg);
        let red = [0.30f32, 0.010, 0.010];
        if !k.close {
            k.wrap.panel(&mut k.body, &ring, part(red, kind::GLOSS_BLACK, 0.8), 0.001, None, false);
            let lit: Vec<Pt> = l.drawn_in(l.tall(0.5) * 0.24).iter().map(|q| open(q.x, q.y)).collect();
            k.wrap.panel(&mut k.lights, &dense(&lit, 0.3), c4(TAIL), 0.005, None, false);
            if self.no == 2 {
                self.band(k);
            }
            return;
        }
        let deep = 0.050;
        k.wrap.panel(&mut k.body, &ring, part([0.10, 0.008, 0.008], kind::GLOSS_BLACK, 0.6), -deep, None, false);
        walls(&k.wrap, &mut k.body, &ring, 0.010, deep, part([0.07, 0.008, 0.008], kind::GLOSS_BLACK, 0.7));
        let line = |k: &mut Kit, s0: f32, s1: f32, t0: f32, t1: f32, r: f32| {
            let path: Vec<Vec2> = (0..=8).map(|i| i as f32 / 8.0).map(|u| l.at(lerp(s0, s1, u), lerp(t0, t1, u))).collect();
            tube(&k.wrap, &mut k.lights, &path, r, 0.018, TAIL);
        };
        // Ribs that catch the light behind the cover.
        let rib = part([0.42, 0.30, 0.30], kind::CHROME, 0.7);
        for i in 0..9 {
            let s = 0.07 + 0.86 * i as f32 / 8.0;
            let path = [l.at(s, 0.10), l.at(s, 0.90)];
            rail(&k.wrap, &mut k.body, &path, 0.010, -0.048, -0.036, rib);
        }
        match self.no {
            0 => {
                // A line around the outline, open at the inner end.
                let inn = l.drawn_in(0.016);
                let n = inn.len();
                let from = (0..n).min_by(|&i, &j| inn[i].distance(l.at(0.0, 1.0)).total_cmp(&inn[j].distance(l.at(0.0, 1.0)))).unwrap_or(0);
                let to = (0..n).min_by(|&i, &j| inn[i].distance(l.at(0.0, 0.0)).total_cmp(&inn[j].distance(l.at(0.0, 0.0)))).unwrap_or(0);
                let a: Vec<Vec2> = (0..=(to + n - from) % n).map(|j| inn[(from + j) % n]).collect();
                let b: Vec<Vec2> = (0..=(from + n - to) % n).map(|j| inn[(to + j) % n]).collect();
                let path = if a.len() > b.len() { a } else { b };
                tube(&k.wrap, &mut k.lights, &path, 0.0075, 0.018, TAIL);
                line(k, 0.30, 0.86, 0.5, 0.5, 0.006);
            }
            1 => {
                for t in [0.24, 0.50, 0.76] {
                    line(k, 0.08, 0.92, t, t, 0.0085);
                }
            }
            2 => {
                line(k, 0.05, 0.95, 0.66, 0.66, 0.010);
                line(k, 0.30, 0.95, 0.28, 0.28, 0.006);
                self.band(k);
            }
            _ => {
                // A field of small lights.
                for i in 0..3 {
                    for j in 0..6 {
                        let (p, n) = k.wrap.at(l.at(0.24 + 0.26 * i as f32, 0.12 + 0.152 * j as f32));
                        dot(&mut k.lights, p - n * 0.020, n, 0.0135, 8, TAIL);
                    }
                }
            }
        }
        // The white reversing lamp and the turn signal at the inner end.
        for (s0, s1, c) in [(0.05, 0.20, [0.55, 0.55, 0.56]), (0.21, 0.33, [0.55, 0.20, 0.02])] {
            if self.no != 3 {
                let q: Vec<Pt> = [(s0, 0.06), (s1, 0.06), (s1, 0.22), (s0, 0.22)].iter().map(|&(s, t)| l.at(s, t)).map(|q| open(q.x, q.y)).collect();
                k.wrap.panel(&mut k.body, &dense(&q, k.seg), part(c, kind::GLOSS_BLACK, 0.9), -0.012, None, false);
            }
        }
        k.wrap.panel(&mut k.glass, &ring, cover([0.26, 0.006, 0.006], 0.42), -0.0015, None, false);
    }

    /// The height of the band of light across the lid.
    fn band_y(&self, k: &Kit) -> f32 {
        self.lamp.at(0.0, 0.66).y.min(k.brow(k.g.end()).y - 0.02)
    }

    fn band(&self, k: &mut Kit) {
        let l = &self.lamp;
        let (a0, a1) = (l.top[0].x + 0.006, k.g.end());
        let y = self.band_y(k);
        let path: Vec<Vec2> = (0..=6).map(|i| Vec2::new(lerp(a0, a1, i as f32 / 6.0), y)).collect();
        rail(&k.wrap, &mut k.body, &path, 0.030, -0.004, 0.0015, part([0.12, 0.008, 0.008], kind::GLOSS_BLACK, 1.0));
        rail(&k.wrap, &mut k.lights, &path, 0.012, -0.004, 0.0028, c4(mul(TAIL, 0.8)));
    }
}
