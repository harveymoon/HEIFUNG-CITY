//! [r11-adopt-frames] Merged map cells drawn off the main thread.
//!
//! Skid row and the trash (`render/society.rs`), murals and gardens
//! (`render/social.rs`) are drawn as one merged
//! mesh per map cell. On a big city most cells change with every batch the
//! sim thread hands over (a bin crossing an overflow step, a camp growing):
//! putting the cell's pieces together and turning them into meshes took
//! 20-70 ms of the frame that took in the batch (over 200 ms when the
//! ground changed and every piece was built again). A [`CellJob`] does
//! that work on Bevy's async compute pool from a lease on the screen's
//! world (`sim_thread::Lease`, as `chunk_jobs` does for buildings); the
//! main thread only adds the finished meshes and swaps them for the old
//! ones, all cells of a job in the same frame. An edit while a job holds
//! the world recalls it, and the cells are drawn again from the new world.

use super::*;
use super::first_build::{pool, Out};
use bevy::tasks::{block_on, Task};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// One surface's mesh of one layer, made off the main thread, ready to add.
pub(super) struct ReadyMesh {
    pub surface: Surface,
    pub lod: nd_procgen::Lod,
    /// Where its origin lies: the base mesh's at the world's, a piece of a
    /// detail layer's in its own middle ([`detail_pieces`]).
    pub at: Vec3,
    pub mesh: Mesh,
}

/// The meshes of a geometry in world coordinates: one per non-empty surface,
/// then the detail layers.
pub(super) fn geometry_meshes(geo: &Geometry) -> Vec<ReadyMesh> {
    let made = |surface: Surface, lod, at, data: &MeshData| ReadyMesh { surface, lod, at, mesh: to_mesh(data, !surface.is_glow()) };
    let mut out: Vec<ReadyMesh> = geo.iter().map(|(s, data)| made(s, nd_procgen::Lod::Base, Vec3::ZERO, data)).collect();
    for lod in nd_procgen::Lod::DETAIL {
        for (at, parts) in detail_pieces(geo, lod) {
            out.extend(parts.iter().map(|(s, data)| made(*s, lod, at, data)));
        }
    }
    out
}

/// Spawn meshes from [`geometry_meshes`], an entity each. Glow strips are
/// thin unlit decals: they neither cast nor receive shadows, which also
/// keeps them out of the shadow passes.
///
/// [r13-detail] The detail layers each within their distance band
/// ([`detail_range`]), as a building chunk's are: parks, vacant lots, the
/// undercroft and every other world-placed geometry fade their detail at
/// the same distances. (Previews and the viewer draw their own meshes.)
pub(super) fn spawn_meshes<T: Component + Clone>(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, ready: Vec<ReadyMesh>, tag: T) -> Vec<Entity> {
    let mut out = Vec::with_capacity(ready.len());
    for m in ready {
        let mut e = commands.spawn((Mesh3d(meshes.add(m.mesh)), MeshMaterial3d(mats.surface(m.surface)), Transform::from_translation(m.at), tag.clone()));
        if m.surface.is_glow() {
            e.insert((NotShadowCaster, NotShadowReceiver));
        }
        if m.lod != nd_procgen::Lod::Base {
            e.insert(detail_range(m.lod));
        }
        out.push(e.id());
    }
    out
}

/// Renderer work may run on the async pool: the sim runs on its thread and
/// nothing writes the screen's city every frame (a lease held then would
/// make each write wait). `ND_CHUNK_JOBS=0` keeps it on the main thread.
pub(super) fn off_thread(sim: &Sim) -> bool {
    super::buildings::chunk_jobs_on() && sim.threaded && sim.world.threaded() && sim.edit_streak < crate::sim::EDIT_STREAK
}

/// Work on the async pool that reads the world: `T` when done, None when
/// it was recalled (an edit) or dropped.
pub(super) struct CellJob<T: Send + 'static> {
    stop: Arc<AtomicBool>,
    unbegun: Unbegun<T>,
    task: Task<Option<T>>,
    _out: Out,
}

/// [r44-ground] The work until a thread of the pool takes it up, with all it
/// holds (the world, the ground's tiles): called off before that, it is taken
/// back here and now, however long the pool is busy with something else.
type Unbegun<T> = Arc<Mutex<Option<Box<dyn FnOnce() -> Option<T> + Send>>>>;

fn take_up<T>(work: &Unbegun<T>) -> Option<Box<dyn FnOnce() -> Option<T> + Send>> {
    work.lock().expect("nothing runs under it").take()
}

impl<T: Send + 'static> CellJob<T> {
    /// Run `work` on the pool with the world lent; `work` asks its `halt`
    /// between pieces and gives up (None) when it says stop.
    pub(super) fn start(lease: crate::sim_thread::Lease, work: impl FnOnce(&World, &(dyn Fn() -> bool + Sync)) -> Option<T> + Send + 'static) -> Self {
        Self::spawn(move |stop| work(lease.world(), &|| stop.load(Ordering::Relaxed) || lease.recalled()))
    }

    /// Run `work` on the pool without the world (it has all it needs).
    pub(super) fn detached(work: impl FnOnce(&dyn Fn() -> bool) -> Option<T> + Send + 'static) -> Self {
        Self::spawn(move |stop| work(&|| stop.load(Ordering::Relaxed)))
    }

    fn spawn(work: impl FnOnce(&AtomicBool) -> Option<T> + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let unbegun: Unbegun<T> = Arc::new(Mutex::new(Some(Box::new(move || work(&flag)))));
        let mine = unbegun.clone();
        let task = pool().spawn(async move { take_up(&mine)?() });
        Self { stop, unbegun, task, _out: Out::new() }
    }

    /// Call it off, without waiting. True: no thread was at it, and all it
    /// held is let go; false: one is, and lets go at its next `halt`.
    pub(super) fn call_off(&self) -> bool {
        self.stop.store(true, Ordering::Relaxed);
        take_up(&self.unbegun).is_some()
    }

    /// Call it off and wait until it is out of whatever it holds.
    pub(super) fn stop_and_wait(mut self) {
        if !self.call_off() {
            block_on(&mut self.task);
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.task.is_finished()
    }

    /// The result (None: recalled or stopped). Only after [`Self::finished`].
    pub(super) fn take(&mut self) -> Option<T> {
        block_on(&mut self.task)
    }
}

impl<T: Send + 'static> Drop for CellJob<T> {
    fn drop(&mut self) {
        self.call_off();
    }
}
