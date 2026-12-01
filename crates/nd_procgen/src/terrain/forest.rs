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

use crate::buildings::parts::{mix, mul, rgba, tree_kind, TreeKind};
use crate::climate::Flora;
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use glam::{Vec2, Vec3};
use nd_sim::geom::smoothstep;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

/// The density inside a preserve (nature park): the top of the scale.
pub const PRESERVE_DENSITY: f32 = 0.92;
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

/// The land at a point, as the field reads it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Site {
    /// Natural ground height, metres.
    pub height: f32,
    /// Distance to water (negative in it; large on a dry map).
    pub water: f32,
    /// Rise over run.
    pub slope: f32,
    /// Height over the land around (+ a ridge or knoll, - a valley), metres.
    pub relief: f32,
}

/// The kinds of plant drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    Broadleaf,
    Conifer,
    Palm,
    Birch,
    /// Flat-crowned dry-country tree.
    Acacia,
    Dead,
    Cactus,
    Bush,
}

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
}

struct Preserve {
    lo: Vec2,
    hi: Vec2,
    poly: Vec<Vec2>,
}

/// [r25-site] A real site's cover at a point (`Landscape::site_cover_fn`).
pub type CoverFn = std::sync::Arc<dyn Fn(Vec2) -> Option<nd_sim::landscape::SiteCover> + Send + Sync>;

/// [r25-site] The most trees a real site's map grows: the cap grows with
/// the land (real forest is dense: 40% cover over a 3.6 km map is past
/// [`MAX_TREES`]), up to this.
pub const MAX_SITE_TREES: usize = 160_000;

/// The tree cap for a real site's land of half side `half` metres.
pub fn site_tree_cap(half: f32) -> usize {
    let start = 1800.0f32;
    ((MAX_TREES as f32 * 1.5 * (half / start).powi(2)) as usize).clamp(MAX_TREES, MAX_SITE_TREES)
}

/// The seeded forest density over one map.
pub struct ForestField {
    flora: Flora,
    patches: Fbm<Perlin>,
    edges: Fbm<Perlin>,
    preserves: Vec<Preserve>,
    /// [r25-site] On a real site: the tree cover and land cover from data,
    /// which replace the seeded noise where they are known.
    cover: Option<CoverFn>,
    max_trees: usize,
}

/// 0..1 from a cell and a salt.
pub fn h01(seed: u64, i: i32, j: i32, salt: u64) -> f32 {
    let h = crate::hash::hash2_salted(seed ^ (((i as u32 as u64) << 32) | j as u32 as u64), salt, 0xF0E5_7000);
    ((h >> 40) as f32 / (1u64 << 24) as f32).min(0.999_999)
}

impl ForestField {
    pub fn new(seed: u64, flora: Flora) -> Self {
        let s = (seed ^ (seed >> 32)) as u32;
        ForestField {
            flora,
            patches: Fbm::<Perlin>::new(s.wrapping_add(0xF0_4E57)).set_octaves(3),
            edges: Fbm::<Perlin>::new(s.wrapping_add(0x6E0E)).set_octaves(2),
            preserves: Vec::new(),
            cover: None,
            max_trees: MAX_TREES,
        }
    }

    /// [r25-site] Forests from a real site's data: where `cover` knows the
    /// ground, the density is its tree cover (60% and more a closed forest,
    /// 40% a grove, 25% scattered trees), held under what the land cover
    /// lets grow (fields, bare ground and real towns a few trees at most),
    /// with a little seeded raggedness at the edges. At most `max_trees`
    /// plants are grown.
    pub fn with_cover(mut self, cover: Option<CoverFn>, max_trees: usize) -> Self {
        if cover.is_some() {
            self.max_trees = max_trees;
        }
        self.cover = cover;
        self
    }

    /// The most plants [`forest_spots`] grows.
    pub fn max_trees(&self) -> usize {
        self.max_trees
    }

    /// The preserves (nature parks): their outlines get the densest planting.
    pub fn with_preserves(mut self, polys: impl IntoIterator<Item = Vec<Vec2>>) -> Self {
        for poly in polys {
            if poly.len() < 3 {
                continue;
            }
            let lo = poly.iter().copied().fold(Vec2::splat(f32::MAX), Vec2::min);
            let hi = poly.iter().copied().fold(Vec2::splat(f32::MIN), Vec2::max);
            self.preserves.push(Preserve { lo, hi, poly });
        }
        self
    }

