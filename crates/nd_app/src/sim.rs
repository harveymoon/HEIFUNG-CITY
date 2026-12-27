//! Owns the simulation and steps it on a fixed sim clock that is independent
//! of the frame rate.

use std::path::Path;

use bevy::prelude::*;
use nd_minds::{HybridMind, MockBackend};
use nd_sim::{SimEvent, World, WorldConfig};

use crate::camera::CameraMode;
use crate::ui::UiFlags;

/// Sim minutes per real second for each speed step.
/// Game speeds as multiples of real time for what you see move: at 1×
/// people walk and cars drive at their true speed (one tick, a clock
/// minute, shows `traffic_seconds_per_tick` of motion, so 1× is a tick
/// every few real seconds). The clock itself runs faster than real life
/// by 60 / traffic_seconds_per_tick (15× today): that is what lets a day's
/// commute fit in a believable stretch of it.
pub const SPEEDS: [(&str, f32); 6] = [("1×", 1.0), ("4×", 4.0), ("16×", 16.0), ("64×", 64.0), ("256×", 256.0), ("1024×", 1024.0)];
/// The speed a new game starts at (16×: the pace the game always had).
pub const DEFAULT_SPEED: usize = 2;
const MAX_TICKS_PER_FRAME: u32 = 400;
/// [r7-sim-thread] Frames in a row with a write to the city after which the
/// ticks run in the frame (see `Sim::edit_streak`).
pub(crate) const EDIT_STREAK: u32 = 4;
/// [r7-sim-thread] The most ticks the sim thread runs in one batch.
const MAX_BATCH: u32 = 400;
/// Real time the sim may consume per frame before it yields to rendering.
const TICK_BUDGET: std::time::Duration = std::time::Duration::from_millis(12);

#[derive(Resource)]
pub struct Sim {
    /// [r7-sim-thread] The city as the screen has it: reads go straight to
    /// it (`Deref<Target = World>`); a write (`DerefMut`) makes it the city
    /// and sends the sim thread back to it (see `sim_thread`).
    pub world: crate::sim_thread::SimCore,
    /// The minds as they stand at `world`'s tick.
    pub minds: HybridMind,
    pub speed_index: usize,
    pub paused: bool,
    accumulator: f32,
    /// [r7-sim-thread] Ticks in the last batch shown: one tick's motion is
    /// spread over their time (`frac`).
    batch_ticks: u32,
    /// [r7-sim-thread] Pause when the clock reaches this tick (the remote
    /// `run_to`): the thread stops its batches there exactly.
    pub pause_at: Option<u64>,
    /// [r5-drive] [r7-sim-thread] The player's own car for the traffic,
    /// handed to every batch (Drive mode sets it every frame).
    pub player_car: Option<nd_sim::PlayerCar>,
    /// [r7-sim-thread] Tick on the sim thread (`ND_SIM_THREAD=0`: in the
    /// frame, as before).
    pub threaded: bool,
    /// [r7-sim-thread] Frames in a row in which something wrote the city
    /// between two `advance`s, and the write count the last one ended at.
    /// A window that takes `&mut` to the world every frame (open, not
    /// clicked) would make the thread start over every frame and the city
    /// stand still: after [`EDIT_STREAK`] such frames the ticks run in the
    /// frame, as before the thread, until the writes stop.
    pub edit_streak: u32,
    /// [r38-load] The clock stands still, paused or not: a save is being
    /// read, or a new city drawn for the first time under the loading card
    /// (`render::first_build`, its one writer).
    pub held: bool,
    edits_seen: u64,
    /// Events produced since the previous frame.
    pub events: Vec<SimEvent>,
    /// Set by load; render systems rebuild everything.
    pub full_rebuild: bool,
    /// Counts loads and new games, so state outside the sim (the remote
    /// API's follow and history) can tell the city was replaced, whoever
    /// replaced it.
    pub generation: u64,
    /// [fix/review-app] The tick this city was last saved, loaded or
    /// started at (None: never). See [`Sim::unsaved_play`].
    pub saved_tick: Option<u64>,
    /// [r23-saves] The world's write count (`SimCore::stats_edits`) when it
    /// was last saved, loaded or started: edits made while paused since
    /// then are unsaved work too ([`Sim::unsaved_work`]).
    pub saved_edits: u64,
    /// The plan's gesture count when this city started or was loaded: a
    /// city still at it, with no building and no project, is untouched.
    start_gestures: usize,
    pub ticks_last_frame: u32,
    /// Milliseconds the last frame spent ticking (the graphics throttler
    /// holds its tier when the sim, not the renderer, fills the frame).
    pub tick_ms: f32,
    /// Ticks actually run per second of sim time asked for, smoothed over
    /// about half a second: 1.0 means the sim keeps up with the chosen
    /// speed, less means the tick budget is throttling it. Shown in the HUD.
    pub effective_speed: f32,
    /// Every building's resolved style (`nd_procgen::StyleBook`): filled by
    /// the renderer as it draws, read by the inspector and the remote API so
    /// the style they name is the one on screen.
    pub styles: nd_procgen::StyleBook,
    /// [fire-scene] Every building's drawn height, filled by the renderer
    /// the same way (`fire_scene::BuildingTops`).
    pub building_tops: crate::fire_scene::BuildingTops,
    /// [r11-lot-memory] Triangles of the ghosts of buildings gone drawn on
    /// each standing building's walls, filled by the renderer as it draws
    /// (the remote `lot_memory` reports them).
    pub ghost_walls: std::collections::HashMap<nd_sim::BuildingId, u32>,
    /// [K34] Each depot's slots for its real boxes (from its drawn style,
    /// `Geometry::box_slots`), with the version they were drawn at; and a
    /// count bumped whenever they change.
    pub depot_slots: std::collections::HashMap<nd_sim::BuildingId, (u64, Vec<nd_procgen::BoxSlot>)>,
    pub depot_slots_version: u64,
    /// [r8] Each depot's painted lorry bays (from its drawn style): the
    /// middle of each bay on the ground and the way a lorry in it faces.
    pub depot_bays: std::collections::HashMap<nd_sim::BuildingId, Vec<(bevy::math::Vec3, f32)>>,
    /// [r19-port2] (Harvey F15) Each depot's painted depot bays for its own
    /// parked lorries, as `depot_bays`.
    pub depot_parks: std::collections::HashMap<nd_sim::BuildingId, Vec<(bevy::math::Vec3, f32)>>,
    /// [r19-port2] (Harvey F10/F11) The port's one-way truck road as drawn:
    /// in-gate, up to the quay, under the crane, along the quay, out-gate.
    pub depot_roads: std::collections::HashMap<nd_sim::BuildingId, Vec<bevy::math::Vec3>>,
    /// [K34] The real boxes on screen (depots and trains), for picking:
    /// record, floor centre, rotation, forty-footer.
    pub box_spots: Vec<(nd_sim::containers::BoxId, bevy::math::Vec3, bevy::math::Quat, bool)>,
    /// [r12-yards] Each home's free ground and windows as drawn
    /// (`nd_procgen::yards::spots`, on its pad), with the count it was
    /// drawn at; `yard_version` is bumped whenever one changes.
    pub yard_spots: std::collections::HashMap<nd_sim::BuildingId, (u64, std::sync::Arc<nd_procgen::yards::Spots>)>,
    pub yard_version: u64,
    /// [r12-yards] The households' things on screen, for picking and the
    /// remote API (`render/yards.rs`).
    pub yard_props: Vec<crate::render::YardProp>,
    /// [r16-crash] The last tick that panicked (contained: crash log
    /// written, the game paused): "day D hh:mm: message". Cleared when the
    /// city is replaced. `fault_seq` counts them, for the message line.
    pub fault: Option<String>,
    pub fault_seq: u64,
}

