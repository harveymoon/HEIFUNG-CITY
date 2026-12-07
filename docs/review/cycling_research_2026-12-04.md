# Cyclists at junctions: how real cities do it, and rules for the game (2026-12-04)

Asked by Harvey, 2026-12-04: "focus on bikers, how do they do intersections? they usually always right turn on red. how does it work in real life and how can we get our game to be more realistic to real bike and car traffic?" This is the research step for r29-cycling. No game code was changed. Sources are numbered in brackets and listed at the end. Where a source could not be opened and a number comes from a summary, it says so.

## 1. The short answer

- **Right on red for bikes is legal in a growing list of places, but almost always by sign, not everywhere.** France (since 2010, Paris since 2012), Belgium, the Netherlands, Denmark (since 2016) and Germany (since 2020) all have a sign that lets cyclists turn right at a red, giving way to people walking and to traffic with the green. Montreal island bans right on red for everyone, cyclists included. In the US, 14 states allow "stop as yield" at stop signs (the Idaho stop) and about half of those also let cyclists treat a red as a stop sign.
- **Harvey is right about behaviour.** Where it is not allowed, a big share of riders do it anyway. A German study of nearly 8,000 red lights filmed from the riders' own bikes: 16% of all reds run overall, but **44% when turning right** (50% on plain bikes), versus 15% going straight [7]. Where the German green arrow allows the turn after a full stop, more than 80% turned without stopping [7]. Danish observers found right-on-red "without bothering anyone" was by far the most common cyclist offence (34.5% of all offences recorded) [11]. None of the 1,210 German red runs led to a safety-critical event [7].
- **A bike queue clears fast.** About 2,000 bikes per hour of green per bike lane (1.2-1.8 m) is the US design value, up to 2,600 [13]; measured values run 2,000 to 4,300 bikes per hour **per metre of width** [14]. A bike queue stands about 0.4 riders per square metre (0.2 to 0.6) [14]. In plain terms: a 1.5 m bike lane lets out roughly one rider every 1 to 1.5 seconds, and a 3 m path lets out 1 to 3 riders a second [14].
- **What fixes the game's spillback is mostly geometry and timing, not stricter rules.** Real cities store bikes densely at the stop line (bike boxes, 3-5 m deep [9]), let riders filter past waiting cars [16], time greens for 16-20 km/h [21], and give walkers enough walk time for the width they cross [24][25].

## 2. Right turn on red for cyclists

| Place | Rule | How it is signed |
|---|---|---|
| **France** | Decree 2010-1390; Paris rolled it out from 2012 (about 1,800 signs by 2015), Lyon 1,153 by 2019 [1][2][4] | Small yellow-bike triangle (panonceau **M12**) under the red, with arrows for the allowed moves (right, straight, rarely left). The rider "crosses the stop line in the direction shown, giving way to walkers and to vehicles with the green" [3]. If there is a crash, the cyclist is at fault [2]. |
| **Paris guide's conditions** [3] | Right turns: not where the rider could take the wrong lane, not where the bike lane on the new street is not at the right kerb (riders would cut across traffic to reach it), not into a bus stop or busy bus lane, not across tram track. Straight: on exits, at mid-block walk lights and at the top of T-junctions, not near schools or steep slopes. Left: only between one-way streets in 30 km/h zones, with under ~5,000 cars a day on the street joined. | |
| **Belgium** | Signs B22 (right) and B23 (straight) let cyclists go at red or amber, giving way [5]. | Bike-and-arrow sign beside the light. |
| **Netherlands** | Board "Rechtsaf voor fietsers vrij" under a light: red and amber do not apply to cyclists turning right [5][6]. | Text board under the light. Common on separate cycle tracks. |
| **Denmark** | Legal since 1 Sep 2016 at marked junctions after a 2-year trial at 33 junctions showed no loss of safety; riders keep giving way to walkers [10]. Copenhagen was slow: 3 junctions by 2019 [10]. | Bike-arrow sign. |
| **Germany** | StVO 2020: sign **721**, a green arrow "for cyclists only". Cyclists must **stop first**, then may turn right at red without blocking or endangering others; also from a cycle lane or track beside the road [8][9]. The old green arrow (sign 720) is for everyone. A 9-city pilot led to the rule [9]. | Small green arrow on black with a bike, right of the red light. Applies only to that one light [9]. |
| **Quebec / Montreal** | Right on red legal in Quebec since 2003 **except on Montreal island**; the ban covers cyclists too (fine CAD 15-30 for cyclists) [12]. Since April 2019 cyclists may cross on the **pedestrian walk signal**, giving way to walkers [18]. | "No right on red" signs at the island's entries (bridges, tunnels, airport) [12]. |
| **United States** | Cars: right on red after a stop almost everywhere (not NYC). Bikes: Idaho stop. Stop-as-yield in 14 states; red-as-stop in Idaho, Arkansas, Colorado, New Mexico, South Carolina, Oklahoma (right only), DC (signed only), Anchorage [17]. | No sign; it is the law. |

Safety evidence for the Idaho stop: 14.5% fewer cyclist injuries in Idaho after the law; 23% fewer injuries at Delaware stop-sign junctions; NHTSA (2023) found safety benefits [17].

