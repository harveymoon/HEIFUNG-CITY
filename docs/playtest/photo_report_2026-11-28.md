# Photographer / realism report, 2026-11-28 (r20-photo)

Round 20's photographer and detail pass. Harvey: "Ya I think we need more detail. The game still feels
blocky at times. Send out a photographer to look for anything unrealistic that you can add more detailing
or realism to."

Copies of Harvey's big city (day 82, about 17,500 people, `001795605487445-day82.ron`) and of his new city
(the autosave, day 24, about 9,600 people), each loaded in my own instance (port 5460, High graphics,
1920 x 1080, photo mode, paused, clear sky set with `set_weather`, the light pinned to the hour given).
Positions are sim metres `[x, y]` for `camera {look_at}`; "walk" shots are at eye height.

- Shots: `Q:/BUILD_CACHE/Heifung_District/shots/r20-photo/`. Pairs are `before_<view>.png` (main's release
  exe at `35d130d4`, copied) and `after_<view>.png` (this branch, fast profile), same save, camera, hour and
  order (`runs/r20-photo/r20photo_pass.sh`, run by `r20photo_both.sh`). The survey (29 + 17 + 14 shots of
  both cities, street to wide, day, dusk and night) is in `survey/`; working shots in `work/`.
- The tour as a PDF: `Q:/BUILD_CACHE/Heifung_District/shots/r20-photo/heifung_city_tour_2026-11-28.pdf`, built by
  `Q:/BUILD_CACHE/Heifung_District/runs/r20-photo/r20photo_build_pdf.py` from `tour.json`.

## Summary

1. **Windows were stickers.** Every punched window in the game was a flat frame and a flat pane laid a few
   centimetres proud of a flat wall: no reveal, no sill, no shadow. From the street that is the single
   thing that makes a block read as a box with a texture. Now the pane sits in the wall: a reveal round the
   opening (its head, jambs and sill board running back past the glass) and a cast sill that throws a
   shadow, on the generic windows and the layout kit's panes (most styles), the styles' own sash, steel,
   leaded, cottage and timber windows, the Hong Kong flats' lower floors, ribbon windows and shopfronts.
2. **Roof edges and the foot of the wall ended square.** Parapets now wear a coping (a pale slab
   overhanging both faces), pitched roofs a fascia board and a gutter along the eaves, and the common masses
   a darker base course where they meet the paving.
