# world_import: real places for HEIFUNG://CITY

A side project to experiment with picking a real place on Earth and converting
it into a **site file** (`*.hfsite`) the game can load: heights, water, trees,
climate and the land beyond the map. Plan and data study:
`docs/plans/real_world_terrain_2026-11-30.md` (rounds R1a/R1b).

This folder is its **own Cargo workspace**. It is not part of the game's
workspace (that one stays `crates/*`), and nothing here touches the game crates.

## Crates

| Crate | What | Lane |
|---|---|---|
| `wi_site` | The site file format: types, read/write, projection, credits. The contract with the game. | wi-core (done) |
| `wi_fetch` | Data access: sources, HTTP range reads of COGs, the download cache. | wi-fetch |
| `wi_convert` | Cleanup and conversion into a `Site`; playability checks. | wi-convert |
| `wi_app` | World select and preview app (egui/eframe, not Bevy). | wi-app |
| `wi_cli` | The `wi` command: `fetch`, `convert`, `info`. | all |

## Build and test

```sh
cd tools/world_import
export CARGO_TARGET_DIR=Q:/BUILD_CACHE/Heifung_District/targets/<branch>
cargo test -j 4 --workspace
cargo build -j 4 --workspace
```

Agents: keep `-j 4` (other builds run at the same time). Release builds of
this tool are fine; never release builds of the game.

## Run

```sh
wi fetch   --lat 22.3 --lon 114.2 --size 10800 --plan     # what would be downloaded
wi fetch   --lat 22.3 --lon 114.2 --size 10800            # download into the cache
wi convert --lat 22.3 --lon 114.2 --size 10800 -o x.hfsite
wi convert --like old.hfsite -o new.hfsite                # the same area as a site file: its exact centre, size and far land
wi convert --synthetic --size 3600 -o test.hfsite         # made-up site, no network
wi convert --fixture --size 10800 -o f.hfsite --preview f.png  # full conversion of fake fetched data (+ f_raw.png)
wi info    x.hfsite --full                                # header, sizes, verify, checks
wi preview x.hfsite                                       # preview PNGs + land mix + climate
wi testset testset.txt [--only NAME]                     # the 10-place test set end to end (TESTSET.md)
wi rivers  a.hfsite b.hfsite [--table]                    # river-quality numbers per site (TESTSET.md)
wi cache missing [--clear] [--source ID]                  # list / clear "this tile does not exist" markers
wi_app                                                    # the app: pick, make, preview, save (see "The app")
```

The test set (`testset.txt`, results and pictures in `TESTSET.md`) is ten real
lowland places across climates; rerun it after any converter change.

Sizes are the game's map sides: 3600, 10800 or 15600 m. Negative coordinates
work as `--lat -41.29`.

## Data, cache and privacy

- Cache: `Q:/BUILD_CACHE/Heifung_District/worlddata` (or `WI_CACHE`). Every
  download is cached; re-runs never download again.
- COGs are read with HTTP range requests (only the area's bytes). Never
  download a global file over 1 GB (no full GEBCO grid).
- Only the area's coordinates leave the machine, with the User-Agent
  `heifung-world-import/0.1` (the tool's name and version; no person, no
  e-mail, no machine name). Nothing else. The same User-Agent goes to every
  server: the data sources, the OpenStreetMap tile server of the app's map
  and the Overpass API.
- Sources must allow commercial use: see `CREDITS.md`. Not WorldClim,
  FABDEM or the free Open-Meteo API.
- Scratch output: `Q:/BUILD_CACHE/Heifung_District/runs/wi`; pictures:
  `Q:/BUILD_CACHE/Heifung_District/shots/wi`. Saved places: the places
  folder (see "The app").

## Fetching (wi_fetch)

`wi fetch --lat 40.148 --lon -8.855 --size 3600` prints each layer, the
climate, the credits and what it cost; `--save x.wifa` keeps the result as a
fixture, `--no-far` skips the far land. `WI_OFFLINE=1` forbids the network
(cache misses fail). Pictures of a fetch, projected to the site frame:
`cargo run -p wi_fetch --example preview -- <lat> <lon> <size> <out_dir>`.

| Layer | Source and access | Grid |
|---|---|---|
| `dem` + water/error/edit/fill masks | Copernicus GLO-30 COGs on AWS, range reads | 1" (1.5" from 50° north/south) |
| `far_dem`, `far_water_mask` | Copernicus GLO-90 COGs, range reads | 3" |
| `land_cover` | ESA WorldCover v200 COGs on AWS, range reads | 0.3" (10 m) |
| `bathymetry` | GEBCO_2026 COG mirror (Source Cooperative), range reads | 15" |
| `rivers` | HydroRIVERS v1.0 continent zip once, then scanned over the far-land box (used only for the flow of rivers entering from outside) | lines |
| `surface_water` | JRC Global Surface Water v1.5 occurrence COGs (JRC object store), range reads | 1" (30 m) |
| `climate.koppen_class` | Beck 2023 zip on figshare: directory + the 1 km 1991-2020 member | 30" |
| `climate` monthly | TerraClimate v1.1 by OPeNDAP, 5x5 cells x 360 months, averaged | ~4 km |

