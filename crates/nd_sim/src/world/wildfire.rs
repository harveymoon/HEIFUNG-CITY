//! [r34-wild] Wildfire, small and rare (`crate::wild`): the day's fire
//! risk from the weather, the campfire ban on high-risk days, a campfire
//! that escapes on a dry, windy night that is not banned, and the brush
//! fire it starts: it creeps cell by cell ([`wd::BURN_CELL`]) through grass,
//! scrub and trees, downwind faster, never into the city's lots (a park's
//! wild ground burns, a built lot does not) nor across water or roads;
//! the fire service answers it as a fire incident (`services`), knocking
//! the burning cells down; burnt ground stays burnt and grows back over
//! [`wd::REGROW_DAYS`]. Every roll is a hash of the fire, the cell and the
//! tick: no world RNG draw.

use super::*;
use crate::services::{IncidentKind, Outcome, Stage};
use crate::wild::{self as wd, Wild, Wildfire};

/// Ticks between spread rolls.
const SPREAD_EVERY: u64 = 5;
/// How long a cell burns before it is burnt out, ticks.
const BURN_TICKS: u64 = 30;
/// A cell's chance per spread roll to light each neighbour, at full fuel
/// with no wind. A burning cell gets BURN_TICKS / SPREAD_EVERY = 6 rolls at
/// its 8 neighbours, but inside a fire about half of them are already
/// burning or burnt: on dry grass (fuel 0.7, risk 0.3) that leaves about
/// two new cells a burning cell unopposed, so a fire left alone grows
/// (slowly for a grass fire, about 100 m an hour: in the test town 42
/// cells, 1.7 ha, after an hour, 318 after three); with an
/// engine on it (`suppress` 1/3, and a cell knocked down every
/// [`KNOCK_DOWN`] ticks) under one, so it is put out. (r34-wild fix: 0.03
/// gave well under one, so fires died by themselves; measured in
/// `wild_tests`.)
const SPREAD_BASE: f32 = 0.16;
/// The most cells one fire burns before it runs out of dry ground.
const MAX_CELLS: u32 = 500;
/// Ticks an engine takes to put out one burning cell.
const KNOCK_DOWN: u64 = 3;
const SALT: u64 = 0xF1_2E;

fn roll(a: u64, b: u64, c: u64) -> f32 {
    (crate::hash::mix(a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ c.rotate_left(17), SALT) >> 40) as f32 / (1u64 << 24) as f32
}

impl World {
    /// Every hour: the fire risk now and (at 7:00) the day's campfire ban;
    /// the National Parks laid out; and in the evening a campfire may get
    /// away on a dry, windy night.
    pub(super) fn step_wild(&mut self) {
        let tick = self.clock.tick;
        if tick % 60 != 25 {
            return;
        }
        if self.parks.parks.values().any(|s| s.lots.iter().any(|l| self.lots.get(*l).is_some_and(|x| x.shore.national))) || !self.wild.parks.is_empty() {
            self.refresh_national_parks();
        }
        let w = &self.weather;
        let hum = crate::weather::humidity(w.climate);
        self.wild.risk = wd::fire_risk(w.temp_c, w.wind, w.cloud, hum);
        let hour = self.clock.hour() as u8;
        if hour == 7 {
            // The day's ban, by the afternoon's heat and the wind now.
            let day_risk = wd::fire_risk(w.temp_at(15.0), w.wind, w.cloud, hum);
            self.wild.ban = day_risk > wd::BAN_RISK;
            if self.wild.ban && !self.wild.campgrounds.is_empty() {
                self.wild.stats.ban_days += 1;
            }
        }
        if matches!(hour, 20 | 22 | 0) && !self.wild.burning() {
            self.campfires_escape();
        }
    }

    /// A lit campfire may get away on a risky night (not banned).
    pub(super) fn campfires_escape(&mut self) {
        let risk = self.wild.risk;
        if risk < wd::ESCAPE_RISK || self.wild.ban || self.weather.wind < 0.5 {
            return;
        }
        let tick = self.clock.tick;
        let chance = wd::ESCAPE_CHANCE * ((risk - wd::ESCAPE_RISK) / (1.0 - wd::ESCAPE_RISK)).clamp(0.0, 1.0) * 4.0;
        let grounds: Vec<BuildingId> = self.wild.campgrounds.keys().copied().collect();
        for g in grounds {
            for (k, fire) in self.campfires(g).into_iter().enumerate() {
                if roll(tick, slotmap::Key::data(&g).as_ffi(), k as u64) < chance {
                    // Into the dry grass beside the pitch, downwind.
                    let at = fire + crate::weather::wind_dir(tick) * 6.0;
                    self.start_wildfire(at, g);
                    return;
                }
            }
        }
    }