    pub fn flora(&self) -> Flora {
        self.flora
    }

    pub fn in_preserve(&self, p: Vec2) -> bool {
        self.preserves.iter().any(|v| p.x >= v.lo.x && p.x <= v.hi.x && p.y >= v.lo.y && p.y <= v.hi.y && nd_sim::geom::point_in_polygon(p, &v.poly))
    }

    /// The noise alone, 0..1 (before the land and the climate).
    pub fn noise(&self, p: Vec2) -> f32 {
        let n = self.patches.get([p.x as f64 * 0.0019, p.y as f64 * 0.0019]) as f32 * 0.5 + 0.5;
        let e = self.edges.get([p.x as f64 * 0.011, p.y as f64 * 0.011]) as f32 * 0.5 + 0.5;
        n + (e - 0.5) * 0.3
    }

    /// Tree density 0..1 at `p` on land `site` (see [`Cover::of`]).
    pub fn density(&self, p: Vec2, site: &Site) -> f32 {
        if self.in_preserve(p) {
            return PRESERVE_DENSITY.max(self.density_wild(p, site));
        }
        self.density_wild(p, site)
    }

    fn density_wild(&self, p: Vec2, site: &Site) -> f32 {
        if let Some(c) = self.cover.as_ref().and_then(|f| f(p)) {
            let e = self.edges.get([p.x as f64 * 0.011, p.y as f64 * 0.011]) as f32;
            // The cover's own scale is the field's: 0.62 and up a forest.
            let d = (c.tree * 1.05 + e * 0.05 * (c.tree * 4.0).min(1.0)).min(c.class.tree_cap());
            return d.clamp(0.0, 1.0);
        }
        // (noise at no trees, noise at full forest, most it reaches, riverbank boost)
        let (lo, hi, cap, bank) = match self.flora {
            Flora::Leafy => (0.47, 0.70, 1.0, 0.35),
            Flora::Palms => (0.43, 0.67, 1.0, 0.4),
            Flora::Conifers => (0.46, 0.70, 1.0, 0.25),
            Flora::Dry => (0.56, 0.80, 0.5, 0.85),
            Flora::Moss => (0.52, 0.76, 0.65, 0.3),
        };
        let mut d = ((self.noise(p) - lo) / (hi - lo)).clamp(0.0, 1.0) * cap;
        // Riverbanks and lake shores (an oasis in the desert).
        if site.water > 3.0 && site.water < 50.0 {
            d += (1.0 - site.water / 50.0) * bank;
        }
        // Valleys collect water and soil; ridges and knolls are bare.
        if site.relief < -1.5 {
            d += (-site.relief - 1.5).min(6.0) * 0.025;
        } else if site.relief > 2.5 && self.flora != Flora::Conifers {
            d -= (site.relief - 2.5).min(8.0) * 0.03;
        }
        // Steep slopes are rock and thin soil.
        d *= 1.0 - 0.5 * smoothstep(0.45, 0.9, site.slope);
        // A treeline on high ground (not for the taiga).
        if self.flora != Flora::Conifers {
            d *= 1.0 - 0.45 * smoothstep(70.0, 130.0, site.height);
        }
        d.clamp(0.0, 1.0)
    }
}

/// The species for a plant at a site, `r` a 0..1 hash.
pub fn species(flora: Flora, cover: Cover, site: &Site, r: f32) -> Species {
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
    /// Near the city (busy roads, zoned land): the forest thins here.
    pub near_city: &'a dyn Fn(Vec2) -> bool,
}

/// The site from a coarse grid of heights and water distances.
struct Coarse {
    lo: Vec2,
    step: f32,
    n: i32,
    d: Vec<f32>,
    sites: Vec<Site>,
}

