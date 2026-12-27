//! [r45-homes] The strips between lots cut out of the hill.
//!
//! Lots do not always touch: between the jagged backs of two rows, or where a
//! street bends, a strip of a meter or two is nobody's. The hill is drawn there
//! ([`TerrainProbe::height`]). Between two lots dug into it that was a fin no
//! thicker than a wall and up to twelve meters tall, and between two on fill a
//! slit as deep. Whoever levels two plots side by side levels what is between
//! them along: such a strip is cut out of the mesh as the lots are. It is dug
//! down to the floor of the higher of its neighbors, or filled up to that of
//! the lower, as if that one's terrace were so much wider.

use super::TerrainProbe;
use crate::holes::polygon_minus;
use crate::mesh::triangulate;
use glam::Vec2;
use nd_sim::geom::{self, Grid};
use nd_sim::landscape::LotFloor;
use nd_sim::LotId;
use std::collections::HashMap;
use std::ops::Range;

/// As wide as such a strip may be, m.
const WIDE: f32 = 4.0;
/// How many times as long as wide it is at least, if it is not shut in on all
/// sides. (A dent in an outline is not, nor where two edges run apart from a
/// corner.)
const LONG: f32 = 3.0;
/// How far past its ends is looked for what shuts it in, m.
const SHUT: f32 = 0.1;
/// How far the ground in it may stand over the floors on both sides, or lie
/// under both, m.
const OFF: f32 = 0.3;
/// Edges that open wider than this (the cosine of the angle between them) have
/// no strip between them.
const FACING: f32 = 0.15;
/// Strips along one lot are one where no more of its outline than this is
/// between them, m.
const NEAR: f32 = 1.0;
/// Lots this close to each other touch, m.
const TOUCHING: f32 = 0.005;
/// How much larger than it is a piece is cut out and drawn: no hair of the hill
/// is left along its edges, m.
const HAIR: f32 = 0.002;

/// One piece of such a strip.
pub(crate) struct Seam {
    /// Convex, counter-clockwise.
    pub(crate) outline: Vec<Vec2>,
    pub(crate) floor: LotFloor,
    /// The lot whose floor goes on over it.
    pub(crate) lot: LotId,
}

/// All of them.
#[derive(Default)]
pub(crate) struct Seams {
    pub(crate) list: Vec<Seam>,
    grid: Grid,
}

impl Seams {
    /// The one `p` lies in, other than `but`.
    pub(crate) fn at(&self, p: Vec2, but: Option<usize>) -> Option<usize> {
        self.grid.in_box(p, p).into_iter().map(|k| k as usize).find(|&k| Some(k) != but && geom::point_in_polygon(p, &self.list[k].outline))
    }

    /// The floor of the one `p` lies in.
    pub(crate) fn floor_at(&self, p: Vec2) -> Option<f32> {
        self.at(p, None).map(|k| self.list[k].floor.at(p))
    }

    /// Those that reach into the box from `lo` to `hi`.
    pub(crate) fn near(&self, lo: Vec2, hi: Vec2) -> impl Iterator<Item = &Seam> {
        self.grid.in_box(lo, hi).into_iter().map(|k| &self.list[k as usize])
    }

    /// Where along the edge from `a` to `b` one of them has a corner.
    pub(super) fn corners_on(&self, a: Vec2, b: Vec2) -> Vec<f32> {
        let len = a.distance(b).max(1e-6);
        let dir = (b - a) / len;
        let (lo, hi) = geom::bounds(&[a, b]);
        let beside = self.grid.in_box(lo - Vec2::splat(0.01), hi + Vec2::splat(0.01));
        let corners = beside.into_iter().flat_map(|k| &self.list[k as usize].outline).filter(|p| (**p - a).perp_dot(dir).abs() < 0.01);
        corners.map(|p| (*p - a).dot(dir) / len).filter(|t| *t > 1e-4 && *t < 1.0 - 1e-4).collect()
    }

