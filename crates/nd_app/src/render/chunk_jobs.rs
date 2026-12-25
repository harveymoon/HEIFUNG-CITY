//! [r10-chunk-hitch] Building chunks in two layers, generated off the main
//! thread.
//!
//! A chunk's buildings are drawn as two merged layers: the settled ones,
//! and the live ones whose look follows the sim from hour to hour (building
//! sites and demolitions by their progress, car parks by the cars standing
//! in them: [`is_live`]). A car park filling up regenerates the few live
//! buildings of its chunk, not the street block of towers round it.
//!
//! Regeneration runs on Bevy's async compute pool: a job takes a lease on
//! the screen's world (`sim_thread::Lease`), the drawing kit and the
//! styles of the buildings it draws, generates the layers and turns them
//! into meshes; the main thread only adds the finished meshes and swaps
//! them for the old ones, all layers of a chunk in the same frame. An edit
//! to the world while a job holds it recalls the job (it stops at its next
//! building and is started again), so the edit never has to copy the city.

use super::*;
use super::buildings::{append_building, Kit, DETAIL_SPLIT};
use bevy::tasks::{block_on, Task};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Which of a chunk's two merged meshes a building is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Layer {
    /// Buildings that look the same from one day to the next.
    Settled,
    /// Buildings whose look follows the sim: see [`is_live`].
    Live,
}

pub(super) type LayerKey = (ChunkKey, Layer);

/// Jobs out at once (one chunk each); Bevy gives the async pool a quarter
/// of the cores, up to 4. ([r38-load] A new city's first drawing starts them
/// all, on a pool of its own: `first_build`.)
pub(super) const MAX_JOBS: usize = 4;

/// A building whose drawing changes as the city runs, often: a building
/// site (the frame and scaffolds rise with its progress, every tenth), a
/// demolition (likewise), a car park or a mall with one (the cars drawn
/// are the cars parked: `parking_band`, up to ~37 steps; a mall by quarters), a truck lot or cargo hub (its parked
/// lorries), a grid battery (its status lights) and a landfill (its
/// mound, in twentieths).
pub(crate) fn is_live(b: &nd_sim::Building) -> bool {
    b.construction.is_some()
        || b.demolition.is_some()
        || b.parking_visual().is_some()
        || b.business().is_some_and(|z| z.kind.is_truck_lot())
        || b.battery.is_some()
        || b.service.as_ref().is_some_and(|s| s.kind == nd_sim::ServiceKind::Landfill)
}

/// The chunk and layer a building is drawn in now.
pub(super) fn building_layer(world: &World, id: BuildingId) -> Option<LayerKey> {
    let k = super::buildings::building_chunk(world, id)?;
    Some((k, if is_live(&world.buildings[id]) { Layer::Live } else { Layer::Settled }))
}

/// [r46-estates] Has a building left layer `r` since its job began (a site
/// finished before its first drawing was on screen)? Then the layer is drawn
/// again without it: nothing else would, and its site fence stood on in front
/// of the finished house.
pub(super) fn left_meanwhile(world: &World, r: &ReadyLayer) -> bool {
    r.drawn.iter().any(|d| building_layer(world, d.id).is_some_and(|k| k != r.key))
}

/// What building generation reads besides the world and the styles, owned
/// so a job can carry it: the rules and the palette as they were when the
/// chunks were last all drawn.
pub(crate) struct DrawKit {
    pub rules: nd_procgen::BuildingRules,
    pub palette: nd_procgen::Palette,
}

impl DrawKit {
    pub(crate) fn kit(&self) -> Kit<'_> {
        Kit { rules: &self.rules, palette: &self.palette }
    }
}

/// One building's part in a layer besides its triangles.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Drawn {
    pub id: BuildingId,
    /// [fire-scene] Its drawn top (None: nothing could be drawn).
    pub top: Option<crate::fire_scene::Top>,
    /// [r8] A depot's painted lorry bays; [K34] its box stacks.
    pub bays: Vec<(Vec3, f32)>,
    /// [r19-port2] (F15) Its depot bays for its own parked lorries, and
    /// (F10/F11) the port's one-way truck road, point by point.
    pub parks: Vec<(Vec3, f32)>,
    pub road: Vec<Vec3>,
    pub slots: Vec<nd_procgen::BoxSlot>,
    /// A solar or wind plant merging with its neighbours: its lot centre.
    pub plant: Option<SVec2>,
    /// [r11-lot-memory] Triangles of ghosts drawn on its walls.
    pub ghosts: u32,
    /// [r12-yards] A home's free ground and windows (on its pad).
    pub yard: Option<nd_procgen::yards::Spots>,
}

