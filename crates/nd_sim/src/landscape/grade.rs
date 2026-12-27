//! [r46-estates] What a lot's ground is leveled to, and one piece of ground
//! under plots that were laid out together.
//!
//! A lot is level, at its street's height in front of its door
//! (`Ground::pads`), so two plots back to back, or side by side up a street,
//! meet in a curb or a wall. The plots of a housing estate share a garden:
//! they are graded as one ([`Grade`]). Under each building the ground is
//! level with the building's own street, along each street it lies at that
//! street's height, and in between it runs as evenly as it can (every spot at
//! the mean of those around it, like a skin stretched between the levels). A
//! path or a drive over it is level from side to side; what that leaves
//! between it and the buildings is a bank.
//!
//! [r46-parks] The lots of a park are one ground as well. No building sets
//! its height: it runs from the height of its streets to that of the open
//! land around it and, as far as it can, to the level of the lots beside it (a
//! wall is what is left between them), and a court, a pond or a cafe on it is
//! level at the height the ground comes to there.

use super::*;
use crate::roads::RoadKind;
use std::sync::Arc;

/// Meters between the points a grade is worked out at; it runs straight from
/// one to the next.
pub const GRADE_CELL: f32 = 2.0;

/// Level ground kept around a building and along a street, m.
pub const APRON: f32 = 1.2;

/// The lines of the grid run across these: its two axes, and the diagonals
/// that part its cells in two.
const ACROSS: [Vec2; 3] = [Vec2::X, Vec2::Y, Vec2::ONE];

/// The skin is stretched until no point moves by this much in a pass (m), in
/// this many passes at most, each overshooting by this factor.
const STILL: f32 = 2e-4;
const PASSES: usize = 800;
const OVERSHOOT: f32 = 1.76;

/// How hard a park's ground is drawn to the land as it lies, next to one
/// point beside it: some thirty meters from what it is held at it lies there.
/// (Any harder, and a strip of park between houses that stand on filled ground
/// was a pit.)
const DRAWN: f32 = 0.004;
/// How hard it is drawn, along another lot, to the level of that one.
const DRAWN_TO_LOTS: f32 = 0.05;
/// A park leaves its streets no steeper than a bank along them, m per m.
const LEAN: f32 = 1.0 / EMBANKMENT_SLOPE;
/// Points this near a level part of it are level with it, m.
const AROUND: f32 = GRADE_CELL * 1.2;
/// Another lot this near a park's edge is beside it, m.
const BESIDE: f32 = 0.6;
/// A park this close to level, m, is left level, each lot at its street's
/// height.
const AS_GOOD: f32 = 0.1;

/// A building on graded ground: its lot, where its middle stands, the way it
/// faces and half its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    pub lot: LotId,
    pub at: Vec2,
    pub facing: Vec2,
    pub half: Vec2,
}

/// A way over graded ground: from where to where, and half its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelWay {
    pub ends: [Vec2; 2],
    pub half: f32,
}

/// [r46-parks] A part of graded ground that is level from end to end, at
/// whatever height the ground comes to there: a ball court, a pond (its middle
/// and how far it reaches), a car park (its outline).
#[derive(Clone, Debug, PartialEq)]
pub enum LevelSpot {
    Round(Vec2, f32),
    Shaped(Vec<Vec2>),
}

impl LevelSpot {
    /// How far `p` is from it (0 on it).
    fn off(&self, p: Vec2) -> f32 {
        match self {
            LevelSpot::Round(at, r) => (p.distance(*at) - r).max(0.0),
            LevelSpot::Shaped(o) if point_in_polygon(p, o) => 0.0,
            LevelSpot::Shaped(o) => distance_to_outline(p, o),
        }
    }

    fn bounds(&self) -> (Vec2, Vec2) {
        match self {
            LevelSpot::Round(at, r) => (*at - *r, *at + *r),
            LevelSpot::Shaped(o) => crate::geom::bounds(o),
        }
    }

    fn numbers(&self) -> Vec<f32> {
        match self {
            LevelSpot::Round(at, r) => vec![at.x, at.y, *r],
            LevelSpot::Shaped(o) => o.iter().flat_map(|p| [p.x, p.y]).collect(),
        }
    }
}

/// What lies on one graded ground: its buildings, the ways over it, its level
/// parts and, of a park, its lots.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Garden {
    pub footings: Vec<Footing>,
    pub ways: Vec<LevelWay>,
    pub spots: Vec<LevelSpot>,
    pub park: Vec<LotId>,
}

/// A plot of a grade: its outline, its building if it has one, and the level
/// it is at in front of its street.
pub struct GradedPlot<'a> {
    pub outline: &'a [Vec2],
    pub footing: Option<Footing>,
    pub level: f32,
}

/// A stretch of a street's edge: its ends and the street's height there.
pub type StreetEdge = [(Vec2, f32); 2];

/// All a ground is stretched over and between.
#[derive(Default)]
pub struct Skin<'a> {
    pub plots: Vec<GradedPlot<'a>>,
    pub ways: &'a [LevelWay],
    pub spots: &'a [LevelSpot],
    pub streets: Vec<StreetEdge>,
    /// A park's: the edges it has to open land, those along other lots at the
    /// level of these, and the land under it (with its version).
    pub open: Vec<StreetEdge>,
    pub beside: Vec<StreetEdge>,
    pub land: Option<(&'a Landscape, u64)>,
}

/// The ground of plots graded as one: heights on a square grid that lies
/// along the buildings, each cell two flat triangles.
#[derive(Clone, Debug, Default)]
pub struct Grade {
    /// What it was worked out from: the same number, the same ground.
    key: u64,
    /// The grid's first point, its first axis, and its points along either.
    origin: Vec2,
    along: Vec2,
    n: [usize; 2],
    h: Vec<f32>,
    /// Which of its lines it bends along anywhere (by `ACROSS`).
    bent: [Vec<bool>; 3],
    /// Its steepest fall on the plots, m per m.
    steepest: f32,
}

