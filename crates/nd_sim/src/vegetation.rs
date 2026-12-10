//! [r34-trees] The wild trees as the sim knows them: where the land grows
//! them, which ground keeps them when the city comes, and which were burnt
//! or felled.
//!
//! The trees themselves are drawn by the renderer (`nd_procgen`
//! `terrain/forest.rs` places them, `nd_procgen::trees` builds them). What
//! decides them lives here, once, so the drawing, the land market and the
//! fires read the same rules:
//!
//! - [`WildField`]: the seeded tree density over a map (forests, groves,
//!   scattered trees, open meadow), shaped by the land and the climate, or a
//!   real site's tree cover. Moved here from the forest placement so the
//!   land value can read how wooded a lot is.
//! - The clearing rules ([`ROAD_MARGIN`], [`World::keep_trees_share`]): a
//!   road clears its corridor and a small margin, not a 40 m strip; a lot
//!   keeps its trees until something is built; then the builder clears the
//!   footprint, the yard and the drive and keeps a share of the rest that
//!   depends on the district (its 'keep trees' dial, else its story, else
//!   the land use and density).
//! - [`Vegetation`]: ground whose trees were burnt or felled
//!   ([`World::burn_trees`], [`World::fell_trees`]): the renderer draws the
//!   burnt ones as charred snags and leaves the felled ground open.

use crate::geom::smoothstep;
use crate::landscape::{Climate, LandClass, SiteCover};
use crate::{LandUse, LotId, World};
use glam::Vec2;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};
use serde::{Deserialize, Serialize};

/// The density inside a preserve (nature park): the top of the scale.
pub const PRESERVE_DENSITY: f32 = 0.92;
/// A grove's density and up: a lot standing in it is wooded.
pub const WOODED_DENSITY: f32 = 0.42;
/// Metres past a way's corridor (carriageway and pavements) that its
/// builders clear (a verge for the machines and the sight lines). The
/// wild trees and the scrub stood back 40 m from every road and track
/// before (Harvey 2026-12-03: "making roads removes too many trees").
pub const ROAD_MARGIN: f32 = 2.0;

/// [r25-site] A real site's cover at a point (`Landscape::site_cover_fn`).
pub type CoverFn = std::sync::Arc<dyn Fn(Vec2) -> Option<SiteCover> + Send + Sync>;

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

struct Preserve {
    lo: Vec2,
    hi: Vec2,
    poly: Vec<Vec2>,
}

/// The seeded wild tree density over one map.
pub struct WildField {
    climate: Climate,
    patches: Fbm<Perlin>,
    edges: Fbm<Perlin>,
    preserves: Vec<Preserve>,
    /// [r25-site] On a real site: the tree cover and land cover from data,
    /// which replace the seeded noise where they are known.
    cover: Option<CoverFn>,
}

impl WildField {
    pub fn new(seed: u64, climate: Climate) -> Self {
        let s = (seed ^ (seed >> 32)) as u32;
        WildField {
            climate,
            patches: Fbm::<Perlin>::new(s.wrapping_add(0xF0_4E57)).set_octaves(3),
            edges: Fbm::<Perlin>::new(s.wrapping_add(0x6E0E)).set_octaves(2),
            preserves: Vec::new(),
            cover: None,
        }
    }

    /// The field of a world: its seed, climate and real site's cover (no
    /// preserves: the renderer adds them).
    pub fn of(w: &World) -> Self {
        WildField::new(w.config.seed, w.landscape.params.climate).with_cover(w.landscape.site_cover_fn())
    }

    /// [r25-site] Forests from a real site's data: where `cover` knows the
    /// ground, the density is its tree cover (60% and more a closed forest,
    /// 40% a grove, 25% scattered trees), held under what the land cover
    /// lets grow (fields, bare ground and real towns a few trees at most),
    /// with a little seeded raggedness at the edges.
    pub fn with_cover(mut self, cover: Option<CoverFn>) -> Self {
        self.cover = cover;
        self
    }

    pub fn has_cover(&self) -> bool {
        self.cover.is_some()
    }

