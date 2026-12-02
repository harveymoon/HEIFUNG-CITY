//! [r24-stress] Stress: a slow, lasting load on each grown-up (Harvey
//! 2026-11-30: "some people in toxic or loud areas, hard commutes or
//! difficult jobs might just be more stressed").
//!
//! Every midnight each adult's day is read as a handful of strains, each
//! `0..1`, with real-world anchors:
//! - noise at home, day-evening-night level (Lden, dB) against the WHO 2018
//!   Environmental Noise Guidelines for Europe: road 53 dB, rail 54,
//!   aircraft 45; nightlife counted as night noise against Lnight 40 (the
//!   WHO 2009 night-noise guideline); building sites against 55 dB by day.
//!   A strain of 1 is 15 dB over the guideline (the band in which the WHO
//!   reviews find "highly annoyed" shares climbing steeply);
//! - air pollution at home (plants, works, the dirt of industry next door,
//!   exhaust from busy roads);
//! - the trip to work (an hour each way beyond the first half hour is a
//!   strain of 1: the commuting-stress studies find well-being falling
//!   with every extra 20-30 minutes) and jams on it. [r25-realmin] In real
//!   minutes, as the trip really passes (`WorldConfig::real_minutes`): the
//!   clock runs 15 times faster than the motion, and a 7-minute commute
//!   read off the clock was 100 minutes and full commute stress;
//! - job strain after Karasek's demand-control model: night shifts, heavy
//!   or hazardous work with little say, long hours;
//! - money worry: rent eating the pay, debt, being out of work;
//! - crowding at home, and fear of crime round it.
//!
//! Eased by a park within a walk, quiet, an outing (a park, a bench, a
//! venue) in the last day, and the people round them (household, friends).
//!
//! The day's load is a target the stress level moves toward, slowly:
//! `BUILD` of the gap a day up (a week or two to build), `EASE` down. Each
//! person's sensitivity varies a little by their seed. Pure functions
//! here; the world reads the city and applies the effects in
//! `world/stress.rs`. No random numbers: deterministic.

use serde::{Deserialize, Serialize};

/// At or over this a person is "stressed" (the map, the counts).
pub const STRESSED: f32 = 0.5;
/// Share of the gap to the day's target the level moves up a day, and down.
pub const BUILD: f32 = 0.15;
pub const EASE: f32 = 0.10;

/// WHO 2018 guideline levels (Lden, dB) and the night limit.
pub const ROAD_GUIDE: f32 = 53.0;
pub const RAIL_GUIDE: f32 = 54.0;
pub const AIR_GUIDE: f32 = 45.0;
pub const NIGHT_GUIDE: f32 = 40.0;
pub const SITE_GUIDE: f32 = 55.0;
/// dB over the guideline that is a full noise strain.
pub const NOISE_SPAN: f32 = 15.0;

/// Effects, all small and bounded.
/// Mood lost a night at full stress (mood mends ~8% of the gap a night
/// below 0.6, so this settles a fully stressed person ~0.25 lower).
pub const MOOD_COST: f32 = 0.02;
/// Illness risk at full stress, times (chronic stress roughly doubles
/// infections in the cold studies; half of that here).
pub const SICK_LIFT: f32 = 0.6;
/// Daily chance of a sick day at full stress (by the square of the level:
/// 1.5% a day at 0.5). UK HSE: stress, depression and anxiety are about
/// half the working days lost to ill health.
pub const SICK_DAY_MAX: f32 = 0.06;
/// Output lost by a stressed worker at work (presenteeism), at full stress.
pub const OUTPUT_COST: f32 = 0.15;
/// Over this, with their job among the causes, a worker may quit: daily
/// chance at full stress.
pub const QUIT_AT: f32 = 0.7;
pub const QUIT_CHANCE: f32 = 0.03;
/// Drivers' patience lost at full stress (anger starts sooner).
pub const PATIENCE_COST: f32 = 0.4;
/// Crime at a home at full stress of its residents, times.
pub const CRIME_LIFT: f32 = 0.3;

