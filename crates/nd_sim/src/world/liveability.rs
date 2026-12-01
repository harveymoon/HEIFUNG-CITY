//! [r23-market] A city people want to live in, and prices that move
//! (todo.md GAP-5, GAP-8).
//!
//! - Every home's place (`Building::place`, refreshed at midnight): health
//!   care, safety (crime heat round it), parks on foot, clean air (the land
//!   value's nuisance). A household adds its own: mood, a school for its
//!   children, the commute and the rent against its income
//!   ([`World::household_live_parts`]).
//! - Households unhappy at home for days on end (`UNHAPPY_SCORE`) first look
//!   for a better place in town, then leave (`LeaveReason::Unhappy`,
//!   counted by their worst factor in `Liveability::left_by`).
//! - The city's appeal (the mean over its households) scales arrivals
//!   (`Liveability::pull`), and newcomers and movers choose among the homes
//!   of their tier the better places first (`World::better_places`).
//! - Rents move with the vacancy of their tier round them (`RENT_CELL`
//!   squares), wages with each sector's unfilled jobs against the town's
//!   jobless; both bounded and a few percent a day at most.
//!
//! Deterministic. Who acts on their unhappiness each day is a hash of the
//! household and the day (no draw). A household that does act and looks for
//! a better home in town picks it through `choose_home_where`, which draws
//! from the world's seeded RNG (as every other move does), so the world RNG
//! stream shifts whenever someone moves for a better place.
//! - Pay: `Building::wage` carries the sector's markup, and every housed
//!   worker's pay is worked out again from it each midnight
//!   (`daily_services`), so the markup reaches people already in work, not
//!   only new hires, a step of at most `WAGE_STEP` a day up and
//!   `WAGE_STEP_DOWN` down. Market pay stays
//!   under the city's own pay for the same tier (`wage_adj_max`), so city
//!   services can still hire from shops and offices.
//! - Mood: below `MOOD_REST` a household's mood mends by `MOOD_MEND` of the
//!   gap a day (`daily_household`), so a home with a lasting nuisance
//!   (crime nearby, overflowing bins, dirt) settles at a low mood that
//!   matches how bad it is, rather than ratcheting down to 0 for good.

use super::*;
use crate::citizens::{HouseholdId, LifeStage};
use crate::services::ServiceKind;
use crate::hash::{mix, unit};
use slotmap::Key;
use std::collections::BTreeMap;

/// The parts of liveability, worst-first reasons for leaving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveFactor {
    Mood,
    Schools,
    Health,
    Safety,
    Parks,
    CleanAir,
    Commute,
    Rent,
    /// [r24-stress] The household's grown-ups' stress.
    Stress,
}

impl LiveFactor {
    pub const COUNT: usize = 9;
    pub const ALL: [LiveFactor; Self::COUNT] = [Self::Mood, Self::Schools, Self::Health, Self::Safety, Self::Parks, Self::CleanAir, Self::Commute, Self::Rent, Self::Stress];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Mood => "mood",
            Self::Schools => "schools",
            Self::Health => "health",
            Self::Safety => "safety",
            Self::Parks => "parks",
            Self::CleanAir => "clean_air",
            Self::Commute => "commute",
            Self::Rent => "rent",
            Self::Stress => "stress",
        }
    }
    /// "no school", for "left town because".
    pub fn lack(self) -> &'static str {
        match self {
            Self::Mood => "unhappy",
            Self::Schools => "no school",
            Self::Health => "no health care",
            Self::Safety => "crime",
            Self::Parks => "no parks",
            Self::CleanAir => "pollution",
            Self::Commute => "long commute",
            Self::Rent => "rent",
            Self::Stress => "stress",
        }
    }
    /// "good schools", for "came for".
    pub fn draw(self) -> &'static str {
        match self {
            Self::Mood => "happy people",
            Self::Schools => "schools",
            Self::Health => "health care",
            Self::Safety => "safe streets",
            Self::Parks => "parks",
            Self::CleanAir => "clean air",
            Self::Commute => "short commute",
            Self::Rent => "cheap rent",
            Self::Stress => "an easy life",
        }
    }
    /// How much each part counts in the score.
    pub fn weight(self) -> f32 {
        match self {
            Self::Mood => 2.0,
            Self::Schools => 1.0,
            Self::Health => 0.75,
            Self::Safety => 1.25,
            Self::Parks => 0.5,
            Self::CleanAir => 0.75,
            Self::Commute => 0.75,
            Self::Rent => 1.0,
            Self::Stress => 0.75,
        }
    }
}

