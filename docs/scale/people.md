# Scale pass 2026-11-30: people (sc-people)

World units are metres: the sim's speeds are `WALK_MPS` 1.4 / `BIKE_MPS` 4.5 "metres per second"
(`crates/nd_sim/src/world/mod.rs`), lane and lot sizes are metres, and the figure meshes are
modelled in metres at scale 1 (`crates/nd_procgen/src/people.rs`). A figure is drawn at
`Appearance::stature(age)` times that mesh.

How it was measured: `cargo run -p nd_procgen --example scale_people_probe` builds every figure
(far and near, standing, sitting, riding, child) and prints its bounding box and shoulder width,
then the shown height by age over 4,000 citizen seeds. The sim's one-day numbers come from
`cargo run -p nd_sim --example scale_day_probe -- <save>` (both new in this pass).

The game has no sex attribute (names, looks and outfits are unisex), so adult heights are drawn
from the pooled distribution of both sexes: the stored `height` factor (a triangle on 0.9..1.1)
maps to metres with the pooled mean and SD. A per-sex split would need a design decision (see Left).

## Items

| Item | Real reference (range, source) | Before | After | Code |
| --- | --- | --- | --- | --- |
| Grown-up height | Mean 1.654 m both sexes (men 1.713, women 1.595: NCD-RisC, eLife 2016;5:e13410, 1996 cohort world means); within-sex SD ~7 cm (CDC NHANES 2015-18) so pooled SD 9.2 cm; p5-p95 about 1.50-1.81 | mean 1.795, p5 1.674, p95 1.919, max 1.968 (8.5% tall: every grown-up a tall man) | mean 1.653, p5 1.502, p95 1.809, max 1.871 | `nd_sim/src/looks.rs` `ADULT_MEAN_M`, `HEIGHT_SPREAD_M`, `adult_height_m` |
| Children by age | WHO Child Growth Standards (0-5 y) and WHO Growth Reference 2007 (5-19 y), sex-averaged medians at mid-year: 0.5 y 66.7 cm, 5.5 y 112.7, 10.5 y 141.1, 15.5 y 166.5 (as a share of the age-19 median 169.85, times the person's own grown-up height) | a straight power curve from 0.42 of grown-up: age 0 0.79 m, 5 y 1.18, 10 y 1.48, **17 y 1.88 (taller than every grown-up: the child mesh's bigger head was not allowed for)** | age 0 0.65, 5 y 1.10, 10 y 1.37, 14 y 1.59, 17 y 1.65 | `looks.rs` `GROWTH`, `height_m`, `CHILD_FIGURE_CROWN_M` |
| The old | Baltimore Longitudinal Study of Aging (Sorkin, Muller, Andres, Am J Epidemiol 1999;150:969): 30-70 y men lose ~3 cm, women ~5; by 80 ~5 and ~8 | flat, then a 3% step at 75 | gradual from 30: -1% at 60, -2.4% at 70, -3.9% at 80, -5.4% at 90 | `looks.rs` `SHRINK`, `shrink` |
| Figure crown (mesh) | stature is crown height (Bodyspace) | scale 1 = 1.795 m to the top of the hair, the scale taken as "1 = average" | scale = height_m / 1.76 (adult crown) or / 1.827 (child mesh); test `the_crown_is_where_the_looks_scale_it_from` keeps the mesh and the constants in step | `people.rs` `HEAD_H`, `NECK_H`, `SHOULDER_Y`; `looks.rs` `FIGURE_CROWN_M` |
| Far figure shoulder width | Bideltoid breadth 465 mm men / 395 women, chest breadth 305 / 280 (Pheasant & Haslegrave, *Bodyspace* 3rd ed. 2006, British adults) | 0.65 m over the arms at scale 1 (0.61 m on an average grown-up), torso 0.44 | torso 0.32, 0.52 m over the arms (0.49 m on an average grown-up; slim 0.45, broad 0.54), as the near figure (0.49) | `people.rs` `person_mesh` `tw` |
| Far figure head | Head height 232 / 217 mm, breadth 155 / 145, length 195 / 180 (Bodyspace) | 0.27 x 0.22 x 0.24 m box, no neck | 0.24 x 0.17 x 0.21 plus a neck | `people.rs` `head` |
| Near figure | as above | crown 1.765, 0.49 m over the arms at scale 1 | unchanged (it was right); now drawn at the real heights | `people_near.rs` |
| Bench sitter | Public bench seat 0.43-0.48 m (ADA 2010 903.4 / EN 581-2 seating) ; benches drawn with the seat top at 0.475 | figure modelled on a 0.46 seat but scaled whole by stature: a child's seat 0.2-0.3 m, half into the slats | lifted by `BENCH_SEAT x (1 - stature)`: every sitter's seat on the bench, a child's feet off the ground | `nd_app/src/render/citizens.rs` (`bench_lift`) |
| Cyclist's bike (far) | City bike wheelbase 1.05-1.15 m; 700x35c wheel 0.69 m (ISO 5775 622 mm rim); upright bars ~1.05-1.15 m | wheelbase 1.10, bars 1.24 m, rider seat-to-crown 1.05 | as the near bike: wheelbase 1.06, bars 1.12, seat-to-crown 0.92 (Bodyspace sitting height 0.91 / 0.85); arms reach the grips | `people.rs` rider branch; stand-in `render/materials.rs` |
| Plain stand-in figures | as the figures | 0.50 m wide, 0.25 m cube head; bike stand-in crown 1.95 | 0.46 wide, 0.17 x 0.24 head; bike crown 1.83 | `render/materials.rs` |
| Picking a person | the figure's height | 1.75 m | 1.65 m (mean grown-up) | `nd_app/src/tools/pick.rs` `FIGURE_HEIGHT` |
| Park hooded figure | pooled grown-up 1.654 m, bideltoid 0.40-0.47 | 1.90 m to the hood, 0.48 wide | 1.70 to the hood (crown ~1.65), 0.46 wide | `nd_procgen/src/buildings/park.rs` `hooded_figure` |
| Stadium fans seated | Seat 0.43 m (Green Guide 6th ed. / EN 13200-1: seat width 0.46-0.50) + sitting height 0.88 m pooled = head 1.30 m over the tread | 1.10 m tall, 0.55 wide | 1.30 tall, 0.48 wide | `buildings/services.rs` stadium rig |
| Stadium fans at the gates | 1.654 m, 0.46 m across | 1.70 x 0.55 x 0.55 | 1.65 x 0.46 x 0.30 | same |
| Footballers on the pitch | top-league mean ~1.82 m (CIES Football Observatory) | 1.80 | already right | same |
| Swimmers | head breadth 145-155 mm | head 0.22 m across | 0.17 | `buildings/shore.rs` `beach_water` |
| Bathers lying on the beach | 1.65 m long | 1.74 m head to foot | already right (within the range) | `shore.rs` `beach_crowd` |
| Motorbike rider | Sitting height 0.91 men / 0.85 women + helmet 4-5 cm | seat to helmet top 1.02 m | 0.95 | `nd_procgen/src/vehicles.rs` `rider` |
| Construction worker | grown-up (mostly men 1.71) + helmet | head top 1.64, helmet 1.77 | already right | `buildings/construction.rs` `worker` |
| Clean-up crew worker | as above | crown 1.73, helmet 1.81 | already right | `nd_app/src/render/cleanup.rs` |
| Metro platform figures | grown-up | capsule 1.63 m x 0.48 | already right | `nd_app/src/render/subway.rs` |
| Firefighters | grown-up + helmet 10-12 cm | crown 1.74, helmet 1.86 at scale 1, drawn at the citizen's stature | already right (now at the real stature) | `people.rs` `firefighter_mesh` |
| Tourists | as citizens | as citizens | follow the citizens' fix (same `stature`) | `nd_app/src/render/districts.rs` |
| Walking speed | Grown-ups 1.38 m/s comfortable (Bohannon & Williams Andrews, Physiotherapy 2011;97:182-189: 20-59 y); street crossing 1.2-1.5 (Knoblauch et al. 1996) | 1.4 m/s x a personal 0.86-1.14 for everyone, an 85-year-old as fast as a commuter | 1.4 kept for grown-ups (right); times the age's share: 60s 0.93, 70s 0.87, 80+ 0.69 (Bohannon), 6-9 y 0.9, 3-5 y 0.8 (Lythgo, Wilson & Galea, Gait & Posture 2009;30:502), 0-2 y 0.55 | `nd_sim/src/pedestrians.rs` `age_pace`, used in `world/pedestrians.rs` |
| Cycling speed | Urban 15-18 km/h (City of Copenhagen Bicycle Account: ~16 km/h) | 4.5 m/s (16.2 km/h) | already right | `world/mod.rs` `BIKE_MPS` |
| Stride (near walk) | Stride ~0.8-0.85 x height (two steps) | 1.45 x stature (0.81 x the modelled 1.795 m) | same rule, now on the real stature: 1.36 m for 1.654 m | `render/near_people.rs` |
| Personal space on the pavement | Body ellipse 0.6 x 0.45 m (Fruin 1971); free-walking spacing 0.75+ | 0.75 / crowd 0.5 m | already right | `pedestrians.rs` |
| Bench seat height | 0.43-0.48 m | seat top 0.475 | already right | `nd_procgen/src/props.rs` `bench` |
| Footbridge steps and rails | Riser max 0.18 (EN / IBC 1011.5.2: 7 in), guard 1.07 m min (IBC 1015.3) / 1.1 (EN 1991-1-1 practice) | riser 0.175, rail 1.1 | already right | `nd_procgen/src/footbridge.rs` |
| Doors (shops, homes, harbour, campus) | Leaf 0.82-0.92 x 2.03-2.10 m (BS EN / IBC 1010.1.1 clear 0.81 x 2.03) | 0.9-1.0 x 2.2 (with frame) | already right | `buildings/*.rs` `door` |

