## Real-world maps for HEIFUNG://CITY: answer and plan

Nothing was edited, built or downloaded. This is based on two research passes: one on the data sources and one on the game code.

### 1. Verdict
**Yes, it's possible, and it's a good idea.** Every layer you listed exists as free global data, and most of it allows commercial use if we show a credit line. No other city builder lets you pick a spot in the game and get the water, trees and climate filled in automatically. Cities: Skylines, Transport Fever and BeamNG all import heightmaps by hand, outside the game.

**What it fixes:**
- Believable landforms, coasts, rivers and lakes, with no tuning of the generator.
- Climate that matches the place.
- Bigger maps without stretching the generator. Real ground is already the right size, so lane C1's rescaling problem goes away for real maps.

**What it doesn't fix:**
- Real data is coarse (30 m) and noisy, and it includes trees and buildings. The game still has to add detail and clean the data up.
- Small rivers aren't in the data. The land and sea-floor datasets don't line up at the coast.
- Some places can't be played: all cliffs, dead flat, or all ocean.
- **The biggest limit is in the code.** All water in the game sits at 0 m. That works for lowland rivers (0.1–0.5 m/km, so 1–5 m across a map) and for coasts. It doesn't work for a mountain river falling 5–20 m/km, or a lake at 400 m. Phase 1 should only accept low-lying sites.

**Recommendation:** use a mix. Real data gives the big shapes (features larger than about 60–100 m), the water, the tree cover and the climate. The game adds the fine detail and a clean-up pass. Keep today's generator for fictional worlds.

### 2. Data we'd use
| What | Detail | Licence | What we must do |
|---|---|---|---|
| Copernicus DEM GLO-30 (height, plus water, error and edit masks) | 30 m | Free, commercial use OK | Show the exact Copernicus credit. If we ship ready-made sites, also put their liability sentence in our licence. |
| GLO-90 (land outside the map, globe picker) | 90 m | Same | Same |
| GEBCO (sea floor) | ~460 m | Public domain | Cite GEBCO; don't imply they endorse the game |
| ESA WorldCover (land cover and trees) | 10 m | CC BY 4.0 | Credit line |
| Hansen tree cover % (optional) | 30 m | CC BY 4.0 | Credit line |
| Meta/WRI canopy height (optional; also used to strip trees out of the heights) | ~1 m | CC BY 4.0 | Credit line |
| HydroRIVERS (river lines with flow) | rivers draining ≥10 km² | Free incl. commercial (v2: CC BY 4.0) | "© HydroSHEDS"; check the licence of the version we download |
| JRC Global Surface Water (lakes, tidal flats) | 30 m | Probably CC BY 4.0, not confirmed | "EC JRC/Google"; confirm the licence first |
| Köppen-Geiger, Beck 2023 (climate type) | 1 km | CC BY 4.0 | Credit line |
| TerraClimate (temperature, rain, snow, wind, sun) | ~4 km | CC0 | None required |
| CHELSA (alternative climate source) | 1 km | Reported CC BY 4.0, not confirmed | Confirm the licence first |
| OpenStreetMap (optional real coast and roads overlay) | vector | ODbL | "© OpenStreetMap contributors" on a splash or credits screen. OSM data we ship must be published under ODbL, so keep it a separate layer the player downloads. |

**Don't use:**
- FABDEM: non-commercial licence.
- WorldClim: non-commercial. The code report listed it as CC BY; that is wrong.
- Open-Meteo's free API: non-commercial.
- Public Overpass servers inside a shipped game: their usage policy forbids it.

**Online, offline or a separate tool:**
- **First: a separate import tool** in `tools/`. It fetches the data and writes a site file, and New Game loads that file. The game itself does no networking. This is the cheapest way to test whether real maps play well.
- **Then: fetch at new game** in the game itself. The data is stored on AWS in a format that lets us download only the chosen area, with no login. A new map costs about 2–5 MB, plus a few MB for the land around it.
- **Always save the data with the city.** The heights, water, tree cover and climate numbers go into the save, about 3–5 MB at 15.6 km. Loading never needs the network, every load gives exactly the same ground, and offline play works.
- **Ship 10–20 ready-made sites** for players without internet.
- **Mirror the data ourselves before release.** AWS Open Data promises no uptime.
- **Privacy:** the game sends only the map's corner coordinates to public data servers. No account, no player data, nothing else.

### 3. How it works for the player
1. On the New Game screen, choose **"Real place"** next to the presets.
2. Pick a spot on a world map that ships with the game (about 20–60 MB, coarse).
3. Choose a map size: 3.6, 10.8 or 15.6 km.
4. The game downloads and prepares the data in a few seconds, then shows a preview with the coast, rivers, forest and climate type. Sliders adjust the vertical scale and how much the ground is smoothed for building.
5. Press Start.

