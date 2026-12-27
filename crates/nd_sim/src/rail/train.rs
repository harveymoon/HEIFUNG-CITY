//! Trains: their kinds, consists, calls and states, and the stretch of
//! track they occupy.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrainKind {
    Passenger,
    Freight,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Train {
    pub kind: TrainKind,
    /// Coaches or wagons behind the locomotive.
    pub cars: u8,
    pub nodes: Vec<NodeId>,
    pub poly: Vec<Vec2>,
    /// Head of the locomotive along the polyline, now and last tick.
    pub s: f32,
    #[serde(default)]
    pub prev_s: f32,
    pub speed: f32,
    /// Stops in order: the facility and where along the polyline it is.
    pub stops: Vec<(BuildingId, f32)>,
    pub next_stop: usize,
    pub dwell: f32,
    pub passengers: Vec<CitizenId>,
    pub cargo: Vec<Cargo>,
    pub color: u8,
    /// Standing because the block ahead is taken.
    pub held: bool,
    /// Arc range of the route that is off the trunk. Branches are single
    /// track with no passing loops, so one train holds the branch at a time.
    pub branch: Option<(f32, f32)>,
    /// [train-inspect] Units of the town's exports a freight train has
    /// picked up at the yards it called at, on their way out of town.
    #[serde(default)]
    pub exports: f32,
    /// [train-inspect] Units of imports a freight train has set down so far.
    #[serde(default)]
    pub unloaded: f32,
    /// [r4] (K50) Speed now, m/s: up to the line speed `speed`, braking to
    /// a stand at calls, the switch and behind another train.
    #[serde(default)]
    pub v: f32,
    /// [r4] (K33) The length of the stand it is making now (traffic
    /// seconds): a freight train stands as long as its cranes take.
    #[serde(default)]
    pub dwell_total: f32,
    /// [r4] (K33) The shipping containers on a freight train's wagons, and
    /// the ones being lifted off or on at the yard it stands at.
    #[serde(default)]
    pub boxes: Vec<super::BoxLoad>,
    /// [r23-trains] Where the route doubles back and how the train is
    /// facing: a train never turns round in its own length; it stands and
    /// changes direction.
    #[serde(default)]
    pub turn: Turn,
    /// [r41-rail] Running through town from the east end of the line to
    /// the west (on its own track of a double line: the other one).
    #[serde(default)]
    pub westbound: bool,
    /// [r41-rail] Traffic seconds it has stood at its branch's hold point
    /// so far (0 elsewhere): the longest waiting goes onto the branch first.
    #[serde(default)]
    pub queued: f32,
}

/// [r23-trains] A train reversing. Where its route doubles back (a dead
/// end, or a branch that leaves the line the wrong way for where it goes
/// next) it comes to a stand, the driver changes ends and it sets off the
/// other way, the vehicles keeping their places on the track: the end that
/// was last now leads. Off the trunk, onto a branch that faces away, the
/// route runs on past the switch for a train length (a shunt) so the whole
/// train clears it before reversing; the train is then propelled into the
/// branch or out of it, the locomotive at the back, and the next reversal
/// puts it at the front again for the run out of town.
///
/// `s` is always the leading end along the route; the train occupies
/// `[s - length, s]`. Reversing at `f`, the leading end jumps to `f +
/// length`, which on an out-and-back route is where its last vehicle stands.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Turn {
    /// Arcs along the route where it doubles back, in order.
    pub folds: Vec<f32>,
    /// The locomotive is at the back (the train is propelled).
    pub reversed: bool,
    /// Traffic seconds left standing while the driver changes ends.
    pub wait: f32,
    /// Reversals made so far.
    pub made: u8,
    /// The shunts onto the trunk past a switch: the stretch of the route
    /// they take (arcs) and the track they hold (the switch and the far end).
    pub shunts: Vec<Shunt>,
    /// The route's nodes off the trunk: trains sharing one hold the branch
    /// one at a time.
    pub branch_nodes: Vec<NodeId>,
    /// How far short of its branch's start the train waits while the
    /// branch is busy (a shunt's length when the branch has a shunt).
    pub hold: f32,
    /// [r23-trains] The shunt whose track this train holds (an index into
    /// `shunts`): granted only while no other train stands on it, and
    /// kept until its tail is clear of it again. Other trains are held
    /// short of a reserved shunt; a train never starts one it has not got.
    #[serde(default)]
    pub reserved: Option<u8>,
    /// [r41-rail] Its branch is double track all along: a train each way
    /// keeps to its own track in and out of it, so only trains the same
    /// way hold it one at a time (`Rail::branch_busy_for`).
    #[serde(default)]
    pub double_branch: bool,
    /// [r41-rail] (second pass) The single-track stretches of the main line
    /// on its route, in order (`Single`).
    #[serde(default)]
    pub singles: Vec<Single>,
    /// [r41-rail] (second pass) Traffic seconds it has stood at a single
    /// stretch's hold point so far: the longest waiting goes first.
    #[serde(default)]
    pub single_wait: f32,
    /// [r41-rail] (fix pass) The yards' loading tracks it runs through
    /// (`RunningLine::yards`): the arcs where it stands clear of both
    /// turnouts, and the yard.
    #[serde(default)]
    pub yards: Vec<(f32, f32, BuildingId)>,
}