impl Skin<'_> {
    fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut put = |v: f32| v.to_bits().hash(&mut h);
        for p in &self.plots {
            p.outline.iter().chain(p.footing.iter().flat_map(|f| [&f.at, &f.facing, &f.half])).flat_map(|v| [v.x, v.y]).chain([p.level]).for_each(&mut put);
        }
        self.ways.iter().flat_map(|w| [w.ends[0].x, w.ends[0].y, w.ends[1].x, w.ends[1].y, w.half]).for_each(&mut put);
        self.spots.iter().flat_map(|s| s.numbers()).for_each(&mut put);
        self.streets.iter().chain(&self.open).chain(&self.beside).flatten().flat_map(|(p, z)| [p.x, p.y, *z]).for_each(&mut put);
        self.land.map(|(_, version)| version).hash(&mut h);
        h.finish()
    }

    /// Where a park lies at `p` when nothing level is near: at the height of
    /// `land`, or as close to it as it gets from the streets.
    fn lies(&self, land: &Landscape, p: Vec2) -> f32 {
        let z = land.height(p).max(PAD_FLOOR);
        let (lo, hi) = self.streets.iter().fold((f32::MIN, f32::MAX), |(lo, hi), [(a, za), (b, zb)]| {
            let (t, q) = project_on_segment(p, *a, *b);
            let (z, d) = (za + (zb - za) * t, q.distance(p) * LEAN);
            (lo.max(z - d), hi.min(z + d))
        });
        if lo > hi { (lo + hi) * 0.5 } else { z.clamp(lo, hi) }
    }

    /// Does the land lie as good as level under each of a park's lots, at the
    /// height of its street?
    fn level_as_it_is(&self, land: &Landscape) -> bool {
        self.plots.iter().all(|plot| {
            let o = plot.outline;
            let middle = o.iter().sum::<Vec2>() / o.len().max(1) as f32;
            let around = (0..o.len()).flat_map(|k| [o[k], o[k].lerp(o[(k + 1) % o.len()], 0.5), o[k].lerp(middle, 0.5)]);
            around.chain([middle]).all(|p| (self.lies(land, p) - plot.level).abs() < AS_GOOD)
        })
    }

    /// The edges a park (these `lots`) has to open land, at the height it has
    /// there. `None` on a hillside too steep for it: there every lot stays a
    /// terrace behind its own walls ([`walled_terrace`]).
    fn open_edges(&self, land: &Landscape, roads: &RoadNetwork, lots: &[LotId], near: &LotsNear) -> Option<Vec<StreetEdge>> {
        let mut out = Vec::new();
        for (plot, id) in self.plots.iter().zip(lots) {
            let open = |p: Vec2| (way_beside(roads, p, None, true).is_none() && near.beside(p).all(|l| l == *id)).then(|| self.lies(land, p));
            out.extend(stretches(plot.outline, 4.0, open));
        }
        let off = out.iter().flatten().map(|(p, z)| (z - land.height(*p).max(PAD_FLOOR)).abs()).fold(0.0, f32::max);
        let steep = || self.plots.iter().any(|p| land.slope_over(p.outline) >= BENCH_CROSS_SLOPE);
        (off < TERRACE_WALL_FROM || (off < TERRACE_DEEP && !steep())).then_some(out)
    }

    /// The edges a park (these `lots`) has along lots of others, each at the
    /// `level` of that lot there.
    fn edges_by_lots(&self, roads: &RoadNetwork, lots: &[LotId], near: &LotsNear, level: impl Fn(LotId, Vec2) -> Option<f32>) -> Vec<StreetEdge> {
        let mut out = Vec::new();
        for (plot, id) in self.plots.iter().zip(lots) {
            out.extend(stretches(plot.outline, 4.0, |p| {
                let by: Vec<LotId> = near.beside(p).filter(|l| l != id).collect();
                // (Not along a line between two of its own.)
                let other = *by.first().filter(|_| way_beside(roads, p, None, true).is_none() && !by.iter().any(|l| lots.contains(l)))?;
                level(other, p)
            }));
        }
        out
    }
}

/// The lots by place, to tell what is beside a park.
struct LotsNear<'a> {
    lots: Vec<(LotId, &'a Lot)>,
    grid: crate::geom::Grid,
}

impl<'a> LotsNear<'a> {
    fn new(lots: &'a SlotMap<LotId, Lot>) -> Self {
        let lots: Vec<_> = lots.iter().filter(|(_, l)| l.polygon.len() >= 3).collect();
        let grid = crate::geom::Grid::new(32.0, lots.iter().map(|(_, l)| crate::geom::bounds(&l.polygon)));
        LotsNear { lots, grid }
    }

    /// The lots right beside `p`, and the one it is on.
    fn beside(&self, p: Vec2) -> impl Iterator<Item = LotId> + '_ {
        let r = Vec2::splat(BESIDE);
        self.grid.in_box(p - r, p + r).into_iter().map(|k| self.lots[k as usize]).filter(move |(_, l)| point_in_polygon(p, &l.polygon) || distance_to_outline(p, &l.polygon) < BESIDE).map(|(id, _)| id)
    }
}

impl Grade {
    /// The first corner of its grid: one point for all its plots.
    pub fn corner(&self) -> Vec2 {
        self.origin
    }

    /// The ground of `skin`; `before`, when that was worked out from the very
    /// same.
    pub fn of(skin: &Skin, before: Option<&Arc<Grade>>) -> Arc<Grade> {
        let key = skin.key();
        if let Some(g) = before.filter(|g| g.key == key) {
            return Arc::clone(g);
        }
        Arc::new(Self::stretched(key, skin))
    }

