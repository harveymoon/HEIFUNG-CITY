//! [r45-people] What people have with them: bags, a phone, an umbrella, a
//! visitor's pack and camera, a rider's bike, a firefighter's air and hose, a
//! cook's apron, a motorcyclist's helmet. Each piece moves with one bone:
//! a pack with the chest, a phone with the hand; an umbrella and a bag in the
//! hand have one of their own that keeps them upright ([`pose::UMBRELLA`],
//! [`pose::HANDBAG`]); a bike's wheels and cranks turn.

use super::body::{rig_aux, rig_aux_of, unpack_aux, Rig, Stuff};
use super::cloth::{light, Cloth, Fabric};
use super::pose::{self, Act, Bones, Doing, Duals, Joint};
use super::wardrobe::painted;
use super::{Level, Look};
use crate::color::rgba;
use crate::people::{Duty, PersonKey, Stance, Tilt};
use crate::people_near::{Carry, NearKey};
use crate::vehicles::RiderWear;
use crate::MeshData;
use glam::Vec3;
use nd_people::{bone, point};
use nd_sim::geom::smoothstep;
use std::f32::consts::TAU;

type Rgb = [f32; 3];

const BLACK: Rgb = [0.020, 0.020, 0.022];
const STEEL: Rgb = [0.40, 0.41, 0.44];
const RUBBER: Rgb = [0.022, 0.022, 0.024];
const LEATHER: Rgb = [0.075, 0.042, 0.024];
/// A firefighter's cylinder, and the branch pipe of their hose.
pub(crate) const AIR_YELLOW: Rgb = [0.62, 0.42, 0.05];
pub(crate) const PIPE: Rgb = [0.30, 0.055, 0.035];

fn dim(c: Rgb, k: f32) -> Rgb {
    c.map(|v| v * k)
}

/// A pack's straps: dark, with a little of its color.
fn webbing(pack: Rgb) -> Rgb {
    std::array::from_fn(|i| pack[i] * 0.18 + BLACK[i] * 0.8)
}

/// The cloth of someone's umbrella: dark for about half.
pub(crate) fn umbrella_cloth(k: &PersonKey) -> Rgb {
    const BLACK: Rgb = [0.034, 0.034, 0.037];
    const NAVY: Rgb = [0.026, 0.036, 0.074];
    const CLOTHS: [Rgb; 14] = [
        BLACK, BLACK, BLACK, NAVY, NAVY, [0.060, 0.062, 0.068],
        [0.150, 0.155, 0.165], [0.016, 0.052, 0.036], [0.105, 0.016, 0.026], [0.240, 0.026, 0.022],
        [0.330, 0.265, 0.180], [0.080, 0.140, 0.215], [0.340, 0.200, 0.035], [0.500, 0.500, 0.480],
    ];
    CLOTHS[(super::look::chance(super::look::word(k), 180) * CLOTHS.len() as f32) as usize]
}

/// Everything a key says someone has with them.
pub(super) fn add(m: &mut MeshData, key: &NearKey, look: &Look, level: Level) {
    let fine = level == Level::Closest;
    let (k, x) = (&key.base, &key.extras);
    let trunk = Trunk::of(m, &pose::upright(&look.rig));
    let mut b = Build { m, rig: &look.rig, fine };
    if k.tourist {
        // Visitors' packs are loud outdoor colors whatever their taste.
        const PACKS: [Rgb; 5] = [[0.50, 0.14, 0.03], [0.50, 0.33, 0.04], [0.03, 0.20, 0.32], [0.36, 0.04, 0.05], [0.09, 0.27, 0.12]];
        b.pack(&trunk, k, PACKS[(k.fav[0] as usize + k.skin as usize) % PACKS.len()], 1.22, true);
        b.camera(&trunk);
    }
    match x.carry {
        Carry::None => {}
        Carry::Backpack => b.pack(&trunk, k, dim(look.accent, 0.8), if k.child { 1.12 } else { 1.0 }, k.child),
        Carry::ShoulderBag => b.shoulder_bag(&trunk, if k.wear == 2 { LEATHER } else { dim(look.accent, 0.75) }, k.stance == Stance::Ground),
        Carry::Tote => b.tote(if (k.skin + k.fav[0]) % 2 == 0 { [0.46, 0.41, 0.32] } else { dim(look.accent, 0.85) }),
        Carry::Briefcase => b.briefcase(),
        Carry::Phone => b.phone(),
    }
    if x.umbrella {
        b.umbrella(umbrella_cloth(k));
    }
    match k.duty {
        Duty::Fire => b.air(&trunk),
        Duty::Cook => b.apron(&trunk, look.apron.unwrap_or(BLACK)),
        _ => {}
    }
    if let Stance::Hose(tilt) = k.stance {
        b.branch_pipe(tilt);
    }
    if k.ride {
        b.bike(k, look.accent);
    }
}

/// [r45-polish] A bike with nobody on it, as its rider rides it: the middle
/// of its wheels over the origin, ahead along +x, the cranks level. With a
/// `basket` or without.
pub(crate) fn bicycle(paint: Rgb, basket: bool) -> MeshData {
    let k = (0..3).map(|style| PersonKey { ride: true, style, ..PersonKey::default() }).find(|k| has_basket(k) == basket).unwrap_or_default();
    let look = Look::of(&k, None);
    let mut m = MeshData::default();
    Build { m: &mut m, rig: &look.rig, fine: false }.bike(&k, paint);
    pose::bake(&mut m, &pose::bones(&look.rig, &Act { doing: Doing::Ride, bike: crate::people::bike_scale(&k), ..Act::default() }));
    m.tangents.clear();
    m
}

/// Is there a basket on this rider's bike?
fn has_basket(k: &PersonKey) -> bool {
    !k.child && (k.fav[0] as u32 * 7 + k.skin as u32 + k.style as u32) % 3 == 0
}

// ── a helmet ─────────────────────────────────────────────────────────────────

/// [r45] A full-face helmet on someone's head, in their bike's colors and one
/// of four designs by their face's seed.
pub(super) fn helmet(m: &mut MeshData, look: &Look, face: u32, wear: &RiderWear) {
    let shell = Shell::over(&look.rig);
    Build { m, rig: &look.rig, fine: true }.helmet(&shell, face, wear);
}