/// [r25-commute] The commute part by the measured minutes of the trip to
/// work, one way, by the game's clock: full marks up to `COMMUTE_FINE_MIN`,
/// none from `COMMUTE_BAD_MIN`. The marks are the worker's day, not a real
/// city's timetable: people here move `traffic_seconds_per_tick` seconds a
/// clock minute, so a trip of a few hundred metres is half an hour of
/// their day whatever the mayor builds. An hour and a half a day on the
/// way (45 minutes each way) leaves a shift, a night's sleep and an evening
/// whole; at three hours each way (past `SHIFT_LEAD_MAX`, the earliest
/// anyone sets off for a shift, so they come late as well) six of the
/// eight hours outside work and sleep are gone.
pub const COMMUTE_FINE_MIN: f32 = 45.0;
pub const COMMUTE_BAD_MIN: f32 = 180.0;

/// [r25-commute] The commute part (`0..1`) of a trip to work of `minutes`.
pub fn commute_part_of(minutes: f32) -> f32 {
    1.0 - ((minutes - COMMUTE_FINE_MIN) / (COMMUTE_BAD_MIN - COMMUTE_FINE_MIN)).clamp(0.0, 1.0)
}

/// A household scoring under this at home is unhappy there, over
/// `CONTENT_SCORE` content (the count of unhappy days resets).
pub const UNHAPPY_SCORE: f32 = 0.5;
pub const CONTENT_SCORE: f32 = 0.6;
/// Unhappy days in a row before a household thinks of going, and its daily
/// chance then.
pub const UNHAPPY_LEAVE_DAYS: u8 = 5;
pub const UNHAPPY_LEAVE_CHANCE: f32 = 0.2;
/// Of this many households, at most one acts on its unhappiness a day.
pub const UNHAPPY_CAP_PER: usize = 400;
/// A better place in town counts only this much better (score).
pub const BETTER_PLACE_BY: f32 = 0.15;
/// Arrivals scale with the city's appeal: `pull = 1 + PULL_SLOPE * (appeal
/// - PULL_MID)`, within `PULL_MIN..PULL_MAX`.
pub const PULL_MID: f32 = 0.65;
pub const PULL_SLOPE: f32 = 1.5;
pub const PULL_MIN: f32 = 0.6;
pub const PULL_MAX: f32 = 1.4;
/// Rent areas: squares this wide (m), per tier.
pub const RENT_CELL: f32 = 400.0;
/// The vacancy rents settle at, how hard they follow it and how far they go.
pub const RENT_TARGET_VACANCY: f32 = 0.06;
pub const RENT_GAIN: f32 = 0.25;
pub const RENT_STEP_UP: f32 = 0.015;
pub const RENT_STEP_DOWN: f32 = 0.03;
pub const RENT_ADJ_MIN: f32 = -0.45;
pub const RENT_ADJ_MAX: f32 = 0.30;
/// Wages: the unfilled share of jobs a sector settles at, the jobless share
/// of the town that pushes pay down, the daily step and the bounds.
pub const WAGE_TARGET_VACANCY: f32 = 0.12;
pub const WAGE_TARGET_JOBLESS: f32 = 0.06;
pub const WAGE_STEP: f32 = 0.01;
/// Pay is sticky downward: it falls at most this much a day (a jobless
/// town alone does not make jobs, so cuts come slowly).
pub const WAGE_STEP_DOWN: f32 = 0.003;
pub const WAGE_ADJ_MIN: f32 = -0.15;
pub const WAGE_ADJ_MAX: f32 = 0.20;
/// Sectors whose pay the market sets (the city sets its own staff's).
pub const WAGE_SECTORS: [LandUse; 3] = [LandUse::Industrial, LandUse::Commercial, LandUse::Entertainment];
/// Market pay stays this share of the city's own pay at most (staffing
/// poaches only from jobs that pay less).
pub const WAGE_UNDER_CIVIC: f32 = 0.98;
/// The mood a household drifts back up to, and the share of the gap that
/// mends each day (below it; above it the old +0.01 a day stands).
pub const MOOD_REST: f32 = 0.6;
pub const MOOD_MEND: f32 = 0.08;

