//! [r46-trees] Pictures of a plant from many sides: what a far tree is
//! drawn with (octahedral impostors).
//!
//! The pictures are taken of the near tree's own model
//! ([`crate::terrain::forest::draw_model`]), in software, on whatever thread
//! asks: nothing here knows a graphics card, so a test can hold a picture
//! against the model it was taken of. [`shoot`] draws a model's triangles
//! seen from one direction, orthographic, every leaf card cut out by the
//! foliage atlas's own alpha.

use crate::mesh::MeshData;
use crate::surface::{Geometry, Lod, Surface};
use crate::trees::LeafCell;
use glam::{Vec2, Vec3, Vec4};

/// The foliage atlas, decoded, as the pictures read it (every mip).
pub struct LeafAtlas {
    levels: Vec<Level>,
}

struct Level {
    w: usize,
    h: usize,
    /// Color (sRGB) and alpha, four bytes a texel.
    rgba: Vec<u8>,
    /// The normal map, four bytes a texel (x and y in the first two).
    normal: Vec<u8>,
}

impl LeafAtlas {
    /// From the atlas's color and normal maps, each its RGBA8 mips one after
    /// the other, the largest first (`nd_textures::decode_rgba8`).
    pub fn new(w: usize, h: usize, rgba: &[u8], normal: &[u8]) -> Self {
        let mut levels = Vec::new();
        let (mut w, mut h, mut at) = (w, h, 0);
        while at + w * h * 4 <= rgba.len().min(normal.len()) {
            let n = w * h * 4;
            levels.push(Level { w, h, rgba: rgba[at..at + n].to_vec(), normal: normal[at..at + n].to_vec() });
            at += n;
            if w == 1 && h == 1 {
                break;
            }
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        Self { levels }
    }

    /// (width, height) of the largest level.
    pub fn size(&self) -> (usize, usize) {
        self.levels.first().map_or((1, 1), |l| (l.w, l.h))
    }

    pub fn mips(&self) -> usize {
        self.levels.len()
    }

    /// The alpha (0..1) of the texel under `uv` at a mip.
    pub fn alpha(&self, mip: usize, uv: Vec2) -> f32 {
        let l = &self.levels[mip.min(self.levels.len() - 1)];
        l.rgba[l.at(uv) + 3] as f32 / 255.0
    }

    /// A mip's own size and its alphas, row by row (v 0 first).
    pub fn alphas(&self, mip: usize) -> (usize, usize, impl Fn(usize, usize) -> f32 + '_) {
        let l = &self.levels[mip.min(self.levels.len() - 1)];
        (l.w, l.h, move |x, y| l.rgba[(y * l.w + x) * 4 + 3] as f32 / 255.0)
    }
}

impl Level {
    /// Where the texel under `uv` starts.
    fn at(&self, uv: Vec2) -> usize {
        let x = ((uv.x * self.w as f32) as isize).clamp(0, self.w as isize - 1) as usize;
        let y = ((uv.y * self.h as f32) as isize).clamp(0, self.h as isize - 1) as usize;
        (y * self.w + x) * 4
    }
}

/// What a triangle of a plant is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// A leaf card, cut out by the atlas.
    Leaf,
    /// A crown's closed middle, cut out as a card is.
    Core,
    /// Trunk and limbs.
    Bark,
    /// Anything else a plant is made of (a cactus's body).
    Body,
}

/// A plant's near model as one list of triangles: every layer of it, the far
/// crown left out.
#[derive(Default)]
pub struct Model {
    pos: Vec<Vec3>,
    normal: Vec<Vec3>,
    tangent: Vec<Vec4>,
    uv: Vec<Vec2>,
    color: Vec<Vec3>,
    tri: Vec<([u32; 3], Part)>,
}

impl Model {
    pub fn of(g: &Geometry) -> Self {
        let mut me = Self::default();
        for (s, m) in g.iter() {
            me.add(s, m);
        }
        for lod in Lod::DETAIL {
            for (s, m) in g.detail_iter(lod) {
                me.add(s, m);
            }
        }
        me
    }