impl Sim {
    /// [r8] Where a lorry standing in a depot's bay is drawn: the bay's
    /// middle (the rig's centre), its heading and the ground there. None
    /// for a lorry not in a bay, or a bay the depot does not draw (it is
    /// then drawn where the road has it, at the kerb).
    pub fn bay_pose(&self, car: nd_sim::CarId) -> Option<(bevy::math::Vec2, f32, f32)> {
        if !self.world.traffic.cars.get(car).is_some_and(|c| c.bay) {
            return None;
        }
        // [r19-port2] Or one of a depot's own, parked in a depot bay.
        let &(at, yaw) = match self.world.lorry_bay(car) {
            Some((d, k)) => self.depot_bays.get(&d)?.get(k)?,
            None => {
                let (d, k) = self.world.lorry_park(car)?;
                self.depot_parks.get(&d)?.get(k)?
            }
        };
        Some((bevy::math::Vec2::new(at.x, at.z), yaw, at.y))
    }

    /// [r19-port2] (Harvey F10/F11) Where a lorry given a loading bay at
    /// the port is drawn while it drives the one-way truck road there
    /// (`LorryJob::arrive`): from the kerb in at the left gate, up to the
    /// quay, a stop under the crane, along the quay, down the right side
    /// and backed into its bay. None once it is in the bay, or at a depot
    /// with no road drawn.
    pub fn quay_entry_pose(&self, car: nd_sim::CarId, f: f32) -> Option<(bevy::math::Vec2, f32, f32)> {
        let w = &self.world;
        let j = w.containers.lorries.get(&car)?;
        if j.arrive <= w.clock.tick {
            return None;
        }
        let (d, k) = w.lorry_bay(car)?;
        let road = self.depot_roads.get(&d).filter(|r| r.len() >= 5)?;
        let &(bay, yaw) = self.depot_bays.get(&d)?.get(k)?;
        let left = (j.arrive - w.clock.tick) as f32 - f;
        let t = (1.0 - left / nd_sim::containers::QUAY_DRIVE_MINUTES as f32).clamp(0.0, 1.0);
        let kerb = w.traffic.cars.get(car)?.pos;
        let flat = |p: Vec3| bevy::math::Vec2::new(p.x, p.z);
        let nose = bevy::math::Vec2::new(yaw.cos(), yaw.sin());
        let b = flat(bay);
        let front = b + nose * 12.0;
        let out = closest_on(flat(road[3]), flat(road[4]), front);
        let pts = [bevy::math::Vec2::new(kerb.x, kerb.y), flat(road[0]), flat(road[1]), flat(road[2]), flat(road[3]), out, front, b];
        // A stop under the crane (point 3) a fifth of the way's time; the
        // last leg backed in (it faces the way the bay does).
        let (p, h) = along_path(&pts, t, Some(3), 0.2);
        let h = if t > 0.0 && path_leg(&pts, t, Some(3), 0.2) == pts.len() - 2 { yaw } else { h };
        Some((p, h, bay.y))
    }