/// [r23-market] A sector's highest wage markup: `WAGE_ADJ_MAX`, and under
/// the city's pay (`WAGE_UNDER_CIVIC`).
pub fn wage_adj_max(lu: LandUse) -> f32 {
    let base = Building::base_wage(lu);
    if base <= 0.0 {
        return 0.0;
    }
    WAGE_ADJ_MAX.min(WAGE_UNDER_CIVIC * Building::base_wage(LandUse::Civic) / base - 1.0)
}

/// [r23-market] A day's mood change from home life: rent stress sours it,
/// otherwise it mends toward `MOOD_REST` (at least +0.01).
pub fn home_mood_step(mood: f32, rent_stressed: bool) -> f32 {
    if rent_stressed {
        -0.05
    } else {
        (MOOD_MEND * (MOOD_REST - mood)).max(0.01)
    }
}

/// [r23-market] The liveability and market state (saved; old saves load
/// with none, and pull 1 until the first midnight).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Liveability {
    /// Days in a row each household has been unhappy at home.
    pub unhappy_days: BTreeMap<HouseholdId, u8>,
    /// The city's appeal at the last midnight (0..1), its parts (mean over
    /// the households, `LiveFactor::index`) and the arrivals pull it gives.
    pub appeal: f32,
    pub parts: Vec<f32>,
    pub pull: f32,
    /// Households unhappy at home now (at the last midnight).
    pub unhappy_now: u32,
    /// Households that left town unhappy, by their worst factor, cumulative.
    pub left_by: Vec<u32>,
    /// Households that moved within town to a better place, cumulative.
    pub moved_better: u32,
    /// Arriving households by the best thing about their new home, and those
    /// who came with a job, cumulative.
    pub came_for: Vec<u32>,
    pub came_with_job: u32,
    pub arrived_households: u32,
    /// Wage markup per sector (`WAGE_SECTORS` x tier).
    pub wage_adj: Vec<f32>,
    /// Vacancy and mean rent markup by tier at the last midnight.
    pub vacancy: [f32; 3],
    pub rent_adj_mean: [f32; 3],
}

impl Liveability {
    /// Arrivals pull (1 before the first midnight).
    pub fn pull_or_one(&self) -> f32 {
        if self.pull > 0.0 {
            self.pull
        } else {
            1.0
        }
    }
    pub fn left_unhappy_total(&self) -> u32 {
        self.left_by.iter().sum()
    }
    fn bump(v: &mut Vec<u32>, i: usize) {
        if v.len() < LiveFactor::COUNT {
            v.resize(LiveFactor::COUNT, 0);
        }
        v[i] += 1;
    }
}

/// Weighted mean of the parts that apply (`None`: not this household's).
pub fn score_of(parts: &[Option<f32>; LiveFactor::COUNT]) -> f32 {
    let (mut s, mut w) = (0.0, 0.0);
    for f in LiveFactor::ALL {
        if let Some(v) = parts[f.index()] {
            s += v * f.weight();
            w += f.weight();
        }
    }
    if w > 0.0 {
        s / w
    } else {
        0.5
    }
}

/// The part that pulls the score down most (weight times shortfall).
pub fn worst_of(parts: &[Option<f32>; LiveFactor::COUNT]) -> LiveFactor {
    let mut best = (f32::MIN, LiveFactor::Mood);
    for f in LiveFactor::ALL {
        if let Some(v) = parts[f.index()] {
            let short = (1.0 - v) * f.weight();
            if short > best.0 {
                best = (short, f);
            }
        }
    }
    best.1
}

