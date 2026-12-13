//! [r18-transit] How well a bus line works, for the player drawing or
//! running it: its round trip and how often a bus comes with the buses it
//! has, the ride end to end against driving it, its stop spacing and who
//! lives and works within a walk, how much it shares its streets with
//! other lines, legs that wander or crawl, and what to do about each
//! (`Suggestion`). And "suggest a line": the busiest pair of places with no
//! transit between them, with stops along the streets joining them.
//!
//! Reads only; nothing here changes the line or the sim (the Lines window
//! and the remote API's `bus {action: "health"}` / `"suggest"` show it).
//! A line being edited is a live line (edits apply as they are made), so
//! the same figures follow the player's clicks.

use super::*;
use crate::transit::{BusRoute, BusStop, RouteId, BUS_ESTIMATE_SPEED, DWELL_SECONDS, STOP_REACH};
use serde::Serialize;

/// Stops nearer than this (metres) cost a dwell for little walk saved.
pub const STOP_CLOSE: f32 = 150.0;
/// Stops farther apart than this leave the people between them more than
/// a walk from either (twice [`STOP_REACH`] plus a little).
pub const STOP_FAR: f32 = 500.0;
/// A leg driving more than this times the distance between its stops, and
/// [`TWIST_SLACK`] metres more, wanders.
pub const TWIST_LEG: f32 = 1.8;
pub const TWIST_SLACK: f32 = 150.0;
/// Minutes between buses a line should come at to be worth waiting for.
pub const GOOD_HEADWAY: f32 = 20.0;
/// Past this (minutes) a bus is too rare to plan on (`INFREQUENT_HEADWAY`).
pub const POOR_HEADWAY: f32 = transit::INFREQUENT_HEADWAY as f32;
/// The bus end to end may take this many times the drive before it is
/// slow, and this many before it is very slow.
pub const SLOW_RIDE: f32 = 2.0;
pub const VERY_SLOW_RIDE: f32 = 3.0;
/// A timed leg this many times its free estimate (and at least
/// [`STUCK_MIN`] minutes over) is held up in traffic or at junctions.
pub const STUCK_FACTOR: f32 = 2.5;
pub const STUCK_MIN: f32 = 10.0;
/// Two lines within this many metres share the street.
pub const OVERLAP_NEAR: f32 = 25.0;
/// A share of a line's length run alongside another line worth a word.
pub const OVERLAP_SHARE: f32 = 0.4;
/// Metres per second a car is reckoned to average (as `mode_options`).
pub const DRIVE_SPEED: f32 = 9.0;
/// Most buses one line may run (`World::set_route_buses`).
pub const MAX_LINE_BUSES: u32 = transit::DEPOT_CAPACITY;

/// How a line does at a glance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Grade {
    #[default]
    Good,
    Fair,
    Poor,
}

impl Grade {
    pub fn key(self) -> &'static str {
        match self {
            Grade::Good => "good",
            Grade::Fair => "fair",
            Grade::Poor => "poor",
        }
    }
}

/// The longest ride along the line: from the stop the bus leaves to the
/// one it reaches last before coming round again (the two stops farthest
/// apart, ridden forward), and the same trip by car.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct EndToEnd {
    pub from: usize,
    pub to: usize,
    pub ride_min: f32,
    pub drive_min: f32,
    pub metres: f32,
}

/// Another line running along the same streets.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Overlap {
    pub route: RouteId,
    pub name: String,
    /// Share of this line's length within [`OVERLAP_NEAR`] of it.
    pub share: f32,
}

/// What would make the line better, most useful first.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Suggestion {
    /// Run `to` buses (a bus every `headway` minutes).
    AddBuses { to: u32, headway: u32 },
    /// Too long for any number of buses one line runs: split it at stop
    /// `at` (two lines, each about half the round trip).
    Split { at: usize, round_trip: u32 },
    /// Leg `leg` drives `metres` for stops `direct` apart: move a stop, or
    /// add one on the street that leads straight on.
    Straighten { leg: usize, metres: f32, direct: f32 },
    /// Leg `leg` is timed far slower than the streets would let it go:
    /// held in traffic or at junctions.
    Stuck { leg: usize, minutes: f32, expected: f32 },
    /// Stops `leg` and the next are only `metres` apart: one would do.
    StopsClose { leg: usize, metres: f32 },
    /// Stops `leg` and the next are `metres` apart: people between them
    /// are beyond a walk; add a stop between.
    Gap { leg: usize, metres: f32 },
    /// The line runs along `name` for `share` of its length.
    Overlaps { name: String, share: f32 },
    /// A loop that drives the same streets twice (`share` of its length):
    /// run it two-way instead, out and back.
    Retraces { share: f32 },
    /// The bus end to end is `ratio` times the drive.
    SlowRide { ratio: f32 },
}

