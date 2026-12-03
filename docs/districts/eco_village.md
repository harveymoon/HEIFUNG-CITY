# Eco Village

The design doc of the Eco Village district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `eco_village`
- **Pitch (in game):** A co-op of growers and engineers bought out the old allotments: planted towers, solar roofs, vertical farms. Dirty industry pays a stiff levy to stay.
- **Architecture:** Solarpunk Green
- **Homes look:** Solarpunk Green
- **Shops look:** Solarpunk Green
- **Industry sub-zone:** farming
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** 40 m
- **Policies to start with:** pollution levy 10%
- **Air rights:** off
- **Builds:**
  - homes: timber-and-glass terrace, solar-shingle townhouses, vine-covered tower
  - shops and offices: co-op store, repair café, glass market hall
  - nights out: repair café, glass market hall, co-op store
  - industry: greenhouse rows, vertical farm, cargo-bike depot
  - big houses: planted solar villa
- **Skyline:** no supertalls (its height limit); its landmark is a timber tower under planted terraces
- **Street kit:** none yet (the plain street)
- **Night:** the city's room-by-room lamps
- **Malls:** 0.5 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** no

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** A height limit of 40 m: no supertalls. Instead the story gets one big landmark of its own (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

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