/// Why someone is stressed. Appended only: saves store the index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Cause {
    RoadNoise,
    RailNoise,
    AircraftNoise,
    Nightlife,
    Building,
    Pollution,
    Commute,
    Jams,
    NightShifts,
    HardWork,
    LongHours,
    Rent,
    Debt,
    NoJob,
    Crowding,
    Crime,
}

impl Cause {
    pub const COUNT: usize = 16;
    pub const ALL: [Cause; Self::COUNT] = [
        Self::RoadNoise,
        Self::RailNoise,
        Self::AircraftNoise,
        Self::Nightlife,
        Self::Building,
        Self::Pollution,
        Self::Commute,
        Self::Jams,
        Self::NightShifts,
        Self::HardWork,
        Self::LongHours,
        Self::Rent,
        Self::Debt,
        Self::NoJob,
        Self::Crowding,
        Self::Crime,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::RoadNoise => "road_noise",
            Self::RailNoise => "rail_noise",
            Self::AircraftNoise => "aircraft_noise",
            Self::Nightlife => "nightlife",
            Self::Building => "building_work",
            Self::Pollution => "pollution",
            Self::Commute => "commute",
            Self::Jams => "jams",
            Self::NightShifts => "night_shifts",
            Self::HardWork => "hard_work",
            Self::LongHours => "long_hours",
            Self::Rent => "rent",
            Self::Debt => "debt",
            Self::NoJob => "no_job",
            Self::Crowding => "crowding",
            Self::Crime => "crime",
        }
    }
    /// For "stressed: noisy street, 90-minute commute, night shifts".
    pub fn label(self) -> &'static str {
        match self {
            Self::RoadNoise => "noisy street",
            Self::RailNoise => "trains by the window",
            Self::AircraftNoise => "under the flight path",
            Self::Nightlife => "loud nights",
            Self::Building => "building work next door",
            Self::Pollution => "dirty air",
            Self::Commute => "long commute",
            Self::Jams => "jams on the way",
            Self::NightShifts => "night shifts",
            Self::HardWork => "hard job",
            Self::LongHours => "long hours",
            Self::Rent => "rent",
            Self::Debt => "debt",
            Self::NoJob => "out of work",
            Self::Crowding => "crowded home",
            Self::Crime => "crime nearby",
        }
    }
    /// The job's own strains (a quit is about these).
    pub fn is_job(self) -> bool {
        matches!(self, Self::NightShifts | Self::HardWork | Self::LongHours | Self::Commute | Self::Jams)
    }
    fn from_index(i: u8) -> Option<Cause> {
        Self::ALL.get(i as usize).copied()
    }
}

/// One person's stress (saved; old saves load calm).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stress {
    /// `0..1`.
    pub level: f32,
    /// The top causes at the last midnight, biggest first (`Cause` indices).
    pub causes: Vec<u8>,
    /// Off sick on this day (game day plus one; 0: not).
    pub sick_day: u32,
    /// Last day (plus one) they had an outing: a park, a bench, a venue.
    pub outing_day: u32,
    /// Minutes of the last trip to work, for the card ("90-minute commute").
    /// [r25-realmin] Real minutes (`WorldConfig::real_minutes`); a save
    /// from before held clock minutes, converted on load (`after_load`).
    pub commute_min: u16,
}

impl Stress {
    pub fn is_calm(&self) -> bool {
        *self == Stress::default()
    }
    pub fn causes(&self) -> impl Iterator<Item = Cause> + '_ {
        self.causes.iter().filter_map(|i| Cause::from_index(*i))
    }
    pub fn off_sick(&self, day: u64) -> bool {
        self.sick_day != 0 && self.sick_day as u64 == day + 1
    }
    /// "stressed: noisy street, 90-minute commute, night shifts", or
    /// `None` while calm.
    pub fn line(&self) -> Option<String> {
        if self.level < 0.2 {
            return None;
        }
        let word = if self.level >= 0.75 {
            "very stressed"
        } else if self.level >= STRESSED {
            "stressed"
        } else {
            "a bit stressed"
        };
        let why: Vec<String> = self
            .causes()
            .map(|c| match c {
                Cause::Commute if self.commute_min > 0 => format!("{}-minute commute", self.commute_min),
                c => c.label().to_string(),
            })
            .collect();
        Some(if why.is_empty() { word.to_string() } else { format!("{word}: {}", why.join(", ")) })
    }
}