impl Coarse {
    fn build(field: &ForestField, seed: u64, inp: &ForestInput) -> Coarse {
        let _ = seed;
        let step = TREE_STEP * COARSE as f32;
        let n = (inp.half * 2.0 / step).ceil() as i32 + 3;
        let lo = Vec2::splat(-inp.half - step);
        let at = |i: i32, j: i32| lo + Vec2::new(i as f32, j as f32) * step;
        let hw: Vec<(f32, f32)> = (0..n * n).map(|k| (inp.ground)(at(k % n, k / n))).collect();
        let h = |i: i32, j: i32| hw[(j.clamp(0, n - 1) * n + i.clamp(0, n - 1)) as usize].0;
        let mut sites = Vec::with_capacity((n * n) as usize);
        let mut d = Vec::with_capacity((n * n) as usize);
        for j in 0..n {
            for i in 0..n {
                let (height, water) = hw[(j * n + i) as usize];
                let gx = (h(i + 1, j) - h(i - 1, j)) / (2.0 * step);
                let gy = (h(i, j + 1) - h(i, j - 1)) / (2.0 * step);
                let around = (h(i + 2, j) + h(i - 2, j) + h(i, j + 2) + h(i, j - 2)) * 0.25;
                let site = Site { height, water, slope: (gx * gx + gy * gy).sqrt(), relief: height - around };
                d.push(field.density_wild(at(i, j), &site));
                sites.push(site);
            }
        }
        Coarse { lo, step, n, d, sites }
    }

    /// Interpolated density and the nearest node's site.
    fn sample(&self, p: Vec2) -> (f32, Site) {
        let f = (p - self.lo) / self.step;
        let (i, j) = ((f.x.floor() as i32).clamp(0, self.n - 2), (f.y.floor() as i32).clamp(0, self.n - 2));
        let (tx, ty) = ((f.x - i as f32).clamp(0.0, 1.0), (f.y - j as f32).clamp(0.0, 1.0));
        let g = |a: i32, b: i32| self.d[(b * self.n + a) as usize];
        let top = g(i, j) + (g(i + 1, j) - g(i, j)) * tx;
        let bot = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * tx;
        let (ni, nj) = (i + (tx > 0.5) as i32, j + (ty > 0.5) as i32);
        (top + (bot - top) * ty, self.sites[(nj * self.n + ni) as usize])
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
        Species::Broadleaf => {
            let (h0, dh) = pick((16.0, 12.0), (14.0, 10.0), (10.0, 10.0));
            let (r0, dr) = pick((0.13, 0.07), (0.17, 0.08), (0.3, 0.15));
            let h = h0 + a * dh;
            (h, h * (r0 + b * dr))
        }
        Species::Conifer => {
            let (h0, dh) = pick((16.0, 14.0), (14.0, 12.0), (10.0, 12.0));
            let h = h0 + a * dh;
            (h, h * (if forest { 0.1 } else { 0.13 } + b * 0.07))
        }
        Species::Palm => (10.0 + a * 14.0, 0.0),
        Species::Birch => {
            let h = 12.0 + a * 10.0;
            (h, h * (0.13 + b * 0.07))
        }
        Species::Acacia => (5.0 + a * 7.0, 3.0 + b * 3.5),
        // [sc-nature] A snag is a dead tree of the stand, no taller than its
        // living trees (it loses its top as it decays): in dry country up
        // to the 12 m of the acacias and saguaros there (was 5-18 m, over
        // them), elsewhere 5-18 m under 20-30 m stands.
        Species::Dead if flora == Flora::Dry => (4.0 + a * 7.8, 0.0),
        Species::Dead => (5.0 + a * 13.0, 0.0),
        Species::Cactus => (3.0 + a * 9.0, 0.16 + b * 0.16),
        Species::Bush => {
            let h = 0.6 + a * 1.9;
            (h, h * (0.5 + b * 0.4))
        }
    };
    let k = match (flora, sp) {
        (_, Species::Bush | Species::Cactus | Species::Acacia) => 1.0,
        (Flora::Conifers, _) => 0.8,
        (Flora::Moss, _) => 0.3,
        _ => 1.0,
    };
    (h * k, r * k)
}