/// [r41-rail] (second pass) A single-track stretch of the main line on a
/// train's route (between double stretches: the passing loops), worked
/// both ways. Before it goes on, a train holds the whole stretch for its
/// way (`granted`, `Rail::grant_singles`): trains the same way follow each
/// other over it, a train the other way waits at `hold` on the double
/// track before it until the stretch is clear. So two trains never meet
/// head on there, and both ways are served.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Single {
    /// The stretch (arcs of the route) and the track it holds.
    pub claim: Shunt,
    /// Where the train stands while the stretch is held the other way.
    pub hold: f32,
    /// The way it runs over the stretch (from its start to its end).
    pub dir: Vec2,
    #[serde(default)]
    pub granted: bool,
}

/// [r41-rail] (second pass) Single stretches with less double track than
/// this between them are held as one (a train waiting between them would
/// stand with its tail still on the first).
pub const SINGLE_JOIN: f32 = SHUNT_CLEAR + 60.0;
/// [r41-rail] (second pass) How far short of a single stretch a train
/// waits for it: on its own track, clear of the one coming off it.
pub const SINGLE_HOLD_GAP: f32 = 10.0;

/// [r23-trains] A shunt past a switch: the train runs on along the line it
/// joins until it is clear of the switch, stands and reverses. `from`..`to`
/// is that stretch of the route (arcs), `a` the switch and `b` the far end.
/// [r41-rail] Any stretch of its route a train must hold alone before it
/// goes is one: a shunt, a crossover from one track of a double line to the
/// other (or a run along the far track past a yard), and joining a double
/// line from a branch. `track` is the track it holds (the route's own
/// points over `from`..`to`); `a` and `b` its ends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shunt {
    pub from: f32,
    pub to: f32,
    pub a: Vec2,
    pub b: Vec2,
    #[serde(default)]
    pub track: Vec<Vec2>,
    /// [r23-trains] Where the train waits for the shunt's track (arc): the
    /// last point before the switch at least [`SHUNT_FOUL`] off its track,
    /// so a train passing on it is never fouled by the one waiting.
    #[serde(default)]
    pub wait: f32,
}

/// [r23-trains] How far off a shunt's track a train waiting for it stands
/// (its head), so trains passing on that track clear it.
pub const SHUNT_FOUL: f32 = 6.0;
/// [r23-trains] How far ahead of its waiting point a train asks for its
/// shunt's track.
pub const SHUNT_ASK: f32 = 300.0;

/// [r23-trains] Seconds (traffic) a train stands at a reversal while the
/// driver changes ends and the brakes are tested.
pub const TURN_SECONDS: f32 = 16.0;
/// [r23-trains] How far a shunt runs past the switch: the longest train
/// and a margin, so any train clears the switch.
pub const SHUNT_CLEAR: f32 = LOCO_LEN + MAX_WAGONS as f32 * (WAGON_LEN + COUPLING) + 15.0;

impl Shunt {
    /// [r41-rail] The stretch of `poly` from `from` to `to` held as one.
    pub fn along(poly: &[Vec2], from: f32, to: f32) -> Shunt {
        let track = sub_path(poly, from, to);
        let (a, b) = (track[0], *track.last().expect("a path has ends"));
        Shunt { from, to, a, b, track, wait: from - 2.0 }
    }

    /// [r41-rail] How far `p` is from the track it holds.
    pub fn distance_to(&self, p: Vec2) -> f32 {
        if self.track.len() < 2 {
            return crate::geom::project_on_segment(p, self.a, self.b).1.distance(p);
        }
        self.track.windows(2).map(|w| crate::geom::project_on_segment(p, w[0], w[1]).1.distance(p)).fold(f32::INFINITY, f32::min)
    }

