//! Cloud-Optimized GeoTIFF over HTTP range requests (stub).
//!
//! Plan: read the first ~64 KB (header + IFDs), find the tile grid and
//! GeoTIFF tags (ModelTiepoint, ModelPixelScale, GDAL_NODATA), then range-
//! read and decompress (deflate/LZW, predictor 2/3) only the tiles that
//! overlap the requested box. Cache each tile by URL + byte range.

use crate::GeoRaster;
use wi_site::GeoBounds;

/// Read the part of a COG covering `bounds`.
pub fn read_window(url: &str, bounds: GeoBounds, cache: &crate::cache::Cache) -> anyhow::Result<GeoRaster> {
    let _ = (url, bounds, cache);
    anyhow::bail!("cog::read_window is not written yet (lane wi-fetch)")
}
