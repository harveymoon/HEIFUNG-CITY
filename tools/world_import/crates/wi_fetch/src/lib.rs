//! # wi_fetch: getting the data for one area
//!
//! - [`cache`]: where downloads live (`Q:/BUILD_CACHE/Heifung_District/worlddata`
//!   by default, `WI_CACHE` to override) and how files are keyed, so a
//!   re-run never downloads again.
//! - [`http`]: the one HTTP client: generic User-Agent [`http::USER_AGENT`],
//!   range requests, retry/backoff, a polite limit per host, byte counters,
//!   `WI_OFFLINE=1` to forbid the network. Only the area's coordinates ever
//!   leave the machine.
//! - [`cog`]: (Cloud-Optimized) GeoTIFF reader over range requests: read
//!   the IFD, then only the tiles that overlap the area.
//! - [`ledger`]: which areas are already in the cache, and what a fetch
//!   would still download (asked without downloading).
//! - [`zip`]: read one member of a remote zip by range requests.
//! - [`sources`]: one module per data source (all commercial-OK, see
//!   `CREDITS.md`), each turning an area into decoded rasters, lines or
//!   numbers in geographic coordinates.
//! - [`FetchedArea`]: everything fetched for one area, handed to
//!   `wi_convert`. Still geographic (lat/lon). [`GeoRaster::to_local_grid`]
//!   projects and resamples a raster onto a site grid for the converter.
//!
//! Rules: never download a global file over 1 GB (the GEBCO grid is read by
//! range requests, only the area's tiles); continent-sized river files and
//! the Koppen map (one zip member) once are fine.

pub mod cache;
pub mod cog;
pub mod http;
pub mod ledger;
pub mod sources;
pub mod zip;

use serde::{Deserialize, Serialize};
use std::time::Instant;
use wi_site::{Area, GeoBounds, Grid, GridSpec, LocalTm};

/// What to fetch.
#[derive(Clone, Debug)]
pub struct FetchRequest {
    pub area: Area,
    /// Extra margin around the map for resampling and cleanup, metres.
    pub margin_m: f64,
    /// Also fetch the far land (GLO-90 out to `area.far_radius_m`).
    pub far: bool,
    /// Also ask OpenStreetMap for the waterways of the map's box, as a
    /// guide for the converter's rivers ([`sources::osm`]). Default on.
    pub osm: bool,
}

impl FetchRequest {
    pub fn new(area: Area) -> Self {
        FetchRequest { area, margin_m: 500.0, far: true, osm: true }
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
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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
    /// Row-major, north row first. `nodata` marks holes (NaN too).
    pub data: Vec<f32>,
    pub nodata: Option<f32>,
}

/// How [`GeoRaster::to_local_grid`] samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resample {
    /// Heights and other continuous values.
    Bilinear,
    /// Classes and masks.
    Nearest,
}

impl GeoRaster {
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// The box the sample centres span.
    pub fn bounds(&self) -> GeoBounds {
        GeoBounds {
            north: self.north_lat,
            west: self.west_lon,
            south: self.north_lat - (self.height.max(1) - 1) as f64 * self.dlat,
            east: self.west_lon + (self.width.max(1) - 1) as f64 * self.dlon,
        }
    }

    /// Is `v` a hole?
    pub fn is_nodata(&self, v: f32) -> bool {
        v.is_nan() || self.nodata == Some(v)
    }

    /// Sample (col, row), `None` outside or on a hole.
    pub fn at(&self, col: i64, row: i64) -> Option<f32> {
        if col < 0 || row < 0 || col >= self.width as i64 || row >= self.height as i64 {
            return None;
        }
        let v = self.data[row as usize * self.width as usize + col as usize];
        (!self.is_nodata(v)).then_some(v)
    }

    /// Fractional (col, row) of a lat/lon. Longitudes are taken modulo 360
    /// degrees relative to the raster, so a raster across the +-180 line
    /// (its `west_lon` may be below -180) can be asked either way.
    pub fn pixel(&self, lat: f64, lon: f64) -> (f64, f64) {
        let mut d = (lon - self.west_lon).rem_euclid(360.0);
        if d > 180.0 + self.width as f64 * self.dlon / 2.0 {
            d -= 360.0;
        }
        (d / self.dlon, (self.north_lat - lat) / self.dlat)
    }

