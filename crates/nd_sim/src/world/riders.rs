//! [cyclists] Bikes and the rules of the road. A cyclist rides the road
//! shoulder (`route_path`), so along a street it is a vehicle: at a
//! signalised junction it stops at its own approach's stop line (before the
//! crosswalk) while that approach has red, never inside the junction, and
//! once in a junction it clears it ([r27-crossings], Harvey's flags 17 and
//! 19); it gives way to walkers on a crossing in its line; waiting riders
//! queue a bike's length apart. Where a bike leaves a footpath straight
//! across a street it crosses like a walker, by the one foot-crossing rule
//! (`crossing_rule::crossing_decision`): the walk light, a push button, a
//! gap at a zebra, and drivers stop for it while it is in their lane.
//!
//! Running a red is a rare offence (`RED_RUN_SHARE` of the temperament
//! walkers have, `pedestrians::jaywalk_chance`), and never into moving
//! traffic; the cautious, the old and children never do. Decisions draw
//! from `hash01`, never the world's random stream.
//!
//! The crossings a rider meets are found geometrically from the walk
//! graph's crossings (`Pedestrians::cross_grid`), so the bike's path needs
//! no extra state and a reload changes nothing but who is mid-wait.

use super::pedestrians::Feet;
use super::*;
use crate::citizens::driver_traits;
use crate::crossing_rule::{gap_needed, Crosser, Decision};
use crate::pedestrians::{hash01, jaywalk_chance, RideLeg, Rider, RIDER_CORE_STOP};
use crate::walk::{CrossingKind, CROSSWALK_HALF};

/// How far beyond this tick's ride a cyclist looks for a crossing, metres.
const LOOK_AHEAD: f32 = 6.0;
/// A cyclist waiting at a red or for a walker stops this far short of the
/// zebra's near edge.
const STOP_SHORT: f32 = 1.0;
/// Riding along a street when the bike's heading is within about 45
/// degrees of it; across it when more than 60 degrees off.
const ALONG: f32 = 0.7;
const ACROSS: f32 = 0.5;
/// [r1-roads] Most metres more than the street's width a ride round a ring
/// of footbridge decks may take (`bike_over_footbridges`).
const RING_DETOUR: f32 = 90.0;
/// [r45-crowd] A ride along the street comes by the foot of a footbridge's
/// stairs this near, and this far before or past the crossing, meters.
const BESIDE_FOOT: f32 = 4.5;
const BESIDE_REACH: f32 = 45.0;
/// [r4-hunger] Ticks a rider riding along a street gives way to walkers on
/// a zebra that never empties before wheeling through among them (a road
/// rule: a rider crossing a street as a walker keeps `crossing_rule`'s).
const RIDER_YIELD_PATIENCE_TICKS: u64 = 5;
/// [r27-walkjam] Riding along a street over a zebra, a rider gives way to
/// walkers out on it within this many metres of its own line (the lane it
/// rides in), not to the whole crossing: a zebra over Signal Circus, eight
/// lanes wide, had someone on it (or waiting at its kerb) every tick, and
/// 99 riders stood behind it on Harvey's DC2.
const YIELD_REACH: f32 = 2.5;
/// [r27-walkjam] Two crossings over one street this close (a crosswalk a
/// footbridge closed and the one laid beside it) are one place to a rider
/// crossing the street: only the open one counts.
const TWIN_REACH: f32 = 4.0;
/// A bold rider rolls the dice on a red once per this many ticks.
const RED_ROLL_TICKS: u64 = 5;
/// [r27-crossings] Cyclists obey the signals (Harvey, flag 17: "bikes need
/// to follow the traffic rules also"; 2,193 red lights run in a day on his
/// DC2): running one is a rare offence, this share of a rider's boldness
/// (`jaywalk_chance`) per roll...
const RED_RUN_SHARE: f32 = 0.02;
/// ...and never into moving traffic: only with no moving vehicle coming
/// over the junction for this many seconds.
const RED_RUN_CLEAR_S: f32 = 20.0;
/// Salt of a rider's red-light dice, apart from a walker's.
const RED_SALT: u64 = 0xb1cc;
/// [r29-cycling] Where a right turn on red is not allowed (Montreal), a
/// bold rider turning right does it anyway at this share of its boldness
/// per roll: far likelier than running a red going straight (German riders
/// filmed from their own bikes ran 44% of reds turning right, 15% going
/// straight; research note section 1).
const RIGHT_ON_RED_SHARE: f32 = 0.5;
/// [r29-cycling] Seconds of clear road a rider going on at a red (a give-way:
/// right, or straight at the top of a T) wants on the street it rides into:
/// about the gap a cyclist takes to cross a street (FHWA, 3.2 s).
const RED_GIVE_WAY_GAP_S: f32 = 3.0;
/// [r29-cycling] A rider going on at a red gives way to anyone out on the
/// crosswalks it rides over, and to walkers stepping onto the one it rides
/// in over within this many metres of where it meets it.
const RED_GIVE_WAY_WALKER_M: f32 = 5.0;
/// [r14-photofix] A rider keeps this far behind the bike ahead, saddle to
/// saddle, meters. [r45-crowd] It was 2.5 and the piles at every busy line hid
/// how few that lets through; with nobody inside anybody a lane has to carry
/// them: a bike's own length, as bikes ride in a packed street.
pub(super) const FOLLOW_GAP: f32 = 1.8;
/// [r14-photofix] Ticks a rider waits behind the bike ahead before going
/// round it, and ticks it then rides on ignoring the gap. [r18-bikes] Not
/// counted in a queue at a stop (`Rider::queue`), so shorter: 25 ticks (a
/// long red) held every rider behind one stopped anywhere for 100 s.
pub(super) const GAP_PATIENCE: u16 = 6;
/// [r18-bikes] A queue longer than this (a ring of riders each queued
/// behind the next, which would count up for good) is no queue: its riders
/// go round as when held for no reason.
const MAX_QUEUE: u16 = 120;
/// [r18-bikes] Ticks a rider waits its turn in a queue at a stop before
/// going round after all (a light that serves it, at last, is shorter;
/// the queue's head may wait at a zebra or a light that never clears).
const QUEUE_PATIENCE: u16 = 30;
/// [r18-bikes] A rider waiting at a stop this long (a red no green
/// follows, a zebra that never empties) heads no queue: those behind go
/// round it, ticks (about three minutes).
pub(super) const QUEUE_HEAD_TICKS: u64 = 45;
const PASS_TICKS: u16 = 3;
/// [r29-cycling] Held behind a stopped rider inside a junction, a rider goes
/// round it after this many ticks: riders squeeze past to clear the box
/// (2 left DC2 at 67k rider-minutes standing inside junctions over two
/// days, 1 at 54k; main before r27 86k).
const BOX_GAP_PATIENCE: u16 = 1;
/// [r14-photofix] Riders within this of each other across the line are on
/// the same line, metres.
const FOLLOW_LANE: f32 = 0.9;
/// [r14-photofix] Closer than this ahead, a rider with a higher id is not
/// waited for (`room_ahead`), metres.
const NEAR: f32 = 1.5;
/// [r18-bikes] A rider this far above (or below) the street is on a walk
/// way's stairs, deck or tunnel, wheeling the bike among the walkers.
const ON_WALKWAY: f32 = 0.3;
/// [r18-bikes] How far from a slip road's junction with the streets its
/// mouth reaches (`slip_mouth`), metres.
const SLIP_MOUTH: f32 = 25.0;
/// [r27-crossings] Don't block the box (flag 19: "bikers are just paused in
/// the middle of the road"): a rider enters a junction only with room to
/// stand clear of it on the far side, past the crosswalk there and a bike's
/// length (`room_past_junction`). How far along its ride it looks for the
/// far side, metres.
const BOX_LOOK_M: f32 = 70.0;
/// [r27-crossings] A rider moving up a queue at most this far in a tick
/// is still standing in it (`Rider::stood_since`), metres.
const STAND_INCH_M: f32 = 3.0;
/// How far past a junction's box a rider about to enter it looks for
/// riders standing (a queue reaching back), metres.
const LANDING_LOOK_M: f32 = 40.0;
/// [r29-cycling] A rider waits at its own stop line for room past the
/// junction as long as it takes (a queue at the next red empties on its
/// green). Only a ring of queues each waiting for the next (gridlock) is
/// broken: a rider that has waited this long, behind a far side whose
/// nearest standing rider has stood as long, goes in. Ticks (longer than
/// any light keeps a queue standing, `QUEUE_HEAD_TICKS`).
const BOX_RING_TICKS: u64 = QUEUE_HEAD_TICKS;
/// [r29-cycling] The last resort: a rider that has waited this long at its
/// line for room goes in whatever the far side does, rather than miss its
/// shift or its meal (the demo district's evening queues held some riders two
/// to four hours and its people went hungry), ticks.
const BOX_STARVE_TICKS: u64 = 2 * BOX_RING_TICKS;
/// [r29-cycling] A rider moving off from a stand at the head of a queue
/// (the first at a green) loses this many seconds of the tick's ride
/// getting going (a game value: no measured figure was found)...
const START_UP_S: f32 = 0.5;
/// ...and one behind a rider that has just moved off this many more than
/// that one: a line leaves one about every 0.5 s. [r45-crowd] (That is twice
/// the dense end of what was counted, Delft and London, 1.2 riders a second
/// per meter of width: a minute of the day is 4 s on the road, and 15 times
/// a real street's riders come to each light.)
const FOLLOW_START_S: f32 = 0.1;
/// [r27-crossings] The advance stop box (bike box) at a signalled
/// junction's stop line: riders waiting there spread across the car lanes in
/// front of the cars, in columns this far apart (two places abreast each, so
/// riders stand 0.8 m apart side by side), metres...
const BIKE_BOX_COLUMN_M: f32 = 2.0 * crate::rider_pose::ABREAST;
/// ...[r29-cycling] two columns to each car lane of the approach (3.2 m of
/// a 3.5 m lane: the box is the approach's full width, as Paris paints it),
/// so a narrow street has none...
const BIKE_BOX_COLUMNS_PER_LANE: u8 = 2;
/// ...at most this many...
const BIKE_BOX_COLUMNS: u8 = 6;
/// ...and this many rows deep, this far apart (a bike's length, 1.8 m, and
/// a little: standing still riders close up tighter than the following gap
/// they keep riding), metres...
const BIKE_BOX_ROWS: u8 = 2;
const BIKE_BOX_ROW_M: f32 = 2.0;
/// ...[r29-cycling] with the cars' stop line this far back from the
/// crosswalk, metres: the top of the 3-5 m real boxes are painted at (Paris
/// paints 4 m; research note section 3), the least that holds the two rows
/// (the front row `STOP_SHORT` from the crosswalk, the back row's rear
/// wheel at about 4.9 m).
pub(super) const BIKE_BOX_DEPTH_M: f32 = 5.0;

/// [r29-cycling] The bike box at the stop line before crosswalk `c` for the
/// traffic coming in on its street (`None`: none, on a footpath, a slip
/// road's mouth or a one-way street out of the junction): its columns
/// across the approach (`BIKE_BOX_COLUMNS_PER_LANE` to each car lane in, at
/// most `BIKE_BOX_COLUMNS`) and how far back from the crosswalk the cars
/// stop (`BIKE_BOX_DEPTH_M`). The one place this is decided, for the riders'
/// places (`World::queue_spot`) and the cars' stop line
/// (`World::refresh_crossings`); only at a crosswalk with lights.
pub(super) fn bike_box(roads: &crate::roads::RoadNetwork, c: &crate::walk::Crossing) -> Option<(u8, f32)> {
    let n = c.node?;
    let s = roads.try_segment(c.segment)?;
    if c.ramp || s.kind != crate::roads::RoadKind::Street {
        return None;
    }
    let lanes_in = if s.b == n { s.lanes_fwd } else { s.lanes_bwd };
    let cols = lanes_in.saturating_mul(BIKE_BOX_COLUMNS_PER_LANE).min(BIKE_BOX_COLUMNS);
    (cols > 0).then_some((cols, BIKE_BOX_DEPTH_M))
}
/// [r29-cycling] Grid cell of the junction cores (`Pedestrians::core_grid`),
/// and the widest core looked for round a box, metres (the half width of a
/// ten-lane avenue and more).
const CORE_CELL: f32 = 32.0;
const CORE_REACH: f32 = 24.0;
/// [r29-cycling] A rider's place among those waiting for room past a
/// junction (`World::claim_room`, lower first): those nearest their own
/// stop line (`line_m`, in rows) before those further back in their queue,
/// then the longest waiting (`since`). The heads of all approaches rank
/// level, however far each one's line is from the junction's middle.
/// [final pass] By where it stands, as a queue goes in: ranked by its place
/// in its queue (`Rider::queue`, 0 once the head had waited past
/// `QUEUE_HEAD_TICKS`) and then by how long each had waited, the riders at
/// the back of DC2's (-114,-644) (who began waiting earlier, further back)
/// took the places that opened and could not use them, while the riders at
/// the line waited up to 95 minutes and the safety nets fired 58/466 times
/// in two days.
/// [r29 box fairness] By where it stands in its own queue, not by how far
/// that is from the middle: `line_m` is the metres back from its own stop
/// line, counted in rows (`BIKE_BOX_ROW_M`, half a row's slack), so the
/// heads of every approach's queue rank level and go by wait. Ranked by
/// distance to the middle, riders from an approach whose line sits further
/// out (a wider street, an advanced stop line) lost every place to a nearer
/// approach sharing the way out, whatever their wait, until the safety nets
/// fired.
pub(super) fn box_rank(line_m: f32, since: u64) -> u64 {
    let rows = ((line_m.max(0.0) + 0.5) / BIKE_BOX_ROW_M) as u64;
    (rows.min((1 << 23) - 1) << 40) | since.min((1 << 40) - 1)
}

/// [r29-cycling] A rider's stop at the edge of junction `n`'s core (no
/// crosswalk to stop at): its `Rider::waiting` key.
fn core_stop_key(n: NodeId) -> u32 {
    RIDER_CORE_STOP | n.0
}
/// [third fix pass] Route choice round chronic jams (`World::bike_route`):
/// a rider counts a junction's smoothed wait (`Pedestrians::junction_wait`)
/// beyond this many ticks (about a light cycle: any light may stop you) as
/// so much more riding, at its own pace...
const JAM_FREE_TICKS: f32 = 10.0;
/// ...each stop that ends there weighing this much in the smoothed wait...
const JAM_SMOOTH: f32 = 0.2;
/// ...which fades by half over this many ticks with nobody stopping there
/// (two game hours: an evening jam is forgotten by the next morning).
const JAM_HALF_LIFE_TICKS: f32 = 120.0;

/// [r27-crossings] A two-stage left turn (turning across the traffic) at a
/// signalled junction where either street has at least this many lanes
/// (both ways together): over on the way in's green to the turn box, then
/// on with the way out's traffic on its green, as in Berlin and Montreal.
const TWO_STAGE_LANES: u8 = 6;
/// The turn box stands this far to the kerb side of the way in's bike line
/// (on the way out's), clear of the riders going straight on, metres.
pub(in crate::world) const TURN_BOX_SHIFT_M: f32 = 1.2;
/// [r29-cycling] Riders a turn box holds in each place abreast (where they
/// fit inside the junction): NACTO's two-stage turn queue boxes hold a group,
/// not one rider.
const TURN_BOX_ROWS: u8 = 3;
/// Ticks a rider waits in a turn box at most before going on anyway.
const TURN_BOX_PATIENCE_TICKS: u64 = 10;
/// A turn box lies in the junction's corner, up to this much further out
/// than its nearest crosswalk's inner edge, metres.
const TURN_BOX_REACH_M: f32 = 4.0;
/// [fourth fix pass] A rider held at a signalled junction's crosswalk stop
/// line for this many cycles of its lights (`Intersection::cycle_s`; at
/// least `DISMOUNT_MIN_TICKS`) gets off and walks the bike across with the
/// walkers, on the walk light, and gets back on past the junction
/// (`World::dismount_across`; research note 8.1.8: Quebec lets riders use
/// the walk signal). Before the safety nets of don't-block-the-box
/// (`BOX_RING_TICKS`), which it leaves for real gridlock.
const DISMOUNT_CYCLES: f32 = 2.0;
const DISMOUNT_MIN_TICKS: u64 = 12;
/// At a junction crosswalk with no lights (a wait for room past the
/// junction, or for walkers): two cycles of a plain two-phase light.
const DISMOUNT_UNLIT_TICKS: u64 = 17;
/// [r45-crowd] Held for room past a junction (lights or not), or in front of
/// the door they came out of, a rider looks for a way to walk the bike on past
/// the queue there after this many ticks, as far as this many meters along the
/// ride.
const ROOM_PATIENCE_TICKS: u64 = 6;
const WALK_PAST_M: f32 = 150.0;
/// Metres past a junction's box the walk across ends at the most (the ride's
/// first point that far out), and how much longer than straight it may be.
const DISMOUNT_OUT_M: f32 = 6.0;
const DISMOUNT_DETOUR: f32 = 2.5;

/// [r18-motion] Which of the two places abreast a rider keeps to on its
/// line (0 or 1, by its id; the other one once it has gone round one
/// stopped ahead, `Rider::lane`): riders keep
/// the following gap only behind one in their own place. In single file a
/// line carried at most one rider every `FOLLOW_GAP` (seven a tick), and at
/// Harvey's junction (-445,381) fifteen a tick came through at midnight
/// from three paths merging into one: the line jammed for good and the
/// riders at its back ran out of patience and rode through it, in pulses.
/// Two abreast, as cyclists ride, it carries twice as many and a rider
/// going round one stopped does so beside it (drawn there,
/// `rider_pose::lane_offset`).
pub(crate) fn bike_slot(id: CitizenId, lane: u8) -> u8 {
    let k = slotmap::Key::data(&id).as_ffi();
    (crate::hash::finish(k ^ 0x51A7_AB1E) & 1) as u8 ^ (lane & 1)
}

/// [r45-crowd] The place abreast of rider `id`: `bike_slot`, but beside parked
/// cars there is room for one, at the curb's side.
fn slot_of(id: CitizenId, r: &Rider) -> u8 {
    if r.leg.parked.is_some() { 1 } else { bike_slot(id, r.lane) }
}

/// [r45-crowd] Who waits to get on stands this near to where they would, meters.
const BY_THE_ROAD: f32 = 6.0;
/// [r45-crowd] Whoever has waited this long beside the road for room to get in
/// squeezes in among those riding there, minutes.
const SQUEEZE_IN_AFTER: u64 = 4;
/// [r45-crowd] Cars that have held a rider up this long they ride past, room
/// or no room, minutes (`World::past_the_cars`).
const CAR_PATIENCE: u64 = 6;

/// [r45-crowd] Rider `id`'s place abreast (`slot_of`), and how far to the right
/// of the line of their way they are in it, or where they walk who wheel the
/// bike, meters.
pub(super) fn place_of(id: CitizenId, r: Option<&Rider>) -> (u8, f32) {
    let slot = r.map_or_else(|| bike_slot(id, 0), |r| slot_of(id, r));
    (slot, r.and_then(|r| r.on_foot).unwrap_or_else(|| crate::rider_pose::side_of(slot)))
}

impl Rider {
    /// [r45-crowd] They ride (or end the tick) on the leg to `path[idx]` in
    /// `city` (`Feet::city`): from the point before it, the first of the way
    /// from where they are, `pos`.
    fn on_leg(&mut self, w: &mut World, path: &[Vec2], idx: usize, pos: Vec2, city: u64) -> RideLeg {
        let (a, b) = (if idx > 0 { path[idx - 1] } else { pos }, path[idx]);
        if self.leg_of != ([a, b], city) {
            (self.leg, self.leg_of, self.over_at) = (w.ride_leg(a, b, idx == 0), ([a, b], city), Vec2::NAN);
        }
        self.leg
    }

    /// At `pos` on the leg to `path[idx]`, theirs (`on_leg`).
    fn stands_at(&mut self, w: &World, path: &[Vec2], idx: usize, pos: Vec2) {
        if self.over_at != pos {
            self.over = if self.leg.level { 0.0 } else { w.level_over_ground(TravelMode::Bike, path, idx, pos) };
            self.over_at = pos;
        }
    }
}

impl World {
    /// [r45-crowd] What the legs of rides are looked up in (`Feet::city`).
    pub(super) fn city_ridden(&self) -> u64 {
        crate::hash::mix(crate::hash::mix(self.walk.version, self.roads.version), self.plan_version)
    }

    /// [r18-motion] The place abreast a rider rides in now (`slot_of`).
    pub fn rider_slot(&self, id: CitizenId) -> u8 {
        place_of(id, self.peds.riders.get(&id)).0
    }

    /// [r45-crowd] How far to the right of the line of their way rider `id`
    /// is, meters (`place_of`).
    pub fn rider_side(&self, id: CitizenId) -> f32 {
        place_of(id, self.peds.riders.get(&id)).1
    }

    /// [r45-crowd] The same of one who wheels the bike (`wheeling_bike`), a
    /// tick ago and now. None: they ride.
    pub fn wheels_beside(&self, id: CitizenId) -> Option<(f32, f32)> {
        let r = self.peds.riders.get(&id);
        let side = place_of(id, r).1;
        self.wheeling_bike(id).then(|| (r.map_or(side, |r| r.was_beside), side))
    }
}

