//! [r28-saves] Save versions. Every fix-up an older save needs is one
//! numbered [`Migration`] in [`MIGRATIONS`], run once: only for a save whose
//! `version` is older than the migration's. What a load rebuilds every time
//! (caches that are not saved) is `World::rebuild_derived` (`save.rs`).
//!
//! A new fix-up is a new row at the end with the next number; `SAVE_VERSION`
//! follows the table. Tests that fake an older save set `world.version` to
//! the version before the migration they test.
//!
//! A row is only for a save format that play no longer makes. A state play
//! can still leave (a newcomer with no birth day yet, job titles out of
//! step since the hourly pass, a shop whose host has just closed) is put
//! right by play on its own clock. [r44-tidy] A load leaves it alone: a save
//! of today's version comes back as it was saved (`nd_procgen`'s
//! `tests/save_load.rs`); any older one is caught up once
//! (`World::catch_up`, `World::settle_older`).
//! `perf_probe livecheck <save> <ticks>` plays a city on with this build and
//! loads it again as every older version: a row that changes it is no
//! migration.
//!
//! Dropped eras (Harvey 2026-12-04, "drop very old save eras: yes"): the
//! oldest save still in use is the October 8 format of the committed
//! `tests/fixtures/legacy_town.ron`. Saves from before it lose these
//! fix-ups: one household per citizen made from nothing but a repair
//! (`repair_households`), looks for people saved without one, the first
//! project numbered and named, docks retiered by an old daily update, and
//! the lenient first rebuild of a save from before lots were cut from parcels.

use super::*;

/// When a migration runs in the load (`World::after_load`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Stage {
    /// On the saved data, before the caches are rebuilt.
    Data,
    /// After the caches are rebuilt (it reads them: ports, the land value
    /// inputs, lot footprints), before the economy settles.
    Settled,
}

/// One save fix-up: runs on a save whose version is below `version`.
pub(super) struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub stage: Stage,
    pub run: fn(&mut World),
}

/// Every save fix-up, oldest first. Versions rise by one per row.
pub(super) const MIGRATIONS: &[Migration] = &[
    Migration { version: 2, name: "commute trip keys and real minutes", stage: Stage::Data, run: World::migrate_commute_minutes },
    Migration { version: 3, name: "legacy ways keep their old clearance", stage: Stage::Data, run: World::migrate_legacy_ways },
    Migration { version: 4, name: "business names that fit their trade", stage: Stage::Data, run: World::migrate_business_names },
    Migration { version: 5, name: "district stories", stage: Stage::Data, run: World::migrate_district_stories },
    Migration { version: 6, name: "player car parks are the city's", stage: Stage::Data, run: World::migrate_city_parking },
    Migration { version: 7, name: "road pieces learn their road", stage: Stage::Data, run: World::fill_road_ways },
    Migration { version: 8, name: "parks planned as one ground", stage: Stage::Data, run: World::migrate_park_grounds },
    Migration { version: 9, name: "neighbouring grounds joined", stage: Stage::Data, run: World::join_neighbouring_grounds },
    Migration { version: 10, name: "city ground under city buildings", stage: Stage::Data, run: World::migrate_city_ground },
    Migration { version: 11, name: "civic halls at most five storeys", stage: Stage::Settled, run: World::migrate_civic_floors },
    Migration { version: 12, name: "rescaled land value", stage: Stage::Settled, run: World::migrate_land_value },
    Migration { version: 13, name: "buildings cut into units", stage: Stage::Settled, run: World::migrate_units },
    Migration { version: 14, name: "real-site lakes that are a river's water", stage: Stage::Data, run: World::migrate_river_lakes },
    Migration { version: 15, name: "real-site lots keep their waterfront", stage: Stage::Data, run: World::migrate_stair_lots },
    Migration { version: 16, name: "cars carried onto junctions built over short pieces", stage: Stage::Data, run: World::migrate_swallowed_arms },
    Migration { version: 17, name: "legacy ways keyed by laying rules", stage: Stage::Data, run: World::migrate_legacy_ways_keyed },
    // [r34-builders] (lane block 26-29, renumbered 18-19 at merge)
    Migration { version: 18, name: "contractors' crews on their books, one crew a site", stage: Stage::Data, run: World::migrate_contractor_crews },
    Migration { version: 19, name: "clean-ups dug in working hours", stage: Stage::Data, run: World::migrate_cleanup_hours },
    // [r35-burn] (lane block 20-23)
    Migration { version: 20, name: "burnt and felled ground in one store", stage: Stage::Data, run: World::migrate_lost_trees },
    // [r37-wild]
    Migration { version: 21, name: "visitor sites keep one book", stage: Stage::Data, run: World::migrate_site_books },
    // [r37-merge]
    Migration { version: 22, name: "campus students study", stage: Stage::Settled, run: World::migrate_campus_students },
    Migration { version: 23, name: "siren cars are the emergency services'", stage: Stage::Data, run: World::migrate_siren_roles },
    // [r38-traffic]
    Migration { version: 24, name: "malls count the bays drawn", stage: Stage::Settled, run: World::migrate_mall_bays },
    Migration { version: 25, name: "one store of junction settings", stage: Stage::Data, run: World::migrate_junction_settings },
    // [r39-hunt]
    Migration { version: 26, name: "visitors counted again", stage: Stage::Data, run: World::migrate_visitor_counts },
    Migration { version: 27, name: "staff lists name who works there", stage: Stage::Data, run: World::migrate_staff_lists },
    Migration { version: 28, name: "cab companies have posts", stage: Stage::Data, run: World::migrate_cab_posts },
    // [r41-rail]
    Migration { version: 29, name: "main line doubled in place", stage: Stage::Settled, run: World::migrate_double_track },
    // [r42-density] (easy to renumber: nothing else names the number)
    Migration { version: 30, name: "posts from floor area", stage: Stage::Settled, run: World::migrate_posts },
    // [r42-hkbugs]
    Migration { version: 31, name: "shops with an office's name", stage: Stage::Data, run: World::migrate_business_names },
];

