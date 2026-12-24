//! [r19-wild] Forests on the open land: a seeded density field per map
//! that gives real forests (dense stands), groves, scattered trees, open
//! meadow and scrub, shaped by the land (riverbanks and valleys grow more,
//! steep slopes, ridges and high ground less) and by the climate (which
//! species, how much cover: the desert is mostly scrub with groves at the
//! water, the tropics a jungle with palms on the coast, the cold a spruce
//! taiga with birches by the lakes).
//!
//! Render side only: no world RNG, every pick is a hash of the grid cell, so
//! a new road that clears some trees leaves every other tree where it was.
//! The caller says what is clear (roads, zones: the city's clearing rules)
//! and what is near the city (thinned).
//!
//! **Preserves** (nature parks): [`ForestField::with_preserves`] takes their
//! outlines; inside one the density is at least [`PRESERVE_DENSITY`], the
//! densest planting on the map. A park renderer can plant a preserve lot
//! itself with [`preserve_spots`] and [`draw_tree`].

use crate::buildings::parts::{mix, mul};
use crate::climate::Flora;
use crate::palette::Palette;
use crate::surface::Geometry;
use glam::Vec2;

/// [r34-trees] The density field, the site and the preserves' density
/// live in the sim (`nd_sim::vegetation`), so the land value reads how
/// wooded a lot is from the same field the forest is planted from.
pub use nd_sim::vegetation::{CoverFn, Site, PRESERVE_DENSITY};
use nd_sim::vegetation::WildField;
/// Grid step of the tree placement, metres (a dense stand's spacing).
pub const TREE_STEP: f32 = 8.0;
/// The most trees one map grows (the lowest-hash ones are kept).
pub const MAX_TREES: usize = 48_000;
/// The density field is sampled on a coarse grid of this many tree steps
/// and interpolated (the land queries are the cost).
const COARSE: i32 = 3;

/// What grows on a piece of open land, from the density.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cover {
    /// Meadow (or bare desert): grass, the odd lone tree.
    Open,
    /// Bushes and low growth, a tree here and there.
    Scrub,
    /// Scattered trees over grass.
    Scattered,
    /// A grove: trees close together with gaps.
    Grove,
    /// A forest: a closed stand.
    Forest,
}

impl Cover {
    pub fn of(d: f32) -> Cover {
        if d >= 0.62 {
            Cover::Forest
        } else if d >= 0.42 {
            Cover::Grove
        } else if d >= 0.25 {
            Cover::Scattered
        } else if d >= 0.12 {
            Cover::Scrub
        } else {
            Cover::Open
        }
    }

    /// Chance a tree-grid cell of this cover holds a tree.
    pub fn tree_chance(self) -> f32 {
        match self {
            Cover::Forest => 0.88,
            Cover::Grove => 0.5,
            Cover::Scattered => 0.12,
            Cover::Scrub => 0.03,
            Cover::Open => 0.006,
        }
    }

    /// Chance a cell without a tree holds a bush.
    pub fn bush_chance(self) -> f32 {
        match self {
            Cover::Forest => 0.25,
            Cover::Grove => 0.2,
            Cover::Scattered => 0.12,
            Cover::Scrub => 0.3,
            Cover::Open => 0.02,
        }
    }
}

/// The kinds of plant drawn: the one tree family ([`crate::trees`]).
pub use crate::trees::Species;

/// One plant to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeSpot {
    pub p: Vec2,
    /// Ground height to draw at (the flat map's hills; 0 where the caller
    /// lifts the mesh onto the ground afterwards).
    pub y: f32,
    pub species: Species,
    pub h: f32,
    pub canopy: f32,
    /// 0..1 colour variation.
    pub tint: f32,
    /// The cover it grew in.
    pub cover: Cover,
    /// [r34-trees] Burnt by a wildfire (`World::burn_trees`): a charred
    /// snag.
    pub burnt: bool,
}

/// [r25-site] The most trees a real site's map grows: the cap grows with
/// the land (real forest is dense: 40% cover over a 3.6 km map is past
/// [`MAX_TREES`]), up to this.
pub const MAX_SITE_TREES: usize = 160_000;

/// The tree cap for a real site's land of half side `half` metres.
pub fn site_tree_cap(half: f32) -> usize {
    let start = 1800.0f32;
    ((MAX_TREES as f32 * 1.5 * (half / start).powi(2)) as usize).clamp(MAX_TREES, MAX_SITE_TREES)
}

/// The seeded forest density over one map ([`WildField`]) with the
/// palette's flora and the cap on how many plants grow.
pub struct ForestField {
    flora: Flora,
    wild: WildField,
    max_trees: usize,
}

/// 0..1 from a cell and a salt.
pub fn h01(seed: u64, i: i32, j: i32, salt: u64) -> f32 {
    let h = crate::hash::hash2_salted(seed ^ (((i as u32 as u64) << 32) | j as u32 as u64), salt, 0xF0E5_7000);
    ((h >> 40) as f32 / (1u64 << 24) as f32).min(0.999_999)
}

impl ForestField {
    pub fn new(seed: u64, flora: Flora) -> Self {
        ForestField { flora, wild: WildField::new(seed, flora.climate()), max_trees: MAX_TREES }
    }

    /// [r25-site] Forests from a real site's data (`WildField::with_cover`);
    /// at most `max_trees` plants are grown.
    pub fn with_cover(mut self, cover: Option<CoverFn>, max_trees: usize) -> Self {
        if cover.is_some() {
            self.max_trees = max_trees;
        }
        self.wild = self.wild.with_cover(cover);
        self
    }

    /// The most plants [`forest_spots`] grows.
    pub fn max_trees(&self) -> usize {
        self.max_trees
    }

    /// The preserves (nature parks): their outlines get the densest planting.
    pub fn with_preserves(mut self, polys: impl IntoIterator<Item = Vec<Vec2>>) -> Self {
        self.wild = self.wild.with_preserves(polys);
        self
    }

    pub fn flora(&self) -> Flora {
        self.flora
    }

    pub fn in_preserve(&self, p: Vec2) -> bool {
        self.wild.in_preserve(p)
    }

    /// The noise alone, 0..1 (before the land and the climate).
    pub fn noise(&self, p: Vec2) -> f32 {
        self.wild.noise(p)
    }

    /// Tree density 0..1 at `p` on land `site` (see [`Cover::of`]).
    pub fn density(&self, p: Vec2, site: &Site) -> f32 {
        self.wild.density(p, site)
    }

    fn density_wild(&self, p: Vec2, site: &Site) -> f32 {
        self.wild.density_wild(p, site)
    }
}

/// The species for a plant at a site, `r` a 0..1 hash: the wild family
/// ([`wild_kind`]) refined by a second hash into the realism pass's
/// species ([r34-trees]: temperate woods of oaks and limes with pines on
/// the dry ground, tropical woods with figs and banyans, Joshua-tree
/// yuccas among the desert's cacti).
pub fn species(flora: Flora, cover: Cover, site: &Site, r: f32) -> Species {
    let r2 = (r * 7.31 + 0.17).fract();
    let high = site.height > 60.0 || site.slope > 0.5 || site.relief > 3.0;
    match (wild_kind(flora, cover, site, r), flora) {
        (Species::Broadleaf, Flora::Leafy) if r2 < 0.38 => Species::Oak,
        (Species::Conifer, Flora::Leafy | Flora::Conifers) if !high && site.water > 40.0 && r2 < 0.4 => Species::Pine,
        (Species::Broadleaf, Flora::Palms) if r2 < 0.3 => Species::Fig,
        (Species::Broadleaf, Flora::Palms) if r2 < 0.4 && cover >= Cover::Grove => Species::Banyan,
        (Species::Cactus, Flora::Dry) if r2 < 0.45 => Species::Yucca,
        (sp, _) => sp,
    }
}

/// The wild family for a plant at a site, `r` a 0..1 hash.
fn wild_kind(flora: Flora, cover: Cover, site: &Site, r: f32) -> Species {
    let wet = site.water < 40.0;
    let coast = site.water < 70.0;
    let high = site.height > 60.0 || site.slope > 0.5 || site.relief > 3.0;
    match flora {
        Flora::Leafy => {
            if high {
                if r < 0.7 { Species::Conifer } else { Species::Broadleaf }
            } else if wet {
                if r < 0.15 { Species::Birch } else { Species::Broadleaf }
            } else if cover == Cover::Forest {
                if r < 0.25 { Species::Conifer } else if r < 0.32 { Species::Birch } else { Species::Broadleaf }
            } else if r < 0.12 {
                Species::Birch
            } else if r < 0.2 {
                Species::Conifer
            } else {
                Species::Broadleaf
            }
        }
        Flora::Palms => {
            if coast {
                if r < 0.75 { Species::Palm } else { Species::Broadleaf }
            } else if cover == Cover::Forest {
                if r < 0.3 { Species::Palm } else { Species::Broadleaf }
            } else if r < 0.5 {
                Species::Palm
            } else {
                Species::Broadleaf
            }
        }
        Flora::Conifers => {
            if wet && r < 0.3 {
                Species::Birch
            } else if r < 0.04 {
                Species::Dead
            } else if r < 0.12 {
                Species::Birch
            } else {
                Species::Conifer
            }
        }
        Flora::Dry => {
            if wet {
                if r < 0.6 { Species::Palm } else { Species::Broadleaf }
            } else if r < 0.5 {
                Species::Acacia
            } else if r < 0.75 {
                Species::Cactus
            } else {
                Species::Dead
            }
        }
        Flora::Moss => {
            if r < 0.5 { Species::Conifer } else if r < 0.92 { Species::Birch } else { Species::Dead }
        }
    }
}