    /// [r19-port2] (F10/F11) Where a lorry pulling out of its loading bay
    /// at the port is drawn while it stands out of the bay on the road's
    /// books (`hold` of `hold0` seconds left): forward out of the bay, down
    /// the right side and out at the right gate to where it stands (`at`; as far
    /// as the gate, if it waits behind that).
    pub fn quay_exit_pose(&self, d: nd_sim::BuildingId, from: (Vec3, f32), at: Option<bevy::math::Vec2>, hold: f32, hold0: f32) -> Option<(bevy::math::Vec2, f32, f32)> {
        let road = self.depot_roads.get(&d).filter(|r| r.len() >= 5)?;
        if hold0 <= 0.0 || hold <= 0.0 {
            return None;
        }
        let t = (1.0 - hold / hold0).clamp(0.0, 1.0);
        let flat = |p: Vec3| bevy::math::Vec2::new(p.x, p.z);
        let (bay, yaw) = from;
        let b = flat(bay);
        let front = b + bevy::math::Vec2::new(yaw.cos(), yaw.sin()) * 12.0;
        let out = closest_on(flat(road[3]), flat(road[4]), front);
        let gate = flat(road[4]);
        let pts = [b, front, out, gate, at.unwrap_or(gate)];
        let (p, h) = along_path(&pts, t, None, 0.0);
        Some((p, h, bay.y))
    }

