# Neo Tokyo Heights

The design doc of the Neo Tokyo Heights district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `neo_tokyo_heights`
- **Pitch (in game):** Glass towers for the rich over a hectic street: sky bridges, rooftop pools, neon at their feet. Shops pay a luxury rate; the street runs late.
- **Architecture:** Skyline Luxe
- **Homes look:** Skyline Luxe
- **Shops look:** Skyline Luxe
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** late licence on, business rate 3%
- **Air rights:** off
- **Builds:**
  - homes: glass residence tower, rooftop pool tower, twin towers with a sky bridge, helipad tower
  - shops and offices: boutique row, vertical mall, helipad tower
  - nights out: vertical mall, boutique row
  - industry: as anywhere in the city
  - big houses: sky villa
- **Skyline:** supertalls of its own: bundled tubes, twin towers on a sky bridge, antenna tower
- **Street kit:** none yet (the plain street)
- **Night:** windows keep the look's own colours
- **Malls:** 1.3 x as readily as with no story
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
