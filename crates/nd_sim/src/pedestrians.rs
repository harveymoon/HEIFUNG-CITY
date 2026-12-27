//! [pedestrians] People on foot and the rules of the road.
//!
//! Walkers cross streets only at crossings (`walk::Crossing`). At a
//! signalised junction they wait at the kerb, in a small cluster, for the
//! walk light (`traffic::PedTraffic`); at a zebra or an unmarked crossing
//! they step out once nothing is too close to stop, and drivers give way.
//! Some people bend the rules: the rebellious (careless and
//! pleasure-seeking), the drunk and those late for work sometimes cross
//! against the light, or straight over mid-block, when they judge the gap
//! big enough. The cautious, the old and children always wait. On the
//! pavement everyone keeps to the right, keeps a little personal space,
//! steps aside for people coming the other way and falls in behind the
//! slower ones; in a crowd they stand closer.
//!
//! [emergency] Crowds are not queues: people walk at their own pace and
//! spread across the width they have (a pavement, a park path, a plaza),
//! pass slower walkers on the left where there is room and only fall in
//! behind when boxed in; in a crush they step off the line onto whatever
//! is beside it. On a crossing with the walk light on they do not wait for
//! a jam that is standing (or crawling) across it: they weave between the
//! stopped cars.
//!
//! The movement itself lives in `world/pedestrians.rs`.

use crate::citizens::{rebelliousness, CitizenId, DRUNK};
use crate::traffic::LaneId;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Caution at or above which someone never jaywalks.
pub const CAUTIOUS: f32 = 0.65;
/// The old and children never jaywalk either.
pub const OLD: u8 = 65;
pub const CHILD: u8 = 13;
/// Space people keep around themselves on a sidewalk, meters: they come
/// nearer only where there is no other room (`standing::Room::way_past`).
pub const PERSONAL_SPACE: f32 = 0.75;
/// The most people step aside to pass someone, metres.
pub const SIDESTEP_MAX: f32 = 1.2;
/// [emergency] Where people like to walk, right of the centre line, spread
/// wide (wider than the old 0.35-0.75 m keep-right band) so a crowd walks
/// abreast rather than in single file; scaled up on wide paths and plazas.
pub const KEEP_SPREAD: (f32, f32) = (-0.2, 1.05);
/// [r45-crowd] People who walk somewhere together go this far apart side by
/// side, meters.
pub const TOGETHER: f32 = 0.8;
/// Walking pace as a share of the standard, by person.
pub const PACE: (f32, f32) = (0.86, 1.14);

/// [sc-people] Walking pace by age as a share of a grown-up's (the
/// standard `WALK_MPS` 1.4 m/s is a grown-up's: Bohannon and Williams
/// Andrews, "Normal walking speed: a descriptive meta-analysis",
/// Physiotherapy 2011;97:182-189, both sexes 20-59 about 1.38 m/s; 60s
/// 1.29 (0.93), 70s 1.20 (0.87), 80-99 0.96 (0.69)).
/// - Under 2: at the carer's pace (1.0). Half of children walk alone only
///   by about 12 months and all by 18 (WHO Multicentre Growth Reference
///   Study, "WHO Motor Development Study: windows of achievement",
///   Acta Paediatrica 2006 Suppl 450:86-95: walking alone 8.2-17.6
///   months), and out in town under-2s are carried or pushed, so they
///   move as fast as whoever carries them, not on their own short steps.
/// - 2-5: 0.8 (1.12 m/s): preschoolers' own free pace is 0.9-1.3 m/s
///   (Dusing and Thorpe, Gait & Posture 2007;25:135-139, GAITRite, ages
///   1-10: 0.82-1.34 m/s by age group; Spanish preschool reference values,
///   Children 2022;9:1150: 1.20-1.28 m/s at 3-5) and the carer walking
///   with them keeps to it.
/// - 6-9: 0.9 (1.26 m/s); a grown-up's pace by about 10 (Lythgo, Wilson
///   and Galea, Gait & Posture 2009;30:502-506: about 1.1-1.2 m/s at 5-6,
///   a grown-up's by about 10).
/// Everyone walked at the grown-up's pace before, an 85-year-old as fast
/// as a commuter.
pub fn age_pace(age: u8) -> f32 {
    match age {
        0..=1 => 1.0,
        2..=5 => 0.8,
        6..=9 => 0.9,
        10..=59 => 1.0,
        60..=69 => 0.93,
        70..=79 => 0.87,
        _ => 0.69,
    }
}
/// Half-width either side of the line a walker may use away from any
/// street (lot paths, parks, plazas), and on a crossing.
pub const OPEN_ROOM: f32 = 2.6;
/// Room kept from the kerb and the building line on a pavement.
pub const KERB_MARGIN: f32 = 0.35;
/// [r27-crossings] The crossing rule's constants (gaps, patience, the
/// stuck walker's ticks) and `gap_needed` are in `crate::crossing_rule`,
/// shared by walkers and riders.
/// [r27-walkjam] A way round a crossing that will not open is taken when
/// it is at most this many times the rest of the walk, plus `DETOUR_EXTRA`
/// metres.
pub const DETOUR_FACTOR: f32 = 1.4;
pub const DETOUR_EXTRA: f32 = 120.0;

