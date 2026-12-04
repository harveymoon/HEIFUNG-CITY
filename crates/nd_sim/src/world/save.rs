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
    /// remote `fingerprint` command.) Returns the hash and the RON's size.
    pub fn fingerprint(&self) -> Result<(u64, usize), ron::Error> {
        let ron = self.to_ron()?;
        let mut lines: Vec<&str> = ron.lines().collect();
        lines.sort_unstable();
        let mut h: u64 = crate::hash::FNV_OFFSET;
        for l in lines {
            for b in l.bytes().chain(std::iter::once(b'\n')) {
                h ^= b as u64;
                h = h.wrapping_mul(crate::hash::FNV_PRIME);
            }
        }
        Ok((h, ron.len()))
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
        let text = save_text(bytes).map_err(|e| e.to_string())?;
        Self::from_ron(&text).map_err(|e| e.to_string())
    }

    /// [r25-site2] [`World::from_save_bytes`] of a save that may keep its
    /// site file apart: looked for in the folders `stores`.
    pub fn from_save_bytes_with(bytes: &[u8], stores: &[std::path::PathBuf]) -> Result<Self, String> {
        let text = save_text(bytes).map_err(|e| e.to_string())?;
        SITE_STORES.with(|s| *s.borrow_mut() = stores.to_vec());
        let w = Self::from_ron(&text).map_err(|e| e.to_string());
        SITE_STORES.with(|s| s.borrow_mut().clear());
        w
    }

    /// [saves] [`World::from_save_bytes`] of a file. The compressed bytes
    /// are dropped before the RON is parsed, so the peak is the RON text and
    /// the world, as for a plain save.
    pub fn read_save(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let text = {
            let bytes = std::fs::read(path.as_ref()).map_err(|e| e.to_string())?;
            save_text(&bytes).map_err(|e| e.to_string())?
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
        SITE_STORES.with(|s| *s.borrow_mut() = stores);
        let w = Self::from_ron(&text).map_err(|e| e.to_string());
        SITE_STORES.with(|s| s.borrow_mut().clear());
        w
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

    /// Rebuild derived state that is not serialised, and make a save from
    /// any earlier version safe to run.
    pub(super) fn after_load(&mut self) {
        // [r26-backlots] (re-review) No deck cut while loading.
        self.parcel_cut.loading = true;
        self.after_load_inner();
        self.parcel_cut.loading = false;
    }

    fn after_load_inner(&mut self) {
        // [r25-commute] A save from before the trip minutes had a home
        // and job: they are for the ones each person has now.
        for c in self.citizens.values_mut() {
            let key = c.home_job_key();
            c.commute.adopt_work_key(key);
            // [r25-realmin] A save from before the stress card's commute was
            // in real minutes holds the clock minutes of the trip it shows:
            // read them as real now, not at the next midnight. (A newer save
            // matches the clock trip only by chance, and then only the card
            // text changes.)
            let clock = c.work_trip_minutes();
            let real = self.config.real_minutes_shown(clock).min(u16::MAX as u32) as u16;
            if c.stress.commute_min > 0 && c.stress.commute_min as u32 == clock.min(u16::MAX as u32) && c.stress.commute_min != real {
                c.stress.commute_min = real;
            }
        }
        // [sc-street] A save from before the scale pass: its ways keep the
        // clearance their crossings were built to (`legacy_ways`).
        if self.legacy_ways.is_none() {
            self.legacy_ways = Some(self.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { .. } | Gesture::Roundabout { .. })).map(|(id, _)| *id).collect());
        }
        // Speeds follow the time scale, so a save from before a retune
        // walks at today's pace.
        self.config.derive_speeds();
        self.config.landscape = self.landscape.params.clone();
        // [grid-weather] A save from before the climates keeps its weather
        // but learns which climate it is in.
        self.weather.climate = self.landscape.params.climate;
        // [r25-site2] A site city from the first builds: which water rules
        // it was made by (before anything reads its ground).
        if self.landscape.site_ground().is_some_and(|s| s.rules < crate::landscape::site::rules_now()) {
            self.landscape.settle_site_rules();
        }
        // [r25-site] A real place keeps its own weather numbers.
        self.weather.normals = self.landscape.site_profile();
        // [r13-leftovers] A land-value grid that cannot be read (a damaged
        // or hand-edited save) starts again at the default: it refills on
        // its next pass, where reading it as it is would panic.
        if !self.land_value.sane() {
            self.land_value.set(crate::land_value::LandValue::new(self.grid_half(32.0), 32.0));
        }
        crate::prof!("al_validate", self.validate());
        crate::prof!("al_migrate_through_cars", self.migrate_through_cars());
        // [pt-visual] Generic names that do not fit the business (F38).
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for id in ids {
            crate::prof!("al_fit_business_name", self.fit_business_name(id));
        }
        // [people] Saves from before households: one per citizen. Detected
        // per citizen (no household), so no version bump is needed.
        crate::prof!("al_migrate_households", self.migrate_households());
        // [r23-life] Saves from before birth days: one from each age.
        self.fill_birth_days();
        // [r19-staff] Saves from before job titles: every worker's role.
        crate::prof!("al_staff_roles", self.staff_roles());
        // [stories] Districts from before stories take the story their
        // dials are (or stay custom).
        self.districts.adopt_stories();
        // A parking lot the player placed before the flag existed is one of
        // the city's own: roads stop at it instead of buying it out.
        let city_lots: Vec<BuildingId> = self.vehicles.city_lots.keys().copied().collect();
        for id in city_lots {
            if let Some(b) = self.buildings.get_mut(id) {
                b.city_parking = true;
            }
        }
        self.version = SAVE_VERSION;
        // Ring pieces and slip roads are flagged from the network's shape;
        // a save from before the flags has them unset.
        self.roads.classify();
        // [r25-roadfix] (A2) The pieces of an older save's network learn
        // their road, for Bulldoze by piece.
        crate::prof!("al_fill_road_ways", self.fill_road_ways());
        crate::prof!("al_rebuild_road_components", self.rebuild_road_components());
        crate::prof!("al_streets_relink", self.streets.relink(&self.roads, self.config.seed));
        crate::prof!("al_rebuild_ground", self.rebuild_ground());
        crate::prof!("al_traffic_rebuild", self.traffic.rebuild(&self.roads));
        crate::prof!("al_apply_tolls", self.apply_tolls());
        // [events] Worn streets are rough again for the traffic.
        crate::prof!("al_apply_road_wear", self.apply_road_wear());
        // Park layouts are saved with their lots (the benches people sit on
        // must survive a load), so they are only planned again when a save
        // from before parks were serialised has park lots without one.
        // [r8-parks] And a save from before parks were planned as one
        // ground (no park key on its lots): its park lots regroup, and the
        // city renames and builds them as one park (`refresh_parks`).
        if self.lots.values().any(|l| l.land_use == LandUse::Park && l.polygon.len() >= 3 && l.park.as_ref().is_none_or(|p| p.cluster.is_none())) {
            let links: Vec<Vec2> = self.path_links.links.iter().map(|l| l.pos).collect();
            crate::park::plan_parks_wild(&mut self.lots, &self.land_value, &links, &self.parks.preserves);
            crate::nature_park::plan_nature_parks(&mut self.lots, &self.landscape);
            crate::prof!("al_plan_attraction_grounds", self.plan_attraction_grounds());
            crate::prof!("al_refresh_parks", self.refresh_parks());
        }
        crate::prof!("al_sync_park_bays", self.sync_park_bays());
        // [K10] Grounds side by side in a save from before they were joined:
        // their walks run out to the seam now (a no-op once they do).
        crate::prof!("al_join_neighbouring_grounds", self.join_neighbouring_grounds());
        // [free-placement] A save from before city ground: the lots under
        // the city's buildings leave their zones (nothing moves).
        crate::prof!("al_settle_city_ground", self.settle_city_ground(&[], false));
        // [tools] Footbridges and push buttons on the crossings; [park-paths]
        // paths joined to the parks.
        // [r27-crossings] An older save's automatic mid-block zebras go
        // (those the player set up stay, as placed ones).
        self.remove_auto_midblock();
        crate::prof!("al_build_walk_graph", self.build_walk_graph());
        // [tools] Columns for raised roads from a save without them.
        crate::prof!("al_pillars_after_load", self.pillars_after_load());
        // [r5-layered] The bays under the decks, on the ground as loaded.
        crate::prof!("al_undercroft_after_load", self.undercroft_after_load());
        for (_, car) in self.traffic.reattach_cars() {
            crate::prof!("al_strand_car", self.strand_car(car));
        }
        crate::prof!("al_vehicles_after_load", self.vehicles_after_load());
        // [r14-foodtrucks] Crews back in their trucks.
        crate::prof!("al_food_trucks_after_load", self.food_trucks_after_load());
        // [K34] A save from before the box records: a starting stock.
        crate::prof!("al_containers_after_load", self.containers_after_load());
        // [services] Which car is which unit's is not saved: without it the
        // first unit car to arrive after a load went unclaimed.
        self.services.by_car = self.services.units.iter().filter_map(|(id, u)| u.car.map(|c| (c, id))).collect();
        // [services] Docks retiered by the daily update before `is_special`
        // knew them (an older save): their jobs back.
        for b in self.buildings.values_mut() {
            if let Some(kind) = b.port.filter(|_| b.construction.is_none()) {
                b.jobs = kind.jobs();
            }
        }
        crate::prof!("al_refresh_legs", self.transit.refresh_legs(&self.traffic.net));
        let on_trains: Vec<CitizenId> = self.citizens.iter().filter(|(_, c)| matches!(c.activity, Activity::OnTrain { .. })).map(|(id, _)| id).collect();
        for id in on_trains {
            let pos = self.citizens[id].pos;
            self.citizens[id].transit = None;
            crate::prof!("al_strand_driver", self.strand_driver(id, pos));
        }
        // [ped-highway] People a save left standing on a highway or ramp
        // walk to the pavement.
        crate::prof!("al_rescue_stranded", self.rescue_stranded());
        crate::prof!("al_refresh_facility_cache", self.refresh_facility_cache());
        // [land] A save from before the land market: a cold pressure grid
        // (it warms on the first hourly sample); stale references dropped.
        if !self.estate.pressure.ready() {
            self.estate.pressure = crate::estate::Pressure::new(self.grid_half(crate::estate::PRESSURE_CELL));
        }
        // [sweep-sim] A save from before the grids covered far islands:
        // grown (cells keep their place; land value refills on its next
        // pass, pressure warms again).
        crate::prof!("al_grow_grids", self.grow_grids());
        crate::prof!("al_prune_estate", self.prune_estate());
        if self.config.social && self.social_concern.is_none() {
            self.social_concern = self.concern_of_the_week();
        }
        crate::prof!("al_subway_after_load", self.subway_after_load());
        // [r14-photofix] Hunger demand from the first tick after a load.
        crate::prof!("al_food_need_after_load", self.food_need_after_load());
        // [cable] Riders aboard a cabin (not saved) set down at a station.
        crate::prof!("al_cable_after_load", self.cable_after_load());
        // [ferry-islands] The crossings (not saved), and riders whose boat
        // (ships are not saved) is gone set down where they were going.
        crate::prof!("al_refresh_ferry_links", self.refresh_ferry_links());
        crate::prof!("al_ferries_after_load", self.ferries_after_load());
        crate::prof!("al_seats_after_load", self.seats_after_load());
        // [dirty-industry] A save from before the dirty plants were kept
        // (or a stale entry): read them off the buildings.
        if self.dirty.is_empty() || self.dirty.iter().any(|d| !self.buildings.contains_key(d.building)) {
            crate::prof!("al_refresh_dirty", self.refresh_dirty());
        }
        // [pt-growth] (F8) Civic halls are two to five storeys now (what
        // their styles draw): an older save's taller ones are cut down to
        // that, their staff kept about as they were by the grander tier's
        // staffing per floor.
        for b in self.buildings.values_mut() {
            if b.land_use == LandUse::Civic && b.is_grown() && b.service.is_none() && b.plot.tower.is_none() && b.construction.is_none() && b.floors > 5 {
                b.floors = 5;
                b.recompute_capacity();
            }
        }
        // [pt-growth] A save from before the rescaled land value reads 1.0
        // almost everywhere: recompute it now, not two hours in.
        if self.land_value.raw.is_empty() && !self.buildings.is_empty() {
            crate::prof!("al_update_land_value", self.update_land_value());
        }
        // [tenants] A save from before units: every building that can be
        // let in parts is cut into units, its business keeping all it
        // needs for its staff (nobody laid off), the rest to let.
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for id in ids {
            crate::prof!("al_plan_units", self.plan_units(id, true));
        }
        crate::prof!("al_sync_tenants", self.sync_tenants());
        crate::prof!("al_update_economy", self.update_economy());
        // A save from before named projects: number and name the one it has.
        crate::prof!("al_name_active_project", self.name_active_project());
        crate::prof!("al_recut_parcels", self.recut_parcels());
        // [r15-lots] (F1) Lots dead for their outline's crumbs come back.
        crate::prof!("al_rejudge_lots", self.rejudge_lots());
        // [waterfront] frontage on the water, for a save from before
        // [r19-nature] (and the nature parks: a save whose park lots are
        // too steep to level has them laid out and left as they lie now)
        let nature_before = self.nature_lots_now();
        crate::prof!("al_mark_shore_lots", self.mark_shore_lots());
        crate::prof!("al_nature_changed_on_load", self.nature_changed_on_load(&nature_before));
        // [r4-crossings] Roads laid by older rules are laid again from the
        // plan: a path end that cut a stub off a street, or a way passing
        // under one a metre from its junction, leaves the street whole.
        crate::prof!("al_keep_built_road_use_after_load", self.keep_built_road_use_after_load());
        crate::prof!("al_relay_roads_after_load", self.relay_roads_after_load());
        crate::prof!("al_plan_changed", self.plan_changed());
        self.events.push(SimEvent::PlanChanged);
        // [ledger] Every balance into its account (an older save's money
        // fields become the opening balances).
        crate::prof!("al_open_ledger", self.open_ledger());
        // [r19-fix4] (NR9) The car-light map (not saved) now, not at the
        // next hour: mode choice and car buying read it from the first tick.
        crate::prof!("al_refresh_car_light", self.refresh_car_light());
        // [r25-flags] (PT30-9) Riders an older game left waiting in a file
        // on the pier's very edge stand on its deck.
        self.riders_onto_the_deck();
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
        let buildings = &self.buildings;
        let routes = &self.transit.routes;
        for c in self.citizens.values_mut() {
            let mut lost = false;
            for slot in [&mut c.home, &mut c.work, &mut c.inside, &mut c.parked_at] {
                if slot.is_some_and(|b| !buildings.contains_key(b)) {
                    *slot = None;
                    lost = true;
                }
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
            } && c.transit.is_none_or(|t| buildings.contains_key(t.target));
            if !trip_ok {
                c.transit = None;
                lost = true;
            }
            let target_gone = match &c.activity {
                Activity::Visiting(b) | Activity::Sitting { park: b, .. } => !buildings.contains_key(*b),
                Activity::Traveling { to: Some(b), .. } | Activity::Driving { to: Some(b), .. } => !buildings.contains_key(*b),
                Activity::AtHome => c.home.is_none(),
                Activity::Working => c.work.is_none(),
                Activity::Waiting { .. } | Activity::Riding { .. } | Activity::OnTrain { .. } => c.transit.is_none(),
                Activity::OnFerry { to, .. } => c.transit.is_none() || !buildings.contains_key(*to),
                Activity::Flying { drone } => !self.air.drones.contains_key(*drone),
                // Trains are not saved: `subway_after_load` sets riders down.
                Activity::OnMetro { .. } => c.transit.is_none(),
                // [cable] Cabins' riders are not saved: `cable_after_load`.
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
        // the end of this leg. Riders who no longer exist get off.
        for car in self.traffic.cars.values_mut() {
            if let Some(bus) = car.bus.as_mut() {
                if !routes.contains_key(bus.route) {
                    bus.passengers.clear();
                    bus.to_depot = true;
                    bus.next_stop = usize::MAX;
                }
                bus.passengers.retain(|p| self.citizens.contains_key(*p));
            }
        }
    }

    /// [r16-crash] The road network names a node or piece it does not have.
    fn roads_need_repair(&self) -> bool {
        let (nodes, segments) = (self.roads.nodes.len(), self.roads.segments.len());
        self.roads.nodes.iter().any(|n| n.segments.iter().any(|s| s.0 as usize >= segments)) || self.roads.segments.iter().any(|s| s.a.0 as usize >= nodes || s.b.0 as usize >= nodes)
    }

    /// [services] Saves from before `Errand::Through` marked through traffic
    /// only by having no driver, owner, cargo or bus, which also matched
    /// service units, tow and garbage trucks and takeover outsiders. Those
    /// tracked by their own system are left as they are; the rest are
    /// through cars.
    pub(super) fn migrate_through_cars(&mut self) {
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