/// The newest migration's version: what a save is written as.
pub const LATEST: u32 = {
    let mut v = 1;
    let mut i = 0;
    while i < MIGRATIONS.len() {
        if MIGRATIONS[i].version > v {
            v = MIGRATIONS[i].version;
        }
        i += 1;
    }
    v
};

/// [r28-saves] The version of the rules that lay a city's roads and judge
/// its lots (`lay_roads`, `make_lot`, the shore marks). A save records the
/// version it was laid by (`World::laid_by`); a load lays the roads again
/// and judges the lots again only when this is newer. Bump it with any
/// change to the laying that changes what an existing plan lays (the guard
/// test `the_laying_rules_version_follows_the_laying` fails until you do).
/// - 2 [r30-roads] (PT31-29, flag 31) A ring moves onto its joins only the
///   ends of the roads that meet it: the end of a road passing the ring by
///   (another level) that lay on its circle was moved to the ring's nearest
///   join, however far. And a deck is measured as drawn (a raised one-way
///   street set to Mixed has its pavements). A way laid before keeps both
///   until redrawn (`World::legacy_ways`, `plan::RULES_R30`).
/// - 3 [r47-small] Two ways cross where their lines do, and neither bends for it
///   (`RoadNetwork::line_with_crossings`).
pub const LAYING_RULES: u32 = 3;

/// [r28-saves] What a load changed beyond rebuilding caches: the save's
/// version, the migrations it ran and, when the laying rules were newer
/// than the save's, what laying the roads again did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadReport {
    pub from_version: u32,
    pub migrations: Vec<&'static str>,
    pub relay: Option<RelayReport>,
    /// [r30-junctions] Vehicles a load took off the road because their
    /// saved route named lanes the network no longer has.
    pub cars_dropped: usize,
    /// [r30-junctions] Migration 16 (`migrate_swallowed_arms`): vehicles
    /// carried from the old lanes onto the new, as (kept as they were, on a
    /// new lane or route, taken off the road).
    pub cars_carried: Option<(usize, usize, usize)>,
    /// [r30-roads] (PT31-29) Road ends the old ring rule built elsewhere
    /// than drawn, kept as built (Harvey 2026-12-06: "keep + list them").
    pub ring_kept: Vec<super::plan::RingKept>,
}

/// [r28-saves] What laying a city's roads again by today's rules does (or
/// did): road pieces, lots and buildings before and after, the buildings
/// that came down and the money it cost. `World::relay_dry_run` works it
/// out on a copy; a load whose laying rules changed keeps it in
/// `World::load_report`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelayReport {
    pub laid_by: u32,
    pub relaid: bool,
    pub pieces: (usize, usize),
    pub lots: (usize, usize),
    pub buildings: (usize, usize),
    /// Buildings gone: id, name and the centre of the lot they stood on.
    pub demolished: Vec<(BuildingId, String, Vec2)>,
    pub treasury: (f64, f64),
}

impl RelayReport {
    /// One line for a log or a load message.
    pub fn line(&self) -> String {
        if !self.relaid {
            return format!("laying rules {} -> {LAYING_RULES}: roads unchanged", self.laid_by);
        }
        let names: Vec<&str> = self.demolished.iter().take(5).map(|(_, n, _)| n.as_str()).collect();
        format!(
            "laying rules {} -> {LAYING_RULES}: roads laid again ({} -> {} pieces), lots {} -> {}, {} building(s) demolished{}{}, treasury {:+.0}",
            self.laid_by,
            self.pieces.0,
            self.pieces.1,
            self.lots.0,
            self.lots.1,
            self.demolished.len(),
            if names.is_empty() { "" } else { ": " },
            names.join(", "),
            self.treasury.1 - self.treasury.0
        )
    }
}

impl World {
    /// Run the migrations of `stage` that a save of `from` needs, in order;
    /// their names go into the load report.
    pub(super) fn migrate(&mut self, from: u32, stage: Stage) {
        for m in MIGRATIONS.iter().filter(|m| m.stage == stage && m.version > from) {
            crate::prof!(m.name, (m.run)(self));
            if let Some(r) = self.load_report.as_mut() {
                r.migrations.push(m.name);
            }
        }
    }

    /// [r25-commute] A save from before the trip minutes had a home and job:
    /// they are for the ones each person has now. [r25-realmin] One from
    /// before the stress card's commute was in real minutes holds the clock
    /// minutes of the trip it shows: read as real now.
    fn migrate_commute_minutes(&mut self) {
        for c in self.citizens.values_mut() {
            let key = c.home_job_key();
            c.commute.adopt_work_key(key);
            let clock = c.work_trip_minutes();
            let real = self.config.real_minutes_shown(clock).min(u16::MAX as u32) as u16;
            if c.stress.commute_min > 0 && c.stress.commute_min as u32 == clock.min(u16::MAX as u32) && c.stress.commute_min != real {
                c.stress.commute_min = real;
            }
        }
    }

    /// [sc-street] A save from before the scale pass: its ways keep the
    /// clearance their crossings were built to (`legacy_ways`). [r30-roads]
    /// Done before the migrations now, by `World::mark_ways_laid_by` (such
    /// a save is laid by older rules: its built ways are put in as laid by
    /// rules 0); the row stays so the versions keep their numbers.
    fn migrate_legacy_ways(&mut self) {}