    /// Nearest sample at a lat/lon.
    pub fn sample_nearest(&self, lat: f64, lon: f64) -> Option<f32> {
        let (c, r) = self.pixel(lat, lon);
        self.at(c.round() as i64, r.round() as i64)
    }

    /// Bilinear sample at a lat/lon; holes are left out of the weights, and
    /// `None` only if all four neighbours are holes or outside.
    pub fn sample_bilinear(&self, lat: f64, lon: f64) -> Option<f32> {
        let (c, r) = self.pixel(lat, lon);
        let (c0, r0) = (c.floor(), r.floor());
        let (fx, fy) = (c - c0, r - r0);
        let (c0, r0) = (c0 as i64, r0 as i64);
        let mut sum = 0.0f64;
        let mut wsum = 0.0f64;
        for (dc, dr, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
            if let Some(v) = self.at(c0 + dc, r0 + dr) {
                sum += v as f64 * w;
                wsum += w;
            }
        }
        (wsum > 1e-9).then(|| (sum / wsum) as f32)
    }

    /// Project onto a site grid: every grid point -> lat/lon through `tm` ->
    /// sample. Points with no data get `fill`.
    pub fn to_local_grid(&self, tm: &LocalTm, spec: GridSpec, mode: Resample, fill: f32) -> Grid<f32> {
        let mut g = Grid::filled(spec, fill);
        for j in 0..spec.ny {
            for i in 0..spec.nx {
                let (x, y) = spec.pos(i, j);
                let (lat, lon) = tm.to_geo(x, y);
                let v = match mode {
                    Resample::Bilinear => self.sample_bilinear(lat, lon),
                    Resample::Nearest => self.sample_nearest(lat, lon),
                };
                if let Some(v) = v {
                    g.set(i, j, v);
                }
            }
        }
        g
    }

    /// Join rasters (e.g. one window per 1° DEM tile) onto one grid that
    /// covers `bounds`, at the finest spacing among them, aligned to the
    /// first part's samples. Cells no part covers get `fill`.
    pub fn mosaic(parts: &[GeoRaster], bounds: GeoBounds, fill: f32, nodata: Option<f32>) -> GeoRaster {
        let parts: Vec<&GeoRaster> = parts.iter().filter(|p| !p.is_empty()).collect();
        let Some(first) = parts.first() else {
            return GeoRaster::default();
        };
        let dlat = parts.iter().map(|p| p.dlat).fold(f64::MAX, f64::min);
        let dlon = parts.iter().map(|p| p.dlon).fold(f64::MAX, f64::min);
        // Align to the first part's grid, covering the bounds.
        let k_n = ((bounds.north - first.north_lat) / dlat).ceil();
        let north = first.north_lat + k_n * dlat;
        let k_w = ((first.west_lon - bounds.west) / dlon).ceil();
        let west = first.west_lon - k_w * dlon;
        let width = ((bounds.east - west) / dlon).ceil() as u32 + 1;
        let height = ((north - bounds.south) / dlat).ceil() as u32 + 1;
        let mut data = vec![fill; width as usize * height as usize];
        for r in 0..height {
            let lat = north - r as f64 * dlat;
            for c in 0..width {
                let lon = west + c as f64 * dlon;
                for p in &parts {
                    let (pc, pr) = p.pixel(lat, lon);
                    let (pc, pr) = (pc.round() as i64, pr.round() as i64);
                    if pc >= 0 && pr >= 0 && pc < p.width as i64 && pr < p.height as i64 {
                        data[(r * width + c) as usize] = p.data[pr as usize * p.width as usize + pc as usize];
                        break;
                    }
                }
            }
        }
        GeoRaster { north_lat: north, west_lon: west, dlat, dlon, width, height, data, nodata }
    }

    /// (min, max) over valid samples.
    pub fn range(&self) -> Option<(f32, f32)> {
        let mut it = self.data.iter().copied().filter(|v| !self.is_nodata(*v));
        let f = it.next()?;
        Some(it.fold((f, f), |(a, b), v| (a.min(v), b.max(v))))
    }
}