**Why riders turn right on red.** It is the one move that crosses no traffic stream: the rider stays at the kerb and merges into the near lane. The German study found red running highest when turning right, at the stem of a T-junction, and on cycle tracks and pavements; lowest on the carriageway (riding among cars) [7]. Danish riders broke rules most at small, quiet junctions and where there was no cycle track (13.8% vs about 5%) [11]. Bigger, busier junctions get more obedience.

## 3. How cyclists move through signalled junctions

- **Bike box (sas vélo, advanced stop line).** The car stop line is set back 3-5 m behind the bike stop line; Paris uses 4 m and wants one at every signal unless capacity forbids it. It must be reached by a bike lane or at least a short lead-in lane [3]. Riders stop in front of cars, are seen at the start, and can position for a turn [3]. Montreal and NACTO use the same idea [19][20]. Portland's study: 73% of stopping drivers did not encroach, yielding to cyclists improved, crash effects were too few to measure [22].
- **Filtering.** German law lets cyclists pass waiting vehicles on the right "with enough room, slowly and with great care" (StVO §5(8)) [16]. That is how a bike box fills.
- **Left turns.** Germany: a cyclist may turn left like a car from the left lane, or cross from the right kerb after the junction (indirect left); if a cycle facility guides the turn, they must follow it (StVO §9(2)) [15]. Paris: on calm streets riders merge left before the junction (or use the box at a red); on busy, multi-lane or fast streets they use the far-side waiting area or the crosswalk [3]. Denmark: a two-stage left is required for cyclists [23]. NACTO puts two-stage turn boxes where a right-side bike lane meets a multi-lane signalled junction [23].
- **Bike signals and leading bike intervals (LBI).** A bike signal can give riders a head start of about 3-7 s before parallel cars turn across them; NACTO calls it effective against right hooks, with more delay for cars [20]. The Quebec guide notes a shared green (bikes with cars) is respected more than a short bike-only phase [19].
- **Protected intersection.** A corner island keeps riders separate up to the crossing; the bike crossing is set back about 4.5-6 m (15-20 ft) from the car lane so a turning car can stop in between and see the rider at right angles; corner radius about 4.5 m slows turns [26]. Montreal's first ones are on Christophe-Colomb [19].
- **Clearing the junction.** Paris asks for enough all-red on busy bike routes for waiting cyclists to clear [3]. Every vehicle code (StVO §11 for all vehicles) says do not enter a junction you cannot leave.

## 4. How fast a bike queue clears, spacing and speeds

