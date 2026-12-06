//! [r19-hills] Roads up mountains (Harvey 2026-11-27: "when I try to click
//! the two spots it gives me an error that is red and wont let me set the
//! plan"). A leg drawn straight up a hill steeper than its kind takes used
//! to be refused, and the only way up the Road tool offered was a fixed
//! zig-zag (`World::switchback`), found on gentle, even slopes only.
//!
//! `World::hill_route` searches the land for a way up instead: A* over a
//! grid of the terrain, each step heading one of 16 directions, turning at
//! most 22.5° a step (a turning radius) or doubling back on a hairpin set
//! a road's width or more to the side. Every step climbs within the kind's
//! grade (the same limit `land_grade` gives the warning), water is never
//! crossed, the city's buildings are skirted where a way round exists
//! (and counted where none does), and the cost is the length with a toll
//! per bend, per hairpin and per metre of earthwork, so the route follows
//! the contours and keeps its hairpins few. The steps are then merged into
//! as few straight legs as keep each within the grade on the land as it
//! lies (its steepest 20 m, as the warning judges it).
//!
//! `World::hill_tunnel` is the other answer: when the two ends are within
//! a structure's grade of each other and only the hill between is in the
//! way, a bored tunnel with a portal ramp at each end.

use super::water::{land_grade, land_grade_label, way_grade, BENCH_EARTHWORK, LOCAL_STREET_GRADE, TERRAIN_FIT_WARN, TERRAIN_REFUSE};
use super::*;
use crate::roads::RoadKind;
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
    /// Metres along it.
    pub length: f32,
    /// Metres it climbs between its ends.
    pub rise: f32,
    /// The steepest any leg climbs on the land (over 20 m), 0..1.
    pub steepest: f32,
    /// The grade the kind takes, 0..1.
    pub grade: f32,
    /// Places it doubles back.
    pub hairpins: usize,
    /// The deepest cut or highest fill along it, metres.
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
/// At most this many grid cells in the search.
const MAX_CELLS: usize = 48_000;
/// Give up after this many expanded states.
const MAX_EXPANSIONS: usize = 3_000_000;
/// Steps aim this far under the kind's grade: the land between grid
/// points is not a plane, and the legs merged from them are checked on it.
const STEP_SLACK: f32 = 0.88;
/// A leg is accepted this far over the kind's grade (as `switchback`).
pub const LEG_TOLERANCE: f32 = 0.012;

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

/// How a state was reached: a step (with the turn), or a hairpin to one
/// side, from the previous state.
#[derive(Clone, Copy, PartialEq)]
enum Move {
    Start,
    Step,
    Hairpin(i8),
}

