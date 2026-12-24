# Scale pass: buildings (sc-buildings, 2026-11-30)

Harvey asked for a scale pass ("make sure all of the scales are realistic and based on something
real"). This file covers the buildings lane: floor heights, floors drawn against the building's
floors, doors, windows, shopfronts, balconies, roof gear, houses and garages, and the special
buildings.

**Units.** World units are metres. The building generator works in metres (`Ctx::fh()` returns the
land use's floor-to-floor height in metres, `parts::CONTAINER_H` is the ISO box's 2.59 m), and the
sim measures heights in metres (`nd_sim::towers::FLOOR_M`, `TOWER_FLOOR_M`, `VERTIPORT_CLEARANCE_M`).

**How it was measured.** `viewer::catalogue::tests::scale_probe` (an ignored test in
`crates/nd_app/src/viewer/catalogue.rs`) draws every style of the building viewer's catalogue
(272 styles, every tier and height the catalogue shows, 3 seeds each: 2,694 meshes) and writes
each one's roof height (the highest level with 20 m² of upward-facing roof), its top (masts
included) and its footprint to CSV:

```
ND_SCALE_OUT=scale.csv cargo test --profile fast -p nd_app scale_probe -- --ignored
```

Before and after CSVs: `Q:/BUILD_CACHE/Heifung_District/runs/sc-buildings/scale_before.csv`,
`scale_after.csv`. Part sizes (doors, windows, roof gear) were read from the code (`parts/`,
`kit/`, `rooftop.rs` and the styles' calls).

## The table

"OK" = inside the real range, unchanged. Ranges are typical real ranges, not single numbers.

| Item | Real range (source) | Before | After | Code |
|---|---|---|---|---|
| **Floors drawn vs the building's floors** (pencil tower, twin slabs, walled block, capsule hotel, hillside steps, neon tower, megastructure, glass terraces, glass castle, alley walk-ups) | A building of N floors is N floors tall: N x floor-to-floor + roof (CTBUH Height Calculator) | 2 to 7 floors more than the sim's building (pencil tower +3 / +6, twin slabs +2 / +5, glass castle +2 / +4, megastructure +2 / +4 and at least 14, walled block +3 / +4, capsule hotel +1 / +4, neon tower +2 / +3, glass terraces +2 / +4, alley walk-ups +0..2). A 14-floor pencil tower stood 62 m (20 floors); a 10-floor glass castle 53 m; a 24-floor island pencil tower 30 floors | The building's floors (walled block and alley walk-ups keep their mismatched-height blocks, now spread either side of the building's floors). 14-floor pencil tower 43.5 m, glass castle (10) 39 m, megastructure (12) 40.5 m | `towers.rs` (pencil_tower, twin_slab, megastructure, glass_terraces, glass_castle), `dense.rs` (walled_city, capsule_hotel, hillside steps, neon_tower), `lantern.rs` (alley walk-ups) |
| Residential floor-to-floor | 2.9-3.3 m; CTBUH Height Calculator uses 3.1 m for residential / hotel | 3.1 | OK | `rules.rs`, `assets/rules/buildings.ron`, `nd_sim::towers::FLOOR_M` |
| Commercial floor-to-floor | 3.5 m mixed-use, 3.9 m office (CTBUH); older offices 3.3-3.6, new 3.8-4.2 | 3.5 | OK (low end for pure offices; it covers shops and offices, and the sim's `FLOOR_M` matches it) | same |
| Industrial storey | multi-storey factories 4.5-6 m; single sheds 6-12 m to the eaves | 5.0 (sheds drawn as one tall storey: rusted warehouse 14 m) | OK | same |
| Civic floor-to-floor | schools 3.6-4.2 m (UK DfE output spec), hospitals 4.2-4.8 m (FGI / HTM practice) | 4.2 | OK | same |
| Entertainment floor-to-floor | 3.5-4.5 m | 3.6 | OK | same |
| Houses (suburb, McMansion, villas) | 2.6-3.0 m (UK 2.4 m ceiling + floor; US 8-9 ft ceiling + joists) | 3.0 | OK | `estates.rs` `house` |
| Garden suburb houses | as above | 2.8 | OK | `garden.rs` `FH` |
| Multi-storey car park | 2.9-3.2 m (IStructE Design recommendations for multi-storey car parks: 2.1 m headroom + structure) | 3.0 | OK | `parking.rs` |
| League towers | 4.0-4.2 m in supertalls (mechanical floors included) | 4.0 | OK | `nd_sim::towers::TOWER_FLOOR_M` |
| Walled block storey | Kowloon Walled City 2.6-2.9 m | 2.9 | OK | `dense.rs` |
| Capsule hotel pod | Nakagin Capsule Tower capsule 2.5 x 4.0 x 2.5 m (Kurokawa, 1972) | 2.5 | OK | `dense.rs` |
| Container homes (the Stacks) | ISO 668: 6.06 / 12.19 x 2.44 x 2.59 m | same | OK | `parts/plant.rs` |
| Windows, homes | sill 0.8-1.1 m (Part K guarding 0.8 m), opening 1.0-1.5 x 1.2-1.5 m, head ~2.1-2.3 m | 1.1 x 1.4, sill 0.85, head 2.25 | OK | `rules.rs`, `parts/facades.rs` `WindowSpec` |
| Windows, shops and offices | sill 0.8-0.9 m, head 2.6-3.0 m | 1.5 x 1.8, sill 0.85 | OK | same |
| Shop door | 0.9-1.0 x 2.03-2.2 m (EN 14351-1 / ADA 2010 404.2.3 32 in clear) | 1.1 x 2.35 with its frame | OK | `shopfronts.rs` `bay_dress` |
| Garage door (houses) | single 2.44-2.74 x 2.13 m (8-9 x 7 ft), UK 2.13-2.44 x 1.98-2.13 | 2.5-2.8 x 2.2 | OK | `estates.rs` |
| Single garage | 3.0-3.7 x 6.0-6.7 m (UK Manual for Streets 3.0 x 6.0; US 12 x 22 ft) | 3.8 x 6.0 x 2.8 | Outside: 0.1 m wider than the range [sc-cross review]; left (`todo.md`) | `estates.rs` `suburb` |
| Loading / drive-in doors | dock doors 2.4-3.0 x 2.7-3.0 m; drive-in 3.6-4.3 x 4.3-4.9 m | 3.4-4.5 x 3.4-4.5 | Outside: up to 0.2 m wider than a 4.3 m drive-in door, and 3.4 m high sits between the dock and drive-in ranges [sc-cross review]; left (`todo.md`) | `industrial.rs`, `goods.rs`, `malls.rs` ... (`roller_door` calls) |
| Fire station bay doors | 3.7-4.3 x 4.3 m (12-14 ft apparatus doors) | bay width - 0.7 x 4.0 | Outside: 0.3 m lower than the cited 4.3 m (an engine 3.3 m high still clears it) [sc-cross review]; left (`todo.md`) | `services.rs` |
| Bus depot doors | bus 3.0-3.2 m tall (4.2-4.4 double-deck); depot doors 4.5-5 m | 4.0 x 5.0 | OK | `transit.rs` |
| **Balcony guard** | 1.1 m over the floor (UK Approved Document K, table 3.1, balconies); 1.07 m (IBC 1015.3) | 0.99 m | 1.10 m | `parts/facades.rs` `balcony` |
| Fire escape guard | 0.91-1.07 m | 0.96 m | OK | `parts/facades.rs` `fire_escape` |
| Wall AC unit | split outdoor unit ~0.80 x 0.55 x 0.29 m (2.5 kW class) | 0.8 x 0.6 x 0.35 | OK | `parts/facades.rs` `ac_unit` |
| Roof condenser | 1.0-2.0 x 0.7-1.4 m tall (packaged condensers) | 1.0-2.1 x 0.7-1.4 | OK | `parts/roofs.rs`, `rooftop.rs` |
| Roof chiller | 2.3-2.5 m tall (air-cooled screw chillers) | 2.2 | OK | `parts/roofs.rs` `chiller` |
| Roof water tank | steel tanks 1.5-3 m across, 1.5-3 m tall on 0.5-1 m stands | 1.8-2.8 across, 1.6-2.6 tall, 1 m legs | OK | `parts/roofs.rs`, `rooftop.rs` |
| **Roof stair bulkhead** (generic roof gear) | covers the top flight of a dog-leg stair: two 1.0-1.2 m flights side by side and their landings, ~2.4-2.8 x 4.5-5 m in plan (Approved Document K / IBC 1011: goings >= 0.25-0.28 m, 18 risers of 0.172 m to a 3.1 m storey), 2.7-3.0 m tall over 2.0 m headroom | 3.0 x 2.4 x 2.6 m: no stair fits | 2.6 x 4.6 x 2.8 m, door 1.0 x 2.1; left out where it would hang over the roof edge | `parts/roofs.rs` `roof_gear` |
| **Roof stair overrun** (rooftop kit) | as above | 2.6 x 2.2 x 2.5 m, door 2.0 m | 2.6 x 4.8 x 2.8 m, door 0.9 x 2.1 | `rooftop.rs` `overrun` |
| **Lift motor room** | clear height >= 2.1 m (EN 81-20 5.2.6.3.2) plus its roof slab | 2.2 m overall | 2.5 m | `hk.rs` |
| Plant room | 2.7-3.5 m | 2.8 | OK | `rooftop.rs` `plant_room` |
| Chimneys on houses | outlet >= 0.6 m over the ridge (Approved Document J, diagram 2.2), stacks 0.6-1.2 m wide | 0.9-1.1 over the ridge, 0.9-1.2 wide | OK | `garden.rs`, `brick.rs`, `oldstone.rs` |
| Parapets | 0.3-1.2 m (1.1 m where the roof is walked on) | 0.4-1.2 | OK | `parts/solids.rs` callers |
| Antenna masts | rooftop masts 3-12 m | 4-10 | OK | `parts/roofs.rs` |
| Projecting (blade) signs | 0.8-2 m wide, a storey to tens of metres tall (Hong Kong signs) | 1.1 m wide | OK | `parts/facades.rs` `vertical_sign` |
| Office towers (slab, podium, atrium, helipad, twist) | N x 3.5-3.9 m + crown | N x 3.5 + podium / crown | OK | `commercial.rs`, `glasscampus.rs`, `skyline.rs` |
| Coal station stacks | 100-250 m on big stations; start-up stacks 20-40 m | 96-112 m common stack (big), 24-32 m start-up | OK for the site's stated size; see Left | `power/coal.rs` |
| **Container yard gantry (RMG)** | stacking 1 over 4: spreader lift 15.2-18 m (RMG makers' data sheets: five 2.9 m high-cube boxes and clearance) | girders at 14 m over stacks up to 4 high (10.4 m): a box barely clears | 17.5 m | `industrial.rs` `container_yard` |
| **Container depot gantry** | 1 over 3: 12.2 m under the spreader | 11 m over stacks up to 3 high (7.8 m) | 14 m | `industrial.rs` `depot` |
| Central station train shed | 25-40 m (St Pancras 30 m, Grand Central 38 m concourse) | 42 m roof | Outside: 2 m over the cited 25-40 m [sc-cross review]; left (`todo.md`) | `subway.rs` |
| Hospital | 4-12 storeys | 2-11 storeys by tier | OK | `services.rs` |

Counted: **49 items checked; 7 fixed** (floors drawn on 10 styles, balcony guard, roof bulkhead,
stair overrun, lift motor room, the two container gantries); **38 already right; 3 left** (below), 1 handed on
(the quay crane, under For other lanes). The floor fix is the one
that shows: 27 pencil towers, 40 twin slabs, 75 neon towers, 10 glass castles, 10 megastructures,
15 capsule hotels and the walled blocks in Harvey's big city stand at their own floors now.

## Proof

Shots in `Q:/BUILD_CACHE/Heifung_District/shots/sc-buildings/` (`*_before.png` from the main
1c0ff798 exe, `*_after.png` from this branch, same save, same tick and camera):

- big city (big82, day 82 11:00): `big82_pencil*` (pencil tower 914:1, 14 floors), `big82_twin*`
  (1073:1, 12), `big82_walled*` (624:1, 9), `big82_fortress*` (886:1, 14), `big82_capsule*`
  (349:1, 14), `big82_neon*` (1874:1, 11), `big82_mega*` (1046:1, 14);
- island city (island33, day 34 10:00): `island33_pencil*` (964:1, 24), `island33_twin*` (312:1,
  24), `island33_fortress*` (519:1, 17), `island33_neon*` (77:1, 32), `island33_mega*` (222:1,
  14), `island33_walled*` (797:5, 8);
- building viewer, catalogue variants in daylight: `viewer_<Style>_<variant>_{before,after}.png`;
- `side_*.png`: before and after side by side.

Render only: no sim value changed, so sim results are untouched (the shots step the same saves
the same ticks).

## For other lanes

- **sc-nature:** trees drawn by building generators use fixed heights per site, not species: 3.5-10
  m round trees (`estates.rs` 4-6.5 / 6-10 m, `civic.rs` 3.5-4 m, `commercial.rs` 3.5 m, `brick.rs`
  5-8 m, `garden.rs` 2.6-5.5 m), palms 6-9 m (`attractions.rs`, `entertainment.rs`), conifers
  `h * 1.2` (`architects.rs`). They go through `parts/site.rs` (`tree_in`, `tree_kind`); worth
  checking against the species table the nature lane settles on, so a garden tree and a street tree
  of the same kind agree. Reference for side-by-sides: a 4-storey block of flats is 12.4 m to the
  roof (4 x 3.1), a two-storey house 6 m to the eaves and 8-9 m to the ridge.
- **sc-street:** `lamp_post_in` is called at 3.5 m on landmark forecourts (`commercial.rs` twist
  tower, others): pedestrian lamps are 3-6 m (EN 40), fine for a forecourt, but check it matches the
  street lamps' heights.
- **sc-vehicles:** the quay crane (`waterworks.rs` legs 28 m, boom 31 m; `nd_app/src/render/
  landscape.rs` `BOOM_Y` 31 m) is feeder-class (lift height ~25-30 m); post-Panamax cranes lift
  40-50 m. It matches small feeder ships; if the freighters are drawn bigger than ~200 TEU feeders,
  the crane should grow with them (both files together). Its legs are 12 m apart across the quay;
  real rail gauges start at 15.24 m (50 ft).

## Grand civic buildings (r31-island, PT31-3)

Harvey's flag (The Glass Sails Concert Hall on the island city): "pretty small for a grand building".
The landmarks' sites were 0.18-0.32 ha (`ATTRACTION_AREA`) and the stadium's 0.24 ha, so a museum
stood on a few house plots and the opera's sails were held to 30 m. References (footprint or site,
height), and what the game asks for now (`nd_sim/src/services/kinds.rs`, Mid tier; the stadium
0.75x / 1.6x at Low / High):

| Building | Real references | Site now (was) | Height now (was) |
|---|---|---|---|
| Opera and concert hall | Sydney Opera House 1.8 ha, sails 67 m; Walt Disney Concert Hall block 1.5 ha, 55 m; Elbphilharmonie ~1 ha | 1.2 ha (0.26) | sails to 67 m, podium to 7 m (30 m, 3 m) |
| Art museum | Tate Modern ~1.4 ha; a city art museum 0.5-1 ha, galleries 18-30 m | 0.7 ha (0.22) | 13-24 m by site (13 m) |
| Science museum | Science Museum London ~1.2 ha | 0.8 ha (0.26) | vault 9-20 m (9 m) |
| History museum | Natural History Museum London 1.7 ha, front range ~25 m | 0.8 ha (0.18) | 11-24 m (11 m) |
| Aquarium | Monterey Bay Aquarium ~1.2 ha of building | 0.6 ha (0.24) | as before |
| Convention centre | exhibition centres 1.5-10 ha, halls 20-30 m clear | 1.6 ha (0.32) | 13-26 m (13 m) |
| Cathedral | Notre-Dame 0.55 ha of church (128 x 48 m), vault 33 m, towers 69 m | 0.7 ha with its square (0.2) | walls 16-30 m, towers to ~68 m (34 m) |
| Casino resort | Las Vegas resorts 5-30 ha; a city casino hotel ~1 ha | 1.2 ha (0.36) | as before |
| House of culture | a fan of concert halls, ~0.4-0.6 ha | 0.5 ha (0.28) | as before |
| Stadium | pitch 105 x 68 m = 0.71 ha (FIFA); smallest real stadiums ~2 ha, 20-35 m to the rim | left at 0.24 ha (see Left) | rim rises with the bowl on a bigger site, to 16 / 28 / 40 m (6 / 12 / 20 m) |

The heights grow with the site (`grand_h` in `nd_procgen/src/buildings/attractions.rs`): a building
already standing on its old small site keeps its look and its lot; a new one or a rebuild asks for
the real site. The parks, zoo, pier, observatory and the architects' smaller pieces keep their sizes.

## Left

- [ ] (r31-island tried 1.4 ha: the example city generator's perfect city, the stadium game-day tests' towns and the site rule "a long thin strip" all refused it; those need room first) Stadium site size: a stadium's lot is 1,800-3,840 m² (`ServiceKind::Stadium.min_area`), but
  a football pitch alone is 105 x 68 m = 7,140 m² (FIFA / UEFA) and the smallest real stadiums
  cover ~2 ha. The bowl shrinks to fit the lot, so its pitch is a miniature (an ellipse about 50 x 37 m on
  a 60 x 60 m lot; 87 x 65 m even on the catalogue's 130 x 110 m one). Fixing it means a bigger `min_area` (a sim change to placement), Harvey's call.
- [ ] Power plant site areas: the plants are compressed to city plots (`nd_sim/src/power/plants.rs`
  `*_REFERENCE_AREA`: 40 MW of wind on 800 m², 400 MW nuclear on 1,500 m², 25 MW of solar on 600 m²).
  Real: a 40 MW wind farm covers several km², a 25 MW solar farm ~50 ha. The parts are real-sized
  small units (helical turbines 6 m across x 11 m on 18 m masts, real for ~10-50 kW vertical-axis
  machines; trackers with 4.4 m tables), so each plant is a scale model of its stated output. A sim
  balance question, not a mesh one.
- [ ] Nuclear cooling tower ~50 m: real natural-draught towers are 100-200 m tall on 80-120 m bases;
  one cannot fit the plant's lot (same cause as above).