    fn stretched(key: u64, skin: &Skin) -> Grade {
        let Skin { plots, ways, spots, streets, open, beside, land } = skin;
        let Some(first) = plots.first() else { return Grade::default() };
        // The grid lies along its buildings, or along its first lot.
        let side = || {
            let o = first.outline;
            (0..o.len()).map(|k| o[(k + 1) % o.len()] - o[k]).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or_default()
        };
        let along = first.footing.map_or_else(side, |f| f.facing.perp()).normalize_or(Vec2::X);
        let turn = |p: Vec2| Vec2::new(p.dot(along), p.dot(along.perp()));
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for p in plots.iter().flat_map(|p| p.outline).map(|p| turn(*p)) {
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        // Two points to spare all around.
        lo -= Vec2::splat(GRADE_CELL * 2.0);
        let n = ((hi - lo) / GRADE_CELL + Vec2::splat(3.0)).as_uvec2().to_array().map(|v| v as usize);
        let origin = along * lo.x + along.perp() * lo.y;
        let mut g = Grade { key, origin, along, n, h: vec![f32::NAN; n[0] * n[1]], ..Grade::default() };
        // Each point held at a height, free, or off the plots (NaN).
        let boxes: Vec<(Vec2, Vec2)> = plots.iter().map(|p| crate::geom::bounds(p.outline)).collect();
        let mean = plots.iter().map(|p| p.level).sum::<f32>() / plots.len() as f32;
        let near = GRADE_CELL * 1.5;
        let mut held = vec![false; g.h.len()];
        let mut on_plot = vec![false; g.h.len()];
        // What draws it besides the points around it: how hard, and that times
        // the height it is drawn to.
        let mut drawn = vec![Vec2::ZERO; g.h.len()];
        // The land under a park: it is stretched over the shape of that, not
        // straight from edge to edge (which dug it into every rounded hill).
        let mut shape = vec![0.0f32; g.h.len()];
        for k in 0..g.h.len() {
            let p = g.point(k % n[0], k / n[0]);
            let mut by = false;
            for (plot, (lo, hi)) in plots.iter().zip(&boxes) {
                if p.x < lo.x - near || p.y < lo.y - near || p.x > hi.x + near || p.y > hi.y + near {
                    continue;
                }
                on_plot[k] |= point_in_polygon(p, plot.outline);
                by |= on_plot[k] || distance_to_outline(p, plot.outline) < near;
            }
            if !by {
                continue;
            }
            g.h[k] = land.map_or(mean, |(land, _)| skin.lies(land, p));
            if let Some((land, _)) = land {
                shape[k] = land.height(p).max(PAD_FLOOR);
                drawn[k] = Vec2::new(1.0, g.h[k]) * DRAWN;
            }
            // The height at the nearest of some edges, if it is at one.
            fn along<'e>(p: Vec2, within: f32, edges: impl Iterator<Item = &'e StreetEdge>) -> Option<f32> {
                let by = edges.map(|[(a, za), (b, zb)]| {
                    let (t, q) = project_on_segment(p, *a, *b);
                    (q.distance(p), za + (zb - za) * t)
                });
                by.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(d, _)| *d <= within).map(|(_, z)| z)
            }
            let within = if on_plot[k] { APRON } else { near };
            if let Some(z) = along(p, within, streets.iter().chain(open)) {
                (g.h[k], held[k]) = (z, true);
            } else if let Some(z) = along(p, within, beside.iter()) {
                drawn[k] += Vec2::new(1.0, z) * DRAWN_TO_LOTS;
            }
            for (f, level) in plots.iter().filter_map(|p| Some((p.footing?, p.level))) {
                let d = p - f.at;
                if d.dot(f.facing.perp()).abs() <= f.half.x + APRON && d.dot(f.facing).abs() <= f.half.y + APRON {
                    (g.h[k], held[k]) = (level, true);
                }
            }
        }
        // The points across a way move as one, and those of a level part.
        fn head(with: &[usize], mut k: usize) -> usize {
            while with[k] != k {
                k = with[k];
            }
            k
        }
        let mut with: Vec<usize> = (0..g.h.len()).collect();
        // The free points no further than `r` from the box around some places.
        let free_near = |lo: Vec2, hi: Vec2, r: f32| {
            let at = [lo, hi, Vec2::new(lo.x, hi.y), Vec2::new(hi.x, lo.y)].map(|p| g.on_grid(p));
            let (from, to) = (at[1..].iter().fold(at[0], |a, b| a.min(*b)) - r / GRADE_CELL, at[1..].iter().fold(at[0], |a, b| a.max(*b)) + r / GRADE_CELL);
            let ends = |lo: f32, hi: f32, n: usize| (lo.floor().max(0.0) as usize).min(n)..(hi.ceil().max(0.0) as usize + 1).min(n);
            let (held, h, n) = (&held, &g.h, g.n);
            ends(from.y, to.y, n[1]).flat_map(move |j| ends(from.x, to.x, n[0]).map(move |i| j * n[0] + i)).filter(move |&k| !held[k] && !h[k].is_nan())
        };
        for s in *spots {
            let mut first = None;
            let (lo, hi) = s.bounds();
            for k in free_near(lo, hi, AROUND) {
                if s.off(g.point(k % n[0], k / n[0])) <= AROUND {
                    let (a, b) = (head(&with, *first.get_or_insert(k)), head(&with, k));
                    with[a.max(b)] = a.min(b);
                }
            }
        }
        for w in *ways {
            let (on, len) = ((w.ends[1] - w.ends[0]).normalize_or_zero(), w.ends[0].distance(w.ends[1]));
            let by_column = on.dot(along).abs() > 0.7;
            let mut lines: std::collections::BTreeMap<usize, usize> = Default::default();
            for k in free_near(w.ends[0].min(w.ends[1]), w.ends[0].max(w.ends[1]), w.half + GRADE_CELL * 2.0) {
                let d = g.point(k % n[0], k / n[0]) - w.ends[0];
                if d.dot(on.perp()).abs() > w.half + GRADE_CELL * 0.5 || d.dot(on) < -GRADE_CELL || d.dot(on) > len + GRADE_CELL {
                    continue;
                }
                let line = if by_column { k % n[0] } else { k / n[0] };
                let (a, b) = (head(&with, *lines.entry(line).or_insert(k)), head(&with, k));
                with[a.max(b)] = a.min(b);
            }
        }
        // Stretched: every free point goes to the mean of those around it (each
        // as much over or under it as the land is) and of what else it is drawn
        // to.
        let around = |k: usize| {
            let (i, j) = (k % n[0], k / n[0]);
            [(i > 0).then(|| k - 1), (i + 1 < n[0]).then_some(k + 1), (j > 0).then(|| k - n[0]), (j + 1 < n[1]).then_some(k + n[0])].into_iter().flatten()
        };
        let mut free: std::collections::BTreeMap<usize, (Vec<usize>, Vec<usize>)> = Default::default();
        for k in (0..g.h.len()).filter(|&k| !held[k] && !g.h[k].is_nan()) {
            let one = head(&with, k);
            let (points, by) = free.entry(one).or_default();
            points.push(k);
            for o in around(k).filter(|&o| !g.h[o].is_nan() && (held[o] || head(&with, o) != one)) {
                by.push(o);
                drawn[k].y += shape[k] - shape[o];
            }
        }
        let free: Vec<(Vec<usize>, Vec<usize>, Vec2)> = free
            .into_values()
            .filter(|(_, by)| !by.is_empty())
            .map(|(points, by)| {
                // (A level part starts out level.)
                let mean = points.iter().map(|&k| g.h[k]).sum::<f32>() / points.len() as f32;
                points.iter().for_each(|&k| g.h[k] = mean);
                let to = points.iter().map(|&k| drawn[k]).sum();
                (points, by, to)
            })
            .collect();
        for _ in 0..PASSES {
            let mut moved = 0.0f32;
            for (points, by, to) in &free {
                let want = (by.iter().map(|&o| g.h[o]).sum::<f32>() + to.y) / (by.len() as f32 + to.x);
                let d = (want - g.h[points[0]]) * OVERSHOOT;
                points.iter().for_each(|&k| g.h[k] += d);
                moved = moved.max(d.abs());
            }
            if moved < STILL {
                break;
            }
        }
        // Its steepest fall where people walk, and past the plots the height
        // of the nearest point on them.
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let k = j * n[0] + i;
                let [a, b, c, d] = [k, k + 1, k + n[0], k + n[0] + 1];
                if [a, b, c, d].iter().all(|&q| on_plot[q]) {
                    let fall = |x: f32, y: f32| x.hypot(y) / GRADE_CELL;
                    let h = |q: usize| g.h[q];
                    g.steepest = g.steepest.max(fall(h(b) - h(a), h(c) - h(a))).max(fall(h(d) - h(c), h(d) - h(b)));
                }
            }
        }
        loop {
            let gaps: Vec<(usize, f32)> = (0..g.h.len())
                .filter(|&k| g.h[k].is_nan())
                .filter_map(|k| {
                    let by: Vec<f32> = around(k).map(|o| g.h[o]).filter(|z| !z.is_nan()).collect();
                    (!by.is_empty()).then(|| (k, by.iter().sum::<f32>() / by.len() as f32))
                })
                .collect();
            if gaps.is_empty() {
                break;
            }
            for (k, z) in gaps {
                g.h[k] = z;
            }
        }
        g.bent = g.bends();
        g
    }

    /// The lines of the grid this ground bends along. (Hardly a bend is none:
    /// a level garden has no such line, and nothing laid on it is cut.)
    fn bends(&self) -> [Vec<bool>; 3] {
        let [nx, ny] = self.n;
        let h = |i: usize, j: usize| self.h[j * nx + i];
        let mut bent = [vec![false; nx], vec![false; ny], vec![false; nx + ny]];
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                // The rise of the cell's lower triangle beside that of the
                // upper one of the cell before it, and of its own.
                let (right, up) = (h(i + 1, j) - h(i, j), h(i, j + 1) - h(i, j));
                bent[0][i] |= i > 0 && (right - (h(i, j + 1) - h(i - 1, j + 1))).abs() > 1e-4;
                bent[1][j] |= j > 0 && (up - (h(i + 1, j) - h(i + 1, j - 1))).abs() > 1e-4;
                bent[2][i + j + 1] |= (h(i + 1, j + 1) - h(i, j + 1) - right).abs() > 1e-4;
            }
        }
        bent
    }

    /// It bends nowhere: the ground of a garden in a flat town.
    pub fn is_level(&self) -> bool {
        !self.bent.iter().flatten().any(|b| *b)
    }

    /// A number for this ground: another one, another ground.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Its steepest fall on the plots, m per m.
    pub fn steepest(&self) -> f32 {
        self.steepest
    }

    /// The steepest a path from `a` to `b` climbs, or leans to a side.
    pub fn steepest_along(&self, [a, b]: [Vec2; 2]) -> f32 {
        let n = a.distance(b).ceil().max(1.0) as usize;
        let on = (b - a) / n as f32;
        let side = on.perp().normalize_or_zero();
        let fall = |p: Vec2, q: Vec2| (self.at(q) - self.at(p)).abs() / p.distance(q).max(1e-3);
        (0..n).map(|i| a + on * i as f32).map(|p| fall(p, p + on).max(fall(p - side, p + side))).fold(0.0, f32::max)
    }

    fn point(&self, i: usize, j: usize) -> Vec2 {
        self.origin + (self.along * i as f32 + self.along.perp() * j as f32) * GRADE_CELL
    }

    /// `p` on the grid, in cells.
    fn on_grid(&self, p: Vec2) -> Vec2 {
        let d = p - self.origin;
        Vec2::new(d.dot(self.along), d.dot(self.along.perp())) / GRADE_CELL
    }

    /// The four corners of the cell `p` is in, and where in it.
    fn cell(&self, p: Vec2) -> ([usize; 4], Vec2) {
        let q = self.on_grid(p).clamp(Vec2::ZERO, Vec2::new(self.n[0] as f32 - 1.001, self.n[1] as f32 - 1.001));
        let (i, j) = (q.x as usize, q.y as usize);
        let k = j * self.n[0] + i;
        ([k, k + 1, k + self.n[0], k + self.n[0] + 1], q - Vec2::new(i as f32, j as f32))
    }

    /// The ground's height at `p`.
    pub fn at(&self, p: Vec2) -> f32 {
        if self.h.is_empty() {
            return 0.0;
        }
        let ([a, b, c, d], q) = self.cell(p);
        let h = |k: usize| self.h[k];
        // Two triangles, split from the second corner to the third.
        if q.x + q.y <= 1.0 {
            h(a) + (h(b) - h(a)) * q.x + (h(c) - h(a)) * q.y
        } else {
            h(d) + (h(c) - h(d)) * (1.0 - q.x) + (h(b) - h(d)) * (1.0 - q.y)
        }
    }

    /// The way up from the ground at `p` (x and z of the plan, y up), turning
    /// evenly from one point of the grid to the next.
    pub fn up(&self, p: Vec2) -> [f32; 3] {
        let r = GRADE_CELL * 0.75;
        let fall = |d: Vec2| (self.at(p + d * r) - self.at(p - d * r)) / (r * 2.0);
        let (x, y) = (fall(Vec2::X), fall(Vec2::Y));
        let l = (x * x + y * y + 1.0).sqrt();
        [-x / l, 1.0 / l, -y / l]
    }

    /// A line this ground bends along that crosses `piece` (a convex
    /// outline), the one nearest its middle, or `None` where there is none
    /// left. What is laid on this ground is cut there, and each part again,
    /// until it lies on it exactly. (By the line alone, whether it bends just
    /// there or not, so two pieces side by side are cut at the same points of
    /// the edge between them.)
    pub fn crease(&self, piece: &[Vec2]) -> Option<Crease> {
        let mut nearest: Option<(f32, Crease)> = None;
        for (way, across) in ACROSS.into_iter().enumerate() {
            let (lo, hi) = piece.iter().map(|p| self.on_grid(*p).dot(across)).fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            for k in (lo.ceil().max(0.0) as usize..self.bent[way].len()).take_while(|k| *k as f32 <= hi).filter(|k| self.bent[way][*k]) {
                let off = (k as f32 - (lo + hi) * 0.5).abs() / across.length();
                if nearest.as_ref().is_none_or(|n| off < n.0) {
                    nearest = Some((off, self.line(way, k))).filter(|n| n.1.parts(piece)).or(nearest);
                }
            }
        }
        Some(nearest?.1)
    }

    /// Line `k` of its grid of those that run across `ACROSS[way]`.
    fn line(&self, way: usize, k: usize) -> Crease {
        let v = self.along.perp();
        let (at, across) = match way {
            0 => (self.point(k, 0), self.along),
            1 => (self.point(0, k), v),
            _ => (self.point(k, 0), (self.along + v).normalize_or_zero()),
        };
        Crease { at, across, gap: 0.0 }
    }

    /// The lines of its grid that the way from `a` to `b` crosses, as parts
    /// of that way, in order: between two of them this ground is straight.
    pub fn crossings(&self, a: Vec2, b: Vec2) -> Vec<f32> {
        let (p, q) = (self.on_grid(a), self.on_grid(b));
        let mut out: Vec<f32> = Vec::new();
        for across in ACROSS {
            let (from, by) = (p.dot(across), (q - p).dot(across));
            // (A way along the lines crosses none of them.)
            if by.abs() > 1e-3 {
                let (lo, hi) = (from.min(from + by), from.max(from + by));
                out.extend((lo.ceil() as i32..=hi.floor() as i32).map(|k| (k as f32 - from) / by));
            }
        }
        out.retain(|s| *s > 1e-4 && *s < 1.0 - 1e-4);
        out.sort_by(f32::total_cmp);
        out
    }
}

