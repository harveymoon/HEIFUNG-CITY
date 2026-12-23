//! Trains. A trunk line crosses the map from the start; the player lays
//! branches off it and puts stations and freight yards on lots beside the
//! track. Passenger trains run the line end to end on a headway, calling
//! at every station; freight trains come when a yard has goods waiting.
//! [freight] Imports ordered by rail wait out of town ([`Rail::orders`]),
//! are loaded onto the next freight train as it sets off from the edge of
//! the map, ride in on it and come off at their yard; exports are picked
//! up at the yards and leave on it. Wagons hold [`WAGON_CAPACITY`] each.
//! Trains are not saved: they are back on the next headway after a load,
//! and goods that were aboard go back to wait for it.

use crate::buildings::BuildingId;
use crate::citizens::CitizenId;
use crate::roads::{project_on_segment, NodeId, RoadNetwork, SegmentId, END_SNAP_RADIUS, RAIL_HALF_WIDTH};
use crate::traffic::Cargo;
use glam::Vec2;
use crate::timetable::{Kind, Timeline, Timetable};
use serde::{Deserialize, Serialize};
use slotmap::{new_key_type, SlotMap};

pub use crate::geom::{path_length, point_along, project_on_poly};

mod facility;
mod freight;
mod track;
mod train;

pub use facility::*;
pub use freight::*;
pub use track::*;
pub use train::*;

new_key_type! {
    pub struct TrainId;
    pub struct FacilityId;
}

/// Where the trunk railway runs, in meters south of the center.
pub const TRUNK_Y: f32 = -480.0;
/// Tightest curve a train takes; sharper control-point corners are eased.
pub const MIN_RADIUS: f32 = 120.0;
/// Length of the turnout: a branch runs beside the line it leaves before
/// merging, like a real switch, instead of meeting it square on.
pub const SWITCH_LEAD: f32 = 60.0;
/// Control-point turns below this are left as the spline makes them.
pub const EASE_TURN: f32 = 0.35;
/// How far off parallel to the street a platform may lie (radians).
pub const PLATFORM_SKEW: f32 = 0.6;
/// Track or street this close to a placed facility is what it fuses to.
pub const FUSE_RAIL: f32 = 40.0;
pub const FUSE_ROAD: f32 = 40.0;
/// A fused road must lie this close to the facility's road edge.
pub const ROAD_EDGE_FUSE: f32 = 14.0;

