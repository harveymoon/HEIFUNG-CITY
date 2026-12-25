//! [r18-water] Private boats: the runabouts, sailing boats, jet skis,
//! yachts and small fishing boats that the town's residents keep at the
//! marinas, and the trips they take them out on.
//!
//! Every berth a marina has let (`World::marina_owners`, the same owners
//! who pay its berth fees) holds one boat, owned by that household: a
//! yacht on a yacht berth, a small boat of some kind on the others. The
//! boats lie at their berths (the marina's layout, `marina_layout`) until
//! their owners take them out: by day, more at weekends and in fine
//! weather, never in a storm, and always home before dark. A trip has a
//! purpose (a cruise, a sail, fishing, lunch at a restaurant pier, a swim
//! off a beach, a visit to another marina, a run on a jet ski) and a
//! place it goes; the boat motors out of the marina slowly, runs out at
//! its cruising speed, stays a while and comes back the same way.
//!
//! Saved with the world (`World::boats`, old saves load with none: the
//! marinas fill their berths with boats on the first step). The stepping
//! is `world/boats.rs`. Nothing here draws a random number: every choice
//! is a hash of the boat and the tick.

use crate::buildings::BuildingId;
use crate::citizens::HouseholdId;
use crate::landscape::Landscape;
use crate::ports::{Port, PortKind};
use glam::Vec2;
use serde::{Deserialize, Serialize};

slotmap::new_key_type! {
    /// A private boat (`PrivateBoats::boats`).
    pub struct BoatId;
}

/// [r18-eboats] An emergency boat's crew go further ashore than this on
/// the small unit carried aboard (an e-bike, a cart); nearer, they run.
pub const SMALL_UNIT_FROM: f32 = 150.0;

/// Metres per second in a knot.
pub const KNOT: f32 = 0.514_444;

/// Boats out on the water at once, the whole town together.
pub const MAX_OUT: usize = 90;

/// No boat sets out before this minute of the day, nor after `LAST_OUT`;
/// every one is back at its berth by `HOME_BY` (the sun sets at 18:00).
pub const FIRST_OUT: u32 = 8 * 60;
pub const WEEKEND_FIRST_OUT: u32 = 7 * 60;
pub const LAST_OUT: u32 = 15 * 60 + 30;
pub const HOME_BY: u32 = 17 * 60 + 40;

/// The marina's "dead slow, no wake" speed, m/s, over the first and last
/// `SLOW_ZONE` metres of a trip.
pub const SLOW_MPS: f32 = 2.2;
pub const SLOW_ZONE: f32 = 70.0;

/// What kind of boat it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BoatKind {
    /// An open motor boat with a windscreen and outboards.
    #[default]
    Runabout,
    Sailboat,
    JetSki,
    /// A motor yacht (or a catamaran) on a yacht berth.
    Yacht,
    /// A small centre-console boat with rod holders.
    FishingBoat,
    // [r18-eboats] The city's emergency boats, kept at a station on the
    // water or a dock near one (`Mooring::Station`, `world/eboats.rs`).
    // Appended so saved kinds keep their order.
    /// A harbour police launch.
    PoliceBoat,
    /// A fireboat with water monitors.
    Fireboat,
    /// A fast water ambulance.
    WaterAmbulance,
    /// [r22-islands] A works barge: a self-propelled deck barge with its
    /// wheelhouse aft and a bow ramp, carrying a building site's loads
    /// where no road goes (`world/barges.rs`).
    WorksBarge,
}

impl BoatKind {
    /// The residents' kinds.
    pub const ALL: [BoatKind; 5] = [BoatKind::Runabout, BoatKind::Sailboat, BoatKind::JetSki, BoatKind::Yacht, BoatKind::FishingBoat];
    /// [r18-eboats] The emergency kinds.
    pub const EMERGENCY: [BoatKind; 3] = [BoatKind::PoliceBoat, BoatKind::Fireboat, BoatKind::WaterAmbulance];

    /// [r18-eboats] One of the city's emergency boats.
    pub fn is_emergency(self) -> bool {
        matches!(self, BoatKind::PoliceBoat | BoatKind::Fireboat | BoatKind::WaterAmbulance)
    }

    /// [r18-eboats] The emergency boat that answers a kind of call.
    pub fn for_incident(kind: crate::services::IncidentKind) -> BoatKind {
        use crate::services::IncidentKind;
        match kind {
            IncidentKind::Fire => BoatKind::Fireboat,
            IncidentKind::Crime | IncidentKind::Crash => BoatKind::PoliceBoat,
            IncidentKind::Medical => BoatKind::WaterAmbulance,
        }
    }