    /// [r30-roads] `legacy_ways` is saved as a map of way to the laying
    /// rules it was laid by (it was a set): nothing to change on the data
    /// (`LaidBy` reads both), the row raises the save version so that an
    /// older build refuses a save in the new format cleanly.
    fn migrate_legacy_ways_keyed(&mut self) {}

    /// [pt-visual] Generic names that do not fit the business (F38).
    /// [r42-hkbugs] Run again (row 31) for the shops carrying the name of
    /// the office they were (B7).
    fn migrate_business_names(&mut self) {
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for id in ids {
            self.fit_business_name(id);
        }
    }

    /// [stories] Districts from before stories take the story their dials
    /// are (or stay custom); stories whose looks changed since, their looks.
    fn migrate_district_stories(&mut self) {
        self.districts.adopt_stories();
    }

    /// A parking lot the player placed before the flag existed is one of
    /// the city's own: roads stop at it instead of buying it out.
    fn migrate_city_parking(&mut self) {
        let city_lots: Vec<BuildingId> = self.vehicles.city_lots.keys().copied().collect();
        for id in city_lots {
            if let Some(b) = self.buildings.get_mut(id) {
                b.city_parking = true;
            }
        }
    }

    /// Park layouts are saved with their lots; a save from before parks
    /// were serialised has park lots without one, and [r8-parks] one from
    /// before parks were planned as one ground has no park key on its lots:
    /// its park lots regroup and the city renames and builds them as one.
    fn migrate_park_grounds(&mut self) {
        if self.lots.values().any(|l| l.land_use == LandUse::Park && l.polygon.len() >= 3 && l.park.as_ref().is_none_or(|p| p.cluster.is_none())) {
            self.plan_park_grounds();
            self.refresh_parks();
        }
    }

    /// [free-placement] A save from before city ground: the lots under the
    /// city's buildings leave their zones (nothing moves).
    fn migrate_city_ground(&mut self) {
        self.settle_city_ground(&[], false);
    }

