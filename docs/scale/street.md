# Scale pass 2026-11-30: streets and civil works (sc-street)

World units are metres: `nd_sim::roads::LANE_WIDTH` is 3.5 ("metres" in the
`Node::level` and `SIDEWALK` docs), and every mesh in `nd_procgen` is built in
the same units (a 1.8 m bench, a 2.4 m phone box).

How it was measured: `crates/nd_procgen/examples/scale_street_probe.rs`
builds each prop and prints its bounding box, prints the road cross-sections
from the sim, and for generated cities or saves (pass paths) prints the
headroom under every grade crossing (level difference less the deck drawn
under the upper way), the signal lamp heights and the platform lengths.
`scale_sim_day.rs` runs a save for game days and prints the before/after
numbers below.

## Items

Status: **fixed**, ok (inside the real range), **left** (see Left).

| Item | Real range (source) | Before | After | Code |
|---|---|---|---|---|
| Lane width, all road kinds | urban 3.0-3.5 (NACTO 3.0-3.3; RASt 3.25-3.5), arterial 3.3-3.6 (AASHTO), motorway 3.5-3.75 (RAA 3.5/3.75, UK 3.65) | 3.5 | ok | `nd_sim/src/roads/mod.rs` `LANE_WIDTH` |
| Kerb-to-kerb, 1+1 street | 2 lanes + 2 parking lanes 10.0-10.8 (NACTO 3.0 + 2.1-2.4) | 10.0 | ok | `half_width_spec` |
| Edge strip beside the outer lane ("shoulder") | parking lane 2.0-2.4 (NACTO); motorway hard shoulder 2.5-3.3 (RAA 2.5, AASHTO 3.0, UK 3.3) | 1.5 | **left** | `roads::SHOULDER` |
| Pavement | 1.8-4.5 (NACTO 2.4-3.6; Manual for Streets 2.0 min) | 3.2 | ok | `zoning::SIDEWALK` |
| Kerb upstand | 100-150 mm (UK 100-125, US 150) | 0.11 | ok | `depth::KERB_H - ASPHALT_Y` |
| Kerb width | 150-300 mm (EN 1343 granite kerbs) | 0.30 | ok | `street/kerb.rs` `KERB_W` |
| Kerb ramp slope | 1:12 max (ADA 2010 405.2, 406.1; UK Inclusive Mobility) | 1:9.4 (0.085 m drop over 0.8 m) | **1:12 (1.02 m)** | `street/kerb.rs` `CUT_RAMP` (drop `KERB_DROP` = 0.16 - 0.075) |
| Kerb ramp flares | 1:10 max (ADA 406.3) | 1:9.4 (0.8 m) | **1:10 (0.85 m)** | `CUT_FLARE` |
| Lip at a dropped kerb | flush (ADA 405.7, 406.2) to 6 mm (UK DfT dropped kerbs) | 25 mm | **left** | `KERB_LOW` (asphalt + 0.025) |
| Tactile pad depth | 0.8 uncontrolled, 1.2 controlled (UK DfT tactile guidance) | 0.8 | ok | `TACTILE_DEPTH` |
| Zebra | 2.4-5.0 wide, stripes 0.5-0.715 (TSRGD) | 2.4, 0.5/0.5 | ok | `walk::CROSSWALK_HALF`, `draw::zebra` |
| Stop line | 0.3-0.6 (MUTCD 3B.16) | 0.4 | ok | `draw_arm_marks` |
| Lane line widths | 0.10-0.15 normal, 0.25-0.30 wide (MUTCD 3A.05; RMS) | 0.14-0.18 | ok | `draw_carriageway` |
| Lane line dashes | town 3 m / 6 m (RMS), motorway 6 m / 12 m (RMS, Austrian BoMaVO 5), MUTCD 3 m / 9 m | 3 / 4 everywhere | **3 / 6, motorway 6 / 12** | `draw_carriageway` |
| Street lighting column | urban 4-10 m, city street 6-8 m, spacing about 3.5-4 x height staggered (EN 13201 practice) | 7 m, 28 m | ok | `STREET_LAMP_H` |
| Highway lighting column | 10-15 m (BS 5489-1; National Highways 10/12/15 m columns) | 9 m | **12 m** | `HIGHWAY_LAMP_H` |
| Lamp pole / lantern | pole 0.1-0.2 thick, post-top lantern 0.5-0.8 | 0.24-0.14, 0.66 | ok | `parts/site.rs` `lamp_post_world` |
| Overhead signal head clearance | housing bottom at least 15 ft (4.6 m) over the road, housing top at most 25.6 ft (7.8 m) (MUTCD 2009 4D.15) | 4.2 m | **bottom 5.2 m, top 6.3 m** (centre 5.75) | `street/signals.rs` `SIGNAL_HEAD_Y` |
| Signal mast-arm pole | 5.5-7.9 m (18-26 ft poles) | 5.6 m | **6.8 m** | `SIGNAL_POLE_H` |
| Signal head size | 12 in 3-section: 0.34 x 1.07 (ITE) | 0.35 x 1.1 | ok | `draw_signals` |
| Pedestrian head | bottom 2.1-3.0 m (MUTCD 4E.08) | 2.24 m | ok | `PED_HEAD_Y` |
| Zebra beacon | 2.1-3.1 m post, ~0.3 m globe (TSRGD) | 2.6 m, 0.3 | ok | `draw_midblock` |
| Level crossing lamps / boom | lamps ~2.3-3 m, boom ~1.0 m | 2.75 / 1.0 | ok | `crossing.rs` |
| Bench | seat 0.43-0.48, length 1.5-1.8, back 0.8-0.95 | 0.45, 1.8, 0.95 | ok | `props::bench` |
| Litter bin | 80-120 l round bins 0.45-0.6 across, 0.9-1.05 tall (makers' catalogues) | 0.74 x 1.10 | **0.54 x 0.97** | `props::bin` |
| Bollard | 0.8-1.0 tall, 0.1-0.3 thick | 0.9, 0.28 | ok | `bollard_world` |
| Bus stop flag | pole 2.5-3.2, flag 0.45-0.5 at 2.4-2.9 | 2.8, 0.5 at 2.6 | ok | `transit::bus_stops` |
| Bus shelter | 3-4 long, 1.2-1.8 deep, 2.4-2.7 high | 3.8 x 1.8 x 2.65 | ok | `transit::shelter` |
| Phone box | BT K6 0.91 x 0.91 x 2.5 | 1.0 x 1.0 x 2.45 | ok | `draw_furniture` |
| Kiosk | 1.2-2 wide, 2.2-2.6 tall | 1.2 x 0.8 x 2.3 | ok | `draw_furniture` |
| Wooden distribution pole | 35-40 ft poles set 10% + 2 ft: 8.9-10.4 m out of the ground; 40 ft class 4: 21 in top, 33.5 in at 6 ft (ANSI O5.1 classes) | 8.5 m, 0.32-0.24 thick | **8.9-10.4 m (seeded by position), 0.27-0.17** | `POLE_H` |
| Crossarm | 8 ft (2.4 m) three-wire arm | 1.6 | **2.4** (wires 1.0 m apart) | `CROSSARM` |
| LV span | 30-45 m urban | 32 | ok | `draw_furniture` |
| Pole transformer | 25-50 kVA can ~0.5-0.6 x 0.8-1.0 | 0.5 x 0.9 | ok (now 2 m under the arm) | `draw_furniture` |
| Highway barrier | New Jersey barrier 0.81 tall, 0.61 base | 0.8 x 0.4 | ok | `draw_hard_shoulders` |
| Car park stall / aisle | 2.4-2.7 x 4.8-5.5, aisle 6.0-7.3 (IStructE; ULI) | 2.5 x 5.0, 6.0 | ok | `nd_sim/src/parking_layout.rs`, `buildings/parking.rs` |
| Kerb parking slot | 6.0-7.3 (UK 6.0, NACTO 6.1-7.3) | 6.5 | ok | `world/cars/mod.rs` `KERB_PITCH` |
| Parked car offset | in a 2.0-2.4 parking lane | car 0.25-2.05 m from the kerb (0.55 m into the 3.5 m lane) | **left** (with the edge strip) | `cars/kerbs.rs` `kerb_pose` |
| Rail gauge | 1435 mm (standard gauge), rail head 72 mm (UIC 60) | 1.36 m (rails at +-0.72, 80 mm) | **1.435 m (+-0.7535, 72 mm)** | `parts/ground.rs` `RAIL_OFFSET` (also metro, level and path crossings, brick works sidings) |
| Sleepers | 2.6 long, 0.25 wide (EN 13230), 0.6-0.7 apart (NR 650 mm) | 2.5, 0.24, 0.7 | **2.6, 0.25, 0.65** | `SLEEPER` |
| Ballast bed top | sleeper + 0.3 shoulder each side (NR 300 mm; AREMA 150-300) | 3.0 | **3.2** | `BALLAST_TOP` |
| Track corridor / track centres | double track centres 4.0-5.0 | corridor 4.8 per track | ok | `roads::RAIL_HALF_WIDTH` |
| Platform height | 550 or 760 mm over the rail (TSI PRM); UK 915 | 0.57 over the rail (0.95 over ground) | ok | `buildings/rail.rs` `platform` |
| Platform edge from track centre | ~1.65 m for 550-760 mm platforms (EN 15273-3 / TSI PRM) | 2.5 m (1.07 m gap to the coach) | **1.65 m** | `PLATFORM_EDGE` |
| Station platform length | at least the train (NR RIS-7016-INS; TSI PRM); the game's train is 98.8 m | 70 m | **105 m where there is room** (sim): kept to the station's lot and its own track stub (24 m past each end), off the lots round it and off ways crossing the track at grade; never shorter than the lot (64 m). Harvey's big82 station: 70 -> 81 m | `nd_sim/src/rail/mod.rs` `STATION_PLATFORM`, `rail/facility.rs` `station_room` |
| Central / metro platform | train 98.8 m / metro train 67.6 m | 120 / 90 | ok | `CENTRAL_PLATFORM`, `metro::PLATFORM_LEN` |
| Platform canopy | ~3.5 m clear over the platform | 3.45 | ok | `platform` |
| Headroom under road decks | 4.5-5.3 (RAA 4.70; AASHTO 4.9 freeways; DMRB CD 127 5.03 maintained, 5.30 new) | 3.05 m (level difference 4.5 less the 1.4 m deck); measured 3.06 m under the highway on island33 | **5.0 m** (difference 6.45) at every crossing with a way laid or redrawn since; a crossing of two ways from an older save keeps its 4.5 m on load (`World::legacy_ways`), so existing cities do not change shape | `nd_sim/src/landscape/built_ground.rs` `HEADROOM`, `UNDERPASS_CLEARANCE`, `UNDERPASS_LEGACY`, `crossing_clearance` (sim) |
| Path bridge over the highway | footbridge 5.7 (CD 127) | 3.85 m (5.1 less the 1.2 m deck) | **5.8 m** (7.05 less the 1.2 m viaduct deck the raised path is drawn with; the 0.45 m deck is the junction footbridge's, never a way's) | `world/path_over.rs` `OVER_CLEARANCE` (from the above) |
| Interchange over-bridge | as above | 5.75 | ok | `world/interchange.rs` `OVER_CLEARANCE` |
| Footbridge | headroom 5.2-5.7, width 2.0+ (CD 353), riser 150-178 mm (ADK 150-170, IBC 178 max), guard 1.07-1.15 | 5.55, 2.2, 0.175, 1.1 | ok | `junctions::FOOTBRIDGE_*`, `footbridge.rs` |
| Road tunnel bore | clearance over the lanes 4.5-5.0+ | 5.3-6.1 at the lane edges | ok | `street/tunnel.rs` `bore_profile` |
| Bridge deck depth | span/depth: 0.040 L minimum for continuous concrete box beams (AASHTO LRFD 2.5.2.6.3) | 1.4 for 28 m spans (needs 1.12) | ok | `terrain/works.rs` `BRIDGE_DECK` |
| Viaduct deck depth | same rule: 42 m spans need 1.7 | 1.2 (good to 30 m) | **left** | `VIADUCT_DECK`, `pillars::DECK_DEPTH` |
| Bridge deck over water | small-craft clearance 4-6 m under the soffit | 7.0 (soffit 5.55) | ok | `landscape::BRIDGE_CLEARANCE` |
| Bridge piers | 1.5-3 thick | 2.2 | ok | `terrain/works.rs` `bridges` |
| Quay deck over water | small harbours 1.5-3 m | 1.8 | ok | `BANK_HEIGHT + 0.6` |
| Pontoon freeboard | 0.4-0.6 | 0.45 | ok | `terrain/docks.rs` `PONTOON_DECK` |
| Dock timber piles | 0.30-0.45 through (ASTM D25 round timber piles) | 0.70 | **0.44** | `terrain/works.rs` `DOCK_PILE_R` |
| Mooring bollards | 0.5-0.8 tall, 0.3-0.6 across | 0.6, 0.5-0.6 | ok | `port_docks` |
| Toll booth lane | 3.0-3.6 clear (FHWA toll plaza guidance) | 3.1 clear (4.0 less a 0.9 island) | ok | `toll.rs` |
| Toll island | 1.8-2.4 wide (FHWA) | 0.9 | **left** | `toll.rs` `islands` |
| Fire hydrants, street-name signs | not drawn in the game | - | - | - |

Counted: 62 items checked (the table's rows); 17 fixed (kerb ramps,
flares, lane dashes, highway lamps, signal heads, signal poles, litter bin, power
poles, crossarm, rail gauge, sleepers, ballast, platform edge, platform length,
road-deck headroom, path-bridge headroom, dock piles); 40 already right; 5 left.

Review fix-up (2026-11-30): the first pass read the dropped kerb's fall as
0.135 m; it is `KERB_DROP` = 0.16 - 0.075 = 0.085 m. So the old 0.8 m flare and
ramp were 1:9.4 (not 1:6), a 1:10 flare needs 0.85 m (not 1.35) and a 1:12 ramp
1.02 m (not 1.6). At 1.02 m the junction pads leave no bare ground
(`junction_corners_leave_no_bare_ground`, `steep_junctions_leave_no_gaps` pass).

## Sim change and its run

Two sim constants changed: `UNDERPASS_CLEARANCE` 4.5 -> 6.45 (the height the
game lifts a way at grade to clear another, and what the tool refuses and warns
under; `UNDERPASS_MIN` = 4.5 keeps drawing underpass decks for crossings players
set lower) and `STATION_PLATFORM` 70 -> 105.

Old saves keep their shape. The roads are laid again from the plan on load
and on every build, so the rule follows the ways: a save without the new
`World::legacy_ways` (`#[serde(default)]`) puts every road and roundabout of
the save in it on load; their pieces are laid with `Segment::full_headroom`
unset (`#[serde(default)]`, also unset in the old save's own network), and a
crossing of two such ways is lifted to `UNDERPASS_LEGACY` (4.5), as before. A
way the player lays, or an old one they redraw (implemented), gets the full
6.45 m. `GRADE_SEPARATION` (which ways meet at a junction) stays 4.5: it is
read on load too (walk graph, kerbside parking), so raising it would join ways
in existing cities. Instead the Road tool's 2 m steps (`nd_app::tools::step_level`,
also the whole-road, roundabout and point-height steps) go from +4 m straight to
+6.5 m (and -4 to -6.5), so no step lands where a way passes over another but
is refused; the refusals and warnings now say how far to go to clear (6.45 m:
the deck and 5 m of headroom), not to 4.5 m; the tooltip says the same.

Proof on copies of both cities (`nd_sim/examples/scale_load_shape.rs`, run on
main 99410c1e and on this branch; every node level and height, every segment's
bridge/viaduct/tunnel/ramp flag, every underpass and the built ground sampled
every 4 m along each way and 12 m to each side, compared line by line):

| | big82 main | big82 branch | island33 main | island33 branch |
|---|---|---|---|---|
| nodes / segments | 2428 / 2573 | 2428 / 2573 | 2040 / 2130 | 2040 / 2130 |
| bridges / viaducts / ramps | 305 / 271 / 140 | 305 / 271 / 140 | 689 / 194 / 121 | 689 / 194 / 121 |
| underpasses (under 6.4 m) | 4 (3) | 4 (3) | 4 (4) | 4 (4) |
| levels, flags, cuts, ground | | identical (files equal) | | identical (files equal) |
| station platform | 70 m | 81 m | (no station) | |

The reviewed version (6.45 m for every crossing) changed big82 on load: 307
bridges and 273 viaducts, 0 low underpasses, highway nodes lifted up to 12.7 m.

One game day on a copy of Harvey's big city (`big82.ron`, day 82 00:00 to
day 83 00:00, `scale_sim_day`, mock mind):

