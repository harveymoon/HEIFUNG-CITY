# District stories

One design doc per district story. Each story is one row of the story table,
`crates/nd_sim/src/story_defs.rs` (`StoryDef`): its name and pitch, looks and styles, height limit,
policies, street kit, night palette, skyline and gameplay factors. The code reads the table, not the
story's name. Each doc's Facts block is written from the table and checked by the doc guard
`story_docs_match_the_table` (`ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` rewrites them).

The review these sheets come from: `docs/review/district_stories_2026-11-30.md`.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
| Story | Key | Architecture | Height limit | Doc |
|---|---|---|---|---|
| Capsule | `capsule` | Capsule | none | [capsule.md](capsule.md) |
| Eco Village | `eco_village` | Solarpunk Green | 40 m | [eco_village.md](eco_village.md) |
| The Walled Quarter | `walled_quarter` | Kowloon stacks | none | [walled_quarter.md](walled_quarter.md) |
| Afterglow Mile | `afterglow_mile` | Neon strip | none | [afterglow_mile.md](afterglow_mile.md) |
| Founders' Campus | `founders_campus` | Glass Campus | none | [founders_campus.md](founders_campus.md) |
| Old Town Charter | `old_town_charter` | Old Stone | 24 m | [old_town_charter.md](old_town_charter.md) |
| Quiet Acres | `quiet_acres` | Garden Suburb | 18 m | [quiet_acres.md](quiet_acres.md) |
| The Promenade | `promenade` | Harbour Pastel | 60 m | [promenade.md](promenade.md) |
| Empire District | `empire_district` | Empire | none | [empire_district.md](empire_district.md) |
| Lantern Lanes | `lantern_lanes` | Lantern Alley | none | [lantern_lanes.md](lantern_lanes.md) |
| Riverbank Shantytown | `shantytown` | Patchwork | 12 m | [shantytown.md](shantytown.md) |
| Neo Tokyo Heights | `neo_tokyo_heights` | Skyline Luxe | none | [neo_tokyo_heights.md](neo_tokyo_heights.md) |

<!-- doc-guard: story facts end -->

## The city story (what spreads city-wide and what does not)

[r25-stories fix pass, 2026-12-02] A city story is the district with id 0 that holds every cell no
painted district holds (`Districts::city`, read through `Districts::story_at`). Harvey's decisions
(c) and (d) spread its height limit and its policies over the whole city; with them go its looks,
styles, street kit, skyline or landmark and its gameplay factors (malls, the nightlife lean,
self-built homes, the industry policy). Two rules hold only in districts the player paints, never city-wide:

- **The Historic freeze** (`World::district_frozen` reads painted districts only). An Old Town city
  story builds in the Old Stone look under its 24 m limit, but tier upgrades, malls' rebuilds, corps,
  campuses and merged tower sites go on as in a plain city.
- **An industry sub-zone** (`World::industry_bias_at` reads painted districts only). An Eco Village
  city story does not turn every works in the city into a farm.

**Cautions.** `Story::city_cautions` lists what a city story does to the whole city that the player
must know before starting: a height limit (no towers anywhere), light industry only (the Empire
District: warehouses, food, makers, studios; no refineries, mines, smelters, farms or big mills
anywhere; r25-empireind), no malls (Old Town). The New Game
Story step, its Review, the District tool's City story row and the old-save offer show them in
warning colour.

**Random** picks only among the stories with no cautions (`Story::random_pool`: Capsule, The Walled
Quarter, Afterglow Mile, Founders' Campus, Lantern Lanes, Neo Tokyo Heights), by a hash of the land's
seed and the city's name; the Review names the story it settles on before Start.

**Plain land keeps the neutral skyline.** Land with no story (no painted district and no city
story, as every save from before) picks its supertalls from the four first forms (Art Deco spire,
bundled tubes, twist, needle: `TowerDesign::NEUTRAL`), as it always has, so old cities keep their
look. Those four are also the Empire District's, Neo Tokyo Heights', Founders' Campus' and Afterglow
Mile's first forms: "no style shared" holds between stories, and plain land is not a story. If
Harvey wants plain land to have forms of its own, that is a filed follow-up in `todo.md`.

**Old Foundry Row districts** load as the Empire District (`#[serde(alias = "FoundryRow")]`, then
`Districts::adopt_stories`): its looks, no pollution levy, air rights on; every other dial the player
set and the height limit are kept. [r25-empireind] Its heavy works are turned into shops by their
owners, a few a day; its light works stay, take the Empire look and grow like any works.
