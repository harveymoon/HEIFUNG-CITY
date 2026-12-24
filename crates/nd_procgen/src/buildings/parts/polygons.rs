//! Footprint geometry in lot coordinates: bounds, offsets, clipping, fitting
//! shapes inside the lot, and the shape builders the styles use.

#[allow(unused_imports)]
use super::*;

// ── polygons (lot-local) ─────────────────────────────────────────────────────

pub fn bounds(poly: &[Vec2]) -> (Vec2, Vec2) {
    poly.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

pub fn poly_center(poly: &[Vec2]) -> Vec2 {
    polygon_centroid(poly)
}

/// Largest distance from the centroid to a vertex.
pub fn poly_radius(poly: &[Vec2]) -> f32 {
    let c = poly_center(poly);
    poly.iter().map(|p| p.distance(c)).fold(0.0, f32::max)
}

/// Distance from the centroid to the nearest edge.
pub fn inradius(poly: &[Vec2]) -> f32 {
    let c = poly_center(poly);
    let n = poly.len();
    (0..n)
        .map(|i| {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            let (_, q) = nd_sim::roads::project_on_segment(c, a, b);
            c.distance(q)
        })
        .fold(f32::MAX, f32::min)
}

/// Offset a counter-clockwise polygon inward (positive) or outward (negative).
/// Lots are concave and have sharp and near-straight corners, so the mitre at
/// each vertex is limited to 2.5 times the offset (a bevel beyond that), and
/// an inward offset drops any vertex that ends up outside the original polygon
/// or closer to its boundary than half the offset (a pinched spike), or rather
/// the loops such a spike turns into (`moved_in`). When too little
/// survives, or the offset is near the inradius, the polygon is scaled about its
/// centroid instead.
pub fn offset_poly(poly: &[Vec2], inset: f32) -> Vec<Vec2> {
    let n = poly.len();
    if n < 3 {
        return poly.to_vec();
    }
    if inset.abs() < 1e-4 {
        return poly.to_vec();
    }
    let scaled = || {
        let r = poly_radius(poly).max(1e-3);
        let k = ((r - inset) / r).clamp(0.1, 2.0);
        scale_poly(poly, k)
    };
    if inset > 0.0 && inset > inradius(poly) * 0.85 {
        return scaled();
    }
    let limit = inset.abs() * 2.5;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p0 = poly[(i + n - 1) % n];
        let p1 = poly[i];
        let p2 = poly[(i + 1) % n];
        let d1 = (p1 - p0).normalize_or_zero();
        let d2 = (p2 - p1).normalize_or_zero();
        let n1 = Vec2::new(-d1.y, d1.x) * inset;
        let n2 = Vec2::new(-d2.y, d2.x) * inset;
        // Intersection of the two shifted lines, limited to the mitre length.
        let a = p0 + n1;
        let b = p1 + n2;
        let denom = d1.perp_dot(d2);
        let q = if denom.abs() < 1e-4 {
            p1 + (n1 + n2) * 0.5
        } else {
            let t = (b - a).perp_dot(d2) / denom;
            a + d1 * t
        };
        let d = q - p1;
        let len = d.length();
        let q = if len > limit && len > 1e-6 {
            let dir = (n1 + n2).normalize_or_zero();
            if dir == Vec2::ZERO { p1 + d * (limit / len) } else { p1 + dir * limit }
        } else {
            q
        };
        if !q.x.is_finite() || !q.y.is_finite() {
            return scaled();
        }
        out.push(q);
    }
    if inset > 0.0 {
        let corners = out.len();
        out.retain(|q| point_in_polygon(*q, poly) && distance_to_boundary(*q, poly) >= inset * 0.5);
        if out.len() < corners {
            out = moved_in(poly, |_| inset, inset * 0.5).unwrap_or(out);
        }
        if out.len() < 3 {
            return scaled();
        }
    }
    // Two source vertices a few centimetres apart collapse onto each other
    // once offset; a zero-length face would then pass for the front face.
    let out = clean_poly(&out, 0.05);
    if out.len() < 3 {
        return scaled();
    }
    let area = polygon_area(&out);
    let ok = if inset > 0.0 { area > 1.0 && area < polygon_area(poly) } else { area >= polygon_area(poly) && area < polygon_area(poly) * 4.0 + 50.0 * limit };
    if !ok {
        return scaled();
    }
    out
}

