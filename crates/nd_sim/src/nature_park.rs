//! [r19-nature] Nature parks: a park that leaves the hillside as it is.
//!
//! An ordinary park lot is levelled to a pad like any lot, so on a hillside
//! it stood on a shelf held by retaining walls. A nature park (a park
//! sub-zone, painted with the Zone tool like a public beach) keeps the
//! ground exactly as it lies: the built ground leaves its cells alone
//! (`landscape::Ground::build_with`), it is never a walled terrace, never
//! stepped, and nothing walls it in. Its paths are trails that follow the
//! contours, zig-zagging up a steep slope to stay within a walkable grade
//! ([`MAX_GRADE`]), to a viewpoint at the best spot (the top of the lot,
//! looking down the hill); a second trail loops back through the woods on
//! a big lot; benches along the trails look out down the slope, and a
//! trailhead board stands at the street gate. The renderer draws it as
//! meadow and dense woodland lying on the ground (`nd_procgen`'s park).
//!
//! In the sim it is a park like any other: the same park building, the
//! same coverage, mood, visitors and upkeep. Deterministic: plain grid
//! search over the lot, no RNG.

use crate::geom::{bounds, point_in_polygon, polygon_area};
use crate::landscape::Landscape;
use crate::park::{distance_to_boundary, ParkLayout};
use crate::zoning::{LandUse, Lot, LotId};
use glam::Vec2;
use serde::{Deserialize, Serialize};
use slotmap::SlotMap;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// The Zone tool's sub-zone of park land that makes a nature park.
pub const NATURE_SUBZONE: &str = "nature";

/// Steepest grade a nature park's trail is laid at (1 in 8): a comfortable
/// hill path. On a slope steeper than this the trail zig-zags.
pub const MAX_GRADE: f32 = 0.125;
/// Fallbacks when a lot is too small or too steep for switchbacks at
/// [`MAX_GRADE`]: a steep path, then one with steps ([`STEP_GRADE`]).
/// A trail steeper than [`WALKABLE_GRADE`] is drawn as timber steps.
pub const STEP_GRADE: f32 = 0.3;
const GRADES: [f32; 3] = [MAX_GRADE, 0.15, STEP_GRADE];
/// What a walkable trail may not exceed anywhere (the tests' bound): the
/// planned grade with a little slack for the grid.
pub const WALKABLE_GRADE: f32 = 0.16;

/// [r19-nature] What a nature park holds beyond its trails and benches.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NatureSpots {
    /// The viewpoint: a timber deck at the best spot, and the way it looks
    /// (down the hill; on flat land a glade, looking on along the trail).
    pub viewpoint: Option<(Vec2, f32)>,
    /// The trailhead at the street gate: its board and the way it faces.
    pub trailhead: Option<(Vec2, f32)>,
    /// The steepest grade along its trails (for the inspector and tests).
    pub steepest: f32,
    /// The fall of the ground across the lot, metres.
    pub relief: f32,
}

/// Lay out every nature park lot (`LotShore::nature`) again over the plan
/// `park::plan_parks_wild` made for it: the same ways in, the cluster and
/// seams it shares with the rest of its park; trails, benches, a viewpoint
/// and a trailhead instead of lawns and features.
pub fn plan_nature_parks(lots: &mut SlotMap<LotId, Lot>, land: &Landscape) {
    let ids: Vec<LotId> = lots.iter().filter(|(_, l)| l.land_use == LandUse::Park && l.shore.nature && !l.shore.beach && l.park.is_some() && l.polygon.len() >= 3).map(|(id, _)| id).collect();
    for id in ids {
        let lot = &lots[id];
        let Some(base) = lot.park.as_ref() else { continue };
        let layout = plan_nature(lot, base, land);
        lots[id].park = Some(layout);
    }
}

/// A grid over the lot for the trail search.
struct Grid {
    lo: Vec2,
    step: f32,
    nx: i32,
    ny: i32,
    /// Height per cell (NaN: not walkable, off the lot or too near its edge).
    h: Vec<f32>,
    /// Distance to the lot's edge per cell.
    edge: Vec<f32>,
}