    /// [r34-builders] Contractors from before the labour market: their crews
    /// on the books are the staff they have (and the labourers an r31 site
    /// past their crews hired at its gate, who join them: one crew a site,
    /// no site hires labourers when a firm in town builds it), enough for
    /// every site they have on, at most `MAX_CREWS`.
    fn migrate_contractor_crews(&mut self) {
        let mut sites: BTreeMap<BuildingId, Vec<BuildingId>> = BTreeMap::new();
        for (id, b) in self.buildings.iter() {
            if let Some(y) = b.construction.as_ref().and_then(|c| c.contract.as_ref()).and_then(|k| k.local()) {
                sites.entry(y).or_default().push(id);
            }
        }
        let yards: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.business().is_some_and(|z| z.kind == BusinessKind::Contractor && z.crews == 0)).map(|(id, _)| id).collect();
        for y in yards {
            let mine = sites.remove(&y).unwrap_or_default();
            let mut hands: Vec<CitizenId> = Vec::new();
            for s in &mine {
                hands.extend(std::mem::take(&mut self.buildings[*s].workers));
                self.buildings[*s].recompute_capacity();
            }
            let staff = self.buildings[y].workers.len() + hands.len();
            let crews = (staff.div_ceil(crate::builders::CREW_SIZE as usize) as u16).max(mine.len() as u16).clamp(1, crate::builders::MAX_CREWS);
            if let Some(z) = self.buildings[y].business_mut() {
                z.crews = crews;
            }
            self.buildings[y].recompute_capacity();
            for c in hands {
                if self.citizens.get(c).is_none_or(|c| c.work.is_none()) {
                    continue;
                }
                if self.buildings[y].workers.len() < self.buildings[y].jobs as usize {
                    self.citizens[c].work = Some(y);
                    self.buildings[y].workers.push(c);
                    self.builders.trade.insert(c);
                } else {
                    self.citizens[c].work = None;
                    self.citizens[c].income = GIG_INCOME;
                }
            }
            for c in self.buildings[y].workers.clone() {
                self.builders.trade.insert(c);
            }
        }
    }

    /// [r35-burn] Round 34 saved lost trees twice: r34-trees' discs
    /// (`vegetation.clearings`) and r34-wild's burnt cells (`wild.burnt`).
    /// Both move into the one grid (`crate::vegetation::Vegetation`).
    fn migrate_lost_trees(&mut self) {
        let burnt = std::mem::take(&mut self.wild.legacy_burnt);
        self.vegetation.take_legacy(burnt);
    }

    /// [r38-traffic] (refactor Step 8.6) The player's lane rules into the
    /// junctions' settings (`Traffic::junctions`).
    fn migrate_junction_settings(&mut self) {
        let lost = self.traffic.take_legacy_lanes(&self.roads);
        if lost > 0 {
            eprintln!("load: {lost} lane setting(s) name a street that is not there any more: dropped");
        }
    }

    /// [r37-wild] (item 57) The National Parks' and campgrounds' books from
    /// before the one visitor-site book (`attractions::SiteBook`).
    fn migrate_site_books(&mut self) {
        for p in self.wild.parks.values_mut() {
            p.take_legacy_book();
        }
        for c in self.wild.campgrounds.values_mut() {
            c.take_legacy_book();
        }
    }

    /// [r37-merge] A campus roll from before one student status (audit #7):
    /// the campus enrolled 18-24s by its own hash, nearly all of them with
    /// a job and no `studies_until`, so the first midnight dropped them all
    /// (big82's roll 320 -> 8 in a day). Those of study age (under
    /// `life::STUDY_UNTIL`) study now, as one who comes of age studying
    /// does: `studies_until` set, the job given up, part-time pay. Older
    /// ones on the roll have finished and leave it at the next midnight.
    fn migrate_campus_students(&mut self) {
        let mut on_roll: Vec<(CitizenId, String)> = self.corps.campuses.iter().flat_map(|k| {
            let name = self.buildings.get(k.building).map(|b| b.name.clone()).unwrap_or_default();
            k.students.iter().map(move |s| (*s, name.clone()))
        }).collect();
        on_roll.sort_by_key(|s| s.0);
        on_roll.dedup_by_key(|s| s.0);
        let tick = self.clock.tick;
        for (id, campus) in on_roll {
            let Some(c) = self.citizens.get_mut(id) else { continue };
            if c.stage() != crate::citizens::LifeStage::Adult || c.age >= crate::life::STUDY_UNTIL || c.is_student() {
                continue;
            }
            c.studies_until = crate::life::STUDY_UNTIL;
            if let Some(w) = c.work {
                self.leave_job(id, w, None);
            }
            let c = &mut self.citizens[id];
            c.income = crate::economy::GIG_INCOME * crate::life::STUDY_PAY;
            c.remember(tick, format!("Studying full time at {campus} now."));
        }
    }

    /// [r39-hunt] (BH-1) Lunch guests were counted in and never out, so a
    /// cafe filled up with nobody in it and turned everyone away: who is
    /// there is counted again from the people themselves.
    fn migrate_visitor_counts(&mut self) {
        for b in self.buildings.values_mut() {
            b.clear_visitors();
        }
        for c in self.citizens.values() {
            if let Activity::Visiting(at) | Activity::Sitting { park: at, .. } = c.activity {
                if let Some(b) = self.buildings.get_mut(at) {
                    b.enter_visit();
                }
            }
        }
    }

    /// [r39-hunt] (BH-10) A recount took a cab company's posts away (its
    /// yard has no floors); its drivers stayed on without one.
    fn migrate_cab_posts(&mut self) {
        for b in self.buildings.values_mut() {
            if b.business().is_some_and(|z| z.kind == crate::market::BusinessKind::TaxiCompany) {
                b.recompute_capacity();
            }
        }
    }

    /// [r39-hunt] (BH-5) Job moves of before r33 left people on the staff
    /// list of the place they had left (52 places in Harvey's island city):
    /// it counted as a filled post for good.
    fn migrate_staff_lists(&mut self) {
        let citizens = &self.citizens;
        for (id, b) in self.buildings.iter_mut() {
            b.workers.retain(|c| citizens.get(*c).is_some_and(|x| x.work == Some(id)));
        }
    }

    /// [r37-merge] A unit on a call saved before vehicles carried their role
    /// (r33) has its siren on and no role: it is the emergency services'
    /// (`VehicleRole::Emergency`, as `World::vehicle_role` reads it), so it
    /// keeps the tracks it could take when `Car::offroad` still asked the
    /// siren (audit #18: the role and the body are the one rule now).
    fn migrate_siren_roles(&mut self) {
        for c in self.traffic.cars.values_mut().filter(|c| c.siren && c.role.is_unset()) {
            c.role = crate::vehicle::VehicleRole::Emergency;
        }
    }

    /// [r34-builders] A clean-up from before: dug round the clock, its hours
    /// were the day's 24; the rest of its dig is in working hours now.
    fn migrate_cleanup_hours(&mut self) {
        for j in &mut self.cleanups {
            let left = j.hours.saturating_sub(j.done) as f32;
            j.hours = j.done + (left * crate::clock::WORK_HOURS_PER_DAY / 24.0).ceil() as u32;
        }
    }

    /// [pt-growth] (F8) Civic halls are two to five storeys (what their
    /// styles draw): an older save's taller ones are cut down to that,
    /// their staff kept about as they were.
    fn migrate_civic_floors(&mut self) {
        for b in self.buildings.values_mut() {
            if b.land_use == LandUse::Civic && b.is_grown() && b.service.is_none() && b.plot.tower.is_none() && b.construction.is_none() && b.floors > 5 {
                b.floors = 5;
                b.recompute_capacity();
            }
        }
    }

    /// [pt-growth] A save from before the rescaled land value reads 1.0
    /// almost everywhere: computed now, not two hours in.
    fn migrate_land_value(&mut self) {
        if self.land_value.raw.is_empty() && !self.buildings.is_empty() {
            self.update_land_value();
        }
    }

    /// [r30-junctions] (PT31-31) Junctions whose arms run on as short
    /// pieces are built over them now (`LaneNetwork::swallow_short_arms`),
    /// which numbers the lanes differently. The cars of an older save hold
    /// routes as lane numbers on the network as it was built then, so the
    /// load first builds the lanes the old way (`legacy_arms`), seats the
    /// cars on them as saved, and then carries them onto today's lanes by
    /// geometry, as across a road edit (`World::rebuild_derived`). Before,
    /// the new numbering was used straight away and every car with a lane
    /// number past the new count was taken off the road (405 of 909 in
    /// Harvey's DC2).
    fn migrate_swallowed_arms(&mut self) {
        self.traffic.net.legacy_arms = true;
    }

    /// [tenants] A save from before units: every building that can be let
    /// in parts is cut into units, its business keeping all it needs for
    /// its staff (nobody laid off), the rest to let.
    fn migrate_units(&mut self) {
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for id in ids {
            self.plan_units(id, true);
        }
    }

    /// [r42-density] A city from before posts went by floor area keeps the
    /// posts it has: each business runs one on the floor area it did
    /// (`Building::post_m2`, `Unit::post_m2`), and fills its floors from
    /// there (`World::open_posts`).
    fn migrate_posts(&mut self) {
        let ids: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| !b.is_tenant()).map(|(id, _)| id).collect();
        for id in ids {
            self.measure_ground(id);
            let b = &mut self.buildings[id];
            for u in b.units.iter_mut().filter(|u| !u.vacant() && u.jobs > 0) {
                u.post_m2 = u.area / u.jobs as f32;
            }
            let own = b.jobs.saturating_sub(b.back_jobs);
            if b.operating() && !b.is_special() && b.units.is_empty() && own > 0 && b.land_use != LandUse::Park {
                b.post_m2 = b.floor_area() / own as f32;
            }
        }
        self.economy.posts_room = self.desks_room();
    }

    /// [r30-water] (PT31-20) A city on a real site from before rules 3: a
    /// lake that a river runs into and that runs off the site (the tidal
    /// Potomac on Harvey's DC map) is river water, so ships reach it
    /// (`Landscape::upgrade_site_water`). Nothing built moves: the
    /// waterline is the same, only what the water is changes.
    fn migrate_river_lakes(&mut self) {
        if let Some(what) = self.landscape.upgrade_site_water() {
            eprintln!("load: {what}");
        }
    }

    /// [r30-water] A city on a real site from before the smooth waterline:
    /// its lots were cut against the stair-stepped outlines, so their
    /// frontage on the water keeps being judged by those
    /// (`ShoreState::stair_lots`, `mark_shore_lots`); only lots cut since
    /// are judged by the smooth line.
    fn migrate_stair_lots(&mut self) {
        if self.landscape.site_ground().is_some() {
            self.shore.stair_lots = self.lots.keys().collect();
        }
    }

    /// [r41-rail] (Harvey 2026-12-18: "Double track") A city from before
    /// double track: its main line (every rail drawing along the trunk)
    /// gets its second track in place, and the roads are laid again. The
    /// second track takes the single track's verge (`roads::RAIL_CORRIDOR`),
    /// so no lot, building or road moves; yards, stations, branches and
    /// level crossings stay where they were (stations on it get their
    /// platform along the near track, and one along the far track where
    /// there is room). What it did is logged.
    fn migrate_double_track(&mut self) {
        let ids: Vec<GestureId> = self
            .master
            .gestures
            .iter()
            .filter(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Rail, lanes_fwd: 0, .. }) && g.road_polyline().iter().all(|p| self.on_trunk(*p)))
            .map(|(id, _)| *id)
            .collect();
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            if let Some(Gesture::Road { lanes_fwd, lanes_bwd, .. }) = self.master.gestures.get_mut(id) {
                (*lanes_fwd, *lanes_bwd) = (1, 1);
            }
        }
        // The built pieces doubled where they lie: the second track fits
        // the corridor the single one had (`roads::RAIL_CORRIDOR`), so no
        // lot, building or road moves and nothing is laid again (laying a
        // city again can take buildings: DC2's camp save lost 348).
        let pieces: Vec<usize> = (0..self.roads.segments.len())
            .filter(|&i| {
                let s = &self.roads.segments[i];
                s.alive && s.is_rail() && s.lanes_fwd == 0 && self.on_trunk(self.roads.node(s.a).pos) && self.on_trunk(self.roads.node(s.b).pos)
            })
            .collect();
        let roads = &mut *self.roads;
        for &i in &pieces {
            (roads.segments[i].lanes_fwd, roads.segments[i].lanes_bwd) = (1, 1);
        }
        // A short run of single track in the line itself (drawn on its own,
        // off the main line's drawing: DC2 has 31 m) is doubled with it, so
        // trains each way never meet on it: a chain of single pieces through
        // plain joints (two rail pieces) with the double line at both ends.
        let inline = double_inline_single_runs(roads);
        roads.version += 1;
        if !inline.is_empty() {
            // Their drawings too, so a relay from the plan lays them double
            // again: every single rail way whose pieces all lie in the
            // doubled line (the trunk's, or these). (A way that ran on
            // past them is logged and left single.)
            let doubled: std::collections::BTreeSet<usize> = pieces.iter().chain(inline.iter()).copied().collect();
            let ways: std::collections::BTreeSet<u64> = inline.iter().filter_map(|&i| roads.segments[i].way).collect();
            let mut more = Vec::new();
            for way in ways {
                let mine: Vec<usize> = (0..roads.segments.len()).filter(|&i| roads.segments[i].alive && roads.segments[i].way == Some(way)).collect();
                let all_in = mine.iter().all(|i| doubled.contains(i));
                let id = GestureId(way);
                let single = matches!(self.master.gestures.get(&id), Some(Gesture::Road { kind: RoadKind::Rail, lanes_fwd: 0, .. }));
                if all_in && single {
                    more.push(id);
                }
            }
            for id in &more {
                if let Some(Gesture::Road { lanes_fwd, lanes_bwd, .. }) = self.master.gestures.get_mut(id) {
                    (*lanes_fwd, *lanes_bwd) = (1, 1);
                }
            }
            // (On DC2 the 4 pieces, 31 m, are the main line's own drawing's,
            // just off the site's trunk line: that drawing is double above.)
            eprintln!("load: {} piece(s) of single track in the main line doubled with it ({} more drawing(s) doubled)", inline.len(), more.len());
        }
        self.refresh_rail_links();
        // [r42-bridges] Its bridges carry two tracks.
        self.refresh_bridge_widths();
        let km: f32 = ids.iter().filter_map(|id| self.master.gestures.get(id)).map(|g| crate::geom::path_length(&g.road_polyline())).sum::<f32>() / 1000.0;
        eprintln!("load: main line doubled in place: {} drawing(s), {km:.1} km, {} piece(s); no lot, building or road moved", ids.len(), pieces.len());
    }

    /// [r28-saves] A save laid by older rules than [`LAYING_RULES`]: its
    /// lots judged again, its shore marked again, and its roads laid again
    /// from the plan (`relay_roads_after_load`), with a report of what that
    /// did. A save laid by today's rules keeps its roads and lots as saved;
    /// only a car-only setting its built pieces never took goes back to
    /// Mixed (`keep_built_road_use_after_load`, a repair on every load: the
    /// play bugs that left such settings are not shown gone).
    pub(super) fn relay_if_rules_changed(&mut self) {
        if self.laid_by >= LAYING_RULES {
            crate::prof!("al_keep_built_road_use_after_load", self.keep_built_road_use_after_load());
            return;
        }
        // [r15-lots] (F1) Lots dead for their outline's crumbs come back.
        crate::prof!("al_rejudge_lots", self.rejudge_lots());
        // [waterfront] frontage on the water; [r19-nature] the nature parks
        // (a save whose park lots are too steep to level has them laid out
        // and left as they lie now).
        let nature_before = self.nature_lots_now();
        crate::prof!("al_mark_shore_lots", self.mark_shore_lots());
        crate::prof!("al_nature_changed_on_load", self.nature_changed_on_load(&nature_before));
        // [r4-crossings] Roads laid by older rules are laid again from the
        // plan; [r25-flags] built car-only streets that lots front first
        // open again.
        let before = self.relay_counts();
        crate::prof!("al_keep_built_road_use_after_load", self.keep_built_road_use_after_load());
        let relaid = crate::prof!("al_relay_roads_after_load", self.relay_roads_after_load());
        let report = self.relay_report(before, relaid);
        if let Some(r) = self.load_report.as_mut() {
            r.relay = Some(report);
        }
        self.laid_by = LAYING_RULES;
    }

    /// The counts a relay report compares.
    fn relay_counts(&self) -> (usize, usize, Vec<(BuildingId, String, Vec2)>, f64) {
        let pieces = self.roads.segments.iter().filter(|s| s.alive).count();
        let buildings = self.buildings.iter().map(|(id, b)| (id, b.name.clone(), self.lots.get(b.lot).map_or(Vec2::ZERO, |l| l.center))).collect();
        (pieces, self.lots.len(), buildings, self.economy.treasury as f64)
    }

    fn relay_report(&self, before: (usize, usize, Vec<(BuildingId, String, Vec2)>, f64), relaid: bool) -> RelayReport {
        let (pieces, lots, buildings, treasury) = before;
        let built = buildings.len();
        let demolished = buildings.into_iter().filter(|(id, _, _)| !self.buildings.contains_key(*id)).collect();
        RelayReport {
            laid_by: self.laid_by,
            relaid,
            pieces: (pieces, self.roads.segments.iter().filter(|s| s.alive).count()),
            lots: (lots, self.lots.len()),
            buildings: (built, self.buildings.len()),
            demolished,
            treasury: (treasury, self.economy.treasury as f64),
        }
    }

    /// [r28-saves] What laying this city's roads again by today's rules
    /// would do, worked out on a copy (this world is not touched): the
    /// report a load would make if the save were laid by older rules.
    pub fn relay_dry_run(&self) -> RelayReport {
        let mut copy = self.exact_copy();
        copy.laid_by = 0;
        copy.load_report = Some(LoadReport::default());
        copy.relay_if_rules_changed();
        let mut r = copy.load_report.and_then(|r| r.relay).unwrap_or_default();
        r.laid_by = self.laid_by;
        r
    }
}

