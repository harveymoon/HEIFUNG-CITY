# District stories review (2026-11-30)

Asked by Harvey, 2026-11-30: "need to understand and differentiate the different stories/architectures a bit more. do we have a lot of overlaps or is each one distinct?"

This is part 1 of the todo item "District stories: make each one distinct, a Random story button, and a web page section per story". It is a review only. No game code was changed. The PDF of this file, with the pictures, is `Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/district_stories_review.pdf`.

How it was made. One agent read the code (branch r25-stories, same as main on 2026-11-30). One agent built a test city, "Stories Twelve", with twelve equal districts on flat ground, one per story, with the same zoning in each, ran it to day 31 and photographed every district the same way. It also photographed the 13 story districts in copies of Harvey's two cities (big82 and blas47). This file puts the two studies together. Code scores are the code agent's. Look scores are my reading of the photographer's notes and of the comparison sheets, which I opened. Where the two studies disagree it says so.

Code line numbers are for the worktree `C:\CODE\Neon_District\.claude\worktrees\r25-stories`.

Checked on 2026-12-01 by a second agent, who read every page of the PDF, opened the comparison sheets and checked about forty of the facts below against the code. What that pass changed is listed at the end of section 7.

## 1. The answer

**Seven stories are clearly their own. Three blur into each other or into the plain city. Two are mostly a label.**

- **Clearly distinct (you can name them from one picture):** Capsule (white domes), Foundry Row (red brick), Old Town Charter (stone gables), Quiet Acres (garden suburb), Riverbank Shantytown (tin shacks on sand), The Promenade (pastel fronts, at street level), Neo Tokyo Heights (dark glass by day, cyan light at night).
- **Only a label, or nearly:** Afterglow Mile and The Walled Quarter. Neither has a look of its own. Afterglow Mile sets no homes at all, so four fifths of it is plain city housing; the game's own count is 19% of buildings in its look (every other story is 83% to 95%). The Walled Quarter does count 87% in its look, but that look is two older shared ones: every one of its building styles also grows in districts with no story. Afterglow Mile's one "own" tower (the neon tower) grows in the plain city too, so neither story has a single building that is only its own.
- **Blurred:** Lantern Lanes (reads like the Walled Quarter from above; its lanterns hardly show), Founders' Campus (more than half is pale "student flats" slabs that read as plain grey city) and Eco Village (green roofs from above, but plain tan blocks at street level and at night).
- **Pairs that blur most:** Walled Quarter and Lantern Lanes (the same two policy dials, the same trades, the same grime); Walled Quarter and Afterglow Mile (seven shared building styles); Afterglow Mile and Neo Tokyo Heights (the same street colours and sign colours, alike at night); Walled Quarter and Shantytown (both pile up container "Stacks").
- **Alike in the rules but not to the eye:** Capsule and Founders' Campus do the same job in the simulation (offices first, the same four trades, rate relief). They look nothing alike.
- **What flattens all twelve:** every story has the same streets (same wide marked roads, lamps, trees, bike racks). Purpose-built venues (theatre, bowling alley) and city services ignore the district and stand as plain boxes in each one. At night only four stories have a light of their own (Capsule, Neo Tokyo Heights, Afterglow Mile, Foundry Row). Inside a story two styles usually make up 60 to 80% of the buildings.
- **Why they feel alike in play:** Harvey's two cities use only 8 of the 12 stories, and the three most used are Afterglow Mile (3 districts), Neo Tokyo Heights (3) and the Walled Quarter (2): the two weakest plus the one that copies Afterglow's street. Old Town Charter, Quiet Acres, Foundry Row and Lantern Lanes are on neither map. Three of those four are among the strongest.
- **Today the player always picks the story.** The game never picks one, nothing says which stories are already on the map, and there is no Random button.

First fixes, in order: give Afterglow Mile and the Walled Quarter looks of their own; add the Random story button and the "already on the map" marks (small); then street kits per story, which is the biggest single lift for all twelve.

## 2. The overlap matrix

Scores run from 0 (nothing shared) to 5 (hard to tell apart). One number means the code and the pictures agree. Two numbers mean **code / look**: the first is from the code (shared building styles, colour tints, policies, favoured trades, sim rules, shared drawing code), the second is from the pictures of the test city.

| | Cap | Eco | Wal | Aft | Fou | Old | Qui | Pro | Fdy | Lan | Sha | Neo |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Capsule** | - | 1 / 0 | 1 / 0 | 1 / 0 | 3 / 0 | 0 | 0 | 1 / 0 | 0 | 0 | 0 | 2 / 0 |
| **Eco Village** | 1 / 0 | - | 0 | 0 / 2 | 2 | 1 | 3 / 1 | 2 / 1 | 2 / 1 | 1 | 2 / 0 | 1 |
| **Walled Quarter** | 1 / 0 | 0 | - | 4 / 3 | 0 | 1 | 0 | 1 | 1 | 4 / 3 | 3 / 2 | 2 / 1 |
| **Afterglow Mile** | 1 / 0 | 0 / 2 | 4 / 3 | - | 1 / 3 | 1 | 1 | 2 / 0 | 1 | 3 / 1 | 1 | 4 / 3 |
| **Founders' Campus** | 3 / 0 | 2 | 0 | 1 / 3 | - | 0 | 1 | 1 | 1 | 1 | 1 | 3 / 2 |
| **Old Town Charter** | 0 | 1 | 1 | 1 | 0 | - | 2 | 3 / 2 | 3 / 1 | 2 / 1 | 1 | 1 |
| **Quiet Acres** | 0 | 3 / 1 | 0 | 1 | 1 | 2 | - | 2 | 2 | 1 | 0 | 0 |
| **Promenade** | 1 / 0 | 2 / 1 | 1 | 2 / 0 | 1 | 3 / 2 | 2 | - | 1 | 2 / 1 | 2 / 0 | 2 / 0 |
| **Foundry Row** | 0 | 2 / 1 | 1 | 1 | 1 | 3 / 1 | 2 | 1 | - | 2 / 1 | 2 / 1 | 0 |
| **Lantern Lanes** | 0 | 1 | 4 / 3 | 3 / 1 | 1 | 2 / 1 | 1 | 2 / 1 | 2 / 1 | - | 3 / 1 | 2 / 1 |
| **Shantytown** | 0 | 2 / 0 | 3 / 2 | 1 | 1 | 1 | 0 | 2 / 0 | 2 / 1 | 3 / 1 | - | 0 |
| **Neo Tokyo Heights** | 2 / 0 | 1 | 2 / 1 | 4 / 3 | 3 / 2 | 1 | 0 | 2 / 0 | 0 | 2 / 1 | 0 | - |

How close each story is to the plain city with no story (look only, from the pictures): Afterglow Mile 4, Founders' Campus 3, Eco Village 3 (at street level), Walled Quarter 3, Lantern Lanes 2, the other seven 0 or 1.

Where code and pictures differ, and why:

- **Capsule and Founders' Campus: code 3, look 0.** The same job in the sim, opposite shapes. Capsule looks like nothing else at all.
- **Eco Village and Quiet Acres: code 3, look 1.** The code calls both low and green. In the test Eco Village grew as mid-rise tan blocks, not houses in gardens.
- **Afterglow Mile and Founders' Campus: code 1, look 3.** Nothing shared in code, but by day both are fields of grey slabs.
- **Afterglow Mile and Lantern Lanes: code 3, look 1.** The same nightlife rules; the buildings differ.
- **Eco Village and Afterglow Mile: code 0, look 2.** Eco's vine-covered tower could pass for the plain city's garden tower, which grows in Afterglow.
- **Old Town with The Promenade (3 / 2) and with Foundry Row (3 / 1).** Shared levy and brick tint in code. In pictures they only blur from high above (low red roofs).
- **Shantytown with the Walled Quarter (3 / 2) and with Lantern Lanes (3 / 1).** The same rules and the same kinds of stall in code. In the pictures the Shantytown is low tin on sand and is not mistaken for either; only the container Stacks tie it to the Walled Quarter. (The first draft gave both pairs a look score of 3. The second pass lowered them, because 3 did not fit "clearly distinct".)
- **Walled Quarter with Afterglow (4 / 3) and Lantern Lanes (4 / 3), Afterglow with Neo Tokyo (4 / 3).** Still the closest pairs, but height and daytime colour do set them a little apart.

Reasons for the pairs that score 3 or more in code:

- Walled Quarter / Afterglow Mile (4): seven building styles are on both menus (night market, shophouses, shack bar, club, casino, pencil tower, megastructure). Both have the late licence and draw visitors. Only the tint differs.
- Walled Quarter / Lantern Lanes (4): the two policy dials are identical (late licence, business rate -2%). Same food trades, same red and amber signs, same Hong Kong detail kit. They differ in height.
- Afterglow Mile / Neo Tokyo Heights (4): Neo Tokyo's street tint is a near copy of the Neon strip's (near-black walls and trim a shade apart, four of five sign colours the very same). Same gadget-shop and bakery weights, same mall bias, both late licence.
- Capsule / Founders' Campus (3): see above.
- Eco Village / Quiet Acres (3): few signs, grocer and baker, timber bill, green ambience. No policy or sim rule sets them far apart.
- Walled Quarter / Shantytown (3): the same cheap-homes rule and the same floors-over-the-cap rule. Both very grimy. Both can get container "box homes".
- Afterglow Mile / Lantern Lanes (3): the two nightlife stories: late licence, karaoke, noodle bars.
- Founders' Campus / Neo Tokyo Heights (3): Neo Tokyo's towers are drawn with the campus's curtain wall, atrium and roof plant code. Same dark smeared glass.
- Old Town Charter / The Promenade (3): the same 5% bed levy, both visitor districts with gabled rows, fine dining and bars.
- Old Town Charter / Foundry Row (3): near-identical brick tint, amber windows, pub against inn.
- Lantern Lanes / Shantytown (3): stalls under tarps, strung lights, workshops, street food.

Two clusters stand out. A "night street" cluster: Walled Quarter, Afterglow Mile, Lantern Lanes, Neo Tokyo Heights (all four have the late licence). A "low and warm" cluster: Old Town, Promenade, Foundry Row, Quiet Acres, Eco Village (pitched roofs, warm windows, few signs).

A test already makes sure no two stories set the same building dials (`stories.rs:496`). Nothing checks policies or palettes.

### Three places where the two studies disagree on facts

- **"The Stacks" in the Shantytown.** The code study lists only shacks, stilt houses and self-built stacks as Shantytown homes. The pictures show 15 container "Stacks" there, 49 in the Walled Quarter and 9 in Afterglow Mile. I checked: this is the box-homes rule (`crates/nd_sim/src/world/containers.rs:940`), which turns a share of cheap homes into the Stacks in districts with the Kowloon look, the Patchwork look or no look. The second pass found two more sources: the Stacks are also on the Walled Quarter's own homes menu (about a third of its cheap homes), and they are the commonest cheap home in the plain city, which is where Afterglow Mile's homes come from (`crates/nd_procgen/src/buildings/rules.rs:230`). So it is by design, but it is the main thing that makes these three look alike.
- **Venues in the district's dress.** The code study says most looks also dress "nights out". The photographer saw theatres, bowling alleys, arcades and bars as plain boxes in every district. The cause: every place to eat or go out has one fixed style of its own (`crates/nd_procgen/src/buildings/choose.rs:207-223`: theatre, bowling alley, bar, arcade, fine dining, cinema and the rest), and that style wins over the district look (`choose.rs:260-267`). So a story's own pub, inn or tea house only appears where the business is not one of those kinds.
- **Neo Tokyo's height.** The code allows forty floors on dear land. In the test the towers stayed 7 to 13 floors (a young city at day 31 with modest land values). In Harvey's cities they are taller. Not a bug, but the test pictures undersell it.

### Side-by-side sheets

All from the test city "Stories Twelve" unless marked. Same camera for every district.

