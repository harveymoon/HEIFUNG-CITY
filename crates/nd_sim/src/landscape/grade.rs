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

use super::*;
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

/// What stands on one graded ground: its buildings, and the ways over it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Garden {
    pub footings: Vec<Footing>,
    pub ways: Vec<LevelWay>,
}

/// A plot of a grade: its outline, its building and the level that stands at.
pub struct GradedPlot<'a> {
    pub outline: &'a [Vec2],
    pub footing: Footing,
    pub level: f32,
}

/// A stretch of a street's edge: its ends and the street's height there.
pub type StreetEdge = [(Vec2, f32); 2];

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

fn key_of(plots: &[GradedPlot], ways: &[LevelWay], streets: &[StreetEdge]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut put = |v: f32| v.to_bits().hash(&mut h);
    for p in plots {
        p.outline.iter().chain([&p.footing.at, &p.footing.facing, &p.footing.half]).for_each(|v| {
            put(v.x);
            put(v.y);
        });
        put(p.level);
    }
    for w in ways {
        w.ends.iter().flat_map(|p| [p.x, p.y]).chain([w.half]).for_each(&mut put);
    }
    for (p, z) in streets.iter().flatten() {
        put(p.x);
        put(p.y);
        put(*z);
    }
    h.finish()
}

impl Grade {
    /// The first corner of its grid: one point for all its plots.
    pub fn corner(&self) -> Vec2 {
        self.origin
    }

    /// The ground of `plots` between `streets`, with `ways` over it;
    /// `before`, when it was worked out from the very same.
    pub fn of(plots: &[GradedPlot], ways: &[LevelWay], streets: &[StreetEdge], before: Option<&Arc<Grade>>) -> Arc<Grade> {
        let key = key_of(plots, ways, streets);
        if let Some(g) = before.filter(|g| g.key == key) {
            return Arc::clone(g);
        }
        Arc::new(Self::stretched(key, plots, ways, streets))
    }

