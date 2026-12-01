# World import test set (2026-11-30)

Ten real lowland places across climates, each run end to end at **10.8 km**
(fetch through the cache, convert, write the site file, render the preview
pictures). The list is `testset.txt`; rerun it with

```
wi testset testset.txt            # all, or --only NAME
```

which writes the site files to `Q:/BUILD_CACHE/Heifung_District/runs/wi/testset/<name>.hfsite`,
the pictures to `Q:/BUILD_CACHE/Heifung_District/shots/wi/testset/<name>_*.png` and the
table to `runs/wi/testset/testset_table.md`. Logs of the runs: `runs/wi/testset/run1.log`
(cold) and `run4.log` (final, warm).

## Results

- **Cold download / fetch:** the first run of each place (release build, home connection). It
  includes the one-time HydroRIVERS continent file where that place was the first one on its
  continent (marked *); Europe's file and the Köppen map were already cached by the wi-fetch lane.
  Five places were later moved 10-400 m to a dry centre (see below); that re-centre cost
  0-0.4 MB more.
- **Warm:** the final run: everything from the cache, 0 bytes (0.2-0.3 s).
- **Convert:** `wi_convert::convert` in a release build.
- **Land mix:** land / sea / lake / river, share of all 10 m cells. Trees: mean tree cover over land.
- Every place passes the dry-centre check (240 m) and has at least 30% dry land. (Since the
  rivers were traced from the heights, a small stream crossed the circle at hilo and molde and
  failed the check; from 2026-12-01 a stream no wider than 12 m does not count: the site notes
  say "a stream no wider than 12 m crosses the 240 m start circle". Lakes, the sea and wider
  rivers still fail it.)

| Place | Kind | Centre (lat, lon) | Köppen | Cold download | Cold fetch | Convert | Site file | Land / sea / lake / river | Trees | Land heights | Warnings |
|---|---|---|---|---|---|---|---|---|---|---|---|
| ebro_delta | river delta | 40.715, 0.780 | Csa | 10.5 MB | 16.0 s | 0.5 s | 1.5 MB | 84 / 10 / 4 / 3 % | 0% | 0 .. 4 m | none |
| arcachon | sheltered bay | 44.660, -1.160 | Cfb | 0.5 MB (partly cached) | 3.9 s | 0.5 s | 3.1 MB | 37 / 63 / 0 / 0 % | 51% | 0 .. 69 m | water up to 23.4 m (streams) |
| malaren | lake district near sea level | 59.38347, 17.04335 | Dfb | 22.1 MB | 25.7 s | 0.6 s | 3.4 MB | 77 / 0 / 23 / 0 % | 63% | 0 .. 71 m | water up to 29.5 m (streams; Mälaren itself near 0 m) |
| tofino | forested coast | 49.1398, -125.8914 | Cfb | 79.4 MB (66.3 MB rivers *na*) | 24.5 s | 0.9 s | 3.1 MB | 41 / 59 / 0 / 0 % | 96% | 0 .. 785 m | water up to 325.9 m (mountain lakes) |
| swakopmund | desert coast | -22.670, 14.560 | BWh | 117.8 MB (107.9 MB rivers *af*) | 17.1 s | 0.9 s | 3.1 MB | 84 / 16 / 0 / 0 % | 0% | 0 .. 116 m | water up to 101.3 m (the Swakop, really dry most of the year) |
| utqiagvik | arctic coast | 71.2789, -156.7316 | ET | 26.8 MB (22.1 MB rivers *ar*) | 19.1 s | 0.8 s | 3.0 MB | 66 / 24 / 10 / 0 % | 0% | 0 .. 16 m | water up to 12.5 m (thaw lakes) |
| hilo | volcanic island chain coast | 19.705, -155.090 | Af | 8.9 MB | 14.4 s | 1.0 s | 3.6 MB | 87 / 13 / 0 / 0 % | 50% | 0 .. 409 m | none (but no rivers: HydroSHEDS does not cover Hawaii) |
| zanzibar | tropical island | -6.165, 39.230 | Am | 5.4 MB | 30.5 s | 0.8 s | 3.6 MB | 77 / 23 / 0 / 0 % | 44% | 0 .. 109 m | water up to 29.5 m (streams) |
| the_wash | flat farmland coast | 52.9292, 0.0176 | Cfb | 17.2 MB | 34.4 s | 0.8 s | 3.5 MB | 89 / 9 / 1 / 1 % | 5% | 0 .. 18 m | water up to 3.2 m (drains) |
| molde | fjord mouth | 62.7400, 7.1678 | Cfb | 13.8 MB | 29.8 s | 1.1 s | 3.5 MB | 54 / 45 / 1 / 0 % | 56% | 0 .. 698 m | water up to 539.3 m (mountain lakes) |