![The test city from above. Twelve equal districts in a 4 x 3 grid: Capsule, Eco Village, Walled Quarter, Afterglow Mile / Founders' Campus, Old Town Charter, Quiet Acres, Promenade / Foundry Row, Lantern Lanes, Shantytown, Neo Tokyo Heights.](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/whole_city_noon.png)

![Overview at noon. Capsule, Foundry Row, Shantytown and Neo Tokyo Heights stand out. Walled Quarter, Afterglow Mile, Founders' Campus and Lantern Lanes are hard to tell apart. Old Town, Quiet Acres and Promenade are all low with pitched roofs (red in the first two, paler in the Promenade).](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/sheets/all12_overview_noon.jpg)

![Overview at night. Only Capsule (coloured rings), Afterglow Mile (neon), Foundry Row (big window grids) and Neo Tokyo Heights (cyan) have a light of their own.](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/sheets/all12_overview_night.jpg)

![Street level at noon. The buildings differ; the road, kerbs, trees, lamps and bike racks are the same in all twelve.](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/sheets/all12_street_noon.jpg)

![Street level at night.](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/sheets/all12_street_night.jpg)

![Close view of each shop band at noon.](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/sheets/all12_shopband_noon.jpg)

![The commonest building styles standing in each district (1 of 2). "Missing" means fewer than six styles had two or more buildings.](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/sheets/all12_flavour_A.jpg)

![The commonest building styles standing in each district (2 of 2).](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/sheets/all12_flavour_B.jpg)

![The 13 story districts in copies of Harvey's two cities (big82 and blas47), overview at noon.](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/existing/sheets/existing_all_overview_noon.jpg)

More sheets are on disk and were not opened for this write-up: `all12_low_noon`, `all12_low_night`, `all12_street2_noon`, `all12_shopband_night` in `stories12/sheets`, and the night, low, street and flavour sheets in `existing/sheets`. The photographer says some street views of the existing cities are poor (one is inside a wall).

## 3. The twelve stories

Each story below has: the pitch, what it brings, its flavour buildings, what is unique, what it shares, the closest real place, and proposals sized **[S]** small (a day or less, numbers or tints), **[M]** medium (a new prop set or a few styles), **[L]** large (a new look or a new system). "In look" counts are the game's own, from the test district. Colours are named, not numbered; the numbers are in the code files given.

"Streets and props" says the same thing for all twelve: **no story has a street kit**. Roads, kerbs, lamps, trees and benches depend only on land value (`crates/nd_procgen/src/street/draw.rs:744-760`). So that line only lists what stands on the lots.

<!-- pagebreak -->

### 3.1 Capsule

**Pitch.** An inventor's high-tech dome district: white domes, saucers and pill towers. Only high-tech shops and offices. Start-ups get rate relief.

- **Architecture.** Round buildings only: dome house, saucer house, twin domes, dome with pods, stilt dome, capsule tower, saucer stack, stilt tower, dome hall, dome campus. 10 styles of its own. No industry look and no mansion of its own.
- **Materials and colours.** Warm white shells with thin stripes and caps in yellow, orange, teal, red, blue, mint and pink. Blue-green glass, grey rims. Spotless: no grime, no clutter (the only story like that).
- **Heights.** Follows the block, at most one floor over. A pill tower can reach 30 floors. Never built on the cheapest tier.
- **Streets and props.** On the lots: lawns, hedges, round planters, ball trees, glass tubes between domes.
- **Signs and light.** Few signs (about a third of normal), pastel, no lettering. Stripes lit softly after dark, warm portholes. From above at night: rings of coloured light.
- **People and rules.** Business rate -3% (the city pays shops and offices 3% of takings). Shops may only open as offices, gadget shops, arcades or bubble tea. Rents are mid or high.
- **Sim effects.** Shops and offices go up a little more readily. Each building lifts land value within 120 m. No effect on crime, noise, traffic or mood.
- **In the test.** 164 of 182 buildings in look. Unmistakable at every distance, day and night.
- **Unique.** The only round shapes, the only story that limits which shops open, the only spotless one, the highest rate relief.
- **Shares.** With Founders' Campus: the same role in the sim. With Neo Tokyo Heights: gadget shops, air-taxi pad towers, built a step up. To the eye it shares nothing.
- **Real-world reference.** 1960s and 70s space-age pod and dome houses; the Metabolist capsule towers of Tokyo.
- **Problems seen.** Shops and homes look the same, so there is no shop street. A few grey slab towers and a brown brick block (services and venues) break the picture. The six commonest styles are all white cylinders with a cap.

Proposals:

- **[M]** A Capsule shop front: a glass ring at ground level with a round canopy and one glowing emblem, so the shop band reads as shops.
- **[M]** Venues and services in the district take a white shell and a coloured cap instead of the plain box.
- **[M]** Street kit: white globe lamps on curved stems, round kerb planters, pale paving. (Part of the street-kit work.)
- **[S]** More silhouettes in the mix: raise the weights of saucer stack, stilt dome and dome campus so the district is not all cylinders.
- **[M]** Street life: small delivery pods or robots on the lawns; an air-taxi pad as the district's landmark.
- **[S]** Keep the backstory honest: say "only high-tech shops" (industry is not limited).

<!-- pagebreak -->

**Capsule in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_street_night.png)
![stilt dome](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_bldg1_stilt-dome.png)
![capsule tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_bldg2_capsule-tower.png)
![saucer stack](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_bldg3_saucer-stack.png)
![dome with pods](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_bldg4_dome-with-pods.png)
![stilt tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_bldg5_stilt-tower.png)
![saucer house](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/capsule_bldg6_saucer-house.png)

<!-- pagebreak -->

### 3.2 Eco Village

**Pitch.** A growers' and engineers' co-op: planted towers, solar roofs, vertical farms. Industry pays a 10% pollution levy.

- **Architecture.** Timber-and-glass terrace, solar-shingle townhouses, vine-covered tower, co-op store, repair cafe, glass market hall, greenhouse rows, cargo-bike depot, vertical farm, planted solar villa. 10 styles of its own. The only story whose industry is farms and greenhouses.
- **Materials and colours.** Weathered timber, silvered grey boards, cream and ochre lime render, green copper, dark blue solar panels, dark green trim. Lived in (some grime and clutter).
- **Heights.** The block's density, never over it, 10 storeys at most. The preset 40 m height limit never bites.
- **Streets and props.** On the lots: planters, rain tanks, cargo bikes, wind trees, solar canopies, bulbs strung over yards.
- **Signs and light.** Few hand-painted signs in leaf green, ochre and clay. In code: amber glow under solar canopies, magenta grow lights in vertical farms.
- **People and rules.** Pollution levy 10% on every industry business in the district, its own farms included.
- **Sim effects.** Industry goes up less readily. Dirty plants foul 20% less. The strongest land-value lift (140 m), equal with Neo Tokyo Heights. Counts as "green" for ambient sound.
- **In the test.** 170 of 181 in look. From above a carpet of green roofs: its one clear mark.
- **Unique.** Farming industry, grow lights, solar roofs, wind trees, the highest pollution levy.
- **Shares.** In code with Quiet Acres (green, few signs, grocer and baker) and Foundry Row (an industry kind plus a pollution levy). To the eye it is closest to the plain city: tan boxes with ordinary windows at street level.
- **Real-world reference.** Car-light eco-districts such as Vauban in Freiburg; the planted "vertical forest" towers of Milan; allotments and co-op housing.
- **Problems seen.** The vines are flat green stripes and the towers are few. Only 2 farms appeared in the test, so the grow lights and greenhouses hardly show. Nothing at night says "eco". In big82 the Eco Village district is half unbuilt (217 of 595 lots under construction) and looks like a building site.
- **Code and pictures disagree.** The code promises magenta grow lights and amber canopies. The night pictures show ordinary warm windows. The cause is likely that so few farms and canopies were built; not checked further.

Proposals:

- **[M]** Planting with depth: balcony planters and climbing frames that stand off the wall, trees on roofs, in place of flat green stripes.
- **[M]** A night signature: grow-light glow from a greenhouse or farm floor on ordinary blocks too (a rooftop greenhouse on every third building).
- **[S]** More vine-covered towers and vertical farms in the mix; let allotments take the place of some lawns.
- **[L]** Street kit (already asked for by Harvey): painted bike lanes, pale paving, slim LED lamps, slow speeds, safer crossings.
- **[M]** Street life: cargo bikes on the move, market stalls with produce on co-op days.
- **[S]** Charge the levy only on dirty industry, as the backstory says, or change the text.
- **[S]** Lower the preset height limit so it means something (the demo city already uses 18 m).

<!-- pagebreak -->

**Eco Village in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_street_night.png)
![timber-and-glass terrace](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_bldg1_timber-and-glass-terrace.png)
![solar-shingle townhouses](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_bldg2_solar-shingle-townhouses.png)
![vine-covered tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_bldg3_vine-covered-tower.png)
![repair cafe](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_bldg4_repair-caf.png)
![co-op store](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_bldg5_co-op-store.png)
![glass market hall](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/eco_village_bldg6_glass-market-hall.png)

<!-- pagebreak -->

### 3.3 The Walled Quarter

**Pitch.** Unplanned, uninspected stacks of flats over a night market. Late licence. Cheap to live and trade in.

- **Architecture.** **No look of its own.** It reuses two older looks: "Kowloon" for homes (walled block, the Stacks, capsule hotel, pencil tower, twin slabs, megastructure) and "Night market" for shops (night market arcade, market hall, shophouses, cantilever mall, shack bar, club, casino). Most of these also stand in the plain city and in Afterglow Mile. No industry look, no mansion.
- **Materials and colours.** Homes in faded greys and dull colours, always very grimy and cluttered: cages, air-con units, laundry, antennas, pipes. Shops in red-brown and brick with red, orange and yellow awnings.
- **Heights.** The tallest, densest homes of any story: up to 4 floors over the block's cap. Shops are 2 floors at most.
- **Streets and props.** Clutter is on the buildings. Stalls, lanterns and string lights sit inside the night market arcade.
- **Signs and light.** Many signs in pink, cyan, yellow and red on homes; red, orange and yellow on almost every shop front. Amber windows.
- **People and rules.** Late licence; business rate -2%. **Exactly the same two dials as Lantern Lanes.** Homes are cheap whatever the land, so poorer households. Cheap homes may be container "box homes".
- **Sim effects.** Nightlife goes up more readily. Venues and bars open 2 hours later; every resident loses a little mood each night. Draws visitors, who shop there more.
- **In the test.** 147 of 169 buildings in look (87%), but the look is the shared one. Two home styles dominate: the Stacks (49) and the walled block. Dark and patchy at night.
- **Unique.** Among the stories, only this one builds the walled block, and only this one has megastructure homes and the full floors-over-the-cap rule. But both styles also grow in the plain city, so no building is exclusive to it.
- **Shares.** The centre of the biggest overlap group. Lantern Lanes (identical policies, trades, sign colours). Afterglow Mile (seven shared styles). Shantytown (cheap-homes rule, the Stacks, grime).
- **Real-world reference.** Kowloon Walled City and Hong Kong's composite tenement blocks, with street markets underneath.
- **Problems seen.** No wall, gate or enclosed feel that the name promises. In big82 the Walled Quarter district ("Static Gardens") is mostly industry and farm land (142 industrial lots), so there it reads as an industrial estate.

Proposals:

- **[L]** Its own look: one continuous perimeter block per city block, several lots fused into a wall of flats, with dark alleys cut through, a gate arch at the street, and roofs joined by walkways. Keep the walled block and megastructure for it alone and take them out of the plain city's menus.
- **[M]** Signs that are its own: hand-painted clinic and workshop boards stacked up the wall, caged balconies, in place of the pink and cyan neon it shares with Afterglow.
- **[S]** Different policies from Lantern Lanes. For example: no late licence levy at all, no inspections (cheaper upkeep, faster wear, higher fire risk) and the lowest rents. Needs a new dial, so the dial part is **[M]**.
- **[S]** Keep the Stacks out of it (or out of the Shantytown) so the two stop sharing their commonest home.
- **[M]** Street kit: narrow shaded lanes, wet ground, wires overhead, few and dim lamps.
- **[M]** Street life: stalls under the block's edge, water pipes and drips, hand carts.

<!-- pagebreak -->

**The Walled Quarter in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_street_night.png)
![the Stacks](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_bldg1_the-stacks.png)
![walled block](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_bldg2_walled-block.png)
![night market](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_bldg3_night-market.png)
![pencil tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_bldg4_pencil-tower.png)
![capsule hotel](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_bldg5_capsule-hotel.png)
![market hall](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/walled_quarter_bldg6_market-hall.png)

<!-- pagebreak -->

### 3.4 Afterglow Mile

**Pitch.** The strip that never sleeps: karaoke towers, signs over every door, a late licence and an 8% levy on nightlife.

