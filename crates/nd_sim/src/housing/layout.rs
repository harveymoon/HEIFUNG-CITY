//! [r46-estates] An estate on the ground: a piece of a block laid out anew
//! as equal plots in one row or two, every building square to the street and
//! facing the same way, the back halves of the plots together the garden.
//! Plain geometry: the caller says which ground can be had and where its
//! streets are.

use crate::geom::{bounds, boxes_overlap, point_in_polygon, poly_inside, polygon_area};
use glam::Vec2;

/// Ground a developer could have: its outline (counter-clockwise) and the
/// stretches of it along streets, as they run in the outline.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    pub poly: Vec<Vec2>,
    pub streets: Vec<[Vec2; 2]>,
}

/// The room one block of a design needs on its plot, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Half the building's width along the street and its depth.
    pub half: Vec2,
    /// From the street's edge to the building's wall.
    pub setback: f32,
    /// Between two neighbors in a row: at least, at most.
    pub gap: (f32, f32),
    /// Garden behind a building, at least.
    pub rear: f32,
}

impl Fit {
    /// A plot's depth, at least.
    pub fn depth(&self) -> f32 {
        self.setback + self.half.y * 2.0 + self.rear
    }
}

/// One plot of a layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    /// Where the middle of its building stands.
    pub at: Vec2,
    pub plot: Vec<Vec2>,
    /// In the row along the street behind.
    pub far: bool,
}

/// An estate's ground, laid out.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The way every building faces: out over the street the gate is on.
    pub facing: Vec2,
    /// In the order they are numbered: along the front street, back along
    /// the one behind.
    pub blocks: Vec<Laid>,
    /// The pieces of ground it takes (indices into those given), and the
    /// outline of it all.
    pub taken: Vec<usize>,
    pub outline: Vec<Vec2>,
    /// The path through the garden, between its two ends.
    pub walk: [Vec2; 2],
    /// The gate: on the street's edge, and the end of its path in the garden.
    pub gate: [Vec2; 2],
}

/// Two rows leave at least this much garden between them, m, and at most
/// this much: on a deeper block a developer builds along one of its streets.
const GARDEN: f32 = 12.0;
const GARDEN_MOST: f32 = 84.0;
/// Half the width of the garden's walk and of the drive in through the gate,
/// and of the gate's opening on the street.
pub const WALK: f32 = 1.5;
pub const DRIVE: f32 = 2.3;
pub const GATE: f32 = 3.6;
/// Clear ground along the garden's walk and in through the gate, m each side.
const WAY: f32 = 2.0;
/// A street that runs out of line with the row moves a building at most
/// this much further from it, m.
const SKEW: f32 = 11.0;
/// The ground is read on a grid of this many m.
const CELL: f32 = 1.5;
/// A gap in the ground this thin (between two lots whose outlines do not
/// quite meet) is no gap, m.
const CLEAR: f32 = 1.0;

/// The ground in the street's own axes: `s` along it, `t` into the block.
struct Axes {
    o: Vec2,
    u: Vec2,
    v: Vec2,
}

impl Axes {
    fn local(&self, p: Vec2) -> Vec2 {
        Vec2::new((p - self.o).dot(self.u), (p - self.o).dot(self.v))
    }

    fn world(&self, s: f32, t: f32) -> Vec2 {
        self.o + self.u * s + self.v * t
    }
}

/// Which piece each cell of a grid lies on, and how much of any box is
/// ground (an integral image).
struct Ground {
    lo: Vec2,
    w: usize,
    h: usize,
    owner: Vec<u16>,
    sum: Vec<u32>,
}

impl Ground {
    const NONE: u16 = u16::MAX;

