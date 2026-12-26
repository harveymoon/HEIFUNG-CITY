//! [r27-yield] (PT31-26) Which movements through a junction really meet:
//! the conflict table between its connectors (paths that cross, or merge
//! into the same exit lane), and whom a driver about to enter one must let
//! go first.
//!
//! Before this a driver at a junction without signals gave way to anyone
//! in the junction box from another approach, whatever their path, to any
//! main-road car coming whatever it would do there, and a left turner to
//! any oncoming car going straight or right, even into another exit lane.
//! Harvey's DC2 (day 57): a motorcycle going straight on at the Lotus
//! Skyway ramp terminal (node 4163) stood 50 s "giving way" to one queued
//! in the box on a turn the other way, and 28% of all the time private
//! cars stood was spent giving way. Now a driver gives way only to a
//! vehicle whose movement crosses or merges into its own, and only while
//! that vehicle is in the conflict area or moving towards it and close.

use super::*;

/// Paths closer than this (centre lines, metres) touch: two cars side by
/// side need about their width apart.
const TOUCH: f32 = 1.8;
/// Metres a vehicle's body counts as in a conflict area on either side of
/// the point (half a car's width and a little).
const AREA: f32 = 1.5;
/// A vehicle coming along the main road is let by when it reaches the
/// point within this many seconds, or is this close (metres).
const COMING_MIN: f32 = 8.0;

/// How two movements meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    /// Their paths cross inside the junction.
    Cross,
    /// They end in the same exit lane.
    Merge,
}

/// One connector another meets: where along each path.
#[derive(Clone, Copy, Debug)]
pub struct Conflict {
    pub other: LaneId,
    /// Metres along this connector of the conflict point.
    pub at: f32,
    /// Metres along the other connector.
    pub other_at: f32,
    pub kind: ConflictKind,
}

/// Which give-way rule held a car (for the census and the panel).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YieldRule {
    /// A stop sign: standing at the line first.
    Stop,
    /// A vehicle in the junction box.
    Box,
    /// A side road letting a main-road vehicle by.
    MainRoad,
    /// A left turn letting the oncoming stream by.
    Oncoming,
}

/// The kind of junction, for the census.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JunctionKind {
    Signals,
    Roundabout,
    /// A highway carriageway meets here (a merge or a split).
    Highway,
    /// A slip road meets streets: a ramp terminal.
    RampTerminal,
    /// A main road and side roads.
    Priority,
    /// Equal roads.
    Open,
}

/// [r27-yield] One car standing to give way, as the census sees it.
#[derive(Clone, Debug)]
pub struct YieldSample {
    pub rule: YieldRule,
    pub node: NodeId,
    pub junction: JunctionKind,
    /// The connector the car is about to take, and its turn.
    pub conn: LaneId,
    pub turn: i8,
    /// The vehicle it gives way to, its connector (when known) and its turn.
    pub to: Option<CarId>,
    pub to_conn: Option<LaneId>,
    pub to_turn: Option<i8>,
    /// How their movements meet (`None`: they do not).
    pub meet: Option<ConflictKind>,
    /// Metres from the other vehicle's front to the conflict point (negative:
    /// it is on or past it), when they meet.
    pub to_dist: Option<f32>,
    pub to_v: f32,
    pub to_stalled: f32,
}

/// Closest points of segments `p0-p1` and `q0-q1`: (distance, t on p, u on q).
fn seg_closest(p0: Vec2, p1: Vec2, q0: Vec2, q1: Vec2) -> (f32, f32, f32) {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    // Proper crossing first.
    let den = d1.perp_dot(d2);
    if den.abs() > 1e-9 {
        let t = (q0 - p0).perp_dot(d2) / den;
        let u = (q0 - p0).perp_dot(d1) / den;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return (0.0, t, u);
        }
    }
    let mut best = (f32::INFINITY, 0.0, 0.0);
    let mut try_pt = |t: f32, u: f32| {
        let d = (p0 + d1 * t).distance(q0 + d2 * u);
        if d < best.0 {
            best = (d, t, u);
        }
    };
    // Each end against the other segment.
    let proj = |p: Vec2, a0: Vec2, ad: Vec2, al: f32| if al < 1e-9 { 0.0 } else { ((p - a0).dot(ad) / al).clamp(0.0, 1.0) };
    try_pt(0.0, proj(p0, q0, d2, e));
    try_pt(1.0, proj(p1, q0, d2, e));
    try_pt(proj(q0, p0, d1, a), 0.0);
    try_pt(proj(q1, p0, d1, a), 1.0);
    let _ = f;
    best
}

