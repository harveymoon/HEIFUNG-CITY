# Buildings, density and class: a review

HEIFUNG://CITY, 2026-12-01. Written for Harvey after the r25-tall review. Five readers covered the build code, land value and rent, neighbours, six of Harvey's saves, and real cities. This document puts their findings together. No game code was changed. Code references are relative to `crates/` on main (1e3ef9e8) unless they name the r25-tall branch.

## 1. The short answer

**Yes, it makes sense, and the game can do it.** Your reading is right: **density is the missing number.** Today the game treats three things as one:

- **Land value** (how good the spot is),
- **Class** (the tier, Low / Mid / High: who can afford to live there),
- **Density** (how many people live on the block, and how small their homes are).

Land value decides the tier (`nd_sim/src/buildings.rs:78`). The tier then decides home size and how many homes fit on a floor: Low 3, Mid 2, High 1 (`buildings.rs:975-982`). So "dear land" always ends up as "big flats for the rich". Every rule that "fits the building to the land" removes homes. That is why r25-tall raised rents 22% and cut homes 5-10%.

Real cities do not work like that. Sham Shui Po and Mong Kok in Hong Kong, the Kowloon Walled City, Dharavi in Mumbai and the old Lower East Side are all on expensive land, very dense, and poor. The poor stay by **splitting homes smaller and packing in**, not by moving out. Supertalls cluster because towers go where many floors are allowed and sites can be assembled. A full block of poor families is the slowest and dearest thing to clear, so towers go somewhere else.

**The pieces already half exist.** The game already counts people per 64 m cell. People at home count too, so a crowded poor block already grows taller. But that count only sets height. It never decides tier, home size, rent, or where a tower may go.

**What would change:**

1. **A daily density figure per block:** residents per hectare and how crowded the homes are.
2. **A flat-size step on each building ("split").** A Low block can hold 3, 4 or 6 homes a floor. Each home is cheap, but rent per m² is high.
3. **Dense, full, poor blocks on dear land stay cheap.** They get denser (split flats, add floors, rebuild taller at the same tier) instead of being rebuilt as Mid or High.
4. **Towers read occupancy.** A site full of households is expensive and slow to assemble, and towers get a bonus for standing near other towers. Supertalls end up with supertalls, and the Stacks stay away because of occupancy, as you suggested.
5. **Stacks become the cheap, low-density form.** On dense land the poor live in tenements and pencil towers, not container boxes. Your 2026-12-01 district-stories decisions still hold: the Walled Quarter and the Shantytown may have container Stacks, and in the denser Walled Quarter they do not last long. There they are rebuilt as the Walled Quarter's own dense cheap blocks, not as Mid flats.

