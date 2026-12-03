# Founders' Campus

The design doc of the Founders' Campus district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `founders_campus`
- **Pitch (in game):** Two dropouts' garage became a campus, and the campus became a district. Glass offices and labs; the city pays part of students' and starters' rent.
- **Architecture:** Glass Campus
- **Homes look:** Glass Campus
- **Shops look:** Glass Campus
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** rent support 15%, business rate 2% relief
- **Air rights:** off
- **Builds:**
  - homes: student flats, co-living tower
  - shops and offices: glass lab, atrium office, shared quad, start-up sheds
  - nights out: shared quad, start-up sheds
  - industry: research lab, server hall, start-up sheds
  - big houses: glass pavilion house
- **Skyline:** supertalls of its own: twisting tower, diagrid bullet, slant-top tower
- **Street kit:** none yet (the plain street)
- **Night:** the city's room-by-room lamps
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