/// A conflict faster than this (m/s) can hurt; the chance grows with speed.
pub const HURT_SPEED: f32 = 4.0;

/// How likely this person is to bend the crossing rules on a given
/// crossing, `0..1`.
pub fn jaywalk_chance(age: u8, caution: f32, hedonism: f32, drunk: f32, late: bool) -> f32 {
    if caution >= CAUTIOUS || age >= OLD || age < CHILD {
        return 0.0;
    }
    let mut p = ((rebelliousness(caution, hedonism) - 0.55) / 0.35).clamp(0.0, 1.0) * 0.5;
    if drunk >= DRUNK {
        p += 0.3;
    }
    if late {
        p += 0.25;
    }
    p.min(0.9)
}

/// [bridge-riders] Someone more than this far (metres) above or below a
/// street is not in its road: on a footbridge, an elevated path or a
/// viaduct over it, or down in a tunnel under it.
pub const LEVEL_APART: f32 = 3.0;

/// A stable `0..1` from a few numbers, for decisions that must not draw
/// from (and so shift) the world's random stream.
pub use crate::hash::hash01;

/// One walker's state on the move. Saved with `Pedestrians::walkers`, so
/// every field defaults (`#[serde(default)]`): add new ones the same way.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Walker {
    /// The path this state belongs to: length and its ends' bits.
    pub key: (usize, u32, u32),
    /// Position on the path's centre line; the figure is drawn `side` to
    /// the right of it.
    pub base: Vec2,
    pub side: f32,
    /// Where they like to walk, right of the centre line.
    pub keep: f32,
    /// [r45-crowd] Side by side with others (`World::walk_together`): their
    /// place to the right of the group's middle, and half its width, meters.
    pub abreast: (f32, f32),
    /// On the crossing of the leg that ends at this path index.
    pub crossing: Option<(u32, usize)>,
    /// Waiting at the kerb for that crossing since this tick.
    pub waiting: Option<(u32, usize, u64)>,
    /// On a crossing jaywalking (mid-block).
    pub against: bool,
    /// Personality, from the seed: caution, hedonism.
    pub caution: f32,
    pub hedonism: f32,
    /// [emergency] Own walking pace (share of the standard).
    pub pace: f32,
    /// [emergency] Room either side of the path line on the current leg
    /// (m, - left, + right), and the leg it was found for.
    pub room: (f32, f32),
    pub room_leg: usize,
    /// [r45-crowd] That leg runs along the ground (`World::leg_at_grade`); and
    /// how far over it they are (`World::level_over_ground`).
    pub level: bool,
    pub over: f32,
    /// [r27-walkjam] The crossing (index + 1; 0 none) this walk has already
    /// tried to plan round after standing at it too long (`WALK_STUCK`), so
    /// it is tried once.
    pub tried: u32,
}