**What the game does with the data:**
- **Heights:** resampled to the 10 m landscape grid and moved so local sea level is 0 m.
- **Water:** lakes, rivers (split into pieces of constant width), and a sea that can face any direction (today it can only face south).
- **Climate:** the Köppen type picks the game's climate (Tropical, Desert, Temperate or Arctic). Real yearly averages replace the weather numbers.
- **Trees:** a real 0–1 tree-cover grid replaces the forest noise.
- **Land beyond the map:** real GLO-90 terrain out to 20 km instead of the made-up islands and mountain ranges.
- **The map shows coordinates** (for example "22.3°N 114.2°E"), not place names, so the game stays fictional.

**What stays generated:**
- Detail finer than about 30–60 m, made from the seed.
- The city itself: no real buildings or roads. The highway and railway are routed over the real ground instead of today's straight lines.
- Fictional names and companies, and geothermal hot spots.
- A "real roads" overlay from OSM could come later as an option.

### 4. Pitfalls and how to handle them
- **The height data includes trees and buildings.** Forests read 5–30 m too high and real cities are bumpy. Fix: subtract canopy height where the land cover says trees, flatten built-up areas, then smooth. Where national lidar exists (US 3DEP, England EA), use its bare-ground data.
- **Noise and holes.** There is about 2–4 m of noise, radar shadows on steep slopes, and spikes. Fix: use the error and edit masks, remove outliers, and smooth while keeping edges sharp.
- **Rivers.** Narrow rivers are missing and the data doesn't flow steadily downhill. Fix: carve channels along the HydroRIVERS lines, force the beds to fall downstream, flatten each lake to one level, and take widths from the river's flow.
- **Coast and sea floor don't match.** Each source measures height from a different zero. Fix: the water mask decides what is coast (land ≥ 0, sea < 0), and a made-up shelf slope blends out to the GEBCO cells.
- **Steep real cities** (Hong Kong, Wellington, La Paz). Fix: a vertical-scale slider, warnings, and refusing sites whose water spans more than a few metres of height until water can sit at different levels.
- **Picking a real city** (central London). The bumps are flattened, but the land is all flat built-up ground. Show the land-cover mix in the preview so players can see it.
- **Very flat or all-ocean picks.** Check before starting: require at least about 30% dry, buildable land in the start area and a dry centre, and suggest a nearby spot when the pick fails. A 4 km runway still has to fit on a 10.8 km map.
- **Licences.** Build one credits screen from the table above. Get natural water from Copernicus, WorldCover and HydroRIVERS, not OSM, so ODbL applies only to the optional overlay. Clean up any crowd-sourced data. In 2020 a typo in OSM put a 212-storey tower in Microsoft Flight Simulator's Melbourne.
- **Map-wide limits.**
  - The tree cap is 48k, and real forest at 40% cover goes past it even at 3.6 km, so lane B3 (tree cap scales with area) has to land first.
  - The treeline is set at 70–130 m above sea level, so a city at 1,600 m would get no trees. It must become relative.
  - Wind treats height ÷ 90 m as altitude, which maxes out on real mountains. That needs fixing too.

### 5. Phased plan (agent lanes of about 4 h)
**Bigger maps Round A and B come first.**
- A1 (edge ring) and A2 (far land pushed out) set how the land outside the map works.
- B2 (chunked rasters) and B3 (tree cap scales with area) are needed for dense real forest on big maps.
- R1 can start alongside C1, but **R1a and C1 both change the map settings and must not run as parallel lanes**.

**Round R1: lowland real sites, loaded from a file.**
- **R1a Saved site data.** The landscape gets an optional real-site field, and the height function reads from it when present. Saves and loads give exactly the same ground. Old saves don't change. (`landscape/mod.rs`, `raster.rs`, `world/save.rs`)
- **R1b Import tool.** It lives in `tools/` and doesn't touch game files. For a given area it:
  - fetches GLO-30 and its masks, WorldCover, HydroRIVERS, GEBCO, Köppen and TerraClimate;
  - projects them to local metres;
  - removes trees and buildings from the heights, removes noise, and sets sea level to 0;
  - writes the site file.
- **R1c Water from data.** Real lakes, rivers and sea go into the existing water types, and the sea can face any direction. (`features.rs`, `generate.rs`, `tiles.rs`; the coast part of `far.rs` comes after A2)
- **R1d Trees and climate.** The tree-cover grid feeds the forest, the treeline becomes relative, the Köppen type maps to a climate, and real numbers replace the weather settings. (`forest.rs` after B3, `nd_procgen/climate.rs`, `weather.rs`)

**Round R2: playable.**
- **R2a** Route the highway and railway over the real ground (gentle grades, bridges over water), plus the dry-centre check. (`highway.rs`, `rail/mod.rs`, `world/mod.rs`)
- **R2b** New Game "Real place" option. It loads a site file, then offers the map size, preview and sliders, plus the credits screen. (`ui/newgame.rs`)
- **R2c** Real land beyond the map out to 20 km from GLO-90. Ground inside 3 km never changes once a save exists. (`far.rs`, `horizon/`)
- **R2d** Test set: 10 lowland sites (delta, bay, lakes, forest, desert, arctic coast). Measure load time, save size, fps and tick time, and screenshot each.

