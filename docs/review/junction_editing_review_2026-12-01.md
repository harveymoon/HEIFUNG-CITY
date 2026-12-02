# The Cinder Circus junction: what broke, and how roads should be edited

HEIFUNG://CITY, 2026-12-01. Written for Harvey after his day-108 island city ("i really messed up this intersection"). Four readers covered the code, the test case run in a copy of the game, and how other games and real road design deal with this. This document puts their findings together. No game code was changed. Code references are relative to `crates/` on main (2161c719). The save used is `Q:/BUILD_CACHE/Heifung_District/runs/r25-junction/saves/cinder_day108.ron`. Probe output and measurements are in the same run folder; pictures are in `Q:/BUILD_CACHE/Heifung_District/shots/r25-junction/`.

## 1. The short answer

**Partly yes. Most of the jam is the game's fault, and the game can fix it without you redrawing anything.** Three things are wrong, and none of them is really your layout:

1. **When you placed the roundabout, the game laid it badly.** Nakamura Boulevard's corner sat 8 cm outside the ring. The game did not treat that as "a road meeting a roundabout". It glued both halves of the boulevard onto the ring at two points only 10 m apart, with no proper entry or exit. Traffic from the NE leg heading SE now has to drive almost the whole way round the ring (about 385 m of its 395 m, or 335 m if it takes your slip 376 into the ring).
2. **Your footbridges made traffic worse, through a bug.** Cyclists riding over the footbridge decks are treated as if they were crossing the road at street level. Drivers stop for them. In one measured hour (traffic sampled once a game minute), 40 of the stopped drivers' reasons were "braking for someone on a bike, crossing the road (no crosswalk)". That is the reason your delivery van gave too: on the road 1,872 minutes for a 53-minute trip, braking for a cyclist.
3. **The editing tools fought you.** Bulldoze is meant to take one piece between junctions, but at this junction it falls back to the whole 1.7 km road. The red preview shows that, but it never says why and offers nothing smaller. Moving one corner with Edit tears down buildings hundreds of metres away, because unrelated walkways get re-snapped. And there is no tool to split a road or detach its end.

**What the back end can do on its own:**
- Fix the cyclist bug. In a test copy, removing the footbridges by hand (close to the same effect) plus your extra slips was the best layout of all: by the end of the hour 4 cars were queued on the ring instead of 29 without the change (26 instead of 45 on average over the hour), with **0 buildings demolished**.
- Lay a road that touches a roundabout properly: keep it outside with one clean connection, or give it two real arms well apart.
- Make Bulldoze take only the piece you clicked, and never the whole road without asking.

These must not change other cities behind the player's back: see "Where an automatic fix could surprise a player" in section 5.

**What still needs you:** choosing between "boulevard passes by the ring" and "boulevard enters the ring" for this junction. The game should offer that as one click (section 5B), not as a redraw.

**Today, with no code change:** the cheapest fix is the clean-up in section 6: bulldoze 399, 376 and ramp 53, and set the six footbridges at the junction back to plain crosswalks. 0 buildings lost.

## 2. What went wrong at your junction, step by step

![Before: the ring queued all the way round, the van in the junction.](Q:/BUILD_CACHE/Heifung_District/shots/r25-junction/claude_junction_top.png)

**Step 1: the ring missed the road by 8 cm.** The roundabout has radius 63 m. The boulevard's corner at (-785.37, 596.27) is 63.08 m from the centre. The game only cuts a road where it *crosses* the circle (`nd_sim/src/roads/ring.rs:167-202`, the test at `:187`). A corner just touching the circle from outside crosses nothing, so the ring layout recorded no connection for the boulevard at all.

**Step 2: the road was then snapped onto the ring anyway.** Rings are laid first, roads second (`nd_sim/src/plan.rs:559`, `world/plan/rebuild.rs:599`). When the boulevard was laid:
- its corner snapped onto ring point n33, 1.5 m away (5 m snap rule, `roads/build.rs:53`);
- its NE leg passed 4.9 m from ring point n34 and was cut there too (`build.rs:669-693`);
- the 10 m of boulevard between n34 and n33 was swapped for the ring's own one-way piece (`build.rs:413-415`).