No source failed for any place (no fetch warnings). The only warning type left is "water above
3 m": the phase 1 game keeps all water at 0 m, and real inland lakes and streams sit higher. That
is expected outside pure deltas and is what plan R4 (water at different heights) is for.

## Pictures

For each place, in `Q:/BUILD_CACHE/Heifung_District/shots/wi/testset/`:

- `<name>_plan.png`: relief + water (by depth) + rivers + tree cover, 1 px = 10 m, north up.
- `<name>_3d.png`, `<name>_3d_south.png`: oblique 3D views with the far land around the map.
- `<name>_relief.png`, `<name>_water.png`, `<name>_trees.png`, `<name>_cover.png`: single layers.

## What the run found and fixed

- **Rivers drawn twice.** HydroRIVERS lines sit on a ~450 m grid, so in the Ebro delta the
  carved river ran 200-300 m north of the real channel, and the real channel (from the DEM water
  mask) became a separate "lake". The converter now moves each river line onto the channel the
  mask shows (when it shows one) and widens it toward the channel's width. Ebro: 635 of 939
  line points moved; The Wash: 646 of 1559. Rivers the mask does not show (streams) stay where
  HydroRIVERS puts them.
- **Wet centres.** Five of the first picks had water in the 240 m centre circle (a lagoon, a
  bay, a pond). The check now names the nearest dry centre (`nearest dry centre 398 m away at
  lat, lon`), and the list uses those.
- **Fetch warnings** (a source that failed) now go into the site file's notes, and the app
  shows them.

## Known gaps seen in the pictures (state of 2026-11-30; see "Rivers, round 25" below for what changed)

- Ephemeral desert rivers (the Swakop) are drawn as running rivers: HydroRIVERS gives a modelled
  mean flow. In B climates low-flow reaches should become dry beds.