/// What the placement asks of the caller.
pub struct ForestInput<'a> {
    /// Half the side of the square to cover, metres (centred on 0).
    pub half: f32,
    /// Natural height and signed water distance at a point.
    pub ground: &'a dyn Fn(Vec2) -> (f32, f32),
    /// The height to draw a plant at (see [`TreeSpot::y`]).
    pub draw_y: &'a dyn Fn(Vec2) -> f32,
    /// May anything grow here (off roads, zones, water): the clearing rules.
    pub clear: &'a dyn Fn(Vec2) -> bool,
    /// [r34-trees] Burnt by a wildfire (`World::burn_trees`): a tree here
    /// stands as a charred snag, a little lower, and a bush is gone.
    pub burnt: &'a dyn Fn(Vec2) -> bool,
}

/// [r43-land] More trees than the sim's field has where water runs together
/// at the foot of a slope and in its hollows, as far as the climate grows
/// them there. Drawn only: the field itself is the sim's (the land's value
/// reads it).
pub fn foot_wood(flora: Flora, site: &Site) -> f32 {
    let most = match flora {
        Flora::Palms => 0.42,
        Flora::Leafy => 0.36,
        Flora::Conifers => 0.24,
        Flora::Moss => 0.08,
        Flora::Dry => 0.05,
    };
    use nd_sim::geom::smoothstep;
    most * smoothstep(0.05, 0.16, site.slope) * (1.0 - smoothstep(0.55, 0.85, site.slope)) * smoothstep(0.3, -3.0, site.relief)
}

/// The site from a coarse grid of heights and water distances, on the
/// map's lattice (nodes every [`COARSE`] tree steps from `-half - step`), over
/// all of it or a window of it: a window's nodes are the same nodes the
/// whole map's are, so a lot reads the same density as the forest did.
struct Coarse {
    lo: Vec2,
    step: f32,
    nx: i32,
    ny: i32,
    d: Vec<f32>,
    sites: Vec<Site>,
}

impl Coarse {
    fn build(field: &ForestField, inp: &ForestInput) -> Coarse {
        let step = TREE_STEP * COARSE as f32;
        let n = (inp.half * 2.0 / step).ceil() as i32 + 3;
        Coarse::window(field, inp, (0, 0), (n, n), n)
    }

    /// Nodes `i0..i0 + nx`, `j0..j0 + ny` of the map's `n` x `n` lattice.
    fn window(field: &ForestField, inp: &ForestInput, (i0, j0): (i32, i32), (nx, ny): (i32, i32), n: i32) -> Coarse {
        let step = TREE_STEP * COARSE as f32;
        let glo = Vec2::splat(-inp.half - step);
        let at = |i: i32, j: i32| glo + Vec2::new(i as f32, j as f32) * step;
        // Heights two nodes round the window (the slope and relief read
        // them), clamped to the map's lattice as the whole map's are.
        let (ex0, ey0, enx) = ((i0 - 2).max(0), (j0 - 2).max(0), ((i0 + nx + 2).min(n) - (i0 - 2).max(0)).max(1));
        let eny = ((j0 + ny + 2).min(n) - ey0).max(1);
        let hw: Vec<(f32, f32)> = (0..enx * eny).map(|k| (inp.ground)(at(ex0 + k % enx, ey0 + k / enx))).collect();
        let h = |i: i32, j: i32| {
            let (ci, cj) = (i.clamp(0, n - 1).clamp(ex0, ex0 + enx - 1), j.clamp(0, n - 1).clamp(ey0, ey0 + eny - 1));
            hw[((cj - ey0) * enx + (ci - ex0)) as usize].0
        };
        let mut sites = Vec::with_capacity((nx * ny) as usize);
        let mut d = Vec::with_capacity((nx * ny) as usize);
        for j in j0..j0 + ny {
            for i in i0..i0 + nx {
                let (ci, cj) = (i.clamp(0, n - 1), j.clamp(0, n - 1));
                let (height, water) = hw[((cj.clamp(ey0, ey0 + eny - 1) - ey0) * enx + (ci.clamp(ex0, ex0 + enx - 1) - ex0)) as usize];
                let gx = (h(i + 1, j) - h(i - 1, j)) / (2.0 * step);
                let gy = (h(i, j + 1) - h(i, j - 1)) / (2.0 * step);
                let around = (h(i + 2, j) + h(i - 2, j) + h(i, j + 2) + h(i, j - 2)) * 0.25;
                let site = Site { height, water, slope: (gx * gx + gy * gy).sqrt(), relief: height - around };
                let d0 = field.density_wild(at(i, j), &site);
                d.push(d0 + foot_wood(field.flora, &site) * (1.0 - d0));
                sites.push(site);
            }
        }
        Coarse { lo: at(i0, j0), step, nx, ny, d, sites }
    }

    /// Interpolated density and the nearest node's site.
    fn sample(&self, p: Vec2) -> (f32, Site) {
        let f = (p - self.lo) / self.step;
        let (i, j) = ((f.x.floor() as i32).clamp(0, self.nx - 2), (f.y.floor() as i32).clamp(0, self.ny - 2));
        let (tx, ty) = ((f.x - i as f32).clamp(0.0, 1.0), (f.y - j as f32).clamp(0.0, 1.0));
        let g = |a: i32, b: i32| self.d[(b * self.nx + a) as usize];
        let top = g(i, j) + (g(i + 1, j) - g(i, j)) * tx;
        let bot = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * tx;
        let (ni, nj) = (i + (tx > 0.5) as i32, j + (ty > 0.5) as i32);
        (top + (bot - top) * ty, self.sites[(nj * self.nx + ni) as usize])
    }
}

/// Size of a plant of a species, from two hashes: (whole height, crown
/// radius), metres.
///
/// [sc-nature] Real sizes of grown trees (it was 4.5-9 m broadleaf and
/// 8-16 m conifers with crowns a third of their height: forests reached
/// half a real wood's height). Sources: EUFORGEN species sheets and RHS
/// plant data (pedunculate oak / beech 25-40 m, Norway spruce 30-50 m,
/// silver birch 15-25 m with a narrow 4-8 m crown), boreal spruce 15-25 m
/// (Burns & Honkala 1990, Silvics of North America), coconut 20-30 m
/// (Chan & Elevitch 2006), umbrella thorn (Vachellia tortilis) 4-15 m with
/// a flat crown 6-15 m across (Kew, Flora Zambesiaca), saguaro to 12-15 m,
/// stems 0.3-0.65 m across (US National Park Service, Saguaro NP), shrubs
/// 0.6-2.5 m. A closed stand grows tall with narrow crowns (0.25-0.4 x the
/// height across), a lone tree spreads (0.6-0.9 x; USDA Urban Tree
/// Database, McPherson et al. 2016). Each range includes younger trees,
/// drawn from the hashes. The flora scales the wood: taiga spruce stands
/// lower than a temperate one, the lava field's birch woods are 2-8 m
/// (Icelandic Forest Service).
fn size_of(flora: Flora, sp: Species, cover: Cover, a: f32, b: f32) -> (f32, f32) {
    let (forest, grove) = (cover == Cover::Forest, cover == Cover::Grove);
    let pick = |f: (f32, f32), g: (f32, f32), o: (f32, f32)| if forest { f } else if grove { g } else { o };
    let (h, r) = match sp {
        Species::Broadleaf | Species::Ball | Species::Oak | Species::Plane | Species::Fig | Species::Banyan => {
            let (h0, dh) = pick((16.0, 12.0), (14.0, 10.0), (10.0, 10.0));
            // [r34-trees] (fix pass 2) Crown radius over height: a closed
            // stand's 0.24-0.32 (crowns 0.5-0.65 x the height across), a
            // grove's 0.28-0.36, a lone tree's 0.32-0.42 (USDA Urban Tree
            // Database, McPherson et al. 2016; forest crown widths, Pretzsch
            // 2014). It was 0.13-0.2 in a forest: a 3-4 m crown on a 22 m
            // pole, the "lollipop" the review flagged.
            let (r0, dr) = pick((0.24, 0.08), (0.28, 0.08), (0.32, 0.1));
            let h = h0 + a * dh;
            // [r34-trees] Oaks, figs and banyans spread wider than the
            // limes and maples (a grown oak 0.8-1.2 x its height across,
            // RHS; a banyan's crown far wider than tall).
            let wide = match sp {
                Species::Oak | Species::Fig => 1.15,
                Species::Banyan => 1.35,
                _ => 1.0,
            };
            (h, h * (r0 + b * dr) * wide)
        }
        Species::Conifer => {
            let (h0, dh) = pick((18.0, 12.0), (14.0, 12.0), (10.0, 12.0));
            let h = h0 + a * dh;
            // Spruce and fir crowns 0.3-0.5 x the height across (EUFORGEN).
            (h, h * (if forest { 0.14 } else { 0.17 } + b * 0.07))
        }
        // A pine's crown is a flat-topped spread on its upper third, about
        // 0.4-0.55 x its height across.
        Species::Pine => {
            let (h0, dh) = pick((18.0, 12.0), (14.0, 12.0), (10.0, 12.0));
            let h = h0 + a * dh;
            (h, h * (0.2 + b * 0.07))
        }
        Species::Palm => (10.0 + a * 14.0, 0.0),
        Species::Birch => {
            let h = 12.0 + a * 10.0;
            (h, h * (0.17 + b * 0.06))
        }
        Species::Acacia => (5.0 + a * 7.0, 3.0 + b * 3.5),
        // [sc-nature] A snag is a dead tree of the stand, no taller than its
        // living trees (it loses its top as it decays): in dry country up
        // to the 12 m of the acacias and saguaros there (was 5-18 m, over
        // them), elsewhere 5-18 m under 20-30 m stands.
        Species::Dead if flora == Flora::Dry => (4.0 + a * 7.8, 0.0),
        Species::Dead => (5.0 + a * 13.0, 0.0),
        Species::Cactus => (3.0 + a * 9.0, 0.16 + b * 0.16),
        // [r34-trees] Joshua trees 4.5-12 m, arms reaching 1.5-4 m (US
        // National Park Service, Joshua Tree NP).
        Species::Yucca => (4.5 + a * 7.5, 1.5 + b * 2.5),
        Species::Bush => {
            let h = 0.6 + a * 1.9;
            (h, h * (0.5 + b * 0.4))
        }
    };
    let k = match (flora, sp) {
        (_, Species::Bush | Species::Cactus | Species::Acacia | Species::Yucca) => 1.0,
        (Flora::Conifers, _) => 0.8,
        (Flora::Moss, _) => 0.3,
        _ => 1.0,
    };
    (h * k, r * k)
}

