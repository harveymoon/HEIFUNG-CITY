//! What a site holds, in memory. [`crate::io`] turns it into bytes.

use crate::climate::Climate;
use crate::credits::Credit;
use crate::grid::{Grid, GridSpec};
use crate::projection::{LocalTm, Projection};
use serde::{Deserialize, Serialize};

/// Map sizes the game plans for (side of the square, metres).
pub const MAP_SIZES_M: [f64; 3] = [3600.0, 10800.0, 15600.0];
/// Spacing of the main grids (height, water, land cover, trees).
pub const MAIN_SPACING_M: f64 = 10.0;
/// Default reach of the far land from the centre.
pub const DEFAULT_FAR_RADIUS_M: f64 = 20_000.0;
/// Default spacing of the far land (GLO-90).
pub const FAR_SPACING_M: f64 = 90.0;
/// Default spacing of the sea-floor grid.
pub const SEA_FLOOR_SPACING_M: f64 = 50.0;

/// Where on Earth the site is and how big.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub center_lat_deg: f64,
    pub center_lon_deg: f64,
    /// Side of the square playable map, metres (the main grids cover it).
    pub size_m: f64,
    /// The far land reaches this far from the centre (half its side).
    pub far_radius_m: f64,
    pub projection: Projection,
}

impl Area {
    pub fn new(center_lat_deg: f64, center_lon_deg: f64, size_m: f64) -> Self {
        Area { center_lat_deg, center_lon_deg, size_m, far_radius_m: DEFAULT_FAR_RADIUS_M, projection: Projection::default() }
    }

    pub fn projection(&self) -> LocalTm {
        LocalTm::from_projection(self.projection, self.center_lat_deg, self.center_lon_deg)
    }

    /// The main grids' layout.
    pub fn main_grid(&self) -> GridSpec {
        GridSpec::centered(self.size_m, MAIN_SPACING_M)
    }

    /// "22.300°N 114.200°E": how the game names a real place.
    pub fn label(&self) -> String {
        let ns = if self.center_lat_deg >= 0.0 { 'N' } else { 'S' };
        let ew = if self.center_lon_deg >= 0.0 { 'E' } else { 'W' };
        format!("{:.3}°{} {:.3}°{}", self.center_lat_deg.abs(), ns, self.center_lon_deg.abs(), ew)
    }
}

/// How the height grid was made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeightInfo {
    /// Credit id of the main height source, e.g. "copernicus-glo30".
    pub source: String,
    /// Native resolution of that source, metres (30 for GLO-30).
    pub source_resolution_m: f32,
    /// Vertical datum of the source heights ("EGM2008" for Copernicus).
    pub vertical_datum: String,
    /// Added to source heights so local sea level (the game's water) is 0 m.
    pub datum_offset_m: f32,
    /// Vertical exaggeration applied after the offset (1 = true heights).
    pub vertical_scale: f32,
    /// Cleanup steps applied, in order, e.g. "canopy-removal", "despike".
    #[serde(default)]
    pub cleanup: Vec<String>,
}

impl Default for HeightInfo {
    fn default() -> Self {
        HeightInfo { source: "copernicus-glo30".into(), source_resolution_m: 30.0, vertical_datum: "EGM2008".into(), datum_offset_m: 0.0, vertical_scale: 1.0, cleanup: Vec::new() }
    }
}

/// Codes of the water grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum WaterKind {
    Land = 0,
    /// Open sea or estuary below local sea level 0 m.
    Sea = 1,
    /// Part of a lake; the lake grid says which one.
    Lake = 2,
    /// A river wide enough to show in the 10 m grid.
    River = 3,
    /// Land at low tide, sea at high tide (mud flats).
    Tidal = 4,
}

impl WaterKind {
    pub const MAX: u8 = 4;
    pub fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => WaterKind::Land,
            1 => WaterKind::Sea,
            2 => WaterKind::Lake,
            3 => WaterKind::River,
            4 => WaterKind::Tidal,
            _ => return None,
        })
    }
}

/// ESA WorldCover class codes, used as-is in the land-cover grid.
pub mod land_cover {
    pub const NO_DATA: u8 = 0;
    pub const TREES: u8 = 10;
    pub const SHRUBLAND: u8 = 20;
    pub const GRASSLAND: u8 = 30;
    pub const CROPLAND: u8 = 40;
    pub const BUILT_UP: u8 = 50;
    pub const BARE: u8 = 60;
    pub const SNOW_ICE: u8 = 70;
    pub const WATER: u8 = 80;
    pub const WETLAND: u8 = 90;
    pub const MANGROVES: u8 = 95;
    pub const MOSS_LICHEN: u8 = 100;
    pub const ALL: [u8; 12] = [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 95, 100];

    pub fn name(c: u8) -> &'static str {
        match c {
            10 => "trees",
            20 => "shrubland",
            30 => "grassland",
            40 => "cropland",
            50 => "built-up",
            60 => "bare / sparse",
            70 => "snow and ice",
            80 => "water",
            90 => "wetland",
            95 => "mangroves",
            100 => "moss and lichen",
            _ => "no data",
        }
    }
}

/// A lake: one flat water level. Cells with `lake_id == id` belong to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lake {
    /// 1-based; 0 in the lake grid means "no lake".
    pub id: u16,
    /// Water surface, metres above local sea level. Phase 1 game: 0 only.
    pub level_m: f32,
    pub area_m2: f32,
    pub max_depth_m: f32,
    /// Where the outline came from: credit id.
    pub source: String,
}

