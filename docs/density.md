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

## Real big-city density [r42-density]

From the Hong Kong run's realism review (items 1, 2 and 6): a 10-25 floor city on lawns, offices with
4-15 jobs on up to 5,000 m2 while thousands of homes stood empty, districts of homes with no shop and
of offices with no homes.

### Posts from floor area (`crates/nd_sim/src/posts.rs`)

A workplace's jobs were a count per floor (3 or 4 in a shop or office, 8 in a factory, whatever the
plot). They go by floor area now, in one place:

- **Floor area**: `Building::floor_area`, from the ground it stands on (`Building::ground`, all its
  plots, measured when it is built and once a day) and the share of it a floor covers (0.55; a podium
  0.9, the shaft on it 0.36).
- **A real place's posts**: `floor_per_post` in the business catalogue, gross m2 a post, by kind (the
  table below). Trades that work their ground (farms, pits, yards, parking lots) have none: their posts go
  by the plot as before.
- **How full it runs**: a place opens sparsely (an office a post every 60 m2, a street shop 50, a night
  out 100, a factory 8 a floor a plot: about what every place in town ran at before), and
  `World::open_posts` (once a day) lets a firm with every post filled take on up to 15% more on the
  floors it has: a factory while its trade pays, a shop or a kitchen when it takes 1.3 times what it costs
  (from 1.05 its trade pays for a second shop instead), an office while the town has people for the desks. The floor a post runs on is saved with the firm (`Building::post_m2`, `Unit::post_m2`).
