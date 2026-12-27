//! Streets, lane arrows, signals, bus stops and toll booths.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;
use nd_procgen::street::CellMark;

/// [footbridge] A key for the set of crosswalks footbridges replaced.
pub(super) fn closed_hash(closed: &[SVec2]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in closed {
        (p.x.to_bits(), p.y.to_bits()).hash(&mut h);
    }
    closed.len().hash(&mut h);
    h.finish()
}

/// [r19-feat3] (QA3-5) The ground every bike rack (but a bike park's, inside
/// its plot) takes with its bikes: the row of stands, half a bike's length
/// either side and its rows behind, for the street furniture to keep clear of.
pub(crate) fn rack_strips(bp: &nd_sim::bike_parking::BikeParking, gates: &[nd_procgen::street::KeepClear]) -> Vec<nd_procgen::street::KeepClear> {
    use nd_sim::bike_parking::{RackKind, ROW, SLOT};
    // Where the racks are drawn (slid clear of each other).
    let shifts = super::bike_racks::rack_shifts(bp, gates);
    bp.racks.iter().filter(|(_, r)| !matches!(r.kind, RackKind::Park(_)) && r.capacity > 0).map(|(k, r)| {
        let pos = r.pos + shifts.get(k).copied().unwrap_or_default();
        let per_row = r.per_row().min(r.capacity.max(1)) as f32;
        let half = (per_row - 1.0).max(0.0) * 0.5 * SLOT + 0.35;
        // The rows' middle is the rack's; the strip covers them all.
        let rows = (r.rows() as f32 - 1.0).max(0.0) * 0.5 * ROW;
        nd_procgen::street::KeepClear { a: pos - r.along * half, b: pos + r.along * half, r: rows + 0.95 }
    }).collect()
}

/// [r19-feat3] A key for where the racks stand (not how full they are).
pub(crate) fn racks_key(bp: &nd_sim::bike_parking::BikeParking) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (k, r) in &bp.racks {
        (k, r.pos.x.to_bits(), r.pos.y.to_bits(), r.capacity).hash(&mut h);
    }
    h.finish()
}

/// [r46-estates] The sidewalk before the gates of the housing estates, 3 m
/// past the opening to either side: no lamp, pole, tree or bin stands there.
pub(crate) fn gate_strips(w: &nd_sim::World) -> Vec<nd_procgen::street::KeepClear> {
    w.housing_gates().map(|g| g.apron()).map(|[a, b]| nd_procgen::street::KeepClear { a, b, r: 3.0 }).collect()
}

/// The stops of every bus line: the curb there, the way the bus goes, and the
/// way out to the sidewalk.
fn stops_at_curbs(w: &nd_sim::World) -> Vec<(SVec2, SVec2, SVec2)> {
    let alive = w.transit.routes.values().flat_map(|r| &r.stops).filter(|s| w.roads.segment(s.segment).alive);
    alive
        .map(|stop| {
            let (a, b) = w.roads.segment_points(stop.segment);
            let d = (b - a).normalize_or_zero();
            let right = SVec2::new(-d.y, d.x);
            let (_, q) = nd_sim::roads::project_on_segment(stop.pos, a, b);
            if (stop.pos - q).dot(right) < 0.0 { (stop.pos, -d, -right) } else { (stop.pos, d, right) }
        })
        .collect()
}

/// [r46-bends] The ground under the bus shelters: no tree stands through one's roof.
fn shelter_strips(w: &nd_sim::World) -> Vec<nd_procgen::street::KeepClear> {
    stops_at_curbs(w).into_iter().map(|(p, d, out)| nd_procgen::shelter_ground(p, d, out)).map(|[a, b]| nd_procgen::street::KeepClear { a, b, r: 1.2 }).collect()
}

