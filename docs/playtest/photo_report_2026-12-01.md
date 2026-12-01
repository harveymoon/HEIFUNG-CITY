# Photographer's tour, round 25 (2026-12-01)

Cleanup round 25 photographer. Build: heifung_city_photo.exe, the current main (fast profile) with all of round 25 merged so far, run from Q:/BUILD_CACHE/Heifung_District/runs/r25-photo with ND_HOME set there and remote port 6203. Harvey's own game and saves were not touched.

Tour: (1) Harvey's newest city (the island city, the save's clock is day 94) by day, at night, in walk and drive mode; (2) road works and rezoning on a copy of it; (3) the big city (big82, 'pit', day 82); (4) the two real places, 33.792N 118.380W (15.6 km) and 9.364N 79.874W (10.8 km), each started with the demo district and run two game days.

The run was split in two: an earlier run took stops 1 and 2 (06:40-06:56) and was stopped by a usage limit; this run reviewed those pictures and took stops 3 and 4. No device-lost crash this time. 70 pictures are used below (1760 x 1100, UI hidden unless the UI is the subject); the beautiful ones are also in shots/r25-photo/beautiful.

Pictures: `Q:/BUILD_CACHE/Heifung_District/shots/r25-photo/<name>.png` (outtakes in `extra/`, full-size beautiful views in `beautiful/`). Tour PDF: `photo_tour_r25.pdf` in the same folder.

## Findings (worst first)

| # | How bad | Where | What | Picture | New or known |
|---|---|---|---|---|---|
| 1 | bug | Island city, the Stacks island at the Cinder Towers site (-1616,-153) | The orbit camera can sit inside the island's hill: the picture shows the ground's grey underside and slabs of slope floating in the air. Taken with the remote camera (distance 200, pitch 0.5); check whether the mouse camera can get there too and keep the eye above the ground. | a11 | new |
| 2 | bug | Walk mode, island city and site B | Walk mode sets the eye down against whatever is there: a blank wall at (-176,640) (w01), pressed against a concrete column by the south pier at (4,940) (extra/w05.png), a shop awning on site B (no picture kept). The eye should step out to open pavement. Walk mode also stays on through New Game, and a remote camera call with look_at and distance in walk mode does not leave it (the first site B 'orbit' pictures came out at street level). | w01 | new |
| 3 | looks wrong | Real places, both sites | Far towns float. Their silhouettes (by day) and their lights (at night) sit above a band of fog with nothing under them, so they read as towns in the sky. | sa01, sa12, sb04, sb11 | new (that far skylines show on a real site is known: r25-site) |
| 4 | looks wrong | Site 33.792N, outside the bought square | Land past the starting square is a smooth, bright, even green: no trees, no land-cover colours, no cliffs at the coast. Trees stop dead at the edge of the land owned. | sa06, sa08 | partly known (r25-site: forest not rebuilt on bought tiles; coarse far land) |
| 5 | looks wrong | Site 9.364N, all round the start | Forests and land-cover patches end in long straight lines, like the edges of a grid, and pale bands cross the land in straight stripes. | sb01, sb02, sb03 | new |
| 6 | looks wrong | Site 9.364N | A tropical monsoon place with 36% trees and 12% mangroves reads as dry savanna: sandy blotches, scattered trees, a bare beach. No mangroves at the coast. | sb02, sb05, sb06, sbw3 | new |
| 7 | looks wrong | Site 9.364N (rain) and big city (ash) | Rain and ash from a high camera: rain draws as white streaks hundreds of metres tall that look like poles; ash flakes draw as large white squares over the whole map. (The round 17 fix only fades drops and flakes within a few metres of the eye.) | sb09, sb01, big_scout | new |
| 8 | looks wrong | Island city, league glass tower at (-176,576) | At night the glass tower has no lit rooms at all while every neighbour shows warm room light. Office windows elsewhere now look right (see n02, n08). | n03 | new |
| 9 | looks wrong | Island city, plaza east of the ferry terminal (~(60,860)) | The big square is a field of tall red, orange and yellow poles on blocks among rows of small grey blocks (they may be bollards or seats, but read as stubs). Food trucks and people are on it, yet it reads as a site with foundations and posts, not as a public square: no shade, nothing that clearly says seat. | a14, b07 | new |
| 10 | looks wrong | Site 33.792N, highway east of the start | The highway's retaining wall is a white saw-tooth along the hill. | sa10 | new |
| 11 | looks wrong | Site 33.792N, railway north of the start (-800,-1100) | The railway climbs the hill in tight hairpins through the forest. No train can take those bends. | sa11 | known (r25-site review: steep routed railways) |
| 12 | looks wrong | Site 9.364N, ponds south of the start | Shallow ponds have stair-step outlines with bright cyan rims. | sb03 | known (r25-site: outlines traced at 10 m) |
| 13 | looks wrong | Site 33.792N, demo district | The demo district grew slowly: at day 3 07:21 no one lived there, 231 building sites, 32 of them waiting for materials (site 9.364N had 56 people at day 3). The 370 m climb across the start may make every delivery long. | sa05 | new (known, maybe part of it: no branch line on a site, r25-site) |
| 14 | looks wrong | Island city, (-150,650) | A tower crane's jib runs across the next glass tower. | c06 | known (r25-art review: jib can swing over neighbours) |
| 15 | idea | Site 33.792N, east | 65% of this place is real built-up land, which becomes empty grass: looking east the plain is empty to the horizon. Fields, scrub or far-town silhouettes would make it read as a place. | sa09 | empty built-up land is by design (r25-site); the idea is new |
| 16 | idea | Big city at night from 1.5 km | Under the volcanic haze the city at night is a dark smudge; close up it is lovely (big07). Let the lights carry further through the haze. | big06 | new |
| 17 | brand check | Site 33.792N demo district, (280,100); big city | 'Fulcrum Capital' on a facade: real investment firms use this name. 'Kalexa Tower' sounds close to Alexa. Both low risk; worth a look. Also: the big city's district 'Capsule Corp' (big04) has the name of the company in the Dragon Ball comics; it is a district name in the big82 save, not in the game's name lists. | sa18, big04 | new |

