//! Lane-level traffic: lanes derived from the road graph, generated
//! intersections with connector lanes and signal phases, lane-graph
//! pathfinding, and car-following (intelligent driver model) microtraffic.
//!
//! Junction approaches carry lane arrows (`Lane::arrows`, a mask of
//! `LEFT | STRAIGHT | RIGHT`): by default a two-lane approach has a left-only
//! lane and a straight-and-right lane, wider ones a left lane (two when left
//! demand is high), straight lanes and a straight-and-right lane; a quiet
//! left becomes a shared left-and-straight lane. The defaults follow the
//! turning counts and can be overridden per approach (`Traffic::junctions`).
//! Connectors exist for every movement and are `permitted` by the arrows,
//! so arrows change without renumbering lanes. Routes include lane changes as steps between parallel lanes
//! of a segment, so a car moves to the lane its next turn needs as early as
//! a gap allows. A change is taken only when it is safe by the IDM for the
//! car and for the follower in the target lane; the car then belongs to
//! the new lane at once and drifts across sideways over a few seconds
//! (`Car::lateral`). Cars also overtake vehicles that hold them up (a bus
//! at a stop, a slower truck) when a parallel lane has room.
//!
//! The lane network is rebuilt from the road network whenever roads change
//! and is never serialised; cars are.

use crate::buildings::BuildingId;
use crate::citizens::CitizenId;
use crate::market::Resource;
use crate::roads::{project_on_segment, NodeId, RoadNetwork, SegmentId, LANE_WIDTH, SHOULDER};
use glam::Vec2;
use serde::{Deserialize, Serialize};
use slotmap::{new_key_type, SlotMap};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, VecDeque};

mod arrows;
mod body;
mod build;
mod conflict;
pub use conflict::{Conflict, ConflictKind, JunctionKind, YieldRule, YieldSample};
mod crash;
mod crosswalk;
mod diverge;
pub use diverge::FLOW_PLANS;
mod eta;
mod driver;
mod follow;
mod gridlock;
mod hazard;
mod junction;
mod kerb;
mod landmarks;
mod lane;
mod lane_change;
mod lane_map;
mod paths;
mod place;
mod player;
mod ramps;
mod reach;
mod remap;
mod roundabout;
mod routing;
mod scene;
mod signals;
mod siren;
mod stunt;
mod substep;
mod tolls;
mod vehicle;
mod why;
// [r33-traffic] One stuck ladder on one stall clock.
pub mod stuck;
use stuck::Rung;

pub use crosswalk::{Hold, PedTraffic, LEADING_WALK_S, PED_CLEARANCE};
pub use routing::{lane_landmarks, set_lane_landmarks, Detour, TRACK_ACCESS_COST};
#[cfg(any(test, feature = "probes"))]
pub use routing::{landmark_build_stats, no_way_back_stats, record_route_searches, route_search_stats, take_capped_searches, take_route_samples};
pub use remap::CarryReport;
pub use roundabout::{RingLanes, RingNode, RING_CRITICAL_GAP, RING_SPEED};
pub use scene::SceneZone;
pub use siren::{pulls_over, OffLaw, OffLawMove, PURSUIT_SPEED_FACTOR};
pub use why::{JamChain, StopReason};
pub use arrows::*;
pub use paths::*;
pub use build::*;
pub use driver::*;
use follow::idm_with;
pub use gridlock::*;
pub use lane::*;
pub use lane_map::{new_index, EndJunction, LaneMap, LaneWay, NetBound, RoadLaneWay};
/// [r5-drive] A vehicle's body width, for the player's car to bump into.
pub use hazard::body_width as hazard_width;
pub use player::{PlayerCar, PLAYER_HALF_LEN, PLAYER_HALF_WID, PLAYER_LATERAL};
pub use signals::*;
use stunt::step_stunt;
pub use vehicle::*;

new_key_type! {
    pub struct CarId;
}

pub type LaneId = u32;

