# The road pipeline, 2026-12-05 (r30-roads, refactor Step 4)

Harvey asked (PT31-29 note) for a map of every function that runs when a road
is planned (each pointer move while drawing, each Edit drag, Enter) and when it
is implemented, with the time each step takes on DC2 at day 68 (27,143 people,
3,431 buildings, 4,031 lots, 6,032 road pieces), and for the places that snap,
join, cut, re-lay or reroute roads more than once.

Times: `examples/check_timing.rs` with `--features probes,profile` on a copy of
`dc2_d68.ron`, two roads drawn (a short street off a built street), on main's
code as this branch found it (`timing_before.txt` in
`Q:/BUILD_CACHE/Heifung_District/runs/r30-roads`). [fix pass 2026-12-06] The
drawing side (section 1) is timed by `r30_rings_probe --draw` on the same
save (six of its roads drawn again as new ones, from a 2-point street to the
193-point highway, median of 5 runs each; `draw_timing_fix.txt` in the runs
folder). The meshes the app builds from it (`road_preview_laid`,
`generate_street` for the road alone) are app side and not in these numbers.
The machine was shared with four other lanes, so a number is good to about
20%. "x2" is two calls. App-side steps (meshes, egui) are not in the sim's
profiler; their numbers are from the refactor review where it has them.

## 1. While drawing (every pointer move that changes the road)

The Road tool's hologram (`render/holo.rs sync_draw_hologram`), regenerated
when the pointer moves a quarter metre or more.

