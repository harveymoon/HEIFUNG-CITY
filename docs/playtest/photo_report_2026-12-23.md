# Photographer's tour, round 44 (2026-12-23)

Five places, on foot and from the air, from dawn to night, in sun, rain and storm. The build is the game as it is played now (round 43 merged). Each city ran for some game hours before the pictures.

Build: `heifung_city_release.exe` in `Q:/BUILD_CACHE/Heifung_District/runs/r44-photo` (own ND_HOME, port 7030), on copies of the cities. Harvey's game and saves were not touched. No crash and no lost device in any session.

Tour: hk_d40, dc2_d68, island_d108, big82 and one new map (generate_city coastal_river on coast, seed 11, relief 1, temperate). "Light at" means that only the light was set to that hour; the crowds and traffic are those of the city's own clock. So a full beach in a night picture is not a finding.

Pictures: `Q:/BUILD_CACHE/Heifung_District/shots/r44-photo/<name>.png`, beautiful views at full size in `beautiful/`, outtakes in `scout/`. Tour PDF: `heifung_photo_tour_2026-12-23.pdf` in the same folder.

## Findings (worst first)

| # | How bad | Where | What | Picture | New or known |
|---|---|---|---|---|---|
| 1 | bug | island_d108, footbridge over the beach road, near (-162,903); walk, looking along the road (yaw 1.57); day 109, 13:24 | **People hang through the footbridge deck.** From the sidewalk you see the hips and legs of 8 walkers sticking out under the concrete deck. They are drawn about a meter too low. The footbridge by the stairs near (-420,868) does the same, and there people on the steps are sunk to the chest. | f01_legs_through_footbridge | new |
| 2 | bug | big82, road bend at (176,786); orbit, 28 m, pitch 0.35, yaw 3.6; day 82, 09:00 | **A lawn lies over the road.** A patch of grass with a street tree, bike racks and people covers the carriageway. A parked truck stands on it, the lane lines and a white strip hang in the air, and the asphalt has torn edges. The road surface is at 7.0 m and the ground beside it at 4.7 to 5.6 m, so the junction and the ground do not agree on the height. | f02_lawn_over_the_road | new |
| 3 | looks wrong | island_d108, wall corner by the beach, (-240,911); walk (yaw 0.5); day 109, 11:00 | **Crowds stand inside each other.** People and cyclists overlap at one corner until arms, wheels and heads mix. On hk_d40 at (762,-568), 08:16, 205 people stood within 25 m of one corner by the metro. For the people round: a little room between bodies, and more than one waiting spot. | f03_crowd_inside_each_other | new |
| 4 | looks wrong | dc2_d68, park at (-117,584); orbit, 12 m, pitch 0.12, yaw 1.0; light at 10:00 (day 69) | **People close up: neon clothes, blocky faces.** Plain clothes in full-strength pink, cyan and green, two bars for eyes, a slit for a mouth, hair like a cap, gaps at the shoulders. At night the clothes stay as bright as by day. Softer cloth colors would help the most, also from far away, where a crowd reads as confetti. | f04_people_close_up | for the people round |
| 5 | looks wrong | big82, over (200,650) to the west; orbit, 500 m, pitch 0.15, yaw 2.3; light at 17:30 | **Low sun: the far city turns into flat gray cutouts.** Far buildings stand as flat gray, jagged shapes in the orange glow, as if torn out of paper. It is gone at 17:48. On island_d108 at 07:12 the towers are split at one height into a pale lower half and a dark upper half; that sharp line is a new detail. | f05_haze_flattens_far_city | known: todo [r43-land], the fog's sun glow is cut in shade |
| 6 | looks wrong | dc2_d68, river at (-237,172); orbit, 500 m, pitch 0.18, yaw -1.2; light at 20:00 | **Evenly spaced light stripes on dark water.** Cyan and purple columns run down the whole river at regular steps and belong to no lamp. Also on hk_d40 and at dusk on island_d108, where faint ones show at 18:06. Round 18 fixed it for the view from above; at flat angles it is still there. | f06_stripes_on_night_water | partly known: round 18 [r18-water] fixed the steep view |
| 7 | looks wrong | big82, sidewalk at (-108,670); walk (yaw 4.5); day 82, 09:00 | **Conifers near the eye are smooth black cones.** Street conifers look like stacked black funnels with a few twigs. The leafy trees show the same solid core within about 45 m. On a walk this is the first thing the eye catches, on every street of big82. | f07_black_cone_trees | known: todo [r43-land] plant pass and [r36-trees fix 5] |
| 8 | looks wrong | new map, river near (580,0); orbit, 160 m, pitch 0.2, yaw 2.0; storm, light at 14:00 | **Rain is thin white poles.** From the orbit camera the rain is a few long white sticks standing in the picture, not a veil. Far trees also turn paler than the hill they stand on. Same on hk_d40 and island_d108. On big82 the falling flakes are white specks. | f08_rain_as_poles | known: round 25 photo report, no. 7; still there |
| 9 | looks wrong | island_d108, beach at (-240,900); orbit, 60 m, pitch 0.3, yaw 1.0; day 109, 14:54, storm | **Nobody leaves the beach in a storm.** After an hour and a half of storm 210 people are still on their towels (369 before it). Bicycles stand all over the sand, a few people stand on sunbeds, most wear street clothes. | f09_beach_in_a_storm | storm: new; bikes on the sand: known, todo [r31-island] |
| 10 | looks wrong | island_d108, open water, (-1218,934); follow camera behind a runabout; day 109, 13:24 | **Boats sail with nobody aboard.** The runabout, the fishing boat and the sailboat have no one at the wheel; only the jet ski has a rider. The hulls are simple boxes, the wake is two blurry stripes. Moored sailboats keep their sails up. Few boats are out: 4 of 143 here at 13:24, 1 of 103 on dc2_d68 at 10:15. | f10_boats_without_crew | new; for the boat round |
| 11 | looks wrong | hk_d40, junction at (75,-432); orbit, 16 m, pitch 0.3, yaw 3.0; day 40, 08:16 | **Cars: gray windows, no driver, flat paint.** Windows are solid gray, so no driver can be seen. The paint has no shine in the shade. An odd orange patch sits at some wheel arches. Bicycles stand wedged between the waiting cars. | f11_cars_close_up | new; for the car round |
| 12 | bug, small | hk_d40, street at (611,-597); orbit, 22 m, pitch 0.35, yaw 1.6; day 40, 08:16 | **Red "!" marks stay in photo mode.** About 10 riders and cars on one street carry a small red mark (a bar, and a ring with a cross). Photo mode hides the interface but not these. I did not find what draws them. | f12_red_marks_in_photo_mode | new |
| 13 | looks wrong | hk_d40, towers at (-38,-341); orbit, 55 m, pitch 0.4, yaw 2.0; day 40, 08:16 | **The same brick patch over and over.** The spot where brick shows through the plaster repeats in rows over whole blank walls. On big82 the pale version reads as camouflage paint. A larger second pattern, or turning the texture from wall to wall, would hide it. | f13_same_wall_patch_again | new |
| 14 | looks wrong | new map, whole map from (0,0); orbit, 2400 m, pitch 0.3, yaw 3.3; light at 09:00 | **New map: a tent of haze over the canyon.** A bright wedge of haze stands over the straight river canyon like a beam of light. The cliffs look like round quarries. From the 227 m peak at (1560,1040) the far table mountains hang above a flat band of haze with no feet. | f14_new_map_haze_and_far_land | haze over the canyon: new; far land: known, todo [r43-land] |
| 15 | polish | island_d108, shore at (920,600); orbit, 70 m, pitch 0.25, yaw 2.0; day 109, 11:00 | **Beach: pale slabs and a straight edge in the water.** Where a sea wall meets the drawn sand, see-through pale slabs lie in the shallow water and the edge is ruler-straight. The natural shore right next to it is lovely, which makes it stand out. At the marina (299,1773) a pointed sand pyramid stands under water at the end of the dock. | f15_beach_cut_strip | known: todo [r43-surf]; the pyramid is new |

