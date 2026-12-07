//! [r30-water] One smooth shoreline for a real site.
//!
//! A site's water is a signed distance on its 10 m grid (`SiteField::d`,
//! negative in the water); the game's waterline is where that distance,
//! read between the nodes, is zero (`Landscape::is_water`). Lots used to be
//! cut against outlines traced along the grid cells' edges and then thinned
//! by 3.6 m: stair steps on every slanted shore, and outlines up to 7 m off
//! the drawn waterline, so the shore side of a waterside lot was a saw
//! blade, with slivers and shards along it.
//!
//! Here the waterline is traced with sub-cell accuracy (marching squares on
//! the signed distance: the outline runs where the water's edge is, between
//! the nodes), smoothed (a few passes that keep the outline's size, every
//! point moved at most [`MAX_SHIFT`]) and simplified ([`SIMPLIFY`]). The
//! same outlines cut the lots (`Landscape::water_polygons`) and draw the
//! shore (`Landscape::site_shore_lines`), so the two agree; inlets and spits
//! over ~20 m are kept (smoothing only takes out the grid's ripple).
//!
//! The outlines are made in square blocks (600 m) so each piece of water a
//! lot cutter works with stays small: water reaching a block's side is
//! closed along it, and both blocks share the same points on that side.

use glam::Vec2;

/// The outline runs this far up the bank from the waterline, metres: what
/// the smoothing and thinning take off a curve's outside then never puts a
/// lot over the water.
pub const SETBACK: f32 = 0.5;
/// Most the smoothing moves any point of the traced waterline, metres.
pub const MAX_SHIFT: f32 = 2.5;
/// Douglas-Peucker tolerance after smoothing, metres.
pub const SIMPLIFY: f32 = 1.5;
/// Smoothing passes (each a shrink step and an inflate step).
const PASSES: usize = 4;

/// One ring of a block's water: points (water on the left: an outer ring
/// runs anticlockwise, a hole clockwise) and which lie on the block's sides.
#[derive(Clone, Debug, Default)]
pub struct Ring {
    pub pts: Vec<Vec2>,
    pub side: Vec<bool>,
}

/// The waterline over the nodes `[i0, i1] x [j0, j1]` (inclusive) of a grid
/// whose node `(i, j)` is at `origin + (i, j) * step` with value `v(i, j)`
/// (negative in the water). Water past the block's sides is cut off along
/// them. Rings come out simple and closed (first point not repeated).
pub fn trace_block(i0: usize, j0: usize, i1: usize, j1: usize, origin: Vec2, step: f32, v: &dyn Fn(usize, usize) -> f32) -> Vec<Ring> {
    // Local nodes 0..=w+1 by 0..=h+1: 0 and the last are a ring of dry
    // nodes standing on the block's own side nodes (cells of no width), so
    // water reaching a side is closed exactly along it.
    let (w, h) = (i1 - i0 + 1, j1 - j0 + 1);
    let (lw, lh) = (w + 2, h + 2);
    let real = |a: usize, n0: usize, n: usize| n0 + a.clamp(1, n) - 1;
    let val = |a: usize, b: usize| -> f32 {
        if a == 0 || b == 0 || a == lw - 1 || b == lh - 1 {
            1.0e9
        } else {
            v(real(a, i0, w), real(b, j0, h))
        }
    };
    let pos = |a: usize, b: usize| origin + Vec2::new(real(a, i0, w) as f32, real(b, j0, h) as f32) * step;
    let vals: Vec<f32> = (0..lw * lh).map(|k| val(k % lw, k / lw)).collect();
    let at = |a: usize, b: usize| vals[b * lw + a];
    // Edge keys: horizontal (a, b)-(a+1, b) is 2*(b*lw+a), vertical
    // (a, b)-(a, b+1) is 2*(b*lw+a)+1.
    let hkey = |a: usize, b: usize| 2 * (b * lw + a);
    let vkey = |a: usize, b: usize| 2 * (b * lw + a) + 1;
    let cross = |p: (usize, usize), q: (usize, usize)| -> Vec2 {
        let (vp, vq) = (at(p.0, p.1), at(q.0, q.1));
        let t = vp / (vp - vq);
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        pos(p.0, p.1).lerp(pos(q.0, q.1), t)
    };
    // Segments by the edge they start on: (start key, end key).
    let mut next: std::collections::HashMap<usize, usize> = Default::default();
    let mut starts: Vec<usize> = Vec::new();
    let mut point: std::collections::HashMap<usize, Vec2> = Default::default();
    for b in 0..lh - 1 {
        for a in 0..lw - 1 {
            let c = [(a, b), (a + 1, b), (a + 1, b + 1), (a, b + 1)];
            let wet = c.map(|(x, y)| at(x, y) < 0.0);
            if wet.iter().all(|&x| x) || !wet.iter().any(|&x| x) {
                continue;
            }
            let keys = [hkey(a, b), vkey(a + 1, b), hkey(a, b + 1), vkey(a, b)];
            let (mut s, mut e) = (Vec::new(), Vec::new());
            for k in 0..4 {
                let (p, q) = (wet[k], wet[(k + 1) % 4]);
                if p != q {
                    point.entry(keys[k]).or_insert_with(|| cross(c[k], c[(k + 1) % 4]));
                }
                if p && !q {
                    s.push(k);
                } else if !p && q {
                    e.push(k);
                }
            }
            if s.len() == 1 {
                next.insert(keys[s[0]], keys[e[0]]);
                starts.push(keys[s[0]]);
            } else {
                // A saddle: the middle of the cell decides whether the
                // water joins across it.
                let mid = c.iter().map(|&(x, y)| at(x, y)).sum::<f32>() * 0.25;
                let join = mid < 0.0;
                for &k in &s {
                    let to = if join { (k + 1) % 4 } else { (k + 3) % 4 };
                    next.insert(keys[k], keys[to]);
                    starts.push(keys[k]);
                }
            }
        }
    }
    // The block's sides, for flagging points on them.
    let lo = origin + Vec2::new(i0 as f32, j0 as f32) * step;
    let hi = origin + Vec2::new(i1 as f32, j1 as f32) * step;
    let on_side = |p: Vec2| (p.x - lo.x).abs() < 1e-3 || (p.x - hi.x).abs() < 1e-3 || (p.y - lo.y).abs() < 1e-3 || (p.y - hi.y).abs() < 1e-3;
    let mut rings = Vec::new();
    for s in starts {
        if !next.contains_key(&s) {
            continue;
        }
        let mut pts: Vec<Vec2> = Vec::new();
        let mut k = s;
        while let Some(n) = next.remove(&k) {
            let p = point[&k];
            if pts.last().is_none_or(|l| l.distance_squared(p) > 1e-6) {
                pts.push(p);
            }
            k = n;
            if k == s {
                break;
            }
        }
        while pts.len() > 1 && pts[0].distance_squared(pts[pts.len() - 1]) <= 1e-6 {
            pts.pop();
        }
        if pts.len() >= 3 && area(&pts).abs() > 1.0 {
            let side = pts.iter().map(|&p| on_side(p)).collect();
            rings.push(Ring { pts, side });
        }
    }
    rings
}