/// A line a floor bends or steps along: a point on it, the way across it, and
/// how far off it on either side a mesh cut there stands (each side of a step
/// takes its own height).
#[derive(Clone, Copy, Debug)]
pub struct Crease {
    pub at: Vec2,
    pub across: Vec2,
    pub gap: f32,
}

impl Crease {
    /// How far `p` lies past this line, below zero on its near side. A point
    /// within a millimeter of the line is on it, for whoever asks: two pieces
    /// that share a corner cut at the same points only if they agree on that.
    pub fn off(&self, p: Vec2) -> f32 {
        let d = (p - self.at).dot(self.across);
        if d.abs() < 1e-3 { 0.0 } else { d }
    }

    /// Does `piece` have corners on both sides of it?
    pub fn parts(&self, piece: &[Vec2]) -> bool {
        piece.iter().any(|p| self.off(*p) > 0.0) && piece.iter().any(|p| self.off(*p) < 0.0)
    }
}

/// What a lot's ground is leveled to: one pad, two on either side of a step,
/// or the grade it shares with the plots beside it.
#[derive(Clone, Debug, Default)]
pub struct LotFloor {
    pub pad: f32,
    pub step: Option<PadStep>,
    pub grade: Option<Arc<Grade>>,
}

impl LotFloor {
    pub fn level(pad: f32) -> LotFloor {
        LotFloor { pad, ..Default::default() }
    }

