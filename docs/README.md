# Docs index

Where to look. One line each; newest facts win over older notes.

## In the repo root
- `CLAUDE.md`: rules and how-tos for agents (build, test, run a test instance, never touch Harvey's game).
- `README.md`: the public front page: what the game is, how to build and play, the crates.
- `todo.md`: open work only, sorted by area; "Round 16 sweep" (what is really open from rounds 13-15), "Agents running" and "Follow-ups noted in agent reports (not started)" near the middle.

## Living docs (`docs/`)
- `DESIGN.md`: the design doc: every system, how it works and where its code is (long: search it, don't read it whole).
- `REMOTE.md`: the remote control API: transport, every command and its fields. Doc guard [r16-docs]: the test `remote_md_documents_every_command_and_alias` (`crates/nd_app/src/remote/dispatch.rs`) fails when a command or alias in `help` is missing here.
- `districts/`: [r25-stories] one design doc per district story (`<key>.md`) and an index; each Facts block is written from the story table `crates/nd_sim/src/story_defs.rs` and guarded by `story_docs_match_the_table`.
- `density.md`: [r42-density] posts from floor area, podium towers on expensive busy land, shops in walking reach, paved courts, with the measurements; [r25-dense] land value, class and density as separate things: the block count (people living on each 64 m block), dense full cheap blocks that stay cheap, no net loss of homes, split apartments and rooftop floors, where the Stacks may stand, towers near towers, holdouts, air rights; the calibration against main.
- `housing_estates.md`: [r46-estates] copy-paste housing estates: where and how many, one design for every block, the garden, the gate, phases, homes sold off the plan, sites that stop, stand empty and are saved; what the player sees.
- `redevelopment_pressure.md`: [r25-tall] how fast real cities rebuild low buildings on dear land (sources and rates), the land market's redevelopment pressure, the site a tower needs and its ring, and the rule that nothing bottom-tier is built on dear land.
- `catalogue.md`: the goods and business catalogue (`crates/nd_sim/src/catalogue.rs`): every good and kind of business (a generated list, guarded by `catalogue_md_lists_every_good_and_kind`; `ND_BLESS_DOCS=1` rewrites it), where each fact lives, how to add a good or a kind, the building materials and bills.
- `NAVIGATION.md`: camera controls for mouse, laptop, keyboard and remote desktop, and the `nav` command.
- `AI_COMMITTEE.md`: the mayor's AI committee, model voices for citizens, Talk and Ask, and the LLM backends.
- `rendering_detail.md`: how close-up detail is drawn: the shared distance bands, the shared prop library, who owns washing and clutter, every detail pass; [r42-look] each building's coat (what reads from far off), dusk and night.
- `STYLE_REFERENCE.md`: the building style guide drawn from Harvey's inspiration renders (Hong Kong and cyberpunk families).
- `playtest/photo_report_<date>.md`: the cleanup round's photographer report (broken / wrong / unrealistic / polish).
  - `playtest/photo_report_2026-11-20.md` (round 12, 17 findings, all worked in round 15) and `playtest/photo_report_2026-11-22.md` (round 13, 12 findings, all worked in round 14).
  - `playtest/photo_report_2026-11-24.md` (round 16, 14 findings for round 17; the tour PDF and the beautiful shots are in `O:/projects/Heifung_District/shots/r16-photographer/`).
  - `playtest/photo_report_2026-11-27.md` (round 19, the close-up realism pass: stairs, textures, parks; P1-P13 fixed, PH1-PH7 filed; before/after pairs and the tour PDF in `Q:/BUILD_CACHE/Heifung_District/shots/r19-photo/`).
  - `playtest/photo_report_2026-11-28.md` (round 20, the detail pass: windows set into the wall, copings, gutters, base courses, lamps, crowns; D1-D7 fixed, PD1-PD14 filed; GPU frame time method and the LOD/meshlet notes; pairs and the tour PDF in `Q:/BUILD_CACHE/Heifung_District/shots/r20-photo/`).
  - `playtest/photo_report_2026-11-29.md` (round 22, a cleanup round: ground grading worst (ramp embankments, hillside pads, PH22-1..8 filed); capsule slot portholes, heptagon patches and hot spots fixed; tour PDF in `Q:/BUILD_CACHE/Heifung_District/shots/r22-photo/tour.pdf`).
- `playtest/leftovers_sweep_<date>.md`: the cleanup round's sweep of agents' LEFT notes and the shallow-systems audit (CLOSED / FIXED / FILE / DROP per note). Round 16's sweep is the "Round 16 sweep" section of `todo.md` itself.
- `playtest/trip_review_2026-11-21.md`: the trip review (following people and bikes; its open items are in `todo.md`).
- `playtest/flags_2026-10-15.md`: Harvey's flags K1-K52, still referenced by the open "J. Flags" section of `todo.md`.
- `review/save_determinism_wip.patch`: unfinished save-determinism work, referenced by `todo.md` and `crates/nd_sim/tests/determinism.rs`.
- `plans/`: plans written before a big change (map size, real terrain, freight terminals, realism gaps); what was built is in `DESIGN.md`.
- `scale/`: how big things are drawn against the real ones, by family (buildings, street, vehicles, people, nature, and across them).
- `reference/` (not in git): Harvey's reference material; leave it where it is.

## Elsewhere
- `tools/mcp/README.md`: the MCP server that wraps the remote API.
- `tools/todo_split.py`: [r28-hygiene] moves finished `todo.md` items (checked, no open part) word for word to `docs/todo_done/todo_done_<date>.md` (`python tools/todo_split.py [--dry-run]`; see its docstring). Open and half-done items stay.

## Archive (`docs/todo_done/`, `docs/archive/`): history, not instructions
- `todo_done/todo_done_<date>.md`: finished `todo.md` items moved by `tools/todo_split.py` (from 2026-12-04, r28-hygiene).
- `todo_done_2026-11-21.md`: every finished `todo.md` item, verbatim, under its old heading (up to round 12 by r13-docs; rounds 13-15 appended by r16-docs).
- `IDEAS_2026-10.md`: the first ideas backlog (October 2026); new ideas go to `todo.md` "Extras".
- `reviews/`: the October code reviews (`REVIEW.md`, `REVIEW2.md`, per-crate notes); all findings fixed or filed.
- `playtest/`: October playtest lists, flag dumps and the transit ridership note; all folded into `todo.md` long ago.
- `qa/`: October road-structure QA reports with before/after screenshots.

Old names: the game was Neon District / District 2040, so archived notes use those names, `neon_district.exe`
and `O:/nd_targets/...` paths. Today: HEIFUNG://CITY, `heifung_city.exe`, work files under `O:/projects/Heifung_District`.