impl Suggestion {
    /// A short machine-readable name (the remote API's `kind`).
    pub fn kind(&self) -> &'static str {
        match self {
            Suggestion::AddBuses { .. } => "add_buses",
            Suggestion::Split { .. } => "split",
            Suggestion::Straighten { .. } => "straighten",
            Suggestion::Stuck { .. } => "stuck",
            Suggestion::StopsClose { .. } => "stops_close",
            Suggestion::Gap { .. } => "gap",
            Suggestion::Overlaps { .. } => "overlaps",
            Suggestion::Retraces { .. } => "retraces",
            Suggestion::SlowRide { .. } => "slow_ride",
        }
    }

    /// The leg it is about, if one.
    pub fn leg(&self) -> Option<usize> {
        match self {
            Suggestion::Straighten { leg, .. } | Suggestion::Stuck { leg, .. } | Suggestion::StopsClose { leg, .. } | Suggestion::Gap { leg, .. } => Some(*leg),
            _ => None,
        }
    }
}

impl std::fmt::Display for Suggestion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Suggestion::AddBuses { to, headway } => write!(f, "run {to} buses: one every {headway} min"),
            Suggestion::Split { at, round_trip } => write!(f, "too long for one line ({round_trip} min round even with {MAX_LINE_BUSES} buses): split it into two at stop {}", at + 1),
            Suggestion::Straighten { leg, metres, direct } => write!(f, "stop {} to {} drives {metres:.0} m for {direct:.0} m apart: move a stop or put one on the street straight on", leg + 1, leg + 2),
            Suggestion::Stuck { leg, minutes, expected } => write!(f, "stop {} to {} takes {minutes:.0} min (free {expected:.0}): held in traffic or at junctions; route it another way", leg + 1, leg + 2),
            Suggestion::StopsClose { leg, metres } => write!(f, "stops {} and {} are {metres:.0} m apart: every stop costs a halt, one would do", leg + 1, leg + 2),
            Suggestion::Gap { leg, metres } => write!(f, "stops {} and {} are {metres:.0} m apart: people between are beyond a walk, add a stop", leg + 1, leg + 2),
            Suggestion::Overlaps { name, share } => write!(f, "{:.0}% of it runs along {name}: move it to streets no line serves, or merge the two", share * 100.0),
            Suggestion::Retraces { share } => write!(f, "{:.0}% of the loop drives streets it already drove: make it two-way (out and back)", share * 100.0),
            Suggestion::SlowRide { ratio } => write!(f, "end to end the bus takes {ratio:.1}x the drive: fewer bends and fewer stops"),
        }
    }
}

/// A line's health (see the module notes).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LineHealth {
    pub stops: usize,
    pub two_way: bool,
    /// Metres driven round the line, and stop to stop as the crow flies.
    pub length_m: f32,
    pub direct_m: f32,
    /// The two stops farthest apart, as the crow flies.
    pub span_m: f32,
    /// Minutes a bus takes round (timed legs as timed, the rest estimated),
    /// and whether every leg has been timed.
    pub round_trip_min: f32,
    pub timed: bool,
    /// The most buses it runs in the day, and a bus every so many minutes
    /// with them; the wait a rider turning up expects (half that).
    pub buses: u32,
    pub headway_min: f32,
    pub wait_min: f32,
    pub end_to_end: Option<EndToEnd>,
    pub spacing_mean_m: f32,
    pub spacing_min_m: f32,
    pub spacing_max_m: f32,
    /// People living and working within a walk of a stop.
    pub homes: u32,
    pub jobs: u32,
    pub overlaps: Vec<Overlap>,
    /// Share of a loop's length on streets it drives twice (0 for a
    /// two-way line, which does so by design).
    pub retraced: f32,
    pub riders_yesterday: u32,
    pub grade: Grade,
    pub suggestions: Vec<Suggestion>,
}