- **Balance**: a day's new posts are at most a quarter of the hands there are (the jobless over 3%, and
  the grown-ups the empty homes would bring) and at most 250 (6% of the jobs of a town of 4,000, 1.3% of
  a city's of 18,700: a big city loaded with sparse offices fills them over weeks). When over 8% of the town's posts stand open, offices give
  up empty desks; nobody is let go for it. Office pay comes from clients out of town, as before, so a
  fuller office brings its people's pay, taxes and lunches into town and costs nobody here anything.
- **Room before building**: the desks the offices could still put in (`Economy::posts_room`) meet a
  shortage of jobs before new workplaces are built for it (`Economy::job_gap`), and never pull homes by
  themselves. A firm fills its floors before it rents the unit next door or adds a floor.
- **Worth**: a building is priced by its size (`Building::posts_as_opened`), not by how full its floors
  are, so a busy office is no harder to buy and rebuild than it was half empty.
- **Fear of crime** is per head where many live (`World::fear_at`: over 1,500 people within 150 m the
  heat of a hot spot is shared by them). Counted by the spot alone, the fullest blocks frightened their
  people most just for being full. Homes, livability, neighborhood petitions and what people think of a
  bar or a shop all read this one measure.
- **Older cities** load with exactly the posts they had (migration 30, "posts from floor area") and fill
  up from there.

The business card says "3,200 m2 of floor, a post every 41 m2; room for 150 more ...";
`inspect.business.posts_room` in the API.

Measured on main (hk_d10, big82, dc2_d68 and island_d108 as they load, together) and the real figure set:

| kind | places | floor m2 | posts | m2 a post on main | real, gross |
|---|---|---|---|---|---|
| Office | 1331 | 1,414,669 | 21,450 | 66 | 14 |
| Grocery | 844 | 272,169 | 5,078 | 54 | 25 |
| VertFarm | 67 | 64,254 | 1,534 | 42 | 50 |
| Fab | 53 | 52,517 | 1,008 | 52 | 40 |
| Venue | 50 | 102,885 | 839 | 123 | 25 |
| Feedlot | 85 | 37,670 | 827 | 46 | by its ground |
| Slaughterhouse | 18 | 36,833 | 626 | 59 | 40 |
| Parking | 226 | 180,920 | 624 | 290 | by its ground |
| Mill | 32 | 19,490 | 520 | 37 | 60 |
| Hotel | 16 | 29,242 | 506 | 58 | 40 |
| Diner | 120 | 27,042 | 460 | 59 | 15 |
| ContainerYard | 54 | 26,369 | 456 | 58 | by its ground |
| Refinery | 28 | 18,419 | 440 | 42 | 100 |
| CargoHub | 16 | 10,037 | 384 | 26 | by its ground |
| Contractor | 16 | 21,167 | 360 | 59 | by its ground |
| Bottler | 16 | 13,468 | 338 | 40 | 55 |
| TowYard | 32 | 24,028 | 316 | 76 | by its ground |
| BowlingAlley | 22 | 25,446 | 309 | 82 | 80 |
| BikeShop | 28 | 15,417 | 283 | 54 | 40 |
| Bakery | 37 | 15,874 | 276 | 58 | 20 |
| Gym | 32 | 26,639 | 274 | 97 | 55 |
| NoodleBar | 54 | 23,891 | 273 | 88 | 15 |
| Brewery | 12 | 14,832 | 234 | 63 | 60 |
| ArtStudio | 15 | 12,978 | 224 | 58 | 40 |
| Arcade | 42 | 16,794 | 213 | 79 | 40 |
| Theatre | 13 | 20,119 | 206 | 98 | 50 |
| Smelter | 2 | 11,413 | 205 | 56 | 90 |
| Mechanic | 18 | 16,694 | 200 | 83 | 45 |
| BubbleTea | 47 | 9,127 | 190 | 48 | 12 |
| ProteinVat | 18 | 7,791 | 144 | 54 | 60 |
| OilWell | 15 | 7,166 | 144 | 50 | by its ground |
| KaraokeBox | 16 | 12,728 | 138 | 92 | 30 |
| BeachResort | 6 | 36,087 | 133 | 271 | 60 |
| Dairy | 16 | 5,831 | 128 | 46 | 60 |
| GrainFarm | 16 | 8,070 | 128 | 63 | by its ground |
| CarDealer | 14 | 24,146 | 123 | 196 | by its ground |
| FleetLot | 15 | 6,530 | 120 | 54 | by its ground |
| Bar | 13 | 11,063 | 115 | 96 | 18 |
| PizzaPlace | 22 | 5,851 | 114 | 51 | 15 |
| FoodHall | 29 | 6,598 | 111 | 59 | 15 |
| Assembly | 5 | 4,082 | 106 | 39 | 35 |
| SeafoodRestaurant | 6 | 4,086 | 94 | 43 | 18 |
| FineDining | 12 | 8,340 | 90 | 93 | 15 |
| Distillery | 7 | 3,360 | 88 | 38 | 60 |
| PierRestaurant | 7 | 11,568 | 80 | 145 | 18 |
| Cinema | 7 | 5,072 | 74 | 69 | 70 |
| TaxiCompany | 12 | 4,916 | 72 | 68 | by its ground |
| GarmentWorkshop | 4 | 4,669 | 72 | 65 | 25 |
| StreetFood | 11 | 5,192 | 65 | 80 | by its ground |
| FreightForwarder | 5 | 3,958 | 62 | 64 | 40 |
| GadgetShop | 9 | 3,851 | 58 | 66 | 30 |
| ComedyClub | 9 | 3,956 | 57 | 69 | 25 |
| DrugMaker | 5 | 3,258 | 56 | 58 | 45 |
| BeachBar | 2 | 6,726 | 51 | 132 | 18 |
| SawMill | 4 | 1,653 | 48 | 34 | 60 |
| TextileMill | 3 | 2,604 | 48 | 54 | 50 |
| ConcertHall | 4 | 3,240 | 44 | 74 | 50 |
| Gallery | 6 | 5,365 | 42 | 128 | 60 |
| StripMine | 1 | 5,513 | 40 | 138 | by its ground |
| Marina | 8 | 8,606 | 36 | 239 | by its ground |
| FishingPort | 2 | 3,120 | 34 | 92 | by its ground |
| BatchingPlant | 4 | 1,650 | 32 | 52 | by its ground |
| BoatRental | 5 | 6,195 | 28 | 221 | by its ground |
| GolfRange | 3 | 6,776 | 27 | 251 | by its ground |
| ClothesShop | 3 | 1,336 | 26 | 51 | 30 |
| Pharmacy | 4 | 1,892 | 25 | 76 | 25 |
| Quarry | 3 | 1,355 | 24 | 56 | by its ground |
| FishMarket | 1 | 1,346 | 24 | 56 | 25 |
| FastFood | 5 | 1,586 | 17 | 93 | 15 |
| ChickenFarm | 2 | 1,089 | 16 | 68 | by its ground |
| FashionWholesaler | 1 | 984 | 16 | 62 | 35 |
| FishPlant | 1 | 235 | 16 | 15 | 40 |
| Bookshop | 2 | 908 | 16 | 57 | 35 |
| CowFarm | 2 | 674 | 16 | 42 | by its ground |
| Fishery | 1 | 375 | 16 | 23 | by its ground |
| BuildersMerchant | 2 | 2,609 | 14 | 186 | 60 |
| CementWorks | 1 | 405 | 8 | 51 | 90 |
| ScrapYard | 1 | 317 | 8 | 40 | by its ground |
| Cafe | 1 | 26 | 6 | 4 | 15 |

### Podium towers (`crates/nd_sim/src/podium.rs`, `world/estate/podium.rs`)

- **Where**: `World::tall_floors_at` scores a lot: its land value, plus the district look (Kowloon 0.25,
  Skyline Luxe 0.2, Empire and Neon strip 0.1, Tech campus 0.05, no look -0.05; the low looks never),
  plus up to 0.25 for a busy street. From 0.75 it builds 30 floors, at 1.25 60, under every height
  limit and no higher than a town of its size carries (`towers::height_for_population`; none under 1,200
  people, before the land pressure is measured, beside a mansion, under a deck, on a gravel road or in
  a historic district).
- **When**: `World::homes_wanted`: ten days of today's growth, or the people the open jobs and empty
  desks would bring (at most a quarter of the homes there are, and 1,500), and 8% spare, less the homes
  going up and those free (of the expensive apartments only a twelfth: `Economy::homes_open`). Offices (`offices_wanted`) only when the desks the town's offices could still put in are under
  a quarter of its jobs.
- **What**: apartments over shops, on land zoned for homes and on shop land too while offices are not wanted
  (so a business district has people living in it); offices over shops when they are. Ground the player
  set aside for offices takes offices only.
- **The site**: up to 6 plots next to each other, 520 m2 at least and 1,100 wanted, 16 m each way; low
  buildings (14 floors at most) nobody lives in are bought. Occupied blocks stay the land market's, at its
  calibrated rate; when one is sold on such land the tower goes up there.
- **Who builds**: empty plots at once (`develop`; an empty plot for homes on such land waits while the
  town would not fill a tower, ten days at most from the first builder who came for it
  (`World::waits_for_tower`, `TOWER_WAIT_DAYS`), then takes an ordinary building; its card says until
  when), the densifying developers' few a day (`densify`),
  the land market's sales (`buy_out_step`). It replaces the step-by-step rebuilds on such land.
- **In it**: a podium of 3-6 floors (a ninth of its floors) with a row of shops on every street it stands
  on (`zoning::street_edges`: both, on a corner plot) and two big ones over them, let like any units; apartments of 45, 65 or 100 m2 gross by tier in the shaft, or offices.
- **Drawn** by `nd_procgen` `buildings/podium.rs` (style `PodiumTower`); in the Empire District as the
  setback tower. Its building site goes up in the same shape (`construction::shaped_site`): the podium
  first, then the slender tower, the crane beside it on the podium.

`inspect.building.land.tower_plan` says what a lot would get, or why nothing.

### Shops in reach, and courts

- `World::let_to_the_street` (daily, before the owners' own lets): shops under homes follow the people who
  live around them. A block of apartments with an empty shopfront lets it where more than 90 people live within
  150 m for every shop open there (Hong Kong's old districts have one for every 80 to 100), or in the
  block itself for every shop open in it (a tower keeps its podium), the shortest first, eight a day at most, to a kind that pays its way in town and the street has fewest of.
  First of all come homes with no food shop within 300 m (120 people or more): they get a grocer.
  The owners' own lets still go by the whole city's market, which held every shopfront empty for days
  while a dozen grocers were being built elsewhere or shelves across town were full.
- Leftover ground inside a dense block (`World::court_parcels`, `DenseGround::encloses`: five buildings
  or more on three sides or more, 4 floors on average) is drawn paved: a service court, or on a big
  one a pocket park with a ball court, planters and benches (`vacant::generate_court`). Empty lots there
  the same, and the ground around the buildings is paved to the lot lines (`LotFill::Court`).

### Measured

The same saves run by main's code and by this branch's (a core figure is the mean of the 25 fullest 64 m
cells; everyone is within 300 m of an open food shop in every row, on main too):

| city | people | homes (free) | jobs (free) | jobless | office m2 a post | floors: top / mean / blocks of 20+ | residents, workers a ha (core) | home blocks with an open shop | treasury |
|---|---|---|---|---|---|---|---|---|---|
| Hong Kong, day 10 + 25 days: main | 10,046 | 5,714 (1,284) | 7,434 (257) | 1.5% | 62.3 | 29 / 7.3 / 6 | 765, 339 | 127 of 271 | 2,838,894 |
| Hong Kong, day 10 + 25 days: now | 12,842 | 6,744 (1,038) | 9,354 (201) | 5.3% | 46.2 | 41 / 8.0 / 10 | 857, 428 | 173 of 276 | 3,639,637 |
| big82 + 5 days: main | 19,189 | 12,285 (3,060) | 12,697 (0) | 0.7% | 62.5 | 70 / 5.2 / 13 | 655, 351 | 177 of 1,102 | 5,976,216 |
| big82 + 5 days: now | 19,678 | 12,210 (2,785) | 13,086 (4) | 0.0% | 64.2 | 70 / 5.2 / 13 | 655, 353 | 200 of 1,096 | 5,987,923 |
| island_d108 + 5 days: main | 22,031 | 10,829 (1,204) | 16,196 (0) | 5.8% | 77.9 | 89 / 5.6 / 29 | 972, 530 | 245 of 881 | 9,703,086 |
| island_d108 + 5 days: now | 22,902 | 10,923 (901) | 17,699 (13) | 0.0% | 67.3 | 89 / 5.6 / 29 | 1043, 594 | 273 of 879 | 9,733,995 |
| dc2_d68 + 5 days: main | 30,256 | 18,452 (4,894) | 21,506 (143) | 0.1% | 61.4 | 70 / 5.2 / 34 | 693, 508 | 168 of 1,567 | 6,527,964 |
| dc2_d68 + 5 days: now | 32,397 | 18,579 (4,076) | 23,286 (469) | 0.1% | 57.6 | 70 / 5.2 / 34 | 715, 534 | 210 of 1,571 | 6,613,622 |
| demo town 7, 14 days: main | 3,034 | 2,295 (1,009) | 1,375 (0) | 23.4% | 74.6 | 9 / 4.1 / 0 | 217, 96 | 54 of 201 | 221,542 |
| demo town 7, 14 days: now | 4,798 | 2,246 (219) | 2,819 (0) | 3.4% | 31.5 | 12 / 4.2 / 0 | 353, 224 | 83 of 196 | 367,124 |
| demo town 3, 14 days: main | 3,072 | 2,243 (948) | 1,703 (0) | 15.8% | 74.5 | 11 / 4.2 / 0 | 231, 116 | 51 of 196 | 231,517 |
| demo town 3, 14 days: now | 3,954 | 2,211 (545) | 2,261 (0) | 5.3% | 34.6 | 11 / 4.1 / 0 | 282, 175 | 84 of 195 | 318,386 |
| generated city, 40 days: main | 16,635 | 13,173 (6,105) | 11,505 (382) | 0.0% | 54.2 | 19 / 6.0 / 0 | 443, 392 | 183 of 1,211 | 7,289,878 |
| generated city, 40 days: now | 20,098 | 12,953 (4,431) | 13,663 (1,114) | 0.1% | 44.8 | 26 / 6.4 / 9 | 526, not measured | 297 of 1,057 | 7,789,490 |
| big82 + 1 day: main | 17,409 | 10,341 (1,650) | 11,407 (249) | 0.0% | 65.3 | 70 / 5.1 / 13 | 603, 330 | 149 of 951 | 5,403,584 |
| big82 + 1 day: now | 17,395 | 10,341 (1,653) | 11,410 (253) | 0.0% | 65.5 | 70 / 5.0 / 13 | 602, 328 | 149 of 954 | 5,404,622 |
| island_d108 + 1 day: main | 21,125 | 10,458 (1,285) | 15,990 (136) | 4.1% | 68.1 | 81 / 5.4 / 28 | 917, 502 | 257 of 882 | 8,802,512 |
| island_d108 + 1 day: now | 21,125 | 10,458 (1,285) | 15,990 (136) | 4.1% | 68.1 | 81 / 5.4 / 28 | 917, 502 | 257 of 882 | 8,802,508 |
| dc2_d68 + 1 day: main | 27,372 | 17,261 (4,933) | 18,642 (208) | 0.0% | 62.1 | 70 / 5.2 / 25 | 636, 454 | 161 of 1,511 | 5,261,771 |
| dc2_d68 + 1 day: now | 27,454 | 17,261 (4,922) | 18,666 (193) | 0.0% | 62.3 | 70 / 5.2 / 25 | 635, 455 | 161 of 1,511 | 5,261,550 |

Hong Kong after those 25 days has 10 podium towers of 33 to 48 floors, five of them open, where main has
none; their shops are let and staffed within about four days of opening. The big cities load as they were and change
over weeks: no podium tower started in their first five days, because homes stand empty there.

A generated city fills with walk-ups in its first two weeks, before its land is worth a tower, and then
a third of its homes stand empty (on main nearly half): by day 40 it had no podium tower. Towers come
once a town would fill them. Its most expensive empty plots wait ten days at most for one: on day 40, 74
street plots for homes stand empty, 25 of them waiting (main 50; while they waited for good 158, 116 of
them held, and 18,501 people).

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
- **No net loss of homes** (`rebuild_keeping_homes`): a block of homes is rebuilt at a dearer tier
  only if the new building holds at least as many homes as it had, every home counted, taken or free
  (fix pass: the first version counted only the lived-in ones off dense blocks, a quiet rereading of
  answer 3); the developer may build higher, up to the plot's and the street's cap, to keep them at
  the dearer tier; else a tier lower, else the rebuild waits (`held_for_homes_total`). An assembly
  holds at least the homes on its plots.
- **The Walled Quarter and the Shantytown** (the Kowloon and Patchwork looks) keep the Low tier on
  dense, full, cheap blocks of dear land (`look_tier_at`); they built Mid there before. (Fix pass: the
  first version did so on any counted block, an empty one too, so the two quarters built every new
  block of homes cheap, three flats a floor for main's two, and those cheap homes stood a fifth empty.)
- **Where the Stacks may stand** (answer 5; `slum_look_allowed`): a building going up is drawn in a
  bottom-tier style (the Stacks, shacks, trailers, huts, the slum family) only on a low-density block
  on land under `SLUM_MAX_LAND_VALUE` away from towers, or anywhere in the Walled Quarter and the
  Shantytown (the flag is `Building::prime_site`). Fix pass: the land-value floor is back (flag 10:
  never on high-value land); without it an empty or new block downtown counted as low density and got
  the Stacks. A cheap block within 60 m of a tower outside those two quarters is refaced once
  (`reface_by_towers`: no longer drawn as the Stacks); a home built of real boxes there is reclad: its
  boxes go back to the yards (`salvage_home`) and it stands on as a walk-up with its homes and tenants
  (`box_homes_reclad_total`; Marrow Block beside Kalexa Tower was one).
- r25-tall's rule that made new Low homes on High land Mid is gone (answer 1).
- **A refit up keeps the homes** (`Building::refit_split`): a full block of homes refitted a tier up
  in place has its flats split as far as it takes (a Low floor of 3 becomes a Mid floor of 3); a Mid
  block (two flats a floor) is not refitted to High (one). These refits were most of r25-tall's lost
  homes and dearer rents. [r39-hunt] (BH-7) Counted on the building's own homes: a one-story cheap
  block has 6 homes on its one floor, and no Mid split holds 6 a floor, so it is never refitted to
  Mid in place. It waits for redevelopment (before, it was refitted to 3 homes with 6 households in
  them).

## Denser in place (phase 3)

`World::daily_split` (`world/estate/split.rs`), hashed draws, a few buildings a day:

- **Split flats** (answer 4; `Building::split` 0..2): a full block on a dense block, while cheap homes
  are short, is split a step: a Low floor holds 3, 4, then 6 homes (Mid 2, 3, 4), each x0.8, x0.6 the
  rent; per floor the landlord earns more, so rent per m2 rises (Hong Kong's subdivided flats). Joined
  back a step, slowly, once cheap homes are no longer short and the homes to lose stand free (nobody is
  put out). The card says "Split flats: 4 per floor (was 3)". Drawn on every residential style
  (`nd_procgen/src/buildings/denser.rs`, from the finished mesh's walls): steel cages over windows,
  each with a lit room behind and a washing pole above, and air conditioners, more the further it is
  split. A home built of real boxes is never split or stacked up (its boxes are what it holds).
- **Rooftop storeys** (`Building::rooftop`, up to 2): a full cheap block on a dense block, where cheap
  homes are short or the block stays cheap, gets a storey on its roof within the height cap and the
  district's limit; every style draws them as a layer of tin and board rooms over the main roof, each
  with a lit window (the mass is drawn that many floors lower).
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
  to the tower ("the money eventually wins"; its plot joins the plaza, its households get notice):
  the asking price as in any sale, the premium from the tower developer's account to the holdout's
  owner (`holdout_premiums_paid`). Rare: on the island at day 94 one of about 200 ordered towers met
  one (`examples/dense_holdout.rs`), so none happened in 30 days on either city.
  The land market leaves a holdout alone meanwhile.
- **Air rights** (answer 7; `Policies::air_rights`, the District panel's "air rights" toggle, the
  `district` command's `air_rights`): in such a district a supertall (300 m and up) buys the air
  rights over every building against its site (`AIR_RIGHTS_SHARE`, 35% of each one's price, paid by
  the tower's developer to each neighbour's owner; `air_rights_paid`; a news item), and cannot
  rise where a neighbour will not sell. Off by default; which stories turn it on is for the story
  table.
- Kept from the review of r25-tall: a tower or headquarters site with a low-rise of another use
  against it is taken only when no clean one can be found (`other_use_low_rises_against`).

## Fix pass (2026-12-02): what changed and the numbers again

The review said do not merge: island rent 10.4% under main, a box-built Stacks beside Kalexa Tower,
the demo town's unemployment 3 points over main, holdout premiums and air rights never paid, the
split look drawn only on walk-ups. Changed:

- **The demo town's unemployment** was bisected (`examples/dense_diag.rs`, 16 seeds a run, each switch
  in turn; days 18-22): main 7.1%, the lane 10.2%; without the density rules 11.9%, without split flats
  11.6%, without the style rule 12.3% (8 seeds each: none of them); main's three-day rule back for
  everything 8.4%, **for businesses only 6.6%**. The land market had replaced main's rule that a cheap
  shop, workshop or venue on high-tier land is rebuilt at the land's tier on its third day there; at a
  few a year (none under 12 game days old) a fast-growing town's jobs fell behind its people (job places
  on day 22: 2,274 against main's 2,436). That rule is back for businesses (`daily_update`,
  `business_rebuilds_total`); blocks of homes stay with the land market's calibrated rate. Demo town
  after the fix, 16 seeds: **6.6%** (main 7.1%), businesses closed 42.1 (main 41.9); seeds 1, 5, 6:
  5.8%, 11.5%, 3.7% (main 7.6%, 7.7%, 2.3%). Single seeds swing from 2% to 16% either way.
- **Island rent.** Where the cheap homes came from: the Walled Quarter's and the Shantytown's looks
  built every new block of homes Low on any counted block (three flats a floor for main's two), not only
  on dense, full ones as the brief said; those homes stood a fifth empty and the rent market pulled every
  tier down. Now only on dense, full, cheap blocks (`look_tier_at`). (Tried and dropped: cutting what a
  rebuild is worth in a glut of its tier, which kept more cheap homes and lowered rents further; a
  vacancy gate on building a cheaper tier, which never fired.)
- No net loss of homes counts every home (answer 3), and a rebuild may rise to keep them at the dearer
  tier; the Stacks have their land-value floor back; box homes beside a tower are reclad; box homes are
  never split or stacked; the holdout premium and air rights are paid through the ledger to the owners;
  the split and rooftop look is drawn on every residential style; the building card works its
  redevelopment note out once a game hour.

30 game days, both cities, this lane against main a558c562 built from the same probe
(`crates/nd_procgen/examples/dense_probe.rs`; logs `Q:/BUILD_CACHE/Heifung_District/runs/r25-dense/fix3/runs`,
end saves `saves/f3main_*`, `saves/f3v6_*`):

| | big, main | big, lane | island, main | island, lane |
|---|---|---|---|---|
| population | 21,698 | 22,048 (+1.6%) | 21,763 | 22,683 (+4.2%) |
| homes (free) | 13,687 (3,684) | 14,187 (3,965) (+3.7%) | 10,631 (1,501) | 11,606 (2,053) (+9.2%) |
| homes Low / Mid / High | 5,140 / 5,558 / 2,989 | 5,734 / 5,584 / 2,869 | 3,468 / 5,641 / 1,522 | 3,940 / 5,857 / 1,809 |
| homeless: mean, max | 34.4, 477 | 18.2, 56 | 17.0, 265 | 6.2, 46 |
| mean rent | 36.4 | 35.3 (-3.0%) | 37.5 | 36.8 (-1.9%) |
| rent per m2 | 0.368 | 0.372 (+1.1%) | 0.478 | 0.452 (-5.4%) |
| treasury | 8,716,347 | 8,745,034 | 8,265,964 | 8,398,532 |
| people within 150 m of Kalexa Tower | | | 2,006 | 2,167 |
| cheap homes on high-value land | 18 blocks (276 homes) | 65 (937) | 9 (216) | 36 (915) |
| the Stacks within 60 m of a league tower (outside the two quarters) | 0 | 0 | 0 (2 at load) | 0 (2 at load) |
| the Stacks on high-value land (outside the two quarters) | 0 | 0 | 2 | 6 (8 at load; all box-built, from before) |
| towers / headquarters started | 3 / 3 | 3 / 3 | 2 / 0 | 2 / 0 |
| tower heights started | 320, 320, 320 | 320, 319, 320 | 405, 494 | 227, 170 |
| demolitions: Redevelopment, Assembly, Landmark, Abandoned, Expansion | 106, 11, 24, 231, 88 | 106, 14, 23, 239, 94 | 73, 0, 15, 193, 76 | 118, 6, 12, 190, 79 |
| land market sales / other buy-outs in 30 days | 0 / 28 | 81 / 28 | 0 / 26 | 73 / 41 |
| split / rooftop / stacked up | | 19 / 29 / 6 | | 6 / 7 / 11 |

Against the targets: homes and population above main on both cities; mean rent within 8% on both
(-3.0%, -1.9%); no Stacks within 60 m of a supertall outside the two quarters; Kalexa's neighbourhood
above main's. Notes:
- **Redevelopment on the island** (118 against 73): main's count is its three-day rule's; the lane's is
  the land market's 73 sales plus the densifying developers' buy-outs of empty blocks (41 against main's
  26). The 73 sales match the calibration: at the end the island has 191 buildings under pressure whose
  yearly rates add up to 2.05 sales a game day (62 in 30 days; 2.65 a day on main's end state, 80),
  `examples/dense_find.rs`.
- **Tower heights** (the island's first tower stands on the same site in both runs, 1,626 m²): main put
  405 m on it; r25-tall's site rule (Harvey's flag 10, "a supertall buys the plots its foundation
  needs", `towers::site_area_for`: base and podium a fifteenth of the height each way) lets that site
  carry 227 m. The second tower went to another site (the occupancy divisor and the clustering bonus):
  170 m on 1,069 m², against main's 494 m on 1,861 m² (main's carries 249 m by the same rule). Dials for
  Harvey: `site_area_for`'s curve and `TOWER_MAX_LOTS` (height), `TOWER_MOVERS_HALF` (20) and
  `REFUSE_PER_HOUSEHOLD` (2%) (where they go).
- **Holdouts and air rights**: none in 30 days (no air-rights district is on; a holdout is about one in
  200 tower starts on the island). One was ordered for the picture (`examples/dense_holdout.rs`): Cinder
  Hive (5 floors, 14 households) beside Zenith Point; the whole path is tested
  (`a_tower_rises_round_a_holdout_which_sells_in_the_end_at_twice_its_price`,
  `a_supertall_pays_its_neighbours_for_their_air_rights_only_where_the_district_asks`).
- **Tick time side by side** (both builds running at once on the same machine): one game day on big82,
  73.4 ms a tick on main and 70.8 ms on the lane (worst 840 and 884 ms), population 17,207 and treasury
  5,463,442 on both; two days on blas62, 65.1 and 66.8 ms (worst 398 and 298). The 30-day runs (not
  started together) gave 85.6 and 74.9 ms (big), 91.7 and 83.8 ms (island).

Pictures (`Q:/BUILD_CACHE/Heifung_District/shots/r25-dense/fix3`, "before" main's end state, both drawn
by this lane's game build): `before_/after_blas_kalexa_d30`, `before_/after_big_d30`,
`before_/after_walled_close` (the big city's Walled Quarter, its blocks stacked 6 to 8 floors),
`before_split_day`, `after_split_day`, `after_split_night`, `after_split_card` (Habitat 37-E, split once:
cages over its windows), `holdout_wide`, `holdout_sw`, `holdout_y3.0` (the holdout outlined beside
Zenith Point). By night the cages read as dark grilles: the lit room behind them does not show.

## First pass (2026-12-01, before the fix pass)

### Measured (phase 5): 30 game days, main against this lane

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