/// [r37-app] (audit 83) The one "fuses to a street" test: a station's,
/// dock's or airport's road edge, probed at `probe` (its front edge moved
/// out by `ROAD_GAP`), joins an existing street within `ROAD_EDGE_FUSE`.
pub fn fuses_to_street(roads: &RoadNetwork, probe: Vec2) -> bool {
    roads.nearest_street(probe).is_some_and(|(_, _, q)| q.distance(probe) <= ROAD_EDGE_FUSE)
}
/// From the footprint edge to the track centerline.
pub const RAIL_GAP: f32 = 6.0;
/// From the footprint edge to a 1+1 street's centerline (lane, shoulder, sidewalk).
pub const ROAD_GAP: f32 = 7.6;
/// Connector stubs reach this far past the footprint at each end.
pub const STUB_LEAD: f32 = 24.0;
/// At most this many trains out at once.
/// [r41-rail] Sixteen: with double track the passenger service runs both
/// ways at its full headway (twice the trains out) and freight trains pass
/// it (the freight plan's F1 step: 6 to about 12-16). At 12, once it was
/// a real cap, dc2_d68 lost 3 of its 10 westbound passenger runs a day.
pub const MAX_TRAINS: usize = 16;
/// How close to the track a lot must come to host a station or yard.
pub const STATION_REACH: f32 = 24.0;
pub const STATION_COST: f32 = 25_000.0;
pub const STATION_UPKEEP_PER_DAY: f32 = 300.0;
pub const STATION_JOBS: u16 = 8;
/// [sc-street] A station's platform: 105 m, the length of the game's
/// passenger train (an 18 m locomotive and four 19 m coaches with 1.2 m
/// couplings, 98.8 m) and a few metres' stopping margin each end. A platform
/// is at least as long as the trains that call (Network Rail RIS-7016-INS;
/// TSI PRM); at 70 m the last coach and a half stood off its end.
pub const STATION_PLATFORM: f32 = 105.0;
/// [subway] The Central Station: a grand hall over long intercity
/// platforms, with a metro station under it and a bus terminal at its
/// front. One per city.
pub const CENTRAL_COST: f32 = 120_000.0;
pub const CENTRAL_UPKEEP_PER_DAY: f32 = 1_100.0;
pub const CENTRAL_JOBS: u16 = 60;
pub const CENTRAL_PLATFORM: f32 = 120.0;
/// People walk further to a Central Station than to a halt.
pub const CENTRAL_REACH: f32 = 420.0;
pub const YARD_COST: f32 = 30_000.0;
pub const YARD_UPKEEP_PER_DAY: f32 = 400.0;
pub const YARD_JOBS: u16 = 20;
pub const YARD_MIN_AREA: f32 = 800.0;
pub const YARD_APRON: f32 = 90.0;
/// Sim minutes between passenger trains, and between freight trains.
pub const PASSENGER_HEADWAY: u64 = 120;
pub const FREIGHT_HEADWAY: u64 = 180;
pub const SERVICE_START: u32 = 5 * 60;
pub const SERVICE_END: u32 = 23 * 60;
pub const PASSENGER_SPEED: f32 = 25.0;
pub const FREIGHT_SPEED: f32 = 15.0;
/// Seconds a train stands at a station or yard.
pub const DWELL_SECONDS: f32 = 30.0;
pub const TRAIN_CAPACITY: usize = 200;
/// How far people walk to a station, and the shortest trip worth a train.
pub const RAIL_REACH: f32 = 240.0;
pub const RAIL_TRIP_MIN: f32 = 500.0;
pub const RAIL_FARE: f32 = 4.0;
/// Share of the import bill a buyer pays when goods come by rail.
pub const RAIL_IMPORT_FACTOR: f32 = 0.8;
/// Export income multiplier for towns with a freight yard.
pub const RAIL_EXPORT_BONUS: f32 = 1.2;
pub const LOCO_LEN: f32 = 18.0;
pub const COACH_LEN: f32 = 19.0;
pub const WAGON_LEN: f32 = 14.0;
/// [freight] Units of goods one wagon carries, and the shortest and
/// longest freight trains. The longest holds more than the largest single
/// order (400 units), so every order fits an empty train.
pub const WAGON_CAPACITY: f32 = 50.0;
pub const MIN_WAGONS: u8 = 5;
pub const MAX_WAGONS: u8 = 12;
/// [freight] An extra freight train may follow this soon after the last
/// when goods are left behind: more waiting than a train holds, or an order
/// that already missed a train.
pub const EXTRA_FREIGHT_GAP: u64 = 45;
/// [freight] An order still waiting out of town after this long goes by
/// road instead (a yard no train reaches, say).
pub const ORDER_GIVE_UP: u64 = FREIGHT_HEADWAY * 4;
pub const COUPLING: f32 = 1.2;
/// A train keeps this much clear track ahead.
pub const BLOCK: f32 = 90.0;
/// [r4] (K50) A train following another comes to a stand this far behind
/// its tail (or its head, coming the other way), braking for it from far
/// enough back to stop there, instead of running up to it at line speed
/// and stopping dead (or into it: at 4 traffic seconds a tick a passenger
/// train covers 100 m, more than the old block).
pub const SAFE_GAP: f32 = 30.0;
/// [r4] Service braking and acceleration, m/s² (an electric multiple
/// unit's, freight too: kept gentle enough to see): a train slows to a stand
/// at its calls, the switch and a train ahead, and picks up speed again.
pub const BRAKE: f32 = 1.0;
pub const ACCEL: f32 = 0.8;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RailStats {
    pub trains: u32,
    pub stations: u32,
    pub yards: u32,
    pub waiting: u32,
    pub riding: u32,
    pub riders_today: u32,
    pub fares_today: f32,
    pub passenger_trains_today: u32,
    pub freight_trains_today: u32,
    /// Units of goods brought in by rail today, and waiting at yards.
    pub freight_in_today: f32,
    pub freight_waiting: f32,
    pub upkeep_today: f32,
    /// Sim minutes until the next passenger train enters.
    pub next_passenger_in: u32,
    /// [pt-transit] Riders today off trains from out of town (visitors,
    /// commuters, residents back from a day out) and onto trains out.
    #[serde(default)]
    pub from_out_of_town_today: u32,
    #[serde(default)]
    pub to_out_of_town_today: u32,
    /// [r15-freight] Yesterday's riders and fares, kept at midnight: the
    /// day's counts read at night are a few hours' worth (photo 2026-11-20
    /// F15 read 13 rail riders at 02:17).
    #[serde(default)]
    pub riders_yesterday: u32,
    #[serde(default)]
    pub fares_yesterday: f32,
    /// [r23-trains] Train routes refused because a reversal on them would
    /// not retrace the track (`rail::folds_retrace`), since the save began.
    #[serde(default)]
    pub routes_refused: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(from = "RailSave", into = "RailSave")]