/// Points every `step` metres along a polyline.
fn samples(poly: &[Vec2], step: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    let mut carry = 0.0;
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        let mut t = carry;
        while t < len {
            out.push(a + (b - a) * (t / len.max(1e-6)));
            t += step;
        }
        carry = t - len;
    }
    out
}

/// Metres of sample spacing for overlaps and retracing.
const SAMPLE: f32 = 20.0;

/// [r19-ui2] (RS10) Sample points bucketed in square cells, so "is any
/// point within `r` of p" looks at the 3x3 cells round p instead of every
/// point (the overlap and retrace checks were O(n²) on 20 m samples). The
/// answers are exactly those of the full scan: with `r` at most the cell
/// size, every point within `r` is in those nine cells.
struct PointGrid {
    cell: f32,
    cells: std::collections::HashMap<(i32, i32), Vec<(usize, Vec2)>>,
}

impl PointGrid {
    fn new(points: &[Vec2], cell: f32) -> Self {
        let mut cells: std::collections::HashMap<(i32, i32), Vec<(usize, Vec2)>> = std::collections::HashMap::new();
        for (i, &p) in points.iter().enumerate() {
            cells.entry(Self::key(p, cell)).or_default().push((i, p));
        }
        PointGrid { cell, cells }
    }

    fn key(p: Vec2, cell: f32) -> (i32, i32) {
        ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32)
    }

    /// Is a point `(index, q)` with `ok(index)` closer than `r` to `p`?
    fn any_within(&self, p: Vec2, r: f32, ok: impl Fn(usize) -> bool) -> bool {
        debug_assert!(r <= self.cell);
        let (cx, cy) = Self::key(p, self.cell);
        (cx - 1..=cx + 1).any(|x| (cy - 1..=cy + 1).any(|y| self.cells.get(&(x, y)).is_some_and(|v| v.iter().any(|&(i, q)| q.distance(p) < r && ok(i)))))
    }
}

impl World {
    /// [r18-transit] The health of line `route` (`None`: no such line).
    pub fn line_health(&self, route: RouteId) -> Option<LineHealth> {
        let r = self.transit.routes.get(route)?;
        Some(self.route_health(r, Some(route)))
    }