/// The signed area of a ring (anticlockwise positive).
pub fn area(r: &[Vec2]) -> f32 {
    let n = r.len();
    (0..n).map(|k| r[k].perp_dot(r[(k + 1) % n])).sum::<f32>() * 0.5
}

/// Do the points all lie on one side line of the block (the same x or
/// the same y side)?
fn same_side(pts: &[Vec2], lo: Vec2, hi: Vec2) -> bool {
    let on = |p: f32, s: f32| (p - s).abs() < 1e-3;
    pts.iter().all(|p| on(p.x, lo.x)) || pts.iter().all(|p| on(p.x, hi.x)) || pts.iter().all(|p| on(p.y, lo.y)) || pts.iter().all(|p| on(p.y, hi.y))
}

/// A ring smoothed (points on the block's sides stay put; every other
/// point moves at most [`MAX_SHIFT`]) and simplified ([`SIMPLIFY`]);
/// points along a side between two others on it are dropped. The ring as
/// traced when smoothing would make it cross itself.
pub fn smooth(ring: &Ring, lo: Vec2, hi: Vec2) -> Ring {
    let n = ring.pts.len();
    if n < 4 {
        return ring.clone();
    }
    let orig = &ring.pts;
    let mut p = orig.clone();
    for _ in 0..PASSES {
        for f in [0.5f32, -0.53] {
            let q = p.clone();
            for k in 0..n {
                if ring.side[k] {
                    continue;
                }
                let avg = (q[(k + n - 1) % n] + q[(k + 1) % n]) * 0.5;
                let moved = q[k] + (avg - q[k]) * f;
                let off = moved - orig[k];
                p[k] = orig[k] + off.clamp_length_max(MAX_SHIFT);
            }
        }
    }
    // Simplify between kept points: the side points (all of them, the
    // collinear ones go below), or two far-apart points of a ring with none.
    let mut keep = ring.side.clone();
    if !keep.iter().any(|&k| k) {
        keep[0] = true;
        let far = (0..n).max_by(|&a, &b| p[a].distance_squared(p[0]).total_cmp(&p[b].distance_squared(p[0]))).unwrap_or(n / 2);
        keep[far] = true;
    }
    let first = (0..n).find(|&k| keep[k]).unwrap_or(0);
    let mut out: Vec<Vec2> = Vec::new();
    let mut side: Vec<bool> = Vec::new();
    let mut k = first;
    loop {
        let mut e = (k + 1) % n;
        while !keep[e] {
            e = (e + 1) % n;
        }
        let run: Vec<Vec2> = if e > k { p[k..=e].to_vec() } else { p[k..].iter().chain(p[..=e].iter()).copied().collect() };
        let mut part = Vec::new();
        dp(&run, SIMPLIFY, &mut part);
        for (m, q) in part.into_iter().enumerate() {
            out.push(q);
            side.push(m == 0 && ring.side[k]);
        }
        k = e;
        if k == first {
            break;
        }
    }
    // Side points between two others on the same side line say nothing.
    let mut m = 0;
    while out.len() > 3 && m < out.len() {
        let l = out.len();
        let (a, b, c) = (out[(m + l - 1) % l], out[m], out[(m + 1) % l]);
        if side[m] && side[(m + l - 1) % l] && side[(m + 1) % l] && same_side(&[a, b, c], lo, hi) {
            out.remove(m);
            side.remove(m);
        } else {
            m += 1;
        }
    }
    let bad = out.len() < 3 || area(&out).abs() < 1.0 || area(&out).signum() != area(orig).signum() || crosses_itself(&out);
    if bad {
        return ring.clone();
    }
    Ring { pts: out, side }
}