#[cfg(test)]
impl World {
    /// For tests that fake a save from before a fix-up: written as the
    /// oldest version, laid by no rules, so every migration and the relay
    /// run on its load.
    pub(crate) fn as_old_save(&mut self) {
        self.version = 1;
        self.laid_by = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r37-merge] (migration 23) A unit on a call from a save before
    /// vehicles carried their role (siren on, role unset) is the emergency
    /// services' after a load, and may take the tracks as it could before.
    #[test]
    fn an_old_siren_car_is_the_emergency_services() {
        use crate::vehicle::VehicleRole;
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.tick(&mut crate::mind::IdleMind);
        let (seg, _, pt) = w.roads.nearest_street(Vec2::new(0.0, 6.0)).unwrap();
        let (lane, s0, _) = w.traffic.net.nearest_lane_on(seg, pt).unwrap();
        let id = w.traffic.spawn_vehicle(VehicleRole::Unset, Default::default(), None, vec![lane], s0, s0 + 1.0, 0);
        w.traffic.cars[id].model.body = crate::vehicle::BodyType::Sedan;
        w.traffic.cars[id].siren = true;
        assert!(!w.traffic.cars[id].offroad(), "the old shape: no role");
        w.version = 22;
        let w = World::from_ron(&w.to_ron().unwrap()).expect("loads");
        let c = &w.traffic.cars[id];
        assert_eq!(c.role, VehicleRole::Emergency);
        assert!(c.offroad());
    }

