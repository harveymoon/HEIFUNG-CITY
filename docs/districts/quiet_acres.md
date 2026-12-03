# Quiet Acres

The design doc of the Quiet Acres district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `quiet_acres`
- **Pitch (in game):** Front gardens, cul-de-sacs, porch lights and dark streets. Low houses only, and venues pay a noise levy to keep the nights quiet.
- **Architecture:** Garden Suburb
- **Homes look:** Garden suburb
- **Shops look:** Garden suburb
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** 18 m
- **Policies to start with:** noise & alcohol levy 10%
- **Air rights:** off
- **Builds:**
  - homes: garden house, bungalow, cul-de-sac
  - shops and offices: shopping parade, corner cafe, garden centre
  - nights out: as anywhere in the city
  - industry: as anywhere in the city
  - big houses: garden manor
- **Skyline:** no supertalls (its height limit); its landmark is a park glasshouse
- **Street kit:** none yet (the plain street)
- **Night:** the city's room-by-room lamps
- **Malls:** 1.6 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** no

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** A height limit of 18 m: no supertalls. Instead the story gets one big landmark of its own (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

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