    /// [r41-rail] Points along the track it holds, no more than `step`
    /// apart.
    pub fn points(&self, step: f32) -> Vec<Vec2> {
        let track: Vec<Vec2> = if self.track.len() >= 2 { self.track.clone() } else { vec![self.a, self.b] };
        let mut out = vec![track[0]];
        for w in track.windows(2) {
            let k = (w[0].distance(w[1]) / step).ceil().max(1.0) as usize;
            out.extend((1..=k).map(|j| w[0].lerp(w[1], j as f32 / k as f32)));
        }
        out
    }
}

impl Train {
    pub fn car_len(&self) -> f32 {
        match self.kind {
            TrainKind::Passenger => COACH_LEN,
            TrainKind::Freight => WAGON_LEN,
        }
    }

    pub fn length(&self) -> f32 {
        LOCO_LEN + self.cars as f32 * (self.car_len() + COUPLING)
    }

    /// [freight] Units a freight train's wagons hold, and how much is
    /// aboard now (imports still to set down and exports picked up).
    pub fn freight_capacity(&self) -> f32 {
        self.cars as f32 * WAGON_CAPACITY
    }

    pub fn freight_aboard(&self) -> f32 {
        self.cargo.iter().map(|c| c.amount).sum::<f32>() + self.exports
    }

    pub fn total(&self) -> f32 {
        path_length(&self.poly)
    }

    pub fn head(&self) -> Vec2 {
        point_along(&self.poly, self.s).0
    }

    /// [r4] Traffic seconds to run `d` metres from the speed it has now,
    /// picking up speed at [`ACCEL`] to the line speed (no braking: a
    /// crossing ahead is run over, not stopped at).
    pub fn seconds_to(&self, d: f32) -> f32 {
        let (v0, vmax) = (self.v.clamp(0.0, self.speed.max(0.1)), self.speed.max(0.1));
        let t_acc = (vmax - v0) / ACCEL;
        let d_acc = (v0 + vmax) * 0.5 * t_acc;
        if d <= d_acc {
            // v0 t + a t² / 2 = d
            (-v0 + (v0 * v0 + 2.0 * ACCEL * d.max(0.0)).sqrt()) / ACCEL
        } else {
            t_acc + (d - d_acc) / vmax
        }
    }

    /// [r23-trains] Where the train waits while its branch is busy.
    pub fn hold_point(&self) -> Option<f32> {
        self.branch.map(|(a, _)| (a - self.turn.hold).max(0.0))
    }

    /// [r23-trains] Holding its branch: past the point where it would have
    /// waited for it, and not yet clear of it. Two trains never meet head
    /// on on single track, so a train that has passed its hold point has
    /// the branch.
    /// [r41-rail] (fix pass) Not while it loads on a yard's loading track
    /// off the branch's track (`parked`): other trains may run in past it
    /// meanwhile, and it waits for them to be out before it leaves
    /// (`Rail::branch_taken_for`).
    pub fn claims_branch(&self) -> bool {
        self.hold_point().is_some_and(|h| self.s > h + 0.5) && self.branch.is_some_and(|(_, b)| self.s - self.length() < b) && !self.parked()
    }

    /// [r41-rail] (fix pass) The yard whose loading track the whole train
    /// stands on, clear of both its turnouts.
    pub fn on_loading_track(&self) -> Option<BuildingId> {
        let tail = self.s - self.length();
        self.turn.yards.iter().find(|(lo, hi, _)| tail >= lo - 0.5 && self.s <= hi + 0.5).map(|y| y.2)
    }

    /// [r41-rail] (fix pass) Loading on a yard's loading track: off the
    /// running track, its call not yet done. [r47-small] Not where it stands
    /// on the shunt it turns back on past the yard: it holds that stretch of
    /// the running track all the while. (It gave the branch back there: a
    /// train that went in stood before the shunt, the one loading waited for
    /// that one to be out, and neither ever left.)
    pub fn parked(&self) -> bool {
        let into_its_shunt = self.turn.reserved.and_then(|i| self.turn.shunts.get(i as usize)).is_some_and(|sh| self.s >= sh.from - 1.0);
        self.dwell > 0.0 && self.on_loading_track().is_some() && !into_its_shunt
    }

    /// On a branch right now.
    pub fn on_branch(&self) -> bool {
        self.branch.is_some_and(|(a, b)| self.s > a && self.s - self.length() < b)
    }

    /// [r41-rail] (second pass) The next single stretch it has still to
    /// run or clear (its tail not yet past its end).
    pub fn next_single(&self) -> Option<usize> {
        let tail = self.s - self.length();
        self.turn.singles.iter().position(|x| tail < x.claim.to + 1.0)
    }