impl Grid {
    fn new(poly: &[Vec2], land: &Landscape, margin: f32) -> Self {
        let (lo, hi) = bounds(poly);
        let area = polygon_area(poly).abs();
        // About 4,000 cells at most; 2 m on a town lot.
        let step = (area.sqrt() / 60.0).clamp(2.0, 6.0);
        let nx = ((hi.x - lo.x) / step).ceil() as i32 + 1;
        let ny = ((hi.y - lo.y) / step).ceil() as i32 + 1;
        let mut h = vec![f32::NAN; (nx * ny) as usize];
        let mut edge = vec![0.0; (nx * ny) as usize];
        for j in 0..ny {
            for i in 0..nx {
                let p = lo + Vec2::new(i as f32, j as f32) * step;
                if point_in_polygon(p, poly) {
                    let d = distance_to_boundary(p, poly);
                    edge[(j * nx + i) as usize] = d;
                    if d >= margin {
                        h[(j * nx + i) as usize] = land.height(p);
                    }
                }
            }
        }
        Grid { lo, step, nx, ny, h, edge }
    }

    fn at(&self, k: usize) -> Vec2 {
        let (i, j) = ((k as i32) % self.nx, (k as i32) / self.nx);
        self.lo + Vec2::new(i as f32, j as f32) * self.step
    }

    fn ok(&self, k: usize) -> bool {
        !self.h[k].is_nan()
    }

    /// The walkable cell nearest `p`.
    fn nearest(&self, p: Vec2) -> Option<usize> {
        (0..self.h.len()).filter(|&k| self.ok(k)).min_by(|&a, &b| self.at(a).distance_squared(p).total_cmp(&self.at(b).distance_squared(p)).then(a.cmp(&b)))
    }
}

#[derive(PartialEq)]
struct Open(f32, usize);
impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Moves on the grid: the eight neighbours and the long, shallow ones
/// (up to four cells across for one up) a trail needs to climb a steep
/// slope at a gentle grade across it.
const MOVES: [(i32, i32); 32] = [
    (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1),
    (1, 2), (2, 1), (-1, 2), (-2, 1), (1, -2), (2, -1), (-1, -2), (-2, -1),
    (1, 3), (3, 1), (-1, 3), (-3, 1), (1, -3), (3, -1), (-1, -3), (-3, -1),
    (1, 4), (4, 1), (-1, 4), (-4, 1), (1, -4), (4, -1), (-1, -4), (-4, -1),
];

/// The grade of a straight walk from `a` to `b` on the land: the steepest
/// over its pieces of about two metres.
fn walk_grade(land: &Landscape, a: Vec2, b: Vec2) -> f32 {
    let len = a.distance(b);
    if len < 1e-3 {
        return 0.0;
    }
    let n = (len / 2.0).ceil().max(1.0) as usize;
    let mut worst = 0.0f32;
    let mut prev = land.height(a);
    for k in 1..=n {
        let q = a.lerp(b, k as f32 / n as f32);
        let h = land.height(q);
        worst = worst.max((h - prev).abs() / (len / n as f32));
        prev = h;
    }
    worst
}