    /// [r18-eboats] The slot of the per-service figures it counts in
    /// (`IncidentKind::slot`: fire, police, ambulance).
    pub fn slot(self) -> Option<usize> {
        match self {
            BoatKind::Fireboat => Some(0),
            BoatKind::PoliceBoat => Some(1),
            BoatKind::WaterAmbulance => Some(2),
            _ => None,
        }
    }

    /// [r18-eboats] Its call sign ("Marine 1").
    pub fn call_sign(self) -> &'static str {
        match self {
            BoatKind::PoliceBoat => "Marine",
            BoatKind::Fireboat => "Fireboat",
            BoatKind::WaterAmbulance => "Water Medic",
            _ => "Boat",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BoatKind::Runabout => "runabout",
            BoatKind::Sailboat => "sailing boat",
            BoatKind::JetSki => "jet ski",
            BoatKind::Yacht => "motor yacht",
            BoatKind::FishingBoat => "fishing boat",
            BoatKind::PoliceBoat => "police boat",
            BoatKind::Fireboat => "fireboat",
            BoatKind::WaterAmbulance => "water ambulance",
            BoatKind::WorksBarge => "works barge",
        }
    }

    /// API name.
    pub fn key(self) -> &'static str {
        match self {
            BoatKind::Runabout => "runabout",
            BoatKind::Sailboat => "sailboat",
            BoatKind::JetSki => "jet_ski",
            BoatKind::Yacht => "yacht",
            BoatKind::FishingBoat => "fishing_boat",
            BoatKind::PoliceBoat => "police_boat",
            BoatKind::Fireboat => "fireboat",
            BoatKind::WaterAmbulance => "water_ambulance",
            BoatKind::WorksBarge => "works_barge",
        }
    }

    /// Length and beam, metres (as drawn).
    pub fn size(self) -> (f32, f32) {
        match self {
            BoatKind::Runabout => (8.0, 2.8),
            BoatKind::Sailboat => (9.0, 3.0),
            BoatKind::JetSki => (3.4, 1.3),
            BoatKind::Yacht => (22.0, 6.0),
            BoatKind::FishingBoat => (7.5, 2.6),
            BoatKind::PoliceBoat => (11.0, 3.6),
            BoatKind::Fireboat => (17.0, 5.4),
            BoatKind::WaterAmbulance => (12.0, 3.8),
            BoatKind::WorksBarge => (26.0, 8.0),
        }
    }

    /// Cruising speed, m/s.
    pub fn cruise_mps(self) -> f32 {
        match self {
            BoatKind::Runabout => 11.0,
            BoatKind::Sailboat => 3.4,
            BoatKind::JetSki => 14.0,
            BoatKind::Yacht => 8.5,
            BoatKind::FishingBoat => 8.0,
            // [r18-eboats] Flat out on a call: a police launch at 30 knots,
            // the water ambulance at 27, the heavy fireboat at 18.
            BoatKind::PoliceBoat => 15.5,
            BoatKind::Fireboat => 9.5,
            BoatKind::WaterAmbulance => 14.0,
            // [r22-islands] Laden, at 8 knots.
            BoatKind::WorksBarge => 4.1,
        }
    }

    /// [sc-cross] Air draft: how high it stands over the waterline (m), as
    /// drawn (`nd_procgen` scale probe `private ...` rows): a runabout's
    /// windscreen 1.3 m, a jet ski's rider 2.0 m, a 30 ft sailing yacht's
    /// mast 11.2 m (real: 12-14 m), a motor yacht's flybridge 7.8 m, a
    /// centre-console boat 2.7 m, the police launch's radar arch 3.9 m, the
    /// fireboat's monitor tower 9.6 m, the water ambulance 3.0 m, the works
    /// barge's wheelhouse 7.6 m.
    pub fn air_draft(self) -> f32 {
        match self {
            BoatKind::Runabout => 1.3,
            BoatKind::JetSki => 2.0,
            BoatKind::Sailboat => 11.2,
            BoatKind::Yacht => 7.8,
            BoatKind::FishingBoat => 2.7,
            BoatKind::PoliceBoat => 3.9,
            BoatKind::Fireboat => 9.6,
            BoatKind::WaterAmbulance => 3.0,
            BoatKind::WorksBarge => 7.6,
        }
    }

    /// [r39-people] (PT31-14) The water it keeps to under way: the depth
    /// its draft and a margin take, and its beam.
    pub fn hull(self) -> crate::world::HullNeeds {
        let depth = match self {
            BoatKind::JetSki => 1.3,
            BoatKind::Runabout | BoatKind::FishingBoat => 1.5,
            BoatKind::PoliceBoat | BoatKind::WaterAmbulance => 1.8,
            BoatKind::Sailboat => 2.4,
            BoatKind::Fireboat | BoatKind::Yacht | BoatKind::WorksBarge => 2.6,
        };
        crate::world::HullNeeds { depth, beam: self.size().1, air: self.air_draft() }
    }

    /// How far out a trip goes, metres (shortest, longest).
    pub fn range(self) -> (f32, f32) {
        match self {
            BoatKind::Runabout => (500.0, 2200.0),
            BoatKind::Sailboat => (350.0, 1400.0),
            BoatKind::JetSki => (250.0, 1100.0),
            BoatKind::Yacht => (800.0, 2800.0),
            BoatKind::FishingBoat => (700.0, 2400.0),
            _ => (0.0, 8000.0),
        }
    }

    /// Trips it may make, in the order of [`Purpose`] weights.
    fn purposes(self) -> &'static [(Purpose, u32)] {
        match self {
            BoatKind::Runabout => &[(Purpose::Cruise, 4), (Purpose::Swim, 3), (Purpose::Lunch, 2), (Purpose::Visit, 1), (Purpose::Fishing, 1)],
            BoatKind::Sailboat => &[(Purpose::Sail, 6), (Purpose::Swim, 2), (Purpose::Lunch, 1), (Purpose::Visit, 1)],
            BoatKind::JetSki => &[(Purpose::JoyRide, 6), (Purpose::Swim, 1)],
            BoatKind::Yacht => &[(Purpose::Cruise, 4), (Purpose::Lunch, 3), (Purpose::Swim, 3), (Purpose::Visit, 1)],
            BoatKind::FishingBoat => &[(Purpose::Fishing, 8), (Purpose::Cruise, 1)],
            _ => &[(Purpose::Call, 1)],
        }
    }
}