- **Architecture.** **No look of its own.** Shops and venues reuse the older "Neon strip" look: night market, shophouses, neon tower, pencil tower, megastructure, twist tower, shack bar, club, casino. It sets nothing for homes, so homes are the plain city's. The neon tower and the twist tower are on no other story's menu, but both also grow in the plain city, so the story has no building that is only its own.
- **Materials and colours.** Near-black walls and trim; awnings in dark magenta, teal and violet. (In the test the buildings read grey, not black.)
- **Heights.** One floor over the block's cap. Tall towers on dear land.
- **Streets and props.** Nothing of its own. The "street cleaners" of the backstory do not exist.
- **Signs and light.** In code the most signs of any story: nearly every front, most of them vertical, in pink, cyan, violet, yellow and red.
- **People and rules.** Late licence; noise and alcohol levy 8% on venues and bars.
- **Sim effects.** Venues open 2 hours later; residents lose a little mood each night. Draws visitors. The levy slightly more than cancels the late licence's pull on nightlife (venues go up a touch less readily than in a plain district), and it goes to the treasury only.
- **In the test.** **The weakest story.** 29 of 150 buildings in look (19%). In Harvey's cities: 30 of 197, 17 of 91 and 119 of 469. By day it is a plain grey downtown: pencil towers, twin slabs, stepped terraces, a few Stacks, even suburban houses. At night a handful of buildings carry neon outlines.
- **Unique.** Among the stories, the neon tower and (in code) the heaviest signage. The only story that sets no homes.
- **Shares.** Neo Tokyo Heights (its street tint is a copy of this one). Walled Quarter (seven styles). Lantern Lanes (nightlife rules). To the eye: the plain city by day, Neo Tokyo at night.
- **Real-world reference.** Tokyo's Kabukicho and Osaka's Dotonbori: narrow entertainment towers covered in signs.
- **Code and pictures disagree.** The code says signs on 98% of fronts. The pictures show few signs by day. The sign rule only covers the 19% of buildings that take the look.

Proposals:

- **[L]** Its own look with homes: narrow "zakkyo" towers (one venue per floor, a stacked sign board up the full height), karaoke towers, love hotels, capsule flats over bars, pachinko halls, a gate arch over the strip. Homes are small flats over venues, so the whole district takes the look.
- **[M]** Signs by day: big unlit boards, banners and roof billboards that read at noon, not only glowing strips at night.
- **[M]** Street kit: an arch at each end of the strip, lit paving, street-level screens. Then make the backstory true: the levy pays street cleaners (less grime on the strip).
- **[S]** Split the palette from Neo Tokyo Heights: Afterglow warm (pink, amber, red), Neo Tokyo cold (cyan, white, gold).
- **[M]** Street life: touts, queues outside venues, taxis waiting at night.
- **[S]** Take the Stacks and the suburban houses out of what may grow there.

<!-- pagebreak -->

**Afterglow Mile in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_street_night.png)
![pencil tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_bldg1_pencil-tower.png)
![neon tower (no other story has it)](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_bldg2_neon-tower.png)
![twin slabs](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_bldg3_twin-slabs.png)
![the Stacks](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_bldg4_the-stacks.png)
![stepped terraces](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_bldg5_stepped-terraces.png)
![garden tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/afterglow_mile_bldg6_garden-tower.png)

<!-- pagebreak -->

### 3.5 Founders' Campus

**Pitch.** A garage start-up grown into a district: glass offices and labs, student flats. The city pays 15% of residents' rent.

- **Architecture.** Student flats, co-living tower, start-up sheds, glass lab, shared quad, atrium office, research lab, server hall, glass pavilion house. 9 styles of its own.
- **Materials and colours.** Dark tinted glass, pale concrete, near-black trim, exposed steel in black, rust red and grey. Bright panels on student flats (orange, lime, cyan, pink, yellow, blue). A little grime.
- **Heights.** One floor over the block's cap, 12 storeys at most.
- **Streets and props.** On the lots: bike racks, hire scooters, skips, floodlights, fences round server halls, a screen on a frame in the quad.
- **Signs and light.** Few signs, screen-bright (cyan, white, violet, lime). Offices light one floor at a time; atria glow all night; cool white windows.
- **People and rules.** Rent support 15% (paid to every household there, not only students); business rate -2%.
- **Sim effects.** Homes and shops go up more readily. Supported homes look 15% cheaper to people choosing a home. Lifts land value within 130 m. The city pays daily.
- **In the test.** 179 of 189 in look, but 100 of them are student flats: plain pale slabs. The steel-frame labs are the real signature and there are few (12 labs, 9 offices, 7 quads).
- **Unique.** Student flats with coloured panels, prefab start-up sheds, fenced server halls. The only story with both rent support and rate relief.
- **Shares.** Neo Tokyo Heights (the same glass tower code and tints). Capsule (the same job in the sim). To the eye: the plain city and Afterglow Mile by day.
- **Real-world reference.** University science parks and start-up campuses (Silicon Valley, the Cambridge science parks); deck-access student housing.
- **Problems seen.** No lawns, quads or open campus feel. The "shared quad" is a tower, not a quad. The red-framed glass lab can be read as a building still going up. Viewer bug: every atrium office opened in the building viewer drew as a 4 m kiosk (the real building in the city is fine).

Proposals:

- **[M]** A real quad: a few lots share a lawn with paths, benches and a screen, with the buildings round the edge.
- **[M]** Student flats that say "campus": bigger colour panels, an open access deck, bikes on every landing, a ground-floor common room with glass.
- **[S]** Change the mix: fewer student flats, more labs, sheds and atrium offices.
- **[M]** Street kit: bike and scooter lanes, wayfinding totems, shuttle stops.
- **[M]** Street life: students crossing in groups between classes, scooters, food trucks at lunch.
- **[S]** Pay the rent support only to students and starters, as the text says, or change the text.
- **[S]** Fix the viewer bug for atrium offices.

<!-- pagebreak -->

**Founders' Campus in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_street_night.png)
![student flats](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_bldg1_student-flats.png)
![co-living tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_bldg2_co-living-tower.png)
![glass lab](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_bldg3_glass-lab.png)
![atrium office](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_bldg4_atrium-office.png)
![shared quad](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_bldg5_shared-quad.png)
![start-up sheds](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/founders_campus_bldg6_start-up-sheds.png)

<!-- pagebreak -->

### 3.6 Old Town Charter

**Pitch.** A charter freezes what stands: no towers, no redevelopment, only repairs. Heritage grants for owners, a small bed levy on visitors.

- **Architecture.** The "Old Stone" look: stone house, gabled row, courtyard house, market arcade, old inn, guild hall, clock tower, cobbled yard, tannery, old mill, stone manor. 11 styles of its own. The only pre-industrial architecture in the game.
- **Materials and colours.** Aged limestone and sandstone, cream and ochre limewash, black oak framing, clay tile and slate roofs. Jettied storeys, stepped gables, leaded windows, arched gateways.
- **Heights.** 4 floors at most; height limit 24 m. Low and tight.
- **Streets and props.** On the lots: gas lanterns by doors and on cast-iron posts, cobbled yards.
- **Signs and light.** Fewer signs, in amber and cream. Candle-warm windows, gas lanterns, lit stained glass and clock dials.
- **People and rules.** Heritage grant $40 a day to each privately owned building; bed levy 5% on hotel nights.
- **Sim effects.** Frozen: no upgrades, no decay of tier, no redevelopment. Buildings wear 30% more slowly. Lifts land value within 120 m. The strongest pull on visitors of any story. No malls at all.
- **In the test.** 152 of 163 in look. Strong and readable at every distance.
- **Unique.** The freeze, the heritage grant, zero malls, the strongest visitor pull.
- **Shares.** The Promenade (the same 5% bed levy, gabled rows, fine dining). Foundry Row (brick tint, amber windows). From high above it shares "low red roofs" with Quiet Acres and The Promenade. Close up it is its own.
- **Real-world reference.** Northern European medieval old towns: York's Shambles; Hanseatic towns with stepped gables (Luebeck, Tallinn).
- **Problems seen.** Four styles carry it (gabled row 66, stone house 35, courtyard house 23, market arcade 13). The guild hall, clock tower, inn and manor hardly appeared (2 guild halls). The wide modern roads with turn arrows fight the old-town feel. Harvey has never used it.
- **A trap in the rules.** The story never restyles standing buildings and also blocks redevelopment. Painted over a built-up area it shows no Old Stone at all; only empty lots get it. The test district was painted on empty land, which is why it looks good.

Proposals:

- **[L]** Street kit: cobbles or setts, narrow carriageway, no painted arrows, heritage lamp posts, bollards. This is the single biggest gain for this story.
- **[M]** A landmark per district: one clock tower or guild hall on a market square, placed for sure, not left to chance.
- **[S]** Raise the weights of the inn, guild hall and clock tower.
- **[M]** When set on a built-up area, restyle what stands once (slowly), then freeze. Or warn the player in the tool.
- **[S]** Give it a different visitor levy from The Promenade (for example a day-visitor charge), so the two do not share the same dial.
- **[M]** Street life: market days on the arcade, visitors on foot in groups.

<!-- pagebreak -->

**Old Town Charter in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/old_town_charter_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/old_town_charter_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/old_town_charter_street_night.png)
![gabled row](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/old_town_charter_bldg1_gabled-row.png)
![stone house](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/old_town_charter_bldg2_stone-house.png)
![courtyard house](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/old_town_charter_bldg3_courtyard-house.png)
![market arcade](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/old_town_charter_bldg4_market-arcade.png)

Only four in-look styles had two or more buildings. The fifth picture taken was a plain bike shop and is left out here.

<!-- pagebreak -->

### 3.7 Quiet Acres

**Pitch.** Front gardens, cul-de-sacs, porch lights and dark streets. Low houses only. Venues pay a 10% noise levy.

- **Architecture.** The "Garden" look for homes and shops only: bungalow, garden house, cul-de-sac, shopping parade with flats over, corner cafe, garden centre, garden manor. 7 styles of its own. Venues and industry get no look.
- **Materials and colours.** Cream and grey-green render; painted boards in white, pale blue, sage and yellow; brick; clay tile and slate roofs; white trim; front doors in red, navy, green, black, yellow and teal. Picket fences, hedges, drives, sheds, bins, flower beds.
- **Heights.** 3 floors at most; height limit 18 m. The lowest floor cap of any story. (The Shantytown has a lower height limit, 12 m, but its homes rule allows up to 7 floors.)
- **Streets and props.** No lamp posts on the lots, only a lantern by each door. The road lamps are the same as everywhere, so the streets are not darker.
- **Signs and light.** The fewest signs of any story. Warm lamplit windows, porch lanterns.
- **People and rules.** Noise and alcohol levy 10% on venues and bars.
- **Sim effects.** Nightlife goes up less readily. Strip malls and malls are most likely here. Counts as "green" for sound. No land-value lift, no visitor pull.
- **In the test.** 138 of 166 in look (83%, the lowest of the stories that have a look). Low, and the greenest district.
- **Unique.** Detached houses in their own gardens, the garden centre. The only story with no late-night or visitor feature at all.
- **Shares.** In code with Eco Village (green, grocer and baker, few signs). To the eye only with Old Town and The Promenade from above (red pitched roofs).
- **Real-world reference.** English garden suburbs (Letchworth, Hampstead Garden Suburb) and post-war North American cul-de-sac suburbs.
- **Problems seen.** Several big plain boxes stand in it (a grey theatre block, a large flat-roofed hall) and stick out because all else is two storeys. The "cul-de-sac" style drew as a single house, and the roads are wide through-roads: there are no real cul-de-sacs. Harvey has never used it.
- **Code and pictures disagree.** The code describes the cul-de-sac style as a close round a turning circle. The one photographed is a single house. Whether larger lots give the full close was not checked.

Proposals:

- **[L]** Street kit: narrow residential streets, grass verges, street trees in the verge, no centre line, low speeds, and dimmer or fewer road lamps so "dark streets" is true.
- **[M]** Real cul-de-sacs: let the style take a deep lot or a block interior and draw the close with a turning circle.
- **[M]** Venues and halls in the district take a pitched roof and brick, and stay at two storeys.
- **[S]** Bring back the old rule "never built at the cheapest tier", or decide it is meant to be gone.
- **[M]** Street life: dog walkers, children on bikes, sprinklers, cars on drives.
- **[S]** A night signature: every porch lantern lit, and nothing else.

<!-- pagebreak -->

**Quiet Acres in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_street_night.png)
![garden house](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_bldg1_garden-house.png)
![bungalow](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_bldg2_bungalow.png)
![shopping parade](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_bldg3_shopping-parade.png)
![cul-de-sac](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_bldg4_cul-de-sac.png)
![corner cafe](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_bldg5_corner-cafe.png)
![garden centre](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/quiet_acres_bldg6_garden-centre.png)

<!-- pagebreak -->

### 3.8 The Promenade

**Pitch.** The harbour front made over for visitors: hotels first, shops for strollers. A 5% bed levy.

- **Architecture.** The "Harbour pastel" look: pastel terrace, converted boathouses and lighthouse corner block (only where the lot meets water), striped-awning arcade, boardwalk cafe, seafood shack, boutique hotel, net sheds, fish market hall, pastel villa with a boathouse. 10 styles of its own.
- **Materials and colours.** Salt-faded pastels: sea green, blue, yellow, pink, lilac, aqua, peach, cream. White trim. Tar-black sheds. Striped canvas in red, navy, teal and yellow. Weathered.
- **Heights.** 2 to 7 storeys. The preset 60 m height limit never bites.
- **Streets and props.** On the lots: small piers on piles where the lot touches water, chairs and tables, pots, nets, crates, bulbs strung along each front. No boardwalk on the roads.
- **Signs and light.** Few signs in sea-front red, yellow, teal and white. In code: string bulbs along the fronts after dark, glowing lighthouse lamp rooms.
- **People and rules.** Bed levy 5% on hotel nights.
- **Sim effects.** Hotels are built twice as eagerly and on its lots first. Draws visitors, who shop there more. Lifts land value within 120 m. Never built on the cheapest tier.
- **In the test.** 155 of 170 in look. The street view is one of the best of the twelve: pink, blue and yellow fronts side by side.
- **Unique.** The only tourist quarter. Pastels, lighthouse corners, net sheds, piers, always-boutique hotels.
- **Shares.** Old Town Charter (the same bed levy). From above: Quiet Acres and Old Town (red roofs). At night it has no mark of its own.
- **Real-world reference.** Painted Nordic harbour fronts (Copenhagen's Nyhavn, Bergen's Bryggen); the tall tarred net sheds of Hastings.
- **Problems seen.** The least varied story: 129 of 170 buildings are one style, the pastel terrace. Only 4 styles had two or more buildings. The "striped-awning arcade" drew as a plain mint box with no awning. On inland ground there is no water, so no boathouses, lighthouses or piers, and it had the most empty lots (13). In big82, by the water, it also gets beaches and a boardwalk cafe and looks better.
- **Code and pictures disagree.** The code strings bulbs along each front. The night pictures show plain warm windows. Not checked why.

Proposals:

- **[S]** Tell the player in the tool: "best on a waterfront". A soft "fits" hint, not a rule.
- **[M]** Fix the striped-awning arcade so the awnings show, and vary the terrace (gable to the street, bay windows, different heights) so one style does not make three quarters of the district.
- **[L]** Street kit: a boardwalk or setts, heritage lamps, flag poles, benches facing the water. Then the bed levy "pays for the boardwalk" as the text says.
- **[M]** A night signature: make the string bulbs strong and continuous along the front; light the lighthouse.
- **[M]** An inland version of the corner block (a clock or bandstand corner) so the story still has a landmark away from water.
- **[M]** Street life: strollers, ice-cream and fish stalls, gulls.

<!-- pagebreak -->

**The Promenade in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/promenade_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/promenade_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/promenade_street_night.png)
![pastel terrace](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/promenade_bldg1_pastel-terrace.png)
![striped-awning arcade](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/promenade_bldg2_striped-awning-arcade.png)
![boutique hotel](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/promenade_bldg3_boutique-hotel.png)
![seafood shack](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/promenade_bldg4_seafood-shack.png)

<!-- pagebreak -->

### 3.9 Foundry Row

**Pitch.** Brick, steel and furnace glow: the works and the workers' rows beside them. A pollution levy and rent support.