## What round 25 fixed, seen working

- **Ferry piers** (a03, a05, c01, n04): Riders stand on the pier decks and on the ferries, none in the water.
- **Airfield** (a06, b11): Kessler Airfield is built (day 64) and running: 4 of 36 flights today, 1,674 passengers yesterday, 140/140 staff.
- **Island sites** (b04, b05): Island building cards say what they wait for: Habitat 28-B 'waiting for materials for the fit-out (1 crates paint), 1 load in a ship's hold'.
- **Hilltop park** (b10): Aurora Garden can be clicked and shows its card; the trees stand upright on the slope.
- **Office windows at night** (n02, n08): Room light now: white and warm panes, a few coloured ones on the neon strips.
- **Road works and rezoning** (r02, r03, r04, r05): The plan bar lists the buildings that would come down, the map outlines them, Implement asks 'Demolish them?'; a repaint keeps 12 buildings as non-conforming; a small road lists only the one building it crosses.

## 1. Harvey's newest city (island city, day 94)

### Arrival

Pictures: a01.png

The whole island from the south-west. Downtown's needle towers in the middle, the ring roads east, the airfield on the flat north end, small islands round it. Morning haze, calm sea.

*Scale and look:* Right at real scale: the island is about 3.5 km long; the towers rise 300-400 m and read as such against the hills.

### Ferry piers by day

Pictures: a03.png, a05.png

The south pier at (4,977) and the west terminal at (-685,804). Riders stand on the deck in a line and on the ferry, nobody in the water any more. The west terminal has two ferries and a small boat dock.

*Scale and look:* Right; the pier looks a sensible length for a passenger ferry.

### Ferry terminal roof

Pictures: c01.png

Close over the south terminal: a curved glass-and-steel roof on a paved forecourt, the pier behind with the ferry alongside and people on the deck, cyclists on the road under the footbridge.