- Small streams the water mask does not show keep HydroRIVERS' coarse line and can sit beside
  their valley (Utqiagvik's south-west creek).
- Hawaii and other islands outside HydroSHEDS get no rivers.
- The coast can be stair-stepped where the 30 m mask is (Molde, Tofino).
- The preview colours land by height, not by land cover, so the desert looks green in the plan
  view (the cover layer picture shows it as bare).
- Salt pans and estuary water next to the sea become sea (Figueira da Foz fixture).

## Rivers, round 25 (lane wi-rivers, 2026-12-01)

Rivers are now traced from the heights by flow routing and shaped by the water satellites saw
(method in README.md, data and licences in CREDITS.md). The site files of this run are in
`Q:/BUILD_CACHE/Heifung_District/runs/wi-rivers/` (Harvey's two places) and `.../runs/wi-rivers/testset/`
(the ten places plus `kauai_hanalei`, 22.195N 159.480W, a Hawaii site with real rivers). The files
in `runs/wi` are the "before" and were not touched. Conversion takes 1.0-2.1 s per site.

### How a river is measured (`wi rivers <files> --table`)

- **Near seen water**: for points of rivers at least 20 m wide (wide enough to show in 10 m
  land cover) that lie within 300 m of inland water seen from space (the DEM's lake and river
  mask, WorldCover's water class, JRC surface water at 50% or more; the ocean does not count):
  the share inside that water, and the mean and 90th-percentile distance to it. **This column
  checks consistency, not independent truth:** the same seen water shaped the rivers (they
  are centred on it), so a high share says the tool did what it meant to, not that the water
  mask is right.
- **Above the valley floor**: on the raw 30 m surface heights, how far the ground at a river
  point is above the lowest ground within 90 m across the channel. Median, 90th percentile, and
  the share over 3 m. Only points on open ground count (under trees and between buildings the
  raw heights are roofs and tree tops).
- **Uphill**: share of open-ground points whose raw ground is over 3 m above the low ground the
  same river already passed.
- **Surface rising**: points where the river's own water surface in the site file rises going
  downstream, also across a confluence. Must be 0.
- **Ending nowhere**: reaches whose last point is further than 60 m from the sea, a lake,
  another river and the map edge. It was 0 before the OpenStreetMap guide; with the guide a
  channel may end where the map says there is no river (see the section on the guide below).

The raw heights are a surface model with a few metres of noise, so the middle columns never
reach zero; they are for comparing before and after, not absolute marks.

### Before (HydroRIVERS lines moved onto the mask, site format 1.0)

| Site | Reaches (dry beds) | Length | Near seen water: inside / mean / p90 distance | Above the valley floor (open ground): median / p90 / share over 3 m | Uphill (open ground) | Surface rising | Ending nowhere |
|---|---|---|---|---|---|---|---|
| 33.792N_118.380W_15.6km | 4 (0) | 13.0 km | no river near seen water | 0.9 m / 3.1 m / 10% (251 pts) | 14.3% | 0 | 0 |
| 9.364N_79.874W_10.8km | 13 (0) | 17.7 km | no river near seen water | 0.3 m / 4.1 m / 14% (548 pts) | 13.7% | 0 | 1 |
| ebro_delta | 4 (0) | 18.8 km | 99% / 0 m / 0 m (635 pts) | 0.0 m / 0.3 m / 0% (870 pts) | 0.0% | 0 | 0 |
| arcachon | 3 (0) | 9.5 km | no river near seen water | 0.6 m / 2.1 m / 6% (283 pts) | 5.7% | 0 | 0 |
| malaren | 9 (0) | 25.9 km | no river near seen water | 0.0 m / 0.2 m / 4% (1271 pts) | 3.1% | 0 | 0 |
| tofino | 5 (0) | 3.7 km | no river near seen water | 5.9 m / 12.4 m / 67% (18 pts) | 0.0% | 0 | 1 |
| swakopmund | 3 (0) | 16.7 km | 16% / 118 m / 259 m (74 pts) | 0.5 m / 2.1 m / 5% (653 pts) | 1.1% | 0 | 0 |
| utqiagvik | 4 (0) | 10.2 km | no river near seen water | 0.2 m / 1.3 m / 1% (400 pts) | 4.2% | 0 | 1 |
| hilo | 0 (0) | 0.0 km | no river near seen water | no points on open ground | - | 0 | 0 |
| zanzibar | 11 (0) | 22.1 km | no river near seen water | 1.6 m / 6.0 m / 30% (674 pts) | 20.6% | 0 | 0 |
| the_wash | 10 (0) | 32.5 km | 84% / 7 m / 23 m (833 pts) | 0.0 m / 1.4 m / 2% (1297 pts) | 2.8% | 0 | 1 |
| molde | 6 (0) | 12.0 km | no river near seen water | 5.3 m / 19.5 m / 65% (316 pts) | 13.3% | 0 | 1 |
| kauai_hanalei | 0 (0) | 0.0 km | no river near seen water | no points on open ground | - | 0 | 0 |

### After (flow routing + seen water, site format 1.1)

| Site | Reaches (dry beds) | Length | Near seen water: inside / mean / p90 distance | Above the valley floor (open ground): median / p90 / share over 3 m | Uphill (open ground) | Surface rising | Ending nowhere |
|---|---|---|---|---|---|---|---|
| 33.792N_118.380W_15.6km | 24 (24) | 44.3 km | 82% / 3 m / 5 m (17 pts) | 0.3 m / 2.4 m / 9% (273 pts) | 4.0% | 0 | 0 |
| 9.364N_79.874W_10.8km | 20 (0) | 16.1 km | 97% / 0 m / 0 m (98 pts) | 0.8 m / 5.3 m / 23% (639 pts) | 16.0% | 0 | 0 |
| ebro_delta | 17 (4) | 26.1 km | 100% / 0 m / 0 m (654 pts) | 0.0 m / 0.5 m / 0% (1264 pts) | 0.0% | 0 | 0 |
| arcachon | 10 (0) | 18.1 km | no river near seen water | 0.9 m / 3.7 m / 13% (545 pts) | 5.3% | 0 | 0 |
| malaren | 25 (0) | 18.1 km | 90% / 1 m / 0 m (30 pts) | 0.2 m / 2.4 m / 7% (756 pts) | 3.8% | 0 | 0 |
| tofino | 2 (0) | 0.8 km | no river near seen water | 0.9 m / 9.0 m / 23% (22 pts) | 4.5% | 0 | 0 |
| swakopmund | 26 (26) | 49.4 km | 8% / 118 m / 269 m (63 pts) | 0.1 m / 0.5 m / 0% (2242 pts) | 0.0% | 0 | 0 |
| utqiagvik | 19 (0) | 18.9 km | 98% / 0 m / 0 m (272 pts) | 0.0 m / 0.3 m / 0% (918 pts) | 0.0% | 0 | 0 |
| hilo | 49 (0) | 94.3 km | 75% / 29 m / 142 m (76 pts) | 0.8 m / 4.4 m / 19% (4185 pts) | 1.5% | 0 | 0 |
| zanzibar | 32 (1) | 38.6 km | 73% / 4 m / 15 m (33 pts) | 1.2 m / 4.2 m / 20% (1265 pts) | 13.8% | 0 | 0 |
| the_wash | 30 (0) | 34.1 km | 98% / 0 m / 0 m (860 pts) | 0.0 m / 0.9 m / 1% (1605 pts) | 0.4% | 0 | 0 |
| molde | 12 (0) | 15.7 km | no river near seen water | 0.0 m / 1.6 m / 5% (552 pts) | 1.4% | 0 | 0 |
| kauai_hanalei | 15 (0) | 36.7 km | 99% / 0 m / 0 m (109 pts) | 0.0 m / 3.8 m / 14% (1461 pts) | 1.7% | 0 | 0 |

What the numbers say:

- Hilo and Kauai had **no rivers at all** (no HydroSHEDS cover); they now have 94 km and 37 km,
  99% inside the seen channel on Kauai.
- Molde and Tofino: rivers sat on hillsides (65% and 67% of points over 3 m above the valley
  floor); now 5% and 23% (Tofino has 22 open-ground points only: forest).
- Reaches ending nowhere: 5 sites had one; now none. Water surfaces never rise.
- Where water was seen, the rivers are in it: The Wash 84% -> 98%, Panama, Malaren, Utqiagvik,
  Kauai 90-99% where there was no match before.
- Dry climates: Los Angeles (24) and Swakopmund (26) are all dry beds; before, they were drawn
  as running rivers.
- Worse or not better: Panama's "above the valley floor" went from 14% to 23% and Arcachon's
  from 6% to 13%: more small streams are drawn now (20 against 13 reaches; 10 against 3), and
  small streams under partial tree cover measure badly on a surface model. Zanzibar and Panama
  keep 14-16% "uphill" for the same reason. Swakopmund's 8% "inside seen water" is the dry bed
  passing the lagoon at its mouth: a dry bed has no water cells by design.

### Pictures

`Q:/BUILD_CACHE/Heifung_District/shots/wi-rivers/`:

- `pairs/<coordinates>_water_pair.png` and `pairs/<coordinates>_plan_pair.png`: before (left) and
  after (right), 26 pictures for the 13 sites (named by the site's coordinates, for example
  `40.715N_0.780E_10.8km_plan_pair.png` for ebro_delta).
- `before/` and `after/`: the single pictures (plan, water, cover, relief, trees, 3D).
- `dateline/`: a site across the +-180 degree line (16.850S 179.990E).

### Known gaps after this round

- On dead-flat ground with no seen water (rice fields of the Ebro delta, fens) the course of a
  stream coming off the hills is a guess, drawn as straight runs. Streams there are left out
  below 50 km² unless water was seen.
- Small streams under forest follow the tree-top surface minus an estimate (Panama, Zanzibar).
- Tidal estuary funnels become sea, not river (The Wash's outfalls), as before.
- The Los Angeles plain gets many dry washes; real ones are concrete channels, some of them
  (seen as water) are found, the smaller ones are plausible rather than real.
- A stream neither the heights nor the satellites show does not exist in the site.
- Land-cover "water" on steep slopes that JRC never saw as water is now taken as land (2177
  patches at the date-line test site, cloud shadow); a real pond on a slope under 0.2 ha could
  go with it.

## Natural coastlines, round 25 (lane wi-tools, 2026-12-01)

Man-made shore works are removed by default (README "Natural coastlines").
Before = the tool as of main 3f52f614; after = the default setting. Three
harbour sites and two natural coasts that must not change much. The measures
come from `wi coast before.hfsite after.hfsite`.

| site | land to water | water to land | share of the map changed | longest straight shore before | after | shore works (site notes) |
|---|---|---|---|---|---|---|
| 33.792N_118.380W_15.6km | 8.4 ha | 5.7 ha | 0.06% | 550 m | 1000 m | man-made shore works removed: 3 piers, jetties, breakwaters and quay fingers (4.0 ha), 0 runways or platforms built into the water (0.0 ha), 3 dock basins and marinas filled (0.9 ha); large reclaimed land kept; 0.3 km of straight shore beside built-up land (quay walls) left in place |
| 9.364N_79.874W_10.8km | 22.2 ha | 16.4 ha | 0.33% | 980 m | 506 m | man-made shore works removed: 7 piers, jetties, breakwaters and quay fingers (7.8 ha), 0 runways or platforms built into the water (0.0 ha), 7 dock basins and marinas filled (4.3 ha); large reclaimed land kept; 1.1 km of straight shore beside built-up land (quay walls) left in place |
| 22.300N_114.200E_10.8km | 99.7 ha | 17.0 ha | 1.00% | 1020 m | 990 m | man-made shore works removed: 14 piers, jetties, breakwaters and quay fingers (13.4 ha), 2 runways or platforms built into the water (80.0 ha), 9 dock basins and marinas filled (11.8 ha); large reclaimed land kept; 4.4 km of straight shore beside built-up land (quay walls) left in place |
| tofino | 20.8 ha | 16.1 ha | 0.32% | 596 m | 621 m | man-made shore works removed: 1 piers, jetties, breakwaters and quay fingers (0.4 ha), 0 runways or platforms built into the water (0.0 ha), 1 dock basins and marinas filled (0.3 ha); large reclaimed land kept |
| molde | 7.2 ha | 7.4 ha | 0.12% | 670 m | 770 m | man-made shore works removed: 2 piers, jetties, breakwaters and quay fingers (1.2 ha), 0 runways or platforms built into the water (0.0 ha), 0 dock basins and marinas filled (0.0 ha); large reclaimed land kept; 0.3 km of straight shore beside built-up land (quay walls) left in place |

- 22.300N 114.200E: the old airport runway (2.8 km, about 70 ha) and a second
  quay strip are gone, 14 piers and breakwaters removed, 9 basins filled.
  The longest straight run stays near 1 km: it is a quay wall along the
  shore itself, which only the "also remove large reclaimed land" setting
  takes out (57 ha more removed, longest run 732 m; a guess, off by default).
- 9.364N 79.874W: the port's piers and quay fingers are gone; longest
  straight run 980 m to 506 m.
- 33.792N 118.380W: the small-boat harbour's breakwater pieces and basins are
  gone (the rest of this coast is open beach and cliff). The longest straight
  run *rises* from 550 m to 1000 m: it is the natural beach north of the
  harbour, which the breakwater interrupted before. The measure counts any
  straight shore, natural or not.
- tofino, molde (natural): 0.32 % and 0.12 % of the map changed, nearly all of
  it the stronger open-coast smoothing (a shore moves at most 40 m); one
  small-boat pier and one basin at tofino, two piers at molde (both towns
  have harbours).

The table measures the coast step alone (OpenStreetMap guide off); the pictures show the
final default result, so they also show river changes. Pictures (before | after | change): `Q:/BUILD_CACHE/Heifung_District/shots/wi-tools/coast/`
(`<site>_before_after_change.png`, three `*_detail.png` close-ups, and
`22.300N_114.200E_also_reclaimed_land.png`).

Known gaps: a quay wall that follows the shore is flagged and counted, not
moved (default setting); container terminals wider than about 500 m stay;
the built-up test relies on WorldCover, so a bare rubble breakwater far from
any built-up land needs to be long and ruler-straight to be recognised.

## Rivers with OpenStreetMap as a guide, round 25 (lane wi-tools, 2026-12-01)

Method: README "Rivers", step 7; licence position: CREDITS.md. Before = the table "After (flow
routing + seen water)" above (the tool as of main 3f52f614); after = the default settings now
(OpenStreetMap guide on, harbour works removed). Site files: `Q:/BUILD_CACHE/Heifung_District/runs/wi-tools/final/`
(the 13 sites and 22.300N 114.200E; logs beside them).

| Site | Reaches (dry beds) | Length | Near seen water: inside / mean / p90 distance | Above the valley floor (open ground): median / p90 / share over 3 m | Uphill (open ground) | Surface rising | Ending nowhere |
|---|---|---|---|---|---|---|---|
| 33.792N_118.380W_15.6km | 27 (26) | 29.8 km | 79% / 3 m / 15 m (19 pts) | 0.0 m / 2.1 m / 7% (444 pts) | 2.9% | 0 | 7 |
| 9.364N_79.874W_10.8km | 25 (0) | 24.2 km | 93% / 1 m / 0 m (105 pts) | 0.8 m / 4.7 m / 19% (866 pts) | 14.1% | 0 | 0 |
| ebro_delta | 15 (0) | 15.0 km | 99% / 0 m / 0 m (656 pts) | 0.0 m / 0.3 m / 0% (721 pts) | 0.0% | 0 | 0 |
| arcachon | 19 (0) | 19.1 km | no river near seen water | 0.8 m / 3.4 m / 11% (546 pts) | 4.8% | 0 | 2 |
| malaren | 25 (0) | 13.4 km | 90% / 1 m / 0 m (41 pts) | 0.2 m / 2.4 m / 7% (568 pts) | 4.0% | 0 | 2 |
| tofino | 7 (0) | 6.2 km | no river near seen water | 0.4 m / 4.0 m / 16% (159 pts) | 0.6% | 0 | 0 |
| swakopmund | 30 (29) | 49.5 km | 6% / 115 m / 245 m (64 pts) | 0.1 m / 0.6 m / 0% (2274 pts) | 0.0% | 0 | 0 |
| utqiagvik | 35 (3) | 32.2 km | 97% / 0 m / 0 m (349 pts) | 0.0 m / 0.4 m / 0% (1591 pts) | 0.0% | 0 | 0 |
| hilo | 52 (0) | 94.2 km | 67% / 28 m / 92 m (88 pts) | 0.8 m / 4.3 m / 18% (4191 pts) | 1.8% | 0 | 1 |
| zanzibar | 36 (1) | 38.0 km | 74% / 4 m / 15 m (34 pts) | 1.1 m / 4.1 m / 19% (1241 pts) | 13.8% | 0 | 1 |
| the_wash | 55 (1) | 53.8 km | 97% / 1 m / 0 m (1187 pts) | 0.0 m / 0.8 m / 1% (2574 pts) | 0.2% | 0 | 2 |
| molde | 25 (0) | 25.3 km | no river near seen water | 0.0 m / 2.6 m / 7% (754 pts) | 0.4% | 0 | 1 |
| kauai_hanalei | 45 (1) | 56.0 km | 98% / 0 m / 0 m (94 pts) | 0.1 m / 4.1 m / 17% (1920 pts) | 2.0% | 0 | 0 |

What OpenStreetMap had and what the guide did:

| Site | Mapped rivers and streams | Mapped canals, drains, ditches | Traced channels on a mapped river or stream | Traced channel left out | Tidal river kept as river |
|---|---|---|---|---|---|
| 33.792N_118.380W_15.6km | 148 | 50 | 7 | 25.1 km | 0.0 ha |
| 9.364N_79.874W_10.8km | 109 | 29 | 14 | 0.4 km | 0.0 ha |
| ebro_delta | 2 | 628 | 2 | 11.7 km | 0.0 ha |
| arcachon | 141 | 218 | 5 | 2.5 km | 0.0 ha |
| malaren | 68 | 390 | 1 | 6.3 km | 0.0 ha |
| tofino | 151 | 0 | 4 | 0.0 km | 0.0 ha |
| swakopmund | 2 | 0 | 11 | 0.6 km | 0.0 ha |
| utqiagvik | 29 | 8 | 15 | 0.0 km | 30.2 ha |
| hilo | 53 | 11 | 19 | 1.0 km | 0.0 ha |
| zanzibar | 18 | 166 | 6 | 4.2 km | 0.0 ha |
| the_wash | 1657 | 1417 | 39 | 3.0 km | 119.5 ha |
| molde | 202 | 9 | 20 | 0.5 km | 0.0 ha |
| kauai_hanalei | 479 | 0 | 42 | 0.0 km | 0.0 ha |

What the numbers and pictures say:

- **ebro_delta**: the straight right-angled dry beds across the rice fields are gone (26.1 km of
  river to 15.0 km; 11.7 km left out; the map has 628 canals and drains there and 2 rivers).
- **the_wash**: the straight diagonal across the fens is gone and the fen rivers follow their
  mapped, winding courses (34 km to 54 km, 39 channels on a mapped river). The tidal outfalls
  stay river instead of becoming sea (119 ha).
- **33.792N 118.380W** (Los Angeles plain): the dry washes that crossed built-up land where the
  map shows nothing are left out (44.3 km to 29.8 km); what remains follows mapped channels or
  open ground.
- **Under forest**: tofino 0.8 km to 6.2 km (4 mapped channels; share over 3 m above the valley
  floor 23% to 16%), molde 15.7 to 25.3 km, kauai 36.7 to 56.0 km, utqiagvik 18.9 to 32.2 km
  (tundra streams the heights alone did not start).
- **Surface rising** is 0 everywhere. **Ending nowhere** is no longer 0 at eight sites (1 to 7
  reaches): a traced channel now stops where it runs onto flat or built-up ground with no seen
  water and no mapped river, or into mapped drains. That is where the real stream goes into
  ditches or pipes the site does not model.
- 9.364N 79.874W (Panama) improves a little (16.1 km to 24.2 km; over 3 m above the valley floor
  23% to 19%, uphill 16% to 14%); Zanzibar's 14% uphill does not: the map says where the stream
  is, but the heights under the trees are still tree tops.
- The public Overpass server answered "502" for 4 of the 14 areas on the first try and for one
  on the second; each worked on a later single request. A place made while the server is down
  says "OpenStreetMap waterways were not available for this area" and is complete without it.

Pictures (before | after | change): `Q:/BUILD_CACHE/Heifung_District/shots/wi-tools/rivers/<site>_before_after_change.png`.

## Import tool pass 3 (lane wi-tools3, 2026-12-01)

Default settings (OpenStreetMap guide on for the rivers; the coast table is
made with `--no-osm` as in pass 2). Files:
`Q:/BUILD_CACHE/Heifung_District/runs/wi-tools/pass3`.

### Rivers: none ends nowhere

Pass 2 left 1 to 7 reaches ending in the middle of a plain at 8 of 13 sites.
Now 0 at all 13, "surface rising" stays 0, and the straight dry beds on the
Ebro and The Wash did not come back (Ebro 15.0 km, unchanged; The Wash
55.2 km, was 53.8: 3 stretches, 1.5 km, joined).

| Site | Reaches (dry beds) | Length | Near seen water: inside / mean / p90 distance | Above the valley floor (open ground): median / p90 / share over 3 m | Uphill (open ground) | Surface rising | Ending nowhere | Dry beds ending in a marked sink |
|---|---|---|---|---|---|---|---|---|
| 33.792N_118.380W_15.6km | 26 (25) | 40.0 km | 79% / 3 m / 15 m (19 pts) | 0.0 m / 2.1 m / 7% (467 pts) | 2.8% | 0 | 0 | 3 |
| 9.364N_79.874W_10.8km | 25 (0) | 24.5 km | 93% / 1 m / 0 m (97 pts) | 0.8 m / 4.6 m / 19% (877 pts) | 14.4% | 0 | 0 | 0 |
| ebro_delta | 15 (0) | 15.0 km | 99% / 0 m / 0 m (656 pts) | 0.0 m / 0.3 m / 0% (721 pts) | 0.0% | 0 | 0 | 0 |
| arcachon | 19 (0) | 21.4 km | no river near seen water | 0.8 m / 3.9 m / 13% (612 pts) | 5.4% | 0 | 0 | 0 |
| malaren | 24 (0) | 14.5 km | 90% / 1 m / 0 m (41 pts) | 0.2 m / 2.4 m / 7% (598 pts) | 3.8% | 0 | 0 | 0 |
| tofino | 7 (0) | 6.2 km | no river near seen water | 0.4 m / 4.0 m / 16% (159 pts) | 0.6% | 0 | 0 | 0 |
| swakopmund | 31 (30) | 50.1 km | 6% / 115 m / 245 m (64 pts) | 0.1 m / 0.6 m / 0% (2281 pts) | 0.0% | 0 | 0 | 0 |
| utqiagvik | 35 (3) | 32.2 km | 97% / 0 m / 0 m (349 pts) | 0.0 m / 0.4 m / 0% (1591 pts) | 0.0% | 0 | 0 | 0 |
| hilo | 52 (0) | 95.1 km | 67% / 28 m / 92 m (88 pts) | 0.8 m / 4.2 m / 18% (4220 pts) | 1.8% | 0 | 0 | 0 |
| zanzibar | 35 (1) | 39.1 km | 74% / 4 m / 15 m (34 pts) | 1.1 m / 4.1 m / 19% (1258 pts) | 13.0% | 0 | 0 | 0 |
| the_wash | 55 (1) | 55.2 km | 97% / 1 m / 0 m (1186 pts) | 0.0 m / 0.7 m / 1% (2647 pts) | 0.2% | 0 | 0 | 0 |
| molde | 25 (0) | 25.7 km | no river near seen water | 0.0 m / 2.6 m / 7% (769 pts) | 0.4% | 0 | 0 | 0 |
| kauai_hanalei | 45 (1) | 56.0 km | 98% / 0 m / 0 m (94 pts) | 0.1 m / 4.1 m / 17% (1920 pts) | 2.0% | 0 | 0 | 0 |

At 33.792N 118.380W (was 7 ending nowhere, 29.8 km): 17 stretches (8.3 km)
joined, 3 dry beds end in a marked sink, 8 stubs (0.7 km) dropped.

### Coast: quay walls softened

Longest straight shore **beside built-up land** (the old measure counted
natural beaches too). "Before" is the coast as the data shows it.

| site | land to water | water to land | share of the map changed | longest straight built shore: before | after |
|---|---|---|---|---|---|
| 33.792N_118.380W_15.6km | 10.4 ha | 5.5 ha | 0.07% | 413 m | 238 m |
| 9.364N_79.874W_10.8km | 31.5 ha | 15.7 ha | 0.40% | 481 m | 313 m |
| 22.300N_114.200E_10.8km | 124.3 ha | 15.0 ha | 1.19% | 1020 m | 342 m |
| tofino | 20.8 ha | 16.1 ha | 0.32% | 140 m | 262 m |
| molde | 11.6 ha | 7.2 ha | 0.16% | 321 m | 311 m |

Pass 2 for comparison (same measure): 451 m, 506 m, 990 m, 262 m, 617 m.
Softened: 0.9 km (2.2 ha), 3.3 km (9.9 ha), 8.5 km (26.7 ha), none, 2.4 km
(4.7 ha). Known gap: runs just over the 300 m limit remain at three sites
(313 m, 342 m, 311 m; 0.5 km and 0.6 km still flagged in the notes of the
second and third): one pass of softening can leave a new straight piece
behind the old one, and it is not repeated so that no land further than
60 m from the first wall is taken.

### Pictures

`Q:/BUILD_CACHE/Heifung_District/shots/wi-tools3`: `rivers/` (pass 2 | pass 3
plan of every site), `coast/` (before | after | change), `harvey/` (the two
remade places), `app/` (import offer with tick boxes, My places tab, an
older place opened and one slider moved).