/// The plant grid cell `(i, j)` grows, if any, with its rank for the cap
/// (bushes go first, then lone trees, so the forests stay closed).
fn cell_spot(field: &ForestField, seed: u64, inp: &ForestInput, coarse: &Coarse, i: i32, j: i32) -> Option<(f32, TreeSpot)> {
    let jit = Vec2::new(h01(seed, i, j, 1) - 0.5, h01(seed, i, j, 2) - 0.5) * (TREE_STEP * 0.9);
    let p = Vec2::splat(-inp.half) + (Vec2::new(i as f32, j as f32) + Vec2::splat(0.5)) * TREE_STEP + jit;
    let (d0, site) = coarse.sample(p);
    let pre = field.in_preserve(p);
    let mut d = d0 + (h01(seed, i, j, 3) - 0.5) * 0.08;
    if pre {
        d = d.max(PRESERVE_DENSITY);
    }
    let roll = h01(seed, i, j, 4);
    // Cheapest rejections first: most of the map is not a tree.
    let tc = Cover::of(d);
    let max_chance = tc.tree_chance() + (1.0 - tc.tree_chance()) * tc.bush_chance();
    if roll >= max_chance {
        return None;
    }
    // [r25-site] Bare ground, snow and dry beds with no tree cover in the
    // data grow nothing: not even the open land's lone trees.
    if !pre && field.wild.barren(p) {
        return None;
    }
    let cover = Cover::of(d);
    let tree = roll < cover.tree_chance();
    let bush = !tree && roll < cover.tree_chance() + (1.0 - cover.tree_chance()) * cover.bush_chance();
    if !tree && !bush {
        return None;
    }
    if site.water < 5.0 || !(inp.clear)(p) {
        return None;
    }
    let sp = if tree { species(field.flora, cover, &site, h01(seed, i, j, 5)) } else { Species::Bush };
    let (h, canopy) = size_of(field.flora, sp, cover, h01(seed, i, j, 6), h01(seed, i, j, 7));
    let mut spot = TreeSpot { p, y: (inp.draw_y)(p), species: sp, h, canopy, tint: h01(seed, i, j, 8), cover, burnt: false };
    if (inp.burnt)(p) && !burn_spot(&mut spot) {
        return None;
    }
    let rank = if !tree { 2.0 } else if cover < Cover::Grove { 1.0 } else { 0.0 };
    Some((rank + h01(seed, i, j, 9), spot))
}

/// [r36-trees] The one rule for a plant on burnt ground (the placement's
/// and the renderer's patch of newly burnt cells, `render/ground.rs`): a
/// tree stands as a charred snag a fifth shorter, a bush is gone (false).
/// A snag already burnt stays as it is.
pub fn burn_spot(s: &mut TreeSpot) -> bool {
    if s.burnt {
        return true;
    }
    if s.species == Species::Bush {
        return false;
    }
    s.species = Species::Dead;
    s.h *= 0.8;
    s.burnt = true;
    true
}

/// Every plant of the map's forests, scrub and lone trees.
pub fn forest_spots(field: &ForestField, seed: u64, inp: &ForestInput) -> Vec<TreeSpot> {
    let coarse = Coarse::build(field, inp);
    let n = (inp.half * 2.0 / TREE_STEP) as i32;
    let mut out: Vec<(f32, TreeSpot)> = Vec::new();
    for j in 0..n {
        for i in 0..n {
            out.extend(cell_spot(field, seed, inp, &coarse, i, j));
        }
    }
    if out.len() > field.max_trees {
        // Keep the lowest keys so clearing a cell changes little else.
        out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        out.truncate(field.max_trees);
    }
    out.into_iter().map(|(_, s)| s).collect()
}

/// [r34-trees] The plants [`forest_spots`] grows whose cells' points fall
/// in the box `lo..hi`, the same plants (the coarse density read from the
/// same lattice nodes; the map's cap on the number of plants aside): what
/// stood on a lot before it was built.
pub fn spots_in(field: &ForestField, seed: u64, inp: &ForestInput, lo: Vec2, hi: Vec2) -> Vec<TreeSpot> {
    let step = TREE_STEP * COARSE as f32;
    let n_coarse = (inp.half * 2.0 / step).ceil() as i32 + 3;
    let glo = -inp.half - step;
    let (ci0, cj0) = (((lo.x - glo) / step).floor() as i32 - 1, ((lo.y - glo) / step).floor() as i32 - 1);
    let (ci1, cj1) = (((hi.x - glo) / step).ceil() as i32 + 1, ((hi.y - glo) / step).ceil() as i32 + 1);
    let (ci0, cj0) = (ci0.clamp(0, n_coarse - 2), cj0.clamp(0, n_coarse - 2));
    let (ci1, cj1) = (ci1.clamp(ci0 + 1, n_coarse - 1), cj1.clamp(cj0 + 1, n_coarse - 1));
    let coarse = Coarse::window(field, inp, (ci0, cj0), (ci1 - ci0 + 1, cj1 - cj0 + 1), n_coarse);
    let n = (inp.half * 2.0 / TREE_STEP) as i32;
    let cell = |x: f32| ((x + inp.half) / TREE_STEP).floor() as i32;
    let (i0, j0) = ((cell(lo.x) - 1).max(0), (cell(lo.y) - 1).max(0));
    let (i1, j1) = ((cell(hi.x) + 1).min(n - 1), (cell(hi.y) + 1).min(n - 1));
    let mut out = Vec::new();
    for j in j0..=j1 {
        for i in i0..=i1 {
            if let Some((_, s)) = cell_spot(field, seed, inp, &coarse, i, j) {
                if s.p.x >= lo.x && s.p.x <= hi.x && s.p.y >= lo.y && s.p.y <= hi.y {
                    out.push(s);
                }
            }
        }
    }
    out
}

/// [r19-wild] Dense planting for one preserve (a nature park lot): spots
/// over `poly` at the preserve density with the climate's species, for a
/// park renderer that draws its own lot (the open-land pass skips zoned
/// land). `clear` keeps them off its paths and features. Heights are 0
/// (the park lifts its mesh onto the ground).
pub fn preserve_spots(poly: &[Vec2], seed: u64, flora: Flora, clear: &dyn Fn(Vec2) -> bool) -> Vec<TreeSpot> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let lo = poly.iter().copied().fold(Vec2::splat(f32::MAX), Vec2::min);
    let hi = poly.iter().copied().fold(Vec2::splat(f32::MIN), Vec2::max);
    let cover = Cover::of(PRESERVE_DENSITY);
    let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
    let mut out = Vec::new();
    let (ni, nj) = (((hi.x - lo.x) / TREE_STEP).ceil() as i32, ((hi.y - lo.y) / TREE_STEP).ceil() as i32);
    for j in 0..nj {
        for i in 0..ni {
            let (gi, gj) = ((lo.x / TREE_STEP).floor() as i32 + i, (lo.y / TREE_STEP).floor() as i32 + j);
            let jit = Vec2::new(h01(seed, gi, gj, 1) - 0.5, h01(seed, gi, gj, 2) - 0.5) * (TREE_STEP * 0.9);
            let p = Vec2::new(gi as f32 + 0.5, gj as f32 + 0.5) * TREE_STEP + jit;
            if !nd_sim::geom::point_in_polygon(p, poly) || !clear(p) {
                continue;
            }
            let roll = h01(seed, gi, gj, 4);
            let tree = roll < cover.tree_chance();
            if !tree && roll >= cover.tree_chance() + cover.bush_chance() * (1.0 - cover.tree_chance()) {
                continue;
            }
            let sp = if tree { species(flora, cover, &site, h01(seed, gi, gj, 5)) } else { Species::Bush };
            let (h, canopy) = size_of(flora, sp, cover, h01(seed, gi, gj, 6), h01(seed, gi, gj, 7));
            out.push(TreeSpot { p, y: 0.0, species: sp, h, canopy, tint: h01(seed, gi, gj, 8), cover, burnt: false });
        }
    }
    out
}

fn leaf_of(pal: &Palette, s: &TreeSpot) -> [f32; 3] {
    let t = s.tint;
    // [r43-land] Each tree's own green, drier or fresher as well as lighter
    // or darker than its neighbor's.
    let u = (t * 7.31 + 0.37).fract();
    match s.species {
        Species::Conifer => mul(pal.foliage, 0.55 + t * 0.3),
        Species::Birch => mul(mix(pal.foliage, [0.22, 0.26, 0.07], 0.35), 0.9 + t * 0.3),
        Species::Acacia => mul(mix(pal.foliage, pal.foliage_dry, 0.4), 0.85 + t * 0.3),
        Species::Bush => mul(mix(pal.foliage, pal.foliage_dry, t * 0.35), 0.75 + t * 0.35),
        Species::Cactus => mul(mix(pal.foliage, [0.10, 0.16, 0.08], 0.5), 0.9 + t * 0.2),
        _ => mul(mix(pal.foliage, pal.foliage_dry, u * u * 0.5), 0.62 + t * 0.5),
    }
}

