//! [r38-load] A new city's first drawing, spread over frames.
//!
//! After a load (or a new game) every renderer used to build everything in
//! one frame, and the render thread then copied every new mesh to the
//! graphics card in the next: two freezes of 5-11 s each on a city of
//! 28,000. The first drawing now goes in stages, under the loading card
//! (`load_card`), with the clock held still (`Sim::held`):
//!
//! 1. [`Stage::Ground`]: the ground, the water and the far land are built on
//!    a worker thread ([`super::landscape::build_ground`]). Everything else
//!    is set on the drawn ground, so no renderer runs yet (`SimSet::Sync`
//!    waits, [`ground_in`]); the old city stays as it was under the card.
//! 2. [`Stage::Parts`]: one frame with `Sim::full_rebuild` set, in which the
//!    light renderers draw as they always did and the heavy ones (streets,
//!    buildings, walls) start jobs on a pool of their own ([`pool`]); their
//!    meshes come in over the next frames. The middling ones, which draw in
//!    the frame, take a frame each after that ([`Turn`]).
//! 3. Meshes go to the graphics card a few megabytes a frame
//!    ([`meter_meshes`]): the rest wait outside `Assets<Mesh>`.
//!
//! Without the sim thread (`ND_SIM_THREAD=0`) there is no one to lend the
//! city to a job, and everything is built in the frame as before.

use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    /// The city on screen is drawn.
    #[default]
    Done,
    Ground,
    Parts,
}

/// The renderers that take a frame of their own in [`Stage::Parts`], in
/// order: each runs from its turn on ([`turn`]) and draws everything in it
/// ([`fresh`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Turn {
    /// (Turn 0 is everything without a turn of its own.)
    Cars = 1,
    Lots,
    Parks,
    Vacant,
    Scatter,
    Social,
}

/// The turn after the last: everyone had theirs.
const ALL: u8 = Turn::Social as u8 + 1;
/// Whose turn it is, for [`fresh`]; [`ALL`] when nobody's.
static TURN: AtomicU8 = AtomicU8::new(ALL);

/// Run condition: `t`'s turn has come (always, outside a first build).
pub(super) fn turn(t: Turn) -> impl Fn(Res<FirstBuild>) -> bool + Clone {
    move |fb| fb.stage != Stage::Parts || fb.turn >= t as u8
}

/// `t` draws everything afresh this frame: its turn in a new city's first
/// drawing, or `Sim::full_rebuild` where that is drawn in one frame.
pub(super) fn fresh(sim: &Sim, t: Turn) -> bool {
    match TURN.load(Ordering::Relaxed) {
        ALL => sim.full_rebuild,
        now => now == t as u8,
    }
}

#[derive(Resource, Default)]
pub(crate) struct FirstBuild {
    /// The `Sim::generation` last drawn from the start.
    generation: Option<u64>,
    stage: Stage,
    /// In [`Stage::Parts`]: the turns that have come ([`Turn`]).
    turn: u8,
    ground: Option<super::cell_jobs::CellJob<super::landscape::GroundReady>>,
    began: Option<Instant>,
    /// Frames in a row with nothing left to do.
    quiet: u32,
    /// Meshes drawn and not yet handed to the graphics card, oldest first.
    meshes: VecDeque<(AssetId<Mesh>, Mesh)>,
    /// Bytes of mesh data handed over since it began (for the log).
    bytes: usize,
    /// Those handed over last frame (told apart from new ones).
    released: HashSet<AssetId<Mesh>>,
}

/// A new city is being drawn for the first time: jobs run on the big pool.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Jobs of `cell_jobs` and `chunk_jobs` started and not yet taken.
static JOBS: AtomicUsize = AtomicUsize::new(0);

/// How much mesh data goes to the graphics card in a frame under the card.
const MESH_BYTES: usize = 32 << 20;
/// And how many meshes (each is a copy of its own).
const MESH_COUNT: usize = 400;
/// Frames with nothing left before the city counts as drawn (a finished
/// part can ask for more: lot cars, far cells).
const QUIET: u32 = 3;

impl FirstBuild {
    /// The renderers wait for a new city's ground.
    pub(crate) fn waiting(&self) -> bool {
        self.stage == Stage::Ground
    }

    /// A new city is being drawn.
    pub(crate) fn active(&self) -> bool {
        self.stage != Stage::Done
    }

    /// What is going on, for the card.
    pub(crate) fn step(&self) -> &'static str {
        match self.stage {
            Stage::Ground => "laying out the land",
            _ if JOBS.load(Ordering::Relaxed) > 0 => "putting up the buildings",
            _ => "carrying it to the graphics card",
        }
    }
}

/// Counts a job while it is out.
pub(super) struct Out;

impl Out {
    pub(super) fn new() -> Self {
        JOBS.fetch_add(1, Ordering::Relaxed);
        Out
    }
}