    /// [r41-rail] (second pass) Standing (or about to stand) at a single
    /// stretch's hold point: the stretch is not yet its own.
    pub fn waiting_single(&self) -> bool {
        self.next_single().is_some_and(|k| !self.turn.singles[k].granted && self.s <= self.turn.singles[k].hold + 0.5)
    }

    /// [r41-rail] (second pass) Still at the very start of its route,
    /// waiting there for a single stretch it starts on: not on the map
    /// yet, so in nobody's way (a train leaving town runs off past it).
    pub fn entering(&self) -> bool {
        self.s < 0.5 && self.waiting_single()
    }

    /// The train has run its route to the end.
    pub fn finished(&self) -> bool {
        self.next_stop >= self.stops.len() && self.s >= self.total() - 0.5
    }

    /// Centre and heading of vehicle `k` (0 is the locomotive).
    pub fn vehicle_pose(&self, k: usize) -> (Vec2, f32) {
        self.vehicle_pose_at(k, self.s)
    }

    /// The same with the leading end at `s`: between ticks the renderer
    /// blends. The heading is the way the vehicle's own front faces: a
    /// propelled train's locomotive is last and faces back.
    pub fn vehicle_pose_at(&self, k: usize, s: f32) -> (Vec2, f32) {
        let len = if k == 0 { LOCO_LEN } else { self.car_len() };
        let back = if k == 0 { 0.0 } else { LOCO_LEN + COUPLING + (k as f32 - 1.0) * (self.car_len() + COUPLING) };
        // [r23-trains] Reversed, the last vehicle leads: vehicle k's front
        // (the end towards the locomotive's front) is `back` from the far end.
        let s_front = if self.turn.reversed { s - (self.length() - back - len) } else { s - back };
        let (a, _) = point_along(&self.poly, s_front);
        let (b, _) = point_along(&self.poly, s_front - len);
        let d = (a - b).normalize_or_zero();
        let h = d.y.atan2(d.x);
        ((a + b) * 0.5, if self.turn.reversed { h + std::f32::consts::PI } else { h })
    }

    /// [r23-trains] The next place ahead of the leading end where the route
    /// doubles back, if any.
    pub fn next_fold(&self) -> Option<f32> {
        self.turn.folds.iter().copied().find(|&f| f > self.s - 0.01)
    }

    /// [r23-trains] The next shunt the train has still to make or clear
    /// (its tail not yet past the end of it).
    pub fn next_shunt(&self) -> Option<usize> {
        let tail = self.s - self.length();
        self.turn.shunts.iter().position(|sh| tail < sh.to + 1.0)
    }

    /// [r23-trains] Reverse at the fold the train stands at: the last
    /// vehicle leads now, from where it stands.
    pub fn reverse_here(&mut self) {
        self.s += self.length();
        self.prev_s = self.s;
        self.v = 0.0;
        self.turn.reversed = !self.turn.reversed;
        self.turn.wait = TURN_SECONDS;
        self.turn.made = self.turn.made.saturating_add(1);
    }
}

/// [train-inspect] A call a train has still to make: the stop, where it is
/// along the route, and about how many sim minutes until the train is there
/// (running time at line speed plus the stand at each call on the way; a
/// signal or a busy branch can make it later).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub stop: BuildingId,
    pub s: f32,
    pub minutes: f32,
}

/// [train-inspect] What a train is doing right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrainState {
    /// Standing at a stop, with this many traffic seconds left.
    Dwelling { at: BuildingId, left: f32 },
    /// Stopped at a signal: the block ahead is taken (by this train, when
    /// it can be told).
    HeldBlock { by: Option<TrainId> },
    /// Waiting at the switch while another train is on the single-track branch.
    HeldBranch,
    /// Under way to its next call.
    Running,
    /// Every call made: running on out of town at the end of the line.
    Leaving,
}

impl Train {
    /// The calls still ahead, in order, skipping stops `alive` says are gone
    /// (the train runs past those). A stop the train stands at now is done,
    /// not ahead. `dwell` is the stand at each call in traffic seconds (the
    /// railway's [`DWELL_SECONDS`], the metro's own), and `seconds_per_tick`
    /// turns traffic seconds into sim minutes.
    pub fn calls_ahead(&self, dwell: f32, seconds_per_tick: f32, alive: impl Fn(BuildingId) -> bool) -> Vec<Call> {
        self.timetable(dwell, seconds_per_tick, alive).0
    }

    /// Sim minutes until the train runs off the end of its route, at line
    /// speed with a stand at each call on the way.
    pub fn minutes_to_end(&self, dwell: f32, seconds_per_tick: f32, alive: impl Fn(BuildingId) -> bool) -> f32 {
        self.timetable(dwell, seconds_per_tick, alive).1
    }