Rasters stay geographic in `FetchedArea`; `GeoRaster::to_local_grid`
projects one onto a site grid (bilinear or nearest). Only the heights are
required: any other source that fails becomes a warning in
`FetchedArea::warnings`. Typical cold cost (cache warm for the continent's
rivers and the Koppen map): 3.6 km ~11 MB / 23 s, 10.8 km ~9-20 MB /
20-23 s, 15.6 km ~12 MB / 19 s (the 40 km far ring and 1024-pixel COG
blocks dominate, so size matters little); warm re-runs 0 bytes, under a
second. Once per continent: HydroRIVERS 22-108 MB; once ever: Koppen 7.5 MB.

A tile that the server says does not exist (HTTP 404 or 410: open sea) gets
a marker in the cache so that it is never asked for again. Any other failure
(403, 429, 5xx, a dropped connection) is retried and then reported, never
remembered. `wi cache missing` lists the markers, `--clear` removes them
(markers written by older builds after a 403 included). Areas across the
+-180 degree line work: tiles on both sides are read and joined, and
longitudes are kept relative to the site's centre.

## Rivers (wi_convert::hydro, ::water)

Rivers are traced from the heights, not copied from a coarse data set:

1. A routing surface over the map and the far land (30 m in the map, 90 m
   outside): cleaned heights with every cell of observed water (DEM water
   mask, WorldCover water, JRC surface water) lowered, so that flow keeps to
   the channels satellites saw. One-cell gaps in that water (bridges) are
   closed.
2. Priority-Flood filling from the sea and the edge of the data, D8
   directions, then catchment area and flow for every cell (runoff from the
   site's climate; rivers that enter from outside the fetched area bring the
   catchment HydroRIVERS gives them).
3. A cell is a river from 50 km² of catchment; from 10 or 2.5 km² only when
   water was seen there or the valley has a real slope (on flat ground small
   courses are guesses and are left out). Links run from confluence to
   confluence; each knows the link it flows into (`next_down`).
4. Each line is smoothed (never more than a cell), centred on the observed
   channel where there is one and given its width; rivers not seen from
   space stay narrow (12 m at most). Beds fall downstream; water surfaces
   never rise, also across a confluence.
5. Sea, estuary, lake and river water are told apart after that, and every
   reach is cut where the sea begins.
6. A reach no water was seen in is a dry bed (`seasonal`) where the
   climate is dry (rain under 0.4 of the evaporation demand; under 0.65
   for catchments below 25 km²) or where JRC saw water only part of the
   time: a shallow wash in the heights, no water cells.

7. **OpenStreetMap as a guide** (`wi_convert::osm`; default on, off with
   `--no-osm` or the app's "Rivers guided by OpenStreetMap"). The waterways
   of the map's box are fetched once (`wi_fetch::sources::osm`, one Overpass
   request, cached) and guide steps 1 to 6; they are never copied into the
   site:
   - the routing surface is lowered 1.5 m along a mapped river and 1 m along
     a mapped stream, and filled like seen water, so on flat ground and
     through towns the route takes the mapped channel (on a slope the
     heights still decide);
   - a mapped river or stream counts like seen water for step 3 and starts
     at 1 km² of catchment (small streams under forest);
   - a traced channel that for 300 m or more has no seen water and no
     mapped river or stream within 60 m, and lies on flat ground (falling
     under 0.8 m per km), on built-up land or along a mapped canal, drain or
     ditch, is left out: a mapped drain is not a river, and an unmapped
     straight line across a rice field or a fen is a guess. (Not applied
     where the map has no river or stream at all in the box.)
   - a channel the map calls a river but satellites did not see may be up
     to 40 m wide instead of 12 m; one mapped as intermittent is a dry bed;
   - water touching the sea that a mapped river runs along, no wider than
     400 m on average, stays river instead of becoming sea.
   The site's notes say that the guide was used and how much was left out,
   and the site carries the credit "© OpenStreetMap contributors". Licence
   position and the Overpass usage policy: `CREDITS.md`.