impl Drop for Out {
    fn drop(&mut self) {
        JOBS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A new city is being drawn for the first time.
pub(super) fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// The pool renderer jobs run on: a few threads in play (as many as Bevy's
/// async pool has, beside the sim's), a pool of most of the cores while a
/// new city is drawn for the first time.
///
/// [r40-view] BH-18: never Bevy's own async pool. Bevy compiles its render
/// pipelines there, and a pipeline that is not compiled yet is simply not
/// drawn: after a camera jump the chunk, far-cell and ground-detail jobs
/// filled that pool, and a graphics tier change in the same moment (the
/// auto throttle steps down after the long frames of a jump) left every
/// wall, road and the ground out of the picture for seconds, their shadows
/// still drawn.
pub(super) fn pool() -> &'static bevy::tasks::TaskPool {
    static POOL: std::sync::OnceLock<bevy::tasks::TaskPool> = std::sync::OnceLock::new();
    static PLAY: std::sync::OnceLock<bevy::tasks::TaskPool> = std::sync::OnceLock::new();
    if !active() {
        return PLAY.get_or_init(|| {
            let threads = bevy::tasks::AsyncComputeTaskPool::try_get().map_or(2, |p| p.thread_num()).max(1);
            bevy::tasks::TaskPoolBuilder::new().num_threads(threads).thread_name("City jobs".into()).build()
        });
    }
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(4, |t| t.get());
        bevy::tasks::TaskPoolBuilder::new().num_threads((cores * 5 / 8).max(2)).thread_name("First build".into()).build()
    })
}

/// [r45-polish] Build a model of what stands right before the eye beside the
/// frame: a vehicle's (2 to 90 ms), a person's (some ms). In play that is done
/// by as many threads as [`pool`] has, of their own: behind the ground and the
/// far cells a camera jump asks of `pool`, a car four meters away stayed the
/// block it is from afar for more than three seconds on a busy machine. (On
/// Bevy's pool, where people's figures were built, the pipelines wait.) A new
/// city's first drawing is not done before they are.
pub(super) fn near_job<T: Send + 'static>(build: impl FnOnce() -> T + Send + 'static) -> bevy::tasks::Task<T> {
    static NEAR: std::sync::OnceLock<bevy::tasks::TaskPool> = std::sync::OnceLock::new();
    let threads = if active() { pool() } else { NEAR.get_or_init(|| bevy::tasks::TaskPoolBuilder::new().num_threads(pool().thread_num()).thread_name("Near models".into()).build()) };
    let out = Out::new();
    threads.spawn(async move {
        let _out = out;
        build()
    })
}

/// Run condition of `SimSet::Sync`: the ground of the city on screen is
/// built.
pub(super) fn ground_in(fb: Res<FirstBuild>) -> bool {
    fb.stage != Stage::Ground
}

/// Start a new city's first drawing, build its ground on a worker thread,
/// and hold the clock while a city is on its way.
#[allow(clippy::too_many_arguments)]
pub(super) fn begin(mut fb: ResMut<FirstBuild>, mut sim: ResMut<Sim>, saves: Option<Res<crate::ui::Saves>>, assets: Res<GameAssets>, mut land: ResMut<LandscapeRender>, mut vr: ResMut<VehicleRender>, mut meshes: ResMut<Assets<Mesh>>) {
    if sim.full_rebuild && fb.generation != Some(sim.generation) {
        fb.generation = Some(sim.generation);
        fb.ground = None;
        fb.stage = Stage::Ground;
        fb.began = Some(Instant::now());
        fb.quiet = 0;
        fb.bytes = 0;
        ACTIVE.store(true, Ordering::Relaxed);
    }
    if fb.stage == Stage::Ground {
        if !super::cell_jobs::off_thread(&sim) {
            // Built in the frame, with everything else.
            fb.ground = None;
            fb.stage = Stage::Parts;
            fb.turn = ALL;
        } else if fb.ground.as_ref().is_some_and(|j| j.finished()) {
            // (None: recalled by an edit; started again below.)
            if let Some(mut g) = fb.ground.take().and_then(|mut j| j.take()) {
                vr.add_variants(&mut meshes, std::mem::take(&mut g.vehicles));
                sim.styles = std::mem::take(&mut g.styles);
                land.ready = Some(g);
                fb.stage = Stage::Parts;
                fb.turn = 0;
                TURN.store(0, Ordering::Relaxed);
            }
        }
        if fb.stage == Stage::Ground && fb.ground.is_none() {
            let (rules, palette) = (assets.rules.clone(), assets.palette.clone());
            let (known, handles) = (vr.variants.keys().copied().collect(), meshes.get_handle_provider());
            fb.ground = Some(super::cell_jobs::CellJob::start(sim.world.lend(), move |w, halt| super::landscape::build_ground(w, &rules, &palette, &known, &handles, halt)));
        }
    }
    let hold = fb.active() || saves.is_some_and(|s| s.loading());
    if sim.held != hold {
        sim.held = hold;
    }
}

