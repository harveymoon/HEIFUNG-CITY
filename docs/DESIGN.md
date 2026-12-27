# HEIFUNG://CITY: design from the drawing board

A procedural cyberpunk city builder that we keep tinkering with. This document is the
living design doc. New ideas and open work go to `todo.md` (its "Extras" section holds the
unscheduled ideas); the first ideas backlog is kept in `docs/archive/IDEAS_2026-10.md`.

## Pillars

1. **Everything procedural.** Terrain, lots, buildings, names, citizens, their
   personalities, signage, even the ads. Data files in `assets/` drive the generators
   and hot-reload while the game runs.
2. **A city that is alive at street level.** Citizens are individuals with homes,
   jobs, schedules and moods. You can click on anyone and read what they are thinking.
3. **Minds are pluggable.** Every citizen is driven by a `Mind`. Today that is a cheap
   rule-based mind with templated thoughts. The same interface takes an LLM-backed mind
   for "spotlight" citizens. The simulation never waits on a model.
4. **Deterministic, headless simulation.** The sim crate has no engine dependency. Same
   seed, same inputs, same city. It runs in tests, in a CLI, or under Bevy.
5. **Cheap to change.** Each system lives in its own crate with a small interface, so
   replacing traffic, the economy or the renderer never means rewriting the rest.

## Lessons taken from Citybound

Kept:
- Rust for the simulation, data-driven building grammar, planning tools that draw
  roads as polylines and zones as polygons, the "inspect anything" window, a flat
  stylised look that reads well from far away.

Changed:
- No custom actor framework or code generator. Plain structs and an ECS only at the
  engine edge.
- The simulation ticks on its own fixed clock. Rendering frame rate never drives it.
- Saves are serde snapshots, not memory dumps. A crash costs seconds, not the city.
- Real renderer with HDR and bloom so neon actually glows.
- Maintained 2026 toolchain: stable Rust, Bevy 0.19, egui.

## Architecture

```
crates/
  nd_sim      engine-independent simulation (roads, zoning, lots, buildings,
              citizens, economy, clock, save/load, Mind trait)
  nd_procgen  generators: terrain, parcels' buildings (many styles from a parts
              toolkit), streets, seamless textures, palettes
  nd_minds    Mind implementations: RuleBasedMind, LlmMind (+ backend trait)
  nd_audio    synthesised sound (no samples; render side only)
  nd_app      Bevy app: rendering, camera, planning tools, egui UI, hot reload,
              the remote API
assets/
  palette.ron           world and glow colors
  rules/buildings.ron   building grammar per land use and the style weights per tier
docs/
  DESIGN.md, REMOTE.md, ... (index: docs/README.md)
```

Data flow per frame: `nd_app` steps `nd_sim::World` N times according to sim speed,
drains `SimEvent`s, and creates or updates Bevy entities for anything that changed.
Citizens are rendered from their simulated positions every frame.

## Simulation model (v0)

- **Clock**: one tick is one simulated minute. 1440 ticks per day.
- **Planning**: roads, zone polygons and paint strokes are *gestures*. The master plan
  is what is built; a project is a named stack of deltas on top of it with undo and
  redo. Several projects can be pending at once, as in Citybound: the active one is
  edited and drawn bright, the others (`World::parked_projects`) are drawn as dim
  holograms and keep their own histories. Control points of any road or zone can be
  dragged, inserted or deleted; bulldozing marks a gesture for removal. Implementing
  one project applies its deltas over the master as the projects implemented before it
  left it (so where two projects change the same gesture or paint the same parcels,
  the one implemented later wins, with a warning) and rebuilds roads, parcels, zones,
  lots and lanes. Buildings whose lot survives the rebuild are kept, the rest are
  demolished. A save from before named projects loads its one project as "Project 1".
- **Roads**: a node/segment graph with per-direction lane counts. New polylines snap to
  existing nodes and split segments they cross. Walking uses A* over nodes.
- **Lanes and traffic**: every segment becomes offset lanes per direction, shortened at
  junctions. Each junction gets connector lanes for every movement (U-turns at dead ends,
  and since round 1 from the leftmost lane of a street with 2+ lanes each way at a real junction:
  `Lane::uturn`); lane arrows on each arriving street permit some of them. Defaults follow
  the lane count and the turning counts, revised every 600 traffic seconds: two lanes
  are a left-only lane plus straight-and-right (a shared left-and-straight lane while
  under 30% turn left), three or more get a left lane, straight lanes and a
  straight-and-right lane, with a second left lane when over 40% turn left. The player
  can set arrows per approach (`JunctionSettings::lanes`); highway ramps keep every lane open. Arrows
  are painted in every arriving lane before the stop line (`street::lane_arrows`): one arrow
  per lane, 8 m back (a second 25 m further on long approaches), 5.4 m long with 0.4 m shafts
  and filled heads for each allowed movement, so a left-only lane reads apart from a
  straight-and-right one from the top-down camera. Road paint (lane lines, stop lines,
  zebras, arrows, parking bays, courts) is a surface of its own (`Surface::Paint`): the asphalt's
  grain under a coat of white, lit, shaded and rained on like the road it lies on, the oil and tire
  marks running on over it. By night it is a little bright of itself (`daylight.rs`
  `PAINT_BY_NIGHT`), so that lanes can be told from above where no lamp reaches. (It was unlit, and
  by night a hundred times as bright as the asphalt beside it.) The plates of road signs are
  painted steel (`Matte`). Junctions with three or more approaches run an
  actuated signal: opposite approaches share a green (left turns yield to oncoming
  traffic), a green with nobody left to serve is cut after 5 s when another approach
  waits, and phases nobody waits for are skipped. [r29-cycling fix 4] Riders are demand like
  cars: each stop line has a detector loop that counts the riders waiting at it, riding up to
  it and standing in the queue behind them (`PedTraffic::bikes`, from `Feet::bike_calls` and
  the `held_by` chains); a green is not cut while its riders still leave, and while another
  phase waits it runs on past its set length as long as its bike queue needs
  (`signals::bike_green`: 2 s start plus 1.5 riders a second, at most `MAX_GREEN` 40 s;
  `Intersection::ext` is the stretch). Only cars held a green before: a busy bike approach with
  few cars got 5 s greens in a cycle of four ticks. The walk lights do not come on again during
  the stretch (it begins after the walkers' clearance), so walkers going the same way as the
  riders wait up to about 35 s longer for the next green; that is how detector-stretched greens
  work in practice. A green opens with a protected left
  arrow (up to 7 s, oncoming red) when left turners queue in a lane of their own and
  their head has been yielding, or when any left turner has yielded 20 s; a starving
  left also ends an endless green. On a one-lane approach a car going straight or right
  behind a waiting left turner pulls onto the shoulder at low speed, passes on the
  right, stops short of the crossing if it must, and merges back; on wider approaches
  followers change lanes out from behind the turner. Cars path over
  the lane graph with A* (lane changes are steps between parallel lanes; every vehicle
  on a lane adds to its cost, so routes spread out; [r24-routing] bounded by landmarks (ALT,
  `traffic/landmarks.rs`: eight lanes round the network's edge, every lane's fixed cost from and
  to each, rebuilt with the step caches on a road edit; it finds the same cheapest route as the
  crow-line search, stays far under the 20k expansion cap on a 10.8 km map, and knows a goal out of
  reach without searching; `ND_LANE_LANDMARKS=0` turns it off), follow the intelligent driver
  model, queue behind each other and stop at red lights. They move into the lane their
  next turn needs as soon as the gap is IDM-safe for them and the follower there, drift
  across over a few seconds, and overtake buses at stops and slower trucks when a
  parallel lane is free. New cars pull out of the kerb only into a gap (the next driver
  lets them in after 15 s). [r45-crew] What waits to pull out never stands in anything else that
  waits (`traffic/kerb.rs`): only as many stand at the curb as have room there, bumper to bumper
  by their true lengths; whoever finds the place before its gate taken waits out of sight
  (`Car::inside`: in the garage, in the yard, beyond the map's edge), not drawn and not to be
  clicked, and comes out when that place is free, the longest wait first. A truck called to a gate
  stands in the nearest free place along that curb. A driver nobody lets out turns to the other
  side after four minutes, but only onto a free place there. Traffic from out of town takes, of
  the lanes that come in at a road's end, the one where the fewest wait. A car stalled 40 s before a full exit, or 10 s at a lane
  change it cannot make, takes another way, which breaks gridlock rings ([r42-hkbugs] in a
  ring of full lanes, `Traffic::in_lane_ring`, any way however long, tried again every 40 s; one
  whose destination is on the full road itself goes around the block to it). Lane changes stop at the solid line before a junction or a roundabout junction
  (the last 20 m, more at speed, up to 32 m) and never happen inside one: routing plans
  them on pieces with room before that line (`SHORT_CHANGE_COST`, `SOLID_CHANGE_COST`), and
  a car not in the lane its turn needs by the line carries on in its own lane and finds
  another way (it misses the turn) instead of stopping for a gap. A curve is laid in pieces
  shorter than a car; its joints (`Lane::joint`) are no ends to a driver ([r46-bends]): one looks
  over them for lights, queues and the gap beside, and goes on over them with the lane change still
  to make, up to the end of the whole stretch. (A roundabout's ring has none: its rules go by lanes
  and exits, `traffic/roundabout.rs`.) Only with no other way at
  all does it wait at the line: then the driver behind in the next lane leaves it a gap as the
  queue moves (the zip), and two cars side by side each wanting the other's lane swap places.
  After 15 seconds there it goes, as from the curb, as soon as whoever comes can still stop
  (`room_to_commit`): beside a stream at full speed nobody else ever leaves so much room.
  A change is drawn as a glide: the sideways offset eases along a half cosine over 2.5-3 s of
  driving (8 to 45 m) with the nose along it. Cars already in the junction count against the
  room on its exit, so a run of cars cannot fill the box behind a standing tail.
  [r47-small] **A vehicle goes the way it points**, at every speed of the game. It moves to the
  side only as it rolls, by at most 0.4 m a meter (`Car::steers_aside`): changing lanes, giving
  room to a siren, around a wreck. One that stands needs 5 m free ahead in the lane it wants
  (`can_steer_over`); two lanes over is two changes, the second once it is out of the lane it came
  from; it comes into the next lane right beside where it was (`Traffic::along`), and out of a
  parking place from where it stood (`Car::comes_from`). It steers over to make room, and back,
  gently and comes in straight (`Car::eases_over`), so that one that stops on the way does not
  stand askew. Its heading is the way its nose goes (`DriveState::slant`). Off the lanes (tow trucks, takeovers) it is steered like a car, with a
  turning circle, and backs up first where that is too wide (`traffic/stunt.rs`); trucks take the
  port's own road the same way, backing into the bays (`nd_app/src/truck_way.rs`), and drive in at
  a gate around their turning circle (`DriveIn::onto_the_lot`). It is drawn along the way it drove
  since the last picture, its rear wheels trailing the front ones (`Follow::along`,
  `nd_app/src/render/vehicle_pose.rs`; the moments of the last two steps are kept in
  `DriveState::poses`), never along the straight line between two pictures: at 16x that line cuts
  every corner, and cars were drawn sideways and backward.
  [r45-apart] **No two vehicles in one place.** A lane lists a vehicle by its front bumper, but a
  bus, a truck or a car that has just turned still lies on the lanes it came along. After every
  substep `Traffic::find_tails` (`traffic/body.rs`) looks up how far along each lane the rearmost
  body reaches back; whoever comes up behind, turns in after it or changes lanes there sees that
  tail (`last_on`). A lane change with no gap for it by the end of a short piece of street is put
  off to the next piece, whose lanes go on side by side (`put_off`): it was made into the queue, or
  waited for in the lane. A way around by the lane beside counts only with a gap there now. The gap
  that drivers leave for someone (the zip, a car pulling out) is held by those on up to eight lanes
  before it as well, if they will drive on that lane (`Claims`), or on a street laid in pieces of a
  dozen meters nobody saw it in time. The world tells the traffic who is parked along each lane
  (`World::parked_in_lanes`): nobody pulls in there, squeezes past a left turner there, is pushed
  there after a scrape or makes way for a siren into a parked car. Cabs, vans, police cars and
  ambulances go for a free place at the curb (`aim_for_curbs`, `free_place`), nobody parks where one
  of them stands (`Traffic::at_curbs`), and no parked car reaches onto a crosswalk
  (`CLEAR_OF_CROSSWALK`). [r47-small] They roll into it: a driver picks the place up to 60 m before
  it, from the street before the corner too, best one with 7 m free behind it (`ROLLS_IN`), and
  steers over in an S over the last 12 to 18 m (`Car::rolls_in`), as one does who parks. The place
  is theirs from then on (`DriveState::place`). The curb is one line for them as far as the street
  runs on without a corner (`curb_along`), however short the pieces it is laid in; the way ends on
  another of them where the place is there. A way to a house ends in the lane at the curb, also
  where it stands across a one-way street or on a footpath off the street (`nearest_lane_on`,
  `RoadNetwork::curb_toward`); a container truck already past the gate it is sent to drives around
  the block (`redirect_around`). A driver brakes for its stop from the street before
  (`lookahead`, `Wait::Arriving`): it is not set back to a stop it ran past, and one that a rule
  puts somewhere else (into a gap further back, out of a yard) is there at once and does not slide
  there (`Car::is_put_there`). Vehicles standing in another, of 1,000 on the road, over three hours:
  hk_d40 45 to 13, dc2_d68 48 to 17, island_d108 35 to 14 (big82 52 to 54: nearly all of them one
  old pile-up at the end of a highway). Traffic physics runs 1.5 seconds per sim minute so a car at 50 km/h
  moves at a believable pace on screen at 1x; trips therefore take sim-time tens of
  minutes, the usual city-builder compromise. Right-hand traffic; lane sets are centred
  on the road; junction curves stay inside the junction; cars refuse to enter a
  junction whose exit lane is full; a vehicle 30 traffic minutes on one route replans from where it stands, and nothing is ever taken off the road for being slow: jams are part of the city and drivers feel them. Pedestrians walk on the
  right-hand pavement.
  [r27-yield] (PT31-26) Giving way at a junction goes by the junction's conflict table
  (`traffic/conflict.rs`, built with the lanes): per connector, the connectors from other lanes
  whose path crosses or comes within 1.8 m of its own, or that end in the same exit lane (a merge),
  with the point along each. A driver about to enter gives way only to a vehicle whose movement
  meets its own: in the box, while that vehicle is on the point (one stood there for over a minute
  is passed, as before) or moving towards it (one standing short of it, queued behind others, is
  not in the way); on a side road, to a main-road vehicle whose next movement there meets its own
  within 4 s of the point; turning left, to an oncoming vehicle going straight or right into its
  path. The decision is taken within stopping distance of the line plus 25 m (at least 60 m).
  The stop line before a crossing at a red counts as a red light, not giving way.
  `ND_YIELD_LEGACY=1` (or `Traffic::yield_legacy`) runs the old rules for before/after runs;
  `examples/r27_yield_probe.rs` is the census of who gives way to whom.
- **Roundabouts** (`Gesture::Roundabout { center, radius, lanes }`, Road tool preset): a
  one-way ring of 1 to 3 lanes, 24 to 240 m across, traffic keeping the middle on its left
  (anticlockwise on screen). The gesture is stamped over the plan and never edits road
  gestures: at rebuild `Plan::built_roads` cuts the streets and paths *older than the ring*
  out of the circle (`roads::layout_rings`, by gesture order), so the old junction goes,
  signals and all; roads drawn after it are kept inside and out and join it where they
  meet it. The ring goes down first with a vertex at every join and the arms snap onto
  those vertices. So undo, bulldoze or a radius change in the Edit tool just rebuild.
  Highways pass over, track is not cut. The middle is open land behind a mountable apron,
  a curb and a sidewalk ([r45-crew] in every circle, also the smallest: people walk there,
  and most of them hold a lot or more): parcels are cut along that sidewalk and any roads inside,
  so it can be zoned and built on, and rings can nest when the inner one's pavement
  clears the outer one's by a lane and a pavement (partial overlaps are refused).
  Buildings under the ring road come down as for any road works. In the lane network
  (`traffic/roundabout.rs`) ring lanes run at `Ring::speed` (sqrt(2 r), 7 to 13 m/s), nothing
  is signalised. Arms on the outer perimeter turn right onto the ring (into its outer
  lanes) and are left from the outer lane; arms joining from the open middle (roads
  inside the ring) turn left onto it, into the inner lane, and are left from the inner
  lane; every ring lane continues. Ring pieces are flagged `Segment::ring`, so a
  three-lane ring is never taken for a highway carriageway (one-way, three lanes). Entries give way with gap acceptance: a car about to reach the
  line goes unless a ring vehicle that will pass the entry (not leave by it) is in the
  junction or arrives less than 3 s after it, looking back round the ring as far as a ring
  car covers in 9 s (at least 45 m);
  ring traffic never yields and only follows a car merged ahead. A ring car that has stood 20 s at the end of a ring lane
  behind a ring that does not move gets off at the arm it is at when that arm has room
  (`Traffic::bail_off_ring`): a one-lane ring packed solid otherwise never moved again. Passing an arm in a
  lane on that arm's side costs routing a little, the more lanes in from the side the
  more (`RING_OUTER_THROUGH` per lane), so the first exits keep to the outside and later
  ones go round further in, changing back out between junctions; ring arrows are fixed
  (the adaptive junction arrows leave ring nodes alone). Hovering the tool shows the ring,
  the road it takes up, the joins and the lots under the ring road (red); clicking stamps it
  into the active project.
  [r17-roundabouts] Two-lane rules on compact roundabouts (under 80 m across; ring roads keep
  leaving from the edge lane, their arms far apart): outer arms join and leave by the outer
  two lanes (inner arms by the inner two), an arm narrower than the ring also reaches the next lane in, and
  entering or leaving by a lane further in costs `RING_INNER_LANE` (4 m) each way, so the
  first exit goes from the outer lane and later exits and U-turns go in by the inner lane,
  round on it and out from it with no lane change. A car leaving from the inner lane
  crosses the outer one and gives way to moving outer-lane traffic within 2 s of the exit
  (`inner_exit_blocked`; a standing car lets it out); entries give way to every lane. A
  two-lane arm onto a multi-lane ring is painted by exit (right lane right+ahead, left lane
  ahead+left). Widening keeps the outer edge (`Ring::widened`, `World::widen_roundabout`):
  the lane comes out of the island, nothing round the ring is taken. Ways to widen: the
  Edit tool's lane buttons, the Road tool's roundabout clicked on an existing ring's island
  with another lane count, the Alerts window's "Widen to N lanes" under
  `roundabout_over_capacity`, and remote `widen_roundabout`. New rings from 50 m across
  default to two lanes (`ring_lanes_for`) unless the player picks. Arm zebras stand
  `RING_CROSSWALK_BACK` (13 m) beyond the widest half width, about two car lengths out
  from where the arm's lanes begin, so cars stopping for walkers stand on the arm.
- **Driving** (`traffic.rs` `DriverProfile`, `world/driving/`, `takeover.rs`): turns follow a
  circular arc tangent to both lanes (the fillet of their corner), long vehicles swing wide, and
  cars are drawn along the poses of every physics substep (`Car::pose_at`) rather than a straight
  blend across a 4 s tick, so nothing cuts corners. Each driver gets a profile from age,
  personality (caution, hedonism) and drunkenness: desired speed, IDM headway and acceleration,
  reaction lag, signal compliance (late ambers, reds), lane-change eagerness, skill (weave). The
  old drive slower with slower reactions; rebellious youth faster, closer, through late ambers.
  Citizens drink at venues (hedonists only), sober up over hours; rebellious drunks who own a car
  drive anyway (`citizens::wants_to_drive_drunk`) and weave over the lines. Crashes: running
  into the car ahead (profiled drivers cannot brake harder than 8 m/s per s), red lights run into
  green cross traffic, drunks running off the road, weaving sideswipes, misjudged gaps. Minor
  ones stop both cars a minute or three; bad ones (closing speed) write cars off and may hurt
  people: a witness calls 911, a `Crash` incident brings the police (who may arrest a drunk or
  red-light driver) and each injured person gets an on-road `Medical` incident and an ambulance;
  a crashed car is pushed onto the shoulder of a kerb lane and the traffic behind eases past it at
  a crawl where its body fits beside it (`traffic/hazard.rs`; no room, as for a crash in an inner
  lane or a junction, and it changes lanes or waits and re-routes). Once the police are on scene
  (or have gone, or 45 minutes after a crash nobody reported) the nearest tow company with a truck
  free sends a recovery truck (with none in town, one from out of town comes in from the map edge,
  by any road end that reaches the wreck). It drives there with amber beacons (no siren: nobody
  pulls over), and within 250 m (or 1 km to go along its route) takes the siren's off-law moves
  round the queue (the opposing lane when clear, the kerb past standing traffic; never a red
  light), stops just behind the wreck (on the lane before when there is no room on its own) and
  hauls it to the yard or off the map. A bad crash can roll a car onto its side or roof (drawn
  so); the crew rights it (`RIGHTING_MIN`) before hooking it. A crash whose call stays open two
  hours has its tow called anyway. The inspector shows a wreck's wait ("Waiting for a tow"), then
  "Truck inbound" with a locate button, and draws the truck's road to it while it is selected. A truck not there within an hour is called off and the
  wreck hooked where it lies (a truck from the far side); only a wreck no road leads away from is
  craned off after a day. (The out-of-town tow used to aim only for the nearest road end, often
  behind the wreck with no way to turn, so wrecks stood for a day.) Street
  takeovers: on ~30 % of nights (with a crew) at 22:00 a meet is planned; rebellious young locals
  drive over, outsiders roll in off the highway as a pack ignoring lights, the junction is closed,
  cars ring it and the flashiest spin donuts in tyre smoke, a crowd walks over, a neighbour calls
  the police; police on scene break it up (some arrests, cars impounded), else it ends after
  45-80 minutes and everyone leaves in convoy.
- **Moto packs** (`world/moto.rs`, `street_events::MotoPack`): from day 10, at 20:00 on 25% of
  evenings with no takeover planned (by a hash of the seed and the day), when the takeover crew
  has members who ride a two-wheeler, a pack ride is planned 20-150 minutes later. Up to four
  local gang members on bikes ride to a road end at the city's edge (the meet) and wait at the
  kerb; once they are in (or after 45 minutes) a club of 3-7 riders from out of town rolls in
  there as a column, two abreast where the street has two lanes in, and the locals pull out
  into it. They all take the same route through town: past the nightlife nearest the middle of
  town (else the lot nearest it), then off the map at the farthest road end. Riders drive a pack
  profile (`moto_profile`: 1.3-1.45x the limit, close, hard on the throttle, overtaking and
  changing lanes through ordinary traffic); the leader runs every light, the rest a late red
  now and then. The column stays loose but together: a rider more than 60 m ahead of the pack
  eases off, one as far behind opens up. Locals peel off home once through the nightlife.
  Three ticks after they set off a witness calls it in on most rides (`CrimeKind::RecklessRiding`);
  a police car on patrol, or the one sent, that comes within 150 m of a local rider gives chase
  (60%, once a ride) with the chase system, the rider fleeing on their bike. Riders are marked
  `GangRole::pack` ("MOTO PACK" in the car inspector, `moto_pack` in the API); the ride is in the
  news and the event record (reds run, chase). API: `incident {kind: "moto_pack", at}`.
- **Street races** (`nd_sim::street_events`, `world/nights.rs`): a young town has no scene, so
  neither races nor raves happen on their own before day 10 (`SCENE_FROM_DAY`; the API forces one
  any time). From then, at 23:00, on 35% of nights when three or more locals aged 18-42 at home
  with a fast car of their own (tuned, a coupé, a superbike, an
  expensive saloon or wedge; rebelliousness 0.45+) are free and no takeover is on, a race is planned
  for 23:30-01:00. The crew (up to 8, flashiest first) drives to an empty lot or a surface car park
  (the meet: near their homes, on cheap land) and parks up in rows, nose to the street
  (`Spot::bay`, a `Ring` stunt); onlookers walk over. Once everyone is in (or most after 40
  minutes, a pair after 80) they show the cars off for ten minutes, then the flag drops: every car
  pulls out onto the same route over the streets to another such lot 450 m to 2.4 km away (550 m
  by road at least) with a racing profile (`DriverProfile::racing`: 1.55x the limit, hard on the
  throttle, through every light; a `GangRole` with `race` set and phase `Racing`, held at the end
  of its route instead of parking). Cars park up at the finish in the order they arrive (the
  winner first) and party there for 50-90 minutes. On most nights (by a hash of the race) a
  neighbour at the meet calls it in when the engines go: a `StreetRace` crime at the finish. Police
  on scene there wait for the first car in, then bust it: each racer at the party may be arrested
  (40%, at most three; the car impounded and towed like a takeover's), every other racer caught is
  fined 250 from their household (`Flow::Fines`), and one may floor it, handed to the chase system
  (`try_chase`, the incident's suspect set to them). Then everyone drives home. The race is in the
  record, the news and the inspector ("STREET RACER · racing to Lot 24", the place they came in).
- **Warehouse raves** (`world/nights.rs`): an old warehouse is a cheap (low tier) industrial
  building standing (not a dock, plant, station or service). At 22:00 each is weighed by the
  culture living within 900 m (`RavePull`): young night owls (18-34, hedonism 0.55+) / 30 plus
  artists (`pressure::is_artist`) / 6, plus 0.25 when the city has an art scene; 1 or more is a
  scene. The strongest with a scene, if it has not held one in four days and the city none in two,
  opens at 23:00 with a chance of 12% per point of culture (at most 30%). Night owls and artists
  within 1.6 km who are at home or idle (nobody is pulled out of a bar or a shift) walk over (two
  in three take up the word; more word goes round every
  20 minutes until 01:00, 70 guests at most) and queue along the pavement from the door; the door
  lets two in every two minutes (`Activity::Visiting` the warehouse, mood up, a memory) for 8 on
  the door, half of it the hire of the place to whoever runs the warehouse. Beams
  sweep the sky over the roof and coloured light pulses to the beat. After the first hour the
  neighbours within 220 m who are home lose sleep and mood every half hour (a Noise concern), and
  one may call the police (15% plus 4% per neighbour woken, at most 85%): an `illegal rave` crime at
  the door. Police on scene shut it down, fine the promoter 400 (a quarter of the time taking them
  in); otherwise it winds down between 03:00 and 04:30. A city without a scene near its warehouses
  never has one (tested).
- **Paths worn by real feet** [r10-worn-paths] (`nd_sim::foot_wear`, `world/foot_wear.rs`,
  `nd_app` `render/foot_wear.rs`): a walking-heat field of 2 m cells in sparse 128 m chunks. Every
  tick each walker on foot at grade lays its step (`prev_pos` to `pos`) into it, one count per cell
  passed (not on raised walkways or decks; a jump of more than three ticks' walk only marks where
  they stand); people waiting at a stop add 0.06 a minute, people on a bench 0.03. On the hour
  everything fades (half-life 3 days), so a cell holds about 4.3 x the passes a day kept up, and a
  path that falls out of use is gone in a week or two. Saved quantised (a letter per cell on a log
  scale, zero runs as numbers); old saves load clean and wear in. The renderer draws it as a mask,
  not triangles: per chunk up to two translucent lit sheets with 128 x 128 textures (1 m texels)
  built on the CPU, a few tiles a frame after each hourly fade. Soft ground (park lawns, vacant
  lots, verges, open land, a run-down park's dirt walks) wears from heat 40 and is bare earth at
  600, with broken gritty edges from world-fixed value noise; the colour follows the climate (pale
  dust in the desert, dark mud temperate and tropical, slush arctic, ash volcanic; a wet track
  darker down its middle). Paving (pavements, footpaths, a park's paved walks, built lots and
  plazas) darkens in blotches from 200 to 8,000 (outside busy doors, stops, station entrances and
  crossings). Carriageways, rails and water get nothing. The soft sheet lies 5.5 cm over the built
  ground (over a lawn, under paved park walks and pavements), the paving one just over the kerb.
  The `foot_wear` map layer shows the heat itself and the remote `foot_wear` command reports it.
  Walkers stay on the walk graph (no new shortcuts): tracks form where the graph already crosses
  open ground (lot loops and gates, park walks' edges, vacant lots, open land).
- **Lots remember what stood there** [r11-lot-memory] (`nd_sim::lot_memory`, `world/lot_memory.rs`,
  `nd_procgen::lot_memory`, `buildings/ghost_signs.rs`, `nd_app` `render/lot_memory.rs`): a short
  history per lot. A trace is recorded when a building is gone (when the rubble is cleared, or at
  once for a car park or a civic structure; not for a site cleared before it opened): its outline (the lot, or its merged plots), floors,
  land use, trade, name, seed, when it was built and went, and why (the demolition's reason). The
  demolition keeps the old name and trade, since during a redevelopment the building's own fields
  are already its successor's. And when a standing building's trade changes (`set_business`: a
  new kind or shut) or a shopfront's tenant does (`sync_tenants`: the sign's trade), with what it
  was and what it became (noted once if both happen in the same hour). Traces are found by place
  (the lot whose outline holds the trace's centre), so a recut lot keeps the history of its ground;
  at most 4 on a lot and 3,000 in the city, the oldest going first. Saved as one tuple a trace with
  lengths in decimetres (about 140 bytes a trace); old saves load with no history. No random draws.
  Drawn from it, procedurally, at no cost a frame:
  - on a standing building's wall that faced the old ground within 2 m of the shared edge and
    reaches the ground (so not across a gap, not on the successor standing on the lot, not on a
    car park's or a park's neighbours), the ghost of the old house: a patch of old plaster up to its
    roof line (a gable, a mono-pitch, or a flat roof with a lower back extension, from its seed and
    height, held under the wall's own top), the dark flashing line where the roof met the wall, the
    floor lines, scraps of each room's wallpaper (some stripped), the chimney breast with a
    fireplace per floor and its stack's outline, a row of tile scars under a pitched roof. It fades
    by the week to a faint scar after six weeks. Drawn into the neighbour's chunk layer
    (`append_building`); the renderer keeps each trace's fade stage and redraws only the layers
    round a trace that is new, gone or a week older;
  - on a lot left vacant, the old slab in cracked 1.6 m squares, its footings broken along the
    outline, a patch of kitchen tiles, weeds in the cracks; each week the weeds take more until it
    is gone at ten weeks, or something is built (with the vacant-lot dressing). On dear land (a
    parklet) the lot is bare cleared ground round the slab for two weeks, then the owner has it
    turfed;
  - on a building whose trade changed or shut, the old sign painted over above the shopfront (over
    that shopfront for a tenant's): a patch of fresh paint with its screw holes, the old name (or
    trade) faintly through it in stencil letters, fading over four weeks to faint; a third of the
    time the old door bricked up, and a shopfront that is no shop any more filled in with
    blockwork round a small window.
  The building inspector shows "WHAT STOOD HERE" (one line a trace: "Day 12: Rust Row, a 4-storey
  block of homes, pulled down (bulldozed: the zone was cleared); stood 30 days"), the lot hover
  card the last two; `inspect` carries `what_stood_here`, and the remote `lot_memory` reports it.
- **Soft edges and shader grime** [r12-grime] (`nd_procgen::weathering`, `nd_app`
  `render/weathering.rs`): weathering drawn in the shaders, city-wide, with no extra triangles on
  walls or pavements, no extra draw calls and no work a frame. Meshes carry a **weathering
  channel**, one pair per vertex in their second UV set (`MeshData::aux`), written when they are
  built anyway: a building's walls (masonry and render fully, panels and metal 0.8, frames and
  tarps 0.45, glass 0.3; containers, ground, glow and paint not at all) get `[wear, ground height]`
  (`append_building`); a pavement `[-wear, packed]`, its distance in from the back edge and its span
  to the kerb (`kerb_ribbon`, marked per corner so the interpolation gives the true distance); a
  convex lot's floor is laid as a fan from its middle, the middle marked with how far in it is
  (`fill_lot`). Those meshes wear a copy of their surface's own material with a small shader
  extension (`WeatherMaterial`, one per surface, so no draw is added; it keeps the chase camera's
  cut and uses the cut's prepass). On walls: a ragged grime band at the foot (0.3 to 1.3 m by
  wear), rain streaks in narrow columns under each 3.2 m storey's sill line, dirt where the ambient
  occlusion is (inside corners, recesses; needs SSAO, so Medium and High), faint blotchy staining,
  and in a damp climate darkening and patchy moss low on the shaded north side (-z, where the sun
  never stands) and on old roofs. On the ground: weeds and grass creeping in ragged clumps from
  the soft edge (further on neglected ground), soil washed over the edge, grime along the kerb,
  patched slabs and cracks, AO dirt in corners. Fine detail fades out from 120 to 650 m.
  **Wear** (`building_grime`): (0.18 + 0.55 x age/(age + 30 days)) x (0.45 + 0.9 x (1 -
  condition)), +0.16 low tier / +0.04 mid / -0.08 high, +0.18 industry, x0.45 spires and luxury,
  x0.7 offices and tech, x1.25 heavy industry and logistics, x1.2 slums, 0 for the capsule domes;
  pavements by the street's land value (`street_grime`, 0.75 - 0.65 v); lot floors by their
  building's (unusable ground 0.7). **Climate** (uniforms, `climate_grime`): brown-grey grime and
  green growth temperate and tropical (damp 0.75 and 1), pale dust and little growth in the
  desert, black soot volcanic, little damp arctic. Wear is baked when a mesh is rebuilt (as it is
  anyway), so a building greys as it is redrawn. Settings, Graphics, "Grime and soft edges" (saved
  in `settings.ron`; remote `graphics {weathering}` for a run; `ND_WEATHERING=0` off at start;
  `ND_WEATHERING_K` scales it for judging the look). Off, and in the heat, focus and ghost views,
  the meshes wear their plain materials (`apply_weathering`), so the material swapper and the cut
  work on them unchanged.
- **Yards and fronts that say who lives there** [r12-yards] (`nd_sim::yards`, `nd_procgen::yards`,
  `nd_app` `render/yards.rs`, remote `yards`): the clutter round a home comes from its household.
  What each household puts out (`home_wishes`) is a hash of its members' own seeds, ages, bikes,
  vehicles and trades, so the same household always shows the same things and they change when it
  does (a child grown up, a baby, someone moving in, a new job, a bike bought); nothing is saved and
  no random stream is touched. Children: a toddler's trike or toys, a 5-11 year old's little bike
  (on its side, stabilisers) and a ball or a hopscotch grid in chalk, a teenager's bike and a ball in
  the yard. The old (67+): pot plants on the step and the eldest's chair out front. Grown-ups: their
  own bike by the door (`owns_bike`), a motorbike on a stand half taken apart (an engine trade:
  mechanic, tow yard, scrap yard, bike shop, dealer, taxi firm; or a rider of a two-wheeler with
  curiosity over 0.55), a workbench and sawhorse (a trade with tools, or a careful tinkerer), a kettle
  grill or an oil-drum barbecue (cooks, and the sociable who like a good time), a surfboard by the
  door within 400 m of a public beach on the sea or on the sea front, in a climate with a mean of
  10 °C or more (not volcanic or arctic maps; never by a lake or a river) (beach trades and the young
  at heart; [r14-photofix]), pots
  for gardeners. The washing is out 08:00-19:00 when it is dry and bright (cloud under 0.55, not
  raining: cloud 0.6+ on a map with rain or snow, the renderer's own line; not in a storm or a gale)
  for about a third to most households by size, and in otherwise. At most six things a household,
  one grill, workbench, chair and set of pots a home. A block of flats (more than 4 homes or 3
  floors) puts its pots and washing at the household's own window (a window box, a pole of washing
  out of the window, HK style), its bikes and boards by the door.
  Where things stand comes from the drawn building: in the chunk job that draws a home, its geometry
  (before it is raised onto its pad) is rasterised on a 0.5 m grid over its lot: every part that
  stands on the ground (under 2.2 m: walls, fences, sheds, trunks, steps) blocks its cells and 0.3 m
  round, every roof or slab overhead covers them, and what is open inside the lot (0.35 m in from its
  edge) is free, with its free radius. The roofs give the house's front and back rows and its
  middle; the step is open cells right in front of the front wall nearest the middle, the front
  garden and the back yard roomy cells scattered by a hash and kept apart; a house built at the
  street steps out onto the pavement against its wall (the kerb's height); a block's windows are its
  street-side switchable window lights from the first floor to 30 m. Kept per home in
  `Sim::yard_spots`. Drawn only near the camera: homes within 150 m of the eye get their things,
  fading out from 105 to 140 m (`VisibilityRange`), none at all with the eye more than 220 m over
  the ground; the homes in reach are looked at twice a second or when the eye moves 6 m, a home's
  things placed again only when its household signature, its drawing or the washing changed. Each
  look (13 kinds, 45 looks: about 100-900 triangles each) is one small procedural mesh per surface
  built once and shared, so the GPU draws each look as one instanced batch on the building surface
  materials. A click on a thing selects its owner (`pick_ray`, close up, ahead of the house); the
  building inspector lists "OUT FRONT AND IN THE YARD" (on a block "AT THE WINDOWS AND THE DOOR"),
  each line ("Kai's bike") selecting that person; `inspect {building}` carries `out_front`.
  `ND_YARDS=0` draws none.
- **Road wear and maintenance** (`nd_sim::road_wear`, `world/roadworks.rs`): every street piece
  the city looks after (not paths, track, bored tunnels, highway carriageways or anything past the
  map edge) wears 0.0033 a day with age (about 300 days to crumble) plus 0.00012 per vehicle sample
  per lane per 100 m (vehicles seen on the piece every 10 minutes, lorries and buses x4: a lane
  holding a car per 100 m all day adds about 0.003), bridges 35% faster.
  Wear is kept per segment with each piece's midpoint, so road works carry it to the pieces that
  are still there and new road starts smooth (`RoadCondition::remap`). At midnight the crews work
  down a queue of pieces worn past 0.3 until the day's allowance is spent: the allowance is the
  funding level (0-150%, City Data's Economy › Taxes Road maintenance slider, default 100%) times what the
  network needs to stand still (lane-metres x 0.033 a day); resurfacing costs 6 per lane-metre per
  unit of wear and leaves the piece like new; the job the money runs out on is patched part way.
  The queue is honest about whose street gets fixed: priority is wear x (0.35 + 1.3 x land
  value), so at the same wear dear land goes about three times ahead of cheap land (rich
  neighbourhoods call the council and the council answers). Cut the line and the poor streets
  crumble first (tested: at a third of the need, the dear side stays near its start while the
  cheap side wears on). Spending is booked as `Flow::RoadMaintenance`. From 0.35 wear the lanes
  are rough (`Lane::rough`): drivers keep up to 35% under the limit (`limit_at`) and misjudge gaps
  and run off the road up to 2.5 times as often (the same rolls, so no new draws). Worn pieces are
  drawn with dark wheel ruts (from 50%), cracks (from 40%), patches (from 55%) and potholes (from
  75%), placed by a hash of the piece's midpoint; the Road condition layer colours every street
  green to red; hovering a street with Inspect shows its surface, what it does to traffic and its
  place in the crews' queue.
- **Road rage and trip time** (`traffic::road_rage`, `World::step_rage`): every drive is timed
  from the tick it appears, against the minutes its route should take in free flow (90 % of each
  lane's limit plus 10 s per junction). A private driver running far over (from about 1.4 to 3.4
  times the expected minutes plus five, by patience and temper from their personality) grows
  angry over the next stretch; anger is laid over the calm profile (`DriverProfile::angry`:
  shorter headway, harder acceleration, eager lane changes, ambers run, a little less skill, so a
  slightly higher crash risk) and angry cars blink a red ring. It only builds during the trip,
  goes with the car on arrival and adds to that trip's pain (and a memory). Professionals and
  takeover packs keep their heads.
- **Why is it standing there** (`traffic/why.rs`): `Traffic::stop_reason` turns the step's coarse
  `Car::wait` and `blocked_by` into a plain reason naming the vehicle responsible (queued behind,
  red light, people on a crossing, giving way, turning left against oncoming traffic, exit full,
  lane change, at the kerb, bus stop, unloading, crash, takeover), derived read-only on demand;
  `Traffic::jam_chain` follows it to the head of the queue (or round a gridlock ring). The
  inspector shows both and draws the chain; `unexplained` would be a bug. A car that cannot make
  the last lane change of a route at a carriageway's end off the map leaves in its own lane after
  a few seconds (`drop_dead_end_changes`): the highway's lanes used to funnel into one at the map
  edge and queue for minutes.
- **Parcels and zones**: parcels are cut along every street and path as soon as it is
  built, zoned or not (`zoning`, the land within 60 m of the
  corridors), at a home's lot size; land behind the rows is backland. Zoning gives
  parcels a land use: a zone polygon (Residential, Commercial, Industrial,
  Entertainment, Civic, Park) zones every parcel whose centre it holds, and the zone
  brush or marquee zones the parcels it touches (a `Gesture::ParcelZone`, keyed by
  each parcel's centre and frontage on a quarter-metre grid, found again by its old
  centre if road works reshape it). Gestures apply oldest first, so the newest wins
  (`plan::parcel_zoning`). Only parcels the use may go on take it: parks anywhere
  (backland and rough ground too), homes on a street or a footpath, everything else on
  a street, industry and civic sites not on scraps under 200 m², with their deep
  yards allowed to take the backland behind them; nothing but parks on rough ground.
  Rough ground is water or a sheer cliff: ground up to `MAX_GRADED_SLOPE` (0.7) takes any
  lot, levelled to a pad at its street and cut and filled into the ground, as long as
  the land rises no more than `MAX_LOT_RELIEF` (18 m) across it; [hillside] steeper
  ground, up to `MAX_TERRACE_SLOPE` (1.8) and `MAX_TERRACE_RELIEF` (40 m), is a hillside
  (`Parcel::hillside`, `Landscape::lot_ground`) terraced for homes, shops and clubs (the
  cliffside villa, the stair street), not for works yards or civic grounds. Parcels are
  cut within the configured square, grown on a landscape to take in every street drawn
  past it (an island off the coast) up to the map edge (`World::parcel_half`).
  [stable-parcels] Parcels are kept between rebuilds and saved with the city (as
  outlines, `zoning::ParcelCut`): road works recut only the land within `PARCEL_REACH` +
  `RECUT_REACH` of a road piece that changed (`zoning::recut_parcels`, which compares the
  road pieces, node degrees and water the last cut was made from), and every other
  parcel, lot, building, plant and pad stays exactly as it was. A lot whose parcels all
  came through unchanged keeps its id, outline and building. The ground under the
  player's buildings (`World::is_city_building`, not docks or stations) is locked: the
  parcels around it stop at its outline, it is never reshaped by the zoning or the
  works (only trimmed where a street or track is laid over it), and it is levelled last
  so a neighbour's pad never buries it. [parcel-size] Slivers along a road and the
  backland behind them are mended into one parcel, backland on the water folds into the
  lot in front, and no parcel is over `MAX_PARCEL_AREA` (2,400 m², 4,800 m² on the
  water); cuts made before saved parcels (an old save's load) keep the old rules, so
  its lots and parcels still agree.
  Every zoned parcel becomes a lot; uses with lots bigger than a home's join small
  neighbouring parcels (works yards and civic sites two or three, a shop a small
  neighbour) and industry and civic grounds fold in the backland behind them
  (`zoning::join_parcels`). Industrial strokes can carry an industry sub-zone that is
  set on implement.
- **Free placement** (`world/placement.rs`, [free-placement]): everything the Build
  window puts on a lot (plants, batteries, services and attractions, depots, metro
  entrances, the cargo hub, city parking) goes on any lot, whatever its zone, or on
  unzoned ground with road access: no zoning first. On unzoned ground a lot is made for
  it on placement, from the parcel under the pointer, or joined with its unzoned
  neighbours as civic ground would be when one parcel is too small
  (`World::placement_site`). [big-sites] On a lot too small for it (a stadium, which
  wants 2,400 m², a coal plant) it takes in as few neighbouring lots as it needs
  (`World::joined_site`): what grew on them is bought out and the ground becomes one
  lot. A city parking lot fills its plot (spaces, cost and upkeep by area; the
  multi-storey car park the same in decks), and one put next to the city's own lot of
  the same kind joins it. Only physical rules refuse: road access, a street out front
  where vehicles come and go, the lot's size, the site (river, coast, hot spot), ground
  under a station; parks are kept (but a metro entrance). The ground under a city
  building (`World::is_city_building`) is the city's own: its lot's use is Civic with a
  zone of its own outline (`take_for_city`), so the inspector and the API say "Civic"
  (`World::shown_use`), zoned growth never claims it, zone tallies leave it out and the zone tools refuse to
  paint it while the building stands. The building itself keeps its own use
  (`World::city_use`, its `land_use`): plants, batteries, depots, the cargo hub and trash
  depots work as industry, a stadium as entertainment (a night out), a city car park as
  commercial, services and metro entrances as civic, whatever ground they stand on, so
  their power draw, wages and venue role do not depend on where the player put them. Rebuilds keep it so (`build_lots_from_parcels`
  pins one Civic lot per city building); an older save's city buildings are switched
  over on load and on the first rebuild without moving anything. The Bulldoze tool (or
  `World::bulldoze_building`) takes a city building down at once, and its lot goes back to
  what the master plan has there, or is unzoned ground again (`release_city_lot`).
- **Buildings**: a vacant lot develops when demand for its land use is high. Floors
  and capacity (homes or jobs) depend on land use and a seed. Geometry is generated
  from the seed, so a save stays small.
  [pt-growth] What the inspector says matches the mesh (F8, F25): civic buildings are two to
  five storeys at any tier (the high-tier multiplier gave ten-floor "Data Exchange"s drawn as
  low monuments); the styles that draw a fixed low height (villas, the monument plaza, the
  library, the precinct) are never picked for a site of more than three floors and the
  courthouse fades past five (`adjacency::site_fit`); and "the city's tallest" for an ordinary
  building is ranked by its drawn height (`BuildingTops`, the renderer's walls and roof), not
  floors at a storey height.
- **Homes and jobs in balance**: demand counts working-age adults only (children and
  retirees neither work nor look for work). The job gap (adults the empty and coming homes
  will bring, at the town's adults per household, against permanent and coming jobs) and
  adult unemployment pull commercial and industrial land; joblessness and a coming job
  shortage hold back the residential trickle (people already waiting for a home still pull).
  With no job free and over 5% of adults out of work, households mostly stop arriving.
- **Which business opens**: a new commercial, industrial or entertainment building opens as
  what the market can carry, not a random kind. Each kind has a cover (takings over wages
  and inputs, smoothed daily, first day skipped); more of a kind are built only while its
  cover is at least 1.05 and its shelves hold under 0.75 days of output. Grocers are built to
  the town's need (two thirds of everyone's groceries); a kind new to town is tried once, in a
  building of at most 20 jobs; offices (publicly funded) take the rest. A building
  redeveloped while its business loses money reopens as what the market wants.
- **How businesses open and close today** (the whole picture, `world/develop.rs`,
  `world/industry.rs`, `world/market.rs`): every development round (a) opens a parking lot
  near the last driver who could not find a space once four or more circled today (a surface
  lot on cheap land, a car park on middle land, never on dear land); (b) lets a citizen with
  savings found a taxi company near trips that wanted a cab; (c) opens one business a
  pressure asks for (below); then (d) tries each vacant lot with a chance of its land use's
  demand x 0.06. The business on a new building comes from, in order: a district's policy
  (hotels where visitors lack beds, the trades a district favours); for industrial land the
  sub-zone the ground, the neighbours and the player's bias pick (`industry::weights`, then
  `business_weights` inside it: farms by soil, wells over oil, fishing by water, logistics by
  ports, refineries only with crude in reach; kinds cluster by `industry::affinity` and the
  procgen adjacency table), vetoed if that kind covers under 0.8 of its costs; and otherwise
  the market (`business_kinds_viable`: cover at least 1.05 with shelves under 0.75 days
  full, a first one of a kind in a building of at most 20 jobs, grocers to the town's need,
  offices always). Kinds that need their site or a pressure (`BusinessKind::needs_site`) are
  never the market's blind pick. A business pays a share of its staff's wages each night;
  five days deep in debt (under -300) it closes, its staff are laid off, and a week later the
  building is demolished; a cheap building on dear land is bought out and rebuilt by the land market, a few such buildings in a hundred a year ([r25-tall], `docs/redevelopment_pressure.md`; it was every one of them on its third day).
  [r25-dense] Land value, class and density are separate: a dense, full block of cheap homes on dear land stays cheap and gets denser in place (split flats, rooftop storeys), a rebuild keeps at least as many homes, the Stacks stand only on low-density blocks (and in the Walled Quarter and the Shantytown, where cheap blocks stack up), towers prefer towers and shun blocks full of families, rare holdouts, an air-rights district policy (`docs/density.md`).
- **Business pressure** (`nd_sim::pressure`, `world/pressure.rs`): pressures open the trades
  a city needs for reasons the market does not see. At midnight each reads a cause, smoothed
  (40% of today), into `wanted` (businesses the cause would keep busy) against `have` (open
  and being built), giving a `gap`; `strength` is the gap clamped to 0..1 (one business of
  unmet need is full). A gap of 0.75 held two days opens one business of the kind on the
  vacant lot that suits it (allowed land uses, area, distance to its anchors, the land value
  it likes); with enough of them the gap closes. A business that cannot pay its way closes as
  any other; its kind then waits ten days (`COOLDOWN_DAYS`). The pressures:
  - *tow company* (`TowYard`): cars a day towed by the company from out of town, 6 per
    company (locals take the jobs they can, so `wanted` = local companies + outside tows / 6);
    industrial or commercial land near the city's recent crashes. Reads the tow counts only.
  - *car repair shop* (`Mechanic`): wrecks a day plus one service a day per 90 cars, 9 a shop;
    one-storey garages on cheap commercial or industrial land near the crashes. Repairs pay
    90 a wreck and 30 a service, spread over the shop day by capacity; the car-owning
    households pay the bill at midnight.
  - *car dealership* (`CarDealer`): one per 250 wealthy households plus one per 25 cars bought a
    day; on commercial land near the rich. Cars bought in town go to a dealership within 4 km
    first (the old gadget-shop fallback stays), the dealer keeps 25%, and wealthy households
    within reach pay 2 a day for leases and valeting. The forecourt is drawn full of rows of
    one new model in one colour.
  - *trash company* (`TrashCompany`, `crate::trash`): buildings out of every city depot's
    reach, 150 per company; industrial land near them. A local company serves every
    uncovered building within 1.8 km (cheap homes only at a fee of 1.0 or less), from its yard
    with up to four trucks; the household fee falls with the companies in reach
    (`company_fee`: 1.2 alone, 0.92 with a rival, 0.75 with two more, never under 0.6; the
    hauler from out of town charges 1.5 and only takes the rich).
  - *bike shop* (`BikeShop`): bike owners / 900 + walks of 25 minutes or more a day / 2000 +
    bikes bought a day / 60; commercial land near the riders. Bikes are bought at a bike shop
    within 2.5 km first; repairs (one a day per 25 owners, 12 each) pay too.
  - *slaughterhouse*: livestock a day from the cattle and chicken farms, 110 each; industrial
    land within 1.5 km of the farms. *Fish gutting*: fish landed a day, 90 a shed; *fish-stick
    factory*: fillets a day, 80 a factory, plus 0.6 per gutting shed open (its fillets need a buyer); *fish market*: 0.8 per small and 1.6 per large
    fishing port; all near a fishing port. *Seafood restaurant*: 0.8 per small marina, 1.8
    per large, 0.5 per fishing port, within 900 m of one.
  - *golf driving range*: comfortable and rich adults / 650; entertainment or commercial lots
    of 2,800 m² or more near them.
  - *artists' studios* and *galleries* (the art scene, below).
  - *marina* (advice only: the player builds them): wealthy households within 900 m of the
    water / 150.
  City Data's Economy › Overview "What the city's businesses want" lists every pressure with its bar,
  `have` and `wanted`, why, and why nothing opens when it is held (cooling down, no lot, a
  player-placed kind). The inspector says why a business is where it is (its `origin`, or for
  the market's picks what picked it) and how it is doing (paying its way, struggling, days in
  debt, short-staffed, out of an input, more of them than the city needs, competitors).
- **New supply chains** (`market.rs` recipes, per job-hour; a job adds about 50 a day at base
  prices): cattle farm grain 1.0 -> livestock 2.2, chicken farm grain 0.8 -> livestock 1.8
  (both farming sub-zone, drawn by the farming menu on open land), slaughterhouse livestock
  2.0 -> meat 2.0 (farming; drawn only where two livestock farms per slaughterhouse stand within 700 m,
  and more likely the more farms; cattle and chicken farms are a small share of the farming menu,
  since what a slaughterhouse cannot take sells out of town at a loss); strip mine -> ore 2.0 (new sub-zone `IndustryKind::Mining`: only where the ground's
  rock is near the surface, on cheap land; nuisance 0.42 over 340 m, dust 0.002 a working
  hour over 90 m; ore sells out of town, taxed with oil extraction); fishing port -> fish 3.0;
  fish gutting fish 2.0 -> fillets 2.0; fish-stick factory fillets 1.5 -> meat 2.2 (fish
  sticks counted as meat); fish market fish 2.0 -> groceries 3.0 (a grocer for
  the public); seafood restaurant: diners' tabs (x1.5), 0.3 fillets a diner-hour (half the tab
  with none); artists' studios -> art 0.5; galleries buy art.
- **Waterfront** (`world/waterfront.rs`, Build > Water): small and large marinas and fishing
  ports are docks the player places at the water's edge, checked as the shipping ports and
  ferry terminals are (`Port::plan`: the nearest shore within 90 m, the yard set back on dry
  land, a pier that reaches open water, not too steep or ragged; marinas and fishing ports
  take rivers 18 m wide (26 m for the large ones) and lakes). The city pays for the quay
  (9,000 / 26,000 / 8,000 / 22,000, upkeep 40 or 90 a day); an operator business runs it on its
  takings with a float of 1,500; one that goes under is replaced by a new operator after three
  days shut (the dock stays). A marina lets its berths (10 or 22) to the wealthy households
  within 1.5 km (20 a day); a large one also takes yachts from the rich anywhere (one per 12
  rich households, 32 a day) and has a clubhouse that is a place to go out. Marinas lift the
  land around them (+0.08 over 220 m, +0.14 over 320 m for a large one) and draw seafood
  restaurants. Fishing ports land fish (their own recipe; nuisance as fishing), draw gutting
  sheds, fish-stick factories and fish markets. The boats at their quay are the fishing fleets
  (`world/fishing.rs`), built as the port's district builds (below). [r18-water] A marina's boats are
  the residents' own (below).
- **Boats look like their district** ([r46-boats], `nd_sim::livery`, `world/water/livery.rs`). One
  rule says how a district builds its vehicles: `Livery::of_look` puts its `Look` in one of nine
  families (Kowloon, Harbor, Steam, Empire, Glass, Solar, Neon, Patchwork, and Plain outside any
  district), `Livery::paint` gives the family's colors. It knows nothing of boats: streetcars are to
  ask the same rule about the district of their hub. `World::dock_livery` is a dock's look: what the
  player picked on its card ("Boats", saved as `Port::livery`), else the district within 100 m, else
  Plain. A ferry wears the look of the terminal of its line that was placed first
  (`World::ship_livery`), a fishing boat its port's. Looks only: size, seats, speed and routes are the
  kind's, and nothing in the simulation reads it. API: `dock_boats {building, look?}`; `inspect`
  gives `dock.boats` {look, district, picked}, `ships` a `look` each. How they are drawn, and who is
  aboard: `rendering_detail.md`, "Boats".
- **Private boats** (`nd_sim::boats`, `world/boats.rs`, [r18-water]). Saved in `World::boats`
  (old saves start with none and fill on the first step). One boat on every marina berth let
  (`World::marina_owners`, the households paying the berth fees; berths from
  `boats::marina_layout`, which the dock drawing shares), and at their own small docks off
  waterfront homes (`boats::home_berth`, a short jetty from `shore::plan_jetty`): every rich
  household on the water, half the comfortable, one in six of the rest (a jet ski or a small
  fishing boat), three a home at most. Kinds: runabout, sailing boat, jet ski, motor yacht (yacht
  berths only), small fishing boat, each with a size, cruising speed and range. Kept in step at
  midnight and when the marinas, restaurant piers or beaches change (`boats_key`). Every ten
  minutes a boat at its berth may set out (`boat_outing_chance`: 2 trips a boat a day at
  weekends, 0.7 on weekdays, peaking late morning, fewer in cloud, wind and cold, none in a storm,
  below 3 °C or in a gale, none after 15:30; a rest of 90 minutes between trips; at most half a
  marina's boats and 90 in town out at once). A trip has a purpose by kind (cruise, sail, fishing,
  lunch at a restaurant pier, a swim at anchor off a beach, a visit to another marina, a jet ski
  ride) and a way: out of the berth (backing out and round the pontoon's tip at a marina, bow out
  from a home dock), then by the water router to the place, or a loop over open water clear of the
  banks (tacks for a sail, weaves for a jet ski, a dog-leg at the far end); dead slow (2.2 m/s)
  over its first 70 m, then at cruising speed; a stay, and home the same way, turning back in time
  to be in by 17:40. All hash rolls, no world draws. The renderer draws every boat
  (`render::boats`) and the marina's moored ones only where no resident's boat is
  (`terrain::moored_boats`); boats are selectable like cars (`boat_select`, the inspector's boat
  card, `boats` and `inspect {boat}` in the API).
- **Emergency boats** (`world/eboats.rs`, [r18-eboats]). Police boats, fireboats and water
  ambulances are kept in `World::boats` with `Mooring::Station` (no owner). Not a new placeable:
  every police and fire station (any tier) and hospital (not a clinic) whose lot is on the water
  keeps one at its own jetty (`boats::home_berth`); one a little inland keeps it at the nearest
  working dock within 320 m (`sync_station_boats`, every ten minutes when the stations or docks
  changed). Its crew is the station's (no crew, no boat out); upkeep 220 / 140 / 160 a day. The
  dispatcher (`try_dispatch` -> `dispatch_by_water`) weighs, for every call with a ready boat of
  the kind, the quickest of up to three free units by road (`road_offer`: the siren route at 0.8 of
  the lanes' limits, or across on a car ferry: ramp, lanes, the boat over, the sailing, the drive
  on) against the boat (`boat_offer`: two minutes to cast off, out from the berth, the water router
  to the landing, dead slow over the first and last 30 m; then ashore at 3 m/s up to 150 m, beyond
  on the small unit carried aboard at 7.5 m/s); the boat goes when it is 3 minutes quicker (or no
  road unit has a way). Landings (`landings_near`): the nearest navigable shore or bank within
  450 m of the call, ferry terminals, marinas and quays (their pier tips), and jetties off lots. A
  fireboat at a fire within 45 m of the water stands off and fights it with its monitors (two
  engines' worth); further inland its crew go ashore with a pump (0.6). It also joins a waterfront
  fire burning past 0.25 that an engine has, when it can be there within 30 minutes
  (`fireboat_support`). A water ambulance's crew carry the patient back aboard, and it is admitted
  at the boat's own hospital (or the nearest with a bed). The residents' boats catch fire now and
  then (an hourly hash, 6e-5 a boat, double out on the water): the boat stops, the fire grows over
  about two hours; at its berth an engine can fight it from the quay, out on the water only a
  fireboat reaches it; burned out, the boat is lost. `Incident::via` records how help went (road,
  car ferry, boat, air, out of town); `ServiceStats::by_via_*` and `island_responses_*` count
  calls answered and response minutes on the islands. `island_cover` (hourly, not saved) is each
  island's quickest reach by kind (a station there, the car ferry, a boat); over 20 minutes raises
  the `island_emergency_cover` alert. `WorldConfig::emergency_boats` off: none of it.
- **Works barges** (`world/barges.rs`, [r22-islands]). A building site no road from the city reaches
  (an island with no bridge or ferry yet) but within 400 m of a landing (`barge_landing`: the shore,
  a jetty or a working dock near it) is not held "builders can't reach" (`builders_reach`); a load
  for it that finds no road (`dispatch_truck_held`) goes onto a works barge (`BoatKind::WorksBarge`,
  `Mooring::Works`, a deck barge with a bow ramp, its deck cargo drawn while laden) from the nearest
  working quay, terminal or marina on the city's roads with a water way there (`barge_plan`), else
  from the builder's own landing on the mainland shore (100 min to load instead of 45, hire 1,400
  instead of 650). Other loads for the site join it while it loads; it sails 06:00-19:00, unloads
  (30 min + 0.06 min a metre ashore) and the loads are `deliver`ed as a lorry's; the site's crew
  ride along; the hire goes to whoever pays for the materials (the treasury for city structures).
  Barges are gone once back. `PrivateBoats::barges` counts runs, loads and hire; the site card and
  `inspect` (`construction.barge`) say "By works barge from X: ...".
- **Real-site water** ([r30-water], `landscape/site.rs`, `landscape/shoreline.rs`). Water rules 3
  (PT31-20): a lake that a river (not a stream) runs into and that runs off the site is river water
  (`river_lakes`): a channel line down its middle from its far end to the edge, as wide as the
  water on average, side arms with channels of their own, joined ponds too; the widest river takes
  the wide water it runs through. Rules-2 saves move on by save migration 14
  (`upgrade_site_water`). Ports and docks say which rule refused (`lake_rule`, `way_out_problem`).
  The waterline lots are cut against and the shore drawn along is one: marching squares on the
  signed water distance (0.5 m up the bank), smoothed (no point moved over 2.5 m) and thinned
  (1.5 m), in 600 m blocks (`water_polygons`, `site_shore_lines`). Lots of a site city from before
  (save migration 15, `ShoreState::stair_lots`) keep judging their water frontage by the old stair
  outlines they were cut against (`mark_shore_lots`), so a load changes no lot's waterfront. Under
  rules 3 a boat in a river's water joins the water graph on that river's own line.
- **The beach is drawn, not simulated** ([r43-surf], `nd_procgen::terrain::coast`): sand up to 19 m
  wide and the surf lie outside the simulation's waterline, over its shallow water. Lots, the
  water graph, docks and boats go by the simulation's line. See `rendering_detail.md`, "The coast".
- **The shore** (`nd_sim::shore`, `world/shore.rs`, [waterfront]). *Waterfront lots*: where a
  street or path runs within 80 m (`zoning::SHORE_REACH`, from its corridor) of a river, lake or
  the sea, the land past the usual 60 m reach that runs down to the water (and borders the road's
  own reach, so never the far bank) is parcelled too, and every chunk of land on the water that
  took some in is cut into lots that run from the road the whole way to the waterline:
  frontage-wide slices (0.38 of the depth wide, 14-36 m), never rows a lot deep, never halved
  across. Every parcel and lot knows its frontage on the water and which way it lies
  (`Lot::shore`, probed 1.5 m outside each edge against the water mask). New cities have it;
  saves from before keep the parcels they were cut with (lots reshaped under buildings would be
  pulled down) and can switch it on (`waterfront_parcels`). A waterfront lot carries a land value
  premium (+0.12 over 55 m at 30 m of frontage). *Waterfront trades* open by pressure on vacant
  waterfront lots only: beach resorts (lodging: twice a hotel's beds a floor, 1.6x the night;
  wanted by visitors in town and open beaches, scaled by the beach weather), pier restaurants
  (dear places to go out; by comfortable adults and visitors), beach bars (by bather-hours) and
  boat rentals (by visitors and the wealthy near the water); a hotel opening for want of beds
  takes a waterfront lot first and is drawn as a waterfront hotel. *Public beaches*: a park
  sub-zone painted on parcels that touch the water; laid out as sand with a boardwalk down
  towards the water and towel spots (the park's benches, so the seats system crowds it); a
  landlocked one still gets its park building from the city. It joins the walk graph only
  through a street or path it fronts or a park next to it (a beach never gates into a private
  lot; a player path drawn to a gate on its edge joins it too: beaches are `GroundsKind::Beach`
  grounds, `world/grounds.rs`); a breadth-first walk from its nodes to any pavement or path node is
  its *access*, and without it nobody goes ("no access"). Each hour: contamination over the sand or 8-50 m off it
  closes it at 0.2 (reopens under 0.12) with a sign and tape; the crowd is the residents within
  1.5 km going to their nearest open beach (8% of them at a perfect hour) plus a share of the
  visitors in town, times the beach weather (`beach_weather`: nothing under 12 °C or in a
  storm, little under a sky heavy enough to rain, building to a 12-16 h peak, nearly nobody
  after dark; Arctic beaches stay empty), thinning past its capacity (16 m² a bather); rain and the
  last light send those on the sand home by one rule ([r45-crowd] "time to go", "Room for everyone"
  below). Open
  beaches lift the land (+0.16 over 240 m; less while shut or unreachable), are tourist sights
  (`AttractionKind::Beach`; visitors lay their towel on a spot of their own), draw citizens out
  to the park in the heat (`beach_pull`), and households within 700 m of one used that day gain
  a little mood at midnight. *Private jetties*: a fishing company or fish works, or a works that
  ships, on a waterfront lot builds its own small jetty (600) when it has twice that and the
  water off it is navigable (sea, lake, a river 18 m wide; `plan_jetty`); a cargo quay lands its
  imports by its own coaster at the sea price five hours on; a pier restaurant's deck and a boat
  rental's pontoon are jetties too. A fishing jetty is a trawler's berth (the fishing fleet
  model does not sail it yet). [r12-odd-lots] *Docks only for uses that use the water*
  (`shore::uses_water`: marinas, fishing ports and works, fish markets, seafood restaurants,
  pier restaurants, boat rentals, beach resorts and bars, the jetty trades; and homes, which
  keep a boat): the Harbour Pastel styles run their small timber pier out only for these, so a
  karaoke bar, shop, office or hotel on the front has none. *Shore parcels*: the shore's bigger
  cap (4,800 m²) is for a strip from the road to the water at least 1.6 times as long as it is
  wide (`zoning::shore_cap`); a squat piece on the water is capped as inland land (2,400 m²) and
  halved from the road to the water so both halves keep the shore (`cap_parcel`), and a lot
  takes backland down to the water only within the same cap (`reach_the_water`). Saves keep
  the parcels they were cut with; new cuts (a road built or changed) follow the rule.
- **Golf driving ranges**: a place to go out (`BusinessKind::is_outing`): a night out also
  finds restaurants, ranges, galleries and marina clubhouses on any land use; each charges by
  the hour at its own rate (`tab_factor`). Open 08:00-23:00, floodlit after dark.
- **The art scene**: about 4.5% of adults have an artist's calling (`artist_seed`, a hash of
  their seed, no draw from the RNG). Two artist households a day move to cheap (low tier)
  homes within 500 m of old warehouses (low-tier industrial buildings) no dearer than their
  own; up to six artists a day leave their day jobs for open studio or gallery jobs. The scene
  exists when at least four artists earn a middle income and twenty rich adults live in town;
  then studios open (one per 25 artists) on cheap commercial or industrial land near the
  warehouses, and galleries (one per 300 rich adults, at most three for every four studios)
  near the studios on middle land. A gallery holds an opening about every six days (a hash
  of the gallery and the day): at 17:00 it invites eighteen comfortable or rich adults within
  2.5 km (the rich and artists first); at 18:00 about two in three free guests go; the opening
  runs to 22:00 and draws others too (choose_place: +1.2 for guests, +0.4 for everyone).
  Visitors lift their mood; the rich buy a piece now and then (2.5x the art's base price) and,
  enjoying the evening (mood over 0.45), give 4% of what they and their household have, up to 60
  (paid from the household's purse). Donations are the
  gallery's takings and are counted; a gallery that has been given 1,500 and lost money on at
  most two of its last seven days sets `Business::wants_expand`: the hook for the land agent
  (C2) to buy the plots next door and grow it into a museum. Nothing acts on it yet.
- **Citizens**: immigrate when homes are free, take jobs when available, and move
  along roads between home, work, shops and nightlife. Each has a personality seed,
  a memory stream and a current thought.
- **Life cycle** [r23-life] (`nd_sim::life`, `world/life.rs`): a game year is
  `DAYS_PER_YEAR` = 4 game days (one a season; a game day is about 96 real minutes at 1x),
  so a newborn is a worker after 72 days, a 12-year-old after 24, and a city played to day 80
  has lived 20 years. Each citizen has a saved `born_day` (old saves and newcomers get one from
  their age, the birthday spread over the year by the seed); at midnight (`daily_life`, before
  the households' day) ages follow the calendar: at 18 a child is a grown-up: 45% (by seed, about
  the real share of 18-21s in tertiary education) study on until 22 on part-time pay
  (`Citizen::studies_until`; not job seekers, `can_work` false), the rest go on gig money and
  look for work through the job search (18-24s may enrol at the university); at 67 a worker
  leaves the job for the pension. Real rates by age, per year, divided by the game year:
  deaths from a rich country's life table; births from age-specific fertility (about 1.6 per
  woman over a life) of the younger partner of a couple at home (two adults 18-55 within 15
  years who are not parent and child or siblings; nobody on their own, no students), damped
  once two or three children are at home, none past 6 members. Parent links are real
  (`Citizen::parents`, saved): a baby gets both parents, a child under 18 living with
  grown-ups 16-55 years older gets them as parents (on arrival's first midnight and on load);
  adults are never linked by age. Grown children 18-34 with a job living with a parent of
  record move out (so a couple never splits as "moving out") into the cheapest
  home they can afford near work (the immigrants' `choose_home_near`, up to 40 a night, with a
  send-off of 10% of the family purse); singles 20-45 pair up (6% a year, within 8 years of
  age, up to 20 couples a night) and the one with the thinner purse moves in with the other,
  freeing a home. Illness can kill: a medical call nobody answers ends `Outcome::Died` with
  chance `0.05 + 3 x` the yearly mortality (5% at 30, 11% at 70, 40% at 85), help more than half
  an hour after the call with a smaller one rising over the next hour. A death frees home and
  job, the pocket money goes to the household, the family mourns (mood), and children left
  with no grown-up go to family out of town; a patient who dies on admission takes no bed and
  gets no bill. Owners, founders and billionaires (and their households) are exempt from old
  age and illness alike: succession of property is not modelled. The rolls are hashes of the
  person or household and the day, and life never draws the world's dice: a move-out's home
  search runs on dice seeded from the mover and the day, a newborn's seed is a hash of the
  household and the day (not `fresh_seed`). Life still changes who lives where, so a city's
  later course differs with it on. A birth emits `SimEvent::CitizenArrived` like a newcomer. Tallies in `Society::life`
  (`status.life`), `World::age_pyramid`; probe `examples/life_probe.rs` (`ND_LIFE=0` for the
  before). `WorldConfig::life` off restores the old ageless city.
- **Looks** (`nd_sim::looks`): each citizen has a saved `Appearance`: skin tone,
  natural hair colour and texture (the `Genes`), hair style (short, long, bun, buzz,
  bald, afro; neon-dyed mohawks for young hedonists), greying age, height, build, two
  favourite colours (eight neon, fourteen everyday) and an outfit by age and class
  (tee, hoodie, work jacket, suit, dress, long coat). `family_looks` gives a
  household's children a mix of their parents' genes, a grandparent the first
  parent's; couples and housemates are unrelated. All drawn from the seeds, never the
  world's dice; saves without looks get them on load. Rendered by
  `nd_procgen::people` through one lit material and a bounded figure cache
  (`render/people.rs`, 1,024 meshes; the people nearest the camera claim figures
  first, distant overflow borrows one of the same silhouette). [r45-people] The
  bodies come from public-domain body data in three levels of detail
  (rendering_detail.md, "People").
- **Land value**: a 32 m grid summing road access, parks, civic and commercial
  amenities, industrial and nightlife nuisances, traffic noise, vacant lots and the
  tier of neighbouring homes, blurred once. Recomputed every two sim hours.
  [pt-growth] *The scale*: the terms used to sum to 3 or 4 in most of a city (every park
  parcel, every high-tier home, every 24 m of road added its full splat) and were clamped, so
  most land read 1.0. Now like adds to like with diminishing returns: each kind of term is a
  channel (`land_value::Channel`: roads, parks, homes, civic, commerce, services, transit,
  shore, landmarks, blight, nuisance) that saturates at its cap (`cap x tanh(sum / scale)`;
  roads 0.25, homes 0.15, parks 0.3, civic 0.2, commerce 0.3, services 0.25 on gentle slopes,
  as they come in many splats over a block; transit 0.3, shore 0.3 and landmarks 0.25 at slope
  one, so a single station, marina or monument counts in full; crime, camps and bins 0.1, plants
  and works 0.45 taken off), on a base of 0.32, and the raw sum (`LandValue::raw`, kept for `for_use`) is compressed to the value:
  itself up to 0.45, then `0.45 + 0.55 x (1 - exp(-(raw - 0.45) / 0.8))`, so 0.66 (high tier)
  takes a raw score of about 0.76, 0.8 about 1.26 and 0.95 about 2.9; 1.0 is never reached.
  Measured: Harvey's 6,200-person Cinder Ridge went from 71% of built lots at 0.95+ (median
  0.96) to none (median 0.72, top 0.83); the Perfect AI City at 13k from 75% to none (median
  about 0.7, top 0.9); the poorer, industrial demo district reads 0.35-0.45 at the median and
  0.68 at the top.
  *The lie of the land* (`World::splat_setting`): ground 30 m above the median lot is worth up
  to +0.08, the low ground down to -0.03, so hillsides start dearer than the flats before
  anything is built (the waterfront has its premium in `splat_shore`). Thresholds read on the
  new scale: tiers 0.38 / 0.66 as before, crime's neighbourhood factor from 0.6 down (full at
  0.2), downtown cafes and bookshops from 0.66, rooftop drone pads from 0.74 (kept to 0.68),
  towers from 0.6, McMansions from 0.45; the tiers move to where the old thresholds fall on
  the compressed scale: middle from 0.38, high from 0.58 (`Tier::MID_FROM`, `HIGH_FROM`; was
  0.66 on the plain sum). An older save's grid is recomputed on load. Power plants
  and industry are *nuisances*, kept in a second grid so land uses feel them differently
  (`LandValue::for_use`, read through `World::lot_value` for tiers and rents): homes feel
  125% of a nuisance, shops 85%, nightlife 70%, industry 30%. Every plant costs its
  neighbours something: coal 0.40 over 360 m, nuclear 0.18 over 260 m (fear, not fact),
  geothermal 0.09 over 180 m, hydro 0.05, wind and tidal 0.045 over 120-130 m, solar 0.03
  over 90 m. Industry by sub-zone: refinery 0.40/300 m, oil 0.32/260 m, manufacturing
  0.30/220 m, logistics 0.18, fishing 0.14, farming 0.08, clean tech 0.05. Working industry
  also lifts run-down land (up to +0.1, fading to nothing at 0.35): jobs bring activity.
  Contaminated ground costs everyone up to 0.6.
  **Walking access** (the player's rule: a long way to any park or night out makes a
  neighbourhood cheaper): with the strips, two multi-source Dijkstras over the walk network
  (from every node in or fronting a park, and an open entertainment lot) give each cell the
  minutes on foot to the nearest of each (`LandValue::park_min` / `nightlife_min`; a cell
  with no walk node within 48 m has none). Homes get +0.03 for a park within 4 minutes,
  nothing at 10, -0.06 from 20 or out of reach; nightlife +0.02 / 5, 0 / 12, -0.04 / 25
  (`land_value::access_value`). It is in the grid, and `for_use` takes it back out for every
  use but homes. The hover card, `terrain_at` and a lot's `inspect` show it ("parks 4 min
  walk · nightlife 12 min").
- **Tiers and rent**: buildings are low, middle or high tier. New construction takes
  the tier the land value supports (pulled down when people are waiting for something
  affordable). Full buildings on rising land upgrade; buildings on falling land decay.
  Cheap buildings wear out faster. Rent is tier base × land value × condition.
- **Who keeps a building up** (`world/upkeep.rs`) [r45-homes]: every building wears (2% a day
  cheap, 0.8% middle, 0.2% rich). *Homes* are kept up out of their rents, of which an owner
  spends 30% on upkeep: that holds them at a level (`World::kept_at`) of 20% + 35% x (homes
  let / homes) x (rent against the class's ordinary one) for a cheap building, 35% + 40% x ... for
  a middle one, 50% + 40% x ... for a rich one, give or take a fifth by the landlord (the same
  one does the same everywhere), and up to a quarter more with a heritage grant. A home over
  that level wears down to it, one under it is mended 3% a day. So a full cheap block is
  shabby (40 to 60%), a rich one like new, and only a block that is mostly or wholly empty,
  or that a fire has gutted, is derelict. A house its household owns is kept up without rent, and
  the blocks of a housing estate are kept alike, out of the rents of all of them.
  Until this nothing ever repaired a home: every cheap block was derelict within 35 to 50 days,
  full or not, and each derelict building took 0.12 off the land within 100 m with no limit, so
  whole quarters sank to land worth nothing and stayed there. The pull of wrecks now saturates
  like every other influence (`land_value::Channel::Wrecks`, at most 0.2). Measured on saved
  cities without and with it: derelict homes in island_d108 after 30 days 221 and 16 (205 and 1
  lived in), in big82 111 and 28 (93 and 9), in dc2_d68 after 19 days 417 and 111 (383 and 79),
  where land worth nothing went from 30% to 4% and businesses open in a ruin from 108 to 2.
  The populations stayed within 2%.
  *Businesses*: [r12-hunger] a building run down past use (condition under 0.3) takes no
  customers, so a business that is still open and staffed ([r45-homes] every one: works and
  offices too, not only those with customers) repairs its
  building when it falls under 0.35 (back to 0.8, 20 a job, paid from its money, or on
  credit against what its shelves are worth at half the base price); a tenant repairs the
  building its unit is in (a unit stands as its host does). With nothing to pay with it runs
  down as before. (Harvey's day-80 city had 92 of its 203 grocers open in derelict
  buildings, nearly all units under run-down flats, full shelves and no customers.)
- **Class and migration**: a job pays a wage set by its building's land use and tier,
  times a personal skill factor. Income puts a citizen in a class. Newcomers take the
  best home they can afford (rent at most half their income) and are turned away if
  there is none. Three days of rent stress sends people looking for somewhere cheaper,
  or out of town once their savings are gone; the comfortable move up a tier.
- **Job-side growth** [r18-jobs] (`world/job_growth.rs`): the commute counts. The job search
  scores a job by staffing (the food chain first) plus 0.35 a km from home, so the nearer
  of the jobs going are taken first; newcomers take a home among the nearest sixth of the
  best tier they can afford to their job. Once a day up to a fortieth of the workforce
  who live 0.8 km+ from work take a free job at half the distance or less paying 90%+ of
  the wage; a household whose earners are 1 km+ from work moves to a free home it can
  afford (a tier no worse) at half the distance (12% a day, settled 7 days). Locals
  first: newcomers take only the free jobs left over after the town's jobless (the rest
  arrive on gig money), and a mega-block's tenants hire only its residents while any of
  them work outside (100 swap in a day). The commute rules and locals-first apply in a town of
  1,000+ people (`WorldConfig::commute_min_pop`; in a hamlet everything is near). Busy firms grow in place: a shop or works with
  every post filled, open 5+ days and paying (its last three days took 5% more than it
  spent) while the town has jobless or wants more of its use (or it takes 30% more) adds
  a floor (works to 5 floors, shops to what the street allows or 3) over 2 days while it trades,
  paid from its money, then waits 6 days (`Building::extension`); a shop that would buy
  next door to grow (closing to rebuild) adds a floor first; a developer does not buy out a firm
  in its cooldown.
- **Resources and businesses**: fourteen resources (produce, grain, flour, baked goods,
  meat, dairy, groceries, parts, electronics, goods; crude, fuel, plastics, fish). Every non-residential building
  hosts a business with a recipe: farms, protein vats, dairies, mills, fabs and
  assembly plants on industrial lots; grocers, bakeries, gadget shops and offices on
  commercial; venues on entertainment. Output per hour scales with filled jobs.
  Businesses hold stock and cash; prices rise when stock is scarce and fall when it
  piles up.
- **Industry sub-zones** (`nd_sim::industry`, `nd_sim::ground`, `world/industry.rs`):
  industrial land splits into farming (vertical farms, grain farms, protein vats, dairies,
  mills), oil extraction (oil wells: crude), refinery (crude to fuel and plastics),
  manufacturing (parts fabs), logistics (container yards; truck and bus lots), fishing
  (fisheries landing fish; fish plants turning fish into food counted as meat) and clean tech
  (assembly plants). A new industrial lot picks its kind by weight: farming by soil fertility
  and clean ground, oil only over a deposit and then strongly, fishing only by the water,
  logistics by shipping ports, freight yards, the highway and bus depots, clean tech by
  dear land, heavy kinds by cheap land; then neighbours: the same kind clusters, farms and
  fishing keep away from oil and refineries, refineries follow the wells. The player's bias
  (`World::set_industry_bias(IndustryArea::Lot | Polygon, Option<IndustryKind>)`) forces a kind
  over an area (or with `None` hands it back to the ground); standing industry of another kind
  retools on the spot. The ground is read from the landscape seed: fertility (river banks,
  plains), oil patches (about a tenth of the land), rock (noise and slope), sand (sea shore)
  and water proximity. Contamination is a saved 32 m raster (0..1): per working hour at full
  staff oil wells pour 0.01 within 60 m, refineries 0.004 within 80 m, chemical works 0.008
  within 140 m, strip mines 0.004 within 120 m, smelters 0.006 within 130 m, factory farms
  0.004 within 110 m, coal plants 0.003 within 120 m; each day an eighth of every cell seeps
  into its neighbours and 1% fades (half-life about ten weeks), parks take another 3% a day
  off the ground under them, and the player can pay to dig it out (`remediate`, 450 per cell
  of full contamination, at most 300 m round). It also drifts (`Contamination::drift`, daily,
  only cells over 0.01): up to 5% of a cell a day blows one cell downwind (the wind's strength
  times the direction the smoke drifts, `weather::wind_dir`), and 15 to 30% of a cell in or on
  the bank of a river or stream (by its current) is carried one cell downstream; nothing is
  made, what leaves the map is gone. In the game the Bulldoze tool's "Clean up ground" mode
  (a radius of 20 to 300 m) shows the circle, the stained cells, the cost and the days by the
  pointer, green or red like the Build hover (`World::cleanup_quote`: refused on clean ground,
  where a crew is already at work, or when the treasury is short); a click pays up front and
  sends a crew (`World::start_cleanup`, saved in `World::cleanups`) that digs from the middle
  outwards over 2 to 6 days (1 + amount/20 + radius/150, rounded up), clearing everything
  inside the radius it has reached each hour, what seeped back in too. The site shows a
  taped fence (open where a street runs through), fresh earth to the dig front, spoil heaps, workers in hi-vis and swinging
  excavators (`nd_procgen::excavator`, `render/cleanup.rs`; heaps and machines only on open ground: on land, off the
  streets, on no lot with something built on it, `machine_select::DigGround`; the crew also in
  a park). The remote API's `cleanup` (with `quote`) does the same;
  `remediate` still cleans at once. Grain farms yield 0.6 + 0.8 x fertility and lose
  up to 90% on fouled ground (pasture farms and dairies 70%, vertical farms, chicken farms and
  fisheries 50%); container yards and truck lots burn fuel and earn handling fees (2 per filled
  job hour, more near a port or yard), truck lots a bay fee per parked lorry.
- **Dirty industry** (`industry::IndustryKind::dirtiness`, `world/dirt.rs`): strip mining
  (0.75), oil extraction (0.55), refineries (0.8; a chemical works with mercury cells 1.0),
  smelting (0.9: smelters turn 1.5 ore and 0.1 fuel into 1 metal, base 75, shipped out as soon as 8 hours of it stand in the yard) and factory
  farming (0.6: feedlots turn 2 grain into 12 livestock; still food) are dirty (coal
  plants keep their own pollution and nuisance figures and are not on this table). A dirty plant is felt out to 150 + 250 x dirtiness
  metres (about 290..400 m); what a neighbour suffers is level x sensitivity x (1 - d/reach)^1.5
  per plant, combined as 1 - prod(1 - hit), capped at 0.9 (its *exposure*). Level is the
  dirtiness times 0.6 + 0.4 x staffing (0.35 when shut). The compatibility table
  (`industry::sensitivity`): farming 1.0 (0.6 against a feedlot), fishing 0.9, clean tech 0.8,
  factory farming 0.3, manufacturing 0.25, logistics 0.1, the dirty kinds 0; homes 1.0, shops
  0.7, nightlife and civic 0.6, parks 0.5. Exposure takes up to 0.3 off a lot's value (so rent
  and tier), up to half a farm's or fishery's output, and up to 85% of the chance homes, shops
  or nightlife are built on a lot; new industry squares its weights by (1 - exposure), so a farm
  by a smelter is rare and a fab or a yard is not. Residents of exposed or poisoned homes (over
  0.12) lose up to 0.04 mood a day and some complain (Noise & pollution). Smelters only come
  with a working strip mine within 1500 m, two to a mine at most. Loaded lorries wear the road by their load:
  ore and metal 2.5, crude 2, livestock 1.6 times an ordinary lorry (`road_wear::vehicle_load`).
  The looks: sooty stained yards, slag and ore heaps, a manure lagoon, a poisoned settling pond,
  smoke, fumes and dust from their vents, and the contamination stains the ground in the city
  (sickly yellow-green to dead brown; [r14-photofix] only a trace of it over streets and their
  pavements, which traffic keeps grey) and has its own map layer.
- **Truck and bus lots**: a logistics building with one bay per 90 m² (4..40). A lorry that
  has delivered parks at the nearest lot with room within 700 m, else drives back to the
  business that sent it, else to the nearest lot with room at any distance, else out of town by
  the edge: no lorry ever vanishes. A seller within 800 m of a lot with a lorry parked sends its
  next load out in the longest-parked one; at 22:00 lorries parked 18 hours or more drive home to
  their business. Refineries are only developed with working oil wells within 1200 m or a
  shipping port to land crude. A bus depot with no room left dispatches into
  the lots within 450 m (a quarter of their bays). Lots develop near depots, ports and yards.
- **Container stock and storage yards** [r11-box-stock] (`world/box_stock.rs`): a depot's room
  is its ground's say (`box_capacity`: the port 60, a cargo hub area/45, a freight yard 24 +
  area/120, a container yard area/16) but never more than its drawn stacks hold
  (`Containers::layout_room`, from `stack_room`: one box per forty-foot place, two tiers over the
  drawn stacks counted), so every box a depot holds is drawn. [r16-tidy] The sim takes that room from
  the yard's own layout at the containers' hourly round (`World::refresh_yard_rooms`, laid out again
  when the depot's lot or look changes), through the layout function `nd_procgen::install_sim_hooks`
  hands it at start-up (the styles live in nd_procgen); the renderer no longer writes it. Without the
  hook (the sim crate's own tests and probes) the saved room stands, else the ground's. Each hour
  a terminal (port, freight yard, cargo hub) over 75% of its room trucks its lines' empties (not
  those on a freighter's list, the ones going out last) to the nearest container yard with
  storage room within 6 km (85% of the yard's room), two lorries an hour through the bays; the
  line pays the yard 9 a box a day (`StorageBook`). The terminal calls its boxes back under 40%
  of its room; after 12 days a kept box goes home (back to its terminal to ship out if it has
  room, else out of town by road). Over its room with no yard to take the rest, the backlog is
  cleared by hired lorries loaded at the back gate (up to 24 an hour per terminal, 110 on the road
  at once shared by how far over each terminal is, outside the trade's lorry cap), to a yard or out
  of town; a lorry bringing an empty back to a terminal over its fill takes it to a yard with room
  instead (`empty_to_storage_instead`); full boxes nobody fetched for
  6 hours at a terminal over its room are unpacked there (their goods go on as loose freight, as
  after two days before); a port over its room sends up to 32 empties home on each freighter (18
  otherwise), and a yard or hub sends its going-out boxes only to a terminal under its fill, else
  by road. The boxes no yard could keep (`overflow_yday`) make the *container storage* pressure
  (`PressureKind::ContainerStorage`, opening `ContainerYard`s): one yard per 40 a day, on
  industrial land within 6 km of a terminal, else a shut container yard reopened, a shut-down
  industrial business turned into one, or one losing money (not another box trade, not the only
  one of its kind, at most three floors, 600 m2 of ground); container yards stay the logistics
  industry's trade (`PressureKind::of_business` skips this pressure: a yard going broke does not
  cool it down, and a sub-zone bias still retools yards). Every box leaving town is counted
  once, by why, as it goes (`sent_out_total`, `sold_out_of_town_total`, `exported_total`,
  `scrapped_total`, `sold_for_scrap_total`; `cleared_by_road_total` of them the overflow).
- **Market**: a buyer whose stock plus inbound deliveries drops below half its target
  asks for the cheapest supplier, delivered price including haulage distance, strikes
  the deal, and a truck carries it. With no local seller it imports at a markup from a
  truck entering at the city edge; surplus raw outputs export at a discount. Trucks on
  the road are capped; beyond the cap deliveries are instant.
- **Hunger**: citizens lose satiety every hour and eat from their pantry at home.
  When the pantry is empty they shop for groceries (a quarter of the time, or
  always with no grocer selling, a meal at a place cooking them instead
  [r12-hunger]); at lunch they may buy baked goods; the comfortable buy goods
  for mood. Days without food cost mood and eventually drive people out of town.
- **Hunger as demand** [r12-hunger] (`world/food_need.rs`): each midnight (and on
  loading a save that has no reading yet, `food_need_after_load` [r14-photofix]) the
  hungry (gone to bed hungry, or hungry a day or more) are counted where they
  live on a 400 m grid, smoothed over days (`World::food_need`). A cell's pull is
  its hungry plus half its neighbours' over 30 (none under 4). While 3% or more
  of the town is hungry a grocer is worth opening whatever the head count says
  (its kind covering 60% of its costs), and so is another place cooking meals of
  a kind already open. A vacant commercial lot under pull goes up as readily as
  it is pulled (0.08 a round at full pull, against the land-use demand's 0.06)
  and, from a pull of 0.25, opens as a grocer (60%, by the lot's hash) or a
  place cooking meals (diner, noodle bar, street food, pizza, fast food, food
  hall; only these under the nightlife sub-zone). A built-up town has no vacant
  lots, so each day up to two shut shopfronts, else gadget shops, bookshops or
  bike shops losing money (not the only one of their kind), where people are
  hungry become grocers (news: "A struggling gadget shop became ..."), and empty
  shopfronts there are let sooner (hunger counts as shop demand) and to the
  menu's kinds that feed people. A grocer with bare shelves where people are
  hungry buys groceries in at wholesale (before, only when the whole town's
  stock was low, which it never was while the stock stood in a few full shops
  across town).
  [r18-hunger] Shops let as units under flats and offices (tenants) are retooled
  too (nine grocers in ten in Harvey's city are tenants, and only 2 food
  businesses had opened for hunger by day 81), up to 2 a day plus one per 1,000
  hungry (at most 8, `food_retools_today`).
- **Food first on the grid** [r18-hunger] (`World::dispatch_power`): in a power
  shortfall the food chain (farms, mills, dairies, slaughterhouses, fish plants;
  not the drinks makers) and every food seller (grocers, bakeries, cafés,
  kitchens) are powered first, then by tier as before. Grocers are mostly shops
  under cheap flats, so the evening shortfall took up to three quarters of what
  they could make while thousands were hungry.
- **Side inputs** [r18-hunger] (`BusinessKind::side_input`, `Business::produce`):
  drinks at a grocer or a kitchen are a side line: short of them, production
  goes on (taking what drinks there are). A bar's drinks are its trade and still
  hold it up.
- **Hunger map layer** [r18-hunger] (`render/hunger_layer.rs`,
  `World::hunger_map`): homes outlined by the share of their residents hungry
  (satiety under 0.3), a second magenta ring where someone has gone to bed
  hungry two nights running (they leave at four); food sellers ringed cyan
  (stocked), orange (sold out) or grey (shut); the key lists the town's hungry
  and starving, the sellers sold out and the hungriest districts with their
  grocers' jobs per 100 residents.
- **Food trucks and street vendors** [r14-foodtrucks] (`food_trucks.rs`,
  `world/food_trucks.rs`; the types in the catalogue's `FOOD_TRUCKS`): households
  run ice-cream vans, taco, noodle and kebab trucks and coffee, hot-dog and fruit
  carts. Each morning a truck plans one or two stints from the town's crowds
  (`crowd_spots`: parks and beaches by visitor-hours, today's stadium games, gigs
  and raves, late-bar streets, office districts at lunch) scored by its liking for
  the crowd, the weather (ice cream only warm and dry; coffee lifts in the cold),
  the drive and the trucks already going there; buys its ingredients from the
  town's businesses (else wholesale); is driven out in the traffic by a grown-up
  of the household, parks in a free legal kerb slot (held for it) or a trading
  pitch on a shopping street, opens its hatch and awning, and sells: people near
  by, strollers and people set on a meal out walk up, queue and buy (the meal
  feeds them and the takings go to the household). It moves on or drives home at
  the end of the stint. Lease and permit at midnight; a week of losses sells it;
  new trucks start at night where crowds outnumber them (one per 1,400 people).
  Drawn at the kerb with the awning, bulbs, an A-board and stools when open.
- **Inbound audit** [r12-hunger] (`world/inbound_audit.rs`): every 6 hours
  (03:00, 09:00, ...) the loads on their way to buyers (queued and moving
  lorries, rail orders, trains and yard aprons, ships ordered and at sea, island
  ferries, cargo hubs' stages, airports, private quays, container lorries'
  jobs) are summed by buyer and resource; what a business has booked as inbound
  beyond them, at this audit and the last, is written off (the smaller of the
  two), so it orders again. A cargo hub's rail or sea load expected 48 hours
  comes by road from the map edge to its buyer instead. (Harvey's day-80 city:
  129 of 203 grocers had 5,100 units booked that no load held and never
  reordered; the hubs expected 470 loads with 40 on their way.)
- **Business accounting**: [r15-money] businesses pay their staff's whole wage (and hold back the
  standard tax for the treasury) at midnight; see "Money across the town edge".
  Deep in debt for five days means closure: workers laid off, the building goes
  derelict, and after a week it is demolished so the lot can be reused. Offices
  and civic buildings are publicly funded.
- **Cars** (`world/cars/`, `vehicle::Vehicles`): every private car is a record with a place:
  parked (the owner's home spaces, a building's garage, a parking business, a kerb slot, or squeezed
  onto the street when nothing was free) or on the road. A car comes into the city only with a
  household driving in (along the highway or a road off the map edge, from its far end out of sight),
  or when bought (at a dealer, the nearest goods or gadget shop, and delivered home by its driver; or
  out of town, driven in from the edge); it leaves only when sold (driven to the dealer), scrapped, or
  driven out of town by an emigrating owner. A trip by car starts at the car: the driver walks to it
  (within 320 m) and it pulls out of its kerb slot into a gap. At the far end it uses the
  destination's own spaces; else the driver weighs the nearest free kerb slots and parking lots by
  the drive there (by the route it would really take), the walk back and the fee; with nothing in
  sight it circles the streets around (counted as circling, the signal development opens lots on),
  and after four tries parks anywhere on the street. The hunt is also timed: after 20 minutes the driver looks further and at
  banned kerbs, after an hour it stops looking and leaves the car where it can (a banned kerb
  nearby, a free one within 700 m, else squeezed in at a free corner of a street within 60 m; on a
  roundabout, slip road or highway with no corner near it drives on), and a worn-out hunter
  standing two minutes in a queue does so on the spot instead of waiting to reach its street. Kerbs: one slot per 6.5 m on both sides of
  streets, none within 12 m of a junction, none on highways, bridges, avenues (clearways) or streets
  fronted by shops and nightlife (loading). [r11-parking] No parking of any kind (legal, banned or
  squeezed) on a roundabout's ring, a slip road, a highway, a tunnel or a bridge, and no slot whose
  car would stand in the carriageway of another way meeting the street (corners, sharp forks).
  A car with no slot of its own takes a *squeeze place* (`SQUEEZE_SLOT`): one at each corner zone
  of a street (8.75 m from its end) or every 6.5 m along one too short for slots, clear of the
  junction, one car to a place in the kerb index; a car taken off the road elsewhere (roads
  rebuilt, a clamp, an old save) goes to the nearest free one within 60/250/1000 m. Every parked
  car stands on its kerb line outside the lanes, so moving traffic never passes through one; on
  load, cars an older save left in a lane, on a ring or ramp, or stacked on each other move to the
  nearest legal kerb (else a squeeze place). A car keeps its space until it drives off, so a lot's
  occupancy is the cars standing in it, overnight too. Cars parked at a building that goes are moved
  to the street. Lorries return to their business or a truck lot (`world/industry`); delivery vans
  to their shop.
- **How people travel** (`World::mode_options`, `choose_mode`): per trip each citizen weighs walking,
  their bike, the bus, the train and their car (when parked nearby) in minute-equivalents: time
  (weighed by ambition), money (fares, fuel, the expected fee; weighed by income), comfort (long
  walks tire, more so for children and the old; cycling worries the cautious; the unsociable mind
  the crowd; a car is a comfortable seat, most of all to hedonists) and remembered pain, with a
  little daily whim. Pain (`Commute`, bad half-hours per trip, fading daily) comes from long walks
  and rides, slow transit and hours-long waits, jams, the hunt for a space, fees and the walk back
  from the car. Habits follow once a day: long walks buy a bike at a shop, parking misery or endless
  jams sell the car when there is another way, transit that keeps failing (or walks and rides too
  long) buys one if the household can afford it; memories record each. The report counts trips by
  mode per day.
- **Places, taste and habits** (`nd_sim::places`, `world/places.rs`): every venue, door shop and
  park has a character (`PlaceCharacter`): its vibe (dive bar, club, karaoke, lounge, arcade,
  cabaret, night market from the name and tier; café-bakery, grocer, gadget boutique, park), polish
  (tier and condition), price (tier), noise (vibe, louder when packed), crowd and the crowd's class,
  safety (crime heat around it) and cleanliness (its bin overflowing). Each citizen has a taste
  (`Taste`) from personality, age, class and budget: the rich and old want polish, safety and
  quiet and shun cheap places; young hedonists like loud, packed and cheap; the cautious avoid hot
  spots; curiosity sets how often they try somewhere new. Every visit is rated on arrival: the fit
  of character to taste, events (a fight, rude staff, overpriced, too crowded, great music, great
  food, meeting a friend, coming with family or coworkers) and luck. A `PlaceBook` per citizen keeps
  twelve places (visits, last visit, average, best and worst, regular, never-again; the least valued
  is forgotten) and eight acquaintances met at their haunts. A great first night is written down
  ("Found The Velvet Den..."), three good visits make a regular, a terrible night at a place that
  is not a habit means never again. Choice (`choose_place`, `choose_shop`): known places by
  experience, regular bonus, friends who are regulars there and distance; unknown ones by first
  impression (fit) and word of mouth (`Reputation::pull`: rating, sworn-off customers); a softmax
  over the pool, with curiosity deciding between known and new; `Intent::Explore` (rule mind:
  "looking for a drink") looks at unknown places near by. Groceries: the habitual shop unless
  another is far cheaper. A sociable citizen may bring a free household member or coworker along (5% + 20% x sociability per outing); a regular spot adds 6% to the evening's pull.
  Regulars stand an extra round (20% on the tab; drinks cost 0.9/1.0/1.4x by tier). All draws are
  seeded by citizen and tick, so replays repeat.
- **Parking rules, towing and city lots** (`crate::enforcement`, `world/enforcement.rs`): every
  street car stands in a kerb slot of its own (a driver who finds nothing legal takes a free slot on
  a street where parking is banned, or keeps circling; never on top of another car). Kerb parking is
  limited to 2 hours on every street (`Vehicles::kerb_rules` overrides per street); residents within
  150 m of home hold a permit. A parking enforcement office (Services, three tiers) sends officers,
  two a car, round the streets within its reach from 07:00 to 21:00: a car over its limit gets a 35
  ticket (household to treasury, ledger "parking fines"); an hour later, or at once if parked where
  parking is banned, the tow truck is called. *Clamps* (`[clamp]`): a car still over its limit when
  the grace runs out is clamped instead (`ParkSpot::booted`, the orange clamp) with a 90 clamp fine
  (`CLAMP_FINE`) and the tow booked for six hours later (`CLAMP_LIMIT`, `TowReason::Unpaid`); the owner
  pays it by phone when awake and able (35% an hour by a hash, 07:00-23:00, the household's money),
  the clamp comes off and the tow is cancelled; unpaid (or broke) the truck comes when the time runs
  out and the fine is owed at the pound on top of the tow fee. The inspector shows the time left;
  `report`'s parking block counts clamps, fines paid and cars towed unpaid. A car parked where
  parking is banned is still towed at once. A company in town sends a truck only when one is free; the company from out of town has four on the city's roads at most, the other jobs wait their turn (uncapped, a city short of parking had 170 tow trucks in its jam). Tow companies are businesses on industrial land
  (logistics); the nearest with a truck free sends one, which hooks the car where it stands and
  carries it to its pound (drawn on the truck as wrecks are). *Tow trucks at work* (`world/tow_moves.rs`):
  a car on a one-way street whose legal way in is a long loop (150 m+ longer than coming in from the
  far end, and at most 160 m up the street) is reached from the far junction: the truck leaves the
  lanes there and creeps up the kerb side against the traffic at 3 m/s with its ambers flashing
  (`StuntKind::Manoeuvre`), stops nose to nose with the car, hooks it and turns round in the street
  to leave the right way. A truck that has hooked its car (or a wreck) facing away from its pound or
  yard turns round in the road (a slow arc onto the other lane) when that is 120 m+ shorter than
  driving on. Traffic meeting a truck on such a move slows and eases round it, or waits where there
  is no room (the scene zones, `traffic/scene.rs`); `enforcement` counts `contraflow_total` and
  `u_turns_total`. With none in town a company from out
  of town comes in from the edge 45 minutes later and charges 180 instead of 80. The owner pays the
  fee plus 15 a day and goes to fetch the car (a pound out of town delivers it), or after three days
  it is auctioned and driven away. Crash wrecks go to the same companies. The player places parking
  lots the city runs (Buildings, Transit): small (12 spaces), large (30) or a multi-storey car park
  (120), on any lot with a street; the fee (default 2-3, `parking_price`) goes to the treasury
  (ledger "city parking fees"), attendants and upkeep are the city's.
- **Tow this car** (`World::order_tow`, `order_tow_car`; inspector button, API `tow_car`): the
  player can have any resident's car clamped. A car on the road pulls over into a free kerb slot
  within 60 m (else the street's edge where it is), off the lanes so traffic passes; its driver and
  passengers get out and walk on. An orange clamp (`ParkSpot::booted`) is drawn on the street-side
  front wheel and the car cannot be driven, sold or taken out of town; a tow job (`TowReason::Ordered`)
  goes to the nearest tow company, or one from out of town. The owner's mood drops, they remember it
  and complain about parking, and they pay the fee at the pound as for any tow. Garaged, hooked and
  impounded cars cannot be clamped; through traffic, lorries, buses, cabs and service vehicles neither.
- **Passengers** (`crate::rides`, `world/rides.rs`): a car carries up to four passengers (a
  motorcycle or scooter one). A passenger (`Activity::Passenger`) walks beside the driver to the car,
  rides in it out of sight at its position (listed in `Car::occupants`), and when the driver parks
  gets out there and walks on to their own destination; if the drive falls through they go their own
  way. Rides come from a household member or coworker brought along on an outing or a date, from
  coworkers who live at the driver's door and are due on shift (to work) or whose shift is over and
  who live near the driver (home), family out at the same place going home, a parent at home with the
  car driving a child to school (on the way to work, or now and then from home and back: the car stops
  at the school, the child gets out, it drives on), and the mode choice: a seat in the car of family
  or a coworker setting off by car from the same spot to within 300 m of where the trip goes is a
  free, comfortable option (`ModePlan::Lift`).
- **Parking businesses**: [parking-market] when drivers circle where the lots are full, a resident
  opens another (`world/parking.rs::maybe_open_parking`): the trigger is four drivers circling today
  (three while the town's parking businesses cover their costs 1.3x, ten while they lose money); the
  spot is the concerns' Parking hotspot of the last three days, then where the last driver gave up;
  nothing opens while the lots within 220 m were under 85% full at their busiest, within 150 m of a
  lot opened in the last two days, or once paid spaces match the town's cars (60 at least). The founder is a
  grown-up within 1.5 km who can pay (300 for a surface lot, 1,200 for a car park), who owns it; with
  nobody able, an operator from out of town comes only for three times the trigger. Every parking
  business sets tomorrow's fee at midnight by its busiest moment (`Building::parking_peak`): 85%
  full or more, +15% (up to 2.5x its base by tier and land value); under 40%, -10% (down to 0.6x).
  The lot is a surface lot where land is cheap (about one space per 28 m², two jobs), a
  multi-storey car park on middle land (three to five decks). It is the cheapest business in town and lives or dies on fees (a fee by
  tier and land value per car parked). Towers (high tier) bring their own spaces for about half
  their homes and jobs, middle-tier blocks a quarter, cheap buildings none. Parking lots render
  their occupancy; cars at the kerb are drawn there.
- **The parking market** [r18-parking] (`parking_market.rs`, `world/parking_market.rs`):
  - *Demand*: every car parked squeezed in on the street, or more than 180 m (`MISS_WALK`) from where
    its driver went, is a miss at that place (150 m cells, smoothed over the days,
    `ParkingMarket::demand`) and at that building (`missed_at`). The Demand window and City Data,
    Economy, Overview show it as the Parking row of "Businesses the city wants" (`World::parking_demand`).
  - *Lots and garages*: `maybe_open_parking` also opens where a cell misses 3 a day or more (the worst
    six cells are tried), downtown too: on high ground a garage of four to seven decks. Fees go by the
    ground (`parking_base_price`: about 2.7 on cheap ground, 6 on middling, 20 on the dearest), and a
    lot's fee is kept within 0.6x to 2.5x of that every midnight.
  - *Spaces let*: an office, shop or works with 8 or more spaces lets those beyond a quarter kept for
    its own people (`spaces_to_let`), at 0.8x a lot's fee there; hunters weigh them like lots.
  - *Back lots*: a building whose people miss 2.5 a day (smoothed) buys an empty plot touching its
    own (the backland behind first) and paves it as its own car park: a staffless parking business
    that charges nothing and is not open to all (`ParkingMarket::serves`); its visitors, staff and
    residents park there first (`own_space_at`). When the plot has no street, an alley is cut first
    (`cut_alley`: a one-lane-each-way street gesture from the building's street along the inside of
    its side into the plot, when the plot is 33 m wide and on one plot of its own; else down the plot next door, bought;
    never through an arcology, tower, mall or merged site); a trial rebuild on a copy of the city first: an alley
    that would take any other building, set the owner rebuilding, or leave the re-cut plot too small for a car park is not cut. The car park goes on the
    plot as re-cut along it. Four a day at most;
    none in a car-light neighbourhood.
  - *Parking near where they go*: a driver with nowhere legal leaves the car near the destination
    (`overflow_spot_near`: a banned slot within 170 m, a legal one within 340 m, a squeeze place within
    250 m) instead of where the circling ended; going home without one's own car, left away from
    home, costs 45 (`LEAVE_CAR_HOME_COST`; 20 for other trips); owners fetch far cars 07-22 with a
    lot or a corner near home to put them in.
  - *Car-light neighbourhoods* (300 m cells, `car_light_map`, worked out each midnight): paths per
    hectare (60 m a hectare is full marks), transit near (bus stops, metro and rail stations), and how
    few spaces per home. Paths are the design: with none a place is at most a quarter car-light. There
    walking and riding cost up to 8 less, transit 5 less, a drive or a cab 12 more; fewer cars are
    bought, and a car standing idle a day may be sold.
- **Pedestrian network** (`nd_sim::walk`): a second graph for people on foot. Pavements
  on both sides of every street, path centres, a crossing hub at every junction, a
  walkable setback loop inset into every usable lot with its front joined to the
  pavement, an alley cross through the Stacks, and gates between lots that share a
  few metres of boundary (never through industrial lots or gated high-end homes).
  Walkers route over it with A* (interior edges cost 15% more), so people cut through
  blocks; bikes stay on streets and paths. Every pedestrian route counts the lots it
  passes (`Lot::footfall_*`), and each hour 6% of the people who passed a grocer,
  bakery or gadget shop buy something off the shelf: walk-in trade that rewards shops
  where the feet are. The P overlay draws the in-block network.
- **Pedestrians and the rules of the road** (`nd_sim::pedestrians`, `world/pedestrians.rs`,
  `traffic/crosswalk.rs`): streets are crossed only at crossings. Every arm of a junction of
  three or more streets has a crosswalk where its zebra is painted (pavements meet round the
  corners, never through the junction); a footpath over a street and every ~120 m of a block
  longer than 170 m get a zebra; a dead end is crossed at its end. [r47-cross] One place says where a
  junction's crosswalk lies: `walk::crosswalk_place`, `crosswalk_setback` meters out along the street
  as it runs. A curve is laid in pieces of 4 to 10 m and a crosswalk stands 9 to 40 m out, so it often
  lies on a piece farther out than the junction's own (`Crossing::segment` is the piece it lies on,
  `Crossing::arm` the one at the junction). Walkers, paint, curbs, poles, walk lights, stop lines, bike
  boxes and whoever parks beside it ask there (`mouth_reach`: how much of a street belongs to a
  junction). The pieces before it have no sidewalks of their own, the corner's run along them
  (`WalkGraph::along_the_corner`), and the lanes end before it and lead on along the curve to where the
  turns begin (`LaneNetwork::led`). A street that bends beside another before it gets away has its
  crosswalk past where the two part (`streets_part`). Around a corner people walk as its curb is
  laid (`nd_procgen::street::kerb`): along each street in to where the round of the curb begins, on
  whatever piece of a curve that is (`corner_begins`, no nearer than the junction's edge,
  `JUNCTION_EDGE`), and straight on from there until the two meet, or to the crosswalk's end where
  the tip lies past that. Where a street just bends, or
  goes on wider, its sidewalks end where they meet the next piece's (`joint_ends`), so nobody goes
  on past the inside of a bend and turns around. A street that goes on as a road for cars only
  (down to a highway in a tunnel) is no dead end: it has its crosswalk where that is a junction, and
  no way leads around its end. [r10-walk-kerb] A footpath drawn to a street ends on it (a node on
  the street, so the pavements meet the path and the crossing rules above apply), however wide
  the street: the end-snap reaches a street out to the back of its pavement. A path end left
  at a kerb with no node (older layouts) is joined to that pavement when the walk graph is
  built, if it is within 3.2 m of the pavement's middle, at the street's level, and not by a
  highway or car-only road or across track (`WalkGraph::join_kerb_ends`). A group of landlocked lots
  gated only to each other gets one way out to the nearest pavement, as a lone landlocked lot
  does. At a signalised junction
  the crosswalk across an arm shows walk while the traffic parallel to it has the green (not
  during a protected left arrow, and not in the last 4 s of a green that is about to end);
  walkers wait at the curb, each in a place of their own ("Room for everyone" below), call the walk phase (so it
  is never skipped or cut while someone is crossing) and step out after a look. Cars stop at
  the stop line before the zebra on red; turning cars give way to anyone on the crosswalk they
  turn over, and at a zebra drivers stop for anyone on it or about to step onto it, if they can
  stop at 5 m/s². Jaywalking: the rebellious (low caution, high hedonism), the drunk and the
  late for a started shift sometimes cross against the light, or plan a route straight over
  mid-block between opposite lot fronts, when the gap in traffic looks big enough (drink makes
  it look bigger); the cautious, the old and children never do. A car that drives over an
  occupied crossing at speed is a near miss or, faster and unluckier, someone hit: the car
  stops, a witness calls 911 and an ambulance comes (`report_crash`). On the pavement people
  keep 0.35-0.75 m right of the centre line, fall in behind someone slower or standing, step
  aside for anyone else within 0.75 m (0.5 m in a crowd), using a 2 m grid of walkers per
  tick. `report.traffic.pedestrians` counts walkers waiting, jaywalkers, near misses and
  collisions today.
  [r27-crossings] One crossing rule (`crossing_rule.rs`, `crossing_decision`) for walkers and for
  riders crossing a street as walkers do: nobody crosses a signalled crosswalk or a push-button
  crossing against its light; a zebra in a lawful gap (1.6 s); an unmarked crossing in a gap long
  enough to get over; a jaywalk (planned only by the bold) only over a quiet street of at most
  two lanes (`JAY_MAX_LANES`), in a gap they like; nobody with lights and sirens coming; at a
  walk light walkers step out once the cars over the crosswalk are stopped (a standing jam is
  walked through between the cars), never in front of one still rolling. Drivers (Harvey 2026-12-04: "dont expect
  cars to stop for you, the streets are dangerous"): on a crosswalk they stop for a person on
  the lanes the person is in or still has to cross, measured along the crossing's own line
  (`lane_to_person`), and go once each lane is clear; off one (jaywalking, unmarked) they only
  brake hard for someone in their lane or stepping into it within a tick; they also look into
  the lane they are changing into. Near misses and people hit are kept a week by street and
  cause (crosswalk, unmarked, jaywalk; `World::people_danger`, `world/people_danger.rs`), shown
  on the "Danger to people" map layer (`people_danger`), a person hit is in the news, and the
  remote `crosswalk {action: danger}` lists them. Cyclists on the road are vehicles: they stop at
  their own approach's stop line on red (running one is a rare offence, never into moving
  traffic), never stop inside a junction for a light, give way to walkers in their path inside a
  junction too, and queue a bike's length apart, two abreast. [r27-crossings fix 3] Flag 19, as
  real cities do: a rider does not block the box (it goes into a junction only with room to
  stand clear past the far side's crosswalk and out of every junction's box, counting only riders
  going its way (not one waiting at the kerb to cross that street) (a close next
  junction's stop line can lie inside this one's: then only on that junction's green, and with
  nobody standing between), counting the riders already standing there, those
  inching up a queue there and those going in the same tick; else it waits at its own stop line
  as long as it takes, [r29-cycling] and riders already waiting there go first when room opens,
  [final pass] in the order they stand: the nearest their own stop line first (in rows of the
  bike box, so the heads of every approach rank level), then the longest waiting
  ([r29 box fairness] ranked by distance to the junction's middle, an approach whose line sits
  further out, a wider street or an advanced stop line, lost every place to a nearer approach
  sharing the way out until the safety nets fired; `Rider::box_rank` keeps each rider's place as
  it stood when it last found no room)
  (`Rider::box_wait`, `claim_room`, `riders::box_rank`: ranked by wait alone, riders at the back
  of a queue, who began waiting earlier further back, took the places they could not use and the
  heads at the line never got one: DC2's (-128,-615) held 138 riders with 13 places free; ranked
  by place in the queue, a head that had waited past `QUEUE_HEAD_TICKS` lost its place and the
  same happened at DC2's (-114,-644)); only gridlock, a rider that has stood at the line itself
  `BOX_RING_TICKS` behind a far side that has stood as long, goes in, and as a last resort one
  that has stood there `BOX_STARVE_TICKS` (90) (`Rider::line_since`, `World::line_wait`: [final
  pass] counted from when the stop first came in sight, the time spent inching up a long queue set
  the nets off for riders who had just reached the line): `room_past_junction`; both are safety nets,
  counted in `peds.box_ring_total` and `box_starve_total`; they still fire where demand is above
  what the lights let through, see todo). Riders waiting for one street out share one key
  (`exit_arm`: keyed by the bearing their own rides left the box at, riders from two arms into one
  street got two keys and the arm with the green took every place). [r29-cycling fix 2] Never
  inside a junction: every way into a junction has a stop line. Where a junction has no open
  crosswalk (all closed under footbridges, or none drawn), the rider's is the edge of its core
  (`Pedestrians::cores`, the widest street's half width, as the probe measures it), where it waits
  for its light (riders rode through every red there before), for room past the junction, and
  for a stop it would make inside (a close next junction's red, walkers on a crosswalk in its line)
  (`World::core_stop`; its wait is keyed `RIDER_CORE_STOP` with the node). At a crosswalk the
  rider waits at its line for a stop it would make inside too. [r29-cycling fix 3] Both are part of
  the room check now (`far_side_room`: `way_through_stop` for crosswalks on the way through and
  out, `red_into` for the light of every junction whose box the way through crosses, with or
  without a crosswalk there), so they end like any wait for room (the ring breaker, the last
  resort): held apart from it they had no limit, and a rider's wait was keyed by the stop it did
  not wait for, so riders stood 2-3 hours at DC2's (159,155). Junctions whose boxes touch are one
  compound junction to a rider: a red at the second, or no room past both, holds it at the first's
  way in (DC2's node 391 and (159,155), 21 m apart: riders rode into 391 on its green and stood in
  it at (159,155)'s red, which was never read without a crosswalk). [r29-cycling fix 4] A core
  stops only a ride into it along one of its own streets: a ride on the next junction's arm that
  cuts through a wide junction's core circle was held at its edge with no room ever and let go
  only by the last resort (DC2 (159,155): 745 in two days). A rider held at a junction
  crosswalk's stop line (its red, or room past the junction) for two cycles of the junction's
  lights (17 ticks without lights) gets off and walks the bike across with the walkers, over the
  crosswalks on their walk lights, and gets back on past the junction (`World::dismount_across`,
  `Rider::afoot`; research 8.1.8, Quebec lets riders use the walk signal): about 900 to 3,400
  riders in two game days on the test cities, and the safety nets fall from hundreds to a handful
  except at crosswalk-less cores. [final pass] Held for room, it gets off only where the way to
  where it gets back on (and a bike's length on) is clear of riders standing there: else it would
  walk across only to stand in the queue that held it, past the junction instead of before it.
  [r45-crowd] Held for room it looks for a way after 6 ticks (`ROOM_PATIENCE_TICKS`), at a core's
  edge too; it gets back on 6 m past the junction (`DISMOUNT_OUT_M`), or, where a queue stands
  there, walks the bike on past that queue along the sidewalk to the first free stretch within 150 m
  (`walk_past_the_queue`).
  Red and room dismounts are counted apart (`peds.dismounts_total`, `dismounts_room_total`).
  `Rider::afoot` holds only while its point to get back on is still ahead on the ride: a ride
  replaced part way over (a closed way's reroute, a new trip) drops it, where it used to leave the
  rider riding on at a walk and past the reds of junctions with no crosswalk. Rider time waiting is counted by why
  (`Pedestrians::rider_wait_why`) and the safety nets by junction
  (`Pedestrians::box_nets_by_node`) for the crossings probe. A junction with crosswalks but
  none over the arm a rider rides in on has a stop line at its core's edge on that arm, as a bare
  junction has. A wait for room lasts only the tick its room check holds the rider
  (`Rider::box_wait` is cleared as each rider starts its tick, the waiters' order kept in
  `Feet::box_rank`): a rider that had waited for room and then stood at a red kept its place among
  the waiters, and the riders with the green stood behind riders waiting at a red. Route choice:
  each junction keeps the smoothed wait of the riders who stopped there (from when they came to a
  stand in its queue; [r45-crowd] all the time they lost in it, moving up included, `Rider::lost`:
  `Pedestrians::junction_wait`, fading by half in two game hours; [r29-cycling
  fix 4] saved, and cleared only when the roads' version changed since it was gathered),
  and a ride counts the wait beyond `JAM_FREE_TICKS` (10, about a light cycle) at each junction on
  the way as that much more riding (`World::bike_route`, `RoadNetwork::bike_path_with`), so a
  chronic jam is ridden round. And no
  stop, nor the place in its queue, lies inside a junction the rider has not entered: it is that
  core's edge instead (`short_of_cores`: DC2's (159,155), a 31 m avenue's core reaching over node
  391's stop line 12 m from its middle, had 50k rider-minutes standing inside it over two days).
  Riders at a core's edge stand a metre short of it; only riders inside the boxes count as
  standing on the way through (counting the waiters at the edge, every one of them saw the others
  standing in the junction and none ever had room). A crosswalk a footbridge replaced is no stop
  line. A rider's wait (`Rider::waiting`) is the stop it keeps, written once a tick after the
  nearest stop is chosen: written by every stop it looked at, two stops ahead restarted each
  other's wait and neither patience nor the safety nets ran out. A waiter for room is keyed by
  node, so not saved and forgotten when the roads change (`refresh_cores`). A bike box at a signalled
  stop line with car lanes (waiting riders take places across the approach's full width in front
  of the cars, two columns to a car lane, at most six, and two rows, 0.8 m apart side by side:
  `queue_spot`; [r29-cycling] the box's rows 2 m apart; the cars' stop line on a street stands
  `BIKE_BOX_DEPTH_M`, 5 m, back from the crosswalk, behind the box: an advanced stop line, the top
  of the 3-5 m real boxes are painted at, the least that holds two rows; whether an approach has a
  box and how deep is decided in one place, `riders::bike_box`; [r29-cycling fix 2] riders do not
  take places in a box a car stands in, queued back from a jam past the junction: they queue on
  their line, `car_in_bike_box`, not on the car's roof; and a rider is drawn clear of the body of
  any car beside it, `rider_pose::clear_of_cars`, drawing only ([r45-crowd] now only for cars left
  at the curb where nobody may park: "Room for everyone" below)). [r29-cycling] A queue leaves the green one after another: the first rider
  loses 0.5 s getting going, each one behind 0.1 s more than the one ahead (`START_UP_S`,
  `FOLLOW_START_S`; not inside a junction, where it is rolling out of the way). [r45-crowd] With
  1.8 m from bike to bike that is one every 0.5 s in each place abreast, twice the dense end of the
  Delft and London counts (1.2 riders a second per meter of width): a minute of the day is 4 s on the
  road, so 15 times a real street's riders come to each light, and since nobody rides through anybody
  any more the line has to carry them all (it was 1 s, 0.5 s and 2.5 m, and the rest rode on to one
  point at the stop line). A rider held behind
  one stopped inside a junction goes round it after `BOX_GAP_PATIENCE` (1) tick, not the 6 or
  30 it waits elsewhere: riders squeeze past to clear the box. The way in to a junction is the
  crosswalk best aligned with the ride among those into it (a ride straight through meets the
  way out's too). Right on red for cyclists, as a give-way (France's M12, Germany's sign 721,
  Denmark): a rider turning right at a red, or going straight on at the top of a T (no street
  coming in from the right), goes on when nobody is out on either crosswalk it rides over (nor
  stepping onto the one it rides in over, near its line), and the traffic coming to the street it
  rides into is 3 s off, over that street's crosswalk or, with none, where its lanes leave the
  junction (`World::red_give_way`, the one red-light rule for both kinds of stop line `at_red`;
  counted in `peds.bike_red_give_ways_total`, not as red lights run), and only with room past the
  junction, as on a green. Allowed by default (Harvey: "they usually always right turn on red"),
  with only a one-way check: the Paris guide's exclusions (bus stops and lanes, tram track, close
  exits, a bike lane across car lanes) are not built (todo). [r29-cycling fix 2] A junction can
  carry a sign against it (Intersection editor "Bikes: right turn on red", remote `junction`
  `no_bike_turn_on_red`, `JunctionSettings::no_bike_turn_on_red`), and a district can take
  Montreal's rule for all its junctions (`Policies::no_bike_turn_on_red`: District panel "no
  right on red for bikes", remote `district`); there the bold turn right on red anyway, as an
  offence (half their boldness per roll, against 2% going straight). The right hook (StVO 9(3)):
  drivers turning right give way to every rider going straight on into the junction from their
  own way this tick, rolling through the green or moving off from a stand (their turn waits at
  the junction's start, `Feet::straight_on`; [r29-cycling fix 2] it held only riders moving off
  from a stand, and right hooks fell 10-18%; [fix 3] and while one waits at the red to go straight
  on: the traffic moves before the riders in a tick, so a hold set as the rider rode in came a
  tick late for the cars turning at the green's start; [r45-apart] a driver kept waiting so for
  `TURN_GAP_WAIT_S` with room to drive on goes first, as at a crosswalk full of walkers: the
  riders stop at their line until it is through (`World::turner_goes`). Before that a stream of
  bikes held one lane in Hong Kong for 15 minutes at a time). Riding over a crosswalk a rider gives way to walkers
  in its line and to those walking toward it within a tick's walk more (`crossing_in_path`). A
  leading walk interval: at a signalled junction, each green starts with the walk light on and
  the turns out over a crosswalk someone on foot waits at held `LEADING_WALK_S` (4 s), so walkers
  are out on the crosswalk before the turners come (`Intersection::lpi`, a bit per arm from
  `PedTraffic::walk_calls`; riders call their own phase through the detector count,
  `PedTraffic::bikes`, and hold no turns; [r29-cycling fix 2] it held every turn at the junction
  whenever anyone waited at any of its crosswalks). Research: `docs/review/cycling_research_2026-12-04.md`. A turn across
  the traffic at a signalled junction where
  a street has six lanes or more is taken in two stages (straight over on its own green to a turn
  box in the far corner beside the bike line, then on with the cross street's green:
  `route_path`, `World::turn_box`). [r29-cycling] The turn box holds riders in a line back from
  its spot, up to `TURN_BOX_ROWS` (3) in each place abreast where they fit in the junction's
  corner; a rider finding it full waits at its own stop line like one finding the far side full
  (`Rider::box_wait`, the ring breaker, the last resort: `room_past_junction`). Holding one in each
  place with no limit on the wait, it let a busy approach on DC2 ((314,-290), all turning left in
  two stages) turn at two riders a light cycle, and its queue grew for 40 game hours; and the
  turn box's wait is taken only when it is the rider's stop (taken at the way in's red too, the
  two waits restarted each other every tick). A rider crossing a street as a walker counts its wait from
  when it came to a stand in the queue (`Rider::stood_since`), and at an unmarked crossing, quick
  over it on the bike (`QUICK_CROSSER_MPS`), it needs only a lawful gap. No automatic mid-block zebras: the player
  places them (Road tool, Crosswalk; `crosswalk` remote command; `World::place_crosswalk`); an
  older save's automatic ones go once on load, those the player set up stay.
  Crowds are not queues: each person walks at their own pace (0.86-1.14x) and prefers a place
  across the path spread from left of centre to well right; the width they have is the pavement
  between kerb and building line, the zebra's depth, or 2.6 m either side on lot paths, parks and
  plazas (a crush spills 0.9 m further). Someone slower ahead is passed on the left (or right) where
  it fits; walkers only fall in behind when boxed in. With the walk light on, cars standing or
  crawling (under 2 m/s) across a crossing do not hold walkers back: they weave round the ends of
  the stopped cars.
  [r27-walkjam] A walker who stands 10 ticks at a crossing without lights (40 at one with walk
  lights) takes it for one that will not open: once, they plan round it (`WalkGraph::route_avoiding`)
  when the way round is at most 1.4x the rest of the walk plus 120 m; otherwise, at an unmarked
  crossing, they step out in a lawful gap (1.6 s) as at a zebra, the standing car no reason to wait.
  Counted in `peds.stuck_replans_total` / `stuck_steps_total`. Probe: `examples/walkjam_probe.rs`
  (standing walkers and riders, the head of each queue and why it stands).

  Cyclists (`world/riders.rs`) ride the road shoulder and keep the rules too: into a
  signalised junction they stop short of the crosswalk while their approach has red (and call
  their phase, as a detector would), anywhere they give way to people on a crosswalk they are
  about to ride over, and straight over a street on a footpath's line they cross like a walker
  (walk light or a gap at a zebra, and drivers stop for them on it). [r27-walkjam] Riding along
  a street over a crosswalk they give way only to walkers out on it within 2.5 m of their own line
  (not the far side of an eight-lane zebra, nor people waiting at its kerb), a rider held still
  behind another at that stop keeps its wait (so `ZEBRA_PATIENCE` is reached), and crossing a
  street they ignore a closed crosswalk lying within 4 m of an open one over the same street. The rebellious, drunk or
  late may run a red when the cross traffic leaves a gap (`red_lights_run_today`); the
  cautious, old and young never do. [r14-photofix] A rider keeps `FOLLOW_GAP` (1.8 m; 2.5 m
  until [r45-crowd]) behind the bike ahead on the same line (within 0.9 m across it, heading the same way: `room_ahead`), so riders who set
  off together or meet at a red queue a bike's length apart and leave one after another instead
  of riding inside each other on one point.
  [r18-bikes] Only riders on the street follow (none up a footbridge's stairs or deck, or in a
  walk tunnel: they wheel among the walkers). A rider queued behind one waiting at a stop
  (`Rider::queue`) waits its turn up to 30 ticks; one held by a bike stopped for no such reason
  goes around after 6 ([r45-crowd] in the other place abreast, or on through those whose way crosses
  its own; never onto a queue of its own way: "Room for everyone" below). Bikes route by
  `RoadNetwork::bike_path` (one-way against its traffic 3x, footpaths 0.85x, avenues 1.15x; a
  rider against a one-way keeps to the pavement), ride just outside kerb-parked cars, take no
  footbridge over a slip road's mouth (`slip_mouth`), and are drawn along the path they rode
  that tick (`nd_app` `rider_pose.rs`). A path drawn at grade across a highway is laid over it
  on a deck with ramps, and a path tunnel keeps its ends at grade (`world/path_over.rs`).
  [r18-motion] Riders ride two abreast: each keeps to one of two places on its line (by its
  id, `bike_slot`; the other one for good once it has gone round a rider stopped ahead,
  `Rider::lane`) and keeps the gap only behind a rider in its own place; the two places are 0.4 m
  to either side of the line (`rider_pose::lane_offset`; beside parked cars there is one). The gap is kept to where the
  rider ahead will be: a rider whose leader has not ridden yet this tick is put off until it has
  (`Feet::deferred`, `ride_deferred`, front of each column first), so a column moves off
  together. Drawn: corners rounded (`rider_pose::round_corners`, up to 3 m), a rider off its path
  faces the way it moves, and a change of places abreast is eased. `nd_sim` `rider_pose.rs` holds the drawn pose so the
  headless `motion_probe` (and `tools/motion/draw_motion.py`) see exactly what is drawn.
  Mode choice offers a car up to 1 km off (`CAR_WALK_REACH`, ridden to by bike owners past
  150 m) and adds 20 to every other way when their car stands here away from home
  (`LEAVE_CAR_COST`).
  [trip-review] A rider's line (`route_path`) keeps the shoulder of each street (on a footpath
  0.75 m right of its middle, so the two ways pass each other [r45-crowd]) and goes through a junction on a curve: the way in ends a junction radius
  out (the widest street's half width and a metre, inside the zebra, so the rider still stops at
  its line), the way out starts as far along, and between them a quadratic curve through the
  corner where the two kerb lines meet (a turn swings one way only), or a cubic leaving along
  the way in and arriving along the way out where that corner is out of order (straight on from
  a wide street to a narrow one: a smooth shift; a sharp turn; a street onto a path). Pieces
  under 12 m beside a junction (a divided road, a stub, a path's end beside the corner) are
  ridden as part of it. A plain bend keeps its kerb corner. Joined at the corners alone, rides
  went past a junction and back or stepped sideways in its middle, and the heading (taken from
  the leg ridden) flipped round on those short back legs: the "zig-zag" Harvey saw. Riding
  along a street, the crosswalk or footbridge over a side street's mouth is not the rider's
  (`rides_along_street`): they no longer climb a side street's footbridge and come back down, nor
  wait at its zebra as a walker. A ride starts and ends level with the door on its first and last
  leg (`trim_route_ends`), not at the front street's far node (up to 98 m past and back).
- **Room for everyone** [r45-crowd]: people and bikes take up the ground they stand on. The probe
  `nd_procgen/examples/crowd_probe.rs` counts, where they are drawn, who is inside whom, in a wall,
  in a car or off the floor.
  *Parked bikes*: the simulation alone says where a rack stands (`World::refresh_bike_racks`), and it
  is drawn right there: one before the shops of a lot and one inside its fence for all who work
  there, none on a street, before a crosswalk or a gate, or in another. One that does not fit is
  made shorter, moved up to 7.5 m, or left out.
  *Standing* (`nd_sim::standing`, `world/standing.rs`): one rule for everybody who stands and waits
  outdoors, residents and visitors, whatever for. Each kind of spot (`Spot`: a curb, a stop, a pier,
  a platform, around a point) has its places in the order they fill; a newcomer takes the first one
  on good ground (`Ground::look`: not on the road, in a bike's way, in a wall, on a lot, in a
  doorway, on a stair's foot, among parked bikes, in the water) with nobody within `STAND_SPACE` (0.5 m), and keeps it
  until they leave (closing up when room opens well nearer). A bus stop's bikes stand past the stop, its line of
  passengers behind it (`bike_parking::PAST_A_STOP`). With no place near they walk to one further off,
  a step at a time (`WALK_OVER`). At a full corner that is further back
  along the sidewalk, with every place within 6 m of a point taken it is further off
  (`Spot::Beyond`); on a raised path it is along the railings, up on a viaduct or a bridge on its
  sidewalk, whatever lies below. The people of a building that is pulled down have such places the
  moment they are out, with the clock stopped too (`World::places_outside`). Who waits too far back from a crossing to step onto it in one tick
  walks up to it first, when it is clear. `standing::Room` holds every body's
  place at the tick's end and half way through it; walkers step aside or fall back for it
  (`Room::way_past`), and go around a car that stands or is parked on a crosswalk side by side, too,
  on foot or wheeling a bike (`World::over_the_road`, `CarBodies::step_around`, `around_the_parked`).
  Between two ticks they are drawn on the way they went, around the corners they passed and around the
  cars that stand on the straight line (`rider_pose::Stepped::among`).
  *Walkers* keep to their right of the leg's middle within the room beside it (`walk_leg`: between
  the lots built on and the lower steps of stairs). Where both sidewalks of a street cost about the
  same (5%, `walk::route::OTHER_SIDE`) half of all households walk on the one and half on the other
  (`walk::Hand`, `World::hand_of`), and those who go together walk side by side where there is room
  (`Walker::abreast`, `World::place_abreast`). Those who get a lift walk to the car beside the driver
  or behind the two (`step_passengers`); nobody walks along with a driver who rides a bike to it.
  *Riders* (`World::room_to_ride`) take up 1.8 m of road each (`FOLLOW_GAP`), one behind the other or
  two abreast; beside parked cars there is room for one. Who stands or comes to a stop takes a free
  place or none: where the way they rode ends, or else further back along it; crowded in where they
  stand they back off to one, 9 m at the most (with 0.4 m to the nearest they look for it every
  fourth minute only, `LOOK_AROUND`). Who rolls along, with nobody standing ahead of them or
  out of patience behind those who do (four minutes in ten, in a queue in 34; after 45 minutes every
  minute), looks for one no further back than two bikes (`GIVE_WAY`) and
  else rides on among the others, to where they are furthest from the nearest of them, 0.4 m at least
  (`CLOSE`): where more come than fit the queue closes up, but nobody stands on somebody's place.
  (With every place that was taken closed to them no column followed its head, and a ride in DC2 took
  a fifth longer.) They pass cars that stand in line only with a meter of
  room beside them (`world/beside_cars.rs`), else they wait behind the last one, six minutes at the
  most (`CAR_PATIENCE`); drivers on a street
  with parked cars leave them that meter (`room_for_bikes`). Around cars left at the curb of streets
  where nobody may park (whole rows along some avenues) they are only drawn, on the curb's side
  (`rider_pose::clear_of_cars`; midway between such a car and one that stands beside it in the
  lane, where there is less room than a bike takes): a line outside of those cars has half the width,
  and the riders' queues doubled with it. Wheeling the bike up a footbridge's stairs, over its deck, over a
  crosswalk or across a junction they are walkers among walkers, with places at the curb like theirs;
  along the sidewalk from there to the stairs they ride at their own pace (`World::wheels_over`). A ride past a footbridge's stairs leaves the
  street beside the stairs' foot and joins it again beside the other's. A rider with no room past a
  junction gets off and walks the bike on past the queue there, to the first free place along the
  sidewalk or to the end of the ride (`walk_past_the_queue`), and around a turn box that is full. So
  does who comes down a footbridge's stairs to a full lane, and who comes out of a door a minute's
  ride from one at the most: they wait beside it first, the bike at their side, each in a place of their own (`wait_at_the_door`).
  From the sidewalk a rider gets into a lane where there is a free place in it; after four minutes
  beside it (`SQUEEZE_IN_AFTER`) they squeeze in where there is most room. (Places kept free in the
  road for them held up everybody else there, and crowds of 50 to 150 stood by the road for hours.) A
  sharp right turn goes around the tip of the block, not over it. A ride keeps
  to its line along the street up to the door (`with_front_streets`).
  *Floors* (`walk/floors.rs`, `walk/decks.rs`, `world/person_level.rs`): how high what is drawn
  stands over the ground (sidewalk, asphalt, curb cuts, decks, every step of a stair) is worked out
  in `nd_sim` once for the walk graph as laid. `nd_procgen::footbridge` draws from it and
  `World::footing` puts feet on it, a bike's too; `nd_procgen`'s test
  `feet_are_on_the_decks_and_steps_as_drawn` holds the two together. On a street they are at its own
  height right there, not at the ground raster's or at that of the next corner (`paved_at`); a walk
  node past a junction's corner is along the street it stands by (`walk::build::way_beside`). The far
  side of a junction bends at the point square
  to it, as the street does (`street::kerb::across_from`). A raised path is down on the sidewalk of
  the street it ends at: its deck, its steps and its people take that from one place, the inner
  heights of the path (`World::road_inner`, laid by `world/water/way_ends.rs`). A beach under the street has one flight of
  steps, at its door (`World::beach_steps`), drawn and walked by the same rule: its boardwalk goes on
  from their foot, nobody gets on or off half way or has room beside them, and rides from the sand
  go up there too (`up_from_the_sand`). Footbridges are planned clear
  of each other's stairs and decks (`footbridge_plan`, `trade_stairs`), stairs start past the deck's
  edge (`fit_stair_heads`), the sidewalk goes around them (`walk_around_stairs`), a sharp corner gets
  a spiral, and the parapet of a raised street opens where a stair or a path crosses it
  (`nd_procgen/src/terrain/parapets.rs`).
  *Time to go* (`nd_sim::time_to_go`, `world/time_to_go.rs`): one rule for what sends people home
  from a beach or a park: a storm, rain, a drizzle, the last light on a beach, closing time (`Cue`).
  Each leaves at a moment of their own, most within 10 to 20 minutes; about a third of those who
  are near a roof wait under it; in a drizzle one in eight stays, on a towel that is still out, under
  its parasol (there is one only while it rains, `BeachLook::wet`). A rain counts as it falls now: when it eases to a drizzle those few come out again. In
  the rain that goes for who stands about there and who strolls there, too, and for a landmark in the
  open (a zoo, an observatory: `ServiceKind::in_the_open`): nobody sets out for one, who is on the
  way to one turns around, and a day out is somewhere indoors no further off than a park would be.
  Towels, parasols
  and the crowd a beach is only reckoned to have go by the same share (`sand_packed`, towels in an
  order of their own, `shore::towel_order`, whoever sits on one with it), a bike goes
  with its owner (wheeled, when they leave on foot), nobody sets
  out for the sand in the rain, not for a stroll either (`wander_target`), and after it people are
  ready to go again little by little, half of them in 40 minutes. A park with every seat taken lets people stand about for half an hour
  (`World::stand_about`).
- **Homes on paths**: in a residential zone a path counts as frontage, so houses and
  blocks line footpaths. Such lots have no car access: a resident's car trips start and
  end at the nearest street, the last stretch is walked over the pedestrian network,
  and the car is parked at a nearby parking business for a fee (or circles, which pulls
  a lot into existence). Shops and industry still need a street.
- **Parks** (`nd_sim::park`): a park is every park parcel that touches another, so a
  zone cut by a street or a footpath is still one park, and park parcels may line a
  footpath like homes do. The planner works per connected park: each lot gets a hub
  deep inside it, spokes from the hub to its street gate and to every gap it shares
  with a neighbouring park lot (so paths run lot to lot), a loop on big dead-end lots,
  spurs to its features, bends around them, and benches every 9 to 24 m along the paths
  plus a half-ring facing the water or the stage. Features come from a budget by the
  park's total area and the land value around it, handed out largest first to the lot
  with the least feature area per square metre that has room: cheap land gets a court
  and maybe a skate park and nothing else; the middle gets playgrounds, a pond, a kiosk,
  flower beds, a dog run; dear land gets a lake with a jetty, a fountain, a bandstand, a
  carousel, a ferris wheel, a statue and formal avenues. The plan lives on the lot
  (`Lot::park`) and is rebuilt with the lots.
  Park paths and benches are part of the pedestrian network: path vertices are nodes,
  entrances join the lot loop, benches hang off the nearest path node, and park edges
  cost 8% less than pavement, so walkers cut through parks on the way elsewhere. A park
  visit no longer vanishes into a building: the visitor walks the paths to a bench and
  sits (`Activity::Sitting`, drawn seated, visible, facing the path or the water),
  then walks off the bench when the next decision comes. A bench has three seats
  0.6 m apart (`world/benches.rs`); a visitor claims a free seat when they reach the park
  and holds it until they get up, so nobody sits on anybody. A park with every seat taken
  sends the visitor to the nearest park with room within 600 m, or home. Strangers who sat
  side by side for 15 minutes or more may get talking (10% plus 30% of their mean sociability)
  and become acquaintances (`PlaceBook::meet`), as regulars of a bar do.
  **Paths into parks** (`world/grounds.rs`, `walk::add_grounds`, Cities: Skylines style): every
  park, and the grounds of a stadium, a monument's plaza, a school's campus and a railway station,
  shows gates on its outer edges (one per 40 m of edge, 1.6 m outside it; none on edges shared
  with more of the park, in the water, or within a road end's snap reach of a road). With the Path
  tool they show as small amber rings (green where a path is joined); a path point near one snaps
  onto it, the pointer ring and the gate glow green. A path built with an end on a gate is joined
  there (`World::path_links`, saved): the park takes the end as an entrance and lays a walkway from
  its hub out to it (`park::plan_parks_with`), and the walk graph gets an edge from the path's end
  to the grounds' nearest walk node (a park path, or the lot loop of a stadium or station), so
  people walk from the path into the park. The path stays the player's gesture. When the grounds go
  (rezoned, bulldozed, the lot re-cut away: nothing within 4 m of the end) the join is dropped and
  the path cut back to its last point before that end, or removed when fewer than two points are
  left, with a toast (`SimEvent::PathTrimmed`); no walk edge is left dangling. Other ground with a
  walkway network (a public beach) registers through `walk::Grounds`.
- **Construction** (`buildings::Construction`): nothing pops into existence. `build_on` opens
  a site with a build time of (1 + 0.4 × floors) days scaled by tier, clamped to 1–12 days;
  it offers no homes and a temporary crew of jobs that the unemployed commute to. [pt-growth]
  Crews work the working day only (08:00-17:00, `Clock::is_work_hours`, the hours the tower
  cranes turn), a day's share of the work in those nine hours, so the calendar time is as
  before but nothing rises at night; and each site reports at its own ten-minute slot of the
  hour (`site_slot`, a hash of the building), so the city never grows a storey in one
  synchronised jump. The inspector says when it should be done ("done about day 23 14:00",
  `Clock::after_work_hours`). Progress needs four deliveries of the site's bill, one per quarter, each ordered a quarter
  ahead by its builder (below); a late truck stalls the site at the next quarter.
  Every 10% the renderer redraws the site; on completion the crew is released, the real
  homes and jobs open, and tenants may move in. Player-placed specials and parking lots
  complete at once. Housing and job pressure are damped by what is already under
  construction. Sites are drawn as hoarding, raft, shell to the last full floor, scaffold,
  a tower crane from six floors, pallets, cabin, mixer and hi-vis workers.
- **Builders and the builders' merchant** [r14-builders] (`crate::builders`, `world/builders.rs`):
  when a site's work starts it is put out to tender (`World::tender_site`). A building
  contractor in town (`BusinessKind::Contractor`, a yard opened by the "building contractor"
  pressure when jobs go out of town) with a crew free (its staff in crews of 4) and the site
  within 4.5 km takes it at the estimate (materials at 1.3x base for four deliveries plus the
  crew's payroll for the days) x 1.15; its crew are its own staff, so the site hires nobody, and
  they commute to the site they are on (`World::crew_site`). With no crew free the job goes to a
  firm from out of town (a generated name, "Tri-County Contractors") whose fee is its labour x
  1.35; its site hires labourers at the gate as before. Whoever is building (`site_payer`) pays
  the contractor in four instalments, one per delivery ordered (`Construction.contract`). Each
  delivery is the stage's lines of the site's bill as a list of (good, qty) (`World::site_load`,
  r14-materials' `site_lines_to_order`), bought line by line by the builder: from its yard stock
  (filled each 07:00 from the merchant), a scrap yard (steel), the cheapest of the merchant (it
  stocks the material itself) and the makers in town of the good's `local_from` (the builder
  fetches a maker's load in its own lorry), else all of the stage's imports on one lorry at the
  import markup. Each load is booked on the site's `due` list before its lorry leaves; the stage
  counts when the last is in (`site_received`). A contractor pays its staff like any business and goes bust with no
  work (its sites are let again). The builders' merchant (`BusinessKind::BuildersMerchant`,
  opened by pressure from the sites' materials a day and the population) keeps trade stock of
  every good in `catalogue::site_materials`, bought from makers or imported in bulk at 1.25x,
  sold at 1.4x base (+-8% by stock) to builders, sites and any business restocking (it is in
  the seller index for those goods); its recipe (plastics into goods) is a DIY floor residents
  shop at. Looks: `Style::BuildersYard` (shed, office, sign band, vans and a flatbed in the
  firm's colour, stock bays, skip, fence) and `Style::BuildersMerchant` (clad shed, glazed
  entrance, lit sign band, covered timber racks, pallets, car park, pylon); a site shows its
  builder's van by the gate and a local firm's flatbed (`Extras::site_builder`). The inspector
  says "Built by ..." on a site and lists a builder's crews, jobs and yard stock and a
  merchant's trade counter; the API has `under_construction.builder`, `business.builder` /
  `business.trade` and `economy.builders` (the day's books: jobs let local / out of town,
  loads by source, money, busts).
  [r34-builders] **The construction labour market.** One crew a job: a contractor takes a site
  (or a ground clean-up) only with a staffed crew free, crew k works its k-th job
  (`World::crew_job`), and a site goes at the pace of the hands at work on it now
  (`World::site_pace`: none, it stands still; a full crew of 4 the old pace; at most 1.25). A
  firm from out of town brings two of its own and works every site at 0.75. Each midnight a
  contractor sizes its crews on the books (`Business::crews`, its posts = crews x 4, at most 12
  crews) to its order book (`contractors_review`): every crew busy and work going out of town,
  it takes on one (if it has $1,500 a crew in hand and its last is filled); two idle for 3 days,
  it lets one go (`leave_job`); jobs with no crew for 3 days, its newest goes back to tender.
  The town's builders (`BuildersBook::trade`) go back to the trade first in the job search;
  out of work 2 days they take site work out of town where the region has it
  (`builders::region_posts`, a 45-day boom and slump; 0.9 of the site wage; not counted
  unemployed); after 8 days with nothing and no other earner the household moves away
  (`LeaveReason::NoWork`). Open contractor posts draw households with a builder. Site
  machines and crews to click: `nd_app/src/machine_select.rs` (cranes with an operator from the
  crew, excavators with a driver, the crews drawn at work on the job).
- **The city's own buildings go up as sites** [r19-civic] (`world/civic_sites.rs`, Harvey
  2026-11-27 "buildings we want also need to take time to build"): a service or attraction,
  plant, battery, bus depot, rail station or yard, metro station, city car park or cargo hub put
  down with the Build window starts as a building site (`World::start_civic_site`): fenced and
  scaffolded as a zoned site, let to a contractor in town or to an out-of-town firm (which works
  at `Construction::OUT_OF_TOWN_PACE` 0.75), four deliveries. Build time by price
  (`Construction::civic_days`, 2.5 x (cost/9000)^0.7 days, 0.5 to 40): a clinic about 2.5 days,
  coal about 4.4, a high stadium or nuclear 13-18. What it was placed with (staff, car park) waits
  in `Construction.civic` (`CivicPlan`) and is restored when it opens. Until then it is not
  `operating()`: no coverage, MW, units, buses, trains or metro, and no upkeep
  (`Building::is_civic_site`). Money: the treasury pays the price once, up front, as before; the
  builder's instalments and materials are paid out of it (`site_payer` is Outside for a city
  site), never from the treasury again. Rush (`World::rush_civic_site`, inspector button) opens
  it now for 25% of the price still to build. Generated cities (`citygen::furnish`, the demo
  district) open their sites at once (`World::open_civic_sites`); old saves' buildings stay
  built. The power pane says "N MW under construction, opens day X". Airports, docks and cable
  stations still open at once.
- **Demolition** (`buildings::Demolition`): nothing vanishes either. Whatever pulls a
  building down (a bulldozed zone, road works, a shop shut for a week, a take-over, a
  redevelopment) turns it into a demolition site. [pt-growth] It says why
  (`DemolitionReason`: "new development planned", "plots bought together for a new
  development", "abandoned: a new owner is taking over", "road works", "bought out by the
  city", "bulldozed: the zone was cleared", "a neighbour is expanding onto the plot", "burned
  down: clearing the ruins", "bought for a private estate", "cleared for a landmark building",
  "rebuilt for richer tenants"), and the inspector shows a red bar with the progress, when the
  lot will be clear, the reason, the crew and the rubble hauled; the wrecking crews keep the
  working day too. While the old building comes down the inspector says "coming down: 1 floor
  low residential · then Brutalist, 9 floors" (the building's fields already describe its
  successor: a hut being pulled down read as "high tier, 9 floors", F25). The site: residents, households and staff leave
  at once, and a wrecking crew (2 + floors/3 jobs) takes it down over (0.9 + 0.1 × floors)
  days, clamped to 1–3. A pure demolition also carries a placeholder `Construction`, so
  every system that skips building sites skips it, and nothing can be built on the lot
  until it is clear. Dump trucks leave as the rubble piles up (2 + floors/3 loads, at most
  10, spread evenly, the last before hand-over), as real trucks on the roads to the
  nearest freight yard or off the map's edge; the work does not wait for them. When the
  zone itself was erased the site keeps a parcel of the usual size where the building
  stood, removed with the rubble; when a road now runs over the spot, or another building
  holds it, the building is cleared at once (a demolition site already there takes on
  its rubble). Car parks, plants, depots, stations, yards and docks appear at once and
  go at once, as do sites still at groundworks.
  Redevelopment is demolition then construction: the building keeps its id, its fields
  describe the successor, the `Demolition` keeps the old look; materials are ordered only
  when the lot is clear. A civic structure placed over a grown building works from the
  moment it is placed (specials always have) and inherits the clearing: its lot shows the
  old building coming down, and the structure appears when the rubble is gone. (Making
  the structure wait would mean gating plants, depots, stations and docks on a state they
  never had; showing the clearing first gives the same picture without that.) [dock-access]
  Stations, yards and docks are the exception: they stand on footprints of their own and are
  drawn as themselves at once, what they bought out cleared away. Sites are
  drawn as the real building (one that never opened: as the bare frame it had got to) cut down
  from the top (triangles above the working level are
  dropped, those across it clipped), a raw broken slab with rebar on what is left,
  hoarding, a high-reach excavator with a crusher at the cut (the clean-ups' machine; a small one on the roof
  and a tower crane above 26 m), rubble heaps that grow and are carted away, a dump truck
  at the gate and the crew; the last fifth is bare earth and the last heaps.
- **Eminent domain** [r25-keep, PT30-13]: a rebuild holds the lot under every standing
  building as it is (`World::lots_to_hold`, `plan/rebuild.rs`): the parcel cut goes round it and
  it is never joined or cut again. The building is bought out and pulled down
  (`SimEvent::Expropriated`, reason road works) only when a street's or track's corridor runs
  more than a lane's strip into the lot (`KEEP_TRIM_DIST` 4 m, `KEEP_TRIM_AREA` a quarter; a
  narrower strip is cut off and the lot shrinks), a column or low deck takes it, or no way is
  left to front. A block of a housing estate, whose plot is mostly shared garden, goes only when
  the corridor runs through its own walls (`docs/housing_estates.md`). [r46-tables] Ground of a fixed
  shape, laid down again at every rebuild (an airfield's, a station's or yard's, a dock's, the
  base's), gives a widened street its strip as well (`zoning::beside_the_streets`: the whole side
  moves in to the sidewalk, so what is left is a rectangle still). (Before: any lot whose re-cut outline differed by 12% or 3 m lost its building,
  and a new junction re-cut and re-joined lots up to 240 m away.) Rezoning pulls nothing down:
  the building stays non-conforming (`estate.rezoned`, `World::rezoned_note`), its lot keeps its
  outline and use, and takes the new zone when the building goes (`settle_rezoned_lots` at
  midnight; a developer's buy-out of a non-conforming building clears the lot, it does not
  rebuild the old use). Erasing a zone still clears it. [r42-hkbugs] A buy-out has one price,
  `World::buy_out_price` (`estate/price.rs`): the land and the structure, not the business's
  goodwill (it moves on), of which the city puts down a tenth like every buyer in town
  (`LAND_DEPOSIT`) and the bank the rest; the city's own ground, a park too, costs nothing. The
  plan lists it, the placement check says it with the households that must move
  (`World::site_takes`), and implementing or placing charges it (`Flow::BuyOuts`, to the owner).
  What was shown is what is paid: the list is priced while the buildings stand, before a plot is
  joined or a road laid (`World::buy_outs_owed`), and works or a placement the treasury cannot pay
  for with its buy-outs are refused (`ProjectCheck::cost_refusal`, `World::cannot_pay`). Only the
  player's works pay (`try_implement`); a rebuild of the game's own (`implement`: a load, bought
  land, a dock's stub) charges nothing. An airport placed with `clear` lists what rises through its
  approach too (`World::airport_buy_outs`), a cable line what its stations stand in place of, all of
  it before the first is built (`CablePreview::buys_out`, `total_cost`).
  Households whose building is taken move into a free home they can pay for the same minute
  (`World::rehouse_displaced`). `World::plan_impact` lists what a
  project would pull down and what stays (`plan/keep.rs`): the plan bar, the red outlines and
  the remote `plan` all show it, and Implement asks first. Specials own their ground: zoned lots
  under a facility footprint go, placement over a built lot is refused, and development never
  builds under a footprint.
- **Redevelopment and density**: [r25-tall] (Harvey flag 10) *redevelopment pressure*
  (`world/estate/redevelop.rs`, `docs/redevelopment_pressure.md` with the real figures): a building
  whose land supports a dearer tier (or a low-rise within 60 m of a tower, or one on ground zoned
  for another use) and where a new building would be worth twice its sale price draws each midnight
  against a real yearly rate (1.5% just over the line to 6% at six times, twice for a bottom-tier
  building on high-tier land, at most 15%; a game year is 4 days, so a quarter of that a day; a hash,
  no world random numbers). On a hit a developer's offer is accepted (`Building::redev_offer`): its
  households get the 3 days' notice, then it is sold (`buy_out_and_rebuild`), pulled down and
  rebuilt at the land's tier, taller; on rezoned ground the lot is cleared for its new zone. Not in
  a housing crisis or while the tenants would not fit in the free homes; never the city's
  buildings, parks, historic districts, towers, corporate or elite holdings, or anything under 12
  days old. Card and `inspect` (`redevelopment`) show the case and the offer. (Before: a Low-tier
  building on High-value land for three days was rebuilt, whole streets the same night, and the
  same pass withdrew every other developer's notice the next midnight.) The land market closes
  only its own offers and tower/HQ site plots; a densifying developer that gives notice keeps its
  own deal (`EstateMarket::deals`, the plots of an assembly with it), counted against its few a
  day, and closes it when the notice is up (`close_densify_deals`). Rents rise and the
  displacement rules move people on. `Building::prime_site` (built on land worth 0.5+): never a
  bottom-tier style (the Stacks and the slum family, shacks, trailers, huts: `choose::bottom_tier`),
  no box home.
  [pt-growth] *How an area evolves* (Harvey's model): new ground starts as low suburbs (the
  neighbour rule and quiet land hold the first houses to one or two storeys, cheap homes to
  one); people walking the streets raise the *land density* (below); where it asks for four
  floors or more, developers *assemble* plots: a small low building (under 1,100 m², at most
  three floors) is bought with two to four small low neighbours of its use (vacant ones too,
  each under 1,650 m², built at least three days, in a compact block, hull within 15%), all
  pulled down ("plots bought together for a new development"), and one building of at least
  four floors goes up across them (`World::assemble_plots`, `Form::Merged`, at the land's tier,
  at least three quarters of what the density and the neighbours allow), so five bungalows
  become a block of flats. It must pay: the new block's land and homes or jobs at 1.2 x what
  every plot sells for. The residents and the neighbours' move out with a memory ("Kessler
  Land bought up ... for a new block of 8 floors. We had to go."), businesses pack up to move,
  a line of news. A developer's own block may be rebuilt taller again as the street gets
  busier (densification feeds on itself; `redensified_total`), and a plain buyout now builds to
  three quarters of what the land density allows, not one storey more. *Owners lose
  buildings* (`World::foreclose_empty`): a middle or high block of homes at most 35% let for
  five days while people wait for a home they can afford is sold to a developer at 60% of its
  price, who cuts the rent (one tier down, refitted). While people cannot afford a home
  (`World::short_of_cheap_homes`: low-tier housing demand over 2, or 20 people on the street)
  cheap blocks are rebuilt cheap (taller, more homes) and full ones are not refitted up. A
  busy town rebuilds a few a day (2 + one per 200 buildings, at most 6; densify tries only uses
  in demand, so homes nobody needs no longer crowd out the shops). Heights are capped only by the land
  density and the neighbours, the city's and a district's height limits, a vertiport's
  clearance and a billionaire's NIMBY; rents are kept low only by a district's look (Kowloon
  stacks). Supertalls and megatalls still go up through the skyline league where the land is
  worth 0.6+ and the density asks for nine floors or more. Stats: `EstateStats::
  assemblies_total`, `assembled_lots_total`, `redensified_total`, `foreclosures_total`.
  New buildings are capped at two floors plus one per ten neighbouring floors within 150 m,
  so high-rises appear only where the block is already dense; the land market below caps
  them again by pressure.
  [r46-estates] *Housing estates*: in the Hong Kong and Chinese looks, on luxury streets and in
  suburbs a developer lays out 4 to 12 plots side by side anew and puts the same building on every
  one, a few at a time, from the money its homes bring in before they are built; it can run out.
  Within limits by district and city, open ground first: `housing_estates.md`.
- **The land market** (`nd_sim::estate`, `world/estate/`, [land]). *Pressure*: every hour
  (:13) each 64 m cell counts the people present (walkers twice: they are also moving
  through) and the cars in it, folded into a running average (half a day to rise, two days
  to fall; an old save's cold grid takes its first sample outright). [pt-growth] *Foot
  traffic*: the same hour counts everyone out on foot (walking or cycling, at a stop, on a
  bench, loitering; sightseeing visitors; not the homeless at their camps) into
  `Pressure::foot`, smoothed over days (a day and a half to rise, four to fall). The *land
  density* is the pressure plus twice the foot traffic (`Pressure::density_at`,
  `World::land_density_at`): what the floors follow, what the Land density map layer shows
  (a log heat map per 64 m cell, quiet suburb to busy downtown) and what the inspector's
  estate line and the API (`land_density`, `foot_traffic`) report. *Mobility* per cell,
  daily: 0.8 + 0.5 x transit (bus stops within 300 m, a station or metro entrance within
  600 m) - 0.6 x the share of cars standing, clamped 0.5..1.5. A lot's pressure floors are
  2 + (pressure - 4) / 2.5 x mobility (2..40), so height follows how well the city moves
  people; `height_cap` is the lesser of that and the neighbour rule plus five floors. A new
  game is low almost everywhere. Cheap homes on land held to two floors are one storey
  (shacks, trailer parks, huts) with six homes, as many as the walk-up they replace.
  *Prices and buyouts*: every building has a sale price (land at 25 + 400 x value per m²,
  the structure by homes and jobs, tier and condition, a year of a business's recent profit
  as goodwill; mansions x3). Daily, developers (a handful of fictional firms) buy the most
  pressed low buildings (pressure floors at least twice the height and three more) while
  demand for the use is over 0.2, a few a day (1 + buildings/400, at most 4), only when the
  new building is worth 1.2 x the price: residents move out with a memory, a business
  closes, and the existing redevelopment (demolition, then construction) builds bigger.
  *Owners*: `Building::plot.owner` names an `Owner` (a firm, a developer, a household, a
  billionaire) with its properties; none means an independent owner. Selecting a building
  outlines everything its owner holds (`World::owned_with`). *Firms grow* (generic trigger
  `World::wants_to_expand`: open six days, the last three days' takings over 1.1 x costs,
  cash for the move, mostly staffed; two a day at a 20% roll): taxi companies, bakeries
  (pizza) and tow yards open branches on vacant lots of their use as far as can be (450 m at
  least) from the firm's other properties; other kinds buy the plot next door (two for oil
  and farms), even landlocked backland, vacant first then cheapest, and rebuild across them
  (`estate::expansion_form`: hotels as mega hotels, galleries as museums, the rest as a
  bigger building of their kind; oil fields are one field over every plot). Plots stay
  lots for zoning and each names the building (`plot.extra_lots`); a built neighbour is
  demolished first and joins when its rubble is gone (`EstateMarket::reserved`). A merge
  is refused unless the plots make a compact block (hull within 6% of their area); the
  renderer draws the building on `World::footprint`, the merged outline. [r12-odd-lots] A shop
  or place to go out on a site over 2.5 times its use's lot area whose style leaves most of it
  bare (everything over 2.5 m covering under a fifth: a bar or shack in a yard of paving) is
  drawn on a plot of its use's size at the street (`buildings::grounds::front_plot`: two lot
  widths of frontage round its way in, a lot's depth or more), the rest laid out as grounds
  (`grounds::draw`): a lawn with trees, a path back from the building with benches, on the
  water a promenade along the shore with a rail, benches and lamps; rough grass and weeds on
  cheap land. Forms, landmarks, car parks, plants, stations, docks, malls and the water trades
  keep their whole site; nothing changes in the sim. Built lots' gravel floors lie on the
  building's pad (`render/lots.rs`), not lifted onto the ground vertex by vertex (a street-side
  vertex at pavement height tilted a triangle of gravel up through the yard). Rebuilds carry
  extras; a building's removal frees them. *McMansions*: at most one a day (30% roll), one
  per six households earning 220+, on two touching residential plots in a block held to
  three floors on land worth 0.45+, bought by the richest such household, which moves in;
  owner-occupied homes pay no rent. *The super-elite* (fictional people only, named by the
  town's own generator): rare (5% a day, more with each one already here) and only with
  extreme disparity (900+ people, Gini 0.40+, the top twentieth earning 3.5x the median),
  one per 2,500 people, at most six. A local high earner made rich, or a visitor who stays
  (put up in the best free home meanwhile), worth 1-45 billion, buys two to four touching
  residential plots (1,400 m² at least) where pressure is under max(4, 0.3 x the town's
  median), with no nuisance or fouled ground, no works or nightlife within 160 m and little
  built round it; land value counts, parks hardly, other mansions within 650 m draw them.
  Also one or two other homes, one to three businesses and two to six supercars
  (`Class::Elite` above the three income classes; class counts and the Gini are unchanged).
  The finished mansion starts a NIMBY pull: land value +0.22 fading 4% a day within 200 m
  (260 at most), nothing redeveloped taller than three floors there, and up to two cheap
  homes a day priced out (rebuilt middle tier), six per mansion at most. *Convoys*: when a
  billionaire drives (never the bus or a bike), black escort SUVs (2 + 3 x log40 of their
  billions, 2..5) spawn on their tail and the richest (20 billion+) gets a police car ahead;
  escorts take the boss's driving style, follow every change of course and leave at the end
  of the run. Guards (one per escort car) walk round them on foot and stand at the kerb for
  an hour where the convoy stopped (drawn by `render/convoys.rs`).
  *Relocation* (`world/relocate.rs`): a business bought out of its building (road works through
  it, a city building on its lot, a developer's rebuild, a neighbour's expansion, a mansion) is
  packed up first (`EstateMarket::moving`: cash, books, stock, owner, staff). The next development
  round moves it to the nearest vacant lot of its land use within 1.5 km with at least half its
  ground, if it can pay 200 + 20 a job: same name, same owner, a building site that reopens with
  its old staff hired back if they are still out of work; "moved from ..." in the inspector and a
  news line. It looks for two days, then is gone. Kinds tied to their ground (farms, wells,
  fishing, marinas) and parking, taxi yards and cargo hubs close as before.
  *The well-off invest* (`world/rich.rs`): daily (35% roll) the richest household earning 220+ a
  day with 1,000 in the bank, not a billionaire's, buys in its top earner's name a business in
  profit (if it owns none) or else a second home in a middle or high block of up to 24 homes,
  putting 30% of its cash down; at most one property per 220 of daily income (four at most).
  *Garages*: a finished mansion takes the billionaire's supercars beyond the one they drive, a
  McMansion a second car, as real cars in the house's own spaces (`OwnedCar::spare`), never driven,
  sold when the owner is gone.
- **Mega-corps** (`nd_sim::corp`, `world/corp.rs`, [megacorp]). *Growing into one*: daily (25%
  roll) the biggest company (an owner record of a firm or a founder, or a lone business) whose
  holdings take 9,000 a day (last three days' average), employ 30 and number two (or twice the
  takings and staff in one building) becomes a mega-corp, in a town of 600 people or more, one
  per 3,000 people, four at most. It gets a coined fictional name (two syllables nobody trades
  under and a sector word), a brand colour (12, a free one first) and a logo: a shape (circle,
  ring, hexagon, diamond, triangle, square, chevron) and its initial. [r17-logos] The renderer,
  the trucks and the UI all draw one vector mark made from those three (`nd_procgen::logo`:
  `Mark::corp`, `design`): one of fourteen families (a neon outline round the initial, a solid
  badge with it cut out, an orbit, a starburst, a striped sun, chevrons, linked rings, a
  pinwheel, a big letterform, a dot grid, waves, an isometric cube, a split disc, broadcast
  arcs) with its counts, angles and proportions from the seed and an accent colour, drawn as
  flat smooth meshes of light (the old 11x11 pixel mark `Brand::logo_bitmap` is kept for the
  API's `logo` rows). Chains and local businesses get a mark the same way from their trading
  name (`Mark::local`; the branch number dropped, so every branch matches) on their shop signs
  (logo and wordmark in the stroke font `nd_procgen::logo_font`). *Ads*: billboards and LED
  screens (`parts::led_screen`, `billboard`) show ads for real companies in town
  (`nd_procgen::ads::ads_for`: often the building's own business, then mega-corps, chains and
  other businesses by the seed): each ad a frame with the logo and name (and slogan line), a
  wide screen a second slogan frame; up to four frames are drawn into the Glow mesh marked with
  a negative vertex alpha (`ads::ad_alpha`: frame, frames, phase), tagged `uv.x = -4 - code` by
  `render/lights.rs tag_windows`, and the window-lights shader shows one at a time, 5 s each on
  a real-time clock (`clock.z`, quarter-second steps), screens out of step by their phase. No
  mesh is rebuilt and no draw call added; previews draw the first frame only. *Signs*: a style's sign boards
  (`parts::sign_board`) spell the building's business (its mark and trading name, `Ctx::own`)
  or a trade word in neon (`sign_word`: NOODLES, PHARMACY, OPEN 24H, ...; works words in
  industry), and hanging signs (`vertical_sign`) stack a word a letter a cell; both were rows
  of lit blocks. Shop signs over let units (`shopfronts`) carry the tenant's logo and name.
  *Its day*: it skims 40% of each holding's profit (a till keeps 500) into its purse, pays
  the player's levy and [r15-money] its bank (0.03% interest a day on its debt and 0.5% of the debt
  paid back, out of its cash; unpaid interest is added to the debt); with no HQ it buys the dearest, most pressed commercial plots downtown it
  can assemble (up to four touching, 1,200 m², low-rises against it bought in; floors held to 30 m² of site a floor, no headquarters that day where none of the best sites can assemble its ring: [r25-tall]) and raises a tower there (pressure floors + 10,
  18..40 floors; hook for feat/supertall: order it as a league tower when the city's height
  limit allows). It buys up to three things a day nearest its HQ *by road* (one Dijkstra per HQ,
  cached against the road network's version): businesses in profit (over their last three days) of any kind (a kind it does
  not own counts as 30% nearer, so it spreads into every industry), blocks of homes for its staff
  while it has under 0.6 homes a head, and vacant land of any zoning (a branded office, shop,
  hotel, bar or works on it, a kind it lacks first; at most one buy in four is land).
  [r15-money] Every buy is paid in full to the independent landlords who held it: a 10% deposit
  out of its cash (`DEPOSIT_SHARE`; and $400 over it) and a real bank loan for the rest
  (`MegaCorp::debt`), allowed only while its debt stays under 60 days of its holdings' takings
  (`LOAN_LIMIT_DAYS`; at the limit the repayments take about a third of them); a corp at its limit
  waits. Its HQ and mega-block are paid the same way (to the sellers and builders out of town); a
  corp over its limit starts no mega-block. Staff move into its housing (six households a day, nearest their work)
  and pay 30% less rent. *Balance*: the player caps how much of the town's ordinary buildings
  one corp may own (8% by default, 2-25%, at least four) and sets a levy (0-20% of its daily
  takings, booked as business tax) or bans new corps (City Data › Economy › Corporations); a
  corp over the cap sells its newest holdings, two a day, never the HQ. Its holdings are off the
  market (developers, the rich and billionaires leave them alone). *On the map*: a lit rooftop
  sign with the logo on every holding, a facade banner on the taller ones, a smaller banner on
  staff housing, and on the HQ (a twist or slab tower) two bands of light, a screen wall with the
  logo on all four sides and a spire; its lorries and vans wear a dark brand-tinted livery with
  the logo lit on the box (`Livery::Corp`). The inspector shows the owner corp with its logo.
- **Universities** (`ServiceKind::University`, `world/campus.rs`). Placed under Services
  (community college, university, institute of technology; 825 m² at least): a stone hall with a
  portico, a clock tower and a lawn quad. It founds a campus (`OwnerKind::University`, a crest
  in a free colour). Daily it enrols the town's 18-24 year olds (about two in three, nearest
  first) up to its places (120/320/800), takes 6 a day tuition, lets students arrive from out of
  town into free dorm rooms (four a day), claims parks within 336 m as campus plaza (flags in
  its colour, the crest at the gate, coloured paving bands) and, every other day, grows one
  annex within 420 m: a first dorm (a block of homes nearby bought as it stands, else a new one
  on the nearest plot, bought and cleared if need be), then administration offices, a sports
  centre, a theatre and a frat house, then dorms until 35% of its places are housed and more
  frats, up to 4/7/12 annexes by tier. [pt-growth] The campus grows outward from what it has:
  a plot next door to the hall or an annex (a shared edge, or corners within 10.5 m across a
  path or zone gap) comes first, vacant before built (a house next door before an empty plot
  across the road), then the nearest plot to any campus building, all within the reach. Dorm rooms are let only to students (45% off the rent).
  Offices, theatre and sports centre are the campus's own (special: never sold or rebuilt).
  *Students* go to class at 09:00 and stay till 15:00; at 20:30 about a third go out to a bar,
  a pizza place or the campus theatre within 600 m. Pizza places, cafés (bakeries) and bookshops
  (gadget shops) near campus see 0.05 walk-ins an hour per student (full at the gate, none at
  600 m), and a new shop or bar within 420 m of a campus with 20 students opens as a pizza
  place or a bar half the time.
- **Schools and families** [megacorp]: a household with children takes a home a school covers
  (coverage 0.3+) when one of its tier is free, and a family living out of reach of any school
  moves to a covered home of its tier or better (12% a day, while the town has a school); the
  childless choose as before. A school's land value lift follows its staffing (x0.8 empty to
  x1.2 full).
- **Railway** (`RoadKind::Rail`, `nd_sim::rail`): track is a third kind of way in the road
  network: single track 4.8 m wide, or double track (`Segment::tracks`, one track each way 4 m apart, in
  the same strip of land) [r41-rail]. A trunk line, double track in a new city, crosses the map 480 m south
  of the center from the start, edge to edge and on out of sight; the player lays branches off it with the
  Road tool's Rail preset. Track ends snap only to track and road ends never snap to track; a track
  crossing a street shares a node, which renders as a level crossing: right where the two lines
  cross, and neither bends for it (`RoadNetwork::line_with_crossings`). Cars stop clear of the track
  however the street curves up to it (`level_crossing::stop_place`), with the stop line, posts and
  barriers along the curve. Track cuts a
  corridor out of parcels but never fronts them, carries no lanes or pavements, and
  walkers' and drivers' searches ignore it. Stations and freight yards are pieces
  (`rail::Facility`), as in Cities Skylines: a footprint with a stretch of track along
  one side and a stretch of street along the other. They go anywhere, with no zone or
  lot needed. Set down within 40 m of track the piece aligns to it and fuses its rail
  side onto it; set down by a street it fuses its road side; otherwise connector stubs
  (a 1+1 street, a length of track, each reaching 24 m past the footprint) are laid as
  plan gestures so roads and track can be snapped onto their ends. The footprint
  becomes a lot of its own (zoned lots under it give way) so the building, trains,
  riders and lorries work as for any lot; the platform or apron is laid along the rail
  side (`RailLink`). Nothing runs until the rail side reaches an end of the railway and
  the street side reaches the city's roads (`RailLink::works`), recomputed on every
  rebuild; unjoined connectors show red in the Rail tool and the inspector says which
  side is missing. [dock-access] No road is needed to place one. A passenger station whose
  track is joined but whose street is not is a halt (`World::halts`): passenger trains call
  and stand their time, nobody gets on or off, it hires nobody. "The roads" are a road
  component holding zoned lots or reaching off the map (`World::drive_networks`); on foot it is the
  walk graph (`World::city_walks`), so a path through a park's walks joins a station or a pier. The
  free ends of an unjoined street stub carry an amber "connect a road here" ring and label
  (`nd_app::stub_marks`), and the inspector, the Build tool's hover card and the alerts say so. Track drawn by the player is eased when built: ends joining existing
  track leave or arrive along it through a 60 m turnout, corners are rounded to a 120 m
  radius, long legs stay straight, so there are no right angles or square forks.
  Trains run from one end of the line to the other, calling at every facility in order
  (west to east on single track; on double track passenger trains run both ways, each on
  its own track); a dead-end spur is run to the last platform and back. Single-track branches
  have no passing loops, so one train holds the branch at a time: others wait at the
  switch, and no new train is dispatched while one is waiting. Passenger trains come
  every two hours of clock from 05:00 to 23:00 when a station exists; freight trains
  every three hours when a yard has goods waiting, or six regardless (and an extra one 45
  minutes after the last when goods were left behind: more than a full train waiting, or an
  order that already missed one). People take the train for trips over 500 m
  between two stations within 240 m of each end (`TransitLeg::Rail`), pay a fare, and
  newcomers mostly arrive by train when a station exists. With a freight yard, imports
  come by rail at 80% of the price; exports earn 20% more. [freight] The goods really ride the
  trains: an order waits out of town (`Rail::orders`, saved) until the next freight train is
  made up at the west edge of the map; its orders for the yards it calls at are loaded there,
  oldest first, into wagons of 50 units (5 to 12 wagons, enough for what waits; an order that does
  not fit waits for the next train, but an empty train always takes the first, so even a 400-unit
  order leaves). They ride in on it, come off at their yard and go on by lorry (or straight into a
  cargo hub on the siding). At each yard the train then takes on the exports from the apron, as
  much as its wagons have room for. The train inspector's manifest is what is aboard: loads with
  their yard and buyer, wagons, units aboard of capacity. A train taken off by a rebuild, or run
  out of town with goods for a yard that went, puts them back in the queue (by road when the yard
  no longer works). Trains are saved where they are, with their riders and goods [r44-tidy] (a save
  from before that puts the goods aboard back into the queue). Orders
  for a yard that stops working, when no freight has run for two headways, or after twelve hours
  waiting come by road from the edge instead. Older saves' orders waiting at yards move to the
  queue on load. Stations lift land value, yards lower it. [r23-trains] A train never turns round in its own
  length: where its route doubles back (a dead-end spur, or a branch left against the way it goes next)
  it stands, the driver changes ends (`rail::TURN_SECONDS`, 4 game minutes) and the last vehicle leads
  (`rail::Turn`; `Train::s` is always the leading end). Off a branch that faces away from where the train
  goes next, the route runs on past the switch along the trunk for the train's length and 15 m and back,
  so the train is propelled clear of the switch before it reverses, and it leaves town locomotive first;
  trains for the same branch hold `rail::SHUNT_CLEAR` + 20 m short of the switch. A shunt's stretch of
  trunk is a block reservation (`Rail::reserve_shunts`): granted only while no other train stands on it,
  kept until the shunting train's tail is clear; until then the train waits with its head clear of that
  track (`Shunt::wait`). Other trains stop at a signal short of a reserved shunt (`Rail::shunt_hold`),
  never on it, and the shunting train never waits for the trains it holds; a train running the same
way ahead of it on its approach is neither held nor ignored (`Rail::leads_on_approach`). A route whose reversal would
  not retrace the track (a sharp switch with no room to run on) is refused (`rail::folds_retrace`,
  counted in `RailStats::routes_refused`). The switch lock is per branch
  (`Rail::branch_busy_for`: trains sharing a node off the trunk). A yard call is worked by two gantry
  cranes (three for a train longer than the runway, `rail::cranes_for`), each taking its stretch of the
  train, one box at a time at 1.75 game minutes a move (34 an hour, the top of a rail gantry's 25-35);
  an import off and an export on go as a dual cycle (no empty trip, each at 3/4 of a move), with 5
  minutes standing before and after (`rail::yard_plan`, `rail::yard_call_seconds`); the renderer moves
  each box between its wagon and its own place in the yard's stack on the same plan. The goods are the
  yard's (or on a lorry) as the train draws up.
- **Buses** (`nd_sim::transit`): the player draws lines and places a depot; without a
  depot no bus runs. A line is a loop of stops on streets; a click snaps to the nearest
  street and the stop sits on the kerb of the side clicked, so buses driving that way
  serve it (the two sides of a street are two stops). [r42-transit] Where the bus would drive
  150 m further to that curb than to the one across the street, the stop goes across, on the side
  the line drives (`World::stop_for_line`; the line's first stop too, once the second gives it a
  direction); a stop dragged to a curb stays there. A bus goes around the block to face the other
  way and never turns back while there is any other way, except at the two ends of a two-way line
  where that saves it 800 m (`LaneNetwork::find_end_leg`, `BUS_TURN_SAVES`): it turns at the
  nearest lights or dead end, or in the street at its stop, instead of driving to the edge of the
  map. Each leg is a lane route between
  consecutive stops; legs with no road are flagged and the line does not run. Buses are
  cars of the traffic model with a `Bus` state: 12 m long, so following cars keep a
  longer gap, and a `hold` that keeps them standing at a stop for 18 traffic seconds
  while riders get off and on. From 05:30 depots send out one bus every few ticks until
  every line has the buses it asked for (ten per depot); from 23:30 buses finish the
  loop and drive back to the depot. A bus reaching a stop is rerouted in place to the
  next stop, so it never leaves the road. People without a bike take the bus for trips
  over 160 m when a line has a stop within 110 m of both ends and walking the two ends
  saves real distance: they walk to the stop, wait (`Activity::Waiting`, visible),
  board when their line's bus dwells there (`Activity::Riding`, carried with the bus),
  pay a fare into the treasury, alight at their stop and walk the last leg. Riders who
  wait three hours of clock walk instead. Buses cost upkeep per day and depots too.
  Editing: stops can be added, dragged, deleted; buses per line set; lines deleted (the
  buses are taken off and riders stranded on the kerb). Roads changing re-snap the stops
  or drop them.
- **Bus lanes** [r42-transit] (`world/bus_lanes.rs`, `Lane::bus`): the player gives a street (as
  drawn, `World::bus_lanes`) or all the streets a line drives a bus lane: the curb lane each way
  that has two lanes or more, for $9 a meter. Buses and lights and sirens drive it. For anyone else
  a route search weighs its meters three times (`BUS_LANE_WEIGHT`) and a driver moves over into it
  only for the last 52 m before a right turn or a stop at the curb. On a two-lane approach the other
  lane then always goes straight on as well as left (`LaneNetwork::own_arrows`). Drawn with the lane
  arrows (`street::lane_arrows`) along the whole run of street, around its bends and from stop line
  to stop line as the other lane lines: red surfacing worn along the wheel paths, a solid line that
  breaks up before a junction, BUS LANE lettered every 85 m.
  A street with a block bulldozed out of it is two ways of the plan from then on; the part past the
  gap keeps the bus lane and the surface (gravel, dirt) the street had (`World::remove_road_piece`,
  and `Project::cut_from` while the cut waits to be built).
- **Services that follow their riders** [r42-transit] (`Preset::Riders`, `Timetable::for_riders`):
  each midnight every part of the day gets the headway (or the buses out) at which yesterday's runs
  and its riders' waits together cost least, `sqrt(2 x run cost / (riders a minute x $0.02))`, or
  shorter where that would leave no room, and at most twice or half what it was. Metro lines the
  player has set nothing for run so from their first midnight; any other line can be given the
  preset. Ferries are never switched by themselves: a pier takes one boat at a time, and with every
  terminal's extra boats bound for the busiest one, its own could not leave (Blas Islands: ten
  sailings a day down to one). That waits for piers with room for every boat that calls.
- **Subway** (`nd_sim::subway`, `world/subway.rs`): the Cities: Skylines metro. A station is a
  lot taken by the city (any land use, 120 m² or more, 160 m from the next station; 15,000 to build,
  140 a day): at street level only its entrance shows, a plaza with a stairwell under an arched glass
  canopy and a pylon with the lit M (`buildings::subway::metro_entrance`); its platform lies 16 m down
  under the lot's middle. Stations are placed first (Build window, Transit, Metro, Metro station);
  the metro line tool (Transit, Metro lines; the Transit tool's Metro mode) or the `subway` /
  `metro_line` API lays a line through stations in order: one polyline of twin bores that ignores
  the street grid, laid with the
  railway's easing (`rail::smooth_track`) with a 90 m straight through every platform so a bend
  never pulls the tunnel off a station; 22 per metre to bore, 90 per km a day to run. Tunnels are
  not in the road network on purpose: track there would join the railway's searches, become entry
  points for intercity trains and make every edit rebuild parcels and lanes. Trains are the
  railway's own `Train` records (poses, stops, riders) in a map of their own, saved [r44-tidy]: every
  `headway` minutes (default 10, 4..60) from 05:00 to midnight a four-car set leaves each terminus,
  runs at 22 m/s, stands 16 s at every platform and is gone at the far end (each run costs 2.5). Riders: a
  trip of 420 m or more with an entrance within 500 m of each end (650 m for the Central Station)
  on one line, or [r42-transit] on two that meet at a station (`Subway::plan_transfer`: a fare each),
  and walks that save real distance (`Subway::plan_trip`) is an
  option in the mode choice (`TripMode::Subway`: the walks, two minutes of stairs, half a headway,
  the ride and its dwells; fare 2.5; the crowd-shy mind it a little less than the bus). They walk
  to the entrance, wait on the platform (shown at the entrance), board a train going their way
  (`Activity::OnMetro`, hidden underground), pay into the treasury (ledger "subway fares"), get off
  at their station and walk on. A station pulled down drops out of its lines (the tunnel is re-laid
  through the rest; a line left with one station closes) and its waiting riders go on foot. Land
  value: +0.16 within 240 m of an entrance. Upkeep (stations, tunnels, runs) is booked at midnight
  under "subway upkeep". The Underground view draws the bores with track and a lit strip in the
  line's colour, island platforms, the shafts up to the entrances and the trains
  (`nd_procgen::metro`, `render/subway.rs`); City Data's Services › Transit and the inspector show lines,
  timetables and boardings per station.
  - **Loops** (`MetroLine::looped`): a line closed back on its first station (three stations or
    more; `add_metro_line` takes the first station again at the end as a loop). Its tunnel
    (`subway::lay_loop_tunnel`) wraps round with the same platform straights and ends where it
    starts; every run goes the whole way round, one each way from the first station on the
    headway, so every pair of stations is served one way or the other (`MetroLine::serves` by
    call position; the first station is the first call and the last). Rides are timed the short
    way round. A loop that loses stations down to two runs end to end.
  - **Drawing a line station to station** (`metro_ux.rs`, `tools::metro_click`, the pure
    `subway::MetroDraft`): picking Metro lines switches the map to the Metro layer (below; leaving
    the tool puts back the layer before). A click on a station (its lot, or within 75 m of its
    platform or entrance: `World::metro_station_at`) adds it and the tunnel to it is drawn white
    (`World::metro_draft_preview` lays it as it will be laid); the station under the pointer
    previews the next leg in green (red when it would be refused) and off a station a dashed lead
    follows the pointer. The first station again closes a loop; Enter or the panel's Finish lays
    the line; a right-click or Backspace takes back the last stop (a closed loop opens first); Esc
    cancels. A click that misses every station does nothing but say so, and with fewer than two
    stations the panel says to place them first (with a button that picks Metro station).
    `World::metro_draft_add` refuses, with the reason in the status line: the last stop again, a
    station already on the line, a loop of two, and a stop whose tunnel the treasury could not pay
    for. Tunnels are bored straight under everything (streets, water, road tunnels, which they
    pass below), so any two stations connect and the line digs its own tunnel as it always did:
    there is no "no tunnel path" case to refuse or offer to dig, only the cost, shown up front.
    The Metro line panel lists the four steps with the current one lit and the line so far: its
    stations, stops, length, round trip (end to end and back, or once round a loop: running at
    22 m/s plus 16 s per call), trains out at once at the headway, the tunnel's cost against the
    treasury and the running cost a day (`subway::preview`).
- **Cable cars** (`nd_sim::cable`, `world/cable.rs`, `render/cable.rs`, `cable_ux.rs`): aerial
  ropeways the player draws station to station in straight spans (Build window, Transit, Cable car;
  the Transit tool's Cable car mode; the `cable` API). Two kinds (`CableKind`):
  - **gondola**: a loop of 10-seat cabins on a moving rope (6 m/s), 42 m apart by default (the
    player sets the cabins, 24..160 m apart): a cabin every couple of minutes each way, some 400
    seats an hour each way, waits of a minute. Spans up to 380 m between supports, pylons 12..58 m,
    climbs up to 45 degrees, up to 8 stations and 6 km; it may turn at a station (an angle station,
    not more than 120 degrees). Fare 3. Station 16,000 (150 a day with its 4 staff), rope 26/m and
    110/km a day, a pylon 2,200 plus 70 a metre, a cabin 2 a day.
  - **aerial tramway**: two 100-seat cabins on their own track ropes, one up while the other comes
    down (12 m/s, eased in and out, 28 s at each station), between two stations only. Spans up to
    2.1 km (across a lake, up a cliff), pylons 18..96 m, climbs to 56 degrees, up to 3.6 km. Riders
    wait for their cabin (a run each way every round trip). Fare 4. Station 26,000 (220 a day, 6
    staff), rope 38/m, a pylon 9,000 plus 160 a metre, a cabin 60 a day.

  **Stations** (`World::cable_station_site`): a click on a lot with a building 14 m or taller puts
  the station on its roof (the building stays and keeps its use; riders take its lifts from its
  door; the platform is half a metre over the roof); a lower building is bought out (`take_over_lot`)
  and the lot becomes the station's (a `Building` with `cable` set: drawn as a paved plaza, style
  `CableStation`, with the station's staff as its jobs); a park keeps its park and the station
  stands in it; open ground (a hillside, a bank) takes one if a way people walk is within 90 m (its
  entrance is that walk node). Never on a road or in the water, 55 m from another station; a click
  on or by a station uses it (lines share stations). `SiteWant` lets the player ask for the ground
  or a roof. Bulldozing a station's building (or the roof under it) closes its lines.

  **Pylons** (`cable::lay_line`, `lay_span`): each span between two stations is sampled every 4 m
  for what stands highest below it (`Terrain::top`: the ground, the water, a road or the railway
  deck, the buildings on the lots it crosses at their height). The rope hangs from each support to
  the next as a parabola dipping `sag` (3 % gondola, 4.5 % tramway) of the span at mid-span, and the
  cabin floor (`hanger` below the rope: 4.6 m, 7.4 m) must clear what is below by 4 m (roofs), 5 m
  (a lorry on a road), 6 m (trees on open ground) or 9 m (masts on the water), rising to that over
  the first 45 m past a station mouth (cabins leave low over the station forecourt and climb; never
  into a roof). The rope at a station is the platform plus the hanger. The pylons are
  the cheapest way along the span: every place a pylon may stand (every 5 m; 15 m for a tramway) at
  ten heights, from as low as what is at its foot allows to the tallest it may be; a shortest path
  from station to station over the pairs of supports the rope hangs clear between (at most
  `max_span` apart, 45 m between pylons, not too steep), each pylon costing 120 plus 10 per metre of
  height (few, low pylons); then each pylon lowered as far as its neighbours let it. A pylon may
  not stand in the water, on a road or the railway, on a lot with a building, or within 24 m of a
  station. Over open ground that is a pylon of some 17-22 m every 300-380 m; over a tall block the
  pylons either side rise to clear it. Refused with
  the reason: "no pylon can stand between 120 m and 500 m out of Summit (water)" (a tramway spans
  further, or add a station), "clearing Tower Row Plaza 230 m out of Lookout needs a pylon 74 m tall
  (a gondola pylon is at most 58 m): put a station on a roof or a hill, or go round it", "the climb
  ... is too steep", stations under 110 m apart, a tramway with three stations, a line turning back
  on itself, too long, or a treasury that cannot pay. The line keeps its supports (`Support`: where,
  ground, rope height, station or pylon), so the sim, the renderer and the API agree. While a line
  stands, buildings may grow under it only as tall as its cabins clear (`World::height_limit_at`
  reads `CableWays::corridor`, per lot).

  **Running** (`World::step_cable`, pure motion in `CableLine::cabin_pose`): a line runs from
  `open` to `close` (06:00..23:00 by default, the player sets them), and its rope keeps going past
  closing until the last rider is off. A gondola's cabins are spaced evenly round a virtual loop
  (`loop_layout`: round the first station's bullwheel, out along every span and through every
  station, round the last, back), a station counting as the rope metres of the 20 s a cabin crawls
  through it (so cabins bunch up in the stations as real detached cabins do). A cabin reaching the
  middle of a station sets down its riders for there (and everyone at a terminal) and takes on
  riders waiting there going its way, up to its seats; the rest wait for the next. A tramway's two
  cabins are half a cycle apart; arriving, everyone gets off; while it stands, riders board. Cabin
  places are a pure function of the line and `phase` (saved); who is aboard which cabin is saved
  too ([r44-tidy]; riders of an older save are set down at the nearest station of their line).
  Riders ride along (`Activity::OnCable`, hidden), waiting riders stand inside the station
  (`Citizen::in_cable_station`, not drawn), and a rider who gives up (three hours, or the line
  closed for 15 minutes) comes down to the entrance and goes another way.

  **Riders** (`TripMode::Cable`, `TransitLeg::Cable`, `World::cable_option`): a trip of 260 m or more
  with a station within 340 m of each end on one line, the walks saving real distance
  (`CableWays::plan_trip`, no transfers), open when they get there and still running for the ride:
  the walks, a minute and a half of stairs and lift, the expected wait (half the gap between cabins,
  plus a full cabin's worth for every ten in the queue already), the ride (the rope plus the crawl
  through each station). The crowd matters little in a gondola's own cabin; the view pleases the
  curious (`scenic`) and the drop worries the cautious. Where a cable ride is on offer the other
  ways are reckoned for the lie of the land (`World::cable_reprice`): when the straight line crosses
  water the walk, ride and drive take the real way round (the walk network's route, up to four
  times), and the climb to a higher end costs walkers eight metres on the flat per metre up (bikers
  ten), so a gondola across a river or up a hill beats the streets that go round. Fares go to the
  treasury under "bus fares" (as ferries do) by line; upkeep (stations with their staff, rope, cabins)
  at midnight under "transit upkeep", as one item. Each line counts riders, the seats that passed
  through stations and the seats taken (capacity used), the riders full cabins left behind, its
  hourly timeline (boarded, waits, waiting, aboard: the inspector's mean wait), sightseers. Trip
  tallies per mode have nine slots now (`vehicle::MODE_SLOTS`); a save with eight still loads
  (`vehicle::de_slots`).

  **The city round it**: a station lifts land value by 0.08 within 200 m (the transit channel) and
  hums a little next door (a nuisance of 0.03 within 45 m); a station 20 m or more above the town's
  median ground has the view, up to 0.08 more within 160 m (`World::splat_cable`). A line's
  `scenic` (0..1: how high it rides over the ground, how much is over water, a summit above the
  rest) of 0.2 or more makes it a sight (`AttractionKind::CableCar`, pull 2 + 10 x scenic): visitors
  go to its top station and ride it for the view (the fare there and back, `cable_sightseer`).
  People in the same cabin may get talking (`Setting::Transit`).

  **Drawing** (`render/cable.rs`): station halls (a concrete deck at the platform, on a ticket hall
  down to the street or the slope, or on the roof with a lift tower; steel posts and glass sides; a
  gable roof over the rope; a neon band in the line's colour; lit platform edges; at a terminal the
  drive house over the bullwheel and a gondola's tension tower), lattice pylons sized to their
  height (four tapering legs, X-bracing panel by panel, a crossarm with a sheave train under each
  rope, a ladder; red warning lights blinking on the crossarm and half way up any pylon over 30 m),
  the ropes sagging span by span (a tramway's track ropes in pairs over the haul rope), and the
  cabins: painted in the line's colour with a band of lit windows (the glow material: warm at
  night), a steel roof and a hanger up to the grip (a tramway's cabin hangs from a carriage on the
  track ropes). One mesh per surface per kind and colour shared by every cabin (instanced batches);
  each cabin is a parent transform posed every frame between ticks, swinging a little in the wind
  and pitching as it slows through a station, not drawn beyond 2.6 km of the camera; bullwheels turn
  while the rope runs. The static parts are rebuilt only when a line or station changes.

  **The tool** (`cable_ux.rs`): each click is a stop (a station there is used; elsewhere what a
  station would be is shown under the pointer, green or red with the reason, before the click); the
  line is laid as it is drawn and shown over the city as it will stand (the rope span by span,
  every pylon, white, red when refused). The Cable car line panel: gondola or tramway; where new
  stations go (auto, ground, roof); the steps; length, stations (new), pylons and the tallest, how
  high it rides, the ride, a cabin every so many minutes, capacity an hour, cost and upkeep, how
  scenic; the refusal; Build, Undo stop, Cancel (Enter builds, a right click or Backspace undoes,
  Esc cancels). Then every line's card (riders today and yesterday, waiting, aboard, mean wait,
  capacity used, left behind; length, pylons, cabin interval, capacity, upkeep, open or closed,
  sightseers; cabins, fare and hours to set; close the line), and the card of the station last
  clicked. The inspector shows the same station card on a station's lot or roof building.
- **Central Station** (`RailFacility::Central`): the grand terminus, a 150 by 64 m rail piece
  placed like a station (Buildings > Rail or Transit, or the Rail tool), one per city, 120,000 to
  build and 1,100 a day, 60 jobs. It is a passenger station on the intercity line (a 120 m platform,
  extended along the straight the track runs, so a trunk split by crossings still gets its full
  length), a metro station (lines can start or call there) and a bus terminal (a depot). People walk
  420 m to its trains and 450 m to its metro. Land value +0.32 within 480 m and +0.2 within 200 m.
  Drawn as a hall under a barrel-vaulted glass roof on steel ribs with a magenta neon ridge, a stone
  pavilion with three lit arches, a great clock and CENTRAL in neon, a clock tower with a neon crown,
  saw-tooth bus canopies over lit bays, a metro entrance in the forecourt, a taxi rank and the
  railway station's canopied platform (`buildings::subway::central_station`, `rail::platform`).
- **Power** (`nd_sim::power`): the city runs on electricity and the player supplies it.
  Every building draws megawatts by land use, floors and tier (industry most, homes
  least, high tiers more); plants draw none. Four kinds of plant go on any lot or unzoned
  ground by a road with the Power tool (no zoning needed: see Free placement below), paid
  from the treasury: coal (120 MW per 1,000 m² of site, cheap, steady,
  a brown haze, ash on the ground and a heavy land value penalty for 360 m), solar (25 MW nameplate,
  output follows the sun and is dimmed by cloud), wind (40 MW nameplate,
  output follows the wind) and nuclear (400 MW per 1,500 m², steady, very expensive to build and
  run, a smaller penalty for the nervous neighbours). [plant-scale] Coal, nuclear and geothermal
  plants are sized to their site in a capped range (`PowerPlantKind::size_range`: coal 600 to
  2,400 m², 72 to 288 MW; nuclear 900 to 3,000 m², 240 to 800 MW; geothermal 400 to 1,600 m²),
  output, cost, upkeep and jobs alike (land-value cone and ash by the square root of the size);
  the size is fixed when built (`Building::plant_scale`; plants from older saves keep the
  standard size). A bigger site past the cap makes it no bigger: the station stands on part of it
  and the rest is coal yard. On unzoned ground free placement joins just enough parcels to reach
  the plant's minimum, never past its cap (`zoning::grow_site`). [freight] Hydro and tidal plants
  are sized the same way (70 and 60 MW per 700 m², 300 to 1,866 m²: one to eight turbine bays,
  `PowerPlantKind::turbine_bays`, three at the nameplate; hydro's output still follows the
  current), fixed when built; older plants keep the nameplate. Their meshes grow by bays: a hydro
  hall of 8 m bays (a roof generator housing, a pilaster and a penstock each), a tidal house of 7 m
  modules (a sluice gate each), the same height and depth whatever the size; the dam keeps its arch
  across the river and gains intake towers (one per two bays) and spillway gates (two to four),
  the tidal barrage a caisson per bay; on a lot too narrow for one row a second hall stands in front (`waterworks::bay_rows`, `dam::dam_parts`). The coal station is composed of
  units, not stretched (`buildings::power::coal_layout`): one to four black boiler houses with
  orange-lit slits, each with its own smokestack of its own height, a start-up stack, a tall
  common stack and cooling towers (steam) on the big ones, a turbine hall, ash filters, conveyor
  galleries and coal heaps; the renderer's plumes start at the same stacks (`coal_vents`). The
  Build hover label shows a plant's MW, cost and upkeep on the site before the click, and for
  solar and wind the Sunfield or Wind Park it would join with the combined output. Weather is a
  slow random walk of cloud and wind, stepped hourly. Each hour the supply is summed, the
  regional grid sells up to 60 MW at a price to cover any shortfall, and what is left is
  shared out highest tier first, so brownouts land on the cheap districts. A building
  below 60% power counts a dark hour: its businesses produce proportionally less, its
  windows go dark, the people inside lose mood and say so ("The power is out again."),
  and the inspector marks it UNDERPOWERED. Surplus and storage (`power::dispatch`, the merit order): a surplus
  first charges the grid batteries, then is sold to the regional grid up to 120 MW at 0.5 a MWh (a
  fifth of the import price; booked at midnight under the `grid export` flow), and what is left is
  curtailed (every plant turns down by the same share); a shortfall first drains the batteries, then
  is imported. Battery packs (Buildings, Power: small 20 MWh / 5 MW, medium 80 / 20, farm 240 / 80;
  `BatteryKind`) charge and discharge at 95% each way (about 90% round trip); every pack takes or
  gives the same share of its own headroom, so they fill and empty together; they work once their
  lot is clear and run in slot order, so the dispatch is deterministic. [batteries] They play the
  day's time-of-use prices by one rule (`power::PriceBands`, `dispatch_tou`): the day's 24 import
  prices (at the temperature the day's swing gives each hour) mark its six cheapest hours (cheap) and
  six dearest (dear). A surplus always charges them first. In a cheap hour they also buy from the
  regional grid, within its import line, to fill up (only if the round trip pays: cheap under
  0.9 x 0.9025 x dear). In a dear hour a shortfall drains them before anything is imported. In
  between they hold the charge for the peak and give only what the import line cannot cover
  (nobody browns out to save a charge). A flat price day falls back to the old merit order. What
  they save is booked per hour (`Dispatch::battery_savings`: imports spared at the hour's price,
  less power bought to charge them, less exports their surplus would have earned), summed per day
  (`DayRecord::battery_savings`) and split per pack by its share of the flow
  (`Battery::savings_today/yesterday`). Placing a plant or battery
  refreshes who is powered but books no hour (no money, no battery energy, no dark hour); the hour is
  booked once, on the hour. A plant does not feed the grid while the old building on its lot is
  still being cleared; solar, wind and battery yards clear it at once. Each plant kind has an air
  and noise model beside its land-value cone: CO2 per MWh (coal 0.95 t, geothermal 0.08, the rest
  0), smog at the fence (coal 1, geothermal 0.15) and noise while running (coal 68 dB(A) down to
  solar 38; batteries 40-48). `World::plant_rows` puts each plant's and battery's output, 24-hour
  mean, upkeep, cost per MWh (upkeep over the last 24 hours' energy), CO2, smog and noise in one row
  for City Data's Services › Power and the API; `nd_sim::history` keeps a per-plant record (`PlantLog`: 72
  hours of output, a battery's charge, 90 days of energy). The treasury starts at 60,000, takes 12% of
  incomes and 5% of business revenue each day (the standard rates; see Taxes), and pays plant upkeep
  and imported power.
- **Power map, outage icons and the short-of-power alert** [r18-power] (`nd_sim::world::power_map`,
  `render/power_layer.rs`, `ui/power_alert.rs`; render and UI only, the sim is unchanged).
  `World::power_map` reads the grid without touching it: every building drawing power with its
  share now (`Supply`: full at 98%+, cut back, dark under 5%), the food chain, and whether it went
  dark in the worst hour of the last 24 on the record (that hour's delivered share replayed down
  the sim's own cut-first order, `World::power_order`: food chain first, then
  the dearest tier, the biggest draw first); demand, plants, batteries, import and the shortfall
  now; how many of the last 24 hours were short; the day ahead's peak. `World::power_fits` says
  which plant kinds the map has ground for (a fast river, the sea, a free hot spot) and whether
  each helps in the evening (solar does not). The **Power** map layer (`overlay {layer: "power"}`)
  dims the city and rings every building green / amber / red by supply, a magenta second ring
  where a lit building went dark in the worst hour, a cyan ring on the food chain; every plant
  and battery stands a meter (dim post the nameplate, bright part the output now; a battery its
  charge) with a label "name · MW of MW"; the legend has the numbers. The city is one grid: every
  building is on it, so there is no reach to draw beyond the 60 MW regional line. In the main view,
  with no layer, a bolt icon (amber cut back, red struck through dark) floats over every building
  without full power, clustered in screen cells that grow as the camera pulls out (30 to 110
  points) and fading with distance (full to 700 m, half at 3.5 km, none past 6 km); hovering one
  names what it stands for; the View window's setting turns them off. When the city goes short a
  toast says how many MW and buildings, and a card at the top right stays (dismissed: until the
  city recovers or the day turns) with the worst hour, the coming peak, "Show me" (the layer),
  "Build power" (the Buildings tool) and what fits this map, with how many of each it would take.
- **Services and emergencies** (`nd_sim::services`, `world/services/`): police, fire, health,
  schools and a 911 dispatch centre, plus monuments and stadiums, placed by the player in three
  tiers (cost x0.5 / 1 / 2.2, upkeep x0.6 / 1 / 1.8, jobs half / base / double, radius x0.7 / 1 / 1.4,
  vehicles 1 / 2 / 4). Coverage is by road: a multi-source Dijkstra over street nodes from every
  station with its radius as budget; a lot is fully covered with 200 m of budget left, fading to none.
  Hourly, each building may catch fire (by tier, condition, land use, x(1 - 0.7 fire coverage)), an
  occupied one may suffer a crime (by unemployment, land value, night, x(1 - 0.75 police coverage)),
  and each citizen indoors may fall ill (by age, hunger, x(1 - 0.5 health coverage)). Someone present
  calls it in after a few minutes; the dispatcher (a worker at a dispatch centre who is at the desk:
  2 min; staffed but nobody in: 8; no centre: 20, the regional line) sends the nearest idle unit whose
  station has the crew; the vehicle is a car of the traffic model, drives over the lanes, parks on
  scene, works (engines knock fire down 0.012 a minute each; crimes 25 min, patients 12), resolves (fire
  out, arrest 75 % if quick else 40 %, patient driven to the nearest hospital with a free bed for
  6-24 h) and drives home. Unanswered crimes go unsolved after 3 h, patients recover alone after 8 h;
  unanswered fires grow, jump to buildings on touching lots (4 % x intensity per neighbour every 20 min) and burn a building down at condition 0.08,
  leaving rubble for two days. Workers near a school earn up to 12 % more; school-age children whose home a school covers go there at 07:30 until it closes at 16:00. Stations, hospitals and dispatch work three round-the-clock shifts; the sick are weighted by age (small children and the old most); a hospital stay bills the household 60, the city covering what it cannot pay. Stadiums host a game on
  30-60 % of evenings; fans within 1.6 km buy a ticket and go. Upkeep is booked at midnight under
  `service upkeep`, tickets under `tickets`. A placed special buys out whatever grew on its lot.
  [r42-hkbugs] The alerts count the stations that are open and name what helps (`World::service_fleet`,
  `ServiceFleet::fix`): the next to open, another or a higher tier, hiring only where a post is empty.
  With no crewed station of the kind but a dispatcher at a dispatch centre, a unit comes from out of
  town 45 minutes after dispatch and is billed (fire 1500, police 600, ambulance 800); with no
  dispatcher nobody asks. Arrests go to the nearest jail with room for 2-5 days; without one the
  suspect is held at a police station for 6 hours and let go early (`released_early_total`), so the
  same people offend again. `World::report_crime(kind, at, suspect, victim)` is the hook for crimes
  decided elsewhere; `Services::arrests_of`, `jail_occupancy`, `SimEvent::Arrested/Released` report
  back. Every incident keeps a record (place, crime kind, people and their roles and where they were
  taken, unit and whether it came from out of town, fee, fire damage per building), the last 500
  resolved ones on file, shown live in City Data's Services › Emergencies and by the `incidents` API command.
  Services draw from their own random stream so the rest of the simulation is not perturbed.
- **Landmark attractions** [attractions] (`nd_sim::attractions`, `world/attractions.rs`,
  `nd_procgen::buildings::attractions`): ten landmarks under Build > Attractions, one of each per
  city and one size (`ServiceKind::LANDMARKS`, `is_landmark`): an art museum (white galleries round a
  sculpture court, a stepped spiral drum ringed in neon, an LED art wall), a natural history and
  science museum (a glass barrel-vaulted hall, a planetarium dome, a sauropod skeleton and a rocket
  outside), a city history and design museum (a colonnade under a lit pediment, a clock tower, an old
  tram on show), a pleasure pier (Santa Monica style: a lit gateway ashore, a deck 60-120 m out over
  the sea on piles with lamps, string lights and food stands, and on its head a ferris wheel, a
  coaster, a carousel and an arcade), a grand city park (the high-tier park plan of the whole site:
  lakes, a bandstand, rides, fountains; a loop path with benches; a lit gate, a glass pavilion, a
  boathouse and an obelisk), a zoo (enclosures of savanna, elephants, big cats on rocks, penguins,
  bears and flamingos round a visitors' loop, an aviary dome), an observatory (domes with telescopes
  in their slits on a terrace, a ringed planet, a green beam after dark), an aquarium (a wave-roofed
  hall glowing blue, a shark on the roof, a touch pool), a botanical garden (beds and pools round a
  domed glass conservatory with vaulted wings) and an opera and concert hall (white sails over a
  glass foyer on a podium, their edges lit). **Sites**: each needs 1,500-7,000 m² (several plots;
  `ATTRACTION_AREA`): the lot clicked takes in its neighbours like a stadium (`joined_site`, up to
  48 plots for a landmark, `Placeable::join_steps`), and a landmark's site may be notched (rows of
  plots of different widths never add up to a rectangle one at a time: `grow_site_steps(concave)`,
  `make_placed_lot_concave`; the city's ground keeps its street front through later road works).
  **Rules** (`World::landmark_problem`, shown in the build hover): one per city (`World::landmark`);
  the pier only on the sea shore, the site within 14 m of the sea (not a lake or river) with open sea
  under its whole deck (`attractions::plan_pier`); the observatory only on high ground, its site 8 m
  or more above the median ground height of every lot (`World::town_median_height`,
  `rise_above_town`; the Build pane shows the rise under the pointer). **The pier's deck** is saved in
  `World::attractions.piers` and pushed onto the built ground's decks (`add_pier_decks`), so walkers
  on it stand on the boards. **Grounds**: the grand park, zoo, botanical garden and pier lay out
  walkways and benches in `Lot::park` (`attractions::plan_grounds`, after the parks are planned), so
  the walk graph joins them like a park's, citizens walk in and sit, and their gates are Path tool
  grounds of kind `Attraction`; the pier's path runs out along the deck and round the head. Museums,
  the aquarium, the observatory and the opera show a plaza's gates. **Visitors**: the town's people
  find the museums, zoo, aquarium, garden, park and pier for an afternoon out (`Intent::Visit(Park)`)
  and the opera, pier and observatory for a night out (`Visit(Entertainment)`) while open, staffed
  (a quarter of its jobs) and under capacity (`World::landmark_for_outing`); tourists see them as
  sights of their own kind (`tourism::AttractionKind::ArtMuseum..ConcertHall`, open by the landmark's
  hours) with a pull of 18-38 points (`ServiceKind::tourist_pull`, halved when unstaffed), stand on the
  pier's head or along the park's walk, and stay an hour longer. Both pay the admission at the door
  (0-16, `ServiceKind::admission`, to the treasury under `tickets`), counted in
  `World::attractions.books` (townsfolk and tourists, today and yesterday, takings). **Hours**:
  museums by day (09/10-18/19), the aquarium to 20:00, the garden 08-20, the zoo 09-18, the pier
  10-01, the park always, the observatory 14-00, the opera 17-00. **Land value**: a landmark splats
  its own channel (`Channel::Attractions`, cap 0.5, scale 0.5: one counts nearly in full, two or three
  overlapping add up to more), 0.26-0.42 over 320-540 m, times 0.55-1.0 by staffing: the player's
  strongest lever on land value since the rescale (a grand park lifts the lots round it by a tenth or
  more and the quarter 200-340 m out by several hundredths, where a monument's lift is gone). The
  grand park, zoo, garden and pier count as parks for walking access; the opera, pier and observatory
  as nightlife. **Costs**: 45,000-95,000 to build, 420-1,100 a day, 14-40 jobs, car parks of 30-60.
  The inspector's ATTRACTION card says what it is and does, open or not and why, today's and
  yesterday's visitors and takings, its land value lift and pull, the pier's deck and the
  observatory's rise; `inspect` carries the same as `attraction`.
- **The architects' league** [r6-architects] (`nd_procgen::buildings::architects`, kinds
  `ServiceKind::LedgeHouse..CultureHouse`, appended after the waste sites so saves keep their order):
  six more landmarks under Build > Attractions, one of each per city on joined sites like the rest,
  in the spirit of three modern masters (inspiration only, noted in the code; every in-game name is
  invented). Organic/Prairie: the **cantilever house museum** (pale concrete trays crossing one over
  another from a rough stone hearth, red steel sashes, a trellis over the way in, a wood round it) and
  the **prairie arts hall** (long low wings of roman brick on a stone water table, art-glass ribbon
  windows between brick piers under deep hipped copper eaves, a raised clerestory, a broad chimney, a
  cross wing, terraces with stone urns). White modernism: the **pilgrimage chapel** (bowed white
  walls, the street wall pierced by deep coloured slots, a thick dark concrete roof sailing up to its
  prow, a line of light under it, round towers with hoods, an enamelled door, an open-air pulpit and
  benches on the meadow, a stone pyramid) and the **sky-street housing block** (a slab on pairs of
  tapering pillars, coloured loggias behind a deep concrete sun-screen, a louvred shopping street half
  way up, a stair tower, a roof terrace with a funnel stack, a gym vault, a track and a pool, the
  roof bar's lights). Nordic organic: the **wave library** (a white block on a granite plinth, a
  rippling timber canopy at the door, a reading hall fanning out under round skylights with
  clerestory light and battens along its arc, grass steps, birches) and the **house of culture** (a
  red-brick fan hall whose copper roof climbs in steps with clerestory glass in every riser, a
  ribbed curved back, a stage house, a brick office wing, a glazed foyer under a timber wave, a
  courtyard of grass steps). **Fitted to the site**: each finds the biggest rectangle along the
  site's grain (`best_plan`), its street front and its size (bigger sites, bigger and richer: more
  trays, longer wings, a cross wing, more bays and storeys, wider fans and more steps), and reads
  what lies off it (`SiteLook`, `architects::site_look`, carried in `Extras::site`): open water
  within 60 m (the way out over it), else the way the ground falls 1.5 m or more below the pad, and
  how far. The house's trays reach toward the water (up to 2.4 m past the lot line there, nowhere
  else) or down the slope, standing on stone piers down the drop; on level ground they reach out over
  a rock pool and cascade of its own. The chapel's roof rises to the view; the library's and the
  hall's fans open toward it; the slab runs along the long side. A seeded stream varies proportions,
  colours, counts and which way things turn. Night: lit glazing through the window lights, warm
  lines under the trays and roofs, the chapel's coloured slots, skylights, a few amber and cyan
  lines (dimmed by day as a landmark's neon). Detail (mullions, louvres, battens, ribs, railings,
  benches, the trellis) is in the LOD layers. **Figures**: admissions 14 / 6 / free / 4 / free / 10,
  pulls 24 / 18 / 24 / 16 / 16 / 24, land value (380 m, 0.30) / (360, 0.28) / (380, 0.30) / (420,
  0.24) / (420, 0.32) / (440, 0.32), 40,000-80,000 to build, 160-640 a day, 4-30 jobs, sites of
  1,400-2,800 m²; the block's roof terrace and the house of culture's concerts are a night out too.
  The housing block has no homes of its own yet (tours, the roof terrace, a hotel floor's staff).
- **Fire engines at the scene** (`world/scenes.rs`, `traffic/scene.rs`): an engine is sent to the
  burning building's street, clear of the junctions at either end (18 m, `SCENE_JUNCTION_CLEAR`), up
  whichever side is quicker, and on arrival pulls in to the kerb on the building's side (crossing
  over if it came up the far side), its body flush with the road's edge and nose the way it came, so the crew climbs out on the pavement side; the hose crew stands between
  the engine and the building, never on the road side (`fire_scene.rs`, `CREW_OFF_ENGINE`).
  [r45-crew] Where along the curb goes by what stands there (`engine_place`): as near the front of
  the building as it can, but up to 7 m further along for every parked car it need not move, and
  never in a food truck or another engine. Cars still in its way are pushed to the next free places
  (their owners find them there), so no lane is blocked by an engine standing beside the row; and
  as long as it stands nobody parks or pulls in where its body is (`clear_of_scenes`,
  `scene_at_curb`). (It used
  to stand where its route ended, mid-lane and sometimes in the junction, with traffic driving
  through it.) The world tells the traffic each tick what stands at the roadside (`Traffic::scenes`):
  drivers coming up to an engine at work crawl past at 4.5 m/s and ease sideways round its body (up
  to 1.9 m, a little over the centre line), or stop short where there is no room; sirens are not
  held. *Second alarm*: a fire still burning at 0.6 or more once its first engine is on the way
  sounds a second alarm (once a fire): the nearest other free engine comes with its own crew,
  pulls in 14 m or more from the first (`SECOND_ENGINE_GAP`), behind it or ahead, in a short street
  up to the crosswalk, and each engine at work knocks the fire down,
  so two put it out twice as fast. Either may arrive first; if the first engine is lost the second
  takes the fire over. Counted in `ServiceStats::second_alarms_*`.
- **Lights and sirens, and car chases** (`traffic/siren.rs`, `world/chases.rs`): drivers up to
  60 m ahead of an emergency vehicle on its lane or the next lane of its route (and oncoming drivers
  on a lane it overtakes in) pull right, onto the kerb edge from a kerb lane ([r45-apart] beside
  parked cars, or someone who has not moved over, only as far as there is room), and slow to a crawl,
  stopping once it is within 20 m; drivers about to cross a junction it is running against the light
  hold at the line. Whether a driver does is temperament (`traffic::pulls_over`: from compliance and
  drink; about 95% of ordinary drivers, ~75% of the reckless, fewer drunks, no takeover crew).
  Sirens drive off-law: someone in the way who will not pull over is passed in the lane to the left
  or on the opposing lane when it is clear beyond the queue (oncoming speed counted), else up on the
  kerb past standing traffic, else after 4 s stuck it squeezes past at a crawl; reds are taken at
  6.5 m/s, holding at the line while cross traffic is moving in the junction. The swing is drawn on
  top of the lane (`DriveState::offlaw`). *Chases*: when the police finish at a crime scene and the
  suspect can get to their own car or motorbike (parked within 700 m, or the one they are driving),
  half the time they run for it instead of the usual arrest roll: a reckless fleeing profile (fast,
  through every light, round slower traffic the same way) heading for lots 250-1200 m off, away from
  the police car, re-chosen every 8 minutes. The unit (`UnitState::Pursuing`, incident
  `Stage::Pursuit`) chases at 1.4x the limit, re-routed every minute along the fugitive's own route
  (a route ending just past it had it braking for its own stop). Tag rules: the police car touching
  it (4.6 m centre to centre at any substep) ends it, the suspect stops, gets out and is arrested,
  the car left at the kerb; more than 280 m apart for 6 minutes or 60 minutes in, they are lost and
  drive home. Each chase is on its incident (`Incident::chase`: vehicle, metres, closest, result),
  counted in `ServiceStats::chases_*`, shown in City Data's Services › Emergencies and by `incidents`/`report`.
: the rich fly. Vertiports are placed under Transit (drone pad /
  vertiport / skyport: 2 / 4 / 6 landing slots, decks at 0.4 / 7 / 15 m); rooftop pads are rare: a high-tier
  tower of 9+ floors on land worth 0.8+ qualifies when 8+ rich adults would fly from it (its own in full,
  those within 150 m at half), and only the most-demanded towers get one, about one per nine towers
  (5 of 67 on the demo at day 12); kept at 60% of the bar and land down to 0.72; redrawn with a helideck
  on stilts, styles limited to deck-capable towers. The air taxi company keeps one eVTOL drone per vertiport slot but one. A
  rich adult on a trip of 400 m or more flies when a taxi pad is within 170 m of both ends, the fare (20 + 16/km,
  15% levy to the treasury) is in the purse and the flight beats a city drive (`consider_air`, the only hook in
  the mode choice): walk to the pad, wait, the nearest drone with the charge for the job comes, climb to 150 m,
  fly straight at 45 m/s, land, walk on. A pad takes as many aircraft as it has slots; the rest circle and land
  first come first served. Batteries drain per km and per metre climbed and charge on the stand at base; riders
  with no drone after 40 minutes drive. High-tier hospitals and the fire HQ keep an air ambulance: a critical
  patient (65+ or one in three) over 500 m from any hospital is flown, landing on the roof pad or in the street,
  10 minutes of work, then to the nearest hospital with a bed, helipad first. The police HQ helicopter circles
  crime scenes at night with a searchlight. Flying is logged on a 64 m noise grid (halved nightly) that feeds the
  land value nuisance layer, vertiports are a nuisance too, and people on the street who are not rich grumble
  (a memory, a little mood, once a day). The renderer lands aircraft on the decks the buildings drew
  (`Geometry::pads`).
- **Airports** [airport] (`nd_sim::airport` for the data, layout and rules, `world/airports.rs` for the
  systems, `render/airport.rs`, the inspector's airport card, remote `airports` / `place`): Build >
  Transit > Air offers a **regional airfield** (one 900 m runway, a small terminal, four walk-out stands
  and a freight stand, a 24 m tower, two hangars, a car park, a fuel farm; 1,150 x 300 m; 160,000 to build,
  1,300/day, 140 jobs) and an **international airport** (two parallel 1,500 m runways, arrivals on the
  outer one, departures on the inner, a terminal with ten jet-bridge stands, three freight stands and a
  cargo shed, a 52 m tower, hangars, a five-deck and two surface car parks, a fuel farm; 1,760 x 600 m;
  520,000, 4,200/day, 620 jobs). One of each per city. A click fits the whole complex to the ground there
  (`World::plan_airport`): every heading in 5 degree steps is tried and the one with the least earthwork
  (and fewest grown buildings bought out) that clears everything wins (the remote API can fix `heading`).
  It must be on the map, dry, levellable (the deepest cut or highest fill from the level it is graded to at most
  40 m, paid at 0.03 a cubic metre of the mean cut or fill; streams up to 40 m wide are culverted; the field is levelled to the middle of its highest and lowest ground, the lot's pad), off every road (shift-click, or `clear: true` remotely, clears the streets across the site at 60 a metre, buys out what grew there and the grown buildings rising through the approach surfaces, 6,000 each; highways, railways and bridges cannot be cleared), column, station, dock and
  civic building; and the **approach surfaces** off both ends of every runway (from 60 m past the end,
  150 m (airfield 75 m) each side widening 15%, rising 1:40, 3 km out) must be clear: a building rising through one, or a hill
  within 1.2 km closer than 12 m under the 3 degree glide path (`terrain_limit`; the first 500 m off each end is cut down with the field, up to 40 m, and 25 m is allowed beyond) closes that end: the airport then runs one way, as a mountain airfield does, landing towards the closed end and taking off away from it (`Airport::one_way`); hills at both ends refuse it; refuses the site, saying which and by how much. Afterwards they are
  **height limit zones** (`World::height_limit_at`): nothing grows through them. The whole field is the
  building's lot (`Airport::corners`, made again on every rebuild like a dock's); a 2+2-lane forecourt
  road is laid along the landside unless a street runs there, and the airport runs once it reaches the
  city. *Flights*: each midnight a timetable (`airport::timetable`, deterministic hashes, no world RNG)
  of rotations (in from a town off the map, out to another) is made from the demand: 0.035 trips a day
  per resident, 0.02 per office job and 90% of the tourist demand (`daily_pax`), at 80% loads, within
  3-24 (airfield) or 8-84 (international) rotations, arrivals spread over 06:00-22:30 in morning and
  evening banks (a night curfew), plus freighters for the air cargo. A plane's visit is a phase with a
  start and an end tick (`PlanePhase`): the approach in over the map edge on a 3 degree glide slope, the
  roll-out, taxiing in along the taxiways and links, the turnaround on its stand (30-85 minutes by type),
  pushback and taxiing out to the far runway end, holding short until the runway is clear, the take-off
  roll and the 7 degree climb out over the edge. It lands and takes off into the wind
  (`weather::wind_dir`, rechecked hourly). Its pose is a pure function of the phase and the clock
  (`plane_pose`), so the renderer draws exactly what the sim reckons. Approaches are spaced (3 minutes a
  runway; on a single runway take-offs wait for landings and the other way round), a flight with no free
  stand or in a gale or storm holds off the map (late), and one held three hours is cancelled; delays
  over 15 minutes count. *Passengers*: off a plane, the visitors among them check into the city's hotels
  as tourists who came by air (beds permitting) and fly home from it; the rest are business travellers
  and residents back from trips. They reach town by car, cab and the airport coach (a few real cars and
  cabs and a coach go between the terminal and homes, hotels and offices, `Airport::cars`), or by rail,
  metro or bus when a station or a stop is within 450 m of the terminal door (30 / 22 / 10% of them;
  the stop counts its riders). *Air cargo*: electronics and art imports (and a fifth of consumer goods
  at the international airport) wait at the cargo terminal for the next flight in (a freighter takes
  everything, a passenger plane its belly) and are trucked on to the buyers (`import_by_air`, before the
  cargo hub); a load not flown in 15 hours comes by road. Those dear exports earn 10% more flown out and
  go to the cargo terminal by lorry. *Money* (`Flow::AirportFees`, `Flow::AirportUpkeep`): landing
  charges 60-420 by type, 2.5 per passenger out, 4% handling on cargo, against the daily upkeep.
  *Noise*: every landing and take-off is logged on the air noise grid along its approach or climb,
  loudest at the runway end and by type (a wide-body 1.8 times a narrow-body); the flight paths take up
  to 0.16 off the land value at the runway ends at full traffic (40 movements a day), fading 2.4 km out
  (`splat_airport_noise`); at midnight homes in cells louder than 25 count as under the flight paths and
  their people complain (a memory, a little mood, a noise concern). *Drawn*: runways with edge,
  centreline, threshold, aiming-point and touchdown-zone markings, edge, centreline and threshold lights
  and PAPIs, blue taxiway edge lights and green link centrelines, an approach light row with a crossbar
  off each runway end on poles, sequenced flashers running in to the end in use at night, apron
  floodlights, the terminal (glazed, lit halls, neon roof band, forecourt canopy, jet bridges), the tower
  with its lit cab and a rotating green and white beacon at night, barrel-roofed hangars, the cargo shed
  with its truck docks and stacked containers, car parks full of cars, the fuel tanks, a windsock and the
  perimeter fence; planes (turboprop, regional jet, narrow-body, wide-body, freighter) in their airline's
  livery with lit windows, nav lights and the gear down near the ground, a tug pushing back, fuel
  bowsers, belt loaders, baggage carts and catering trucks at the stands. Airlines (Corvid Air, Halide
  Airways, Ferrowing, Lumen Pacific, Tessera Air, Quill Regional, Strata Freight, Kitebox Cargo) and the
  towns they fly to are fictional. Saves keep the timetable and the planes' phases (`World::airports`,
  `Building::airport`, both serde defaults).
- **Taxis** (`nd_sim::taxi`, `world/taxis.rs`): a taxi company is a commercial business
  (`BusinessKind::TaxiCompany`) nobody plans. Every trip that chose another way although a cab
  would have beaten it by 10% (priced with an 8-minute wait, as if a company existed) is demand
  nobody served: near a company (within 1.65 km) it is a rider that company missed, elsewhere it
  counts towards a new company (`Taxis::latent_today`). Once a day's count reaches 10 (10 more per
  company in town, and at most one company per 1,500 people), development opens a company on the
  vacant commercial lot (industrial at a pinch) nearest where those trips began, founded by the
  adult with the most savings and household money (a kilometre away counts as 200 less), who puts
  in 40% of it (up to 1,500) and remembers it ("<Surname> Cabs"). It starts with 3 cabs in
  a yard drawn as a surface lot with a lit TAXI sign, 6 staff, and lives on fares. Every cab is a
  record with a place, like a private car: in its yard, queued at a rank, stopped at a kerb, or
  on the road as a car of the traffic model (`Errand::Taxi`); one taken off the road by road works
  goes back to its yard, and the cabs of a company that closes are sold and driven off the map.
  Mode choice gains `TripMode::Taxi` for trips of 250 m or more (not children, not walks in the
  park): the walk to the kerb, the wait (the nearest free cab on duty within 1.1 km at 9 m/s, once
  the riders already waiting have taken the free cabs; else 8 min plus 15 per queued rider per cab on
  duty; over 30 minutes and the rider does not hail, which counts as demand), the ride, the fare (4 + 3.5/km of road, about
  1.3 times the straight line, paid by the household to the company; the purse must hold twice
  it), and comfort: being driven (more for hedonists and the old), at night (22:00 to 05:00, when
  the buses stop) and above all drunk; with a cab to be had, a drunk who would drive anyway weighs
  the car at -15 instead of -40, so fewer drink-drive. A rider walks to the kerb in front of their
  building and waits (visible); the dispatcher sends the nearest free cab, which stops at the kerb
  and waits for them if they are not there yet; they get in (`Activity::Riding`), are driven to the
  kerb of their destination, pay and walk in. No cab in 30 minutes (60 with one on its way): they
  give up, remember it, the nearest company counts a missed rider, and the trip goes another way.
  [r21-trips] The wait and the ride are reckoned at the pace cabs really make (`Taxis::pace`:
  straight-line metres per tick over the fares lately driven, a 5% running average; free flow
  until the first fare is timed) and a busy fleet frees up at the ticks a pickup and a fare really
  take (`fare_ticks`, `pickup_ticks`); the dispatcher sends a cab only as far as it gets in 60
  ticks at that pace (at most 1.1 km), and a rider whose cab is on its way waits up to 100 ticks
  from setting off (`WAIT_ON_WAY`). Drives in general: [r26-traffic] (PT31-23) a navigation ETA
  (`world/cars/eta.rs`, `traffic/eta.rs`): the car's route planned with the drivers' own search
  (the route it then pulls out on), each lane timed at the speed of the cars moving on it now (free
  flow, 85% of the limit, when empty), the queue standing on it (each car a few seconds through the
  junction, by its control), the junction waits, and blended with the time vehicles lately took
  to drive that lane end to end (`EtaCache::lanes`, fresh for 30 clock minutes, and a slow usual
  time); kept 10 clock minutes by the 100 m cells of the two ends (saved). Parking is planned with
  it (`plan_parking`): the building's own space, a car park with room within 400 m (walk and fee,
  driven to straight away, `Errand::ToLot`), a free kerb slot by the door, else the hunt
  (`expected_parking`, each parking capped at 60 minutes). Lifts and cabs use the same ETA. The
  old town-wide drive overhead and the per-tick jam grid were deleted in r28-hygiene;
  `CarStats::eta_*` compare each drive with the ETA it set off with. Walking grows costly past
  1 km and is out past 2 km (`WALK_FAR`; 2.5 km as walked, 7.7 hours by the clock) when another
  way exists (strolls, benches and parks exempt up to there); the bike falls off past 5 km.
  [r42-hkbugs] How far is as far as it is on foot (`World::on_foot`, `walk::WaysFrom`): the
  straight line, or where the walkways only go a long way around (a tunnel under a harbor) the
  line whose usual detour (`USUAL_DETOUR`) is as long, read off the walk graph's landmarks
  without a search. Mode choice, the shop, park or night out chosen, a stroll, a job and a nearer
  job all go by it. With no other way nobody sets off past `WALK_FAR`, whatever for, except home
  (flagged on the trip card, `MODE_NO_OTHER_WAY`), and not to a ferry pier either unless the boat is
  the way home; two days running without a way to work and the job is given up. Someone refused out
  in the street (the parked car was gone, the bus or the cab never came) is on no trip any more and
  goes home (`home_for_want_of_a_way`). For such a trip people walk further to a metro or rail station
  (`World::station_reach_for`: a third of the way, 1 km at most); they go out by transit only when
  it will bring them back, and those out over there leave for home two hours before the last ride
  (`catch_the_last_train`, as the islands' last boat), at work too, but not the police, fire,
  ambulance and dispatch crews on shift (`ServiceKind::emergency`). Newcomers get off the train at a station
  they can walk home from, or come by road. When a tunnel closes to walkers, those in it (its open cuttings included) come
  up at the nearest walkway along it (`tunnel_portal`), their trip given up when the tunnel was the
  only way (`make_for`), and anyone off every walkway makes for the
  nearest first (`ashore_from`). Whose way changes only farther on goes on along the stretch they
  are on, in a tunnel too, or turns around on it (`walk_on_along`).
  A cab done with a fare takes the nearest unserved rider, else waits at a rank with room (4 cabs
  each: station forecourts, the six busiest open venues, its own gate), else goes home. The rota
  puts a share of each fleet on duty by the hour (all from 20:00 to 03:00, 80% in the evening rush,
  half by day, 30% at dawn); off-duty cabs park in the yard. At midnight a company with 3 or more
  missed riders and the money buys one cab per 8 missed (420 each, up to 4 a night and 20 in all);
  one whose cabs gave under 1.5 rides each and missed nobody sells one. A rider who has booked
  makes no other plans until the cab comes or they give up. On the demo city (day 24) one company
  ran 11 cabs, about 120 rides a day, 2 to 3% of trips, most of its trade in the evening and night. Services › Transit and `report.transit.taxis`.
- **Cargo hubs** (`nd_sim::cargo_hub`, `world/cargo_hubs.rs`): a freight terminal the player places
  (Buildings, Rail: 9,000, 140/day, 24 jobs, on a lot of 900 m² or more with a street, not homes or
  parks), run by the city. Businesses within 1.8 km of a working hub import through it
  (`World::import`): by sea when a shipping port works and by rail when a freight yard does (at
  their cheaper prices, as before), else by road at 90% of the import price; the load is addressed
  to the hub. Road orders wait at the hub until 60 units fill a semi or the oldest has waited 30
  minutes, then one semi brings them all from the map edge: one long-haul trip through the city
  instead of one per order (counted as `long_haul_saved_today`). A freight yard or port within
  500 m unloads straight into the hub (its siding or quay, no lorry); farther ones truck the loads
  over. From the shed the hub's own lorries (parcel livery) take each load to its buyer, and come
  back to park in its bays: the hub is a truck lot for the fleet code (`BusinessKind::is_truck_lot`),
  so any lorry nearby may park there too. Exports through a hub earn 6% more and leave in semis of
  80 units. A 3% handling fee is the hub's income. A hub that closes or is bulldozed sends what it
  holds on to the buyers, and readdresses loads still waiting for a train, at ports, on trains or ships to them:
  nothing is lost. Services › Transit and `report.transit.cargo_hubs`.
- **Crime, the street and the bins** (`nd_sim::{crime, homeless, trash}`, hooked in from
  `world/society.rs`, their own random stream). *Crime*: every hour each adult may turn, by class
  (poor 1, middle 0.22, rich 0.04), being jobless (x2.5) or homeless (x1.6), hunger, unhappiness,
  cheap land at home (nothing from land value 0.7 up), police coverage at home (cut by up to 80%),
  personality (boldness from the seed), youth and the offenders living within 140 m (+60% each, up
  to x4: crime spreads through a poor district nobody polices); at most 8% of adults offend. An
  active offender strikes about a third of the time a day (twice as often at night, less under
  coverage) at a building within 260 m: theft from a business (6% of its cash up to 80, two units of
  stock), burglary (a quarter of a household's money up to 100), assault (the victim falls ill
  through the medical hook; 6% are murders) or vandalism (condition). Every offence goes to
  `report_crime`; the services arrest. A jail term ends a career at 20% + 8% a day served, an early
  release from a police cell at 5% (and emboldens); released offenders who strike again make the
  reoffending rate. Offences leave decaying heat at hot spots, which take land value off the block
  and frighten the neighbours (mood; rich households near heat 4+ leave). *Homicide*
  (`World::murder`): rare. Besides the 6% of offenders' assaults, a fight between enemies (social
  layer, `Bond::Enemy`) ends in a death 3% of the time (a hash of the pair and the minute, no
  draws). Before the victim leaves the city their household and friends remember it (mood down a
  lot, a heavy Safety concern), the place's regulars and the neighbours within 150 m are shaken, a
  sober line goes in the city news ("Police are investigating") and the spot takes triple heat. It
  is reported as a `Homicide` (a violent crime, ahead in the queue): the police hold the scene for a
  150-minute investigation, then arrest 80% of the time when the killer is known (a feud), 45%
  when not (an offender), for 12-20 days in jail; an arrest is in the news and the grieving hear.
  No gore: nothing is drawn but the police at work. *Eviction notice* [r21-homeless]: nobody is
  put out without notice (`citizens::EVICTION_NOTICE_DAYS`, 3 game days: one of the game's rent
  periods, see the constant). Behind on the rent with nowhere cheaper, a household gets notice
  (`Household::notice`, reason arrears; withdrawn if it catches up); a landlord who wants a block
  of homes empty (a cheap block on dear land redeveloped, a lot assembly, a buy-out rebuild) first
  needs room for its tenants in the town's free Low/Mid homes (`World::rehousing_room`), then gives
  every household notice (`Building::notice_until`; nobody new moves in) and goes ahead when they
  have all left or the notice is up (`World::notice_cleared`; a notice nobody acts on lapses 3
  days after). Under notice a household looks for a home every day and leaves the day it finds one.
  The person card shows "eviction notice: N days left (reason)"; members remember "Notice given";
  `society` reports `notices_today`/`notices_total`/`under_notice`. Landmarks, towers, HQs,
  megablocks, malls, the player's bulldozer, roads and fire still clear at once. *Homelessness*: a
  household evicted with nowhere cheaper and no money stays on the street 70% of the time if any
  land is cheap (value < 0.36): camps of up to six households on cheap pavements, vacant lots and
  unzoned parcels, or (with a car) an RV or van at the kerb ([pt-growth] each pulls up between
  half an hour and fourteen hours after its household lost its home, a hash of the household,
  and never beside two others within 60 m, so a new cheap street does not fill with ten RVs in
  the same second); they eat charity meals, walk back to
  the camp at night, are housed again by the ordinary daily search when something affordable is
  free, by outreach from a clinic or police post nearby, or give up after ten days. Camps lower land
  value and are drawn only on cheap land. *Trash*: people throw out 1.5/1.8/2.4 kg a day by class,
  workers 0.6 to 2.8 kg by land use; bins hold three days. A staffed trash depot (Buildings >
  Services, radius 560/800/1120 m, 2/4/7 trucks of two crew) sends garbage trucks (cars of the
  traffic model, 9 t, a few minutes a stop) 06:00-18:00 to the fullest covered bins, unloading at
  the depot. Outside its reach rich buildings pay a private hauler (1.5 a household a day) whose
  trucks come in from the map edge and drive the trash out of town; everyone else's bins overflow:
  bags on the pavement, complaints and mood, land value, and rats (illness). Demo, day 8: bare,
  19 offenders and about 10 offences a day, 103 of ~350 buildings overflowing, the hauler with 88
  clients; with a police station, jail, dispatch and depot, 11 offenders, 5 arrests, nothing
  overflowing.
- **The skyline league** (`nd_sim::towers`, `world/towers.rs`, [supertall]): towers far above the
  ordinary growth, in three classes: skyscrapers (150 m up), supertalls (300 m up), megatalls (600 m
  up). Tower developers (fictional firms) gather capital daily with the city (900 per person, more
  with demand for offices or homes; one more firm per 5,000 people, four at most). Once a city has
  1,200 people, with at most one project rising (plus one per 10,000 people) and three days since the
  last, a 40% roll a day lets the richest break ground. Sites: commercial or residential plots on land
  worth 0.6+, pressure for 9+ floors and 50+ floors of neighbours within 160 m, under every height
  limit, scored by value x (pressure floors + neighbour floors / 12). The height: 6-24% over the
  tallest standing or rising (the record) when demand is 0.2+ and the money (height² x $900 plus the
  plots) is there, else a skyscraper under the record; never over the limit or what the town can
  carry (110 m + 0.05 m a person). The site [r25-tall]: what the base and podium take
  (`towers::site_area_for`: 900 m² at 150 m, 2,770 m² at 320 m, 4,480 m² at 427 m, capped at 5,000;
  One Vanderbilt stands on 4,092 m²; it was 700 / 1,500 / 2,600 m² by class), up to 14 plots; a site
  that cannot be assembled that big carries a lower tower (`height_for_site`); every low-rise (6
  floors or fewer) left hard against the site is bought into it as plaza, or the site is passed
  over (`World::tower_site`); homes on site plots get 3 days' notice before they come down. Touching plots of its land use are bought, vacant
  first then cheapest, never the city's, a home bought outright, a billionaire's, a merged building
  or another tower, as long as they make one compact block (hull within 18%). The grown buildings
  come down (residents move with a memory), the plots join as their rubble goes, and the podium and
  tower go up over 12 + height/15 days (a month for a skyscraper, two for a megatall). The sim counts
  floors at 4 m (88% of the height: the spire is not floors); homes (2 a floor)
  count all of the first 40 floors, half of the next 80 and a quarter above, capped at 900; offices go
  by the floor area counted the same way, a post every 160 m2 as it opens and filled up from there
  ([r42-density], `docs/density.md`); power is the usual per floor x 1.25 (lifts, cooling). A finished tower lifts the land
  round it (up to 460 m, by its height). Topping out writes the record book when it is the tallest and
  a line of news either way ("Kestrel Group tops out Meridian Spire at 412 m, the city's tallest").
  Towers are never bought out, refitted to a district's look, retiered into a redevelopment, given a
  drone pad or demolished for a failed tenant (offices take the floors). Height limits: the city's
  (City Data, City, Skyline), a district's (the District tool) and 120 m within 350 m of a vertiport
  the player placed; they hold ordinary buildings too (`height_cap`). Drawn by
  `nd_procgen::buildings::supertall`: a stone podium with a glass lobby and roof garden, and one of
  four forms: a stepped Art Deco spire, bundled tubes on a Y plan stepping back in a spiral to a
  needle (the Burj type), a twisting tower with a halo crown, a needle tower with neon edges; gold or
  neon on every setback, lit crowns, red aviation lights every 90 m. The site shows the concrete core
  leading, bare floor plates, glazing behind, netting and a jump crane on the core.
- **Districts** (`nd_sim::districts`, `world/districts.rs`, the District tool 9): named areas painted
  over the map with a brush or a polygon, as in Cities: Skylines, on a 16 m raster of district ids
  (saved run-length encoded). Painting applies at once, outside projects: it moves no road, lot or
  zone. Each district has policies: homes Kowloon stacks / Suburban / Eco, shops Neon strip / Tech
  campus / Night market / Tourist quarter, an industry sub-zone (an industry bias that follows the
  district's cells, under any drawn bias) and Historic. A new home or shop in a district takes its
  `Look`, saved on the building: the look sets the tier (the stacks stay cheap whatever the land, a
  campus builds a step up, suburbs never slums, market stalls a step down), the height (Kowloon may
  overshoot the density cap by four floors, suburbs three floors at most, night markets two) and the
  trades favoured among the ones the market can carry (gadget shops on a strip, offices on a campus,
  grocers and bakers in a market, hotels in a tourist quarter). Standing buildings are refitted to the
  district's look a quarter a day; industry retools the same way. Historic freezes the tier (no
  upgrade, no decay of tier, no redevelopment) and is never refitted. Eco, historic and campus
  buildings lift the land value round them. The look is drawn by `nd_procgen::buildings::district`:
  its own style menu per land use and tier (weighed by site and neighbours, so adjacency families
  keep working inside a district) and a re-tint of walls, trim, windows, sign/LED/awning colours and
  sign density: the strip is dark walls under pink and cyan signs, the campus white and glass, the
  market brick under red lanterns, the old town brick and amber. The Districts layer washes each
  district's cells in its colour with a bright border and its name and policy over the map; the
  City Data's City › Districts lists every district's figures (area, buildings by tier, homes and residents,
  jobs, land value, rent, hotels and beds, visitors staying, pull) with the policy editor.
- **Tourism** (`nd_sim::tourism`, `world/tourism.rs`): attractions are re-read every two hours:
  the landmark attractions by their pull and staffing, monuments and stadiums by tier, mid and high tier parks by area, open venues, landmark districts
  (historic, neon strip, night market, tourist quarter, with 3+ buildings) and the waterfront (built
  lots within 70 m of water). Their pull sums to the city's attractiveness; visitors per day follow it
  (diminishing past 60 points) times the ways in that work (road off the map 1, rail 0.45, ferry
  0.3, air 0.15). They arrive on the hour 08:00-21:00 by road (set down at the hotel door), rail (at
  a station), ferry (a terminal) or air (a vertiport, the well-off only), class backpacker / visitor /
  well off, and need a bed: a hotel of their kind if they can. Hotels (`BusinessKind::Hotel`,
  capsule 12 beds a floor, rooms 8, suites 6; 18 / 45 / 110 a night) open on commercial land when
  visitors are turned away (smoothed demand of 4 a day; a tourist quarter first, else the vacant lot
  nearest the sights), whatever the general commercial demand. A visitor stays 1-4 nights; by day they
  walk (or take a taxi past 1.1 km) to sights, weighed by pull and distance, stand and take photos,
  shop in gadget shops and bakeries (more on a strip or in a market), go to venues after dark, and are
  back at the hotel by 22:00; their footsteps count as footfall for the shops they pass. At midnight
  each pays the night to the hotel plus a 12% tourist tax to the treasury (ledger "tourist tax"). On
  the last day they leave the way they came. Visitors are not citizens: no home, job, rent or mind;
  they are drawn as the citizens are, with a daypack and a camera (`render/stand_ins.rs`). All of it rolls on
  its own seeded streams. City › Districts and City › Tourism and the `tourism` API show attractiveness, demand,
  arrivals by mode, beds, the turned away, spending by hotels / shops / venues and the tax.
- **Taxes** (`nd_sim::tax`, `world/taxes.rs`, City Data's Economy › Taxes): a rate per line, collected at
  midnight: incomes by the tier of the home (three lines, 12% standard, up to 40%), business takings
  by kind (grocers, bakeries, gadget shops, private car parks; nightlife by tier; each industry
  sub-zone; 5% standard, up to 30%); offices and the city's own businesses stay at 5%. Wages and
  prices were tuned as what is kept after the standard rates, so the treasury's standard take is
  collected at source: [r15-money] whoever pays a wage pays the wage plus the standard rate on it and
  holds the tax back for the treasury (`World::pay_bill`, `pay_earnings`), so a rate over the standard
  comes off the pay and one under it is kept; a business pays its tax on its takings out of its till. Each line has a pull, `exp(-(rate - standard) x k)` bounded to 0.25..1.6
  (k = 4 for homes, 8 for businesses): the land use's demand is scaled by its lines' mean pull,
  residential lots of a tier develop by that tier's pull, arrivals by the pull of the tiers with
  free homes, a new industrial lot's sub-zone weights and a new shop's kind by their line's pull.
  Heavy income tax costs mood (and is complained about). The import duty (0..100%) is added to the
  price of every import and paid to the treasury (ledger `import duty`); imports are remembered by
  resource for a few days, and under a duty the industry sub-zones that make what the town imports
  are drawn 1 + 1.5 x duty times harder. Each line books its take (today, yesterday, a running
  average) for the window's bars.
- **Toll booths** (`nd_sim::tolls`, `world/tolls.rs`, Buildings > Transit): [toll-fit] one toll
  plaza on offer, a kiosk for every lane of the road it is put on and priced by it (1,500 and
  1,250 a lane; upkeep 15 and 22.5 a lane a day: 4,000 and 60 on a two-lane street); widening
  the road under it adds kiosks and the road works pay for them (`TollBooth::paid_lanes`). The
  old six-booth plaza (15,000, 200 a day) is kept for saves that have one. It stands across a straight stretch of street or highway, both
  directions, saved by position and found again on every road rebuild (gone with its road). The
  lanes of its piece carry a `LaneToll`: vehicles slow to 2.5 m/s (plaza 4.5) from 60 m before the
  line to 6 m past it, and pay when they cross it from behind: cars from the driver's pocket (the
  trip remembers it: it hurts like a parking fee and the next mode choice expects it), lorries
  double from their business, through traffic and out-of-town lorries just pay; buses and emergency
  vehicles go free. Routing counts a toll as 120 m of detour per unit of money, so drivers go round
  a dear toll. Takings go to the ledger as `road tolls`, upkeep as `toll booth upkeep`. Drawn by the
  app (`nd_procgen::toll`): islands with kiosks on every lane line, a canopy with neon fascia, a lit
  TOLL board and lane lights, raised barrier arms, rumble stripes; the plaza's asphalt flares out to
  six booth lanes with fanned lane lines (the sim keeps the road's lanes: a plaza is faster to pass,
  not wider).
- **Who pays whom: the town's money loop** [r15-money] (`world/market.rs` `earnings_payer`,
  `pay_earnings`, `spend_in_town`; `world/trips/household.rs`). Every balance is an account and money
  moves only by `World::transfer` (`crate::bank`); the outside world is one account, so the sum of all
  balances and it is always zero and every edge crossing is booked. *Earnings* are paid at midnight
  in the household's pass by whoever really pays them: a business pays its staff the whole wage
  (plus the standard income tax, held back for the treasury) out of its till; an office is
  paid by its clients out of town for the work (`Kind::Services`; on civic ground: a regional or
  state agency, paid from its budget away) and pays its staff out of that; the treasury pays the
  city's own staff (services, civic buildings that are not offices, plants, depots,
  stations, ports, airports, the city's car parks and cargo hubs; ledger line `city staff wages`,
  `Flow::StaffWages`) and takes their tax back; a building site's crew is paid by its owner (a
  developer, residents' company or builder), by the independent landlords' pool for a site no owner
  record holds (while the pool has money over its float), by the firm from out of town that hired
  them, or by the bank out of town; a local contractor pays its crews as staff (its estimate's labour
  is the whole wage, `LABOUR_SHARE` 1.1). Pensions and gig money come from out of town. A shut
  business has no jobs going and lets go anyone still on its staff (they were hired into shut shops
  and paid from nowhere: ~1,000 people on Harvey's day-80 save, who found real jobs within a day).
  *Spending*: half of a household's daily living costs is spent at the town's open shops, eateries
  and places (`LIVING_LOCAL`, one picked by a hash of the household, the bigger more often: their
  takings), half away. Walk-in sales are paid by the passers-by noted on the lot that hour (up to 8 a
  lot, `World::passers`: a resident from their household's purse, a tourist from their wallet; one of
  the campus's students for the student trade); repairs by the residents who own a car or bike (a
  job each, picked by a hash); a cargo hub's handling by the buyer of the load; a fleet lot's bays
  and handling by the firms whose lorries stand in it. A local trash company's trucks tip at the
  city's disposal sites in reach of their yard and pay the city the site's cost a tonne as a gate fee
  (`World::company_tips`); with none in reach the company pays the road price to cart it out of town.
  *Landlords*: the independent landlords' pool pays its rent profit to the town's savers (households
  with $5,000+), keeps the price of buildings it sold as capital that builds the sites it will own,
  and pays 2% of that capital a day to the savers (`LANDLORD_DRAW`); nothing goes out of town.
  *Corps* borrow (see Mega-corps). *Tuning* so firms and the treasury still pay their way with
  the wage now paid in full: a civic job pays 100 (was 125), service upkeep is 0.6 of the old figure
  (the staff are paid apart), households spend 15% of what a day's pay leaves after rent and living
  costs at the town's shops and places (`SPARE_SPEND`), and a maker's goods (any industry kind) sell
  in town at 1.3x a shop's reading of the same stock, at most 1.6x base (`MAKER_PRICE`, under an
  import's 1.7x). The probe `examples/money_probe.rs` prints a save's day by day:
  earnings by payer, the treasury's lines, each flow across the edge by kind and class, and the
  town's health.
- **Money across the town edge** [r15-money]: the only flows that cross the city limits, each where
  the other side really is outside (`bank::EDGE_KINDS`, held to a day of the sim by
  `ledger_tests::a_days_money_is_conserved_and_only_named_flows_cross_the_edge`):
  - *wages and pensions*: pensions and gig work paid from away; crews hired here by a building firm
    from out of town; crews of a bank-financed build. *Income tax* held back from that pay.
  - *office services sold out of town*: clients away paying the town's offices (who pay their staff).
  - *exports* and *imports*: goods (and cinemas', theatres' and halls' bookings of films and acts).
  - *living costs*: the half spent away (power, phone, insurance, things bought from away); food
    bought away by those living rough (*shopping*).
  - *upkeep*: owners' upkeep of what they let; the air taxis' running costs.
  - *mortgages* (repayments to the banks, residents' and corps'), *bank loans* to corps and
    housing estates [r46-estates], *property sales* paid by a buyer's bank (every home an estate
    sells off the plan) or for a corp's HQ or mega-block site and works,
    *profits paid out* by out-of-town developers, *investment* by investors from away (tower
    developers, the elite, stakes), *building work* by firms and makers away.
  - *cars and bikes* from makers away; *private fares* of visitors; *private fees*: shipping lines
    paying the container yards, hauliers from away, a trash firm's out-of-town disposal, the
    out-of-town trash hauler, parking and repairs for drivers from away; the acts' share of a night
    out (*outings*); stolen goods fenced away (*theft*).
  - *arrivals* and *departures*: money brought and taken by people, visitors and businesses coming
    and going; the player's *grants*.
  - the treasury's own lines with the region: fares and tickets of visitors, fines and parking of
    drivers from away, tolls, airport fees, power bought and sold, recycling sold, import duty, and
    the running costs and works of plants, services, transit, rail, metro, toll booths, airports,
    roads and waste disposal bought from away.
  - Still open (on the list, not yet closed): train fares are booked from outside, not from the
    rider; tower developers' investors top up their capital from away every day (~$64M a day on
    Harvey's save, sitting unspent at ~$2B).
- **Economy stats**: demand per land use, Gini of incomes, class counts, rents per
  tier, displaced, emigrated and priced-out counters, plus market stats: businesses,
  deals, imports, exports, meals sold, hungry citizens, closures, and the average
  price and stock of every resource.

- **Landscape** (`nd_sim::landscape`, `world/water/`): generated from a seed and
  `LandscapeParams` (preset river valley / islands / coast / delta / plains / flat; water, relief,
  branching, islands, highway). Features are saved with the world (old saves load flat): rivers and
  streams are centrelines with a width and a current (streams faster), lakes are outlines, the sea is
  an outline with islands as holes, hot spots are discs with a heat. Heights come from a 10 m raster of
  base hills carved by the signed distance to water (bed below the waterline, a flat strip then a
  slope of about one in ten up the banks); the basin centre stays dry. Road polylines are split at
  every waterline so a bridge is exactly the span; bridge segments are flagged, their ends set at deck
  height (water + 7 m) and every node raised until no segment is steeper than its grade (street 7%,
  rail 3%, path 10%). [r42-bridges] **Bridges** (`nd_sim::bridges`, `world/water/bridges.rs`,
  `nd_procgen::bridges`): a way over water is laid only once its bridge is picked: girder or box
  girder (simple), truss, deck arch, tied arch, cable-stayed with one or two towers, suspension.
  `Crossing::layout` is the one rule for what fits (length, no bend over 4 degrees and no way joining
  mid-water for the special ones) and how it stands (piers, towers, main spans, a crest that climbs at
  5%, rail 2%, up to the 17 m that clears every ship and stays under any way that passes over it); a
  bridge that meets another's deck (joined over the water, or ending on it) has no crest, so the two lie
  at one height; the
  pick is kept per way of a project (`Bridges::chosen`) until it is built; what stands keeps its kind
  by its place (`Bridges::standing`, `World::bridge_standing`), whichever way runs over it after an edit
  (a road with a piece taken out goes on by a new number) and is not asked for or paid for again; new
  water on the same way is (`ProjectCheck::crossings`, what the Edit tool's panel offers for); with
  neither (older saves, the game's own works) it is girders. Heights, the ground's decks,
  the drawing and the ships' clearance (`low_bridge_on`, and `Fairways`, which steers a hull off the
  piers and towers and to where the deck clears its mast across its whole lane, its beam and 5 m either side, `HullNeeds::lane`) all read the same `BridgeSpan`. Refused, with
  the place: an end over water, a tunnel piece that would surface in it (5 m down until ashore), a way
  that joins a standing bridge mid-water, or passes low over it, where that would take its frame or bring
  its deck down (`spoiled_bridge`, the one rule for the tool and the project; what moves a deck without
  being refused is said in `ProjectCheck::notes`). **Road works are paid for** (`WorksCost`, `road_works_cost`):
  $1 a meter of lane, $0.50 of path, $4 of track, earth moved, viaduct and tunnel floor by the square
  meter (tunnels by depth, twice under water), bridges by width, span, piers and depth; only what is
  new and on the city's land is charged, and the project is refused when the treasury is short. `try_implement` is the
  player's (charged, checked); `implement` is the game's own and scripts' (free). `Ground` is a 4 m raster of the built
  ground: terrain blended into each road's profile within 22 m (where two roads' cores overlap at
  about one height, the lower holds, so the ground stays under both surfaces) and flattened to a pad
  under every lot
  (the street's height at the frontage). A long street or path leg at grade gets inner height
  samples every ~30 m (`World::road_inner`, `(t, z)` per segment, read through
  `landscape::way_height` by cars, lot pads, the built ground and the street mesh), each the land's
  height held within the grade of both ends and its neighbours: it follows the hills between its
  ends. They are not road nodes (the highway's and track's are, `sample_heights`): a street's
  vertices cut its parcels, so parcel keys stay as they were. Decks, tunnels, cuttings, set levels
  and ways in a grade crossing keep the straight line. [r45-raised] **Where a way leaves another it
  keeps that one's surface until it is clear of it** (`world/water/way_ends.rs`, `settle`, the last
  step of `rebuild_road_heights`): a ramp the highway's, until its edge line and a shoulder are
  outside the highway's edge line; a street that parts from a greater one at less than 80 degrees
  that one's; a footpath the street's, over the sidewalk too, so its steps begin behind it. From
  there a ramp takes the shortest line past what is given (its far end, what it crosses), no
  steeper than 16% off a highway and 10% off a street; a street goes back to its own heights within
  about 60 m, 8 to 12% steeper than it was; a path at once, or evenly up to a deck. With less room
  than that a way leaves the surface sooner. The heights go into the nodes and into `road_inner`
  (every 4 m), which cars, walkers, lot pads, the built ground, street meshes and decks all read:
  before, a ramp's height ran straight from the middle of the highway, and cars drove off it into
  the air. [r46-tables] **A junction is level as far as its corners and crosswalks reach
  (`walk::level_reach`, 8 to 20 m), a roundabout all around (`way_ends::level_rings`), and streets
  climb between them**, as on the hills of San Francisco. A junction lies as high as the land in its
  middle; each of its streets leaves it as it leaves any surface it lies on, and climbs up to 10%
  steeper on what is left (both ends together, `FOR_LEVEL`; with less room than that it is level
  less far; on a short block between a junction it leaves too low and one it meets too high, both
  ends take all there is between them, `fade`). Two junctions so close that their level ground meets
  lie at one height (`climbs_for`, in the easing of the nodes). Before, every street climbed from the very middle at a
  grade of its own, so where two of them share a corner their curbs met up to 2.8 m apart, the
  asphalt stood as a step across the junction, and riders crossed it at two heights. **Inside a bend
  of 60 degrees or more a street is level in the same way**, as far back as its two legs lie on one
  another (`walk::setbacks::bend_reach`), and climbs before and after. **And across a track**, past
  its ballast and the stop lines (`track_reach`); the track is level there too, out to the back of the
  sidewalks, and has its own heights again 40 m on (`way_ends::level_tracks`). All that goes along a street,
  cars, riders and walkers, is as high as `World::height_on` says: on the inside of any bend that
  goes over evenly from the one leg to the other, and the asphalt is drawn by the same formula
  (`landscape::InBend`), so the two cannot part. (Each was as high as the nearer leg, and hopped by
  up to 2.4 m in the middle of a hairpin.) And nothing laid beside a street, its lines, curbs,
  sidewalks, decks, parapets, runs on past the middle between the two legs
  (`street::profile::offset_line`; where the legs are two different streets the lines along their
  edges end where they meet, `StreetCtx::inner_line_end`). The renderer draws the terrain from it, lifts flat-datum meshes
  onto it, raises buildings to their pad and movers to `surface_height` (decks over water). Water cuts
  parcels (`zoning::generate_parcels_with`); lots steeper than 0.2 are unusable. A one-way street of three
  or more lanes is a highway: 25 m/s, no frontage, grade-separated (crossings make no junction, only
  dropped ends join, so ramps merge with priority to the mainline). Embankments and cuttings
  slope no steeper than 1 in 2.5 (the blend to the terrain widens with the height, up to 160 m).
  Where two ways cross without a junction (`RoadNetwork::grade_crossings`) and neither is on a
  deck or in a tunnel of its own, the lower way runs through an underpass (`landscape::Underpass`):
  the ground is cut to its level for the width of its corridor plus 8 m along the whole embankment,
  the upper way crosses on a short deck (two halves meeting over the crossing, which may be the
  crest of a lifted way; registered decks, so its traffic stays up), and abutment and wing walls
  with coping follow the embankment down either side. [r46-bends] The deck goes along the street as
  it bends, as wide as it with its sidewalks; the parapets stand along their outer edges (in the
  middle of them people walked through the wall) and are open where another street comes in, its
  sidewalks included.
- **Corners** [r46-bends] (`roads/bends.rs`, `world/plan/bends.rs`): no road of the player's turns
  more sharply than it can, however it is made. (Harvey: "it should prevent streets from making
  these super sharp turns"; nearly every one was a single corner of a road clicked point by point.)
  A road drawn straight from point to point goes around each corner of more than 20 degrees
  (`KINK`) in an arc of its turning radius (`turning_radius`: 16 m a local street, 24 m an avenue,
  up to 40 m), tighter where its legs are short, down to three quarters of that (`TIGHTEST`), and
  in a loop of its own where it turns back on itself; two corners with no room for a curve each
  become one, and a slighter turn squeezed in between two curves is a curve too. A finished road
  laid again stays as it is, so a change at one end of it moves nothing at the other. Where there
  is no room for a curve at all, or the road would run into itself, it is not laid,
  and the tool says where, why and what would help (`TooSharp`). A point on another road is a
  junction and stays where it is, with a turn of up to 120 degrees. A street that goes on from
  another's end goes on in a curve; about square to it (60 to 105 degrees, `STREET_CORNER`) the two
  meet at a street corner. A road of three corners or more whose end is put within 9 m of its own
  start is a loop: it closes there and turns as it does anywhere; an end beside its start that
  makes no loop is not laid (`ends_too_near`). A Curved road too tight to drive is laid around its
  points like a straight one, and the smallest circle is the road's full turning radius
  (`circle_road`). A road changed by hand, its points moved, raised, put in or taken out, its lanes
  changed, is laid by the same rule (`World::reshaped`, `World::change_road`): the Edit tool takes
  hold of a whole curve as the one corner it goes around (`World::hold`, `corners_again`; its one
  dot is in the curve's middle, `Gesture::grips`), a drag that would make it too sharp stops there,
  and a click alone moves nothing. A road that was as sharp before is let be until it is redrawn.
  The ways up a hill (`world/hill_route.rs`) turn back in half circles as wide as the road needs
  and are laid by the same rule; the foot of one and an end on a street lie on the land, a top in
  the open may be cut up to 4.5 m into the hill; the search runs off the frame while the road is
  being drawn.
  Interchanges, roundabouts, housing estates and the city generator lay shapes of their own.
- **Elevation** (`Gesture::Road::elevation`, `Node::level`): every control point of a road has a
  level, metres above the ground (serde default empty: old roads are at grade); curves blend it
  along each span, water splits and roundabout cuts carry it (`plan::carry_levels`). The Road tool
  draws at a level stepped 2 m by Page Up / Page Down (-20..+24 m), shown in the sub-pane as
  "ground", "+8 m viaduct", "-2 m cutting" or "-8 m tunnel"; a point snaps onto a road only at
  about its level (the first point snaps to anything and takes that road's level: a ramp or a
  portal starts there). Crossings: two ways meet at a junction (split in `add_segment_between`,
  also at an existing node or a polyline vertex) unless `roads::grade_separated`: a highway and
  anything else, or levels 4.5 m or more apart. Then nothing joins them, not in the road graph,
  the lane network or the pavements; the upper way (higher level, else the highway) gets a vertex
  of its own over the crossing. Heights (`World::rebuild_ground`): ground plus level; nodes drawn
  off the ground are held, the rest eased to the grade (lowered toward a cutting beside them,
  raised otherwise); [r14-cliffs] a node where only town streets and paths on the land meet (a
  roundabout's ring too) is eased at most `STREET_EARTHWORK_MAX` (6 m) into or above the land
  (`node_earthwork_band`): past that the street climbs steeper than its grade rather than digging
  the hill away from its foot (Harvey's Neon Market was cut 64 m deep that way), and a long leg left
  steeper than its grade still follows the land between its ends. A ring of 40 m radius or more
  (`RoadNetwork::is_ring_road`) climbs at the land grade of its lanes; a compact roundabout lies level, laid as one node
  (`way_ends::level_rings`).
  A lot whose pad stands `TERRACE_DEEP` (6 m) or more off its ground anywhere is a walled terrace
  whatever the slope (`landscape::walled_terrace`), and a pad held through a rebuild keeps its step; at every separated crossing that is not clear by 4.5 m either way the upper
  way's vertex is lifted (if the player did not set its level), so a street drawn across the
  highway at grade passes under it with the highway on a lifted deck. A piece with an end 2.5 m
  or more up is a viaduct (`Segment::viaduct`, a bridge: a deck on columns and crossheads,
  parapets, no frontage, no kerb parking; the ground is graded only near its feet); one with
  both ends 5 m or more down is a tunnel (`Segment::tunnel`: bored, no parcels cut, nothing
  above it disturbed; it joins other tunnels at underground junctions); between, an open cutting
  with retaining walls. Like the highway and its ramps a tunnel is a way for traffic only
  (`Segment::fronts_nothing`): no frontage, pavements, walk graph, crossings or kerb parking
  (legal or not), no RVs or camps; its bore is a carriageway with a safety kerb and walls. Tunnels
  show on the surface as a concrete arch portal where they come out (a headwall with an elliptical
  arch over the opening, soffit, coping, a lit band and a dark mouth; the cutting's ground is held
  at road level only `PORTAL_HOLD` (8 m) into the hill, under a lid, `terrain::portal_arch`) and a vent head
  every 150 m. A road that would meet the railway at a level that is neither at grade (within
  1 m) nor separated (a portal ramp part way down) is refused by the Road tool and the API with
  what would work (`World::road_refusal`): the level-crossing node used to take the road's level
  and drag the track into the cutting. Steep legs are warned about
  (`World::road_grade_warnings`, `steep_legs`) and still built: the ground end is raised or
  lowered to the grade. Cars ride the height of the way they are on (`car_height`), movers keep to
  the surface nearest the height they were at (`surface_height_near`), so a walker under a
  viaduct stays under it. Elevated roads pass roundabouts by.
- **One ground height** [r16-ground]: the sim decides on its own ground (`World::ground_height`: the 4 m
  raster, bilinear; `surface_height`/`surface_height_near` add decks and water; `car_height_at` and
  `road_height` the ways). The renderer draws the ground in 8 m cells straight between vertices, held
  under streets and cut out under levelled lots, benches, pits and covered shore, so on hillsides the
  two part by metres. Everything set on the ground in the renderer (movers in `lift_movers`, laid
  meshes in `lift_spawned`/`lie_height`, fire crews, camps and piles, steam vents, foot wear, grime,
  heat maps, undercroft bays, the airlift's pad) reads the drawn ground instead:
  `nd_procgen::drawn_ground` (the mesh's own triangle; a levelled lot's floor edge to edge; the sim's
  ground on streets' carriageways and pavements and in other holes, whose meshes follow it). The game
  installs the one its tiles draw; any other world (headless, previews) gets the sim's answer.
  `ND_SIM_GROUND=1` puts things back on the sim's ground to compare. Cars stay on `car_height_at`
  (their road). `terrain_height` is the flat map's natural land, and `World::ground_at` (industry) is
  the soil, not a height. Probe: `nd_procgen/examples/ground_height_probe.rs` (`ND_PROBE_OLD=1`).
- **Interchanges** [interchange]: slip roads (`Segment::ramp`) are grade-separated from what
  merely crosses them, like the highway (`roads::WayClass`, `roads::separated`): a street or the
  railway crossing a ramp passes under it (the ramp's vertex over it is lifted), so a street drawn
  under a highway with ramps no longer cuts the ramps into junctions (which ended the ramp there
  and made the rest a town street). A ramp meets the highway only by its ends, other ramps (forks
  and merges, and one-way streets being laid), and paths at grade (people cross a slip road at its
  foot); a street meets a ramp where an end is dropped on it or a control point is put right on
  one of its nodes (`SNAP_EXACT`, 1 m: a street drawn through a ramp's end is its terminal). Road
  ends (`RoadNetwork::end_target`) prefer a way at their own level (within 4.5 m) of everything in
  reach, so an end dropped where a viaduct passes over a street joins the one at its level; only
  with none at its level does it come up or down to another (a raised road ramps down to the
  road it is dropped on). A path end lands on the highway or a ramp only with no other way in reach. Ramp easing
  (`ease_ramp_ends`) scales the lead to the ramp: 45% of how far the ramp's next point lies along
  the highway, 15 to 40 m, then rounds the bend with a few points; it is idempotent and the
  holograms lay what they draw through the build's own `lay_way` (`World::lay_preview`, r30-roads), so the preview is what is built (a fixed 40 m
  lead on a short diamond ran each ramp alongside the highway up to the street under it and then
  hairpinned onto it over the street's asphalt). A gore's hatching stops where the ramp's first
  piece ends. The Road tool's **Interchange** preset (Build window, Roads > Highways) lays a diamond
  from two clicks across the highway (`World::plan_diamond`, `add_diamond`): the cross street
  under the highway (kept if one runs there already), and per carriageway an off-ramp leaving it
  150 m before the crossing and an on-ramp joining 150 m after (`DIAMOND_SPAN`), on its outer
  side, meeting the street at one signalled junction 55 m out (`DIAMOND_TERMINAL`), with a 40 m
  lead beside the carriageway and an easy S into the street square. The hologram is the whole
  diamond; it is refused, with a red pin and label at the spot, when the line does not cross the
  highway or crosses it more than 40 degrees off square, the street is too short for the
  terminals, the highway bends or ends near a join, a ramp would cross another road, or another
  road already joins the highway there. Remote: `add_interchange {from, to, check?, implement?}`;
  dev `rebuild_roads` lays the roads again from the plan with the current rules.
- **Raising roads while drawing, and pillars** [tools]: with the Road tool, `]` raises and `[`
  lowers the next point by 2 m (as Page Up / Page Down; the camera's bracket zoom gives way while
  the Road tool is out); `Shift+]` / `Shift+[` move the whole road drawn so far, its placed points
  and the next one, together. A raised way stands on concrete columns planned along its built
  polyline (`nd_sim::pillars::plan`, a shortest path over 1 m samples): about 24 m apart
  (`PILLAR_SPAN`), never more than 42 m between supports (`PILLAR_MAX_SPAN`, the structural
  limit; a raised end needs one within 10 m), none where the deck is under 2.5 m up (it lands on
  its ramp). Each sample is a site (`World::pillar_site`): a road, path or track below the deck
  (with its pavements and a junction's corners, 1.6 m footing clearance) or a facility or one of
  the city's own structures (plants, depots, stations, services, docks, hubs) or a park blocks a
  column; an empty lot is taken (it leaves the zoning); a grown building is bought out, and costs
  the most, so the plan shifts columns onto open ground or empty lots first. A stretch with no
  site for longer than a span may be is a gap: the preview draws the deck red over it (and a red
  band on the ground), the sub-pane says why, and implementing is refused (`World::pillar_refusal`,
  also on a trial rebuild, so a ground road laid under a viaduct where its columns stood is refused
  too). The columns are planned on the way as the network lays it (`RoadNetwork::as_built`): an
  end dropped on a road lands on it at that road's level, so a raised road ramps down to the road
  it joins and needs no column at that end; an end left in the air needs one within 10 m, and its
  refusal says so ("ends in the air over a road at ..."), apart from the span gaps. The plan view
  runs the very check implementing runs (`World::project_check`, the trial rebuild included) on
  the active project whenever it changes ([r28-plancheck] the check is the implement itself on an
  exact copy of the city, `nd_sim::Trial`, run off the frame once the plan has rested 300 ms and no
  drag or stroke is going on, `nd_app/src/render/plan_check.rs`; the last result shows until the
  new one is in, and implementing swaps in the trial's city when the city has not changed since):
  what would be refused is red on the map with a red pin
  and a label at the spot, and the toolbar says "Will be refused: ..." with a button that flies the
  camera there; a refused implement reads "Project 1: 0 of 1 roads built, nothing changed. ...".
  The preview shows the columns where they will stand, orange (with the lot outlined and the
  building named in the sub-pane) where one buys out a building. A deck at least 6 m up at both
  ends of a piece (`pillars::SPAN_LEVEL`, `RoadNetwork::spans_lots`) spans over the lots under it:
  it takes no corridor from the parcels; a building taller than fits under it (`floors_under`:
  deck, roof and 3.6 m storeys) is bought out, growth there is capped to what fits
  (`World::deck_cap`, in `height_cap`), and a lot under a deck too low for a storey goes. One of the
  city's own structures under a deck refuses the road unless it is a building of storeys that fits
  (a plant, a station or a dock never). Columns are kept on the world (`World::pillars`, serde
  default) with the key of the way they carry, so a way drawn again the same keeps them where they
  stood while each is still clear; a save from before pillars plans them on load without pulling
  anything down. `terrain::viaducts` draws each column at its deck's height (a highway hoisted by
  the grading alone keeps its evenly spaced columns).
- **Intersection editor** [tools]: Edit mode, click a junction or a crosswalk (Ctrl+click still
  grabs a control point there). A modal (`ui::junction`) with a top-down orthographic render of the
  roads only (`render::junction_view`: a camera on its own render layer, which the road, lane-arrow,
  path and footbridge meshes are on as well as the main one, filming into an image egui shows; the
  wheel zooms) with each arriving street's lane arrows and the crosswalks over it, clickable, and
  beside it: signals (auto / signals / none), each phase's green (5..90 s), the protected left
  (when needed / always / never, 3..30 s), left turns allowed or forbidden for the whole junction
  or per street, lane permissions per lane (L, S, R toggles: the player's lane arrows, checked as
  `set_lane_use` checks them), and per crosswalk an upgrade. The junction's settings, lanes
  included, are one `junctions::JunctionSettings` kept by the traffic (`Traffic::junctions`,
  anchored by the junction's position and the directions its streets leave it, applied on every
  lane rebuild; an approach set lane path by lane path has its arrows and its left ban read off
  the paths, `LaneNetwork::lefts_closed`): a forced signal, the greens on `Intersection::greens`, the arrow mode
  and length, and banned lefts taken out of the approach's offered movements). Crosswalk upgrades
  are `junctions::CrossingRule`s on the world (`World::crosswalks`), applied to the walk graph after
  every build (`WalkGraph::apply_upgrades`):
  - a push-button signal (`Crossing::button`): a walker at the kerb presses it and waits; 3 s later
    traffic gets a red (a hold on every lane over the crossing) for 12 s, then at least 20 s of
    green (`pedestrians::ButtonLight`). Nobody pressing, nobody stopped;
  - a footbridge (`walk::Footbridge`): a walkway 6 m up a little to the side of the crosswalk and
    stairs from each end along the pavement, away from the junction. The walk graph gets raised
    nodes (`WalkNode::level`) and raised edges (`WalkEdge::raised`, listed in `WalkGraph::raised`):
    generic, so skywalks between buildings can join the same network. Raised nodes are never
    snapped onto (their stairs reach them). A walker on the bridge crosses no street, so holds no
    one up; crossing at grade under a bridge costs `BRIDGED_GRADE_PENALTY` (30 m) more in the
    route search, so walkers take the bridge when it costs them only a little more. Walkers are
    drawn at their level on the leg they walk (`World::footing`); the bridge itself is
    `nd_procgen::footbridge` (deck on columns, glass balustrades, steel rails, neon strips, stairs),
    drawn from the same floors ([r45-crowd]: "Room for everyone").
    [r39-roads] Its ends and stairs stand off every street's lanes (`WalkGraph::footbridge_plan`):
    where the crossing itself ends on asphalt (an arm cut in short pieces, a sharp corner), the
    bridge stands at the first clear place further out along the street.
  The remote API's `intersection` command reads and sets all of it.
- **Depth view** (Underground / Ground / Sky, U cycles, top bar): one rule (`render/depth.rs`,
  [r39-roads]): everything drawn is on the surface unless it carries a marker, and the Underground
  view does not show the surface. `depth::below()` marks what lies below ground (road tunnels, the
    metro, the see-through streets; cars, units and people while they are in a
    tunnel or down on a platform), `depth::both()` what belongs to both views (the information layers, the sky, trains and
    aircraft, which go see-through there), [r45-cars] `depth::mark()` what is in the city for the
    player's eyes only (the tools' holograms, the selection's shell; `surface_mark()` for one seen
    above ground only): photo mode looks at none of these. What goes along with a car as its own entity (smoke, hazard
  lamp, towed car, light trail) carries `depth::OfCar` and follows its tunnel. A new renderer on
  the surface needs nothing. It is done with render layers (the camera and the sun look at layer 0
  or at `UNDER_LAYER`), so nothing's `Visibility` is touched. `status`'s `render.underground` lists
  what the view is drawing by kind (`seen`) and anything of the surface that got through
  (`surface_seen`, empty). Underground draws surface roads as faint outlines and shows the tunnels (drawn as their own street layer, `StreetLayer::Underground`; each layer draws
  only its own roads' crossings, beacons and signal posts). A road tunnel is a tube
  (`street::bore_shell`): a horseshoe of concrete lining (straight walls to a 2.6 m spring line,
  then a half ellipse whose rise grows with the width, up to 4.6 m), darker lining bands every
  14 m, an invert under the carriageway and a lamp line high on each wall. Every face of it looks
  into the tube and the materials cull back faces, so the half nearer the camera is never drawn:
  from above the vault is cut away, from the side the near wall, from any angle, and the cars
  inside show against the far wall. It is built with the rest of the street meshes when the
  roads change (no per-frame work) and wears the shared Concrete material, so heat vision and the
  focus views swap it like everything else (`render/swap.rs`). Its traffic shows too:
  the cars in them: a car is in the tunnel layer by the lane it is on (`World::car_in_tunnel`),
  hidden above ground and shown below, not by its height (near a portal, where the cutting is
  graded down to the road, cars and wrecks used to show above ground and vanish below). The Tunnel preset switches to it, other presets back to
  Ground. Sky is a placeholder. The metro (see Subway) shows here: its bores, platforms, shafts and
  trains carry the tunnel tag.
- **Highway and the map edge**: two carriageways cross the map at
  y = 420 from the start; through cars enter at the map edge and leave at the far one.
  A new map has nothing else: no streets, the player builds the rest. Every way whose end reaches
  the map edge (`landscape::MAP_EDGE`) runs on straight to `WAY_REACH` (5 km out), beyond the fog
  (`SIGHT`, 2.6 km) from anywhere the camera may be (`CAMERA_BOUND`); those far ends are the only
  places vehicles from elsewhere appear and leaving ones are removed (through traffic, newcomers'
  cars, lorries, trains; ships leave the same distance out). Dead ends on the map lead nowhere.
  Newcomers need a way in: a street joined to the highway by ramps, a road off the map edge, or a
  working station; walkers arriving by road are set down at their door. Through traffic on the
  highway carries on across a road rebuild. The ground and water beyond the map are drawn out to
  the horizon, graded to the ways that run out there and never over them (no walls hold it). Docks
  (`nd_sim::ports`) stand on the shore with a pier and a street stub, take over grown lots, and work
  once their street reaches the city. [dock-access] They need only the water's edge: one not set
  down by a street lays its own access road (`Port::stub`, a 1+1 street with pavements from its gate
  14-32 m inland, turned up to 60 degrees or shortened round water, buildings and other docks) whose
  free end is marked for the player to draw a road onto. Off the roads a ferry terminal's boats
  still sail (`Port::sails`) but carry no one (nobody steps off or is sent there; residents back
  from a day out are set down at home), nothing lands at a port, nobody is hired. A dock or station
  over zoned ground takes it out of the zone and is drawn as itself at once (it never inherits
  the clearing); a dock can be bulldozed, giving its ground back to the plan: freighters route by water (river centrelines, tributaries
  joining, mouths opening on the sea) from off the map to the berth and back, landing imports for
  lorries; ferries run terminal to terminal or out to elsewhere with fares. A ferry terminal must
  stand on water that reaches the map edge; it is given one or two towns off the map
  (`ports::RemoteTerminal`, named from a list per edge) beyond the edges its water reaches
  (`Landscape::water_routes_out`: a coast reaches only the edge its sea opens onto, so a terminal on a
  west coast sails west; a river running off both sides reaches both). [r42-transit] Locals come to the pier by the minute
  (`World::pier_rate`): these are a formula, not residents on a trip of their own (who wait on the
  pier too, and board first). Every 90 minutes a twelfth of the people whose pier it is come, those
  living within 500 m with no other terminal nearer (each counts at one terminal, whichever of its
  boats they take), at most enough to fill one boat, more in the rushes and fewer in the evening.
  They wait up to `PIER_PATIENCE` and take the next boat with room; those who give up are counted. A
  terminal sails every 90 minutes until the player sets a headway, down to a boat every 20 minutes,
  or asks for a service that follows its riders (above). It may have as many boats out as its
  shortest headway takes on its longest run, across town or to a town off the map
  (`Port::longest_run`, `World::ferry_fleet`: two to six; each past two costs `FERRY_BOAT_PER_DAY`
  on a day it sails); a passenger boat turns around in 12 minutes, a car ferry in 20. Its ferries take turns
  between those towns and the other terminals in town; a run off the map sails out over the edge
  (hurried along out of sight), stands at the far pier and comes back. Visitors who come by water
  ride in on it and step off when it ties up; on the morning boats commuters come for a shift at
  businesses near the terminal short of staff (they count as staff, the business pays them 50, and
  they walk back to the pier after five); residents living near a terminal take day trips out
  (`Activity::Abroad`) and come back on an evening boat. Everyone leaving waits on the pier for the
  next run out. One terminal is enough for all of it. [r18-ferries] Islands (`world/islands.rs`)
  carry their real traffic: a car ferry (large terminals at both ends) takes residents' own cars
  and emergency units from its marshalling lanes (`Ports::car_queue`, rows beside the hall, drawn;
  units first, then in turn, as many as the deck holds beside the lorries; `world/car_ferry.rs`),
  and they drive off and on at the far side; an emergency unit in the lanes gets a boat at once,
  day or night. A sailing sent before its headway is up (a crowd of 40, the last sweep, an
  emergency) is an extra one and costs `FERRY_RUN_COST`. A trip may take two boats, changing on a
  network between; a terminal serves every walk network within 90 m of its gate (across its
  forecourt). Waits on the piers are timed (residents and cars from arriving, the other riders
  from the last boat). The Lines window and the terminal's inspector say why the next boat goes
  when it does (its turn, called, an extra sailing, an emergency) and who is waiting. Hydro (river current at
  least 0.8 m/s, output scales with current), tidal (sea shore, two tides a day) and geothermal (hot
  spot, scales with heat) plants extend `PowerPlantKind`.

### Liveability and the rent and wage markets [r23-market]

`world/liveability.rs`, at midnight after the households' day (`daily_liveability`). Each home's
place (`Building::place`): health cover, safety (crime heat within 150 m), minutes on foot to a
park, clean air (the land value's nuisance). A household adds mood (weight 2), a school when it
has children, the commute (km to its jobs) and its rent share. The city's mean score sets the
arrivals pull (`Liveability::pull`, x0.6..x1.4, with the tax pull); newcomers and movers take the
better two thirds of the homes of their tier (`better_places`). A household under 0.5 for five
days moves to a place at least 0.15 better or leaves (`LeaveReason::Unhappy`, worst part in
`Liveability::left_by`; at most one in 400 households a day). Rents: `Building::rent_adj` follows
the vacancy of its tier in its 400 m square (target 6%, -45%..+30%); wages: `Building::wage_adj`
per sector (industry, commerce, entertainment by tier) with unfilled jobs against the jobless
(-15%..+20%, and under the city's pay for the same tier: `wage_adj_max`, so city services can
still hire). Every housed worker's pay is worked out again from `Building::wage` each midnight
(`daily_services`), so the markup reaches people already in work, a step of 1% a day up and
0.3% down at most (pay is sticky downward). A home that changes tier or stops being a home drops its rent markup at the next midnight
(`Building::rent_adj_tier`). Mood mends toward 0.6 by 8% of the gap a night (`home_mood_step`,
was a flat +0.01), so a home with a lasting nuisance (overflowing bins, crime nearby) settles at a
mood that matches how bad it is and recovers once it is fixed. Who acts on unhappiness is a hash
of household and day; the better home is chosen with the world's seeded RNG, like every move.
City Data > People > "Why people come and go"; `report` > `liveability`.

### Stress [r24-stress]

`crate::stress` (rules, real-world anchors) and `world/stress.rs` (the city). Each grown-up has a
slow `Citizen::stress` (`0..1`): at midnight (`daily_stress`, inside `daily_liveability` after the
places are refreshed) each lived-in home's exposures are measured once (`measure_home_exposures`:
road noise from `road_log`'s last 24 h of vehicles per street piece, at the home's middle and
street front, rail from the trains that ran, aircraft from each working airport's movements along
its runway axes, loud venues as night noise, building sites by day, dirty air from plants, works'
dirt and busy-road exhaust, crime and park access from the place parts), then each adult's day is
read as strains against the WHO 2018 guidelines (road Lden 53 dB, rail 54, aircraft 45, night 40;
15 dB over is a full strain), the trip to work (`Commute::work_minutes`, 30 min free, 90 full),
jams (car pain), the job (Karasek: night shifts, `role_strain` by role, shifts over 9 h), money
(rent stress, debt, out of work), crowding (household size over the tier's room) and fear of
crime; eased by a park on foot, quiet, an outing in the last day (`Stress::outing_day`) and
household and friends. The level moves 15% of the gap a day up and 10% down; sensitivity 0.8..1.2
by seed. Effects (all bounded): mood -0.02 x level a night; illness risk x(1 + 0.6 x level); a sick
day with chance 6% x level² (stays home, `apply_decision`); staff output short by 0.15 x level each
and 1 for the off sick (`StressState::work_drag`, hourly production); over 0.7 with the job among
the causes a 3% x level daily chance to quit (`lay_off`, at most one in 800 workers a day);
`LiveFactor::Stress` (weight 0.75) in liveability, so the unhappy-leaving path counts "stress";
drivers' patience x(1 - 0.4 x level) in `step_rage`; crime at a home x(1 + 0.3 x residents' mean
stress). Shown: the person card line ("stressed: noisy street, 90-minute commute, night shifts"),
the People map layer `stress`, City Data People > Population "Stress" (history, by class, by
district), `report.stress`, `inspect` citizen `stress`. Deterministic (hash rolls); old saves load
calm. The trip to work is recorded only from home (`Commute::from_home`) and smoothed
(`note_work_trip`); `shift_lead` is the trip + 10% + 15 min (25..150), an hour while unmeasured.

[r25-realmin] **Real minutes.** The clock runs 15 times faster than the motion (a tick is a clock
minute but `traffic_seconds_per_tick` = 4 s of movement), so people judge time as it really passes:
`WorldConfig::real_minutes(clock)` (= clock x 4 / 60; 1 at real time) and its inverse `clock_minutes`
are the one conversion. Converted: the commute strain (30 to 90 real minutes), the stress card's
"N-minute commute", the Commute map layer (5 to 20 real minutes), the person card ("7 min to work"),
the chat card's trip minutes, `inspect` `work_real_minutes` / `last_trip.real_minutes`, the ridership
report's `*_real_minutes`. **Built but off:** what a dollar is worth against a minute.
`World::real_money_weight` (300 / income real minutes a dollar, returned as clock minutes because the
rest of a mode or parking choice is reckoned on the clock) is used only when `REAL_VALUE_OF_TIME`
(world/cars/parking_hunt.rs) is on; it ships off, so `World::money_weight` still weighs a dollar as
300 / income clock minutes (todo.md "[r25-realmin] Mode choice money vs time in real minutes"). Every
option builder weighs through `trips::option_cost` either way. On the clock (schedule): `shift_lead`, timetables,
headways, opening hours, give-up waits. Not converted yet (filed): the remembered pain of a mode
(`end_trip`, bad half-hours with allowances read on the clock) that the habits (buy a bike, sell the
car), jam stress and the memory texts read.

[r25-realmin] **Ferries never wait on each other for good.** A big ship within `BERTH_HOLD` of the berth
it makes for holds off while another lies nearer it (`World::berth_holds`, worked out for all ships at
once each tick). Two car ferries home to one terminal, each crossing to its own side of the pier, could
each be nearer the other's berth than its own and both hold for good; with every ferry for that pier
queued behind them, `ports::MAX_SHIPS` (12) big ships were out and no boat sailed anywhere in town (the
island city on day 65: ferry riders 16,000 a day to 800, islanders cut off from the mainland grocers,
hunger departures doubled). Of such a pair the lower id now goes in.

## The social layer: people talking, friends and feuds, crews and clubs

`nd_sim::social` (data and pure rules), `world/social/` (the systems), `world/social_tests.rs`.
People who share a bench, a bar, a workplace, a bus or a few metres of pavement get talking; how
it goes builds friendships and feuds; friends and enemies then act differently; friends with a
passion in common form groups that make things in the city.

- **Ties** (a `Circle` per citizen in `World::social.circles`, at most `MAX_TIES` = 16, the
  weakest dropped first, never a partner): affinity (-1..1), familiarity (0..1), trust (0..1),
  when, how and where they met (a bench, a bar, a park, work, a friend's home, transit, the
  street, a club), talks, romance (`spark`), money lent. The label is derived: stranger,
  acquaintance (familiarity 0.08), friend (affinity 0.3 and familiarity 0.25), close friend
  (0.6 / 0.5), partner, rival (-0.25), enemy (-0.55). Household members have no ties (they are
  family). Ties and conversation notes are saved as tuples to keep saves small.
- **Compatibility** is fixed per pair (`compatibility`): the gap on each personality trait
  (sociability and hedonism weigh most), age (three decades apart rarely click), class (rich and
  poor rarely agree), the strongest shared interest (`interests`: music, sports, books, art,
  business, gardening, the neighbourhood, from personality, age and class) and a little chemistry
  from a hash of the pair.
- **Encounters** (`step_social`, every 3 ticks): everyone out of the house is put in a spot: a
  venue, a stadium, a bench, a park, their workplace, a home with a guest in, a bus or train, a
  stop, a 4 m cell of pavement. Spots are sorted, and within each a few pairs (three at most) are
  drawn by a hash of the tick and the spot; at most `TALK_BUDGET` = 48 conversations a round, so
  the cost is bounded and never O(n^2). A pair talks with a chance by setting (a friend's sofa
  0.25, a bar 0.16, a bench 0.12, the park 0.07, a bus 0.025, work 0.02, passing in the street
  0.012) times sociability, more for friends, much less for enemies (unless drunk); the same pair
  not twice within 45 minutes. Adults talk with anyone grown up, teenagers with their own age,
  small children not at all.
- **A conversation** (`converse`) has a topic from their lives (work; rent, more when either is
  squeezed; the city's concern of the week; the news; the game, at the stadium above all; a place
  they both know; gossip about someone both know; music, art and books by shared interest; the
  weather; family) and an outcome: agreement, laughter, flirting (adults near in age, single), a
  favour (someone in need, and trust between them), an argument, insults, now and then a fight
  (enemies with drink or a rebellious streak, in a bar, a park, the street or at work). The chance
  of it going well grows with compatibility, existing affinity and mood and shrinks with a touchy
  topic between classes and with drink. Affinity and trust move by the outcome and drift towards
  compatibility; familiarity grows. Becoming friends, close friends, a couple, rivals or enemies
  is remembered; every talk goes in the citizen's last six conversations. Gossip moves the
  listener's feeling for the third person towards the speaker's (by trust); a bad word about a
  place costs its reputation a little. A fight is an assault: counted as an offence and reported
  to the police (`report_crime`); both remember it.
- **What it changes**: `choose_place` adds `social_pull`: friends there now (+0.15 each, two at
  most) and friends who are regulars (+0.06), an enemy there now (-0.6) or whose regular spot it
  is (-0.2), a band playing tonight (+0.35 plus its reputation; +0.9 for the band's friends, +2
  for the band). From 11:00 to 22:00 (`plan_outings`, hourly at :25; daytime only for those
  without work) a free, sociable person may meet a free friend at a place they both like: living
  within 700 m, one calls round and they walk there together at the slower one's pace
  (`social_pace`); otherwise both go. With nowhere both like, one pops round to the other's home.
  In the park a friend sits on a friend's bench if there is room (`seat_by_friend`), and close
  friends and partners can come along on an outing (`bring_company`). At midnight: the jobless
  are taken on where a trusted friend works, a household squeezed by its rent moves to a cheaper
  flat where a friend lives, the broke borrow from a friend with savings (paid back when they can;
  a debt left too long sours it), and a partner living alone moves in with the other
  (`move_into_household`). Ties fade without contact (familiarity after 2 days, affinity after 5,
  grudges slower); a word exchanged once is forgotten after three days.
- **Groups** (`Group`): each midnight a few people with two friends or more and a strong passion
  (0.45) start a band, sports club, book club, street-art crew, startup, community garden group
  or neighbourhood association with the friends who share it (three people, two for a startup;
  neighbours within 450 m for an association). Kinds already common are less likely. A group has a
  base (the place of the right kind its members like best), meets every few days at 18:00 (those
  who turn up grow closer), recruits members' friends who care (never someone with an enemy in
  it), builds momentum from its members' passion and meetings (cooling 5% a day) and at its kind's
  threshold makes something: a gig at its venue (news, the venue's name up, a crowd drawn that
  night), a match in its park or a reading at its café (the place's name up), a mural (painted on
  the street face of a building near the members; land value +0.02 x quality near by, less
  where the land is dear), a community garden on a vacant lot (land value +0.025; lost if the lot
  is built on), a business (the members' pooled savings, 40% up to 2,500, open a venue, bakery,
  gadget shop or office on a vacant lot near the founder, who owns it), or a petition to the
  player (`Ask`: more police, lower rent, a safe crossing, clean streets, a park, jobs, quiet;
  quoted in the complaints). A petition the city answers (checked daily) cheers them up; one
  ignored for three days becomes a protest at the nearest civic building (else a park), members
  and friends marching at 11:00; after eight days it lapses. Rivals inside a group cost it
  momentum and may split it: the one with fewer friends in it walks out with those who like them
  better, starting a group of their own when there are enough. A group with no momentum for ten
  days, or fewer than two members, folds.
- **Visible** (`ui/social.rs`, `render/social.rs`, `nd_procgen::social`): speech bubbles over
  people talking when the camera is within about 320 m (an icon and the topic; within 90 m the
  line said; red for a fight; at the door of the bar when they talk inside; overlapping ones
  stack), a note over a venue while a band plays and a fist over a protest; murals and gardens.
  A mural is painted on its building as drawn (`nd_procgen::social::facade_spot`): the
  building's geometry is generated again, its walls facing the street grouped by plane,
  anything drawn within 3 m in front of a wall (windows, frames, signs, balconies, AC units)
  marks cells there off, and the largest clear rectangle (up to 16 x 12 m, at least 3 x 2.4 m,
  lower and nearer the street preferred) takes the paint; a wall with no clear stretch is
  painted round its windows. The design (`paint_mural`) keeps a crew's palette, motif (a
  synthwave sun, a figure, a face, an eye, rings, waves), rays and skyline or hills from wall
  to wall, laid out per mural from its seed: gradients and soft spray edges from vertex colours
  on a grid of up to 40 cells a side, crisp neon strokes (Glow), the crew's tag in block letters
  with a drop shadow, two lamps over the top. A second, unlit copy of the paint is shown only
  after dark (daylight under 0.35), so the mural reads floodlit at night. Poorly regarded crews
  scrawl a tag instead. Only a mural with no wall to paint (a vacant lot, a glass front) stands
  on the old free-standing wall, painted the same way.
  The person pane lists friends and foes (clickable, coloured by bond, how and when they met),
  their groups and recent conversations ("talked rent with Mara Okafor at The Blue Lantern:
  agreed"). City Data's People › Social has the day's counts, a friendships chart, pairs by
  bond, every group (members, base, works, momentum) and petitions to the player; social news
  toasts.
- **Determinism**: every roll is a hash of the pair, the tick and a salt; the world's random
  stream is drawn only when a startup opens its business (`build_on_as`, as other founders do).
- **Numbers** (the perf probe's 4,000-person city with rule minds, days 5 to 18 after loading):
  6,000 to 8,000 conversations a day, about three in four warm; 200 to 300 new friendships and 75
  to 120 feuds a day once going; after two weeks about 1,300 friend pairs, 1,000 close-friend
  pairs, 170 couples, 450 rival and 280 enemy pairs; 10 to 25 meet-ups and a few home visits,
  jobs through friends and moves-in a day; two groups formed a day, their first works after about
  five days. Cost: about 0.1 ms a tick.

## Minds and the LLM plan

```
trait MindProvider {
    fn decide(&mut self, ctx: &MindContext) -> Option<Decision>;
    fn poll(&mut self) -> Vec<(CitizenId, Decision)>;   // async results
}
```

- `RuleBasedMind` answers instantly for everyone. It produces a `Decision { intent,
  thought }`. The thought string is the exact slot an LLM fills later.
- `LlmMind` wraps a `MindBackend` (anything that can take a prompt and answer later).
  Only citizens marked *spotlight* (the ones you inspect, or notable ones) get LLM
  calls. Requests are batched and asynchronous; until an answer arrives the
  rule-based decision stands in. Answers are structured (intent + thought + optional
  new memory) so the game can act on them safely.
- Memory stream per citizen, in the style of generative agents: arrivals, job
  changes, places visited, notable events. Prompts include the last few memories,
  the personality, the time of day and the city's state.
- Later: dialogue when you click a citizen, citizen-to-citizen gossip that
  propagates memories, LLM-authored shop names and ads, district reputations.

## Rendering

- Y-up world. Sim `(x, y)` maps to world `(x, 0, y)`.
- Terrain: flat basin for the city, procedural hills around it.
- Surfaces: every primitive a generator emits lands in one of sixteen surface buckets
  (concrete, plaster, brick, stone, panel, metal, rust, glass, wood, tarp, asphalt,
  paving, dirt, foliage, matte, glow), plus seven weathered variants (worn concrete,
  plaster, brick, panel, metal, paving, asphalt) whose textures bake in stains, drip
  streaks, cracks, worn-through paint and rust bleeding from fixings. Low-tier buildings, decayed ones and streets on cheap
  land are moved onto the worn materials wholesale (`Geometry::weather`), so grit costs
  no triangles. Each surface is a material with a procedurally
  generated, seamlessly tiling colour texture and normal map (`nd_procgen::textures`),
  roughness and metalness. Meshes carry world-scale planar UVs (horizontal along a
  wall, vertical up it), so brick courses line up across a facade and nothing has to
  be unwrapped. Vertex colours set the hue; the textures are grey. Glow stays unlit
  with mildly HDR vertex colours and low bloom.
- Parcels: the road corridors are subtracted from the land within reach of the roads
  with polygon booleans (`geo`), so a curved road removes exactly its own strip. Long
  straight frontages are first chunked where the coordinate along the road is a
  multiple of 96 m and every chunk seeds its own random stream from its own shape, so
  works elsewhere never move a parcel: the same road gives the same parcels. Road corridors are one
  mitred polygon per chain of road pieces, so a curve's edge is smooth. Rows one lot
  deep are peeled off every road frontage at once as a union of strips along the road
  edges (nothing can fold over on a bend), the first frontage claims the corners, and
  rows deepen while the leftover core would be a thin strip so facing rows meet in the
  middle. Each row is cut across at lot width perpendicular to the local road, cuts
  that would leave a sliver or a lot without frontage are moved along, thin strips
  squeezed between rows are halved and folded into the neighbouring lot that shares the
  longest boundary (while the result stays convex and at most three lots deep), and
  sharp inward corners get one straight cut. A parcel is usable
  only if an edge of at least six metres lies along a road and its shape is compact;
  anything else (block cores, slivers, land behind other lots) is kept as landlocked,
  unusable ground that nothing is ever built on. Parcels keep their exact outline, so
  lots on a diagonal road are trapezoids and corner lots are triangles, and buildings
  extrude the parcel polygon.
- Architecture: every (land use, tier) pair has its own family of styles, picked by
  weight from `assets/rules/buildings.ron`, assembled from a shared parts toolkit
  (`nd_procgen::buildings::parts`: facades, windows, storefronts, signs, LED screens,
  balconies, fire escapes, roof gear, fences, tanks, pipes, cranes, vehicles, trees,
  stalls, string lights) and a dense-city kit (`buildings::kit`: footprint cells,
  crammed windows with cages and AC boxes, signs hung out over the pavement, antenna
  forests, sky bridges, glowing crown outlines, laundry poles). Forty-seven styles:
  - Residential: the Stacks, Kowloon walled blocks, capsule hotels, walk-up tenements,
    brutalist blocks, balcony slabs, courtyard blocks, Hong Kong pencil towers, Shanghai
    twin slabs, stepped hillside terraces, crystal towers, glass castles (clusters of
    faceted crystals with cut crowns, replacing the old stone keep), garden towers,
    Ghost-in-the-Shell glass terraces, Akira megastructures, villa clusters.
  - Commercial: shophouse rows, market halls, night market arcades, retail blocks,
    podium offices, pencil towers, neon towers, corporate slabs, twist towers,
    cantilevered malls, glass terraces, megastructures.
  - Industry sub-zones have their own looks, chosen by the business: farms (fields in rows,
    a barn, silos, a greenhouse), oil fields (pumpjacks, a derrick, stained ground, a flare),
    refineries (columns, pipe racks, tanks, flares), container yards (stacks, a gantry, a
    loading lane), fish processing (sheds, an ice plant, crates, a boat on blocks) and truck and
    bus lots (marked bays filled to the sim's occupancy, a fuel island). Families `Farm` and
    `Logistics` join the adjacency table: farms cluster and shun heavy industry.
  - Industrial: junkyards, rusted warehouses and garage workshops (low), saw-tooth
    factories, tank farms and flatted factories (middle), datacentres, container depots
    and semiconductor fabs (high).
  - Entertainment: shack bars and night markets, clubs, cinemas and neon towers,
    casinos, arenas and megastructures.
  - Civic: precinct houses, ministries, libraries, courthouses, monuments, and the
    brutalist side of the state [pt-visual]: civil defence bunkers (battered concrete,
    slit windows, blast doors under a visor, searchlights, a barbed fence), ministry
    towers (an inverted ziggurat of finned concrete floors over a columned glass lobby,
    the emblem, a lidless eye in a ring, on the crown) and surveillance bureaus (a near
    windowless dark monolith with lit slits, a camera ring and a radar dome).
  - Monuments the player places (`buildings/monuments.rs`) [pt-visual]: by tier a menu of
    obelisks with glowing pyramidions and neon bands, colossal figures in long coats with
    a raised torch and a lit visor, triumphal arches facing the road with neon down the
    piers, memorial plazas (a dark wall of lit names, an eternal flame, a field of
    stelae) and an upright halo ring round a floating crystal; the seed picks one.
  - Courtyard blocks are a ring of wings, one quad per lot edge sharing its inner corners
    with the next (`residential::courtyard_ring`), so every outer and inner face has a
    wall behind it (wings used to be boxes shortened on a wedge while their windows ran
    the whole edge). A garden tower on a big lot with under seven floors is a garden
    courtyard instead: white plaster, tall glass, a pool court and planted wing roofs.
  - Roofs [pt-visual]: `parts::green_roof` (sedum, shrub beds, a gravel path) on high-end
    podium offices round the tower and on every setback of a high-end slab;
    `parts::solar_roof` (rows of panels with a walkway every fourth row) on high-end
    data centres (one row of chillers kept) and on high-end podium towers.
  - Park: scrub lots, gardens, plazas.
  Everything is attached to a surface: roof gear uses the roof footprint, columns hold
  up overhangs, wires run from poles to real units, jacks prop unsupported corners.
  The newer styles change form with their floors (`kit::Form`): a low site gets the
  walk-up or pavilion version, a middle one a podium and slab, a tall one a tower with
  setbacks and a crown. Rules files that predate a style fall back to its built-in
  weight.
- Style adjacency (`buildings::adjacency`): every style has a family (slum, walk-up,
  slab, spire, luxury, retail, office, night, heavy, tech) and a cluster score for its
  own kind; families like or dislike each other. The pick multiplies each option's
  weight by its fit to the site (towers need floors, pencil towers a narrow frontage)
  and by `exp` of the summed affinities of the buildings within 60 m, nearer ones
  counting more. The Stacks and Shanghai slabs cluster; spires, glass castles and
  arenas avoid repeating a neighbour. The renderer keeps a `StyleBook` that resolves
  styles in build order (a building sees only older neighbours), so the result does not
  depend on drawing order and a building keeps its look when a newer neighbour arrives.
- Earthworks that fit the land [pt-visual] (`landscape::earthwork_hold`, `earthwork_band`): a
  highway, slip road or railway eased 3 m or more below the natural land along its middle (a
  cutting) or above it (a fill) is held by retaining walls like a road the player sank: the ground
  is held at the way's height out to a band 5 m past the hard shoulder (pavement for a street) and
  is the natural land beyond, instead of 1-in-2.5 slopes graded up to 160 m out. The cutting walls
  (`terrain::works::tunnel_works`) fill exactly that band, face at the shoulder; a fill's wall
  stands from the land up to a parapet. Ways eased into a gentle slope are graded, never walled
  (walls used to stand free on the slopes 6 m off a highway). The Road tool warns where an
  at-grade leg's land climbs or falls 6 m more than the grade allows (a walled cutting or fill,
  or a tunnel or viaduct instead) and where a straight highway or railway turns more than 35°
  at a point. On a slope a junction pad hangs a 0.9 m asphalt skirt from its edge
  (`draw_pad`), closing the vertical slivers that opened between the pad's straight edge and the
  corners' aprons on their arms' profiles at steep junctions. [r46-tables] The pad itself follows its
  arms from the middle out to their mouths, to 3 cm (`pad_shape`): where two streets part at a narrow
  angle it reaches 40 m, and as one flat slope it lay up to 1.3 m beside what is driven on there. A footpath crossing the track
  (no street) gets a dark rubber panel at the rails' height over the ballast and sleepers, the
  rails flush in it, ramps down to the paving and yellow tactile strips; the crossings' flashing lamps throw a pulsing red point light on the road at
  night (a pool beside the street lamps', a third its size).
- Hillside lots cut to their pads [r15-hillside] (`nd_procgen::lot_ground`): the renderer's ground
  mesh has 8 m cells running straight from vertex to vertex, so beside a levelled lot it rose
  through the lot's floor or hung under it, and next to a walled terrace it ran up the wall in
  zig-zags (the "saw-tooth skirts"). Every lot with a pad (not a park, not a strip mine) whose drawn
  ground near it stands `CUT_FROM` (0.12 m) or more off its floor is cut out of the mesh exactly
  (`lot_holes`, the outline in triangles through `holes::cut_hole_set`, holes binned 16 m so
  thousands are cheap), floored with a flat cap at its pad (both pads of a stepped lot), and its
  sides closed (`lot_ground`): along each edge, from the floor to the ground the mesh draws there
  (`TerrainProbe`: the drawn heights, the mesh's own diagonals, split at every cell edge) or down
  to a lower cut neighbour's floor (the higher lot draws the step). A side under 1 m is an earth
  face; taller it is a retaining wall with a coping, faced by lot in board-formed concrete, stone or
  Hong Kong's shotcrete "chunam" with rows of weep holes (the plots of an estate are one lot to
  this rule [r46-estates]). The sim's own retaining walls
  (`Ground::retaining`) run their face down to the lowest drawn ground in front of them (a wall
  holding the hill back up to the highest), so none hangs over a gap. A lot's earth or gravel fill
  lies on its pad (the back pad behind a step). A strip of ground up to 4 m wide between two such
  lots is cut out with them where it stands more than 0.3 m over both floors, and lies at the
  higher one's; where it lies as far under both it is filled up to the lower one's
  (`lot_ground/seams.rs` [r45-homes]). It runs on around corners and past a third lot's mouth. At
  the hill's own height it was a fin as thin as a wall and up to 12 m tall, or a slit as deep. A
  strip is at least three times as long as wide or shut in on all sides: into a dent in a lot's
  back the hill still runs. What stands on one stands on its floor (`DrawnGround`).
  Cutting walls: a lone 4 m piece between gaps is not drawn, nor a
  piece inside another held way's band (cuttings crossing at a junction), and an underpass's wing
  walls stop where another way passes through them (Route 88 / Neon Parade).
- Complex junctions drawn clean [r27-junctionlook] (`nd_procgen::terrain::earthworks`, Harvey
  2026-12-03, DC2's interchange: "cuttings, on ramps off ramps and these weird blocks"): the
  "weird blocks" were the held cuttings' and fills' walls, drawn as 4 m pieces whose coping
  filled the whole 3.8 m held band at the ground's height a few metres out (tilted slabs floating
  over the grass, gaps wherever a piece touched another way, lone pieces), and the "grassy road"
  was the 8 m ground mesh: a sunken way (the avenue under the highway was sunk by the player)
  held no vertices down, so cells from the hill crossed its asphalt. Now every way in a held
  cutting or on a held fill (not a bench) is cut out of the ground mesh to its walls' faces
  (`earthwork_holes`, mitred where the next held piece carries on) and its edge drawn by
  `held_edge`: a verge from the paving to the face, a thin wall (0.5 m coping, `HELD_COPING`)
  with its top on the drawn ground just behind it at every 2 m and every bend of the mesh (one
  unbroken line, never under 0.6 m over a cutting's way or a 0.9 m parapet on a fill, its back
  face down to the ground), an end face where it stops, and a skirt closing the ground's edge
  where another way's paving or wall band takes the place. [fix pass] The hole runs 0.3 m past a
  node where the way does not carry on, and a floor (`FLOOR_DROP`, 4 cm under the road) is drawn
  under the whole hole in strips, so a junction's corner never shows the sky; a gap of up to 6 m
  in a wall (stations where the coping would lie on another way) is walled over with a thin
  coping (`BRIDGE_GAP`), and a run still under 8 m (`SHORT_RUN`) not carried on by the next held
  way's wall is drawn as a skirt flush with the ground (no loose blocks with end faces at a
  junction's corners). Ground vertices held under a street (or a railway's bed [r46-estates]) are held at its height abreast, then
  lowered by what a triangle around them still stands over a street [r44-bends]
  (`TerrainProbe::pressed`: in a bend, a sag, at the foot of a ramp or where a street leaves its
  bench the chord between two held vertices stood over the asphalt; lowering every vertex to the
  street's lowest within a cell dug the ground out beside the footways of every steep street).
  An underpass's wing walls beyond the upper way's deck are a wall
  with a coping and a grass bank (the land's colour) down to the ground at the cut's edge, not a
  flat concrete apron; under the deck they stay solid as the bridge seat. Probe
  `examples/junction_look_probe.rs` (`complex_junctions`, `junction_look_defects`: ground over a
  road, loose and floating wall pieces, aprons; `uncovered_hole_samples`: points of the holes no
  drawn surface covers; `footway_edge_dips`; the walls before r27 counted the same way with
  `earthwork_wall_pieces_4m`), tests `sunken_avenue_is_clean`, `sunken_avenue_junction_is_clean`,
  `sunken_slip_road_has_no_loose_blocks`. Benches keep their own walls.
- Water drawn where the sim says water [r15-water]: the sim's water is exact (`Landscape::is_water`),
  but the works beside it (a town raised to its bridges' 7 m decks, a quay street on fill) spread
  their side slopes over the river's free ground cells and filled 14 m streams to 4-7 m, drawn as a
  brown strip of bed colour though the sim still called them rivers. `Ground::build_with` now holds
  every free cell the sim calls water to its natural bed, at most `WATER_BED_MAX` (0.6 m under the
  sheet), marked `Fix::Quay` (`keep_water_open`; lots, road cores and causeways keep their heights;
  ground is rebuilt on load, so old saves are repaired). The 8 m render mesh still ran from a high
  bank vertex to a bed vertex metres into the water, so `nd_procgen::water_edge` cuts every piece
  of shore (6 m pieces along river banks, lake outlines and the sea's shores) whose strip, 12 m
  into the water or the whole of a narrow river, is drawn over the sheet anywhere, plus a piece
  either side, out of the ground mesh (`holes::ground_holes`; not an open coast's beach nor calm
  water's sand on low ground, unless two cuts leave less than `SAND_ROOM` of it), and draws it in
  `waterworks`: a stone quay wall with a wet dark band below the waterline and a coping where the bank stands
  over 1.4 m (`WALL_FROM`), else an earth bank shelving 1 m into the water, and the bed below.
  [r45-shore] A quay stands only where a paved street or a lot comes within 15 m of the water
  (`QUAY_FOR`), in unbroken stretches: gaps under 20 m are walled too and lone walls that short are
  left out (`QUAY_RUN`), copings step by half a meter; so does the culvert where a stream begins.
  [r46-tables] Under a way that crosses it a quay's top dips below the road (`Coping`,
  `UNDER_A_WAY`): it stood across the lanes of 108 bridges and culverts in six cities. In
  open country the bank is earth however high. On a stream narrower than a strip and its far bank the
  strip ends 0.1 m before the far shore (`narrow`): it used to cut the land behind it away.
  `DrawnGround` gives the drawn height anywhere for probes and tests; `examples/water_probe`
  counts water points drawn under ground and river widths drawn against the sim's. The water
  surface is a shader on the sheet and far water (`render::water_look`): waves and chop as a
  normal (rivers' chop carried by their current, the sheet's UVs), depth from the depth prepass
  (else the shore distance in UV 2) for clear shallows, murky deeps and a lap of foam where water
  meets anything, the sky mirrored (zenith, horizon, glow band, sun glint) and at night neon-tinted
  streaks broken by the ripples; ice stays flat. [r18-water] Open water (the shore distance in UV 2
  now runs out to 400 m; the far water counts as open sea) is choppier with distance from shore
  (two short wave trains more, steeper waves, rougher chop, whitecaps on the wave crests where a
  coarse noise says they break, all scaled by the wind), rivers and harbours stay calm; the night
  smears weigh by the view angle (none looking straight down, where they had drawn spokes round
  the point under the eye) and fade over open water, the sky's mirror is dimmer at night and the
  lamps' highlights spread looking down; and every boat under way (ferries, freighters, trawlers,
  private boats; the 48 nearest the camera, `render::boats::wakes`) leaves a wake in the shader:
  the Kelvin wedge's arms with fine feathered lines and foam near the stern, transverse waves
  inside, a churned wash astern, a bow wave, fading behind. Low ground by the water is drawn darker (wet band).
- Ramps (one-way streets narrower than a highway): an end dropped on a
  highway gets a lead point `RAMP_LEAD` (40 m) before a merge or after a diverge, beside the
  carriageway (`roads::ease_ramp_ends`), so the ramp joins nearly tangent; the join is drawn as a
  taper filled to the carriageway edge with edge lines and a chevron-hatched gore (0.6 m bright
  strokes every 4 m between solid 0.3 m outlines, readable from the top-down camera), no junction pad,
  crossings or stop lines (`street::ramp_gore`). [r45-raised] Within the gore each way's shoulder
  stays level with that way and the wedge between them climbs from the one to the other
  (`gore_areas`). The ramp's own strip begins where it is clear of the highway, or before the inside of
  its first bend if that comes earlier (`gore_lines`). The highway's barrier runs through on its far side and opens only where the ramp
  leaves. Every one-way road (ramps, highways, one-way
  streets) has an arrow painted in each lane every 45 m (`street::travel_arrows`), in the
  holograms too. A ramp that has to stand 2.5 m or more above the land after easing (climbing to
  the highway's embankment or a deck) is made a viaduct, so it stands on columns, not earth.
  Slip roads proper are flagged `Segment::ramp` (`RoadNetwork::classify`, after every laying
  and on load): one-way, non-ring streets reached from a highway node through plain bends and
  ramp forks/merges (nodes of at most three one-way streets), up to the first two-way street;
  a one-way street in town is never one. Like the highway (`Segment::is_motorway`) they front
  no parcels, take no kerb parking, have hard shoulders instead of pavements and carry no walk
  graph edges, so nobody walks them. Their lanes ease their limit (`Lane::speed_limit` at the
  start to `Lane::limit_end`, `LaneNetwork::ramp_profiles`) from highway speed at the
  carriageway to street speed where they meet the town, a smoothstep over the ramp's whole
  length through its pieces and connectors, capped on bends at sqrt(3 r). Drivers read the
  limits on their route up to 220 m ahead and brake for a lower one at 1.5 m/s²
  (`Traffic::limit_ahead`); the car-following model's free-road term brakes at most 3 m/s²
  (`FREE_BRAKE`), where plain IDM stopped a 25 m/s car dead on a 6 m/s connector. A car
  covers as many short lanes (curve pieces, connectors) as a physics step takes it rather
  than one per step, which made it stand at each short piece's end and then spring ahead.
  Cars are drawn at the height of the road under their drawn position
  (`World::car_height_at`), not where they end the tick, so they no longer hop a step on
  every grade.
- Road holograms (`nd_procgen::preview::road_preview`, `render/holo.rs`): the road being drawn
  and every pending project's roads are drawn with the street generator itself (carriageway, lane
  lines, kerbs, pavements), at their planned heights with viaduct decks and columns and tunnel
  bores, a pad where each will make a junction, translucent in the preview colour; legs steeper
  than the grade turn red and so do the lots with buildings the road would take. The tool's
  hologram is rebuilt only when the points, the pointer (in quarter metres), the level or the plan
  change. Street meshes are set on their own run's height profile (`StreetInput::heights`), so a
  viaduct and the street under it are each drawn at their own height.
- Streets (`nd_procgen::street`): roads are drawn as runs, chains of segments joined
  at plain bends, with one continuous mitered carriageway and sidewalk per run so a
  curved road is one road rather than a string of pieces. On a run that climbs, the outer edge of
  a bend has the points it needs to follow the run's heights all the way around
  (`street::offset_bends`), so road, curb, sidewalk and a raised street's slab stay at the height
  the ground beside them is held to. A junction's corner lies between its two streets: at the
  higher of two that climb from it, the lower of two that fall (`StreetCtx::between_arms`); since
  junctions are level that far, only where a street has no room for it, or is a bridge or tunnel
  by the junction, is there a step left to bridge.
  [r45-crew] No ground shows between a street's lanes and the back of its sidewalks: a junction's
  asphalt follows the real edges of its streets, bends within the junction and all
  (`junction::bend_corner`, `kerb::Parted`); a short street between two junctions is shared out
  between the corners at its two ends by what each needs; where a street goes on wider or narrower
  the curb runs from the one width to the other, and walkers go out with it (`walk::curb_taper`); a
  highway that goes on as a street is drawn as a street from there on (`runs::continuation`); a
  sidewalk that meets a road for cars only rounds onto that road's edge; a traffic circle has a
  curb and a sidewalk on both sides, the inner one open for the streets that come out from its
  middle. The ignored test
  `bare_lanes_of_saved_cities` counts what is left bare in saved cities (`ND_SAVES`).
  Asphalt with lane markings, curbs and paved
  pavements, zebra crossings and stop lines at junctions, signal posts with an arm
  and one head per lane, lamps, bins, benches, bus shelters, vending kiosks, bollards
  at the corners, utility poles with sagging wires on cheap streets, trees in planters
  where the land is worth it.
- Cameras: an orbit camera for planning and a first-person walk mode (Tab) that
  steps onto the nearest pavement with mouse look and WASD, a wider field of view and
  closer fog. Tools are disabled while walking. Every detail is drawn the same from every
  camera: there are no walk-mode-only props (the old `nd_procgen::walk` street clutter was
  removed 2026-10-15).
- Performance: the sim gets a real-time budget per frame (12 ms) and drops its
  backlog instead of stalling the renderer; shadows use three cascades (four at street level; "Light and color" in rendering_detail.md);
  the HUD shows fps, meshes and triangles.
- Building chunks [r10-chunk-hitch] (`render/buildings.rs`, `render/chunk_jobs.rs`): buildings
  are merged per 128 m chunk in two layers, the settled buildings and the live ones whose look
  follows the sim every few hours (building sites and demolitions by their progress, car parks by
  the cars parked in them), so a car park filling up regenerates the few live buildings of its
  chunk, not the block of towers round it. While the sim runs on its thread, changed layers are
  regenerated on Bevy's async compute pool (at most 4 chunks at once, oldest first) from a lease
  on the screen's world (`sim_thread::Lease`) and swapped in whole when done, every layer of a
  chunk in the same frame; the main thread only adds the finished meshes. An edit to the world
  while a job holds it recalls the job (it stops at its next building and starts again) instead
  of copying the city. A load or a palette change draws every chunk at once on all cores; with
  `ND_SIM_THREAD=0`, a window writing the city every frame or `ND_CHUNK_JOBS=0`, layers are
  regenerated on the main thread within 6 ms a frame as before. `status.render.chunks` counts
  what redrew chunks (by cause), their cost and the lag from change to screen.
- The world copy and the load [r16-speed]: the sim thread hands the screen a copy of the city after
  every batch (`World::exact_copy`, `nd_sim/src/world/copy.rs`): the same exact clone as
  `versioned::exact_clone`, with the biggest fields cloned on three scoped threads beside the rest
  (35 ms on a 17k city, 62 ms at 36k; was 100 and 207 on one core). Citizens' memory lines are a
  shared `Arc<str>`, saved as plain strings. After a load the ground tiles and their meshes
  (`LandscapeTiles::build_tiles`, `mesh_util::to_meshes`) and the lift of every newly spawned flat
  mesh onto the ground (`lift_spawned`) run on up to 8 threads; the results are the same as one by
  one. Every `sync_*` render system has a `frame_stats` span. `clone_probe` (nd_sim) and
  `load_rebuild_probe` (nd_procgen) time the copy and the ground's rebuild on a save.
- Tick speed [r44-tick]: the same day in less time (the same fingerprints). Riders and walkers read
  each other from the tick's snapshots (`Feet`: `BikeSnap::now`, `WalkGrid`), not by looking each
  neighbor up; a rail route is held against many points by its pieces near them (`rail::project_near`,
  `Stretch`); `geom::Grid` keeps its cells in one list. Searches that only read the city run side by
  side, their answers taken in order (`par::each`, `par::runs`): toll detours (`check_toll_avoiders`),
  the half-hourly last train home (`catch_the_last_train`), the walks of everyone the last bus leaves
  (`look_up_walks_on`). The shortcuts are held against the plain look-up by debug assertions: build the
  `fingerprint` example with `CARGO_PROFILE_FAST_DEBUG_ASSERTIONS=true`, in a target folder of its own,
  to check them over a city's day.
- Taking in a batch [r11-adopt-frames]: the renderers react to each world the sim thread hands
  over by redrawing only what changed. Skid row and the trash (`render/society.rs`) and murals and
  gardens (`render/social.rs`) are merged per 512 m cell from pieces kept as built; a cell whose
  pieces changed is put together and made into meshes on the async pool (`render/cell_jobs.rs`;
  society's from a lease on the world, recalled by an edit) and swapped in whole, the old cell
  shown meanwhile. Lot fills are one mesh per chunk (`render/lots.rs`), so a lot built on redraws
  and re-lifts its chunk, not the city. `sync_citizens` works out who is out and how they look only
  when the city changed (`SimCore::changes`, bumped by every batch taken in and every write), over
  the compute pool's threads, and sets visibility and materials only on figures whose state moved;
  poses of a crowd use `World::pose_among` (the homeless households gathered once). [r44-tick] Every
  frame each figure is looked at on the compute pool, read only (`citizens.rs` `Figures::look`), and
  the main thread writes only those that changed (`write_figure`); where people stand who are drawn
  elsewhere than the simulation has them (at a shop's door, in a line, up in a cab) is read again
  when the city, a drawn shop door or a cab changed (`people.rs` `Crowd::place`). Same drawing as
  before; `ND_CHUNK_JOBS=0` or the in-frame sim keeps the cell work on the main thread.
  `frame_stats.systems` gives each named system's cost on the frames that took in a batch and the rest.
- Look ("grounded neon", `render/look.rs`): realistic light under the neon. Surfaces carry a
  metallic-roughness map beside their color and normal maps (grime
  and cracks rougher, clean spots glossier, rust less metallic); expensive car paint has a
  clear coat. The dome's colours are painted, prefiltered on the CPU, into two small cubemaps
  (reflection levels and diffuse) for an environment light, repainted at most twice a second,
  so glass, paint and wet-looking asphalt reflect the sky and the city's glow and shadowed
  sides take the sky's colour; the flat ambient is cut to what that leaves. Screen-space
  ambient occlusion uses Bevy's shader with a radius that grows with view depth
  (`ssao_city.wgsl`, 1.2 to 9 m) so buildings darken the street at their feet from the
  orbit camera. TAA stops lamp posts and lane markings shimmering (window lights are in the
  depth prepass with the same discard, so dark windows leave no depth). Volumetric fog fills
  a 140 m slab of haze round the camera, lit by the sun or moon (light shafts) and by the
  horizon's colour, so it fades into the distance fog and the dome. Bevy's `Atmosphere` was
  not used: it needs physical sun units and a black night sky, and the dome's light-pollution
  band is the night's identity.
- Graphics tiers: Low (MSAA 4x, 1024 shadows), Medium (TAA, light SSAO, 2048 shadows), High
  (TAA, full SSAO, volumetric haze, 4096 shadows). The setting (View window, `graphics` API,
  `ND_QUALITY`) is Auto or a tier. Auto starts at High and steps down when the smoothed frame
  time stays over 18.8 ms for 2 s, up when it stays under 17.2 ms for 8 s; a step up taken
  back doubles the next wait (up to 4 min), changes are followed by 3 s of settling while
  pipelines compile, and it holds when the sim, not the renderer, fills the frame. One system
  derives the camera's components from the tier and the view (heat vision adds motion blur,
  drops the haze) and touches the camera only when that set changes, so nothing has to be
  put back. The Dev window shows the tier, the frame time and the effects.
- Citizens: figures that walk the sidewalks or ride a bike (rendering_detail.md, "People"); positions
  are interpolated between ticks from the previous pose so nothing jumps. Cars and trucks have wheels.
- Vehicles (`nd_procgen::vehicles`): one parametric generator draws every road vehicle from a
  `nd_sim::VehicleModel` (body, class, wear, tuned, livery, paint): hatchback, sedan, coupe, SUV,
  pickup, faceted cyber-truck, box van, delivery van, panel truck, semi with a container, garbage
  truck, a low-floor city bus and an articulated one, motorcycle, scooter, a long low red
  Akira bike, and the six-wheeled sidewalk delivery robot. Each is drawn as one of three models by
  distance: a silhouette from afar, and near the eye a real body with panel gaps, doors, lamps and
  wheels, right beside it with clear glass, a cabin and the people the sim has aboard
  (`rendering_detail.md`, "Vehicles"). Class bends them (cheap: taller, boxy, black bumpers, rust, a primer door, a dead headlamp;
  expensive: lower, raked, chrome, full-width light bars), tuning adds a spoiler, wide wheels, neon
  side strips and underglow, and a fleet livery (pizza, parcels, grocery, construction, utility,
  transit) repaints it with a stripe, a lit sign panel and a beacon. The far model of a variant is
  under 600 triangles and has the near one's doors, shutters, windows, decks and lamps in the same
  colors (test `a_vehicle_far_off_looks_like_the_near_one`); every model is built once into a few meshes (lit body, glow lamps, clear
  panes, additive night fx) that the renderer caches per variant; underglow and the Akira bikes' ribbon light trails only show after
  dark. Parked vehicles in building dressing use the same generator at low detail.
- Mobility: one sim minute shows `traffic_seconds_per_tick` (1.5 s) of motion for everyone, so
  walking is 1.4 m/s, cycling 4.5 m/s and driving the lane speed limit on the same clock. Citizens
  own a car and/or a bike by class (poor: 12% car, 60% bike; middle: 60% / 35%; rich: 92% / 35%)
  and buy or sell them as savings allow. Walkers keep right of the pavement's middle, bikes the road
  shoulder, both the centre of a path; bike owners ride to parks for pleasure.
- Who drives what (`nd_sim::vehicle`): the model is chosen at purchase from income, age and the
  personality's hedonism. The poor run beat-up cheap cars, scooters and old motorcycles (they can
  buy one with less in the bank, and sell it when broke); the middle hatchbacks, saloons, SUVs and
  pickups, the young often a motorcycle; the rich coupes, SUVs and cyber-trucks, trading in an old
  wreck. Young rich hedonists tune theirs or ride an Akira bike. Motorcycles and scooters are
  driven in the car lanes like cars. Lorries follow their cargo (groceries and goods in delivery
  vans, chilled food and electronics in box vans, farm goods in panel trucks, imports and parts on
  semis, building materials in construction-liveried trucks) and wear the seller's livery; buses
  are low-floor ones, a quarter articulated; through traffic mixes cars, semis, parcel vans and
  garbage trucks.
- Home deliveries (`nd_sim::bots`): every quarter hour from 08:00 to 22:00 a few grocers,
  bakeries and gadget shops sell an order to a household within 450 m that can pay (groceries
  only to a short pantry). Where the shop and the home both have land value 0.6 or more, a
  pavement robot carries it along the walk graph at 1.1 m/s, to the door and back (at most 40);
  elsewhere the shop's liveried van or the bakery's scooter drives it (at most 10 on the road).
  The sale is settled on dispatch. The report shows the robots under `bots`.
- Every part of a building stays on its lot. Lots are concave, triangular, slivered
  and skewed, so the toolkit is defensive: `offset_poly` limits mitres to 2.5 times
  the offset and drops inward-offset vertices that leave the polygon, `fit_inside`
  moves a shape onto the lot before shrinking it, `clamp_into` pulls a point back
  inside, `reach_out` measures the room a face has before the street, and anything
  laid out in the lot's bounding box (alleys, stairs, poles, masts, cranes, piles,
  turbine blades) checks the polygon first. A test generates every style on about
  six hundred lots cut by straight, diagonal and curved roads and fails if any vertex
  is more than 4 m outside its lot, below ground, or absurdly tall.
- Vacant land (`nd_procgen::vacant`) dresses by land value: below 0.38 it is dormant and
  trashy (dead grass, weeds, rubbish, tyres, drums, a broken fence, a tagged wall, sometimes a
  drum fire); in the middle dirt and gravel with wild grass, shrubs, rocks and a young tree or
  two; from 0.58 (the high tier) a parklet with mown lawn, a hedge with a gap, a path to a bench, bin, lamp and
  trees. Open ground gets trees, rocks and brush by slope, water and climate
  (docs/rendering_detail.md, "Land, mountains and wild plants").
- Grit: `parts::graffiti` paints tags, bubble letters and throw-ups on stacks, tenements,
  warehouses, junkyard hoardings, scrub-lot walls and any worn face; outdoor stairs, fire
  escapes and ladders rust when wear passes 0.4; streets below land value 0.35 get potholes,
  cracked slabs, faded markings and kerb litter.
- Inspecting: the selected building's lot is outlined, people and cars get a ring, the
  selected person's remaining route and recent trail are drawn with the destination lot, a
  hover card describes the parcel under the cursor, and a draggable person pane carries their
  story with a favourites list to jump back to. Zoning layer toggle with O.
- Track (`street/`): ballast, sleepers every 0.7 m, two rails; level crossings get planks
  over the carriageway, crossbuck signs, lights and raised barrier arms. Stations
  (`buildings/rail.rs`): brick hall with an arched glass front, canopy, clock and name
  board at the road; a 70 m platform along the track with a canopy on posts, a yellow
  line, benches and name boards; a ramp between them; a taxi rank and bike racks in the
  forecourt. Freight yards: warehouse with roller doors, a 90 m apron, a gantry crane
  spanning apron and track, container stacks, a forklift, lorries at the doors, fence,
  gate barrier, floodlights, weighbridge. Trains are drawn by the app as a locomotive and
  coaches or wagons placed along the route and blended between ticks.
- Bus depots (`buildings/transit.rs`): a shed with roller doors, bus bays with parked
  buses, a fuel island, a wash arch, an office and a barrier at the gate. Bus stops are
  drawn by the app from the lines (pole, sign, kerb mark, shelter), so the random street
  shelters became phone boxes. Buses are a long body with a window band and a destination
  blind, coloured by their line.
- Parks are drawn from the sim's plan (`buildings/park.rs`): the ground, path surface,
  bench condition, fence or hedge or railing and the tree mix follow the tier (dirt and
  weeds, dead trees, a broken bench and a drum fire on cheap land; lawn, hedges and
  broadleaf trees in the middle; forecourt, railings, gate piers, avenues of trees,
  conifers and palms on dear land). Trees are sampled on a shuffled jittered grid and
  kept off the paths, the features, the benches and the lot edge, so they fit any parcel
  shape. Each feature has its own drawer: court with hoops (one bent on cheap land),
  skate park with quarter pipes, playground with swings, slide, climbing frame, seesaw,
  spring riders and sandpit, pond or lake with reeds, lily pads, jetty, boat and island,
  fountain with jets, bandstand with string lights, striped carousel with horses, ferris
  wheel with gondolas and a ticket booth, kiosk with café tables and parasols, flower
  beds, statue, dog run.
- Power plants have their own styles: a coal station with a boiler hall, two stacks, a
  coal pile and conveyor and a transformer yard; a honeycomb of hexagonal sun trackers; a wind farm
  of helical vertical-axis turbines; a containment dome, hyperbolic cooling towers with steam
  and a double fence.
- Wind farms (`buildings/power/wind.rs`): turbines of one size (18 m gunmetal mast, 11 m rotor of
  three graphite blades twisted a third of a turn, 3 m radius) in staggered rows 15 m apart,
  as many as fit with 2 m between every blade tip and the lot edge (`wind_sites`, tested for
  count growing with area and containment). The generator draws masts only
  (`Extras::animated_rotors`); the app puts a rotor entity on each mast (`wind_turbines` gives
  the same sites) and turns it about the vertical: still below wind 0.15, 0.6 to 4.2 rad/s
  above, easing up and down, stopped while paused. A red cap light and cyan tip lights trace
  the spin at night.
- Solar farms (`buildings/power/solar.rs`, `render/solar.rs`): dark blue hexagonal panels (2.2 m to a
  corner, six cells with dark seams and a cyan rim light) on dual-axis trackers, a pedestal every
  4.2 m on a triangular grid, flat sides facing their neighbours, so stowed panels tile the yard as a
  honeycomb; touching parcels share one grid (`PlantField::solar_sites`). The generator draws the
  pedestals (`solar_trackers` gives the same sites); the app puts a panel entity on each and turns
  them all to face the sun the city is lit by (`nd_sim::power::sun_direction`), tilting at most 65
  degrees, waking from flat as the sun clears the horizon and lying flat (stowed) at night. The
  rotation is rewritten only when the facing moves a fifth of a degree. The zoning wash leaves plant
  and battery yards out (it flooded a solar farm on a residential lot green).
- [plant-groups] Solar and wind are sized to their lot (cost, upkeep and MW per m², capped at
  6× the reference lot on one lot); the Build window quotes them per m² and a card by the pointer
  gives the MW, cost and upkeep for the lot under it, and what it would join. Touching solar lots
  run as one "<Name> Sunfield", touching wind lots as one "<Name> Wind Park"
  (`world/plant_groups.rs`): derived from lot adjacency (an edge, or a lot line up to 2.5 m, never
  across a road or path), named by the oldest member, one row in the plant table, one inspector
  card, selected whole, +4% output per extra lot (up to +12%). A lot too small on its own may join
  a park of its kind next door when the joined lots reach the minimum.
- Hydro dam (`dam.rs`, drawn by `terrain::waterworks`): a concrete arch bowed upstream across the
  river beside the plant, stepped in three tiers, abutment blocks in the banks, a crest road with
  parapets and lamp posts, a spillway chute down the middle with radial gates, training walls and
  streaked white water into a stilling basin of foam that fades downstream, and two intake towers
  on the plant's side with a penstock to the turbine hall. Cyan light lines on the parapets, the
  ledges and the chute walls, magenta on the gates and the towers.
- Battery packs (`buildings/power/battery.rs`): container-sized white modules on plinths in rows
  (2 / 8 / up to 36 by size) with roof fans, door seams, an inverter skid at each row end, a control
  cabin and a fence; five status lights on each long face show fifths of charge, cyan charging,
  amber delivering, green holding, with a light line in the same colour. The sim raises
  `BuildingChanged` only when the lights would change (`Battery::status`).
- Coal smoke (`render/haze.rs`): no geometry in the plant. Each stack (`coal_vents`) emits
  18 camera-facing puffs with a soft generated texture that rise, drift downwind (the wind
  direction veers slowly over days, the distance grows with wind), swell and fade over 36 s;
  14 wide, flat puffs of brown smog lie downwind at 7 to 30 m, which is what the street sees.
  Alpha comes from a palette of twelve steps per kind (plume at most 0.85, smog 0.38, both scaled by puff age and a soft texture), so the
  city reads through from above; the colour darkens at night; nothing casts or receives
  shadows. Thickness follows the plant's output: staffing times the grid's draw on supply.
- Window lights follow occupancy (`render/lights.rs`, `nd_procgen::lights`). [pt-visual] A jump
  in sim time of more than a stagger cycle (a long remote `step`) or back in it (a new city)
  snaps every building to its share, as a load does. In the app every
  window light is generated (`Extras::dynamic_lights`, about 92% of windows) through
  `parts::window_light`, which ranks it by a hash of its position and lays dark glass just
  behind it (`LIGHT_GLASS_BEHIND`, 13 mm: off the whole-centimetre grid the decals stand on, so
  it never shares a plane with a window frame; at 2 cm it lay in the frame's plane and the
  windows z-fought with the lights off; `buildings/coplanar_tests.rs` checks every style). When chunks are built, the rank and the building's slot go into the glow
  vertices' UVs, and chunk glow is drawn with a material extension that reads the building's
  lit share from a 256 by 256 one-byte texture and discards windows ranked above it. Four
  times a sim hour the app counts who is in every building (awake or asleep at home, staff)
  and writes `lit_share`: homes light a room per awake household in, fewer by day, a night
  light when asleep, dark when out; workplaces light with the staff in and customers while
  open, security lights when closed; buildings without homes or jobs stay lit; all of it
  scaled by the power share. No mesh is rebuilt. Nothing switches in step: citizens keep
  their own bedtimes (21:00 to midnight, up 05:00 to 07:00, `citizens::night_for` from the
  seed); the texture is refreshed every 3 sim minutes but each building takes its new share
  only on its own turn (one in five, by a hash of its slot) and eases toward it 12..44/255 a
  turn (a power cut is instant); and in the shader each window's threshold wanders by up to
  ±0.13 on its own clock (re-rolled every 40..180 sim minutes at its own phase, a sim-time
  uniform on the material), so blocks twinkle room by room.
- Map layers (`render/layers.rs`, ramps and heat grid in `nd_procgen::overlay`): land value
  (V), land density ([pt-growth] the pressure plus foot traffic per 64 m cell, a log heat map,
  `render/overlays.rs` `sync_overlay`), traffic load (a ribbon per lane from cars per metre and speed against the limit, green
  to magenta), traffic types (a disc under every vehicle: cars cyan, trucks orange, buses
  green; emergency red once the sim has them), people (a heat map of everyone where they
  are, indoors at their building), pollution and noise (plants by pollution radius,
  industry, nightlife, traffic), the pedestrian network (P), zoning outlines (O) and districts.
  **One layer at a time** (`map_layers.rs`): the top bar's Layer button (a dropdown with None)
  and the View window pick it, V, O and P toggle theirs, L steps through the heat layers, K
  through the land layers; the legend at the bottom right always shows the key of the layer on.
  Every layer is one `MapLayer` entry in `map_layers::MAP_LAYERS` (API key, label, picker group,
  hotkey, hint, the `Overlays` flag the renderer reads, a legend function); the picker, the
  legend, the `overlay` API and `status.overlays` follow the list, and `keep_exclusive` turns the
  older layers off whenever any code switches a flag on, so adding a layer is a flag on
  `Overlays` for its renderer plus one entry. The `overlay` API and `map {layer: "people"}` read
  the same data.
- Road condition (`render/nights.rs`, `overlay {layer: "road_condition"}`): a ribbon down every
  street piece the city maintains, green (new) through yellow to red (crumbling), rebuilt when the
  wear changes; the legend gives the mean wear on cheap, middle and dear land.
- Focus layers (`render/focus.rs`, the heat-vision material swap reused): with Traffic load on
  the city is dimmed and every vehicle on the road turns one light blue; vehicles in bored
  tunnels and the tunnels themselves are outlined through the ground (`layers::layer_gizmos`,
  a gizmo group with depth bias -1). Crime (`overlay {layer: "crime"}`): a heat map of the
  sim's hot spots plus open crime incidents (`crime_color`), the city dimmed a little less,
  police cars lit blue-white (light bars keep their colours), each police car's route ahead
  drawn over everything (flashing red and blue on a call, cyan on patrol) with a ring at its
  goal, and pulsing rings on crimes not yet answered. Heat vision wins over a focus view.
- Metro (`metro_ux.rs`, `overlay {layer: "metro"}`, M, Transit in the Layer menu): a focus view
  (`Focus::Metro`) that dims the whole city; over it every metro line along its tunnel in its
  colour, painted in screen space with egui (gizmo lines far off lost stretches under the
  translucent street overlays), and every station as a big marker: rings on the ground (a gizmo
  group with depth bias -1) and a round "M" badge with the station's name and a dot per line
  calling there. The metro line tool shows it (see Subway).
- Map view (`render/mapview.rs`, `overlay {layer: "map"}`): every mesh but water and the sky is
  hidden (after all visibility owners, in `PostUpdate`), and a flat unlit map is drawn: dark land
  (open over water), lots tinted by zone, roads as casing and fill ribbons by class (highway
  amber, avenue gold, street grey, path, rail), tunnels dashed, joints rounded. Street names
  (`nd_sim::streets`: the network cut into chains that carry straight on through junctions,
  named from the seed and a serial, kept across rebuilds by matching new chains to the saved
  outlines, saved with serde default) run along the roads, repeated along long streets and
  decluttered on screen, main roads first; pins with a glyph and the name mark services,
  plants, stations, ports, depots, civic buildings and big venues.
- Beach boardwalks [pt-visual] (`shore::boardwalks`, `render/waterside.rs`): a run of four or
  more public beach lots sharing their sides gets a wooden promenade along each lot's landward
  edges, meeting at the seams: deck on a skirt, a rail on the sand side open where each lot's
  path goes down, lamps with a neon band every 12 m, benches facing the sea, the odd kiosk.
- Marinas [pt-visual]: `Port::moored` (counted at midnight) is the berths the town's boat owners
  have let and the billionaires' superyachts lying at a large marina (each billionaire keeps one
  at the large marina nearest home, at most three a marina). The moored boats are drawn apart
  from the dock works (`terrain::moored_boats`): the berths let, in berth order, each in a look
  (`BoatLook`) that grows richer as the marina fills (speedboats among the sailing boats,
  catamarans among the yachts), and 60 m superyachts (four decks, a helipad, neon) side-to on an
  outer pontoon off the pier's tip.
- Parks merge visually: a park of several lots (`park::plan_parks` already plans one cluster)
  lays its lawn up to the seams (no inset on shared edges), keeps trees and lamps clear of the
  park's outside edges only, draws the zone outline only round the outside, and puts the
  forecourt, gate pillars and name sign on one anchor lot (`ParkLayout::anchor`, the largest
  lot on a street; serde default true for older saves). The plots stay separate lots.
- Night and sky (`render/sky.rs`, `update_daylight`): a dome of vertex colours 30 km out (the
  projection has no far plane), unlit and out of the fog, following the camera: the fog's
  colour at the horizon (so distant ground dissolves into it without a line), a light-pollution
  band above it at night (sodium orange under neon magenta, growing with the number of
  buildings), a dark blue zenith, and glare round the sun by day and dusk, faint round the moon.
  The fog itself is lit by the city at night and brightens toward the sun (`DistanceFog`
  directional light colour); night ambient is a warm violet bounce that grows with the city;
  moonlight is brighter; bloom rises at night (0.16) and falls by day (0.07).
- Land survey layers (`nd_sim::survey`, `world/survey.rs`, drawn by `render/survey.rs`): what
  the ground is good for, one wash at a time (K steps through them, the View window and the top
  bar's Layer button list them,
  the legend shows the key, what the layer means and the reading under the pointer). Resources:
  farmland (fertility less contamination), oil, geothermal hot spots (solid where a plant
  works, a faint halo around), rock, sand, water access, and deep water for shipping ports (the
  port's own width rule). Industry: for each kind the chance a new industrial lot there takes
  it, and "best industry" coloured by the favourite. These read the same `industry::weights`
  over an `IndustrySite` the sim draws from: `World::industry_site` and the survey both build
  the site through `SiteContext`, so the map cannot drift from the choice (the player's area
  bias is left out: the map shows what the ground wants). The static ground survey (16 m
  corners over the buildable square) is built once per landscape on a worker thread; the
  industry weights are recomputed when the day, the roads or the building count change.
  Read-only: no RNG, nothing in the world changes.
- Toolbar and sub-pane icons (`ui/icons.rs`) are painted with egui shapes: one per tool, a
  lane plan per road preset (lane arrows, centre line, rails, path paving, ramp curve), a
  glyph per land use in its zone colour.
- Building thumbnails (`render/thumbs.rs`): a few frames after startup every placeable's
  building is generated by the same grammar call the city uses (`generate_building` on a
  made-up lot of its size), spawned far off the map on render layer 7 with its own key and fill
  light, and filmed once by an orthographic camera into a 192 px image; the cameras and meshes
  go after 150 frames (time for new pipelines to compile), the images stay as egui textures
  (`Thumbs`) for the Build window. Save pictures: a straight-down orthographic camera over the
  built-up area renders into a 512 px image for 20 frames and a `Screenshot` of that image is
  written beside the save.
- Paths (`RoadKind::Path`): 3.2 m ways with no car lanes, drawn as paving with edge stones,
  low lamps, benches and bollards where they meet a street; they cut parcels but give no
  frontage, and a path crossing a street mid-block gets a zebra.
- Drone heat vision (`render/heat.rs`; H, the top bar's Heat button, API `heat_vision`): every
  mesh's material is swapped for a cached stand-in, cold surfaces dim and unlit, people,
  vehicles, drones and fires emitting flat at their temperature (lights and engines hottest,
  parked cars lukewarm); flames, which have a shader of their own (`flames.wgsl`), are told of the
  view and are the hottest thing in it, the water of the hoses the coldest, and smoke is left out;
  a `FullscreenMaterial` pass after motion blur and before bloom maps
  brightness through a teal-magenta-white thermal palette with scanlines, noise, a vignette
  and a reticle, and Bevy's `MotionBlur` smears what moves. Off puts every original back.
  The material swap is shared with the focus views (`render/swap.rs`): one original per
  entity whatever the view, stand-ins always derived from it, so heat vision toggled with
  the Traffic or Crime layer on can no longer leave heat's materials behind.
- Plant fields: touching solar or wind plants (`World::plant_cluster`, parcels sharing 4 m+
  of boundary) are drawn as one installation (`nd_procgen::PlantField`): each parcel lays its
  panel rows or turbine grid out in the anchor parcel's frame against the whole field's
  outline, no fence or margin on the seams; a plant coming or going redraws the chunks round it.
- Tower cranes: paint per site (orange, red, yellow, white), some with an LED billboard on the
  counter-jib; the head (`Geometry::cranes`) is its own entity that slews towards a new
  heading every lift (`crane_slew` of `SimClock::work_minutes`), so cranes work 8:00 to 17:00
  and stand still overnight and while paused, at a capped on-screen rate at any speed.

## The HUD: Build window, map layers, saves

- **Type** (`ui/theme.rs`): IBM Plex Sans for running text and figures, Chakra Petch (squared,
  cut-cornered, signage-like) for headings, window titles, buttons and street names on the map,
  IBM Plex Mono for monospace; Noto Sans Symbols 2 and egui's emoji fonts behind them for the
  symbols (★ ⏸ ⚡ ✔ ⚠ →). All SIL OFL, in `assets/fonts/` and embedded. One scale in points:
  Small 13 (the smallest text anywhere), Body 15, Button 15, Lead 17, Heading 19, Title 22,
  Mono 14; egui's text styles come from it and painters take its `FontId`s. The View window's
  Text size (Small 90%, Normal, Large 115%, Huge 130%) zooms the whole HUD, saved in
  `settings.ron` in the working directory (`ND_UI_SCALE` overrides it for a run). A test checks
  that every non-ASCII character in the app's and the sim's string literals has a glyph.
- **Bottom toolbar**: Inspect, Build, then the quick tools (Edit, Bulldoze, any tool that does
  not build), and the project controls. The strip above shows the active tool's options, or
  while the Build window is open just what is being built and how the last click went.
- **Build window** (`ui/build.rs`): one movable, resizable window for everything the player can
  put down. A tree of sections on the left (Roads, Zoning, Parks, Districts, Power, Services,
  Transit, Rail, Water, Attractions; the selected one lists its sub-sections, e.g. Services:
  Safety, Health and education, Sanitation; Transit: Buses, Metro, Air, Parking, Tolls,
  Freight); a grid of thumbnails in the middle (building renders, icons for roads, zones and
  lines); on the right the hovered or picked item's cost, upkeep, jobs, lot size, output or
  coverage and notes, then the active tool's options (lanes, level, brush, tier, the bus and
  metro line lists). Each thing is in one place: rail track and the stations and yards are all
  under Rail (no Rail preset under Roads, no rail pieces under Buildings), the bus depot only
  under Transit, the cargo hub under Transit, Freight. Picking an item picks the tool and preset
  that place it (`build::activate`); the tools are unchanged, so the digit and letter hotkeys and
  the API's `tool` command still work, and the window follows them: a building tool picked by
  key opens the window at its section. Items come from the sim's `BuildCategory::items()`, so a
  new placeable appears without UI changes (and gets a thumbnail).
- **Map layers**: see Rendering; the top bar's Layer button is the core control, the View window
  (once Land) also has lighting and the dim-projects and bus-line switches; land value and rents
  are City Data's City › Land and rent.
- **Save versions** [r28-saves] (`nd_sim/src/world/migrations.rs`, `world/save.rs`): a load
  (`World::after_load`) repairs what does not hold together (`repair`: dangling references, a
  household for everyone), runs the save fix-ups the file is missing once (`MIGRATIONS`, each a
  numbered row; `SAVE_VERSION` is the newest row's number, so a save written today runs none),
  rebuilds what is not saved (`rebuild_derived`, then what is on offer and the parcels),
  and lays the roads again and re-judges the lots only when `LAYING_RULES` is newer than the
  save's `laid_by` (the test `the_laying_rules_version_follows_the_laying` fails when the laying
  changes until the number is bumped). What a load changed is `World::load_report` (the remote
  `load` reply's `load_report`); `World::relay_dry_run` says on a copy what laying the roads
  again would demolish (`perf_probe dryrun <save>`). A new fix-up for an old format is a new row,
  never new code in `after_load`. [r44-tidy] A save of today's version comes back as it was saved:
  play's own passes (birth days, staff roles, through cars, tenants, economy figures, riders onto
  the pier deck) are run ahead of their time only for an older save (`catch_up`, `settle_older`);
  otherwise a load moved shops and changed rents that play had left for its next pass. The test
  `crates/nd_procgen/tests/save_load.rs` runs a town, saves, loads and lists every difference;
  its ignored twin does the same for a folder of real saves (`ND_SAVES`, `ND_HOURS`).
  `perf_probe livecheck <save> <ticks>` plays a city on, then loads it as
  each older version: a row that changes such a save is a repair, not a migration. Eras dropped
  (older than the 2026-10-08 `tests/fixtures/legacy_town.ron`): see the module notes.
- **Save storage** [r28-saves] (`nd_app/src/saves.rs`): the files (slots, sidecars, autosave
  rotation, rescue saves, delete and rename, loading with the identity rules); the UI
  (`ui/saves.rs`, `ui/title.rs`, `ui/history.rs`) and the remote API both call it.
- **Saves and the title screen** (`ui/saves.rs`, `ui/title.rs`; files in `saves.rs`): Saves, Save as writes
  `saves/<name>.ron` (the name made file-safe), a sidecar `<name>.meta.json` (name as typed, day,
  population, treasury, buildings, landscape, city name, game id) and a top-down picture
  `<name>.png`; quick saves and autosaves get a sidecar and picture too. [saves] Every save is
  gzip-compressed RON (`World::write_ron_gz`, the fastest level: a 17,000-person city's 240 MB of
  RON is 40 MB, written in 1.2 s); loading takes that or plain RON (`World::read_save`), so older
  saves load. [home] The saves, flags, assets and settings live in the game's home folder: the
  exe's folder whatever the working directory (`ND_HOME` overrides; `home.rs`). At startup a
  [title] two-pane title screen: left, one card per game (by game id; by city name for saves from
  before ids), the game played last first and largest; right, the picked game's save states
  (latest quick save, autosave, dated quick saves, history autosaves and marked moments) newest
  first with picture, day, population and age, to pick and Load (or double-click). Continue loads
  the newest save, New game opens the [wizard] step-by-step new map wizard (landscape with
  preview, starting town, a required name, review, Start; Next waits until each step is done),
  Play this map starts on the landscape already loaded under the name typed beside it.
  The city behind is paused while it is up; `ND_TITLE=0` skips it, and the API's `load`,
  `new_game` and `seed_demo` close it.
- **Perfect AI City** [perfect-city] (`nd_procgen::citygen::perfect` and `furnish`): a New game
  starting town ("Perfect AI City", `generate_city {preset: "perfect_city"}`, default seed 5)
  that is planned and built before day 1 and then left to grow. The site is a temperate coast:
  sea to the south, the river east of downtown, two lakes and the farms to the west, hot spots
  beyond the highway. The streets are the tensor-field tracer with one strong square grid (no
  radial plaza, no riverside streets), avenues about 300 m apart, collectors laid 2+2 as well,
  only the avenues crossing the railway (level crossings far apart, stations between them) and
  three diamond interchanges (`World::add_diamond`). The prevailing wind blows east, so the works
  (manufacturing, logistics by the highway, the coal plant, two nuclear plants, solar fields,
  batteries, the freight yard and the shipping port) are zoned whole round the river to the east,
  the farms and wind parks upwind to the west, homes between, a downtown of offices and shops by
  the sea with a park square, a public beach and parks along the shore. `furnish` then puts down,
  through the ordinary placement calls with every result checked and logged (`LaidCity::furnished`,
  the `generate_city` reply's `furnished`): straight 2+2 bridges where the river crossings are far
  apart, hydro on the river, geothermal on the hot spots (an access road out past the highway),
  police, fire, health and schools placed greedily until 99% of homes and shops are within reach,
  a university, 911 dispatch, jail, trash depots, a monument, a stadium, car parks round the core,
  parking wardens, a vertiport, a cargo hub, a central station and two stations, a ferry terminal,
  two metro lines, two bus depots and five bus lines, districts with policies (Downtown tech
  campus and Midtown neon strip with no height limit, Northside eco towers to 50 m, garden suburbs
  by the farms, Kowloon blocks and night markets by the railway, a tourist sea front, Eastworks and
  West Farms), footbridges over the avenues by the station, and a treasury of 50 million
  (`STARTING_TREASURY`; taxes stay standard). It takes 20-30 s to lay out. Load it from New game
  (Starting town: Perfect AI City), or regenerate the day-1 save with
  `cargo run --profile fast -p nd_procgen --example perfect_city -- 0` (writes
  `saves/perfect_ai_city.ron`; with a day count it also runs the city headless and prints a row per
  day). Tests: `crates/nd_procgen/tests/citygen_perfect_city.rs`.
- **City identity** (`nd_sim::identity`, `World::identity`): the city's name and a game id, saved
  with the world. A new game gets an id at once (`saves::new_game_id`: the time and 64 bits from a
  randomly keyed hasher, so the sim stays deterministic); the New game window and the title
  screen ask for the name (a suggestion from `names::city_name` is offered), and the City and
  Saves windows rename it. A save from before identities gets an id when it is next saved; a
  named one takes the name it was saved under as the city's (`saves::legacy_city_name`), quick
  saves and the autosave load as "Unnamed city". The Saves window groups saves by city name, the
  title screen by game. [identity] An example city at its first day (nobody living there, and no
  game id of its own or a starting town's name: the bundled Perfect AI City) loads as a new game
  with a new id and a suggested name (`saves::starter_of`), so a game played from it is never
  saved under the example's name.
- **Game history** (`ui/history.rs`): every daily autosave is also written to
  `saves/history/<game id>/<unix ms>-day<N>.ron` (serialised once on the worker thread, written
  there and to `saves/autosave.ron`), with its sidecar and picture. The Game history window
  (Saves, Game history) lists the running game's entries newest first with their pictures; the
  player can name a moment (a bookmark, kept in the entry's sidecar), "Mark this moment" (save
  now, named), and Revert to an entry after a confirmation, which loads it like Load. Entries
  after the one reverted to stay, so a revert can be undone. [saves] The newest 8 unmarked
  entries of a game are kept, then 8 older ones at least 5 days apart (`history::prune_thinned`);
  marked ones are never pruned. With compression a big city's history is about 16 x 40 MB
  instead of 24 x 240 MB. The autosave's picture is the history entry's, filmed once and copied.
  The frame pays only for a copy of the world (about 90 ms for 17,000 people); serialising,
  compressing and writing run on a worker thread.

## City Data: one full-screen view for the reports

Every report on the city lives in one place, the City Data view (`ui/city_data.rs`): the top
bar's City Data button or J opens it, Esc or its close button shuts it, and clicking the treasury
(Economy › Cash flow), the population (People › Population) or the power warning (Services ›
Power) in the top bar opens that page. It fills the map area between the top bar and the
toolbar, opaque, and does not move or resize; the game keeps running behind it, and the map's
labels, pins, bubbles, legend and hover cards stand down while it is up. A row of tabs, then the
tab's sub-tabs:

- **City**: Overview, Land and rent, Districts, Tourism.
- **Economy**: Overview (treasury, today so far, what the businesses want), Cash flow (flows by
  day, yesterday's books as signed bars), Ledger (the itemised drill-down), Taxes (the take,
  then the rates and tolls).
- **Market**: Goods and prices, Businesses (how each kind pays, demand for new buildings),
  Trade.
- **People**: Population, Income and inequality, Complaints and concerns, Social, Favourites.
- **Services**: Power, Transit, Emergencies.
- **Directory**: Businesses, People ([directory], `ui/directory.rs`, rows from `directory.rs`).

The Directory lists every business and every person in one table each, with a column per thing
the player asks of them. Businesses: name, kind (and industry), owner (chain, developer,
billionaire, founder, mega-corp, university; "independent" when nobody holds it), district, the street it fronts,
staff of jobs, takings today and yesterday, yesterday's net, cash, rating (stars) and today's
footfall, and its state (being built, out of business, broke, no staff, open, closed for
the night). People: name, age, class, income, workplace (or unemployed, child, retired), home and
its street, household size, mood, health (ill, or how well fed and days hungry), the way they
have travelled most lately, favourite place, friends, and what they are doing now (working, at
home, asleep, out, on the move, ill, homeless, arriving, away). A click on a heading sorts by it
(numbers biggest first), again reverses it, and a painted arrow marks it; values missing (no
rating yet, no job) sit at the bottom either way and ties go by name. A search box (every word
must appear in the row's name, kind, owner, street, district, workplace or home) and pickers
(kind, district and state; class, district and status) narrow it, with a count of the rows shown.
Cities run to ten thousand people, so the table body is a `ScrollArea::show_rows` that lays out
only the rows in view (each painted by hand: no widget per cell), under a header that stays put.
The rows are a snapshot read from the world once every five seconds while the page shows (and
at once on another city), and the sorted, filtered order is cached beside it, made again only
when the sort, the filter or the snapshot changes; both live in egui memory with the page's
settings. A click on a row selects it (the inspector opens over the page); "go" or a double
click flies there and shows the map. The API's `directory` returns the same rows in the same
order.

Tools stay floating windows above it, because they are used with the map: the inspector and
person pane, the Build window, the Lines editor, View (map layers, lighting, graphics, text size),
Saves, Help, Dev, New game. A name clicked on a page selects it (the inspector opens over the
page); a "go" or a follow closes the view so the player sees where the camera went. The page
showing and each tab's last sub-tab live in egui memory for the session; the API's `city_data`
and the old `window` names reach the same pages.

Every page has the same furniture (`ui/pane.rs`), top to bottom: a title and one line on what
the page is for, a row of headline figures as cards, then sections under one kind of heading
(the display face over a hairline), charts full width with the legend under them (hover a day
for every series' value), tables with the same striped rows and caption headings, and labelled
figures in a fixed label column. One range picker (72 h, 7, 30, 90 days, all) sits at the right
of the sub-tab row on pages that chart history, shared by all of them.

What the pages chart:

- **Economy**: treasury over time (hourly for 72 h); income and spending by flow as diverging
  stacked bars per day with the net as a line; the ledger line by line, each flow opening onto
  what made it, for yesterday or today so far (service upkeep by station, clinic, school and
  car park, help from the next town, less the hospital bills patients paid; transit upkeep by
  depot, port and the bus fleet; plant upkeep by plant; fares by line and station; construction
  by what was built), with a note of what each flow includes and buttons that fly to the
  building (Ledger); the tax take by class and land use, then the rates (Taxes).
- **People**: population, households, employed, unemployed, unhoused and waiting over time; the
  class mix stacked; Gini over time.
- **Power**: the last 72 hours' supply stacked by source above the axis (each kind of plant,
  batteries delivering, imports) and where a surplus went below it (into the batteries, exported),
  under a demand line; the batteries' stored MWh against capacity with charging and delivering MW;
  energy per day the same way; money for power per day (export income, import cost, upkeep);
  brownout hours and peak demand; a table of plants and batteries (output now and 24-hour mean,
  upkeep, cost per MWh, CO2 a day, smog, noise; batteries' charge and flow) and a 72-hour chart per
  plant (output against nameplate) and per battery (stored MWh and flow); [batteries] the
  batteries' rule this hour and the day's cheap and dear prices, and their savings per day. A
  battery's inspector shows its rule, its savings today and yesterday, and its state of charge
  against the price over the last hours.
  The page ends with the hour's balance, the batteries' fill, costs, the next 24 hours and the weather.
- **Transit**: riders per day by mode; riders per bus line; fares against upkeep; who is waiting
  and riding hour by hour; a table of lines with today, yesterday, the average and fares.
- **City**: homes and jobs (built and filled), buildings and sites, vehicles on the road by hour.
  **Market**: trade, businesses and deals, demand by land use, every good's price against its
  base, how each kind of business pays. **City › Land and rent**: land value and rents by tier over
  time, lots by land use. **Emergencies**: calls per day by kind, response time, unanswered and out-of-town calls.

The numbers come from the sim, not the app. `nd_sim::history` keeps a daily ring (365 days) and
an hourly ring (72 hours) inside `Economy`, so they are in the save and charts survive a load; a
day's record is read in two halves across midnight (`world/history.rs`: the day's counters before
midnight resets them, the closed ledger and levels after). The ledger is itemised: postings say
what they were for (`Economy::credit_item`: a building, a bus line, an income class, a land use
or a named item), one entry per item a day, so the lists are bounded by what stands in town.
Postings without an item stay in their row and show as "not itemised". All new fields are
`serde(default)`; the history's ledger rows are `Vec`s so a new flow does not break old records.
Recording reads the world and pushes; it draws no random numbers, so determinism is untouched.

## The inspector and the Lines window

The inspector reads top down in order of what the player asks first. A building opens with its
name, then coloured tags for what it is: the zone (in the zone's colour), the business kind and its
industry, or the service, plant, depot or "Homes"; the tier and the district. The style, floors and
build day follow in small print, then alarms (on fire, dilapidated (worn under 0.3 condition, with what would mend it), under construction with progress,
underpowered). Sections appear only when they apply: a business shows cash, today's takings and
spending, staff and a cash-flow sparkline (takings up in green, spending down in red, net as a gold
line, the last 30 closed days from `Business::books` plus today) and its stock folded away, and no
homes section; homes show only where people live and there is no business. Services, plants, rail,
metro, depots, parks and parking follow, then the people: who lives, works and is inside now, as a
grid of painted head-and-shoulders portraits (`ui/portrait.rs`, from the citizen's look: skin, hair
and greying, outfit in their two colours) with first names; a click selects the person. Land value,
rent, wage, condition, power and footfall sit in a folded "site" section at the end.

The style named is the style drawn. `nd_procgen::style_extras` collects every input that decides a
building's style (plants, car parks and taxi yards, depots, rail, docks, services, metro, the
business, a rooftop pad, the district look); the renderer builds its `Extras` on top of it, the
`StyleBook` (kept in `Sim::styles`) resolves styles from it against older neighbours, and
`nd_procgen::building_style` reads the book (or picks with the same inputs when the renderer has
not drawn the building yet), so the inspector and the remote API name exactly what is on screen.
Every farm business (grain, dairy, mill, vertical farm) is drawn as a farmstead.

A car shows its driver under the car without a second click: a portrait (click to select them),
name, age, class, mood, why and where they are driving, the drive so far against what it should
take, their anger, and a slow - normal - reckless slider from `DriverProfile::boldness` (speed,
overtaking, ambers and following distance against a by-the-book driver, -1..1; a ring marks their
calm self when anger has moved them). Everyone else aboard is a portrait grid: a bus's riders, and
anyone the sim says rides in the vehicle (`ui::occupants`, the one place a car's passenger list
plugs in).

The Lines window (top bar, or "Lines" in City Data's Services › Transit and on a bus) lists every bus line
with riders today and yesterday; picking one shows it on the map and opens its strip diagram: each
stop in running order, named after the nearest building, with boardings and alightings today
(yesterday on hover), and between stops the leg's length and minutes, timed by the buses where
they have run it (`StopStats::leg_minutes`, arrival to arrival, smoothed) and estimated from the
length otherwise. Buses sit on the strip where they are along the loop (`BusRoute::bus_progress`),
grey on their last lap, and select on a click. Per stop, "show" flies the camera there and marks
the stop with a tall post (`ToolState::stop_sel`), "delete" removes it. The line can be renamed,
recoloured (its buses too), given more or fewer buses, or deleted (with a confirming second
click). Stop counters live on the stops themselves (`BusStop::stats`, serde default), so they
follow a stop when one before it is removed; a moved or removed stop forgets the timing of the
legs it changed. Nothing here draws random numbers.

## Following, zooming and the people you care about

- **Follow** (inspector, person pane, favourites; API `follow`): `camera::CameraFollow` locks the
  orbit target on a person, vehicle, delivery robot or building. It is applied after the sim has
  stepped (`follow_and_fly`, after `SimSet::Sync`), so the camera sits on the thing where it is
  drawn this frame, with no lag. Pan keys, pan drags and the F-key jumps are locked; rotate and
  zoom stay free. A banner ("CAMERA LOCKED ... Stop following (Esc)") and a gold viewfinder frame
  round the map say so. Esc ends it and is used up, so a second Esc clears the selection. A
  followed car that parks hands the follow, and the selection, to its driver on foot.
- **Point of view**: Walk view while following looks through their eyes (a walker's head, a
  driver's seat, a bus window, a robot's camera), turning with them (smoothed) and right-drag
  looks around, springing back. The pointer stays free for the banner. The selection's outline
  box is not drawn from inside the vehicle.
- **Zoom to** (`camera::CameraFly`): a smooth flight of target, distance (in log space) and pitch,
  0.7 to 2.2 s by length, hopping out over long trips; a moving goal is tracked while the camera
  travels. Every "go" and "fly there" button in the HUD now flies the same way.
- **A person's places**: `World::holdings_of` is their home, work and every business they own
  (`Business::owner`; taxi founders own their firm). Each is a big clickable pin (HOME, WORK,
  OWNS, `ui/pins.rs`) over its building on a post (`marks.rs`), held at the screen edge when off
  screen, and a button in the person pane. Either selects the building. Second homes and
  businesses the well-off buy (`world/rich.rs`) are listed and pinned the same way; the person
  pane sums them up ("owns 3 properties · 4 cars: one driven, 3 in the garage at ...").
- **Favourites** wear gold in the world: a ring and a diamond over the head, and a gold box round
  the car they drive or ride in and their parked car (`marks.rs`). City Data's People › Favourites has
  go (a smooth flight), follow and a "$" gift.
- **Gift**: `World::gift` moves money (the button gives $1000) from the treasury to the
  household, or the savings of someone without one. It is booked as the `Gifts` flow, itemised
  by name. They remember it and cheer up. Refused when the treasury cannot pay.
- **Delivery robots** are selectable (`Selection::Bot`). The inspector shows their name ("Lucky
  Bodega bot #2": `DeliveryBot::serial`, the lowest free number in the shop's fleet), code, the
  owning shop, what they carry (`amount`, `household`), where they are going, the metres and
  minutes left, and the route on the map in the fleet colour. Each company's fleet is painted
  its own colour (`bots::fleet_colour`, a golden-ratio hue per shop).

## Roadmap

- v0 (done): roads, zones, lots, procedural buildings, immigration, schedules,
  rule-based minds, inspect panel, save/load, hot-reloaded palette and rules, day/night.
- v0.5 (done): projects with undo/redo and control-point editing, lanes, generated
  junctions with signals, car-following traffic, vehicles.
- v0.6 (done): land value, three building tiers, rents, wages, class, displacement,
  the worn 2040 look.
- v0.7 (done): resources, businesses with recipes, the market with trucks, imports
  and exports, hunger and shopping, business closures.
- v0.8 (done): polygonal parcels, 35 architectural styles per land use and tier from a
  parts toolkit, textured surfaces with normal maps, street furniture, walk mode.
- v0.9 (done): road tool in the spirit of Cities Skylines: ends snap to any point on a
  road and split it into a junction, curved roads (centripetal Catmull-Rom through the
  control points, built as 7 m pieces whose bends keep road speed), lane presets and
  one-way roads, ramps as yield merges (signals only where three two-way roads meet),
  and an upgrade panel in the Edit tool for lanes, direction and curvature.
- v1: household economy with resources and a market, districts and names, demand that
  reacts to prices, ambient through-traffic, lane changing, smooth arc roads.
- v2: LLM spotlight citizens with real backends, dialogue, gossip.
- v3: faction and corporate layer, events, story generation.

Unscheduled ideas: the "Extras" section of `todo.md` (the first backlog is
`docs/archive/IDEAS_2026-10.md`).
- v0.10 (done): parking as a business with capacity, fees and shortage-driven
  construction; occupancy shown in the geometry; scale audit (metres everywhere).
- v0.11 (done): pedestrian network through blocks with footfall and walk-in trade.
- v0.12 (done): electricity: four plant kinds placed by the player, weather-dependent
  renewables, rationing by tier, brownouts that dim buildings and sour moods, a treasury.
- v0.13 (done): parks planned over connected parcels: paths lot to lot, benches people
  sit on, features by land value (courts to ferris wheels), adaptive trees, parks on paths.
- v0.14 (done): buses: lines drawn as loops of kerb-side stops, depots that dispatch and
  house them, riders who walk to a stop, wait, ride and pay.
- v0.15 (done): railway: trunk line and branches, level crossings, stations and freight
  yards beside the track, passenger and freight trains on headways, rail riders, rail freight.
- v0.16 (done): construction over time, eminent domain, redevelopment and density heights,
  vacant-land dressing and open-ground nature, graffiti and street grit, inspect UX.
- v0.17 (done): whole-project code review (docs/archive/reviews/REVIEW.md) and the first batch of fixes
  from it: long frontages parcel, roads join junctions they pass through, no stale rail
  segment panic, no lost truck cargo, no NaN geometry, egui focus and right-drag input fixes.
- Roundabouts: a Road tool preset that stamps a give-way ring over roads and junctions,
  with a live preview of what it cuts, joins and takes.

After v0.17 the work went in agent rounds (round 1 to 12 by 2026-11-21) rather than numbered
versions; what each round did is in `todo.md` ("Agents running") and, for finished items, in
`docs/archive/todo_done_2026-11-21.md`.

## Round 25 art notes [r25-art]

- **Window light is the room's lamp, not the district's paint.** `buildings/room_light.rs` `RoomLight` (Home, Office, Mixed, Works, Civic, Own) is set once per building in `Ctx::new`; `parts::window_light` recolours each lit pane by a hash of its place (no random draws). Venues, attractions and story districts with their own night light keep the look's colours (`Own`); a neon strip's offices and flats keep one pane in eight (`NEON_STRIP_ACCENT`).
- **Anything drawn on a lofted (twisting or tapering) wall goes on `LoftFacet`** (`parts/facades.rs`), which follows the wall's two triangles. Flat panes on a mid-floor outline cut through the glass.
- **One tower crane:** `buildings/crane.rs` `TowerCrane` (mast and slewing head as separate geometry, in mast coordinates), stood with `construction::stand_crane`. The crawler crane is the only other site crane.
- **`TunnelTag` is shared** by road tunnels and the metro's tunnels and cars (the Underground view shows them all). Whoever despawns by it must leave out the other owner's entities (`MetroTunnelTag`, `MetroCarTag`). `ND_DESPAWN_TRACE=1` logs every entity that goes with its components, to look up the id in a Bevy 'Entity despawned' warning.

## District stories: street kits [r25-walled]

Phase 1 of the district stories work (todo "District stories: work scope"), groundwork for Phase 3
("District stories change the streets too"). Looks only: nothing here touches the sim or the save.

- **One place per story: `nd_procgen::street::kit`** (`crates/nd_procgen/src/street/kit.rs`). A
  `StreetKit` says how a story dresses its streets: asphalt, paving and kerb tints, worn or not, kerb
  grime, road-paint brightness, puddles per 100 m, the lamp (`LampKit`: models by weight with their
  light colours, brightness against a plain lamp, spacing range, dead and flickering shares, paired or
  alternating), overhead wires (`Wires::None / Festoons / Tangle`), clutter (`Clutter::None / Alley /
  Strip`), a gate where the street enters the district (`Gate::Walled / Neon`), and whether the plain
  street trees and wooden poles stay. `kit_for(story)` gives the kit or `None`; today only the Walled
  Quarter (`WALLED`) and Afterglow Mile (`AFTERGLOW`) have one. `None` takes every old code path, so a
  city with no kit story draws exactly as before (test `a_city_without_a_kit_story_draws_exactly_as_before`).
- **Which kit a street takes** (`kit::run_stories`): each run (junction to junction) samples the
  district grid on both sides every 8 m, just inside the lots; the kit story with the most samples wins
  if it holds at least half, ties to the first in `Story::ALL`. Inside a district: its kit; on the
  border: the district's side all along; grazing a corner: plain. Junctions take the kit most of their
  arms have (`node_stories`), so pads and corners match. Deterministic, from the grid alone.
- **Drawing.** `generate_street_dressed(inp, Some(&districts))` (the app's `sync_roads`) returns the
  street mesh and a `StreetDressing`: per kit run a geometry with poles and wires in `Lod::Mid` (700 m)
  and clutter in `Lod::Near` (320 m), puddles (one mesh, a dark mirror material in the app), and
  `lamp_tones` (colour, brightness, flicker by lamp position) that `street_look` reads for the real
  lights and the ground pools. Lamps and gates go in the street mesh as all lamps do. The streets
  redraw when a kit story is set or cleared or a kit district is repainted (`streets::KitKey`), and
  the buildings redraw once then too (their story styles follow at once).
- **The Walled Quarter's kit**: dark worn wet ground with puddles, faded paint, cobra-head sodium and
  bare cold fluorescent tubes 25-40 m apart (a quarter dead, a fifth flickering, 45 % bright), concrete
  and wooden poles both sides 14-20 m apart (8-11 m tall) with transformers and junction boxes, bundles
  of cable along each side, cables across the street 6-12 m up (none below 6 m), service drops to the
  facades, alley clutter (rubbish bags, crates, stools, gas bottles, hand carts, tanks, a pipe along
  the wall), a gate of rough piers and a steel lintel hung with hand-painted boards.
- **Afterglow Mile's kit**: warm bright paired lantern posts 18-22 m apart with banners, festoons of
  bulbs and banners across the strip, lit A-boards, vending machines, planters and lit bollards, a lit
  arch with the district's name.
- **Buildings** (`buildings/walled.rs`, `buildings/afterglow.rs`; menus `district::story_styles`,
  picked in `choose.rs` before the look's menu, by the district's story, not the building's saved
  look, so the sim's looks and floors are untouched): the fused perimeter block and the clinic and
  workshop row (Walled Quarter; the Stacks stay on its menu), the sign-covered venue tower, the
  karaoke tower and flats over bars (Afterglow Mile; homes included). These styles are on no look's
  menu (test `story_styles_are_their_storys_alone`). Afterglow's signs, LEDs, awnings and windows take a
  warm palette whatever the look, set apart from Neo Tokyo Heights' cold.

**Plan for Phase 3 (no rewrite needed).**
1. *More kits*: add a `StreetKit` per story in `kit.rs` and a line in `kit_for` (Old Town cobbles and
   heritage lanterns, Eco Village light cool paving and painted bike lanes, Quiet Acres dim porch-lit
   verges, Lantern Lanes lanterns strung across, Shantytown unpaved). New looks that need new drawing
   become new enum values (`LampModel`, `Wires`, `Clutter`, `Gate`) and a match arm each; surfaces that
   need a new material (cobbles, painted bike lane) a new `Surface` or a `StreetDressing` mesh like the
   puddles.
2. *Rules beside the looks*: a `StreetRules` per story in **nd_sim** (`stories.rs`: speed limit factor,
   bike lane, crossing kind, traffic calming, fear/crime factor), `#[serde(default)]` where saved. The
   sim needs the same street-to-story answer: move `run_stories`' rule into nd_sim as a per-segment
   function over `Districts` (cached by `districts.version`), and have `kit.rs` call it, so the sim's
   speed limits and the drawn kerbs never disagree. The rule is per run today; per segment gives the
   same answer on a run that stays in one district.
3. *Gameplay hooks*: speed limits in the lane network's segment speed, bike lanes in mode choice (lane
   r25-realmin's area), crossings in the walk graph, fear in `stress.rs`/`crime.rs`; each reads
   `StreetRules` for the segment's story. Old saves: no story, plain rules, unchanged.