/// [fix/roads-tools] The crosswalk key with the signal switches folded in:
/// turning a junction's signals on or off changes no road and no lane, so
/// without this the new heads were never drawn (todo 2026-10-11).
pub(super) fn signals_key(closed: u64, signals_version: u64) -> u64 {
    closed ^ signals_version.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// [r44-ground] The streets are drawn in squares this wide, meters: each its
/// own meshes, so an edit makes (and hands the graphics card) only the squares
/// it changed, and the streets behind the camera are not drawn.
const STREET_CELL: f32 = 384.0;

/// A square of streets: on the surface or underground (true), and which.
type CellKey = (bool, i32, i32);

/// [r32-play] The streets as meshes, made from the world: on the main thread
/// for a road edit or a load, or on the async pool (`StreetJob`) when only
/// the furniture and paint changed in play (the hourly bike racks, a
/// footbridge's crosswalk, the signals).
pub(super) struct StreetMeshes {
    cells: Vec<CellMeshes>,
}

/// One square of them.
struct CellMeshes {
    key: CellKey,
    /// What it is drawn from.
    mark: CellMark,
    /// None: known by its mark, so not drawn.
    made: Option<CellMade>,
}

struct CellMade {
    /// What came out (`Geometry::fingerprint`s).
    hash: u64,
    /// None: the same as on screen now.
    parts: Option<CellParts>,
    lights: CellLights,
}

/// What a square's streets give the rest of the renderer.
struct CellLights {
    lamps: Vec<Vec3>,
    tones: HashMap<(i32, i32), nd_procgen::street::kit::LampTone>,
    steam: Vec<Vec3>,
    triangles: usize,
}

#[derive(Default)]
struct CellParts {
    dressing: Vec<super::cell_jobs::ReadyMesh>,
    puddles: Option<Mesh>,
    /// Each surface's mesh, and whether it wears the weathering.
    surfaces: Vec<(Surface, Mesh, bool)>,
    /// [r36-ground] The verges' and kerbs' ground detail sites, in 64 m cells.
    ground: Vec<nd_procgen::ground_detail::Sites>,
    /// [r46-trees] The street trees (`plants`).
    trees: Vec<nd_procgen::tree_models::Instance>,
}

/// [r44-ground] A square of streets on screen.
struct DrawnCell {
    mark: CellMark,
    hash: u64,
    lights: CellLights,
    entities: Vec<Entity>,
    trees: Option<super::plants::Planted>,
}

type DrawnCells = HashMap<CellKey, DrawnCell>;

/// [r32-play] The street meshes for `w` (`StreetMeshes`), but for the squares
/// that are, or come out, as `drawn` (their mark and hash) has them. For an
/// `edit`, in its own frame, those that play alone changed are left out as
/// well: right after a land value update they took 0.2 s. [r33-play] On the
/// pool, `halt` is asked between the passes (and inside the street
/// drawing, every few runs and nodes): a player's edit recalls the world
/// and waits for the job to let go of it, so the job stops within a few ms
/// (None) instead of making the edit wait ~250 ms and then copy the city.
fn build_streets(w: &World, palette: &nd_procgen::Palette, drawn: &HashMap<CellKey, (CellMark, u64)>, edit: bool, halt: &(dyn Fn() -> bool + Sync)) -> Option<StreetMeshes> {
    // [footbridge] A footbridge built (or its crosswalk kept) repaints the
    // streets: its zebra goes or comes back.
    let closed = w.closed_crosswalks();
    // [r27-crossings] The player's mid-block zebras: placing one repaints.
    let midblock = w.midblock_zebras();
    // [r1-roads] (K14) Path ramps a footbridge took over.
    let joined: Vec<(nd_sim::roads::NodeId, nd_sim::roads::NodeId)> = w.walk.footbridges.iter().filter_map(|f| f.path_join.map(|(_, r, n)| (r, n))).collect();
    // Each run is set on its own height profile here (a viaduct over a
    // street, the street under it), so the roads are not lifted again.
    let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
    // [r19-feat3] (QA3-5) The bike racks as they are now: trees, lamps and
    // bins keep clear of them (racks change with the shops, hourly; the
    // streets take them in whenever they are drawn).
    let gates = gate_strips(w);
    let keep_clear = [rack_strips(&w.vehicles.bikes, &gates), gates, shelter_strips(w)].concat();
    let floors = nd_procgen::terrain::Floors::around_streets(w);
    let layer = |under: bool| {
        let layer = if under { nd_procgen::street::StreetLayer::Underground } else { nd_procgen::street::StreetLayer::Surface };
        let inp = StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette, seed: w.config.seed, heights, inner: if w.relief { &w.road_inner } else { &[] }, layer, closed: &closed, joined_ramps: &joined, keep_clear: &keep_clear, midblock: &midblock, floors: floors.as_ref() };
        // [r25-walled] The surface with the district stories' street kits.
        let on_screen = |(x, y): (i32, i32)| drawn.get(&(under, x, y));
        let known = |key, mark: CellMark| on_screen(key).is_some_and(|d| d.0 == mark || edit && d.0.ways == mark.ways);
        let cells = nd_procgen::street::street_cells(&inp, (!under).then_some(&w.districts), STREET_CELL, true, Some(&known), halt, |mut c| {
            // [r45-raised] With what the raised ones stand on.
            c.geo.append(&std::mem::take(&mut c.decks));
            let hash = cell_hash(&c);
            let parts = on_screen(c.key).is_none_or(|d| d.1 != hash).then(|| cell_parts(&c, under, w.config.seed));
            let triangles = c.geo.triangle_count() + c.dress.cells.iter().map(|c| c.triangle_count()).sum::<usize>();
            CellMade { hash, parts, lights: CellLights { triangles, lamps: if under { Vec::new() } else { c.geo.lamps }, tones: c.dress.lamp_tones, steam: c.dress.steam } }
        })?;
        Some(cells.into_iter().map(|c| CellMeshes { key: (under, c.key.0, c.key.1), mark: c.mark, made: c.done }).collect::<Vec<_>>())
    };
    let mut cells = layer(false)?;
    // The tunnels on their own, shown in the underground view.
    if w.roads.alive_segments().any(|(_, s)| s.tunnel) {
        cells.extend(layer(true)?);
    }
    Some(StreetMeshes { cells })
}