    /// Those between the lots cut out of the ground of `probe`.
    pub(super) fn between(probe: &TerrainProbe) -> Seams {
        let index = probe.lot_index();
        let lots: Vec<(LotId, &LotFloor)> = probe.cut_lots().iter().filter_map(|id| Some((*id, index.floors.get(id)?))).collect();
        let on_mesh = probe.world.lots.iter().filter(|(id, l)| !index.floors.contains_key(id) && l.polygon.len() > 2).map(|(id, _)| id);
        // (Counter-clockwise.)
        let outlines: Vec<Vec<Vec2>> = lots
            .iter()
            .map(|l| l.0)
            .chain(on_mesh)
            .map(|id| {
                let mut ring = probe.world.lots[id].polygon.clone();
                if geom::polygon_area(&ring) < 0.0 {
                    ring.reverse();
                }
                ring
            })
            .collect();
        let rings: Vec<&[Vec2]> = outlines.iter().map(|r| r.as_slice()).collect();
        let on_a_way = |p: Vec2| probe.ways_on(p, p).iter().any(|h| geom::point_in_polygon(p, h));
        let all = strips(&rings, lots.len(), on_a_way);
        // Which of them are off, and the lot whose floor they take: the
        // highest where the hill stands over all of them, else the lowest.
        let floor_at = |s: &Strip, p: Vec2, high: bool| {
            let by_height = |a: &&usize, b: &&usize| lots[**a].1.at(p).total_cmp(&lots[**b].1.at(p));
            let lot = if high { s.lots.iter().max_by(by_height) } else { s.lots.iter().min_by(by_height) };
            lot.map(|&l| (l, lots[l].1.at(p)))
        };
        let off = |s: &Strip| {
            let at = inside(&s.outline);
            let mut line = s.along.map_or(vec![at], |[a, b]| places(a, b));
            if line.iter().any(|p| on_a_way(*p)) || probe.world.landscape.is_water(at) {
                return None;
            }
            let n = s.outline.len();
            line.extend((0..n).flat_map(|k| places(s.outline[k], s.outline[(k + 1) % n])));
            let by = |high: bool| line.iter().filter_map(|&p| Some((probe.height(p) - floor_at(s, p, high)?.1) * if high { 1.0 } else { -1.0 })).fold(f32::MIN, f32::max);
            [true, false].into_iter().find(|&high| by(high) > OFF)
        };
        let which: Vec<Option<bool>> = crate::par::par_map(&all, 16, off);
        let mut strips: Vec<(Strip, bool)> = all.into_iter().zip(which).filter_map(|(s, high)| Some((s, high?))).collect();
        // Where several meet, the narrowest strip is what it looks like, and a
        // corner lies as high as the highest of them.
        let height = |s: &(Strip, bool)| floor_at(&s.0, middle(&s.0.outline), s.1).map_or(0.0, |f| f.1);
        let order = |s: &(Strip, bool), t: &(Strip, bool)| if s.0.corner { height(t).total_cmp(&height(s)) } else { s.0.wide.total_cmp(&t.0.wide) };
        strips.sort_by(|s, t| s.0.corner.cmp(&t.0.corner).then_with(|| order(s, t)).then_with(|| s.0.lots.cmp(&t.0.lots)));
        let around = Grid::new(32.0, rings.iter().map(|r| geom::bounds(r)));
        let mut taken: Vec<((Vec2, Vec2), Vec<Vec2>)> = Vec::new();
        let mut list = Vec::new();
        for (s, high) in &strips {
            let (lo, hi) = geom::bounds(&s.outline);
            let mut holes = probe.ways_on(lo, hi);
            for k in around.in_box(lo, hi) {
                let r = rings[k as usize];
                holes.extend(triangulate(r).into_iter().map(|t| t.map(|i| r[i]).to_vec()));
            }
            holes.extend(taken.iter().filter(|(b, _)| b.0.x < hi.x && b.1.x > lo.x && b.0.y < hi.y && b.1.y > lo.y).map(|t| t.1.clone()));
            for piece in polygon_minus(&s.outline, &holes).into_iter().filter_map(tidy) {
                let Some((lot, _)) = floor_at(s, middle(&piece), *high) else { continue };
                let (lot, floor) = lots[lot];
                // (On either side of a step the floor is level.)
                let parts = match &floor.step {
                    Some(st) if floor.grade.is_none() => {
                        let sides = [st.back_dir, -st.back_dir].map(|side| geom::clip_half_plane(&piece, st.a, side));
                        sides.into_iter().filter_map(tidy).map(|p| (LotFloor::level(floor.at(middle(&p))), p)).collect()
                    }
                    _ => vec![(floor.clone(), piece.clone())],
                };
                list.extend(parts.into_iter().map(|(floor, p)| Seam { outline: grown(&p, HAIR), floor, lot }));
                taken.push((geom::bounds(&piece), piece));
            }
        }
        let grid = Grid::new(16.0, list.iter().map(|s: &Seam| geom::bounds(&s.outline)));
        Seams { list, grid }
    }
}

