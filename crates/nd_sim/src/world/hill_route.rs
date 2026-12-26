//! [r19-hills] Roads up mountains (Harvey 2026-11-27: "when I try to click
//! the two spots it gives me an error that is red and wont let me set the
//! plan"). A leg drawn straight up a hill steeper than its kind takes is
//! refused.
//!
//! `World::hill_route` searches the land for a way up instead: A* over a
//! grid of the terrain, each step heading one of 16 directions, turning no
//! tighter than the road can or doubling back in a half circle, and clear of
//! the way it came (`roads/bends.rs` lays the bends of the way found: no way
//! up has a turn a drawn road could not have). Every step climbs within the
//! kind's grade (the same limit `land_grade` gives the warning), water is
//! never crossed, the city's buildings are skirted where a way around exists
//! (and counted where none does), and the cost is the length with a toll
//! per bend, per hairpin and per meter of earthwork, so the route follows
//! the contours, winds around the hill where it can and doubles back
//! seldom. The steps are then merged into as few straight legs as keep each
//! within the grade on the land as it lies (its steepest 20 m, as the
//! warning judges it).
//!
//! `World::hill_tunnel` is the other answer: when the two ends are within
//! a structure's grade of each other and only the hill between is in the
//! way, a bored tunnel with a portal ramp at each end.

use super::water::{land_grade, land_grade_label, way_grade, BENCH_EARTHWORK, LOCAL_STREET_GRADE};
use crate::roads::{TERRAIN_FIT_WARN, TERRAIN_REFUSE};
use super::*;
use crate::roads::{around_corners, turn, turning_radius, Drawn, RoadKind, KINK, TIGHTEST};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A way up a hill for the Road tool and the API (`World::hill_route`).
#[derive(Clone, Debug, PartialEq)]
pub struct HillRoute {
    /// The control points, first and last the ends drawn.
    pub points: Vec<Vec2>,
    /// Their levels (0 on the way up; a road's own raised points keep
    /// theirs when the route is spliced into it, `hill_route_along`).
    pub levels: Vec<f32>,
    /// Meters along it.
    pub length: f32,
    /// Meters it climbs between its ends.
    pub rise: f32,
    /// The steepest any leg climbs on the land (over 20 m), 0..1.
    pub steepest: f32,
    /// The grade the kind takes, 0..1.
    pub grade: f32,
    /// Places it doubles back.
    pub hairpins: usize,
    /// The deepest cut or highest fill along it, meters.
    pub earthwork: f32,
    /// The city's buildings it would take.
    pub buildings: usize,
}

impl HillRoute {
    /// One line for the Road pane and the status: "1240 m with 4
    /// hairpins, climbing 160 m at 23% at most".
    pub fn summary(&self) -> String {
        let mut s = format!("{:.0} m", self.length);
        if self.hairpins > 0 {
            s.push_str(&format!(" with {} hairpin{}", self.hairpins, if self.hairpins == 1 { "" } else { "s" }));
        }
        s.push_str(&format!(", climbing {:.0} m at {:.0}% at most (this road takes {:.0}%)", self.rise, self.steepest * 100.0, self.grade * 100.0));
        if self.earthwork >= 1.0 {
            s.push_str(&format!(", cuttings and fills to {:.0} m", self.earthwork));
        }
        if self.buildings > 0 {
            s.push_str(&format!(", takes {} building{}", self.buildings, if self.buildings == 1 { "" } else { "s" }));
        }
        s
    }
}

/// The 16 headings a step takes, as grid offsets.
const DIRS: [(i32, i32); 16] = [(1, 0), (2, 1), (1, 1), (1, 2), (0, 1), (-1, 2), (-1, 1), (-2, 1), (-1, 0), (-2, -1), (-1, -1), (-1, -2), (0, -1), (1, -2), (1, -1), (2, -1)];
/// The grid's cells are this wide, m: fine enough to wind around a knoll, and wider on a long
/// way (from about `CELLS` of them on); wider still from `MAX_CELLS` on.
const CELL: std::ops::RangeInclusive<f32> = 5.0..=8.0;
const CELLS: f32 = 12_000.0;
const MAX_CELLS: f32 = 48_000.0;
/// Give up after this many expanded states.
const MAX_EXPANSIONS: usize = 3_000_000;
/// Steps aim this far under the kind's grade: the land between grid
/// points is not a plane, and the legs merged from them are checked on it.
const STEP_SLACK: f32 = 0.88;
/// A leg is accepted this far over the kind's grade.
pub const LEG_TOLERANCE: f32 = 0.012;
/// Its foot, and an end on a street, lies this near to the land, m: a bench there would lift
/// the street with it, or end the road in the air. (A top in the open is cut into the hill.)
const END_BENCH: f32 = 0.5;

#[derive(Clone, Copy, PartialEq)]
struct Open {
    f: f32,
    g: f32,
    state: u32,
}
impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f).then_with(|| o.state.cmp(&self.state))
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// How a state was reached from the one before it.
#[derive(Clone, Copy, PartialEq)]
enum Move {
    Start,
    Step,
    Hairpin,
}

