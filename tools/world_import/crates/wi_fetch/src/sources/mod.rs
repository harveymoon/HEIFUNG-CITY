//! The data sources. All allow commercial use (see `CREDITS.md`); never add
//! WorldClim, FABDEM or the free Open-Meteo API.
//!
//! | Source | How it is read |
//! |---|---|
//! | Copernicus GLO-30 / GLO-90 + masks | AWS open-data COGs, range reads of the area's tiles |
//! | ESA WorldCover v200 | AWS open-data COGs (3° tiles), range reads |
//! | GEBCO | the community COG mirror on Source Cooperative, range reads (never the whole 3 GB grid) |
//! | HydroRIVERS v1.0 | the continent shapefile zip, once, then scanned per area |
//! | JRC Global Surface Water v1.5 | the 10° occurrence COGs, range reads of the area's blocks |
//! | Koppen-Geiger (Beck 2023) | the figshare zip: directory + the 1991-2020 1 km member only |
//! | TerraClimate v1.1 | OPeNDAP point query (5x5 cells x 360 months) per variable |

pub mod copernicus;
pub mod gebco;
pub mod hydrorivers;
pub mod jrc_gsw;
pub mod koppen;
pub mod osm;
pub mod terraclimate;
pub mod worldcover;

use crate::FetchRequest;
use wi_site::{Credit, GeoBounds};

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
        Box::new(copernicus::CopernicusDem { far: false }),
        Box::new(copernicus::CopernicusDem { far: true }),
        Box::new(worldcover::WorldCover),
        Box::new(gebco::Gebco),
        Box::new(jrc_gsw::JrcSurfaceWater),
        Box::new(hydrorivers::HydroRivers),
        Box::new(osm::OsmWaterways),
        Box::new(koppen::Koppen),
        Box::new(terraclimate::TerraClimate),
    ]
}

/// The credits with the versions this fetcher really reads.
pub fn credits() -> Vec<Credit> {
    let mut v = wi_site::credits::standard();
    let mut osm = wi_site::credits::osm_waterways();
    osm.version = osm::VERSION.into();
    v.push(osm);
    for c in &mut v {
        match c.id.as_str() {
            "copernicus-glo30" | "copernicus-glo90" => c.version = copernicus::VERSION.into(),
            "esa-worldcover" => c.version = worldcover::VERSION.into(),
            "gebco" => {
                c.version = gebco::VERSION.into();
                c.line = gebco::CREDIT_LINE.into();
            }
            "hydrorivers" => c.version = hydrorivers::VERSION.into(),
            "jrc-gsw" => c.version = jrc_gsw::VERSION.into(),
            "koppen-beck2023" => c.version = koppen::VERSION.into(),
            "terraclimate" => {
                c.version = terraclimate::VERSION.into();
                c.licence = terraclimate::LICENCE.into();
                c.line = terraclimate::CREDIT_LINE.into();
            }
            _ => {}
        }
    }
    v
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

/// A box grown by `deg` on every side.
pub fn grow(b: GeoBounds, deg: f64) -> GeoBounds {
    GeoBounds { south: b.south - deg, west: b.west - deg, north: b.north + deg, east: b.east + deg }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_box() {
        let b = GeoBounds { south: 21.9, west: 113.95, north: 22.05, east: 114.3 };
        assert_eq!(degree_tiles(b), vec![(21, 113), (21, 114), (22, 113), (22, 114)]);
    }

    #[test]
    fn every_source_is_credited() {
        let cs = credits();
        for s in all() {
            assert!(cs.iter().any(|c| c.id == s.id()), "{}", s.id());
        }
    }
}
