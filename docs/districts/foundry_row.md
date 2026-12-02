# Foundry Row

The design doc of the Foundry Row district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `foundry_row`
- **Pitch (in game):** Brick, steel and furnace glow: the works and the rows of workers' homes beside them. A pollution levy pays for the filters; key workers get rent support.
- **Architecture:** Brick & Steel
- **Homes look:** Brick & Steel
- **Shops look:** Brick & Steel
- **Industry sub-zone:** manufacturing
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** rent support 10%, pollution levy 5%
- **Air rights:** off
- **Builds:**
  - homes: warehouse loft, brick worker row, mill lofts
  - shops and offices: brick workshop, warehouse loft, corner pub, union hall, mill lofts
  - nights out: corner pub, union hall, brick workshop
  - industry: saw-tooth factory, foundry, gas works
- **Street kit:** none yet (the plain street)
- **Night:** windows keep the look's own colours
- **Malls:** 0.8 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** no

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** No height limit: three supertall designs of its own, shared with no other story (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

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