    /// The real site's cover at `p`, where it has one.
    pub fn cover_at(&self, p: Vec2) -> Option<SiteCover> {
        self.cover.as_ref().and_then(|f| f(p))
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

    pub fn climate(&self) -> Climate {
        self.climate
    }

    pub fn in_preserve(&self, p: Vec2) -> bool {
        self.preserves.iter().any(|v| p.x >= v.lo.x && p.x <= v.hi.x && p.y >= v.lo.y && p.y <= v.hi.y && crate::geom::point_in_polygon(p, &v.poly))
    }

    /// The noise alone, 0..1 (before the land and the climate).
    pub fn noise(&self, p: Vec2) -> f32 {
        let n = self.patches.get([p.x as f64 * 0.0019, p.y as f64 * 0.0019]) as f32 * 0.5 + 0.5;
        let e = self.edges.get([p.x as f64 * 0.011, p.y as f64 * 0.011]) as f32 * 0.5 + 0.5;
        n + (e - 0.5) * 0.3
    }

    /// Tree density 0..1 at `p` on land `site` (0.62 and up a closed
    /// forest, 0.42 a grove, 0.25 scattered trees, 0.12 scrub).
    pub fn density(&self, p: Vec2, site: &Site) -> f32 {
        if self.in_preserve(p) {
            return PRESERVE_DENSITY.max(self.density_wild(p, site));
        }
        self.density_wild(p, site)
    }

    /// The density without the preserves.
    pub fn density_wild(&self, p: Vec2, site: &Site) -> f32 {
        if let Some(c) = self.cover_at(p) {
            let e = self.edges.get([p.x as f64 * 0.011, p.y as f64 * 0.011]) as f32;
            // The cover's own scale is the field's: 0.62 and up a forest.
            let d = (c.tree * 1.05 + e * 0.05 * (c.tree * 4.0).min(1.0)).min(c.class.tree_cap());
            return d.clamp(0.0, 1.0);
        }
        // (noise at no trees, noise at full forest, most it reaches, riverbank boost)
        let (lo, hi, cap, bank) = match self.climate {
            Climate::Temperate => (0.47, 0.70, 1.0, 0.35),
            Climate::Tropical => (0.43, 0.67, 1.0, 0.4),
            Climate::Arctic => (0.46, 0.70, 1.0, 0.25),
            Climate::Desert => (0.56, 0.80, 0.5, 0.85),
            Climate::Volcanic => (0.52, 0.76, 0.65, 0.3),
        };
        let taiga = self.climate == Climate::Arctic;
        let mut d = ((self.noise(p) - lo) / (hi - lo)).clamp(0.0, 1.0) * cap;
        // Riverbanks and lake shores (an oasis in the desert).
        if site.water > 3.0 && site.water < 50.0 {
            d += (1.0 - site.water / 50.0) * bank;
        }
        // Valleys collect water and soil; ridges and knolls are bare.
        if site.relief < -1.5 {
            d += (-site.relief - 1.5).min(6.0) * 0.025;
        } else if site.relief > 2.5 && !taiga {
            d -= (site.relief - 2.5).min(8.0) * 0.03;
        }
        // Steep slopes are rock and thin soil.
        d *= 1.0 - 0.5 * smoothstep(0.45, 0.9, site.slope);
        // A treeline on high ground (not for the taiga).
        if !taiga {
            d *= 1.0 - 0.45 * smoothstep(70.0, 130.0, site.height);
        }
        d.clamp(0.0, 1.0)
    }

    /// Bare ground, snow and dry beds with no tree cover in a real site's
    /// data grow nothing, not even the open land's lone trees.
    pub fn barren(&self, p: Vec2) -> bool {
        self.cover_at(p).is_some_and(|c| c.tree < 0.01 && matches!(c.class, LandClass::Bare | LandClass::Snow | LandClass::Water))
    }
}

/// Why a piece of ground lost its wild trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TreeLoss {
    /// A wildfire went through: the trees stand as charred snags.
    Burnt,
    /// Cut down and cleared: open ground.
    Felled,
}