/// [r45-homes] `poly` with each edge `i` moved in by `inset(i)`, where a strip of
/// it is thinner than that: the moved edges run on until they meet, the loops
/// that so turn inside out are dropped, and of the others the largest whose
/// corners all lie at least `least` inside `poly` is kept. (Without the corners of
/// such a strip the outline ran on from the one before it to the one after it,
/// across half a lawn or over the street beside it.)
pub fn moved_in(poly: &[Vec2], inset: impl Fn(usize) -> f32, least: f32) -> Option<Vec<Vec2>> {
    let n = poly.len();
    let way = polygon_area(poly).signum();
    let mut moved = Vec::with_capacity(n + 4);
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let (p, d1, d2) = (poly[i], (poly[i] - poly[prev]).normalize_or_zero(), (poly[(i + 1) % n] - poly[i]).normalize_or_zero());
        let (in1, in2) = (inset(prev), inset(i));
        let (n1, n2, turn) = (d1.perp() * way * in1, d2.perp() * way * in2, d1.perp_dot(d2));
        // Where the two moved edges meet, along the first from its end.
        let meet = n1 + d1 * ((n2 - n1).perp_dot(d2) / turn);
        if turn.abs() < 1e-4 && d1.dot(d2) > 0.0 {
            moved.push(p + (n1 + n2) * 0.5);
        } else if meet.is_finite() && meet.length() <= 2.5 * in1.abs().max(in2.abs()) {
            moved.push(p + meet);
        } else if turn * way > 0.0 || turn.abs() < 1e-4 {
            // The tip of a spike: each edge to its end, across each other.
            moved.extend([p + n1, p + n2]);
        } else {
            // Around the end of a slit.
            moved.extend([p + n1, p + (d1 - d2).normalize_or_zero() * in1.max(in2), p + n2]);
        }
    }
    let depth = |q: Vec2| distance_to_boundary(q, poly) * if point_in_polygon(q, poly) { 1.0 } else { -1.0 };
    let area = |l: &Vec<Vec2>| polygon_area(l) * way;
    let sound = |l: &Vec<Vec2>| l.len() >= 3 && area(l) > 1.0 && l.iter().all(|q| depth(*q) >= least);
    loops(&moved).into_iter().filter(sound).max_by(|a, b| area(a).total_cmp(&area(b)))
}

/// The loops of an outline that crosses itself, none of which
/// does; the outline alone if it does not either.
fn loops(poly: &[Vec2]) -> Vec<Vec<Vec2>> {
    let (mut todo, mut out) = (vec![poly.to_vec()], Vec::new());
    while let Some(p) = todo.pop() {
        let n = p.len();
        let crossing = (0..n)
            .flat_map(|i| (i + 2..n).map(move |j| (i, j)))
            .find_map(|(i, j)| nd_sim::geom::segment_intersection(p[i], p[i + 1], p[j], p[(j + 1) % n]).map(|(t, _)| (i, j, p[i].lerp(p[i + 1], t))));
        match crossing {
            Some((i, j, x)) if todo.len() + out.len() < 32 => {
                todo.push(std::iter::once(x).chain(p[i + 1..=j].iter().copied()).collect());
                todo.push(std::iter::once(x).chain(p[j + 1..].iter().copied()).chain(p[..=i].iter().copied()).collect());
            }
            _ => out.push(p),
        }
    }
    out
}

/// Offset each edge of a counter-clockwise polygon inward by its own
/// distance (`insets[i]` for the edge from vertex `i` to `i + 1`; zero
/// leaves the edge where it is). Unlike [`offset_poly`] every vertex is
/// kept, so edge `i` of the result is the shifted edge `i`: a plant field
/// insets the sides it fences and runs flush to the sides it shares with
/// the next parcel of the field. Mitres are limited to 2.5 times the larger
/// inset; meant for the near-rectangular parcels of a block.
pub fn offset_edges(poly: &[Vec2], insets: &[f32]) -> Vec<Vec2> {
    let n = poly.len();
    if n < 3 || insets.len() != n {
        return poly.to_vec();
    }
    (0..n)
        .map(|i| {
            let prev = (i + n - 1) % n;
            let (p0, p1, p2) = (poly[prev], poly[i], poly[(i + 1) % n]);
            let d1 = (p1 - p0).normalize_or_zero();
            let d2 = (p2 - p1).normalize_or_zero();
            let n1 = Vec2::new(-d1.y, d1.x) * insets[prev];
            let n2 = Vec2::new(-d2.y, d2.x) * insets[i];
            let a = p0 + n1;
            let b = p1 + n2;
            let denom = d1.perp_dot(d2);
            let q = if denom.abs() < 1e-4 { p1 + (n1 + n2) * 0.5 } else { a + d1 * ((b - a).perp_dot(d2) / denom) };
            let limit = insets[prev].max(insets[i]).abs() * 2.5;
            let d = q - p1;
            if !q.is_finite() {
                p1
            } else if d.length() > limit && limit > 0.0 {
                p1 + d * (limit / d.length())
            } else {
                q
            }
        })
        .collect()
}