`wi rivers` measures the result (the raw surface heights are data the
tracing did not use directly; the seen-water column checks consistency
only, because the same water shaped the rivers); see TESTSET.md.

Debug output, off unless the variable is set (to stderr; never needed for
a normal run): `WI_DEBUG_RIVERS=1` makes a conversion print the rivers
entering from outside and the eight largest links, and makes `wi rivers`
print every reach with its measures and each junction where a surface
rises; `WI_DEBUG_COAST=1` prints every shore-work candidate.

A dry bed (`seasonal`) never owns water cells: where a seasonal link runs
in seen river water for 100 m or more, that stretch is a reach of its own
with water, flowing on into the dry bed below it; shorter wet spots are
carved dry. The dry-centre check ignores streams no wider than 12 m.

### Rivers must end somewhere (wi_convert::stubs, pass 3)

Where the map guide leaves a stretch out (no water seen and no mapped
river), the river above it used to stop in the middle of a plain. Now every
such gap is decided (`stubs::resolve`), and no reach is left ending nowhere:

- **joined**: a short gap (up to 600 m with at least 300 m of river above;
  up to 1.5 km when the river above is twice as long as the gap; up to 3 km
  when the gap carries at least 70 % of the drainage it hands on) is put
  back, so the channel above meets its course below;
- **marked sink** (dry climates only): a seasonal bed of 800 m or more above
  a gap that is not joined ends there in a sink. It is marked in the file
  without a format change: the reach is `seasonal` and its width tapers over
  the last 200 m to 2 m (`water::SINK_END_WIDTH_M`);
  `water::ends_in_marked_sink(&river)` reads it back;
- **dropped**: anything else above the gap (short stubs).

A last sweep (`water::reaches_ending_nowhere`) checks every reach end
against sea, lake, a larger river, the map edge or a marked sink and drops
what still fails. The notes say how many stretches were joined, how many
sinks were marked and how many stubs were dropped; `wi rivers --table` has
the columns "Ending nowhere" and "Dry beds ending in a marked sink".

## Natural coastlines (wi_convert::coast)

The player gets the natural coast to build on, not somebody else's port.
Before the shore is smoothed, the converter takes man-made shore works out of
the 10 m water mask. The setting (`wi convert --coast keep|harbour|reclaimed`,
"Coast" in the app) has three values:

- **remove harbour works** (default): piers, jetties, breakwaters, quay
  fingers and causeways (land under about 100 m wide standing in open water
  that is built-up, or long, thin and unvegetated beside built-up land);
  runways, container quays and platforms built into the water (strips up to
  about 500 m wide, at least 800 m long, with ruler-straight sides, not
  wooded, built-up on them or at their root: a bare sand spit is neither); dock basins, slips and marinas
  (dead-end water under about 100 m or 300 m wide between built-up banks, no
  longer than 1.2 / 2 km, not a river in the DEM's water mask, not touching
  the map edge), which are filled to the neighbouring shore line.
  On top, **quay walls along the shore are softened**
  (`coast::soften_straight_quays`, run after the outline is smoothed): where
  the shore beside built-up land runs ruler-straight for 300 m or more,
  built-up or bare ground behind it is taken out to a depth that changes
  along the shore between 0 and 60 m (two slow waves plus noise, the same
  for the same place every time), so the line bends like a shore. Land is
  only removed, never more than 60 m from the wall, never vegetated ground.
- **keep everything**: the coast as the data shows it.
- **also remove large reclaimed land**: on top, low (within 3.5 m of the sea)
  built-up or bare ground behind a ruler-straight shore of 300 m or more, out
  to 600 m from it. This is a guess at where the natural shore was.

Vegetated spits, small islands, creeks and river mouths are never touched:
every rule needs built-up land cover (ESA WorldCover) on or beside the
feature. Removed land takes the sea floor of its place (the shelf slope from
the new shore); filled water takes a ground blended from the land around it.
What was built-up stays empty ground like all built-up land. The site's notes
say what was done ("coast: man-made shore works removed: 14 piers ... (13.3
ha), 2 runways ... (80.0 ha), 9 dock basins ... filled (11.8 ha)") and how
much straight quay wall was left in place. `WI_DEBUG_COAST=1` prints every
candidate with its measures and why it was kept or removed.