    /// [r34-wild] Start a brush fire at `at` (from the campground `from`):
    /// a fire incident the fire service answers (called in a few minutes
    /// later by the campers). None where nothing burns.
    pub fn start_wildfire(&mut self, at: Vec2, from: BuildingId) -> Option<u32> {
        if !self.buildings.contains_key(from) {
            return None;
        }
        let cell = Wild::cell_of(at);
        // Nothing to burn (a street, water, a built lot, burnt ground):
        // no fire. (It used to light the cell anyway: a flame on a road.)
        let lots: Vec<&Lot> = self.lots.values().filter(|l| l.center.distance(at) < 700.0).collect();
        if self.fuel_at(Wild::cell_centre(cell), &lots) <= 0.0 {
            return None;
        }
        let tick = self.clock.tick;
        let delay = 4 + (roll(tick, cell.0 as u64, cell.1 as u64) * 12.0) as u64;
        let id = self.open_incident(IncidentKind::Fire, from, None, None, delay);
        let name = self.buildings[from].name.clone();
        if let Some(i) = self.services.incident_mut(id) {
            i.pos = at;
            i.on_road = true;
            i.place = format!("brush fire by {name}");
            i.wildfire = true;
            i.intensity = 0.1;
        }
        self.wild.next_fire_id += 1;
        self.wild.fires_total += 1;
        let fid = self.wild.next_fire_id;
        self.wild.fires.push(Wildfire { id: fid, origin: at, ground: Some(from), burning: vec![(cell, tick)], incident: Some(id), started: tick, burnt: 0, out: false });
        Some(id)
    }

    /// How much there is to burn at `p`, 0..1: grass, scrub and trees by
    /// the land's cover; nothing on water, roads, built lots or ground
    /// burnt in the last stretch of its regrowth.
    pub(in crate::world) fn fuel_at(&self, p: Vec2, lots: &[&Lot]) -> f32 {
        let land = &self.landscape;
        if !land.is_flat() && land.water_distance(p) < 3.0 {
            return 0.0;
        }
        if self.wild.burn_at(p, self.clock.day()) > 0.15 {
            return 0.0;
        }
        if self.roads.nearest_street(p).is_some_and(|(_, _, q)| q.distance(p) < 7.0) {
            return 0.0;
        }
        if lots.iter().any(|l| !l.shore.nature && point_in_polygon(p, &l.polygon) && !l.building.is_some_and(|b| self.wild.campgrounds.contains_key(&b))) {
            return 0.0;
        }
        use crate::landscape::LandClass as L;
        match land.site_cover(p) {
            Some(c) => {
                let base = match c.class {
                    L::Trees | L::Mangrove => 0.9,
                    L::Shrub => 0.95,
                    L::Grass | L::Unknown => 0.8,
                    L::Crops | L::Wetland | L::Moss => 0.35,
                    L::BuiltUp => 0.3,
                    L::Bare => 0.08,
                    L::Snow | L::Water => 0.0,
                };
                base * (0.75 + 0.25 * c.tree)
            }
            None => 0.7,
        }
    }

