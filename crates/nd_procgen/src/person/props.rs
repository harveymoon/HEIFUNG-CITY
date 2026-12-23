//! [r45-people] What people have with them: bags, a phone, an umbrella, a
//! visitor's pack and camera, a rider's bike. Each piece moves with one bone:
//! a pack with the chest, a phone with the hand; an umbrella and a bag in the
//! hand have one of their own that keeps them upright ([`pose::UMBRELLA`],
//! [`pose::HANDBAG`]); a bike's wheels and cranks turn.

use super::body::{rig_aux, unpack_aux, Rig, Stuff};
use super::pose::{self, Act, Doing, Joint};
use super::{Level, Look};
use crate::color::rgba;
use crate::people::PersonKey;
use crate::people_near::{Carry, NearKey};
use crate::MeshData;
use glam::Vec3;
use nd_people::{bone, point};
use std::f32::consts::TAU;

type Rgb = [f32; 3];

const BLACK: Rgb = [0.020, 0.020, 0.022];
const STEEL: Rgb = [0.40, 0.41, 0.44];
const RUBBER: Rgb = [0.022, 0.022, 0.024];
const LEATHER: Rgb = [0.075, 0.042, 0.024];

fn dim(c: Rgb, k: f32) -> Rgb {
    c.map(|v| v * k)
}

/// Everything a key says someone has with them.
pub(super) fn add(m: &mut MeshData, key: &NearKey, look: &Look, level: Level) {
    let fine = level == Level::Closest;
    let (k, x) = (&key.base, &key.extras);
    let trunk = Trunk::of(m);
    let mut b = Build { m, rig: &look.rig, fine };
    if k.tourist {
        // Visitors' packs are loud outdoor colors whatever their taste.
        const PACKS: [Rgb; 5] = [[0.50, 0.14, 0.03], [0.50, 0.33, 0.04], [0.03, 0.20, 0.32], [0.36, 0.04, 0.05], [0.09, 0.27, 0.12]];
        b.backpack(&trunk, PACKS[(k.fav[0] as usize + k.skin as usize) % PACKS.len()], 1.22, true);
        b.camera(&trunk);
    }
    match x.carry {
        Carry::None => {}
        Carry::Backpack => b.backpack(&trunk, dim(look.accent, 0.8), if k.child { 1.12 } else { 1.0 }, k.child),
        Carry::ShoulderBag => b.shoulder_bag(&trunk, if k.wear == 2 { LEATHER } else { dim(look.accent, 0.75) }, k.sit == crate::people::SIT_GROUND),
        Carry::Tote => b.tote(if (k.skin + k.fav[0]) % 2 == 0 { [0.46, 0.41, 0.32] } else { dim(look.accent, 0.85) }),
        Carry::Briefcase => b.briefcase(),
        Carry::Phone => b.phone(),
    }
    if x.umbrella {
        let c = if key.face % 10 < 6 { [BLACK, [0.022, 0.028, 0.055], [0.10, 0.10, 0.11]][key.face as usize % 3] } else { look.accent };
        b.umbrella(c);
    }
    if k.ride {
        b.bike(k, look.accent);
    }
}

// ── where a strap lies ───────────────────────────────────────────────────────

/// The body's trunk as dressed, for things that lie on it.
struct Trunk {
    tris: Vec<([Vec3; 3], [f32; 2])>,
}

impl Trunk {
    fn of(m: &MeshData) -> Trunk {
        let on = |i: u32| {
            let (b, w, stuff) = unpack_aux(m.aux[i as usize]);
            let arms: f32 = b.iter().zip(w).filter(|(b, _)| **b > bone::CHEST && !bone::SIDE.iter().any(|s| **b == s + bone::CLAVICLE)).map(|(_, w)| w).sum();
            stuff == Stuff::Cloth as u32 && arms < 0.45
        };
        let at = |i: u32| Vec3::from(m.positions[i as usize]);
        let tris = m.indices.chunks_exact(3).filter(|t| t.iter().all(|i| on(*i))).map(|t| ([at(t[0]), at(t[1]), at(t[2])], m.aux[t[0] as usize])).collect();
        Trunk { tris }
    }

