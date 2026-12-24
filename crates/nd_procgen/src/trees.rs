//! [r34-trees] The one tree builder: every plant the game draws (street,
//! garden, park, forest and the styles' looks) is built here, from one
//! species family ([`Species`]), sized in real metres (`h` the whole height,
//! `canopy` the crown's radius). The callers choose the species (or a role,
//! [`Role`], and the climate picks it: [`pick`]) and the size; the shapes
//! live only here:
//!
//! - [`tree`]: a plant standing at a world point. The crown's clump and
//!   the trunk are in the base mesh (they read from afar); the main limbs
//!   near detail; the small lobes, the twigs, a fig's buttresses and a
//!   palm's dead fronds close detail;
//! - [`pruned`]: a street tree cut back from the facade and lifted over the
//!   traffic ([`street_tree`] picks it);
//! - [`far`]: a few-triangle silhouette of the same plant (the forest's far
//!   tiles);
//! - [`climate_tree`], [`park_tree`] and [`street_tree`]: the species for
//!   the palette's climate and the tree's place.
//!
//! [r34-trees] Realism (Harvey 2026-12-08, "better tree realism"; art
//! direction "stylised, gritty, not cartoonish"): a broadleaf crown is a
//! clump of lumpy lobes (a main mass and two to four smaller ones round
//! it, each shaded darker underneath), not one blob; the trunk tapers from
//! a flared foot to a fork and its main limbs reach up into the lobes;
//! each species has its own build: a spreading low-forked oak, a tall
//! plane with mottled bark, a narrow pale birch, a dense dark fig with
//! buttress roots, a banyan's umbrella with aerial roots, a pine's bare
//! trunk under a flat crown, a curved palm with a skirt of dead fronds, a
//! flat-topped acacia, a Joshua-tree yucca. Real sizes (a grown street
//! tree 8-15 m, a forest conifer 20-30 m) are the callers'.
//!
//! Directions (lean, branches, turn of the crown) come from the position,
//! so no RNG is drawn: callers that place thousands of trees keep their
//! streams stable.

use crate::buildings::kit::{ball_profile, revolve, Axis};
use crate::buildings::Frame;
use crate::climate::Flora;
use crate::color::{mix, mul, rgba};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Quat, Vec2, Vec3};
use nd_sim::hash::mix as hmix;
use nd_sim::hash::mix01 as h01;
use std::f32::consts::TAU;
use Surface::{Bark, Foliage, Leaves, Wood};

/// A plant's turn (radians) from its place: no RNG.
fn turn_of(w: Vec2) -> f32 {
    crate::hash::hash01_sin(w) * TAU
}

/// A plant's hash seed from its place.
fn seed_of(w: Vec2) -> u64 {
    hmix(w.x.to_bits() as u64, w.y.to_bits() as u64)
}

/// Every kind of plant the game draws: one family for every caller (the
/// street and garden tree, the park's, the forest's and the styles' looks).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    /// A round-crowned broadleaf (a lime, a maple): the street, garden and
    /// park tree.
    Broadleaf,
    /// A spreading oak: low fork, thick trunk, a crown wider than tall.
    Oak,
    /// A London plane: tall, mottled bark, a high round crown (the street
    /// tree of temperate cities).
    Plane,
    /// A birch: slender, pale bark banded dark, a narrow crown.
    Birch,
    /// A fig: a dense dark dome on a buttressed trunk (tropical streets).
    Fig,
    /// A banyan: a wide umbrella on several stems and aerial roots.
    Banyan,
    /// A spruce or fir: tiers of drooping skirts.
    Conifer,
    /// A pine: a long bare trunk, red-brown up top, a flat crown.
    Pine,
    /// Leaning, curving trunk with a crown of fronds.
    Palm,
    /// Flat-crowned dry-country tree.
    Acacia,
    /// A Joshua-tree yucca: a stout trunk forking into arms tipped with
    /// spiky tufts.
    Yucca,
    /// Bare tapering trunk with a few branches, no canopy.
    Dead,
    /// A columnar cactus with two arms (`canopy` the stem's radius).
    Cactus,
    /// A shrub (`canopy` its radius).
    Bush,
    /// A slim trunk and a smooth round crown (`canopy` its radius): the
    /// clipped garden tree of the dome and capsule looks.
    Ball,
}

impl Species {
    /// Drawn with a lobed broadleaf crown ([`lobed`]).
    pub fn is_lobed(self) -> bool {
        matches!(self, Species::Broadleaf | Species::Oak | Species::Plane | Species::Birch | Species::Fig | Species::Banyan | Species::Pine | Species::Acacia)
    }
}

/// Where a planted tree stands, for [`pick`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// In the kerbside strip of a street.
    Street,
    /// In a garden, a yard, a forecourt, a courtyard.
    Garden,
    /// On a park's lawns and avenues.
    Park,
}

/// [r34-trees] The species of a planted tree for the climate and its
/// place, `r` a 0..1 hash. Street trees are what cities plant: planes and
/// limes in temperate streets, figs and palms in the tropics, palms and
/// shade trees in dry cities, birches where it is cold (conifers are
/// almost never street trees: Sjöman et al. 2012). Parks grow oaks and
/// broadleaves (banyans and figs in the tropics, acacias and palms in dry
/// country); gardens a mix.
pub fn pick(flora: Flora, role: Role, r: f32) -> Species {
    use Species::*;
    match (flora, role) {
        (Flora::Leafy, Role::Street) => if r < 0.45 { Plane } else if r < 0.88 { Broadleaf } else { Oak },
        (Flora::Leafy, Role::Garden) => if r < 0.55 { Broadleaf } else if r < 0.72 { Birch } else if r < 0.9 { Oak } else { Plane },
        (Flora::Leafy, Role::Park) => if r < 0.4 { Oak } else if r < 0.72 { Broadleaf } else if r < 0.86 { Plane } else { Birch },
        (Flora::Palms, Role::Street) => if r < 0.5 { Palm } else if r < 0.85 { Fig } else { Broadleaf },
        (Flora::Palms, Role::Garden) => if r < 0.55 { Palm } else if r < 0.8 { Broadleaf } else { Fig },
        (Flora::Palms, Role::Park) => if r < 0.35 { Palm } else if r < 0.6 { Banyan } else if r < 0.82 { Fig } else { Broadleaf },
        (Flora::Dry, Role::Street) => if r < 0.4 { Palm } else { Broadleaf },
        (Flora::Dry, Role::Garden) => if r < 0.3 { Palm } else if r < 0.45 { Acacia } else { Broadleaf },
        (Flora::Dry, Role::Park) => if r < 0.3 { Palm } else if r < 0.55 { Acacia } else if r < 0.62 { Yucca } else { Broadleaf },
        (Flora::Conifers, Role::Street) => Birch,
        (Flora::Conifers, _) => if r < 0.6 { Conifer } else { Birch },
        (Flora::Moss, _) => if r < 0.5 { Conifer } else { Birch },
    }
}

/// The pale bark a birch is drawn with, whatever bark the caller has.
pub const BIRCH_BARK: [f32; 3] = [0.6, 0.58, 0.54];

/// A species' leaf color from the palette's foliage: each kind drawn toward
/// its own olive and darkened by its own density. [r43-land] They were a
/// tenth or two apart, all the palette's one loud green: a wood was a field of
/// like balls. (Reflectance of whole crowns: pines and spruces 5 to 7 % in the
/// green, oaks and figs 8 to 10 %, planes and birches 11 to 14 %.)
pub fn leaf_tint(sp: Species, leaf: [f32; 3]) -> [f32; 3] {
    // (its own color, how far toward it, how light)
    let (own, k, light) = match sp {
        Species::Broadleaf => ([0.115, 0.150, 0.050], 0.42, 0.84),
        Species::Oak => ([0.105, 0.125, 0.048], 0.55, 0.76),
        Species::Plane => ([0.175, 0.195, 0.070], 0.45, 0.86),
        Species::Birch => ([0.200, 0.215, 0.075], 0.50, 0.88),
        Species::Fig => ([0.062, 0.112, 0.045], 0.55, 0.72),
        Species::Banyan => ([0.078, 0.108, 0.042], 0.55, 0.74),
        Species::Pine => ([0.075, 0.110, 0.066], 0.55, 0.78),
        Species::Conifer => ([0.050, 0.082, 0.050], 0.45, 0.86),
        Species::Palm => ([0.145, 0.175, 0.070], 0.45, 0.90),
        Species::Acacia => ([0.150, 0.155, 0.075], 0.45, 0.86),
        Species::Yucca => ([0.230, 0.250, 0.140], 0.50, 1.0),
        _ => return leaf,
    };
    mul(mix(leaf, own, k), light)
}

/// Any tree, standing on ground at height `y` at a world point. Branch and
/// lean directions come from the position so no RNG is consumed: callers
/// that place thousands of trees keep their streams stable.
///
/// [r36-trees] The crowns are leaf-cluster cards ([`Surface::Leaves`]: photo
/// leaves cut out of the foliage atlas, [`LeafCell`]) round the branch
/// structure, the trunks and limbs real bark ([`Surface::Bark`]); every
/// vertex of both carries its plant's place (`aux`) and how far the wind
/// sways it (colour alpha, [`sway`]) for the foliage material's wind.
#[allow(clippy::too_many_arguments)]
pub fn tree(g: &mut Geometry, w: Vec2, y: f32, kind: Species, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    tree_tinted(g, w, y, kind, h, canopy, bark, leaf_tint(kind, leaf));
}

/// [`tree`] with the species' leaf tint already applied (`leaf`): an
/// instanced model is drawn with white leaves and tinted per tree.
#[allow(clippy::too_many_arguments)]
pub fn tree_tinted(g: &mut Geometry, w: Vec2, y: f32, kind: Species, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    let marks = Marks::of(g);
    draw(g, w, y, kind, h, canopy, bark, leaf);
    marks.finish(g, w, y, h);
}

#[allow(clippy::too_many_arguments)]
fn draw(g: &mut Geometry, w: Vec2, y: f32, kind: Species, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    if kind.is_lobed() {
        lobed(g, w, y, kind, h, canopy, Vec2::ZERO, 0.0, bark, leaf);
        return;
    }
    match kind {
        Species::Yucca => yucca(g, w, y, h, canopy, bark, leaf),
        Species::Cactus => {
            let (col, c) = (rgba(leaf), canopy);
            let m = g.part(Foliage);
            m.cylinder(w, c, c * 0.85, y, y + h, 7, col);
            for k in 0..2 {
                let a = turn_of(w) * 0.955 + k as f32 * 2.6;
                let d = Vec3::new(a.cos(), 0.0, a.sin());
                let y0 = y + h * (0.35 + 0.15 * k as f32);
                let elbow = Vec3::new(w.x, y0, w.y) + d * (c + 0.5);
                m.beam(Vec3::new(w.x, y0, w.y), elbow, c * 0.9, col);
                m.beam(elbow, elbow + Vec3::Y * (h * 0.3), c * 0.8, col);
            }
        }
        Species::Bush => {
            // [r36-trees] A clump of leaf cards (the shrub cell) over two
            // or three lobes sitting on the ground: a few big cards in the
            // base mesh, the rest near.
            let seed = seed_of(w);
            let (rx, ry) = (canopy.max(0.3), (h * 0.5).max(0.2));
            let c = Vec3::new(w.x, y + ry * 0.85, w.y);
            let crown = (c, rx, ry);
            let turn = turn_of(w);
            let n = 2 + (h01(seed, 3) > 0.5) as usize;
            let mut lobes = vec![Lobe { c, rx: rx * 0.8, ry, band: Lod::Base, shade: 0.95 }];
            for k in 0..n {
                let a = turn + k as f32 * TAU / n as f32;
                let lc = Vec3::new(w.x + a.cos() * rx * 0.55, y + ry * 0.6, w.y + a.sin() * rx * 0.55);
                lobes.push(Lobe { c: lc, rx: rx * 0.5, ry: ry * 0.65, band: Lod::Near, shade: 0.85 + 0.15 * h01(seed, 20 + k as u64) });
            }
            crown_cards(g, &lobes, crown, LeafCell::Shrub, leaf, seed, Sizes::shrub(rx), (y, y + h + 0.15));
        }
        Species::Conifer => conifer(g, w, y, h, canopy, bark, leaf),
        Species::Palm => palm(g, w, y, h, canopy, None, bark, leaf),
        Species::Dead => {
            // A snag: a tapering trunk, a few bare limbs (more up close),
            // a broken top.
            let s = seed_of(w);
            let r = |k: u64| h01(s, k);
            let lean = Vec2::from_angle(r(1) * TAU) * h * 0.03;
            let top = Vec3::new(w.x + lean.x, y + h, w.y + lean.y);
            limb(g.part(Bark), Vec3::new(w.x, y - 0.1, w.y), top, trunk_radius(h) * 0.9, 0.06, 5, rgba(bark));
            let n = 2 + (r(2) * 2.99) as usize;
            for k in 0..n {
                let a = r(3) * TAU + k as f32 * 2.1;
                let len = (h * (0.22 + 0.12 * r(10 + k as u64))).clamp(0.8, 3.0);
                let t = 0.5 + 0.4 * k as f32 / n as f32;
                let from = Vec3::new(w.x, y, w.y).lerp(top, t);
                let to = from + Vec3::new(a.cos() * len, len * 0.65, a.sin() * len);
                let near = k >= 2;
                let col = rgba(bark);
                let draw = |g: &mut Geometry| limb(g.part(Bark), from, to, 0.08 + 0.02 * h.min(10.0) * 0.1, 0.03, 4, col);
                if near {
                    g.lod(Lod::Close, draw);
                } else {
                    draw(g);
                }
            }
        }
        Species::Ball => {
            let ax = Axis::vertical(&Frame::world(), w, y);
            let stem = 1.2 * trunk_radius(h);
            revolve(g.part(Bark), &ax, &[(stem, 0.0), (stem * 0.7, h - canopy * 0.5)], 6, None, rgba(bark));
            // (A short ball's crown sits on the ground, never in it.)
            let cy = (y + h - canopy * 0.92).max(y + canopy * 0.92 + (0.55 * canopy).clamp(0.3, 1.2) * 0.6);
            clipped(g, Vec3::new(w.x, cy, w.y), canopy, canopy * 0.92, leaf, seed_of(w));
        }
        _ => {}
    }
}

// ── leaf cards [r36-trees] ──────────────────────────────────────────────────

/// [r36-trees] The cells of the foliage atlas (`assets/textures/foliage`,
/// laid out by `tools/textures/atlas.py` in this order, 4 x 2): each a
/// spray of photo leaves on a twig, its stem at the middle of the bottom
/// edge (the conifer branch and the palm frond lie along the cell instead,
/// their trunk end at the left).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LeafCell {
    Broadleaf,
    Oak,
    Plane,
    Birch,
    Tropical,
    Conifer,
    Frond,
    Shrub,
}

impl LeafCell {
    /// The cell's UV rectangle `[u0, v0, u1, v1]` in the atlas (v runs up:
    /// the image's top row of cells is v 0.5..1).
    pub fn rect(self) -> [f32; 4] {
        let k = self as u32;
        let (c, r) = ((k % 4) as f32, (k / 4) as f32);
        [c / 4.0, 1.0 - (r + 1.0) / 2.0, (c + 1.0) / 4.0, 1.0 - r / 2.0]
    }

    /// The cell a species' crown is made of.
    pub fn of(sp: Species) -> Self {
        match sp {
            Species::Oak => LeafCell::Oak,
            Species::Plane => LeafCell::Plane,
            Species::Birch | Species::Acacia => LeafCell::Birch,
            Species::Fig | Species::Banyan => LeafCell::Tropical,
            Species::Conifer | Species::Pine => LeafCell::Conifer,
            Species::Palm | Species::Yucca => LeafCell::Frond,
            Species::Bush | Species::Ball => LeafCell::Shrub,
            _ => LeafCell::Broadleaf,
        }
    }

    /// [r36-trees] (fix pass) A patch deep inside the cell's leaves: its
    /// centre (UV) and its half-size in texels of the 2048 x 1024 atlas
    /// (opaque all over: found in the atlas's alpha, guarded by `nd_app`
    /// `foliage::tests`): for a blade or a stem too thin to show a leaf.
    pub fn solid(self) -> ([f32; 2], f32) {
        match self {
            LeafCell::Broadleaf => ([0.1077, 0.8247], 40.0),
            LeafCell::Oak => ([0.3835, 0.8032], 40.0),
            LeafCell::Plane => ([0.6428, 0.7827], 40.0),
            LeafCell::Birch => ([0.8674, 0.8726], 32.0),
            LeafCell::Tropical => ([0.1580, 0.3716], 40.0),
            LeafCell::Conifer => ([0.3079, 0.2417], 2.0),
            LeafCell::Frond => ([0.6160, 0.3228], 21.0),
            LeafCell::Shrub => ([0.8733, 0.3794], 40.0),
        }
    }

    /// [r46-trees] The square of the cell fullest of leaves: its center (UV)
    /// and its half side in texels. A crown's middle ([`leafy_core`]) wears it
    /// at the size its cards do: seven to nine tenths leaves, the gaps
    /// between them real.
    pub fn dense(self) -> ([f32; 2], f32) {
        // (The square's low corner from the cell's own, in texels, and its side.)
        let (x, y, side) = match self {
            LeafCell::Broadleaf => (124.0, 144.0, 320.0),
            LeafCell::Oak => (120.0, 148.0, 320.0),
            LeafCell::Plane => (108.0, 132.0, 320.0),
            LeafCell::Birch => (124.0, 188.0, 256.0),
            LeafCell::Tropical => (100.0, 228.0, 256.0),
            LeafCell::Conifer => (92.0, 128.0, 192.0),
            LeafCell::Frond => (172.0, 128.0, 256.0),
            LeafCell::Shrub => (88.0, 104.0, 320.0),
        };
        let [u, v, _, _] = self.rect();
        ([u + (x + side * 0.5) / 2048.0, v + (y + side * 0.5) / 1024.0], side * 0.5)
    }

