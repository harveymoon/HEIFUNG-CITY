# Freight proposal: big rail yards, intermodal terminal, container port (HEIFUNG://CITY)

Nothing was edited, built or run. The proposal is based on the inventory and reference you supplied, plus a few things I checked in the code:
- **The map is 3.6 × 3.6 km** (`LAND_HALF` = 1,800 m in `landscape/mod.rs:50`), which is 1,296 ha in all. The trunk line runs on to 5 km past the map edge (`WAY_REACH`).
- The freighter is **70 m long** (`ports.rs:861`).
- Airports already have size tiers (`Airport::new(size, …)`) and count homes hit by noise (`homes_in_noise`). Both are patterns we can copy.

**The one decision Harvey needs to make:** a real hump yard is 4–8 km long, longer than the whole map. A real 740 m EU train is a fifth of the map's width. So the biggest yards and the longest trains can't be shown at true size. My suggestion:
- **Buildings are true size** (terminals, port, depot): at least the small end of the real ranges.
- **The hump yard stays "off the map"**, just past the edge, where the trunk already runs on.
- **Freight trains are 450 m long.** That is a real length (UK freight trains run 400–775 m), not a shrunk one.

---

## 1. What we have and what is missing (most important first)

| Real thing | Game today | Gap |
|---|---|---|
| Double track and passing loops; many trains on one line | Single track only. One train per branch, 6 trains in all (`MAX_TRAINS`) | **Everything else depends on this.** Without loops, extra yard tracks and more trains just queue. |
| Yard tracks that trains really use | 2–3 "sidings" are only drawn. The train stands on the main line, often the trunk itself | Yard tracks have to become real rail segments. |
| Real train length: 400–775 m (EU/UK), 2–3 km (US) | 5–12 wagons, at most about 200 m. It already sticks out past the 110 m yard | The length must fit the tracks it uses (see §2d). |
| Intermodal terminal: 5–60 ha, 2–12 tracks of 600–750 m, 2–4 gantry cranes | Fixed 110 × 56 m (0.62 ha), 1 gantry, about 20 boxes | It is about 20–100 times too small and can't grow. |
| Container port: 30–60 ha (regional), 2–3 berths, 2–3 quay cranes per berth | Fixed 96 × 56 m (0.54 ha), 1 berth, 1 crane, 60 boxes, a 70 m ship with 24 boxes | Same as above. Also no rail into the port. |
| Rail sidings into factories | Only drawn (brick and steel works) | Factories can't load straight onto trains. |
| Wagon types: hopper, tank, covered, flat, box wagon | Everything rides in ISO boxes, even logs | Bulk goods look and act wrong. |
| Run-round loop at the end of a branch | The train just "turns round" | The locomotive should run round its train, or there should be a loop. |
| Locomotive depot: a 4–12 road shed and a fuel pad | None | A place for staff and jobs, and it matters once there are more than 6 trains. |
| Marshalling / classification yard | None | Sorting mixed trains into local trip trains. |
| Bulk terminal: coal/ore heaps, grain silos, oil tanks | None (only a works' own private jetty) | Optional, later. |
| One box size everywhere | Rail counts 25 units a box; the port counts 40 | A small fix, but every new capacity number depends on it. |
| Exports go to the nearest yard | All exports pile onto the **first** yard placed (`market.rs:687`) | Wrong as soon as there are 2 or more yards. |

---

## 2. New and upgraded pieces

The general rule: each piece comes in **tiers**, the way airports do. The player picks a tier and places it as one piece. A tool shows its outline and says whether it fits: a long enough straight stretch of track, enough room for a shore berth, no homes in the way. A placed piece can be **upgraded in place** if the land next to it is free. Real terminals are built in stages this way: the first phase is usually 50–70% of the final site. Warehouse and logistics businesses **grow around it on their own**, using the existing weighting for nearby ports and yards.

### (a) Intermodal rail terminal (rail ↔ lorry containers)

| Tier | Size | Tracks | Cranes | Ground slots | Real reference |
|---|---|---|---|---|---|
| Small yard (today's piece, kept) | 110 × 56 m, 0.6 ha | 1 + loop | 1 gantry | about 20 → about 60 | a local railhead |
| **Medium terminal** | 600 × 180 m ≈ **11 ha** | 4 loading tracks of 500 m | 2 gantry cranes (RMG), about 50 m span | about 1,500 TEU, 3–4 high | small EU terminal: 2–4 tracks, 5–15 ha; Duisburg D3T is 4 × 350 m on 3.75–7 ha |
| **Large terminal** | 800 × 280 m ≈ **22 ha** | 8 tracks of 500 m | 4 RMG | about 4,000 TEU | large EU terminal: 6–12 tracks, 20–60 ha; Duisburg DIT is 6 × 700 m with 4 cranes |

- **Inside (sim):**
  - Each loading track is a real rail segment, and an arriving train takes a free one.
  - Each crane moves 25 boxes an hour (real: 20–30). The 2 cranes of a Medium terminal can do about 1,000 lifts a day.
  - The stacks, the lorry lane and the gate are real places. The terminal has **several gates**, which closes todo.md:160.
  - Lorries drive an internal road to their bays instead of appearing in them, which closes todo.md:433(b).
  - Empty boxes still go out to the container yards.
  - Jobs: 20 / 120 / 300 (real: 100–500).
- **What is drawn:**
  - Crane girders spanning the tracks and the lorry lane.
  - Rows of stacks, the gate canopy with number-reading portals, and lorry parking.
  - Light masts 30–40 m tall, lit all night.
  - Offices and a box repair shed.
- **Size versus demand:** the city's demand decides how busy it is. A Medium terminal in a small city runs mostly empty, and that is realistic.

### (b) Container port and shipping terminal

| Tier | Size | Berths / quay | Ship | Cranes | Real reference |
|---|---|---|---|---|---|
| Coaster quay (today's port, kept) | 96 × 56 m, 0.54 ha | 1 berth of about 80 m | 70 m coaster | 1 | a small river or short-sea quay |
| **Regional container terminal** | quay 500 m × 400 m deep ≈ **20 ha** (first phase) | 2 berths of 220–250 m | 180 m feeder ship (about 1,000 TEU, 28 m wide) | 2 per berth, ship-to-shore (STS) | regional port: 2–3 berths, 700 × 400 m, 30–60 ha |
| **Upgrade: phase 2** | quay 750 m × 400 m ≈ **30 ha** | 3 berths | feeder | 6–7 | — |
| Deep-sea terminal (only on maps with sea and room) | 1,000 m × 500 m ≈ **50 ha** | 2 berths of 400 m plus a barge berth | 300 m ship | 8 | APMT MV2 (86 ha) is the upper bound; maybe skip this tier |

- **Inside (sim):**
  - A ship carries about 1,000 TEU, but **only swaps what this city sends and receives**, for example 50–400 boxes per call. That is how feeder ports really work.
  - Each quay crane moves about 30 boxes an hour (real: 25–35).
  - A second ship berths instead of waiting at anchor.
  - Straddle carriers or rubber-tyred gantries (RTG) run the stacks; it is about 1,500 TEU of slots for the 20 ha phase.
  - Several gates, plus a reefer stack (refrigerated boxes) of 100–200 plugs.
  - **On-dock rail:** 2–3 tracks of 500 m behind the stacks. A port train runs straight to the intermodal terminal or off the map. This adds the missing port–rail link.
  - Jobs: 30 / 400 / 700.
- **Where it can go:** the shore needs water at least 150 m wide in front of it, plus a turning basin about 1.5–2 times the ship's length (roughly 300–350 m) somewhere along the way in. In practice that means **sea coasts only**. River ports keep the coaster quay.
- **What is drawn:**
  - Cranes that travel **along** the quay, with the boom reaching out over the ship. This fixes todo.md:164.
  - Stack blocks, the gate, the rail tracks with their own gantry, the reefer racks, light masts.
  - Mooring bollards and fenders along the quay.
- **Bulk (worth it, but later):** a **bulk terminal** of 15–25 ha:
  - 2 heaps (windrows) about 40 m wide by 400 m long, worked by a stacker-reclaimer;
  - a 250 m berth with a shiploader;
  - a rail loop where hopper trains tip their loads.
  - It serves the brick and steel works and power plants (coal or ore), and farms (grain silo).
  - Real ones are 30–100 ha. Ours is smaller and is honestly sized for one city's works.

### (c) Rail yards and track

1. **Double track and passing loops** (Road tool, Rail preset, new "double track" option):
   - Two tracks with 4.5 m between their centres, the real yard spacing.
   - A loop is a stretch of second track at least as long as the train (≥ 500 m) joined at both ends. In the sim, trains meet and pass there.
   - Routing picks a free track, and stretches of line act as blocks that one train holds at a time.
   - `MAX_TRAINS` goes from 6 to about 12–16. We measure the tick time before raising it further.
2. **Real yard tracks:** when a yard, terminal or port is placed, its tracks are laid as real rail segments. To the router they are just more loops.
3. **Run-round loop:** a dead-end spur gets a loop at its end. The locomotive uncouples, runs round its train and couples on at the other end. A rail ladder (the fan of switches) takes about 30 m per track.
4. **Industrial spur:**
   - The player draws track from the line to a factory lot. Any industrial lot within about 30 m of the track can take one.
   - A spur has 1–3 tracks of 150–300 m (10–20 wagons each).
   - The factory then loads and unloads wagons **directly**, with no lorry. It gets the rail price (×0.8 on imports) and the rail export bonus.
   - The existing drawn sidings at the brick and steel works become real.
   - Large firms near the line ask for a spur through the pressure system, as growth demand.
5. **Wagon types:** container flat (today's 14 m Lgns), open hopper 15 m (coal, ore), covered hopper 18 m (grain, cement), tank wagon 16 m (fuel, chemicals), covered van 18 m, timber or steel flat. Goods ride in the wagon type that suits them.
6. **Flat classification yard (marshalling yard, no hump):**
   - **12 sorting tracks of 500 m, 4.5 m apart, with a ladder at each end ≈ 1.2 km × 100 m ≈ 12–15 ha.**
   - Real flat yards are 10–30 tracks of 400–750 m on 10–40 ha, so this is the small end of the real range.
   - In the sim: mixed trains from off the map arrive and shunting locos sort the wagons by where they are going. Short "trip trains" then take them to the spurs and terminals.
   - Real wagons sit in a sorting yard for 20–30 h. In the game they wait 2–6 sim hours, or the city waits too long for its goods.
   - The big **hump yard** stays off the map. A tooltip can say "Trains from the mainline are sorted at the off-map hump yard". Real examples: Maschen is 7 km long, Kijfhoek 50 ha. Neither fits in a 3.6 km city.
7. **Locomotive depot:**
   - About **250 × 60 m ≈ 1.5 ha**: a running shed with 4 tracks of 60 m, a fuel pad with tanks, inspection pits and a sand tower.
   - A loop or a wye to turn locomotives; a wye would be about 300 × 300 m, so a loop is better.
   - In the sim: locomotives go there every N trips for fuel and checks, and new trains start from it rather than from the map edge. Jobs 40.
   - One depot is needed once there are more than 6 trains.

### (d) Train length: 450 m

- **Make-up:** 1–2 locomotives of 20 m, plus 30 container wagons of 14 m with 1.2 m couplings = **about 470 m. It carries 60 TEU (1,500 units).**
- **Why 450 m:**
  - It is a real length: UK freight trains run 400–775 m, and many EU branch lines take 450–600 m.
  - A 740 m train is a fifth of the map. The terminal would need 750 m tracks plus ladders, about 1.1 km in all, and 8 of those would fill a whole edge of the map.
  - It fits the 500 m loading, loop and sorting tracks above with about 30 m to spare.
- **Two train classes:** "trip trains" of 5–12 wagons (today's trains, up to 200 m) for spurs and the small yard, and mainline trains of 450 m.
- **A better future map:** if Harvey wants true 740 m trains, the map would need to be 6+ km across. That is a separate decision.

---

## 3. Fit with the map and the city

**Land.** An example freight city:

| Piece | Area |
|---|---|
| Large intermodal terminal | 22 ha |
| Flat yard | 13 ha |
| Regional port | 20–30 ha |
| Locomotive depot | 1.5 ha |
| Bulk terminal | 20 ha |
| **Total** | **about 80–90 ha, about 7% of the 1,296 ha map** |

- On top of that, warehouse and logistics land grows nearby, about 50–150 ha. Real terminals have logistics parks of 200–1,000 ha.
- Real port cities give 5–10% of their area to the port [K].
- All the pieces are optional. Small cities keep the small yard and the coaster quay.

**Where they go:**
- Along the trunk near the map edge: the trunk is at y = -480 m, and real yards sit 5–40 km out from the centre.
- The port goes on the sea coast.
- The placement tool warns when homes are within **150 m of a terminal, or 300 m of a yard or bulk heap**, using the noise counter that airports already have.
- Noise and light (night floodlights) lower land value, the same way airport noise does. A sound wall is an option.

**Connections:**
- Every terminal needs one avenue of at least 2+2 lanes to a highway junction within about 1 km. The tool warns if it is missing.
- The port's rail runs to the intermodal terminal or onto the trunk.
- Each gate has 4–8 lanes at the large tiers.

**Traffic:**
- Real terminals see 1–1.5 lorry visits per lift. At game demand, a busy Medium terminal gets **several hundred lorries a day**.
- That runs straight into the lorry cap: 1 lorry per 150 residents, already full 60–70% of the time (todo.md:161).
- **Terminal lorries need their own pool, or a cap that grows with throughput.** If not, the new pieces will look idle while lorries queue.

**Jobs:** Medium terminal 120, Large 300, port 400–700, depot 40, flat yard 80. All are 24/7 shift jobs.

**Old saves, without breaking them:**
- Add `tier` to `Facility` and `Port` with `#[serde(default)]` set to **Legacy**. Legacy means exactly today's sizes: 110 × 56 m and 96 × 56 m, with today's crane and berth.
- Old yards and ports load and run as they do now. They show an **"Upgrade"** button that offers the next tier if the land is free; if it isn't, it says what is in the way.
- Single track stays valid, since a line with no loops is still a legal network.
- Boxes already in a save keep their 40 units. Only new boxes use the shared 25 units per TEU (half of a 50-unit FEU wagon).
- New dispatch and routing choices use hashes, not new world random draws (keeps the sim deterministic).
- Before merging: load a **copy** of Harvey's newest save. Never touch `target/release` or the saves in it.

---

## 4. Phased plan: lanes of about 4 hours, files kept apart

Round 24 is a feature round; cleanup rounds are 22, 25, 28. Per Harvey's standing rule, these go into **todo.md first**, and agents start only when Harvey says go. The number of agents depends on the machine's load at the time.

**Round 24: foundations (5 lanes, no shared files)**

| Lane | Work | Files (only these) |
|---|---|---|
| **F0 freight-ref** | Write `docs/scale/freight.md` from the reference in this proposal. Add a freight probe that measures boxes a day, train waits, crane use, lorry waits, tick time and box count, run on the demo_city seeds. **This is the baseline for every later lane.** | new `docs/scale/freight.md`, new `crates/nd_sim/examples/freight_probe.rs` |
| **F1 rail-loops** | Double track and loops in the router. Free-track choice, blocks, meeting and passing trains. Raise `MAX_TRAINS` to 12 with a test. | `world/trains.rs`, `rail/train.rs`, `rail/track.rs`, `rail/tests.rs` |
| **F2 yard-tiers-sim** | `tier` field (Legacy/Small/Medium/Large) and size by tier. Lay the yard's tracks as real rail segments when it is placed. Apron and box room grow with the tier. Several gates. | `rail/facility.rs`, `rail/mod.rs` (constants), `rail/freight.rs` |
| **F3 port-tiers-sim** | `Port.tier`, several berths and cranes per berth, quay length, a 180 m feeder ship that swaps only part of its load, the shore and water-width check. | `ports.rs`, `world/water/ships.rs` |
| **F4 freight-units** | One box unit (25 per TEU) for rail and port. Exports go to the **nearest** yard or port, not the first. Port box room grows with area, like the yard's. | `world/market.rs`, `world/containers.rs` |

- **Order of merging:** F1 and F2 meet only through the router: to F1's routing, F2's yard tracks are just more loops. Merge F1 first, then F2.
- **Risks to measure:**
  - Trains locking each other on single track with loops (deadlock): probe for 7 sim days.
  - Tick time with 12 trains and 5,000+ box records.
  - Save size.
  - Old saves loading: use a copy of Harvey's newest save.
  - Determinism: the demo_city seeds.

**Round 26: making it visible and placeable**
- **F5 yard-draw:** a sized terminal with real tracks, gantries spanning the tracks, stacks and a gate. Files: `nd_procgen/src/buildings/rail.rs`.
- **F6 port-draw:** quay cranes that travel along the quay (todo.md:164), several berths, stack blocks, on-dock rail. Files: `waterworks.rs`, `harbour.rs`, `docks.rs`.
- **F7 placement-tools:** tier picker, outline ghost, fit checks, Upgrade button, double-track option. Files: `nd_app/src/tools/rail.rs`, `road.rs`, and the matching UI panel.
- **F8 terminal-lorries:** internal roads, so lorries drive in instead of appearing (todo.md:433 b and c). A lorry pool that scales with throughput (todo.md:161). Files: `world/box_lorries.rs`, `world/forwarders.rs`, `cargo_hubs.rs`.

**Round 27: industry rail**
- **F9 spurs-sim:** the factory-siding flag, direct wagon loading, the rail price for that firm, spur demand from the pressure system. Files: `world/industry.rs`, `world/pressure.rs`.
- **F10 wagon-kinds:** hopper, tank, van and flat wagons; goods mapped to a wagon type. Files: `rail/freight.rs`, with rendering in a new `render/wagons.rs`.
- **F11 run-round and depot:** run-round moves; the depot piece with its fuel cycle. Files: a new `rail/depot.rs` and a new `world/depot.rs`.
- **F12 spur-draw:** replace the brick and steel works' fake sidings with real ones. Files: `brick_works.rs`, `industrial.rs`.

**Round 28 is a cleanup round, so round 29: the big pieces**
- **F13 classification yard** (flat yard, shunting locos, trip trains).
- **F14 bulk terminal** (heaps, shiploader, tipping loop).
- **F15 port–rail trains** (port ↔ terminal shuttles).
- The **photographer** in round 28 tours a test city with the new pieces and reports on how they look before round 29.

**What waits, and why:**
- The deep-sea tier, true 740 m trains and a bigger map all depend on Harvey's decision about map size.
- The bulk terminal waits until wagon types exist.
- The classification yard has nothing to sort until there are spurs and many destinations.

**What to measure each round** (with the F0 probe):
- Boxes a day through each terminal, against its capacity.
- How long trains wait at switches.
- How long ships wait at anchor.
- How long lorries wait at gates, and how many drive empty.
- Tick time, box count and save size.
- Homes in the noise zone.

---

## Harvey's decisions and additions (2026-11-30)

- **Decided:** buildings at true size; mainline freight trains 450 m; the hump yard stays off the map.
- **Timing:** not in round 24; kept in todo.md for a later round.
- **Big works follow the land:** really large constructions (terminals, ports, yards, airports, big plants) are not one standard rectangle. They take many plots and their outline follows the shoreline and the landscape: a quay that runs along the real shore, stacks and tracks that bend with the land, cut-and-fill where needed, levels that follow the ground.
- **Grow by upgrading:** facilities get an "Upgrade size" option and can keep growing, tier after tier, taking the land next to them (buying the plots), the way real terminals are built in phases.
- **The international airport should be huge too.** Today it is 1,760 x 600 m (about 106 ha) with two runways. Real ones: a runway for narrow-body jets is 2,000-2,500 m, for wide-bodies 3,000-4,000 m; real international airports cover 600-1,200+ ha (Gatwick about 670 ha, Heathrow about 1,230 ha). Tiers: airfield -> regional -> international -> hub, each upgrade lengthening and adding runways, terminals, taxiways, aprons, cargo and maintenance areas. A wide-body runway (3+ km) nearly spans the 3.6 km map: the map-size decision applies here too.
- **Machines as realistic as possible:** every crane, gantry, straddle carrier, reach stacker, shunting loco, stacker-reclaimer, shiploader, air-bridge, tug and fuel truck modelled on real types and sizes (with sources, as in docs/scale/), moving at real speeds and cycles.
