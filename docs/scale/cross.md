# Scale pass: where the lanes meet (sc-cross, 2026-11-30)

Harvey's rule: every size is real and has a source; where reality has a range, the range. This lane fixes the
mismatches the independent cross-lane check found between the five scale lanes (`runs/sc-cross/review_findings.md`),
and the minor items the sc-vehicles and sc-buildings reviewers left. Trees, people, kerbs, platforms and road
clearances belong to the lanes still being fixed and are not touched here.

## Fixed

| Item | Real reference (source) | Before | After | Code |
|---|---|---|---|---|
| Rail-yard gantry | Rail-mounted gantry stacking 1 over 4: 15.2-15.3 m under the spreader, 1 over 5 about 18.2 m (Liebherr RTG/RMG data sheets; SANY RMG 15.3 / 18.2 m), girder and trolley above that. Same job as the container-yard gantry (17.5 m girder, sc-buildings) | Runway beams 11.4 m, bridge 12.05 m: 6 m lower than the other yard crane in the same city | Runway 16.85 m, bridge girder 17.5 m, the same as the container yard | `buildings/rail.rs` `YARD_RUNWAY_Y` (used by `render/freight.rs`) |
| Container-yard gantry comment | The 15.2 m figure is 1-over-4 high-cube (2.9 m) boxes; the game's boxes are 2.59 m (reviewer) | Cited "15.2-18 m for one over four" | Cited range split into 1-over-4 (15.2-15.3) and 1-over-5 (18.2); height unchanged | `buildings/industrial.rs` |
| Low-floor bus doors | Class I low-floor entrance 320-360 mm over the road, no step (UNECE R107 practice; Citaro 320 mm, Lion's City 340 mm) | Door bottom 0.55 m over a 0.42 m step | Door from 0.34 m, no step; glass from 0.48 m | `vehicle_near_heavy.rs` `bus` |
| Quay crane rail gauge | Feeder / Panamax STS cranes run on 15-19 m (Liebherr STS data sheet 2026); big ones 30.48 m (100 ft, Liftech crane data tables) | 12 m between the rails | 15.25 m, widened in 0.25 m steps up to 19 m where a landside leg would stand in a container stack. Seaward rail stays 3 m in from the quay edge under the boom hinge, so the boom and the sim's crane are unchanged | `buildings/waterworks.rs` `QUAY_CRANE_GAUGE`, `shipping_port` |
| Straddle carrier width | 1-over-3 straddle carrier 4.87 m wide overall with its cab, 10.3 m long (Konecranes Noell technical document; CMPort 4.87 x 10.3 m); 3.5 m clear inside (Kalmar data sheet) | 6.0 m: the cab hung 1.6 m outside the legs | 4.70 m (probe), 10.30 m long, 3.55 m clear inside; the cab sits between the box and the leg's outer face | `vehicles.rs` `straddle_carrier_mesh` |
| Freighter draught | 1500 dwt, 76 m coaster draws 3.9 m (Namikata 1500 dwt general cargo ship); CC1700 river-sea design 3.4 m; bigger coasters about 5 m | Keel 1.5 m under the waterline | 4.0 m (`FREIGHTER_DRAUGHT`); the drawn river bed is at most 4.7 m deep (`landscape/raster.rs`), so the keel stays above it. Deck still 2.5 m up | `terrain/docks.rs` `freighter_hull_mesh` |
| Airliner nacelles | CFM56-5B fan 1.73 m (68.3 in, CFM), nacelle about 2.0 m; GEnx-1B fan 2.82 m (111 in, GE), nacelle about 3.3 m; CF34-8E fan 1.32 m (52 in), nacelle about 1.6 m | A320 1.42 m, 787-9 2.42 m, E175 1.08 m (a share of the fuselage, shrunk with it) | 2.0, 3.3, 1.6 m; slung at least 0.55 m off the apron (the 787's would have gone through it) | `render/airport.rs` `plane_geometry` |
| Tower crane mast | 1.6-2.0 m square (Potain MC 85, Liebherr EC-H; vehicles.md's own row) | 1.5 m | 1.7 m across the legs; [r25-art] 1.75 m in 3 m sections, tied to the frame from 22 m every 18 m once over 45 m free-standing, on every site (megablock, league tower and airfield cranes were boxes) | `buildings/crane.rs` `TowerCrane` |
| Hillside steps, Mid | A building of N floors is N floors tall (CTBUH) | Mid drew 2 floors a tier whatever the floors (6 or 8 for 5-9; a 6-floor one 25.5 m) | Every form: tier t tops out at its rounded-up share of the floors, so the top tier has the sim's floors | `buildings/dense.rs` `hillside_steps` |
| Neon tower, Low | same | 3-4 floors on 1-2 floor lots (13.5 m roof for 2 floors) | The sim's floors (1-4) | `dense.rs` `neon_tower` |
| Sky villa | same | A floor more than the sim's on a big lot | The sim's floors (1-4) | `skyline.rs` |
| Sky slab | same | At least 8 floors (more on a big site) whatever the sim's | The sim's floors (2-16) at the slab's own 3.0 m (Modulor 2.26 m rooms plus the slab), on its 7 m pilotis | `architects.rs` `sky_slab` |
| Roof stair housings | One stair housing a roof; two where the plate needs a second escape stair (IBC 1006.3.4: one exit above the first storey only up to 4 flats a storey, taken as 600 m2 of plate) | Up to a third of the roof gear, overlapping each other and the plant | At most 1 (2 over 600 m2), 8 m apart, clear of the gear placed before, and no gear placed on them after | `parts/roofs.rs` `roof_gear` |

## Sim fixes

| Item | Real reference | Before | After | Code |
|---|---|---|---|---|
| Ships and boats under road bridges | Clearance has to exceed the vessel's air draft (CEMT inland classes 5.25-9.1 m; sailing yachts and coasters need more, which is why harbour bridges open) | No check. In a game copy (`island33`, one day, probe `bridge_air_draft_probe`): all 6 freighters, 24 of 35 ferries, all 12 car ferries, 6 of 16 sailing yachts, 8 of 16 fishing boats passed under decks with 5.6 m of room (7.0 m `BRIDGE_CLEARANCE` less the 1.4 m deck). In `big82` nothing passed under a bridge | Each kind has its drawn air draft (`ShipKind::air_draft`, `BoatKind::air_draft`; freighter 10.3, ferry 7.1, car ferry 14.2, trawler 8.8, sailboat 11.2, motor yacht 7.8, runabout 1.3, jet ski 2.0 m). `World::low_bridge_on(path, air_draft)` finds the first deck too low. Private boats (marina and home moorings) only take trips their air draft clears: a spot beyond a low bridge is not chosen, and a trip that would pass under one is not made. A freighter leaves by another way out (another map edge) when the nearest one runs under a low bridge | `world/water/bridges.rs`, `world/boats.rs` `plan_boat_trip`, `world/water/ships.rs` `dispatch_ships`; test `low_bridges_stop_tall_vessels_only` |
| AI cars yielding to the player's car | The sim's body runs back from `s` (its nose) | The gap took half the car's length more off, as if `s` were the middle (cars stopped 2.25-9 m early) | Gap from the nose | `traffic/player.rs` |
| Donut and ring stunt cars | The show places the car's middle on its circle | Drawn half a length back (2.25 m off the circle and its tyre marks) | Drawn where the show puts them | `traffic/vehicle.rs` `body_pose_at` (render only) |

## Left (needs Harvey)

- **Big ships under low bridges.** Ferries (all kinds) and freighters with no clear way out still pass under 5.6 m decks;
  in island33 every freighter does. The real choices each change existing cities, so they are Harvey's call:
  1. opening spans (bascule or swing) on road bridges over a ship route, with the road closed while a ship passes
     (sim: close the bridge's lanes like a level crossing; render: a lifting leaf), the usual answer in harbour cities;
  2. higher fixed bridges over ship routes (a 10.3 m freighter needs about 12 m of room, so a deck 13.4 m up with
     ramps 3-4 x longer), which reshapes the roads on load;
  3. no ship service where the only way out is under a low bridge (island33 would lose its port).
  Emergency boats (fireboat 9.6 m) and works barges (7.6 m) are also not checked yet: limiting them changes cover.
- **Manoeuvre scene zone (sc-vehicles reviewer, `traffic/scene.rs`).** Still centred on `pos`, the front, so the
  zone other drivers steer round stands half a length ahead of the tow truck they see. Centring it on the body's
  middle was tried: over demo seeds 1-8 (`demo_sweep`) the town grew 6.6% bigger (population about 3,780 -> 4,030),
  fewer businesses shut (42.2 -> 39.4) and days 18-20 unemployment rose 7.8% -> 11.3% (more people for the same
  jobs), and `demo_city`'s "under 8% on some day" check failed (8.3%). A real fix that moves the whole demo that much
  is Harvey's call (and the test's threshold with it), so the code is unchanged and says so.
- **Pickups vs car-park bays (note only).** Pickups are 5.34 m and the Cybertruck 5.72 m; the bays are 2.5 x 5.0 m
  (`parking_layout.rs`). Real bays are 4.8-5.5 m (UK IStructE 4.8, US 18 ft = 5.5 m), and full-size pickups overhang
  real bays too. No change.
- The rows in `docs/scale/vehicles.md` and `docs/scale/buildings.md` that were marked right/OK while outside their
  own range are now listed as outside, with the gap (sedan wheelbase, Cybertruck, mixer drum, air taxi, pushback tug,
  turboprop; single garage, loading doors, train shed, fire station door height).
- Nacelle lengths stay at 2.2 nacelle diameters (4.4 m on the A320, 7.3 m on the 787): not checked against a source.

## Sim before / after

One game day from each copy (`scale_cross_day`, base 99410c1e vs this branch; `runs/sc-cross/day_runs.txt`).
The sim changes are the leisure-boat bridge check, the freighter's way out and the player-yield gap (no player car
in a headless run). The first "after" rows below were run with the manoeuvre scene-zone change, since taken out;
the "final" rows are the branch as committed.

| City | Build | Population | Treasury | Trips car / bus / taxi / walk / bike | Boat trips | Ships out (car ferry, ferry, freighter) | Ferry riders |
|---|---|---|---|---|---|---|---|
| big82 | before | 17,185 | 5,460,472 | 1,647 / 1,248 / 124 / 31,434 / 40,311 | 1 | 0, 0, 4 | 0 |
| big82 | after | 17,224 | 5,463,510 | 1,682 / 1,105 / 145 / 31,477 / 40,193 | 1 | 0, 0, 4 | 0 |
| island33 | before | 12,228 | 1,401,504 | 778 / 111 / 259 / 17,769 / 37,594 | 51 | 12, 35, 6 | 8,940 |
| island33 | after | 12,265 | 1,401,364 | 778 / 111 / 259 / 17,769 / 37,594 | 51 | 11, 35, 6 | 8,631 |
| big82 | final | 17,185 | 5,460,472 | 1,647 / 1,248 / 124 / 31,434 / 40,311 | 1 | 0, 0, 4 | 0 |
| island33 | final | 12,228 | 1,401,504 | 778 / 111 / 259 / 17,769 / 37,594 | 51 | 12, 35, 6 | 8,940 |

The final branch matches the base on every figure in both cities after a day (the world hashes differ: the yachts'
routes). The "after" rows' changes (big82 buses -11%, island33 one car ferry fewer) came from the scene-zone change,
now taken out (Left). In island33 the `bridge_air_draft_probe` on the branch: sailing yachts seen 16 -> 13, under a
bridge 6 -> 0; runabouts, jet skis and small fishing boats (1.3-2.7 m) still pass under the 5.6 m decks, which they
clear; the freighters (6 of 6), ferries (25 of 35) and car ferries (9 of 11) still go under (Left). Boat trips stay
51: the yachts sail elsewhere. With the scene-zone change out, `demo_city` passes again
(it was 8.3% against its 8% check with the change).

## Shots

`Q:/BUILD_CACHE/Heifung_District/shots/sc-cross/` (`*_before.png` from the base exe, `*_after.png` from this branch,
same camera): `island33_port_crane*` and `island33_port_low*` (quay crane gauge, the narrower straddle carrier),
`island33_freight_yard*` and `big82_freight_yard*` (the rail-yard gantry at 17.5 m), `big82_port*`. The bus doors
and the nacelles are not shot: neither city has an airport, and no bus was framed at street level.
