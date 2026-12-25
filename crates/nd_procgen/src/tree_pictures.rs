//! [r46-trees] Pictures of a plant from many sides: what a far tree is
//! drawn with (octahedral impostors).
//!
//! A tree past a few hundred meters is one flat card turned to the camera.
//! It shows the plant as it looks from there: [`Pictures`] holds
//! [`GRID`] x [`GRID`] pictures taken from directions spread evenly over the
//! upper half of a sphere ([`direction`]), and the card blends the three
//! nearest ([`nearest`]), each moved by its depth, so the three fall
//! together. The pictures hold no light, only what the light needs: the
//! color of leaf and bark, how much of a texel is plant, the normal, the
//! depth, and how much of it is leaf.
//!
//! They are taken of the near tree's own model
//! ([`crate::tree_models::draw_model`]), in software, on whatever thread
//! asks: nothing here knows a graphics card, so a test can hold a picture
//! against the model it was taken of. [`shoot`] draws a model's triangles
//! seen from one direction, orthographic, every leaf card cut out by the
//! foliage atlas's own alpha.

use crate::leaf_outline::CORNERS;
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
    /// The alpha (0..255) under `uv`, blended between the nearest four texels.
    fn smooth_alpha(&self, uv: Vec2) -> f32 {
        let (x, y) = (uv.x * self.w as f32 - 0.5, uv.y * self.h as f32 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let at = |x: f32, y: f32| {
            let (x, y) = ((x as isize).clamp(0, self.w as isize - 1) as usize, (y as isize).clamp(0, self.h as isize - 1) as usize);
            self.rgba[(y * self.w + x) * 4 + 3] as f32
        };
        let (a, b) = (at(x0, y0) * (1.0 - fx) + at(x0 + 1.0, y0) * fx, at(x0, y0 + 1.0) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0) * fx);
        a * (1.0 - fy) + b * fy
    }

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
    /// A dead frond: cut out as a card is, but the tree's tint is not for it.
    Dead,
    /// Trunk and limbs.
    Bark,
    /// Anything else a plant is made of (a cactus's body).
    Body,
}

impl Part {
    /// Whether the atlas cuts it out, and both its faces are drawn.
    fn cut_out(self) -> bool {
        self.tinted() || self == Part::Dead
    }

    /// Whether the tree's tint falls on it.
    fn tinted(self) -> bool {
        matches!(self, Part::Leaf | Part::Core)
    }
}

/// A plant's near model as one list of triangles: every layer of it.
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
            self.uv.push(m.uvs.get(i).map_or(Vec2::ZERO, |u| Vec2::from(if s == Surface::Leaves { LeafCell::unmarked(*u) } else { *u })));
            self.tangent.push(m.tangents.get(i).map_or(Vec4::new(1.0, 0.0, 0.0, 1.0), |t| Vec4::from(*t)));
        }
        for t in m.indices.chunks_exact(3) {
            let uvs = [t[0], t[1], t[2]].map(|i| m.uvs.get(i as usize).copied().unwrap_or([0.0; 2]));
            let part = match s {
                Surface::Leaves if uvs.iter().all(|u| LeafCell::in_core(*u)) => Part::Core,
                Surface::Leaves if uvs.iter().all(|u| LeafCell::own_color(*u)) => Part::Dead,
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

    /// The mean color (linear) of its leaves, before their tint and without
    /// their texture.
    pub fn leaf_color(&self) -> Vec3 {
        let leaves = self.tri.iter().filter(|(_, part)| part.tinted());
        let sum = leaves.fold(Vec4::ZERO, |sum, (t, _)| {
            let [a, b, c] = t.map(|i| i as usize);
            let area = (self.pos[b] - self.pos[a]).cross(self.pos[c] - self.pos[a]).length();
            sum + ((self.color[a] + self.color[b] + self.color[c]) / 3.0).extend(1.0) * area
        });
        sum.truncate() / sum.w.max(1e-6)
    }

    /// What a sample shows, without light: its color (linear; a leaf's own
    /// texture over its vertex color, as the foliage material has it) and
    /// its normal (the leaf's photo normal on the card's).
    pub fn look(&self, film: &Film, i: usize, atlas: &LeafAtlas) -> (Vec3, Vec3) {
        let ti = film.tri[i] as usize;
        let (t, part) = self.tri[ti];
        let [v, w] = film.at[i];
        let u = 1.0 - v - w;
        let [a, b, c] = t.map(|k| k as usize);
        let color = self.color[a] * u + self.color[b] * v + self.color[c] * w;
        let normal = (self.normal[a] * u + self.normal[b] * v + self.normal[c] * w).normalize_or(Vec3::Y);
        if !part.cut_out() {
            return (color, normal);
        }
        let uv = self.uv[a] * u + self.uv[b] * v + self.uv[c] * w;
        let l = &atlas.levels[film.mip[ti] as usize];
        let at = l.at(uv);
        let lin = linear();
        let tex = Vec3::new(lin[l.rgba[at] as usize], lin[l.rgba[at + 1] as usize], lin[l.rgba[at + 2] as usize]) * ALBEDO_GAIN;
        // (`foliage::common_wgsl` `own_look`.)
        let tex = if part == Part::Dead { Vec3::splat(tex.dot(Vec3::new(0.2126, 0.7152, 0.0722))) } else { tex };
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

/// The linear value of each sRGB byte.
fn linear() -> &'static [f32; 256] {
    static T: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    T.get_or_init(|| std::array::from_fn(|i| { let x = i as f32 / 255.0; if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } }))
}

/// A linear value as an sRGB byte.
fn srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    ((if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0 + 0.5) as u8
}

/// Where a picture is taken from: far off along `to`, orthographic, `half`
/// its half width and height around `center`, in meters; depth is counted in
/// `deep` toward the viewer.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub to: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub center: Vec3,
    pub half: Vec2,
    pub deep: f32,
}

