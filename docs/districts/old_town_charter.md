# Old Town Charter

The design doc of the Old Town Charter district story. The Facts block is written from the story table
(`crates/nd_sim/src/story_defs.rs`, the one place a story is defined) and checked by the doc guard
`story_docs_match_the_table` (`crates/nd_procgen/src/buildings/story_docs.rs`); change the table,
then run `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the
Facts block is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `old_town_charter`
- **Pitch (in game):** The old town's charter freezes what stands: no towers, no redevelopment, just repairs. Owners get heritage grants; visitors pay a small bed levy.
- **Architecture:** Old Stone
- **Homes look:** none of its own (homes as anywhere)
- **Shops look:** none of its own (shops as anywhere)
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** all industry
- **Historic freeze:** yes
- **Height limit:** 24 m
- **Policies to start with:** heritage grant $40/building/day, bed levy 5%
- **Air rights:** off
- **Builds:**
  - homes: gabled row, stone house, courtyard house
  - shops and offices: market arcade, gabled row, guild hall, courtyard house, old inn, clock tower
  - nights out: old inn, guild hall, clock tower, market arcade
  - industry: cobbled yard, tannery, old mill
  - big houses: stone manor
- **Skyline:** no supertalls (its height limit); its landmark is the town hall and its clock tower
- **Street kit:** none yet (the plain street)
- **Night:** the city's room-by-room lamps
- **Malls:** 0.0 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** no

<!-- doc-guard: story facts end -->

## Decided since the review (2026-12-02)

- **Skyline.** A height limit of 24 m: no supertalls. Instead the story gets one big landmark of its own (Harvey 2026-12-02). See the Facts block for which.
- **City story.** It can be the whole city's story, picked at New Game (or Random): the city builds in it
  wherever no district says otherwise. A city story's height limit and policies apply city-wide.
  [fix pass] As the city story it spreads its Old Stone look, its 24 m limit, its policies and its
  no-malls factor, but not its Historic freeze: that holds only in districts painted with it. The
  New Game screen warns about the limit and the malls, and Random never picks it.
- **One place.** Its looks, styles, height limit, policies, street kit, night palette, skyline and
  gameplay factors are its row in the story table.

## The sheet (from the review of 2026-11-30, section 3)

**Pitch.** A charter freezes what stands: no towers, no redevelopment, only repairs. Heritage grants for owners, a small bed levy on visitors.

- **Architecture.** The "Old Stone" look: stone house, gabled row, courtyard house, market arcade, old inn, guild hall, clock tower, cobbled yard, tannery, old mill, stone manor. 11 styles of its own. The only pre-industrial architecture in the game.
- **Materials and colours.** Aged limestone and sandstone, cream and ochre limewash, black oak framing, clay tile and slate roofs. Jettied storeys, stepped gables, leaded windows, arched gateways.
- **Heights.** 4 floors at most; height limit 24 m. Low and tight.
- **Streets and props.** On the lots: gas lanterns by doors and on cast-iron posts, cobbled yards.
- **Signs and light.** Fewer signs, in amber and cream. Candle-warm windows, gas lanterns, lit stained glass and clock dials.
- **People and rules.** Heritage grant $40 a day to each privately owned building; bed levy 5% on hotel nights.
- **Sim effects.** Frozen: no upgrades, no decay of tier, no redevelopment. Buildings wear 30% more slowly. Lifts land value within 120 m. The strongest pull on visitors of any story. No malls at all.
- **In the test.** 152 of 163 in look. Strong and readable at every distance.
- **Unique.** The freeze, the heritage grant, zero malls, the strongest visitor pull.
- **Shares.** The Promenade (the same 5% bed levy, gabled rows, fine dining). Foundry Row (brick tint, amber windows). From high above it shares "low red roofs" with Quiet Acres and The Promenade. Close up it is its own.
- **Real-world reference.** Northern European medieval old towns: York's Shambles; Hanseatic towns with stepped gables (Luebeck, Tallinn).
- **Problems seen.** Four styles carry it (gabled row 66, stone house 35, courtyard house 23, market arcade 13). The guild hall, clock tower, inn and manor hardly appeared (2 guild halls). The wide modern roads with turn arrows fight the old-town feel. Harvey has never used it.
- **A trap in the rules.** The story never restyles standing buildings and also blocks redevelopment. Painted over a built-up area it shows no Old Stone at all; only empty lots get it. The test district was painted on empty land, which is why it looks good.

Proposals:

- **[L]** Street kit: cobbles or setts, narrow carriageway, no painted arrows, heritage lamp posts, bollards. This is the single biggest gain for this story.
- **[M]** A landmark per district: one clock tower or guild hall on a market square, placed for sure, not left to chance.
- **[S]** Raise the weights of the inn, guild hall and clock tower.
- **[M]** When set on a built-up area, restyle what stands once (slowly), then freeze. Or warn the player in the tool.
- **[S]** Give it a different visitor levy from The Promenade (for example a day-visitor charge), so the two do not share the same dial.
- **[M]** Street life: market days on the arcade, visitors on foot in groups.
