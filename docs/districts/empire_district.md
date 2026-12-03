# Empire District

The design doc of the Empire District, the New York story. It replaced Foundry Row on 2026-12-02
(Harvey, 2026-12-01: "lets replace foundtry row with a more nyc themed one"; name "Empire District";
"its a lot of people and shops and buildings and stuff so probably not factories anymore"). The Facts
block is written from the story table (`crates/nd_sim/src/story_defs.rs`, the one place a story is
defined) and checked by the doc guard `story_docs_match_the_table`
(`crates/nd_procgen/src/buildings/story_docs.rs`); change the table, then run
`ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` to rewrite it. Everything below the Facts block
is written by hand.

<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->
## Facts (from the story table)

- **Key:** `empire_district`
- **Pitch (in game):** Brownstones and stoops, walk-ups with fire escapes, a bodega on every corner and Deco towers over the grid. A lot of people, a lot of shops, no factories. Rent-stabilised flats keep some rents down; towers must buy their neighbours' air rights.
- **Architecture:** Empire
- **Homes look:** Empire
- **Shops look:** Empire
- **Industry sub-zone:** none (industry by the ground)
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** rent support 10%
- **Air rights:** on (a supertall must buy its neighbours' air rights)
- **Builds:**
  - homes: brownstone row, walk-up with fire escapes, pre-war apartment block, cast-iron loft, Art Deco setback tower, warehouse loft
  - shops and offices: cast-iron loft, Art Deco setback tower, corner bodega, walk-up with fire escapes, pre-war apartment block
  - nights out: cast-iron loft, walk-up with fire escapes, corner bodega
  - industry: as anywhere in the city
  - big houses: brownstone row
- **Skyline:** supertalls of its own: Art Deco spire, slab setback tower, pencil tower
- **Street kit:** cobra-head sodium lamps 24-30 m apart (3% dead), no wires, hydrants, newspaper boxes, rubbish bags, steam stacks and yellow cabs at the kerb, no gate
- **Night:** windows keep the look's own colours
- **Malls:** 0.6 x as readily as with no story
- **Nightlife lean:** no
- **Self-built homes (the Stacks may stand on any block):** no

<!-- doc-guard: story facts end -->

## The sheet

**Pitch.** Brownstones and stoops, walk-ups with fire escapes, a bodega on every corner and Deco
towers over the grid. A lot of people, a lot of shops, no factories.

- **Architecture.** The Empire look (`crates/nd_procgen/src/buildings/empire.rs`), seven styles of its
  own: the brownstone row (sandstone houses behind an areaway, a high stoop with iron rails up to the
  parlour door, stone window hoods, a bracketed cornice), the walk-up (four to seven storeys of brick,
  a zigzag fire escape down the front, shops with awnings under, a water tower), the cast-iron loft
  (a painted iron front of columns and arched bays over plate-glass shops, a heavy cornice), the
  pre-war apartment block (two storeys of limestone, a brick shaft, a limestone top storey, a
  doorman's canopy out to the kerb, the water tower in a brick tank house), the Art Deco setback tower
  (three or four chamfered tiers stepping back, dark spandrel strips between piers, a lit stepped
  crown and a mast, a bronze lobby), the corner bodega or deli (the lit shop under a bright awning
  with its name, OPEN 24 HRS and LOTTO signs, fruit and flowers out front, flats over) and the chrome
  diner (a stainless railcar with a coloured stripe, a neon DINER sign and a pole sign). From Brick &
  Steel it keeps the warehouse loft (low homes), ghost signs, fire escapes and the water towers.
- **What it left behind.** The works, foundry, gas works and saw-tooth factories, the union hall and
  the corner pub. They stay in the game as the Brick & Steel look, which a custom district can still
  pick (the demo city's works district "Eastworks" is one).
- **Materials and colours.** Brownstone in four browns; red, dark red, brown and buff brick;
  limestone; cast iron painted cream, grey, sage, ochre or white; black iron rails. Warm windows.
  Bodega neon in red, white, yellow and green; awnings in red, green, yellow and blue.
- **Heights.** At least three storeys where the block allows (brownstones three to five, walk-ups
  four to seven); pre-war blocks six to eighteen; Deco setback towers eight and up, a floor over the
  block. Its supertalls and the air-rights rule are below.
- **Streets.** Its own street kit: cobra-head lamps, fresh paint, pale paving and street trees; fire
  hydrants, newspaper boxes and rubbish bags at the kerb; orange-and-white steam stacks over the
  manholes, puffing steam (`crates/nd_app/src/render/street_steam.rs`); yellow cabs pulled in at the
  kerb. Subway entrances are the city's metro entrances, wherever the player builds the metro.
- **People and rules.** Rent support 10% (rent-stabilised flats). Air rights on: a supertall here must
  buy its neighbours' air rights before it rises (density.md, answer 7). No pollution levy.
- **Sim effects.** No industry: industrial land in the district builds makers' shops and offices
  instead of works (`World::industry_allowed`, `build_on_named`); a forced industrial trade is refused
  and no works is rebuilt there (`redevelop_with`). A Foundry Row district from an old save keeps its
  works standing as they were built (the daily facelift leaves them) until they come down. Shops lean to grocers and
  bakers (drawn as the bodega), diners (the chrome diner), pizza, offices, theatres, comedy, bars,
  clothes shops and bookshops (the small makers: garment showrooms, print shops). Malls 0.6 x. The
  brownstone streets lift the land a little (120 m, 0.04).
- **Real-world reference.** Manhattan and Brooklyn: Park Slope and Harlem brownstones, Lower East
  Side walk-ups, SoHo's cast-iron district, Upper West Side pre-war blocks, Midtown's 1930s towers.
  All names in the game are made up.
- **Old saves.** A district saved as Foundry Row (`story: Some(FoundryRow)`) loads as the Empire
  District (a serde alias): its looks become Empire's, its industry sub-zone goes, its pollution levy
  goes and air rights come on; every other dial the player set and its height limit stay. Its homes
  and shops take the new look over the next days (the facelift, a quarter a day); its works stand.

## Decided (2026-12-02)

- **Skyline.** No height limit: three supertall designs of its own (the Art Deco spire, a setback
  tower and a pencil tower), shared with no other story. See the Facts block.
- **City story.** It can be the whole city's story, picked at New Game (or Random). A city story's
  policies apply city-wide, so an Empire city has air rights and rent support everywhere and builds
  no new works outside districts that allow them (its industrial land builds shops). The New Game
  screen warns about this, and Random never picks it.