| Function | File | When | ms on DC2 | Duplicate of |
|---|---|---|---|---|
| `ToolState::road_snap_level` -> `RoadNetwork::snap_point_level` / `pavement_snap` / `grounds_snap` | nd_app tools/state.rs, nd_sim roads/build.rs | each point and the pointer | < 0.1 | the build's `end_target` (same radius since r30, `POINT_PICK_RADIUS = END_SNAP_RADIUS`; the tool's reach adds the road's half width because it puts the point on the centre line) |
| `World::plan_road_laid` (corner rounding, curve sampling, `road_grade_warnings`, `road_refusal`, and the road laid once with `lay_preview`; its pockets judged on that network, `traps_made_in`) | world/plan/draw.rs, roads/rules.rs, project_check.rs | each move | 2.2 mean, 4.4 max (the 193-point highway) | one place since Step 3; [fix pass] the pockets were a second laying on a clone (`road_traps`): gone |
| of it: `World::lay_preview` -> `lay_way` (clones the network: 0.7 ms; ring cut, `pin_ring_join`, the build's laying steps, `weld_close_street_nodes_from` the new nodes) | world/plan/lay.rs | each move, and per planned road shown | 1.3 mean, 3.4 max; the weld of the whole network was 0.5, of the new nodes about 0 | **was** `ease_ramp_way` + `as_built` in holo.rs and procgen preview.rs: removed |
| `steep_legs`, `road_pillar_plan_replacing`, `road_takes`, `structures_in_way` | roads/rules.rs, world/pillars.rs, project_check.rs | each move | < 0.1, < 0.1, 0.5 (2.7 max), 0.1 | `road_takes` is the old estimate of what comes down (r25-keep (1)); the trial says what really does |
| `nd_procgen::preview::road_preview_laid` (the `LaidPreview` network handed on: no clone; a mini network of the road's pieces, `generate_street`) | nd_procgen preview.rs | each move | app side, not measured | [fix pass] was `road_preview_with`, a third laying on its own clone (1.2 ms on DC2); `road_preview_with` is kept for a road that could not be laid |
| `sync_hill_offer` -> `hill_route_along`, `hill_tunnel` | holo.rs, world/hills | after the pointer rests 0.18 s | a few to tens of ms (r19-hills) | - |

## 2. Enter (the road goes into the project) and the plan check

| Function | File | When | ms on DC2 | Duplicate of |
|---|---|---|---|---|
| `World::add_gesture` -> `plan_changed` | world/plan/projects.rs | Enter | 1 | - |
| `PlanCheck` (app) -> `World::active_trial` -> `trial_of`: `exact_copy` | world/plan/project_check.rs | off the frame after the debounce | 43-48 (`check.copy`) | - |
| `implement_now(trial = true)`: `conflict_warnings` | project_check.rs | in the trial | < 1 | - |
| `mend_curves_through_laid` -> **`lay_roads`** (all 496 ways) | world/plan/joints.rs, lay.rs | in the trial | 54-66 (`impl.mend_curves`; `lr_add_polyline` 103-122 over the whole check) | re-lay #1 |
| `traps()` before | roads/traps.rs | in the trial | 1 | - |
| `rebuild_from_master_laid(trial)`: `same_layout`, `mark_bridges`, `rebuild_road_components`, `streets.update`, `place_pillars`, `lots_to_hold` (3), `build_lots_from_parcels` (37-222: `cut.recut` 1-180, `rc.region` 1-142), `grade_lots` (2), `mark_shore_lots` (3-4) | world/plan/rebuild.rs | in the trial, stops after the lots | about 50-260 | - |
| `check_with` (blocks, lost, pillar gaps, zoning effects) | project_check.rs | after the trial | < 5 | - |
| The plan holograms: `sync_plan_holograms` -> `hologram` per planned road (section 1 per road) | holo.rs | on each plan or road version | per road as in section 1 | - |

Whole check on DC2: 1,256 and 1,408 ms (two roads). The trial is the
implement (Step 1): accepting it costs nothing more when nothing changed.

## 3. Implement (`try_implement` -> `accept_trial`, else `implement_now(false)`)

| Function | File | When | ms on DC2 | Duplicate of |
|---|---|---|---|---|
| `mend_curves_through_laid` -> `lay_roads` | joints.rs | implement | 54-66 | re-lay #1 (its laying is handed to the rebuild when it mends nothing, else the rebuild lays again: re-lay #1b) |
| `rebuild_from_master_laid(false)`: the trial's steps above, then | rebuild.rs | implement | 912-1,019 in all (`rebuild`) | - |
| - `remap_lot_keys` | rebuild.rs | | 3-4 (`rb.remap`) | one of the ~10 re-anchor-by-position systems (review #3, #27) |
| - `settle_city_ground`, `rebuild_ground` (`gb.build` 242-301, `gb.grade` 123-140, `gb.natural` 16-22) | water/heights.rs | | 248-301 (`rb.ground`) | whole-map regrade on any road change (performance pass) |
| - `charge_bridges` | | | < 1 | - |
| - `remap_kerb_slots`, `carry_traffic` -> `traffic.rebuild_carrying` (lanes, lane paths, signals, the route caches built afresh), `apply_tolls`, `apply_road_wear`, stranded cars | rebuild.rs, traffic/remap.rs | roads changed | 215-251 (`rb.traffic`) | lanes rebuilt for the whole city, not the pieces that changed (review #3, Step 6.3 RoadDiff) |
| - `clear_trains`, `resnap_bus_stops` (`BusStop::snap` by position) | rebuild.rs | roads changed | < 1 | a position snap of its own (bus stops) |
| - `refresh_kerbs` | | | 1 | - |
| - `refresh_rail_links`, `refresh_port_links`, `refresh_airport_links` | | | 3-5 (`rb.links`) | - |
| - `rebuild_walk` -> `build_walk_graph` (340-402), `walk_route_index` (34-44), `closed_ways::reroute_off_closed_ways` (194-239) | world/mod.rs, walk/, closed_ways.rs | | 357-425 (`rb.walk`) + 194-239 | the walk graph is built whole; `reanchor_crossing_rules` may build it a **second** time |
| - `reanchor_crossing_rules` (+ `build_walk_graph` again) | | roads changed and a rule moved | 0 or ~340 | duplicate walk-graph build |
| - `move_camps_on`, `refresh_coverage`, `settle_path_links` | | | 0-2 | - |
| `mend_junctions` -> **`lay_roads`** again, `same_geometry` | joints.rs | implement, after the rebuild | 94-117 (`impl.mend_junctions`) | re-lay #2: edits the master after the build (geometry neutral) |
| `apply_industry_strokes`, `traps()` after | | | 1 | - |
| ETA cache (`world/cars/eta.rs`) | | next ETA asked | keyed on lane count only (review #16) | stale after edits: Traffic lane |
| Street meshes (`render/streets.rs`) | nd_app | `RoadsChanged` | ~350 on day 81 (review #18) | every street redrawn |
| Ground and lot meshes | nd_app | `roads.version` | not measured | - |

Whole implement on DC2: 1,175-1,291 ms. Two ticks after it: 304 ms against
276 ms as loaded (walkers re-plan round the changed streets).

An Edit drag (`check_timing` "drag"): 1,175-1,220 ms per frame on DC2, each
frame a full trial rebuild in this probe (the game debounces it since
r28-plancheck: the drag frame shows only the laid preview).

## 4. Places that snap, join, cut, re-lay or reroute roads

| Rule | Where | Notes |
|---|---|---|
| **Snap** an end onto a road | `RoadNetwork::end_target` (node within `SNAP_RADIUS` 5 m, a way within `END_SNAP_RADIUS` 9 m, level first) | the build's one rule; `as_built`, `end_landing_at`, `path_end_join` call it |
| Snap a drawn point | `snap_point_level`, `snap_point_kind`, `pavement_snap`, `grounds_snap` (tool) | **merged the radius**: 8 m -> `END_SNAP_RADIUS` (r30). Still its own function (reach = half width + radius): it puts the point on the centre line, where `end_target` finds it at 0 m |
| Snap an inner vertex | `get_or_add_node_kind` (`SNAP_RADIUS`, `SNAP_EXACT` 1 m) | build only |
| Join ends after laying | `weld_close_street_nodes` (once, after every way), `weld_own_ends` | in `lay_roads` and `lay_preview` |
| Join arms to a ring | `layout_rings_levels` (ring vertices at the joins, `RING_JOIN_MERGE` 8 m, arm ends moved onto them) | **PT31-29 bug here** (fixed in 4b): ends of roads that did not meet the ring were moved too |
| Join at a ring in a preview | `RoadNetwork::pin_ring_join` (new, r30) | the preview does not lay the ring again; pins the end where the rebuild puts the ring's vertex |
| Joint points (Edit tool) | `joints.rs` `JOINT_SAME` 0.5 m, `THROUGH_REACH` 0.75 m | reads control points: why `mend_junctions` edits the plan |
| **Cut** | ring `clip` (older roads inside a ring), `split_at_water`, `split_segment`, `Gesture::cut_out` (Bulldoze), `parcels` recut | distinct jobs; no duplicate found |
| **Re-lay** the plan | `lay_roads` in: `mend_curves_through_laid`, `rebuild_from_master_laid` (when mend_curves changed the plan), `mend_junctions` (check), `relay_roads_after_load` (only when `LAYING_RULES` rose), `fill_road_ways` (old saves), the migrations guard test | implement lays the whole plan 2-3 times (performance pass: make `mend_junctions` a pure function of the laid network and skip its re-lay; `mend_curves` before the lay) |
| Lay one road | `lay_way` (build and previews), `road_traps` (clone + `add_polyline_levels`), `road_preview_with` (clone + `add_polyline_use`) | the last two are the left duplicates (section 1) |
| **Reroute** | `carry_traffic` (`rebuild_carrying`), `resume_through_car`, `strand_car`, `closed_ways::reroute_off_closed_ways` (walkers), route caches rebuilt with the lanes, ETA cache (stale, #16) | each re-finds its things by position (review #3) |
| Re-anchor by position | `anchor_lane_use` (arrows), `remap_lot_keys`, `remap_kerb_slots`, `resnap_bus_stops`, `resettle_takeover` and `resettle_moto` (r44), `reanchor_crossing_rules`, `road_select::keep_on_rebuild` (app) | Step 6 (stable ids) |

## 5. Fixed in this lane (r30-roads, Step 4)

- `lay_way` (world/plan/lay.rs): the one laying function. `lay_roads` lays the
  plan through it; `World::lay_preview` lays one road through it into the city
  as it stands (the holograms of the road being drawn, of a project's roads, of
  the interchange preset and of the way up the hill).
- Removed: the hologram's own `ease_ramp_way` + `as_built`, procgen
  preview's own `ease_ramp_way`, and `roads::ease_ramp_way` itself.
- One snap radius (`POINT_PICK_RADIUS = END_SNAP_RADIUS`, 9 m).
- Bulldoze draws the pieces built for the road (`World::road_piece_lines`),
  not the line drawn.
- PT31-29 and flag 31's jump: a ring moved the end of every road lying on its
  circle onto its nearest join, also of roads that did not meet the ring (a
  road with any point above or below the ground passes a ring at grade by):
  Garden Avenue (DC2, an underpass at its start) jumped 232 m to Ferreira
  Boulevard's join and was built across all three rings. Fixed in
  `layout_rings_levels`, `LAYING_RULES` 2. Cities laid by the old rule keep
  their roads as built (save migration 14 `keep_ring_moved_ends` puts such an
  end in the plan where it was built: 8 ends on DC2 d63, 9 on d68, 4 on big82,
  15 on blas62; relaying them as drawn pulled down 24 buildings on DC2 d68,
  the Neon Fire Station among them).
- Preview against build for every road of the saves drawn again now
  (`r30_rings_probe --all`). [fix pass 2026-12-06, corrected] The totals
  counted the roundabouts, which the check does not compare: of the roads
  themselves, DC2 d68 206 of 216 within 1.5 m (10 not), d63 178 of 189 (11),
  big82 163 of 167 (4), blas62 161 of 166 (5); 30 roads in all, every one
  listed with its gap in the probe's `KNOWN` table, and
  `r30_rings_probe --all --expect <saves>` fails on any other road or on one
  of these grown worse (the regression check; the repo's own legacy town and
  the demo are the unit test `the_preview_of_every_road_is_the_road_built`).
  The 30: ends of arms within `RING_JOIN_MERGE` of another arm's join (2-11
  m: the preview pins to the nearest join, the rebuild to the one the angle
  order keeps; DC2 roads 81-90, 122, 339, blas62 24, 39, 50, big82 123, 253),
  big82 road 167 (the preview runs 29.6 m past the built road's end at
  (-397,328), 62 m shown against 43 m built), big82 road 292 (96 m) and
  blas62 roads 239 and 274 (13-18 m: the build runs on 64-80 m past the
  preview). Not looked into: Step 4 stays open for them.
- [second fix pass 2026-12-06] Harvey's answers: PT31-29 "keep + list
  them", old decks "keep". Save migration 14 (`keep_ring_moved_ends`) and
  `legacy_decks` are gone. One set, `World::legacy_ways` (`plan::LaidBy`): each
  way laid by older rules with the rules it was laid by and, laid before
  `RULES_R30`, each ring end the old rule built elsewhere (as drawn, as built).
  `Plan::built_roads_levels_by` / `layout_rings_kept` lay such an end where it
  was built (the ring keeps a join there), the gesture keeps the end as
  drawn, and the load lists them (`LoadReport::ring_kept`).
- [second fix pass] One ring-join rule: `Ring::placed_joins` +
  `Ring::nearest_join`, used by the layout (`layout_rings_with`, through
  `Ring::polyline`) and by the preview (`RoadNetwork::pin_ring_join`, which
  merges the new end with the ring's joins as the layout would).
- [second fix pass] The preview counts the pieces a road splits itself
  (`RoadNetwork::live_pieces_of`): big82 road 292 and blas62 roads 239 and 274
  ("built 64-211 m beyond the preview") were looped paths built exactly as
  drawn whose preview left out the first stretch.
- [second fix pass] Preview == build over the regression saves: DC2 d68 208
  of 216, d63 181 of 189, big82 164 of 167, blas62 166 of 166; 19 known
  exceptions left (30 before), listed in the probe's `KNOWN` with why.
- Not done, so Step 4 is partly done: `mend_curves` and `mend_junctions` still
  edit the plan after the build (section 6.1).

## 6. Left for the performance pass

1. Implement lays the whole plan two or three times (`mend_curves`, the
   rebuild when mend_curves changed something, `mend_junctions`): about
   150-230 ms on DC2. Make `mend_junctions` a reading of the laid network
   (no second lay); move the mends inside `lay_roads` so the plan is never
   edited after the build (needs the Edit tool's joints to read the network:
   Step 6).
2. ~~The hologram lays the road three times per pointer move~~ [fix pass
   2026-12-06] once now (`plan_road_laid` hands its `LaidPreview` to the
   rules and to the mesh): about 2.2 ms a move on DC2 where it was about 3.7
   (three clones and layings). Left: `sync_plan_holograms` and the
   interchange preset still lay each planned road on its own copy (1.3 ms
   each, about 10 ms for an 8-road interchange); one copy per frame for all
   of them needs the roads laid together, which the trial already does.
7. Enter (the road into a project) runs the trial check: about 1.2 s on
   DC2 (1.19 mean, 1.66 max over six roads), the rebuild of section 3 on a
   copy. It is the biggest cost of drawing.
3. `rebuild_ground` regrades the whole map (250-300 ms) and the walk graph is
   built whole (340-400 ms, twice when crossing rules move) on any road change.
4. `carry_traffic` rebuilds every lane (215-250 ms); Step 6.3's RoadDiff.
5. `reroute_off_closed_ways` (195-240 ms) on every implement.
6. Street meshes redrawn whole (review #18).

## 7. r32-edit (refactor Step 6.1 + 6.3), 2026-12-07

- Laying: a node grid (`roads/index.rs`) for the snaps and the
  through-a-node test, and the ring/slip-road flags worked out only for the
  pieces a laying touched (`classify`; the full pass is `classify_all`).
  DC2 d68: 152 -> 45 ms a lay; mend_curves 81 -> 29 ms, mend_junctions
  137 -> 80 ms. Pure refactor (fingerprints after implement unchanged).
- `RoadDiff {added, removed, reshaped}` (`roads/diff.rs`) from every
  implement that changes roads, left on the new network
  (`RoadNetwork::changed`).
- Consumers: the closed-ways reroute judges only walkers with a leg where
  the walk graph (`walk_changes`) or the roads changed (300-380 -> 176 ms;
  behaviour change, see todo); the cars are carried with a lane grid and
  one map from old to new lanes (339 -> 145-164 ms; pure refactor); a
  zoning-only implement keeps `roads.version` (the street meshes stay; the
  terrain and scrub follow `ground.version()`).
- Section 3 now, one new street on DC2 d68: implement 1,660 -> 1,284 ms,
  Enter 1,949 -> 1,593 ms (`check_timing` ND_KINDS=1; all kinds in todo.md).
- Still whole-city: the ground regrade (~340 ms), the walk graph build
  (~160 ms) and its route index (~50 ms), the lane network (~45 ms), the
  routes of cars over the edited street (~135 ms), mend_junctions' check
  lay (~75 ms). Section 6 items 3, 5 (in part) and 4 (in part) are done.

## 8. r33-edit (refactor Step 6.3, the rest), 2026-12-08

What changed (commits on `r33-edit`, each its own):

- Ground: `Ground` keeps its grading (`GradeState`: natural heights, a
  hash of each cell's inputs, the cones' bounds). A rebuild regrades only
  the cells whose inputs changed and the cells whose bound came from them
  (`regrade_bounds`); whole grading on load, another landscape or raster,
  or changed outer ways. Equal to a whole grading within 1 cm
  (`GROUND_TOLERANCE`; bounds more than 6 m behind the land are not
  followed). The retaining walls are found on a thread beside it, and the
  grading itself runs on a thread beside the lanes and the cars' carry
  (`rebuild_road_heights` / `ground_of` / `set_ground`, `after_carry`).
- Lanes: the cars' carry runs on up to four threads (`carry_all`). The
  lane network itself is still built whole (~45-55 ms on DC2).
- Walk graph: `Grid::nearest_within` (lot fronts with no pavement node in
  reach scanned the whole grid: `wg.build` 107 -> 35 ms); the route index
  is laid beside the closed-ways scan; the scan rejects legs outside the
  changed area's box; it judges only the legs ahead near what changed
  (behaviour change); a closed tunnel is no leg's way at the surface
  (behaviour change: the "~90 stale walkers" were highway tunnels counted
  under surface legs, sent on every rebuild with the same route). The
  graph is still built whole (~35 ms) with its passes (~35 ms).
- `mend_junctions` looks only at junctions in the RoadDiff's area (and
  none for a zoning-only rebuild); its check lay stays (behaviour change:
  the mends were checked all together, so one unmendable junction
  anywhere blocked every later mend).
- Enter's trial is the implement on an exact copy, so it takes the same
  incremental path (the ground's grading state is shared by the copy).
- Checks: `World::incremental_vs_full` (tests, probes) rebuilds ground,
  lanes, walk graph, crossings and kerbs whole on a copy and lists the
  differences; `diff_tests` runs 12 edits (street, dead end, roundabout,
  bulldoze, junction move, zoning) against a real whole rebuild
  (`roads::set_full_rebuild`); `check_timing ND_KINDS=1 ND_CHECK=1` does the
  same on a save (DC2, big82, blas62: the same after every edit).

Times (`check_timing ND_KINDS=1`, Enter / implement, ms, two edits each,
before = main 743033b3; the machine shared with three lanes):

| save | kind | Enter before -> after | implement before -> after |
|---|---|---|---|
| dc2_d68 | new street | 1599, 1594 -> 868, 955 | 1284, 1259 -> 657, 653 |
| | dead end | 1753, 1362 -> 1046, 846 | 1228, 1111 -> 656, 608 |
| | roundabout | 1369, 1425 -> 771, 771 | 1213, 1254 -> 595, 635 |
| | bulldoze | 1646, 1501 -> 1005, 889 | 1271, 1228 -> 594, 606 |
| | zoning only | 2 -> 2 (no trial) | 877, 891 -> 387, 377 |
| | junction move | 1690, 1400 -> 1048, 797 | 1257, 1176 -> 644, 614 |
| big82 | street / dead end | 484-846 -> 357-508 | 635-706 -> 373-467 |
| | roundabout / bulldoze | 913-1001 -> 629-836 | 681-758 -> 403-605 |
| | zoning / junction move | 1 / 550-1031 -> 1 / 347-775 | 463-466 / 520-723 -> 284-289 / 329-475 |
| blas62 | street / dead end | 489-923 -> 301-690 | 455-671 -> 324-496 |
| | roundabout / bulldoze | 732-961 -> 642-847 | 678-693 -> 439-576 |
| | zoning / junction move | 1 / 894-896 -> 1 / 690-692 | 472-499 / 671-672 -> 287-297 / 438-448 |

Not reached: 300 ms on DC2. What an implement of a new street on DC2
d68 still spends (~650 ms): the lanes rebuilt whole and the cars carried
(`rb.lanes` ~115, the ground's grading hidden behind it), the walk graph
(`rb.walk` ~230: park planning, the build ~35 and its passes ~35, the
closed-ways reroute ~130 of which the scan ~90), the trial's copy of the
world (`check.copy` ~55), the lots (`rb.lots` ~55), the two layings
(`mend_curves` ~27, `mend_junctions`' check ~25). Enter adds the parcel
recut the first time a plan is checked (`cut.recut` ~280-310: the region
union `cr.union` ~110 over a 700 m window, memoised for the implement
after it).
