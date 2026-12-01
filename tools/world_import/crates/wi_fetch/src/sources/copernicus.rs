//! Copernicus DEM GLO-30 / GLO-90 from the AWS open-data buckets
//! (`copernicus-dem-30m`, `copernicus-dem-90m`): 1° COG tiles, read by
//! range requests, plus the AUXFILES masks (water body, height error,
//! edit, fill). A tile the bucket does not have is open sea (or, for
//! GLO-30, one of the few unreleased tiles: then GLO-90 stands in, with a
//! warning).

use super::{degree_tiles, PlannedRequest, Source};
use crate::cache::Cache;
use crate::cog::{parallel_map, read_window};
use crate::{http, FetchRequest, FetchedArea, GeoRaster};
use wi_site::GeoBounds;

/// The release on the AWS buckets (registry: "Copernicus DEM 2021 release";
/// tiles dated 2022-05-09).
pub const VERSION: &str = "2021 release (AWS open data copy)";

/// Copernicus DEM COG tile name, e.g.
/// `Copernicus_DSM_COG_10_N22_00_E114_00_DEM` (10 = GLO-30, 30 = GLO-90).
pub fn copernicus_tile_name(lat: i32, lon: i32, far: bool) -> String {
    let ns = if lat >= 0 { 'N' } else { 'S' };
    let ew = if lon >= 0 { 'E' } else { 'W' };
    format!("Copernicus_DSM_COG_{}_{}{:02}_00_{}{:03}_00_DEM", if far { 30 } else { 10 }, ns, lat.abs(), ew, lon.abs())
}

/// The layers of one tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Dem,
    /// Water body mask.
    Wbm,
    /// Height error mask.
    Hem,
    /// Editing mask.
    Edm,
    /// Filling mask.
    Flm,
}

pub fn tile_url(lat: i32, lon: i32, far: bool, layer: Layer) -> String {
    let bucket = if far { "copernicus-dem-90m" } else { "copernicus-dem-30m" };
    let name = copernicus_tile_name(lat, lon, far);
    let base = name.trim_end_matches("_DEM");
    match layer {
        Layer::Dem => format!("https://{bucket}.s3.amazonaws.com/{name}/{name}.tif"),
        l => {
            let suffix = match l {
                Layer::Wbm => "WBM",
                Layer::Hem => "HEM",
                Layer::Edm => "EDM",
                _ => "FLM",
            };
            format!("https://{bucket}.s3.amazonaws.com/{name}/AUXFILES/{base}_{suffix}.tif")
        }
    }
}

pub struct CopernicusDem {
    pub far: bool,
}

impl Source for CopernicusDem {
    fn id(&self) -> &'static str {
        if self.far {
            "copernicus-glo90"
        } else {
            "copernicus-glo30"
        }
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        if self.far && !req.far {
            return Vec::new();
        }
        let b = if self.far { req.far_bounds() } else { req.map_bounds() };
        let what = if self.far { "height + water mask (window only)" } else { "height + water/error/edit/fill masks (window only)" };
        degree_tiles(b)
            .into_iter()
            .map(|(lat, lon)| PlannedRequest {
                source: self.id(),
                what: format!("tile {} {what}", copernicus_tile_name(lat, lon, self.far)),
                url: tile_url(lat, lon, self.far, Layer::Dem),
                bounds: b,
            })
            .collect()
    }
}

/// One layer of one tile, through the cache; `Ok(None)` if the tile does
/// not exist.
fn read_tile(lat: i32, lon: i32, far: bool, layer: Layer, b: GeoBounds, cache: &Cache) -> anyhow::Result<Option<GeoRaster>> {
    let id = if far { "copernicus-glo90" } else { "copernicus-glo30" };
    let dem_url = tile_url(lat, lon, far, Layer::Dem);
    if cache.known_missing(id, &dem_url) {
        return Ok(None);
    }
    let url = tile_url(lat, lon, far, layer);
    match read_window(&url, id, b, cache) {
        Ok(r) => Ok(r),
        Err(e) if http::is_not_found(&e) && layer == Layer::Dem => {
            cache.mark_missing(id, &dem_url)?;
            Ok(None)
        }
        Err(e) => Err(e.context(format!("Copernicus tile {}", copernicus_tile_name(lat, lon, far)))),
    }
}

/// Read `layers` over `b` from every tile; returns one mosaic per layer and
/// the tiles that were missing.
/// One mosaic per layer, and the 1° tiles the bucket does not have.
type Layers = (Vec<GeoRaster>, Vec<(i32, i32)>);