pub const CAR_LENGTH: f32 = 4.5;
/// [r39-cars] Seconds a vehicle put to stand until the world sends it on
/// holds (a truck in a depot's bay, or in line at its gate): no end of its
/// own, so its reason says where it stands, not that it is unloading.
pub const OPEN_HOLD: f32 = 1.0e7;
pub const BUS_LENGTH: f32 = 12.0;
const ROAD_SPEED: f32 = 13.0;
/// Highway carriageways (one-way, three lanes or more).
pub const HIGHWAY_SPEED: f32 = 25.0;
const CONNECTOR_SPEED: f32 = 6.0;
/// [r23-roads] (GAP-1) The waits a route search expects at a junction,
/// seconds: a signal (about half a red of a two-phase cycle), a left turn
/// across oncoming traffic on top, and at a junction without signals:
/// first come first served, giving way to a main road, stopping first.
const SIGNAL_DELAY: f32 = 7.0;
const LEFT_TURN_DELAY: f32 = 4.0;
const OPEN_DELAY: f32 = 3.0;
const GIVE_WAY_DELAY: f32 = 5.0;
const STOP_DELAY: f32 = 8.0;
/// [r23-roads review] Giving way onto a roundabout's ring.
const RING_ENTRY_DELAY: f32 = 5.0;
/// [r23-roads] Seconds a route search adds for entering a ring packed
/// with cars (`Rooms::ring_busy`), and the ring length one car takes.
const RING_FULL_DELAY: f32 = 120.0;
const RING_CAR_ROOM: f32 = 8.0;
/// [r23-roads] (GAP-6) A side-road driver lets by a main-road car this
/// many seconds from the junction, and pushes out anyway after standing
/// this long (`GIVE_WAY_PATIENCE`, seconds stalled).
const GIVE_WAY_SECONDS: f32 = 4.0;
/// Deceleration (m/s²) a driver plans with to meet a lower speed limit
/// ahead (a ramp's eased limit, a turn), braking early instead of at the
/// line.
const ANTICIPATE_BRAKE: f32 = 1.5;
/// How far ahead (m) a driver reads the limits of the lanes on its route.
const ANTICIPATE_REACH: f32 = 220.0;
/// Hardest deceleration (m/s²) the free-road term of the car-following
/// model asks for when a car is over its desired speed. Plain IDM gives
/// `a (1 - (v/v0)^4)`, which for a car at 25 m/s entering a 6 m/s lane is
/// -250 m/s²: it stopped dead in one step and pulled away again (the
/// stop-go "jitter" on ramps). Drivers anticipate limits, so this only
/// trims what is left over.
const FREE_BRAKE: f32 = 3.0;
/// Sideways acceleration (m/s²) drivers accept on a ramp's bends: what
/// caps a curved ramp's eased limit (`v = sqrt(a r)`).
const RAMP_LATERAL: f32 = 3.0;
const IDM_ACCEL: f32 = 1.4;
const IDM_BRAKE: f32 = 2.0;
const IDM_MIN_GAP: f32 = 2.0;
/// Metres a car would have to be shoved back past the start of its lane
/// beyond which it stands on the car ahead (a pile), not just close behind.
const PILE_OVERLAP: f32 = 2.5;
const IDM_HEADWAY: f32 = 1.2;
const GREEN_SECONDS: f32 = 14.0;
const CLEARANCE_SECONDS: f32 = 3.0;
const LOOKAHEAD: f32 = 90.0;
/// [r46-bends] The most lanes a driver looks along for that. A curve is many short ones: a
/// piece of 4 m and its joint to the next are two. (It was four lanes, however short: a red
/// light or a queue behind a curve was seen 10 m ahead, and braked for with 10 m/s² and more.)
const LANES_AHEAD: usize = 28;
/// Lane arrow bits.
pub const LEFT: u8 = 1;
pub const STRAIGHT: u8 = 2;
pub const RIGHT: u8 = 4;
/// A protected left arrow at the start of a green: its length, and how long
/// it runs at least before it ends for want of left turners.
const ARROW_SECONDS: f32 = 7.0;
const ARROW_MIN: f32 = 3.0;
/// A left turner that has yielded to oncoming traffic this long at the head
/// of its lane gets an arrow next time; a queue of left turners in a lane
/// of their own gets one once its head has yielded `LEFT_YIELDING`.
const LEFT_STARVED: f32 = 20.0;
const LEFT_YIELDING: f32 = 6.0;
/// How often (traffic seconds) default lane arrows are revised from the
/// turning counts.
const ADAPT_SECONDS: f32 = 600.0;
/// Passing a waiting left turner on the right: only below this speed, on
/// the shoulder, with a car this wide, stopping this far short of the lane
/// end so the crossing stays clear.
const PASS_MAX_SPEED: f32 = 8.0;
const CAR_WIDTH: f32 = 1.8;
const PASS_LATERAL_SPEED: f32 = 1.4;
/// (One that stands right behind the turner edges out by as much.)
const PASS_EDGES_OUT: f32 = 0.7;
const CROSSING_SETBACK: f32 = 3.0;
/// [rail-crossing] Hardest a driver brakes to stop for a level crossing's
/// lights; closer than that they go on over.
const RAIL_STOP_BRAKE: f32 = 4.5;
/// [rail-crossing] How far short of the end of its lane a vehicle's front
/// stops for a level crossing: its body (drawn about its front point) stays
/// behind the painted stop line.
const RAIL_STOP_SHORT: f32 = 3.5;
/// Left turn waits remembered for the report.
const LEFT_WAIT_WINDOW: usize = 500;
/// Shortest green before an actuated signal may cut to a waiting approach.
const MIN_GREEN: f32 = 5.0;
/// A car this close to the stop line (or in the junction) asks for a green.
const DEMAND_REACH: f32 = 40.0;
/// [fourth fix pass] A bike queue's discharge for the signals
/// (`signals::bike_green`): riders a second leaving one stop line (two
/// abreast at about 2,000 bikes an hour of green per bike lane each, a
/// little more out of a full box: research note section 4), the first
/// rider's start, and the longest a green runs for riders while another
/// phase waits (Copenhagen and Montreal run cycles of 60-100 s).
const BIKE_FLOW: f32 = 1.5;
const BIKE_START_S: f32 = 2.0;
const MAX_GREEN: f32 = 40.0;
/// Routing penalty (metres) for a lane change and per vehicle on a lane,
/// so routes spread over parallel lanes and around queues.
pub(crate) const LANE_CHANGE_COST: f32 = 8.0;
const QUEUE_COST: f32 = 6.0;
/// Extra routing cost of a lane change on a piece of lane with less than
/// `SHORT_CHANGE_LEN` before the solid line of the junction ahead (planned
/// as long as it can be, `SOLID_LINE_MAX`): drivers pick their lane
/// well before the junction, and a change planned into the last metres is
/// the one that is never made.
const SHORT_CHANGE_COST: f32 = 60.0;
const SHORT_CHANGE_LEN: f32 = 40.0;
/// Routing cost of a lane change planned on a piece that lies wholly in
/// the solid-line zone before a junction, or leaves less than
/// `CHANGE_ROOM_MIN` metres before it: possible only as a last resort
/// (round the block is the better way). It was 300 m, and with queues
/// counted drivers in a player's city planned the change into the last
/// two metres before a left-only lane's stop line, then stood there to
/// squeeze across into the right-turn queue (F20/F21).
const SOLID_CHANGE_COST: f32 = 1000.0;
/// A change needs at least this much lane before the solid line.
const CHANGE_ROOM_MIN: f32 = 12.0;
/// [lanes] Extra cost per vehicle on the lane changed into, the closer to
/// the solid line the change is planned: cutting into a queue at its head
/// waits for someone to let you in, so the change is planned upstream
/// before the queue (and the queue on the far lane counts against the
/// late change, not only the early one).
const CUT_IN_COST: f32 = 6.0;
/// The solid line before a junction (or a roundabout entry): no lane
/// changes in the last `SOLID_LINE_MIN` metres, more at speed (as far as a
/// car covers in `SOLID_LINE_SECONDS`, up to `SOLID_LINE_MAX`), nor inside
/// the junction. A car not yet in the lane its turn needs by then carries
/// on in its own lane and finds another way (it misses the turn).
const SOLID_LINE_MIN: f32 = 20.0;
const SOLID_LINE_SECONDS: f32 = 2.0;
const SOLID_LINE_MAX: f32 = 32.0;
/// [r25-buses] A street from one junction to the next shorter than this
/// (to the next stop line) is a short link: too short to change lanes on
/// in time (`SOLID_LINE_MAX` of solid line and less than `SHORT_CHANGE_LEN`
/// of room), so the lanes going straight on into it are the lanes drivers
/// have at the next junction (`LaneNetwork::through_short_link`).
const SHORT_LINK: f32 = 60.0;
/// A lane change glides over this many seconds of driving (at least
/// `GLIDE_MIN` metres, at most `GLIDE_MAX`).
const GLIDE_SECONDS: f32 = 3.0;
const GLIDE_MIN: f32 = 8.0;
const GLIDE_MAX: f32 = 45.0;
/// Metres a second a stopped car mid-change still creeps across by, while it is in the way of
/// the lane it leaves.
const GLIDE_CREEP: f32 = 0.8;
/// [r47-small] A vehicle goes to the side as it rolls, by at most this much of what it goes on
/// (it steers so far). Slid over on the spot, cars skated sideways in every standing queue.
const STEERS_ASIDE: f32 = 0.4;
/// [r47-small] To make room a vehicle steers over within this many meters or so: the steeper the
/// further it has to go, and straight at the end.
const EASES_OVER: f32 = 4.0;
/// [r47-small] ...and so it comes back into the middle of its lane. (Quickly: on its way out from
/// the curb it has to be clear of the car parked ahead.)
const COMES_BACK: f32 = 1.5;
/// [r47-small] One that stands drives over into the lane beside it only with this much room
/// ahead there, meters.
const ROOM_TO_STEER: f32 = 5.0;
/// Hardest braking (m/s per s) a lane change may ask of the changer or of its
/// new follower; a car stopped at the end of its lane accepts a little more.
const LC_SAFE_BRAKE: f32 = 3.0;
const LC_FORCED_BRAKE: f32 = 4.5;
/// Acceleration gain (m/s per s) that makes an overtake worth it.
const OVERTAKE_GAIN: f32 = 0.6;
/// Seconds after a lane change before the next discretionary one.
const LC_COOLDOWN: f32 = 4.0;
/// Sideways speed (m/s) of the drift back to the middle of the lane, at most.
const LC_LATERAL_SPEED: f32 = 0.9;
/// [rage] A way round a full exit is taken only if it is at most this many
/// metres, or this share of the drive left, longer (whichever is more):
/// a far longer one just carries the car back into the jam from another
/// side. A raging driver in a player's city drove loops through tunnels
/// for 1,431 minutes on a drive of an hour, rerouted round each full exit
/// it came to (F18).
const REROUTE_DETOUR_M: f32 = 350.0;
const REROUTE_DETOUR_SHARE: f32 = 0.6;
/// [r2-traffic] In a re-plan from a stall every vehicle on a lane weighs
/// this many metres (a queue is time, not distance), and turning back (a
/// U-turn, a dead end's turning circle) this many: a jammed car went out
/// and back down five dead ends off one avenue (K52).
const REPLAN_QUEUE_COST: f32 = 20.0;
/// [r23-roads] Lanes a route search expands before it gives up.
pub const ROUTE_EXPANSION_CAP: usize = 20_000;
const TURNBACK_COST: f32 = 250.0;
/// [r2-traffic] Metres a U-turn at a junction counts for in any route: it
/// is slow and waits on the oncoming stream, so it is taken only when it
/// saves a real detour (round the block is often as quick).
const UTURN_COST: f32 = 60.0;
/// [r2-traffic] Metres each vehicle already on the lane a U-turn turns
/// back into adds to it.
const UTURN_QUEUE_COST: f32 = 30.0;
/// [r2-traffic] Traffic seconds a car remembers a way it gave up on (a
/// full exit, a turn it could not get into), so the next re-plan does not
/// send it back the same way; at most `AVOID_MAX` remembered.
const AVOID_SECONDS: f32 = 900.0;
const AVOID_MAX: usize = 6;
/// Seconds before a car with no other way than the lane change it could
/// not make looks for one again.
const SOLID_RETRY: f32 = 2.0;
const KERB_SLIDE_REACH: f32 = 80.0;
/// A stalled car tries another way at most this often, doubling the wait
/// after every try that leaves it standing (from `REROUTE_LANE_CHANGE_AFTER`).
const REROUTE_BACKOFF_MAX: f32 = 320.0;
// (DEAD_END_GIVE_UP: `Rung::DeadEndGiveUp` in `traffic/stuck.rs`.)
/// Trucks cruise a little below the limit, which is what gets them overtaken.
const TRUCK_SPEED_FACTOR: f32 = 0.85;
/// [services] Emergency vehicles drive this much over the limit; cars
/// pulled over for one stand this far to the right (`traffic/siren.rs`).
const SIREN_SPEED_FACTOR: f32 = 1.25;
const SIREN_PULL_ASIDE: f32 = 1.6;
/// [carlife] A vehicle this long on one route (traffic seconds) looks for
/// another way from where it stands; it is never taken off the road.
const REPLAN_AFTER: f32 = 1800.0;