The shore's 30 m stair steps get a second, stronger smoothing on the open
coast (`water::smooth_open_coast`): a 45 m blur taken only within 40 m of the
mask's shore and away from anything thin (land or water under about 150 m
wide, islands and ponds under 4 ha, river water), so spits, islands and river
mouths keep their shape.

`wi coast before.hfsite after.hfsite [--pair p.png] [--window x,y,width]`
measures two sites of the same area: land turned to water, water turned to
land, and the **longest ruler-straight shore run beside built-up land**
(shore cells that are built-up or bare with at least 40 % built-up land
within 100 m; cells within 15 m of one line, no gap over 30 m) before and
after, so a long natural beach does not count
(`coast::longest_straight_run_built`; `longest_straight_run` still measures
every shore); `--pair` writes before | after |
change (red = land removed, green = water filled). Results: `TESTSET.md`.

`wi convert --like FILE -o OUT` makes a place again with the exact centre,
map size and far-land radius read from an existing site file (it refuses to
write over that file).

## The site file in one screen

`wi_site` has the full docs (`cargo doc -p wi_site --open`). In short:

```
"HFSITE\r\n" | u16 major | u16 minor | u32 header len | RON header | sections...
```

- **Header (RON)**: name (coordinates, never a place name), generator, area
  (centre lat/lon, map side, far radius, projection), height info (source,
  source resolution, datum, offset to local sea level, vertical scale, cleanup
  steps), lakes (id, level, area, depth), climate (Köppen class + monthly
  mean/min/max temperature, rain, snow, wind, solar, sunshine), credits with
  versions, notes, the section table and the fingerprint.
- **Sections** (raw deflate; multi-byte grids byte-shuffled first):
  `height` f32, `water` u8, `lake_id` u16, `land_cover` u8 (WorldCover codes),
  `tree_cover` u8 (%), `rivers` records, optional `sea_floor` f32,
  `far_height` f32 + `far_water` u8.