/// What a home is like to live in, measured at midnight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HomeExposure {
    /// Lden at the home's front, by source (dB; 0: none).
    pub road_db: f32,
    pub rail_db: f32,
    pub air_db: f32,
    /// Lnight from loud venues.
    pub night_db: f32,
    /// Building sites by day.
    pub site_db: f32,
    /// Air pollution `0..1`.
    pub dirty_air: f32,
    /// Fear of crime round it `0..1` (`1 - safety`).
    pub crime: f32,
    /// A park within a walk `0..1` (the place's parks part).
    pub green: f32,
}

impl HomeExposure {
    /// The loudest source over its guideline: (strain `0..1`, cause).
    pub fn noise(&self) -> (f32, Cause) {
        let over = [
            (self.road_db - ROAD_GUIDE, Cause::RoadNoise),
            (self.rail_db - RAIL_GUIDE, Cause::RailNoise),
            (self.air_db - AIR_GUIDE, Cause::AircraftNoise),
            (self.night_db - NIGHT_GUIDE, Cause::Nightlife),
            (self.site_db - SITE_GUIDE, Cause::Building),
        ];
        let mut best = (f32::MIN, Cause::RoadNoise);
        for (d, c) in over {
            if d > best.0 {
                best = (d, c);
            }
        }
        ((best.0 / NOISE_SPAN).clamp(0.0, 1.0), best.1)
    }
}

/// A person's day, the inputs to the strains (the world fills it in).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Day {
    pub home: HomeExposure,
    /// One-way minutes of the trip to work (0: no job or not measured).
    /// [r25-realmin] Real minutes, not clock minutes.
    pub commute_min: f32,
    /// Remembered pain of driving (bad half-hours over the expected).
    pub jam_pain: f32,
    pub has_job: bool,
    /// Out of work while able to work (not retired, not studying).
    pub jobless: bool,
    /// The shift runs through the small hours.
    pub night_shift: bool,
    /// Hours a shift.
    pub shift_hours: f32,
    /// The job's own strain, `0..1` (`role_strain`).
    pub job_strain: f32,
    pub rent_stress_days: u8,
    /// Debt against a day's income (`0..`).
    pub debt_days: f32,
    /// People per home over what the tier is built for (`0..`).
    pub crowding: f32,
    /// Others at home and friends round.
    pub support: u32,
    pub outing: bool,
    /// Personal sensitivity, `0.8..1.2`.
    pub sensitivity: f32,
}

/// The weight of each part in the day's load.
pub const W_NOISE: f32 = 0.30;
pub const W_AIR: f32 = 0.15;
pub const W_COMMUTE: f32 = 0.25;
pub const W_JOB: f32 = 0.30;
pub const W_MONEY: f32 = 0.30;
pub const W_CROWD: f32 = 0.10;
pub const W_CRIME: f32 = 0.20;

