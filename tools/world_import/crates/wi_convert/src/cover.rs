//! Land cover (WorldCover codes) and tree cover percent.
//!
//! Stub: lane wi-convert writes it. Leaves the blank site's layer as is.

use wi_fetch::FetchedArea;
use wi_site::Site;

pub fn apply(site: &mut Site, data: &FetchedArea) -> anyhow::Result<()> {
    let _ = (site, data);
    Ok(())
}