/// A river reach from HydroRIVERS, geographic.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GeoRiver {
    pub hyriv_id: u64,
    pub next_down: u64,
    /// Strahler order (ORD_STRA).
    pub order: u8,
    pub dis_av_cms: f32,
    pub upland_skm: f32,
    /// (lat, lon), upstream to downstream.
    pub points: Vec<(f64, f64)>,
}

/// Monthly climate normals at one point (TerraClimate), plus the Koppen
/// class (Beck 2023 raster value).
/// One OpenStreetMap waterway, kept only in memory and in the download
/// cache as a guide for the converter: never written into a site file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeoWaterway {
    /// Class: see the constants in [`sources::osm`] (1 river, 2 stream,
    /// 3 tidal channel, 4 canal, 5 drain, 6 ditch).
    pub kind: u8,
    /// Tagged as not always carrying water.
    pub intermittent: bool,
    /// In a tunnel or a culvert.
    pub tunnel: bool,
    /// (lat, lon) degrees.
    pub points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GeoClimate {
    pub koppen_class: u8,
    pub tmax_c: [f32; 12],
    pub tmin_c: [f32; 12],
    pub ppt_mm: [f32; 12],
    pub swe_mm: [f32; 12],
    pub ws_ms: [f32; 12],
    pub srad_wm2: [f32; 12],
    /// Ground height at the climate sample (from the DEM), metres.
    pub elevation_m: f32,
    /// Where the climate was sampled (the TerraClimate cell used).
    #[serde(default)]
    pub sample_lat: f64,
    #[serde(default)]
    pub sample_lon: f64,
}

/// Everything fetched for one area. Empty layers mean "not fetched".
///
/// Conventions:
/// - `dem`: Copernicus GLO-30 heights, metres above EGM2008. A 1° tile the
///   bucket does not have (all sea) is filled with 0 m and water mask 1.
/// - `dem_water_mask` (WBM): 0 land, 1 ocean, 2 lake, 3 river.
/// - `dem_error` (HEM): height error, metres (1 sigma).
/// - `dem_edit` (EDM): 0 void, 1 not edited, 2..: edited / infilled /
///   flattened (see the Copernicus product handbook).
/// - `dem_fill` (FLM): fill source, 1 = not filled (the DEM's own data).
/// - `land_cover`: ESA WorldCover codes (10 tree, 20 shrub, 30 grass,
///   40 crop, 50 built, 60 bare, 70 snow, 80 water, 90 wetland,
///   95 mangrove, 100 moss); missing tiles (open sea) are 80.
/// - `bathymetry`: GEBCO heights, metres (negative at sea), far bounds.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FetchedArea {
    pub dem: GeoRaster,
    pub dem_water_mask: GeoRaster,
    pub dem_error: GeoRaster,
    #[serde(default)]
    pub dem_edit: GeoRaster,
    #[serde(default)]
    pub dem_fill: GeoRaster,
    /// GLO-90 heights for the far land.
    pub far_dem: GeoRaster,
    /// GLO-90 water body mask for the far land (codes as `dem_water_mask`).
    #[serde(default)]
    pub far_water_mask: GeoRaster,
    pub land_cover: GeoRaster,
    pub bathymetry: GeoRaster,
    /// HydroRIVERS reaches over the far bounds (the map bounds without far
    /// land). Since the rivers lane only used for the flow of rivers that
    /// enter the area from outside; the river courses come from the heights.
    pub rivers: Vec<GeoRiver>,
    pub climate: GeoClimate,
    /// Credits of what was actually read, with real versions.
    pub credits: Vec<wi_site::Credit>,
    /// Non-fatal problems (a source that failed, a fallback used).
    #[serde(default)]
    pub warnings: Vec<String>,
    /// JRC Global Surface Water occurrence over the map: percent of the
    /// observations 1984-2024 in which a 30 m cell was water (0 = never,
    /// 100 = always; 255 = no data). Empty when not fetched (and in
    /// fixtures saved before 2026-12).
    #[serde(default)]
    pub surface_water: GeoRaster,
    /// OpenStreetMap waterways of the map's box (a guide only; empty when
    /// not asked for or when the map shows none).
    #[serde(default)]
    pub waterways: Vec<GeoWaterway>,
    /// OpenStreetMap was asked and answered (also when it had no ways).
    #[serde(default)]
    pub waterways_asked: bool,
}