    fn add(&mut self, s: Surface, m: &MeshData) {
        let base = self.pos.len() as u32;
        self.pos.extend(m.positions.iter().map(|p| Vec3::from(*p)));
        self.normal.extend(m.normals.iter().map(|n| Vec3::from(*n)));
        self.color.extend(m.colors.iter().map(|c| Vec3::new(c[0], c[1], c[2])));
        for i in 0..m.positions.len() {
            // (A crown's middle has its u one atlas over: `LeafCell::in_core`.)
            self.uv.push(m.uvs.get(i).map_or(Vec2::ZERO, |u| Vec2::from(*u) + if s == Surface::Leaves && LeafCell::in_core(*u) { Vec2::X } else { Vec2::ZERO }));
            self.tangent.push(m.tangents.get(i).map_or(Vec4::new(1.0, 0.0, 0.0, 1.0), |t| Vec4::from(*t)));
        }
        for t in m.indices.chunks_exact(3) {
            let uvs = [t[0], t[1], t[2]].map(|i| m.uvs.get(i as usize).copied().unwrap_or([0.0; 2]));
            let part = match s {
                Surface::Leaves if uvs.iter().all(|u| LeafCell::in_shell(*u)) => continue,
                Surface::Leaves if uvs.iter().all(|u| LeafCell::in_core(*u)) => Part::Core,
                Surface::Leaves => Part::Leaf,
                Surface::Bark => Part::Bark,
                _ => Part::Body,
            };
            self.tri.push(([base + t[0], base + t[1], base + t[2]], part));
        }
    }

    pub fn triangles(&self) -> usize {
        self.tri.len()
    }

    /// What a sample shows, without light: its color (linear; a leaf's own
    /// texture over its vertex color, as the foliage material has it) and
    /// its normal (the leaf's photo normal on the card's).
    pub fn look(&self, film: &Film, i: usize, atlas: &LeafAtlas) -> (Vec3, Vec3) {
        let (t, part) = self.tri[film.tri[i] as usize];
        let [v, w] = film.at[i];
        let u = 1.0 - v - w;
        let [a, b, c] = t.map(|k| k as usize);
        let color = self.color[a] * u + self.color[b] * v + self.color[c] * w;
        let normal = (self.normal[a] * u + self.normal[b] * v + self.normal[c] * w).normalize_or(Vec3::Y);
        if !matches!(part, Part::Leaf | Part::Core) {
            return (color, normal);
        }
        let uv = self.uv[a] * u + self.uv[b] * v + self.uv[c] * w;
        let l = &atlas.levels[2.min(atlas.levels.len() - 1)];
        let at = l.at(uv);
        let lin = |v: u8| { let x = v as f32 / 255.0; if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
        let tex = Vec3::new(lin(l.rgba[at]), lin(l.rgba[at + 1]), lin(l.rgba[at + 2])) * ALBEDO_GAIN;
        let tan = self.tangent[a] * u + self.tangent[b] * v + self.tangent[c] * w;
        let hand = self.tangent[a].w;
        let tx = tan.truncate();
        let ty = normal.cross(tx) * hand;
        let (nx, ny) = (l.normal[at] as f32 / 127.5 - 1.0, l.normal[at + 1] as f32 / 127.5 - 1.0);
        let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
        (color * tex, (tx * nx + ty * ny + normal * nz).normalize_or(normal))
    }

    /// The lowest and highest points of its triangles.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.tri.iter().flat_map(|(t, _)| t).fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), &i| (lo.min(self.pos[i as usize]), hi.max(self.pos[i as usize])))
    }
}

/// Where a picture is taken from: far off along `to`, orthographic, a square
/// of half side `radius` round `center`.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub to: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub center: Vec3,
    pub radius: f32,
}

impl View {
    /// Seen from the direction `to` (unit, toward the viewer), the plant's
    /// up the picture's up.
    pub fn from(to: Vec3, center: Vec3, radius: f32) -> Self {
        let right = Vec3::Y.cross(to).try_normalize().unwrap_or(Vec3::X);
        View { to, right, up: to.cross(right), center, radius }
    }
}