impl Default for Walker {
    /// A walker with no state yet: the path key and the room are worked
    /// out afresh (`usize::MAX`), at the standard pace.
    fn default() -> Self {
        Walker { key: (usize::MAX, 0, 0), base: Vec2::ZERO, side: 0.0, keep: 0.0, abreast: (0.0, 0.0), crossing: None, waiting: None, against: false, caution: 0.5, hedonism: 0.5, pace: 1.0, room: (-SIDESTEP_MAX, SIDESTEP_MAX), room_leg: usize::MAX, level: false, over: 0.0, tried: 0 }
    }
}

/// [r29-cycling] A `Rider::waiting` key with this bit set is a junction
/// core's stop (the node id in the rest), not a crossing.
pub const RIDER_CORE_STOP: u32 = 1 << 31;

/// [fourth fix pass] Labels of `Pedestrians::rider_wait_why`, in its order.
pub const RIDER_WAIT_WHY: [&str; 9] = ["red at a crosswalk", "red at a core edge", "room past the junction (crosswalk)", "room or a stop inside (core edge)", "giving way to walkers", "crossing as a walker", "two-stage turn box", "gap at an unlit arm", "letting a driver turn right"];

/// [r45-crowd] What a leg of a ride is like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RideLeg {
    /// Along the ground, with no other way over or under it
    /// (`World::leg_is_plain`).
    pub plain: bool,
    /// Along the ground, whatever else there is near (`World::leg_at_grade`).
    pub level: bool,
    /// Along the walkers' way (`World::leg_on_walk_graph`): one of them, and
    /// the bike walked where it goes up a footbridge or over a crosswalk
    /// (`World::wheels_over`).
    pub walked: bool,
    /// The street whose parked cars it runs beside
    /// (`World::beside_parked_cars`): there they ride one behind the other.
    pub parked: Option<crate::roads::SegmentId>,
}