Smaller things seen on the way:

- Asphalt in the shade and streets at night are close to black (big82 walk at (466,643), light at 21:30). Known: [r43-light], [r43-color].
- The low sun on the far water of hk_d40 is one solid white bar with hard sides (view of (0,100), 17:36 to 17:45). New.
- A flat, bright green six-pointed star showed near the camera in the island dusk view. I do not know its source; it may be a lamp's glow. I cut it off the bottom edge of the gallery picture. New.
- Lit office windows on hk_d40 at night are nearly all the same flat white. New.
- Mown lawns show wavy stripes from above (big82). New.

## What round 43 did well

- **Surf and shallows.** Turquoise over pale sand, broken surf lines, dark patches on the sea floor. The best thing in this build (island_surf, island_coast_palms).
- **Light at dawn and dusk.** Peach to violet skies, long soft shadows, water that takes the sky's color (island_dusk, big82_river_dusk, dc2_sunset).
- **Mountains.** Behind hk_d40 they have real ridges and gullies and a haze that gives them distance (hk_mountains_morning).
- **Building colors and netting.** Brick, plaster and dark glass sit well together, and the netted scaffolds read at once as building sites (f13, hk_mountains_morning).
- **River water on the new map.** The sun glitter in the afternoon is very good (newmap_river).