/// One picture before it is developed: for each sample the triangle seen
/// (`NONE` for the sky), where on it, and how far toward the viewer it lies
/// (in radii of the view, from its center).
pub struct Film {
    /// Samples a side.
    pub n: usize,
    pub tri: Vec<u32>,
    pub at: Vec<[f32; 2]>,
    pub depth: Vec<f32>,
}

impl Film {
    pub const NONE: u32 = u32::MAX;

    /// What the sample `i` shows.
    pub fn part(&self, m: &Model, i: usize) -> Option<Part> {
        (self.tri[i] != Self::NONE).then(|| m.tri[self.tri[i] as usize].1)
    }

    /// The point of the model the sample `i` shows.
    pub fn point(&self, m: &Model, i: usize) -> Option<Vec3> {
        (self.tri[i] != Self::NONE).then(|| {
            let [a, b, c] = m.tri[self.tri[i] as usize].0.map(|k| m.pos[k as usize]);
            let [v, w] = self.at[i];
            a + (b - a) * v + (c - a) * w
        })
    }
}

/// A texture set's color is stored at a mean of 0.5: this brings it back
/// (`nd_app` `materials.rs` `ALBEDO_GAIN`).
pub const ALBEDO_GAIN: f32 = 1.45;

/// The alpha a leaf card is cut at up close (`nd_app` `foliage.rs`
/// `leaf_cut`, the atlas's own coverage).
pub const LEAF_CUT: f32 = 0.5;