fn cell_hash(c: &nd_procgen::street::StreetCell) -> u64 {
    c.dress.cells.iter().map(|g| g.fingerprint()).chain([c.dress.puddles.fingerprint()]).fold(c.geo.fingerprint(), nd_procgen::hash::hash2)
}

/// A square's streets as meshes.
fn cell_parts(c: &nd_procgen::street::StreetCell, under: bool, seed: u64) -> CellParts {
    // [r12-grime] The pavements, marked with their distance from the back
    // edge, wear the weathering (weeds, patches, kerb grime). [r19-photo]
    // The asphalt too, for the macro variation alone (no channel: no
    // grime), so a long road does not show its tile.
    let surfaces = c.geo.iter().map(|(s, data)| (s, to_mesh(data, !s.is_glow()), weathering::has_channel(data) || matches!(s.base(), Surface::Asphalt))).collect();
    if under {
        return CellParts { surfaces, ..Default::default() };
    }
    // [r25-walled] Each kit run's wires and poles (Mid band) and clutter
    // (Near band), and the puddles in a dark mirror.
    let dressing = c.dress.cells.iter().flat_map(super::cell_jobs::geometry_meshes).collect();
    let puddles = (!c.dress.puddles.is_empty()).then(|| to_mesh(&c.dress.puddles, false));
    // [r36-ground] Weeds at the pavements' back edges and in the gutters
    // (by the street's wear), grass on the verges.
    let mut sites = nd_procgen::ground_detail::Sites::default();
    nd_procgen::ground_detail::collect(&c.geo, nd_procgen::ground_detail::Owner { land_use: None, wear: 0.4, seed }, &mut sites);
    CellParts { dressing, puddles, surfaces, ground: sites.binned(64.0), trees: c.geo.trees.clone() }
}