/// The fixture layout before the OpenStreetMap guide ("WIFETCH2").
#[derive(Deserialize)]
struct FetchedAreaV2 {
    dem: GeoRaster,
    dem_water_mask: GeoRaster,
    dem_error: GeoRaster,
    dem_edit: GeoRaster,
    dem_fill: GeoRaster,
    far_dem: GeoRaster,
    far_water_mask: GeoRaster,
    land_cover: GeoRaster,
    bathymetry: GeoRaster,
    rivers: Vec<GeoRiver>,
    climate: GeoClimate,
    credits: Vec<wi_site::Credit>,
    warnings: Vec<String>,
    surface_water: GeoRaster,
}

/// The fixture layout before `surface_water` was added (bincode has no
/// field names, so an older file needs its own struct).
#[derive(Deserialize)]
struct FetchedAreaV1 {
    dem: GeoRaster,
    dem_water_mask: GeoRaster,
    dem_error: GeoRaster,
    dem_edit: GeoRaster,
    dem_fill: GeoRaster,
    far_dem: GeoRaster,
    far_water_mask: GeoRaster,
    land_cover: GeoRaster,
    bathymetry: GeoRaster,
    rivers: Vec<GeoRiver>,
    climate: GeoClimate,
    credits: Vec<wi_site::Credit>,
    warnings: Vec<String>,
}

const FIXTURE_MAGIC_V1: &[u8; 8] = b"WIFETCH1";
const FIXTURE_MAGIC_V2: &[u8; 8] = b"WIFETCH2";
const FIXTURE_MAGIC: &[u8; 8] = b"WIFETCH3";

impl FetchedArea {
    /// Save as a fixture (deflated bincode): tests run on it offline.
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        use std::io::Write;
        let raw = bincode::serialize(self)?;
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(9));
        z.write_all(&raw)?;
        let mut out = FIXTURE_MAGIC.to_vec();
        out.extend(z.finish()?);
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, out)?;
        Ok(())
    }

    pub fn load(path: &std::path::Path) -> anyhow::Result<FetchedArea> {
        use std::io::Read;
        let b = std::fs::read(path)?;
        let old = b.starts_with(FIXTURE_MAGIC_V1);
        let v2 = b.starts_with(FIXTURE_MAGIC_V2);
        anyhow::ensure!(old || v2 || b.starts_with(FIXTURE_MAGIC), "{}: not a fetched-area fixture", path.display());
        let mut raw = Vec::new();
        flate2::read::DeflateDecoder::new(&b[8..]).read_to_end(&mut raw)?;
        if v2 {
            let v: FetchedAreaV2 = bincode::deserialize(&raw)?;
            return Ok(FetchedArea {
                dem: v.dem,
                dem_water_mask: v.dem_water_mask,
                dem_error: v.dem_error,
                dem_edit: v.dem_edit,
                dem_fill: v.dem_fill,
                far_dem: v.far_dem,
                far_water_mask: v.far_water_mask,
                land_cover: v.land_cover,
                bathymetry: v.bathymetry,
                rivers: v.rivers,
                climate: v.climate,
                credits: v.credits,
                warnings: v.warnings,
                surface_water: v.surface_water,
                ..Default::default()
            });
        }
        if old {
            let v: FetchedAreaV1 = bincode::deserialize(&raw)?;
            return Ok(FetchedArea {
                dem: v.dem,
                dem_water_mask: v.dem_water_mask,
                dem_error: v.dem_error,
                dem_edit: v.dem_edit,
                dem_fill: v.dem_fill,
                far_dem: v.far_dem,
                far_water_mask: v.far_water_mask,
                land_cover: v.land_cover,
                bathymetry: v.bathymetry,
                rivers: v.rivers,
                climate: v.climate,
                credits: v.credits,
                warnings: v.warnings,
                ..Default::default()
            });
        }
        Ok(bincode::deserialize(&raw)?)
    }
}