const BIRCH_BARK: [f32; 3] = [0.58, 0.56, 0.52];

/// The bark a plant of the wild is drawn with.
fn bark_of(pal: &Palette, s: &TreeSpot) -> [f32; 3] {
    if s.burnt {
        return [0.07, 0.06, 0.055];
    }
    match s.species {
        Species::Birch => BIRCH_BARK,
        Species::Palm => mul(pal.bark, 1.4),
        Species::Dead => mul(pal.bark, 0.8),
        _ => pal.bark,
    }
}

/// [r36-trees] One of the instanced forest's tree models: a species drawn
/// at its reference height (`model_height`) with one of a few crown shapes
/// (crown radius over height, `shape_classes`), one of [`VARIANTS`] builds
/// (a different place hashed: lobes, lean, limbs), burnt or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModelKey {
    pub species: Species,
    pub variant: u8,
    pub shape: u8,
    pub burnt: bool,
}

/// How many builds of each species and shape the forest is drawn from.
pub const VARIANTS: u8 = 3;

/// [r36-trees] A forest plant as an instance of a model: which model, its
/// foot, its turn about the vertical, its scale (round, up, round) and the
/// leaf colour it is tinted to (the model's leaves are white).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub key: ModelKey,
    pub at: glam::Vec3,
    pub turn: f32,
    pub scale: glam::Vec3,
    pub leaf: [f32; 3],
}

/// The height a species' model is drawn at, metres.
fn model_height(sp: Species) -> f32 {
    match sp {
        Species::Conifer | Species::Pine => 22.0,
        Species::Birch | Species::Palm => 16.0,
        Species::Acacia | Species::Yucca => 8.0,
        Species::Dead => 11.0,
        Species::Cactus => 7.0,
        Species::Bush => 1.5,
        Species::Ball => 6.0,
        _ => 18.0,
    }
}

/// The crown shapes (crown radius over height) a species' models are drawn
/// with: a plant takes the nearest and is stretched round to its own.
fn shape_classes(sp: Species) -> &'static [f32] {
    match sp {
        Species::Acacia => &[0.4, 0.65, 0.95],
        Species::Conifer => &[0.15, 0.2, 0.25],
        Species::Pine => &[0.2, 0.26],
        Species::Birch => &[0.17, 0.22],
        Species::Bush => &[0.55, 0.75],
        Species::Yucca => &[0.25, 0.4],
        Species::Cactus => &[0.03, 0.06],
        Species::Palm | Species::Dead => &[0.0],
        _ => &[0.22, 0.3, 0.38, 0.48],
    }
}

/// [r36-trees] A forest plant as an instance ([`draw_model`] draws the
/// model): the same species, height, crown and colours as [`draw_tree`].
pub fn instance(pal: &Palette, s: &TreeSpot) -> Instance {
    let sp = s.species;
    let canopy = if matches!(sp, Species::Palm | Species::Dead) { 0.0 } else { s.canopy };
    let a = canopy / s.h.max(0.1);
    let classes = shape_classes(sp);
    let shape = classes.iter().enumerate().min_by(|x, y| (x.1 - a).abs().total_cmp(&(y.1 - a).abs())).map_or(0, |(i, _)| i);
    let class = classes[shape];
    let h = crate::hash::hash01_sin(s.p * 1.37 + Vec2::splat(0.31));
    let variant = ((h * VARIANTS as f32) as u8).min(VARIANTS - 1);
    let sy = s.h / model_height(sp);
    let sxz = if class > 0.0 { sy * (a / class) } else { sy };
    let turn = crate::hash::hash01_sin(s.p * 0.73 + Vec2::new(5.1, 2.3)) * std::f32::consts::TAU;
    Instance {
        key: ModelKey { species: sp, variant, shape: shape as u8, burnt: s.burnt },
        at: glam::Vec3::new(s.p.x, s.y - 0.1, s.p.y),
        turn,
        scale: glam::Vec3::new(sxz, sy, sxz),
        leaf: crate::trees::leaf_tint(sp, leaf_of(pal, s)),
    }
}

/// [r36-trees] Draw a model of the instanced forest at the origin: white
/// leaves (each instance is tinted to its own), the species' bark, a solid
/// core (a conifer's, a cactus's body) in the species' own leaf colour (it
/// is not tinted), the palette's snow.
pub fn draw_model(pal: &Palette, key: ModelKey) -> Geometry {
    let sp = key.species;
    let h = model_height(sp);
    let class = shape_classes(sp)[key.shape as usize % shape_classes(sp).len()];
    let canopy = match sp {
        Species::Palm | Species::Dead => 0.0,
        _ => class * h,
    };
    let w = Vec2::new(5000.0 + key.variant as f32 * 37.37 + key.shape as f32 * 11.13, 3000.0 + sp as u8 as f32 * 13.71);
    let spot = TreeSpot { p: w, y: 0.0, species: sp, h, canopy, tint: 0.5, cover: Cover::Forest, burnt: key.burnt };
    let mut g = Geometry::default();
    crate::trees::tree_tinted(&mut g, w, 0.0, sp, h, canopy, bark_of(pal, &spot), [1.0; 3]);
    let core = crate::trees::leaf_tint(sp, leaf_of(pal, &spot));
    for (s, m) in g.meshes_mut() {
        for p in m.positions.iter_mut() {
            p[0] -= w.x;
            p[2] -= w.y;
        }
        for a in m.aux.iter_mut() {
            a[0] -= w.x;
            a[1] -= w.y;
        }
        if s == crate::surface::Surface::Foliage {
            for c in m.colors.iter_mut() {
                for k in 0..3 {
                    c[k] *= core[k];
                }
            }
        }
    }
    crate::climate::snow_cover(&mut g, pal.snow);
    g
}

/// Draw one plant in full (near) detail ([`crate::trees::tree`]).
pub fn draw_tree(g: &mut Geometry, pal: &Palette, s: &TreeSpot) {
    let canopy = if matches!(s.species, Species::Palm | Species::Dead) { 0.0 } else { s.canopy };
    crate::trees::tree(g, s.p, s.y - 0.1, s.species, s.h, canopy, bark_of(pal, s), leaf_of(pal, s));
}

/// Draw one plant as a far-away silhouette ([`crate::trees::far`]): a
/// crown of a few triangles, no bushes.
pub fn draw_tree_far(g: &mut Geometry, pal: &Palette, s: &TreeSpot) {
    crate::trees::far(g, s.p, s.y - 0.1, s.species, s.h, s.canopy, bark_of(pal, s), leaf_of(pal, s));
}

/// Triangles of one plant of a species, (near, far): one sample drawn and
/// counted (for the render stats).
pub fn triangles_of(sp: Species) -> (usize, usize) {
    use std::sync::OnceLock;
    static TABLE: OnceLock<Vec<(Species, usize, usize)>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let pal = Palette::default();
        [Species::Broadleaf, Species::Oak, Species::Plane, Species::Fig, Species::Banyan, Species::Pine, Species::Yucca, Species::Conifer, Species::Palm, Species::Birch, Species::Acacia, Species::Dead, Species::Cactus, Species::Bush]
            .into_iter()
            .map(|sp| {
                let s = TreeSpot { p: Vec2::new(3.3, 7.1), y: 0.0, species: sp, h: 6.0, canopy: 3.0, tint: 0.5, cover: Cover::Grove, burnt: false };
                let (mut n, mut f) = (Geometry::default(), Geometry::default());
                draw_tree(&mut n, &pal, &s);
                n.flatten_detail();
                draw_tree_far(&mut f, &pal, &s);
                let tris = |g: &Geometry| g.iter().map(|(_, m)| m.indices.len() / 3).sum::<usize>();
                (sp, tris(&n), tris(&f))
            })
            .collect()
    });
    table.iter().find(|t| t.0 == sp).map_or((0, 0), |t| (t.1, t.2))
}

// ── the trees a built lot keeps ─────────────────────────────────────────────

/// [r34-trees] How far a kept tree's trunk stands from anything low built
/// or paved on its lot (a fence, a hedge, a path, the drive), metres.
/// [r34-trees] (fix pass 2) 0.3 m past [`Occupancy`]'s cells (which
/// stand up to 0.75 m proud of what they hold), was 0.8: a fence or a path
/// runs past a garden tree's trunk.
pub const KEEP_CLEAR: f32 = 0.3;
/// From anything standing to head height and more (a shed, a wall, a
/// car port). (Fix pass 2: 0.6 m, was 1.5.)
pub const KEEP_SHED: f32 = 0.6;
/// [r34-trees] The yard a builder clears round the house itself: no kept
/// tree's trunk within this of a structure over [`YARD_TALL`] m (a patio,
/// light for the rooms). (Fix pass 2: 2 m, was 3; a crown over the roof
/// is lifted clear of it instead of the tree being felled.)
pub const KEEP_YARD: f32 = 2.0;
const YARD_TALL: f32 = 2.5;
/// Under this a thing is low (a fence, a hedge, a bench, a car).
const LOW: f32 = 1.6;
/// [r34-trees] (fix pass 2) A kept crown's lowest point stands this far
/// over the roofs under it (a builder's crown lift, BS 3998:2010).
const ROOF_CLEAR: f32 = 0.8;