fn read_layers(b: GeoBounds, far: bool, layers: &[(Layer, f32)], cache: &Cache) -> anyhow::Result<Layers> {
    let tiles = degree_tiles(b);
    // DEM first: it tells which tiles exist.
    let dems = parallel_map(&tiles, 4, |&(lat, lon)| read_tile(lat, lon, far, Layer::Dem, b, cache));
    let mut present = Vec::new();
    let mut missing = Vec::new();
    let mut dem_parts = Vec::new();
    for (t, r) in tiles.iter().zip(dems) {
        match r? {
            Some(d) => {
                present.push(*t);
                dem_parts.push(d);
            }
            None => missing.push(*t),
        }
    }
    // Every mask of every tile at once (the host limit keeps it polite).
    let jobs: Vec<(Layer, (i32, i32))> = layers.iter().filter(|l| l.0 != Layer::Dem).flat_map(|&(l, _)| present.iter().map(move |&t| (l, t))).collect();
    let mut masks = parallel_map(&jobs, 4, |&(layer, (lat, lon))| read_tile(lat, lon, far, layer, b, cache)).into_iter();
    let mut out = Vec::new();
    for &(layer, fill) in layers {
        let parts: Vec<GeoRaster> =
            if layer == Layer::Dem { dem_parts.clone() } else { masks.by_ref().take(present.len()).filter_map(|r| r.transpose()).collect::<anyhow::Result<_>>()? };
        let nodata = parts.first().and_then(|p| p.nodata);
        let m = if parts.is_empty() { blank(b, far, fill) } else { GeoRaster::mosaic(&parts, b, fill, nodata) };
        out.push(m);
    }
    Ok((out, missing))
}

/// A constant raster over `b` at the product's spacing (all-sea areas).
fn blank(b: GeoBounds, far: bool, v: f32) -> GeoRaster {
    let d = if far { 3.0 / 3600.0 } else { 1.0 / 3600.0 };
    let width = ((b.east - b.west) / d).ceil() as u32 + 1;
    let height = ((b.north - b.south) / d).ceil() as u32 + 1;
    GeoRaster { north_lat: b.north, west_lon: b.west, dlat: d, dlon: d, width, height, data: vec![v; (width * height) as usize], nodata: None }
}

/// GLO-30 heights and masks for the map plus margin.
pub fn fetch_map(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let b = req.map_bounds();
    let layers = [(Layer::Dem, 0.0), (Layer::Wbm, 1.0), (Layer::Hem, 0.0), (Layer::Edm, 1.0), (Layer::Flm, 1.0)];
    let (mut l, missing) = read_layers(b, false, &layers, cache)?;
    if !missing.is_empty() {
        // Unreleased GLO-30 tiles exist in GLO-90: use it there.
        let mut from90 = Vec::new();
        for &(lat, lon) in &missing {
            if let Some(d) = read_tile(lat, lon, true, Layer::Dem, b, cache)? {
                let w = read_tile(lat, lon, true, Layer::Wbm, b, cache)?.unwrap_or_default();
                from90.push((d, w));
            }
        }
        if !from90.is_empty() {
            out.warnings.push(format!("GLO-30 tiles {missing:?} are missing; GLO-90 used where it has land"));
            let mut dems = vec![l[0].clone()];
            let mut wbms = vec![l[1].clone()];
            // GLO-90 first so it wins inside its own tiles; GLO-30 elsewhere.
            dems.splice(0..0, from90.iter().map(|p| p.0.clone()));
            wbms.splice(0..0, from90.iter().map(|p| p.1.clone()));
            l[0] = GeoRaster::mosaic(&dems, b, 0.0, l[0].nodata);
            l[1] = GeoRaster::mosaic(&wbms, b, 1.0, l[1].nodata);
        }
    }
    let mut it = l.into_iter();
    out.dem = it.next().unwrap_or_default();
    out.dem_water_mask = it.next().unwrap_or_default();
    out.dem_error = it.next().unwrap_or_default();
    out.dem_edit = it.next().unwrap_or_default();
    out.dem_fill = it.next().unwrap_or_default();
    Ok(())
}

/// GLO-90 heights and water mask for the far land.
pub fn fetch_far(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let b = req.far_bounds();
    let (l, _) = read_layers(b, true, &[(Layer::Dem, 0.0), (Layer::Wbm, 1.0)], cache)?;
    let mut it = l.into_iter();
    out.far_dem = it.next().unwrap_or_default();
    out.far_water_mask = it.next().unwrap_or_default();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_names() {
        assert_eq!(copernicus_tile_name(22, 114, false), "Copernicus_DSM_COG_10_N22_00_E114_00_DEM");
        assert_eq!(copernicus_tile_name(-42, -73, true), "Copernicus_DSM_COG_30_S42_00_W073_00_DEM");
        assert_eq!(
            tile_url(22, 114, false, Layer::Wbm),
            "https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N22_00_E114_00_DEM/AUXFILES/Copernicus_DSM_COG_10_N22_00_E114_00_WBM.tif"
        );
    }
}