pub struct Rail {
    pub trains: SlotMap<TrainId, Train>,
    pub stats: RailStats,
    pub last_passenger_tick: u64,
    pub last_freight_tick: u64,
    /// [freight] Imports ordered by rail, waiting out of town for the next
    /// freight train to their yard.
    pub orders: Vec<RailOrder>,
    /// [r4-timetable] The passenger service's hours and headway part by
    /// part; `None` runs a train every `PASSENGER_HEADWAY` from 05:00 to
    /// 23:00 (`Rail::schedule`).
    pub timetable: Option<Timetable>,
    /// [r4-timetable] The passenger service's day hour by hour.
    pub timeline: Timeline,
    /// [r41-rail] (second pass) The stations the passenger service calls
    /// at each way, in order (from the west end, from the east end): the
    /// rides riders may plan (`Rail::serves`). Worked out with the station
    /// list (`World::refresh_facility_cache`); not saved.
    pub runs: [Vec<BuildingId>; 2],
}

/// [freight] What a save keeps of the railway. Trains are not saved, but
/// the imports aboard them are: they go back to wait out of town and ride
/// in on the next train, so a save never loses an order.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct RailSave {
    #[serde(default)]
    stats: RailStats,
    #[serde(default)]
    last_passenger_tick: u64,
    #[serde(default)]
    last_freight_tick: u64,
    #[serde(default)]
    orders: Vec<RailOrder>,
    #[serde(default)]
    timetable: Option<Timetable>,
    #[serde(default)]
    timeline: Timeline,
}

impl From<RailSave> for Rail {
    fn from(s: RailSave) -> Self {
        Rail { trains: SlotMap::with_key(), stats: s.stats, last_passenger_tick: s.last_passenger_tick, last_freight_tick: s.last_freight_tick, orders: s.orders, timetable: s.timetable, timeline: s.timeline, runs: Default::default() }
    }
}

impl From<Rail> for RailSave {
    fn from(r: Rail) -> Self {
        let mut orders = r.orders;
        // Aboard a train: back in the queue, ordered when that train left.
        let since = r.last_freight_tick;
        for t in r.trains.values() {
            orders.extend(t.cargo.iter().map(|c| RailOrder { cargo: *c, since }));
        }
        RailSave { stats: r.stats, last_passenger_tick: r.last_passenger_tick, last_freight_tick: r.last_freight_tick, orders, timetable: r.timetable, timeline: r.timeline }
    }
}

impl Rail {
    /// [r41-rail] (second pass) Whether a passenger train runs from
    /// station `board` to `alight`: one way's train calls at both, `board`
    /// first.
    pub fn serves(&self, board: BuildingId, alight: BuildingId) -> bool {
        self.runs.iter().any(|run| run.iter().position(|&b| b == board).is_some_and(|i| run[i + 1..].contains(&alight)))
    }

    pub fn in_service(minute_of_day: u32) -> bool {
        (SERVICE_START..SERVICE_END).contains(&minute_of_day)
    }

    /// [r4-timetable] The passenger service's timetable: its own, else a
    /// train every `PASSENGER_HEADWAY` through the standard hours.
    pub fn schedule(&self) -> Timetable {
        self.timetable.unwrap_or_else(|| Timetable::flat(Kind::Rail, PASSENGER_HEADWAY as u32))
    }

    /// [r4-timetable] Minutes between passenger trains at minute `m` of
    /// the day, `None` while they do not run.
    pub fn headway_at(&self, m: u32) -> Option<u64> {
        match &self.timetable {
            Some(t) => t.value_at(m).map(u64::from),
            None => Rail::in_service(m % 1440).then_some(PASSENGER_HEADWAY),
        }
    }

    /// Whether `train` must wait: another train's head or tail stands on
    /// this train's track within [`BLOCK`] metres ahead of its head.
    ///
    /// Each point is projected onto this train's polyline once, taking the
    /// single closest point. That assumes a route never passes the same
    /// place twice (no loops, no out-and-back over the same track), which
    /// holds for the trunk-and-branch railway: a train runs the line from
    /// one end to the other. A route that did fold back on itself could
    /// pick the wrong pass and miss a block.
    pub fn blocked(&self, id: TrainId) -> bool {
        self.blocked_by(id).is_some()
    }

    /// [train-inspect] The train whose head or tail stands in `id`'s block
    /// (see [`Rail::blocked`]).
    pub fn blocked_by(&self, id: TrainId) -> Option<TrainId> {
        self.clear_ahead(id).filter(|&(gap, _)| gap < BLOCK).map(|(_, o)| o)
    }

    /// [r4] (K50) The clear track ahead of `id`'s head, and the train that
    /// ends it: the nearest head or tail of another train standing on
    /// `id`'s route ahead of it, 0 when another train's body already spans
    /// its head. `None` when the line ahead is clear.
    pub fn clear_ahead(&self, id: TrainId) -> Option<(f32, TrainId)> {
        self.clear_ahead_except(id, &[])
    }

