//! Saving and loading: the RON save format, and what a load rebuilds,
//! migrates and checks (`after_load`, `validate`).

use super::*;

/// [saves] Gzip's first two bytes: a compressed save starts with them, RON
/// text never does.
pub const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];

/// [saves] Whether a save's bytes are compressed.
pub fn is_compressed(bytes: &[u8]) -> bool {
    bytes.starts_with(&GZIP_MAGIC)
}

/// [saves] A save's RON text: gunzipped if compressed, else as it is. The
/// text is sized from gzip's length trailer up front, so a big save grows no
/// doubling buffers on the way.
pub fn save_text(bytes: &[u8]) -> std::io::Result<String> {
    use std::io::Read;
    if !is_compressed(bytes) {
        return String::from_utf8(bytes.to_vec()).map_err(std::io::Error::other);
    }
    // The trailer holds the length mod 2^32: a hint only, and never more
    // than RON packs into (a damaged file must not ask for gigabytes).
    let hint = bytes.len().checked_sub(4).map_or(0, |at| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize);
    let mut text = String::with_capacity(hint.min(bytes.len().saturating_mul(64)) + 1);
    // [r13-leftovers] Gzip packs repeated bytes about 1000 to 1: a crafted
    // file of a few MB must not unpack to gigabytes (a failed allocation
    // aborts the game). Real saves pack about 5 to 1.
    let limit = max_save_text(bytes.len());
    flate2::read::MultiGzDecoder::new(bytes).take(limit as u64 + 1).read_to_string(&mut text)?;
    if text.len() > limit {
        return Err(std::io::Error::other(format!("save unpacks to more than {} MB", limit >> 20)));
    }
    Ok(text)
}

/// [r13-leftovers] The most RON text a compressed save of `packed` bytes may
/// unpack to: 200 times its size (at least 64 MB, at most 2 GB).
pub fn max_save_text(packed: usize) -> usize {
    packed.saturating_mul(200).clamp(64 << 20, 2 << 30)
}

/// [r39-crash] A save's RON text, or why it cannot be a city, in words for
/// the player: an empty file, a damaged or cut-off one, a save of a newer
/// game. (A newer save used to load with all this game does not know
/// silently left out, and the next save wrote it back without.)
fn readable_text(bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("the file is empty".into());
    }
    let text = save_text(bytes).map_err(|e| damaged(&e))?;
    match save_version(&text) {
        Some(v) if v > SAVE_VERSION => Err(format!("it was saved by a newer version of the game (save version {v}; this one reads up to {SAVE_VERSION}): update the game to play it")),
        _ => Ok(text),
    }
}

