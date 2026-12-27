# Close-up detail: how it is drawn

The one place that explains how HEIFUNG://CITY draws the small things you only
see up close: what each pass draws, how it fades, and where its shapes come
from. [r13-detail, 2026-11-21] Before this, several passes had their own fade
distances and their own copies of the same props; this page is the map after
they were unified. When you add a detail pass, pick a band from here and a
prop from the library. Don't add a private fade or a private bike.

## The rules

1. **One set of distance bands**: `nd_procgen::detail::DetailBand`
   (`crates/nd_procgen/src/detail.rs`).

   | band | drawn to | fades from | what goes in it |
   |---|---|---|---|
   | (base) | always | | the building mass, lit windows, signs, every glow (plants are apart: "Trees: models near, their pictures far") |
   | `Mid` | 700 m | 560 m | reads from a few blocks: awnings, cages, tanks, cores' steel, rack rails, laundry-pole frames on megablocks |
   | `Near` | 320 m | 256 m | the grain from the street: AC units, frames, pipes, railings, **every bench, bin and bike**, vacant-lot junk, garden-bed plants, park litter |
   | `Close` | 140 m | 112 m | what says who lives there or what the weather is: the household layer (washing, toys, bikes by the door, pots, grills, trampolines) |

   Every band fades over its last 20 % (`FADE_FROM` 0.8) through a Bevy
   `VisibilityRange`. The household layer is also not *placed* past
   `CLOSE_REACH` (150 m along the ground), or when the eye is more than
   `CLOSE_EYE` (220 m) up, so it costs nothing when zoomed out.
   `Lod::NEAR_RANGE` and `Lod::MID_RANGE` are the bands' ranges.

