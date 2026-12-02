# Redevelopment pressure, tower sites and the Stacks on dear land [r25-tall]

Harvey's flag 10 (2026-11-30): a 70-floor headquarters stood 38 m from the Stacks. His decisions:
redevelopment pressure at the real level, by itself; firms may buy out cheap businesses; a supertall
buys the plots its foundation needs; the Stacks never on high-value land. Code:
`crates/nd_sim/src/world/estate/redevelop.rs` (the pressure), `world/towers.rs` and `world/corp.rs`
(sites), `nd_procgen/src/buildings/choose.rs` (styles). Tests: `world/redevelop_tests.rs`.

## What real cities do (the numbers the game is calibrated to)

How fast is a low building on land that has outgrown it sold and rebuilt? Slowly: a few in a
hundred a year, even in the hottest markets.

| Place | Figure | Rate |
|---|---|---|
| United States, all housing | 0.59% of the stock lost a year; 1.04% of pre-1950 homes, 0.36% of homes built after 1999 (NAHB reading of the American Housing Survey 2011-13) | 0.4-1% a year |
| Vancouver, detached houses on land worth far more than the house | about 800-940 demolition permits a year on about 68,000 houses; 26,700 houses (40%) replaced over 30 years; a UBC forecast of a quarter of the houses by 2030; one house in four sold is torn down | 1.2-2% a year |
| Hong Kong, private buildings aged 50 and over (low blocks on the dearest land in the world) | about 160 buildings a year redeveloped (private and URA) out of 4,500 rising to 9,600 such buildings over the decade | 1.7-3.5% a year |
| Japan, houses | average age at demolition 32 years (MLIT), the fastest churn of any rich country | about 3% a year |
| Chicago teardowns (Dye and McMillen 2007) | a teardown sells for about its land value: the building is worth nothing to the buyer | the test for "far more" |