    /// [r39-hunt] (BH-1) A shop an older save left full of nobody opens its
    /// doors again; who really is there still counts.
    #[test]
    fn visitors_are_counted_again_from_the_people() {
        let mut w = World::from_ron(&crate::world::legacy_save_text()).expect("loads");
        let b = w.buildings.keys().next().expect("a building");
        let c = w.citizens.keys().next().expect("a citizen");
        w.citizens[c].activity = Activity::Visiting(b);
        w.citizens[c].inside = Some(b);
        for _ in 0..40 {
            w.buildings[b].enter_visit();
        }
        w.version = 25;
        let back = World::from_ron(&w.to_ron().unwrap()).expect("loads");
        assert_eq!(back.buildings[b].visitors, 1);
    }

    /// [r39-hunt] (BH-5) Someone an older save lists at a place they left
    /// is off its list; who works there stays.
    #[test]
    fn staff_lists_name_only_who_works_there() {
        let mut w = World::from_ron(&crate::world::legacy_save_text()).expect("loads");
        let (c, at) = w.citizens.iter().find_map(|(id, c)| c.work.map(|b| (id, b))).expect("someone works");
        let other = w.buildings.keys().find(|b| *b != at).expect("another building");
        w.buildings[other].workers.push(c);
        w.version = 25;
        let back = World::from_ron(&w.to_ron().unwrap()).expect("loads");
        assert!(!back.buildings[other].workers.contains(&c));
        assert!(back.buildings[at].workers.contains(&c));
    }