/// Every plant of the map's forests, scrub and lone trees.
pub fn forest_spots(field: &ForestField, seed: u64, inp: &ForestInput) -> Vec<TreeSpot> {
    let coarse = Coarse::build(field, seed, inp);
    let n = (inp.half * 2.0 / TREE_STEP) as i32;
    let mut out: Vec<(f32, TreeSpot)> = Vec::new();
    for j in 0..n {
        for i in 0..n {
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
                continue;
            }
            // [r25-site] Bare ground, snow and dry beds with no tree cover in
            // the data grow nothing: not even the open land's lone trees.
            if !pre {
                if let Some(c) = field.cover.as_ref().and_then(|f| f(p)) {
                    use nd_sim::landscape::LandClass as L;
                    if c.tree < 0.01 && matches!(c.class, L::Bare | L::Snow | L::Water) {
                        continue;
                    }
                }
            }
            if !pre && d > 0.1 && (inp.near_city)(p) {
                d *= 0.5;
            }
            let cover = Cover::of(d);
            let tree = roll < cover.tree_chance();
            let bush = !tree && roll < cover.tree_chance() + (1.0 - cover.tree_chance()) * cover.bush_chance();
            if !tree && !bush {
                continue;
            }
            if site.water < 5.0 || !(inp.clear)(p) {
                continue;
            }
            let sp = if tree { species(field.flora, cover, &site, h01(seed, i, j, 5)) } else { Species::Bush };
            let (h, canopy) = size_of(field.flora, sp, cover, h01(seed, i, j, 6), h01(seed, i, j, 7));
            let spot = TreeSpot { p, y: (inp.draw_y)(p), species: sp, h, canopy, tint: h01(seed, i, j, 8), cover };
            // Over the cap the bushes go first, then lone trees, so the
            // forests stay closed (a hash orders each kind).
            let rank = if !tree { 2.0 } else if cover < Cover::Grove { 1.0 } else { 0.0 };
            out.push((rank + h01(seed, i, j, 9), spot));
        }
    }
    if out.len() > field.max_trees {
        // Keep the lowest keys so clearing a cell changes little else.
        out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        out.truncate(field.max_trees);
    }
    out.into_iter().map(|(_, s)| s).collect()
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
            out.push(TreeSpot { p, y: 0.0, species: sp, h, canopy, tint: h01(seed, gi, gj, 8), cover });
        }
    }
    out
}

fn leaf_of(pal: &Palette, s: &TreeSpot) -> [f32; 3] {
    let t = s.tint;
    match s.species {
        Species::Conifer => mul(pal.foliage, 0.55 + t * 0.3),
        Species::Birch => mul(mix(pal.foliage, [0.22, 0.26, 0.07], 0.35), 0.9 + t * 0.3),
        Species::Acacia => mul(mix(pal.foliage, pal.foliage_dry, 0.4), 0.85 + t * 0.3),
        Species::Bush => mul(mix(pal.foliage, pal.foliage_dry, t * 0.35), 0.75 + t * 0.35),
        Species::Cactus => mul(mix(pal.foliage, [0.10, 0.16, 0.08], 0.5), 0.9 + t * 0.2),
        _ => mul(pal.foliage, 0.7 + t * 0.5),
    }
}

const BIRCH_BARK: [f32; 3] = [0.58, 0.56, 0.52];