    /// [r23-trains] The same, leaving out the trains in `skip` (the ones a
    /// shunting train's own reservation holds: it never waits for them).
    pub fn clear_ahead_except(&self, id: TrainId, skip: &[TrainId]) -> Option<(f32, TrainId)> {
        let me = self.trains.get(id)?;
        let mut best: Option<(f32, TrainId)> = None;
        for (oid, other) in &self.trains {
            // [r41-rail] (second pass) One still waiting to come on at the
            // start of its route is in nobody's way.
            if oid == id || skip.contains(&oid) || other.entering() {
                continue;
            }
            let head = other.head();
            let tail = point_along(&other.poly, other.s - other.length()).0;
            // [r23-trains] Only the stretch of route about this train: a
            // route that doubles back passes the same track twice, and the
            // pass already run (or still to come after a reversal) is not
            // what lies ahead now.
            let (lo, hi) = (me.s - me.length() - 5.0, me.s + 2000.0);
            let line = Stretch::near(&me.poly, lo, hi, &[head, tail], 3.0);
            let on = |p: Vec2| line.project(p).filter(|&(_, d)| d < 3.0).map(|(s, _)| s);
            let (sh, st) = (on(head), on(tail));
            let gap = match (sh, st) {
                // Its body reaches over this train's head.
                (Some(a), Some(b)) if a.min(b) <= me.s && a.max(b) > me.s => Some(0.0),
                _ => [sh, st].into_iter().flatten().filter(|&s| s > me.s).map(|s| s - me.s).min_by(f32::total_cmp),
            };
            if let Some(g) = gap {
                if best.is_none_or(|(b, _)| g < b) {
                    best = Some((g, oid));
                }
            }
        }
        best
    }

    /// [freight] Units of imports waiting out of town for `yard`, and the
    /// number of orders.
    pub fn orders_for(&self, yard: BuildingId) -> (usize, f32) {
        self.orders.iter().filter(|o| o.cargo.from == yard).fold((0, 0.0), |(n, u), o| (n + 1, u + o.cargo.amount))
    }

    /// [freight] Units of imports aboard freight trains for `yard`.
    pub fn aboard_for(&self, yard: BuildingId) -> f32 {
        self.trains.values().flat_map(|t| t.cargo.iter()).filter(|c| c.from == yard).fold(0.0, |a, c| a + c.amount)
    }

    pub fn state(&self, id: TrainId) -> Option<TrainState> {
        let t = self.trains.get(id)?;
        if let Some(at) = t.dwelling_at() {
            return Some(TrainState::Dwelling { at, left: t.dwell });
        }
        if t.held {
            if let Some(by) = self.blocked_by(id) {
                return Some(TrainState::HeldBlock { by: Some(by) });
            }
            if t.hold_point().is_some_and(|h| t.s <= h + 0.5) || t.waiting_single() || self.branch_taken_for(id) {
                return Some(TrainState::HeldBranch);
            }
            return Some(TrainState::HeldBlock { by: None });
        }
        Some(if t.next_stop >= t.stops.len() { TrainState::Leaving } else { TrainState::Running })
    }
}

/// [r23-trains] Whether trains `me` and `o` share a branch (a node off the
/// trunk on both routes; either's route has no such node listed).
/// [r41-rail] On a double branch a train each way has its own track (in,
/// and back out after reversing): only trains the same way share it.
fn shares_branch(me: &Train, o: &Train) -> bool {
    let other_track = me.turn.double_branch && o.turn.double_branch && me.westbound != o.westbound;
    !other_track && (me.turn.branch_nodes.is_empty() || o.turn.branch_nodes.is_empty() || o.turn.branch_nodes.iter().any(|n| me.turn.branch_nodes.contains(n)))
}

/// [r23-trains] Whether two shunts share track: [r41-rail] a point of one
/// lies on the other.
fn shunts_overlap(x: &Shunt, y: &Shunt) -> bool {
    x.points(3.0).into_iter().any(|p| y.distance_to(p) < 3.0) || y.points(3.0).into_iter().any(|p| x.distance_to(p) < 3.0)
}

/// [r41-rail] (third pass) Whether a train `length` long with its head at
/// `h` (arc) has any part over a level crossing: `crossings` are the arcs
/// where each crossing on its route starts and ends.
pub fn over_crossing(crossings: &[(f32, f32)], h: f32, length: f32) -> Option<(f32, f32)> {
    crossings.iter().copied().find(|&(s_in, s_out)| s_out + 1.0 > h - length && s_in - 1.0 < h)
}

