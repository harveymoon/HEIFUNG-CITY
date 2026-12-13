//! [r34-wild] The wild: campgrounds, National Parks and wildfire. The data;
//! the World side is `world/camping.rs`, `world/national_park.rs` and
//! `world/wildfire.rs`.
//!
//! - **Campgrounds** (Build, Attractions): a park-sized ground of pitches
//!   beside a walking path or trail. Locals go camping for a night or two
//!   as a holiday (real citizens: they leave home in the afternoon, sleep
//!   at the campground, come home in the morning), tourists book a pitch
//!   as their bed in town; both pay the nightly fee to the city. A
//!   campfire burns at every taken pitch in the evening, out by morning.
//!   Separate from the street camps of the unhoused (`crate::homeless`).
//! - **National Parks** (Zone, Park: National Park): protected land, left
//!   as it lies like a nature park (`crate::nature_park`), with lookouts at
//!   the best views, cabins, a campground, a visitor centre and car park at
//!   the entrance; rangers on the city's payroll; visitors from town and
//!   tourists drawn by its scenery; entry and cabin fees to the city.
//! - **Wildfire**: in dry, windy weather a campfire may start a brush fire
//!   that creeps through grass and trees until the fire service puts it
//!   out; the ground stays burnt and grows back (`crate::vegetation`, the
//!   one store of lost trees). Campfires are banned on
//!   high-risk days.

use crate::buildings::BuildingId;
use crate::citizens::CitizenId;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ── campgrounds ─────────────────────────────────────────────────────────────

/// Ground per pitch, m² (a 10-12 m tent or camper site with its share of
/// the loop road and the space between: US park campgrounds hold 15-40
/// sites a hectare).
pub const PITCH_AREA: f32 = 300.0;
/// Spacing of the pitch grid, metres.
pub const PITCH_SPACING: f32 = 13.0;
/// Smallest campground: a few pitches round a loop (0.15 ha; small US
/// public campgrounds run from a handful of sites).
pub const MIN_AREA: f32 = 1500.0;
/// Most pitches one campground lays out.
pub const MAX_PITCHES: usize = 80;
/// The share of a campground's pitches tourists may book ahead (the rest
/// are kept for locals turning up).
pub const TOURIST_SHARE: f32 = 0.5;
/// The nightly fee for a pitch (US public campgrounds charge 20-40 USD).
pub const NIGHT_FEE: f32 = 28.0;
/// What a campground costs to lay out, and its upkeep a day.
pub const COST: f32 = 45_000.0;
pub const UPKEEP_PER_DAY: f32 = 90.0;
/// A camp host and a cleaner.
pub const JOBS: u16 = 2;
/// How far from the campground's path its lot may be to count as beside
/// it, metres.
pub const PATH_REACH: f32 = 8.0;
/// Locals who think of camping live within this of it (metres): a drive.
pub const CATCHMENT: f32 = 9_000.0;
/// [r37-wild] (item 43) An evening fire out in the open: a campground's
/// campfires or a beach's bonfire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenFire {
    Campfire,
    Bonfire,
}

/// Evening fires are lit from this hour (of the day).
pub const FIRE_FROM: f32 = 19.0;

impl OpenFire {
    /// Hours it burns from [`FIRE_FROM`]: campfires until 01:00, a beach's
    /// bonfire until 23:30 (`shore::beach_nightfall` sends its group home).
    pub fn burns_for(self) -> f32 {
        match self {
            OpenFire::Campfire => 6.0,
            OpenFire::Bonfire => 4.5,
        }
    }
}

/// [r37-wild] (item 43) The one rule for an evening fire: is a fire of
/// `kind` lit at `hour` (of the day, fractional) with the day's campfire
/// ban `ban` (`Wild::ban`)? None on a ban day, beach bonfires too (they
/// burnt through the ban before, with their own hours).
pub fn evening_fire_lit(kind: OpenFire, hour: f32, ban: bool) -> bool {
    !ban && (hour - FIRE_FROM).rem_euclid(24.0) < kind.burns_for()
}