/// One layer generated: the merged geometry, its detail cells (by lot
/// centre, [`DETAIL_SPLIT`]² of them) and what each building drew.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LayerGeo {
    pub key: LayerKey,
    pub geo: Geometry,
    pub cells: Vec<Geometry>,
    pub drawn: Vec<Drawn>,
    /// [r36-ground] Its buildings' ground detail sites.
    pub sites: nd_procgen::ground_detail::Sites,
}

/// Generate one layer's buildings, in the order given. `halt` is asked
/// before each building: None when it said stop.
pub(super) fn generate_layer(world: &World, kit: Kit, styles: &StyleBook, key: LayerKey, ids: &[BuildingId], halt: &dyn Fn() -> bool) -> Option<LayerGeo> {
    let mut geo = Geometry::default();
    let mut cells: Vec<Geometry> = (0..DETAIL_SPLIT * DETAIL_SPLIT).map(|_| Geometry::default()).collect();
    let mut drawn = Vec::with_capacity(ids.len());
    let mut sites = nd_procgen::ground_detail::Sites::default();
    for &id in ids {
        if halt() {
            return None;
        }
        let rigs_before = geo.games.len();
        let slots_before = geo.box_slots.len();
        let drew = append_building(&mut geo, &mut cells, world, kit, styles, id);
        let (top, ghosts) = (drew.as_ref().map(|d| d.0), drew.as_ref().map_or(0, |d| d.1));
        let yard = drew.and_then(|d| {
            sites.append(d.3);
            d.2
        });
        // [K34] A depot's stacks are where its real boxes stand; [r8] its
        // painted lorry bays, where the real lorries stand.
        let (marks, slots): (Vec<nd_procgen::BoxSlot>, Vec<nd_procgen::BoxSlot>) = geo.box_slots.drain(slots_before..).partition(|s| !nd_procgen::is_stack_tier(s.tier));
        let of = |t: u8| marks.iter().filter(move |s| s.tier == t);
        let bays: Vec<(Vec3, f32)> = of(nd_procgen::BAY_TIER).map(|s| (s.at, s.yaw)).collect();
        let parks: Vec<(Vec3, f32)> = of(nd_procgen::PARK_TIER).map(|s| (s.at, s.yaw)).collect();
        let road: Vec<Vec3> = of(nd_procgen::QUAY_TIER).map(|s| s.at).collect();
        if top.is_some() {
            // [games] A stadium's game-day dressing knows its building.
            for rig in geo.games[rigs_before..].iter_mut() {
                rig.building = Some(id);
            }
        }
        let plant = world.buildings.get(id).filter(|b| b.plant.is_some_and(|k| k.merges_with_neighbours())).and_then(|b| world.lots.get(b.lot)).map(|l| l.center);
        drawn.push(Drawn { id, top, bays, parks, road, slots, plant, ghosts, yard });
    }
    Some(LayerGeo { key, geo, cells, drawn, sites })
}

/// One detail layer of a detail cell (a piece of it, when it is wide), as
/// meshes about its middle `at`.
pub(super) struct ReadyDetail {
    pub lod: nd_procgen::Lod,
    pub at: Vec3,
    pub triangles: usize,
    /// Each surface's mesh and its triangles.
    pub meshes: Vec<(Surface, Mesh, usize)>,
}

/// A layer turned into meshes, ready to add and spawn.
pub(super) struct ReadyLayer {
    pub key: LayerKey,
    /// Each surface's mesh and its triangles.
    pub base: Vec<(Surface, Mesh, usize)>,
    /// [r21-lod] A settled layer's far mesh (`far_lod`, merged per far
    /// cell), a live layer's own far meshes (local to the cell centre, it
    /// changes too often to merge), and the cell centre its base meshes
    /// are placed at (switched by distance from it); None: drawn at every
    /// distance (`ND_FAR_LOD=0`).
    pub far: Option<super::far_lod::FarParts>,
    pub far_meshes: Vec<(Surface, Mesh, usize)>,
    pub near_at: Option<Vec3>,
    pub detail: Vec<ReadyDetail>,
    pub cranes: Vec<nd_procgen::CraneRig>,
    pub games: Vec<nd_procgen::GameRig>,
    /// [r18-detail] The cars parked on its lots and decks.
    pub parked: Vec<nd_procgen::ParkedCar>,
    /// [r45-polish] And the bikes left about them (`bike_racks`).
    pub bikes: Vec<nd_procgen::LeftBike>,
    /// [r45-people] The people its lots have about them (`stand_ins`).
    pub people: Vec<nd_procgen::people::StandIn>,
    /// [r46-trees] Its plants (`plants`).
    pub trees: Vec<nd_procgen::tree_models::Instance>,
    /// [r46-estates] The lamp posts on its lots (`street_look`).
    pub lamps: Vec<Vec3>,
    pub triangles: usize,
    pub drawn: Vec<Drawn>,
    /// [r36-ground] The ground detail sites (built near the camera only).
    pub sites: nd_procgen::ground_detail::Sites,
    /// Generation and mesh building, milliseconds.
    pub ms: f32,
}

