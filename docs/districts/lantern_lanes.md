# Lantern Lanes

The design doc of the Lantern Lanes district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `lantern_lanes`
- **Pitch (in game):** Paper lanterns over narrow lanes, stalls under tarps, kitchens open late. Stallholders pay a lower rate and the night market keeps going past midnight.
- **Architecture:** Lantern Alley
- **Homes look:** Lantern Alley
- **Shops look:** Lantern Alley
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** late licence on, business rate 2% relief
- **Air rights:** off
- **Builds:**
  - homes: lantern shophouses, alley walk-ups
  - shops and offices: lantern shophouses, stall rows, food court hall, tea house, lantern night market
  - nights out: lantern night market, tea house, stall rows, food court hall
  - industry: alley workshops, back-alley kitchens
- **Skyline:** supertalls of its own: pagoda tower, lantern tower, gate towers
- **Street kit:** none yet (the plain street)
- **Night:** the city's room-by-room lamps
- **Malls:** 0.3 x as readily as with no story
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

**Pitch.** Paper lanterns over narrow lanes, stalls under tarps, kitchens open late. Stallholders pay a lower rate.

- **Architecture.** The "Lantern" look: alley walk-ups, lantern shophouses, stall rows, food court hall, tea house, lantern night market, alley workshops, back-alley kitchens, courtyard shophouse compound. 9 styles of its own.
- **Materials and colours.** Stained render and faded tile in cream, jade, ochre and dusty pink. Dark red trim. Green-black and rust roof tiles. Red and green lacquer. Roller shutters, air-con units, laundry, tangled wires.
- **Heights.** 2 to 5 storeys. Dense and low.
- **Streets and props.** The lanterns are strung inside each lot (its alley, courtyard, market aisles), not across the public street.
- **Signs and light.** Signs nearly everywhere in red, amber and jade. Lantern light after dark (in code).
- **People and rules.** Late licence; business rate -2%. **Exactly the same as The Walled Quarter.**
- **Sim effects.** As the Walled Quarter: nightlife up, venues 2 hours later, a little mood lost each night, draws visitors. Its shops are missing from the list that makes visitors shop more.
- **In the test.** 171 of 182 in look. The street view is good: awnings and sign boards along the pavement.
- **Unique.** Paper lanterns, the tea house under stacked eaves, the gateway market, back-alley kitchens as industry.
- **Shares.** The Walled Quarter (policies, trades, sign colours, detail kit). Shantytown (tarp stalls look the same as its tarp market). From above it is mid-grey and mid-height and hard to tell from the Walled Quarter or the plain city.
- **Real-world reference.** Shophouse lanes with covered arcades (Penang, Singapore); the lantern-hung hill streets and night markets of Jiufen and Taipei.
- **Problems seen.** The lanterns barely show: none visible over the streets by day, faint strings at night. The lanes are not narrow. Two styles make up 145 of 182 buildings. One plain "McMansion" stands in the district. Harvey has never used it.
- **Code and pictures disagree.** The code gives lanterns a strong red-orange glow. In the pictures the story's name does not show, because the lanterns are small and inside the lots.

Proposals:

- **[M]** Lanterns you can see: strings of large red lanterns across the street front of every shophouse and across the gaps between buildings, lit strongly at night. This alone would give the story its day and night signature.
- **[L]** Street kit: narrow lanes with no kerb, lanterns across the carriageway, a painted gate at each end.
- **[S]** Different policies from the Walled Quarter. For example: a stallholder licence (very low rate for stalls and food only) and no rate relief for other shops.
- **[S]** Add its shops to the visitor-shopping list. Raise the weights of the tea house and the gateway market.
- **[M]** Make its stalls differ from the Shantytown's: red and green lacquer frames and lanterns here, raw poles and tarps there.
- **[S]** Give the plain mansion its compound style here (the look has one; it did not appear).
- **[M]** Street life: steam from kitchens, diners at tables in the lane, late crowds.
