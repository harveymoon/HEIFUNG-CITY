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
| Children by age | WHO Child Growth Standards (0-5 y) and WHO Growth Reference 2007 (5-19 y), sex-averaged medians at mid-year: 0.5 y 66.7 cm, 5.5 y 112.7, 10.5 y 141.1, 15.5 y 166.5 (as a share of the age-19 median 169.85, times the person's own grown-up height) | a straight power curve from 0.42 of grown-up times the old mesh: age 0 0.79 m, 5 y 1.18, 10 y 1.48; teenagers (adult mesh, 1.795 m at scale 1) 12 y 1.53, 14 y 1.64, 15 y 1.69, 17 y 1.80 (as tall as the grown-ups) | as drawn, the mean crown: age 0 0.65, 5 y 1.10, 10 y 1.37, 12 y 1.49, 14 y 1.59, 15 y 1.62, 17 y 1.65 (the review copy drew 12-17 3.7% short, 17 y 1.59: fixed, see below) | `looks.rs` `GROWTH`, `height_m`, `CHILD_FIGURE_AGE`, `figure_crown_m` |
| The old | Baltimore Longitudinal Study of Aging (Sorkin, Muller, Andres, Am J Epidemiol 1999;150:969): 30-70 y men lose ~3 cm, women ~5; by 80 ~5 and ~8 | flat, then a 3% step at 75 | gradual from 30: -1% at 60, -2.4% at 70, -3.9% at 80, -5.4% at 90 | `looks.rs` `SHRINK`, `shrink` |
| Figure crown (mesh) | stature is crown height (Bodyspace) | scale 1 = 1.795 m to the top of the hair, the scale taken as "1 = average" | scale = height_m / the crown of the mesh actually drawn: 1.827 (child mesh, under 12: `CHILD_FIGURE_AGE`, the one rule `person_key` and `stature` share) or 1.76 (adult mesh, 12 on); tests `the_crown_is_where_the_looks_scale_it_from` (mesh and constants in step) and `the_drawn_crown_is_the_citizens_height` (drawn crown = height_m at 5, 11, 12, 15, 17, 18, 40, 80, far within 3 mm and near within 12 mm) | `people.rs` `HEAD_H`, `NECK_H`, `SHOULDER_Y`; `looks.rs` `FIGURE_CROWN_M` |
| Far figure shoulder width | Bideltoid breadth 465 mm men / 395 women, chest breadth 305 / 280 (Pheasant & Haslegrave, *Bodyspace* 3rd ed. 2006, British adults) | 0.65 m over the arms at scale 1 (0.61 m on an average grown-up), torso 0.44 | torso 0.32, 0.52 m over the arms (0.49 m on an average grown-up; slim 0.45, broad 0.54), as the near figure (0.49) | `people.rs` `person_mesh` `tw` |
| Far figure head | Head height 232 / 217 mm, breadth 155 / 145, length 195 / 180 (Bodyspace) | 0.27 x 0.22 x 0.24 m box, no neck | 0.24 x 0.17 x 0.21 plus a neck | `people.rs` `head` |
| Near figure | as above | crown 1.765, 0.49 m over the arms at scale 1 | unchanged (it was right); now drawn at the real heights | `people_near.rs` |
| Bench sitter | Public bench seat 0.43-0.48 m (ADA 2010 903.4 / EN 581-2 seating) ; benches drawn with the seat top at 0.475 | figure modelled on a 0.46 seat but scaled whole by stature: a child's seat 0.2-0.3 m, half into the slats | lifted by `BENCH_SEAT x (1 - stature)`: every sitter's seat on the bench, a child's feet off the ground | `nd_app/src/render/citizens.rs` (`bench_lift`) |
| Cyclist's bike (far and near) | Grown-ups' wheels 0.66-0.70 m (ISO 5775 bead seat 622 / 584 / 559 mm plus the tyre); city bike wheelbase 1.05-1.15 m. Children by height (Halfords / Tredz size charts: 112-125 cm 16", 125-136 cm 20", 136-145 cm 24"): 16" 0.41 m, 20" 0.51, 24" 0.61 | scaled whole with the rider: average grown-up's wheel 0.64 m, shortest 0.56, wheelbase 1.0 | the rider is scaled, the bike is not: every grown-up's wheel 0.68 m (tested 0.66-0.70 far and near over 300 seeds x 18-85 y), wheelbase 1.06; children 0.41 / 0.51 / 0.61 by height. Saddle, bars and cranks stay where the rider reaches them (a bike fitted to its rider) | `people.rs` `bike_wheel_m`, `bike_fit`, `bike_scale`, `PersonKey::bike`; `people_near.rs` `bike`; test `a_riders_wheels_are_real_whatever_their_height` |
| Plain stand-in figures | as the figures | 0.50 m wide, 0.25 m cube head; bike stand-in crown 1.95 | 0.46 wide, 0.17 x 0.24 head; bike crown 1.83 | `render/materials.rs` |
| Picking a person | the figure's height | 1.75 m | 1.65 m (mean grown-up) | `nd_app/src/tools/pick.rs` `FIGURE_HEIGHT` |
| Person card portrait | the person's height | `stature / 1.1` (stature then 1 = average grown-up); after the scale change every portrait 6% smaller | `height_m / 1.654 / 1.1`: the average grown-up as before, a 6-year-old 0.63 of the box, the tallest at the top | `nd_app/src/ui/person.rs` `look_line` |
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
| Walking speed | Grown-ups 1.38 m/s comfortable (Bohannon & Williams Andrews, Physiotherapy 2011;97:182-189: 20-59 y); street crossing 1.2-1.5 (Knoblauch et al. 1996) | 1.4 m/s x a personal 0.86-1.14 for everyone, an 85-year-old as fast as a commuter | 1.4 kept for grown-ups (right); times the age's share: 60s 0.93, 70s 0.87, 80+ 0.69 (Bohannon), 6-9 y 0.9 (Lythgo, Wilson & Galea, Gait & Posture 2009;30:502), 2-5 y 0.8 = 1.12 m/s (preschool free pace 0.9-1.3 m/s: Dusing & Thorpe, Gait & Posture 2007;25:135, 0.82-1.34 by age group 1-10; Spanish preschool reference, Children 2022;9:1150, 1.20-1.28 at 3-5), under 2: 1.0, carried or pushed at the carer's pace (walking alone only from 8-18 months: WHO Motor Development Study, Acta Paediatr 2006 Suppl 450:86). The review copy had 0-2 y at 0.55 (0.77 m/s) with no source | `nd_sim/src/pedestrians.rs` `age_pace`, used in `world/pedestrians.rs` |
| Cycling speed | Urban 15-18 km/h (City of Copenhagen Bicycle Account: ~16 km/h) | 4.5 m/s (16.2 km/h) | already right | `world/mod.rs` `BIKE_MPS` |
| Stride (near walk) | Stride ~0.8-0.85 x height (two steps) | 1.45 x stature (0.81 x the modelled 1.795 m) | same rule, now on the real stature: 1.36 m for 1.654 m | `render/near_people.rs` |
| Personal space on the pavement | Body ellipse 0.6 x 0.45 m (Fruin 1971); free-walking spacing 0.75+ | 0.75 / crowd 0.5 m | already right | `pedestrians.rs` |
| Bench seat height | 0.43-0.48 m | seat top 0.475 | already right | `nd_procgen/src/props.rs` `bench` |
| Footbridge steps and rails | Riser max 0.18 (EN / IBC 1011.5.2: 7 in), guard 1.07 m min (IBC 1015.3) / 1.1 (EN 1991-1-1 practice) | riser 0.175, rail 1.1 | already right | `nd_procgen/src/footbridge.rs` |
| Doors (shops, homes, harbour, campus) | Leaf 0.82-0.92 x 2.03-2.10 m (BS EN / IBC 1010.1.1 clear 0.81 x 2.03) | 0.9-1.0 x 2.2 (with frame) | already right | `buildings/*.rs` `door` |

Items checked: 31. Fixed: 16 (grown-up height, children, the old, figure crown/scale, far shoulders,
far head, bench sitters, far bike, stand-ins, pick height, park figure, stadium seated, stadium
standing, swimmers, motorbike rider, portrait) plus walking pace by age in the sim. Already right: 14.

## Sim change: walking pace by age

Only `age_pace` touches the sim (the heights and the bikes are drawing only). Saved walkers keep
the pace they were given; new ones get the age's share. No new saved fields.

How it was measured (fix-up, 2026-11-30): `scale_day_probe <save> 3 <csv>` loads the save, runs
to the next midnight, then three whole days, counting every trip start by mode and age band and
writing each citizen's trips. Three builds of it: **before** (`age_pace` = 1 for all), **after**
(this branch) and a **placebo** (before, with the personal pace drawn from another hash salt:
the same spread of paces given to different people, so it measures how far this chaotic city
drifts from any small change that is not about age). Runs and CSVs:
`Q:/BUILD_CACHE/Heifung_District/runs/sc-people/pace_*`, compared by `compare_pace.py` there.

Trips over three whole days:

| | big82 before | after | placebo | island33 before | after | placebo |
| --- | --- | --- | --- | --- | --- | --- |
| car | 4,729 | 4,407 (-6.8%) | 5,065 (+7.1%) | 3,052 | 2,901 (-4.9%) | 3,330 (+9.1%) |
| bike | 140,044 | 139,888 (-0.1%) | 141,066 (+0.7%) | 117,593 | 116,595 (-0.8%) | 117,540 (0.0%) |
| walk | 70,864 | 69,503 (-1.9%) | 70,957 (+0.1%) | 53,282 | 52,192 (-2.0%) | 52,131 (-2.2%) |
| metro / ferry | 31,692 | 31,443 | 30,813 | 3,697 | 3,913 | 3,122 |
| population, last day | 18,773 | 18,807 | 18,755 | 12,594 | 12,557 | 12,654 |

All trips by the people whose pace changed (same citizens in both runs), before -> after
(placebo change in brackets):

| age band | big82 | island33 |
| --- | --- | --- |
| 2-5 (0.8) | 18,459 -> 17,005, -7.9% (-0.5%) | 16,144 -> 15,539, -3.7% (+0.6%) |
| 6-9 (0.9) | 15,206 -> 14,866, -2.2% (-3.1%) | 14,771 -> 14,347, -2.9% (-2.8%) |
| 60-69 (0.93) | 4,932 -> 4,747, -3.8% (-5.0%) | 2,423 -> 2,313, -4.5% (-4.9%) |
| 70-79 (0.87) | 15,884 -> 15,523, -2.3% (-2.7%) | 8,337 -> 8,161, -2.1% (-2.5%) |
| 80+ (0.69) | 12,453 -> 11,480, -7.8% (-1.7%) | 6,356 -> 6,020, -5.3% (-1.8%) |
| 10-59 (unchanged) | 167,064 -> 167,998, +0.6% (+0.8%) | 120,314 -> 120,053, -0.2% (-1.7%) |

What it says:
- **The car-trip change is noise, not slower walkers.** 92-94% of car trips are made by 10-59
  year-olds, whose pace did not change, and the placebo moves car trips as much the other way
  (+7% / +9%). Per citizen, 3,440 people (big82) changed their number of car trips under the
  pace change and 3,615 under the placebo. A deterministic city still diverges from any small
  change in timing (who reaches a junction, a free parking space or a shop first), so one day's
  -9% (the review copy) was one sample of that drift. No mode switched because of age.
- **The bike figure is the same:** -0.1% / -0.8% against the placebo's +0.7% / 0.0%.
- **What is real:** the 80+ make 5-8% fewer trips a day (the placebo: under 2%) and the 2-5s
  4-8% fewer (placebo about 0): walking a third (80+) or a fifth (2-5) slower, their outings take
  longer and fewer fit in a day. That is the change working as meant, and it matches reality:
  people over 65 make fewer trips than people in middle age (US 2009 National Household Travel
  Survey, Santos et al., FHWA-PL-11-022: about 4.2-4.3 trips a day at 36-65, 2.9-3.5 over 65). The 6-79 bands
  move no more than the placebo does (their slowdown is 7-13%).
- Kept: real behaviour, deterministic, no save change.
- Seen on the way: under-2s make their own trips in the sim (big82, three days: 4,000 walks,
  4,200 bike trips, 680 metro rides), alone. Filed under Left.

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

Fix-up (after review): `_fix` is this branch after the fixes (teen heights, real bikes), with
`_fix_side` against `_after` (the review copy), same views. `cyclists_crop_review_vs_fix.png`
crops the cyclists in `big_street_low`: the review copy's bikes (0.64 m wheels under an average
rider) against the real 0.68 m wheels and 1.06 m wheelbase.

The change reads as people a size smaller beside the same cars, doors and lamps (adults 8% shorter,
teenagers 2-8%: 12 y 1.53 -> 1.49, 17 y 1.80 -> 1.65), narrower far figures, children on benches. Seen from the usual 40-60 m views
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
- sc-street: (withdrawn after the cross-lane check) walkers stand at y 0.16, the pavement top;
  the kerb face is `KERB_H - ASPHALT_Y` = 0.11 m, within the real 0.10-0.15 m. Nothing to do.

## Left

- [ ] The game has no sex: heights are drawn from the pooled distribution (bimodal in reality).
  A per-sex split (men 1.713, women 1.595 mean) needs a looks attribute and a design call.
- [ ] Under-2s travel on their own in the sim (walk, bike, metro; about 8,900 trips in three days
  on big82). In reality they are carried or pushed by a carer: they should travel with a
  household grown-up (and be drawn carried or in a pushchair). A sim design change; their pace is
  already the carer's.
- [ ] The plain stand-in bike (`render/materials.rs`, used only while a figure's mesh is not
  built yet or with `ND_PLAIN_PEOPLE=1`) still scales with the rider.
- [ ] The far figure is a box figure: hip breadth (0.36 m real) is drawn as the 0.32 m leg span.
- [ ] `SHRINK`: the 50-year point (0.6%) and the 90-year extrapolation are interpolations, not
  BLSA values (only 70 and 80 are from Sorkin 1999).
