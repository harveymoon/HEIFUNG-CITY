# Data credits

The world import uses only sources whose licence allows commercial use. The
same lines live in code (`crates/wi_site/src/credits.rs`), travel inside every
site file, and are shown in the app; keep the three in step (the test
`credits::tests::in_step_with_credits_md` fails when a row here and the code
differ). Versions here are
defaults; each site records the version actually read.

| Id | Source | Version | Licence | Credit line (show verbatim) |
|---|---|---|---|---|
| `copernicus-glo30` | Copernicus DEM GLO-30 | 2021 release (AWS open data copy) | Copernicus DEM licence: free, commercial use allowed | Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. |
| `copernicus-glo90` | Copernicus DEM GLO-90 | 2021 release (AWS open data copy) | Same | Produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. |
| `esa-worldcover` | ESA WorldCover 10 m | v200 (2021) | CC BY 4.0 | © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium. |
| `gebco` | GEBCO Grid | GEBCO_2026 | Public domain; cite, no implied endorsement | GEBCO Bathymetric Compilation Group 2026 (2026) The GEBCO_2026 Grid - a continuous terrain model for oceans and land at 15 arc-second intervals. doi:10.5285/4f68d5c7-45eb-f999-e063-7086abc036fa. Sea-floor heights from GEBCO; GEBCO does not endorse this product. |
| `hydrorivers` | HydroRIVERS | v1.0 | HydroSHEDS licence: free incl. commercial use | River flow from outside the area: © HydroSHEDS (Lehner, B., Grill, G. 2013: Global river hydrography and network routing. Hydrological Processes 27(15)). |
| `jrc-gsw` | JRC Global Surface Water (occurrence) | v1.5 (1984-2024), occurrence | Copernicus Programme: "free of charge, without restriction of use" | Surface water: Source: EC JRC/Google (Pekel, J.-F., Cottam, A., Gorelick, N., Belward, A.S. 2016: High-resolution mapping of global surface water and its long-term changes. Nature 540, 418-422). |
| `koppen-beck2023` | Köppen-Geiger 1991-2020, 1 km (Beck et al. 2023) | V2 (2023) | CC BY 4.0 | Climate class: Beck, H.E. et al. (2023) High-resolution (1 km) Köppen-Geiger maps for 1901-2099 based on constrained CMIP6 projections. Scientific Data 10, 724. |
| `terraclimate` | TerraClimate monthly data, 1991-2020 means | v1.1, 1991-2020 mean of monthly data | CC BY 4.0 | Climate normals: TerraClimate v1.1 (Abatzoglou, J.T. et al. 2018, Scientific Data 5, 170191; Abatzoglou et al. 2026, TerraClimate v1.1). |
| `osm-waterways` | OpenStreetMap waterways (guide for the traced rivers; only on sites made with the guide) | live database, read through the Overpass API when the area was first fetched | Open Database License (ODbL) 1.0 | River courses guided by OpenStreetMap: © OpenStreetMap contributors (openstreetmap.org/copyright). |

If sites are shipped ready-made, the game's licence must also carry the
Copernicus liability sentence (see the plan).

The app's map background, when it uses OpenStreetMap tiles, shows
"© OpenStreetMap contributors" on the map and follows the OSM tile usage policy
(low volume, cached tiles, and the tool's one User-Agent `heifung-world-import/0.1`, which
names the tool and its version and nothing else; README "Data, cache and privacy" says the same).

### The picker's map cannot ship in the game as it is

The picker draws tiles from `tile.openstreetmap.org`. That is fine for this
developer tool, not for a shipped game: the OSM tile usage policy
(operations.osmfoundation.org/policies/tiles, read 2026-12-01) gives no
guarantee of service ("best-effort", access "may be withdrawn at any point"),
forbids fetching tiles that are not being looked at and any offline use, and
asks heavy users to go elsewhere. Before the picker moves into the game (plan
round R3a) it needs another background. Candidates, for Harvey to decide
(none is used yet):