/// How far at most skin or hair of a rider's head comes out through the shell
/// over it (m).
#[cfg(test)]
pub(crate) fn out_of_the_helmet(look: &Look) -> f32 {
    let shell = Shell::over(&look.rig);
    let m = look.mesh(Level::Closest);
    let mut out = 0.0f32;
    for (p, aux) in m.positions.iter().zip(&m.aux) {
        let (b, w, stuff) = unpack_aux(*aux);
        let of_head = b.iter().zip(w).filter(|(b, _)| **b == bone::HEAD).map(|(_, w)| w).sum::<f32>() > 0.6;
        if !of_head || stuff == Stuff::Cloth as u32 {
            continue;
        }
        let d = (Vec3::from(*p) - shell.middle) / shell.k;
        let side = d.z.atan2(d.x);
        // (Below the edge is the neck.)
        if d.y < Shell::rim(side) + 0.004 {
            continue;
        }
        let there = (shell.skin(d.y.min(Shell::HALF[2] * 0.999), side) - shell.middle) / shell.k;
        out = out.max((d * Vec3::new(1.0, 0.0, 1.0)).length() - (there * Vec3::new(1.0, 0.0, 1.0)).length()).max(d.y - Shell::HALF[2]);
    }
    out * shell.k
}

/// The outside of a helmet: a squarish egg around the head, its lower half
/// drawn out and cut off level, the chin a little forward. Lengths are those
/// of an average head's.
struct Shell {
    middle: Vec3,
    /// How large the head is.
    k: f32,
}

impl Shell {
    /// Half its length and its width, how high it stands over its middle, and
    /// how far down it would close.
    const HALF: [f32; 4] = [0.146, 0.121, 0.150, 0.190];
    /// How square it is (2: an ellipse).
    const SQUARE: f32 = 2.3;
    /// Its lower edge, in front and at the back.
    const RIM: [f32; 2] = [-0.134, -0.112];

    fn over(rig: &Rig) -> Shell {
        let eye = (rig.point[point::EYE[0]] + rig.point[point::EYE[1]]) * 0.5;
        let k = (rig.point[point::CROWN].y - eye.y) / 0.118;
        Shell { middle: eye - Vec3::new(0.079, 0.001, 0.0) * k, k }
    }

    /// The lower edge's height, `side` around from straight ahead.
    fn rim(side: f32) -> f32 {
        let back = 0.5 - 0.5 * side.cos();
        Self::RIM[0] + (Self::RIM[1] - Self::RIM[0]) * back
    }

    /// A place on it `y` up from its middle.
    fn skin(&self, y: f32, side: f32) -> Vec3 {
        let [long, wide, up, down] = Self::HALF;
        let p = Self::SQUARE;
        let left = (1.0 - (y.abs() / if y > 0.0 { up } else { down }).powf(p)).max(0.0).powf(1.0 / p);
        let (s, c) = side.sin_cos();
        let r = left / ((c.abs() / long).powf(p) + (s.abs() / wide).powf(p)).powf(1.0 / p);
        let chin = 0.020 * c.max(0.0).powi(2) * smoothstep(0.075, 0.0, (y + 0.088).abs());
        self.middle + Vec3::new(r * c + chin, y, r * s) * self.k
    }

    /// The same, `out` off it, and the way it faces.
    fn at(&self, y: f32, side: f32, out: f32) -> (Vec3, Vec3) {
        let [long, wide, up, _] = Self::HALF;
        let p = self.skin(y, side);
        let n = if y > up * 0.9 {
            let d = (p - self.middle) / self.k / Vec3::new(long, up, wide);
            Vec3::new(d.x.abs().powf(1.3) * d.x.signum() / long, d.y.powf(1.3) / up, d.z.abs().powf(1.3) * d.z.signum() / wide)
        } else {
            let across = self.skin(y, side + 0.01) - self.skin(y, side - 0.01);
            across.cross(self.skin(y + 0.002, side) - self.skin(y - 0.002, side)) * -1.0
        };
        let n = n.normalize_or(Vec3::Y);
        let n = if n.dot(p - self.middle) < 0.0 { -n } else { n };
        (p + n * out * self.k, n)
    }

    /// Up over it in its middle plane and `z` beside that: 0 straight ahead,
    /// a half turn straight behind.
    fn over_top(&self, turn: f32, z: f32, out: f32) -> (Vec3, Vec3) {
        let [long, wide, up, _] = Self::HALF;
        let p = Self::SQUARE;
        let (s, c) = turn.sin_cos();
        let k = (1.0 - (z.abs() / wide).powf(p)).max(0.0).powf(1.0 / p);
        let d = Vec3::new(c.abs().powf(2.0 / p) * c.signum() * k, s.max(0.0).powf(2.0 / p) * k, z / wide);
        let n = Vec3::new(d.x.abs().powf(p - 1.0) * d.x.signum() / long, d.y.powf(p - 1.0) / up, d.z.abs().powf(p - 1.0) * d.z.signum() / wide).normalize_or(Vec3::Y);
        (self.middle + d * Vec3::new(long, up, wide) * self.k + n * out * self.k, n)
    }
}

// ── where a strap lies ───────────────────────────────────────────────────────

/// The body's trunk as dressed, the arms down ([`pose::upright`]), for
/// things that lie on it: what is laid there goes back to where the cloth
/// was drawn, and then moves with it.
struct Trunk {
    bones: Duals,
    tris: Vec<([Vec3; 3], [[f32; 2]; 3])>,
}

/// A place on it: where, the way out, the rig of the cloth there.
type Place = (Vec3, Vec3, [f32; 2]);

/// The rig of a place between three vertices: their bones by their shares.
fn blend(aux: &[[f32; 2]; 3], share: [f32; 3]) -> [f32; 2] {
    let mut all = [0.0f32; super::SLOTS];
    for (a, s) in aux.iter().zip(share) {
        let (b, w, _) = unpack_aux(*a);
        b.iter().zip(w).for_each(|(b, w)| all[*b] += w * s);
    }
    rig_aux_of(&all, Stuff::Cloth)
}

impl Trunk {
    /// Of someone dressed and nothing else, as `bones` have them.
    fn of(m: &MeshData, bones: &Bones) -> Trunk {
        let bones = bones.map(|b| b.dual());
        // All cloth but the sleeves and what is on the head: a child's cap is
        // as wide as the shoulders.
        let on = |i: u32| {
            let (b, w, stuff) = unpack_aux(m.aux[i as usize]);
            let off = |b: usize| b == bone::HEAD || bone::SIDE.iter().any(|s| (s + bone::UPPER_ARM..=s + bone::THUMB).contains(&b));
            stuff == Stuff::Cloth as u32 && b.iter().zip(w).filter(|(b, _)| off(**b)).map(|(_, w)| w).sum::<f32>() < 0.55
        };
        let at = |i: u32| pose::pose_vertex(m.positions[i as usize].into(), Vec3::Y, m.aux[i as usize], &bones).0;
        let tris = m.indices.chunks_exact(3).filter(|t| t.iter().all(|i| on(*i))).map(|t| ([at(t[0]), at(t[1]), at(t[2])], [t[0], t[1], t[2]].map(|i| m.aux[i as usize]))).collect();
        Trunk { bones, tris }
    }