/// The best way found yet to a state.
#[derive(Clone, Copy)]
struct Reached {
    cost: f32,
    from: u32,
    how: Move,
    /// It has been gone on from: this is its way for good.
    done: bool,
    /// How much of the straight that leads here is left for a curve, m: less than nothing
    /// where the curve before takes that much more.
    room: f32,
    /// The road's own height, and the lowest and the highest it can be here.
    z: f32,
    band: (f32, f32),
    /// How long the way is, m, and its last stretch of up to `STRETCH` moves: the state that
    /// goes on from, that one's place, how far from there it gets, and how many moves it has.
    along: f32,
    stretch: (u32, Vec2, f32, u8),
}

const STRETCH: u8 = 12;

/// How far apart the legs of a hairpin are, m: a half circle hardly wider than the road
/// must turn.
fn pin_of(spec: crate::roads::WaySpec) -> f32 {
    (2.04 * TIGHTEST * turning_radius(spec)).max(2.0 * spec.widths().carriageway + 8.0).max(12.0)
}

/// What a road asks of its way up, and what the search knows yet: a state is a cell of
/// the grid and which of the 16 headings the road has there.
struct Search<'a> {
    grid: &'a Grid,
    start: Vec2,
    kind: RoadKind,
    /// The tightest curve it takes, and how far apart the legs of a hairpin are, m.
    tightest: f32,
    pin: f32,
    /// How near to itself it may come, m.
    apart: f32,
    /// How much it climbs a meter, and how far off the land it may lie (cut into the slope
    /// on a bench, or built out over it), m.
    grade: f32,
    bench: f32,
    best: Vec<Reached>,
}

impl Search<'_> {
    fn place(&self, state: u32) -> Vec2 {
        if self.best[state as usize].how == Move::Start {
            return self.start;
        }
        let cell = (state / 16) as i32;
        self.grid.center(cell % self.grid.nx, cell / self.grid.nx)
    }

    fn heading(state: u32) -> Vec2 {
        let (dx, dy) = DIRS[(state % 16) as usize];
        Vec2::new(dx as f32, dy as f32).normalize()
    }

    /// Which way the road comes to a state: its heading, but for the first step, from
    /// anywhere in the start's cell.
    fn ahead(&self, state: u32) -> Option<Vec2> {
        let at = self.best[state as usize];
        match at.how {
            Move::Start => None,
            Move::Step if self.best[at.from as usize].how == Move::Start => Some(self.place(state) - self.start),
            _ => Some(Search::heading(state)),
        }
    }

    /// How much room for a curve is left `len` m on, where the road goes on from a state
    /// along `way`, which it comes to `ahead`; none where it cannot turn that way there.
    fn room(&self, state: u32, ahead: Option<Vec2>, way: Vec2, len: f32) -> Option<f32> {
        let Some(ahead) = ahead else { return Some(len) };
        // (The tangent of half the bend, by its sine and cosine.)
        let (cos, sin) = (ahead.dot(way), ahead.perp_dot(way).abs());
        let half = sin / (cos + (cos * cos + sin * sin).sqrt());
        let room = self.best[state as usize].room;
        if cos > 0.0 && half < 0.005 {
            return Some(room + len);
        }
        let takes = self.tightest * half;
        (cos > -0.03 * way.length() * ahead.length() && takes <= room).then_some(len - takes)
    }

    /// The lowest and the highest the road can be, from the same at a state, at the end of the
    /// stretches `on`: the length of each and the land at its end. None where it cannot be.
    fn band(&self, state: u32, on: impl IntoIterator<Item = (f32, f32)>) -> Option<(f32, f32)> {
        on.into_iter().try_fold(self.best[state as usize].band, |(lo, hi), (len, h)| {
            let climb = self.grade * len;
            let there = ((lo - climb).max(h - self.bench), (hi + climb).min(h + self.bench));
            (there.0 <= there.1).then_some(there)
        })
    }

    /// The corners of the half circle from `from`, where the road heads `ahead`, to `to`,
    /// where it comes back. (A path has steps.)
    fn half_circle(&self, from: Vec2, ahead: Vec2, to: Vec2) -> [Vec2; 2] {
        let across = if self.kind == RoadKind::Path { 0.2 * (to - from) } else { Vec2::ZERO };
        [from + ahead * (0.5 * self.pin) + across, to + ahead * (0.5 * self.pin) - across]
    }

    /// The way to a state.
    fn line(&self, mut state: u32) -> Vec<Vec2> {
        let mut line = vec![self.place(state)];
        loop {
            let Reached { from, how, .. } = self.best[state as usize];
            if from == u32::MAX {
                break;
            }
            if how == Move::Hairpin {
                let [p, q] = self.half_circle(self.place(from), Search::heading(from), self.place(state));
                line.extend([q, p]);
            }
            line.push(self.place(from));
            state = from;
        }
        line.reverse();
        line
    }

    /// The legs of the way to a state that are within `reach` of it, but for the last `skip`
    /// m: each from its nearer end to the farther, and how far back along the way it begins.
    fn beside(&self, state: u32, reach: f32, skip: f32, legs: &mut Vec<(Vec2, Vec2, f32)>) {
        legs.clear();
        let (here, along) = (self.place(state), self.best[state as usize].along);
        let mut state = state;
        while state != u32::MAX {
            let (before, middle, radius, _) = self.best[state as usize].stretch;
            if here.distance(middle) > radius + reach {
                state = before;
                continue;
            }
            while state != before {
                let at = self.best[state as usize];
                if at.from == u32::MAX {
                    return;
                }
                let (to, from) = (self.place(state), self.place(at.from));
                let mut back = along - at.along;
                let mut leg = |a: Vec2, b: Vec2| {
                    let len = a.distance(b);
                    if back + len > skip && crate::geom::project_on_segment(here, a, b).1.distance(here) < reach {
                        legs.push((a, b, back));
                    }
                    back += len;
                };
                if at.how == Move::Hairpin {
                    let [p, q] = self.half_circle(from, Search::heading(at.from), to);
                    leg(to, q);
                    leg(q, p);
                    leg(p, from);
                } else {
                    leg(to, from);
                }
                state = at.from;
            }
        }
    }

    /// Does the road stay clear of the `legs` it came by where it goes on from `here` by
    /// `next`?
    fn clear(&self, mut here: Vec2, legs: &[(Vec2, Vec2, f32)], next: &[Vec2]) -> bool {
        let mut on = 0.0;
        for &to in next {
            for &(a, b, back) in legs {
                // (Not of the stretch it has just come along.)
                let (len, near) = (a.distance(b), 1.6 * self.apart - on - back);
                if near < len && crate::geom::segment_distance_between(here, to, a.lerp(b, (near / len).max(0.0)), b) < self.apart {
                    return false;
                }
            }
            on += here.distance(to);
            here = to;
        }
        true
    }

    /// The way to a state goes on by `next` to another, `cost` in all; unless that has a
    /// better one.
    fn reach(&mut self, from: u32, next: &[Vec2], there: u32, how: Move, cost: f32, room: f32, z: f32, band: (f32, f32)) {
        let at = self.best[from as usize];
        let here = self.place(from);
        let len: f32 = std::iter::once(here).chain(next.iter().copied()).zip(next).map(|(a, b)| a.distance(*b)).sum();
        let (before, middle, radius, moves) = if at.stretch.3 < STRETCH { at.stretch } else { (from, here, 0.0, 0) };
        let radius = next.iter().map(|p| p.distance(middle)).fold(radius, f32::max);
        self.best[there as usize] = Reached { cost, from, how, done: false, room, z, band, along: at.along + len, stretch: (before, middle, radius, moves + 1) };
    }
}