/// The day's load: the target the level moves toward (`0..1`), and the
/// causes with their shares, biggest first.
pub fn day_load(d: &Day) -> (f32, Vec<(Cause, f32)>) {
    let mut parts: Vec<(Cause, f32)> = Vec::with_capacity(8);
    let (noise, nc) = d.home.noise();
    parts.push((nc, W_NOISE * noise));
    parts.push((Cause::Pollution, W_AIR * d.home.dirty_air.clamp(0.0, 1.0)));
    if d.has_job {
        parts.push((Cause::Commute, W_COMMUTE * ((d.commute_min - 30.0) / 60.0).clamp(0.0, 1.0)));
        parts.push((Cause::Jams, W_COMMUTE * 0.5 * (d.jam_pain / 2.0).clamp(0.0, 1.0)));
        if d.night_shift {
            parts.push((Cause::NightShifts, W_JOB * 0.6));
        }
        parts.push((Cause::HardWork, W_JOB * d.job_strain.clamp(0.0, 1.0)));
        parts.push((Cause::LongHours, W_JOB * ((d.shift_hours - 9.0) / 3.0).clamp(0.0, 1.0) * 0.5));
    }
    if d.jobless {
        parts.push((Cause::NoJob, W_MONEY * 0.6));
    }
    if d.rent_stress_days > 0 {
        parts.push((Cause::Rent, W_MONEY * (0.4 + 0.1 * d.rent_stress_days as f32).min(1.0)));
    }
    parts.push((Cause::Debt, W_MONEY * (d.debt_days / 10.0).clamp(0.0, 1.0)));
    parts.push((Cause::Crowding, W_CROWD * d.crowding.clamp(0.0, 1.0)));
    parts.push((Cause::Crime, W_CRIME * ((d.home.crime - 0.1) / 0.7).clamp(0.0, 1.0)));
    parts.retain(|p| p.1 > 1e-4);
    let raw: f32 = parts.iter().map(|p| p.1).sum();
    // Eased by green and quiet, an outing, people round them.
    let mut ease = 0.08 * d.home.green.clamp(0.0, 1.0);
    if noise <= 0.0 {
        ease += 0.03;
    }
    if d.outing {
        ease += 0.05;
    }
    ease += (0.03 * d.support as f32).min(0.09);
    let target = ((raw - ease) * d.sensitivity.clamp(0.5, 1.5)).clamp(0.0, 1.0);
    parts.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    (target, parts)
}

/// The level after a day at `target`: up by `BUILD` of the gap, down by `EASE`.
pub fn step_level(level: f32, target: f32) -> f32 {
    let k = if target > level { BUILD } else { EASE };
    (level + (target - level) * k).clamp(0.0, 1.0)
}

/// The top causes worth naming (at most three, each at least `0.03` of load).
pub fn top_causes(parts: &[(Cause, f32)]) -> Vec<u8> {
    parts.iter().filter(|p| p.1 >= 0.03).take(3).map(|p| p.0.index() as u8).collect()
}

/// Personal sensitivity from the seed: `0.8..1.2`.
pub fn sensitivity(seed: u64) -> f32 {
    0.8 + 0.4 * crate::hash::unit(crate::hash::mix(seed, 0x57E5_5ED))
}

/// Job strain by role, after Karasek: high demand with little control
/// (heavy, hazardous or relentless work) high; skilled work with a say low.
pub fn role_strain(role: Option<crate::roles::Role>) -> f32 {
    use crate::roles::Role::*;
    let Some(r) = role else { return 0.2 };
    match r {
        Miner | Docker | SiteWorker | FarmHand | KitchenPorter | BinCollector | WarehouseWorker | Sorter | Fisher | Deckhand => 0.6,
        Firefighter | Paramedic | Nurse | PoliceOfficer | PrisonGuard | CallTaker | Bouncer | MachineOperator | CraneOperator | TruckDriver | DeliveryDriver | CabDriver | TowDriver | PlantOperator | AirTrafficController => 0.5,
        Cashier | ShelfStacker | Waiter | Cook | Housekeeper | BusDriver | TrainDriver | ParkingAttendant | ParkingOfficer | Doctor | Teacher | Butcher | Baker | Tradesperson | Mechanic | SecurityGuard | Dispatcher | StationStaff | FerryCrew | GroundCrew | CheckInAgent | TeachingAssistant => 0.35,
        _ => 0.15,
    }
}

