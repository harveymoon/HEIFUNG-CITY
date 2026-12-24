//! [r46-trees] The outline of each cell of the leaf atlas: what a leaf card
//! is cut to.
//!
//! A spray of leaves fills a quarter to a half of its square cell; the rest
//! of a square card is drawn, looked up and thrown away, in the prepass, in
//! the main pass and in every shadow cascade. So a card is not the cell's
//! square but the smallest polygon of [`CORNERS`] corners round everything
//! the leaves can show there, in any mip in use ([`LAST_MIP`]) at the lowest
//! alpha they are ever cut at ([`LOWEST_CUT`]).
//!
//! The corners ([`of`]) come from the atlas itself, by one rule
//! (`tests::rule`); a test holds them to it, so a rebuilt atlas
//! (`tools/textures/atlas.py`) fails it and prints the new table.

use crate::trees::LeafCell;

/// Corners an outline has: a sixth takes four times off a card what a
/// seventh and an eighth do together, for two triangles more than the
/// square's.
pub const CORNERS: usize = 6;

/// The smallest mip the leaves are drawn from (the leaf atlas's sampler
/// stops there: `nd_app` `materials.rs`): its texels are a sixteenth of a
/// cell. Smaller ones smear a spray over its whole cell.
pub const LAST_MIP: usize = 5;

/// The lowest alpha a leaf is cut at in any view (`nd_app` `foliage.rs`,
/// `leaf_cut`, which takes it from here).
pub const LOWEST_CUT: f32 = 0.22;

/// A cell's outline: its corners in the cell's own square (across u and up
/// v, 0..1), counterclockwise.
pub fn of(cell: LeafCell) -> &'static [[f32; 2]; CORNERS] {
    &OUTLINES[cell as usize]
}

/// In the order of [`LeafCell::ALL`].
const OUTLINES: [[[f32; 2]; CORNERS]; 8] = [[[0.0; 2]; CORNERS]; 8];

/// The triangles of a convex outline, by corner: every second corner cut off
/// first, so the biggest triangle lies in the middle and none is a sliver
/// (a sliver costs its edges' pixels twice).
pub fn triangles() -> impl Iterator<Item = [u32; 3]> {
    let mut ring: Vec<u32> = (0..CORNERS as u32).collect();
    let mut out = Vec::with_capacity(CORNERS - 2);
    while ring.len() > 3 {
        let n = ring.len();
        let mut keep = Vec::with_capacity(n / 2 + 1);
        let mut i = 0;
        while i < n {
            keep.push(ring[i]);
            if i + 1 < n {
                out.push([ring[i], ring[i + 1], ring[(i + 2) % n]]);
            }
            i += 2;
        }
        ring = keep;
    }
    if let [a, b, c] = ring[..] {
        out.push([a, b, c]);
    }
    out.into_iter()
}

/// How far the outline of a cell whose spray lies along u reaches to either
/// side of the middle at `t` along it, as a share of the half cell (`up`:
/// toward v 1): a frond's blade is folded down its rib and arched, so it is
/// cut to its outline station by station.
pub fn half_width(cell: LeafCell, t: f32, up: bool) -> f32 {
    let c = of(cell);
    let mut far = 0.0f32;
    for i in 0..CORNERS {
        let ([x0, y0], [x1, y1]) = (c[i], c[(i + 1) % CORNERS]);
        let (lo, hi) = (x0.min(x1), x0.max(x1));
        if t < lo - 1e-6 || t > hi + 1e-6 {
            continue;
        }
        let ys = if hi - lo < 1e-6 { [y0, y1] } else { [y0 + (y1 - y0) * ((t - x0) / (x1 - x0)).clamp(0.0, 1.0); 2] };
        for y in ys {
            far = far.max(if up { y - 0.5 } else { 0.5 - y });
        }
    }
    (far * 2.0).clamp(0.0, 1.0)
}