    /// Its height at `p`.
    pub fn at(&self, p: Vec2) -> f32 {
        match (&self.grade, &self.step) {
            (Some(g), _) => g.at(p),
            (_, Some(st)) => st.pad_at(p, self.pad),
            _ => self.pad,
        }
    }

    /// A line it bends or steps along inside `piece` ([`Grade::crease`]).
    pub fn crease(&self, piece: &[Vec2]) -> Option<Crease> {
        match (&self.grade, &self.step) {
            (Some(g), _) => g.crease(piece),
            (_, Some(st)) => Some(Crease { at: st.a, across: st.back_dir, gap: 0.002 }).filter(|c| c.parts(piece)),
            _ => None,
        }
    }
}

impl Ground {
    /// What lot `lot` is leveled to.
    pub fn floor(&self, lot: LotId) -> Option<LotFloor> {
        Some(LotFloor { pad: *self.pads.get(&lot)?, step: self.steps.get(&lot).copied(), grade: self.graded.get(&lot).cloned() })
    }

    /// The grades of `gardens`, each what lies on it (`self.pads` are found),
    /// by lot.
    pub(super) fn grade_gardens(&mut self, gardens: &[Garden], prev: Option<&Ground>, land: (&Landscape, u64), roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lots: &SlotMap<LotId, Lot>) {
        self.gardens = gardens_key(gardens);
        let near = gardens.iter().any(|g| !g.park.is_empty()).then(|| LotsNear::new(lots));
        let (pads, steps) = (&self.pads, &self.steps);
        let level = |lot: LotId, p: Vec2| pads.get(&lot).map(|pad| steps.get(&lot).map_or(*pad, |st| st.pad_at(p, *pad)));
        let graded = crate::par::each(gardens, 6, |g| {
            let plot = |lot: LotId, footing: Option<Footing>| Some((lot, GradedPlot { outline: &lots.get(lot)?.polygon, footing, level: *pads.get(&lot)? }));
            let buildings = g.footings.iter().filter_map(|f| plot(f.lot, Some(*f)));
            let (ids, plots): (Vec<LotId>, Vec<GradedPlot>) = buildings.chain(g.park.iter().filter_map(|l| plot(*l, None))).unzip();
            let park = near.as_ref().filter(|_| !g.park.is_empty());
            let streets = plots.iter().flat_map(|p| street_edges_with(roads, node_z, inner, p.outline, park.is_some())).collect();
            let mut skin = Skin { plots, ways: &g.ways, spots: &g.spots, streets, ..Default::default() };
            if let Some(near) = park.filter(|_| !skin.level_as_it_is(land.0)) {
                skin.open = skin.open_edges(land.0, roads, &ids, near)?;
                skin.beside = skin.edges_by_lots(roads, &ids, near, level);
                skin.land = Some(land);
            } else if park.is_some() {
                return None;
            }
            let grade = Grade::of(&skin, prev.and_then(|g| g.graded.get(ids.first()?)));
            Some((ids, grade))
        });
        for (ids, grade) in graded.into_iter().flatten() {
            // (Nor has any of them a second pad.)
            self.steps.retain(|l, _| !ids.contains(l));
            self.graded.extend(ids.into_iter().map(|l| (l, Arc::clone(&grade))));
        }
    }
}