/// [cyclists] A cyclist's state at the crossings (`world/riders.rs`).
/// Saved, so every field defaults.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rider {
    /// The crossing they are waiting at and since when. [r29-cycling] Or,
    /// with `RIDER_CORE_STOP` set, the node of the junction at whose core's
    /// edge they wait (no crosswalk there: `World::core_stop`).
    pub waiting: Option<(u32, u64)>,
    /// The last light they ran, counted once.
    pub ran: Option<u32>,
    pub caution: f32,
    pub hedonism: f32,
    /// [r1-roads] The walk graph (its version, plus one) the rest of the
    /// ride was last fitted to the footbridges on (`step_rider`): a bridge
    /// put up after the ride was planned is taken (0: not yet).
    pub bridges: u64,
    /// [r14-photofix] Ticks held up behind the bike ahead (`room_ahead`);
    /// past `GAP_PATIENCE` the rider goes round it for a few ticks.
    pub held: u16,
    /// [r18-bikes] Held in a queue behind a rider waiting at a stop (a
    /// red light, a zebra): its place in the queue (1: right behind the
    /// one waiting), 0 when not in one. Such a rider waits its turn
    /// longer before going round (`riders::QUEUE_PATIENCE`).
    pub queue: u16,
    /// [r18-motion] 1 once the rider has gone round one stopped ahead: it
    /// keeps to the other place abreast from then on (`riders::bike_slot`),
    /// not cutting back in front of those it passed.
    pub lane: u8,
    /// [r27-crossings] The tick the rider came to a stand, waiting or held
    /// in a queue and inching up it (0: riding). At a crossing it goes over
    /// as a walker would, its wait counts from here (`crossing_rule`'s
    /// stuck rule): a queue of riders at an unmarked crossing each waited
    /// afresh at its head, and the queue backed up round a roundabout.
    pub stood_since: u64,
    /// [final pass] The tick the rider came to stand at its stop line
    /// itself, at the head of its queue there (0: not at it). Don't block
    /// the box's safety nets count the wait from here (`World::line_wait`):
    /// counted from when the stop first came in sight, the time spent
    /// inching up a long queue to it set them off for riders who had only
    /// just reached the line (and for riders far back, who could not use the
    /// room they were let into).
    pub line_since: u64,
    /// [r45-crowd] Ticks lost in the queue they are in.
    #[serde(default)]
    pub lost: f32,
    /// [r29-cycling] Waiting at its own stop line for room past a junction
    /// (don't block the box): the junction's node and the street of the
    /// way out (`World::claim_room`). Riders waiting there go in before
    /// those who come up later, when room opens. Keyed by a node id, so not
    /// saved and cleared whenever the lane network or walk graph changes
    /// (`World::refresh_crossings`): after a road edit renumbers the nodes
    /// it would point at another junction.
    #[serde(skip)]
    pub box_wait: Option<(u32, u8)>,
    /// [r29 box fairness] Its place among those waiting there
    /// (`riders::box_rank`: rows back from its own stop line, then since
    /// when), as it stood when it last found no room. Not saved, as
    /// `box_wait`.
    #[serde(skip)]
    pub box_rank: u64,
    /// [fourth fix pass] Off the bike and walking it across a junction with
    /// the walkers (`World::dismount_across`) up to this point, where it gets
    /// back on (None: riding).
    pub afoot: Option<Vec2>,
    /// [r45-crowd] What the leg they are on is like (`World::ride_leg`), and
    /// how far over the ground they are (as `Walker::over`).
    pub leg: RideLeg,
    pub over: f32,
    /// The ends of that leg and the city it was looked up in (`Feet::city`),
    /// and where `over` was: while they are there, neither is looked up again.
    #[serde(skip)]
    pub leg_of: ([Vec2; 2], u64),
    #[serde(skip)]
    pub over_at: Vec2,
    /// [r45-crowd] On the walkers' way, over a footbridge or beside a road
    /// with no room in it, as one of them: how far to the right of the line of
    /// their way, meters (None: in the road, in a place abreast). And how far
    /// they were a tick ago (`World::wheels_beside`).
    pub on_foot: Option<f32>,
    pub was_beside: f32,
}

impl Default for Rider {
    fn default() -> Self {
        Rider { waiting: None, ran: None, caution: 0.5, hedonism: 0.5, bridges: 0, held: 0, queue: 0, lane: 0, stood_since: 0, line_since: 0, lost: 0.0, box_wait: None, box_rank: 0, afoot: None, leg: RideLeg::default(), over: 0.0, leg_of: ([Vec2::NAN; 2], 0), over_at: Vec2::NAN, on_foot: None, was_beside: 0.0 }
    }
}

/// What a crossing is to the lane network, worked out when roads change.
#[derive(Clone, Debug, Default)]
pub struct CrossingInfo {
    /// Signalised: the intersection and the approach it crosses.
    pub signal: Option<(u32, u32)>,
    /// Lanes over it, with where on each the crossing begins.
    pub lanes: Vec<(LaneId, f32)>,
}

/// [r27-crossings] Where a person was hit or nearly hit: on a crosswalk
/// (a zebra, a walk light, a push button: drivers must stop there), on an
/// unmarked crossing (a dead end, a roundabout's lanes: nobody gives way),
/// or jaywalking (no crossing at all: the walker's own risk).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PedCause {
    #[default]
    Crosswalk,
    Unmarked,
    Jaywalk,
}

impl PedCause {
    pub fn label(self) -> &'static str {
        match self {
            PedCause::Crosswalk => "on a crosswalk",
            PedCause::Unmarked => "on an unmarked crossing",
            PedCause::Jaywalk => "jaywalking",
        }
    }
}

