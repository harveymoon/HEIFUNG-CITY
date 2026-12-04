# Info panes: what stays, what folds away, what goes (r27-panes, 2026-12-03)

Harvey, 2026-12-03, on a person's pane: "this is kind of a lot to parse on the info page ... can you
re-think all of these info panes? can you divvy up information that is useful and information that can
be removed? can we organize the information a bit better? can we make this info pane a bit wider? it
does feel a bit crunched and its not adjustable".

Pictures: `Q:/BUILD_CACHE/Heifung_District/shots/r27-panes/` (`before_*.png`, `after_*.png`,
`after_min_*.png` at the narrowest width, `contact_sheet.png`). City: a copy of DC2 at day 67.

## The one design (`crates/nd_app/src/ui/card.rs`)

Every side pane (person, building, vehicle, boat, drone, train, unit, box, food truck, road, toll booth)
is now one window (`inspector_window`) that reads the same way top to bottom:

1. **Header**: the name in the title size; what it is in one plain line (a person: "34, clerk at
   Halcyon Partners · high class · here since day 40"; a building: coloured chips for use, business,
   tier, district); what it is doing now in one larger cyan line ("Shopping for groceries: at Hex
   Grocer", "Open · 12 of 14 staff", "Under construction: 45%"); alarms as framed lines under it
   (eviction, off sick, hungry, dilapidated, underpowered, rezoned, a developer's offer, cut off).
2. **Actions**: one wrapping row of buttons (Follow, Zoom to, Talk, Diary, Gift, Flag; Bulldoze and
   Rush on a city building or site). Was: three rows at the top of the person pane, and at the very
   foot of the inspector, below a long card.
3. **Key facts**: a two-column grid in words ("Mood: unhappy", "Stress: a bit stressed: under the
   flight path, crime nearby", "Money: earns $178 a day, rent $76 a day; $38 saved"); the number on
   hover.
4. **Sections** the player opens: collapsing headers with a short note beside the title (so a shut
   one still says something: "Travel · 5 trips today and yesterday"). Their open/shut state is kept
   per kind of card, not per subject: shut Money on one shop and it stays shut on every shop.

The pane opens 440 points wide (was 340 for a person, 360 for the inspector) and its edges drag it
between 360 and 760; the width is kept for the session and saved in `settings.ron` (`pane_width`) for
the next run. Text: the theme's sizes only (title 22, lead 17, body 15, small 13); body text is ivory,
captions and notes a light grey, never the old dim `weak()` grey for figures.

## Person pane (`ui/person.rs`)

| Row today | Sort | Where now / why |
|---|---|---|
| Name (window title) | a | Header title, with the favourite star beside it |
| ☆ favourite, Diary, Talk, Flag for Claude (F8) | a | One actions row with Follow, Zoom to, Gift; "Flag (F8)" |
| Follow, Zoom to, Gift $1000 | a | Same actions row |
| Home / Work / Owns buttons | a | Under the actions, unchanged (links) |
| Talk with ... (the chat) | a (when on) | Under the facts while Talk is on, as before |
| Activity line + coming from / going to | a | Header status line, the places as buttons |
| Personality numbers (social 8% ...) | b/c | Words in "Who they are" ("Survivor: careful, curious"); the numbers in Details |
| Painted figure + appearance | b | "Who they are" (shut) |
| home: x · work: y (when one is missing) | c | Duplicate of the buttons and the what-line ("out of work", "homeless") |
| Job line with the commute | a | What-line (job), Facts "Commute"; full role line in Life |
| Artist line | b | Life |
| mood % · satiety % · class · arrived day | a in words / c raw | Facts "Mood", "Food" in words; class and arrival in the what-line; raw % in Details |
| Stress line (39%) | a | Facts "Stress" in words; % on hover and in Details |
| income · rent · savings · rent stress | a | Facts "Money" in words; rent stress as an alert |
| Eviction notice | a | Alert under the header |
| meals at home · hungry · owns car · owns bike | a | Facts "Food" and "Gets about"; hungry as an alert |
| bike: at home | b | Facts "Gets about" |
| Thought (quote) | a | Under the facts |
| SUPER-ELITE line | b | Life |
| household purse / pocket (ledgers) | b | Life, "Accounts" (each still folds out its moves) |
| Spotlight: route through the LLM mind | c | Details (a developer switch, kept reachable) |
| car: parked ... ; travel today and yesterday | b | Travel (shut) |
| places (n known), never again, knows ... | b | Social (shut) |
| people (friends, rivals), groups | b | Social (shut) |
| memories (n) | b | Memories (shut) |
| (new) the household's other members | b | Life: "Lives with" faces that select them |

## Building card (`ui/inspector/building.rs`)

| Row today | Sort | Where now / why |
|---|---|---|
| Name (Sunfield/Wind Park name) | a | Header title |
| Tenant: "Rents unit 2 in ..." | a | Under the title (link) |
| Tags: use, business, industry, tier, district | a | Header chips |
| "coming down" / "style · N floors · built day N" | a | Facts "Building"; demolition detail in Demolition |
| Cut off on foot / by road | a | Alert |
| About box (what it is, what it gives) | a | Under the actions |
| Mall / megablock / joined site | a | Unchanged, after Construction |
| City ground, out of the zoning + Bulldoze | a | Bulldoze in the actions row (the note in its hover) |
| Rave tonight | a | Under the alarms |
| ON FIRE | a | Status line |
| DILAPIDATED | a | Alert |
| Rezoned note, developer's offer | a | Alerts (amber) |
| Split flats, rooftop storeys, block density | b | Place and land |
| Demolition bar and lines | a | Demolition section (open) |
| Construction bar, done-by, hold-up, barge, carried, planned, deliveries, civic note, builder, materials | a | Construction section (open); Rush in the actions row |
| UNDERPOWERED | a | Alert |
| Dirty industry, unhappy neighbours, contamination | a | Pollution section (open, only when there is any) |
| Supertall height and rank | b | Place and land |
| BUSINESS figures (cash, today in/out, staff) | a | Facts "Staff", "Today", "Cash" |
| Cash-flow sparkline, business story, builders' jobs, merchant | b | Business section (open) |
| Rent line, account ledger | b | Money section (shut) |
| moved from ... | b | Business |
| stock (needs/sells) | b | Business, "Stock" (was a further fold) |
| UNITS grid | b | Units section |
| HOMES figures (let, residents, rent) | a | Facts "Homes", "Rent"; status line |
| JOBS line | a | Facts "Jobs" |
| Service / plant / battery / road access / fishing / ferry / rail / metro / cable / depot | b | "What it does" section (open) |
| Park, parking, bike racks | b | "What it does" |
| Place character, rating | b | Place and land |
| Owner, price, plots (estate) | b | Place and land (owner in the section's note) |
| WHAT STOOD HERE | b | History (shut) |
| Yards (out front, at the windows) | b | People |
| Staff by role | b | People |
| LIVE HERE / WORK HERE / IN NOW faces | b | People (shut; the counts in its note) |
| site: land value, rent, wage, condition, visitors, power, foot traffic | c (raw) | Place and land, "The lot" (condition in words as a fact) |
| Follow / Zoom to / Flag for Claude | a | Actions row under the header (was the foot) |

## Vehicle cards (`ui/inspector/vehicle.rs`)

Car, bus, lorry, taxi, emergency unit's car: the type line is the header title ("Bus on Line 3",
"Site lorry · flatbed"); the actions row now sits under the header and the speed line, before the
journey, driver, passengers and why-it-stands cards (all a: they say what it is doing). Parked car:
header title, the owner button and the tow/clamp state unchanged; actions at its foot (a short card).

## The other cards

Boat, drone, RV, delivery bot, box, food truck, emergency unit, train, metro train, ship: header
title in the shared size (they mixed `neon` 15 pt and lead 17 pt), the pane's width and resizing, and
the actions row at their foot (they are short; nothing on them is debug or duplicate, so nothing is
dropped). Road card and toll booth: header title and what-line, the side pane (they were `vscroll`
windows of their own size), actions row at the foot.

Districts and lines are not side panes: a district is a City Data page and the District tool's
sub-pane, a line the Lines window; both are wide pages already and are left as they are.

## Kept reachable

Nothing the panes stopped showing is lost: the raw figures are in Details / "The lot" or on hover,
and the remote `inspect` reply is unchanged. `inspect_keeps_every_field_the_panes_moved_or_dropped`
(`crates/nd_app/src/remote/dispatch.rs`) checks every field of a citizen's, a building's and a car's
reply is still there.