/// The first drawing is done when no job is out, nothing waits to be
/// started and every mesh is on its way to the graphics card.
pub(super) fn finish(mut fb: ResMut<FirstBuild>, sim: Res<Sim>, state: Res<RenderState>) {
    if fb.stage != Stage::Parts {
        return;
    }
    if fb.turn < ALL {
        fb.turn += 1;
        TURN.store(fb.turn, Ordering::Relaxed);
        return;
    }
    if sim.full_rebuild {
        return;
    }
    let busy = JOBS.load(Ordering::Relaxed) > 0 || !fb.meshes.is_empty() || !state.pending_chunks.is_empty() || state.far.busy();
    fb.quiet = if busy { 0 } else { fb.quiet + 1 };
    if fb.quiet >= QUIET {
        fb.stage = Stage::Done;
        ACTIVE.store(false, Ordering::Relaxed);
        let t = fb.began.take().map_or(0.0, |t| t.elapsed().as_secs_f32());
        info!("first build: the city was drawn in {t:.2} s ({} MB of meshes)", fb.bytes >> 20);
    }
}

/// Hand new meshes to the graphics card a few megabytes a frame while a new
/// city is drawn: the render thread copies every mesh added in a frame
/// before it draws that frame. The rest are taken out of `Assets<Mesh>`
/// (their handles and entities stay) and put back as their turn comes.
/// Meshes that keep a copy in memory (the shared models of people and
/// vehicles, changed or read later) are never held back.
pub(super) fn meter_meshes(mut fb: ResMut<FirstBuild>, mut events: MessageReader<AssetEvent<Mesh>>, mut meshes: ResMut<Assets<Mesh>>) {
    if fb.stage == Stage::Done {
        fb.released.clear();
        events.clear();
        return;
    }
    let fb = &mut *fb;
    let size = |m: &Mesh| m.get_vertex_buffer_size() + m.get_index_buffer_bytes().map_or(0, |b| b.len());
    // (Put back this frame, one held back this frame would go twice: its
    // first `Added` has yet to be read by the render world.)
    let waiting = fb.meshes.len();
    // What goes this frame: those handed over last frame, then new ones.
    let (mut bytes, mut count) = (0, 0);
    let mut seen: HashSet<AssetId<Mesh>> = HashSet::new();
    for e in events.read() {
        let (AssetEvent::Added { id } | AssetEvent::Modified { id }) = e else { continue };
        if !seen.insert(*id) {
            continue;
        }
        let Some(m) = meshes.get(*id).filter(|m| m.asset_usage == RenderAssetUsages::RENDER_WORLD) else { continue };
        // (Its data went to the render world already.)
        let Some(n) = m.try_attribute(Mesh::ATTRIBUTE_POSITION).is_ok().then(|| size(m)) else { continue };
        if fb.released.contains(id) || (bytes < MESH_BYTES && count < MESH_COUNT) {
            bytes += n;
            count += 1;
        } else if let Some(m) = meshes.remove_untracked(*id) {
            fb.meshes.push_back((*id, m));
        }
    }
    fb.bytes += bytes;
    // And the next frame's.
    fb.released.clear();
    let (mut bytes, mut count) = (0, 0);
    while bytes < MESH_BYTES && count < MESH_COUNT && count < waiting {
        let Some((id, mesh)) = fb.meshes.pop_front() else { break };
        bytes += size(&mesh);
        count += 1;
        // (An error: its entity is gone already, and the mesh with it.)
        if meshes.insert(id, mesh).is_ok() {
            fb.released.insert(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    /// [r40-view] BH-18: the renderer's jobs leave Bevy's async pool free,
    /// where Bevy compiles its pipelines (an uncompiled one is not drawn).
    /// With every thread of `pool` busy, a task on Bevy's pool still runs, and
    /// so does a model of what stands before the eye.
    #[test]
    fn city_jobs_leave_bevys_async_pool_free() {
        let bevy_pool = bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        assert!(!active());
        let jobs = pool();
        let release = Arc::new(AtomicBool::new(false));
        let busy: Vec<_> = (0..jobs.thread_num().max(bevy_pool.thread_num()))
            .map(|_| {
                let r = release.clone();
                jobs.spawn(async move {
                    while !r.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(50));
        let compiled = bevy_pool.spawn(async { 1 });
        let car = near_job(|| 1);
        let t0 = Instant::now();
        while !(compiled.is_finished() && car.is_finished()) && t0.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let (ran, built) = (compiled.is_finished(), car.is_finished());
        release.store(true, Ordering::Relaxed);
        for b in busy {
            bevy::tasks::block_on(b);
        }
        assert!(ran, "a task on Bevy's async pool waited behind the city's jobs");
        assert!(built, "a car's near model waited behind the city's jobs");
    }
}