/// What a trip is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Purpose {
    /// Out and about along the shore.
    #[default]
    Cruise,
    /// Tacking out across the wind and back.
    Sail,
    /// Out to open water to fish.
    Fishing,
    /// Lunch at a restaurant with its own pier.
    Lunch,
    /// At anchor off a beach for a swim.
    Swim,
    /// Over to another marina and back.
    Visit,
    /// Fast loops on a jet ski.
    JoyRide,
    /// [r18-eboats] An emergency boat out on a call.
    Call,
}

impl Purpose {
    pub fn label(self) -> &'static str {
        match self {
            Purpose::Cruise => "a cruise",
            Purpose::Sail => "a sail",
            Purpose::Fishing => "fishing",
            Purpose::Lunch => "lunch",
            Purpose::Swim => "a swim",
            Purpose::Visit => "a visit",
            Purpose::JoyRide => "a ride",
            Purpose::Call => "a call",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Purpose::Cruise => "cruise",
            Purpose::Sail => "sail",
            Purpose::Fishing => "fishing",
            Purpose::Lunch => "lunch",
            Purpose::Swim => "swim",
            Purpose::Visit => "visit",
            Purpose::JoyRide => "joyride",
            Purpose::Call => "call",
        }
    }

    /// Minutes stayed at the far end (shortest, longest).
    pub fn stay(self) -> (u32, u32) {
        match self {
            Purpose::Cruise => (15, 60),
            Purpose::Sail => (10, 45),
            Purpose::Fishing => (60, 180),
            Purpose::Lunch => (50, 100),
            Purpose::Swim => (40, 120),
            Purpose::Visit => (30, 75),
            Purpose::JoyRide => (5, 30),
            Purpose::Call => (0, 0),
        }
    }
}

/// Where a trip is in its day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Leg {
    /// Under way out along the path.
    #[default]
    Out,
    /// At the far end: anchored, tied up or drifting over the lines.
    Stay,
    /// Under way home along the path, the way it came.
    Back,
}

/// [r23-islands] Metres a boat takes to swing round when it heads home.
pub const TURN_M: f32 = 30.0;

/// A trip out from the berth and back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trip {
    pub purpose: Purpose,
    /// Where it is going, in words ("Harbour Grill's pier", "off Sunset
    /// Beach", "the open water south-east of the marina").
    pub to: String,
    /// The place's building (a restaurant, another marina), if any.
    #[serde(default)]
    pub place: Option<BuildingId>,
    /// From the berth out to the far end.
    pub path: Vec<Vec2>,
    /// Distance along `path` now and last tick.
    pub s: f32,
    pub prev_s: f32,
    pub leg: Leg,
    /// Minutes left at the far end.
    pub stay: u32,
    /// Tick it set out, and the tick by which it turns for home whatever
    /// it is doing.
    pub started: u64,
    pub turn_by: u64,
}

