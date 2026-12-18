//! [r25-site] The highway and the railway to elsewhere on a real site
//! (plan R2a): routed over the ground as it lies instead of the two straight
//! lines a generated map gets.
//!
//! Each is searched on a coarse grid of the land out to where ways to
//! elsewhere end (`Landscape::way_reach`): from a point beside the middle
//! of the map (the middle itself is left for the city) the cheapest ways
//! out to two sides, where a metre costs more the steeper it climbs (past
//! the kind's grade it costs dearly), a metre of bridge costs many metres
//! of road, and leaving across the sea is the last resort. The steps are
//! then smoothed into curves. A start that cannot be reached by land (an
//! island, a headland whose only neck is one way out) gets nothing laid
//! and a note saying so.

use super::water::{RAIL_GRADE, STREET_GRADE};
use super::*;
use crate::landscape::{HIGHWAY_HALF_GAP, HIGHWAY_LANES};

/// Grid spacing of the search, about (it divides the square evenly).
const STEP: f32 = 120.0;
/// A metre of bridge costs this many metres of level road.
const BRIDGE_COST: f32 = 25.0;
/// The longest water a way may cross in one go.
const MAX_BRIDGE: f32 = 1500.0;
/// Ways keep this far from the middle of the map where they can.
const CORE: f32 = 380.0;
/// What a step of each heading is, in grid cells.
const DIRS: [(i32, i32); 16] = [(1, 0), (2, 1), (1, 1), (1, 2), (0, 1), (-1, 2), (-1, 1), (-2, 1), (-1, 0), (-2, -1), (-1, -1), (-1, -2), (0, -1), (1, -2), (1, -1), (2, -1)];

struct Search {
    half: f32,
    step: f32,
    n: usize,
    h: Vec<f32>,
    wet: Vec<bool>,
    sea: Vec<bool>,
}

/// A way found: its centre line from one end out at elsewhere to the other.
struct Way {
    points: Vec<Vec2>,
    cost: f32,
}

impl Search {
    fn new(land: &Landscape) -> Search {
        // Ends 30 m short of the reach: the built way runs on straight to
        // it (`reach_elsewhere`), carriageways and all.
        let half = land.way_reach() - 30.0;
        let cells = (2.0 * half / STEP).round().max(2.0);
        let step = 2.0 * half / cells;
        let n = cells as usize + 1;
        let at = |k: usize| Vec2::new(-half + (k % n) as f32 * step, -half + (k / n) as f32 * step);
        let h = (0..n * n).map(|k| land.height(at(k))).collect();
        let wet: Vec<bool> = (0..n * n).map(|k| land.is_water(at(k))).collect();
        let sea = (0..n * n).map(|k| wet[k] && land.in_sea(at(k))).collect();
        Search { half, step, n, h, wet, sea }
    }

    fn at(&self, k: usize) -> Vec2 {
        Vec2::new(-self.half + (k % self.n) as f32 * self.step, -self.half + (k / self.n) as f32 * self.step)
    }

    fn cell(&self, p: Vec2) -> usize {
        let c = |v: f32| (((v + self.half) / self.step).round().max(0.0) as usize).min(self.n - 1);
        c(p.y) * self.n + c(p.x)
    }

    fn edge(&self, k: usize) -> bool {
        let (i, j) = (k % self.n, k / self.n);
        i == 0 || j == 0 || i == self.n - 1 || j == self.n - 1
    }

    /// What the step from cell `a` to `b` costs, in metres of level road.
    fn step_cost(&self, land: &Landscape, a: usize, b: usize, grade: f32) -> f32 {
        let (pa, pb) = (self.at(a), self.at(b));
        let len = pa.distance(pb);
        let m = (len / 40.0).ceil().max(1.0) as usize;
        let mut cost = 0.0;
        let mut prev = self.h[a];
        let mut prev_wet = self.wet[a];
        for s in 1..=m {
            let p = pa.lerp(pb, s as f32 / m as f32);
            let (hz, wet) = if s == m { (self.h[b], self.wet[b]) } else { (land.height(p), land.is_water(p)) };
            let dl = len / m as f32;
            if wet || prev_wet {
                cost += dl * BRIDGE_COST;
            } else {
                let g = (hz - prev).abs() / dl / grade;
                cost += dl * (1.0 + 3.0 * g * g + if g > 1.0 { 40.0 * g } else { 0.0 });
            }
            prev = hz;
            prev_wet = wet;
        }
        // The middle is the city's.
        if pb.length() < CORE {
            cost *= 6.0;
        }
        cost
    }

