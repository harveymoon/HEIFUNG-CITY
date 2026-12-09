//! [r25-site] The ground of a real place: a landscape read from a site file
//! (`wi_site`, `.hfsite`, made by `tools/world_import`) instead of the
//! generator.
//!
//! **What is saved.** [`SiteGround`] travels with the landscape (and so with
//! the save): the site file's own bytes (already compressed; base64 in the
//! RON), where the city's map sits in it (`offset`), the vertical scale and
//! the routed highway and railway. A load never needs the network or the
//! original file, and gives the same ground bit for bit: every height is
//! read from the same 10 m grid by the same code. A later terraform editor
//! writes that same grid (`SiteGround::with_site`).
//!
//! **The frame.** A site is x east, y north, metres from its centre. The
//! game draws sim `y` as render `z`, so *north is -y* in the game (the nav
//! pad's compass, the driving compass, junction names). To show a real
//! place the right way round, a site point (east, north) is the game point
//! `(east - offset.east, offset.north - north)`. The grids line up: offsets
//! are whole cells.
//!
//! **Water (phase 1: all water at 0 m).** The site's water grid, lakes and
//! river lines become the game's water:
//! - sea and tidal flats: sea;
//! - a lake or river reach whose surface is at most [`SITE_KEEP_LEVEL`]
//!   above the sea: water at 0 m (its surface is lowered, its bed dug to
//!   below 0; no land is flooded or flattened);
//! - water higher than that is *dropped*: the lake is a dry hollow at its
//!   real bed height, the stream a dry gully. Each is listed in
//!   [`SiteGround::notes`] (plan R4: water at different heights).
//!
//! The water is kept as a signed distance on the 10 m grid ([`SiteField`]):
//! that is what `water_distance`, `is_water` and the water sheet read. The
//! vector features the rest of the game expects (`rivers`, `lakes`, `sea`)
//! are traced from it once at the start and saved as usual.

use super::*;
use std::sync::Arc;

/// Site water whose surface is at most this far above the sea becomes game
/// water at 0 m; higher water is dropped (a dry hollow, a dry gully).
pub const SITE_KEEP_LEVEL: f32 = 3.0;
/// Dry land never sits lower than this (as the import tool leaves it).
pub const SITE_LAND_MIN: f32 = 0.3;
/// Narrowest water a river line makes on the 10 m grid.
const RIVER_MIN_WIDTH: f32 = 14.0;
/// The rules the water and the ground were derived by; saved, so a later
/// change can keep old cities' ground as it was.
/// - 1 (the first builds, 2026-11-30): water is kept by its level times
///   the vertical scale; a seasonal river (site format 1.1) is water.
/// - 2 [r25-site2]: the site's own level decides (the vertical scale never
///   changes what is water), a seasonal river is a dry bed (bare ground,
///   thinning out where it ends in a marked sink). The second day's builds
///   already worked this way but still wrote 1: a save marked 1 is settled
///   when it is loaded ([`Landscape::settle_site_rules`]).
/// - 3 [r30-water] (PT31-20): a lake that a river runs into and that runs
///   off the site is river water ([`river_lakes`]). A save of rules 2 is
///   moved on by a save migration ([`Landscape::upgrade_site_water`]).
const RULES: u32 = 3;
/// [r34-wild] The cliff rules a new site city's ground is shaped by
/// (`SiteGround::cliffs`; see [`super::cliffs`]): 1 sharpens the 30 m
/// source heights into rock faces where the slope says cliff.
const CLIFFS: u32 = 1;
/// The rules [`Landscape::settle_site_rules`] settles a rules-1 save on.
const RULES_SETTLED: u32 = 2;

fn is_zero(v: &u32) -> bool {
    *v == 0
}
/// A stream no wider than this may run through the middle of the starting
/// map (the city bridges it); wider water there refuses the start.
pub const CENTRE_STREAM_MAX: f32 = 12.0;
/// From the site's edge, the coarse far land takes over over this many metres.
const SITE_SEAM: f32 = 400.0;

const L_NONE: u16 = 0;
const L_SEA: u16 = 1;
const L_LAKE: u16 = 2;
const L_RIVER: u16 = 0x8000;
const L_PENDING: u16 = 0x7FFF;

mod b64 {
    //! The site file's bytes as base64 text in the save.
    use serde::{Deserialize, Deserializer, Serializer};
    use std::sync::Arc;
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(b: &[u8]) -> String {
        let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
        for c in b.chunks(3) {
            let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            s.push(T[(v >> 18) as usize & 63] as char);
            s.push(T[(v >> 12) as usize & 63] as char);
            s.push(if c.len() > 1 { T[(v >> 6) as usize & 63] as char } else { '=' });
            s.push(if c.len() > 2 { T[v as usize & 63] as char } else { '=' });
        }
        s
    }

    pub fn decode(s: &str) -> Result<Vec<u8>, String> {
        let mut rev = [255u8; 256];
        for (i, &c) in T.iter().enumerate() {
            rev[c as usize] = i as u8;
        }
        let bytes = s.as_bytes();
        if bytes.len() % 4 != 0 {
            return Err("site data: bad base64 length".into());
        }
        let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
        for c in bytes.chunks(4) {
            let pad = c.iter().rev().take_while(|&&b| b == b'=').count();
            let mut v = 0u32;
            for (k, &b) in c.iter().enumerate() {
                let x = if k >= 4 - pad { 0 } else { rev[b as usize] };
                if x == 255 {
                    return Err("site data: bad base64 character".into());
                }
                v = v << 6 | x as u32;
            }
            out.push((v >> 16) as u8);
            if pad < 2 {
                out.push((v >> 8) as u8);
            }
            if pad < 1 {
                out.push(v as u8);
            }
        }
        Ok(out)
    }

    thread_local! {
        /// [r25-site2] Set while a save that keeps its site file apart is
        /// written on this thread (`without_file`).
        static APART: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// [r25-site2] Run `f` with the site file left out of whatever it
    /// serialises on this thread (an empty string in its place).
    pub fn without_file<R>(f: impl FnOnce() -> R) -> R {
        struct Reset(bool);
        impl Drop for Reset {
            fn drop(&mut self) {
                APART.with(|a| a.set(self.0));
            }
        }
        let _reset = Reset(APART.with(|a| a.replace(true)));
        f()
    }

    pub fn serialize<S: Serializer>(v: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        if APART.with(|a| a.get()) {
            return s.serialize_str("");
        }
        s.serialize_str(&encode(v))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let s = String::deserialize(d)?;
        decode(&s).map(Arc::new).map_err(serde::de::Error::custom)
    }
}

fn one() -> f32 {
    1.0
}

/// [r25-site2] Run `f` with the site file left out of what it serialises
/// on this thread (`World::write_ron_gz_apart`).
pub fn without_site_file<R>(f: impl FnOnce() -> R) -> R {
    b64::without_file(f)
}

/// A save that does not say: the first rules (settled when it loads).
fn rules_first() -> u32 {
    1
}

pub fn rules_now() -> u32 {
    RULES
}

/// The real site a landscape stands on; saved with it.
#[derive(Clone, Serialize, Deserialize)]
pub struct SiteGround {
    /// The site's name: its coordinates ("22.300°N 114.200°E"), never a
    /// place name.
    #[serde(default)]
    pub label: String,
    /// The site file's content fingerprint, for the log and the UI.
    #[serde(default)]
    pub fingerprint: String,
    /// Side of the site's square, metres.
    pub size_m: f32,
    /// Where the map's centre is in the site: metres east and north of the
    /// site's centre (whole 10 m cells).
    #[serde(default)]
    pub offset: [f32; 2],
    /// Heights are the site's times this (1 = true heights).
    #[serde(default = "one")]
    pub vertical_scale: f32,
    /// Which rules derived the water and the ground (see [`RULES`]).
    #[serde(default = "rules_first")]
    pub rules: u32,
    /// [r31-faraway] A rules-1 save whose water [`Landscape::settle_site_rules`]
    /// checked and kept on rules 1: the settle rule ([`RULES_SETTLED`]) that
    /// kept it, 0 none. Later loads under the same rule skip the check (it
    /// derived the site's water twice on every load); should the settle
    /// rule move on, the save is checked again.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rules_kept_by: u32,
    /// [r34-wild] The cliff rules that shaped the ground ([`CLIFFS`]): 0 on
    /// a city founded before cliffs (its ground stays exactly as it was).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cliffs: u32,
    /// The Köppen climate code of the place ("Csa").
    #[serde(default)]
    pub koppen: String,
    /// The highway's centre line as routed over the ground (carriageways
    /// either side), end to end; empty when none could be laid.
    #[serde(default)]
    pub highway: Vec<Vec2>,
    /// The railway to elsewhere as routed; empty when none could be laid.
    #[serde(default)]
    pub trunk: Vec<Vec2>,
    /// What was done to fit the site into the game: water dropped or
    /// lowered, connections that could not be made.
    #[serde(default)]
    pub notes: Vec<String>,
    /// [r25-site] One line per lake, river reach and dry wash that was
    /// dropped, for the log and the new-game reply (not saved).
    #[serde(skip)]
    pub dropped: Vec<String>,
    /// The site file's bytes (`wi_site` format).
    #[serde(with = "b64")]
    file: Arc<Vec<u8>>,
    #[serde(skip)]
    field: OnceLock<Arc<SiteField>>,
}

impl std::fmt::Debug for SiteGround {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SiteGround({}, {} m, offset {:?}, x{}, {})", self.label, self.size_m, self.offset, self.vertical_scale, self.fingerprint)
    }
}

/// The coarse land beyond the site (the site file's far grids), in the
/// game's frame.
pub(super) struct FarField {
    nx: usize,
    ny: usize,
    x0: f32,
    y0: f32,
    step: f32,
    h: Vec<f32>,
    d: Vec<f32>,
    sea: Vec<bool>,
}

impl FarField {
    fn frac(&self, p: Vec2) -> (usize, usize, f32, f32) {
        let fx = ((p.x - self.x0) / self.step).clamp(0.0, (self.nx - 1) as f32 - 1e-3);
        let fy = ((p.y - self.y0) / self.step).clamp(0.0, (self.ny - 1) as f32 - 1e-3);
        (fx.floor() as usize, fy.floor() as usize, fx.fract(), fy.fract())
    }

    fn sample(&self, g: &[f32], p: Vec2) -> f32 {
        let (i, j, tx, ty) = self.frac(p);
        let k = j * self.nx + i;
        let top = g[k] + (g[k + 1] - g[k]) * tx;
        let bot = g[k + self.nx] + (g[k + self.nx + 1] - g[k + self.nx]) * tx;
        top + (bot - top) * ty
    }

    fn sea_at(&self, p: Vec2) -> bool {
        let (i, j, tx, ty) = self.frac(p);
        self.sea[(j + (ty >= 0.5) as usize) * self.nx + i + (tx >= 0.5) as usize]
    }
}

/// The site as the game reads it: heights, signed distance to water and
/// which water is nearest, on the site's 10 m grid in the game's frame.
/// Derived from the site file (never saved), the same every time.
pub struct SiteField {
    pub(super) n: usize,
    pub(super) x0: f32,
    pub(super) y0: f32,
    pub(super) h: Vec<f32>,
    pub(super) d: Vec<f32>,
    pub(super) label: Vec<u16>,
    far: Option<FarField>,
    /// [r25-site] Tree cover in percent and the land-cover class
    /// ([`LandClass`] as a number) at every node, and the place's climate
    /// normals. Read by the renderer and the weather; nothing in the ground
    /// or the water depends on them.
    tree: Vec<u8>,
    cover: Vec<u8>,
    climate: Option<wi_site::Climate>,
    /// A low reference height of the site's dry land (its 10th percentile):
    /// "how high up" is measured from here, not from the sea.
    h_ref: f32,
    /// [r25-site2] Per kept river (the index in its label): a stream no
    /// wider than [`CENTRE_STREAM_MAX`].
    narrow: Vec<bool>,
    /// [r30-water] Per lake (the index in its label): what [`river_lakes`]
    /// found ([`LAKE_EDGE`], [`LAKE_JOINED`], [`LAKE_RIVER`] bits).
    lake_rule: Vec<u8>,
}

/// [r25-site] What covers the ground at a point of a real site (ESA
/// WorldCover's classes, as the game uses them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LandClass {
    Unknown = 0,
    Trees,
    Shrub,
    Grass,
    Crops,
    /// Real built-up land: empty ground in the game (the player builds).
    BuiltUp,
    Bare,
    Snow,
    Water,
    Wetland,
    Mangrove,
    Moss,
}

impl LandClass {
    pub const ALL: [LandClass; 12] = [
        LandClass::Unknown,
        LandClass::Trees,
        LandClass::Shrub,
        LandClass::Grass,
        LandClass::Crops,
        LandClass::BuiltUp,
        LandClass::Bare,
        LandClass::Snow,
        LandClass::Water,
        LandClass::Wetland,
        LandClass::Mangrove,
        LandClass::Moss,
    ];

