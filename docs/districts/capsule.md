# Capsule

The design doc of the Capsule district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `capsule`
- **Pitch (in game):** An eccentric inventor won this land in a grant and swore to build the future on it, domes and all, after the ship that came down in the hills. Only high tech opens here; start-ups get rate relief.
- **Architecture:** Capsule
- **Homes look:** Capsule
- **Shops look:** Capsule
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** business rate 3% relief
- **Air rights:** off
- **Builds:**
  - homes: dome house, capsule tower, saucer house, stilt dome, stilt tower, saucer stack, twin domes, dome with pods
  - shops and offices: dome hall, dome campus, saucer stack, capsule tower, twin domes, stilt dome, stilt tower
  - nights out: dome hall, saucer stack, stilt dome, twin domes
  - industry: as anywhere in the city
- **Skyline:** supertalls of its own: pod tower, saucer spire, bubble stack
- **Street kit:** none yet (the plain street)
- **Night:** windows keep the look's own colours
- **Malls:** 0.5 x as readily as with no story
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