    /// Where a ray first meets it: the place, the outward normal, the rig of
    /// the cloth there.
    fn hit(&self, from: Vec3, dir: Vec3) -> Option<Place> {
        let mut best: Option<(f32, Vec3, &[[f32; 2]; 3], [f32; 3])> = None;
        for ([a, b, c], aux) in &self.tris {
            let (e, f) = (*b - *a, *c - *a);
            let n = e.cross(f);
            let d = n.dot(dir);
            if d > -1e-9 {
                continue; // Its back, or edge on.
            }
            let t = n.dot(*a - from) / d;
            let q = (from + dir * t - *a).cross(dir);
            let (u, v) = (-f.dot(q) / d, e.dot(q) / d);
            if t > 0.0 && u >= 0.0 && v >= 0.0 && u + v <= 1.0 && best.is_none_or(|b| t < b.0) {
                best = Some((t, n.normalize_or(Vec3::Y), aux, [1.0 - u - v, u, v]));
            }
        }
        best.map(|(t, n, aux, share)| (from + dir * t, n, blend(aux, share)))
    }

    /// A strap's way by the rays that meet its middle, each with half its
    /// width there: its two edges, square across the way it runs. It is
    /// stiff across and pulled tight: it lies on whatever stands out most
    /// under it (the edge of a hood, a seam) and bridges what is hollow.
    fn along(&self, rays: &[(Vec3, Vec3, f32)]) -> Vec<[Place; 2]> {
        let mid: Vec<_> = rays.iter().filter_map(|&(from, dir, half)| Some((self.hit(from, dir)?.0, from, dir, half))).collect();
        let next = |i: usize| (i.saturating_sub(1), (i + 1).min(mid.len() - 1));
        let mut way: Vec<_> = (0..mid.len())
            .filter_map(|i| {
                let ((_, from, dir, half), (a, b)) = (mid[i], next(i));
                let across = (mid[b].0 - mid[a].0).cross(dir).normalize_or(Vec3::Z) * half;
                let on = |u: f32| self.hit(from + across * u, dir);
                let (a, b) = (on(-1.0)?, on(1.0)?);
                let deep = [Some(a), on(-0.5), on(0.0), on(0.5), Some(b)].into_iter().flatten().map(|h| (h.0 - from).dot(dir)).fold(f32::MAX, f32::min);
                Some((from, dir, across, deep, a.2, b.2))
            })
            .collect();
        for _ in 0..4 {
            for i in 1..way.len().saturating_sub(1) {
                let at = |i: usize| way[i].0 + way[i].1 * way[i].3;
                let chord = ((at(i - 1) + at(i + 1)) * 0.5 - way[i].0).dot(way[i].1);
                way[i].3 = way[i].3.min(chord);
            }
        }
        way.into_iter().map(|(from, dir, across, deep, a, b)| [(from - across + dir * deep, -dir, a), (from + across + dir * deep, -dir, b)]).collect()
    }

    /// A strap's way around: from outside toward `c` at each angle in the
    /// plane of `x` and `y`.
    fn around(&self, c: Vec3, x: Vec3, y: Vec3, width: f32, (from, to): (f32, f32), n: usize) -> Vec<[Place; 2]> {
        let ray = |i: usize| {
            let a = from + (to - from) * i as f32 / n as f32;
            let d = x * a.cos() + y * a.sin();
            (c + d * 1.2, -d, width * 0.5)
        };
        self.along(&(0..=n).map(ray).collect::<Vec<_>>())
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
        self.done_in(v0, bone, stuff, match stuff {
            Stuff::Cloth => Fabric::Canvas,
            Stuff::Leather => Fabric::Leather,
            _ => Fabric::Gloss,
        });
    }