    /// From a site file's land-cover code.
    pub fn from_code(c: u8) -> LandClass {
        use wi_site::land_cover as lc;
        match c {
            lc::TREES => LandClass::Trees,
            lc::SHRUBLAND => LandClass::Shrub,
            lc::GRASSLAND => LandClass::Grass,
            lc::CROPLAND => LandClass::Crops,
            lc::BUILT_UP => LandClass::BuiltUp,
            lc::BARE => LandClass::Bare,
            lc::SNOW_ICE => LandClass::Snow,
            lc::WATER => LandClass::Water,
            lc::WETLAND => LandClass::Wetland,
            lc::MANGROVES => LandClass::Mangrove,
            lc::MOSS_LICHEN => LandClass::Moss,
            _ => LandClass::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LandClass::Unknown => "no data",
            LandClass::Trees => "trees",
            LandClass::Shrub => "shrubland",
            LandClass::Grass => "grassland",
            LandClass::Crops => "cropland",
            LandClass::BuiltUp => "built-up (empty ground in the game)",
            LandClass::Bare => "bare or sparse",
            LandClass::Snow => "snow and ice",
            LandClass::Water => "water",
            LandClass::Wetland => "wetland",
            LandClass::Mangrove => "mangroves",
            LandClass::Moss => "moss and lichen",
        }
    }

    /// The most tree density (0..1, the forest field's scale) this cover
    /// lets grow, whatever the tree-cover number says: fields, bare
    /// ground, snow and real towns hold a few trees at most.
    pub fn tree_cap(self) -> f32 {
        match self {
            LandClass::Trees | LandClass::Mangrove | LandClass::Unknown => 1.0,
            LandClass::Shrub | LandClass::Wetland => 0.45,
            LandClass::Grass => 0.4,
            LandClass::BuiltUp => 0.3,
            LandClass::Crops | LandClass::Moss => 0.2,
            LandClass::Bare => 0.1,
            LandClass::Snow | LandClass::Water => 0.0,
        }
    }
}

/// [r25-site] The cover at a point of a real site.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SiteCover {
    pub class: LandClass,
    /// Tree cover, 0..1 (smoothed between the 10 m cells).
    pub tree: f32,
}

impl SiteField {
    fn frac(&self, p: Vec2) -> (usize, usize, f32, f32) {
        let fx = ((p.x - self.x0) / CELL).clamp(0.0, (self.n - 1) as f32 - 1e-3);
        let fy = ((p.y - self.y0) / CELL).clamp(0.0, (self.n - 1) as f32 - 1e-3);
        (fx.floor() as usize, fy.floor() as usize, fx.fract(), fy.fract())
    }

    fn sample(&self, g: &[f32], p: Vec2) -> f32 {
        let (i, j, tx, ty) = self.frac(p);
        let k = j * self.n + i;
        let top = g[k] + (g[k + 1] - g[k]) * tx;
        let bot = g[k + self.n] + (g[k + self.n + 1] - g[k + self.n]) * tx;
        top + (bot - top) * ty
    }

    /// How far `p` is outside the site's square (0 inside).
    fn outside(&self, p: Vec2) -> f32 {
        let hi = Vec2::new(self.x0, self.y0) + Vec2::splat((self.n - 1) as f32 * CELL);
        (self.x0 - p.x).max(p.x - hi.x).max(self.y0 - p.y).max(p.y - hi.y).max(0.0)
    }

    fn blended(&self, g: &[f32], far: impl Fn(&FarField) -> f32, p: Vec2) -> f32 {
        let near = self.sample(g, p);
        let out = self.outside(p);
        match &self.far {
            Some(f) if out > 0.0 => near + (far(f) - near) * smoothstep(0.0, SITE_SEAM, out),
            _ => near,
        }
    }

    /// Natural ground height anywhere: the site's grid, past its edge the
    /// far land.
    pub fn height(&self, p: Vec2) -> f32 {
        self.blended(&self.h, |f| f.sample(&f.h, p), p)
    }

    /// Signed distance to water anywhere, capped like the raster's.
    pub fn water_distance(&self, p: Vec2) -> f32 {
        self.blended(&self.d, |f| f.sample(&f.d, p), p)
    }

    /// The water at or nearest `p`: its label (`L_*`).
    fn label_at(&self, p: Vec2) -> u16 {
        if self.outside(p) > SITE_SEAM * 0.5 {
            return if self.far.as_ref().is_some_and(|f| f.sea_at(p)) { L_SEA } else { L_NONE };
        }
        let (i, j, tx, ty) = self.frac(p);
        self.label[(j + (ty >= 0.5) as usize) * self.n + i + (tx >= 0.5) as usize]
    }

    /// [r25-site] The cover at `p`; `None` past the site's square (the far
    /// land carries no cover data).
    pub fn cover(&self, p: Vec2) -> Option<SiteCover> {
        if self.outside(p) > 0.0 || self.tree.len() != self.n * self.n {
            return None;
        }
        let (i, j, tx, ty) = self.frac(p);
        let k = j * self.n + i;
        let t = |k: usize| self.tree[k] as f32 * 0.01;
        let top = t(k) + (t(k + 1) - t(k)) * tx;
        let bot = t(k + self.n) + (t(k + self.n + 1) - t(k + self.n)) * tx;
        let near = (j + (ty >= 0.5) as usize) * self.n + i + (tx >= 0.5) as usize;
        Some(SiteCover { class: LandClass::ALL[(self.cover[near] as usize).min(LandClass::ALL.len() - 1)], tree: top + (bot - top) * ty })
    }

    /// [r25-site] How far `p` is inside the land the site has data for (its
    /// far grids, or its own square without them): negative past it, where
    /// heights only repeat the data's edge.
    pub fn data_edge(&self, p: Vec2) -> f32 {
        match &self.far {
            Some(f) => {
                let hi = Vec2::new(f.x0 + (f.nx - 1) as f32 * f.step, f.y0 + (f.ny - 1) as f32 * f.step);
                (p.x - f.x0).min(hi.x - p.x).min(p.y - f.y0).min(hi.y - p.y)
            }
            None => -self.outside(p),
        }
    }

    /// The place's climate normals (none on a damaged file).
    pub fn climate(&self) -> Option<&wi_site::Climate> {
        self.climate.as_ref()
    }

    /// The low reference height of the site's dry land.
    pub fn h_ref(&self) -> f32 {
        self.h_ref
    }

    /// Is `p` in the open sea (not a lake or river)?
    pub fn is_sea(&self, p: Vec2) -> bool {
        self.water_distance(p) < 0.0 && self.label_at(p) == L_SEA
    }

    /// [r25-site2] Is the water at or nearest `p` a stream no wider than
    /// [`CENTRE_STREAM_MAX`] (one a street bridges without thought)?
    pub fn narrow_stream(&self, p: Vec2) -> bool {
        let l = self.label_at(p);
        l >= L_RIVER && self.narrow.get((l - L_RIVER) as usize).copied().unwrap_or(false)
    }

    /// The share of far sea along the ray from the centre towards `dir`.
    fn sea_along(&self, dir: Vec2) -> f32 {
        let (mut wet, mut all) = (0.0, 0.0);
        let mut r = 1500.0;
        while r < 20000.0 {
            all += 1.0;
            if self.is_sea(dir * r) {
                wet += 1.0;
            }
            r += 250.0;
        }
        wet / all
    }
}

/// Nearest `true` node to every node (index, `u32::MAX` when there is
/// none): a two-pass vector distance transform.
fn nearest_true(mask: &[bool], nx: usize, ny: usize) -> Vec<u32> {
    let mut src: Vec<u32> = mask.iter().enumerate().map(|(k, &m)| if m { k as u32 } else { u32::MAX }).collect();
    let d2 = |k: usize, s: u32| -> i64 {
        if s == u32::MAX {
            return i64::MAX;
        }
        let (dx, dy) = ((k % nx) as i64 - (s as usize % nx) as i64, (k / nx) as i64 - (s as usize / nx) as i64);
        dx * dx + dy * dy
    };
    let relax = |src: &mut Vec<u32>, k: usize, i: i64, j: i64| {
        if i < 0 || j < 0 || i >= nx as i64 || j >= ny as i64 {
            return;
        }
        let s = src[j as usize * nx + i as usize];
        if d2(k, s) < d2(k, src[k]) {
            src[k] = s;
        }
    };
    for j in 0..ny as i64 {
        for i in 0..nx as i64 {
            let k = j as usize * nx + i as usize;
            for (di, dj) in [(-1, 0), (0, -1), (-1, -1), (1, -1)] {
                relax(&mut src, k, i + di, j + dj);
            }
        }
        for i in (0..nx as i64).rev() {
            relax(&mut src, j as usize * nx + i as usize, i + 1, j);
        }
    }
    for j in (0..ny as i64).rev() {
        for i in (0..nx as i64).rev() {
            let k = j as usize * nx + i as usize;
            for (di, dj) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
                relax(&mut src, k, i + di, j + dj);
            }
        }
        for i in 0..nx as i64 {
            relax(&mut src, j as usize * nx + i as usize, i - 1, j);
        }
    }
    src
}

/// Signed distance to water in metres from a water mask: negative in the
/// water, the waterline half a cell from the last wet node, capped at `cap`.
/// Also the nearest wet node of every node.
fn signed_distance(wet: &[bool], nx: usize, ny: usize, step: f32, cap: f32) -> (Vec<f32>, Vec<u32>) {
    let to_wet = nearest_true(wet, nx, ny);
    let dry: Vec<bool> = wet.iter().map(|w| !w).collect();
    let to_dry = nearest_true(&dry, nx, ny);
    let dist = |k: usize, s: u32| -> f32 {
        if s == u32::MAX {
            return f32::INFINITY;
        }
        let (dx, dy) = ((k % nx) as f32 - (s as usize % nx) as f32, (k / nx) as f32 - (s as usize / nx) as f32);
        (dx * dx + dy * dy).sqrt() * step
    };
    let d = (0..nx * ny).map(|k| if wet[k] { -(dist(k, to_dry[k]) - step * 0.5).min(cap) } else { (dist(k, to_wet[k]) - step * 0.5).min(cap) }).collect();
    (d, to_wet)
}

/// The outlines of a set of grid nodes, each node a square cell: closed
/// rings of cell corners `(i, j)` (corner `(i, j)` is the node's position
/// less half a cell), the set on the left (outer rings anticlockwise in
/// (i, j), holes clockwise). No ring passes a corner twice.
fn trace_rings(i0: usize, j0: usize, i1: usize, j1: usize, member: &dyn Fn(usize, usize) -> bool) -> Vec<Vec<(i32, i32)>> {
    let (w, h) = (i1 - i0 + 1, j1 - j0 + 1);
    let inside = |i: i64, j: i64| i >= i0 as i64 && j >= j0 as i64 && i < i1 as i64 && j < j1 as i64 && member(i as usize, j as usize);
    // Out-edges per corner: bit 0 east, 1 north, 2 west, 3 south.
    let mut out = vec![0u8; w * h];
    let at = |i: i64, j: i64| (j as usize - j0) * w + (i as usize - i0);
    let mut any = false;
    for j in j0 as i64..j1 as i64 {
        for i in i0 as i64..i1 as i64 {
            if !inside(i, j) {
                continue;
            }
            if !inside(i, j - 1) {
                out[at(i, j)] |= 1;
                any = true;
            }
            if !inside(i + 1, j) {
                out[at(i + 1, j)] |= 2;
            }
            if !inside(i, j + 1) {
                out[at(i + 1, j + 1)] |= 4;
            }
            if !inside(i - 1, j) {
                out[at(i, j + 1)] |= 8;
            }
        }
    }
    let mut rings = Vec::new();
    if !any {
        return rings;
    }
    const STEP: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    for start in 0..w * h {
        while out[start] != 0 {
            let dir0 = out[start].trailing_zeros() as usize;
            let (mut i, mut j) = ((start % w + i0) as i64, (start / w + j0) as i64);
            let mut dir = dir0;
            let mut ring: Vec<(i32, i32)> = Vec::new();
            loop {
                out[at(i, j)] &= !(1 << dir);
                ring.push((i as i32, j as i32));
                i += STEP[dir].0;
                j += STEP[dir].1;
                let o = out[at(i, j)];
                if o == 0 {
                    break;
                }
                // Keep to the same cell at a corner two cells share: turn left.
                let left = (dir + 1) % 4;
                let next = [left, dir, (dir + 3) % 4].into_iter().find(|&c| o & (1 << c) != 0);
                match next {
                    Some(c) => dir = c,
                    None => break,
                }
                if at(i, j) == start && dir == dir0 {
                    break;
                }
            }
            // Split at any corner passed twice (two holes meeting at a point).
            let mut stack: Vec<(i32, i32)> = Vec::new();
            let mut seen: std::collections::HashMap<(i32, i32), usize> = Default::default();
            for c in ring {
                if let Some(&k) = seen.get(&c) {
                    let sub: Vec<(i32, i32)> = stack.drain(k..).collect();
                    for s in &sub[1..] {
                        seen.remove(s);
                    }
                    if sub.len() >= 4 {
                        rings.push(sub);
                    }
                    stack.push(c);
                } else {
                    seen.insert(c, stack.len());
                    stack.push(c);
                }
            }
            if stack.len() >= 4 {
                rings.push(stack);
            }
        }
    }
    rings
}