/// One disc of ground that lost its trees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TreeClearing {
    pub at: Vec2,
    pub radius: f32,
    pub loss: TreeLoss,
    /// The day it happened.
    #[serde(default)]
    pub day: u64,
}

/// [r34-trees] The wild trees' losses (saved). Old saves have none.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Vegetation {
    #[serde(default)]
    clearings: Vec<TreeClearing>,
    /// Bumped on every change (not saved): the renderer's per-frame check.
    #[serde(skip)]
    version: u64,
    /// The clearings binned on a grid (not saved; built when first read).
    #[serde(skip)]
    index: std::sync::OnceLock<ClearingIndex>,
}

/// At most this many clearings are kept: past it a new disc is merged into
/// the nearest one of its kind (the smallest disc round both), so burnt or
/// felled ground never grows back by being forgotten. A fire marks a few
/// discs an hour.
pub const MAX_CLEARINGS: usize = 4096;

/// The side of [`ClearingIndex`]'s cells, metres.
const CLEARING_CELL: f32 = 64.0;

/// [r34-trees] (fix pass) The clearings by grid cell (each in every cell
/// its disc's box touches), so [`Vegetation::loss_at`] looks at the few
/// discs near a point, not all 4096: the forest's placement asks it for
/// every one of its 100,000+ cells.
#[derive(Clone, Debug, Default)]
struct ClearingIndex {
    lo: Vec2,
    hi: Vec2,
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
}

fn clearing_cell(p: Vec2) -> (i32, i32) {
    ((p.x / CLEARING_CELL).floor() as i32, (p.y / CLEARING_CELL).floor() as i32)
}

impl ClearingIndex {
    fn of(clearings: &[TreeClearing]) -> Self {
        let mut me = ClearingIndex { lo: Vec2::splat(f32::MAX), hi: Vec2::splat(f32::MIN), cells: Default::default() };
        for (i, c) in clearings.iter().enumerate() {
            let (lo, hi) = (c.at - Vec2::splat(c.radius), c.at + Vec2::splat(c.radius));
            me.lo = me.lo.min(lo);
            me.hi = me.hi.max(hi);
            let (a, b) = (clearing_cell(lo), clearing_cell(hi));
            for x in a.0..=b.0 {
                for y in a.1..=b.1 {
                    me.cells.entry((x, y)).or_default().push(i as u32);
                }
            }
        }
        me
    }
}

/// The smallest disc holding the discs (`a`, `ra`) and (`b`, `rb`).
fn enclose(a: Vec2, ra: f32, b: Vec2, rb: f32) -> (Vec2, f32) {
    let d = a.distance(b);
    if d + rb <= ra {
        return (a, ra);
    }
    if d + ra <= rb {
        return (b, rb);
    }
    let r = (d + ra + rb) * 0.5;
    let dir = (b - a) / d.max(1e-6);
    (a + dir * (r - ra), r)
}

impl Vegetation {
    /// Every clearing, oldest first.
    pub fn clearings(&self) -> &[TreeClearing] {
        &self.clearings
    }

    pub fn is_empty(&self) -> bool {
        self.clearings.is_empty()
    }

    /// What happened to the trees at `p`, the latest loss first. Cheap: a
    /// box test, then the discs in `p`'s grid cell.
    pub fn loss_at(&self, p: Vec2) -> Option<TreeLoss> {
        if self.clearings.is_empty() {
            return None;
        }
        let ix = self.index.get_or_init(|| ClearingIndex::of(&self.clearings));
        if p.x < ix.lo.x || p.y < ix.lo.y || p.x > ix.hi.x || p.y > ix.hi.y {
            return None;
        }
        // Each cell's list is in the clearings' order: the latest is last.
        ix.cells.get(&clearing_cell(p))?.iter().rev().map(|&i| &self.clearings[i as usize]).find(|c| c.at.distance_squared(p) <= c.radius * c.radius).map(|c| c.loss)
    }