/// [r32-play] Show the streets of `StreetMeshes`: the squares made anew in
/// place of the old ones, those gone taken away, the rest left.
#[allow(clippy::too_many_arguments)]
fn spawn_streets(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, stats: &mut RenderStats, lamps: &mut street_look::StreetLamps, kits: &mut KitKey, std_mats: &mut Assets<StandardMaterial>, drawn: &mut DrawnCells, built: StreetMeshes) {
    let mut old = std::mem::take(drawn);
    lamps.lamps.clear();
    lamps.tones.clear();
    lamps.steam.clear();
    lamps.version += 1;
    for c in built.cells {
        let cell = match (c.made, old.remove(&c.key)) {
            (Some(CellMade { hash, parts: Some(mut parts), lights }), was) => {
                let (old, trees) = was.map_or_else(Default::default, |w| (w.entities, w.trees));
                old.into_iter().for_each(|e| commands.entity(e).despawn());
                let trees = super::plants::replant(commands, trees, std::mem::take(&mut parts.trees), super::plants::Of::Streets);
                DrawnCell { mark: c.mark, hash, lights, entities: spawn_cell(commands, meshes, mats, kits, std_mats, c.key.0, parts), trees }
            }
            (Some(CellMade { hash, parts: None, lights }), Some(was)) => DrawnCell { mark: c.mark, hash, lights, ..was },
            (None, Some(was)) => was,
            (_, None) => unreachable!("a square left out is on screen"),
        };
        lamps.lamps.extend(&cell.lights.lamps);
        lamps.tones.extend(&cell.lights.tones);
        lamps.steam.extend(&cell.lights.steam);
        drawn.insert(c.key, cell);
    }
    stats.street_triangles = drawn.values().map(|c| c.lights.triangles).sum();
    for e in old.into_values().flat_map(|o| o.entities.into_iter().chain(o.trees.map(|t| t.grove))) {
        commands.entity(e).despawn();
    }
}

fn spawn_cell(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, kits: &mut KitKey, std_mats: &mut Assets<StandardMaterial>, under: bool, parts: CellParts) -> Vec<Entity> {
    if under {
        return parts.surfaces.into_iter().map(|(s, mesh, _)| commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, holo::TunnelTag, NotShadowCaster)).id()).collect();
    }
    let mut out = super::cell_jobs::spawn_meshes(commands, meshes, mats, parts.dressing, RoadsTag);
    out.extend(parts.ground.into_iter().filter_map(|sites| super::ground_detail::spawn_sites(commands, sites, RoadsTag)));
    if let Some(p) = parts.puddles {
        let m = kits.puddle.get_or_insert_with(|| std_mats.add(StandardMaterial { base_color: Color::srgb(0.02, 0.022, 0.026), perceptual_roughness: 0.04, reflectance: 0.9, ..default() })).clone();
        out.push(commands.spawn((Mesh3d(meshes.add(p)), MeshMaterial3d(m), Transform::IDENTITY, NotShadowCaster, RoadsTag)).id());
    }
    for (s, mesh, weathered) in parts.surfaces {
        let mesh = meshes.add(mesh);
        let mut e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, RoadsTag));
        if weathering::wants_twin(s, weathered) {
            e.insert(weathering::Weathered(s));
        }
        shadows_of(&mut e, s);
        out.push(e.id());
        if !s.is_glow() && ghosts_underground(s) {
            // The same mesh again, see-through, for the underground view.
            // [pt-ux] Only the street itself: trees, lamps, poles and
            // street furniture stood over the tunnels as ghosts too.
            out.push(commands.spawn((Mesh3d(mesh), MeshMaterial3d(mats.ghost_road.clone()), Transform::IDENTITY, holo::GhostRoadTag, NotShadowCaster, NotShadowReceiver)).id());
        }
    }
    out
}