    /// [r18-transit] The health of any line, drawn or not (its legs as
    /// `Transit::refresh_legs` lays them); `me` is its id among the town's
    /// lines, left out of the overlaps.
    pub fn route_health(&self, r: &BusRoute, me: Option<RouteId>) -> LineHealth {
        let secs = self.config.traffic_seconds_per_tick;
        let n = r.stops.len();
        let mut h = LineHealth { stops: n, two_way: r.two_way, riders_yesterday: r.boardings_yesterday(), ..Default::default() };
        if n < 2 {
            h.grade = Grade::Poor;
            return h;
        }
        let gap = |i: usize| r.stops[i].pos.distance(r.stops[(i + 1) % n].pos);
        h.length_m = (0..n).map(|i| r.leg_length(i)).sum();
        h.direct_m = (0..n).map(gap).sum();
        for a in &r.stops {
            for b in &r.stops {
                h.span_m = h.span_m.max(a.pos.distance(b.pos));
            }
        }
        h.round_trip_min = r.loop_minutes(secs);
        h.timed = (0..n).all(|i| r.leg_minutes(i, secs).1);
        h.buses = r.peak_buses();
        h.headway_min = if h.buses > 0 { h.round_trip_min / h.buses as f32 } else { f32::INFINITY };
        h.wait_min = (h.headway_min * 0.5).min(transit::WAIT_GIVE_UP as f32);
        // Spacing: the gaps between stops on the way (a two-way line's
        // turn at the ends is no gap anyone walks).
        let gaps: Vec<(usize, f32)> = (0..n).filter(|&i| !(r.two_way && (i + 1 == r.outbound_len() || i + 1 == n))).map(|i| (i, gap(i))).collect();
        if !gaps.is_empty() {
            h.spacing_mean_m = gaps.iter().map(|g| g.1).sum::<f32>() / gaps.len() as f32;
            h.spacing_min_m = gaps.iter().map(|g| g.1).fold(f32::MAX, f32::min);
            h.spacing_max_m = gaps.iter().map(|g| g.1).fold(0.0, f32::max);
        }
        // Catchment: residents and workers of buildings within a walk.
        let lo = r.stops.iter().fold(Vec2::splat(f32::MAX), |m, s| m.min(s.pos)) - Vec2::splat(STOP_REACH);
        let hi = r.stops.iter().fold(Vec2::splat(f32::MIN), |m, s| m.max(s.pos)) + Vec2::splat(STOP_REACH);
        for (id, b) in &self.buildings {
            let Some(p) = self.building_entrance(id) else { continue };
            if p.cmplt(lo).any() || p.cmpgt(hi).any() {
                continue;
            }
            if r.stops.iter().any(|s| s.pos.distance(p) <= STOP_REACH) {
                h.homes += b.residents.len() as u32;
                h.jobs += b.workers.len() as u32;
            }
        }
        // The longest ride: from each stop forward, to the stop farthest
        // from it as the crow flies; the pair farthest apart.
        let mut far: Option<(f32, usize, usize)> = None;
        for a in 0..n {
            for b in 0..n {
                let d = r.stops[a].pos.distance(r.stops[b].pos);
                if a != b && far.is_none_or(|(fd, ..)| d > fd + 1e-3) {
                    far = Some((d, a, b));
                }
            }
        }
        if let Some((_, a, b)) = far {
            let ride: f32 = (0..r.hops(a, b)).map(|k| r.leg_minutes((a + k) % n, secs).0).sum();
            let (sa, sb) = (r.stops[a], r.stops[b]);
            let metres = self.traffic.net.find_bus_leg(sa.segment, sa.pos, sb.segment, sb.pos).map(|(r, _)| r).map_or(sa.pos.distance(sb.pos) * 1.3, |(lanes, s0, s1)| crate::geom::path_length(&self.traffic.net.polyline(&lanes, s0, s1)));
            let drive = metres / (DRIVE_SPEED * secs.max(0.1)) + 2.0;
            h.end_to_end = Some(EndToEnd { from: a, to: b, ride_min: ride, drive_min: drive, metres });
        }
        // Overlaps with the other lines, and a loop retracing itself.
        let mine: Vec<Vec2> = r.legs.iter().flat_map(|l| samples(l, SAMPLE)).collect();
        if !mine.is_empty() {
            for (oid, o) in &self.transit.routes {
                if Some(oid) == me || o.stops.len() < 2 {
                    continue;
                }
                let theirs: Vec<Vec2> = o.legs.iter().flat_map(|l| samples(l, SAMPLE)).collect();
                let (olo, ohi) = theirs.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
                let grid = PointGrid::new(&theirs, OVERLAP_NEAR);
                let near = mine.iter().filter(|p| p.cmpge(olo - OVERLAP_NEAR).all() && p.cmple(ohi + OVERLAP_NEAR).all() && grid.any_within(**p, OVERLAP_NEAR, |_| true)).count();
                let share = near as f32 / mine.len() as f32;
                if share >= 0.05 {
                    h.overlaps.push(Overlap { route: oid, name: o.name.clone(), share });
                }
            }
            h.overlaps.sort_by(|a, b| b.share.total_cmp(&a.share).then(a.name.cmp(&b.name)));
            if !r.two_way {
                let apart = (300.0 / SAMPLE) as usize;
                let grid = PointGrid::new(&mine, 15.0);
                let twice = mine.iter().enumerate().filter(|(i, p)| grid.any_within(**p, 15.0, |j| i.abs_diff(j) >= apart)).count();
                h.retraced = twice as f32 / mine.len() as f32;
            }
        }
        h.suggestions = self.line_suggestions(r, &h);
        h.grade = grade(&h, r);
        h
    }

