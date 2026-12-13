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
//! - [`Vegetation`]: the one store of ground whose trees were burnt (by a
//!   brush fire, `world/wildfire.rs`) or felled ([`World::burn_trees`],
//!   [`World::fell_trees`]), a grid of cells growing back over
//!   [`REGROW_DAYS`]: the renderer draws the burnt trees as charred snags
//!   and the burnt ground, and leaves the felled ground open.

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

/// [r37-wild] How much a brush fire finds to burn on ground of wild
/// density `density` ([`World::wild_density_at`]) and land cover `class`
/// (a real site's; None on a generated map, read as grass), 0..1: the
/// cover's grass, scrub or crops, more where trees stand. The one fuel
/// rule (`World::fuel_at` adds what never burns: water, roads, built lots,
/// fresh burnt ground).
pub fn fuel(density: f32, class: Option<LandClass>) -> f32 {
    use LandClass as L;
    let base = match class.unwrap_or(L::Grass) {
        L::Trees | L::Mangrove => 0.9,
        L::Shrub => 0.95,
        L::Grass | L::Unknown => 0.8,
        L::Crops | L::Wetland | L::Moss => 0.35,
        L::BuiltUp => 0.3,
        L::Bare => 0.08,
        L::Snow | L::Water => 0.0,
    };
    base * (0.75 + 0.25 * density.clamp(0.0, 1.0))
}

/// Why a piece of ground lost its wild trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TreeLoss {
    /// A wildfire went through: the trees stand as charred snags.
    Burnt,
    /// Cut down and cleared: open ground.
    Felled,
}

/// [r35-burn] Side of the lost-trees grid's cells, metres: a brush fire
/// burns cell by cell on this grid (`world/wildfire.rs`).
pub const LOSS_CELL: f32 = 20.0;
/// Days lost ground takes to grow back (grass comes back in a season; the
/// trees on it stand burnt, or are gone, until [`TREES_BACK`] and young
/// after). Grown back, the cell is forgotten.
pub const REGROW_DAYS: u64 = 120;
/// A cell's loss reads as lost trees ([`World::tree_loss`]) while its
/// freshness ([`Vegetation::fresh`]) is over this.
pub const TREES_BACK: f32 = 0.3;

/// The lost-trees cell holding `p`.
pub fn loss_cell(p: Vec2) -> (i32, i32) {
    ((p.x / LOSS_CELL).floor() as i32, (p.y / LOSS_CELL).floor() as i32)
}

/// The centre of lost-trees cell `c`.
pub fn loss_cell_centre(c: (i32, i32)) -> Vec2 {
    Vec2::new((c.0 as f32 + 0.5) * LOSS_CELL, (c.1 as f32 + 0.5) * LOSS_CELL)
}

/// One cell's loss: what and the day it happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loss {
    pub kind: TreeLoss,
    pub day: u64,
}

/// A disc of lost trees as r34-trees saved them (read from old saves only).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct LegacyClearing {
    at: Vec2,
    radius: f32,
    loss: TreeLoss,
    #[serde(default)]
    day: u64,
}

/// [r35-burn] The one store of lost wild trees and burnt ground (saved): a
/// grid of [`LOSS_CELL`] cells, each burnt or felled on a day and growing
/// back over [`REGROW_DAYS`]. Written only through [`World::burn_trees`]
/// and [`World::fell_trees`], read through [`World::tree_loss`] and
/// [`World::burn_at`]; the fire, the forest, the scatter, the kept trees on
/// built lots and the burnt ground drawn all read it. (Replaces r34-trees'
/// list of discs and r34-wild's `Wild::burnt`; old saves' are moved in by
/// the save migration 20.)
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Vegetation {
    #[serde(default)]
    cells: std::collections::BTreeMap<(i32, i32), Loss>,
    /// r34-trees' discs in an old save (never written).
    #[serde(default, rename = "clearings", skip_serializing)]
    legacy_clearings: Vec<LegacyClearing>,
    /// Bumped on every change (not saved): the renderer's per-frame check.
    #[serde(skip)]
    version: u64,
}

impl Vegetation {
    /// Every lost cell with its loss, in cell order.
    pub fn cells(&self) -> impl Iterator<Item = ((i32, i32), Loss)> + '_ {
        self.cells.iter().map(|(c, l)| (*c, *l))
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Bumped on every change: O(1), read every frame by the renderer.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// How fresh a loss of `day` is on `today`: 1 that day, falling to 0
    /// as the ground grows back over [`REGROW_DAYS`].
    pub fn fresh(loss: Loss, today: u64) -> f32 {
        1.0 - (today.saturating_sub(loss.day) as f32 / REGROW_DAYS as f32).min(1.0)
    }