    fn stretched(key: u64, plots: &[GradedPlot], ways: &[LevelWay], streets: &[StreetEdge]) -> Grade {
        let Some(first) = plots.first() else { return Grade::default() };
        let along = first.footing.facing.perp().normalize_or(Vec2::X);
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
            g.h[k] = mean;
            let beside = streets
                .iter()
                .map(|[(a, za), (b, zb)]| {
                    let (t, q) = project_on_segment(p, *a, *b);
                    (q.distance(p), za + (zb - za) * t)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, z)) = beside.filter(|(d, _)| *d <= if on_plot[k] { APRON } else { near }) {
                (g.h[k], held[k]) = (z, true);
            }
            for plot in plots {
                let f = plot.footing;
                let d = p - f.at;
                if d.dot(f.facing.perp()).abs() <= f.half.x + APRON && d.dot(f.facing).abs() <= f.half.y + APRON {
                    (g.h[k], held[k]) = (plot.level, true);
                }
            }
        }
        // The points across a way move as one.
        fn head(with: &[usize], mut k: usize) -> usize {
            while with[k] != k {
                k = with[k];
            }
            k
        }
        let mut with: Vec<usize> = (0..g.h.len()).collect();
        for w in ways {
            let (on, len) = ((w.ends[1] - w.ends[0]).normalize_or_zero(), w.ends[0].distance(w.ends[1]));
            let by_column = on.dot(along).abs() > 0.7;
            let mut lines: std::collections::BTreeMap<usize, usize> = Default::default();
            for k in (0..g.h.len()).filter(|&k| !held[k] && !g.h[k].is_nan()) {
                let d = g.point(k % n[0], k / n[0]) - w.ends[0];
                if d.dot(on.perp()).abs() > w.half + GRADE_CELL * 0.5 || d.dot(on) < -GRADE_CELL || d.dot(on) > len + GRADE_CELL {
                    continue;
                }
                let line = if by_column { k % n[0] } else { k / n[0] };
                let (a, b) = (head(&with, *lines.entry(line).or_insert(k)), head(&with, k));
                with[a.max(b)] = a.min(b);
            }
        }
        // Stretched: every free point goes to the mean of those around it.
        let around = |k: usize| {
            let (i, j) = (k % n[0], k / n[0]);
            [(i > 0).then(|| k - 1), (i + 1 < n[0]).then_some(k + 1), (j > 0).then(|| k - n[0]), (j + 1 < n[1]).then_some(k + n[0])].into_iter().flatten()
        };
        let mut free: std::collections::BTreeMap<usize, (Vec<usize>, Vec<usize>)> = Default::default();
        for k in (0..g.h.len()).filter(|&k| !held[k] && !g.h[k].is_nan()) {
            let one = head(&with, k);
            let (points, by) = free.entry(one).or_default();
            points.push(k);
            by.extend(around(k).filter(|&o| !g.h[o].is_nan() && (held[o] || head(&with, o) != one)));
        }
        let free: Vec<(Vec<usize>, Vec<usize>)> = free.into_values().filter(|(_, by)| !by.is_empty()).collect();
        for _ in 0..PASSES {
            let mut moved = 0.0f32;
            for (points, by) in &free {
                let want = by.iter().map(|&o| g.h[o]).sum::<f32>() / by.len() as f32;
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

    /// The grades of `estates`, each what stands on it (`self.pads` are
    /// found), by lot.
    pub(super) fn grade_estates(&mut self, estates: &[Garden], prev: Option<&Ground>, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lots: &SlotMap<LotId, Lot>) {
        for Garden { footings, ways } in estates {
            let plots: Vec<GradedPlot> = footings.iter().filter_map(|f| Some(GradedPlot { outline: &lots.get(f.lot)?.polygon, footing: *f, level: *self.pads.get(&f.lot)? })).collect();
            let streets: Vec<StreetEdge> = plots.iter().flat_map(|p| street_edges_with(roads, node_z, inner, p.outline)).collect();
            let before = prev.and_then(|g| g.graded.get(&footings.first()?.lot));
            let grade = Grade::of(&plots, ways, &streets, before);
            for p in &plots {
                self.graded.insert(p.footing.lot, Arc::clone(&grade));
            }
        }
    }
}

/// The stretches of `outline` along streets on the ground, with the street's
/// height at their ends.
pub fn street_edges_with(roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], outline: &[Vec2]) -> Vec<StreetEdge> {
    let mut out = Vec::new();
    for k in 0..outline.len() {
        let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
        let pieces = (a.distance(b) / 5.0).ceil().max(1.0) as usize;
        let at = |f: f32| {
            let p = a.lerp(b, f);
            street_beside(roads, p, None).map(|(sid, t, _)| (p, way_height(roads, node_z, inner, sid, t).max(PAD_FLOOR)))
        };
        // (Not from the very corner: the street around it is another's.)
        let found: Vec<Option<(Vec2, f32)>> = (0..=pieces).map(|i| (i as f32 / pieces as f32).clamp(0.02, 0.98)).map(at).collect();
        out.extend(found.windows(2).filter_map(|w| Some([w[0]?, w[1]?])));
    }
    out
}

/// The street on the ground whose corridor `p` lies along (`not` another),
/// how far along it, and the nearest point of its centerline.
pub(super) fn street_beside(roads: &RoadNetwork, p: Vec2, not: Option<crate::roads::SegmentId>) -> Option<(crate::roads::SegmentId, f32, Vec2)> {
    let reach = Vec2::splat(20.0);
    roads
        .segments_in_box(p - reach, p + reach)
        .filter(|&sid| {
            let sg = roads.segment(sid);
            Some(sid) != not && sg.alive && sg.is_street() && !sg.bridge && !sg.tunnel && !sg.viaduct && roads.node(sg.a).level >= 0.0 && roads.node(sg.b).level >= 0.0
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
        with_ways(plots, &[], streets)
    }

    fn with_ways(plots: &[(Vec<Vec2>, Footing, f32)], ways: &[LevelWay], streets: &[StreetEdge]) -> Arc<Grade> {
        let p: Vec<GradedPlot> = plots.iter().map(|(o, f, l)| GradedPlot { outline: o, footing: *f, level: *l }).collect();
        Grade::of(&p, ways, streets, None)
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
        let (bare, level) = (grade(&plots, &streets), with_ways(&plots, &ways, &streets));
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
        let p: Vec<GradedPlot> = plots.iter().map(|(o, f, l)| GradedPlot { outline: o, footing: *f, level: *l }).collect();
        let a = Grade::of(&p, &[], &streets, None);
        assert!(Arc::ptr_eq(&a, &Grade::of(&p, &[], &streets, Some(&a))));
        let c = Grade::of(&p[1..], &[], &streets, Some(&a));
        assert!(!Arc::ptr_eq(&a, &c) && a.key() != c.key());
    }
}
