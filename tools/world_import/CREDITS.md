# Data credits

The world import uses only sources whose licence allows commercial use. The
same lines live in code (`crates/wi_site/src/credits.rs`), travel inside every
site file, and are shown in the app; keep the three in step. Versions here are
defaults; each site records the version actually read.

| Id | Source | Version | Licence | Credit line (show verbatim) |
|---|---|---|---|---|
| `copernicus-glo30` | Copernicus DEM GLO-30 | 2021 release (AWS open data copy) | Copernicus DEM licence: free, commercial use allowed | Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. |
| `copernicus-glo90` | Copernicus DEM GLO-90 | 2021 release (AWS open data copy) | Same | Produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. |
| `esa-worldcover` | ESA WorldCover 10 m | v200 (2021) | CC BY 4.0 | © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium. |
| `gebco` | GEBCO Grid | GEBCO_2026 | Public domain; cite, no implied endorsement | GEBCO Compilation Group (2026) GEBCO 2026 Grid. Sea-floor heights from GEBCO; GEBCO does not endorse this product. |
| `hydrorivers` | HydroRIVERS | v1.0 | HydroSHEDS licence: free incl. commercial (v2: CC BY 4.0) | River network: © HydroSHEDS (Lehner, B., Grill, G. 2013: Global river hydrography and network routing. Hydrological Processes 27(15)). |
| `koppen-beck2023` | Köppen-Geiger 1991-2020, 1 km (Beck et al. 2023) | V2 (2023) | CC BY 4.0 | Climate class: Beck, H.E. et al. (2023) High-resolution (1 km) Köppen-Geiger maps for 1901-2099 based on constrained CMIP6 projections. Scientific Data 10, 724. |
| `terraclimate` | TerraClimate monthly data, 1991-2020 means | v1.1 | CC BY 4.0 | Climate normals: TerraClimate v1.1 (Abatzoglou, J.T. et al. 2018, Scientific Data 5, 170191; Abatzoglou et al. 2026, TerraClimate v1.1). |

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

## Confirmed by lane wi-fetch (2026-11-30)

- **Copernicus DEM**: the AWS buckets `copernicus-dem-30m` / `-90m` hold the
  "Copernicus DEM 2021 release" (AWS registry page; tiles dated 2022-05-09).
  A few GLO-30 tiles are not public; the fetcher uses GLO-90 there. Each
  tile's `INFO/eula_F.pdf` is the licence.
- **GEBCO**: GEBCO_2026, read from the Cloud-Optimized GeoTIFF mirror on
  Source Cooperative (`https://data.source.coop/ausantarctic/gebco/GEBCO_2026.tif`,
  published by the Australian Antarctic Division) by range requests: only
  the area's tiles, never the 3 GB grid. Citation as GEBCO asks:
  "GEBCO Compilation Group (2026) GEBCO 2026 Grid". The DOI of each release
  is on gebco.net (2024: doi:10.5285/1c44ce99-0a0d-5f4f-e063-7086abc0ea0f);
  add the 2026 DOI when shipping.
- **HydroRIVERS**: v1.0 shapefiles (`HydroRIVERS_v10_<region>_shp.zip` from
  data.hydrosheds.org). Licence: "freely available for scientific,
  educational and commercial use" under the HydroSHEDS licence agreement
  (credit "© HydroSHEDS" + the Lehner & Grill 2013 citation).
- **Köppen-Geiger**: figshare article 21789074, version 2, licence CC BY 4.0
  (from the figshare API); member `1991_2020/koppen_geiger_0p00833333.tif`.
- **TerraClimate**: the THREDDS files are now **v1.1** and say **CC BY 4.0**
  (not CC0 as the plan had it); commercial use is fine with the credit line.
  v1.1 is built on CHELSA 2.1 climatologies; TerraClimate's own licence is
  what applies to its files. The ready-made 1991-2020 "climatology" files on
  the server held January only on 2026-11-30, so the fetcher averages the
  monthly data itself.
