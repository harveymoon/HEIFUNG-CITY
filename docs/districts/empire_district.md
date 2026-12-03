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
- **Pitch (in game):** Brownstones and stoops, walk-ups with fire escapes, a bodega on every corner and Deco towers over the grid. A lot of people, a lot of shops; on the industrial land warehouses, food plants and makers' lofts, no heavy industry. Rent-stabilised flats keep some rents down; towers must buy their neighbours' air rights.
- **Architecture:** Empire
- **Homes look:** Empire
- **Shops look:** Empire
- **Industry sub-zone:** none (industry by the ground)
- **Industry allowed:** light industry only: warehouses, food, makers, studios; no heavy industry
- **Historic freeze:** no
- **Height limit:** none
- **Policies to start with:** rent support 10%
- **Air rights:** on (a supertall must buy its neighbours' air rights)
- **Builds:**
  - homes: brownstone row, walk-up with fire escapes, pre-war apartment block, cast-iron loft, Art Deco setback tower, warehouse loft
  - shops and offices: cast-iron loft, Art Deco setback tower, corner bodega, walk-up with fire escapes, pre-war apartment block
  - nights out: cast-iron loft, walk-up with fire escapes, corner bodega
  - industry: brick warehouse with loading dock, studio block, cast-iron loft, warehouse loft, brick workshop, food market hall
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
towers over the grid. A lot of people, a lot of shops; on the land zoned for it, New York's light
industry (warehouses, food, makers, studios), no heavy industry.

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
- **Its industry (r25-empireind).** Three works of its own, drawn in the Empire look
  (`empire.rs`, end of file): the brick warehouse with its loading dock (a concrete dock along the
  front, roll-up doors under a steel canopy, pallets, steel windows above, a painted name band, a
  ghost sign, the water tower), the food market hall (a long brick hall under a glass clerestory,
  a deep canopy over the loading bays, crates, a lit MARKET sign, bays lit through the night) and the
  studio block (a tall blank sound stage with STAGE n painted on it, an elephant door, roof plant, a
  brick office wing, a lit STUDIOS sign). Makers work in the cast-iron lofts and in Brick & Steel's
  brick workshops and warehouse lofts. Trade by trade (`choose::empire_works`): fabs and garment
  makers in lofts and workshops; assembly and drug makers in the studio block or a loft; container
  yards behind a loading dock (now and then the open yard); food plants and the fish trades in the
  market hall or a warehouse. Truck lots, tow yards, breweries, the batching plant and the town's own
  trades (mechanic, builders' merchant, scrap yard, trash company) keep their own looks.
- **What it left behind.** The foundry, gas works and saw-tooth factories, the union hall and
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
- **Sim effects.** Light industry only (the industry policy `Light`, below): industrial land in the
  district builds light works as anywhere, never a heavy one (`World::trade_allowed`). A heavy works
  standing there (an old Foundry Row's foundry) is turned into shops by its owner, a few a day
  (`convert_empire_works`); light works stay and grow like any works. Shops lean to grocers and
  bakers (drawn as the bodega), diners (the chrome diner), pizza, offices, theatres, comedy, bars,
  clothes shops and bookshops (the small makers: garment showrooms, print shops). Malls 0.6 x. The
  brownstone streets lift the land a little (120 m, 0.04).
- **Real-world reference.** Manhattan and Brooklyn: Park Slope and Harlem brownstones, Lower East
  Side walk-ups, SoHo's cast-iron district, Upper West Side pre-war blocks, Midtown's 1930s towers.
  All names in the game are made up.
- **Old saves.** A district saved as Foundry Row (`story: Some(FoundryRow)`) loads as the Empire
  District (a serde alias): its looks become Empire's, its industry sub-zone goes, its pollution levy
  goes and air rights come on; every other dial the player set and its height limit stay. Its homes,
  shops and light works take the new look over the next days (the facelift, a quarter a day); its
  heavy works stand in Brick & Steel until their owners turn them into shops.

## Industry: light only (r25-empireind, 2026-12-02)

Harvey asked what New York's industrial areas really do today. The answer: the outer-borough
waterfront Industrial Business Zones hold last-mile and distribution warehouses (Red Hook, Sunset
Park, the Bronx), food wholesale and processing (Hunts Point, bakeries, breweries), small makers and
light manufacturing (Brooklyn Navy Yard, Industry City), film and TV studios, bus and subway depots,
waste transfer and recycling, concrete and builders' supply, auto repair and power plants. Heavy
industry (steel, big foundries, refineries, big factories) is gone; Manhattan's lofts became homes
and offices; some waterfront industrial land was rezoned for homes. Harvey: "Ya let's do that".

So the story table's industry factor is a policy (`IndustryPolicy` in `story_defs.rs`): `All` (every
other story, as before) or `Light` (the Empire District). "None" was dropped: no story needs it.
Every path that opens, moves, grows, retools or rebuilds a business asks `World::trade_allowed(lot,
kind)` (or `trade_fits`, which also keeps the fish trades on the water under Light): the pick on new
industrial land (`light_trade_for`, below), forced
openings (`build_on_named`), pressures (`lot_fit`, `retool_for_chain`), corps (`corp_build_on`),
relocation (`relocation_lot`), works growing into the plots next door (`plots_next_to`), rebuilds and
reopenings (`allowed_or_light`), the drawn industry area (`set_industry_bias`) and the district's
retooling, container yards (`convert_to_storage_yard`). `works_barred` (a heavy works where it may
not stand, or an empty works shell there) keeps every deal off it and lets the owner convert it.

Every industry business, with the call (`IndustryPolicy::light_trade`):

| Industry kind | Business | Light? | Why |
|---|---|---|---|
| Farming | vertical farm | yes | the game's indoor or rooftop greenhouse farm (Gotham Greens) |
| Farming | protein vats | yes | an indoor food plant |
| Farming | mill (flour) | yes | food processing, a food plant |
| Farming | brewery, distillery, bottler | yes | Brooklyn's breweries and distilleries, drinks plants |
| Farming | grain farm, dairy, cow farm, chicken farm | no | open fields and livestock |
| Farming | slaughterhouse | no | heavy food processing with its livestock |
| Oil extraction | oil well | no | heavy |
| Refinery | refinery, chemical works | no | heavy |
| Manufacturing | parts fab | yes | small makers and fabs (Navy Yard, Industry City) |
| Manufacturing | garment workshop | yes | the garment makers |
| Manufacturing | saw mill, textile mill | no | big mills |
| Logistics | container yard | yes | warehouses and last-mile depots (Red Hook, Sunset Park) |
| Logistics | truck and bus lot | yes | depots |
| Logistics | tow yard | yes | auto trades |
| Logistics | trash company | yes | waste transfer |
| Fishing | fishery, fish plant, gutting, fish-stick factory | yes | the fish market and food plants on the water (Hunts Point, Fulton) |
| Tech | assembly, drug maker | yes | clean light industry |
| Mining | concrete batching plant | yes | concrete and builders' supply on the waterfront |
| Mining | strip mine, quarry, cement works | no | heavy |
| Smelting | smelter and foundry | no | heavy |
| Factory farming | feedlot | no | heavy |

Trades that are not industry (the mechanic, the builders' merchant, the contractor, the scrap yard,
the freight forwarder, the cargo hub, parking, taxis, art studios, the fish market shop) are always
allowed. The game has no film studio trade: the studio block is the look of the clean-tech trades.

**The pick follows demand (fix pass after review, 2026-12-02).** The first version zeroed the barred
kinds' weights and let the ground pick among what was left. In a new Empire city every industrial lot
then went up in the first days, before any works had a market reading, piled onto a few trades
(clean tech, fishing, logistics). By day 15, 73 of 154 works had closed: 18 assembly halls with
unsold electronics, fisheries six blocks from the water with unsold fish, container yards and tow
yards with no work. So under Light a new works opens as a shop does (`World::kinds_viable`): only a
light trade the market would open now, a first one to try it or more of one that pays (cover at
least 1.05) and sells what it makes, weighted among those by the ground (`light_options`: the kind's
weight times the trade's share within the kind; a barred trade's share is dropped, not handed to
the others). The fish trades open only on a lot on the water (`trade_fits`). While the market wants
none of the light trades that fit a lot, the lot waits (the builders' round skips it, as a commercial
sub-zone waits), unless the player drew an industry area there (then its kind's light trades, as a
drawn area does anywhere). A player or a script building anyway gets the light trade doing best. When
a pick from another menu would be heavy or would not fit (a rebuild, growth, a reopening), it is
swapped the same way (`allowed_or_light`). The first version's mix tuning (farming at 0.3, logistics
at twice) is gone: it moved the glut onto the yards. All of this draws only where the policy is
Light, so every other city's stream is as before.

**Empty and shut works.** A shut heavy works converts sooner than a trading one, as before. An empty
works shell (no business at all) in the Empire District counts as barred too and converts sooner:
nothing trades in it, and the land's light trades open on vacant lots by demand. A shut light works
is not barred: it waits for the market as a shut works does anywhere (reopened, sold or demolished
when it runs down).

## Decided (2026-12-02)

- **Skyline.** No height limit: three supertall designs of its own (the Art Deco spire, a setback
  tower and a pencil tower), shared with no other story. See the Facts block.
- **City story.** It can be the whole city's story, picked at New Game (or Random). A city story's
  policies apply city-wide, so an Empire city has air rights and rent support everywhere and builds
  only light works (warehouses, food, makers, studios) on its industrial land, as the market wants
  them, no heavy ones. The New Game
  screen warns about this, and Random never picks it.