*Scale and look:* Right, and it looks good.

### Ferry pier at night

Pictures: n04.png

The same pier at 21:00: riders still on the deck, the terminal dark but the pier readable. The pier and terminal could have a few lamps.

*Scale and look:* Right.

### Airfield

Pictures: a06.png

Kessler Airfield on the north flat: one runway, terminal with a neon strip, hangars, tower, a big car park. It is finished (built day 64), no longer stuck at 0%.

*Scale and look:* Right at real scale for a regional field with one runway.

### Airfield card

Pictures: b11.png

The card: 4 of 36 flights today, 1,674 passengers yesterday, 39 noise complaints, next flights listed. (At night, in an outtake, the apron and runway lights read well.)

*Scale and look:* Right.

### Island building sites

Pictures: b04.png, b05.png

Cinder Towers (6%) on the Stacks island and Habitat 28-B (75%) on the north island. Both cards say they are reached by ferry and what they wait for: Habitat 28-B waits for one crate of paint that is in a ship's hold.

*Scale and look:* Right; the cards answer the old 'stuck at 0%' question.

### Hilltop park

Pictures: b10.png

Aurora Garden on the observatory island at (237,1660). It can be clicked: 1,349 m2, 2 benches, rating 2.7. The trees stand upright on the slope; the road winds round the hill on a high retaining wall.

*Scale and look:* Right. The wall is tall, but the island is steep.

### Islands round the city

Pictures: a10.png

The north island at (-1415,885): the sea wall with the Habitat 28-B site (the timber frame in the middle), terraces of old brick and boats at the quay.

*Scale and look:* Right.

### Inside the hill (bug)

Pictures: a11.png

At the Stacks island (-1616,-153) the camera went inside the hill: grey underside, floating slabs of slope. See finding list.

*Scale and look:* Bug.

### Downtown and the league towers

Pictures: a12.png, c03.png

The towers from street-and-a-half height. The league towers' glass now has a calm grid of panes; the twist and needle towers carry it round.

*Scale and look:* Right; the downtown street canyons feel tall.

### Glass and a crane up close

Pictures: c06.png

Glass curtain walls from about 100 m: the panes are even, no 'clippy' look now. A tower crane's jib (the tan beams, right) runs across the next glass tower (known).

*Scale and look:* Right, except the jib.

### Car parks and the square

Pictures: a14.png, c02.png

Multi-storey car parks: four decks, cars on the roof, ramps. Next to them the big square with tall coloured poles (finding).

*Scale and look:* Car parks right at real scale. The square looks unfinished.

### The square from the street

Pictures: b07.png

From a low camera the poles stand over everything: red, orange and yellow posts on blocks, grey stubs in rows, a food truck. It reads as foundations.

*Scale and look:* Looks wrong (finding).

### Billboards

Pictures: a04.png

A billboard on the roof of an old brick block on the Stacks island: it sits on the roof with its frame, not floating. Facade boards show downtown in a12.

*Scale and look:* Right.

### Tower cranes

Pictures: b09.png, a13.png

A small tower crane on a mid-rise site next to the container homes at (327,7), and downtown a tower going up with its crane above the frame (the red at the top edge) and small cranes on sites to the right. Several sizes now.

*Scale and look:* Right.

### Downtown at dusk

Pictures: c07.png

Dusk from beside the observatory island: the towers light up across the water and the island's own lamps come on.

*Scale and look:* Beautiful.

### Night

Pictures: n01.png

The skyline at 21:00 from the south over the water. Office windows are room light now, warm and white, with neon only on the strips.

*Scale and look:* Right.

### Night close

Pictures: n02.png, n08.png

Downtown at night from 170 m and from above a tower: lit rooms, rooftop neon rings, a crane on a tower top.

*Scale and look:* Right; the office windows are no longer too colourful.

### The dark glass tower

Pictures: n03.png

The league glass tower at (-176,576) at night: every pane dark while the neighbours are lit (finding).

*Scale and look:* Looks wrong.

### Metro in the Underground view

Pictures: u01.png