    /// Cheapest costs from `src` to every cell and the tree back to it.
    /// Cells on the edge are ends: nothing runs along the edge.
    fn spread(&self, land: &Landscape, src: usize, grade: f32, blocked: &[bool]) -> (Vec<f32>, Vec<u32>) {
        #[derive(PartialEq)]
        struct Item(f32, usize);
        impl Eq for Item {}
        impl PartialOrd for Item {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Item {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
            }
        }
        let n = self.n as i32;
        let mut dist = vec![f32::INFINITY; self.n * self.n];
        let mut prev = vec![u32::MAX; self.n * self.n];
        let mut heap = std::collections::BinaryHeap::new();
        dist[src] = 0.0;
        heap.push(Item(0.0, src));
        while let Some(Item(du, u)) = heap.pop() {
            if du > dist[u] || (self.edge(u) && u != src) {
                continue;
            }
            let (i, j) = ((u % self.n) as i32, (u / self.n) as i32);
            for (di, dj) in DIRS {
                let (x, y) = (i + di, j + dj);
                if x < 0 || y < 0 || x >= n || y >= n {
                    continue;
                }
                let v = (y * n + x) as usize;
                if blocked[v] {
                    continue;
                }
                let nd = du + self.step_cost(land, u, v, grade);
                if nd < dist[v] {
                    dist[v] = nd;
                    prev[v] = u as u32;
                    heap.push(Item(nd, v));
                }
            }
        }
        (dist, prev)
    }

    fn path(&self, prev: &[u32], mut k: usize) -> Vec<usize> {
        let mut out = vec![k];
        while prev[k] != u32::MAX && out.len() <= prev.len() {
            k = prev[k] as usize;
            out.push(k);
        }
        out
    }

    /// The longest stretch of water along a line, metres.
    fn longest_water(land: &Landscape, pts: &[Vec2]) -> f32 {
        let (mut run, mut worst) = (0.0f32, 0.0f32);
        for w in pts.windows(2) {
            let len = w[0].distance(w[1]);
            let m = (len / 20.0).ceil().max(1.0) as usize;
            for s in 0..m {
                if land.is_water(w[0].lerp(w[1], (s as f32 + 0.5) / m as f32)) {
                    run += len / m as f32;
                    worst = worst.max(run);
                } else {
                    run = 0.0;
                }
            }
        }
        worst
    }

    /// The best way through `hub`: out to two sides, by land.
    fn through(&self, land: &Landscape, hub: Vec2, grade: f32, blocked: &[bool]) -> Option<Way> {
        let src = self.cell(hub);
        if blocked[src] || self.wet[src] {
            return None;
        }
        let (dist, prev) = self.spread(land, src, grade, blocked);
        // Each end with the first step its way takes from the hub.
        let mut ends: Vec<(f32, usize, usize)> = Vec::new();
        for k in 0..self.n * self.n {
            if !self.edge(k) || !dist[k].is_finite() || self.sea[k] || self.wet[k] {
                continue;
            }
            let p = self.path(&prev, k);
            if p.len() < 3 {
                continue;
            }
            ends.push((dist[k], k, p[p.len() - 2]));
        }
        ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let hub_p = self.at(src);
        let mut best: Option<(f32, usize, usize)> = None;
        for (ai, a) in ends.iter().enumerate() {
            if best.is_some_and(|b| a.0 * 2.0 >= b.0) {
                break;
            }
            for b in &ends[ai + 1..] {
                if best.is_some_and(|x| a.0 + b.0 >= x.0) {
                    break;
                }
                if a.2 == b.2 {
                    continue;
                }
                // The two halves leave the hub well apart (no kink there)
                // and end on different sides of the land.
                let (da, db) = ((self.at(a.2) - hub_p).normalize_or_zero(), (self.at(b.2) - hub_p).normalize_or_zero());
                let (ea, eb) = ((self.at(a.1) - hub_p).normalize_or_zero(), (self.at(b.1) - hub_p).normalize_or_zero());
                if da.dot(db) > -0.6 || ea.dot(eb) > -0.2 {
                    continue;
                }
                best = Some((a.0 + b.0, a.1, b.1));
            }
        }
        let (cost, a, b) = best?;
        let mut cells = self.path(&prev, a);
        let mut back = self.path(&prev, b);
        back.reverse();
        cells.extend(back.into_iter().skip(1));
        let raw: Vec<Vec2> = cells.iter().map(|&k| self.at(k)).collect();
        let points = smooth(&raw);
        if Self::longest_water(land, &points) > MAX_BRIDGE {
            return None;
        }
        Some(Way { points, cost })
    }
}