/// [r32-play] A street redraw on the async pool, and the keys it was
/// started for (written to `RenderState` when it is drawn).
#[derive(Default)]
pub(super) struct StreetJob {
    job: Option<(super::cell_jobs::CellJob<StreetMeshes>, u64, u64)>,
    /// [r44-ground] The streets on screen (None: never drawn).
    drawn: Option<DrawnCells>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_roads(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
    mut stats: ResMut<RenderStats>,
    mut lamps: ResMut<street_look::StreetLamps>,
    mut racks: Local<(Option<u64>, u64)>,
    mut kits: Local<KitKey>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mut pending: Local<StreetJob>,
) {
    let _t = crate::frame_stats::span("sync_roads");
    // [r19-feat3] Racks moved (a shop opened or shut: the hourly refresh)
    // redraw the streets' furniture clear of them.
    let refreshed = sim.world.vehicles.bikes.refreshed;
    if racks.0 != Some(refreshed) {
        racks.0 = Some(refreshed);
        racks.1 = racks_key(&sim.world.vehicles.bikes);
    }
    let version = sim.world.roads.version;
    let closed = sim.world.closed_crosswalks();
    let midblock_key = closed_hash(&sim.world.crosswalks.placed.iter().map(|p| p.at).collect::<Vec<_>>());
    // [r46-estates] And so does an estate's gate, put up or gone.
    // And a bus stop's shelter.
    let gates_key = closed_hash(&sim.world.housing_gates().map(|g| g.at).collect::<Vec<_>>()) ^ sim.world.transit.version.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    // [fix/roads-tools] Signals switched on in the Intersection editor
    // repaint them too: their poles are part of the street mesh.
    let closed_key = signals_key(closed_hash(&closed), sim.world.traffic.net.signals_version) ^ racks.1.rotate_left(17) ^ kits.key(&sim.world.districts, sim.generation).rotate_left(29) ^ midblock_key.rotate_left(41) ^ gates_key.rotate_left(53);
    let current = version == state.roads_version && closed_key == state.closed_roads && pending.drawn.is_some() && !assets.palette_changed && !sim.full_rebuild;
    // [r32-play] A redraw on the pool: drawn when done, if still what the
    // city wants (else dropped); a recalled one (an edit) is drawn again.
    if let Some((job, v, k)) = pending.job.as_mut() {
        let (v, k) = (*v, *k);
        if current || v != version || k != closed_key || assets.palette_changed || sim.full_rebuild {
            pending.job = None;
        } else if job.finished() {
            let built = job.take();
            pending.job = None;
            if let Some(built) = built {
                spawn_streets(&mut commands, &mut meshes, &mats, &mut stats, &mut lamps, &mut kits, &mut std_mats, pending.drawn.get_or_insert_default(), built);
                state.closed_roads = closed_key;
            }
            return;
        } else {
            return;
        }
    }
    if current {
        return;
    }
    // In play, with the roads as drawn (only the paint and the furniture
    // changed): on the pool, the old streets shown until it is done.
    // [r38-load] And a new city's, under the loading card.
    let repaint = version == state.roads_version && pending.drawn.is_some() && !assets.palette_changed;
    let known: HashMap<CellKey, (CellMark, u64)> = pending.drawn.iter().flatten().map(|(k, d)| (*k, (d.mark, d.hash))).collect();
    if (repaint || sim.full_rebuild) && super::cell_jobs::off_thread(&sim) {
        if sim.full_rebuild {
            // (The old city's may have the same numbers.)
            state.roads_version = version;
            state.closed_roads = !closed_key;
        }
        let palette = assets.palette.clone();
        let job = super::cell_jobs::CellJob::start(sim.world.lend(), move |w, halt| build_streets(w, &palette, &known, false, halt));
        pending.job = Some((job, version, closed_key));
        return;
    }
    state.roads_version = version;
    let built = build_streets(&sim.world, &assets.palette, &known, !repaint, &|| false).expect("never halted");
    // [r44-ground] What play changed since is a repaint, from the next frame on.
    let left = built.cells.iter().any(|c| c.made.is_none() && known[&c.key].0 != c.mark);
    state.closed_roads = if left { !closed_key } else { closed_key };
    spawn_streets(&mut commands, &mut meshes, &mats, &mut stats, &mut lamps, &mut kits, &mut std_mats, pending.drawn.get_or_insert_default(), built);
}

/// [r25-walled] What the street kits were last drawn from: the district grid
/// and the stories with a kit (redrawn when a kit story is set or cleared,
/// or the districts are repainted while one is on the map).
#[derive(Default)]
pub(super) struct KitKey {
    seen: Option<(u64, u64)>,
    key: u64,
    puddle: Option<Handle<StandardMaterial>>,
    /// Key on the kit stories alone, not where their districts are painted.
    pub(super) stories_only: bool,
}

impl KitKey {
    pub(super) fn key(&mut self, d: &nd_sim::districts::Districts, generation: u64) -> u64 {
        if self.seen == Some((d.version, generation)) {
            return self.key;
        }
        self.seen = Some((d.version, generation));
        use std::hash::{Hash, Hasher};
        let kit: Vec<(u16, nd_sim::stories::Story)> = d.all().filter_map(|x| x.story.filter(|s| nd_procgen::street::kit::kit_for(*s).is_some()).map(|s| (x.id, s))).collect();
        self.key = if kit.is_empty() {
            0
        } else {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            kit.hash(&mut h);
            (d.grid.cols, d.grid.rows, d.grid.col0, d.grid.row0).hash(&mut h);
            // Only the cells of the kit districts matter (not for the
            // buildings: a repaint stroke must not redraw the whole city).
            for (i, id) in d.grid.ids.iter().enumerate().filter(|_| !self.stories_only) {
                if *id != 0 && kit.iter().any(|(k, _)| k == id) {
                    (i, *id).hash(&mut h);
                }
            }
            h.finish() | 1
        };
        self.key
    }
}

/// Lane arrows painted before junction stop lines; redrawn when the arrows
/// change (turning demand, the player's lane use, a road rebuild).
pub(super) fn sync_lane_arrows(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
    existing: Query<Entity, With<LaneArrowsTag>>,
) {
    let _t = crate::frame_stats::span("sync_lane_arrows");
    let net = &sim.world.traffic.net;
    let w = &sim.world;
    let inputs = (sim.generation, net.arrows_version, net.version, w.roads.version(), w.ground.version(), w.relief);
    if net.arrows_version == state.arrows_version && !assets.palette_changed && !sim.full_rebuild {
        // Nothing drawn means the last build came out empty: build again
        // only when something it was built from has moved.
        if !existing.is_empty() || state.arrows_empty.same(inputs) {
            return;
        }
    }
    state.arrows_empty = Gate(Some(inputs));
    state.arrows_version = net.arrows_version;
    despawn_all(&mut commands, &existing);
    // Set at their own road's height (not lifted in `lift_spawned`).
    let w = &sim.world;
    let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
    let zebras = w.midblock_zebras();
    let geo = nd_procgen::street::lane_arrows(&w.roads, net, heights, if w.relief { &w.road_inner } else { &[] }, &zebras, &assets.palette);
    spawn_geometry(&mut commands, &mut meshes, &mats, &geo, LaneArrowsTag);
}

/// A glowing lamp in every signal head, coloured by whether that lane
/// currently has a green connector.
pub(super) fn sync_signals(
    mut commands: Commands,
    sim: Res<Sim>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
    existing: Query<Entity, With<SignalTag>>,
    mut q: Query<(&SignalTag, Option<&PedSignalTag>, &mut MeshMaterial3d<StandardMaterial>, Option<&swap::SwapOriginal>)>,
) {
    let _t = crate::frame_stats::span("sync_signals");
    let net = &sim.world.traffic.net;
    let closed = sim.world.closed_crosswalks();
    let closed_key = signals_key(closed_hash(&closed), net.signals_version);
    if net.version != state.lanes_version || closed_key != state.closed_signals || sim.full_rebuild {
        state.lanes_version = net.version;
        state.closed_signals = closed_key;
        despawn_all(&mut commands, &existing);
        for post in signal_posts(&sim.world.roads, net) {
            commands.spawn((
                Mesh3d(mats.signal_mesh.clone()),
                MeshMaterial3d(mats.signal_red.clone()),
                Transform::from_translation(post.lamp).with_rotation(Quat::from_rotation_y(-post.heading)),
                NotShadowCaster,
                SignalTag(post.lane),
            ));
        }
        for post in nd_procgen::street::ped_signal_posts(&sim.world.roads, net).into_iter().filter(|p| !nd_procgen::street::crosswalk_closed(&closed, p.crosswalk)) {
            commands.spawn((
                Mesh3d(mats.signal_mesh.clone()),
                MeshMaterial3d(mats.ped_stop.clone()),
                Transform::from_translation(post.lamp).with_rotation(Quat::from_rotation_y(-post.heading)).with_scale(Vec3::new(1.0, 1.4, 1.0)),
                NotShadowCaster,
                SignalTag(LaneId::MAX),
                PedSignalTag(post.inter, post.approach),
            ));
        }
        return;
    }
    for (tag, ped, mut mat, heat_original) in &mut q {
        // Under heat vision the entity shows a stand-in; what it stands in
        // for is what counts.
        let shown = heat_original.map_or(mat.0.clone(), |h| h.0.clone());
        if let Some(p) = ped {
            let wanted = if sim.world.traffic.peds.walk_shown(p.0, p.1) { &mats.ped_walk } else { &mats.ped_stop };
            if shown != *wanted {
                mat.0 = wanted.clone();
            }
            continue;
        }
        let Some(lane) = net.lanes.get(tag.0 as usize) else { continue };
        let green = lane.next.iter().any(|&n| net.lanes[n as usize].green);
        let wanted = if green { &mats.signal_green } else { &mats.signal_red };
        if shown != *wanted {
            mat.0 = wanted.clone();
        }
    }
}

/// Bus stops: a pole, a sign, a kerb mark and a shelter at every stop of
/// every line, redrawn when a line is edited.
pub(super) fn sync_transit(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
    existing: Query<Entity, With<TransitTag>>,
) {
    let _t = crate::frame_stats::span("sync_transit");
    let w = &sim.world;
    let inputs = (sim.generation, w.transit.version, w.roads.version());
    if w.transit.version == state.transit_version && !assets.palette_changed && !sim.full_rebuild {
        if existing.is_empty() == w.transit.routes.is_empty() {
            return;
        }
        // Routes but nothing drawn: the last build found no stop to draw.
        // Build again only when the routes or the roads have moved.
        if existing.is_empty() && state.transit_empty.same(inputs) {
            return;
        }
    }
    state.transit_empty = Gate(Some(inputs));
    state.transit_version = w.transit.version;
    despawn_all(&mut commands, &existing);
    let stops = stops_at_curbs(w);
    if stops.is_empty() {
        return;
    }
    let geo = bus_stops(&stops, &assets.palette);
    spawn_geometry(&mut commands, &mut meshes, &mats, &geo, TransitTag);
}

/// [tolls] Toll booths and plazas across the roads, redrawn when a booth
/// is placed, removed or repriced, or the roads are rebuilt.
pub(super) fn sync_tolls(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
    existing: Query<Entity, With<TollTag>>,
) {
    let _t = crate::frame_stats::span("sync_tolls");
    let w = &sim.world;
    let version = w.tolls.version + 1;
    if version == state.toll_version && !assets.palette_changed && !sim.full_rebuild {
        return;
    }
    state.toll_version = version;
    despawn_all(&mut commands, &existing);
    let draws: Vec<nd_procgen::TollDraw> = w
        .tolls
        .booths
        .iter()
        .filter_map(|b| {
            let sid = b.segment?;
            let seg = w.roads.try_segment(sid)?;
            // How far the plaza may spread either side before it would lie
            // on another road (a highway's other carriageway, a street
            // alongside): walk out across the road until one is underfoot.
            let right = SVec2::new(-b.dir.y, b.dir.x);
            let room = [-1.0f32, 1.0].map(|side| {
                let mut d = seg.half_width();
                while d < 30.0 {
                    let p = b.pos + right * side * d;
                    if let Some((other, _, q)) = w.roads.nearest_where(p, |s| !s.is_rail() && !s.tunnel) {
                        if other != sid && q.distance(p) < w.roads.segment(other).half_width() + 0.3 {
                            return (d - 0.3).max(seg.half_width());
                        }
                    }
                    d += 0.5;
                }
                30.0
            });
            Some(nd_procgen::TollDraw { pos: b.pos, dir: b.dir, lanes: seg.lanes(), half_width: seg.half_width(), plaza: b.size == nd_sim::tolls::TollSize::Plaza, id: b.id, room })
        })
        .collect();
    if draws.is_empty() {
        return;
    }
    let geo = nd_procgen::toll_booths(&draws, &assets.palette);
    spawn_geometry(&mut commands, &mut meshes, &mats, &geo, TollTag);
}

/// [pt-ux] Which street surfaces the underground view keeps as see-through
/// ghosts over the tunnels: the carriageway, pavements and kerbs, not
/// trees, lamps, poles or furniture.
fn ghosts_underground(s: nd_procgen::Surface) -> bool {
    use nd_procgen::Surface as S;
    matches!(s, S::Asphalt | S::WornAsphalt | S::Paving | S::WornPaving | S::Concrete | S::WornConcrete | S::Dirt | S::Tactile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::primitives::MeshAabb;
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    /// [r44-ground] The frame of an edit draws the squares the edit changed
    /// and no others: where land values changed since, the pool finds and
    /// draws them right after it, and then rests.
    #[test]
    fn an_edit_leaves_what_play_changed_to_the_pool() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>().init_asset::<StandardMaterial>();
        let mut sim = Sim::new();
        *sim.world = nd_sim::testkit::TestCity::flat().quiet().build();
        for x in [-900.0, 300.0] {
            sim.world.add_road(&[SVec2::new(x, 0.0), SVec2::new(x + 600.0, 0.0)], 1, 1);
        }
        sim.world.land_value.values.fill(0.62);
        let surfaces = nd_procgen::Surface::ALL.iter().map(|_| Handle::default()).collect();
        app.insert_resource(sim).insert_resource(Materials { surfaces, ..Materials::for_test(default(), default()) }).insert_resource(GameAssets::for_tests());
        app.init_resource::<RenderState>().init_resource::<RenderStats>().init_resource::<street_look::StreetLamps>().add_systems(Update, sync_roads);
        // What is drawn in the west, and in the east.
        let streets = |app: &mut App| {
            let mut out = [HashSet::new(), HashSet::new()];
            let mut q = app.world_mut().query_filtered::<(Entity, &Mesh3d, &Transform), With<RoadsTag>>();
            for (e, m, at) in q.iter(app.world()) {
                let x = app.world().resource::<Assets<Mesh>>().get(&m.0).and_then(|m| m.compute_aabb()).unwrap().center.x;
                out[usize::from(at.translation.x + x > 0.0)].insert(e);
            }
            out
        };
        // Frames until the west is not as it `was`.
        let redrawn = |app: &mut App, was: &HashSet<Entity>| {
            let t0 = Instant::now();
            while streets(app)[0] == *was {
                assert!(t0.elapsed() < Duration::from_secs(60), "never drawn");
                std::thread::sleep(Duration::from_millis(1));
                app.update();
            }
            streets(app)
        };
        app.update();
        app.world_mut().resource_mut::<Sim>().full_rebuild = false;
        let was = redrawn(&mut app, &HashSet::new());

        // The west turns cheap, and the player lays a street in the east.
        let mut sim = app.world_mut().resource_mut::<Sim>();
        let lv = &mut sim.world.land_value;
        for k in 0..lv.values.len() {
            lv.values[k] = if lv.cell_center(k % lv.n, k / lv.n).x < 0.0 { 0.2 } else { 0.62 };
        }
        sim.world.add_road(&[SVec2::new(700.0, 0.0), SVec2::new(700.0, 200.0)], 1, 1);
        app.update();
        let now = streets(&mut app);
        assert!(now[1] != was[1], "the new street is not drawn in its frame");
        assert!(now[0] == was[0], "streets the edit left alone are drawn in its frame");
        let last = redrawn(&mut app, &was[0]);
        assert!(last[1] == now[1], "the new street is drawn twice");
        for _ in 0..20 {
            app.update();
            assert_eq!(app.world().resource::<Sim>().world.leases_out(), 0, "the pool is at it again");
        }
        assert!(streets(&mut app) == last);
    }
}