/// A strip of ground between lots, whatever lies in it.
struct Strip {
    /// Counter-clockwise.
    outline: Vec<Vec2>,
    /// Its middle line, but for a corner's.
    along: Option<[Vec2; 2]>,
    lots: Vec<usize>,
    wide: f32,
    /// Between two others, around a lot's corner or before the mouth of a third.
    corner: bool,
}

/// An edge of a lot's outline.
struct Edge {
    lot: usize,
    a: Vec2,
    b: Vec2,
    dir: Vec2,
    out: Vec2,
    /// How far along the outline it starts.
    from: f32,
}

/// A stretch of a lot's outline that has another across a strip.
struct Span {
    /// Along the outline.
    from: f32,
    to: f32,
    own: [Vec2; 2],
    across: [Vec2; 2],
    /// The two edges.
    edges: [usize; 2],
}

impl Span {
    fn wide(&self) -> f32 {
        (self.own[0].distance(self.across[0]) + self.own[1].distance(self.across[1])) * 0.5
    }

    /// The ground between the two.
    fn outline(&self) -> Vec<Vec2> {
        vec![self.own[1], self.own[0], self.across[0], self.across[1]]
    }
}

/// The strips between the first `cut` of the outlines `rings` (counter-
/// clockwise; there is none where one of the others lies in between), seen from
/// each: those between two lie in there twice, and may overlap at their ends.
/// `shut`: is there something else there that ends one?
fn strips(rings: &[&[Vec2]], cut: usize, shut: impl Fn(Vec2) -> bool) -> Vec<Strip> {
    let (mut edges, mut of, mut around) = (Vec::new(), Vec::<Range<usize>>::new(), Vec::new());
    for (lot, r) in rings.iter().enumerate() {
        let (first, mut from) = (edges.len(), 0.0);
        for k in 0..r.len() {
            let (a, b) = (r[k], r[(k + 1) % r.len()]);
            let dir = (b - a).normalize_or_zero();
            edges.push(Edge { lot, a, b, dir, out: -dir.perp(), from });
            from += a.distance(b);
        }
        of.push(first..edges.len());
        around.push(from);
    }
    let grid = Grid::new(16.0, edges.iter().map(|e| geom::bounds(&[e.a, e.b])));
    let found: Vec<Vec<Span>> = crate::par::par_map(&of[..cut], 16, |own| own.clone().flat_map(|e| spans(&edges, &grid, e, cut)).collect());
    let mut first = vec![0];
    first.extend(found.iter().scan(0, |n, s| {
        *n += s.len();
        Some(*n)
    }));
    let spans: Vec<Span> = found.into_iter().flatten().collect();
    // One after the other along each lot.
    let turns: Vec<(usize, usize, usize)> = (0..cut).flat_map(|lot| { let r = first[lot]..first[lot + 1]; r.clone().map(move |k| (lot, k, if k + 1 < r.end { k + 1 } else { r.start })) }).filter(|t| t.1 != t.2).collect();
    let gap = |&(lot, s, t): &(usize, usize, usize)| (spans[t].from - spans[s].to).rem_euclid(around[lot]);
    // What hangs together along a lot, or is one strip seen from both sides, is
    // long enough or not as a whole.
    let mut one: Vec<usize> = (0..spans.len()).collect();
    let mut seen: HashMap<[usize; 2], usize> = HashMap::new();
    let twice = (0..spans.len()).filter_map(|k| {
        let [e, f] = spans[k].edges;
        seen.insert([e.min(f), e.max(f)], k).map(|other| (k, other))
    });
    let joined: Vec<(usize, usize)> = twice.chain(turns.iter().filter(|t| gap(t) < NEAR).map(|t| (t.1, t.2))).collect();
    for (s, t) in joined {
        let (s, t) = (root(&mut one, s), root(&mut one, t));
        one[s.max(t)] = s.min(t);
    }
    let one: Vec<usize> = (0..spans.len()).map(|k| root(&mut one, k)).collect();
    let mut size = vec![(0.0f32, 0.0f32); spans.len()];
    for (k, s) in spans.iter().enumerate() {
        // (Half of it from each side.)
        let area = (s.to - s.from) * s.wide() * 0.5;
        let of = &mut size[one[k]];
        *of = (of.0 + area, of.1 + area * s.wide());
    }
    let long = |(area, wide): (f32, f32)| area * area * area > LONG * wide * wide;
    let corners: Vec<Option<Vec<Vec2>>> = turns.iter().map(|t| corner(rings[t.0], &edges[of[t.0].clone()], around[t.0], &spans[t.1], &spans[t.2])).collect();
    // A short one is one where past each of its ends lies a lot, or whatever
    // else ends it, or more of it.
    let mut whole: HashMap<usize, Vec<Vec<Vec2>>> = HashMap::new();
    let pieces = spans.iter().enumerate().map(|(k, s)| (one[k], s.outline()));
    let bends = turns.iter().zip(&corners).filter(|(t, _)| one[t.1] == one[t.2]).filter_map(|(t, c)| Some((one[t.1], c.clone()?)));
    pieces.chain(bends).filter(|(k, _)| !long(size[*k])).for_each(|(k, p)| whole.entry(k).or_default().push(p));
    let near = Grid::new(32.0, rings.iter().map(|r| geom::bounds(r)));
    let in_a_lot = |p: Vec2| near.in_box(p, p).into_iter().any(|k| geom::point_in_polygon(p, rings[k as usize]));
    let open = |k: usize, end: usize| {
        let (s, on) = (&spans[k], [-SHUT, SHUT][end]);
        let (a, b) = (s.own[end], s.across[end]);
        let past = [0.15, 0.5, 0.85].map(|t| a.lerp(b, t) + edges[s.edges[0]].dir * on);
        a.distance(b) > SHUT && past.into_iter().any(|p| !in_a_lot(p) && !shut(p) && !whole[&one[k]].iter().any(|q| geom::point_in_polygon(p, q)))
    };
    let mut counts: Vec<bool> = vec![true; spans.len()];
    for k in 0..spans.len() {
        let of = one[k];
        counts[of] = counts[of] && (long(size[of]) || !open(k, 0) && !open(k, 1));
    }
    let mut out: Vec<Strip> = Vec::new();
    for (_, s) in spans.iter().enumerate().filter(|(k, _)| counts[one[*k]]) {
        let along = [s.own[0].lerp(s.across[0], 0.5), s.own[1].lerp(s.across[1], 0.5)];
        out.push(Strip { outline: s.outline(), along: Some(along), lots: s.edges.map(|e| edges[e].lot).to_vec(), wide: s.wide(), corner: false });
    }
    for (t, outline) in turns.iter().zip(corners).filter(|(t, _)| counts[one[t.1]] && counts[one[t.2]]) {
        let lots = [t.1, t.2].iter().flat_map(|&k| spans[k].edges).map(|e| edges[e].lot).collect();
        out.extend(outline.map(|outline| Strip { outline, along: None, lots, wide: WIDE, corner: true }));
    }
    out.retain_mut(|s| {
        s.lots.sort_unstable();
        s.lots.dedup();
        s.outline.dedup_by(|p, q| p.distance(*q) < 1e-3);
        while s.outline.len() > 1 && s.outline[0].distance(s.outline[s.outline.len() - 1]) < 1e-3 {
            s.outline.pop();
        }
        s.outline.len() > 2 && geom::polygon_area(&s.outline) > 1e-3 && !geom::self_intersects(&s.outline)
    });
    out
}