- **Architecture.** The "Brick and steel" look: brick worker row, warehouse loft, mill lofts, brick workshop, corner pub, union hall, saw-tooth factory, foundry, gas works, loft estate. 10 styles of its own. Its works are part of the look.
- **Materials and colours.** Sooty red brick on a blue-brick base, stone sills, steel windows in black, green and oxide red, slate roofs, cedar water towers. Always grimy. Chimney stacks, ghost signs on end walls, fire escapes, hoist beams.
- **Heights.** Rows of three or four floors; lofts up to 10.
- **Streets and props.** On the lots: sodium yard lamps and wall lamps, water towers on roofs.
- **Signs and light.** Half the usual signs, in sodium orange and cream. Amber windows, sodium lamps, furnace glow (in code).
- **People and rules.** Pollution levy 5%; rent support 10% (paid to every household there).
- **Sim effects.** The only story that is mainly industry (manufacturing: fabs, saw mills, textile mills). A strong nuisance on land around it. Homes go up more readily. Dirty plants foul 10% less. Not a visitor district, no land-value lift.
- **In the test.** 177 of 197 in look. Clear at every distance: the whole district is one red-brown colour. At night big grids of warm factory windows.
- **Unique.** Works as part of the look, water towers, ghost signs. The only story with both an industry levy and rent support.
- **Shares.** In code with Old Town Charter (brick tint, amber windows, pub against inn) and Eco Village (industry plus levy). To the eye it shares little.
- **Real-world reference.** Mill and foundry districts such as Manchester's Ancoats or Lowell, Massachusetts; loft districts with rooftop water towers.
- **Problems seen.** No furnaces, cranes, gantries or smoke. The works are few (2 saw-tooth factories, 7 workshops), so it reads as a converted loft district more than a working foundry. Harvey has never used it. Note: the test zoned only one corner for industry, which is part of why the works are few.

Proposals:

- **[M]** Make the works show: a furnace door that glows at night, smoke from the stacks, a gantry crane and a rail siding in the yard.
- **[M]** Street kit: setts and old rail tracks in the road, loading bays, sodium lamps on brackets.
- **[S]** Lean the zoning: when the story is set, suggest more industry in the tool (a hint, not a rule).
- **[M]** Street life: shift change (a crowd at the gate at fixed hours), lorries, a works whistle in the sound.
- **[S]** Pay the rent support to workers in the district's works only, as the text says, or change the text.

<!-- pagebreak -->

**Foundry Row in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_street_night.png)
![warehouse loft](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_bldg1_warehouse-loft.png)
![brick worker row](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_bldg2_brick-worker-row.png)
![mill lofts](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_bldg3_mill-lofts.png)
![brick workshop](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_bldg4_brick-workshop.png)
![corner pub](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_bldg5_corner-pub.png)
![union hall](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/foundry_row_bldg6_union-hall.png)

<!-- pagebreak -->

### 3.10 Lantern Lanes

**Pitch.** Paper lanterns over narrow lanes, stalls under tarps, kitchens open late. Stallholders pay a lower rate.

- **Architecture.** The "Lantern" look: alley walk-ups, lantern shophouses, stall rows, food court hall, tea house, lantern night market, alley workshops, back-alley kitchens, courtyard shophouse compound. 9 styles of its own.
- **Materials and colours.** Stained render and faded tile in cream, jade, ochre and dusty pink. Dark red trim. Green-black and rust roof tiles. Red and green lacquer. Roller shutters, air-con units, laundry, tangled wires.
- **Heights.** 2 to 5 storeys. Dense and low.
- **Streets and props.** The lanterns are strung inside each lot (its alley, courtyard, market aisles), not across the public street.
- **Signs and light.** Signs nearly everywhere in red, amber and jade. Lantern light after dark (in code).
- **People and rules.** Late licence; business rate -2%. **Exactly the same as The Walled Quarter.**
- **Sim effects.** As the Walled Quarter: nightlife up, venues 2 hours later, a little mood lost each night, draws visitors. Its shops are missing from the list that makes visitors shop more.
- **In the test.** 171 of 182 in look. The street view is good: awnings and sign boards along the pavement.
- **Unique.** Paper lanterns, the tea house under stacked eaves, the gateway market, back-alley kitchens as industry.
- **Shares.** The Walled Quarter (policies, trades, sign colours, detail kit). Shantytown (tarp stalls look the same as its tarp market). From above it is mid-grey and mid-height and hard to tell from the Walled Quarter or the plain city.
- **Real-world reference.** Shophouse lanes with covered arcades (Penang, Singapore); the lantern-hung hill streets and night markets of Jiufen and Taipei.
- **Problems seen.** The lanterns barely show: none visible over the streets by day, faint strings at night. The lanes are not narrow. Two styles make up 145 of 182 buildings. One plain "McMansion" stands in the district. Harvey has never used it.
- **Code and pictures disagree.** The code gives lanterns a strong red-orange glow. In the pictures the story's name does not show, because the lanterns are small and inside the lots.

Proposals:

- **[M]** Lanterns you can see: strings of large red lanterns across the street front of every shophouse and across the gaps between buildings, lit strongly at night. This alone would give the story its day and night signature.
- **[L]** Street kit: narrow lanes with no kerb, lanterns across the carriageway, a painted gate at each end.
- **[S]** Different policies from the Walled Quarter. For example: a stallholder licence (very low rate for stalls and food only) and no rate relief for other shops.
- **[S]** Add its shops to the visitor-shopping list. Raise the weights of the tea house and the gateway market.
- **[M]** Make its stalls differ from the Shantytown's: red and green lacquer frames and lanterns here, raw poles and tarps there.
- **[S]** Give the plain mansion its compound style here (the look has one; it did not appear).
- **[M]** Street life: steam from kitchens, diners at tables in the lane, late crowds.

<!-- pagebreak -->

**Lantern Lanes in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_street_night.png)
![lantern shophouses](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_bldg1_lantern-shophouses.png)
![alley walk-ups](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_bldg2_alley-walk-ups.png)
![food court hall](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_bldg3_food-court-hall.png)
![stall rows](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_bldg4_stall-rows.png)
![lantern night market](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/lantern_lanes_bldg6_lantern-night-market.png)

<!-- pagebreak -->

### 3.11 Riverbank Shantytown

**Pitch.** The riverbank homes nobody planned: low shacks and stilt houses, water tanks on every roof. The city pays 20% of the rent.

- **Architecture.** The "Patchwork" look: corrugated shacks, stilt houses, self-built stack, tarp market, corner kiosk, shebeen, lean-to workshop, scrap yard, the big man's walled compound. 9 styles of its own.
- **Materials and colours.** Rusted sheet, zinc, faded paint, planks, raw block. Tarps in blue, orange and green. Very grimy and cluttered. Roofs held down with stones and tyres, water tanks, laundry, wires from a leaning pole.
- **Heights.** Homes up to 4 floors over the block's cap, 7 at most. Preset height limit 12 m.
- **Streets and props.** On the lots: swept dirt yards, fire barrels, a car on blocks, plank walks to a canoe on waterfront lots.
- **Signs and light.** Few hand-painted signs. After dark (in code): bare bulbs, television blue in windows, a fire in a barrel.
- **People and rules.** Rent support 20%, the highest. Homes are cheap whatever the land, so poor households.
- **Sim effects.** Homes go up most readily of any story. Not a visitor district. No crime or health effect of its own.
- **In the test.** 160 of 180 in look. The lowest, flattest district: a sand-coloured patch with coloured tarp dots. The darkest at night.
- **Unique.** Shacks, the scrap yard, TV-blue windows, fire barrels, the walled compound, the highest rent support.
- **Shares.** The Walled Quarter (cheap-homes rule, the Stacks, grime). Lantern Lanes (tarp stalls). From above it is clearly its own.
- **Real-world reference.** Self-built settlements: stilt houses over water as in Makoko (Lagos), the corrugated-iron townships of southern Africa (the shebeen), dense informal quarters like Dharavi.
- **Problems seen.** "Stilt houses" drew as ordinary sheds on flat sand: inland there are no stilts. Wide marked roads with kerbs, crossings and bike racks look odd next to shacks. Bare sand lots read a little like empty lots from above.
- **Not confirmed.** By the code agent's reading the homes rule can pass the 12 m limit (7 floors is about 22 m). Nothing was run to confirm it.

Proposals:

- **[L]** Street kit: unpaved or broken lanes, no markings, no kerbs, few lamps, puddles.
- **[M]** Stilt houses always on stilts (over water, mud or a ditch), and a waterside hint in the tool ("best on a riverbank").
- **[S]** Keep the container Stacks out of it, so its commonest tall home is the self-built stack and not the Walled Quarter's.
- **[S]** Confirm and fix the height limit.
- **[M]** A night signature that reads from above: fire barrels and TV-blue windows made stronger.
- **[M]** Street life: water carriers, goats or chickens, children's football on a dirt pitch.
- **[M]** A sim effect of its own to match the story (for example fire risk, or weak water and power service until the city invests).