/// Turn a generated layer into meshes (lit ones with tangents; each detail
/// cell's layer with the middle its distance range is measured from), so
/// the main thread only adds them.
pub(super) fn ready(mut l: LayerGeo, gen_ms: f32) -> ReadyLayer {
    let t = Instant::now();
    // [r21-lod] The layer's far version, and its base meshes placed at its
    // far cell's centre (the switch is measured from there).
    let near_at = super::far_lod::far_on().then(|| super::far_lod::cell_centre(super::far_lod::cell_of(l.key.0)));
    let mut far = near_at.map(|_| std::sync::Arc::new(super::far_lod::FarChunk::of(&l.geo)));
    let mut far_meshes = Vec::new();
    if let (Layer::Live, Some(at)) = (l.key.1, near_at) {
        let parts = far.take().unwrap_or_default();
        for (s, m) in parts.iter() {
            let mut m = m.clone();
            super::far_lod::offset(*s, &mut m, at);
            far_meshes.push((*s, to_mesh(&m, true), m.indices.len() / 3));
        }
    }
    if let Some(at) = near_at {
        for (k, m) in l.geo.parts.iter_mut().enumerate() {
            if !Surface::ALL[k].is_glow() {
                super::far_lod::offset(Surface::ALL[k], m, at);
            }
        }
    }
    let base: Vec<(Surface, Mesh, usize)> = l.geo.iter().map(|(s, data)| (s, to_mesh(data, !s.is_glow()), data.indices.len() / 3)).collect();
    let mut detail = Vec::new();
    for cell in &l.cells {
        for lod in nd_procgen::Lod::DETAIL {
            for (at, parts) in detail_pieces(cell, lod) {
                let meshes: Vec<_> = parts.iter().map(|(s, data)| (*s, to_mesh(data, true), data.indices.len() / 3)).collect();
                detail.push(ReadyDetail { lod, at, triangles: meshes.iter().map(|m| m.2).sum(), meshes });
            }
        }
    }
    let triangles = l.geo.triangle_count() + detail.iter().map(|d| d.triangles).sum::<usize>();
    ReadyLayer { key: l.key, base, far, far_meshes, near_at, detail, cranes: l.geo.cranes, games: l.geo.games, parked: l.geo.parked, bikes: l.geo.bikes, people: l.geo.people, trees: l.geo.trees, lamps: l.geo.lamps, triangles, drawn: l.drawn, sites: l.sites, ms: gen_ms + t.elapsed().as_secs_f32() * 1000.0 }
}

/// Generate a chunk's layers and turn them into meshes, building by
/// building while `halt` lets it.
pub(super) fn build_chunk(world: &World, kit: Kit, styles: &StyleBook, groups: &[(LayerKey, Vec<BuildingId>)], halt: &dyn Fn() -> bool) -> Option<Vec<ReadyLayer>> {
    let mut out = Vec::with_capacity(groups.len());
    for (key, ids) in groups {
        let t = Instant::now();
        let g = generate_layer(world, kit, styles, *key, ids, halt)?;
        out.push(ready(g, t.elapsed().as_secs_f32() * 1000.0));
    }
    Some(out)
}

/// A chunk being built on the async pool.
pub(super) struct Job {
    pub layers: Vec<Layer>,
    /// Set when the job is dropped (a load, a new look): it stops at its
    /// next building.
    stop: Arc<AtomicBool>,
    task: Task<Option<Vec<ReadyLayer>>>,
    _out: super::first_build::Out,
}

impl Job {
    /// Start building `groups` (one chunk's layers) on the async pool.
    pub(super) fn start(lease: crate::sim_thread::Lease, kit: Arc<DrawKit>, styles: StyleBook, groups: Vec<(LayerKey, Vec<BuildingId>)>) -> Job {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let layers = groups.iter().map(|(k, _)| k.1).collect();
        let task = super::first_build::pool().spawn(async move {
            let halt = || flag.load(Ordering::Relaxed) || lease.recalled();
            let out = build_chunk(lease.world(), kit.kit(), &styles, &groups, &halt);
            // The world goes back here, on the pool's thread: if it was the
            // last hold on an old copy, freeing it costs this thread.
            drop(lease);
            out
        });
        Job { layers, stop, task, _out: super::first_build::Out::new() }
    }

    pub(super) fn finished(&self) -> bool {
        self.task.is_finished()
    }

