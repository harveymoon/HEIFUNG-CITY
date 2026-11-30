# Scale pass: nature (sc-nature, 2026-11-30)

World units are metres: `nd_sim` positions are metres (`geom.rs` "metres per cell", lane and
lot sizes in metres), and the meshes use the same units (a bicycle wheel is 0.34 m, a storey
3-3.6 m: `pillars::STOREY` 3.6, `render/weathering.rs` `STOREY` 3.2).

Measured with `crates/nd_procgen/examples/scale_nature_probe.rs` (every tree kind for 24
positions, every forest species for a 600 x 600 m preserve per climate, near and far mesh,
the street tree per climate). Output before/after: `Q:/BUILD_CACHE/Heifung_District/runs/sc-nature/probe_before.txt`
and `probe_after.txt`. "Height" is the mesh's top over its ground, "crown" its width.

## The tall trees Harvey saw

Two causes, both fixed:

1. **`climate_tree` stretched palms and conifers.** The one call used for street, park and
   lot trees drew a palm `1.7 x h + 1.5` m and a conifer `1.8 x h + 1` m tall from the same `h`
   as a broadleaf. A garden tree asked at 10 m became a 19 m spruce (conifer climates, Harvey's
   snowy big city) or a 18.5 m palm (tropical island), over the four-storey block beside it;
   the street trees became 7.5-10.6 m conifers beside 6 m broadleaf ones. Trees planted
   together grow to about the same height whatever the kind, so every kind now takes the
   height asked.
2. **`h` meant different things.** For the round (broadleaf) tree `h` was the height of the
   crown's middle, so every round tree stood `0.63 x canopy` over the size the caller asked;
   for the conifer the top tier rose to `1.09 x h`, and the far conifer stopped at `0.95 x h`
   (near and far versions of the same tree 15 % apart: they visibly popped at the LOD switch).
   Now `h` is the whole height and `canopy` the crown's radius for every kind; near and far
   meshes measure the same (probe: forest near/far medians equal to 0.1 m).

What looked like "too tall" next to buildings was the stretch; the trees themselves were mostly
**too small** for real trees (forests at half a real wood's height, crowns a third of their
height wide: lollipops). Real trees are taller than two-storey houses: a grown street tree
reaches the third or fourth floor, a forest stands 15-30 m. That is now what is drawn.

## Table