/// Draw one plant in full (near) detail.
pub fn draw_tree(g: &mut Geometry, pal: &Palette, s: &TreeSpot) {
    let leaf = leaf_of(pal, s);
    let (p, y, h, c) = (s.p, s.y - 0.1, s.h, s.canopy);
    match s.species {
        Species::Broadleaf => tree_kind(g, p, y, TreeKind::Round, h, c, pal.bark, leaf),
        Species::Conifer => tree_kind(g, p, y, TreeKind::Conifer, h, c, pal.bark, leaf),
        Species::Palm => tree_kind(g, p, y, TreeKind::Palm, h, 0.0, mul(pal.bark, 1.4), leaf),
        Species::Birch => tree_kind(g, p, y, TreeKind::Round, h, c, BIRCH_BARK, leaf),
        Species::Dead => tree_kind(g, p, y, TreeKind::Dead, h, 0.0, mul(pal.bark, 0.8), leaf),
        Species::Acacia => {
            // A short forked trunk and a flat, wide crown.
            // [sc-nature] The crown's top at `h` (it stood 0.45 m over).
            let top = Vec3::new(p.x, y + h * 0.8, p.y);
            g.part(Surface::Wood).tube(Vec3::new(p.x, y, p.y), top, crate::props::trunk_radius(h), 5, rgba(pal.bark));
            let rot = s.tint * std::f32::consts::TAU;
            let ring = |r: f32, dy: f32| MeshData::ngon(p, r, 7, rot, y + h + dy);
            g.part(Surface::Foliage).strip(&[ring(c * 0.55, -0.8), ring(c, -0.4), ring(c * 0.7, 0.0)], rgba(leaf));
        }
        Species::Cactus => {
            let col = rgba(leaf);
            let m = g.part(Surface::Foliage);
            m.cylinder(p, c, c * 0.85, y, y + h, 7, col);
            for k in 0..2 {
                let a = s.tint * 6.0 + k as f32 * 2.6;
                let d = Vec3::new(a.cos(), 0.0, a.sin());
                let y0 = y + h * (0.35 + 0.15 * k as f32);
                let elbow = Vec3::new(p.x, y0, p.y) + d * (c + 0.5);
                m.beam(Vec3::new(p.x, y0, p.y), elbow, c * 0.9, col);
                m.beam(elbow, elbow + Vec3::Y * (h * 0.3), c * 0.8, col);
            }
        }
        Species::Bush => {
            let rot = s.tint * std::f32::consts::TAU;
            let b = MeshData::ngon(p, c * 0.45, 6, rot, y);
            let m = MeshData::ngon(p, c, 6, rot + 0.3, y + h * 0.55);
            let t = MeshData::ngon(p, c * 0.35, 6, rot + 0.6, y + h);
            let f = g.part(Surface::Foliage);
            f.frustum(&b, &m, rgba(leaf));
            f.frustum(&m, &t, rgba(mul(leaf, 1.1)));
        }
    }
}

/// A double cone: apex at `y0`, a ring of `sides` at `ym` of radius `r`,
/// apex at `y1`. The far trees' crown: 2 x `sides` triangles.
fn spindle(m: &mut MeshData, p: Vec2, r: f32, y0: f32, ym: f32, y1: f32, sides: usize, rot: f32, color: [f32; 4]) {
    let lo = Vec3::new(p.x, y0, p.y);
    let hi = Vec3::new(p.x, y1, p.y);
    let mid = Vec3::new(p.x, ym, p.y);
    let ring: Vec<Vec3> = (0..sides).map(|i| {
        let a = rot + i as f32 * std::f32::consts::TAU / sides as f32;
        Vec3::new(p.x + a.cos() * r, ym, p.y + a.sin() * r)
    }).collect();
    for i in 0..sides {
        let (a, b) = (ring[i], ring[(i + 1) % sides]);
        let out = (a + b) * 0.5 - mid;
        m.tri_facing(a, b, hi, out + Vec3::Y * r, color);
        m.tri_facing(a, b, lo, out - Vec3::Y * r, color);
    }
}

/// Draw one plant as a far-away silhouette: a crown of a few triangles, no
/// trunk (bushes are not drawn far). About a tenth of the near tree.
pub fn draw_tree_far(g: &mut Geometry, pal: &Palette, s: &TreeSpot) {
    let leaf = rgba(leaf_of(pal, s));
    let (p, y, h, c) = (s.p, s.y - 0.1, s.h, s.canopy);
    let rot = s.tint * 3.0;
    let m = g.part(Surface::Foliage);
    match s.species {
        Species::Broadleaf | Species::Birch => {
            // [sc-nature] The near round tree's crown (props::round_tree):
            // radius ~canopy, half-height min(0.75 canopy, 0.33 h), top at h.
            let rr = c.clamp(0.3, h.max(1.0) * 0.6);
            let ry = (rr * 0.75).max(h * 0.2).min(h * 0.33);
            let cy = h - ry;
            spindle(m, p, rr, y + cy - ry, y + cy - ry * 0.1, y + h, 5, rot, leaf);
            // A trunk stub so a crown does not float over open ground.
            spindle(m, p, crate::props::trunk_radius(h) * 1.2, y, y + 0.2, y + cy - ry * 0.6, 3, rot, rgba(if s.species == Species::Birch { BIRCH_BARK } else { pal.bark }));
        }
        Species::Conifer => spindle(m, p, c.min(h * 0.25), y + h * 0.18, y + h * 0.25, y + h, 5, rot, leaf),
        Species::Palm => {
            // [sc-nature] The fronds' reach (props: 0.24 h, 2.2-5.5 m); a
            // palm spot has no canopy, so the far crown was a bare stick.
            // The near fronds' full reach (it was 0.85 x: the palms grew
            // 17 % wider at the switch to near detail).
            let reach = (0.24 * h).clamp(2.2, 5.5);
            spindle(m, p, 0.3, y, y + 0.3, y + h, 3, rot, rgba(mul(pal.bark, 1.4)));
            spindle(m, p, reach, y + h - 1.2, y + h - 0.4, y + h + 0.4, 5, rot, leaf);
        }
        Species::Acacia => spindle(m, p, c, y + h - 0.8, y + h - 0.4, y + h, 5, rot, leaf),
        Species::Cactus | Species::Dead => spindle(m, p, 0.35, y, y + 0.3, y + h, 3, rot, leaf),
        Species::Bush => {}
    }
}