/// A number for what a ground is to be graded over: another one, and it has to
/// be graded again.
pub fn gardens_key(gardens: &[Garden]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for g in gardens {
        g.park.hash(&mut h);
        g.footings.iter().for_each(|f| f.lot.hash(&mut h));
        let skin = Skin { plots: g.footings.iter().map(|f| GradedPlot { outline: &[], footing: Some(*f), level: 0.0 }).collect(), ways: &g.ways, spots: &g.spots, ..Default::default() };
        skin.key().hash(&mut h);
    }
    h.finish()
}

/// The stretches of `outline`, none longer than `step`, at both ends of which
/// `at` has a height.
fn stretches(outline: &[Vec2], step: f32, at: impl Fn(Vec2) -> Option<f32>) -> Vec<StreetEdge> {
    let mut out = Vec::new();
    for k in 0..outline.len() {
        let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
        let pieces = (a.distance(b) / step).ceil().max(1.0) as usize;
        // (Not from the very corner: the street around it is another's.)
        let found: Vec<Option<(Vec2, f32)>> = (0..=pieces).map(|i| a.lerp(b, (i as f32 / pieces as f32).clamp(0.02, 0.98))).map(|p| Some((p, at(p)?))).collect();
        out.extend(found.windows(2).filter_map(|w| Some([w[0]?, w[1]?])));
    }
    out
}

/// The stretches of `outline` along streets on the ground (and footpaths, if
/// `on_foot`), with the way's height at their ends.
pub fn street_edges_with(roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], outline: &[Vec2], on_foot: bool) -> Vec<StreetEdge> {
    stretches(outline, 5.0, |p| way_beside(roads, p, None, on_foot).map(|(sid, t, _)| way_height(roads, node_z, inner, sid, t).max(PAD_FLOOR)))
}

/// The street on the ground whose corridor `p` lies along (`not` another),
/// how far along it, and the nearest point of its centerline.
pub(super) fn street_beside(roads: &RoadNetwork, p: Vec2, not: Option<crate::roads::SegmentId>) -> Option<(crate::roads::SegmentId, f32, Vec2)> {
    way_beside(roads, p, not, false)
}