    fn read(pieces: &[Vec<Vec2>]) -> Self {
        let all: Vec<Vec2> = pieces.iter().flatten().copied().collect();
        let (lo, hi) = bounds(&all);
        let w = ((hi.x - lo.x) / CELL).ceil().max(1.0) as usize;
        let h = ((hi.y - lo.y) / CELL).ceil().max(1.0) as usize;
        let boxes: Vec<(Vec2, Vec2)> = pieces.iter().map(|p| bounds(p)).collect();
        let mut owner = vec![Self::NONE; w * h];
        for (k, p) in pieces.iter().enumerate() {
            let (a, b) = boxes[k];
            let x0 = ((a.x - lo.x) / CELL).floor().max(0.0) as usize;
            let y0 = ((a.y - lo.y) / CELL).floor().max(0.0) as usize;
            let x1 = (((b.x - lo.x) / CELL).ceil() as usize).min(w);
            let y1 = (((b.y - lo.y) / CELL).ceil() as usize).min(h);
            for y in y0..y1 {
                for x in x0..x1 {
                    let q = lo + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * CELL;
                    if owner[y * w + x] == Self::NONE && point_in_polygon(q, p) {
                        owner[y * w + x] = k as u16;
                    }
                }
            }
        }
        let mut sum = vec![0u32; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += (owner[y * w + x] != Self::NONE) as u32;
                sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
            }
        }
        Self { lo, w, h, owner, sum }
    }

    /// The cells whose middles lie in the box, or `None` if it runs off the
    /// grid.
    fn cells(&self, lo: Vec2, hi: Vec2) -> Option<(usize, usize, usize, usize)> {
        let a = (lo - self.lo) / CELL - Vec2::splat(0.5);
        let b = (hi - self.lo) / CELL - Vec2::splat(0.5);
        let (x0, y0) = (a.x.ceil(), a.y.ceil());
        let (x1, y1) = (b.x.floor() + 1.0, b.y.floor() + 1.0);
        (x0 >= 0.0 && y0 >= 0.0 && x1 > x0 && y1 > y0 && x1 <= self.w as f32 && y1 <= self.h as f32).then(|| (x0 as usize, y0 as usize, x1 as usize, y1 as usize))
    }

    /// Is the whole box ground that can be had?
    fn full(&self, lo: Vec2, hi: Vec2) -> bool {
        let Some((x0, y0, x1, y1)) = self.cells(lo, hi) else { return false };
        let w = self.w + 1;
        let n = self.sum[y1 * w + x1] + self.sum[y0 * w + x0] - self.sum[y0 * w + x1] - self.sum[y1 * w + x0];
        n as usize == (x1 - x0) * (y1 - y0)
    }

    /// Cells of each piece in the box, added to `n`.
    fn count(&self, lo: Vec2, hi: Vec2, n: &mut [u32]) {
        let a = ((lo - self.lo) / CELL).max(Vec2::ZERO);
        let b = ((hi - self.lo) / CELL).min(Vec2::new(self.w as f32, self.h as f32));
        for y in a.y.floor() as usize..(b.y.ceil().max(0.0) as usize).min(self.h) {
            for x in a.x.floor() as usize..(b.x.ceil().max(0.0) as usize).min(self.w) {
                let k = self.owner[y * self.w + x];
                if k != Self::NONE {
                    n[k as usize] += 1;
                }
            }
        }
    }
}

/// A street's edge in the street's own axes, from the lower `s` to the higher.
#[derive(Clone, Copy)]
struct Edge {
    a: Vec2,
    b: Vec2,
}

/// How far in (`t`) the edges lie over `s0..s1`: least and most; `None`
/// where no edge runs past the middle of it.
fn edge_span(edges: &[Edge], s0: f32, s1: f32) -> Option<(f32, f32)> {
    let mid = (s0 + s1) * 0.5;
    if !edges.iter().any(|e| e.a.x <= mid && e.b.x >= mid) {
        return None;
    }
    let mut out: Option<(f32, f32)> = None;
    for e in edges {
        let (a, b) = (s0.max(e.a.x), s1.min(e.b.x));
        if b < a {
            continue;
        }
        let at = |s: f32| e.a.y + (e.b.y - e.a.y) * ((s - e.a.x) / (e.b.x - e.a.x).max(1e-3));
        for t in [at(a), at(b)] {
            out = Some(out.map_or((t, t), |(l, h)| (l.min(t), h.max(t))));
        }
    }
    out
}

