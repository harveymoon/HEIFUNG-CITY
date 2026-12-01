# Data credits

The world import uses only sources whose licence allows commercial use. The
same lines live in code (`crates/wi_site/src/credits.rs`), travel inside every
site file, and are shown in the app; keep the three in step. Versions here are
defaults; each site records the version actually read.

| Id | Source | Version | Licence | Credit line (show verbatim) |
|---|---|---|---|---|
| `copernicus-glo30` | Copernicus DEM GLO-30 | 2023_1 | Copernicus DEM licence: free, commercial use allowed | Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. |
| `copernicus-glo90` | Copernicus DEM GLO-90 | 2023_1 | Same | Produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. |
| `esa-worldcover` | ESA WorldCover 10 m | v200 (2021) | CC BY 4.0 | © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium. |
| `gebco` | GEBCO Grid | GEBCO_2024 | Public domain; cite, no implied endorsement | GEBCO Compilation Group (2024) GEBCO 2024 Grid. Sea-floor heights from GEBCO; GEBCO does not endorse this product. |
| `hydrorivers` | HydroRIVERS | v1.0 | HydroSHEDS licence: free incl. commercial (v2: CC BY 4.0) | River network: © HydroSHEDS (Lehner, B., Grill, G. 2013: Global river hydrography and network routing. Hydrological Processes 27(15)). |
| `koppen-beck2023` | Köppen-Geiger 1991-2020, 1 km (Beck et al. 2023) | V2 (2023) | CC BY 4.0 | Climate class: Beck, H.E. et al. (2023) High-resolution (1 km) Köppen-Geiger maps for 1901-2099 based on constrained CMIP6 projections. Scientific Data 10, 724. |
| `terraclimate` | TerraClimate monthly normals | 1991-2020 | CC0 | Climate normals: TerraClimate (Abatzoglou, J.T. et al. 2018, Scientific Data 5, 170191). |

If sites are shipped ready-made, the game's licence must also carry the
Copernicus liability sentence (see the plan).

The app's map background, when it uses OpenStreetMap tiles, shows
"© OpenStreetMap contributors" on the map and follows the OSM tile usage policy
(low volume, cached tiles, generic User-Agent).

## Not allowed

- **WorldClim**: non-commercial.
- **FABDEM**: non-commercial.
- **Open-Meteo free API**: non-commercial.
- **Public Overpass servers** inside a shipped game: their usage policy forbids it.
- JRC Global Surface Water and CHELSA only after their licences are confirmed.

## To confirm (lane wi-fetch)

- The exact GEBCO release read and its citation/DOI.
- The HydroRIVERS version downloaded (v1 licence vs v2 CC BY 4.0).
- The exact Copernicus DEM release on the AWS bucket.