/// The best place part (what drew a newcomer): health, safety, parks, air,
/// schools for a family (rent and commute are why they took this home,
/// not why they came).
pub fn best_place_of(parts: &[Option<f32>; LiveFactor::COUNT]) -> LiveFactor {
    let mut best = (f32::MIN, LiveFactor::Safety);
    for f in [LiveFactor::Schools, LiveFactor::Health, LiveFactor::Safety, LiveFactor::Parks, LiveFactor::CleanAir] {
        if let Some(v) = parts[f.index()] {
            if v > best.0 {
                best = (v, f);
            }
        }
    }
    best.1
}

impl World {
    /// [r23-market] The place parts of a spot: health care, safety, parks,
    /// clean air (each 0..1).
    pub fn place_parts_at(&self, lot: LotId, p: Vec2) -> [f32; 4] {
        let health = self.services.coverage_of(lot, ServiceKind::Health).clamp(0.0, 1.0);
        let heat = self.society.crime.heat_at(p, crate::crime::FEAR_RADIUS);
        let safety = 1.0 - (heat / 3.0).clamp(0.0, 1.0);
        let parks = match self.land_value.access_at(p) {
            Some(a) => match a.park_min {
                Some(m) => 1.0 - ((m - 5.0) / 15.0).clamp(0.0, 1.0),
                None => 0.0,
            },
            None => 0.5,
        };
        let clean = 1.0 - (self.land_value.nuisance_at(p) / 0.3).clamp(0.0, 1.0);
        [health, safety, parks, clean]
    }

    /// [r23-market] A home's place parts as cached at midnight (neutral 0.5
    /// before the first).
    pub fn place_of(&self, b: BuildingId) -> [f32; 4] {
        self.buildings.get(b).and_then(|x| x.place).unwrap_or([0.5; 4])
    }

    /// [r23-market] A home's score for anyone (`family`: with the school
    /// part): its place, no mood, commute or rent.
    pub fn place_score(&self, b: BuildingId, family: bool) -> f32 {
        let p = self.place_of(b);
        let mut parts = [None; LiveFactor::COUNT];
        parts[LiveFactor::Health.index()] = Some(p[0]);
        parts[LiveFactor::Safety.index()] = Some(p[1]);
        parts[LiveFactor::Parks.index()] = Some(p[2]);
        parts[LiveFactor::CleanAir.index()] = Some(p[3]);
        if family {
            parts[LiveFactor::Schools.index()] = Some(self.buildings.get(b).map_or(0.0, |x| self.services.coverage_of(x.lot, ServiceKind::School).clamp(0.0, 1.0)));
        }
        score_of(&parts)
    }