/// [r45-crowd] No nearer than this to anybody a rider ends a tick (either
/// wheel or the saddle, `standing::BIKE_REACH`): 1.8 m of line for each bike.
const BIKE_SPACE: f32 = 0.55;
/// [r45-crowd] How finely a free place back along the ride is looked for, and
/// what going over to the other place abreast is worth in meters of it.
const BACK_STEP: f32 = 0.45;
/// [r45-crowd] A place less than this further on is as good as none, meters.
const ON: f32 = 1.0;
/// [r45-crowd] Places this near each other along a ride are at one level (a
/// raised path's ramp may climb a meter in a meter).
const ONE_LEVEL: f32 = 0.5;
const CHANGE_WORTH: f32 = 1.35;
/// [r45-crowd] A rider who rolls along gives way to those in their place by
/// this much at the most, two bikes' lengths; and crowded in where they stand
/// they back off to a free place this far, meters.
const GIVE_WAY: f32 = 2.0 * FOLLOW_GAP;
const BACK_OFF: f32 = 5.0 * FOLLOW_GAP;
/// [r45-crowd] Where every place is taken, a rider in among the others is this
/// far from the nearest of them at least, meters (else they are on somebody's
/// place, and stay further back)...
const CLOSE: f32 = 0.4;
/// ...and goes to another place only for this much more.
const MORE_ROOM: f32 = 0.2;
/// [r45-crowd] Whoever stands that far from the others looks for a better place
/// once in so many minutes.
const LOOK_AROUND: u64 = 4;
/// [r45-crowd] A rider slower than this stands, meters a tick.
const STANDS: f32 = 0.5;

/// [r45-crowd] Where a rider ends the tick (`World::room_to_ride`): how far
/// short of the end of the way ridden, where, and in which place abreast.
struct Berth {
    back: f32,
    pos: Vec2,
    idx: usize,
    heading: f32,
    slot: u8,
}

/// [r45-crowd] The last height looked up along a ride: which leg, where, and
/// how far over the ground. The same within `ONE_LEVEL` of it on that leg.
struct Heights(std::cell::Cell<(usize, Vec2, f32)>);

impl Heights {
    fn new() -> Heights {
        Heights(std::cell::Cell::new((usize::MAX, Vec2::ZERO, 0.0)))
    }

    /// At `p` on leg `i` of the ride `path`.
    fn at(&self, w: &World, path: &[Vec2], i: usize, p: Vec2) -> f32 {
        let (leg, at, over) = self.0.get();
        if leg == i && at.distance(p) < ONE_LEVEL {
            return over;
        }
        let over = w.level_over_ground(TravelMode::Bike, path, i, p);
        self.0.set((i, p, over));
        over
    }
}

/// [r45-crowd] Is the best place found among the others (how far from the
/// nearest of them, and where) on nobody's...
fn roomy(most: &Option<(f32, Berth)>) -> bool {
    most.as_ref().is_some_and(|m| m.0 >= CLOSE)
}

/// ...and is one `clear` meters from the nearest better than that?
fn more_room(clear: f32, most: &Option<(f32, Berth)>) -> bool {
    most.as_ref().is_none_or(|m| clear > m.0 + MORE_ROOM || m.0 < CLOSE && clear >= CLOSE)
}

/// [r45-crowd] How a rider comes to the end of the tick.
#[derive(Clone, Copy, Default)]
struct Ending {
    /// They roll along: nobody who stands is ahead of them, nor a stop.
    rolls: bool,
    /// How long they have stood, minutes (for `past_the_cars`).
    waited: u64,
    /// The place abreast they stood in at its start (None: they were off the
    /// bike).
    stood: Option<u8>,
    /// They have waited long enough beside the road (`SQUEEZE_IN_AFTER`), and
    /// get in by the leg to this point of their path.
    squeezes_in: Option<usize>,
}

/// What a rider found ahead: stop `at` metres along the ride, waiting at
/// crossing `cr`.
struct Stop {
    at: f32,
    cr: u32,
    /// [r27-crossings] Metres toward the middle of the road the rider
    /// stands at the stop: a place in the bike box (`BIKE_BOX_COLUMN_M`).
    side: f32,
    /// Columns of bike box this stop has (0: none).
    box_cols: u8,
    /// [fourth fix pass] Why it stops there (`pedestrians::RIDER_WAIT_WHY`).
    why: WaitWhy,
}

/// [fourth fix pass] Why a rider stands at a stop, for the count of rider
/// time waiting by cause (`Pedestrians::rider_wait_why`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaitWhy {
    /// A red at a crosswalk's stop line.
    Red = 0,
    /// A red at the edge of a junction core with no crosswalk on its arm.
    CoreRed = 1,
    /// No room past the junction (don't block the box), at a crosswalk.
    Room = 2,
    /// The same, or a stop ahead that would stand inside it, at a core edge.
    CoreRoom = 3,
    /// Giving way to someone on foot on the crosswalk in its line.
    Walkers = 4,
    /// Crossing a street on a footpath's line as a walker does (walk light,
    /// zebra gap, button).
    AsWalker = 5,
    /// In a two-stage turn box for the way out's green.
    TurnBox = 6,
    /// For a gap in the cross traffic at an arm no light faces.
    Unlit = 7,
    /// [r45-apart] For a driver who has waited long enough to turn right across
    /// the way of those going straight on.
    Turner = 8,
}

/// [r29-cycling] A move at a red a rider may make as a give-way
/// (`World::red_give_way`): allowed here, and the way clear now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GiveWay {
    lawful: bool,
    clear: bool,
}

/// A rider's look ahead this tick (`World::rider_stop`): who, from where,
/// which way, how far, late for work, and the ride on from the leg's end.
#[derive(Clone, Copy)]
struct Look<'a> {
    id: CitizenId,
    pos: Vec2,
    dir: Vec2,
    reach: f32,
    late: bool,
    rest: &'a [Vec2],
}

/// [r29-cycling] Room for riders past a junction (`World::room_past_junction`):
/// the way out from the junction's middle, the places free in each place
/// abreast, and the tick the nearest rider standing in each came to a stand
/// (0: none standing).
struct Room {
    out: Vec2,
    spots: [u16; 2],
    since: [u64; 2],
}

/// The ride from `pos` along `rest` as points a metre apart, from `from_m`
/// metres on up to `BOX_LOOK_M`.
fn ride_points(pos: Vec2, from_m: f32, rest: &[Vec2]) -> Vec<Vec2> {
    let mut pts: Vec<Vec2> = Vec::new();
    let mut from = pos;
    let mut along = 0.0f32;
    let mut next = from_m;
    for &to in rest {
        let len = from.distance(to);
        while next <= along + len && next <= BOX_LOOK_M {
            pts.push(from + (to - from) * ((next - along) / len.max(1e-3)));
            next += 1.0;
        }
        along += len;
        from = to;
        if next > BOX_LOOK_M {
            break;
        }
    }
    pts
}

/// `p` hit along the ray `o + d * t`, `t` in `[0, reach]`, by the segment
/// `a..b` (with a little slack at its ends): `t` if so.
fn ray_hits(o: Vec2, d: Vec2, reach: f32, a: Vec2, b: Vec2) -> Option<f32> {
    let e = b - a;
    let denom = d.perp_dot(e);
    if denom.abs() < 1e-6 {
        return None;
    }
    let w = a - o;
    let t = w.perp_dot(e) / denom;
    let u = w.perp_dot(d) / denom;
    (t >= -CROSSWALK_HALF - 0.5 && t <= reach && (-0.15..=1.15).contains(&u)).then_some(t)
}

impl World {
    /// [trip-review] Is a rider at `at` heading `dir` riding along one of
    /// the other streets at crossing `c`'s junction, on its carriageway
    /// (within its half width of its middle, within about 35 degrees of its
    /// line)? Then the crosswalk over the side arm they pass the mouth of
    /// is not theirs: they ride on through the junction as traffic. Taken
    /// for a footpath's line over that arm, Harvey's cyclists riding down a
    /// curving one-way street were sent up the stairs of the footbridge
    /// over a side street and back down onto the street they had left
    /// (`bike_over_footbridges`), or stopped at a side street's zebra for
    /// a gap as a walker would (`rider_stop`).
    fn rides_along_street(&self, c: &crate::walk::Crossing, at: Vec2, dir: Vec2) -> bool {
        let Some(node) = c.node else { return false };
        self.roads.streets_at(node).any(|s| {
            if s == c.segment {
                return false;
            }
            let (s0, s1) = self.roads.segment_points(s);
            let sd = (s1 - s0).normalize_or_zero();
            dir.dot(sd).abs() > 0.82 && crate::geom::project_on_segment(at, s0, s1).1.distance(at) < self.roads.segment(s).half_width() + 0.5
        })
    }

    /// [r18-bikes] Is crossing `c` over a slip road (or other way for
    /// traffic only) at its mouth, within `SLIP_MOUTH` of the junction it
    /// meets the streets at? A rider riding along the street goes through
    /// that junction as traffic, past the slip road's end. Harvey's flag 4:
    /// the ring of footbridges over a slip road's last metres sent every
    /// rider on the street by it past the stairs, back to their foot, up,
    /// over the ring and down again behind, wheeling at a walk: 170 riders
    /// queued there.
    fn slip_mouth(&self, c: &crate::walk::Crossing) -> bool {
        let Some(s) = self.roads.try_segment(c.segment) else { return false };
        if s.walkable() || s.is_rail() {
            return false;
        }
        [s.a, s.b].into_iter().any(|n| {
            let node = self.roads.node(n);
            node.pos.distance(c.mid) < SLIP_MOUTH && self.roads.streets_at(n).any(|o| self.roads.segment(o).walkable())
        })
    }

