//! Sea, lakes and rivers: water grid, lake ids and levels, river lines
//! (smoothed, widths from discharge, beds carved and falling downstream),
//! GEBCO shelf blended off the coast into `height` and `sea_floor`.
//!
//! Stub: lane wi-convert writes it. Leaves the blank site's layer as is.

use wi_fetch::FetchedArea;
use wi_site::Site;

pub fn apply(site: &mut Site, data: &FetchedArea) -> anyhow::Result<()> {
    let _ = (site, data);
    Ok(())
}