    /// Versions rise row by row from 2, so `SAVE_VERSION` is the last.
    #[test]
    fn migrations_are_numbered_in_order() {
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(m.version, i as u32 + 2, "{}", m.name);
        }
        assert_eq!(SAVE_VERSION, LATEST);
        assert_eq!(LATEST, MIGRATIONS.last().unwrap().version);
    }

    fn fnv(text: &str) -> u64 {
        let mut h = crate::hash::FNV_OFFSET;
        for b in text.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(crate::hash::FNV_PRIME);
        }
        h
    }

    /// The guard on [`LAYING_RULES`]: what today's laying makes of three
    /// fixed plans (the demo district with its highway, rail and ramps, the
    /// legacy town as a load lays and judges it again, and a coast street
    /// zoned down to the sea): the road pieces, and the lots as judged
    /// (outlines, dead or usable, frontage, shore marks). When this fails the
    /// laying or the lot judging changed what an existing plan gets: bump
    /// `LAYING_RULES` (old saves are then laid and judged again on load) and
    /// put the new hashes here.
    #[test]
    fn the_laying_rules_version_follows_the_laying() {
        let mut demo = World::new(WorldConfig::default());
        crate::scenarios::demo_district(&mut demo);
        let legacy = World::from_ron(&crate::world::legacy_save_text()).expect("legacy loads");
        let (mut coast, p, inland, along, _) = super::super::shore_tests::coast_town(7, 75.0, true);
        super::super::shore_tests::zone_both_sides(&mut coast, p, inland, along, LandUse::Residential);
        assert!(coast.lots.values().filter(|l| l.shore.is_waterfront()).count() >= 3, "the coast plan has lots on the water");
        let roads = |w: &World| fnv(&ron::to_string(&w.lay_roads(&w.master).0).expect("ron"));
        let lots = |w: &World| {
            let judged: Vec<_> = w.lots.values().map(|l| (l.land_use, &l.polygon, l.front_segment, l.car_segment, l.landlocked, l.usable(), &l.shore)).collect();
            fnv(&ron::to_string(&judged).expect("ron"))
        };
        let got = [roads(&demo), roads(&legacy), roads(&coast), lots(&demo), lots(&legacy), lots(&coast)];
        // [r41-rail] The demo's main line is double, and the legacy town's is
        // doubled on load (migration 29): new plans, the same laying rules
        // (the lots as before).
        // [r46-tables] The demo's station gives up the strip its street's sidewalk
        // takes. (Old saves get that with their next change of a road or zone.)
        // [r47-small] Version 3: ways cross where their lines do.
        let want: [u64; 6] = [0xf564ee1c0eec94bb, 0xa00b7e8b8dc35187, 0x4ee99a6149de11ab, 0x031df7d6d745e365, 0xeb7323d524b8c6ad, 0x0a1ecb86ada21625];
        assert_eq!((LAYING_RULES, got), (3, want), "the laying or the lot judging changed: bump LAYING_RULES and update the hashes (got {got:#x?})");
    }

    /// An older save runs every migration once; saved again it runs none,
    /// and a second load gives the same world as the first.
    #[test]
    fn a_save_migrates_once_and_a_second_load_changes_nothing() {
        let first = World::from_ron(&crate::world::legacy_save_text()).expect("legacy loads");
        let r = first.load_report.clone().expect("a load report");
        assert_eq!(r.from_version, 1);
        // Every one, in table order within its stage (the Data stage runs
        // before the caches are rebuilt, the Settled after).
        let order: Vec<&str> = [Stage::Data, Stage::Settled].iter().flat_map(|&st| MIGRATIONS.iter().filter(move |m| m.stage == st).map(|m| m.name)).collect();
        assert_eq!(r.migrations, order);
        assert!(r.relay.is_some(), "a save from before the laying version is laid again");
        assert_eq!((first.version, first.laid_by), (SAVE_VERSION, LAYING_RULES));
        let second = World::from_ron(&first.to_ron().unwrap()).expect("loads again");
        let r2 = second.load_report.clone().unwrap();
        assert!(r2.migrations.is_empty() && r2.relay.is_none(), "{r2:?}");
        // The city itself is the same. (Not compared: counters a load bumps,
        // `plan_version` and cache versions. `nd_procgen/tests/save_load.rs`
        // compares every saved field.)
        let city = |w: &World| ron::to_string(&(&*w.roads, &*w.lots, &*w.buildings, &w.citizens, &w.households, &w.master, w.economy.treasury, w.ledger_sum(), &w.legacy_ways)).unwrap();
        assert!(city(&first) == city(&second), "a second load changed the city");
    }

    /// [r44-tidy] States play still makes (`perf_probe livecheck` found them
    /// on cities played a day with this build: a role kept after the job
    /// ended, a newcomer with no birth day yet) stay as they were saved in a
    /// save of today's version, for play to put right on its own clock; an
    /// older save is caught up on load.
    #[test]
    fn only_an_older_save_is_caught_up() {
        let mut w = World::from_ron(&crate::world::legacy_save_text()).expect("legacy loads");
        assert_eq!(w.version, SAVE_VERSION);
        let id = w.citizens.keys().next().expect("people");
        let c = &mut w.citizens[id];
        c.work = None;
        c.role = Some(crate::roles::Role::Cashier);
        c.born_day = None;
        // One of today's: play's midnight and hourly passes see to it.
        let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
        assert!(back.load_report.as_ref().unwrap().migrations.is_empty());
        assert_eq!((back.citizens[id].role, back.citizens[id].born_day), (Some(crate::roles::Role::Cashier), None), "as saved");
        w.version = SAVE_VERSION - 1;
        let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
        assert_eq!(back.citizens[id].role, None, "nobody without a job holds a role");
        assert!(back.citizens[id].born_day.is_some(), "a birth day from the age");
    }

    /// [r30-roads] A city laid before r30 keeps the decks it was built to
    /// (its ways laid before `RULES_R30` in `legacy_ways`): a raised one-way street set to Mixed was measured
    /// as a highway's deck, 2.6 m narrower than drawn, and buildings stand
    /// under the rest. A new city, or a way redrawn since, gets the drawn deck.
    #[test]
    fn an_older_citys_decks_keep_the_width_they_were_built_to() {
        let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        let id = w.add_gesture(Gesture::Road { points: vec![Vec2::new(0.0, 0.0), Vec2::new(300.0, 0.0)], lanes_fwd: 2, lanes_bwd: 0, curved: false, kind: crate::roads::RoadKind::Street, elevation: vec![8.0, 8.0], car_only: Some(false) });
        w.implement();
        let seg = w.roads.alive_segments().find(|(_, s)| s.way == Some(id.0)).map(|(_, s)| s.clone()).expect("laid");
        assert!(seg.widths().deck > seg.spec().legacy_deck() + 2.0, "the drawn deck has pavements: {} against {}", seg.widths().deck, seg.spec().legacy_deck());
        assert_eq!(w.deck_half(&seg), seg.widths().deck, "a new city measures the drawn deck");
        w.legacy_ways.as_mut().unwrap().mark(id, 1);
        assert_eq!(w.deck_half(&seg), seg.spec().legacy_deck(), "an older city keeps the deck it was built to");
        // Redrawn (a project touches it), it is measured as drawn.
        let mut g = w.gesture(id).expect("the road");
        let end = g.points()[1];
        g.move_point(1, end + Vec2::new(0.0, 5.0));
        w.set_gesture(id, g, true);
        w.implement();
        let seg = w.roads.alive_segments().find(|(_, s)| s.way == Some(id.0)).map(|(_, s)| s.clone()).expect("laid again");
        assert_eq!(w.deck_half(&seg), seg.widths().deck, "a way redrawn since gets the drawn deck");
    }

    /// A save laid by older rules is laid again on load, and the dry run
    /// says beforehand what that does; one laid by today's rules is not.
    #[test]
    fn roads_are_laid_again_only_when_the_rules_are_newer() {
        let mut w = World::new(WorldConfig::default());
        crate::scenarios::demo_district(&mut w);
        let now = World::from_ron(&w.to_ron().unwrap()).unwrap();
        assert!(now.load_report.as_ref().unwrap().relay.is_none());
        let dry = now.relay_dry_run();
        w.laid_by = 0;
        let older = World::from_ron(&w.to_ron().unwrap()).unwrap();
        let mut done = older.load_report.unwrap().relay.expect("laid again");
        done.laid_by = LAYING_RULES;
        assert_eq!(dry, done);
        assert!(!dry.relaid && dry.demolished.is_empty(), "the demo district lays as it was laid: {}", dry.line());
    }
}