/// A pedestrian hit or nearly hit, for the record.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PedIncident {
    pub tick: u64,
    pub pos: Vec2,
    pub citizen: CitizenId,
    pub speed: f32,
    pub hurt: bool,
    /// Crossing against the light or mid-block.
    pub jaywalking: bool,
    /// [r27-crossings] Where it happened (see `PedCause`).
    #[serde(default)]
    pub cause: PedCause,
}

/// [r27-crossings] A near miss or a person hit, kept a week by street for
/// the "Danger to people" map layer and `World::people_danger`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DangerMark {
    pub tick: u64,
    pub pos: Vec2,
    /// The street (road segment index) it happened on.
    pub segment: u32,
    pub hurt: bool,
    pub cause: PedCause,
    /// The driver broke the rules (did not stop for someone on a
    /// crosswalk); otherwise the person took the risk (jaywalking, an
    /// unmarked crossing in too short a gap).
    pub driver_fault: bool,
}

/// [r27-crossings] How long danger marks are kept, ticks (a week).
pub const DANGER_KEEP_TICKS: u64 = 7 * 24 * 60;

/// The city's pedestrians: the day's counts and the walkers' state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pedestrians {
    /// Crossings started against the light or mid-block today.
    pub jaywalkers_today: u32,
    pub near_misses_today: u32,
    pub collisions_today: u32,
    pub jaywalks_total: u64,
    pub near_misses_total: u64,
    pub collisions_total: u64,
    pub recent: Vec<PedIncident>,
    /// [r27-crossings] The last week's near misses and people hit, by
    /// street (`DangerMark`).
    #[serde(default)]
    pub danger: Vec<DangerMark>,
    /// [r27-crossings] Ever, by cause: near misses and people hit
    /// (`[crosswalk, unmarked, jaywalk]`, `PedCause as usize`).
    #[serde(default)]
    pub near_by_cause: [u64; 3],
    #[serde(default)]
    pub hit_by_cause: [u64; 3],
    /// Walkers standing at a kerb waiting to cross, last tick.
    #[serde(skip)]
    pub waiting_now: u32,
    /// [r45-crowd] Who takes up which spot of ground this tick, and the
    /// places of the spots people wait at (`world/standing.rs`): both found
    /// again from where everybody is and what the city is.
    #[serde(skip)]
    pub room: crate::standing::Room,
    #[serde(skip)]
    pub(crate) places: crate::world::standing::Places,
    /// [r45-crowd] Walkers who found a corner full and went over by another
    /// crossing, and walkers' ticks ended with no room but inside someone,
    /// ever since the game started or loaded.
    #[serde(skip)]
    pub full_corner_total: u64,
    #[serde(skip)]
    pub squeezed_total: u64,
    /// [r45-crowd] Riders' ticks ended short of where they would have ridden,
    /// for want of room there.
    #[serde(skip)]
    pub bikes_kept_back_total: u64,
    /// Walkers' state on the pavement (side, crossing, waiting), saved so
    /// a game loaded mid-walk carries on exactly (REVIEW2 L7); keyed in
    /// order so the save is the same every time.
    pub walkers: BTreeMap<CitizenId, Walker>,
    /// Per `WalkGraph::crossings` entry.
    #[serde(skip)]
    pub crossings: Vec<CrossingInfo>,
    /// (walk graph version, lane network version) `crossings` was built for.
    #[serde(skip)]
    pub key: (u64, u64),
    /// Who was on which crossing last tick, by crossing.
    #[serde(skip)]
    pub occupants: Vec<(u32, CitizenId)>,
    /// [cyclists] Red lights (and walk lights) cyclists rode against.
    pub red_lights_run_today: u32,
    pub red_lights_run_total: u64,
    /// [r29-cycling] Cyclists who turned right (or went straight at the top
    /// of a T) at a red where it is allowed, giving way: lawful, not
    /// counted with the red lights run.
    pub bike_red_give_ways_today: u32,
    pub bike_red_give_ways_total: u64,
    /// [cyclists] Riders stopped at a light or for a walker this tick.
    #[serde(skip)]
    pub riders_waiting_now: u32,
    /// [r18-motion] This tick, each rider held back by the following gap
    /// and the rider it kept behind (for the motion probe and the card).
    #[serde(skip)]
    pub held_by: BTreeMap<CitizenId, CitizenId>,
    pub riders: BTreeMap<CitizenId, Rider>,
    /// [r44-tick] Everyone who set off since the last citizen's turn, for
    /// `World::see_sent_off`.
    #[serde(skip)]
    pub(crate) sent_off: Vec<CitizenId>,
    /// Grid over the walk graph's crossings (their two ends), rebuilt with
    /// `crossings`, for a cyclist to find the ones ahead.
    #[serde(skip)]
    pub cross_grid: crate::geom::Grid,
    /// [r29-cycling] Junction cores (three or more streets meet, not on a
    /// roundabout): the node, its middle, the core's radius (the widest
    /// street's half width) and whether it has no open junction crosswalk.
    /// No rider stops inside one it has not entered (`World::short_of_cores`);
    /// a signalled one with no crosswalk has a stop at its edge
    /// (`World::core_stop`). Rebuilt with `crossings`.
    #[serde(skip)]
    pub cores: Vec<(crate::roads::NodeId, Vec2, f32, bool)>,
    /// `cores` by `CORE_CELL` grid cell of the middle.
    #[serde(skip)]
    pub core_grid: crate::hash::FastMap<(i32, i32), Vec<u32>>,
    /// [r45-crowd] Each junction's box, by node (`World::junction_box`): its
    /// middle, how far out, and whether it is a core, with no crosswalk.
    /// Rebuilt with `cores`; and `boxes` by where they are.
    #[serde(skip)]
    pub boxes: Vec<(crate::roads::NodeId, Vec2, f32, bool)>,
    #[serde(skip)]
    pub box_grid: crate::geom::Grid,
    /// [r29-cycling] The safety nets of don't-block-the-box, ever: riders
    /// let in with no room after `BOX_RING_TICKS` because the far side had
    /// stood as long (a ring of queues), and after `BOX_STARVE_TICKS`
    /// whatever the far side did. A working rule never needs them.
    pub box_ring_total: u64,
    pub box_starve_total: u64,
    /// [fourth fix pass] Riders who got off at a junction they were held at
    /// for two cycles and walked their bikes across with the walkers, ever.
    #[serde(default)]
    pub dismounts_total: u64,
    /// [final pass] Of those, the riders held for room past the junction
    /// (the rest were held by its red).
    #[serde(default)]
    pub dismounts_room_total: u64,
    /// [fourth fix pass] The same by junction node (ring breaker, last
    /// resort), to find what they end. Keyed by node: not saved, cleared
    /// with `cores`.
    #[serde(skip)]
    pub box_nets_by_node: BTreeMap<u32, (u32, u32)>,
    /// [fourth fix pass] Rider-ticks waiting at a stop, by why
    /// (`RIDER_WAIT_WHY`), ever since the game started or loaded. Not saved.
    #[serde(skip)]
    pub rider_wait_why: [u64; RIDER_WAIT_WHY.len()],
    /// [third fix pass] What a stop at each junction costs a rider, for the
    /// ride's route (`World::bike_route`): by node, the smoothed wait (ticks)
    /// of the riders who stopped there and the tick it was last updated
    /// (it fades from then: `World::junction_delay_m`). A chronic jam is
    /// ridden round, as riders who know their city do. Keyed by node, so
    /// [fourth fix pass] Saved, so a loaded game routes its riders as the
    /// running one did (keep the sim deterministic); cleared with `cores`
    /// only when the roads changed since it was gathered
    /// (`junction_wait_roads`, the roads' version then), so node ids still
    /// name the same junctions.
    #[serde(default)]
    pub junction_wait: BTreeMap<u32, (f32, u64)>,
    #[serde(default)]
    pub junction_wait_roads: u64,
    /// [tools] Push-button crossings' lights, by crossing (reset when the
    /// walk graph is rebuilt).
    #[serde(skip)]
    pub buttons: BTreeMap<u32, ButtonLight>,
    /// Walk graph version `buttons` belongs to.
    #[serde(skip)]
    pub buttons_key: u64,
    /// [tools] Button presses ever, and red lights they gave traffic.
    pub button_presses_total: u64,
    pub button_reds_total: u64,
    /// [walk-crossings] How each crossing has been used since the walk
    /// graph was built (or the survey reset): by walk-graph crossing index,
    /// a footbridge counted under the crossing it spans. Not saved; the
    /// `walk_crossings` survey and the tests read it.
    #[serde(skip)]
    pub uses: BTreeMap<u32, CrossingUse>,
    /// Walk graph version `uses` belongs to.
    #[serde(skip)]
    pub uses_key: u64,
    /// [walk-crossings] Walkers who found the crossing ahead of them gone
    /// (a footbridge or the player took it away) and planned again, ever.
    pub replans_total: u64,
    /// [walk-crossings] Jaywalkers who gave up waiting for a gap in the
    /// traffic and went round by a crossing instead, ever.
    pub jay_give_ups_total: u64,
    /// [r27-walkjam] Walkers who stood at a crossing that would not open
    /// (`WALK_STUCK`) and planned round it, ever; and those who found no
    /// way round worth taking (at an unmarked crossing they then step out
    /// in a lawful gap; elsewhere they wait on).
    #[serde(default)]
    pub stuck_replans_total: u64,
    #[serde(default)]
    pub stuck_steps_total: u64,
    /// [r26-movebugs] (PT31-22) Walkers and riders sent on by an open way
    /// because theirs closed to them (a tunnel set to Cars only), ever.
    #[serde(default)]
    pub closed_way_reroutes_total: u64,
    /// [r26-movebugs] (PT31-22) Who the walk-graph rebuilds sent on by an
    /// open way, from where to where (the latest `CLOSED_WAY_MOVES_KEPT`;
    /// for the probe and the report).
    #[serde(skip)]
    pub closed_way_moves: Vec<ClosedWayMove>,
}