impl Trip {
    pub fn length(&self) -> f32 {
        crate::geom::path_length(&self.path)
    }

    /// Centre and unit heading at distance `s` along the path, facing the
    /// way it travels on this leg.
    pub fn pose_at(&self, s: f32) -> (Vec2, Vec2) {
        let (p, d) = crate::geom::point_along(&self.path, s.max(0.0));
        if self.leg != Leg::Back {
            return (p, d);
        }
        // [r23-islands] Heading home it backs off and swings round over
        // the first `TURN_M` metres, not a flip on the spot.
        let k = ((self.length() - s) / TURN_M).clamp(0.0, 1.0);
        let a = std::f32::consts::PI * k;
        let (sn, cs) = a.sin_cos();
        (p, Vec2::new(d.x * cs - d.y * sn, d.x * sn + d.y * cs))
    }
}

/// Where a boat is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mooring {
    /// A berth let at a marina (`dock` is the marina).
    #[default]
    Marina,
    /// The owner's own small dock off their waterfront home (`dock` is
    /// the home): a timber jetty from the bank, the boat alongside.
    Home,
    /// [r18-eboats] One of the city's emergency boats (`dock` is its
    /// station): at the station's own jetty, or at a dock near it
    /// (`Boat::port`). No owner household.
    Station,
    /// [r22-islands] A works barge on a run to a building site (`dock` is
    /// the quay it loads at, or the site): no owner; gone when back.
    Works,
}

/// One private boat.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Boat {
    pub kind: BoatKind,
    pub name: String,
    pub owner: HouseholdId,
    /// The marina it is kept at (or its owner's home), and which berth.
    pub dock: BuildingId,
    pub slot: u16,
    #[serde(default)]
    pub mooring: Mooring,
    /// A home dock's jetty: from the bank out over the water.
    #[serde(default)]
    pub jetty: Option<[Vec2; 2]>,
    pub berth: Vec2,
    /// Its bow's heading at the berth (radians, as `Ship` poses).
    pub berth_yaw: f32,
    /// A seed for its look and its choices.
    pub seed: u64,
    #[serde(default)]
    pub trip: Option<Trip>,
    /// Trips made, all time.
    #[serde(default)]
    pub trips: u32,
    /// Tick it last came home.
    #[serde(default)]
    pub last_home: u64,
    /// [r18-eboats] An emergency boat kept at a dock near its station,
    /// not its own jetty: the dock's building.
    #[serde(default)]
    pub port: Option<BuildingId>,
    /// [r18-eboats] An emergency boat on a call.
    #[serde(default)]
    pub duty: Option<Duty>,
    /// [r22-islands] A works barge's run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barge: Option<crate::world::barges::BargeRun>,
    /// [r25-flagsb] (PT30-14) How far it lay off its own line or berth last
    /// tick and lies now, keeping clear of other hulls.
    #[serde(default, skip_serializing_if = "crate::ports::clear_is_zero")]
    pub clear: [Vec2; 2],
    /// [r31-people] (PT31-28) Who is aboard on the trip out (its owner
    /// first): a private boat never sails empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aboard: Vec<crate::citizens::CitizenId>,
    /// [r31-people] Its owner on the way to the marina to take it out
    /// (who, and since when).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boarding: Option<(crate::citizens::CitizenId, u64)>,
}

/// [r18-eboats] Where an emergency boat puts its crew ashore (or stands
/// off to fight a fire from the water).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LandingKind {
    /// Any stretch of coast or bank.
    #[default]
    Shore,
    /// A ferry terminal's pier.
    Terminal,
    /// A marina's pontoons.
    Marina,
    /// A fishing port's or the shipping port's quay.
    Quay,
    /// A jetty or pier off a lot (a restaurant's, a home's).
    Jetty,
    /// Off a waterfront building, fighting its fire from the water.
    OffBuilding,
    /// Alongside a burning boat.
    Alongside,
}

impl Mooring {
    /// [r22-islands] A resident's boat (not the city's emergency boats nor
    /// a works barge).
    pub fn is_private(self) -> bool {
        matches!(self, Mooring::Marina | Mooring::Home)
    }
}

impl LandingKind {
    pub fn key(self) -> &'static str {
        match self {
            LandingKind::Shore => "shore",
            LandingKind::Terminal => "ferry_terminal",
            LandingKind::Marina => "marina",
            LandingKind::Quay => "quay",
            LandingKind::Jetty => "jetty",
            LandingKind::OffBuilding => "off_building",
            LandingKind::Alongside => "alongside",
        }
    }
}