/// The version a save says it was written as: the first field of its RON (a
/// save from before versions has none).
fn save_version(text: &str) -> Option<u32> {
    let rest = text.trim_start().strip_prefix('(')?.trim_start().strip_prefix("version:")?;
    rest.trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// Why a file is no save, with what the reader said (cut short: it can quote
/// the whole file).
fn damaged(e: &dyn std::fmt::Display) -> String {
    let mut why = e.to_string();
    if let Some((at, _)) = why.char_indices().nth(120) {
        why.truncate(at);
        why.push_str("...");
    }
    format!("the file is damaged, cut off or not a save ({why})")
}

thread_local! {
    /// [r25-site2] Where the load running on this thread looks for a site
    /// file kept apart from its save (`World::read_save`).
    static SITE_STORES: std::cell::RefCell<Vec<std::path::PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl World {
    /// The RON format: pretty RON, nested six deep.
    pub(super) fn ron_config() -> ron::ser::PrettyConfig {
        ron::ser::PrettyConfig::default().depth_limit(6)
    }

    /// [saves] The format of the game's save files: [`Self::ron_config`]
    /// one item a line but not indented. Indentation was half of a big
    /// city's save (124 of its 239 MB), all of it to write, compress, hold
    /// in memory while loading and parse. Indented saves load the same.
    fn save_config() -> ron::ser::PrettyConfig {
        Self::ron_config().indentor("")
    }

    /// [saves] The save file's RON ([`Self::save_config`]) as a string, as
    /// [`World::write_ron_gz`] compresses it. [`World::to_ron`] stays
    /// indented for reading by eye and for tests that cut fields out.
    pub fn to_save_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, Self::save_config())
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, Self::ron_config())
    }

    /// [r6-perf] [r7-sim-thread] A hash of the whole saved state: two runs
    /// that give the same fingerprint simulated the same city. Over the
    /// RON's sorted lines: a few maps (tourism's per-building tallies) are
    /// `HashMap`s and save in a different order every run, which says
    /// nothing about the simulation. (perf_probe's `ND_FINGERPRINT` and the
    /// remote `fingerprint` command.) Returns the hash and the RON's size,
    /// both without the renderer's own line ([r42-look] `paintwork`: a city
    /// that was drawn is the same city as one that was not).
    pub fn fingerprint(&self) -> Result<(u64, usize), ron::Error> {
        let ron = self.to_ron()?;
        let drawn = |l: &&str| l.trim_start().starts_with(crate::paintwork::FIELD);
        let len = ron.len() - ron.split_inclusive('\n').filter(drawn).map(str::len).sum::<usize>();
        let mut lines: Vec<&str> = ron.lines().filter(|l| !drawn(l)).collect();
        lines.sort_unstable();
        let mut h: u64 = crate::hash::FNV_OFFSET;
        for l in lines {
            for b in l.bytes().chain(std::iter::once(b'\n')) {
                h ^= b as u64;
                h = h.wrapping_mul(crate::hash::FNV_PRIME);
            }
        }
        Ok((h, len))
    }

    /// [memory] The save, byte for byte as [`World::to_ron`], streamed into
    /// `out` (wrap a file in a `BufWriter`). A big city's save runs past
    /// 128 MiB, and building it as one `String` first needs a single 256 MiB
    /// block when the string doubles: the "memory allocation of 268435456
    /// bytes failed" crash.
    pub fn write_ron(&self, out: impl std::io::Write) -> Result<(), ron::Error> {
        ron::Options::default().to_io_writer_pretty(out, self, Self::ron_config())
    }

    /// [saves] The save compressed: [`World::to_save_ron`]'s RON through gzip
    /// at its fastest level (a big city's 240 MB of RON comes to 40 MB,
    /// in 1.2 s against 0.8 s plain). [`World::from_save_bytes`] reads it and the plain RON alike.
    pub fn write_ron_gz(&self, out: impl std::io::Write) -> std::io::Result<()> {
        // RON writes in small pieces: buffered before the compressor, which
        // pays per call (unbuffered it took thirty times as long).
        let mut buf = std::io::BufWriter::with_capacity(1 << 20, flate2::write::GzEncoder::new(out, flate2::Compression::fast()));
        ron::Options::default().to_io_writer_pretty(&mut buf, self, Self::save_config()).map_err(std::io::Error::other)?;
        buf.into_inner().map_err(|e| e.into_error())?.finish()?.flush()
    }

    /// [r25-site2] [`World::write_ron_gz`] for the saves the game writes by
    /// itself (rotating autosaves, the history's snapshots), on a real
    /// place: the site file (3 to 7 MB, the same in every save of the game)
    /// is written once into `store` (`sites/` beside the saves) and left
    /// out of the save, which names it by its fingerprint. Loading looks
    /// for it beside the save and up to two folders above
    /// ([`World::read_save`]). A save the player makes is written whole
    /// ([`World::write_ron_gz`]): one file that can be copied anywhere.
    /// On a generated map, or if the store cannot be written, this is
    /// `write_ron_gz`.
    pub fn write_ron_gz_apart(&self, out: impl std::io::Write, store: &std::path::Path) -> std::io::Result<()> {
        let apart = self.landscape.site_ground().is_some_and(|s| !s.file_missing() && s.store_in(store).is_ok());
        if !apart {
            return self.write_ron_gz(out);
        }
        crate::landscape::site::without_site_file(|| self.write_ron_gz(out))
    }

    /// [saves] A world from a save file's bytes: gzip-compressed RON
    /// ([`World::write_ron_gz`]) or plain RON (every older save).
    pub fn from_save_bytes(bytes: &[u8]) -> Result<Self, String> {
        Self::from_save_bytes_with(bytes, &[])
    }

    /// [r25-site2] [`World::from_save_bytes`] of a save that may keep its
    /// site file apart: looked for in the folders `stores`.
    pub fn from_save_bytes_with(bytes: &[u8], stores: &[std::path::PathBuf]) -> Result<Self, String> {
        Self::from_save_text(&readable_text(bytes)?, stores)
    }

    /// The world of a save's RON, its site file looked for in `stores`.
    fn from_save_text(text: &str, stores: &[std::path::PathBuf]) -> Result<Self, String> {
        SITE_STORES.with(|s| *s.borrow_mut() = stores.to_vec());
        let w = Self::from_ron(text);
        SITE_STORES.with(|s| s.borrow_mut().clear());
        w.map_err(|e| damaged(&e))
    }

    /// [saves] [`World::from_save_bytes`] of a file. The compressed bytes
    /// are dropped before the RON is parsed, so the peak is the RON text and
    /// the world, as for a plain save.
    pub fn read_save(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let text = {
            let bytes = std::fs::read(path.as_ref()).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "there is no such file".to_string() } else { e.to_string() })?;
            readable_text(&bytes)?
        };
        // [r25-site2] An autosave or snapshot of a city on a real place
        // keeps the site file apart: in `sites/` beside the save or up to
        // two folders above it (`saves/history/<game>/` is two below).
        let mut stores = Vec::new();
        let mut dir = path.as_ref().parent();
        for _ in 0..3 {
            let Some(d) = dir else { break };
            stores.push(d.join(crate::landscape::site::SITE_STORE));
            dir = d.parent();
        }
        Self::from_save_text(&text, &stores)
    }

    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        // [r21-speed] A big save on several threads (`save_parallel`); a
        // small one, or one the fast path cannot take, the plain way.
        let mut w: World = match crate::prof!("load_parse_parallel", super::save_parallel::parse_world(text)) {
            Some(w) => w,
            None => crate::prof!("load_parse", ron::from_str(text))?,
        };
        // [r25-site2] The site file of a save written without it. Not
        // found: the ground is bare and `Landscape::check_site` says why.
        let stores = SITE_STORES.with(|s| s.borrow().clone());
        let _ = w.landscape.attach_site_file(&stores);
        crate::prof!("load_after_load", w.after_load());
        Ok(w)
    }

    /// Make a save from any earlier version safe to run: repair what does
    /// not hold together, run the migrations it needs once
    /// (`migrations::MIGRATIONS`), rebuild what is not saved
    /// (`rebuild_derived`), and lay its roads again only when the laying
    /// rules are newer than the save's. What it changed beyond the caches
    /// is in `load_report`.
    pub(super) fn after_load(&mut self) {
        // [r26-backlots] (re-review) No deck cut while loading.
        self.parcel_cut.loading = true;
        let from = self.version;
        self.load_report = Some(super::migrations::LoadReport { from_version: from, ..Default::default() });
        self.derive_settings();
        let shares = self.services.stats.coverage;
        self.repair();
        if from < SAVE_VERSION {
            self.catch_up();
        }
        // [r30-roads] A city laid by older rules keeps its ways as built
        // (`legacy_ways`), before anything is measured or laid (migration 7
        // lays the roads to give old pieces their way).
        let laid_by = self.laid_by;
        self.mark_ways_laid_by();
        self.migrate(from, super::migrations::Stage::Data);
        self.version = SAVE_VERSION;
        self.rebuild_derived();
        self.migrate(from, super::migrations::Stage::Settled);
        if from < SAVE_VERSION {
            self.settle_older();
        }
        self.refresh_on_offer();
        crate::prof!("al_recut_parcels", self.recut_parcels());
        self.relay_if_rules_changed();
        crate::prof!("al_plan_changed", self.plan_changed());
        self.events.push(SimEvent::PlanChanged);
        // [r30-roads] (PT31-29) The load that brings in today's rules lists
        // the road ends the old ring rule built elsewhere than drawn.
        if laid_by < super::migrations::LAYING_RULES {
            let kept = crate::prof!("al_ring_kept", self.ring_kept());
            if let Some(r) = self.load_report.as_mut() {
                r.ring_kept = kept;
            }
        }
        // [ledger] Every balance into its account (an older save's money
        // fields become the opening balances).
        crate::prof!("al_open_ledger", self.open_ledger());
        // [r19-fix4] (NR9) The car-light map (not saved) now, not at the
        // next hour: mode choice and car buying read it from the first tick.
        crate::prof!("al_refresh_car_light", self.refresh_car_light());
        // [r39-crash] The lots as they settled.
        crate::prof!("al_coverage_settled", self.coverage_in_step());
        // [r44-tidy] (The shares of homes covered as saved: play counts them
        // when a station, a road or a lot changes.)
        if self.loads_as_saved() {
            self.services.stats.coverage = shares;
        }
        // Why each vehicle stands (not saved), for the inspector at once.
        self.traffic.refresh_reasons();
        // [r47-cross] The barriers where the roads have them now: up to the first step they
        // stood where the save had them (one from an older version: all in the middle of the road).
        self.level_crossings.rebuild(&self.roads);
        self.parcel_cut.loading = false;
    }

    /// [r44-tidy] Whether a save of today's version is being loaded: what
    /// play has not caught up with yet is left for play to do.
    pub(in crate::world) fn loads_as_saved(&self) -> bool {
        self.parcel_cut.loading && self.load_report.as_ref().is_some_and(|r| r.from_version >= SAVE_VERSION)
    }

    /// Settings derived from the saved ones: speeds follow the time scale,
    /// the landscape's climate and a real place's weather numbers.
    fn derive_settings(&mut self) {
        self.config.derive_speeds();
        self.config.landscape = self.landscape.params.clone();
        self.weather.climate = self.landscape.params.climate;
        // [r25-site2] A site city from the first builds: which water rules
        // it was made by (before anything reads its ground).
        if self.landscape.site_ground().is_some_and(|s| s.rules < crate::landscape::site::rules_now()) {
            self.landscape.settle_site_rules();
        }
        self.weather.normals = self.landscape.site_profile();
    }

    /// What a damaged, cut or hand-edited save gets wrong, put right on
    /// every load: no reference to anything that is not there.
    fn repair(&mut self) {
        // [r13-leftovers] A land-value grid that cannot be read starts again
        // at the default: it refills on its next pass.
        if !self.land_value.sane() {
            self.land_value.set(crate::land_value::LandValue::new(self.grid_half(32.0), 32.0));
        }
        crate::prof!("al_validate", self.validate());
        // [people] Everyone belongs to a household that lists them.
        crate::prof!("al_repair_households", self.repair_households());
    }

    /// [r44-tidy] What an older build may have left out of step in ways
    /// play puts right on its own clock (at midnight, on the hour). Only for
    /// an older save: on one of today's this ran play's passes ahead of
    /// their time, and the city that was loaded was not the city saved.
    fn catch_up(&mut self) {
        crate::prof!("al_through_cars", self.repair_through_cars());
        // [r23-life] Newcomers since midnight have no birth day yet (the
        // midnight pass gives them one): from their age, children linked
        // to their parents.
        crate::prof!("al_fill_birth_days", self.fill_birth_days());
        // [r19-staff] Job titles in step with who works where (the hourly
        // pass), nobody without a job holding one.
        crate::prof!("al_staff_roles", self.staff_roles());
    }

    /// [r28-saves] Everything a load rebuilds because it is not saved (or
    /// is saved but derived from what is), in the order it depends on.
    /// Running it changes nothing the save holds.
    pub(super) fn rebuild_derived(&mut self) {
        // Ring pieces and slip roads are flagged from the network's shape.
        self.roads.classify();
        crate::prof!("al_rebuild_road_components", self.rebuild_road_components());
        crate::prof!("al_streets_relink", self.streets.relink(&self.roads, self.config.seed));
        crate::prof!("al_rebuild_ground", self.rebuild_ground());
        crate::prof!("al_traffic_rebuild", self.traffic.rebuild(&self.roads));
        // [r32-ids] (#16) The saved lane times are for these lanes, as saved.
        self.follow_lanes();
        // [r30-junctions] (migration 14) The lanes were built the old way,
        // as the saved routes number them: the cars sit on them as saved and
        // are then carried onto today's lanes by geometry: a car whose lanes
        // ahead are all still there keeps its route (renumbered); one with a
        // lane ahead at a junction now built over short pieces goes on from
        // the new lane under it, as across an edit.
        let mut off_road = Vec::new();
        let mut carried_off = Vec::new();
        if self.traffic.net.legacy_arms {
            off_road = self.traffic.reattach_cars();
            self.traffic.net.legacy_arms = false;
            let old = std::mem::take(&mut self.traffic.net.lanes);
            self.traffic.rebuild(&self.roads);
            // No junction built over short pieces: the same lanes, numbered
            // the same, and the cars stay as they are.
            let carried = if self.traffic.net.swallowed.is_empty() {
                (self.traffic.cars.len(), 0, 0)
            } else {
                let report = crate::prof!("al_carry_legacy_arms", self.traffic.carry_from(&old, true));
                let counts = (report.kept, report.rerouted, report.lost.len());
                carried_off = report.lost;
                counts
            };
            if let Some(r) = self.load_report.as_mut() {
                r.cars_carried = Some(carried);
            }
        }
        crate::prof!("al_apply_tolls", self.apply_tolls());
        crate::prof!("al_bus_lanes", self.apply_bus_lanes());
        // [events] Worn streets are rough again for the traffic.
        crate::prof!("al_apply_road_wear", self.apply_road_wear());
        crate::prof!("al_sync_park_bays", self.sync_park_bays());
        // [tools] Footbridges and push buttons on the crossings; [park-paths]
        // paths joined to the parks.
        // [r27-crossings] An older save's automatic mid-block zebras go
        // (those the player set up stay, as placed ones).
        self.remove_auto_midblock();
        crate::prof!("al_build_walk_graph", self.build_walk_graph());
        // [tools] Columns for raised roads.
        crate::prof!("al_pillars_after_load", self.pillars_after_load());
        // [r5-layered] The bays under the decks, on the ground as loaded.
        crate::prof!("al_undercroft_after_load", self.undercroft_after_load());
        off_road.extend(self.traffic.reattach_cars());
        if let Some(r) = self.load_report.as_mut() {
            r.cars_dropped = off_road.len();
        }
        for (_, car) in off_road {
            crate::prof!("al_strand_car", self.strand_car(car));
        }
        // Carried off (as `carry_traffic`): through traffic rejoins the
        // highway, anything else parks or is stranded there.
        for (id, car) in carried_off {
            if Self::is_through_car(&car) && self.services.unit_of_car(id).is_none() && self.resume_through_car(&car) {
                continue;
            }
            self.strand_car(car);
        }
        crate::prof!("al_vehicles_after_load", self.vehicles_after_load());
        // [r14-foodtrucks] Crews back in their trucks.
        crate::prof!("al_food_trucks_after_load", self.food_trucks_after_load());
        // [K34] Stored boxes seated; a save from before the box records: a
        // starting stock.
        crate::prof!("al_containers_after_load", self.containers_after_load());
        // [services] Which car is which unit's is not saved: without it the
        // first unit car to arrive after a load went unclaimed.
        self.services.by_car = self.services.units.iter().filter_map(|(id, u)| u.car.map(|c| (c, id))).collect();
        for u in self.services.units.values() {
            if let Some(c) = u.car.and_then(|c| self.traffic.cars.get_mut(c)) {
                c.unit = Some(u.kind);
            }
        }
        crate::prof!("al_refresh_legs", self.transit.refresh_legs(&self.traffic.net));
        // Riders of a train that does not list them (a save from before
        // trains were saved) are set down.
        let trains = &self.rail.trains;
        let on_trains: Vec<CitizenId> = self.citizens.iter().filter(|(id, c)| matches!(c.activity, Activity::OnTrain { train } if !trains.get(train).is_some_and(|t| t.passengers.contains(id)))).map(|(id, _)| id).collect();
        for id in on_trains {
            let pos = self.citizens[id].pos;
            self.citizens[id].transit = None;
            crate::prof!("al_strand_driver", self.strand_driver(id, pos));
        }
        crate::prof!("al_refresh_facility_cache", self.refresh_facility_cache());
        // [land] A cold pressure grid (it warms on the first hourly sample)
        // when the save's cannot be used; stale references dropped.
        if !self.estate.pressure.ready() {
            self.estate.pressure = crate::estate::Pressure::new(self.grid_half(crate::estate::PRESSURE_CELL));
        }
        // [sweep-sim] Grids that do not cover the far islands grow (cells
        // keep their place; land value refills, pressure warms again).
        crate::prof!("al_grow_grids", self.grow_grids());
        // [r44-tidy] (Play's own, every night.)
        if !self.loads_as_saved() {
            crate::prof!("al_prune_estate", self.prune_estate());
        }
        crate::prof!("al_subway_after_load", self.subway_after_load());
        // [r14-photofix] Hunger demand from the first tick after a load.
        crate::prof!("al_food_need_after_load", self.food_need_after_load());
        // [cable] Riders of a cabin that does not list them set down at a
        // station.
        crate::prof!("al_cable_after_load", self.cable_after_load());
        // [ferry-islands] The crossings (not saved), and riders whose boat
        // is gone set down where they were going.
        crate::prof!("al_refresh_ferry_links", self.refresh_ferry_links());
        crate::prof!("al_ferries_after_load", self.ferries_after_load());
        crate::prof!("al_seats_after_load", self.seats_after_load());
        // [r39-crash] What the stations cover (not saved): every home read as
        // outside every service until the first pass, up to ten ticks on (an
        // hour struck before it rolled fires and illness as if uncovered).
        crate::prof!("al_coverage", self.refresh_coverage());
        // [dirty-industry] The dirty plants read off the buildings when the
        // list is empty or stale.
        if self.dirty.is_empty() || self.dirty.iter().any(|d| !self.buildings.contains_key(d.building)) {
            crate::prof!("al_refresh_dirty", self.refresh_dirty());
        }
    }

    /// [`World::catch_up`] for what reads the caches: the ferry riders'
    /// spots on the deck, people left standing on a highway or ramp, the
    /// tenants and the economy's figures.
    fn settle_older(&mut self) {
        crate::prof!("al_rescue_stranded", self.rescue_stranded());
        crate::prof!("al_riders_onto_the_deck", self.riders_onto_the_deck());
        crate::prof!("al_sync_tenants", self.sync_tenants());
        crate::prof!("al_update_economy", self.update_economy());
    }

    /// Drop every reference to something that is not there: a hand-edited
    /// or truncated save must never index a missing building or citizen.
    pub(super) fn validate(&mut self) {
        let tick = self.clock.tick;
        // [r16-crash] The road network's own references: a node listing a
        // road piece that is not there, a piece whose end is not there (a
        // cut or edited save). Such a piece is dead; nothing else changes.
        if self.roads_need_repair() {
            let roads = &mut *self.roads;
            let (nodes, segments) = (roads.nodes.len(), roads.segments.len());
            for n in roads.nodes.iter_mut() {
                n.segments.retain(|s| (s.0 as usize) < segments);
            }
            for s in roads.segments.iter_mut() {
                if s.a.0 as usize >= nodes || s.b.0 as usize >= nodes {
                    s.alive = false;
                    s.a = crate::roads::NodeId(0);
                    s.b = crate::roads::NodeId(0);
                }
            }
        }
        // Lots and buildings must agree about who stands where.
        for l in self.lots.values_mut() {
            if l.building.is_some_and(|b| !self.buildings.contains_key(b)) {
                l.building = None;
            }
        }
        let building_ids: std::collections::HashSet<BuildingId> = self.buildings.keys().collect();
        for b in self.buildings.values_mut() {
            b.residents.retain(|c| self.citizens.contains_key(*c));
            b.workers.retain(|c| self.citizens.contains_key(*c));
            b.rail_inbound.retain(|c| building_ids.contains(&c.to));
        }
        self.rail.orders.retain(|o| building_ids.contains(&o.cargo.to));
        // [freight] Saves from before freight rode the trains kept rail
        // orders on the yard, waiting for any train to call: they are out of
        // town now, first in the queue for the next freight train.
        let mut legacy: Vec<crate::rail::RailOrder> = Vec::new();
        for (_, b) in self.buildings.iter_mut() {
            legacy.extend(std::mem::take(&mut b.rail_inbound).into_iter().map(|cargo| crate::rail::RailOrder { cargo, since: tick }));
        }
        self.rail.orders.extend(legacy);
        for f in self.facilities.values_mut() {
            if f.building.is_some_and(|b| !self.buildings.contains_key(b)) {
                f.building = None;
            }
            if f.lot.is_some_and(|l| !self.lots.contains_key(l)) {
                f.lot = None;
            }
        }
        // [people] Households and citizens must agree about who belongs where.
        for h in self.households.values_mut() {
            h.members.retain(|c| self.citizens.contains_key(*c));
            if h.home.is_some_and(|b| !self.buildings.contains_key(b)) {
                h.home = None;
            }
        }
        self.households.retain(|_, h| !h.members.is_empty());
        for b in self.buildings.values_mut() {
            b.households.retain(|h| self.households.contains_key(*h));
        }
        for c in self.citizens.values_mut() {
            if c.household.is_some_and(|h| !self.households.contains_key(h)) {
                c.household = None;
            }
        }
        // [r44-tidy] What play leaves for a while and then sees to itself
        // stays in a save of today's version: a trip to a building that has
        // just gone (`arrive`), a car in a garage pulled down
        // (`hourly_vehicles`), a rider whose vehicle has left.
        let as_saved = self.loads_as_saved();
        let buildings = &self.buildings;
        let routes = &self.transit.routes;
        for (id, c) in self.citizens.iter_mut() {
            let mut lost = false;
            for slot in [&mut c.home, &mut c.work, &mut c.inside] {
                if slot.is_some_and(|b| !buildings.contains_key(b)) {
                    *slot = None;
                    lost = true;
                }
            }
            if !as_saved && c.parked_at.is_some_and(|b| !buildings.contains_key(b)) {
                c.parked_at = None;
            }
            let trip_ok = match c.transit.map(|t| t.leg) {
                None => true,
                Some(TransitLeg::Bus { route, board, alight }) => routes.get(route).is_some_and(|r| board < r.stops.len() && alight < r.stops.len()),
                Some(TransitLeg::Rail { board, alight }) => buildings.contains_key(board) && buildings.contains_key(alight),
                Some(TransitLeg::Air { from, to }) => buildings.contains_key(from) && buildings.contains_key(to),
                Some(TransitLeg::Subway { line, board, alight }) => self.subway.lines.get(line).is_some_and(|l| l.index_of(board).is_some() && l.index_of(alight).is_some()),
                Some(TransitLeg::Taxi) => true,
                Some(TransitLeg::Ferry { board, alight }) => buildings.contains_key(board) && buildings.contains_key(alight),
                Some(TransitLeg::Cable { line, board, alight }) => self.cable.lines.get(line).is_some_and(|l| l.index_of(board).is_some() && l.index_of(alight).is_some()),
            } && (as_saved || c.transit.is_none_or(|t| buildings.contains_key(t.target)));
            if !trip_ok {
                c.transit = None;
                lost = true;
            }
            let target_gone = match &c.activity {
                Activity::Visiting(b) | Activity::Sitting { park: b, .. } => !buildings.contains_key(*b),
                Activity::Traveling { to: Some(b), .. } | Activity::Driving { to: Some(b), .. } => !as_saved && !buildings.contains_key(*b),
                // [r44-tidy] (Moved out while in, laid off at the desk: they
                // stay till they next decide.)
                Activity::AtHome => c.home.is_none() && c.inside.is_none(),
                Activity::Working => c.work.is_none() && c.inside.is_none(),
                // (A food truck's crew and a cab's fare ride with no line.)
                Activity::Riding { bus } => !as_saved && !self.traffic.cars.contains_key(*bus),
                Activity::Waiting { .. } | Activity::OnTrain { .. } => c.transit.is_none(),
                Activity::OnFerry { to, .. } => c.transit.is_none() || !buildings.contains_key(*to),
                Activity::Flying { drone } => self.air.drones.get(*drone).and_then(|d| d.aboard()) != Some(id),
                // (No such train: `subway_after_load` sets riders down.)
                Activity::OnMetro { .. } => c.transit.is_none(),
                // [cable] (Not in a cabin's list: `cable_after_load`.)
                Activity::OnCable { line, .. } => c.transit.is_none() || !self.cable.lines.contains_key(*line),
                _ => false,
            };
            if lost || target_gone {
                c.activity = Activity::Idle;
                c.inside = None;
                c.next_decision_tick = tick + 1;
            }
        }
        // Vehicles whose ends no longer exist are not deleted where they
        // stand: a lorry bound for a building that is gone drives on when
        // it gets there (`lorry_arrived` looks every building up), and a bus
        // whose line is gone lets its riders off (`validate` above already
        // set them to decide again) and heads for its depot when it reaches
        // the end of this leg. Riders who no longer exist get off where the
        // ride ends, as in play.
        for car in self.traffic.cars.values_mut() {
            if let Some(bus) = car.bus.as_mut() {
                if !routes.contains_key(bus.route) {
                    bus.passengers.clear();
                    bus.to_depot = true;
                    bus.next_stop = usize::MAX;
                }
            }
        }
        // [r44-tidy] A train on track that is not there goes, and its goods
        // are ordered again.
        let nodes = self.roads.nodes.len();
        let mut unridden = Vec::new();
        self.rail.trains.retain(|_, t| {
            t.cargo.retain(|c| building_ids.contains(&c.to));
            let there = t.poly.len() >= 2 && t.nodes.iter().all(|n| (n.0 as usize) < nodes);
            if !there {
                unridden.append(&mut t.cargo);
            }
            there
        });
        self.rail.orders.extend(unridden.into_iter().map(|cargo| crate::rail::RailOrder { cargo, since: tick }));
        let lines = &self.subway.lines;
        self.subway.trains.retain(|_, t| lines.contains_key(t.line) && t.run.poly.len() >= 2);
        self.ports.ships.retain(|_, s| s.path.len() >= 2 && building_ids.contains(&s.port));
    }

    /// [services] A car with no driver, owner, cargo or bus that no system
    /// tracks (service units, tow and garbage trucks) is through traffic.
    /// Saves from before `Errand::Through` marked it only so. (Play still
    /// leaves a few a day in a big city, r28-saves: they drive to the end of
    /// their route and are put away there, `unclaimed_arrival`.)
    fn repair_through_cars(&mut self) {
        use crate::vehicle::Errand;
        let mut tracked: std::collections::HashSet<CarId> = self.services.units.values().filter_map(|u| u.car).collect();
        tracked.extend(self.society.trash.trucks.values().filter_map(|t| t.car));
        tracked.extend(self.driving.tows.iter().map(|t| t.truck));
        let citizens = &self.citizens;
        for (id, car) in self.traffic.cars.iter_mut() {
            let legacy = car.errand == Errand::Trip && !citizens.contains_key(car.citizen) && car.cargo.is_none() && car.bus.is_none() && car.owned.is_none() && !car.siren && car.drive.gang.is_none();
            if legacy && !tracked.contains(&id) {
                car.errand = Errand::Through;
            }
        }
    }

    /// [r16-crash] The road network names a node or piece it does not have.
    fn roads_need_repair(&self) -> bool {
        let (nodes, segments) = (self.roads.nodes.len(), self.roads.segments.len());
        self.roads.nodes.iter().any(|n| n.segments.iter().any(|s| s.0 as usize >= segments)) || self.roads.segments.iter().any(|s| s.a.0 as usize >= nodes || s.b.0 as usize >= nodes)
    }
}