    /// Where a ray first meets it: the place, the outward normal, the rig of
    /// the cloth there.
    fn hit(&self, from: Vec3, dir: Vec3) -> Option<(Vec3, Vec3, [f32; 2])> {
        let mut best: Option<(f32, Vec3, [f32; 2])> = None;
        for ([a, b, c], aux) in &self.tris {
            let (e, f) = (*b - *a, *c - *a);
            let n = e.cross(f);
            let d = n.dot(dir);
            if d > -1e-9 {
                continue; // Its back, or edge on.
            }
            let t = n.dot(*a - from) / d;
            let q = (from + dir * t - *a).cross(dir);
            let (u, v) = (-f.dot(q) / -d, e.dot(q) / -d);
            if t > 0.0 && u >= 0.0 && v >= 0.0 && u + v <= 1.0 && best.is_none_or(|b| t < b.0) {
                best = Some((t, n.normalize_or(Vec3::Y), *aux));
            }
        }
        best.map(|(t, n, aux)| (from + dir * t, n, aux))
    }

    /// A strap's way around: from outside toward `c` at each angle in the
    /// plane of `x` and `y`.
    fn around(&self, c: Vec3, x: Vec3, y: Vec3, from: f32, to: f32, n: usize) -> Vec<(Vec3, Vec3, [f32; 2])> {
        (0..=n)
            .filter_map(|i| {
                let a = from + (to - from) * i as f32 / n as f32;
                let d = x * a.cos() + y * a.sin();
                self.hit(c + d * 1.2, -d)
            })
            .collect()
    }
}

// ── building blocks ──────────────────────────────────────────────────────────

struct Build<'a> {
    m: &'a mut MeshData,
    rig: &'a Rig,
    /// For the closest level.
    fine: bool,
}

/// A closed ring around `c`: a rounded box of half sizes `u`, `v`.
fn ring(c: Vec3, u: Vec3, v: Vec3, n: usize, boxy: f32) -> Vec<Vec3> {
    (0..n)
        .map(|i| {
            let t = (i as f32 + 0.5) / n as f32 * TAU;
            let (s, k) = t.sin_cos();
            let f = |x: f32| x.abs().powf(1.0 - boxy) * x.signum();
            c + u * f(k) + v * f(s)
        })
        .collect()
}