So the boulevard became **two arms joined to the ring 10 m apart**. The NE leg's built line now runs straight from its start to n34 instead of to your corner, so it drifts off the line you drew a little more every metre: 2.6 m off at the slip 376 junction (72 m along), 3.4 m at the bypass 399 junction (95 m), 4.5 m where ramp 53 lands (123 m), 4.9 m at the ring (133 m). Real design guides rule this out: an entry and the next exit should be about a quarter of the ring apart (72-90°, here about 80-100 m of arc), and arms should point at the centre. Your NE leg meets the ring 71° off the centre line, almost tangent.

**Step 3: the lane arrows followed the roundabout rules.** Every arm lane may only turn right onto the ring (`traffic/roundabout.rs:262-269`). At 126 m across, the ring counts as a "ring road", so only its outer lane may leave (`roundabout.rs:248, 259`). The "ring exit with no lanes" in the intersection editor is just the one-way ring piece; it is not a bug.

**Step 4: traffic piled up.**
- NE → SE traffic must go nearly all the way round. On the way it passes the entries from your slip 376 and from road 88.
- A driver entering the ring looks back about 111 m for gaps (`roundabout.rs:161`). Full-circle traffic keeps that gap closed, so the NE entry jams and the queue runs back into the boulevard.
- Bypass 399 runs SE → NE. That was already the short trip (10 m of ring), so it saves nothing. Reversing it made no difference in the test.

**Step 5: the footbridges made it worse.** A crossing that a footbridge replaces counts as an unmarked crossing (`world/pedestrians.rs:213-229`). The rider's height check only knows raised *roads*, not footbridge decks (`world/junctions.rs:475-505`, used at `world/riders.rs:396-400`). Riders do go over the decks (`world/riders.rs:174`, `bike_over_footbridges`). So a cyclist up on the deck is treated as being on the road below, and drivers stop for them (`traffic/crosswalk.rs:32-34`). A Line 7 bus sat under footbridge 627 for over 155 seconds braking for one cyclist after another. Reader 3's live count at the junction's footbridges: 284 cyclists over, 0 people crossing at street level.

Measured in one game hour (23:54-00:54, from the save):

| | Value |
|---|---|
| Cars on the ring / queued | 59 / 45 (64 at most) |
| Queued on the SE leg | 49 |
| Stops "giving way to the roundabout" | 51 |
| Stops "braking for someone on a bike crossing (no crosswalk)" | 40 |
| Stops "giving way at the junction" | 32 |
| Vehicles stuck 10+ minutes nearby | 194 |

![Close-up before the clean-up.](Q:/BUILD_CACHE/Heifung_District/shots/r25-junction/r3_before_close.png)

![Footbridge 627 over the NE arm.](Q:/BUILD_CACHE/Heifung_District/shots/r25-junction/r3_before_bridge627.png)

**Two more spacing problems.** Ramp 53 brings walkers down onto the boulevard 8.3 m from the ring entry. Your connectors 376, 399 and 27 add three more junctions within queue distance of the ring. The game has a 22 m minimum gap between junctions, but only in the map generator (`nd_procgen/src/citygen/graph.rs:14`). For roads you draw, junctions can be as close as 5-6 m (`nd_sim/src/roads/mod.rs:37-63`).

## 3. Why the tools fought you

### Bulldoze took the whole road

Bulldoze is designed to take the stretch between two junctions (`world/plan/projects.rs:310-343`, `road_piece_span`). But it falls back to the whole road, with no message saying why, in three cases:
- no live piece under the click (`:318`), which includes any click inside a junction's area (`nd_app/src/road_select.rs:27`: a click at (-740, 559), on the boulevard's junction with slip 376, also takes the whole road);
- the clicked piece's middle is more than 3 m from the line you drew (`:322`);
- the piece's end junctions are all more than 3 m from that line (`:331`, `:339`).

Your click at (-767.5, 581.8) hit two of these at once:
- **It picked the wrong thing.** The road to remove is chosen by the line you drew (`nearest_gesture`), but the piece is chosen separately, and the highest piece under the cursor wins (`road_select.rs:25-51`). That was ramp 53's footpath on its way down, about 2.5 m above the boulevard there (10.7 m above sea level against 8.1 m). Its middle is 7.8 m from the boulevard's line, so the answer was "whole road".
- **It would have failed anyway.** On the boulevard's own piece there (n2276 to n1670) the middle is 4.0 m off your line and both ends 3.4 and 4.5 m off (step 2), all past the 3 m tolerance. Two probes agree on this.