/// The first of those that `k` is one with.
fn root(one: &mut [usize], mut k: usize) -> usize {
    while one[k] != k {
        one[k] = one[one[k]];
        k = one[k];
    }
    k
}

/// The stretches of edge `own` with the edge of one of the first `cut` lots
/// across from them, no farther than a strip is wide and nothing before it.
fn spans(edges: &[Edge], grid: &Grid, own: usize, cut: usize) -> Vec<Span> {
    /// An edge across: from where to where along ours, and how far off both of
    /// its ends are, and where.
    struct Across {
        from: f32,
        to: f32,
        u: [f32; 2],
        off: [f32; 2],
        edge: usize,
    }
    impl Across {
        fn off(&self, u: f32) -> f32 {
            self.off[0] + (self.off[1] - self.off[0]) * (u - self.u[0]) / (self.u[1] - self.u[0])
        }
    }
    let e = &edges[own];
    let len = e.a.distance(e.b);
    if len < 0.01 {
        return Vec::new();
    }
    let (lo, hi) = geom::bounds(&[e.a, e.b]);
    let mut across: Vec<Across> = Vec::new();
    for k in grid.in_box(lo - Vec2::splat(WIDE), hi + Vec2::splat(WIDE)) {
        let (k, f) = (k as usize, &edges[k as usize]);
        if k == own || f.out.dot(e.out) > -0.02 {
            continue;
        }
        // (It runs the other way.)
        let u = [f.b, f.a].map(|p| (p - e.a).dot(e.dir));
        let off = [f.b, f.a].map(|p| (p - e.a).dot(e.out));
        if u[1] - u[0] < 1e-3 {
            continue;
        }
        let (mut from, mut to) = (u[0].max(0.0), u[1].min(len));
        // Not farther than a strip is wide, nor behind our back.
        for (limit, more) in [(WIDE, true), (-0.5, false)] {
            let beyond = off.map(|o| (o > limit) == more && o != limit);
            let at = u[0] + (u[1] - u[0]) * (limit - off[0]) / (off[1] - off[0]);
            match beyond {
                [true, true] => to = f32::MIN,
                [true, false] => from = from.max(at),
                [false, true] => to = to.min(at),
                _ => {}
            }
        }
        if to - from > 0.01 {
            across.push(Across { from, to, u, off, edge: k });
        }
    }
    let mut ends: Vec<f32> = across.iter().flat_map(|x| [x.from, x.to]).collect();
    ends.sort_by(f32::total_cmp);
    ends.dedup_by(|x, y| (*x - *y).abs() < 1e-3);
    // The nearest in each stretch between two ends.
    let mut out: Vec<(f32, f32, usize)> = Vec::new();
    for w in ends.windows(2) {
        let mid = (w[0] + w[1]) * 0.5;
        let there = (0..across.len()).filter(|&k| across[k].from <= mid && mid <= across[k].to);
        let Some(k) = there.min_by(|&k, &l| across[k].off(mid).total_cmp(&across[l].off(mid))) else { continue };
        let f = &edges[across[k].edge];
        if across[k].off(mid) < TOUCHING || f.out.dot(e.out) > -FACING || f.lot >= cut {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.2 == k && last.1 == w[0] => last.1 = w[1],
            _ => out.push((w[0], w[1], k)),
        }
    }
    out.into_iter()
        .map(|(from, to, k)| {
            let own_at = [from, to].map(|u| e.a + e.dir * u);
            let across_at = [from, to].map(|u| e.a + e.dir * u + e.out * across[k].off(u).max(0.0));
            Span { from: e.from + from, to: e.from + to, own: own_at, across: across_at, edges: [own, across[k].edge] }
        })
        .collect()
}

