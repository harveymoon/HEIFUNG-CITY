# The Promenade

The design doc of the The Promenade district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `promenade`
- **Pitch (in game):** The harbour front made over for visitors: hotels first, shops for strollers, planted terraces. A bed levy pays for the boardwalk.
- **Architecture:** Harbour Pastel
- **Homes look:** Harbour Pastel
- **Shops look:** Harbour Pastel
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** 60 m
- **Policies to start with:** bed levy 5%
- **Air rights:** off
- **Builds:**
  - homes: pastel terrace, converted boathouses, lighthouse corner block
  - shops and offices: striped-awning arcade, boardwalk café, boutique hotel, seafood shack
  - nights out: boardwalk café, seafood shack, striped-awning arcade
  - industry: net sheds, fish market hall
  - big houses: pastel waterfront villa
- **Skyline:** no supertalls (its height limit); its landmark is a lighthouse hotel
- **Street kit:** none yet (the plain street)
- **Night:** the city's room-by-room lamps
- **Malls:** 1.0 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** no

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** A height limit of 60 m: no supertalls. Instead the story gets one big landmark of its own (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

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
