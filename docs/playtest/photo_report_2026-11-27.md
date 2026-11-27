# Photographer / realism report, 2026-11-27 (r19-photo)

Round 19's photographer and close-up realism pass. Harvey: "we need to do another realism pass ... much of
the game still feels blocky and weird closeup. textures look repetitive and weird", "realism in parks too
they felt weird", and "all stairways off elevated walk platforms look weird".

Copies of Harvey's big city (day 82, 17,000 people, `001795605487445-day82.ron`) and of his new small city
(the autosave of 2026-11-26, day 14), each loaded in my own instance (port 5455, High graphics, 1920 x 1080,
photo mode, paused, the light pinned to the hour given). Positions are sim metres `[x, y]` for
`camera {look_at}`; "walk" shots are at eye height.

- Shots: `Q:/BUILD_CACHE/Heifung_District/shots/r19-photo/`. Pairs are `before_<view>.png` (main's release exe
  at `4b81f076`) and `after_<view>.png` (this branch's release exe), same save, camera, hour and order
  (`runs/r19-photo/r19photo_pass.sh`). Working shots are in `work/`.
- The tour as a PDF: `Q:/BUILD_CACHE/Heifung_District/shots/r19-photo/heifung_city_tour_2026-11-27.pdf`, built by
  `Q:/BUILD_CACHE/Heifung_District/runs/r19-photo/r19photo_build_pdf.py` from `tour.json`.

## Summary

1. **Stairs off the footbridge decks were the worst offender** and are fixed: the flight began under the deck
   (its first metre inside the slab, so it came out a metre below the deck's top), the deck's glass
   balustrade ran on across where people step onto the stairs, the deck's end had no rail at all, the risers
   were 0.30 m (half again a real step) and floated over their slab near the top, and the rail posts stopped
   0.45 m short of the rail.
2. **Texture repetition**: every road wore the same dark teardrop loop every 4 m (a crack line in the asphalt
   tile that closed on itself); lawns, fields and long walls showed their 1-6 m tile as a grid. Fixed with
   the asphalt tile and a world-space macro variation in the shader.
3. **Parks**: toy-green lawns, box hedges, weeds and bin bags as crates, spinning-top trees, plank palm fronds,
   benches like crates, glowing flat-cyan ponds and fountains with reeds like posts, lawns drawn as big flat
   triangles that floated or sank on hills. All fixed here; worn-grass smears and a few odd bits are filed.
4. Frame time, triangles and draw calls: see "Cost". The sim is unchanged (render only: the walker height on
   a straight flight is a drawing query).

## Ranked offenders (worst first)

| # | Offender | Kind | Status | Pair |
|---|---|---|---|---|
| P1 | Footbridge stairs: flight starts under the deck, rail across the stair head, open deck end, 0.30 m risers floating over the slab, posts short of the rail | stairs | fixed | `stairs_a`, `stairs_b`, `stairs_c`, `stairs_night` |
| P2 | Asphalt: the same dark teardrop loop every 4 m on every road | tiling | fixed | `road_bridge`, `park_hill` |
| P3 | Hedges: one sharp green box (lot edges and parks, everywhere) | blocky | fixed | `overview_hedges`, `stairs_a` |
| P4 | Park lawns a saturated toy green (Harvey's new city: sRGB ~110, 180, 100 in sun) | parks | fixed | `new_park_close`, `new_park_wide` |
| P5 | Round trees: a seven-sided spinning top, the same on every street; conifers flat-faceted cones | blocky | fixed | `park_low`, `park_pond`, `new_park_wide` |
| P6 | Palms: fronds as two square green planks each | blocky | fixed | `new_walkway` |
| P7 | Weeds in run-down parks and vacant lots: olive boxes scattered like crates (on the car park too) | blocky | fixed | `park_low` |
| P8 | Lawns, fields, terrain and long roads show their texture tile as a grid | tiling | fixed (macro variation) | `overview_hedges`, `park_hill` |
| P9 | Park ponds and fountains: water an unlit flat cyan by day (the glow surface); reeds three 1.2 m sticks like posts | parks | fixed | `park_pond` |
| P10 | Benches: a solid seat slab and a solid back board | blocky | fixed | `new_park_close` |
| P11 | Park ground on a hill: a few big flat triangles lifted at their corners, floating over or sunk into the slope | parks | fixed (subdivided to 6 m) | `new_park_close` |
| P12 | Bin bags heaped as black boxes | blocky | fixed | (kerbside piles) |
| P13 | Mid-tier park paths: a flat paving ribbon with nothing at its edge | parks | fixed (concrete edging) | `new_park_close` |
| R1 | Worn paving: the grit's dark diagonal streaks repeat every 2-4 m (under-deck plaza) | tiling | filed (PH1) | `park_under_deck` |
| R2 | Worn grass in parks (foot wear): brown smears with straight edges and a saturated green halo | parks | filed (PH2) | `new_park_close` |
| R3 | Long railing bars lying on the ground and across a pond under the raised roads (Aurora Yard, Harbor Commons) | parks | filed (PH3) | `park_under_deck`, `park_pond` |
| R4 | A paving slab tilted across a trench in the hill campus park (about (1290, 640)) | parks | filed (PH4) | `park_hill` |
| R5 | A walker drawn sunk to the head in a footbridge flight (same before and after) | stairs | filed (PH5) | `stairs_c` |
| R6 | Ball trees and round shrub tubs flat-shaded; playground toy cubes | blocky | filed (PH6) | `overview_hedges` |
| R7 | Board-formed concrete: the board lines do not meet round a column's corner | tiling | filed (PH7) | (work shot `a1_new_street.png`) |

Snow flakes lying on the roads as big six-pointed stars are the open F12 of report 2026-11-24 (not filed
again). Spiral stairs (the caged towers by the metro entrance at about (-600, 600)) read well and were left as they are (work shot `work/after_spiral_try.png`); no switchback was found in view (its two flights now use the new flight).

## Findings

### P1. Footbridge stairs (Harvey: "all stairways off elevated walk platforms look weird")

- **Where:** every footbridge with stairs; shots at the bridge over Halcyon Circus, (-690, 585).
- **Cause:** `nd_procgen::footbridge`: a straight flight ran from the bridge's top node, which sits under the
  deck's end (the deck runs on half its width past it), so the first metre of steps was inside the slab and
  the flight came out under the deck; the deck's balustrade (`walkway`) ran along the whole edge the stairs
  leave through, and a deck end got no rail; each step was a 0.30 m box over a soffit slab that sloped less
  than the steps (up to 0.3 m of air under the top steps); rail posts stood on the slab.
- **Fix:** the flight starts at the deck's edge (`STRAIGHT_HEAD`, half the deck's width; walkers hold the
  deck's level over that stretch: `WalkGraph::level_on_leg`, a drawing query only); about 0.17 m risers, each
  step solid down to the soffit, with a dark nosing strip; steel stringer plates each side from the deck to
  the ground; a glass balustrade with handrail, mid rail and posts standing on the stringer, the rail running
  on level a stride past the foot to a newel post; the deck's balustrade opens over the flight's width
  (`stair_heads`) and a stair-head end is railed across. Switchback flights get the same flight.
- **Tests:** `footbridge::tests::steps_lie_across_their_stair_at_any_angle` (updated),
  `stairs_tests::walkers_keep_the_deck_level_to_a_straight_flight_head` (new).

### P2. Asphalt teardrops

- **Cause:** `textures.rs` Asphalt: the crack line was the 0.5 contour of a two-cell noise, which closes into
  the same loop in every 4 m tile.
- **Fix:** no crack line in the clean tile (cracks come from the neglect pass and the weathering).

### P3-P7, P10, P12. Blocky props

- Hedges (`kit/fences.rs hedge`): lofted through a rounded section every 1.6 m (bellied sides, rounded
  shoulders, clipped top), each station a little taller or fuller by a hash of where it stands.
- Round trees (`props::round_tree`): a trunk forking into two or three limbs, a lumpy smooth-shaded crown
  (rings pushed in and out by a hash); about 70 triangles in the base mesh (was 42), the limbs near detail.
- Conifers: each tier a smooth cone whose skirt hangs in points.
- Palms (`props::frond`): seven arched, drooping V-section blades (same triangle count as the planks).
- Weeds (`parts/ground.rs weeds`): a ragged six-sided tuft.
- Benches (`props::bench`): three seat slats, two back slats, cast frames with armrests.
- Bin bags (`society.rs bag`): a soft lump with a tied neck.
- Lawns (`park.rs lawn_colour`): toward the soil, a quarter toward grey, darker.

### P8. Texture tiling: macro variation

- `render/weathering.rs weather_macro`: three octaves of world-space value noise (about 3, 9 and 32 m) as
  broad light and dark patches and a faint warm/cool drift, strength by surface (`macro_strength`: 0.34 dirt
  and lawn, 0.22 asphalt, 0.18 paving, 0.14 concrete, 0.11 plaster/brick, less on metal, none on glass). It
  runs in the weathering material, which the walls, pavements and lot floors already wore; now the terrain
  tiles, the street asphalt and parks' ground wear it too (for the variation alone). No texture, no draw
  call. `ND_MACRO_VARY=0` turns it off.

### P9, P11, P13. Parks

- Water in ponds and fountains is a lit surface in a darker blue-green (was the glow surface); fountains
  have a rim and the water stands below it; reeds in leaning clumps of thin stems.
- `MeshData::subdivide_flat`: a park's lawn, dirt, paving and stone cut to 6 m pieces (the terrain mesh has 8 m cells) before it is lifted
  onto the ground, so it follows a hill.
- Mid-tier park paths get a low concrete edging.

## Cost

Release exes, Harvey's big city, paused, High, 1920 x 1080, light at 13:00, 15 s per view, two runs each,
alternating (before, after; the machine was loaded by other agents' builds, so runs differ by 1-3 ms):

| view | before frame mean / p95 / p99 (ms) | after frame mean / p95 / p99 (ms) | visible meshes before -> after |
|---|---|---|---|
| street (-700, 575), 45 m | 18.1 / 20.6 / 23.8; 16.8 / 18.8 / 20.4 | 17.6 / 20.2 / 22.4; 16.7 / 18.2 / 19.3 | 2,544 -> 2,613 (+2.7 %) |
| park street (-395, 650), 30 m | 19.8 / 22.7 / 24.9; 20.7 / 23.3 / 25.8 | 20.6 / 23.2 / 25.9; 17.8 / 20.3 / 22.2 | 5,583 -> 5,650 (+1.2 %) |
| city (0, 400), 1,400 m | 19.7 / 23.2 / 25.4; 19.0 / 21.8 / 23.5 | 19.8 / 22.4 / 24.3; 16.9 / 20.0 / 22.1 | 13,733 -> 13,796 (+0.5 %) |

- Frame time: no change beyond the noise.
- Triangles (`status.render.triangles`, buildings and streets): 6,127,705 -> 6,535,630 (+6.7 %); drawn at
  the street view 4.95 M -> 5.26 M (+6.2 %), at the city view 4.84 M -> 5.14 M (+6.3 %). Mostly the trees
  (smooth crowns and conifers in the base mesh), the lofted hedges and the stair flights. Parks and terrain
  are not in that count; the park ground's subdivision to 6 m and the hedges were held inside the existing
  triangle budget tests (`geometry_stays_near_its_lot`, `garden_styles_stay_low_within_budget`).
- Visible meshes up by the weathered twins of the terrain tiles, asphalt and park ground (the twin is shown
  and the plain mesh hidden, so no draw call is added per mesh; the count above is entities the camera kept).
- Memory after load (after exe): 17,169 meshes, 406 materials, working set about 2.6 GB (no new textures).

## Report shots

Pairs (`before_<view>.png` / `after_<view>.png`): `stairs_a` (side of the flight, (-690, 585), 13:00),
`stairs_b` (stair head from above), `stairs_c` (walk view to the foot, 11:00), `stairs_night` (same, 21:30),
`road_bridge`, `overview_hedges`, `park_pond` (Harbor Commons), `park_low` (Saffron Garden), `park_hill`
(the campus hill), `park_under_deck` (Aurora Yard), `new_park_close`, `new_park_wide` and `new_park_dusk`
(Marrow Greenway, new city), `new_walkway` (palms by the walkway). Cameras in `runs/r19-photo/r19photo_pass.sh`.

## Beautiful shots

| File | Caption |
|---|---|
| `after_beauty_circus_dusk.png` | The capsule district round Halcyon Circus at dusk, snow in the air |
| `after_beauty_city_night.png` | The big city at night |
| `after_beauty_new_walkway_night.png` | The new city's walkway and Marrow Greenway at night |
| `after_new_park_dusk.png` | Marrow Greenway at dusk |
