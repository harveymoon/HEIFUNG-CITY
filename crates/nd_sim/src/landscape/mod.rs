//! The land under the city: a heightfield with hills, rivers and streams
//! that carry a current, lakes, a sea coast or islands, and geothermal hot
//! spots. Everything is generated from a seed and a few [`LandscapeParams`]
//! (a preset plus sliders), so the same numbers make the same map; the
//! generated features are saved with the world as well, so a later change to
//! the generator never moves a river under a built city.
//!
//! The simulation is two-dimensional. Heights matter in three places:
//! roads keep gentle grades and bridge water (`World::road_z`), lots on
//! water or on steep ground are not built on, and the renderer draws the
//! ground and lifts everything onto it through [`Ground`], a raster of the
//! *built* ground (natural terrain, cut and filled to the roads and levelled
//! under every lot).
//!
//! Water sits at [`WATER_LEVEL`]; land meets it at [`BANK_HEIGHT`].

use crate::geom::{distance_to_outline, offset_polyline, point_in_polygon, project_on_segment, smoothstep};
use crate::roads::RoadNetwork;
use crate::zoning::{Lot, LotId};
use glam::Vec2;
use rand::Rng;
use serde::{Deserialize, Serialize};
use slotmap::SlotMap;
use std::sync::OnceLock;

mod built_ground;
pub mod cliffs;
pub mod far;
mod features;
mod generate;
mod grade;
mod noise;
mod params;
mod raster;
mod routing;
#[cfg(feature = "probes")]
pub use routing::PROBE_OLD_NEAREST;
pub mod site;
pub mod shoreline;
pub mod site_info;
pub mod tiles;

pub use built_ground::*;
pub use features::*;
pub use grade::*;
pub use noise::*;
pub use params::*;
use raster::*;
pub use raster::{LandReach, LotGround};
pub use routing::*;
pub use site::{LandClass, SiteCover, SiteField, SiteGround, SiteStart, SITE_KEEP_LEVEL, SITE_LAND_MIN};
/// [r25-site] The site file crate (`tools/world_import/crates/wi_site`):
/// the app reads site files through it.
pub use wi_site as site_file;
pub use tiles::*;

/// Height of every water surface.
pub const WATER_LEVEL: f32 = 0.0;
/// Height of the land at the water's edge.
pub const BANK_HEIGHT: f32 = 1.2;
/// Half the side of the generated square (the terrain the renderer draws).
pub const LAND_HALF: f32 = 1800.0;
/// The city basin; the outer hills rise beyond it, as on the old flat map.
pub const BASIN_RADIUS: f32 = 1000.0;
pub const OUTER_HILLS: f32 = 160.0;
/// The middle of the map stays dry so a new city always has room to start.
pub const CLEAR_RADIUS: f32 = 240.0;
/// Steepest bank a dock or port may stand on (rise over run across its
/// footprint). Lots go steeper: see [`MAX_GRADED_SLOPE`].
pub const MAX_LOT_SLOPE: f32 = 0.2;
/// [island-lots] Steepest ground a lot is still built on (rise over run
/// between any two points of it): its pad is levelled to its street and
/// the ground round it cut and filled (`Ground`), terraced down a hillside
/// lot by lot. Anything steeper is a cliff.
pub const MAX_GRADED_SLOPE: f32 = 0.7;
/// [island-lots] Most the natural ground may rise or fall across one lot
/// and still be levelled into a terrace: on a steep hillside only shallow
/// lots fit, on gentle ground deep yards do.
pub const MAX_LOT_RELIEF: f32 = 18.0;
/// [hillside] Steeper than [`MAX_GRADED_SLOPE`] is a hillside, not yet a
/// cliff: homes, shops and clubs are built there on terraces (a cliffside
/// villa, a Hong Kong stair street), not works yards or civic grounds. Past
/// this it is a sheer cliff and nothing is built.
pub const MAX_TERRACE_SLOPE: f32 = 1.8;
/// [hillside] Most rise across a terraced hillside lot. [r4-hillside] Its
/// pad is set within a retaining wall's height (`BENCH_WALL_MAX`) of all its
/// ground where it can be (up to twice that rise, `lot_pad`); past it the
/// hill above its walls is cut back as a rock face and the drop below
/// banked.
pub const MAX_TERRACE_RELIEF: f32 = 40.0;
/// Slowest water a hydro plant can use, in metres per second.
pub const MIN_HYDRO_CURRENT: f32 = 0.8;
/// Height of a bridge deck above the water.
pub const BRIDGE_CLEARANCE: f32 = 7.0;
/// Where the highway runs: two carriageways either side of this line.
pub const HIGHWAY_Y: f32 = 420.0;
/// Half the distance between the highway's carriageway centrelines.
pub const HIGHWAY_HALF_GAP: f32 = 9.0;
pub const HIGHWAY_LANES: u8 = 3;

