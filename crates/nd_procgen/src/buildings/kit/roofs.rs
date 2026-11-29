//! Pitched roofs: a ridge squashed out of a footprint, and gables on the
//! layout kit's rectangles.

use super::super::parts::*;
use super::super::Ctx;
use super::R;
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::Vec2;
use nd_sim::zoning::{point_in_polygon, polygon_area};

/// Shrink a polygon towards its centroid along one axis only, keeping
/// `keep` of its extent along it: which turns a footprint into a roof
/// ridge.
pub(crate) fn squash(poly: &[Vec2], axis: Vec2, keep: f32) -> Vec<Vec2> {
    let c = poly_center(poly);
    poly.iter()
        .map(|p| {
            let d = *p - c;
            let along = d.dot(axis);
            c + d - axis * along * keep
        })
        .collect()
}

/// A pitched roof over a footprint, its ridge across `axis`: the eaves
/// `overhang` out from the walls, the ridge the footprint squashed to
/// `keep` of its extent along `axis` (and held over the footprint).
#[allow(clippy::too_many_arguments)]
pub(crate) fn ridge_roof(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, rise: f32, axis: Vec2, keep: f32, overhang: f32, s: Surface, color: [f32; 3]) {
    let top: Vec<Vec2> = squash(poly, axis, keep).into_iter().map(|p| clamp_into(poly, p)).collect();
    let bottom = offset_poly(poly, -overhang);
    loft(g, &c.frame, s, &bottom, &top, y, y + rise, color);
    roof_trim(g, c, &bottom, &top, y, y + rise, color);
}

/// [r20-arch] The trim on a lofted pitched roof (`ridge_roof`, `gable_on`;
/// PD9), mid detail: a gutter along every eave (an edge whose ridge line
/// lies well inside it) and a flashing board up both raking edges of every
/// verge (an edge whose ridge line stands over it: a gable end).
pub(crate) fn roof_trim(g: &mut Geometry, c: &Ctx, bottom: &[Vec2], top: &[Vec2], y: f32, yr: f32, color: [f32; 3]) {
    let n = bottom.len();
    if n < 3 || top.len() != n || yr - y < 0.3 {
        return;
    }
    let f = &c.frame;
    let centre = poly_center(bottom);
    let trim = mix(mul(color, 0.6), [0.16, 0.16, 0.17], 0.5);
    // How far each edge's ridge line stands in from it: eaves far, verges
    // (gable ends) hardly at all.
    let runs: Vec<f32> = (0..n)
        .map(|i| {
            let (b0, b1, t0, t1) = (bottom[i], bottom[(i + 1) % n], top[i], top[(i + 1) % n]);
            let mut out = (b1 - b0).normalize_or_zero().perp();
            if out.dot((b0 + b1) * 0.5 - centre) < 0.0 {
                out = -out;
            }
            ((b0 + b1) * 0.5 - (t0 + t1) * 0.5).dot(out)
        })
        .collect();
    let most = runs.iter().cloned().fold(0.0f32, f32::max);
    g.lod(Lod::Mid, |g| {
        for i in 0..n {
            let (b0, b1, t0, t1) = (bottom[i], bottom[(i + 1) % n], top[i], top[(i + 1) % n]);
            let len = b0.distance(b1);
            if len < 1.0 {
                continue;
            }
            let tan = (b1 - b0) / len;
            let mut out = tan.perp();
            if out.dot((b0 + b1) * 0.5 - centre) < 0.0 {
                out = -out;
            }
            let run = runs[i];
            let o3 = f.dir3(out);
            if run > 0.6 && run > 0.45 * most {
                // An eave: a gutter hung on the edge (top, face, bottom, ends).
                let p = |u: f32, yy: f32, d: f32| f.at2(b0 + tan * u + out * d, yy);
                let (g0, g1, y0, y1) = (0.012, 0.135, y - 0.12, y - 0.015);
                let m = g.part(Matte);
                let col = rgba(trim);
                m.quad_facing([p(0.0, y1, g0), p(len, y1, g0), p(len, y1, g1), p(0.0, y1, g1)], glam::Vec3::Y, col);
                m.quad_facing([p(0.0, y0, g1), p(len, y0, g1), p(len, y1, g1), p(0.0, y1, g1)], o3, col);
                m.quad_facing([p(0.0, y0, g0), p(len, y0, g0), p(len, y0, g1), p(0.0, y0, g1)], -glam::Vec3::Y, col);
                m.quad_facing([p(0.0, y0, g0), p(0.0, y0, g1), p(0.0, y1, g1), p(0.0, y1, g0)], -f.dir3(tan), col);
                m.quad_facing([p(len, y0, g0), p(len, y0, g1), p(len, y1, g1), p(len, y1, g0)], f.dir3(tan), col);
                // [r21-detail] For the downpipes (`footing::dress`).
                g.gutters.push(crate::surface::Gutter { a: p(0.0, y0, g1), b: p(len, y0, g1), out: glam::Vec2::new(o3.x, o3.z).normalize_or_zero() });
            } else if run.abs() < 0.3 * most {
                // A verge: a board up each raking edge, just out from the end.
                for (b, t) in [(b0, t0), (b1, t1)] {
                    let up = (t - b).dot(tan);
                    if up.abs() < 0.3 {
                        continue;
                    }
                    let p = |k: f32, yy: f32, d: f32| f.at2(b + (t - b) * k + out * d, yy);
                    let m = g.part(Matte);
                    let (d0, d1) = (0.016, 0.034);
                    let col = rgba(trim);
                    m.quad_facing([p(0.0, y + 0.01, d1), p(1.0, yr + 0.01, d1), p(1.0, yr - 0.2, d1), p(0.0, y - 0.2, d1)], o3, col);
                    m.quad_facing([p(0.0, y - 0.2, d0), p(0.0, y - 0.2, d1), p(1.0, yr - 0.2, d1), p(1.0, yr - 0.2, d0)], -glam::Vec3::Y, rgba(mul(trim, 0.7)));
                }
            }
        }
    });
}