/// Does a ring cross itself? Its edges are put in 20 m squares and only
/// edges sharing a square are tested, so a long ring is checked as well as
/// a short one (a crossing ring is dropped by the lot cutter's mask).
pub fn crosses_itself(pts: &[Vec2]) -> bool {
    let n = pts.len();
    if n < 4 {
        return false;
    }
    if n <= 64 {
        return crate::geom::self_intersects(pts);
    }
    const SQ: f32 = 20.0;
    let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
    for e in 0..n {
        let (a, b) = (pts[e], pts[(e + 1) % n]);
        let (lo, hi) = (a.min(b), a.max(b));
        for y in (lo.y / SQ).floor() as i32..=(hi.y / SQ).floor() as i32 {
            for x in (lo.x / SQ).floor() as i32..=(hi.x / SQ).floor() as i32 {
                grid.entry((x, y)).or_default().push(e);
            }
        }
    }
    let adjacent = |e: usize, f: usize| (e + 1) % n == f || (f + 1) % n == e;
    grid.values().any(|es| {
        es.iter().enumerate().any(|(k, &e)| {
            es[k + 1..].iter().any(|&f| e != f && !adjacent(e, f) && crate::geom::segments_cross(pts[e], pts[(e + 1) % n], pts[f], pts[(f + 1) % n]))
        })
    })
}

