//! [r45-people] A body to draw: a mix of the corner bodies of `nd_people`,
//! its joints in the figure's space, and its parts put into a mesh.

use super::pose::SLOTS;
use crate::MeshData;
use glam::Vec3;
use nd_people::{bone, corner, point, shares, Level, Part, BONES, INSIDE, PARENT, POINTS};
use std::sync::OnceLock;

/// Who is drawn, as the source's shapes are mixed. The game itself knows
/// neither a sex nor a kind of face: both are picked for the drawing alone
/// (`people::person_key`, [`super::look`]) and shown nowhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub man: bool,
    pub years: f32,
    /// -1 thin to 1 heavy.
    pub weight: f32,
    /// -1 slight to 1 strong.
    pub muscle: f32,
    /// Shares of the source's three kinds of face, adding up to 1.
    pub kinds: [f32; 3],
}

impl Body {
    /// The share of every corner body.
    pub fn mix(&self) -> [f32; corner::COUNT] {
        let mut m = [0.0; corner::COUNT];
        let ages = corner::AGES;
        let y = self.years.clamp(ages[0], ages[3]);
        let i = ages[1..3].iter().filter(|a| **a <= y).count();
        let f = (y - ages[i]) / (ages[i + 1] - ages[i]);
        for (age, share) in [(i, 1.0 - f), (i + 1, f)] {
            let base = corner::average(self.man, age);
            m[base] += share;
            let mut toward = |c: Option<usize>, by: f32| {
                if let Some(c) = c {
                    m[c] += share * by;
                    m[base] -= share * by;
                }
            };
            for (k, s) in self.kinds.iter().enumerate() {
                toward(Some(corner::kind(self.man, age, k)), s - 1.0 / 3.0);
            }
            toward(corner::weight(self.man, age, self.weight > 0.0), self.weight.abs());
            toward(corner::muscle(self.man, age, self.muscle > 0.0), self.muscle.abs());
        }
        m
    }
}

/// How far the clothes stand out from the middle joint of the hips, for
/// hands that hang beside them or rest on them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Girth {
    /// At the waist: ahead, and to a side.
    pub waist: [f32; 2],
    /// Where hands hang: ahead, behind, and to a side.
    pub hips: [f32; 3],
    /// Half way down a thigh, ahead of its bone: a sitter's lap.
    pub thigh: f32,
}

/// What clothes hang about the hips.
const ABOUT_HIPS: [&str; 14] = ["tee", "swimtop", "sweater", "shirt", "hoodie", "workjacket", "puffer", "jacket", "coat", "dress", "pants", "jeans", "shorts", "skirt"];

impl Girth {
    /// Of a mix in these clothes: for each, the mix of what it is on the
    /// corner bodies, measured once.
    fn of(mix: &[f32; corner::COUNT], scale: f32, wears: &[&str]) -> Girth {
        static ALL: [OnceLock<Vec<Girth>>; ABOUT_HIPS.len()] = [const { OnceLock::new() }; ABOUT_HIPS.len()];
        let mut most = Girth::default();
        for (name, all) in ABOUT_HIPS.iter().zip(&ALL).filter(|(n, _)| wears.contains(n)) {
            let all = all.get_or_init(|| (0..corner::COUNT).map(|c| Girth::measured(nd_people::part(name), c)).collect());
            let mut g = Girth::default();
            for (c, w) in shares(mix) {
                g.each(&all[c], |to, from| *to += from * w * scale);
            }
            most.each(&g, |to, from| *to = to.max(from));
        }
        most
    }

    fn each(&mut self, other: &Girth, f: impl Fn(&mut f32, f32)) {
        let mine = self.waist.iter_mut().chain(&mut self.hips).chain([&mut self.thigh]);
        mine.zip(other.waist.into_iter().chain(other.hips).chain([other.thigh])).for_each(|(to, from)| f(to, from));
    }

