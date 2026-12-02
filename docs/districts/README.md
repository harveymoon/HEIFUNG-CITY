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