/// The columns and rows a try puts buildings on, before any ground is cut.
struct Try {
    score: f32,
    /// (column, far row), in numbering order.
    cells: Vec<(i32, bool)>,
    first: f32,
    pitch: f32,
    /// How far in the far street's edge lies.
    far: f32,
    /// The line between the rows' plots, which is the garden's walk.
    split: f32,
}

impl Try {
    fn col(&self, k: i32) -> f32 {
        self.first + k as f32 * self.pitch
    }

    fn two_rows(&self) -> bool {
        self.cells.iter().any(|c| c.1)
    }

    /// Lines the garden's walk could take, the best first: down the middle,
    /// or a little to one side past a plot nobody would sell.
    fn walks(&self, fit: &Fit) -> impl Iterator<Item = f32> {
        let back = fit.setback + fit.half.y * 2.0;
        let (mid, room) = if self.two_rows() { (self.far * 0.5, self.far * 0.5 - back - WAY) } else { (back + fit.rear * 0.55, 0.0) };
        [0.0, -2.5, 2.5, -5.0, 5.0f32].into_iter().filter(move |d| d.abs() <= room.max(0.0)).map(move |d| mid + d)
    }

    /// Where along the street the gate is: between the two front buildings
    /// nearest the middle.
    fn gate(&self) -> Option<f32> {
        let (k0, k1) = (self.cells.iter().map(|c| c.0).min()?, self.cells.iter().map(|c| c.0).max()?);
        let fronts: Vec<i32> = self.cells.iter().filter(|c| !c.1).map(|c| c.0).collect();
        let off = |k: i32| (k as f32 + 0.5 - (k0 + k1) as f32 * 0.5).abs();
        let g = fronts.windows(2).filter(|w| w[1] == w[0] + 1).map(|w| w[0]).min_by(|a, b| off(*a).total_cmp(&off(*b)))?;
        Some((self.col(g) + self.col(g + 1)) * 0.5)
    }
}

/// The ways `pieces` (one block's ground, touching) could hold an estate of
/// at least `least` and at most `most` buildings that need `fit`, the best
/// first, a few of them.
pub fn lay_out(pieces: &[Piece], fit: &Fit, least: usize, most: usize) -> Vec<Layout> {
    // The street fronts of the block, the longest first, one of each
    // direction: each is tried as the front.
    let mut fronts: Vec<(f32, [Vec2; 2])> = Vec::new();
    for e in pieces.iter().flat_map(|p| p.streets.iter()) {
        let len = e[0].distance(e[1]);
        let dir = (e[1] - e[0]) / len.max(1e-3);
        match fronts.iter_mut().find(|(_, f)| {
            let d = (f[1] - f[0]).normalize_or_zero();
            d.dot(dir) > 0.985 && (e[0] - f[0]).perp_dot(d).abs() < 6.0
        }) {
            Some(f) => {
                f.0 += len;
                if len > f.1[0].distance(f.1[1]) {
                    f.1 = *e;
                }
            }
            None => fronts.push((len, *e)),
        }
    }
    fronts.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1[0].x.total_cmp(&b.1[0].x)).then(a.1[0].y.total_cmp(&b.1[0].y)));
    let mut tries: Vec<(Axes, Try)> = Vec::new();
    for (_, e) in fronts.iter().take(4) {
        let u = (e[1] - e[0]).normalize_or_zero();
        let axes = Axes { o: e[0], u, v: Vec2::new(-u.y, u.x) };
        for t in tries_along(pieces, &axes, fit, least, most) {
            tries.push((Axes { ..axes }, t));
        }
    }
    tries.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    let mut out = Vec::new();
    for (axes, t) in tries.iter().take(8) {
        if let Some(l) = deal(pieces, axes, fit, t) {
            out.push(l);
            if out.len() == 3 {
                break;
            }
        }
    }
    out
}

