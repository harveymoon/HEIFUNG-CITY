# Housing estates: one developer, one design, many buildings [r46-estates]

Harvey, 2026-12-21: "when I was in china, I saw many cookie cut buildings next to each other ...
developers buy a handful of plots and make the same exact looking building a bunch of times."

An estate is 4 to 12 of the same building on plots laid out anew side by side: a shared garden with a
path, benches and trees between the rows, a gate on the street with its name on it, shops along that
street, built a few blocks at a time by the city's own builders out of the money its homes bring in.
Nobody asks the player: it happens in the districts that build so, within limits, and it can go wrong.

(In the code "estate" is the land market: `estate.rs`, `world/estate/`. These are `housing`.)

| what | where |
| --- | --- |
| the limits, the plans, the record, the names, plots from a piece of a block | `nd_sim/src/housing.rs`, `housing/layout.rs`, `housing/names.rs` |
| finding ground | `nd_sim/src/world/housing/ground.rs` |
| one ground under all its plots | `nd_sim/src/landscape/grade.rs`, drawn by `nd_procgen/src/lot_ground.rs` |
| signing, clearing, laying out, phases | `nd_sim/src/world/housing/build.rs` |
| selling homes, the bank, sites that stop, the ways out | `nd_sim/src/world/housing/money.rs` |
| the five buildings, the garden, the gate, the shop row, the site fences | `nd_procgen/src/buildings/housing/` |
| one paint for a whole estate | `nd_procgen/src/buildings/{choose,coat}.rs` |
| the card | `nd_app/src/ui/inspector/housing.rs` |
| `housing` over the remote API | `nd_app/src/remote/housing.rs`, `docs/REMOTE.md` |

## Where and how many (Harvey's decisions)

`housing::custom` says it for every district look, in one place:

| look | most of the district's plots | buildings | all the very same |
| --- | --- | --- | --- |
| Kowloon | 25% | towers of 9 to 34 floors, slabs of 8 to 20 | always |
| Lantern | 25% | walk-ups of 5 to 7 | always |
| Skyline Luxe | 12% | glass and stone towers of 16 to 42 | always |
| Suburban, Garden | 25% | one house plan | one estate in four; else mirrored, another color, another porch |
| Empire (New York), Historic and all the others | none | | |

Skyline Luxe has them because luxury towers come in sets too, but at half the share: on those streets
every building wants to be noticed.

- At most 10% of the city's plots (`CITY_SHARE`), 4 to 12 buildings each.
- One going up at a time in a town under 9,000 people, two under 25,000, three in a bigger city
  (`going_up`). One that stands still or stands empty counts as going up, so failures cannot pile up
  (test `no_second_estate_beside_a_ruin`).
- None within 300 m of another of the same plan (`SAME_DESIGN_M`).
- Open ground first: where plots are zoned for homes in such a district, a developer looks at them
  before the day's next houses go up there (`World::housing_first_pick`). A street of old houses only on
  one night in ten while the town is short of homes, when the new homes pay for the old ones
  (`ground_pays`: building takes 72% of what a home is worth, the other 28% at most buys what is pulled
  down; the ground itself is paid for by whoever buys a home on it) and the people there have somewhere
  to go (`can_rehouse`); they get notice like everybody who is bought out. In hk_d40 that is four of the
  18 groups of old plots: some 15 to 21 tenements of 7 floors for 4 to 8 towers of 22 to 29.

## The same building, exactly

The design (`housing::Design`: seed, plan, look, tier, floors, size) is drawn once in a frame of its
own around the origin and set down on every plot, so the blocks are one mesh, moved and turned. Style and
coat are picked under the design's seed (`World::looks_seed`), once, and remembered in the save: the
estate is one building to `coat::pick`, against everything outside it. The far models are cut from the
same meshes. A block differs from the next in the number painted on it, the windows that are lit, its
laundry, its wear and grime, and its shops.

`every_block_of_an_estate_is_the_same_building` compares the meshes of all blocks of every plan, each
moved back to its own middle, before and after a save and a load.

Nothing changes one block by itself: `World::may` refuses to buy, raise or refit it, so `densify`, the
podiums and the tower developers pass it by.

## The ground

`layout::lay_out` reads the ground a developer could have (plots side by side, with the backland nobody
zoned between them) on a grid along each street front and looks for the most columns of buildings that
fit in one row or two around a garden 12 to 84 m deep: the square blocks a new town begins with, 124 m on
a side, hold eight towers. Someone who will not sell is built around. Where a large estate would only
break the limits, or the people on its ground would have nowhere to go, the developer looks for one of
half the size. All buildings face the way of the gate's street. Every plot has its front on the street its building looks at,
also at a corner where the side street is longer (`zoning::frontage_toward`), and a van gets in
(`World::estate_lot`, the rules every lot follows). `replat` makes the plots lots and parcels like any
others, painted in the master plan, so a rebuild of the zoning keeps them. Houses keep the plots there
are: a run of 4 to 12 along one street.