    /// A stamp of the clearings for the renderer (it redraws the forest
    /// when this moves). O(1): read every frame.
    pub fn stamp(&self) -> u64 {
        let last = self.clearings.last().map_or(0, |c| (c.at.x.to_bits() as u64) << 32 | c.at.y.to_bits() as u64 ^ c.radius.to_bits() as u64 ^ c.loss as u64);
        crate::hash::mix2(crate::hash::mix2(self.clearings.len() as u64, self.version), last)
    }

    fn add(&mut self, c: TreeClearing) -> bool {
        if c.radius <= 0.0 || !c.at.is_finite() {
            return false;
        }
        // The same ground again: grow the newest disc that holds it.
        if let Some(last) = self.clearings.last_mut() {
            if last.loss == c.loss && last.at.distance(c.at) + c.radius <= last.radius {
                return false;
            }
        }
        if self.clearings.len() >= MAX_CLEARINGS {
            // [r34-trees] (fix pass 2) Full: grow the disc of its kind that
            // grows least to hold both (any disc if none is of its kind).
            let grown = |o: &TreeClearing| enclose(o.at, o.radius, c.at, c.radius);
            let pick = |same: bool| {
                self.clearings.iter().enumerate().filter(|(_, o)| !same || o.loss == c.loss).min_by(|(_, a), (_, b)| grown(a).1.total_cmp(&grown(b).1)).map(|(i, _)| i)
            };
            let i = pick(true).or_else(|| pick(false)).expect("full");
            let (at, radius) = grown(&self.clearings[i]);
            self.clearings[i] = TreeClearing { at, radius, loss: c.loss, day: c.day };
        } else {
            self.clearings.push(c);
        }
        self.version += 1;
        self.index = std::sync::OnceLock::new();
        true
    }
}

impl World {
    /// [r34-trees] A wildfire burnt the wild trees within `radius` m of
    /// `at` (for `r34-wild`'s wildfire). Felled ground stays felled.
    ///
    /// What the player sees: the open land's trees in the disc stand as
    /// charred snags (their bushes gone) from the next frame drawn (the
    /// renderer checks [`Vegetation::stamp`] every frame and places the
    /// forest again, ~10-15 ms on a big map, so mark a fire's spread a few
    /// discs at a time, not one per tick); the trees a built lot kept are
    /// snags too, its building redrawn now (a `BuildingChanged` for every
    /// built lot the disc reaches).
    pub fn burn_trees(&mut self, at: Vec2, radius: f32) {
        let day = self.clock.day();
        if self.vegetation.add(TreeClearing { at, radius, loss: TreeLoss::Burnt, day }) {
            self.redraw_lots_in(at, radius);
        }
    }

    /// [r34-trees] The wild trees within `radius` m of `at` were cut down
    /// and cleared (a firebreak, a clearing): open ground, on built lots
    /// too. Drawn as [`World::burn_trees`] says.
    pub fn fell_trees(&mut self, at: Vec2, radius: f32) {
        let day = self.clock.day();
        if self.vegetation.add(TreeClearing { at, radius, loss: TreeLoss::Felled, day }) {
            self.redraw_lots_in(at, radius);
        }
    }