/// A progress message from [`fetch_with`].
#[derive(Clone, Debug)]
pub struct Progress {
    /// Steps finished and the total.
    pub done: u32,
    pub total: u32,
    pub message: String,
}

/// What one fetch cost.
#[derive(Clone, Debug, Default)]
pub struct FetchReport {
    pub seconds: f64,
    pub net: http::Stats,
    /// (source id, seconds, bytes downloaded) per step.
    pub steps: Vec<(String, f64, u64)>,
}

/// Fetch everything for a request (through the cache).
pub fn fetch(req: &FetchRequest, cache: &cache::Cache) -> anyhow::Result<FetchedArea> {
    fetch_with(req, cache, &mut |_| {}).map(|(a, _)| a)
}

/// [`fetch`] with progress messages and a cost report. The heights are
/// required; any other source that fails becomes a warning (and its layer
/// stays empty), so one service being down does not block a site.
pub fn fetch_with(req: &FetchRequest, cache: &cache::Cache, progress: &mut dyn FnMut(Progress)) -> anyhow::Result<(FetchedArea, FetchReport)> {
    let t0 = Instant::now();
    let net0 = http::stats();
    let mut out = FetchedArea::default();
    let mut report = FetchReport::default();
    let total = steps(req).len() as u32;
    let mut done = 0;
    let mut step = |name: &str, out: &mut FetchedArea, report: &mut FetchReport, required: bool, f: &dyn Fn(&mut FetchedArea) -> anyhow::Result<()>| -> anyhow::Result<()> {
        progress(Progress { done, total, message: format!("{name}...") });
        let (ts, b0) = (Instant::now(), http::stats().bytes);
        let r = f(out);
        report.steps.push((name.to_string(), ts.elapsed().as_secs_f64(), http::stats().bytes - b0));
        done += 1;
        match r {
            Ok(()) => {
                progress(Progress { done, total, message: format!("{name}: done") });
                Ok(())
            }
            Err(e) if !required => {
                let w = format!("{name} failed: {e:#}");
                progress(Progress { done, total, message: w.clone() });
                out.warnings.push(w);
                Ok(())
            }
            Err(e) => Err(e.context(format!("{name} (required)"))),
        }
    };
    for (name, required, f) in steps(req) {
        step(name, &mut out, &mut report, required, &|o| f(req, cache, o))?;
    }
    // Credits: only the sources actually read.
    let used = |id: &str| match id {
        "copernicus-glo30" => !out.dem.is_empty(),
        "copernicus-glo90" => !out.far_dem.is_empty(),
        "esa-worldcover" => !out.land_cover.is_empty(),
        "gebco" => !out.bathymetry.is_empty(),
        "jrc-gsw" => !out.surface_water.is_empty(),
        // Credited only when its lines were read (islands outside its
        // cover have none).
        "hydrorivers" => !out.rivers.is_empty(),
        "koppen-beck2023" => out.climate.koppen_class != 0,
        "terraclimate" => out.climate.tmax_c != [0.0; 12],
        "osm-waterways" => out.waterways_asked,
        _ => false,
    };
    out.credits = sources::credits().into_iter().filter(|c| used(&c.id)).collect();
    report.seconds = t0.elapsed().as_secs_f64();
    let n = http::stats();
    report.net = http::Stats { bytes: n.bytes - net0.bytes, requests: n.requests - net0.requests, cache_hits: n.cache_hits - net0.cache_hits };
    // Every source answered: the area is in the cache from now on.
    if out.warnings.is_empty() {
        let _ = ledger::record(cache, &req.area);
    }
    Ok((out, report))
}

/// One source's fetch.
pub(crate) type StepFn = fn(&FetchRequest, &cache::Cache, &mut FetchedArea) -> anyhow::Result<()>;

fn far_step(req: &FetchRequest, cache: &cache::Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    if req.far {
        sources::copernicus::fetch_far(req, cache, out)
    } else {
        Ok(())
    }
}

/// The sources a fetch reads, in order: (credit id, required, fetch).
pub(crate) fn steps(req: &FetchRequest) -> Vec<(&'static str, bool, StepFn)> {
    let mut v = base_steps();
    if req.osm {
        v.push(("osm-waterways", false, sources::osm::fetch as StepFn));
    }
    v
}