    /// [r23-market] How life is for household `hid` at home `home`: every
    /// part that applies to it.
    pub fn household_live_parts(&self, hid: HouseholdId, home: BuildingId) -> [Option<f32>; LiveFactor::COUNT] {
        let mut parts = [None; LiveFactor::COUNT];
        let Some(hh) = self.households.get(hid) else { return parts };
        let Some(hb) = self.buildings.get(home) else { return parts };
        let p = self.place_of(home);
        parts[LiveFactor::Health.index()] = Some(p[0]);
        parts[LiveFactor::Safety.index()] = Some(p[1]);
        parts[LiveFactor::Parks.index()] = Some(p[2]);
        parts[LiveFactor::CleanAir.index()] = Some(p[3]);
        let members: Vec<&Citizen> = hh.members.iter().filter_map(|m| self.citizens.get(*m)).collect();
        let adults: Vec<&&Citizen> = members.iter().filter(|c| c.stage() != LifeStage::Child).collect();
        if !adults.is_empty() {
            parts[LiveFactor::Mood.index()] = Some(adults.iter().map(|c| c.mood).sum::<f32>() / adults.len() as f32);
        }
        if members.iter().any(|c| c.stage() == LifeStage::Child) {
            parts[LiveFactor::Schools.index()] = Some(self.services.coverage_of(hb.lot, ServiceKind::School).clamp(0.0, 1.0));
        }
        let home_at = self.lots.get(hb.lot).map(|l| l.center);
        // [r25-commute] Each worker's trip to work by its measured minutes
        // door to door (`commute_part_of`); by the straight line (as before)
        // until a trip from this home to this job has been timed.
        let jobs: Vec<f32> = hh
            .members
            .iter()
            .filter_map(|m| Some((*m, self.citizens.get(*m)?)))
            .filter_map(|(m, c)| {
                let w = c.work?;
                match c.commute.work_minutes_between(self.wheels_key(m)) {
                    0 => Some(1.0 - ((self.job_spot(w)?.distance(home_at?) / 1000.0 - 1.0) / 5.0).clamp(0.0, 1.0)),
                    min => Some(commute_part_of(min as f32)),
                }
            })
            .collect();
        if !jobs.is_empty() && self.island_of(home).is_none() {
            parts[LiveFactor::Commute.index()] = Some(jobs.iter().sum::<f32>() / jobs.len() as f32);
        }
        // [r24-stress] Calm counts once someone has been read at all.
        if let Some(st) = self.household_stress(hid).filter(|_| adults.iter().any(|c| c.stress.level > 0.0)) {
            parts[LiveFactor::Stress.index()] = Some(1.0 - st);
        }
        let income: f32 = members.iter().map(|c| c.income).sum();
        let rent = self.rent_due(hid, home);
        let share = if income > 0.0 { rent / income } else if rent > 0.0 { 1.0 } else { 0.0 };
        parts[LiveFactor::Rent.index()] = Some(1.0 - ((share - 0.3) / 0.3).clamp(0.0, 1.0));
        parts
    }