    /// The built lots a disc reaches are drawn again (their kept trees).
    fn redraw_lots_in(&mut self, at: Vec2, radius: f32) {
        let reach = |l: &crate::Lot| {
            let (lo, hi) = l.polygon.iter().fold((l.center, l.center), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            at.clamp(lo, hi).distance_squared(at) <= radius * radius
        };
        let hit: Vec<crate::BuildingId> = self.lots.values().filter(|l| l.building.is_some() && reach(l)).filter_map(|l| l.building).collect();
        self.events.extend(hit.into_iter().map(crate::SimEvent::BuildingChanged));
    }

    /// [r34-trees] What happened to the wild trees at `p`, if anything.
    ///
    /// [r34-trees] (fix pass 2, merge) Also r34-wild's burnt ground
    /// (`nd_sim::wild`, burnt by its fires and growing back): cleared
    /// (`Felled`) while `Wild::burn_at` is over 0.3, as main's forest read
    /// it: `render/wild.rs` stands that ground's own snags.
    pub fn tree_loss(&self, p: Vec2) -> Option<TreeLoss> {
        if let Some(l) = self.vegetation.loss_at(p) {
            return Some(l);
        }
        (!self.wild.burnt.is_empty() && self.wild.burn_at(p, self.clock.day()) > 0.3).then_some(TreeLoss::Felled)
    }

    /// [r34-trees] The share of a lot's wild trees its development keeps
    /// outside the footprint, the yard and the drive (0..1): the district's
    /// 'keep trees' dial when the player set one, else its story's (Eco
    /// Village and Quiet Acres keep most), else by land use and density:
    /// low houses keep 60 %, a small block of flats 35 %, a dense block,
    /// shops and works 10 %. An empty lot keeps every tree (it is not
    /// asked).
    pub fn keep_trees_share(&self, id: LotId) -> f32 {
        let Some(lot) = self.lots.get(id) else { return 1.0 };
        let district = self.district_of_lot(id);
        if let Some(k) = district.and_then(|d| d.keep_trees) {
            return k.clamp(0.0, 1.0);
        }
        if let Some(k) = district.and_then(|d| d.story).and_then(|s| s.def().factors.keep_trees) {
            return k;
        }
        let (lu, floors) = lot.building.and_then(|b| self.buildings.get(b)).map_or((lot.land_use, 1), |b| (b.land_use, b.floors));
        match lu {
            LandUse::Park => 1.0,
            LandUse::Residential if floors <= 2 => 0.6,
            LandUse::Residential if floors <= 4 => 0.35,
            LandUse::Civic => 0.3,
            _ => 0.1,
        }
    }

    /// [r34-trees] The wild density over a lot's middle (0..1; a grove from
    /// [`WOODED_DENSITY`]), with the land's lie read at the point. Cached by
    /// lot and keyed on the landscape's version, so a land tile bought on a
    /// real site (new cover, new ground) reads afresh, and a running city
    /// reads what a loaded one would.
    pub fn lot_wild_density(&self, id: LotId) -> f32 {
        let Some(c) = self.lots.get(id).map(|l| l.center) else { return 0.0 };
        let land = self.landscape.version();
        let field = {
            let mut cache = self.wild_cache.lock();
            if cache.land != Some(land) {
                *cache = WildCacheInner { land: Some(land), ..Default::default() };
            }
            if let Some(&(at, d)) = cache.lots.get(&id) {
                if at == c {
                    return d;
                }
            }
            cache.field.get_or_insert_with(|| std::sync::Arc::new(WildField::of(self))).clone()
        };
        let d = field.density_wild(c, &self.wild_site(c));
        let mut cache = self.wild_cache.lock();
        if cache.land == Some(land) {
            // [r34-trees] (fix pass 2) Lots recut away leave their entries:
            // drop the dead ones once the cache holds twice the city's lots.
            if cache.lots.len() > 2 * self.lots.len() + 256 {
                cache.lots.retain(|k, _| self.lots.contains_key(*k));
            }
            cache.lots.insert(id, (c, d));
        }
        d
    }

    /// The land at `p` as the wild field reads it (height over the site's
    /// low ground, water distance, slope and relief over 24 m).
    pub fn wild_site(&self, p: Vec2) -> Site {
        let land = &self.landscape;
        if land.is_flat() {
            return Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        }
        let base = land.base_level();
        let h = |q: Vec2| land.height(q) - base;
        let s = 24.0;
        let (e, w, n, so) = (h(p + Vec2::X * s), h(p - Vec2::X * s), h(p + Vec2::Y * s), h(p - Vec2::Y * s));
        let height = h(p);
        let (gx, gy) = ((e - w) / (2.0 * s), (n - so) / (2.0 * s));
        let around = (h(p + Vec2::X * 2.0 * s) + h(p - Vec2::X * 2.0 * s) + h(p + Vec2::Y * 2.0 * s) + h(p - Vec2::Y * 2.0 * s)) * 0.25;
        Site { height, water: land.water_distance(p), slope: (gx * gx + gy * gy).sqrt(), relief: height - around }
    }

    /// [r34-trees] (fix pass) The open land's forest stands on lot `id`:
    /// nothing is built on it, nothing ever was (no demolition in its lot
    /// memory: a lot pulled down stays the cleared ground and slab it is
    /// drawn as, and grows its forest back only once the city has forgotten
    /// it), no neighbour has it as a back plot (a granny flat, an annex, a
    /// car park, a pool or a playground), it is no park, beach or plot a
    /// park plan lays paths on, and it stands in a grove or forest
    /// ([`WOODED_DENSITY`]). Such a lot is drawn as the wood it is, with no
    /// vacant dressing (no weeds, young trees, parklet paths or benches
    /// under the forest); every other lot keeps the forest off and is
    /// dressed as before. So no wild tree stands through a roof, a path or
    /// tarmac on any lot.
    pub fn lot_holds_wild(&self, id: LotId) -> bool {
        let Some(l) = self.lots.get(id) else { return false };
        if l.polygon.len() < 3 || l.building.is_some() || l.park.is_some() || l.land_use == LandUse::Park || l.shore.beach || self.estate.backlots.contains_key(&id) {
            return false;
        }
        if self.lot_wild_density(id) < WOODED_DENSITY {
            return false;
        }
        let (lo, hi) = l.polygon.iter().fold((l.center, l.center), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        !self.lot_memory.near(lo, hi).into_iter().any(|t| t.kind == crate::lot_memory::TraceKind::Demolished && l.contains(t.at))
    }

    /// [r34-trees] The lots the open land's forest keeps off: every lot
    /// but those that hold their wild trees ([`World::lot_holds_wild`]) and
    /// the nature parks outside the zones (left to the wild trees, as
    /// before). A built lot draws the trees its development kept itself.
    pub fn wild_free_lots(&self) -> impl Iterator<Item = (LotId, &crate::Lot)> + '_ {
        self.lots.iter().filter(move |(id, l)| {
            if l.polygon.len() < 3 {
                return false;
            }
            if let Some(b) = l.building.and_then(|b| self.buildings.get(b)) {
                return !(b.land_use == LandUse::Park && !self.zones.contains_key(l.zone));
            }
            !self.lot_holds_wild(*id)
        })
    }

    /// [r34-trees] A cheap key of what [`World::wild_free_lots`] reads
    /// beyond [`World::cleared_ground_stamp`] (which has the lots' and
    /// buildings' counts, the roads, the plan and the day): the lot memory,
    /// the back plots and the land. Not the lots' version: the lots change
    /// every batch (their footfall), and the renderer reads this every frame.
    pub fn wild_lots_key(&self) -> u64 {
        [self.lot_memory.version, self.estate.backlots.len() as u64, self.landscape.version(), self.cleared_ground_stamp()]
            .iter()
            .fold(0x3D_7EE5_u64, |h, x| crate::hash::mix2(h, *x))
    }

}

/// [r34-trees] The wild densities read so far, by lot (not saved), with
/// the landscape version they were read at.
#[derive(Default)]
pub struct WildCache(std::sync::Mutex<WildCacheInner>);

#[derive(Clone, Default)]
struct WildCacheInner {
    land: Option<u64>,
    field: Option<std::sync::Arc<WildField>>,
    lots: std::collections::HashMap<LotId, (Vec2, f32)>,
}

impl WildCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, WildCacheInner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Clone for WildCache {
    fn clone(&self) -> Self {
        WildCache(std::sync::Mutex::new(self.lock().clone()))
    }
}

impl std::fmt::Debug for WildCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WildCache({} lots)", self.lock().lots.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WorldConfig;