/// The best few settings of columns along one street front.
fn tries_along(pieces: &[Piece], axes: &Axes, fit: &Fit, least: usize, most: usize) -> Vec<Try> {
    let local: Vec<Vec<Vec2>> = pieces.iter().map(|p| p.poly.iter().map(|q| axes.local(*q)).collect()).collect();
    let ground = Ground::read(&local);
    let (mut near, mut far): (Vec<Edge>, Vec<Edge>) = (Vec::new(), Vec::new());
    for e in pieces.iter().flat_map(|p| p.streets.iter()) {
        let (a, b) = (axes.local(e[0]), axes.local(e[1]));
        let d = (b - a).normalize_or_zero();
        // In a counter-clockwise outline the ground lies to the left.
        if d.x > 0.95 && a.y.abs() < SKEW {
            near.push(Edge { a, b });
        } else if d.x < -0.95 && a.y > fit.depth() {
            far.push(Edge { a: b, b: a });
        }
    }
    let (lo, hi) = (ground.lo, ground.lo + Vec2::new(ground.w as f32, ground.h as f32) * CELL);
    let w = fit.half.x * 2.0;
    let like = w + (fit.gap.0 + fit.gap.1) * 0.5;
    let mut best: Vec<Try> = Vec::new();
    let mut pitch = w + fit.gap.0;
    while pitch <= w + fit.gap.1 + 0.01 {
        let mut off = 0.0;
        while off < pitch {
            let first = lo.x + off;
            let n = ((hi.x - first) / pitch).floor() as i32 + 1;
            let col = |k: i32| first + k as f32 * pitch;
            let (mut a, mut b) = (vec![false; n as usize], vec![false; n as usize]);
            // The far street's line: the nearest to us it comes over the columns.
            let ends: Vec<Option<(f32, f32)>> = (0..n).map(|k| edge_span(&far, col(k) - fit.half.x, col(k) + fit.half.x)).collect();
            let line = ends.iter().flatten().map(|e| e.0).fold(f32::MAX, f32::min);
            for k in 0..n {
                let s = col(k);
                let (s0, s1) = (s - fit.half.x - CLEAR, s + fit.half.x + CLEAR);
                if let Some((t0, t1)) = edge_span(&near, s - fit.half.x, s + fit.half.x) {
                    a[k as usize] = t0 > -SKEW && t1 < 1.5 && ground.full(Vec2::new(s0, t1.max(0.0) + CLEAR), Vec2::new(s1, fit.depth()));
                }
                if let Some((t0, t1)) = ends[k as usize] {
                    let two = (GARDEN..=GARDEN_MOST).contains(&(line - 2.0 * (fit.setback + fit.half.y * 2.0)));
                    b[k as usize] = two && t1 - line < SKEW && t0 >= line - 0.01 && ground.full(Vec2::new(s0, line - fit.depth()), Vec2::new(s1, t0 - CLEAR));
                }
            }
            if let Some(cells) = choose(&a, &b, least, most) {
                let c0 = cells.iter().map(|c| c.0).min().unwrap_or(0);
                let c1 = cells.iter().map(|c| c.0).max().unwrap_or(0);
                let rows = 1 + cells.iter().any(|c| c.1) as i32 * cells.iter().any(|c| !c.1) as i32;
                let holes = (c1 - c0 + 1) * rows - cells.len() as i32;
                // More buildings first, then no gaps in the rows, then the
                // spacing the design likes, then the row in the middle of
                // the ground it has.
                let lean = ((col(c0) - lo.x) - (hi.x - col(c1))).abs();
                let score = cells.len() as f32 * 10.0 - holes as f32 * 4.0 - (pitch - like).abs() * 0.35 - lean * 0.02;
                let t = Try { score, cells, first, pitch, far: line, split: 0.0 };
                // The garden's walk and the way in through the gate run over
                // its own ground, past nobody's house.
                let walk = t.gate().and_then(|s| {
                    let curb = edge_span(&near, s - 1.0, s + 1.0).map_or(0.0, |e| e.1.max(0.0)) + CLEAR;
                    t.walks(fit).find(|v| ground.full(Vec2::new(col(c0) - fit.half.x, v - WAY), Vec2::new(col(c1) + fit.half.x, v + WAY)) && ground.full(Vec2::new(s - WAY, curb), Vec2::new(s + WAY, *v)))
                });
                if let Some(split) = walk {
                    best.push(Try { split, ..t });
                }
            }
            off += CELL;
        }
        pitch += CELL;
    }
    best.sort_by(|a, b| b.score.total_cmp(&a.score));
    best.truncate(4);
    best
}