/// [r41-rail] (third pass) Where a train `length` long waits for anything
/// (its branch, a single stretch, a claim, another train's claim, the
/// train ahead) at `h` or short of it, with no part of it over a level
/// crossing (the street would stay shut as long as it stands): its head
/// 5 m short of the crossing instead. Never back beyond `floor` (where the
/// train is now, or the reversal before it): there it stands at `floor`.
/// One rule for every place a train is held.
pub fn stand_clear_of(crossings: &[(f32, f32)], h: f32, length: f32, floor: f32) -> f32 {
    let mut h = h;
    for _ in 0..16 {
        let Some((s_in, _)) = over_crossing(crossings, h, length) else { break };
        h = s_in - 5.0;
        if h <= floor {
            return floor;
        }
    }
    h
}

/// [r23-trains] The closest point to `p` on the part of polyline `pts`
/// between arc lengths `lo` and `hi`: its arc length and distance.
pub fn project_on_poly_within(pts: &[Vec2], p: Vec2, lo: f32, hi: f32) -> Option<(f32, f32)> {
    closest_on(pts, pieces_within(pts, lo, hi), p, lo, hi)
}

/// [r44-tick] A straight piece of a polyline: the arc length it starts at,
/// its length and its ends.
#[derive(Clone, Copy)]
struct Piece {
    at: f32,
    len: f32,
    a: Vec2,
    b: Vec2,
}

impl Piece {
    /// Does its box touch the box `lo..hi`?
    #[inline]
    fn touches(&self, lo: Vec2, hi: Vec2) -> bool {
        self.a.min(self.b).cmple(hi).all() && self.a.max(self.b).cmpge(lo).all()
    }
}

/// [r44-tick] The pieces of `pts` that reach between arc lengths `lo` and
/// `hi`, in order.
fn pieces_within(pts: &[Vec2], lo: f32, hi: f32) -> impl Iterator<Item = Piece> + '_ {
    let mut acc = 0.0;
    pts.windows(2)
        .map(move |w| {
            let x = Piece { at: acc, len: w[0].distance(w[1]), a: w[0], b: w[1] };
            acc += x.len;
            x
        })
        // (Arc lengths only grow: nothing past `hi` counts.)
        .take_while(move |x| x.at <= hi)
        .filter(move |x| x.at + x.len >= lo)
}

/// The closest point to `p` on `pieces` of `pts` (`project_on_poly_within`).
fn closest_on(pts: &[Vec2], pieces: impl IntoIterator<Item = Piece>, p: Vec2, lo: f32, hi: f32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    for x in pieces {
        let (t, q) = project_on_segment(p, x.a, x.b);
        let s = (x.at + t * x.len).clamp(lo, hi);
        let q = if (s - (x.at + t * x.len)).abs() > 1e-3 { point_along(pts, s).0 } else { q };
        let d = p.distance(q);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((s, d));
        }
    }
    best
}

/// [r44-tick] `geom::project_on_poly` for many points on one long polyline:
/// its arc length and distance where the polyline passes within `reach` of
/// the point. The lengths along it are worked out once, and only the pieces
/// near a point are looked at closely.
pub fn project_near(pts: &[Vec2], points: impl IntoIterator<Item = Vec2>, reach: f32) -> Vec<Option<(f32, f32)>> {
    let (lo, hi) = (f32::NEG_INFINITY, f32::INFINITY);
    let pieces: Vec<Piece> = pieces_within(pts, lo, hi).collect();
    points
        .into_iter()
        .map(|p| {
            let r = Vec2::splat(reach + 0.1);
            closest_on(pts, pieces.iter().copied().filter(|x| x.touches(p - r, p + r)), p, lo, hi).filter(|&(_, d)| d < reach)
        })
        .collect()
}

/// [r44-tick] A stretch of a polyline many points near one place are held
/// against: its pieces that come within `reach` of a box, read off the
/// polyline once. On a route of a few thousand pieces a shunt's every point
/// went over all of them, for every train and every shunt held, twice a
/// tick (20 ms of each tick on DC2's twelve trains).
struct Stretch<'a> {
    pts: &'a [Vec2],
    pieces: Vec<Piece>,
    lo: f32,
    hi: f32,
}

impl<'a> Stretch<'a> {
    /// The part of `pts` between arc lengths `lo` and `hi` that comes within
    /// `reach` of the box around `about`.
    fn near(pts: &'a [Vec2], lo: f32, hi: f32, about: &[Vec2], reach: f32) -> Self {
        // (A little over, for the rounding in the distances.)
        let r = Vec2::splat(reach + 0.1);
        let (a, b) = about.iter().fold((Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)), |(a, b), &p| (a.min(p), b.max(p)));
        let (a, b) = (a - r, b + r);
        let pieces = pieces_within(pts, lo, hi).filter(|x| x.touches(a, b)).collect();
        Stretch { pts, pieces, lo, hi }
    }

    /// `project_on_poly_within` for a point of the box: the same answer
    /// where that is within `reach`, else none or one further off than that.
    fn project(&self, p: Vec2) -> Option<(f32, f32)> {
        closest_on(self.pts, self.pieces.iter().copied(), p, self.lo, self.hi)
    }
}