// ── the world beyond the map ────────────────────────────────────────────────
//
// The highway, the trunk line and any road the player draws to the edge of
// the map lead "elsewhere": they run on far past the playable square, out of
// the camera's sight, and that is where traffic from elsewhere appears and
// where traffic leaving is taken off. Nothing is ever spawned or removed
// where the player can see it.

/// A way whose end reaches this far from the centre (on either axis) has
/// reached the edge of the map and leads elsewhere.
pub const MAP_EDGE: f32 = LAND_HALF - 40.0;
/// The orbit camera's eye and target stay within this square.
pub const CAMERA_BOUND: f32 = LAND_HALF + 200.0;
/// Nothing is seen farther than this from the camera: the fog is solid.
pub const SIGHT: f32 = 2600.0;
/// Ways leading elsewhere run out to this square; their ends are where
/// vehicles from elsewhere enter and where those leaving are removed. It is
/// beyond `SIGHT` from anywhere the camera can be.
pub const WAY_REACH: f32 = 5000.0;
/// The ground is drawn out to this square, past anything in sight.
pub const FAR_GROUND: f32 = WAY_REACH + 300.0;

// ── [r24-edge] the edge ring follows the land owned ────────────────────────
//
// `WAY_REACH`, `FAR_GROUND` and the camera's eye square were fixed numbers
// tuned for the map out to the first ring of bought tiles (6 km across).
// Past that they follow the land owned: the camera may look one tile past
// it (the land for sale next), the eye a little farther, and the ways run
// on past sight from there. Within the first ring nothing changes, so old
// saves behave as they did.

/// Half the side of the land the fixed numbers were tuned for: the
/// starting map and its first ring of tiles.
pub const TUNED_HALF: f32 = LAND_HALF + TILE;
/// How far past what there is to look at the orbit target may go (the
/// camera's `VIEW_MARGIN`: `CAMERA_BOUND` past the starting map, and 100).
pub const VIEW_PAST: f32 = CAMERA_BOUND - LAND_HALF + 100.0;
/// How far past the target's square the eye may go (zoomed out at the
/// edge) before the view slides in.
pub const EYE_ROOM: f32 = 600.0;
/// The farthest ring of tiles the edge ring, the raster and the tile list
/// are made for (15.6 km across, the stretch goal). What can be bought is
/// [`MAX_RING`].
pub const RING_LIMIT: i32 = 6;

/// [r24-edge] The squares (half sides, from the centre) that bound what
/// the camera sees for a given land owned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeRing {
    /// What there is to look at is capped to this square.
    pub look: f32,
    /// The eye stays inside this square.
    pub eye: f32,
    /// Ways to elsewhere run out to this square: where traffic from
    /// elsewhere appears and traffic leaving is taken off, ships leave
    /// across the sea. Past `SIGHT` from anywhere the eye can be.
    pub reach: f32,
    /// The ground under the ways (their graded corridors) is followed out
    /// to this square.
    pub ground: f32,
}

impl EdgeRing {
    /// The fixed numbers, for land out to the first ring.
    pub const TUNED: EdgeRing = EdgeRing { look: FAR_GROUND - 600.0, eye: FAR_GROUND - 100.0, reach: WAY_REACH, ground: FAR_GROUND };

    /// The edge ring for land owned out to `half` (Chebyshev, from the
    /// centre): the fixed numbers within the first ring, past it one tile
    /// to look at, the target's margin and the eye's room past that, and
    /// the ways' ends past sight from the eye.
    pub fn for_owned(half: f32) -> EdgeRing {
        if half <= TUNED_HALF + 1.0 {
            return EdgeRing::TUNED;
        }
        let look = half + TILE;
        let eye = look + VIEW_PAST + EYE_ROOM;
        // (The last lanes of a way stop up to ~150 m short of its end.)
        let reach = ((eye + SIGHT + 300.0) / 100.0).ceil() * 100.0;
        EdgeRing { look, eye, reach, ground: reach + 300.0 }
    }
}

fn chebyshev(p: Vec2) -> f32 {
    p.x.abs().max(p.y.abs())
}