/// [r34-trees] Ground a drawn lot uses, on a 1 m grid over a box: every
/// triangle standing over 0.3 m (walls, roofs, sheds, fences, hedges) and
/// everything paved or decked at ground level (paths, the drive, a car
/// park, a pool), by how tall it stands: low (under 1.6 m), to head
/// height, or over [`YARD_TALL`] (the house), with the top of what is
/// built over each cell.
pub struct Occupancy {
    lo: Vec2,
    n: (i32, i32),
    /// 0 free, 1 low, 2 to head height, 3 tall.
    cells: Vec<u8>,
    /// The highest point of a tall thing over each cell (0 if none).
    tops: Vec<f32>,
    /// Lawn or bare earth is drawn there (something can grow in it).
    soft: Vec<bool>,
}

impl Occupancy {
    pub fn of(g: &Geometry, lo: Vec2, hi: Vec2) -> Occupancy {
        let n = (((hi.x - lo.x).ceil() as i32 + 1).clamp(1, 600), ((hi.y - lo.y).ceil() as i32 + 1).clamp(1, 600));
        let mut me = Occupancy { lo, n, cells: vec![0; (n.0 * n.1) as usize], tops: vec![0.0; (n.0 * n.1) as usize], soft: vec![false; (n.0 * n.1) as usize] };
        let mut layers: Vec<(crate::surface::Surface, &crate::mesh::MeshData)> = g.iter().collect();
        for lod in [crate::surface::Lod::Mid, crate::surface::Lod::Near, crate::surface::Lod::Close] {
            layers.extend(g.detail_iter(lod));
        }
        for (s, m) in layers {
            let ground_ok = matches!(s.base(), crate::surface::Surface::Foliage | crate::surface::Surface::Lawn | crate::surface::Surface::Dirt | crate::surface::Surface::Soil | crate::surface::Surface::Mulch);
            for t in m.indices.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
                let top = a[1].max(b[1]).max(c[1]);
                if top < 0.3 && ground_ok {
                    me.soften([a, b, c].map(|q| Vec2::new(q[0], q[2])));
                    continue;
                }
                // A garden tree's crown overhead mingles with a kept one's
                // (its trunk, wood, keeps them apart); a hedge is low.
                let foliage = s.base() == crate::surface::Surface::Foliage;
                if foliage && a[1].min(b[1]).min(c[1]) > LOW {
                    continue;
                }
                let v = if foliage { 1 } else if top > YARD_TALL { 3 } else if top > LOW { 2 } else { 1 };
                me.raster([Vec2::new(a[0], a[2]), Vec2::new(b[0], b[2]), Vec2::new(c[0], c[2])], v, top);
            }
        }
        me
    }

    fn soften(&mut self, t: [Vec2; 3]) {
        let lo = t[0].min(t[1]).min(t[2]) - self.lo;
        let hi = t[0].max(t[1]).max(t[2]) - self.lo;
        let side = (t[1] - t[0]).perp_dot(t[2] - t[0]).signum();
        for j in (lo.y.floor() as i32).max(0)..=(hi.y.floor() as i32).min(self.n.1 - 1) {
            for i in (lo.x.floor() as i32).max(0)..=(hi.x.floor() as i32).min(self.n.0 - 1) {
                let p = self.lo + Vec2::new(i as f32 + 0.5, j as f32 + 0.5);
                if (0..3).all(|k| (t[(k + 1) % 3] - t[k]).perp_dot(p - t[k]) * side >= 0.0) {
                    self.soft[(j * self.n.0 + i) as usize] = true;
                }
            }
        }
    }

    /// Is there lawn or earth at `p` with nothing on it?
    pub fn open_soil(&self, p: Vec2) -> bool {
        let q = p - self.lo;
        let (i, j) = (q.x.floor() as i32, q.y.floor() as i32);
        i >= 0 && j >= 0 && i < self.n.0 && j < self.n.1 && {
            let k = (j * self.n.0 + i) as usize;
            self.soft[k] && self.cells[k] == 0
        }
    }

    fn raster(&mut self, t: [Vec2; 3], v: u8, top: f32) {
        let lo = t[0].min(t[1]).min(t[2]) - self.lo;
        let hi = t[0].max(t[1]).max(t[2]) - self.lo;
        let (i0, j0) = ((lo.x.floor() as i32).max(0), (lo.y.floor() as i32).max(0));
        let (i1, j1) = ((hi.x.floor() as i32).min(self.n.0 - 1), (hi.y.floor() as i32).min(self.n.1 - 1));
        let area = (t[1] - t[0]).perp_dot(t[2] - t[0]);
        for j in j0..=j1 {
            for i in i0..=i1 {
                // A cell is used when the triangle covers its middle, or the
                // triangle is thinner than a cell (a fence, a pole).
                let p = self.lo + Vec2::new(i as f32 + 0.5, j as f32 + 0.5);
                let inside = if area.abs() < 0.5 {
                    true
                } else {
                    let e = |a: Vec2, b: Vec2| (b - a).perp_dot(p - a) * area.signum() >= -0.75 * (b - a).length();
                    e(t[0], t[1]) && e(t[1], t[2]) && e(t[2], t[0])
                };
                if inside {
                    let k = (j * self.n.0 + i) as usize;
                    self.cells[k] = self.cells[k].max(v);
                    if v == 3 {
                        self.tops[k] = self.tops[k].max(top);
                    }
                }
            }
        }
    }

    /// The distance from `p` to the nearest used cell, the nearest one to
    /// head height or taller and the nearest tall one, looked for out to
    /// `reach` m.
    pub fn clearance(&self, p: Vec2, reach: f32) -> (f32, f32, f32) {
        let q = p - self.lo;
        let r = reach.ceil() as i32;
        let (ci, cj) = (q.x.floor() as i32, q.y.floor() as i32);
        let (mut any, mut mid, mut tall) = (reach, reach, reach);
        for j in (cj - r).max(0)..=(cj + r).min(self.n.1 - 1) {
            for i in (ci - r).max(0)..=(ci + r).min(self.n.0 - 1) {
                let v = self.cells[(j * self.n.0 + i) as usize];
                if v == 0 {
                    continue;
                }
                let c = Vec2::new(i as f32 + 0.5, j as f32 + 0.5);
                let d = (c.distance(q) - 0.5).max(0.0);
                any = any.min(d);
                if v >= 2 {
                    mid = mid.min(d);
                }
                if v == 3 {
                    tall = tall.min(d);
                }
            }
        }
        (any, mid, tall)
    }

    /// [r34-trees] (fix pass 2) The highest roof or wall within `reach` m
    /// of `p` (0 if none): what a kept crown there is lifted over.
    pub fn top_within(&self, p: Vec2, reach: f32) -> f32 {
        let q = p - self.lo;
        let r = reach.ceil() as i32;
        let (ci, cj) = (q.x.floor() as i32, q.y.floor() as i32);
        let mut top = 0.0f32;
        for j in (cj - r).max(0)..=(cj + r).min(self.n.1 - 1) {
            for i in (ci - r).max(0)..=(ci + r).min(self.n.0 - 1) {
                let k = (j * self.n.0 + i) as usize;
                if self.cells[k] == 3 && (Vec2::new(i as f32 + 0.5, j as f32 + 0.5).distance(q) - 0.5) < reach {
                    top = top.max(self.tops[k]);
                }
            }
        }
        top
    }
}

/// [r34-trees] (fix pass 2) The wild trees a built lot's development keeps,
/// chosen before the lot is laid out: the trees the open land grew over
/// `poly` ([`spots_in`], the same trees the lot stood in before it was
/// built), a `keep` share of them (a hash of each tree's place: the same
/// ones stay as the dial turns up), no bushes. The lot's style lays its
/// garden out round them (`Extras::kept_trees`); [`draw_kept`] then draws
/// those the house, its yard and drive left standing.
pub fn kept_spots(field: &ForestField, seed: u64, inp: &ForestInput, poly: &[Vec2], keep: f32) -> Vec<TreeSpot> {
    if keep <= 0.005 || poly.len() < 3 {
        return Vec::new();
    }
    let lo = poly.iter().copied().fold(Vec2::splat(f32::MAX), Vec2::min);
    let hi = poly.iter().copied().fold(Vec2::splat(f32::MIN), Vec2::max);
    spots_in(field, seed, inp, lo, hi)
        .into_iter()
        .filter(|s| s.species != Species::Bush && nd_sim::geom::point_in_polygon(s.p, poly) && crate::hash::hash01_sin(s.p * 1.37 + Vec2::splat(0.71)) < keep)
        .collect()
}