/// Where along u the outline turns, on one side of the middle.
pub fn turns(cell: LeafCell, up: bool) -> impl Iterator<Item = f32> {
    of(cell).iter().filter(move |c| (c[1] >= 0.5) == up).map(|c| c[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree_pictures::{tests::atlas, LeafAtlas};

    type P = [f64; 2];

    fn turn(a: P, b: P, c: P) -> f64 {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    }

    fn area(p: &[P]) -> f64 {
        (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() * 0.5
    }

    /// The squares (in the cell's own, 0..1) of everything a cell can show:
    /// round every texel cut in at [`LOWEST_CUT`] in a mip in use, as far as
    /// it is blended into its neighbors (half a texel past its own edge).
    fn shown(atlas: &LeafAtlas, cell: LeafCell) -> Vec<[f64; 4]> {
        let [u0, v0, u1, v1] = cell.rect();
        let mut out = Vec::new();
        for mip in 0..=LAST_MIP {
            let (w, h, alpha) = atlas.alphas(mip);
            let at = |u: f32, n: usize| (u * n as f32).round() as usize;
            let (x0, x1, y0, y1) = (at(u0, w), at(u1, w), at(v0, h), at(v1, h));
            let (cw, ch) = ((x1 - x0) as f64, (y1 - y0) as f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    if alpha(x, y) >= LOWEST_CUT {
                        let (a, b) = ((x - x0) as f64, (y - y0) as f64);
                        out.push([(a - 0.5) / cw, (b - 0.5) / ch, (a + 1.5) / cw, (b + 1.5) / ch].map(|v| v.clamp(0.0, 1.0)));
                    }
                }
            }
        }
        out
    }

    /// The rule: the convex hull of all a cell can show, a hair larger, then
    /// one side after another left out (its two neighbors drawn on until
    /// they meet, never outside the cell), the one that adds least first,
    /// until [`CORNERS`] are left.
    fn rule(atlas: &LeafAtlas, cell: LeafCell) -> Vec<P> {
        const HAIR: f64 = 0.002;
        let mut p: Vec<P> = shown(atlas, cell)
            .into_iter()
            .flat_map(|[a, b, c, d]| [[a - HAIR, b - HAIR], [c + HAIR, b - HAIR], [c + HAIR, d + HAIR], [a - HAIR, d + HAIR]])
            .map(|q| q.map(|v| v.clamp(0.0, 1.0)))
            .collect();
        p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        p.dedup();
        let half = |it: &mut dyn Iterator<Item = &P>| {
            let mut h: Vec<P> = Vec::new();
            for q in it {
                while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], *q) <= 0.0 {
                    h.pop();
                }
                h.push(*q);
            }
            h.pop();
            h
        };
        let mut hull = half(&mut p.iter());
        hull.extend(half(&mut p.iter().rev()));
        while hull.len() > CORNERS {
            let n = hull.len();
            let best = (0..n)
                .filter_map(|i| {
                    let (a, b, c, d) = (hull[(i + n - 1) % n], hull[i], hull[(i + 1) % n], hull[(i + 2) % n]);
                    // a->b and d->c drawn on past b and c.
                    let (r, s) = ([b[0] - a[0], b[1] - a[1]], [c[0] - d[0], c[1] - d[1]]);
                    let k = r[0] * s[1] - r[1] * s[0];
                    if k.abs() < 1e-12 {
                        return None;
                    }
                    let t = ((d[0] - a[0]) * s[1] - (d[1] - a[1]) * s[0]) / k;
                    let q = [a[0] + t * r[0], a[1] + t * r[1]];
                    let inside = q.iter().all(|v| (-1e-9..=1.0 + 1e-9).contains(v));
                    (t >= 1.0 && inside).then(|| (area(&[b, q, c]).abs(), i, q))
                })
                .min_by(|x, y| x.0.total_cmp(&y.0));
            let Some((_, i, q)) = best else { break };
            hull[i] = q;
            hull.remove((i + 1) % n);
        }
        hull
    }

    /// Every cell's outline is what the rule makes of the atlas the game is
    /// built with (on a failure: the table to paste in).
    #[test]
    fn the_outlines_are_the_atlass_own() {
        let mut table = String::new();
        let mut right = true;
        for cell in LeafCell::ALL {
            let r = rule(atlas(), cell);
            assert_eq!(r.len(), CORNERS, "{cell:?}: {r:?}");
            table += &format!("    [{}], // {cell:?}: {:.0} % of its cell\n", r.iter().map(|[x, y]| format!("[{x:.4}, {y:.4}]")).collect::<Vec<_>>().join(", "), area(&r) * 100.0);
            right &= r.iter().zip(of(cell)).all(|(a, b)| (a[0] as f32 - b[0]).abs() < 6e-4 && (a[1] as f32 - b[1]).abs() < 6e-4);
        }
        assert!(right, "the atlas's outlines are now:\n{table}");
    }

    /// No texel a leaf can show lies outside its cell's outline; the outline
    /// is convex, inside its cell, and well under the square.
    #[test]
    fn no_leaf_reaches_past_its_outline() {
        let mut all = 0.0;
        for cell in LeafCell::ALL {
            let c = of(cell).map(|[x, y]| [x as f64, y as f64]);
            for i in 0..CORNERS {
                let (a, b) = (c[i], c[(i + 1) % CORNERS]);
                assert!(turn(a, b, c[(i + 2) % CORNERS]) > 0.0, "{cell:?}: not convex at {i}");
                assert!(a.iter().all(|v| (0.0..=1.0).contains(v)), "{cell:?}: {a:?} is off its cell");
                let long = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                for [x0, y0, x1, y1] in shown(atlas(), cell) {
                    for q in [[x0, y0], [x1, y0], [x1, y1], [x0, y1]] {
                        assert!(turn(a, b, q) / long > -1e-3, "{cell:?}: a leaf at {q:?} is past the side {i}");
                    }
                }
            }
            all += area(&c);
        }
        assert!(all / 8.0 < 0.7, "a card is still {:.0} % of its square", all / 8.0 * 100.0);
    }

    /// The triangles cover the outline once, all turned the same way.
    #[test]
    fn the_triangles_make_up_the_outline() {
        for cell in LeafCell::ALL {
            let c = of(cell).map(|[x, y]| [x as f64, y as f64]);
            let t: Vec<f64> = triangles().map(|t| area(&t.map(|i| c[i as usize]))).collect();
            assert_eq!(t.len(), CORNERS - 2);
            assert!(t.iter().all(|a| *a > 0.0), "{cell:?}: {t:?}");
            assert!((t.iter().sum::<f64>() - area(&c)).abs() < 1e-9);
        }
    }
}