    /// [r18-transit] What would make a line better, from its health.
    fn line_suggestions(&self, r: &BusRoute, h: &LineHealth) -> Vec<Suggestion> {
        let secs = self.config.traffic_seconds_per_tick;
        let n = r.stops.len();
        let mut out = Vec::new();
        // Buses: enough for a bus every GOOD_HEADWAY, or split the line.
        if h.round_trip_min > 0.0 && h.headway_min > GOOD_HEADWAY {
            let need = (h.round_trip_min / GOOD_HEADWAY).ceil() as u32;
            if need <= MAX_LINE_BUSES {
                out.push(Suggestion::AddBuses { to: need, headway: (h.round_trip_min / need as f32).round() as u32 });
            } else {
                // Halfway round in time.
                let mut t = 0.0;
                let mut at = n / 2;
                for i in 0..n {
                    t += r.leg_minutes(i, secs).0;
                    if t >= h.round_trip_min * 0.5 {
                        at = (i + 1) % n;
                        break;
                    }
                }
                out.push(Suggestion::Split { at, round_trip: h.round_trip_min.round() as u32 });
            }
        }
        for i in 0..n {
            let direct = r.stops[i].pos.distance(r.stops[(i + 1) % n].pos);
            let metres = r.leg_length(i);
            // A two-way line turns round at its ends: that leg is no detour.
            let turn = r.two_way && (i + 1 == r.outbound_len() || i + 1 == n);
            if !turn && r.legs.len() == n && metres > direct * TWIST_LEG + TWIST_SLACK {
                out.push(Suggestion::Straighten { leg: i, metres, direct });
            }
            let (minutes, timed) = r.leg_minutes(i, secs);
            let free = (metres / BUS_ESTIMATE_SPEED + DWELL_SECONDS) / secs.max(0.1);
            if timed && minutes > free * STUCK_FACTOR && minutes > free + STUCK_MIN {
                out.push(Suggestion::Stuck { leg: i, minutes, expected: free });
            }
            if !turn && direct < STOP_CLOSE {
                out.push(Suggestion::StopsClose { leg: i, metres: direct });
            }
            if !turn && direct > STOP_FAR {
                out.push(Suggestion::Gap { leg: i, metres: direct });
            }
        }
        if let Some(e) = h.end_to_end.filter(|e| e.drive_min > 0.0 && e.ride_min / e.drive_min > SLOW_RIDE) {
            out.push(Suggestion::SlowRide { ratio: e.ride_min / e.drive_min });
        }
        if h.retraced >= 0.3 {
            out.push(Suggestion::Retraces { share: h.retraced });
        }
        for o in h.overlaps.iter().filter(|o| o.share >= OVERLAP_SHARE) {
            out.push(Suggestion::Overlaps { name: o.name.clone(), share: o.share });
        }
        out
    }
}

/// Good: a bus at least every [`GOOD_HEADWAY`] and a ride within
/// [`SLOW_RIDE`] times the drive; poor: rarer than [`POOR_HEADWAY`], a ride
/// past [`VERY_SLOW_RIDE`] times the drive, or not runnable.
fn grade(h: &LineHealth, r: &BusRoute) -> Grade {
    let ratio = h.end_to_end.filter(|e| e.drive_min > 0.0).map_or(1.0, |e| e.ride_min / e.drive_min);
    if !r.runnable() || h.buses == 0 || h.headway_min > POOR_HEADWAY || ratio > VERY_SLOW_RIDE {
        Grade::Poor
    } else if h.headway_min > GOOD_HEADWAY || ratio > SLOW_RIDE || h.suggestions.iter().any(|s| matches!(s, Suggestion::Straighten { .. } | Suggestion::Stuck { .. })) {
        Grade::Fair
    } else {
        Grade::Good
    }
}

/// [r18-transit] A line worth drawing: between two busy places that no bus
/// or metro joins, with stops along the streets between.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LineSuggestion {
    /// Where the stops go, in order out (the line runs two-way).
    pub stops: Vec<Vec2>,
    pub from_name: String,
    pub to_name: String,
    /// Commutes between the two places that have no transit now (of those
    /// looked at, scaled up to the town).
    pub commutes: u32,
    /// Metres of street from end to end.
    pub metres: f32,
}

/// Size (metres) of the squares homes and workplaces are counted in.
pub const SUGGEST_CELL: f32 = 300.0;
/// Commutes shorter than this (crow flight) are walked or cycled anyway.
pub const SUGGEST_MIN_TRIP: f32 = 700.0;
/// Metres between suggested stops.
pub const SUGGEST_SPACING: f32 = 320.0;
/// Commutes looked at, at most (spread over the town).
const SUGGEST_SAMPLE: usize = 6000;