/// [r41-rail] Doubles every chain of single-track pieces lying in a double
/// line: through joints of exactly two rail pieces, with a double piece at
/// both ends. Returns the pieces doubled.
fn double_inline_single_runs(roads: &mut crate::roads::RoadNetwork) -> Vec<usize> {
    let rail_at = |roads: &crate::roads::RoadNetwork, n: crate::roads::NodeId| -> Vec<usize> { roads.node(n).segments.iter().map(|s| s.0 as usize).filter(|&i| roads.segments[i].alive && roads.segments[i].is_rail()).collect() };
    let single = |roads: &crate::roads::RoadNetwork, i: usize| roads.segments[i].alive && roads.segments[i].is_rail() && roads.segments[i].tracks() == 1;
    let mut seen = vec![false; roads.segments.len()];
    let mut out = Vec::new();
    for start in 0..roads.segments.len() {
        if seen[start] || !single(roads, start) {
            continue;
        }
        // The chain through plain joints, and whether both its ends meet
        // the double line there.
        let mut chain = vec![start];
        seen[start] = true;
        let mut ends_double = 0;
        let mut stack = vec![(start, roads.segments[start].a), (start, roads.segments[start].b)];
        while let Some((from, n)) = stack.pop() {
            let here = rail_at(roads, n);
            if here.len() != 2 {
                continue;
            }
            let other = if here[0] == from { here[1] } else { here[0] };
            if !single(roads, other) {
                ends_double += 1;
            } else if !seen[other] {
                seen[other] = true;
                chain.push(other);
                let s = &roads.segments[other];
                let next = if s.a == n { s.b } else { s.a };
                stack.push((other, next));
            }
        }
        if ends_double == 2 && chain.len() <= 64 {
            for &i in &chain {
                (roads.segments[i].lanes_fwd, roads.segments[i].lanes_bwd) = (1, 1);
            }
            out.extend(chain);
        }
    }
    out
}