impl Build<'_> {
    fn mark(&self) -> usize {
        self.m.positions.len()
    }

    /// Everything since `v0` moves with `bone`, and is made of `stuff`. The
    /// alpha of a color is how much sky there is.
    fn done(&mut self, v0: usize, bone: usize, stuff: Stuff) {
        self.m.set_aux(v0, rig_aux([bone as u8, 0, 0, 0], [255, 0, 0, 0], stuff));
    }

    /// Everything since `v0` was built where the pose has it: back to where
    /// the bone was drawn.
    fn back(&mut self, v0: usize, j: &Joint) {
        for i in v0..self.m.positions.len() {
            self.m.positions[i] = j.back(self.m.positions[i].into()).into();
            self.m.normals[i] = (j.q.inverse() * Vec3::from(self.m.normals[i])).into();
        }
    }

    fn sides(&self, near: usize, closest: usize) -> usize {
        if self.fine { closest } else { near }
    }

    /// A round bar through points.
    fn bar(&mut self, pts: &[Vec3], r: f32, sides: usize, c: Rgb) {
        let rings: Vec<Vec<Vec3>> = (0..pts.len())
            .map(|i| {
                let dir = (pts[(i + 1).min(pts.len() - 1)] - pts[i.saturating_sub(1)]).normalize_or(Vec3::Y);
                let u = (if dir.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).cross(dir).normalize_or(Vec3::X);
                ring(pts[i], u * r, dir.cross(u) * r, sides, 0.0)
            })
            .collect();
        self.m.strip(&rings, rgba(c));
    }

    /// A flat strap over points with the way out of each: its face and both
    /// edges.
    fn strap(&mut self, pts: &[(Vec3, Vec3, [f32; 2])], width: f32, thick: f32, c: Rgb) {
        for w in pts.windows(2) {
            let ((a, na, xa), (b, nb, xb)) = (w[0], w[1]);
            let dir = (b - a).normalize_or(Vec3::Y);
            let (sa, sb) = (dir.cross(na).normalize_or(Vec3::Z) * width * 0.5, dir.cross(nb).normalize_or(Vec3::Z) * width * 0.5);
            let (ta, tb) = (na * thick, nb * thick);
            let v0 = self.mark();
            self.m.quad_facing([a - sa + ta, b - sb + tb, b + sb + tb, a + sa + ta], na + nb, rgba(c));
            self.m.quad_facing([a - sa, b - sb, b - sb + tb, a - sa + ta], -sa, rgba(dim(c, 0.8)));
            self.m.quad_facing([a + sa, b + sb, b + sb + tb, a + sa + ta], sa, rgba(dim(c, 0.8)));
            self.m.set_aux(v0, xa);
            // Each end with the cloth under it.
            for i in v0..self.mark() {
                if Vec3::from(self.m.positions[i]).distance_squared(b) < Vec3::from(self.m.positions[i]).distance_squared(a) {
                    self.m.aux[i] = xb;
                }
            }
        }
    }

    // ── bags ─────────────────────────────────────────────────────────────────

    fn backpack(&mut self, trunk: &Trunk, c: Rgb, big: f32, band: bool) {
        let sh = (self.rig.side(0, bone::UPPER_ARM) + self.rig.side(1, bone::UPPER_ARM)) * 0.5;
        let (w, h, d) = (0.145 * big, 0.43 * big, 0.085 * big);
        let mid = sh.y - 0.035 - h * 0.5;
        // As close as the back lets it, top and bottom.
        let back = [0.3f32, 0.0, -0.3].iter().filter_map(|f| trunk.hit(Vec3::new(-1.0, mid + h * f, 0.0), Vec3::X)).map(|p| p.0.x).fold(f32::MAX, f32::min);
        let x = if back < 1.0 { back } else { -0.12 } - 0.008;
        let v0 = self.mark();
        let n = self.sides(8, 14);
        let body: Vec<Vec<Vec3>> = [(-0.5, 0.62f32), (-0.44, 0.92), (-0.2, 1.0), (0.15, 1.0), (0.40, 0.86), (0.5, 0.52)].iter().map(|&(y, k)| ring(Vec3::new(x - d * k.max(0.8), mid + h * y, 0.0), Vec3::X * d * k, Vec3::Z * w * k, n, 0.45)).collect();
        self.m.strip(&body, rgba(c));
        // The pocket on it, and a grab loop.
        let pocket: Vec<Vec<Vec3>> = [(-0.40, 0.7), (-0.34, 1.0), (-0.08, 1.0), (-0.02, 0.6)].iter().map(|&(y, k)| ring(Vec3::new(x - d * 1.95, mid + h * y, 0.0), Vec3::X * 0.032 * big * k, Vec3::Z * w * 0.78 * k, n, 0.45)).collect();
        self.m.strip(&pocket, rgba(dim(c, 0.82)));
        if band {
            let y = mid - h * 0.03;
            self.m.quad_facing([Vec3::new(x - d * 2.08, y, -w * 0.8), Vec3::new(x - d * 2.08, y, w * 0.8), Vec3::new(x - d * 2.08, y + 0.022, w * 0.8), Vec3::new(x - d * 2.08, y + 0.022, -w * 0.8)], Vec3::NEG_X, [0.42, 0.43, 0.42, 1.0]);
        }
        self.done(v0, bone::CHEST, Stuff::Cloth);
        for s in [-1.0f32, 1.0] {
            let c0 = Vec3::new(0.0, sh.y - 0.10, s * sh.z.abs().max(self.rig.side(1, bone::UPPER_ARM).z) * 0.52);
            let way = trunk.around(c0, Vec3::X, Vec3::Y, 2.9, -0.75, self.sides(6, 11));
            self.strap(&way, 0.045, 0.009, dim(c, 0.45));
        }
    }

    fn shoulder_bag(&mut self, trunk: &Trunk, c: Rgb, on_ground: bool) {
        let (hip, sh) = (self.rig.side(1, bone::THIGH), self.rig.side(0, bone::UPPER_ARM));
        // Around the body in a plane from the right hip over the left
        // shoulder.
        let (lo, hi) = (Vec3::new(0.0, hip.y + 0.02, hip.z * 1.9), Vec3::new(0.0, sh.y + 0.06, sh.z * 0.55));
        let (u, mid) = ((hi - lo).normalize_or(Vec3::Y), lo.lerp(hi, 0.55));
        let way = trunk.around(mid, Vec3::X, u, -1.22, TAU - 1.92, self.sides(12, 22));
        self.strap(&way, 0.036, 0.006, dim(LEATHER, 0.6));
        let (at, n) = trunk.hit(Vec3::new(-0.02, hip.y + 0.02, 1.0), Vec3::NEG_Z).map_or((Vec3::new(-0.02, hip.y, hip.z * 1.9), Vec3::Z), |h| (h.0, h.1));
        let at = at + Vec3::new(0.0, if on_ground { 0.06 } else { 0.0 }, 0.045 + 0.02 * n.z.abs());
        let v0 = self.mark();
        let rings: Vec<Vec<Vec3>> = [(-0.125, 0.9), (-0.11, 1.0), (0.06, 1.0), (0.085, 0.85)].iter().map(|&(y, k)| ring(at + Vec3::Y * y, Vec3::X * 0.135 * k, Vec3::Z * 0.042 * k, self.sides(8, 14), 0.55)).collect();
        self.m.strip(&rings, rgba(c));
        // The flap.
        let z = at.z + 0.046;
        self.m.quad_facing([Vec3::new(at.x - 0.125, at.y + 0.07, z - 0.004), Vec3::new(at.x + 0.125, at.y + 0.07, z - 0.004), Vec3::new(at.x + 0.118, at.y - 0.045, z + 0.002), Vec3::new(at.x - 0.118, at.y - 0.045, z + 0.002)], Vec3::Z, rgba(dim(c, 0.86)));
        self.done(v0, bone::PELVIS, Stuff::Leather);
    }

    /// In the hand, its handle at the bone's origin.
    fn tote(&mut self, c: Rgb) {
        let v0 = self.mark();
        for z in [-0.012f32, 0.012] {
            self.bar(&[Vec3::new(-0.075, -0.20, z * 2.0), Vec3::new(-0.045, -0.03, z), Vec3::new(0.0, 0.0, z), Vec3::new(0.045, -0.03, z), Vec3::new(0.075, -0.20, z * 2.0)], 0.006, 4, dim(c, 0.9));
        }
        let rings: Vec<Vec<Vec3>> = [(-0.55, 0.75f32), (-0.53, 0.95), (-0.36, 1.0), (-0.19, 0.92)].iter().enumerate().map(|(i, &(y, k))| ring(Vec3::Y * y, Vec3::X * 0.17 * k.max(0.9), Vec3::Z * if i == 3 { 0.018 } else { 0.05 * k }, self.sides(8, 14), 0.5)).collect();
        self.m.strip(&rings, rgba(c));
        self.done(v0, pose::HANDBAG, Stuff::Cloth);
    }

    fn briefcase(&mut self) {
        let v0 = self.mark();
        self.bar(&[Vec3::new(-0.065, -0.05, 0.0), Vec3::new(-0.05, -0.005, 0.0), Vec3::new(0.05, -0.005, 0.0), Vec3::new(0.065, -0.05, 0.0)], 0.010, self.sides(5, 8), dim(LEATHER, 0.6));
        let rings: Vec<Vec<Vec3>> = [(-0.345, 0.93), (-0.335, 1.0), (-0.065, 1.0), (-0.05, 0.93)].iter().map(|&(y, k)| ring(Vec3::Y * y, Vec3::X * 0.205 * k, Vec3::Z * 0.042 * k, self.sides(8, 16), 0.72)).collect();
        self.m.strip(&rings, rgba(LEATHER));
        self.done(v0, pose::HANDBAG, Stuff::Leather);
    }

    fn phone(&mut self) {
        let r = self.rig;
        let (w, k, p) = (r.side(0, bone::HAND), r.side_point(0, point::KNUCKLE), r.side_point(0, point::PALM));
        let along = (k - w).normalize_or(Vec3::NEG_Y);
        let side = along.cross(p - w).normalize_or(Vec3::Z);
        let face = side.cross(along).normalize_or(Vec3::X);
        let c = p + along * 0.030 + face * 0.004;
        let v0 = self.mark();
        let rings: Vec<Vec<Vec3>> = [(-0.0045f32, 0.97f32), (0.0045, 1.0)].iter().map(|&(h, s)| ring(c + face * h, along * 0.077 * s, side * 0.037 * s, self.sides(8, 16), 0.8)).collect();
        self.m.strip(&rings, rgba(BLACK));
        self.done(v0, bone::SIDE[0] + bone::HAND, Stuff::Leather);
        let (a, s, c) = (along * 0.071, side * 0.0335, c + face * 0.0052);
        let v0 = self.mark();
        self.m.quad_facing([c - a - s, c + a - s, c + a + s, c - a + s], face, rgba([0.50, 0.62, 0.80]));
        self.done(v0, bone::SIDE[0] + bone::HAND, Stuff::Lit);
    }

    /// A visitor's camera on the chest, on a strap around the neck.
    fn camera(&mut self, trunk: &Trunk) {
        let sh = self.rig.side(0, bone::UPPER_ARM).y;
        let y = sh - 0.27;
        let Some((p, _, _)) = trunk.hit(Vec3::new(1.0, y, 0.0), Vec3::NEG_X) else { return };
        for s in [-1.0f32, 1.0] {
            let way: Vec<_> = (0..=self.sides(4, 7)).filter_map(|i| {
                let f = i as f32 / self.sides(4, 7) as f32;
                trunk.hit(Vec3::new(1.0, y + 0.04 + (sh + 0.005 - y - 0.04) * f, s * (0.05 + 0.035 * f)), Vec3::NEG_X)
            }).collect();
            self.strap(&way, 0.014, 0.004, BLACK);
        }
        let v0 = self.mark();
        let c = p + Vec3::X * 0.030;
        let body = [ring(c - Vec3::X * 0.025, Vec3::Y * 0.036, Vec3::Z * 0.060, 8, 0.7), ring(c + Vec3::X * 0.018, Vec3::Y * 0.036, Vec3::Z * 0.060, 8, 0.7)];
        self.m.strip(&body, rgba(BLACK));
        let lens: Vec<Vec<Vec3>> = [(0.018, 0.029), (0.060, 0.027)].iter().map(|&(x, r)| ring(c + Vec3::new(x, -0.003, 0.0), Vec3::Y * r, Vec3::Z * r, self.sides(8, 14), 0.0)).collect();
        self.m.strip(&lens, rgba(dim(BLACK, 1.6)));
        self.done(v0, bone::CHEST, Stuff::Leather);
    }

    /// Upright, the hand at the bone's origin.
    fn umbrella(&mut self, c: Rgb) {
        let v0 = self.mark();
        self.bar(&[Vec3::new(0.0, -0.02, 0.0), Vec3::new(0.0, 0.80, 0.0)], 0.005, self.sides(5, 8), STEEL);
        self.done(v0, pose::UMBRELLA, Stuff::Metal);
        let v0 = self.mark();
        // A crook for a handle.
        let crook: Vec<Vec3> = (0..=5).map(|i| i as f32 / 5.0 * 3.0).map(|a| Vec3::new(0.028 - 0.028 * a.cos(), -0.11 - 0.028 * a.sin(), 0.0)).collect();
        self.bar(&[&[Vec3::new(0.0, 0.05, 0.0)], &crook[..]].concat(), 0.0115, self.sides(5, 8), dim(LEATHER, 0.7));
        self.done(v0, pose::UMBRELLA, Stuff::Leather);
        // The canopy: eight panels, hollowed between their ribs, seen from
        // below as well.
        let v0 = self.mark();
        let (panels, per) = (8usize, self.sides(2, 4));
        let n = panels * per;
        let at = |r: f32, i: usize| {
            let t = i as f32 / n as f32 * TAU;
            let mid = ((i % per) as f32 / per as f32 * std::f32::consts::PI).sin();
            let sag = 1.0 - 0.055 * mid * r;
            let y = 0.80 - 0.21 * r * r + 0.020 * mid * r;
            Vec3::new(t.cos() * r * 0.52 * sag, y, t.sin() * r * 0.52 * sag)
        };
        let radii: &[f32] = if self.fine { &[0.03, 0.3, 0.6, 0.82, 1.0] } else { &[0.03, 0.55, 1.0] };
        for (under, col) in [(false, c), (true, dim(c, 0.55))] {
            let base = self.mark() as u32;
            for &r in radii {
                for i in 0..n {
                    let p = at(r, i);
                    let e = (at(r, (i + 1) % n) - at(r, (i + n - 1) % n)).cross(at((r + 0.05).min(1.0), i) - at((r - 0.05).max(0.0), i));
                    let nr = e.normalize_or(Vec3::Y) * if (e.y > 0.0) == under { -1.0 } else { 1.0 };
                    self.m.positions.push((p - Vec3::Y * if under { 0.002 } else { 0.0 }).into());
                    self.m.normals.push(nr.into());
                    self.m.colors.push([col[0], col[1], col[2], if under { 0.45 } else { 1.0 }]);
                    self.m.uvs.push([p.x, p.z]);
                    self.m.tangents.push([1.0, 0.0, 0.0, 1.0]);
                }
            }
            for j in 0..radii.len() - 1 {
                for i in 0..n {
                    let q = [(j, i), (j, (i + 1) % n), (j + 1, (i + 1) % n), (j + 1, i)].map(|(j, i)| base + (j * n + i) as u32);
                    let f = if under { [q[0], q[1], q[2], q[0], q[2], q[3]] } else { [q[0], q[2], q[1], q[0], q[3], q[2]] };
                    self.m.indices.extend(f);
                }
            }
        }
        self.done(v0, pose::UMBRELLA, Stuff::Cloth);
        // The ribs under it.
        let v0 = self.mark();
        for i in 0..panels {
            let pts: Vec<Vec3> = [0.05, 0.5, 1.0].iter().map(|&r| at(r, i * per) - Vec3::Y * 0.006).collect();
            self.bar(&pts, 0.0022, 3, STEEL);
            if self.fine {
                self.bar(&[Vec3::new(0.0, 0.55, 0.0), at(0.5, i * per) - Vec3::Y * 0.008], 0.0018, 3, STEEL);
            }
        }
        self.done(v0, pose::UMBRELLA, Stuff::Metal);
    }

    // ── the bike ─────────────────────────────────────────────────────────────

    fn wheel(&mut self, c: Vec3, f: f32, slot: usize) {
        let n = self.sides(18, 30);
        let hoop = |b: &mut Self, profile: &[(f32, f32)], col: Rgb| {
            let rings: Vec<Vec<Vec3>> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32 * TAU;
                    let d = Vec3::new(t.cos(), t.sin(), 0.0);
                    profile.iter().map(|&(r, z)| c + d * r * f + Vec3::Z * z).collect()
                })
                .collect();
            for w in rings.windows(2) {
                let mid = w[0].iter().chain(&w[1]).copied().sum::<Vec3>() / (2 * profile.len()) as f32;
                for j in 0..profile.len() {
                    let k = (j + 1) % profile.len();
                    let q = [w[0][j], w[1][j], w[1][k], w[0][k]];
                    b.m.quad_facing(q, q.iter().copied().sum::<Vec3>() / 4.0 - mid, rgba(col));
                }
            }
        };
        let v0 = self.mark();
        hoop(self, &[(0.312, -0.013), (0.340, 0.0), (0.312, 0.013)], RUBBER);
        self.done(v0, slot, Stuff::Leather);
        let v0 = self.mark();
        hoop(self, &[(0.300, 0.0), (0.316, -0.010), (0.316, 0.010)], STEEL);
        let spokes = self.sides(8, 14);
        for i in 0..spokes {
            let t = i as f32 / spokes as f32 * TAU;
            let z = if i % 2 == 0 { 0.022 } else { -0.022 };
            let hub = c + Vec3::new((t + 0.9).cos() * 0.02, (t + 0.9).sin() * 0.02, z);
            self.bar(&[hub, c + Vec3::new(t.cos(), t.sin(), 0.0) * 0.302 * f], 0.0012, 3, STEEL);
        }
        self.bar(&[c - Vec3::Z * 0.034, c + Vec3::Z * 0.034], 0.018, self.sides(6, 10), dim(STEEL, 0.7));
        self.done(v0, slot, Stuff::Metal);
    }

    fn bike(&mut self, k: &PersonKey, paint: Rgb) {
        // The frame goes with the hips, which do not move on a bike; each
        // pedal with its foot.
        let f = crate::people::bike_scale(k);
        let bones = pose::bones(self.rig, &Act { doing: Doing::Ride, bike: f, ..Act::default() });
        let (wx, wy) = (pose::BIKE_AXLE.0 * f, pose::BIKE_AXLE.1 * f);
        let (rear, front) = (Vec3::new(-wx, wy, 0.0), Vec3::new(wx, wy, 0.0));
        self.wheel(front, f, pose::FRONT_WHEEL);
        self.wheel(rear, f, pose::BACK_WHEEL);
        let bb = pose::BIKE_BRACKET;
        let saddle = pose::BIKE_SADDLE;
        let seat = Vec3::new(-0.145, 0.80, 0.0);
        let (head_top, head_low) = (Vec3::new(0.375, 0.95, 0.0), Vec3::new(0.415, 0.79, 0.0));
        let frame = {
            let l = 0.2126 * paint[0] + 0.7152 * paint[1] + 0.0722 * paint[2];
            if l < 0.02 { [0.05, 0.05, 0.055] } else { paint }
        };
        let s = self.sides(6, 10);
        let v0 = self.mark();
        self.bar(&[bb, seat], 0.0155, s, frame);
        self.bar(&[seat - Vec3::new(0.0, 0.03, 0.0), head_top - Vec3::Y * 0.02], 0.0145, s, frame);
        self.bar(&[bb, head_low + Vec3::Y * 0.015], 0.0185, s, frame);
        self.bar(&[head_top + Vec3::new(-0.004, 0.02, 0.0), head_low - Vec3::new(-0.004, 0.02, 0.0)], 0.0195, s, frame);
        for z in [-0.045f32, 0.045] {
            let z = Vec3::Z * z;
            self.bar(&[bb + z * 0.5, rear + z], 0.0085, 5, frame);
            self.bar(&[seat - Vec3::Y * 0.02 + z * 0.3, rear + z], 0.0075, 5, frame);
            self.bar(&[head_low + z * 0.7, front + z], 0.0100, 5, frame);
        }
        self.done(v0, bone::PELVIS, Stuff::Leather);
        self.back(v0, &bones[bone::PELVIS]);
        // Seat post, stem, bars.
        let v0 = self.mark();
        let g = pose::BIKE_GRIP;
        self.bar(&[seat, saddle - Vec3::Y * 0.045], 0.0125, s, STEEL);
        self.bar(&[head_top, Vec3::new(0.350, g.y - 0.02, 0.0), Vec3::new(0.375, g.y, 0.0)], 0.0135, s, STEEL);
        self.bar(&[Vec3::new(g.x - 0.03, g.y, -g.z - 0.04), Vec3::new(g.x + 0.045, g.y, -0.09), Vec3::new(g.x + 0.06, g.y, 0.0), Vec3::new(g.x + 0.045, g.y, 0.09), Vec3::new(g.x - 0.03, g.y, g.z + 0.04)], 0.0105, s, STEEL);
        self.done(v0, bone::PELVIS, Stuff::Metal);
        self.back(v0, &bones[bone::PELVIS]);
        // Saddle and grips.
        let v0 = self.mark();
        let sad: Vec<Vec<Vec3>> = [(-0.125, 0.072, 0.0), (-0.09, 0.082, 0.006), (-0.01, 0.045, 0.0), (0.09, 0.020, 0.0), (0.14, 0.014, -0.008)].iter().map(|&(x, w, y)| ring(saddle + Vec3::new(x, y - 0.022, 0.0), Vec3::Y * 0.022, Vec3::Z * w, self.sides(6, 10), 0.2)).collect();
        self.m.strip(&sad, rgba(BLACK));
        for z in [-1.0f32, 1.0] {
            self.bar(&[Vec3::new(g.x - 0.032, g.y, z * (g.z + 0.045)), Vec3::new(g.x + 0.012, g.y, z * (g.z - 0.055))], 0.0165, self.sides(6, 10), BLACK);
        }
        self.done(v0, bone::PELVIS, Stuff::Leather);
        self.back(v0, &bones[bone::PELVIS]);
        // Chain ring and cranks, and the pedals under the feet.
        let v0 = self.mark();
        self.bar(&[bb + Vec3::Z * 0.034, bb + Vec3::Z * 0.040], 0.088, self.sides(12, 24), dim(STEEL, 0.6));
        for (i, z) in [(0, -1.0f32), (1, 1.0)] {
            let d = Vec3::X * if i == 0 { 1.0 } else { -1.0 };
            self.bar(&[bb + Vec3::Z * (z * 0.052), bb + d * pose::BIKE_CRANK + Vec3::Z * (z * 0.060)], 0.011, 5, STEEL);
            self.bar(&[bb + d * pose::BIKE_CRANK + Vec3::Z * (z * 0.055), bb + d * pose::BIKE_CRANK + Vec3::Z * (z * 0.150)], 0.006, 4, STEEL);
        }
        self.done(v0, pose::CRANK, Stuff::Metal);
        for (i, z) in [(0usize, -1.0f32), (1, 1.0)] {
            let v0 = self.mark();
            let p = bb + Vec3::new(if i == 0 { pose::BIKE_CRANK } else { -pose::BIKE_CRANK }, 0.0, z * pose::BIKE_PEDAL_OUT);
            let plate = [ring(p - Vec3::X * 0.045, Vec3::Y * 0.009, Vec3::Z * 0.042, 4, 0.5), ring(p + Vec3::X * 0.045, Vec3::Y * 0.009, Vec3::Z * 0.042, 4, 0.5)];
            self.m.strip(&plate, rgba(BLACK));
            let foot = bone::SIDE[i] + bone::FOOT;
            self.done(v0, foot, Stuff::Leather);
            self.back(v0, &bones[foot]);
        }
        // White ahead, red behind.
        let v0 = self.mark();
        self.bar(&[Vec3::new(0.430, 0.985, 0.0), Vec3::new(0.468, 0.985, 0.0)], 0.024, 8, [0.80, 0.78, 0.70]);
        self.bar(&[seat + Vec3::new(-0.05, 0.02, 0.0), seat + Vec3::new(-0.022, 0.02, 0.0)], 0.016, 6, [0.55, 0.015, 0.012]);
        self.done(v0, bone::PELVIS, Stuff::Lit);
        self.back(v0, &bones[bone::PELVIS]);
        // A basket on some.
        if !k.child && (k.fav[0] as u32 * 7 + k.skin as u32 + k.style as u32) % 3 == 0 {
            let v0 = self.mark();
            let c = Vec3::new(0.575, 0.93, 0.0);
            let rings: Vec<Vec<Vec3>> = [(0.0, 0.85f32), (0.19, 1.0)].iter().map(|&(y, r)| ring(c + Vec3::Y * y, Vec3::X * 0.115 * r, Vec3::Z * 0.155 * r, 8, 0.6)).collect();
            self.m.strip(&rings, rgba([0.13, 0.085, 0.040]));
            self.done(v0, bone::PELVIS, Stuff::Leather);
            self.back(v0, &bones[bone::PELVIS]);
        }
    }
}
