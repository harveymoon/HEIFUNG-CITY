//! The data sources. All allow commercial use (see `CREDITS.md`); never add
//! WorldClim, FABDEM or the free Open-Meteo API.

use crate::FetchRequest;
use wi_site::GeoBounds;

/// One thing a fetch would download.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedRequest {
    /// Credit id of the source.
    pub source: &'static str,
    pub what: String,
    pub url: String,
    pub bounds: GeoBounds,
}

/// A data source.
pub trait Source {
    /// Credit id, as in `wi_site::credits`.
    fn id(&self) -> &'static str;
    /// What fetching this area would request.
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest>;
}

pub fn all() -> Vec<Box<dyn Source>> {
    vec![
        Box::new(CopernicusDem { far: false }),
        Box::new(CopernicusDem { far: true }),
        Box::new(WorldCover),
        Box::new(Gebco),
        Box::new(HydroRivers),
        Box::new(Koppen),
        Box::new(TerraClimate),
    ]
}

/// The 1x1 degree tiles (south-west corners, integer degrees) covering a box.
pub fn degree_tiles(b: GeoBounds) -> Vec<(i32, i32)> {
    let mut t = Vec::new();
    for lat in b.south.floor() as i32..=(b.north - 1e-9).floor() as i32 {
        for lon in b.west.floor() as i32..=(b.east - 1e-9).floor() as i32 {
            let lon = (lon + 540).rem_euclid(360) - 180;
            t.push((lat, lon));
        }
    }
    t
}

/// Copernicus DEM COG tile name on the AWS open-data bucket, e.g.
/// `Copernicus_DSM_COG_10_N22_00_E114_00_DEM` (10 = GLO-30, 30 = GLO-90).
pub fn copernicus_tile_name(lat: i32, lon: i32, far: bool) -> String {
    let ns = if lat >= 0 { 'N' } else { 'S' };
    let ew = if lon >= 0 { 'E' } else { 'W' };
    format!("Copernicus_DSM_COG_{}_{}{:02}_00_{}{:03}_00_DEM", if far { 30 } else { 10 }, ns, lat.abs(), ew, lon.abs())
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
        let bucket = if self.far { "copernicus-dem-90m" } else { "copernicus-dem-30m" };
        degree_tiles(b)
            .into_iter()
            .map(|(lat, lon)| {
                let name = copernicus_tile_name(lat, lon, self.far);
                PlannedRequest {
                    source: self.id(),
                    what: format!("height tile {name} (window only)"),
                    url: format!("https://{bucket}.s3.amazonaws.com/{name}/{name}.tif"),
                    bounds: b,
                }
            })
            .collect()
    }
}

macro_rules! planned_stub {
    ($t:ident, $id:literal, $what:literal, $url:literal, $far:expr) => {
        pub struct $t;
        impl Source for $t {
            fn id(&self) -> &'static str {
                $id
            }
            fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
                let b = if $far { req.far_bounds() } else { req.map_bounds() };
                vec![PlannedRequest { source: $id, what: $what.into(), url: $url.into(), bounds: b }]
            }
        }
    };
}

planned_stub!(WorldCover, "esa-worldcover", "land cover v200 3x3 degree COG tiles (window only)", "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/", false);
planned_stub!(Gebco, "gebco", "sea floor, area subset only (never the global grid)", "https://www.gebco.net/ (subset service: lane wi-fetch picks)", true);
planned_stub!(HydroRivers, "hydrorivers", "river lines, continent file once, then cached", "https://www.hydrosheds.org/products/hydrorivers", true);
planned_stub!(Koppen, "koppen-beck2023", "Koppen 1991-2020 1 km map, once, then cached", "https://www.gloh2o.org/koppen/", false);
planned_stub!(TerraClimate, "terraclimate", "monthly normals at the centre (point/window)", "https://www.climatologylab.org/terraclimate.html", false);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_names() {
        assert_eq!(copernicus_tile_name(22, 114, false), "Copernicus_DSM_COG_10_N22_00_E114_00_DEM");
        assert_eq!(copernicus_tile_name(-42, -73, true), "Copernicus_DSM_COG_30_S42_00_W073_00_DEM");
    }

    #[test]
    fn tiles_cover_box() {
        let b = GeoBounds { south: 21.9, west: 113.95, north: 22.05, east: 114.3 };
        assert_eq!(degree_tiles(b), vec![(21, 113), (21, 114), (22, 113), (22, 114)]);
    }

    #[test]
    fn every_source_is_credited() {
        for s in all() {
            assert!(wi_site::credits::standard_by_id(s.id()).is_some(), "{}", s.id());
        }
    }
}