So the game uses: **1.5% a year** for a building just over the line (the Vancouver and Hong Kong
averages), rising to **6% a year** where a new building would be worth six times the old one
(twice Japan's average: the worst mismatches go first), **twice that for a bottom-tier building on
high-tier land** (the Stacks beside the towers: first in line), 1.5 times for a low-rise in a
tower's shadow and for a building whose ground has been zoned for another use, and **never more
than 15% a year** (half of such buildings gone in about four years).

Sources:
- NAHB / American Housing Survey loss rates: https://www.mortgagenewsdaily.com/news/10172016-housing-stock
- Vancouver demolition permits: https://biv.com/article/2016/02/city-vancouver-issues-demolition-permits-almost-10
- Vancouver, a quarter of detached houses by 2030 (UBC): https://dailyhive.com/vancouver/a-quarter-of-vancouver-detached-homes-will-be-torn-down-by-2030-study and https://www.cbc.ca/lite/story/1.3993312
- Vancouver, 68,000 houses in the single-family zones (UBC): https://news.ubc.ca/2018/06/26/carbon-cost-of-replacing-single-family-homes-outweighs-benefits-ubc/
- Vancouver, one house in four sold is torn down: https://www.westerninvestor.com/british-columbia/one-in-four-vancouver-houses-sold-is-torn-down-3830606
- Hong Kong Legislative Council, Panel on Development, October 2025 (510 buildings a year pass 50, 160 a year redeveloped): https://www.legco.gov.hk/yr2025/english/panels/dev/papers/dev20251013cb1-1477-1-e.pdf
- Japan, age at demolition: https://e-housing.jp/post/do-houses-in-japan-only-last-30-years
- Dye and McMillen, "Teardowns and land values in the Chicago metropolitan area", Journal of Urban Economics 2007: https://experts.illinois.edu/en/publications/teardowns-and-land-values-in-the-chicago-metropolitan-area/
- One Vanderbilt (427 m on its whole 4,092 m² block): https://en.wikipedia.org/wiki/One_Vanderbilt

## Game time

A game year is 4 game days (`life::DAYS_PER_YEAR`, the scale births, deaths and ageing use since
r23-life): the daily chance is a quarter of the yearly rate (`life::per_day`). So a building at 6% a
year has a 1.5% chance each game day; over 30 game days (seven and a half game years) about a third
of the buildings under the heaviest pressure are sold, and about one in ten of those just over the
line. (The city itself grows far faster than a real one: a town of 18,000 in 15 game years. The
pressure follows the calendar, not the growth: that is what "the real level" means here.)

## The rule (part 1 and 2)

A building is **under pressure** (`World::redev_case`) when
- the land under it supports a dearer tier than it has (the district's look counted), or it is a
  bottom-tier building on high-tier land, or it is a low-rise (6 floors or fewer) within 60 m of a
  tower (a league tower, or anything of 30 floors), or its ground has been zoned for another use
  (non-conforming, r25-keep);
- and a new building on the land would be worth at least **twice** what the old one sells for
  (`sale_price`: land, structure, and a business's goodwill, a year of its profit). A thriving
  business is dear to buy out and is left alone; a cheap one is bought, at that price: this is how
  firms and developers buy out cheap businesses (part 2), through the same market.

Each midnight every such building draws against its daily chance (a hash of the city's seed, the
building and the day: no world random numbers). On a hit a developer's offer is accepted
(`Building::redev_offer`): a shop or an empty building is sold and comes down the same day; a block
of homes gets the usual eviction notice (3 days) and is sold when it is up
(`World::buy_out_step`: a local builder pays the owner, businesses pack to move, the old
building comes down, a new one of the tier the land supports goes up (`RedevCase::tier`, the
district's look counted), taller: up to three times and two floors, within what the land density
allows). On non-conforming ground the lot is cleared instead and takes
its new zone at midnight.

Kept from before: no block of homes is sold in a housing crisis, or while its tenants would not fit
in the free homes left (`rehousing_room`; counted in `estate.stats.redev_held_total`).

A land market sale always rebuilds at the land's tier. (The first pass of this work sent it
through the densifying developers' rule "while the town is short of cheap homes, a cheap block is
rebuilt cheap": the Stacks beside a tower came back as 30 floors of cheap homes on high land,
first in line again 12 days later, the same tenants evicted again. The review caught it.) That
rule stays for the densifying developers, but "short of cheap homes" (`short_of_cheap_homes`) now
also asks whether the free cheap homes would take in those searching: households under notice
search for a few days and used to count as a shortage by themselves.

Never under pressure: the city's own buildings, parks, historic districts, league towers, corporate
and elite holdings, homes bought outright, merged blocks, anything under 3 game years (12 days) old.

Before this (`REDEVELOP_DAYS`): a cheap building was rebuilt on its third day on high-tier land,
whole streets on the same night (seven buildings round Kalexa Tower on day 64-65 of the island
city), and the same pass withdrew, the next midnight, every notice a densifying developer had given:
occupied homes were never densified.

Deals and who closes them:
- The land market (`World::close_offers`) closes only its own offers (`Building::redev_offer`) and
  the plots bought for a tower's or a headquarters' site.
- A densifying developer (`World::densify`) that gives notice keeps its own deal
  (`EstateMarket::deals`: the building, and for an assembly the plots it takes with it) and closes it
  when the notice is up (`close_densify_deals`). The deal is off if a notice lapses, it runs twice the
  notice, or the sums no longer work; its notices are then withdrawn. A deal counts against the
  developers' few a day on the day it is made, so they rebuild no more a day than before. (The first
  pass of this work closed every notice as a land market sale. Densification and assembly notices
  then became single-lot rebuilds with no cap, and redevelopment demolitions more than doubled.)
- A notice with no deal behind it lapses as before (`daily_update`).

The building card and `inspect` (`redevelopment`) say so: "Redevelopment pressure (bottom tier on
high-value land): the land supports high tier, 9 floors, worth 5.3x this building's price; about 11%
a year that a developer buys it", then "Sold to a developer (offer day 65): comes down when the
tenants' notice is up, day 68".

## Tower and headquarters sites (part 3 and 5)

- **The site a tower needs** (`towers::site_area_for`): its base is a fifteenth of its height from
  the middle each way (as drawn), a 5 m lobby wraps it: 150 m needs 900 m², 240 m 1,760 m², 320 m
  2,770 m², 427 m 4,480 m² (One Vanderbilt: 4,092 m², its whole block). Capped at 5,000 m², what a
  game block gives (real megatalls stand on more). It was 700 / 1,500 / 2,600 m² by class, and
  Kalexa Tower's 70 floors stood on less. A site that cannot be assembled that big carries a lower
  tower (`height_for_site`); up to 14 plots (was 8).
- **The ring** (`World::tower_site`): every low-rise of the site's own use (6 floors or fewer,
  built by the market) left hard against the site is bought into it too; its ground is the plaza
  round the podium. If one cannot be bought (a family's own house, another firm's) the site is passed
  over and the next best is tried. Plots of another use are never bought into a site (a building
  stands on plots of one use). So a walk-up of another use beside the site does not spoil it: it
  stays, under the tower-shadow pressure above. Parks and the city's buildings beside a tower are
  fine.