/// Douglas-Peucker on an open run of points.
fn simplify_run(pts: &[Vec2], tol: f32, out: &mut Vec<Vec2>) {
    if pts.len() < 3 {
        out.extend_from_slice(&pts[..pts.len().saturating_sub(1)]);
        return;
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let (mut worst, mut at) = (0.0, 0);
    for (k, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = project_on_segment(*p, a, b).1.distance(*p);
        if d > worst {
            worst = d;
            at = k;
        }
    }
    if worst <= tol {
        out.push(a);
    } else {
        simplify_run(&pts[..=at], tol, out);
        simplify_run(&pts[at..], tol, out);
    }
}

/// An open polyline simplified, ends kept.
fn simplify_line(pts: &[Vec2], tol: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    simplify_run(pts, tol, &mut out);
    if let Some(&l) = pts.last() {
        out.push(l);
    }
    out
}

/// A closed ring simplified (split at its two far-apart points).
fn simplify_ring(ring: &[Vec2], tol: f32) -> Vec<Vec2> {
    if ring.len() < 8 {
        return ring.to_vec();
    }
    let far = (0..ring.len()).max_by(|&a, &b| ring[a].distance_squared(ring[0]).total_cmp(&ring[b].distance_squared(ring[0]))).unwrap_or(ring.len() / 2);
    let mut out = Vec::new();
    simplify_run(&ring[..=far], tol, &mut out);
    let mut back: Vec<Vec2> = ring[far..].to_vec();
    back.push(ring[0]);
    simplify_run(&back, tol, &mut out);
    if out.len() < 3 || crate::geom::self_intersects(&out) {
        return ring.to_vec();
    }
    out
}

fn signed_area(r: &[Vec2]) -> f32 {
    let n = r.len();
    (0..n).map(|k| r[k].perp_dot(r[(k + 1) % n])).sum::<f32>() * 0.5
}

/// [r30-water] A lake reaches the edge of the site (its water runs on
/// past it).
pub const LAKE_EDGE: u8 = 1;
/// A river (not a stream) runs into the lake.
pub const LAKE_JOINED: u8 = 2;
/// The lake is river water (PT31-20).
pub const LAKE_RIVER: u8 = 4;

/// [r30-water] (PT31-20) Lakes that are a river's water. The importer
/// stored the whole tidal Potomac (a kilometre wide, running off the map)
/// as a lake, so ships could not reach it. From rules 3 a lake that
/// reaches the site's edge and that a river (not a stream) runs into is
/// river water: a new river runs down the middle of it from where the
/// river comes in to where it leaves the site, as wide as the water there,
/// carrying that river's water on (its current along the channel); a pond
/// joined to such water (the Tidal Basin) belongs to it too. Every lake's
/// findings are returned (for the ports' reasons), whether or not
/// `convert` changes anything.
#[allow(clippy::too_many_arguments)]
fn river_lakes(n: usize, origin: Vec2, label: &mut [u16], d: &[f32], lake_count: u16, rivers: &mut Vec<River>, narrow: &mut Vec<bool>, convert: bool, notes: &mut Vec<String>) -> Vec<u8> {
    let lc = lake_count as usize;
    let pos = |k: usize| origin + Vec2::new((k % n) as f32, (k / n) as f32) * CELL;
    let is_lake = |l: u16| (L_LAKE..L_PENDING).contains(&l);
    let mut rule = vec![0u8; lc];
    // Per lake: the joining rivers (river -> contacts, a lake node and the
    // river node beside it), the lakes beside it, its nodes.
    let mut joins: Vec<std::collections::BTreeMap<usize, (u32, usize)>> = vec![Default::default(); lc];
    let mut beside: Vec<std::collections::BTreeSet<usize>> = vec![Default::default(); lc];
    let mut nodes: Vec<Vec<usize>> = vec![Vec::new(); lc];
    for k in 0..n * n {
        let l = label[k];
        if !is_lake(l) {
            continue;
        }
        let li = (l - L_LAKE) as usize;
        nodes[li].push(k);
        let (i, j) = (k % n, k / n);
        if i == 0 || j == 0 || i + 1 == n || j + 1 == n {
            rule[li] |= LAKE_EDGE;
        }
        let ns = [(i > 0).then(|| k - 1), (i + 1 < n).then(|| k + 1), (j > 0).then(|| k - n), (j + 1 < n).then(|| k + n)];
        for q in ns.into_iter().flatten() {
            let lq = label[q];
            if lq >= L_RIVER {
                let ri = (lq - L_RIVER) as usize;
                if rivers.get(ri).is_some_and(|r| !r.stream) {
                    rule[li] |= LAKE_JOINED;
                    joins[li].entry(ri).or_insert((0, k)).0 += 1;
                }
            } else if is_lake(lq) && lq != l {
                beside[li].insert((lq - L_LAKE) as usize);
            }
        }
    }
    if !convert {
        return rule;
    }
    let first_new = rivers.len();
    let mut river_of: Vec<Option<u16>> = vec![None; lc];
    let mut arms: Vec<(Vec<usize>, u16)> = Vec::new();
    let on_edge = |k: usize| {
        let (i, j) = (k % n, k / n);
        i == 0 || j == 0 || i + 1 == n || j + 1 == n
    };
    // A channel down the middle of lake `li` to the nodes `exit` allows.
    let channel = |li: usize, exit: &dyn Fn(usize) -> bool, current: f32, rivers: &mut Vec<River>, narrow: &mut Vec<bool>| -> Option<u16> {
        let line = channel_line(n, &nodes[li], d, exit)?;
        let points: Vec<Vec2> = line.iter().map(|&k| pos(k)).collect();
        let points = smooth_line(&points);
        // As wide as the water on average: its area over the channel's
        // length (the distance to the shore is capped, so it cannot say).
        let length = points.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>().max(CELL);
        let width = (nodes[li].len() as f32 * CELL * CELL / length).max(RIVER_MIN_WIDTH);
        // The same water through a wider channel: slower.
        rivers.push(River { points, width, current: (current / width).clamp(0.15, 3.0), stream: false });
        narrow.push(width <= CENTRE_STREAM_MAX);
        Some(L_RIVER + (rivers.len() - 1) as u16)
    };
    for li in 0..lc {
        if rule[li] & (LAKE_EDGE | LAKE_JOINED) != LAKE_EDGE | LAKE_JOINED {
            continue;
        }
        // The river coming in: the widest joining one (then the most
        // contact, then the lowest index); its flow carries on.
        let Some((&ri, _)) = joins[li].iter().max_by(|a, b| rivers[*a.0].width.total_cmp(&rivers[*b.0].width).then(a.1 .0.cmp(&b.1 .0)).then(b.0.cmp(a.0))) else { continue };
        let flow = rivers[ri].current * rivers[ri].width;
        river_of[li] = channel(li, &on_edge, flow, rivers, narrow);
        if let Some(main) = river_of[li] {
            let r = &rivers[(main - L_RIVER) as usize];
            let (line, reach) = (r.points.clone(), (r.width * 0.6).max(ARM_REACH));
            arms.extend(side_arms(n, &nodes[li], d, &pos, &line, reach, rivers, narrow));
        }
    }
    // Ponds joined to that water (the Washington Channel beside the
    // Potomac) are river water too, with a channel of their own out into it.
    loop {
        let mut changed = false;
        for li in 0..lc {
            if river_of[li].is_some() || !beside[li].iter().any(|&o| river_of[o].is_some()) {
                continue;
            }
            let into: std::collections::HashSet<usize> = beside[li].iter().filter(|&&o| river_of[o].is_some()).flat_map(|&o| nodes[o].iter().copied()).collect();
            let mouth = |k: usize| {
                let (i, j) = (k % n, k / n);
                [(i > 0).then(|| k - 1), (i + 1 < n).then(|| k + 1), (j > 0).then(|| k - n), (j + 1 < n).then(|| k + n)].into_iter().flatten().any(|q| into.contains(&q))
            };
            river_of[li] = channel(li, &mouth, 0.0, rivers, narrow);
            changed |= river_of[li].is_some();
        }
        if !changed {
            break;
        }
    }
    let mut moved = 0usize;
    for li in 0..lc {
        if let Some(l) = river_of[li] {
            rule[li] |= LAKE_RIVER;
            for &k in &nodes[li] {
                label[k] = l;
            }
            moved += nodes[li].len();
        }
    }
    for (ks, l) in arms {
        for k in ks {
            label[k] = l;
        }
    }
    if rivers.len() > first_new {
        let widths: Vec<String> = rivers[first_new..].iter().map(|r| format!("{:.0} m", r.width)).collect();
        notes.push(format!("{} lakes ({:.2} km²) that a river runs into and that run off the site are river water ({} channels, {} wide)", river_of.iter().filter(|r| r.is_some()).count(), moved as f32 * CELL * CELL / 1e6, rivers.len() - first_new, widths.join(", ")));
    }
    rule
}

/// [r30-water] The middle of a lake's water from its far end to where it
/// leaves: from the node farthest through the water from the exit (the
/// deepest node `exit` allows: on the site's edge, beside the water a pond
/// runs into), the path through its nodes
/// that keeps farthest from the shore. Nodes in order; None when the lake
/// has no node on the edge. (Every river running into the water is joined
/// to this line by the water graph: it passes within half the water's
/// width of their mouths.)
fn channel_line(n: usize, nodes: &[usize], d: &[f32], exit: &dyn Fn(usize) -> bool) -> Option<Vec<usize>> {
    let exit = nodes.iter().copied().filter(|&k| exit(k)).min_by(|&a, &b| d[a].total_cmp(&d[b]).then(a.cmp(&b)))?;
    let deepest = nodes.iter().map(|&k| -d[k]).fold(CELL, f32::max);
    let index: std::collections::HashMap<usize, usize> = nodes.iter().enumerate().map(|(i, &k)| (k, i)).collect();
    let mut dist = vec![f32::INFINITY; nodes.len()];
    let mut prev = vec![usize::MAX; nodes.len()];
    #[derive(PartialEq)]
    struct Q(f32, usize);
    impl Eq for Q {}
    impl PartialOrd for Q {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Q {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
        }
    }
    let goal = index[&exit];
    // The far end: the most steps through the water from the exit.
    let mut steps = vec![u32::MAX; nodes.len()];
    steps[goal] = 0;
    let mut queue = std::collections::VecDeque::from([goal]);
    while let Some(a) = queue.pop_front() {
        let k = nodes[a];
        let (i, j) = (k % n, k / n);
        for q in [(i > 0).then(|| k - 1), (i + 1 < n).then(|| k + 1), (j > 0).then(|| k - n), (j + 1 < n).then(|| k + n)].into_iter().flatten() {
            if let Some(&b) = index.get(&q) {
                if steps[b] == u32::MAX {
                    steps[b] = steps[a] + 1;
                    queue.push_back(b);
                }
            }
        }
    }
    let s = (0..nodes.len()).filter(|&a| steps[a] != u32::MAX).max_by(|&a, &b| steps[a].cmp(&steps[b]).then(b.cmp(&a)))?;
    dist[s] = 0.0;
    let mut heap = std::collections::BinaryHeap::new();
    heap.push(Q(0.0, s));
    while let Some(Q(c, a)) = heap.pop() {
        if c > dist[a] {
            continue;
        }
        if a == goal {
            break;
        }
        let k = nodes[a];
        let (i, j) = ((k % n) as i64, (k / n) as i64);
        for (di, dj) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (x, y) = (i + di, j + dj);
            if x < 0 || y < 0 || x >= n as i64 || y >= n as i64 {
                continue;
            }
            let Some(&b) = index.get(&(y as usize * n + x as usize)) else { continue };
            let clear = -d[nodes[b]];
            let step = if di != 0 && dj != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
            // Keep to the middle: a step near the shore costs far more.
            let cost = c + step * (deepest / (clear.max(0.0) + CELL * 0.5)).powi(2);
            if cost < dist[b] {
                dist[b] = cost;
                prev[b] = a;
                heap.push(Q(cost, b));
            }
        }
    }
    if !dist[goal].is_finite() {
        return None;
    }
    let mut path = vec![goal];
    while prev[*path.last()?] != usize::MAX {
        path.push(prev[*path.last()?]);
    }
    path.reverse();
    Some(path.into_iter().map(|a| nodes[a]).collect())
}

/// [r30-water] The side arms of a wide water whose middle is `line`: each
/// stretch of it farther than `reach` (at least [`ARM_REACH`]) from the line (the Washington
/// Channel beside the Potomac) gets a channel of its own, from its far end
/// out to the main water, so ships find their way in (the water graph
/// knows a river only near its line). Returns each arm's nodes and label.
#[allow(clippy::too_many_arguments)]
fn side_arms(n: usize, nodes: &[usize], d: &[f32], pos: &dyn Fn(usize) -> Vec2, line: &[Vec2], reach: f32, rivers: &mut Vec<River>, narrow: &mut Vec<bool>) -> Vec<(Vec<usize>, u16)> {
    let far: std::collections::HashSet<usize> = nodes.iter().copied().filter(|&k| line.windows(2).map(|w| project_on_segment(pos(k), w[0], w[1]).1.distance(pos(k))).fold(f32::INFINITY, f32::min) > reach).collect();
    let mut seen: std::collections::HashSet<usize> = Default::default();
    let mut out = Vec::new();
    let all: std::collections::HashSet<usize> = nodes.iter().copied().collect();
    let around = |k: usize| {
        let (i, j) = (k % n, k / n);
        [(i > 0).then(|| k - 1), (i + 1 < n).then(|| k + 1), (j > 0).then(|| k - n), (j + 1 < n).then(|| k + n)].into_iter().flatten()
    };
    for &k0 in nodes {
        if !far.contains(&k0) || !seen.insert(k0) {
            continue;
        }
        let mut comp = vec![k0];
        let mut head = 0;
        while head < comp.len() {
            let k = comp[head];
            head += 1;
            for q in around(k) {
                if far.contains(&q) && seen.insert(q) {
                    comp.push(q);
                }
            }
        }
        if comp.len() < ARM_MIN_NODES {
            continue;
        }
        let set: std::collections::HashSet<usize> = comp.iter().copied().collect();
        let mouth = |k: usize| around(k).any(|q| all.contains(&q) && !set.contains(&q));
        let Some(path) = channel_line(n, &comp, d, &mouth) else { continue };
        let points = smooth_line(&path.iter().map(|&k| pos(k)).collect::<Vec<_>>());
        let length = points.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>().max(CELL);
        let width = (comp.len() as f32 * CELL * CELL / length).max(RIVER_MIN_WIDTH);
        rivers.push(River { points, width, current: 0.15, stream: false });
        narrow.push(width <= CENTRE_STREAM_MAX);
        comp.sort_unstable();
        out.push((comp, L_RIVER + (rivers.len() - 1) as u16));
    }
    out
}