/// The cheapest trail from cell `from` to cell `to` keeping within `grade`
/// (each move checked on the land), avoiding cells near `avoid`. None when
/// the lot has no such way.
fn search(g: &Grid, land: &Landscape, from: usize, to: usize, grade: f32, avoid: &[Vec2]) -> Option<Vec<usize>> {
    let n = g.h.len();
    let mut cost = vec![f32::INFINITY; n];
    let mut came = vec![usize::MAX; n];
    let mut heap = BinaryHeap::new();
    let goal = g.at(to);
    cost[from] = 0.0;
    heap.push(Open(g.at(from).distance(goal), from));
    let near_avoid = |p: Vec2| avoid.iter().any(|q| q.distance_squared(p) < 16.0);
    while let Some(Open(_, k)) = heap.pop() {
        if k == to {
            let mut out = vec![to];
            let mut c = to;
            while c != from {
                c = came[c];
                out.push(c);
            }
            out.reverse();
            return Some(out);
        }
        let (i, j) = ((k as i32) % g.nx, (k as i32) / g.nx);
        let pk = g.at(k);
        for (di, dj) in MOVES {
            let (ni, nj) = (i + di, j + dj);
            if ni < 0 || nj < 0 || ni >= g.nx || nj >= g.ny {
                continue;
            }
            let m = (nj * g.nx + ni) as usize;
            if !g.ok(m) {
                continue;
            }
            // A knight's move passes between two cells: both walkable.
            // A long move passes over cells between: all walkable.
            let span = di.abs().max(dj.abs());
            if span > 1 && !(1..span).all(|t| {
                let (ai, aj) = (i + (di * t + di.signum() * span / 2) / span, j + (dj * t + dj.signum() * span / 2) / span);
                g.ok((aj * g.nx + ai) as usize)
            }) {
                continue;
            }
            let pm = g.at(m);
            let len = pk.distance(pm);
            let gr = (g.h[m] - g.h[k]).abs() / len;
            if gr > grade || walk_grade(land, pk, pm) > grade * 1.04 {
                continue;
            }
            // Gentle and away from the edge preferred; off the other trail.
            let mut c = len * (1.0 + 1.5 * (gr / grade).powi(2));
            if g.edge[m] < 3.0 {
                c += len * 0.6;
            }
            if near_avoid(pm) {
                c += len * 3.0;
            }
            let nc = cost[k] + c;
            if nc < cost[m] {
                cost[m] = nc;
                came[m] = k;
                heap.push(Open(nc + pm.distance(goal), m));
            }
        }
    }
    None
}

/// Cut the grid's corners: from each point, straight on to the farthest
/// later point the walk can reach within `grade` and inside the lot.
fn simplify(pts: &[Vec2], poly: &[Vec2], land: &Landscape, grade: f32) -> Vec<Vec2> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let clear = |a: Vec2, b: Vec2| {
        let n = (a.distance(b) / 1.0).ceil().max(1.0) as usize;
        (0..=n).all(|k| {
            let q = a.lerp(b, k as f32 / n as f32);
            point_in_polygon(q, poly) && distance_to_boundary(q, poly) >= 0.9
        }) && walk_grade(land, a, b) <= grade * 1.04
    };
    let mut out = vec![pts[0]];
    let mut i = 0;
    while i < pts.len() - 1 {
        let mut j = pts.len() - 1;
        while j > i + 1 && !(clear(pts[i], pts[j]) && pts[i].distance(pts[j]) <= 24.0) {
            j -= 1;
        }
        out.push(pts[j]);
        i = j;
    }
    out
}

/// A trail between two points of the lot, at the gentlest grade it can
/// keep, and that grade. Ends on `b` exactly.
fn trail(g: &Grid, land: &Landscape, poly: &[Vec2], a: Vec2, b: Vec2, avoid: &[Vec2]) -> Option<(Vec<Vec2>, f32)> {
    let (s, t) = (g.nearest(a)?, g.nearest(b)?);
    for grade in GRADES {
        if let Some(cells) = search(g, land, s, t, grade, avoid) {
            let pts: Vec<Vec2> = cells.iter().map(|&k| g.at(k)).collect();
            let mut pts = simplify(&pts, poly, land, grade);
            if pts.last().is_some_and(|l| l.distance(b) > 0.05) {
                pts.push(b);
            }
            return Some((pts, grade));
        }
    }
    None
}

/// Height difference across a little cross at `p`: the downhill direction
/// (unit) and the slope, or None on the level.
fn downhill(land: &Landscape, p: Vec2) -> Option<(Vec2, f32)> {
    let d = 3.0;
    let gx = land.height(p + Vec2::X * d) - land.height(p - Vec2::X * d);
    let gy = land.height(p + Vec2::Y * d) - land.height(p - Vec2::Y * d);
    let g = Vec2::new(gx, gy) / (2.0 * d);
    (g.length() > 0.03).then(|| (-g.normalize(), g.length()))
}