/// Douglas-Peucker on an open run: every point but the last.
fn dp(pts: &[Vec2], tol: f32, out: &mut Vec<Vec2>) {
    if pts.len() < 3 {
        out.extend_from_slice(&pts[..pts.len().saturating_sub(1)]);
        return;
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let (mut worst, mut at) = (0.0, 0);
    for (k, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = crate::geom::project_on_segment(*p, a, b).1.distance(*p);
        if d > worst {
            worst = d;
            at = k;
        }
    }
    if worst <= tol {
        out.push(a);
    } else {
        dp(&pts[..=at], tol, out);
        dp(&pts[at..], tol, out);
    }
}

/// The shore of a ring: its runs of edges that are not along the block's
/// sides, as open polylines (water on the left).
pub fn shore_runs(ring: &Ring, lo: Vec2, hi: Vec2) -> Vec<Vec<Vec2>> {
    let n = ring.pts.len();
    let shore: Vec<bool> = (0..n).map(|k| !(ring.side[k] && ring.side[(k + 1) % n] && same_side(&[ring.pts[k], ring.pts[(k + 1) % n]], lo, hi))).collect();
    if shore.iter().all(|&s| s) {
        let mut l = ring.pts.clone();
        l.push(ring.pts[0]);
        return vec![l];
    }
    let start = (0..n).find(|&k| !shore[k]).unwrap_or(0);
    let mut out = Vec::new();
    let mut run: Vec<Vec2> = Vec::new();
    for s in 1..=n {
        let k = (start + s) % n;
        if shore[k] {
            if run.is_empty() {
                run.push(ring.pts[k]);
            }
            run.push(ring.pts[(k + 1) % n]);
        } else if run.len() >= 2 {
            out.push(std::mem::take(&mut run));
        } else {
            run.clear();
        }
    }
    if run.len() >= 2 {
        out.push(run);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_ring_that_crosses_itself_is_caught() {
        // A ring of 5000 points round a 500 m circle: fine; with two of its
        // points swapped far apart it crosses itself.
        let ring: Vec<Vec2> = (0..5000).map(|k| Vec2::from_angle(k as f32 / 5000.0 * std::f32::consts::TAU) * 250.0).collect();
        assert!(!crosses_itself(&ring));
        let mut bad = ring.clone();
        bad.swap(100, 2600);
        assert!(crosses_itself(&bad));
        // Short rings: the plain check.
        let bow = [Vec2::ZERO, Vec2::new(10.0, 10.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
        assert!(crosses_itself(&bow));
    }

    /// A disc of water of radius `r` round `c` as a signed distance.
    fn disc(c: Vec2, r: f32) -> impl Fn(usize, usize) -> f32 {
        move |i, j| (Vec2::new(i as f32, j as f32) * 10.0).distance(c) - r
    }

    #[test]
    fn a_pond_is_one_ring_round_its_waterline() {
        let f = disc(Vec2::new(200.0, 200.0), 83.0);
        let rings = trace_block(0, 0, 40, 40, Vec2::ZERO, 10.0, &f);
        assert_eq!(rings.len(), 1);
        let r = &rings[0];
        assert!(area(&r.pts) > 0.0, "water on the left: anticlockwise");
        assert!(r.side.iter().all(|s| !s));
        for p in &r.pts {
            assert!((p.distance(Vec2::new(200.0, 200.0)) - 83.0).abs() < 1.0, "on the waterline: {p}");
        }
        let s = smooth(r, Vec2::ZERO, Vec2::splat(400.0));
        assert!(s.pts.len() < r.pts.len());
        for p in &s.pts {
            assert!((p.distance(Vec2::new(200.0, 200.0)) - 83.0).abs() < MAX_SHIFT + 0.5);
        }
    }

    #[test]
    fn water_past_a_block_side_is_closed_along_it_and_both_blocks_share_the_side() {
        // Water south of y = 123 m.
        let f = |_i: usize, j: usize| 123.0 - j as f32 * 10.0;
        let f = move |i: usize, j: usize| -f(i, j);
        let a = trace_block(0, 0, 20, 30, Vec2::ZERO, 10.0, &f);
        let b = trace_block(20, 0, 40, 30, Vec2::ZERO, 10.0, &f);
        assert_eq!((a.len(), b.len()), (1, 1));
        let shared = |r: &Ring| r.pts.iter().filter(|p| (p.x - 200.0).abs() < 1e-3).map(|p| (p.y * 100.0).round() as i64).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(shared(&a[0]), shared(&b[0]));
        let runs = shore_runs(&smooth(&a[0], Vec2::ZERO, Vec2::new(200.0, 300.0)), Vec2::ZERO, Vec2::new(200.0, 300.0));
        assert_eq!(runs.len(), 1);
        assert!(runs[0].iter().all(|p| (p.y - 123.0).abs() < 0.01), "{:?}", runs[0]);
    }

    #[test]
    fn a_block_all_water_keeps_its_corners() {
        let rings = trace_block(10, 10, 30, 30, Vec2::ZERO, 10.0, &|_, _| -50.0);
        assert_eq!(rings.len(), 1);
        let s = smooth(&rings[0], Vec2::splat(100.0), Vec2::splat(300.0));
        assert_eq!(s.pts.len(), 4, "{:?}", s.pts);
        assert!((area(&s.pts) - 40_000.0).abs() < 1.0);
        assert!(shore_runs(&s, Vec2::splat(100.0), Vec2::splat(300.0)).is_empty(), "no shore along the block's sides");
    }

    #[test]
    fn a_stair_stepped_diagonal_shore_comes_out_straight() {
        // Water below the diagonal, as the grid's nodes see it: the signed
        // distance to the nearest node of the other side, less half a cell.
        let wet = |i: i64, j: i64| i + j <= 40;
        let f = move |i: usize, j: usize| {
            let (i, j) = (i as i64, j as i64);
            let me = wet(i, j);
            let mut best = f32::INFINITY;
            for b in j - 4..=j + 4 {
                for a in i - 4..=i + 4 {
                    if wet(a, b) != me {
                        best = best.min((((a - i).pow(2) + (b - j).pow(2)) as f32).sqrt() * 10.0);
                    }
                }
            }
            let d = best - 5.0;
            if me { -d } else { d }
        };
        let rings = trace_block(0, 0, 40, 40, Vec2::ZERO, 10.0, &f);
        let lo = Vec2::ZERO;
        let hi = Vec2::splat(400.0);
        let s = smooth(&rings[0], lo, hi);
        let runs = shore_runs(&s, lo, hi);
        assert_eq!(runs.len(), 1);
        // A straight line x + y = 405 within a metre or so.
        for p in &runs[0] {
            assert!(((p.x + p.y) / std::f32::consts::SQRT_2 - 405.0 / std::f32::consts::SQRT_2).abs() < 1.5, "{p}");
        }
        assert!(runs[0].len() <= 4, "a straight shore needs few points: {}", runs[0].len());
    }
}