/// What lies between two strips along the outline `ring`, from the end of `s`
/// to the start of `t`, where they go on into each other: around a corner of
/// the lot, or of the one across, or past the mouth of a third.
fn corner(ring: &[Vec2], edges: &[Edge], around: f32, s: &Span, t: &Span) -> Option<Vec<Vec2>> {
    let gap = (t.from - s.to).rem_euclid(around);
    let (own, across) = (t.own[0] - s.own[1], t.across[0] - s.across[1]);
    let past_a_mouth = own.length() < WIDE + NEAR && (across - own).length() < own.length() * 0.5;
    if gap > 2.5 * WIDE || !(own.length() < NEAR || across.length() < NEAR || past_a_mouth) {
        return None;
    }
    let mut out = vec![s.across[1], t.across[0], t.own[0]];
    // (Back along the outline: what is outside of it lies to the left.)
    let mut passed: Vec<(f32, Vec2)> = edges.iter().zip(ring).map(|(e, p)| ((e.from - s.to).rem_euclid(around), *p)).filter(|(at, _)| *at > 1e-3 && *at < gap - 1e-3).collect();
    passed.sort_by(|x, y| y.0.total_cmp(&x.0));
    out.extend(passed.into_iter().map(|x| x.1));
    out.push(s.own[1]);
    Some(out)
}