    pub fn new() -> Self {
        // [r25-site] `--site <file>` or `ND_SITE` starts on a real site.
        let world = match site_switch() {
            Some((path, start)) => match std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display())).and_then(|b| Self::fresh_site_world(&b, &start)) {
                Ok(w) => {
                    info!("[r25-site] started on the site file {}", path.display());
                    w
                }
                Err(e) => {
                    error!("[r25-site] could not start on the site {}: {e}; starting on a generated map instead", path.display());
                    Self::fresh_world(nd_sim::LandscapeParams::default())
                }
            },
            None => Self::fresh_world(nd_sim::LandscapeParams::default()),
        };
        let (start, start_gestures) = (world.clock.tick, world.master.gestures.len());
        Self {
            world: crate::sim_thread::SimCore::new(world),
            minds: HybridMind::new(Box::new(MockBackend::default())),
            speed_index: DEFAULT_SPEED,
            paused: false,
            accumulator: 0.0,
            batch_ticks: 1,
            pause_at: None,
            player_car: None,
            threaded: std::env::var("ND_SIM_THREAD").map_or(true, |v| v != "0"),
            edit_streak: 0,
            held: false,
            edits_seen: 0,
            events: Vec::new(),
            full_rebuild: true,
            generation: 0,
            saved_tick: Some(start),
            saved_edits: 0,
            start_gestures,
            ticks_last_frame: 0,
            tick_ms: 0.0,
            effective_speed: 1.0,
            styles: nd_procgen::StyleBook::default(),
            building_tops: Default::default(),
            ghost_walls: Default::default(),
            depot_slots: Default::default(),
            depot_slots_version: 0,
            depot_bays: Default::default(),
            depot_parks: Default::default(),
            depot_roads: Default::default(),
            box_spots: Vec::new(),
            yard_spots: Default::default(),
            yard_version: 0,
            yard_props: Vec::new(),
            fault: None,
            fault_seq: 0,
        }
    }

    /// A new world on a landscape: the highway and the trunk line from
    /// elsewhere to elsewhere and nothing else; the player builds the rest
    /// (and joins it to the highway so people can move in).
    fn fresh_world(mut landscape: nd_sim::LandscapeParams) -> World {
        // Every new game has its highway.
        landscape.highway = true;
        let mut world = World::new(WorldConfig { landscape, ..WorldConfig::default() });
        world.economy.treasury = 60_000.0;
        world.economy.ledger = Default::default();
        world.drain_events();
        // [identity] Every new game is a game of its own, unnamed until
        // the player names it.
        world.identity = nd_sim::CityIdentity { name: String::new(), game_id: crate::saves::new_game_id() };
        world
    }

    /// [r25-site] A new world on a real site (`.hfsite` bytes): its ground
    /// and water from the site, the highway and railway routed over it.
    pub fn fresh_site_world(bytes: &[u8], start: &nd_sim::landscape::SiteStart) -> Result<World, String> {
        let land = nd_sim::landscape::Landscape::from_site(bytes, &nd_sim::landscape::SiteStart { highway: true, ..start.clone() })?;
        let mut world = World::new_on_site(WorldConfig::default(), land);
        world.economy.treasury = 60_000.0;
        world.economy.ledger = Default::default();
        world.drain_events();
        world.identity = nd_sim::CityIdentity { name: String::new(), game_id: crate::saves::new_game_id() };
        // What was done to fit the place into the game, however the city
        // was started (the switch, the remote command, the New Game screen).
        if let Some(s) = world.landscape.site_ground() {
            info!("[r25-site] new city on the real site {} ({:.1} km, offset {:.0} m east {:.0} m north, vertical scale {})", s.label, s.size_m / 1000.0, s.offset[0], s.offset[1], s.vertical_scale);
            for n in &s.notes {
                info!("[r25-site] {n}");
            }
            for d in &s.dropped {
                bevy::log::debug!("[r25-site] dropped: {d}");
            }
        }
        Ok(world)
    }

    /// [r25-site] Throw the city away and start again on a real site.
    pub fn new_game_on_site(&mut self, bytes: &[u8], start: &nd_sim::landscape::SiteStart) -> Result<(), String> {
        crate::memory::room_for("a new city on this place", crate::memory::NEW_PLACE)?;
        let world = Self::fresh_site_world(bytes, start)?;
        self.world.replace(world);
        nd_sim::MindProvider::reset(&mut self.minds);
        self.events.clear();
        self.accumulator = 0.0;
        self.batch_ticks = 1;
        self.city_replaced();
        Ok(())
    }

    /// [identity] Name the city (tidied, see `nd_sim::identity::clean_name`).
    pub fn set_city_name(&mut self, name: &str) -> String {
        crate::saves::rename_city(&mut self.world, name)
    }

    /// Throw the city away and start again on a new landscape.
    pub fn new_game(&mut self, landscape: nd_sim::LandscapeParams) {
        self.world.replace(Self::fresh_world(landscape));
        // Answers still out are about the old city's citizens.
        nd_sim::MindProvider::reset(&mut self.minds);
        self.events.clear();
        self.accumulator = 0.0;
        self.batch_ticks = 1;
        self.city_replaced();
    }

    /// Throw the city away and start again with a whole example city
    /// generated on `landscape` (`nd_procgen::citygen`): its streets, its
    /// zoning, its interchanges and a power plant, ready to grow.
    /// [r25-stories] Under a city story (`story`: `None` none asked,
    /// `Some(None)` no story), set before the city is laid so it builds in
    /// the story from the first day.
    pub fn generate_city_story(&mut self, preset: nd_procgen::citygen::CityPreset, landscape: nd_sim::LandscapeParams, story: Option<Option<nd_sim::stories::Story>>) -> (nd_procgen::citygen::CityPlan, nd_procgen::citygen::LaidCity) {
        self.new_game(landscape);
        let story = story.flatten();
        self.world.set_city_story(story);
        let seed = self.world.landscape.params.seed;
        let plan = nd_procgen::citygen::generate(preset, seed, &self.world.landscape);
        let laid = nd_procgen::citygen::lay_city(&mut self.world, &plan);
        (plan, laid)
    }

    /// The demo district is laid out blind over the centre of the map, so
    /// the hotkey only fires on an empty city; the panel button may add it to
    /// an existing one deliberately.
    pub fn can_seed_by_hotkey(&self) -> bool {
        self.world.buildings.is_empty()
    }

    /// Lay out a small grid with mixed zoning in the middle of the map,
    /// joined to the highway by a street and a pair of ramps.
    pub fn seed_demo_district(&mut self) {
        nd_sim::scenarios::demo_district(&mut self.world);
    }

    /// Fraction of the way from the last tick to the next, for interpolation.
    /// [r7-sim-thread] A batch of several ticks (the top speeds) shows its
    /// last tick's motion over the whole batch's time.
    pub fn frac(&self) -> f32 {
        if self.paused {
            1.0
        } else {
            let n = self.batch_ticks.max(1) as f32;
            ((self.accumulator + n - 1.0) / n).clamp(0.0, 1.0)
        }
    }

    /// Ticks per real second at the chosen speed: the real-time multiple
    /// over the seconds of motion one tick shows.
    pub fn speed(&self) -> f32 {
        SPEEDS[self.speed_index].1 / self.world.config.traffic_seconds_per_tick.max(0.1)
    }

    /// Advance the world `n` ticks right now, paused or not: the remote API's
    /// `step`. The events stay in `World::events` for `step_sim` to drain
    /// this frame, so renderers see them exactly as they see a normal tick.
    /// [r16-crash] False when a tick failed (the game paused, see `fault`).
    pub fn step_ticks(&mut self, n: u32) -> bool {
        if n > 0 && (self.player_car.is_some() || self.world.traffic.player.is_some()) {
            self.world.traffic.player = self.player_car.clone();
        }
        for _ in 0..n {
            if !self.tick_here() {
                return false;
            }
        }
        true
    }

    /// [r16-crash] One tick on the screen's city, here. A panic in it is
    /// contained (crash log written) and the game pauses with a message
    /// instead of closing; false then. Unlike the sim thread's, this city
    /// cannot be put back as it was: it stays as the panic left it.
    fn tick_here(&mut self) -> bool {
        let from = self.world.clock.tick;
        let (world, minds) = (&mut self.world, &mut self.minds);
        match crate::crash::contain_logged("a sim tick", || crate::sim_thread::tick_once(world, minds)) {
            Ok(()) => true,
            Err(m) => {
                self.on_fault(from, &m);
                false
            }
        }
    }

    /// [r16-crash] A tick from clock `tick` panicked with `message`:
    /// pause, and say so (the next tick from there may fail again, so the
    /// player saves or edits first; unpausing tries again).
    fn on_fault(&mut self, tick: u64, message: &str) {
        let clock = nd_sim::SimClock { tick };
        self.fault = Some(format!("day {} {}: {message}", clock.day() + 1, clock.format_hhmm()));
        self.fault_seq += 1;
        self.paused = true;
        self.pause_at = None;
        self.accumulator = 0.0;
        bevy::log::error!("the simulation failed at tick {tick} and paused: {message}");
    }

    /// Write the world as RON, atomically (see [`write_atomic`]).
    pub fn save(&mut self, path: impl AsRef<Path>) -> Result<(), String> {
        save_world(&self.world, path.as_ref())?;
        self.mark_saved();
        Ok(())
    }

    /// [r23-saves] What is on screen now is what a save holds.
    pub fn mark_saved(&mut self) {
        self.saved_tick = Some(self.world.clock.tick);
        self.saved_edits = self.world.stats_edits();
    }

    /// [r23-saves] A save of the city as it was at `tick` with `edits`
    /// writes has landed (a background save started then).
    pub fn mark_saved_as(&mut self, tick: u64, edits: u64) {
        self.saved_tick = Some(tick);
        self.saved_edits = edits;
    }

    /// [r23-saves] Anything a quit would lose: play time since the last
    /// save ([`Sim::unsaved_play`]) or an edit made since then (building
    /// while paused counts here). The autosave does not count as a save.
    /// Asked before quitting and by the timed autosave.
    pub fn unsaved_work(&self) -> bool {
        !self.untouched() && (self.unsaved_play() || self.world.stats_edits() != self.saved_edits)
    }

    /// [fix/review-app] The city has play time that no save holds: its
    /// clock has run since it was last saved, loaded or started (the
    /// autosave does not count: the next day overwrites it). The remote API
    /// asks for `confirm` before replacing such a city. Edits made while
    /// paused do not count.
    pub fn unsaved_play(&self) -> bool {
        self.saved_tick != Some(self.world.clock.tick) && !self.untouched()
    }

    /// Nothing of the player's in it: no building, no project, no gesture
    /// beyond what the city started with (an empty landscape left running
    /// at the start, say). Replacing it loses nothing.
    pub fn untouched(&self) -> bool {
        let w = &self.world;
        w.buildings.is_empty() && !w.has_project() && w.master.gestures.len() <= self.start_gestures
    }

    /// [r38-load] Put a city read by [`read_city`] on screen in place of
    /// the one running.
    pub fn take_city(&mut self, world: World, path: &Path) {
        self.world.replace(world);
        crate::crash::note_io("loaded", path);
        self.city_replaced();
        self.mark_saved();
    }

    /// A different city now runs: renderers rebuild, and anything keyed by
    /// the old world's ids starts over. The minds' pending answers name
    /// old citizens whose keys the new world reuses, so they go too (the
    /// same backend `new` starts with).
    fn city_replaced(&mut self) {
        self.full_rebuild = true;
        self.generation += 1;
        // [r25-viewdeck] The old city's drawn domes, viewers and queues.
        crate::render::forget_drawn_city();
        crate::machine_select::forget_slabs();
        // A new city starts with nothing to lose (a load sets it again).
        self.mark_saved();
        self.start_gestures = self.world.master.gestures.len();
        self.minds = HybridMind::new(Box::new(MockBackend::default()));
        self.pause_at = None;
        self.player_car = None;
        self.fault = None;
    }

    /// [r7-sim-thread] Move the game on by `dt` real seconds: what the sim
    /// thread finished is shown when the clock reaches it and the next
    /// batch asked for; edits made since the last frame go to the thread
    /// first. Returns the ticks shown this frame.
    pub fn advance(&mut self, dt: f32) -> u32 {
        let began = std::time::Instant::now();
        let edits = self.world.stats_edits();
        self.edit_streak = if edits != self.edits_seen { self.edit_streak + 1 } else { 0 };
        let ticks = if self.threaded && self.edit_streak < EDIT_STREAK { self.advance_threaded(dt) } else { None };
        let ticks = ticks.unwrap_or_else(|| self.advance_in_frame(dt));
        self.edits_seen = self.world.stats_edits();
        self.ticks_last_frame = ticks;
        self.tick_ms = began.elapsed().as_secs_f32() * 1000.0;
        // Ticks delivered against ticks asked for, as a half-second moving
        // average: single frames carry 0 or 1 tick at low speeds, so the raw
        // ratio is meaningless without smoothing.
        if !self.paused && dt > 0.0 {
            let ratio = ticks as f32 / (dt * self.speed());
            // Averaged over a few ticks' worth of time: at 1x a tick comes only
            // every few seconds, and a half-second window read as 0%.
            let tau = (3.0 / self.speed()).max(0.5);
            let k = 1.0 - (-dt / tau).exp();
            self.effective_speed += (ratio - self.effective_speed) * k;
        }
        ticks
    }

    /// The old way, and the fallback: tick here, in the frame, within
    /// [`TICK_BUDGET`].
    fn advance_in_frame(&mut self, dt: f32) -> u32 {
        let mut ticks = 0;
        if !self.paused {
            self.accumulator += dt * self.speed();
            self.batch_ticks = 1;
            let start = std::time::Instant::now();
            if self.player_car.is_some() || self.world.traffic.player.is_some() {
                self.world.traffic.player = self.player_car.clone();
            }
            while self.accumulator >= 1.0 && ticks < MAX_TICKS_PER_FRAME && !self.at_pause_tick() {
                if !self.tick_here() {
                    break;
                }
                self.accumulator -= 1.0;
                ticks += 1;
                if start.elapsed() > TICK_BUDGET {
                    break;
                }
            }
            // Drop any backlog we could not afford: the sim runs slower, the frame stays smooth.
            if self.accumulator > 2.0 {
                self.accumulator = 1.0;
            }
            self.check_pause_at();
        }
        let mut events = std::mem::take(&mut self.events);
        events.clear();
        events.extend(self.world.take_events());
        self.events = events;
        ticks
    }

    /// The clock is at `pause_at`.
    fn at_pause_tick(&self) -> bool {
        self.pause_at.is_some_and(|t| self.world.clock.tick >= t)
    }

    fn check_pause_at(&mut self) {
        if self.at_pause_tick() {
            self.paused = true;
            self.pause_at = None;
            self.accumulator = 0.0;
        }
    }

    /// Ticks to ask the thread for: enough that the batch covers the time it
    /// takes (its copy and its ticks) at this speed, with a quarter to
    /// spare; as many as fit in a batch when the thread cannot keep up.
    fn batch_target(&self) -> u32 {
        let s = &self.world.stats;
        let (copy, tick) = (s.copy_ms.max(1.0), s.tick_ms.max(0.5));
        let per_s = self.speed();
        let room = 1000.0 - 1.25 * tick * per_s;
        let n = if room < 50.0 { MAX_BATCH as f32 } else { (1.25 * copy * per_s / room).ceil() };
        (n as u32).clamp(1, MAX_BATCH)
    }

    /// The sim thread's frame (see `sim_thread`). None when the thread
    /// cannot run: tick in the frame.
    fn advance_threaded(&mut self, dt: f32) -> Option<u32> {
        self.world.poll();
        // [r16-crash] A tick on the thread panicked: the screen's city is
        // the last whole one; stop there.
        if let Some((tick, m)) = self.world.take_fault() {
            self.on_fault(tick, &m);
        }
        // The screen's own edits since the last frame, before anything is
        // handed to the thread (a copy of the world carries its events).
        let mut events = std::mem::take(&mut self.events);
        events.clear();
        events.extend(self.world.take_events());
        let mut ticks = 0;
        if !self.paused {
            self.check_pause_at();
        }
        if !self.paused {
            self.accumulator += dt * self.speed();
            if self.accumulator >= 1.0 {
                if let Some(b) = self.world.adopt() {
                    ticks = b.ticks;
                    self.minds = b.minds;
                    events.extend(b.events);
                    self.accumulator -= ticks as f32;
                    self.batch_ticks = ticks.max(1);
                    self.check_pause_at();
                }
            }
            // A backlog the thread cannot catch up: show batches as they
            // come (the sim runs slower, the frame stays smooth).
            if self.accumulator > (self.batch_target() + 2) as f32 {
                self.accumulator = 1.0;
            }
        }
        self.events = events;
        // [r5-drive] At the wheel the traffic must see the car where it is
        // now: no batch ahead, the tick is asked for when it is due.
        let want = if self.paused || (self.player_car.is_some() && self.accumulator < 1.0) {
            0
        } else {
            let n = self.batch_target();
            match self.pause_at {
                Some(t) => n.min(t.saturating_sub(self.world.clock.tick).min(MAX_BATCH as u64) as u32),
                None => n,
            }
        };
        // Flat out (the thread cannot keep up): longer batches, fewer copies.
        let budget = if self.batch_target() >= MAX_BATCH {
            let copy = std::time::Duration::from_secs_f32(self.world.stats.copy_ms.max(0.0) * 2.0 / 1000.0);
            copy.clamp(crate::sim_thread::BATCH_BUDGET, crate::sim_thread::BATCH_BUDGET_MAX)
        } else {
            crate::sim_thread::BATCH_BUDGET
        };
        if !self.world.run(&self.minds, want, budget, self.player_car.clone()) {
            self.threaded = false;
            return None;
        }
        Some(ticks)
    }
}