/// A river centre line: since format 1.1 traced on the height data by flow
/// routing (before: a HydroRIVERS line, carved and smoothed).
///
/// Build one with `River { .., ..Default::default() }` so fields added by a
/// later minor version do not break the code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct River {
    /// Id of the reach within the site (1.0 files: HydroRIVERS HYRIV_ID;
    /// 0 when made up).
    pub source_id: u64,
    /// Small enough to be a stream in the game.
    pub stream: bool,
    /// Strahler order.
    pub order: u8,
    /// Long-term mean discharge, m³/s.
    pub mean_flow_m3s: f32,
    /// Upstream drainage area, km².
    pub upstream_area_km2: f32,
    /// Upstream to downstream.
    pub points: Vec<RiverPoint>,
    /// Format 1.1: a dry bed for part of the year (a wash, wadi or arroyo):
    /// no water is seen in it from space and the climate is dry. Its points
    /// have `surface_m == bed_m` and its cells are land in the water grid.
    /// `false` in 1.0 files.
    pub seasonal: bool,
    /// Format 1.1: `source_id` of the reach this one flows into, 0 when it
    /// ends at the sea, in a lake or at the map edge (and in 1.0 files).
    pub next_down: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RiverPoint {
    /// Local metres.
    pub x: f32,
    pub y: f32,
    pub width_m: f32,
    /// Water surface, metres above local sea level (0 in the phase 1 game).
    pub surface_m: f32,
    /// River bed, metres above local sea level.
    pub bed_m: f32,
}

/// Real land beyond the map, coarse.
#[derive(Clone, Debug, PartialEq)]
pub struct FarLand {
    /// Heights (sea floor negative), metres above local sea level.
    pub height: Grid<f32>,
    /// [`WaterKind`] codes.
    pub water: Grid<u8>,
}

/// One real place, cleaned and converted, ready for the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    /// Display name; by default the coordinates ([`Area::label`]), never a
    /// real place name (the game stays fictional).
    pub name: String,
    /// Tool and version that wrote it, e.g. "wi 0.1.0".
    pub generator: String,
    pub area: Area,
    pub height_info: HeightInfo,
    /// Metres above local sea level at 10 m. Sea and lake cells hold the bed.
    pub height: Grid<f32>,
    /// [`WaterKind`] codes, same layout as `height`.
    pub water: Grid<u8>,
    /// Lake id per cell (0 = none), same layout as `height`.
    pub lake_id: Grid<u16>,
    pub lakes: Vec<Lake>,
    pub rivers: Vec<River>,
    /// [`land_cover`] codes, same layout as `height`.
    pub land_cover: Grid<u8>,
    /// Tree cover in percent 0..=100 (divide by 100 for 0-1), same layout.
    pub tree_cover: Grid<u8>,
    /// Sea-floor depth below local sea level (positive metres, 0 on land)
    /// near the coast, unblended source data; covers the map plus a margin.
    pub sea_floor: Option<Grid<f32>>,
    pub far: Option<FarLand>,
    pub climate: Climate,
    pub credits: Vec<Credit>,
    /// Free notes from the tool (warnings, choices made).
    pub notes: Vec<String>,
}

impl Site {
    /// An all-land, flat, treeless site: a base the converter fills in.
    pub fn blank(area: Area) -> Self {
        let spec = area.main_grid();
        Site {
            name: area.label(),
            generator: format!("wi {}", env!("CARGO_PKG_VERSION")),
            height_info: HeightInfo::default(),
            height: Grid::filled(spec, 0.0),
            water: Grid::filled(spec, WaterKind::Land as u8),
            lake_id: Grid::filled(spec, 0),
            lakes: Vec::new(),
            rivers: Vec::new(),
            land_cover: Grid::filled(spec, land_cover::GRASSLAND),
            tree_cover: Grid::filled(spec, 0),
            sea_floor: None,
            far: None,
            climate: Climate::default(),
            credits: crate::credits::standard(),
            notes: Vec::new(),
            area,
        }
    }

    /// Check the invariants every reader may rely on.
    pub fn validate(&self) -> anyhow::Result<()> {
        use anyhow::ensure;
        let spec = self.height.spec;
        ensure!(spec == self.area.main_grid(), "height grid {:?} does not match the area's main grid", spec);
        ensure!(self.water.spec == spec && self.lake_id.spec == spec, "water grids differ from the height grid");
        ensure!(self.land_cover.spec == spec && self.tree_cover.spec == spec, "cover grids differ from the height grid");
        ensure!(self.height.data.iter().all(|h| h.is_finite()), "height grid has NaN or infinity");
        ensure!(self.water.data.iter().all(|&w| w <= WaterKind::MAX), "unknown water code");
        ensure!(self.tree_cover.data.iter().all(|&t| t <= 100), "tree cover above 100%");
        ensure!(self.land_cover.data.iter().all(|c| land_cover::ALL.contains(c)), "unknown land-cover code");
        for (k, l) in self.lakes.iter().enumerate() {
            ensure!(l.id as usize == k + 1, "lake ids must run 1, 2, 3...");
        }
        ensure!(self.lake_id.data.iter().all(|&id| (id as usize) <= self.lakes.len()), "lake grid names a missing lake");
        for r in &self.rivers {
            ensure!(r.points.len() >= 2, "river with fewer than 2 points");
        }
        self.climate.validate()?;
        Ok(())
    }
}