/// Where the path `a` first comes within `TOUCH` of path `b`: metres along
/// each.
fn first_touch(a: &Lane, b: &Lane) -> Option<(f32, f32)> {
    // Quick reject on the boxes.
    let bb = |l: &Lane| l.points.iter().fold((Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let (alo, ahi) = bb(a);
    let (blo, bhi) = bb(b);
    if alo.x > bhi.x + TOUCH || blo.x > ahi.x + TOUCH || alo.y > bhi.y + TOUCH || blo.y > ahi.y + TOUCH {
        return None;
    }
    for i in 0..a.points.len().saturating_sub(1) {
        let mut hit: Option<(f32, f32, f32)> = None;
        for j in 0..b.points.len().saturating_sub(1) {
            let (d, t, u) = seg_closest(a.points[i], a.points[i + 1], b.points[j], b.points[j + 1]);
            if d < TOUCH && hit.is_none_or(|h| d < h.0) {
                let sa = a.cum[i] + (a.cum[i + 1] - a.cum[i]) * t;
                let sb = b.cum[j] + (b.cum[j + 1] - b.cum[j]) * u;
                hit = Some((d, sa, sb));
            }
        }
        if let Some((_, sa, sb)) = hit {
            return Some((sa, sb));
        }
    }
    None
}

impl LaneNetwork {
    /// [r27-yield] The conflict table of every junction of three or more
    /// streets: per connector, the connectors from other lanes whose path
    /// crosses or touches its own, or that end in the same exit lane.
    /// Connectors out of the same lane only part (no conflict).
    pub fn build_conflicts(&mut self) {
        let mut table: Vec<Vec<Conflict>> = vec![Vec::new(); self.lanes.len()];
        for inter in &self.intersections {
            if inter.approaches < 3 {
                continue;
            }
            let conns = &inter.connectors;
            for x in 0..conns.len() {
                for y in x + 1..conns.len() {
                    let (a, b) = (conns[x].0, conns[y].0);
                    let (la, lb) = (&self.lanes[a as usize], &self.lanes[b as usize]);
                    if la.prev.first().is_some() && la.prev.first() == lb.prev.first() {
                        continue;
                    }
                    let merge = la.next.first().is_some() && la.next.first() == lb.next.first();
                    let touch = first_touch(la, lb);
                    let (kind, at, other_at) = match (merge, touch) {
                        (true, Some((sa, sb))) => (ConflictKind::Merge, sa, sb),
                        (true, None) => (ConflictKind::Merge, la.length, lb.length),
                        (false, Some((sa, sb))) => (ConflictKind::Cross, sa, sb),
                        (false, None) => continue,
                    };
                    // Back from b's side: where along b it first meets a.
                    let back = if merge { first_touch(lb, la).map(|(sb, sa)| (sb, sa)).unwrap_or((lb.length, la.length)) } else { first_touch(lb, la).unwrap_or((other_at, at)) };
                    table[a as usize].push(Conflict { other: b, at, other_at, kind });
                    table[b as usize].push(Conflict { other: a, at: back.0, other_at: back.1, kind });
                }
            }
        }
        self.conflicts = table;
    }

    /// [r27-yield] The conflicts of connector `c` (none for a road lane).
    pub fn conflicts_of(&self, c: LaneId) -> &[Conflict] {
        self.conflicts.get(c as usize).map_or(&[], |v| &v[..])
    }

    /// [r27-yield] How connectors `a` and `b` meet, if they do.
    pub fn meet(&self, a: LaneId, b: LaneId) -> Option<&Conflict> {
        self.conflicts_of(a).iter().find(|c| c.other == b)
    }

    /// [r27-yield] The kind of junction intersection `inter` is.
    pub fn junction_kind(&self, inter: &Intersection) -> JunctionKind {
        let lanes = &self.lanes;
        if self.rings.nodes.contains_key(&inter.node) {
            JunctionKind::Roundabout
        } else if inter.signalized {
            JunctionKind::Signals
        } else if inter.incoming.iter().any(|&(l, _)| lanes[l as usize].highway) {
            JunctionKind::Highway
        } else if inter.incoming.iter().any(|&(l, _)| lanes[l as usize].ramp) || inter.connectors.iter().any(|&(l, _)| lanes[l as usize].next.first().is_some_and(|&x| lanes[x as usize].ramp)) {
            JunctionKind::RampTerminal
        } else if inter.incoming.iter().any(|&(l, _)| self.control_of(&lanes[l as usize]) == Control::Major) {
            JunctionKind::Priority
        } else {
            JunctionKind::Open
        }
    }
}

/// [r27-yield] `ND_YIELD_LEGACY=1` in the environment: the old give-way
/// rules in a game or probe, for before/after pictures and runs on one
/// build (read once).
fn legacy_env() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ND_YIELD_LEGACY").is_ok_and(|v| v == "1"))
}

impl Traffic {
    /// [r27-yield] The give-way rules before r27 (`yield_legacy`, or
    /// `ND_YIELD_LEGACY=1`): measurement only.
    pub(super) fn legacy_rules(&self) -> bool {
        self.yield_legacy || legacy_env()
    }

    /// [r27-yield] The connector car `o` will take at intersection `inter`
    /// (on its route within the next few lanes), if any.
    pub(super) fn connector_at(&self, o: &Car, inter: &Intersection) -> Option<LaneId> {
        o.route.iter().skip(o.idx).take(LANES_AHEAD).copied().find(|&l| {
            let lane = &self.net.lanes[l as usize];
            matches!(lane.kind, LaneKind::Connector { node, .. } if node == inter.node)
        })
    }

    /// [r27-yield] Must a car entering connector `conn` let car `o`, on
    /// connector `oc` (which `conn` meets per `m`), go first? Yes while
    /// `o`'s body is in the conflict area, or it is moving towards the
    /// point; not once it is past, nor while it stands short of the point
    /// (queued behind others in the box, its exit full).
    fn box_car_in_way(&self, o: &Car, m: &Conflict) -> bool {
        let front = o.s;
        let rear = o.s - o.length();
        if rear > m.other_at + AREA {
            return false; // past it
        }
        if front + AREA >= m.other_at {
            // In the area (a wreck there too: there is no way through). But
            // [r19-jams] not one that has stood there for minutes, its own
            // exit full: giving way to it for good locked two junctions by
            // the ramp at (70,430) on Harvey's day-81 save, each approach
            // waiting on a box car that waited for the other's queue.
            return o.v >= 0.5 || !o.stuck_at(Rung::BoxStanding);
        }
        o.v >= 0.5 && !o.crashed()
    }

    /// [r27-yield] The first vehicle in the junction box whose movement
    /// meets `conn` and is in the way of a car about to enter it.
    pub(super) fn box_conflict(&self, conn: LaneId) -> Option<CarId> {
        for m in self.net.conflicts_of(conn) {
            for &o in &self.net.lanes[m.other as usize].cars {
                if let Some(c) = self.cars.get(o) {
                    if self.box_car_in_way(c, m) {
                        return Some(o);
                    }
                }
            }
        }
        None
    }

    /// [r27-yield] Does car `h`, `to_line` metres from the stop line of
    /// `inter`, come into the movement `conn` soon: its next movement there
    /// (the connector on its route) meets `conn` and it reaches the point
    /// within `secs` seconds (or `COMING_MIN` metres). A vehicle whose
    /// route does not go through here (pulling in to park) never does.
    fn comes_into(&self, h: CarId, to_line: f32, inter: &Intersection, conn: LaneId, secs: f32, through_only: bool) -> bool {
        let Some(c) = self.cars.get(h) else { return false };
        if c.v <= 1.0 || c.crashed() {
            return false;
        }
        let Some(oc) = self.connector_at(c, inter) else { return false };
        let ol = &self.net.lanes[oc as usize];
        if through_only && (ol.turn < 0 || !ol.green) {
            return false;
        }
        let Some(m) = self.net.meet(conn, oc) else { return false };
        to_line + m.other_at < (c.v * secs).max(COMING_MIN)
    }

    /// [r27-yield] A main-road vehicle a side-road car entering `conn` at
    /// `inter` (from `approach`) must let by: the head of a main-road lane
    /// (or of the lane before it) whose movement meets `conn`, at the
    /// point within `GIVE_WAY_SECONDS`.
    pub(super) fn main_road_conflict(&self, inter: &Intersection, approach: usize, conn: LaneId) -> Option<CarId> {
        let lanes = &self.net.lanes;
        for &(lid, ap) in &inter.incoming {
            let lane = &lanes[lid as usize];
            if ap == approach || self.net.control_of(lane) != Control::Major {
                continue;
            }
            if let Some(&h) = lane.cars.last() {
                if self.comes_into(h, lane.length - self.cars[h].s, inter, conn, GIVE_WAY_SECONDS, false) {
                    return Some(h);
                }
                continue;
            }
            for &p in &lane.prev {
                if let Some((h, to_line)) = self.head_behind(p, lane.length) {
                    if self.comes_into(h, to_line, inter, conn, GIVE_WAY_SECONDS, false) {
                        return Some(h);
                    }
                }
            }
        }
        None
    }

    /// [r46-bends] The first vehicle that comes along `lane` and the pieces of the same
    /// curve before it (`Lane::joint`), and how far it is from a line `ahead` metres past
    /// the lane's end. (Only one lane back was looked at, 4 m of a curve before a junction:
    /// whoever came around it was seen when it was too late to stop for.)
    fn head_behind(&self, lane: LaneId, ahead: f32) -> Option<(CarId, f32)> {
        let (mut lane, mut ahead) = (lane, ahead);
        for _ in 0..LANES_AHEAD {
            let l = &self.net.lanes[lane as usize];
            if let Some(&h) = l.cars.last() {
                return Some((h, ahead + l.length - self.cars[h].s));
            }
            ahead += l.length;
            // On around a curve only: at a junction the traffic comes from several ways.
            let on = if l.joint { true } else { l.prev.first().is_some_and(|&p| self.net.lanes[p as usize].joint) };
            match l.prev.first() {
                Some(&p) if on && ahead < LOOKAHEAD => lane = p,
                _ => return None,
            }
        }
        None
    }

    /// [r27-yield] The oncoming vehicle a left turn into `conn` must let
    /// by: one going straight or right from the approach opposite whose
    /// movement meets the turn, in the box and in the way, or the head of
    /// its lane coming within 25 m of the line on a green (as `oncoming`).
    pub(super) fn oncoming_conflict(&self, inter: &Intersection, approach: usize, conn: LaneId) -> Option<CarId> {
        let opp = inter.opposite.get(approach).copied().flatten()?;
        let lanes = &self.net.lanes;
        for m in self.net.conflicts_of(conn) {
            let ol = &lanes[m.other as usize];
            if !matches!(ol.kind, LaneKind::Connector { approach: a, .. } if a == opp) || ol.turn < 0 {
                continue;
            }
            for &o in &ol.cars {
                if self.cars.get(o).is_some_and(|c| !c.crashed() && self.box_car_in_way(c, m)) {
                    return Some(o);
                }
            }
        }
        inter.incoming.iter().filter(|&&(_, ap)| ap == opp).find_map(|&(lid, _)| {
            let (h, to_line) = self.head_behind(lid, 0.0)?;
            (to_line < 25.0 && self.comes_into(h, to_line, inter, conn, f32::INFINITY, true)).then_some(h)
        })
    }

    /// [r27-yield] Do the give-way rules apply to a car on `lane` entering
    /// `inter`: not on a roundabout (its own rules), at signals (a left
    /// turn's oncoming stream), else a junction of three or more streets
    /// entered from anything but the highway mainline.
    pub(super) fn gives_way_here(ring: bool, inter: &Intersection, lane: &Lane) -> bool {
        !ring && (inter.signalized || (inter.approaches >= 3 && !lane.highway))
    }

    /// [r27-yield] How far from the stop line (metres) a driver decides
    /// whether to give way: enough to stop comfortably, and some. Farther
    /// back (a car 600 m up a long street) it is not "giving way" yet.
    pub(super) fn give_way_reach(car: &Car) -> f32 {
        (car.v * car.v / (2.0 * ANTICIPATE_BRAKE) + 25.0).max(60.0)
    }

    /// [r27-yield] Whom a car on road lane `lane` must give way to before
    /// it enters connector `conn` (`approach` its approach) at the
    /// junction `inter` without signals, and by which rule; `Some((rule,
    /// None))` for a stop sign's line. The same rules `lookahead` applies.
    pub(super) fn give_way_at(&self, car: &Car, lane: &Lane, conn: LaneId, inter: &Intersection, approach: usize) -> Option<(YieldRule, Option<CarId>)> {
        let nl = &self.net.lanes[conn as usize];
        let prev = car.route[car.idx];
        if self.legacy_rules() {
            return self.give_way_legacy(car, lane, nl, inter, approach);
        }
        if !inter.signalized {
            let me = self.net.control_of(lane);
            if me == Control::Stop && car.drive.stopped_at != Some(prev) {
                return Some((YieldRule::Stop, None));
            }
            if let Some(o) = self.box_conflict(conn) {
                return Some((YieldRule::Box, Some(o)));
            }
            let side = matches!(me, Control::GiveWay | Control::Stop) && !car.stuck_at(Rung::GiveWayImpatient);
            if side {
                if let Some(o) = self.main_road_conflict(inter, approach, conn) {
                    return Some((YieldRule::MainRoad, Some(o)));
                }
            }
            if me == Control::Major && nl.turn < 0 && !car.stuck_at(Rung::GiveWayImpatient) {
                if let Some(o) = self.oncoming_conflict(inter, approach, conn) {
                    return Some((YieldRule::Oncoming, Some(o)));
                }
            }
            return None;
        }
        if nl.turn < 0 {
            if let Some(o) = self.oncoming_conflict(inter, approach, conn) {
                return Some((YieldRule::Oncoming, Some(o)));
            }
        }
        None
    }

    /// The rules as they were before r27-yield (any vehicle in the box from
    /// another approach, any main-road vehicle coming, any oncoming one),
    /// kept behind `Traffic::yield_legacy` for before/after measurements.
    fn give_way_legacy(&self, car: &Car, lane: &Lane, nl: &Lane, inter: &Intersection, approach: usize) -> Option<(YieldRule, Option<CarId>)> {
        let prev = car.route[car.idx];
        let lanes = &self.net.lanes;
        if !inter.signalized {
            let me = self.net.control_of(lane);
            if me == Control::Stop && car.drive.stopped_at != Some(prev) {
                return Some((YieldRule::Stop, None));
            }
            let busy = inter.connectors.iter().filter(|&&(_, ap)| ap != approach).flat_map(|&(lid, _)| lanes[lid as usize].cars.iter().copied()).find(|&o| self.cars[o].v >= 0.5 || !self.cars[o].stuck_at(Rung::BoxStanding));
            if busy.is_some() {
                return Some((YieldRule::Box, busy));
            }
            let side = matches!(me, Control::GiveWay | Control::Stop) && !car.stuck_at(Rung::GiveWayImpatient);
            if side && self.main_road_coming(inter, approach) {
                return Some((YieldRule::MainRoad, self.main_road_coming_car(inter, approach)));
            }
            if me == Control::Major && nl.turn < 0 && !car.stuck_at(Rung::GiveWayImpatient) && self.oncoming(inter, approach) {
                return Some((YieldRule::Oncoming, self.oncoming_car(inter, approach)));
            }
            return None;
        }
        if nl.turn < 0 && self.oncoming(inter, approach) {
            return Some((YieldRule::Oncoming, self.oncoming_car(inter, approach)));
        }
        None
    }

    /// The car `main_road_coming` saw (legacy rules, for the census).
    fn main_road_coming_car(&self, inter: &Intersection, approach: usize) -> Option<CarId> {
        let lanes = &self.net.lanes;
        let coming = |c: CarId, to_line: f32| {
            let c = &self.cars[c];
            c.v > 1.0 && !c.crashed() && to_line < (c.v * GIVE_WAY_SECONDS).max(8.0)
        };
        for &(lid, ap) in &inter.incoming {
            let lane = &lanes[lid as usize];
            if ap == approach || self.net.control_of(lane) != Control::Major {
                continue;
            }
            if let Some(&h) = lane.cars.last() {
                if coming(h, lane.length - self.cars[h].s) {
                    return Some(h);
                }
                continue;
            }
            for &p in &lane.prev {
                let pl = &lanes[p as usize];
                if let Some(&h) = pl.cars.last() {
                    if coming(h, lane.length + pl.length - self.cars[h].s) {
                        return Some(h);
                    }
                }
            }
        }
        None
    }

    /// The car `oncoming` saw (legacy rules, for the census).
    fn oncoming_car(&self, inter: &Intersection, approach: usize) -> Option<CarId> {
        let opp = inter.opposite.get(approach).copied().flatten()?;
        let lanes = &self.net.lanes;
        if let Some(o) = inter.connectors.iter().filter(|&&(lid, ap)| ap == opp && lanes[lid as usize].turn >= 0).flat_map(|&(lid, _)| lanes[lid as usize].cars.iter().copied()).find(|&c| !self.cars[c].crashed()) {
            return Some(o);
        }
        inter.incoming.iter().filter(|&&(_, ap)| ap == opp).find_map(|&(lid, _)| lanes[lid as usize].cars.last().copied())
    }

    /// [r27-yield] The census of one car standing to give way at a
    /// junction: the rule, its movement, whom it gives way to and whether
    /// their movements meet. `None` for a car not giving way at a junction
    /// (pedestrians, a siren, a roundabout entry, a car in the box).
    pub fn yield_census(&self, id: CarId) -> Option<YieldSample> {
        let c = self.cars.get(id)?;
        if c.wait != Wait::Yield || c.entering {
            return None;
        }
        let here = *c.route.get(c.idx)?;
        let lane = &self.net.lanes[here as usize];
        if lane.is_connector() {
            return None;
        }
        // The first connector ahead on its route (a short lane or two on).
        let mut k = c.idx + 1;
        while k < c.route.len() && k <= c.idx + 3 && !self.net.lanes[c.route[k] as usize].is_connector() {
            k += 1;
        }
        let conn = *c.route.get(k)?;
        if k != c.idx + 1 {
            return None; // the junction is not next: something else holds it
        }
        let nl = &self.net.lanes[conn as usize];
        let LaneKind::Connector { node, approach } = nl.kind else { return None };
        if self.net.rings.nodes.contains_key(&node) {
            return None;
        }
        let inter = self.net.node_intersection.get(node.0 as usize).and_then(|&i| self.net.intersections.get(i))?;
        if !Self::gives_way_here(false, inter, lane) {
            return None;
        }
        let (rule, to) = self.give_way_at(c, lane, conn, inter, approach)?;
        let oc = to.and_then(|o| self.cars.get(o)).and_then(|o| {
            let ol = o.route.get(o.idx).copied()?;
            if self.net.lanes[ol as usize].is_connector() {
                Some(ol)
            } else {
                self.connector_at(o, inter)
            }
        });
        let m = oc.and_then(|oc| self.net.meet(conn, oc).copied());
        let to_dist = m.and_then(|m| {
            let o = &self.cars[to?];
            let ol = o.route[o.idx];
            let olane = &self.net.lanes[ol as usize];
            Some(if olane.is_connector() { m.other_at - o.s } else { olane.length - o.s + m.other_at })
        });
        let (to_v, to_stalled) = to.and_then(|o| self.cars.get(o)).map_or((0.0, 0.0), |o| (o.v, o.stalled));
        Some(YieldSample { rule, node, junction: self.net.junction_kind(inter), conn, turn: nl.turn, to, to_conn: oc, to_turn: oc.map(|x| self.net.lanes[x as usize].turn), meet: m.map(|m| m.kind), to_dist, to_v, to_stalled })
    }
}