/// Water at least this far from a wide water's middle line (and over 0.6
/// of its width) is a side arm.
const ARM_REACH: f32 = 300.0;
/// A side arm holds at least this many nodes past that reach (2 ha): less
/// is a bay of the main water, which its own channel serves.
const ARM_MIN_NODES: usize = 200;

/// A channel's middle line smoothed (ends kept) and thinned to a point
/// every 40 m or so.
fn smooth_line(pts: &[Vec2]) -> Vec<Vec2> {
    let mut p = pts.to_vec();
    for _ in 0..6 {
        let q = p.clone();
        for k in 1..p.len().saturating_sub(1) {
            p[k] = (q[k - 1] + q[k] * 2.0 + q[k + 1]) * 0.25;
        }
    }
    let mut out = vec![p[0]];
    for &q in &p[1..p.len() - 1] {
        if q.distance(*out.last().unwrap_or(&q)) >= 40.0 {
            out.push(q);
        }
    }
    if let Some(&l) = p.last() {
        if out.len() >= 2 && out.last().is_some_and(|o| o.distance(l) < 15.0) {
            out.pop();
        }
        out.push(l);
    }
    out
}

/// What deriving a site gives: the field, and at a new game the features.
struct Derived {
    field: SiteField,
    rivers: Vec<River>,
    lakes: Vec<Lake>,
    sea: Option<Sea>,
    notes: Vec<String>,
    /// One line per dropped lake, reach and wash.
    detail: Vec<String>,
}

