//! [r46-trees] The outline of each cell of the leaf atlas: what a leaf card
//! is cut to.
//!
//! A spray of leaves fills a quarter to a half of its square cell; the rest
//! of a square card is drawn, looked up and thrown away, in the prepass, in
//! the main pass and in every shadow cascade. So a card is not the cell's
//! square but the smallest polygon of [`CORNERS`] corners around everything
//! the leaves can show there, in any mip in use ([`LAST_MIP`]) at the lowest
//! alpha they are ever cut at ([`LOWEST_CUT`]).
//!
//! The corners ([`of`]) come from the atlas itself, by one rule
//! ([`around`]); a test holds them to it, so a rebuilt atlas
//! (`tools/textures/atlas.py`) fails it and prints the new table.

use crate::trees::LeafCell;

/// Corners an outline has. Over the eight cells the smallest polygon is 79 %
/// of the square with four corners and 67 % with six; each corner past the
/// fourth is a triangle and a vertex more on every card. (Prepass and main
/// pass at 4K with the whole square, four corners and six, in one run: in a
/// wood 15.4, 13.1 and 13.5 ms, on a street 9.3, 9.0 and 9.1. At 1080p no
/// difference showed.)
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
const OUTLINES: [[[f32; 2]; CORNERS]; 8] = [
    [[0.4746, 0.0000], [0.5153, 0.0000], [0.9341, 0.2411], [0.8993, 0.9708], [0.2480, 0.9708], [0.1179, 0.4502]], // Broadleaf: 62 % of its cell
    [[0.4746, 0.0000], [0.5149, 0.0000], [0.9083, 0.2167], [0.9083, 1.0000], [0.1616, 1.0000], [0.1344, 0.4293]], // Oak: 65 % of its cell
    [[0.4801, 0.0000], [0.5373, 0.0000], [0.9366, 0.1997], [0.9058, 0.9708], [0.1855, 0.9708], [0.0544, 0.4464]], // Plane: 68 % of its cell
    [[0.4746, 0.0000], [0.5186, 0.0000], [0.9603, 0.3771], [0.7624, 0.9708], [0.1542, 0.9708], [0.1542, 0.4667]], // Birch: 57 % of its cell
    [[0.4620, 0.0000], [0.7439, 0.0000], [0.9708, 0.5292], [0.9708, 0.9864], [0.0955, 0.9864], [0.0717, 0.4879]], // Tropical: 73 % of its cell
    [[0.1867, 0.1543], [1.0000, 0.1542], [1.0000, 0.6353], [0.4050, 0.7841], [0.0000, 0.5801], [0.0000, 0.5136]], // Conifer: 51 % of its cell
    [[0.5917, 0.0917], [1.0000, 0.0917], [1.0000, 0.7540], [0.7695, 0.9845], [0.0000, 0.6546], [0.0000, 0.3454]], // Frond: 66 % of its cell
    [[0.2460, 0.0000], [1.0000, 0.0000], [1.0000, 0.6769], [0.8041, 0.9708], [0.0000, 0.9708], [0.0000, 0.2460]], // Shrub: 91 % of its cell
];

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

/// A point of an outline being made.
pub(crate) type P = [f64; 2];

fn turn(a: P, b: P, c: P) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn area(p: &[P]) -> f64 {
    (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() * 0.5
}

/// The corners a polygon of these sides (each a line through two points, in
/// order around a hull) has; none if it is open or leaves the square.
fn corners(sides: &[(P, P)]) -> Option<Vec<P>> {
    (0..sides.len())
        .map(|i| {
            let ((a, b), (c, d)) = (sides[i], sides[(i + 1) % sides.len()]);
            let (r, s) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
            let k = r[0] * s[1] - r[1] * s[0];
            if k < 1e-12 {
                return None;
            }
            let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / k;
            let q = [a[0] + t * r[0], a[1] + t * r[1]];
            q.iter().all(|v| (-1e-9..=1.0 + 1e-9).contains(v)).then(|| q.map(|v| v.clamp(0.0, 1.0) + 0.0))
        })
        .collect()
}

/// The smallest polygon of [`CORNERS`] sides that lie along the convex hull
/// of the points (in the square 0..1) and that stays in the square,
/// counterclockwise. (A hull has 20 to 40 sides: the 16 that matter most are
/// tried, the ones left out first that add least.)
pub(crate) fn around(mut p: Vec<P>) -> Vec<P> {
    for q in p.iter_mut() {
        *q = q.map(|v| v.clamp(0.0, 1.0));
    }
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
    let n = hull.len();
    let mut sides: Vec<(P, P)> = (0..n).map(|i| (hull[i], hull[(i + 1) % n])).collect();
    let size = |sides: &[(P, P)]| corners(sides).map_or(f64::MAX, |c| area(&c));
    while sides.len() > 16 {
        let without = |i: usize| { let mut s = sides.clone(); s.remove(i); s };
        let least = (0..sides.len()).map(|i| (size(&without(i)), i)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1);
        sides.remove(least);
    }
    (0u32..1 << sides.len())
        .filter(|m| m.count_ones() as usize == CORNERS)
        .filter_map(|m| corners(&sides.iter().enumerate().filter(|(i, _)| m >> i & 1 == 1).map(|(_, s)| *s).collect::<Vec<_>>()))
        .min_by(|a, b| area(a).total_cmp(&area(b)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree_pictures::{tests::atlas, LeafAtlas};

    /// The squares (in the cell's own, 0..1) of everything a cell can show:
    /// around every texel cut in at [`LOWEST_CUT`] in a mip in use, as far as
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

    /// The rule: the smallest outline ([`around`]) of what a cell can show, a
    /// hair larger.
    fn rule(atlas: &LeafAtlas, cell: LeafCell) -> Vec<P> {
        const HAIR: f64 = 0.002;
        around(shown(atlas, cell).into_iter().flat_map(|[a, b, c, d]| [[a - HAIR, b - HAIR], [c + HAIR, b - HAIR], [c + HAIR, d + HAIR], [a - HAIR, d + HAIR]]).collect())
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
