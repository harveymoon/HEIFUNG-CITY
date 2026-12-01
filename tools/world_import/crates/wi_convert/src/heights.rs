//! Surface model to bare ground: error mask, hole filling, canopy and
//! building removal, despike, edge-keeping smoothing, datum offset so local
//! sea level is 0 m, vertical scale. Record each step in
//! `site.height_info.cleanup`.
//!
//! Stub: lane wi-convert writes it. Leaves the blank site's layer as is.

use wi_fetch::FetchedArea;
use wi_site::Site;

pub fn apply(site: &mut Site, data: &FetchedArea, opts: &crate::ConvertOptions) -> anyhow::Result<()> {
    let _ = (site, (data, opts));
    Ok(())
}