/// One nature park lot's plan over its ordinary one (`base`: its ways in,
/// its share of the park).
pub fn plan_nature(lot: &Lot, base: &ParkLayout, land: &Landscape) -> ParkLayout {
    let poly = &lot.polygon;
    let mut out = ParkLayout::bare(base.tier, base.entrances.clone(), base.cluster_area);
    out.cluster_lots = base.cluster_lots;
    out.anchor = base.anchor;
    out.seams = base.seams.clone();
    out.cluster = base.cluster;
    out.preserve = base.preserve;
    out.shared_edges = base.shared_edges.clone();
    out.inner_edges = base.inner_edges.clone();
    let n = poly.len();
    let rim: Vec<Vec2> = (0..n).flat_map(|k| [poly[k], poly[k].lerp(poly[(k + 1) % n], 0.5)]).chain(std::iter::once(lot.center)).collect();
    let (lo, hi) = rim.iter().map(|p| land.height(*p)).fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h), b.max(h)));
    let relief = if land.is_flat() { 0.0 } else { (hi - lo).max(0.0) };
    let g = Grid::new(poly, land, 1.2);
    let mut entrances = base.entrances.clone();
    if entrances.is_empty() {
        entrances.push(lot.front_edge[0].lerp(lot.front_edge[1], 0.5));
        out.entrances = entrances.clone();
    }
    // Player paths joined to a gate: the trail runs out to meet them.
    let links: Vec<(Vec2, Vec2)> = base.paths.iter().filter(|p| p.len() >= 2 && !point_in_polygon(p[0], poly)).map(|p| (p[1], p[0])).collect();
    // The viewpoint: high, roomy, and a walk from the gate.
    let gate = entrances[0];
    let vp = (0..g.h.len())
        .filter(|&k| g.ok(k))
        .max_by(|&a, &b| {
            let score = |k: usize| (g.h[k] - lo) + 0.05 * g.at(k).distance(gate).min(60.0) + 0.25 * g.edge[k].min(7.0);
            score(a).total_cmp(&score(b)).then(b.cmp(&a))
        })
        .map(|k| g.at(k));
    let Some(vp) = vp else {
        // Too thin a lot for a trail: a bench by the gate.
        let inward = (lot.center - gate).normalize_or_zero();
        out.paths = vec![vec![gate, gate + inward * 2.0]];
        out.benches = vec![(gate + inward * 2.0 + inward.perp() * 1.2, (-inward).to_angle())];
        out.nature = Some(NatureSpots { relief, ..Default::default() });
        return out;
    };
    let mut steepest = 0.0f32;
    let mut paths: Vec<Vec<Vec2>> = Vec::new();
    for &e in &entrances {
        let mut path = vec![e];
        if let Some((pts, gr)) = trail(&g, land, poly, e, vp, &[]) {
            steepest = steepest.max(gr);
            path.extend(pts.into_iter().filter(|p| p.distance(e) > 0.3));
        } else {
            path.push(vp);
        }
        if let Some((_, l)) = links.iter().find(|(at, _)| at.distance(e) < 0.3) {
            path.insert(0, *l);
        }
        paths.push(path);
    }
    // A loop back through the woods on a big lot: from the gate out to the
    // spot farthest from the first trail, then on up to the viewpoint.
    let mut far_bench: Option<Vec2> = None;
    if polygon_area(poly).abs() >= 1200.0 {
        let first: Vec<Vec2> = paths[0].windows(2).flat_map(|w| {
            let k = (w[0].distance(w[1]) / 2.0).ceil().max(1.0) as usize;
            (0..=k).map(move |i| w[0].lerp(w[1], i as f32 / k as f32))
        }).collect();
        let far = (0..g.h.len())
            .filter(|&k| g.ok(k) && g.edge[k] >= 2.5)
            .map(|k| (k, first.iter().map(|q| q.distance(g.at(k))).fold(f32::MAX, f32::min)))
            .filter(|(_, d)| *d >= 14.0)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(k, _)| g.at(k));
        if let Some(far) = far {
            if let (Some((a, ga)), Some((b, gb))) = (trail(&g, land, poly, gate, far, &first), trail(&g, land, poly, far, vp, &first)) {
                steepest = steepest.max(ga).max(gb);
                let mut path = vec![gate];
                path.extend(a.into_iter().filter(|p| p.distance(gate) > 0.3));
                path.extend(b.into_iter().skip(1));
                paths.push(path);
                far_bench = Some(far);
            }
        }
    }
    // Benches along the trails, on the downhill side looking out.
    let mut benches: Vec<(Vec2, f32)> = Vec::new();
    let vp_look = downhill(land, vp).map(|(d, _)| d).unwrap_or_else(|| (vp - gate).normalize_or_zero());
    let bench_ok = |p: Vec2, benches: &[(Vec2, f32)]| point_in_polygon(p, poly) && distance_to_boundary(p, poly) > 1.0 && p.distance(vp) > 3.2 && benches.iter().all(|(q, _)| q.distance(p) > 6.0);
    for path in &paths {
        let mut carry = 10.0f32;
        for w in path.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = a.distance(b);
            if len < 1e-3 {
                continue;
            }
            let d = (b - a) / len;
            let mut s = carry;
            while s < len {
                let at = a + d * s;
                let side = match downhill(land, at) {
                    Some((down, _)) if down.dot(d.perp()) < 0.0 => -d.perp(),
                    Some(_) => d.perp(),
                    None => d.perp(),
                };
                let p = at + side * 1.6;
                if bench_ok(p, &benches) {
                    benches.push((p, side.to_angle()));
                }
                s += 22.0;
            }
            carry = s - len;
        }
    }
    // Two at the viewpoint, side by side, looking at the view.
    for s in [-1.1f32, 1.1] {
        let p = vp - vp_look * 0.9 + vp_look.perp() * s;
        if point_in_polygon(p, poly) && benches.iter().all(|(q, _)| q.distance(p) > 1.5) {
            benches.push((p, vp_look.to_angle()));
        }
    }
    if let Some(f) = far_bench {
        let look = downhill(land, f).map(|(d, _)| d).unwrap_or(Vec2::X);
        let p = f + look.perp() * 1.4;
        if point_in_polygon(p, poly) && benches.iter().all(|(q, _)| q.distance(p) > 3.0) {
            benches.push((p, look.to_angle()));
        }
    }
    // The trailhead board just inside the street gate of the park's main lot.
    let on_street = crate::geom::project_on_segment(gate, lot.front_edge[0], lot.front_edge[1]).1.distance(gate) < 2.0;
    let trailhead = (base.anchor && on_street).then(|| {
        let inward = (-lot.front_dir).normalize_or_zero();
        let p = gate + inward * 2.2 + inward.perp() * 2.4;
        let p = if point_in_polygon(p, poly) { p } else { gate + inward * 2.2 - inward.perp() * 2.4 };
        (p, lot.front_dir.to_angle())
    });
    out.paths = paths;
    out.benches = benches;
    out.nature = Some(NatureSpots { viewpoint: Some((vp, vp_look.to_angle())), trailhead, steepest, relief });
    out
}

/// The steepest grade along a park's paths on the land, by pieces of
/// about two metres, leaving out each path's way in (from the gate on the
/// lot's edge to its first point a metre inside).
pub fn trail_steepest(layout: &ParkLayout, land: &Landscape, poly: &[Vec2]) -> f32 {
    let mut worst = 0.0f32;
    for path in &layout.paths {
        let inside: Vec<Vec2> = path.iter().copied().skip_while(|p| !point_in_polygon(*p, poly) || distance_to_boundary(*p, poly) < 1.0).collect();
        for w in inside.windows(2) {
            worst = worst.max(walk_grade(land, w[0], w[1]));
        }
    }
    worst
}