    /// The loss of cell `c` and its freshness on `today`, if any is left.
    pub fn at_cell(&self, c: (i32, i32), today: u64) -> Option<(TreeLoss, f32)> {
        let l = self.cells.get(&c)?;
        let k = Self::fresh(*l, today);
        (k > 0.0).then_some((l.kind, k))
    }

    /// The loss at `p` and its freshness on `today`.
    pub fn loss_at(&self, p: Vec2, today: u64) -> Option<(TreeLoss, f32)> {
        if self.cells.is_empty() {
            return None;
        }
        self.at_cell(loss_cell(p), today)
    }

    /// Mark cell `c`. Fresh felled ground stays felled when it burns (no
    /// snags on cleared ground). True when it changed.
    fn mark(&mut self, c: (i32, i32), kind: TreeLoss, day: u64) -> bool {
        if kind == TreeLoss::Burnt && self.at_cell(c, day).is_some_and(|(k, f)| k == TreeLoss::Felled && f > TREES_BACK) {
            return false;
        }
        let new = Loss { kind, day };
        if self.cells.insert(c, new) == Some(new) {
            return false;
        }
        self.version += 1;
        true
    }

    /// Forget the cells grown back by `today` (they can burn again, and the
    /// map does not grow without end).
    fn regrow(&mut self, today: u64) {
        let n = self.cells.len();
        self.cells.retain(|_, l| today.saturating_sub(l.day) < REGROW_DAYS);
        if self.cells.len() != n {
            self.version += 1;
        }
    }

    /// [r35-burn] An old save's lost trees moved into the grid: r34-trees'
    /// discs (every cell whose centre a disc holds) and r34-wild's burnt
    /// cells (cell to day). The later loss of a cell wins.
    pub(crate) fn take_legacy(&mut self, wild_burnt: std::collections::BTreeMap<(i32, i32), u64>) {
        for d in std::mem::take(&mut self.legacy_clearings) {
            for c in cells_in_disc(d.at, d.radius) {
                if self.cells.get(&c).is_none_or(|o| o.day <= d.day) {
                    self.cells.insert(c, Loss { kind: d.loss, day: d.day });
                }
            }
        }
        for (c, day) in wild_burnt {
            if self.cells.get(&c).is_none_or(|o| o.day <= day) {
                self.cells.insert(c, Loss { kind: TreeLoss::Burnt, day });
            }
        }
        self.version += 1;
    }
}

/// The cells a disc marks: the one holding its centre and every cell whose
/// centre it holds.
fn cells_in_disc(at: Vec2, radius: f32) -> Vec<(i32, i32)> {
    if !at.is_finite() || !radius.is_finite() {
        return Vec::new();
    }
    let r = radius.max(0.0);
    let (a, b) = (loss_cell(at - Vec2::splat(r)), loss_cell(at + Vec2::splat(r)));
    let mut out = vec![loss_cell(at)];
    for x in a.0..=b.0 {
        for y in a.1..=b.1 {
            if (x, y) != out[0] && loss_cell_centre((x, y)).distance_squared(at) <= r * r {
                out.push((x, y));
            }
        }
    }
    out
}

impl World {
    /// [r35-burn] Burn the wild trees within `radius` m of `at` (every cell
    /// whose centre is in the disc, and the cell holding `at`): a brush
    /// fire's cells (`world/wildfire.rs`). Fresh felled ground stays felled.
    /// The trees there stand as charred snags until the ground grows back
    /// ([`TREES_BACK`]); built lots the disc reaches are drawn again (their
    /// kept trees).
    pub fn burn_trees(&mut self, at: Vec2, radius: f32) {
        self.lose_trees(at, radius, TreeLoss::Burnt);
    }

    /// The wild trees within `radius` m of `at` were cut down and cleared
    /// (a firebreak, a clearing): open ground, on built lots too, growing
    /// back as burnt ground does.
    pub fn fell_trees(&mut self, at: Vec2, radius: f32) {
        self.lose_trees(at, radius, TreeLoss::Felled);
    }