impl Rail {
    /// [r23-trains] Whether `id` must wait at its switch: another train is
    /// on a branch they share (a node off the trunk on both routes).
    pub fn branch_busy_for(&self, id: TrainId) -> bool {
        let Some(me) = self.trains.get(id) else { return false };
        // A train behind this one on its way cannot reach the branch first.
        let behind = |o: &Train| project_on_poly_within(&me.poly, o.head(), me.s - 800.0, me.s - 0.5).is_some_and(|(s, d)| d < 3.0 && s < me.s - 0.5);
        // [r41-rail] On a double branch a train each way has its own track
        // (in, and back out after reversing): only trains the same way
        // share it.
        let shared = |o: &Train| shares_branch(me, o);
        // [r41-rail] (fix pass) A train loading at a yard off the branch's
        // track gives the branch back (`Train::parked`), but not to a
        // train that would call there too: that one would stand in the
        // branch waiting for the loading track, and the one loading could
        // not get out past it.
        let same_yard = |o: &Train| o.on_loading_track().is_some_and(|y| me.turn.yards.iter().any(|m| m.2 == y));
        // [r41-rail] Trains come to a branch from both ends of the line now:
        // one already standing at its hold point goes first, the one that
        // has stood longest when both stand (the one listed first when
        // they came at once), so no train waits there for ever behind
        // trains that keep coming the other way.
        let standing = |t: &Train| t.v < 0.1 && t.hold_point().is_some_and(|h| (t.s - h).abs() <= 0.5);
        let short = me.hold_point().is_some_and(|h| me.s <= h + 0.5);
        let first = |oid: TrainId, o: &Train| !standing(me) || o.queued > me.queued || (o.queued == me.queued && oid < id);
        self.trains.iter().any(|(oid, o)| oid != id && shared(o) && ((o.claims_branch() && !behind(o)) || (short && standing(o) && first(oid, o)) || same_yard(o)))
    }

    /// [r41-rail] (fix pass) Whether train `id`, done loading on a yard's
    /// loading track off its branch's track, must stay there: another train
    /// went in past it while it loaded and holds the branch still. (It holds
    /// the branch again from the end of its call, so no more go in.)
    pub fn branch_taken_for(&self, id: TrainId) -> bool {
        let Some(me) = self.trains.get(id) else { return false };
        let called = me.on_loading_track().is_some_and(|y| me.stops[..me.next_stop.min(me.stops.len())].iter().any(|s| s.0 == y));
        if me.dwell > 0.0 || !called || me.branch.is_none() {
            return false;
        }
        self.trains.iter().any(|(oid, o)| oid != id && shares_branch(me, o) && o.claims_branch())
    }
    /// [r41-rail] (second pass) The single stretches of the main line,
    /// once a tick before the trains move: a train coming up to one (within
    /// [`SHUNT_ASK`] of its hold point) gets it for its way unless a train
    /// the other way holds an overlapping stretch, or stands waiting for one
    /// and has waited longer (then trains its own way stop coming, the
    /// stretch empties and the other way goes). A train already past its
    /// hold point has it (it could not stop). Same-way trains follow each
    /// other over it on the block (`clear_ahead`).
    pub fn grant_singles(&mut self) {
        let ids: Vec<TrainId> = self.trains.keys().collect();
        for id in ids {
            let t = &self.trains[id];
            let Some(k) = t.next_single() else { continue };
            let sg = &t.turn.singles[k];
            if sg.granted || t.s < sg.hold - SHUNT_ASK {
                continue;
            }
            let past = t.s > sg.hold + 0.5;
            let standing = |o: &Train| o.v < 0.1 && o.waiting_single() && o.next_single().is_some_and(|j| (o.s - o.turn.singles[j].hold).abs() <= 0.5);
            let me_standing = standing(t);
            let blocked = self.trains.iter().any(|(oid, o)| {
                oid != id
                    && o.next_single().is_some_and(|j| {
                        let x = &o.turn.singles[j];
                        x.dir.dot(sg.dir) < 0.0 && shunts_overlap(&x.claim, &sg.claim) && (x.granted || (standing(o) && (!me_standing || o.turn.single_wait > t.turn.single_wait || (o.turn.single_wait == t.turn.single_wait && oid < id))))
                    })
            });
            if past || !blocked {
                self.trains[id].turn.singles[k].granted = true;
            }
        }
    }

    /// [r23-trains] The shunts reserved now: the train holding each and the
    /// track it holds. Other trains are held short of these.
    pub fn active_shunts(&self) -> Vec<(TrainId, Shunt)> {
        self.trains.iter().filter_map(|(id, t)| t.turn.reserved.and_then(|i| t.turn.shunts.get(i as usize)).map(|sh| (id, sh.clone()))).collect()
    }