fn derive(site: &wi_site::Site, offset: [f32; 2], vs: f32, features: bool, rules: u32, cliffs: u32) -> Derived {
    use wi_site::WaterKind as W;
    let n = site.height.spec.nx as usize;
    let half = (n - 1) as f32 * CELL * 0.5;
    let (ox, oy) = (offset[0], offset[1]);
    let (x0, y0) = (-half - ox, oy - half);
    // Game node (i, j) is site node (i, n-1-j).
    let sidx = |k: usize| (n - 1 - k / n) * n + k % n;
    let pos = |k: usize| Vec2::new(x0 + (k % n) as f32 * CELL, y0 + (k / n) as f32 * CELL);
    let to_game = |x: f32, y: f32| Vec2::new(x - ox, oy - y);
    let total = n * n;
    let mut notes: Vec<String> = Vec::new();
    // Every dropped lake and reach, one line each (for the log).
    let mut detail: Vec<String> = Vec::new();

    // The water surface at every wet site node.
    let kind: Vec<u8> = (0..total).map(|k| site.water.data[sidx(k)]).collect();
    let sh: Vec<f32> = (0..total).map(|k| site.height.data[sidx(k)]).collect();
    let mut surf = vec![f32::NAN; total];
    for k in 0..total {
        if kind[k] == W::Sea as u8 || kind[k] == W::Tidal as u8 {
            surf[k] = 0.0;
        } else if kind[k] == W::Lake as u8 {
            let id = site.lake_id.data[sidx(k)] as usize;
            surf[k] = site.lakes.get(id.wrapping_sub(1)).map_or(0.0, |l| l.level_m);
        }
    }
    // River nodes take the surface of the nearest point of a river line.
    let node_range = |lo: f32, hi: f32, o: f32| -> (usize, usize) {
        let a = (((lo - o) / CELL).ceil().max(0.0) as usize).min(n - 1);
        let b = (((hi - o) / CELL).floor().max(0.0) as usize).min(n - 1);
        (a, b)
    };
    let mut near = vec![f32::INFINITY; total];
    // [r25-site] A seasonal river (format 1.1: a dry wash) is never water
    // (it was under the first rules).
    let wash = |r: &wi_site::River| r.seasonal && rules >= 2;
    for r in site.rivers.iter().filter(|r| !wash(r)) {
        for p in &r.points {
            let g = to_game(p.x, p.y);
            let reach = (p.width_m * 0.75).max(30.0);
            let (i0, i1) = node_range(g.x - reach, g.x + reach, x0);
            let (j0, j1) = node_range(g.y - reach, g.y + reach, y0);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = j * n + i;
                    if kind[k] != W::River as u8 {
                        continue;
                    }
                    let d = pos(k).distance_squared(g);
                    if d <= reach * reach && d < near[k] {
                        near[k] = d;
                        surf[k] = p.surface_m;
                    }
                }
            }
        }
    }
    let neighbours = |k: usize| {
        let (i, j) = (k % n, k / n);
        [(i > 0).then(|| k - 1), (i + 1 < n).then(|| k + 1), (j > 0).then(|| k - n), (j + 1 < n).then(|| k + n)].into_iter().flatten()
    };
    // Wide channels: the surface spreads from the nodes the lines reached.
    let mut queue: std::collections::VecDeque<usize> = (0..total).filter(|&k| kind[k] == W::River as u8 && !surf[k].is_nan()).collect();
    while let Some(k) = queue.pop_front() {
        for q in neighbours(k) {
            if kind[q] == W::River as u8 && surf[q].is_nan() {
                surf[q] = surf[k];
                queue.push_back(q);
            }
        }
    }
    // River water no line runs through: at the sea's level when it joins
    // the sea, else just under its banks.
    for k0 in 0..total {
        if kind[k0] != W::River as u8 || !surf[k0].is_nan() {
            continue;
        }
        let mut comp = vec![k0];
        surf[k0] = 0.0;
        let (mut head, mut sea, mut bank) = (0, false, f32::INFINITY);
        while head < comp.len() {
            let k = comp[head];
            head += 1;
            for q in neighbours(k) {
                if kind[q] == W::River as u8 && surf[q].is_nan() {
                    surf[q] = 0.0;
                    comp.push(q);
                } else if kind[q] == W::Sea as u8 || kind[q] == W::Tidal as u8 {
                    sea = true;
                } else if kind[q] == W::Land as u8 {
                    bank = bank.min(sh[q]);
                }
            }
        }
        let level = if sea || !bank.is_finite() { 0.0 } else { (bank - 0.4).max(0.0) };
        for k in comp {
            surf[k] = level;
        }
    }
    // The site's own level decides (not the scaled one: the vertical scale
    // must not change what is water). The first rules scaled it.
    let keep = |s: f32| if rules >= 2 { s <= SITE_KEEP_LEVEL } else { s * vs <= SITE_KEEP_LEVEL };

    // The game's rivers: each site line's stretches low enough to keep.
    let mut rivers: Vec<River> = Vec::new();
    let mut narrow: Vec<bool> = Vec::new();
    let (mut dry_m, mut dry_reaches, mut dry_top, mut lowered_top) = (0.0f32, 0usize, 0.0f32, 0.0f32);
    let (mut washes, mut wash_m) = (0usize, 0.0f32);
    let line_len = |r: &wi_site::River| r.points.windows(2).map(|w| Vec2::new(w[0].x, w[0].y).distance(Vec2::new(w[1].x, w[1].y))).sum::<f32>();
    for (ri, r) in site.rivers.iter().enumerate() {
        if wash(r) {
            washes += 1;
            wash_m += line_len(r);
            detail.push(format!("river {ri} (source {}): seasonal dry wash, {:.2} km, kept as dry ground", r.source_id, line_len(r) / 1000.0));
            continue;
        }
        let mut run: Vec<&wi_site::RiverPoint> = Vec::new();
        let mut dropped = 0.0;
        let flush = |run: &mut Vec<&wi_site::RiverPoint>, rivers: &mut Vec<River>, narrow: &mut Vec<bool>| {
            if run.len() >= 2 {
                let mut ws: Vec<f32> = run.iter().map(|p| p.width_m).collect();
                ws.sort_by(f32::total_cmp);
                let w = ws[ws.len() / 2];
                let mut ds: Vec<f32> = run.iter().map(|p| (p.surface_m - p.bed_m).max(0.3)).collect();
                ds.sort_by(f32::total_cmp);
                let depth = ds[ds.len() / 2];
                let current = (r.mean_flow_m3s / (w.max(1.0) * depth)).clamp(0.15, 3.0);
                let points: Vec<Vec2> = run.iter().map(|p| to_game(p.x, p.y)).collect();
                rivers.push(River { points, width: w.max(RIVER_MIN_WIDTH), current, stream: r.stream });
                narrow.push(w <= CENTRE_STREAM_MAX);
            }
            run.clear();
        };
        for (k, p) in r.points.iter().enumerate() {
            if keep(p.surface_m) {
                lowered_top = lowered_top.max(p.surface_m);
                run.push(p);
            } else {
                flush(&mut run, &mut rivers, &mut narrow);
                dry_top = dry_top.max(p.surface_m);
                if k > 0 {
                    dropped += Vec2::new(p.x, p.y).distance(Vec2::new(r.points[k - 1].x, r.points[k - 1].y));
                }
            }
        }
        flush(&mut run, &mut rivers, &mut narrow);
        if dropped > 0.0 {
            dry_m += dropped;
            dry_reaches += 1;
            let top = r.points.iter().map(|p| p.surface_m).fold(0.0f32, f32::max);
            detail.push(format!("river {ri} (source {}): {:.2} km above {SITE_KEEP_LEVEL:.0} m (water up to {top:.1} m) dropped: dry gully", r.source_id, dropped / 1000.0));
        }
    }
    if washes > 0 {
        notes.push(format!("{washes} seasonal rivers ({:.1} km in all) are dry washes: kept as dry ground, no water", wash_m / 1000.0));
    }
    if dry_reaches > 0 {
        notes.push(format!("water above the sea (R4): {dry_reaches} river reaches, {:.1} km in all, with water up to {dry_top:.1} m above the sea are dry gullies (kept as ground, no water)", dry_m / 1000.0));
    }

    // Labels: which water every wet node is.
    let mut label = vec![L_NONE; total];
    let mut lake_nodes = vec![0u32; site.lakes.len()];
    for k in 0..total {
        if kind[k] == W::Sea as u8 || kind[k] == W::Tidal as u8 {
            label[k] = L_SEA;
        } else if kind[k] == W::Lake as u8 {
            let id = site.lake_id.data[sidx(k)] as usize;
            if id >= 1 && id <= site.lakes.len() && keep(site.lakes[id - 1].level_m) {
                label[k] = L_PENDING - id as u16;
                lake_nodes[id - 1] += 1;
            }
        } else if kind[k] == W::River as u8 && keep(surf[k]) {
            label[k] = L_PENDING;
        }
    }
    // Rivers kept: the nodes within half a width of each line.
    let mut rdist = vec![f32::INFINITY; total];
    for (ri, r) in rivers.iter().enumerate() {
        let hw = r.width * 0.5;
        for w in r.points.windows(2) {
            let (i0, i1) = node_range(w[0].x.min(w[1].x) - hw, w[0].x.max(w[1].x) + hw, x0);
            let (j0, j1) = node_range(w[0].y.min(w[1].y) - hw, w[0].y.max(w[1].y) + hw, y0);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = j * n + i;
                    let d = project_on_segment(pos(k), w[0], w[1]).1.distance(pos(k));
                    // [r30-water] From rules 3 the wider river's water wins
                    // (a stream's line running on through a wide river's
                    // water to meet its line is that river's water).
                    let wider = |l: u16| rules >= 3 && l >= L_RIVER && rivers.get((l - L_RIVER) as usize).is_some_and(|o| o.width > r.width);
                    let narrower = |l: u16| rules >= 3 && l >= L_RIVER && rivers.get((l - L_RIVER) as usize).is_some_and(|o| o.width < r.width);
                    let better = if rules >= 3 { !wider(label[k]) && (narrower(label[k]) || d < rdist[k]) } else { d < rdist[k] };
                    if d <= hw && better && (label[k] == L_NONE || label[k] == L_PENDING || label[k] >= L_RIVER) {
                        rdist[k] = d;
                        label[k] = L_RIVER + ri as u16;
                    }
                }
            }
        }
    }
    // The rest of a wide channel belongs to the river running through it:
    // [r30-water] from rules 3 the widest first (it takes its water whole;
    // the nearest line's water had straight edges across a wide river, and
    // a stream's line through it made part of it a stream).
    let mut order: Vec<usize> = (0..rivers.len()).collect();
    if rules >= 3 {
        order.sort_by(|&a, &b| rivers[b].width.total_cmp(&rivers[a].width).then(a.cmp(&b)));
    }
    let mut seeds: Vec<Vec<usize>> = vec![Vec::new(); rivers.len()];
    for k in 0..total {
        if label[k] >= L_RIVER {
            if let Some(v) = seeds.get_mut((label[k] - L_RIVER) as usize) {
                v.push(k);
            }
        }
    }
    let waves: Vec<Vec<usize>> = if rules >= 3 { order.iter().map(|&ri| std::mem::take(&mut seeds[ri])).collect() } else { vec![(0..total).filter(|&k| label[k] >= L_RIVER).collect()] };
    for wave in waves {
        let mut queue: std::collections::VecDeque<usize> = wave.into();
        while let Some(k) = queue.pop_front() {
            for q in neighbours(k) {
                if label[q] == L_PENDING {
                    label[q] = label[k];
                    queue.push_back(q);
                }
            }
        }
    }
    // Lakes: the kept site lakes in their order, then river water no line
    // runs through (sea when it joins the sea).
    let mut lake_of_site = vec![u16::MAX; site.lakes.len()];
    let mut lake_count = 0u16;
    let (mut high_lakes, mut high_area, mut high_top, mut small) = (0usize, 0.0f32, 0.0f32, 0usize);
    for (k, l) in site.lakes.iter().enumerate() {
        if !keep(l.level_m) {
            high_lakes += 1;
            high_area += l.area_m2;
            high_top = high_top.max(l.level_m);
            detail.push(format!("lake {}: level {:.1} m, {:.3} km² dropped: dry hollow", l.id, l.level_m, l.area_m2 / 1e6));
        } else if lake_nodes[k] >= 4 {
            lake_of_site[k] = lake_count;
            lake_count += 1;
            lowered_top = lowered_top.max(l.level_m);
        } else {
            small += 1;
            detail.push(format!("lake {}: level {:.1} m, under 4 cells: dry ground", l.id, l.level_m));
        }
    }
    for k in 0..total {
        let l = label[k];
        if l > L_SEA && l < L_PENDING {
            let id = (L_PENDING - l) as usize;
            label[k] = if lake_of_site[id - 1] == u16::MAX { L_NONE } else { L_LAKE + lake_of_site[id - 1] };
        }
    }
    for k0 in 0..total {
        if label[k0] != L_PENDING {
            continue;
        }
        let mut comp = vec![k0];
        label[k0] = L_NONE;
        let (mut head, mut sea) = (0, false);
        while head < comp.len() {
            let k = comp[head];
            head += 1;
            for q in neighbours(k) {
                if label[q] == L_PENDING {
                    label[q] = L_NONE;
                    comp.push(q);
                } else if label[q] == L_SEA {
                    sea = true;
                }
            }
        }
        let l = if sea {
            L_SEA
        } else if comp.len() >= 4 {
            lake_count += 1;
            L_LAKE + lake_count - 1
        } else {
            L_NONE
        };
        for k in comp {
            label[k] = l;
        }
    }
    if high_lakes > 0 {
        notes.push(format!("water above the sea (R4): {high_lakes} lakes, {:.2} km² in all, with water up to {high_top:.1} m above the sea are dry hollows (their beds kept as ground, no water)", high_area / 1e6));
    }
    if small > 0 {
        notes.push(format!("{small} ponds smaller than 4 cells are dry ground"));
    }
    if lowered_top > 0.5 {
        notes.push(format!("water above the sea (R4): rivers and lakes up to {lowered_top:.1} m above the sea are drawn at sea level (their beds dug lower; limit {SITE_KEEP_LEVEL:.0} m)"));
    }

    // The signed distance and the ground.
    let wet: Vec<bool> = label.iter().map(|&l| l != L_NONE).collect();
    let (d, to_wet) = signed_distance(&wet, n, n, CELL, FAR);
    // [r30-water] (PT31-20) A lake that is really a river's water (one a
    // river runs into and that runs off the site) becomes river water.
    let lake_rule = river_lakes(n, Vec2::new(x0, y0), &mut label, &d, lake_count, &mut rivers, &mut narrow, rules >= 3, &mut notes);
    for k in 0..total {
        if !wet[k] && d[k] < FAR && to_wet[k] != u32::MAX {
            label[k] = label[to_wet[k] as usize];
        }
    }
    let mut raised = 0usize;
    let h: Vec<f32> = (0..total)
        .map(|k| {
            let s = sh[k] * vs;
            if wet[k] {
                // A shelving bed from the waterline, or the site's own
                // (the sea floor) where that is deeper.
                s.min(-0.5 - 0.3 * (-d[k] - CELL * 0.5).clamp(0.0, 12.0))
            } else {
                if s < SITE_LAND_MIN {
                    raised += 1;
                }
                s.max(SITE_LAND_MIN)
            }
        })
        .collect();
    let mut h = h;
    if cliffs >= 1 {
        let arid = super::cliffs::arid_koppen(&site.climate.koppen_code);
        let sharpened = super::cliffs::sharpen_cliffs(&mut h, &wet, n, arid);
        if sharpened > 0 {
            notes.push(format!("cliffs: {sharpened} cells of steep ground ({:.2} km²) sharpened into rock faces{}", sharpened as f32 * CELL * CELL / 1e6, if arid { " with ledges (arid canyon country)" } else { "" }));
        }
    }
    if raised > 0 {
        notes.push(format!("{raised} cells of dry ground below {SITE_LAND_MIN} m ({:.2} km²: beds of dropped water, land below the sea) were raised to it", raised as f32 * CELL * CELL / 1e6));
    }

    // The far land.
    let far = site.far.as_ref().map(|f| {
        let s = f.height.spec;
        let (nx, ny) = (s.nx as usize, s.ny as usize);
        let fidx = |k: usize| (ny - 1 - k / nx) * nx + k % nx;
        let north = s.origin_y as f32 + (ny - 1) as f32 * s.spacing_m as f32;
        let fk: Vec<u8> = (0..nx * ny).map(|k| f.water.data[fidx(k)]).collect();
        let fh: Vec<f32> = (0..nx * ny).map(|k| f.height.data[fidx(k)] * vs).collect();
        let fwet: Vec<bool> = (0..nx * ny).map(|k| fk[k] == W::Sea as u8 || fk[k] == W::Tidal as u8 || (fk[k] != W::Land as u8 && f.height.data[fidx(k)] <= SITE_KEEP_LEVEL)).collect();
        let (fd, _) = signed_distance(&fwet, nx, ny, s.spacing_m as f32, FAR);
        let h = (0..nx * ny).map(|k| if fwet[k] { fh[k].min(-1.5) } else { fh[k].max(SITE_LAND_MIN) }).collect();
        let sea = (0..nx * ny).map(|k| fwet[k] && (fk[k] == W::Sea as u8 || fk[k] == W::Tidal as u8)).collect();
        FarField { nx, ny, x0: s.origin_x as f32 - ox, y0: oy - north, step: s.spacing_m as f32, h, d: fd, sea }
    });
    let mut tree: Vec<u8> = (0..total).map(|k| site.tree_cover.data[sidx(k)]).collect();
    let mut cover: Vec<u8> = (0..total).map(|k| LandClass::from_code(site.land_cover.data[sidx(k)]) as u8).collect();
    // [r25-site2] Dry beds (seasonal rivers) are drawn: bare ground with no
    // trees along the line, as wide as the bed. A bed narrower than the
    // grid is broken up, more the narrower it is, so one that ends in a
    // marked sink (its width tapering to 2 m over the last 200 m) fades
    // out instead of stopping dead.
    if rules >= 2 {
        for r in site.rivers.iter().filter(|r| wash(r)) {
            for w in r.points.windows(2) {
                let (a, b) = (to_game(w[0].x, w[0].y), to_game(w[1].x, w[1].y));
                let reach = (w[0].width_m.max(w[1].width_m) * 0.5).max(CELL * 0.5);
                let (i0, i1) = node_range(a.x.min(b.x) - reach, a.x.max(b.x) + reach, x0);
                let (j0, j1) = node_range(a.y.min(b.y) - reach, a.y.max(b.y) + reach, y0);
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        let k = j * n + i;
                        if wet[k] {
                            continue;
                        }
                        let (t, q) = project_on_segment(pos(k), a, b);
                        let width = w[0].width_m + (w[1].width_m - w[0].width_m) * t;
                        let d = q.distance(pos(k));
                        let on = if width >= CELL { d <= width * 0.5 } else { d <= CELL * 0.5 && (crate::hash::mix(k as u64, 0x5EA5) % 1000) as f32 * 0.001 < width / CELL };
                        if on {
                            cover[k] = LandClass::Bare as u8;
                            tree[k] = 0;
                        }
                    }
                }
            }
        }
    }
    let h_ref = {
        // Every 7th dry node is plenty for a percentile.
        let mut dry: Vec<f32> = (0..total).step_by(7).filter(|&k| !wet[k]).map(|k| h[k]).collect();
        if dry.is_empty() {
            0.0
        } else {
            let k = dry.len() / 10;
            *dry.select_nth_unstable_by(k, f32::total_cmp).1
        }
    };
    let field = SiteField { n, x0, y0, h, d, label, far, tree, cover, climate: Some(site.climate.clone()), h_ref, narrow, lake_rule };
    if !features {
        return Derived { field, rivers: Vec::new(), lakes: Vec::new(), sea: None, notes, detail };
    }

    // The vector features: lake outlines and the sea's shores.
    let corner = |c: (i32, i32)| Vec2::new(x0 + (c.0 as f32 - 0.5) * CELL, y0 + (c.1 as f32 - 0.5) * CELL);
    let label = &field.label;
    let mut lakes: Vec<Lake> = Vec::new();
    if lake_count > 0 {
        // Each lake's nodes' bounds, then its outline traced inside them.
        let mut bounds = vec![(usize::MAX, usize::MAX, 0usize, 0usize, Vec2::ZERO, 0u32); lake_count as usize];
        for k in 0..total {
            if wet[k] && label[k] >= L_LAKE && label[k] < L_PENDING {
                let b = &mut bounds[(label[k] - L_LAKE) as usize];
                let (i, j) = (k % n, k / n);
                *b = (b.0.min(i), b.1.min(j), b.2.max(i), b.3.max(j), b.4 + pos(k), b.5 + 1);
            }
        }
        for (li, b) in bounds.iter().enumerate() {
            let want = L_LAKE + li as u16;
            let rings = if b.5 == 0 { Vec::new() } else { trace_rings(b.0, b.1, b.2 + 1, b.3 + 1, &|i, j| wet[j * n + i] && label[j * n + i] == want) };
            let outline = rings.into_iter().map(|r| r.into_iter().map(corner).collect::<Vec<Vec2>>()).max_by(|a, b| signed_area(a).total_cmp(&signed_area(b))).map(|r| simplify_ring(&r, 3.6)).unwrap_or_default();
            let center = if b.5 > 0 { b.4 / b.5 as f32 } else { Vec2::ZERO };
            // (An empty outline keeps the lake's place in the list.)
            lakes.push(Lake { outline, center });
        }
    }
    let mut sea = None;
    if wet.iter().zip(label.iter()).any(|(w, l)| *w && *l == L_SEA) || field.far.as_ref().is_some_and(|f| f.sea.iter().any(|s| *s)) {
        let rings = trace_rings(0, 0, n, n, &|i, j| wet[j * n + i] && label[j * n + i] == L_SEA);
        let on_edge = |c: &(i32, i32)| c.0 == 0 || c.1 == 0 || c.0 == n as i32 || c.1 == n as i32;
        let mut islands: Vec<Vec<Vec2>> = Vec::new();
        let mut coasts: Vec<Vec<Vec2>> = Vec::new();
        for r in rings {
            if !r.iter().any(on_edge) {
                let ring: Vec<Vec2> = r.into_iter().map(corner).collect();
                if ring.len() >= 4 {
                    islands.push(simplify_ring(&ring, 3.6));
                }
                continue;
            }
            // A shore that runs off the site: only its stretches clear of
            // the site's edge are shore (the sea goes on past the edge).
            let m = r.len();
            let start = (0..m).find(|&k| on_edge(&r[k]) && !on_edge(&r[(k + 1) % m])).unwrap_or(0);
            let mut run: Vec<Vec2> = Vec::new();
            for s in 0..=m {
                let c = r[(start + s) % m];
                if on_edge(&c) {
                    if run.len() >= 2 {
                        run.push(corner(c));
                        coasts.push(simplify_line(&run, 3.6));
                    }
                    run.clear();
                    run.push(corner(c));
                } else {
                    run.push(corner(c));
                }
            }
        }
        coasts.retain(|c| crate::geom::path_length(c) >= 40.0);
        coasts.sort_by(|a, b| crate::geom::path_length(b).total_cmp(&crate::geom::path_length(a)));
        let coast = if coasts.is_empty() { Vec::new() } else { coasts.remove(0) };
        // Out to sea: where the far land shows the most open water.
        let outward = (0..16).map(|k| Vec2::from_angle(k as f32 / 16.0 * std::f32::consts::TAU)).map(|dir| (field.sea_along(dir), dir)).fold((-1.0, Vec2::NEG_Y), |best, c| if c.0 > best.0 + 1e-4 { c } else { best }).1;
        let big = 60_000.0;
        sea = Some(Sea { outline: vec![Vec2::new(-big, -big), Vec2::new(big, -big), Vec2::new(big, big), Vec2::new(-big, big)], islands, coast, more_coasts: coasts, outward: SeaExit::Toward(outward) });
    }
    Derived { field, rivers, lakes, sea, notes, detail }
}



/// [r25-site2] The water of a site as the game will have it, per site node
/// (the site file's own node order): made by the same derivation the game
/// runs ([`derive`]), so the New Game picture and checks show exactly the
/// water the city gets. The vertical scale does not change it.
pub struct SiteWater {
    /// Nodes along a side.
    pub n: usize,
    /// Per node: [`SiteWater::DRY`], `SEA`, `LAKE`, `RIVER` or `STREAM`
    /// (a river no wider than [`CENTRE_STREAM_MAX`]).
    pub kind: Vec<u8>,
}