/// Draw the model as seen from `view` on `n` x `n` samples (row 0 at the
/// bottom).
pub fn shoot(m: &Model, view: &View, n: usize, atlas: &LeafAtlas) -> Film {
    let mut film = Film { n, tri: vec![Film::NONE; n * n], at: vec![[0.0; 2]; n * n], depth: vec![f32::MIN; n * n] };
    let k = n as f32 * 0.5 / view.radius.max(1e-6);
    let seen: Vec<Vec3> = m
        .pos
        .iter()
        .map(|p| {
            let d = *p - view.center;
            Vec3::new(d.dot(view.right) * k + n as f32 * 0.5, d.dot(view.up) * k + n as f32 * 0.5, d.dot(view.to) / view.radius.max(1e-6))
        })
        .collect();
    // The nearest first: what they hide is never looked up in the atlas.
    let mut order: Vec<(f32, u32)> = m.tri.iter().enumerate().map(|(i, (t, _))| (t.iter().map(|&v| seen[v as usize].z).sum::<f32>(), i as u32)).collect();
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let (aw, ah) = atlas.size();
    let cut = (LEAF_CUT * 255.0) as u8;
    for (_, ti) in order {
        let (t, part) = m.tri[ti as usize];
        let [a, b, c] = t.map(|v| seen[v as usize]);
        let (ab, ac) = (b - a, c - a);
        let area = ab.x * ac.y - ab.y * ac.x;
        if area.abs() < 1e-7 {
            continue;
        }
        // How the two shares (of b and of c), the depth and the UV change
        // over the picture.
        let (vx, vy) = (ac.y / area, -ac.x / area);
        let (wx, wy) = (-ab.y / area, ab.x / area);
        let (zx, zy) = (ab.z * vx + ac.z * wx, ab.z * vy + ac.z * wy);
        let leaf = matches!(part, Part::Leaf | Part::Core).then(|| {
            let [ua, ub, uc] = t.map(|v| m.uv[v as usize]);
            let (du, dw) = (ub - ua, uc - ua);
            let (ux, uy) = (du * vx + dw * wx, du * vy + dw * wy);
            // The mip whose texels are as fine as the samples across the
            // card's narrow way (a card seen aslant keeps its leaves).
            let s = Vec2::new(aw as f32, ah as f32);
            let (gx, gy) = (ux * s, uy * s);
            let (e, f, g) = (gx.length_squared(), gx.dot(gy), gy.length_squared());
            let root = ((e - g) * (e - g) * 0.25 + f * f).sqrt();
            let (big, small) = ((e + g) * 0.5 + root, ((e + g) * 0.5 - root).max(0.0));
            let mip = (0.5 * small.max(big / 64.0).max(1.0).log2()).floor() as usize;
            (ua, ux, uy, &atlas.levels[mip.min(atlas.levels.len() - 1)])
        });
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let y0 = (lo.y - 0.5).ceil().max(0.0) as usize;
        let y1 = (hi.y - 0.5).floor().min(n as f32 - 1.0);
        if y1 < y0 as f32 {
            continue;
        }
        for y in y0..=y1 as usize {
            let py = y as f32 + 0.5 - a.y;
            // The row's samples inside all three edges.
            let (mut x0, mut x1) = (lo.x - 0.5, hi.x - 0.5);
            let edge = |e0: f32, ex: f32, x0: &mut f32, x1: &mut f32| {
                // e0 + ex x >= 0
                if ex > 1e-12 {
                    *x0 = x0.max(-e0 / ex);
                } else if ex < -1e-12 {
                    *x1 = x1.min(-e0 / ex);
                } else if e0 < 0.0 {
                    *x1 = f32::MIN;
                }
            };
            let ox = 0.5 - a.x;
            let (v0, w0) = (vx * ox + vy * py, wx * ox + wy * py);
            edge(v0, vx, &mut x0, &mut x1);
            edge(w0, wx, &mut x0, &mut x1);
            edge(1.0 - v0 - w0, -vx - wx, &mut x0, &mut x1);
            let (x0, x1) = (x0.ceil().max(0.0), x1.floor().min(n as f32 - 1.0));
            if x1 < x0 {
                continue;
            }
            for x in x0 as usize..=x1 as usize {
                let i = y * n + x;
                let px = x as f32 + ox;
                let z = a.z + zx * px + zy * py;
                if z <= film.depth[i] {
                    continue;
                }
                if let Some((ua, ux, uy, l)) = &leaf {
                    let uv = *ua + *ux * px + *uy * py;
                    if l.rgba[l.at(uv) + 3] < cut {
                        continue;
                    }
                }
                film.depth[i] = z;
                film.tri[i] = ti;
                film.at[i] = [v0 + vx * x as f32, w0 + wx * x as f32];
            }
        }
    }
    film
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The atlas the game is built with.
    pub(crate) fn atlas() -> &'static LeafAtlas {
        static A: std::sync::OnceLock<LeafAtlas> = std::sync::OnceLock::new();
        A.get_or_init(|| {
            let s = nd_textures::get("foliage").expect("the foliage set");
            let (c, n) = (nd_textures::parse(s.albedo).unwrap(), nd_textures::parse(s.normal).unwrap());
            LeafAtlas::new(c.width as usize, c.height as usize, &nd_textures::decode_rgba8(&c), &nd_textures::decode_rgba8(&n))
        })
    }

    /// The nearest surface wins, a card is cut out by its leaves, and a point
    /// comes back where it was drawn.
    #[test]
    fn a_shot_shows_the_nearest_surface() {
        let mut g = Geometry::default();
        g.part(Surface::Bark).boxed(Vec3::new(0.0, 0.5, 0.0), Vec3::ONE, 0.0, [0.3, 0.2, 0.1, 1.0]);
        let m = Model::of(&g);
        let v = View::from(Vec3::Z, Vec3::new(0.0, 0.5, 0.0), 1.0);
        let f = shoot(&m, &v, 32, atlas());
        let hit = (0..32 * 32).filter(|&i| f.tri[i] != Film::NONE).count();
        assert_eq!(hit, 16 * 16, "a 1 m box on a 2 m picture");
        let mid = 16 * 32 + 16;
        assert_eq!(f.part(&m, mid), Some(Part::Bark));
        assert!((f.point(&m, mid).unwrap() - Vec3::new(0.03125, 0.53125, 0.5)).length() < 1e-4);
        assert!((f.depth[mid] - 0.5).abs() < 1e-5);
        assert_eq!(f.part(&m, 0), None);
    }
}