/// [r26-movebugs] (PT31-22) One walker or rider sent off a way closed to
/// them: where they were, where they go on from, and why.
#[derive(Clone, Debug)]
pub struct ClosedWayMove {
    pub id: CitizenId,
    pub bike: bool,
    pub from: Vec2,
    pub to: Vec2,
    /// Their leg then (from, to), or the closed leg ahead.
    pub leg: (Vec2, Vec2),
    /// The closed way they were on (None: a closed leg further on).
    pub way: Option<crate::roads::SegmentId>,
    /// They stopped to decide again (no open way on, or too far from one).
    pub stopped: bool,
    /// A leg ahead was off the new walk graph (else on a closed way).
    pub edge_gone: bool,
    /// The walk graph's version that sent them on.
    pub version: u64,
}

/// How many `ClosedWayMove`s are kept.
pub const CLOSED_WAY_MOVES_KEPT: usize = 8192;

/// [walk-crossings] One crossing's use since the survey began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrossingUse {
    /// Walkers who stepped out over it at grade.
    pub at_grade: u32,
    /// Of those, against the light or mid-block (jaywalking).
    pub against: u32,
    /// Walkers over its footbridge's deck.
    pub bridge: u32,
    /// Cyclists over its footbridge (wheeling the bike).
    pub bridge_bikes: u32,
    /// Walkers who planned again on finding it shut.
    pub replans: u32,
}