/// [r18-eboats] A landing: where the boat stops on the water, where its
/// crew steps ashore, and how far they go on from there to the call.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Landing {
    pub kind: LandingKind,
    /// Where the boat stops (on the water).
    pub at: Vec2,
    /// Where the crew steps ashore.
    pub shore: Vec2,
    /// "the shore by Ironbank Grocers", "Wharfside ferry terminal".
    pub name: String,
    /// Metres from the shore to the call, on foot or by the small unit
    /// carried aboard (0 when the boat works from the water).
    pub ashore: f32,
    #[serde(default)]
    pub building: Option<BuildingId>,
}

/// [r18-eboats] What an emergency boat on a call is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DutyPhase {
    /// Under way to the landing, lights on.
    #[default]
    Sailing,
    /// The crew ashore, on their way to the call.
    Ashore,
    /// The crew at the call.
    OnScene,
    /// Fighting a fire from the water.
    Fighting,
    /// The crew back from the call to the boat (with a patient, if
    /// `Duty::patient`).
    Rejoining,
    /// Heading home: with a patient for the hospital, or done.
    Returning,
}

impl DutyPhase {
    pub fn key(self) -> &'static str {
        match self {
            DutyPhase::Sailing => "sailing",
            DutyPhase::Ashore => "crew_ashore",
            DutyPhase::OnScene => "on_scene",
            DutyPhase::Fighting => "fighting_fire",
            DutyPhase::Rejoining => "crew_rejoining",
            DutyPhase::Returning => "returning",
        }
    }
}

/// [r18-eboats] An emergency boat's call.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Duty {
    pub incident: u32,
    pub phase: DutyPhase,
    pub landing: Landing,
    /// Tick it was sent, and the tick its crew was expected at the call.
    pub sent: u64,
    pub eta: u64,
    /// Minutes the quickest way by road or car ferry would have taken
    /// (None: no way at all), as the dispatcher reckoned it.
    #[serde(default)]
    pub road_minutes: Option<f32>,
    /// "by road", "by car ferry".
    #[serde(default)]
    pub road_way: String,
    /// Tick the crew reaches the call (ashore) or gets back aboard.
    #[serde(default)]
    pub until: u64,
    /// A patient aboard for the hospital.
    #[serde(default)]
    pub patient: Option<crate::citizens::CitizenId>,
    /// Sent to help at a fire another unit has (not its own call).
    #[serde(default)]
    pub support: bool,
}

impl Boat {
    /// Where it is and the way its bow points (unit), at the fraction `f`
    /// of the way from last tick to this one.
    pub fn pose(&self, f: f32) -> (Vec2, Vec2) {
        match &self.trip {
            Some(t) => t.pose_at(t.prev_s + (t.s - t.prev_s) * f),
            None => (self.berth, Vec2::new(self.berth_yaw.cos(), self.berth_yaw.sin())),
        }
    }

    /// [r25-flagsb] (PT30-14) Where it is drawn: `pose`, off it by as much
    /// as keeps it clear of other hulls.
    pub fn drawn(&self, f: f32) -> (Vec2, Vec2) {
        let (p, d) = self.pose(f);
        (p + self.clear[0].lerp(self.clear[1], f.clamp(0.0, 1.0)), d)
    }

    /// Under way (not at its berth, not stopped at the far end).
    pub fn moving(&self) -> bool {
        self.trip.as_ref().is_some_and(|t| t.leg != Leg::Stay && (t.s - t.prev_s).abs() > 1e-3)
    }

    /// Speed now, metres per tick (zero at the berth or stopped).
    pub fn speed_per_tick(&self) -> f32 {
        self.trip.as_ref().map_or(0.0, |t| if t.leg == Leg::Stay { 0.0 } else { (t.s - t.prev_s).abs() })
    }
}

/// A place boats go: a restaurant's pier, a beach, another marina.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub purpose: Purpose,
    pub at: Vec2,
    pub name: String,
    #[serde(default)]
    pub building: Option<BuildingId>,
}