| Item | Real range (source) | Before (measured) | After (measured) | Code |
|---|---|---|---|---|
| Round (broadleaf) tree, shape | crown spread 0.6-1.0 x height open-grown, 0.25-0.4 x in a closed stand; live crown 0.3-0.6 x height (USDA Urban Tree Database, McPherson et al. 2016, PSW-GTR-253; US Forest Service FIA crown-ratio guide) | top = h + 0.63 c; crown 0.87 c wide (h 8, c 3: 10 m tall, 2.6 m crown = 0.26 x) | top = h; crown radius = c, clamped to 0.6 h; crown depth 0.4-0.66 h (h 8, c 3: 8 m, 5.6 m crown = 0.7 x) | `props::round_tree` |
| Trunk radius | dbh ~0.28 m at 10 m, ~0.6 m at 25 m (Urban Tree Database dbh-height curves) | 0.2 m (round), 0.22 m (conifer) on every size | 0.012 h + 0.02 (0.05-0.45) | `props::trunk_radius` |
| Conifer, shape | crown width 0.25-0.5 x height (Picea abies / Abies alba, EUFORGEN; RHS 4-8 m spread at 12 m+) | top 1.09 h; crown 2 c, up to 0.8 x height (h 14, c 6: 11.4 m) | top = h; radius <= 0.27 h (h 14: 7.2 m) | `props::tree` Conifer |
| Palm fronds | coconut fronds 4-6 m long on a grown palm (Chan & Elevitch 2006, Species Profiles for Pacific Island Agroforestry: Cocos nucifera) | 2.9-3.2 m on every palm | 0.24 h, 2.2-5.5 m | `props::tree` Palm |
| Street tree (Leafy/Dry) | 7-12 m tall, crown 5-8 m, street trees 15-30 years old (Urban Tree Database: plane, maple, linden, pear); crown clear of footway >= 2.4 m (TDAG, Trees in Hard Landscapes 2014) | 4.9-7.1 m, crown 2.3-3.5 m | 6.9-11.9 m, crown 4.4-7.6 m, crown base >= 2.4 m | `street/draw.rs` |
| Street tree, conifer climate | as above (same planting age) | 7.5-10.6 m (stretched) | 7.0-12.0 m, crown 3.3-5.2 m | `climate::climate_tree` |
| Street tree, palm climate | street palms 7-15 m (Washingtonia, Phoenix, Cocos) | 5.4-9.4 m (palm stretch, round 1.1 x) | 6.9-12.3 m | `climate::climate_tree` |
| Lot/garden trees in palm and conifer climates (styles' `tree_in`, h 3.5-11) | as asked (RHS garden trees 4-12 m) | up to 1.7 h + 1.5 / 1.8 h + 1 (to ~20 m) | h | `climate::climate_tree` |
| Forest broadleaf | 15-28 m in a stand (pedunculate oak / beech 25-40 m mature, EUFORGEN, RHS) | 7.3-13.7 m, crown 2.9-5.5 m | 15.8-27.8 m, crown 3.7-10.4 m | `terrain::forest::size_of` |
| Forest conifer (temperate) | 16-30 m (Norway spruce 30-50 m mature) | 10.2-18.7 m near, far 8.3-16.5 m | 15.9-29.7 m, near = far | `size_of`, `draw_tree_far` |
| Forest conifer (taiga) | boreal spruce 15-25 m (Burns & Honkala 1990, Silvics of North America) | 10.2-18.7 m | 12.7-23.9 m | `size_of` (flora 0.8 x) |
| Birch | 15-25 m, crown 4-8 m (Betula pendula, EUFORGEN/RHS) | 7.1-12.1 m, crown 2.0-3.3 m | 11.8-21.9 m, crown 3.1-8.1 m | `size_of` |
| Lava-field (Moss) trees | Icelandic downy birch woods 2-8 m (Icelandic Forest Service) | conifers 10-19 m, birch 7-12 m | conifer 4.7-8.9 m, birch 3.5-6.5 m | `size_of` (flora 0.3 x) |
| Forest palm | coconut 20-30 m grown, younger lower | 7.9-14.4 m | 10.2-24.0 m; far crown now drawn (was a bare stick: palm spots have no canopy) | `size_of`, `draw_tree_far` |
| Acacia (umbrella thorn) | 4-15 m, flat crown 6-15 m across (Vachellia tortilis, Kew, Flora Zambesiaca) | 4.8-7.5 m, crown 8.6-13.9 m (top 0.45 m over h) | 4.9-11.8 m, crown 5.9-12.7 m | `size_of`, `draw_tree` |
| Saguaro cactus | to 12-15 m, stems 0.3-0.65 m across (US NPS, Saguaro NP) | 2.7-6.5 m, stem 0.8-1.2 m across | 2.9-11.8 m, stem 0.32-0.64 m | `size_of` |
| Dead snag | as the living trees | 3.8-7.6 m | 4.9-17.9 m (temperate), 4.1-14.2 m (taiga) | `size_of`, scatter |
| Forest bush / shrub | 0.6-2.5 m, spread ~ height | 0.9-2.2 m tall, 2.1-4.8 m wide (independent: flat discs) | 0.5-2.4 m, width 1-1.8 x height | `size_of` |
| Lone trees in the open-land scatter | open-grown sizes as above | broadleaf 5-12 m, conifer 7-13 m, palm 6-12 m | broadleaf 10-20 m, conifer 10-22 m, palm 10-24 m, taiga 8-22 m, moss 2-7 m | `terrain::scatter_nature` |
| Park lawn trees | 8-16 m, crowns 0.6-0.9 x height; conifers 10-18 m; palms 8-18 m (Urban Tree Database) | 2.5-8 m with 1.5-4 m crowns | 8-16 m, crown 6-12 m; conifers 10-18 m; palms 8-18 m; cheap parks' scrubby trees 4-8 m | `buildings/park.rs` `trees` |
| Park avenue tree | young avenue limes/planes ~10 m, crown ~6 m | 7 m, 2.3 m crown | 10 m, 6 m crown | `park.rs` |
| Park woodland / nature park | closed stand 12-22 m | 6-12 m | 12-22 m | `park.rs` `wild`, nature woodland |
| Beach palms | grown coconut 20-30 m | 6.5-8.5 m | 10-18 m | `buildings/shore.rs` |
| Pond reeds / bulrush | Typha latifolia 1.5-3 m, Phragmites 1.5-4 m, sedges lower (RHS, Kew) | 0.6-1.4 m | 1.0-2.5 m | `park.rs` pond |
| Moose ("elk", taiga) | shoulder 1.7-2.1 m (ADF&G, Smithsonian) | back 1.49 m (a wapiti) | back 1.82 m | `render/wildlife.rs` |
| Arctic fox | shoulder 0.25-0.3 m, body 0.46-0.68 m | red-fox size (0.42 m, 0.7 m) | 0.30 m, 0.50 m | `wildlife.rs` |
| Icelandic sheep | withers ~0.7 m, body 1.1-1.3 m | body 0.9 m | body 1.15 m | `wildlife.rs` |
| Songbird | wingspan 0.34-0.42 m (starling, blackbird; RSPB) | 0.45 m | 0.38 m | `wildlife.rs` |
| Parrot (scarlet macaw) | wingspan ~1 m | 0.8 m | 1.0 m | `wildlife.rs` |
| Trawler gulls | herring gull span 1.25-1.55 m, length 0.55-0.67 m (RSPB, Cornell) | 5.1 m span (3.2 m mesh x 1.6) | 1.44 m (x 0.45) | `render/fishing.rs` |

### Checked and already right (kept)

| Item | Real | Game |
|---|---|---|
| Deer | shoulder 0.8-1.1 m, body 1.5-2 m with head | back 1.1 m, body 1.4 m + head |
| Red fox, coyote | 0.35-0.5 m / 0.58-0.66 m shoulder | 0.42 m / 0.55 m |
| Rabbit, hare | body 0.34-0.5 m / 0.48-0.7 m | 0.34 m / 0.44 m (+ head) |
| Camel (dromedary) | shoulder 1.8-2.0 m, hump to ~2.2 m | back 1.9 m, hump 2.2 m |
| Monkey (macaque) | body 0.4-0.6 m | 0.32 m body + head |
| Duck (mallard) | length 0.5-0.65 m | 0.42 m body + head |
| Raven | wingspan 1.0-1.5 m | 1.0 m |
| Landfill gulls | span 1.25-1.55 m | 1.3 m |
| Cow (Holstein) | withers 1.45-1.5 m, body ~2.4 m | back 1.43 m, body 1.9 m + head |
| Hedges | garden 1-2 m, privacy 1.8-2.5 m, 0.6-1 m thick | 0.8-2.6 m, 0.6-1.1 m |
| Scrub bushes (scatter) | shrubs 0.5-3 m | 0.4-2.5 m tall |
| Boulders | > 0.26 m (Wentworth) | 0.8-4 m across |
| Tussocks (wild park) | 0.3-1 m | 0.4-0.8 m tall, 1 m across |
| Flower beds | bedding plants 0.15-0.4 m | 0.16-0.30 m clumps |
| Ball (clipped standard) tree, tub tree | topiary standards 2-6 m | ball centre at h, tub tree 2.1 m |
| Lot/garden trees in leafy/dry climates | young to established garden trees 3.5-12 m (RHS) | 3.5-11 m whole height (was 0.6 x canopy more), same crown footprint |
| Vacant-lot volunteer trees | self-sown birch/ailanthus 2-8 m in a few years | 2.2-4.2 m |

Counts: 47 items checked, 30 fixed, 17 already right.

## Proof (shots)

`Q:/BUILD_CACHE/Heifung_District/shots/sc-nature/`: `before_*.png` (main 1c0ff798, the
current game), `after_*.png` (this branch) and `pair_*.png` side by side, on both city copies
(big82: domes plaza, its street, park, park at eye level with people, forest edge, suburb,
downtown; island33: industry, forest road, forest at eye level, downtown, suburb).

Render only: no sim state changed, nothing saved, every pick still a hash or the same RNG
draws in the same order (the generators draw the same number of values; only the sizes they
turn into changed), so sim results are untouched.

## For other lanes

- **sc-buildings**: the styles' own lot trees (`tree_in`, `tree`, `tree_world` in
  `buildings/parts/site.rs`, ~60 calls) now draw `h` as the whole height (it was the crown's
  middle, so each stood 0.6 x canopy taller than asked) and keep the crown footprint their
  style planned (`parts::LOT_CROWN`: radius 0.47 x canopy, as drawn before, so they stay on
  their lots and the lot tests hold). `tree_in(4.5, 4.0)` is now 4.5 m tall, 3.8 m across
  (was 7.2 m). The values sit in the real range of young garden trees (RHS 4-12 m), but a
  style that means a grown tree should ask 8-15 m with room for a crown 0.6-0.9 x that wide.
  Direct `tree_kind(.., TreeKind::Round, ..)` calls in styles now pass a crown radius (the
  rooftop planters' small trees are clamped to 0.6 x their height; architects' planting
  converted).
- **sc-buildings**: `solarpunk.rs` reed boxes by the pond are 0.8 m (real 1.5-3 m).
- **sc-street**: street trees are now 7-12 m: check them against overhead lines and the
  elevated decks (`under_deck` keeps 14 m clear, fine) and signal heads at junctions.

## Left

- Grass "tufts" in the open-land scatter are flat hexagon patches 1.6-7 m across at 0.12 m
  (`terrain::scatter_nature` `tuft`): they read as patches of rougher grass, not tufts; a
  real tussock is 0.3-1 m. Left as ground colour; making real tussocks is a look change.
- Crop fields (`industrial.rs` farmstead) are flat coloured strips; real crops stand
  0.5-3 m (wheat ~1 m, maize 2-3 m) in rows 0.75 m apart. Not modelled; no size to fix.
- Lily pads are 0.7 m clumps (single Nymphaea leaves 0.1-0.3 m): kept as clumps.
- The ball tree (`TreeKind::Ball`) still takes `h` as its ball's centre (its few callers
  rely on it); its sizes are within real clipped standards.