/// Every meter from `a` to `b`, without that.
fn places(a: Vec2, b: Vec2) -> Vec<Vec2> {
    let n = a.distance(b).ceil().max(1.0);
    (0..n as usize).map(|i| a.lerp(b, i as f32 / n)).collect()
}

fn middle(p: &[Vec2]) -> Vec2 {
    p.iter().sum::<Vec2>() / p.len() as f32
}

/// A place well inside of `p`, whatever its shape.
fn inside(p: &[Vec2]) -> Vec2 {
    let corners = triangulate(p).into_iter().map(|t| t.map(|i| p[i]));
    corners.max_by(|s, t| geom::polygon_area(s).abs().total_cmp(&geom::polygon_area(t).abs())).map_or(p[0], |t| middle(&t))
}

/// A convex piece without corners on top of each other, if there is anything
/// to it: not where it is only a hair wide.
fn tidy(mut p: Vec<Vec2>) -> Option<Vec<Vec2>> {
    p.dedup_by(|a, b| a.distance(*b) < 2e-3);
    while p.len() > 1 && p[0].distance(p[p.len() - 1]) < 2e-3 {
        p.pop();
    }
    let n = p.len();
    let rim: f32 = (0..n).map(|k| p[k].distance(p[(k + 1) % n])).sum();
    (n > 2 && geom::polygon_area(&p) > rim * HAIR).then_some(p)
}