/// The town's private boats (`World::boats`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PrivateBoats {
    pub boats: slotmap::SlotMap<BoatId, Boat>,
    /// The places trips go, found again when the docks change.
    #[serde(default)]
    pub spots: Vec<Spot>,
    /// What the docks were when the boats were last kept in step with
    /// them (`World::sync_private_boats`), and the day.
    #[serde(default)]
    pub key: u64,
    #[serde(default)]
    pub synced_day: Option<u64>,
    /// Trips set out today and yesterday, and the most out at once today.
    #[serde(default)]
    pub trips_today: u32,
    #[serde(default)]
    pub trips_yesterday: u32,
    #[serde(default)]
    pub most_out_today: u32,
    /// [r31-people] Owners sent to the marina to take their boat out, and
    /// outings called off (they never got there), today.
    #[serde(default)]
    pub boarding_today: u32,
    #[serde(default)]
    pub called_off_today: u32,
    /// [r33-fixes] (r31 review (n)) Yesterday's, kept at midnight (a
    /// reader after the day's end found the counts just reset to 0).
    #[serde(default)]
    pub boarding_yesterday: u32,
    #[serde(default)]
    pub called_off_yesterday: u32,
    /// [r18-eboats] What the stations and docks were when the emergency
    /// boats were last placed (`World::sync_station_boats`).
    #[serde(default)]
    pub station_key: u64,
    /// [r18-eboats] Each island's quickest emergency reach, worked out
    /// hourly (`World::island_cover`), and when. Not saved.
    #[serde(skip)]
    pub island_cover: Vec<crate::world::eboats::IslandCover>,
    #[serde(skip)]
    pub island_cover_at: Option<u64>,
    /// [r22-islands] The works barges' runs, today and all time.
    #[serde(default)]
    pub barges: crate::world::barges::BargeStats,
    /// [r23-islands] Lorries on the road to a quay with a load for a
    /// works barge.
    #[serde(default)]
    pub barge_feeders: Vec<crate::world::barges::BargeFeeder>,
    /// [r23-islands] Site crews going out to (or back from) a site no road
    /// reaches by the works boat.
    #[serde(default)]
    pub crew_rides: Vec<crate::world::barges::CrewRide>,
}

impl PrivateBoats {
    /// Boats out on a trip now (the residents'; not the emergency boats).
    pub fn out(&self) -> usize {
        self.boats.values().filter(|b| b.trip.is_some() && b.mooring.is_private()).count()
    }

    /// The boat kept at berth `slot` of `dock`.
    pub fn at_berth(&self, dock: BuildingId, slot: u16) -> Option<BoatId> {
        self.boats.iter().find(|(_, b)| b.dock == dock && b.slot == slot && b.mooring.is_private()).map(|(id, _)| id)
    }
}

use crate::hash::mix2 as hash;

/// What kind of boat lies at a berth: a yacht berth's is a yacht; a small
/// berth's one of the small kinds, by the berth's hash.
pub fn kind_for_berth(seed: u64, yacht: bool) -> BoatKind {
    if yacht {
        return BoatKind::Yacht;
    }
    match hash(seed, 0xB0A7) % 20 {
        0..=6 => BoatKind::Runabout,
        7..=12 => BoatKind::Sailboat,
        13..=15 => BoatKind::JetSki,
        _ => BoatKind::FishingBoat,
    }
}

const NAMES: [&str; 64] = [
    "Sea Breeze", "Reel Therapy", "Knot Working", "Aqua Holic", "Second Wind", "Blue Bayou", "Salt Life", "Wet Dream", "Neon Tide", "Night Heron",
    "Pacific Drift", "Low Tide", "High Hopes", "Liquid Asset", "Ship Happens", "Seas the Day", "Kowloon Star", "Harbour Ghost", "Midnight Run", "Lucky Strike",
    "Gone Fishin'", "Wind Dancer", "Sundowner", "Pier Pressure", "Unsinkable II", "Marlin Monroe", "Freedom", "Serenity", "Moonshadow", "Odyssey",
    "Aquaholic", "Nauti Buoy", "Byte Me", "Crypto Current", "Overclocked", "Chrome Gull", "Static Drift", "Jade Lotus", "Typhoon Mary", "Red Lantern",
    "Glass Half Full", "Tax Shelter", "Plan B", "Escape Pod", "Shore Thing", "Fin & Tonic", "Bow Movement", "Wake Up Call", "Blue Shift", "Lady Luck",
    "Sea Section", "The Office", "Dock Holiday", "Old Salt", "Water Colour", "Sakura", "Golden Hour", "Silver Lining", "Zephyr", "Calypso",
    "Black Pearl", "Mermaid's Purse", "Afterglow", "Firefly",
];

