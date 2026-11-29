# Photographer report, 2026-11-29 (r22-photo)

Round 22's photographer (a cleanup round). A tour of copies of Harvey's two cities, at street level and from
above, by day, at dusk and at night, looking for whatever still looks blocky, broken or wrong, and a check of
round 21's new things (far building versions, capsule windows and signs, downpipes, painted wall signs,
terrace yards, kiosks, the twist tower, the music hall, the tidal plant).

- Cities: Harvey's island city (day 33, `city-001795945528-day33.ron`, the one he is play-testing) and his big
  city (day 82, `001795605487445-day82.ron`), each copied into `Q:/BUILD_CACHE/Heifung_District/runs/r22-photo/saves`
  and loaded in my own instance (port 5530, 1920 x 1080, High graphics, Nature full, photo mode, paused,
  clear sky (`set_weather cloud 0.15`), the light pinned to the hour given).
- "Before" is main's release exe at round 21 (`550afcad`, copied); "after" is this branch (fast profile), same
  save, camera and hour (`runs/r22-photo/pairs_big.py`, `pairs_island.py`).
- Positions are sim metres `[x, y]` for `camera {look_at}`. Shots: `Q:/BUILD_CACHE/Heifung_District/shots/r22-photo/`
  (`survey/` the tour, `pairs/` before and after, `lod/` the zoom sweep, `work/` working shots).
- The tour as a PDF: `Q:/BUILD_CACHE/Heifung_District/shots/r22-photo/tour.pdf`, built by
  `runs/r22-photo/build_pdf.py` from `runs/r22-photo/tour.json`.

## Summary

1. **The worst things left are the ground's, not the buildings'.** In the dense downtowns the ramps up to the
   elevated roads stand on grass pyramids between the towers (PH22-1), and on hills every lot is a flat
   plateau on tall bare walls with its lawn sticking out over the slope (PH22-2; Harvey's flags 14 and 16 of
   day 23 are about the same place). Both are terrain grading (sim side) and filed.
2. **Fixed here (render only, nd_procgen, a few lines each):** a white wedge of the shell showing through
   every wide capsule porthole (round 21's new windows), lot and park ground patches stamped as regular
   heptagons, and the geothermal hot spots glowing through the haze as perfect yellow discs.
3. **Round 21's new things hold up:** the far building versions do not visibly pop (zoom sweep 860-940 m
   in 20 m steps), terrace yards and downpipes read well, the twist tower's floor lines are clean by day,
   the music hall's back has its piers and exits, the tidal plant's land side is dressed, and the capsule
   district is one of the best-looking places in either city. Weak spots: the music hall's brick texture
   (PH22-5) and twelve identical tidal plants in a grid (PH22-4).
4. The sim is unchanged: no world fields, and no RNG draws added or removed (the patch rotation draw is kept), and no triangles added.

## Ranked findings (worst first)

| # | Finding | Kind | Status | Shot |
|---|---|---|---|---|
| PH22-1 | Ramp embankments: grass pyramids between towers downtown | ground | filed | `survey/i_down_street.png`, `pairs/before_island_night_street.png` |
| PH22-2 | Hillside lots: plateaus on bare walls, pads overhanging the slope | ground | filed | `survey/i_hill.png`, `i_hill_close.png`, `b_music_back.png`, `b_kiosk.png` |
| F1 | Capsule slot portholes: the shell showing through the glass as a white wedge | facades | **fixed** | `pairs/cmp_capsule_porthole.jpg`, `cmp_capsule_mid.jpg` |
| PH22-3 | Black triangles on the ground at lot corners beside roads | ground | filed | `survey/b_dome_house.png`, `b_capsule_tower.png` |
| F2 | Lot and park patches as regular heptagons | ground | **fixed** | `pairs/cmp_lawn_island.jpg`, `cmp_lawn_twist.jpg` |
| F3 | Hot spots: a yellow disc glowing through the haze by day | ground | **fixed** | `pairs/cmp_hot_spots.jpg`, `before_hot_wide.png` / `after_hot_wide.png` |
| PH22-4 | Twelve identical tidal plants: a stamped grid on the water | buildings | filed | `survey/i_tidal.png` |
| PH22-5 | Music hall brick reads as gravel at 50-150 m | textures | filed | `survey/b_music.png` |
| PH22-6 | Elevated stub ending in mid-air by the ferry beach | roads | filed | `survey/i_ferry.png` |
| PH22-7 | People and cyclists in long single file on pavements and footbridges | people | filed | `survey/b_plaza_park.png`, `i_beach.png` |
| PH22-8 | Night wide views a purple haze (fog), only the supertall lit | lighting | filed (r22-sky) | `survey/b_night_wide.png` |

## Findings

### PH22-1. Ramp embankments downtown
- **Where:** island downtown (-120, 615) and (-60, 600), by day and at 21:30.
- **Look:** from the pavement a lawn pyramid fills the view under the ramp; the board-formed walls cover only part of it.
- **Likely cause:** `nd_sim::landscape::built_ground` grades the built ground up under a ramp at
  `EMBANKMENT_SLOPE` 2.5 whatever the district, and the mound is drawn as open grass. Wanted: walls with a paved
  or planted top, or columns, where a ramp passes between lots. Sim grading, so out of this lane.