The Underground view: the metro line runs under the ring roads in a long loop. Readable, though the grey ghost of the city above is busy.

*Scale and look:* Right.

### Walk mode

Pictures: w02.png, w07.png

On the footbridge downtown with cyclists coming the other way, and the Stacks island's coast road with power lines and a cyclist.

*Scale and look:* Right at human scale: the towers feel huge from the bridge.

### Walk mode misses

Pictures: w01.png

A walk start that faced a blank wall at (-176,640); another set it down against a concrete column by the south pier (finding).

*Scale and look:* Bug.

### Drive mode

Pictures: dr01.png, dr04.png

Chase camera along the harbour road past container stacks and gantry cranes at (-900,361); then at night, people crossing in front of the car on the avenue with the towers ahead.

*Scale and look:* Right: lanes, kerbs and lamp spacing look like a real avenue.


## 2. Road works and rezoning (changed today)

### A road through a built block

Pictures: r02.png

On a copy of the island city, a road drawn through the refinery block at (-445,105). Before anything is built the plan bar says: 5 buildings would be demolished, 0 homes, 72 jobs, 0 people displaced, buy-out $869k, outlined red on the map, with each building listed (Kessler Refinery, Kessler Refining, Vantage Containers...). Implement asks once more: 'Demolish them? Demolish and build / Cancel'.

*Scale and look:* Clear and honest. Nothing was implemented here.

### A repaint of a built area

Pictures: r03.png

37 parcels painted Commercial over the industrial blocks: the bar says 12 buildings (0 homes, 136 jobs) stay as non-conforming until sold, abandoned or redeveloped; nothing is demolished.

*Scale and look:* Right.

### One small road, implemented

Pictures: r04.png, r05.png

A short road through one lot: the bar lists 1 building (Vantage Containers, 16 jobs, $283k), and it was implemented. A small repaint next to it was implemented too and the game ran four hours: Oberon Petrochem still stands, its card says 'Non-conforming: zoned Commercial since day 94'.

*Scale and look:* Right: the repaint pulled nothing down.


## 3. The big city (big82, day 82)

### Overview

Pictures: big_scout.png

From above: the river, the round districts west, the grid east, two lakes. Volcanic climate: ash falls and haze hangs over all of it; from high up the ash flakes are big white squares (finding).

*Scale and look:* Right at scale; the haze is heavy.

### A busy junction

Pictures: big05.png

08:20 on the avenue east of Static Gardens (330,230): queues both ways at the signals, buses and lorries, a footbridge. Real rush-hour look.

*Scale and look:* Right.

### District stories

Pictures: big04.png, big02.png

Capsule Corp (Capsule story, (-644,656); the name is the Dragon Ball company, see brand check): white and pastel capsule towers on rings of green, very much its own place. Static Gardens (The Walled Quarter, (390,405)): crammed walk-up towers by the highway.

*Scale and look:* Both stories read at a glance.

### Afterglow Mile at night

Pictures: big07.png

Jade Terraces (Afterglow Mile, (-619,-7)): high towers on the river bend, neon outlines and lit rooms over the riverside road.

*Scale and look:* Beautiful at night.

### Night skyline

Pictures: big06.png

From 1.5 km at 21:30 the whole city is a dark smudge under the haze; a few lights only (idea).

*Scale and look:* Looks flat.


## 4. Real places (new today)

### 33.792N 118.380W, 15.6 km (Mediterranean, warm dry summer)