/// The buildings to put up of the columns that would hold one in the near
/// row (`a`) and the far one (`b`): the largest set that hangs together (side
/// by side, or back to back), cut to `most` by whole columns off its ends,
/// numbered along the front and back along the other street. The front row
/// has two at least (the gate stands between them).
fn choose(a: &[bool], b: &[bool], least: usize, most: usize) -> Option<Vec<(i32, bool)>> {
    let n = a.len();
    let mut best: Vec<(usize, usize)> = Vec::new();
    // A run of columns each with a building in one row or the other, two in
    // a row next to each other.
    let mut k = 0;
    while k < n {
        if !(a[k] || b[k]) {
            k += 1;
            continue;
        }
        let from = k;
        while k + 1 < n && ((a[k] && a[k + 1]) || (b[k] && b[k + 1])) {
            k += 1;
        }
        best.push((from, k));
        k += 1;
    }
    let count = |r: &(usize, usize)| (r.0..=r.1).map(|k| a[k] as usize + b[k] as usize).sum::<usize>();
    let mut out: Option<Vec<(i32, bool)>> = None;
    for mut r in best {
        while count(&r) > most && r.0 < r.1 {
            let (x, y) = (a[r.0] as usize + b[r.0] as usize, a[r.1] as usize + b[r.1] as usize);
            if x < y { r.0 += 1 } else { r.1 -= 1 }
        }
        let fronts: Vec<usize> = (r.0..=r.1).filter(|k| a[*k]).collect();
        if count(&r) < least || count(&r) > most || !fronts.windows(2).any(|w| w[1] == w[0] + 1) {
            continue;
        }
        if out.as_ref().is_some_and(|o| o.len() >= count(&r)) {
            continue;
        }
        let mut v: Vec<(i32, bool)> = fronts.iter().map(|k| (*k as i32, false)).collect();
        v.extend((r.0..=r.1).rev().filter(|k| b[*k]).map(|k| (k as i32, true)));
        out = Some(v);
    }
    out
}