| | before | after |
|---|---|---|
| population | 17060 -> 17223 | 17060 -> 17223 |
| treasury | 5,388,568 -> 5,462,006 | 5,388,568 -> 5,462,006 |
| buildings | 2396 -> 2452 | 2396 -> 2452 |
| car trips (day) | 1663 | 1663 |
| walk / bus trips | 31668 / 1061 | 31668 / 1061 |
| trains out | 4 | 4 |
| crossings under 4.5 m headroom | 4 (lowest 3.65) | 2 (lowest 3.91, both levels the player set) |
| station platform | 70 m | 105 m |

The island city copy (`island33.ron`) on load: 4 crossings under 4.5 m
(the highway over two streets, 3.06 m) before, none after (lowest 4.54 m,
a street over a street at levels the player set).

## Shots

`Q:/BUILD_CACHE/Heifung_District/shots/sc-street/` (see the list there:
`*_before.png` and `*_after.png` pairs). Review fix-up shots (main build vs this
branch) in `fixup/`: the zebra's kerb cut and flares, junction kerbs, signals,
the big82 station platform from above and at its end, and the old underpasses of
both cities, unchanged.

## For other lanes

- **sc-nature**: street trees are planted by `street/draw.rs` `draw_furniture`
  at 3.0-4.5 m tall with 2.8-4.0 m crowns (`climate::climate_tree`): young
  stock, not mature trees. Species heights belong to the nature pass; the
  numbers are at that call.
