# The Walled Quarter

The design doc of the The Walled Quarter district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `walled_quarter`
- **Pitch (in game):** Nobody planned it and nobody inspects it: flats stacked on flats, stalls in every stairwell, open all hours. Cheap to live in, cheap to trade in.
- **Architecture:** Kowloon stacks
- **Homes look:** Kowloon stacks
- **Shops look:** Night market
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** late licence on, business rate 2% relief
- **Air rights:** off
- **Builds:**
  - homes: fused perimeter block, the Stacks, walled block, megastructure, pencil tower
  - shops and offices: clinic and workshop row, night market, market hall
  - nights out: night market, clinic and workshop row, shack bar
  - industry: as anywhere in the city
- **Skyline:** supertalls of its own: megastack, spine cluster, concrete fortress
- **Street kit:** cobra-head sodium and bare tube lamps 25-40 m apart (25% dead), a tangle of overhead cables, alley clutter, a walled gate, worn wet ground
- **Night:** the city's room-by-room lamps
- **Malls:** 0.4 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** yes

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** No height limit: three supertall designs of its own, shared with no other story (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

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