/// One pitch: where, which way it faces, and whether it is a camper-van
/// pitch (gravel pad) or a tent pitch.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pitch {
    pub at: Vec2,
    pub facing: f32,
    pub camper: bool,
}

/// A campground's state: its pitches and books.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Campground {
    pub pitches: Vec<Pitch>,
    /// The order pitches are let in (a shuffle by hash, so a half-full
    /// ground is not filled from one corner).
    pub order: Vec<u16>,
    /// In a National Park (its campground).
    pub in_park: bool,
    /// [r37-wild] (item 57) Its books: the nights' takings, and its
    /// guest-nights all time as its visits.
    pub book: crate::attractions::SiteBook,
    pub guests_last_night: u16,
    /// An old save's books (moved into `book` by the save migration 21).
    #[serde(rename = "takings_today", skip_serializing)]
    pub(crate) legacy_takings_today: f32,
    #[serde(rename = "takings_yesterday", skip_serializing)]
    pub(crate) legacy_takings_yesterday: f32,
    #[serde(rename = "takings_total", skip_serializing)]
    pub(crate) legacy_takings_total: f64,
    #[serde(rename = "nights_total", skip_serializing)]
    pub(crate) legacy_nights_total: u64,
}

/// [r34-wild] A campground in numbers (the inspector, `inspect`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CampReport {
    pub pitches: u16,
    pub camper_pitches: u16,
    pub taken: u16,
    pub free: u16,
    pub locals_tonight: u16,
    pub tourists_tonight: u16,
    pub guests_last_night: u16,
    pub night_fee: f32,
    pub takings_today: f32,
    pub takings_yesterday: f32,
    pub takings_total: f64,
    pub nights_total: u64,
    pub campfires_now: u16,
    pub campfire_ban: bool,
    pub fire_risk: f32,
    pub in_national_park: bool,
}

/// A local's camping trip.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampTrip {
    pub citizen: CitizenId,
    pub ground: BuildingId,
    pub nights: u8,
    /// When they set off, and (once there) when they go home.
    pub since: u64,
    #[serde(default)]
    pub until: Option<u64>,
}

// ── national parks ──────────────────────────────────────────────────────────

/// The Zone tool's sub-zone of park land that makes a National Park.
pub const NATIONAL_SUBZONE: &str = "national";
/// Entry fee a visitor pays at the gate (US national parks: 15-35 USD a
/// person or vehicle).
pub const ENTRY_FEE: f32 = 15.0;
/// A night in a park cabin.
pub const CABIN_FEE: f32 = 85.0;
/// Rangers: one per this much park, m² (US parks run one ranger to a few
/// square km; a game park is small and busy), at least two.
pub const RANGER_AREA: f32 = 150_000.0;
pub const MIN_RANGERS: u16 = 2;
pub const MAX_RANGERS: u16 = 24;

/// What a National Park holds besides its trails (laid out over its lots
/// by `world/national_park.rs`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NationalPark {
    /// Its lots (its name is its park's, `World::parks`: one name, so a
    /// renamed park's National Park follows).
    pub lots: Vec<crate::zoning::LotId>,
    pub area: f32,
    /// The entrance: the visitor centre (and which way it faces) and the
    /// car park beside it.
    pub visitor_centre: Option<(Vec2, f32)>,
    pub car_park: Option<(Vec2, f32)>,
    /// Lookouts at the best views (high ground, cliff edges): place and
    /// the way they look.
    pub lookouts: Vec<(Vec2, f32)>,
    /// Cabins to rent.
    pub cabins: Vec<(Vec2, f32)>,
    /// Its scenery, 0..1 (relief, cliffs, rock, woods, water).
    pub scenery: f32,
    pub rangers: u16,
    /// [r37-wild] (item 57) Its books: visitors at the gate (locals and
    /// tourists), the entry fees and cabin nights taken.
    pub book: crate::attractions::SiteBook,
    /// An old save's books (moved into `book` by the save migration 21).
    #[serde(rename = "visitors_today", skip_serializing)]
    pub(crate) legacy_visitors_today: u32,
    #[serde(rename = "visitors_yesterday", skip_serializing)]
    pub(crate) legacy_visitors_yesterday: u32,
    #[serde(rename = "tourists_today", skip_serializing)]
    pub(crate) legacy_tourists_today: u32,
    #[serde(rename = "fees_today", skip_serializing)]
    pub(crate) legacy_fees_today: f32,
    #[serde(rename = "fees_yesterday", skip_serializing)]
    pub(crate) legacy_fees_yesterday: f32,
    #[serde(rename = "fees_total", skip_serializing)]
    pub(crate) legacy_fees_total: f64,
}