/// Pull a point back inside a polygon along the line to the polygon's
/// anchor point (a bisection, so it ends just inside the edge).
pub fn clamp_into(poly: &[Vec2], p: Vec2) -> Vec2 {
    if point_in_polygon(p, poly) {
        return p;
    }
    let a = interior_anchor(poly);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..14 {
        let mid = (lo + hi) * 0.5;
        if point_in_polygon(a.lerp(p, mid), poly) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    a.lerp(p, (lo - 0.02).max(0.0))
}

/// Distance from a point to the nearest edge of a polygon.
pub fn distance_to_boundary(p: Vec2, poly: &[Vec2]) -> f32 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (_, q) = nd_sim::roads::project_on_segment(p, poly[i], poly[(i + 1) % n]);
            p.distance(q)
        })
        .fold(f32::MAX, f32::min)
}

pub fn scale_poly(poly: &[Vec2], k: f32) -> Vec<Vec2> {
    let c = poly_center(poly);
    poly.iter().map(|p| c + (*p - c) * k).collect()
}

pub fn shift_poly(poly: &[Vec2], d: Vec2) -> Vec<Vec2> {
    poly.iter().map(|p| *p + d).collect()
}

pub fn rotate_poly(poly: &[Vec2], angle: f32) -> Vec<Vec2> {
    let c = poly_center(poly);
    let (s, co) = angle.sin_cos();
    poly.iter()
        .map(|p| {
            let d = *p - c;
            c + Vec2::new(d.x * co - d.y * s, d.x * s + d.y * co)
        })
        .collect()
}

pub fn rect(cu: f32, cv: f32, hw: f32, hd: f32) -> Vec<Vec2> {
    vec![Vec2::new(cu - hw, cv - hd), Vec2::new(cu + hw, cv - hd), Vec2::new(cu + hw, cv + hd), Vec2::new(cu - hw, cv + hd)]
}

pub fn rect_yaw(cu: f32, cv: f32, hw: f32, hd: f32, yaw: f32) -> Vec<Vec2> {
    rotate_poly(&rect(cu, cv, hw, hd), yaw)
}

pub fn ngon(cu: f32, cv: f32, r: f32, sides: usize, rot: f32) -> Vec<Vec2> {
    (0..sides)
        .map(|i| {
            let a = rot + i as f32 / sides as f32 * std::f32::consts::TAU;
            Vec2::new(cu + a.cos() * r, cv + a.sin() * r)
        })
        .collect()
}

/// [r22-photo] A ragged ground patch `r` across at most: 7 points (as many
/// triangles as the old heptagon), each in to 0.58-1.0 of `r` and nudged
/// round by a hash of the spot and the point (no RNG draw), so a patch of
/// grass or gravel no longer reads as a stamped heptagon.
pub fn ragged_blob(cu: f32, cv: f32, r: f32, rot: f32) -> Vec<Vec2> {
    let seed = crate::hash::hash2((cu * 8.0).round() as i64 as u64, (cv * 8.0).round() as i64 as u64);
    (0..7u64)
        .map(|i| {
            let h = crate::hash::hash2(seed, i);
            let k = 0.58 + 0.42 * ((h & 0xFFFF) as f32 / 65535.0);
            let a = rot + (i as f32 + 0.5 * (((h >> 16) & 0xFF) as f32 / 255.0 - 0.5)) / 7.0 * std::f32::consts::TAU;
            Vec2::new(cu + a.cos() * r * k, cv + a.sin() * r * k)
        })
        .collect()
}

/// [r38-traffic] The sim's (`nd_sim::geom`): it lays out the car parks it
/// counts with the same shapes.
pub use nd_sim::geom::{clean_poly, interior_anchor};

/// `poly` (lot-local) kept on the parcel (`nd_sim::geom::fit_inside`).
pub fn fit_inside(c: &Ctx, poly: &[Vec2]) -> Vec<Vec2> {
    nd_sim::geom::fit_inside(&c.lot_poly, poly)
}

/// Whether a lot-local polygon lies on the parcel (`nd_sim::geom::poly_inside`).
pub fn poly_inside(c: &Ctx, poly: &[Vec2]) -> bool {
    nd_sim::geom::poly_inside(&c.lot_poly, poly)
}

/// `p` moved `d` towards `target` (a corner pulled in towards the middle).
pub fn toward(p: Vec2, target: Vec2, d: f32) -> Vec2 {
    p + (target - p).normalize_or_zero() * d
}

impl Ctx<'_> {
    /// Whether every point lies on the lot (lot-local).
    pub fn all_inside(&self, pts: &[Vec2]) -> bool {
        pts.iter().all(|p| self.inside_local(*p))
    }
}