    /// Of a piece of clothing on a corner body, as large as the source has
    /// it.
    fn measured(part: &Part, c: usize) -> Girth {
        let mut mix = [0.0; corner::COUNT];
        mix[c] = 1.0;
        let points = &nd_people::body().points[c];
        let r = Rig::bones_only(&mix, points[point::CROWN][1] - points[point::SOLE][1]);
        let mut g = Girth::default();
        let size = r.leg() / 0.85;
        let on_arm = |i: usize| {
            let arm = |b: &u8| bone::SIDE.iter().any(|s| (s + bone::UPPER_ARM..=s + bone::THUMB).contains(&(*b as usize)));
            part.bones[i].iter().zip(part.weights[i]).filter(|(b, _)| arm(b)).map(|(_, w)| u32::from(w)).sum::<u32>() > 100
        };
        let (hip, knee) = (r.side(1, bone::THIGH), r.side(1, bone::SHIN));
        let n = part.levels[Level::Near as usize].positions;
        for (_, p) in part.shape(&mix, &[], n).into_iter().enumerate().filter(|(i, _)| !on_arm(*i)) {
            let d = (r.place(p) - r.joint[bone::PELVIS]) / size;
            let most = |m: &mut f32, v: f32| *m = m.max(v * size);
            if (0.0..0.12).contains(&d.y) {
                most(&mut g.waist[1], d.z.abs());
                if d.z.abs() < 0.08 {
                    most(&mut g.waist[0], d.x);
                }
            }
            if (-0.17..0.0).contains(&d.y) {
                most(&mut g.hips[0], d.x);
                most(&mut g.hips[1], -d.x);
                most(&mut g.hips[2], d.z.abs());
            }
            let p = r.place(p);
            let down = (hip.y - p.y) / (hip.y - knee.y);
            let bone = hip.lerp(knee, down);
            if (0.4..0.8).contains(&down) && (p.z.abs() - bone.z).abs() < 0.05 * size {
                g.thigh = g.thigh.max(p.x - bone.x);
            }
        }
        g
    }
}

/// A body's joints and points in the figure's space: +X ahead, +Y up, the
/// left hand on the -Z side, the ground at 0 and the crown at the height
/// asked for. All of it as the parts are drawn: arms a little out, palms in.
#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub joint: [Vec3; BONES],
    pub point: [Vec3; POINTS],
    pub girth: Girth,
    /// One piece of clothing hangs around both bare legs: whoever sits keeps
    /// the knees together.
    pub skirt: bool,
    scale: f32,
    sole: f32,
}

impl Rig {
    /// Of a mix as tall as `crown_m`, in clothes of these parts.
    pub fn new(mix: &[f32; corner::COUNT], crown_m: f32, wears: &[&str]) -> Self {
        let mut r = Rig::bones_only(mix, crown_m);
        r.girth = Girth::of(mix, r.scale, wears);
        r.skirt = wears.iter().any(|w| ["skirt", "dress"].contains(w));
        r
    }

    fn bones_only(mix: &[f32; corner::COUNT], crown_m: f32) -> Self {
        let b = nd_people::body();
        let mut point = [Vec3::ZERO; POINTS];
        let mut joint = [Vec3::ZERO; BONES];
        for (c, w) in shares(mix) {
            for (to, from) in point.iter_mut().zip(&b.points[c]).chain(joint.iter_mut().zip(&b.joints[c])) {
                *to += Vec3::from(*from) * w;
            }
        }
        let sole = point[point::SOLE].y;
        let mut r = Rig { joint, point, girth: Girth::default(), skirt: false, scale: crown_m / (point[point::CROWN].y - sole).max(0.1), sole };
        r.joint = joint.map(|p| r.place(p.into()));
        r.point = point.map(|p| r.place(p.into()));
        r
    }

    /// A point of the source's space in the figure's.
    pub fn place(&self, p: [f32; 3]) -> Vec3 {
        Vec3::new(p[2], p[1] - self.sole, -p[0]) * self.scale
    }

    /// A joint of one side (0 the person's left).
    pub fn side(&self, side: usize, b: usize) -> Vec3 {
        self.joint[bone::SIDE[side] + b]
    }