    /// [walk-crossings] A bike's path that goes straight over a street
    /// where a footbridge replaced the crossing goes over the bridge
    /// instead: up the stairs at the near end (wheeling the bike, at a
    /// walk: `step_rider`), over the deck and down the far side. The bridge's
    /// points are the walk graph's own, so the rider is drawn up there.
    /// [r1-roads] A bridge joined at a corner deck to the next one (a ring
    /// of decks round a junction, no stairs at that end) is ridden as the
    /// walkers go: over the ring and down the nearest stairs, by the walk
    /// graph (it used to be left out, and the bikes crossed at grade under
    /// it). A path already over a bridge is left as it is, so this may run
    /// again on the rest of a ride (`step_rider`, after the bridges change).
    pub(super) fn bike_over_footbridges(&self, path: &mut Vec<Vec2>) {
        if self.walk.footbridges.is_empty() || path.len() < 2 {
            return;
        }
        // Arc length at each vertex.
        let mut arc = vec![0.0f32; path.len()];
        for i in 1..path.len() {
            arc[i] = arc[i - 1] + path[i - 1].distance(path[i]);
        }
        // (How far along the ride is left and joined again, and the way over
        // the bridge between.)
        let mut hits: Vec<(f32, f32, Vec<Vec2>)> = Vec::new();
        // [r5-fixes] The point on the leg ridden `p`..`q` abreast of `x`.
        let abreast = |x: Vec2, p: Vec2, q: Vec2| crate::geom::project_on_segment(x, p, q).1;
        // [r16-speed] The ride's box, a little wider than the 3 m a leg
        // must pass the crossing within: a bridge outside it cannot be hit
        // (skipping it changes nothing). Every rider checked every bridge
        // against every leg whenever the walk graph changed: 120 ms in
        // one tick on Harvey's 17,000-person city.
        let (mut lo, mut hi) = (path[0], path[0]);
        for p in path.iter() {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let (lo, hi) = (lo - Vec2::splat(3.5), hi + Vec2::splat(3.5));
        for f in &self.walk.footbridges {
            let Some(c) = self.walk.crossings.get(f.crossing as usize) else { continue };
            if c.mid.x < lo.x || c.mid.y < lo.y || c.mid.x > hi.x || c.mid.y > hi.y {
                continue;
            }
            // [r44-tick] And the same for each leg: only one whose own box
            // comes that near the crossing can pass within 3 m of it.
            let near = |i: usize| {
                let (p, q) = (path[i - 1], path[i]);
                c.mid.x > p.x.min(q.x) - 3.5 && c.mid.x < p.x.max(q.x) + 3.5 && c.mid.y > p.y.min(q.y) - 3.5 && c.mid.y < p.y.max(q.y) + 3.5
            };
            let Some(first_near) = (1..path.len()).find(|&i| near(i)) else { continue };
            if path.iter().any(|p| f.top.contains(p)) {
                continue;
            }
            if !c.closed || self.roads.try_segment(c.segment).is_none() {
                continue;
            }
            if self.slip_mouth(c) {
                continue;
            }
            let (s0, s1) = self.roads.segment_points(c.segment);
            let sdir = (s1 - s0).normalize_or_zero();
            let (a, b) = (self.walk.nodes[c.a as usize].pos, self.walk.nodes[c.b as usize].pos);
            let half = a.distance(b) * 0.5 + 1.0;
            for i in (first_near..path.len()).filter(|&i| near(i)) {
                let (p, q) = (path[i - 1], path[i]);
                let len = p.distance(q);
                if len < 0.3 {
                    continue;
                }
                // [r25-roadfix] (A1) A leg of the walkers' way, spliced in
                // over an earlier bridge (round a ring of decks it can run
                // along a pavement over a short street), is ridden as the
                // walkers go. Taken for a crossing, a joined bridge (whose
                // tops the walkers' way does not pass) was spliced in again
                // every time the ride was fitted to the bridges (a load, a
                // new bridge, any change to the walk graph): Harvey's riders
                // at Cinder Circus went round its decks three times, down
                // and over the street at grade between.
                if self.leg_on_walk_graph(p, q) {
                    continue;
                }
                let d = (q - p) / len;
                if d.dot(sdir).abs() > ACROSS {
                    continue;
                }
                let (t, at) = crate::geom::project_on_segment(c.mid, p, q);
                if at.distance(c.mid) > 3.0 || self.rides_along_street(c, at, d) {
                    continue;
                }
                let s = arc[i - 1] + t * len;
                if hits.iter().any(|h| s > h.0 && s < h.1) {
                    break;
                }
                // The end on the side the bike comes from first.
                let Some(pts) = self.way_over(f, c, (p.distance(a) > p.distance(b)) as usize, half * 8.0 + RING_DETOUR) else { break };
                let up = |x: &Vec2| self.walk.level_at_node(*x) > 0.0;
                let (Some(k0), Some(k1)) = (pts.iter().position(up), pts.iter().rposition(up)) else { break };
                let (k0, k1) = (k0.saturating_sub(1), (k1 + 1).min(pts.len() - 1));
                // [r45-crowd] A ride that passes beside the stairs' foot on
                // its way to the crossing leaves the street there, and one
                // that passes beside the other's joins it again there: nobody
                // goes on to the crossing and back again.
                let beside = |foot: Vec2, legs: std::ops::RangeInclusive<usize>, lo: f32, hi: f32| {
                    let by = legs.filter(|&k| arc[k] > lo && arc[k - 1] < hi).map(|k| {
                        let (t, at) = crate::geom::project_on_segment(foot, path[k - 1], path[k]);
                        (at.distance(foot), arc[k - 1] + t * (arc[k] - arc[k - 1]), at)
                    });
                    by.filter(|x| x.0 < BESIDE_FOOT && x.1 > lo && x.1 < hi).min_by(|x, y| x.0.total_cmp(&y.0))
                };
                // [r5-fixes] Harvey's flag 2 (Delacroix Boulevard): else the
                // ride goes on along its own leg to abreast of the crossing's
                // end and steps across to it there, and back onto the leg
                // abreast of the other. Cut from the leg's far start straight
                // to the foot, a 235 m leg along the boulevard became a
                // diagonal 15-20 m out over the grass.
                let mut ride = Vec::with_capacity(pts.len() + 2);
                let from = if let Some((_, from, at)) = beside(pts[k0], 1..=i, s - half - BESIDE_REACH, s - half) {
                    ride.push(at);
                    ride.extend_from_slice(&pts[k0..k1]);
                    from
                } else {
                    let on = abreast(pts[0], p, q);
                    if on.distance(pts[0]) > 1.0 && on.distance(p) > 1.0 {
                        ride.push(on);
                    }
                    ride.extend_from_slice(&pts[..k1]);
                    s - half
                };
                let to = if let Some((_, to, at)) = beside(pts[k1], i..=path.len() - 1, s + half, s + half + BESIDE_REACH) {
                    ride.extend([pts[k1], at]);
                    to
                } else {
                    ride.extend_from_slice(&pts[k1..]);
                    let last = pts[pts.len() - 1];
                    let off = abreast(last, p, q);
                    if off.distance(last) > 1.0 && off.distance(q) > 1.0 {
                        ride.push(off);
                    }
                    s + half
                };
                hits.push((from, to, ride));
                break;
            }
        }
        if hits.is_empty() {
            return;
        }
        hits.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut out: Vec<Vec2> = Vec::with_capacity(path.len() + hits.len() * 4);
        let mut h = 0;
        for (i, &v) in path.iter().enumerate() {
            if i == 0 {
                out.push(v);
            }
            // Bridges before this vertex (and the street under them) first.
            while h < hits.len() && hits[h].0 <= arc[i] {
                out.extend_from_slice(&hits[h].2);
                h += 1;
            }
            // A vertex out in the street a bridge spans is not ridden.
            if i == 0 || (hits[..h].iter().any(|x| arc[i] < x.1) && i + 1 < path.len()) {
                continue;
            }
            out.push(v);
        }
        for x in &hits[h..] {
            out.extend_from_slice(&x.2);
        }
        *path = out;
    }

    /// [r45-crowd] The walkers' way over footbridge `f` from its crossing `c`'s
    /// end `i` to the other: along the sidewalk to the stairs and around their
    /// steps, up, over and down again, every point of the stairs on the way
    /// (a switchback's landing, a spiral's turns); around a ring of decks where
    /// it joins one, never more than `most` meters.
    fn way_over(&self, f: &crate::walk::Footbridge, c: &crate::walk::Crossing, i: usize, most: f32) -> Option<Vec<Vec2>> {
        let ends = if i == 0 { [c.a, c.b] } else { [c.b, c.a] };
        let at = |n: u32| self.walk.nodes[n as usize].pos;
        if f.joined[0] || f.joined[1] {
            let nodes = self.walk.route_nodes(ends[0], ends[1])?;
            let pts: Vec<Vec2> = nodes.iter().map(|&n| at(n)).collect();
            let raised = nodes.iter().any(|&n| self.walk.nodes[n as usize].level > 0.0);
            let walked: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
            return (raised && walked <= most).then_some(pts);
        }
        // (No way on foot from the end to the stairs: straight to them.)
        let to_foot = |end: u32, foot: u32| self.walk.route_nodes(end, foot).unwrap_or_else(|| vec![end, foot]);
        let mut pts: Vec<Vec2> = to_foot(ends[0], f.nodes[i]).iter().map(|&n| at(n)).collect();
        pts.extend_from_slice(&f.over_from(i)[1..]);
        pts.extend(to_foot(f.nodes[1 - i], ends[1])[1..].iter().map(|&n| at(n)));
        Some(pts)
    }

    /// Do vehicles coming in on `approach` of intersection `k` have the
    /// green to go straight or right (a left arrow alone is not a green for
    /// a bike going on)? Read from the connector lanes the signals set.
    pub(super) fn approach_green(&self, k: usize, approach: usize) -> bool {
        let Some(inter) = self.traffic.net.intersections.get(k) else { return true };
        if !inter.signalized || inter.phases.is_empty() {
            return true;
        }
        let mut any = false;
        for &(lane, ap) in &inter.connectors {
            if ap != approach {
                continue;
            }
            let l = &self.traffic.net.lanes[lane as usize];
            if l.turn >= 0 {
                any = true;
                if l.green {
                    return true;
                }
            }
        }
        // An approach with no straight or right movement: follow its
        // phase rather than wait forever.
        !any && inter.phases.get(inter.phase).is_some_and(|g| g.contains(&approach))
    }

    /// [r4-hunger] No light faces `approach` of intersection `k`: no lane
    /// comes into the junction on it (a one-way street out of it) and no
    /// phase serves it, so it is never green. A rider coming in that way
    /// (on the pavement, against the one-way) waited for that green for
    /// good: 2,200 cyclists stood at one such T on Harvey's day-62 city,
    /// starved and left.
    pub(super) fn approach_unlit(&self, k: usize, approach: usize) -> bool {
        let Some(inter) = self.traffic.net.intersections.get(k) else { return false };
        inter.signalized && !inter.phases.is_empty() && !inter.phases.iter().any(|g| g.contains(&approach)) && !inter.connectors.iter().any(|&(_, ap)| ap == approach)
    }

    /// Someone on foot on (or stepping onto) crossing `cr` last tick.
    ///
    /// [walk-networks] Only walkers: a rider gives way to people on a
    /// crossing, not to other bikes. Counting riders locked a roundabout in
    /// Harvey's city for days: bikes riding round the ring stood in the
    /// mouth of an arm (on its crosswalk, so they held it) giving way to
    /// bikes standing on the ring's crossing, who in turn gave way to them;
    /// hundreds piled up at three spots and the cars (sirens too) stopped
    /// for the bikes "in the road" for good.
    fn crossing_taken(&self, cr: u32, id: CitizenId) -> bool {
        let occ = &self.peds.occupants;
        let from = occ.partition_point(|x| x.0 < cr);
        occ[from..].iter().take_while(|x| x.0 == cr).any(|x| x.1 != id && self.citizens.get(x.1).is_some_and(|c| c.mode == TravelMode::Walk))
    }

    /// [r27-walkjam] Someone on foot out on crossing `cr` (stepped onto
    /// it, not waiting at its kerb) within `YIELD_REACH` of `at`, where a
    /// rider riding along the street meets it: in the rider's way.
    /// [r29-cycling] Or walking toward `at` and within a tick's walk of it
    /// more: they will be in the rider's line as it rides over (moving
    /// riders went through walkers on crosswalks 15-50 thousand times in two
    /// days, more than before the lane).
    fn crossing_in_path(&self, cr: u32, id: CitizenId, at: Vec2) -> bool {
        let occ = &self.peds.occupants;
        let from = occ.partition_point(|x| x.0 < cr);
        occ[from..].iter().take_while(|x| x.0 == cr).any(|x| {
            x.1 != id
                && self.citizens.get(x.1).is_some_and(|c| {
                    let d = c.pos.distance(at);
                    let step = c.pos - c.prev_pos;
                    c.mode == TravelMode::Walk && (d < YIELD_REACH || (d < YIELD_REACH + step.length() && step.dot(at - c.pos) > 0.0))
                })
                && self.peds.walkers.get(&x.1).is_some_and(|w| w.crossing.is_some_and(|(k, _)| k == cr))
        })
    }

    /// [r27-walkjam] A closed crossing with an open one over the same
    /// street within `TWIN_REACH`: the place is the open one's.
    fn closed_twin(&self, c: &crate::walk::Crossing) -> bool {
        c.closed
            && self.peds.cross_grid.in_box(c.mid - Vec2::splat(TWIN_REACH), c.mid + Vec2::splat(TWIN_REACH)).into_iter().any(|k| {
                self.walk.crossings.get(k as usize).is_some_and(|o| !o.closed && !o.shut && o.kind != CrossingKind::Jay && o.segment == c.segment && o.mid.distance(c.mid) < TWIN_REACH)
            })
    }

    /// Seconds before cross traffic reaches junction `node`: the nearest
    /// moving vehicle over the crosswalks of every arm but `arm`'s own.
    /// [r29-cycling] With no crosswalk there, over the stop lines of the
    /// lanes coming in on the other arms.
    fn cross_traffic_gap(&self, node: NodeId, arm: SegmentId) -> f32 {
        let mut gap = f32::INFINITY;
        let mut crosswalks = false;
        let at = self.roads.node(node).pos;
        for k in self.peds.cross_grid.in_box(at - Vec2::splat(40.0), at + Vec2::splat(40.0)) {
            let k = k as usize;
            let Some(c) = self.walk.crossings.get(k) else { continue };
            if c.node == Some(node) && c.segment != arm {
                if let Some(info) = self.peds.crossings.get(k) {
                    crosswalks = true;
                    for &(l, s) in &info.lanes {
                        gap = gap.min(self.traffic.time_to_crossing(l, s, CROSSWALK_HALF * 2.0 + 0.6));
                    }
                }
            }
        }
        if !crosswalks {
            let net = &self.traffic.net;
            for s in self.roads.streets_at(node).filter(|&s| s != arm) {
                for &l in net.segment_lanes.get(&s).into_iter().flatten() {
                    let lane = &net.lanes[l as usize];
                    if lane.end_node == node {
                        gap = gap.min(self.traffic.time_to_crossing(l, (lane.length - 1.0).max(0.0), 2.0));
                    }
                }
            }
        }
        gap
    }

    /// How likely this rider is to run a light right now.
    fn rider_boldness(&self, id: CitizenId, r: &Rider, late: bool) -> f32 {
        let c = &self.citizens[id];
        jaywalk_chance(c.age, r.caution, r.hedonism, c.drunk, late)
    }

    /// The first crossing ahead of a rider at `pos` heading `dir` (within
    /// `reach`) that they must stop for, if any; crossings they ride over
    /// lawfully as a walker would are claimed in `feet` so drivers stop.
    ///
    /// [bridge-riders] Only the crossings of streets at the rider's own
    /// level (`level_over_ground` on leg `idx` of their `path`): riding an
    /// elevated path or a viaduct over a street, its crossings are nothing
    /// to the rider, nor the rider anything to its drivers. (`Rider::leg` is
    /// what that leg is like.)
    #[allow(clippy::too_many_arguments)]
    ///
    /// The rest of the path is for the room past a junction
    /// (`room_past_junction`).
    fn rider_stop(&mut self, id: CitizenId, r: &mut Rider, pos: Vec2, dir: Vec2, reach: f32, late: bool, path: &[Vec2], idx: usize, feet: &mut Feet) -> Option<Stop> {
        let leg = (idx.checked_sub(1).map_or(pos, |k| path[k]), path[idx]);
        let rest = &path[idx..];
        let end = pos + dir * reach;
        // A crossing's box spans the street between its kerbs, so a ray that
        // meets it (riding along) or runs down it (riding across) comes
        // within a few metres of the box.
        let pad = Vec2::splat(3.5);
        let mut near = std::mem::take(&mut feet.crossings);
        self.peds.cross_grid.in_box_into(pos.min(end) - pad, pos.max(end) + pad, &mut near);
        if !near.is_empty() && !r.leg.plain {
            // (Where the last tick left them it is known.)
            let over = match r.over_at == pos {
                _ if r.leg.level => 0.0,
                true => r.over,
                false => self.level_over_ground(TravelMode::Bike, path, idx, pos),
            };
            let z = self.ground_height(pos) + over;
            near.retain(|&cr| !self.crossing_apart_from(cr, z));
        }
        // [r25-roadfix] (A1) On the walkers' way round a footbridge (a leg
        // of the walk graph, spliced into the ride by
        // `bike_over_footbridges`) the rider is one of the walkers: only the
        // crossing that leg is (an open one, a zebra the way round goes
        // over) is theirs. Harvey's Cinder Circus junction (day 108): the
        // way round its six footbridges runs along pavement edges that cut
        // over the 10 m of boulevard between two junctions; the riders on
        // them claimed the closed crossings under the decks, and the drivers
        // braked "for someone on a bike, crossing the road (no crosswalk)"
        // (the review counted 40 such stops in a sampled hour).
        // [fourth fix pass] So too a rider walking its bike across a junction
        // (`Rider::afoot`): on the way to the corner it crosses nothing.
        let afoot = r.afoot.is_some();
        if !near.is_empty() && (afoot || r.leg.walked) {
            let own = self.walk.crossing_between(leg.0, leg.1).filter(|&cr| self.walk.crossings.get(cr as usize).is_some_and(|c| !c.closed));
            near.retain(|&cr| Some(cr) == own);
        }
        // [review] Per junction, the crosswalk best aligned with the ride
        // is the one over the arm the rider comes in on: only its light
        // is theirs. At a five-arm junction a neighbouring arm's crosswalk
        // can lie within 45 degrees of the ride too; obeying both lights
        // (never green together) held every rider there for good.
        let own_arm = self.own_arms(&near, pos, dir, reach);
        // Inside a junction's box now: looked up only when a crosswalk is
        // ridden along (most looks meet none).
        let mut inside: Option<bool> = None;
        let look = Look { id, pos, dir, reach, late, rest };
        let mut best: Option<Stop> = None;
        for &cr in &near {
            let Some(crossing) = self.walk.crossings.get(cr as usize) else { continue };
            if crossing.kind == CrossingKind::Jay || self.roads.segments.len() <= crossing.segment.0 as usize {
                continue;
            }
            let (s0, s1) = self.roads.segment_points(crossing.segment);
            let sdir = (s1 - s0).normalize_or_zero();
            let along = dir.dot(sdir).abs();
            let stop = if along >= ALONG {
                let inside = *inside.get_or_insert_with(|| self.in_a_box(pos, false));
                self.stop_riding_along(&look, r, cr, &own_arm, inside, feet)
            } else if along <= ACROSS {
                self.stop_riding_across(&look, r, cr, feet)
            } else {
                None
            };
            if let Some(s) = stop {
                if best.as_ref().is_none_or(|b| s.at < b.at) {
                    best = Some(s);
                }
            }
        }
        feet.crossings = near;
        if !afoot {
            if let Some(s) = self.core_stop(&look, r, best.as_ref().map(|b| b.at), feet) {
                best = Some(s);
            }
            if let Some(s) = self.turn_box_stop(&look, r, leg.0, best.as_ref().map(|b| b.at), feet) {
                best = Some(s);
            }
        }
        // [r29-cycling] The wait is the stop's the rider keeps (its key:
        // `Stop::cr`), started when it first stops there. Written by each
        // stop it looked at, two stops ahead restarted each other's wait
        // every tick and no patience (nor the safety nets) ever ran out:
        // riders stood 4-6 hours at one line.
        if let Some(s) = &best {
            if r.waiting.is_none_or(|(c, _)| c != s.cr) {
                r.waiting = Some((s.cr, self.clock.tick));
                r.line_since = 0;
            }
        }
        // [r27-crossings] Waiting riders queue a bike's length apart, not
        // on one spot (flag 19: "drawn on top of each other").
        best.map(|s| {
            let box_cols = if s.box_cols > 0 && self.car_in_bike_box(s.cr) { 0 } else { s.box_cols };
            let (at, side) = self.queue_spot(id, pos, dir, s.at, (box_cols, self.box_side(s.cr, pos)), feet);
            // [r29-cycling] Never inside another junction: a stop (or the
            // place in its queue) that would stand inside a junction the
            // rider has not yet entered is that junction's edge instead.
            let short = self.short_of_cores(pos, dir, at, self.stop_node(s.cr));
            // [final pass] At the line itself now (nobody ahead in its place).
            if s.at < 0.5 && short >= s.at - 0.05 && r.line_since == 0 {
                r.line_since = self.clock.tick.max(1);
            }
            // The box as used: none where a car stands in it.
            Stop { at: short, cr: s.cr, side: if short < at { 0.0 } else { side }, box_cols, why: s.why }
        })
    }

    /// [final pass] How long rider `r` has stood at its stop line `key`
    /// itself, at the head of its queue (`Rider::line_since`): the wait the
    /// room check's safety nets count (`room_past_junction`).
    fn line_wait(&self, r: &Rider, key: u32) -> u64 {
        match r.waiting {
            Some((k, _)) if k == key && r.line_since > 0 => self.clock.tick.saturating_sub(r.line_since),
            _ => 0,
        }
    }

    /// [r29-cycling] The junction a stop keyed `key` (`Stop::cr`) belongs
    /// to: its crosswalk's, or the core's (`RIDER_CORE_STOP`).
    fn stop_node(&self, key: u32) -> Option<NodeId> {
        if key & RIDER_CORE_STOP != 0 {
            Some(NodeId(key & !RIDER_CORE_STOP))
        } else {
            self.walk.crossings.get(key as usize).and_then(|c| c.node)
        }
    }

    /// [r29-cycling] Where a rider at `pos` heading `dir` stops for a stop
    /// `at` metres on that is junction `own`'s: there, unless that lies
    /// inside the core (`Pedestrians::cores`) of another junction the rider
    /// is still outside of; then a metre short of where the ride enters that
    /// core. A close next junction's stop line, or the tail of a queue at
    /// it, lay inside the junction before: DC2's (159,155) (a 31 m avenue's
    /// core reaching over node 391's stop line 12 m from its middle) had 50k
    /// rider-minutes standing inside it in two days.
    fn short_of_cores(&self, pos: Vec2, dir: Vec2, at: f32, own: Option<NodeId>) -> f32 {
        let p = pos + dir * at;
        let mut short = at;
        for (n, c, r, _) in self.cores_near(p, p) {
            if Some(n) == own || p.distance(c) >= r - 0.3 || pos.distance(c) < r - 0.3 {
                continue;
            }
            let rel = c - pos;
            let b = rel.dot(dir);
            let off2 = rel.length_squared() - b * b;
            if off2 < r * r {
                short = short.min((b - (r * r - off2).sqrt() - STOP_SHORT).max(0.0));
            }
        }
        short
    }

    /// [review] Per junction, the crosswalk best aligned with the ride is
    /// the one over the arm the rider comes in on (`rider_stop`): how well
    /// aligned, by junction.
    fn own_arms(&self, near: &[u32], pos: Vec2, dir: Vec2, reach: f32) -> Vec<(NodeId, f32)> {
        let mut own_arm: Vec<(NodeId, f32)> = Vec::new();
        for &cr in near {
            let Some(crossing) = self.walk.crossings.get(cr as usize) else { continue };
            let Some(n) = crossing.node else { continue };
            if crossing.kind == CrossingKind::Jay || crossing.closed || self.roads.segments.len() <= crossing.segment.0 as usize {
                continue;
            }
            let (s0, s1) = self.roads.segment_points(crossing.segment);
            let along = dir.dot((s1 - s0).normalize_or_zero()).abs();
            let (a, b) = (self.walk.nodes[crossing.a as usize].pos, self.walk.nodes[crossing.b as usize].pos);
            if along < ALONG || ray_hits(pos, dir, reach, a, b).is_none() {
                continue;
            }
            // [r29-cycling] Among the crosswalks into the junction: a ride
            // straight through also meets the way out's, often better
            // aligned (DC2's (-33,-565): in at an angle over a closed
            // crossing, out along the next street), and taken for the way
            // in it left the rider with no way in at all (no light, no room
            // check), so riders queued inside it.
            if self.roads.nodes.len() <= n.0 as usize || (self.roads.node(n).pos - crossing.mid).dot(dir) <= 0.0 {
                continue;
            }
            match own_arm.iter_mut().find(|(m, _)| *m == n) {
                Some(e) => e.1 = e.1.max(along),
                None => own_arm.push((n, along)),
            }
        }
        own_arm
    }

    /// `rider_stop` at crosswalk `cr` while riding along its street: a red,
    /// a give-way at a red, walkers in the way, no room past the junction.
    fn stop_riding_along(&mut self, look: &Look, r: &mut Rider, cr: u32, own_arm: &[(NodeId, f32)], inside: bool, feet: &mut Feet) -> Option<Stop> {
        let Look { id, pos, dir, reach, late, rest } = *look;
        let tick = self.clock.tick;
        let crossing = self.walk.crossings.get(cr as usize)?;
        // [r29-cycling] A crosswalk a footbridge replaced (or the player
        // removed) is no stop line: no light, nobody on it. Riders waited
        // for room past DC2's (-128,-615) at one 20 m out from its middle,
        // and their queue stood through the next junction back. A signalled
        // junction left with none has its core's edge (`core_stop`).
        if crossing.closed {
            return None;
        }
        let (s0, s1) = self.roads.segment_points(crossing.segment);
        let along = dir.dot((s1 - s0).normalize_or_zero()).abs();
        let (a, b) = (self.walk.nodes[crossing.a as usize].pos, self.walk.nodes[crossing.b as usize].pos);
        let signal = self.peds.crossings.get(cr as usize).and_then(|i| i.signal);
        // Riding along the street over this crosswalk.
        let Some(t) = ray_hits(pos, dir, reach, a, b) else { return None };
        let near_edge = t - CROSSWALK_HALF;
        if near_edge < -0.2 {
            // Already on it: ride on.
            return None;
        }
        let at = (near_edge - STOP_SHORT).max(0.0);
        // Into the junction, with lights: the approach's signal.
        let entering = crossing.node.is_some_and(|n| (self.roads.node(n).pos - crossing.mid).dot(dir) > 0.0);
        let own = crossing.node.is_none_or(|n| own_arm.iter().any(|(m, best)| *m == n && along >= *best));
        // [r27-crossings] Once inside a junction, no light stops
        // the rider: it clears the junction (flag 19).
        let entering = entering && own && !inside;
        // [r4-hunger] In on an arm no light faces: no green comes,
        // so in a gap in the cross traffic, as where there are no
        // lights.
        let unlit = entering && signal.is_some_and(|(k, ap)| self.approach_unlit(k as usize, ap as usize));
        // [fourth fix pass] The stop line's detector loop sees the rider,
        // red or green (`Feet::bike_calls`).
        if let Some((k, ap)) = signal.filter(|_| entering && !unlit) {
            feet.bike_calls.insert(id, (k as usize, ap as usize));
        }
        let red = match signal {
            Some((k, ap)) if entering && !unlit && !self.approach_green(k as usize, ap as usize) => Some((k, ap)),
            _ => None,
        };
        // [r27-crossings] The bike box: at a signalled junction's
        // stop line, columns across the approach's car lanes.
        let box_cols = if entering && signal.is_some() && !unlit { bike_box(&self.roads, crossing).map_or(0, |b| b.0) } else { 0 };
        if unlit && crossing.node.is_some_and(|n| self.cross_traffic_gap(n, crossing.segment) < gap_needed(r.caution, late)) {
            Some(Stop { at, cr, side: 0.0, box_cols: 0, why: WaitWhy::Unlit })
        } else if red.is_some() {
            let (n, arm) = (crossing.node?, crossing.segment);
            if self.at_red(look, r, cr, n, Some(cr), arm, t, at, feet) {
                return None;
            }
            // [third fix pass] Waiting at the line to go straight on: drivers
            // from this way turning right see it there and give way as the
            // green comes (StVO 9(3)). Held only from the tick it rode in,
            // the hold came a tick late (the traffic moves before the riders
            // in a tick): the cars turning at the green's start went past the
            // riders moving off beside them, and right hooks stayed flat.
            // ([r45-apart] Not one who has waited its time: it goes before the green.)
            if self.ride_exit(n, rest).is_some_and(|e| e.dot(dir) > 0.8) && !self.turner_goes(cr) {
                feet.straight_on.push(cr);
            }
            Some(Stop { at, cr, side: 0.0, box_cols, why: WaitWhy::Red })
        } else if self.crossing_in_path(cr, id, pos + dir * t) {
            // Somebody is on the zebra: give way. [r4-hunger] Not
            // for good: a zebra in front of a busy grocer never
            // emptied and a hundred riders stood at it all day, so
            // after a few minutes the rider wheels through among
            // the walkers. [r27-walkjam] Only to walkers out on it
            // in the rider's own way (`crossing_in_path`).
            let since = match r.waiting {
                Some((c, t)) if c == cr => t,
                _ => tick,
            };
            // [r45-crowd] Who stood in the queue for it has waited: each
            // row afresh at its head, a crosswalk always busy let two riders
            // through every five minutes.
            let since = if r.stood_since > 0 { since.min(r.stood_since) } else { since };
            // [r27-crossings] Inside a junction too: a rider turning
            // out of it gives way to walkers crossing on their walk
            // light, as a turning driver does (it rode through them
            // after one tick before).
            (tick.saturating_sub(since) < RIDER_YIELD_PATIENCE_TICKS).then_some(Stop { at, cr, side: 0.0, box_cols: 0, why: WaitWhy::Walkers })
        } else if entering
            && crossing.node.is_some_and(|n| {
                // [r29-cycling] Nor in for a stop it would make inside
                // (`way_through_stop`, part of the room check).
                !self.room_past_junction(id, r, n, pos, t + CROSSWALK_HALF, at, rest, self.line_wait(r, cr), false, feet)
            })
        {
            // [r27-crossings] Don't block the box: no room past the
            // junction for this rider, so it waits at the stop line
            // (a queue from the next junction reached back to this
            // one, and the riders who rode in stood inside it: flag
            // 19). [r29-cycling] As long as it takes: the queue
            // past the junction moves on its own green, and those
            // waiting here go first when it does (`claim_room`).
            Some(Stop { at, cr, side: 0.0, box_cols, why: WaitWhy::Room })
        } else {
            // [r29-cycling] Going straight on into the junction this tick:
            // drivers from this way turning right give way to it (StVO 9(3):
            // a driver turning gives way to cyclists going straight on beside
            // it), whether it rides on through the green or moves off from
            // a stand (it held only these before: right hooks fell 10-18%).
            if entering && crossing.node.and_then(|n| self.ride_exit(n, rest)).is_some_and(|e| e.dot(dir) > 0.8) {
                // [r45-apart] But for a driver kept waiting: in a street full of
                // bikes no gap came by itself (Hong Kong: 15 minutes at one corner,
                // the queue behind it back to the next one).
                if self.turner_goes(cr) {
                    return Some(Stop { at, cr, side: 0.0, box_cols, why: WaitWhy::Turner });
                }
                feet.straight_on.push(cr);
            }
            None
        }
    }

    /// [r45-apart] Has a driver turning right beside those who ride straight on over
    /// crosswalk `cr` waited for them long enough to go first?
    fn turner_goes(&self, cr: u32) -> bool {
        self.crossing_approach(cr).is_some_and(|(k, ap)| self.traffic.right_turn_held(k, ap, cr, crate::crossing_rule::TURN_GAP_WAIT_S))
    }

    /// `rider_stop` at crosswalk `cr` while riding straight over its street
    /// on a footpath's line: as a walker.
    fn stop_riding_across(&mut self, look: &Look, r: &mut Rider, cr: u32, feet: &mut Feet) -> Option<Stop> {
        let Look { id, pos, dir, reach, late, .. } = *look;
        let tick = self.clock.tick;
        let crossing = self.walk.crossings.get(cr as usize)?;
        let signal = self.peds.crossings.get(cr as usize).and_then(|i| i.signal);
        // Straight over the street on a footpath's line: as a walker.
        // [r27-walkjam] Not over a closed crosswalk beside an open
        // one: on Harvey's DC2 (-5,624) the riders on the open one
        // held the drivers, and those behind stood in the road
        // before the closed one 2 m on, waiting for the drivers they
        // held to go: 140 bikes and the street stood for hours.
        if self.closed_twin(crossing) {
            return None;
        }
        let to_mid = crossing.mid - pos;
        let t_mid = to_mid.dot(dir);
        if to_mid.perp_dot(dir).abs() > 3.0 || t_mid < -12.0 || t_mid > reach + 12.0 || self.rides_along_street(crossing, pos + dir * t_mid, dir) {
            return None;
        }
        let hw = self.roads.segment(crossing.segment).half_width();
        let entry = t_mid - hw;
        if entry > reach || t_mid + hw < 0.0 {
            return None;
        }
        if entry <= 0.3 {
            // On the street now: drivers see a rider on the zebra.
            feet.occupied.push((cr, id));
            return None;
        }
        // [r27-crossings] The one foot-crossing rule, as for walkers
        // (`World::foot_crossing`): the walk light (never against
        // it), a push button, a lawful gap at a zebra, time to get
        // over an unmarked crossing, lights and sirens.
        let since = match r.waiting {
            Some((c, t)) if c == cr => t,
            _ => tick,
        };
        let speed_mps = self.config.bike_speed / self.config.traffic_seconds_per_tick.max(0.1);
        let who = Crosser { caution: r.caution, late, gap_seen: 1.0, speed_mps };
        // [r27-crossings] Stood in a queue for it already: that
        // counts as waiting here too (`Rider::stood_since`).
        let since = if r.stood_since > 0 { since.min(r.stood_since) } else { since };
        let go = self.foot_crossing(cr, &who, since) != Decision::Wait;
        if let Some((k, ap)) = signal {
            if let Some(x) = feet.calls.get_mut(k as usize).and_then(|v| v.get_mut(ap as usize)) {
                *x = true;
            }
        } else if crossing.button && !go {
            feet.presses.push(cr);
        }
        if go {
            if entry < reach {
                feet.occupied.push((cr, id));
            }
            None
        } else {
            Some(Stop { at: (entry - 0.5).max(0.0), cr, side: 0.0, box_cols: 0, why: WaitWhy::AsWalker })
        }
    }

    /// [r29-cycling] A rider `t` metres short of its way into junction `n`
    /// (on street `arm`; its stop line `at` metres on) has the red:
    /// does it go on? A right turn (or straight on at the top of a T) as a
    /// give-way where allowed, the bold one where not, or a rare red run into
    /// no traffic; else it waits (`Rider::waiting` under `key`: the
    /// crosswalk `cr` of its stop line, or the junction core's
    /// `RIDER_CORE_STOP` key where there is none). The one red-light rule
    /// for both kinds of stop line.
    #[allow(clippy::too_many_arguments)]
    fn at_red(&mut self, look: &Look, r: &mut Rider, key: u32, n: NodeId, cr: Option<u32>, arm: SegmentId, t: f32, at: f32, feet: &mut Feet) -> bool {
        let Look { id, pos, dir, late, rest, .. } = *look;
        let tick = self.clock.tick;
        let seed = self.citizens[id].seed;
        let since = match r.waiting {
            Some((c, t)) if c == key => t,
            _ => tick,
        };
        let roll = hash01(seed, since + (tick - since) / RED_ROLL_TICKS, key as u64 ^ RED_SALT);
        // [r29-cycling] A right turn (or straight on at the top of a T) at
        // a red, as a give-way where the story and the junction allow it;
        // where not, the bold turn right anyway.
        if let Some(GiveWay { lawful, clear }) = self.red_give_way(id, n, cr, pos, dir, t, rest) {
            let bold = !lawful && roll < self.rider_boldness(id, r, late) * RIGHT_ON_RED_SHARE;
            // Only with room past the junction, as on a green (don't block
            // the box).
            let waited = self.line_wait(r, key);
            if clear && (lawful || bold) && self.room_past_junction(id, r, n, pos, t + CROSSWALK_HALF, at, rest, waited, false, feet) {
                if r.ran != Some(key) {
                    r.ran = Some(key);
                    if lawful {
                        self.peds.bike_red_give_ways_today += 1;
                        self.peds.bike_red_give_ways_total += 1;
                    } else {
                        self.peds.red_lights_run_today += 1;
                        self.peds.red_lights_run_total += 1;
                    }
                }
                return true;
            }
        }
        // [r27-crossings] At most a rare offence, never into moving traffic
        // (`RED_RUN_SHARE`, `RED_RUN_CLEAR_S`).
        let p = self.rider_boldness(id, r, late) * RED_RUN_SHARE;
        let bold = p > 0.0 && roll < p;
        if bold && self.cross_traffic_gap(n, arm) >= RED_RUN_CLEAR_S && cr.is_none_or(|cr| !self.crossing_taken(cr, id)) {
            if r.ran != Some(key) {
                r.ran = Some(key);
                self.peds.red_lights_run_today += 1;
                self.peds.red_lights_run_total += 1;
            }
            return true;
        }
        false
    }

    /// [r29-cycling] Every way into a junction has a stop line. Where the
    /// junction has no open crosswalk (`Pedestrians::cores`) the rider's is
    /// the edge of its core: it waits there, never inside, for its light
    /// (where it has signals: riders rode through its reds before), for room
    /// past the junction (don't block the box, as at a crosswalk), and for a
    /// stop ahead that would leave it standing inside (the next junction's
    /// stop line within this one's core: DC2's (159,155), 50k rider-minutes
    /// inside it over two days, waiting at a stop line 12 m from its
    /// middle). The stop, if nearer than `nearest` (the stop found so far).
    ///
    /// [third fix pass] So too where a junction has crosswalks but none over
    /// the arm the rider comes in on: no stop line there before, and riders
    /// rode in on DC2 node 391's crosswalk-less arm and stood inside it
    /// (13k rider-minutes in two days).
    fn core_stop(&mut self, look: &Look, r: &mut Rider, nearest: Option<f32>, feet: &mut Feet) -> Option<Stop> {
        let Look { pos, dir, reach, rest, .. } = *look;
        let end = pos + dir * reach;
        let mut best: Option<Stop> = None;
        for (n, centre, radius, bare) in self.cores_near(pos.min(end), pos.max(end)) {
            let rel = centre - pos;
            if rel.length() < radius - 0.3 {
                continue;
            }
            // With crosswalks, only riding in on an arm with none, from
            // outside its box (a crosswalk is the stop line on the others).
            let arm = self.arm_ridden_in(n, pos, dir);
            if !bare && (arm.is_none_or(|a| self.arm_crosswalk(n, a)) || self.junction_box(n).is_some_and(|(c, rb)| pos.distance(c) < rb)) {
                continue;
            }
            // [fourth fix pass] Only a ride into it along one of its own
            // streets. A core is drawn as a circle of its widest street's
            // half width; a ride on the next junction's arm cuts through the
            // circle of a wide one without entering it, and was held at its
            // edge for a stop of the next junction's (with no room ever:
            // `held`) until the last resort let it go: DC2's (159,155) and
            // node 391, 745 last resorts in two days.
            if arm.is_none() {
                continue;
            }
            // Where the ride meets the core's edge.
            let b = rel.dot(dir);
            let off2 = rel.length_squared() - b * b;
            if off2 >= radius * radius {
                continue;
            }
            let t_in = b - (radius * radius - off2).sqrt();
            if !(0.0..=reach).contains(&t_in) {
                continue;
            }
            let at = (t_in - STOP_SHORT).max(0.0);
            if nearest.is_some_and(|x| x <= at) || best.as_ref().is_some_and(|x| x.at <= at) {
                continue;
            }
            let key = core_stop_key(n);
            let waited = self.line_wait(r, key);
            // Its light, riding into it along one of its streets (on its
            // carriageway), where it has signals.
            let signal = arm.and_then(|a| self.arm_signal(n, a).filter(|&(k, ap)| !self.approach_unlit(k, ap)).map(|s| (a, s)));
            if let Some((_, at)) = signal {
                feet.bike_calls.insert(look.id, at);
            }
            let stop = match signal {
                Some((arm, (k, ap))) if !self.approach_green(k, ap) => (!self.at_red(look, r, key, n, None, arm, t_in, at, feet)).then_some(WaitWhy::CoreRed),
                _ => {
                    // No room past it (with any stop the ride would make on
                    // the way through: `way_through_stop`), or a stop already
                    // found ahead that would stand inside it: waited for as
                    // for room, so the safety nets bound it (with no limit
                    // before, riders stood 2-3 hours at DC2's (159,155)).
                    let held = nearest.is_some_and(|x| (pos + dir * x).distance(centre) < radius);
                    (!self.room_past_junction(look.id, r, n, pos, t_in, at, rest, waited, held, feet)).then_some(WaitWhy::CoreRoom)
                }
            };
            if let Some(why) = stop {
                best = Some(Stop { at, cr: key, side: 0.0, box_cols: 0, why });
            }
        }
        best
    }

    /// [r29-cycling] Would a rider riding on along `pts` (the way through a
    /// junction, out over its way out's crosswalk) have to stop on it: at a
    /// crosswalk with someone on foot in the rider's line, or at the red of a
    /// crosswalk into another junction? Read only (no claims): part of the
    /// room check (`far_side_room`), so the rider waits at its own line.
    /// [third fix pass] Its own hold (with no limit) before, checked apart
    /// from the room check: no wait or safety net ever ended it.
    fn way_through_stop(&self, id: CitizenId, node: NodeId, pts: &[Vec2]) -> bool {
        let pad = Vec2::splat(3.5);
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let d = (b - a).normalize_or_zero();
            for cr in self.peds.cross_grid.in_box(a.min(b) - pad, a.max(b) + pad) {
                let Some(c) = self.walk.crossings.get(cr as usize) else { continue };
                if c.kind == CrossingKind::Jay || c.closed || self.roads.segments.len() <= c.segment.0 as usize {
                    continue;
                }
                let (s0, s1) = self.roads.segment_points(c.segment);
                if d.dot((s1 - s0).normalize_or_zero()).abs() < ALONG {
                    continue;
                }
                let (ca, cb) = (self.walk.nodes[c.a as usize].pos, self.walk.nodes[c.b as usize].pos);
                let Some(t) = ray_hits(a, d, 1.0, ca, cb).filter(|&t| t >= 0.0) else { continue };
                if self.crossing_in_path(cr, id, a + d * t) {
                    return true;
                }
                let entering = c.node.is_some_and(|m| m != node && self.roads.nodes.len() > m.0 as usize && (self.roads.node(m).pos - c.mid).dot(d) > 0.0);
                if let Some((k, ap)) = self.peds.crossings.get(cr as usize).and_then(|i| i.signal) {
                    if entering && !self.approach_unlit(k as usize, ap as usize) && !self.approach_green(k as usize, ap as usize) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// [third fix pass] Is the light red for a ride into junction `b` at `p`
    /// heading `d` (its crosswalk's light, or with no crosswalk its arm's)?
    /// For the junctions whose boxes touch the one a rider is about to enter
    /// (a compound junction, `far_side_room`): DC2's node 391 and (159,155),
    /// 21 m apart, whose boxes overlap. Read only through crosswalks, the
    /// light of (159,155) (which has none) was never seen from 391, and
    /// riders who rode into 391 on its green stood inside it at (159,155)'s
    /// red: 10.4k rider-minutes in two days.
    fn red_into(&self, b: NodeId, p: Vec2, d: Vec2) -> bool {
        if self.roads.nodes.len() <= b.0 as usize {
            return false;
        }
        let light = match self.junction_signal_towards(b, p - self.roads.node(b).pos) {
            Some((_, k, ap)) => Some((k, ap)),
            None if self.is_bare(b) => self.arm_ridden_in(b, p, d).and_then(|a| self.arm_signal(b, a)),
            None => None,
        };
        light.is_some_and(|(k, ap)| !self.approach_unlit(k, ap) && !self.approach_green(k, ap))
    }

    /// [r29-cycling] The street of junction `n` a rider at `pos` heading
    /// `dir` rides in on: one coming toward the junction along the rider's
    /// line (within about 45 degrees), with the rider on its carriageway.
    fn arm_ridden_in(&self, n: NodeId, pos: Vec2, dir: Vec2) -> Option<SegmentId> {
        let centre = self.roads.node(n).pos;
        self.roads
            .neighbors(n)
            .filter(|&(_, s)| self.roads.segment(s).is_street())
            .filter_map(|(o, s)| {
                let away = (self.roads.node(o).pos - centre).normalize_or_zero();
                let along = away.dot(-dir);
                let (s0, s1) = self.roads.segment_points(s);
                let on = crate::geom::project_on_segment(pos, s0, s1).1.distance(pos) < self.roads.segment(s).half_width() + 1.0;
                (along > ALONG && on).then_some((s, along))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    }

    /// [r29-cycling] The light over street `arm`'s way into junction `n`
    /// (intersection, approach), where the junction has signals.
    fn arm_signal(&self, n: NodeId, arm: SegmentId) -> Option<(usize, usize)> {
        let k = *self.traffic.net.node_intersection.get(n.0 as usize)?;
        let inter = self.traffic.net.intersections.get(k)?;
        if !inter.signalized || inter.phases.is_empty() {
            return None;
        }
        Some((k, inter.arms.iter().position(|&s| s == arm)?))
    }

    /// [r29-cycling] Every junction core (`Pedestrians::cores`) that may
    /// reach into the box `lo..hi`, with whether it is bare (no open
    /// crosswalk).
    fn cores_near(&self, lo: Vec2, hi: Vec2) -> Vec<(NodeId, Vec2, f32, bool)> {
        let cores = &self.peds.cores;
        if cores.is_empty() {
            return Vec::new();
        }
        let cell = |p: Vec2| ((p.x / CORE_CELL).floor() as i32, (p.y / CORE_CELL).floor() as i32);
        let ((x0, y0), (x1, y1)) = (cell(lo - Vec2::splat(CORE_REACH)), cell(hi + Vec2::splat(CORE_REACH)));
        let mut out = Vec::new();
        for x in x0..=x1 {
            for y in y0..=y1 {
                for &i in self.peds.core_grid.get(&(x, y)).into_iter().flatten() {
                    let (n, c, r, bare) = cores[i as usize];
                    if c.clamp(lo, hi).distance(c) < r {
                        out.push((n, c, r, bare));
                    }
                }
            }
        }
        out
    }

    /// [third fix pass] Has junction `n` an open crosswalk over its arm
    /// `arm` (a stop line for the riders coming in on it)?
    fn arm_crosswalk(&self, n: NodeId, arm: SegmentId) -> bool {
        let at = self.roads.node(n).pos;
        let reach = Vec2::splat(30.0);
        self.peds.cross_grid.in_box(at - reach, at + reach).into_iter().any(|k| self.walk.crossings.get(k as usize).is_some_and(|c| c.node == Some(n) && c.segment == arm && !c.closed && c.kind != CrossingKind::Jay))
    }

    /// [r29-cycling] Has junction `n` no open crosswalk (its box is its core)?
    fn is_bare(&self, n: NodeId) -> bool {
        self.kept_box(n).is_some_and(|b| b.3)
    }

    /// [r45-crowd] What is kept of junction `n`'s box (`Pedestrians::boxes`).
    fn kept_box(&self, n: NodeId) -> Option<(NodeId, Vec2, f32, bool)> {
        let boxes = &self.peds.boxes;
        boxes.binary_search_by_key(&n.0, |b| b.0.0).ok().map(|k| boxes[k])
    }

    /// [r29-cycling] Rebuild `Pedestrians::cores` (with the crossings, when
    /// the walk graph or lane network changed), and forget the waits keyed
    /// by node: after a road edit the ids may name other junctions.
    pub(super) fn refresh_cores(&mut self) {
        let lit: std::collections::HashSet<u32> = self.walk.crossings.iter().filter(|c| c.kind == CrossingKind::Junction && !c.closed).filter_map(|c| c.node.map(|n| n.0)).collect();
        let roads = &self.roads;
        let cores: Vec<(NodeId, Vec2, f32, bool)> = (0..roads.nodes.len() as u32)
            .map(NodeId)
            .filter(|&n| roads.street_degree(n) >= 3 && !roads.streets_at(n).any(|s| roads.segment(s).ring))
            .map(|n| (n, roads.node(n).pos, roads.streets_at(n).map(|s| roads.segment(s).half_width()).fold(0.0f32, f32::max), !lit.contains(&n.0)))
            .collect();
        let mut grid: crate::hash::FastMap<(i32, i32), Vec<u32>> = Default::default();
        for (i, (_, c, _, _)) in cores.iter().enumerate() {
            grid.entry(((c.x / CORE_CELL).floor() as i32, (c.y / CORE_CELL).floor() as i32)).or_default().push(i as u32);
        }
        // [r45-crowd] The junctions' boxes (`junction_box`).
        let mut boxes: BTreeMap<u32, (NodeId, Vec2, f32, bool)> = cores.iter().filter(|c| c.3).map(|&c| (c.0.0, c)).collect();
        for c in self.walk.crossings.iter().filter(|c| c.kind == CrossingKind::Junction && !c.closed) {
            let Some(n) = c.node.filter(|n| (n.0 as usize) < roads.nodes.len()) else { continue };
            let (at, a, b) = (roads.node(n).pos, self.walk.nodes[c.a as usize].pos, self.walk.nodes[c.b as usize].pos);
            if (a.min(b) - at).max(at - a.max(b)).max_element() <= 30.0 {
                let e = boxes.entry(n.0).or_insert((n, at, f32::MAX, false));
                e.2 = e.2.min(c.mid.distance(at) - CROSSWALK_HALF);
            }
        }
        self.peds.boxes = boxes.into_values().collect();
        self.peds.box_grid = crate::geom::Grid::new(16.0, self.peds.boxes.iter().map(|&(_, at, r, _)| (at - Vec2::splat(r), at + Vec2::splat(r))));
        self.peds.cores = cores;
        self.peds.core_grid = grid;
        for r in self.peds.riders.values_mut() {
            r.box_wait = None;
            if r.waiting.is_some_and(|w| w.0 & RIDER_CORE_STOP != 0) {
                r.waiting = None;
            }
        }
        // [fourth fix pass] Keyed by node: kept while the roads are the
        // ones they were gathered on (a walk graph change, a load), else gone.
        if self.peds.junction_wait_roads != self.roads.version {
            self.peds.junction_wait.clear();
            self.peds.box_nets_by_node.clear();
            self.peds.junction_wait_roads = self.roads.version;
        }
    }

    /// [third fix pass] A ride's way over the streets from `from` to `to`,
    /// as a rider who knows the city takes it: `RoadNetwork::bike_path`, with
    /// each junction's recent waits beyond a light cycle counted as so much
    /// more riding (`junction_delay_m`). Riders wait at the lights and give
    /// way at full junctions now (don't block the box); where the same
    /// junction holds them for several cycles day after day, the city's
    /// riders find the way round it, as they do in Berlin and Montreal.
    pub(in crate::world) fn bike_route(&self, from: NodeId, to: NodeId) -> Option<Vec<NodeId>> {
        if self.peds.junction_wait.is_empty() {
            return self.roads.bike_path(from, to);
        }
        self.roads.bike_path_with(from, to, |n| self.junction_delay_m(n))
    }

    /// [third fix pass] Metres of riding a stop at junction `n` is worth now
    /// to a rider choosing its route (0 for one that keeps nobody longer
    /// than a light cycle).
    fn junction_delay_m(&self, n: NodeId) -> f32 {
        let Some(&(wait, at)) = self.peds.junction_wait.get(&n.0) else { return 0.0 };
        let faded = wait * 0.5f32.powf(self.clock.tick.saturating_sub(at) as f32 / JAM_HALF_LIFE_TICKS);
        (faded - JAM_FREE_TICKS).max(0.0) * self.config.bike_speed
    }

    /// [third fix pass] A rider that lost `ticks` at stop `key` (standing
    /// in its queue and at the stop; [r45-crowd] and moving up in the queue,
    /// `Rider::lost`) rides on: the junction's smoothed wait
    /// (`Pedestrians::junction_wait`).
    fn note_junction_wait(&mut self, key: u32, ticks: f32) {
        let Some(n) = self.stop_node(key) else { return };
        let tick = self.clock.tick;
        let e = self.peds.junction_wait.entry(n.0).or_insert((ticks, tick));
        let faded = e.0 * 0.5f32.powf(tick.saturating_sub(e.1) as f32 / JAM_HALF_LIFE_TICKS);
        *e = (faded + (ticks - faded) * JAM_SMOOTH, tick);
    }

    /// [r27-crossings] `rider_stop`'s two-stage left turn: the stop in the
    /// turn box, nearer than `nearest` (the stop found so far), if any.
    fn turn_box_stop(&self, look: &Look, r: &mut Rider, from: Vec2, nearest: Option<f32>, feet: &mut Feet) -> Option<Stop> {
        let Look { id, pos, dir, reach, rest, .. } = *look;
        let tick = self.clock.tick;
        // Wait in the turn box for the way out's green (the only light that
        // stops a rider inside a junction, out of the way of the riders
        // going straight on).
        let (&v, &next) = (rest.first()?, rest.get(1)?);
        let to_v = (v - pos).dot(dir);
        if !(-0.1..=reach + 0.1).contains(&to_v) {
            return None;
        }
        let (cr, k, ap) = self.turn_box(from, v, next).filter(|&(_, k, ap)| !self.approach_green(k, ap))?;
        let since = match r.waiting {
            Some((c, t)) if c == cr => t,
            _ => tick,
        };
        // Not for good: a light that never comes round (a phase skipped
        // for want of calls) lets it go on. [r29-cycling] The wait is the
        // turn box's only when it is the stop: taken while the rider still
        // waited at the way in's red, the two lights' waits restarted each
        // other every tick and no patience ever ran out.
        let at = (to_v - 0.05).max(0.0);
        if tick.saturating_sub(since) < TURN_BOX_PATIENCE_TICKS && nearest.is_none_or(|b| at < b) {
            // The way out's detector loop sees it (`Feet::bike_calls`).
            feet.bike_calls.insert(id, (k, ap));
            return Some(Stop { at, cr, side: 0.0, box_cols: 0, why: WaitWhy::TurnBox });
        }
        None
    }

    /// [r29-cycling] The junction and approach whose arm crosswalk `cr`
    /// crosses (`Intersection::connectors` count approaches the same way),
    /// signals or not.
    pub(super) fn crossing_approach(&self, cr: u32) -> Option<(usize, usize)> {
        let c = self.walk.crossings.get(cr as usize)?;
        let n = c.node?;
        let k = *self.traffic.net.node_intersection.get(n.0 as usize)?;
        let inter = self.traffic.net.intersections.get(k)?;
        if self.roads.nodes.len() <= n.0 as usize {
            return None;
        }
        let ap = self.roads.node(n).segments.iter().copied().filter(|&s| self.roads.segment(s).alive && self.roads.segment(s).is_street()).position(|s| s == c.segment)?;
        (ap < inter.approaches).then_some((k, ap))
    }

    /// [r29-cycling] The way a ride over junction `n` leaves it: from the
    /// junction's middle toward the first point of the ride (`rest`) past
    /// its nearest approach to the middle and clear of the junction.
    fn ride_exit(&self, n: NodeId, rest: &[Vec2]) -> Option<Vec2> {
        let centre = self.roads.node(n).pos;
        let clear = self.junction_box(n).map_or(8.0, |(_, r)| r) + 2.0 * CROSSWALK_HALF + 1.0;
        let mut along = 0.0;
        let mut closest = (0, f32::INFINITY);
        for (i, p) in rest.iter().enumerate() {
            if i > 0 {
                along += rest[i - 1].distance(*p);
            }
            if along > BOX_LOOK_M {
                break;
            }
            let d = p.distance(centre);
            if d < closest.1 {
                closest = (i, d);
            }
        }
        rest[closest.0..].iter().find(|p| p.distance(centre) > clear).map(|p| (*p - centre).normalize_or_zero())
    }

    /// [r29-cycling] Bike rules at a red: may the rider at `pos` heading
    /// `dir`, `t` metres short of its way into junction `n` (over crosswalk
    /// `cr`, if there is one) go on at the red as a give-way? Only a right
    /// turn, or straight on at the top of a T (no street comes in from the
    /// right): moves that cross no stream of traffic. `None`: not such a
    /// move. Else whether it is allowed here and whether the way is clear.
    ///
    /// Allowed by default (Harvey: "they usually always right turn on red");
    /// not under Montreal's rule (`Policies::no_bike_turn_on_red`), not at a
    /// junction the player signed against it (`JunctionSettings::
    /// no_bike_turn_on_red`), never onto a street whose traffic all comes
    /// toward the junction. Clear: nobody on foot on (or stepping onto)
    /// either crosswalk the turn rides over, and `RED_GIVE_WAY_GAP_S` before
    /// traffic reaches the way out (over its crosswalk, or where its lanes
    /// leave the junction when it has none).
    #[allow(clippy::too_many_arguments)]
    fn red_give_way(&self, id: CitizenId, n: NodeId, cr: Option<u32>, pos: Vec2, dir: Vec2, t: f32, rest: &[Vec2]) -> Option<GiveWay> {
        let e = self.ride_exit(n, rest)?;
        let right = Vec2::new(-dir.y, dir.x);
        let centre = self.roads.node(n).pos;
        // Streets out of the junction other than the one ridden in on.
        let arms: Vec<(SegmentId, Vec2)> = self
            .roads
            .neighbors(n)
            .filter(|&(_, sid)| self.roads.segment(sid).is_street())
            .map(|(o, sid)| (sid, (self.roads.node(o).pos - centre).normalize_or_zero()))
            .filter(|&(_, a)| a.dot(-dir) < 0.9)
            .collect();
        let turning_right = e.dot(right) > 0.7;
        let t_top = e.dot(dir) > 0.8 && !arms.iter().any(|&(_, a)| a.dot(right) > 0.6);
        if !turning_right && !t_top {
            return None;
        }
        let by_story = !self.districts.story_at(centre).is_some_and(|d| d.policies.no_bike_turn_on_red);
        let signed = self.traffic.junction_rule(centre).is_some_and(|j| j.no_bike_turn_on_red);
        // The way out: its crosswalk and the street.
        let (out_seg, _) = arms.iter().copied().max_by(|a, b| a.1.dot(e).total_cmp(&b.1.dot(e)))?;
        let s = self.roads.segment(out_seg);
        let leaving = if s.a == n { s.lanes_fwd } else { s.lanes_bwd };
        let lawful = by_story && !signed && leaving > 0;
        // Walkers on the crosswalk ridden over: anyone out on it, or
        // stepping onto it where the rider meets it.
        let meet = pos + dir * t;
        let on_foot = |k: u32, near: Option<Vec2>| {
            let occ = &self.peds.occupants;
            let from = occ.partition_point(|x| x.0 < k);
            occ[from..].iter().take_while(|x| x.0 == k).any(|x| {
                x.1 != id
                    && self.citizens.get(x.1).is_some_and(|p| p.mode == TravelMode::Walk)
                    && (self.peds.walkers.get(&x.1).is_some_and(|w| w.crossing.is_some_and(|(c, _)| c == k)) || near.is_none_or(|at| self.citizens[x.1].pos.distance(at) < RED_GIVE_WAY_WALKER_M))
            })
        };
        let mut clear = cr.is_none_or(|cr| !on_foot(cr, Some(meet)));
        if clear {
            let reach = Vec2::splat(30.0);
            let out_cr = self.peds.cross_grid.in_box(centre - reach, centre + reach).into_iter().find(|&k| self.walk.crossings.get(k as usize).is_some_and(|c| c.node == Some(n) && c.segment == out_seg && !c.closed && c.kind != CrossingKind::Jay));
            // Traffic coming to the way out (through the junction): over its
            // crosswalk, or where its lanes leave the junction.
            let lanes: Vec<(crate::traffic::LaneId, f32)> = match out_cr.and_then(|k| self.peds.crossings.get(k as usize)) {
                Some(info) => info.lanes.clone(),
                None => self.traffic.net.segment_lanes.get(&out_seg).map(|ls| ls.iter().map(|&l| (l, 0.0)).collect()).unwrap_or_default(),
            };
            let gap = lanes
                .iter()
                .filter(|&&(l, _)| self.traffic.net.lanes.get(l as usize).is_some_and(|l| l.end_node != n))
                .map(|&(l, sx)| self.traffic.time_to_crossing(l, sx, CROSSWALK_HALF * 2.0 + 0.6))
                .fold(f32::INFINITY, f32::min);
            clear = gap >= RED_GIVE_WAY_GAP_S && out_cr.is_none_or(|k| !on_foot(k, None));
        }
        Some(GiveWay { lawful, clear })
    }

    /// [r27-crossings] Don't block the box: is there room for this rider
    /// past the junction it is about to enter (the crosswalk it meets
    /// `enter_m` metres on is its way in)? Room is the far side's crosswalk
    /// and a bike's length beyond it with no rider standing there in the
    /// rider's place abreast; with only the other place free, the rider
    /// filters into that one (`Rider::lane`). Read along the ride itself
    /// (`rest`), so a turn looks down the street it turns into.
    ///
    /// [r29-cycling] `waited`: ticks the rider has stood at its line for
    /// it. Only gridlock lets it in without room (`BOX_RING_TICKS`).
    /// [third fix pass] `held`: a stop already found ahead would stand
    /// inside the junction; no room, but bounded as any wait for room.
    #[allow(clippy::too_many_arguments)]
    fn room_past_junction(&self, id: CitizenId, r: &mut Rider, node: NodeId, pos: Vec2, enter_m: f32, line_m: f32, rest: &[Vec2], waited: u64, held: bool, feet: &mut Feet) -> bool {
        if rest.is_empty() || feet.bikes.len() == 0 {
            return true;
        }
        let Some((centre, radius)) = self.junction_box(node) else { return true };
        // A two-stage left turn here: room is a free place in the turn box;
        // else the far side.
        let (mut room, turn_box) = match self.turn_box_room(id, pos, centre, radius, rest, feet) {
            Some(room) => (room, true),
            None => match self.far_side_room(id, node, pos, enter_m, rest, feet) {
                Some(room) => (room, false),
                None if held => (Room { out: rest.last().map_or(Vec2::X, |p| *p - centre), spots: [0; 2], since: [0; 2] }, false),
                None => return true,
            },
        };
        if held {
            room.spots = [0; 2];
        }
        let tick = self.clock.tick;
        let exit = self.exit_arm(node, room.out) | if turn_box { 0x80 } else { 0 };
        let key = (node.0, exit);
        // [r29 box fairness] Its place now (`box_rank`), kept for the next
        // tick's waiters (`Rider::box_rank`); a waiter goes by the place it
        // had among them at the start of this one.
        let fresh = box_rank(line_m, r.waiting.map_or(tick, |w| w.1));
        let (waiter, rank) = match feet.box_rank.get(&id) {
            Some(&(k, rank)) if k == key => (true, rank),
            _ => (false, fresh),
        };
        if Self::claim_room(feet, key, room.spots, r, self.rider_slot(id), rank, waiter) {
            return true;
        }
        r.box_rank = fresh;
        // [r29-cycling] Gridlock: the rider has waited `BOX_RING_TICKS` and
        // the far side (or the turn box) has stood as long in every place
        // abreast (no light keeps a queue that long: a ring of queues each
        // waiting for the next). Someone must go in for any of them to move.
        // The turn box as much as the far side: it held a rider at its line
        // for good when it never emptied.
        let stuck = (0..2).all(|s| room.spots[s] > 0 || (room.since[s] > 0 && tick.saturating_sub(room.since[s]) >= BOX_RING_TICKS));
        if (waited >= BOX_RING_TICKS && stuck) || waited >= BOX_STARVE_TICKS {
            // Counted (`Pedestrians::box_ring_total`, `box_starve_total`):
            // a safety net, never the rule.
            feet.box_nets.push((id, waited < BOX_STARVE_TICKS, node.0));
            r.box_wait = None;
            return true;
        }
        false
    }

    /// [r29-cycling] Which of junction `n`'s streets (its index among the
    /// node's segments) a way out lying `out` from its middle leaves by:
    /// the key riders waiting for room there share (`claim_room`). Keyed by
    /// the bearing of where each ride left the box, riders from two arms
    /// into one street got two keys, and those from the arm with the green
    /// took every place that opened while the others, waiting, never did
    /// (the big city's (745,680): 25 riders waiting up to 4 1/2 hours).
    fn exit_arm(&self, n: NodeId, out: Vec2) -> u8 {
        let centre = self.roads.node(n).pos;
        let d = out.normalize_or_zero();
        self.roads
            .node(n)
            .segments
            .iter()
            .enumerate()
            .filter(|&(_, &s)| self.roads.segment(s).alive)
            .map(|(i, &s)| {
                let sg = self.roads.segment(s);
                let o = if sg.a == n { sg.b } else { sg.a };
                (i, (self.roads.node(o).pos - centre).normalize_or_zero().dot(d))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0x7f, |x| x.0.min(0x7e) as u8)
    }

    /// [r29-cycling] Room in the turn box, if the ride turns left in two
    /// stages at the junction whose box is `centre`, `radius`: a free place
    /// in it (a rider standing on its spot in that place abreast takes it).
    fn turn_box_room(&self, id: CitizenId, pos: Vec2, centre: Vec2, radius: f32, rest: &[Vec2], feet: &Feet) -> Option<Room> {
        // A turn box lies in the junction's corner, a little out past its
        // box (`turn_box`).
        let reach = radius + TURN_BOX_REACH_M;
        let mut prev = pos;
        for w in rest.windows(2) {
            if w[0].distance(centre) >= reach {
                if prev.distance(centre) < reach {
                    return None;
                }
                prev = w[0];
                continue;
            }
            if self.turn_box(prev, w[0], w[1]).is_some() {
                // [r29-cycling] Riders wait in it in a line back from its
                // spot along the way in, up to `TURN_BOX_ROWS` in each place
                // abreast while they stand in its corner. Holding one
                // in each, it let a busy approach turn left at two riders a
                // light cycle, and the queue behind grew for good (DC2's
                // (314,-290): riders waited 40 game hours).
                let d = (w[0] - prev).normalize_or_zero();
                let back = (0..TURN_BOX_ROWS).take_while(|&k| (w[0] - d * (k as f32 * FOLLOW_GAP)).distance(centre) < reach).count().max(1) as f32 * FOLLOW_GAP;
                let mut room = Room { out: w[0] - centre, spots: [(back / FOLLOW_GAP) as u16; 2], since: [0; 2] };
                for snap in self.bikes_in(w[0] - Vec2::splat(back + 1.0), w[0] + Vec2::splat(back + 1.0), feet) {
                    let rel = snap.pos - w[0];
                    if snap.id != id && snap.level.abs() <= ON_WALKWAY && snap.moved.length() <= 0.05 && rel.perp_dot(d).abs() <= FOLLOW_LANE + 0.3 && (-back..=1.0).contains(&rel.dot(d)) {
                        let s = self.rider_slot(snap.id) as usize;
                        room.spots[s] = room.spots[s].saturating_sub(1);
                        room.since[s] = room.since[s].max(self.peds.riders.get(&snap.id).map_or(0, |o| o.stood_since));
                    }
                }
                return Some(room);
            }
            prev = w[0];
        }
        None
    }

    /// [r27-crossings] Room past junction `node` (`room_past_junction`), on
    /// the stretch past its box, as far as `LANDING_LOOK_M` (`None`: the ride
    /// does not cross the box or leaves nothing to look at: room).
    /// [r29-cycling] Out of every junction's box: where the next junction is
    /// close, its stop line can lie inside this one's box (DC2's (-33,-565),
    /// 16.5 m out, the next junction 28 m on), and riders who rode in to
    /// wait there stood in this junction.
    #[allow(clippy::too_many_arguments)]
    fn far_side_room(&self, id: CitizenId, node: NodeId, pos: Vec2, enter_m: f32, rest: &[Vec2], feet: &Feet) -> Option<Room> {
        let (centre, radius) = self.junction_box(node)?;
        let pts = ride_points(pos, enter_m, rest);
        let first_in = pts.iter().position(|&p| p.distance(centre) < radius - 0.3)?;
        let (lo, hi) = pts.iter().fold((pts[first_in], pts[first_in]), |(a, b), p| (a.min(*p), b.max(*p)));
        let boxes = self.junction_boxes_near(lo, hi);
        let box_of = |p: Vec2| boxes.iter().find(|b| p.distance(b.1) < b.2 - 0.3);
        let out = pts[first_in..].iter().position(|&p| box_of(p).is_none())? + first_in;
        // Through another junction on the way out (its box touches this
        // one's: a compound junction, one box to a rider): in only on its
        // green too, with or without a crosswalk there (`red_into`), else
        // the rider would stand at its line, inside this one. [third fix
        // pass] And no stop on the way through and out over the last way
        // out's crosswalk (`way_through_stop`).
        let none = Room { out: pts[out] - centre, spots: [0; 2], since: [0; 2] };
        let mut through: Vec<NodeId> = Vec::new();
        for k in first_in..out {
            let p = pts[k];
            let Some(&(b, _, _)) = box_of(p) else { continue };
            if b == node || through.contains(&b) {
                continue;
            }
            through.push(b);
            if self.red_into(b, p, pts[(k + 1).min(pts.len() - 1)] - pts[k.saturating_sub(1)]) {
                return Some(none);
            }
        }
        let past = (out + (2.0 * CROSSWALK_HALF + 1.0) as usize).min(pts.len());
        if self.way_through_stop(id, node, &pts[first_in.saturating_sub(1)..past]) {
            return Some(none);
        }
        let stretch = &pts[out..(out + LANDING_LOOK_M as usize).min(pts.len())];
        if stretch.is_empty() {
            return None;
        }
        // Riders standing on the way through (inside the boxes, between the
        // junctions): no room in their place abreast. [r29-cycling] Inside:
        // riders waiting at the edge of a core with no crosswalk (a metre
        // short of it, `core_stop`) were within a place's width of the way
        // through, and every one of them counted the others as standing in
        // the junction: none ever had room (DC2's (-198,-469): 88 waiting).
        let mut blocked = [false; 2];
        let mut blocked_since = [0u64; 2];
        let mut inside = [0u16; 2];
        if out > first_in {
            let span = &pts[first_in..out];
            for snap in self.bikes_in(lo, hi, feet) {
                let stands = snap.moved.length() <= STAND_INCH_M;
                let on_the_way = !stands || snap.place == 0;
                if snap.id != id && snap.level.abs() <= ON_WALKWAY && box_of(snap.pos).is_some() && span.windows(2).any(|z| z[0].distance(snap.pos) <= FOLLOW_LANE + 0.3 && self.rides_our_way(snap.id, z[1] - z[0])) {
                    let s = self.rider_slot(snap.id) as usize;
                    if on_the_way {
                        inside[s] += 1;
                        continue;
                    }
                    blocked[s] = true;
                    blocked_since[s] = blocked_since[s].max(self.peds.riders.get(&snap.id).map_or(0, |o| o.stood_since));
                }
            }
        }
        // How far along it each place abreast is clear of riders standing
        // there (a queue reaching back), metres; and the riders still
        // moving in it, short of that, who will stand at its tail.
        let mut free = [f32::INFINITY; 2];
        // The tick the nearest rider standing there came to a stand.
        let mut free_since = [0u64; 2];
        let mut moving: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        let (lo, hi) = stretch.iter().fold((stretch[0], stretch[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        for snap in self.bikes_in(lo, hi, feet) {
            if snap.id == id || snap.level.abs() > ON_WALKWAY {
                continue;
            }
            let on = stretch.iter().position(|z| z.distance(snap.pos) <= FOLLOW_LANE + 0.3);
            // [r29-cycling] Only riders going our way: one waiting at the
            // kerb to cross the street as a walker stands on the shoulder
            // line too, and held a demo junction's riders at their lines
            // for hours.
            let way = |k: usize| stretch[(k + 1).min(stretch.len() - 1)] - stretch[k.saturating_sub(1).min(k)];
            if let Some(k) = on.filter(|&k| self.rides_our_way(snap.id, way(k))) {
                let s = self.rider_slot(snap.id) as usize;
                // [r29-cycling] Inching up a queue is standing in it:
                // counted as moving, a slow queue reaching back looked like
                // an empty street and riders rode in.
                if snap.moved.length() > STAND_INCH_M {
                    moving[s].push(k as f32);
                } else if (k as f32) < free[s] {
                    free[s] = k as f32;
                    free_since[s] = self.peds.riders.get(&snap.id).map_or(0, |o| o.stood_since);
                }
            }
        }
        // [r45-crowd] Beside parked cars there is one place abreast, whoever
        // stands or rides in it.
        let single = stretch.len() > 3 && self.beside_parked_cars(stretch[stretch.len() - 4], stretch[stretch.len() - 1]).is_some();
        if single {
            let [left, right] = &mut moving;
            right.append(left);
            blocked = [true, blocked[0] || blocked[1]];
            blocked_since = [blocked_since[0].max(blocked_since[1]); 2];
            if free[0] < free[1] {
                (free[1], free_since[1]) = (free[0], free_since[0]);
            }
            if !blocked[1] {
                blocked_since[0] = free_since[1];
            }
        }
        // Room to stand clear past the far crosswalk, a bike's length
        // behind the last one standing: so many riders may go in now.
        let need = 2.0 * CROSSWALK_HALF + FOLLOW_GAP;
        let spots: [u16; 2] = std::array::from_fn(|s| {
            if blocked[s] {
                return 0;
            }
            let f = free[s];
            if f.is_infinite() {
                return u16::MAX;
            }
            let ahead = moving[s].iter().filter(|&&k| k < f).count() as u16 + inside[s] + if single { inside[1 - s] } else { 0 };
            if f >= need { (1 + ((f - need) / FOLLOW_GAP) as u16).saturating_sub(ahead) } else { 0 }
        });
        let since = std::array::from_fn(|s| if blocked[s] { blocked_since[s] } else { free_since[s] });
        Some(Room { out: stretch[0] - centre, spots, since })
    }

    /// The riders (as at the start of the tick) in the `BIKE_CELL`s over
    /// the box `lo..hi`.
    fn bikes_in<'f>(&self, lo: Vec2, hi: Vec2, feet: &'f Feet) -> impl Iterator<Item = &'f super::pedestrians::BikeSnap> {
        let ((x0, y0), (x1, y1)) = (super::pedestrians::bike_cell(lo), super::pedestrians::bike_cell(hi));
        (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y))).flat_map(move |k| feet.bikes_at(k))
    }

    /// [r29-cycling] Does rider `o` face along `way` (within about 60
    /// degrees)?
    fn rides_our_way(&self, o: CitizenId, way: Vec2) -> bool {
        self.citizens.get(o).is_some_and(|c| Vec2::from_angle(c.heading).dot(way.normalize_or_zero()) > 0.5)
    }

    /// [r27-crossings] Take one of `spots` places (by place abreast) past
    /// junction `node` on way out `exit` (`exit_arm`; its turn box with the
    /// top bit), counting
    /// the riders who took one earlier this tick (`Feet::box_claims`: they
    /// all saw the same riders standing at the start of the tick, and a
    /// column of them rode in together and stood inside). The rider's own
    /// place abreast first, else the other one, which it filters into
    /// (`Rider::lane`).
    ///
    /// [r29-cycling] Riders already waiting at their line for this way out
    /// (`Feet::box_waiters`) and nearer the junction go first (`rank`,
    /// `box_rank`): one who comes up later, behind them, takes a place only
    /// if there are more than they need. Served in the order the riders
    /// happen to ride in, the same few lost every time and waited hours; by
    /// how long each had waited alone, the riders at the back of a queue
    /// took the places and could not use them (DC2's (-128,-615): 138
    /// riders waiting for room with 13 places free). A rider that gets none
    /// waits for it (`Rider::box_wait`).
    fn claim_room(feet: &mut Feet, key: (u32, u8), spots: [u16; 2], r: &mut Rider, my_slot: u8, rank: u64, waiter: bool) -> bool {
        let (node, exit) = key;
        let (waiting, gone) = feet.box_waiters.get(&key).map_or((0, 0), |(v, g)| (v.partition_point(|&s| s < rank) as u16, *g));
        let ahead = waiting.saturating_sub(gone);
        for slot in [my_slot, my_slot ^ 1] {
            let taken = feet.box_claims.entry((node, exit, slot)).or_insert(0);
            if taken.saturating_add(ahead) < spots[slot as usize] {
                *taken += 1;
                if slot != my_slot {
                    r.lane ^= 1;
                }
                if waiter {
                    feet.box_waiters.entry(key).or_default().1 += 1;
                }
                r.box_wait = None;
                return true;
            }
        }
        r.box_wait = Some(key);
        false
    }

    /// [r27-crossings] Where a rider at `pos` heading `dir` stops for a stop
    /// `at` metres on: `FOLLOW_GAP` behind the last rider in its place
    /// abreast already standing at or just short of that point.
    ///
    /// [r27-crossings] With a bike box (its columns, and how far toward the
    /// road's middle the one at the curb is: `box_side`), a rider still
    /// coming up to the stop takes the front-most free place in it instead
    /// when that is further on: (metres on, metres toward the road's middle).
    fn queue_spot(&self, id: CitizenId, pos: Vec2, dir: Vec2, at: f32, (box_cols, curb): (u8, f32), feet: &Feet) -> (f32, f32) {
        let line = self.line_spot(id, pos, dir, at, feet);
        if box_cols == 0 || at < 0.5 || line >= at - 0.05 {
            return (line, 0.0);
        }
        let slot = self.rider_slot(id);
        let centre = Vec2::new(dir.y, -dir.x);
        let stop = pos + dir * at;
        let r = 1;
        let (cx, cy) = super::pedestrians::bike_cell(stop);
        let mut standing: Vec<Vec2> = Vec::new();
        for x in cx - r..=cx + r {
            for y in cy - r..=cy + r {
                for snap in feet.bikes_at((x, y)) {
                    if snap.id != id && snap.level.abs() <= ON_WALKWAY && snap.moved.length() <= 0.05 && self.rider_slot(snap.id) == slot {
                        standing.push(snap.pos);
                    }
                }
            }
        }
        for row in 0..BIKE_BOX_ROWS {
            let ahead = at - row as f32 * BIKE_BOX_ROW_M;
            if ahead <= line + 0.05 {
                break;
            }
            for col in 0..=box_cols {
                let side = curb + col as f32 * BIKE_BOX_COLUMN_M;
                if side.abs() < 0.1 {
                    continue;
                }
                let spot = stop - dir * (row as f32 * BIKE_BOX_ROW_M) + centre * side;
                if standing.iter().all(|p| p.distance(spot) > BIKE_BOX_ROW_M * 0.8) {
                    return (ahead, side);
                }
            }
        }
        (line, 0.0)
    }

    /// [r45-crowd] How far toward the road's middle from the line of a rider
    /// at `pos` the bike box's column at the curb is, at crosswalk `cr`: that
    /// column is the shoulder, wherever the rider's own line runs (out in the
    /// lane where cars park).
    fn box_side(&self, cr: u32, pos: Vec2) -> f32 {
        let Some(s) = self.walk.crossings.get(cr as usize).map(|c| c.segment).filter(|s| self.roads.try_segment(*s).is_some()) else { return 0.0 };
        let (a, b) = self.roads.segment_points(s);
        crate::geom::project_on_segment(pos, a, b).1.distance(pos) - (self.roads.segment(s).half_width() - crate::roads::SHOULDER * 0.5)
    }

    /// [r29-cycling] A car standing in (or reaching into) the bike box
    /// before crosswalk `cr`: queued back from a jam past the junction, it
    /// stays there through the red. Riders then queue on their line, not in
    /// the box (they were drawn standing on the cars' roofs).
    fn car_in_bike_box(&self, cr: u32) -> bool {
        let (Some(c), Some(info)) = (self.walk.crossings.get(cr as usize), self.peds.crossings.get(cr as usize)) else { return false };
        let Some(n) = c.node else { return false };
        info.lanes.iter().any(|&(l, s)| {
            self.traffic.net.lanes.get(l as usize).is_some_and(|lane| {
                lane.end_node == n && lane.cars.iter().any(|&cid| self.traffic.cars.get(cid).is_some_and(|car| car.s > s - BIKE_BOX_DEPTH_M + 0.3 && car.s - car.length() < s))
            })
        })
    }

    /// The place in the queue on the bike line itself (`queue_spot`).
    fn line_spot(&self, id: CitizenId, pos: Vec2, dir: Vec2, at: f32, feet: &Feet) -> f32 {
        let slot = self.rider_slot(id);
        let mut spot = at;
        let r = ((at + FOLLOW_GAP) / super::pedestrians::BIKE_CELL).ceil() as i32;
        let (cx, cy) = super::pedestrians::bike_cell(pos);
        for x in cx - r..=cx + r {
            for y in cy - r..=cy + r {
                for snap in feet.bikes_at((x, y)) {
                    if snap.id == id || snap.place != 1 || snap.level.abs() > ON_WALKWAY || self.rider_slot(snap.id) != slot {
                        continue;
                    }
                    let rel = snap.pos - pos;
                    let along = rel.dot(dir);
                    if along > 0.05 && along <= at + 0.5 && rel.perp_dot(dir).abs() <= FOLLOW_LANE {
                        spot = spot.min(along - FOLLOW_GAP);
                    }
                }
            }
        }
        spot.max(0.0)
    }

    /// [r27-crossings] Does a ride from `prev` over junction `n` to `next`,
    /// heading `d` in and `e` out, turn there in two stages? A turn across
    /// the traffic (away from the kerb, more than 60 degrees) at a junction
    /// with signals where either street is a big one (`TWO_STAGE_LANES`).
    pub(in crate::world) fn two_stage_left(&self, n: NodeId, prev: NodeId, next: NodeId, d: Vec2, e: Vec2) -> bool {
        if d.dot(e) > 0.5 || e.dot(Vec2::new(-d.y, d.x)) > -0.5 {
            return false;
        }
        let lanes = |a: NodeId| self.roads.neighbors(n).find(|(o, _)| *o == a).map_or(0, |(_, sid)| self.roads.segment(sid).lanes_fwd + self.roads.segment(sid).lanes_bwd);
        if lanes(prev).max(lanes(next)) < TWO_STAGE_LANES {
            return false;
        }
        self.junction_signal_towards(n, -e).is_some_and(|(_, k, ap)| !self.approach_unlit(k, ap))
    }

    /// [r27-crossings] The signalled crosswalk over the arm of junction `n`
    /// lying `toward` from its middle, and its light (crossing,
    /// intersection, approach).
    fn junction_signal_towards(&self, n: NodeId, toward: Vec2) -> Option<(u32, usize, usize)> {
        if self.roads.nodes.len() <= n.0 as usize {
            return None;
        }
        let at = self.roads.node(n).pos;
        let reach = Vec2::splat(30.0);
        let mut best: Option<(f32, u32, usize, usize)> = None;
        for k in self.peds.cross_grid.in_box(at - reach, at + reach) {
            let Some(c) = self.walk.crossings.get(k as usize).filter(|c| c.node == Some(n) && c.kind == CrossingKind::Junction && !c.closed) else { continue };
            let Some((i, ap)) = self.peds.crossings.get(k as usize).and_then(|x| x.signal) else { continue };
            let along = (c.mid - at).normalize_or_zero().dot(toward);
            if along > 0.7 && best.is_none_or(|b| along > b.0) {
                best = Some((along, k, i as usize, ap as usize));
            }
        }
        best.map(|b| (b.1, b.2, b.3))
    }

    /// [r27-crossings] A two-stage left turn's turn box at path point `v`
    /// (ridden in from `from`, on to `next`): the crosswalk whose light the
    /// riders there wait for (the way out's traffic comes over it) and that
    /// light. Recognised from the path's shape alone (a sharp turn across
    /// the traffic inside a signalled junction: `route_path` rounds every
    /// other turn), so old rides and saves need nothing.
    fn turn_box(&self, from: Vec2, v: Vec2, next: Vec2) -> Option<(u32, usize, usize)> {
        let (d, e) = ((v - from).normalize_or_zero(), (next - v).normalize_or_zero());
        if d.dot(e) > 0.5 || e.dot(Vec2::new(-d.y, d.x)) > -0.5 {
            return None;
        }
        let reach = Vec2::splat(30.0);
        let n = self
            .peds
            .cross_grid
            .in_box(v - reach, v + reach)
            .into_iter()
            .filter_map(|k| self.walk.crossings.get(k as usize))
            .filter(|c| c.kind == CrossingKind::Junction && !c.closed)
            .filter_map(|c| c.node)
            .find(|&n| self.junction_box(n).is_some_and(|(at, r)| v.distance(at) < r + TURN_BOX_REACH_M))?;
        // A way out no light ever serves (a one-way street out of the
        // junction): no turn box, or its riders would wait there for good.
        self.junction_signal_towards(n, -e).filter(|&(_, k, ap)| !self.approach_unlit(k, ap))
    }

    /// [r27-crossings] A junction's box: its middle and how far out its
    /// nearest crosswalk's inner edge is. [r29-cycling] With no crosswalk,
    /// its core (`Pedestrians::cores`; None: not a junction). [r45-crowd]
    /// (Found in `refresh_cores`: looked up thousands of times a tick.)
    fn junction_box(&self, n: NodeId) -> Option<(Vec2, f32)> {
        self.kept_box(n).map(|b| (b.1, b.2))
    }

    /// [r27-crossings] Is `pos` inside a junction: nearer its middle than
    /// any of its crosswalks (past every approach's stop line)?
    fn in_junction_box(&self, pos: Vec2) -> bool {
        self.in_a_box(pos, true)
    }

    /// The same, of the junctions with a crosswalk, and with `bare` of those
    /// with none.
    fn in_a_box(&self, pos: Vec2, bare: bool) -> bool {
        self.peds.box_grid.in_box(pos, pos).into_iter().any(|k| {
            let (_, at, r, core) = self.peds.boxes[k as usize];
            (bare || !core) && pos.distance(at) < r - 0.3
        })
    }

    /// [r29-cycling] The boxes (node, middle, radius: `junction_box`) that may
    /// reach into the box `lo..hi`, those of junctions with a crosswalk first.
    fn junction_boxes_near(&self, lo: Vec2, hi: Vec2) -> Vec<(NodeId, Vec2, f32)> {
        let mut near: Vec<_> = self.peds.box_grid.in_box(lo, hi).into_iter().map(|k| self.peds.boxes[k as usize]).collect();
        near.sort_by_key(|b| b.3);
        near.into_iter().map(|b| (b.0, b.1, b.2)).collect()
    }

    /// One tick of riding for `id` (by bike, `Activity::Traveling`): true
    /// once the path is done.
    /// [r14-photofix] How far a rider at `pos` riding towards `target` may
    /// go this tick (at most `budget`) and stay `FOLLOW_GAP` behind the
    /// rider ahead of them: one within `FOLLOW_LANE` of their line, heading
    /// the same way. Every bike rides the same shoulder line at the same
    /// speed, so riders who set off together (a household, a shop trip) or
    /// met at a red light rode on inside each other: the photographer found
    /// two and three riders on one exact point (photo report 2026-11-22,
    /// finding 2). Now they queue at a stop line a bike's length apart and
    /// leave it one after another.
    ///
    /// [r18-bikes] Only riders on the street (`ON_WALKWAY`):
    /// Harvey's flag 4, a rider on the street under a footbridge waited
    /// for one wheeling a bike up its stairs and over its deck, 6 m above,
    /// whose own line ran the same way, and those on the stairs for the
    /// ones under them: a queue of 170 riders stood behind them, moving
    /// only when the patience ran out.
    ///
    /// [r18-bikes] Also the place in a queue at a stop the binding rider
    /// ahead has (`Feet::bikes`; 0: it is not in one).
    ///
    /// [r45-crowd] `rest`: the ride left. Whoever stands at a junction's line
    /// for room past it holds up only those who go out the same way. `my_slot`:
    /// the rider's own place abreast.
    pub(super) fn room_ahead(&self, id: CitizenId, my_slot: u8, pos: Vec2, rest: &[Vec2], budget: f32, feet: &Feet) -> (f32, u16, Option<CitizenId>) {
        let Some(&target) = rest.first() else { return (budget, 0, None) };
        let d = pos.distance(target);
        if d < 1e-3 {
            return (budget, 0, None);
        }
        let (my_level, my_seed) = self.citizens.get(id).map_or((0.0, 0), |c| (self.rider_level(c), c.seed));
        // Wheeling the bike up a footbridge's stairs or over its deck (or
        // through a walk tunnel) the rider is one of the walkers there,
        // who keep no following gap: queued one behind another up a
        // stairway, a rider stopped by another stopped by the first
        // stood there for good (a ring of decks over a slip road held a
        // hundred riders all morning).
        if my_level.abs() > ON_WALKWAY {
            return (budget, 0, None);
        }
        let dir = (target - pos) / d;
        let reach = budget + FOLLOW_GAP;
        let mut room = budget;
        let mut queue = 0u16;
        // (Of two as near, the first by where they were and by id.)
        let first = |s: &super::pedestrians::BikeSnap| (super::pedestrians::bike_cell(s.pos), s.id);
        let mut by: Option<((i32, i32), CitizenId)> = None;
        crate::work!("rider_gap_looks", 1);
        feet.riding.each(pos, pos + dir * reach, |rider| {
            crate::work!("rider_gap_entries", 1);
            let (snap, ridden) = (&rider.was, rider.ridden);
            let (o, place) = (snap.id, snap.place);
            // [r32-play] The tests below only refuse, so the cheap
            // ones go first: where the other one is (from the
            // snapshot unless it has ridden), then the citizen (a
            // look up each). In a queue of a hundred riders every
            // rider looked up every other.
            // [r44-tick] And where one that has ridden got to stands
            // in the snapshot too (`Feet::rode`): on DC2 312,000 of
            // these a tick, half of them a set and a citizen looked
            // up, were 9 ms of it. [r45-crowd] Only those in the cells
            // the way ridden goes over (`Feet::riding`), and a citizen
            // only when nobody nearer has been found: each one looked up
            // is a wait for the memory, 7 ms of a tick on big82.
            debug_assert!(!ridden || self.citizens.get(o).is_none_or(|c| c.mode != TravelMode::Bike || !c.activity.is_traveling() || c.pos == rider.now), "a rider moved after its ride");
            let rel = rider.now - pos;
            if rel.dot(dir) > reach || rel.dot(dir) < -0.01 || rel.perp_dot(dir).abs() > FOLLOW_LANE {
                return;
            }
            // (Of two already all but inside each other (met at an angle,
            // or on one point) the lower id goes first, so two can
            // never hold each other up for good.)
            if o == id || snap.level.abs() > ON_WALKWAY || (rel.dot(dir) < NEAR && o > id) {
                return;
            }
            // [r18-motion] Where the rider ahead will be: where it is
            // now if it has ridden this tick already (`Feet::rode`),
            // else where it
            // stood at the start plus the way it rode last tick
            // (along this rider's line). Measured from where it
            // stood, a column of riders a gap apart moved only
            // where the one in front happened to ride first: the
            // rest stood, "held", until the patience ran out, and
            // then all rode through each other for three ticks
            // (Harvey's bike jams, 2026-11-26: 80 of 100 riders on
            // one path standing at a time, in pulses).
            let ahead = if ridden { 0.0 } else { snap.moved.dot(dir).clamp(0.0, budget) };
            let along = rel.dot(dir) + ahead;
            // [r18-bikes] On one point with a rider not waiting at
            // a stop (a stack at a stop line, leaving on the
            // green): each moves off at its own share of the pace,
            // so the stack strings out into a line in a tick or two.
            // Held a bike's length back each, a stack of thirty at
            // a light left it one a tick and never cleared.
            let here = if rel.dot(dir) < NEAR && place != 1 { budget * (0.25 + 0.6 * crate::hash::hash01(my_seed, 0, 0x57AC)) } else { (along - FOLLOW_GAP).max(0.0) };
            if !(here < room || here == room && by.is_some_and(|b| first(snap) < b)) {
                return;
            }
            // [r18-motion] Beside, not ahead: the other place abreast.
            if rider.slot.unwrap_or_else(|| self.rider_slot(o)) != my_slot {
                return;
            }
            let Some(c) = self.citizens.get(o).filter(|c| c.mode == TravelMode::Bike && c.activity.is_traveling()) else { return };
            if Vec2::from_angle(c.heading).dot(dir) < 0.6 || place > 0 && self.waits_for_another_way(o, pos, rest, feet) {
                return;
            }
            (room, queue, by) = (here, place, Some(first(snap)));
        });
        (room, queue, by.map(|b| b.1))
    }

    /// [r45-crowd] Does rider `o` wait at its line for room past the junction by
    /// another way out of it than the ride from `pos` along `rest` takes?
    fn waits_for_another_way(&self, o: CitizenId, pos: Vec2, rest: &[Vec2], feet: &Feet) -> bool {
        let Some(&((n, arm), _)) = feet.box_rank.get(&o) else { return false };
        let Some((center, radius)) = self.junction_box(NodeId(n)) else { return false };
        let mut through = ride_points(pos, 0.0, rest).into_iter().map(|p| p - center).skip_while(|p| p.length() >= radius - 0.3);
        through.find(|p| p.length() >= radius - 0.3).is_some_and(|out| self.exit_arm(NodeId(n), out) != arm & 0x7f)
    }

    /// [fourth fix pass] The escape of research rule 8.1.8: a rider held at
    /// junction crosswalk `cr`'s stop line (for its red, or for room past the
    /// junction) for `DISMOUNT_CYCLES` of the junction's lights (without
    /// lights, `DISMOUNT_UNLIT_TICKS`) gets off and
    /// walks the bike across with the walkers: the rest of its ride through
    /// the junction becomes the walkers' way over its crosswalks (on their
    /// walk lights, giving way as a walker: `stop_riding_across`), to the
    /// ride's first point `DISMOUNT_OUT_M` past the junction, where it gets
    /// back on (`Rider::afoot`). Quebec lets riders cross on the walk signal;
    /// riders everywhere get off and walk round a jam. A rider turning right
    /// walks round its own corner. Whether it did; `path` from `idx` is the
    /// ride left. [r45-crowd] A ride that ends before that: to its end (150
    /// riders at big city (922,253) waited for a place in the turn box of a
    /// left turn to a door right at the corner).
    ///
    /// [final pass] Only where the ride out of the junction to where it gets
    /// back on, and a bike's length on, is clear of riders standing there
    /// (its queue reaches back no further): else it would walk across only to
    /// stand in the queue that held it, past the junction instead of before
    /// it. [r45-crowd] Then it walks on past that queue
    /// (`walk_past_the_queue`). A full turn box is no such queue: it is walked
    /// around. `room`: held for room past the junction.
    #[allow(clippy::too_many_arguments)]
    fn dismount_across(&self, id: CitizenId, r: &mut Rider, cr: u32, pos: Vec2, path: &mut Vec<Vec2>, idx: usize, room: bool, feet: &Feet) -> bool {
        if idx >= path.len() {
            return false;
        }
        if cr & RIDER_CORE_STOP == 0 && self.walk.crossings.get(cr as usize).is_none_or(|c| c.kind != CrossingKind::Junction || c.closed) {
            return false;
        }
        let Some(n) = self.stop_node(cr) else { return false };
        let cycle = self.peds.crossings.get(cr as usize).and_then(|i| i.signal).and_then(|(k, _)| self.traffic.net.intersections.get(k as usize)).map(|i| i.cycle_s());
        let tick = self.clock.tick;
        let since = match r.waiting {
            Some((c, t)) if c == cr => t,
            _ => return false,
        };
        let since = if r.stood_since > 0 { since.min(r.stood_since) } else { since };
        let need = match cycle {
            _ if room => ROOM_PATIENCE_TICKS,
            Some(c) => ((DISMOUNT_CYCLES * c / self.config.traffic_seconds_per_tick.max(0.1)).ceil() as u64).max(DISMOUNT_MIN_TICKS),
            None => DISMOUNT_UNLIT_TICKS,
        };
        if tick.saturating_sub(since) < need {
            return false;
        }
        let Some((center, radius)) = self.junction_box(n) else { return false };
        // The ride's way through: nearest the middle, then out past the box.
        let rest = &path[idx..];
        let start = |k: usize| k.checked_sub(1).map_or(pos, |k| rest[k]);
        let nearest = (0..rest.len().min(8)).map(|k| (k, crate::geom::project_on_segment(center, start(k), rest[k]).1)).min_by(|a, b| a.1.distance(center).total_cmp(&b.1.distance(center)));
        let Some((near, mid)) = nearest else { return false };
        let clear = radius + DISMOUNT_OUT_M;
        if mid.distance(center) > clear {
            return false;
        }
        // [r45-crowd] There on the leg out, not at its far end: a block on.
        let (out, to) = match (near..rest.len()).find(|&k| rest[k].distance(center) > clear) {
            Some(k) => {
                let from = if k == near { mid } else { start(k) };
                let d = (rest[k] - from).normalize_or_zero();
                let (b, c) = ((from - center).dot(d), from.distance_squared(center) - clear * clear);
                (k, from + d * ((b * b - c).max(0.0).sqrt() - b).clamp(0.0, from.distance(rest[k])))
            }
            None => (rest.len(), rest[rest.len() - 1]),
        };
        if out < rest.len() {
            let from = if out == near { mid } else { start(out) };
            let d = (rest[out] - from).normalize_or_zero();
            let on = to + d * FOLLOW_GAP;
            let queued = self.bikes_in(from.min(on), from.max(on), feet).any(|snap| {
                snap.id != id && snap.level.abs() <= ON_WALKWAY && snap.moved.length() <= STAND_INCH_M && crate::geom::project_on_segment(snap.pos, from, on).1.distance(snap.pos) <= FOLLOW_LANE + 0.3 && self.rides_our_way(snap.id, d)
            });
            if queued {
                return self.walk_past_the_queue(id, r, pos, path, idx, idx + out, to, feet);
            }
        }
        let Some((pts, _)) = self.walk.route(pos, to) else { return false };
        let len: f32 = std::iter::once(pos).chain(pts.iter().copied()).collect::<Vec<_>>().windows(2).map(|w| w[0].distance(w[1])).sum();
        if pts.len() < 2 || pts[0].distance(pos) > radius || len > DISMOUNT_DETOUR * pos.distance(to) + 20.0 {
            return false;
        }
        let tail: Vec<Vec2> = rest[out..].to_vec();
        r.afoot = pts.last().copied();
        path.truncate(idx);
        path.extend(pts);
        path.push(to);
        path.extend(tail);
        r.waiting = None;
        r.box_wait = None;
        true
    }

    /// [r45-crowd] No room past the junction (`dismount_across`), or beside the
    /// foot of the stairs they came down by to get on: the bike is
    /// walked on along the sidewalk, past the queue there, to the first place
    /// on the ride (after `from`, on the leg to `path[out]`) that nobody stands
    /// at, with the sidewalk beside it. Whether there is one within
    /// `WALK_PAST_M`.
    #[allow(clippy::too_many_arguments)]
    fn walk_past_the_queue(&self, id: CitizenId, r: &mut Rider, pos: Vec2, path: &mut Vec<Vec2>, idx: usize, out: usize, from: Vec2, feet: &Feet) -> bool {
        let (mut gone, mut clear) = (0.0, 0.0);
        let mut a = from;
        for k in out..path.len() {
            let leg = path[k] - a;
            let len = leg.length();
            let d = leg / len.max(1e-3);
            let mut s = 0.0;
            while s < len {
                let p = a + d * s;
                let half = Vec2::splat(FOLLOW_GAP);
                let bikes = self.bikes_in(p - half, p + half, feet).any(|o| o.id != id && o.level.abs() <= ON_WALKWAY && o.moved.length() <= STAND_INCH_M && o.pos.distance(p) < FOLLOW_GAP && self.rides_our_way(o.id, d));
                let taken = bikes || !self.peds.room.nobody_stands(p, 0.0, crate::standing::who(id));
                clear = if taken || self.in_junction_box(p) { 0.0 } else { clear + FOLLOW_GAP };
                if clear > 2.0 * FOLLOW_GAP {
                    let Some(pts) = self.walk_beside(pos, p, d) else { return false };
                    let walked = pos.distance(pts[0]) + pts.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
                    if walked > DISMOUNT_DETOUR * pos.distance(p) + 20.0 {
                        return false;
                    }
                    let tail = path[k..].to_vec();
                    r.afoot = pts.last().copied();
                    path.truncate(idx);
                    path.extend(pts);
                    path.push(p);
                    path.extend(tail);
                    r.waiting = None;
                    r.box_wait = None;
                    return true;
                }
                s += FOLLOW_GAP;
                gone += FOLLOW_GAP;
                if gone > WALK_PAST_M {
                    return false;
                }
            }
            a = path[k];
        }
        false
    }

    /// [r45-crowd] The way on foot from `pos` to the sidewalk right beside the
    /// place `p` on a ride heading `d`.
    fn walk_beside(&self, pos: Vec2, p: Vec2, d: Vec2) -> Option<Vec<Vec2>> {
        // (How far on from `p`, and how far to its right.)
        let from_p = |q: Vec2| ((q - p).dot(d), (q - p).dot(d.perp()));
        let beside = |q: Vec2| (0.0..6.0).contains(&from_p(q).1);
        // To the next node on along the sidewalk, and no further than `p`.
        let (far, r) = (p + d * WALK_PAST_M, Vec2::splat(6.0));
        let ahead = self.walk.nodes_in_box(p.min(far) - r, p.max(far) + r).into_iter().filter(|&n| {
            let n = &self.walk.nodes[n as usize];
            n.level == 0.0 && !n.deck && from_p(n.pos).0 >= 0.0 && beside(n.pos)
        });
        let next = ahead.min_by(|&a, &b| from_p(self.walk.nodes[a as usize].pos).0.total_cmp(&from_p(self.walk.nodes[b as usize].pos).0).then(a.cmp(&b)))?;
        let from = self.walk.snap_end(pos).or_else(|| self.walk.nearest_matching(pos, WALK_PAST_M, |_| true))?;
        let way = self.walk.route_nodes(from, next)?;
        let mut pts: Vec<Vec2> = way.iter().map(|&n| self.walk.nodes[n as usize].pos).collect();
        let k = (1..pts.len()).rev().find(|&k| from_p(pts[k - 1]).0 <= 0.0)?;
        let (a, b) = (from_p(pts[k - 1]).0, from_p(pts[k]).0);
        let at = pts[k - 1].lerp(pts[k], (-a / (b - a).max(1e-3)).clamp(0.0, 1.0));
        pts.truncate(k);
        pts.push(at);
        // (Straight on from where they are, not back to the node before.)
        let (t, q) = crate::geom::project_on_segment(pos, pts[0], pts[1]);
        if t > 0.0 && q.distance(pos) < crate::zoning::SIDEWALK {
            pts.remove(0);
        }
        beside(at).then_some(pts)
    }

    /// [r45-crowd] Where a rider ends the tick, who has ridden `trail` (its
    /// points, with the path's place at each; `legs`: each leg of it): at its
    /// end when there is room for the bike there, else at the first free place
    /// back along it, in the rider's place abreast or the other one where that
    /// is further on. On a ramp each place is at a level of its own: at the
    /// end's, whoever stood further up was not there.
    ///
    /// Who rolls along (`Ending::rolls`) looks no further back than `GIVE_WAY`,
    /// and then rides on among the others, to where they are furthest (`CLOSE`
    /// at least): with every place that was taken closed to them no column
    /// followed its head, and a ride in DC2 took a fifth longer. And whoever has
    /// stood beside the road for a while squeezes in the same way (with places
    /// kept in the road for them those riding there stood behind them, and with
    /// none they never got in).
    ///
    /// Who stands takes a free place or none, and stays (`stay`). None: they
    /// were to get on the bike, and stay off it.
    #[allow(clippy::too_many_arguments)]
    fn room_to_ride(&self, id: CitizenId, r: &Rider, path: &[Vec2], trail: &[(Vec2, usize)], legs: &[RideLeg], heading: f32, feet: &Feet, how: Ending) -> Option<Berth> {
        let me = crate::standing::who(id);
        let (room, cars) = (&self.peds.room, &feet.cars);
        let (&(end, idx), &(start, idx0)) = (trail.last()?, trail.first()?);
        let leg = |i: usize| legs[i + legs.len() - 1 - idx];
        // Beside parked cars there is one place abreast, whichever they had.
        let single = |i: usize| leg(i).parked.is_some();
        let mine = |i: usize| if single(i) { 1 } else { bike_slot(id, r.lane) };
        let heights = Heights::new();
        let level = |p: Vec2, i: usize| match leg(i).level {
            true => 0.0,
            false if i == idx && p == end => r.over,
            false => heights.at(self, path, i, p),
        };
        let past_cars = std::cell::OnceCell::new();
        let in_a_car = |at: Vec2, fwd: Vec2, level: f32| {
            cars.touches(at, fwd, |c| self.car_at_level(c, level)) && !*past_cars.get_or_init(|| self.past_the_cars(id, r, how.waited, feet))
        };
        // How far back of a place whoever is in the way there is out of it
        // (0: there is room).
        let back_off = |p: Vec2, fwd: Vec2, slot: u8, level: f32| {
            let at = p + crate::rider_pose::abreast(slot, fwd);
            let off = room.bike_back_off(at, fwd, level, me, BIKE_SPACE);
            if off == 0.0 && in_a_car(at, fwd, level) { BACK_STEP } else { off }
        };
        let ahead = Vec2::from_angle(heading);
        let first = back_off(end, ahead, mine(idx), r.over);
        if first == 0.0 {
            return Some(Berth { back: 0.0, pos: end, idx, heading, slot: mine(idx) });
        }
        let length: f32 = trail.windows(2).map(|z| z[0].0.distance(z[1].0)).sum();
        // The place of the path `s` meters back from the end, and how far
        // straight back the way goes on from there.
        let at = |s: f32| {
            let mut left = s;
            for k in (1..trail.len()).rev() {
                let ((a, i), (b, _)) = (trail[k - 1], trail[k]);
                let l = a.distance(b);
                if l > 1e-3 && left < l {
                    let d = (b - a) / l;
                    // (Over to a place beside the line, in a bike box, a
                    // rider faces the way the line goes.)
                    let h = if k + 1 == trail.len() && d.dot(ahead) < 0.5 { heading } else { d.y.atan2(d.x) };
                    return Some((b - d * left, i, h, l - left));
                }
                left -= l;
            }
            None
        };
        let place = |s: f32| if s == 0.0 { Some((end, idx, heading, at(0.0).map_or(0.0, |z| z.3))) } else { at(s) };
        // From a place with nobody out of the way for `off` meters back, on to
        // where there may be room: past them, as far as the way goes straight
        // back.
        let on_from = |off: f32, straight: f32| BACK_STEP * (off.min(straight + BACK_STEP) / BACK_STEP).ceil().max(1.0);
        let far = if how.rolls { GIVE_WAY } else { length };
        let (mut own, mut other): (Option<Berth>, Option<Berth>) = (None, None);
        let mut s = 0.0;
        while let Some((pos, i, h, straight)) = place(s).filter(|_| s <= far) {
            let (fwd, level, mine) = (Vec2::from_angle(h), level(pos, i), mine(i));
            let berth = |slot: u8| Berth { back: s, pos, idx: i, heading: h, slot };
            let mut off = if s > 0.0 { back_off(pos, fwd, mine, level) } else { first };
            if off == 0.0 {
                own = Some(berth(mine));
                break;
            }
            if other.is_none() && !single(i) {
                match back_off(pos, fwd, 1 - mine, level) {
                    0.0 => other = Some(berth(1 - mine)),
                    o => off = off.min(o),
                }
            }
            if other.as_ref().is_some_and(|o| o.back + CHANGE_WORTH < s) {
                break;
            }
            s += on_from(off, straight);
        }
        let found = match (own, other) {
            (Some(a), Some(b)) => Some(if b.back + CHANGE_WORTH < a.back { b } else { a }),
            (a, b) => a.or(b),
        };
        // (Who squeezes in from beside the road, past the leg they come by.)
        let past = |i: usize| how.squeezes_in.is_none_or(|by| i > by);
        let among = how.rolls || how.squeezes_in.is_some();
        if !among || found.as_ref().is_some_and(|f| f.back == 0.0 || length - f.back > ON && past(f.idx)) {
            return found.or_else(|| how.stood.map(|slot| self.stay(id, path, (start, idx0), leg(idx0), length, heading, slot, feet)));
        }
        // (In no car and on nobody's place, however far back that is.)
        let (mut most, mut others) = (None, room.among(me, FOLLOW_GAP));
        let mut s = 0.0;
        while let Some((pos, i, h, _)) = place(s).filter(|z| past(z.1) && length - s > ON && (s <= GIVE_WAY || !roomy(&most))) {
            let (fwd, level) = (Vec2::from_angle(h), level(pos, i));
            for slot in [mine(i), 1 - mine(i)] {
                if slot != mine(i) && single(i) {
                    continue;
                }
                let at = pos + crate::rider_pose::abreast(slot, fwd);
                let clear = others.nearest(at, level, -fwd * GIVE_WAY);
                if more_room(clear, &most) && !in_a_car(at, fwd, level) {
                    most = Some((clear, Berth { back: s, pos, idx: i, heading: h, slot }));
                }
            }
            s += BACK_STEP;
        }
        most.filter(|m| m.0 >= CLOSE).map(|m| m.1).or(found).or_else(|| how.stood.map(|slot| self.stay(id, path, (start, idx0), leg(idx0), length, heading, slot, feet)))
    }

    /// [r45-crowd] Where a rider stays who found no place on the way ridden,
    /// `length` meters: where they stood, at `at` on the leg to that point of
    /// their path (`on`), in place `slot` abreast. Crowded in there, at the
    /// first free place back along their way (`BACK_OFF` at the most, and into
    /// no junction), or with none in among the others, where they are furthest
    /// (within `GIVE_WAY`, or as far back as it takes to be on nobody's place).
    /// With `CLOSE` to the nearest they look for more room only now and then
    /// (`LOOK_AROUND`): every minute, it was 7% of a tick in DC2's evening.
    /// Each place at its own level, as those who stand there are: looked for at
    /// the first one's, a place lower down a ramp was always free, and everybody
    /// took the same one.
    #[allow(clippy::too_many_arguments)]
    fn stay(&self, id: CitizenId, path: &[Vec2], at: (Vec2, usize), on: RideLeg, length: f32, heading: f32, slot: u8, feet: &Feet) -> Berth {
        let (me, room) = (crate::standing::who(id), &self.peds.room);
        let boxed = self.in_junction_box(at.0);
        let heights = Heights::new();
        let (mut most, mut others) = (None, room.among(me, FOLLOW_GAP));
        let (mut to, mut gone) = (at.0, 0.0);
        'way: for i in (0..=at.1).rev() {
            let from = i.checked_sub(1).map_or(to, |k| path[k]);
            let fwd = (path[i] - from).normalize_or(Vec2::from_angle(heading));
            let leg = if i == at.1 { on } else { self.ride_leg_once(from, path[i]) };
            if i < at.1 && leg.walked {
                break;
            }
            let both = [slot, 1 - slot];
            let (l, slots) = (from.distance(to), if leg.parked.is_some() { &[1][..] } else { &both[..] });
            // No place on this leg is free before this one: whoever is in the
            // way of one is in that of the next.
            let mut free_from = 0.0;
            for k in 0..=(l / BACK_STEP) as usize {
                let s = k as f32 * BACK_STEP;
                let pos = to - fwd * s;
                if gone + s > BACK_OFF || !boxed && gone + s > 0.0 && self.in_junction_box(pos) {
                    break 'way;
                }
                let near = |most: &Option<(f32, Berth)>| gone + s <= GIVE_WAY || !roomy(most);
                let may_be_free = s >= free_from;
                if !may_be_free && !near(&most) {
                    continue;
                }
                let level = if leg.level { 0.0 } else { heights.at(self, path, i, pos) };
                let mut off = f32::MAX;
                for &slot in slots {
                    let at = pos + crate::rider_pose::abreast(slot, fwd);
                    let berth = Berth { back: length + gone + s, pos, idx: i, heading: fwd.to_angle(), slot };
                    let in_a_car = feet.cars.touches(at, fwd, |c| self.car_at_level(c, level));
                    if may_be_free {
                        off = off.min(if in_a_car { BACK_STEP } else { room.bike_back_off(at, fwd, level, me, BIKE_SPACE) });
                        if off == 0.0 {
                            return berth;
                        }
                    }
                    if near(&most) {
                        // (Whom the first place is near is all that most look up.)
                        let on = if gone + s == 0.0 { Vec2::ZERO } else { -fwd * GIVE_WAY };
                        let clear = if in_a_car { 0.0 } else { others.nearest(at, level, on) };
                        if gone + s == 0.0 && clear >= CLOSE && (self.clock.tick + me) % LOOK_AROUND != 0 {
                            return berth;
                        }
                        if more_room(clear, &most) {
                            most = Some((clear, berth));
                        }
                    }
                }
                if may_be_free && leg.level {
                    free_from = s + off - 0.01;
                }
            }
            (to, gone) = (from, gone + l);
        }
        most.map_or(Berth { back: length, pos: at.0, idx: at.1, heading, slot }, |m| m.1)
    }

    /// [r45-crowd] Where a rider stands who has just set off, from `pos` on, and
    /// finds no room in the street in front of the door: in a free place by it,
    /// the bike at their side (`by_the_bike`: they stand so already). After a
    /// while of that they walk it on along the sidewalk, past those in line.
    /// (They all stood on the one point they had come out at: a hundred at DC2's
    /// camp (771,159), a station's exit beside a long queue.)
    fn wait_at_the_door(&mut self, id: CitizenId, r: &mut Rider, pos: Vec2, path: &mut Vec<Vec2>, by_the_bike: bool, feet: &Feet) -> Vec2 {
        let place = self.place_by(id, pos, r.over, pos, by_the_bike);
        let stood = if r.stood_since > 0 { self.clock.tick.saturating_sub(r.stood_since) } else { 0 };
        let walks = stood > 0 && stood % ROOM_PATIENCE_TICKS == 0 && path.len() > 1 && {
            let on = path[0];
            self.walk_past_the_queue(id, r, pos, path, 0, 1, on, feet)
        };
        if by_the_bike || walks || place.is_some() {
            r.on_foot = Some(0.0);
        }
        place.unwrap_or(pos)
    }

    /// [r45-crowd] Where a rider waits, the bike at their side, for room to get
    /// on at `at`: where they are (`from`) when they stand there already and
    /// nobody else does, else in the first free place by it.
    fn place_by(&mut self, id: CitizenId, at: Vec2, level: f32, from: Vec2, stands: bool) -> Option<Vec2> {
        let me = crate::standing::who(id);
        if stands && self.peds.room.nobody_stands(from, level, me) {
            return Some(from);
        }
        self.free_place(super::standing::Spot::around(at, level), me, from, f32::INFINITY)
    }

    /// [r45-crowd] The place in a queue at a stop of whoever stands right ahead
    /// of a rider at `pos` with no room to go on, in either place abreast (0:
    /// nobody there is in one). Of those going the same way: a rider coming off
    /// a zebra is in no queue behind those waiting to get on it (they waited
    /// for the cars, the cars for the zebra to clear, and it for them).
    fn queue_right_ahead(&self, id: CitizenId, pos: Vec2, heading: f32, feet: &Feet) -> u16 {
        let dir = Vec2::from_angle(heading);
        let mut first = MAX_QUEUE;
        feet.riding.each(pos, pos + dir * (2.0 * FOLLOW_GAP), |r| {
            let (s, rel) = (&r.was, r.now - pos);
            let (along, aside) = (rel.dot(dir), rel.perp_dot(dir).abs());
            if s.id != id && s.place > 0 && s.place < first && s.level.abs() <= ON_WALKWAY && along > 0.0 && along < 2.0 * FOLLOW_GAP && aside < FOLLOW_GAP && self.rides_our_way(s.id, dir) {
                first = s.place;
            }
        });
        if first < MAX_QUEUE { first } else { 0 }
    }

    /// [r45-crowd] Does rider `id`, who has stood for `waited` minutes, go on
    /// past the cars in their way, room or no room? After a while of it, and
    /// once they are beside one. (Cars in a jam, which are in nobody's line,
    /// held 26 riders on one point at DC2's (70,615), some for 40 minutes: each
    /// minute they set off past them, and there was a car wherever it ended.)
    fn past_the_cars(&self, id: CitizenId, r: &Rider, waited: u64, feet: &Feet) -> bool {
        let c = &self.citizens[id];
        let dir = Vec2::from_angle(c.heading);
        waited >= CAR_PATIENCE || feet.cars.touches(c.pos + crate::rider_pose::abreast(slot_of(id, r), dir), dir, |car| self.car_at_level(car, r.over))
    }

    /// [r45-crowd] Does rider `o` stand, as far as this tick has shown?
    fn stands_now(&self, o: CitizenId, feet: &Feet) -> bool {
        match feet.was(o).filter(|_| !feet.has_ridden(o)) {
            Some(was) => was.moved.length() < STANDS,
            None => self.citizens.get(o).is_none_or(|c| c.pos.distance(c.prev_pos) < STANDS),
        }
    }

    /// [r29-cycling] Did rider `id` stand still through the last tick (or
    /// wait at a stop)? From the start of the tick's snapshot, so the same
    /// on a ride put off until the rider ahead has ridden.
    fn stood_at_tick_start(&self, id: CitizenId, feet: &Feet) -> bool {
        let Some(c) = self.citizens.get(id) else { return false };
        feet.was(id).is_some_and(|s| s.moved.length() < 0.05 && s.pos.distance(c.pos) < 0.05)
    }

    /// [r18-bikes] The height a rider is at for the following gap: up a
    /// footbridge's stairs or on its deck (above 0), down a walk tunnel
    /// (below 0), else 0. Read from the walk nodes of the leg ridden, so
    /// cheap enough for every rider every tick. [r45-crowd] On the first step
    /// of a stair, and wheeling the bike along the sidewalk to it, they are up
    /// on the walkers' way, not in the street.
    pub(super) fn rider_level(&self, c: &Citizen) -> f32 {
        match &c.activity {
            Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() => {
                let (a, b) = (path[*idx - 1], path[*idx]);
                let level = self.walk.level_on_leg(a, b, c.pos);
                if level.abs() <= ON_WALKWAY && self.leg_on_walk_graph(a, b) { 1.01 * ON_WALKWAY } else { level }
            }
            _ => 0.0,
        }
    }

    pub(super) fn step_rider(&mut self, id: CitizenId, feet: &mut Feet) -> bool {
        crate::prof_scope!("step_rider");
        crate::work!("rider_steps", 1);
        let speed = self.config.bike_speed;
        let seed = {
            let c = &mut self.citizens[id];
            c.prev_pos = c.pos;
            c.prev_heading = c.heading;
            c.seed
        };
        let late = match &self.citizens[id].activity {
            Activity::Traveling { purpose, .. } => self.late_for_work(id, *purpose),
            _ => false,
        };
        let mut act = std::mem::replace(&mut self.citizens[id].activity, Activity::Idle);
        let Activity::Traveling { path, idx, .. } = &mut act else {
            self.citizens[id].activity = act;
            return false;
        };
        let mut r = self.peds.riders.get(&id).copied().unwrap_or_else(|| {
            let (caution, hedonism) = driver_traits(seed);
            Rider { caution, hedonism, ..Default::default() }
        });
        // [third fix pass] A wait for room lasts only while the room check
        // that set it still holds the rider (set again below, this tick, if
        // so; its place among the waiters is in `Feet::box_rank`).
        r.box_wait = None;
        // Standing since (in a queue, before its stop came in reach), for
        // the junction's wait when the rider rides on (`note_junction_wait`).
        let stood0 = r.stood_since;
        let (slot_before, side_before) = place_of(id, Some(&r));
        let over_before = r.over;
        let waited_at = r.waiting.filter(|_| r.on_foot.is_some()).map(|w| w.0);
        let mut pos = self.citizens[id].pos;
        // [r45-crowd] Who sets off faces the way they go. (They kept the way
        // they had come by: at blas62's (232,537), a door beside a crosswalk,
        // whoever came over it stood on it behind those who wanted to go back,
        // the cars stood for them, and those by the door for the cars: 80 riders
        // for four hours.)
        let ahead = path.first().filter(|_| *idx == 0).and_then(|p| (*p - pos).try_normalize());
        let mut heading = ahead.map_or(self.citizens[id].heading, |d| d.to_angle());
        let mut budget = speed;
        let mut stopped: Option<u32> = None;
        let mut why: Option<WaitWhy> = None;
        let mut rail_wait: Option<usize> = None;
        let mut guard = 0;
        let walk = self.config.walk_speed / speed.max(1e-3);
        // [r1-roads] (section C) A footbridge put up (or a ring of decks
        // joined) since the ride was planned: the rest of it goes over, as
        // a walker re-plans (riders used to cross at grade under bridges
        // built after they set off).
        let walk_key = self.walk.version + 1;
        if r.bridges != walk_key {
            r.bridges = walk_key;
            if !self.walk.footbridges.is_empty() && *idx < path.len() {
                // [r25-roadfix] (A1) Part way along a leg of the walkers'
                // way (over or round a bridge already), the rest is fitted
                // from that leg's start, a walk node, so the leg is known
                // for one (`leg_on_walk_graph`) and not spliced over again.
                let start = if *idx > 0 && self.leg_on_walk_graph(path[*idx - 1], path[*idx]) { path[*idx - 1] } else { pos };
                let mut rest: Vec<Vec2> = std::iter::once(start).chain(path[*idx..].iter().copied()).collect();
                let n = rest.len();
                crate::prof!("rider_footbridges", self.bike_over_footbridges(&mut rest));
                if rest.len() != n {
                    path.truncate(*idx);
                    path.extend_from_slice(&rest[1..]);
                }
            }
        }
        // [r14-photofix] The following gap: no closer than `FOLLOW_GAP`
        // behind the rider ahead on the same line.
        // Held up past `GAP_PATIENCE` (a rider ahead stopped for good: one
        // waiting at a light that never serves it, a broken-down queue), the
        // rider goes round for `PASS_TICKS`, as cyclists do: with the gap
        // kept for good, a town's riders queued behind such a one and
        // starved.
        // [r18-bikes] Behind a queue at a stop (a red light, a zebra:
        // `Rider::queue`) the rider waits its turn (`QUEUE_PATIENCE`, two
        // minutes); held up by a rider stopped for no such reason it goes
        // round much sooner (`GAP_PATIENCE`). Every held rider counted toward going
        // round, and every one that went round stacked onto the stop line
        // (one point, one rider leaving it a tick), while a rider stopped
        // anywhere held all behind it 25 ticks: over a day 61% of
        // Harvey's riders stood at any moment, 95% of them behind another
        // bike, and a bike trip took 145 minutes.
        // [r29-cycling] Inside a junction, round at once (`BOX_GAP_PATIENCE`).
        let boxed = r.held > 0 && r.held < BOX_GAP_PATIENCE + PASS_TICKS && self.in_junction_box(self.citizens[id].pos);
        let patience = if boxed { BOX_GAP_PATIENCE } else if r.queue > 0 { QUEUE_PATIENCE } else { GAP_PATIENCE };
        let (queue_before, held_before) = (r.queue, r.held);
        r.queue = 0;
        // [final pass] Off the bike only on the walk across it got off for:
        // its point to get back on still ahead on the ride. A ride replaced
        // part way over (a closed way's reroute, a new trip after one cut
        // short) leaves it behind, and the rider rode on at a walk, with no
        // following gap and past the reds of junctions with no crosswalk.
        if r.afoot.is_some_and(|p| !path[(*idx).saturating_sub(1)..].iter().any(|q| q.distance(p) < 1e-3)) {
            r.afoot = None;
        }
        // [walk-crossings] Up a footbridge's stairs and over its deck the bike
        // is wheeled, at a walk.
        let mut wheeled = r.afoot.is_some();
        // (At any time since the last tick.)
        let mut off_the_bike = wheeled || r.on_foot.is_some();
        // [r45-crowd] Behind somebody who stands.
        let mut behind_one = false;
        if r.afoot.is_some() {
            // [fourth fix pass] Walking the bike across with the walkers: at
            // a walk, and keeping no following gap (as on a footbridge).
            r.held = 0;
            budget *= walk;
        } else if *idx < path.len() {
            // [r45-crowd] Whoever has stood longer than any light keeps a queue
            // standing looks for a place further on every minute. (Only one minute
            // in ten there seldom was one: in DC2's evening riders stood on one
            // spot for five hours while two hundred an hour rode past them.)
            let long = r.stood_since > 0 && self.clock.tick.saturating_sub(r.stood_since) >= QUEUE_HEAD_TICKS;
            if long || r.held >= patience {
                // [r18-motion] Round it: into the other place abreast, for good.
                if r.held == patience {
                    r.lane ^= 1;
                }
                r.held = if r.held >= patience + PASS_TICKS { 0 } else { r.held + 1 };
                r.queue = queue_before;
            } else {
                let (room, place, by) = crate::prof!("sr_room", self.room_ahead(id, slot_of(id, &r), pos, &path[*idx..], budget, feet));
                // [r18-motion] Kept back by a rider that has not ridden yet
                // this tick: ride after it (`Feet::deferred`), so a column
                // moves off together, each a gap behind where the one ahead
                // got to. One tick a rider, a column of fifty took fifty
                // ticks to get going; those still standing ran out of
                // patience and rode through the rest for three ticks, and
                // the column stood and surged in pulses (the motion probe at
                // Harvey's flag of 2026-11-26).
                if feet.may_defer && room < budget - 1e-3 {
                    if let Some(o) = by.filter(|o| !feet.has_ridden(*o) && self.citizens.get(*o).is_some_and(|c| c.mode == TravelMode::Bike && c.activity.is_traveling())) {
                        feet.deferred.push((id, o));
                        self.citizens[id].activity = act;
                        // Kept as it was (with the ride fitted to the
                        // footbridges, `bridges`) for the ride later on.
                        r.queue = queue_before;
                        self.peds.riders.insert(id, r);
                        return false;
                    }
                }
                behind_one = by.is_some_and(|o| self.stands_now(o, feet));
                let blocked = room < budget * 0.5;
                if let Some(o) = by.filter(|_| blocked) {
                    self.peds.held_by.insert(id, o);
                }
                if blocked && place > 0 && place < MAX_QUEUE {
                    r.queue = place;
                }
                r.held = if blocked { r.held + 1 } else { 0 };
                // [r29-cycling] Moving off from a stand takes a moment
                // (`START_UP_S`): taken off the room the rider ahead left,
                // so a queue leaves one after another, not all in a block.
                // Not inside a junction: there it is rolling out of the way.
                budget = if self.stood_at_tick_start(id, feet) && !self.in_junction_box(pos) {
                    let start_s = if by.is_some() && room < budget - 1e-3 { FOLLOW_START_S } else { START_UP_S };
                    (room - speed * start_s / self.config.traffic_seconds_per_tick.max(0.1)).max(0.0)
                } else {
                    room
                };
            }
        }
        // Crossings matter only once the walk graph and lanes are matched.
        let rules = !self.peds.cross_grid.is_empty() && self.peds.crossings.len() == self.walk.crossings.len();
        // [r45-crowd] Not in the street yet, and that a minute's ride away at the
        // most: by the door they came out of. (From further off, a bench in a
        // park, they ride up to it like anybody: with somebody sitting where the
        // first minute ended they stood by the bench for eight hours, a child of
        // nine at big82's (306,919).)
        let off_street = *idx == 0 && !self.roads.on_asphalt(pos);
        let by_the_door = off_street && path.first().is_some_and(|p| p.distance(pos) <= speed);
        let waited = if stood0 > 0 { self.clock.tick.saturating_sub(stood0) } else { 0 };
        let mut past_cars = None;
        // The way ridden this tick: each point where it turned, with the
        // path's place there.
        let mut trail = std::mem::take(&mut feet.trail);
        trail.clear();
        trail.push((pos, *idx));
        // ... and in line behind a car that leaves no room to pass.
        let mut behind_car = false;
        let slot = slot_of(id, &r);
        // What each leg ridden is like, up to the one they end on.
        let mut legs = std::mem::take(&mut feet.legs);
        legs.clear();
        while budget > 1e-4 && *idx < path.len() && guard < 64 {
            guard += 1;
            let target = path[*idx];
            let d = pos.distance(target);
            let from = if *idx > 0 { path[*idx - 1] } else { pos };
            let leg = r.on_leg(self, path, *idx, pos, feet.city);
            legs.push(leg);
            // (Whatever is left of the tick, at the pace of the leg they are on.
            // [r45-crowd] Along the sidewalk to the stairs they ride: at a walk
            // a ride took a minute and a half longer.)
            if r.afoot.is_none() && wheeled != (leg.walked && self.wheels_over(from, target)) {
                wheeled = !wheeled;
                off_the_bike |= wheeled;
                budget *= if wheeled { walk } else { 1.0 / walk.max(1e-3) };
            }
            if d > 1e-3 {
                let dir = (target - pos) / d;
                heading = dir.y.atan2(dir.x);
                // [walk-networks] Down in a tunnel the crossings and level
                // crossings of the ways above are nothing to the rider (a
                // bike under a roundabout gave way to its crossings and,
                // standing there, held its traffic up).
                // [bridge-riders] Nor up on a footbridge (its stairs, its
                // deck, a ring of decks): Harvey's flag, the cars under a
                // footbridge braked for the bikes wheeled over it, which the
                // deck, running a step beside the old crosswalk, put "on"
                // that crosswalk ("everyone is taking the footpath").
                let off_street = !leg.plain && (self.leg_in_tunnel(from, target, pos, true) || self.leg_raised(from, target));
                // [r45-crowd] Cars in line at a light: past them only where
                // there is a meter of room beside them, or when they have waited
                // for one long enough.
                let over = r.over;
                let line = if off_street || r.afoot.is_some() { None } else { crate::prof!("sr_cars", feet.cars.line_ahead(pos + crate::rider_pose::abreast(slot, dir), dir, d.min(budget), |c| self.car_at_level(c, over))).map(|x| x.0) };
                let car = line.filter(|_| !*past_cars.get_or_insert_with(|| self.past_the_cars(id, &r, waited, feet)));
                if rules && !off_street {
                    let reach = d.min(budget + LOOK_AHEAD);
                    if let Some(s) = crate::prof!("sr_stop", self.rider_stop(id, &mut r, pos, dir, reach, late, path, *idx, feet)) {
                        if s.at <= budget && car.is_none_or(|c| s.at <= c) {
                            // [r27-crossings] A place in the bike box is
                            // beside the bike line, toward the road's middle.
                            trail.push((pos + dir * s.at.min(d), *idx));
                            pos += dir * s.at.min(d) + Vec2::new(dir.y, -dir.x) * s.side;
                            stopped = Some(s.cr);
                            why = Some(s.why);
                            break;
                        }
                    }
                }
                // [rail-crossing] A level crossing with its lights on.
                if let Some((k, stop)) = self.rail_stop(pos, pos + dir * d.min(budget)).filter(|(_, stop)| !off_street && car.is_none_or(|c| pos.distance(*stop) <= c)) {
                    pos = stop;
                    rail_wait = Some(k);
                    break;
                }
                if let Some(c) = car.filter(|c| *c < d.min(budget)) {
                    pos += dir * c;
                    behind_car = true;
                    break;
                }
                if d <= budget {
                    if let Some(k) = self.walk.footbridge_deck(from, target) {
                        self.peds.uses.entry(k).or_default().bridge_bikes += 1;
                    }
                    pos = target;
                    *idx += 1;
                    budget -= d;
                    trail.push((pos, *idx));
                } else {
                    pos += dir * budget;
                    budget = 0.0;
                }
            } else {
                pos = target;
                *idx += 1;
                trail.push((pos, *idx));
            }
        }
        trail.push((pos, *idx));
        // [r45-crowd] 1.8 m of road for each bike, one behind the other or two
        // abreast.
        if *idx < path.len() {
            if trail[0].1 + legs.len() <= *idx {
                legs.push(r.on_leg(self, path, *idx, pos, feet.city));
            }
            r.stands_at(self, path, *idx, pos);
            // (Off the bike to walk it somewhere: from where they stand all the
            // way there, though neither end need be on the walkers' graph.)
            let walks_to = r.afoot.and_then(|p| path.iter().rposition(|q| q.distance(p) < 1e-3));
            let on_foot = |k: usize| walks_to.is_some_and(|e| k <= e) || k > 0 && self.leg_on_walk_graph(path[k - 1], path[k]);
            // The part of the way they rode: from where they got on the bike.
            let rides = !(walks_to.is_some_and(|e| *idx <= e) || *idx > 0 && r.leg.walked);
            let got_on = if off_the_bike && rides { trail.iter().rposition(|&(p, k)| k > 0 && p == path[k - 1] && on_foot(k - 1)) } else { None };
            let at_stop = stopped.is_some() || behind_car || rail_wait.is_some();
            // Off the sidewalk, into the lane: only to a place in it that is
            // free. Never in among those in line there (whose way theirs
            // crosses), nor half of the way, to stand across the gutter.
            let into = got_on.or(by_the_door.then_some(0)).map(|k| trail[k].1);
            let ridden = &trail[got_on.unwrap_or(0)..];
            let short = |b: &Berth| into == Some(b.idx) && b.back > 0.0;
            let how = Ending {
                rolls: !at_stop && !behind_one && into.is_none() && pos.distance(trail[0].0) > ON,
                waited,
                stood: got_on.is_none().then_some(slot_before),
                squeezes_in: into.filter(|_| waited >= SQUEEZE_IN_AFTER),
            };
            let berth = if rides { crate::prof!("sr_berth", self.room_to_ride(id, &r, path, ridden, &legs, heading, feet, how)) } else { None };
            let berth = berth.filter(|b| got_on.is_none() || !short(b));
            if let Some(b) = berth {
                let by_the_bike = r.on_foot.take().is_some();
                let length: f32 = ridden.windows(2).map(|z| z[0].0.distance(z[1].0)).sum();
                if !at_stop && length > ON && length - b.back < ON {
                    r.queue = self.queue_right_ahead(id, pos, heading, feet);
                    // (Their patience does not run while they wait in line.)
                    r.held = if r.queue > 0 { (held_before + 1).min(BOX_GAP_PATIENCE + PASS_TICKS) } else { r.held.max(held_before + 1) };
                }
                if b.back > 0.0 {
                    r.on_leg(self, path, b.idx, trail[0].0, feet.city);
                    r.stands_at(self, path, b.idx, b.pos);
                    (pos, *idx, heading) = (b.pos, b.idx, b.heading);
                    self.peds.bikes_kept_back_total += 1;
                }
                if b.slot != slot_of(id, &r) {
                    r.lane ^= 1;
                }
                // Not away yet, for want of room, by the door: beside their way. And
                // so too further from the street, on somebody's place.
                let fwd = Vec2::from_angle(heading);
                let crowded = || length - b.back < ON && self.peds.room.bike_back_off(pos + crate::rider_pose::abreast(b.slot, fwd), fwd, r.over, crate::standing::who(id), BIKE_SPACE) > 0.0;
                if off_street && *idx == 0 && if by_the_door { b.back > 0.0 || r.held > 0 } else { crowded() } {
                    pos = self.wait_at_the_door(id, &mut r, trail[0].0, path, by_the_bike, feet);
                }
            } else {
                // Wheeling the bike: one of the walkers, on the right-hand
                // side, past the others where there is room. (Still, when there
                // is none for the bike where they would get on it.)
                if let Some(k) = got_on {
                    trail.truncate(k + 1);
                    (pos, *idx) = (trail[k].0, trail[k].1 - 1);
                    r.on_leg(self, path, *idx, pos, feet.city);
                    r.stands_at(self, path, *idx, pos);
                }
                let before = idx.checked_sub(1).map(|k| path[k]).filter(|p| self.walk.lifted_at_node(*p).is_some());
                let (a, b) = (before.unwrap_or(trail[0].0), path[*idx]);
                let dir = (b - a).normalize_or(Vec2::from_angle(heading));
                heading = dir.to_angle();
                let (room, _) = self.walk_leg(a, b, before.is_none());
                let keep = super::pedestrians::keep_right(super::pedestrians::keep_of(seed), (0.0, 0.0), room);
                let c = &self.citizens[id];
                let start = c.pos + Vec2::from_angle(c.heading).perp() * side_before;
                let stride = crate::standing::Stride {
                    me: crate::standing::who(id),
                    level: r.over,
                    start,
                    base: pos,
                    dir,
                    side: r.on_foot.map_or(keep, |s| s + (keep - s) * 0.25).clamp(room.0, room.1.max(room.0)),
                    room,
                    back: trail.windows(2).map(|z| z[0].0.distance(z[1].0)).sum::<f32>().min(pos.distance(a)),
                    space: crate::pedestrians::PERSONAL_SPACE,
                };
                if let Some(cr) = stopped.filter(|&cr| *idx > 0 && self.walk.crossing_between(a, b) == Some(cr)) {
                    // Not over the crossing yet: a place at the curb like
                    // everybody's, and from there by way of its end.
                    pos = self.curb_place(id, cr, a, start, waited_at == Some(cr), self.config.walk_speed * super::pedestrians::STEP_TO_PLACE);
                    r.on_foot = Some(0.0);
                    *idx -= 1;
                } else if let Some(at) = got_on.and_then(|_| self.place_by(id, path[*idx], r.over, start, r.stood_since > 0 && start.distance(path[*idx]) < BY_THE_ROAD)) {
                    // Nor on the bike yet: a place beside where they would get
                    // on, out of the way of those who come after.
                    pos = at;
                    r.on_foot = Some(0.0);
                } else {
                    let cr = self.walk.crossing_between(a, b);
                    let (side, back, inside) = if r.afoot.is_some() || cr.is_some() { self.over_the_road(&stride, cr, feet) } else { self.peds.room.way_past(&stride, &mut feet.beside) };
                    self.peds.squeezed_total += inside as u64;
                    pos -= dir * back;
                    r.on_foot = Some(side);
                }
                // Still no room to get on, a tick later: on along the sidewalk,
                // past those in line on the road there. (Riders came down from
                // DC2's bridge at (-179,-488) onto a full bike lane and stood
                // at the foot of its stairs, sixty on three meters.)
                if got_on.is_some() && r.stood_since > 0 && *idx + 1 < path.len() {
                    let foot = path[*idx];
                    self.walk_past_the_queue(id, &mut r, foot, path, *idx, *idx + 1, foot, feet);
                }
            }
        }
        let passed = idx.saturating_sub(trail[0].1).min(255) as u8;
        // The points of the way passed, from the one they came from on.
        let behind = trail[0].1.saturating_sub(1).min(*idx)..*idx;
        (feet.trail, feet.legs) = (trail, legs);
        // [fourth fix pass] Back on the bike where the walk across ends; or
        // off it, held at a junction's stop line two cycles.
        // ([r45-crowd] Wherever on this tick's way that was: past another point
        // or two in the same tick, they went on at a walk, and then rode the
        // next one at a walk's worth of the other pace, 70 m.)
        if r.afoot.is_some_and(|p| path[behind].iter().any(|q| q.distance(p) < 1e-3)) {
            r.afoot = None;
        }
        if let (Some(cr), Some(w @ (WaitWhy::Red | WaitWhy::Room))) = (stopped, why) {
            let held = r.waiting;
            if r.afoot.is_none() && self.dismount_across(id, &mut r, cr, pos, path, *idx, w == WaitWhy::Room, feet) {
                self.peds.dismounts_total += 1;
                if w == WaitWhy::Room {
                    self.peds.dismounts_room_total += 1;
                }
                if let Some((key, since)) = held {
                    let since = if stood0 > 0 { since.min(stood0) } else { since };
                    self.note_junction_wait(key, r.lost.max(self.clock.tick.saturating_sub(since) as f32));
                    r.lost = 0.0;
                }
            }
        }
        let arrived = *idx >= path.len();
        let ridden_m = pos.distance(self.citizens[id].pos);
        let rode = ridden_m > 1e-3;
        if r.on_foot.is_none() && r.afoot.is_none() {
            let share = (ridden_m / speed.max(1e-3)).min(1.0);
            r.lost = if share > 0.9 { r.lost * 0.5 } else { r.lost + 1.0 - share };
        }
        // [r27-crossings] Standing, or inching up a queue: the stand goes on.
        if ridden_m > STAND_INCH_M {
            r.stood_since = 0;
            r.box_wait = None;
        } else if r.stood_since == 0 {
            r.stood_since = self.clock.tick.max(1);
        }
        feet.rode(id, pos, Some(slot_of(id, &r)));
        self.citizens[id].activity = act;
        r.was_beside = side_before;
        let from = {
            let c = &mut self.citizens[id];
            c.pos = pos;
            c.heading = heading;
            c.passed = passed;
            (c.prev_pos, c.prev_heading)
        };
        if arrived {
            self.peds.room.leave(id);
        } else if let Some(side) = r.on_foot {
            let (was, at) = (from.0 + Vec2::from_angle(from.1).perp() * side_before, pos + Vec2::from_angle(heading).perp() * side);
            self.peds.room.go(id, was, at, r.over);
        } else {
            let slot = slot_of(id, &r);
            // (Who stands as they stood has that ground already: `feet_begin`.)
            if (pos, heading, slot, r.over) != (from.0, from.1, slot_before, over_before) || !self.peds.room.bike_stands(id) {
                let (fwd, was) = (Vec2::from_angle(heading), Vec2::from_angle(from.1));
                let at = pos + crate::rider_pose::abreast(slot, fwd);
                self.peds.room.bike(id, at, fwd, (at + from.0 + crate::rider_pose::abreast(slot, was)) * 0.5, (fwd + was).normalize_or(fwd), r.over);
            }
        }
        if let Some(k) = rail_wait {
            self.note_rail_wait(k);
            feet.riders_waiting += 1;
            // [r18-bikes] At the front of a queue at the level crossing.
            r.queue = 1;
        }
        // [r45-crowd] In line behind a car: those behind wait their turn.
        if behind_car {
            feet.riders_waiting += 1;
            r.queue = 1;
        }
        if stopped.is_some() {
            feet.riders_waiting += 1;
            if let Some(w) = why {
                self.peds.rider_wait_why[w as usize] += 1;
            }
        } else if rode || arrived {
            // [r27-walkjam] Held still behind a rider at the same stop (two
            // on one point swap who is in front), the wait goes on: cleared
            // each such tick, no rider at the zebra over Signal Circus ever
            // reached `RIDER_YIELD_PATIENCE_TICKS` and the queue behind it grew to 99.
            if let Some((key, since)) = r.waiting.take() {
                let since = if stood0 > 0 { since.min(stood0) } else { since };
                self.note_junction_wait(key, r.lost.max(self.clock.tick.saturating_sub(since) as f32));
                r.lost = 0.0;
            }
            r.line_since = 0;
        }
        if arrived {
            self.peds.riders.remove(&id);
        } else {
            self.peds.riders.insert(id, r);
        }
        arrived
    }
}

#[cfg(test)]
#[path = "riders_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "riders_room_tests.rs"]
mod room_tests;

#[cfg(test)]
impl World {
    /// [r25-roadfix] `rider_stop` for the tests in `world/r25_roadfix_tests.rs`:
    /// whether the rider stops, and the claims go to `feet`.
    pub(super) fn rider_stop_for_tests(&mut self, id: CitizenId, r: &mut Rider, pos: Vec2, dir: Vec2, reach: f32, leg: (Vec2, Vec2), feet: &mut Feet) -> bool {
        r.on_leg(self, &[leg.0, leg.1], 1, leg.0, feet.city);
        self.rider_stop(id, r, pos, dir, reach, false, &[leg.0, leg.1], 1, feet).is_some()
    }
}