    /// [r46-trees] Whether a UV is a crown's middle's ([`leafy_core`]: its
    /// u one atlas to the left, which a repeating texture shows the same):
    /// a closed surface, where the cards are open and drawn from both faces.
    pub fn in_core(uv: [f32; 2]) -> bool {
        uv[0] < 0.0
    }

    /// [r36-trees] (fix 4) Whether a UV is a far crown shell's
    /// ([`far_shell`]: its cell's solid patch moved one atlas over, the
    /// foliage shader's sign to draw it only past the card bands).
    pub fn in_shell(uv: [f32; 2]) -> bool {
        uv[0] > SHELL_U - 0.5
    }

    /// Every cell, in the atlas's order.
    pub const ALL: [LeafCell; 8] = [LeafCell::Broadleaf, LeafCell::Oak, LeafCell::Plane, LeafCell::Birch, LeafCell::Tropical, LeafCell::Conifer, LeafCell::Frond, LeafCell::Shrub];

    /// Whether its leaves stay green the year round (no autumn colour).
    pub fn evergreen(self) -> bool {
        matches!(self, LeafCell::Tropical | LeafCell::Conifer | LeafCell::Frond)
    }
}

/// [r36-trees] (fix 4) What a far crown shell adds to its UVs' u (the
/// foliage shader takes it off again: `nd_app` `foliage.rs`, `SHELL_U`;
/// two atlases over, so no card's corner on the atlas's right edge, u 1,
/// reads as one).
pub const SHELL_U: f32 = 2.0;

/// [r46-trees] How far a plant's tip sways for each meter of its height, and
/// at most ([`sway`]; the far trees' cards bend as much: `nd_app` `far_trees`).
pub const SWAY_A_METER: f32 = 0.03;
pub const SWAY_MOST: f32 = 0.7;

/// [r36-trees] How far the wind sways a point of a plant per unit of wind
/// (metres, before the material's wind strength), stored in its colour's
/// alpha: nothing at the foot, rising with the square of the height up the
/// plant (a stem bends like a cantilever), more for a taller plant (its
/// crown moves further), plus a little for reach out from the trunk.
pub fn sway(rise: f32, out: f32, h: f32) -> f32 {
    let h = h.max(0.5);
    let t = (rise / h).clamp(0.0, 1.2);
    ((t * t) * (SWAY_A_METER * h).min(SWAY_MOST) + 0.02 * out.min(6.0) * t.min(1.0)).clamp(0.0, 1.0)
}

/// [r36-trees] The vertex counts of the leaves and bark in every layer of a
/// geometry before a plant is drawn, so [`Marks::finish`] can give the
/// plant's new vertices their wind (whatever layer the caller draws in).
struct Marks([[usize; 2]; 4]);

const WINDY: [Surface; 2] = [Leaves, Bark];

impl Marks {
    fn of(g: &Geometry) -> Self {
        let mut m = [[0; 2]; 4];
        for (k, s) in WINDY.iter().enumerate() {
            m[0][k] = g.parts[s.index()].positions.len();
            for l in 0..3 {
                m[l + 1][k] = g.detail[l].get(s.index()).map_or(0, |d| d.positions.len());
            }
        }
        Self(m)
    }

    /// The plant at `w` (foot at `y`, `h` tall): its place into every new
    /// leaf and bark vertex's `aux`, its sway into their colour's alpha.
    fn finish(&self, g: &mut Geometry, w: Vec2, y: f32, h: f32) {
        let foot = Vec3::new(w.x, y, w.y);
        let one = |m: &mut MeshData, from: usize, leaves: bool| {
            if m.positions.len() <= from {
                return;
            }
            for i in from..m.positions.len() {
                // (Not a closed leafy core: squashing one folds its faces;
                // its maker keeps it in bounds.)
                if leaves && !LeafCell::in_core(m.uvs[i]) && !LeafCell::in_shell(m.uvs[i]) {
                    // A card's corner never under the plant's ground nor
                    // far over its top (squashed back to them: a safety;
                    // the crown's cards keep within its span already).
                    m.positions[i][1] = m.positions[i][1].clamp(foot.y + 0.02, foot.y + h.max(0.3) * 1.2 + 1.0);
                }
                let p = Vec3::from(m.positions[i]);
                let out = Vec2::new(p.x - foot.x, p.z - foot.z).length();
                m.colors[i][3] = sway(p.y - foot.y, out, h);
            }
            m.set_aux(from, [w.x, w.y]);
        };
        for (k, s) in WINDY.iter().enumerate() {
            let leaves = *s == Leaves;
            one(&mut g.parts[s.index()], self.0[0][k], leaves);
            for l in 0..3 {
                if let Some(m) = g.detail[l].get_mut(s.index()) {
                    one(m, self.0[l + 1][k], leaves);
                }
            }
        }
    }
}

/// [r36-trees] One leaf-cluster card. `foot` is the spray's stem end (the
/// middle of the cell's bottom edge; with `along_u` the cell's left edge
/// middle: the conifer branch's and the frond's trunk end), `reach` the way
/// the spray grows (unit), `across` the card's other side (unit), `len` x
/// `wide` metres. Its normals are bent from the card's own toward the
/// crown's surface (`out_of`, by `bend`), so a crown of cards lights as one
/// rounded mass, and are not flipped on the back face (the foliage
/// material draws both faces with the same normal). [r42-look] Each corner
/// takes the light that reaches it there (`light`, [`canopy_light`]).
/// [r46-trees] Cut to the cell's outline ([`crate::leaf_outline`]): what a
/// square's four corners would have, laid out between them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn card(m: &mut MeshData, foot: Vec3, reach: Vec3, across: Vec3, len: f32, wide: f32, cell: LeafCell, along_u: bool, col: [f32; 3], light: &dyn Fn(Vec3) -> f32, bend: f32, out_of: &dyn Fn(Vec3) -> Vec3) {
    let [u0, v0, u1, v1] = cell.rect();
    let half = across * (wide * 0.5);
    let corners = [foot - half, foot + half, foot + half + reach * len, foot - half + reach * len];
    let mid = foot + reach * (len * 0.5);
    let mut nc = across.cross(reach).normalize_or(Vec3::Y);
    if nc.dot(out_of(mid)) < 0.0 {
        nc = -nc;
    }
    // The texture's u direction on the card, and its handedness against
    // the card's normal (the bitangent along v).
    let (tu, tv) = if along_u { (reach, across) } else { (across, reach) };
    let hand = if nc.cross(tu).dot(tv) >= 0.0 { 1.0 } else { -1.0 };
    let at = corners.map(|p| {
        let mut n = (nc * (1.0 - bend) + out_of(p) * bend).normalize_or(nc);
        // (Never turned against the card's face: its shading flips there.)
        if n.dot(nc) < 0.3 {
            n = (n + nc * (0.3 - n.dot(nc) + 0.05)).normalize_or(nc);
        }
        (n, light(p))
    });
    let base = m.positions.len() as u32;
    for &[x, y] in crate::leaf_outline::of(cell) {
        // (s across, t along; the four corners' shares of the point.)
        let (s, t) = if along_u { (y, x) } else { (x, y) };
        let share = [(1.0 - s) * (1.0 - t), s * (1.0 - t), s * t, (1.0 - s) * t];
        let n = (0..4).map(|k| at[k].0 * share[k]).sum::<Vec3>().normalize_or(nc);
        let k: f32 = (0..4).map(|k| at[k].1 * share[k]).sum();
        m.positions.push((foot + across * (wide * (s - 0.5)) + reach * (len * t)).to_array());
        m.normals.push(n.to_array());
        m.colors.push(rgba(mul(col, k)));
        m.uvs.push([u0 + (u1 - u0) * x, v0 + (v1 - v0) * y]);
        m.tangents.push([tu.x, tu.y, tu.z, hand]);
    }
    // (The outline runs counterclockwise from u to v.)
    let round = tu.cross(tv).dot(nc) >= 0.0;
    m.indices.extend(crate::leaf_outline::triangles().flat_map(|[a, b, c]| if round { [a, b, c] } else { [a, c, b] }).map(|i| base + i));
}

/// The outward normal of an ellipsoid crown (centre, radius round,
/// half-height) at a point.
fn crown_out(crown: (Vec3, f32, f32), p: Vec3) -> Vec3 {
    let (c, rx, ry) = crown;
    let d = p - c;
    Vec3::new(d.x / (rx * rx).max(1e-4), d.y / (ry * ry).max(1e-4), d.z / (rx * rx).max(1e-4)).normalize_or(Vec3::Y)
}

/// [r42-look] How much of the sky a leaf at `p` sees through the crown over
/// and around it, against a leaf on the sunny top: about 1.25 there, under half
/// that on the underside, a quarter of it deep at the core. A path tracer finds this
/// by itself; here it is baked into the leaves' colors when the tree is made,
/// so a crown has depth (dark gaps, a dark underside, light tips) under any
/// sun, at no cost a frame. (Until round 42 a whole card had one shade and
/// the darkest was 0.53 of the lightest: a crown read as a green ball.)
fn canopy_light(crown: (Vec3, f32, f32), p: Vec3) -> f32 {
    let (c, rx, ry) = crown;
    let d = (p - c) / Vec3::new(rx.max(0.05), ry.max(0.05), rx.max(0.05));
    let deep = nd_sim::geom::smoothstep(0.35, 1.02, d.length());
    let under = nd_sim::geom::smoothstep(-0.95, 0.55, d.y);
    1.27 * (0.26 + 0.74 * deep) * (0.42 + 0.58 * under)
}

/// One lobe of a crown: an ellipsoid (`rx` round, `ry` half-height) whose
/// shell the cards fill, the detail band of its own cards, its shade.
#[derive(Clone, Copy, Debug)]
struct Lobe {
    c: Vec3,
    rx: f32,
    ry: f32,
    band: Lod,
    shade: f32,
}

/// The cards of a crown: the big inner cards (in the lobe's own band, the
/// base mesh for the main lobes: what a far view draws, and what the
/// buildings' triangle budgets count) and the smaller outer ones (near
/// detail), their sizes in metres and how many the whole crown has (shared
/// by the lobes by their size).
#[derive(Clone, Copy, Debug)]
struct Sizes {
    inner: f32,
    outer: f32,
    n_inner: f32,
    n_outer: f32,
}

impl Sizes {
    /// A tree crown of radius `rx`: about 11 shell cards a metre of radius
    /// and 34 small outer ones (fewer: their overdraw cost a suburb view
    /// GPU time).
    fn tree(rx: f32) -> Self {
        // [r36-trees] (resumed) The base cards cover the crown's shell, not
        // only its inside: past the crossfade a crown is its base alone, and
        // with ~7 cards a metre deep inside it read as a bare tree from
        // 150 m on. Over a dark core (`lobe_core`) the gaps read as the
        // crown's shade.
        // [r36-trees] (fix pass) A small crown (a garden's, a street's) a
        // few more: at the reference view (60 m up) they read thinner than
        // the old solid crowns.
        let n_inner = (11.0 * rx + (24.0 - 6.0 * rx).max(0.0)).clamp(20.0, 48.0);
        let n_outer = (34.0 * rx + (40.0 - 13.0 * rx).max(0.0)).clamp(14.0, 200.0);
        Self { inner: (0.6 * rx).clamp(1.2, 3.4), outer: (0.3 * rx).clamp(0.8, 1.8), n_inner, n_outer }
    }
    /// A shrub of radius `rx` (smaller cards).
    fn shrub(rx: f32) -> Self {
        Self { inner: (0.7 * rx).clamp(0.4, 1.6), outer: (0.55 * rx).clamp(0.35, 1.1), n_inner: (8.0 * rx).clamp(3.0, 14.0), n_outer: (26.0 * rx).clamp(6.0, 44.0) }
    }
}

/// [r36-trees] Fill a crown's lobes with leaf cards: big cards deep inside
/// each lobe (so the crown is never see-through) in the lobe's own band,
/// smaller cards over its shell near (Close for a lobe already in Close),
/// spread evenly over the lobe (a Fibonacci sphere, turned by the plant's
/// hash), each a spray growing out and up from inside the crown, darker
/// low and deep in the crown (the crown shades itself).
/// `span`: the lowest and highest a card may reach (a pruned street
/// crown's headroom, the tree's top): a card past either is moved back.
#[allow(clippy::too_many_arguments)]
fn crown_cards(g: &mut Geometry, lobes: &[Lobe], crown: (Vec3, f32, f32), cell: LeafCell, leaf: [f32; 3], seed: u64, sz: Sizes, span: (f32, f32)) {
    const GOLDEN: f32 = 2.399_963;
    let out_of = |p: Vec3| crown_out(crown, p);
    // [r42-look] Darker low in the crown and deep inside it.
    let light = |p: Vec3| canopy_light(crown, p);
    let area_of = |lb: &Lobe| { let avg = (lb.rx * 2.0 + lb.ry) / 3.0; avg * avg };
    let total: f32 = lobes.iter().map(area_of).sum::<f32>().max(1e-3);
    for (li, lb) in lobes.iter().enumerate() {
        let ls = hmix(seed, 300 + li as u64);
        let r = |k: u64| h01(ls, k);
        let avg = (lb.rx * 2.0 + lb.ry) / 3.0;
        let share = area_of(lb) / total;
        let outer_band = if lb.band == Lod::Close { Lod::Close } else { Lod::Near };
        // A dark core in the lobe's own band (not for the small near and
        // close lobes): no daylight through the middle of a grown crown, and the
        // gaps between the cards read as its depth.
        // (The main lobe's in the base mesh, the others' from Mid on.)
        // [r36-trees] (fix 5) A bush's main lobe too: its cards alone were
        // loose flakes over the lawn (review r36-trees fix 4 re-review, A).
        if cell == LeafCell::Shrub {
            // (One cheap clump, five sides on four rings, 0.8 x the lobe,
            // and no far crown: a lot's bushes are many and small.)
            if li == 0 {
                let (rings, c) = lobe_rings(lb, 0.8, span.0, 5, &SHELL_RINGS);
                leafy_core(g, &rings, mul(leaf, 0.85 * lb.shade), cell, sz.inner, c, &light);
            }
        } else if matches!(lb.band, Lod::Base | Lod::Mid) {
            let cb = if lb.band == Lod::Base && li > 0 { Lod::Mid } else { lb.band };
            g.lod(cb, |g| lobe_core(g, lb, cell, leaf, sz.inner, span.0, &light));
            // [r36-trees] (fix 4) And the lobe's far crown (base mesh: far
            // cells draw it), shown past the card bands.
            lobe_shell(g, lb, cell, leaf, span.0, &light);
        }
        for (layer, (band, size, depth, count)) in [(lb.band, sz.inner, (0.66, 1.0), sz.n_inner), (outer_band, sz.outer, (0.84, 1.06), sz.n_outer)].into_iter().enumerate() {
            let size = size.min(avg * 1.7).max(0.25);
            let n = ((count * share).round() as usize).max(2);
            let turn = r(1) * TAU;
            {
                for i in 0..n {
                    let ks = (i as u64) * 7 + if layer == 0 { 1000 } else { 0 };
                    // An even spread over the sphere, jittered.
                    let z = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
                    let rr = (1.0 - z * z).max(0.0).sqrt();
                    let a = turn + i as f32 * GOLDEN + 0.3 * (r(ks + 2) - 0.5);
                    let u = Vec3::new(rr * a.cos(), z, rr * a.sin());
                    let d = depth.0 + (depth.1 - depth.0) * r(ks + 3);
                    let q = lb.c + Vec3::new(u.x * lb.rx, u.y * lb.ry, u.z * lb.rx) * d;
                    // [r36-trees] (fix 2) The spray lies across the lobe's
                    // surface, its leaves facing out, tipped out from it
                    // (the outer ones more, so the outline stays ragged)
                    // and a little up, turned at random about the
                    // surface's normal. Grown straight out (the card's
                    // face across the surface, as before), a crown seen
                    // from outside showed its cards edge on: loose wisps
                    // from the city view (review r36-trees round 2, A).
                    let out = crown_out((lb.c, lb.rx, lb.ry), q);
                    let jit = Vec3::new(r(ks + 4) - 0.5, r(ks + 5) - 0.5, r(ks + 6) - 0.5);
                    let t0 = out.cross(if out.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
                    let roll = r(ks + 7) * TAU;
                    let tang = t0 * roll.cos() + out.cross(t0) * roll.sin();
                    let tr = h01(hmix(ls, 77), i as u64 + 4096 * layer as u64);
                    let tilt = if layer == 0 { 0.25 + 0.3 * tr } else { 0.45 + 0.5 * tr };
                    let reach = (tang + out * tilt + Vec3::Y * 0.25 + jit * 0.3).normalize_or(Vec3::Y);
                    let side = out.cross(reach).normalize_or(t0);
                    let len = size * (0.8 + 0.4 * r(ks + 8));
                    let mut foot = q - reach * (len * 0.45);
                    // Inside the crown's span: the card's lowest and
                    // highest corners.
                    let ys = [0.0f32, 1.0].map(|t| foot.y + reach.y * len * t);
                    let (lo, hi) = (ys[0].min(ys[1]) - side.y.abs() * len * 0.5, ys[0].max(ys[1]) + side.y.abs() * len * 0.5);
                    if lo < span.0 {
                        foot.y += span.0 - lo;
                    } else if hi > span.1 {
                        foot.y -= (hi - span.1).min(lo - span.0);
                    }
                    let shade = lb.shade * (0.92 + 0.16 * r(ks + 9));
                    // One in four of a base lobe's shell cards in Mid
                    // (700 m): from further a crown is its core and three
                    // quarters of its shell (the far cells and the chunks'
                    // base meshes: a thinner base vanished at 500 m), and
                    // the buildings' base budgets hold.
                    let b = if band == Lod::Base && i % 4 == 3 { Lod::Mid } else { band };
                    g.lod(b, |g| card(g.part(Leaves), foot, reach, side, len, len, cell, false, mul(leaf, shade), &light, 0.75, &out_of));
                }
            }
        }
    }
}

/// [r36-trees] (fix pass) A crown's closed middle drawn as leaves: the strip
/// of `rings` in the leaves' mesh, its normals the crown's (centre, radius
/// round, half-height). In the foliage material it sways with the crown, takes
/// an instanced tree's tint and turns autumnal with its leaves (review
/// r36-trees #7: a standard-material core stood still and green while
/// its leaves moved and turned).
///
/// [r46-trees] Its leaves as big as the cards', a whole cell to `across`
/// meters: every triangle its own piece of the cell's fullest square
/// ([`LeafCell::dense`]), turned at random, cut out by its leaves as a card
/// is. (One patch of leaf 80 texels wide was drawn out over the whole middle:
/// a smooth dark ball in every gap between the cards.)
fn leafy_core(g: &mut Geometry, rings: &[Vec<Vec3>], col: [f32; 3], cell: LeafCell, across: f32, crown: (Vec3, f32, f32), light: &dyn Fn(Vec3) -> f32) {
    let mut s = MeshData::default();
    s.strip(rings, rgba(col));
    crown_normals(&mut s, 0, crown.0, crown.1, crown.2);
    let ([cu, cv], half) = cell.dense();
    let m = g.part(Leaves);
    for t in s.indices.chunks_exact(3) {
        let v = [t[0], t[1], t[2]].map(|i| i as usize);
        let p = v.map(|i| Vec3::from(s.positions[i]));
        let ex = (p[1] - p[0]).normalize_or_zero();
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            continue;
        }
        let ey = n.cross(ex);
        // The triangle laid flat round its own middle, in texels, turned.
        let mid = (p[0] + p[1] + p[2]) / 3.0;
        let seed = crate::hash::hash2((mid.x * 32.0).round() as i64 as u64 ^ (mid.y * 32.0).round() as i64 as u64 * 7919, (mid.z * 32.0).round() as i64 as u64);
        let turn = Vec2::from_angle(h01(seed, 1) * TAU);
        let mut q = p.map(|p| turn.rotate(Vec2::new((p - mid).dot(ex), (p - mid).dot(ey)) * 512.0 / across.max(0.1)));
        let (lo, hi) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
        let shrink = (2.0 * half / (hi - lo).max_element().max(1.0)).min(1.0);
        let room = Vec2::splat(half) - (hi - lo) * 0.5 * shrink;
        let to = Vec2::new(h01(seed, 2) * 2.0 - 1.0, h01(seed, 3) * 2.0 - 1.0) * room.max(Vec2::ZERO);
        q = q.map(|q| (q - (lo + hi) * 0.5) * shrink + to);
        let u = ex * turn.x - ey * turn.y;
        let from = m.positions.len() as u32;
        for k in 0..3 {
            let c = s.colors[v[k]];
            let lit = light(p[k]);
            m.positions.push(p[k].to_array());
            m.normals.push(s.normals[v[k]]);
            m.colors.push([c[0] * lit, c[1] * lit, c[2] * lit, c[3]]);
            m.uvs.push([cu + q[k].x / 2048.0 - 1.0, cv + q[k].y / 1024.0]);
            m.tangents.push([u.x, u.y, u.z, 1.0]);
        }
        m.indices.extend([from, from + 1, from + 2]);
    }
}

