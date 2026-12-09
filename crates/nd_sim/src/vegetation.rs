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
/// [r34-trees] Land value a wooded home lot adds round itself (the land
/// value's 0..1 scale) for mid and high tier homes, within
/// [`WOODED_REACH`] m: a house in the trees is worth a little more to
/// those who can pay for the quiet (US hedonic studies: 2-7 % more for
/// tree cover on and round the lot; Sander, Polasky & Haight 2010,
/// Ecological Economics 69).
pub const WOODED_LIFT: f32 = 0.03;
pub const WOODED_REACH: f32 = 35.0;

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
    pub clearings: Vec<TreeClearing>,
}

/// At most this many clearings are kept (the oldest merge away first): a
/// fire marks a few discs an hour.
pub const MAX_CLEARINGS: usize = 4096;

impl Vegetation {
    /// What happened to the trees at `p`, the latest loss first.
    pub fn loss_at(&self, p: Vec2) -> Option<TreeLoss> {
        self.clearings.iter().rev().find(|c| c.at.distance_squared(p) <= c.radius * c.radius).map(|c| c.loss)
    }

    /// A stamp of the clearings for the renderer (it redraws the forest
    /// when this moves).
    pub fn stamp(&self) -> u64 {
        self.clearings.iter().fold(self.clearings.len() as u64, |h, c| crate::hash::mix2(h, (c.at.x.to_bits() as u64) << 32 | c.at.y.to_bits() as u64 ^ c.radius.to_bits() as u64 ^ c.loss as u64))
    }

    fn add(&mut self, c: TreeClearing) {
        if c.radius <= 0.0 || !c.at.is_finite() {
            return;
        }
        // The same ground again: grow the newest disc that holds it.
        if let Some(last) = self.clearings.last_mut() {
            if last.loss == c.loss && last.at.distance(c.at) + c.radius <= last.radius {
                return;
            }
        }
        if self.clearings.len() >= MAX_CLEARINGS {
            self.clearings.remove(0);
        }
        self.clearings.push(c);
    }
}

impl World {
    /// [r34-trees] A wildfire burnt the wild trees within `radius` m of
    /// `at`: the renderer draws them as charred snags from the next redraw
    /// (for `r34-wild`'s wildfire). Felled ground stays felled.
    pub fn burn_trees(&mut self, at: Vec2, radius: f32) {
        let day = self.clock.day();
        self.vegetation.add(TreeClearing { at, radius, loss: TreeLoss::Burnt, day });
    }

    /// [r34-trees] The wild trees within `radius` m of `at` were cut down
    /// and cleared (a firebreak, a clearing): open ground.
    pub fn fell_trees(&mut self, at: Vec2, radius: f32) {
        let day = self.clock.day();
        self.vegetation.add(TreeClearing { at, radius, loss: TreeLoss::Felled, day });
    }

    /// [r34-trees] What happened to the wild trees at `p`, if anything.
    pub fn tree_loss(&self, p: Vec2) -> Option<TreeLoss> {
        self.vegetation.loss_at(p)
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
    /// lot (the field is fixed for a map; [`World::reset_wild_cache`] drops
    /// it when the land changes).
    pub fn lot_wild_density(&mut self, id: LotId) -> f32 {
        let Some(c) = self.lots.get(id).map(|l| l.center) else { return 0.0 };
        if let Some(&(at, d)) = self.wild_cache.lots.get(&id) {
            if at == c {
                return d;
            }
        }
        if self.wild_cache.field.is_none() {
            self.wild_cache.field = Some(std::sync::Arc::new(WildField::of(self)));
        }
        let field = self.wild_cache.field.clone().expect("the wild field");
        let d = field.density_wild(c, &self.wild_site(c));
        self.wild_cache.lots.insert(id, (c, d));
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

    /// [r34-trees] How wooded a built lot stays: its wild density times the
    /// share its development kept (0 for a lot in the open or one that kept
    /// nothing).
    pub fn lot_wooded(&mut self, id: LotId) -> f32 {
        let d = self.lot_wild_density(id);
        if d < WOODED_DENSITY {
            return 0.0;
        }
        d * self.keep_trees_share(id)
    }

    /// [r34-trees] The outlines of the lots with something built (or being
    /// built) on them. The open ground's plants keep off them: a built lot
    /// draws the trees its development kept itself. A park outside the
    /// zones (a nature park) is left to the wild trees, as before.
    pub fn built_lot_outlines(&self) -> Vec<Vec<Vec2>> {
        self.lots
            .values()
            .filter(|l| l.polygon.len() >= 3)
            .filter_map(|l| {
                let b = self.buildings.get(l.building?)?;
                if b.land_use == LandUse::Park && !self.zones.contains_key(l.zone) {
                    return None;
                }
                Some(l.polygon.clone())
            })
            .collect()
    }

    /// [r34-trees] A hash of what the wild trees' clearing reads beyond
    /// `World::cleared_ground_key`: which lots are built, each district's
    /// 'keep trees' dial and the burnt and felled ground. The renderer reads
    /// it when `cleared_ground_stamp` moves (and the dials and losses are in
    /// that stamp's day; a dial change redraws its lots at once).
    pub fn wild_clear_key(&self) -> u64 {
        let mut h = self.vegetation.stamp();
        for (id, l) in self.lots.iter() {
            if l.building.is_some() {
                h = crate::hash::mix2(h, crate::hash::mix2(slotmap::Key::data(&id).as_ffi(), l.polygon.len() as u64));
            }
        }
        for d in self.districts.all() {
            h = crate::hash::mix2(h, d.keep_trees.map_or(u64::MAX, |k| k.to_bits() as u64));
        }
        h
    }

    /// [r34-trees] Drop the cached wild densities (a new map, a load, a
    /// new piece of land).
    pub fn reset_wild_cache(&mut self) {
        self.wild_cache = WildCache::default();
    }

    /// [r34-trees] The land value round wooded homes: each built mid or
    /// high tier home lot whose wild density is a grove or more and that
    /// kept at least a third of its trees lifts the land within
    /// [`WOODED_REACH`] by up to [`WOODED_LIFT`] (scaled by how wooded it
    /// stays). Cheap: the densities are cached per lot.
    pub(crate) fn splat_woods(&mut self, b: &mut crate::land_value::LandValueBuilder) {
        let homes: Vec<(LotId, Vec2)> = self
            .lots
            .iter()
            .filter_map(|(id, l)| {
                let bld = self.buildings.get(l.building?)?;
                (bld.land_use == LandUse::Residential && bld.tier != crate::Tier::Low && bld.construction.is_none()).then_some((id, l.center))
            })
            .collect();
        for (id, at) in homes {
            let wooded = self.lot_wooded(id);
            if wooded >= WOODED_DENSITY / 3.0 {
                b.splat(at, WOODED_REACH, WOODED_LIFT * wooded.min(1.0));
            }
        }
    }
}

/// [r34-trees] The wild densities read so far, by lot (not saved).
#[derive(Clone, Default)]
pub struct WildCache {
    field: Option<std::sync::Arc<WildField>>,
    lots: std::collections::HashMap<LotId, (Vec2, f32)>,
}

impl std::fmt::Debug for WildCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WildCache({} lots)", self.lots.len())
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
        let n = w.vegetation.clearings.len();
        w.fell_trees(Vec2::new(511.0, 500.0), 2.0);
        assert_eq!(w.vegetation.clearings.len(), n);
        // Saved and loaded with the world.
        let ron = ron::to_string(&w.vegetation).unwrap();
        let back: Vegetation = ron::from_str(&ron).unwrap();
        assert_eq!(back.clearings, w.vegetation.clearings);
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