/// The same for a street or, if `on_foot`, a footpath.
fn way_beside(roads: &RoadNetwork, p: Vec2, not: Option<crate::roads::SegmentId>, on_foot: bool) -> Option<(crate::roads::SegmentId, f32, Vec2)> {
    let reach = Vec2::splat(20.0);
    roads
        .segments_in_box(p - reach, p + reach)
        .filter(|&sid| {
            let sg = roads.segment(sid);
            Some(sid) != not && sg.alive && (sg.is_street() || on_foot && sg.kind == RoadKind::Path) && !sg.bridge && !sg.tunnel && !sg.viaduct && roads.node(sg.a).level >= 0.0 && roads.node(sg.b).level >= 0.0
        })
        .filter_map(|sid| {
            let (a, b) = roads.segment_points(sid);
            let (t, on) = project_on_segment(p, a, b);
            let d = on.distance(p);
            (d <= roads.segment(sid).corridor_half_width() + 1.0).then_some((d, sid, t, on))
        })
        .min_by(|u, v| u.0.total_cmp(&v.0))
        .map(|(_, sid, t, on)| (sid, t, on))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plot(x: f32, y: f32, facing: Vec2, level: f32) -> (Vec<Vec2>, Footing, f32) {
        let (w, d) = (14.0, 20.0);
        let outline = [(-w, -d), (w, -d), (w, d), (-w, d)].map(|(u, v)| Vec2::new(x + u, y + v)).to_vec();
        (outline, Footing { lot: LotId::default(), at: Vec2::new(x, y + facing.y * 3.0), facing, half: Vec2::new(11.0, 7.0) }, level)
    }

    /// Two rows of towers back to back: the street in front climbs, the one
    /// behind lies two meters higher.
    fn estate(rise: f32) -> (Vec<(Vec<Vec2>, Footing, f32)>, Vec<StreetEdge>) {
        let mut plots = Vec::new();
        let mut streets = Vec::new();
        let street = |x: f32| 10.0 + x * 0.02 * rise.min(1.0);
        for k in 0..4 {
            let x = 14.0 + k as f32 * 28.0;
            plots.push(plot(x, 20.0, Vec2::NEG_Y, street(x)));
            plots.push(plot(x, 60.0, Vec2::Y, 10.0 + rise));
            streets.push([(Vec2::new(x - 14.0, 0.0), street(x - 14.0)), (Vec2::new(x + 14.0, 0.0), street(x + 14.0))]);
            streets.push([(Vec2::new(x - 14.0, 80.0), 10.0 + rise), (Vec2::new(x + 14.0, 80.0), 10.0 + rise)]);
        }
        (plots, streets)
    }

    fn grade(plots: &[(Vec<Vec2>, Footing, f32)], streets: &[StreetEdge]) -> Arc<Grade> {
        Grade::of(&skin(plots, &[], streets), None)
    }

    fn skin<'a>(plots: &'a [(Vec<Vec2>, Footing, f32)], ways: &'a [LevelWay], streets: &[StreetEdge]) -> Skin<'a> {
        let plots = plots.iter().map(|(o, f, l)| GradedPlot { outline: o, footing: Some(*f), level: *l }).collect();
        Skin { plots, ways, streets: streets.to_vec(), ..Default::default() }
    }

    /// Between two buildings at different heights a drive climbs, but does
    /// not lean: the difference is in the banks beside it. The same for the
    /// path along the garden, and where the two cross.
    #[test]
    fn a_way_is_level_from_side_to_side() {
        let (plots, streets) = estate(3.0);
        let ways = [LevelWay { ends: [Vec2::new(56.0, 0.0), Vec2::new(56.0, 40.0)], half: 2.3 }, LevelWay { ends: [Vec2::new(8.0, 40.0), Vec2::new(104.0, 40.0)], half: 1.5 }];
        // The street in front climbs 6 in 100, so the towers beside the drive
        // stand at two heights.
        let climbs = |p: Vec2, z: f32| if p.y < 40.0 { 10.0 + p.x * 0.06 } else { z };
        let streets: Vec<StreetEdge> = streets.into_iter().map(|e| e.map(|(p, z)| (p, climbs(p, z)))).collect();
        let plots: Vec<_> = plots.into_iter().map(|(o, f, l)| (o, Footing { half: Vec2::new(9.0, 7.0), ..f }, climbs(f.at, l))).collect();
        let lean = |g: &Grade| {
            let across = |w: &LevelWay, t: f32| {
                let on = (w.ends[1] - w.ends[0]).normalize();
                let p = w.ends[0] + on * t;
                (g.at(p + on.perp() * w.half * 0.8) - g.at(p - on.perp() * w.half * 0.8)).abs()
            };
            (4..20).map(|t| across(&ways[0], t as f32 * 2.0)).chain((2..46).map(|t| across(&ways[1], t as f32 * 2.0))).fold(0.0f32, f32::max)
        };
        let (bare, level) = (grade(&plots, &streets), Grade::of(&skin(&plots, &ways, &streets), None));
        assert!(lean(&bare) > 0.3, "on the bare skin it leans by {}", lean(&bare));
        assert!(lean(&level) < 0.02, "it leans by {}", lean(&level));
        assert!(level.steepest_along(ways[0].ends) < 0.2 && level.steepest_along(ways[1].ends) < 0.2);
        for (_, f, l) in &plots {
            assert!((level.at(f.at) - l).abs() < 0.01, "the buildings stand where they stood");
        }
    }

    #[test]
    fn a_garden_runs_evenly_between_its_buildings_and_streets() {
        let (plots, streets) = estate(2.0);
        let g = grade(&plots, &streets);
        for (_, f, level) in &plots {
            for (u, v) in [(0.0, 0.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let p = f.at + Vec2::new(u * f.half.x, v * f.half.y);
                assert!((g.at(p) - level).abs() < 0.06, "at a building's wall {p}: {} for {level}", g.at(p));
            }
        }
        for [(a, za), (b, zb)] in &streets {
            for t in [0.0, 0.3, 0.7, 1.0] {
                let (p, z) = (a.lerp(*b, t), za + (zb - za) * t);
                assert!((g.at(p) - z).abs() < 0.06, "along the street at {p}: {} for {z}", g.at(p));
            }
        }
        // Never above the highest or below the lowest of them, and no ledge:
        // two meters over a garden some twenty meters across.
        let mut steep = 0.0f32;
        for j in 0..=160 {
            for i in 0..=224 {
                let p = Vec2::new(i as f32 * 0.5, j as f32 * 0.5);
                assert!((9.99..=12.25).contains(&g.at(p)), "{p}: {}", g.at(p));
                if p.x < 111.0 && p.y < 79.0 {
                    steep = steep.max((g.at(p + Vec2::X) - g.at(p)).abs()).max((g.at(p + Vec2::Y) - g.at(p)).abs());
                }
            }
        }
        assert!(steep > 0.05 && steep < 0.2, "steepest {steep}");
        assert!((g.steepest() - steep).abs() < 0.08, "{} said, {steep} found", g.steepest());
    }

    /// Cut along the creases it names, a plot falls into pieces the ground is
    /// flat on, about as many as its grid has triangles there; level ground
    /// names none, so nothing on it is cut.
    #[test]
    fn it_bends_only_along_its_creases() {
        let (plots, streets) = estate(2.0);
        let g = grade(&plots, &streets);
        let whole = vec![Vec2::new(28.0, 5.0), Vec2::new(56.0, 2.0), Vec2::new(60.0, 41.0), Vec2::new(30.0, 44.0)];
        let (mut todo, mut flat) = (vec![whole.clone()], Vec::new());
        while let Some(piece) = todo.pop() {
            match g.crease(&piece) {
                Some(c) => todo.extend([c.across, -c.across].map(|d| crate::zoning::clip_halfplane(&piece, c.at, d))),
                None => flat.push(piece),
            }
        }
        let area = |p: &[Vec2]| crate::geom::polygon_area(p).abs();
        let cells = area(&whole) / (GRADE_CELL * GRADE_CELL);
        assert!(flat.len() as f32 > cells * 1.5 && (flat.len() as f32) < cells * 2.8, "{} pieces of {cells:.0} cells", flat.len());
        assert!((flat.iter().map(|p| area(p)).sum::<f32>() - area(&whole)).abs() < 0.5);
        for p in &flat {
            let mid = p.iter().sum::<Vec2>() / p.len() as f32;
            let by_corners = p.iter().map(|q| g.at(*q)).sum::<f32>() / p.len() as f32;
            assert!((g.at(mid) - by_corners).abs() < 1e-3, "{p:?}: {} in the middle, {by_corners} by its corners", g.at(mid));
        }
        // Along a way over it as well.
        let (a, b) = (whole[0], whole[2]);
        let cuts: Vec<f32> = [0.0].into_iter().chain(g.crossings(a, b)).chain([1.0]).collect();
        assert!(cuts.len() > 20 && cuts.is_sorted(), "{cuts:?}");
        let z = |s: f32| g.at(a.lerp(b, s));
        assert!(cuts.windows(2).all(|w| (z((w[0] + w[1]) * 0.5) - (z(w[0]) + z(w[1])) * 0.5).abs() < 1e-3));
        let (plots, _) = estate(0.0);
        assert!(!g.is_level() && grade(&plots, &[]).is_level() && grade(&plots, &[]).crease(&whole).is_none(), "level ground is one piece");
    }

    #[test]
    fn the_same_plots_keep_their_grade() {
        let (plots, streets) = estate(1.0);
        let a = grade(&plots, &streets);
        assert!(Arc::ptr_eq(&a, &Grade::of(&skin(&plots, &[], &streets), Some(&a))));
        let c = Grade::of(&skin(&plots[1..], &[], &streets), Some(&a));
        assert!(!Arc::ptr_eq(&a, &c) && a.key() != c.key());
    }

    /// [r46-parks] A park on a hillside, two lots deep behind a street: it
    /// leaves the street at its height, ends at the land's on every open side,
    /// lies on the land in between, and its pond, over the line between the
    /// lots, and its court are level.
    #[test]
    fn a_park_lies_as_the_land_does() {
        let land = Landscape::generate(&LandscapeParams { relief: 1.0, ..Default::default() });
        // The first hillside of a grid of them that climbs 1 in 12 to 1 in 5.
        let climb = |at: Vec2| (land.height(at + Vec2::new(0.0, 110.0)) - land.height(at)) / 110.0;
        let dry = |at: Vec2| (0..12).all(|k| land.height(at + Vec2::new(40.0 * (k % 3) as f32 - 40.0, 40.0 * (k / 3) as f32)) > PAD_FLOOR + 1.0);
        let at = (0..900).map(|k| Vec2::new((k % 30) as f32 * 60.0 - 900.0, (k / 30) as f32 * 60.0 - 900.0)).find(|at| (0.083..0.2).contains(&climb(*at)) && dry(*at)).expect("a hillside");
        let lot = |y: f32| [(-45.0, y), (45.0, y), (45.0, y + 50.0), (-45.0, y + 50.0)].map(|(x, y)| at + Vec2::new(x, y)).to_vec();
        let lots = [lot(0.0), lot(50.0)];
        let height = |x: f32| land.height(at + Vec2::new(x, 0.0)).max(PAD_FLOOR);
        let street = [(at + Vec2::new(-45.0, 0.0), height(-45.0)), (at + Vec2::new(45.0, 0.0), height(45.0))];
        let (pond, court) = ((at + Vec2::new(-20.0, 50.0), 7.0), (at + Vec2::new(24.0, 72.0), 8.0));
        let spots = [LevelSpot::Round(pond.0, pond.1), LevelSpot::Round(court.0, court.1)];
        let mut skin = Skin { plots: lots.iter().map(|o| GradedPlot { outline: o, footing: None, level: height(0.0) }).collect(), spots: &spots, streets: vec![street], land: Some((&land, 1)), ..Default::default() };
        let rim = [lots[0][1], lots[1][2], lots[1][3], lots[0][0]];
        skin.open = rim.windows(2).flat_map(|w| (0..20).map(|k| [w[0].lerp(w[1], k as f32 / 20.0), w[0].lerp(w[1], (k + 1) as f32 / 20.0)])).map(|e| e.map(|p| (p, skin.lies(&land, p)))).collect();
        let g = Grade::of(&skin, None);
        for t in 1..20 {
            let (p, z) = (street[0].0.lerp(street[1].0, t as f32 / 20.0), street[0].1 + (street[1].1 - street[0].1) * t as f32 / 20.0);
            assert!((g.at(p) - z).abs() < 0.15, "at the street {p}: {} for {z}", g.at(p));
        }
        for (p, z) in skin.open.iter().map(|e| e[0]) {
            assert!((g.at(p) - z).abs() < 0.35, "at the open edge {p}: {} for {z}", g.at(p));
            assert!((z - land.height(p)).abs() < 0.6, "the edge {p} stands {:.2} off the land", z - land.height(p));
        }
        for (c, r) in [pond, court] {
            let around: Vec<f32> = (0..16).map(|k| g.at(c + Vec2::from_angle(k as f32 * 0.3927) * r)).chain([g.at(c)]).collect();
            let (lo, hi) = around.iter().fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(*z), hi.max(*z)));
            assert!(hi - lo < 0.01, "a level part leans by {}", hi - lo);
            assert!((lo - land.height(c)).abs() < 1.0, "it lies {} off the land", lo - land.height(c));
        }
        let lawn = at + Vec2::new(24.0, 30.0);
        assert!((g.at(lawn) - land.height(lawn)).abs() < 0.9 && !g.is_level(), "the lawn {} off the land", g.at(lawn) - land.height(lawn));
        // A level part takes its own rise out of the slope around it: beside it
        // the lawn is about twice as steep as the hill, no more.
        let hill = (0..46 * 26).map(|k| at + Vec2::new((k % 46) as f32 * 2.0 - 45.0, (k / 46) as f32 * 4.0)).map(|p| Vec2::new(land.height(p + Vec2::X) - land.height(p - Vec2::X), land.height(p + Vec2::Y) - land.height(p - Vec2::Y)).length() * 0.5).fold(0.0f32, f32::max);
        assert!(g.steepest() < hill * 2.5, "steepest {} on a hill that climbs {hill} at most", g.steepest());
    }

    /// [r46-parks] A strip of park between houses that stand eight meters over
    /// the land, as its street does, is no pit; beside one lot high over the
    /// rest it climbs toward it, and leaves the rest to the wall.
    #[test]
    fn a_park_meets_the_lots_beside_it() {
        let land = Landscape::generate(&LandscapeParams { relief: 0.0, ..Default::default() });
        let z = land.height(Vec2::ZERO).max(PAD_FLOOR);
        let lot = [Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 70.0), Vec2::new(0.0, 70.0)];
        let plots = |level: f32| vec![GradedPlot { outline: &lot, footing: None, level }];
        let edge = |a: Vec2, b: Vec2, z: f32| [(a, z), (b, z)];
        let sides = |l: f32, r: f32| vec![edge(lot[0], lot[3], l), edge(lot[1], lot[2], r)];
        let filled = Skin { plots: plots(z + 8.0), streets: vec![edge(lot[0], lot[1], z + 8.0)], beside: sides(z + 8.0, z + 8.0), land: Some((&land, 1)), ..Default::default() };
        let g = Grade::of(&filled, None);
        let low = (1..14).flat_map(|i| (1..34).map(move |j| Vec2::new(i as f32 * 2.0, j as f32 * 2.0))).map(|p| g.at(p) - z).fold(f32::MAX, f32::min);
        assert!(low > 5.5, "it sinks to {low} m over the land");
        let one = Skin { plots: plots(z), streets: vec![edge(lot[0], lot[1], z)], beside: sides(z + 8.0, z), open: vec![edge(lot[2], lot[3], z)], land: Some((&land, 1)), ..Default::default() };
        let g = Grade::of(&one, None);
        let (high, far) = (g.at(Vec2::new(0.5, 35.0)) - z, g.at(Vec2::new(29.5, 35.0)) - z);
        assert!((2.0..6.5).contains(&high) && far.abs() < 2.0 && far < high * 0.5, "{high} m beside the high lot, {far} m beside the low one");
        assert!(g.steepest() < 0.5, "steepest {}", g.steepest());
    }
}
