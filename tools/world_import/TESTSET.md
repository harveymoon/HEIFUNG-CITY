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
- Every place passes the dry-centre check (240 m) and has at least 30% dry land.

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

## Known gaps seen in the pictures

- Ephemeral desert rivers (the Swakop) are drawn as running rivers: HydroRIVERS gives a modelled
  mean flow. In B climates low-flow reaches should become dry beds.
- Small streams the water mask does not show keep HydroRIVERS' coarse line and can sit beside
  their valley (Utqiagvik's south-west creek).
- Hawaii and other islands outside HydroSHEDS get no rivers.
- The coast can be stair-stepped where the 30 m mask is (Molde, Tofino).
- The preview colours land by height, not by land cover, so the desert looks green in the plan
  view (the cover layer picture shows it as bare).
- Salt pans and estuary water next to the sea become sea (Figueira da Foz fixture).