### PH22-2. Hillside lot pads
- **Where:** island hill (-1520, -20), (-1487, -35) (Harvey's flags 14 and 16 of day 23); big city music hall
  (-1268, 823), student flats (1167, 645).
- **Look:** each lot a level plateau on tall plain concrete walls, the lawn's edge over thin air, a building's
  pad a tilted wedge above the slope.
- **Likely cause:** one level per lot (`PadStep` pads) and `render/retaining.rs` walls with no batter, planting
  or facing. Wanted: stepped pads, planted batters or stone on tall walls, no overhang.

### F1. Capsule slot portholes (fixed)
- **Where:** every wide porthole of the capsule towers, saucer stacks and stilt domes; the pair is at (-643, 695).
- **Cause:** `kit::domes::porthole_on` drew a slot's straight middle as one quad from end to end. Its chords
  ran the slot's width under the drum's curve (a 3 m slot on a 6 m drum sags about 19 cm, and the pane stands
  5.2 cm off), so the shell poked through the glass.
- **Fix:** each slot disc (frame and pane) is one fan from its middle over the rim and the mid points of its
  straight sides: the same 8 triangles, but the longest chord reaches only the middle (a quarter of the sag).
  A first cut that split the middle into four quads (+4 triangles a disc, even pane-only) put the capsule tower
  over `geometry_stays_near_its_lot`'s base budget (17,432 of 15,926), so it was dropped. The widest slots can
  still show a small pale diamond at the centre.

### PH22-3. Black triangles at lot corners
- **Where:** beside the roads at (-643, 695) and (-700, 647) (big city capsule district).
- **Likely cause:** a gap between a lot's cut-out and the street ground in the landscape mesh, showing the
  void. Compare Harvey's day-15 flag 2 (see-through ground at the Monsoon Walk circle).

### F2. Heptagon patches (fixed)
- **Where:** run-down parks and vacant lots everywhere; island plazas (302, 911), big city lots by the twist
  tower (-119, 687).
- **Cause:** `vacant::patch` and `park::park_ground` (Tier::Low) laid each patch of grass or gravel as a regular
  7-gon, up to 8 m across.
- **Fix:** `parts::ragged_blob`: still 7 points (the park lots sit at their triangle budget), each at
  0.58-1.0 of the radius and nudged round by a hash of the spot (no RNG draw; the rotation draw is kept, so
  nothing else on the lot moves).

### F3. Hot spots (fixed)
- **Where:** the big city's countryside, about (-150, -600), visible from the whole city by day.
- **Cause:** `terrain::heightfield::ground_spots` faded the pale sulphur in straight from the rim to 0.7 at
  the centre: a soft, perfect disc that read as a lamp pool glowing in the haze.
- **Fix:** a lobed outline (two sine lobes round the spot), patchy by the detail noise, a smoothstep edge, and
  0.25-0.6 of the sulphur at the core.

### PH22-4 to PH22-8
- **PH22-4** tidal plants (-1110, 40): twelve identical turbine houses on plus-shaped piers. Vary the house
  per plant and join neighbouring plants' piers into one barrage (`waterworks::tidal`).
- **PH22-5** music hall brick (-1268, 823): the Brick surface's speckle is loud at mid distance and the mortar
  lines vanish (`textures.rs` Surface::Brick).
- **PH22-6** ferry terminal (4, 977): an elevated stub ends over the beach with no cap or stair.
- **PH22-7** queues: hundreds of walkers in single file along the kerb at (-305, 319); cyclists nose to tail
  on the beach footbridge (-250, 915) and the terrace roads.
- **PH22-8** night: the big city from 1,200 m at 22:00 is a purple haze with only the supertall lit (fog
  density, r22-sky's lane; window light was fixed in PD8).

## Round 21's new things

- **Far building versions (r21-lod):** a zoom sweep over the big city (0, 400) at 700-1,120 m (`lod/`,
  20 m steps round the 860/900 m switch) showed no visible swap of any block. Frame-to-frame differences were
  the zoom's own (9-12 % of pixels at every step, no spike at the switch).
- **Capsule windows and signs:** lips and set-in panes read well at 70 m; the slot portholes had the wedge (F1,
  fixed); collar signs ("VELVET 24/7") are readable; the night look is good.
- **Downpipes and terrace yards:** pastel terrace backs (-262, 530): yards, low walls, worn grass and pipes down to
  the ground. Good.
- **Painted wall signs:** none found in either city's tours (r21-detail found none in a city view either).
- **Kiosks:** the island's corner kiosks (822, 702) stand on a raised shack lot; fine.
- **Twist tower:** clean by day (big city (-119, 687), island (32, 613)).
- **Music hall:** the back piers and exits are there; the brick texture itself is PH22-5.
- **Tidal plant:** the land side (switchyard, control block, car park) is dressed; the water side is PH22-4.

## Cost

None. Fast profile, big city day 82, capsule district (-620, 680) at 220 m, 1080p High, paused, 11:00, main's
round-21 exe against this branch: scene triangles 8,575,096 -> 8,574,982; building near base drawn in that view
768,640 -> 768,640. The fixes reshape existing triangles (porthole fans, patch outlines) or recolour the ground
(hot spots). The dropped first cut of the porthole fix cost +24,655 scene triangles (+0.3 %) and +17,016 near
base in that view. Frame time was not measured (seven agents and Harvey's game share the machine).