| Candidate | Licence / terms (read on the source's page) | Fit |
|---|---|---|
| **Natural Earth** raster + vector, shipped with the game | Public domain; "personal, educational, and commercial purposes"; credit not required (naturalearthdata.com/about/terms-of-use, read 2026-12-01) | Best fit for the plan's "world map that ships with the game": no network, no terms. Coarse (1:10m), enough to pick a spot. |
| Our own coarse relief from **Copernicus GLO-90 + GEBCO**, baked once | The licences in the table above (already credited) | Same data as the sites; a few tens of MB; no new credit. |
| **NASA** Blue Marble / GIBS imagery | NASA Earth science data: "Creative Commons Zero (CC0)" unless marked; acknowledge NASA, no implied endorsement (earthdata.nasa.gov data use guidance, read 2026-12-01). GIBS-specific terms not read yet. | A satellite look; read the GIBS page before using its live tiles. |
| Self-hosted OSM-based tiles (for example a Protomaps PMTiles extract) | The data is OSM: ODbL, "© OpenStreetMap contributors" | Allowed, but brings ODbL data into what we ship: the plan keeps OSM to an optional overlay. |
| A paid tile service (MapTiler, Stadia Maps, Mapbox and others) | Each has its own commercial terms and prices; not read | Only if a street-level background is wanted online. |

## Not allowed

- **WorldClim**: non-commercial.
- **FABDEM**: non-commercial.
- **Open-Meteo free API**: non-commercial.
- **Public Overpass servers** inside a shipped game: their usage policy forbids it.
- CHELSA only after its licence is confirmed.
- **MERIT Hydro** as it stands: see the river study below (non-commercial, or ODbL share-alike).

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
  is on gebco.net (2026: doi:10.5285/4f68d5c7-45eb-f999-e063-7086abc036fa, read
  on gebco.net 2026-12-01 and now part of the credit line; 2024 was
  doi:10.5285/1c44ce99-0a0d-5f4f-e063-7086abc0ea0f).
- **HydroRIVERS**: v1.0 shapefiles (`HydroRIVERS_v10_<region>_shp.zip` from
  data.hydrosheds.org). Licence: "freely available for scientific,
  educational and commercial use" under the HydroSHEDS licence agreement
  (credit "© HydroSHEDS" + the Lehner & Grill 2013 citation).
- **Köppen-Geiger**: figshare article 21789074, version 2, licence CC BY 4.0
  (from the figshare API); member `1991_2020/koppen_geiger_0p00833333.tif`.
- **TerraClimate** (read over https since lane wi-rivers; the same server
  answers on the standard port): the THREDDS files are now **v1.1** and say **CC BY 4.0**
  (not CC0 as the plan had it); commercial use is fine with the credit line.
  v1.1 is built on CHELSA 2.1 climatologies; TerraClimate's own licence is
  what applies to its files. The ready-made 1991-2020 "climatology" files on
  the server held January only on 2026-11-30, so the fetcher averages the
  monthly data itself.

## River data: what was studied (lane wi-rivers, 2026-11-30 / 12-01)

Question (Harvey): "isn't there some data you can use to get the rivers right?" Each licence
below was read on the source's own page on the dates given, except where it says otherwise.
Access is always range requests on the area's tiles, never a global file.

| Source | What it gives | Licence (source page) | Credit | Access | Verdict |
|---|---|---|---|---|---|
| **Flow routing on Copernicus GLO-30 / GLO-90** (our own computation) | Where water runs: every river in its own valley, downhill to the sea or a lake, anywhere on Earth | The Copernicus DEM licence already in the table | The Copernicus lines already shown | Data already fetched (the 30 m map and the 90 m far land give 500-1600 km² of catchment) | **Used: the river courses.** Priority-Flood filling (Barnes, Lehman & Mulla 2014), D8 directions, flow = catchment x runoff from the site's climate. |
| **JRC Global Surface Water** v1.5, occurrence 1984-2024, 30 m | How often each cell was water in 40 years of Landsat: permanent water, seasonal water, never water | "All data here is produced under the Copernicus Programme and is provided free of charge, without restriction of use." (global-surface-water.appspot.com/download, read 2026-11-30 and 12-01) | "Source: EC JRC/Google" + Pekel et al. 2016 | 10° COGs on the JRC object store (`s3.waw4-1.cloudferro.com/swift/v1/global-surface-water`), range reads: a few hundred kB per map | **Used** (`jrc-gsw`): the seasonal flag, channels seen part of the time, and to throw out land-cover "water" that was never water (cloud shadow on mountains). |
| **ESA WorldCover** water class, 10 m | The shape and width of water wider than a cell or two (one year, 2021) | CC BY 4.0 (already in the table) | Already shown | Already fetched | **Used:** the channel a traced river is centred on and takes its width from. |
| **Copernicus DEM water body mask** (ocean / lake / river), 30 m and 90 m | Sea, lakes, wide rivers as the DEM's editors drew them | Copernicus DEM licence (already in the table) | Already shown | Already fetched with the heights | **Used:** sea and lakes, and burned into the routing surface with the other observed water. |
| **HydroRIVERS** v1.0 (HydroSHEDS v1, 15 arc-seconds) | Modelled river lines with catchment and mean flow | "freely available for scientific, educational and commercial use" (hydrosheds.org/products/hydrorivers, read 2026-12-01) | "© HydroSHEDS" + Lehner & Grill 2013 | Continent zip once (22-108 MB), scanned per area | **Kept for one thing only:** the catchment and flow of rivers that enter the fetched area from outside. Its lines are no longer drawn (they sit on a ~450 m grid). No cover on Hawaii and other islands: there the flow is what falls inside the fetched area. |
| **HydroSHEDS v2** (TanDEM-X based, ~30 m) | The same products on a far better DEM | The page says data for the Americas is available and "Release of the data under a free license will begin in 2026"; the licence is not named (hydrosheds.org/hydrosheds-v2, read 2026-12-01) | not known | not known | **Not used. For Harvey to decide later:** look again when the global release and its licence are out; it could replace our own routing or check it. |
| **MERIT Hydro** (90 m flow directions, widths) | Hydrography on an error-removed DEM | Dual: "CC BY-NC 4.0" **or** "ODbL 1.0" (global-hydrodynamics.github.io/MERIT_Hydro, read 2026-12-01); download needs a registration form and a password | Yamazaki et al. 2019 | Password-protected download, 5° tiles | **Not used.** NC is out; ODbL would make the river data in every site file share-alike (the plan allows ODbL only as a separate optional overlay); and a password download cannot run inside a tool or the game. Listed for Harvey. |
| **GRWL** (Global River Widths from Landsat) v01.01 | Measured centre lines and widths of rivers 30 m and wider | CC BY 4.0 (zenodo.org/records/1297434, read 2026-12-01) | Allen & Pavelsky 2018, Science | Zenodo zips: mask 394 MB, vectors 3.1 GB (over the 1 GB rule; no range access by area) | **Not used:** allowed, but the files cannot be read by area, and WorldCover + JRC already give the channel of every river that wide. A candidate if we mirror the data ourselves. |
| **SWORD** (SWOT River Database) v17b | Reaches and nodes with widths for rivers 30 m and wider | CC BY 4.0 (zenodo.org/records/15299138, read 2026-12-01; a newer version exists) | Altenau et al. 2021 | Zenodo zips of about 2 GB each | **Not used:** same reasons as GRWL (it is built on GRWL and MERIT Hydro). |
| **USGS NHDPlus HR / 3DHP** (United States only) | Surveyed stream lines at 1:24,000 or better, flow, names | Public domain, read on usgs.gov 2026-12-01: "USGS-authored or produced data and information are considered to be in the U.S. Public Domain" (usgs.gov/information-policies-and-instructions/copyrights-and-credits); for The National Map, which serves NHD, NHDPlus HR and 3DHP: "Map services and data downloaded from The National Map are free and in the public domain. There are no restrictions" (usgs.gov/faqs/what-are-terms-uselicensing-map-services-and-data-national-map). The 3DHP access page itself (usgs.gov/3d-hydrography-program/access-3dhp-data-products) names no licence. Exceptions on the first page: third-party pictures on the site, and the USGS logo is a trademark | Asked for, not required: "Map services and data available from U.S. Geological Survey, National Geospatial Program." | 3DHP web services (area queries); NHDPlus HR by basin (HU4/HU8) | **Clearly allowed (commercial use included); not used yet.** United States only; it would need a reader for the 3DHP feature service. NHD was retired in 2023; 3DHP replaces it. For a later lane if US sites need better small streams than OpenStreetMap gives. |
| **OpenStreetMap** waterways | Hand-drawn rivers, streams, canals, drains | ODbL 1.0: "If you alter or build upon our data, you may distribute the result only under the same license" (openstreetmap.org/copyright, read 2026-12-01) | "© OpenStreetMap contributors" | One Overpass API request for the map's box plus 2 km (a few hundred kB), cached; only the box is sent | **Used as a guide since 2026-12-01 (Harvey's decision), default on, can be turned off per place.** See "OpenStreetMap as a guide" below. |