impl View {
    /// Seen from the direction `to` (unit, toward the viewer), the plant's
    /// up the picture's up: a square of half side `radius`.
    pub fn from(to: Vec3, center: Vec3, radius: f32) -> Self {
        let right = Vec3::Y.cross(to).try_normalize().unwrap_or(Vec3::X);
        View { to, right, up: to.cross(right), center, half: Vec2::splat(radius), deep: radius }
    }
}

/// How the leaves are cut out of the atlas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lens {
    /// As they are: a leaf is where the atlas is at least half covered
    /// ([`LEAF_CUT`]).
    Near,
    /// As the game draws them from as far as one of its pixels is this many
    /// samples wide (`nd_app` `foliage.rs` `leaf_cut`): a small mip, cut at
    /// less than half, so a spray fills out to the clump it is from there.
    Far(f32),
}

/// One picture before it is developed: for each sample the triangle seen
/// (`NONE` for the sky), where on it, and how far toward the viewer it lies
/// (in the view's `deep`, from its center).
pub struct Film {
    /// Samples across and up.
    pub size: [usize; 2],
    pub tri: Vec<u32>,
    pub at: Vec<[f32; 2]>,
    pub depth: Vec<f32>,
    /// The mip each triangle's leaves were read from.
    mip: Vec<u8>,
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

/// Draw the model as seen from `view` on `size` samples (row 0 at the
/// bottom).
pub fn shoot(m: &Model, view: &View, size: [usize; 2], atlas: &LeafAtlas, lens: Lens) -> Film {
    let [nx, ny] = size;
    let mut film = Film { size, tri: vec![Film::NONE; nx * ny], at: vec![[0.0; 2]; nx * ny], depth: vec![f32::MIN; nx * ny], mip: vec![0; m.tri.len()] };
    let (kx, ky) = (nx as f32 * 0.5 / view.half.x.max(1e-6), ny as f32 * 0.5 / view.half.y.max(1e-6));
    let seen: Vec<Vec3> = m
        .pos
        .iter()
        .map(|p| {
            let d = *p - view.center;
            Vec3::new(d.dot(view.right) * kx + nx as f32 * 0.5, d.dot(view.up) * ky + ny as f32 * 0.5, d.dot(view.to) / view.deep.max(1e-6))
        })
        .collect();
    // The nearest first: what they hide is never looked up in the atlas.
    let mut order: Vec<(f32, u32)> = m.tri.iter().enumerate().map(|(i, (t, _))| (t.iter().map(|&v| seen[v as usize].z).sum::<f32>(), i as u32)).collect();
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let (aw, ah) = atlas.size();
    for (_, ti) in order {
        let (t, part) = m.tri[ti as usize];
        let [a, b, c] = t.map(|v| seen[v as usize]);
        let (ab, ac) = (b - a, c - a);
        let area = ab.x * ac.y - ab.y * ac.x;
        // (Bark is seen from outside only, as the game draws it: a root's thin
        // fin is two faces back to back.)
        if area.abs() < 1e-7 || area < 0.0 && !part.cut_out() {
            continue;
        }
        // How the two shares (of b and of c), the depth and the UV change
        // over the picture.
        let (vx, vy) = (ac.y / area, -ac.x / area);
        let (wx, wy) = (-ab.y / area, ab.x / area);
        let (zx, zy) = (ab.z * vx + ac.z * wx, ab.z * vy + ac.z * wy);
        let leaf = part.cut_out().then(|| {
            let [ua, ub, uc] = t.map(|v| m.uv[v as usize]);
            let (du, dw) = (ub - ua, uc - ua);
            let (ux, uy) = (du * vx + dw * wx, du * vy + dw * wy);
            let s = Vec2::new(aw as f32, ah as f32);
            let (gx, gy) = (ux * s, uy * s);
            let (e, f, g) = (gx.length_squared(), gx.dot(gy), gy.length_squared());
            let root = ((e - g) * (e - g) * 0.25 + f * f).sqrt();
            let (big, small) = ((e + g) * 0.5 + root, ((e + g) * 0.5 - root).max(0.0));
            // The mip whose texels are as fine as the samples (the pixels)
            // across the card's narrow way: a card seen aslant keeps its
            // leaves.
            let last = atlas.levels.len() - 1;
            let (mip, cut) = match lens {
                Lens::Near => ((0.5 * small.max(big / 64.0).max(1.0).log2()).floor() as usize, LEAF_CUT),
                Lens::Far(pixel) => {
                    let lod = 0.5 * (small.max(big / 64.0) * pixel * pixel).max(1.0).log2();
                    // (The game reads one mip finer under its temporal
                    // anti-aliasing.)
                    let mip = ((lod - 0.5).max(0.0) as usize).min(crate::leaf_outline::LAST_MIP);
                    let wide = 0.5 * ((gx.length() * gy.length()).max(1e-8) * pixel * pixel).log2();
                    (mip, LEAF_CUT + (crate::leaf_outline::LOWEST_CUT - LEAF_CUT) * nd_sim::geom::smoothstep(1.0, 4.5, wide))
                }
            };
            film.mip[ti as usize] = mip.min(last) as u8;
            (ua, ux, uy, &atlas.levels[mip.min(last)], cut * 255.0)
        });
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let y0 = (lo.y - 0.5).ceil().max(0.0) as usize;
        let y1 = (hi.y - 0.5).floor().min(ny as f32 - 1.0);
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
            let (x0, x1) = (x0.ceil().max(0.0), x1.floor().min(nx as f32 - 1.0));
            if x1 < x0 {
                continue;
            }
            for x in x0 as usize..=x1 as usize {
                let i = y * nx + x;
                let px = x as f32 + ox;
                let z = a.z + zx * px + zy * py;
                if z <= film.depth[i] {
                    continue;
                }
                if let Some((ua, ux, uy, l, cut)) = &leaf {
                    let uv = *ua + *ux * px + *uy * py;
                    let alpha = if lens == Lens::Near { l.rgba[l.at(uv) + 3] as f32 } else { l.smooth_alpha(uv) };
                    if alpha < *cut {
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

// ── the pictures ────────────────────────────────────────────────────────────

/// Pictures along each side of the grid. (More angles are worth more than
/// larger pictures: at the same memory, 12 x 12 of 64 x 96 texels are 13 %
/// nearer to the plant they were taken of than 8 x 8 of 96 x 144.)
pub const GRID: usize = 12;

/// A picture's sides are multiples of this many texels ...
pub const UNIT: usize = 16;

/// ... about this many for a pixel the plant is high where it is handed over
/// to them.
const TEXELS_A_PIXEL: f32 = 0.75;

/// How many pixels a meter is from a meter away, on a screen 1080 lines high
/// (the city camera's lens).
pub const PIXELS: f32 = 1303.0;

/// How far from the camera a plant is handed over to its pictures for each
/// meter of its height ([`reach`]).
pub const REACH_A_METER: f32 = 12.0;

/// How far from the camera a plant `h` meters tall is handed over to its
/// pictures, on that screen: where a grown tree is a tenth of its height.
pub fn reach(h: f32) -> f32 {
    (h * REACH_A_METER).clamp(110.0, 250.0)
}

/// The brightest color a picture can hold (a leaf's own texture over the
/// light of a crown's outside passes 1).
pub const BRIGHTEST: f32 = 1.6;

/// How far a texel's lightness and its normal are set apart from the ones
/// around it, beyond what they are: this far in the largest level of their
/// map, which is drawn larger than it was taken, and half as far in the
/// others. A card blends three pictures, and each of them between its texels:
/// a quarter of the difference between one spray and the next is lost there,
/// and a crown looks out of focus without this.
const CRISP: [f32; 2] = [1.0, 1.5];

/// How much darker a spray is for each meter it lies behind the ones around
/// it. A near crown shades its own hollows; a flat card cannot.
const HOLLOW: f32 = 0.15;

/// Levels of the color map, each half the one before; the second map, half as
/// large, has one less.
pub const LEVELS: usize = 5;

/// The direction (unit, toward the viewer) the picture (i, j) is taken from:
/// the grid laid over the upper half of an octahedron, its middle straight
/// above, its edge level with the ground.
pub fn direction([i, j]: [usize; 2]) -> Vec3 {
    let p = Vec2::new(i as f32, j as f32) / (GRID - 1) as f32 * 2.0 - 1.0;
    let (x, z) = ((p.x + p.y) * 0.5, (p.x - p.y) * 0.5);
    Vec3::new(x, 1.0 - x.abs() - z.abs(), z).normalize()
}

/// The three pictures that show a plant seen from `to` (toward the viewer;
/// one below the plant sees it from level), and their shares.
pub fn nearest(to: Vec3) -> [([usize; 2], f32); 3] {
    let t = Vec3::new(to.x, to.y.max(0.0), to.z);
    let t = t / (t.x.abs() + t.y + t.z.abs()).max(1e-6);
    let g = (Vec2::new(t.x + t.z, t.x - t.z) * 0.5 + 0.5) * (GRID - 1) as f32;
    let c = g.floor().clamp(Vec2::ZERO, Vec2::splat(GRID as f32 - 2.0));
    let f = (g - c).clamp(Vec2::ZERO, Vec2::ONE);
    let (i, j) = (c.x as usize, c.y as usize);
    let side = if f.x >= f.y { [i + 1, j] } else { [i, j + 1] };
    [([i, j], 1.0 - f.max_element()), (side, (f.x - f.y).abs()), ([i + 1, j + 1], f.min_element())]
}

/// The room a plant takes: an upright cylinder around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub center: Vec3,
    pub radius: f32,
    /// Half its height.
    pub half: f32,
}

/// How much larger than the plant's room a picture is: a strip of sky all
/// around, so nothing of the next picture is blended in.
pub const BORDER: f32 = 1.05;

impl Body {
    pub fn of(m: &Model) -> Self {
        let (lo, hi) = m.bounds();
        let center = (lo + hi) * 0.5;
        let radius = m.tri.iter().flat_map(|(t, _)| t).map(|&i| { let d = m.pos[i as usize] - center; d.x.hypot(d.z) }).fold(0.05, f32::max);
        Self { center, radius, half: ((hi.y - lo.y) * 0.5).max(0.05) }
    }

    /// The picture taken from `to`: just the room, seen from there.
    pub fn view(&self, to: Vec3) -> View {
        let (e, c) = (to.y.abs(), (1.0 - to.y * to.y).max(0.0).sqrt());
        let mut v = View::from(to, self.center, 1.0);
        v.half = Vec2::new(self.radius, self.half * c + self.radius * e) * BORDER;
        v.deep = self.radius * c + self.half * e;
        v
    }

    /// Texels of each of its pictures, across and up: about square on the
    /// plant as seen from halfway up the sky.
    pub fn size(&self) -> [usize; 2] {
        let fine = TEXELS_A_PIXEL * PIXELS / reach(2.0 * self.half);
        let side = |m: f32| ((m * BORDER * fine / UNIT as f32).round() as usize).clamp(1, 8) * UNIT;
        [side(2.0 * self.radius), side((self.radius + self.half) * std::f32::consts::SQRT_2)]
    }
}

/// A plant's pictures.
#[derive(Clone, Debug, Default)]
pub struct Pictures {
    pub body: Body,
    /// Texels of one picture, across and up. (The second map has half both.)
    pub size: [usize; 2],
    /// What of a picture any of them shows, 0..1 across and up: the corners
    /// the card is cut to.
    pub rim: [[f32; 2]; CORNERS],
    /// Every level of the color map ([`LEVELS`]), the largest first: the
    /// color (sRGB, no light in it, of [`BRIGHTEST`]) and how much of the texel is plant. The
    /// pictures lie side by side, row 0 the bottom of the first.
    pub color: Vec<Vec<u8>>,
    /// Every level of the second map: the normal in the picture's own axes
    /// ([`pack_normal`]), how much of the color there is leaf (what the
    /// tree's own tint falls on), and the depth.
    pub shape: Vec<Vec<u8>>,
}

/// A normal in a picture's axes (across, up, toward the viewer) as two
/// numbers 0..1, the ones turned to the viewer in the middle.
pub fn pack_normal(n: Vec3) -> Vec2 {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-6);
    let p = Vec2::new(n.x, n.y);
    let s = Vec2::new(if p.x < 0.0 { -1.0 } else { 1.0 }, if p.y < 0.0 { -1.0 } else { 1.0 });
    let p = if n.z >= 0.0 { p } else { (Vec2::ONE - Vec2::new(p.y.abs(), p.x.abs())) * s };
    p * 0.5 + 0.5
}

/// The normal of [`pack_normal`].
pub fn unpack_normal(p: Vec2) -> Vec3 {
    let p = p * 2.0 - 1.0;
    let mut n = Vec3::new(p.x, p.y, 1.0 - p.x.abs() - p.y.abs());
    let t = (-n.z).max(0.0);
    n.x -= if n.x >= 0.0 { t } else { -t };
    n.y -= if n.y >= 0.0 { t } else { -t };
    n.normalize_or(Vec3::Z)
}

/// A whole picture as an outline.
const WHOLE: [[f32; 2]; CORNERS] = [[0.0, 0.0], [0.5, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 1.0], [0.0, 1.0]];

/// Write the picture `at` into its place in a map.
fn put(map: &mut [u8], at: [usize; 2], size: [usize; 2], d: &[Dab], of: &dyn Fn(&Dab) -> [u8; 4]) {
    for y in 0..size[1] {
        for x in 0..size[0] {
            let k = ((at[1] * size[1] + y) * size[0] * GRID + at[0] * size[0] + x) * 4;
            map[k..k + 4].copy_from_slice(&of(&d[y * size[0] + x]));
        }
    }
}

/// One texel being gathered: how much of it is plant, and the sums over that
/// (of `leaf`: the brightness that is leaf's).
#[derive(Clone, Copy, Default)]
struct Dab {
    share: f32,
    color: Vec3,
    normal: Vec3,
    leaf: f32,
    depth: f32,
}

impl Dab {
    fn add(&mut self, o: &Dab, k: f32) {
        self.share += o.share * k;
        self.color += o.color * k;
        self.normal += o.normal * k;
        self.leaf += o.leaf * k;
        self.depth += o.depth * k;
    }
}

/// Half as large, each texel the mean of four.
fn halved(d: &[Dab], [w, h]: [usize; 2]) -> (Vec<Dab>, [usize; 2]) {
    let (w2, h2) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![Dab::default(); w2 * h2];
    for y in 0..h {
        for x in 0..w {
            out[(y / 2) * w2 + x / 2].add(&d[y * w + x], 0.25);
        }
    }
    (out, [w2, h2])
}

/// The empty texels filled from the ones around them (at a share of nothing),
/// so a picture's edge is blended with its own color, not with black.
fn filled(d: &mut [Dab], size: [usize; 2]) {
    if d.iter().all(|t| t.share > 0.0) || size == [1, 1] {
        return;
    }
    let (mut up, s2) = halved(d, size);
    filled(&mut up, s2);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let t = &mut d[y * size[0] + x];
            if t.share <= 0.0 {
                let u = up[(y / 2) * s2[0] + x / 2];
                let k = 1e-6 / u.share.max(1e-12);
                *t = Dab { share: 1e-6, color: u.color * k, normal: u.normal * k, leaf: u.leaf * k, depth: u.depth * k };
            }
        }
    }
}

impl Dab {
    /// The same texel as if all of it were plant.
    fn whole(&self) -> Dab {
        let mut t = Dab::default();
        t.add(self, 1.0 / self.share.max(1e-12));
        t
    }
}

/// The mean of the texels up to `r` around each one, the nearer the more.
fn mean_around(d: &[Dab], [w, h]: [usize; 2], r: usize) -> Vec<Dab> {
    let k = 1.0 / ((r + 1) * (r + 1)) as f32;
    // Along a row of `n` texels, each `step` from the next.
    let pass = |d: &[Dab], step: usize, n: usize| -> Vec<Dab> {
        let mean = |i: usize| {
            let x = i / step % n;
            let mut m = Dab::default();
            for e in 0..=2 * r {
                let to = (x + e).clamp(r, r + n - 1) - r;
                m.add(&d[i - x * step + to * step], (r + 1 - e.abs_diff(r)) as f32 * k);
            }
            m
        };
        (0..d.len()).map(mean).collect()
    };
    pass(&pass(d, 1, w), w, h)
}

/// The hollows between the sprays darkened ([`HOLLOW`]); a depth of 1 is
/// `deep` meters.
fn hollowed(d: &mut [Dab], size: [usize; 2], deep: f32) {
    let mut whole = d.to_vec();
    filled(&mut whole, size);
    whole.iter_mut().for_each(|t| *t = t.whole());
    for (t, (own, mean)) in d.iter_mut().zip(whole.iter().zip(mean_around(&whole, size, 2))) {
        // (Before them hardly lighter: a limb in front of its crown is not
        // brighter for it.)
        let k = (1.0 + HOLLOW * (own.depth - mean.depth) * deep).clamp(0.5, 1.12);
        t.color *= k;
        t.leaf *= k;
    }
}

/// Each texel of level `l` set apart from the ones around it ([`CRISP`]):
/// lighter or darker, never of another hue, and its normal turned farther
/// from theirs, but not away from the viewer.
fn crisp(d: &mut [Dab], size: [usize; 2], l: usize) {
    // (The normals' largest level is the color's second.)
    let [light, turn] = [0, 1].map(|first| CRISP[first] * if l <= first { 1.0 } else { 0.5 });
    let whole: Vec<Dab> = d.iter().map(Dab::whole).collect();
    for (t, (own, mean)) in d.iter_mut().zip(whole.iter().zip(mean_around(&whole, size, 1))) {
        let lighter = 1.0 - mean.color.element_sum() / own.color.element_sum().max(1e-6);
        let k = (1.0 + light * lighter).clamp(0.5, 1.5);
        t.color *= k;
        t.leaf *= k;
        let mut n = own.normal + (own.normal - mean.normal) * turn;
        n.z = n.z.max(own.normal.z.min(0.2));
        t.normal = n * t.share;
    }
}

impl Pictures {
    /// Take them.
    pub fn take(m: &Model, atlas: &LeafAtlas) -> Self {
        let body = Body::of(m);
        Self::sized(m, atlas, body, body.size(), 2)
    }

    /// `size` texels each, `fine` x `fine` samples a texel.
    pub fn sized(m: &Model, atlas: &LeafAtlas, body: Body, size: [usize; 2], fine: usize) -> Self {
        let [w, h] = size;
        let mut me = Self { body, size, ..Default::default() };
        let map = |l: usize| vec![0u8; ((w * GRID) >> l) * ((h * GRID) >> l) * 4];
        me.color = (0..LEVELS).map(map).collect();
        me.shape = (1..LEVELS).map(map).collect();
        // The farthest plant to either side in each row of any picture.
        let mut rows = vec![[w, 0]; h];
        for at in (0..GRID * GRID).map(|k| [k % GRID, k / GRID]) {
            let view = body.view(direction(at));
            let film = shoot(m, &view, [w * fine, h * fine], atlas, Lens::Far(fine as f32));
            let mut d = vec![Dab::default(); w * h];
            let k = 1.0 / (fine * fine) as f32;
            for (s, &t) in film.tri.iter().enumerate() {
                if t != Film::NONE {
                    let (color, n) = m.look(&film, s, atlas);
                    let leaf = if m.tri[t as usize].1.tinted() { color.element_sum() } else { 0.0 };
                    let normal = Vec3::new(n.dot(view.right), n.dot(view.up), n.dot(view.to));
                    d[(s / (w * fine) / fine) * w + (s % (w * fine)) / fine].add(&Dab { share: 1.0, color, normal, leaf, depth: film.depth[s] }, k);
                }
            }
            for (i, t) in d.iter().enumerate() {
                if t.share > 0.0 {
                    let r = &mut rows[i / w];
                    *r = [r[0].min(i % w), r[1].max(i % w + 1)];
                }
            }
            let mut size = size;
            hollowed(&mut d, size, view.deep);
            for l in 0..LEVELS {
                if l > 0 {
                    (d, size) = halved(&d, size);
                }
                let mut f = d.clone();
                filled(&mut f, size);
                crisp(&mut f, size, l);
                let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                put(&mut me.color[l], at, size, &f, &|t| {
                    let c = t.color / (t.share * BRIGHTEST);
                    [srgb(c.x), srgb(c.y), srgb(c.z), if t.share <= 1e-5 { 0 } else { byte(t.share) }]
                });
                if l > 0 {
                    put(&mut me.shape[l - 1], at, size, &f, &|t| {
                        let n = pack_normal(t.normal / t.share);
                        [byte(n.x), byte(n.y), byte(t.leaf / t.color.element_sum().max(1e-12)), byte(t.depth / t.share * 0.5 + 0.5)]
                    });
                }
            }
        }
        // (Two texels more all around: a view between two pictures shows a
        // little past both, and a texel is blended into the next.)
        let shown = rows.iter().enumerate().filter(|(_, r)| r[1] > r[0]).flat_map(|(y, r)| {
            let (x0, x1) = ((r[0] as f64 - 2.0) / w as f64, (r[1] as f64 + 2.0) / w as f64);
            let (y0, y1) = ((y as f64 - 2.0) / h as f64, (y as f64 + 3.0) / h as f64);
            [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
        });
        let rim = crate::leaf_outline::around(shown.collect());
        me.rim = if rim.len() == CORNERS { std::array::from_fn(|i| rim[i].map(|v| v as f32)) } else { WHOLE };
        me
    }

    fn texel(map: &[u8], row: usize, x: usize, y: usize) -> Vec4 {
        let at = (y * row + x) * 4;
        Vec4::new(map[at] as f32, map[at + 1] as f32, map[at + 2] as f32, map[at + 3] as f32) / 255.0
    }

    /// A map read as the graphics card reads it: at `uv` (0..1 in the picture
    /// (i, j)), blended between texels and between levels.
    fn read(&self, shape: bool, [i, j]: [usize; 2], uv: Vec2, lod: f32) -> Vec4 {
        let maps = if shape { &self.shape } else { &self.color };
        let lod = lod.clamp(0.0, maps.len() as f32 - 1.0);
        let at = |l: usize| {
            let l = l.min(maps.len() - 1);
            let (w, h) = (self.size[0] >> (l + shape as usize), self.size[1] >> (l + shape as usize));
            let (x, y) = ((uv.x * w as f32).clamp(0.5, w as f32 - 0.5) - 0.5, (uv.y * h as f32).clamp(0.5, h as f32 - 0.5) - 0.5);
            let (x0, y0) = (x.floor(), y.floor());
            let t = |dx: usize, dy: usize| {
                let v = Self::texel(&maps[l], w * GRID, i * w + (x0 as usize + dx).min(w - 1), j * h + (y0 as usize + dy).min(h - 1));
                if shape { v } else { let lin = |v: f32| linear()[(v * 255.0) as usize] * BRIGHTEST; Vec4::new(lin(v.x), lin(v.y), lin(v.z), v.w) }
            };
            let (a, b) = (t(0, 0).lerp(t(1, 0), x - x0), t(0, 1).lerp(t(1, 1), x - x0));
            a.lerp(b, y - y0)
        };
        at(lod.floor() as usize).lerp(at(lod.floor() as usize + 1), lod.fract())
    }

    /// What the card shows at `q` (meters across and up from the plant's
    /// middle) to a viewer at `to`: the arithmetic of the shader
    /// (`nd_app` `render/far_trees.rs`).
    pub fn seen(&self, to: Vec3, q: Vec2, lod: f32, steps: usize) -> Seen {
        let v = View::from(to, self.body.center, 1.0);
        let p = v.right * q.x + v.up * q.y;
        let mut out = Seen::default();
        for (at, k) in nearest(to) {
            if k <= 0.0 {
                continue;
            }
            let f = self.body.view(direction(at));
            let slope = to.dot(f.to);
            let uv = |z: f32| {
                let p = p + to * ((z * f.deep - p.dot(f.to)) / slope);
                Vec2::new(p.dot(f.right), p.dot(f.up)) / f.half * 0.5 + 0.5
            };
            let mut z = 0.0;
            for _ in 0..steps {
                z = self.read(true, at, uv(z), lod - 1.0).w * 2.0 - 1.0;
            }
            let c = self.read(false, at, uv(z), lod);
            let s = self.read(true, at, uv(z), lod - 1.0);
            let k = k * c.w;
            let n = unpack_normal(Vec2::new(s.x, s.y));
            out.wood += c.truncate() * k * (1.0 - s.z);
            out.leaf += c.truncate() * k * s.z;
            out.normal += (f.right * n.x + f.up * n.y + f.to * n.z) * k;
            out.share += k;
            out.near += (((s.w * 2.0 - 1.0) * f.deep - p.dot(f.to)) / slope) * k;
        }
        let d = 1.0 / out.share.max(1e-6);
        Seen { wood: out.wood * d, leaf: out.leaf * d, normal: out.normal.normalize_or(Vec3::Y), share: out.share, near: out.near * d }
    }
}

/// What a card shows at a place ([`Pictures::seen`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// The color of what is not leaf ...
    pub wood: Vec3,
    /// ... and of the leaves, before the tree's own tint: the two add up.
    pub leaf: Vec3,
    pub normal: Vec3,
    /// How much of the place is plant.
    pub share: f32,
    /// How far in front of the plant's middle it lies, in meters.
    pub near: f32,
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
        let f = shoot(&m, &v, [32, 32], atlas(), Lens::Near);
        let hit = (0..32 * 32).filter(|&i| f.tri[i] != Film::NONE).count();
        assert_eq!(hit, 16 * 16, "a 1 m box on a 2 m picture");
        let mid = 16 * 32 + 16;
        assert_eq!(f.part(&m, mid), Some(Part::Bark));
        assert!((f.point(&m, mid).unwrap() - Vec3::new(0.03125, 0.53125, 0.5)).length() < 1e-4);
        assert!((f.depth[mid] - 0.5).abs() < 1e-5);
        assert_eq!(f.part(&m, 0), None);
    }

    /// A thin fin drawn as two faces back to back shows the one turned to
    /// the viewer, as the game does (an oak's roots shone like water).
    #[test]
    fn a_fin_shows_the_face_turned_to_the_viewer() {
        let mut g = Geometry::default();
        for n in [Vec3::Z, Vec3::NEG_Z] {
            g.part(Surface::Bark).tri_facing(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), n, [0.3, 0.2, 0.1, 1.0]);
        }
        let m = Model::of(&g);
        for to in [Vec3::Z, Vec3::NEG_Z, Vec3::new(0.5, 0.3, 0.8).normalize()] {
            let f = shoot(&m, &View::from(to, Vec3::new(0.0, 0.5, 0.0), 1.2), [32, 32], atlas(), Lens::Near);
            let hits: Vec<_> = (0..32 * 32).filter(|&i| f.tri[i] != Film::NONE).collect();
            assert!(hits.len() > 100);
            assert!(hits.iter().all(|&i| m.look(&f, i, atlas()).1.dot(to) > 0.0), "{to}");
        }
    }