/// A boat's name from its seed.
pub fn boat_name(seed: u64, kind: BoatKind) -> String {
    let n = NAMES[(hash(seed, 0x4A3E) % NAMES.len() as u64) as usize];
    if kind == BoatKind::JetSki {
        // Jet skis carry a number more often than a name.
        if hash(seed, 0x75) % 3 != 0 {
            return format!("Jet ski {}{:03}", ["HC", "KX", "NB", "SW"][(seed % 4) as usize], hash(seed, 0x7) % 1000);
        }
    }
    n.to_string()
}

/// One berth of a marina: where a boat lies, its bow's heading, and
/// whether it is a yacht's berth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarinaBerth {
    pub pos: Vec2,
    pub yaw: f32,
    pub yacht: bool,
}

/// Length and beam of the boat a yacht's berth and a small berth is laid
/// out for (`nd_procgen::terrain::boats::boat_size` for `Yacht` and `Sailboat`).
pub const YACHT_BERTH: (f32, f32) = (22.0, 6.0);
pub const SMALL_BERTH: (f32, f32) = (9.0, 3.0);

/// A marina's finger pontoons and T-head, `(from, to, width)` each, and
/// its berths, up to `PortKind::berths()` (fewer where the water is too
/// narrow or the pier too short): small boats on finger pontoons both
/// sides of the main pontoon (yachts on every third pair at a large
/// marina), then along a T-head across the tip. Deterministic from the
/// port. The renderer draws the decks (`nd_procgen::terrain::dock_layout`)
/// and the boats lie at the berths. Empty for any other kind of dock.
pub fn marina_layout(port: &Port, land: &Landscape) -> (Vec<(Vec2, Vec2, f32)>, Vec<MarinaBerth>) {
    let mut decks = Vec::new();
    let mut boats: Vec<MarinaBerth> = Vec::new();
    let kind = port.kind;
    if !kind.is_marina() {
        return (decks, boats);
    }
    let berths = kind.berths() as usize;
    let (_, width) = kind.pier();
    let [root, tip] = port.pier;
    let len = root.distance(tip);
    if len < 2.0 {
        return (decks, boats);
    }
    let along = (tip - root) / len;
    let across = Vec2::new(-along.y, along.x);
    // Where the pier leaves the bank.
    let mut s_water = 0.0;
    while s_water < len && !land.is_water(root + along * s_water) {
        s_water += 1.0;
    }
    // A boat fits where its middle, ends and sides are all on water.
    let afloat = |p: Vec2, dir: Vec2, size: (f32, f32)| -> bool {
        let (l, b) = size;
        let n = Vec2::new(-dir.y, dir.x);
        [p, p + dir * l * 0.5, p - dir * l * 0.5, p + n * b * 0.5, p - n * b * 0.5].iter().all(|q| land.is_water(*q))
    };
    let yaw_of = |d: Vec2| d.y.atan2(d.x);
    // Finger pontoons both sides of the main pontoon, boats bow-in
    // between them; the large marina puts a yacht in every third pair.
    let mut s = s_water + 1.5;
    let mut pair = 0;
    while boats.len() < berths && pair < 40 {
        let yacht = kind == PortKind::MarinaLarge && pair % 3 == 0;
        let size = if yacht { YACHT_BERTH } else { SMALL_BERTH };
        let (l, b) = size;
        let spacing = b + 1.6;
        let mid = s + spacing * 0.5;
        if mid + spacing * 0.5 > len {
            break;
        }
        for side in [1.0f32, -1.0] {
            if boats.len() >= berths {
                break;
            }
            let base = root + along * mid;
            let p = base + across * side * (width * 0.5 + l * 0.5 + 0.4);
            if afloat(p, across, size) {
                boats.push(MarinaBerth { pos: p, yaw: yaw_of(-across * side), yacht });
                // The finger beside it.
                let fs = root + along * (mid + spacing * 0.5);
                let a = fs + across * side * width * 0.5;
                let fb = a + across * side * (l * 0.8);
                if land.is_water(fb) {
                    decks.push((a, fb, 1.0));
                }
            }
        }
        s += spacing;
        pair += 1;
    }
    // Any berths left: a T-head across the tip, boats along its far side.
    if boats.len() < berths {
        let head = 24.0;
        decks.push((tip - across * head * 0.5, tip + across * head * 0.5, width));
        let (l, b) = SMALL_BERTH;
        let mut x = -head * 0.5 + l * 0.5;
        while x + l * 0.5 <= head * 0.5 && boats.len() < berths {
            let p = tip + along * (width * 0.5 + b * 0.5 + 0.4) + across * x;
            if afloat(p, across, SMALL_BERTH) {
                boats.push(MarinaBerth { pos: p, yaw: yaw_of(across), yacht: false });
            }
            x += l + 1.0;
        }
    }
    (decks, boats)
}