<!-- pagebreak -->

**Riverbank Shantytown in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_street_night.png)
![corrugated shacks](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_bldg1_corrugated-shacks.png)
![stilt houses](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_bldg2_stilt-houses.png)
![self-built stack](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_bldg3_self-built-stack.png)
![the Stacks (shared with the Walled Quarter)](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_bldg4_the-stacks.png)
![tarp market](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_bldg5_tarp-market.png)
![shebeen](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/shantytown_bldg6_shebeen.png)

<!-- pagebreak -->

### 3.12 Neo Tokyo Heights

**Pitch.** Glass towers for the rich over a hectic street: sky bridges, rooftop pools, neon at their feet. A 3% luxury rate. The street runs late.

- **Architecture.** The "Skyline luxe" look: glass residence tower, rooftop pool tower, twin towers with a sky bridge, helipad tower, boutique row, vertical mall, sky villa. 7 styles of its own. No industry look.
- **Materials and colours.** Dark smeared glass in blue-black, bronze, teal and smoke. Brass. A dirt-black podium foot. Street walls near-black.
- **Heights.** The tallest story: a floor over the block's cap, never under 3 floors. Forty floors is normal on dear land.
- **Streets and props.** On the lot round the podium: mopeds parked nose to tail, vending machines, hanging signs, awnings. On roofs: cabanas and loungers.
- **Signs and light.** Heavy signage in the Neon strip's colours (pink, cyan, gold, violet, red). Big lit brand signs with fictional names, corner screens. Towers light a floor at a time; pool glow; strip lights.
- **People and rules.** Business rate +3% (the only story that charges shops more); late licence. Homes are mid or high tier, so richer households.
- **Sim effects.** Shops go up less readily, nightlife more. Venues 2 hours later; a little mood lost each night. The strongest land-value lift (140 m), equal with Eco Village. Draws visitors.
- **In the test.** 174 of 198 in look. The darkest district by day and the brightest at night (cold white and cyan).
- **Unique.** Sky bridges, rooftop pools, helipads, the vertical mall, the only positive business rate, the only story that builds homes a tier up.
- **Shares.** Afterglow Mile (near-identical street tint and sign colours). Founders' Campus (the same glass code). To the eye: Afterglow at night, the campus at a distance.
- **Real-world reference.** Tokyo's tower districts over busy shopping streets (Roppongi, Shibuya); Hong Kong's podium-and-tower blocks.
- **Problems seen.** The four tower styles look nearly the same: a dark box on a podium; the pool and helipad are small roof details. The "twin towers with a sky bridge" photographed is a single squat block: no twin, no bridge. In the test the towers stayed 7 to 13 floors. One rooftop pool tower draws as a 5 m kiosk in the building viewer.
- **Code and pictures disagree.** The code describes twin towers joined by a bridge. The picture shows neither. Whether the bridge needs a wider lot or more floors was not checked.

Proposals:

- **[M]** Make the four towers differ in silhouette: a real twin with a bridge at any lot size, a pool deck that overhangs, a helipad on a mast, a stepped crown, a sky garden cut through the middle.
- **[S]** Split the palette from Afterglow Mile: cold here (cyan, white, gold, brass), warm there.
- **[M]** A stronger split between the rich tower and the hectic street: a busy, cluttered, bright podium against a calm dark shaft.
- **[M]** Street kit: polished dark paving, valet bays, slim white lamps, moped parking on the pavement.
- **[S]** Add it to the neon list for ambient sound.
- **[M]** Street life: air taxis to the helipads, mopeds, queues at the vertical mall.
- **[S]** Fix the viewer bug for the rooftop pool tower.

<!-- pagebreak -->

**Neo Tokyo Heights in pictures.** Top row: the test district from above, its street at noon, the same street at night. Below: its commonest buildings, each on a plain backdrop.

![overview, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_overview_noon.png)
![street, noon](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_street_noon.png)
![street, night](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_street_night.png)
![glass residence tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_bldg1_glass-residence-tower.png)
![rooftop pool tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_bldg2_rooftop-pool-tower.png)
![helipad tower](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_bldg3_helipad-tower.png)
![vertical mall](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_bldg4_vertical-mall.png)
![twin towers with a sky bridge](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_bldg5_twin-towers-with-a-sky-bridge.png)
![boutique row](Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12/neo_tokyo_heights_bldg6_boutique-row.png)

<!-- pagebreak -->

## 4. How a story is chosen today, and the Random story button

### Today

- **The player always chooses.** A new district (the New button, or the first brush stroke with "(new district)" picked) starts with no story: `World::create_district` (`crates/nd_sim/src/world/districts.rs:84`). It grows like the city around it, with policies off.
- The player picks a story in the story dropdown or on the Stories cards. That runs `District::apply_story` (`crates/nd_sim/src/districts.rs:617`): the story's looks, industry kind, freeze, height limit and policies replace the district's. Standing buildings follow at about a quarter a day, except under Old Town Charter, which keeps what stands.
- **The only automatic choices:** an old save's district whose dials match a story takes it on load; an old "Custom" district gets a "Switch to (closest story)" button; the generated demo city hard-codes seven stories (Quiet Acres, Walled Quarter, Promenade, Afterglow Mile, Founders' Campus, Foundry Row, Eco Village). Capsule, Old Town Charter, Lantern Lanes, Shantytown and Neo Tokyo Heights never appear unless the player picks them.
- **No "fits" rules.** No story looks at the ground, water, land value or what is already built.
- The remote API can set a story too (`district` action `set` with `story`), and `stories` lists all twelve.

### What the District tool shows

(`crates/nd_app/src/ui/districts.rs:26-246`)

- Brush or Polygon, brush size, Erase, a dropdown of districts to paint, a New button.
- For the picked district: a name box, the **story dropdown**, a height limit, Delete. Under it the backstory, a "Builds: homes X, shops Y, industry Z" line and the seven policy dials.
- The story dropdown lists "No story" and the 12 stories in a fixed order, by name only. Hovering shows the backstory and what the story sets. **It says nothing about which stories are already on the map.**
- The only place to see that is the City Data page, City > Districts: a table with a "story" column. Its 12 Stories cards also do not say which are in use.
- One stale text: hovering the "Builds:" line says the story's own look "comes later" for every story (`ui/districts.rs:105`), though ten stories now have their own look.

### Design: the Random story button

- **Where.** A small "Random" button next to the story dropdown in the District tool, and the same on the City > Districts page. The remote API gets `district` action `set` with `"story": "random"`.
- **What it does.** Picks a story for the picked district and applies it exactly as if the player had chosen it. The player can press again or pick by hand.
- **The pick (deterministic, no world random draws).**
  1. Count how many districts on the map have each story (leave out the picked district itself).
  2. Keep the stories with the lowest count. On a new map that is all twelve. Once some are used it is the unused ones. Once all twelve are used it is the least used.
  3. Leave out the story the district has now, if others remain.
  4. Choose among them by a hash of (city seed, district id, a per-district press counter saved with the district). The same save and the same presses always give the same story. The counter needs `#[serde(default)]`.
- **Soft fit, optional and later.** Before step 4, drop stories that fit badly if others remain: The Promenade and the Shantytown when the district touches no water; Foundry Row when it has no industry zoning. Skip this in the first version; a hint in the dropdown is enough.
- **Size:** small. One function in `nd_sim` (with a unit test: never picks a used story while an unused one exists; same inputs give the same pick), one button, one API field, one line in `docs/REMOTE.md`.

### Design: the dropdown shows what is on the map

- Each row of the story dropdown gets a mark at the right:
  - not used: a faint "new";
  - used: the count and the district names in their map colours, for example "2 · Midtown, Neon Market" (after three names: "+2 more").
- Unused stories are listed first, under a small heading "Not on the map yet". Used ones follow under "On the map". Inside each group the usual fixed order stays.
- Hovering a used story shows the full list of districts with their size (lots or hectares).
- **Fly there.** Each district name in the row is a small button. A click moves the camera to that district's centre and leaves the dropdown open. It does not change the story. (No keyboard chord.)
- The same marks go on the 12 Stories cards on the City > Districts page.
- The remote `stories` listing gets a `districts` field per story (ids and names), so agents and tests can read it.
- While here: fix the stale "comes later" hover text.
- **Size:** small to medium. It is UI only; the counts are one pass over the districts.