/// [r36-trees] (resumed) A lobe's core: a lumpy leafy ellipsoid inside
/// its cards, in the leaves' colour shaded (the crown's depth, not black:
/// a near-black core showed through the cards as a faceted blob), never
/// under `floor` (a short, wide crown's lobes reach the ground).
///
/// [r36-trees] (fix 2) A fuller core: about 0.6-0.66 x the lobe (was
/// 0.5-0.56), eight sides on five rings, each vertex pushed in or out by
/// its own hash so it is a clump, not a ball, under the cards (which now
/// lie across the surface, facing out: [`crown_cards`]). 64 triangles a
/// lobe.
fn lobe_core(g: &mut Geometry, lb: &Lobe, cell: LeafCell, leaf: [f32; 3], across: f32, floor: f32, light: &dyn Fn(Vec3) -> f32) {
    // (A small crown's shell a little fuller: its few cards cover less.)
    let k = 0.6 + 0.06 * ((3.0 - lb.rx) / 1.5).clamp(0.0, 1.0);
    let (rings, crown) = lobe_rings(lb, k, floor, 8, &CORE_RINGS);
    leafy_core(g, &rings, mul(leaf, 0.8 * lb.shade), cell, across, crown, light);
}

/// [r36-trees] (fix 4) A lobe's far crown ([`far_shell`]): the lumpy
/// ellipsoid of its core grown out to where its cards reach
/// ([`SHELL_K`] x the lobe), in the cards' mean colour (their leaf colour
/// at the crown's average shade), five sides on four rings (30
/// triangles: a park's base mesh keeps to its budget, and from 300 m a
/// lobe is a few pixels across).
fn lobe_shell(g: &mut Geometry, lb: &Lobe, cell: LeafCell, leaf: [f32; 3], floor: f32, light: &dyn Fn(Vec3) -> f32) {
    let (rings, crown) = lobe_rings(lb, SHELL_K, floor, 5, &SHELL_RINGS);
    far_shell(g, &rings, mul(leaf, SHELL_SHADE * lb.shade), cell, crown, light);
}

/// [r36-trees] (fix 4) How far out of a lobe its far crown reaches, and
/// how light it is against the leaf colour (the cards' mean shade over
/// the crown: `crown_cards`' 0.74-1.04 low to high, 0.72-1.0 deep to out).
/// [r36-trees] (fix 5) 0.94 x the lobe (was 1.04): once the atlas was
/// sampled right the shell is solid all over, and at 1.04 the far parks
/// stood 18-28 % greener than main's crowns.
/// [r36-trees] (fix 6) A near tree's far crown 0.78 x the leaf colour (was
/// 1.0), and a far tile's crown and its six big cards 0.85 x what they
/// were ([`FAR_SHADE`]): drawn solid and lit all over, with no gaps or
/// self-shadow between cards, the far woods stood 17-25 % greener than
/// main's from 600 m out. Darker, not smaller: the size matches the
/// cards' reach. (`crowns_have_a_far_shell_the_size_of_the_crown` holds
/// the shell to at least 0.5 x the cards' reach, loosened from 0.6 with
/// SHELL_K's 0.94 in fix 5.)
const SHELL_K: f32 = 0.94;
const SHELL_SHADE: f32 = 0.78;
const FAR_SHADE: f32 = 0.85;

/// The heights of a core's rings and a far crown's (-1 the lobe's
/// bottom, 1 its top). (A far crown's five-sided rings take 1.04 x the
/// lobe: a pentagon covers 0.76 of its circle, the core's octagon 0.9.)
const CORE_RINGS: [f32; 5] = [-0.985, -0.55, 0.05, 0.6, 0.999];
const SHELL_RINGS: [f32; 4] = [-0.9, -0.3, 0.45, 0.999];

/// The rings of a lobe's lumpy ellipsoid at `k` x its size (`sides` a
/// ring, at the heights `ts`), squashed over `floor`, and its (centre,
/// radius round, half-height).
fn lobe_rings(lb: &Lobe, k: f32, floor: f32, sides: usize, ts: &[f32]) -> (Vec<Vec<Vec3>>, (Vec3, f32, f32)) {
    let (rx, ry) = (lb.rx * k, lb.ry * k);
    let rot = lb.c.x * 0.37 + lb.c.z * 0.61;
    let seed = crate::hash::hash2((lb.c.x * 8.0).round() as i64 as u64, (lb.c.z * 8.0).round() as i64 as u64);
    // (Squashed, not cut, where the lobe reaches under `floor`: its rings
    // stay in order, so the shell stays closed and faces out.)
    let top = lb.c.y + ry;
    let lo = (lb.c.y - ry).max(floor + 0.05).min(top - 0.1);
    let (cy, ry) = ((lo + top) * 0.5, (top - lo) * 0.5);
    let rings: Vec<Vec<Vec3>> = ts
        .iter()
        .enumerate()
        .map(|(j, &t)| {
            let rr = (1.0 - t * t).max(0.0).sqrt() * rx;
            let yy = cy + t * ry;
            (0..sides)
                .map(|i| {
                    let a = rot + i as f32 * TAU / sides as f32 + 0.4 * j as f32;
                    // (Smoothed out on a flat lobe, an acacia's: lumps on a
                    // thin disc folded its faces against its normals.)
                    let bump = 1.0 + (0.18 * h01(seed, (j * 8 + i) as u64) - 0.09) * (ry / rx.max(0.01)).min(1.0);
                    Vec3::new(lb.c.x + a.cos() * rr * bump, yy, lb.c.z + a.sin() * rr * bump)
                })
                .collect()
        })
        .collect();
    (rings, (Vec3::new(lb.c.x, cy, lb.c.z), rx, ry))
}

/// [r36-trees] (fix 4) The far crown: a closed leafy shell ([`leafy_core`])
/// the size of the crown, in the base mesh (so a far cell draws it too),
/// its UVs moved [`SHELL_U`] over, which tells the foliage shader to draw
/// it only past the card bands, dithered in over its band (`shell_fade`).
/// From there on a crown's cards are a few pixels each and could not hold
/// its mass (a park of young trees all but vanished from 700 m out:
/// review r36-trees fix 3 re-review, A); the shell is what main's solid
/// crowns were, in the leaves' own texture, tint and season.
fn far_shell(g: &mut Geometry, rings: &[Vec<Vec3>], col: [f32; 3], cell: LeafCell, crown: (Vec3, f32, f32), light: &dyn Fn(Vec3) -> f32) {
    g.lod(Lod::Base, |g| {
        let from = g.part(Leaves).positions.len();
        ragged_core(g, rings, col, cell, crown, light);
        for uv in &mut g.part(Leaves).uvs[from..] {
            uv[0] += SHELL_U;
        }
    });
}

/// [r43-land] A conifer's crown from far off: three whorls of boughs, one
/// over the other, each stepping out past the one above, no two boughs as
/// long. A near tree's far crown and a far tile's tree wear the same.
fn whorls(p: Vec2, y: f32, h: f32, r: f32, seed: u64) -> Vec<Vec<Vec3>> {
    let rot = h01(seed, 599) * TAU;
    [(0.05, 0.66), (0.21, 1.0), (0.37, 0.56), (0.47, 0.76), (0.60, 0.34), (0.70, 0.50), (1.0, 0.02)]
        .iter()
        .enumerate()
        .map(|(j, (t, k))| {
            (0..5)
                .map(|i| {
                    let a = rot + i as f32 * TAU / 5.0 + 0.5 * (j / 2) as f32;
                    let out = r * k * (0.84 + 0.32 * h01(seed, 600 + (j * 5 + i) as u64));
                    Vec3::new(p.x + a.cos() * out, y + h * t, p.y + a.sin() * out)
                })
                .collect()
        })
        .collect()
}

/// [r42-look] A crown drawn as one solid shell (a far crown, a far tile's
/// tree) broken up as leaves are: every corner
/// its own shade and its normal knocked off the ellipsoid's, or it is a smooth
/// green balloon. (Less on a flat crown, a banyan's: knocked as far, a normal
/// there turned against its face.)
fn ragged_core(g: &mut Geometry, rings: &[Vec<Vec3>], col: [f32; 3], cell: LeafCell, crown: (Vec3, f32, f32), light: &dyn Fn(Vec3) -> f32) {
    // (Only the new crown's own vertices and triangles are gone over: a far
    // tile holds thousands of crowns in one mesh.)
    let m = g.part(Leaves);
    let (from, from_index) = (m.positions.len(), m.indices.len());
    m.strip(rings, rgba(col));
    crown_normals(m, from, crown.0, crown.1, crown.2);
    let ([u, v], half) = cell.solid();
    let (hu, hv) = (half / 2048.0, half / 1024.0);
    for i in from..m.uvs.len() {
        let n = m.normals[i];
        m.uvs[i] = [u + hu * n[0], v + hv * (0.7 * n[2] + 0.3 * n[1])];
        let k = light(Vec3::from(m.positions[i]));
        for c in &mut m.colors[i][..3] {
            *c *= k;
        }
    }
    let far = 0.55 * (crown.2 / crown.1.max(0.01)).min(1.0);
    for i in from..m.positions.len() {
        let q = m.positions[i].map(|x| (x * 16.0).round() as i64 as u64);
        let s = crate::hash::hash2(q[0] ^ q[1] << 24, q[2]);
        let k = 0.72 + 0.56 * h01(s, 1);
        for c in &mut m.colors[i][..3] {
            *c *= k;
        }
        let knock = Vec3::new(h01(s, 2) - 0.5, h01(s, 3) - 0.5, h01(s, 4) - 0.5) * far;
        m.normals[i] = (Vec3::from(m.normals[i]) + knock).normalize_or(Vec3::Y).to_array();
    }
    // [r43-land] Never past the face it lights: the steps of a conifer's
    // whorls lie nearly flat, and a normal knocked there turned against its
    // own triangle.
    for t in (from_index..m.indices.len()).step_by(3) {
        let v = [0, 1, 2].map(|k| m.indices[t + k] as usize);
        let [a, b, c] = v.map(|i| Vec3::from(m.positions[i]));
        let face = (b - a).cross(c - a).normalize_or_zero();
        for i in v {
            let n = Vec3::from(m.normals[i]);
            let d = n.dot(face);
            if d < 0.15 {
                m.normals[i] = (n + face * (0.15 - d)).normalize_or(face).to_array();
            }
        }
    }
}

/// [r36-trees] A clipped crown (the dome and capsule looks' ball, a
/// tub tree, a hedge's top): a dark solid core and leaf cards laid flat on
/// its surface, as a clipped shrub's outer leaves lie.
fn clipped(g: &mut Geometry, c: Vec3, rx: f32, ry: f32, leaf: [f32; 3], seed: u64) {
    clipped_core(g, c, rx, ry, leaf);
    clipped_leaves(g, c, rx, ry, leaf, seed);
}

/// A clipped crown's dark solid core.
fn clipped_core(g: &mut Geometry, c: Vec3, rx: f32, ry: f32, leaf: [f32; 3]) {
    let prof = ball_profile(rx * 0.9, ry * 0.88, c.y, 6);
    let rings: Vec<Vec<Vec3>> = prof[1..prof.len() - 1]
        .iter()
        .enumerate()
        .map(|(j, &(r, yy))| (0..6).map(|i| {
            let a = i as f32 * TAU / 6.0 + 0.3 * j as f32;
            Vec3::new(c.x + a.cos() * r, yy, c.z + a.sin() * r)
        }).collect())
        .collect();
    leafy_core(g, &rings, mul(leaf, 0.7), LeafCell::Shrub, (0.55 * rx).clamp(0.3, 1.2), (c, rx, ry), &|p| canopy_light((c, rx, ry), p));
}

