//! [r44-ground] The ground drawn again after a change: worked out whole
//! (tiles, holes, walls, bridges, lot floors, the shore's props) from one
//! world, beside the ground on screen, and put on it in one go.
//!
//! A redraw reads the graded ground of the whole map and goes over every
//! wall, bank and bridge: 200 to 300 ms on a big city's one frame, however
//! little had changed, and everything was handed to the graphics card again.
//! Now:
//! - What comes out as it is drawn is kept: [`GroundUpdate`] holds meshes
//!   only for what differs (tiles by their heights, the works by
//!   `Geometry::fingerprint`).
//! - A growing city changes its ground in a batch of the sim thread's.
//!   [`look_ahead`] sees the batch before the screen takes it in, and if its
//!   ground is another one, has the update made on the task pool from that
//!   batch's world; the batch waits for it (`SimCore::waiting`), and the
//!   streets, the lots and the ground they stand on change in the same frame.
//! - A player's edit is on screen in the frame it is made, so there the same
//!   function runs in the frame, its parts on several threads.

use super::cell_jobs::{geometry_meshes, CellJob, ReadyMesh};
use super::coast_look::{lay_shore, ShoreLaid, ShoreProps};
use super::landscape::{landscape_signature, map_signature};
use super::*;
use nd_procgen::lot_ground::TerrainProbe;
use nd_procgen::terrain::{LandscapeTiles, TilePlan};
use std::sync::Arc;

/// Works drawn: a piece's fingerprint and its meshes (None: on screen).
pub(super) type WorkPieces = Vec<(u64, Option<Vec<ReadyMesh>>)>;

/// The ground of one world, as it differs from the ground on screen.
pub(super) struct GroundUpdate {
    pub(super) plan: TilePlan,
    /// The meshes of the plan's tiles, in its order (None: an empty tile).
    pub(super) tile_meshes: Vec<Option<Mesh>>,
    pub(super) drawn: nd_procgen::drawn_ground::DrawnGround,
    pub(super) works: WorkPieces,
    pub(super) shore: Option<ShoreLaid>,
}

/// What an update is worked out against: the ground on screen.
pub(super) struct Shown {
    pub(super) tiles: Arc<LandscapeTiles>,
    pub(super) works: HashSet<u64>,
    /// The shore's props as they lie (None: none are drawn).
    pub(super) shore: Option<HashMap<(i32, i32), u64>>,
}

/// `w`'s ground against what is `shown`. None: told to stop.
pub(super) fn build_update(w: &World, palette: &nd_procgen::Palette, shown: &Shown, halt: &(dyn Fn() -> bool + Sync)) -> Option<GroundUpdate> {
    let probe = TerrainProbe::new(w);
    let (ground, works) = std::thread::scope(|s| {
        let works = s.spawn(|| build_works(w, palette, &probe, &shown.works, halt));
        let ground = (|| {
            let plan = shown.tiles.plan(w, &probe);
            if halt() {
                return None;
            }
            let drawn = shown.tiles.drawn_after(&plan, w);
            let shore = shown.shore.as_ref().map(|lie| lay_shore(w, probe.coast(), &drawn, lie));
            let data: Vec<_> = plan.meshes().iter().map(|(_, m)| m).filter(|m| !m.is_empty()).collect();
            let mut made = super::mesh_util::to_meshes(&data, true).into_iter();
            let tile_meshes = plan.meshes().iter().map(|(_, m)| (!m.is_empty()).then(|| made.next().expect("one mesh a tile"))).collect();
            Some((plan, tile_meshes, drawn, shore))
        })();
        (ground, works.join().expect("the works"))
    });
    let (plan, tile_meshes, drawn, shore) = ground?;
    Some(GroundUpdate { plan, tile_meshes, drawn, works: works?, shore })
}

/// Everything built in, over and against `w`'s ground, meshes only for the
/// pieces not in `shown`.
pub(super) fn build_works(w: &World, palette: &nd_procgen::Palette, probe: &TerrainProbe, shown: &HashSet<u64>, halt: &(dyn Fn() -> bool + Sync)) -> Option<WorkPieces> {
    let parts = nd_procgen::terrain::ground_works(w, palette, probe, halt)?;
    Some(super::mesh_util::par_map(&parts, 2, |g| {
        let k = g.fingerprint();
        (k, (!shown.contains(&k)).then(|| geometry_meshes(g)))
    }))
}

/// The update for a batch still waiting.
#[derive(Default)]
pub(super) struct Ahead {
    job: Option<(CellJob<GroundUpdate>, Seen)>,
    pub(super) ready: Option<(GroundUpdate, Seen)>,
}

/// Which batch an update is for, its ground, and the redraw it goes on top of.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Seen {
    batch: u64,
    pub(super) signature: u64,
    pub(super) over: u64,
}

impl Ahead {
    /// Give up what is being made; back once the pool let go of the tiles.
    pub(super) fn drop_all(&mut self) {
        self.ready = None;
        if let Some((job, _)) = self.job.take() {
            job.stop_and_wait();
        }
    }
}

/// Before the screen takes in the sim's next batch: is its ground the one on
/// screen? If not, its update is made first, off the frame.
pub(super) fn look_ahead(mut sim: ResMut<Sim>, assets: Res<GameAssets>, lighting: Res<Lighting>, mut land: ResMut<LandscapeRender>, shore: Res<ShoreProps>) {
    let _t = crate::frame_stats::span("look_ahead");
    let on = super::cell_jobs::off_thread(&sim) && land.tiles.is_some() && land.signature.is_some() && !sim.full_rebuild && !assets.palette_changed;
    sim.world.look_ahead(on);
    sim.world.poll();
    let land = &mut *land;
    let Some((batch, w)) = sim.world.waiting().filter(|_| on) else {
        if land.ahead.job.is_some() || !on {
            // (An edit threw the batch away, or a new city came.)
            land.ahead.job = None;
            land.ahead.ready = None;
        }
        return;
    };
    if let Some((job, seen)) = land.ahead.job.as_mut() {
        if seen.batch == batch {
            if !job.finished() {
                return;
            }
            let seen = *seen;
            land.ahead.ready = job.take().map(|u| (u, seen));
            land.ahead.job = None;
            // (Called off with the batch still there: made in the frame.)
            sim.world.let_in(batch);
            return;
        }
        land.ahead.job = None;
    }
    if sim.world.let_in_already(batch) {
        return;
    }
    // (The keys look at every pad and lot: once a batch. The cleared ground's
    // by the rule the frame has, or an update made here is never taken in.)
    let cleared = land.cleared_key(w);
    let signature = landscape_signature(w, cleared);
    if land.signature == Some(signature) || w.landscape.is_flat() || land.water_signature != Some(map_signature(w)) {
        sim.world.let_in(batch);
        return;
    }
    let seen = Seen { batch, signature, over: land.coast_version };
    let shown = land.shown(shore.lie(lighting.nature == NatureDetail::Off));
    let Some((shown, lease)) = shown.zip(sim.world.lend_waiting()) else {
        sim.world.let_in(batch);
        return;
    };
    let palette = assets.palette.clone();
    land.ahead.ready = None;
    land.ahead.job = Some((CellJob::start(lease, move |w, halt| build_update(w, &palette, &shown, halt)), seen));
}