impl World {
    /// [r18-transit] The `k`-th best new line (0 the best): the pair of
    /// [`SUGGEST_CELL`] squares with the most commutes between them (either
    /// way) that no bus line or metro serves now, joined along the streets
    /// with a stop every [`SUGGEST_SPACING`] or so. `None` when every busy
    /// commute already has transit (or no streets join the places).
    pub fn suggest_bus_line(&self, k: usize) -> Option<LineSuggestion> {
        let working: Vec<CitizenId> = self.citizens.iter().filter(|(_, c)| c.home.is_some() && c.work.is_some()).map(|(id, _)| id).collect();
        let step = (working.len() / SUGGEST_SAMPLE).max(1);
        let cell = |p: Vec2| ((p.x / SUGGEST_CELL).floor() as i32, (p.y / SUGGEST_CELL).floor() as i32);
        // (cell a, cell b) with a <= b: commutes, and the sums of their ends
        // at each cell (for the centre of the people, not of the square).
        let mut pairs: std::collections::BTreeMap<((i32, i32), (i32, i32)), (u32, Vec2, Vec2)> = std::collections::BTreeMap::new();
        for &id in working.iter().step_by(step) {
            let c = &self.citizens[id];
            let (Some(from), Some(to)) = (c.home.and_then(|h| self.building_entrance(h)), c.work.and_then(|w| self.building_entrance(w))) else { continue };
            if from.distance(to) < SUGGEST_MIN_TRIP {
                continue;
            }
            if self.transit.plan_trip(from, to).is_some() || self.transit.plan_transfer(from, to).is_some() || self.plan_subway_trip(from, to).is_some() {
                continue;
            }
            let (ca, cb) = (cell(from), cell(to));
            let (key, pa, pb) = if ca <= cb { ((ca, cb), from, to) } else { ((cb, ca), to, from) };
            let e = pairs.entry(key).or_insert((0, Vec2::ZERO, Vec2::ZERO));
            e.0 += 1;
            e.1 += pa;
            e.2 += pb;
        }
        let mut ranked: Vec<(((i32, i32), (i32, i32)), (u32, Vec2, Vec2))> = pairs.into_iter().filter(|(k, _)| k.0 != k.1).collect();
        ranked.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
        // Pairs a few cells apart from one another: the k-th distinct place.
        let mut chosen: Vec<(Vec2, Vec2, u32)> = Vec::new();
        for (_, (n, sa, sb)) in ranked {
            let (a, b) = (sa / n as f32, sb / n as f32);
            if chosen.iter().any(|(x, y, _)| (x.distance(a) < SUGGEST_CELL * 2.0 && y.distance(b) < SUGGEST_CELL * 2.0) || (x.distance(b) < SUGGEST_CELL * 2.0 && y.distance(a) < SUGGEST_CELL * 2.0)) {
                continue;
            }
            chosen.push((a, b, n));
            if chosen.len() > k + 8 {
                break;
            }
        }
        let mut found = 0;
        for (a, b, n) in chosen {
            let Some(s) = self.lay_suggested_line(a, b) else { continue };
            if found == k {
                return Some(LineSuggestion { commutes: n * step as u32, ..s });
            }
            found += 1;
        }
        None
    }

    /// [r18-transit] Stops from near `a` to near `b` along the streets a
    /// bus would drive, about [`SUGGEST_SPACING`] apart.
    fn lay_suggested_line(&self, a: Vec2, b: Vec2) -> Option<LineSuggestion> {
        let near_stop = |p: Vec2| -> Option<BusStop> {
            // The nearest street a stop may stand by, within a walk.
            let (seg, _, q) = self.roads.nearest_where(p, |s| s.stop_allowed())?;
            (q.distance(p) <= STOP_REACH).then_some(())?;
            BusStop::snap(&self.roads, q + (p - q).normalize_or_zero() * 0.5).or_else(|| BusStop::snap(&self.roads, q)).filter(|s| s.segment == seg || s.pos.distance(q) < 15.0)
        };
        let (sa, sb) = (near_stop(a)?, near_stop(b)?);
        let ((lanes, s0, s1), _) = self.traffic.net.find_bus_leg(sa.segment, sa.pos, sb.segment, sb.pos)?;
        let path = self.traffic.net.polyline(&lanes, s0, s1);
        let metres = crate::geom::path_length(&path);
        if metres < SUGGEST_SPACING * 1.5 {
            return None;
        }
        let count = ((metres / SUGGEST_SPACING).round() as usize).max(2);
        let mut stops: Vec<Vec2> = Vec::new();
        for i in 0..=count {
            let (p, _) = crate::geom::point_along(&path, metres * i as f32 / count as f32);
            let Some(s) = BusStop::snap(&self.roads, p) else { continue };
            if stops.iter().all(|q| q.distance(s.pos) > SUGGEST_SPACING * 0.4) {
                stops.push(s.pos);
            }
        }
        if stops.len() < 2 {
            return None;
        }
        let name = |p: Vec2| self.area_label(p);
        Some(LineSuggestion { from_name: name(a), to_name: name(b), stops, commutes: 0, metres })
    }