    pub(super) fn timetable(&self, dwell: f32, seconds_per_tick: f32, alive: impl Fn(BuildingId) -> bool) -> (Vec<Call>, f32) {
        let tick = seconds_per_tick.max(0.01);
        let speed = self.speed.max(0.1);
        let mut secs = 0.0f32;
        let mut s = self.s;
        let mut first = self.next_stop;
        if self.dwell > 0.0 {
            secs += self.dwell;
            first += 1;
        }
        let mut calls = Vec::new();
        for &(stop, at) in self.stops.iter().skip(first) {
            if !alive(stop) {
                continue;
            }
            secs += (at - s).max(0.0) / speed;
            calls.push(Call { stop, s: at, minutes: secs / tick });
            // [r23-trains] A freight train stands at a yard as long as its
            // cranes take: the imports it brings there (exports are not
            // known until it calls).
            secs += match self.kind {
                TrainKind::Freight => yard_call_seconds_for(self.boxes.iter().filter(|b| b.yard == Some(stop) && b.lift == Lift::Aboard).count()).max(dwell),
                TrainKind::Passenger => dwell,
            };
            s = s.max(at);
        }
        secs += (self.total() - s).max(0.0) / speed;
        (calls, secs / tick)
    }

    /// The stop the train stands at, if it is standing at one.
    pub fn dwelling_at(&self) -> Option<BuildingId> {
        (self.dwell > 0.0).then(|| self.stops.get(self.next_stop).map(|s| s.0)).flatten()
    }

    /// The stops already called at (or run past), in order.
    pub fn calls_made(&self) -> &[(BuildingId, f32)] {
        &self.stops[..self.next_stop.min(self.stops.len())]
    }

    /// The rest of the route from the head at `s` to the end, and the part
    /// already run from the start to `s`.
    pub fn route_ahead(&self, s: f32) -> Vec<Vec2> {
        sub_path(&self.poly, s, self.total())
    }

    pub fn route_behind(&self, s: f32) -> Vec<Vec2> {
        sub_path(&self.poly, 0.0, s)
    }
}

/// [train-inspect] The stretch of a polyline between arc lengths `s0` and
/// `s1` (clamped to it, in order): the points at both ends and every vertex
/// strictly between.
pub fn sub_path(pts: &[Vec2], s0: f32, s1: f32) -> Vec<Vec2> {
    if pts.is_empty() {
        return Vec::new();
    }
    let total = path_length(pts);
    let (s0, s1) = (s0.min(s1).clamp(0.0, total), s0.max(s1).clamp(0.0, total));
    let mut out = vec![point_along(pts, s0).0];
    let mut acc = 0.0;
    for w in pts.windows(2) {
        acc += w[0].distance(w[1]);
        if acc > s0 && acc < s1 {
            out.push(w[1]);
        }
    }
    out.push(point_along(pts, s1).0);
    out
}

/// [r23-trains] Whether the route retraces itself for `len` metres either
/// side of every point where it doubles back (a dead end, or a shunt run
/// past a switch and back): a train `len` long reversing there keeps its
/// vehicles on the track they stand on. A fold that does not (a sharp
/// switch between two branches) would jump the train from one to the other.
pub fn folds_retrace(pts: &[Vec2], len: f32) -> bool {
    let total = path_length(pts);
    fold_points(pts).into_iter().all(|f| {
        let reach = len.min(f).min(total - f);
        let mut d = 2.0;
        while d < reach {
            if point_along(pts, f - d).0.distance(point_along(pts, f + d).0) > 2.5 {
                return false;
            }
            d += 2.0;
        }
        true
    })
}

/// [r23-trains] Arc lengths of every point where `pts` doubles back on
/// itself, in order.
pub fn fold_points(pts: &[Vec2]) -> Vec<f32> {
    let mut out = Vec::new();
    let mut s = -1.0;
    while let Some(f) = turn_point_after(pts, s) {
        out.push(f);
        s = f;
    }
    out
}

/// [r4] (K33) Arc length of the first point after `s` where `pts` doubles
/// back on itself (a spur's end, where a train turns round), if any.
pub fn turn_point_after(pts: &[Vec2], s: f32) -> Option<f32> {
    let mut acc = 0.0;
    for i in 1..pts.len().saturating_sub(1) {
        acc += pts[i - 1].distance(pts[i]);
        let (a, b) = ((pts[i] - pts[i - 1]).normalize_or_zero(), (pts[i + 1] - pts[i]).normalize_or_zero());
        if acc > s + 0.01 && a.dot(b) < -0.5 {
            return Some(acc);
        }
    }
    None
}