Size: about four medium pieces of work after one small decision (drop r25-tall's Low→Mid rule). See section 7.

<!-- pagebreak -->

## 2. How buildings are chosen and built today

![How a building is chosen and built on main. Colours show which idea drives each step.](Q:/BUILD_CACHE/Heifung_District/shots/r25-density/diagrams/pipeline.png)

### In words

- **Will this empty lot build?** It depends on demand for the zone, scaled by housing tax, dirty industry nearby, district levies and decks (`nd_sim/src/world/develop.rs:827-931`).
- **Tier (class)** comes from land value: Low under 0.38, Mid under 0.58, High above (`buildings.rs:72-86`). Three things can nudge it:
  - **Town-wide demand.** A housing crisis makes every new home Low, and unmet demand for cheaper homes pulls the tier down (`develop.rs:1120-1139`). None of this is local: the game never asks who lives around this lot.
  - **The district look** (`nd_sim/src/districts.rs:371-400`). The Kowloon look (the Walled Quarter story) and the Patchwork look (the Shantytown story) build Low, **but Mid on High land**. So even your Walled Quarter cannot keep cheap homes on dear land. Suburban, Capsule, Harbour and GlassCampus are never Low. SkylineLuxe and TechCampus build a tier up.
- **Floors** start from a random base (homes 2-7). Tier raises them: Mid +1, High ×1.8 +2. They are then pulled up toward the "pressure floors" set by people density (`nd_sim/src/world/mod.rs:1496-1538`). The cap comes from the floors of every building within 150 m plus the lot's footfall (`mod.rs:1464-1492`).
- **Homes** = floors × 3 / 2 / 1 by tier, times the number of merged plots. **Lot area is ignored**: a 300 m² plot and a 1,100 m² plot of the same tier and height hold the same number of homes.
- **Rent per home** = 18 / 42 / 110 × (0.6 + land value) × condition × local vacancy (`buildings.rs:1122`). A Low home on land worth 0.8 rents for about 25 a day; a High home there rents for about 150. **Cheap rent on dear land is already possible in the formula.** The other rules are what stop it.
- **Who moves in.** Each household takes the best tier it can afford at 35% of its income. One household takes one home, whatever its size (`nd_sim/src/world/trips/household.rs:354-416`). Crowding exists only as a stress figure (room for 3 / 4 / 5 people by tier, `world/stress.rs:293-299`).
- **The look (style)** is picked by the renderer, in this order:
  1. Forced styles. A container-built home is always Stacks (`nd_procgen/src/buildings/choose.rs:35`).
  2. The business's own look.
  3. The district look's menu.
  4. The zone × tier menu. For Low homes: Stacks 0.55, Tenement 0.45, WalledCity 0.4, and so on (`nd_procgen/src/buildings/rules.rs:230`).

  Each option is weighed by the neighbours within 60 m, but **only buildings built earlier** (`adjacency.rs:152-200`). Supertalls are in the "Special" family, which counts as neutral, so the Stacks do not avoid them. A tower that arrives later never changes the Stacks already beside it.
- **Every day after that** (`develop.rs:685-765`):
  - **Low on High land.** After 3 days (`REDEVELOP_DAYS`, `mod.rs:536`) the block is torn down and rebuilt at the land's tier (`develop.rs:723-760`). How full it is matters in one way only: it waits while the town has no free homes for its tenants, and it waits during a cheap-homes crisis. It never asks whether the block is dense or how many people would lose a cheap home.
  - **Full buildings** refit one tier up in place (15% a day), but not from Low on High land, and not homes while the town is short of cheap homes (`develop.rs:762-770`). Blocks above their land's tier step down (6% a day).
  - **Densify** rebuilds taller where pressure floors are far above the building's floors (`world/estate/growth.rs:11-217`).
  - **Half-empty Mid or High blocks** are sold a tier down (`growth.rs:268-316`). This is the only rule that reads occupancy.
- **League towers** need land value of 0.6 or more, pressure floors of 9 or more, and 50 neighbour floors within 160 m (`nd_sim/src/world/towers.rs:140-325`). The site grows from the cheapest touching plots. Once built, the tower lifts land value by 0.04-0.14 within up to 460 m (`towers.rs:526-538`). That pushes the cheap blocks around it into "Low on High land", which is how flag 10 (Kalexa Tower beside Stacks) came about.

<!-- pagebreak -->

### Where each idea is used, and where it is not

| idea | used for | not used for |
|---|---|---|
| Land value | tier at build, refit and rebuild; rent; tower and HQ sites; McMansions; malls | homes per floor, height cap, style (only through tier) |
| Tier / class | homes per floor, base rent, parking, crowding room, style menu, land-value effect on neighbours | anything local: class demand is counted only for the whole town |
| People density | floors, height cap, densify, the tower gate | tier, rent, flat size, style, tower clustering |
| Occupancy (full or empty) | foreclosing half-empty Mid/High blocks, rent vacancy, stress | building, rebuilding, tower sites |
| Neighbours | floors within 150 m (height), land-value splats, style within 60 m (render only) | neighbours' class or how full they are, in any siting rule |

One detail matters for later: **land value does not count who lives in a building or how full it is.** (It does read crime, homeless camps and rubbish.) A 20-floor Low block full of families lowers nearby land value by the same 0.07 as a one-storey shack (`develop.rs:452-459`).

<!-- pagebreak -->

## 3. What Harvey's cities look like today

Measured from the saves without running the game (scripts and CSVs in `Q:/BUILD_CACHE/Heifung_District/runs/r25-density` and `shots/r25-density/data`).

**big82 (day 81), homes by tier and land value:**

| tier | land value | blocks | homes | occupancy | people per home | people/ha (net) | rent/home |
|---|---|---|---|---|---|---|---|
| Low | under 0.25 | 139 | 3,373 | 97% | 1.72 | 878 | 8.4 |
| Low | 0.5-0.75 | 73 | 741 | 95% | 1.97 | 411 | 20.6 |
| Mid | 0.5-0.75 | 190 | 1,756 | 99% | 2.41 | 503 | 52.9 |
| Mid | 0.75 and up | 136 | 1,412 | 99% | 2.30 | 566 | 57.3 |
| High | 0.5-0.75 | 87 | 604 | 29% | 2.98 | 128 | 133.4 |
| High | 0.75 and up | 196 | 1,271 | **6%** | 3.00 | 32 | 143.4 |

What the data says:

- **In big82 the density pattern is upside down compared with Hong Kong.**
  - The densest hectares are Low blocks of 17-20 floors on land worth about 0. They hold up to 587 people/ha gross, at about 8 a day rent.
  - Lived-in hectares average 271 people/ha on cheap land, but only 71 on land of 0.75 and up.
- **The island city is the other way round, but its dense dear land is not poor.** Lived-in hectares on land of 0.75 and up average 179 people/ha on day 59 and 319 on day 94 (main), against 75 and 88 on cheap land. The dense dear hectares are Mid blocks and the Kalexa City Block megablock at 400-700 people/ha, not Low ones.
- **Luxury stands empty.** High homes on dear land are 6-44% occupied. In big82, 163 of the 283 High blocks have nobody living in them.
- **Poor households are smaller, not more crowded.** People per home: Low 1.6-2.0, Mid 2.3-3.0, High 3.0-3.7. That is the opposite of "whole families in small flats".
- **None of the 30 most valuable plots** in either city holds a Low home or a likely Stacks.
- **The rent chart is three straight lines**, one per tier. Land value moves rent only within a tier.
- **Around league towers (150 m):** 46 Low blocks in big82 and 26 in blas60. Kalexa Tower had 22 Low blocks within 150 m on day 59, the nearest 17 m away; 6 of them were container-built Stacks.

![big82: people per hectare and rent against land value, by tier. Dense poor blocks sit on cheap land; dear land holds emptier High blocks.](Q:/BUILD_CACHE/Heifung_District/shots/r25-density/data/big82_density_rent_vs_value.png)

![blas60 day 59: land value map, likely Stacks (red), container-built Stacks (orange squares) and league towers (stars).](Q:/BUILD_CACHE/Heifung_District/shots/r25-density/data/blas60_map.png)

<!-- pagebreak -->

**What r25-tall did, 30 days from the same start:**

![Main against r25-tall after 30 days: fewer homes, fewer people, higher rents, and fewer people around Kalexa.](Q:/BUILD_CACHE/Heifung_District/shots/r25-density/diagrams/main_vs_tall.png)

- The branch mostly turned **Mid into High**: on dear land, Mid blocks fell from 395 to 129 (big) and from 384 to 165 (island). The new High blocks run about 61% full.
- **Kalexa's ring:** 1,702 people lived within 150 m on day 59. On day 94 it was 1,471 on main and 921 on r25-tall, which is 37% fewer than main.
- Lived-in hectares on island land of 0.75 and up fell from 319 to 244 people/ha on average.
- Part of the Kalexa ring's loss moved next door: the Kalexa City Block megablock, 197 m from the tower and just outside the ring, held 370 people on main and 2,531 on r25-tall. The island lost 8% of its people overall (21,967 to 20,196), the big city 1% (21,520 to 21,347).

<!-- pagebreak -->

## 4. How real cities fit value, density and class together

These figures come from web research and are rounded. Where sources disagree, the doc says so.

1. **Hong Kong's subdivided flats (2016 by-census).** The median subdivided flat is 10 m², or **5.3 m² per person**; for all households the figure is 15 m². About 210,000-220,000 people live in them, over half in Kowloon (Yau Tsim Mong, Sham Shui Po). Rent per ft² is **higher** than for ordinary small flats: about HK$39 against 28-37. *Lesson: poor people on dear land buy less space. Their rent per home is low and their rent per m² is the highest in town.* (LegCo research brief 2018; SCMP 2022)
2. **Income and land value do not line up.** Median household income in 2022: Central & Western HK$42,300; Sham Shui Po HK$22,800. Mong Kok once reached about 130,000 people/km². (The Standard; SCMP; Wikipedia)
3. **Kowloon Walled City.** About 33,000 people on 2.6 ha (1987 survey), or roughly 1.25 million/km². About 300-350 buildings went up without architects. **The airport flight path capped them at about 13-14 storeys** (one paper says 17), not money. *Lesson: informal building fills every lot up to a height cap.* (Wikipedia; ArchDaily)
4. **Dharavi, Mumbai.** About 2.1-2.6 km² and up to about 1 million people (density estimates disagree), next to India's richest business district. Under the slum rehabilitation scheme, each household gets a free 300 ft² flat, and the developer is paid in extra floor area it can sell: for example FSI 3.0, with 63% sold and 37% kept for rehousing. *Lesson: redeveloping a dense poor block keeps its people, in small flats, inside a taller mixed building.* (Wikipedia; Al Jazeera; housing.com; PMAY)
5. **Assembling a site takes consent.** Hong Kong forces the sale of a whole lot only once a buyer holds 90% of the shares in a building under 50 years old. Since the 2024 amendment (in force December 2024) older buildings need less: 80% down to 65%, by age and area. Mumbai needs 70% of tenants to agree. *Lesson: the more households a block holds, the harder it is to clear for a tower.* (LegCo; Mayer Brown 2022 and 2024; Architexturez)
6. **Holdouts are real but rare.** Macy's in New York built its store around a corner it could not buy (1900-1911). The Chongqing "nail house" stood alone in a dug-out pit in 2007. *Lesson: a shack beside a supertall should be a rare event with a story, not the normal case.*
7. **Supertalls cluster because of zoning.** New York's 1961 zoning set a floor-area ratio per district and let unused floor area ("air rights") move to neighbouring lots. Towers go where many floors are allowed. (Skyscraper Museum; NYC Planning)
8. **Tokyo** has 13 national zones, each with a floor-area ratio and height limits, and building within them needs no special approval. Micro-houses go up on lots as narrow as 2 m next to tall buildings. *Lesson: small, cheap lots can sit beside towers when the zone allows both.*
9. **Old New York and the SRO.** The Lower East Side held 650-700 people per acre around 1900, over 1,000 on some blocks. New York banned new single-room buildings in 1955 and lost about 87% of its SRO units between 1970 and 1983. Rented homes "filter" down the income ladder at about 2.5% a year (Rosenthal 2014). *Lesson: when tiny cheap units are removed, the poor lose homes.*
10. **Why the poor stay central:** transit. In the US in 2000, 19.9% of central-city residents were poor against 7.5% in suburbs (Glaeser, Kahn and Rappaport 2008).
11. **When prime land is cleared by force** (Lagos, November 2016 to April 2017: more than 30,000 people evicted from Otodo-Gbame on the Lekki waterfront, by Amnesty International's count), the poor do not vanish; they move somewhere worse.

**Soft numbers:** Dharavi's density, the nail-house settlement, the Walled City's height cap, and Tokyo lot sizes beyond the one 2 m example.

<!-- pagebreak -->

## 5. The missing piece: density and occupancy

### Three separate things

![Value, density and class as three separate things. The red box is where the game currently cannot put poor people.](Q:/BUILD_CACHE/Heifung_District/shots/r25-density/diagrams/value_density_grid.png)

Treat **value**, **class** and **density** as three numbers that can combine freely:

| land value | density | who | real example | how it is built in the game |
|---|---|---|---|---|
| dear | high | poor | Sham Shui Po, the Walled Quarter | Low tier, split flats (4-6 homes a floor), families of 3-5 per home, tenements and pencil towers up to the cap (walled-city blocks in the Walled Quarter). About 20-27 rent per home, the highest rent per m². Slow to redevelop. |
| dear | high | rich | Central | High tier towers and offices, 1-2 homes a floor. Supertalls next to supertalls. |
| dear | low | anyone | car parks, empty luxury, one-storey shops | **the** tower and redevelopment site: few people to move |
| middle | high / mid | mixed | old Kowloon streets, tenements | Mid blocks and tenements; old buildings slowly filter down a tier |
| cheap | high | poor | outer estates (big82's 17-20 floor Low blocks) | Low towers; fine as they are |
| cheap | low | poor | the edge, the Shantytown | Shacks, trailers, huts and **Stacks** |
| middle | low | well-off | suburbs, Quiet Acres | Suburb and McMansion |

### The new numbers (only two)

1. **Block density, worked out once a day on the existing 64 m grid.** This grid is `estate::Pressure` (`nd_sim/src/estate.rs:544-709`). It is already saved, grows with the map, and is blended with the cells around it. For each cell it adds:
   - `residents`: household members who live in homes whose lot is in the cell (one cell is 0.41 ha). Dividing gives residents per hectare.
   - `crowding`: residents ÷ (homes × room per home). Room is 3 / 4 / 5 by tier, the same figures stress already uses.
   - `low_share`: Low homes ÷ all homes in the cell. This comes from the same pass.

   It is computed in `daily_estate` (`nd_sim/src/world/estate/mod.rs:55-98`), before `foreclose_empty`, `densify` and the redevelopment rules. It is one pass over buildings and one over households, with no randomness, so saves stay deterministic. New fields need `#[serde(default)]` so old saves load. District totals already exist in `DistrictStats` (`world/districts.rs:52-77`).
2. **`split` on each building (0, 1 or 2): how far the flats have been divided.**
   - **Homes per floor:** Low 3 → 4 → 6, Mid 2 → 3 → 4, High stays 1-2 (`recompute_capacity`, `buildings.rs:947-1060`).
   - **Rent per home:** × 0.8 at split 1 and × 0.6 at split 2 (`update_rent`, `buildings.rs:1120`). Per floor, the landlord earns 7% more at split 1 and 20% more at split 2. That gives landlords a reason to split where Low homes are scarce, and rent per m² goes up as in Hong Kong.
   - **Room per home drops** (stress crowding rises), and the info panel can show rent per m².

<!-- pagebreak -->

### How density grows where poor people concentrate

![The density ladder for a crowded poor block, cheapest step first.](Q:/BUILD_CACHE/Heifung_District/shots/r25-density/diagrams/density_ladder.png)

When a cell is crowded and its Low homes are almost full, try the cheapest step first:

1. **Split flats.** Raise `split` by one, up to 2. Nothing is rebuilt.
2. **Add floors.** Add 1-2 rooftop floors, up to the height cap. The Walled Quarter (Kowloon look) may already go 4 floors over (`districts.rs:319`).
3. **Rebuild tall at the same tier.** `densify` and `buy_out_and_rebuild` (`growth.rs:11-397`) keep Low when the cell is dense and mostly Low (for example `crowding` > 1 and `low_share` > 0.6), instead of using the land's tier.
4. **Rarely, a mixed rebuild at the land's tier.** This is allowed only if the new building holds **at least as many homes as the old one** (no net loss). Otherwise the rebuild waits.

**Stacks are not on this ladder.** They are the cheap, low-density form for the edge and for empty lots on cheap land. In a dense cell, cheap housing is drawn as Tenement or PencilTower; in the Walled Quarter, as its own walled blocks. Container Stacks may still go up in the Walled Quarter and the Shantytown, as you decided on 2026-12-01; in the dense Walled Quarter they are among the first to be rebuilt, at the same Low tier and denser.

### How neighbours fit

- **Supertalls cluster.** In `tower_sites` (`world/towers.rs:239-276`, score at 271), add a bonus for existing league towers and 30+ floor buildings within about 300 m. Keep the 45 m minimum spacing.
- **Occupancy keeps the Stacks away, as you suggested.** Divide the tower site score by the number of households that would have to move (`1 + households / K`). Sites full of families score low. Car parks, empty luxury and one-storey shops score high. Towers therefore drift toward the empty dear land and other towers, away from the full poor blocks.
- **Site assembly needs consent.** A plot full of households joins a tower site only if the buyer wins most of them over. The chance falls as households rise, like Hong Kong's 80-90% rule. If one small plot refuses, the tower may be built around it once in a while: a **holdout** with a news item. That is the rare, deliberate version of flag 10.
- **The renderer gets the cell's density.** Pass the density and `low_share` to the style picker (`nd_procgen/src/buildings/choose.rs`, through `Extras`, as r25-tall did with `prime_site`):
  - dense cells, cheap or dear: Tenement and PencilTower; WalledCity only in the Walled Quarter (district stories phase 1 takes its styles out of the plain city's menus);
  - Stacks, Shacks and Huts only on low-density cells, apart from container Stacks in the Walled Quarter and the Shantytown.

  Also move the league tower style from the neutral "Special" family to "Spire", so the existing Slum–Spire dislike (`adjacency.rs:98`) applies.
- **Land value can learn about people (optional, later).** The −0.07 for Low homes (`develop.rs:452-459`) could depend on how full they are, and footfall could help shops. This needs care, because the tier thresholds read this grid.

### What redevelopment pressure does in each case

| case | pressure |
|---|---|
| dear land, low density (car park, empty luxury, shack) | strong: r25-tall's rates are about right |
| dear land, dense, poor, full | slow: rate divided by households to move; rebuild only with no net loss of homes; split and add floors first |
| dear land, dense, rich | none needed |
| cheap or middle land, dense, poor | densify at the same tier when pressure is high |
| half-empty Mid or High on any land | sold a tier down (as now); also allowed to split |

<!-- pagebreak -->

## 6. What to do with the parked r25-tall branch

**Keep:**

- **Slow, calibrated redevelopment pressure** in place of the instant 3-day rebuild (`nd_sim/src/world/estate/redevelop.rs`), with offer, notice and sale. It is the right frame for the density rules.
- **Tower sites sized to height** (`site_area_for`, up to 14 plots / 5,000 m²), the tower lowered to what its site carries, and the HQ site rules.
- **Densify deals that wait on notice**, and leaving rezoned plots out of assemblies.
- **The stricter `short_of_cheap_homes`** (`growth.rs:382-399`): free Low homes must also be fewer than the people waiting.

**Drop:**

- **The unrequested Low→Mid rule** (r25-tall `nd_sim/src/world/develop.rs:1112`). It reads: `if tier == Tier::Low && land_tier == Tier::High && !self.short_of_cheap_homes() { tier = Tier::Mid; }`. It is the opposite of your idea.

**Change:**

- **The rebuild tier at the end of a redevelopment sale.** It currently rebuilds at the land's tier "whatever the town is short of" (`redevelop.rs:338` → `buy_out_step`, `growth.rs:480-518`). It should read the block density: keep Low in a dense, mostly Low cell, and otherwise apply the no-net-loss test. **This change alone should cancel most of the +22% rent and −5 to −10% homes.**
- **The "no slum styles on land worth 0.5 or more" swap** (`SLUM_MAX_LAND_VALUE`, r25-tall `nd_sim/src/buildings.rs:825`; r25-tall `nd_procgen/src/buildings/choose.rs:10-50`). Base it on density instead of land value: dense cells get tenements and pencil towers, and Stacks only go on low-density cells. Exempt the Walled Quarter (Kowloon look) and the Shantytown (Patchwork look), which keep their own looks and their container Stacks. Today the swap turns the Walled Quarter's cheap homes into pencil towers and twin slabs.
- **The tower "ring" buy-in** (`tower_site`, r25-tall `world/towers.rs:308-353`). It buys every low-rise (6 floors or fewer) touching the site, or drops the site. Make it consent-based on households, with a rare holdout. Make the tower-shadow ×1.5 rate (`redevelop.rs:36-63`) depend on how full the shadowed blocks are.
- **The Kowloon look (Walled Quarter) and Patchwork look (Shantytown) on High land** (`districts.rs:373, 377` on main). Keep Low when the cell is dense, instead of building Mid.

**Recommendation:** keep r25-tall parked. Start the density lane from r25-tall with the Low→Mid rule removed, and merge the two together once the calibration targets in section 7 are met.

<!-- pagebreak -->

## 7. Work scope and decisions

### Phases

| phase | what | size |
|---|---|---|
| 0 | New lane from r25-tall; remove the Low→Mid rule (`develop.rs:1112`) | S |
| 1 | Daily block density (`residents`, `crowding`, `low_share` on the 64 m grid), a map layer and the district panel. No behaviour change yet; measure big82 and blas60 | M |
| 2 | Tier rules read density: `residential_tier`, `Look::tier` (Kowloon/Patchwork), densify and buy-out, the redevelopment sale tier, plus the no-net-loss rebuild | M |
| 3 | `split` (flat division) and rooftop floors: homes per floor, rent per home and per m², crowding; the landlord split rule | M |
| 4 | Neighbours: tower cluster bonus, occupancy cost and consent for sites, rare holdouts; Stacks only on low-density cells; supertall style family | M |
| 5 | Calibration: 30-day runs from big82 and blas60 against main | S |
| later | Household choice that weighs family size against income per head, so big poor families take small flats | S-M |

**Calibration targets for phase 5:**

- homes no fewer than main;
- mean rent per home within ±5% of main;
- dense dear hectares at main's people per hectare or more;
- High homes on dear land at 70% occupancy or more;
- no likely Stacks within 60 m of a league tower except recorded holdouts.

### How this fits what you already decided

- **District stories (todo.md, decisions of 2026-12-01).** Decision 6 says the Walled Quarter and the Shantytown may have container Stacks and the Walled Quarter's should not last long. This plan keeps that: Stacks stay allowed there, and in the dense Walled Quarter they are rebuilt early, as denser Low blocks. Phase 1 of that work gives the Walled Quarter its own look and takes its styles out of the plain city's menus, so this plan draws dense cheap blocks elsewhere as tenements and pencil towers, not walled-city blocks.
- **Later (not scheduled).** Nothing here touches the items you put off (one time scale, the military base).

### Questions for Harvey (recommended answers)

1. **Drop r25-tall's rule that makes new Low homes on High land into Mid?** Recommended: **yes**, drop it.
2. **Measure density as people living on the block (residents per hectare), not people passing through?** Recommended: **yes**. Count residents from homes. Keep the existing people-present figure for height.
3. **Should a dense, full, poor block on dear land stay cheap for good?** Recommended: **it stays cheap, and redevelopment is slow.** A rebuild only goes ahead if it keeps at least as many homes as before.
4. **Add flat splitting (3 → 4 → 6 homes a floor, cheaper per home, dearer per m²)?** Recommended: **yes**. It is the Hong Kong mechanism and the cheapest way to add homes.
5. **Where may Stacks appear?** Recommended: **on low-density cells, plus the Walled Quarter and the Shantytown as you decided on 2026-12-01.** On dense land elsewhere, dear or cheap, poor housing is drawn as tenements and pencil towers. The Walled Quarter keeps its own walled look on any land, and its Stacks are rebuilt soon as denser Low blocks, not as Mid.
6. **Allow rare holdouts (a small poor block a tower is built around), with a news item?** Recommended: **yes**, at most one per tower, and rare.
7. **Should towers prefer to stand near other towers?** Recommended: **yes**, a clustering bonus within about 300 m, keeping the 45 m minimum gap.
8. **Should a household's size matter when it picks a home (big poor families crowd into small flats)?** Recommended: **later**, after phases 1-5.
9. **Merge order?** Recommended: **keep r25-tall parked** and build the density lane on top of it (without the Low→Mid rule). Merge both together once the phase 5 targets are met.

### What was checked and what was not

**Checked:**

- The code on main (build path, land value, rent, home choice, neighbours, towers, styles).
- The r25-tall diff.
- Six saves plus blas62, read directly without the game.
- About 20 web searches.
- Spot checks of the key lines for this document: tier thresholds, homes per floor, rent, `Look::tier`, the 3-day rule, the Homes land-value splat, and r25-tall `develop.rs:1112`.
- A second reader re-opened every code reference on main and on r25-tall, recomputed the Kalexa ring (1,702 / 1,471 / 921 people, nearest Low block 17 m, 6 container-built), the 163 empty High blocks out of 283 in big82, the big82 tier table, the Mid-to-High shift (395 to 129, 384 to 165) and the rent and homes changes from the saved CSVs, and checked five sources (Hong Kong subdivided flats, Walled City, Hong Kong compulsory sale, Glaeser et al., Otodo-Gbame).

**Not checked:**

- No game or build was run, so nothing proposed here has been measured.
- Drawn styles are not saved, so "likely Stacks" is an estimate from menu weights (only container-built Stacks are exact).
- Household incomes in the saves.
- The district-look style menus and the megablock home count.
- How "people present" treats a resident at home in practice.