    /// [r18-transit] A name for a place: its district's, else the nearest
    /// building's.
    pub fn area_label(&self, p: Vec2) -> String {
        if let Some(d) = self.districts.at(p) {
            return d.name.clone();
        }
        self.buildings.values().filter_map(|b| self.lots.get(b.lot).map(|l| (b, l.center.distance(p)))).min_by(|x, y| x.1.total_cmp(&y.1)).map_or_else(|| format!("({:.0}, {:.0})", p.x, p.y), |(b, _)| b.name.clone())
    }

    /// [r18-transit] Draw suggestion `k` as a new two-way line with buses
    /// for a bus every [`GOOD_HEADWAY`] (as many as one line runs and the
    /// depots have room for, one at least). Its id, or why not.
    pub fn build_suggested_line(&mut self, k: usize) -> Result<RouteId, String> {
        let s = self.suggest_bus_line(k).ok_or("no busy commute is left without a bus or metro")?;
        self.build_line_from(&s)
    }

    /// [r19-fix3] (RA1) Build the line of a suggestion already made (the
    /// Lines window's "Suggest a line" worked the suggestion out twice per
    /// click: once for its message, once to build it).
    pub fn build_line_from(&mut self, s: &LineSuggestion) -> Result<RouteId, String> {
        let id = self.add_bus_route();
        for p in &s.stops {
            // A stop that will not go in (the line stops there already) is
            // left out.
            let _ = self.add_bus_stop(id, *p);
        }
        if self.transit.routes.get(id).is_none_or(|r| r.stops.len() < 2) {
            self.remove_bus_route(id);
            return Err("no street for the stops between those places".into());
        }
        let name = format!("{} – {}", s.from_name, s.to_name);
        let _ = self.rename_bus_route(id, &name);
        let _ = self.set_bus_route_two_way(id, true);
        let secs = self.config.traffic_seconds_per_tick;
        let round = self.transit.routes.get(id).map_or(0.0, |r| r.loop_minutes(secs));
        // As many as the depots have room for beside the other lines'.
        self.set_route_buses(id, 0);
        let (wanted, capacity) = self.fleet_balance();
        let buses = ((round / GOOD_HEADWAY).ceil() as u32).min(capacity.saturating_sub(wanted)).clamp(1, MAX_LINE_BUSES);
        self.set_route_buses(id, buses as u8);
        Ok(id)
    }
}

#[cfg(test)]
mod grid_tests {
    use super::{PointGrid, Vec2};

    /// [r19-ui2] (RS10) The grid answers exactly as the full scan did.
    #[test]
    fn the_point_grid_matches_the_full_scan() {
        // A wiggly line of 20 m samples that comes back along itself, and
        // a second one crossing it.
        let mine: Vec<Vec2> = (0..400).map(|i| {
            let t = i as f32 * 0.05;
            Vec2::new(300.0 * t.sin() + (i % 7) as f32 * 3.1, 200.0 * (t * 1.7).cos() - (i % 5) as f32 * 4.3)
        }).collect();
        let theirs: Vec<Vec2> = (0..250).map(|i| Vec2::new(-400.0 + i as f32 * 3.3, 50.0 + (i % 11) as f32 * 2.9 - 120.0 * ((i as f32) * 0.02).sin())).collect();
        for r in [25.0_f32, 15.0] {
            let g = PointGrid::new(&theirs, r);
            let full = mine.iter().filter(|p| theirs.iter().any(|q| q.distance(**p) < r)).count();
            let fast = mine.iter().filter(|p| g.any_within(**p, r, |_| true)).count();
            assert_eq!(full, fast, "overlap at {r} m");
        }
        let apart = 15;
        let g = PointGrid::new(&mine, 15.0);
        let full = mine.iter().enumerate().filter(|(i, p)| mine.iter().enumerate().any(|(j, q)| i.abs_diff(j) >= apart && q.distance(**p) < 15.0)).count();
        let fast = mine.iter().enumerate().filter(|(i, p)| g.any_within(**p, 15.0, |j| i.abs_diff(j) >= apart)).count();
        assert_eq!(full, fast, "retrace");
        assert!(full > 0, "the test line does come back on itself");
    }
}