- **sc-vehicles**: the rail vehicles' wheels (`nd_app/src/render/materials.rs`
  `rail_wheels`) reach down to y 0.15 while the rail tops are at 0.38 (they sink
  through the rails); the coach floor is about 0.8 over the ground, the platform
  0.95. Coaches are 2.8-2.86 m wide (fine against the new 1.65 m platform edge).
- **sc-buildings**: fences and railings (`buildings/kit/fences.rs`,
  `hk::railing`, `park::railing`) take their heights from each style.

## Left

- The dropped kerb keeps a 25 mm lip (`KERB_LOW` = asphalt + 0.025); ADA asks it
  flush and UK guidance 6 mm at most. Lowering it moves the gutter line the
  crossing's paint and tactile pad sit on.
- Old cities keep crossings with 3.05 m under the deck until the player redraws
  one of the two ways (`legacy_ways`); Harvey may want a button to bring a whole
  city up to 5 m (it reshapes embankments and turns some ramps into viaducts).
- The Central Station's and the freight yards' platforms are not kept off their
  neighbours like a station's (their lots, 150 m and 110 m, are longer than the
  platforms, so they only overhang where the straight run shifts them).

- The road cross-section: lanes 3.5 m plus a 1.5 m edge strip on every street.
  Kerb to kerb is right for a two-lane street with parking (10 m), but the
  split is not: a parking lane is 2.0-2.4 m, so parked cars stand 0.55 m into the
  moving lane, and a motorway's hard shoulder is 2.5-3.3 m, not 1.5. The fix
  changes `LANE_WIDTH`/`SHOULDER` or gives motorways their own shoulder, which
  moves lanes, parcels and junction geometry in every save; it wants its own
  change and a long before/after run.
- Viaduct decks are 1.2 m deep (`VIADUCT_DECK`, and `pillars::DECK_DEPTH` for
  headroom under them): right for spans to 30 m, but columns may be 42 m apart
  (`PILLAR_MAX_SPAN`), where AASHTO's 0.040 L asks 1.7 m. Deepening the render
  deck needs the sim's `DECK_DEPTH` (buildings under decks) to follow.
- Toll booth islands are 0.9 m wide (FHWA 1.8-2.4 m) with 0.85 m deep kiosks.
- The ramp from a station hall to the platform (`buildings/rail.rs`, 0.9 m
  up over whatever the lot leaves) is not checked against 1:12.