impl SiteWater {
    pub const DRY: u8 = 0;
    pub const SEA: u8 = 1;
    pub const LAKE: u8 = 2;
    pub const RIVER: u8 = 3;
    pub const STREAM: u8 = 4;

    /// The game's water on `site` (takes a moment: once per site opened).
    pub fn of(site: &wi_site::Site) -> SiteWater {
        Self::of_rules(site, RULES)
    }

    /// [r30-water] The water as the game made it under the water rules
    /// `rules` (for before/after pictures).
    pub fn of_rules(site: &wi_site::Site, rules: u32) -> SiteWater {
        let n = site.height.spec.nx as usize;
        if site.height.spec.ny as usize != n || n < 2 || site.water.data.len() != n * n {
            return SiteWater { n: 0, kind: Vec::new() };
        }
        let f = derive(site, [0.0, 0.0], 1.0, false, rules, 0).field;
        let mut kind = vec![Self::DRY; n * n];
        for k in 0..n * n {
            if f.d[k] >= 0.0 {
                continue;
            }
            let l = f.label[k];
            // Game node (i, j) is site node (i, n-1-j).
            kind[(n - 1 - k / n) * n + k % n] = if l == L_SEA {
                Self::SEA
            } else if l >= L_RIVER {
                if f.narrow.get((l - L_RIVER) as usize).copied().unwrap_or(false) { Self::STREAM } else { Self::RIVER }
            } else if l >= L_LAKE {
                Self::LAKE
            } else {
                Self::DRY
            };
        }
        SiteWater { n, kind }
    }

    /// Is site node `k` water in the game?
    pub fn wet(&self, k: usize) -> bool {
        self.kind.get(k).is_some_and(|&v| v != Self::DRY)
    }

    /// Water that refuses a start centred on it: all but a narrow stream.
    pub fn blocks_centre(&self, k: usize) -> bool {
        self.kind.get(k).is_some_and(|&v| v != Self::DRY && v != Self::STREAM)
    }
}

/// [r25-site2] The folder, beside a save or up to two folders above it,
/// that holds the site files of saves written without theirs
/// ([`crate::World::write_ron_gz_apart`]).
pub const SITE_STORE: &str = "sites";

impl SiteGround {
    /// [r25-site2] The file name of this site in a site store: from its
    /// content fingerprint, so one place is kept once however many games
    /// and autosaves stand on it. `None` without a fingerprint (such a
    /// save always carries its file).
    pub fn store_name(&self) -> Option<String> {
        let hex: String = self.fingerprint.rsplit(':').next().unwrap_or("").chars().filter(|c| c.is_ascii_hexdigit()).take(32).collect();
        (hex.len() >= 16).then(|| format!("place_{}.hfsite", hex.to_ascii_lowercase()))
    }

    /// [r25-site2] The save was written without its site file (an autosave
    /// or a history snapshot) and it has not been put back yet.
    pub fn file_missing(&self) -> bool {
        self.file.is_empty()
    }

    /// [r25-site2] Write the site file into the store folder `dir` unless
    /// it is there already (same name, same size). Returns its name.
    pub fn store_in(&self, dir: &std::path::Path) -> std::io::Result<String> {
        let name = self.store_name().ok_or_else(|| std::io::Error::other("the site has no fingerprint"))?;
        if self.file.is_empty() {
            return Err(std::io::Error::other("the site file is not loaded"));
        }
        let path = dir.join(&name);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == self.file.len() as u64) {
            return Ok(name);
        }
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
        let done = std::fs::write(&tmp, &self.file[..]).and_then(|_| std::fs::rename(&tmp, &path));
        if done.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        done.map(|_| name)
    }

    /// [r25-site2] Put the site file back from a store: the first of
    /// `dirs` that holds it with the right fingerprint.
    pub fn attach_from(&mut self, dirs: &[std::path::PathBuf]) -> Result<(), String> {
        if !self.file.is_empty() {
            return Ok(());
        }
        let name = self.store_name().ok_or("the save has neither its place's data nor a fingerprint to find it by")?;
        let mut seen = String::new();
        for d in dirs {
            let path = d.join(&name);
            let Ok(bytes) = std::fs::read(&path) else { continue };
            match wi_site::parse_header(&bytes) {
                Ok(h) if h.0.fingerprint == self.fingerprint => {
                    self.file = Arc::new(bytes);
                    self.field = OnceLock::new();
                    return Ok(());
                }
                _ => seen = format!(" ({} is not that place's file)", path.display()),
            }
        }
        Err(format!("this save keeps its place's data apart, in the file {SITE_STORE}/{name} beside the saves, and that file is missing{seen}: put it back, or load a save made by hand (those carry the place with them)"))
    }

    /// The decoded site file (decoding takes a moment: for tools and the
    /// editor, not for per-frame code).
    pub fn site(&self) -> Result<wi_site::Site, String> {
        wi_site::Site::from_bytes(&self.file).map_err(|e| format!("site data: {e:#}"))
    }

    /// The site file's bytes as embedded.
    pub fn file_bytes(&self) -> &[u8] {
        &self.file
    }

    /// The same placement on an edited site (the terraform editor's way to
    /// write heights back): re-encodes the file and drops the derived field.
    pub fn with_site(&self, site: &wi_site::Site) -> Result<SiteGround, String> {
        let bytes = site.to_bytes().map_err(|e| format!("site data: {e:#}"))?;
        let fingerprint = wi_site::parse_header(&bytes).map(|h| h.0.fingerprint).unwrap_or_default();
        Ok(SiteGround { file: Arc::new(bytes), fingerprint, field: OnceLock::new(), ..self.clone() })
    }

    pub(super) fn field(&self) -> &Arc<SiteField> {
        self.field.get_or_init(|| {
            // The bytes were checked when the landscape was made or loaded
            // (`Landscape::check_site`); a bad file gives bare flat ground.
            match self.site() {
                Ok(site) => Arc::new(derive(&site, self.offset, self.vertical_scale, false, self.rules, self.cliffs).field),
                Err(_) => Arc::new(SiteField { n: 2, x0: -CELL, y0: -CELL, h: vec![SITE_LAND_MIN; 4], d: vec![FAR; 4], label: vec![L_NONE; 4], far: None, tree: Vec::new(), cover: Vec::new(), climate: None, h_ref: 0.0, narrow: Vec::new(), lake_rule: Vec::new() }),
            }
        })
    }

    /// Game point of a site point (metres east and north of its centre).
    pub fn to_game(&self, east: f32, north: f32) -> Vec2 {
        Vec2::new(east - self.offset[0], self.offset[1] - north)
    }

    /// Site point (east, north) of a game point.
    pub fn to_site(&self, p: Vec2) -> (f32, f32) {
        (p.x + self.offset[0], self.offset[1] - p.y)
    }

    /// The site's square in the game's frame: lowest corner, highest.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        let h = self.size_m * 0.5;
        (Vec2::new(-h - self.offset[0], self.offset[1] - h), Vec2::new(h - self.offset[0], self.offset[1] + h))
    }
}

/// How to start on a site.
#[derive(Clone, Debug, PartialEq)]
pub struct SiteStart {
    /// Where the 3.6 km starting map's centre is: metres east and north of
    /// the site's centre (snapped to 10 m).
    pub offset: [f32; 2],
    /// Heights times this (1 = true heights).
    pub vertical_scale: f32,
    /// For the generated extras (hot spots) and the city's seed.
    pub seed: u64,
    pub highway: bool,
}

impl Default for SiteStart {
    fn default() -> Self {
        SiteStart { offset: [0.0, 0.0], vertical_scale: 1.0, seed: 7, highway: true }
    }
}

impl Landscape {
    /// [r25-site] A landscape on a real site: `bytes` is a site file
    /// (`.hfsite`). Fails with the reason in plain words when the file is
    /// bad, the starting map does not fit in the site at that offset, or its
    /// centre is under water.
    pub fn from_site(bytes: &[u8], start: &SiteStart) -> Result<Landscape, String> {
        let site = wi_site::Site::from_bytes(bytes).map_err(|e| format!("not a usable site file: {e:#}"))?;
        let (nx, ny) = (site.height.spec.nx, site.height.spec.ny);
        if nx != ny || (site.height.spec.spacing_m - CELL as f64).abs() > 1e-6 {
            return Err(format!("the site's height grid is {nx} x {ny} at {} m: the game needs a square 10 m grid", site.height.spec.spacing_m));
        }
        let size = (nx - 1) as f32 * CELL;
        let vs = start.vertical_scale;
        if !(0.1..=4.0).contains(&vs) {
            return Err(format!("vertical scale {vs} is outside 0.1 to 4"));
        }
        // [r25-site2] `nan` and `inf` parse as numbers: refused in words.
        if !start.offset[0].is_finite() || !start.offset[1].is_finite() {
            return Err(format!("the offset ({}, {}) is not a number: give metres east and north of the site's centre", start.offset[0], start.offset[1]));
        }
        let offset = [(start.offset[0] / CELL).round() * CELL, (start.offset[1] / CELL).round() * CELL];
        let room = size * 0.5 - LAND_HALF;
        if room < -0.5 {
            return Err(format!("the site is {:.1} km across: the starting map needs 3.6 km", size / 1000.0));
        }
        if offset[0].abs() > room + 0.5 || offset[1].abs() > room + 0.5 {
            return Err(format!("the 3.6 km starting map does not fit in the {:.1} km site at offset {:.0} m east, {:.0} m north: each may be at most {:.0} m from the site's centre", size / 1000.0, offset[0], offset[1], room.max(0.0)));
        }
        let fingerprint = wi_site::parse_header(bytes).map(|h| h.0.fingerprint).unwrap_or_default();
        let derived = derive(&site, offset, vs, true, RULES, CLIFFS);
        let climate = super::site_info::game_climate(&site.climate);
        let preset = if derived.sea.is_some() {
            LandscapePreset::Coast
        } else if !derived.rivers.is_empty() {
            LandscapePreset::RiverValley
        } else {
            LandscapePreset::Plains
        };
        let params = LandscapeParams { preset, seed: start.seed, water: 0.5, relief: 0.5, branching: 0.5, islands: 0, highway: start.highway, climate };
        let ground = SiteGround {
            label: site.area.label(),
            fingerprint,
            size_m: size,
            offset,
            vertical_scale: vs,
            rules: RULES,
            rules_kept_by: 0,
            cliffs: CLIFFS,
            koppen: site.climate.koppen_code.clone(),
            highway: Vec::new(),
            trunk: Vec::new(),
            notes: derived.notes,
            dropped: derived.detail,
            file: Arc::new(bytes.to_vec()),
            field: OnceLock::new(),
        };
        let _ = ground.field.set(Arc::new(derived.field));
        let mut l = Landscape { params, rivers: derived.rivers, lakes: derived.lakes, sea: derived.sea, site: Some(ground), ..Landscape::default() };
        // [r25-site2] A stream up to 12 m wide through the very middle is
        // fine (the street grid bridges it); any other water there is not.
        if l.is_water(Vec2::ZERO) && !l.site_field().is_some_and(|f| f.narrow_stream(Vec2::ZERO)) {
            // Only offsets that themselves fit in the site are named.
            let fits = |p: Vec2| (p.x + offset[0]).abs() <= room + 0.5 && (offset[1] - p.y).abs() <= room + 0.5;
            let near = l.nearest_dry_where(Vec2::ZERO, (2.0 * room).max(0.0), &fits);
            let hint = match near {
                Some(p) => {
                    let s = l.site.as_ref().map(|s| s.to_site(p)).unwrap_or((0.0, 0.0));
                    format!("; the nearest dry ground with room is at offset {:.0} m east, {:.0} m north", s.0, s.1)
                }
                None => String::new(),
            };
            return Err(format!("the centre of the starting map is under water at offset {:.0} m east, {:.0} m north{hint}", offset[0], offset[1]));
        }
        // Geothermal hot spots are the game's own (no data for them).
        let mut rng = crate::rng_for(start.seed, 0x517E_0001);
        let want = match climate {
            Climate::Volcanic => 6,
            Climate::Arctic => 3,
            _ => 2,
        };
        l.add_hot_spots(&mut rng, want, 300.0..LAND_HALF - 200.0, 400.0, 0.35..0.9);
        Ok(l)
    }

    /// [r25-site] The real site this landscape stands on, if any.
    pub fn site_ground(&self) -> Option<&SiteGround> {
        self.site.as_ref()
    }

    pub(super) fn site_field(&self) -> Option<&SiteField> {
        self.site.as_ref().map(|s| &**s.field())
    }

    /// [r25-site] What covers the ground at `p` on a real site: its
    /// land-cover class and tree cover. `None` on a generated map and past
    /// the site's square.
    pub fn site_cover(&self, p: Vec2) -> Option<SiteCover> {
        self.site_field().and_then(|f| f.cover(p))
    }

    /// [r25-site] [`site_cover`](Self::site_cover) as a function that owns
    /// what it reads (for the renderer's forest field, kept between frames).
    pub fn site_cover_fn(&self) -> Option<Arc<dyn Fn(Vec2) -> Option<SiteCover> + Send + Sync>> {
        let f = self.site.as_ref()?.field().clone();
        Some(Arc::new(move |p| f.cover(p)))
    }

    /// [r25-site] How far `p` is inside the land a real site has data for
    /// (see [`SiteField::data_edge`]); endless on a generated map.
    pub fn site_data_edge(&self, p: Vec2) -> f32 {
        self.site_field().map_or(f32::INFINITY, |f| f.data_edge(p))
    }

