//! [r23-life] (GAP-2) People live whole lives: they age with the calendar,
//! children grow up into students and workers, grown children move out,
//! singles pair up, couples have children, the old retire and die, and an
//! illness nobody answers can kill. The systems are `impl World` in
//! `world/life.rs`, run at midnight (`daily_life`) and, for deaths from
//! an incident, the tick the incident closes (`settle_deaths`).
//!
//! **The game year.** A game day is about 96 real minutes at 1x, and a
//! city is played for tens of game days (Harvey's big city is at day 82).
//! With one year a day nobody would see a whole life in a tick of
//! history; with a real year nobody would ever see a child grow up. So a
//! year is [`DAYS_PER_YEAR`] (4) game days, one per season: a newborn is a
//! worker after 72 game days, a ten-year-old after 32, a 12-year-old
//! after 24, and a city played to day 80 has lived through 20 years. The
//! real rates (mortality and fertility by age, per year) are divided by
//! the game year to get the chance per game day, so the shape of a life
//! is real and only its clock is fast.
//!
//! Every roll is a hash of the person (or household) and the day, never
//! the world's random stream, so the dice of everything else roll as
//! before and the same city runs the same way twice.

use crate::citizens::CitizenId;
use serde::{Deserialize, Serialize};

/// Game days in one year of a citizen's life (see the module docs).
pub const DAYS_PER_YEAR: u64 = 4;

/// The largest household a birth is added to (the households that arrive
/// are one to five).
pub const MAX_HOUSEHOLD: usize = 6;

/// Grown children who move out (form their own household) in one night,
/// at most: a wave after a load is spread over a few nights.
pub const MOVE_OUTS_PER_DAY: usize = 40;

/// Couples who move in together in one night, at most.
pub const COUPLES_PER_DAY: usize = 20;

/// Ages a single adult may pair up with another single.
pub const PAIR_AGES: std::ops::RangeInclusive<u8> = 20..=45;
/// Chance a year that a single adult of [`PAIR_AGES`] moves in with
/// another single of about their age (real: a few percent of singles a
/// year start living together).
pub const PAIR_PER_YEAR: f32 = 0.06;
/// [r37-people] (audit #6) The largest age gap of a couple: singles
/// pairing up at midnight and two people courting after a talk alike.
pub const PAIR_AGE_GAP: u8 = 12;

/// [r37-people] (audit #6) Two people of an age to be a couple: both grown
/// up, at most [`PAIR_AGE_GAP`] years apart. The one rule for `pair_ups`
/// and for courting (`world/social`).
pub fn may_pair(age_a: u8, age_b: u8) -> bool {
    age_a >= crate::citizens::ADULT_AGE && age_b >= crate::citizens::ADULT_AGE && age_a.abs_diff(age_b) <= PAIR_AGE_GAP
}

/// Share of school leavers who study on (college, training) before they
/// look for work: about the real share of 18-21s in tertiary education.
pub const STUDY_SHARE: f32 = 0.45;
/// The age further study ends at.
pub const STUDY_UNTIL: u8 = 22;
/// Part-time pay while studying, as a share of gig money.
pub const STUDY_PAY: f32 = 0.4;
const STUDY_SALT: u64 = 0x57_0D_1E5;

/// [r37-people] (audit #7) Whether someone with `seed` goes on to study
/// after school ([`STUDY_SHARE`] of them, by a hash): asked once, when a
/// child of the town comes of age or a newcomer under [`STUDY_UNTIL`]
/// arrives. The answer is `Citizen::studies_until`.
pub fn studies_on(seed: u64) -> bool {
    crate::hash::unit(crate::hash::mix(seed ^ STUDY_SALT, 18)) < STUDY_SHARE
}

