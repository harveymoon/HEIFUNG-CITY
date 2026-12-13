//! [r24-stress] Stress in the world: every midnight each home's exposures
//! are measured once (noise by source, dirty air, crime, a park on foot),
//! then each adult's day is read from them, their commute, job and money
//! (`crate::stress` has the rules and the real-world anchors), and the
//! level moves a step toward it. The effects:
//! - mood: `stress::MOOD_COST` a night at full stress;
//! - illness: `stress::SICK_LIFT` on the hourly risk (`world/services`);
//! - sick days: a stressed worker may stay home a day (`apply_decision`);
//! - output: stressed staff do less, and the off sick nothing
//!   (`StressState::work_drag`, read by the hourly production);
//! - quits: a worker stressed by the job may hand in notice;
//! - leaving: the household's stress is a part of its liveability
//!   (`LiveFactor::Stress`): the unhappy-leaving path, not a new one;
//! - driving: patience at the wheel shrinks (`step_rage`);
//! - crime: a little more round very stressed homes (`StressState::home`).
//!
//! Deterministic: rolls are hashes of the person and the day; nothing
//! draws from the world's RNG.

use super::*;
use crate::citizens::{LifeStage, TripMode};
use crate::hash::{mix, unit};
use crate::stress::{self as st, Cause, Day, HomeExposure};

const SICK_SALT: u64 = 0x51C_DA75;
const QUIT_SALT: u64 = 0x0017_5E55;
/// Days of the city's mean stress kept for the chart.
pub const HISTORY_DAYS: usize = 60;
/// Grid cells for the noise sources (m), and how far a source is heard.
const CELL: f32 = 100.0;
const ROAD_REACH: f32 = 250.0;
const NIGHT_REACH: f32 = 160.0;
const SITE_REACH: f32 = 150.0;

/// The city's stress (saved; old saves load with none, and everyone calm).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StressState {
    /// Mean over the adults at home, and how many are stressed
    /// (`stress::STRESSED`), at the last midnight.
    pub mean: f32,
    pub stressed: u32,
    /// The stressed by their top cause (`Cause::index`), at the last midnight.
    pub top_causes: Vec<u32>,
    /// The city's mean, a day a value, newest last.
    pub history: Vec<f32>,
    pub sick_days_total: u32,
    pub sick_days_yesterday: u32,
    pub quits_total: u32,
    pub quits_yesterday: u32,
    /// Staff a workplace is short through stress (off sick, or working
    /// below par), for the hourly production.
    pub work_drag: BTreeMap<BuildingId, f32>,
    /// Mean stress of each home's residents (over `0.05` only).
    pub home: BTreeMap<BuildingId, f32>,
    /// Trains through town yesterday, for the rail noise (read before the
    /// day's counts reset).
    pub rail_trains: u32,
    /// Each home's exposures at the last midnight (not saved: measured
    /// again at the next).
    #[serde(skip)]
    pub homes: BTreeMap<BuildingId, HomeExposure>,
}

impl StressState {
    pub fn home_stress(&self, b: BuildingId) -> f32 {
        self.home.get(&b).copied().unwrap_or(0.0)
    }
    pub fn drag(&self, b: BuildingId) -> f32 {
        self.work_drag.get(&b).copied().unwrap_or(0.0)
    }
}

/// One noise source on the grid.
#[derive(Clone, Copy)]
struct Src {
    p: Vec2,
    len: f32,
    n: f32,
    kind: u8,
}
const ROAD: u8 = 0;
const ROAD_FAST: u8 = 1;
const RAIL: u8 = 2;

fn cell_of(p: Vec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

fn near<'a>(grid: &'a HashMap<(i32, i32), Vec<Src>>, p: Vec2, reach: f32) -> impl Iterator<Item = &'a Src> + 'a {
    let (cx, cy) = cell_of(p);
    let k = (reach / CELL).ceil() as i32;
    (-k..=k).flat_map(move |dx| (-k..=k).map(move |dy| (cx + dx, cy + dy))).filter_map(move |c| grid.get(&c)).flatten()
}

