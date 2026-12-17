//! Citizens: daily upkeep, immigration and emigration, jobs, decisions,
//! journeys (`travel_to`, `arrive`, `wander`) and footfall.

use super::*;
use crate::citizens::{Household, HouseholdId, LifeStage, TripMode, GROCERIES_PER_PERSON_DAY, PENSION, POCKET_MONEY};
use crate::vehicle::{VehicleClass, VehicleModel};

mod household;
#[cfg(test)]
pub(in crate::world) use household::CAR_BUYS_PER_TICK;
#[cfg(test)]
pub(in crate::world) use household::{STEEP_HOME_CLIMB, VIEW_SPREAD_M};
mod population;
mod decide;
#[cfg(test)]
pub(in crate::world) use decide::{TRIP_STARTS_PER_TICK, WANDER_REACH};
mod arrive;
pub(in crate::world) mod travel;
#[cfg(test)]
pub(in crate::world) use travel::{WALK_FAR, WALK_RULED_OUT};

/// Most households in one arrival, however empty the town.
const MAX_ARRIVALS: u32 = 12;
/// How long (ticks) a late mind answer for someone on their way is still
/// acted on once they arrive: an hour. Older, the moment it answered has
/// passed and the citizen decides afresh.
pub(super) const DEFERRED_INTENT_TTL: u64 = 60;
/// Share of working-age adults out of work above which, with no job free,
/// households mostly stop arriving.
const JOBLESS_SLOWS_ARRIVALS: f32 = 0.05;
/// Households look for homes whose rent is at most this share of income.
pub const AFFORDABLE_SHARE: f32 = 0.35;
/// Rent over this share of income is stress: they move somewhere cheaper,
/// or leave once the money is gone.
pub const RENT_STRESS_SHARE: f32 = 0.5;
/// [r19-housing] A household this deep in debt a head, with the rent not
/// to blame (`RENT_STRESS_SHARE`), takes a cheaper home when one is free.
pub const DEBT_MOVE_PER_HEAD: f32 = 80.0;
/// [r19-housing] This deep a head, with nowhere cheaper, they give up on
/// the town (family elsewhere takes them in) instead of sinking for ever.
pub const DEBT_LEAVE_PER_HEAD: f32 = 250.0;

/// Cover charge at a venue's door.
pub(super) const VENUE_COVER: f32 = 15.0;

/// What a trip asks of the mode choice: from where to where, for what,
/// and which modes are allowed this time.
#[derive(Clone, Copy, Debug)]
pub struct TripQuery {
    pub from: Vec2,
    pub to: Vec2,
    pub target: BuildingId,
    pub purpose: Purpose,
    pub allow_transit: bool,
    pub allow_car: bool,
    pub allow_bike: bool,
}

/// How a trip would be made, concretely.
#[derive(Clone, Copy, Debug)]
pub enum ModePlan {
    Walk,
    Bike,
    /// A bus ride; [bike-racks] `bike`: a cyclist riding to the stop and
    /// putting the bike on the bus's rack.
    Bus { route: RouteId, board: usize, alight: usize, stop: Vec2, bike: bool },
    Train { board: BuildingId, alight: BuildingId, stop: Vec2 },
    /// [subway] A metro ride on one line, walking to `stop` (the entrance).
    Subway { line: crate::subway::MetroLineId, board: BuildingId, alight: BuildingId, stop: Vec2 },
    /// The citizen's car, parked at `at`.
    Car { car: crate::vehicle::VehicleId, at: Vec2 },
    /// [passengers] A seat in `driver`'s car, setting off from here.
    Lift { driver: CitizenId },
    /// [taxis] Hail a cab: wait at `wait_at` for one coming to `at` on
    /// `segment` (`world/taxis.rs`).
    Taxi { segment: SegmentId, at: Vec2, wait_at: Vec2 },
    /// [ferry-islands] Across the water by ferry from `board`'s pier
    /// (`stop`, where to wait) to `alight`'s (`world/islands.rs`).
    Ferry { board: BuildingId, alight: BuildingId, stop: Vec2 },
    /// [r18-ferries] The citizen's car (parked at `at`) driven to `board`'s
    /// ramp and across on the car ferry to `alight` (`world/car_ferry.rs`).
    CarFerry { car: crate::vehicle::VehicleId, at: Vec2, board: BuildingId, alight: BuildingId },
    /// [cable] A cable car ride on one line, walking to `stop` (the
    /// station's entrance).
    Cable { line: crate::cable::CableLineId, board: crate::cable::CableStationId, alight: crate::cable::CableStationId, stop: Vec2 },
    /// [bike-parking] Bike and ride: ride to `stop`, lock the bike at its
    /// rack and take `leg` from there; the bike waits for the way back.
    ParkRide { stop: Vec2, leg: TransitLeg },
}

/// One way to make a trip and what it would cost the traveller, in
/// minute-equivalents: `minutes` weighed by ambition, `money` by income,
/// `comfort` by personality (negative is a pleasure), and the remembered
/// `pain` of the mode times `PAIN_WEIGHT`.
#[derive(Clone, Copy, Debug)]
pub struct ModeOption {
    pub mode: TripMode,
    pub minutes: f32,
    pub money: f32,
    pub comfort: f32,
    pub pain: f32,
    pub cost: f32,
    pub plan: ModePlan,
}

/// Minute-equivalents one remembered bad half-hour adds to a mode.
pub const PAIN_WEIGHT: f32 = 20.0;

/// [r25-realmin] The weight of a trip's minutes for a person of this
/// `ambition` (`0..1`).
pub fn time_weight(ambition: f32) -> f32 {
    0.7 + 0.6 * ambition
}

/// [r25-realmin] What an option costs the traveller (`ModeOption::cost`),
/// in clock minute-equivalents: the clock `minutes` by `time_w`, the
/// `money` by `money_w` (`World::money_weight`: a real value of time, as
/// clock minutes), the comfort and the remembered pain. Every mode's
/// option builder weighs through here.
pub fn option_cost(minutes: f32, time_w: f32, money: f32, money_w: f32, comfort: f32, pain: f32) -> f32 {
    minutes * time_w + money * money_w + comfort + PAIN_WEIGHT * pain
}