/// A boat's berth at its owner's home dock: the jetty (`plan_jetty`'s, a
/// short one) out from the lot's waterline, and the boats alongside it,
/// bow out, one each side (`slot` 0 and 1). None where the lot's water
/// is too narrow or too shallow for a boat of `kind`.
pub fn home_berth(lot: &crate::zoning::Lot, land: &Landscape, slot: u16, kind: BoatKind) -> Option<(MarinaBerth, [Vec2; 2], Vec2)> {
    let j = crate::shore::plan_jetty(lot, land, crate::shore::JettyKind::Pontoon).ok()?;
    let sea = j.seaward;
    let side = Vec2::new(-sea.y, sea.x) * if slot % 2 == 0 { 1.0 } else { -1.0 };
    let (l, b) = kind.size();
    let shore = j.root + sea * 3.0;
    let len = (j.tip - shore).dot(sea).clamp(6.0, 12.0);
    let tip = shore + sea * len;
    let pos = shore + sea * (len - l * 0.5).max(l * 0.5 + 1.0) + side * (b * 0.5 + 1.2 + (slot / 2) as f32 * (b + 1.0));
    let n = Vec2::new(-sea.y, sea.x);
    let ok = [pos, pos + sea * l * 0.5, pos - sea * l * 0.5, pos + n * b * 0.5, pos - n * b * 0.5, pos + sea * (l + 12.0)].iter().all(|q| land.is_water(*q));
    ok.then_some((MarinaBerth { pos, yaw: sea.y.atan2(sea.x), yacht: false }, [j.root, tip], sea))
}

/// How a boat leaves its berth: backs out of it, then motors along the
/// pontoon and round its tip into the open water off the marina. The
/// points after the berth, and the heading out from there.
pub fn way_out(port: &Port, land: &Landscape, berth: Vec2, berth_yaw: f32, kind: BoatKind) -> (Vec<Vec2>, Vec2) {
    let bow = Vec2::new(berth_yaw.cos(), berth_yaw.sin());
    let (l, _) = kind.size();
    // Backed out clear of the berth, as far as the water allows.
    let back = [l * 0.9 + 4.0, l * 0.6 + 2.0, l * 0.4 + 1.0].iter().map(|d| berth - bow * *d).find(|p| land.is_water(*p)).unwrap_or(berth);
    let [root, tip] = port.pier;
    let len = root.distance(tip).max(1.0);
    let along = (tip - root) / len;
    let gone = (back - root).dot(along);
    let mut pts = vec![back];
    // Round the pontoon's tip where there is water for it (a marina on a
    // narrow river may reach most of the way across), then out from the
    // marina as far as the water allows.
    let past = [14.0f32, 9.0, 5.0, 2.0].iter().map(|k| back + along * (len - gone + k).max(2.0)).find(|p| land.is_water(*p));
    let from = past.unwrap_or(back);
    if past.is_some() {
        pts.push(from);
    }
    if let Some(off) = [18.0f32, 10.0, 5.0].iter().map(|k| from + port.seaward * *k).find(|p| land.is_water(*p)) {
        pts.push(off);
    }
    (pts, port.seaward)
}

/// A home dock's boat leaves bow first, straight out from the bank.
pub fn way_out_home(berth: Vec2, berth_yaw: f32, kind: BoatKind) -> (Vec<Vec2>, Vec2) {
    let bow = Vec2::new(berth_yaw.cos(), berth_yaw.sin());
    let (l, _) = kind.size();
    (vec![berth + bow * (l * 0.5 + 10.0)], bow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_size_a_speed_and_trips() {
        for k in BoatKind::ALL {
            let (l, b) = k.size();
            assert!(l > b && b > 0.5, "{k:?}");
            assert!(k.cruise_mps() > SLOW_MPS, "{k:?}");
            assert!(!k.purposes().is_empty());
            let (lo, hi) = k.range();
            assert!(lo < hi);
        }
    }

    #[test]
    fn names_are_stable() {
        assert_eq!(boat_name(42, BoatKind::Yacht), boat_name(42, BoatKind::Yacht));
        assert!(!boat_name(7, BoatKind::JetSki).is_empty());
    }
}

/// The purpose a boat picks for a trip, by its hash.
pub fn pick_purpose(kind: BoatKind, h: u64) -> Purpose {
    let list = kind.purposes();
    let total: u32 = list.iter().map(|p| p.1).sum();
    let mut r = (h % total as u64) as u32;
    for (p, w) in list {
        if r < *w {
            return *p;
        }
        r -= w;
    }
    list[0].0
}