What this adds up to: the courses come from the heights, the shape and width of everything
wider than about 20 m from what satellites saw, and one new credit line (JRC) with no new
terms. What is still missing is real ground under forest: the heights are a surface model, so
small streams under trees are traced on the tree tops minus an estimate.

## OpenStreetMap as a guide (lane wi-tools, 2026-12-01)

The position, kept exactly:

- Licence: Open Database License (ODbL) 1.0. Credit: "© OpenStreetMap contributors".
- OpenStreetMap only **guides** the tool's own computed rivers: which valley, which channel
  through flat ground and through towns, where a river is wide, and which mapped channels are
  drains or canals and not rivers. The rivers in a site are always traced by the tool on the
  heights and the water seen from space.
- The raw lines and their geometry are **not stored in the site file**. They exist in memory
  during a conversion and in the local download cache (`worlddata/osm-waterways/`), nowhere
  else. Names and all tags except the waterway class, `intermittent` and `tunnel` are dropped
  when the answer is read.
- Every site records in its notes whether OpenStreetMap was used ("rivers: traced on the
  heights with OpenStreetMap waterways as a guide ..." or "... not used (setting)" or "... not
  available for this area") and, when it was, carries the credit row `osm-waterways` above.
  A site made without it carries no OpenStreetMap credit.
- A setting turns it off (app: "Rivers guided by OpenStreetMap"; `wi convert --no-osm`;
  default on). Off, nothing is asked of OpenStreetMap and the result is still complete.
- Nothing is added to disguise the source: no noise, no offsets.

Access and its usage policy (read 2026-12-01 on dev.overpass-api.de/overpass-doc/en/preface/commons.html
and wiki.openstreetmap.org/wiki/Overpass_API): the public Overpass instance asks for under about
10 000 requests and 1 GB a day, an identifying User-Agent, no parallel requests, cached answers
and a 30 s pause after an error such as 429. The tool sends one request per new area, one at a
time, with its User-Agent `heifung-world-import/0.1`, caches the answer for good and waits 30 s
before its single retry. The same pages say the public instance is not to be the backend of an
app for the public and that "commercial use should use self-hosted or paid Overpass servers".
**For Harvey to decide:** a developer making places by hand is far inside the limits, but if the
import tool is ever given to players or run in bulk it must use an own or a paid Overpass server
(set `WI_OVERPASS_URL`) or regional extracts (Geofabrik), not the public instance.