/// Triangles of one plant of a species, (near, far): one sample drawn and
/// counted (for the render stats).
pub fn triangles_of(sp: Species) -> (usize, usize) {
    use std::sync::OnceLock;
    static TABLE: OnceLock<Vec<(Species, usize, usize)>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let pal = Palette::default();
        [Species::Broadleaf, Species::Conifer, Species::Palm, Species::Birch, Species::Acacia, Species::Dead, Species::Cactus, Species::Bush]
            .into_iter()
            .map(|sp| {
                let s = TreeSpot { p: Vec2::new(3.3, 7.1), y: 0.0, species: sp, h: 6.0, canopy: 3.0, tint: 0.5, cover: Cover::Grove };
                let (mut n, mut f) = (Geometry::default(), Geometry::default());
                draw_tree(&mut n, &pal, &s);
                draw_tree_far(&mut f, &pal, &s);
                let tris = |g: &Geometry| g.iter().map(|(_, m)| m.indices.len() / 3).sum::<usize>();
                (sp, tris(&n), tris(&f))
            })
            .collect()
    });
    table.iter().find(|t| t.0 == sp).map_or((0, 0), |t| (t.1, t.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_ground(_: Vec2) -> (f32, f32) {
        (0.0, 1e4)
    }

    fn run(seed: u64, flora: Flora, clear: &dyn Fn(Vec2) -> bool) -> Vec<TreeSpot> {
        let field = ForestField::new(seed, flora);
        let inp = ForestInput { half: 900.0, ground: &flat_ground, draw_y: &|_| 0.0, clear, near_city: &|_| false };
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
        let inp = ForestInput { half: 900.0, ground: &flat_ground, draw_y: &|_| 0.0, clear: &|_| true, near_city: &|_| false };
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
        let inp = ForestInput { half: 900.0, ground: &flat_ground, draw_y: &|_| 0.0, clear: &|_| true, near_city: &|_| true };
        let spots = forest_spots(&field, 9, &inp);
        let inside = spots.iter().filter(|s| s.species != Species::Bush && nd_sim::geom::point_in_polygon(s.p, &poly)).count() as f32 / (200.0 * 200.0);
        let all = spots.iter().filter(|s| s.species != Species::Bush).count() as f32 / (1800.0 * 1800.0);
        assert!(inside > all * 2.0, "preserve {inside} vs map {all}");
        let ps = preserve_spots(&poly, 9, Flora::Leafy, &|_| true);
        assert!(ps.len() as f32 / (200.0 * 200.0) > all * 2.0);
        assert!(ps.iter().all(|s| nd_sim::geom::point_in_polygon(s.p, &poly)));
    }

    #[test]
    fn species_follow_the_climate() {
        let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        let kinds = |fl: Flora| (0..100).map(|k| species(fl, Cover::Forest, &site, k as f32 / 100.0)).collect::<Vec<_>>();
        assert!(kinds(Flora::Conifers).iter().filter(|s| **s == Species::Conifer).count() > 70);
        assert!(kinds(Flora::Dry).iter().any(|s| *s == Species::Cactus));
        assert!(kinds(Flora::Palms).iter().any(|s| *s == Species::Palm));
        let coast = Site { water: 20.0, ..site };
        assert!((0..100).filter(|k| species(Flora::Palms, Cover::Grove, &coast, *k as f32 / 100.0) == Species::Palm).count() > 60);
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
            let inp = ForestInput { half: 1780.0, ground: &|_| (0.0, 1e4), draw_y: &|_| 0.0, clear: &|_| true, near_city: &|_| false };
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
