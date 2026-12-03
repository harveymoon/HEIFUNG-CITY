# Afterglow Mile

The design doc of the Afterglow Mile district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `afterglow_mile`
- **Pitch (in game):** The strip that never sleeps: karaoke towers, signs over every door, a late licence and a levy on every round to pay for the street cleaners.
- **Architecture:** Neon strip
- **Homes look:** none of its own (homes as anywhere)
- **Shops look:** Neon strip
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** noise & alcohol levy 8%, late licence on
- **Air rights:** off
- **Builds:**
  - homes: flats over bars, sign-covered venue tower, neon tower
  - shops and offices: sign-covered venue tower, karaoke tower, neon tower, flats over bars
  - nights out: sign-covered venue tower, karaoke tower
  - industry: as anywhere in the city
- **Skyline:** supertalls of its own: needle tower, ring-stack tower, screen slab
- **Street kit:** twin lantern lamps 18-22 m apart (0% dead), festoons across the street, lit sign boards and vending machines, a neon arch
- **Night:** windows keep the look's own colours, its own sign colours, its own window colours, its own awnings
- **Malls:** 1.3 x as readily as with no story
- **Nightlife lean:** yes (commercial land leans to leisure)
- **Self-built homes (the Stacks may stand on any block):** no

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** No height limit: three supertall designs of its own, shared with no other story (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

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