impl NationalPark {
    /// This park laid out anew, keeping `old`'s books: its book, and an old
    /// save's book fields too ([r37-merge] save migration 8 lays the parks
    /// out again before migration 21 moves those into the book).
    pub(crate) fn with_books_of(self, old: NationalPark) -> Self {
        NationalPark {
            book: old.book,
            legacy_visitors_today: old.legacy_visitors_today,
            legacy_visitors_yesterday: old.legacy_visitors_yesterday,
            legacy_tourists_today: old.legacy_tourists_today,
            legacy_fees_today: old.legacy_fees_today,
            legacy_fees_yesterday: old.legacy_fees_yesterday,
            legacy_fees_total: old.legacy_fees_total,
            ..self
        }
    }

    /// [r37-wild] An old save's books moved into [`NationalPark::book`]
    /// (its visitors counted locals and tourists together).
    pub(crate) fn take_legacy_book(&mut self) {
        let b = &mut self.book;
        b.tourists_today = std::mem::take(&mut self.legacy_tourists_today);
        b.visits_today = std::mem::take(&mut self.legacy_visitors_today).saturating_sub(b.tourists_today);
        b.visits_yesterday = std::mem::take(&mut self.legacy_visitors_yesterday);
        b.takings_today = std::mem::take(&mut self.legacy_fees_today);
        b.takings_yesterday = std::mem::take(&mut self.legacy_fees_yesterday);
        b.takings_total = std::mem::take(&mut self.legacy_fees_total);
    }
}

impl Campground {
    /// [r37-wild] An old save's books moved into [`Campground::book`].
    pub(crate) fn take_legacy_book(&mut self) {
        let b = &mut self.book;
        b.takings_today = std::mem::take(&mut self.legacy_takings_today);
        b.takings_yesterday = std::mem::take(&mut self.legacy_takings_yesterday);
        b.takings_total = std::mem::take(&mut self.legacy_takings_total);
        b.visits_total = std::mem::take(&mut self.legacy_nights_total);
    }
}

/// [r34-wild] A National Park in numbers (the inspector, `inspect`,
/// `national_park`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ParkReport {
    pub name: String,
    pub anchor: BuildingId,
    pub lots: u16,
    pub area_ha: f32,
    pub scenery: f32,
    /// Its pull on tourists (as a sight's score).
    pub pull: f32,
    pub rangers_wanted: u16,
    pub rangers: u16,
    pub lookouts: u16,
    pub cabins: u16,
    pub cabin_guests: u16,
    pub campgrounds: u16,
    pub visitor_centre: Option<[f32; 2]>,
    pub visitors_today: u32,
    pub visitors_yesterday: u32,
    pub tourists_today: u32,
    pub entry_fee: f32,
    pub cabin_fee: f32,
    pub fees_today: f32,
    pub fees_yesterday: f32,
    pub fees_total: f64,
    pub fire_risk: f32,
    pub campfire_ban: bool,
    pub fires_burning: u16,
}

// ── wildfire ────────────────────────────────────────────────────────────────

/// A brush or forest fire on the open land.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wildfire {
    pub id: u32,
    /// Where it started (a campground's fire ring).
    pub origin: Vec2,
    pub ground: Option<BuildingId>,
    /// Cells burning now (cell index, tick it caught).
    pub burning: Vec<((i32, i32), u64)>,
    /// The fire service's incident for it, once called in.
    pub incident: Option<u32>,
    pub started: u64,
    /// Cells it has burnt so far.
    pub burnt: u32,
    pub out: bool,
}