Items checked: 30. Fixed: 15 (grown-up height, children, the old, figure crown/scale, far shoulders,
far head, bench sitters, far bike, stand-ins, pick height, park figure, stadium seated, stadium
standing, swimmers, motorbike rider) plus walking pace by age in the sim. Already right: 14.

## Sim change: walking pace by age

Only `age_pace` touches the sim (the heights are drawing only). Saved walkers keep the pace they
were given; new ones get the age's share. No new saved fields. Big city copy (`big82.ron`, day 81
00:00 loaded, day 82 measured whole), `scale_day_probe`:

| | before | after |
| --- | --- | --- |
| population at the day's end | 17,946 | 17,973 |
| treasury over the day | +74,848 | +74,568 |
| car trips/day | 1,621 | 1,480 |
| walk / bike / bus / metro / taxi trips | 24,349 / 44,292 / 707 / 10,825 / 163 | 24,172 / 43,416 / 754 / 10,763 / 192 |
| walkers' pace (share of standard), 0-5 / 6-11 / 12-59 / 60-69 / 70-79 / 80+ | 1.00 / 1.00 / 1.00 / 0.98 / 1.00 / 1.00 | 0.67 / 0.94 / 1.00 / 0.92 / 0.87 / 0.69 |

The before run was repeated and gave identical numbers (deterministic). Car trips moved -9% in this
one day; one day of a chaotic city is not enough to tell a trend from the butterfly effect of slower
walkers (see Left).