/// Serialise `world` to `path`, atomically.
///
/// [memory] Streamed straight into the file: a big city's save is well over
/// 100 MB, and building it as one `String` first asked for a single 256 MiB
/// block (the crash at day 10 of a 2,000-lot city).
///
/// [saves] Gzip-compressed RON (`World::write_ron_gz`): a tenth of the size
/// and of the disk writes. Loading takes either form, so older saves load.
pub fn save_world(world: &World, path: &Path) -> Result<(), String> {
    // [r16-crash] A panic while writing is a failed save (the old file is
    // left whole), not a closed game.
    crate::crash::contain_logged("writing a save", || write_atomic_with(path, |out| world.write_ron_gz(out)).map_err(|e| e.to_string())).map_err(|m| format!("the save could not be written ({m})")).and_then(|r| r)
}

/// [r25-site2] [`save_world`] for the saves the game writes by itself (the
/// rotating autosaves and the history's snapshots): on a real place the
/// site file goes once into `store` (`saves/sites`) and is left out of the
/// save (`World::write_ron_gz_apart`); about 7 MB less per save on a
/// 15.6 km place. A save the player makes stays one whole file.
pub fn save_world_apart(world: &World, path: &Path, store: &Path) -> Result<(), String> {
    crate::crash::contain_logged("writing a save", || write_atomic_with(path, |out| world.write_ron_gz_apart(out, store)).map_err(|e| e.to_string())).map_err(|m| format!("the save could not be written ({m})")).and_then(|r| r)
}