- **Paying, and notice**: every plot is paid for at its sale price (the developer's capital, or the
  corp's cash and loan), businesses pack to move, and a block of homes on a site plot gets the 3 days'
  notice before it comes down (`take_plots_for` with `Landmark`; it came down the same day before).
- **Headquarters that are not league towers** (`World::hq_site`): the site is assembled to 1,200 m²
  (was 900) over up to 4 plots, with the same ring rule as a league tower; floors are held to what
  the site carries (30 m² of site a floor). If none of the 24 best sites can assemble its ring, no
  headquarters goes up that day; the corp tries again the next. (The first pass built an 18-floor
  tower beside the walk-ups it could not buy.)
- **Towers standing in saves**: nothing is pulled down at load. Their low neighbours are under the
  pressure above (tower shadow), and go a few a year.
- A separate rule against height jumps next door (part 5) was not added: with the ring, the site
  area and the shadow pressure no new tower gets a low neighbour against it, and the old ones lose
  theirs over the years. See the before/after pictures.

## The Stacks and other bottom-tier styles (part 4)

- `Building::prime_site` is set when a building goes up (or is rebuilt) on land worth 0.5 or more
  (`SLUM_MAX_LAND_VALUE`: half way up the middle band; the high tier starts at 0.58). Such a
  building is never drawn in a bottom-tier style (`choose::bottom_tier`: the Stacks, walled blocks,
  capsule hotels, tin shacks, stilt houses, self-built stacks, shacks, trailers, huts), whatever its
  tier or its district's look, and no stack developer builds it of boxes. Cheap homes on dear land
  come out as walk-up tenements (in a Kowloon district: pencil towers and twin slabs).
- Buildings standing before the rule keep their look (the flag is false in old saves): the Stacks
  that land value has overtaken are first in line under the pressure rule.

## Changed by the density lane [r25-dense]

The review of this lane asked for these, done on the density lane built on top (`docs/density.md`):
- The rule that made new cheap homes on high-tier land middle-tier unless the town was short of them is
  gone (Harvey's answer 1).
- A market rebuild goes no higher than its plot carries (`towers::floors_for_plot`, the
  `site_area_for` curve: a 136 m² plot carries 12 floors, never more than 29 on one plot; 30 and up only
  on an assembled site). The first fix pass rebuilt a 136 m² plot from 6 floors to 40.
- Densifying developers buy only blocks nobody lives in: an occupied block is the land market's, at the
  calibrated rate above (they had doubled redevelopment on the island outside it).
- A tower or headquarters site with a low-rise of another use against it is taken only when no clean
  site can be found (`other_use_low_rises_against`).
- A land market sale whose case has gone by closing day still rebuilds at the land's tier
  (`sale_tier`), not at what the tenants' own searches asked for.
- `short_of_cheap_homes` is worked out once a tick (`short_of_cheap_homes_now`).
- What a sale rebuilds now also reads the block: a dense, full block of cheap homes is rebuilt cheap,
  and no rebuild loses homes (see `docs/density.md`).

- [r25-dense fix pass] **Businesses are rebuilt on their third day again, as on main.** A cheap shop,
  workshop or venue on high-tier land is rebuilt at the land's tier on its third day there
  (`daily_update`, `EstateStats::business_rebuilds_total`); the land market presses on a business only in
  a tower's shadow or on ground zoned for another use. The calibrated rate above is for blocks of
  homes. Why: the demo town's days 18-22 unemployment had risen from 7.1% (main) to 10.2% over 16 seeds
  with the land market; bisected with switches (each off in turn: the density rules, split flats, the
  style rule, densifying on occupied blocks; main's three-day rule back for everything, and for
  businesses only), only the business rule brought it back (6.6%, 16 seeds; the lane after the fix
  7.1%). In a fast-growing town shops that the land has outgrown are where new jobs come from; at a few
  a year (and none under 12 game days old) the jobs fell behind the people.
- [r25-dense fix pass] A rebuild may rise higher than its step (up to the plot's and the street's cap)
  to keep the homes at the dearer tier (`World::rebuild_keeping_homes`); every home counts, taken or
  free (Harvey's answer 3, binding).

## Measured (Harvey's two cities, headless, `examples/r25_tall_probe.rs`)

Copies of his island city (blas62, loaded on day 64) and the big city (big82, day 81), run with main
(0b3bedbf, the old three-day rule) and with this branch after the review's fix pass, all four 30-day
runs at the same time on the same machine (so the tick times compare); the one-day runs likewise.
Demolitions are counted once per building as they start (the first pass counted change events,
several per building).

| | island 1 day, main | branch | island 30 days, main | branch | big 1 day, main | branch | big 30 days, main | branch |
|---|---|---|---|---|---|---|---|---|
| population | 18,952 | 18,952 | 21,968 | 20,204 | 17,249 | 17,249 | 21,593 | 21,360 |
| homes (free) | 9,337 (1,511) | 9,345 (1,506) | 10,666 (1,542) | 10,167 (2,023) | 10,330 (1,874) | 10,330 (1,874) | 13,637 (3,714) | 12,223 (2,543) |
| homeless: last day | 3 | 3 | 14 | 10 | 13 | 13 | 11 | 13 |
| homeless: 30-day mean, max | | | 13.0, 157 | 8.8, 44 | | | 38.1, 466 | 25.7, 131 |
| mean rent | 41.9 | 42.1 | 37.3 | 45.6 | 33.8 | 33.8 | 35.3 | 43.4 |
| treasury | 3,858,060 | 3,857,426 | 8,269,750 | 7,810,827 | 5,465,971 | 5,465,971 | 8,673,411 | 8,814,184 |
| ms a tick (worst) | 74.4 (1,411) | 73.0 (1,818) | 92.0 (1,547) | 82.0 (1,693) | 82.4 (862) | 81.3 (890) | 87.1 (1,100) | 86.2 (1,097) |
| low-tier homes on high-value land, end | 41 (540) | 44 (612) | 8 bldgs (129 homes) | 21 (489) | 44 (618) | 44 (618) | 24 (511) | 51 (732) |
| Redevelopment demolitions | | | 79 | 141 | | | 95 | 83 |
| Assembly demolitions | | | 0 | 35 | | | 2 | 23 |

- The land market's own offers over 30 days: 63 on the island, 64 in the big city (2 a game day),
  all but two sold, 6 held for want of homes. Densifying developers' deals that waited on a notice:
  48 (45 closed, 2 off) and 24 (22 closed, 2 off). Main has almost no assemblies: there every
  notice a densifying developer gave was withdrawn the next midnight.
- Low-tier homes on high-value land. The first pass ended at 55 buildings (2,295 homes) on the
  island and 84 (1,905) in the big city; now 21 (489) and 51 (732). Main ends lower (8 and 24)
  because its three-day rule rebuilt every such building, new ones too, three days after the land
  rose. The ones left now are either young (under 12 days, the market leaves new buildings alone)
  waiting their turn at the real rate, or not the market's to buy (owner-occupied, a corp's); none is
  rebuilt cheap on purpose any more.
- The cost: dearer and fewer homes. Rents are about a fifth higher, homes 5% (island) and 10% (big
  city) fewer, the island's population 8% lower after 30 days. Homeless peaks are a third (island)
  and under a third (big city) of main's, the means lower. Treasury within 6%.
- Tick time: the same or lower on average side by side (the midnight pass draws first and works out
  a case only for the few buildings whose draw could hit). The island's worst tick, the midnight
  after load, is 0.3-0.4 s higher.
- The demo town (`demo_sweep`, seeds 1-8, days 18-20 unemployment, run side by side): main 7.1% (1.5
  to 13.8%), branch 9.3% (1.7 to 23.3%). `demo_city` is back to its 8% best-day bound and passes (its
  seed: best day 2.2%). The towns part before day 8 (day-8 unemployment differs on every seed)
  and the gap is not the new market: with the land market's offers off, or the densifying
  developers' notice deals off, or the headquarters ring rule off, the 8-seed mean stays at 9.3-10%.

Pictures (`Q:/BUILD_CACHE/Heifung_District/shots/r25-tall`), fix pass: `fix_blas_main_30d_*` and
`fix_blas_branch_30d_*` (the island 30 game days on, main and this branch, the same game build
drawing both), `fix_big_main_30d_*` and `fix_big_branch_30d_*`; first pass: `tall_blas_before_start_*` (the island
on load), `tall_blas_before_30d_*` and `tall_blas_after_30d_*` (30 game days later, at Harvey's
flag target (-157, 530): `_flag`, `_flag_close`, `_skyline`); the big city the same at its three
supertalls (620, 600): `tall_big_before_start_*`, `tall_big_before_30d_*`, `tall_big_after_30d_*`.