impl World {
    /// Midnight, before the day's counters reset: the trains that ran.
    pub(in crate::world) fn note_stress_day(&mut self) {
        let rs = &self.rail.stats;
        self.stress.rail_trains = rs.passenger_trains_today + rs.freight_trains_today;
    }

    /// What every lived-in home is exposed to (noise by source, dirty air,
    /// crime, green). Call after the places are refreshed.
    pub fn measure_home_exposures(&self) -> BTreeMap<BuildingId, HomeExposure> {
        // Each home at its middle and at its street front (5 m in from the
        // front edge): the street is heard at the front.
        let homes: Vec<(BuildingId, Vec2, Vec2)> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.land_use == LandUse::Residential && b.homes > 0 && !b.residents.is_empty())
            .filter_map(|(id, b)| {
                let l = self.lots.get(b.lot)?;
                let f = (l.front_edge[0] + l.front_edge[1]) * 0.5;
                let front = f + (l.center - f).normalize_or_zero() * 5.0_f32.min(l.center.distance(f));
                Some((id, l.center, front))
            })
            .collect();
        let mut out = BTreeMap::new();
        if homes.is_empty() {
            return out;
        }
        // Streets by their vehicles over the last 24 hours, rail by the
        // trains through town, in pieces of at most 25 m.
        let hour = (self.clock.tick / 60) as u32;
        let from = hour.saturating_sub(24);
        let to = hour.saturating_sub(1);
        let mut grid: HashMap<(i32, i32), Vec<Src>> = HashMap::new();
        for (i, log) in self.road_log.segs.iter().enumerate() {
            let Some(seg) = self.roads.segments.get(i).filter(|s| s.alive) else { continue };
            let Some((a, b)) = log.ends else { continue };
            let (n, kind) = if seg.is_rail() {
                (self.stress.rail_trains as f32, RAIL)
            } else {
                (log.traffic.sum(from, to) as f32, if seg.lanes() >= 4 { ROAD_FAST } else { ROAD })
            };
            if n <= 0.0 {
                continue;
            }
            let len = a.distance(b);
            let k = (len / 25.0).ceil().max(1.0) as usize;
            for j in 0..k {
                let p = a.lerp(b, (j as f32 + 0.5) / k as f32);
                grid.entry(cell_of(p)).or_default().push(Src { p, len: len / k as f32, n, kind });
            }
        }
        // Loud venues (night) and building sites (day).
        let mut night: HashMap<(i32, i32), Vec<Src>> = HashMap::new();
        let mut sites: HashMap<(i32, i32), Vec<Src>> = HashMap::new();
        let mut plants: Vec<(Vec2, f32, f32)> = Vec::new();
        for b in self.buildings.values() {
            let Some(p) = self.lots.get(b.lot).map(|l| l.center) else { continue };
            if b.construction.is_some() {
                sites.entry(cell_of(p)).or_default().push(Src { p, len: 0.0, n: 1.0, kind: 0 });
                continue;
            }
            if !b.operating() {
                continue;
            }
            if let Some(kind) = b.business().filter(|z| !z.closed).map(|z| z.kind) {
                let loud = kind.loudness();
                if kind.is_eat_or_go_out() && loud >= 0.4 {
                    night.entry(cell_of(p)).or_default().push(Src { p, len: 0.0, n: loud, kind: 0 });
                }
            }
            if let Some(kind) = b.plant {
                let (r, w) = kind.pollution_at(if kind.sized_when_built() { b.plant_scale.unwrap_or(1.0) } else { 1.0 });
                if r > 0.0 && w < 0.0 {
                    plants.push((p, r, -w));
                }
            }
        }
        // Airports: the field and the flight paths off each runway end.
        let mut fields: Vec<(Vec2, f32, f32)> = Vec::new();
        let mut ends: Vec<(Vec2, Vec2, f32)> = Vec::new();
        for (aid, a) in self.airports.airports.iter() {
            if !self.airport_works(aid) {
                continue;
            }
            let m = a.stats.yesterday.movements().max(a.stats.today.movements()).max(1) as f32;
            fields.push((a.center, a.size.size().0 * 0.5, m));
            let lay = a.layout();
            let per = m / lay.runways.len().max(1) as f32;
            for r in &lay.runways {
                for s in [-1.0f32, 1.0] {
                    ends.push((a.world(Vec2::new(s * r.length * 0.5, r.y)), a.along * s, per));
                }
            }
        }
        for (id, p, front) in homes {
            let mut road = 0.0f32;
            let mut rail = 0.0f32;
            for at in [p, front] {
                let (mut ro, mut ra) = (0.0f32, 0.0f32);
                for s in near(&grid, at, ROAD_REACH) {
                    let r = s.p.distance(at);
                    if r > ROAD_REACH {
                        continue;
                    }
                    match s.kind {
                        RAIL => ra += st::rail_intensity(s.n, s.len, r),
                        k => ro += st::road_intensity(s.n, s.len, r, k == ROAD_FAST),
                    }
                }
                road = road.max(ro);
                rail = rail.max(ra);
            }
            let mut night_i = 0.0f32;
            for s in near(&night, p, NIGHT_REACH) {
                let r = s.p.distance(p).max(15.0);
                if r <= NIGHT_REACH {
                    night_i += 10f32.powf((45.0 + 15.0 * s.n - 20.0 * (r / 15.0).log10()) / 10.0);
                }
            }
            let mut site_i = 0.0f32;
            for s in near(&sites, p, SITE_REACH) {
                let r = s.p.distance(p).max(20.0);
                if r <= SITE_REACH {
                    site_i += 10f32.powf((60.0 - 20.0 * (r / 20.0).log10()) / 10.0);
                }
            }
            let mut air_i = 0.0f32;
            for (c, half, m) in &fields {
                let d = c.distance(p);
                if d < half + 1500.0 {
                    air_i += 10f32.powf((10.0 * m.log10() + 45.0 - 20.0 * (d.max(300.0) / 300.0).log10()) / 10.0);
                }
            }
            for (e, dir, m) in &ends {
                let v = p - *e;
                let x = v.dot(*dir);
                if !(-300.0..=8000.0).contains(&x) {
                    continue;
                }
                let y = (v - *dir * x).length();
                let w = 170.0 + 0.06 * x.max(0.0);
                let l = 10.0 * m.log10() + 55.0 - 15.0 * (1.0 + x.max(0.0) / 500.0).log10() - 6.0 * (y / w).powi(2);
                if l > 30.0 {
                    air_i += 10f32.powf(l / 10.0);
                }
            }
            let road_db = st::to_db(road);
            // Dirty air: the plants' smoke, the works' dirt, the exhaust of
            // a busy street.
            let smoke = plants.iter().map(|(c, r, w)| (w * (1.0 - c.distance(p) / r)).max(0.0) / 0.3).fold(0.0f32, |a, x| a.max(x)).min(1.0);
            let dirt = self.dirt_exposure_at(p, crate::industry::Neighbour::Land(LandUse::Residential), Some(id)).clamp(0.0, 1.0);
            let exhaust = ((road_db - 60.0) / 15.0).clamp(0.0, 1.0) * 0.5;
            let dirty_air = 1.0 - (1.0 - smoke) * (1.0 - dirt) * (1.0 - exhaust);
            let place = self.place_of(id);
            out.insert(
                id,
                HomeExposure {
                    road_db,
                    rail_db: st::to_db(rail),
                    air_db: st::to_db(air_i),
                    night_db: st::to_db(night_i),
                    site_db: st::to_db(site_i),
                    dirty_air,
                    crime: 1.0 - place[1],
                    green: place[2],
                },
            );
        }
        out
    }

    /// A person's day for the stress reading.
    pub(super) fn stress_day(&self, id: CitizenId, c: &Citizen, home: &HomeExposure, today: u64) -> Day {
        let mut d = Day { home: *home, sensitivity: st::sensitivity(c.seed), ..Default::default() };
        if let Some(w) = c.work.and_then(|w| self.buildings.get(w)) {
            d.has_job = true;
            // [r25-commute] Between this home and this job only.
            // [r25-realmin] In real minutes: the stress anchors (30 to 90)
            // are a real city's, and a trip of 100 clock minutes is under 7
            // as it really passes (`WorldConfig::real_minutes`).
            d.commute_min = self.config.real_minutes(c.work_trip_minutes() as f32);
            d.jam_pain = c.commute.pain_of(TripMode::Car);
            let sh = w.shift_of(c.seed, c.role);
            if !sh.always() {
                d.night_shift = sh.contains(2) || sh.contains(3);
                d.shift_hours = if sh.close > sh.open { (sh.close - sh.open) as f32 } else { (24 - sh.open + sh.close) as f32 };
            }
            d.job_strain = st::role_strain(c.role);
        } else {
            d.jobless = c.can_work() && c.stage() == LifeStage::Adult;
        }
        d.rent_stress_days = c.rent_stress_days;
        // [r37-people] (audit #13) The purse's debt, not the pocket's.
        let debt = self.debt_of(c);
        if debt > 0.0 {
            d.debt_days = debt / c.income.max(20.0);
        }
        let hh = c.household.and_then(|h| self.households.get(h));
        let members = hh.map_or(1, |h| h.members.len()) as f32;
        let tier = c.home.and_then(|h| self.buildings.get(h)).map_or(Tier::Low, |b| b.tier);
        let room = match tier {
            Tier::Low => 3.0,
            Tier::Mid => 4.0,
            Tier::High => 5.0,
        };
        d.crowding = ((members - room) / 3.0).max(0.0);
        let friends = self.social.circles.get(&id).map_or(0, |cl| cl.ties.iter().filter(|t| t.affinity >= 0.3).count());
        d.support = (members as u32).saturating_sub(1) + friends as u32;
        d.outing = c.stress.outing_day as u64 >= today;
        d
    }

    /// [r24-stress] Midnight: measure the homes, read every adult's day,
    /// move their stress, and apply its effects (mood, sick days, quits);
    /// keep the city's figures.
    pub(in crate::world) fn daily_stress(&mut self) {
        let today = self.clock.day();
        self.stress.homes = self.measure_home_exposures();
        let homes = std::mem::take(&mut self.stress.homes);
        let ids: Vec<CitizenId> = self.citizens.keys().collect();
        let mut updates: Vec<(CitizenId, f32, Vec<u8>)> = Vec::with_capacity(ids.len());
        for id in ids {
            let c = &self.citizens[id];
            if c.stage() == LifeStage::Child {
                continue;
            }
            let Some(h) = c.home.and_then(|h| homes.get(&h)) else {
                // No home measured (on the street, away): no new reading,
                // the level eases.
                if c.stress.level > 0.0 {
                    updates.push((id, st::step_level(c.stress.level, 0.0), c.stress.causes.clone()));
                }
                continue;
            };
            let day = self.stress_day(id, c, h, today);
            let (target, parts) = st::day_load(&day);
            updates.push((id, st::step_level(c.stress.level, target), st::top_causes(&parts)));
        }
        self.stress.homes = homes;
        let mut sick = 0u32;
        let mut quitting: Vec<(CitizenId, Cause)> = Vec::new();
        let workers = self.citizens.values().filter(|c| c.work.is_some()).count();
        for (id, level, causes) in updates {
            let c = &mut self.citizens[id];
            c.stress.level = level;
            c.stress.causes = causes;
            // [r25-realmin] The card's "N-minute commute", in real minutes.
            c.stress.commute_min = self.config.real_minutes_shown(c.work_trip_minutes()).min(u16::MAX as u32) as u16;
            c.mood = (c.mood - st::MOOD_COST * level).max(0.0);
            if c.work.is_none() {
                continue;
            }
            let roll = unit(mix(c.seed ^ SICK_SALT, today));
            if roll < st::SICK_DAY_MAX * level * level {
                c.stress.sick_day = today as u32 + 1;
                sick += 1;
            }
            if level >= st::QUIT_AT {
                if let Some(cause) = c.stress.causes().find(|k| k.is_job()) {
                    if unit(mix(c.seed ^ QUIT_SALT, today)) < st::QUIT_CHANCE * level {
                        quitting.push((id, cause));
                    }
                }
            }
        }
        let cap = (workers / 800).max(2);
        let mut quits = 0u32;
        for (id, cause) in quitting.into_iter().take(cap) {
            let old = self.citizens[id].work;
            let job = old.and_then(|w| self.buildings.get(w)).map(|b| b.name.clone()).unwrap_or_default();
            // Off the old place's staff list too, or the wage bill and the job
            // slot keep counting someone who has gone.
            if let Some(b) = old.and_then(|w| self.buildings.get_mut(w)) {
                b.workers.retain(|w| *w != id);
            }
            self.lay_off(id, Some(format!("Quit {job}. Couldn't take the {} any more.", cause.label())));
            quits += 1;
        }
        // The city's figures and the per-building ones the hourly systems read.
        let mut drag: BTreeMap<BuildingId, f32> = BTreeMap::new();
        let mut home_sum: BTreeMap<BuildingId, (f32, u32)> = BTreeMap::new();
        let mut top = vec![0u32; Cause::COUNT];
        let (mut sum, mut n, mut stressed) = (0.0f32, 0u32, 0u32);
        for c in self.citizens.values() {
            if c.stage() == LifeStage::Child {
                continue;
            }
            let l = c.stress.level;
            if let Some(w) = c.work {
                let d = if c.stress.off_sick(today) { 1.0 } else { st::OUTPUT_COST * l };
                if d > 0.0 {
                    *drag.entry(w).or_default() += d;
                }
            }
            let Some(h) = c.home else { continue };
            let e = home_sum.entry(h).or_default();
            e.0 += l;
            e.1 += 1;
            sum += l;
            n += 1;
            if l >= st::STRESSED {
                stressed += 1;
                if let Some(k) = c.stress.causes().next() {
                    top[k.index()] += 1;
                }
            }
        }
        let s = &mut self.stress;
        s.work_drag = drag;
        s.home = home_sum.into_iter().filter(|(_, (x, k))| *x / (*k).max(1) as f32 > 0.05).map(|(b, (x, k))| (b, x / k.max(1) as f32)).collect();
        s.mean = if n > 0 { sum / n as f32 } else { 0.0 };
        s.stressed = stressed;
        s.top_causes = top;
        s.history.push(s.mean);
        if s.history.len() > HISTORY_DAYS {
            let k = s.history.len() - HISTORY_DAYS;
            s.history.drain(..k);
        }
        s.sick_days_yesterday = sick;
        s.sick_days_total += sick;
        s.quits_yesterday = quits;
        s.quits_total += quits;
    }

    /// [r24-stress] Mean stress of a household's adults (0 with none).
    pub fn household_stress(&self, hid: HouseholdId) -> Option<f32> {
        let hh = self.households.get(hid)?;
        let (mut s, mut n) = (0.0f32, 0u32);
        for c in hh.members.iter().filter_map(|m| self.citizens.get(*m)) {
            if c.stage() != LifeStage::Child {
                s += c.stress.level;
                n += 1;
            }
        }
        (n > 0).then(|| s / n as f32)
    }
}