/// [tools] Seconds from a press to the red for traffic (an amber), the
/// red's length, and the least green traffic then gets before the next red.
pub const BUTTON_DELAY: f32 = 3.0;
pub const BUTTON_RED: f32 = 12.0;
pub const BUTTON_MIN_GREEN: f32 = 20.0;

/// [tools] A push-button crossing's light for traffic.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ButtonLight {
    /// Green for traffic, nobody waiting.
    #[default]
    Idle,
    /// Pressed: red for traffic in so many seconds.
    Pressed(f32),
    /// Red for traffic (walk for walkers) for so many seconds more.
    Red(f32),
    /// Green for traffic for at least so many seconds more; `true` if
    /// someone pressed meanwhile.
    Green(f32, bool),
}

impl ButtonLight {
    /// Someone presses the button.
    pub fn press(self) -> Self {
        match self {
            ButtonLight::Idle => ButtonLight::Pressed(BUTTON_DELAY),
            ButtonLight::Green(t, _) => ButtonLight::Green(t, true),
            other => other,
        }
    }

    /// Advance by `dt` seconds; true when the red starts now.
    pub fn step(&mut self, dt: f32) -> bool {
        match *self {
            ButtonLight::Idle => false,
            ButtonLight::Pressed(t) if t - dt <= 0.0 => {
                *self = ButtonLight::Red(BUTTON_RED);
                true
            }
            ButtonLight::Pressed(t) => {
                *self = ButtonLight::Pressed(t - dt);
                false
            }
            ButtonLight::Red(t) if t - dt <= 0.0 => {
                *self = ButtonLight::Green(BUTTON_MIN_GREEN, false);
                false
            }
            ButtonLight::Red(t) => {
                *self = ButtonLight::Red(t - dt);
                false
            }
            ButtonLight::Green(t, pending) if t - dt <= 0.0 => {
                *self = if pending { ButtonLight::Pressed(BUTTON_DELAY) } else { ButtonLight::Idle };
                false
            }
            ButtonLight::Green(t, pending) => {
                *self = ButtonLight::Green(t - dt, pending);
                false
            }
        }
    }

