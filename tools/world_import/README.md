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
wi convert --synthetic --size 3600 -o test.hfsite         # made-up site, no network
wi info    x.hfsite --full                                # header, sizes, verify, checks
wi preview x.hfsite                                       # preview PNGs + land mix + climate
wi_app                                                    # the picker / preview window
```

Sizes are the game's map sides: 3600, 10800 or 15600 m. Negative coordinates
work as `--lat -41.29`.

## Data, cache and privacy

- Cache: `Q:/BUILD_CACHE/Heifung_District/worlddata` (or `WI_CACHE`). Every
  download is cached; re-runs never download again.
- COGs are read with HTTP range requests (only the area's bytes). Never
  download a global file over 1 GB (no full GEBCO grid).
- Only the area's coordinates leave the machine, with the User-Agent
  `heifung-world-import/0.1`. Nothing else.
- Sources must allow commercial use: see `CREDITS.md`. Not WorldClim,
  FABDEM or the free Open-Meteo API.
- Scratch output: `Q:/BUILD_CACHE/Heifung_District/runs/wi`; pictures:
  `Q:/BUILD_CACHE/Heifung_District/shots/wi`.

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
  deterministic.
- **Versions**: a reader refuses a newer major; a newer minor only adds
  optional sections (skipped) and header fields.

## The app (`wi_app`)

An egui/eframe window (no Bevy), laid out for 1600x900:

- **Left**: the place (lat/lon, map size 3.6 / 10.8 / 15.6 km, far-land
  radius), a list of coordinates to try, **Fetch** and **Convert** (run on a
  worker thread, with a spinner, the current stage and the time), the
  converter's vertical scale and smoothing sliders, **Synthetic preview**,
  **Open** a `.hfsite`, **Save pictures**, messages and errors, and the map
  tile counters (with a switch to stop downloading tiles).
- **Map tab**: OpenStreetMap tiles (drag to pan, wheel to zoom). Click to put
  the area there or drag the red square; the square is the site's own
  Transverse Mercator square, the thin circle the far-land radius. Tiles are
  cached in `<worlddata>/tiles/osm/z/x/y.png`; only tiles in view are asked
  for, two at a time, with the generic User-Agent, and the map shows
  "© OpenStreetMap contributors" (OSM tile usage policy).
- **Plan tab**: shaded relief, water (by depth), rivers (at their width),
  tree cover and WorldCover land cover as switchable layers; hover for
  position, height, water kind, cover and trees; the 240 m dry start circle
  and a 1 km bar.
- **3D tab**: an oblique CPU render of the heightfield (drag to turn, wheel
  to zoom, tilt and height sliders, far land on/off).
- **Right**: the climate (Köppen class, monthly temperature and rain chart,
  snow, wind, sun), the land mix, heights, and the playability checks with
  warnings and notes.
- **Bottom**: every source's credit line, always shown.

Converted sites are saved to `Q:/BUILD_CACHE/Heifung_District/runs/wi`;
**Save pictures** writes PNGs to `Q:/BUILD_CACHE/Heifung_District/shots/wi`.

For checks without clicking, the app takes arguments:
`wi_app --synthetic --tab 3d --shot out.png` (also `--open x.hfsite`,
`--convert`, `--lat/--lon/--size/--zoom`, `--tab map|plan|3d`). With
`--shot` it saves a picture of its own window when ready and quits.

`wi preview x.hfsite` (or `--synthetic`) renders the same pictures without a
window and prints the land mix and climate summary; the renderer is
`wi_app::preview` (the CLI uses the library with default features off, so it
does not pull in eframe).