#[cfg(test)]
mod save_format_tests {
    use super::*;

    /// [saves] A compressed save holds the unindented RON and loads; a
    /// plain (indented, older) one loads too; a cut-off file is an error,
    /// not a panic.
    #[test]
    fn compressed_saves_round_trip() {
        let w = World::new(WorldConfig::default());
        let mut buf = Vec::new();
        w.write_ron_gz(&mut buf).unwrap();
        assert!(is_compressed(&buf));
        assert_eq!(save_text(&buf).unwrap(), w.to_save_ron().unwrap());
        assert!(buf.len() * 4 < w.to_ron().unwrap().len());
        let back = World::from_save_bytes(&buf).expect("compressed loads");
        assert_eq!(back.clock.tick, w.clock.tick);
        assert_eq!(back.lots.len(), w.lots.len());
        let plain = World::from_save_bytes(w.to_ron().unwrap().as_bytes()).expect("plain loads");
        assert_eq!(plain.to_save_ron().unwrap(), back.to_save_ron().unwrap());
        assert!(World::from_save_bytes(&buf[..buf.len() / 2]).is_err());
    }

    /// [r39-crash] What is no city says why in words: an empty file, a cut or
    /// damaged one (however long the part the reader quotes), a newer game's
    /// save (which used to load with what this game does not know left out).
    #[test]
    fn a_file_that_is_no_city_says_why() {
        let w = World::new(WorldConfig::default());
        let text = w.to_save_ron().unwrap();
        assert_eq!(save_version(&text), Some(SAVE_VERSION));
        assert_eq!((save_version("(\n config: ("), save_version("junk")), (None, None));
        let mut gz = Vec::new();
        w.write_ron_gz(&mut gz).unwrap();
        let mut bent = gz.clone();
        let mid = bent.len() / 2;
        bent[mid..mid + 40].iter_mut().for_each(|b| *b ^= 0xff);
        let half = text[..text.len() / 2].as_bytes();
        for (what, bytes) in [("cut", &gz[..mid]), ("its end missing", &gz[..gz.len() - 4]), ("bent", &bent[..]), ("plain, cut", half), ("noise", &[b'D'; 9000][..]), ("not text", &[0xff; 400][..])] {
            let e = World::from_save_bytes(bytes).unwrap_err();
            assert!(e.starts_with("the file is damaged") && e.len() < 250, "{what}: {e}");
        }
        assert_eq!(World::from_save_bytes(b"").unwrap_err(), "the file is empty");
        let newer = text.replacen(&format!("version: {SAVE_VERSION}"), &format!("version: {}", SAVE_VERSION + 1), 1);
        let e = World::from_save_bytes(newer.as_bytes()).unwrap_err();
        assert!(e.contains("newer version of the game"), "{e}");
        assert!(World::from_save_bytes(text.as_bytes()).is_ok());
    }