Further from the ring it works as designed. A click at (-720, 544) takes 0-72 m; at (-700, 695) it takes 203-349 m. Both the in-game tool (`nd_app/src/tools/bulldoze.rs:84-89`) and the remote API (`nd_app/src/remote/planning.rs:668-680`) remove whatever comes back. In game the red preview does show the whole road (`bulldoze.rs:110-135`), which is what you saw; it just gives no reason and no smaller choice.

### Moving one corner reached hundreds of metres

Dragging the corner to (-768.4, 616.0) planned 16 lots lost. Ten of them are plots of the Tide Greenway park and three are buildings next to the NE leg, which does move. The other three are Onyx Habitat, Umbra Towers and Namara Capital, 60-100 m from the road and 490-670 m along it. (The drag to (-756, 590) was worse: 21-22 lost, and in the probe the project was refused at implement because The Glass Sails Concert Hall would lose its street.) The road itself did not change down there: past 355 m, not one of the boulevard's own pieces moved. The chain was:
1. Every implement lays **all** roads again from scratch (`rebuild.rs:65`), and every snap is decided again.
2. Walkways 51, 52 and 53 meet at a point near the new leg. That point moved 2.1 m, although none of the three was edited.
3. That tilted walkway 51's 565 m straight leg, and the ramps hanging off it (54, 57, 70, 71) moved 0.3-1.2 m.
4. A piece that moves even slightly counts as changed along its whole length (`zoning/recut.rs:66-87`, `:169-184`).
5. Lots near any change are judged again: within 80 m for access, within 400 m for the parcel recut (`rebuild.rs:351-462`). Those buildings fell as "road works" (`rebuild.rs:237-259`).

Onyx Habitat is listed in the plan as "road works" but was actually removed as "bulldozed" (`rebuild.rs:259`), a label mismatch.

By contrast, **bulldozing the whole boulevard and redrawing it in the same project with the corner moved out demolished 0 buildings** (only a park plot).

### No point insertion

Shift+click on a road adds a point in game (`tools/edit.rs:197-207`), but nothing on screen tells you so. A plain drag on a straight part only selects the road. The remote `edit_drag` cannot add a point at all, which is why the coordinator's drag grabbed nothing.

### No split, no detach

There is no "split road" tool. The pieces for one exist (`Gesture::cut_out` at `plan.rs:930`, `remove_road_piece` at `projects.rs:348`). Detaching the end works only where the road has its own point at the junction. At the ring junction it has none: the boulevard was snapped there (step 2), so there is nothing to drag. Citybound, the game this fork started from, had a "split" button in its UI but never finished it.

## 4. What other games and real road design do

| Lesson | Source | Here |
|---|---|---|
| **Bulldoze removes one node-to-node segment, never the whole road.** | Cities: Skylines (each segment has a node at both ends); Workers & Resources splits a segment wherever a road joins. | The game already means to; the silent "whole road" fallback is the bug. |
| **You can split a road anywhere.** | Citybound's unfinished split button; Transport Fever 2 players use the "Splitter" mod. | Missing. |
| **Move nodes, rebuild only what touches them.** | Move It (CS1): "you must move nodes not segments"; Citybound keeps, reshapes or rebuilds each piece separately (`cb_planning/src/lib.rs:489-548`). | Every implement re-lays everything. |
| **A roundabout placed on roads cuts them and re-attaches each arm.** | Roundabout Builder (CS1 mod) snaps roads onto the ring; CS2 builds roundabouts on existing junctions. | A road that only touches the ring is not attached properly. |
| **Arms point at the centre.** | FHWA Roundabouts guide §6.2.4: offset to the right is "almost never acceptable", it makes entries tangential and fast. UK CD 116 §3.18.1: entry angle 20-60°. | NE leg is 71° off the centre line. |
| **Space entries and exits apart.** | FHWA §6.2.4: equal angles, 90° on a four-leg ring. CD 116 warns of "insufficient separation between entry and adjacent exit". | 10 m apart (about 9°). |
| **Keep crossings and stair landings out of the junction.** | FHWA: crossings 7.5 m back from the yield line (7.5/15/22.5 m on two-lane rings). CD 116 §3.59.1: not between 20 and 60 m. | Ramp 53 lands inside the junction. |
| **Slip lanes have rules.** | FHWA §6.3.15: avoid bypasses where many people walk; merge into the exit with a yield. | 376 and 399 are hand-made slips. |
| **Junctions close to a ring lock it.** | FHWA §8.3: queues spill into the upstream ring "and may cause it to lock". | The ring queues all the way round. |
| **Upgrade a piece, not the whole road.** | SimCity (2013) lets you pick a stretch; CS2 players complain the upgrade takes the whole road. | Same rule as bulldoze. |