/// Lden (dB) at `r` metres from a street piece `len` metres long carrying
/// `vehicles` a day (a point source per piece; summed over the pieces of a
/// long straight road it gives 28 + 10 log10(AADT) at 10 m, falling 3 dB
/// a doubling, plus 0.04 dB/m for buildings and ground in the way). The
/// intensity, not dB: sum over pieces, then `to_db`.
pub fn road_intensity(vehicles: f32, len: f32, r: f32, fast: bool) -> f32 {
    if vehicles <= 0.0 {
        return 0.0;
    }
    let r = r.max(8.0);
    let k = if fast { 2.0 } else { 1.0 };
    2002.0 * vehicles * k * len / (r * r) * 10f32.powf(-0.004 * (r - 15.0).max(0.0))
}

/// Rail: `trains` a day, at `r` metres (63 dB Lden at 25 m for 100 trains).
pub fn rail_intensity(trains: f32, len: f32, r: f32) -> f32 {
    if trains <= 0.0 {
        return 0.0;
    }
    let r = r.max(10.0);
    // A long line at 25 m: K * trains * pi / 25 = 10^6.3 at 100 trains.
    let k = 10f32.powf(6.3) * 25.0 / (100.0 * std::f32::consts::PI);
    k * trains * len / (r * r) * 10f32.powf(-0.004 * (r - 15.0).max(0.0))
}

/// dB from a summed intensity (0 for none).
pub fn to_db(i: f32) -> f32 {
    if i <= 1.0 {
        0.0
    } else {
        10.0 * i.log10()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_road_is_about_68_db_at_10_m_and_quieter_further_off() {
        // A long straight road of 10,000 vehicles a day, cut in 20 m pieces.
        let at = |r0: f32| {
            let mut i = 0.0;
            let mut x = -2000.0f32;
            while x < 2000.0 {
                i += road_intensity(10_000.0, 20.0, (r0 * r0 + (x + 10.0) * (x + 10.0)).sqrt(), false);
                x += 20.0;
            }
            to_db(i)
        };
        let l10 = at(10.0);
        assert!((66.0..70.0).contains(&l10), "{l10}");
        let l80 = at(80.0);
        assert!(l80 < l10 - 8.0 && l80 > 45.0, "{l80}");
        assert_eq!(to_db(road_intensity(0.0, 20.0, 10.0, false)), 0.0);
    }

    #[test]
    fn a_quiet_green_home_with_a_short_commute_is_calm() {
        let d = Day { home: HomeExposure { road_db: 48.0, green: 1.0, ..Default::default() }, commute_min: 15.0, has_job: true, job_strain: 0.15, support: 2, outing: true, sensitivity: 1.0, ..Default::default() };
        let (t, _) = day_load(&d);
        assert_eq!(t, 0.0);
    }

    #[test]
    fn a_loud_street_a_long_commute_and_night_shifts_stress_and_are_named() {
        let d = Day { home: HomeExposure { road_db: 70.0, ..Default::default() }, commute_min: 90.0, has_job: true, night_shift: true, job_strain: 0.6, shift_hours: 8.0, sensitivity: 1.0, ..Default::default() };
        let (t, parts) = day_load(&d);
        assert!(t > 0.6, "{t}");
        let top: Vec<Cause> = top_causes(&parts).into_iter().map(|i| Cause::ALL[i as usize]).collect();
        assert_eq!(top.len(), 3);
        assert!(top.contains(&Cause::RoadNoise) && top.contains(&Cause::Commute), "{top:?}");
        let s = Stress { level: 0.6, causes: top_causes(&parts), commute_min: 90, ..Default::default() };
        let line = s.line().unwrap();
        assert!(line.starts_with("stressed: ") && line.contains("90-minute commute"), "{line}");
    }

    #[test]
    fn stress_builds_over_days_and_eases_over_days() {
        let mut l = 0.0;
        for _ in 0..5 {
            l = step_level(l, 1.0);
        }
        assert!(l > 0.5 && l < 0.6, "{l}");
        for _ in 0..5 {
            l = step_level(l, 0.0);
        }
        assert!(l > 0.25 && l < 0.35, "{l}");
        assert!(Stress::default().is_calm() && Stress::default().line().is_none());
    }
}