    pub fn side_point(&self, side: usize, p: usize) -> Vec3 {
        self.point[point::SIDE[side] + p]
    }

    /// Hip to ankle along the bones.
    pub fn leg(&self) -> f32 {
        let j = |b| self.side(0, b);
        j(bone::THIGH).distance(j(bone::SHIN)) + j(bone::SHIN).distance(j(bone::FOOT))
    }
}

/// What a vertex is made of, for the near material's shader
/// (`nd_app` `render/people_surface.wgsl`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stuff {
    Cloth = 0,
    Skin = 1,
    Eye = 2,
    /// Straight hair.
    Hair = 3,
    /// Shoes, belts, bags, a saddle.
    Leather = 4,
    /// Gives light of its own: a phone's screen, lit trim.
    Lit = 5,
    Metal = 6,
    WavyHair = 7,
    CoilyHair = 8,
}

impl Stuff {
    pub fn is_hair(self) -> bool {
        matches!(self, Stuff::Hair | Stuff::WavyHair | Stuff::CoilyHair)
    }
}

/// The rig channel of a vertex (the second UV set): four bones, each a digit
/// to the base [`SLOTS`], and what it is made of over them in the first
/// number, three of the four weights (of 255) in the second; both whole
/// numbers a float holds exactly.
pub fn rig_aux(bones: [u8; 4], weights: [u8; 4], stuff: Stuff) -> [f32; 2] {
    let b = bones.iter().rev().fold(stuff as u32, |a, b| a * SLOTS as u32 + u32::from(*b));
    let w = weights[..3].iter().enumerate().fold(0u32, |a, (i, w)| a | (*w as u32) << (8 * i));
    [b as f32, w as f32]
}

/// (Up to the last of [`Stuff`].)
const _: () = assert!((SLOTS as u64).pow(4) * (Stuff::CoilyHair as u64 + 1) <= 1 << 24);

/// The rig channel of the strongest four of all bones' weights.
pub fn rig_aux_of(all: &[f32; SLOTS], stuff: Stuff) -> [f32; 2] {
    let mut top: [usize; SLOTS] = std::array::from_fn(|i| i);
    top.sort_by(|a, b| all[*b].total_cmp(&all[*a]));
    let sum: f32 = top[..4].iter().map(|b| all[*b]).sum();
    let mut w: [u8; 4] = std::array::from_fn(|i| (all[top[i]] / sum.max(1e-6) * 255.0).round() as u8);
    w[0] = 255 - w[1..].iter().sum::<u8>();
    rig_aux(std::array::from_fn(|i| if w[i] > 0 { top[i] as u8 } else { 0 }), w, stuff)
}

/// [`rig_aux`] read back: bones, weights (adding up to 1), what it is.
pub fn unpack_aux(aux: [f32; 2]) -> ([usize; 4], [f32; 4], u32) {
    let (mut b, w) = (aux[0] as u32, aux[1] as u32);
    let bones = std::array::from_fn(|_| {
        let bone = b as usize % SLOTS;
        b /= SLOTS as u32;
        bone
    });
    let mut weights: [f32; 4] = std::array::from_fn(|i| if i < 3 { ((w >> (8 * i)) & 255) as f32 / 255.0 } else { 0.0 });
    weights[3] = (1.0 - weights[0] - weights[1] - weights[2]).max(0.0);
    (bones, weights, b)
}

/// What a part's painter is told of a vertex.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub level: Level,
    /// Which cloth of the part (0 its main one).
    pub band: u8,
    /// A head: how much it is scalp; cloth: how far from its border, 1 for
    /// 5 cm and more; hair: how much of it is there.
    pub tone: f32,
    pub uv: [f32; 2],
    /// How open to the sky it is.
    pub sky: f32,
    /// How much it is where a limb bends and cloth creases.
    pub crease: f32,
}

/// What it gives back: a color (linear; the alpha is how open to the sky it
/// is, or for hair how much of it is there), what it is made of and the four
/// numbers of its look, which go to the shader as the tangent.
#[derive(Clone, Copy, Debug)]
pub struct Painted {
    pub color: [f32; 4],
    pub stuff: Stuff,
    pub look: [f32; 4],
}