    /// [r25-site] The real place's climate normals, if this is a site.
    pub fn site_climate(&self) -> Option<&wi_site::Climate> {
        self.site_field().and_then(|f| f.climate())
    }

    /// [r25-site] The height "how high up" is measured from: the sea on a
    /// generated map, the site's low ground on a real one (a city on a
    /// plateau is not all mountain top).
    pub fn base_level(&self) -> f32 {
        self.site_field().map_or(0.0, |f| f.h_ref())
    }

    /// Is the embedded site file readable? (After a load: a save whose site
    /// data is damaged says so instead of showing bare ground.)
    pub fn check_site(&self) -> Result<(), String> {
        match &self.site {
            // [r25-site2] An autosave whose place file was not found.
            Some(s) if s.file_missing() => Err(s.clone().attach_from(&[]).err().unwrap_or_default()),
            // Deriving the field decodes the file once and keeps it (a
            // load used to decode the site twice).
            Some(s) if s.field.get().is_none() => {
                let site = s.site()?;
                let _ = s.field.set(Arc::new(derive(&site, s.offset, s.vertical_scale, false, s.rules, s.cliffs).field));
                Ok(())
            }
            // A field already made from unreadable bytes is the bare
            // stand-in: say so.
            Some(s) if s.field().n <= 2 => s.site().map(|_| ()),
            _ => Ok(()),
        }
    }

    /// [r25-site2] Settle which rules a loaded city's water follows. The
    /// first two days' builds both wrote rules 1, with different water
    /// rules (see [`RULES`]): where the two give the same water (true
    /// heights, no seasonal rivers) the save simply moves to today's;
    /// where they differ, the one whose lakes and rivers match the ones
    /// saved with the city is kept, so its water stays where it was.
    pub fn settle_site_rules(&mut self) {
        let Some(s) = self.site.as_ref() else { return };
        if s.rules >= RULES_SETTLED || s.rules_kept_by == RULES_SETTLED || s.field.get().is_some() {
            return;
        }
        let Ok(site) = s.site() else { return };
        let (offset, vs) = (s.offset, s.vertical_scale);
        let differ = (vs - 1.0).abs() > 1e-6 || site.rivers.iter().any(|r| r.seasonal);
        let now = derive(&site, offset, vs, differ, RULES_SETTLED, s.cliffs);
        let fits = |d: &Derived| d.lakes.len() == self.lakes.len() && d.rivers.len() == self.rivers.len();
        let (rules, field) = if !differ || fits(&now) {
            (RULES_SETTLED, now.field)
        } else {
            let old = derive(&site, offset, vs, true, 1, s.cliffs);
            if fits(&old) { (1, old.field) } else { (RULES_SETTLED, now.field) }
        };
        if let Some(s) = self.site.as_mut() {
            s.rules = rules;
            s.rules_kept_by = if rules < RULES_SETTLED { RULES_SETTLED } else { 0 };
            s.field = OnceLock::new();
            let _ = s.field.set(Arc::new(field));
        }
        // [r30-water] Then on to rules 3 where the water allows (a save this
        // old also runs save migration 14, which finds nothing left to do).
        self.upgrade_site_water();
    }

    /// [r30-water] (PT31-20) Move a site city's water on to today's rules
    /// (a save migration): a lake that a river runs into and that runs off
    /// the site becomes river water ([`river_lakes`]). The new channels are
    /// added after the saved rivers and the lakes that became river lose
    /// their outlines (they keep their place in the list), exactly as a new
    /// game on the site has them; nothing else of the water moves (the
    /// waterline is the same). None when there is nothing to do; else what
    /// changed, in words. A save whose features do not match the site's
    /// (hand-edited) is left as it is.
    pub fn upgrade_site_water(&mut self) -> Option<String> {
        let s = self.site.as_ref()?;
        if s.rules < RULES_SETTLED || s.rules >= RULES || s.file_missing() {
            return None;
        }
        let site = s.site().ok()?;
        let (offset, vs) = (s.offset, s.vertical_scale);
        let now = derive(&site, offset, vs, true, RULES, s.cliffs);
        let kept = now.rivers.len().checked_sub(self.rivers.len())?;
        let same = now.lakes.len() == self.lakes.len() && self.rivers.iter().zip(&now.rivers).all(|(a, b)| a.points.len() == b.points.len() && a.points.iter().zip(&b.points).all(|(p, q)| p.distance(*q) < 0.05));
        if !same {
            return None;
        }
        let mut emptied = 0;
        for (mine, new) in self.lakes.iter_mut().zip(&now.lakes) {
            if new.outline.is_empty() && !mine.outline.is_empty() {
                mine.outline.clear();
                mine.center = new.center;
                emptied += 1;
            }
        }
        let added: Vec<River> = now.rivers[self.rivers.len()..].to_vec();
        self.rivers.extend(added);
        let s = self.site.as_mut()?;
        s.rules = RULES;
        s.notes.extend(now.notes.iter().filter(|n| n.contains("are river water")).cloned());
        s.field = OnceLock::new();
        let _ = s.field.set(Arc::new(now.field));
        self.site_polys = OnceLock::new();
        self.stair_polys = OnceLock::new();
        self.far = OnceLock::new();
        self.water_cache = WaterCache::default();
        (kept > 0 || emptied > 0).then(|| format!("{emptied} lakes are river water now ({kept} new channels)"))
    }

    /// [r30-water] Why no ship reaches the water at `p` (a dock's berth)
    /// from off the map, in words: which rule refused. None when one does.
    pub fn way_out_problem(&self, p: Vec2) -> Option<String> {
        if self.water_route(p, None).is_some() {
            return None;
        }
        Some(match self.water_at(p) {
            None => "its berth is not on the water".into(),
            Some(w) if w.kind == WaterKind::Lake => format!("it is on a lake: {}", self.lake_rule(w.index)),
            Some(w) if w.kind == WaterKind::Sea => "this sea does not reach the map's edge".into(),
            Some(w) => format!("this {} does not run off the map or into water that does", w.kind.label()),
        })
    }