3. **Props seen from a pace away**: street lamps were a square box on a square box (now a round hooded
   lantern on a tapered pole with a cast collar), round and ball tree crowns lit as faceted drums with flat
   lids (now rounder, with normals off the crown's ellipsoid), rack bikes had octagon wheels and parked
   bikes ten-sided ones (now 12 and 18).
4. **GPU time is now measured** (`ND_GPU_TIMING=1`, `frame_stats.gpu`). The GPU spends 4-7 ms of a frame on
   the timed passes at 1080p High in the big city; the frame is CPU-bound (main thread and render prep), so
   the detail added here costs 0.0-0.3 ms of GPU time (inside the noise) and nothing measurable on the frame. See "Cost"
   and "Budget and the Nanite step".
5. The sim is unchanged (render-only: building, prop and lamp meshes; no world fields, no RNG draws added in
   the generators, so every window, AC unit and sign is where it was).

## Ranked offenders (worst first)

| # | Offender | Kind | Status | Pair |
|---|---|---|---|---|
| D1 | Windows a flat frame and a flat pane stuck on a flat wall: no reveal, no sill, no shadow (every punched-window style) | facades | fixed | `terrace_close`, `clinic`, `terrace`, `terrace_night`, `park_trees` |
| D2 | Roof edges end square: parapets a bare wall top, pitched eaves a bare edge (no coping, fascia or gutter) | roofs | fixed | `terrace_roofs`, `terrace`, `clinic` |
| D3 | Walls cut off at the ground: no plinth or base course | facades | fixed (common masses) | `clinic`, `terrace_close` |
| D4 | Ribbon windows and shopfront glass flush with the wall | facades | fixed | (survey `b_com_mid`, `b_ns_walk`) |
| D5 | Street lamps: a square box on a square box | props | fixed | `new_street` |
| D6 | Bikes a pace from the pavement: rack bikes octagon wheels, parked bikes ten-sided | props | fixed | `rack`, `new_street` |
| D7 | Round and ball tree crowns lit as faceted drums with flat lids | trees | fixed | `park_trees` |
| R8 | A tall single-cone tree, flat-faceted (park by the HK towers, (490, 562)) | trees | filed (PD1) | `park_trees` |
| R9 | Back yards behind the terraces: a big plain lot floor cut by dark strips where the lot pads step | ground | filed (PD2) | `terrace_close`, `terrace_roofs` |
| R10 | Construction wraps: flat single-colour sheets the height of the tower | sites | filed (PD4) | `new_tower` |
| R11 | Lot lawns and verges a saturated toy green (park lawns were toned in round 19, lots not) | ground | filed (PD11) | `new_tower` |
| R12 | Big blank party walls over lower neighbours: one flat colour | facades | filed (PD3) | (survey `n_com_hi`) |
| R13 | Rooftop AC and chiller units plain corrugated cubes; many tower roofs bare | roofs | filed (PD7) | (survey `b_com_mid`, `b_roof_lo`) |
| R14 | Night: most windows dark at 22:00 in wide views, the city reads dim | lighting | filed (PD8) | `beauty_city_night` |
| R15 | Plaza kiosks plain boxes | props | filed (PD5) | (survey `b_sk_walk`) |
| R16 | The skid-row RV built of grid boxes | vehicles | filed (PD6) | (survey `n_res_lo`) |
| R17 | Pitched-roof verges with no barge boards; metal halls with no gutters | roofs | filed (PD9) | `terrace` |
| R18 | Every corner of a render or concrete mass a perfect sharp edge | facades | filed (PD10) | `clinic` |
| R19 | Window depth stops at 12.5 m on dense HK rows; the walled city keeps flat frames (budget) | facades | filed (PD12) | `hk_close`, `park_trees` |
| R20 | Base course only on the common masses | facades | filed (PD13) | |

Seen and already filed elsewhere: snowflakes drawn as big six-pointed stars on the roads and in the air (F12 of
report 2026-11-24), board-formed concrete seams round columns (PH7).

## Findings

### D1. Windows set into the wall

- **Where:** everywhere; the clearest pairs are the pastel terrace backs at (-262, 530) and the clinic at (797, 468).
- **Cause:** every window path (`parts::windows`, the layout kit's `pane`, the styles' own helpers) drew the
  frame as a decal at 3 cm and the glass as a decal at 5 cm, both in front of a flat wall; only a few styles
  had a sill. From any angle the window was a sticker.
- **Fix:** `Face::reveal` (`parts/mod.rs`): a surround standing 9.3 cm proud (`REVEAL`) round the opening,
  with the head, jambs and sill board running back to just behind the glass (a shade darker), so the pane
  reads as set in the wall; 16 triangles in `Lod::Near`, the flat frame kept in the base mesh for distance;
  skipped on a face already past its lot. `set_in` (`parts/facades.rs`) adds a cast sill (7 cm thick, 17 cm
  proud, its back 1 cm into the wall, `Lod::Mid`). On the generic windows and `pane` (most styles); the
  harbour sash, brick steel, oldstone leaded, garden cottage, solarpunk and patchwork windows (which had
  sills or frames) gain the reveal; ribbon windows and shopfront glass get a deeper reveal. The Hong Kong
  rows (`hk::flat_windows`, `dense_windows`, hundreds of windows a tower) get reveals below 12.5 m
  (`REVEAL_UP_TO`) and a sill on a third of the flats; the walled city keeps its flat frames
  (`FlatDress::deep`): their detail sat at the `geometry_stays_near_its_lot` budget (2.5 x the base).
  No RNG draws were added: every window, AC unit and sign stands where it did.

### D2. Roof edges

- `parapet` now caps every wall top with a coping (a pale slab 4.7 cm wider each side, so it throws a drip
  shadow; `Lod::Mid`); `parapet_bare` keeps the walled city's rough tops.
- `harbour::eave_trim`: a fascia board and a dark gutter (with ends) along the eaves of the harbour gables,
  the brick slate roofs and the garden houses' roofs (`Lod::Mid`), 13 mm off the slope's edge so it never
  shares a plane with a wall under it.

### D3. Base course

- `base_course` (`parts/solids.rs`): a darker cast band 0.55 m high, 3.5 cm proud (behind shopfront glass and
  roller doors, in front of frames and grime), round the walk-ups, courtyard blocks, twin slabs, clinics and
  service buildings (`Lod::Mid`).

### D5-D7. Props

- Street lamps (`parts::lamp_post_world`, every street and park lamp): a tapered pole, a shallow round hood
  and a lit bowl under it (was a square box on a square box), a cast base collar near.
- Bikes (`props::bicycle_local`): rack wheels 12 segments (were 8), parked bikes' tubular wheels 18 (were 10).
- Tree crowns (`props::round_tree`, `TreeKind::Ball`): five rings closing small at top and bottom (were four
  and a wide flat heptagon lid), and normals off the crown's ellipsoid (`crown_normals`; they pointed flat
  out from each ring's centre, so the crown lit as banded facets).

### Tests

- Changed: `hk_tests::other_styles_draw_no_detail` (the plain styles may now draw the windows' reveals and
  sills, Matte and Concrete, in their detail layers), `props::tests::one_bike_coarse_for_racks_fine_for_the_door`
  (rack bike under 240 triangles, was 200), `rooftop_pads_sit_on_tower_roofs_and_stay_on_the_lot` and
  `demolition_sites_stay_on_their_lot` (base and detail counted apart, as `geometry_stays_near_its_lot` does;
  a demolition flattens the detail into its base, so it gets the detail allowance on top). Every coplanar
  guard passes (depths kept off the styles' round centimetres).

## Cost

Fast-profile exes (base = main with the GPU timer, `nd_r20_basefast.exe`; after = this branch), Harvey's
big city, paused, High, 1920 x 1080, vsync on, light at 13:00, 15 s per view, two runs each, alternating
(base, after, base, after), `ND_GPU_TIMING=1` in both. The machine was under memory pressure (4 GB in memory
compression, a 3.9 GB torrent client, WSL), and the base runs, launched first in each pair, took frame spikes
the after runs did not: the frame columns are noise, not a speed-up.

| view | frame mean / p95 / p99 ms, base runs | after runs | GPU (timed passes) mean ms, base -> after | triangles drawn | visible meshes |
|---|---|---|---|---|---|
| street (-700, 575), 45 m | 24.4 / 53.5 / 81.0; 23.0 / 49.4 / 101.9 | 16.7 / 19.1 / 20.3; 16.7 / 19.2 / 21.3 | 3.70, 3.60 -> 3.79, 3.71 | 5.26 M -> 5.56 M (+5.7 %) | 2,640 -> 2,699 |
| busy street (-342, 640), 30 m | 44.5 / 93.1 / 116.6; 28.5 / 66.5 / 106.6 | 18.8 / 21.0 / 22.1; 19.4 / 22.3 / 24.1 | 6.16 (s), 4.55 -> 4.33, 4.36 | 5.31 M -> 5.61 M (+5.6 %) | 6,247 -> 6,277 |
| city (0, 400), 1,400 m | 30.1 / 68.0 / 109.7; 47.1 / 109.9 / 130.9 | 17.0 / 19.0 / 20.6; 16.8 / 19.4 / 21.5 | 7.13 (s), 8.72 (s) -> 6.83, 7.04 | 5.14 M -> 5.34 M (+3.9 %) | 13,814 -> 13,816 |
| new city wide (0, 600), 1,500 m | 18.5 / 27.0 / 56.3; 18.9 / 29.9 / 78.8 | 16.7 / 18.4 / 20.0; 16.7 / 18.5 / 19.9 | 6.44, 6.57 -> 6.86, 6.56 | 3.76 M -> 3.91 M (+4.0 %) | 7,528 -> 7,523 |

(s): GPU p99 over 10 ms in that window (the same spikes). An earlier quiet pair of the same three big-city
views gave base 4.08 / 4.29 / 6.66 ms against 4.08 / 4.33 / 6.82 ms (street, busy, city).

- **GPU:** +0.0 to +0.3 ms on the timed passes, inside the run-to-run spread; the opaque pass and the prepass
  carry the added triangles (city view: main opaque 3.2-3.4 ms, prepass 1.8-1.9 ms).
- **Triangles** (`status.render.triangles`, buildings and streets): big city 6,548,547 -> 7,301,191 (+11.5 %),
  new city 4,297,336 -> 4,752,936 (+10.6 %). Most of it is in the Near and Mid layers (reveals, sills,
  copings, gutters, base courses), culled past 320 / 700 m, so the triangles drawn in a view rise 4-6 %.
- **Draw calls:** the visible mesh entities (Bevy's draw items) are unchanged within 2 %: the new detail goes
  into the chunks' existing detail meshes (Matte and Concrete were already there).
- **CPU:** no new per-frame work; the generators do a little more per window when a chunk is rebuilt.

## Budget and the Nanite step

**How GPU time is measured.** `ND_GPU_TIMING=1` adds Bevy 0.19's `RenderDiagnosticsPlugin`: wgpu timestamp
queries written at the start and end of each instrumented render pass (DX12/Vulkan; Bevy asks the adapter for
`TIMESTAMP_QUERY` by default), resolved and read back a few frames later into the `DiagnosticsStore` as
`render/<pass>/elapsed_gpu`. `frame_stats` files each new value (`frame_stats.gpu`: per pass mean and max, and
the per-frame sum of the top-level passes with mean/p50/p95/p99/max). Bevy 0.19 puts no GPU span round the
shadow-map passes (only a CPU trace span), so **the GPU total is a lower bound**: shadows (4096 maps on High)
and anything else uninstrumented are missing (PD14).

**Headroom after these changes.** The timed passes take 3.7-7.0 ms of the 16.7 ms frame at 1080p High (street
3.7, busy street 4.3, the big city wide 6.8-7.0, the new city wide 6.6-6.9). Even allowing as much again for
the shadows, the GPU has roughly 1.5-2x headroom at 1080p; the frame is CPU-bound (main thread and render
prep sit at or over the vsync period). Triangle-wise the big city now carries 7.3 M (5.3-5.6 M drawn in a
view) and the new city 4.75 M (3.9 M drawn wide), against r19's 4.3 M reference at a capped 60 fps.

**Where LOD, impostors or meshlets would pay most.**

1. **The wide views' opaque pass and prepass** (5.2-5.3 ms of the 7 ms in the city view): both rasterise every
   triangle again, and at 1-1.5 km most building triangles are facade decals (panes, frames, signs, bands)
   far below a pixel. A far LOD for building base meshes (beyond about 600 m: a facade colour or an impostor
   card per chunk instead of the decals) would cut the most GPU time for the least work, and it is a static
   per-chunk mesh, which the chunk jobs already make.
2. **Shadow passes** (untimed, PD14): they draw the scene again from the sun. Casting shadows only from the
   base meshes (not the Near/Mid detail) and from a far LOD past the first cascade would cost nothing in the
   look.
3. **CPU draw preparation** is what holds the frame: 13,800 visible mesh entities in the city view. Merging far
   chunks into bigger meshes per surface helps the CPU more than meshlets would.
4. **Bevy's meshlets (virtual geometry)** need preprocessed `MeshletMesh` assets and their own material path;
   our chunk meshes are rebuilt on every edit and use vertex colours and custom weathering materials, so they
   would need runtime meshlet building and a material port: the last step, not the first.
5. **Detail held back by cost here:** the window reveals on the dense Hong Kong rows above 12.5 m and on the
   walled city (PD12) were held back by the test budget, not by frame time. A closer detail band (about 120 m)
   for reveals and sills is the simple distance LOD that would let them in.

## Report shots

Pairs (`before_<view>.png` / `after_<view>.png`, 1920 x 1080; close-up crops `crop_before_<view>.png` /
`crop_after_<view>.png`): `terrace` (pastel terrace backs, (-262, 530), 45 m, 11:00), `terrace_close` (22 m),
`terrace_roofs` (90 m above), `terrace_dusk` (18:42), `terrace_night` (21:30), `tower_walk` (walk, (390, 405)),
`reslo` (the highway by the HK towers), `clinic` ((797, 468), 45 m), `park_trees` and `hk_close` ((490, 562)),
`oldtown` ((-1160, 780)), `stone_window` ((1203, 633)), `rack` (walk, (-619, -7)), `towers_mid` ((-619, -7),
180 m), `beauty_dusk`, `beauty_city_night`; new city: `new_tower` ((-356, 841)), `new_street` (walk,
(-342, 640)), `new_corner` ((-822, 610)), `new_mid` (250 m), `new_night`. Cameras and order in
`runs/r20-photo/r20photo_pass.sh` (an orbit right after a walk shot keeps the walk's ground point, so the
order matters). Survey shots `survey/b_*` (big city) and `survey/n_*` (new city).

## Beautiful shots

| File | Caption |
|---|---|
| `after_beauty_dusk.png` | The Static Gardens towers at dusk |
| `after_beauty_city_night.png` | The big city at night |
| `after_terrace_dusk.png` | The pastel terraces at dusk |
| `after_new_mid.png` | The new city's Static Gardens from 250 m |
| `after_new_night.png` | The new city at night |
