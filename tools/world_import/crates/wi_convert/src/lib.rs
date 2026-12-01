//! # wi_convert: from fetched data to a site file
//!
//! Input: a [`wi_fetch::FetchedArea`] (geographic rasters and lines).
//! Output: a [`wi_site::Site`]. Steps, one module each, run in this order by
//! [`convert`]:
//! 1. [`resample`]: project the rasters into the local frame
//!    ([`wi_site::LocalTm`]): heights and masks onto a 30 m *work grid*
//!    (the source's own resolution, map plus a margin), land cover onto the
//!    10 m main grid.
//! 2. [`heights`]: on the work grid, clean the surface model into bare
//!    ground (error mask, canopy and built-up removal, despike, void fill,
//!    edge-keeping smoothing), then upsample to the 10 m grid with seeded
//!    detail whose slope follows the local slope.
//! 3. [`water`]: shores smoothed, local sea level to 0 m, sea / lake / river
//!    classes, lakes flattened to one level, rivers traced on the heights
//!    by flow routing ([`hydro`]) and carved with beds falling downstream
//!    and widths from the flow or the observed channel, dry beds in dry
//!    climates, the coast blended into GEBCO depths along a shelf slope.
//! 4. [`cover`]: land cover made consistent with the water, tree cover %.
//! 5. [`climate`]: Köppen class and TerraClimate normals (sunshine hours
//!    from solar radiation against the clear-sky radiation at the latitude).
//! 6. [`far`]: GLO-90 + GEBCO out to the far radius.
//! 7. vertical scale, then [`checks`]: is the site playable? Warnings go
//!    into `Site::notes`.
//!
//! The same input and options give the same site, byte for byte: no
//! threads, no hash maps, fixed iteration order, noise seeded from the
//! area.

pub mod checks;
pub mod climate;
pub mod cover;
pub mod far;
pub mod fixture;
pub mod heights;
pub mod hydro;
pub mod preview;
pub mod quality;
pub mod resample;
pub mod util;
pub mod water;

use wi_fetch::FetchedArea;
use wi_site::{Area, Grid, Site};

/// Where 0 m goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Datum {
    /// Local mean sea level (from the sea in the data, else EGM2008 0).
    #[default]
    SeaLevel,
    /// Inland sites: shift so the lowest lake or river surface is 0 m,
    /// because the phase 1 game keeps all water at 0 m. Ignored when the
    /// map has sea.
    LowestWater,
}

/// Choices the player or the CLI makes.
#[derive(Clone, Debug)]
pub struct ConvertOptions {
    /// Vertical exaggeration (1 = true heights).
    pub vertical_scale: f32,
    /// 0..1: how much to smooth the ground for building.
    pub smoothing: f32,
    pub datum: Datum,
    /// Seeded detail below the source resolution (0 = none, 1 = default).
    pub detail: f32,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        ConvertOptions { vertical_scale: 1.0, smoothing: 0.5, datum: Datum::SeaLevel, detail: 1.0 }
    }
}

/// Intermediate state handed between the steps.
pub struct Work {
    /// Heights on the 30 m work grid (source datum, NaN = hole).
    pub coarse: Grid<f32>,
    /// The same before the cleanup (what the source says, trees and all).
    pub coarse_raw: Grid<f32>,
    /// Height error (GLO-30 HEM, metres) on the work grid, NaN if unknown.
    pub coarse_err: Grid<f32>,
    /// Share of trees / built-up in each work cell, 0..1.
    pub coarse_trees: Grid<f32>,
    pub coarse_built: Grid<f32>,
    /// GLO-30 water body mask on the main grid (0 none, 1 ocean, 2 lake,
    /// 3 river), when fetched.
    pub wbm: Option<Grid<u8>>,
    /// Seed for the made-up detail, from the area.
    pub seed: u64,
    /// Added to source heights to reach the chosen 0 m (set by `water`).
    pub datum_offset: f32,
    pub has_sea: bool,
    /// Köppen class of the site (Beck 1..=30), for the canopy estimate.
    pub koppen_class: u8,
}

/// Fetched data to a finished site.
pub fn convert(area: &Area, data: &FetchedArea, opts: &ConvertOptions) -> anyhow::Result<Site> {
    anyhow::ensure!(!data.dem.is_empty(), "no height data (dem) was fetched");
    let mut site = Site::blank(area.clone());
    let mut work = resample::apply(&mut site, data)?;
    heights::apply(&mut site, &mut work, opts)?;
    water::apply(&mut site, &mut work, data, opts)?;
    cover::apply(&mut site)?;
    site.climate = climate::from_fetched(&data.climate, area.center_lat_deg)?;
    far::apply(&mut site, &work, data)?;
    if !data.credits.is_empty() {
        site.credits = data.credits.clone();
    }
    apply_vertical_scale(&mut site, opts.vertical_scale);
    site.notes.extend(data.warnings.iter().map(|w| format!("fetch: {w}")));
    let report = checks::check(&site);
    site.notes.extend(report.notes());
    site.notes.extend(report.warnings);
    site.validate()?;
    Ok(site)
}

/// Multiply every height (ground, lakes, rivers, far land) by `k`. The
/// unblended `sea_floor` keeps GEBCO's true depths.
pub fn apply_vertical_scale(site: &mut Site, k: f32) {
    site.height_info.vertical_scale = k;
    if k == 1.0 {
        return;
    }
    for h in &mut site.height.data {
        *h *= k;
    }
    for l in &mut site.lakes {
        l.level_m *= k;
        l.max_depth_m *= k;
    }
    for r in &mut site.rivers {
        for p in &mut r.points {
            p.surface_m *= k;
            p.bed_m *= k;
        }
    }
    if let Some(f) = &mut site.far {
        for h in &mut f.height.data {
            *h *= k;
        }
    }
}

/// A made-up site for tests and for the game's loader before real data
/// works (`wi convert --synthetic`).
pub fn synthetic(area: &Area) -> Site {
    let mut s = wi_site::example_site(area.size_m);
    s.area = area.clone();
    s.name = area.label();
    s
}

/// Seed for the made-up detail: a hash of the area, so the same place
/// always gets the same ground.
pub fn area_seed(area: &Area) -> u64 {
    util::mix(area.center_lat_deg.to_bits() ^ util::mix(area.center_lon_deg.to_bits() ^ util::mix(area.size_m.to_bits())))
}
