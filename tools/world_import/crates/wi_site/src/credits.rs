//! Credit lines and source versions. Every site carries the credits of the
//! sources it used; the app and the game show `line` verbatim. Keep this in
//! step with `tools/world_import/CREDITS.md`.
//!
//! Only sources whose licence allows commercial use are listed. Never add
//! WorldClim, FABDEM or the free Open-Meteo API (non-commercial).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    /// Stable id the rest of the file refers to, e.g. "copernicus-glo30".
    pub id: String,
    pub name: String,
    /// Exact product version / release actually read (set by the fetcher).
    pub version: String,
    pub licence: String,
    /// The attribution text to show, verbatim.
    pub line: String,
    pub url: String,
}

fn c(id: &str, name: &str, version: &str, licence: &str, line: &str, url: &str) -> Credit {
    Credit { id: id.into(), name: name.into(), version: version.into(), licence: licence.into(), line: line.into(), url: url.into() }
}

/// The sources the plan approves, with their default versions. A fetcher
/// overwrites `version` with what it really read and drops unused ones.
pub fn standard() -> Vec<Credit> {
    vec![
        c(
            "copernicus-glo30",
            "Copernicus DEM GLO-30",
            "2021 release (AWS open data copy)",
            "Copernicus DEM licence (free, commercial use allowed)",
            "Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved.",
            "https://registry.opendata.aws/copernicus-dem/",
        ),
        c(
            "copernicus-glo90",
            "Copernicus DEM GLO-90",
            "2021 release (AWS open data copy)",
            "Copernicus DEM licence (free, commercial use allowed)",
            "Produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved.",
            "https://registry.opendata.aws/copernicus-dem/",
        ),
        c(
            "esa-worldcover",
            "ESA WorldCover 10 m",
            "v200 (2021)",
            "CC BY 4.0",
            "© ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium.",
            "https://esa-worldcover.org/",
        ),
        c(
            "gebco",
            "GEBCO Grid",
            "GEBCO_2026",
            "Public domain (GEBCO terms: cite, no implied endorsement)",
            "GEBCO Bathymetric Compilation Group 2026 (2026) The GEBCO_2026 Grid - a continuous terrain model for oceans and land at 15 arc-second intervals. doi:10.5285/4f68d5c7-45eb-f999-e063-7086abc036fa. Sea-floor heights from GEBCO; GEBCO does not endorse this product.",
            "https://www.gebco.net/data_and_products/gridded_bathymetry_data/",
        ),
        c(
            "hydrorivers",
            "HydroRIVERS",
            "v1.0",
            "HydroSHEDS licence (free incl. commercial use)",
            "River flow from outside the area: © HydroSHEDS (Lehner, B., Grill, G. 2013: Global river hydrography and network routing. Hydrological Processes 27(15)).",
            "https://www.hydrosheds.org/products/hydrorivers",
        ),
        c(
            "jrc-gsw",
            "JRC Global Surface Water (occurrence)",
            "v1.5 (1984-2024), occurrence",
            "Copernicus Programme: free of charge, without restriction of use",
            "Surface water: Source: EC JRC/Google (Pekel, J.-F., Cottam, A., Gorelick, N., Belward, A.S. 2016: High-resolution mapping of global surface water and its long-term changes. Nature 540, 418-422).",
            "https://global-surface-water.appspot.com/download",
        ),
        c(
            "koppen-beck2023",
            "Köppen-Geiger climate classification 1991-2020, 1 km",
            "V2 (2023)",
            "CC BY 4.0",
            "Climate class: Beck, H.E. et al. (2023) High-resolution (1 km) Köppen-Geiger maps for 1901-2099 based on constrained CMIP6 projections. Scientific Data 10, 724.",
            "https://www.gloh2o.org/koppen/",
        ),
        c(
            "terraclimate",
            "TerraClimate monthly data, 1991-2020 means",
            "v1.1, 1991-2020 mean of monthly data",
            "CC BY 4.0",
            "Climate normals: TerraClimate v1.1 (Abatzoglou, J.T. et al. 2018, Scientific Data 5, 170191; Abatzoglou et al. 2026, TerraClimate v1.1).",
            "https://www.climatologylab.org/terraclimate.html",
        ),
    ]
}

/// OpenStreetMap, for sites whose rivers were traced with its waterways
/// as a guide (which valley, which channel; the lines themselves are not
/// in the site). Not part of [`standard`]: a site carries it only when the
/// guide was used.
pub fn osm_waterways() -> Credit {
    c(
        OSM_WATERWAYS_ID,
        "OpenStreetMap waterways (guide for the traced rivers)",
        "live database, read through the Overpass API when the area was first fetched",
        "Open Database License (ODbL) 1.0",
        "River courses guided by OpenStreetMap: © OpenStreetMap contributors (openstreetmap.org/copyright).",
        "https://www.openstreetmap.org/copyright",
    )
}

/// Id of [`osm_waterways`].
pub const OSM_WATERWAYS_ID: &str = "osm-waterways";

/// The credit with this id from [`standard`] or [`osm_waterways`].
pub fn standard_by_id(id: &str) -> Option<Credit> {
    standard().into_iter().chain([osm_waterways()]).find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `CREDITS.md` and this file say the same: every source has a row with
    /// its id, its version and its credit line, word for word.
    #[test]
    fn in_step_with_credits_md() {
        let md = include_str!("../../../CREDITS.md");
        for c in standard().into_iter().chain([osm_waterways()]) {
            let row = md.lines().find(|l| l.starts_with(&format!("| `{}` |", c.id))).unwrap_or_else(|| panic!("CREDITS.md has no row for {}", c.id));
            assert!(row.contains(&c.line), "CREDITS.md: the credit line of {} differs from credits.rs", c.id);
            assert!(row.contains(&format!("| {} |", c.version)), "CREDITS.md: the version of {} differs from credits.rs ({})", c.id, c.version);
        }
    }
}