    /// Red for traffic: walkers may cross.
    pub fn walk(self) -> bool {
        matches!(self, ButtonLight::Red(t) if t > 2.0)
    }

    pub fn red(self) -> bool {
        matches!(self, ButtonLight::Red(_))
    }

    pub fn label(self) -> &'static str {
        match self {
            ButtonLight::Idle => "green (nobody waiting)",
            ButtonLight::Pressed(_) => "pressed: amber",
            ButtonLight::Red(_) => "red: walk",
            ButtonLight::Green(..) => "green",
        }
    }
}

/// Incidents kept for the API.
pub const KEEP_INCIDENTS: usize = 40;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cautious_old_and_young_never_jaywalk_and_rebels_might() {
        assert_eq!(jaywalk_chance(30, 0.8, 1.0, 1.0, true), 0.0);
        assert_eq!(jaywalk_chance(70, 0.1, 1.0, 0.0, false), 0.0);
        assert_eq!(jaywalk_chance(9, 0.0, 1.0, 0.0, true), 0.0);
        let rebel = jaywalk_chance(22, 0.05, 0.95, 0.0, false);
        assert!(rebel > 0.3, "{rebel}");
        assert!(jaywalk_chance(22, 0.05, 0.95, 0.6, true) > rebel);
        assert_eq!(jaywalk_chance(40, 0.5, 0.3, 0.0, false), 0.0, "an ordinary sober person on time waits");
    }

    /// Walkers and riders saved before a field existed still load, at the
    /// defaults (the standard pace, room worked out afresh).
    #[test]
    fn walkers_and_riders_from_older_saves_load() {
        let w: Walker = ron::from_str("(key: (3, 1, 2), base: (1.0, 2.0), side: 0.5, caution: 0.2)").expect("walker loads");
        assert_eq!((w.key, w.caution, w.pace, w.room_leg), ((3, 1, 2), 0.2, 1.0, usize::MAX));
        let r: Rider = ron::from_str("(ran: Some(4))").expect("rider loads");
        assert_eq!((r.ran, r.waiting), (Some(4), None));
    }
}
