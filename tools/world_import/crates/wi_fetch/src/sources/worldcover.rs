//! ESA WorldCover 10 m v200 (2021) from the AWS open-data bucket: 3° COG
//! tiles named by their south-west corner, read by range requests. Tiles
//! the bucket does not have are open sea: filled with 80 (water).

use super::{PlannedRequest, Source};
use crate::cache::Cache;
use crate::cog::{parallel_map, read_window};
use crate::{http, FetchRequest, FetchedArea, GeoRaster};
use wi_site::GeoBounds;

pub const VERSION: &str = "v200 (2021)";
const ID: &str = "esa-worldcover";
/// WorldCover's permanent water class.
pub const WATER: f32 = 80.0;

/// The 3° tiles (south-west corners) covering a box.
pub fn tiles(b: GeoBounds) -> Vec<(i32, i32)> {
    let f3 = |v: f64| (v / 3.0).floor() as i32 * 3;
    let mut t = Vec::new();
    let mut lat = f3(b.south);
    while (lat as f64) < b.north {
        let mut lon = f3(b.west);
        while (lon as f64) < b.east {
            t.push((lat, (lon + 540).rem_euclid(360) - 180));
            lon += 3;
        }
        lat += 3;
    }
    t
}

pub fn tile_url(lat: i32, lon: i32) -> String {
    let ns = if lat >= 0 { 'N' } else { 'S' };
    let ew = if lon >= 0 { 'E' } else { 'W' };
    format!("https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_{ns}{:02}{ew}{:03}_Map.tif", lat.abs(), lon.abs())
}

pub struct WorldCover;

impl Source for WorldCover {
    fn id(&self) -> &'static str {
        ID
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        let b = req.map_bounds();
        tiles(b).into_iter().map(|(lat, lon)| PlannedRequest { source: ID, what: "land cover 3° tile (window only)".into(), url: tile_url(lat, lon), bounds: b }).collect()
    }
}

pub fn fetch(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let b = req.map_bounds();
    let ts = tiles(b);
    let parts = parallel_map(&ts, 2, |&(lat, lon)| {
        let url = tile_url(lat, lon);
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
    out.land_cover = if parts.is_empty() {
        // All sea: a coarse constant raster is enough.
        let d = 1.0 / 1200.0;
        let (w, h) = (((b.east - b.west) / d).ceil() as u32 + 1, ((b.north - b.south) / d).ceil() as u32 + 1);
        GeoRaster { north_lat: b.north, west_lon: b.west, dlat: d, dlon: d, width: w, height: h, data: vec![WATER; (w * h) as usize], nodata: Some(0.0) }
    } else {
        GeoRaster::mosaic(&parts, b, WATER, Some(0.0))
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_tiles() {
        assert_eq!(tile_url(21, 114), "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_N21E114_Map.tif");
        assert!(tile_url(-42, -75).ends_with("S42W075_Map.tif"));
        assert_eq!(tiles(GeoBounds { south: 22.2, west: 114.1, north: 22.4, east: 114.3 }), vec![(21, 114)]);
        assert_eq!(tiles(GeoBounds { south: -41.4, west: 174.7, north: -41.2, east: 174.9 }), vec![(-42, 174)]);
        assert_eq!(tiles(GeoBounds { south: 23.9, west: 116.9, north: 24.1, east: 117.1 }).len(), 4);
    }
}