struct Grid {
    origin: Vec2,
    cell: f32,
    nx: i32,
    ny: i32,
    h: Vec<f32>,
    blocked: Vec<bool>,
    /// Extra cost per metre (buildings: skirted where possible).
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
    pub fn leg_needs_route(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> bool {
        let land = &self.landscape;
        if land.is_flat() || kind == RoadKind::Rail || a.distance(b) < 10.0 {
            return false;
        }
        let grade = land_grade(kind, lanes_fwd, lanes_bwd);
        if self.land_climb(a, b) > grade + 0.005 {
            return true;
        }
        if kind == RoadKind::Path {
            return false;
        }
        let floor = crate::landscape::BANK_HEIGHT;
        let (za, zb) = (land.height(a).max(floor), land.height(b).max(floor));
        self.leg_earthwork(a, b, za, zb, kind, lanes_fwd, lanes_bwd).abs() >= TERRAIN_REFUSE
    }

    /// [r19-hills] A way up (or down) the hill between `a` and `b` for a
    /// way of `kind` whose straight leg climbs faster than the kind takes:
    /// `None` when the straight leg will do (or the land is flat, or it is
    /// track); `Some(Err(why))` when no way within the grade fits on dry
    /// land near the line, saying how steep and what would work.
    pub fn hill_route(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<Result<HillRoute, String>> {
        if !self.leg_needs_route(a, b, kind, lanes_fwd, lanes_bwd) {
            return None;
        }
        Some(self.search_hill_route(a, b, kind, lanes_fwd, lanes_bwd).ok_or_else(|| self.no_route_why(a, b, kind, lanes_fwd, lanes_bwd)))
    }

    /// [r19-hills] The road drawn along `points` at `levels` with every
    /// leg at grade that climbs too steeply for its kind replaced by a way
    /// up the hill (`hill_route`): `None` when no leg needs one (or the
    /// road is curved: the caller passes straight roads only);
    /// `Some(Err(why))` for the first leg no way fits, said with which leg.
    pub fn hill_route_along(&self, points: &[Vec2], levels: &[f32], kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<Result<HillRoute, String>> {
        if points.len() < 2 {
            return None;
        }
        let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let floor = crate::landscape::BANK_HEIGHT;
        let mut out = HillRoute { points: vec![points[0]], levels: vec![lv(0)], length: 0.0, rise: 0.0, steepest: 0.0, grade: land_grade(kind, lanes_fwd, lanes_bwd), hairpins: 0, earthwork: 0.0, buildings: 0 };
        let mut any = false;
        for i in 0..points.len() - 1 {
            let (a, b) = (points[i], points[i + 1]);
            let routed = if lv(i) == 0.0 && lv(i + 1) == 0.0 { self.hill_route(a, b, kind, lanes_fwd, lanes_bwd) } else { None };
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
        let land = &self.landscape;
        out.rise = (land.height(points[points.len() - 1]).max(floor) - land.height(points[0]).max(floor)).abs();
        Some(Ok(out))
    }

    /// Why no way up was found, and what would work.
    fn no_route_why(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> String {
        let land = &self.landscape;
        let floor = crate::landscape::BANK_HEIGHT;
        let grade = land_grade(kind, lanes_fwd, lanes_bwd);
        let what = land_grade_label(kind, lanes_fwd, lanes_bwd);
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
        try_.push("ends further apart, or a stop part way up and a second leg from there".to_string());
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

    /// The search, with hairpins; where the way found does not hold on the
    /// land as it lies (a bend too steep between grid points), again
    /// winding round the hill without them.
    fn search_hill_route(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<HillRoute> {
        self.search_hill_route_with(a, b, kind, lanes_fwd, lanes_bwd, true).or_else(|| self.search_hill_route_with(a, b, kind, lanes_fwd, lanes_bwd, false))
    }

    fn search_hill_route_with(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8, pins: bool) -> Option<HillRoute> {
        let land = &self.landscape;
        let floor = crate::landscape::BANK_HEIGHT;
        if land.is_water(a) || land.is_water(b) {
            return None;
        }
        let grade = land_grade(kind, lanes_fwd, lanes_bwd);
        let target = grade * STEP_SLACK;
        let hw = crate::roads::WaySpec::new(kind, lanes_fwd, lanes_bwd, None).widths().carriageway;
        let d = a.distance(b);
        let rise = (land.height(b).max(floor) - land.height(a).max(floor)).abs();
        let need = rise / target;
        // Room round the line to wind in: more for a long climb.
        let margin = (0.35 * need.max(d)).clamp(150.0, 1400.0);
        let edge = land.land_half() - 20.0;
        let lo = (a.min(b) - Vec2::splat(margin)).max(Vec2::splat(-edge));
        let hi = (a.max(b) + Vec2::splat(margin)).min(Vec2::splat(edge));
        if hi.x <= lo.x || hi.y <= lo.y {
            return None;
        }
        let min_cell = match kind {
            RoadKind::Path => 5.0,
            _ if grade <= super::water::STREET_GRADE + 1e-4 => 12.0,
            _ if grade <= super::water::AVENUE_GRADE + 1e-4 => 10.0,
            _ => 8.0,
        };
        let area = (hi.x - lo.x) * (hi.y - lo.y);
        let cell = (area / MAX_CELLS as f32).sqrt().max(min_cell);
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
        // The city's buildings: skirted (a toll per metre) where a way
        // round exists, counted where the route takes one.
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
                        grid.toll[i] = 6.0;
                        grid.lot[i] = k as u32;
                    }
                }
            }
        }
        let (sa, sb) = (grid.cell_of(a), grid.cell_of(b));
        let (Some(ia), Some(ib)) = (grid.idx(sa.0, sa.1), grid.idx(sb.0, sb.1)) else { return None };
        if ia == ib {
            return None;
        }
        // The ends may be on the bank: the search starts and ends there.
        grid.blocked[ia] = false;
        grid.blocked[ib] = false;
        // Hairpin: the legs either side this far apart, centre to centre.
        let pin_w = (2.0 * hw + 8.0).max(12.0);
        let pin_cells = (pin_w / cell).ceil().max(1.0);
        let turn_toll = cell * 0.6 + if grade <= super::water::STREET_GRADE + 1e-4 { 25.0 } else { 6.0 };
        let pin_toll = 60.0 + 4.0 * pin_w;
        let tight = grade > super::water::STREET_GRADE + 1e-4;
        // Earthwork: metres of cut or fill across the slope cost this many
        // metres of road per metre of height.
        let cross_toll = 1.5;
        let goal_h = grid.h[ib];
        let heur = |i: usize| -> f32 {
            let (x, y) = ((i as i32) % nx, (i as i32) / nx);
            let dist = Vec2::new((x - sb.0) as f32, (y - sb.1) as f32).length() * cell;
            dist.max((grid.h[i] - goal_h).abs() / target)
        };
        // Next to the end, a cell from which a straight run to the end
        // keeps within the grade ends the search (the end's own cell may
        // sit on a knoll no step reaches within the grade).
        let near_goal = |i: usize| -> bool {
            let (x, y) = ((i as i32) % nx, (i as i32) / nx);
            let c = grid.center(x, y);
            let dist = c.distance(b);
            dist <= cell * 2.5 && dist >= 1.0 && (grid.h[i] - land.height(b).max(floor)).abs() <= target * dist
        };
        let states = n * 16;
        let mut g = vec![f32::INFINITY; states];
        let mut came: Vec<u32> = vec![u32::MAX; states];
        let mut how: Vec<Move> = vec![Move::Start; states];
        // [r22-hills] The road's own height along the way to each state: it
        // climbs within the grade and may sit up to `bench` off the land (cut
        // into the slope on a bench, or built out over it), as the network
        // eases a town street. Steps used to have to climb within the grade
        // on the land itself, so on Harvey's steep hills no way up was found.
        let bench = if kind == RoadKind::Path { 1.0 } else { BENCH_EARTHWORK };
        let mut zs: Vec<f32> = vec![0.0; states];
        let mut open = BinaryHeap::new();
        for dir in 0..16 {
            let s = (ia * 16 + dir) as u32;
            g[s as usize] = 0.0;
            zs[s as usize] = land.height(a).max(floor);
            open.push(Open { f: heur(ia), g: 0.0, state: s });
        }
        let mut found: Option<u32> = None;
        let mut expanded = 0usize;
        while let Some(Open { g: gs, state, .. }) = open.pop() {
            if gs > g[state as usize] {
                continue;
            }
            let (ci, dir) = ((state / 16) as usize, (state % 16) as usize);
            let zc = zs[state as usize];
            let at_goal = (ci == ib && (zc - goal_h).abs() <= bench) || (near_goal(ci) && (zc - grid.h[ci]).abs() <= 0.5);
            if at_goal {
                found = Some(state);
                break;
            }
            expanded += 1;
            if expanded > MAX_EXPANSIONS {
                break;
            }
            let (cx, cy) = ((ci as i32) % nx, (ci as i32) / nx);
            let first = how[state as usize] == Move::Start;
            let mut relax = |ni: usize, nd: usize, cost: f32, mv: Move, z: f32, open: &mut BinaryHeap<Open>| {
                let s = ni * 16 + nd;
                let ng = gs + cost;
                if ng < g[s] {
                    g[s] = ng;
                    zs[s] = z;
                    came[s] = state;
                    how[s] = mv;
                    open.push(Open { f: ng + heur(ni), g: ng, state: s as u32 });
                }
            };
            // Steps: straight on, or a 22.5° bend (any heading from the
            // start); a town street, an avenue or a path may bend 45° in a
            // step (a tight turn up a knoll or round a summit), at twice
            // the toll; a highway keeps its wide curves.
            let turns: &[i32] = if first {
                &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
            } else if tight {
                &[0, 1, -1, 2, -2]
            } else {
                &[0, 1, -1]
            };
            for &t in turns {
                let nd = ((dir as i32 + t).rem_euclid(16)) as usize;
                let (dx, dy) = DIRS[nd];
                let Some(ni) = grid.idx(cx + dx, cy + dy) else { continue };
                if grid.blocked[ni] {
                    continue;
                }
                let len = ((dx * dx + dy * dy) as f32).sqrt() * cell;
                let zn = grid.h[ni].clamp(zc - target * len, zc + target * len);
                let off = (zn - grid.h[ni]).abs();
                if off > bench {
                    continue;
                }
                // Nor a gully or a knoll between the two cells deeper than
                // the bench (the cells' heights alone missed them).
                let mid = grid.center(cx, cy).lerp(grid.center(cx + dx, cy + dy), 0.5);
                if kind != RoadKind::Path && (land.height(mid).max(floor) - 0.5 * (zc + zn)).abs() > bench + 0.25 * target * len {
                    continue;
                }
                // A long step's middle (between two cells) is checked too.
                if dx.abs() + dy.abs() == 3 {
                    let (mx, my) = (cx + dx / 2, cy + dy / 2);
                    if let Some(mi) = grid.idx(mx, my) {
                        if grid.blocked[mi] {
                            continue;
                        }
                    }
                }
                // How much the land falls across the way here: the bench's
                // cut and fill.
                let side = Vec2::new(-(dy as f32), dx as f32).normalize() * (hw + 2.0);
                let c = grid.center(cx + dx, cy + dy);
                let across = (self.landscape_h(&grid, c + side) - self.landscape_h(&grid, c - side)).abs();
                let bend = if first || t == 0 { 0.0 } else { turn_toll * t.abs() as f32 };
                let cost = len * (1.0 + grid.toll[ni]) + bend + across * cross_toll + off * cross_toll * 2.0;
                relax(ni, nd, cost, Move::Step, zn, &mut open);
            }
            if first || !pins {
                continue;
            }
            // Hairpins: back the other way, a road's width or more to the side.
            let (dx, dy) = DIRS[dir];
            let fwd = Vec2::new(dx as f32, dy as f32).normalize();
            for side in [-1i8, 1] {
                let perp = Vec2::new(-fwd.y, fwd.x) * side as f32;
                let off = perp * pin_cells;
                let (ox, oy) = (off.x.round() as i32, off.y.round() as i32);
                if ox == 0 && oy == 0 {
                    continue;
                }
                let Some(ni) = grid.idx(cx + ox, cy + oy) else { continue };
                // The bend's apex, half a hairpin ahead.
                let apex = Vec2::new(cx as f32, cy as f32) + off * 0.5 + fwd * (pin_cells * 0.5);
                let Some(ai) = grid.idx(apex.x.round() as i32, apex.y.round() as i32) else { continue };
                if grid.blocked[ni] || grid.blocked[ai] {
                    continue;
                }
                // The turn climbs within the grade round its arc (a turn
                // straight across a slope climbs 0.64 of it: hairpins hold
                // on slopes to about 1.5 times the grade, as on a spur).
                // [r22-hills] On a slope steeper than that the bend sits on a
                // bench: cut into the hill on the upper leg and built out on
                // the lower, each at most `BENCH_EARTHWORK` (the network eases a
                // street's nodes within its earthwork band). Without it no
                // hairpin held on Harvey's hills (40-150% flanks): no way up.
                let arc = std::f32::consts::PI * 0.5 * pin_w;
                let rise = target * arc * 0.6;
                let zn = grid.h[ni].clamp(zc - rise, zc + rise);
                let off = (zn - grid.h[ni]).abs();
                if off > bench || (grid.h[ai] - 0.5 * (zc + zn)).abs() > bench + 0.5 * rise {
                    continue;
                }
                let nd = (dir + 8) % 16;
                let cost = arc * (1.0 + grid.toll[ni].max(grid.toll[ai])) + pin_toll + off * cross_toll * 2.0;
                relax(ni, nd, cost, Move::Hairpin(side), zn, &mut open);
            }
        }
        let end = found?;
        // Back from the end: the cells (with each hairpin's apex).
        let mut chain: Vec<(u32, Move)> = Vec::new();
        let mut s = end;
        loop {
            chain.push((s, how[s as usize]));
            let p = came[s as usize];
            if p == u32::MAX {
                break;
            }
            s = p;
        }
        chain.reverse();
        let mut raw: Vec<Vec2> = Vec::new();
        let mut hairpins = 0;
        let mut prev_dir = 0usize;
        for (k, &(st, mv)) in chain.iter().enumerate() {
            let ci = (st / 16) as usize;
            let (cx, cy) = ((ci as i32) % nx, (ci as i32) / nx);
            if let Move::Hairpin(side) = mv {
                hairpins += 1;
                let (dx, dy) = DIRS[prev_dir];
                let fwd = Vec2::new(dx as f32, dy as f32).normalize();
                let perp = Vec2::new(-fwd.y, fwd.x) * side as f32;
                let from = *raw.last().unwrap_or(&grid.center(cx, cy));
                // Two points round the bend: out ahead, across, back.
                raw.push(from + fwd * (pin_w * 0.45) + perp * (pin_w * 0.2));
                raw.push(from + fwd * (pin_w * 0.45) + perp * (pin_w * 0.8));
            }
            let c = if k == 0 { a } else if ci == ib { b } else { grid.center(cx, cy) };
            raw.push(c);
            prev_dir = (st % 16) as usize;
        }
        if raw.last() != Some(&b) {
            raw.push(b);
        }
        raw.dedup_by(|x, y| x.distance(*y) < 0.5);
        let points = self.merge_route_legs(&raw, grade, kind, lanes_fwd, lanes_bwd, cell * 0.6);
        // Checked on the land as it lies; [r22-hills] a hairpin's short bend
        // at the grade the network eases it to on its bench.
        let flat_levels = vec![0.0; points.len()];
        let eased = self.eased_profile(&points, &flat_levels, kind, lanes_fwd, lanes_bwd);
        let steepest = (0..points.len().saturating_sub(1)).map(|i| self.benched_climb(&points, eased.as_deref(), i, kind, lanes_fwd, lanes_bwd).unwrap_or_else(|| self.land_climb(points[i], points[i + 1]))).fold(0.0f32, f32::max);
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
        let z = |p: Vec2| land.height(p).max(floor);
        let earthwork = if kind == RoadKind::Path { 0.0 } else { points.windows(2).map(|w| self.leg_earthwork(w[0], w[1], z(w[0]), z(w[1]), kind, lanes_fwd, lanes_bwd).abs()).fold(0.0f32, f32::max) };
        if earthwork >= TERRAIN_REFUSE {
            return None;
        }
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
        Some(HillRoute { points, levels, length, rise, steepest, grade, hairpins, earthwork, buildings: taken.len() })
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
    fn merge_route_legs(&self, raw: &[Vec2], grade: f32, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8, tol: f32) -> Vec<Vec2> {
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
            if j > i + 1 {
                if self.land_climb(p, q) > grade * 0.97 || self.leg_crosses_water(p, q) {
                    return false;
                }
                if kind != RoadKind::Path && self.leg_earthwork(p, q, z(p), z(q), kind, lanes_fwd, lanes_bwd).abs() >= TERRAIN_FIT_WARN {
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
    pub fn hill_tunnel(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<(Vec<Vec2>, Vec<f32>)> {
        let land = &self.landscape;
        if land.is_flat() || kind == RoadKind::Rail || !self.leg_needs_route(a, b, kind, lanes_fwd, lanes_bwd) {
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
        if self.road_refusal(&points, &levels, kind, lanes_fwd, lanes_bwd).is_some() {
            return None;
        }
        Some((points, levels))
    }
}