/// The wild's state, one field of the World.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wild {
    pub campgrounds: BTreeMap<BuildingId, Campground>,
    pub trips: Vec<CampTrip>,
    /// Pitches taken at each campground, counted once an hour (and when
    /// a trip starts or ends) for the drawing and the campfires: counting
    /// them scans every tourist (`World::pitches_taken`).
    pub taken: BTreeMap<BuildingId, u16>,
    /// The National Parks by their park's anchor building.
    pub parks: BTreeMap<BuildingId, NationalPark>,
    pub fires: Vec<Wildfire>,
    /// r34-wild's burnt ground in an old save (cell to day), moved into
    /// `World::vegetation` by save migration 20; never written.
    #[serde(rename = "burnt", skip_serializing)]
    pub(crate) legacy_burnt: BTreeMap<(i32, i32), u64>,
    /// Today's fire risk (0..1) and whether campfires are banned.
    pub risk: f32,
    pub ban: bool,
    pub fires_total: u32,
    pub next_fire_id: u32,
    pub stats: WildStats,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WildStats {
    pub camp_nights_today: u32,
    pub camp_nights_total: u64,
    pub local_trips_total: u64,
    pub ban_days: u32,
    pub cells_burnt_total: u64,
}

impl Wild {
    /// Is a fire burning now?
    pub fn burning(&self) -> bool {
        self.fires.iter().any(|f| !f.out)
    }
}

/// The fire risk of a day (0..1) from the weather: hot, dry and windy
/// days are risky; a wet climate's days seldom are.
pub fn fire_risk(temp_c: f32, wind: f32, cloud: f32, humidity: f32) -> f32 {
    let heat = ((temp_c - 12.0) / 22.0).clamp(0.0, 1.0);
    let dry = (1.0 - humidity).clamp(0.0, 1.0) * (1.0 - cloud.clamp(0.0, 1.0) * 0.7);
    let windy = ((wind - 0.35) / 0.5).clamp(0.0, 1.0);
    (heat * 0.4 + dry * 0.35 + windy * 0.25) * (0.5 + 0.5 * windy).min(1.0) * (0.4 + 0.6 * dry)
}

/// Campfires are banned when the risk passes this.
pub const BAN_RISK: f32 = 0.42;
/// Below this no campfire escapes.
pub const ESCAPE_RISK: f32 = 0.22;
/// The chance a lit campfire escapes on a risky night, per fire, at full
/// risk (rare: most nights none does).
pub const ESCAPE_CHANCE: f32 = 0.004;

#[cfg(test)]
mod tests {
    use super::*;

    /// [r37-wild] (item 43) One rule lights campfires and beach bonfires:
    /// from 19:00, the bonfire out at 23:30 and the campfires at 01:00,
    /// and neither on a fire-ban day.
    #[test]
    fn evening_fires_share_their_hours_and_the_ban() {
        use OpenFire::*;
        for kind in [Campfire, Bonfire] {
            assert!(!evening_fire_lit(kind, 18.9, false));
            assert!(evening_fire_lit(kind, 19.0, false));
            assert!(evening_fire_lit(kind, 23.0, false));
            assert!(!evening_fire_lit(kind, 21.0, true), "{kind:?} on a ban day");
            assert!(!evening_fire_lit(kind, 12.0, false));
        }
        assert!(!evening_fire_lit(Bonfire, 23.5, false));
        assert!(evening_fire_lit(Campfire, 0.0, false) && !evening_fire_lit(Campfire, 1.0, false));
    }

    #[test]
    fn risk_rises_with_heat_drought_and_wind() {
        let calm_wet = fire_risk(14.0, 0.3, 0.7, 0.8);
        let hot_dry_windy = fire_risk(34.0, 0.9, 0.05, 0.2);
        assert!(calm_wet < ESCAPE_RISK, "{calm_wet}");
        assert!(hot_dry_windy > BAN_RISK, "{hot_dry_windy}");
        assert!(fire_risk(34.0, 0.3, 0.05, 0.2) < hot_dry_windy, "wind adds to it");
    }
}