/// [r34-trees] Draw into a built lot's geometry `g` (drawn on its pad at
/// height 0) the kept wild trees ([`kept_spots`]) its house, yard and
/// drive left standing: trunks [`KEEP_CLEAR`] from anything paved or low,
/// [`KEEP_SHED`] from a shed or a wall and [`KEEP_YARD`] from the house.
/// A crown that would reach a roof is lifted over it (its lowest point
/// [`ROOF_CLEAR`] over the roofs under it, as a builder crown-lifts a tree
/// by a house) when the tree is tall enough, else cut back off the walls.
/// Returns how many it drew.
pub fn draw_kept(g: &mut Geometry, pal: &Palette, spots: &[TreeSpot], poly: &[Vec2]) -> usize {
    if spots.is_empty() || poly.len() < 3 {
        return 0;
    }
    let lo = poly.iter().copied().fold(Vec2::splat(f32::MAX), Vec2::min);
    let hi = poly.iter().copied().fold(Vec2::splat(f32::MIN), Vec2::max);
    let occ = Occupancy::of(g, lo - Vec2::splat(1.0), hi + Vec2::splat(1.0));
    let mut n = 0;
    for s in spots {
        let mut s = *s;
        let (any, mid, tall) = occ.clearance(s.p, KEEP_YARD + 10.0);
        if any < KEEP_CLEAR || mid < KEEP_SHED || tall < KEEP_YARD {
            continue;
        }
        s.y = 0.0;
        // No more than 2 m over the lot's edge (the street's headroom, a
        // neighbour's roof: this lot does not see them).
        s.canopy = s.canopy.min(crate::buildings::parts::distance_to_boundary(s.p, poly) + 2.0);
        if s.species.is_lobed() && !s.burnt {
            let reach = s.canopy * crate::trees::CROWN_REACH + 0.5;
            if tall < reach {
                let roof = occ.top_within(s.p, reach);
                let base = crate::trees::crown_base(s.species, s.h, s.canopy);
                if base < roof + ROOF_CLEAR {
                    let lift = roof + ROOF_CLEAR;
                    if s.h - lift >= (0.3 * s.h).max(2.5) {
                        // Lifted over the roof: the crown keeps its spread.
                        crate::trees::pruned(g, s.p, 0.0, s.species, s.h, s.canopy, Vec2::ZERO, lift, bark_of(pal, &s), leaf_of(pal, &s));
                        n += 1;
                        continue;
                    }
                    // Too short to lift: cut back off the walls.
                    let room = tall - 0.5;
                    if room < 1.2 {
                        continue;
                    }
                    s.canopy = s.canopy.min(room);
                }
            }
        } else if !matches!(s.species, Species::Palm | Species::Dead | Species::Cactus | Species::Yucca) {
            // A conifer's skirt off the walls.
            let room = tall - 0.5;
            if room < 1.2 {
                continue;
            }
            s.canopy = s.canopy.min(room);
        }
        draw_tree(g, pal, &s);
        n += 1;
    }
    n
}

/// [r43-land] The most trees and shrubs [`plant_yard`] adds to one lot.
const YARD_TREES: usize = 7;
const YARD_SHRUBS: usize = 14;
/// A yard's own tree stands this far from the house, so it hides neither its
/// windows nor its signs; by a street only shrubs grow, under 0.9 m, so a
/// driver at the corner sees over them.
const YARD_OFF_HOUSE: f32 = 3.2;
const YARD_OFF_STREET: f32 = 4.0;

