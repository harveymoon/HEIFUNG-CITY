# Refactor review, 2026-12-03

Read-only review of HEIFUNG://CITY by six area reviewers (roads and planning, traffic and travel, walking and cycling, economy and buildings, drawing, app and cross-cutting). Each finding was checked a second time. Counts below are the checked ones. Where a reviewer's number was wrong, the corrected number is used. Findings that did not hold were cut down or dropped.

---

## 1. The short answer

Yes, Harvey, the code carries heavy debt, and you are right that it slows everything down. The cause is not the number of features. It is how they were added: each new feature wrote its own copy of a rule in the place it needed it, instead of extending one shared table or function.

How it shows up when you play:

- **Preview vs implement.** The road you see is drawn by one pipeline and the road that gets built by another (about 10 steps, only partly copied into the preview). Every new laying rule needs a matching patch in the preview, and the missed ones are the "preview lied" bugs (PT31-29).
- **Clunky edits and stalls.** Every plan change, including every frame of an Edit drag, clones the whole World and test-builds the whole city. One implement can do 3 World clones, 3 trial rebuilds and 3-5 full road layings (PT31-25).
- **Bugs that come back.** IDs for roads, lanes, lots and crossings are renumbered on every rebuild, so about 10 systems each re-find their things by position, each with its own tolerance. Vehicle kinds, crossing rules, buy-and-rebuild, and ground heights are each written in 2-7 places that have already drifted apart.
- **Stutter.** Whole-city redraws (all streets on any road change), full-building scans inside per-lot decisions at midnight, and a per-tick grid nobody reads.

The good news: most of it collapses into about a dozen "one place" moves, and several cheap ones (a check cache, a save version table, probes out of the test build) pay off immediately.

---

## 2. Verified findings, ranked by cost to development and bugs

Size: S = days, M = about a week of one lane, L = several lanes or staged over rounds. Risk: what can break.