    /// [r13-leftovers] A save whose land-value grid cannot be read (`n: 0`,
    /// a short `values` list, `cell: 0`) loads with a fresh grid instead of
    /// panicking on the first read.
    #[test]
    fn a_broken_land_value_grid_loads_fresh() {
        let w = World::new(WorldConfig::default());
        let n = w.land_value.n;
        for bad in [0usize, 1, 2] {
            let mut b = w.clone();
            match bad {
                0 => b.land_value.n = 0,
                1 => b.land_value.values.truncate(n * n / 2),
                _ => b.land_value.cell = 0.0,
            }
            assert!(!b.land_value.sane());
            let back = World::from_ron(&b.to_save_ron().unwrap()).expect("loads");
            assert!(back.land_value.sane(), "case {bad}");
            let _ = back.land_value.at(Vec2::new(10.0, 10.0));
        }
        assert!(w.land_value.sane());
    }

    /// [r13-leftovers] A compressed save that unpacks past the limit is an
    /// error, not gigabytes of text.
    #[test]
    fn a_save_that_unpacks_too_far_is_refused() {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        let zeros = vec![b' '; 1 << 20];
        for _ in 0..80 {
            gz.write_all(&zeros).unwrap();
        }
        let buf = gz.finish().unwrap();
        assert!(max_save_text(buf.len()) < 80 << 20);
        assert!(save_text(&buf).is_err());
    }
}