fn base_steps() -> Vec<(&'static str, bool, StepFn)> {
    vec![
        ("copernicus-glo30", true, sources::copernicus::fetch_map as StepFn),
        ("copernicus-glo90", false, far_step as StepFn),
        ("esa-worldcover", false, sources::worldcover::fetch as StepFn),
        ("gebco", false, sources::gebco::fetch as StepFn),
        ("jrc-gsw", false, sources::jrc_gsw::fetch as StepFn),
        ("hydrorivers", false, sources::hydrorivers::fetch as StepFn),
        ("koppen-beck2023", false, sources::koppen::fetch as StepFn),
        ("terraclimate", false, sources::terraclimate::fetch as StepFn),
    ]
}

/// What a fetch would ask for, without doing it: for `wi fetch --plan`.
pub fn plan(req: &FetchRequest) -> Vec<sources::PlannedRequest> {
    sources::all().iter().flat_map(|s| s.plan(req)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> GeoRaster {
        // 0.01° grid, NW sample at 23N 114E, value = col + 10 row.
        let (w, h) = (20u32, 10u32);
        GeoRaster {
            north_lat: 23.0,
            west_lon: 114.0,
            dlat: 0.01,
            dlon: 0.01,
            width: w,
            height: h,
            data: (0..w * h).map(|i| (i % w) as f32 + 10.0 * (i / w) as f32).collect(),
            nodata: Some(-1.0),
        }
    }

    #[test]
    fn bilinear_and_nearest() {
        let r = ramp();
        assert_eq!(r.sample_nearest(23.0, 114.0), Some(0.0));
        let v = r.sample_bilinear(22.995, 114.015).unwrap();
        assert!((v - (1.5 + 5.0)).abs() < 1e-4, "{v}");
        assert_eq!(r.sample_bilinear(10.0, 10.0), None);
        let mut h = r.clone();
        h.data[0] = -1.0;
        assert_eq!(h.sample_nearest(23.0, 114.0), None);
        assert!((h.sample_bilinear(23.0, 114.005).unwrap() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn mosaic_joins_parts() {
        let a = ramp();
        let mut b = ramp();
        b.west_lon = 114.2;
        b.data.iter_mut().for_each(|v| *v += 1000.0);
        let bounds = GeoBounds { south: 22.92, west: 114.0, north: 23.0, east: 114.38 };
        let m = GeoRaster::mosaic(&[a, b], bounds, -5.0, Some(-1.0));
        assert_eq!(m.sample_nearest(23.0, 114.0), Some(0.0));
        assert_eq!(m.sample_nearest(23.0, 114.21), Some(1001.0));
        assert!(m.bounds().east >= bounds.east && m.bounds().south <= bounds.south);
    }

    #[test]
    fn local_grid() {
        let r = ramp();
        let tm = LocalTm::new(22.95, 114.1);
        let g = r.to_local_grid(&tm, GridSpec::centered(1000.0, 100.0), Resample::Bilinear, f32::NAN);
        assert!(g.data.iter().all(|v| v.is_finite()));
        // Centre: col 10, row 5 -> 60.
        let c = g.get(5, 5);
        assert!((c - 60.0).abs() < 0.01, "{c}");
    }

    #[test]
    fn fixture_round_trip() {
        let mut a = FetchedArea { dem: ramp(), ..Default::default() };
        a.rivers.push(GeoRiver { hyriv_id: 7, points: vec![(1.0, 2.0)], ..Default::default() });
        a.waterways.push(GeoWaterway { kind: 2, intermittent: true, tunnel: false, points: vec![(1.0, 2.0), (1.1, 2.1)] });
        a.waterways_asked = true;
        let p = std::env::temp_dir().join(format!("wi_fixture_{}.wifa", std::process::id()));
        a.save(&p).unwrap();
        let b = FetchedArea::load(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!(b.dem.data, a.dem.data);
        assert_eq!(b.rivers[0].hyriv_id, 7);
        assert!(b.waterways_asked && b.waterways == a.waterways && b.waterways.len() == 1);
    }
}
