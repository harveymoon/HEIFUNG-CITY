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

## Measured (phase 5)

See the calibration section filled in at the end of the lane (below).