- **Frame**: local Transverse Mercator on WGS84 centred on the site; x east,
  y north, metres, origin at the centre (the game's `Vec2`). Grids are
  node-registered, south-west sample first, rows south to north; the main
  grids are 10 m and cover the whole map (`size/10 + 1` samples a side).
- **Heights** are metres above local sea level (the game's water level 0 m);
  under water they hold the bed.
- **Fingerprint**: SHA-256 of the content (not the compression); writing is
  deterministic. From 1.1 it covers the header's bytes as stored (everything
  before the section table), so a reader that does not know a newer field
  still verifies the file; 1.0 files are verified the 1.0 way.
- **Versions**: a reader refuses a newer major; a newer minor only adds
  optional sections (skipped) and header fields. **1.1** (lane wi-rivers)
  adds: per river a `seasonal` flag (in a field 1.0 wrote as zero) and the
  optional section `river_links` (for each river the id of the river it
  flows into, 0 = sea, lake or map edge). A 1.0 reader reads a 1.1 file's
  grids and rivers and skips the rest.

## The app (`wi_app`)

An egui/eframe window (no Bevy), laid out for 1600x900. One flow, top to
bottom in the left panel:

1. **Pick a place**: lat/lon, map size 3.6 / 10.8 / 15.6 km, far-land radius,
   a list of coordinates to try; or click the map.
2. **Make this place**: the one button. Under it the app says what it would
   have to download ("about 14 MB to download (heights, land cover)" or
   "nothing to download: this area is in the cache"); it asks the cache, it
   downloads nothing for that. Pressing the button downloads what is missing,
   converts and shows a **preview** (worker thread, spinner, stage, time).
   **Nothing is written.** The settings (vertical scale, smoothing) sit
   below: changing one converts the place on screen again from the downloaded
   data, a third of a second after the last change.
3. **Save it**: only this writes a site file. **Save** writes
   `<lat>_<lon>_<size>km.hfsite` (or the file the place was opened from) and
   asks before replacing a file that is not the one on screen. **Save as new
   version** writes a new file beside the others (`..._v2`, `_v3`, or
   `..._<name>` from the name box) and never replaces one.

- **Status line** (above the picture, and again under "Save it"): always says
  what is on screen: `UNSAVED PREVIEW of <place>`, `Saved as <file>`, or
  `UNSAVED PREVIEW ... (changed since <file>)` after a setting was changed.
- **Places folder**: saved places go to `sites` inside the game's home,
  `%APPDATA%/HEIFUNG_CITY/sites` (the folder the game's New Game "Real place"
  list reads), or to `WI_PLACES` when that is set. The panel shows the folder
  and an **Open folder** button. Agents: always set `WI_PLACES` to a folder of
  your own (never write into Harvey's `%APPDATA%/HEIFUNG_CITY`).
- **My places** has its own tab at the top of the left panel ("Make a place"
  / "My places (N)"): the saved site files, newest first: a small picture,
  coordinates, size, date, playable or not (hover says why not). Click one to
  open it; **Delete** asks first.
- **Opening a saved place** sets the sliders to the settings recorded in the
  file's notes, so moving one slider changes only that setting. Where the
  file does not record a setting (files from before pass 2 record none), the
  line under "On screen:" and under the settings says so and names the
  settings that are at today's defaults. When the place's downloaded data is
  not in the cache, the app says that changing a setting needs a download
  (Make this place) instead of converting something else.
- **Data fetched without the OpenStreetMap guide is not reused with it**: the
  app remembers what the data on hand was fetched with (`session::FetchedWith`)
  and fetches again when the tick box asks for more.
- An **OpenStreetMap answer that the server did not finish** (HTTP 200 with a
  "remark": timeout, out of memory) is refused and not cached; the site is
  made without the guide and says so. A cached answer of that kind is
  fetched again.
- **First start**: site files found in the tool's old output folder
  (`Q:/BUILD_CACHE/Heifung_District/runs/wi`, or `WI_OLD_PLACES`) are offered
  for **copying** into My places, each file with its own tick box: real
  places are ticked, test and made-up files (names with fixture, synthetic,
  test, or a name from `testset.txt`) are not (the originals are never moved
  or changed);
  "Don't ask again" is remembered in the places folder.
- **Map tab**: OpenStreetMap tiles (drag to pan, wheel to zoom). Click to put
  the area there or drag the red square; the square is the site's own
  Transverse Mercator square, the thin circle the far-land radius. Green
  squares are My places, blue squares are areas whose data is already in the
  download cache (`<worlddata>/areas/`, written after each complete
  download). Tiles are cached in `<worlddata>/tiles/osm/z/x/y.png`; only
  tiles in view are asked for, two at a time, with the generic User-Agent,
  and the map shows "© OpenStreetMap contributors" (OSM tile usage policy).
  **These tiles are for this developer tool only: they cannot ship in the
  game** (no service guarantee, no offline use). `CREDITS.md` lists the
  candidates for the game's own world map with their licences.
- **Plan tab**: shaded relief coloured by land cover (desert is sand, ice
  is white, farmland and grass differ), water (by depth), rivers (at their
  width; dry beds in sand colour), tree cover and WorldCover land cover as
  switchable layers; hover for position, height, water kind, cover and trees;
  the 240 m dry start circle and a 1 km bar.
- **3D tab**: an oblique CPU render of the heightfield (drag to turn, wheel
  to zoom, tilt and height sliders, far land on/off).
- **Right**: the climate (Köppen class, monthly temperature and rain chart,
  snow, wind, sun), the land mix, heights, and the playability checks with
  warnings and notes.
- **Bottom**: every source's credit line, always shown.
- **More** (folded): a made-up test site, **Save pictures** (PNGs to
  `Q:/BUILD_CACHE/Heifung_District/shots/wi`, or `WI_SHOTS`), open a
  `.hfsite` by path, the map tile counters.

For checks without clicking, the app takes arguments:
`wi_app --make --lat 9.364 --lon -79.874 --tab plan --then save-as=steep --shot out.png`
(also `--synthetic`, `--open x.hfsite`, `--size/--zoom`, `--tab map|plan|3d`,
`--then save | save-as=NAME | vertical=1.5 | coast=keep | ask-delete=FILE_STEM`,
`--offer copy|later|never` to answer the first-start offer). With `--shot`
it saves a picture of its own window when ready and quits. Pictures of every
state: `Q:/BUILD_CACHE/Heifung_District/shots/wi-tools/app/`.

`wi preview x.hfsite` (or `--synthetic`) renders the same pictures without a
window and prints the land mix and climate summary; the renderer is
`wi_app::preview` (the CLI uses the library with default features off, so it
does not pull in eframe).