/// The convex, counter-clockwise `p` with its edges moved out `by` that much.
fn grown(p: &[Vec2], by: f32) -> Vec<Vec2> {
    let n = p.len();
    let out = |k: usize| -(p[(k + 1) % n] - p[k]).normalize_or_zero().perp();
    (0..n)
        .map(|k| {
            let (u, v) = (out((k + n - 1) % n), out(k));
            p[k] + (u + v) * (by / (1.0 + u.dot(v)).max(0.2))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that lies between lots no farther apart than a strip is wide is
    /// found, around their corners and past the mouths of others too, and
    /// nothing beside it.
    #[test]
    fn strips_go_on_around_corners() {
        let ring = |p: &[(f32, f32)]| p.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>();
        let block = |x0, y0, x1, y1| ring(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
        let lots = [
            // Four around a crossing, one with its corner cut off there.
            ring(&[(0.0, 0.0), (20.0, 0.0), (20.0, 19.0), (19.0, 20.0), (0.0, 20.0)]),
            block(21.5, 0.0, 40.0, 20.0),
            block(0.0, 22.5, 20.0, 40.0),
            block(21.5, 22.5, 40.0, 40.0),
            // One along the end of the strip between two of them.
            block(41.2, 0.0, 60.0, 40.0),
            // One in the arms of another.
            block(100.0, 0.0, 120.0, 20.0),
            ring(&[(122.0, -5.0), (140.0, -5.0), (140.0, 40.0), (100.0, 40.0), (100.0, 21.0), (122.0, 21.0)]),
            // One with a slot in it, and two that touch.
            ring(&[(200.0, 0.0), (220.0, 0.0), (220.0, 9.0), (208.0, 9.0), (208.0, 11.0), (220.0, 11.0), (220.0, 20.0), (200.0, 20.0)]),
            block(200.0, 20.0, 220.0, 30.0),
            // Two with another that is not cut out between them, along half of them.
            block(230.0, 0.0, 250.0, 20.0),
            block(253.0, 0.0, 270.0, 20.0),
            // Three around a pocket.
            block(295.0, -10.0, 309.0, 0.0),
            ring(&[(295.0, 0.0), (300.0, 0.0), (302.0, 3.0), (302.0, 10.0), (295.0, 10.0)]),
            ring(&[(304.0, 0.0), (309.0, 0.0), (309.0, 10.0), (302.0, 10.0), (302.0, 3.0)]),
            // A dent in one that is open to one side.
            ring(&[(320.0, 0.0), (340.0, 0.0), (340.0, 10.0), (331.5, 10.0), (331.5, 8.0), (328.5, 8.0), (328.5, 10.0), (320.0, 10.0)]),
            // (The one that is not cut out.)
            block(251.0, 10.0, 252.0, 20.0),
        ];
        let between = |p: Vec2| {
            let within = |x0: f32, y0: f32, x1: f32, y1: f32| p.x > x0 && p.x < x1 && p.y > y0 && p.y < y1;
            let cut_off = within(19.0, 19.0, 20.001, 20.001) && p.x + p.y > 39.0;
            within(20.0, 0.0, 21.5, 40.0) || within(0.0, 20.0, 40.001, 22.5) || within(40.0, 0.0, 41.2, 40.0) || cut_off || within(120.0, 0.0, 122.0, 21.0) || within(100.0, 20.0, 122.0, 21.0) || within(208.0, 9.0, 220.0, 11.0) || within(250.0, 0.0, 253.0, 10.0) || p.y > 0.0 && p.y < 1.5 * (p.x - 300.0) && p.y < 1.5 * (304.0 - p.x)
        };
        let rings: Vec<&[Vec2]> = lots.iter().map(|l| l.as_slice()).collect();
        let found = strips(&rings, rings.len() - 1, |_| false);
        let (mut seen, mut wrong) = (0, Vec::new());
        for (i, j) in (-50..3450).flat_map(|i| (-100..450).map(move |j| (i, j))) {
            let p = Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * 0.1;
            let around = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y].map(|d| between(p + d * 0.06));
            if rings.iter().any(|r| geom::point_in_polygon(p, r)) || around.iter().any(|x| *x != around[0]) {
                continue;
            }
            seen += i32::from(between(p));
            if found.iter().any(|s| geom::point_in_polygon(p, &s.outline)) != between(p) {
                wrong.push((p, between(p)));
            }
        }
        assert!(seen > 15_000, "{seen}");
        assert!(wrong.is_empty(), "{} places, such as {:?}", wrong.len(), &wrong[..wrong.len().min(8)]);
    }
}