## The tour

### Victoria Harbour (hk_d40)

Pictures: beautiful/hk_mountains_morning.png, beautiful/hk_harbor_sunset.png

I came in the morning, with the mountains still in haze behind the cranes. The towers stand in their netting and the highway runs in through open grass. Down in the streets it is loud: 205 people at one metro corner, bikes between the cars, container homes with laundry. In the evening the sun sets over the harbor and the far hills turn pink.

### DC2 (dc2_d68)

Pictures: beautiful/dc2_bay_morning.png, beautiful/dc2_sunset.png

A city on a point between two rivers, best seen from the bay at eight in the morning, when two fishing boats work in front of the skyline. The parks are full: swings, a fountain, benches, people sitting with their bikes. At sunset the whole grid of warehouses and brick blocks turns gold.

### Blas Islands (island_d108)

Pictures: beautiful/island_surf.png, beautiful/island_noon.png

This is where round 43 shows most. The sea goes from deep blue to turquoise to sand, the surf breaks in the right places, and the beach is packed. Then I walked up to the road, looked at the footbridge, and saw eight pairs of legs hanging out of it. Dusk made up for that.

### The pit (big82)

Pictures: beautiful/big82_capsules.png, beautiful/big82_river_dusk.png

The ring roads, the terraced government hill and the capsule district make this the oddest and most recognizable city. The capsules look like candy in the morning light. On foot it is the roughest of the four: black cone trees, a lawn across a road, very dark streets at night.

### New map with mountains

Pictures: beautiful/newmap_river.png, beautiful/newmap_forest_dusk.png

A fresh coastal river map (seed 11, full relief). The river between forested banks is beautiful in the afternoon, and the sun over the forest at dusk too. From high up it is weaker: the canyon is too straight, and the far mountains float.

## Gallery (beautiful/)

- island_dusk.png: Blas Islands, 18:06
- island_surf.png: Blas Islands, 15:30
- dc2_bay_morning.png: DC2, 08:00
- big82_river_dusk.png: The pit, 18:12
- island_coast_palms.png: Blas Islands, 11:00
- hk_harbor_sunset.png: Victoria Harbour, 17:45
- big82_capsules.png: The pit, 10:00
- dc2_sunset.png: DC2, 17:42
- island_marina.png: Blas Islands, 16:18
- hk_mountains_morning.png: Victoria Harbour, 08:00
- island_noon.png: Blas Islands, 12:00
- dc2_night_bridge.png: DC2, 19:00
- newmap_river.png: New map, 16:00
- newmap_forest_dusk.png: New map, 17:42

The 4 best: island_dusk, island_surf, dc2_bay_morning, big82_river_dusk.