On a hillside every other lot is a flat floor at the height of its own street, held by walls. The plots of
an estate share one ground instead (`nd_sim/src/landscape/grade.rs`, `Ground::graded`): level under each
building, at the street's height along the streets, and stretched evenly between them like a skin, so the
lawns and paths of two plots meet at one height and no wall stands in the garden. The path and the drive
through the gate are level from side to side (`LevelWay`), so what two buildings differ in height is in the
planted banks beside them. It is worked out from the plots and streets whenever the ground is rebuilt,
never saved; a site where a bank would fall more than 70 in 100, or the garden's path or the way in more
than 22, is refused (`BANK`, `PATH`): two rows of towers fit on a hillside that climbs 5 in 100, not on
one of 6.
`Ground::floor` answers how high a lot is at a point, for every kind of lot; `lot_ground::set_on_floor`
cuts what is drawn flat (lawns, paths, drives) along the creases of that ground and sets it down, the
building itself stays upright and level.

A street laid across the garden takes its strip of the plots and leaves the blocks: a rebuild judges a
block by the ground its building covers (`World::housing_walls`, `zoning::trim_garden`), any other
building by its whole plot. The walk and the paths from the doors come out on the new street through
gaps in the wall. Only a street through a building's own walls pulls it down.

## The garden

One lawn for the whole estate, without a border along the inner lot lines (`housing::one_lawn`), a path
from the gate and around, trees along it, benches with a flower bed behind them, lamps. A garden with
room for it has a ball court beside the path (`Plot::court`), a deep one a grove. Every plot draws its own
part of all this, and what stands across a lot line is drawn by the plot its middle is on, so an estate
half built has half a garden. Lamp posts on any lot light the ground and the walls around them like the
street's own (`street_look::LotLamps`).

The gate goes up when the first phase stands and is there until the block beside it is gone, whatever
goes up next to it: the fence of a building site leaves its opening free (`HousingEstate::gateway`; the
block just left of it, the `gatekeeper`, draws it). `Gate` says what is kept clear before it: no curb
space lies across the opening (`kerb_clear`), and lamps, poles, street trees, benches, trash and bike
racks that make room for each other stand 3 m to the side of it (`render/streets.rs gate_strips`). What
the homes leave outside (bikes, grills, chairs) keeps off the drive and the garden path
(`HousingEstate::ways`, asked by `nd_procgen::yards::spots`).

New walls are clean: they do not wear the marks of the houses that stood there before
(`lot_memory::ghost_traces`), and grime comes with the years like on any other building.

## Phases

Every block is a building site from the day the ground is laid out, `held` behind a fence until its
phase comes; 2 to 4 blocks go up at once. The next phase starts when the frames of the last one have
topped out (70%) and there is money for its first load, a quarter of it. Builders, cranes, trucks and
materials are the city's own (`world/builders.rs`).

A block that is gone, under a new street, burnt out or with its zone, is struck off the estate
(`strike_lost_blocks`), and the rest goes on without it: the estate is finished when all that are left
stand, and the news and the tally count those. With none left it is forgotten without a word, and the
families who still waited get their money back.

## Money, and developers who bite off more than they can chew

1. **Signing.** A developer signs when the first phase would sell as the town is today. Nobody asks who
   will want the rest.
2. **The books.** It puts down a tenth of the ground and of the first load (or what it has); a bank
   lends the rest. The ground is paid for. From then on the estate lives on what it sells, and the bank
   takes its part of every home.
3. **Building** costs 72% of what a home is worth finished; every load of a block is paid when it is
   ordered (`housing_pays`).
4. **Selling** (`sell_homes`, once a day). Households that look for a home are the newcomers, a few of
   those who live here, and a tenth of the homes the town is short of. They choose between what stands
   free in town and what the estates offer, a new home counting one and a half times an old one, more when
   it is cheap, less when the first blocks stand dark, the site has stood still before or there is a ruin
   in town. The price moves with the sales, between 70% and 115% of what the home is worth. So in a town
   where thousands of homes stand free an estate sells slowly, and a second phase there can run dry.
   Three in ten homes go to families of the town, who wait for theirs and move in when their block is
   finished (homes are sold in the order they are built); the others to people who are still on their way: a
   newcomer who can pay for one goes to a home that was bought (`bought_home`).