    /// The same, of a certain fabric.
    fn done_in(&mut self, v0: usize, bone: usize, stuff: Stuff, fabric: Fabric) {
        self.m.set_aux(v0, rig_aux([bone as u8, 0, 0, 0], [255, 0, 0, 0], stuff));
        self.m.tangents.resize(v0, [0.0; 4]);
        self.m.tangents.resize(self.m.positions.len(), if stuff == Stuff::Lit { [0.0; 4] } else { Cloth::new(fabric, [0.0; 3]).look(1.0, 0.0) });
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

    /// A flat strap laid by its two edges: its face and both sides, every
    /// corner with the cloth under it.
    fn strap(&mut self, trunk: &Trunk, way: &[[Place; 2]], thick: f32, c: Rgb) {
        // Out: square to the strap itself.
        let mid = |i: usize| (way[i][0].0 + way[i][1].0) * 0.5;
        let out = |i: usize| {
            let run = mid((i + 1).min(way.len() - 1)) - mid(i.saturating_sub(1));
            let n = run.cross(way[i][1].0 - way[i][0].0).normalize_or(way[i][0].1);
            n * n.dot(way[i][0].1).signum()
        };
        let way: Vec<[Place; 2]> = way.iter().enumerate().map(|(i, w)| w.map(|p| (p.0, out(i), p.2))).collect();
        for w in way.windows(2) {
            let [a, b, d, e] = [w[0][0], w[0][1], w[1][0], w[1][1]];
            let up = |p: Place| p.0 + p.1 * thick;
            let side = b.0 - a.0 + e.0 - d.0;
            let v0 = self.mark();
            self.m.quad_facing([up(a), up(d), up(e), up(b)], a.1 + b.1 + d.1 + e.1, rgba(c));
            let face = v0..self.mark();
            self.m.quad_facing([a.0, d.0, up(d), up(a)], -side, rgba(dim(c, 0.8)));
            self.m.quad_facing([b.0, e.0, up(e), up(b)], side, rgba(dim(c, 0.8)));
            self.m.set_aux(v0, a.2);
            self.m.tangents.resize(v0, [0.0; 4]);
            self.m.tangents.resize(self.m.positions.len(), Cloth::new(Fabric::Canvas, c).look(1.0, 0.0));
            for i in v0..self.mark() {
                let p = Vec3::from(self.m.positions[i]);
                let on = [a, b, d, e].into_iter().min_by(|x, y| x.0.distance_squared(p).total_cmp(&y.0.distance_squared(p))).unwrap();
                let n = if face.contains(&i) { on.1 } else { self.m.normals[i].into() };
                let (p, n) = pose::unpose_vertex(p, n, on.2, &trunk.bones);
                (self.m.positions[i], self.m.normals[i], self.m.aux[i]) = (p.into(), n.into(), on.2);
            }
        }
    }

    /// Rows of places and the way each faces, smooth.
    fn sheet(&mut self, rows: &[Vec<(Vec3, Vec3)>], c: Rgb, sky: f32) {
        let (v0, w) = (self.mark() as u32, rows[0].len() as u32);
        for (p, n) in rows.iter().flatten() {
            self.m.positions.push((*p).into());
            self.m.normals.push((*n).into());
            self.m.colors.push([c[0], c[1], c[2], sky]);
            self.m.uvs.push([0.0; 2]);
        }
        for (i, r) in rows.windows(2).enumerate() {
            for j in 0..w as usize - 1 {
                let (a, b, d) = (r[0][j].0, r[0][j + 1].0, r[1][j].0);
                let e = r[1][j + 1].0;
                let out = (e - a).cross(d - b).dot(r[0][j].1 + r[1][j + 1].1) > 0.0;
                let [a, b, d, e] = [0, 1, w, w + 1].map(|k| v0 + i as u32 * w + j as u32 + k);
                self.m.indices.extend(if out { [a, b, e, a, e, d] } else { [a, e, b, a, d, e] });
            }
        }
    }

    fn helmet(&mut self, shell: &Shell, face: u32, wear: &RiderWear) {
        use std::f32::consts::PI;
        let (up, paint) = (Shell::HALF[2], wear.helmet);
        // (Lines are there to be seen: light on dark, dark on light.)
        let second = painted(wear.line, 0.45);
        let second = if (light(second) - light(paint)).abs() > 0.06 { second } else if light(paint) > 0.2 { [0.03; 3] } else { [0.52; 3] };
        let design = face / 7 % 4;
        let v0 = self.mark();
        let around = |y: &dyn Fn(f32) -> f32, side: [f32; 2], n: usize, out: f32| -> Vec<(Vec3, Vec3)> { (0..=n).map(|j| side[0] + (side[1] - side[0]) * j as f32 / n as f32).map(|s| shell.at(y(s), s, out)).collect() };
        // The shell, from its lower edge up to its middle, then to the top; in
        // two colors for some.
        let split = if design == 3 { -0.030 } else { 0.0 };
        let below: Vec<_> = (0..=5).map(|i| i as f32 / 5.0).map(|t| around(&|s| Shell::rim(s) + (split - Shell::rim(s)) * t, [-PI, PI], 48, 0.0)).collect();
        let level = |t: f32| (split + (up - split) * (t * PI / 2.0).sin().powf(2.0 / Shell::SQUARE)).min(up * 0.99995);
        let above: Vec<_> = (0..=10).map(|i| i as f32 / 10.0).map(|t| around(&|_| level(t), [-PI, PI], 48, 0.0)).collect();
        self.sheet(&below, if design == 3 { second } else { paint }, 1.0);
        self.sheet(&above, paint, 1.0);
        match design {
            // A stripe from the visor over the top and down the back.
            1 => {
                let across = [-0.021f32, 0.0, 0.021];
                let over = (0..=24).map(|i| 0.42 + (PI - 0.42) * i as f32 / 24.0).map(|t| across.map(|z| shell.over_top(t, z, 0.0007)).to_vec());
                let down = (1..=6).map(|i| (Shell::RIM[1] + 0.006) * i as f32 / 6.0).map(|y| {
                    let r = (shell.middle.x - shell.skin(y, PI).x) / shell.k;
                    across.map(|z| shell.at(y, PI - (z / r).asin(), 0.0007)).to_vec()
                });
                let rows: Vec<Vec<_>> = over.chain(down).collect();
                self.sheet(&rows, second, 1.0);
            }
            // A flash back along either side.
            2 => {
                for s in [-1.0f32, 1.0] {
                    // (Pointed at both ends, its front cut on a slant.)
                    let rows: Vec<Vec<_>> = (0..=14).map(|i| i as f32 / 14.0).map(|t| {
                        let tall = 0.050 * (1.0 - t).powf(0.6).max(0.02);
                        let low = -0.052 + 0.055 * t - 0.5 * tall;
                        [0.0f32, 0.5, 1.0].map(|h| shell.at(low + h * tall * (t / 0.2).min(1.0), s * (1.46 + 1.35 * t), 0.0007)).to_vec()
                    }).collect();
                    self.sheet(&rows, second, 1.0);
                }
            }
            _ => {}
        }
        self.done_in(v0, bone::HEAD, Stuff::Cloth, if wear.shiny { Fabric::Gloss } else { Fabric::Rubber });
        // The visor before the eyes, a dark lens with its frame, and the disc
        // it turns on at either side.
        const REACH: f32 = 1.24;
        let edges = |s: f32| {
            let t = (s.abs() / REACH).powi(3);
            [-0.042 + 0.030 * t, 0.060 - 0.018 * t]
        };
        let lens = |out: f32| -> Vec<Vec<(Vec3, Vec3)>> { (0..=6).map(|i| i as f32 / 6.0).map(|t| around(&|s| { let [a, b] = edges(s); a + (b - a) * t }, [-REACH, REACH], 24, out)).collect() };
        let v0 = self.mark();
        self.sheet(&lens(0.0028), [0.008, 0.009, 0.012], 1.0);
        self.done_in(v0, bone::HEAD, Stuff::Cloth, Fabric::Gloss);
        let v0 = self.mark();
        let (inner, outer) = (lens(0.0030), lens(0.0002));
        let border = |g: &[Vec<(Vec3, Vec3)>]| -> Vec<Vec3> {
            let (h, w) = (g.len() - 1, g[0].len() - 1);
            (0..=w).map(|j| g[0][j].0).chain((1..=h).map(|i| g[i][w].0)).chain((0..w).rev().map(|j| g[h][j].0)).chain((0..h).rev().map(|i| g[i][0].0)).collect()
        };
        let (a, b, mid) = (border(&inner), border(&outer), shell.at(0.0, 0.0, 0.0).0);
        for i in 0..a.len() - 1 {
            self.m.quad_facing([a[i], a[i + 1], b[i + 1], b[i]], (a[i] - mid) * Vec3::new(0.0, 1.0, 1.0), rgba(BLACK));
        }
        for s in [-1.0f32, 1.0] {
            let (c, n) = shell.at(0.016, s * (REACH + 0.10), 0.0);
            let u = Vec3::Y.cross(n).normalize_or(Vec3::X);
            let disc = |r: f32, out: f32| ring(c + n * out * shell.k, u * r * shell.k, n.cross(u) * r * shell.k, 14, 0.0);
            self.m.strip(&[disc(0.020, 0.0), disc(0.020, 0.0030), disc(0.017, 0.0042)], rgba(BLACK));
            self.m.cap(&disc(0.017, 0.0042), n, rgba(BLACK));
        }
        // The rubber along the lower edge.
        let edge: Vec<Vec3> = (0..=40).map(|j| -PI + 2.0 * PI * j as f32 / 40.0).map(|s| shell.at(Shell::rim(s), s, -0.001).0).collect();
        self.bar(&edge, 0.0046 * shell.k, 6, BLACK);
        // Air comes in at the chin and over the brow.
        for (y, side, wide) in [(-0.098f32, 0.0f32, 0.17f32), (0.104, 0.42, 0.11), (0.104, -0.42, 0.11)] {
            let rows: Vec<_> = [-0.0045f32, 0.0045].map(|d| around(&|_| y + d, [side - wide, side + wide], 6, 0.0008)).to_vec();
            self.sheet(&rows, BLACK, 0.5);
        }
        self.done_in(v0, bone::HEAD, Stuff::Cloth, Fabric::Rubber);
        // The lining, from the edge in to the neck.
        let v0 = self.mark();
        let lining: Vec<Vec<(Vec3, Vec3)>> = [(1.0f32, 0.0f32), (0.80, 0.004), (0.62, 0.016)]
            .iter()
            .map(|&(k, y)| {
                (0..=32)
                    .map(|j| -PI + 2.0 * PI * j as f32 / 32.0)
                    .map(|s| {
                        let p = shell.at(Shell::rim(s), s, -0.002).0;
                        let c = Vec3::new(shell.middle.x - 0.012 * shell.k, p.y, 0.0);
                        (c + (p - c) * k + Vec3::Y * y * shell.k, Vec3::NEG_Y)
                    })
                    .collect()
            })
            .collect();
        self.sheet(&lining, BLACK, 0.35);
        self.done(v0, bone::HEAD, Stuff::Cloth);
    }

    // ── bags ─────────────────────────────────────────────────────────────────

    /// A backpack: on the back, or put down by who sits.
    fn pack(&mut self, trunk: &Trunk, k: &PersonKey, c: Rgb, big: f32, band: bool) {
        match pose::resting(k.stance) {
            None => self.backpack(trunk, c, big, band),
            Some((doing, _)) => self.put_down(doing, !k.stance.seated(), c, big),
        }
    }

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
        self.straps(trunk, mid - h * 0.38, webbing(c));
    }

