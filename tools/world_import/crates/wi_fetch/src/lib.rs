//! # wi_fetch: getting the data for one area
//!
//! Lane **wi-fetch** fills this in. The boundaries:
//! - [`cache`]: where downloads live (`Q:/BUILD_CACHE/Heifung_District/worlddata`
//!   by default, `WI_CACHE` to override) and how files are keyed, so a
//!   re-run never downloads again.
//! - [`http`]: the one HTTP client: generic User-Agent [`http::USER_AGENT`],
//!   range requests, retry/backoff, a polite rate limit per host. Only the
//!   area's coordinates ever leave the machine.
//! - [`cog`]: Cloud-Optimized GeoTIFF reader over range requests: read the
//!   IFD, then only the tiles that overlap the area.
//! - [`sources`]: one module per data source (all commercial-OK, see
//!   `CREDITS.md`), each turning an area into requests and decoded rasters
//!   or vectors in geographic coordinates.
//! - [`FetchedArea`]: everything fetched for one area, handed to
//!   `wi_convert`. Still geographic (lat/lon); projecting is the
//!   converter's job.
//!
//! Rules: never download a global file over 1 GB (no full GEBCO grid: use
//! an area subset or a tile service); continent-sized river files and the
//! Koppen map once are fine.

pub mod cache;
pub mod cog;
pub mod http;
pub mod sources;

use wi_site::{Area, GeoBounds};

/// What to fetch.
#[derive(Clone, Debug)]
pub struct FetchRequest {
    pub area: Area,
    /// Extra margin around the map for resampling and cleanup, metres.
    pub margin_m: f64,
    /// Also fetch the far land (GLO-90 out to `area.far_radius_m`).
    pub far: bool,
}

impl FetchRequest {
    pub fn new(area: Area) -> Self {
        FetchRequest { area, margin_m: 500.0, far: true }
    }

    /// Geographic box of the map plus margin.
    pub fn map_bounds(&self) -> GeoBounds {
        self.area.projection().geo_bounds(self.area.size_m / 2.0 + self.margin_m)
    }

    /// Geographic box of the far land.
    pub fn far_bounds(&self) -> GeoBounds {
        self.area.projection().geo_bounds(self.area.far_radius_m)
    }
}

/// A raster in geographic coordinates (as the source delivers it).
#[derive(Clone, Debug, Default)]
pub struct GeoRaster {
    /// Latitude/longitude of sample (0, 0)'s centre: the north-west one, as
    /// GeoTIFFs store rows north to south.
    pub north_lat: f64,
    pub west_lon: f64,
    /// Degrees per sample.
    pub dlat: f64,
    pub dlon: f64,
    pub width: u32,
    pub height: u32,
    /// Row-major, north row first. `nodata` marks holes.
    pub data: Vec<f32>,
    pub nodata: Option<f32>,
}

impl GeoRaster {
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

/// A river reach from HydroRIVERS, geographic.
#[derive(Clone, Debug, Default)]
pub struct GeoRiver {
    pub hyriv_id: u64,
    pub next_down: u64,
    pub order: u8,
    pub dis_av_cms: f32,
    pub upland_skm: f32,
    /// (lat, lon), upstream to downstream.
    pub points: Vec<(f64, f64)>,
}

/// Monthly climate normals at one point (TerraClimate), plus the Koppen
/// class (Beck 2023 raster value).
#[derive(Clone, Debug, Default)]
pub struct GeoClimate {
    pub koppen_class: u8,
    pub tmax_c: [f32; 12],
    pub tmin_c: [f32; 12],
    pub ppt_mm: [f32; 12],
    pub swe_mm: [f32; 12],
    pub ws_ms: [f32; 12],
    pub srad_wm2: [f32; 12],
    pub elevation_m: f32,
}

/// Everything fetched for one area. Empty layers mean "not fetched".
#[derive(Clone, Debug, Default)]
pub struct FetchedArea {
    /// Copernicus GLO-30 heights (EGM2008), map plus margin.
    pub dem: GeoRaster,
    /// GLO-30 water body mask (WBM) and height error mask (HEM).
    pub dem_water_mask: GeoRaster,
    pub dem_error: GeoRaster,
    /// GLO-90 heights for the far land.
    pub far_dem: GeoRaster,
    /// ESA WorldCover classes.
    pub land_cover: GeoRaster,
    /// GEBCO heights (negative at sea).
    pub bathymetry: GeoRaster,
    pub rivers: Vec<GeoRiver>,
    pub climate: GeoClimate,
    /// Credits of what was actually read, with real versions.
    pub credits: Vec<wi_site::Credit>,
}

/// Fetch everything for a request (through the cache).
pub fn fetch(req: &FetchRequest, cache: &cache::Cache) -> anyhow::Result<FetchedArea> {
    let _ = (req, cache);
    anyhow::bail!("wi_fetch::fetch is not written yet (lane wi-fetch)")
}

/// What a fetch would ask for, without doing it: for `wi fetch --plan`.
pub fn plan(req: &FetchRequest) -> Vec<sources::PlannedRequest> {
    sources::all().iter().flat_map(|s| s.plan(req)).collect()
}