/// Copy `from` to `to` atomically (as [`write_atomic`]): the autosave's
/// second copy, written once and copied instead of serialised twice.
pub fn copy_atomic(from: &Path, to: &Path) -> std::io::Result<()> {
    write_atomic_with(to, |out| std::io::copy(&mut std::fs::File::open(from)?, out).map(|_| ()))
}

/// Write `bytes` to a temporary file beside `path`, flush it to disk, then
/// rename it over `path`: a crash or a full disk mid-write leaves the old
/// file whole instead of a truncated one. (`rename` replaces an existing
/// file on Windows too.) The temporary name ends in `.tmp`, so save
/// listings, which look for `.ron`, never show it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    write_atomic_with(path, |out| out.write_all(bytes))
}

/// [`write_atomic`] with the bytes written by `fill` into a buffered
/// writer on the temporary file, so a big save never sits whole in memory.
pub fn write_atomic_with(path: &Path, fill: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> std::io::Result<()>) -> std::io::Result<()> {
    use std::io::Write;
    // [sweep-sim] For the crash log.
    crate::crash::note_io("saving", path);
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
        fill(&mut out)?;
        out.flush()?;
        let f = out.into_inner().map_err(|e| e.into_error())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// [r38-load] Read a save, parse it and set the city up (compressed or plain
/// RON), off the frame: `ui::saves::start_load` runs it on a thread. A panic
/// in it (a damaged or hand-edited save) is the load failing.
pub fn read_city(path: &Path) -> Result<World, String> {
    crate::crash::note_io("loading", path);
    let t = std::time::Instant::now();
    let shown = path.display().to_string();
    let mut world = crate::crash::contain_logged("loading a save", || World::read_save(&shown)).map_err(|m| format!("the save could not be read ({m})")).and_then(|r| r)?;
    // [r25-site] A city on a real site carries the site file: damaged, the
    // load fails rather than showing bare ground.
    world.landscape.check_site().map_err(|e| format!("the save's real-site ground could not be read ({e})"))?;
    // [bike-parking] `ND_BIKE_PARKING=0`: bike parking off (every bike to
    // hand, no racks), for before/after comparisons.
    world.vehicles.bikes.disabled = std::env::var("ND_BIKE_PARKING").is_ok_and(|v| v == "0");
    bevy::log::info!("load: {shown} read, parsed and set up in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0);
    Ok(world)
}

pub struct SimPlugin;

impl Plugin for SimPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Sim::new())
            .configure_sets(Update, (SimSet::Input, SimSet::Step, SimSet::Sync).chain())
            .add_systems(Update, (sim_hotkeys.in_set(SimSet::Input), step_sim.in_set(SimSet::Step), show_fault.after(SimSet::Step)));
    }
}