/// [r37-merge] Whether a newcomer of `age` with `seed` comes to town
/// studying: a grown-up under [`STUDY_UNTIL`] who [`studies_on`]. Asked
/// before they are picked a job (immigration) and when they are made
/// (`Citizen::newcomer` sets `studies_until` by it), so a studying
/// newcomer is never counted on a job, a builder's post or a wage.
pub fn arrives_studying(age: u8, seed: u64) -> bool {
    (crate::citizens::ADULT_AGE..STUDY_UNTIL).contains(&age) && studies_on(seed)
}

/// Ages a grown child moves out of the family home at.
pub const MOVE_OUT_AGES: std::ops::RangeInclusive<u8> = 18..=34;

/// Chance a year that a grown child with a job, living with a parent,
/// moves out once a home they can afford is free. Real: most leave
/// between 18 and 30, about a fifth a year in the mid twenties.
pub fn move_out_per_year(age: u8) -> f32 {
    match age {
        18..=20 => 0.10,
        21..=24 => 0.22,
        25..=29 => 0.30,
        30..=34 => 0.25,
        _ => 0.0,
    }
}

/// Chance of dying within the year at `age`: a period life table of a
/// rich country (about the EU / US average of both sexes, rounded).
pub fn mortality_per_year(age: u8) -> f32 {
    match age {
        0 => 0.004,
        1..=4 => 0.0002,
        5..=14 => 0.0001,
        15..=24 => 0.0006,
        25..=34 => 0.0010,
        35..=44 => 0.0017,
        45..=54 => 0.0038,
        55..=64 => 0.0085,
        65..=69 => 0.0140,
        70..=74 => 0.0220,
        75..=79 => 0.0370,
        80..=84 => 0.0650,
        85..=89 => 0.1150,
        90..=94 => 0.2000,
        95..=99 => 0.3200,
        _ => 0.4500,
    }
}

/// Births a year per woman of `age` (age-specific fertility, a rich
/// country with about 1.6 children per woman over a life).
pub fn fertility_per_year(age: u8) -> f32 {
    match age {
        15..=19 => 0.012,
        20..=24 => 0.050,
        25..=29 => 0.090,
        30..=34 => 0.100,
        35..=39 => 0.055,
        40..=44 => 0.012,
        45..=49 => 0.001,
        _ => 0.0,
    }
}

/// A yearly chance as the chance on one game day.
pub fn per_day(per_year: f32) -> f32 {
    per_year / DAYS_PER_YEAR as f32
}

/// The game day someone of `age` was born on, as of `today`, their
/// birthday spread over the year by their seed (so a city does not all
/// turn a year older on the same night).
pub fn born_day_for(age: u8, today: u64, seed: u64) -> i32 {
    let within = crate::hash::mix(seed, 0xB1_27_4D) % DAYS_PER_YEAR;
    (today as i64 - age as i64 * DAYS_PER_YEAR as i64 - within as i64) as i32
}

/// Age in whole years on `today` of someone born on `born`.
pub fn age_on(born: i32, today: u64) -> u8 {
    ((today as i64 - born as i64).max(0) / DAYS_PER_YEAR as i64).min(u8::MAX as i64) as u8
}

/// Why someone died.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeathCause {
    /// Old age and the illnesses of age: the life table.
    Natural,
    /// Fell ill, called 911 and nobody came.
    Untreated,
    /// The ambulance came, too late.
    LateHelp,
}

impl DeathCause {
    pub const ALL: [DeathCause; 3] = [DeathCause::Natural, DeathCause::Untreated, DeathCause::LateHelp];

    pub fn index(self) -> usize {
        match self {
            DeathCause::Natural => 0,
            DeathCause::Untreated => 1,
            DeathCause::LateHelp => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DeathCause::Natural => "natural causes",
            DeathCause::Untreated => "illness, no ambulance came",
            DeathCause::LateHelp => "illness, help came too late",
        }
    }
}

/// Chance a patient dies when nobody answered their call, at `age`.
pub fn untreated_death_chance(age: u8) -> f32 {
    (0.05 + 3.0 * mortality_per_year(age)).min(0.6)
}