The traffic-engineering quotes come straight from the FHWA guide and CD 116. The game evidence is mostly wikis, mod pages and forums.

## 5. The proposal

### Part A: automatic fixes in the back end

Each one works without the player doing anything new.

**A1. Footbridge riders are not on the road** (S).
- Code: `world/junctions.rs:475-505` and `world/riders.rs:396-400`. The height check learns footbridge decks. A crossing closed by a footbridge is never marked busy by someone on the deck.
- You see: no more "braking for … on a bike (no crosswalk)" under footbridges. This alone should do most of what the clean-up did.

**A2. Bulldoze by piece, never the whole road by surprise** (S).
- Code: `world/plan/projects.rs:310-343`, `nd_app/src/tools/bulldoze.rs`, `nd_app/src/remote/planning.rs:668-680`.
- Pick only pieces that belong to the road you hover, not a ramp above it.
- Measure on the road as it was built, not the drawn line. Best: each built piece remembers which road it came from (set in `rebuild.rs:596-685`). A wider tolerance alone (say 6 m) is a weaker fix: it can catch a parallel road's piece.
- If no piece is found (a click inside a junction too), take the stretch to the nearest junctions either side of the click.
- The whole road goes only through an explicit "whole road" choice or a confirmation (the todo item already asks for a "piece / whole road" toggle and a hint that Bulldoze works by piece).
- Keep the Car-only setting on the leftover parts (`plan.rs:930` resets it today).
- You see: the red preview you already have, now on the right stretch, and a line saying "whole road" whenever it is. Your click takes 28.6 m (n2276 to n1670), a second click 9.6 m (n1670 to the ring).

**A3. A road touching or crossing a roundabout gets proper arms** (M-L).
- Code: `roads/ring.rs:296-355` (`layout_rings_levels`, before `clip`), `plan.rs:437-466` (`ring_effect`, so the preview matches), `roads/build.rs:53, 413, 669-693`.
- A road vertex within the ring's half width plus the road's half width of the circle counts as touching.
- Two outcomes:
  - **(a) Pass by (default when both legs point away):** the corner is pushed just clear of the ring's outer edge. One two-way spur pointing at the centre joins the ring. The boulevard keeps a priority T junction outside; its through traffic never enters the ring.
  - **(b) Enter:** the road is cut at the corner into two arms, each aimed at the centre, joined at least 25 m apart along the ring.
- Ordinary roads must stop snapping onto ring points on their own. Only the ring layout makes ring connections. `link` must not silently reuse a ring piece with different lanes. This must ship together with the rule above.
- You see: placing the ring shows "touches Nakamura Boulevard at a corner: pass by / enter". The preview shows the spur or the two arms.

**A4. Junction spacing and landings** (M).
- Code: a check in the project check plus the laying code in `roads/build.rs`.
- Junctions on roads you draw closer than about 20 m to a ring entry are merged or moved apart.
- A path or stair landing on a ring arm is snapped to 7.5-22.5 m back from the yield line, never inside the junction. Footbridge stairs that would land inside a junction are moved or refused.
- New junctions within 50 m of a ring entry get a warning ("queues may lock the ring").
- You see: a warning or an automatic small shift when you draw, not after the jam.

**A5. Edits stay local** (S for the guard, L for the full fix).
- Quick guard (S): in `zoning/recut.rs:140-184` (`changes_to`), a piece whose ends moved under about 1.5 m, with the same width and flags, counts as changed only at its ends. That would have kept Namara Capital and Umbra Towers. Also fix the "Bulldozed"/"road works" label at `rebuild.rs:259`, and warn about any loss more than 40 m from the road you edited.
- Full fix (L): when re-laying, roads you did not touch keep the joins they had last time (`roads/build.rs`). Only touched roads re-snap.
- You see: dragging a corner takes only buildings next to the road that moved.

### Where an automatic fix could surprise a player