/// [r16-crash] A tick that panicked (and paused the game) says so on the
/// message line, once.
fn show_fault(sim: Res<Sim>, mut flags: ResMut<UiFlags>, mut seen: Local<u64>) {
    if sim.fault_seq != *seen {
        *seen = sim.fault_seq;
        if let Some(f) = &sim.fault {
            flags.message = format!("The simulation hit an error and paused ({f}). Details are in saves/crash.log. Save the city, then unpause to try again.");
        }
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SimSet {
    /// Player tools mutate the world.
    Input,
    /// The world advances.
    Step,
    /// Renderers react to the new state.
    Sync,
}

/// Pause, speed and the demo seed. Hotkeys that drive the simulation itself
/// live here; the tool hotkeys live in `tools::tool_input`. Nothing fires
/// while an egui text field has the keyboard.
fn sim_hotkeys(keys: Res<ButtonInput<KeyCode>>, mut flags: ResMut<UiFlags>, mode: Res<CameraMode>, mut sim: ResMut<Sim>) {
    if flags.keyboard_captured {
        return;
    }
    // [r5-drive] At the wheel Space is the handbrake.
    if keys.just_pressed(KeyCode::Space) && *mode != CameraMode::Drive {
        sim.paused = !sim.paused;
    }
    if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
        sim.speed_index = (sim.speed_index + 1).min(SPEEDS.len() - 1);
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
        sim.speed_index = sim.speed_index.saturating_sub(1);
    }
    // Seeding is irreversible (it implements straight away), so the key only
    // works on an empty map and never from the pavement; a city with
    // buildings needs the panel button. (No modifier chord: Ctrl+Shift+G is
    // taken by the system.)
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if !ctrl && keys.just_pressed(KeyCode::KeyG) && *mode == CameraMode::Orbit {
        if sim.can_seed_by_hotkey() {
            sim.seed_demo_district();
            flags.message = "Demo district laid out around the centre".into();
        } else {
            flags.message = "The city already has buildings; use the Seed button in the panel to add the demo anyway.".into();
        }
    }
}

fn step_sim(time: Res<Time>, mut sim: ResMut<Sim>) {
    let dt = if sim.held { 0.0 } else { time.delta_secs() };
    sim.advance(dt);
}

/// [r19-port2] The point of segment `a`-`b` closest to `p`.
fn closest_on(a: bevy::math::Vec2, b: bevy::math::Vec2, p: bevy::math::Vec2) -> bevy::math::Vec2 {
    let ab = b - a;
    let l2 = ab.length_squared();
    if l2 < 1e-6 {
        return a;
    }
    a + ab * ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
}

/// [r19-port2] Arc length at which the way along `pts` stands at `t`
/// (0..1) of its time, with a stop at point `stop` taking `stop_share` of
/// the time.
fn path_s(pts: &[bevy::math::Vec2], t: f32, stop: Option<usize>, stop_share: f32) -> f32 {
    let lens: Vec<f32> = pts.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f32 = lens.iter().sum();
    let at_stop: f32 = stop.map_or(0.0, |k| lens.iter().take(k).sum());
    let share = if stop.is_some() { stop_share.clamp(0.0, 0.9) } else { 0.0 };
    // Time: driving to the stop, standing, driving on.
    let drive = 1.0 - share;
    let t_stop = if total > 0.0 { drive * at_stop / total } else { 0.0 };
    if t <= t_stop {
        t / drive * total
    } else if t <= t_stop + share {
        at_stop
    } else {
        (t - share) / drive * total
    }
}

/// [r19-port2] Which leg of `pts` the way stands on at `t`.
fn path_leg(pts: &[bevy::math::Vec2], t: f32, stop: Option<usize>, stop_share: f32) -> usize {
    let mut s = path_s(pts, t, stop, stop_share);
    for (k, w) in pts.windows(2).enumerate() {
        let l = w[0].distance(w[1]);
        if s <= l {
            return k;
        }
        s -= l;
    }
    pts.len().saturating_sub(2)
}

/// [r19-port2] Position and heading along `pts` at `t` (0..1) of the time.
fn along_path(pts: &[bevy::math::Vec2], t: f32, stop: Option<usize>, stop_share: f32) -> (bevy::math::Vec2, f32) {
    let mut s = path_s(pts, t, stop, stop_share);
    let mut last = (pts[0], 0.0);
    for w in pts.windows(2) {
        let l = w[0].distance(w[1]);
        let dir = w[1] - w[0];
        let h = if l > 1e-3 { dir.y.atan2(dir.x) } else { last.1 };
        if s <= l && l > 1e-3 {
            return (w[0] + dir * (s / l), h);
        }
        s -= l;
        last = (w[1], h);
    }
    last
}

/// [r25-site] The start-on-a-site switch: `--site <file.hfsite>` with
/// optional `--site-offset <east>,<north>` (metres from the site's centre
/// to the middle of the starting map) and `--site-scale <vertical scale>`
/// on the command line, or `ND_SITE`, `ND_SITE_OFFSET` and `ND_SITE_SCALE`
/// in the environment (the command line wins).
pub fn site_switch() -> Option<(std::path::PathBuf, nd_sim::landscape::SiteStart)> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|k| args.get(k + 1)).cloned();
    let get = |flag: &str, var: &str| arg(flag).or_else(|| std::env::var(var).ok()).filter(|v| !v.trim().is_empty());
    let path = get("--site", "ND_SITE")?;
    let mut start = nd_sim::landscape::SiteStart::default();
    if let Some(o) = get("--site-offset", "ND_SITE_OFFSET") {
        let v: Vec<f32> = o.split([',', ' ']).filter(|s| !s.is_empty()).filter_map(|s| s.trim().parse().ok()).collect();
        match v[..] {
            // [r25-site2] "nan" and "inf" parse as numbers: not offsets.
            [e, n] if !e.is_finite() || !n.is_finite() => bevy::log::error!("[r25-site] the site offset is two numbers, east,north in metres (got {o:?}): starting at the site's centre"),
            [e, n] => start.offset = [e, n],
            _ => bevy::log::error!("[r25-site] the site offset is two numbers, east,north in metres (got {o:?}): starting at the site's centre"),
        }
    }
    if let Some(s) = get("--site-scale", "ND_SITE_SCALE") {
        match s.trim().parse::<f32>() {
            Ok(v) if v.is_finite() => start.vertical_scale = v,
            _ => bevy::log::error!("[r25-site] the site's vertical scale is a number (got {s:?}): using 1"),
        }
    }
    Some((std::path::PathBuf::from(path), start))
}