    /// The grid covers the upper half of the sphere, and a view from one of
    /// its directions shows that picture alone.
    #[test]
    fn a_view_takes_the_nearest_pictures() {
        for at in (0..GRID * GRID).map(|k| [k % GRID, k / GRID]) {
            let d = direction(at);
            assert!(d.y >= -1e-6 && (d.length() - 1.0).abs() < 1e-5);
            let best = nearest(d).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            assert!(best.1 > 0.999 && best.0 == at, "{at:?}: {best:?}");
        }
        for k in 0..2000 {
            let (a, y) = (k as f32 * 2.399963, (k as f32 + 0.5) / 2000.0);
            let to = Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt());
            let near = nearest(to);
            assert!((near.iter().map(|n| n.1).sum::<f32>() - 1.0).abs() < 1e-5);
            for (at, share) in near {
                let off = direction(at).dot(to).clamp(-1.0, 1.0).acos().to_degrees();
                assert!(share < 1e-4 || off < 24.0, "{to}: {at:?} is {off} degrees off");
            }
        }
        for n in [Vec3::Z, Vec3::new(0.3, -0.5, 0.8), Vec3::new(-0.7, 0.2, -0.6), Vec3::new(0.1, 0.9, 0.0)] {
            let n = n.normalize();
            assert!((unpack_normal(pack_normal(n)) - n).length() < 1e-4, "{n}");
        }
    }

    /// Every picture's middle texel is the model's own look from there, and
    /// a view from between the pictures shows the plant it would see: as much
    /// of it, in its place, in its color. (The three pictures nearest to such
    /// a view are 10 to 20 degrees off: moved by their depth they fall
    /// together; laid over each other flat they are 1.4 times as far off.)
    #[test]
    fn pictures_show_the_plant_from_any_side() {
        use crate::tree_models::{draw_model, ModelKey};
        use crate::trees::Species;
        let mut wrong = String::new();
        for (species, shape, most) in [(Species::Broadleaf, 1, 0.09), (Species::Conifer, 1, 0.095), (Species::Palm, 0, 0.14)] {
            let m = Model::of(&draw_model(&crate::palette::Palette::default(), ModelKey { species, variant: 0, shape, burnt: false }));
            let body = Body::of(&m);
            let p = Pictures::sized(&m, atlas(), body, body.size(), 1);
            let mid = |i: usize, j: usize| (direction([i, j]) + direction([i + 1, j]) + direction([i + 1, j + 1])).normalize();
            let (mut off, mut off_flat, mut plant, mut shown, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for to in [mid(10, 5), mid(9, 7), mid(6, 6), mid(2, 8)] {
                // Half as fine as the pictures: as far off as twice the
                // hand-over.
                let q = p.size[1] as f32 / (body.view(direction([6, 6])).half.y * 2.0) * 0.5;
                let side = (body.half.max(body.radius) * 2.4 * q) as usize;
                let view = View::from(to, body.center, side as f32 * 0.5 / q);
                let film = shoot(&m, &view, [side * 3, side * 3], atlas(), Lens::Far(3.0));
                for (x, y) in (0..side).flat_map(|y| (0..side).map(move |x| (x, y))) {
                    let truth = (0..9).filter(|k| film.tri[(y * 3 + k / 3) * side * 3 + x * 3 + k % 3] != Film::NONE).count() as f32 / 9.0;
                    let at = (Vec2::new(x as f32, y as f32) + 0.5 - side as f32 * 0.5) / q;
                    let (s, flat) = (p.seen(to, at, 1.0, 2).share, p.seen(to, at, 1.0, 0).share);
                    plant += truth;
                    shown += s;
                    if truth + s + flat > 0.0 {
                        off += (truth - s).abs();
                        off_flat += (truth - flat).abs();
                        n += 1.0;
                    }
                }
            }
            if (shown / plant - 1.0).abs() > 0.03 || off / n > most || off_flat < off * 1.35 {
                wrong += &format!("{species:?}: {:.3} of the plant is shown, off by {:.3}, {:.3} without moving by depth\n", shown / plant, off / n, off_flat / n);
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
    }

    /// A palm's dead fronds keep their color far off as well: what of its
    /// pictures the tree's tint does not fall on is the bark and them. (They
    /// were counted as leaves, and hung dark green under every crown.)
    #[test]
    fn a_dead_frond_takes_no_tint_far_off() {
        use crate::tree_models::{draw_model, ModelKey};
        use crate::trees::Species;
        for shape in 0..2 {
            let m = Model::of(&draw_model(&crate::palette::Palette::default(), ModelKey { species: Species::Palm, variant: 0, shape, burnt: false }));
            let body = Body::of(&m);
            let p = Pictures::sized(&m, atlas(), body, body.size(), 2);
            let to = direction([11, 5]);
            let (n, half) = (200, body.half.max(body.radius) * 1.1);
            let film = shoot(&m, &View::from(to, body.center, half), [n, n], atlas(), Lens::Far(1.0));
            let (mut bark, mut dead, mut own) = (0.0, 0.0, 0.0);
            for i in 0..n * n {
                match film.part(&m, i) {
                    Some(Part::Dead) => {
                        let c = m.look(&film, i, atlas()).0;
                        assert!(c.x >= c.y && c.y >= c.z, "palm {shape}: dry tan, and here {c}");
                        dead += c.element_sum();
                    }
                    Some(Part::Bark) => bark += m.look(&film, i, atlas()).0.element_sum(),
                    _ => {}
                }
                let s = p.seen(to, ((Vec2::new((i % n) as f32, (i / n) as f32) + 0.5) / n as f32 * 2.0 - 1.0) * half, 0.0, 2);
                own += s.wood.element_sum() * s.share;
            }
            println!("palm {shape}: bark {bark:.0}, dead fronds {dead:.0}, untinted on the card {own:.0}");
            assert!(dead > 0.2 * bark, "palm {shape}: no dead fronds");
            assert!((own / (bark + dead) - 1.0).abs() < 0.2, "palm {shape}: {own:.0} of {:.0} keeps its color", bark + dead);
        }
    }

    /// One spray stands out from the next on a card as it does on the plant:
    /// the light steps from pixel to pixel as much, whether the pictures are
    /// drawn larger than they were taken or smaller.
    #[test]
    fn a_far_crown_is_in_focus() {
        use crate::tree_models::{draw_model, ModelKey};
        use crate::trees::Species;
        let mut wrong = String::new();
        for (species, shape) in [(Species::Broadleaf, 1), (Species::Oak, 0), (Species::Conifer, 1)] {
            let m = Model::of(&draw_model(&crate::palette::Palette::default(), ModelKey { species, variant: 0, shape, burnt: false }));
            let body = Body::of(&m);
            let p = Pictures::take(&m, atlas());
            let to = (direction([9, 6]) + direction([9, 7]) + direction([10, 7])).normalize();
            let sun = Vec3::new(0.35, 0.8, 0.48).normalize();
            let light = |color: Vec3, n: Vec3| color.element_sum() * (0.35 + n.dot(sun).max(0.0));
            for finer in [1.2f32, 0.6, 0.3] {
                let q = p.size[1] as f32 / (body.view(to).half.y * 2.0) * finer;
                let side = (body.half.max(body.radius) * 2.2 * q) as usize;
                let film = shoot(&m, &View::from(to, body.center, side as f32 * 0.5 / q), [side * 3, side * 3], atlas(), Lens::Far(3.0));
                let near = |x: usize, y: usize| {
                    let on = (0..9).map(|k| (y * 3 + k / 3) * side * 3 + x * 3 + k % 3).filter(|&s| film.tri[s] != Film::NONE);
                    let (n, sum) = on.fold((0.0, 0.0), |(n, sum), s| { let (c, normal) = m.look(&film, s, atlas()); (n + 1.0, sum + light(c, normal)) });
                    (n / 9.0, sum / f32::max(n, 1.0))
                };
                let far = |x: usize, y: usize| {
                    let s = p.seen(to, (Vec2::new(x as f32, y as f32) + 0.5 - side as f32 * 0.5) / q, -finer.log2() - 0.5, 2);
                    (s.share, light(s.wood + s.leaf, s.normal))
                };
                // Between two pixels the plant fills in both.
                let steps = |at: &dyn Fn(usize, usize) -> (f32, f32)| {
                    let all: Vec<(f32, f32)> = (0..side * side).map(|i| at(i % side, i / side)).collect();
                    let pairs = (0..side * side).filter(|i| i % side > 0).map(|i| (all[i - 1], all[i])).filter(|(a, b)| a.0 > 0.9 && b.0 > 0.9);
                    let (n, sum) = pairs.fold((0.0f32, 0.0f32), |(n, sum), (a, b)| (n + 1.0, sum + (a.1 - b.1).abs()));
                    sum / n
                };
                let share = steps(&far) / steps(&near);
                println!("{species:?}, {finer} pixels a texel: {share:.2} of the plant's own steps of light");
                if !(0.75..1.25).contains(&share) {
                    wrong += &format!("{species:?}, {finer} pixels a texel: {share:.2} of the plant's own steps of light\n");
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
    }

    /// Nothing a card shows lies outside the outline it is cut to.
    #[test]
    fn a_card_holds_all_of_its_plant() {
        use crate::tree_models::{draw_model, ModelKey};
        use crate::trees::Species;
        for (species, shape) in [(Species::Oak, 1), (Species::Conifer, 0), (Species::Palm, 0), (Species::Bush, 0)] {
            let m = Model::of(&draw_model(&crate::palette::Palette::default(), ModelKey { species, variant: 1, shape, burnt: false }));
            let p = Pictures::sized(&m, atlas(), Body::of(&m), Body::of(&m).size(), 1);
            let inside = |q: Vec2| (0..CORNERS).all(|i| { let (a, b) = (Vec2::from(p.rim[i]), Vec2::from(p.rim[(i + 1) % CORNERS])); (b - a).perp_dot(q - a) >= -1e-4 });
            let (mut lost, mut all) = (0.0f32, 0.0f32);
            for k in 0..40 {
                let (a, y) = (k as f32 * 2.399963, (k as f32 + 0.5) / 40.0);
                let to = Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt());
                let half = p.body.view(to).half;
                for i in 0..48 * 48 {
                    let q = Vec2::new((i % 48) as f32 + 0.5, (i / 48) as f32 + 0.5) / 48.0;
                    let s = p.seen(to, (q * 2.0 - 1.0) * half, 1.0, 2).share;
                    all += s;
                    lost += if inside(q) { 0.0 } else { s };
                }
            }
            assert!(lost < 0.002 * all, "{species:?}: {:.4} of it lies outside", lost / all);
        }
    }
}