    /// Two straps for what is on the back, down to its lower corners at
    /// `low`.
    fn straps(&mut self, trunk: &Trunk, low: f32, c: Rgb) {
        let sh = (self.rig.side(0, bone::UPPER_ARM) + self.rig.side(1, bone::UPPER_ARM)) * 0.5;
        for s in [-1.0f32, 1.0] {
            // From behind the pack, close to the spine, over the shoulder and
            // down the chest, then, narrower, in a bow back under the arm to
            // the pack's lower corner.
            let shoulder = self.rig.side(1, bone::UPPER_ARM).z;
            let middle = |f: f32| Vec3::new(0.0, sh.y - 0.10, s * shoulder * (0.38 + 0.22 * (f * 3.0).min(1.0)));
            let (over, under) = (self.sides(8, 13), self.sides(7, 15));
            let mut rays: Vec<(Vec3, Vec3, f32)> = (0..=over)
                .map(|i| {
                    let f = i as f32 / over as f32;
                    let a = 3.05 - 3.25 * f;
                    let d = Vec3::new(a.cos(), a.sin(), 0.0);
                    (middle(f) + d * 1.2, -d, 0.017)
                })
                .collect();
            // (Down first, back at last: a quarter of an oval around them.)
            let from = trunk.hit(rays[over].0, rays[over].1).map_or(middle(1.0), |p| p.0);
            let t0 = (from.z * s).atan2(from.x);
            rays.extend((1..=under).map(|i| {
                let f = i as f32 / under as f32;
                let (b, a) = (f * TAU / 4.0).sin_cos();
                let t = t0 + (2.70 - t0) * (1.0 - a);
                let d = Vec3::new(t.cos(), 0.0, t.sin() * s);
                (Vec3::Y * (from.y + (low - from.y) * b) + d * 1.2, -d, 0.017 - 0.008 * (f * 1.7).min(1.0))
            }));
            let way = trunk.along(&rays);
            self.strap(trunk, &way, 0.010, c);
        }
    }

    /// A firefighter's air: a cylinder on its frame, valve down.
    fn air(&mut self, trunk: &Trunk) {
        let sh = self.rig.side(0, bone::UPPER_ARM).y;
        let (h, r) = (0.50, 0.078);
        let mid = sh - 0.05 - h * 0.5;
        let back = [0.4f32, 0.0, -0.4].iter().filter_map(|f| trunk.hit(Vec3::new(-1.0, mid + h * f, 0.0), Vec3::X)).map(|p| p.0.x).fold(f32::MAX, f32::min);
        let x = if back < 1.0 { back } else { -0.12 } - 0.004;
        let n = self.sides(8, 18);
        let v0 = self.mark();
        let frame: Vec<Vec<Vec3>> = [(-0.52, 0.9f32), (-0.50, 1.0), (0.34, 1.0), (0.40, 0.7)].iter().map(|&(y, k)| ring(Vec3::new(x - 0.012, mid + h * y, 0.0), Vec3::X * 0.012, Vec3::Z * 0.105 * k, 8, 0.7)).collect();
        self.m.strip(&frame, rgba(BLACK));
        // The band that holds it, and the valve.
        let c = Vec3::new(x - 0.022 - r, mid, 0.0);
        let band: Vec<Vec<Vec3>> = [0.14f32, 0.19].iter().map(|&y| ring(c + Vec3::Y * (h * y), Vec3::X * (r + 0.004), Vec3::Z * (r + 0.004), n, 0.0)).collect();
        self.m.strip(&band, rgba(BLACK));
        self.bar(&[c - Vec3::Y * (h * 0.60), c - Vec3::Y * (h * 0.46)], 0.022, self.sides(6, 10), BLACK);
        self.done_in(v0, bone::CHEST, Stuff::Cloth, Fabric::Rubber);
        let v0 = self.mark();
        let shell: Vec<Vec<Vec3>> = [(-0.50, 0.36f32), (-0.475, 0.70), (-0.42, 0.95), (-0.36, 1.0), (0.38, 1.0), (0.44, 0.93), (0.485, 0.66), (0.50, 0.30)].iter().map(|&(y, k)| ring(c + Vec3::Y * (h * y), Vec3::X * r * k, Vec3::Z * r * k, n, 0.0)).collect();
        self.m.strip(&shell, rgba(AIR_YELLOW));
        self.done_in(v0, bone::CHEST, Stuff::Cloth, Fabric::Rubber);
        self.straps(trunk, mid - h * 0.44, BLACK);
    }