/// [r43-land] Plant the open soil a low building's lot has left (its lawn
/// and beds, never its paving, drive or paths): trees where there is room
/// for a whole crown inside the lot, shrubs in what is left. `streets` are the
/// lot's edges on a street. Drawn only; every pick is a hash of its place.
/// Returns how many trees and shrubs.
pub fn plant_yard(g: &mut Geometry, pal: &Palette, poly: &[Vec2], streets: &[[Vec2; 2]]) -> (usize, usize) {
    let share = match pal.flora {
        Flora::Palms => 0.62,
        Flora::Leafy => 0.55,
        Flora::Conifers => 0.36,
        Flora::Moss | Flora::Dry => 0.20,
    };
    if poly.len() < 3 {
        return (0, 0);
    }
    let lo = poly.iter().copied().fold(Vec2::splat(f32::MAX), Vec2::min);
    let hi = poly.iter().copied().fold(Vec2::splat(f32::MIN), Vec2::max);
    if (hi - lo).max_element() > 150.0 {
        return (0, 0);
    }
    let occ = Occupancy::of(g, lo - Vec2::splat(1.0), hi + Vec2::splat(1.0));
    // Trees already there (their trunks and crowns are not on the grid).
    let mut placed: Vec<(Vec2, f32)> = Vec::new();
    let (mut trees, mut shrubs) = (0, 0);
    let to_street = |p: Vec2| streets.iter().map(|[a, b]| nd_sim::roads::project_on_segment(p, *a, *b).1.distance(p)).fold(f32::MAX, f32::min);
    let soil = |p: Vec2, r: f32| occ.open_soil(p) && [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].iter().all(|d| occ.open_soil(p + *d * r));
    for (step, salt) in [(4.5f32, 0xD1u64), (2.4, 0xD2)] {
        let tree = salt == 0xD1;
        let (i0, j0) = ((lo.x / step).floor() as i32, (lo.y / step).floor() as i32);
        let (i1, j1) = ((hi.x / step).ceil() as i32, (hi.y / step).ceil() as i32);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let r = |k: u64| h01(salt, i, j, k);
                if r(0) > share || if tree { trees >= YARD_TREES } else { shrubs >= YARD_SHRUBS } {
                    continue;
                }
                let p = (Vec2::new(i as f32, j as f32) + Vec2::new(r(1), r(2))) * step;
                if !nd_sim::geom::point_in_polygon(p, poly) || !soil(p, 0.9) {
                    continue;
                }
                let edge = crate::buildings::parts::distance_to_boundary(p, poly);
                let street = to_street(p);
                let (any, mid, tall) = occ.clearance(p, 8.0);
                let gap = placed.iter().map(|(q, c)| q.distance(p) - c).fold(f32::MAX, f32::min);
                if tree {
                    // The crown inside the lot, off the house and its
                    // neighbors' crowns.
                    let room = (edge - 0.3).min(tall - 1.4).min(gap - 0.6);
                    if any < 0.9 || mid < 1.2 || tall < YARD_OFF_HOUSE || street < YARD_OFF_STREET || room < 1.3 {
                        continue;
                    }
                    let canopy = room.min(1.6 + 1.6 * r(3));
                    let h = (canopy * (2.7 + 0.8 * r(4))).clamp(4.2, 9.5);
                    crate::trees::climate_tree(g, pal, p, h, canopy, mul(pal.foliage, 0.72 + 0.36 * r(5)));
                    placed.push((p, canopy));
                    trees += 1;
                } else {
                    let c = 0.45 + 0.4 * r(3);
                    if any < 0.5 || tall < 0.9 || edge < c + 0.1 || gap < 0.2 {
                        continue;
                    }
                    let h = if street < YARD_OFF_STREET + 2.0 { 0.5 + 0.35 * r(4) } else { 0.8 + 0.9 * r(4) };
                    crate::trees::tree(g, p, 0.0, Species::Bush, h, c, pal.bark, mul(mix(pal.foliage, pal.foliage_dry, 0.5 * r(6)), 0.62 + 0.4 * r(5)));
                    placed.push((p, c));
                    shrubs += 1;
                }
            }
        }
    }
    (trees, shrubs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r43-land] A yard's plants stand in its open soil: none on paving,
    /// none tall by a street, no crown over the lot's edge or on the house.
    #[test]
    fn a_yard_is_planted_in_its_own_soil() {
        use crate::color::rgba;
        use crate::surface::Surface;
        let poly = [Vec2::ZERO, Vec2::new(40.0, 0.0), Vec2::new(40.0, 40.0), Vec2::new(0.0, 40.0)];
        let mut g = Geometry::default();
        let quad = |g: &mut Geometry, s: Surface, a: Vec2, b: Vec2, y: f32| {
            let v = |x: f32, z: f32| glam::Vec3::new(x, y, z);
            g.part(s).quad_facing([v(a.x, a.y), v(b.x, a.y), v(b.x, b.y), v(a.x, b.y)], glam::Vec3::Y, rgba([0.2; 3]));
        };
        quad(&mut g, Surface::Lawn, Vec2::ZERO, Vec2::splat(40.0), 0.02);
        quad(&mut g, Surface::Pavers, Vec2::new(4.0, 0.0), Vec2::new(8.0, 40.0), 0.04);
        g.part(Surface::Brick).boxed(glam::Vec3::new(26.0, 3.0, 14.0), glam::Vec3::new(10.0, 6.0, 8.0), 0.0, rgba([0.3; 3]));
        let mut before = g.clone();
        let streets = [[poly[0], poly[1]]];
        let pal = Palette { flora: Flora::Leafy, ..Palette::default() };
        let (trees, shrubs) = plant_yard(&mut g, &pal, &poly, &streets);
        assert!(trees >= 3 && shrubs >= 6, "{trees} trees, {shrubs} shrubs");
        g.flatten_detail();
        before.flatten_detail();
        for (s, m) in g.iter() {
            let from = before.get(s).positions.len();
            for q in &m.positions[from..] {
                let p = Vec2::new(q[0], q[2]);
                assert!(p.x > -0.6 && p.y > -0.6 && p.x < 40.6 && p.y < 40.6, "{s:?} over the lot's edge at {p}");
                assert!(p.y > 1.0 || q[1] < 1.6, "tall by the street: {q:?}");
                assert!(!(p.x > 21.0 && p.x < 31.0 && p.y > 10.0 && p.y < 18.0), "in the house at {p}");
            }
            if s == Surface::Bark {
                assert!(m.positions[from..].iter().filter(|q| q[1] < 0.2).all(|q| !(4.0..8.0).contains(&q[0])), "a trunk on the paving");
            }
        }
        let mut again = Geometry::default();
        quad(&mut again, Surface::Pavers, Vec2::ZERO, Vec2::splat(40.0), 0.02);
        assert_eq!(plant_yard(&mut again, &pal, &poly, &streets), (0, 0), "a paved lot");
    }

    /// [r44-tidy] A yard's own trees stand well off the house: no trunk
    /// within 3 m of its walls (the rule is 3.2 m; a trunk is not a point),
    /// and some near enough to show that the rule is what keeps them there.
    #[test]
    fn yard_trees_keep_off_the_house() {
        use crate::color::rgba;
        use crate::surface::Surface;
        let pal = Palette { flora: Flora::Leafy, ..Palette::default() };
        let mut nearest: Vec<f32> = Vec::new();
        for k in 0..40 {
            let lo = Vec2::new(k as f32 * 53.0, k as f32 * 31.0);
            let poly = [lo, lo + Vec2::new(26.0, 0.0), lo + Vec2::new(26.0, 26.0), lo + Vec2::new(0.0, 26.0)];
            let mut g = Geometry::default();
            let v = |x: f32, z: f32| glam::Vec3::new(lo.x + x, 0.02, lo.y + z);
            g.part(Surface::Lawn).quad_facing([v(0.0, 0.0), v(26.0, 0.0), v(26.0, 26.0), v(0.0, 26.0)], glam::Vec3::Y, rgba([0.2; 3]));
            g.part(Surface::Brick).boxed(glam::Vec3::new(lo.x + 13.0, 3.0, lo.y + 13.0), glam::Vec3::new(8.0, 6.0, 8.0), 0.0, rgba([0.3; 3]));
            let bark = g.get(Surface::Bark).positions.len();
            plant_yard(&mut g, &pal, &poly, &[]);
            g.flatten_detail();
            for q in g.get(Surface::Bark).positions[bark..].iter().filter(|q| q[1] < 0.2) {
                let d = (Vec2::new(q[0], q[2]) - lo - Vec2::splat(13.0)).abs() - Vec2::splat(4.0);
                nearest.push(d.max(Vec2::ZERO).length());
            }
        }
        let least = nearest.iter().copied().fold(f32::MAX, f32::min);
        assert!(least > 3.0, "a trunk {least:.2} m from the house");
        assert!(least < 4.5, "no tree near a house ({least:.2} m): no proof");
    }

    /// [r43-land] Hill feet and hollows are wooded where the climate has
    /// woods; level ground and crests keep the sim's own field.
    #[test]
    fn woods_gather_at_the_foot_of_a_slope() {
        let site = |slope: f32, relief: f32| Site { height: 30.0, water: 400.0, slope, relief };
        for f in [Flora::Leafy, Flora::Palms, Flora::Conifers] {
            assert!(foot_wood(f, &site(0.3, -4.0)) > 0.2, "{f:?}");
            assert_eq!(foot_wood(f, &site(0.0, -4.0)), 0.0);
            assert_eq!(foot_wood(f, &site(0.3, 1.0)), 0.0);
        }
        assert!(foot_wood(Flora::Dry, &site(0.3, -4.0)) < 0.1);
    }

    fn flat_ground(_: Vec2) -> (f32, f32) {
        (0.0, 1e4)
    }

    fn run(seed: u64, flora: Flora, clear: &dyn Fn(Vec2) -> bool) -> Vec<TreeSpot> {
        let field = ForestField::new(seed, flora);
        let inp = ForestInput { half: 900.0, ground: &flat_ground, draw_y: &|_| 0.0, clear, burnt: &|_| false };
        forest_spots(&field, seed, &inp)
    }

    /// [r25-site] On a real site the forest stands where the data's tree
    /// cover says, held down by the land cover; without cover data the
    /// generated forest is as it was.
    #[test]
    fn a_sites_forest_follows_its_tree_cover() {
        use nd_sim::landscape::{LandClass, SiteCover};
        // West: closed forest. Middle: fields the data calls half treed.
        // East: bare ground. Far east: no data (off the site).
        let cover: CoverFn = std::sync::Arc::new(|p: Vec2| {
            if p.x > 700.0 {
                None
            } else if p.x < -300.0 {
                Some(SiteCover { class: LandClass::Trees, tree: 0.9 })
            } else if p.x < 300.0 {
                Some(SiteCover { class: LandClass::Crops, tree: 0.5 })
            } else {
                Some(SiteCover { class: LandClass::Bare, tree: 0.0 })
            }
        });
        let field = ForestField::new(5, Flora::Leafy).with_cover(Some(cover), site_tree_cap(900.0));
        let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        for k in 0..40 {
            let y = k as f32 * 40.0 - 800.0;
            assert!(field.density(Vec2::new(-600.0, y), &site) > 0.85, "closed forest");
            assert!(field.density(Vec2::new(0.0, y), &site) <= LandClass::Crops.tree_cap(), "fields stay fields");
            assert_eq!(field.density(Vec2::new(500.0, y), &site), 0.0, "bare ground");
        }
        let inp = ForestInput { half: 900.0, ground: &flat_ground, draw_y: &|_| 0.0, clear: &|_| true, burnt: &|_| false };
        let spots = forest_spots(&field, 5, &inp);
        let count = |lo: f32, hi: f32| spots.iter().filter(|s| s.p.x >= lo && s.p.x < hi && s.species != Species::Bush).count();
        let (forest, fields, bare) = (count(-900.0, -300.0), count(-300.0, 300.0), count(300.0, 700.0));
        assert!(forest > 2000, "a closed forest on the west third: {forest}");
        assert!(fields * 8 < forest, "few trees in the fields: {fields} against {forest}");
        assert_eq!(bare, 0, "none on bare ground");
        assert_eq!(spots, forest_spots(&field, 5, &inp), "the same forest every time");
        // The cap grows with the land but stays bounded.
        assert_eq!(site_tree_cap(600.0), MAX_TREES);
        assert!(site_tree_cap(7800.0) > MAX_TREES && site_tree_cap(7800.0) <= MAX_SITE_TREES);
        assert!(site_tree_cap(1e6) <= MAX_SITE_TREES);
        // No cover data: the field is the generated one, unchanged.
        let plain = ForestField::new(5, Flora::Leafy);
        let none = ForestField::new(5, Flora::Leafy).with_cover(None, MAX_TREES);
        for k in 0..60 {
            let p = Vec2::new((k * 37 % 1700) as f32 - 850.0, (k * 91 % 1700) as f32 - 850.0);
            assert_eq!(plain.density(p, &site), none.density(p, &site));
        }
        assert_eq!(plain.max_trees(), MAX_TREES);
    }

    #[test]
    fn density_is_deterministic_per_seed() {
        let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        let a = ForestField::new(7, Flora::Leafy);
        let b = ForestField::new(7, Flora::Leafy);
        let c = ForestField::new(8, Flora::Leafy);
        let pts: Vec<Vec2> = (0..200).map(|k| Vec2::new((k * 37 % 1700) as f32 - 850.0, (k * 91 % 1700) as f32 - 850.0)).collect();
        let da: Vec<f32> = pts.iter().map(|p| a.density(*p, &site)).collect();
        let db: Vec<f32> = pts.iter().map(|p| b.density(*p, &site)).collect();
        let dc: Vec<f32> = pts.iter().map(|p| c.density(*p, &site)).collect();
        assert_eq!(da, db);
        assert_ne!(da, dc, "another seed, another forest");
        assert_eq!(run(5, Flora::Leafy, &|_| true), run(5, Flora::Leafy, &|_| true));
    }

    #[test]
    fn a_temperate_map_has_forest_groves_and_meadow() {
        let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        let f = ForestField::new(11, Flora::Leafy);
        let mut count = std::collections::BTreeMap::new();
        let n = 60;
        for j in 0..n {
            for i in 0..n {
                let p = Vec2::new(i as f32 * 30.0 - 900.0, j as f32 * 30.0 - 900.0);
                *count.entry(Cover::of(f.density(p, &site))).or_insert(0) += 1;
            }
        }
        let share = |c: Cover| *count.get(&c).unwrap_or(&0) as f32 / (n * n) as f32;
        println!("{count:?}");
        let mut q: Vec<f32> = (0..n * n).map(|k| f.noise(Vec2::new((k % n) as f32 * 30.0 - 900.0, (k / n) as f32 * 30.0 - 900.0))).collect();
        q.sort_by(f32::total_cmp);
        println!("noise quantiles 10/30/50/70/90: {:?}", [q[q.len() / 10], q[q.len() * 3 / 10], q[q.len() / 2], q[q.len() * 7 / 10], q[q.len() * 9 / 10]]);
        assert!(share(Cover::Forest) > 0.08, "real forests: {count:?}");
        assert!(share(Cover::Grove) + share(Cover::Scattered) > 0.1, "groves and scattered trees: {count:?}");
        assert!(share(Cover::Open) > 0.15, "open meadow: {count:?}");
    }

    #[test]
    fn nothing_grows_where_it_is_not_clear() {
        // A road along x = 0 and a zoned block.
        let clear = |p: Vec2| p.x.abs() > 12.0 && !(p.x > 100.0 && p.x < 300.0 && p.y > 100.0 && p.y < 300.0);
        let spots = run(3, Flora::Leafy, &clear);
        assert!(spots.len() > 2000, "{} trees", spots.len());
        assert!(spots.iter().all(|s| clear(s.p)));
        assert!(spots.len() <= MAX_TREES);
    }

    #[test]
    fn the_desert_grows_less_and_the_banks_more() {
        let leafy = run(4, Flora::Leafy, &|_| true).iter().filter(|s| s.species != Species::Bush).count();
        let dry = run(4, Flora::Dry, &|_| true).iter().filter(|s| s.species != Species::Bush).count();
        assert!(dry * 2 < leafy, "desert {dry} vs temperate {leafy}");
        let f = ForestField::new(4, Flora::Dry);
        let p = Vec2::new(10.0, 20.0);
        let dry_site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        let bank = Site { water: 10.0, ..dry_site };
        assert!(f.density(p, &bank) > f.density(p, &dry_site) + 0.3, "an oasis");
    }

    #[test]
    fn a_preserve_is_planted_densest() {
        let poly = vec![Vec2::new(-200.0, -200.0), Vec2::new(0.0, -200.0), Vec2::new(0.0, 0.0), Vec2::new(-200.0, 0.0)];
        let field = ForestField::new(9, Flora::Leafy).with_preserves([poly.clone()]);
        let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        assert!(field.density(Vec2::new(-100.0, -100.0), &site) >= PRESERVE_DENSITY);
        let inp = ForestInput { half: 900.0, ground: &flat_ground, draw_y: &|_| 0.0, clear: &|_| true, burnt: &|_| false };
        let spots = forest_spots(&field, 9, &inp);
        let inside = spots.iter().filter(|s| s.species != Species::Bush && nd_sim::geom::point_in_polygon(s.p, &poly)).count() as f32 / (200.0 * 200.0);
        let all = spots.iter().filter(|s| s.species != Species::Bush).count() as f32 / (1800.0 * 1800.0);
        assert!(inside > all * 2.0, "preserve {inside} vs map {all}");
        let ps = preserve_spots(&poly, 9, Flora::Leafy, &|_| true);
        assert!(ps.len() as f32 / (200.0 * 200.0) > all * 2.0);
        assert!(ps.iter().all(|s| nd_sim::geom::point_in_polygon(s.p, &poly)));
    }

    /// [r34-trees] (fix pass 2) Houses in the woods: in a closed forest a
    /// Garden Suburb house (the Quiet Acres look) and a Suburb house keep
    /// none of their trees at 0 %, some at 50 %, and at 100 % several per
    /// lot, the garden laid out round them (no planted tree, shed, bed or
    /// washing line on a kept one); no kept trunk stands in the house. The
    /// counts print with `--nocapture` (the "dresser unaware" row is the
    /// same lots laid out as before, trees fitted into what is left).
    #[test]
    fn house_lots_keep_their_trees_by_the_dial() {
        use crate::buildings::sweep_tests::{lot_of, rect};
        use crate::buildings::{generate_styled_extras, BuildingRules, Extras, Style};
        use nd_sim::{LandUse, Tier};
        let rules = BuildingRules::default();
        let pal = Palette::default();
        let wood = vec![Vec2::new(-600.0, 0.0), Vec2::new(600.0, 0.0), Vec2::new(600.0, 200.0), Vec2::new(-600.0, 200.0)];
        let field = ForestField::new(11, Flora::Leafy).with_preserves([wood]);
        let inp = ForestInput { half: 900.0, ground: &flat_ground, draw_y: &|_| 0.0, clear: &|_| true, burnt: &|_| false };
        let lots: Vec<_> = (0..24).map(|k| lot_of(&rect(20.0, 30.0), 0.0, Vec2::new(-500.0 + k as f32 * 37.0, 60.0))).collect();
        for (style, look) in [(Style::GardenHouse, Some(nd_sim::districts::Look::Garden)), (Style::Suburb, None)] {
            let mut per = Vec::new();
            for (keep, aware) in [(0.0f32, true), (0.5, true), (1.0, false), (1.0, true)] {
                let (mut kept_n, mut wild) = (0usize, 0usize);
                for (k, lot) in lots.iter().enumerate() {
                    wild += kept_spots(&field, 11, &inp, &lot.polygon, 1.0).len();
                    let kept = kept_spots(&field, 11, &inp, &lot.polygon, keep);
                    let pts: Vec<Vec2> = kept.iter().map(|s| s.p).collect();
                    let ex = Extras { look, kept_trees: if aware { &pts } else { &[] }, keep_trees: keep, ..Extras::default() };
                    let mut g = generate_styled_extras(lot, LandUse::Residential, 2, Tier::Mid, 0.9, 40 + k as u64, style, &rules, &pal, &ex);
                    kept_n += draw_kept(&mut g, &pal, &kept, &lot.polygon);
                }
                let mean = kept_n as f32 / lots.len() as f32;
                println!("{style:?} keep {keep} {}: {kept_n} trees kept on {} lots ({mean:.1} a lot) of {wild} wild trees", if aware { "laid out round them" } else { "dresser unaware" }, lots.len());
                per.push(mean);
            }
            assert_eq!(per[0], 0.0, "{style:?}: 0 % keeps none");
            assert!(per[1] > 0.5 && per[1] < per[3], "{style:?}: 50 % keeps some: {per:?}");
            assert!(per[3] >= 2.5, "{style:?}: 100 % keeps several a lot: {per:?}");
            assert!(per[3] > per[2], "{style:?}: laying the garden out round them keeps more: {per:?}");
        }
    }

    #[test]
    fn species_follow_the_climate() {
        let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        let kinds = |fl: Flora| (0..100).map(|k| species(fl, Cover::Forest, &site, k as f32 / 100.0)).collect::<Vec<_>>();
        assert!(kinds(Flora::Conifers).iter().filter(|s| matches!(**s, Species::Conifer | Species::Pine)).count() > 70);
        assert!(kinds(Flora::Leafy).iter().any(|s| *s == Species::Oak));
        assert!(kinds(Flora::Dry).iter().any(|s| *s == Species::Yucca));
        assert!(kinds(Flora::Dry).iter().any(|s| *s == Species::Cactus));
        assert!(kinds(Flora::Palms).iter().any(|s| *s == Species::Palm));
        let coast = Site { water: 20.0, ..site };
        assert!((0..100).filter(|k| species(Flora::Palms, Cover::Grove, &coast, *k as f32 / 100.0) == Species::Palm).count() > 60);
    }

    /// [r36-trees] An instance stands where the plant does, as tall and as
    /// wide as it (its model's height and crown scaled), and the model is
    /// drawn about its own foot (its plant at the origin).
    #[test]
    fn instances_match_their_plants() {
        let pal = Palette::default();
        for sp in [Species::Broadleaf, Species::Oak, Species::Conifer, Species::Birch, Species::Palm, Species::Bush, Species::Acacia, Species::Dead] {
            for (k, (h, c)) in [(9.0f32, 2.6f32), (21.0, 6.1), (14.0, 3.2)].into_iter().enumerate() {
                let (h, c) = if sp == Species::Bush { (h / 9.0, c / 4.0) } else { (h, c) };
                let s = TreeSpot { p: Vec2::new(31.7 * k as f32 - 12.0, 8.3), y: 3.0, species: sp, h, canopy: c, tint: 0.4, cover: Cover::Grove, burnt: false };
                let inst = instance(&pal, &s);
                assert_eq!((inst.at.x, inst.at.z), (s.p.x, s.p.y));
                let g = draw_model(&pal, inst.key);
                let (mut top, mut wide) = (0.0f32, 0.0f32);
                let mut g = g;
                for (surf, m) in g.meshes_mut() {
                    for (i, p) in m.positions.iter().enumerate() {
                        top = top.max(p[1]);
                        if surf == crate::surface::Surface::Leaves {
                            wide = wide.max((p[0] * p[0] + p[2] * p[2]).sqrt());
                            assert!(m.aux[i][0].abs() < 1e-3 && m.aux[i][1].abs() < 1e-3, "{sp:?}: model's plant off the origin");
                        }
                    }
                }
                let drawn_h = top * inst.scale.y;
                assert!((drawn_h - h).abs() < h * 0.25 + 0.6, "{sp:?}: drawn {drawn_h} for {h}");
                if !matches!(sp, Species::Palm | Species::Dead | Species::Conifer) {
                    let drawn_w = wide * inst.scale.x;
                    assert!(drawn_w > c * 0.6 && drawn_w < c * 1.9 + 0.5, "{sp:?}: crown {drawn_w} for {c}");
                }
            }
        }
    }

    /// [r36-trees] The one burn rule: a tree is a snag a fifth shorter, a
    /// bush is gone, a snag stays.
    #[test]
    fn burnt_ground_leaves_snags() {
        let mut s = TreeSpot { p: Vec2::ZERO, y: 0.0, species: Species::Oak, h: 10.0, canopy: 3.0, tint: 0.5, cover: Cover::Forest, burnt: false };
        assert!(burn_spot(&mut s) && s.species == Species::Dead && s.burnt && (s.h - 8.0).abs() < 1e-4);
        assert!(burn_spot(&mut s) && (s.h - 8.0).abs() < 1e-4);
        let mut b = TreeSpot { species: Species::Bush, burnt: false, ..s };
        assert!(!burn_spot(&mut b));
    }
}