    /// [r23-market] Of `choices` (homes of one tier), the better places
    /// first: the top two thirds by place score (four at least).
    pub(in crate::world) fn better_places(&self, choices: Vec<BuildingId>, family: bool) -> Vec<BuildingId> {
        if choices.len() <= 6 {
            return choices;
        }
        let mut by: Vec<(f32, BuildingId)> = choices.iter().map(|b| (self.place_score(*b, family), *b)).collect();
        let (lo, hi) = by.iter().fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x.0), b.max(x.0)));
        if hi - lo < 0.05 {
            return choices;
        }
        by.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        by.truncate((by.len() * 2 / 3).max(4));
        by.into_iter().map(|x| x.1).collect()
    }

    /// [r23-market] A newcomer household has moved in: what drew it.
    pub(in crate::world) fn note_arrival(&mut self, hid: HouseholdId, home: BuildingId, with_job: bool) {
        let parts = self.household_live_parts(hid, home);
        let f = best_place_of(&parts);
        let l = &mut self.liveability;
        Liveability::bump(&mut l.came_for, f.index());
        l.arrived_households += 1;
        if with_job {
            l.came_with_job += 1;
        }
    }

    /// [r23-market] Midnight, after the households' own day: refresh every
    /// home's place, count who is unhappy at home and act on it, set the
    /// city's appeal and pull, then move rents and wages.
    pub(in crate::world) fn daily_liveability(&mut self) {
        // Places.
        let homes: Vec<(BuildingId, LotId, Vec2)> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.land_use == LandUse::Residential && b.homes > 0)
            .filter_map(|(id, b)| Some((id, b.lot, self.lots.get(b.lot)?.center)))
            .collect();
        for (id, lot, p) in homes {
            let parts = self.place_parts_at(lot, p);
            self.buildings[id].place = Some(parts);
        }
        // [r24-stress] Stress reads the fresh places; liveability reads it.
        crate::prof!("du_stress", self.daily_stress());
        self.live_and_markets();
    }

    /// [r23-market] `daily_liveability` after the places are refreshed.
    pub(in crate::world) fn live_and_markets(&mut self) {
        // Households.
        let today = self.clock.day();
        let hids: Vec<HouseholdId> = self.households.keys().collect();
        let mut sums = [0.0f32; LiveFactor::COUNT];
        let mut counts = [0u32; LiveFactor::COUNT];
        let (mut total, mut n) = (0.0f32, 0u32);
        let mut unhappy_now = 0u32;
        let mut going: Vec<(HouseholdId, BuildingId, f32, LiveFactor)> = Vec::new();
        let mut days: BTreeMap<HouseholdId, u8> = BTreeMap::new();
        for hid in hids {
            let Some(hh) = self.households.get(hid) else { continue };
            let Some(home) = hh.home.filter(|h| self.buildings.contains_key(*h)) else { continue };
            let parts = self.household_live_parts(hid, home);
            for f in LiveFactor::ALL {
                if let Some(v) = parts[f.index()] {
                    sums[f.index()] += v;
                    counts[f.index()] += 1;
                }
            }
            let score = score_of(&parts);
            total += score;
            n += 1;
            let before = self.liveability.unhappy_days.get(&hid).copied().unwrap_or(0);
            let d = if score < UNHAPPY_SCORE {
                before.saturating_add(1)
            } else if score > CONTENT_SCORE {
                0
            } else {
                before
            };
            if d > 0 {
                days.insert(hid, d);
            }
            if score < UNHAPPY_SCORE {
                unhappy_now += 1;
            }
            let settled = hh.moved_day + 3 <= today && hh.notice.is_none();
            let roll = unit(mix(hid.data().as_ffi() ^ 0x11FE_AB1E, today));
            if d >= UNHAPPY_LEAVE_DAYS && settled && roll < UNHAPPY_LEAVE_CHANCE {
                going.push((hid, home, score, worst_of(&parts)));
            }
        }
        self.liveability.unhappy_days = days;
        self.liveability.unhappy_now = unhappy_now;
        let appeal = if n > 0 { total / n as f32 } else { PULL_MID };
        self.liveability.appeal = appeal;
        self.liveability.parts = (0..LiveFactor::COUNT).map(|i| if counts[i] > 0 { sums[i] / counts[i] as f32 } else { 0.0 }).collect();
        self.liveability.pull = (1.0 + PULL_SLOPE * (appeal - PULL_MID)).clamp(PULL_MIN, PULL_MAX);
        // The unhappy act, a few a day: a better place in town, else away.
        // At most one household in `UNHAPPY_CAP_PER` a day, so a bad spell
        // thins a city rather than emptying it.
        let cap = (self.households.len() / UNHAPPY_CAP_PER).max(3);
        for (hid, home, score, worst) in going.into_iter().take(cap) {
            self.unhappy_move_or_leave(hid, home, score, worst);
        }
        self.rent_market();
        self.wage_market();
    }

    fn unhappy_move_or_leave(&mut self, hid: HouseholdId, home: BuildingId, score: f32, worst: LiveFactor) {
        let income = self.household_income(hid);
        let family = self.has_children(hid);
        let here = self.place_score(home, family);
        let want = here.max(score) + BETTER_PLACE_BY;
        let better = self.choose_home_where(income, None, family, &|w, b| b != home && w.place_score(b, family) >= want);
        let tick = self.clock.tick;
        if let Some(b) = better {
            self.move_household(hid, b, "Wanted a better place to live. Moved to {}.");
            self.liveability.moved_better += 1;
            self.liveability.unhappy_days.remove(&hid);
            return;
        }
        let members = self.households.get(hid).map(|h| h.members.clone()).unwrap_or_default();
        let why = match worst {
            LiveFactor::Mood => "Never been happy here.".to_string(),
            f => format!("Had enough of the {} here.", f.lack()),
        };
        for &m in &members {
            if let Some(c) = self.citizens.get_mut(m) {
                c.remember(tick, format!("{why} Leaving town."));
            }
        }
        Liveability::bump(&mut self.liveability.left_by, worst.index());
        self.liveability.unhappy_days.remove(&hid);
        self.emigrate_household(hid, crate::economy::LeaveReason::Unhappy);
    }

    /// [r23-market] (GAP-8) Rents follow the vacancy of their tier in their
    /// square: a step a day toward `RENT_TARGET_VACANCY`, bounded.
    fn rent_market(&mut self) {
        let mut groups: BTreeMap<(usize, i32, i32), (u32, u32)> = BTreeMap::new();
        let mut members: Vec<(BuildingId, (usize, i32, i32))> = Vec::new();
        // A markup belongs to the tier it was earned in: a home that changed
        // tier, or is no longer a home, starts again from none.
        for b in self.buildings.values_mut() {
            let home = b.land_use == LandUse::Residential && b.homes > 0;
            let key = if home { 1 + b.tier.index() as u8 } else { 0 };
            if b.rent_adj_tier != key {
                b.rent_adj_tier = key;
                if b.rent_adj != 0.0 {
                    b.rent_adj = 0.0;
                    let lv = b.land_value;
                    b.update_rent(lv);
                }
            }
        }
        for (id, b) in self.buildings.iter() {
            if b.land_use != LandUse::Residential || b.homes == 0 || !b.operating() || b.annex.is_some() {
                continue;
            }
            let Some(l) = self.lots.get(b.lot) else { continue };
            let key = (b.tier.index(), (l.center.x / RENT_CELL).floor() as i32, (l.center.y / RENT_CELL).floor() as i32);
            let g = groups.entry(key).or_default();
            g.0 += b.homes as u32;
            g.1 += b.free_homes() as u32;
            members.push((id, key));
        }
        let mut by_tier = [(0u32, 0u32); 3];
        for ((t, _, _), (homes, free)) in &groups {
            by_tier[*t].0 += homes;
            by_tier[*t].1 += free;
        }
        let mut adj_sum = [0.0f32; 3];
        let mut adj_n = [0u32; 3];
        for (id, key) in members {
            let (homes, free) = groups[&key];
            let vac = free as f32 / homes.max(1) as f32;
            let step = ((RENT_TARGET_VACANCY - vac) * RENT_GAIN).clamp(-RENT_STEP_DOWN, RENT_STEP_UP);
            let b = &mut self.buildings[id];
            b.rent_adj = (b.rent_adj + step).clamp(RENT_ADJ_MIN, RENT_ADJ_MAX);
            let lv = b.land_value;
            b.update_rent(lv);
            adj_sum[key.0] += b.rent_adj;
            adj_n[key.0] += 1;
        }
        for t in 0..3 {
            self.liveability.vacancy[t] = by_tier[t].1 as f32 / by_tier[t].0.max(1) as f32;
            self.liveability.rent_adj_mean[t] = if adj_n[t] > 0 { adj_sum[t] / adj_n[t] as f32 } else { 0.0 };
        }
    }

    /// [r23-market] (GAP-8) Wages follow each sector's unfilled jobs against
    /// the town's jobless, bounded.
    fn wage_market(&mut self) {
        let k = WAGE_SECTORS.len() * 3;
        if self.liveability.wage_adj.len() != k {
            self.liveability.wage_adj = vec![0.0; k];
        }
        let sector = |b: &Building| WAGE_SECTORS.iter().position(|lu| *lu == b.land_use).map(|i| i * 3 + b.tier.index());
        let mut jobs = vec![(0u32, 0u32); k];
        for b in self.buildings.values() {
            if b.jobs == 0 || !b.operating() || b.construction.is_some() || b.business.as_ref().is_some_and(|z| z.closed) {
                continue;
            }
            if let Some(s) = sector(b) {
                jobs[s].0 += b.jobs as u32;
                jobs[s].1 += b.free_jobs() as u32;
            }
        }
        let jobless = self.economy.unemployment_share();
        for s in 0..k {
            if jobs[s].0 == 0 {
                continue;
            }
            let vac = jobs[s].1 as f32 / jobs[s].0 as f32;
            let step = ((vac - WAGE_TARGET_VACANCY) * 0.05 - (jobless - WAGE_TARGET_JOBLESS) * 0.1).clamp(-WAGE_STEP_DOWN, WAGE_STEP);
            let max = wage_adj_max(WAGE_SECTORS[s / 3]);
            self.liveability.wage_adj[s] = (self.liveability.wage_adj[s] + step).clamp(WAGE_ADJ_MIN, max);
        }
        let adj = self.liveability.wage_adj.clone();
        for b in self.buildings.values_mut() {
            b.wage_adj = sector(b).map_or(0.0, |s| adj[s]);
        }
    }
}