    /// The finished layers (None: the job was recalled or stopped). Only
    /// after [`Job::finished`].
    pub(super) fn take(&mut self) -> Option<Vec<ReadyLayer>> {
        block_on(&mut self.task)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Spawn a ready layer: one entity per surface (glow with the window-lights
/// material, so lights follow occupancy, and no shadows), the detail cells
/// with their distance ranges (`detail_range`), the crane heads and
/// game-day rigs, and its plants, in place of those it had (`was`).
/// [r21-lod] `near`: the range a settled layer's base meshes take now
/// (`FarCells::range_for`).
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_layer(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, r: &mut ReadyLayer, was: Option<super::plants::Planted>, work_minutes: u64, near: Option<VisibilityRange>, far: Option<VisibilityRange>) -> ChunkMeshes {
    let mut entities = Vec::new();
    use super::far_lod::{DetailShadow, DrawnTris, LodCell};
    for (s, mesh, tris) in r.base.drain(..) {
        let weathered = mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some();
        let mesh = Mesh3d(meshes.add(mesh));
        let e = if s.is_glow() {
            // [r39-roads] (PT31-13) The window lights read what a vertex is
            // off its UVs, and only the glow's carry that (`tag_windows`).
            // Marking paint wore them too: its UVs are meters, so faces of
            // it went dark as if they were some building's windows.
            let mut e = commands.spawn((mesh, MeshMaterial3d(mats.windows.clone()), Transform::IDENTITY, BuildingTag, DrawnTris(tris as u32)));
            shadows_of(&mut e, s);
            e.id()
        } else {
            let mut e = commands.spawn((mesh, MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, BuildingTag, DrawnTris(tris as u32)));
            // [r21-lod] Fades out where its far cell fades in.
            if let (Some(at), Some(range)) = (r.near_at, near.clone()) {
                e.insert((Transform::from_translation(at), range, LodCell { cell: super::far_lod::cell_of(r.key.0), far: false }));
            }
            // [r12-grime] Walls with the weathering channel wear it
            // (`weathering::apply_weathering`).
            if super::weathering::wants_twin(s, weathered) {
                e.insert(super::weathering::Weathered(s));
            }
            shadows_of(&mut e, s);
            e.id()
        };
        entities.push(e);
    }
    // [r21-lod] A live layer's far meshes, switched with its cell.
    if let (Some(at), Some(range)) = (r.near_at, far) {
        for (s, mesh, tris) in r.far_meshes.drain(..) {
            let weathered = mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some();
            let mut e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mats.surface(s)), Transform::from_translation(at), BuildingTag, DrawnTris(tris as u32), range.clone(), LodCell { cell: super::far_lod::cell_of(r.key.0), far: true }));
            shadows_of(&mut e, s);
            if super::weathering::wants_twin(s, weathered) {
                e.insert(super::weathering::Weathered(s));
            }
            entities.push(e.id());
        }
    }
    let mut detail = Vec::new();
    for d in r.detail.iter_mut() {
        let vis = detail_range(d.lod);
        for (s, mesh, tris) in d.meshes.drain(..) {
            let weathered = mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some();
            let mut e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mats.surface(s)), Transform::from_translation(d.at), BuildingTag, vis.clone(), DrawnTris(tris as u32), DetailShadow(d.at)));
            if super::weathering::wants_twin(s, weathered) {
                e.insert(super::weathering::Weathered(s));
            }
            entities.push(e.id());
        }
        detail.push(DetailCell { at: d.at, lod: d.lod, triangles: d.triangles });
    }
    for rig in &r.cranes {
        entities.extend(super::buildings::spawn_crane_head(commands, meshes, mats, rig, work_minutes));
    }
    for rig in &r.games {
        entities.extend(super::games::spawn_game_rig(commands, meshes, mats, rig));
    }
    // [r36-ground] The ground detail's sites (`ground_detail`).
    if let Some(e) = super::ground_detail::spawn_sites(commands, std::mem::take(&mut r.sites), BuildingTag) {
        entities.push(e);
    }
    if !r.lamps.is_empty() {
        entities.push(commands.spawn((super::street_look::LotLamps(std::mem::take(&mut r.lamps)), BuildingTag)).id());
    }
    // [r18-detail] Each parked car a vehicle of its own (`lot_cars`).
    for c in r.parked.drain(..) {
        entities.push(super::lot_cars::spawn_lot_car(commands, &c));
    }
    entities.extend(r.bikes.drain(..).map(|b| commands.spawn(super::bike_racks::left(&b)).id()));
    for s in &r.people {
        entities.push(commands.spawn(super::stand_ins::standing(s)).id());
    }
    let grove = super::plants::replant(commands, was, std::mem::take(&mut r.trees), super::plants::Of::Buildings);
    ChunkMeshes { entities, grove, triangles: r.triangles, detail }
}

#[cfg(test)]
#[path = "chunk_jobs_tests.rs"]
mod tests;
