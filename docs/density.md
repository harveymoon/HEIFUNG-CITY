# Density: land value, class and density as separate things [r25-dense]

Harvey's idea (2026-12-01): "if lots of poor people live in an area it could raise in density ...
high-value land can have cheap rent if its like a walled quarter or like hongkong ... every inch is
occupied its also the highest density land ... whole families in small apartments ... if a super
tall comes up it will be around other super talls and the density is the variable that would keep a
stacks away from a tower based more on occupency." The review that planned it:
`docs/review/buildings_density_review_2026-12-01.md`; his nine answers are in `todo.md` ("Density:
value, class and density as separate things"). This lane is built on the parked r25-tall lane
(`docs/redevelopment_pressure.md`) and the two merge together.

Before this the game treated three things as one: land value decided the tier, and the tier decided
how many homes fit on a floor, so dear land always became big flats for the rich, and every rule that
"fitted the building to the land" removed homes (r25-tall: rents +22%, homes -5 to -10%).

## The block count (phase 1)

Once a day, before the land market (`World::daily_density`, `world/estate/density.rs`), every 64 m
cell of the pressure grid (`estate::Pressure::blocks`) counts who lives there: residents, homes, the
room those homes are meant for (3 / 4 / 5 people a home by tier, less in split flats), Low homes and
the households in them. People living there, not passers-by (answer 2): footfall still sets height.
From that (`estate::BlockDensity`):

- `per_ha`: residents a hectare (gross, over the cell). **Dense** from 250 (`DENSE_PER_HA`), **low
  density** under 120 (`LOW_DENSITY_PER_HA`).
- `crowding`: residents over the room their homes are meant for.
- `low_share`, `low_full`: the share of Low homes, and of those taken. **Dense, cheap and full**
  (`dense_poor_full`): dense, 60% or more Low homes, 90% or more of them taken.

Map layer **Density** (`living_density`): every plot with homes outlined by its block's residents a
hectare, a white inner ring where the block is dense, cheap and full. `inspect` of a building has
`block_density`; the building card says "Block: N people a hectare, M% cheap homes".
The count is not written to a save while empty, and adding it changed nothing else: big82 run one
day on the build before and after gives the same fingerprint (8301685624ebac25).

## The tier reads density (phase 2)

- **A dense, full, cheap block stays cheap** (answer 3; `World::keeps_cheap`): no pressure to a dearer
  tier, never first in line, never refitted up; a land market sale rebuilds it Low (`sale_tier`); what
  still presses on it (a tower's shadow, a rezoning) presses at `1 / (1 + households / 20)` of the rate.
- **No net loss of homes** (`rebuild_tier_keeping_homes`): a block of homes is rebuilt at a dearer tier
  only if the new building holds at least as many homes (every home on a dense block, the lived-in
  ones elsewhere: a half-empty row of shacks on dear land may still become fewer, dearer flats); else
  a tier lower, else the rebuild waits (`held_for_homes_total`). An assembly holds at least the homes
  on its plots.
- **The Walled Quarter and the Shantytown** (the Kowloon and Patchwork looks) keep the Low tier on
  dense blocks of dear land (`look_tier_at`); they built Mid there before.
- **Where the Stacks may stand** (answer 5; `slum_look_allowed`): a building going up is drawn in a
  bottom-tier style (the Stacks, shacks, trailers, huts, the slum family) only on a low-density block
  away from towers, or anywhere in the Walled Quarter and the Shantytown. This replaces r25-tall's
  land-value rule (the flag is still `Building::prime_site`). A cheap block within 60 m of a tower
  outside those two quarters is refaced once (`reface_by_towers`: no longer drawn as the Stacks); a
  home built of real boxes stays the Stacks until it is sold.
- r25-tall's rule that made new Low homes on High land Mid is gone (answer 1).
- **A refit up keeps the homes** (`buildings::refit_split`): a full block of homes refitted a tier up
  in place has its flats split as far as it takes (a Low floor of 3 becomes a Mid floor of 3); a Mid
  block (two flats a floor) is not refitted to High (one). These refits were most of r25-tall's lost
  homes and dearer rents.

## Denser in place (phase 3)

`World::daily_split` (`world/estate/split.rs`), hashed draws, a few buildings a day:

- **Split flats** (answer 4; `Building::split` 0..2): a full block on a dense block, while cheap homes
  are short, is split a step: a Low floor holds 3, 4, then 6 homes (Mid 2, 3, 4), each x0.8, x0.6 the
  rent; per floor the landlord earns more, so rent per m2 rises (Hong Kong's subdivided flats). Joined
  back a step, slowly, once cheap homes are no longer short and the homes to lose stand free (nobody is
  put out). The card says "Split flats: 4 per floor (was 3)"; a walk-up draws steel cages over its
  windows with washing poles, and more air conditioners.
- **Rooftop storeys** (`Building::rooftop`, up to 2): a full cheap block on a dense block, where cheap
  homes are short or the block stays cheap, gets a storey on its roof within the height cap and the
  district's limit; a walk-up draws them as a layer of tin and board rooms.
- **The Walled Quarter and the Shantytown stack up**: a full cheap block of 6 floors or fewer on a
  dense block there rises up to 2 floors at a time, up to 4 over the street's cap (the Stacks grow into
  taller slum and walled-city styles), never torn down for a dearer tier.

## Towers (phase 4)

- **Near towers** (answer 7): a tower site's score gains 25% for each league tower or 30-floor building
  within 300 m (four at most); the 45 m gap stays.
- **Occupancy**: the score is divided by `1 + households / 20`, the households living within 45 m of
  the site. Car parks, offices and empty luxury score high; full blocks of families low.
- **Consent and holdouts** (answer 6): each plot with homes on a site refuses with a chance of 2% a
  household (at most 50%). A refusal passes the site over, or, three times in ten when it is one plot
  off the primary and the rest is still one compact skyscraper site, the tower rises round it: a
  **holdout** (at most one a tower, a news item). It sells 6-12 game days later, at twice its price,
  to the tower ("the money eventually wins"; its plot joins the plaza, its households get notice).
  The land market leaves a holdout alone meanwhile.
- **Air rights** (answer 7; `Policies::air_rights`, the District panel's "air rights" toggle, the
  `district` command's `air_rights`): in such a district a supertall (300 m and up) buys the air
  rights over every building against its site (a third of each one's price, a news item), and cannot
  rise where a neighbour will not sell. Off by default; which stories turn it on is for the story
  table.
- Kept from the review of r25-tall: a tower or headquarters site with a low-rise of another use
  against it is taken only when no clean one can be found (`other_use_low_rises_against`).

## Measured (phase 5): 30 game days, main against this lane

Copies of Harvey's big city (big82, loaded day 81) and island city (blas62, loaded day 64), run headless
30 game days (`crates/nd_procgen/examples/dense_probe.rs`, the same file built on main 87c3dfce and on
this lane; logs and end saves in `Q:/BUILD_CACHE/Heifung_District/runs/r25-dense/dense` and `saves/`).
Rent per m2: rent over the home's share of the plot area x floors x 0.6. The tick times were not taken
side by side (other agents' builds were running), so they compare only roughly.

| | big, main | big, lane | island, main | island, lane |
|---|---|---|---|---|
| population | 21,400 | 22,960 (+7.3%) | 21,419 | 22,673 (+5.9%) |
| homes (free) | 13,715 (3,874) | 14,268 (3,830) (+4.0%) | 10,588 (1,583) | 11,733 (2,264) (+10.8%) |
| homes Low / Mid / High | 5,221 / 5,529 / 2,965 | 6,095 / 5,242 / 2,931 | 3,579 / 5,495 / 1,514 | 4,262 / 5,667 / 1,804 |
| homeless: mean, max | 35.1, 495 | 17.3, 45 | 19.9, 255 | 7.7, 36 |
| mean rent | 35.9 | 36.1 (+0.6%) | 38.3 | 34.3 (-10.4%) |
| rent per m2 | 0.361 | 0.381 (+5.5%) | 0.482 | 0.408 (-15%) |
| treasury | 8,781,035 | 8,880,965 | 8,303,298 | 8,344,602 |
| people within 150 m of Kalexa Tower | | | 1,779 | 2,208 (+24%) |
| cheap homes on high-value land | 23 blocks (462 homes) | 66 (1,192) | 8 (168) | 40 (981) |
| the Stacks within 60 m of a league tower (outside the two quarters) | 0 | 0 | 0 (2 at load) | 1 (2 at load) |
| towers / headquarters started | 3 / 3 | 3 / 3 | 2 / 0 | 2 / 0 |
| demolitions: Redevelopment, Assembly, Landmark, Abandoned, Expansion | 100, 13, 24, 226, 91 | 94, 19, 23, 228, 92 | 75, 0, 15, 198, 82 | 111, 9, 11, 199, 84 |
| ms a tick (worst) | 77.4 (1,025) | 88.3 (1,084) | 88.5 (1,742) | 96.8 (2,698) |
| split / rooftop / stacked up / holdouts / air-rights plots | | 22 / 20 / 10 / 0 / 0 | | 5 / 14 / 14 / 0 / 0 |

Against the targets (homes and people within 3% of main or above, mean rent within 8%, no Stacks
within 60 m of a supertall outside the Walled Quarter and the Shantytown, Kalexa's neighbourhood not
below main's):
- Homes and population: met (above main on both).
- Mean rent: met on the big city (+0.6%); **missed on the island, 10.4% below main** (cheaper, not
  dearer: more cheap homes kept on dear land, 981 against 168, and 2,264 free homes against 1,583).
- Kalexa's neighbourhood: met (2,208 against 1,779).
- The Stacks beside a tower: **one left on the island**, Marrow Block, 3 floors of real boxes beside
  Kalexa Tower, there at load (a home built of real boxes is forced to the Stacks style and is not
  refaced; main's three-day rule rebuilt it). The tower shadow presses on it at the market's rate.
- Towers ran lower on the island (227 m and 167 m against main's 405 m and 494 m): their sites score
  lower where families live and take refusals; no holdout happened in either city in 30 days.
- The demo town's days 18-22 unemployment, 8 seeds: see `todo.md` (r25-dense).

One game day on big82: population 17,249 and treasury 5,465,971 on both; 78.7 ms a tick on the lane.
The first run of this lane (before the refit rule) lost homes as r25-tall did (big: 12,807, -6.6%, rent
+12%; Mid homes 1,773 against main's 5,529): full Mid blocks were being refitted to High in place (one
flat a floor where there were two), because r25-tall's stricter `short_of_cheap_homes` let more refits
through. A refit up now keeps the homes (see phase 2 above).

Pictures (`Q:/BUILD_CACHE/Heifung_District/shots/r25-dense`; "before" is main's 30-day end state, drawn by
this lane's game build, "after" this lane's): `before_/after_blas_kalexa_d30_{wide,close}` (Kalexa Tower's
neighbourhood), `before_/after_big_d30_{wide,close}` (the big city's supertalls), `before_/after_big_walled_d30_wide`
(its Kowloon quarter), `after_blas_density_layer` and `density_layer_big_firstpass` (the Density layer),
`after_split_day`, `after_split_night`, `after_split_card` (Habitat 25-D, split to 4 flats a floor: a fused
perimeter block, drawn as before; the card says it). No holdout happened in 30 days on either city, so
there is no picture of one.