/// The grid steps as a road: corners cut into curves, ends and the
/// directions they leave in kept, legs of 150 m at most.
fn smooth(raw: &[Vec2]) -> Vec<Vec2> {
    let mut pts = raw.to_vec();
    for _ in 0..3 {
        if pts.len() < 3 {
            break;
        }
        let mut next = vec![pts[0]];
        for w in pts.windows(2) {
            next.push(w[0].lerp(w[1], 0.25));
            next.push(w[0].lerp(w[1], 0.75));
        }
        next.push(pts[pts.len() - 1]);
        pts = next;
    }
    // Drop points that bend the line by nothing to speak of.
    let mut out: Vec<Vec2> = vec![pts[0]];
    for k in 1..pts.len() - 1 {
        let last = out[out.len() - 1];
        let (a, b) = ((pts[k] - last).normalize_or_zero(), (pts[k + 1] - pts[k]).normalize_or_zero());
        if pts[k].distance(last) >= 150.0 || (a.dot(b) < 0.9995 && pts[k].distance(last) >= 25.0) {
            out.push(pts[k]);
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

impl World {
    /// [r25-site] Route and lay the highway and the railway of a city on a
    /// real site; what could not be laid is noted with the site
    /// (`SiteGround::notes`). Returns (highway laid, railway laid).
    pub fn lay_site_ways(&mut self) -> (bool, bool) {
        if self.landscape.site_ground().is_none() {
            return (false, false);
        }
        let want_highway = self.config.landscape.highway;
        let land = self.landscape.clone();
        let search = Search::new(&land);
        let none = vec![false; search.n * search.n];
        let mut notes: Vec<String> = Vec::new();
        // Hubs: a ring of points beside the middle, dry ones.
        let hubs = |r: f32| -> Vec<Vec2> { (0..12).map(|k| Vec2::from_angle(k as f32 / 12.0 * std::f32::consts::TAU) * r).filter(|p| land.water_distance(*p) > 40.0).collect() };
        let best = |ways: Vec<Way>| ways.into_iter().min_by(|a, b| a.cost.total_cmp(&b.cost));
        let highway = if want_highway { best(hubs(520.0).into_iter().chain(hubs(820.0)).filter_map(|h| search.through(&land, h, STREET_GRADE, &none)).collect()) } else { None };
        if want_highway && highway.is_none() {
            notes.push("connections: no highway could be laid: the starting map has no way out by land on two sides (an island or a headland); it needs a causeway or a ferry start (not built yet)".into());
        }
        // The railway keeps to one side of the highway, clear of it.
        let mut blocked = none.clone();
        if let Some(hw) = &highway {
            for w in hw.points.windows(2) {
                let m = (w[0].distance(w[1]) / (search.step * 0.5)).ceil().max(1.0) as usize;
                for s in 0..=m {
                    let p = w[0].lerp(w[1], s as f32 / m as f32);
                    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                        let q = p + Vec2::new(dx, dy) * search.step;
                        if q.x.abs() <= search.half && q.y.abs() <= search.half {
                            blocked[search.cell(q)] = true;
                        }
                    }
                }
            }
        }
        let clear = |p: &Vec2| highway.as_ref().is_none_or(|hw| crate::geom::distance_to_polyline(*p, &hw.points) > 400.0);
        let rail = best(hubs(560.0).into_iter().chain(hubs(900.0)).chain(hubs(1250.0)).filter(clear).filter_map(|h| search.through(&land, h, RAIL_GRADE, &blocked)).collect());
        if rail.is_none() {
            notes.push("connections: no railway could be laid: no way out by land on two sides clear of the highway".into());
        }
        let had_project = self.project.take();
        let mut laid = (false, false);
        if let Some(hw) = &highway {
            let fwd = crate::geom::offset_polyline(&hw.points, HIGHWAY_HALF_GAP);
            let mut bwd = crate::geom::offset_polyline(&hw.points, -HIGHWAY_HALF_GAP);
            bwd.reverse();
            for points in [fwd, bwd] {
                self.add_gesture(Gesture::Road { points, lanes_fwd: HIGHWAY_LANES, lanes_bwd: 0, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
            }
            self.implement();
            laid.0 = true;
            let water = Search::longest_water(&land, &hw.points);
            notes.push(format!("connections: highway routed over the ground, {:.1} km, longest bridge {:.0} m", crate::geom::path_length(&hw.points) / 1000.0, water));
        }
        if let Some(r) = &rail {
            // [r41-rail] A main line: double track, one track each way.
            self.add_gesture(Gesture::Road { points: r.points.clone(), lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Rail, elevation: Vec::new(), car_only: None });
            self.implement();
            laid.1 = true;
            notes.push(format!("connections: railway routed over the ground, {:.1} km, longest bridge {:.0} m", crate::geom::path_length(&r.points) / 1000.0, Search::longest_water(&land, &r.points)));
        }
        self.project = had_project;
        self.landscape.set_site_ways(highway.map(|w| w.points).unwrap_or_default(), rail.map(|w| w.points).unwrap_or_default(), notes);
        laid
    }

    /// Is `p` on the railway to elsewhere (the trunk line)? On a generated
    /// map the straight line at `TRUNK_Y`; on a real site the routed line.
    pub fn on_trunk(&self, p: Vec2) -> bool {
        match self.landscape.site_ground() {
            None => (p.y - TRUNK_Y).abs() < 1.0,
            Some(s) => {
                if s.trunk.len() < 2 {
                    return false;
                }
                if crate::geom::distance_to_polyline(p, &s.trunk) < 3.0 {
                    return true;
                }
                // Past its ends it runs on straight to elsewhere.
                let n = s.trunk.len();
                [(s.trunk[0], s.trunk[1]), (s.trunk[n - 1], s.trunk[n - 2])].iter().any(|(end, prev)| {
                    let d = (*end - *prev).normalize_or_zero();
                    let t = (p - *end).dot(d);
                    t >= 0.0 && (p - (*end + d * t)).length() < 3.0
                })
            }
        }
    }

    /// [r25-site] `highway_link` on a real site: a street from `from` to a
    /// junction beside the nearest stretch of the routed highway, with an
    /// off-ramp and an on-ramp on the carriageway on its side.
    pub(in crate::world) fn site_highway_link(&self, from: Vec2) -> Option<Vec<Gesture>> {
        let line = &self.landscape.site_ground()?.highway;
        if line.len() < 2 {
            return None;
        }
        // The carriageway on the city's side, in the way its traffic runs
        // (the left of the centre line runs with it, the right against).
        let (_, d) = crate::geom::project_on_poly(line, from)?;
        if d < 60.0 + HIGHWAY_HALF_GAP {
            return None;
        }
        let (s_line, _) = crate::geom::project_on_poly(line, from)?;
        let (q, t) = crate::geom::point_along(line, s_line);
        let left = Vec2::new(-t.y, t.x);
        let side = if (from - q).dot(left) >= 0.0 { 1.0 } else { -1.0 };
        let mut cw = crate::geom::offset_polyline(line, HIGHWAY_HALF_GAP * side);
        if side < 0.0 {
            cw.reverse();
        }
        let (s0, _) = crate::geom::project_on_poly(&cw, from)?;
        if s0 < 260.0 || s0 > crate::geom::path_length(&cw) - 260.0 {
            return None;
        }
        // Towards the city is the left of the way the traffic runs.
        let beside = |s: f32, out: f32| {
            let (p, u) = crate::geom::point_along(&cw, s);
            p + Vec2::new(-u.y, u.x) * out
        };
        let (off, on, j) = (beside(s0 - 220.0, 0.0), beside(s0 + 220.0, 0.0), beside(s0, 50.0));
        let on_highway = |p: Vec2| {
            self.roads.alive_segments().any(|(id, s)| {
                let (a, b) = self.roads.segment_points(id);
                s.is_highway() && crate::geom::project_on_segment(p, a, b).1.distance(p) < 2.5
            })
        };
        if !on_highway(off) || !on_highway(on) {
            return None;
        }
        // Not across water: the ramps and the junction stand on land.
        if [off, on, j, beside(s0 - 70.0, 30.0), beside(s0 + 70.0, 30.0)].iter().any(|p| self.landscape.is_water(*p)) {
            return None;
        }
        let street = |points: Vec<Vec2>, fwd: u8, bwd: u8| Gesture::Road { points, lanes_fwd: fwd, lanes_bwd: bwd, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None };
        Some(vec![street(vec![from, j], 1, 1), street(vec![off, beside(s0 - 70.0, 30.0), j], 1, 0), street(vec![j, beside(s0 + 70.0, 30.0), on], 1, 0)])
    }
}