    /// [r23-trains] The block reservation of shunts, once a tick before the
    /// trains move. A train keeps its shunt until its tail is clear of it.
    /// One coming up to its next shunt (within [`SHUNT_ASK`] of where it
    /// would wait for it, not standing at a call, past its branch's hold)
    /// gets it only when no other train stands on that track and no other
    /// reserved shunt overlaps it; until then it waits clear of that track
    /// (`Shunt::wait`). So a shunt never starts with a train on its track,
    /// and a train already on it is never held there.
    pub fn reserve_shunts(&mut self) {
        let ids: Vec<TrainId> = self.trains.keys().collect();
        for id in ids {
            let t = &self.trains[id];
            let next = t.next_shunt();
            // Kept until its tail is clear; given back while it has not
            // started it and must wait for its branch (a train on the branch
            // may be coming out onto the shunt's track).
            let waiting = next.is_some_and(|i| t.s < t.turn.shunts[i].from - 1.0 && t.hold_point().is_none_or(|h| t.turn.shunts[i].to >= h)) && t.branch.is_some_and(|(sw, _)| t.s <= sw + 0.5) && self.branch_busy_for(id);
            // [r41-rail] (fix pass) Nor on its way out of a yard's loading
            // track while another train is still in the branch.
            let waiting = waiting || self.branch_taken_for(id);
            if t.turn.reserved.is_some_and(|i| Some(i as usize) != next) || waiting {
                self.trains[id].turn.reserved = None;
            }
            let t = &self.trains[id];
            let Some(i) = next.filter(|_| t.turn.reserved.is_none()) else { continue };
            let sh = t.turn.shunts[i].clone();
            // Already into it (it could not stop short): it has it.
            let into = t.s >= sh.from - 1.0;
            // [r41-rail] A claim short of its branch's hold point (a
            // crossover on the double line on the way there) is asked for
            // without waiting for the branch.
            // [r41-rail] (fix pass) Nor one it reaches only after a call
            // (the way out of a yard's loading track): asked for on the way
            // in, it was held through the whole call, and the trains on the
            // line beside it waited that long.
            let calls_first = t.stops.get(t.next_stop).is_some_and(|st| st.1 < sh.from - 1.0);
            let asking = t.s >= sh.wait - SHUNT_ASK && t.dwelling_at().is_none() && !calls_first && t.hold_point().is_none_or(|h| t.s > h + 0.5 || sh.to < h);
            if !into && (!asking || waiting) {
                continue;
            }
            let clear = !self.trains.keys().any(|o| o != id && self.train_on_track(o, &sh));
            let free = !self.trains.iter().any(|(o, ot)| o != id && ot.turn.reserved.and_then(|j| ot.turn.shunts.get(j as usize)).is_some_and(|x| shunts_overlap(x, &sh)));
            if into || clear && free {
                self.trains[id].turn.reserved = Some(i as u8);
            }
        }
    }

    /// [r23-trains] Where train `id` must stand for shunt `sh` held by
    /// train `by`: short of the shunt's track (a safe gap before it, and
    /// clear of the track the shunting train runs on after it), or where it
    /// stands when it is already closer. `None` when the shunt is not on its
    /// way ahead, or its body is already on the shunt's track (it is never
    /// held there: the shunt was reserved with it clear, so it is leaving).
    pub fn shunt_hold(&self, id: TrainId, by: TrainId, sh: &Shunt) -> Option<f32> {
        let me = self.trains.get(id)?;
        let (lo, hi) = (me.s, me.s + 2000.0);
        let track = sh.points(4.0);
        let line = Stretch::near(&me.poly, lo, hi, &track, 3.0);
        // (Most shunts are nowhere on its way: known before the rest.)
        if line.pieces.is_empty() || self.train_on_track(id, sh) || self.leads_on_approach(id, by, sh) {
            return None;
        }
        let near = track.iter().filter_map(|&p| line.project(p).filter(|&(_, d)| d < 3.0).map(|(s, _)| s)).min_by(f32::total_cmp)?;
        if me.s >= near - 1.0 {
            return None;
        }
        let mut at = near - SAFE_GAP - 10.0;
        // Clear of where the shunting train goes next (a branch beside the
        // line at a turnout).
        if let Some(o) = self.trains.get(by) {
            let next: Vec<Piece> = pieces_within(&o.poly, sh.from, sh.to + 300.0).collect();
            let fouls = |s: f32| closest_on(&o.poly, next.iter().copied(), point_along(&me.poly, s).0, sh.from, sh.to + 300.0).is_some_and(|(_, d)| d < SHUNT_FOUL);
            let mut k = 0;
            while fouls(at) && k < 40 && at > me.s {
                at -= 4.0;
                k += 1;
            }
        }
        Some(at.max(me.s))
    }