/// A clipped crown's leaf cards, laid flat on its surface.
fn clipped_leaves(g: &mut Geometry, c: Vec3, rx: f32, ry: f32, leaf: [f32; 3], seed: u64) {
    let crown = (c, rx, ry);
    let out_of = |p: Vec3| crown_out(crown, p);
    let area = 4.0 * std::f32::consts::PI * ((rx * 2.0 + ry) / 3.0).powi(2);
    let size = (0.55 * rx).clamp(0.3, 1.2);
    // (The base few, over the dark core; the near layer dense.)
    for (band, k, depth) in [(Lod::Base, 0.35, 0.9), (Lod::Near, 1.2, 0.95)] {
        let n = ((k * area / (size * size)).round() as usize).clamp(6, 120);
        g.lod(band, |g| {
            let m = g.part(Leaves);
            for i in 0..n {
                let ks = i as u64 * 5 + if band == Lod::Base { 0 } else { 5000 };
                let z = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
                let rr = (1.0 - z * z).max(0.0).sqrt();
                let a = i as f32 * 2.399_963 + h01(seed, ks) * 0.5;
                let u = Vec3::new(rr * a.cos(), z, rr * a.sin());
                let q = c + Vec3::new(u.x * rx, u.y * ry, u.z * rx) * depth;
                let out = out_of(q);
                // Flat on the surface: the spray along the surface, its face out.
                let t0 = out.cross(if out.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
                let roll = h01(seed, ks + 1) * TAU;
                let reach = (t0 * roll.cos() + out.cross(t0) * roll.sin()).normalize_or(t0);
                let side = out.cross(reach).normalize_or(t0);
                let reach = (reach + out * (0.15 + 0.3 * h01(seed, ks + 3))).normalize();
                card(m, q - reach * size * 0.5, reach, side, size, size, LeafCell::Shrub, false, mul(leaf, 0.92 + 0.16 * h01(seed, ks + 2)), &|p| canopy_light(crown, p), 0.5, &out_of);
            }
        });
    }
}

/// [r36-trees] A clipped shrub's leaves (a planter's ball): cards over an
/// ellipsoid `rx` round and `ry` half-height standing on `y`
/// at `w`, over the dark core the caller draws.
pub fn shrub(g: &mut Geometry, w: Vec2, y: f32, rx: f32, ry: f32, leaf: [f32; 3]) {
    let marks = Marks::of(g);
    clipped_leaves(g, Vec3::new(w.x, y + ry * 0.5, w.y), rx, ry, leaf, seed_of(w));
    marks.finish(g, w, y, (ry * 2.0).max(1.0));
}

/// [r36-trees] A clipped hedge from `a` to `b` (world x/z, its foot at
/// `y`), `h` tall and `w` thick: leaf cards (the shrub cell) laid on its
/// top, sides and ends, over the dark core the caller draws (the one place
/// a hedge's leaves are made: the fences', the lots' and the planters').
pub fn hedge(g: &mut Geometry, a: Vec2, b: Vec2, y: f32, h: f32, w: f32, leaf: [f32; 3]) {
    let len = a.distance(b);
    if len < 0.3 || h < 0.1 || w < 0.05 {
        return;
    }
    let d = (b - a) / len;
    let along = Vec3::new(d.x, 0.0, d.y);
    let side = Vec3::new(-d.y, 0.0, d.x);
    let mid = (a + b) * 0.5;
    let c = Vec3::new(mid.x, y + h * 0.5, mid.y);
    let seed = seed_of(mid);
    let marks = Marks::of(g);
    let size = (h * 0.75).clamp(0.35, 0.75);
    // The faces' outward normals: the top, the two sides, the two ends.
    let out_of = |p: Vec3| {
        let q = p - c;
        let (x, s, up) = (q.dot(along) / (len * 0.5).max(0.05), q.dot(side) / (w * 0.5).max(0.05), q.y / (h * 0.5).max(0.05));
        if up >= s.abs() && up >= x.abs() { Vec3::Y } else if s.abs() >= x.abs() { side * s.signum() } else { along * x.signum() }
    };
    // (normal, along the face, up the face, the face's half sizes)
    let faces = [
        (Vec3::Y, along, side, len * 0.5, w * 0.5, h * 0.5),
        (side, along, Vec3::Y, len * 0.5, h * 0.5, w * 0.5),
        (-side, along, Vec3::Y, len * 0.5, h * 0.5, w * 0.5),
        (along, side, Vec3::Y, w * 0.5, h * 0.5, len * 0.5),
        (-along, side, Vec3::Y, w * 0.5, h * 0.5, len * 0.5),
    ];
    for (fi, &(n, fa, fb, ea, eb, off)) in faces.iter().enumerate() {
        let centre = c + n * off;
        // [r36-trees] (resumed) The base mesh a few big cards over the dark
        // body (a hedge round a big lot was thousands of triangles in the
        // base, past the buildings' budgets), the near layer the dense
        // small ones. (fix pass, review r36-trees #8) Every card a hedge's
        // length needs is drawn: at most `BASE_CARDS` along it in the base,
        // the rest of the big ones in Mid; the near layer as long as the
        // hedge (a long hedge had sparse cards over its dark body).
        const BASE_CARDS: usize = 60;
        for (band, shift, sz, step) in [(Lod::Base, 0.0f32, size * 1.5, 2.6), (Lod::Near, 0.5, size, 0.95)] {
            // (The sides' and ends' cards near only: from further a hedge
            // reads by its top.)
            if band == Lod::Base && fi >= 1 {
                continue;
            }
            let (na, nb) = (((ea * 2.0) / (sz * step)).ceil().clamp(1.0, 2000.0) as usize, ((eb * 2.0) / (sz * step)).ceil().clamp(1.0, 6.0) as usize);
            let size = sz;
            for i in 0..na {
                // (Base cards evenly picked along the hedge; the rest Mid.)
                let b = if band != Lod::Base || na <= BASE_CARDS || i * BASE_CARDS / na != (i + 1) * BASE_CARDS / na { band } else { Lod::Mid };
                g.lod(b, |g| {
                    let m = g.part(Leaves);
                    for j in 0..nb {
                        let k = ((fi * 4096 + i * 8 + j) as u64) * 4 + (shift * 2.0) as u64;
                        let ta = ((i as f32 + 0.5 + shift * 0.5) / na as f32 - 0.5) * 2.0 * ea * 0.96;
                        let tb = ((j as f32 + 0.5 + shift * 0.5) / nb as f32 - 0.5) * 2.0 * eb * 0.96;
                        let q = centre + fa * ta + fb * tb + n * (0.03 + 0.07 * h01(seed, k));
                        let roll = h01(seed, k + 1) * TAU;
                        let reach = (fa * roll.cos() + fb * roll.sin() + n * (0.2 + 0.3 * h01(seed, k + 3))).normalize();
                        let across = n.cross(reach).normalize_or(fa);
                        let shade = if n == Vec3::Y { 1.0 } else { 0.86 } * (0.9 + 0.2 * h01(seed, k + 2));
                        // (Never under the hedge's foot: a card squashed
                        // flat there would lie on its neighbours.)
                        let mut foot = q - reach * size * 0.5;
                        let lowest = foot.y + (reach.y * size).min(0.0) - across.y.abs() * size * 0.5;
                        foot.y += (y + 0.03 - lowest).max(0.0);
                        card(m, foot, reach, across, size, size, LeafCell::Shrub, false, mul(leaf, shade), &|_| 1.0, 0.4, &out_of);
                    }
                });
            }
        }
    }
    // (Its top cards stand a little over the clipped top: not squashed flat.)
    marks.finish(g, mid, y, (h + 0.5).max(1.5));
}

/// How far up a spruce or fir its lowest boughs are, and how far apart its
/// whorls of boughs, metres. A spruce puts out one whorl a year: a young one's
/// stand a forearm apart, an old one's a little over a metre (the shoots of a
/// year grow longer up to middle age, and the oldest whorls shed).
fn whorl_gap(h: f32) -> (f32, f32) {
    (h * (0.05 + 0.005 * h.min(20.0)), (0.16 + 0.055 * h).min(1.25))
}

/// [r46-trees] A spruce or fir: whorls of boughs from low on the trunk to
/// the tip, each bough a needle card (the conifer cell, its trunk end at the
/// trunk) with a second one hanging from it, so a whorl reads from the side as
/// well as from above, and between the whorls short dark boughs that close
/// the middle. Nothing solid: until round 46 the middle was a six-sided cone
/// under a tier of boughs every three meters, and a tree in a planter was
/// mostly that cone. Of a whorl every other bough is in the base mesh, the
/// rest near detail.
fn conifer(g: &mut Geometry, w: Vec2, y: f32, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    // [sc-nature] The crown no wider than a spruce or fir grows: crown
    // width 0.25-0.5 x height (EUFORGEN; RHS), a radius of at most 0.25 x
    // the height.
    let canopy = canopy.min(h * 0.25);
    let seed = seed_of(w);
    let r = |k: u64| h01(seed, k);
    let trunk_top = Vec3::new(w.x, y + h * 0.92, w.y);
    let stem = trunk_radius(h) * 0.8;
    limb2(g.part(Bark), Vec3::new(w.x, y - 0.05, w.y), trunk_top, stem, stem * 0.15, 6, rgba(mul(bark, 0.9)), rgba(bark));
    let (low, gap) = whorl_gap(h);
    let base_y = y + low;
    let crown = (Vec3::new(w.x, (base_y + y + h) * 0.5, w.y), canopy, (y + h - base_y) * 0.5);
    let out_of = |p: Vec3| {
        let d = p - crown.0;
        Vec3::new(d.x, d.y * 0.35 + crown.2 * 0.25, d.z).normalize_or(Vec3::Y)
    };
    // [r42-look] The light down a spruce: dark at the trunk, light at the
    // branches' tips, the lower tiers in the upper ones' shade.
    let light = |p: Vec3| {
        let t = ((p.y - base_y) / (y + h - base_y).max(0.1)).clamp(0.0, 1.0);
        let out = Vec2::new(p.x - w.x, p.z - w.y).length() / (canopy * (1.0 - 0.8 * t)).max(0.15);
        1.26 * (0.34 + 0.66 * nd_sim::geom::smoothstep(0.1, 0.95, out)) * (0.66 + 0.34 * t)
    };
    // Its far crown.
    far_shell(g, &whorls(w, y, h, canopy * 0.72, seed), mul(leaf, SHELL_SHADE), LeafCell::Conifer, (crown.0, canopy, crown.2), &light);
    let whorls = (((h * 0.93 - low) / gap).round() as usize).max(4);
    for k in 0..whorls {
        let t = k as f32 / whorls as f32;
        let ks = 4000 + 64 * k as u64;
        // The crown's outline: full a little over its foot, a straight cone
        // from there up, no two whorls as wide.
        let full = canopy * (1.0 - 0.86 * t) * (0.8 + 0.2 * (t / 0.12).min(1.0)) * (0.9 + 0.2 * r(ks));
        let y0 = base_y + (h * 0.93 - low) * t;
        let nb = 6 + (full > 1.6) as usize + (full > 3.0) as usize;
        let rot = k as f32 * 2.4 + r(ks + 1);
        for b in 0..nb {
            let kb = ks + 2 + 6 * b as u64;
            let a = rot + (b as f32 + 0.35 * (r(kb) - 0.5)) * TAU / nb as f32;
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            // Low boughs hang, the ones near the tip reach up.
            let droop = -0.42 + 0.75 * t * t + 0.16 * (r(kb + 1) - 0.5);
            let reach = (dir + Vec3::Y * droop).normalize();
            let len = full * (0.94 + 0.2 * r(kb + 2));
            let foot = Vec3::new(w.x, y0 + 0.25 * gap * (r(kb + 3) - 0.5), w.y) - dir * 0.04 * len;
            let flat = Vec3::Y.cross(dir).normalize();
            let col = mul(leaf, 0.9 + 0.2 * r(kb + 4));
            let wide = len * 0.95;
            let roll = 0.4 * (r(kb + 5) - 0.5);
            let across = |roll: f32| (flat * roll.cos() + reach.cross(flat) * roll.sin()).normalize();
            let band = if b % 2 == 0 { Lod::Base } else { Lod::Near };
            g.lod(band, |g| card(g.part(Leaves), foot, reach, across(roll), len, wide, LeafCell::Conifer, true, col, &light, 0.55, &out_of));
            // The twigs hanging from it: a second card on edge.
            let hang = if b % 2 == 0 { 1.25 } else { -1.25 } + 0.3 * (r(kb + 3) - 0.5);
            g.lod(Lod::Near, |g| card(g.part(Leaves), foot - Vec3::Y * 0.12 * gap, reach, across(hang), len * 0.92, wide * 0.8, LeafCell::Conifer, true, mul(col, 0.92), &light, 0.55, &out_of));
        }
        // The dark middle: short boughs hung round the stem from this whorl
        // to the next, their needles facing out.
        for b in 0..3 {
            let a = rot + 0.5 + b as f32 * TAU / 3.0;
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            let flat = Vec3::Y.cross(dir).normalize();
            let lean = if (k + b) % 2 == 0 { 0.5 } else { -0.5 };
            let reach = (flat * lean + Vec3::Y).normalize();
            let len = (gap * 1.5).clamp(full * 0.7, full * 1.7);
            let mid = Vec3::new(w.x, y0 + 0.5 * gap, w.y) + dir * (stem + 0.1 * full);
            g.lod(if b == 0 { Lod::Base } else { Lod::Near }, |g| card(g.part(Leaves), mid - reach * len * 0.5, reach, dir.cross(reach), len, len, LeafCell::Conifer, true, mul(leaf, 0.8), &light, 0.55, &out_of));
        }
    }
    // The tip: crossed cards standing up from the last whorl.
    let spire = (gap * 1.7).max(h * 0.09);
    for i in 0..3 {
        let a = (i as f32 / 3.0 + r(800)) * TAU * 0.5;
        let across = Vec3::new(a.cos(), 0.0, a.sin());
        let foot = Vec3::new(w.x, y + h - spire, w.y);
        let band = if i == 0 { Lod::Base } else { Lod::Near };
        g.lod(band, |g| card(g.part(Leaves), foot, Vec3::Y, across, spire, spire * 0.75, LeafCell::Conifer, true, mul(leaf, 1.05), &|_| 1.0, 0.4, &out_of));
    }
}

/// A tapered limb between two points: rings of `sides` at `a` (radius
/// `r0`) and `b` (`r1`), no caps (its foot is in the ground or the trunk,
/// its tip in the crown or thin enough not to show).
#[allow(clippy::too_many_arguments)]
fn limb(m: &mut MeshData, a: Vec3, b: Vec3, r0: f32, r1: f32, sides: usize, color: [f32; 4]) {
    limb2(m, a, b, r0, r1, sides, color, color);
}

/// [`limb`] coloured `ca` at its foot and `cb` at its tip. [r36-trees] UVs
/// in metres for the bark: round the limb (the seam doubled, so the bark
/// does not smear across it) and up it from the foot's height (a trunk in
/// two lengths runs on).
#[allow(clippy::too_many_arguments)]
fn limb2(m: &mut MeshData, a: Vec3, b: Vec3, r0: f32, r1: f32, sides: usize, ca: [f32; 4], cb: [f32; 4]) {
    let d = (b - a).normalize_or(Vec3::Y);
    let p1 = if d.y.abs() < 0.9 { d.cross(Vec3::Y).normalize() } else { d.cross(Vec3::X).normalize() };
    let p2 = d.cross(p1);
    let len = (b - a).length();
    let girth = TAU * (r0 + r1) * 0.5;
    let base = m.positions.len() as u32;
    for (c, r, col, v) in [(a, r0, ca, a.y), (b, r1, cb, a.y + len)] {
        for i in 0..=sides {
            let t = i as f32 / sides as f32 * TAU;
            let radial = p1 * t.cos() + p2 * t.sin();
            m.positions.push((c + radial * r).to_array());
            m.normals.push(radial.to_array());
            m.colors.push(col);
            m.uvs.push([i as f32 / sides as f32 * girth.max(0.3), v]);
            let tan = d.cross(radial).normalize_or(p1);
            m.tangents.push([tan.x, tan.y, tan.z, 1.0]);
        }
    }
    let n = sides as u32 + 1;
    for i in 0..sides as u32 {
        let (a0, a1, b0, b1) = (base + i, base + i + 1, base + n + i, base + n + i + 1);
        // Wound to face out (the ring turns from p1 to p2 about d).
        let (pa, pb, pc) = (Vec3::from(m.positions[a0 as usize]), Vec3::from(m.positions[a1 as usize]), Vec3::from(m.positions[b1 as usize]));
        let out = Vec3::from(m.normals[a0 as usize]) + Vec3::from(m.normals[a1 as usize]);
        if (pb - pa).cross(pc - pa).dot(out) >= 0.0 {
            m.indices.extend_from_slice(&[a0, a1, b1, a0, b1, b0]);
        } else {
            m.indices.extend_from_slice(&[a0, b1, a1, a0, b0, b1]);
        }
    }
}

/// How a lobed species grows.
struct Form {
    /// [r34-trees] (fix pass 2) The live crown ratio of an open-grown tree:
    /// the crown's depth over the tree's height (grown broadleaves 0.5-0.7,
    /// oaks the deepest, pines 0.3-0.4, a flat acacia ~0.3; US Forest
    /// Service FIA crown-ratio field guide, Burns & Honkala 1990). The
    /// crown's base stands at about (1 - ratio) x the height: a broadleaf's
    /// at 0.35-0.5 x, not on a bare pole.
    ratio: f32,
    /// The widest crown, as a share of the height.
    wide: f32,
    /// Lobes round the main mass: in the base mesh, and near detail.
    lobes: (usize, usize),
    /// How far out the lobes sit (share of the crown's radius).
    spread: f32,
    /// Where the trunk forks: a share of the way from the foot to the
    /// crown's underside (1 at the crown).
    fork: f32,
    /// Main limbs from the fork.
    limbs: usize,
    /// Trunk thickness over [`trunk_radius`].
    trunk: f32,
}

fn form_of(sp: Species) -> Form {
    let f = |ratio, wide, lobes, spread, fork, limbs, trunk| Form { ratio, wide, lobes, spread, fork, limbs, trunk };
    match sp {
        Species::Oak => f(0.64, 0.75, (4, 3), 0.58, 0.38, 5, 1.35),
        Species::Plane => f(0.58, 0.6, (3, 2), 0.52, 0.6, 4, 1.15),
        Species::Birch => f(0.58, 0.4, (2, 2), 0.42, 0.75, 3, 0.8),
        Species::Fig => f(0.6, 0.7, (4, 3), 0.56, 0.45, 5, 1.45),
        Species::Banyan => f(0.5, 0.85, (4, 3), 0.58, 0.6, 5, 1.6),
        Species::Pine => f(0.36, 0.45, (3, 2), 0.52, 0.92, 3, 1.05),
        Species::Acacia => f(0.32, 0.9, (3, 2), 0.56, 0.4, 3, 0.9),
        _ => f(0.58, 0.6, (3, 2), 0.52, 0.5, 4, 1.05),
    }
}

/// The crown's top and bottom over its centre, in half-heights (the main
/// lobe and the lobes round it: see [`lobed`]).
const CROWN_TOP: f32 = 0.9;
const CROWN_LOW: f32 = 0.92;
/// How far the lumps of a crown reach past its radius (the lobes reach
/// 1.1 x the crown's own radius, 0.92 x the `canopy` asked).
pub const CROWN_REACH: f32 = 1.02;
/// The lobes' reach over the crown's own radius.
const LOBE_REACH: f32 = 1.1;

/// (crown radius, crown half-height) of a lobed tree.
///
/// [r34-trees] (fix pass 2) The crown's depth comes from the species' live
/// crown ratio ([`Form::ratio`]), not from its radius: a forest tree with
/// a narrow crown still carries it from about 0.4 x its height up (a
/// narrow tall crown, as a fastigiate or forest-grown tree has), never a
/// small ball on a tall bare pole. Its radius is the `canopy` asked, up to
/// the species' widest.
fn crown_of(sp: Species, h: f32, canopy: f32, base_min: f32) -> (f32, f32) {
    let fm = form_of(sp);
    let h = h.max(1.0);
    let rx = canopy.clamp(0.3, h * fm.wide) * 0.92;
    let ry = (fm.ratio * h / (CROWN_TOP + CROWN_LOW)).min(rx * 2.2).max(rx * 0.3);
    // A lifted crown is shallower (its lower limbs cut off).
    let ry = if base_min > 0.0 { ry.min(((h - base_min) / (CROWN_TOP + CROWN_LOW)).max(0.3)) } else { ry };
    (rx, ry)
}

/// [r34-trees] (fix pass 2) The lowest point of a lobed tree's crown over
/// its foot (unpruned), for a tree `h` tall with crown radius `canopy`.
pub fn crown_base(sp: Species, h: f32, canopy: f32) -> f32 {
    let (_, ry) = crown_of(sp, h, canopy, 0.0);
    h.max(1.0) - ry * (CROWN_TOP + CROWN_LOW)
}

/// [sc-nature] The lowest point of a round (broadleaf) tree's crown over
/// its foot, for a tree `h` tall with crown radius `canopy`.
pub fn round_crown_base(h: f32, canopy: f32) -> f32 {
    let (_, ry) = crown_of(Species::Broadleaf, h, canopy, 0.0);
    h.max(1.0) - ry * (CROWN_TOP + CROWN_LOW)
}

/// [sc-nature] A tree pruned the way street trees are (BS 3998:2010 crown
/// lifting and building clearance): its crown centre moved `shift` off the
/// trunk (cut back on the building side, grown out over the road) and its
/// crown's lowest point at least `base_min` over its foot (5.2 m over a
/// carriageway, National Highways; 2.4 m over a footway). A `base_min` of
/// 0 is the open-grown tree. Lobed species only (others are drawn whole).
#[allow(clippy::too_many_arguments)]
pub fn pruned(g: &mut Geometry, w: Vec2, y: f32, sp: Species, h: f32, canopy: f32, shift: Vec2, base_min: f32, bark: [f32; 3], leaf: [f32; 3]) {
    if sp.is_lobed() {
        let marks = Marks::of(g);
        lobed(g, w, y, sp, h, canopy, shift, base_min, bark, leaf_tint(sp, leaf));
        marks.finish(g, w, y, h);
    } else {
        tree(g, w, y, sp, h, canopy, bark, leaf);
    }
}

/// [r34-trees] A broadleaf (or pine, or acacia) of `sp`'s build: a tapering
/// trunk from a flared foot to its fork, main limbs up into a clump of
/// lobes (a main mass and lobes round it, more of them near). `h` the whole
/// height, `canopy` the crown's radius (its lumps reach [`CROWN_REACH`] x),
/// `shift` and `base_min` as [`pruned`]. [r36-trees] The lobes are filled
/// with leaf cards ([`crown_cards`]): the big inner cards of the main mass
/// and the first side lobes in the base mesh (what a far view draws), the
/// outer ones and the other lobes near; the main limbs near (320 m), the
/// twigs, buttresses, the flared foot and the banyan's other roots close
/// (140 m).
#[allow(clippy::too_many_arguments)]
fn lobed(g: &mut Geometry, w: Vec2, y: f32, sp: Species, h: f32, canopy: f32, shift: Vec2, base_min: f32, bark: [f32; 3], leaf: [f32; 3]) {
    let fm = form_of(sp);
    let seed = seed_of(w);
    let r = |k: u64| h01(seed, k);
    let h = h.max(1.0);
    let (rx, ry) = crown_of(sp, h, canopy, base_min);
    // A lean: up to 4 % of the height off plumb (birches and pines more).
    let lean_k = if matches!(sp, Species::Birch | Species::Pine) { 0.07 } else { 0.035 };
    // (A pruned street tree stands plumb: its clearances are measured.)
    let pruned = base_min > 0.0 || shift != Vec2::ZERO;
    let lean = if pruned { Vec2::ZERO } else { Vec2::from_angle(r(1) * TAU) * (h * lean_k).min(canopy * lean_k * 1.7) * r(2) };
    let cy = y + h - ry * CROWN_TOP;
    let c = w + lean + shift;
    let crown = (Vec3::new(c.x, cy, c.y), rx, ry);
    // The trunk: flared at the foot, tapering to the fork.
    let underside = cy - ry * 0.6;
    // (A pruned tree's limbs start over the headroom it keeps.)
    let fork_y = (y + (underside - y) * fm.fork).max(y + h * 0.18).max((y + base_min).min(underside));
    let t = (fork_y - y) / (cy - y).max(0.1);
    let fork = Vec3::new(w.x + (lean.x + shift.x * 0.4) * t, fork_y, w.y + (lean.y + shift.y * 0.4) * t);
    let r0 = trunk_radius(h) * fm.trunk;
    let foot = Vec3::new(w.x, y - 0.05, w.y);
    let (b_lo, b_hi) = bark_tones(sp, bark);
    // The trunk in the base mesh from the foot to the fork; its flared foot
    // near detail.
    let knee = foot.lerp(fork, 0.12_f32.min(0.8 / (fork_y - y).max(0.8)));
    if sp == Species::Birch || sp == Species::Plane {
        // Banded or mottled: the trunk in two lengths of two tones.
        let mid = foot.lerp(fork, 0.5);
        limb2(g.part(Bark), foot, mid, r0, r0 * 0.8, 6, rgba(b_lo), rgba(b_hi));
        limb2(g.part(Bark), mid, fork, r0 * 0.8, r0 * 0.62, 6, rgba(b_lo), rgba(b_hi));
    } else {
        limb2(g.part(Bark), foot, fork, r0, r0 * 0.62, 6, rgba(b_lo), rgba(b_hi));
    }
    g.lod(Lod::Close, |g| limb2(g.part(Bark), foot, knee, r0 * 1.3, r0 * 1.02, 6, rgba(mul(b_lo, 0.85)), rgba(b_lo)));
    // The lobes: the main mass, then the ones round it.
    // The lobes round the main mass are in the base mesh, so the crown's
    // outline is a clump from any distance; a small crown is one mass.
    let (n_base, n_near) = fm.lobes;
    // [r36-trees] (r34 follow-up (e): street trees read as one clump) A
    // crown of 2.4 m and more takes every side lobe (was 3.2 m: a pruned
    // street crown was one or two lumps).
    let n_base = if rx < 1.2 { 0 } else if rx < 2.4 { n_base.min(1) } else { n_base };
    let turn = r(6) * TAU;
    let tint = 0.94 + 0.12 * r(7);
    // (centre, radius, half-height, detail band)
    let main = match n_base {
        0 => (rx * 0.88, ry * 0.92, 0.0),
        1 => (rx * 0.74, ry * 0.85, 0.0),
        _ => (rx * 0.6, ry * 0.68, ry * 0.12),
    };
    let mut lobes: Vec<(Vec3, f32, f32, Lod)> = vec![(Vec3::new(c.x, cy + main.2, c.y), main.0, main.1, Lod::Base)];
    for k in 0..n_base {
        let a = turn + (k as f32 + 0.3 * (r(20 + k as u64) - 0.5)) * TAU / n_base as f32;
        // [r34-trees] (fix pass 2) Side lobes as big as the main mass's
        // shoulders, standing out past it, so the crown's outline is a
        // clump of heads.
        let (lrx, lry) = (rx * (0.46 + 0.14 * r(25 + k as u64)), ry * (0.5 + 0.12 * r(35 + k as u64)));
        let off = (fm.spread * (0.95 + 0.3 * r(30 + k as u64))).min(LOBE_REACH - lrx / rx);
        // (Spread up and down the crown, so a deep crown is a clump all
        // the way down; inside the crown's depth.)
        let (lo, hi) = (-CROWN_LOW * ry + lry * 0.97, 0.85 * ry - lry * 0.97);
        let dy = lo + (hi - lo).max(0.0) * ((k as f32 + r(40 + k as u64)) / n_base as f32);
        lobes.push((Vec3::new(c.x + a.cos() * rx * off, cy + dy, c.y + a.sin() * rx * off), lrx, lry, if k < 2 { Lod::Base } else { Lod::Mid }));
    }
    for k in 0..n_near {
        let a = turn + (k as f32 + 0.5) * TAU / n_near as f32 + 0.4 * r(50 + k as u64);
        let off = (fm.spread + 0.1).min(LOBE_REACH - 0.38);
        let dy = ry * (-0.3 + 0.7 * r(60 + k as u64));
        // [r36-trees] (fix 2) In the near band (320 m), not close (140 m):
        // the close band fades out at 112-140 m, right in the city view,
        // and a crown's small lobes dissolving there left it a ghost. The
        // crown's card count is shared over its lobes, so this draws no
        // more cards, only further.
        lobes.push((Vec3::new(c.x + a.cos() * rx * off, cy + dy, c.y + a.sin() * rx * off), rx * 0.35, ry * 0.38, Lod::Near));
    }
    // Main limbs from the fork into the lobes round the main mass, twigs
    // close.
    let col_b = rgba(b_hi);
    // [r34-trees] (fix pass 2) The leader on up from the fork into the
    // main mass (near), so the limbs fork off a stem, not off a stump.
    if fork.y < cy - 0.5 {
        let top = Vec3::new(c.x, cy, c.y);
        g.lod(Lod::Near, |g| limb(g.part(Bark), fork, top, r0 * 0.6, r0 * 0.22, 5, col_b));
    }
    for k in 0..fm.limbs {
        let target = if k < n_base { lobes[1 + k].0 } else { let a = turn + k as f32 * 2.4; Vec3::new(c.x + a.cos() * rx * 0.3, cy + ry * 0.2, c.y + a.sin() * rx * 0.3) };
        // (Lobes are pushed in order: base, then near.)
        let tip = fork.lerp(target, 0.85) - Vec3::Y * ry * 0.15;
        let rl = r0 * 0.7 * (0.85 - 0.1 * k as f32).max(0.45);
        g.lod(Lod::Near, |g| limb(g.part(Bark), fork, tip, rl, rl * 0.35, 5, col_b));
        g.lod(Lod::Close, |g| {
            for j in 0..2 {
                let mid = fork.lerp(tip, 0.55 + 0.25 * j as f32);
                let a = r(70 + (k * 2 + j) as u64) * TAU;
                let to = mid + Vec3::new(a.cos() * rx * 0.35, ry * 0.25, a.sin() * rx * 0.35);
                limb(g.part(Bark), mid, to, rl * 0.4, 0.02, 3, col_b);
            }
        });
    }
    if sp == Species::Banyan {
        // Aerial roots from the crown's underside to the ground, a few
        // thickened into stems (the banyan's walk-through grove).
        let n = 4 + (r(80) * 3.0) as usize;
        for k in 0..n {
            let a = turn + k as f32 * TAU / n as f32 + 0.5 * r(81 + k as u64);
            let d = rx * (0.45 + 0.35 * r(90 + k as u64));
            let p = Vec3::new(c.x + a.cos() * d, cy - ry * 0.5, c.y + a.sin() * d);
            let rr = r0 * (0.18 + 0.25 * r(100 + k as u64));
            let col = rgba(mul(b_lo, 0.9));
            let draw = |g: &mut Geometry| limb(g.part(Bark), Vec3::new(p.x, y - 0.05, p.z), p, rr, rr * 0.5, 4, col);
            g.lod(if k < 3 { Lod::Near } else { Lod::Close }, draw);
        }
    }
    if matches!(sp, Species::Fig | Species::Banyan | Species::Oak) {
        // Buttress roots flaring from the foot (near).
        g.lod(Lod::Close, |g| {
            for k in 0..4 {
                let a = turn + k as f32 * TAU / 4.0 + 0.3;
                let out = Vec3::new(a.cos(), 0.0, a.sin()) * r0 * 2.6;
                let up = Vec3::Y * r0 * 2.2;
                g.part(Bark).tri_facing(foot + out, foot + up + out * 0.15, foot - out * 0.1, Vec3::new(-a.sin(), 0.0, a.cos()), rgba(mul(b_lo, 0.8)));
                g.part(Bark).tri_facing(foot + out, foot + up + out * 0.15, foot - out * 0.1, Vec3::new(a.sin(), 0.0, -a.cos()), rgba(mul(b_lo, 0.8)));
            }
        });
    }
    // The leaves: every lobe filled with cards.
    let lobes: Vec<Lobe> = lobes.iter().enumerate().map(|(k, &(lc, lrx, lry, band))| Lobe { c: lc, rx: lrx, ry: lry, band, shade: tint * (0.93 + 0.14 * r(110 + k as u64)) }).collect();
    let sizes = if sp == Species::Acacia { Sizes { inner: (0.3 * rx).clamp(0.8, 2.0), outer: (0.22 * rx).clamp(0.6, 1.3), ..Sizes::tree(rx) } } else { Sizes::tree(rx) };
    // The cards keep over a pruned crown's headroom and under the top.
    let span = (if base_min > 0.0 { y + base_min } else { y + 0.3 }, y + h + 0.2);
    crown_cards(g, &lobes, crown, LeafCell::of(sp), leaf, seed, sizes, span);
}

/// (lower trunk, upper trunk and limbs) bark of a species: a pine's upper
/// trunk red-brown, a plane's mottle cream over grey-green, a birch white
/// banded dark.
fn bark_tones(sp: Species, bark: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    match sp {
        Species::Birch => (mul(BIRCH_BARK, 0.55), BIRCH_BARK),
        Species::Plane => (mix(bark, [0.42, 0.42, 0.34], 0.6), mix(bark, [0.66, 0.62, 0.5], 0.6)),
        Species::Pine => (mul(bark, 0.85), mix(bark, [0.52, 0.3, 0.18], 0.6)),
        _ => {
            // [r36-trees] Greyed: the photo bark carries its own browns
            // (the palette's bark on it read orange).
            let grey = |c: [f32; 3]| mix(c, [0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; 3], 0.55);
            (grey(mul(bark, 0.9)), grey(bark))
        }
    }
}

/// [sc-nature] The length of a palm's fronds for its height: coconut fronds
/// are 4-6 m long on a grown palm (Chan & Elevitch 2006), shorter on a young
/// one. They reach 1.04 x this at most ([`PALM_REACH`]).
pub fn palm_fronds(h: f32) -> f32 {
    (0.24 * h).clamp(2.2, 5.5)
}

/// How far a palm's longest frond reaches against [`palm_fronds`].
const PALM_REACH: f32 = 1.04;

/// The share of a palm's crown radius its fronds take; the rest is left for
/// the trunk's lean.
const PALM_FROND_SHARE: f32 = 0.8;

/// [r39-hunt] (BH-9) The crown radius a palm `h` tall needs for its full
/// fronds and its lean: what a caller with room for one asks for.
pub fn palm_crown(h: f32) -> f32 {
    palm_fronds(h) / PALM_FROND_SHARE
}

/// [r34-trees] A palm: a trunk curving up from its lean in three tapering
/// lengths (ring scars darker), a crown of arched fronds, a skirt of dead
/// brown fronds hanging under them (near). Fronds and lean keep inside
/// `canopy` (0: as far as they grow). `lean` is the head's offset from the
/// foot where the caller sets it; by default its own.
#[allow(clippy::too_many_arguments)]
fn palm(g: &mut Geometry, w: Vec2, y: f32, h: f32, canopy: f32, lean: Option<Vec2>, bark: [f32; 3], leaf: [f32; 3]) {
    let seed = seed_of(w);
    let r = |k: u64| h01(seed, k);
    // [r39-hunt] (BH-9) The fronds first, the lean in what is left: a palm
    // in a small spot spent a third of it leaning and had stubs for fronds.
    let grown = palm_fronds(h);
    let len = if canopy > 0.3 { grown.min((canopy * PALM_FROND_SHARE).max(0.5)) } else { grown };
    let lean = lean.unwrap_or_else(|| {
        let own = h * (0.04 + 0.08 * r(2));
        Vec2::from_angle(r(1) * TAU) * if canopy > 0.3 { own.min((canopy - len * PALM_REACH).max(0.0)) } else { own }
    });
    // A young palm's trunk and head are as stout as it is tall (a grown
    // trunk 2.6 m high read as a cut stump).
    let stout = (h / 7.0).clamp(0.35, 1.0);
    let at = |t: f32| -> Vec3 {
        // A bow: leaning out at the foot, straightening up top.
        let off = lean * (2.0 * t - t * t);
        Vec3::new(w.x + off.x, y + h * t, w.y + off.y)
    };
    let n = 3;
    for k in 0..n {
        let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
        let (r0, r1) = ((0.34 - 0.1 * t0) * stout, (0.34 - 0.1 * t1) * stout);
        let (ca, cb) = (rgba(mul(bark, 0.82)), rgba(bark));
        limb2(g.part(Bark), at(t0), at(t1), if k == 0 { r0 * 1.2 } else { r0 }, r1, if k == 0 { 6 } else { 5 }, ca, cb);
    }
    let top = at(1.0);
    // [r19-photo] Fronds as arched, drooping blades: ten in the outer ring,
    // [r46-trees] seven rising between them and four young ones standing up
    // out of the middle (a palm opens its fronds there; without them the flat
    // cut end of the trunk showed from above). Five in the base mesh, the
    // rest near.
    for (ring, n, long, rise, droop) in [(0u64, 10, 1.0f32, 0.28f32, 0.62f32), (1, 7, 0.9, 0.85, 0.74), (2, 4, 0.55, 2.1, 0.9)] {
        for k in 0..n {
            let kr = 40 * ring + k as u64;
            let a = (k as f32 + 0.37 * ring as f32) / n as f32 * TAU + r(3) * TAU + 0.2 * (r(40 + kr) - 0.5);
            let col = mul(leaf, 0.86 + 0.06 * (k % 3) as f32 + 0.08 * ring as f32);
            let (l, droop) = (len * long * (0.9 + 0.14 * r(10 + kr)), droop - 0.1 * r(30 + kr));
            g.lod(if ring > 0 || k % 2 == 1 { Lod::Near } else { Lod::Base }, |g| frond(g, top, a, l, rise, droop, col));
        }
    }
    // The head the fronds grow from, rounded off, green at the top.
    let (hx, hy) = (Vec2::new(top.x, top.z), top.y);
    let head = |t: f32, r: f32| -> Vec<Vec3> { (0..6).map(|i| { let a = i as f32 * TAU / 6.0; Vec3::new(hx.x + a.cos() * r * stout, hy + t * stout, hx.y + a.sin() * r * stout) }).collect() };
    g.part(Bark).strip(&[head(-0.5, 0.36), head(-0.1, 0.42), head(0.22, 0.26), head(0.42, 0.06)], rgba(mix(mul(bark, 0.7), mul(leaf, 0.8), 0.35)));
    g.lod(Lod::Close, |g| {
        let dead = mix(bark, [0.45, 0.36, 0.2], 0.6);
        for k in 0..5 {
            let a = k as f32 / 5.0 * TAU + r(4) * TAU;
            frond(g, top - Vec3::Y * 0.4 * stout, a, (len * 0.7).min(0.2 * h), 0.28, 2.2, dead);
        }
    });
}

/// [r34-trees] A Joshua-tree yucca: a stout shaggy trunk to about 45 % of
/// its height, forking into two to four arms that bend up, each tipped
/// with a spiky tuft. Mojave Joshua trees stand 5-12 m (US National Park
/// Service). [r36-trees] The tufts are blade cards (the frond cell) in a
/// star.
#[allow(clippy::too_many_arguments)]
fn yucca(g: &mut Geometry, w: Vec2, y: f32, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    let seed = seed_of(w);
    let r = |k: u64| h01(seed, k);
    let shag = mix(bark, [0.4, 0.36, 0.26], 0.5);
    let r0 = (0.035 * h).clamp(0.18, 0.5);
    let fork = Vec3::new(w.x, y + h * (0.38 + 0.12 * r(1)), w.y);
    limb(g.part(Bark), Vec3::new(w.x, y - 0.1, w.y), fork, r0 * 1.2, r0, 6, rgba(shag));
    let arms = 2 + (r(2) * 2.99) as usize;
    let reach = canopy.clamp(1.0, h * 0.4);
    for k in 0..arms {
        let a = r(3) * TAU + k as f32 * TAU / arms as f32 + 0.4 * r(10 + k as u64);
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let elbow = fork + d * reach * 0.6 + Vec3::Y * (h * 0.15);
        let tip = elbow + d * reach * 0.3 + Vec3::Y * (h - (elbow.y - y)) * (0.55 + 0.35 * r(20 + k as u64));
        limb(g.part(Bark), fork, elbow, r0 * 0.75, r0 * 0.6, 5, rgba(shag));
        limb(g.part(Bark), elbow, tip, r0 * 0.6, r0 * 0.5, 5, rgba(shag));
        // The tuft: a round head of blades standing out of the tip every way,
        // [r46-trees] dead ones hung down the arm under it (three thin blades
        // on a bare pole before).
        let s = (0.13 * h).clamp(0.6, 1.1);
        let out_of = |p: Vec3| (p - tip).normalize_or(Vec3::Y);
        for j in 0..16u64 {
            let b = r(30 + k as u64) * TAU + j as f32 * 2.399_963;
            let up = 1.0 - 1.35 * (j as f32 + 0.5) / 16.0;
            let out = (1.0 - up * up).max(0.0).sqrt();
            let reach = Vec3::new(b.cos() * out, up, b.sin() * out).normalize();
            let across = Quat::from_axis_angle(reach, 2.4 * j as f32) * reach.cross(if up.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
            let band = if j % 3 == 0 { Lod::Base } else { Lod::Near };
            g.lod(band, |g| card(g.part(Leaves), tip - reach * 0.1 * s, reach, across, s, s * 0.6, LeafCell::Frond, true, mul(leaf, 0.86 + 0.1 * (j % 3) as f32), &|_| 1.0, 0.3, &out_of));
        }
        g.lod(Lod::Close, |g| {
            for j in 0..6u64 {
                let b = r(50 + k as u64) * TAU + j as f32 * 2.399_963;
                let out = Vec3::new(b.cos(), 0.0, b.sin());
                let at = tip.lerp(elbow, 0.08 + 0.09 * j as f32) + out * r0 * 0.4;
                let reach = (out * 0.5 - Vec3::Y).normalize();
                card(g.part(Leaves), at, reach, reach.cross(out).normalize_or(Vec3::X), s * 0.7, s * 0.4, LeafCell::Frond, true, mix(shag, [0.45, 0.38, 0.22], 0.5), &|_| 0.8, 0.3, &out_of);
            }
        });
    }
}

/// [sc-nature] A tree trunk's radius at the foot for a tree `h` tall:
/// about 0.012 x height + 0.02 m (dbh against height of open-grown and
/// street trees, USDA Urban Tree Database, McPherson et al. 2016: 10 m ~
/// 0.28 m dbh, 25 m ~ 0.64 m).
pub fn trunk_radius(h: f32) -> f32 {
    (0.012 * h + 0.02).clamp(0.05, 0.45)
}

/// [r20-photo] Point the normals of vertices `from..` out of an ellipsoid
/// crown (centre, radius `rx` round, `ry` half-height), so a lumpy crown of
/// few rings shades round instead of in flat bands.
pub fn crown_normals(m: &mut crate::mesh::MeshData, from: usize, centre: Vec3, rx: f32, ry: f32) {
    let (ix, iy) = (1.0 / (rx * rx).max(1e-4), 1.0 / (ry * ry).max(1e-4));
    for i in from..m.positions.len() {
        let d = Vec3::from(m.positions[i]) - centre;
        let n = Vec3::new(d.x * ix, d.y * iy, d.z * ix).normalize_or(Vec3::Y);
        m.normals[i] = n.to_array();
    }
}

/// [r19-photo] One palm frond from `top`, heading `a` (radians), `len` long:
/// four stations along an arch that rises (`rise`: 0.28 an old frond, 2 a
/// young one standing up) and droops; `droop` how far the tip falls (0.62 a
/// live frond, 2 and more a dead one hanging down). [r36-trees] Each length of it two frond cards (the frond cell's
/// halves, its rib along the arch), folded down into a shallow V, the
/// leaflets along the cell's u from the crown out.
fn frond(g: &mut Geometry, top: Vec3, a: f32, len: f32, rise: f32, droop: f32, c: [f32; 3]) {
    let dir = Vec3::new(a.cos(), 0.0, a.sin());
    let side = Vec3::new(-a.sin(), 0.0, a.cos());
    let st: Vec<(Vec3, f32)> = (0..4)
        .map(|i| {
            let t = i as f32 / 3.0;
            let p = top + dir * (len * t) + Vec3::Y * (len * (rise * t - droop * t * t));
            (p, t)
        })
        .collect();
    let [u0, v0, u1, v1] = LeafCell::Frond.rect();
    let vm = (v0 + v1) * 0.5;
    let half = len * 0.24;
    let m = g.part(Leaves);
    for s in [1.0f32, -1.0] {
        // [r46-trees] Cut to the frond's outline: the arch's stations and
        // those where the outline turns.
        let mut ts: Vec<f32> = st.iter().map(|s| s.1).chain(crate::leaf_outline::turns(LeafCell::Frond, s > 0.0)).collect();
        ts.sort_by(f32::total_cmp);
        ts.dedup_by(|a, b| *a - *b < 0.02);
        let at = |t: f32| {
            let i = ((t * 3.0) as usize).min(2);
            let p = st[i].0.lerp(st[i + 1].0, t * 3.0 - i as f32);
            let w = crate::leaf_outline::half_width(LeafCell::Frond, t, s > 0.0);
            (p, p + (side * s + Vec3::Y * -0.35) * (half * w), vm + s * 0.5 * (v1 - v0) * w)
        };
        for k in 1..ts.len() {
            let (t0, t1) = (ts[k - 1], ts[k]);
            let ((p0, e0, w0), (p1, e1, w1)) = (at(t0), at(t1));
            let along = (p1 - p0).normalize_or(dir);
            let n = (side * s).cross(along).normalize_or(Vec3::Y) * s;
            let n = if n.y < 0.0 { -n } else { n };
            let n = (n + Vec3::Y * 0.4).normalize();
            let base = m.positions.len() as u32;
            // [r42-look] Dark in the crown's heart, light toward the tips.
            let lit = |t: f32| 0.5 + 0.62 * nd_sim::geom::smoothstep(0.0, 0.55, t);
            for (p, uv, k) in [(p0, [u0 + (u1 - u0) * t0, vm], lit(t0)), (p1, [u0 + (u1 - u0) * t1, vm], lit(t1)), (e1, [u0 + (u1 - u0) * t1, w1], lit(t1)), (e0, [u0 + (u1 - u0) * t0, w0], lit(t0))] {
                m.positions.push(p.to_array());
                m.normals.push(n.to_array());
                m.colors.push(rgba(mul(c, k)));
                m.uvs.push(uv);
                m.tangents.push([along.x, along.y, along.z, 1.0]);
            }
            let (q0, q1, q2) = (p0, p1, e1);
            if (q1 - q0).cross(q2 - q0).dot(n) >= 0.0 {
                m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            } else {
                m.indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
            }
        }
    }
}

/// A small tree in a square timber tub standing at `y` (a balcony's or a
/// terrace's): the tub turned `yaw` (radians, as `MeshData::boxed`).
/// [r36-trees] Its clipped crown is leaf cards over a dark core.
#[allow(clippy::too_many_arguments)]
pub fn tub_tree(g: &mut Geometry, w: Vec2, y: f32, yaw: f32, tub: [f32; 3], bark: [f32; 3], leaf: [f32; 3]) {
    g.part(Wood).boxed(Vec3::new(w.x, y + 0.275, w.y), Vec3::new(0.7, 0.55, 0.7), yaw, rgba(tub));
    let marks = Marks::of(g);
    limb(g.part(Bark), Vec3::new(w.x, y + 0.6, w.y), Vec3::new(w.x, y + 1.3, w.y), 0.07, 0.05, 5, rgba(bark));
    clipped(g, Vec3::new(w.x, y + 1.6, w.y), 0.55, 0.5, leaf, seed_of(w));
    marks.finish(g, w, y, 2.1);
}


// ── far silhouettes ─────────────────────────────────────────────────────────

/// A double cone: apex at `y0`, a ring of `sides` at `ym` of radius `r`,
/// apex at `y1`. The far trees' crown: 2 x `sides` triangles.
#[allow(clippy::too_many_arguments)]
fn spindle(m: &mut MeshData, p: Vec2, r: f32, y0: f32, ym: f32, y1: f32, sides: usize, rot: f32, color: [f32; 4]) {
    let lo = Vec3::new(p.x, y0, p.y);
    let hi = Vec3::new(p.x, y1, p.y);
    let mid = Vec3::new(p.x, ym, p.y);
    let ring: Vec<Vec3> = (0..sides)
        .map(|i| {
            let a = rot + i as f32 * TAU / sides as f32;
            Vec3::new(p.x + a.cos() * r, ym, p.y + a.sin() * r)
        })
        .collect();
    for i in 0..sides {
        let (a, b) = (ring[i], ring[(i + 1) % sides]);
        let out = (a + b) * 0.5 - mid;
        m.tri_facing(a, b, hi, out + Vec3::Y * r, color);
        m.tri_facing(a, b, lo, out - Vec3::Y * r, color);
    }
}

/// The heads of a far crown: the main one off its middle, and two lower ones
/// at its shoulders, inside the crown's own reach. Each with its sides and
/// the heights of its rings.
fn far_heads((c, rx, ry): (Vec3, f32, f32), seed: u64) -> [(Lobe, usize, &'static [f32]); 3] {
    let r = |k: u64| h01(seed, 500 + k);
    let low = c.y - ry * (CROWN_LOW - CROWN_TOP) * 0.5;
    let deep = ry * (CROWN_LOW + CROWN_TOP) * 0.5;
    let turn = r(0) * TAU;
    let at = |a: f32, off: f32, y: f32| Vec3::new(c.x + a.cos() * rx * off, y, c.z + a.sin() * rx * off);
    let (s1, s2) = (0.56 + 0.12 * r(1), 0.46 + 0.14 * r(2));
    [
        (Lobe { c: at(turn + 3.1, 0.18, low + deep * 0.10), rx: rx * 0.78, ry: deep * 0.90, band: Lod::Base, shade: 1.0 + 0.10 * (r(3) - 0.5) }, 5, &SHELL_RINGS),
        (Lobe { c: at(turn, 1.0 - s1, low - deep * (0.12 + 0.16 * r(4))), rx: rx * s1, ry: deep * 0.60, band: Lod::Base, shade: 0.88 + 0.16 * r(5) }, 5, &HEAD_RINGS),
        (Lobe { c: at(turn + 1.9 + r(6), 1.0 - s2, low + deep * (0.22 * r(7) - 0.20)), rx: rx * s2, ry: deep * 0.52, band: Lod::Base, shade: 0.94 + 0.18 * r(8) }, 5, &HEAD_RINGS),
    ]
}

/// The rings of a far crown's smaller heads.
const HEAD_RINGS: [f32; 3] = [-0.8, 0.1, 0.96];

/// A plant as a far-away silhouette: a crown of a few triangles and a
/// trunk stub (bushes are not drawn far). About a tenth of [`tree`], the
/// same height and spread; a lobed crown is two spindles (the main mass and
/// a lobe), so a far wood keeps a broken canopy line.
#[allow(clippy::too_many_arguments)]
pub fn far(g: &mut Geometry, w: Vec2, y: f32, kind: Species, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    let leaf = leaf_tint(kind, leaf);
    let lc = rgba(leaf);
    let (p, c) = (w, canopy);
    let rot = turn_of(w) * 0.477;
    let marks = Marks::of(g);
    match kind {
        k if k.is_lobed() => {
            let (rx, ry) = crown_of(k, h, c, 0.0);
            let cy = h - ry * CROWN_TOP;
            // The far crown of a near tree ([`far_shell`]'s leafy shell),
            // always drawn: a far tile is the far side of the crossfade
            // already. [r43-land] In three heads of different size and
            // height, as the near crown is a clump of lobes: one ellipsoid
            // a tree made a wood seen from the air a tray of green balls.
            let crown = (Vec3::new(p.x, y + cy, p.y), rx, ry);
            let light = |q: Vec3| canopy_light(crown, q);
            for (lb, sides, ts) in far_heads(crown, seed_of(w)) {
                let (rings, shell) = lobe_rings(&lb, SHELL_K, y, sides, ts);
                ragged_core(g, &rings, mul(leaf, FAR_SHADE * 0.88 * lb.shade), LeafCell::of(k), shell, &light);
            }
            // A trunk stub so a crown does not float over open ground.
            let (lo, _) = bark_tones(k, bark);
            spindle(g.part(Foliage), p, trunk_radius(h) * 1.2, y, y + 0.2, y + cy - ry * 0.6, 3, rot, rgba(lo));
            let out_of = |q: Vec3| crown_out(crown, q);
            let cell = LeafCell::of(k);
            let size = (rx * 1.05).max(1.0);
            let lv = g.part(Leaves);
            for i in 0..6 {
                let a = rot * 3.0 + i as f32 * TAU / 5.0;
                // Five round the crown, one on top.
                let u = if i == 5 { Vec3::Y } else { Vec3::new(a.cos() * 0.92, 0.25 * ((i % 2) as f32 * 2.0 - 1.0), a.sin() * 0.92) };
                let q = crown.0 + Vec3::new(u.x * rx, u.y * ry, u.z * rx) * 0.45;
                let reach = (out_of(q) * 0.7 + Vec3::Y * 0.5).normalize_or(Vec3::Y);
                let side = reach.cross(if reach.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
                card(lv, q - reach * size * 0.3, reach, side, size, size, cell, false, mul(leaf, FAR_SHADE * (0.9 + 0.06 * (i % 3) as f32)), &light, 0.8, &out_of);
            }
        }
        Species::Ball => {
            let m = g.part(Foliage);
            let rr = c.clamp(0.3, h.max(1.0) * 0.6);
            spindle(m, p, rr, y + h - 2.0 * rr, y + h - rr, y + h, 5, rot, lc);
            spindle(m, p, 0.2, y, y + 0.2, y + h - rr, 3, rot, rgba(bark));
        }
        // [r43-land] In whorls of boughs, one over the other, in the needles'
        // own texture (it was one smooth cone).
        Species::Conifer => {
            let r = c.min(h * 0.25);
            let crown = (Vec3::new(p.x, y + h * 0.58, p.y), r, h * 0.42);
            let rings = whorls(p, y, h, r, seed_of(w));
            ragged_core(g, &rings, mul(leaf, FAR_SHADE), LeafCell::Conifer, crown, &|q: Vec3| 0.62 + 0.5 * ((q.y - y) / h).clamp(0.0, 1.0));
        }
        Species::Palm => {
            let m = g.part(Foliage);
            let reach = palm_fronds(h);
            spindle(m, p, 0.3, y, y + 0.3, y + h, 3, rot, rgba(bark));
            // [r43-land] Fronds, as the near palm's (it was a flat disc).
            let top = Vec3::new(p.x, y + h, p.y);
            for k in 0..6 {
                frond(g, top, rot + k as f32 * TAU / 6.0, reach * (0.92 + 0.12 * (k % 2) as f32), 0.28, 0.55, mul(leaf, 0.84 + 0.05 * (k % 3) as f32));
            }
        }
        Species::Yucca => {
            let m = g.part(Foliage);
            spindle(m, p, 0.35, y, y + 0.3, y + h * 0.5, 3, rot, rgba(bark));
            spindle(m, p, c.clamp(1.0, h * 0.4), y + h * 0.55, y + h * 0.8, y + h, 4, rot, lc);
        }
        Species::Cactus | Species::Dead => spindle(g.part(Foliage), p, 0.35, y, y + 0.3, y + h, 3, rot, lc),
        _ => {}
    }
    marks.finish(g, w, y, h);
}

// ── by climate and place ────────────────────────────────────────────────────

/// [r34-trees] A planted tree of `role` for the palette's climate, standing
/// at `w` on the ground. The species comes from a hash of the position
/// ([`pick`]), so no RNG is drawn and the callers' streams stay as they
/// were.
///
/// [sc-nature] `h` is the whole height and `canopy` the crown's radius for
/// every kind. Trees planted together grow to about the same height
/// whatever the kind (street palms and broadleaf street trees both put on
/// ~0.5 m a year), so a palm or a conifer takes the height asked; the
/// conifer keeps its narrower crown, the stunted lava-field trees stay a
/// little lower (Icelandic downy birch woods stand 2-8 m, Icelandic Forest
/// Service).
#[allow(clippy::too_many_arguments)]
pub fn planted(g: &mut Geometry, pal: &Palette, role: Role, w: Vec2, h: f32, canopy: f32, leaf: [f32; 3]) {
    let sp = pick(pal.flora, role, crate::hash::hash01_sin(w));
    let moss = pal.flora == Flora::Moss;
    match sp {
        Species::Palm => tree(g, w, 0.0, sp, h, canopy, mul(pal.bark, 1.3), mul(leaf, 1.1)),
        Species::Conifer if moss => tree(g, w, 0.0, sp, h * 0.9, canopy * 0.55, pal.bark, leaf),
        Species::Conifer => tree(g, w, 0.0, sp, h, canopy * 0.7, pal.bark, leaf),
        Species::Birch if moss => tree(g, w, 0.0, sp, h * 0.8, canopy * 0.7, BIRCH_BARK, mix(leaf, [0.2, 0.24, 0.08], 0.3)),
        _ => tree(g, w, 0.0, sp, h, canopy, pal.bark, leaf),
    }
}

/// A garden, yard or courtyard tree for the palette's climate
/// ([`planted`], [`Role::Garden`]).
pub fn climate_tree(g: &mut Geometry, pal: &Palette, w: Vec2, h: f32, canopy: f32, leaf: [f32; 3]) {
    planted(g, pal, Role::Garden, w, h, canopy, leaf);
}

/// [r34-trees] A park tree for the palette's climate ([`planted`],
/// [`Role::Park`]): oaks and broadleaves, banyans and figs in the tropics.
pub fn park_tree(g: &mut Geometry, pal: &Palette, w: Vec2, h: f32, canopy: f32, leaf: [f32; 3]) {
    planted(g, pal, Role::Park, w, h, canopy, leaf);
}

/// [sc-nature] Crown clearances for street trees: 1 m from a facade
/// (building clearance pruning, BS 3998:2010; the cross-lane check asked
/// trunk-to-facade minus about 1 m), 5.2 m over a carriageway and 2.4 m
/// over a footway (National Highways vegetation clearances; county
/// guidance gives 5.1-5.3 m and 2.4-2.6 m).
pub const FACADE_CLEAR: f32 = 1.0;
pub const ROAD_HEADROOM: f32 = 5.2;
pub const FOOTWAY_HEADROOM: f32 = 2.4;

/// [sc-nature] A street tree in the kerb-side furniture zone for the
/// palette's climate ([`pick`], [`Role::Street`]: planes and limes,
/// figs and palms, birches in the cold), `h` tall with a crown radius of
/// up to `canopy`, pruned to fit its street: `out` points from the road to
/// the buildings, `kerb` is the trunk's distance to the kerb face and
/// `facade` its distance to the nearest facade the street allows. The
/// crown is cut back on the building side to `facade` - [`FACADE_CLEAR`]
/// and grows out over the road instead (by up to half its radius), lifted
/// to [`ROAD_HEADROOM`] where it reaches past the kerb. [r39-hunt] (BH-9) A
/// palm is not cut back: it has its full fronds and leans out over the road
/// until they clear the facade ([`street_palm_lean`]).
#[allow(clippy::too_many_arguments)]
pub fn street_tree(g: &mut Geometry, pal: &Palette, w: Vec2, out: Vec2, h: f32, canopy: f32, kerb: f32, facade: f32, leaf: [f32; 3]) {
    let sp = pick(pal.flora, Role::Street, crate::hash::hash01_sin(w));
    let (h, canopy, bark, leaf) = match (sp, pal.flora) {
        (Species::Palm, _) => {
            let d = -out.normalize_or_zero();
            let lean = d * street_palm_lean(h, facade) + d.perp() * h * 0.04 * (crate::hash::hash01_sin(w + Vec2::splat(7.3)) - 0.5);
            let marks = Marks::of(g);
            palm(g, w, 0.0, h, 0.0, Some(lean), mul(pal.bark, 1.3), leaf_tint(Species::Palm, mul(leaf, 1.1)));
            marks.finish(g, w, 0.0, h);
            return;
        }
        (_, Flora::Conifers | Flora::Moss) => (h * 0.8, canopy * 0.7, BIRCH_BARK, mix(leaf, [0.2, 0.24, 0.08], 0.3)),
        _ => (h, canopy, pal.bark, leaf),
    };
    let (rr, shift, base) = street_crown(canopy, kerb, facade);
    pruned(g, w, 0.0, sp, h, rr, -out.normalize_or_zero() * shift, base, bark, leaf);
}

/// [r39-hunt] (BH-9) How far a street palm's head stands out over the road
/// from its foot: its fronds [`FACADE_CLEAR`] from a facade `facade` away.
pub fn street_palm_lean(h: f32, facade: f32) -> f32 {
    (palm_fronds(h) * PALM_REACH + FACADE_CLEAR - facade).max(0.04 * h)
}

/// [sc-nature] The pruned street crown (radius, shift toward the road,
/// lowest point) for a crown asking a radius `canopy`.
pub fn street_crown(canopy: f32, kerb: f32, facade: f32) -> (f32, f32, f32) {
    let back = (facade - FACADE_CLEAR).max(0.4);
    // The crown's lumps reach CROWN_REACH x its radius (`lobed`).
    let rr = canopy.min(back / (CROWN_REACH - 0.5));
    let shift = (rr * CROWN_REACH - back).clamp(0.0, rr * 0.5);
    let base = if rr * CROWN_REACH + shift > kerb { ROAD_HEADROOM } else { FOOTWAY_HEADROOM };
    (rr, shift, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [sc-nature] Every direct round-tree caller is sized on purpose: a
    /// `climate_tree` or broadleaf `trees::tree` call outside the
    /// tree library must carry a `[tree-size]` note (its real size and
    /// source) in the lines above it. Changing what the tree arguments mean
    /// once left 17 callers unconverted; a new or missed one fails here.
    #[test]
    fn every_round_tree_caller_is_sized() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let skip = ["trees.rs", "props.rs", "climate.rs", "site.rs", "forest.rs", "golden_tests.rs"];
        let mut missed = Vec::new();
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let path = e.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                if !name.ends_with(".rs") || skip.contains(&name.as_str()) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                for (i, l) in lines.iter().enumerate() {
                    let code = l.split("//").next().unwrap_or("");
                    let call = code.contains("climate_tree(") || code.contains("park_tree(") || (code.contains("Species::Broadleaf") && code.contains("trees::tree("));
                    if call && !lines[i.saturating_sub(12)..i].iter().any(|x| x.contains("[tree-size]")) {
                        missed.push(format!("{}:{}", name, i + 1));
                    }
                }
            }
        }
        assert!(missed.is_empty(), "round-tree callers with no [tree-size] note: {missed:?}");
    }

    /// [r43-land] A tree costs the same however many trees its mesh holds:
    /// drawing one looks at none of the triangles drawn before it (each crown
    /// went over the whole merged mesh, and every road through a wood froze
    /// the game for seconds). The earlier triangles here point at no vertex:
    /// reading one fails.
    #[test]
    fn a_tree_never_looks_at_the_trees_before_it() {
        for kind in [Species::Broadleaf, Species::Oak, Species::Banyan, Species::Pine, Species::Conifer, Species::Palm, Species::Birch, Species::Acacia, Species::Bush] {
            for distant in [true, false] {
                let draw = |g: &mut Geometry| {
                    let (w, bark, leaf) = (Vec2::new(3.3, 7.1), [0.3; 3], [0.2, 0.5, 0.2]);
                    if distant { far(g, w, 0.0, kind, 9.0, 3.0, bark, leaf) } else { tree(g, w, 0.0, kind, 9.0, 3.0, bark, leaf) }
                };
                let (mut fresh, mut full) = (Geometry::default(), Geometry::default());
                full.part(Leaves).indices.extend([u32::MAX; 300]);
                draw(&mut fresh);
                draw(&mut full);
                assert_eq!(full.part(Leaves).indices[300..], fresh.part(Leaves).indices[..], "{kind:?}");
                assert_eq!(full.part(Leaves).normals, fresh.part(Leaves).normals, "{kind:?}");
            }
        }
    }

    /// [sc-nature] A street tree's crown clears the facades by 1 m and sits
    /// 5.2 m over the road wherever it reaches past the kerb.
    #[test]
    fn street_crowns_clear_facades_and_traffic() {
        for (kerb, facade) in [(1.1f32, 2.4f32), (1.1, 4.0), (1.1, 6.0)] {
            for canopy in [2.0f32, 2.5, 4.0] {
                for h in [9.0f32, 12.0] {
                    let (rr, shift, base) = street_crown(canopy, kerb, facade);
                    assert!(rr * CROWN_REACH - shift <= facade - FACADE_CLEAR + 1e-4, "crown in the facade: {h} {canopy} {facade}");
                    assert!(shift <= rr * 0.5 + 1e-4);
                    if rr * CROWN_REACH + shift > kerb {
                        assert_eq!(base, ROAD_HEADROOM);
                    }
                    // Draw it and measure: the foliage's lowest point.
                    let mut g = Geometry::default();
                    pruned(&mut g, Vec2::new(3.3, 7.1), 0.0, Species::Broadleaf, h, rr, Vec2::new(0.0, -shift), base, [0.3; 3], [0.2, 0.5, 0.2]);
                    // [r36-trees] The leaf cards, every layer.
                    let low = g.meshes_mut().filter(|(s, _)| *s == Leaves).flat_map(|(_, m)| m.positions.iter().map(|p| p[1]).collect::<Vec<_>>()).fold(f32::MAX, f32::min);
                    assert!(low >= base - 0.05, "crown base {low} under {base} (h {h}, r {rr})");
                }
            }
        }
    }

    /// (trunk radius at the foot, height of the trunk's top, the longest
    /// frond's reach from that top, the fronds' furthest +x and lowest
    /// point) of a palm standing at `w`.
    fn palm_measures(mut g: Geometry, w: Vec2) -> (f32, f32, f32, f32, f32) {
        g.flatten_detail();
        let bark = &g.part(Bark).positions;
        let top = bark.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        let foot = bark.iter().filter(|p| p[1] < 0.3).map(|p| Vec2::new(p[0], p[2]).distance(w)).fold(0.0, f32::max);
        let head: Vec<Vec2> = bark.iter().filter(|p| p[1] > top - 0.02).map(|p| Vec2::new(p[0], p[2])).collect();
        let head = head.iter().sum::<Vec2>() / head.len() as f32;
        let leaves = &g.part(Leaves).positions;
        let reach = leaves.iter().map(|p| Vec2::new(p[0], p[2]).distance(head)).fold(0.0, f32::max);
        let x = leaves.iter().map(|p| p[0] - w.x).fold(f32::MIN, f32::max);
        (foot, top, reach, x, leaves.iter().map(|p| p[1]).fold(f32::MAX, f32::min))
    }

    /// [r39-hunt] (BH-9) A palm stands as tall as its caller asks with
    /// fronds that fit its height: on a street (clear of the facade and the
    /// traffic), in a park, and in a roof's tub or a garden bed, where its
    /// trunk is a young palm's.
    #[test]
    fn palms_keep_their_height_and_have_fronds_to_fit() {
        use crate::buildings::parts::{TUB_PALM_H, TUB_PALM_R};
        let pal = Palette { flora: Flora::Palms, ..Palette::default() };
        let spots = |role| (0..200).map(|k| Vec2::new(13.7 * k as f32 - 911.3, 5.1 * k as f32 + 93.1)).filter(move |w| pick(Flora::Palms, role, crate::hash::hash01_sin(*w)) == Species::Palm).take(12);
        let leaf = [0.2, 0.45, 0.15];
        let grown = |name: &str, g: Geometry, w: Vec2, h: f32| {
            let m = palm_measures(g, w);
            assert!(m.1 >= h && m.1 < h + 0.5, "{name}: {h} m palm is {} m tall", m.1);
            assert!(m.2 > 0.19 * h, "{name}: {h} m palm, fronds reach {}", m.2);
            m
        };
        for w in spots(Role::Street) {
            for h in [9.0f32, 10.5, 12.0] {
                let mut g = Geometry::default();
                street_tree(&mut g, &pal, w, Vec2::X, h, 2.0, 1.1, 2.4, leaf);
                let m = grown("street", g, w, h);
                assert!(m.3 <= 2.4 - FACADE_CLEAR * 0.5, "street: {h} m palm reaches {} to a facade 2.4 m off", m.3);
                assert!(m.4 >= ROAD_HEADROOM, "street: {h} m palm hangs to {}", m.4);
            }
        }
        for w in spots(Role::Park) {
            let mut g = Geometry::default();
            park_tree(&mut g, &pal, w, 10.0, 3.0, leaf);
            grown("park avenue", g, w, 10.0);
            for h in [8.0f32, 12.0, 20.0] {
                let mut g = Geometry::default();
                tree(&mut g, w, 0.0, Species::Palm, h, palm_crown(h), pal.bark, leaf);
                grown("park", g, w, h);
            }
        }
        for (h, crown) in [(TUB_PALM_H, TUB_PALM_R), (5.0, 1.5)] {
            for w in spots(Role::Garden) {
                let mut g = Geometry::default();
                tree(&mut g, w, 0.0, Species::Palm, h, crown, pal.bark, leaf);
                let m = grown("small", g, w, h);
                assert!(m.0 < 0.065 * h, "small: {h} m palm with a trunk {} m in radius: a stump", m.0);
                assert!(m.4 > 0.25 * h, "small: {h} m palm hangs to {}", m.4);
            }
        }
    }

    /// [r34-trees] (fix pass 2) Real proportions: a grown broadleaf's
    /// crown starts at 0.3-0.5 x its height, its radius is what was asked,
    /// and its limbs and leader are drawn near.
    #[test]
    fn broadleaf_crowns_start_low_and_limbs_show() {
        for sp in [Species::Broadleaf, Species::Oak, Species::Plane, Species::Fig] {
            for h in [12.0f32, 20.0, 28.0] {
                let mut g = Geometry::default();
                tree(&mut g, Vec2::new(5.3, -2.1), 0.0, sp, h, h * 0.28, [0.3, 0.25, 0.2], [0.2, 0.45, 0.15]);
                // (The crown's own cards: the base mesh's and Mid's, what
                // draws within 700 m.)
                let mid = g.detail_iter(Lod::Mid).filter(|(s, _)| *s == Leaves).flat_map(|(_, m)| m.positions.iter().map(|p| p[1]).collect::<Vec<_>>()).fold(f32::MAX, f32::min);
                let leaves_low = g.part(Leaves).positions.iter().map(|p| p[1]).fold(mid, f32::min);
                // [r36-trees] (fix 2) Back to the solid crowns' 0.28 x
                // (the first passes lowered it to 0.22 x for cards hanging
                // out and down under the crown): the cards now lie across
                // the crown's surface, so its lowest leaves are at
                // 0.35-0.48 x (measured: the oak's 0.35 x the lowest).
                assert!(leaves_low > 0.28 * h && leaves_low < 0.52 * h, "{sp:?} h {h}: crown base {leaves_low}");
                let limbs: usize = g.detail_iter(Lod::Near).filter(|(s, _)| *s == Bark).map(|(_, m)| m.indices.len() / 3).sum();
                assert!(limbs >= 24, "{sp:?} h {h}: {limbs} limb triangles near");
            }
        }
    }

    /// [r36-trees] Every species' crown is leaf cards inside the atlas
    /// cell its species takes, every leaf and bark vertex carries its plant
    /// (`aux`) and a sway (colour alpha) from nothing at the foot to under
    /// a metre at the top; a far view's base mesh has cards of its own.
    #[test]
    fn leaves_and_bark_carry_their_plant_and_sway() {
        use Species::*;
        for sp in [Broadleaf, Oak, Plane, Birch, Fig, Banyan, Conifer, Pine, Palm, Acacia, Yucca, Bush, Ball] {
            let w = Vec2::new(41.3, -17.9);
            let (h, canopy) = if sp == Bush { (1.6, 1.0) } else { (14.0, 4.0) };
            let mut g = Geometry::default();
            tree(&mut g, w, 2.0, sp, h, canopy, [0.3, 0.25, 0.2], [0.2, 0.45, 0.15]);
            assert!(!g.part(Leaves).is_empty(), "{sp:?}: no base cards");
            let [u0, v0, u1, v1] = LeafCell::of(sp).rect();
            let mut n = 0;
            for (s, m) in g.meshes_mut() {
                if !matches!(s, Leaves | Bark) {
                    continue;
                }
                assert_eq!(m.aux.len(), m.positions.len(), "{sp:?} {s:?}");
                for (i, p) in m.positions.iter().enumerate() {
                    assert_eq!(m.aux[i], [w.x, w.y], "{sp:?} {s:?}: plant");
                    let a = m.colors[i][3];
                    assert!((0.0..=1.0).contains(&a), "{sp:?} {s:?}: sway {a}");
                    if p[1] < 2.3 {
                        assert!(a < 0.05, "{sp:?} {s:?}: sways {a} at the foot");
                    }
                    if s == Leaves {
                        let mut uv = m.uvs[i];
                        if LeafCell::in_shell(uv) {
                            uv[0] -= SHELL_U;
                        }
                        if LeafCell::in_core(uv) {
                            uv[0] += 1.0;
                        }
                        assert!(uv[0] >= u0 - 1e-4 && uv[0] <= u1 + 1e-4 && uv[1] >= v0 - 1e-4 && uv[1] <= v1 + 1e-4, "{sp:?}: uv {uv:?} off its cell");
                        n += 1;
                    }
                }
            }
            assert!(n >= 12, "{sp:?}: {n} leaf vertices");
        }
    }

    /// [r36-trees] (fix 4) A grown crown, a young park tree's and a
    /// conifer have a far crown in the base mesh (what far cells draw),
    /// closed, reaching most of the way to the crown's cards' extent and
    /// no further, marked by its UVs; no card is marked.
    #[test]
    fn crowns_have_a_far_shell_the_size_of_the_crown() {
        use Species::*;
        for (sp, h, canopy) in [(Broadleaf, 14.0, 4.0), (Oak, 6.0, 1.0), (Plane, 10.0, 2.0), (Conifer, 12.0, 2.5), (Birch, 9.0, 2.0)] {
            let w = Vec2::new(12.0, 30.0);
            let mut g = Geometry::default();
            tree(&mut g, w, 0.0, sp, h, canopy, [0.3, 0.25, 0.2], [0.2, 0.45, 0.15]);
            let m = g.part(Leaves);
            let (mut shell, mut cards) = ([f32::MAX, f32::MIN, 0.0f32], [f32::MAX, f32::MIN, 0.0f32]);
            let mut n = 0;
            for (i, p) in m.positions.iter().enumerate() {
                let r = Vec2::new(p[0] - w.x, p[2] - w.y).length();
                let b = if LeafCell::in_shell(m.uvs[i]) {
                    n += 1;
                    &mut shell
                } else if LeafCell::in_core(m.uvs[i]) {
                    continue;
                } else {
                    &mut cards
                };
                b[0] = b[0].min(p[1]);
                b[1] = b[1].max(p[1]);
                b[2] = b[2].max(r);
            }
            assert!(n >= 18, "{sp:?}: {n} shell vertices");
            // (Its reach and height against the base cards'.)
            // [r36-trees] (fix 5) Half the cards' reach at least: the
            // shell is 0.94 x its lobe now (solid once the atlas was read
            // right), and a young tree's outer cards reach well past it.
            assert!(shell[2] > 0.5 * cards[2] && shell[2] <= cards[2], "{sp:?}: shell reach {} cards {}", shell[2], cards[2]);
            assert!(shell[1] - shell[0] > 0.55 * (cards[1] - cards[0]), "{sp:?}: shell height {:?} cards {:?}", shell, cards);
            // No card corner (u up to 1) is taken for a shell's.
            assert!(!LeafCell::in_shell([1.0, 0.5]));
        }
    }

    /// [r42-look] A crown has depth: its leaves at the core and on the
    /// underside are under 0.6 x as light as those on its sunny top, within
    /// one card too, and the crown as a whole keeps the lightness the woods
    /// were matched at. (The mean here counts the leaves inside, which no view
    /// shows: with it at 0.66 a wood seen from the air is as light as with one
    /// shade a card, 0.151 against 0.149, its darks 39 % darker.)
    #[test]
    fn crowns_are_dark_inside_and_under() {
        use Species::*;
        for (sp, h, canopy) in [(Broadleaf, 14.0, 4.0), (Oak, 12.0, 5.0), (Plane, 16.0, 4.0), (Birch, 12.0, 2.4), (Conifer, 20.0, 4.0), (Pine, 20.0, 4.0), (Bush, 1.6, 1.0)] {
            let mut g = Geometry::default();
            tree_tinted(&mut g, Vec2::ZERO, 0.0, sp, h, canopy, [0.3; 3], [1.0; 3]);
            g.flatten_detail();
            let m = g.get(Leaves);
            let cards: Vec<(Vec3, f32)> = (0..m.positions.len()).filter(|&i| !LeafCell::in_core(m.uvs[i]) && !LeafCell::in_shell(m.uvs[i])).map(|i| (Vec3::from(m.positions[i]), m.colors[i][1])).collect();
            let (lo, hi) = cards.iter().fold((f32::MAX, f32::MIN), |(a, b), (p, _)| (a.min(p.y), b.max(p.y)));
            let reach = cards.iter().map(|(p, _)| Vec2::new(p.x, p.z).length()).fold(0.0, f32::max);
            let mean = |want: &dyn Fn(f32, f32) -> bool| {
                let v: Vec<f32> = cards.iter().filter(|(p, _)| want((p.y - lo) / (hi - lo), Vec2::new(p.x, p.z).length() / reach)).map(|c| c.1).collect();
                v.iter().sum::<f32>() / v.len().max(1) as f32
            };
            let top = mean(&|y, _| y > 0.8);
            let inside = if sp == Conifer { mean(&|y, r| y < 0.3 && r < 0.2) } else { mean(&|y, r| y < 0.3 && r < 0.5) };
            assert!(inside < 0.6 * top, "{sp:?}: inside and under {inside:.2}, top {top:.2}");
            let all = mean(&|_, _| true);
            assert!((0.58..0.95).contains(&all), "{sp:?}: mean {all:.2}");
            let within = m.indices.chunks_exact(3).any(|t| (m.colors[t[0] as usize][1] - m.colors[t[2] as usize][1]).abs() > 0.15);
            assert!(within, "{sp:?}: a card has one shade");
        }
    }

    /// [r46-trees] A spruce is boughs with needles from the lowest one to the
    /// tip, whatever its size: seen from around, from above and from under it,
    /// nearly all of its crown's outline is needles, not stem and not a solid
    /// middle, and no gap goes through it. (Until round 46 a six-sided dark
    /// cone filled half of a young spruce's outline, with a tier of boughs
    /// every three meters: the "black lampshade" in the planters.)
    #[test]
    fn a_spruce_is_needles_from_its_lowest_bough_to_its_tip() {
        use crate::tree_pictures::{shoot, tests::atlas, Film, Lens, Model, Part, View};
        for (h, canopy) in [(3.0f32, 0.6f32), (4.5, 1.1), (6.5, 1.4), (9.0, 1.8), (14.0, 3.0), (22.0, 5.0)] {
            for k in 0..3 {
                let w = Vec2::new(13.7 * k as f32 + 3.3, -7.9 * k as f32 + 2.1);
                let mut g = Geometry::default();
                tree(&mut g, w, 0.0, Species::Conifer, h, canopy, [0.3, 0.25, 0.2], [0.2, 0.45, 0.15]);
                let m = Model::of(&g);
                let (lo, hi) = m.bounds();
                let low = g.meshes_mut().filter(|(s, _)| *s == Leaves).flat_map(|(_, m)| m.positions.iter().map(|p| p[1]).collect::<Vec<_>>()).fold(f32::MAX, f32::min) + 0.06 * h;
                assert!(low < 0.32 * h, "{h} m: the lowest bough at {low}");
                let around = (0..6).map(|i| Vec3::new((i as f32 * 1.05).cos(), if i % 2 == 0 { 0.02 } else { 0.45 }, (i as f32 * 1.05).sin()));
                for to in around.chain([Vec3::new(0.02, 1.0, 0.0), Vec3::new(0.3, -1.0, 0.1)]) {
                    let n = 240;
                    let view = View::from(to.normalize(), (lo + hi) * 0.5, (hi - lo).length() * 0.5);
                    let film = shoot(&m, &view, [n, n], atlas(), Lens::Near);
                    let (mut needles, mut bare) = (0, 0);
                    for i in 0..n * n {
                        let Some(p) = film.point(&m, i) else { continue };
                        match film.part(&m, i) {
                            Some(Part::Leaf) => needles += 1,
                            _ if p.y > low => bare += 1,
                            _ => {}
                        }
                    }
                    let share = bare as f32 / (needles + bare).max(1) as f32;
                    assert!(share < 0.06, "{h} m spruce {k} from {to}: {:.0} % of its outline is no needles", share * 100.0);
                    // Closed down its middle: three rows in four of the
                    // crown have no daylight on the stem's line.
                    if to.y.abs() < 0.5 {
                        let stem = |y: f32| { let d = Vec3::new(w.x, y, w.y) - view.center; ((d.dot(view.right) / view.half.x * 0.5 + 0.5) * n as f32, (d.dot(view.up) / view.half.y * 0.5 + 0.5) * n as f32) };
                        let rows = 60;
                        let open = (0..rows).filter(|r| { let (x, y) = stem(low + (h * 0.95 - low) * (*r as f32 + 0.5) / rows as f32); film.tri[y as usize * n + x as usize] == Film::NONE }).count();
                        assert!(open * 10 <= rows, "{h} m spruce {k} from {to}: daylight through {open} of {rows}");
                    }
                }
            }
        }
    }

    /// [r46-trees] A crown's closed middle wears its leaves at the size the
    /// cards round it do (one patch 80 texels wide was drawn out over it: a
    /// smooth ball), and the piece of the cell it wears is mostly leaf.
    #[test]
    fn a_crowns_middle_wears_leaves_as_big_as_its_cards() {
        use crate::tree_pictures::tests::atlas;
        use Species::*;
        for (sp, h, canopy) in [(Broadleaf, 9.0, 2.6), (Oak, 14.0, 5.0), (Plane, 12.0, 3.0), (Birch, 10.0, 2.0), (Fig, 10.0, 4.0), (Pine, 18.0, 4.0), (Acacia, 7.0, 4.0), (Bush, 1.4, 0.9), (Ball, 4.0, 0.9)] {
            let mut g = Geometry::default();
            tree(&mut g, Vec2::new(5.3, -2.1), 0.0, sp, h, canopy, [0.3, 0.25, 0.2], [0.2, 0.45, 0.15]);
            g.flatten_detail();
            let m = g.get(Leaves);
            // Texels a meter, by area.
            let (mut cards, mut core) = (Vec::new(), Vec::new());
            for t in m.indices.chunks_exact(3) {
                let v = [t[0], t[1], t[2]].map(|i| i as usize);
                let (p, uv) = (v.map(|i| Vec3::from(m.positions[i])), v.map(|i| Vec2::from(m.uvs[i]) * Vec2::new(2048.0, 1024.0)));
                let (meters, texels) = ((p[1] - p[0]).cross(p[2] - p[0]).length(), (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]).abs());
                if LeafCell::in_shell(m.uvs[v[0]]) || meters < 1e-4 {
                    continue;
                }
                if LeafCell::in_core(m.uvs[v[0]]) { core.push((texels / meters).sqrt()) } else { cards.push((texels / meters).sqrt()) }
            }
            let mid = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); v[v.len() / 2] };
            assert!(!core.is_empty(), "{sp:?}: no middle");
            let (a, b) = (mid(&mut cards), mid(&mut core));
            assert!(b > 0.35 * a && b < 2.0 * a, "{sp:?}: {b:.0} texels a meter in the middle, {a:.0} on the cards");
        }
        for cell in LeafCell::ALL {
            let ([u, v], half) = cell.dense();
            let [u0, v0, u1, v1] = cell.rect();
            assert!(u - half / 2048.0 >= u0 && u + half / 2048.0 <= u1 && v - half / 1024.0 >= v0 && v + half / 1024.0 <= v1, "{cell:?}: off its cell");
            let n = 64;
            let full = (0..n * n).filter(|i| atlas().alpha(0, Vec2::new(u + ((i % n) as f32 / n as f32 - 0.5) * 2.0 * half / 2048.0, v + ((i / n) as f32 / n as f32 - 0.5) * 2.0 * half / 1024.0)) >= crate::tree_pictures::LEAF_CUT).count() as f32 / (n * n) as f32;
            assert!(full > 0.6, "{cell:?}: {full:.2} of its fullest square is leaf");
        }
    }

    /// [r36-trees] The atlas cells tile the atlas: four across, two down,
    /// none overlapping.
    #[test]
    fn leaf_cells_tile_the_atlas() {
        use LeafCell::*;
        let all = [Broadleaf, Oak, Plane, Birch, Tropical, Conifer, Frond, Shrub];
        let area: f32 = all.iter().map(|c| { let r = c.rect(); (r[2] - r[0]) * (r[3] - r[1]) }).sum();
        assert!((area - 1.0).abs() < 1e-5);
        assert_eq!(Broadleaf.rect(), [0.0, 0.5, 0.25, 1.0]);
        assert_eq!(Shrub.rect(), [0.75, 0.0, 1.0, 0.5]);
        assert!(Conifer.evergreen() && !Oak.evergreen());
    }

    /// [r34-trees] Every species draws clean at many places and sizes: no
    /// normal against its face's winding, no degenerate or non-finite
    /// vertex, foot on its ground, top near the height asked.
    #[test]
    fn every_species_draws_clean() {
        use Species::*;
        let all = [Broadleaf, Oak, Plane, Birch, Fig, Banyan, Conifer, Pine, Palm, Acacia, Yucca, Dead, Cactus, Bush, Ball];
        for sp in all {
            for k in 0..40 {
                let w = Vec2::new(13.7 * k as f32 - 211.3, -7.9 * k as f32 + 93.1);
                let h = 3.0 + (k % 9) as f32 * 3.0;
                let canopy = match sp { Cactus => 0.3, Palm | Dead => 0.0, _ => 0.6 + (k % 5) as f32 * 1.4 };
                let mut g = Geometry::default();
                tree(&mut g, w, 1.0, sp, h, canopy, [0.3, 0.25, 0.2], [0.2, 0.45, 0.15]);
                g.flatten_detail();
                let mut top = f32::MIN;
                let mut cores = 0usize;
                for (s, m) in g.iter() {
                    for t in m.indices.chunks_exact(3) {
                        let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                        let cross = (b - a).cross(c - a);
                        assert!(a.is_finite() && b.is_finite() && c.is_finite(), "{sp:?} {k}: not finite");
                        if cross.length() < 1e-6 {
                            continue;
                        }
                        let nv: Vec3 = [t[0], t[1], t[2]].iter().map(|&i| Vec3::from(m.normals[i as usize])).sum();
                        // (Leaf cards are drawn from both faces, their
                        // normals bent out of the crown; a leafy core is
                        // closed and is checked: its UVs in a solid patch.)
                        let core = s == Leaves && t.iter().all(|&i| LeafCell::in_core(m.uvs[i as usize]) || LeafCell::in_shell(m.uvs[i as usize]));
                        if core {
                            cores += 1;
                        }
                        assert!((s == Leaves && !core) || !(nv.length() > 0.5 && cross.normalize().dot(nv.normalize()) < -0.2), "{sp:?} {k} (h {h}, c {canopy}): {s:?} normal against winding at {a} {b} {c}: {:?} {:?} {:?} face {}", m.normals[t[0] as usize], m.normals[t[1] as usize], m.normals[t[2] as usize], cross.normalize());
                    }
                    top = m.positions.iter().map(|p| p[1]).fold(top, f32::max);
                }
                if sp != Palm && sp != Yucca && sp != Ball {
                    assert!(top <= 1.0 + h + 0.35, "{sp:?} {k}: top {top} over {h}");
                }
                // (The tag finds the cores: every lobed crown, the conifer
                // and the clipped ball have one.)
                if sp.is_lobed() || matches!(sp, Conifer | Ball) {
                    assert!(cores > 0, "{sp:?} {k}: no leafy core found by its UVs");
                }
            }
        }
    }
}
