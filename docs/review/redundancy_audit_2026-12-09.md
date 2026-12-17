# Redundancy audit, 2026-12-09

Harvey asked (2026-12-09): "Consolidate things like two burnt ground scripts. Look for other redundant code and list them."

This list merges nine area audits (sim economy, traffic, people, land, services, app render, app UI, procgen and cross-crate) at main `bf64496b`. Where several audits found the same thing, it appears once here. The audit was read-only: nothing was built or changed. The top items were spot-checked against the code again for this write-up (see "How this was checked" at the end).

Ranking: first, **live bugs where copies already disagree**; then **parallel systems**; then **duplicated rules likely to drift**; then **dead and copied code**. Each item says whether `docs/review/refactor_review_2026-12-03.md` already plans it ("Planned: Step X / #N"), plans part of it ("Partly planned"), or whether it is **New**.

Sizes: S = under a day for one lane, M = a few days, L = a week or more. Risk = how likely the consolidation is to break something or change balance.

---

## Contents by rank

### A. Live bugs: copies that already disagree
1. [Burnt ground kept in two stores](#1) (M, medium, New; r35-burn worktree in progress)
2. [Building.land_value cache rewritten without the track cap and dirt discount](#2) (S, medium, New)
3. [Land and property price formula copied 5 times; vacant plots free to some buyers](#3) (S, medium, New)
4. [Two crime generators](#4) (M, medium, New)
5. [Police-slot "crime" counts include crashes; burglary treated as violent robbery](#5) (M, low, New)
6. [Two couple systems (pair_ups vs social partners)](#6) (M, medium, New)
7. [Two student systems (studies_until vs campus enrolment)](#7) (M, medium, New)
8. [Work shift computed two ways (shift_of vs shift_for)](#8) (S, low, New)
9. ["Free to be picked now" predicate written about 14 times](#9) (M, medium, New)
10. ["Find another home" filter copied about 10 times; rent read three ways](#10) (M, medium, New)
11. [Toll price shown flat but charged per lane; placement code written twice](#11) (M, low, New)
12. [Lodging special-cased in 4 places; quoted price differs from charged price](#12) (M, low, New)
13. [Spendable money and debt answered about 10 ways](#13) (S, low, New)
14. [Rain decided in 4 places](#14) (S, low, New)
15. [Three "wild park" flags read by different consumers](#15) (M, medium, New)
16. [Park sub-zone flags replayed without the land-use accepts rules](#16) (M, medium, Partly planned: Step 4 / #15)
17. [Protected-ground road bans (dam, National Park) in different checks](#17) (S, low, Partly planned: Step 3)
18. [Off-road permission decided per call site](#18) (M, medium, Partly planned: Step 8.3 / #17)
19. [ETA cache ignores the vehicle profile](#19) (S, low, Partly planned: Step 6.2 and 8.3 / #16, #17)
20. [Step 8.2 leftovers: labels and vehicle classes guessed outside VehicleRole](#20) (S, low, Planned: Step 8.2 / #4)
21. ["Heavy vehicle" means cargo.is_some()](#21) (S, medium, New)
22. [Builder crew size and site pace written several ways](#22) (S, medium, New)
23. [Remote API turns ids into a Selection in 3 parsers](#23) (M, low, Partly planned: Step 11.2 / #42)
24. [inspect and selected build the same detail twice](#24) (S, low, Partly planned: Step 11.1 / #22)
25. [Camera pose per kind written twice](#25) (M, low, Planned: Step 11.2 / #42)
26. [Zone tool target encoded 4 ways](#26) (M, low, New)
27. [Remote report and UI copy sim thresholds; alerts disagree with the sim](#27) (S, low, Partly planned: Step 11.1 / #22)
28. [Insight tag tables kept in step by hand (food truck reads "other")](#28) (S, low, New)
29. [Two per-citizen trip recorders](#29) (M, low, New)
30. [Two street-danger ledgers](#30) (M, medium, New)
31. ["How wooded is this ground" answered three ways; fire fuel ignores the forest](#31) (S, medium, New)
32. [Open-ground and road-corridor tests rebuilt per nature layer](#32) (M, medium, New)
33. [Three passes plant trees and rocks on the same open land](#33) (M, medium, New)
34. [Forest and rock LOD copied and drifted](#34) (S, low, New)
35. [ForestField built three ways](#35) (S, low, New)
36. [car_pose no longer matches sync_cars](#36) (M, medium, New)
37. [Dust and street steam copied; neither dims at night](#37) (M, low, New)
38. [Harbour and solarpunk lamps cast no light](#38) (M, low, Planned: Step 10.6 / #49)
39. [Scrap heap copied; only one copy has the z-fight fix](#39) (S, low, New)
40. [Units-per-container constant 40 vs 25/50](#40) (S, low, New)
41. [Unit letting copied; daily allowances overshoot](#41) (S, low, New)
42. [Hire filter copied 3 times; talk actions skip the access check](#42) (S, low, New)
43. [Bonfires ignore the fire ban that campfires obey](#43) (S, low, New)
44. [City parking lots priced two ways](#44) (S, low, New)
45. [National Park layout skipped when only the trails change; park layout sequence copied](#45) (S, low, New)
46. [Compass names use opposite norths](#46) (S, low, New)
47. [Road piece "level" worded two ways in one reply](#47) (S, low, New)
48. [Vehicle and ship dimensions copied across crates](#48) (S, low, New)
49. [Tree species, size and tint rules spread over 5 places](#49) (M, low, New)

### B. Parallel systems
50. [A store's own car park built by two systems](#50) (M, medium, New)
51. [Tourists walk on a second mover](#51) (L, footfall part S, medium, New)
52. [Emergency fleet built outside the vehicle pipeline; two police light bars](#52) (L, medium, New)
53. [Building sites and ground clean-ups are two contract systems](#53) (M, low, New)
54. [Three fire models via ad-hoc Incident flags](#54) (M, low, New)
55. [Fire flames and smoke drawn by four drawers](#55) (M, low, New)
56. [Two patrol fleets (services units vs wardens)](#56) (L, medium, New)
57. [Visitor-site books written three times; NationalPark copies its name](#57) (M, low, New)
58. [AttractionKind repeats 20 landmark ServiceKinds](#58) (M, low, Partly planned: Step 11.3 / #43)
59. [PressureKind mirrors 32 BusinessKinds](#59) (M, low, Planned: Step 7.1 / #12)
60. [ResidentialSpec, CommercialSpec and Look share 10 variants](#60) (M, low, Planned: Step 10.3 / #29)
61. [Same object modelled twice in render (Chinook, gulls, military lorries)](#61) (S, low, New)

### C. Duplicated rules likely to drift
62. [Buy-plots neighbour filters per buyer](#62) (L, medium, Planned: Step 7.4 / #5)
63. ["Trading well" read 5 ways](#63) (S, low, New)
64. [Cheap-homes signals each re-count](#64) (S, low, New)
65. [Emergency unit departure, routing and drive time per caller](#65) (M, medium, Partly planned: extends Step 8.3 / #17)
66. [Route length measured several ways](#66) (S, low, New)
67. [Bus routes planned with U-turns outside the bus planner](#67) (S, low, Partly planned: Step 8.3 / #17)
68. [Stall thresholds outside the stuck ladder](#68) (S, low, Planned: Step 8.4 / #38)
69. [Covering services indexed in two orders; petitions use 0.6](#69) (S, low, New)
70. [Power share-out replayed in power_map](#70) (S, low, New)
71. [Age bands as literals](#71) (S, low, New)
72. [Lot contact measured 3 ways; two pub fns named lots_touch](#72) (M, low, New)
73. [Story::upmarket hand list outside StoryDef factors](#73) (S, low, New)
74. [Mall car parks: drawn bays and counted spaces from separate rules](#74) (S, low, Partly planned: next to Step 8.5 / #36)
75. [Storey heights in several places](#75) (M, low, Planned: Step 10.2 / #40)
76. [Drawn pads regenerated beside the cached building tops](#76) (S, low, Partly planned: Step 10.2 / #40)
77. [Map-layer gizmo gates hand-rolled per layer](#77) (M, low, Partly planned: Step 10.5 / #19)
78. [Time of day and sun elevation recomputed in about 10 places](#78) (S, low, New)
79. [Layer colour ramps hand-written beside overlay::ramp](#79) (S, low, New)
80. [Gravel and dirt track rules restated as prose](#80) (S, low, New)
81. [Tool facts in three hand-synced tables](#81) (S, low, Planned: Step 11.3 / #43)
82. [Walk camera re-implements the viaduct column rule](#82) (S, low, New)
83. [Dock, airport and rail "fuses to a street" test written 5 times](#83) (S, low, New)
84. [Builder fleet colour fallback hashed two ways](#84) (S, low, New)
85. ["Loud venue at night" written twice](#85) (S, low, New)
86. [Procgen look drift: colours, grass toning, retaining walls, cranes, small props](#86) (M, low, New)

### D. Dead and copied code
87. [Polygon clippers with opposite signs; only one robust union](#87) (S, low, New)
88. [Maths and geometry helpers copied (angles, hulls, noise, gradient)](#88) (S, low, New)
89. [Two caches: app plan clone, car trails, service coverage refresh](#89) (S, low, Partly planned: Step 4)
90. [Building.visitors is a hand-kept counter](#90) (S, low, New)
91. [Night events copy the crowd gatherer](#91) (M, low, New)
92. [Walk-the-last-stretch copied 5 times, none counting footfall](#92) (S-M, medium, New)
93. [Street-access, map-edge routes and boat stepping copied](#93) (M, low, New)
94. [Small sim copies: witness/building_near, area biases, alley pricing, nd_minds traits](#94) (S, low, New)
95. [Render plumbing copies: cell layers, chunk job, TerrainProbe, nature-park planting](#95) (M, low, Partly planned: Step 10.5 / #19)
96. [Formatting helpers, committee sample ring, decal heights](#96) (S, low, New)
97. [ND_* switches and leftover comparison or dead code](#97) (S, low, Planned: Step 10.1 / #44)
98. [Test town builders and family sweep loops copied](#98) (M, low, Planned: Step 0 / #34)

Closing: [Suggested consolidation lanes](#lanes)

---

## A. Live bugs: copies that already disagree

<a id="1"></a>
### 1. Burnt ground kept in two stores
- **Places:** `nd_sim/src/vegetation.rs:193-229` (Vegetation, TreeLoss), `:352-366` burn_trees/fell_trees, `:385-390` tree_loss; `nd_sim/src/wild.rs:196-202, 234-235, 268-273` (Wild::burnt, burn_at, REGROW_DAYS); `nd_sim/src/world/wildfire.rs:132` (fuel > 0.15), inserts near `:180, :229`, regrow `:253-256`; `nd_app/src/render/ground.rs:210` (hand-made burnt_key), `:274` (scatter 0.3), `:281, :409`; `nd_app/src/render/wild.rs:71-83, 171-200` (own snags and key); `nd_app/src/render/buildings.rs:292-296`; `nd_procgen/src/terrain/forest.rs:108, 275, 464-470`; `nd_app/src/remote/wild.rs:50-51`.
- **What:** r34-trees built World::vegetation (Burnt/Felled discs that never regrow). r34-wild built Wild::burnt (20 m cells that regrow over 120 days). The wildfire writes only Wild::burnt, and burn_trees/fell_trees have no caller outside tests (checked again). So the forest's charred-snag path, redraw_lots_in and burnt kept-lot trees never run; tree_loss reports wildfire ground as Felled, and render/wild.rs draws its own snags (count from site cover, not the drawn forest). The copies disagree: regrowth (never vs 120 days), thresholds (0.3 in tree_loss and the scatter, 0.15 in fuel_at, 0.02 in the snag drawer), cache keys (Vegetation::stamp vs burnt_key from day/15), and fell_trees' firebreak promise (fuel_at never reads vegetation). r34-trees' "burn reaches built lots" cannot happen because fuel_at never lets fire into built lots.
- **Consolidate:** One store in Vegetation with a day and regrowth; the wildfire calls burn_trees; fuel_at reads loss_at; one named burn level (SNAGS_FROM, NO_FUEL_FROM); Vegetation::stamp replaces burnt_key and wild.rs's key; one snag drawer (the forest path, which also covers kept lot trees); remote/wild.rs reads one accessor. Save migration. Decide once whether fire may enter built lots. **The uncommitted `.claude/worktrees/r35-burn` already does most of this** (legacy_burnt, migration 20, wildfire calls burn_trees): finish and land that rather than start a new lane.
- **Size / risk:** M / medium. **New** (not in the review).

<a id="2"></a>
### 2. Building.land_value cache rewritten without the track cap and dirt discount
- **Places:** `nd_sim/src/world/develop.rs:288-295` (rebuild: `bld.update_rent(lv.for_use(lot.center, bld.land_use))`, confirmed at :293); `nd_sim/src/world/industry.rs:95-107` (lot_value: TRACK_LOT_CAP + ADJACENCY_VALUE_HIT); `nd_sim/src/buildings.rs:1244-1251`; readers `world/estate/owners.rs:19,54`, `estate/elite.rs:100`, `world/rich.rs:155`, `world/liveability.rs:511-541`; third reading `world/parking.rs:246`; about 20 other update_rent writers.
- **What:** lot_value is the rule. Each land-value rebuild rewrites every building's cached value from the raw for_use, dropping the r34 gravel-track cap and the dirty-works discount until something else touches the building. Rent, sale_price, value_of_new and elite/rich picks read the cache; land_price and corp land buys read lot_value; parking reads a third value.
- **Consolidate:** The rebuild calls update_rent(self.lot_value(lot)) (batched). Then sale_price/value_of_new read a consistent cache or lot_value; optionally growth.rs:852 too.
- **Size / risk:** S / medium (rent and prices change on track and dirty-adjacent lots). **New.**
- **DONE** [r37-econ] (4e03fd2b): the rebuild writes `lot_value` into every building's cache (track cap and dirt discount kept); parking reprices from that cache. Test `the_rebuild_keeps_the_track_cap_in_the_cache`. Balance change, numbers in the r37-econ report / todo.

<a id="3"></a>
### 3. Land and property price formula copied 5 times; vacant plots free to some buyers
- **Places:** land term `area*(25+400*v)` at `world/estate/owners.rs:20, :54`, `estate/growth.rs:323`, `world/land_assembly.rs:58`, `world/corp.rs:801`; tier table at `owners.rs:22-26, 55-59`, `growth.rs:315-319`; vacant = 0 at `owners.rs:9-11` (plots_price) and `owners.rs:459` (confirmed); vacant = land price at `world/parking_market.rs:168-173, 431-436, 449-452` and `world/back_lots.rs:315`.
- **What:** One price written five times. A vacant plot is free to a tower, HQ, megablock, mall or densify buyer but costs its land value to land assembly, parking, a corp land buy or a back-lot sale. growth.rs:301-323 is value_of_new pasted inline. parking_market's alley_way and alley_cost paste plot_for_car_park and plot_price again.
- **Consolidate:** `estate/price.rs` with land_price(lot), structure_value, sale_price, value_of_new, plot_price; everyone calls them. Pure refactor first; charging for vacant plots goes in its own commit with a probe.
- **Size / risk:** S / medium. **New.**
- **DONE** [r37-econ] (e19bb612 pure refactor, 73c01e42 balance): `world/estate/price.rs` (land_worth, unit_worth, land_price, plot_price, plots_price, sale_price, value_of_new, worth_new); the five copies, growth's pasted value_of_new, corp's land term and parking's plot_price/alley pastes are gone. A vacant plot now costs its land to every buyer. Tests `one_price_rule_for_land_and_buildings`, `vacant_plots_cost_their_land_to_every_buyer`.

<a id="4"></a>
### 4. Two crime generators
- **Places:** `nd_sim/src/world/services/mod.rs:103, 121-134` (hourly roll then start_crime, confirmed at :133); `world/services/incidents.rs:186-210`; `services/mod.rs:53-55, 63`; `nd_sim/src/crime.rs:63-67, 478-552, 640-670` (offenders and offend()).
- **What:** Services roll random crime per building (suspect: any jobless unhappy citizen; police cut 0.75; night 20-05 x1.6). crime.rs runs offenders (police cut 0.5; night 21-06 x2.0). Only offend() adds hotspot heat, moves money, counts offences and tracks the offender. So the crime map and stats miss part of what the police answer. Share not measured.
- **Consolidate:** crime.rs is the only crime model. Remove the services roll or route it through an "opportunist" path that calls offend(). One deterrence constant and one night window. remote/incidents.rs:19 and three tests need a replacement entry point. Measure crime on fixed seeds; own commit.
- **Size / risk:** M / medium. **New.**
- DONE [r37-people] (1bf18b3e): crime.rs is the one model; the services' hourly roll is its opportunist side (`opportunist_chance`, `start_crime` moved to crime.rs, through `offend_by`); one night window (`crime::is_night`) and one deterrence (`POLICE_DETER`); CRIME_RISK/CRIME_COVER_CUT deleted.
- DONE [r37-merge] (4d5397fd): one police deterrence for offenders and opportunists, 0.75 (the roll's, the stronger); opportunists keep the crime rules' night (21-06 x2.0) at a rate scaled to the old roll's daily total (1.78e-4); drills and the remote `incident crime` are calls with no offence (`World::crime_drill`), so the society demo's served towns no longer count their drill as crime.

<a id="5"></a>
### 5. Police-slot "crime" counts include crashes; burglary treated as violent robbery
- **Places:** `nd_sim/src/crime.rs:118-153` (Offence, Burglary maps to CrimeKind::Robbery); `services/incident.rs:26-38, 61-101, 356`; `world/services/incidents.rs:207`; readers of slot 1 as "crime": `committee/report.rs:306-307`, `nd_app/src/remote/report.rs:1085`, `nd_app/src/ui/emergencies.rs:37, 98` (all confirmed; `world/driving/tests.rs:133` asserts a crash counts there).
- **What:** Two crime enums mapped by hand. A home burglary becomes a violent "robbery" and jumps the dispatch queue. The police slot also counts crash scenes, but the committee ("crime rising"), the API and the Emergencies pane call it crime.
- **Consolidate:** One crime enum (add Burglary, non-violent; keep Offence serde order). Count incidents per IncidentKind, or give committee/API/UI a crime-only counter. Small history migration.
- **Size / risk:** M / low. **New.**
- DONE [r37-people] (7f4eae3e): `CrimeKind::Burglary` (not violent); crash scenes counted (`ServiceStats::crashes_today`, `DayRecord::crashes`); `crimes_today()` / `DayRecord::crimes()` read by the committee, the API (`crime`, new `crash`) and the Emergencies pane. `Offence` stays as the saved tallies' index, mapped one-to-one.

<a id="6"></a>
### 6. Two couple systems (pair_ups vs social partners)
- **Places:** `nd_sim/src/world/life.rs:407-461` (pair_ups; money guard at :433 confirmed), `life.rs:41-47`; `world/social/ties.rs:184-257` (move_in_together, move_into_household); `world/social/mod.rs:100-102`; `world/social/talk.rs:97, 182-186, 276-278`; births `world/life.rs:279-291`.
- **What:** pair_ups hand-rolls a move-in that move_into_household already does, and they disagree: pair_ups moves money only if positive (debt vanishes), drops groceries, skips the property-owner check and never calls leave_building. Ages 20-45 gap 8 vs 18+ gap 12. pair_ups couples get no partner tie, so the social system treats them as single. Births infer couples a third way.
- **Consolidate:** pair_ups sets the partner tie and calls move_into_household; births read the tie (age fallback only for seeded households); one age/gap rule. Pin today's behaviour with a test first.
- **Size / risk:** M / medium. **New.**
- DONE [r37-people] (3e26562c): `pair_ups` sets the partner tie (`World::pair_off`, also used by talks) and moves with `move_into_household`; one age rule `life::may_pair` (gap 12); births take the household's partners (age guess only where no partners are on record).
- DONE [r37-merge] (ce9aa530): `World::birth_couple` is the one reading; the age guess passes over only those with a partner on record (living elsewhere), not the whole household.

<a id="7"></a>
### 7. Two student systems (studies_until vs campus enrolment)
- **Places:** `nd_sim/src/life.rs:51-55`; `world/life.rs:112-134, 297, 361, 415`; `citizens.rs:910-912` (can_work); `corp.rs:108, 654-656`; `world/campus.rs:127, 156-175`.
- **What:** can_work reads only studies_until; life rules read only the campus list; enrolment ignores both studies_until and jobs. So campus students can hold jobs, and studying citizens are never on a campus.
- **Consolidate:** One study status on Citizen set at coming of age; enrol picks from those studying; one Citizen::is_student; one age constant.
- **Size / risk:** M / medium. **New.**
- DONE [r37-people] (568a7fdd, a0c3ffc5): `Citizen::is_student` is the one status (can_work its negation); `life::studies_on` decides once (coming of age, and newcomers under STUDY_UNTIL); the campus enrols/keeps only students (`Corporations::enrolled`); STUDENT_AGES and the 65% hash deleted; a studying newcomer takes no job on arrival.
- DONE [r37-merge] (e6e31fdf, e69ecb55): `life::arrives_studying` is read when immigration draws a household's people, so a studying newcomer is picked no job, post or share of the free jobs (the cause of demo_city's late unemployment at the merge); save migration 22 makes an old save's enrolled students of study age students (job given up, part-time pay), so the roll survives the first midnight.

<a id="8"></a>
### 8. Work shift computed two ways (shift_of vs shift_for)
- **Places:** `nd_sim/src/buildings.rs:1339-1366`; person-level shift_for callers `world/camping.rs:301, 354`, `world/rides.rs:268, 282, 341-342` (confirmed), `world/ferry.rs:319`, `world/rail_travel.rs:127`, `world/food_trucks.rs:200`, `world/islands.rs:958`; shift_of callers in decide.rs, pedestrians.rs, stress.rs and about 10 more.
- **What:** Truck drivers go to work by shift_of, but camping, day trips, carpools and food-truck crews ask shift_for (the building's base shift). The same person is on shift in one system and free in another.
- **Consolidate:** World::shift_of_citizen and free_until; people code uses them; shift_for stays private to staffing.
- **Size / risk:** S / low. **New.**
- DONE [r37-people] (31f7c2f3): `buildings::work_shift` / `World::work_shift` / `World::on_shift` for every people system; `shift_for` is pub(crate) for staffing and `shift_of`.

<a id="9"></a>
### 9. "Free to be picked now" predicate written about 14 times
- **Places:** `world/rides.rs:239-246`, `world/boats.rs:543-562`, `world/camping.rs:290-312`, `world/talk_actions.rs:62-88`, `world/nights.rs:99-100, 438-440, 776-779`, `world/driving/takeovers.rs:12-13, 341-343`, `world/ferry.rs:319`, `world/rail_travel.rs:127`, `world/places.rs:383-392`, `world/pressure.rs:1073`.
- **What:** Each feature re-filters activity, sleep, custody, ward, lorry crews, boats and camping. Only rides excludes lorry drivers; only boats checks on_a_boat; tiredness bars differ. A camper (Visiting) can be pulled into a takeover, its crowd, a ride or a talk action; a lorry driver at the wheel counts as free for talk.
- **Consolidate:** World::availability(id) -> Busy(reason) | Free{at_home, awake}; features keep only their extras.
- **Size / risk:** M / medium. **New.**
- DONE [r37-people] (86afec22): `World::held(id)` is the one list (custody, hospital, heading for a ride, at the wheel of a lorry, out on a boat, away camping); all 14 copies ask it and keep only their own extras.

<a id="10"></a>
### 10. "Find another home" filter copied about 10 times; rent read three ways
- **Places:** `world/trips/household.rs:295-296, 318-320, 388-399`; `world/islands.rs:998`; `world/corp.rs:957, 986`; `world/campus.rs:746`; `world/job_growth.rs:367-368`; `world/pressure.rs:1233`; `world/social/ties.rs:92`; `world/talk_actions.rs:549-553` vs `household.rs:90`, `liveability.rs:354`, `corp.rs:172-188`.
- **What:** Island moves and corp staff housing skip home_cut_off, so they can house people in homes cut off from the walk grid. Rent is read raw, net of rent support, or as rent_due; rent_shortfall (talk actions) uses raw rent while households are charged rent_due.
- **Consolidate:** World::home_offers (base filter) and net_rent(hid, bid); movers keep only their ranking; rent_shortfall uses net_rent.
- **Size / risk:** M / medium. **New.**
- DONE [r37-people] (9a79aed2): `World::offers_home` and `World::rent_felt(hid, bid)` (rent_due net of support) for every mover and `rent_shortfall`; islands and corp staff housing now skip cut-off homes; `pick_building` deleted.

<a id="11"></a>
### 11. Toll price shown flat but charged per lane; placement code written twice
- **Places:** `nd_sim/src/tolls.rs:35-40, 66-79` (cost_for/upkeep_for) vs `:110-122` (flat Booth 4,000 / 60, confirmed at :112); `nd_sim/src/placeable.rs:245, 264`; `nd_sim/src/world/tolls.rs:20-25`; `nd_app/src/tools/buildings.rs:46-97` (status line at :52, tint at :233) vs `nd_app/src/remote/place.rs:33-138` (correct figures at :60-63); `nd_app/src/ui/build.rs:1389`, `ui/build_text.rs:513`; rail name parse `remote/place.rs:35-39, 157-161`, `remote/view.rs:200-206`.
- **What:** A 4-lane toll costs 6,500 and 105/day, but the app's status line and menus say 4,000 and 60/day (right only on 2 lanes). The remote API prints the right figure. More broadly, placing a building and wording the result is written twice (tool and remote) and they differ (plant group MW, access notes, dam step).
- **Consolidate:** Drop the flat Booth arms or derive them from cost_for; one place(w, what, p, opts) -> Placed{paid, upkeep, note} both call; RailFacility::parse/key in nd_sim.
- **Size / risk:** M (toll part S) / low. **New** (like review #11 for roads, but for buildings).
- **DONE [r37-app]** (items 11 and 27 a38c5cff, Build menu f65568a7: TollSize::cost_for/upkeep_for the only price (flat Booth arms deleted, menu quotes QUOTE_LANES); tools::buildings::toll_note/placed_note shared by tool and remote; RailFacility::key/from_key).
- FIX [r37-merge] (216e9800): `site_note` gets its doc comment back.

<a id="12"></a>
### 12. Lodging special-cased in 4 places; quoted price differs from charged price
- **Places:** `world/tourism.rs:22-41, 45-55, 67-75, 325-350, 885-895`; `world/national_park.rs:226-247`; `world/camping.rs:155-163, 392-399`; `world/airports.rs:1104-1160`.
- **What:** Tourists are funded for a cabin at 85 plus tax but charged 42.5 untaxed; a pitch at 28 plus tax but charged 28 untaxed. Hotel, campground and cabin branch separately in four functions. The tourist literal and rooms formula are copied into airports.rs. park_cabin_beds' doc is stale.
- **Consolidate:** One lodging(b) -> Lodging{beds, night_price, taxed, kind} that quotes and charges; one new_tourist() for both arrival paths.
- **Size / risk:** M / low. **New.**
- DONE [r37-people] (f6f7bd81): `World::lodging(b) -> Lodging{kind, beds, night_price, taxed}` quotes and charges (`lodging_quote`); `World::new_tourist` for every arrival path; `night_price_at` deleted.

<a id="13"></a>
### 13. Spendable money and debt answered about 10 ways
- **Places:** `world/talk_actions.rs:91-95` = `world/taxis.rs:92-94`; unclamped copies `taxis.rs:329`, `world/air.rs:251`; debt from pocket `world/stress.rs:288`, `world/social/talk.rs:95`; pooling `world/trips/household.rs:160-170`.
- **What:** spendable_money and wealth_of are the same function. Taxi and drone affordability counts negative pockets. Pockets are pooled at midnight and redrawn only when positive, so a household in the red shows pocket 0 and never gets Debt stress or the talk "in need" outcome.
- **Consolidate:** spendable(id), purse_money(id), in_debt(id) (purse-based) in world/ledger.rs; deliberate variants become named helpers.
- **Size / risk:** S / low. **New.**
- DONE [r37-people] (541cd66d): `purse_money`, `spendable`, `debt_of`, `in_debt` in world/ledger.rs; spendable_money and wealth_of deleted; taxis, drones, stress and talks use them.

<a id="14"></a>
### 14. Rain decided in 4 places
- **Places:** `nd_sim/src/yards.rs:29, 170-172`; `world/tracks.rs:40-42, 202-205`; `nd_app/src/render/climate.rs:23, 99-110`; `nd_app/src/render/citizens.rs:797, 855`; `nd_sim/src/wild.rs:283-290`.
- **What:** Three 0.6 constants and four rules. Deserts get mud and umbrellas but no drawn rain; storms are wet in yards but give no mud or drawn rain. Two sources for the climate.
- **Consolidate:** Weather::precip() -> Option<(Rain|Snow, intensity)> that yards, tracks, the renderer and umbrellas call.
- **Size / risk:** S / low. **New.**
- **DONE [r37-wild]** (05bfcef1): `Weather::precip` / `precip_intensity` read by yards, tracks, the drawn rain, umbrellas and boat shelters; the other constants and the procgen Precip table removed.

<a id="15"></a>
### 15. Three "wild park" flags read by different consumers
- **Places:** `nd_sim/src/parks.rs:71-72, 129-131`; `park.rs:434, 503-509`; `world/parks.rs:67, 571-575, 687-700`; `world/food_trucks.rs:37`; `world/nature_park.rs:86-87`; `nd_app/src/render/wildlife.rs:179-198`; `world/wildfire.rs:138`; `world/camping.rs:44`; `nd_app/src/render/rocks.rs:111`; `nd_procgen/src/buildings/park.rs:162-172`.
- **What:** Preserve button, nature sub-zone and National Park each mark a wild park. Forest density, animals, fire and rocks read the nature flag; litter, dealers and crowds read the Preserve flag. Nature parks get dealers and full litter; Preserve parks never burn and get no wild-forest density. Park flags live in a struct named LotShore.
- **Consolidate:** One ParkKind {Kept, Preserve, Nature, National, Beach} on the park; drop the preserves point list. Save migration.
- **Size / risk:** M / medium. **New.**
- **DONE [r37-wild]** (4ab87458): `parks::ParkKind` + `World::park_kind`; every reader asks `is_wild()`; `ParkState.preserve` removed. LEFT (todo.md): the marks are still saved as three lot flags and the plan's `preserve`; `Parks::preserves` kept (survives lot re-cuts).

<a id="16"></a>
### 16. Park sub-zone flags replayed without the land-use accepts rules
- **Places:** `world/plan/parcels.rs:36-56, 127-160, 166-190`; `world/nature_park.rs:27-60`; `world/shore.rs:29-64`; `nd_sim/src/plan.rs:755-790`.
- **What:** Industry, commercial, beach, nature and national keys share one Option<String>; the valid-key filter is written twice. Land use honours accepts/accepts_in_area, but the beach and nature replays do not, so a parcel can keep Park land use and lose its nature or beach flag. Each brush step replays the plan up to three extra times.
- **Consolidate:** Typed SubZone enum with valid_for(land_use); parcel_zoning yields (land_use, subzone) under the same rules, cached.
- **Size / risk:** M / medium. **Partly planned: Step 4 (#15 incremental zoning)**; the sub-zone replays are new.

<a id="17"></a>
### 17. Protected-ground road bans (dam, National Park) in different checks
- **Places:** `world/national_park.rs:270-295`; `roads/rules.rs:204-207`; `world/dams.rs:229-249`; `world/plan/project_check.rs:365-377`.
- **What:** The National Park ban runs only at draw time (road_refusal); the dam ban runs only in the project check. An Edit-tool widening through a National Park is not refused; dam crossings are refused late. The next protected area would add a third copy.
- **Consolidate:** protected_ground_refusal(points, levels, spec) in roads/rules.rs, called by both road_refusal and project_check.
- **Size / risk:** S / low. **Partly planned: Step 3** (road rules into roads/rules.rs).

<a id="18"></a>
### 18. Off-road permission decided per call site
- **Places:** `nd_sim/src/vehicle.rs:953-956`; `traffic/vehicle.rs:179-181`; `world/vehicles/routes.rs:38-47`; literal true at `world/military.rs:408,464,486`, `world/services/dispatch.rs:301`, `world/services/units.rs:491,495`; false via route_any_lane at `taxis.rs:617`, `food_trucks.rs:487,707`, `car_ferry.rs:496-534`; replans `traffic/routing.rs:1126-1171`; `world/tracks.rs:175-182` plan_offroad (from `industry.rs:920`, `market.rs:1230`).
- **What:** Spawn routing decides off-road per call; every replan uses Car::offroad(). SUV cabs plan and are timed without tracks but re-plan onto them; lorries plan twice.
- **Consolidate:** VehicleProfile::for_vehicle(role, body); spawners pick the model before routing; plan_offroad goes; fleets use plan_route(RouteRequest).
- **Size / risk:** M / medium. **Partly planned: Step 8.3 / #17** (extends it to fleets).
- **DONE [r37-traffic]** (8550e40d): `VehicleProfile::of(role, body, from, either)` / `of_role` is the one source of off-road permission (`vehicle::offroad_capable`, `offroad_by_role`); `Car::offroad` reads the same rule (no siren term). Gone: `with_body`, `route_any_lane(_for)`, the literal true/false at military, dispatch, units, wrecks, enforcement; taxis, food trucks, car-ferry planning and tow trucks use `plan_route`. LEFT: `plan_offroad` stays for industry.rs/market.rs (lane 2 picks the lorry body after routing; todo.md).
- DONE [r37-merge] (e69ecb55, 3547f5ce): save migration 23 gives a siren car with no role (pre-r33 saves) `VehicleRole::Emergency`, so it keeps the tracks; r22_traffic_tests checks the plain route (near lane, else any lane) again.

<a id="19"></a>
### 19. ETA cache ignores the vehicle profile
- **Places:** `world/cars/eta.rs:271-287, 298, 317, 322-332`; `vehicle.rs:1198, 1207`; `world/taxis.rs:341`; `world/trips/travel.rs:555,580,690`.
- **What:** One ETA per cell pair is shared by every profile, so a cab can be timed on a private car's either-side or off-road route for up to 10 minutes.
- **Consolidate:** Put (either_side, offroad) into EtaKey; optionally record net.version per entry.
- **Size / risk:** S / low. **Partly planned:** follow-up to Step 6.2 / #16 and Step 8.3 / #17 (marked done).
- **DONE [r37-traffic]** (af587081): `EtaKey` carries `VehicleProfile::key()`; the cache is `EtaCache::drives` (old `map` ignored on load). Behaviour change, numbers in todo.md.

<a id="20"></a>
### 20. Step 8.2 leftovers: labels and vehicle classes guessed outside VehicleRole
- **Places:** `world/vehicles/mod.rs:205-251` (car_label; catch-all "passing through" at :249, confirmed); `world/insight.rs:98-116`; `world/driving/drivers.rs:76`; `world/military.rs:419-432`; app guesses from bus/cargo/siren in `nd_app/src/render/layers.rs:46-56, 319, 524`, `render/pt_layers.rs:296`, `render/route_view.rs:163-172`, `remote/report.rs:894-901, 1645`, `remote/history.rs:197-205`, `camera.rs:367, 450-454, 534-537`, `overlay/selection.rs:405, 525`.
- **What:** Military motor-pool vehicles (and Airport, Fugitive, Fan cars) read "a curtainsider passing through". The report and history count garbage, tow, patrol, taxi and military vehicles as "cars" while car_kind names them properly. Sizes guessed from bus/cargo instead of the body.
- **Consolidate:** car_label from vehicle_role().label(); VehicleRole::display_class() for the app; sizes from car.model.body; a test that only Through labels as "passing through".
- **Size / risk:** S / low. **Planned: Step 8.2 / #4** (these readers were not migrated).
- **DONE (sim side) [r37-traffic]** (9bc1ef1b): `car_label` says 'passing through' only for `VehicleRole::Through`; `VehicleRole::display_class()` (`DisplayClass`) for the app. LEFT: the app readers (lane 5), insight.rs trip_kind (lane 3), drivers.rs `pro` (would change driver profiles; todo.md).
- **DONE [r37-app]** (71f35bb2 (app readers): nd_app vehicle_kind.rs (class from vehicle_role, size from the body); report/history count by role, report.traffic.by_role. Sim car_label filed for lane 4).

<a id="21"></a>
### 21. "Heavy vehicle" means cargo.is_some()
- **Places:** `traffic/vehicle.rs:324`, `traffic/follow.rs:57`, `traffic/hazard.rs:31`, `traffic/kerb.rs:31`, `traffic.rs:517`, `world/tolls.rs:115`; unused `vehicle.rs:136-138` is_truck.
- **What:** Military lorries, garbage and tow trucks and empty fleet vans drive, climb and pay tolls as cars.
- **Consolidate:** Car::heavy() = body.is_truck() || cargo; call it at the six sites. Check jam probes (behaviour change).
- **Size / risk:** S / medium. **New.**
- **DONE [r37-traffic]** (227e0085): `Car::heavy()` (freight, or a lorry body bar a delivery van) at speed, climb, hazard width, gone record and tolls. Behaviour change, numbers in todo.md.
- NOTE [r37-merge] (3547f5ce): `traffic/kerb.rs`'s lorry gate stays by the load (the body is set after the spawn), now said there.

<a id="22"></a>
### 22. Builder crew size and site pace written several ways
- **Places:** `nd_sim/src/buildings.rs:321-349, 1080`; `nd_sim/src/builders.rs:40, 58, 64, 134-146`; `world/builders.rs:238-243, 270-273, 284-288, 299`; `world/construction.rs:150, 460`; `world/dirt.rs:405-411`.
- **What:** r34 says one 4-man crew a site, but out-of-town sites still hire 3+floors/2 and estimates pay for 3+floors/2 men (13 on a 20-floor job). The tick multiplies pace inline with CARRY_PACE, the inspector's site_pace omits it (a carried site shows 100% while at 80%), and the ETA ignores hands and market slowdown. The out-of-town 0.75 appears three times.
- **Consolidate:** crew_for_site(floors) for hiring, estimates and hands_pace; site_pace returns the full product used by tick, card and ETA; one out_of_town_factor.
- **Size / risk:** S / medium (balance; check r34_builders_probe). **New.**
- **DONE** [r37-econ] (edcc906a): one crew a site (`builders::CREW_SIZE` hired at the gate and paid in estimates; `Construction::crew` gone); one out-of-town rule `builders::firm_pace` (`Construction::pace`, `World::outside_pace` and dirt.rs's copy gone); `World::site_pace` = hands x `site_factor` (carrying x firm) read by the tick, the inspector line and `site_work_hours_left` (inspector ETA) and `site_opens_day`. Left: parks.rs's park-site step (Lane 1's file) still uses the full-crew step. Test `one_out_of_town_pace`.
- MEASURED [r37-merge]: the one-crew rule is the biggest lever on the demo's late unemployment: an out-of-town site hires 4 at the gate where it hired 3+floors/2, about 150-300 fewer jobs in the demo's rebuild days. Days 18-22 out of work over demo seeds 1-16: merge 12.5%, merge with the old crew sizes 6.9%; over seeds 1-24 main 9.5%, wild+econ 10.0%. Kept (it is the audit's intended rule); demo_city's late check has little headroom (todo.md).

<a id="23"></a>
### 23. Remote API turns ids into a Selection in 3 parsers
- **Places:** `nd_app/src/remote/inspect.rs:230-426, 516-631`; `remote/follow.rs:17-70`; `remote/camera.rs:90-163`; `remote/view.rs:240-262`; `nd_app/src/selection.rs:61-89`.
- **What:** Accepted kinds differ: camera follow refuses drones, follow refuses ships, inspect has no rv/food_truck/machine. selection() reports "parked_car"/"metro_train" which no parser accepts back.
- **Consolidate:** Selection::from_json and Selection::key from one SelectKind table; all commands use it.
- **Size / risk:** M / low. **Partly planned: Step 11.2 / #42** (remote parsers not named).
- **DONE [r37-app]** (30a94756: remote/select_kind.rs, the one table every command parses through).

<a id="24"></a>
### 24. inspect and selected build the same detail twice
- **Places:** `remote/inspect.rs:237-295, 406-426, 444-497`; `remote/view.rs:265-280, 1289-1307`; callers `nd_app/src/flags.rs:157`, `remote/flags.rs:20,38`, `remote/dispatch.rs:988`.
- **What:** inspect adds 9 building sections that `selected` and Flag-for-Claude snapshots lack; drones have two schemas; some kinds come back wrapped, some bare.
- **Consolidate:** One detail_json(sim, sel, opts) per kind used by inspect, selected and flags.
- **Size / risk:** S / low. **Partly planned: Step 11.1 / #22.**
- **DONE [r37-app]** (30a94756: inspect::detail_reply used by inspect, selected and flags; one drone schema).

<a id="25"></a>
### 25. Camera pose per kind written twice
- **Places:** `nd_app/src/camera.rs:360-413, 427-524, 530-612`.
- **What:** Since the review it has drifted further: POV uses the depot bay pose and chase does not; chase puts metro-platform citizens underground and POV does not.
- **Consolidate:** As Step 11.2: one subject(sim, sel) both cameras read.
- **Size / risk:** M / low. **Planned: Step 11.2 / #42.**
- **DONE [r37-app]** (a09a1ade: camera::subject read by thing_pose and chase_subject).

<a id="26"></a>
### 26. Zone tool target encoded 4 ways
- **Places:** `nd_app/src/tools/state.rs:144-159, 1101-1145`; `ui/build.rs:324-332, 396-423`; `remote/tool.rs:150-206, 351-358`; `remote/planning.rs:136-170, 614-622`.
- **What:** Five booleans set by hand in UI, remote tool and remote paint. `tool {kind: beach}` after an unzone keeps erasing (never clears unzone); name spellings differ.
- **Consolidate:** One ZoneTarget enum with parse/key/label used by ToolState, Item::Zone and remote.
- **Size / risk:** M / low. **New.**
- **DONE [r37-app]** (f65568a7: tools::ZoneTarget with parse/key/label, set_zone).

<a id="27"></a>
### 27. Remote report and UI copy sim thresholds; alerts disagree with the sim
- **Places:** `nd_app/src/remote/report.rs:33, 36, 43, 46-47, 60, 1357, 1561-1563`; `nd_sim/src/world/food_need.rs:338-347`; `world/power.rs:598, 628` (literal 0.6, confirmed); `world/power_map.rs:17, 21`; `world/market.rs:737`; `homeless.rs:669`; `nd_app/src/ui/directory.rs:649`; `ui/inspector/building.rs:123`; `render/lights.rs:383`; `world/develop.rs:41-43`; `committee/rules.rs:146-150`; `committee/report.rs:269`.
- **What:** Most copies agree today, but: the food-staff alert omits kitchens and restaurants (sells_food includes cooks_meals); the report recounts unemployment including builders away on out-of-town sites while serialising the sim's figure too, so one reply has two shares; the API alert fires at 15%, the committee at 10%.
- **Consolidate:** Import HUNGRY_NOW, STARVING_DAYS, RENT_STRESS_SHARE, sells_food; add power::UNPOWERED_BELOW; use FULL_SHARE/DARK_SHARE; the alert reads e.unemployment_share() and one shared constant.
- **Size / risk:** S / low. **Partly planned: Step 11.1 / #22** (CityAlert).
- **DONE [r37-app]** (a38c5cff: report imports the sim's cut-offs, power::UNPOWERED_BELOW, sells_food, Economy::HIGH_UNEMPLOYMENT; committee side filed for lane 3).
- DONE [r37-merge] (216e9800): the People pane's warning reads `Economy::HIGH_UNEMPLOYMENT` too; REMOTE.md documents the alert's threshold (over 10%, was >= 15%). The committee's rezone suggestion (`committee/proposals/suggest.rs` 0.08) is still its own figure (filed).

<a id="28"></a>
### 28. Insight tag tables kept in step by hand
- **Places:** `nd_sim/src/insight.rs:280, 358` (ERRAND_NAMES[15] = "other", confirmed); `world/insight.rs:9-59` (FoodTruck => 15); `nd_app/src/remote/insight.rs:89, 110, 271`.
- **What:** Food-truck errands show as "other" in replay and inspect.
- **Consolidate:** Activity/Errand tag() and key() from one frozen table; names index it; a round-trip test.
- **Size / risk:** S / low. **New** (in the spirit of Step 11.3 / #43).
- DONE [r37-people] (20466d31): `insight::errand_tag` beside ERRAND_NAMES (15 = food_truck); `errand_name`/`act_name` for the app; round-trip test.

<a id="29"></a>
### 29. Two per-citizen trip recorders
- **Places:** `world/insight.rs:306-320`; `world/travel_history.rs:89-117`; `world/trips/travel.rs:154-155, 205-206, 244-251`; log_leg only at `world/rides.rs:88, 373`, `world/enforcement.rs:816`, `world/cars/commute.rs:73`; `insight.rs:326-336`; `travel_log.rs:20-30`.
- **What:** Both stores record recent trips per citizen with different mode encodings. Lifts, school runs, pound walks and commute legs reach only TravelBook, so inspect history misses them.
- **Consolidate:** One World::record_leg writing one record (with optional mode-choice data); one mode encoding.
- **Size / risk:** M / low (recording only). **New.**
- DONE in part [r37-people] (f5d26e42): `World::record_leg` is the one entry (both stores, one mode bridge `travel_log::insight_mode`); lifts, school runs, pound walks and commute legs now reach insight. Left: one stored record instead of two stores (filed).

<a id="30"></a>
### 30. Two street-danger ledgers
- **Places:** `world/journeys.rs:18-25, 144-156, 611-640`; `world/people_danger.rs:59-70, 104-132`.
- **What:** Car crashes keyed by position, pedestrian danger by segment id. The Dangerous Streets concern reads only car crashes, so people being hit never raise it; stored segment ids can point at the wrong street after a rebuild.
- **Consolidate:** One DangerLog keyed by position (until Step 6 stable ids) with kind CarCrash|PersonHit|NearMiss; the concern counts people hit.
- **Size / risk:** M / medium. **New.**
- DONE in part [r37-people] (4b124126): `World::harm_per_segment` reads crashes and people hit by position; the concern counts people hit. Left: one stored DangerLog (filed).

<a id="31"></a>
### 31. "How wooded is this ground" answered three ways; fire fuel ignores the forest
- **Places:** `nd_sim/src/vegetation.rs:34, 89, 139-183, 423-465`; `world/wildfire.rs:124-158`; `world/national_park.rs:183-190`; `nd_app/src/render/wild.rs:191`; `nd_procgen/src/terrain/forest.rs:54-63, 126-182, 300-325`.
- **What:** WildField::density is the rule, but fire fuel, National Park scenery and the snag count read site_cover and fall back to constants on generated maps (fuel 0.7 everywhere, scenery 0.4). Fire spreads the same through meadow and forest. The Grove cut-off 0.42 and the slope/relief formula are each written twice.
- **Consolidate:** World::wild_density_at(p) over the cached field; fuel = f(density, class); move Cover::of beside WOODED_DENSITY; one Site::from_samples.
- **Size / risk:** S / medium (fire balance; check wild tests). **New.**
- **DONE [r37-wild]** (c529b560): `World::wild_density_at` (the cached `WildField`) is the one answer; fuel = `vegetation::fuel(density, class)`; National Park scenery reads the density. LEFT (after r36-trees, todo.md): forest.rs `Cover::of` cut-offs and its `Site` formula.

<a id="32"></a>
### 32. Open-ground and road-corridor tests rebuilt per nature layer
- **Places:** `nd_app/src/render/ground.rs:43-133` (NearWays, Corridors), `:197-282`, `:357-372, 419-458` (OffLots, ZoneBins); `render/rocks.rs:22, 62-69, 97-123`; `render/wildlife.rs:196-199, 530, ~600-612`; `render/wild.rs:180`; `nd_sim/src/world/wildfire.rs:127-140`; `world/clearings.rs:21-39`; `vegetation.rs:480-506`; `nd_app/src/machine_select.rs:83-85`; `render/cleanup.rs:360`; `nd_procgen/src/terrain/forest.rs:456`.
- **What:** The zones + cleared-ground bins are built identically in ground.rs and rocks.rs. Road clearance has drifted: trees use corridor+2 m, rocks a flat 14 m (so rocks can sit on a wide avenue's pavement), fire and burnt patches 7 m, pickers half_width+3 m (copied twice). Water 6 m vs 5 m. bf64496b ("scatter keeps off burnt ground again, lost in the merge") is proof this already drifted once. Three copies of the bin grid (the row check only works because grids are square). This also breaks review rule 3 (the sim decides).
- **Consolidate:** RoadNetwork::in_corridor(p, margin); one sim-side OpenGround (open(p), stamp) queried by forest, scatter, rocks, wildlife and fuel_at; one generic Bins<T>.
- **Size / risk:** M / medium. **New.**
- **PARTLY DONE [r37-wild]** (6f22ae67): `World::in_way_corridor` (corridor + ROAD_MARGIN) for the fire; rocks use `ground::Corridors` (+4 m). LEFT (after r36-trees, todo.md): one OpenGround and bin grid, water 6/5 m, pickers (r37-app).

<a id="33"></a>
### 33. Three passes plant trees and rocks on the same open land
- **Places:** `nd_procgen/src/terrain/mod.rs:111, 137-232` (scatter_nature, "the old scatter"); `terrain/forest.rs:33, 431-475`; `terrain/rocks.rs:324, 377`; `nd_app/src/render/ground.rs:274-281`; callers `vacant.rs:557`, `golden_tests.rs:512`.
- **What:** scatter_nature still draws lone trees, scrub and boulders over land the forest field and rocks.rs now cover, so they stack. The scatter never reads World::vegetation, so felled or burnt ground keeps its scatter trees.
- **Consolidate:** Forest field = only trees and bushes; rocks.rs = only boulders; scatter keeps ground tufts or goes. Every pass reads one open-ground test (#32) and tree_loss.
- **Size / risk:** M / medium (visible look change; goldens). **New.**
- **DONE [r37-wild]** (af3d89d0): the scatter draws ground tufts only; trees/bushes are the forest's, boulders rocks.rs'. LEFT: the forest survey's old-scatter helper, golden re-bless.

<a id="34"></a>
### 34. Forest and rock LOD copied and drifted
- **Places:** `nd_app/src/render/rocks.rs:47-53, 201-213`; `render/ground.rs:527-578`.
- **What:** 3da8e656 fixed rock LOD to measure camera height over ground; forest LOD still measures from sea level, so on a high site full trees show only when very close. Rocks ignore the Low setting.
- **Consolidate:** One NatureLod helper both call.
- **Size / risk:** S / low. **New.**

<a id="35"></a>
### 35. ForestField built three ways
- **Places:** `render/ground.rs:393-395`; `render/buildings.rs:288`; `render/wildlife.rs:525-529`.
- **What:** Kept lot trees ignore preserves; the wildlife field's cache key lacks landscape.version and goes stale after land changes.
- **Consolidate:** One cached forest_field(w, flora).
- **Size / risk:** S / low. **New.**

<a id="36"></a>
### 36. car_pose no longer matches sync_cars
- **Places:** `nd_app/src/render/vehicles.rs:528, 690-790, 903-909`; `render/convoys.rs:69`; `render/emergency.rs:376-397`; `render/dust.rs:89-92`.
- **What:** car_pose's doc claims it matches the per-frame pose, but sync_cars now adds steering follow and track bob. Convoy light bars slide off cars in turns and do not bob on dirt; emergency units use the old pose.
- **Consolidate:** sync_cars writes a DrawnCarPose map; other drawers read it, with car_pose as fallback.
- **Size / risk:** M / medium. **New.**

<a id="37"></a>
### 37. Dust and street steam copied; neither dims at night
- **Places:** `render/dust.rs:23-131`; `render/street_steam.rs:22-124`; `render/haze.rs:140, 156-171`; `render/grime.rs:138, 198-211`; `render/climate.rs:364, 414-422`.
- **What:** dust.rs and street_steam.rs are near line-for-line copies; the puff texture is uploaded five times. Haze, grime and climate shade puffs by sun; dust and steam stay bright at night.
- **Consolidate:** PuffAssets resource and a PuffPool helper that applies smoke_light.
- **Size / risk:** M / low. **New.**

<a id="38"></a>
### 38. Harbour and solarpunk lamps cast no light
- **Places:** `nd_procgen/src/buildings/parts/site.rs:80-91`; `buildings/harbour.rs:178-185`; `buildings/solarpunk.rs:422-432`.
- **What:** One lamp style adds a light point but no night mark; the others add a night mark but no light point.
- **Consolidate:** One lamp part that registers both.
- **Size / risk:** M / low. **Planned: Step 10.6 / #49.**

<a id="39"></a>
### 39. Scrap heap copied; only one copy has the z-fight fix
- **Places:** `nd_procgen/src/buildings/parts/props.rs:7-37` (callers estates.rs:174, glasscampus.rs:845, industrial.rs:66, works.rs:88); `buildings/patchwork.rs:1325-1356`; tyres `kit/props.rs:12-17`, `props.rs:30-36`, `vacant.rs:269-275`.
- **What:** Only patchwork snaps tops so none are coplanar; the shared copy z-fights in four styles. Three tyre stacks.
- **Consolidate:** One plane-safe scrap heap with a materials argument; all tyres call kit::tyres.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (4594e57e: parts::scrap_heap (plane-safe) with a materials argument; tyres via kit::tyres).

<a id="40"></a>
### 40. Units-per-container constant 40 vs 25/50
- **Places:** `nd_sim/src/ports.rs:705, 748-750`; `containers.rs:66, 223, 985-987`; `world/water/ships.rs:287, 304, 311-314`; `world/containers.rs:412-413, 438-441`; `world/market.rs:710`; `world/forwarders.rs:20`; `world/water/docks.rs:286`.
- **What:** Crane counts match tracked boxes when container tracking runs, but the fallback crane sizing and quay exports use 40 units a box while forwarders fill at 50. Two ship caps (14 and 24).
- **Consolidate:** containers::BOX_UNITS and boxes_for_load are the only rule; delete ports::CONTAINER_UNITS.
- **Size / risk:** S / low. **New.**
- **DONE** [r37-econ] (c8a5ded3): `ports::CONTAINER_UNITS`, `ports::MAX_BOXES` and `ports::boxes_for` gone; quay exports leave in fortys (`containers::full_load(true)`, as forwarders fill) up to `SHIP_BOXES`; boxes_in counts as the deck did. Test `one_rule_for_goods_to_a_box`.

<a id="41"></a>
### 41. Unit letting copied; daily allowances overshoot
- **Places:** `world/tenants.rs:48, 64-67, 549-650`; `world/malls.rs:93`; `megablock.rs:61`.
- **What:** let_megablock_units copies let_units' loop. Allowance is checked before a 2-unit let, so megablocks can let 6 (cap 5) and malls 3 (cap 2). Two constants named LETS_PER_DAY (8 and 5).
- **Consolidate:** LetClass table and one let_host loop checking the allowance per unit.
- **Size / risk:** S / low. **New.**
- **DONE** [r37-econ] (6343d6f9): `tenants::LetClass` table (Street 8, Mall 2, Mega 5, Ferry 4 a day; units a building a day) and one `let_units` loop checking the allowance per unit; `let_megablock_units` and the four constants gone. Test `one_letting_table_for_every_kind_of_host`.

<a id="42"></a>
### 42. Hire filter copied 3 times; talk actions skip the access check
- **Places:** `world/trips/population.rs:51-66`; `world/job_growth.rs:263-264`; `world/talk_actions.rs:227-238`.
- **What:** A talk action can hand out a job at a port or rail building with no access.
- **Consolidate:** fn hires_now(...) in population.rs for all three.
- **Size / risk:** S / low. **New.**
- DONE [r37-people] (86afec22): `World::hires_now` for arrivals, job moves, talk actions and a friend's word.

<a id="43"></a>
### 43. Bonfires ignore the fire ban that campfires obey
- **Places:** `nd_sim/src/shore.rs:105-113, 132`; `world/shore.rs:496-515`; `nd_procgen/src/buildings/shore.rs:728-731, 797`; `nd_sim/src/wild.rs:57-58, 290-296`; `world/camping.rs:165-192`; `nd_app/src/render/wild.rs:307-320`.
- **What:** Beach bonfires burn on ban days; hours differ (19:00-23:30 vs 19:00-01:00).
- **Consolidate:** One evening_fire_lit(kind, hour, ban) for both.
- **Size / risk:** S / low. **New.**
- **DONE [r37-wild]** (fee6bb63): `wild::evening_fire_lit(OpenFire, hour, ban)` for campfires and bonfires; bonfires obey the ban.

<a id="44"></a>
### 44. City parking lots priced two ways
- **Places:** `nd_sim/src/enforcement.rs:263-289, 325-398`; `world/parking.rs:23, 96`; `placeable.rs:244, 263, 283`; `world/services/fire.rs:11-17`; `world/services/tests.rs:107`.
- **What:** Placement charges by plot area, but the menu and fire-repair bills use the old fixed size prices.
- **Consolidate:** Placeable cost/upkeep take the site; civic_value reads CityLot.area. Own commit (repair bills change).
- **Size / risk:** S / low. **New.**
- **PARTLY** DONE [r37-econ] (112b5a7d): `CityLot::build_cost` (by plot area) is the repair bill's base (`civic_value`, a 4-line read in services/fire.rs). LEFT (Lane 5): the build menu's `Placeable` cost/upkeep still quote the fixed size prices.

<a id="45"></a>
### 45. National Park layout skipped when only the trails change; park layout sequence copied
- **Places:** `world/mod.rs:1501-1514`; `world/migrations.rs:226-233`; `world/nature_park.rs:99-107`; `world/national_park.rs:22-58, 137`.
- **What:** National Park lookouts and cabins relayout only when the lot set changes, so a replan that moves trails leaves them on old trails. The park-ground step sequence is copied in rebuild_walk and the migration.
- **Consolidate:** One plan_park_grounds() including National Park layout keyed on lots and trails.
- **Size / risk:** S / low. **New.**
- **DONE [r37-wild]** (80445863): `World::plan_park_grounds()` for rebuild_walk and migration 8, ending with the National Park relayout.
- CHECKED [r37-merge]: the relayout on every rebuild_walk timed on dc2_camp (see todo.md, r37-merge line).

<a id="46"></a>
### 46. Compass names use opposite norths
- **Places:** `nd_app/src/drive.rs:375-386`; `ui/junction.rs:127-142`; `toll_select.rs:71,74`; `nd_sim/src/world/boats.rs:37-43`; `world/airports.rs:1425-1430`; `committee/report.rs:116-117`; `landscape/tiles.rs:89-128`.
- **What:** On generated maps tile and map-edge names call +y north; everything else calls -y north.
- **Consolidate:** One geom::compass8(dir); Harvey decides whether generated-map tile names change.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (3138c8f0: geom::compass8/bearing_deg; generated-map tile names left for Harvey).
- FIX [r37-merge] (216e9800): `smoothstep`'s doc comment back on it (bearing_deg was inserted under it).

<a id="47"></a>
### 47. Road piece "level" worded two ways in one reply
- **Places:** `nd_app/src/remote/inspect.rs:375, 390-399`; `road_select.rs:180-195`; `remote/road.rs:45`.
- **What:** inspect returns "ground" and "embankment" for the same piece; the heights block is built twice.
- **Consolidate:** Use road_select::level and build the heights once.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (30a94756: road_select::level in both blocks, heights built once).

<a id="48"></a>
### 48. Vehicle and ship dimensions copied across crates
- **Places:** `nd_app/src/ferry_select.rs:149-156`; `nd_sim/src/ports.rs:906-927`; `nd_procgen/src/terrain/docks.rs:35-44`; `nd_app/src/render/boats.rs:231-236`; `rv_select.rs:11-13` vs `nd_procgen/src/society.rs:313`; `overlay/selection.rs:405, 525`; `truck_select.rs:11-17`; semi length `nd_procgen/src/vehicles.rs:328-370, 709, 2184` vs `nd_sim/src/vehicle.rs:430-463` (callers `camera.rs:741`, `render/parked.rs:72`, `render/stunts.rs:247-248`); 6 oriented-box pick tests (`rv_select.rs:16-31`, `truck_select.rs:19-31`, `boat_select.rs:12-25`, `toll_select.rs:23-37`, `train_select.rs:90-98`, `ferry_select.rs:160-173`).
- **What:** Yacht 18x5 m in the sim but 22x6 in the mesh table; ship pick widths 1-2 m wider than Ship::beam_of; every semi framed and parked as 16.5 m though drawn at 11.4 or 16.8; car outline widths guessed from bus/cargo. The pick box test is pasted six times.
- **Consolidate:** Ship::length_of/beam_of, BodyType::length(boxed) and Rv::size in nd_sim as the only tables; one in_box pick helper (fits the SelectKind table).
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (a546a122 and 45141864: selection::in_box, Ship::beam_of picks, rv_size, vehicles::model_length; yacht mesh size filed).
- FIX [r37-merge] (216e9800): `body_length` and `rv` get their doc comments back (model_length, rv_size were inserted under them).

<a id="49"></a>
### 49. Tree species, size and tint rules spread over 5 places
- **Places:** `nd_procgen/src/terrain/forest.rs:560-585`; `trees.rs:142, 146-164, 546, 699-705, 961, 1014-1066`; `terrain/mod.rs:198-231`; `buildings/park.rs:296-307, 470-486`; `buildings/architects.rs:72, 444-452`; `buildings/parts/site.rs:60-63`.
- **What:** Birch leaves tinted twice; three BIRCH_BARK values (forest's is never seen); palm bark x1.4 wild vs x1.3 planted; one park wood is temperate in every climate.
- **Consolidate:** One species/size/colour API in trees.rs; tint once; delete forest's birch arms.
- **Size / risk:** M / low. **New.**

## B. Parallel systems

<a id="50"></a>
### 50. A store's own car park built by two systems
- **Places:** `world/parking_market.rs:112-196, 205-280`; `world/back_lots.rs:161-198, 247-259, 330, 517`; `estate.rs:968-1000`; `buildings.rs:743, 1185`.
- **What:** r18 buys a touching plot as a separate Parking building; r26 takes a landlocked back plot as back_spaces on the store. Neither checks the other, so a store can hold both. Capacity counted two ways; eligibility gates copied. back_lots.rs:252 lists mall forms instead of Form::is_mall.
- **Consolidate:** has_own_car_park(bid) guard now; later one model (r18 records its purchase as BackUse::CarPark).
- **Size / risk:** M / medium. **New** (Step 7.4 covers other buyers, not these).
- **PARTLY** DONE [r37-econ] (173aeeff): `World::has_own_car_park` guard on both buyers (one car park a store); `Form::is_mall` used. LEFT: one model (r18 recording its purchase as `BackUse::CarPark`), capacity counted one way. Test `a_store_holds_one_car_park_not_one_of_each_kind`.

<a id="51"></a>
### 51. Tourists walk on a second mover
- **Places:** `nd_sim/src/tourism.rs:9`; `world/tourism.rs:428-492`; `world/trips/travel.rs:714-756`; `world/pedestrians.rs`, `world/people_danger.rs`.
- **What:** Tourists step a polyline with no crossing, light or danger logic; footfall is a copy of settle_footfall credited at planning, not arrival.
- **Consolidate:** Now: one credit_footfall used by both (S). Later: tourists use the citizen walker (L).
- **Size / risk:** L (footfall part S) / medium. **New.**
- Footfall part DONE [r37-people] (0ddfb0c4): `World::credit_footfall` for citizens and tourists. Left: tourists on the citizen walker; credit on arrival (filed).

<a id="52"></a>
### 52. Emergency fleet built outside the vehicle pipeline; two police light bars
- **Places:** `nd_app/src/render/emergency.rs:79-192, 389`; `render/convoys.rs:21-28, 58`.
- **What:** Fire engines, police cars and ambulances are hand-built box meshes with no LOD. Two light bars differ in colour, strength and flash rate (5 vs 3 per second).
- **Consolidate:** Emergency BodyTypes drawn through VehicleRender; one LightBar (S on its own).
- **Size / risk:** L / medium. **New.**
- **DONE [r37-app]** (3e86769d (light bar only): emergency::flash_on and lens colours shared with convoys; bodies via VehicleRender left).

<a id="53"></a>
### 53. Building sites and ground clean-ups are two contract systems
- **Places:** `world/builders.rs:48-50, 210-243, 272-312, 326, 350-366, 904, 990, 998`; `world/dirt.rs:53-72, 361-427`.
- **What:** Clean-ups have their own contract fields, re-let check, crew and hands functions. The "open contractor" test is pasted 5 times beside is_contractor; has_local_trade rescans every building per site.
- **Consolidate:** CleanupJob gets SiteContract; one let_job/job_hands/job_crew over CrewJob; contractors() iterator; local_trade memoised per tick.
- **Size / risk:** M / low. **New.**
- **PARTLY** DONE [r37-econ] (bc338441): one `open_contractor` test and `World::contractors()`; the five pasted copies gone. LEFT: CleanupJob onto SiteContract with one let_job/job_hands/job_crew (saved data), has_local_trade memo. Test `contractors_lists_the_open_yards_only`.

<a id="54"></a>
### 54. Three fire models via ad-hoc Incident flags
- **Places:** `services/incident.rs:276-287`; `world/services/fire.rs:50-72`; `world/eboats.rs:1062-1080`; `world/wildfire.rs:17, 38-40, 117-118, 156-160, 265-268`; `services/mod.rs:86, 277-283`; `nd_app/src/render/emergency.rs:416`; `remote/incidents.rs:120`.
- **What:** Firefighting power has three formulas (brush fires ignore fireboats); services.fires() omits !wildfire while others include it; two SPREAD_EVERY constants (one shadows the other); duplicate counters.
- **Consolidate:** FireSite enum on Incident; Incident::is_building_fire(); one fire_power(); rename the brush constant.
- **Size / risk:** M / low. **New.**
- DONE in part [r37-people] (e44c79a8): `Incident::fire_site` / `is_building_fire`, `World::fire_power` (building, boat and brush fires), `BRUSH_SPREAD_EVERY`; the unused `services.fires()` deleted. Left: a saved FireSite in place of the flags; the app's copy of the filter (lane 5) (filed).

<a id="55"></a>
### 55. Fire flames and smoke drawn by four drawers
- **Places:** `render/emergency.rs:182-192, 271, 433-511`; `render/wild.rs:332-367`; `render/fire_scene.rs:121-135, 212`.
- **What:** Building and boat blocks pasted; brush fires rebuild the flame mesh with different tongues; three identical flame materials; flicker formula copied.
- **Consolidate:** FireAssets resource and one pose_fire().
- **Size / risk:** M / low. **New.**

<a id="56"></a>
### 56. Two patrol fleets (services units vs wardens)
- **Places:** `world/services/units.rs:22-128`; `world/services/place.rs:288`; `world/enforcement.rs:94-188`; `enforcement.rs:137-147`.
- **What:** Parking wardens have their own list, staffing, beat picker (on the world RNG, so turning enforcement on shifts other systems' draws), go-home and cleanup.
- **Consolidate:** UnitKind::Warden on the services unit machinery; keep only ticketing in enforcement.rs. Fingerprint changes; save migration.
- **Size / risk:** L / medium. **New** (related to Step 8.2).
- Not done [r37-people]: L, and enforcement.rs is lane 2's; filed (the world-RNG beat picker first).

<a id="57"></a>
### 57. Visitor-site books written three times; NationalPark copies its name
- **Places:** `nd_sim/src/attractions.rs:140-160`; `wild.rs:71-84, 136-161`; `world/national_park.rs:40-67, 206, 217-219, 259, 334-345`; `world/parks.rs:85-110`.
- **What:** NationalPark has no tourists_yesterday; relayout copies 7 book fields by hand; the park name is copied once and goes stale after a rename.
- **Consolidate:** One SiteBook with roll(); NationalPark reads its name from ParkState.
- **Size / risk:** M / low. **New.**
- **DONE [r37-wild]** (80445863): `attractions::SiteBook` for landmarks, National Parks and campgrounds; National Park name from its park; save migration 22.
- DONE [r37-merge] (3be015b6): `NationalPark::with_books_of` keeps an old save's legacy book fields through migration 8's relayout, for migration 21.

<a id="58"></a>
### 58. AttractionKind repeats 20 landmark ServiceKinds
- **Places:** `nd_sim/src/tourism.rs:95-233`; `services/kinds.rs:320-322, 838`; `world/tourism.rs:97-98, 751`.
- **What:** Adding a landmark takes six edits; the stadium sight closes an hour before the stadium.
- **Consolidate:** AttractionKind::Landmark(ServiceKind); hours from ServiceKind::hours.
- **Size / risk:** M / low. **Partly planned: Step 11.3 / #43** (ATTRACTION_AREA only).
- Hours part DONE [r37-people] (0ddfb0c4): the stadium sight keeps `ServiceKind::Stadium.hours()`. Left: `AttractionKind::Landmark(ServiceKind)` (saved enum, migration; Step 11.3) (filed).

<a id="59"></a>
### 59. PressureKind mirrors 32 BusinessKinds
- **Places:** `nd_sim/src/pressure.rs:110-320`.
- **What:** A pure 1:1 variant map with its own ALL, label and key tables.
- **Consolidate:** A catalogue pressure column; PressureKind becomes a thin wrapper.
- **Size / risk:** M / low. **Planned: Step 7.1 / #12.**
- **PARTLY** DONE [r37-econ] (8060672c, Step 7.1 part): the catalogue's `pressure` column holds the pressure-to-business map; `PressureKind::business`/`of_business` read it (the 32-arm match is gone). LEFT: PressureKind's own label/key tables (API wording). Test `each_pressure_is_one_catalogue_row`.

<a id="60"></a>
### 60. ResidentialSpec, CommercialSpec and Look share 10 variants
- **Places:** `nd_sim/src/districts.rs:131-320`.
- **What:** Each new look touches three enums with their own ALL/label/key/parse.
- **Consolidate:** LookDef row per look.
- **Size / risk:** M / low. **Planned: Step 10.3 / #29 and Step 11.3 / #43.**

<a id="61"></a>
### 61. Same object modelled twice in render (Chinook, gulls, military lorries)
- **Places:** Chinook `render/airlift.rs:31-41, 150-195` vs `render/military.rs:386-440` (and `render/air.rs:107-108, 189-197` uses real dt); gulls `render/gulls.rs:47-53, 100-112`, `render/fishing.rs:124-139, 255-270`, `render/wildlife.rs:418, ~618-635`; parked military lorries `render/military.rs:37-53, 283-314` vs `nd_procgen/src/vehicles.rs:306, 1310-1322, 2357, 2374`.
- **What:** Base Chinooks have no rotor blur disc and duplicate assets; three gull models; a parked motor-pool lorry looks unlike the same lorry driving.
- **Consolidate:** ChinookAssets + pose_chinook; wildlife's gull mesh + one circle_flock; bays drawn with vehicles::draw_parked.
- **Size / risk:** S / low. **New.**

## C. Duplicated rules likely to drift

<a id="62"></a>
### 62. Buy-plots neighbour filters per buyer
- **Places:** `world/towers.rs:235-238`; `world/corp.rs:569-572, 733`; `estate/elite.rs:208-211`; `estate/growth.rs:856-859`; `estate/owners.rs:458-464`; `world/campus.rs:458-462`; `world/parking_market.rs:164, 630-633`; can_rehouse only at `growth.rs:331, 578`.
- **What:** Each buyer has its own "plain neighbour plot" bar; tower, HQ, megablock and mansion primary plots still skip the rehousing gate.
- **Consolidate:** As Step 7.4: AcquireRequest, one neighbour_plot_ok, rehousing gate inside acquire_site.
- **Size / risk:** L / medium. **Planned: Step 7.4 / #5.**
- **PARTLY** DONE [r37-econ] (d6af5812, Step 7.4 first part): `World::neighbour_building_ok` with a `PlotBar` per buyer (world/estate/acquire.rs) for towers, HQ, corp buys, mansions, densify, firms next door, campuses, car parks. LEFT: `acquire_site(AcquireRequest)` and the rehousing gate on primary plots (behaviour change). Test `one_bar_for_the_building_next_door`.

<a id="63"></a>
### 63. "Trading well" read 5 ways
- **Places:** `estate/growth.rs:632-645`; `world/back_lots.rs:282-301`; `world/land_assembly.rs:198-222`; `world/job_growth.rs:113-121`; `world/rich.rs:137-142`.
- **What:** Five windows, margins, staffing and age bars. The "one restocking day spoils the 3-day rule" fix was made twice in two shapes and wants_to_expand still has the bug.
- **Consolidate:** Business::trading(window, margin, each_day) and Building::staffed_at(share); keep each caller's numbers; Harvey decides on wants_to_expand.
- **Size / risk:** S / low. **New.**
- **DONE** [r37-econ] (14deaa54): `Business::trading(window, margin, each_day)` and `Building::staffed_at(share)`; growth, back_lots, land_assembly, job_growth and rich read them with their own numbers; back_week gone. wants_to_expand keeps each-of-three-days (Harvey's call). Test `trading_reads_the_books_one_way`.

<a id="64"></a>
### 64. Cheap-homes signals each re-count
- **Places:** `estate/growth.rs:384-393, 408-416, 435-441, 449-452`.
- **What:** The meanings differ on purpose; the counting is duplicated and rehousing_room rescans everything per call.
- **Consolidate:** One HousingSlack per tick with the three predicates as methods.
- **Size / risk:** S / low. **New.**
- **DONE** [r37-econ] (444799ec): `World::housing_slack` (one pass: free Low, free Mid, waiting); rehousing_room, free_cheap_homes and short_of_cheap_homes read it. Not memoised per tick (callers within a tick need it live). Test `the_cheap_homes_signals_read_one_count`.

<a id="65"></a>
### 65. Emergency unit departure, routing and drive time per caller
- **Places:** `world/services/dispatch.rs:285-304, 352-367, 404-418`; `world/services/units.rs:486-504`; `world/eboats.rs:621-662`; `world/islands.rs:165-167`.
- **What:** Departure pasted 3 times; dispatched and returning units routed by different rules; road_offer times the road with a fourth model (no congestion); sail time copied from sail_minutes.
- **Consolidate:** unit_departure(uid); merge send_second; a siren VehicleProfile; road_offer uses route_eta and sail_minutes.
- **Size / risk:** M / medium. **Partly planned:** extends Step 8.3 / #17.
- **PARTLY DONE [r37-traffic]** (4b805fd2): `unit_departure` and `unit_sets_off` (send_unit_by and send_second share them; road_offer reads unit_departure and `sail_minutes`). The siren profile is #18's `of_role(Emergency)`. LEFT: road_offer's no-congestion drive time and drive_unit's own rule (todo.md).

<a id="66"></a>
### 66. Route length measured several ways
- **Places:** `traffic/routing.rs:712-725, 1176-1181`; `world/cars/eta.rs:134-148`; `world/services/dispatch.rs:287`; `world/cars/vehicle_routes.rs:102`; `traffic/tolls.rs:22`; `world/tow_moves.rs:94`.
- **What:** siren_route counts each lane change as a whole lane, biasing dispatch against multi-lane routes.
- **Consolidate:** LaneNetwork::route_metres(route, s0, s1, lane_change_cost) at all six sites.
- **Size / risk:** S / low. **New.**
- **DONE [r37-traffic]** (3a8a3553 pure, cfdbd000 siren_route): `LaneNetwork::route_metres(route, s0, s1, lane_change)` at every site; `World::route_length` and the tow_moves/tolls/Traffic copies gone. Not fingerprint-identical: plan_route's either-side detour check now measures a route ending in a lane change correctly (numbers in todo.md).

<a id="67"></a>
### 67. Bus routes planned with U-turns outside the bus planner
- **Places:** `traffic/routing.rs:255-264, 327-336`; `world/buses.rs:270, 301`; `world/line_health.rs:309, 501`; `transit.rs:805`.
- **What:** Depot runs, line-health distances and suggested lines can U-turn where buses do not.
- **Consolidate:** A Bus profile, or call find_bus_leg at those sites.
- **Size / risk:** S / low. **Partly planned: Step 8.3 / #17.**
- **DONE [r37-traffic]** (b873a38a): depot runs, line health, suggested lines and the leg-against check use `find_bus_leg`; public `find_route_round` gone. Behaviour change, numbers in todo.md.

<a id="68"></a>
### 68. Stall thresholds outside the stuck ladder
- **Places:** `traffic/roundabout.rs:67, 407`; `traffic.rs:293`; `traffic/lane_change.rs:265`; `traffic/why.rs:227`; `traffic/stuck.rs:76-98`.
- **What:** Ring bail-out and dead-end give-up use their own constants, so buses get no extra patience there.
- **Consolidate:** Two new Rungs in rung_after.
- **Size / risk:** S / low. **Planned: Step 8.4 / #38.**
- **DONE [r37-traffic]** (680aed6a): `Rung::RingBail`, `Rung::DeadEndGiveUp`; the two constants gone (same values for a bus). why.rs's 30 s is a display threshold, left.

<a id="69"></a>
### 69. Covering services indexed in two orders; petitions use 0.6
- **Places:** `services/kinds.rs:163, 461-469`; `services/incident.rs:26-38`; `world/eboats.rs:1132-1137`; `nd_app/src/remote/report.rs:1084, 1504-1521`; `services/mod.rs:49`; `world/social/petitions.rs:38`.
- **What:** Literal index arrays bridge Police-first and Fire-first orders; a police petition needs 0.6 cover while the game calls 0.5 covered.
- **Consolidate:** Iterate COVERING with key()/unit_kind(); petitions use COVERED.
- **Size / risk:** S / low. **New.**
- DONE [r37-people] (ee985066): `UnitKind::ALL/slot/service`, `coverage_index` from COVERING, IncidentKind maps through the unit; petitions use COVERED. The app's alert arrays (remote/report.rs) are lane 5's (filed).

<a id="70"></a>
### 70. Power share-out replayed in power_map
- **Places:** `world/power.rs:580-603, 619, 628`; `world/power_map.rs:17, 21, 157-173`.
- **What:** The worst-hour "cut" list uses a different epsilon and demand basis from the real share-out.
- **Consolidate:** power::share_out(order, delivered) used by both. (Threshold constants are in #27.)
- **Size / risk:** S / low. **New.**
- DONE [r37-people] (69297c90): `power::share_out` for the grid and the Power map's replay.

<a id="71"></a>
### 71. Age bands as literals
- **Places:** `citizens.rs:12-18, 43-51`; `world/food_trucks.rs:199, 395, 1168, 1182`; `world/undercroft.rs:403, 551`; `world/social/mod.rs:91-101`; `world/driving/wrecks.rs:16`; `world/pedestrians.rs:1250`; `world/boats.rs:550`; `pedestrians.rs:34-35`; `looks.rs:289`.
- **What:** Food-truck owners must be under 65, crew under 75, RETIRE_AGE is 67.
- **Consolidate:** Named bands and Citizen::is_adult/is_working_age/out_alone; feature bands stay named by feature.
- **Size / risk:** S / low. **New.**
- DONE [r37-people] (6c47be29): `Citizen::is_adult/is_working_age/out_alone/is_hale_adult` (OUT_ALONE_AGE, HALE_UNTIL); food-truck owners now the working age (to 66).

<a id="72"></a>
### 72. Lot contact measured 3 ways; two pub fns named lots_touch
- **Places:** `estate.rs:1187`; `world/plant_groups.rs:18-21, 101, 338-386`; `shore.rs:195-277`; `park.rs:344, 405-420, 473-492, 1278`; `geom.rs:155`.
- **What:** Three "contact within gap" algorithms and three grouping algorithms; two public lots_touch with different rules.
- **Consolidate:** geom::contact_length(a, b, max_gap); one groups_of in geom; rename the plant one.
- **Size / risk:** M / low. **New.**

<a id="73"></a>
### 73. Story::upmarket hand list outside StoryDef factors
- **Places:** `stories.rs:269-280`; `story_defs.rs:143-163`; `world/tracks.rs:262`; `world/districts.rs:318`.
- **What:** A new story is never checked for upmarket.
- **Consolidate:** Factors.upmarket column.
- **Size / risk:** S / low. **New** (review rule 2 / #29 in spirit).

<a id="74"></a>
### 74. Mall car parks: drawn bays and counted spaces from separate rules
- **Places:** `buildings.rs:1173-1179`; `nd_procgen/src/buildings/malls.rs:23-24, 92-123, 331, 614`; `nd_sim/src/parking_layout.rs:17-18`; `nd_procgen/src/buildings/parking.rs:13-14`.
- **What:** Capacity, drawn bays and drawn cars are three independent numbers on every mall (bay width 2.6 vs 2.5).
- **Consolidate:** Malls use parking_layout::bays_in and live occupancy.
- **Size / risk:** S / low. **Partly planned:** next to Step 8.5 / #36.
- **DONE** [r38-traffic]: `nd_sim::parking_layout::mall_site` lays out a mall's shops, car park and decks; the sim counts its bays (`Building::mall_bays`, a migration for older saves) and nd_procgen draws the same bays, filled by live occupancy. Garages still count by area (todo.md, [r38-traffic]).

<a id="75"></a>
### 75. Storey heights in several places
- **Places:** `render/weathering.rs:84, 120`; `nd_sim/src/pillars.rs:47`; `towers.rs:30, 146`; `nd_procgen/src/back_grow.rs:338`; `hill_plinth.rs:21`; `render/military.rs:53`.
- **What:** Weathering streaks repeat at 3.2 m on every building; deck clearance assumes 3.6 m storeys.
- **Consolidate:** Fold into the one storey table.
- **Size / risk:** M / low. **Planned: Step 10.2 / #40.**

<a id="76"></a>
### 76. Drawn pads regenerated beside the cached building tops
- **Places:** `render/buildings.rs:418, 717`; `render/air.rs:43-71`; `nd_app/src/fire_scene.rs:190-200`.
- **What:** air.rs re-generates whole buildings on the main thread to read pads, with a key that misses look and palette.
- **Consolidate:** The chunk build records pads beside tops.
- **Size / risk:** S / low. **Partly planned: Step 10.2 / #40.**

<a id="77"></a>
### 77. Map-layer gizmo gates hand-rolled per layer
- **Places:** `render/layers.rs:134-243, 499`; `render/hunger_layer.rs:60-65`; `render/power_layer.rs:162-167`; `render/pt_layers.rs:140-734`; `render/route_view.rs:303-310`; `render/people_layers.rs:307-312`; `render/sites_layer.rs:84-102`; `render/land_tiles.rs:37-43`.
- **What:** About 14 layers each write their own gate, timer and rebuild check; only some hide under the map view.
- **Consolidate:** A GizmoLayer helper with an explicit "shows on map" flag.
- **Size / risk:** M / low. **Partly planned: Step 10.5 / #19** (extend to gizmo layers).

<a id="78"></a>
### 78. Time of day and sun elevation recomputed in about 10 places
- **Places:** `render/daylight.rs:73, 112-154`; `render/climate.rs:226-228, 414-415`; `render/haze.rs:158-159`; `render/grime.rs:198-199`; `render/plot_hover.rs:285-286`; `render/observatory.rs:209`; `render/solar.rs:76`; `audio/listen.rs:160-162`.
- **Consolidate:** A SunNow resource computed once a frame.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (64832bbe: daylight::day_share and Lighting::shown_day_fraction).
- FIX [r37-merge] (216e9800): `shown_hour` gets its doc comment back.

<a id="79"></a>
### 79. Layer colour ramps hand-written beside overlay::ramp
- **Places:** `render/hunger_layer.rs:29-35`; `render/pt_layers.rs:536-542, 652-662`; `render/nights.rs:20-29`; `nd_procgen/src/overlay.rs:27-28`.
- **Consolidate:** overlay::ramp with named stop tables.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (64832bbe: overlay::ramp public, layers as stop tables).

<a id="80"></a>
### 80. Gravel and dirt track rules restated as prose
- **Places:** `nd_app/src/remote/offroad.rs:18-24`; `ui/tools.rs:998-1003`; sources `roads/mod.rs:157-165`, `zoning/mod.rs:126-128`, `vehicle.rs:953-956`, `world/tracks.rs:254-263`.
- **What:** Limits and lists typed by hand; the UI omits tow trucks.
- **Consolidate:** WaySurface::rules() in nd_sim that both format.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (286632b2: remote::offroad rule wording from the sim).

<a id="81"></a>
### 81. Tool facts in three hand-synced tables
- **Places:** `tools/kinds.rs:25-58`; `tools/input.rs:90-100`; `remote/view.rs:151-178`.
- **What:** The API error text omits district.
- **Consolidate:** One row per Tool.
- **Size / risk:** S / low. **Planned: Step 11.3 / #43.**
- **DONE [r37-app]** (cdca04b6: Tool::row).

<a id="82"></a>
### 82. Walk camera re-implements the viaduct column rule
- **Places:** `nd_app/src/camera.rs:1022-1045`; `nd_procgen/src/terrain/works.rs:1123-1150`.
- **Consolidate:** viaduct_column_spots() exported from procgen, used by both.
- **Size / risk:** S / low. **New.**

<a id="83"></a>
### 83. Dock, airport and rail "fuses to a street" test written 5 times
- **Places:** `nd_app/src/tools/buildings.rs:210-211`; `world/water/docks.rs:43-44`; `world/water/dock_access.rs:121-122`; `world/airports.rs:436-437`; `rail/facility.rs:212-214`; `rail/mod.rs:53`.
- **Consolidate:** World::fuses_to_street(probe); the dock preview reads the stub from plan_port.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (3138c8f0: rail::fuses_to_street).

<a id="84"></a>
### 84. Builder fleet colour fallback hashed two ways
- **Places:** `nd_procgen/src/buildings/adjacency.rs:548`; `world/builders.rs:77`; `world/companies.rs:445-552`.
- **What:** Only matters for closed or corp-owned contractors; yard lorries and site vans can differ.
- **Consolidate:** fleet_colour_or_default(bid).
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (c991bec2: World::fleet_colour_or_default).

<a id="85"></a>
### 85. "Loud venue at night" written twice
- **Places:** `world/develop.rs:458-460`; `world/stress.rs:161-163`.
- **Consolidate:** BusinessKind::night_noise().
- **Size / risk:** S / low. **New.**
- **DONE** [r37-econ] (ed3b988f): `BusinessKind::night_noise` (leisure.rs, `NIGHT_NOISE_FROM`); develop.rs and stress.rs read it. Test `a_loud_venue_at_night_is_one_rule`.

<a id="86"></a>
### 86. Procgen look drift: colours, grass toning, retaining walls, cranes, small props
- **Places:** grass toning `buildings/park.rs:594-598`, `buildings/parts/solids.rs:63-73`, `terrain/heightfield.rs:316-322` (plus 8 inline luma copies); colour constants SODIUM (`brick.rs:44`, `solarpunk.rs:62`, `undercroft.rs:98`, `room_light.rs:39`), SNOW (`climate.rs:194` vs `horizon/mod.rs:127`), RUST (`vehicles.rs:233, 608` vs Palette::rust), NEON_AMBER, BULB, WHITE; retaining walls `terrain/retaining.rs:18-110`, `lot_ground.rs:262-286, 414, 458`, `terrain/earthworks.rs:444-530`; gantry cranes `buildings/brick_works.rs:121-141`, `parts/props.rs:132-146`, `industrial.rs:1065-1100`; fence loop `kit/fences.rs:71-76`, `sanitation.rs:187-198`, `attractions.rs:70-100`, `rural.rs:27-32`; sky bridge `kit/mod.rs:203-216` vs `back_grow.rs:316-326`; bike frame and bench seat `props.rs:142-181, 262-266`, `people.rs:115, 460-465`, `people_near.rs:140-145`.
- **What:** Lawns and verges toned with different strengths (visible seams); near and far snow differ; three wall finishes; three gantry cranes; seated people sink 1.5 cm into benches.
- **Consolidate:** color::tone_grass and luma; shared named tones; one RetainingRun drawer; one GantryCrane; fence_outline with gaps; a world-space sky bridge core; one BikeFrame and BENCH_SEAT_H.
- **Size / risk:** M (each piece S) / low. **New.**

## D. Dead and copied code

<a id="87"></a>
### 87. Polygon clippers with opposite signs; only one robust union
- **Places:** `zoning/poly.rs:40-58, 158, 190-199, 402-420`; `geom.rs:175-191`; plain-union callers `world/estate/owners.rs:117`, `world/land_assembly.rs:125`, `world/parking.rs:468-472`, `world/plan/parcels.rs:178, 701`.
- **What:** Two half-plane clippers keep opposite sides. union_robust (r30) is used only by recut and parcels; land assembly and owner merges still use the plain union, which a self-crossing outline can empty.
- **Consolidate:** One clipper with an explicit side; union_outlines delegates to union_robust.
- **Size / risk:** S / low. **New.**

<a id="88"></a>
### 88. Maths and geometry helpers copied (angles, hulls, noise, gradient)
- **Places:** angles `geom.rs:498-503`, `rider_pose.rs:246`, `overlay/shapes.rs:46`, `chase.rs:137`, `fire_scene.rs:163-167`, `render/mesh_util.rs:215-233`, `render/vehicle_pose.rs:60`, `render/freight.rs:417`, `render/carriers.rs:36-55`, `render/wildlife.rs:609-612`, yaw_rot `render/boats.rs:48-50` = `render/fishing.rs:141-143`; geometry `procgen buildings/rooftop.rs:57`, `yards.rs:179-186`, `zoning/poly.rs:291`, `render/lots.rs:392`, `grounds.rs:88-92`, `tools/pick.rs:519`, `parts/polygons.rs:24, 170`, `construction.rs:1502`, `holes.rs:13`, `landscape/shoreline.rs:148`, `landscape/site.rs:719`, `citygen/furnish.rs:370`; noise `terrain/rocks.rs:123, 130`, `terrain/forest.rs:133`, `landscape/noise.rs:10`, `render/foot_wear.rs:127`; gradient `ground.rs:120-123`, `landscape/cliffs.rs:139-156`, `nature_park.rs:282-290`, `vegetation.rs:457-465`, `world/land_tiles.rs:162-165`; conservatory radius `attractions.rs:327-333` vs procgen `attractions.rs:1476-1477`.
- **What:** Eight angle wraps with different edges; mesh_util's lerp_angle loops forever on an infinite heading. Two inradius functions give different conservatory sizes in sim and drawing.
- **Consolidate:** Use nd_sim::geom (finite-safe), add hull_area, Landscape::gradient, hash::cell01 and a public value_noise; procgen calls conservatory_radius.
- **Size / risk:** S / low (goldens for hull epsilon). **New.**

<a id="89"></a>
### 89. Two caches: app plan clone, car trails, service coverage refresh
- **Places:** `nd_app/src/tools/plan_cache.rs:6-31` vs `world/plan/projects.rs:518-527`; `overlay/trails.rs:22-68` vs `world/insight.rs` trip_replay and `overlay/selection.rs:768-813`; `world/services/mod.rs:98, 158, 186-188`, `world/services/coverage.rs:16-45, 125`.
- **What:** The app clones the whole plan the sim already caches (stale doc); every car records breadcrumbs for a trail only the selected car shows; coverage refreshes hourly regardless of the signature check.
- **Consolidate:** Arc<Plan>; trails from trip_replay or for the selected car only; split coverage into keyed lot coverage plus a cheap hourly share.
- **Size / risk:** S / low. **Partly planned: Step 4** (Arc plan).

<a id="90"></a>
### 90. Building.visitors is a hand-kept counter
- **Places:** increments in `world/trips/arrive.rs:231, 277, 336, 378`, `camping.rs:368`, `boats.rs:643`, `nights.rs:865`, `pressure.rs:1117`, `services/care.rs:156, 226`; decrements `trips/travel.rs:21, 32`, `camping.rs:222`, `trips/household.rs:545`.
- **Consolidate:** enter_visit/leave_visit, field private.
- **Size / risk:** S / low. **New.**
- DONE [r37-people] (adf5e114): `Building::enter_visit/leave_visit/clear_visitors`; fingerprint-identical. The field stays pub for 5 app readers (filed).

<a id="91"></a>
### 91. Night events copy the crowd gatherer
- **Places:** `world/driving/takeovers.rs:8-25, 335-372`; `world/nights.rs:94-115, 430-479, 547-570`; `world/moto.rs:315-335`; stale doc `street_events.rs:1-4`.
- **What:** Takeover onlookers are not woken (asleep not cleared) unlike race onlookers.
- **Consolidate:** keen(), wild_crew(), gather_crowd() using walk_to_stand; home_lane_goal().
- **Size / risk:** M / low. **New.**
- DONE [r37-people] (02c53879): `citizens::keen_on_spectacle`, `World::walk_to_stand`, `World::home_lane_goal` shared by races, takeovers and packs; fingerprint-identical.

<a id="92"></a>
### 92. Walk-the-last-stretch copied 5 times, none counting footfall
- **Places:** `world/air.rs:290-307`; `world/taxis.rs:714-727`; `world/rides.rs:172-192`; `world/cars/parking_hunt.rs:608-622`; `world/cars/commute.rs:98-117`; model `world/trains.rs:362-378`.
- **What:** Walks after a drone, taxi, lift or parking spot never count footfall or jaywalk.
- **Consolidate:** One walk_on() modelled on walk_to_transit.
- **Size / risk:** S-M / medium. **New.**
- DONE in part [r37-people] (cb18be65): `World::walk_last_stretch` (with footfall) off drones and cabs. Left: lifts (arrive at once when close) and the parking/commute walks (lane 4) (filed).
- FIX [r37-merge] (216e9800): `add_footfall` gets its doc comment back (walk_last_stretch was inserted under it).

<a id="93"></a>
### 93. Street-access, map-edge routes and boat stepping copied
- **Places:** street access `world/market.rs:1079-1085`, `world/services/coverage.rs:8-14`, `trash.rs:320-327`, `bots.rs:243-246`; edge routes `world/cars/vehicle_routes.rs:141-143, 182-321`, `world/cargo_hubs.rs:265-266`, `world/taxis.rs:966-967`, `world/military.rs:463-486`, `world/games.rs:159-170`; boats `world/boats.rs:50-53, 363-404`, `world/eboats.rs:85-86, 420-424, 807-832`, `world/barges.rs:649-664`.
- **What:** truck_stop can return a dead segment where lot_access returns None; each fleet rebuilds edge entry/exit routes; boat stepping repeated (boats.rs doc says both ends slow, code slows one).
- **Consolidate:** street_access(lot); edge_ends() cached with route_out/route_in; Trip::advance with BerthEase.
- **Size / risk:** M / low. **New.**
- **PARTLY DONE [r37-traffic]** (95b833a4, 29735568): `truck_stop` reads `lot_access`; `route_out(from, near, offroad)` and `street_leaves()` replace 5 + 5 copies. LEFT: boat stepping (Trip::advance with BerthEase; boats.rs/eboats.rs/barges.rs, todo.md).

<a id="94"></a>
### 94. Small sim copies: witness/building_near, area biases, alley pricing, nd_minds traits
- **Places:** `world/driving/wrecks.rs:7-21`, `world/pedestrians.rs:1238-1255`, `concerns.rs:492-494`; `industry.rs:224-229` + `world/industry.rs:112-141` vs `commercial.rs:177-183` + `world/commercial.rs:11-31`; `nd_minds/src/lib.rs:28-30` vs `citizens.rs:690-698`.
- **What:** Three identical nearest-building functions; two witness pickers (one allows indoor witnesses); two polygon-bias stores; nd_minds redraws traits.
- **Consolidate:** One building_near and witness(outdoors); generic AreaBias<T> (serde alias for kind/sub); from_seed calls traits_of. (Alley pricing is in #3.)
- **Size / risk:** S / low. **New.**
- **PARTLY** DONE [r37-econ] (d232f8eb, the area-biases part): `crate::area_bias::AreaBias<T>` with bias_at/push_bias; IndustryBias and CommercialBias are aliases (commercial `sub` loads by serde alias). The witness/building_near and nd_minds parts are Lane 3's.

<a id="95"></a>
### 95. Render plumbing copies: cell layers, chunk job, TerrainProbe, nature-park planting
- **Places:** `render/social.rs:60-90, 249-256, 371+` vs `render/society.rs:213-286, 360+`, `render/lots.rs:266`; `render/chunk_jobs.rs:234-277` vs `render/cell_jobs.rs:56-100`; `nd_procgen/src/lot_ground.rs:46-101` vs `terrain/heightfield.rs:483-491, 676-696`; `terrain/forest.rs:529-557` (preserve_spots, no game caller) vs `buildings/park.rs:446-486`.
- **What:** Two map-cell layers share hash/diff/swap code; Job re-implements CellJob; TerrainProbe recomputes held heights DrawnGround stores (rebuilt by about 12 callers per redraw); nature parks replace the forest that stood there with unrelated trees.
- **Consolidate:** CellLayer<Piece>; Job wraps CellJob; TerrainProbe as a view over DrawnGround; delete preserve_spots and plant park woods from the forest field.
- **Size / risk:** M / low. **Partly planned: Step 10.5 / #19.**

<a id="96"></a>
### 96. Formatting helpers, committee sample ring, decal heights
- **Places:** `nd_app/src/ui/fmt.rs:11-82`; `ui/skyline.rs:26`; `world/plan/keep.rs:90`; `committee/report.rs:67`; `economy.rs:423`; `committee/pool.rs:318`; `pressure.rs:619`; `committee/mod.rs:76-77, 279-325`; `nd_procgen/src/depth.rs`, `social.rs:29`, `society.rs:22-24`, `render/foot_wear.rs:40-42`.
- **What:** Plan rows print $2B as "$2000.0M" and small sums as "$0k"; Sample.riders/crime never read; LOT_Y declared twice.
- **Consolidate:** nd_sim::fmt re-exported by the app; drop the dead sample fields; decal heights in depth.rs.
- **Size / risk:** S / low. **New.**
- **DONE [r37-app]** (45141864: nd_sim::fmt (money, thousands); LOT_Y/PAVE_Y in depth.rs; committee sample ring left for lane 3).

<a id="97"></a>
### 97. ND_* switches and leftover comparison or dead code
- **Places:** 22 `env::var("ND_*")` reads in nd_app/render (e.g. `render/vehicles.rs:66-71`, `far_lod.rs:58`, `landscape.rs:217`); `nd_procgen/src/terrain/heightfield.rs:703-723` (PROBE_STREET_HOLD_MODE atomic in a hot path); `terrain/earthworks.rs:77-83`; `terrain/rocks.rs:313-315` (rock_spots, no callers); `trees.rs:532-535` (round_crown_base); `props.rs:1-13` stale doc; `terrain/mod.rs:137-160`.
- **Consolidate:** DebugSettings resource; delete finished comparison switches and dead functions.
- **Size / risk:** S / low. **Planned: Step 10.1 / #44** (procgen dead code is new).
- **DONE [r37-app]** (826e3ec9 (part): ND_CAR_POSE deleted; DebugSettings and the rest filed).

<a id="98"></a>
### 98. Test town builders and family sweep loops copied
- **Places:** `world/test_util.rs`; 69 nd_sim files with `fn town()`; 7 `flat_world`; 5 `lot_near` copies; `nd_app/src/build_highlight.rs:1053`; `nd_procgen/src/buildings/adjacency.rs:645`; 11 procgen `*_tests.rs` family loops and identical lots()/top() fixtures (`brick_tests.rs:18-60`, `empire_tests.rs:16`, `oldstone_tests.rs:19`, `sweep_tests.rs:209-262`).
- **Consolidate:** testkit::TestCity; sweep_family() in sweep_tests.rs.
- **Size / risk:** M / low. **Planned: Step 0 / #34** (procgen loops are new).

---

<a id="lanes"></a>
## Suggested consolidation lanes

Five lanes that do not share files. The hot shared files (world/mod.rs, world/tick.rs, world/save.rs) are held by one lane per wave, as the review says.

**Lane 1: Wild land and burnt ground** (vegetation.rs, wild.rs, world/wildfire.rs, world/parks.rs, park.rs, parks.rs, world/nature_park.rs, world/national_park.rs, world/shore.rs, world/camping.rs, weather/yards/tracks rain, render/ground.rs, render/wild.rs, render/rocks.rs, render/wildlife.rs, procgen terrain/ and trees.rs.)
Items 1 (land r35-burn first), 31, 32, 33, 34, 35, 15, 43, 45, 57, 14, 49. Holds world/save.rs for the burnt and park-kind migrations.

**Lane 2: Economy and land** (world/estate/, develop.rs, industry.rs, commercial.rs, land_assembly.rs, corp.rs, towers.rs, parking_market.rs, back_lots.rs, builders.rs, dirt.rs, construction.rs, tenants.rs, malls.rs, buildings.rs, containers/ports, enforcement.rs.)
Items 2, 3, 50, 22, 53, 63, 64, 41, 40, 44, 62, 59, 85, 94 (biases), 74 (sim side). Balance changes (2, 3 vacant pricing, 22) each in their own commit with a probe.

**Lane 3: People and services** (life.rs, campus.rs, citizens.rs, trips/household.rs, trips/population.rs, rides.rs, talk_actions.rs, ledger.rs, taxis.rs/air.rs money, tourism.rs, airports.rs tourists, crime.rs, services/, eboats.rs fire, insight.rs, travel_history.rs, journeys.rs, people_danger.rs, nights.rs, takeovers.rs, committee/.)
Items 4, 5, 6, 7, 8, 9, 10, 12, 13, 28, 29, 30, 42, 51, 54, 56, 58, 69, 70, 71, 90, 91, 92. Crime (4, 5) and couples/students (6, 7) need fixed-seed measurement.

**Lane 4: Traffic and routing** (traffic/, vehicle.rs, world/vehicles/, world/cars/, world/buses.rs, line_health.rs, services/dispatch.rs and units.rs routing, military.rs/games.rs/cargo_hubs.rs routes, boats/barges stepping.)
Items 18, 19, 20 (sim side), 21, 65, 66, 67, 68, 93. Coordinate with Lane 3 on services/dispatch.rs (Lane 4 owns routing functions only). Check with the jam probes.

**Lane 5: App, remote and drawing** (nd_app remote/, camera.rs, tools/, ui/, selection pickers, render/ other than the nature files, nd_procgen buildings/.)
Items 11 (including the small sim tolls.rs and placeable.rs change), 20 (app readers), 23, 24, 25, 26, 27, 36, 37, 38, 39, 46, 47, 48, 52, 55, 61, 75-84, 86, 89, 95, 96, 97. Items 87, 88 and 98 are mechanical and can go to whichever lane is free, file by file.

---

## How this was checked
Nine area audits each verified their findings against the code. For this write-up the following were checked again at `bf64496b` with read-only greps: burn_trees/fell_trees have no non-test callers (vegetation.rs:571-612 only); develop.rs:293 rewrites the rent from raw for_use; owners.rs:10 and :459 price vacant plots at 0; tolls.rs:112 still has the flat Booth 4,000; start_crime is called from services/mod.rs:133; slot 1 is read as "crime" by committee/report.rs:306, remote/report.rs:1085 and ui/emergencies.rs:37/98 while driving/tests.rs:133 asserts crashes count there; life.rs:433 moves only positive money; ERRAND_NAMES[15] is "other"; rides.rs and camping.rs use shift_for; car_label falls through to "passing through" at mod.rs:249; wildfire.rs:132 uses 0.15; power.rs:598 uses a bare 0.6.