## 5. The web page: a section per story

For `site/` (with the open todo item "Web page: show off the city's street culture").

- **One section "Twelve district stories"**, with a short lead: a district is more than a zone; give it a story and it changes what gets built, who moves in and what the city charges.
- **A card per story**, in the game's order. Each card has:
  - the name and the one-line pitch (the same line as in the game);
  - two short sentences: what you see, and what it does to your city (the policy in plain words, for example "The city pays a fifth of the rent");
  - a line "Inspired by": the real-world reference from section 3, in words only;
  - **a gallery of 4 to 6 buildings**: the turntable pictures on the plain backdrop, as in section 3, cropped square and shown as a strip;
  - one wide picture of the district (the street view, or the overview where that is stronger) and, for the four stories with a night signature, a night picture.
- **Pictures only from copies of saves.** Use the test city "Stories Twelve" (`Q:/BUILD_CACHE/Heifung_District/runs/r25-stories/saves/stories12.ron`) and re-shoot there. Never Harvey's own saves. Nothing from `docs/reference` or the inspiration images. Compress like the existing `site/img`.
- **Only in-look buildings in the galleries.** Leave out the plain bike shop (Old Town) and the plain McMansion (Lantern Lanes) that stand in the test districts.
- **What to hold back.** Today Afterglow Mile and the Walled Quarter have almost nothing of their own to show, The Promenade has 4 styles in the test and needs water, and three styles do not show what their name says (sky bridge, striped awning, shared quad). Two ways:
  - (a) wait for the fixes in section 6, then shoot all twelve; or
  - (b) publish the seven strong stories now and add the rest as they are fixed.
  I suggest (b) only if Harvey wants the page soon. Otherwise (a) gives one consistent set.
- **Shoot Promenade and Shantytown by water.** A second small test city with a river or coast is needed for those two. It was not built for this review.
- **Size:** medium (the page section and about 80 compressed pictures).

## 6. Proposed work, ranked

Ready to become lanes. Sizes as in section 3.

1. **[L] Afterglow Mile gets its own look, homes included.** Narrow sign-covered venue towers, flats over bars, signs that read by day. Today 19% of the district is in look, and it is Harvey's most used story. Biggest gain per lane.
2. **[L] The Walled Quarter gets its own look.** Fused perimeter blocks with alleys and a gate. Take its styles out of the plain city's menus. With it **[S/M]** give it policies that differ from Lantern Lanes.
3. **[S] Random story button, and the dropdown and cards show what is on the map** (section 4), plus the stale hover text. Small, and it steers players to the stories they have not used (four of the twelve are on neither of Harvey's maps).
4. **[L] Street kits per story** (already filed: "District stories change the streets too"). The biggest flattener across all twelve. Start with four kits that pay most: Old Town (cobbles, heritage lamps), Quiet Acres (narrow, verges, dim), Lantern Lanes (lanterns across the lane), Shantytown (unpaved). Then the rest.
5. **[M] A night signature for the eight stories without one.** Lantern strings (Lantern Lanes), string bulbs (Promenade), grow lights (Eco Village), gas lanterns (Old Town), porch lanterns (Quiet Acres), fire barrels and TV blue (Shantytown), lit atria (Founders' Campus), caged-balcony clutter light (Walled Quarter).
6. **[M] Venues and services wear the district.** Purpose-built venues (theatre, bowling alley and others) and city services take the district's materials, roof and height. Today they are plain boxes in the middle of every story.
7. **[M] Styles that do not show what their name says.** Twin towers with a sky bridge, striped-awning arcade, shared quad, cul-de-sac, stilt houses, Lantern Lanes' lanterns. Check each on several lot sizes, then fix.
8. **[S] More variety inside each story.** Change weights so the rare, strong styles appear: guild hall and clock tower (Old Town), labs and sheds (Founders' Campus), tea house and gateway market (Lantern Lanes), farms and vine towers (Eco Village), works (Foundry Row). Vary the pastel terrace (Promenade).
9. **[S] Split the shared palettes.** Afterglow warm, Neo Tokyo cold. Lantern Lanes' stalls against the Shantytown's. Keep the container Stacks to one story.
10. **[S] Truth pass on backstories and small rules.** Levies and support that go where the text says (or change the text); Lantern Lanes and Old Town on the visitor-shopping list; Neo Tokyo on the neon sound list; the Shantytown's height limit (confirm first); height limits that never bite (Promenade 60 m, Eco Village 40 m); Old Town on a built-up area; the `Story::is_nightlife` rule, which changes nothing while both of its stories keep the late licence.
11. **[M] Web page section per story** (section 5). Best after items 1, 2 and 7.
12. **[S] Soft "fits" hints in the tool** ("best on a waterfront", "needs industry zoning"), and later let the Random button use them.
13. **[M] Story effects you can feel in the sim.** Today no story changes crime, noise, traffic speed or walking safety. Tie this to the street kits (item 4): slow safe streets in Eco Village, fast ones elsewhere.
14. **[S] Docs.** A "District stories" section in `docs/DESIGN.md` (its Districts entry still describes the old loose dials); the "looks come later" comments in `stories.rs`; a line per story in `docs/STYLE_REFERENCE.md` (it covers only two families today).
15. **[S] Look into, found along the way.** The building viewer draws some buildings as a 4 to 5 m kiosk (atrium office, one rooftop pool tower). About 8 of 72 buildings showed a different style after a save and load: not confirmed, may have been a stale list. The four orphaned older looks (Suburban, Eco, Tech campus, Tourist quarter) that no story uses: remove or reuse.

## 7. What was not checked

- Look scores are a reading of pictures and notes. Nobody measured them.
- I opened the comparison sheets used in section 2 and one per-story sheet (Lantern Lanes). The single pictures in section 3 are the same shots that appear in those sheets; I did not open each file one by one. The photographer opened every comparison sheet of the test city and three per-story sheets in full.
- The existing-city night, low, street and second flavour sheets were not looked at closely by either of us.
- The test is flat inland ground at day 31 with modest land values. The Promenade and the Shantytown are written for water; no waterside version was built. Neo Tokyo's towers stay low there.
- The code study ran nothing. Three of its claims need a run: the Shantytown height limit, the cul-de-sac on large lots, and the sky bridge.
- The two code facts the writer checked are the box-homes rule (`world/containers.rs:940`) and the fixed styles for theatre and bowling alley (`buildings/choose.rs:218-220`).
- **Second pass (2026-12-01).** Checked against the code and found right: all twelve presets (looks, industry kind, freeze, height limits, the seven policy dials), the style list and style count of every story, the floor and tier rules, the favoured trades, the land-value radii, the sign and grime settings, the filter and wear percentages, the visitor-shopping and sound lists, the demo city's seven stories, the tool's layout and the remote commands. Checked against the saved district figures and found right: every "in look" count and the counts for Harvey's cities. Still not checked: a pill tower reaching 30 floors, forty floors in Neo Tokyo Heights, the props listed under "Streets and props", the night lights said to be "in code", and the per-style building counts.
- **What the second pass changed.** The Walled Quarter and Afterglow Mile have no building of their own at all (the first draft called the walled block, the megastructure and the neon tower unique; all three also grow in the plain city). The Walled Quarter's in-look count (147 of 169) was missing. All places to eat or go out keep one fixed style, not only theatres and bowling alleys. The Stacks come from three sources, not one. The Shantytown's look scores against the Walled Quarter and Lantern Lanes went from 3 to 2 and 1. Ten stories have their own look, not nine. Four stories are on neither of Harvey's maps, not five. Afterglow's levy more than cancels its late licence. The picture pages now carry the story's name.
- Counts of Harvey's districts come from copies of his saves (big82, blas47). His own game, saves and settings were not touched.

## Where things are

- Test city save: `Q:/BUILD_CACHE/Heifung_District/runs/r25-stories/saves/stories12.ron` (day 31, population 18,233, 2,872 buildings).
- Pictures: `Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/stories12` (test city) and `.../existing` (copies of Harvey's cities). Sheets in the `sheets` folders.
- Scripts: `Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/tools` (layout, growing, shooting, sheets, and `build_review_pdf.py` for the PDF).
- A stray folder `Q:/BUILD_CACHE/Heifung_District/shots/r25-stories/test` holds trial shots and can be deleted.