2. **One way to put geometry in a band.** A generator draws into a detail
   layer with `g.lod(Lod::Near, |g| ...)` (or `Lod::Mid`). In the app every
   path that turns a `Geometry` into entities gives a detail layer its
   band's `VisibilityRange` (`render/mesh_util.rs`: `detail_range`,
   `band_range`, `geometry_layers`):
   - building chunks (`render/chunk_jobs.rs spawn_layer`: detail cut into
     detail cells, each measured from its own bounds);
   - `spawn_geometry` (parks, vacant lots, cleanup sites, junction
     footbridges, waterworks, shore, streets' extras: everything
     world-placed);
   - `cell_jobs::spawn_meshes` (murals and community gardens, skid row);
   - the undercroft bays (`render/undercroft.rs`);
   - the household layer (`render/yards.rs`, `band_range(Close, false)`:
     measured to each prop's foot).

   Previews and the building viewer draw everything at every distance (their
   own spawns).

3. **One prop library**: `nd_procgen::props` (`crates/nd_procgen/src/props.rs`).
   The bicycle, the tree family, the bench, the bin, planters and pots, the
   garments and washing runs are built there once. Look differences are
   parameters, not copies:
   - `bicycle(g, Pose, Bike { frame, cargo })`: a rack's coarse bike (open
     rings, thin tubes), or a cargo bike with a box in front. Used by
     solarpunk racks and the cargo-bike depot, the bike shop, glass-campus
     racks. [r45-polish] In the city it goes to `Geometry::bikes` and stands
     as an entity like those at the sim's racks (`render/bike_racks.rs`).
     `bicycle_close` is the one riders ride (`person::props::bicycle`), for
     whatever stands beside someone: parked bikes near the eye and a
     household's by its door.
   - `bench`: room for three between the armrests, which stand 0.87 m from
     the middle (test `the_armrests_leave_room_for_those_beside_them`).
   - `tree(g, w, y, TreeKind, h, canopy, bark, leaf)`: Round, Conifer, Palm,
     Dead, Ball (the dome and capsule looks' clipped tree). `climate_tree`
     picks the kind by climate; parks, grounds, vacant lots, megablock
     terraces and the site kit (`parts/site.rs tree_kind/tree_world`) all
     go through it. `tub_tree`: a small tree in a timber tub (solarpunk
     balconies).
   - `planter(g, w, y, Planter::{Tub, Trough, Pot}, r, tub, leaf)`: the
     dome look's round tub, megablock troughs, the yards' flower pots.
   - `bench(.., broken)`, `bin`: the site kit's `bench_world`/`bin_world`
     and run-down parks' broken benches.
   - `garment`, `CLOTH`, `washing_run`: the washing (only the household
     layer hangs it).

   **A prop keeps its own band**: a bench, a bin and a bike always go to
   `Near`, whoever draws them and whatever layer the caller is in; trees are
   instances of their own ([r46-trees], below); planters go where the caller
   puts them.

4. **Who owns what.** Architecture-bound fixtures stay in the building
   styles: sills, AC units, awnings, fire escapes, outhouses, the posts and
   wires of washing lines, the laundry poles out of windows. Anything that
   says who lives there or what the weather is comes from the household
   layer (`nd_sim::yards` decides, `nd_procgen::yards` places and draws,
   `render/yards.rs` shows): washing, toys, bikes by the door, plants,
   grills, workbenches, trampolines, surfboards.

   A style gives only its flavour: where it draws a line or a pole it
   leaves a `WashLine` (`Geometry::washing`: two world points, the sag,
   window pole or not). The chunk job keeps them with the home's free
   ground (`Spots::lines`). When a household there has washing out (dry
   daytime weather: `nd_sim::yards::laundry_out`), it hangs runs of washing
   on a line of the kind it wants (a flat a window pole, a house a line;
   else the other kind) before it would put out its own airer, line or
   pole. So washing is never out in the rain or at night, and never shows
   twice. Styles that leave lines: brick-row back yards, garden lawns,
   lantern alleys, laundry poles (dense, lantern, megablock, towers),
   patchwork lines, stacks' roof wires, walk-up roof lines.

## The passes, one by one

| pass | code | draws | band | how it is batched |
|---|---|---|---|---|
| Building detail | `nd_procgen::buildings::*` into `Lod::Mid/Near`; `render/chunk_jobs.rs` | the styles' fixtures, racks, benches, bins | Mid / Near, per detail cell | merged per chunk detail cell and surface |
| Grounds of odd lots | `buildings/grounds.rs` (in the building's chunk) | garden paths, trees, promenade rails, benches | rails Mid, benches Near, trees their own ([r46-trees]) | as building detail |
| Household layer | `nd_sim::yards`, `nd_procgen::yards`, `render/yards.rs` | a household's things and its washing on the style's lines | Close | one mesh per look, an entity per thing: Bevy batches each look |
| Parks | `buildings/park.rs` via `render/lots.rs sync_parks` | lawns, paths, features, trees; benches, bins and litter | benches, bins, litter Near; trees their own ([r46-trees]); the rest base | one set of meshes per park |
| Vacant lots | `nd_procgen::vacant` via `render/lots.rs sync_vacant` | dirt, weeds, fences, tagged walls; rubbish, tyres, scrap, the parklet bench and bin | junk, bench, bin Near; the rest base | merged per chunk |
| Murals and gardens | `nd_procgen::social`, `render/social.rs` | murals (base), garden beds (base), plants and water butt | plants Near | merged per 4-chunk cell |
| Undercroft | `nd_procgen::undercroft`, `render/undercroft.rs` | market bays under the decks, none on a building site (`on_a_site`) | their Mid/Near layers | one set |
| Skid row | `nd_procgen::society`, `render/society.rs` | camps, RVs, trash | base (see todo) | merged per cell |
| Street look | `render/street_look.rs` | real lamp lights (nearest the view, 320 m reach; [r46-estates] the lamp posts on lots too, dimmer; [r46-boats] the docks' lanterns and the boats' own lamps), ground light pools, wet roads | lights: own pool by count, not a detail band | |
| Worn paths | `render/foot_wear.rs` | worn-ground masks on soft ground and paving | none (a texture) | a sheet per tile |
| Vehicles [r17-cars] [r45-cars] | `nd_procgen::vehicles` (far), `vehicle_near*.rs` (near and closest); `render/vehicles.rs`, `render/close_cars.rs`, `render/car_paint.rs` | every moving, parked, waiting and towed vehicle | its own ranges: the closest model within about 34 m (`close_cars::reach`), the near model to 90 m (`near_range`), the far one beyond, cross-faded | one mesh per variant and model, one paint material for all bodies and one for all panes: Bevy batches each variant. Near models are made when the eye comes near one and let go again (`render/near_cars.rs`) |
| Boats [r46-boats] | `nd_procgen::terrain::boats` (the models), `render/fleet.rs` (one way to draw a boat, its light and who is aboard), `render/ships.rs`, `render/fishing.rs`, `render/boats.rs` | ferries, car ferries, fishing boats and sampans, freighters, private and emergency boats | the whole boat in the base; rails, ropes, seats' slats, small fittings Mid, Near and Close | one set of meshes per look, shared by every boat of that look; an entity per layer |
| Parked bikes [r45-polish] | `render/bike_racks.rs`; `Geometry::bikes` (those a building has about it) | the racks, the bikes at them, at poles and by doors | the bike its rider rides to about 20 m (`CLOSE`), a coarse one beyond, within the near band | an entity each, one mesh per frame color; those at poles only while the eye is within 360 m (`STAND`), eight more a frame |
| Bridges over water [r42-bridges] | `nd_procgen::bridges`, `render/landscape.rs works_geometry` | decks, beams, piers and footings, trusses, arches, towers, cables, hangers, bulbs and neon in the base; middle rails, gussets, cross bracing Mid; rail posts, joints, bearings, fenders, ladders, cable clamps Near | base, Mid, Near | cells of about 110 m along each bridge (a band is measured to a mesh's middle) |
| Rail stations and yards [r41-rail] | `buildings/rail.rs` (r41-industry's file); `street/rail_path.rs` | the island platform (two edges, posts, benches, a glass shelter, name boards, a footbridge with stair towers) where a double line has no room across; yard sidings from `RailLink::yard_siding`; the near track bent around an island (`RoadNetwork.rail_bends`) | base (no detail band: the same as the station's near platform) | in the building's chunk mesh; the track in the street mesh |
| Forest floor [r42-look] | `nd_procgen::terrain::undergrowth`, `render/undergrowth.rs` | only where crowns close over the ground (`Woods::dense`, by crown size), off the ways and the railway by the trees' own rule (`ground::Corridors`): dark leaf litter; ferns, low shrubs, saplings, fallen leaves | litter to 1,500 m (`LITTER_REACH`); undergrowth to `foliage::fade_at` (150 m at High), dissolving | litter one blended mesh per 240 m forest tile; undergrowth instances of six shared clump meshes by 60 m cells, no shadows |

## People [r45-people]

People have their own three levels, not a `DetailBand`, and all three are ONE
body, so nobody changes shape at a handover:

| Level | Where | Triangles | Moves |
|---|---|---|---|
| closest | to 10-12 m, the 48 nearest | 8,000-11,500, about 8,900 on average, on a bike up to 12,000 (a face, separate fingers, loose locks, linings) | yes |
| near | to 30-42 m (orbit), 44-58 m (walk, drive, follow), 360 at most | 1,700-3,050, about 2,150 on average, on a bike up to 3,700 | yes |
| far | everywhere else, one mesh per `PersonKey` | about 180, a rider with the bike up to 500 | walks, pedals and stands in poses all share |

**Where a body comes from.** `tools/people/people.py` (run with `python -I`,
numpy and Pillow) reads MakeHuman's public-domain body data and writes
`assets/people/` (Git LFS, 9.8 MB of 10 at most, embedded by the `nd_people` crate; the
layouts are in `crates/nd_people/src/lib.rs`). A build never needs the source
folder; `sources.lock.json` pins its version and every file's hash. Everyone is
a mix of 52 corner bodies (woman or man, baby to old, thin to heavy, slight to
strong, three kinds of face), and each *part* (`<part>.ndp`, 50 of them) holds
its shape on all of them, so clothes and hair fit whoever is mixed. Skin is
only cut where clothes leave it open: no file holds an unclothed body.

- `build [parts | pictures]` (all: 6 minutes), `check` (sizes, budgets, bare
  skin, holes, linings that show on people who stand or walk, the source's
  hashes) and `sheet` are the commands. The files are embedded, so do not
  compile `nd_people` while a build writes them.
- **Clothes** (`wardrobe.py`, by `cuts.py`): a cut is a field on the source's
  close suit (sleeve, hem, neck), a `room` that says how far it stands off, how
  it hangs and folds, and `Hem`s, which turn in and have a thickness and a
  lining. What is sewn on is in `trims.py`: collars, lapels, a tie, a hood. A
  face's *band* says what it is of (1 trim, 2 cuffs, 3 a stripe or laces, 5
  collar, 6 hood, 7 tie); 9 and up is a lining, of the band above 9. Whoever
  leaves a band out (`Garment::without`) leaves out its lining too.
- **Hair** (`hair.py`): a shell that follows the strands from where they part
  to the hairline, loose locks over it, and balls and tails. [r45-polish] Its edge at the
  forehead is uneven and thins out to skin, its crown is laid in locks, and clipped
  hair is a shade on the scalp in the picture, not a cap. 15 heads of hair
  and a beard for the sim's seven styles, and two flat cuts for under a hat
  (long hair comes out below it; a raised hood has all of it inside), with
  nothing inside the hats' lines (`CAP`, `BEANIE`). The part of a head that lies
  well under any hair is a band of its own (`SCALP`), left out where there is
  some. A hoodie's hood when it is up is here as well: a dome that goes with the
  head, and cloth from there to the hoodie's neckline that goes more and more
  with the hoodie, or a bowed head left a gap at the nape. The shade a lowered hood
  throws on the back is the hood's own band: up, it is gone with it.
- **Levels.** The near level is thinned out of the closest one, both halves of
  a face alike (`meshops.decimate(mirror=)`), and lit by the mean normal of all
  that each of its vertices stands for (`write_part`), or a face became a
  grimace at the handover; what thinning would spoil has faces of its own
  (`near_faces`: a cap's visor, glasses). The far level of head, hands, hats
  and hair is built, not thinned (`far.py`).
- **Pictures** (`pictures.py`, all drawn by code): a face unrolled, with brows,
  lashes, beard, blood, lips, lines of age, spots and freckles in twelve
  channels; folds of cloth, strands, coils and pores.
- A new cut: a function in `wardrobe.py`, a line in `make()` and in `OUTFITS`
  (`people.py`), its name in `nd_people`'s `parts!` list, and someone who wears
  it in `person/wardrobe.rs`.

**How a look is put together** (`nd_procgen::person`, no Bevy):

- `body.rs`: a key's mix and its joints (`Rig`), and one part made into mesh
  data on it (`add_part`: color with the open sky, or how much hair there is,
  in its alpha; each vertex's bones, weights and stuff packed into UV1; four
  numbers of its look in the tangent).
- `look.rs`: `Look::of(key, face)`: body by age, build and height, sex picked
  from the seed to go with hair and outfit (for the drawing only, shown
  nowhere), face sliders and marks from the seed, ten skins, hair as it grows
  and as it is dyed, and which cut of the sim's style someone has (`hair_cut`).
- `wardrobe.rs`: `dress` is the one place that says who wears what: the sim's
  six outfits, each in several cuts, cloths and colors by the person's own
  word, and what a `Duty` puts on them instead (a site's or a clean-up's vest
  and helmet, turnout gear, police, medics, cooks, bodyguards, swimwear, a life
  vest, a team's kit or its fans' shirts). `cloth.rs`: fabric, pattern, what is sewn on, and the one place that
  turns the 22 favorite colors into dyed cloth (`dyed`; `accent` for what is
  small and may be loud). Tests keep a crowd from being confetti, and black
  cloth from being darker than real black cloth, which is a hole in the picture.
- `props.rs`: bags, phone, umbrella and bike, made on the same bones; straps
  are laid on the clothes as they are worn, pulled tight, and never over what
  is on the head.
- `pose.rs`: 29 bones, seven more for what is carried or ridden, and everything a body does (`Doing`: walk or stand with
  the weight on one leg and look about, phone, talk, bench, ground, ride,
  steering wheel, a hose, a panel, a cab's levers, lying, swimming, cheering, on
  one knee, astride a saddle; plus an umbrella or a bag in hand). A `Stance` in
  the key is one of these for good. `bones(rig, act)` gives
  dual quaternions, `between` blends from one thing to the next. Hands keep
  clear of the clothes by how far they stand out (`Girth`); in a skirt one sits
  with the knees together, and what a sitter wears lies flat on the seat
  (`press`). What hangs around both legs (a coat, a dress, a skirt) goes with neither
  thigh alone: `look.rs hang` gives its front to the one that leads and its back to the
  one that trails (`pose::LEAD`, `pose::TAIL`), at every step anew, so no leg comes out
  through a back hem (test `a_hem_goes_with_both_legs`). And hair that hangs down
  behind lies on what is worn: `look.rs lay` looks at both from behind, centimeter by
  centimeter (`Behind`), and moves the hair out over a coat, its collar or a lowered hood.
  There the back holds it, and it sees as much of the sky as the back does; the hair above
  and beside goes along less and less (`Behind::hand_on`), so a lock bends and does not
  break when the head turns, and under a hat nothing moves (test
  `long_hair_lies_on_what_they_wear`; drawn on the bare body it was inside anything thicker
  than a T-shirt, came out of its back again, and had the shade of the inside of a coat).
  `person::posed(key, level, act)` bakes a pose into a plain mesh: a
  driver is
  `posed(&key, Level::Near, &Act { doing: Doing::Drive(wheel), ..default() })`
  with the hips at the origin, and whoever rides astride (a motorcycle, a
  scooter, a jet ski) `Doing::Astride(Saddle)`: where grips and pegs are. The far
  figure is the same thing at `Level::Far`
  (`people::person_mesh`; on their feet `people::far_figure`, see "Far off").

**The surface** (`render/people_surface.wgsl`). Weave, knit, denim, twill,
wool, sweatshirt cloth and leather are eight CC0 sets (`tools/textures`,
`cloth_*`), one texture array for everyone; patterns, prints, seams, pockets,
buttons and zippers are drawn by the shader, none finer than a pixel. Cloth has
a soft edge light and no shine of its own but on leather, satin and down
jackets. Skin is redder in its hollows and where light wanes, and pale skin is
deeper where the sun falls square on it, or it washes out; lips are redder than
pale skin and more of a plum on deep skin. Pores, brows and stubble are in the
pictures. What a face has of them comes as numbers of a few bits each in its vertices'
tangents: keep them small (test `a_look_is_told_in_small_numbers`), because a
triangle's corners are run together in 32 bits and a number of 23 bits came out one
off here and there, which put another face's beard in single pixels.
Eyes are drawn from texture coordinates. Hair
shines in a band across its strands; at the closest level it is left out strand
by strand toward its edge (that material may discard, and the prepass leaves
out the same strands), at the near level it thins out to skin. Only real lights
glow: a phone, lit trim on a few of the young, both by night.

**In the game.** `render/near_people.rs` lends pooled entities to whoever is
close, copies the far figure's place, turn and visibility after the lift, and
keeps what each one does (the stride by the distance moved, so feet keep to
the ground; two who stand close and face each other talk; a paused city holds
everyone in mid-step). A look is put together on the task pool, never in a
frame, and shared by all who look alike; until it is there its figure stays a
level further. The levels cross-fade (`VisibilityRange`).
`render/people_rig.rs` is the material: every frame the bones of all lent
figures go into one storage buffer (this frame's and the last one's, 1 KB per
figure each), a figure's `MeshTag` says which are its own, and one vertex
function blends them in the main pass and in the prepass, with last frame's
bones for the motion vectors: without those TAA blended the street through
people. The pose rules are in Rust only, so tests, far figures, drivers and the
game cannot drift apart. (The meshes have tangents, so the engine does not turn
the normals of back faces: the surface shader does, but for hair.)

**Far off** [r45-walk]. Past the near figures nobody has bones of their own:
who sits, lies or rides is posed for good, and those on their feet, who used to
slide along in half a step, share ready-made poses. `person::gait` makes a
table once: a stride in 64 (one every 2 cm) and 8 ways to stand for each of 16
bodies (a man's and a woman's at six ages of children, grown up and old); the
trunk, legs and feet of everyone are within 3.5 cm of their own pose, about a
pixel where near figures end. The far mesh of someone on their feet keeps its rig
channel (`people::far_figure`), and `render/far_walk.rs` draws it with the near
figures' vertex shader over the table instead of a frame's bones, on a plain
`StandardMaterial` surface. All the CPU does per figure and frame is one number, the
`MeshTag`: the pose for the way it has come (`walk_on`, at most two strides a second,
so nobody whirls at 16x; a paused city holds its step) or its way to stand. A near
figure starts in the far one's step and hands it back (`Gait::phase`). In heat
vision and the focus views they walk on (`swap.rs`).
[r45-polish] Riders share a table of their own: one turn of the pedals in 32
(`gait::TURNS`), and the far bike's cranks turn with the feet (tests
`a_far_rider_pedals`, `a_far_riders_feet_go_around`). The far figure wears
the same dyed cloths as the near one and gives no light of its own, so from above
people are not bright dots.

**In the rain** [r45-polish] (`people_near::near_extras`). Three in four on foot put
an umbrella up (a dozen cloths, `props::umbrella_cloth`), most in a hoodie its hood,
on a bike too, and whoever has neither hunches and hurries (`Act::wet`). A walker far
off has the same umbrella (`people.rs far_umbrella`): it is over the head, or in the
poses without one drawn to nothing (test `a_far_umbrella_is_over_the_head_or_gone`).
Its shaft goes up past the right eye whatever the size of the body under the head
(`pose::umbrella_grip`, test `an_umbrellas_shaft_goes_up_beside_the_face`).

**Everyone else.** Nobody drawn is another kind of figure. Who is out as a
citizen is drawn by `citizens.rs`, dressed for what they do there (`duty_of`,
`Crowd::duties`: site and clean-up crews, crane operators, cooks, bathers), and
stands where they work (`Crowd::spots`, `Crowd::floors`: a metro's platform in
the Underground view; whoever has the middle seat of a beach spot with a lounger
lies on it, `shore::spread_at`). A building site's crew has footholds measured on
the site as it is drawn (`construction.rs` `foothold`: level ground or the deck
being worked, open sky, room all around), one for each; whoever is left over is
at work inside, and before a site is drawn all are. All others are an entity with a
`stand_ins::Someone` (a key, a size, a seed, walking or not, hidden or not)
placed by its `Transform`; `stand_ins::sync_stand_ins` gives them their far
figures and puts them among the near figures' candidates. They are:

| Who | Known by |
|---|---|
| visitors | `render/districts.rs`, one each |
| fans, players, swimmers, dealers, wreckers: whoever a building has about it | `nd_procgen::people::StandIn` in `Geometry::people` (`chunk_jobs.rs`) or `services::GameRig` (`render/games.rs`: people come and go with the game) |
| towels nobody real lies on | `render/beach_crowd.rs` |
| firefighters | `fire_scene::EngineScene::figures`: the hose line ends in their hands (`pose::hose`) |
| police and medics out of their units | `fire_scene::crews_on_foot`: medics kneel by whoever lies hurt on the street, police stand by their car |
| bodyguards | `render/convoys.rs` |
| passengers, crews and deckhands on ferries and fishing boats | `render/fleet.rs` `Who`: residents and visitors by name, the rest by their number on this sailing |
| whoever is out in their own boat | `render/boats.rs`: the owner at the wheel, family on the seats |

They have 512 looks to themselves (`StandIns`), so a rush hour cannot leave a
fire without its crew. A stadium's crowd is lit at night by its floodlights
(one spot light over the pitch while a game is on, `GameRig::light`); the grass
is the stadium's own and takes that light, and by day the players' shadows.

- The pipelines for people are made with the city's, behind the load card: one
  figure of each level with no size is always at the eye (`near_people::warm_up`).
  Without it the first to come near were holes in the picture for a second or two.
- Far looks: a tick of a rush hour brings dozens of new ones. The nearest have
  first claim on the cache's 1,024 places (`FigureCache::claim`); those that got
  one and are missing are built together, side by side on the compute pool
  (`PeopleRender::prepare`), about 40 µs of work each.
- Someone selected or in the spotlight keeps their look and is lit from within
  in the far figures' glow color, brightest at the edges (`PeopleRig::params`).
- In a tight crowd only one umbrella in 0.8 m stays up (by seed rank, with hysteresis): `spread_umbrellas`.
- Off with `ND_NEAR_PEOPLE=0`, `ND_PLAIN_PEOPLE=1`, and in the stand-in views
  (heat, focus, ghost).
- `status.render.people.near`: drawn, closest, triangles, lent, meshes cached, built.
- Pictures without the game, as the game draws them (its material, lights and
  anti-aliasing): `cargo build -p nd_app --profile fast --features probes
  --example people_stage`, then from the worktree
  `people_stage <out.png> crowd|faces|styles|ages|outfits|sits|duties|stances|walk|<one look> [hour] [near] [n= from= rain=1 outfit= style= woman= years= carry= ...]`;
  hour + 100 is shade, + 200 overcast. It reads the shader from the source, so a
  change to it needs no build.
- Plain shapes and poses: `cargo build -p nd_procgen --features probes
  --example people_sheet`, `people_sheet <out.bin> walk|doing|crowd|ages|faces|far|bike`,
  then `python -I tools/people/sheet.py <out.bin> <out.png>`.

## Measuring

`status.render` carries `detail_triangles` / `detail_in_range` (mid, near and [r20-arch] close; building
detail generated and within its band now), `visible_meshes` and
`visible_detail_meshes` (mesh entities the camera drew last frame, before
Bevy's batching, and those under a band) and `yards` (household things
placed), `vehicles` [r17-cars] (vehicle models drawn: far, near and closest
entities, their triangles and the distinct meshes among them). `yards` (remote) gives the household layer's reach, fade and eye
limit.

Before/after numbers for the unification are in the r13-detail report
(todo.md, "Unify the close-up detail passes").

## Vehicles [r17-cars] [r45-cars]

Every vehicle variant (`vehicles::variant_key`) has three models, built
once and shared:

- **far** (`vehicles.rs`): the side silhouette extruded across the width, on
  round wheels, at most `TRI_BUDGET` (600) triangles; drawn beyond 90 m
  (`near_range`; `ND_CAR_NEAR_M` overrides it);
- **near** (`NearDetail::Near`): 5,000 to 12,000 triangles, from about 34 m
  to the far model;
- **closest** (`NearDetail::Close`): 45,000 to 58,000 for a car, up to
  120,000 for the articulated bus; only beside the camera.

Near and closest are the same drawing at two grids. The body is a smooth
solid (`vehicle_near_skin.rs`), and every panel, window, lamp and grille is
an outline pressed onto it, so its normals are the solid's and reflections
run on over the gaps. An outline must not cross itself, or the metal comes
out torn (test `no_panels_outline_crosses_itself`, over every body). A wheel
stands in a closed box: `well_ring` around the opening `arch_line` cuts,
a wall behind it, `clear_wells` for whatever of the cabin would stand in it
(tests `nobody_sees_through_a_wheel_arch`, `nothing_stands_in_a_wheel`: add a
body and they look at it from the sidewalk). Closest, the gaps have rolled edges, lamps are bowls
with lenses under a cover, and the windows are holes with clear panes over
a cabin (`vehicle_near_cabin.rs`: seats, dashboard, wheel, door panels, trim
by class). Faces are drawn from one side only, so whatever a window lets you
look at needs a face toward you: a cabin has to be lined all around, and its
parts have to end inside the metal and the glass (test
`a_cabin_is_closed_and_stays_inside` looks into every body from nine places).
The other files: `form` (a car's shape), `car`, `face` (four
fronts and four backs, picked from the variant), `cab` (vans, trucks' cabs,
box bodies: `Shell`), `bus`, `heavy` (chassis, box, tank), `works`, `loads`,
`kitchen`, `service` (police car, ambulance, fire engine), `air` (the sidewalk
robot, the police and rescue helicopters, the air taxi), `wedge` (the
angular pickup), `rims`, `marks` (signs, light bars), `kit` (what a tuned or
worn car wears). `Service` liveries exist for drawing only: no car in the
sim has one.

**The closest models** (`render/close_cars.rs`) are lent to the vehicles
within reach of the eye (34 m at High, 20 m at Medium, 14 m at Low, measured to the
nearest end of the body, so an 18 m bus is not half dark when its tail is beside you), built
beside the frame as a car comes near, at most 28 at once (in a jam the reach
shrinks to that many). Only what is in the picture or just beside it gets one,
and nothing in a tunnel under the street (`near_eye`); behind you they are
taken back, but stay built for when you turn. The near model's own range
starts where the closest one's ends, so Bevy dithers the swap, and the panes
grow opaque toward it. Every part of a vehicle goes to the graphics card
welded (`MeshData::weld`, `mesh_util::vehicle_mesh`): corners that are alike
in all that is drawn are one, which halves those of trucks and buses. Panes
are a mesh of their own in a second copy of the paint (premultiplied, no depth
written), one mesh for all of a car's glass drawn outer side only, so windows
never sort against each other within a car. That paint is in the picture from
the start, on a triangle without area (`ready_the_glass`): Bevy builds a
pipeline when something is first drawn with it and leaves that out until then,
and the first cars you came to stood without glass for seconds. Now the load
card waits for it. In the sun's shadow maps a light body stands in for each:
the near model with its windows and lamps open (`vehicles::shade_of`), on a
layer only the sun looks at (`depth::sun_only`) and drawn from both sides, or
the sun that comes in at a window would leave through the inside of the door
across. A shadow map shows nothing finer, and every cascade draws its casters
once more (test `a_light_body_throws_the_shadow_of_the_closest_model`).
Status: `render.vehicles.close` and `close_triangles`. Cost on an RTX A4500
(High, 1600 x 900, a Hong Kong jam with 27 of them in view): 1.1 ms in the
passes Bevy times, about 1.5 ms of a GPU frame of 10.3 with the sun's shadow
maps.

**People aboard** (`close_cars::Aboard`): the citizen the sim has at the
wheel, then its passengers (a cab's rider while the meter runs, a bus's
passengers, a unit's crew in uniform until it is out on scene), in the cabin's
seats (`VehicleMesh::seats`) as the near figure, a driver's hands on the wheel,
anyone else's in their lap (`nd_procgen::person::seated`); a driver nobody is
named for is a plain person picked from the vehicle's id. Parked cars are
empty. Each is posed for good and built beside the frames, and drawn in the
near figures' own material with bones that do nothing (`people_rig::STILL`),
without its glow and a little darker (`people_rig::Pictures::indoors`): the
light strips on clothes outshone the street behind a car's window.

**Riders** (`close_cars::Place::On`, `nd_procgen::person::astride`): the closest
model of a motorcycle or scooter has nobody painted on it, but says where one
sits (`VehicleMesh::astride`: seat, grips, pegs or footboard, how far they lean,
what the bike goes with). The citizen riding it takes that place as a figure of
their own height and build, moved forward on the seat until hands and feet reach,
in what one wears on it (`Look::rider`): a full-face helmet in the bike's paint
(`props::helmet`, four designs), gloves, a padded riding jacket, leathers on a
cruiser, a street jacket over their own pants and shoes on a scooter. They are
drawn in the street's light, not the cabin's, and throw their own shadow; the
bike's light body is that of its empty twin. A bike gets its closest model only
once its rider's mesh is ready, so nobody is ever missing from a saddle. Test:
`a_rider_sits_on_every_bike` puts sitters of every size on every kind.

**The board of a bus** (`VehicleMesh::board`, `close_cars::line_of`), behind
its windshield, shows the line it drives by its name in the Lines window, NOT
IN SERVICE on the way to the depot, and nothing when it is parked. A name too
long for letters one can read goes in parts, three seconds each
(`Board::pages`): "Static Gardens - Jade Terraces" says STATIC GARDENS, then
JADE TERRACES.

**Switched lamps** (`render/switch_lamps.rs`): a body has its roof sign or
warning lamps dark; their shining selves are meshes of their own
(`VehicleMesh::switched`) that hang on it and are shown while the sim says so:
a free cab's sign; the two halves of the lamps of a unit on a call, of the
police car ahead of a convoy, of a truck out to a wreck, by turns. A crashed
vehicle blinks its turn signals: `VehicleMesh::hazards` puts one at the outer
corner of each head and tail lamp of whatever body it is, and `stunts.rs`
hangs them on it. The smoke of a wreck's hood and of a takeover's tires is a
handful of soft puffs with the steam's texture (`stunts::Smoke`).

**Fire, smoke and water** [r45-fire] (`render/flames.rs`, `flames.wgsl`).
Whoever has something burning puts it on the `Stage` each frame: burning
buildings and boats (`emergency.rs`, `Stage::blaze`), a tower's floors, the
hoses' water and the mist where it lands (`fire_scene.rs`), campfires and
brush fires (`wild.rs`). `play` draws what is on it with one material on cards
that turn to the eye, and gives up to ten of them a light.
A building burns on its highest roof as it is drawn, all of it at the worst
(`fire_scene::Roof`: the smallest box around that roof, found in the building's
mesh when it is made), and the ladder and the hoses reach for the nearest edge
of it. Until it has been drawn, the middle of its lot stands in.

- *Flames* play a film of burning gas: 64 pictures of a small fluid simulation
  (`tools/fire/flames.py`; the file keeps how hot the gas is and how much it
  covers, the shader makes the color). A fire is 5 to 36 tongues by its size,
  each from its own place in the film, at the pace of its size (a campfire
  flickers, a burning roof rolls). Between two pictures the gas goes on upward,
  so slow ones do not step. Sparks fly over large ones.
- *Smoke* is 9, 17 or 28 puffs (Low, Medium, High) that grow and thin out as
  they rise and drift with the wind: four puffs at sixteen ages
  (`tools/fire/smoke.py`), stored as how much each covers and how much light
  comes in from its sides. So the sun lights the side toward it, the sky the
  top and the fire the foot, at every hour. `Smoke::white` runs from black
  smoke to steam; a fire under the hoses smokes less and steams more.
- *Water* is three crossed sheets along its arc: a rope of threads two fingers
  thick at the nozzle, then torn into streaks and drops, with a white puff
  where it lands.
- *The crew* points its branch pipe where the water goes [r45-crew]: the pipe
  tilts in steps of 15 degrees (`people::Tilt`, part of the stance, so each
  tilt is a figure of its own), and `fire_scene::throw` takes the lowest one
  whose arc carries. The higher the roof, the further along the sidewalk the
  crew stands (`CREW_OFF_ENGINE` and more), so the pipe need not point
  straight up; the hose falls out of the engine's panel and lies clear of it
  in one flat bend.
- *The outriggers* [r45-polish] go out as far as there is room on each side
  (`fire_scene::outrigger_slides`): all the way over the road, on the curb side
  to the edge of the street and no farther, as crews do there. So nobody walks
  through one and none stands in a tree's planter (test
  `an_engine_short_jacks_at_the_curb`).
- *Whoever lies hurt* on the street lies to the curb side of where it
  happened, as far out as it takes to be clear of every vehicle that stands
  there (`fire_scene::thrown_clear`): a wreck is pushed to the road's edge, and
  used to stand on them (test `nobody_lies_under_a_wreck`).
- All of it hangs still while the game is paused, takes fog, and gives way
  softly where it meets something solid (not on Low: no depth picture).
- The pictures are in `assets/fire` (5.6 MB, Git LFS): a `.reel` is one DDS
  file per picture, one after the other, made by us (no outside source).

The nearer models hang on the far one's entity, so whatever hides, moves,
lifts or removes a car takes all of them, and in the stand-in views (heat,
focus, ghost) they count as that car (`swap.rs`).

All models carry per-vertex part tags for the **car paint**
(`render/car_paint.rs`): paint finishes (solid, gloss, metallic flakes, pearl,
matte wrap, worn), glass, chrome, tires, trim, alloy, cloth, leather, lens
covers, license plates (each vehicle's own number, `close_cars::Number`, on its near
model too); dirt low on the body by wear and class; a water film
and beads in rain (and on melting snow). Rust is a patch of the body's own
paint that the shader eats out from the middle, so it has to lie on that
paint: `kit::rust` puts it on a car's arches and door bottoms, and
`B::wear_marks` asks for it on a wall, where `kit::weather` finds metal in the
wall's color once the body stands (test
`rust_lies_on_paint_of_its_own_color`). Glossy parts also **mirror the
street**: the shader follows the mirrored ray through a map of the ground
around the eye (`render/street_mirror.rs`: 256 x 256 cells of 1 m, each with
the height of its top and the color of the wall under it, read from the far
cells' simplified houses and repainted beside the frame as the eye moves), so
a car shows the houses beside it with rows of windows, the road low on its
doors and the strip of sky over the roofs. A second map has the wall that
stands in each cell (`Wall`: the way it faces, where it stands, where it
begins and how wide it is): the ray is met by that wall as it is built, and
windows and signs are measured from its own end. Never measure them by a
direction the shader worked out from the heights: a hair's turn of it, a
kilometer from the middle of the map, is meters along the wall, and the
windows race over a door in zebra stripes (test
`houses_hold_still_in_a_door_far_from_the_middle_of_the_map`, which runs the
shader itself on Windows' software renderer). Where no wall is (a steep bank of
grass, a hedge) nothing has windows. The wall's color is run together from the
house's cells around there (`wall_color`). Under TAA each frame looks from a
slightly different place, which melts the map's squares into each other (the
two parts of the jitter must step on by amounts of their own, or a net stays
in the picture: test `a_look_wanders_over_all_of_a_square`; within 20 m of the
eye it takes two looks a frame, within 9 m four); on Low, without it, the map
is read between its cells (`MELTS` in the shader). After dark the windows in
those walls are lit, the lamps' pools lie on the mirrored road, and neon signs
stand on the walls where the city has neon (letters in a frame, their color by
the place; `ND_CAR_NEON` scales them); a wet road adds a soft light of the
same colors. [r45-polish] Only as far as lit signs are really near: the coarse map of
the street's light (below) says how much of a neon street it is, for panels, glass and
door mirrors alike, and an empty highway has none (test
`neon_lies_in_the_road_only_by_lit_signs`). Rain drops are laid on a body as seen
from above, from the side or from its end, whichever shows that side of it best
(`laid`; test `drops_are_drops_on_every_side_of_a_body`). The heat, focus and ghost views swap the paint for a stand-in
copy with the effects off.

**Near models on demand** [r45-polish] (`render/near_cars.rs`). A near model is
about a megabyte on the graphics card, and a big city has some 500 looks. A vehicle is
spawned as its far meshes, each knowing what it is up close (`close_cars::CloseUp`);
the near meshes are hung on it when the eye is within 1.3 times the near range and
taken off past 1.5 times, and a look nobody has been near for 150 s goes
(`HANG`, `KEEP`, `LET_GO`). `render.vehicles.looks` in the status counts those
held. A near mesh casts a shadow from its first frame if the far one did (left to
`far_lod::mover_shadows`, it had none for up to eight). A far mesh alone is drawn at any distance by a visibility range as well: change a
range, never take one away. Bevy decides whether a mesh dithers when it is given its
pipeline, and one whose range goes while it is in the picture may stay invisible with
only its shadow left (people did after a pause, `near_people::alone_range`).

**Built beside the frame.** A variant nobody has seen yet takes 15 ms to
build near and about 90 ms closest. `VehicleRender::ready` starts that
and says no until it is done; every system that spawns
vehicles in the city asks it first and looks again next frame. The player's car and
`vehicle_show` build theirs at once. Whatever stands right before the eye, vehicles
and people at their near and closest levels, is built through
`first_build::near_job`, on threads of its own: behind the ground and the far cells
that a camera jump asks of `first_build::pool()`, cars beside the camera stayed
blocks for over three seconds on a busy machine. During the first build the loading
card waits for all of them.

**Parts lent late.** Bevy 0.19 tells entities in its list of moved trees
apart by index only, so a part hung on a car in the frame in which another
entity gave back that index can stay at the world's origin for good if the
car stands still. `render/fresh_children.rs` marks every parent that gets a
child, for the whole game; keep it until the engine compares the generation.
A part hung on a car that is taken down in the same frame (another city is loaded)
would lie at the origin without a parent: hang it with `fresh_children::spawn_on`,
unless whoever hangs it keeps a list and takes it down itself (`near_cars`,
`close_cars`).

- **On a slope** [r45-cars]. A vehicle stands on both axles (`lift::stance`:
  the heights under the front and the rear axle of its `Gear` give the height
  of its middle and its pitch), on the road, parked, on a unit's beat. Drawn
  level it had one end's tires 7 cm in the road on a 5 % grade. Whatever stands
  (`Grounded`) carries its axles as `lift::OnWheels`. What is left at a curb (parked
  cars, cabs at their ranks, food trucks) carries the street it stands on as
  `lift::AtCurb` [r46-fix] and is as high as that: where another street crosses over
  it, the drawn ground is the upper one's, and they stood on the bridge.
- **Turning wheels.** A near model's road wheels are built apart from its
  body (`VehicleMesh::wheels`: each wheel's axle center, radius, whether it
  steers, and one of `wheel_meshes`, shared where alike). Vehicles on the
  road, and the player's car, wear the body without them (`spawn_road`) and
  `render/vehicles.rs roll_wheels` lends wheel entities (children of the
  body, near range) to the ones within the near range plus 15 m of the
  camera (dropped at plus 40 m): they spin by the distance driven along the
  nose (backwards when reversing) and the front axle steers, held to
  0.5 rad (`vehicle_pose::LOCK`). Everything that stands still (curb
  parking, cab ranks, food trucks, lot cars, stunts) wears the body with its
  wheels on.
- **Machines at work** [r45-polish]. The excavator of the clean-ups and the
  one that takes a building down are one drawing (`nd_procgen::excavator`):
  undercarriage, cab, boom and arm. At a clean-up it digs (`dig_pose`), at a
  demolition it stands (`excavator::stand`) with its bucket on the ground or its
  jaws at the wall (`Arm`; tests `the_bucket_rests_on_the_ground`,
  `the_jaws_reach_the_wall_and_stop_there`).
- **Underglow** shines on the road at two fifths of what the palette's neon
  gives (`nd_procgen::vehicles`, `underglow`): at full strength it was a searchlight under
  the car.
- **Lot cars.** `draw_parked` leaves a car in `Geometry::parked` (not the
  mesh) when the geometry is `live_parked` (the city sets
  `Extras::live_parked`); the chunk spawns each as a `LotCar` entity
  (`render/lot_cars.rs`) dressed with the shared far and near models like a
  kerbside car. Previews, the viewer and the tests still bake them in.
- **Fleet names.** `VehicleModel::name` (a `FleetName`, saved as a string,
  empty by default) holds the company a fleet lorry or van belongs to
  (`World::fleet_name`, set with its livery: `World::wear_fleet`); it is
  out of the variant key, and `vehicles::fleet_name_mesh` writes the mark
  and name on both sides (`name_strip`) as a child mesh in the car paint.
- **Steering through turns** [r31-vehicles] (PT31-4, `render/vehicle_pose.rs`).
  A road vehicle is posed by a bicycle (Ackermann) model, not turned about
  its middle along the path's tangent: the front axle runs along the sim's
  path (`Car::pose_at`) and the rear axle is dragged after it in short
  steps (it can only roll along the body), so the back swings in through a
  turn; the front wheels point the way the front axle moves (`Follow::steer`),
  which `roll_wheels` uses. Each variant's
  axles come from where its wheels were drawn (`VehicleMesh::gear`: the
  front group's and the rear group's middles). An articulated lorry and
  the 18 m bus are cut at their joint (`Gear::joint`, the trailer's vertex
  ranges, `VehicleMesh::articulated`): the trailer body, lamps, wheels,
  boxes and fleet name are a child of the front turned about the kingpin
  (`hitch_transform`), its own axle dragged after the kingpin the same way
  (off-tracking, folding held to 1.3 rad). Buses keep their real long
  overhangs, which now swing out. Drawing only: the sim's positions and
  timing are untouched and on a straight road the body stands where it did;
  a jump over 40 m in a frame (a load, a bay) starts the pose straight.
  (The `ND_CAR_POSE=0` comparison switch was removed in r37-app.) Bikes lean into the
  turn (`tan(lean) = v^2 k / g` from the steer angle). Other code that
  reads `body_pose_at` (selection outlines, the chase camera) still uses
  the sim's pose, at most about a metre off in a tight turn.
- **Motorcycles and scooters** [r31-vehicles] [r45-cars] (`vehicles_bikes.rs`). Eight
  kinds, picked from the model's class, paint, wear, tuning and livery (all
  in the variant key, no sim field: `bike_kind`): a `Motorcycle` is a sport
  bike (faired, twin slit lamps, neon fairing strips; every tuned bike), a
  cruiser (teardrop tank, chrome V-twin and pipes, wire wheels, forward
  pegs, round lamp), a naked street bike (red trellis frame, neon ring
  round the lamp) or an adventure bike (beak, tall screen, panniers, crash
  bars, 21/18 inch spoked wheels); a `Scooter` is a delivery scooter (any
  fleet livery: top box with the fleet's lit sign on three sides, the
  rider in the fleet's helmet and jacket, a phone on the bars), a classic
  Vespa-style scooter (curved apron, cowls, tan seat, chrome) or an
  electric moped (neon halo lamp and side strips, no exhaust). The gangs'
  `AkiraBike` is a low rider: feet forward between the wheels, a nose and a
  tail over them, a line of light along the sills. Each sits on
  its real wheel sizes, wheelbase and seat and bar heights (sources in the
  file's header). Lamps (headlamp, tail lamp, four indicators) are in the
  lights mesh, so they glow at night. Up close the rider is a real figure
  (see "Riders" above); on the near and the far model they are part of the
  bike's mesh, lofted like the near
  people: a torso through rings, tapered limbs bent to the grips and pegs
  (two-bone), boots, gloves near, a full-face helmet with a dark visor and
  a reflective or neon stripe, sitting crouched, upright or laid back by
  kind. Far models stay under 600 triangles; the near model's wheels are
  apart (`VehicleMesh::wheels`), so they spin and the front one steers, and
  the renderer leans the bike into turns (`vehicle_pose`). Parked, a bike has nobody in the
  saddle and stands on its center stand (`vehicles::standing`: 1 in the
  model's `boxed`, as for a food truck's open hatch).

## Boats [r46-boats]

**Which look.** A ferry looks like the district the first terminal of its
line stands in, a fishing boat like its port's. The rule is in the simulation
and knows nothing of boats: `nd_sim::livery::Livery::of_look` turns a
district's `Look` into one of nine families, `Livery::paint` holds the
family's colors, and `Districts::livery_at` asks for a place (a dock within
100 m of a district's cells stands in it). Whatever else is to be dressed by
the district of its depot asks there too. A player can pick another look on
the dock's card or with `dock_boats` (`Port::livery`; none: like the
district). A boat's look is read again only while it lies at a quay
(`fleet::wears`), so nothing changes out on the water.

| Family | Districts | Ferry | Fishing boat |
|---|---|---|---|
| Kowloon | Kowloon, Lantern | double-ended, two open decks, a wheelhouse at each end, one funnel, green under white, let-down canvas | a wooden junk with a high stern, and sampans about the quay |
| Harbor | Harbor pastel, Tourist, Suburban, Garden | small, planked, pointed at both ends, everyone on one open deck under a striped awning | wooden |
| Steam | Historic, Brick and steel | a narrow riveted hull, paddle boxes, a long saloon under a promenade deck, a tall thin funnel | steam drifter |
| Empire | Empire | broad and blunt at both ends, heavy guards and rope fenders, a pilothouse over each end, one fat stack | steam drifter |
| Glass | Tech campus, Glass campus, Capsule, Skyline luxe | a catamaran, one long glass cabin with a swept nose, the bridge a pod on its roof | steel |
| Solar | Solarpunk, Eco | a broad timber punt under one flat roof of solar cells, planters along the rails, two small windmills | wooden |
| Neon | Night market, Neon strip | dark, hung with paper lanterns, tubes along every edge, a sign over the upper deck, nets of bulbs from the mast | steel |
| Patchwork | Patchwork | an old hull under odd plates and many tires, the body of a bus for a saloon, a tarp on poles, the wheel in a box | wooden |
| Plain | outside any district | a steel boat with a high bow and a square stern, one closed saloon under an open deck | steel |

Size, seats, speed and routes are the kind's (`boat_size`); every look keeps
inside it and under its `air_draft` (test
`every_look_keeps_to_the_size_of_its_kind`), and the looks differ by outline,
not only by color (`a_look_is_told_by_its_shape`). Yachts are the same
everywhere.

**A model** (`boats/model.rs` `BoatModel`) is more than its meshes: `geo`
with the shared detail layers, `glass`, `afar` (what stands for the glass from
far off), `lit` (glows at night), `at_times` (parts for a time: the gangway
and the chain on either side, canvas in the rain, nets in or out, the catch by
quarters, sails), `places` (where somebody can be: seat, rail, helm, gangway,
haul, mend), `lamps`, `lanes` for cars and `cleats` for the mooring lines. The
hull is lofted (`hull.rs`: sheer, flare, two kinds of end), decks and cabins
are outlines at a height (`decks.rs`), small parts are in `kit.rs`. Boats wear
copies of the city's materials, because those vary with the place in the world
and would crawl over a moving hull (`fleet.rs` `Fleet::ready`). Their `Matte`
is whole paint, without the scratches the city's has for poles and grilles
(`Fleet::paint`: private boats, launches and the boats moored at the marinas
wear it all over); steel decks are `RoofFelt`, paint with grit in it; plants
keep the city's own leaves, which the foliage shader knows by their material.
Panes are the vehicles' clear glass, in a copy that turns opaque where the
rooms behind it end (`VehicleRender::cabin_glass`, over `DetailBand::Close`)
and not where the closest cars do. Rust runs down from
the scuppers on the skin as it is drawn (`kit::run`, `sheet::spot`): place,
texture and color are the hull's, only the middle of the streak is dirt.
Every boat is checked for faces that lie in one plane and would flicker
(`no_two_faces_lie_in_one_plane`, down to 5 cm²; the docks too) and for parts
that touch nothing (`nothing_aboard_hangs_in_the_air`).

**The pier** knows where every look has its gates (`boats::gates`). The posts
and benches of its shelter (`docks::shelter`) and its bollards stand clear of
them all, so whatever ferry calls, its gangway comes down on an empty deck
(test `a_gangway_comes_down_on_a_clear_pier`). A dock's lanterns (two under a
ferry pier's shelter, one on its pontoon, one at the head of a marina's or a
fishing port's pier) are recorded as every lamp post's are (`Geometry::lamps`)
and light it after dark (`street_look::LotLamps`).

Its layers are the city's (`Lod`): always the hull, decks, roofs, stacks and
lamps; to 700 m the thin fittings (`kit::fitted`: strakes, caps, posts,
sashes, the bulbs' glow); to 320 m the insides of houses, benches, rails,
tires, life rings; to 140 m what hangs or lies about (tires' ropes, bolts,
small gear). Triangles, beyond 700 m / near, with every layer:

| | Ferry | Car ferry | Fishing boat |
|---|---|---|---|
| Plain | 3,600 / 21,200 | 6,500 / 31,500 | 2,300 / 8,700 |
| Kowloon | 5,200 / 37,400 | 6,800 / 34,800 | 1,800 / 6,300 (sampan 600 / 1,600) |
| Harbor | 3,700 / 12,300 | 6,300 / 26,600 | 2,100 / 5,800 |
| Steam | 4,400 / 28,000 | 7,500 / 35,600 | 2,600 / 7,400 |
| Empire | 5,600 / 25,700 | 6,800 / 34,600 | as Steam |
| Glass | 6,400 / 18,600 | 6,800 / 29,400 | 2,300 / 8,400 |
| Solar | 6,200 / 26,100 | 11,200 / 47,400 | 2,300 / 6,500 |
| Neon | 12,000 / 44,800 | 14,200 / 53,600 | 3,000 / 10,200 |
| Patchwork | 3,700 / 16,400 | 5,500 / 33,100 | 2,300 / 6,900 |

A look is made once, when its first boat is to be drawn, on the renderers'
job pool (`Fleet::look`, `CellJob::detached`): with tangents and the light on
its decks a ferry takes 10 to 27 ms. Until it is there the boat keeps the look
it had, or is not drawn; the loading card waits for it.

**People aboard** (`fleet.rs` `Yard::seat`): the seats fill by a hash of the
boat, so the same person has the same place each time you look; there are as
many as the sim has aboard, up to the places there are; nobody past
`PEOPLE_REACH`. Two hands haul nets while the nets are out and mend them on
the way and by day at the quay; no one is aboard a fishing boat laid up at
night. A test drops a plumb line from everyone's feet to the deck
(`people_aboard_stand_on_the_deck`), so a new boat with a badly placed bench
fails there.

**At night**: `lamps` light the deck by an additive glow over it, laid on the
deck as it rises and no farther than it reaches (`boats/light.rs`), and up to
the pool's share of them are real lights of `street_look.rs`
(`StreetLamps::afloat`), so the water and the pier take them; side lights are
red to port and green to starboard, the masthead light is white.

## Close-up realism, round 19 [r19-photo]

- **Macro variation** (`render/weathering.rs weather_macro`): every mesh
  that wears a weathering material also gets broad world-space light and
  dark patches (about 3, 9 and 32 m) and a faint warm/cool drift over its
  tiling texture, strength by surface (`macro_strength`: most on dirt,
  lawns and asphalt, a little on walls, none on glass). The terrain tiles,
  the street asphalt and parks' lawns, dirt, paving and stone now wear
  their weathering material for this alone (no channel, no grime), so the
  1-6 m texture tiles stop showing as a grid. Three noise lookups a pixel,
  no texture, no draw call. `ND_MACRO_VARY=0` turns it off.
- **Asphalt texture**: no crack contour in the clean tile (it closed into
  the same dark teardrop in every 4 m tile on every road).
- **Footbridge stairs** (`nd_procgen::footbridge`): flights start at the
  deck's edge (walkers hold the deck level over that stretch:
  `WalkGraph::level_on_leg`, `STRAIGHT_HEAD`), risers of about 0.17 m,
  solid steps down to the soffit, steel stringers, glass balustrades with a
  handrail and mid rail on posts that meet them, a level rail end and newel
  post at the foot; the deck's balustrade opens where a flight leaves and a
  stair-head end is railed across (`stair_heads`).
- **Props**: benches slats and frames, weeds low
  ragged tufts, park ponds and fountains lit water (not glow) and reeds in
  leaning clumps, mid-tier park paths a concrete edging.

## Building depth, round 20 [r20-photo]

Windows, roof edges and the foot of the wall had no depth: every pane and
frame was a decal a few centimetres proud of a flat wall. Now (report
`docs/playtest/photo_report_2026-11-28.md`):

- **Window reveals** (`Face::reveal`, `parts/mod.rs`): a surround standing
  9.3 cm proud of the wall (`REVEAL`) round the opening, with its returns
  (head, jambs and sill board, a shade darker) running back to just behind
  the glass, so the pane sits *in* the wall. 16 triangles, in `Lod::Near`;
  the flat frame stays in the base mesh for distance. Skipped on a face
  that already stands more than 0.25 m past its lot. Depths are kept off
  the round centimetres the styles' own boxes use (the coplanar guards).
- **Sills** (`set_in`, `parts/facades.rs`): a cast sill 7 cm thick, 17 cm
  proud, in `Lod::Mid`, under every generic punched window (`windows`, the
  layout kit's `pane`) and on about a third of the Hong Kong flats; the styles
  with their own sills (harbour, brick, oldstone, garden, solarpunk) keep
  theirs and gain the reveal. Ribbon windows (`band_windows`) get a
  reveal too.
- **Dense rows** (`hk::flat_windows`, `kit::dense_windows`: hundreds of
  windows to a tower) set their windows in reveals only below
  `REVEAL_UP_TO` (12.5 m, about four floors): the street sees those, and
  the detail stays inside `geometry_stays_near_its_lot`'s budget. Above it
  the flat frame stays; the walled city's rough cells keep flat frames
  throughout (`FlatDress::deep` false; their detail was at its budget).
- **Roof edges**: every `parapet` wears a coping (a pale slab 5 cm wider
  each side, `Lod::Mid`; `parapet_bare` for the walled city's rough
  cells); pitched roofs in harbour, brick and garden styles get a fascia
  board and a gutter along the eaves (`harbour::eave_trim`, `Lod::Mid`).
- **Base course** (`base_course`, `parts/solids.rs`): a darker cast band
  0.55 m high, 3.5 cm proud, round the foot of the common walk-up,
  courtyard, slab, clinic and service masses (`Lod::Mid`).
- **Props**: street lamps a round hooded lantern on a tapered pole (cast
  collar near), rack bikes'
  wheels 12 segments and parked bikes' 18 (were 8 and 10).
- **GPU time**: `ND_GPU_TIMING=1` adds Bevy's `RenderDiagnosticsPlugin`
  (timestamp queries around each render pass) and `frame_stats.gpu` reports
  the per-frame sum of the top-level passes and each pass. Bevy 0.19 does
  not time the shadow passes on the GPU, so the total is a lower bound.
  Windows counts the whole: the counter `GPU Engine`, `Running Time`, of the
  game's process, read before and after some hundred frames (`frame_stats`
  counts them) while no other game runs and the card is at full clock speed.
  [r46-trees] It does not time the volumetric haze either. Three ways to the
  whole of it, each with its trap:
  the **frame time at 4K** (High, paused, no vsync), where the card holds the
  frame (`nvidia-smi --query-gpu=utilization.gpu` says 99 to 100 %): the safest
  judge between two builds, when nothing else draws;
  the **card's clock** (`nvidia-smi --query-gpu=clocks.gr,clocks.mem`): at its
  power limit more work is a lower clock, and two builds at one clock and one
  frame time do the same work;
  **Windows' count** for the process (`\GPU Engine(pid_<PID>_*engtype_3D)\Running
  Time`, read before and after a few seconds of frames;
  `runs/r46-trees/tools/busy.py`), which can leave work out: it said 20 ms of
  a 32 ms frame while the driver had the card 99 % busy with that game alone,
  and it gave the haze 5.8 ms of a 4K frame in one build and 0.8 in another
  with the same picture, the same frame time and the same drop of the clock.
  Good inside one run, not between two builds.
  Two things spoil every graphics time: another game on the card (20 to 35 %
  more), and the card's memory clock, which falls from 7,601 to 5,001 MHz (RTX
  A4500) when little is asked of it, as behind a frame that waits for the CPU:
  then all of it reads a third longer (one build came out at 9.3 and at
  12.3 ms). An empty compute context keeps the memory clock up while you
  measure (`tools/hold.py` there).

## Around the buildings, round 20 [r20-scene]

The leftovers of the round-20 photographer's report (PD1, PD2, PD4-PD6,
PD8, PD11, PD14), all procedural, render side only (no sim change, no
draws from the sim's random streams):

- **Night windows** (`nd_procgen::lights::lit_share`): a lit room in every
  home with somebody awake (`1 - e^(-awake / homes)` of the homes, not people
  over `homes x 1.6`), homes with only sleepers glowing by the hour
  (`sleeper_glow`: 0.5 at 21:00 falling to 0.12 at midnight and 0.07 in the
  small hours: a TV, a hall lamp, someone else up), and a closed, empty
  workplace keeping its shop windows and stairs lit in the evening
  (`after_hours`: 0.16 to 22:00, easing to the security lights' 0.05 by
  midnight). The sim sends half a town to bed between 21:00 and 23:00 and
  has half its people out of their homes at night, so the old share was
  barely over the daytime one at 22:00. Note for shots: the window share
  follows the **sim clock**, not a pinned `lighting` hour; step the sim to
  the hour for a night shot (r20-photo's night survey pinned 22:00 on a
  save at 00:00, which showed the city asleep).
- **Lawns** (`parts::lot_lawn`, in `parts::ground` for every `Foliage`
  ground): a lot's lawn about a quarter of the way to grey, drifted to straw
  by 4-20 % and lit 0.86-1.0 by a hash of the lot's centre; parks keep their
  own `lawn_colour` (`ground_plain`). The open ground and verges where the
  palette's ground is grass green are toned the same way
  (shared with the far ground).
- **Scaffold netting** (`construction.rs netting`, `Surface::Net`) [r43-color]:
  see-through mesh (alpha 0.6-0.88, the scaffold and the wall show behind) in
  one quiet color a site, its contractor's (`Coat::net`), so towers going up
  still differ. Full over the top 12 m, where the work is (`NET_WORKED`), in
  pieces below (`NET_LEFT`); some sides have none. Folds between the ties,
  sun-bleached drops, dust at the hem, a drop here and there rolled up. The
  same for building sites, demolition, megablocks, supertalls and the bamboo
  scaffolds. Never a colored wall the size of the building.
- **Pad steps** (`lot_ground::side`): a step between pads over 5 cm is a
  cast kerb (the walls' concrete, a shade paler) with a 22 cm coping on its
  higher side, not a dark earth face. **Terrace back land**
  (`harbour::back_land`): a rendered yard wall with a coping across the
  paved yards' end, low walls between the yards, and beyond, worn grass with
  a beaten path and a bare patch by the gate (hash of the lot's seed).
- **Kiosks** (`skyline.rs kiosk`, the luxe towers' fallback on a small lot):
  plinth, painted steel body with sheet seams (near), serving hatch with a
  counter shelf, a roller shutter part way down from a round shutter box,
  a canopy on brackets, the sign panel, a lid with a drip edge, a vending
  machine at a side with room.
- **Skid-row RVs** (`society::rv_kept`): a shell lofted from rounded
  cross-sections (`shell_ring`), a raked windscreen with cardboard on it, a
  camper's bunk over the cab, turned tyres with rims and hubs in dark
  arches, bumpers and lamps; same draws from its stream as before.
- **Shadow cost** (PD14): `ND_SHADOWS=0` starts the game with the sun's
  shadow maps off, for an A/B of the shadow passes (Bevy 0.19 puts no GPU
  timestamp round them). Numbers in todo.md (PD14).
## Architecture detail, round 20 [r20-arch]

Two passes run on every finished building (`buildings::finished`, before
weathering), working from the base mesh so every style gets them without
each generator drawing its own: `footing::dress` (and from it
`flank::dress` and `rooftop::dress`). Pure functions of the mesh and the
building seed (hashes, no RNG draws).

- **Base course** (`footing.rs`, `Lod::Mid`, PD13): every vertical wall
  quad 2.2 m or taller whose foot is on the ground gets a darker cast band
  0.553 m high (0.453 m on metal and timber sheds), 3.38 cm proud, with its
  top. It is cut round anything coming down to the paving in front of it
  (shopfront glass, roller doors, porches, and doors at frame depth that
  reach the ground; not graffiti or grime), and the cut ends are closed.
  Replaces r20-photo's per-style `base_course` (removed), so harbour,
  brick, old stone, garden, solarpunk, patchwork, lantern, HK, megablock,
  towers and the rest all have it.
- **Corner beads and quoins** (`footing.rs`, PD10): every outside corner
  of two such walls of one foot height: render, concrete and panel masses
  a painted bead (`Lod::Mid`, Matte, 10 triangles: an 11.5 cm arm along
  each face meeting in a 4 cm chamfer, a shade paler, with its returns),
  stacked into one run up a tower drawn floor by floor; stone masses and
  half the brick ones (by seed) cast-stone quoins up to 10 m (`Lod::Mid`,
  Concrete, 4 triangles a 31 cm block, alternating 44/24 cm arms, a
  shade's hash per block).
- **Blank walls** (`flank.rs`, base mesh, PD3): a wall 7 m+ tall and 5 m+
  long with under 2 % of its face covered by anything in front (windows,
  signs, pipes) and not backed by a facing wall within a metre (cells of
  one block); the four biggest of a building get patched repairs (a grid
  cell each, so none overlap), render joints at the floor lines and every
  4-6 m (render and concrete), rain streaks fading down from the top
  (per-vertex colour), and either the scar of a demolished neighbour's
  gable (cleaner render under a flashing line) or a faded painted sign.
  All in the wall's own surface 5-13 mm proud, in the base mesh (no
  mesh of its own: it reads from afar as weathering does).
- **Roof gear** (`rooftop.rs`, `Lod::Mid`, Matte and Concrete, PD7): a
  flat roof 7.5 m+ up of 30 m2+ (one connected piece) with fewer than 24
  triangles standing on it away from its edge, open to the sky (no
  pitched roof or canopy over the spot), and no rooftop deck: blocks of flats (slum, walk-up families) get one or
  two water tanks on legs with hoops and a ladder, and a stair overrun;
  offices, slabs, towers, shops and night spots a plant room with louvres,
  a door and a vent hood, one or two chillers on plinths with the pipe run
  to the plant room on stands, and condensers; an edge with no parapet a
  railing. At most 3 m tall (a deck's stilts clear it), placed on a 1 m
  grid in hash order clear of edges, walls rising through and each other.
  The shared `roof_gear` condenser and `chiller` gained fan guards,
  louvres and pipes (`Lod::Near`).
- **Roof trim** (PD9): barge boards up the verges of the harbour, brick,
  garden and old-stone (render and timber gables) pitched roofs
  (`harbour::verge_board`, `Lod::Mid`); the kit's lofted roofs
  (`kit::ridge_roof`, `kit::gable_on`: metal halls, lantern tile roofs)
  a gutter along every eave and a flashing board up every verge
  (`kit::roof_trim`, `Lod::Mid`; eaves and verges told apart by how far
  the ridge stands in from each edge).
- **Draw calls.** Each surface a detail layer uses is a mesh (a draw)
  per detail cell, so the new detail keeps to the surfaces the Mid layer
  already had (Concrete, Matte); a first cut in the walls' own surfaces
  doubled the visible meshes. Blank-wall dressing goes in the base mesh
  for the same reason.
- **A close band for buildings** (PD12): `Lod::Close` is a third detail
  layer, drawn within `DetailBand::Close` (140 m). The dense HK rows above
  `REVEAL_UP_TO` and the walled city's cells set their windows in reveals
  (and a third of the flats a sill) in it; `kit::dense_windows` too. The
  budget tests give it its own allowance (two and a half times the base
  budget, like Mid and Near together); a demolition site drops it.

## Detail leftovers, round 21 [r21-detail]

Render side only (nd_procgen generators; no sim change), hashes or the
style's own stream after its last draw, so every building looks as before
up to the new pieces:

- **Downpipes** (`buildings/downpipes.rs`, PD9's Left): every gutter a
  style draws (`harbour::eave_trim` for the harbour, brick and garden
  roofs; `kit::roof_trim` for the kit's lofted roofs) records itself in
  `Geometry::gutters`; the finishing pass (`footing::dress`) finds the wall
  under each end (facing the same way, its top near the gutter, behind the
  gutter line), follows that wall plane down through the walls stacked
  under it to its foot, and runs a pipe: the outlet, a swan neck back to the
  wall, 8.8 cm off it (clear of the base course, beads and quoins), 0.5 m in
  from the wall's end, a shoe at the foot and a bracket every ~2 m. One end
  of a short run (by hash), both ends of a longer one, one every ~12 m on a
  long terrace. No wall under an end (an open shed, a canopy): no pipe.
  `Lod::Mid`, Matte (no new draw).
- **Painted wall signs** (`flank.rs`, PD3's Left): the faded sign on a big
  blank wall carries real words (a fictional trade name and a line under
  it, `WALL_NAMES` / `WALL_LINES`) in the logo font, strokes flaked off by
  a hash, in the wall's own surface with world-projected UVs (the brick or
  render shows through the paint), base mesh.
- **Terrace back land** (`harbour::back_beyond`): the worn grass, beaten
  path and bare patch past the yards, shared by the pastel, brick and
  gabled rows (the gabled row gains a stone wall across its yards' end);
  the timber-and-glass terrace gets back gardens (patio, grass, slatted
  fences between and across the end) and the same beyond.
- **Kiosks**: `glasscampus::kiosk` is a coffee pavilion (plinth, mullions,
  a roof slab reaching over the counter with downlights, the counter and a
  lit menu screen inside, a bar shelf and stools, a name strip);
  `patchwork::corner_kiosk` gains `kiosk_dressing` (sheet seams, a chalked
  price board, a chest freezer and an enamel sign on the side, a gas
  bottle).
- **Gallery checks**: the live-music hall's back (`music_hall_back`: brick
  piers and a cast band on a brick hall, two fire exits with canopy lamps,
  air handlers, downpipes); the twist tower's lit panes laid on the twisted
  glass (the flat panes crossed the ruled
  facets and showed as white wedges after dark); the tidal plant's land
  side (`waterworks::tidal_pad`: switchyard, control block and car park,
  roadway, grass margins on the free pad).
- **Capsule windows and signs** (Harvey 2026-11-28: flat, stuck on):
  `kit::domes::porthole_on` bends every ring of a porthole or slot onto the
  curved shell (a drum's curvature across, none up; a ball's both ways,
  the meridian's own radius) instead of a flat disc standing off it by the
  sag. Base mesh: a frame disc lying on the shell and the pane 2.2 cm over
  it, each a fan bent onto the curve (8 triangles, as the old flat caps;
  a cap of a bent ring folded and showed the wall through slots), the pane
  5.2 cm off the true curve (1.6 cm z-fought over the facets' edges); mid
  layer: a rounded lip 12 cm proud whose inner face (the reveal, a shade
  darker) runs back down to the pane, so the glass reads as set in. Signs: the
  emblem disc carries the shop's name (`capsule_name`, fictional) in lit
  letters (was a dot); a shop's drum wears its name in raised lit letters
  bent round the springing stripe over the street door
  (`capsule::collar_sign`, each letter square to the drum where it
  stands); a capsule tower's or saucer stack's on the lobby's canopy ring.

## Distance detail: the far LOD [r21-lod]

The first step toward our own "Nanite" (`render/far_lod.rs`). Past the detail
bands, the building base meshes themselves get a far version:

- **What is dropped.** Each chunk layer's base mesh without triangles smaller
  than `MIN_AREA` (0.2 m²: trim, rails, rooftop gear, small box edges) and
  without window frames behind a pane (a Matte decal 1-8 cm behind a Glass,
  Glow or boarded pane, found by a 2 m hash of the panes). Walls, roofs,
  panes, `Foliage` (kept whole; the trees left these meshes in round 46) and
  every glow stay; the glow keeps one mesh at every distance, so the night
  city is unchanged. Big city: 2.19 M base triangles (non-glow) -> 1.05 M before the
  trees were kept, ~1.17 M after (`far.triangles`).
- **Merged.** The settled layers' far meshes are merged per surface over a
  512 m cell (`CELL_CHUNKS` = 4 chunks a side) on the async pool when a chunk
  in it changes (all at once after a load). Live layers (sites, car parks)
  keep a far mesh of their own per chunk (they change too often to merge).
- **Switched.** Near base and far meshes of a cell are placed at the cell's
  centre and carry abrupt `VisibilityRange`s meeting at the same distance
  from it: to far past `SWITCH_OUT` (900 m), back to near inside
  `SWITCH_IN` (860 m); `switch_cells` moves both ranges when a cell flips,
  so the shown side stays shown (no flicker at the edge). The nearest
  building of a cell is then at least ~500 m off, where what was dropped is
  below a pixel. A dithered crossfade was tried first and dropped: its
  shader variants (discard in the prepass and opaque pass for every
  building material) cost ~30 s of 100+ ms frames after the first load and
  gave the GPU nothing back.
- **Shadows.** Detail-layer meshes (`DetailShadow`) stop casting shadows
  past 760 m from the camera on High, 280 m on Medium and Low
  (`detail_shadow_reach` [r43-light]); vehicles and people cast within
  700 / 160 m on High, 250 / 70 m on Medium; on Low vehicles within 45 m, so
  a car beside you stands on its shadow and its roof keeps the sun out of the
  cabin (`mover_shadow_reach`, the `MoverShadow` marker); far cells cast from the
  simplified mesh. Weathered twins (`weathering.rs`) copy the marks
  (`copy_marks`), since the twin is the mesh drawn.
- `ND_FAR_LOD=0` draws every chunk at full detail at every distance (for
  A/B runs in one exe).
- `status.render.building_triangles_drawn` (building triangles in the meshes
  the camera drew last frame, after culling), `building_drawn` (meshes and
  triangles drawn by kind: `near_base`, `far`, `glow`, `detail`, `other`) and
  `far` (`cells`, `meshes`, `triangles`).

**Bevy meshlets (feasibility only).** Bevy 0.19's virtual geometry needs
`MeshletMesh` assets preprocessed offline (meshoptimizer clustering and a
DAG of simplified clusters), its own material path (no vertex colours, our
weathering and window-light extensions would need porting) and storage
buffers. Our chunk meshes are rebuilt at run time on every edit and lean on
vertex colours and two material extensions. It would need run-time meshlet
building per chunk on the pool (seconds per chunk at 512 m) and a material
port; the frame is CPU-bound on draw preparation, which meshlets only help
once everything is in them. Not now: the cheaper levers (a far glow, per-chunk culling inside a cell) are filed in todo.md.

## Trees [r34-trees]

Every plant is built by `nd_procgen::trees` (one `Species` family: broadleaf, oak, plane, birch,
fig, banyan, conifer, pine, palm, acacia, yucca, dead, cactus, bush, ball). Callers pick a species
(or a `Role` and the climate picks it: `trees::pick`) and a real size; the shapes live only there.
What a crown is made of and how a plant is drawn near and far: "Trees: leaf cards" and "Trees:
models near, their pictures far", below. The wild trees a built lot keeps are drawn with the lot
(`terrain::forest::draw_kept`), so they go when it does.

[r34-trees fix pass] The open land's forest (`render/ground.rs` `sync_scatter`) keeps off the ways'
corridors, paved ground and every lot that does not hold its wild trees (`World::wild_free_lots`:
built lots, back plots, park plans, beaches, lots with a demolition in their memory, lots outside a
grove). It is placed again only when the ways, land, paved ground or the trees' losses change; when
lots change, only the forest tiles under the lots that changed are filtered and rebuilt.

[r34-trees fix pass 2] Proportions: a lobed crown's depth comes from the species' live crown ratio
(broadleaf ~0.6, oak 0.64, pine 0.36, acacia 0.32 of the height), so a crown starts at 0.35-0.5 x
the height whatever its width; the forest's broadleaf crowns are 0.24-0.42 x the height in radius
(were 0.13-0.2: "lollipops"). The trunk forks at about half the crown base into limbs and a leader.
Built lots: `terrain::forest::kept_spots` picks the kept trees before the lot is laid out
(`Extras::kept_trees`): fences stop either side of them (`Ctx::kept_runs`), no shed, pool, bed,
washing line or planted tree goes on one, `random_inside` keeps 1.5 m off them, and from a keep share
of 0.5 the garden plants no trees of its own; `draw_kept` then draws those the house, yard and drive
left (a crown over a roof is lifted clear of it, BS 3998 crown lifting).

## Houses: the house kit [r36-houses]

Harvey (2026-12-09), with a Cities: Skylines II suburb: "How come we can't get this sort of
fidelity?". Our houses were boxes under prisms. Every pitched-roof house is now built from one
kit of real-scale parts, `nd_procgen::buildings::kit::house` (`kit/house.rs`); the styles choose
kinds, sizes and colours, never their own copies.

| part | function | base mesh | `Mid` (700 m) | `Near` (320 m) |
|---|---|---|---|---|
| roof | `house_roof` (`RoofSpan`, `HouseRoof::{Gable, Hip}`, `RoofLook`; returns the `HostRoof` it drew) | the covering, a sloped soffit under a gable's slabs or a level boxed soffit round a hip, fascia boards, barge boards, gable ends | gutters (each recorded for `footing::dress`'s downpipes), ridge and hip tiles | |
| gutter | `gutter_run`, `gutter_box` | | an open box with a rolled bead | |
| chimney | `house_chimney` | stack, concrete cap | corbelled band, lead flashing at the roof | pots |
| window | `house_window` (`Glazing`, `Muntins::{None, Cross, Sash, Upper}`, `Glazing::boarded`) | pane (lit, dark or boarded up), flat frame | sill, head casing, shutters | reveal, glazing bars, shutter louvres |
| door | `house_door` (`DoorLook`) | casing, leaf, fanlight | pilasters and cornice (surround) | panels or glass, knob, letter plate |
| steps | `house_steps` | a block per 17 cm rise | | |
| porch | `house_porch` (`PorchKind::{Hood, Gabled, Veranda, Portico}`) | deck, posts, beam, its roof, columns, entablature, pediment, steps | gutters, post bases and caps, rails, hood brackets | balusters |
| foundation | `foundation` | the plinth the walls stand on (so the base course leaves them) | | |
| corner boards | `corner_boards` | | two painted boards up every outside corner of clapboard | |
| a whole house | `detached_house` (`HouseLook`) | all of the above on a rectangle: plinth, walls, roof, windows round every storey, the door with its porch or steps and a lantern, a chimney | | |

- **Who uses it.** Garden Suburb houses, bungalows, the close and the manor (`garden.rs`: walls on a
  0.45 m plinth, gabled dormers, a hood, a gabled porch or a bungalow's veranda by a hash, the
  manor's portico); the suburb, McMansion and mansion (`estates.rs`: `detached_house`, each house
  of a suburb its own `HouseLook` from a hash: clapboard, brick or render by tier, shingle colour,
  hip, side or front gable and pitch, sash, craftsman or plain windows, shutters, and a hood,
  gabled porch, veranda or portico); the cattle farm's farmhouse (`rural.rs`); the brick worker
  rows and lofts (`brick::pitched`, `brick::chimney_stack`); the Harbour Pastel terraces, villas and
  sheds (`harbour::gabled`, `harbour::hipped`); the lofted kit roofs' gutters (`kit::roof_trim`).
  Removed copies: harbour's `eave_trim`, the garden look's roof slab, chimney, window, door, porch
  light and hand-drawn gutters and downpipes, estates' lofted roof box, brick's and harbour's own
  roof planes and the kit roofs' gutter box. Old stone keeps its own roofs. [fix 2] One barge board,
  `verge_board`: the house gables', the lofted roofs' (`roof_trim`) and old stone's.
- **Depths.** Boxes on a wall keep their back face a centimetre off it (sills, head casings,
  surrounds), steps and porch decks stop just under the floor they lead to: the coplanar guard
  (`coplanar_tests`, which now prints both triangles) holds.
- **Hedges** (`kit::hedge`): the same rings as before (one every 1.6 m at most, so the same
  triangles), each side of each ring pulled in on its own so the hedge bulges, the colour shaded
  from a dark foot to a sunlit clipped top.
- **Porches fit under the eaves** (fix pass; fix pass 2). `front_porch` is the one place porches
  are sized (hood, gabled porch, veranda across the front, portico). It fits each one under the
  house's roof as drawn: `house_roof` returns a `HostRoof` (its ridge, `underside`: the soffit, the
  fascia and gutter band, the barge boards; `cover_at`: the covering's height, where a chimney's
  flashing goes), so there is no second model of the roof. First the porch's own eaves height and
  pitch, then lower eaves down to the least headroom (posts 2.15 m over the floor, a veranda's
  2.1 m, a hood 2.3 m), then a flatter roof (a veranda down to about 6 degrees, its soffit at the
  wall still over the door's fanlight and the windows' heads). If it still does not fit, the next
  smaller kind is used (portico, then gabled porch, then hood), and if none fits, steps.
  **Real proportions** (fix pass 2): walls are storeys of 2.9 m (kit) or 2.8 m (garden), eaves
  2.8-2.9 m over a one-storey floor; only a one-storey house that wants a veranda or a gabled porch
  stands to `PORCH_WALL` (3.2 m, the top of real bungalows' range; `wall_height`). Windows are
  1.4 m with their heads at 2.15 m, in line with the door's. A door keeps its surround only in the
  open or under a portico at full height (`door_under`). Windows keep clear of the door, its
  lantern and their shutters (`door_keep_out`), and no upper window is drawn behind the porch
  built (`Porch::covers`; the garden manor too). Tests: `porches_fit_under_the_eaves` (every
  kind on one- and two-storey hosts, each roof kind and pitch), `porches_stay_under_the_eaves_in_every_style`
  (every porch the styles build at 1-3 storeys and every tier, checked by `kit::porch_check`
  against the roofs it was fitted to) and `host_roof_is_the_roof_drawn` (no drawn roof point under
  `underside`, and the soffit never more than a fascia's depth over it).
- **Murals on house fronts** (fix pass 2). `social::facade_spot` reads weatherboard and stucco as
  wall; faces within 8 cm of each other are one wall whose plane is the biggest (the wall, not its
  plinth); only the part of a thing in front of the wall blocks paint and a face lying flat (a
  soffit, a plinth's top) blocks nothing by itself; painted round windows, the rectangle is first
  brought in off bands nothing can go on. Before/after (main 52e036a7 -> fix pass 2, murals on a
  wall / free-standing): dc2_d68 10/8 -> 13/5, big82 44/14 -> 44/14, blas62 29/17 -> 33/13
  (`nd_app` test `mural_counts`, ignored, `ND_MURAL_SAVES`). A bungalow whose veranda covers its
  front still has no wall to paint (free-standing), and dc2's corner cafe, whose shop sign covers
  its first floor band, just misses the 30 % paintable rule. Test: `a_kit_house_front_takes_a_mural`.
- **Cost** (fix pass 2, fast builds of main 52e036a7 and the branch, two rounds alternating;
  `runs/r36-houses/perf_fix3.jsonl`): triangles dc2_d68 12.37M -> 12.50M (+1.0 %), big82 10.06M ->
  10.07M (+0.07 %). In the matched first round every case was within +5 % (dc2_d68 Low 1x 35.9 ->
  37.0 ms, Low 16x 37.8 -> 37.5, High 1x 45.4 -> 47.3, High 16x 45.5 -> 46.1; big82 Low 28.6 ->
  30.1, 30.1 -> 30.0, High 40.0 -> 40.3, 39.5 -> 40.3); the second round ran on a quieter machine
  and favoured the branch by 10-30 %, so the noise is larger than the change. Sim: one game day
  on both builds prints the same fingerprints (dc2_d68 700541916eedfa23, big82 e597b84b5adce1b8):
  nd_sim is unchanged and does not depend on nd_procgen.
- **Grit.** A Low-tier suburb boards up about one window in ten (`Glazing::boarded`, by a hash of
  the window's place, so no draw is added).
- **Neighbours' eaves.** A suburb garage stands `EAVE_GAP` (1.2 m) off its house, McMansion and
  mansion wings `EAVE_GAP_WIDE` (1.5 m) off the main block, so no fascia or gutter runs into the
  next wall; the McMansion's garage stands beyond its right wing, or in its place where the lot has
  no room for both.
- **Symmetric fronts.** `HouseLook::centred_door` puts the door (and a portico) in the middle: the
  McMansion, the mansion, and a suburb house with a portico. The estates' houses draw from their
  own stream (`estates::house`, by the lot's seed and the house's spot), so the yard round them
  keeps its draws whatever the house is made of.
- **The cattle farm's farmhouse** stands past the barn and its silos (it used to stand in them on a
  narrow farm) and is left out where less than 7 m is left; no hay bales go on its veranda.
- **Surfaces** (r36-tex's kinds, wired at the merge of round 36 wave 1): suburb, McMansion, mansion,
  brick-row and garden roofs are `Shingles` or `ClayTile` (farmhouse `Metal`), boarded walls `Siding`,
  rendered walls `Stucco`, and all kit trim (fascia, soffit, barge boards, casings, posts, shutters) is
  painted timber, `Trim` (`kit::TRIM_S`).
## Materials: real texture sets [r36-tex]

Every lit `Surface` wears a CC0 photo-scanned texture set (ambientCG and Poly
Haven only, Harvey 2026-12-09; art direction: realistic, with the grit on
top). One place for each step:

- **The pipeline**: `tools/textures/textures.py` (standard library only, run
  `python -I tools/textures/textures.py all`). A pinned list (`SETS`: name,
  source asset, metres a repeat, metal or not, how much of the photo's own
  colour variation to keep) is downloaded into
  `Q:/BUILD_CACHE/Heifung_District/textures_src/<set>/` (only PNG maps; the
  files' hashes are pinned in `tools/textures/sources.lock.json`) and turned
  into `assets/textures/<set>/{albedo,normal,orm}.dds` (BC1 sRGB, BC5, BC1;
  full mips; 1K) plus `assets/textures/CREDITS.md` and the embed table
  `crates/nd_textures/src/sets.rs`. The albedo is divided by its own mean
  (and 60 % by its broad local mean) and stored at a mean of 0.5 linear, so
  the vertex colour still sets the hue and the photo gives grain, bumps and
  roughness. `orm`: R occlusion, G roughness, B metalness (metal sets) or
  height. The files are in Git LFS (`.gitattributes`). Total ~100 MB.
- **Embedded**: the `nd_textures` crate holds the sets with `include_bytes!`
  (the exe stays one file, run from anywhere), reads the DDS files and
  decodes them on a GPU without BC support.
- **Which set**: `nd_procgen::textures::texture_set` (one match over every
  `Surface`; glow and paint have none). New kinds for realism: `Shingles`,
  `ClayTile`, `Siding`, `Stucco`, `Trim` (fascias, barge boards), `RoofFelt`,
  `Pavers`, `Lawn` (every flat lawn: `Surface::laid_flat`), `Soil`, `Mulch`,
  `Gravel`, `Sand`. Garden houses: render is stucco, boards weatherboard,
  tiles clay, slates shingles; estates' roofs shingles.
- **Materials**: `render/materials.rs` (`surface_material`): the set tiled at
  its real size in world metres (the meshes' UVs are metres), 8x
  anisotropic, occlusion from `orm`, `Surface::roughness_scale` for glass and
  metal.
- **Anti-tiling**: `nd_procgen::anti_tiling` per surface (a slow UV warp for
  organic sets, macro light/dark and warm/cool patches for all) drawn by the
  city's copy of Bevy's `pbr_fragment` (`render/pbr_fragment_city.wgsl`,
  registered like `pbr_functions_city.wgsl`), read from a code in the
  material's parallax step count (only read with a depth map).
- **The ground**: terrain and lot ground (Dirt) wear the weathering twin,
  whose shader blends `nd_procgen::GROUND_SETS` (wild grass, earth, gravel,
  rock, sand, lawn) from three texture arrays: green ground grass and lawn
  in patches, brown earth, grey gravel, pale warm sand, rock on slopes over
  ~40 degrees (projected from the side), each set's height deciding the
  edges (`weathering::ground_blend`). Lawns (`Lawn`) blend the same way,
  mostly lawn with rougher grass and worn bare patches. Only the two
  strongest sets are sampled, and only within `weathering::ground_near` of
  the eye (by quality tier: High 240 m, Medium 150 m, Low 70 m); further off
  the ground takes the sets' mean and its lush/dry tone patches. With
  Weathering off the ground still wears its twin for the blend, with the
  grime, damp and weeds off (`WeatherParams::with_grime`).
- **Material reads**: a city surface must never get a `depth_map` (its
  parallax step count carries the anti-tiling code). The test
  `the_city_pbr_fragment_is_bevys_plus_marked_blocks` compares the fork,
  minus its `// [r36-tex]` ... `// [r36-tex] end` blocks, with the locked
  bevy_pbr's file. `nd_textures/build.rs` fails the build when the sets are
  Git LFS pointer files (a checkout without git-lfs).
- **Surfaces in procgen**: flat roofs inside parapets (brick, empire,
  garden blocks) are `RoofFelt`; house drives and patios `Pavers`; gravel
  drives, courts and car parks `Gravel`; garden beds `Soil` (vegetables)
  and `Mulch` (flower and shrub beds); beaches `Sand`; the airport infield
  `Lawn`.
- **The grit on top**: the weathering shader (grime bands, streaks, moss,
  weeds, cracks) and the worn variants (`Geometry::weather`, which now move
  a run-down building onto dirtier photo sets) still layer over the sets;
  glow, windows and neon are unchanged.
## Light and color [r36-light] [r43-light]

Art direction since 2026-12-09: realistic, with the grit on top. Where each part lives:

- **Sun** (`render/daylight.rs` `sun_path`, `sun_elev`): the equinox path at a latitude by climate
  (Temperate 45, Desert 38, Tropical 32, Arctic and Volcanic 64 degrees: the noon sun stands 45, 52, 58
  and 26 degrees high, so buildings throw shadows all day), rising east (+x) at 06:00,
  highest at noon towards +z. `sun_elev` is the one place the renderer asks how high the sun is. The
  sim's hours and solar output (`nd_sim::power::sun_direction`) are unchanged.
- **Sky** (`render/sky.rs` `DaySky`): single scattering (Rayleigh, Mie haze by climate, ozone) over a
  round earth, tabulated (40 elevations x 24 angles from the sun). [r36-light2] The table depends only on
  the sun's height (`SkyTable`, one per 1/150 of its elevation sine, about 0.4 degrees near the horizon):
  `daylight.rs` `SkyTables` keeps every table it has built (a day is about 180 per haze), builds new ones
  on the task pool ahead of the sun and blends the two either side of it, so the sky moves smoothly and
  the 1.8 ms build never lands on the main thread (it was a hitch several times a second at 64x and up).
  It paints the dome, gives the sun's colour and strength through the air, the horizon the fog fades
  into (aerial perspective) and the shade's fill. The twilight (`sky::twilight`) is
  added to it: the light still scattered down from the high air once the sun is low or down, deep blue
  overhead with the afterglow over the sunset, fading out by nautical dusk.
  The night's dome (palette `sky`/`fog`, the light-pollution band) is laid over it. The palette's
  `sky_day`, `fog_day`, `sun`, `sun_low`, `sky_dusk` are no longer read.
- **Cloud and rain** [r36-light2] (`daylight.rs` `overcast_of`, `sun_through_cloud`): the sky greys
  smoothly from a cover of 0.3 to a full deck at 0.92 (the Temperate average of 0.51 is about a third
  grey), and any rain or snow means a deck of at least 0.8. The overcast is a cool grey three times as
  bright overhead as at the horizon, with a brighter, warmer patch where the sun is behind a thin deck
  (`sky.rs` `overcast_over`). The direct sun falls to under a tenth under a full deck (shadows fade
  rather than switch off); the sun's glare dims with it; broken cloud's moving shadows are `clouds.rs`.
  Before, greying began at 0.72 and light rain fell from a clear blue sky in full sun.
- **Snow** [r45-polish] (`climate.rs` `Fallout`, `FLAKE_SRC`): the air falls as squares that face the eye,
  each divided into cells with one flake in each, at a place, of a size and at a drift of its own. So flakes
  never clump (one of them used to be one square of the mesh, and squares came to lie on each other), and
  one too small for a pixel gets fainter instead of flickering (tests `snow_does_not_clump`,
  `a_flake_is_small_and_whole`). Near and far sets hand over between 10 and 16 m.
- **Sun and moon** [r36-light2]: one directional light does both; the sun fades out over its last few
  degrees (elevation sine 0.08 to 0.02) and the moon in below (0.02 to -0.06), so the swap happens at
  nothing; the dome's glare goes from the sun's colour to an afterglow orange as it sets, and the moon's
  halo comes in only once the glare has moved to the moon.
- **Exposure** [r36-light2] (`daylight.rs` `adapt_ev`, applied in `look.rs` `grade`): the camera opens up
  for a dim scene as an eye or a camera does, half the drop in light under 5,000 lux on open ground, at
  most 1.5 stops, fading out as the twilight ends (night keeps its tuned look). A clear day is unchanged;
  sunset and dusk come out about as bright as the old palette dusk (they had gone much darker with
  r36-light), a grey day a little brighter than the light it lost.
- **The street at night** [r45-crew]: between two lamps a street lay a hundred times darker than under
  them, and the people in it were black. For a camera in the street the light off the sky and the haze
  counts `STREET_FILL` (4) times by night (`look.rs` `night_fill`); a view over the city keeps its own, and
  the exposure is the same. Road paint is lit like the road and a little bright of itself
  (`PAINT_BY_NIGHT` 0.015, `daylight.rs`), so that lanes can be told where no lamp reaches.
- **Dry streets are dull** [r45-crew]: the photo of cracked asphalt is far glossier than the one of new
  asphalt, so `Surface::roughness_scale` brings it to the same; rain (`sync_wet_roads`) makes both shine alike.
- **Ambient**: the environment light painted from the dome (`look.rs`, blue from above, the sunlit
  ground from below, `SkyLook::ground`) plus a small warm flat bounce (`DAY_BOUNCE` 110, was 420).
- **Day light and shade** [r43-light]: the sun is stronger (`SUN_TOP` 18,100) and up to a third more so when
  low (`low_sun_gain`); on a clear day `look.rs` `shade_light` gives a shaded wall 0.65 of the sky's light
  (`SHADE_WALL`) and level ground 1.35 (`SHADE_GROUND`: the sunlit walls light it too), 40 % toward gray.
  `grade` gives a clear day 0.6 stop less exposure and its own curve (`soft`): a gamma of 1.25 opens the
  shade; the highlights' own gamma (1.5) and gain (0.86) roll them off, a little saturation after the curve keeps the
  color of paint and signs, so only the sun, its glint and lit signs reach white. The midtones reach down to
  black there with no contrast (contrast above 1 crushes the shade; Bevy's blend of shadows into midtones
  runs through the highlights' numbers and would draw an outline along soft shadows). The curve is gone by
  sunset and under an overcast. The walk and drive cameras open by `STREET_EV` (0.4), a low sun by
  `LOW_SUN_EV` (0.5). A map layer and heat vision keep the old exposure and curve (`legend`).
- **Haze** [r43-light] (`street_look.rs` `fog_falloff`, `far.rs` `FogCurve`, `nd_city_fog`): a smoothstep
  between a start and an end, 900 m + 0.9 x to 7.5 km + 1.1 x the camera's distance from above on a clear
  day (200 m to 3.2 km on foot), pulled in by visibility^1.5; heat vision keeps its own (`HEAT_REACH`).
  `haze_color` is paler than the sky, so near land no longer goes blue.
- **Contact** [r43-light] (`ssao_city.wgsl`): the occlusion radius is 0.018 x the view depth, 1.2 to 9 m,
  the assumed thickness growing with it.
- **Plants** [r43-light] (`nd_plant_color` in `pbr_functions_city.wgsl`): the one place every green is
  calmed, for the `Dirt`, `Lawn`, `Foliage` and `Leaves` surfaces and the blended ground; the louder the
  tint, the more. Tint plants freely; do not mute them one by one.
- **Tone and grade** (`look.rs` `ToneCurve`, `grade`, `sync_grade`): ACES; a ColorGrading by the hour;
  bloom additive over a threshold (3.2 by day, 0.8 at night). Photo mode: more color, more contrast after dark, and
  tilt-shift focus when the View window's Lighting checkbox is on.
- **Shadows** (`look.rs` `Fx`): temporal shadow filtering under TAA (soft, no shimmer), Gaussian
  under MSAA; contact shadows at Medium and High. [r43-light] The cascades follow the camera
  (`daylight.rs` `shadow_bounds`): from above, three, ending at 1.05 x and 2 x its distance and at
  650 m to 7 km, so the first is 0.2 m a texel at 450 m; at street level four, to 16, 55, 190 and
  800 m (three on Low). `nd_sun_shadow` softens the edge by how far off the caster is (`ND_SUN_SPREAD`,
  2 m either side at most).
- **Tiers**: Low: MSAA, 2048 shadows, no SSAO. Medium: TAA, SSAO Medium, 2048 shadows, contact
  shadows. High: TAA, SSAO High, volumetric haze, 4096 shadows, contact shadows. Auto keeps a step
  down only when it buys frame time (big cities are CPU-bound: it used to fall to Low for nothing).

## Ground detail and grit [r36-ground]

**Near ground detail** (`nd_procgen::ground_detail`, `render/ground_detail.rs`). Whatever draws ground
(a building chunk's layer, a park, the vacant lots, the streets in 64 m cells) collects its detail
*sites* when it is built: flat Lawn, green lot ground (green by hue, as the ground shader sorts it),
Mulch beds, Soil plots, Gravel, the soft back edge and gutter strip of pavements that carry the
weathering channel (with their wear), the lawns' outlines, and the tree crowns over the ground. The
sites ride on a holder entity tagged like the drawing, so they go when it is redrawn. Each frame the
holders within the tier's reach (Low 70 m at half density, Medium 110 m at 3/4, High 150 m) are built
on the async pool, nearest first (two starts a frame, four jobs at most), and dropped past 1.3x the
reach or with the eye over 260 m. What grows, at real scale: lawn tufts about two a square metre
(more where worn; a watered lawn thins less with the climate), rosette weeds and daisies, rough grass
and seed heads on verges and lots, long grass along lawn borders and on home and park lawns some
flower borders, flower drifts in beds (geranium, marigold, lavender, rose, salvia, alyssum, petunia,
coreopsis at their real heights and head sizes), leaf litter under crowns (most in parks), kerb weeds
hugging the soft edge and the gutter by the street's wear, pots with flowers, a bird bath or a gnome
by a home's beds, pallets and drums on industrial gravel. Nothing grows under hard ground laid over
the lawn in the same drawing (paths, drives, patios, decks, sand pits: `Sites::covers`, the hard flat
triangles that touch soft ground, checked per plant root). On snowed ground (`is_snow`: pale and
grey, as `climate::snow_cover` leaves it) no flowers or props, a third of the tufts, in the climate's
dry weed colour. The Settings' Nature detail rules it too: Off draws none, Low half as dense. Every
pick is a hash of position (same sites, same mesh). One material: vertex colours, no shadows cast, and a vertex shader (main and prepass)
that sways each plant in the sim's wind by the square of its height and sinks it into the ground over
the last 40% of the reach, so the band fades instead of popping. Its clock is Bevy's `globals.time`
(the prepass has globals at binding 1, declared in `ground_detail.rs`) and the eye the view's; the
material's uniform (wind direction, strength, reach) is rewritten only when it changes. `status.render.ground_detail` has
`holders`, `built`, `triangles`, `building`. Cost: about 0.5-0.95 M small triangles built round the
eye on a suburb at High (0.15-0.3 M at Low). Measured (fix pass, no vsync, GPU timestamps): about
0.4 ms of GPU on big82 at High (paired captures, detail on/off), near nothing on dc2; the frame time
follows the CPU (the render is CPU-bound near 15 ms here). Raw numbers:
`Q:/BUILD_CACHE/Heifung_District/runs/r36-ground/perf_fixpass.txt`.

**Marks over the surface sets** (the city `pbr_fragment`, byte 2 of the tagged surface code,
`materials::surface_marks`): Glass gets a dark anodised frame grid (mullions 1.5 m, transoms 3 m, 6 cm
wide) since the glazing set has none (every Glass, as the procedural Glass texture before r36-tex: on a
house window it reads as a sash frame; a parked car's window can get a line); Paving gets its slab set's joints drawn crisp so they survive the
mips; flat Asphalt, Pavers and Concrete get oil drips (2.6 m cells) and faint tyre streaks (14 m
cells), more on worn kinds; WornAsphalt (chosen by road wear) adds newer-asphalt patches and glossy
tar-sealed cracks. Bits 4-7 hold the wetness, which `street_look::sync_wet_roads` writes as the rain
soaks in: standing water in the hollows of a noise height (about a fifth of flat ground at full wet),
dark, mirror-smooth, with the normal map stilled. The street crack mesh (`nights.rs`) adds oil down
each lane over the last 4-10 m before a junction, by road wear. Dirt and moss at wall bases are
r12-grime's rising damp and moss. Line patterns fade to their mean where finer than a pixel. Junction
oil goes only on the lanes that wait there (forward lanes at end b, backward at end a).

**Street brightness.** `sync_wet_roads` writes the street sets' base colour (Asphalt, WornAsphalt,
Paving, WornPaving, Tactile, Pavers) every time the wetness changes, and on the first frame. Before
r36-ground it wrote 1.0 dry, so streets sat at 1.0 while every other set has `ALBEDO_GAIN` (1.45), and
r36-tex and r36-light were judged with them so. Since r36-ground they are at 1.45 dry too (wet: darker
from there), on purpose: dry streets read about 16% brighter on screen (a road crop's mean luma 58 to
68), weathered grey asphalt (albedo ~0.12-0.15) rather than near-black fresh tar, closer to the
Cities: Skylines II reference, and the oil, patches and seals only read on the lighter grey.

**Lawns from far off.** A mown lawn (`ground_blend`, kind lawn) has stripes: 0.9 m bands one way or the
other in each ~28 m plot (warped edges), +-7.5%, fading where a band is finer than a couple of pixels:
they still read from 60-140 m up, where the near detail is gone. A lawn counts as green in the ground
blend unless its colour reads as snow or has gone brown (hue under ~35 degrees).

**Decided:** kept wild trees (`terrain/forest.rs` `ground_ok`) do not stand on Gravel or Sand (gravel
drives, pitches, yards, beaches): on purpose, as a tree in a drive or on a beach is wrong. Flowers are
modelled geometry (no CC0 flower set added: the texture budget is left to the leaf atlases).
  [r36-light2] The back-off after a step down that bought nothing (90 s, doubling to 12 min) is
  forgotten on a city load, a very different view (400 m away or twice the distance) or a step that
  paid.
- **Cost** [r36-light2 re-measure, 2026-12-12]: DC2 day 68 and the big city, High/Medium/Low/Auto at 1x
  and 16x, 3 runs each, builds alternated (before round 36, before r36-light, main 52e036a7, this lane):
  all within the run-to-run spread (median differences -12% to +14%, a few +20-40% outliers when another
  lane's game held the GPU at 99%). `frame_stats` per system: no lighting system (`update_daylight`,
  `sync_grade`, `throttle`) shows among the costly ones; the frame is `sync_citizens` + `cit_figures`
  (~12-20 ms on DC2; since [r44-tick] 1-2 ms paused, 2-3 running, and 9-14 in a frame that takes in a tick). Contact shadows, the sky and bloom stay where they are; Low keeps its 2048 shadow
  map (Low measured no slower than before round 36's 1024). Raw numbers:
  Q:/BUILD_CACHE/Heifung_District/shots/r36-light2/perf2.json and prof.json.

## Trees: leaf cards [r36-trees]

Art direction since 2026-12-09: realistic, with the grit on top. What a crown is made of; how a
plant is drawn near and far is the next section.

- **Textures**: `assets/textures/foliage` is a leaf-cluster atlas (4 x 2 cells, `trees::LeafCell`:
  broadleaf, oak, plane, birch, tropical, conifer, palm frond, shrub) composited by
  `tools/textures/atlas.py` from seven CC0 ambientCG Leaf Sets (pinned in the lock file); its albedo
  is BC3 (color + alpha coverage, mips that keep an alpha test's coverage), divided by each cell's
  mean so the vertex color sets the species' hue. Its empty texels carry their leaves' color, normal,
  occlusion and roughness (`push_pull`, before the mips), so no small mip shows a gray fringe.
  `assets/textures/bark` is ambientCG Bark002.
- **Surfaces**: `Surface::Leaves` (cards; atlas UVs; color alpha = how far the wind moves the vertex,
  `trees::sway`; `aux` = the plant's place) and `Surface::Bark` (trunks and limbs). `Surface::Foliage`
  is what stays solid: cacti, the soil of a pot. The crowns' cores are drawn in the leaves' mesh, on the
  dense middle of their cell (`LeafCell::dense`, one atlas to the left: `LeafCell::in_core`), so they
  sway, tint and turn autumnal with their leaves and read as leaves. An instanced plant is tinted
  whole; a leaf that keeps the color it is drawn in (a dead frond under a palm's or a yucca's crown)
  has its UV one atlas to the right (`trees::in_their_own_color`, `LeafCell::own_color`), near and on the
  pictures alike (test `a_colored_leaf_keeps_its_color`).
- **Crowns** (`trees::crown_cards`): cards spread evenly over each lobe's shell, normals bent out of
  the crown, darker low and deep inside. Each spray lies across the lobe's surface with its leaves
  facing out, tipped out from it (the outer ones more, so the outline stays ragged) and a little up.
  A core in each main lobe (`lobe_core`, 0.6-0.66 of the lobe, pushed in and out by a hash, squashed
  above the ground) so the gaps read as the crown's depth. The shell cards and the core are the
  model's large part; the small outer cards and side lobes its small one, which casts a shadow near
  the camera only (`far_lod::leaf_shadow_reach`: 150 m at High, 90 at Medium, none at Low) and none in
  a wood.
  Palms and yuccas: frond cards; bushes, hedges and planters: shrub cards over a dark body
  (`trees::hedge`, `trees::shrub`, `Species::Bush` for every scrub bush). A hedge's body is a closed
  box from the ground up, a few centimeters inside the hedge whatever its length.
- **Alpha cut** (`foliage::leaf_cut`): 0.5 where a leaf is drawn as large as its texels, easing to
  0.22 (`leaf_outline::LOWEST_CUT`) as the cards shrink into the atlas's small mips, in the main pass
  and the prepass alike: a spray is a third leaves, and past that the blurred mip fills out into the
  solid clump a crown is from some way off. The level of detail behind the cut is the geometric mean
  of the two screen derivatives, not the larger (a card seen near edge on is thin one way only).
- **The atlas is sampled unscaled** (`foliage::tune`): the leaves' material is made like every texture
  set's (`materials::surface_material`), whose `uv_transform` scales by the set's tile and aspect; on
  the 2:1 atlas every card drew two cells squashed into one. The leaves' transform is the identity
  (test `foliage::tests::leaves_sample_the_atlas_unscaled`).
- **Merged plants** (a pot in a yard, a garden between houses, whatever draws a plant's mesh in
  place): the foliage shader measures their fade from each vertex and dithers it with noise that moves
  every frame (`range_drop`), so TAA resolves the fade; in a sun's shadow cascade (an orthographic
  view, `dither_frame`) and on Low, which has no TAA, it stands still. The other materials measure it from the mesh's origin,
  as Bevy does, so since r45 every detail layer stands about its own middle (`mesh_util::detail_pieces`,
  below). The weathered surfaces and those with the chase camera's cut do not dither a fade, in no pass
  ([r45-people]: their prepass did, so a chunk's detail was missing from it and took the light of
  whatever lay behind it, a bench that of the person sitting on it).
- **A leaf mesh's second UV set** is its plants' place, not grime: it gets no weathering twin
  (`weathering::wants_twin`), and whoever moves such a mesh moves the place with it, or the plant
  takes its wind, autumn and distance from the wrong spot. No chunk of the city holds one, its plants
  are instances (`chunk_jobs_tests` `the_two_layers_draw_what_the_merged_chunk_drew`).
- **Bevy upgrades**: the prepass's alpha test (`leaf_alpha_discard`) copies Bevy 0.19.1's
  `prepass_alpha_discard` with the bindless layout; the test
  `leaf_alpha_discard_compiles_with_and_without_bindless` compiles both paths with naga against Bevy
  0.19.1's declarations and fails when bevy_pbr's version in Cargo.lock changes, so whoever upgrades
  re-checks the copy.
- **Material** (`render/foliage.rs`): an extended `StandardMaterial` put on every leaf and bark mesh
  the frame it appears (`adopt`, before `swap::swap_materials`), so spawners keep handing out
  `Materials::surface`. Heat vision, the data layers and the ghost views swap it for stand-ins like
  any other material (`swap::swap_ext`, shared with the car paint). Both faces of a leaf have one
  normal. Fragment: a fragment behind what the depth prepass drew is dropped before any
  texture or light (a shader that may discard gets no early depth test, and a crown is many layers of
  cards); the sun let through a leaf's back face (`leaf_glow`: 0.42 of its diffuse light, with one
  shadow look-up), so sunlit crowns glow from behind (Bevy's diffuse transmission cost twice as much).
  At night the leaves lose their sheen (`night_look`, `LEAF_LOOK`: roughness 0.86 -> 0.94,
  reflectance 0.2 -> 0.04; the sky's faint reflection showed as gray speckles on the dark crowns). Vertex shader (main
  and prepass, previous position for TAA motion): the plant bends with the sim's wind
  (`haze::wind_dir`, `Weather::wind_ms`) in traveling gusts, leaves flutter. Autumn color on the
  deciduous cells (`foliage::autumn`): the game has no calendar, so autumn is a cool stretch of days
  (the weather's slow `temp_anomaly`, 1 to 4.5 °C under the climate's mean, where those days' mean
  is under 14 °C), never the hour's chill, and only where the climate has seasons
  (`foliage::seasonal`: a site's monthly spread, else the temperate climate). One rule turns the leaf
  near and far (`common_wgsl`: `autumn_of`, `in_autumn`): the tone takes the place of the color the
  leaves are drawn in, never of the texture's, so the leaves keep their differences. What kind of
  leaf a vertex belongs to is read from the atlas cell its UV lies in, so every corner goes through
  `LeafCell::uv`, half a texel inside its cell: on the edge it counted as the evergreen cell under it
  and the lower half of each oak and maple spray stayed green (test
  `a_leafs_corners_are_in_its_cell`).
- **Burning**: `terrain::forest::burn_spot` is the one rule (placement and `lose_placed`).
- **What the cards cost** (round 36, against the solid crowns before them, DC2 day 68): the GPU's frame
  in 4K +6 to +10 % on wooded views, the frame at 1080p within a few percent (held by the CPU), a
  chunk with trees 1.5 to 3 times as long to build. Round 46 took the trees out of the chunks: numbers
  below.

## Trees: models near, their pictures far [r46-trees]

What a far tree has to look like is the near tree drawn at that distance. Every comparison of this
round is against such a picture (a test build that draws each plant whole however far off it is).

- **A plant is an instance** (`nd_procgen::tree_models`). Whoever plants one calls `nd_procgen::trees`
  as ever. In a drawing for the live city (`Geometry::live_trees`) the call keeps an `Instance`
  (model, place, turn, size, tint) in `Geometry::trees` and makes no triangle; in any other (a
  thumbnail, a preview, the building viewer) the plant's mesh is built in place. A model
  (`ModelKey`: species, class, variant, burnt or not) is drawn once, at its class's size and
  shape; a plant takes the nearest class of its species and is stretched to its own measures.
  The classes (`classes`) follow the plants the saved cities have: 25 to 85 models in a city.
- **A grove** (`render/plants.rs`) is the plants of one thing drawn: a forest tile, a layer of a
  building chunk, a square of streets, a park, the vacant lots of a chunk. It hangs on whatever drew
  it, so a plant that burns, falls or is built over is gone near and far with that one drawing.
  A drawing made again with the same plants keeps its grove (`replant`). Its far plants are one
  mesh, a card each; its near ones are put up as instances, by squares of 64 m, while the camera
  is near (`come_and_go`).
- **The picture book** (`render/tree_book.rs`, `nd_procgen::tree_pictures`): of each model 12 x 12
  pictures, from directions spread over the upper half of a sphere (an octahedral map). They are
  taken of the near tree's own triangles, in software, on the worker threads, two samples a texel
  each way, so the two cannot drift apart and a test can hold one against the other. They hold no
  light: color, share of plant, normal, share of leaf, depth. Three texture arrays (BC3 color;
  BC5 normal and BC5 leaf and depth at half the size), five levels, 4.7 MB a page of 1536 texels;
  dc2_d68 takes 25 pages, 132 MB, the other saved cities 7 to 23, 32 pages (150 MB) are
  the most. A picture has 0.75 texels for a pixel the plant is high where it takes
  over.
  Neighboring texels are set apart a little (`CRISP`: a card blends three pictures and their
  texels, and a crown looked out of focus) and the hollows between sprays are darkened
  (`HOLLOW`: a near crown shades them itself, a card cannot). Tests:
  `pictures_show_the_plant_from_any_side`, `a_far_crown_is_in_focus`, `a_card_holds_all_of_its_plant`.
- **The card** (`render/far_trees.rs`): six corners, cut to the plant's outline over all its
  pictures, turned to the viewer in the vertex shader. The fragment shader blends the three
  nearest pictures, each moved by its own depth (two steps; without it half as much again of the
  outline is wrong), and writes the depth of the point of the crown it shows, in the prepass and in
  the shadow maps: a far tree takes sun, shadows, lamps, haze and fog as a solid thing. Its edge
  (`hole`) is cut by a noise that moves each frame on High and Medium, where the blending of frames
  makes it soft, and at half where nothing blends them: in a shadow map, and on Low (see "Low"
  below). A shadow map takes no more than an outline and a depth, so there
  the card reads the nearest picture alone, moved once: a quarter of the reading for the same
  shadow. The sun's shadow is looked up a little way out of the crown (`SHADE_FREE`), or a crown
  would lie in its own card's shadow. A card less than 0.4 pixels high is not drawn.
- **The hand-over** (`far_trees::reach`): one fade for a whole plant, by its height: 110 m for a
  bush, 12 x its height, 250 m at most, farther on a screen of more lines (by the root of them)
  and through a long lens. The near parts are dropped where the card is drawn, by the same
  noise, over a tenth of the distance to either side.
- **Low blends no frames**: it multisamples each one instead (`MULTISAMPLED` in a shader). A noise
  that moves each frame is made for the blending; without it, it is flicker, on a paused city with
  the camera at rest. So on Low the plants' noise stands still (`foliage::common_wgsl` `dither_at`), a
  card's edge is cut at half, and its pictures are read at their natural level, not half a level
  sharper. Bevy tells a main pass that its picture is multisampled, but not a prepass, which Low has in
  heat vision (`foliage::say_multisampled` does). Auto goes down to Low in ordinary views: look at
  anything that moves by the frame there too. Test: `far_trees_stand_still_where_no_frames_are_blended`.
  Measured on dc2_d68, paused, at 1080p, the share of land pixels that jump by more than 12 of 255
  from one picture to the next: over the park 0.92 % before the pictures, 3.49 with the noise moving,
  0.08 now; over a wood 2.01, 3.46 and 0.36; over city blocks 0.23, 3.19 and 0.12.
- **Shaders under the loading card** (`plants::keep_samples`): a shader is built when something that
  wears it comes into view, and the loading card waits for those in view (`load_card`). The near
  plants come out only when the camera goes down among them, so a part of every kind and one card
  are kept in every view, far too deep down to be seen. Without them the first trees of a new
  version stood as flat blue shapes for some seconds. `frame_stats.pipelines` counts the shaders
  asked for: more of them after the card has lifted is that fault again.
- **Shaders for a picture** [r45-polish]: when the effects of the camera on the screen change, the
  frame waits for its shaders (`render/pipeline_hold.rs`). A camera that fills an image has shaders
  of its own and does not stop the game: whoever takes the picture (of a save, the menu, the viewer)
  waits until `load_card::pipelines_waiting()` is 0. The first autosave with new shaders stopped a
  busy machine for 5.7 s before.
- **Leaf cards cut to their outline** (`nd_procgen::leaf_outline`): a card is the smallest polygon of
  six corners around all its cell of the atlas can show at the lowest cut in use (0.22), in any
  level in use (the leaves' sampler stops at the sixth). The table comes from the atlas by one rule;
  the test fails for a rebuilt atlas and prints the new one. A third less to draw.
- **A spruce** (`trees::conifer`) is whorls of drooping boughs from the ground to the tip, 0.3 to
  1.25 m apart by its size (`whorl_gap`), light at the tips and dark inside. What closes the gaps
  is the needles' own texture (`LeafCell::dense`), not the bare cone that stood between tiers three
  meters apart. Tests: `a_spruce_is_needles_from_its_lowest_bough_to_its_tip`,
  `a_crowns_middle_wears_leaves_as_big_as_its_cards`.
- **Views**: leaves, bark, bodies and cards change to stand-ins together (heat vision, data layers,
  the ghost view of the Zone tool), and Nature detail "Off" hides the open land's groves.
  The chase camera takes a plant in its line of sight away whole (`plant_cut` in
  `foliage::common_wgsl`): the cut of buildings (`cut_away`) took its crown and left the bare trunk
  standing in the view.
  The picture of a save is taken from 1,200 m straight above by a camera of its own, which has the
  sky's light as the city's camera has it (`thumbs::save_shots`); without it all that lay in shade was
  black, woods first.
  `status.render.plants` tells groves, plants, those out near the camera, meshes and triangles
  drawn, models, pages and megabytes of the book.
- **Numbers**: main b8bb65f7 -> this branch, 2026-12-24, High, noon, RTX A4500, up to five other lanes at
  work, so always in turns (A B B A; the tools are in `runs/r46-trees/tools`: `run2.py`, `busy.py`,
  `passes.py`, `what2.py`, `energy.py`, `woods2.py`).
  - **The city running**, 1080p, held by the CPU; the middle frame over the park from 450 m, the wide
    view, a street. dc2_d68 at 1x 37.8 -> 32.9, 38.9 -> 36.1, 37.6 -> 33.6 ms, at 16x 42.2 -> 33.6,
    44.3 -> 35.9, 51.0 -> 39.1; big82 at 1x 30.0 -> 28.9, 28.4 -> 24.3, 29.3 -> 27.8, at 16x 36.6 -> 33.1,
    40.3 -> 31.5, 32.0 -> 32.8. The slow frames (p95) at 16x: 69 -> 61, 92 -> 74, 113 -> 72 and 62 -> 51,
    59 -> 48, 46 -> 50. **Read these as "no slower"**, not as gains, above all at 16x: they are a few
    turns on a busy machine. Eight later turns had the street of dc2_d68 at 16x at 43.0 -> 42.7 and
    39.5 -> 42.0 ms, its chunks at 11.7 -> 11.4 and 12.1 -> 13.2. What did repeat: the shorter loading of
    dc2_d68 and the smaller meshes below, and the graphics card's time (street at 1x 8.7 -> 8.2 ms).
  - **A chunk at 16x** (`chunks.gen_ms` / `rebuilt`), the same views and turns: 11.0 -> 9.9, 14.4 -> 12.1,
    14.0 -> 11.4 and 10.3 -> 9.4, 11.0 -> 9.5, 8.8 -> 8.7 ms.
  - **At 4K**, paused, where the card holds the frame, big82: park from 150 m 32.7 -> 31.8, from 450 m
    35.7 -> 35.1, wide 30.6 -> 30.9, street 26.1 -> 25.6, avenue from 90 m 31.1 -> 30.0 ms. The card is
    99 to 100 % busy in both, at one clock (its power limit), and does the same electric work for a
    frame (avenue 6.14 -> 6.00 J; a street at 1080p 4.47 -> 4.42 J).
  - **The card's timed passes** (no shadow maps, no haze), dc2_d68: at 1080p park from 150 m 6.8 -> 6.2,
    from 450 m 8.0 -> 7.0, wide 10.2 -> 9.6, street 6.8 -> 6.4, in a wood 7.0 -> 6.9, over it from 300 m
    7.4 -> 7.0 ms; at 4K 18.9 -> 18.4, 20.8 -> 19.5, 25.0 -> 22.7, 14.7 -> 14.4, 17.0 -> 16.6, 20.0 -> 20.8 (there a
    tree stands whole out to 350 m, where its small cards ended at 150).
  - **On Low**, paused, 1080p, dc2_d68, four turns: frames 29.4 -> 28.0 ms over the park from 450 m,
    30.0 -> 29.0 on a street, 17.4 -> 18.0 over a wood from 300 m (the CPU holds them); the card's timed
    passes 9.0 -> 7.7, 7.1 -> 6.7, 6.6 -> 5.6 ms.
  - **Leaf cards cut to their outline**, inside one run: the two leaf passes of a wood at 4K 15.4 -> 13.5 ms
    (-12 %), of a street 9.3 -> 9.1, of the park the same within 2 %; at 1080p nothing that can be
    measured.
  - **Loading**: the load call 25.6 -> 24.0 s (big82 21.7 -> 20.4), the first drawing of the city
    15.4 -> 13.6 s (12.9 -> 11.3). Models that come up in the middle of a game cost the main thread
    0.02 ms a frame (`sync_book`), groves and near plants 0.3 ms, 2.6 at the most.
  - **Memory**: meshes 3,460 -> 2,847 MB (big82 2,524 -> 2,204), working set 3,176 -> 3,052
    (2,559 -> 2,511), private bytes 9.1 -> 9.4 GB (7.7 -> 8.3), on the graphics card 6.2 to 7.0 -> 5.9 to
    6.1 GB a game.
  - **What the woods cost** (Nature detail Full against Off, timed passes, 1080p, dc2_d68): 1.2 ms from
    60 m in a wood, 2.4 ms from 300 m over it, in frames of 24 to 26 ms. There is room for fuller ones.

## Double track [r41-rail]

- **Main line** (`street/rail_path.rs` `railway`): a rail piece with a track each way (its lanes are
  its tracks, `Segment::tracks`) is drawn by `parts::railway_double_track`: one ballast bed the
  carriageway's width (6.8 m) and two tracks 4.0 m apart center to center (`roads::TRACK_SPACING`),
  each on its own 3.2 m ballast top with sleepers and rails (`parts::railway_rails`, the same
  sleepers and rails as `railway_track`, without the bed). Single track is drawn as before.
- **Switches**: a single-track branch leaving a double line starts at the near track and eases onto
  its own line over 40 m (`rail::onto_near_track`, the trains' `TRACK_BLEND`); the crossover from the
  far track is drawn on the line's bed at every such switch (`street/draw.rs` `draw_node` ->
  `switch_crossover`, from `rail::double_switch`, where the trains cross).
- **Level crossings**: the crossing panel spans both tracks and both tracks' rails are laid flush
  over the road and the pavements (`level_crossing`, `path_rail_crossing`, `track_offsets`).
- **Stations** (`buildings/rail.rs` `far_platform`): on a double line with room across it
  (`RailLink::far_platform`), a second 2.6 m platform along the far track with lamps, benches and a
  glass shelter, and a covered footbridge over both tracks (stair towers at each end, deck at
  5.8 m). The near platform moves out by the track offset. Freight yards on a double line put the
  far crane runway between the two tracks.

## Homes: the lived-in layer [r41-homes]

One module, `buildings/kit/dress.rs`, holds the weather and the services every
home kind draws; the kinds call it instead of drawing their own. Every piece is
placed by a hash of the lot seed and its spot (`spot01`), so no random draws
were added and the same seed draws the same home.

| Helper | What it draws | Band |
|---|---|---|
| `dirt_band` | splash dirt up the foot of a wall (fades up, darker with `wear`) | Mid |
| `coping_streaks` | rain streaks under a coping, cornice or slab edge | Near |
| `sill_streak` | a streak under one window sill | Near |
| `wall_services` | meter cabinet and glass, conduit, gas meter with a yellow riser, tap | Near |
|  | AC condenser on a pad (lot-checked), its grille and line set | Mid / Near |
| `entry_dress` | intercom, house number, letter boxes; a bin store of wheelie bins | Near / Mid |
| `soil_vent` | a soil-stack vent through a roof slope | Near |
| `roof_solar` | solar panels on a planar slope (Mid), module joints (Near) | Mid / Near |
| `block_weather` | flats: dirt band, streaks off the top and every sill, wall dishes | Mid / Near |

Decal depths: `DIRT_D` 0.0183 and `STREAK_D` 0.0217 sit between `depth::GRIME`
(0.02) and `depth::FRAME` (0.03) so they never clash with grime or frames.

New library props (`props.rs`): `wheelie_bin(g, w, yaw, color, wear)` and
`mailbox(g, w, yaw, color)`, both `Lod::Near`.

Kinds using it: the house kit (`detached_house`: suburbs, McMansion, mansion,
farmhouse, brick and harbor houses), the garden suburb houses, villas, walk-ups,
the courtyard block, the brutalist block of flats (only as homes: civic and
commercial callers are unchanged), the balcony slab (also rails, posts, pots
and storage boxes on every balcony, Near), the trailer park, huts and shacks
(their own `*_dress`), and the capsule domes (`drum_grit`: dirt band Mid,
meter Near, condenser Mid).

Triangles per kind and band: the ignored test `home_triangles` in
`house_kit_tests.rs` (`cargo test -p nd_procgen --lib home_triangles -- --ignored --nocapture`).

### Second pass [r41-homes]

More helpers in `kit/dress.rs`: `gradient3` (a fading quad from any top
point, along any wall), `taper_streak` (a streak narrowing to 3 cm at its
foot: rust off a container door, rain off a porthole) and `streak_colors`
(dark and wall tones for a streak at a strength). `block_weather` now keeps
its wall dishes clear of every window (both sides of a face are tried).
`kit/domes.rs` exposes `porthole_angles` so other code can find the porthole
columns a drum skips.

| Kind | What it draws | Band |
|---|---|---|
| capsule homes (`capsule.rs`) | gutter ring and downpipes on ground drums, streaks under portholes and rims | Mid / Near |
|  | door lamp (glows at night), number plate, mat, bins; mailbox at the street | Mid / Near |
|  | garage portal with roller door, light and oil stain (dome house) | Mid / Near |
|  | lift frames, tube ribs, deck rails (top rail Mid, glass and posts Near), downlights under rims | Mid / Near |
|  | crown walk round tall pills, porthole AC units, lobby bins and bikes, deck planters | Mid / Near |
| Crystal (`residential.rs`) | floor slab bands (Mid) and mullions (Near) on every shard; podium weather, coping, chillers | Mid / Near |
| GardenTower | terrace mullions, rails, troughs, glass fins, soffit lights, condensers, tables; roof pool on the roof | Mid / Near |
| Stacks (`stacks.rs`) | rust streaks and feet, dirt bands, door bulbs, meters, pallet steps, gas bottles, roof tanks or solar | Mid / Near |
| FusedBlock (`walled.rs`) | dirt, streaks and patches on outer walls; roof huts with tin roofs, lit doors, tires | Mid / Near |
| MegaBlock (`megablock.rs`) | streaks under tower sections; a podium park walk, benches (`props::bench_on`) and lamps | Mid / Near |
| Campground (`camping.rs`) | hut door, frame, step, firewood, notice board; sign roof and letters; washroom doors, tap, sink, vent, downpipe; gate bins | Mid / Near |
| cattle farm (`rural.rs`) | farmhouse mailbox at the road, propane tank, woodpile lean-to | Mid / Near |

New library prop: `props::bench_on(g, w, y, yaw, wood, metal, broken)`, a
bench standing on a deck `y` up (Near). The balcony slab's posts are drawn
as four sides only (`post_sides`), 8 triangles instead of 12.

### Third pass: depth and materials that read from a few blocks [r41-homes]

Harvey on the first pass's sheets: up close the change was real, but from a
few blocks the homes looked as before, because their windows were flat
squares and their walls one flat color. `buildings/kit/facade.rs` holds what
the homes now share for that, all placed by hashes (`spot01`):

| Helper | What it draws | Band |
|---|---|---|
| `set_in_window` | a reveal 17 cm deep (`SET_IN`) in the wall's color, the frame at the glass, glazing bars, the head's shadow on the glass, a soldier (brick) or stone lintel (its face only, a decal at `LINTEL_D` 0.0137: it is flush with the wall), a stone sill (`sill_ledge`: front, top and underside, 6 triangles); a share of frames are later white or bronze replacements with one pane (`replaced_frame`) | Mid |
| `home_windows` | `parts::windows`' layout and draws with `set_in_window` instead of `set_in`'s thin near reveal (walk-ups, courtyard blocks, the balcony slab's ground floor, villas) | base + Mid |
| `glass_dress` | the frame, bars and head shadow alone (house windows, balcony doors, trailer windows) | caller's (Mid) |
| `band_dress` | strip windows' mullions, sill rail and head shadow (brutalist flats, megablock offices) | Mid |
| `flat_depth` | `hk::flat_windows`' crammed windows: the returns (`returns`: two jambs and the sill's, 6 triangles where a full surround is 16) and the head shadow (FusedBlock street and side faces, not the alleys; MegaBlock towers) | Mid |
| `wall_grain` | `Brick`: rebuilt and repointed patches (Mid), salt bloom (Near); `Render`: sun-faded upper wall, darker plinth, patch repairs (Mid), cracks off window corners (Near); `Panels`: each precast panel a shade apart and the joints (Mid) | Mid / Near |
| `felt_roof` | felt on a flat roof inside its parapet (the roofs were the wall's brick) | base |
| `cornice_brackets` | corbels under a walk-up's cornice, on the piers only (none over a window head), 8 triangles each | Mid |

House windows (`kit/house.rs house_window`, every house kind) now draw their
reveal (12 cm, `HOUSE_SET_IN`), frame, bars and head shadow in `Lod::Mid`
(they were `Lod::Near`); the shutters' louvres stay near. Houses of brick or
render get `wall_grain` (`house_grain`). Capsule drums and pill towers get a
panel seam rib at every storey (`capsule.rs shell_seam`, Mid). Container
homes (Stacks) get a welded frame and drip hood over the cut window and
stronger rust runs (Mid). Decal depths: `PATCH_D` 0.0071, `JOINT_D` 0.0093
and `CRACK_D` 0.0112 sit under the dirt and streaks; the frame (`PANE` +
0.0043), bars (+0.0061) and head shadow (+0.0027) sit just over the pane.

New shared helpers: `parts::pool_at` (a pool on a roof or deck, `pool` calls
it at 0) and `kit::table_along` (a table with its chairs along a direction).

Patches at one decal depth must not overlap (two colors in one plane
z-fight, and `coplanar_tests` fails): `kit::slot` gives patch `k` of `n` its
own stretch of the face (wall grain, FusedBlock mends). Render cracks stop
inside the wall's height (one off a ground-floor sill ran into the ground).

Cost: a set-in home window is about 40 triangles in `Lod::Mid`, a flat's
returns 8. The detail layers' allowance in `geometry_stays_near_its_lot` went
from two and a half budgets to three (Courtyard on a 9-storey lot was the
worst); see `runs/r41-homes/tris_after3.txt` for each kind.

### Fourth pass: what the third pass's review left [r41-homes]

- `glass_dress`: a sash keeps its meeting rail and middle bar in `Lod::Mid`
  and gets its own bars back in `Lod::Near` (a bar across each sash and, on a
  window 1 m wide or more, two more uprights); an upper light's other two
  uprights are `Lod::Near` too. Nothing the old near band drew is lost.
- `wall_grain` has two more grains: `Boards` (painted boards or siding: the
  sun-faded upper wall, the eaves' shadow, a ground storey or a bay
  repainted, the worn foot in `Lod::Mid`; a shadow line under every third
  course and peeling paint in `Lod::Near`) and `Stone` (blocks a shade apart
  and damp up the foot in `Lod::Mid`, the bed joints in `Lod::Near`).
  `house_grain` uses them for siding, wood and stone houses (they had none).
  `Render` gets the eaves' shadow and a repainted storey or bay too, and its
  patches stop at the windows. `clear_of_windows` cuts a wall rectangle
  round the openings: `Panels` uses it so panel tones and joints never lie
  over the set-back glass.
- `felt_roof` draws `felt_dress` in `Lod::Mid`: roll seams along the long
  side about every meter, patched strips in fresh or silvered felt, ponding
  stains and a drain or two in a dark stain (Tenement, Courtyard, and now
  the FusedBlock's roofs).
- Capsule shells: `ball_panels` (staggered joints between a ball's or a
  dome's porthole rows, seam rings between the rows, meridians over a
  crown) and `cone_joints` (wedge panels on a saucer's sloping top and
  underside), both `Lod::Mid`; `porthole_angles_ball` is the one porthole
  layout they share with `porthole_row_ball`. SaucerHouse gets a hatch and
  stair (`hatch_stair`), SaucerStack glazed doors round its core onto each
  deck (`core_doors`), StiltTower four raking legs braced to the stilt
  (`stilt_legs`, base mesh: they are the silhouette) and seams up its stilt.
- Huts: limewash with a painted dado, mud daub or dry stone walls; thatch in
  courses; door and windows in thick surrounds with shutters (`Lod::Mid`).
  Campground: the hut side, washroom setback, timber stain, roof metal and
  shape (`camp_roof`: gable or lean-to, its ribs and fascia `Lod::Mid`) and
  the sign's board vary by a hash of the lot.
- Suburb: each house its own width, depth, setback and storeys (by a hash of
  the house), a carport by some small houses, a family-room addition under a
  lean-to (`lean_to_roof`, the kit's porch roof made shared) behind some
  two-storey ones.
- Viewer: `eye_height`, `distance` and `focus` (docs/REMOTE.md) give a
  pedestrian camera across the street and a close framing of a corner of a
  big lot.

The detail layers' allowance in `geometry_stays_near_its_lot` is three and a
half budgets (FusedBlock on a commercial lot and Courtyard on a park lot
went over three with the felt roofs); see `runs/r41-homes/tris_after4.txt`.

### Fifth pass: what the fourth pass's review left [r41-homes]

- `wall_grain` keeps off the glass everywhere: `flat_grid` gives the
  openings `hk::flat_windows` and `flat_depth` lay out, so the FusedBlock's
  mends and grain (above its shop storey on the front) and the MegaBlock
  towers' render and panels stop at the windows; the Brutalist panels stop
  at the strip windows; GardenManor passes its front's own layout (bays and
  door as openings) and `row_grid` (`window_rows`' layout) on its other
  walls. Render patches keep off a repainted band (decided first); the
  layers sit 0.7 mm apart or more (0.6 mm clashed on a turned lot far from
  the origin, where a narrow piece's normal is a little off).
- Houses read apart from a few blocks: `house_coat` gives each painted house
  (siding, boards, render) its own shade and a warm or cool cast, and half of
  them a colored trim (cream, charcoal, forest, oxblood, navy, stone) on its
  corner boards, frieze, window casings and door (Suburb and the garden
  homes); `frieze_board` (`Lod::Mid`) under a sided house's eaves; the
  `Boards` grain's shadow line under every third course moved to `Lod::Mid`
  (darker, 3.8 cm) and its repainted band is stronger (a brighter coat, or a
  greener or warmer near match). Garden homes can be fieldstone
  (`Grain::Stone`).
- `felt_roof`: near black when new, sun-grayed when old (colors are linear:
  the old 0.34 read as a light gray), ponds with a silt ring and a drain
  dome bigger and darker, darker seams, three stains out on the roof, and a
  dirt strip along the parapet's foot with moss in some corners (all
  `Lod::Mid`).
- SaucerStack `core_doors`: lit panes in the base mesh, dark glass and frames
  `Lod::Mid`. Campground: the hut side by the seed's own hash. Family rooms:
  the side window by the house's hash.
- Viewer: a street camera (`eye_height`) stands at least 10 m, or 1.2 times
  the building's height, past its bounds along the view: never inside a
  podium or a close-up of one wall.

Triangles: `runs/r41-homes/tris_table5.txt` (main, pass 4, pass 5 per band).

### Sixth pass: the fifth pass's review [r41-homes]

- Felt roofs: `felt_roof_edges` takes an inset per edge; an edge inset more
  than nothing stands under a parapet and only those get the dirt strip and
  moss (the Courtyard's wings meet on diagonal joins with no parapet: they
  showed four dark stripes from a few blocks). "Inward" comes from the
  outline's winding, the strips are mitred by one inset outline (no overlap
  at corners), the felt's layers sit 1.5 mm apart, and a moss blob is moved
  in by its radius and capped by its distance to the felt's edge (it poked
  through the parapet and out of the wall). The pieces of one roof share one
  felt color. Felt now also covers the BalconySlab, the Brutalist flats'
  slabs (the top one behind a coped 0.6 m upstand) and the MegaBlock towers.
- One window layout per window kind: `hk::FlatGrid` (flats: `flat_windows`,
  `flat_depth`, `flat_grid`), `garden::row_slots`/`row_y` (`window_rows`,
  `row_grid`), `kit::house_grid` (the detached house's windows and grain).
- `house_coat`: shade 0.76-1.16, two in three painted houses repainted toward
  a real house paint (`HOUSE_PAINTS`), seven in ten with a colored trim; the
  suburb's shingles add a red-brown and a blue-gray. Trailers: half
  repainted (`TRAILER_PAINTS`), each roof its own coating (`TRAILER_ROOFS`),
  three in ten under an owner-built pitched roof (`gable_on`). Campground:
  six roof metals, hut and washroom each their own, the hut's place along
  the gate by the seed.
- Viewer: the street camera stands 12 m past the bounds; 1.2 times the
  height only for buildings over 18 m. The sheets' "street" cell is that
  camera (eye 1.7 m, from the street side).

Triangles: `runs/r41-homes/tris_after6.txt`.
## Shops, downtown and towers [r41-shops]

Round 41 detailing of the shop, office, tower and eat-and-go-out family. The kits, their bands and
who uses them:

- `buildings/tower_kit.rs`. `curtain_grid(face, y0, floors, fh, module, col)`: the frame of a curtain
  wall. **Mid** has mullions 14 cm proud every `module` m, a transom at each slab edge and a corner post
  wrapping each corner. All frames are set 1 cm into the wall, so no face lies in the wall's plane.
  **Near** has blinds per floor (one tenant: one kind, much the same drop, drawn as tinted glass, not a
  textured panel), a replacement pane of another tint now and then, and dirt runs. Used by
  glasscampus `curtain_face` (every glass campus and skyline tower), the slab tower and the podium
  office.
- `bmu(poly, y, col)`: the window-cleaning gantry on its roof track (**Mid**: rails, carriage, mast,
  jib; **Near**: sleepers, hazard stripes). Small roofs get davit posts (**Near**). It is only placed
  where the whole track fits on the roof. Skyline towers with plant on the roof (not the pool or
  helipad decks), the slab tower, and podium offices of 8+ floors.
- `tower_lobby(face, t, w, h, stone, lit)`: base mesh for the stone surround, the double-height glass
  and the canopy with night downlights; **Mid** for the mullions, transom and revolving door; **Near**
  for the house number, mat and planters. Used in the skyline `street_podium` when the front is 15 m or
  more.
- `shopfronts::bay_dress(face, t, w, h, Bay::{Open, Shut})`: one shop bay's frame. **Mid** has
  pilasters, the shutter box, a stall riser split round the door, a transom and glazing bars. **Near**
  has shutter guide rails, the door frame, glass, push bar and threshold, shelf lines and stock, a
  sticker, and riser dirt (split round the door). `shop_row` is a row of such bays, a bay to
  every six meters. `shop_awning` (**Mid**) is a sloped canvas awning with a valance,
  a roller box and folding arms.
- `eatout::vestibule` (diner entry box) and `eatout::dress_block` (the back and sides of a small place).
  **Mid** has downpipes, coping, the back door, its canopy and night lamp, and the kitchen duct.
  **Near** has bins, the meter cabinet, a vent, splash dirt and grease stains.
- Props, `crate::props`, both **Near**: `gas_bottle(w, y, r, color)` and `crate_stack(w, y, yaw, n,
  color, seed)`. The night market uses them.

Every new pick is a hash of the seed and the place (never the style's rng stream), so a building
keeps everything else it drew. Triangle counts per kind before and after are in
Q:/BUILD_CACHE/Heifung_District/shots/r41-shops/tris_before.txt and tris_after.txt (probe
`--example r41_shops_tris`, 3 seeds x Mid/High tiers).

### Second pass: depth at mid distance [r41-shops]

The second pass gives every kind of the family windows set into the wall, walls that read as a
material, and a firmer silhouette, all drawn so they show from the mid camera (700 m). New kit:

- `buildings/facade_kit.rs`. Each piece copies the layout of the windows it dresses (no draw from any
  stream, so a building keeps what it drew).
  - `opening(face, t, y, w, h, border, lintel)`: one punched window. **Mid** has the head's shadow
    across the top of the glass, the shadow down one jamb (the same side all over a building), and
    an optional lintel standing 13 cm proud. **Near** has a rain streak under the sill now and then.
    [fix pass 3] Openings 0.7 m and up both ways also get real geometry at **Mid** (`inset_frame`,
    8 triangles): a dark head rail across the top of the glass and a jamb down the shaded side, each
    a front quad plus the one return the street sees, standing 3 cm out from the glass inside the
    reveal. So the mid depth is part geometry (this frame) and part painted shadow; a full reveal is
    still drawn only at **Near** (`parts::set_in`). Window bands get a head soffit along the top
    of the glass at **Mid** (front and underside, 4 triangles a floor).
  - One layout per helper [r44-tidy]: `punched_slots`, `pane_row_slots`, `band_slot` and
    `hk::FlatGrid` are the layouts themselves. The window helpers (`parts::windows`,
    `kit::pane_row`, `parts::band_windows`, `hk::flat_windows`, `kit::window_grid`) draw their
    glass on them and the kit its frames and shadows, so the two stay together. (Older copies of a
    window layout are left in `windows_depth` and `band_depth` below.)
  - Mirrors of the shared window helpers: `windows_depth` (`parts::windows`), `band_depth`
    (`band_windows`: mullions, head shadow, spandrel tones at **Mid**, joints at **Near**),
    `flat_openings` (`hk::flat_windows`), `pane_row_depth` (`kit::pane_row`), and `loft_grid`
    (mullions and transoms on lofted glass, **Mid**).
  - `wall_grain(face, y0, y1, wall, Grain::{Render, Panels(w, h), Courses(h), Brick})`. **Mid** has
    streaks down from the top, patched or odd-toned panels and stones, and soot. **Near** has joints
    and hairline cracks. Counts are capped per face (8 streaks, 10 patches, 60 courses), so a 400 m
    wall costs the same as a 20 m one.
  - `crown` (fascia and cornice with modillions at **Mid**), `courses`, `roof_drains` (scupper,
    downpipe and shoe at **Mid**), `wall_lamp` (night glow, bracket at **Near**), `fire_exit`,
    `extract_fan`, `posters` (**Near**).
- `eatout` shopfront kit: `pilaster`, `ledge`, `riser` and `door_frame` (all **Mid**), and `a_board`
  (**Near**). Every eatery and venue builds its own front from these plus its signature pieces:
  - the noodle bar's lattice and menu tags
  - the pizza place's brick arches and tiled risers
  - the drive-through's entrance tower
  - the food hall's piers and steel canopy
  - fine dining's bronze reveals and sconces
  - the bubble-tea menu boxes and striped canopy
  - the pub's baskets and lamps
  - the karaoke block's slab edges and piers
  - the bowling alley's 1960s canopy
  - the gym's aluminum frames
  - the comedy club's keystone door
  - the theatre's column bases, capitals and entablature
  - the music hall's canopy on chains
  - the multiplex's framed lobby
- Supertalls (`supertall.rs`). Prism shafts get a mullion every bay line and a spandrel at each floor
  (every other floor above 200 m) at **Mid** (`glass_grid`). Solid shafts get `wall_grain`, plus
  `piers` (pilasters and floor ledges standing proud, **Mid**). Lofted towers draw their corner fins
  at **Mid** (they were **Near**). The podium has its lobby framed, its windows set in, and its stone
  in courses.
- The viewer's mid and close cameras frame a whole supertall, which puts them past the **Mid** band,
  so its new detail shows only from a nearer camera (the sheets' `base` shots).
- Kinds found in the `choose.rs` check: the arena (concourse glass, shell panels and gate canopies),
  the capsule hotel (pod hoods), the food market (piers, stone bay heads, coping, clerestory bars), the
  sky villa (wall coping, pier caps, plinth courses) and the studio block (wing cornice, stage panels
  and pilasters, back fire stair). The campus quad shares `curtain_block`, so it gets the same frames.
- Cost control: `band_depth` draws its mullions as lines on the glass with the head's shadow giving the
  depth (boxes cost 12 triangles a bay a floor: 45k on a twin slab), `crown` spaces its modillions
  1.1 m apart, and the twin slab's railing posts stand 3 m apart.

Triangles per kind and band for this pass: Q:/BUILD_CACHE/Heifung_District/shots/r41-shops/tris_p2.txt
(after) against tris_fix.txt (start of the pass) and tris_before.txt (main).
## Industry, ports and rail: the fixture kit, round 41 [r41-industry]

One library for the fixtures every working building shares:
`crates/nd_procgen/src/buildings/parts/industry.rs` (in `parts`, so every style can use it).
Looks are parameters; picks come from `h01(c, salt, k)` hashes (a color from a list:
`hpick(c, salt, options)`), never from a style's random stream, so adding a fixture moves nothing
else on the lot. The kit's roller door is `dock_door(.., Dock::PLAIN, salt)`; the older
`facades::roller_door` (about 30 callers in other families) is to fold into it (todo.md).

Weathering is a base-band choice, on purpose: rain and rust runs, oil stains, apron lines and
replaced sheets are flat decals (two triangles each) that read from afar as a building's grime
does, so they sit in the base mesh beside the mass, silhouette, lit windows and signs. Relief
(shelters, channels, rails, frames) is `Mid`; small grain (slats, rungs, bumpers, meters) `Near`.

| piece | base | `Mid` | `Near` |
|---|---|---|---|
| `dock_door(face, t, w, h, color, Dock { sill, shelter, bollards, apron }, salt)` | leaf, lamp (glow), one in seven galvanized; apron lines and stain | brush shelter or coil box and guide channels | slats, bottom rail, handle, bollards |
| `loading_dock(face, t0, t1, depth, height, doors, concrete)` | platform | nosing, steps, handrail | bumpers, leveler plates |
| `service_door(face, t, color, salt)` | frame, leaf, lamp, half with a lit exit sign | hood, step | handle, kick plate |
| `cladding(face, y0, y1, s, color, salt)` | one to three replaced sheets | every fourth lap as a sheet end (6 cm, darker), sheet rails | the laps between |
| `streaks(face, y_top, n, s, color, rusty, salt)` | rain or rust runs, 2.1 / 2.9 mm out | | |
| `oil_stain(p, r, y, salt)` | dark ragged stain on the ground | | |
| `gable_roof_kit` / `flat_roof_kit` | | rooflight sheets or domes, ridge cap, turbine vents, extract fans | |
| `tank_dress(p, r, h, ...)` | ring foundation, runs | wind girder; spiral stair (r >= 3 m) or caged ladder | course seams, valve on a stub |
| `tank_ladder`, `spiral_stair` | | stiles, top rails | rungs, cage hoops from 2.4 m, straps |
| `pipe_rack(a, b, y, pipes, steel)` | the lines (between the end frames; the whole run when no frame stands) | portal frames | |
| `gatehouse(p, arm, wall)` | hut, roof, window as a night glow (not a window light: yard styles count no storeys) | mullions, barrier arm | |
| `wall_services(face, t, y_top, salt)` | lamp (glow) | | meters, conduit, junction box |

Rules learned: rings on a tank are open (`cylinder_capped(.., false, false, ..)`); a capped ring
paints a disk over the roof. Streaks sit under cladding laps (3.9 / 4.7 mm) and the brick styles'
bands. Every piece checks the lot (`inside_local`) and shortens or drops itself rather than poke
past the fence. `industry_tests::industry_triangle_table` (ignored) prints each kind's triangles
per band.

Dressed with it: rusted warehouse, factory, container depot, workshops, flatted factory, tank farm,
refinery, container yard, truck lot, farm (barn doors, cupola, silo ladders, bales, track, wire
fence), oil field, datacenter, fab plant, fish processing, junkyard, car repair doors, sawtooth
factory, foundry, coal plant (boiler galleries, conveyor roofs, transformer radiators), battery
modules, solar string boxes, geothermal plant, station hall, freight yard, trash depot, recycling
plant, transfer station, fish market hall. Triangles per kind and band, frame times and the contact
sheets: todo.md, Round 41, r41-industry.

### Walls and windows that read from a few blocks (second pass)

The first pass dressed walls in `Near`, so from a few blocks a works or a harbor row was a flat
box with flat squares. The second pass puts the read in `Mid` (700 m): a window is set back in
its wall, and a wall shows what it is built of. The kit is
`crates/nd_procgen/src/buildings/parts/wall_dress.rs`:

| piece | base | `Mid` | `Near` |
|---|---|---|---|
| `deep_window(face, t, y, w, h, &WinLook, pane, k)` | frame, pane | reveal `look.depth` deep, lintel, projecting sill, the head's shadow on the glass | glazing bars; one in eight a white uPVC replacement without them |
| `window_grid(face, y0, floors, fh, spacing, w, h, sill_up, &look, boarded, salt)` | rows of `deep_window`, lit by hash (`WinLook::unlit()` for styles that count no storeys) | | |
| `deep_pane` / `deep_pane_row` | the same draws from the style's stream as `kit::pane` / `pane_row`, drawn deep | | |
| `ribbon_frame(face, y, len, h, color)` / `band_frame(face, y0, floors, fh, color)` | | a ribbon window's head and sill standing out, a mullion every 3 m (at `band_windows` lit-segment joints), end jambs (`band_frame` matches `band_windows`) | |
| `wall_dress(face, y0, y1, fh, WallMat, color, salt)` | repaired patches (each 0.7 mm apart), render's damp foot, precast panels' tones | brick string courses, render floor band, panel joints, stone courses, clapboard laps, vertical boards | render cracks |
| `dress_block(poly, ..)` | `wall_dress` on every face over 2 m, rain runs on a worn wall | | |
| `corbel_cornice(poly, y, s, color)` | | two stepped courses under the eaves | |
| `eaves_gutter(face, y, color)` (industry.rs) | | the kit's gutter (`kit::gutter_box`, recorded in `Geometry::gutters`; `footing`'s downpipes draw the pipes) | hangers |
| `transformer(p, color, salt)` (industry.rs) | tank, bushing post, oil stain | radiator banks, conservator | porcelain sheds |
| `drums(p, n, salt)` (industry.rs) | | | 200 l drums |
| `works_hut(poly, floors, fh, WallMat, color, &WinLook, salt)` (industry.rs) [fix pass] | the walls in their material (`dress_block`), a parapet, rows of `deep_window`s, a steel door with its hood toward the road, meters on the end beside it | coping, reveals, sills | (via the pieces) |
| `shed_skirt(face, i, y_light, gaps, frame, salt)` (industry.rs) [fix pass] | a precast push wall 2.5 m high, 14 cm proud of a clad shed's sheet, broken at `gaps` (doors, meters), its panels | the push wall's joints; a band of milky roof-light sheets under the eaves in a `ribbon_frame` | |
| `windsock(p, y, h, len, mast)` (industry.rs) [fix pass] | the mast and its red obstruction light (a light never hangs off a culled pole) | the sock | |

`WinLook::brick / render / works / plain` give the four looks (border, reveal depth, sill,
lintel, bars). Rules learned: bands and courses stop 3 cm short of a corner, and faces looking
one way draw them 6 mm taller than the other (`band_skew`), so two bands never share a top
plane at a corner or back to back on a party wall; a tall decal that reaches the ground is
drawn in parts under 2.2 m, or `footing` takes it for a wall and gives it a base course of
its own; a crack's last step stops 10 cm over the foot. Cladding's sheet ends and rails moved
to `Mid`, so every cladded kind reads ribbed from a few blocks.

[r41-industry fix pass] A light drawn in the base mesh stands on something drawn in the base mesh
(a tower, a pole); a `Mid` mast with a base lamp left the lamp hanging in the air past 700 m.
Tank roofs (`tank_dress`) are base: a low cone in the shell's paint on most, an open floating
roof with a product band painted under the rim on the rest, so a tank farm reads as tanks and
not posts from a few blocks. Hash keys built from a signed position (`as i64 as u64`) are
combined with `wrapping_add` / `wrapping_mul` only: a plain `+` overflows (and panics in a debug
build) when the position is negative.
## The civic family's street grain [r41-civic]

Civic and service buildings, transit buildings and car parks share one kit,
`nd_procgen::buildings::civic_kit` (drawn from hashes of the building seed, not
the style's random stream, so a style's layout stays what it was):

| helper | draws | band |
|---|---|---|
| `lettering` | a name in letters (`logo::sign_line`): lit letters on signs (POLICE, FIRE STATION n, EMERGENCY, 911 DISPATCH, PRECINCT n, PUBLIC PARKING, P2..), or raised metal ones (PUBLIC LIBRARY, school names, door numbers) | lit: base (glow); metal: Mid |
| `window_grain` | mullion and transom in front of each pane laid by `windows` (a replaced window's in white uPVC), streaks down the wall under some sills | Near |
| `wall_services` | a rainwater pipe from a hopper head (its brackets, shoe and leak stain), a meter cabinet and conduit, dirt splashed up the wall's foot (kept under the lowest window) | pipe Mid; the rest Near |
| `roof_plant` | an air handler on bearers (cabinet, fan housing, duct; its louvers Near), a roof hatch, the drains | Mid / Near |
| `door_fittings` | wall lamps either side of a door (glow base, brackets Near), a bronze plaque, the street number | Near / Mid |
| `flags` | a row of `props::flagpole` | Mid / Near |
| `oil_stains` | dark patches on yards and decks | Near |

New props in `nd_procgen::props`: `flagpole` (pole and flag Mid, footing and
cleat Near), `pay_station`, `hydrant`, `wheel_stop` (Near). The kit's stains
stand 4.8 cm off their wall (`civic_kit::STAIN`): two of the coplanar check's
2 cm steps from the wall and one from `grime` and the graffiti layers.

### The second pass: parks, monuments, attractions, stations [r41-civic]

The kit grew placement helpers, so furniture lands on free ground and not in a
tree, a ride or a wall:

| helper | draws | band |
|---|---|---|
| `Clearance` | not drawn: the boxes of everything already drawn (base and detail) that rises from near the ground; `free(w, r)` asks whether a spot is clear, `take` claims one | - |
| `forecourt_furniture` | along the lot's front: benches facing the street, bins, litter, bike hoops with bikes, a map board, each on clear ground | Near |
| `banners` | vertical fabric banners on poles off a wall | Mid |
| `coping_streaks` | rain streaks down from a coping or cornice | Near |
| `plaque` | a bronze plaque on its wall | Near |
| `patina` | green-black runs on bronze and stone | Near |
| `paving_joints` | slab joints on the paving's own material (darker), cracked and relaid slabs | Near |
| `memorial_grain` | an octagon of posts and chain round a monument, open on the road side, uplights, wreaths, flowers, a lectern plaque | glow base; the rest Near |

New library props (`nd_procgen::props`, all Near unless said): `picnic_table`,
`drinking_fountain`, `info_board` (a map or a notice), `sign_post`, `litter`,
`bin_bags`, `post_and_chain`, `uplight` (its lens glow in the base), `wreath`,
`stanchions` (queue posts and belt), `life_ring`, `bike_hoops` (hoops with
`props::bicycle`s in some).

Where it went:
- parks (`park::grain`, on the sim's plan): path joints and wear, puddles,
  bench wear, litter, map boards at the gates, drinking fountains, picnic
  tables (Mid tier up), shrub borders (High), and each feature's grain (court
  ball-stop fences and paint, playground benches, pond life rings and ducks,
  pitch goalmouths, corner flags and dugouts, kiosk menus, toilet vents...);
  its ground marks lie on a Near copy of the ground cut 6 m so they follow
  the slope. Grounds (`grounds::draw`): bins, litter, path edging, lamps.
- attractions (`attractions::visitor_grain`): the name stone at a front
  corner (lit letters), the street furniture, the hall's streaks, pipes and
  roof plant, bins and gate boards on grounds; plus queue lines, banners,
  ropes and valet stands per kind.
- story landmarks, monuments, the panopticon, the civic tower and bunker, the
  Central Station (canopy ties and glazing bars, departure board, hanging
  clocks, the taxi rank's sign, rail and bay lines, way-finding pylons), the
  cable station, the stadium (gate letters, turnstiles, barriers, booths,
  pitch lines, goals) and bus stops (end panel, gutter, timetable, bin, BUS
  mark).
- bike parks draw their bikes where the city does not stand live ones
  (`Geometry::live_parked` false: the viewer, thumbnails), and always one
  abandoned rusty bike.

### The third pass: walls and windows that read at mid distance [r41-civic]

Windows on the civic family's walls are set in the wall, not painted on it,
and the walls show what they are made of from 300-700 m:

| helper (`civic_kit`) | draws | band |
|---|---|---|
| `Wall` | not drawn: a wall's surface and color, passed to every helper below so its stains fade into that wall | - |
| `deep_windows` | the frame and glass (base), then a reveal 19 cm deep in the wall's own color, a stone sill 27 cm out, and a head per material: brick soldier course, stone lintel with a keystone or a hood, a concrete head; a shadow under the head on dark panes | frame/glass base; the rest Mid |
| `wall_finish` | brick: per-floor tone, a projecting course at each floor, patched bricks; stone: course bands, a string course and rusticated joints over the ground floor; concrete: cast panels with joints, per-panel tone and stains; plaster: patches and cracks; panel: faded panels and seams | Mid (cracks Near) |
| `soft_streak`, `soft_rise` | rain streaks and foot dirt as one tapering quad on the wall's own surface, the color going from the stain to the wall (no hard rectangles) | Near |
| `crack` | kinked thin strokes on plaster and concrete | Near |
| `deep_opening` | [fourth pass] one opening of `deep_windows` for styles that lay their own windows (tall hall windows, lancets, ribbons, landing lights): the reveal, sill, head (no keystone over 3 m) and head shadow round glass already drawn | Mid |
| `deep_band` | [fourth pass] a ribbon of glass with lit stretches as `band_windows` lights them, set in the wall with `deep_opening`, mullions every 1.5 m | glass base; reveal Mid; mullions Near |
| `roof_core` | the stair and lift overrun on a flat roof, with coping, door and vent; drawn first, it returns a `RoofKeep` (its footprint, 0.6 m round it and 1.8 m before its door) that `roof_plant_around`, the masts (`RoofKeep::clear`) and `roof_gear` (on `RoofKeep::rest`) keep out of | base; coping Mid, door Near |
| `props::chain_link_mesh` | [fourth pass; was `park::chain_link` and a second private one in `undercroft.rs`] the see-through wire grid of a chain-link fence (two-sided 1.6 cm quads every 0.3 m), for park ball-stops and the undercroft's fences | Close only (it shimmered in Near); posts and rails are the caller's |

Every Mid box the heads add is sunk into the wall to a depth of its own
(soldier 11 mm, lintel 17, keystone 23, hood 29, concrete head 35, string
course 41, floor course 47), so their back faces never share a plane with
each other's or with canopies and buttresses (the coplanar clash test).
Distances out from the wall: `SKIN` 8.7 mm (tone decals), `JOINT` 13.6 mm
(joints), `DEEP_REVEAL` 19.3 cm. The detail allowance in
`geometry_stays_near_its_lot` went from 2.5x to 3x the base budget for this
(for every family, not only the civic one).

Silhouettes: a cornice under every service block's parapet, a stair/lift core
on flat civic roofs, a stepped parapet over the fire station's bays, the
school's gym hall raised at one end of the wing, a plant penthouse on the
hospital's ward block, deep slots under hoods on the bunker and panopticon.
Grounds and parks: walks of asphalt, pavers, flags, gravel (steel edging) or
earth hashed per park; brick or concrete low walls with coping; capped gate
piers; a granite curb along a promenade's water edge. Lit booth windows
(civic tower, panopticon guard post, stadium kiosks, cable station ticket
machine) sit in the base mesh with their booths, 12 mm out along the face.

### The fourth pass: the rest of the family set into its walls [r41-civic]

The kinds that lay their own windows now set them with `deep_opening` /
`deep_band`: the town hall's tall hall windows (stone lintels and keystones,
courses, a string course, rusticated ground floor), its dormers and tower
lancets; the lighthouse hotel's wing (hoods over every window, lobby
windows, side and back windows, render patches, a cornice); the Central
Station's stone base (punched windows in place of a glass ribbon), its
pavilion (balustrade, deep side windows) and clock tower (slit windows,
courses); the bus depot's side lights (a deep band), cladding seams, a
glazed roof monitor and a rendered office with deep windows and a door; the
car park's stair core (cast panels, deep landing lights, a coping); the art
and history museums', the cathedral's (its buttresses now between the bays)
and belfries' windows; the concert hall podium's side windows; deep glass
ribbons on the casino and the science museum. The water tower market got a
louvered ridge lantern and a catwalk round its tank; the timber tower its
storeys' own timber shades, drip flashing at each slab, mullions and a glass
roof balustrade. The hospital's green band runs round the parapet with the
name in white lit letters on it, and its crosses stand on roof signs. The
lit attic dormers and the tower lancets are plain glow or dark, so the cards'
storey counts hold (`storeys_tests`).

Late in the fourth pass: glow that stood in for glass by day is marked
`NIGHT_MARK` (left out by day) with the day's material under it: the town
hall's clock dials (an enameled dial, a bronze bezel and hour marks, Mid),
the Central Station vault's end fans (glass, with steel fan mullions and
two arched transoms in the base mesh) and the cathedral's belfries (dark,
with louvers in Mid). The viewer's `eye_height` gives the sheets a
pedestrian's camera (docs/REMOTE.md).

### The fifth pass: shapes that read from a few blocks [r41-civic]

The kinds still flat from a few blocks got their structure, mostly in Mid:
the stadium's outside is a concrete frame (a pier at every bay standing past
the rim, the concourse slab edge, the ground concourse's openings deep
between the piers, dark concourse ribbons with mullions near, panel seams,
four ramp towers with landings); the metro entrance has granite cheek walls
and copings round its well, steel fascias, a lit station name, and a glass
lift or a louvered vent shaft beside the stairs (hashed); the cable station
hall (`nd_app/src/render/cable.rs`) has a concrete upstand under the glass,
transoms, the ticket hall's windows in deep surrounds and a door canopy, the
drive house's ribs, louvers and windows; the aquarium's tank windows sit in
deep cast surrounds with mullions and transoms on the curtain wall and
cladding on the back and ends; the pier's booths are boarded with a deep
ticket window, the gate pylons in stone courses; the dispatch center has
sun fins across its front and a corner stair tower; the casino tower slab
edges, bronze fins and a crown screen; the convention center's transoms;
the landmark arch's stone courses, plinths and imposts; the car park core's
head (lift motor room, slits, the roof door and EXIT sign); the jail's cell
slits deep under heads and a stair tower per block; the observatory hall's
tall windows. New kit helper: `civic_kit::night_pane`, a pane for a kind
whose card counts no storeys (dark glass by day, a `NIGHT_MARK` light after
dark; never a window light). No new library prop.

### The sixth pass: review fixes, roofs and the cable station's front [r41-civic]

- New library prop `props::deep_window` (base glass, Mid surround, sill and
  head shadow): a window set deep in a wall drawn in world space where no
  building `Face` is to hand. The cable station renderer
  (`nd_app/src/render/cable.rs`, the one civic kind nd_app draws) uses it for
  every opening; its private copy of `civic_kit::deep_opening` is gone.
- The cable station's ticket hall stands out from under the platform on the
  side toward the station's entrance (where people walk in), when the ground
  before it has room (4 m short of the entrance): cast concrete, a glazed
  front in deep surrounds, the door under a canopy, a fascia with the line's
  name lit, roof plant (Mid). At a ground station the platform hid the old
  hall under it.
- New kit helper `civic_kit::roof_finish` (Mid): a flat roof's membrane in
  sheets about 5 m square, each its own tone, darker repair patches and the
  ponding round the drains, keeping clear of what a style lays on its roof
  (a dome's foot). Every `roof_plant` roof gets it, and the courthouse.
- `night_pane` lit after dark with `deep_opening(dark = true)` put the head's
  shadow decal over the glow: a lit pane now passes `dark = false` (the
  stadium's concourses); the convention center's hall light behind its glass
  is a `NIGHT_MARK` glow (a tan sheet over the glass by day).
- New kit helper `civic_kit::roof_seams` (Mid): standing seams or lead rolls
  up a pitched slope given as four world corners and its outward normal, a
  few sheets weathered. The cathedral's nave (lead) and the history museum's
  portico roof (copper going green) use it.
- Kinds that still read flat from a few blocks (the mid camera audit), each
  given its material: jail blocks (precast fins between the cell columns,
  1.5 m slits with bars at Near, a caged rec deck on every other block's
  roof), the art museum (glazed ground story, cornice, stone panel joints;
  its banners start above the glass), the bunker (cast panels), the bus
  depot (roof seams, replaced sheets, gutter, downpipes clear of its name),
  the science museum (glazed upper front), the panopticon (slits clear of the
  bureau's name), the school and the library (roof membranes).
- Gate arches over a park kind's way in (`gate_arch_in`) stand at the plan's
  entrance nearest the front and point straight in, stepping in until both
  pylons are on the lot. The zoo's was never drawn: its first path is the
  visitors' loop, which leaves the gate along the fence.
- Dispatch center sun fins stop short of the 911 DISPATCH board; the casino
  crown's screen faces are picked by where they face, not by index; the car
  park's motor room is fitted to its stair core or left out.
- Light behind glass that stood in front of it by day as a tan band is a
  `NIGHT_MARK` glow now on the opera house's foyer (with bronze mullions and
  a transom, mid) as on the convention center; the glasshouse's wings light
  bay by bay after dark, dimmer and greener where the planting is thick.
- The water tower market's roof shows its timber from under it (mid): tie
  beams every 3 m with king posts, a ridge beam and purlins. The aquarium's
  wave roof is in standing seams and the observatory's flat roof round the
  drums in membrane sheets.
- The dispatch center's ops-room ribbons light bay by bay (screens brighter
  or dimmer by hash; one even blue band read as a painted stripe), with
  steel mullions and a transom from a few blocks (they were near only). The
  Central Station's three doorways are glass in steel frames and transoms
  by day, the hall's warm light behind them only after dark (they were tan
  boards). The landmark arch's relief panels are framed bronze with raised
  figures (mid), washed in lamp light only after dark.
- The jail's perimeter wall from the street: a precast post at every third
  panel joint and a coping along the top (mid), and on the front the sally
  port, a ribbed steel vehicle gate with hazard stripes between two concrete
  piers under a lintel (the wall was one blank slab at street level).
- The hospital's podium roof round the ward block and the ward block's roof
  carry the membrane too (clear of the block, the penthouse and the
  helipad). The roof sheets' tones spread 0.84-1.14 (0.92-1.08 washed out
  in full sun on a white roof).
- The gate arches' signs (zoo, amusement park, pleasure pier) by day are a
  painted board, the neon's color on cream, in a thin neon tube outline; the
  whole face lights only after dark (`NIGHT_MARK`). The face was a glow box
  lit all day and read as a flat colored board from the street.
- The cathedral's transept arms carry stone courses and a tall lancet set
  deep in each end and side (they were blank blocks, a dark box beside the
  west front from the street); its lancets and the nave's are dark leaded
  glass by day, their colored light only after dark (by day violet bars).
- The convention center's barrel roof is closed at both ends: the end walls
  stopped at the eaves and the sky showed between them and the roof (up to
  5 m at the crown, a gap since the kind was drawn); each end now rises to
  the roof in panels with a glazed lunette.
- The science museum's glass vault is glazed at both ends with steel
  mullions (mid): the hall's walls stopped at the springing and the sky
  showed under the end ribs. The end glass takes the palette's first glass
  rather than a draw from the kind's random stream, which would have changed
  everything drawn after it.
## District styles' street grain (r41-districts, 2026-12-18)

Round 41's detail pass on the district styles and the shared parts. Everything new draws from a
hash or a stream of its own (`hk::face_stream`, the roof's and the alley's own streams), so the
building's main and detail streams run as before and the same seed draws the same building.

- **Hong Kong street signs** (`buildings/hk.rs`): `street_sign` is the one sign hung out at right
  angles from a wall: a lettered lightbox (pale lit panel, dark red or black characters), a neon
  board (lit strokes and a lit border) or a painted enamel board with neon letters; characters
  (`hk::glyph`, three to six strokes from a hash; not words) stack down a tall sign or run along a
  wide one; worn signs have characters out. The box and letters are base (signs read from across
  the city); a stub of the bracket is base too (so the board never floats off the wall past the
  mid band); the steel arm, tie rod and hangers are `Mid`. (`kit::hanging_sign`, the other
  families' board, is main's; its owners may move it onto `street_sign`.) `sign_forest` hangs one
  every five or six meters from the lower flats of a street front (`hk::flat_windows`, only below
  the wall's top, clear of cages and AC units). A street front is `hk::street_front`: it faces the
  road and its lot edge is within 2.4 m, so the street lies past it; signs and scaffolds reach at
  most 0.6 m past the lot edge. Never on a face inside the lot (an alley, a court, the gap to the
  next cell): test `street_signs_and_scaffolds_never_reach_into_another_cell`.
- **Bamboo scaffolds** (`hk::bamboo_scaffold`, from `flat_windows`): on about one street front in
  twelve (more when worn), hung from the first floor over the pavement: poles, ledgers, putlogs and braces
  `Near`; the nylon nets over some bays and the catch fan `Mid`.
- **Roof huts** (`hk::roof_huts`, called by the style last on each roof: the walled blocks, pencil
  towers, fused blocks, lantern and Afterglow roofs): only where nothing drawn so far stands
  (`hk::RoofTaken`, a check against the roof's triangles: stair huts, billboards and their legs,
  tanks, plant, aerials; six spots tried), the roof's stream keyed by its position so equal cells
  differ. A squatter hut of sheet or painted
  block with a lean-to roof and door `Mid` (its window's bulb is base night glow, `NIGHT_MARK`,
  never a flat's window light), the block's concrete water tank on its plinth `Mid`, its ladder,
  pipes and lid, the hut's AC box and polystyrene boxes of greens `Near`.
- **AC units** (`flat_windows`): two steel brackets (arm and strut) under each unit on the floors
  the street sees (`REVEAL_UP_TO`), a condensate hose on some; `Near`.
- **Sill weathering** (`parts/facades.rs sill_streaks`, depth `SILL_STREAK` 0.0228): the one
  place for dirt washed down a wall from a sill's two ends, `Mid`, on a share of windows that grows
  with wear. Used by the Hong Kong windows, the brick styles' steel windows and old stone windows.
- **Old stone windows** (`oldstone::dress_window`): slatted shutters folded back where the bay is
  wide enough (`Mid`, slats `Near`; one paint a face, one in five odd or missing a leaf), window
  boxes of geraniums on some upper sills (`Near`).
- **Lantern alleys** (`lantern::alley_grit`): a drain channel and gratings `Mid`; cable bundles,
  wheelie bins, crates, polystyrene boxes and gas bottles `Near`; the alley's name board lettered.
- **Afterglow**: zakkyo towers get slab edges (`Mid`), mullions (`Near`), condensers stacked up
  the side walls with their pipe trunk (`Near`), grilled side windows, a fire stair and pipes on
  the back; flats over bars get set-in windows with sills, balusters and returns on the balconies,
  downpipes and the bar's extract duct (`Mid`).
- **Patchwork**: corrugation ribs on every lean-to roof (`Near`), a rust run along its low edge,
  dirt splashed up the walls' feet and rust runs from the eaves (`Mid`).
- **Vertical farm** (solarpunk): crop rows on the racks behind the glass and slab edges (`Mid`),
  mullions (`Near`).
- **Budgets**: `geometry_stays_near_its_lot` gives the detail and close layers four times the
  base budget (it was two and a half) for the Hong Kong blocks' added grain (mostly the AC brackets on the walled blocks).

### Second pass: wall finish, deep windows, silhouettes (r41-districts pass 2)

- **Wall finish** (`flank::finish`, called by `footing::dress` for the styles where
  `Style::finished_walls` is true: lantern, old stone (and its works), solarpunk, patchwork, walled,
  Afterglow, the brick kinds but the brick works, WalledCity, PencilTower, the six architects' kinds and
  the three dirty kinds). Every rectangular wall of 1.5 m or more (gables and sawtooth ends left out, so
  nothing stands over a roof) gets, all `Mid`: patched repairs a shade off, render joints at the floor
  lines, rain stains from the top, then its material's grain: ashlar stones a shade apart (Stone),
  precast panels a shade apart with rust bleeding from joints (Concrete, Panel), cladding ribs with a
  highlight and a shadow line (Metal, Rust), board joints (Wood), spalled render showing brick (worn
  Plaster, Stucco), rising damp at the foot of walls on the ground; `Near`: cracks in render and concrete,
  tie plates on tall brick. A wall `flank::dress` already dressed keeps that and gets only the grain.
  Depths (`flank.rs`): 0.6 mm apart from 0.6 to 4.2 mm, under the round millimetres the styles use; and a
  piece never goes where something already drawn (or another wall's finish) lies in its plane
  (`Occ`, `near_faces`, `Paint::claim`). From a hash of the wall: no RNG, the same seed draws the same
  wall.
- **Deep windows** (`parts::deep_window`, `Face::deep_reveal`, `DEEP_REVEAL` 0.187 m): the one place for
  a window set back in a reveal that reads at `Mid`: a shaded surround (head in shadow, jambs, a lit
  sill board), an optional cast sill under it, and a head (`Head::None`, `Lintel`, `Hood` with label
  stops, `Arch` of voussoirs in a band of brick). Used by brick (gauged arch over narrow openings),
  old stone (lintel or hood), Afterglow, solarpunk (a blind box over half the windows), patchwork
  (hole windows), the Hong Kong flats (`hk::flat_windows`: the reveal and a cast sill `Mid`, so lantern
  and walled too), the architects' ribbon windows and the dirty kinds' offices. `Face::reveal` is
  unchanged (`Near`, the older families).
- **Props** (`nd_procgen::props`): `guard_rail`, `ring_walk` (a grating walkway round a stack or column
  with its rail) and `caged_ladder` (ladder with hoops), used by the smelter, the chemical works and the
  feedlot.
- **Kinds**: terraces get a darker brick band at each floor and a back outrigger a floor lower; old stone
  roofs are clay tile or slate (`oldstone::roof_cover`) with dormers on long slopes; the mill gets
  millstones, a sluice and moss by the wheel; the tannery its pits' stains, drain and beams; the smelter
  hot-blast stoves, a bustle main and walks round the furnace; the feedlot gutters, fans, troughs and a
  mill leg; the chemical works bund walls per tank row, rack portals and walks; patchwork roofs' ribs come
  in at `Mid` (were `Near`), stilt piles a weed line; the vertical farm timber fins and `Mid` mullions.
- **Budget**: `geometry_stays_near_its_lot` allows the detail layers six times the base budget (four
  before this pass), for the finish on the walled and fused blocks.

### Fix pass (r41-districts, after review)

- **Reveals read as recesses**: `Face::deep_reveal` also lays the shadow its head and one jamb cast on
  the glass (`REVEAL_SHADOW`, just over the panes, under the glazing bars), and shades its returns darker
  (head 0.3, jambs 0.48). From a few blocks off the returns are slivers and that shadow is what tells a
  hole from a square on the wall. Callers whose reveal is the wall's thickness pass the wall's colour
  (brick does: its surround is the brick, its steel frame and small-pane grid are drawn at `Mid`).
  Brick arches are rubbed brick, lighter than the wall, dark and light voussoirs by turns.
- **One fading streak**: `parts::wash_streak` (a quad dark at its source fading to the wall's colour
  by vertex colour, in the wall's own surface) is the one streak; `sill_streaks` (now given the wall's
  surface and colour, or a damp tone narrowing to a point where it is not known, as in the Hong Kong
  flats), the landmarks' rain and copper run-off and the compound's dirt splash all draw with it.
- **Old stone heads**: a stone window has a lintel, or a hood mould on one face in three; an oak window
  in a timber frame has none (its rail is its head). `oldstone::range_dormers` is the one test for a
  range's dormers; `stone_house` adds its own only where the range has none.
- **Wall finish cost**: `flank::near_faces` tests a face only against the walls within two 2-degree
  bearing bins of its own, and `claim` only against pieces in the wall's planes.
- **Architects' landmarks** (`architects.rs`, their own detail stream): ledgestone courses on the
  hearths (`ledgestone`, `Mid`), standing seams and a gutter on the prairie roofs (`hip_roof`, `Mid`),
  the copper fan roofs' radial seams, rain and copper run-off (`run_off`), the chapel in sprayed render
  (`Stucco`) with deep splayed slots, formwork lines on its shell, a cross and a bell frame; the slab's
  board marks and lift room; the library's conical skylights (base: the roof line).
- **Patchwork**: patched tarps (`Mid`, from a hash of the stall), hung goods (`props::garment`), the
  market board; crushed car stacks and an A-frame hoist in the scrap yard; the compound's roof
  balustrade, split units (`parts::ac_unit`), tiled dado and gatehouse.
- **Budget**: the detail allowance in `geometry_stays_near_its_lot` is seven times the base (the reveal's
  cast shadow took the fused blocks just past six).

### Third pass (r41-districts, from a few blocks off)

- **Streaks without fangs**: `sill_streaks` with no wall given (`None`) draws a wide, low-contrast wash
  in the look's mean wall tone (`Plaster`, 1.9x wide, square-ended), not a dark point. The Hong Kong
  and lantern flats pass their wall: `hk::flat_windows_on(.., wall)` (`flat_windows` is it with `None`).
- **Arches under the eaves**: `parts::arch_top(w, y, h, border)` is the top of a `Head::Arch` (the arch
  rise and its brick band); `brick::steel_window_under(.., top)` draws the arch only where that clears
  `top` (the wall's top less 5 cm) and a soldier-course lintel where it does not.
- **Closed deep reveals**: `Face::deep_reveal(.., finish: (Surface, colour))` draws the surround in the
  given surface (the wall's own: `Brick`, `Stone`, `Plaster`, `Wood`; `Matte` for a cased frame) and
  closes its four outer edges back to the wall (8 triangles; 6 mm inside the surround's edge, so a
  window at a corner keeps them out of the next wall's plane).
- **Roofs that are not one colour**: `parts::roofs::slope_patch(g, c, host, span, side, a0, a1, b0, b1,
  lift, s, top, low)` lays a patch on a `HostRoof` slope (from `cover_at`), graded `low` at the eave
  to `top` at the ridge: the brick terraces' per-house re-roofs and moss (`brick::row_roofs`). Old
  stone roofs (`oldstone::roof`) are strips of their own shade along the ridge, darker and greener at
  the eaves (the same two triangles a strip). Shanty roofs (`patchwork::lean_roof`): painted sheet on
  about one in six, a tarp over about three in ten (base mesh), from a hash of the roof's place.
- **Brick terraces** (`brick_row`, base and mid): each row its own house width, box bays (none, one or
  two storeys), door surrounds (stone hood on brackets, or pilasters and entablature), share of
  painted or yellow-stock fronts (`brick::wall_finish`), uPVC replacement windows, loft dormers on
  the back slope; party-wall chimneys of their own heights. All from the row's look hash
  (`brick::look`), so the stream runs as before. Loft blocks (`loft_roof`): a raised parapet crown,
  a glass penthouse on two in five, chillers and vent stacks (not on `LoftEstate`, which has its own).
- **Old stone**: about one range in four limewashed (`oldstone::limewash`: white, cream, ochre, a faded
  pink, a gray-green), chimneys of their own heights.
- **Patchwork kinds told apart**: stilt houses painted (about half), the kiosk's brand board on its
  roof, the shebeen's roof in the brand colour with its banner and bunting, the lean-to workshop's
  painted walls and drum fence, the scrap yard's container office. From `patchwork::look` hashes.
- **Chemical works**: cell-house length, tank count, spacing, size and height, and the scrubber
  column's place and size vary by seed (the stack stays where its smoke is, `chemical_vents`).
- **Venue towers**: a side wall the signs' stream left blank stays blank (no condensers or windows),
  so `flank::dress` still paints its sign there.
- **Budget**: `geometry_stays_near_its_lot` allows 3.5x the base for the detail and close layers; the
  styles with `Style::finished_walls` get 7x detail and 4x close.

### Fourth pass (r41-districts, color masses from a few blocks off)
What reads at 300-700 m is the color and value of walls and roofs, so this pass works there, all in
the base mesh, all from look hashes (the main streams are untouched):
- **Patchwork**: close to half the shack rooms painted all over (`patchwork::wall_paint`), about a
  third of the sheet roofs painted (`roof_paint`) and half the rest under big tarps; half the stilt
  houses' roofs painted; the kiosk's roof in its livery (`lean_roof_in`); the shebeen's front and
  end walls in strong paint; the lean-to workshop's roof and front in its brand. The scrap yard's
  container office has a door, barred windows, an air-con box, a board and a bulb (`yard_office`).
- **Paint over brick** (`brick::paint_coat`): a smooth Matte coat on the face at `COAT` (4.6 mm,
  over the wall finish's layers, under the blank walls' patches), the brick showing where it peeled
  (`brick::peeled`, Mid). The walls stay Brick, so the footing gives them no render corner beads.
  `brick::painted_finish` picks the coat for a kind (terraces, pubs, warehouse lofts).
- **Flat roofs of the lofts** (`brick::flat_cover`, `brick::roof_repairs`): black felt, silver,
  white membrane, gravel or sedum per block, with strips of repairs (Mid).
- **BrickWorkshop, CornerPub, UnionHall**: their own wall shade and roof covering; a parapet front
  (`false_front_parapet`), flue and ridge cowls (`workshop_plant`); a coped gable over the pub's cut
  corner and a kitchen duct (`pub_dress`); a crow-stepped or coped parapet gable and a ventilator
  lantern on the hall (`hall_crown`).

## What a building looks like from far off: its coat [r42-look]

Everything above is close-up detail, gone by 700 m. What tells one building
from the next from there is its **coat** (`nd_procgen/src/buildings/coat.rs`),
one rule for every style:

- **What it is**: a wall material and color (brick, glazed tile
  `Surface::Tile`, stucco, concrete, stone, cladding, sheet), a glass tint, a
  flat-roof cover (felt, membrane, green waterproofing, quarry tile, ballast,
  silver paint, bare concrete), its upkeep, and its netting while it is a
  league tower going up.
- **Who picks it**: the `StyleBook`, with the style and in build order. `pick`
  takes, from the `menu` of the district look (or of the style's family), the
  finish and tone least like those of the older buildings around it: the same
  style, or two glass towers, count up to 200 m away, others up to 90 m.
- **Once in its life**: the pick (finish, tone, netting) is kept in the city by
  the building's seed (`World::paintwork`, `nd_sim/src/paintwork.rs`) and saved
  with it; `painted` gives the same coat back after a load, whatever came down
  or was rebuilt next door since. A rebuilt building has a new seed and gets a
  coat of its own, the old one comes down in its old coat. Nothing in the
  simulation reads it and `World::fingerprint` leaves it out.
- **Quiet first** [r43-color]: `pick` leans toward the common finishes of a
  menu (pale stone, concrete, plaster, glass: each finish has its `common`
  weight, `TASTE` how hard it leans) and toward tones that fit the tier
  (`off_tone`: darker and dirtier in poor districts, cleaner in rich ones).
  The looks that live by color (harbor pastel, night market, capsule,
  solarpunk) keep strong finishes common in their menus.
- **The same building after a load** [r43-color]: beside the paint, the
  paintwork keeps the styles and distances of the neighbors the style was
  picked against (`Paintwork::beside`), and a load picks against those, so no
  building comes back as another kind. A save from before that has no such
  list and picks among today's neighbors once.
- **How it is drawn**: `finished` lays it over the finished mesh (`coat::apply`):
  the color most of the walls have becomes the coat's, its lighter and darker
  parts with it; accents keep their color. No vertex is added.
- **Dirt**: `weathering::building_grime` (age, condition, tier, use) times the
  building's own upkeep darkens and browns the walls as a whole.
- **A housing estate is one building to this rule** [r46-estates]: its blocks share
  a style, a coat and a paintwork entry under the design's seed
  (`World::looks_seed`), picked against everything outside the estate. Its styles
  (`Style::EstateTower` and sisters) have a menu of pale tile and paint of their
  own (`ESTATES`). See `housing_estates.md`.
- **To add a finish**: a line in a menu. A style needs nothing. Services,
  landmarks, plants and previews (no coat in the `Extras`) keep the
  generator's colors.

What stands on a bare flat roof (`buildings/rooftop.rs`) is picked by the
building's seed too: tanks, a plant room, solar rows or a roof garden, and a
railing, a low or a high parapet around it. The solar panels, the garden beds and
the parapets are base mesh (they read from the air), the rest Mid.

## Land, mountains and wild plants [r43-land]

- **Relief** (`nd_procgen::terrain::relief`): ridges and gullies that run down the
  slope, finer ones branching off coarser ones. Drawn only: the simulation's
  heights (`Landscape::height`) do not change. It cuts at most 5 m into the
  drawn ground, never raises it, and is nothing within 28 m of a way, a lot or
  a building, so what stands meets the ground it always met. The ground is
  drawn again when any of those change (`landscape_signature`: zones, cleared
  ground and pylons too), and its trees and rocks are set on it anew.
- **One color rule** (`terrain::wild_ground`, `LandColours::wild`): grass in green
  and dry patches, bare earth, worn paths, scree, rock by slope and height,
  scrub on the lower slopes and brush in the gullies' beds, snow in the
  arctic. Each climate is one row (`climate::WildLook`). A low hill where
  growth is thick keeps its green on slopes that are bare rock higher up.
- **How it is drawn**: the rule is painted into two 2048 x 2048 pictures (near
  and far land, 85 MB, made in the background in 1.5 to 3.2 s) that the land's
  material reads (`render/weathering.rs`, `LAND_KIND`). Banks by the water keep
  their own colors; a steep bank reads as stone.
- **Past the map** (`horizon/mod.rs`): the mountains are the ground itself, lit,
  colored and faded into the haze from the foot up; the separate layer of
  haze-colored ridges is gone. A river gorge too narrow for the far cells is
  filled to its lower rim. Past a real site's data the ground eases down to
  the site's low ground (`horizon::land_height`). After an edit near the map's
  edge the far land is built on a worker thread (`far.rs`, 1 to 1.5 s) and the
  old one stands until it is ready.
- **Trees**: each kind has its own olive (`trees::leaf_tint`). Yards are planted on their own soil
  (`forest::plant_yard`), streets with higher land value every 8.5 to 11 m
  (13 to 16 before), and woods gather at the foot of a slope (`foot_wood`).
- **Rocks and low plants**: `terrain::rocks` adds outcrops on steep slopes in the
  painted rock's tones; `terrain::undergrowth` stands scrub and tussocks where the
  ground is painted with brush. They hang on their forest tile; a tile taken away
  takes them with it. One job on the task pool (`undergrowth::look_over`) both finds
  the tiles whose ground, ways, lots or trees changed (`Kept::mark`) and lays those
  again, up to 12 at a time, the nearest first [r44-ground]. The flat green disks of
  `scatter_nature` are now drawn on a map without a landscape only.

### Redrawing the ground and the streets [r44-ground]

- **A growing city**: `render/ground_ahead.rs` looks at the sim thread's next batch
  before the screen takes it in. If its ground differs, the update (tiles, holes,
  walls, bridges, the shore's props) is made on the task pool from that batch's
  world and the batch waits for it (`SimCore::waiting`, `let_in`), so the ground,
  the streets and the lots change in the same frame. The key must be worked out by
  the frame's own rule (`LandscapeRender::cleared_key`). An edit throws the batch away
  and calls its job off; the job holds the ground's tiles until it has stopped, so
  whoever needs the tiles waits for it first (`Ahead::drop_all`).
- **A player's edit** shows in the frame it is made: the same function runs there,
  its parts on up to 8 threads (`nd_procgen::par`), and only what differs gets a
  new mesh. Streets, markings and lamps are drawn by squares of 384 m; each has a
  mark (`street/marks.rs`), a hash of all it is drawn from, and a square whose
  mark stands is not drawn again. Whatever a street's drawing starts to read must
  go into the mark: `kit_tests.rs` compares marks and drawings over edits. A street
  reads its land value through `Worth` only (worn or not, trees or not, grime in 32
  steps): land values move a hair all the time, and the raw number in the mark had
  half the city drawn again at the first edit after every update. The mark has two
  parts (`CellMark`): the ways, and what play itself changes by them (`Worth`, the
  bike racks). The frame of an edit draws only the squares whose ways changed; the
  others that differ are drawn on the pool right after it.
- **An edit while a save is being written** copies the world. The copy is exact
  (`World::exact_copy`, versions kept); a plain clone has the whole city drawn again.

### The sun on cut slopes, and rock from the side [r44-ground]

- The ground mesh carries a second normal in `MeshData::aux` (UV 1): that of the
  ground as drawn. The shading normal is finer than the 8 m mesh, so it could face
  the sun on a triangle that turns its back on it, which then stood in its own shadow
  as a dark block. `sun_leaves` (`weathering.rs`) takes the sun off by the second
  normal before the shadow is asked for; bushes and rocks keep their shadows.
- Steep ground takes the rock texture from the side (`g_cliff`), in sizes that double
  with the distance, from 25 m to 2.2 km.
- Low tropical hills keep soil and brush on steeper slopes (`LandColours::clings`).
- Previews, marks, labels and what a click tests lie on `drawn_ground::surface`. Aircraft
  and their boxes keep the sim's height, which is where they are drawn. [r45-polish] One that stands on
  a pad is drawn on the pad's painted deck (`render/air.rs pad_shift`), and `drawn_ground` knows the street
  that is laid on a bank, so whoever queues at a van there stands on the sidewalk, not in the slope
  (test `a_street_on_a_bank_carries_who_is_on_it`). A road's hologram
  stays at its planned height and shows its fill down to a gully (`holo::fill_sides`);
  where the ground stands over it (a hill it will be cut into, a planned cut) it is shown
  on top of the ground, not hidden inside (`road_preview_laid`; `RoadPreview::heights`
  stays the road's own). Only a bored tunnel stays in the hill.

## Paint gets old [r43-color]

`nd_procgen/src/old_paint.rs` is the one rule for loud paint out of doors:
`faded(color, keep)` leaves quiet colors alone and pulls the part of a strong
one above the quiet limit back to `keep` of itself, chalkier; `fade` does it
for a whole mesh, one thing in seven being newly painted. Buildings and sites
go through it before their coat, container homes and stacks box by box (one in
eight stronger), trash bins too. Glow, signs and road signs do not: they stay
the strongest color in the picture. Vehicles, tarps, awnings and asphalt are
quieter in their own lists (`palette.ron`, `vehicles.rs`).

**Signs and windows by day** (`lights.rs glow_by_day`): in clear day a sign's
own color is deepened instead of brightened, so magenta stays magenta under the
day's exposure, and an unlit colored window is gray glass. A little of the
deepening stays on at night, and no more than that under an overcast
(`lights_clock.w`), whose gray light washes nothing out [r44-tidy].

**Containers by night** take the street's light like other walls: they have the
weathering channel with no grime in it (`weathering::stands_in_street`).

## Dusk and night [r42-look]

- **One ramp**: `daylight::day_of(elevation)`, half at sunset, nothing once the
  sun is 14 degrees down (19:12 at a temperate latitude). Everything that turns
  on or off with the dark reads it (`day_share`, `night_strength`,
  `SkyLook::daylight`, `street_look::lamp_night`).
- **The sky after sunset** is `sky::twilight` over the single-scattering table
  (which alone goes black at sunset): deep blue overhead, slate at the horizon,
  the afterglow over the sunset. The haze takes its color from the horizon away
  from the sun; around the sun itself the blue keeps off (`sky::sunward`), so a
  sunset stays orange.
- **Walls by night** take the light of their street in the weathering shader
  (`weathering::street_light`, `street_on_wall`): strongest at the foot, on every
  building at any distance. The 40 real lamps nearest the view and every lamp's
  pool on the ground come on top.
- **People and vehicles by night** [r45-polish] take their share of that same light
  (`render/street_lit.rs`, one function for all of them in `street_lit_src.rs`:
  `street_on_body`): people near and far, those behind a car's windows, and the paint.
  A map of 64 x 64 tiles around the eye, painted with the one the cars mirror, says how
  much of it there is (strong by a road, and before any wall, where it comes from the
  open side as it does on the wall itself; weak in the middle of a park), which way it
  comes from, and what color the lit signs on the walls near by throw from there.
  Whoever walked by a lit wall used to be black before it. By day it is off (tests
  `a_street_lights_those_beside_it`, `a_sign_colors_who_walks_by_it`,
  `a_house_lights_the_yard_before_it`, `by_day_the_street_gives_none`,
  `a_wall_far_from_a_street_does_not_cut_out_who_stands_before_it`).
- **A wide night view** is exposed longer (`look::wide_night_ev`, by the orbit
  distance, up to 1.35 stops); the street and the day are not, nor a map layer
  or heat vision, whose colors are read off a scale.
- **Far towns** show through solid fog only while they stand on the horizon as
  the camera sees it (`far::on_horizon`); from high up they go with their ground.

Tree crowns are shaded when they are made (`trees::canopy_light`, a leaf card's
every corner): dark at the core and on the underside.

## The coast: surf, shallows and beaches [r43-surf]

The shoreline of the simulation does not move. The beach is drawn outside it, over
what the simulation has as shallow water, and everything that draws the shore reads
one map: `nd_procgen::terrain::coast::Coast`, a grid of 10 m cells over the land and
400 m of sea around it. Per cell: the distance to the simulation's waterline, the
width of the sand drawn outside it, how open the shore is to the swell (0 to 1), and
the distance to a hard edge.

- **Where waves may break** (`openness`): the share of 32 directions with 3 to 7 km of
  open sea in front. Rivers, lakes, canals and sounds with land across them (Victoria
  Harbor) get 0. Docks, quays, private jetties and industrial waterfronts are hard
  edges: no sand, no breakers in front of them, and a lap of foam at the wall.
- **The beach** (`Coast::floor`): the ground mesh is raised to it outside the shoreline,
  never lowered, and the bank behind it is filled 12 m inland. Whatever joins the ground
  by the shore reads that raised ground (`TerrainProbe::height_with_coast`), not the
  simulation's: a bank built to the lower one leaves a slit. `water_edge` draws no
  quay wall or bank cut on an open beach (`CoastSpot::beach`). The bed of a cut
  strip ends on the ground drawn beyond it (`strip_end`): the water is clear enough to
  show a step. Things set on the ground
  get its height from `drawn_ground`; the walk camera does too.
- **Waves** (`coast_look.rs`, `COAST_FN_SRC`): one set of functions for the water and the
  sand. A wave is found from its travel time to the shore over the depth, so it slows,
  crowds and turns in toward the beach by itself; it stands up, breaks where it is too
  high for the depth, and runs out as foam and wash. Every wave is cut into pieces of
  its own place and length, so rows never line up. Height follows the wind
  (`swell_height`: 0.6 m in still air, 2.3 m in a storm).
- **Close up** a sheet of 1 m cells (192 m across) follows the camera when it is lower
  than 70 m, and the vertex shader lifts it by the wave.
- **Color** by depth: sand, rocks and weed on the sea floor show through the shallows, then
  the climate's own shallow and deep water colors.
- **Sand** (`SHORE_GROUND_SRC`, in the weathering shader): dry and rippled above, dark,
  smooth and shiny where the last waves reached, with tracks along the upper beach.
- **On the sand** (`shore_props.rs`): boulders on rocky stretches, driftwood along the high
  water line, dune grass at the back; none of it by a shore cut for a wall or bank, few
  boulders on calm water; tiles of 96 m in the usual bands, follows the
  Nature detail setting.
- **Beside a cut shore** (a quay, a bank) [r44-ground] the sand narrows to nothing
  between 28 and 8 m from it (`CUT_TAPER`), and low sandy ground is never cut
  (`CoastSpot::sandy`), so no square notches. `Coast::spot` says the same of one
  point, for how far a building's jetty has to run over the sand.

A fading mesh needs its own origin: Bevy measures the dither fade from a mesh's origin,
not from its box, so geometry in world coordinates under an identity transform
disappears a few hundred meters from the middle of the map while its shadow stays.
`mesh_util::detail_pieces` gives every detail layer one: each surface's layer is
moved about its own middle, and one wider than 128 m (a street run, a park) is cut
into squares of that size first. Spawn detail through it (`spawn_geometry`,
`cell_jobs::spawn_meshes`, `chunk_jobs::spawn_layer`), never by hand with a
`band_range` on world coordinates. The culling measures from the same point
(`use_aabb: false`), so a layer is never culled while its dither still shows it.
[r45-homes] Until then only the shore's rocks had their own origin: window frames,
sills, rails, AC units and cables were missing on every building and street more
than about 300 m from the middle of the map, and the Mid layer past 700 m.