/// Cut the ground of a try into its plots.
fn deal(pieces: &[Piece], axes: &Axes, fit: &Fit, t: &Try) -> Option<Layout> {
    let local: Vec<Vec<Vec2>> = pieces.iter().map(|p| p.poly.iter().map(|q| axes.local(*q)).collect()).collect();
    let ground = Ground::read(&local);
    let col = |k: i32| t.col(k);
    let two = t.two_rows();
    let mid_t = |far: bool| if far { t.far - fit.setback - fit.half.y } else { fit.setback + fit.half.y };
    let split = t.split;
    // What the buildings need, whole; and any piece mostly inside the plots.
    let mut must = vec![0u32; pieces.len()];
    let mut inside = vec![0u32; pieces.len()];
    let mut whole = vec![0u32; pieces.len()];
    ground.count(ground.lo, ground.lo + Vec2::new(ground.w as f32, ground.h as f32) * CELL, &mut whole);
    for (k, far) in &t.cells {
        let s = col(*k);
        let (t0, t1) = if *far { (t.far - fit.depth(), t.far + SKEW) } else { (-SKEW, fit.depth()) };
        ground.count(Vec2::new(s - fit.half.x - CLEAR, t0), Vec2::new(s + fit.half.x + CLEAR, t1), &mut must);
        let (t0, t1) = if !two { (-SKEW, fit.depth() + fit.rear) } else if *far { (split, t.far + SKEW) } else { (-SKEW, split) };
        ground.count(Vec2::new(s - t.pitch * 0.5, t0), Vec2::new(s + t.pitch * 0.5, t1), &mut inside);
    }
    let taken: Vec<usize> = (0..pieces.len()).filter(|k| must[*k] > 1 || (whole[*k] > 0 && inside[*k] * 2 > whole[*k])).collect();
    // The plane dealt out: a column each, the outer ones everything beyond,
    // the rows parted along the walk.
    let far_off = 4000.0;
    let cells: Vec<Vec<Vec2>> = t
        .cells
        .iter()
        .map(|(k, far)| {
            let row: Vec<i32> = { let mut r: Vec<i32> = t.cells.iter().filter(|c| c.1 == *far).map(|c| c.0).collect(); r.sort(); r };
            let i = row.iter().position(|x| x == k).unwrap_or(0);
            let s0 = if i == 0 { -far_off } else { (col(row[i - 1]) + col(*k)) * 0.5 };
            let s1 = if i + 1 == row.len() { far_off } else { (col(row[i + 1]) + col(*k)) * 0.5 };
            let (t0, t1) = if !two { (-far_off, far_off) } else if *far { (split, far_off) } else { (-far_off, split) };
            vec![axes.world(s0, t0), axes.world(s1, t0), axes.world(s1, t1), axes.world(s0, t1)]
        })
        .collect();
    let polys: Vec<Vec<Vec2>> = taken.iter().map(|k| pieces[*k].poly.clone()).collect();
    let (outline, shares) = crate::zoning::deal_ground(&polys, &cells)?;
    let facing = -axes.v;
    let mut blocks = Vec::new();
    for ((k, far), plot) in t.cells.iter().zip(shares) {
        let at = axes.world(col(*k), mid_t(*far));
        if !holds(&plot, at, facing, fit.half + Vec2::splat(0.6)) || polygon_area(&plot).abs() > 2.6 * t.pitch * (fit.depth() + GARDEN) {
            return None;
        }
        blocks.push(Laid { at, plot, far: *far });
    }
    let ks: Vec<i32> = t.cells.iter().map(|c| c.0).collect();
    let (k0, k1) = (ks.iter().copied().min()?, ks.iter().copied().max()?);
    let walk = [axes.world(col(k0) - fit.half.x, split), axes.world(col(k1) + fit.half.x, split)];
    let s = t.gate()?;
    let near: Vec<Edge> = pieces.iter().flat_map(|p| p.streets.iter()).map(|e| Edge { a: axes.local(e[0]), b: axes.local(e[1]) }).filter(|e| e.b.x > e.a.x && e.a.y.abs() < SKEW).collect();
    let street = edge_span(&near, s - 1.0, s + 1.0).map_or(0.0, |(_, t1)| t1);
    Some(Layout { facing, blocks, taken, outline, walk, gate: [axes.world(s, street), axes.world(s, split)] })
}

/// Does `plot` hold a building of `half` at `at`, facing `facing`?
pub fn holds(plot: &[Vec2], at: Vec2, facing: Vec2, half: Vec2) -> bool {
    poly_inside(plot, &corners(at, facing, half))
}

/// The corners of a building of `half` its width and depth at `at`, facing
/// `facing`, counter-clockwise from the front left as one looks out of it.
pub fn corners(at: Vec2, facing: Vec2, half: Vec2) -> [Vec2; 4] {
    let u = Vec2::new(-facing.y, facing.x);
    [at + facing * half.y - u * half.x, at + facing * half.y + u * half.x, at - facing * half.y + u * half.x, at - facing * half.y - u * half.x]
}