    fn lose_trees(&mut self, at: Vec2, radius: f32, kind: TreeLoss) {
        let day = self.clock.day();
        let mut changed = false;
        for c in cells_in_disc(at, radius) {
            changed |= self.vegetation.mark(c, kind, day);
        }
        if changed {
            // The cells' whole squares, not the disc: the lots they reach.
            self.redraw_lots_in(at, radius.max(0.0) + LOSS_CELL * std::f32::consts::FRAC_1_SQRT_2);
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

    /// Each day: ground grown back is forgotten.
    pub(crate) fn regrow_trees(&mut self) {
        let day = self.clock.day();
        self.vegetation.regrow(day);
    }

    /// [r35-burn] How burnt the ground at `p` is today: 1 freshly burnt,
    /// falling to 0 as it grows back; 0 never burnt (or felled).
    pub fn burn_at(&self, p: Vec2) -> f32 {
        match self.vegetation.loss_at(p, self.clock.day()) {
            Some((TreeLoss::Burnt, k)) => k,
            _ => 0.0,
        }
    }

    /// What happened to the wild trees at `p`, while they have not grown
    /// back ([`TREES_BACK`]): burnt (snags) or felled (open ground).
    pub fn tree_loss(&self, p: Vec2) -> Option<TreeLoss> {
        self.vegetation.loss_at(p, self.clock.day()).filter(|(_, k)| *k > TREES_BACK).map(|(l, _)| l)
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
        {
            let mut cache = self.wild_cache.lock();
            if cache.land != Some(land) {
                *cache = WildCacheInner { land: Some(land), ..Default::default() };
            }
            if let Some(&(at, d)) = cache.lots.get(&id) {
                if at == c {
                    return d;
                }
            }
        }
        let d = self.wild_density_at(c);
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

    /// [r37-wild] The world's wild field (no preserves), built once per
    /// landscape version and cached.
    fn wild_field(&self) -> std::sync::Arc<WildField> {
        let land = self.landscape.version();
        let mut cache = self.wild_cache.lock();
        if cache.land != Some(land) {
            *cache = WildCacheInner { land: Some(land), ..Default::default() };
        }
        cache.field.get_or_insert_with(|| std::sync::Arc::new(WildField::of(self))).clone()
    }

    /// [r37-wild] How wooded the ground at `p` is, 0..1 ([`WildField::density_wild`]
    /// on the land's lie there): the one answer the land value (through
    /// [`World::lot_wild_density`]), the brush fire's fuel and the National
    /// Park's scenery read. A real site's tree cover where it has one, else
    /// the seeded field (the old readers fell back to constants there).
    pub fn wild_density_at(&self, p: Vec2) -> f32 {
        self.wild_field().density_wild(p, &self.wild_site(p))
    }

    /// [r37-wild] (item 32) Is `p` inside the cleared corridor of its
    /// nearest street (carriageway and pavements,
    /// `Segment::corridor_half_width`, and [`ROAD_MARGIN`]) plus `extra`
    /// metres: the sim's one road clearance (the renderer's trees and rocks
    /// read the same rule, `render::ground::Corridors`). A brush fire stops
    /// here (a flat 7 m from the centre line before, so a fire crossed a
    /// wide avenue's pavement).
    pub fn in_way_corridor(&self, p: Vec2, extra: f32) -> bool {
        self.roads.nearest_street(p).is_some_and(|(sid, _, q)| q.distance(p) < self.roads.segment(sid).corridor_half_width() + ROAD_MARGIN + extra)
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

    /// [r37-wild] (item 31) One answer to "how wooded is this ground": a
    /// lot's density is the point density at its middle, and the fire's
    /// fuel grows with it (a forest burns hotter than the meadow beside it,
    /// on a generated map too, where the fuel was a flat 0.7).
    #[test]
    fn wooded_ground_is_one_density_and_feeds_the_fire() {
        let w = town();
        for (id, l) in w.lots.iter() {
            assert_eq!(w.lot_wild_density(id), w.wild_density_at(l.center));
        }
        let field = WildField::new(5, Climate::Temperate);
        let site = Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        let pts: Vec<Vec2> = (0..400).map(|k| Vec2::new((k % 20) as f32 * 97.0, (k / 20) as f32 * 97.0)).collect();
        let (lo, hi) = pts.iter().map(|p| field.density_wild(*p, &site)).fold((1.0f32, 0.0f32), |(a, b), d| (a.min(d), b.max(d)));
        assert!(hi - lo > 0.4, "the field has woods and meadow: {lo}..{hi}");
        assert!(fuel(hi, None) > fuel(lo, None) + 0.05, "woods burn hotter than meadow");
        assert!(fuel(1.0, Some(LandClass::Trees)) > fuel(1.0, Some(LandClass::Crops)));
        assert_eq!(fuel(0.5, Some(LandClass::Water)), 0.0);
        assert!((fuel(0.0, None) - 0.6).abs() < 1e-6 && (fuel(1.0, None) - 0.8).abs() < 1e-6);
    }

    /// [r37-wild] (item 32) The sim's road clearance is the way's corridor
    /// and the margin, as wide as the way is: what the fire stops at.
    #[test]
    fn the_road_clearance_is_the_ways_corridor() {
        let w = town();
        let (sid, _, _) = w.roads.nearest_street(Vec2::new(0.0, 1.0)).expect("the street");
        let clear = w.roads.segment(sid).corridor_half_width() + ROAD_MARGIN;
        assert!(w.in_way_corridor(Vec2::new(0.0, clear - 0.5), 0.0));
        assert!(!w.in_way_corridor(Vec2::new(0.0, clear + 0.5), 0.0));
        assert!(w.in_way_corridor(Vec2::new(0.0, clear + 0.5), 1.0), "and the extra");
    }

    /// [r35-burn] The one store: burnt ground stays burnt (snags), felled
    /// ground felled, the rest untouched; the version moves for the
    /// renderer; the ground grows back and is forgotten; saved and loaded.
    #[test]
    fn burnt_and_felled_ground_is_marked_and_grows_back() {
        let mut w = town();
        let v0 = w.vegetation.version();
        assert_eq!(w.tree_loss(Vec2::new(500.0, 500.0)), None);
        w.burn_trees(Vec2::new(500.0, 500.0), 40.0);
        assert_eq!(w.tree_loss(Vec2::new(520.0, 510.0)), Some(TreeLoss::Burnt));
        assert_eq!(w.tree_loss(Vec2::new(560.0, 500.0)), None);
        assert_eq!(w.burn_at(Vec2::new(500.0, 500.0)), 1.0);
        assert_ne!(w.vegetation.version(), v0);
        w.fell_trees(Vec2::new(510.0, 500.0), 0.0);
        assert_eq!(w.tree_loss(Vec2::new(512.0, 505.0)), Some(TreeLoss::Felled), "the latest loss wins");
        assert_eq!(w.tree_loss(Vec2::new(480.0, 500.0)), Some(TreeLoss::Burnt));
        // Burning fresh felled ground leaves it felled; the same burn twice
        // changes nothing.
        w.burn_trees(Vec2::new(510.0, 500.0), 0.0);
        assert_eq!(w.tree_loss(Vec2::new(512.0, 505.0)), Some(TreeLoss::Felled));
        let v = w.vegetation.version();
        w.burn_trees(Vec2::new(500.0, 500.0), 40.0);
        assert_eq!(w.vegetation.version(), v);
        // Saved and loaded with the world.
        let ron = ron::to_string(&w.vegetation).unwrap();
        let back: Vegetation = ron::from_str(&ron).unwrap();
        assert_eq!(back.cells().collect::<Vec<_>>(), w.vegetation.cells().collect::<Vec<_>>());
        // The trees come back once the loss fades under TREES_BACK, the
        // ground is forgotten after REGROW_DAYS.
        let p = Vec2::new(520.0, 510.0);
        w.clock.tick += (REGROW_DAYS / 2) * 1440;
        assert!(w.burn_at(p) > 0.4 && w.tree_loss(p) == Some(TreeLoss::Burnt), "still burnt half way");
        w.clock.tick += (REGROW_DAYS / 3) * 1440;
        assert!(w.burn_at(p) > 0.0 && w.tree_loss(p).is_none(), "young trees again: {}", w.burn_at(p));
        w.clock.tick += REGROW_DAYS * 1440;
        w.regrow_trees();
        assert!(w.vegetation.is_empty(), "grown back and forgotten");
    }

    /// [r35-burn] Old saves: r34-trees' discs and r34-wild's burnt cells
    /// both land in the one grid (a disc as the cells whose centre it
    /// holds, a wild cell as burnt on its day).
    #[test]
    fn old_saves_lost_trees_move_into_the_grid() {
        let old: Vegetation = ron::from_str("(clearings: [(at: (100.0, 100.0), radius: 25.0, loss: Felled, day: 3)])").unwrap();
        let mut v = old;
        let mut burnt = std::collections::BTreeMap::new();
        burnt.insert(loss_cell(Vec2::new(-50.0, 0.0)), 4u64);
        v.take_legacy(burnt);
        assert_eq!(v.loss_at(Vec2::new(105.0, 105.0), 3), Some((TreeLoss::Felled, 1.0)));
        assert!(v.loss_at(Vec2::new(85.0, 115.0), 3).is_some(), "a cell whose centre the disc holds");
        assert_eq!(v.loss_at(Vec2::new(160.0, 100.0), 3), None);
        assert_eq!(v.loss_at(Vec2::new(-45.0, 5.0), 4), Some((TreeLoss::Burnt, 1.0)));
        assert!(ron::to_string(&v).unwrap().contains("cells") && !ron::to_string(&v).unwrap().contains("clearings"), "the old field is not written");
    }

    /// [r35-burn] A burn over a built lot redraws it (its kept trees).
    #[test]
    fn a_burn_over_a_built_lot_redraws_it() {
        let mut w = town();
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