Every implement lays **all** roads again from the plan (`rebuild.rs:65`). So a new laying rule does not wait for the player to touch the junction: in every existing city it takes effect at the next implement of any project, anywhere on the map, and may move arms, change lane arrows or demolish buildings by the junction. That is the main risk of Part A.
- **A3 and A4 change existing layouts.** Gate them per road, the way `legacy_ways` already keeps old ways on the old rule (`rebuild.rs:661`): roads and rings laid before the change keep the old layout until the player edits that road or ring, or presses a "re-lay this junction" button that shows the preview and the project check first.
- **"Roads stop snapping onto ring points" can cut existing arms off.** Players' arms that end near a ring (within the 5-9 m snaps) and rely on that snap would become dead ends. Only with the gate above.
- **Moving junctions changes lane arrows.** The r25-buses short-link rule lets a lane go straight on when the next junction is within 60 m (`traffic.rs:216`, `traffic/build.rs:733`; ring junctions are left out). Merging or moving junctions (A4) or adding connectors changes which links count as short, and the added straight-on arrow is a one-way ratchet (todo, r25-buses follow-up (b)). Arrows the player set (`fixed` approaches) must stay as set.
- **Moving crossings and stair landings changes walking routes.** A move of a few metres on a long arm is harmless; on a short arm (under about 25 m) there is no room 7.5 m back, so warn instead.
- **A1 changes every city with footbridges,** in the intended direction: fewer stops under footbridges. Check that cyclists coming down the stairs to ground level still count at the crossings they really use.
- **A2 and A5** only change what an edit or a click does, not built layouts. The A5 guard keeps lots beside a piece that moved under 1.5 m; that is inside the 3 m the game already allows a lot outline to shift without demolition (`world/mod.rs:533`).

### Part B: the Edit tool modes you asked for

All live under Edit (`nd_app/src/tools/edit.rs`), with matching remote commands (`nd_app/src/remote/tool.rs`), each one undo step. Your list in todo.md had Intersections, Road edit, Detach and Connectors; "Road edit" is the present Edit behaviour (move points and ends) plus Insert point below.

| Mode | What it does | Size | How it fixes your junction |
|---|---|---|---|
| **Segment bulldoze** | Bulldoze takes the highlighted junction-to-junction piece (A2); Shift+drag takes any length you mark. | S | Two clicks remove the boulevard's last 38 m before the ring. |
| **Insert point** | Plain drag on a straight part adds a point and drags it (Shift+click already adds one, unannounced); remote `edit_insert`. | S | Lets you bend the leg away from the ring without touching the far end. |
| **Split road** | Click a spot: one road becomes two at that point, nothing else changes. New `World::split_road` built on `cut_out`; keeps Car-only, curve, crossing rules, footbridges, path links and dams (`junctions.rs:275-290`, `world/grounds.rs:29-33`, `dams.rs:47`). | M | Split the boulevard at both ends of bypass 399. |
| **Detach** | Click a road where it meets a junction: a short gap is cut and the loose end is kept clear of the junction (more than 9 m, or marked "do not snap"). Built on Split. | M | One click on each leg pulls the boulevard off the ring. |
| **Connectors** | Pick a road and a junction (or ring): the game draws one-way in and out slips, aimed and spaced by the A3/A4 rules. | M-L | After detaching, one click adds the slip into the ring and one out of it. |
| **Intersections** | Pick a junction: list its arms with actions per arm (detach, set back crossing, merge with the nearby junction, "pass by"/"enter" for a ring). Builds on the existing lane-arrow intersection editor. | M | One panel shows the two ring joins 10 m apart and offers "merge" or "pass by". |

### Order of work

1. **A1 footbridge riders** (S). Biggest traffic gain, smallest change.
2. **A2 segment bulldoze** (S). Ends the "whole road" surprise.
3. **A5 quick guard** and the label fix (S).
4. **Insert point** remote command and drag-to-insert (S).
5. **Split road**, then **Detach** (M + M).
6. **A3 roundabout arms** (M-L), with its preview and warning, gated so existing cities keep their layout (see above).
7. **A4 spacing and landings** (M), gated the same way.
8. **Connectors** and the **Intersections** panel (M-L).
9. **A5 full fix**: untouched roads keep their joins (L).

## 6. Fixing your junction

### Once A and B exist

