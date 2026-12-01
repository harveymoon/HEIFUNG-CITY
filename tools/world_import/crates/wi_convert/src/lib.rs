//! # wi_convert: from fetched data to a site file
//!
//! Lane **wi-convert** fills this in. Input: a [`wi_fetch::FetchedArea`]
//! (geographic rasters and lines). Output: a [`wi_site::Site`]. Steps, one
//! module each, run in this order by [`convert`]:
//! 1. [`resample`]: project every raster to the local frame
//!    ([`wi_site::LocalTm`]) and resample to the site grids (bilinear for
//!    heights, mode/nearest for classes).
//! 2. [`heights`]: clean the surface model into bare ground: drop
//!    error-mask cells and fill holes, subtract canopy where land cover says
//!    trees, flatten built-up bumps, despike, edge-keeping smoothing, then
//!    shift so local sea level is 0 m (`HeightInfo::datum_offset_m`).
//! 3. [`water`]: sea mask (land >= 0, sea < 0, from the DEM water mask and
//!    WorldCover), lakes flattened to one level each, HydroRIVERS lines
//!    projected, smoothed, widths from discharge, beds carved and forced to
//!    fall downstream; GEBCO blended in as a shelf off the coast.
//! 4. [`cover`]: WorldCover classes to the land-cover grid, tree cover %.
//! 5. [`climate`]: Koppen class and TerraClimate normals to
//!    [`wi_site::Climate`] (written here already).
//! 6. [`far`]: GLO-90 + GEBCO out to the far radius.
//! 7. [`checks`]: is the site playable (dry land share, dry centre, water
//!    height spread)? Warnings go into `Site::notes`.

pub mod checks;
pub mod climate;
pub mod cover;
pub mod far;
pub mod heights;
pub mod resample;
pub mod water;

use wi_fetch::FetchedArea;
use wi_site::{Area, Site};

/// Choices the player or the CLI makes.
#[derive(Clone, Debug)]
pub struct ConvertOptions {
    /// Vertical exaggeration (1 = true heights).
    pub vertical_scale: f32,
    /// 0..1: how much to smooth the ground for building.
    pub smoothing: f32,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        ConvertOptions { vertical_scale: 1.0, smoothing: 0.5 }
    }
}

/// Fetched data to a finished site.
pub fn convert(area: &Area, data: &FetchedArea, opts: &ConvertOptions) -> anyhow::Result<Site> {
    let mut site = Site::blank(area.clone());
    site.height_info.vertical_scale = opts.vertical_scale;
    resample::apply(&mut site, data)?;
    heights::apply(&mut site, data, opts)?;
    water::apply(&mut site, data)?;
    cover::apply(&mut site, data)?;
    site.climate = climate::from_fetched(&data.climate)?;
    far::apply(&mut site, data)?;
    if !data.credits.is_empty() {
        site.credits = data.credits.clone();
    }
    site.notes.extend(checks::check(&site).warnings);
    site.validate()?;
    Ok(site)
}

/// A made-up site for tests and for the game's loader before real data
/// works (`wi convert --synthetic`).
pub fn synthetic(area: &Area) -> Site {
    let mut s = wi_site::example_site(area.size_m);
    s.area = area.clone();
    s.name = area.label();
    s
}