    /// [r34-wild] One tick of a brush fire (from `step_fire`): the engines
    /// on scene knock burning cells down, cells spread to their neighbours
    /// (downwind faster) and burn out into burnt ground. Some(true) when
    /// the fire is out (the incident is resolved); None when `id` is not
    /// a brush fire.
    pub(in crate::world) fn step_wildfire(&mut self, id: u32) -> Option<bool> {
        let k = self.wild.fires.iter().position(|f| f.incident == Some(id) && !f.out)?;
        let tick = self.clock.tick;
        let day = self.clock.day();
        let fighting = self.services.incident(id).is_some_and(|i| i.stage == Stage::OnScene);
        let engines = if fighting { self.engines_on_scene(id).max(1) as u64 } else { 0 };
        // The crews knock down the cells nearest where they came in.
        if engines > 0 && tick % KNOCK_DOWN == 0 {
            let at = self.services.incident(id).map_or(self.wild.fires[k].origin, |i| i.pos);
            let fire = &mut self.wild.fires[k];
            fire.burning.sort_by(|a, b| Wild::cell_centre(a.0).distance(at).total_cmp(&Wild::cell_centre(b.0).distance(at)).then(a.0.cmp(&b.0)));
            let n = (engines as usize).min(fire.burning.len());
            let out: Vec<(i32, i32)> = fire.burning.drain(..n).map(|c| c.0).collect();
            self.wild.stats.cells_burnt_total += out.len() as u64;
            for c in out {
                // Wetted down: scorched, not burnt through.
                self.wild.burnt.insert(c, day);
            }
        }
        if tick % SPREAD_EVERY == 0 {
            let fire = self.wild.fires[k].clone();
            let mid = fire.burning.first().map_or(fire.origin, |c| Wild::cell_centre(c.0));
            let lots: Vec<&Lot> = self.lots.values().filter(|l| l.center.distance(mid) < 700.0).collect();
            let wind = crate::weather::wind_dir(tick);
            let strength = self.weather.wind;
            let risk = 0.6 + self.wild.risk;
            let suppress = 1.0 / (1.0 + 2.0 * engines as f32);
            let burning: std::collections::BTreeSet<(i32, i32)> = fire.burning.iter().map(|c| c.0).collect();
            let mut new: Vec<((i32, i32), u64)> = Vec::new();
            let mut done: Vec<(i32, i32)> = Vec::new();
            for &(c, since) in &fire.burning {
                if tick >= since + BURN_TICKS {
                    done.push(c);
                    continue;
                }
                if fire.burnt + new.len() as u32 >= MAX_CELLS {
                    continue;
                }
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                    let n = (c.0 + dx, c.1 + dy);
                    // Ground burnt lately has nothing left to burn
                    // (`fuel_at`); grown back, it burns again.
                    if burning.contains(&n) || new.iter().any(|x| x.0 == n) {
                        continue;
                    }
                    let p = Wild::cell_centre(n);
                    let fuel = self.fuel_at(p, &lots);
                    if fuel <= 0.0 {
                        continue;
                    }
                    let dir = Vec2::new(dx as f32, dy as f32).normalize();
                    let downwind = 1.0 + 1.6 * strength * dir.dot(wind).max(0.0) - 0.5 * strength * (-dir.dot(wind)).max(0.0);
                    let diag = if dx != 0 && dy != 0 { 0.7 } else { 1.0 };
                    let p_spread = SPREAD_BASE * fuel * downwind * risk * suppress * diag;
                    if roll(fire.id as u64 ^ tick, n.0 as u64, n.1 as u64) < p_spread {
                        new.push((n, tick));
                    }
                }
            }
            let f = &mut self.wild.fires[k];
            f.burning.retain(|c| !done.contains(&c.0));
            f.burnt += done.len() as u32;
            f.burning.extend(new);
            self.wild.stats.cells_burnt_total += done.len() as u64;
            for c in done {
                self.wild.burnt.insert(c, day);
            }
        }
        let f = &self.wild.fires[k];
        let burning = f.burning.len();
        if let Some(i) = self.services.incident_mut(id) {
            i.intensity = (burning as f32 / 12.0).clamp(0.05, 1.0);
        }
        if burning == 0 {
            self.wild.fires[k].out = true;
            if let Some(i) = self.services.incident_mut(id) {
                i.intensity = 0.0;
            }
            self.resolve(id, Outcome::Extinguished);
            // Forget fires out for a week.
            let week = tick.saturating_sub(7 * 1440);
            self.wild.fires.retain(|f| !f.out || f.started > week);
            return Some(true);
        }
        Some(false)
    }

    /// [r34-wild] Each day: burnt ground that has grown back is forgotten
    /// (it can burn again, and the map does not grow without end).
    pub(super) fn daily_burnt(&mut self) {
        let day = self.clock.day();
        self.wild.burnt.retain(|_, d| day.saturating_sub(*d) < wd::REGROW_DAYS);
    }

    /// [r34-wild] The cells burning now, over every brush fire (for the
    /// renderer: flames and smoke), with how long each has burnt (0..1).
    pub fn wildfire_cells(&self) -> Vec<(Vec2, f32)> {
        let tick = self.clock.tick;
        self.wild.fires.iter().filter(|f| !f.out).flat_map(|f| f.burning.iter().map(move |(c, since)| (Wild::cell_centre(*c), ((tick.saturating_sub(*since)) as f32 / BURN_TICKS as f32).min(1.0)))).collect()
    }

    /// Is incident `id` a brush fire (the fire scene draws it apart)?
    pub fn is_wildfire(&self, id: u32) -> bool {
        self.wild.fires.iter().any(|f| f.incident == Some(id))
    }
}
