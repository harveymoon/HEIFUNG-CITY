//! Engine-independent simulation for HEIFUNG://CITY.
//!
//! One tick is one simulated minute. The [`World`] owns every system and is
//! fully serialisable, so saves are plain snapshots and the same seed with the
//! same inputs reproduces the same city.

pub mod air;
/// [attractions] Landmark attractions: museums, the pier, the grand park,
/// the zoo, the observatory and the rest, one of each per city.
pub mod attractions;
pub mod bank;
/// [bike-parking] Racks, bike parks and where every bike is.
pub mod bike_parking;
pub mod bots;
pub mod buildings;
/// Cargo hubs: freight terminals that consolidate imports and exports.
pub mod cargo_hub;
pub mod builders;
pub mod catalogue;
/// [airport] Airports: runways, flights to towns off the map, air cargo.
pub mod airport;
/// [r34-offroad] The military base: its steps, footprint, motor pool and events.
pub mod military;
pub mod citizens;
pub mod clock;
/// [committee] The mayor's AI committee: pool, seats, alerts, proposals.
pub mod committee;
/// [concerns] Complaints by category and city happiness over time.
pub mod concerns;
/// [megacorp] Mega-corporations, universities, brands and logos.
/// [companies] Local companies: builders, fleet liveries, corp specialties.
pub mod companies;
pub mod corp;
pub mod crime;
/// [districts] Named districts with specialisations and the Historic freeze.
pub mod districts;
pub mod stories;
/// [r25-stories] The one table that defines each district story.
pub mod story_defs;
/// [dams] (H1) Hydro dam walls the player draws.
pub mod dams;
/// [r4-leisure] Commercial sub-zones: neighbourhood, retail, offices, leisure.
pub mod area_bias;
pub mod commercial;
/// [K34] Shipping containers, box by box: numbers, wear, owners and lives.
pub mod containers;
pub mod economy;
pub mod enforcement;
/// [land] The land market: pressure, prices, owners, merged plots, the super-elite.
pub mod estate;
pub mod events;
pub mod geom;
// [r37-app] (audit 96) Money and numbers in words.
pub mod fmt;
/// Stable hashes (splitmix, FNV) for seeds, names and stream-free decisions.
pub mod hash;
pub mod history;
pub mod homeless;
/// [r46-estates] Housing estates: one developer, one design, many buildings.
pub mod housing;
/// [identity] The city's name and game id.
pub mod identity;
/// [insight] The city's memory: trips, re-plans, life and building events.
pub mod insight;
pub mod travel_log;
pub mod ground;
/// [r10-worn-paths] The walking-heat field: worn grass and darkened paving.
pub mod foot_wear;
/// [r11-lot-memory] What stood on each lot: ghosts, slabs, painted-over signs.
pub mod lot_memory;
/// [r12-yards] What a household puts out round its home: bikes, toys, pots, washing.
pub mod yards;
pub mod industry;
pub mod junctions;
pub mod land_value;
// [r4-leisure-places] places to eat and go out
pub mod leisure;
/// [r23-life] The life cycle: the game year, the rates, the tallies.
pub mod life;
pub mod landscape;
pub mod level_crossing;
/// [r46-boats] What a district's public vehicles look like: its livery.
pub mod livery;
/// [looks] What citizens look like.
pub mod looks;
pub mod market;
// [megablocks] corps' arcologies
pub mod megablock;
pub mod mind;
pub mod names;
pub mod paintwork;
pub mod par;
pub mod park;
/// [r19-nature] Nature parks: trails on the hillside as it lies.
pub mod nature_park;
/// [parks] (D5) Parks kept or let go, clean-ups, nature preserves.
pub mod parks;
pub mod parking_layout;
/// [r18-parking] Parking demand, lots and garages, back-lot car parks, car-light districts.
pub mod parking_market;
pub mod crossing_rule;
pub mod pedestrians;
pub mod rider_pose;
pub mod standing;
pub mod time_to_go;
pub mod pillars;
/// [r5-layered] Life under the raised roads: bays, markets, camps.
pub mod undercroft;
// [r34-trees] The wild trees: the density field, the clearing rules, burnt ground.
pub mod vegetation;
/// What the Buildings tool places: the catalogue, its categories and costs.
/// [r42-density] The podium tower: what expensive, busy land in a high-rise
/// district builds.
pub mod podium;
/// [r42-density] Posts from floor area: the one rule for a workplace's jobs.
pub mod posts;
pub mod placeable;
pub mod places;
pub mod plan;
pub mod fishing;
/// [r17-goods] Hospitals' medicine and nuclear fuel.
pub mod goods;
pub mod ports;
pub mod power;
pub mod pressure;
/// Section timings for perf probes (`profile` feature only).
pub mod prof;
/// [r32-play] Counts of work in the hot passes (unit tests and `profile` only).
pub mod work;
pub mod rail;
pub mod rides;
/// [r19-staff] Job titles and each workplace's staff mix.
pub mod roles;
/// [events] Road wear, the maintenance budget and its bias.
pub mod road_wear;
/// [road-inspect] Hourly traffic and wear history per street piece.
pub mod road_traffic;
pub mod roads;
/// Random streams in saves: seed, stream and position.
pub(crate) mod rng_save;
/// Which old street piece a new one continues, through a road rebuild.
pub(crate) mod seg_match;
/// Ready-made cities (the demo district) for the app, tests and probes.
pub mod scenarios;
/// [r28-hygiene] (#34) Test fixtures for other crates' tests: `cargo test` with
/// the `testkit` feature (a dev-dependency on `nd_sim` with it).
#[cfg(feature = "testkit")]
pub mod testkit {
    pub use crate::world::test_util::{curved_arm, fit_business, strait, TestCity};
}
pub mod services;
/// [waterfront] Waterfront lots, public beaches and private jetties.
pub mod shore;
/// [r34-wild] Campgrounds, National Parks and wildfire.
pub mod wild;
/// Street names: chains of segments named once and kept across rebuilds.
pub mod streets;
/// [events] Street races and warehouse raves.
pub mod street_events;
pub mod takeover;
/// [tax] Tax rates per land use and sub-type, and the import duty.
pub mod tax;
/// [tolls] Toll booths on the roads.
pub mod timetable;
pub mod tolls;
/// [supertall] The skyscraper league: skyscrapers, supertalls and megatalls.
pub mod towers;
/// [taxis] Taxi companies, their cabs and the riders who hail them.
pub mod taxi;
/// [r14-foodtrucks] Food trucks and street vendors.
pub mod food_trucks;
/// [r18-water] Residents' private boats at the marinas.
pub mod boats;
pub mod bridges;
pub mod society;
/// [r24-stress] Stress: the rules, causes and real-world anchors.
pub mod stress;
/// [social] Ties between citizens, conversations, crews and clubs.
pub mod social;
pub mod survey;
/// [talk] The mayor's chats with citizens, saved with the city.
pub mod talk;
/// [tourism] Visitors, attractions and hotels.
pub mod tourism;
/// [cable] Aerial cable cars: gondolas and aerial tramways.
pub mod cable;
/// [subway] Metro stations, lines and trains.
pub mod subway;
pub mod traffic;
pub mod transit;
pub mod trash;
pub mod waste;
pub mod vehicle;
pub mod versioned;
pub mod walk;
/// [grid-weather] Weather by climate; the wind and sun on the map.
pub mod weather;
pub mod world;
pub mod zoning;