/// Chance a treated patient dies because help took `minutes` from the
/// call to reach them (none within half an hour).
pub fn late_death_chance(age: u8, minutes: u64) -> f32 {
    if minutes <= 30 {
        return 0.0;
    }
    let late = ((minutes - 30) as f32 / 60.0).min(1.0);
    ((0.01 + mortality_per_year(age)) * late).min(0.3)
}

/// One day's (or the total's) life events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LifeCounts {
    pub births: u32,
    /// By [`DeathCause::index`].
    pub deaths: [u32; 3],
    /// Grown children who moved out into a home of their own.
    pub moved_out: u32,
    /// Two singles who moved in together.
    pub couples: u32,
    /// Children who turned 18 (and look for work or study).
    pub came_of_age: u32,
    /// School leavers who finished further study and look for work.
    pub graduated: u32,
    pub retired: u32,
    /// Children left with no grown-up, gone to family out of town.
    pub orphans_left: u32,
    /// Grown children who wanted to move out and found no home.
    pub no_home: u32,
}

impl LifeCounts {
    pub fn deaths_total(&self) -> u32 {
        self.deaths.iter().sum()
    }

    fn add(&mut self, o: &LifeCounts) {
        self.births += o.births;
        for (a, b) in self.deaths.iter_mut().zip(o.deaths) {
            *a += b;
        }
        self.moved_out += o.moved_out;
        self.couples += o.couples;
        self.came_of_age += o.came_of_age;
        self.graduated += o.graduated;
        self.retired += o.retired;
        self.orphans_left += o.orphans_left;
        self.no_home += o.no_home;
    }
}

/// [r23-life] The city's life events: today's so far, yesterday's, all
/// time, and the deaths waiting for the end of the tick. Saved inside
/// `Society`; old saves start at zero.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Life {
    pub today: LifeCounts,
    pub yesterday: LifeCounts,
    pub total: LifeCounts,
    /// Patients who died of an incident this tick, removed once the
    /// services have finished with them (`World::settle_deaths`).
    pub pending: Vec<(CitizenId, DeathCause)>,
}

impl Life {
    /// The day is over: today's counts become yesterday's.
    pub fn roll(&mut self) {
        self.total.add(&self.today);
        self.yesterday = std::mem::take(&mut self.today);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birth_days_give_back_the_age() {
        for seed in [1u64, 77, 123_456] {
            for age in [0u8, 5, 17, 18, 40, 66, 67, 95] {
                for today in [0u64, 3, 82, 400] {
                    let born = born_day_for(age, today, seed);
                    assert_eq!(age_on(born, today), age, "seed {seed} age {age} day {today}");
                    // A year of game days later, a year older.
                    assert_eq!(age_on(born, today + DAYS_PER_YEAR), age + 1);
                }
            }
        }
    }

    #[test]
    fn rates_are_real_shaped() {
        // A lifetime of fertility is about 1.6 children per woman.
        let tfr: f32 = (0..=60u8).map(fertility_per_year).sum();
        assert!((1.4..1.8).contains(&tfr), "TFR {tfr}");
        // Mortality rises with age past childhood.
        let q: Vec<f32> = [10u8, 30, 50, 70, 90].iter().map(|&a| mortality_per_year(a)).collect();
        assert!(q.windows(2).all(|w| w[0] < w[1]), "{q:?}");
        // About four in five born live to 70 at these rates.
        let alive70: f32 = (0..70u8).map(|a| 1.0 - mortality_per_year(a)).product();
        assert!((0.75..0.92).contains(&alive70), "to 70: {alive70}");
        assert!(untreated_death_chance(80) > untreated_death_chance(30));
        assert_eq!(late_death_chance(50, 20), 0.0);
        assert!(late_death_chance(50, 120) > late_death_chance(50, 45));
    }
}
