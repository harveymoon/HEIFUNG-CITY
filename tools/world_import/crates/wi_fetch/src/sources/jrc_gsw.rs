//! JRC Global Surface Water v1.5 (1984-2024), the *occurrence* layer: for
//! every 30 m cell, the percent of the Landsat observations in which it was
//! water (0 never, 100 always, 255 no data). It tells permanent water (the
//! real shape of rivers, lakes and estuaries) from water that is there only
//! part of the time (seasonal rivers, flood plains, tidal flats) and from
//! dry river beds, which the height data and one-year land cover cannot.
//!
//! Access: 10° x 10° Cloud-Optimized GeoTIFFs, named by their north-west
//! corner, on the JRC's object store; read by range requests (the header,
//! then only the area's blocks: a few hundred kB for a map).
//!
//! Licence (the source's own download page, read 2026-11-30): "All data
//! here is produced under the Copernicus Programme and is provided free of
//! charge, without restriction of use." Credit: "Source: EC JRC/Google" and
//! the citation Pekel et al. 2016.

use super::{PlannedRequest, Source};
use crate::cache::Cache;
use crate::cog::{parallel_map, read_window};
use crate::{http, FetchRequest, FetchedArea, GeoRaster};
use wi_site::GeoBounds;

pub const VERSION: &str = "v1.5 (1984-2024), occurrence";
const ID: &str = "jrc-gsw";
const BASE: &str = "https://s3.waw4-1.cloudferro.com/swift/v1/global-surface-water/download2024/Aggregated/VER1-5/occurrence";
/// Value of cells without observations.
pub const NO_DATA: f32 = 255.0;

/// The 10° tiles covering a box, as (west edge, north edge) in degrees.
/// Tiles exist from 180°W to 180°E and 80°N to 60°S.
pub fn tiles(b: GeoBounds) -> Vec<(i32, i32)> {
    let f10 = |v: f64| (v / 10.0).floor() as i32 * 10;
    let mut t = Vec::new();
    let mut lat = f10(b.south);
    while (lat as f64) < b.north {
        let mut lon = f10(b.west);
        while (lon as f64) < b.east {
            let (w, n) = ((lon + 540).rem_euclid(360) - 180, lat + 10);
            if (-50..=80).contains(&n) && !t.contains(&(w, n)) {
                t.push((w, n));
            }
            lon += 10;
        }
        lat += 10;
    }
    t
}

pub fn tile_url(west: i32, north: i32) -> String {
    let ew = if west >= 0 { 'E' } else { 'W' };
    let ns = if north >= 0 { 'N' } else { 'S' };
    format!("{BASE}/occurrence_{}{ew}_{}{ns}_v1_5_2024.tif", west.abs(), north.abs())
}

pub struct JrcSurfaceWater;

impl Source for JrcSurfaceWater {
    fn id(&self) -> &'static str {
        ID
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        let b = req.map_bounds();
        tiles(b).into_iter().map(|(w, n)| PlannedRequest { source: ID, what: "surface water occurrence 10° tile (window only)".into(), url: tile_url(w, n), bounds: b }).collect()
    }
}

/// Occurrence over the map plus margin. Tiles the store does not have
/// (open ocean, the far south) are left as no data.
pub fn fetch(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let b = req.map_bounds();
    let ts = tiles(b);
    let parts = parallel_map(&ts, 2, |&(w, n)| {
        let url = tile_url(w, n);
        if cache.known_missing(ID, &url) {
            return Ok(None);
        }
        match read_window(&url, ID, b, cache) {
            Err(e) if http::is_not_found(&e) => {
                cache.mark_missing(ID, &url)?;
                Ok(None)
            }
            r => r,
        }
    });
    let parts: Vec<GeoRaster> = parts.into_iter().filter_map(|r| r.transpose()).collect::<anyhow::Result<_>>()?;
    out.surface_water = if parts.is_empty() { GeoRaster::default() } else { GeoRaster::mosaic(&parts, b, NO_DATA, Some(NO_DATA)) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_tiles() {
        // Colon, Panama: 9.36N 79.87W is in the tile whose corner is 80W 10N.
        assert_eq!(tiles(GeoBounds { south: 9.3, west: -79.95, north: 9.42, east: -79.8 }), vec![(-80, 10)]);
        assert!(tile_url(-80, 10).ends_with("/occurrence_80W_10N_v1_5_2024.tif"));
        // South of the equator and east of Greenwich.
        assert_eq!(tiles(GeoBounds { south: -22.72, west: 14.5, north: -22.62, east: 14.62 }), vec![(10, -20)]);
        assert!(tile_url(10, -20).ends_with("/occurrence_10E_20S_v1_5_2024.tif"));
        assert!(tile_url(0, 0).ends_with("/occurrence_0E_0N_v1_5_2024.tif"));
        // A box over a tile corner needs four tiles; one across +-180 two.
        assert_eq!(tiles(GeoBounds { south: 39.9, west: -0.1, north: 40.1, east: 0.1 }).len(), 4);
        assert_eq!(tiles(GeoBounds { south: 65.0, west: 179.9, north: 65.1, east: 180.1 }), vec![(170, 70), (-180, 70)]);
    }
}