/// [r19-wild] Before/after numbers: `cargo test -p nd_procgen --lib forest_survey -- --ignored --nocapture`.
#[cfg(test)]
mod survey {
    use super::*;

    #[test]
    #[ignore]
    fn forest_survey() {
        let cfg = crate::terrain::TerrainConfig { half_size: 1800.0, hill_height: 0.0, ..Default::default() };
        for fl in [Flora::Dry, Flora::Leafy, Flora::Palms, Flora::Conifers, Flora::Moss] {
            let mut pal = Palette::default();
            pal.flora = fl;
            // Before: the old scatter's trees (pieces with a trunk) over open land.
            let before = crate::terrain::scatter_cells_for_survey(&cfg, 7, fl.growth());
            let field = ForestField::new(7, fl);
            let inp = ForestInput { half: 1780.0, ground: &|_| (0.0, 1e4), draw_y: &|_| 0.0, clear: &|_| true, burnt: &|_| false };
            let t0 = std::time::Instant::now();
            let spots = forest_spots(&field, 7, &inp);
            let ms = t0.elapsed().as_millis();
            let trees = spots.iter().filter(|s| s.species != Species::Bush).count();
            let mut covers = std::collections::BTreeMap::new();
            for s in &spots {
                *covers.entry(s.cover).or_insert(0) += 1;
            }
            let (mut gn, mut gf) = (Geometry::default(), Geometry::default());
            for s in &spots {
                draw_tree(&mut gn, &pal, s);
                draw_tree_far(&mut gf, &pal, s);
            }
            let tris = |g: &Geometry| g.iter().map(|(_, m)| m.indices.len() / 3).sum::<usize>();
            println!("{fl:?}: before {} scatter pieces, ~{} trees | after {} plants, {} trees ({ms} ms) {covers:?}; near tris {} ({:.0}/plant), far tris {} ({:.1}/plant)", before.0, before.1, spots.len(), trees, tris(&gn), tris(&gn) as f32 / spots.len() as f32, tris(&gf), tris(&gf) as f32 / spots.len() as f32);
        }
    }
}