5. **Stopping.** A load that cannot be paid for three days, or a phase that finds no money in twelve,
   and the crews go home: bare frames, cranes that stand still, torn netting, weeds. Families of the town
   who bought off the plan wait; it wears on their mood and they say so. People without a home put their
   tents up behind the fence.
6. **Or it is finished and stands empty**: under 35% lived in ten days after the last block, and the
   news says so.
7. **Upkeep.** The rents keep a building of homes in repair as far as they go (`World::kept_at`,
   `world/upkeep.rs`). The blocks of an estate have one management and one purse: all of them are kept at
   the one condition that the rents of all their homes together pay for. It looks after many buildings of
   one kind, so it makes as much of the money as the best landlord: an estate whose homes are let stays
   out of ruin even at the lowest rents. Nobody pays for an estate nobody lives in, and it wears.
8. **Ways out.** Homes sell again as the town grows into it and the cranes turn; another tower developer
   buys it after ten days for 35% of what was sunk into it, once the town wants the homes; the player pays
   to have it finished (a tenth down, as in every buy-out, and the treasury is paid back first from what
   sells) or pulls down what nobody lives in, both on its card. A block that never opened comes down as
   the bare frame it is (`Extras::construction` with `Extras::demolition`).

There is no switch for small towns and nothing is rolled: a big city has families looking for a home
every day, a small town that stops growing has none.

## Forty days with and without estates (2026-12-24)

Headless runs of the same city on main and on this branch, at day 40. Cities where no estate can
start run exactly as on main, figure for figure.

| city | people | homes | standing free | treasury, $M | mood, last ten days | moved out by builders | left town | estates started, finished, stopped, went on | their plots, of the city and of the district |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| hk_d40 | 39,076, now 38,769 | 18,662, 19,529 | 1,530, 2,595 | 23.23, 23.27 | 0.26, 0.28 | 3,491, 4,097 | 2,234, 2,304 | 2, 0, 0, 0 | 1.5%, 18.3% |
| hk_d10, blas62, dc2_d68 | the same | | | | | | | none | |
| new town 1, Kowloon | 15,209, now 14,713 | 9,660, 9,677 | 3,219, 3,537 | 5.22, 5.44 | 0.25, 0.23 | 937, 561 | 34, 49 | 2, 1, 0, 0 | 8.0%, 8.2% |
| new town 2, Kowloon | 14,702, 14,257 | 9,924, 9,872 | 3,740, 3,869 | 5.23, 5.21 | 0.19, 0.24 | 997, 862 | 145, 202 | 2, 0, 2, 1 | 6.8%, 7.0% |
| new town 5, Kowloon | 14,435, 13,013 | 10,272, 10,108 | 4,202, 4,614 | 5.27, 5.04 | 0.17, 0.29 | 2, 3 | 243, 280 | 1, 1, 0, 0 | 3.6%, 3.7% |
| new town 3, Suburban | 8,732, 9,174 | 3,388, 3,646 | 11, 0 | 4.39, 4.46 | 0.47, 0.51 | 472, 474 | 74, 95 | 3, 3, 0, 0 | 2.1%, 2.1% |
| new town 4, Lantern | 12,244, 12,750 | 5,387, 5,423 | 197, 13 | 5.17, 5.15 | 0.31, 0.31 | 577, 314 | 615, 637 | 2, 2, 0, 0 | 1.8%, 1.9% |

- hk_d10 has no open ground and 160 homes free: nobody who lives where an estate could go would find
  another home, so nobody signs. blas62 and dc2_d68 have no ground for four equal plots.
- A new town grows by chance as much as by plan, and the smallest change deals it other cards: over the
  five of them people come to 0.99 of main's, the treasury to 1.00.
- hk_d40 signed for two on streets of old tenements in days 22 to 24: four towers of 29 floors and six of
  24, 1,526 homes. At day 40 the first two towers of either stood, 602 homes, and half of them were lived
  in after three days. Cars that stand stuck (mean of the last ten days): 13.8 on main, 6.3 here, 15.8 in a
  run with slightly other numbers: that swings by itself.
- A site stopped in one of the three Kowloon towns (new town 2, "Twice-Lucky Kettle Gardens": four slabs,
  320 homes, on day 29 with 3,500 homes free in town; it went on on day 34 and stopped again on day 38).
  Counted over many towns by a model with the same rules, one small-town estate in seven stops at some
  time, and none in a city that is short of homes.
- Time of a tick at day 40, both builds at the same moment, four turns on hk_d10: 0.998 of main's,
  processor time 1.005. The look for ground takes 0.03 to 3 ms where plots are open; on old streets, one
  night in ten, 4 to 51 ms.