**New Game, Real place** (rp1_newgame.png). The New Game screen on 'Real place': the site list (both of Harvey's places plus one from the import tool), a north-up picture with the 3.6 km square, checks (98% dry, dry centre, 3 sides by land, 'the ground climbs 370 m'), climate. *Clear. The warning about the climb is the right one.*

**Four sides at noon** (sa01.png, sa02.png, sa03.png, sa04.png). From the south, east, north and west, 1.7 km out. Rolling hills with pines and scattered oaks, the demo grid on a level pad in a saddle, the highway winding in. Grey haze closes the view at about 3 km; the far towns float in it. *The hills read as the real hills; scale is right.*

**The demo district** (sa05.png). The demo grid at day 3: building sites everywhere, cranes, a coal plant's stack; no one lives there yet (finding). *Right at scale; slow to grow.*

**The coast** (sa06.png). West: the sea comes into view past the edge of the starting square, but the land there is smooth bright green, no trees, no cliffs. South it is the same bare green. *Wrong for this coast, which is cliffs and scrub.*

**The highway leaving** (sa08.png, sa10.png). The highway leaves east down a long hairpin; past the edge of the square the trees stop. sa10: the highway's retaining wall is a white saw-tooth (finding); the view back to the district over the hills is lovely. *Road right; edge wrong.*

**Far land and horizon** (sa09.png). East over the plain: the real town there is 'built-up' land and comes out as empty grass to the horizon (idea). *Empty.*

**Forest and railway** (sa11.png). From above the north hill: pine forest with clearings, and the railway in tight hairpins up the slope (known). *Forest right, railway wrong.*

**Night** (sa12.png, sa14.png). 21:30: street lamps along the highway and round the district, the far town lights floating above the fog. Close, the sites and the coal plant lit. *Right, apart from the floating lights.*

**Walk mode** (sa18.png). On the east street of the demo district: new buildings in scaffolding, a 'Fulcrum Capital' wall sign (brand check), poles and wires, the green hill beyond. *Right at human scale.*

**How it reads as a place to build a city: the hills, the forest pattern and the shape of the land are right, and the views over the slopes are the best of the two sites. But it is a hard start: 370 m of climb across the square, every road and the railway in hairpins, and the demo district grew slowly. Outside the square the land is bare green and the real plain to the east is empty grass, so the city stands alone on its hill with no sea cliffs and no town round it. Good for a hill town; the coast and the plain need their cover.**

### 9.364N 79.874W, 10.8 km (tropical monsoon)

**New Game, Real place** (rp2_newgame.png). The same screen for the second site: 86% dry, 2 sides by land, ground 0 to 38 m, 2% steep. (The view behind the window is walk mode, left on from site A.) *Clear.*

**Four sides at noon** (sb01.png, sb02.png, sb03.png, sb04.png). Flat land with the demo grid in the middle, the highway from the south, lakes and ponds round it. Heavy rain (tropical monsoon). Forest blocks and pale bands end in straight lines (finding); ponds have stair-step rims (known). *Flat and wide: a good site, but the cover looks like a grid.*

**The demo district** (sb05.png). Day 4: 904 people, 119 sites; smoke from the plant, cranes, palms along the streets. *Right.*

**The coast** (sb06.png, sbw3.png). A bay with turquoise shallows and a sandy beach, from the air and on foot. Pretty, but this coast should have mangroves (finding). *Pretty; not this place.*

**River and the highway leaving** (sb08.png). The highway leaving south beside a stream with sandy banks, a lake behind. *Right.*

**Far land and horizon** (sb09.png, sb14.png). From 3 km: the highway and a stream wind past forest to the district, a lake behind it, in heavy rain. sb14: a forest edge east of the district, palms and broad trees. *Right, though the savanna look is too dry.*

**Night** (sb11.png, sb12.png). 21:30 in the rain: the district lamps, the far town's lights floating above the fog band (finding). *Right close up.*

**Walk mode** (sbw1.png). At a junction in the demo district: cyclists, a walker crossing, palms, rain, signals. *Right at human scale; this is the best walk picture of the tour.*

**How it reads as a place to build a city: easy and open. Flat, dry enough, two ways out by land, a river, a lake and a sheltered bay: a builder will like it. The demo district grew fine. What is wrong is the look of the land: it is too dry and sandy for a tropical monsoon place, the forests and cover end in straight lines, there are no mangroves, and the real town (25% built-up) is empty ground. In the rain the long streaks look like poles.**

## Gallery

Full resolution, UI hidden, in `beautiful/`: a01.png, a05.png, c07.png, n01.png, a12.png, big04.png, big07.png, sa10.png, sb06.png.