/// Angle `a` to `b` by `t`, the short way round.
pub use crate::geom::lerp_angle;

/// [r25-flagsb] (PT30-16) A vehicle taken off the road this tick: where it
/// stood, what it was, and whether it was seen off the carriageway (driving
/// in at a gate, `Traffic::remove_car_into`) or simply went.
#[derive(Clone, Copy, Debug)]
pub struct Gone {
    pub id: CarId,
    pub pos: Vec2,
    pub heading: f32,
    pub body: crate::vehicle::BodyType,
    /// A lorry (it had a load or an empty run).
    pub lorry: bool,
    pub drove_in: bool,
}

/// [r25-flagsb] (PT30-16, Harvey: "then it just disappears when it gets
/// there") A vehicle leaving the road for a yard, a depot or a lot: from
/// where it stood at the kerb in through the gate to `to`, on the lot. It
/// is off the road's books already; the app keeps drawing it for the few
/// seconds the turn in takes, so nothing blinks out at the kerb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveIn {
    pub car: CarId,
    pub from: Vec2,
    pub heading: f32,
    pub to: Vec2,
    /// Its length, metres (how long the turn in takes).
    pub length: f32,
}

impl DriveIn {
    /// [r47-small] Where a vehicle `length` meters long with its front at `from`, at the curb,
    /// comes to stand as it turns in there and goes `reach` meters across: as far ahead as its
    /// turning circle takes, so that it goes in square to the street. (It was sent to a place
    /// right beside it, which no wheel turns to.)
    pub(crate) fn onto_the_lot(from: Vec2, heading: f32, length: f32, reach: f32) -> Vec2 {
        let ahead = Vec2::from_angle(heading);
        from + ahead * (1.3 * length).clamp(6.0, 11.0) + ahead.perp() * reach
    }
}

