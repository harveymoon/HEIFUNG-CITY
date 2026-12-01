//! GEBCO grid (15 arc-second sea floor and land heights). Read from the
//! Cloud-Optimized GeoTIFF mirror on Source Cooperative
//! (`data.source.coop/ausantarctic/gebco`, published by the Australian
//! Antarctic Division) by range requests: only the area's tiles, never the
//! 3 GB grid. GEBCO's terms: public domain, cite it, imply no endorsement.

use super::{grow, PlannedRequest, Source};
use crate::cache::Cache;
use crate::cog::read_window;
use crate::{FetchRequest, FetchedArea};

/// The release read (the newest on the mirror).
pub const VERSION: &str = "GEBCO_2026";
pub const URL: &str = "https://data.source.coop/ausantarctic/gebco/GEBCO_2026.tif";
pub const CREDIT_LINE: &str = "GEBCO Bathymetric Compilation Group 2026 (2026) The GEBCO_2026 Grid - a continuous terrain model for oceans and land at 15 arc-second intervals. doi:10.5285/4f68d5c7-45eb-f999-e063-7086abc036fa. Sea-floor heights from GEBCO; GEBCO does not endorse this product.";
const ID: &str = "gebco";

pub struct Gebco;

impl Source for Gebco {
    fn id(&self) -> &'static str {
        ID
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        let b = if req.far { req.far_bounds() } else { req.map_bounds() };
        vec![PlannedRequest { source: ID, what: "sea floor, window of the COG mirror (range reads only)".into(), url: URL.into(), bounds: b }]
    }
}

/// GEBCO over the far bounds (or the map, without far land), one cell of
/// margin so the converter can interpolate up to the edge.
pub fn fetch(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let b = grow(if req.far { req.far_bounds() } else { req.map_bounds() }, 1.0 / 240.0);
    out.bathymetry = read_window(URL, ID, b, cache)?.ok_or_else(|| anyhow::anyhow!("GEBCO grid does not cover the area"))?;
    Ok(())
}
