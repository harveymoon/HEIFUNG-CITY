//! Project the fetched geographic rasters into the site's local grids.
//!
//! For every grid sample: local (x, y) -> `LocalTm::to_geo` -> sample the
//! source raster (bilinear for heights, nearest/mode for classes). Nodata
//! stays marked for `heights` to fill.
//!
//! Stub: lane wi-convert writes it. Leaves the blank site's layer as is.

use wi_fetch::FetchedArea;
use wi_site::Site;

pub fn apply(site: &mut Site, data: &FetchedArea) -> anyhow::Result<()> {
    let _ = (site, data);
    Ok(())
}