pub use buildings::{Building, BuildingId, CivicPlan, Construction, Demolition, DemolitionReason, Occupant, SiteBlock, SiteBuilder, SiteContract, Tier};
pub use land_value::LandValue;
pub use market::{Business, BusinessKind, Hours, MarketStats, Resource};
pub use citizens::{Activity, Citizen, CitizenId, Household, HouseholdId, LifeStage, Memory, Purpose};
pub use clock::SimClock;
pub use identity::CityIdentity;
pub use economy::Economy;
pub use events::SimEvent;
pub use mind::{Decision, Intent, MindContext, MindProvider};
pub use plan::{Gesture, GestureId, Plan, PlanPreview, Project};
pub use roads::{NodeId, RoadNetwork, Segment, SegmentId};
pub use traffic::{Car, CarId, Cargo, LaneId, PlayerCar, Traffic};
pub use walk::{GroundsJunction, GroundsKind, WalkGraph};
pub use vehicle::{BodyType, CarEvent, CarPlace, Errand, Livery, OwnedCar, ParkKind, ParkSpot, VehicleClass, VehicleId, VehicleModel, Vehicles};
pub use bots::{BotId, Bots, DeliveryBot};
pub use power::{Battery, BatteryKind, PlantSite, PowerPlantKind, PowerStats, Weather};
pub use landscape::{Climate, Landscape, LandscapeParams, LandscapePreset, MapEdge, WaterKind};
pub use ground::{Contamination, GroundSample, Soil};
pub use industry::{IndustryKind, IndustrySite};
pub use ports::{Port, PortId, PortKind, Ports, Ship, ShipKind};
pub use park::{ParkFeature, ParkLayout};
pub use subway::{MetroLine, MetroLineId, MetroTrain, MetroTrainId, Subway, SubwayStats};
pub use transit::{BusRoute, BusStop, DispatchProblem, LineProblem, RouteId, Transit, TransitStats};
pub use rail::{Facility, FacilityId, Rail, RailFacility, RailLink, RailStats, Train, TrainId, TrainKind};
pub use services::{BuildCategory, Incident, IncidentKind, Placeable, ServiceKind, ServiceSite, Services, ServiceStats, Unit, UnitId, UnitKind};
pub use world::{CableStop, SiteWant, StationSite};
pub use world::HillRoute;
pub use world::{DrawRequest, LaidBy, LaidPreview, LaidWay, PreviewCheck, PathLevel, PlannedRoad, RingKept, RoadRefusal};
pub use world::{GridAsset, PlacementSite, PlantGroup, PlantJoin, PlantPreview, PlantRow, World, WorldConfig, RIGHTING_MIN};
pub use world::{ApproachView, Blocker, Held, Joint, CrossingView, ImpactRow, IntersectionView, LaneView, MoveView, PhaseView, PlanImpact, ProjectCheck, CheckKey, Trial};
/// [camera]
pub use world::{Gift, Holding, GIFT_AMOUNT};
pub use world::{TowerOrder, TowerSite};
pub use world::{DriveBlock, DriveGround, DRIVE_STEP};
pub use world::{LotFit, LotNeed};
pub use zoning::{LandUse, Lot, LotId, Parcel, ParcelKey, ParcelMap, Zone, ZoneId};

pub use glam::Vec2;

/// Deterministic random number generator used everywhere in the simulation.
pub type SimRng = rand_chacha::ChaCha8Rng;

/// Build a seeded RNG for a sub-system or an entity, so that generators stay
/// deterministic regardless of the order other systems consume randomness.
pub fn rng_for(seed: u64, salt: u64) -> SimRng {
    use rand::SeedableRng;
    SimRng::seed_from_u64(seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}