    fn town() -> World {
        let mut w = World::new(WorldConfig { seed: 5, emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.economy.treasury = 2_000_000.0;
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_zone(vec![Vec2::new(-290.0, 8.0), Vec2::new(290.0, 8.0), Vec2::new(290.0, 60.0), Vec2::new(-290.0, 60.0)], LandUse::Residential);
        w
    }

    /// [r34-trees] The fire's API: burnt ground stays burnt (snags), felled
    /// ground felled, the rest untouched; the stamp moves for the renderer.
    #[test]
    fn burnt_and_felled_ground_is_marked() {
        let mut w = town();
        let s0 = w.vegetation.stamp();
        assert_eq!(w.tree_loss(Vec2::new(500.0, 500.0)), None);
        w.burn_trees(Vec2::new(500.0, 500.0), 40.0);
        assert_eq!(w.tree_loss(Vec2::new(520.0, 510.0)), Some(TreeLoss::Burnt));
        assert_eq!(w.tree_loss(Vec2::new(560.0, 500.0)), None);
        assert_ne!(w.vegetation.stamp(), s0);
        w.fell_trees(Vec2::new(510.0, 500.0), 10.0);
        assert_eq!(w.tree_loss(Vec2::new(512.0, 500.0)), Some(TreeLoss::Felled), "the latest loss wins");
        assert_eq!(w.tree_loss(Vec2::new(480.0, 500.0)), Some(TreeLoss::Burnt));
        // A disc inside the last one of its kind adds nothing.
        let n = w.vegetation.clearings().len();
        w.fell_trees(Vec2::new(511.0, 500.0), 2.0);
        assert_eq!(w.vegetation.clearings().len(), n);
        // Saved and loaded with the world.
        let ron = ron::to_string(&w.vegetation).unwrap();
        let back: Vegetation = ron::from_str(&ron).unwrap();
        assert_eq!(back.clearings(), w.vegetation.clearings());
    }

    /// [r34-trees] (fix pass) Many clearings: the binned lookup answers as
    /// a scan of every disc (the latest that holds the point), and a burn
    /// over a built lot redraws it.
    #[test]
    fn the_clearings_grid_answers_as_a_scan() {
        let mut w = town();
        let mut h = 7u64;
        for k in 0..600 {
            h = crate::hash::mix2(h, k);
            let at = Vec2::new((h % 2000) as f32 - 1000.0, ((h >> 20) % 2000) as f32 - 1000.0);
            let r = 5.0 + ((h >> 40) % 120) as f32;
            if k % 3 == 0 { w.fell_trees(at, r) } else { w.burn_trees(at, r) }
        }
        let scan = |p: Vec2| w.vegetation.clearings().iter().rev().find(|c| c.at.distance_squared(p) <= c.radius * c.radius).map(|c| c.loss);
        for i in -60..60 {
            for j in -60..60 {
                let p = Vec2::new(i as f32 * 17.3, j as f32 * 16.1);
                assert_eq!(w.tree_loss(p), scan(p), "at {p:?}");
            }
        }
        let id = w.lots.keys().next().expect("a lot");
        w.build_on(id);
        let b = w.lots[id].building.expect("built");
        w.drain_events();
        w.burn_trees(w.lots[id].center, 10.0);
        assert!(w.drain_events().iter().any(|e| matches!(e, crate::SimEvent::BuildingChanged(x) if *x == b)), "the lot's kept trees are redrawn");
    }

    /// [r34-trees] The share of its trees a development keeps: by land use
    /// with no district, the story's, then the player's dial.
    #[test]
    fn keep_trees_follows_the_dial_the_story_and_the_land_use() {
        let mut w = town();
        let id = w.lots.keys().next().expect("a lot");
        assert_eq!(w.keep_trees_share(id), 0.6, "an empty residential lot: low houses keep 60 %");
        let c = w.lots[id].center;
        let d = w.create_district(Some("Woods".into())).unwrap();
        w.paint_district_circle(c, 30.0, d).unwrap();
        w.set_district_policy(d, crate::world::PolicyChange { story: Some(Some(crate::stories::Story::EcoVillage)), ..Default::default() }).unwrap();
        assert_eq!(w.keep_trees_share(id), 0.85, "Eco Village builds in the woods");
        w.set_district_keep_trees(d, Some(0.2)).unwrap();
        assert_eq!(w.keep_trees_share(id), 0.2);
        w.set_district_keep_trees(d, Some(3.0)).unwrap();
        assert_eq!(w.keep_trees_share(id), 1.0, "clamped");
        w.set_district_keep_trees(d, None).unwrap();
        assert_eq!(w.keep_trees_share(id), 0.85);
    }
}
