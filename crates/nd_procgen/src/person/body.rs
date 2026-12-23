//! [r45-people] A body to draw: a mix of the corner bodies of `nd_people`,
//! its joints in the figure's space, and its parts put into a mesh.

use crate::MeshData;
use glam::Vec3;
use nd_people::{bone, corner, point, shares, Level, Part, BONES, POINTS};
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
}

impl Girth {
    /// Of a mix: the mix of the corner bodies' own, each measured once.
    fn of(mix: &[f32; corner::COUNT], scale: f32) -> Girth {
        static CORNERS: OnceLock<Vec<Girth>> = OnceLock::new();
        let all = CORNERS.get_or_init(|| (0..corner::COUNT).map(Girth::measured).collect());
        let mut g = Girth::default();
        for (c, w) in shares(mix) {
            let k = w * scale;
            for (to, from) in g.waist.iter_mut().zip(all[c].waist).chain(g.hips.iter_mut().zip(all[c].hips)) {
                *to += from * k;
            }
        }
        g
    }

    /// Of a top and long pants (the others lie closer) on a corner body, as
    /// large as the source has it.
    fn measured(c: usize) -> Girth {
        let mut mix = [0.0; corner::COUNT];
        mix[c] = 1.0;
        let points = &nd_people::body().points[c];
        let r = Rig::bones_only(&mix, points[point::CROWN][1] - points[point::SOLE][1]);
        let mut g = Girth::default();
        let size = r.leg() / 0.85;
        for part in ["sweater", "pants"].map(nd_people::part) {
            let on_arm = |i: usize| {
                let arm = |b: &u8| bone::SIDE.iter().any(|s| (s + bone::UPPER_ARM..=s + bone::THUMB).contains(&(*b as usize)));
                part.bones[i].iter().zip(part.weights[i]).filter(|(b, _)| arm(b)).map(|(_, w)| u32::from(w)).sum::<u32>() > 100
            };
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
    scale: f32,
    sole: f32,
}

impl Rig {
    pub fn new(mix: &[f32; corner::COUNT], crown_m: f32) -> Self {
        let mut r = Rig::bones_only(mix, crown_m);
        r.girth = Girth::of(mix, r.scale);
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
        let mut r = Rig { joint, point, girth: Girth::default(), scale: crown_m / (point[point::CROWN].y - sole).max(0.1), sole };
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
/// (`nd_app` `render/near_people.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stuff {
    Cloth = 0,
    Skin = 1,
    Eye = 2,
    Hair = 3,
    /// Shoes, belts, bags, a saddle.
    Leather = 4,
    /// Gives light of its own: a phone's screen, lit trim.
    Lit = 5,
    Metal = 6,
}

/// The rig channel of a vertex (the second UV set): four bones and what it is
/// made of in the first number, three of the four weights (of 255) in the
/// second; both whole numbers a float holds exactly.
pub fn rig_aux(bones: [u8; 4], weights: [u8; 4], stuff: Stuff) -> [f32; 2] {
    let b = bones.iter().enumerate().fold(0u32, |a, (i, b)| a | (*b as u32) << (5 * i));
    let w = weights[..3].iter().enumerate().fold(0u32, |a, (i, w)| a | (*w as u32) << (8 * i));
    [(b | (stuff as u32) << 20) as f32, w as f32]
}

/// [`rig_aux`] read back: bones, weights (adding up to 1), what it is.
pub fn unpack_aux(aux: [f32; 2]) -> ([usize; 4], [f32; 4], u32) {
    let (b, w) = (aux[0] as u32, aux[1] as u32);
    let bones = std::array::from_fn(|i| ((b >> (5 * i)) & 31) as usize);
    let mut weights: [f32; 4] = std::array::from_fn(|i| if i < 3 { ((w >> (8 * i)) & 255) as f32 / 255.0 } else { 0.0 });
    weights[3] = (1.0 - weights[0] - weights[1] - weights[2]).max(0.0);
    (bones, weights, b >> 20)
}

/// What a part's painter is told of a vertex.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// Which cloth of the part (0 its main one).
    pub band: u8,
    /// Skin: how much it is lips, 0 to 1.
    pub tone: f32,
    pub uv: [f32; 2],
}

/// Add a part of a person to a mesh, standing as the parts are drawn (pose it
/// in the shader, or with [`super::pose::bake`]). `paint`: its color, linear.
/// The colors' alpha is how open to the sky the vertex is.
#[allow(clippy::too_many_arguments)]
pub fn add_part(m: &mut MeshData, part: &Part, level: Level, mix: &[f32; corner::COUNT], face: &[f32], rig: &Rig, stuff: Stuff, paint: &dyn Fn(Spot) -> [f32; 3]) {
    let l = &part.levels[level as usize];
    if l.indices.is_empty() {
        return;
    }
    let p: Vec<Vec3> = part.shape(mix, face, l.positions).into_iter().map(Vec3::from).collect();
    let mut n = vec![Vec3::ZERO; l.positions];
    for f in l.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| part.at[f[i] as usize] as usize);
        let k = (p[b] - p[a]).cross(p[c] - p[a]);
        for i in [a, b, c] {
            n[i] += k;
        }
    }
    let v0 = m.positions.len() as u32;
    for v in 0..l.vertices {
        let i = part.at[v] as usize;
        let lit = (n[i].normalize_or(Vec3::Y) + Vec3::from(l.lift[i])).normalize_or(Vec3::Y);
        let c = paint(Spot { band: part.band[v], tone: l.tone[i] as f32 / 255.0, uv: part.uv[v] });
        m.positions.push(rig.place(p[i].into()).into());
        m.normals.push([lit.z, lit.y, -lit.x]);
        m.colors.push([c[0], c[1], c[2], l.sky[i] as f32 / 255.0]);
        m.uvs.push(part.uv[v]);
        m.tangents.push([1.0, 0.0, 0.0, 1.0]);
        m.aux.push(rig_aux(part.bones[i], part.weights[i], stuff));
    }
    m.indices.extend(l.indices.iter().map(|&i| v0 + i as u32));
}