/// A metal shed roof whose ridge runs across the street front.
/// [r15-lots] (F9) An odd hall (a footprint that fills under 90% of its
/// rectangle along the front: merged plots, a lot clipped by a curve) gets
/// a flat roof behind a parapet: squashed towards its centroid, the ridge
/// of an irregular outline ran off to a corner and the roof read as one
/// skewed wedge (Meridian Fab 13 over three merged plots).
pub(crate) fn gable_roof(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, ridge: f32, color: [f32; 3]) {
    let axis = c.front_face(poly).out;
    if !rectangular_enough(poly, axis) {
        flat_hall_roof(g, c, poly, y, color);
        return;
    }
    ridge_roof(g, c, poly, y, ridge, axis, 1.0 - 0.04, 0.4, Metal, color);
}

/// [r15-lots] (F9) Does a footprint fill at least 90% of its rectangle
/// aligned to `axis` (a ridge over it then runs straight)?
pub(crate) fn rectangular_enough(poly: &[Vec2], axis: Vec2) -> bool {
    if poly.len() < 3 || axis == Vec2::ZERO {
        return false;
    }
    let side = Vec2::new(-axis.y, axis.x);
    let span = |d: Vec2| poly.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.dot(d)), hi.max(p.dot(d))));
    let ((u0, u1), (v0, v1)) = (span(axis), span(side));
    let rect = (u1 - u0) * (v1 - v0);
    rect > 1e-3 && polygon_area(poly).abs() / rect >= 0.9
}

/// [r15-lots] (F9) A flat roof on an odd hall: a deck over the whole
/// footprint with a roof light in the middle (where it fits inside).
fn flat_hall_roof(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, color: [f32; 3]) {
    extrude(g, &c.frame, Metal, poly, y, y + 0.3, mul(color, 0.8));
    let centre = poly_center(poly);
    let r = (inradius(poly) * 0.6).clamp(0.8, 6.0);
    let light = rect(centre.x, centre.y, r, r * 0.35);
    if light.iter().all(|p| point_in_polygon(*p, poly)) {
        extrude(g, &c.frame, Glass, &light, y + 0.3, y + 0.7, [0.55, 0.6, 0.62]);
    }
}

/// A gabled roof on a rectangle, its ridge along `v` (for buildings deep
/// in `v`) or, with `along_u`, along `u`.
pub(crate) fn gable_on(g: &mut Geometry, c: &Ctx, r: &R, y: f32, rise: f32, along_u: bool, color: [f32; 3]) {
    let (bottom, top) = if along_u {
        (rect(r.c().x, r.c().y, r.w() * 0.5 + 0.2, r.d() * 0.5 + 0.3), rect(r.c().x, r.c().y, r.w() * 0.5 + 0.2, 0.08))
    } else {
        (rect(r.c().x, r.c().y, r.w() * 0.5 + 0.3, r.d() * 0.5 + 0.2), rect(r.c().x, r.c().y, 0.08, r.d() * 0.5 + 0.2))
    };
    loft(g, &c.frame, Metal, &bottom, &top, y, y + rise, color);
    roof_trim(g, c, &bottom, &top, y, y + rise, color);
}