struct Grid {
    origin: Vec2,
    cell: f32,
    nx: i32,
    ny: i32,
    h: Vec<f32>,
    blocked: Vec<bool>,
    /// Extra cost per meter (buildings: skirted where possible).
    toll: Vec<f32>,
    /// Lot index per cell (for counting buildings taken), u32::MAX none.
    lot: Vec<u32>,
}

impl Grid {
    fn idx(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.nx && y < self.ny).then(|| (y * self.nx + x) as usize)
    }
    fn center(&self, x: i32, y: i32) -> Vec2 {
        self.origin + Vec2::new((x as f32 + 0.5) * self.cell, (y as f32 + 0.5) * self.cell)
    }
    fn cell_of(&self, p: Vec2) -> (i32, i32) {
        let q = (p - self.origin) / self.cell;
        (q.x.floor() as i32, q.y.floor() as i32)
    }
}

impl World {
    /// [r19-hills] Does a straight at-grade leg from `a` to `b` need a way
    /// round: the land between climbs faster than the kind takes, or the
    /// leg would be refused for its earthworks?
    pub fn leg_needs_route(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> bool {
        let kind = spec.kind;
        let land = &self.landscape;
        if land.is_flat() || kind == RoadKind::Rail || a.distance(b) < 10.0 {
            return false;
        }
        let grade = land_grade(spec);
        if self.land_climb(a, b) > grade + 0.005 {
            return true;
        }
        if kind == RoadKind::Path {
            return false;
        }
        let floor = crate::landscape::BANK_HEIGHT;
        let (za, zb) = (land.height(a).max(floor), land.height(b).max(floor));
        self.leg_earthwork(a, b, za, zb, spec).abs() >= TERRAIN_REFUSE
    }

    /// [r19-hills] A way up (or down) the hill between `a` and `b` for a
    /// way of `kind` whose straight leg climbs faster than the kind takes:
    /// `None` when the straight leg will do (or the land is flat, or it is
    /// track); `Some(Err(why))` when no way within the grade fits on dry
    /// land near the line, saying how steep and what would work.
    pub fn hill_route(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> Option<Result<HillRoute, String>> {
        if !self.leg_needs_route(a, b, spec) {
            return None;
        }
        Some(self.search_hill_route(a, b, spec).ok_or_else(|| self.no_route_why(a, b, spec)))
    }

    /// [r19-hills] The road drawn along `points` at `levels` with every
    /// leg at grade that climbs too steeply for its kind replaced by a way
    /// up the hill (`hill_route`): `None` when no leg needs one (or the
    /// road is curved: the caller passes straight roads only);
    /// `Some(Err(why))` for the first leg no way fits, said with which leg.
    pub fn hill_route_along(&self, points: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Option<Result<HillRoute, String>> {
        if points.len() < 2 {
            return None;
        }
        let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let floor = crate::landscape::BANK_HEIGHT;
        let mut out = HillRoute { points: vec![points[0]], levels: vec![lv(0)], length: 0.0, rise: 0.0, steepest: 0.0, grade: land_grade(spec), hairpins: 0, earthwork: 0.0, buildings: 0 };
        let mut any = false;
        for i in 0..points.len() - 1 {
            let (a, b) = (points[i], points[i + 1]);
            let routed = if lv(i) == 0.0 && lv(i + 1) == 0.0 { self.hill_route(a, b, spec) } else { None };
            match routed {
                None => {
                    out.points.push(b);
                    out.levels.push(lv(i + 1));
                    out.length += a.distance(b);
                    if lv(i) == 0.0 && lv(i + 1) == 0.0 {
                        out.steepest = out.steepest.max(self.land_climb(a, b));
                    }
                }
                Some(Err(why)) if points.len() > 2 => return Some(Err(format!("between points {} and {}: {why}", i + 1, i + 2))),
                Some(Err(why)) => return Some(Err(why)),
                Some(Ok(r)) => {
                    any = true;
                    out.points.extend_from_slice(&r.points[1..]);
                    out.levels.extend(vec![0.0; r.points.len() - 1]);
                    out.length += r.length;
                    out.steepest = out.steepest.max(r.steepest);
                    out.hairpins += r.hairpins;
                    out.earthwork = out.earthwork.max(r.earthwork);
                    out.buildings += r.buildings;
                }
            }
        }
        if !any {
            return None;
        }
        // [r46-bends] Around the corners at the points drawn too.
        let (road, _) = self.around_corners(self.effective_plan(), None, Drawn { points: &out.points, levels: &out.levels, ..Default::default() }, false, spec, &[]);
        if let Some(sharp) = road.too_sharp {
            return Some(Err(sharp.why));
        }
        (out.points, out.levels) = (road.points, road.levels);
        let land = &self.landscape;
        out.rise = (land.height(points[points.len() - 1]).max(floor) - land.height(points[0]).max(floor)).abs();
        Some(Ok(out))
    }

    /// Why no way up was found, and what would work.
    fn no_route_why(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> String {
        let kind = spec.kind;
        let land = &self.landscape;
        let floor = crate::landscape::BANK_HEIGHT;
        let grade = land_grade(spec);
        let what = land_grade_label(spec);
        let d = a.distance(b);
        let rise = (land.height(b).max(floor) - land.height(a).max(floor)).abs();
        let climb = self.land_climb(a, b);
        if land.is_water(a) || land.is_water(b) {
            return "an end is in the water: start and end it on dry land".to_string();
        }
        let mut try_: Vec<String> = Vec::new();
        if grade < LOCAL_STREET_GRADE && kind == RoadKind::Street {
            try_.push(format!("a local street (one lane each way, to {:.0}%)", LOCAL_STREET_GRADE * 100.0));
        }
        if kind != RoadKind::Path {
            try_.push("a path, which climbs in flights of steps (to 60%)".to_string());
        }
        if rise <= d * way_grade(kind) {
            try_.push("a tunnel through the hill (the Tunnel level)".to_string());
        }
        try_.push("ends farther apart, or a stop part way up and a second leg from there".to_string());
        format!(
            // [r19-qa2] Both figures named: "climbs 119% (95 m over 447 m)"
            // read as a sum gone wrong (that is 21% end to end).
            "no way up fits: the land rises {:.0} m over {:.0} m ({:.0}% end to end, {:.0}% at the steepest), {what} takes {:.0}% at most, and no route within that grade was found on dry land near the line; try {}",
            rise,
            d,
            rise / d.max(1.0) * 100.0,
            climb * 100.0,
            grade * 100.0,
            try_.join(", or ")
        )
    }

    /// The search. Where the way found does not hold on the land as it lies (a bend too
    /// steep between grid points), again with less of a bench, and then without hairpins.
    fn search_hill_route(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> Option<HillRoute> {
        let grid = self.hill_grid(a, b, spec)?;
        // (No way at all: none with less either.)
        let first = self.search_hill_route_with(a, b, spec, &grid, true, 1.0)?;
        first.or_else(|| [(true, 0.75), (true, 0.5), (false, 0.75)].into_iter().find_map(|(pins, bench)| self.search_hill_route_with(a, b, spec, &grid, pins, bench).flatten()))
    }

    /// The land around the line from `a` to `b`, as far as a way up may wind.
    fn hill_grid(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> Option<Grid> {
        let land = &self.landscape;
        let floor = crate::landscape::BANK_HEIGHT;
        if land.is_water(a) || land.is_water(b) {
            return None;
        }
        let hw = spec.widths().carriageway;
        let rise = (land.height(b).max(floor) - land.height(a).max(floor)).abs();
        // Room around the line to wind in: more for a long climb.
        let margin = (0.35 * (rise / (land_grade(spec) * STEP_SLACK)).max(a.distance(b))).clamp(150.0, 1400.0);
        let edge = land.land_half() - 20.0;
        let lo = (a.min(b) - Vec2::splat(margin)).max(Vec2::splat(-edge));
        let hi = (a.max(b) + Vec2::splat(margin)).min(Vec2::splat(edge));
        if hi.x <= lo.x || hi.y <= lo.y {
            return None;
        }
        let area = (hi.x - lo.x) * (hi.y - lo.y);
        let cell = (area / CELLS).sqrt().clamp(*CELL.start(), *CELL.end()).max((area / MAX_CELLS).sqrt());
        // (The legs of a hairpin whole cells apart, so that they are no farther than they must.)
        let cell = pin_of(spec) / (pin_of(spec) / cell).round().max(1.0);
        let (nx, ny) = (((hi.x - lo.x) / cell).ceil() as i32, ((hi.y - lo.y) / cell).ceil() as i32);
        let n = (nx * ny) as usize;
        let mut grid = Grid { origin: lo, cell, nx, ny, h: vec![0.0; n], blocked: vec![false; n], toll: vec![0.0; n], lot: vec![u32::MAX; n] };
        for y in 0..ny {
            for x in 0..nx {
                let i = (y * nx + x) as usize;
                let c = grid.center(x, y);
                grid.h[i] = land.height(c).max(floor);
                grid.blocked[i] = land.water_distance(c) < hw + 2.0 || land.is_water(c);
            }
        }
        // The city's buildings: skirted (a toll per meter) where a way
        // around exists, counted where the route takes one.
        let lots: Vec<(LotId, &crate::zoning::Lot)> = self
            .lots
            .iter()
            .filter(|(_, l)| l.building.is_some() && l.polygon.len() >= 3 && l.center.x > lo.x - 80.0 && l.center.y > lo.y - 80.0 && l.center.x < hi.x + 80.0 && l.center.y < hi.y + 80.0)
            .collect();
        for (k, (_, l)) in lots.iter().enumerate() {
            let (pl, ph) = crate::geom::bounds(&l.polygon);
            let (x0, y0) = grid.cell_of(pl - Vec2::splat(hw));
            let (x1, y1) = grid.cell_of(ph + Vec2::splat(hw));
            for y in y0.max(0)..=y1.min(ny - 1) {
                for x in x0.max(0)..=x1.min(nx - 1) {
                    let c = grid.center(x, y);
                    if crate::zoning::point_in_polygon(c, &l.polygon) || crate::geom::distance_to_polyline(c, &l.polygon) < hw {
                        let i = (y * nx + x) as usize;
                        grid.toll[i] = 15.0;
                        grid.lot[i] = k as u32;
                    }
                }
            }
        }
        let ends = [a, b].map(|p| grid.cell_of(p)).map(|(x, y)| grid.idx(x, y));
        let [Some(ia), Some(ib)] = ends else { return None };
        // The ends may be on the bank: the search starts and ends there.
        grid.blocked[ia] = false;
        grid.blocked[ib] = false;
        (ia != ib).then_some(grid)
    }

    /// The cheapest way up on `grid`, its road at most `bench` of what the network cuts and
    /// fills off the land: `None` where there is none, `Some(None)` where the one found does
    /// not hold.
    fn search_hill_route_with(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec, grid: &Grid, pins: bool, bench: f32) -> Option<Option<HillRoute>> {
        let kind = spec.kind;
        let land = &self.landscape;
        let floor = crate::landscape::BANK_HEIGHT;
        let grade = land_grade(spec);
        let target = grade * STEP_SLACK;
        let hw = spec.widths().carriageway;
        let rise = (land.height(b).max(floor) - land.height(a).max(floor)).abs();
        let (cell, nx) = (grid.cell, grid.nx);
        let ia = grid.idx(grid.cell_of(a).0, grid.cell_of(a).1)?;
        let tightest = TIGHTEST * turning_radius(spec);
        let pin = pin_of(spec);
        // As grid offsets, to the left of each heading (its rounding must leave the room).
        let pin_steps = DIRS.map(|(dx, dy)| {
            let left = Vec2::new(dy as f32, -dx as f32).normalize();
            (0..).map(|k| (left * (pin / cell + 0.1 * k as f32)).round()).find(|o| o.length() * cell >= 0.99 * pin).unwrap_or_default()
        });
        let turn_toll = cell * 0.6 + if grade <= super::water::STREET_GRADE + 1e-4 { 25.0 } else { 6.0 };
        let pin_toll = 120.0 + 8.0 * pin;
        // Earthwork: meters of cut or fill across the slope cost this many
        // meters of road per meter of height.
        let cross_toll = 1.5;
        let goal_h = land.height(b).max(floor);
        // (Twice what is left at least: a way almost as good in a tenth of the time.)
        let heur = |c: Vec2, h: f32| 2.0 * c.distance(b).max((h - goal_h).abs() / target);
        // [r22-hills] The road may sit up to `bench` off the land, as the network
        // eases a town street. Steps used to have to climb within the grade
        // on the land itself, so on Harvey's steep hills no way up was found.
        // (Half a meter to spare: the road as laid lies a little beside the grid's steps.)
        let bench = if kind == RoadKind::Path { 1.0 } else { (BENCH_EARTHWORK - 0.5) * bench };
        let unknown = Reached { cost: f32::INFINITY, from: u32::MAX, how: Move::Start, done: false, room: f32::INFINITY, z: 0.0, band: (0.0, 0.0), along: 0.0, stretch: (u32::MAX, a, 0.0, 0) };
        let mut s = Search { grid, start: a, kind, tightest, pin, apart: 2.0 * hw + 1.0 + 0.5 * cell, grade: target, bench, best: vec![unknown; grid.h.len() * 16] };
        let z0 = land.height(a).max(floor);
        let end = |p: Vec2, h: f32, top: bool| (h - if top && !self.on_a_street(p) { bench } else { END_BENCH }, h + END_BENCH);
        let ends = (end(a, z0, z0 > goal_h), end(b, goal_h, goal_h > z0));
        s.best[ia * 16] = Reached { cost: 0.0, z: z0, band: ends.0, ..unknown };
        let mut open = BinaryHeap::from([Open { f: heur(a, z0), g: 0.0, state: ia as u32 * 16 }]);
        let mut found: Option<u32> = None;
        let mut expanded = 0usize;
        let mut legs = Vec::new();
        let dry = |p: Vec2| land.height(p).max(floor);
        // A leg by the land at its middle too (but a path has steps).
        let leg = |from: Vec2, to: Vec2, h: f32| {
            let half = 0.5 * from.distance(to);
            let middle = if kind == RoadKind::Path { None } else { Some((half, dry(from.midpoint(to)))) };
            let rest = if middle.is_some() { half } else { 2.0 * half };
            middle.into_iter().chain([(rest, h)])
        };
        while let Some(Open { g, state, .. }) = open.pop() {
            let at = s.best[state as usize];
            if at.done || g > at.cost {
                continue;
            }
            s.best[state as usize].done = true;
            let (here, first) = (s.place(state), at.how == Move::Start);
            let (ahead, near) = (s.ahead(state), 1.6 * s.apart);
            // From near the end straight there.
            let rest = here.distance(b);
            if !first && rest <= (cell * 2.5).max(20.0) {
                let straight = rest < 1.0 || s.room(state, ahead, b - here, rest).is_some_and(|room| room >= 0.0);
                s.beside(state, s.apart + rest, near, &mut legs);
                let there = s.band(state, leg(here, b, goal_h)).is_some_and(|(lo, hi)| lo <= ends.1.1 && hi >= ends.1.0);
                if straight && there && s.clear(here, &legs, &[b]) {
                    found = Some(state);
                    break;
                }
            }
            s.beside(state, s.apart + 2.24 * cell, near, &mut legs);
            expanded += 1;
            if expanded > MAX_EXPANSIONS {
                break;
            }
            let (cx, cy) = ((state / 16) as i32 % nx, (state / 16) as i32 / nx);
            let dir = (state % 16) as i32;
            // Steps: any way from the start, and then as far around as the road turns.
            for t in if first { 0..16 } else { -3..4 } {
                let nd = (dir + t).rem_euclid(16);
                let (dx, dy) = DIRS[nd as usize];
                let Some(ni) = s.grid.idx(cx + dx, cy + dy) else { continue };
                // (A long step's middle, between two cells, is checked too.)
                let half = s.grid.idx(cx + dx / 2, cy + dy / 2).filter(|_| dx.abs() + dy.abs() == 3);
                let there = ni * 16 + nd as usize;
                if s.grid.blocked[ni] || half.is_some_and(|i| s.grid.blocked[i]) || s.best[there].done {
                    continue;
                }
                let next = s.grid.center(cx + dx, cy + dy);
                let len = here.distance(next);
                let Some(room) = s.room(state, ahead, next - here, len) else { continue };
                let h = s.grid.h[ni];
                let Some(band) = s.band(state, leg(here, next, h)) else { continue };
                let z = h.clamp(at.z - target * len, at.z + target * len).clamp(band.0, band.1);
                // How much the land falls across the way here: the bench's
                // cut and fill.
                let side = Vec2::new(-(dy as f32), dx as f32).normalize() * (hw + 2.0);
                let across = (self.landscape_h(&s.grid, next + side) - self.landscape_h(&s.grid, next - side)).abs();
                let bend = if first { 0.0 } else { turn_toll * t.abs() as f32 };
                let cost = g + len * (1.0 + s.grid.toll[ni]) + bend + (across + 2.0 * (z - h).abs()) * cross_toll;
                if cost < s.best[there].cost && s.clear(here, &legs, &[next]) {
                    s.reach(state, &[next], there as u32, Move::Step, cost, room, z, band);
                    open.push(Open { f: cost + heur(next, h), g: cost, state: there as u32 });
                }
            }
            // Hairpins: back the other way, a road's width or more to the side.
            let back = Search::heading(state);
            if first || !pins || s.room(state, ahead, back, 0.5 * pin).is_none_or(|room| room < tightest) {
                continue;
            }
            let mut wide = false;
            for off in [pin_steps[dir as usize], -pin_steps[dir as usize]] {
                let Some(ni) = s.grid.idx(cx + off.x as i32, cy + off.y as i32) else { continue };
                let next = s.grid.center(cx + off.x as i32, cy + off.y as i32);
                // The bend's apex, half a hairpin ahead.
                let apex = here.midpoint(next) + back * (0.5 * pin);
                let (ax, ay) = s.grid.cell_of(apex);
                let Some(ai) = s.grid.idx(ax, ay) else { continue };
                let there = ni * 16 + ((dir + 8) % 16) as usize;
                if s.grid.blocked[ni] || s.grid.blocked[ai] || s.best[there].done {
                    continue;
                }
                // It climbs around its arc, on a bench: cut into the hill on the upper leg
                // and built out on the lower.
                let arc = std::f32::consts::PI * 0.5 * pin;
                let h = s.grid.h[ni];
                let (middle, out) = (here.midpoint(next), 0.5 * (here - next));
                let around = [0.25f32, 0.5, 0.75].map(|t| Vec2::from_angle(std::f32::consts::PI * t)).map(|q| dry(middle + out * q.x + back * (0.5 * pin * q.y)));
                let around = around.into_iter().skip(if kind == RoadKind::Path { 3 } else { 0 }).chain([h]);
                // (Known to a hand, so at the full grade.)
                let stretch = arc / STEP_SLACK / if kind == RoadKind::Path { 1.0 } else { 4.0 };
                let Some(band) = s.band(state, around.map(|h| (stretch, h))) else { continue };
                let z = h.clamp(at.z - target * arc, at.z + target * arc).clamp(band.0, band.1);
                let cost = g + arc * (1.0 + s.grid.toll[ni].max(s.grid.toll[ai])) + pin_toll + 2.0 * (z - h).abs() * cross_toll;
                let [p, q] = s.half_circle(here, back, next);
                if !std::mem::replace(&mut wide, true) {
                    s.beside(state, s.apart + 2.0 * pin, 0.0, &mut legs);
                }
                if cost < s.best[there].cost && s.clear(here, &legs, &[p, q, next]) {
                    s.reach(state, &[p, q, next], there as u32, Move::Hairpin, cost, 0.5 * pin - tightest, z, band);
                    open.push(Open { f: cost + heur(next, h), g: cost, state: there as u32 });
                }
            }
        }
        let end = found?;
        let hairpins = std::iter::successors(Some(end), |&k| Some(s.best[k as usize].from).filter(|k| *k != u32::MAX)).filter(|&k| s.best[k as usize].how == Move::Hairpin).count();
        let mut raw = s.line(end);
        if raw[raw.len() - 1].distance(b) < 1.0 {
            raw.pop();
        }
        raw.push(b);
        raw.dedup_by(|x, y| x.distance(*y) < 0.5);
        // (Straighter where that holds.)
        let Some((points, steepest, earthwork)) = [0.6, 0.3, 0.1].into_iter().find_map(|tol| self.lay_hill_route(&raw, cell * tol, spec)) else { return Some(None) };
        let length = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut taken: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        for w in points.windows(2) {
            let steps = (w[0].distance(w[1]) / (cell * 0.5)).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let (x, y) = grid.cell_of(w[0].lerp(w[1], k as f32 / steps as f32));
                if let Some(i) = grid.idx(x, y) {
                    if grid.lot[i] != u32::MAX {
                        taken.insert(grid.lot[i]);
                    }
                }
            }
        }
        let levels = vec![0.0; points.len()];
        Some(Some(HillRoute { points, levels, length, rise, steepest, grade, hairpins, earthwork, buildings: taken.len() }))
    }

    /// The way found, as straight as within `tol` of its steps, laid around its corners as any
    /// road is and checked on the land as it lies: its points, its steepest climb and its
    /// deepest earthwork. None where it does not hold.
    fn lay_hill_route(&self, raw: &[Vec2], tol: f32, spec: crate::roads::WaySpec) -> Option<(Vec<Vec2>, f32, f32)> {
        let grade = land_grade(spec);
        let road = around_corners(&Drawn { points: &self.merge_route_legs(raw, grade, spec, tol), ..Default::default() }, spec);
        if road.too_sharp.is_some() {
            return None;
        }
        let points = road.points;
        // [r22-hills] A hairpin's short bend at the grade the network eases it to on its bench.
        let eased = self.eased_profile(&points, &vec![0.0; points.len()], spec);
        let steepest = (0..points.len().saturating_sub(1)).map(|i| self.benched_climb(&points, eased.as_deref(), i, spec).unwrap_or_else(|| self.land_climb(points[i], points[i + 1]))).fold(0.0f32, f32::max);
        if steepest > grade + LEG_TOLERANCE {
            return None;
        }
        if points.windows(2).any(|w| self.leg_crosses_water(w[0], w[1])) {
            return None;
        }
        // No leg crosses another (a route that winds over itself).
        for i in 0..points.len().saturating_sub(1) {
            for j in i + 2..points.len().saturating_sub(1) {
                if crate::roads::segment_intersection(points[i], points[i + 1], points[j], points[j + 1]).is_some() {
                    return None;
                }
            }
        }
        let z = |p: Vec2| self.landscape.height(p).max(crate::landscape::BANK_HEIGHT);
        let earthwork = if spec.kind == RoadKind::Path { 0.0 } else { points.windows(2).map(|w| self.leg_earthwork(w[0], w[1], z(w[0]), z(w[1]), spec).abs()).fold(0.0f32, f32::max) };
        (earthwork < TERRAIN_REFUSE).then_some((points, steepest, earthwork))
    }

    /// Height of the land at `p` from the search grid (bilinear-free:
    /// the nearest cell), else the landscape.
    fn landscape_h(&self, grid: &Grid, p: Vec2) -> f32 {
        let (x, y) = grid.cell_of(p);
        match grid.idx(x, y) {
            Some(i) => grid.h[i],
            None => self.landscape.height(p).max(crate::landscape::BANK_HEIGHT),
        }
    }

    /// Does the leg `a`-`b` run over water (sampled every 4 m)?
    fn leg_crosses_water(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) / 4.0).ceil().max(1.0) as usize;
        (1..n).any(|k| self.landscape.is_water(a.lerp(b, k as f32 / n as f32)))
    }

    /// The route's grid steps merged into as few straight legs as keep
    /// within `tol` of the steps' line, within the grade on the land and
    /// off the water. Hairpins keep their points (the line bends sharply).
    fn merge_route_legs(&self, raw: &[Vec2], grade: f32, spec: crate::roads::WaySpec, tol: f32) -> Vec<Vec2> {
        let kind = spec.kind;
        if raw.len() <= 2 {
            return raw.to_vec();
        }
        let land = &self.landscape;
        let floor = crate::landscape::BANK_HEIGHT;
        let z = |p: Vec2| land.height(p).max(floor);
        let ok = |i: usize, j: usize| -> bool {
            let (p, q) = (raw[i], raw[j]);
            if (i + 1..j).any(|k| crate::geom::project_on_segment(raw[k], p, q).1.distance(raw[k]) > tol) {
                return false;
            }
            // (A curve stays one.)
            if raw[i..=j].windows(2).any(|w| turn(q - p, w[1] - w[0]).abs() > KINK) {
                return false;
            }
            if j > i + 1 {
                if self.land_climb(p, q) > grade * 0.97 || self.leg_crosses_water(p, q) {
                    return false;
                }
                if kind != RoadKind::Path && self.leg_earthwork(p, q, z(p), z(q), spec).abs() >= TERRAIN_FIT_WARN {
                    return false;
                }
            }
            true
        };
        let mut out = vec![raw[0]];
        let mut i = 0;
        while i < raw.len() - 1 {
            let mut j = i + 1;
            while j + 1 < raw.len() && ok(i, j + 1) {
                j += 1;
            }
            out.push(raw[j]);
            i = j;
        }
        out
    }

    /// [r19-hills] A tunnel through the hill between `a` and `b`, for a
    /// way the land between is too steep or too high for at grade while
    /// its ends are within a structure's grade of each other: the points
    /// (a portal point a ramp in from each end) and their levels, or None
    /// when the ends are too far apart in height for any tunnel, or a
    /// leg would still be too steep.
    pub fn hill_tunnel(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> Option<(Vec<Vec2>, Vec<f32>)> {
        let kind = spec.kind;
        let land = &self.landscape;
        if land.is_flat() || kind == RoadKind::Rail || !self.leg_needs_route(a, b, spec) {
            return None;
        }
        let floor = crate::landscape::BANK_HEIGHT;
        let d = a.distance(b);
        let rise = (land.height(b).max(floor) - land.height(a).max(floor)).abs();
        if rise > d * way_grade(kind) || d < 60.0 {
            return None;
        }
        if self.leg_crosses_water(a, b) {
            return None;
        }
        // A straight bore from end to end at the ends' heights: it climbs
        // within a structure's grade. Its portals are where the land first
        // stands a tunnel's depth over it from each end; between them the
        // land must stay that far over it (no valley in the middle).
        let (za, zb) = (land.height(a).max(floor), land.height(b).max(floor));
        let n = (d / 4.0).ceil().max(2.0) as usize;
        let cover: Vec<(Vec2, f32)> = (0..=n)
            .map(|k| {
                let t = k as f32 / n as f32;
                let p = a.lerp(b, t);
                (p, (za + (zb - za) * t) - land.height(p).max(floor))
            })
            .collect();
        let deep = -crate::roads::TUNNEL_DEPTH;
        let first = cover.iter().position(|c| c.1 <= -deep)?;
        let last = cover.iter().rposition(|c| c.1 <= -deep)?;
        if last <= first || cover[first..=last].iter().any(|c| c.1 > crate::roads::TUNNEL_LEVEL) {
            return None;
        }
        let points = vec![a, cover[first].0, cover[last].0, b];
        let levels = vec![0.0, cover[first].1, cover[last].1, 0.0];
        if points[0].distance(points[1]) < 1.0 || points[2].distance(points[3]) < 1.0 || !self.steep_legs(&points, &levels, kind).is_empty() {
            return None;
        }
        if self.road_refusal(&points, &levels, spec).is_some() {
            return None;
        }
        Some((points, levels))
    }
}