/// How far apart two sets of outlines lie, m (0 where they touch).
pub fn apart(a: &[Vec2], b: &[Vec2]) -> f32 {
    let mut d = f32::MAX;
    if boxes_overlap(bounds(a), bounds(b), 0.0) && (a.iter().any(|p| point_in_polygon(*p, b)) || b.iter().any(|p| point_in_polygon(*p, a))) {
        return 0.0;
    }
    for i in 0..a.len() {
        for j in 0..b.len() {
            d = d.min(crate::geom::segment_distance_between(a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()]));
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block `w` by `d` between four streets, cut into plots `pw` wide in
    /// two rows; `skip` are the plots that cannot be had.
    fn block(w: f32, d: f32, pw: f32, skip: &[usize], turn: f32) -> Vec<Piece> {
        let r = Vec2::from_angle(turn);
        let n = (w / pw).round() as usize;
        let mut out = Vec::new();
        for i in 0..n {
            for far in [false, true] {
                let (x0, x1) = (w * i as f32 / n as f32, w * (i + 1) as f32 / n as f32);
                let (y0, y1) = if far { (d * 0.5, d) } else { (0.0, d * 0.5) };
                let q = [Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)];
                let mut streets = vec![if far { [q[2], q[3]] } else { [q[0], q[1]] }];
                if i == 0 {
                    streets.push([q[3], q[0]]);
                }
                if i + 1 == n {
                    streets.push([q[1], q[2]]);
                }
                if !skip.contains(&(i * 2 + far as usize)) {
                    let place = |p: Vec2| r.rotate(p) + Vec2::new(300.0, -120.0);
                    out.push(Piece { poly: q.map(place).to_vec(), streets: streets.into_iter().map(|e| e.map(place)).collect() });
                }
            }
        }
        out
    }

    fn tower() -> Fit {
        Fit { half: Vec2::new(11.5, 8.5), setback: 8.5, gap: (6.0, 16.0), rear: 6.0 }
    }

    #[test]
    fn a_whole_block_becomes_two_rows_around_a_garden() {
        // Tsim Sha Tsui's blocks: 120 by 70 m, turned.
        for turn in [0.0, 0.45, 2.0, -1.2] {
            let p = block(120.0, 70.0, 14.0, &[], turn);
            let l = lay_out(&p, &tower(), 4, 12).into_iter().next().expect("a layout");
            assert_eq!(l.blocks.len(), 8, "{turn}");
            assert_eq!(l.blocks.iter().filter(|b| b.far).count(), 4);
            // Every bit of the block is some plot's, and nobody's twice.
            assert_eq!(l.taken.len(), p.len());
            let area: f32 = l.blocks.iter().map(|b| polygon_area(&b.plot).abs()).sum();
            assert!((area - 8400.0).abs() < 60.0, "{area}");
            for b in &l.blocks {
                assert!(holds(&b.plot, b.at, l.facing, tower().half), "{b:?}");
                assert!(polygon_area(&b.plot) > 0.0);
            }
            // The two rows leave the garden between them.
            let depth = |b: &Laid| -(b.at - l.gate[0]).dot(l.facing);
            let (near, far) = (depth(&l.blocks[0]), depth(l.blocks.last().unwrap()));
            assert!(far - near - 17.0 >= GARDEN, "{near} {far}");
        }
    }

    #[test]
    fn someone_who_would_not_sell_is_built_around() {
        // Two plots in the middle of the far row are not to be had.
        let p = block(120.0, 70.0, 15.0, &[7, 9], 0.3);
        let l = lay_out(&p, &tower(), 4, 12).into_iter().next().expect("a layout");
        assert!(l.blocks.len() >= 5 && l.blocks.len() < 8, "{}", l.blocks.len());
        for b in &l.blocks {
            assert!(holds(&b.plot, b.at, l.facing, tower().half));
        }
    }

    /// The rows of a real block are cut at different times, so the corners of
    /// one lie on the long edges of the other, a hair off them by rounding (a
    /// hundredth of a millimeter): all the same one piece of ground. (Nine
    /// whole blocks of ten of a grown city were refused for it.)
    #[test]
    fn plots_that_miss_each_other_by_a_hair_are_one_piece_of_ground() {
        for i in 0..12u64 {
            let turn = i as f32 * 0.307;
            let mut p: Vec<Piece> = block(120.0, 70.0, 14.0, &[], turn).into_iter().step_by(2).collect();
            p.extend(block(120.0, 70.0, 11.0, &[], turn).into_iter().skip(1).step_by(2));
            let hair = |k: u64| (crate::hash::hash01(i, k, 0x4A12) - 0.5) * 6e-5;
            for (k, q) in p.iter_mut().enumerate() {
                for (j, v) in q.poly.iter_mut().enumerate() {
                    *v += Vec2::new(hair((k * 16 + j) as u64), hair((k * 16 + j + 8) as u64));
                }
            }
            let l = lay_out(&p, &tower(), 4, 12).into_iter().next().unwrap_or_else(|| panic!("no layout at {turn}"));
            assert_eq!(l.blocks.len(), 8, "{turn}");
            assert!((polygon_area(&l.outline).abs() - 8400.0).abs() < 5.0, "{}", polygon_area(&l.outline));
        }
    }

    /// Two streets far apart: a row along one of them, not two with a field
    /// in between.
    #[test]
    fn a_deep_block_is_built_along_one_street() {
        for depth in [70.0, 95.0, 130.0, 170.0] {
            let l = lay_out(&block(150.0, depth, 15.0, &[], 0.0), &tower(), 4, 12).into_iter().next().expect("a layout");
            let gap = l.blocks.iter().map(|a| l.blocks.iter().map(|b| (a.at - b.at).dot(l.facing).abs()).fold(0.0, f32::max)).fold(0.0, f32::max) - tower().half.y * 2.0;
            assert!(gap <= GARDEN_MOST, "{gap} m between the rows of a block {depth} m deep");
            assert_eq!(l.blocks.iter().any(|b| b.far), depth < 150.0, "{depth}");
        }
    }

    /// The square blocks a new town begins with, 124 m on a side, hold an
    /// estate of any design.
    #[test]
    fn a_new_towns_block_holds_every_design() {
        use crate::housing::BlockPlan;
        for plan in BlockPlan::ALL.into_iter().filter(|p| !p.is_house()) {
            for turn in [0.0, 0.8] {
                let l = lay_out(&block(123.6, 123.6, 15.45, &[], turn), &plan.fit(), 4, 12);
                let n = l.first().map_or(0, |l| l.blocks.len());
                assert!(n >= 4, "{plan:?}: {n}");
            }
        }
    }

    /// The garden's walk and the way in from the gate run over the estate's
    /// own ground.
    #[test]
    fn nobody_elses_house_stands_on_the_walk() {
        for skip in [vec![6], vec![7], vec![6, 7], vec![8, 11], vec![2, 13]] {
            let p = block(120.0, 70.0, 12.0, &skip, 0.0);
            let others = block(120.0, 70.0, 12.0, &(0..20).filter(|k| !skip.contains(k)).collect::<Vec<_>>(), 0.0);
            for l in lay_out(&p, &tower(), 4, 12) {
                for [a, b] in [l.walk, l.gate] {
                    for i in 1..60 {
                        let q = a.lerp(b, i as f32 / 60.0);
                        assert!(others.iter().all(|o| !point_in_polygon(q, &o.poly)), "without {skip:?}: {q}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_long_block_is_taken_in_part_and_a_small_one_not_at_all() {
        let l = lay_out(&block(300.0, 74.0, 15.0, &[], 0.0), &tower(), 4, 12).into_iter().next().expect("a layout");
        assert_eq!(l.blocks.len(), 12);
        assert!(l.taken.len() < 40, "the rest of the block is left alone: {}", l.taken.len());
        assert!(lay_out(&block(60.0, 34.0, 15.0, &[], 0.0), &tower(), 4, 12).is_empty());
    }

    #[test]
    fn one_side_of_a_street_makes_one_row() {
        // The far half is somebody else's.
        let p: Vec<Piece> = block(150.0, 80.0, 15.0, &(0..10).map(|i| i * 2 + 1).collect::<Vec<_>>(), 0.0);
        let l = lay_out(&p, &tower(), 4, 12).into_iter().next().expect("a layout");
        assert!(l.blocks.iter().all(|b| !b.far));
        assert!((4..=5).contains(&l.blocks.len()), "{}", l.blocks.len());
    }

    #[test]
    fn distance_between_outlines() {
        let sq = |x: f32| vec![Vec2::new(x, 0.0), Vec2::new(x + 10.0, 0.0), Vec2::new(x + 10.0, 10.0), Vec2::new(x, 10.0)];
        assert_eq!(apart(&sq(0.0), &sq(5.0)), 0.0);
        assert!((apart(&sq(0.0), &sq(40.0)) - 30.0).abs() < 1e-3);
    }
}