    /// The branch pipe of a hose where [`pose::hose`] has it, in the right
    /// hand, and the hose from it down behind them to the ground.
    fn branch_pipe(&mut self, tilt: Tilt) {
        let bones = pose::bones(self.rig, &Act { doing: Doing::Hose(tilt), ..Act::default() });
        let (from, to) = pose::hose(self.rig, tilt);
        let (along, s) = (to - from, self.sides(6, 12));
        let hand = bone::SIDE[1] + bone::HAND;
        let v0 = self.mark();
        let pipe = |k: f32, r: f32| (from + along * k, r);
        for (part, c) in [([pipe(0.0, 0.034), pipe(0.10, 0.034)], STEEL), ([pipe(0.10, 0.026), pipe(0.78, 0.026)], PIPE), ([pipe(0.78, 0.040), pipe(1.0, 0.046)], BLACK)] {
            let u = Vec3::Z.cross(along).normalize_or(Vec3::Y);
            let w = along.cross(u).normalize_or(Vec3::Z);
            let rings: Vec<Vec<Vec3>> = part.iter().map(|&(p, r)| ring(p, u * r, w * r, s, 0.0)).collect();
            self.m.strip(&rings, rgba(c));
        }
        // The bail over it, to shut it with.
        let up = Vec3::Z.cross(along).normalize_or(Vec3::Y);
        let up = up * up.y.signum();
        let bail: Vec<Vec3> = [(0.40f32, 0.02f32, -1.0f32), (0.44, 0.085, -1.0), (0.44, 0.085, 1.0), (0.40, 0.02, 1.0)].iter().map(|&(k, h, z)| from + along * k + up * h + Vec3::Z * (0.026 * z)).collect();
        self.bar(&bail, 0.007, self.sides(4, 6), STEEL);
        self.done_in(v0, hand, Stuff::Cloth, Fabric::Rubber);
        self.back(v0, &bones[hand]);
        let v0 = self.mark();
        let (n, end) = (self.sides(5, 12), pose::hose_end(self.rig, tilt));
        let hose: Vec<Vec3> = (0..=n)
            .map(|i| {
                let f = i as f32 / n as f32;
                // Out behind them in one bow, flat on the ground at its end.
                let fall = 1.0 - (1.0 - f).powi(2);
                Vec3::new(from.x + (end.x - from.x) * f, from.y + (end.y - from.y) * fall, from.z + (end.z - from.z) * f + 0.10 * (f * std::f32::consts::PI).sin())
            })
            .collect();
        self.bar(&hose, 0.031, s, [0.42, 0.36, 0.22]);
        self.done(v0, hand, Stuff::Cloth);
        self.back(v0, &bones[hand]);
    }

    /// A cook's apron from the hem of the shirt it is drawn on
    /// (`Pattern::Apron`) down over the thighs.
    fn apron(&mut self, trunk: &Trunk, c: Rgb) {
        let hip = self.rig.side(0, bone::THIGH).y;
        let (wide, top, low) = (0.185, hip + 0.035, hip - 0.40);
        let (rows, cols) = (self.sides(3, 6), self.sides(6, 12));
        let down = |r: f32| r / rows as f32;
        let (y, z) = (|r: f32| top + (low - top) * down(r), |r: f32, i: usize| wide * (i as f32 / cols as f32 * 2.0 - 1.0) * (1.0 + 0.05 * down(r)));
        let front = |y: f32, z: f32| trunk.hit(Vec3::new(1.0, y, z), Vec3::NEG_X).map(|p| p.0.x);
        // As far out as the front of them is, and hanging from there in
        // shallow folds, or from wherever the thighs hold it off below.
        let edge: Vec<f32> = (0..=cols).map(|i| front(top, z(0.0, i) * 0.86).unwrap_or(0.02) + 0.006).collect();
        let most = edge.iter().copied().fold(0.0, f32::max);
        let mut hang = vec![edge.clone()];
        for r in (1..=rows).map(|r| r as f32) {
            let over = &hang[hang.len() - 1];
            let x = |i: usize| {
                let folds = 0.030 + 0.007 * (z(r, i) * 42.0).sin();
                let held = [r - 0.5, r].into_iter().filter_map(|r| front(y(r), z(r, i))).fold(0.0, f32::max) + 0.012;
                (edge[i] + ((most - edge[i]) * 0.55 + folds) * down(r)).max(held).max(over[i])
            };
            let row = (0..=cols).map(x).collect();
            hang.push(row);
        }
        let at = |r: usize, i: usize| Vec3::new(hang[r][i], y(r as f32), z(r as f32, i));
        let v0 = self.mark();
        for r in 0..rows {
            for i in 0..cols {
                let q = [at(r, i), at(r, i + 1), at(r + 1, i + 1), at(r + 1, i)];
                self.m.quad_facing(q, Vec3::X, rgba(c));
                self.m.quad_facing(q.map(|p| p - Vec3::X * 0.004), Vec3::NEG_X, rgba(dim(c, 0.6)));
            }
        }
        self.done_in(v0, bone::PELVIS, Stuff::Cloth, Fabric::Canvas);
        // Below the hips it hangs before the leading thigh.
        for i in v0..self.m.positions.len() {
            let mut all = [0.0; super::SLOTS];
            let [_, y, z] = self.m.positions[i];
            let (hung, right) = (smoothstep(0.0, 0.16, top - y) * 0.94, smoothstep(-0.10, 0.10, z));
            [all[pose::LEAD[0]], all[pose::LEAD[1]]] = [hung * (1.0 - right), hung * right];
            all[bone::PELVIS] = 1.0 - hung;
            self.m.aux[i] = rig_aux_of(&all, Stuff::Cloth);
        }
    }

    /// A pack its owner has put down: under the bench behind their feet, or
    /// on the ground beside them.
    fn put_down(&mut self, doing: Doing, on_ground: bool, c: Rgb, big: f32) {
        let bones = pose::bones(self.rig, &Act { doing, ..Act::default() });
        let (w, h, d) = (0.145 * big, 0.43 * big, 0.085 * big);
        // Its foot, the way up and the way its back faces.
        let (at, up, back) = if on_ground { (Vec3::new(-0.06, 0.0, 0.44), Vec3::new(-0.12, 0.99, 0.0), Vec3::X) } else { (Vec3::new(0.24, d, 0.0), Vec3::NEG_X, Vec3::Y) };
        let side = back.cross(up);
        let v0 = self.mark();
        let n = self.sides(8, 14);
        let body: Vec<Vec<Vec3>> = [(0.0, 0.62f32), (0.06, 0.92), (0.3, 1.0), (0.65, 1.0), (0.90, 0.86), (1.0, 0.52)].iter().map(|&(y, k)| ring(at + up * (h * y), back * d * k, side * w * k, n, 0.45)).collect();
        self.m.strip(&body, rgba(c));
        let bone = if on_ground { bone::PELVIS } else { bone::SIDE[0] + bone::FOOT };
        self.done(v0, bone, Stuff::Cloth);
        self.back(v0, &bones[bone]);
    }