    /// [r23-trains] (second review) Whether train `id` runs ahead of the
    /// shunting train `by` on its approach to shunt `sh`, the same way: its
    /// tail lies on `by`'s route between `by`'s head and the switch. Such a
    /// leader goes through first: it is never held for the shunt, and the
    /// shunting train always sees it (it ran into the tail of one it
    /// ignored).
    pub fn leads_on_approach(&self, id: TrainId, by: TrainId, sh: &Shunt) -> bool {
        let (Some(me), Some(o)) = (self.trains.get(id), self.trains.get(by)) else { return false };
        // Already at or past the switch: no approach left.
        if o.s - 0.5 >= sh.from + 1.0 {
            return false;
        }
        let (tail, dir) = point_along(&me.poly, me.s - me.length());
        project_on_poly_within(&o.poly, tail, o.s - 0.5, sh.from + 1.0).is_some_and(|(s, d)| d < 3.0 && point_along(&o.poly, s).1.dot(dir) > 0.5)
    }

    /// [r23-trains] Whether any part of train `id` stands on the track
    /// `sh` holds (within 3 m of it).
    pub fn train_on_track(&self, id: TrainId, sh: &Shunt) -> bool {
        let Some(t) = self.trains.get(id) else { return false };
        let n = (t.length() / 4.0).ceil() as usize + 1;
        (0..=n).any(|k| {
            let p = point_along(&t.poly, t.s - t.length() * k as f32 / n as f32).0;
            sh.distance_to(p) < 3.0
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod near_line_tests {
    use super::*;

    /// A line that bends, doubles back beside itself and has a zero-length
    /// piece in it.
    fn line() -> Vec<Vec2> {
        let mut pts: Vec<Vec2> = (0..400).map(|k| Vec2::new(k as f32 * 11.0, (k as f32 * 0.21).sin() * 90.0)).collect();
        pts.push(pts[399]);
        pts.extend((0..400).rev().map(|k| Vec2::new(k as f32 * 11.0, (k as f32 * 0.21).sin() * 90.0 + 4.0)));
        pts
    }

    fn points() -> impl Iterator<Item = Vec2> {
        (0..600u64).map(|k| {
            let r = |s: u64, m: f32| (crate::hash::mix(k, s) % 10_000) as f32 / 10_000.0 * m;
            Vec2::new(r(1, 4500.0) - 50.0, r(2, 220.0) - 110.0)
        })
    }

    /// [r44-tick] Many points held against one line at once find what each
    /// alone finds against all of it, where the line passes within reach.
    #[test]
    fn points_near_a_line_are_placed_as_against_all_of_it() {
        let pts = line();
        let all: Vec<Vec2> = points().collect();
        let found = project_near(&pts, all.iter().copied(), 3.0);
        assert!(found.iter().flatten().count() > 20, "some lie on it");
        for (p, f) in all.iter().zip(found) {
            assert_eq!(f, crate::geom::project_on_poly(&pts, *p).filter(|&(_, d)| d < 3.0), "{p:?}");
        }
    }

    /// [r44-tick] And on a stretch of it: a stretch read off once for the
    /// points of a box answers as a look along the whole line for each.
    #[test]
    fn a_stretch_read_once_answers_as_the_line_does() {
        let pts = line();
        // The rule as it stood: every piece between the two arc lengths.
        let plain = |p: Vec2, lo: f32, hi: f32| {
            let (mut best, mut acc): (Option<(f32, f32)>, f32) = (None, 0.0);
            for w in pts.windows(2) {
                let len = w[0].distance(w[1]);
                if acc + len >= lo && acc <= hi {
                    let (t, q) = project_on_segment(p, w[0], w[1]);
                    let s = (acc + t * len).clamp(lo, hi);
                    let q = if (s - (acc + t * len)).abs() > 1e-3 { point_along(&pts, s).0 } else { q };
                    let d = p.distance(q);
                    if best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((s, d));
                    }
                }
                acc += len;
            }
            best
        };
        let all: Vec<Vec2> = points().collect();
        for (k, some) in all.chunks(20).enumerate() {
            let (lo, hi) = (k as f32 * 300.0 - 100.0, k as f32 * 300.0 + 1900.0);
            let near = Stretch::near(&pts, lo, hi, some, 3.0);
            for &p in some {
                assert_eq!(project_on_poly_within(&pts, p, lo, hi), plain(p, lo, hi), "{p:?}");
                assert_eq!(near.project(p).filter(|x| x.1 < 3.0), plain(p, lo, hi).filter(|x| x.1 < 3.0), "{p:?} from {lo} to {hi}");
            }
        }
    }
}
