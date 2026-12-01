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
            "2023_1",
            "Copernicus DEM licence (free, commercial use allowed)",
            "Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved.",
            "https://registry.opendata.aws/copernicus-dem/",
        ),
        c(
            "copernicus-glo90",
            "Copernicus DEM GLO-90",
            "2023_1",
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
            "GEBCO_2024",
            "Public domain (GEBCO terms: cite, no implied endorsement)",
            "GEBCO Compilation Group (2024) GEBCO 2024 Grid. Sea-floor heights from GEBCO; GEBCO does not endorse this product.",
            "https://www.gebco.net/data_and_products/gridded_bathymetry_data/",
        ),
        c(
            "hydrorivers",
            "HydroRIVERS",
            "v1.0",
            "HydroSHEDS licence (free incl. commercial use; v2: CC BY 4.0)",
            "River network: © HydroSHEDS (Lehner, B., Grill, G. 2013: Global river hydrography and network routing. Hydrological Processes 27(15)).",
            "https://www.hydrosheds.org/products/hydrorivers",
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
            "v1.1",
            "CC BY 4.0",
            "Climate normals: TerraClimate v1.1 (Abatzoglou, J.T. et al. 2018, Scientific Data 5, 170191; Abatzoglou et al. 2026, TerraClimate v1.1).",
            "https://www.climatologylab.org/terraclimate.html",
        ),
    ]
}

/// The credit with this id from [`standard`].
pub fn standard_by_id(id: &str) -> Option<Credit> {
    standard().into_iter().find(|c| c.id == id)
}