pub type Painter = dyn Fn(&Spot) -> Painted + Send + Sync;

/// A color as one number for a look: six bits a channel, square rooted
/// (`second_color` in the shader reads it).
pub fn packed(c: [f32; 3]) -> f32 {
    c.iter().fold(0u32, |a, v| a << 6 | (v.clamp(0.0, 1.0).sqrt() * 63.0).round() as u32) as f32
}

/// How much a vertex is where a limb bends: shared evenly between the bones
/// on both sides of a joint, 1.
fn crease(bones: &[u8; 4], weights: &[u8; 4]) -> f32 {
    let mut sum = 0.0;
    for i in 0..4 {
        for j in 0..i {
            let (a, b) = (bones[i] as usize, bones[j] as usize);
            if weights[i] > 0 && weights[j] > 0 && a != b && (PARENT[a] == b || PARENT[b] == a) {
                // (The back bends little.)
                let much = if a < bone::SIDE[0] && b < bone::SIDE[0] { 1.6 } else { 4.0 };
                sum += much * f32::from(weights[i]) * f32::from(weights[j]) / (255.0 * 255.0);
            }
        }
    }
    sum.min(1.0)
}

/// Add a part of a person to a mesh, standing as the parts are drawn (pose it
/// in the shader, or with [`super::pose::bake`]), but the cloth of band
/// `without` and its lining.
#[allow(clippy::too_many_arguments)]
pub fn add_part(m: &mut MeshData, part: &Part, level: Level, mix: &[f32; corner::COUNT], face: &[f32], rig: &Rig, without: Option<u8>, paint: &Painter) {
    let l = &part.levels[level as usize];
    if l.indices.is_empty() {
        return;
    }
    let p: Vec<Vec3> = part.shape(mix, face, l.positions).into_iter().map(Vec3::from).collect();
    // The normals of the outside and of the lining: where they meet, on the
    // edge of a hem, each has its own (lit as one, a collar's edge was black).
    let mut n = vec![[Vec3::ZERO; 2]; l.positions];
    for f in l.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| part.at[f[i] as usize] as usize);
        let k = (p[b] - p[a]).cross(p[c] - p[a]);
        for i in [a, b, c] {
            n[i][usize::from(part.band[f[0] as usize] >= INSIDE)] += k;
        }
    }
    let kept = |f: &&[u16]| without.is_none_or(|b| f.iter().any(|&i| ![b, INSIDE + b].contains(&part.band[i as usize])));
    let mut to = vec![u32::MAX; l.vertices];
    for f in l.indices.chunks_exact(3).filter(kept) {
        f.iter().for_each(|&v| to[v as usize] = 0);
    }
    for v in (0..l.vertices).filter(|v| to[*v] == 0).collect::<Vec<_>>() {
        to[v] = m.positions.len() as u32;
        let i = part.at[v] as usize;
        let inside = part.band[v] >= INSIDE;
        let lift = if inside && n[i][0] != Vec3::ZERO { Vec3::ZERO } else { Vec3::from(l.lift[i]) };
        let lit = (n[i][usize::from(inside)].normalize_or(Vec3::Y) + lift).normalize_or(Vec3::Y);
        let spot = Spot { level, band: part.band[v], tone: l.tone[i] as f32 / 255.0, uv: part.uv[v], sky: l.sky[i] as f32 / 255.0, crease: crease(&part.bones[i], &part.weights[i]) };
        let c = paint(&spot);
        m.positions.push(rig.place(p[i].into()).into());
        m.normals.push([lit.z, lit.y, -lit.x]);
        m.colors.push(c.color);
        m.uvs.push(part.uv[v]);
        m.tangents.push(c.look);
        m.aux.push(rig_aux(part.bones[i], part.weights[i], c.stuff));
    }
    m.indices.extend(l.indices.chunks_exact(3).filter(kept).flatten().map(|&i| to[i as usize]));
}