| Quantity | Value | Source |
|---|---|---|
| Saturation flow, one bike lane 1.2-1.8 m | 2,000 bikes/h of green (up to 2,600) | US HCM / FHWA [13] |
| Saturation flow per metre of width | 2,000-4,300 bikes/h/m (London morning peak 4,300; Santiago 2,000-2,350); capacity scales with width | review in [14] |
| Measured queue discharge, 3 m path, Delft | 0.8-1.5 bikes/s (1,000-1,800 /h/m); up to 3.3/s with riders merging from behind | [14] |
| Jam density at a red | 0.2-0.6 riders/m², mean 0.4 | [14] |
| Denser queues | leave faster: 40% higher discharge when riders stand close | Wierbos 2021, cited in [14] |
| Riders joining from the side | slow the discharge (each counts 1.31 riders); overtakers from behind help (0.83) | [14] |
| Headway in a moving group | about 0.8 s per rider in groups of 7 | Portland thesis (summary only) |
| Start-up | the first rider's start is not in [14]'s discharge time; no verified number found. Use about 1 s (cars about 2 s) as a game value, not a quoted fact. | |
| Speeds | Copenhagen average 16 km/h (4.5 m/s, same as the game's `BIKE_MPS`); 19 km/h on cycle superhighways; green waves timed at 20 km/h | [21] |

For the game: two abreast and a bike's length apart (about 2 m) is 1 rider per 2 m² in a 2 m wide strip, close to the observed 0.4-0.6 riders/m². Three abreast is only seen in wide boxes or full-width queues [14].

**Shared lane or bike lane.** In a shared lane the rider is a vehicle in the queue: it waits behind cars at the light (or filters if there is room), and cars must overtake. On a bike lane riders queue separately up to the box and leave in their own stream; the car stream does not wait for them except at turns.

## 5. Cars and bikes

- **Right hook.** A turning driver must let cyclists going straight pass, also when they ride in the same direction beside the road (StVO §9(3)) [15]. Trucks over 3.5 t turn right at walking pace in town when cyclists or walkers may be there (§9(6), since 2021) [15]. Remedies: bike box, LBI, protected corner, or a separate bike phase.
- **Passing.** Germany: 1.5 m in town, 2 m outside [16]. Quebec: 1 m where the limit is 50 km/h or less, 1.5 m above [27]. France: 1 m in town, 1.5 m outside (Code de la route R414-4; not checked online this time). Measured in Melbourne: median pass 1.73 m; 5.9% of passes under 1 m; one in three under 1.5 m on roads over 60 km/h; **painted bike lanes made passes 27-40 cm closer** because drivers no longer felt they were overtaking [28].
- **Sharrows** (painted bike symbols in a shared lane) guide where riders ride but showed no injury benefit in Chicago; streets with only sharrows did worse than streets with bike lanes or nothing [29].

## 6. Unsignalled junctions and roundabouts

- **Unsignalled.** Cyclists follow the same priority as cars (give way, stop sign, priority to the right in Germany and France). The Idaho stop law turns "stop" into "slow and give way" for bikes [17]. An early US gap value for a bike crossing a street is 3.2 s (the FHWA guide is wary of it) [13].
- **Roundabouts.** Painted bike lanes on the ring are the worst design: Belgian before-and-after data show more injury crashes than mixed traffic, separate paths or grade separation [30]. On small one-lane roundabouts riders mix with cars, taking the lane. Busy ones get a separate cycle path around the ring with crossings on each arm. Priority on those crossings: CROW recommends priority for cyclists inside built-up areas, but SWOV finds roundabouts safer when cyclists on separate paths do not have priority [30]. Paris builds roundabouts with a priority cycle ring and corner islands, entry radius 12 m and exit radius 15 m for cars [3].

## 7. Walkers at wide crossings

- **Time to cross.** US practice times clearance (flashing don't walk) at 3.5 ft/s = 1.07 m/s (older 4.0 ft/s = 1.2 m/s; 0.9 m/s for the old and less able), after a walk of at least 4-7 s [24]. A 30 m crossing (8 lanes) needs 7 s walk plus about 28 s clearance.
- **Leading pedestrian interval (LPI).** Walk lights come on 3-7 s before the parallel green (NYC uses 7-11 s). FHWA crash factor 0.87 (13% fewer walker crashes); NYC found 18% fewer injuries and 34% fewer killed or seriously hurt [25].
- **Refuge islands.** Let walkers cross one direction at a time; 46% fewer walker crashes at marked crosswalks (FHWA); at least 1.2 m wide, better 2.4 m [31]. Paris crosses in one go or in "two synchronised stages" [3].

**Why game walkers wait at 4- and 8-lane walk lights.** From the code (not run): the walk light runs during the parallel green and ends `PED_CLEARANCE` (4 s) before the green ends; the default green is 14 s (`GREEN_SECONDS`), so a walker has about 10 s to step out, and at a walk light walkers step out only once the cars over the crosswalk have stopped (`crossing_rule.rs`). Turning cars that have not stopped can eat the whole window, and nothing in the timing grows with the width of the street. Real practice sets the walk from the width and gives walkers a head start, which is exactly the case the game is missing.

## 8. Proposed rules for the game

### 8.1 Default ("generic modern city", the plain city and most stories)

1. **Bikes are vehicles.** They stop at their own stop line on red and give way like cars. Keep this.
2. **Bike right on red is allowed by default, as a give-way** (French/Danish/Dutch style, the most common European answer): a rider at a red may turn right without a full stop if it gives way to everyone on the crosswalk it crosses and to traffic with the green on the street it enters. Not allowed where the Paris guide says no: the far side has no room at the kerb (bus stop, bus lane, tram track), two exits are close together, or the rider would have to cross car lanes to reach its lane. The sim decides "allowed here" once per approach (one table, review rule 4.1).
3. **The bold still bend rules.** Where it is not allowed, a share of riders turns right on red anyway, as a counted offence (realistic share: bold riders up to the German 44%; cautious, old and young never). Going straight or left on red stays rare (about the 1% the game has now). Never into moving traffic, never through people on the crosswalk.
4. **Straight on red at the top of a T** (the side with no street entering from the right): allowed as a give-way by default; it crosses nothing.
5. **Left turns.** On streets of up to 2 lanes each way a rider turns left like a car (bold) or two-stage (cautious). From 4 lanes in total (not 6) all riders go two-stage, waiting in the far corner beside the crosswalk, never in the middle of the junction.
6. **Filtering and the box.** Riders pass waiting cars on the right at walking pace when there is room and fill the box (4 m deep, up to the full width of the approach). Today's cap of 2 columns x 2 rows is too small for a 56% bike city.
7. **Green discharge.** First rider moves about 1 s after green (cars about 2 s); after that each 0.75 m column lets out one rider about every 1.2 s (about 0.8 riders/s per metre, inside the measured 0.55-1.2). Riders in the box go before the cars behind it.
8. **Don't block the box, without the 6-tick give-up.** A rider enters only with room to stand past the far crosswalk, counting the far queue at real density (0.4-0.5 riders/m² of shoulder or bike lane, so a 1.5 m shoulder holds about 3 riders per 4 m, not 2). With no room it waits at its own line as long as needed. Instead of rolling in after 6 ticks, a rider that has waited long may get off and walk across on the walk light (Quebec allows cyclists on the walk signal [18]) or reroute; it never stands inside.
9. **Turning cars yield to straight bikes** on their right (right hook). Trucks turn right at walking pace (about 7 km/h) when riders or walkers are near.
10. **Passing.** Cars pass a rider in their lane only with 1.5 m in town (1 m allowed at 30 km/h or less), else follow at the rider's speed. This should cut rear-ends.
11. **Unsignalled junctions.** Riders treat stop signs as give-way on streets of up to 2 lanes (Idaho stop) and otherwise follow car priority.
12. **Walk lights.** Walk lasts at least 7 s, and the walk and clearance together cover the crossing at 1.1 m/s for the width the walker crosses (to a refuge island if there is one). A 3 s leading walk interval before the parallel green, so walkers are on the crosswalk before turning cars move. A walker who has waited a full cycle gets the next walk regardless.

### 8.2 Per-story settings (rows in the story table, not ifs)

| Setting | Default | Montreal | Paris | Berlin | Copenhagen / Dutch | US / Idaho |
|---|---|---|---|---|---|---|
| Car right on red | no | **no** (island ban) | no | only with green arrow 720 | no | yes, after stop |
| Bike right on red | give-way, unless excluded | **no**; bikes may cross on the walk light | give-way where signed (M12) | **stop first**, then go where signed (721) | give-way where signed | red as a stop sign |
| Bike straight on red at T top | give-way | no | give-way (M12) | no | give-way | red as stop |
| Bike left | car-like on small streets, two-stage from 4 lanes | car-like or two-stage | car-like on calm streets, box at red | car-like or indirect | **always two-stage** | car-like |
| Stop sign for bikes | give-way on small streets | full stop | full stop | full stop | full stop | **give-way** (Idaho stop) |
| Roundabout bike crossings | bikes have priority (urban) | (few roundabouts) | priority on a cycle ring | priority in town | priority in town (CROW) | mixed traffic |

Suggested story mapping: Eco Village takes the Copenhagen/Dutch row (it already gets bike lanes by default per todo.md); Old Town Charter the Paris row; Quiet Acres the Idaho row; Foundry Row and Riverbank Shantytown the default with a higher share of bold riders. A "Montreal" choice is worth having as a ruleset the player picks for the whole city, since Harvey rides there.

### 8.3 Player tools (the player designs safe streets)

- **Bike lane** (todo item): painted, ends at the stop line in a bike box. Note that the research says painted lanes bring closer passes [28]; the safety gain comes from the junction treatment.
- **Bike box** on any signalled approach (automatic with a bike lane).
- **Signs per approach:** "bikes may turn right on red", "no right on red" (all or cars only), "bikes straight on red" at a T.
- **Bike signal with a leading bike interval** (3-5 s) on an approach.
- **Protected corner:** corner island, bike crossing set back about 5 m, slow car turns; the strongest fix for right hooks.
- **Refuge island** on 4+ lane streets: walkers cross in two stages, each timed for half the width.
- **Leading walk interval** toggle per junction (default on).
- **Green wave for bikes** along a street at 18-20 km/h (Copenhagen) [21].
- **Roundabout cycle ring** (separate path with crossings) instead of mixing on big roundabouts.

### 8.4 What to measure after the change

The `crossings_probe` numbers already used: rider-minutes standing inside junctions (target: well below main, not just r27), the worst junction (-33,-565) on DC2, walkers stuck 15+ minutes at 4- and 8-lane walk lights, rear-end crashes, plus bike trip times and how many riders take right on red (legal and not) by story.

## 9. What r29-cycling built, and where it differs from section 8 (added in the review fix pass)

| Proposal | Built | Why it differs |
|---|---|---|
| Bike box 4 m deep (8.1.6) | Cars stop `BIKE_BOX_DEPTH_M` = 5 m back; two rows 2 m apart, up to 6 columns | 5 m is the top of the 3-5 m painted in practice and the least that holds two rows of 1.8 m bikes; 4 m holds one row. |
| Discharge about 0.8 riders/s per metre (8.1.7) | About 1.2 riders/s per metre (`START_UP_S` 1 s, `FOLLOW_START_S` 0.5 s) | Inside the measured range (London 4,300/h/m = 1.2); the game's queues stand dense and two abreast across a full-width box, and denser queues leave faster [14]. At 0.8 every bike trip in a 56%-bike city gets longer. |
| Bike right on red, except where Paris excludes it (8.1.2) | Allowed by default as a give-way (Harvey: "they usually always right turn on red"), with a one-way check, the room check past the junction, nobody on either crosswalk it rides over and a 3 s gap in the traffic coming to the way out (with or without a crosswalk there). Second fix pass: a per-junction sign forbids it (Intersection editor, `JunctionRule::no_bike_turn_on_red`), as the German and French signs are per light; Montreal's district rule stays, now also in the District panel | The Paris exclusions (bus stops and lanes, tram track, close exits, a bike lane across car lanes) need per-approach data the game does not have yet: filed as a follow-up. The player can sign them by hand. |
| Right hook: drivers turning give way to cyclists going straight on (StVO 9(3), 8.1.4) | Second fix pass: every rider going straight on into the junction from the driver's own way holds the right turn that tick (it held only riders moving off from a stand) | |
| Leading walk interval (section 7) | Second fix pass: only the turns out over a crosswalk someone on foot waits at are held 4 s (it held every turn at the junction) | |
| Montreal: bikes cross on the walk signal (8.2) | Fourth fix pass: as an escape only (a rider held two cycles gets off and walks across on the walk light, `World::dismount_across`); riding across on the walk signal is not built | Follow-up. |
| Germany: stop first, then go (8.2) | Not built | Follow-up, with the other per-story rows (Paris, Copenhagen/Dutch, US/Idaho); only Montreal's no-right-on-red is a district policy. |
| Two-stage left from 4 lanes (8.1.5) | From 6 lanes (as in r27) | Each extra two-stage turn adds turn-box standing; to be measured before changing. |
| Turn box | Holds up to 3 riders in each place abreast; a full one makes riders wait at their stop line with the same ring breaker and last resort as a full far side | A one-rider box let a busy approach turn at two riders a cycle (DC2 (314,-290) jammed for 40 game hours). |
| Stop at the stop line, never in the junction (8.1.1) | Second fix pass: a signalled junction with no open crosswalk gets a stop line at the edge of its core (riders rode through its reds before), and a stop ahead that would stand inside it holds the rider at its edge | DC2's (159,155): 50k rider-minutes in two days stood inside it at the next junction's stop line 12 m from its middle. |

### 9.1 Third fix pass (2026-12-05): where the waits went, and what was changed

Measured with `crossings_probe` 48 h on the three test cities; numbers are d02122cf / fix 2 / fix 3.

- **Compound junctions.** Junctions whose boxes touch are one box to a rider: the room check reads the light of every junction the way through crosses, with or without a crosswalk (`red_into`), and any stop on the way through (`way_through_stop`). Before, the light of a junction with no crosswalk was never read from the junction before it (DC2 node 391 and (159,155)).
- **Stops inside a junction are now part of the room check**, so the safety nets bound them. Before, `stop_inside_ahead` was a hold of its own with no limit, and the core-edge wait was keyed by a stop the rider was not waiting for: waits of 2-3 hours.
- **Stale waits for room.** A rider that had waited for room and then stood at a red kept its place among the waiters, and riders with the green stood behind it. Now a wait for room lasts only the tick its check holds the rider.
- **Arms with no crosswalk at a junction that has crosswalks** get a stop line at the core's edge, as bare junctions have.
- **Route choice round chronic jams** (research 8.1.8, the reroute half): a junction's smoothed wait beyond a light cycle counts as that much riding. Measured effect is small (DC2 rider-minutes waiting 666k without it, 641k with it). The other half of 8.1.8 (dismount and cross on the walk light) is not built.
- **Where the extra waiting is.** It is mostly lights riders now obey. A variant that let riders through the reds of signalled junctions with no crosswalk, as d02122cf did, had 572k / 164k / 352k rider-minutes waiting against 641k / 248k / 373k. Those junctions number 24 on DC2, 19 on the big city and 4 on the island. The rest comes from waiting outside full junctions and from giving way to walkers stepping into the rider's line (fix 2: about 33k on the big city).
- **Right hook.** A driver from the rider's own way now also gives way while the rider waits at the red to go straight on. Traffic moves before riders in a tick, so the hold set as the rider rode in came a tick late. Measured right hooks: 8,047 / 7,258 / 6,562 on DC2.

### 9.2 Fourth fix pass (2026-12-05): lights that see bikes, the walk-across escape, and the real split of the extra waiting

**Signal timing for bikes, from practice.** Actuated signals call and extend a green from detectors; for bikes this needs bike detection (loops or video at the stop line, plus advance detection that can call or extend the green) [32]. NACTO prefers a minimum bike green of 8 s (4 s at the least) and longer at big junctions, sized to the time a standing rider needs to cross; Portland uses 5 s where bikes may be present and 8 s on major bikeways, with bike extensions of about 2-3 s like vehicle extensions [33][34]. Copenhagen and Amsterdam coordinate green waves at about 20 km/h (Nørrebrogade: 17% shorter bike trips out of town) [21][35]. A queue leaves at about 2,000 bikes per hour of green per bike lane (section 4).

**What the game did.** The actuated controller (`traffic/signals.rs`) counted cars only: a junction with 100-150 riders and few cars cut every green to `MIN_GREEN` (5 s), a cycle of four ticks, and a rider saw one green tick in four. Now each stop line has a detector loop count of riders (waiting, riding up to it, and the queue behind them), a green is not cut while its riders leave, and while the cross street waits it runs on as long as its queue needs (2 s start plus 1.5 riders a second, at most 40 s). The green wave (8.3) is not built.

**Walk-across escape (8.1.8).** Built: a rider held at a junction crosswalk's stop line for two cycles of its lights gets off and walks across with the walkers (on the walk light) and gets back on past the junction. 940 / 2,440 / 3,350 riders did so in two days (big city / DC2 / island).

**The real split of the extra waiting** (rider-minutes waiting at a stop over 48 h, by why, fix 4; d02122cf had no core-edge stops and no room check):

| | DC2 | Big city | Island |
|---|---|---|---|
| d02122cf total | 450k | 111k | 266k |
| fix 4 total | 607k | 237k | 346k |
| red at a crosswalk stop line | 207k | 58k | 147k |
| red at a core edge (signalled junction with no crosswalk on the arm; ridden through before) | 77k | 83k | 15k |
| no room past the junction (crosswalk / core edge) | 51k + 62k | 12k + 4k | 33k + 11k |
| giving way to walkers in the rider's line | 142k | 61k | 91k |
| crossing a street as a walker | 26k | 16k | 34k |
| two-stage turn box | 25k | 3k | 14k |

The two rules d02122cf did not have, obeying the lights at signalled junctions with no crosswalk and not riding into a full junction, add 190k / 99k / 60k on their own: more than the whole extra over d02122cf on DC2 (157k) and most of it on the big city (126k) and the island (80k). The 5% allowance of the bar is 22k / 6k / 13k. Giving way to walkers is the other large term (the walkers d02122cf's riders rode through: bike-walker conflicts were the safety problem). So "d02122cf + 5%" is not reachable while riders obey those lights and keep junctions clear; what it would cost is letting riders run the reds of crosswalk-less signalled junctions (24 / 19 / 4 of them) and roll into full junctions again, as before.

### 9.3 Final cleanup pass (2026-12-05): who waits first, what the safety nets count, and the walk-across escape tightened

Harvey accepted the trade of 9.2 (lawful riding; bikes about 15% slower, 4-6% fewer finished bike trips, cars 6-9% slower than d02122cf), so this pass fixes rule bugs only.

**DC2 (-114,-644), node 4294 (unsignalled, no crosswalk; 58 / 466 safety-net fires in 48 h in fix 4).** Traced tick by tick: the hold is room past the junction. The ride goes on along the arterial to (-128,-615), a signalled T 33 m on with no crosswalk, whose core edge stop lies 12 m out; only about 12 m of street lies between the two cores, and the evening queue for that light fills it every red. That hold is lawful (keep the junction clear). Two rule bugs made it last 90 minutes: (1) the riders waiting for room were ranked by their place in their queue and then by how long they had waited, but a head that had waited past `QUEUE_HEAD_TICKS` counted as place 0 like everyone else, so the riders at the back of the queue (who began waiting earlier, further back) took the places that opened every green and could not use them, while the heads at the line got none (seen in the trace: two places, given to riders 16 m and 24 m back); (2) the safety nets counted the wait from when the stop first came in sight, so riders inching up a long queue set them off. Now waiters go in by where they stand (nearest the junction first, `box_rank`) and the nets count only the time at the line itself (`Rider::line_since`). Over 96 h on DC2 the nets fire 30 / 137 (fix 4: 630 / 1,008) and 27 / 19 on a second seed; at (-114,-644) 7 / 0 and 2 / 0 (fix 4: 170 / 835). Over 48 h: 8 / 0 (fix 4: 213 / 506).

**What is not met.** The longest waits still exceed two light cycles in the evening rush: DC2 132 min over 48 h, 178 / 140 min over 96 h (two seeds), the big city 65, the island 127. These are riders queued (not at the line) on an arterial whose evening bike demand is above what the chain of junctions lets through in game time (a tick is 4 s of traffic and one game minute, so a light cycle is about 16 game minutes); before, the last resort let them go after 90 minutes, now they wait their turn. The way out is a green wave along such corridors or bike lanes (8.3), not another cap.

**Walk-across escape.** `Rider::afoot` is dropped whenever its point to get back on is no longer on the ride (a rerouted or new ride kept it before). A rider held for room gets off only where the way to its remount point is clear of riders standing there: it no longer walks across only to stand in the queue that held it. Red and room dismounts are counted apart: 48 h DC2 1,269 / 417, big city 600 / 43, island 2,904 / 96.

**Big-city rear-ends.** The probe now classifies each rear-end by where the car run into stood. Over 96 h on the big city (two seeds: 84 and 105; d02122cf 66, fix 4 94): about half mid-block, 22-30 at lights without a bike box, 11-20 at advanced stop lines, 1-3 at a bike-stretched green, 10-15 near unsignalled junctions. The two seeds alone differ by 21, the same size as the rise; no class points at one rule, and the advanced stop line is a fixed line 5 m back (no stop point that jumps). They follow the slower, more stop-and-go car traffic (private car speed 7.83 -> 7.2 m/s), not a rule bug. DC2's near misses over 96 h: 17 on both seeds (fix 4: 22, d02122cf: 11), mostly roundabouts (7 and 10) and jaywalking (7 and 2), which this branch does not change.

## Sources

1. Wikipedia, Idaho stop (France M12 rollout, Paris trial, counts): https://en.wikipedia.org/wiki/Idaho_stop
2. Ville de Paris, panneau M12: https://www.paris.fr/pages/le-panneau-m12-peut-changer-votre-trajet-savez-vous-ce-qu-il-signifie-35579 ; Grand Lyon M12 doctrine 2023: https://labdesespacespublics.grandlyon.com/app/uploads/2024/07/Doctrine-deploiement-M12-2023.pdf
3. Ville de Paris, Guide des aménagements cyclables, partie 3 Carrefours (June 2023), read in full: https://cdn.paris.fr/paris/2024/09/30/guide-amenagements-cyclables-partie-3-carrefours-juin-2023-light-Xlfv.pdf
4. OpenStreetMap wiki, FR:Red turn: https://wiki.openstreetmap.org/wiki/FR%3ARed_turn
5. Staatscourant 2019-23214 (NL board text): https://zoek.officielebekendmakingen.nl/stcrt-2019-23214.pdf ; Belgian police leaflet on B22/B23: https://www.politie.be/5418/sites/5418/files/attachments/hoe_fiets_ik_zoals_het_hoort.pdf
6. Staatsblad 1999-268 (RVV 1990, lights do not apply to cyclists turning right with the board): https://zoek.officielebekendmakingen.nl/stb-1999-268.pdf
7. Schleinitz, Petzoldt, Kröling, Gehlert, Mach (2019), (E-)Cyclists running the red light, Accident Analysis and Prevention 122, 99-107, read in full: https://tu-dresden.de/bu/verkehr/ivs/vpsy/ressourcen/dateien/publikationen/Schleinitz-et-al-AAP-2019.pdf
8. StVO §37 (lights, green arrow for cyclists): https://www.gesetze-im-internet.de/stvo_2013/__37.html
9. Stadt Bonn, Grünpfeile für den Radverkehr: https://www.bonn.de/themen-entdecken/verkehr-mobilitaet/staerkung-radverkehr-gruenpfeile.php ; Verkehrswacht leaflet: https://verkehrswacht.de/wp-content/uploads/2023/09/A4_Gruenpfeil_Radfahrer.pdf ; VwV-StVO 11.2021 (ADFC Unna): https://kreis-unna.adfc.de/fileadmin/user_upload/Expertenbereich/Politik_und_Verwaltung/Download/Neue_VwV-StVO_11.2021.pdf
10. Denmark right turn on red: https://cyclingindustry.news/denmark-changes-law-as-trial-shows-turning-right-on-red-lights-no-less-safe ; https://cphpost.dk/2019-03-04/news/still-no-right-turns-at-red-lights-for-most-of-copenhagens-cyclists
11. Vejdirektoratet, Cyclist behaviour in signalized intersections (2019 summary), read in full: https://www.vejdirektoratet.dk/api/drupal/sites/default/files/2021-04/Cyklisters_adf%C3%A6rd_eng_WCAG.pdf
12. SAAQ, Turning right on a red light: https://saaq.gouv.qc.ca/en/road-safety/behaviours/turning-right-red-light/what-law-says ; Quebec.ca: https://www.quebec.ca/en/transports/traffic-road-safety/traffic-rules-tips-for-all-vehicles/traffic-rules-intersections/turning-right-red-light ; CTV, A decade of right on red: https://montreal.ctvnews.ca/a-decade-of-turning-right-on-red-lights-in-quebec-1.1236717
13. FHWA-RD-98-108, Capacity analysis of pedestrian and bicycle facilities, ch. 3: https://www.fhwa.dot.gov/publications/research/safety/pedbike/98108/chapter3.cfm
14. Wierbos, Knoop, Goñi-Ros, Hoogendoorn (2020), The influence of jam density and merging cyclists on the queue discharge rate, J. Advanced Transportation, read in full: https://doi.org/10.1155/2020/9272845 (TU Delft copy: https://repository.tudelft.nl/record/uuid:33de7959-5a83-497f-acbd-beb292b06d86); Wierbos et al. 2021 (denser queues): https://research.tudelft.nl/en/publications/influencing-the-queue-configuration-to-increase-bicycle-jam-densi ; Yuan et al. 2019 (sublanes): https://repository.tudelft.nl/record/uuid:0386e5ab-14c8-481f-88be-7b3f078c1204
15. StVO §9 (turning): https://www.gesetze-im-internet.de/stvo_2013/__9.html
16. StVO §5 (overtaking, 1.5/2 m, filtering on the right): https://www.gesetze-im-internet.de/stvo_2013/__5.html ; ETSC on the 2020 StVO: https://etsc.eu/germany-updates-road-traffic-law-with-new-rules-on-lorry-turning-speed-legal-passing-distance-for-bicycles-and-new-cycling-zones/
17. Wikipedia, Idaho stop (state table and studies): https://en.wikipedia.org/wiki/Idaho_stop ; NHTSA fact sheet: https://nhtsa.gov/document/bicyclist-stop-yield-laws-and-safety-fact-sheet
18. CBC, cyclists may cross on pedestrian signal (April 2019): https://amp.cbc.ca/news/canada/montreal/cyclist-cross-pedestrian-1.5103083 ; Vélo Québec: https://www.velo.qc.ca/en/issues-and-positions/pedestrian-light-for-cyclists-an-advantage-and-a-responsibility/
19. Vélo Québec / MTQ guide for the metropolitan bike network (intersections): https://velosympathique.velo.qc.ca/wp-content/uploads/Spread_Guide_inters_Pont_LR.pdf ; Montréal, Christophe-Colomb protected intersections: https://montreal.ca/articles/avenue-christophe-colomb-amenagement-de-voies-cyclables-44616 ; Montréal, traffic lights explained: https://montreal.ca/articles/comprendre-les-feux-de-circulation-14736
20. NACTO, signal phasing strategies and leading bike interval: https://nacto.org/publication/urban-bikeway-design-guide/designing-safe-intersections/signal-phasing-and-timing-strategies/signal-phasing-strategies/ ; https://nacto.org/publication/leading-bike-interval-lbi-lagging-left-turn
21. City of Copenhagen Bicycle Account (average speed 16 km/h): https://kk.sites.itera.dk/apps/kk_pub2/pdf/1698_21dbd0e48795.pdf ; Cycle superhighways account 2019: https://www.bicyclenetwork.com.au/wp-content/uploads/2019/12/Cycle-superhighway-bicycle-account-2019.pdf
22. Dill, Monsere, McNeil, Evaluation of bike boxes at signalized intersections (Portland): https://www.pedbikeinfo.org/cms/downloads/EvaluationOfBikeBoxesPortland_Dill.pdf
23. NACTO two-stage turn queue boxes: https://nacto.org/cities-for-cycling/design-guide/intersection-treatments/two-stage-turn-queue-boxes ; Danish advanced stop box study (two-stage left required): https://vbn.aau.dk/files/483031594/19439962.2021.pdf
24. Pedestrian walk and clearance timing (MUTCD values): https://www.webpages.uidaho.edu/niatt_labmanual/Chapters/signaltimingdesign/professionalpractice/PedestrianCrossingTimeMinimumGreen.htm ; Maryland signal guide: https://roads.maryland.gov/OOTS/Chapter%2011%20-%20Ped%20Signs%20and%20Signals.pdf
25. FHWA-HRT-18-044, Safety effectiveness of the leading pedestrian interval: https://www.fhwa.dot.gov/publications/research/safety/18060/18060.pdf ; NYC DOT safety treatment evaluation 2005-2018: https://nyc.gov/html/dot/downloads/pdf/safety-treatment-evaluation-2005-2018.pdf
26. Protected intersection guidance: MassDOT Separated Bike Lane Guide ch. 4: https://www.mass.gov/files/documents/2017/10/26/SeparatedBikeLaneChapter4_Intersections.pdf ; Minneapolis: https://sdg.minneapolismn.gov/design-guidance/intersections/bikeway-intersection-design/protected-intersections ; Indian Wells (15-20 ft setback): https://cityofindianwells.org/home/showpublisheddocument/8979/638604574970270000 ; Montgomery Planning checklist: https://montgomeryplanning.org/wp-content/uploads/2023/09/Montgomery-Planning-Protected-Intersection-Checklist-Version-1.2.pdf
27. SPVM, Passing a cyclist: https://spvm.qc.ca/en/Fiches/Details/Passing-a-cyclist
28. Beck et al. (2019), How much space do drivers provide when passing cyclists?: https://bridges.monash.edu/articles/journal_contribution/How_much_space_do_drivers_provide_when_passing_cyclists_Understanding_the_impact_of_motor_vehicle_and_infrastructure_characteristics_on_passing_distance/19807750 ; Monash news: https://monash.edu/news/articles/more-than-a-stripe-of-paint-needed-to-keep-cyclists-safe
29. Ferenchak and Marshall, The relative (in)effectiveness of bicycle sharrows: https://trid.trb.org/View/1393928
30. Daniels et al., Design types of cycle facilities at roundabouts: https://documentserver.uhasselt.be/bitstream/1942/10530/1/Design%20types%20of%20cycle%20facilities%20at%20roundabouts%20and%20their%20effects%20on%20traffic%20safety%20some%20empirical%20evidence.pdf ; SWOV, priority for cyclists on roundabouts: https://swov.nl/en/fact/roundabouts-priority-cyclists-roundabouts-safer-no-priority
31. FHWA, Medians and pedestrian refuge islands: https://highways.dot.gov/sites/fhwa.dot.gov/files/2022-08/16_Medians%20and%20Pedestrian%20Refuge%20Islands_508.pdf ; FHWA safety benefits of raised medians and refuge areas: https://highways.dot.gov/safety/pedestrian-bicyclist/background-resources/safety-benefits-raised-medians-and-pedestrian

Not verified online this time: the French passing distance (1 m in town, 1.5 m outside, R414-4), a measured bicycle start-up time, the exact Raksuntorn and Khan saturation values, and NACTO's bike box page (it refused automated reading).
32. NACTO, Bicycle signal detection and actuation: https://nacto.org/treatments/bicycle-signals/signal-detection-and-actuation
33. NACTO, Signal operations (minimum green, red extension): https://nacto.org/publication/urban-bikeway-design-guide/designing-safe-intersections/signal-phasing-and-timing-strategies/signal-operations/
34. ITE, Signal timing and phasing for bicycles (Portland minimum greens and extensions): https://www.ite.org/technical-resources/topics/complete-streets/bicycle-signals/signal-timing-and-phasing-for-bicycles/
35. Centre for Public Impact, Green waves for bicycles in Copenhagen: https://www.centreforpublicimpact.org/case-study/green-waves-bicycles-copenhagen ; Streetsblog, Amsterdam bike green wave on Raadhuisstraat: https://nyc.streetsblog.org/2007/11/12/in-amsterdam-cyclists-always-get-the-green-light