/// [r45-apart] Who is parked along the lanes: from tail to front along each,
/// for the lanes as they were laid at `laid` (`LaneNetwork::version`).
#[derive(Clone, Debug, Default)]
pub struct Parked {
    pub lanes: crate::hash::FastMap<LaneId, Vec<(f32, f32)>>,
    pub laid: u64,
    /// Whoever stands at a curb in no parking slot: food trucks trading, cabs,
    /// police cars and ambulances.
    pub others: Vec<(SegmentId, SceneZone)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Traffic {
    #[serde(skip)]
    pub net: LaneNetwork,
    pub cars: SlotMap<CarId, Car>,
    /// [r25-flagsb] (PT30-16) Vehicles taken off the road this tick, and
    /// the ones among them driving in at a gate (both start afresh every
    /// tick: `World::step_traffic`).
    #[serde(skip)]
    pub gone: Vec<Gone>,
    #[serde(skip)]
    pub drive_ins: Vec<DriveIn>,
    /// [r38-traffic] The lane rules of a save from before `junctions` held
    /// them (migration 25).
    #[serde(default, rename = "lane_use", skip_serializing)]
    pub(crate) legacy_lane_use: Vec<junction::LegacyLaneUse>,
    /// The most recent left turns' waits, seconds.
    #[serde(skip)]
    pub left_waits: VecDeque<f32>,
    #[serde(skip)]
    adapt_clock: f32,
    /// [driving] Crashes decided since the world last drained them.
    #[serde(skip)]
    pub crashes: Vec<CrashReport>,
    #[serde(default)]
    pub next_crash: u32,
    /// [driving] The traffic model's random stream (crashes only).
    #[serde(default)]
    pub rng: u64,
    /// [driving] Red lights run (counted by the world per day).
    #[serde(default)]
    pub red_runs: u32,
    /// [pedestrians] Walk lights, crossings in use and who drove over one
    /// (`traffic/crosswalk.rs`).
    #[serde(skip)]
    pub peds: PedTraffic,
    /// [tolls] Vehicles that drove through a toll booth since the world
    /// last drained them.
    #[serde(skip)]
    pub toll_passes: Vec<TollPass>,
    /// [toll-inspect] Vehicles set off this tick while some road is tolled:
    /// the world checks whether their route went round a booth. With where
    /// along its first lane each set off.
    #[serde(skip)]
    pub toll_checks: Vec<(CarId, f32)>,
    /// [road-inspect] Street pieces (segment index) vehicles drove onto this
    /// tick, one entry a vehicle; the world drains them into the hourly
    /// counts (`crate::road_traffic`).
    #[serde(skip)]
    pub segment_entries: Vec<u32>,
    /// [tools] The player's junction settings (signals, phase greens, the
    /// left arrow, banned left turns, the lanes of each approach), the one
    /// store of them, reapplied on every rebuild by position
    /// (`traffic/junction.rs`). Saves before version 25 call it
    /// `junction_rules`.
    #[serde(default, alias = "junction_rules")]
    pub junctions: Vec<crate::junctions::JunctionSettings>,
    /// [scene] What stands at the roadside this tick for traffic to slow
    /// for and steer round (fire engines at a fire), set by the world
    /// before every step (`traffic/scene.rs`).
    #[serde(skip)]
    pub scenes: Vec<SceneZone>,
    /// [r45-crowd] The riders beside a street's parked cars, by lane: how far
    /// along it and how fast (m, m/s), set by the world before every step
    /// (`World::riders_in_lanes`). Drivers swing out to pass them
    /// (`room_for_bikes`).
    #[serde(skip)]
    pub bikes: crate::hash::FastMap<LaneId, Vec<(f32, f32)>>,
    /// [r45-apart] The cars parked along the streets, set by the world before
    /// every step (`World::parked_in_lanes`).
    #[serde(skip)]
    pub parked: Parked,
    /// [r45-apart] Who stood at the curb after the last step, by street, for
    /// whoever looks for a place to park there.
    #[serde(skip)]
    pub at_curbs: crate::hash::FastMap<SegmentId, Vec<SceneZone>>,
    /// [r45-apart] Where the bodies of vehicles that have driven on still lie
    /// (`traffic/body.rs`).
    #[serde(skip)]
    tails: body::Tails,
    /// [insight] What happened to vehicles since the world last drained
    /// them, for their history (`crate::insight`): street pieces driven
    /// onto, re-plans and why. Recording only.
    #[serde(skip)]
    pub notes: Vec<(CarId, crate::insight::Note)>,
    /// [r5-drive] The player's own car in Drive mode, set by the app before
    /// every tick (`traffic/player.rs`); never saved, `None` otherwise.
    #[serde(skip)]
    pub player: Option<PlayerCar>,
    /// [r5-drive] Vehicles the player's car held back on the last substep.
    #[serde(skip)]
    pub player_held: Vec<CarId>,
    /// [r5-drive] Seconds into the current step (the player's prediction).
    #[serde(skip)]
    player_clock: f32,
    /// [r47-small] Steps taken since the city was loaded: which one the cars'
    /// poses show (`Car::way`).
    #[serde(skip)]
    pub steps: u64,
    /// [r26-lanepaths] Lane path rules a rebuild dropped because the
    /// junction changed under them: (the junction, the street, why); the
    /// world tells the player (`SimEvent::LanePathsDropped`).
    #[serde(skip)]
    pub dropped_lane_paths: Vec<(Vec2, SegmentId, &'static str)>,
    /// [r26-lanepaths] Turns missed at the solid line before a junction
    /// (the driver found another way rather than stop for a gap) since
    /// the counter was read, and the metres those new ways added; on
    /// highways separately. Measurement only (probes).
    #[serde(skip)]
    pub missed_turns: MissedTurns,
    /// [r27-yield] Give way by the rules before r27-yield (to anyone in
    /// the junction box, any main-road car, any oncoming car, whatever
    /// their path). Measurement only: probes set it for the "before".
    #[serde(skip)]
    pub yield_legacy: bool,
}

/// [r26-lanepaths] See `Traffic::missed_turns`.
#[derive(Clone, Debug, Default)]
pub struct MissedTurns {
    pub count: u64,
    pub extra_m: f64,
    pub highway: u64,
    pub highway_extra_m: f64,
    pub buses: u64,
}

impl Traffic {
    pub fn rebuild(&mut self, roads: &RoadNetwork) {
        self.rebuild_with(roads, None);
    }

    /// `rebuild`, with the lanes `laid` from these roads already.
    fn rebuild_with(&mut self, roads: &RoadNetwork, laid: Option<LaneNetwork>) {
        crate::prof!("tr.net", self.net.renew(roads, laid));
        // [tools] The player's junction settings first: a banned left
        // takes the movement away before the arrows are fitted.
        // [r23-roads] (GAP-6) Main roads by class, before the player's rules.
        crate::prof!("tr.assign_controls", self.net.assign_controls(roads));
        crate::prof!("tr.apply_junction_rules", self.apply_junction_rules(roads));
        // Player arrows go back on their approaches by geometry
        // (`traffic/remap.rs`): ids are renumbered by every rebuild.
        crate::prof!("tr.apply_lanes", self.apply_lanes(roads));
        // [r38-traffic] The lights of junctions whose signals the player
        // switched on or off.
        self.net.apply_signals();
        // [r2-traffic] U-turns follow the signals and arrows just set.
        self.net.refresh_uturns();
    }

    /// After loading a save the lane network is rebuilt; put cars back on
    /// their lanes and drop any whose route no longer exists. [r47-cross] Or
    /// does not hang together: laid by another version, the lanes have other
    /// numbers, and a car went on here and there about the city.
    pub fn reattach_cars(&mut self) -> Vec<(CarId, Car)> {
        let lane_count = self.net.lanes.len() as LaneId;
        let invalid: Vec<CarId> = self
            .cars
            .iter()
            .filter(|(_, c)| c.route.iter().any(|&l| l >= lane_count) || c.idx >= c.route.len() || c.route[c.idx..].windows(2).any(|w| !self.net.steps_to(w[0], w[1])))
            .map(|(id, _)| id)
            .collect();
        let dropped: Vec<(CarId, Car)> = invalid.into_iter().filter_map(|id| self.cars.remove(id).map(|c| (id, c))).collect();
        for lane in &mut self.net.lanes {
            lane.cars.clear();
        }
        // [r2-traffic] What cars mean to avoid is on the lanes as saved, like
        // their routes.
        for c in self.cars.values_mut() {
            c.avoided.retain(|&(l, _)| l < lane_count);
        }
        let ids: Vec<CarId> = self.cars.keys().filter(|&id| !self.cars[id].entering && !self.cars[id].in_stunt()).collect();
        for id in ids {
            let lane = self.cars[id].route[self.cars[id].idx];
            // (Past the lane's end it goes on over at the next step.)
            self.insert_sorted(lane, id);
        }
        dropped
    }

    /// [insight] Leave a note for the car's history. Bounded for a traffic
    /// model run without a world to drain it (tests).
    pub fn note(&mut self, id: CarId, note: crate::insight::Note) {
        if self.notes.len() >= 200_000 {
            self.notes.clear();
        }
        self.notes.push((id, note));
    }

    /// [insight] A re-plan for the history: the metres left on the car's
    /// route now and on `new` (from where it stands), and where the lane it
    /// avoids begins. Call before the route is swapped.
    pub fn note_replan(&mut self, id: CarId, why: crate::insight::Why, avoided: Option<LaneId>, new: Option<&[LaneId]>) {
        let Some(c) = self.cars.get(id) else { return };
        let before = c.route.get(c.idx..).map_or(0.0, |r| self.net.route_length(r, c.s));
        let after = new.map(|r| self.net.route_length(r, c.s));
        let avoided = avoided.and_then(|l| self.net.lanes.get(l as usize)).and_then(|l| l.points.first().copied());
        self.note(id, crate::insight::Note::Replan { why, avoided, before_m: before, after_m: after });
    }

    /// [r25-flagsb] (PT30-16) Take a vehicle off the road as it turns in at
    /// a gate: it drives from the kerb to `to` (a place on the lot it
    /// belongs in) before it is gone from sight (`DriveIn`).
    pub fn remove_car_into(&mut self, id: CarId, to: Vec2) -> Option<Car> {
        if let Some(c) = self.cars.get(id) {
            self.drive_ins.push(DriveIn { car: id, from: c.pos, heading: c.heading, to, length: c.length() });
        }
        let car = self.remove_car(id)?;
        if let Some(g) = self.gone.iter_mut().rev().find(|g| g.id == id) {
            g.drove_in = true;
        }
        Some(car)
    }

    pub fn remove_car(&mut self, id: CarId) -> Option<Car> {
        let car = self.cars.remove(id)?;
        self.gone.push(Gone { id, pos: car.pos, heading: car.heading, body: car.model.body, lorry: car.heavy(), drove_in: false });
        // [r4-hillside] Off every lane listing it: usually only the one it
        // is on, but a car part way through a lane change or just over a
        // lane's end can be listed on another too, and an id left behind
        // there pointed at nothing (a crossing's look-up panicked on it).
        if let Some(l) = car.route.get(car.idx).and_then(|&lane| self.net.lanes.get_mut(lane as usize)) {
            l.cars.retain(|&c| c != id);
        }
        for l in self.net.lanes.iter_mut() {
            if l.cars.contains(&id) {
                l.cars.retain(|&c| c != id);
            }
        }
        Some(car)
    }

    /// Bookkeeping as a car moves from `from` onto `to`: turning counts for
    /// the approach's arrows, and the wait before a left turn.
    fn entered(&mut self, from: LaneId, to: LaneId, id: CarId) {
        // [road-inspect] Counted onto the street piece it drives onto.
        if let LaneKind::Road { segment, forward, .. } = self.net.lanes[to as usize].kind {
            self.segment_entries.push(segment.0);
            // [insight] And into the car's history.
            let at = self.net.lanes[to as usize].points.first().copied().unwrap_or_default();
            self.note(id, crate::insight::Note::Entered { segment: segment.0, forward, at });
        }
        let (ap, turn) = (self.net.lanes[from as usize].approach, self.net.lanes[to as usize].turn);
        if !self.net.lanes[to as usize].is_connector() {
            return;
        }
        if let Some(a) = self.net.approaches.get_mut(ap as usize) {
            a.counts[(turn + 1) as usize] += 1.0;
            // counts are [left, straight, right]
        }
        if turn < 0 {
            let wait = std::mem::take(&mut self.cars[id].turn_wait);
            self.cars[id].yielded = 0.0;
            let node = self.net.lanes[to as usize].end_node;
            if let Some(inter) = self.net.node_intersection.get(node.0 as usize).copied().and_then(|i| self.net.intersections.get_mut(i)) {
                inter.left_turns += 1;
                inter.left_wait_sum += wait;
                inter.left_wait_max = inter.left_wait_max.max(wait);
            }
            self.left_waits.push_back(wait);
            if self.left_waits.len() > LEFT_WAIT_WINDOW {
                self.left_waits.pop_front();
            }
        } else {
            self.cars[id].turn_wait = 0.0;
            self.cars[id].yielded = 0.0;
        }
    }

    /// Advance all cars by `seconds` in `substeps` steps. Returns cars that
    /// reached their destination (they stay in `cars` until removed).
    pub fn step(&mut self, seconds: f32, substeps: usize) -> Vec<CarId> {
        let dt = seconds / substeps.max(1) as f32;
        // [r4-hillside] No lane lists a car that is gone: one left behind
        // (by a removal that missed the lane it was listed on) made the
        // crossings' look-ups panic on a citygen town once climbs changed
        // the traffic's timing.
        let cars = &self.cars;
        for l in self.net.lanes.iter_mut() {
            if l.cars.iter().any(|&c| !cars.contains_key(c)) {
                l.cars.retain(|&c| cars.contains_key(c));
            }
        }
        self.drop_dead_end_changes();
        for car in self.cars.values_mut() {
            car.prev_pos = car.pos;
            car.prev_heading = car.heading;
            car.age += seconds;
            car.drive.sets_out((car.pos, car.heading));
        }
        self.steps += 1;
        let mut arrived = Vec::new();
        self.player_clock = 0.0;
        let mut demand = Vec::new();
        for _ in 0..substeps {
            self.player_held.clear();
            crate::prof!("tr_signal_demand", self.signal_demand(&mut demand));
            crate::prof!("tr_ped_demand", self.ped_demand(&mut demand));
            // [r29-cycling] Crosswalks with someone on foot at them start
            // each green with a leading walk interval (`Intersection::lpi`).
            for (k, inter) in self.net.intersections.iter_mut().enumerate() {
                inter.lpi = self.peds.walk_calls.get(k).copied().unwrap_or(0);
            }
            crate::prof!("tr_step_signals", self.net.step_signals(dt, Some(&demand)));
            crate::prof!("tr_update_walk", self.update_walk(&demand));
            let claims = crate::prof!("tr_kerb_claims", self.kerb_claims());
            // [emergency] Sirens and fugitives plan their way round.
            crate::prof!("tr_plan_offlaw", self.plan_offlaw(dt));
            // [scene] Fire engines at the kerb, tow trucks at work.
            let zones = crate::prof!("tr_scene_zones", self.scene_zones());
            crate::prof!("tr_tails", self.find_tails());
            let accs = crate::prof!("tr_plan_substep", self.plan_substep(dt, &claims, &zones));
            crate::prof!("tr_apply_steps", self.apply_steps(accs, dt));
            for b in self.bikes.values_mut().flatten() {
                b.0 += b.1 * dt;
            }
            crate::prof!("tr_yield_to_sirens", self.yield_to_sirens(dt));
            crate::prof!("tr_tails", self.find_tails());
            crate::prof!("tr_pull_out_waiting", self.pull_out_waiting(dt));
            crate::prof!("tr_lane_changes", self.lane_changes());
            crate::prof!("tr_advance_lanes", self.advance_lanes(&mut arrived));
            if self.net.tolls {
                crate::prof!("tr_toll_gates", self.toll_gates());
            }
            crate::prof!("tr_reorder_passers", self.reorder_passers());
            crate::prof!("tr_offlaw_reorder", self.offlaw_reorder());
            crate::prof!("tr_collisions", self.collisions());
            crate::prof!("tr_crosswalk_conflicts", self.crosswalk_conflicts());
            crate::prof!("tr_hazards", self.hazards(dt));
            crate::prof!("tr_place_cars", self.place_cars(dt));
            self.player_clock += dt;
        }
        crate::prof!("tr_reroute_stalled", self.reroute_stalled(seconds));
        self.at_curbs = self.find_at_curbs();
        self.adapt_clock += seconds;
        if self.adapt_clock >= ADAPT_SECONDS {
            self.adapt_clock = 0.0;
            self.adapt_arrows();
        }
        arrived
    }
}

#[cfg(test)]
mod tests;
