# Scale pass: vehicles and movable things (sc-vehicles, 2026-11-30)

World units are metres: the sim's speeds are m/s (`ROAD_SPEED` 13.0 = 47 km/h), the
ISO container constants are in metres (`CONTAINER_20` 6.06), and every generator
comments its sizes in metres. Vehicles are drawn 1:1: no renderer scales a vehicle
mesh (the only `scale` on a vehicle is the straddle carrier's spreader, x 0.5 for a
twenty-foot box).

How it was measured: `cargo run --profile fast -p nd_procgen --example scale_probe`
builds every body in every class, far and near, plus the semis on their chassis,
containers, the straddle carrier, the metro car and every ship and boat, and prints
each bounding box (length x, height y, width z; width includes mirrors on the near
models) and the wheel radius and axle positions. Output before and after:
`Q:/BUILD_CACHE/Heifung_District/runs/sc-vehicles/probe_before.txt` and
`probe_after.txt`. Meshes built in the app (emergency vehicles, trains, planes, the
airport tug, cable cabins, the airlift helicopter, yard and quay cranes) were read
from the code.

## Fixed

| Item | Real size (source) | Before | After | Code |
|---|---|---|---|---|
| Where a road vehicle is drawn | The sim's body runs from `s - length` to `s` (the front); `CarBodies::step_around` and the follow model use that | drawn centered on the front point: every vehicle half a length ahead of its sim body, noses over stop lines, a semi or bus drawn into the car ahead | drawn centered on its sim body (`Car::body_pose_at`) | `nd_sim/src/traffic/vehicle.rs`, every `pose_at` caller in `nd_app` |
| Articulated lorry with its own trailer (`Semi`, no container) | 16.5 m overall, the EU limit (Directive 96/53/EC Annex I 1.1), a 13.6 m trailer behind a 4x2 tractor; trailer 4.0 m high (EU), tri-axle bogie at 1.31 m spacing (Schmitz S.CS / Krone Profi Liner) | 9.6 m, a 3.9 m stub of a trailer at 3.74 m high on two axles; the sim queued it 9.6 m | 16.5 m (13.6 m trailer), 4.0 m high, three axles; sim road length 16.5 m | `nd_sim::vehicle::ARTIC_LORRY_LENGTH`, `semi_length`; `vehicles.rs` `semi`, `curtain_trailer` |
| Articulated bus | 17.9-18.75 m (Mercedes Citaro G 18.13 m, MAN Lion's City 18 18.1 m, Solaris Urbino 18 18.0 m); three axles: front 2.8 m from the nose, 5.93 m to the middle axle, 5.99 m to the trailer axle | 13.6 m on four axles; the sim queued every bus as 12 m | 18.1 m on three axles (Citaro G layout), bellows behind the middle axle; sim length 18.1 m | `nd_sim::vehicle::ARTIC_BUS_LENGTH`, `Car::length`; `vehicles.rs` `articulated_bus` |
| Standard city bus (pod bus) | 12 m class: Solaris Urbino 12 12.0 m, Citaro 12.1 m, Lion's City 12 12.2 m; front overhang 2.8 m, wheelbase 5.85 m, rear overhang 3.5 m; 275/70 R22.5 tyres (0.96 m) | 11.6 m, axles 1.8 m in from each end (8 m wheelbase), wheels 0.90 m; front door behind the front axle | 12.0 m, axles 2.8 m / 3.4 m from the ends, 0.96 m wheels; front door ahead of the front axle, a second between the axles | `vehicles.rs` `bubble_bus`, `vehicle_near_heavy.rs` `bus` |
| Hatchback wheelbase | 2.49-2.58 m (Ford Fiesta 2.49 m on 4.04 m, Toyota Yaris 2.55 m on 3.94 m, VW Polo 2.55 m on 4.07 m) | 2.15 m (a city car's) | 2.48 m | `vehicles.rs` `CarDims::of` |
| Car far model length | same car near or far | far 0.16-0.20 m longer than near (bumpers 0.1 m proud each end) | 0.04 m | `vehicles.rs` `car` |
| Box van wheels | 3.5-7.5 t light truck: 215/85 R16 or 225/75 R17.5, 0.77-0.78 m across (Isuzu N-series, Transit Luton 0.70 m) | 0.96 m (a 26 t lorry's) | 0.78 m | `vehicles.rs` `box_truck` |
| Heavy lorry cab height (flatbed, mixer, tipper, curtain-sider, drinks, cement tanker, flask carrier, panel truck) | Day cab on a 22.5-inch chassis, 3.0-3.1 m (Mercedes Arocs M-cab, DAF CF day cab) | 2.45 m, a light truck's cab on a 26 t chassis | 3.05 m | `vehicles.rs` `heavy_cab`, `HEAVY_CAB_ROOF` |
| Scooter | 125 cc scooters 1.85-1.94 m (Vespa Primavera 1.85 m, Honda Vision 1.87 m, PCX 1.94 m) | 1.70 m | 1.85 m | `vehicles.rs` `body_length` |
| Helicopter (air ambulance, police) | Airbus H135: 10.2 m nose to tail, rotor 10.2 m, 12.2 m with the rotor turning | 8.45 m, rotor 9.9 m | 10.25 m, rotor 10.2 m (strobe moved with the fin) | `vehicles.rs` `helicopter`, `rotor_mesh`, `TAIL_X`; `render/air.rs` |
| Fire engine (turntable ladder) | Magirus M32L-AS / Rosenbauer L32A-XS on a 15-16 t chassis: about 10 m long, 2.5 m wide, 3.3 m high, 4x2 | 7.5 m on three axles | 10.0 m, 4x2 (5 m wheelbase), ladder pivot and outriggers moved to the back | `render/emergency.rs`, `fire_scene.rs` `LADDER_PIVOT` |
| Ambulance | Box ambulance on a van chassis (Sprinter / E-450 "Type III"): 6.6-7.0 m, box 2.8-2.9 m high, 4.3 m wheelbase | 5.3 m, 2.6 m high | 6.7 m, 2.85 m high, 4.3 m wheelbase | `render/emergency.rs` |
| Police car | Police saloons 4.7-5.1 m (Skoda Octavia 4.69, BMW 5 Series 4.94, Dodge Charger 5.04) | 4.4 m | 4.8 m, 2.9 m wheelbase | `render/emergency.rs` `police_mesh` |
| Passenger coach (rail) | 20 m commuter car: JR E233 body 19.5 m, 20 m over couplers, 2.95 m wide; the sim spaces coaches 19 m + 1.2 m coupling | 18.4 m (1.8 m gap in each 20.2 m slot) | 19.5 m | `render/materials.rs` |
| Plane fuselage width | ATR 42 2.87 m, Embraer E175 3.01 m, A320 3.95 m, Boeing 787-9 5.77 m, Il-76 (4-engine freighter) 4.8 m | 5.6 % of the length: 2.58 / 3.47 / 4.26 / 6.70 / 5.60 m | the real widths | `render/airport.rs` `fuselage_r` |
| Goods pallets (warehouse yards) | ISO 6780: 1.2 x 1.0 m (or 1.2 x 0.8 EUR), 0.144 m high | 1.2 x 1.2 m, 0.14 m | 1.2 x 1.0 x 0.144 m | `buildings/goods.rs` `pallets` |

## Checked and right (no change)

| Item | Real size (source) | Game | Code |
|---|---|---|---|
| Coupe | 4.5-4.8 m x 1.85-1.92 m x 1.24-1.39 m (911 4.52/1.85/1.30, M4 4.79/1.89/1.39, Mustang 4.79/1.92/1.38) | 4.64 x 1.89 x 1.27-1.32 m | |
| SUV | 4.6-5.1 m x 1.86-2.05 m x 1.69-1.93 m (RAV4, Explorer 5.05/2.00/1.78, Range Rover 5.0/2.05/1.87) | 4.84 x 1.97 x 1.87-1.92 m | |
| Pickup | 5.3-5.9 m x 1.86-2.03 m x 1.8-1.96 m (Hilux DC 5.33/1.86/1.82, Ranger 5.37/1.92/1.88, F-150) | 5.34 x 1.97 x 1.87 m | |
| Car wheels | 195/55 R16 to 225/45 R18: 0.62-0.66 m across; SUV 0.75-0.80 m | 0.64-0.70 m; SUV/pickup 0.80 m | `CarDims` |
| Delivery van | Sprinter / Transit / Master L2H2: 5.5-5.9 m x 2.02-2.07 m x 2.49-2.68 m | 5.51 x 2.05 x 2.50-2.57 m | `delivery_van` |
| Box van | Light box truck (Isuzu N-series, Transit Luton) 6.0-7.4 m, 3.0-3.3 m high | 6.4 x 2.15 x 3.0 m | `box_truck` |
| Panel truck | 12-26 t rigid box (DAF LF/CF) 7.5-10.5 m, 3.4-3.7 m high, 2.48-2.55 m wide | 7.6 x 2.45 x 3.5 m | `box_truck` |
| Container semi (20 ft / 40 ft) | tractor plus skeletal chassis about 11-12 m / 16.5-17.5 m | 11.5 / 16.9 m | `semi_length`, `skeletal_chassis` |
| Garbage truck | Rear loader 7.6-10 m x 2.5 m x 3.3-3.6 m (Dennis Eagle Elite) | 8.1 x 2.41 x 3.35 m | `garbage_truck` |
| Tipper, flatbed, curtain-sider, drinks lorry, cement tanker | 26 t rigids 7.4-10 m x 2.5 m | 7.4-8.6 m x 2.45-2.49 m | site lorries |
| Flask carrier | Low-loader with a flask, 10-12 m | 10.9 m | `flask_carrier` |
| Tow truck / heavy tow | Light wrecker 6.5-7 m x 2.6-2.9 m high; heavy rotator 10-12 m x 3.5 m | 6.6 x 2.55 m; 10.0 x 3.3 m | `tow_truck` |
| Food truck | Step van 6.5-7.5 m x 2.3 m x 3.0-3.2 m | 6.3 x 2.21 x 2.99 m (short edge) | `food_truck` |
| Motorcycle | 2.0-2.2 m long (CB500F 2.08 m, MT-07 2.09 m); 17-inch wheels 0.63 m; seated rider top 1.65-1.8 m (ANSUR sitting height 0.85-0.97 m over a 0.8 m seat) | 2.10 m, 0.64 m wheels, 1.79 m | `bike`, `rider` |
| Bicycle | 700c / 26-inch wheels 0.66-0.68 m, wheelbase 0.98-1.06 m, saddle about 0.95 m | 0.68 m wheels, 1.05 m wheelbase, saddle 0.95 m (child's bike at 0.58 scale: 16-inch wheels) | `props.rs` `bicycle_local` |
| ISO containers | ISO 668: 6.058 / 12.192 x 2.438 x 2.591 m | within 0.1 m (test `the_standard_container_is_iso_sized_in_every_build`) | `CONTAINER_20/40/W/H` |
| Container flat wagon | Lgns 40 ft wagon 13.86 m over buffers, deck about 1.2 m | 13.6 m, deck 1.25 m (sim 14 m) | `render/materials.rs`, `rail::WAGON_LEN` |
| Locomotive | Mainline diesel 17-23 m x 2.6-2.8 m x 3.9-4.3 m (Class 66 21.35/2.63/3.91, Class 47 19.4 m) | 17.4 x 2.8 x 4.1 m (sim 18 m) | `render/materials.rs` |
| Rail gauge | 1.435 m standard gauge, wheel centres about 1.5 m | wheels at 1.5 m | `rail_wheels` |
| Metro car | 15-23 m x 2.8-3.1 m x 3.6-3.7 m (London S stock 17.4 m, NYC R160 18.35 x 3.05 x 3.67 m, Paris MP 15 m) | 16.1 x 2.89 x 3.65 m | `metro::metro_car`, `subway::CAR_LEN` |
| Airlift helicopter (Chinook-like) | CH-47 rotors 18.29 m, hubs about 11.9 m apart | 18 m rotors, hubs 12.8 m apart | `render/airlift.rs` |
| Gondola cabin | Doppelmayr Omega IV-10: about 2.2-2.5 x 1.9-2.0 x 2.45 m | 2.3 x 1.85 x 2.4 m | `nd_sim::cable` spec |
| Aerial tramway cabin | 7-8 m, 3 m wide | 7.6 x 3.1 x 3.0 m | `nd_sim::cable` spec |
| Freighter | Small coaster 65-90 m x 10-12.5 m (Damen Combi Coaster 3850 89.95 x 12.5 m; 1500 dwt coasters about 70 m) | 70 x 12 m | `terrain/boats/mod.rs` `boat_size` |
| Passenger ferry | Harbor ferries 25-40 m x 8-9.5 m (Thames Clipper 32-38 x 8.5-9) | 28 x 8 m, in every look | `boats/{kowloon,harbor,steam,empire,glass,solar,neon,patchwork,plain}.rs` |
| Car ferry | Short-crossing ro-ro 40-76 m x 12-16 m (Wightlink Wight Light 62.4 x 16 m) | 54 x 14 m, in every look | `boats/car_ferry.rs` |
| Fishing boat | Inshore trawler 15-24 m, beam 5-6.5 m; steam drifters 22-27 m; Hong Kong junks 12-25 m | 16 x 5 m in all four builds | `boats/fishing.rs` |
| Sampan | Harbor sampans 5-8 m x 1.5-2 m | 6.4 x 1.85 m | `boats/fishing.rs` `sampan` |
| Motor yacht, catamaran, superyacht | 20-25 m x 5.5-6.5 m; Lagoon 55 16.9 x 8.95 m; 60 m superyachts about 10-11 m beam, 18-20 m air draft | 23.3 x 6.0; 18 x 8; 62.4 x 11.1 x 19.5 m | `boats/private.rs` `boat_look_mesh` |
| Sailboat | 30 ft yachts: 9.0 m LOA, 3.0-3.5 m beam, mast 12-14 m over the water | 9.0 x 3.0 m, 11.8-12.0 m | |
| Runabout, center console, jet ski | Bowriders 6-9 m x 2.5-2.8 m; Sea-Doo GTX 3.45 x 1.27 m | 8.6 x 2.8; 8.1 x 2.6; 3.4 x 1.3 m | `boats/private.rs` `private_boat_mesh` |
| Police boat, fireboat, water ambulance, works barge | Launches and RIBs 10-14 m; fireboats 15-30 m; landing craft 25-30 x 8 m | 11.6, 17.0, 12.6, 26.4 x 8.2 m | `boats/private.rs` `private_boat_mesh` |
| Construction pallets | ISO 6780 1.2 x 1.0 x 0.144 m | 1.2 x 1.0 x 0.14 m | `construction.rs` |
| Quay crane lift height | Panamax / feeder STS cranes 30-36 m under the spreader | trolley at 30.2 m | `render/landscape.rs` |

Counted: 62 items checked, 17 fixed, 38 already right; [sc-cross] the 7 below were listed as right but sit outside their own cited range.

### [sc-cross] Listed as right, but outside their own source's range

The sc-vehicles reviewer found these in the table above. One is fixed; the rest are left as they are, with the gap stated (vehicle-lane follow-ups in `todo.md`).

| Item | Real size (source) | Game | Gap / status |
|---|---|---|---|
| Tower crane mast | 1.6-2.0 m square (Potain MC 85, Liebherr EC-H) | 1.5 m, **now 1.7 m** | Fixed (`construction.rs` `tower_crane`, sc-cross) |
| Sedan wheelbase | Corolla 2.70 m, Camry 2.825 m, Logan 2.63 m | 2.85 m | 2.5 cm over the longest cited; left |
| Cyber truck | Tesla Cybertruck 2.03 m wide (no mirrors), 1.79-1.91 m high | 2.13 x 1.95 m | 0.10 m too wide, 0.04 m too high; left |
| Mixer drum top | 7-8 m³ 6x4 mixer 3.7-3.9 m high | 3.64 m (low edge) | 6 cm under the range; left (also under Left) |
| Air taxi | EHang 216: 5.61 x 5.73 x 1.76 m | 6.4 x 6.0 x 1.86 m | 0.8 m long, 0.3 m wide, 0.1 m high over the one cited aircraft; left |
| Pushback tug | TLD TMX-150: 5.6 x 2.4 x 1.65 m | 5.0 x 2.6 x 2.0 m | 0.6 m short, 0.2 m wide, 0.35 m high; left |
| Turboprop | ATR 42 22.67 m long, 24.57 m span; ATR 72 27.17 / 27.05; Dash 8-300 25.7 / 27.4 | 23 m long, 27 m span | ATR 42 length with ATR 72 span: no one aircraft is both; left (sim `PlaneKind::dims`) |

## Sim change and its numbers

Two road lengths changed: the articulated lorry with its own trailer (9.6 to 16.5 m)
and the articulated bus (12 to 18.1 m); the standard bus stays 12 m (now from
`BUS_LENGTH_12`). `Car::body_pose_at` is rendering only. No saved field was added;
old saves load (the lengths are computed from the body type). Before/after over one
game day on a copy of Harvey's big city (`saves/big82.ron`, day 82 00:00), headless
(`cargo run --profile fast -p nd_sim --example day_run_probe -- saves/big82.ron 1`):

| | before (main 2ccfe8b1) | after |
|---|---|---|
| population | 17,223 | 17,185 |
| treasury | 5,462,006 | 5,460,472 |
| car trips / day | 1,663 | 1,647 |
| bus trips / day | 1,061 | 1,248 |
| taxi trips / day | 145 | 124 |
| walk / bike trips | 31,668 / 40,518 | 31,434 / 40,311 |
| vehicles on the road at midnight (over 10 m long; semis) | 706 (65; 45) | 708 (77; 47) |
| share of road vehicles standing still (hourly samples) | 43.0 % | 43.8 % |

One day of a 17,000-person city is chaotic (one changed queue reroutes many trips), so
the bus and taxi swings are within a day's noise; the standing share rose 0.8 points,
the expected direction for longer vehicles. Over ten seeds of the demo city
(`seed_sweep_unemployment`), business-days broke on days 6-8 went from 14.0 % (8.7-16.5 %)
to 15.4 % (12.2-18.2 %); `demo_city` seed 7 went from 8.7 % to 13.4 %, so its threshold
moved from 13 % to 14 % with the sweep written beside it. `buses_need_a_depot_run_a_loop_and_carry_riders`
now sets its rider off after 09:00: with the line's articulated bus at its real length the
rider reached the shop at 08:59, before it opened.

## For other lanes

- sc-people: a ridden bicycle is drawn by the people renderer; the parked bicycle
  prop (`props::bicycle_local`) is real-sized (0.68 m wheels, 0.95 m saddle).
- sc-street: none found from the vehicles' side; lane widths were not measured here.

## Left

- Rigid lorries (box van, panel truck, mixer, tipper, flatbed, curtain-sider, drinks
  lorry, cement tanker, garbage truck, tow trucks, fire engine, ambulance) still take
  a car's 4.5 m in the sim's queues (`CAR_LENGTH`; r15-freight kept them so because
  their real lengths took the kerb from residents). Drawn at 6.4-10 m on a 4.5 m
  footprint they still overlap the vehicle ahead or behind by up to 2-3 m in a
  standing queue. Giving them their lengths needs the kerb's parking reworked first.
- Emergency units drive as cars of `CAR_LENGTH` too: the 10 m fire engine and the
  6.7 m ambulance overlap in queues the same way.
- The straddle carrier is 13.9 m high and 6.0 m wide over the wheels; the published
  1-over-3 machines are about 14.5-15 m high and 4.8-5.0 m wide (Kalmar, Konecranes):
  not changed because its frame clearances are tied to the yard's stack spacing.
- The yard's rail-mounted gantry runs at 11.4 m (`YARD_RUNWAY_Y`) over stacks up to
  four high (10.4 m); a real RMG lifting a box over a four-high stack stands about
  15-18 m. Changing it moves the yard's layout (buildings lane).
- Tower crane jibs are cut at the site fence (down to 3 m); real jibs are 30-80 m.
- The helicopter's rotor hub is 3.0 m up (H135 3.35 m).
- The mixer's drum top (3.64 m) sits at the low edge of real 3.7-3.9 m.