## Proof

Shots in `Q:/BUILD_CACHE/Heifung_District/shots/sc-people/` (before = main 1c0ff798, after = this
branch; the same copy of each city stepped to 10:00 and saved by the before game
(`runs/sc-people/saves/big82_1000.ron`, `island33_1000.ron`), loaded paused in both, same cameras;
`shots.py` in the runs folder). Each view has `_before`, `_after` and a `_side` side-by-side:

- `big_street_mid`: a shopping street from 45 m: walkers beside parked cars, street trees, a lamp, a bus.
- `big_street_low`: eye level beside the cyclists and parked cars.
- `big_park_bench`: children on a bench (now sat on the seat, feet off the ground), walkers by trees.
- `big_lamp_car`: people under umbrellas by a car and a lamp post, a shop front.
- `island_beach`, `island_beach_low`: the beach crowd, sitters, riders and parked bikes.
- `island_door_lamp`: walkers on a pavement by a doorway and a lamp post.

The change reads as people a size smaller beside the same cars, doors and lamps (adults 8% shorter,
teenagers up to 12%), narrower far figures, children on benches. Seen from the usual 40-60 m views
people are small at real size; nothing was enlarged to make them read.

## For other lanes

- sc-vehicles: the low-floor bus's door sill is drawn at 0.55 m with its step at 0.42
  (`vehicle_near_heavy.rs` doors); real low-floor buses have a 0.32-0.36 m entrance floor
  (UNECE R107 class I practice), so a person boarding steps up ~0.2 m too much.
- sc-vehicles: parked rack bikes (`props::bicycle_local`): wheelbase 1.05, saddle 0.95, bars 0.99:
  right; they now match the riders' bikes.
- sc-buildings: the shanty doorway (`patchwork.rs` `doorway`) is 0.8 x 1.9 m: below a standard
  2.03 m door; plausible for an informal shack, but an average grown-up (1.65) clears it and a tall
  one ducks. Leave unless you want shacks at code.
- sc-street: walkers stand at y 0.16 on pavements (`citizens.rs`), which assumes a 0.16 m kerb
  (`depth::KERB_H`); 0.10-0.15 m is the common kerb face (UK DMRB / NACTO 6 in). Check the kerb
  in your lane: the figures follow it.

## Left

- [ ] The game has no sex: heights are drawn from the pooled distribution (bimodal in reality).
  A per-sex split (men 1.713, women 1.595 mean) needs a looks attribute and a design call.
- [ ] A cyclist's bike scales with the rider (one mesh): an average grown-up's wheel is 0.64 m
  (real 0.66-0.70), the shortest 0.56. Children's bikes come out right (0.47 m at 8, a 20" wheel).
  Fixing it needs the bike drawn apart from the rider.
- [ ] Run `scale_day_probe` over a few days on both city copies to see if the car-trip change
  (-9% on one day) is real or day-to-day noise.
- [ ] The far figure is a box figure: hip breadth (0.36 m real) is drawn as the 0.32 m leg span.