| # | Area | What | Where (main) | Size | Risk |
|---|------|------|--------------|------|------|
| 1 | Roads | Preview and build are two pipelines; the hologram does not show what gets built | world/plan/rebuild.rs lay_roads 630-710; plan.rs preview 783-822, built_roads_flat 542-566; render/holo.rs 83-140; procgen preview.rs 44-70; tool snap 8 m vs build 9 m | L | Med-high |
| 2 | Roads | Every plan change runs a World clone plus a trial rebuild; drags do it every frame; implement does it up to 3 times | world/plan/project_check.rs 168-259; holo.rs 570-579; edit.rs 347-352, 509-511; tools/state.rs 310-323 | M | Low-med |
| 3 | Roads | Implement re-lays and renumbers the whole city; about 10 position-based re-anchoring systems exist only because ids are not stable | rebuild_from_master_laid (277 lines); roads/build.rs node scan 378-403; classify after every road; roads.version keyed in 35 files | L | High |
| 4 | Traffic | No single vehicle role: Errand (16 variants, 245 uses in 49 files), 11-step arrival chain, 13 go-home functions, 3 classifiers that disagree | traffic/vehicle.rs; world/tick.rs 366-409; parking_hunt.rs 9-77; remote/view.rs:843; drivers.rs:192 | L | High |
| 5 | Economy | Buy-plots-and-rebuild copied per buyer (HQ, tower, megablock, mansion, densify, expansion; campus a cousin); primary plot skips the rehousing gate | corp.rs 656-712; growth.rs 887-941; towers.rs 700-760; megablocks.rs 354-411; owners.rs 423-455 | L | Med-high |
| 6 | Walk | Trips are bare point lists, so 13 helpers re-guess height, tunnel, deck and crossing from position at about 120 call sites in 13 files | world/junctions.rs 475-727; walk/footbridge.rs 513-558; walk/build.rs 925-935; closed_ways.rs | L | High |
| 7 | Walk | Walker and rider crossing rules are two copies that drifted: riders ignore buttons, sirens and unmarked-crossing gaps; two ZEBRA_PATIENCE constants with different units | pedestrians.rs may_cross 540-621; riders.rs rider_stop across branch 536-600, :38 | M | Medium |
| 8 | App | Save load runs ~60 steps of every old migration every time; SAVE_VERSION is 1 forever; every load re-lays every road (r19-compat: saves lost $551-4,158 per load) | world/save.rs after_load 191-410; rebuild.rs relay_roads_after_load 523 | M | Medium |
| 9 | Drawing | Ground height is answered 6+ ways; render places things with sim heights (surface_height 125 calls in 55 app files) and two lift tricks | drawn_ground.rs; render/lift.rs 30-173; per-module Y | L | Medium |
| 10 | Roads | Road class decided by about 14 predicates; car_only-blind _spec variants in 14 places disagree with the built network | roads/mod.rs 178-235; ramps.rs 9, 72-84, 252; grade.rs; heights.rs 381/467/640 | M | Medium |
| 11 | Roads | "Add a road" sequence copied in tool, remote API and hologram; remote roads are never rounded | tools/road.rs 138-228; remote/planning.rs 313-350; holo.rs 362-413 | M | Low-med |
| 12 | Economy | Business facts outside the catalogue: about 1,570 variant refs, 49 matches!() lists, growth rules that match label strings, PressureKind copying 32 kinds | estate.rs:270; pressure.rs; 5 identical TaxiCompany/CargoHub lists | M | Low-med |
| 13 | Economy | "May the market touch this?" answered by 7+ overlapping predicates; the story ban had to be threaded into 9 entry points (30866a2b, 21 files) | districts.rs 337-390; owners.rs 314-345; kinds.rs; buildings.rs 940-967 | M | Medium |
| 14 | Traffic | Transit modes are parallel copies: 4 overlapping enums, TransitLeg matched 182 times in 41 files; metro and cable strand code already drifted | citizens.rs; transit.rs; world/subway.rs:264 vs world/cable.rs:685 | L | Med-high |
| 15 | Roads | Plan is an append-only gesture history replayed and cloned per change; painting gets slower the longer a city is played | plan/mod.rs 133-145; plan.rs parcel_zoning 728-758; keep.rs 145-147 | M | Low-med |
| 16 | Traffic | Lane-id caches each invalidate their own way; EtaCache keys on lane count only, so drive times go to the wrong lanes after edits (live bug) | world/cars/eta.rs:163, :193 | S | Low |
| 17 | Traffic | 14+ route entry points; ETA route and driven route already diverge for ferry spots | traffic/routing.rs; vehicle_routes.rs 27-35 vs eta.rs 130-133 | M | Medium |
| 18 | Drawing | Any street change redraws every street on the main thread (~0.35 s on day-81) | render/streets.rs 52-150; procgen street/ | L | Medium |
| 19 | Drawing | Render layers hand-roll gates, rebuild-on-load and entity maps (102 sync systems, full_rebuild in 69 files, 32 id-to-Entity maps); caused the metro double despawn | render.rs 371-458, 567+; landscape.rs:72 | L | Medium |
| 20 | Economy | What gets built (tier, floors, business) composed from about 30 functions differently per path; height_cap scans all buildings per call | develop.rs 1374-1416; mod.rs 1487-1558; split.rs:123 | L | High (balance) |
| 21 | App | World god object: 129 fields, ~228 impl blocks in 201 files, mod.rs in 106 commits since 11-15 (merge hotspot) | world/mod.rs 749-1241; tick.rs | L | High |
| 22 | App | UI and remote API build the same facts twice (21 twin modules); city alerts live in remote/; FL13 fixed in both places | remote/view.rs; ui/inspector; remote/report.rs 1315 | L | Medium |
| 23 | Walk | Crossing state set in 6 places in a fixed order; "closed" has 6 meanings; same-street test copied 3 times | walk/build.rs 870-1032; footbridge.rs 430-506; pedestrians.rs 331-339 | M | Low-med |
| 24 | Walk | Street painter re-derives zebras and matches closed crossings by position (G13, G20) | procgen street/draw.rs, mod.rs 115-131 | M | Low-med |
| 25 | Economy | Vacate, remove and retool copied with drift; about 5 direct business writes on standing buildings bypass set_business | construction.rs; removal.rs 50-127; industry.rs 164-171 = districts.rs 579-586 | M | Medium |
| 26 | Economy | Two redevelopment systems, 26 daily estate calls in fixed order, deal state partly implicit | develop.rs daily_update 540-817; estate/mod.rs 62-118 | L | High |
| 27 | Roads | 53 LotId fields, only 8 remapped on re-key; the rest self-validate or point at a neighbour | rebuild.rs remap_lot_keys 782-835 | M | Medium |
| 28 | Drawing | Style choice in ~15 functions (pick_style 49 arms, 5 trade_style copies, 17 const lists); sim re-guesses it (BuildType); 3 styles touched 35 files | buildings/choose.rs; style.rs; catalogue.rs 2559+ | L | Medium |
| 29 | Econ + Drawing | District Look is a second rules table split across sim and procgen (197 + 161 Look:: refs), with two tint layers (PT30-7) | nd_sim districts.rs 234-500; procgen district.rs | M | Low-med |
| 30 | Walk | Bike rides built by hand in 4 places with 3 routing choices; trains.rs uses foot_path only | travel.rs 302-346; bike_parking.rs 536-552; trains.rs 395-412; closed_ways.rs 444-455 | S then M | Medium |
| 31 | Walk | Walkers fall back to a road-graph path with no crossing logic when the walk graph fails | travel.rs 302-330 | S | Medium |
| 32 | App | 250 probes, no shared code, all built by cargo test (no autoexamples=false) | nd_sim/examples (25k lines), nd_procgen/examples | S | Low |
| 33 | App | todo.md is 1.04 MB; half is done items; 5 "found but left" lists nobody works | todo.md | S | Low |
| 34 | App | Test-city builders copied in 109 files (flat() 22 times, configs differ) | world/test_util.rs | M | Low |
| 35 | Traffic | Stop reason decided twice (physics Wait vs why.rs re-derivation, which can say "Unexplained") | traffic/vehicle.rs 137-162; why.rs | S | Low |
| 36 | Traffic | Parking decided twice (ETA plan vs arrival); capacity written at 26 sites in 13 files | eta.rs:91; parking_hunt.rs 125, 372 | M | Medium |
| 37 | Traffic | Junction intent in 3 stores; a left turn can be banned 3 ways and rebuild order decides | arrows.rs; junctions.rs 143-169; traffic.rs 455-467 | M | Medium |
| 38 | Traffic | 11+ unstick mechanisms, each with its own thresholds and clock | routing.rs:1102; gridlock.rs; airlift.rs; kerbside.rs ... | M | Medium |
| 39 | Roads | Road width: about 6 divergent formulas plus 18 inline LANE_WIDTH*0.5 | roads/mod.rs 250-257; pillars.rs 18-27; works.rs:220; holo.rs 70-76; project_check.rs:351 | S | Low |
| 40 | Drawing | Building height: FLOOR_M copies procgen floor heights; about 8 roof-guess literals in UI and sim | towers.rs:146; air.rs 66-69; build_highlight.rs; marks.rs | M | Low-med |
| 41 | Roads | Long functions with lane-tagged guard piles; building demolition decided by 7 interleaved guards | rebuild.rs 173-261; lots_to_hold | M | Low-med |
| 42 | App | 17 selection kinds, a new one touches 9-11 files; camera pose code duplicated | selection.rs; camera.rs 425, 520 | M | Low-med |
| 43 | App | About 316 hand-written label/key/parse functions; ServiceKind facts in 23 match functions | services/kinds.rs; remote/view.rs 136-217 | M | Low-med |
| 44 | Cross | 76 ND_* env switches; 3 change sim rules (ND_YIELD_LEGACY, ND_LANE_LANDMARKS, ND_LANDMARKS) | conflict.rs 221-235; routing.rs:27; walk/route.rs | S | Low (med for legacy paths) |
| 45 | Cross | Dead or report-only per-tick work: JamGrid refreshed every tick, read only by tests; drive_overhead; probe_route; 12 global probe counters | world/cars/jam.rs:23; routing.rs 10-83 | S | Low |
| 46 | Cross | Day length as raw 1440 in 124 files; clock vs real minutes untyped (r25-realmin bugs) | clock.rs; timetable.rs:24 | M | Low-med |
| 47 | Economy | O(n^2) at midnight: height_cap scans every building per call; FloorsGrid exists but only towers use it | mod.rs:1487; split.rs; growth.rs | S | Low |
| 48 | Various | Very long functions: 18 of 200+ lines in drawing alone; arrive 388, mode_options_with 327, hourly_economy 337, WalkGraph::build ~549, sync_citizens 401 | see area notes | M each | Low (mechanical) |
| 49 | Drawing | Look files each rebuild windows, doors, railings, lamps; boat hulls built in 4 places | procgen buildings/*.rs; terrain/docks.rs | L / S | Medium / Low |

Corrections that changed a finding's weight:
- project_check during **paint** only runs the full trial when the active project already has road changes. Road drags are the real per-frame cost.
- A partial check memo already exists (tools.plan_check, tools.plan_impact), but it is kept only when non-empty. That is why implement runs a second trial when nothing is demolished. The fix is to make it unconditional, not to invent a new cache.
- world/copy.rs is the sim thread's batch copy, not a project_check workaround. It and memory.rs destructure World, so a missed field fails to compile.
- The lane-id finding was padded. hunt_gates, bus leg lanes, crosswalk holds and Car.avoided already handle rebuilds. The live bug is EtaCache (and maybe the street race route). LaneNetwork.version already exists: use it.
- todo.md:133(d) (business facts into the catalogue) is marked DONE [r16-tidy]. The finding argues for going further, not that the item is unfinished.
- Ground-height ban must cover **placement** only. Sim heights are correct for decisions (underground tests and the like).
- Street redraws from bike racks and district kits happen only when a rack actually changes or a kit-story district is painted, not every hour or every stroke.
- "Till never closed" is too strong: reconcile_ledger closes it at the daily sweep. The real cost is ledger drift and lost lot memory.

---

## 3. Refactor plan

The order follows one idea: first build the safety net, then fix what you feel in play (stalls, preview lies), then give things stable identities, which removes the largest family of recurring bugs. Big-bang rewrites (World split, typed legs) come last and in small steps.

**How to keep behaviour identical, for every step:** record a fingerprint baseline (World::fingerprint via perf_probe ND_FINGERPRINT) on demo_city plus Harvey's regression saves before the step. Run the same after. A step that is meant to be pure refactor must match exactly. A step that intentionally changes behaviour (marked "behaviour change" below) gets a before/after probe report that Harvey sees, and it lands as its own commit, separate from the refactor.

### Step 0. The safety net (S, all parallel, start now)

- **Goal:** cheap, fast, trustworthy checks before anything moves.
- **Do:** set `autoexamples = false` in nd_sim and nd_procgen so cargo test stops linking 250 probes (#32). Add one `TestCity` builder in world/test_util.rs and a `testkit` feature (#34). Write a fingerprint script that loads each of Harvey's saves, runs N hours and prints the fingerprint. Archive done items out of todo.md with tools/todo_split.py (#33). Delete JamGrid, drive_overhead and probe_route; put probe counters behind a feature (#45).
- **Fixes:** slow test builds, the r16-speed per-tick waste, 250k tokens of todo reading.
- **Lanes:** 4 separate lanes, no shared files. Probe deletions and the archive need Harvey's OK.

### Step 1. Stop the editing stalls (M) — first thing Harvey will feel

- **Goal:** one ProjectCheck per (project id, plan_version, roads.version, buildings and lots versions).
- **One place:** a `PlanCheck` resource owned by holo, computed off the frame (show the last result until ready). Drag and paint frames show only the cheap laid preview. The trial runs on release or after a short debounce.
- **Then:** demolition_guard, remote/planning.rs and keep.rs read the cache. try_implement swaps in the trial world instead of running a third trial.
- **Fixes:** PT31-25 (Enter, implement, brush, Edit drag stalls), todo:1297 (second ~1 s trial when nothing is demolished), todo:366.
- **Behaviour:** identical world after implement; check with the fingerprint and rebuild_regressions. Time with examples/check_timing.rs.
- **Lane:** Roads lane (holo.rs, project_check.rs, tools/state.rs).

### Step 2. One road profile (M, then S for widths)

- **Goal:** one `WayProfile` computed by one function from (kind, lanes, car_only, ring, topology). Segment stores it. Tools compute it for a gesture with the same function.
- **One place:** roads/profile.rs, with a table answering fronts_lots, walkable, stops, kerb parking, joins_at_grade, ring cuts, and `widths() -> {carriageway, pavement, corridor, deck}`.
- **Delete:** is_highway_spec, is_ramp_spec and the other car_only-blind variants; the 6 width formulas and 18 inline half-lanes.
- **Fixes:** #10 and #39; the Mixed 3-lane one-way refused as a highway; the Neon Parade demolitions family; red outlines that disagree with the trial (todo:1297).
- **Behaviour:** width cleanup moves visuals by centimetres (check deck and kerb snapshots). The car_only fix is a behaviour change: own commit.
- **Lane:** Roads lane. About 60 files touched, so nobody else edits roads/ during it.

### Step 3. Road rules move into the sim (M)

- **Goal:** `World::plan_road(DrawRequest) -> Result<PlannedRoad, Refusal>` in world/plan/draw.rs. round_corners moves in with its tool inputs as request fields.
- **One place:** the tool, the remote API and the hologram call it. road_refusal, crossing_refusal, grade warnings and steep_legs move from water/heights.rs to roads/rules.rs.
- **Fixes:** #11; remote roads not rounded (so agents' probes reproduce Harvey's roads).
- **Lane:** Roads lane, after Step 2.

### Step 4. One laying function: preview equals build (L)

- **Goal:** `lay_way(gesture, &Plan, ctx) -> LaidWay` used by lay_roads, the preview, the hologram, Bulldoze hover and every check. One snap rule (merge the tool's 8 m and the build's 9 m). mend_curves and mend_junctions happen inside laying, so the plan is never edited afterwards.
- **Test:** for every road in the regression saves, preview pieces == built pieces.
- **Prerequisite:** Step 5's laying_rules_version, so improving laying does not silently rebuild old saves.
- **Fixes:** PT31-29 (road to an outer ring built across all rings, "shows blue outline then re-routes"), the ease_ramp_way/car_only divergence, flag 31, the r25-keep follow-up.
- **Also:** incremental zoning (#15): per-parcel effective zoning plus a sparse project overlay; compact implemented ParcelZone history; share the effective plan as Arc. This is a separate M sub-lane in plan/parcels.rs and plan.rs parcel_zoning, which lay_way does not touch.
- **Lane:** Roads lane (lay_way) plus a Zoning sub-lane.

### Step 5. Versioned saves (M) — run in parallel with Steps 1-3

- **Goal:** `MIGRATIONS: &[(u32, fn(&mut World))]` with a real SAVE_VERSION that rises per migration. A separate `rebuild_derived()` for caches that are not saved. A `laying_rules_version` so loads relay roads only when the rules changed, with a dry-run report of what would be demolished.
- **Move:** save storage out of ui/saves.rs into a saves module that UI and remote both call.
- **Fixes:** #8; the r19-compat money loss on every load; every load paying a full road laying; legacy_ways and the parcel_lots lenient path become one-time migrations.
- **Behaviour:** load each of Harvey's saves with r19_compat_probe before and after; fingerprints match. Dropping very old eras is Harvey's call.
- **Lane:** App/Save lane (save.rs, household.rs migrate fns). Coordinate with the Roads lane on relay_roads_after_load.

### Step 6. Stable identity, staged (S, then M, then L)

The root of about 10 re-anchoring systems and many "it changed after I edited" bugs.

1. **(S)** Node spatial grid in roads/build.rs; classify only the touched component. Laying stops being O(roads x network).
2. **(S)** Lane-id caches use net.version (LaneMap<T> wrapper). Fix EtaCache now; key learned times by segment, direction and lane index (#16). Behaviour change: ETAs after edits become correct.
3. **(M)** Implement emits a `RoadDiff {added, removed, reshaped}`. Lanes, walk, kerbs, stops, wear and lots consume it instead of the global roads.version bump (35 files). A zoning-only implement no longer remeshes roads.
4. **(M)** Stable lot keys: fresh generational keys, never recycled in a session. Add a test that fails on any LotId field not handled (#27).
5. **(L)** Stable NodeId/SegmentId per gesture piece, then stable CrossingKey (#crossings). Needs a save migration through Step 5's table.

**Status of 3 (2026-12-16, r38-edit): still open, waiting on 5.** `RoadDiff` exists and the ground, the parcels, the
junction mends and the closed-ways scan follow it; the lanes, the walk graph, crossings, curbs, stops and wear are still
made whole on every road edit (on threads, beside other work: the 0.3 s was met that way). Splicing them needs the
stable ids of 5, whose design is in `todo.md` ("Step 6.5, stable road ids").

- **Fixes:** footbridges lost on junction moves (flag 143, day-8 flag), Bulldoze hover showing the drawn piece, keys pointing at a neighbour's lot, stale lane ids (r4-hillside panic class).
- **Lanes:** 1 and 3 Roads lane; 2 Traffic lane; 4 Roads lane after Step 4; 5 last.

### Step 7. Economy: one gate, one acquisition (M, then L)

1. **(M)** Catalogue `market_role` column (Ordinary, CityRun, Fleet, Office) replacing the TaxiCompany/CargoHub lists; `growth` column replacing the label-string match in estate.rs; soil_loss column read by the inspector (#12).
2. **(M)** `World::may(target, Action) -> Result<(), Refusal>` in one file. Every buyer calls it. Refusal text feeds the inspector's "why not" (#13). Pin today's deliberate differences (air rights, corp's own plots) with tests first.
3. **(M)** `empty_building`, `remove_building`, `retool_business`; make Building::business private behind accessors (#25).
4. **(L)** `acquire_site(AcquireRequest)` plus `open_site(lot, spec)` in estate/acquire.rs, used by HQ, tower, megablock, mansion, densify, expansion and campus (#5). The rehousing notice gate covers the primary plot too.
5. **(L, later)** `plan_building` -> BuildSpec (#20), then one land-market queue with one Deal record (#26). Balance changes: measure on fixed seeds with the density and redevelop probes, and show Harvey.

- **Fixes:** todo.md:296 (evicted sleep in vans after the Zanith mega-block), the towers.rs "(both were lost)" class, the next "thread a ban into 9 entry points" job.
- **Lane:** Economy lane, sequential. Steps 1-3 can split across two lanes (catalogue/gate vs construction.rs/removal.rs).

### Step 8. Traffic: one vehicle role (L) plus small wins

1. **(S)** Record the stop reason once where the decision is made; why.rs only walks the chain (#35).
2. **(L)** `VehicleRole` on Car set by one `spawn_vehicle`. Arrival, go-home, removal cleanup and label are each one match in world/vehicles/. Remote car_kind and the inspector read role.label() (#4). Migrate fleet by fleet with serde defaults.
3. **(M)** `RouteRequest` with a `VehicleProfile` from the role; ETA and spawn use the same `plan()` (#17). Fixes the ferry-spot ETA divergence.
4. **(M)** One stuck ladder per vehicle on one stall clock, by role (#38). Check with r19_jams_probe, r19_jams2_probe, jam_probe.
5. **(M)** One `ParkingChoice::decide` for ETA and arrival; one capacity derivation (#36).
6. **(M)** One JunctionSettings store; arrows and no_left derived from lane paths (#37). Save migration.

- **Fixes:** FL13, K45, garbage trucks/convoys/food trucks "passing through", PT31-17 (pickup driving for 3.7 days), r19-jams items.
- **Lane:** Traffic lane. Items 1 and 5-6 are independent of 2-4.

### Step 9. Walking and riding (S/M, then L)

1. **(M)** Pure `crossing_decision(ctx, crosser, cr)` for the across decision; walkers and riders both call it; rename the rider constant (#7). Behaviour change for riders (buttons, sirens, unmarked crossings): own commit. Table-driven unit tests become possible.
2. **(S)** One `World::plan_ride` for the 4 ride builders (#30). Watch trains.rs, which switches from foot_path to bike_path.
3. **(S)** Walk graph is the only walking network; a failed walk is counted and shown (#31). Run walknet_probe on Harvey's saves first.
4. **(M)** One `resolve_crossings` pass with an ordered rule table and a `Status: Open | Shut(Reason) | Closed(Reason)` (#23).
5. **(M)** Sim exports `painted_crossings()`; the street painter draws only from it (#24).
6. **(L)** Trips as typed legs (WayRef per leg), with `leg_info()` as the single answer for height, tunnel, deck and crossing (#6). Staged: tags alongside points first, then readers one by one. Needs Step 6.5's stable crossing keys for the best result.

- **Fixes:** PT31-22 (walking over a Cars-only tunnel), r25-roadfix A1 (40 false driver stops an hour), todo 98, 99 and 213(a) on rides, G13/G20 zebras.
- **Lane:** Walk lane; item 5 touches nd_procgen street/ (coordinate with the Drawing lane).

### Step 10. Drawing (M, then L)

1. **(S)** One DebugSettings resource for all ND_* switches, listed in remote status; delete finished comparison switches; sim-changing switches go into WorldConfig or away (#44).
2. **(M)** One roof/pad function over one storey table in nd_sim that BuildingRules reads; BuildingTops stays as the drawn override (#40).
3. **(M)** LookDef table next to StoryDef, holding sim rules and procgen menus and tint (#29). Test: table equals old match arms for every look, land use and tier.
4. **(L)** Placement API (on_ground, on_way, on_level, on_deck) as the only way render places things; heights baked at build; lift_movers' add-and-undo removed; ND_SIM_GROUND deleted (#9). Before/after shots on a hilly save.
5. **(L)** A Layer trait with per-layer root entities and SystemSets (#19), then streets drawn per chunk off the frame, reusing chunk_jobs or cell_jobs (#18).
6. **(L)** StyleDef columns and pick_style as an ordered rule list (#28); shared window/door/railing parts (#49). Golden test: every (seed, lot) picks the same style.

- **Fixes:** PF2/PF3 floating and sinking people, flag 20 (road a little underground), pier deck sinking (todo 1295), PT30-7 tint layering, the metro double despawn class, the street part of PT31-25.
- **Lane:** Drawing lane, can run fully parallel to Steps 1-9 except item 3 (shares nd_sim districts.rs with the Economy lane).

### Step 11. Structure last (L)

1. **(M)** A typed facts layer in nd_sim (`BuildingFacts`, `VehicleFacts`, `CityAlert`) that both egui panes and remote serialise; move alerts and account_name out of remote/ (#22). Keep API field names; check with the REMOTE.md guard and inspect snapshots.
2. **(M)** SelectKind table per selection kind; one pose function (#42).
3. **(M)** `kinds!` macro or strum derives for label/key/parse; ServiceDef table (#43); clock helpers and ClockMin/RealMin newtypes (#46).
4. **(L)** World split into subsystem structs with hooks (tick, after_load, rebuild_derived, copy). Start with loose islands (air, boats, ferries, food trucks, cable); roads, plan, traffic and walk last. One subsystem per commit, tick order kept exactly, fingerprint after each (#21).
5. **(M each)** Mechanical splits of the long functions (#41, #48): WalkGraph::build into a Builder, step_walker into phases, arrive and mode_options_with into a candidate-generator pipeline, hourly_economy into stages, sync_citizens into a pure figure_pose.

### Parallel lanes at a glance

| Lane | Owns | Can run with |
|------|------|--------------|
| Roads | roads/, world/plan/, plan.rs, holo.rs, tools/road.rs, tools/edit.rs | all others; is the only lane in rebuild.rs |
| Save | world/save.rs, migrations, ui/saves.rs | Roads (agree on relay_roads_after_load) |
| Traffic | traffic/, world/cars, world/trips, transit modules | all |
| Walk | walk/, riders.rs, pedestrians, crosswalk, closed_ways | all; painter item with Drawing |
| Economy | estate/, develop.rs, construction.rs, catalogue, towers, corp | all; LookDef with Drawing |
| Drawing | nd_procgen, nd_app/render | all |
| Hygiene | examples/, test_util, todo.md, env switches | all |

Shared hot files (world/mod.rs, world/tick.rs, world/save.rs, remote/dispatch.rs): one lane per wave holds the pen. Others leave a note and the coordinator merges.

---

## 4. Rules to stop the debt coming back

Each rule has a check, so it is not just a wish.

1. **One table or function per concept.** Road class, width, vehicle role, business facts, look rules, crossing state, storey height. New code extends the table; it does not add a predicate. *Check:* grep tests that fail on banned patterns (e.g. `matches!(` listing TaxiCompany and CargoHub, `is_highway_spec`, the literal `1440` outside clock.rs, `surface_height` in render placement code).
2. **No special case without a data entry.** A per-feature exception (a kind, a district, a fleet) is a row or column, not an `if` with a lane tag. *Check:* review asks "which table did this go into?"
3. **The sim decides, the app draws.** No rule in ui/, remote/ or render/ that the sim also computes. Previews call the same function as the build. *Check:* preview == build test for roads; facts structs shared by UI and remote.
4. **Never key state on a renumbered id without its version.** Lane, node, lot and crossing ids carry their generation, or go through LaneMap / RoadDiff. *Check:* the LotId registration test; a test that renumbers the network and checks caches.
5. **Size limits.** New or edited functions over 150 lines and files over 2,000 lines need a split or a written reason in the commit. *Check:* a small script in the review step that lists the top offenders and fails on growth.
6. **History goes in git, the why goes in the comment.** Lane tags and "Harvey said" anecdotes go in commit messages. Code comments keep one line of reason per rule.
7. **Probes are shared, not copied.** New probes are subcommands of one probe tool with shared load/run/report. A round-named probe is deleted (git keeps it) when its round merges.
8. **Switches expire.** A new ND_* switch is registered in DebugSettings with a one-line doc and the round it expires. A legacy rule path is deleted one round after its feature merges. Nothing that changes sim rules reads the environment.
9. **Saves migrate once.** Every save fix-up is a numbered migration that runs once. after_load holds no new "save from before X" code.
10. **Cleanup rounds close lists.** Each cleanup round (13, 16, 19 ... per the current rhythm) works the "found but left" lists down; it does not append new ones. todo.md stays open-only.
11. **Every lane's review asks four questions:** Did this add a second place for an existing rule? Does preview/UI/remote mirror sim code by hand? Does new state hold a renumbered id? Did any function or file cross the size limit?

---

## 5. What NOT to refactor

These work, are rarely the source of bugs, or are already the "one place":

- **StoryDef table** (story_defs.rs), the **Style table** rows (style.rs), the **catalogue BUSINESSES table** itself. Extend them; do not restructure them.
- **Routing core** (A*, landmarks, RoomCache). It has good tests. Only the entry points (#17) change.
- **Material swapper** (render/swap.rs), **MeshData helpers**, **distance bands**, the **hash helper** consolidation, the buildings' **chunk_jobs** and **cell_jobs**.
- **world/copy.rs and memory.rs** destructuring World. They are boilerplate but compile-checked. They go away only with the World split.
- **Per-mode transit tuning.** When modes move to the shared rider module (#14), the numbers stay per mode. Do it last in the Traffic lane, cable and metro first.
- **Each look file's unique massing.** Only the shared parts (windows, doors, railings, lamps) move.
- **The tick order.** Do not reorder systems as a side effect of any refactor; determinism depends on it.
- **No big-bang World split.** It is last, island by island. Doing it early would conflict with every other lane.
- **Old save eras** stay supported until Harvey says which saves he no longer needs.