/// A way drawn as `points`, with each end that reaches the edge of the map
/// carried on straight out to `WAY_REACH`. Ends already out there, ends
/// short of the edge and ends running along it are left as they are.
pub fn reach_elsewhere(points: &[Vec2]) -> Vec<Vec2> {
    let mut out = points.to_vec();
    if out.len() < 2 {
        return out;
    }
    let extend = |end: Vec2, prev: Vec2| -> Option<Vec2> {
        let r = chebyshev(end);
        if r < MAP_EDGE - 1.0 || r >= WAY_REACH - 1.0 {
            return None;
        }
        let d = (end - prev).normalize_or_zero();
        // Leaving the map, not running along its edge.
        let outward = if end.x.abs() >= end.y.abs() { d.x * end.x.signum() } else { d.y * end.y.signum() };
        if outward < 0.3 {
            return None;
        }
        let mut t = f32::INFINITY;
        for (pc, dc) in [(end.x, d.x), (end.y, d.y)] {
            if dc.abs() > 1e-4 {
                let k = (WAY_REACH * dc.signum() - pc) / dc;
                if k > 0.0 {
                    t = t.min(k);
                }
            }
        }
        t.is_finite().then(|| end + d * t)
    };
    if let Some(p) = extend(out[out.len() - 1], out[out.len() - 2]) {
        out.push(p);
    }
    if let Some(p) = extend(out[0], out[1]) {
        out.insert(0, p);
    }
    out
}

/// River ends at the edge of the map carried on straight out past sight.
fn extend_off_map(pts: &mut Vec<Vec2>) {
    if pts.len() < 2 {
        return;
    }
    let n = pts.len();
    if chebyshev(pts[n - 1]) >= LAND_HALF - 30.0 {
        let d = (pts[n - 1] - pts[n - 2]).normalize_or_zero();
        pts.push(pts[n - 1] + d * (WAY_REACH + 400.0));
    }
    if chebyshev(pts[0]) >= LAND_HALF - 30.0 {
        let d = (pts[0] - pts[1]).normalize_or_zero();
        let p = pts[0] + d * (WAY_REACH + 400.0);
        pts.insert(0, p);
    }
}

const CELL: f32 = 10.0;
/// [r30-water] A site's water outlines (outer, holes) for cutting lots and
/// its shore lines, from one smooth waterline.
type SiteShore = (Vec<(Vec<Vec2>, Vec<Vec<Vec2>>)>, Vec<Vec<Vec2>>);
/// How far from the water the banks blend into the hills.
const BANK_REACH: f32 = 160.0;
const FAR: f32 = BANK_REACH + 1.0;

// ── the landscape ───────────────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Landscape {
    pub params: LandscapeParams,
    pub rivers: Vec<River>,
    pub lakes: Vec<Lake>,
    pub sea: Option<Sea>,
    pub hot_spots: Vec<HotSpot>,
    /// [r4-tiles] The land bought past the starting map: tiles of
    /// [`TILE`] metres by (column, row), sorted. Only these are saved; the
    /// ground on them is generated from the seed and the features above.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<(i32, i32)>,
    /// [r25-site] The real site the ground is read from (`site`); None on
    /// a generated map. The site file travels with the save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) site: Option<SiteGround>,
    /// [r25-site] The site's water round the land owned, as outlines;
    /// [r30-water] and its shore lines (`shoreline`).
    #[serde(skip)]
    site_polys: OnceLock<SiteShore>,
    /// [r30-water] The site's water outlines as lots were cut against
    /// before r30 (`site_water_polygons_stair`).
    #[serde(skip)]
    stair_polys: OnceLock<Vec<(Vec<Vec2>, Vec<Vec<Vec2>>)>>,
    #[serde(skip)]
    raster: OnceLock<Raster>,
    /// [r4-tiles] The coast and rivers carried on past the map ([`far`]).
    #[serde(skip)]
    far: OnceLock<far::FarCore>,
    /// [r4-tiles] With land bought, the sea as it runs on across it (the
    /// coast carried on past the generated one); None without.
    #[serde(skip)]
    grown_sea: OnceLock<Option<Sea>>,
    /// [review] The water graph and the sea-way grid, kept between
    /// routing calls (they were rebuilt on every one).
    #[serde(skip)]
    water_cache: WaterCache,
    /// [r24-edge] Half the side of the square holding the land owned,
    /// worked out once (`Landscape::owned_half`).
    #[serde(skip)]
    owned_half: OnceLock<f32>,
}

impl Default for Landscape {
    /// The flat map an old save had: no water, hills only outside the basin.
    fn default() -> Self {
        Self { params: LandscapeParams::flat(), rivers: Vec::new(), lakes: Vec::new(), sea: None, hot_spots: Vec::new(), tiles: Vec::new(), site: None, site_polys: OnceLock::new(), stair_polys: OnceLock::new(), raster: OnceLock::new(), far: OnceLock::new(), grown_sea: OnceLock::new(), water_cache: WaterCache::default(), owned_half: OnceLock::new() }
    }
}

impl std::fmt::Debug for Landscape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Landscape({:?}, {} rivers, {} lakes, sea: {}, {} hot spots, site: {:?})", self.params.preset, self.rivers.len(), self.lakes.len(), self.sea.is_some(), self.hot_spots.len(), self.site)
    }
}

#[cfg(test)]
mod tests;