1. Load the save. A1 alone removes the cyclist braking. A3 re-lays the ring with the boulevard passing by and one spur into the ring.
2. If you would rather do it by hand: Intersections → click the ring junction → "pass by" on Nakamura.
3. Or: Detach on each leg where it meets the ring, then Connectors: one slip into the ring, one out.
4. Bulldoze 399 (piece only) and ramp 53's landing, or let A4 move the landing back.

Expected cost: no buildings. Only the short leg ends near the ring change.

### Today, with the current tools

**Recommended: the clean-up (tested, 0 buildings).** In one project:
1. Bulldoze bypass 399, slip 376 and ramp 53. They are short roads, so taking each whole is what you want.
2. Set the six footbridges at nodes 33 and 34 (crossing 627 and the others) back to plain crosswalks.

Result in the test hour:

| | Before | After clean-up |
|---|---|---|
| Ring cars / queued, average over the hour | 59 / 45 | 42 / 26 |
| Ring cars / queued at the end of the hour | 49 / 29 | 34 / 4 |
| Queued on the SE leg, average / at the end | 49 / 55 | 49 / 37 |
| Vehicles through the junction | 64 | 97 |
| Stuck 10+ minutes | 194 | 149 |

Both runs start from the same jam (64 cars queued on the ring). The SE leg only began to clear late in the hour. In the clean-up run, 7 samples showed a car "stopped for no reason the sim knows", a separate bug worth a look.

![After the clean-up, close.](Q:/BUILD_CACHE/Heifung_District/shots/r25-junction/r3_c_cleanup_close.png)

![After the clean-up, from above.](Q:/BUILD_CACHE/Heifung_District/shots/r25-junction/r3_c_cleanup_top.png)

**Detaching today costs one park, and did not fix the ring.** Bulldoze the whole boulevard and redraw it in the **same** project, with the same points but the corner moved just outside the ring, plus a 2-lane one-way slip out of the ring (keep 376 as the slip in). Route the link west through (-764, 600): the first try was refused, "road ends in the air", where walkways 51-53 meet at (-745, 603). That demolished 1 park plot (Tide Greenway) and halved the SE-leg queue (to 19). But the ring stayed full (55 queued), because only 7% of ring traffic used the new exit, and walkers on the new T junctions held it up. With ramp 53 also removed it was about the same over two hours.

![Detach test, from above.](Q:/BUILD_CACHE/Heifung_District/shots/r25-junction/r3_a_detach_top.png)

**Avoid:**
- Edit-dragging the corner: 16-22 lots lost (some of them park plots), up to 163 homes.
- Bulldozing on the corner: the whole road, 46 buildings, 568 homes.
- A smaller ring (radius 40): refused, it would take 21 buildings and 156 homes and leave Eastgate Waste Management without a street.

**Limits of the tests:** every hour measured was midnight to 1am, starting from the jam already in the save; a morning peak was not measured. The cyclist cause comes from the code plus live readings, not from a fix being tested. Some cyclists drivers braked for were at street level, not on the deck.

## 7. Decisions for Harvey

1. **Start with the two small fixes (footbridge riders, segment bulldoze) before any new tools?** Recommended: yes. The cyclist fix should remove much of the jam (the clean-up that had the same effect did; the fix itself is not yet tested), and the bulldoze fix ends the "whole road" surprise.
2. **Should Bulldoze ever take a whole road from one click?** Recommended: no. Only through an explicit "whole road" option or a confirmation.
3. **When a road touches a roundabout, which default: pass by (spur) or enter (two arms)?** Recommended: pass by when both legs point away from the ring, enter when the road crosses it, and offer the other in the preview.
4. **Should the game move or merge junctions that are too close on its own, or only warn?** Recommended: move small things on its own (landings, crossings, under 10 m); warn for junctions.
5. **Footbridge stairs landing inside a junction: move them or refuse them?** Recommended: move them back 7.5-15 m; refuse only if there is no room.
6. **Which Edit modes first after Split?** Recommended: Detach, then Connectors, then the Intersections panel.
7. **Fix your save now with the clean-up (0 buildings), or wait for the back-end fixes?** Recommended: do the clean-up now; it does not get in the way of the later fixes.
8. **Should the new roundabout and spacing rules (A3, A4) change junctions already built in existing cities?** Recommended: no. Old roads keep their layout until you edit them or press "re-lay this junction", which shows the preview and what it would demolish first.
