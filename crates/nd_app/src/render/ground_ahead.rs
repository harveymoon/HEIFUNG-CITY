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

/// Works drawn: a piece's fingerprint, its meshes and the lanterns on it
/// (None: on screen).
pub(super) type WorkPieces = Vec<(u64, Option<(Vec<ReadyMesh>, Vec<Vec3>)>)>;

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
        (k, (!shown.contains(&k)).then(|| (geometry_meshes(g), g.lamps.clone())))
    }))
}

/// The update for a batch still waiting.
#[derive(Default)]
pub(super) struct Ahead {
    job: Option<(CellJob<GroundUpdate>, Seen)>,
    /// Called off with a thread at them: each reads the tiles on screen until
    /// it next looks up.
    off: Vec<CellJob<GroundUpdate>>,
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
    /// Give up the update being made, without waiting for it.
    fn call_off(&mut self) {
        self.off.extend(self.job.take().map(|(job, _)| job).filter(|job| !job.call_off()));
    }

    /// Give up what is being made; back once the pool let go of the tiles.
    pub(super) fn drop_all(&mut self) {
        self.ready = None;
        self.call_off();
        self.off.drain(..).for_each(CellJob::stop_and_wait);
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
    land.ahead.off.retain(|job| !job.finished());
    let Some((batch, w)) = sim.world.waiting().filter(|_| on) else {
        if land.ahead.job.is_some() || !on {
            // (An edit threw the batch away, or a new city came.)
            land.ahead.call_off();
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
        land.ahead.call_off();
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

#[cfg(test)]
mod tests {
    use super::super::first_build::pool;
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// The player lays a road while the next batch's ground is being made:
    /// the job is called off, and the ground is drawn in that same frame. By
    /// then the tiles on screen are the screen's alone, whether a thread was
    /// at the job or all of them were taken (a camera jump). The job was
    /// dropped and forgotten, and the game stopped with "no job holds them".
    #[test]
    fn an_edit_gets_the_tiles_back_from_the_job_it_calls_off() {
        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
        let (mut app, assets) = (App::new(), GameAssets::for_tests());
        let sim = Sim::new();
        let tiles = LandscapeTiles::new(&sim.world, &assets.palette, 8.0);
        app.insert_resource(sim).insert_resource(assets).init_resource::<Lighting>().init_resource::<ShoreProps>().init_resource::<LandscapeRender>();
        let mut land = app.world_mut().resource_mut::<LandscapeRender>();
        (land.tiles, land.signature) = (Some(Arc::new(tiles)), Some(0));
        for (next_waits, begun) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = format!("a batch waits: {next_waits}, a thread is at the job: {begun}");
            let mut sim = app.world_mut().resource_mut::<Sim>();
            if next_waits && sim.world.waiting().is_none() {
                sim.paused = false;
                sim.advance(1.0);
                assert!(sim.world.wait_batch(Duration::from_secs(60)), "no batch");
            }
            assert_eq!(sim.world.waiting().is_some(), next_waits);
            let free = Arc::new(AtomicBool::new(false));
            let (tx, taken) = channel();
            let busy: Vec<_> = (0..if begun { 0 } else { pool().thread_num() })
                .map(|_| {
                    let (free, tx) = (free.clone(), tx.clone());
                    pool().spawn(async move {
                        tx.send(()).unwrap();
                        while !free.load(Ordering::Relaxed) {
                            nap(1);
                        }
                    })
                })
                .collect();
            busy.iter().for_each(|_| taken.recv().unwrap());
            let lease = app.world().resource::<Sim>().world.lend();
            let mut land = app.world_mut().resource_mut::<LandscapeRender>();
            let (tiles, (tx, at_it)) = (land.tiles.clone(), channel());
            let job = CellJob::start(lease, move |_, halt| {
                tx.send(()).unwrap();
                while !halt() {
                    nap(1);
                }
                // (It looks up only now and then.)
                nap(20);
                drop(tiles);
                None
            });
            if begun {
                at_it.recv().unwrap();
            }
            land.ahead.job = Some((job, Seen { batch: u64::MAX, signature: 0, over: 0 }));
            app.world_mut().run_system_once(look_ahead).unwrap();
            let mut land = app.world_mut().resource_mut::<LandscapeRender>();
            // As `sync_landscape` does.
            land.ahead.drop_all();
            let ours = Arc::get_mut(land.tiles.as_mut().unwrap()).is_some();
            free.store(true, Ordering::Relaxed);
            busy.into_iter().for_each(|t| bevy::tasks::block_on(t));
            assert!(ours, "the job still holds the tiles ({case})");
        }
    }
}