    fn shoulder_bag(&mut self, trunk: &Trunk, c: Rgb, on_ground: bool) {
        let (hip, sh) = (self.rig.side(1, bone::THIGH), self.rig.side(0, bone::UPPER_ARM));
        // Around the body in a plane from the right hip over the left
        // shoulder.
        let (lo, hi) = (Vec3::new(0.0, hip.y + 0.02, hip.z * 1.9), Vec3::new(0.0, sh.y + 0.06, sh.z * 0.55));
        let (u, mid) = ((hi - lo).normalize_or(Vec3::Y), lo.lerp(hi, 0.55));
        let way = trunk.around(mid, Vec3::X, u, 0.036, (-1.22, TAU - 1.92), self.sides(18, 30));
        self.strap(trunk, &way, 0.008, dim(LEATHER, 0.6));
        // A little behind the arm that hangs there.
        let x = -0.08;
        let (at, n) = trunk.hit(Vec3::new(x, hip.y + 0.02, 1.0), Vec3::NEG_Z).map_or((Vec3::new(x, hip.y, hip.z * 1.9), Vec3::Z), |h| (h.0, h.1));
        let at = at + Vec3::new(0.0, if on_ground { 0.06 } else { 0.0 }, 0.030 * n.z.abs());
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
        // [r45-polish] It lies in the palm: on the ball of the thumb and the
        // roots of the fingers, aslant, so that they close around its far edge.
        let (sin, cos) = 0.84f32.sin_cos();
        let face = (face + along * 0.20).normalize();
        let along = along * cos - side * sin;
        let along = (along - face * along.dot(face)).normalize();
        let side = face.cross(along) * face.cross(along).dot(side).signum();
        let c = p + along * 0.012 - side * 0.010 + face * 0.001;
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
            let n = self.sides(4, 7);
            let rays: Vec<_> = (0..=n).map(|i| i as f32 / n as f32).map(|f| (Vec3::new(1.0, y + 0.04 + (sh + 0.005 - y - 0.04) * f, s * (0.05 + 0.035 * f)), Vec3::NEG_X, 0.007)).collect();
            self.strap(trunk, &trunk.along(&rays), 0.005, BLACK);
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
        // (Taut and smooth: it has a sheen of the sky on it.)
        self.done_in(v0, pose::UMBRELLA, Stuff::Cloth, Fabric::Nylon);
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
        // (By fours, so it stands on a corner and is as high as it should be.)
        let n = self.sides(20, 32);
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
        // A basket on some, right before the bars, held up from the axle; the
        // light is on its front, or on a bracket at the stem.
        let basket = has_basket(k).then_some(Vec3::new(0.525, 0.93, 0.0));
        let light = basket.map_or(Vec3::new(0.430, 0.985, 0.0), |c| c + Vec3::new(0.108, 0.060, 0.0));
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
        self.bar(&[seat + Vec3::new(-0.030, 0.02, 0.0), seat + Vec3::Y * 0.02], 0.006, 4, STEEL);
        if let Some(c) = basket {
            for z in [-1.0f32, 1.0] {
                self.bar(&[c + Vec3::Z * (z * 0.10), front + Vec3::Z * (z * 0.052)], 0.004, 4, STEEL);
            }
        } else {
            self.bar(&[head_top + Vec3::Y * 0.035, light], 0.006, 4, STEEL);
        }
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
        // White ahead, red behind; by day a gray lens and a red one.
        let v0 = self.mark();
        self.bar(&[light, light + Vec3::X * 0.038], 0.024, 8, [0.26, 0.26, 0.25]);
        self.bar(&[seat + Vec3::new(-0.05, 0.02, 0.0), seat + Vec3::new(-0.022, 0.02, 0.0)], 0.016, 6, [0.55, 0.015, 0.012]);
        self.done(v0, bone::PELVIS, Stuff::Lit);
        self.m.tangents[v0..].fill([1.0, 4.0, 0.0, 0.0]);
        self.back(v0, &bones[bone::PELVIS]);
        if let Some(c) = basket {
            let v0 = self.mark();
            let rings: Vec<Vec<Vec3>> = [(0.0, 0.85f32), (0.19, 1.0)].iter().map(|&(y, r)| ring(c + Vec3::Y * y, Vec3::X * 0.115 * r, Vec3::Z * 0.155 * r, 8, 0.6)).collect();
            self.m.strip(&rings, rgba([0.13, 0.085, 0.040]));
            self.done(v0, bone::PELVIS, Stuff::Leather);
            self.back(v0, &bones[bone::PELVIS]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people_near::NearExtras;
    use glam::Vec2;

    /// [r45-people] A strap lies on the clothes all the way, whatever its
    /// wearer does: it ran through the chest and the shoulders in places, and
    /// over a child's cap.
    #[test]
    fn straps_lie_on_the_clothes() {
        let of = |(woman, build, years, outfit)| PersonKey { woman, build, years, outfit, child: years < 12, ..PersonKey::default() };
        let mut wearers = [(true, 0u8, 31u8, 0u8), (false, 1, 31, 1), (true, 2, 55, 0), (false, 2, 82, 2), (true, 1, 9, 0)].map(of).to_vec();
        wearers.extend((0..=255).map(|wear| PersonKey { wear, ..of((true, 1, 9, 0)) }).find(|k| Look::of(k, Some(3)).parts().contains(&"cap")));
        assert_eq!(wearers.len(), 6, "a child with a cap");
        for base in wearers {
            for carry in [Carry::Backpack, Carry::ShoulderBag] {
                let old = base.years > 60;
                let key = NearKey { base, extras: NearExtras { carry, old, ..NearExtras::NONE }, face: 3 };
                let look = Look::of(&base, Some(key.face));
                let clothes = look.mesh(Level::Closest);
                let mut m = clothes.clone();
                add(&mut m, &key, &look, Level::Closest);
                let strap = rgba(if carry == Carry::Backpack { webbing(dim(look.accent, 0.8)) } else { dim(LEATHER, 0.6) });
                let faces: Vec<_> = m.indices[clothes.indices.len()..].chunks_exact(6).filter(|q| m.colors[q[0] as usize] == strap).collect();
                assert!(faces.len() > 18, "{carry:?} {base:?}: {} pieces", faces.len());
                let top = faces.iter().flat_map(|q| q.iter()).map(|&i| m.positions[i as usize][1]).fold(0.0, f32::max);
                assert!(top < look.rig.joint[bone::HEAD].y, "{carry:?} {base:?}: a strap as high as the head");
                for (what, act) in [("stands", Act::default()), ("walks", Act { pace: 1.0, phase: 0.15, ..Act::default() }), ("walks", Act { pace: 1.0, phase: 0.65, ..Act::default() }), ("looks at a phone", Act { doing: Doing::Phone, ..Act::default() }), ("sits", Act { doing: Doing::Bench, ..Act::default() })] {
                    let bones = pose::bones(&look.rig, &Act { old, ..act });
                    let trunk = Trunk::of(&clothes, &bones);
                    let at = |i: u32| pose::pose_vertex(m.positions[i as usize].into(), m.normals[i as usize].into(), m.aux[i as usize], &trunk.bones);
                    let mut sunk = 0;
                    for q in &faces {
                        let c = [at(q[0]), at(q[1]), at(q[2]), at(q[5])];
                        let (p, n) = (c.iter().map(|c| c.0).sum::<Vec3>() / 4.0, c.iter().map(|c| c.1).sum::<Vec3>().normalize());
                        let long = c.iter().map(|a| a.0.distance(c[0].0)).fold(0.0, f32::max);
                        assert!(long < 0.20, "{carry:?} {base:?} {what}: a piece {long} m long");
                        // Cloth over the strap's face?
                        sunk += trunk.hit(p + n * 0.05, -n).is_some_and(|h| (h.0 - p).dot(n) > 0.002) as usize;
                    }
                    assert!(sunk * 12 <= faces.len(), "{carry:?} {base:?} {what}: {sunk} of {} pieces under the cloth", faces.len());
                    // A pack's straps start behind it: from straight behind no
                    // end is seen on the shirt.
                    if carry == Carry::Backpack {
                        let from_behind = |i: u32| { let p = at(i).0; Vec2::new(p.z, p.y) };
                        let pack: Vec<[Vec2; 3]> = m.indices[clothes.indices.len()..].chunks_exact(3).filter(|t| m.colors[t[0] as usize] == rgba(dim(look.accent, 0.8))).map(|t| [t[0], t[1], t[2]].map(from_behind)).collect();
                        let covered = |p: Vec2| pack.iter().any(|t| { let s = [0, 1, 2].map(|k| (t[(k + 1) % 3] - t[k]).perp_dot(p - t[k])); s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0) });
                        // (Four corners to a face, faces in order: the first of either strap.)
                        let first = faces.iter().flat_map(|q| q.iter()).copied().min().unwrap();
                        assert!([first, first + 3].into_iter().all(|i| covered(from_behind(i))), "{base:?} {what}: a strap ends beside the pack");
                    }
                }
            }
        }
    }

    /// A cook's thighs stay behind the apron, whichever leg they stand on (one
    /// came out through its edge).
    #[test]
    fn an_apron_hangs_over_the_thighs() {
        for (woman, build, years) in [(true, 0u8, 24u8), (true, 1, 31), (true, 2, 55), (false, 0, 24), (false, 1, 31), (false, 2, 60)] {
            let base = PersonKey { woman, build, years, duty: Duty::Cook, ..PersonKey::default() };
            let look = Look::of(&base, Some(3));
            for level in [Level::Near, Level::Closest] {
                let mut m = look.mesh(level);
                let pants = m.clone();
                add(&mut m, &NearKey { base, extras: NearExtras::NONE, face: 3 }, &look, level);
                let apron = rgba(look.apron.expect("a cook's apron"));
                let faces: Vec<_> = m.indices[pants.indices.len()..].chunks_exact(6).filter(|q| m.colors[q[0] as usize] == apron).collect();
                assert!(faces.len() >= 18, "{base:?}: {} pieces", faces.len());
                for seed in 0..24u32 {
                    let bones = pose::bones(&look.rig, &Act { seed, time: seed as f32 * 3.7, ..Act::default() });
                    let trunk = Trunk::of(&pants, &bones);
                    let through = faces.iter().filter(|q| {
                        let p = [q[0], q[1], q[2], q[5]].map(|i| pose::pose_vertex(m.positions[i as usize].into(), Vec3::Y, m.aux[i as usize], &trunk.bones).0).iter().sum::<Vec3>() / 4.0;
                        trunk.hit(p + Vec3::X * 0.5, Vec3::NEG_X).is_some_and(|h| h.0.x > p.x)
                    });
                    let through = through.count();
                    assert!(through == 0, "{base:?} {level:?} seed {seed}: a leg through {through} of {} pieces", faces.len());
                }
            }
        }
    }

    /// Hands at ease rest on the clothes, not in them: none of a standing
    /// hand is behind cloth both from the front and from its own side.
    #[test]
    fn hands_rest_on_the_clothes() {
        for (woman, build, years, outfit) in [(true, 0u8, 31u8, 0u8), (true, 2, 31, 1), (false, 1, 31, 1), (false, 2, 55, 1), (true, 2, 55, 0), (false, 2, 82, 2), (true, 1, 9, 0)] {
            let base = PersonKey { woman, build, years, outfit, child: years < 12, ..PersonKey::default() };
            let look = Look::of(&base, Some(3));
            let m = look.mesh(Level::Near);
            for seed in 0..60u32 {
                let bones = pose::bones(&look.rig, &Act { seed, time: seed as f32, old: years > 60, ..Act::default() });
                let trunk = Trunk::of(&m, &bones);
                for s in 0..2 {
                    let o = bone::SIDE[s];
                    let hand: Vec<Vec3> = (0..m.positions.len())
                        .filter(|&i| {
                            let (b, w, stuff) = unpack_aux(m.aux[i]);
                            stuff == Stuff::Skin as u32 && b.iter().zip(w).filter(|(b, _)| (o + bone::HAND..=o + bone::THUMB).contains(b)).map(|(_, w)| w).sum::<f32>() > 0.5
                        })
                        .map(|i| pose::pose_vertex(m.positions[i].into(), Vec3::Y, m.aux[i], &trunk.bones).0)
                        .collect();
                    let side = if s == 0 { Vec3::NEG_Z } else { Vec3::Z };
                    let behind = |p: Vec3, way: Vec3| trunk.hit(p + way * 0.6, -way).is_some_and(|h| (h.0 - p).dot(way) > 0.006);
                    let sunk = hand.iter().filter(|p| behind(**p, Vec3::X) && behind(**p, side)).count();
                    assert!(hand.len() > 40 && sunk * 7 <= hand.len(), "{base:?} seed {seed} hand {s}: {sunk} of {} under the cloth", hand.len());
                }
            }
        }
    }
}
