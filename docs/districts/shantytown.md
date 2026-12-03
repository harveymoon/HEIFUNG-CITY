# Riverbank Shantytown

The design doc of the Riverbank Shantytown district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `shantytown`
- **Pitch (in game):** The riverbank homes nobody planned: low shacks and stilt houses, water tanks on every roof. The city helps with the rent until something better comes.
- **Architecture:** Patchwork
- **Homes look:** Patchwork
- **Shops look:** Patchwork
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** 12 m
- **Policies to start with:** rent support 20%
- **Air rights:** off
- **Builds:**
  - homes: self-built stack, corrugated shacks, stilt houses
  - shops and offices: tarp market, corner kiosk, shebeen
  - nights out: shebeen, tarp market, corner kiosk
  - industry: lean-to workshop, scrap yard
  - big houses: walled compound
- **Skyline:** no supertalls (its height limit); its landmark is a market hall under a water tower
- **Street kit:** none yet (the plain street)
- **Night:** the city's room-by-room lamps
- **Malls:** 0.5 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** yes

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** A height limit of 12 m: no supertalls. Instead the story gets one big landmark of its own (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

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