    /// [r30-water] Why ships cannot use lake `index`, in words: which rule
    /// refused (it does not reach the map's edge, no river runs into it).
    pub fn lake_rule(&self, index: usize) -> &'static str {
        let rule = self.site_field().and_then(|f| f.lake_rule.get(index).copied());
        match rule {
            None => "this lake has no river out of it",
            Some(r) if r & LAKE_EDGE == 0 && r & LAKE_JOINED == 0 => "this lake does not reach the map's edge and no river runs into it",
            Some(r) if r & LAKE_EDGE == 0 => "a river runs into this lake but the lake does not reach the map's edge",
            Some(r) if r & LAKE_JOINED == 0 => "this lake runs off the map but no river runs into it (only streams, if any)",
            // [r30-water] Today's rules make it river water, but this
            // city's water could not be moved on to them (its saved rivers
            // and lakes do not match the site file, or the file is missing).
            Some(r) if r & LAKE_RIVER == 0 && self.site.as_ref().is_some_and(|s| s.rules < RULES) => "this lake would be river water by today's rules, but this city's water was saved by older ones and could not be moved on (its rivers and lakes do not match the site file)",
            Some(_) => "this lake's channel could not be traced",
        }
    }

    /// [r25-site2] Put back the site file of a save written without it,
    /// from the store folders `dirs` (nothing to do for any other save).
    pub fn attach_site_file(&mut self, dirs: &[std::path::PathBuf]) -> Result<(), String> {
        match self.site.as_mut() {
            Some(s) if s.file_missing() => s.attach_from(dirs),
            _ => Ok(()),
        }
    }

    /// Set the routed ways to elsewhere (kept with the site).
    pub fn set_site_ways(&mut self, highway: Vec<Vec2>, trunk: Vec<Vec2>, notes: Vec<String>) {
        if let Some(s) = self.site.as_mut() {
            s.highway = highway;
            s.trunk = trunk;
            s.notes.extend(notes);
        }
    }

    /// The nearest point to `p` (within `reach`, on a 100 m grid) that is
    /// dry with dry ground 200 m round it.
    pub fn nearest_dry(&self, p: Vec2, reach: f32) -> Option<Vec2> {
        self.nearest_dry_where(p, reach, &|_| true)
    }

    /// [`nearest_dry`](Self::nearest_dry) among the points `ok` allows.
    pub fn nearest_dry_where(&self, p: Vec2, reach: f32, ok: &dyn Fn(Vec2) -> bool) -> Option<Vec2> {
        let steps = (reach / 100.0).floor() as i32;
        let mut best: Option<(f32, Vec2)> = None;
        for j in -steps..=steps {
            for i in -steps..=steps {
                let q = p + Vec2::new(i as f32, j as f32) * 100.0;
                let d = q.distance(p);
                if best.is_some_and(|b| b.0 <= d) || !ok(q) {
                    continue;
                }
                let dry = !self.is_water(q) && (0..8).all(|k| !self.is_water(q + Vec2::from_angle(k as f32 * 0.785) * 200.0));
                if dry {
                    best = Some((d, q));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// [r25-site] Is `p` in the sea (not a lake, river or stream)?
    pub fn in_sea(&self, p: Vec2) -> bool {
        match self.site_field() {
            Some(f) => f.is_sea(p),
            None => self.sea_now().is_some_and(|s| s.contains(p)),
        }
    }

    /// The water at `p` on a site.
    pub(super) fn site_water_at(&self, f: &SiteField, p: Vec2) -> Option<WaterHit> {
        if self.water_distance(p) >= 0.0 {
            return None;
        }
        let sea = WaterHit { kind: WaterKind::Sea, index: 0, current: 0.4, width: f32::INFINITY, flow: Vec2::ZERO };
        let l = f.label_at(p);
        if l >= L_RIVER {
            let i = (l - L_RIVER) as usize;
            let Some(r) = self.rivers.get(i) else { return Some(sea) };
            let (seg, _, _) = r.nearest(p);
            return Some(WaterHit { kind: r.kind(), index: i, current: r.current, width: r.width, flow: r.flow(seg) });
        }
        if l >= L_LAKE {
            let i = (l - L_LAKE) as usize;
            let Some(lake) = self.lakes.get(i) else { return Some(sea) };
            let size = lake.outline.iter().map(|q| q.distance(lake.center)).fold(0.0, f32::max) * 2.0;
            return Some(WaterHit { kind: WaterKind::Lake, index: i, current: 0.0, width: size, flow: Vec2::ZERO });
        }
        Some(sea)
    }

    /// The nearest waterline on a site: down the slope of the distance.
    pub(super) fn site_nearest_shore(&self, p: Vec2, max: f32) -> Option<Shore> {
        let d = self.water_distance(p);
        if d < 0.0 || d > max || d >= FAR - 1.0 {
            return None;
        }
        let grad = |q: Vec2| Vec2::new(self.water_distance(q + Vec2::X * 5.0) - self.water_distance(q - Vec2::X * 5.0), self.water_distance(q + Vec2::Y * 5.0) - self.water_distance(q - Vec2::Y * 5.0)).normalize_or_zero();
        let mut q = p;
        for _ in 0..4 {
            let dq = self.water_distance(q);
            let g = grad(q);
            if g == Vec2::ZERO {
                break;
            }
            q -= g * dq;
            if dq.abs() < 0.5 {
                break;
            }
        }
        let seaward = (q - p).normalize_or(-grad(p)).normalize_or(Vec2::X);
        let water = [2.0, 6.0, 12.0].iter().find_map(|s| self.water_at(q + seaward * *s))?;
        Some(Shore { point: q, seaward, distance: q.distance(p), water })
    }

    /// The water round the land owned on a site, as outlines with holes
    /// for cutting lots: [r30-water] the smooth waterline ([`super::shoreline`])
    /// in blocks of 600 m.
    pub(super) fn site_water_polygons(&self, f: &SiteField) -> Vec<(Vec<Vec2>, Vec<Vec<Vec2>>)> {
        self.site_shore(f).0.clone()
    }

    /// [r30-water] The outlines lots were cut against before r30 (traced
    /// along the grid cells' edges, thinned by 3.6 m): lots cut against
    /// them keep judging their frontage on the water by them
    /// (`World::mark_shore_lots`), and the probes' before/after numbers.
    /// None on a generated map.
    pub fn site_water_polygons_stair(&self) -> Option<&[(Vec<Vec2>, Vec<Vec<Vec2>>)]> {
        let f = self.site_field()?;
        Some(self.stair_polys.get_or_init(|| self.trace_stair_polygons(f)))
    }

    fn trace_stair_polygons(&self, f: &SiteField) -> Vec<(Vec<Vec2>, Vec<Vec<Vec2>>)> {
        const BLOCK: usize = 60;
        let n = f.n;
        let reach = self.land_half() + 300.0;
        let lo = |o: f32| ((-reach - o) / CELL).floor().clamp(0.0, (n - 1) as f32) as usize;
        let hi = |o: f32| ((reach - o) / CELL).ceil().clamp(0.0, (n - 1) as f32) as usize + 1;
        let (i0, i1, j0, j1) = (lo(f.x0), hi(f.x0).min(n), lo(f.y0), hi(f.y0).min(n));
        let corner = |c: (i32, i32)| Vec2::new(f.x0 + (c.0 as f32 - 0.5) * CELL, f.y0 + (c.1 as f32 - 0.5) * CELL);
        let wet = |i: usize, j: usize| f.d[j * n + i] < 0.0;
        let mut out = Vec::new();
        let mut bj = j0;
        while bj < j1 {
            let ej = (bj + BLOCK).min(j1);
            let mut bi = i0;
            while bi < i1 {
                let ei = (bi + BLOCK).min(i1);
                let rings: Vec<Vec<Vec2>> = trace_rings(bi, bj, ei, ej, &wet).into_iter().map(|r| simplify_ring(&r.into_iter().map(corner).collect::<Vec<_>>(), 3.6)).collect();
                let first = out.len();
                for r in rings.iter().filter(|r| signed_area(r) > 0.0) {
                    out.push((r.clone(), Vec::new()));
                }
                for hole in rings.iter().filter(|r| signed_area(r) <= 0.0) {
                    let host = (first..out.len()).filter(|&k| point_in_polygon(hole[0], &out[k].0)).min_by(|&a, &b| signed_area(&out[a].0).total_cmp(&signed_area(&out[b].0)));
                    if let Some(k) = host {
                        out[k].1.push(hole.clone());
                    }
                }
                bi = ei;
            }
            bj = ej;
        }
        out
    }

    /// [r30-water] Debug: the rings of the block of the lot outlines that
    /// holds `q`.
    #[cfg(feature = "probes")]
    pub fn site_shore_debug(&self, q: Vec2) -> Vec<String> {
        use super::shoreline::{area, smooth, trace_block};
        const BLOCK: usize = 60;
        let Some(f) = self.site_field() else { return Vec::new() };
        let n = f.n;
        let reach = self.land_half() + 300.0;
        let lo = |o: f32| ((-reach - o) / CELL).floor().clamp(0.0, (n - 1) as f32) as usize;
        let hi = |o: f32| ((reach - o) / CELL).ceil().clamp(0.0, (n - 1) as f32) as usize;
        let (i0, i1, j0, j1) = (lo(f.x0), hi(f.x0), lo(f.y0), hi(f.y0));
        let origin = Vec2::new(f.x0, f.y0);
        let v = |i: usize, j: usize| f.d[j * n + i] - super::shoreline::SETBACK;
        let (qi, qj) = (((q.x - f.x0) / CELL) as usize, ((q.y - f.y0) / CELL) as usize);
        let bi = i0 + (qi - i0) / BLOCK * BLOCK;
        let bj = j0 + (qj - j0) / BLOCK * BLOCK;
        let (ei, ej) = ((bi + BLOCK).min(i1), (bj + BLOCK).min(j1));
        let (blo, bhi) = (origin + Vec2::new(bi as f32, bj as f32) * CELL, origin + Vec2::new(ei as f32, ej as f32) * CELL);
        let mut out = vec![format!("block {bi}..{ei} x {bj}..{ej} ({blo} - {bhi})")];
        for r in trace_block(bi, bj, ei, ej, origin, CELL, &v) {
            let sm = smooth(&r, blo, bhi);
            out.push(format!("ring {} pts area {:.0} holds {}; smoothed {} pts area {:.0} holds {}", r.pts.len(), area(&r.pts), point_in_polygon(q, &r.pts), sm.pts.len(), area(&sm.pts), point_in_polygon(q, &sm.pts)));
        }
        out
    }

    /// [r30-water] The drawn shore of a site: the same smooth waterline the
    /// lots are cut against, as open lines (water on the left). None on a
    /// generated map.
    pub fn site_shore_lines(&self) -> Option<Vec<Vec<Vec2>>> {
        let f = self.site_field()?;
        Some(self.site_shore(f).1.clone())
    }

    /// The lot-cutting outlines and the shore lines, made once.
    fn site_shore(&self, f: &SiteField) -> &SiteShore {
        self.site_polys.get_or_init(|| {
            use super::shoreline::{area, shore_runs, smooth, trace_block};
            const BLOCK: usize = 60;
            let n = f.n;
            let reach = self.land_half() + 300.0;
            let lo = |o: f32| ((-reach - o) / CELL).floor().clamp(0.0, (n - 1) as f32) as usize;
            let hi = |o: f32| ((reach - o) / CELL).ceil().clamp(0.0, (n - 1) as f32) as usize;
            let (i0, i1, j0, j1) = (lo(f.x0), hi(f.x0), lo(f.y0), hi(f.y0));
            let origin = Vec2::new(f.x0, f.y0);
            // Half a metre up the bank: lots stop just short of the water.
            let v = |i: usize, j: usize| f.d[j * n + i] - super::shoreline::SETBACK;
            let mut polys = Vec::new();
            let mut shores = Vec::new();
            let mut bj = j0;
            while bj < j1 {
                let ej = (bj + BLOCK).min(j1);
                let mut bi = i0;
                while bi < i1 {
                    let ei = (bi + BLOCK).min(i1);
                    let (blo, bhi) = (origin + Vec2::new(bi as f32, bj as f32) * CELL, origin + Vec2::new(ei as f32, ej as f32) * CELL);
                    let rings: Vec<Vec<Vec2>> = trace_block(bi, bj, ei, ej, origin, CELL, &v)
                        .into_iter()
                        .map(|r| {
                            let r = smooth(&r, blo, bhi);
                            shores.extend(shore_runs(&r, blo, bhi));
                            r.pts
                        })
                        .collect();
                    let first = polys.len();
                    for r in rings.iter().filter(|r| area(r) > 0.0) {
                        polys.push((r.clone(), Vec::new()));
                    }
                    for hole in rings.iter().filter(|r| area(r) <= 0.0) {
                        // The smallest outline holding it.
                        let host = (first..polys.len()).filter(|&k| point_in_polygon(hole[0], &polys[k].0)).min_by(|&a, &b| area(&polys[a].0).total_cmp(&area(&polys[b].0)));
                        if let Some(k) = host {
                            polys[k].1.push(hole.clone());
                        }
                    }
                    bi = ei;
                }
                bj = ej;
            }
            (polys, shores)
        })
    }

    /// Can tile `t` be bought as far as the site goes: all of it inside
    /// the site's square.
    pub(super) fn site_holds_tile(&self, t: Tile) -> bool {
        let Some(s) = &self.site else { return true };
        let (lo, hi) = s.bounds();
        let (a, b) = tile_rect(t);
        a.x >= lo.x - 0.5 && a.y >= lo.y - 0.5 && b.x <= hi.x + 0.5 && b.y <= hi.y + 0.5
    }

    /// The raster over the land owned, read from the site's grid.
    pub(super) fn site_raster(&self, f: &SiteField) -> Raster {
        let half = self.land_half();
        let n = (half * 2.0 / CELL) as usize + 1;
        let (di, dj) = (((-half - f.x0) / CELL).round() as i64, ((-half - f.y0) / CELL).round() as i64);
        let mut h = vec![0.0; n * n];
        let mut d = vec![FAR; n * n];
        let last = f.n as i64 - 1;
        for j in 0..n {
            let sj = j as i64 + dj;
            for i in 0..n {
                let si = i as i64 + di;
                if si >= 0 && sj >= 0 && si <= last && sj <= last {
                    let k = sj as usize * f.n + si as usize;
                    h[j * n + i] = f.h[k];
                    d[j * n + i] = f.d[k];
                } else {
                    let p = Vec2::new(-half + i as f32 * CELL, -half + j as f32 * CELL);
                    h[j * n + i] = f.height(p);
                    d[j * n + i] = f.water_distance(p);
                }
            }
        }
        Raster { half, n, h, d }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r30-water] A wide water on a 10 m grid: a band `band` nodes tall
    /// across the grid (its middle line along y = 100 nodes) and an arm
    /// `arm_w` nodes wide running `arm_l` nodes on north from its top, as
    /// (nodes, signed distance, middle line).
    fn band_with_arm(arm_w: usize, arm_l: usize) -> (usize, Vec<usize>, Vec<f32>, Vec<Vec2>) {
        let n = 220;
        let band = 60;
        let (b0, b1) = (100 - band / 2, 100 + band / 2);
        let wet = |i: usize, j: usize| (b0..b1).contains(&j) || ((100..100 + arm_w).contains(&i) && (b1..b1 + arm_l).contains(&j));
        let nodes: Vec<usize> = (0..n * n).filter(|&k| wet(k % n, k / n)).collect();
        // Distance to the nearest dry node, in metres (negative in the water).
        let mut d = vec![CELL; n * n];
        for &k in &nodes {
            let (i, j) = ((k % n) as i64, (k / n) as i64);
            let mut m = 40.0f32;
            for y in (j - 40).max(0)..(j + 40).min(n as i64) {
                for x in (i - 40).max(0)..(i + 40).min(n as i64) {
                    if !wet(x as usize, y as usize) {
                        m = m.min((((x - i).pow(2) + (y - j).pow(2)) as f32).sqrt());
                    }
                }
            }
            d[k] = -m * CELL;
        }
        let line = vec![Vec2::new(0.0, 100.0 * CELL), Vec2::new((n - 1) as f32 * CELL, 100.0 * CELL)];
        (n, nodes, d, line)
    }

    fn arms_of(arm_w: usize, arm_l: usize) -> (Vec<(Vec<usize>, u16)>, Vec<River>) {
        let (n, nodes, d, line) = band_with_arm(arm_w, arm_l);
        let pos = |k: usize| Vec2::new((k % n) as f32, (k / n) as f32) * CELL;
        let width = 600.0;
        let mut rivers = vec![River { points: line.clone(), width, current: 1.0, stream: false }];
        let mut narrow = vec![false];
        let arms = side_arms(n, &nodes, &d, &pos, &line, (width * 0.6).max(ARM_REACH), &mut rivers, &mut narrow);
        (arms, rivers)
    }

    #[test]
    fn a_long_side_arm_of_a_wide_water_gets_its_own_channel() {
        // A 200 m wide arm running 600 m on past a 600 m wide water (the
        // Washington Channel beside the Potomac, smaller).
        let (arms, rivers) = arms_of(20, 60);
        assert_eq!(arms.len(), 1, "one side arm");
        let r = &rivers[1];
        assert!(!r.stream && r.width >= 150.0 && r.width <= 250.0, "about as wide as the arm: {}", r.width);
        // From the arm's far end out to the main water, down its middle.
        let (a, b) = (r.points[0], *r.points.last().unwrap());
        assert!(a.y >= 1800.0 && b.y <= 1400.0, "runs out of the arm: {a} -> {b}");
        // Inside the arm, and down its middle away from its ends.
        assert!(r.points.iter().all(|p| (1000.0..=1190.0).contains(&p.x)), "in the arm: {:?}", r.points);
        assert!(r.points.iter().filter(|p| (1450.0..=1750.0).contains(&p.y)).all(|p| (p.x - 1095.0).abs() <= 20.0), "down the middle: {:?}", r.points);
        assert_eq!(arms[0].1, L_RIVER + 1);
    }

    #[test]
    fn a_short_bay_or_a_small_arm_stays_with_the_main_water() {
        // A bay that never reaches past 0.6 of the width from the middle.
        let (arms, rivers) = arms_of(20, 5);
        assert!(arms.is_empty() && rivers.len() == 1, "a bay is no arm");
        // An arm past the reach but under 2 ha there (10 x 19 nodes).
        let (arms, rivers) = arms_of(10, 25);
        assert!(arms.is_empty() && rivers.len() == 1, "a small arm is no arm");
    }

    #[test]
    fn base64_round_trips() {
        for len in 0..40usize {
            let b: Vec<u8> = (0..len).map(|k| (k * 37 + len * 11) as u8).collect();
            assert_eq!(b64::decode(&b64::encode(&b)).unwrap(), b);
        }
        assert!(b64::decode("abc").is_err() && b64::decode("ab!d").is_err());
    }

    #[test]
    fn rings_close_and_keep_the_set_on_the_left() {
        // A 3 x 2 block with a one-cell hole would need 3 x 3: an L shape here.
        let cells = [(1, 1), (2, 1), (1, 2)];
        let rings = trace_rings(0, 0, 5, 5, &|i, j| cells.contains(&(i, j)));
        assert_eq!(rings.len(), 1);
        let ring: Vec<Vec2> = rings[0].iter().map(|c| Vec2::new(c.0 as f32, c.1 as f32)).collect();
        assert!((signed_area(&ring) - 3.0).abs() < 1e-4, "{}", signed_area(&ring));
        // A ring of cells: an outer outline and a hole.
        let rings = trace_rings(0, 0, 6, 6, &|i, j| (1..=3).contains(&i) && (1..=3).contains(&j) && (i, j) != (2, 2));
        let mut areas: Vec<f32> = rings.iter().map(|r| signed_area(&r.iter().map(|c| Vec2::new(c.0 as f32, c.1 as f32)).collect::<Vec<_>>())).collect();
        areas.sort_by(f32::total_cmp);
        assert_eq!(areas, vec![-1.0, 9.0]);
        // Two cells touching at a corner are two rings.
        assert_eq!(trace_rings(0, 0, 4, 4, &|i, j| (i, j) == (1, 1) || (i, j) == (2, 2)).len(), 2);
    }

    #[test]
    fn distances_are_signed_and_half_a_cell_from_the_last_wet_node() {
        let (nx, ny) = (8, 3);
        let wet: Vec<bool> = (0..nx * ny).map(|k| k % nx < 3).collect();
        let (d, to) = signed_distance(&wet, nx, ny, 10.0, 161.0);
        assert_eq!(&d[..8], &[-25.0, -15.0, -5.0, 5.0, 15.0, 25.0, 35.0, 45.0]);
        assert_eq!(to[5], 2);
    }
}