**Round R3: in the game.**
- **R3a** World-map picker with the shipped coarse globe.
- **R3b** Download at new game, with a cache and a fallback to our own mirror.
- **R3c** 10–20 ready-made offline sites, with the licence notices.
- **R3d** Optional OSM coast and roads overlay as its own layer, with real names removed.

**Round R4: later.**
- Water at different heights: each river and lake gets its own level. This touches the water surface, bridges, docks and boats, plus the 87 places in the code that assume water is at 0 m. Plan 2–3 lanes. Mountain valleys and high lakes need it.
- Seasons and latitude for the sun path.

**How it fits the other plans:**
- **Terraform editor:** it edits after import. A real site becomes the editor's starting map, and the saved height grid from R1a is the same grid the editor writes, so build R1a with the editor in mind.
- **Archipelago generator:** still needed for fictional maps, for players offline without ready-made sites, and as the fallback.
- **todo.md step 3 "Planet":** real Earth could replace the fictional globe. Picking a spot then means picking it on Earth, and the trade towns could sit in real directions.

Per your rule, this goes into `todo.md` as a plan, and no agents start until you say so.

Files read (none changed): `C:\CODE\Neon_District\docs\plans\map_size_2026-11-30.md`, `C:\CODE\Neon_District\todo.md`, and earlier the landscape code under `C:\CODE\Neon_District\crates\nd_sim\src\landscape\`.

---

**Direction (Harvey 2026-11-30):** "instead of continuing on the map tools, we should shift to the real-world globe tools that is way more interesting and eventually retire our built in topology systems". Real-world maps are now the map plan; the built-in generator is kept only until real sites (and offline ready-made sites) cover play, then retired. The far-land lane (r24-farland) is parked and replaced by real land beyond the map (R2c). Water at different heights (R4) moves earlier.

## Addendum 2026-12-01 (lane wi-rivers): rivers

Rivers no longer come from HydroRIVERS lines. They are traced by flow routing on the Copernicus heights (map + far land) and shaped by observed water (WorldCover, the DEM water mask, JRC Global Surface Water v1.5, a new source with a Copernicus free-use licence). HydroRIVERS only gives the flow of rivers that enter the fetched area from outside. Site format 1.1 adds a dry-bed flag and the downstream link per river. Method: tools/world_import/README.md; data and licences studied: tools/world_import/CREDITS.md; before/after numbers: tools/world_import/TESTSET.md.

## Addendum 2026-12-01 (lane wi-tools): app flow, natural coasts, OpenStreetMap guide

- **App**: one button "Make this place" (says the download size first, from the cache, without downloading), preview only, explicit Save and "Save as new version", a "My places" list with squares on the map, settings re-convert from cached data, a status line that says what is on screen. Saved places go to `%APPDATA%/HEIFUNG_CITY/sites` (or `WI_PLACES`): the game should list `*.hfsite` there.
- **Coasts**: man-made shore works (piers, breakwaters, runways built into the water, dock basins, marinas) are removed by default; setting keep / remove harbour works / also remove large reclaimed land; the site notes say what was removed. The open coast's 30 m stair steps get a stronger smoothing (at most 40 m).
- **OpenStreetMap** waterways guide the traced rivers (default on, can be turned off): one cached Overpass request per area; the lines are never stored in a site; sites made with the guide carry the credit "© OpenStreetMap contributors" (credit id `osm-waterways`) and say so in their notes. Open point for Harvey: the public Overpass server's policy asks commercial and public-app use to run on an own or paid server (`WI_OVERPASS_URL`).
- **Site format**: unchanged (1.1). Settings, coast removals and OSM use are recorded in `notes`, `height_info.cleanup` and `credits`. `wi_site` gained only `credits::osm_waterways()` and `credits::OSM_WATERWAYS_ID`; `standard_by_id` also finds that id; `standard()` is unchanged.
- Results and pictures: `tools/world_import/TESTSET.md`; `Q:/BUILD_CACHE/Heifung_District/shots/wi-tools/`.

### Addendum 2026-12-01: import tool pass 3 (lane wi-tools3)

- **Rivers end somewhere**: a traced river ends in the sea, a lake, a larger river, the map edge or (dry climates) a marked sink. Gaps left by the map guide are joined, end in a sink, or the stub above is dropped (`wi_convert::stubs`). 0 reaches ending nowhere at all 13 test sites.
- **Marked sink, for the game lane**: no format change (1.1). A sink is a `seasonal` river whose widths taper over the last 200 m to 2 m; `wi_convert::water::ends_in_marked_sink` reads it. The game can draw a dry bed fading out there; it must not expect water to arrive.
- **Quay walls** along the shore are softened in the default coast setting (at most 60 m of built ground behind a straight shore of 300 m or more); "keep everything" leaves them.
- **OpenStreetMap**: unfinished Overpass answers (with a "remark") are refused and never cached. Rules as in CREDITS.md, unchanged.
- **App**: My places on its own tab; first-start offer with a tick box per file; an opened place keeps its recorded settings; data fetched without the map guide is not reused with it.
- Results: `tools/world_import/TESTSET.md` ("Import tool pass 3"); pictures `Q:/BUILD_CACHE/Heifung_District/shots/wi-tools3/`.
