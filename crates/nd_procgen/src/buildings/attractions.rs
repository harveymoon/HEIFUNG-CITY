//! [attractions] The landmark attractions the player places, one of each
//! per city (`nd_sim::ServiceKind::LANDMARKS`): an art museum round a
//! sculpture court, a natural history and science museum with a skeleton
//! and a planetarium, a city history museum behind a colonnade, the
//! pleasure pier on piles out over the sea, a grand park, a zoo, an
//! observatory on its hill, an aquarium, a botanical garden's glasshouse
//! and an opera house of white sails. Each has its neon for the night.
//!
//! Sites are several plots joined into one, so footprints are fitted to
//! whatever outline the site has (`fit_inside`, `poly_inside`); the grounds
//! people walk (park, zoo, garden, pier) come from the sim's plan
//! (`nd_sim::attractions::plan_grounds`) in `Ctx::park`.

use crate::trees::Species;
use super::civic_kit as kit;
use super::parts::*;
use super::{Ctx, Face};
use crate::palette::Palette;
use crate::surface::{Geometry, Surface, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::park::{ParkFeature, ParkLayout};
use rand::Rng;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const NEON_PINK: [f32; 3] = [2.6, 0.35, 1.5];
const NEON_CYAN: [f32; 3] = [0.3, 2.1, 2.6];
const NEON_AMBER: [f32; 3] = [2.6, 1.4, 0.3];
const NEON_VIOLET: [f32; 3] = [1.3, 0.45, 2.6];
const NEON_GREEN: [f32; 3] = [0.45, 2.6, 0.8];
const NEON_RED: [f32; 3] = [2.6, 0.3, 0.25];
const WARM: [f32; 3] = [1.9, 1.3, 0.6];
const WHITE_STONE: [f32; 3] = [0.86, 0.85, 0.80];
const SAIL_WHITE: [f32; 3] = [0.92, 0.92, 0.9];
const BONE: [f32; 3] = [0.84, 0.79, 0.66];
const COPPER: [f32; 3] = [0.55, 0.7, 0.62];
const SILVER: [f32; 3] = [0.78, 0.79, 0.82];
const WATER: [f32; 3] = [0.1, 0.32, 0.4];

// ── helpers ──────────────────────────────────────────────────────────────────

/// A lot-local point in world space.
pub(super) fn wv(c: &Ctx, p: Vec2) -> Vec2 {
    c.frame.to_world(p.x, p.y)
}

pub(super) fn w3(c: &Ctx, p: Vec2, y: f32) -> Vec3 {
    c.frame.at2(p, y)
}

/// A solid block: walls and a roof.
fn block(g: &mut Geometry, c: &Ctx, s: Surface, poly: &[Vec2], y0: f32, y1: f32, color: [f32; 3]) {
    if poly.len() < 3 {
        return;
    }
    extrude(g, &c.frame, s, poly, y0, y1, color);
    ground(g, &c.frame, s, poly, y1, mul(color, 0.92));
}

/// The whole site floored with `s`: the outline cleaned of near-repeated
/// corners and triangulated, and under it a fill of small squares, so a
/// notched outline of many joined plots (which an ear-clipper can choke
/// on) still has no bare patches.
/// [K10] Half-width of the gap a perimeter fence leaves at a way in (the
/// front gate, or the walk joining a neighbouring zoo, garden or park).
const FENCE_GAP: f32 = 2.4;

/// [K10] A perimeter fence round the site `0.6` m in from the lot line,
/// open wherever a walkway comes in (`ParkLayout::entrances`): the front
/// gate, and the seams where the grounds join a neighbouring park or
/// attraction's walks. `rail` adds a timber top rail.
fn perimeter_fence(g: &mut Geometry, c: &Ctx, h: f32, rail: bool) {
    let (f, pal) = (&c.frame, c.palette);
    let gaps: Vec<Vec2> = c.park.as_ref().map(|p| p.entrances.iter().map(|e| f.to_local(*e)).collect()).unwrap_or_default();
    for face in c.faces(&offset_poly(&c.lot_poly, 0.6)) {
        if face.len <= 1.0 {
            continue;
        }
        // The stretches of this side left between the gaps on it.
        let half = face.len * 0.5;
        let mut cuts: Vec<(f32, f32)> = gaps
            .iter()
            .filter(|p| (**p - face.mid()).dot(face.out).abs() < 3.5)
            .map(|p| (*p - face.mid()).dot(face.tangent))
            .filter(|t| t.abs() < half + FENCE_GAP)
            .map(|t| (t - FENCE_GAP, t + FENCE_GAP))
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = -half;
        let mut pieces = Vec::new();
        for (lo, hi) in cuts.into_iter().chain(std::iter::once((half, half))) {
            if lo > from + 0.3 {
                pieces.push((from, lo.min(half)));
            }
            from = from.max(hi);
        }
        for (t0, t1) in pieces {
            let (t, len) = ((t0 + t1) * 0.5, t1 - t0);
            face.bx(g, f, Metal, t, h * 0.5, 0.0, Vec3::new(len, h, 0.06), mul(pal.fence_mesh, 0.9));
            if rail {
                face.bx(g, f, Metal, t, h + 0.05, 0.0, Vec3::new(len, 0.1, 0.12), mul(pal.wood, 0.7));
            }
        }
    }
}

pub(super) fn fill_site(g: &mut Geometry, c: &Ctx, s: Surface, y: f32, color: [f32; 3]) {
    let poly = clean_poly(&c.lot_poly, 0.3);
    ground(g, &c.frame, s, &poly, y, color);
    if is_convex_local(&poly) {
        return;
    }
    let (lo, hi) = bounds(&poly);
    let step = 2.5;
    let mut v = lo.y;
    while v < hi.y {
        let mut u = lo.x;
        while u < hi.x {
            let sq = [Vec2::new(u, v), Vec2::new(u + step, v), Vec2::new(u + step, v + step), Vec2::new(u, v + step)];
            if sq.iter().all(|p| c.inside_local(*p)) {
                ground(g, &c.frame, s, &sq, y - 0.005, color);
            }
            u += step;
        }
        v += step;
    }
}

fn is_convex_local(poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 4 {
        return true;
    }
    let mut sign = 0.0f32;
    for i in 0..n {
        let (a, b, c) = (poly[i], poly[(i + 1) % n], poly[(i + 2) % n]);
        let z = (b - a).perp_dot(c - b);
        if z.abs() < 1e-4 {
            continue;
        }
        if sign == 0.0 {
            sign = z.signum();
        } else if z.signum() != sign {
            return false;
        }
    }
    true
}

/// The site's paved forecourt and the bounds of the buildable footprint.
fn forecourt(g: &mut Geometry, c: &Ctx, color: [f32; 3]) -> (Vec2, Vec2) {
    // The lot's own outline (a site of joined plots may be notched, and an
    // inset of a notched outline can fold over itself).
    fill_site(g, c, Paving, 0.03, color);
    bounds(&c.poly)
}

/// A rectangle as a share of the footprint's bounds, fitted onto the lot.
fn share_rect(c: &Ctx, cu: f32, cv: f32, hw: f32, hd: f32) -> Vec<Vec2> {
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    fit_inside(c, &rect(lo.x + w * cu, lo.y + d * cv, w * hw, d * hd))
}

/// A lot-local point as a share of the footprint's bounds.
fn share_pt(c: &Ctx, u: f32, v: f32) -> Vec2 {
    let (lo, hi) = bounds(&c.poly);
    Vec2::new(lo.x + (hi.x - lo.x) * u, lo.y + (hi.y - lo.y) * v)
}

/// A circle of radius `r` round `p` stays on the lot `margin` in from its
/// edge.
pub(super) fn fits(c: &Ctx, p: Vec2, r: f32, margin: f32) -> bool {
    c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) >= r + margin
}

/// Shrink `r` until a circle round `p` fits; None when not even `min` does.
pub(super) fn fit_radius(c: &Ctx, p: Vec2, r: f32, min: f32) -> Option<f32> {
    if !c.inside_local(p) {
        return None;
    }
    let room = distance_to_boundary(p, &c.lot_poly) - 0.8;
    let r = r.min(room);
    (r >= min).then_some(r)
}

/// A neon tube along a lot-local polyline at height `y`.
pub(super) fn neon_line(g: &mut Geometry, c: &Ctx, pts: &[Vec2], y: f32, closed: bool, color: [f32; 3]) {
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        g.part(Glow).tube(w3(c, pts[i], y), w3(c, pts[(i + 1) % n], y), 0.09, 4, rgba(color));
    }
}

/// A neon ring round a lot-local centre.
fn neon_ring(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y: f32, color: [f32; 3]) {
    let pts: Vec<Vec2> = (0..24).map(|i| p + Vec2::from_angle(i as f32 / 24.0 * TAU) * r).collect();
    neon_line(g, c, &pts, y, true, color);
}

/// A dome of radius `r` springing from height `y0` over a lot-local centre.
fn dome(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y0: f32, s: Surface, color: [f32; 3]) {
    // Up to a small cap at the crown: a ring of radius zero would leave
    // degenerate triangles.
    let profile: Vec<(f32, f32)> = (0..=8)
        .map(|k| {
            let a = k as f32 / 8.0 * FRAC_PI_2 * 0.95;
            (a.cos() * r, y0 + a.sin() * r)
        })
        .collect();
    g.part(s).lathe(wv(c, p), &profile, 24, rgba(color));
}

/// A lit sign on a face: a dark backing and a row of glowing letters.
#[allow(clippy::too_many_arguments)]
fn marquee(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32, h: f32, color: [f32; 3]) {
    let f = &c.frame;
    face.bx(g, f, Matte, t, y, 0.25, Vec3::new(w + 0.4, h + 0.4, 0.3), DARK);
    let letters = ((w / (h * 0.75)).floor() as i32).clamp(3, 14);
    let lw = w / letters as f32;
    for k in 0..letters {
        let lh = h * rng.random_range(0.7..0.95);
        face.decal(g, f, Glow, t - w * 0.5 + (k as f32 + 0.5) * lw, y, 0.42, lw * 0.7, lh, color);
    }
}

/// Lamp posts along the lot's front, `n` of them.
pub(super) fn front_lamps(g: &mut Geometry, c: &Ctx, n: usize) {
    let front = c.front_face(&c.lot_poly);
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32 - 0.5;
        lamp_post_in(g, c, front.at(t * front.len * 0.9, -1.4), 5.0, c.palette.street_lamp);
    }
}

/// Trees round the lot's edge, clear of the front (the gate) and of what
/// is already there (`clear`).
fn edge_trees(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, every: f32, clear: &dyn Fn(Vec2) -> bool) {
    let ring = offset_poly(&c.lot_poly, 2.6);
    let front = c.front_face_index(&c.lot_poly);
    let n = ring.len();
    for i in 0..n {
        if Some(i) == front {
            continue;
        }
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let len = a.distance(b);
        let k = (len / every).floor() as usize;
        for j in 0..k {
            let p = a.lerp(b, (j as f32 + 0.5) / k as f32);
            if fits(c, p, 1.8, 0.2) && clear(p) {
                let leaf = mul(c.palette.foliage, rng.random_range(0.85..1.15));
                tree_in(g, &c.frame, c.palette, p, rng.random_range(5.0..7.5), rng.random_range(1.6..2.2), leaf);
            }
        }
    }
}

/// The deepest free spots of a grounds plan for something `r` across:
/// on the lot, clear of its paths, features, benches and what was put down
/// already. Lot-local; deterministic.
fn free_spots(c: &Ctx, plan: Option<&ParkLayout>, r: f32, taken: &[(Vec2, f32)], want: usize) -> Vec<Vec2> {
    let (lo, hi) = bounds(&c.lot_poly);
    let step = (r * 0.6).max(3.0);
    let mut cands: Vec<(f32, Vec2)> = Vec::new();
    let mut v = lo.y + step * 0.5;
    while v < hi.y {
        let mut u = lo.x + step * 0.5;
        while u < hi.x {
            let p = Vec2::new(u, v);
            if fits(c, p, r, 1.0) {
                let w = wv(c, p);
                let mut clear = distance_to_boundary(p, &c.lot_poly) - r;
                if let Some(plan) = plan {
                    for path in &plan.paths {
                        for s in path.windows(2) {
                            clear = clear.min(nd_sim::geom::project_on_segment(w, s[0], s[1]).1.distance(w) - r - 2.0);
                        }
                    }
                    for f in &plan.features {
                        clear = clear.min(f.pos.distance(w) - f.radius - r - 1.5);
                    }
                    for (b, _) in &plan.benches {
                        clear = clear.min(b.distance(w) - r - 1.0);
                    }
                }
                for (q, qr) in taken {
                    clear = clear.min(q.distance(p) - qr - r - 2.0);
                }
                if clear >= 0.0 {
                    cands.push((clear, p));
                }
            }
            u += step;
        }
        v += step;
    }
    // Spread out: the clearest first, each next one clear of those before.
    cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.x.total_cmp(&b.1.x)).then(a.1.y.total_cmp(&b.1.y)));
    let mut out: Vec<Vec2> = Vec::new();
    for (_, p) in cands {
        if out.iter().all(|q| q.distance(p) >= r * 2.0 + 2.0) {
            out.push(p);
            if out.len() >= want {
                break;
            }
        }
    }
    out
}

/// [r41-civic] Where the way in from the street is and the way it points:
/// the start of the plan's path (each starts at an entrance: a gate on the
/// street or a gap to the next park lot) nearest the lot's front, heading
/// straight in from the front. The first path and its first leg were taken
/// before: a zoo's first path is its loop, which leaves the gate along the
/// fence, so the arch stood across the fence line and never found room.
fn street_gate(c: &Ctx, plan: &ParkLayout) -> Option<(Vec2, Vec2)> {
    let front = c.front_face(&c.lot_poly);
    let off = |p: Vec2| (c.frame.to_local(p) - front.mid()).dot(front.out).abs() + 0.01 * (c.frame.to_local(p) - front.mid()).dot(front.tangent).abs();
    let at = plan.paths.iter().filter_map(|p| p.first().copied()).min_by(|a, b| off(*a).total_cmp(&off(*b)))?;
    let inward = c.frame.dir3(-front.out);
    Some((at, Vec2::new(inward.x, inward.z).normalize_or_zero()))
}

/// [`gate_arch`] on the lot: narrowed until both pylons stand on it, left
/// out when not even a narrow one fits.
#[allow(clippy::too_many_arguments)]
fn gate_arch_in(g: &mut Geometry, c: &Ctx, at: Vec2, along: Vec2, span: f32, h: f32, pillar: [f32; 3], neon: [f32; 3], name: &str) {
    let side = along.perp();
    // [r41-civic] Stepped in along the way in until it stands on the lot:
    // a park's path starts at the street, past the lot's edge, so the gate
    // 1.5 m along it found no room and was never drawn (the zoo's).
    for step in 0..24 {
        let at = at + along * (step as f32 * 0.5);
        let mut s = span;
        while s >= 3.0 {
            let ok = [-1.0f32, 1.0].iter().all(|k| {
                let p = c.frame.to_local(at + side * (s * 0.5 + 0.8) * *k);
                fits(c, p, 0.8, 0.3)
            }) && fits(c, c.frame.to_local(at), 0.6, 0.3);
            if ok {
                gate_arch(g, at, along, s, h, pillar, neon);
                // [r41-civic] The name in raised letters on the painted
                // board, both ways (mid); after dark they stand dark on
                // the lit face.
                let l = |p: Vec2| c.frame.to_local(p);
                let ink = mul(neon, 0.22 / neon.iter().cloned().fold(1.0, f32::max));
                for k in [1.0f32, -1.0] {
                    let o = along * 0.3 * k;
                    let out = l(at + o + along * k) - l(at + o);
                    let face = Face::new(l(at + o - side * s * 0.4), l(at + o + side * s * 0.4), out);
                    kit::lettering(g, c, &face, 0.0, h - 0.6, 0.02, s * 0.6, 0.5, name, ink, false);
                }
                return;
            }
            s *= 0.8;
        }
    }
}

/// A gateway arch over a way in: two pylons and a lit sign across.
fn gate_arch(g: &mut Geometry, at: Vec2, along: Vec2, span: f32, h: f32, pillar: [f32; 3], neon: [f32; 3]) {
    let side = along.perp();
    for s in [-1.0f32, 1.0] {
        let p = at + side * (span * 0.5) * s;
        g.part(Stone).boxed(Vec3::new(p.x, h * 0.5, p.y), Vec3::new(1.1, h, 1.1), side.to_angle(), rgba(pillar));
        g.part(Glow).boxed(Vec3::new(p.x, h + 0.25, p.y), Vec3::new(1.2, 0.2, 1.2), side.to_angle(), rgba(neon));
        // [r41-civic] The pylon in stone courses over a plinth, under a
        // capping (mid): it read as a painted post.
        g.lod(crate::surface::Lod::Mid, |g| {
            g.part(Stone).boxed(Vec3::new(p.x, 0.4, p.y), Vec3::new(1.45, 0.8, 1.45), side.to_angle(), rgba(mul(pillar, 0.88)));
            g.part(Stone).boxed(Vec3::new(p.x, 0.86, p.y), Vec3::new(1.38, 0.12, 1.38), side.to_angle(), rgba(mul(pillar, 1.05)));
            g.part(Stone).boxed(Vec3::new(p.x, h + 0.08, p.y), Vec3::new(1.32, 0.16, 1.32), side.to_angle(), rgba(mul(pillar, 1.06)));
            let mut y = 1.5;
            while y < h - 0.4 {
                g.part(Matte).boxed(Vec3::new(p.x, y, p.y), Vec3::new(1.126, 0.04, 1.126), side.to_angle(), rgba(mul(pillar, 0.6)));
                y += 0.65;
            }
        });
    }
    let yaw = side.to_angle();
    g.part(Matte).boxed(Vec3::new(at.x, h - 0.6, at.y), Vec3::new(span + 1.2, 1.4, 0.5), yaw, rgba(DARK));
    // [r41-civic] By day a painted board (the neon's color on cream) in a
    // thin neon tube outline; the whole face lights only after dark. A Glow
    // face lit all day read as a flat colored board from the street.
    let board = mix(mul(neon, 1.0 / neon.iter().cloned().fold(1.0, f32::max)), [0.86, 0.82, 0.74], 0.5);
    for face in [1.0f32, -1.0] {
        let o = along * 0.265 * face;
        let c0 = Vec3::new(at.x + o.x, h - 0.6, at.y + o.y);
        g.part(Matte).boxed(c0, Vec3::new(span * 0.85, 0.8, 0.02), yaw, rgba(board));
        let o2 = along * 0.285 * face;
        let tube = |g: &mut Geometry, dx: f32, dy: f32, sx: f32, sy: f32| {
            let p = Vec3::new(at.x + o2.x, h - 0.6 + dy, at.y + o2.y) + Vec3::new(side.x, 0.0, side.y) * dx;
            g.part(Glow).boxed(p, Vec3::new(sx, sy, 0.03), yaw, rgba(neon));
        };
        let (w, hh) = (span * 0.85, 0.8);
        tube(g, 0.0, hh * 0.5 - 0.03, w, 0.05);
        tube(g, 0.0, -hh * 0.5 + 0.03, w, 0.05);
        tube(g, -w * 0.5 + 0.03, 0.0, 0.05, hh);
        tube(g, w * 0.5 - 0.03, 0.0, 0.05, hh);
        let from = g.get(Glow).positions.len();
        let o3 = along * 0.29 * face;
        g.part(Glow).boxed(Vec3::new(at.x + o3.x, h - 0.6, at.y + o3.y), Vec3::new(w - 0.12, hh - 0.12, 0.01), yaw, rgba(neon));
        mark_glow(g, from, NIGHT_MARK);
    }
}

/// A big ferris wheel standing at `at` (world) in the plane along `dir`,
/// its hub `r + 2` up, its rim and spokes outlined in neon.
fn ferris_wheel(g: &mut Geometry, pal: &Palette, at: Vec2, y0: f32, dir: Vec2, r: f32) {
    let n = dir.perp();
    let n3 = Vec3::new(n.x, 0.0, n.y);
    let hub = Vec3::new(at.x, y0 + r + 2.0, at.y);
    let steel = mul(pal.steel, 1.1);
    for side in [-1.0f32, 1.0] {
        for along in [-0.42f32, 0.42] {
            let foot = at + n * side * (r * 0.18 + 1.2) + dir * r * along;
            g.part(Metal).beam(Vec3::new(foot.x, y0, foot.y), hub + n3 * side * 1.0, 0.35, rgba(steel));
        }
    }
    g.part(Metal).tube(hub - n3 * 1.4, hub + n3 * 1.4, 0.5, 10, rgba(steel));
    let spokes = 24;
    let rim: Vec<Vec3> = (0..spokes)
        .map(|k| {
            let a = k as f32 / spokes as f32 * TAU;
            hub + Vec3::new(dir.x * a.cos() * r, a.sin() * r, dir.y * a.cos() * r)
        })
        .collect();
    let colors = [NEON_PINK, NEON_CYAN, NEON_AMBER, NEON_VIOLET];
    for k in 0..spokes {
        let (a, b) = (rim[k], rim[(k + 1) % spokes]);
        for side in [-0.8f32, 0.8] {
            let o = n3 * side;
            g.part(Metal).tube(a + o, b + o, 0.12, 5, rgba(steel));
            g.part(Glow).tube(a + o * 1.1, b + o * 1.1, 0.07, 4, rgba(colors[(k / 6) % 4]));
            g.part(Metal).tube(hub + o, a + o, 0.07, 4, rgba(mul(steel, 0.9)));
        }
        if k % 2 == 0 {
            g.part(Glow).tube(hub, a, 0.05, 3, rgba(mul(colors[k % 4], 0.7)));
        }
        let gp = a - Vec3::Y * 1.1;
        g.part(Matte).boxed(gp, Vec3::new(1.6, 1.4, 1.3), dir.to_angle(), rgba(pal.awning(k)));
        g.part(Glow).boxed(gp + Vec3::Y * 0.2, Vec3::new(1.2, 0.5, 1.35), dir.to_angle(), rgba(mul(pal.window_warm, 1.2)));
    }
}

/// A carousel: a striped drum, a coned roof and a lit crown (world).
fn carousel(g: &mut Geometry, pal: &Palette, at: Vec2, y0: f32, r: f32) {
    g.part(Wood).cylinder_capped(at, r, r, y0, y0 + 0.4, 20, false, true, rgba(pal.wood));
    for k in 0..10 {
        let a = k as f32 / 10.0 * TAU;
        let p = at + Vec2::from_angle(a) * r * 0.85;
        g.part(Metal).cylinder(p, 0.08, 0.08, y0 + 0.4, y0 + 3.2, 5, rgba(SILVER));
        g.part(Matte).boxed(Vec3::new(p.x, y0 + 1.3, p.y), Vec3::new(1.0, 0.7, 0.35), a + FRAC_PI_2, rgba(pal.awning(k)));
    }
    g.part(Tarp).cylinder_capped(at, r * 1.05, 0.3, y0 + 3.2, y0 + 5.0, 20, true, false, rgba(pal.awning(3)));
    g.part(Glow).tube(Vec3::new(at.x, y0 + 3.2, at.y) + Vec3::X * 0.0, Vec3::new(at.x, y0 + 5.4, at.y), 0.18, 6, rgba(NEON_AMBER));
    let ring: Vec<Vec3> = (0..20).map(|k| { let p = at + Vec2::from_angle(k as f32 / 20.0 * TAU) * r * 1.05; Vec3::new(p.x, y0 + 3.2, p.y) }).collect();
    for k in 0..20 {
        g.part(Glow).tube(ring[k], ring[(k + 1) % 20], 0.06, 3, rgba(NEON_PINK));
    }
}

/// A food stand: a hut, a striped awning, a lit sign (world).
fn food_stand(g: &mut Geometry, pal: &Palette, at: Vec2, y0: f32, facing: Vec2, k: usize) {
    let yaw = facing.perp().to_angle();
    g.part(Panel).boxed(Vec3::new(at.x, y0 + 1.3, at.y), Vec3::new(3.2, 2.6, 2.4), yaw, rgba(mul(pal.panel(k), 0.95)));
    let front = at + facing * 1.5;
    g.part(Tarp).boxed(Vec3::new(front.x, y0 + 2.5, front.y), Vec3::new(3.6, 0.12, 1.4), yaw, rgba(pal.awning(k)));
    g.part(Glow).boxed(Vec3::new(at.x, y0 + 3.0, at.y) + Vec3::new(facing.x, 0.0, facing.y) * 1.22, Vec3::new(2.6, 0.55, 0.05), yaw, rgba([NEON_PINK, NEON_CYAN, NEON_AMBER, NEON_GREEN][k % 4]));
    g.part(Glow).boxed(Vec3::new(front.x, y0 + 1.15, front.y), Vec3::new(2.6, 0.08, 0.05), yaw, rgba(WARM));
}

// ── museums ──────────────────────────────────────────────────────────────────

/// An art museum: white galleries at the back, a stepped spiral drum
/// ringed in neon at the front corner, a sculpture court on the forecourt
/// and an LED art wall.
pub fn art_museum(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mul(pal.paving, 1.15));
    let hall = share_rect(c, 0.58, 0.66, 0.36, 0.28);
    // [r31-island] (PT31-3) Galleries 13 m on the old small site, up to
    // 24 m on a real one (a gallery wing of a city museum 18-30 m).
    let h = grand_h(c, 13.0, 0.4, 24.0);
    block(g, c, Stone, &hall, 0.0, h, WHITE_STONE);
    let glass = pick(rng, &pal.glass);
    // [r41-civic] The galleries' band of glass set deep in the stone under
    // its lintel (but where the LED wall hangs).
    let led = c.faces(&hall).into_iter().filter(|fc| fc.out.x.abs() > 0.7 && fc.len > 8.0).max_by(|a, b| a.len.total_cmp(&b.len)).map(|fc| fc.mid());
    for face in c.faces(&hall) {
        if face.len < 4.0 {
            continue;
        }
        face.decal(g, f, Glass, 0.0, h * 0.55, 0.06, face.len * 0.88, 2.4, glass);
        face.decal(g, f, Glow, 0.0, h - 0.9, 0.07, face.len * 0.96, 0.22, NEON_PINK);
        if led.is_none_or(|m| m.distance(face.mid()) > 0.1) {
            kit::deep_opening(g, c, &face, 0.0, h * 0.55, face.len * 0.88, 2.4, 0.15, mul(WHITE_STONE, 0.9), kit::Wall::new(Stone, WHITE_STONE), false);
        }
    }
    parapet(g, c, &hall, h, 0.9, 0.3, Stone, mul(WHITE_STONE, 0.95));
    // [r41-civic] What reads from a few blocks: the stone galleries float
    // over a glazed ground storey (dark glass in bronze mullions every 2 m
    // under a deep stone soffit band), and a cornice 45 cm proud under the
    // parapet throws its shadow line; the stone is laid in big panels with
    // their joints (mid). The doors' bay and the LED wall's face keep
    // their stone.
    let front_mid = c.front_face(&hall).mid();
    let entry_w = (6.0f32).min(c.front_face(&hall).len * 0.5);
    for face in c.faces(&hall) {
        if face.len < 6.0 || c.reach_out(&face) < -0.25 {
            continue;
        }
        let is_led = led.is_some_and(|m| m.distance(face.mid()) < 0.1);
        g.lod(crate::surface::Lod::Mid, |g| {
            face.bx(g, f, Stone, 0.0, h - 0.3, 0.2, Vec3::new(face.len + 0.9, 0.5, 0.45), mul(WHITE_STONE, 0.92));
            if !is_led {
                let gl = 3.6f32;
                let skip = if face.mid().distance(front_mid) < 0.1 { entry_w * 0.5 + 0.6 } else { 0.0 };
                for (a, b) in [(-face.len * 0.5 + 0.6, -skip), (skip, face.len * 0.5 - 0.6)] {
                    let (a, b) = if skip == 0.0 { (-face.len * 0.5 + 0.6, face.len * 0.5 - 0.6) } else { (a, b) };
                    if b - a < 2.0 {
                        continue;
                    }
                    let mid_t = (a + b) * 0.5;
                    face.decal(g, f, Glass, mid_t, 0.3 + gl * 0.5, 0.05, b - a, gl, mul(c.palette.glass_dark, 0.9));
                    let n = ((b - a) / 2.0).round().max(1.0) as i32;
                    for k in 0..=n {
                        let t = a + (b - a) * k as f32 / n as f32;
                        face.bx(g, f, Metal, t, 0.3 + gl * 0.5, 0.08, Vec3::new(0.1, gl, 0.12), [0.32, 0.26, 0.18]);
                    }
                    face.bx(g, f, Stone, mid_t, 0.3 + gl + 0.25, 0.15, Vec3::new(b - a + 0.2, 0.5, 0.3), mul(WHITE_STONE, 0.86));
                    if skip == 0.0 {
                        break;
                    }
                }
                // The stone panels' joints over the glass: 3 m wide, 1.5 m tall.
                let cols = ((face.len / 3.0).round() as i32).max(1);
                for j in 1..cols {
                    face.decal(g, f, Matte, -face.len * 0.5 + face.len * j as f32 / cols as f32, (4.4 + h - 0.6) * 0.5, kit::JOINT, 0.05, h - 0.6 - 4.4, mul(WHITE_STONE, 0.6));
                }
            }
        });
    }
    // Roof lanterns: the galleries' daylight.
    let ac = poly_center(&hall);
    for k in -1..=1 {
        let p = ac + Vec2::new(k as f32 * 5.0, 0.0);
        if point_in_polygon_local(&hall, p) {
            f.bx(g, Glass, p.x, h + 0.9, p.y, Vec3::new(3.6, 1.8, 3.6), glass);
            f.bx(g, Glow, p.x, h + 0.2, p.y, Vec3::new(3.0, 0.3, 3.0), mul(WARM, 0.6));
        }
    }
    let front = c.front_face(&hall);
    entrance(g, c, rng, &front, 0.0, (6.0f32).min(front.len * 0.5), 5.0);
    if front.len > 16.0 {
        for (k, t) in [-0.34f32, 0.34].iter().enumerate() {
            // [r41-civic] Hung over the glazed ground storey (it ran down
            // over the glass).
            let (b0, b1) = (4.7f32, h * 0.87);
            front.decal(g, f, Matte, t * front.len, (b0 + b1) * 0.5, 0.09, 2.4, b1 - b0, pal.awning(k * 2 + 1));
        }
        marquee(g, c, rng, &front, 0.0, 7.4, (front.len * 0.4).min(14.0), 1.2, NEON_PINK);
    }
    // The spiral drum, widening as it rises, each tier lipped in neon.
    let dc = share_pt(c, 0.24, 0.34);
    if let Some(r0) = fit_radius(c, dc, (inradius(&c.poly) * 0.42).clamp(4.0, 11.0), 3.5) {
        let r0 = r0 / 1.2;
        let tiers = 4;
        for k in 0..tiers {
            let y0 = k as f32 * 4.2;
            let r = r0 * (0.85 + 0.12 * k as f32);
            g.part(Plaster).cylinder_capped(wv(c, dc), r * 0.97, r, y0, y0 + 3.4, 32, false, false, rgba(WHITE_STONE));
            g.part(Glass).cylinder_capped(wv(c, dc), r * 0.94, r * 0.94, y0 + 3.4, y0 + 4.2, 32, false, false, rgba(glass));
            neon_ring(g, c, dc, r + 0.05, y0 + 3.45, if k % 2 == 0 { NEON_CYAN } else { NEON_PINK });
        }
        let top = tiers as f32 * 4.2;
        g.part(Plaster).cylinder_capped(wv(c, dc), r0 * 1.2, r0 * 1.2, top - 0.01, top, 32, false, true, rgba(mul(WHITE_STONE, 0.9)));
        dome(g, c, dc, r0 * 0.5, top, Glass, glass);
    }
    // The sculpture court: a lit ring, stacked turned cubes, a red spike.
    let court = [share_pt(c, 0.52, 0.12), share_pt(c, 0.7, 0.18), share_pt(c, 0.88, 0.12)];
    for (k, p) in court.iter().enumerate() {
        if !fits(c, *p, 2.2, 0.5) {
            continue;
        }
        let wp = wv(c, *p);
        match k {
            0 => {
                let ring: Vec<Vec3> = (0..20).map(|i| { let a = i as f32 / 20.0 * TAU; Vec3::new(wp.x + a.cos() * 2.0 * f.along.x, 2.6 + a.sin() * 2.0, wp.y + a.cos() * 2.0 * f.along.y) }).collect();
                for i in 0..20 {
                    g.part(Metal).tube(ring[i], ring[(i + 1) % 20], 0.22, 6, rgba(SILVER));
                    g.part(Glow).tube(ring[i] + Vec3::Y * 0.0, ring[(i + 1) % 20], 0.08, 3, rgba(NEON_VIOLET));
                }
            }
            1 => {
                for s in 0..4 {
                    let size = 1.6 - s as f32 * 0.3;
                    f.bx_yaw(g, Matte, p.x, 0.8 + s as f32 * 1.4, p.y, Vec3::splat(size), pal.awning(s), s as f32 * 0.4);
                }
            }
            _ => {
                g.part(Matte).cylinder(wp, 0.9, 0.05, 0.0, 7.0, 6, rgba([0.75, 0.08, 0.1]));
                g.part(Glow).cylinder(wp, 1.0, 1.0, 0.02, 0.1, 12, rgba(NEON_RED));
            }
        }
    }
    // An LED art wall on a side of the galleries.
    if let Some(side) = c.faces(&hall).into_iter().filter(|fc| fc.out.x.abs() > 0.7 && fc.len > 8.0).max_by(|a, b| a.len.total_cmp(&b.len)) {
        led_screen(g, c, rng, &side, 0.0, h * 0.52, (side.len * 0.6).min(16.0), h * 0.5);
    }
    let clear = |p: Vec2| distance_to_boundary(p, &hall) > 3.0 && !point_in_polygon_local(&hall, p) && p.distance(dc) > 14.0;
    edge_trees(g, c, rng, 9.0, &clear);
    front_lamps(g, c, 4);
    // [r41-civic] Its name stone, front furniture, the halls' weather and
    // plant, banners down the side, a queue at the doors.
    visitor_grain(g, c, Some(Hall { poly: &hall, top: h, flat: true, y0: 0.0, wall: kit::Wall::new(Stone, WHITE_STONE), glazed_front: false }), Some(front.at(0.0, 3.0)), "ART MUSEUM", NEON_PINK, 0xA70);
    if let Some(side) = c.faces(&hall).into_iter().filter(|fc| !fc.is_front && fc.len > 10.0).min_by(|a, b| a.out.y.total_cmp(&b.out.y)) {
        kit::banners(g, c, &side, 0.0, h - 1.6, (h * 0.45).min(7.0), 3, 2.4, &[[0.55, 0.06, 0.12], [0.05, 0.12, 0.3], [0.85, 0.75, 0.2]], 0xA71);
    }
    queue_lines(g, c, &front, -5.5, 2.4, 5.0, [0.55, 0.06, 0.12]);
}

fn point_in_polygon_local(poly: &[Vec2], p: Vec2) -> bool {
    nd_sim::zoning::point_in_polygon(p, poly)
}

/// [r31-island] (PT31-3) A grand building's height on its site: `base` on
/// the small site it was drawn for before (an old one keeps its look),
/// growing with the site (`per_m` of its inradius) to the real building's
/// `max` on a site of the real size (`docs/scale/buildings.md`).
fn grand_h(c: &Ctx, base: f32, per_m: f32, max: f32) -> f32 {
    (inradius(&c.poly) * per_m).clamp(base, max.max(base))
}

/// A natural history and science museum: a long hall under a glass
/// barrel vault, a planetarium dome ringed in neon, a sauropod skeleton
/// on the forecourt and a rocket at the corner.
pub fn science_museum(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mul(pal.paving, 1.05));
    let hall = share_rect(c, 0.4, 0.66, 0.3, 0.26);
    // [r31-island] (PT31-3) Up to 20 m under the vault on a real site.
    let h = grand_h(c, 9.0, 0.32, 20.0);
    let panel = mix(pick(rng, &pal.panel), [0.85, 0.83, 0.78], 0.6);
    extrude(g, f, Panel, &hall, 0.0, h, panel);
    // [r41-civic] Ribbons of glass set deep in the cladding down the sides.
    for face in c.faces(&hall) {
        if !face.is_front && face.len > 8.0 {
            kit::deep_band(g, c, rng, &face, h * 0.42, face.len * 0.8, (h * 0.22).clamp(1.8, 3.2), kit::Wall::new(Panel, panel));
        }
    }
    let (hlo, hhi) = bounds(&hall);
    // The vault along the hall's long side.
    let long_u = hhi.x - hlo.x >= hhi.y - hlo.y;
    let (len, span) = if long_u { (hhi.x - hlo.x, hhi.y - hlo.y) } else { (hhi.y - hlo.y, hhi.x - hlo.x) };
    let mid = (hlo + hhi) * 0.5;
    let along = if long_u { Vec2::X } else { Vec2::Y };
    let across = along.perp();
    let ribs = ((len / 4.0).ceil() as usize).max(2);
    let arc = |t: f32, a: f32| -> Vec3 {
        let p = mid + along * (t - 0.5) * len + across * (a.cos() * span * 0.5);
        w3(c, p, h + a.sin() * span * 0.42)
    };
    let steps = 10;
    for i in 0..ribs {
        let (t0, t1) = (i as f32 / ribs as f32, (i + 1) as f32 / ribs as f32);
        for j in 0..steps {
            let (a0, a1) = (j as f32 / steps as f32 * PI, (j + 1) as f32 / steps as f32 * PI);
            let up = Vec3::Y;
            g.part(Glass).quad_facing([arc(t0, a0), arc(t1, a0), arc(t1, a1), arc(t0, a1)], up + (arc(t0, a0) - w3(c, mid, h)).normalize_or_zero(), rgba(pick(rng, &pal.glass)));
        }
    }
    for i in 0..=ribs {
        let t = i as f32 / ribs as f32;
        for j in 0..steps {
            let (a0, a1) = (j as f32 / steps as f32 * PI, (j + 1) as f32 / steps as f32 * PI);
            g.part(Metal).tube(arc(t, a0), arc(t, a1), 0.12, 4, rgba(SILVER));
        }
    }
    // [r41-civic] The vault's ends glazed, with steel mullions (mid): the
    // walls stopped at the springing and the sky showed under the end ribs.
    // (No draw from `rng` here: it would change everything drawn after.)
    let end_glass = rgba(pal.glass.first().copied().unwrap_or(pal.glass_dark));
    for (t, s) in [(0.0f32, -1.0f32), (1.0, 1.0)] {
        let out = f.dir3(along * s);
        let base = w3(c, mid + along * (t - 0.5) * len, h);
        for j in 0..steps {
            let (a0, a1) = (j as f32 / steps as f32 * PI, (j + 1) as f32 / steps as f32 * PI);
            g.part(Glass).tri_facing(base, arc(t, a0), arc(t, a1), out, end_glass);
        }
        g.lod(crate::surface::Lod::Mid, |g| {
            for x in [-0.3f32, 0.0, 0.3] {
                let top = span * 0.42 * (1.0 - 4.0 * x * x).max(0.0).sqrt();
                let p = mid + along * ((t - 0.5) * len + s * 0.08) + across * (x * span);
                g.part(Metal).tube(w3(c, p, h), w3(c, p, h + top - 0.1), 0.07, 4, rgba(SILVER));
            }
        });
    }
    // Lit spine along the crown of the vault.
    g.part(Glow).tube(arc(0.0, FRAC_PI_2) + Vec3::Y * 0.15, arc(1.0, FRAC_PI_2) + Vec3::Y * 0.15, 0.1, 4, rgba(NEON_CYAN));
    let front = c.front_face(&hall);
    entrance(g, c, rng, &front, 0.0, (7.0f32).min(front.len * 0.5), 5.0);
    if front.len > 12.0 {
        marquee(g, c, rng, &front, 0.0, 6.8, (front.len * 0.55).min(18.0), 1.1, NEON_GREEN);
    }
    // [r41-civic] The front's upper wall glazed over the marquee in a grid
    // of steel mullions and transoms, set deep between solid end bays with
    // their panel seams (mid): from a few blocks the front was one white
    // sheet under the vault.
    let (y0, y1) = (8.0f32, h - 0.9);
    if y1 - y0 >= 1.6 && front.len > 12.0 && c.reach_out(&front) > -0.25 {
        let gw = front.len * 0.64;
        front.glaze(g, c, 0.0, (y0 + y1) * 0.5, crate::depth::PANE, gw, y1 - y0, Pane::Dark);
        kit::deep_opening(g, c, &front, 0.0, (y0 + y1) * 0.5, gw, y1 - y0, 0.2, SILVER, kit::Wall::new(Panel, panel), true);
        g.lod(crate::surface::Lod::Mid, |g| {
            let n = ((gw / 1.6).round() as i32).max(2);
            for k in 1..n {
                front.decal(g, f, Metal, -gw * 0.5 + gw * k as f32 / n as f32, (y0 + y1) * 0.5, 0.075, 0.09, y1 - y0, mul(SILVER, 0.7));
            }
            let mut y = y0 + 1.6;
            while y < y1 - 0.4 {
                front.decal(g, f, Metal, 0.0, y, 0.0755, gw, 0.09, mul(SILVER, 0.7));
                y += 1.6;
            }
        });
    }
    // The planetarium.
    let pc = share_pt(c, 0.78, 0.42);
    if let Some(r) = fit_radius(c, pc, (inradius(&c.poly) * 0.4).clamp(5.0, 11.0), 4.0) {
        g.part(Concrete).cylinder_capped(wv(c, pc), r, r, 0.0, 5.0, 32, false, false, rgba(mul(pal.concrete(1), 1.1)));
        dome(g, c, pc, r * 1.02, 5.0, Metal, SILVER);
        neon_ring(g, c, pc, r * 1.04, 5.05, NEON_VIOLET);
        // Stars on the drum.
        for k in 0..12 {
            let a = k as f32 / 12.0 * TAU + 0.13;
            let q = pc + Vec2::from_angle(a) * (r + 0.05);
            let y = 1.5 + (k * 7 % 5) as f32 * 0.6;
            g.part(Glow).boxed(w3(c, q, y), Vec3::splat(0.22), 0.0, rgba([1.8, 1.8, 2.4]));
        }
    }
    // A sauropod skeleton on the forecourt, spot-lit.
    let sk = share_pt(c, 0.36, 0.17);
    if fits(c, sk, 7.0, 0.5) {
        let dir = f.along;
        let side = dir.perp();
        let at = wv(c, sk);
        let bone = rgba(BONE);
        let spine: Vec<Vec3> = (0..=16)
            .map(|k| {
                let t = k as f32 / 16.0;
                let x = (t - 0.5) * 13.0;
                // Tail low behind, the back high, the neck rising ahead.
                let y = if t < 0.35 { 1.2 + t / 0.35 * 2.6 } else if t < 0.6 { 3.8 } else { 3.8 + (t - 0.6) / 0.4 * 4.2 };
                Vec3::new(at.x + dir.x * x, y, at.y + dir.y * x)
            })
            .collect();
        for k in 0..16 {
            g.part(Matte).tube(spine[k], spine[k + 1], 0.22 - k as f32 * 0.006, 5, bone);
        }
        for k in 6..10 {
            let p = spine[k];
            for s in [-1.0f32, 1.0] {
                let rib = p + Vec3::new(side.x, 0.0, side.y) * s * 0.9 - Vec3::Y * 1.1;
                g.part(Matte).tube(p, rib, 0.07, 3, bone);
            }
        }
        for (k, s) in [(6usize, -1.0f32), (6, 1.0), (10, -1.0), (10, 1.0)] {
            let hip = spine[k] + Vec3::new(side.x, 0.0, side.y) * s * 0.6;
            g.part(Matte).tube(hip, Vec3::new(hip.x, 0.0, hip.z), 0.2, 5, bone);
        }
        g.part(Matte).boxed(spine[16] + Vec3::new(dir.x, 0.0, dir.y) * 0.4, Vec3::new(1.0, 0.5, 0.45), dir.to_angle(), bone);
        g.part(Concrete).boxed(Vec3::new(at.x, 0.1, at.y), Vec3::new(14.5, 0.2, 3.6), dir.to_angle(), rgba(mul(pal.concrete(0), 0.8)));
        for s in [-1.0f32, 1.0] {
            let l = at + side * 2.4 * s;
            g.part(Glow).boxed(Vec3::new(l.x, 0.3, l.y), Vec3::new(0.4, 0.4, 0.4), 0.0, rgba(WARM));
        }
    }
    // A rocket at the corner.
    let rc = share_pt(c, 0.9, 0.12);
    if fits(c, rc, 2.6, 0.4) {
        let at = wv(c, rc);
        g.part(Metal).cylinder_capped(at, 1.3, 1.3, 0.0, 16.0, 16, false, false, rgba(SILVER));
        g.part(Metal).cylinder_capped(at, 1.3, 0.05, 16.0, 20.0, 16, false, false, rgba([0.8, 0.15, 0.12]));
        for k in 0..4 {
            let a = k as f32 * FRAC_PI_2 + 0.3;
            let d = Vec2::from_angle(a);
            let p = at + d * 1.6;
            g.part(Metal).boxed(Vec3::new(p.x, 1.6, p.y), Vec3::new(1.4, 3.2, 0.15), a, rgba([0.8, 0.15, 0.12]));
        }
        for y in [5.0f32, 10.0] {
            g.part(Glow).cylinder(at, 1.33, 1.33, y, y + 0.25, 16, rgba(NEON_CYAN));
        }
        g.part(Glow).cylinder(at, 1.6, 0.6, 0.0, 0.8, 12, rgba(NEON_AMBER));
    }
    front_lamps(g, c, 4);
    // [r41-civic] Its name stone, front furniture, the hall's weather (the
    // vault keeps its roof clear), a rope round the skeleton and its
    // plaque, a queue at the doors.
    visitor_grain(g, c, Some(Hall { poly: &hall, top: h, flat: false, y0: 0.0, wall: kit::Wall::new(Panel, panel), glazed_front: false }), Some(front.at(0.0, 3.0)), "SCIENCE MUSEUM", NEON_GREEN, 0xA72);
    if fits(c, sk, 7.0, 0.5) {
        let along = c.frame.dir3(Vec2::X);
        let (a2, s2) = (Vec2::new(along.x, along.z), Vec2::new(-along.z, along.x));
        let at = wv(c, sk);
        let corners = [at - a2 * 8.0 - s2 * 2.6, at + a2 * 8.0 - s2 * 2.6, at + a2 * 8.0 + s2 * 2.6, at - a2 * 8.0 + s2 * 2.6];
        for k in 0..4 {
            crate::props::stanchions(g, corners[k], corners[(k + 1) % 4], [0.5, 0.05, 0.05]);
        }
        let lp = at - s2 * 3.6;
        g.lod(crate::surface::Lod::Near, |g| {
            g.part(Stone).boxed(Vec3::new(lp.x, 0.5, lp.y), Vec3::new(0.5, 1.0, 0.5), 0.0, rgba(mul(pal.stone, 1.2)));
            g.part(Metal).boxed(Vec3::new(lp.x, 1.05, lp.y), Vec3::new(0.62, 0.04, 0.42), 0.0, rgba(pal.bronze));
        });
    }
    queue_lines(g, c, &front, -6.0, 2.4, 5.0, [0.1, 0.35, 0.2]);
}

/// The city history and design museum: a colonnade under a pediment on a
/// plinth of steps, a clock tower, an old tram on show and the city's old
/// street signs lit on posts.
pub fn history_museum(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mul(pal.paving, 1.0));
    let stone = mix(pal.stone, WHITE_STONE, 0.5);
    let body = share_rect(c, 0.5, 0.62, 0.34, 0.26);
    let steps = 4usize;
    let rise = 0.3;
    plinth(g, c, &body, steps, rise, 0.6, Stone, mul(stone, 0.9));
    let base = steps as f32 * rise;
    // [r31-island] (PT31-3) Up to 24 m (the Natural History Museum's
    // front range is ~25 m to the cornice).
    let h = grand_h(c, 11.0, 0.4, 24.0);
    block(g, c, Stone, &body, base, base + h, stone);
    let front = c.front_face(&body);
    // The colonnade before the front face.
    let cols = ((front.len / 3.6).floor() as i32).clamp(4, 12);
    let col_h = h - 2.0;
    for k in 0..cols {
        let t = (k as f32 + 0.5) / cols as f32 - 0.5;
        let p = front.at(t * front.len * 0.92, 2.2);
        if c.inside_local(p) {
            g.part(Stone).cylinder_capped(wv(c, p), 0.55, 0.48, base, base + col_h, 10, false, false, rgba(mul(stone, 1.05)));
            f.bx(g, Stone, p.x, base + col_h + 0.2, p.y, Vec3::new(1.3, 0.4, 1.3), stone);
        }
    }
    // Architrave and pediment over the columns.
    let reach = 2.8f32.min(c.reach_out(&front) - 0.3).max(0.6);
    front.bx(g, f, Stone, 0.0, base + col_h + 0.9, reach * 0.5, Vec3::new(front.len, 1.0, reach), stone);
    front.decal(g, f, Glow, 0.0, base + col_h + 0.9, reach + 0.02, front.len * 0.9, 0.18, NEON_AMBER);
    let (pa, pb) = (front.at(-front.len * 0.5, reach), front.at(front.len * 0.5, reach));
    let (qa, qb) = (front.at(-front.len * 0.5, -2.0), front.at(front.len * 0.5, -2.0));
    let ytop = base + col_h + 1.4;
    let apex_h = (front.len * 0.16).min(5.0);
    let apex_f = (pa + pb) * 0.5;
    let apex_b = (qa + qb) * 0.5;
    let out3 = Vec3::new(c.frame.dir3(front.out).x, 0.0, c.frame.dir3(front.out).z);
    g.part(Stone).tri_facing(w3(c, pa, ytop), w3(c, pb, ytop), w3(c, apex_f, ytop + apex_h), out3, rgba(mul(stone, 1.05)));
    g.part(Stone).tri_facing(w3(c, pa, ytop), w3(c, pb, ytop), w3(c, apex_f, ytop + apex_h), -out3, rgba(mul(stone, 0.8)));
    for (a, b) in [(pa, qa), (pb, qb)] {
        let roof = [w3(c, a, ytop), w3(c, b, ytop), w3(c, apex_b, ytop + apex_h), w3(c, apex_f, ytop + apex_h)];
        let mid3 = (roof[0] + roof[1]) * 0.5;
        let n = Vec3::Y + (mid3 - w3(c, (apex_f + apex_b) * 0.5, ytop)).normalize_or_zero();
        g.part(Metal).quad_facing(roof, n, rgba(COPPER));
        // [r41-civic] The copper's standing seams, some sheets gone green (mid).
        let roof_n = (roof[1] - roof[0]).cross(roof[3] - roof[0]).normalize_or_zero();
        let roof_n = if roof_n.dot(n) < 0.0 { -roof_n } else { roof_n };
        kit::roof_seams(g, c, roof, roof_n, 0.9, 0.08, mix(COPPER, [0.3, 0.55, 0.45], 0.35), 0xA75 ^ (a.x.to_bits() as u64));
    }
    // Neon along the pediment's rake.
    g.part(Glow).tube(w3(c, pa, ytop + 0.1), w3(c, apex_f, ytop + apex_h + 0.1), 0.08, 4, rgba(NEON_AMBER));
    g.part(Glow).tube(w3(c, apex_f, ytop + apex_h + 0.1), w3(c, pb, ytop + 0.1), 0.08, 4, rgba(NEON_AMBER));
    entrance(g, c, rng, &front, 0.0, (4.0f32).min(front.len * 0.5), 5.5);
    for face in c.faces(&body) {
        if face.len < 6.0 || face.out.y < -0.5 {
            continue;
        }
        let n = (face.len / 5.0).floor() as i32;
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32 - 0.5;
            face.glaze(g, c, t * face.len, base + h * 0.55, 0.06, 1.6, 3.8, Pane::Lit(mul(WARM, 0.5)));
            // [r41-civic] Set deep in the stone under a lintel and keystone.
            kit::deep_opening(g, c, &face, t * face.len, base + h * 0.55, 1.6, 3.8, 0.22, mul(stone, 0.9), kit::Wall::new(Stone, stone), false);
        }
    }
    // The clock tower at the back corner.
    let tc = share_pt(c, 0.84, 0.74);
    if fits(c, tc, 3.0, 0.5) {
        let th = h + 12.0;
        f.bx(g, Stone, tc.x, th * 0.5, tc.y, Vec3::new(4.4, th, 4.4), mul(stone, 0.95));
        for face in c.faces(&rect(tc.x, tc.y, 2.2, 2.2)) {
            face.decal(g, f, Glow, 0.0, th - 2.6, 0.05, 2.6, 2.6, [1.9, 1.7, 1.2]);
            face.decal(g, f, Matte, 0.0, th - 2.2, 0.08, 0.15, 1.1, DARK);
        }
        let top = wv(c, tc);
        g.part(Metal).cylinder_capped(top, 3.0, 0.1, th, th + 4.0, 4, true, false, rgba(COPPER));
    }
    // An old tram on a length of track, and the city's old signs.
    let tram = share_pt(c, 0.3, 0.16);
    if fits(c, tram, 5.5, 0.3) {
        let at = wv(c, tram);
        let dir = f.along;
        let yaw = dir.to_angle();
        for s in [-0.75f32, 0.75] {
            let q = at + dir.perp() * s;
            g.part(Metal).boxed(Vec3::new(q.x, 0.08, q.y), Vec3::new(12.0, 0.12, 0.12), yaw, rgba(SILVER));
        }
        g.part(Panel).boxed(Vec3::new(at.x, 1.9, at.y), Vec3::new(9.0, 2.6, 2.3), yaw, rgba([0.62, 0.12, 0.1]));
        g.part(Panel).boxed(Vec3::new(at.x, 3.35, at.y), Vec3::new(8.6, 0.3, 2.0), yaw, rgba([0.85, 0.8, 0.65]));
        for k in 0..6 {
            let x = -3.5 + k as f32 * 1.4;
            for s in [-1.0f32, 1.0] {
                let q = at + dir * x + dir.perp() * s * 1.17;
                g.part(Glow).boxed(Vec3::new(q.x, 2.2, q.y), Vec3::new(0.9, 0.8, 0.04), yaw, rgba(mul(WARM, 0.8)));
            }
        }
        g.part(Metal).beam(Vec3::new(at.x, 3.5, at.y), Vec3::new(at.x - dir.x * 2.0, 5.2, at.y - dir.y * 2.0), 0.06, rgba(DARK));
    }
    for k in 0..4 {
        let p = share_pt(c, 0.55 + 0.11 * k as f32, 0.08);
        if fits(c, p, 0.8, 0.3) {
            f.bx(g, Metal, p.x, 1.6, p.y, Vec3::new(0.12, 3.2, 0.12), DARK);
            f.bx(g, Glow, p.x, 3.3, p.y, Vec3::new(1.6, 0.5, 0.06), [NEON_CYAN, NEON_PINK, NEON_GREEN, NEON_AMBER][k]);
        }
    }
    let clear = |p: Vec2| !point_in_polygon_local(&body, p) && distance_to_boundary(p, &body) > 4.0 && p.distance(tc) > 6.0 && p.distance(tram) > 8.0;
    edge_trees(g, c, rng, 10.0, &clear);
    front_lamps(g, c, 4);
    // [r41-civic] Its name stone, front furniture, the weather on the
    // stone (streaks under the cornice, pipes on the sides), the plant on
    // the flat roof behind the pediment, banners between the columns.
    visitor_grain(g, c, Some(Hall { poly: &body, top: base + h, flat: false, y0: base, wall: kit::Wall::new(Stone, stone), glazed_front: false }), Some(front.at(0.0, 4.0)), "CITY MUSEUM", NEON_AMBER, 0xA74);
    kit::banners(g, c, &front, 0.0, base + col_h - 0.6, (col_h * 0.5).min(6.0), 2, front.len * 0.5, &[[0.6, 0.1, 0.08], [0.08, 0.2, 0.4]], 0xA75);
}

// ── the pleasure pier ───────────────────────────────────────────────────────

/// The pleasure pier: a lit gateway and ticket booths ashore, and the deck
/// out on piles over the sea (`Ctx::pier`) with food stands, lamps and
/// string lights along it, and on the head a ferris wheel, a coaster, a
/// carousel and an arcade, all neon after dark.
pub fn pier(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pal = c.palette;
    forecourt(g, c, mul(pal.paving, 1.0));
    // The way down to the deck: boards from the street to the shore.
    let gate = c.front_face(&c.lot_poly);
    let gate_at = gate.at(0.0, -3.0);
    if let Some(deck) = c.pier.clone() {
        let pts = [wv(c, gate_at), deck.root];
        g.part(Wood).ground_strip(&pts, 8.0, 0.12, rgba(pal.wood));
        pier_deck(g, c, rng, &deck);
    }
    // The gateway sign over the way in.
    let along = c.frame.dir3(-gate.out);
    gate_arch_in(g, c, wv(c, gate_at), Vec2::new(along.x, along.z), 9.0, 7.0, mul(pal.concrete(0), 1.1), NEON_PINK, "PLEASURE PIER");
    // Ticket booths and lamps either side.
    for s in [-1.0f32, 1.0] {
        let p = gate.at(s * 9.0, -6.0);
        if fits(c, p, 1.6, 0.3) {
            ticket_booth(g, c, &gate, p, pal.awning(if s < 0.0 { 0 } else { 2 }));
        }
    }
    front_lamps(g, c, 5);
    let _ = rng.random::<u32>();
    // [r41-civic] The pier's name stone and the furniture at the gate, a
    // queue at each ticket booth.
    visitor_grain(g, c, None, Some(gate.at(0.0, -3.0)), "PLEASURE PIER", NEON_PINK, 0xA76);
    for s in [-1.0f32, 1.0] {
        let a = gate.at(s * 9.0 - 2.0, -8.6);
        let b = gate.at(s * 9.0 + 2.0, -8.6);
        if fits(c, a, 0.4, 0.3) && fits(c, b, 0.4, 0.3) {
            crate::props::stanchions(g, wv(c, a), wv(c, b), [0.6, 0.1, 0.3]);
        }
    }
}

/// [r41-civic] A seaside ticket booth at `p` facing the street (`gate`'s
/// way out): boarded walls in its color with the boards' lines (mid), the
/// ticket window set deep in a white surround over a counter shelf, a
/// cornice and the lit band on top, a ticket price board by the window.
fn ticket_booth(g: &mut Geometry, c: &Ctx, gate: &Face, p: Vec2, color: [f32; 3]) {
    use crate::surface::Lod;
    let f = &c.frame;
    let bf = Face::new(p - gate.tangent * 1.2 + gate.out * 1.0, p + gate.tangent * 1.2 + gate.out * 1.0, gate.out);
    bf.bx(g, f, Wood, 0.0, 1.3, -1.0, Vec3::new(2.4, 2.6, 2.0), color);
    bf.bx(g, f, Wood, 0.0, 2.72, -1.0, Vec3::new(2.7, 0.24, 2.3), [0.9, 0.9, 0.86]);
    bf.bx(g, f, Glow, 0.0, 2.98, -1.0, Vec3::new(2.6, 0.28, 2.2), NEON_CYAN);
    let white = [0.9, 0.9, 0.86];
    kit::night_pane(g, c, &bf, 0.0, 1.55, 1.4, 0.9, mul(WARM, 0.5), true);
    kit::deep_opening(g, c, &bf, 0.0, 1.55, 1.4, 0.9, 0.14, white, kit::Wall::new(Plaster, white), false);
    g.lod(Lod::Mid, |g| {
        // The boards: dark lines every 15 cm on the front and its plinth.
        let mut y = 0.25;
        while y < 2.55 {
            if !(0.95..2.15).contains(&y) {
                bf.decal(g, f, Matte, 0.0, y, 0.012, 2.36, 0.025, mul(color, 0.6));
            }
            y += 0.15;
        }
        bf.bx(g, f, Wood, 0.0, 0.12, -1.0, Vec3::new(2.5, 0.24, 2.1), mul(color, 0.55));
        // The price board by the window.
        bf.bx(g, f, Wood, 0.95, 1.6, 0.03, Vec3::new(0.36, 0.6, 0.04), [0.08, 0.08, 0.09]);
    });
}

/// The deck on piles, its rails and lamps, the stands and the rides.
fn pier_deck(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, deck: &nd_sim::attractions::PierDeck) {
    let pal = c.palette;
    let y = nd_sim::attractions::PIER_DECK_RISE;
    let drop = c.shore.map_or(2.6, |s| s.drop.max(1.2)) + y;
    let sea = deck.seaward;
    let side = deck.side();
    let outline = deck.outline();
    g.part(Wood).ground_polygon(&outline, y, rgba(mul(pal.wood, 1.05)));
    // The deck's edge, down to the beams.
    let n = outline.len();
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let out = (b - a).perp().normalize_or_zero();
        let out = if (a + b - deck.root - deck.tip).dot(out) < 0.0 { -out } else { out };
        let q = [Vec3::new(a.x, y - 0.9, a.y), Vec3::new(b.x, y - 0.9, b.y), Vec3::new(b.x, y, b.y), Vec3::new(a.x, y, a.y)];
        g.part(Wood).quad_facing(q, Vec3::new(out.x, 0.0, out.y), rgba(mul(pal.wood, 0.7)));
    }
    // Piles in rows across the walk and a grid under the head.
    let len = deck.length();
    let neck = deck.length() - deck.head;
    let mut d = 2.0;
    while d <= len {
        let half = if d >= neck { deck.head * 0.5 - 1.0 } else { deck.width * 0.5 - 0.6 };
        let count = if d >= neck { 5 } else { 2 };
        for k in 0..count {
            let t = if count == 1 { 0.0 } else { k as f32 / (count - 1) as f32 * 2.0 - 1.0 };
            let p = deck.root + sea * d + side * half * t;
            g.part(Wood).cylinder_capped(p, 0.32, 0.32, -drop - 2.0, y - 0.9, 6, false, false, rgba(mul(pal.wood, 0.55)));
        }
        // Cross-bracing under the walk.
        if d < neck {
            let (a, b) = (deck.root + sea * d + side * (deck.width * 0.5 - 0.6), deck.root + sea * d - side * (deck.width * 0.5 - 0.6));
            g.part(Wood).beam(Vec3::new(a.x, y - 0.9, a.y), Vec3::new(b.x, -drop * 0.6, b.y), 0.18, rgba(mul(pal.wood, 0.5)));
        }
        d += 7.0;
    }
    // Rails, lamps and string lights along both sides of the walk.
    let rail = rgba([0.88, 0.88, 0.86]);
    for s in [-1.0f32, 1.0] {
        let a = deck.root + side * s * (deck.width * 0.5 - 0.2) + sea * 3.0;
        let b = deck.root + side * s * (deck.width * 0.5 - 0.2) + sea * neck;
        g.part(Matte).tube(Vec3::new(a.x, y + 1.05, a.y), Vec3::new(b.x, y + 1.05, b.y), 0.05, 4, rail);
        let mut k = 0;
        let mut t = 3.0;
        let mut prev: Option<Vec3> = None;
        while t <= neck {
            let p = deck.root + side * s * (deck.width * 0.5 - 0.2) + sea * t;
            g.part(Matte).boxed(Vec3::new(p.x, y + 0.5, p.y), Vec3::new(0.08, 1.0, 0.08), 0.0, rail);
            if k % 4 == 0 {
                lamp_post_world(g, p - side * s * 0.4, 5.2, pal.street_lamp);
                let top = Vec3::new(p.x, y + 5.0, p.y);
                if let Some(q) = prev {
                    g.part(Matte).wire(q, top, 0.6, 0.02, rgba(DARK));
                    for j in 1..8 {
                        let u = j as f32 / 8.0;
                        let at = q.lerp(top, u) - Vec3::Y * (0.6 * 4.0 * u * (1.0 - u) + 0.1);
                        g.part(Glow).boxed(at, Vec3::splat(0.14), 0.0, rgba([NEON_PINK, NEON_AMBER, NEON_CYAN][j % 3]));
                    }
                }
                prev = Some(top);
            }
            k += 1;
            t += 3.0;
        }
    }
    // Food stands along the walk, alternating sides.
    let mut t = 16.0;
    let mut k = 0usize;
    while t < neck - 10.0 {
        let s = if k % 2 == 0 { 1.0 } else { -1.0 };
        let p = deck.root + sea * t + side * s * (deck.width * 0.5 - 2.4);
        food_stand(g, pal, p, y, -side * s, k + rng.random_range(0..2));
        k += 1;
        t += 17.0;
    }
    // The head: the arcade across its landward end, the wheel and the
    // coaster either side, the carousel out at the end.
    let neck_at = deck.root + sea * neck;
    let arc_c = neck_at + sea * 6.0;
    let yaw = side.to_angle();
    g.part(Panel).boxed(Vec3::new(arc_c.x, y + 3.2, arc_c.y), Vec3::new(deck.head * 0.42, 6.4, 7.0), yaw, rgba(mul(pal.panel(2), 0.8)));
    g.part(Glow).boxed(Vec3::new(arc_c.x, y + 1.6, arc_c.y) - Vec3::new(sea.x, 0.0, sea.y) * 3.52, Vec3::new(deck.head * 0.36, 2.4, 0.04), yaw, rgba(mul(WARM, 0.7)));
    g.part(Glow).boxed(Vec3::new(arc_c.x, y + 5.1, arc_c.y) - Vec3::new(sea.x, 0.0, sea.y) * 3.55, Vec3::new(deck.head * 0.32, 1.2, 0.05), yaw, rgba(NEON_PINK));
    // [r41-civic] The arcade's front as a seaside hall's: pilasters
    // standing proud either side of the lit doors, the doors' deep head and
    // jambs, a cornice, the boards' lines on its sides (mid).
    g.lod(crate::surface::Lod::Mid, |g| {
        let fr = arc_c - sea * 3.5;
        let wall = mul(pal.panel(2), 0.8);
        let trim = [0.88, 0.88, 0.84];
        let open = deck.head * 0.18;
        for sgn in [-1.0f32, 1.0] {
            for k in [0.0f32, 1.0] {
                let q = fr + side * sgn * (open + 0.25 + k * (deck.head * 0.21 - open - 0.4)) - sea * 0.12;
                g.part(Wood).boxed(Vec3::new(q.x, y + 3.2, q.y), Vec3::new(0.5, 6.4, 0.3), yaw, rgba(trim));
            }
        }
        let head = fr - sea * 0.15;
        g.part(Wood).boxed(Vec3::new(head.x, y + 2.95, head.y), Vec3::new(open * 2.0 + 0.4, 0.3, 0.36), yaw, rgba(trim));
        g.part(Wood).boxed(Vec3::new(head.x, y + 6.1, head.y), Vec3::new(deck.head * 0.43 + 0.3, 0.35, 0.5), yaw, rgba(trim));
        for sgn in [-1.0f32, 1.0] {
            let sd = arc_c + side * sgn * (deck.head * 0.21 + 0.012);
            let mut yy = y + 0.3;
            while yy < y + 6.0 {
                g.part(Matte).boxed(Vec3::new(sd.x, yy, sd.y), Vec3::new(0.01, 0.03, 6.9), yaw, rgba(mul(wall, 0.6)));
                yy += 0.3;
            }
        }
    });
    // A lit cornice round the arcade's roof.
    for s in [-1.0f32, 1.0] {
        let e = arc_c + sea * 3.55 * s;
        g.part(Glow).boxed(Vec3::new(e.x, y + 6.5, e.y), Vec3::new(deck.head * 0.43, 0.15, 0.12), yaw, rgba(NEON_CYAN));
        let e = arc_c + side * (deck.head * 0.215) * s;
        g.part(Glow).boxed(Vec3::new(e.x, y + 6.5, e.y), Vec3::new(0.12, 0.15, 7.1), yaw, rgba(NEON_CYAN));
    }
    let wheel_at = deck.head_centre() + side * (deck.head * 0.22) + sea * 3.0;
    ferris_wheel(g, pal, wheel_at, y, sea, (deck.head * 0.3).min(13.0));
    coaster(g, deck.head_centre() - side * (deck.head * 0.24) + sea * 2.0, y, sea, deck.head * 0.22, deck.head * 0.34);
    carousel(g, pal, deck.tip - sea * 5.5 - side * 1.0, y, 3.4);
}

/// A little coaster: a closed loop of track that dips and climbs over its
/// supports, lit along its rails (world).
fn coaster(g: &mut Geometry, at: Vec2, y0: f32, dir: Vec2, rw: f32, rl: f32) {
    let side = dir.perp();
    let n = 40;
    let pts: Vec<Vec3> = (0..n)
        .map(|k| {
            let a = k as f32 / n as f32 * TAU;
            let p = at + dir * (a.cos() * rl * 0.5) + side * (a.sin() * rw * 0.5);
            let h = 4.0 + 3.0 * (2.0 * a).sin() + 2.5 * (a + 1.0).cos();
            Vec3::new(p.x, y0 + h.max(1.2), p.y)
        })
        .collect();
    for k in 0..n {
        let (a, b) = (pts[k], pts[(k + 1) % n]);
        g.part(Metal).tube(a, b, 0.14, 4, rgba([0.85, 0.2, 0.18]));
        g.part(Glow).tube(a + Vec3::Y * 0.22, b + Vec3::Y * 0.22, 0.05, 3, rgba(NEON_AMBER));
        if k % 3 == 0 {
            g.part(Metal).tube(Vec3::new(a.x, y0, a.z), a, 0.1, 4, rgba(SILVER));
        }
    }
    // A train of cars on the track.
    for k in 0..4 {
        let p = pts[(k + 5) % n];
        g.part(Matte).boxed(p + Vec3::Y * 0.5, Vec3::new(1.4, 0.7, 1.1), dir.to_angle(), rgba([0.2, 0.3, 0.75]));
    }
}

// ── the grounds people walk ─────────────────────────────────────────────────

/// A grand city park: the park itself (lakes, lawns, a bandstand, rides,
/// fountains, trees, from the sim's plan) and its landmarks: a lit gate
/// at the way in, a glass pavilion, a boathouse on the lake and an
/// obelisk.
pub fn grand_park(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pal = c.palette;
    fill_site(g, c, Foliage, 0.02, mul(pal.foliage, 1.0));
    super::park::draw(g, c, rng);
    let plan = c.park.as_ref();
    let mut taken: Vec<(Vec2, f32)> = Vec::new();
    // The gate where the main path comes in.
    if let Some(path) = plan.and_then(|p| p.paths.iter().find(|p| p.len() >= 2)) {
        let along = (path[1] - path[0]).normalize_or_zero();
        let at = path[0] + along * 2.0;
        gate_arch_in(g, c, at, along, 7.0, 6.0, mul(pal.stone, 1.1), NEON_GREEN, "CITY PARK");
    }
    // A glass pavilion: an octagon of glass under a dome.
    for p in free_spots(c, plan, 7.0, &taken, 1) {
        let w = wv(c, p);
        let glass = pick(rng, &pal.glass);
        g.part(Stone).cylinder_capped(w, 7.4, 7.4, 0.0, 0.5, 8, false, true, rgba(mul(pal.stone, 1.1)));
        g.part(Glass).cylinder_capped(w, 6.0, 6.0, 0.5, 5.0, 8, false, false, rgba(glass));
        for k in 0..8 {
            let q = w + Vec2::from_angle(k as f32 / 8.0 * TAU + PI / 8.0) * 6.05;
            g.part(Metal).cylinder(q, 0.12, 0.12, 0.5, 5.0, 4, rgba([0.9, 0.9, 0.88]));
        }
        dome(g, c, p, 6.0, 5.0, Glass, glass);
        neon_ring(g, c, p, 6.1, 5.0, NEON_GREEN);
        g.part(Glow).boxed(Vec3::new(w.x, 2.6, w.y), Vec3::new(2.0, 0.3, 2.0), 0.0, rgba(WARM));
        taken.push((p, 7.0));
    }
    // A boathouse on the lake's shore.
    if let Some(lake) = plan.and_then(|p| p.features.iter().find(|f| matches!(f.kind, ParkFeature::Lake | ParkFeature::Pond))) {
        let lc = c.frame.to_local(lake.pos);
        for p in free_spots(c, plan, 3.5, &taken, 12) {
            if p.distance(lc) > lake.radius + 9.0 {
                continue;
            }
            let d = (lc - p).normalize_or_zero();
            let yaw = (c.frame.dir3(d).z).atan2(c.frame.dir3(d).x);
            let w = wv(c, p);
            g.part(Wood).boxed(Vec3::new(w.x, 1.6, w.y), Vec3::new(6.0, 3.2, 4.4), yaw, rgba(mul(pal.wood, 0.9)));
            g.part(Metal).boxed(Vec3::new(w.x, 3.5, w.y), Vec3::new(6.6, 0.6, 5.0), yaw, rgba(COPPER));
            g.part(Glow).boxed(Vec3::new(w.x, 2.3, w.y), Vec3::new(6.05, 0.5, 2.0), yaw, rgba(mul(WARM, 0.8)));
            taken.push((p, 3.5));
            break;
        }
    }
    // An obelisk ringed with light.
    for p in free_spots(c, plan, 2.5, &taken, 1) {
        let w = wv(c, p);
        g.part(Stone).cylinder_capped(w, 1.6, 1.6, 0.0, 0.8, 4, false, true, rgba(mul(pal.stone, 0.9)));
        g.part(Stone).cylinder_capped(w, 0.9, 0.55, 0.8, 14.0, 4, false, false, rgba(mul(pal.stone, 1.15)));
        g.part(Stone).cylinder_capped(w, 0.55, 0.02, 14.0, 15.5, 4, false, false, rgba(mul(pal.stone, 1.15)));
        g.part(Glow).cylinder(w, 1.65, 1.65, 0.8, 0.95, 16, rgba(NEON_GREEN));
        taken.push((p, 2.5));
    }
    // [r41-civic] Its name stone at the gate, the furniture along the
    // street and the gates' boards (the park's own grain is `park::grain`).
    visitor_grain(g, c, None, None, "CITY PARK", NEON_GREEN, 0xA78);
}

/// A zoo: enclosures of savanna, rock and pools with their animals round
/// the visitors' loop, an aviary under a wire dome, a lit gate.
pub fn zoo(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pal = c.palette;
    let f = &c.frame;
    fill_site(g, c, Foliage, 0.03, mul(pal.foliage, 0.95));
    let plan = c.park.as_ref();
    if let Some(plan) = plan {
        for path in &plan.paths {
            g.part(Paving).ground_strip(path, 3.2, 0.06, rgba(mul(pal.paving, 1.1)));
        }
        for (k, (p, yaw)) in plan.benches.iter().enumerate() {
            bench_world(g, *p, *yaw + FRAC_PI_2, pal.wood, DARK);
            if k % 2 == 0 {
                let l = *p + Vec2::from_angle(*yaw) * -1.2;
                lamp_post_world(g, l, 4.2, pal.street_lamp);
            }
        }
        if let Some((at, along)) = street_gate(c, plan) {
            gate_arch_in(g, c, at + along * 1.5, along, 6.5, 6.0, mul(pal.wood, 0.8), NEON_AMBER, "CITY ZOO");
        }
    }
    // The perimeter fence, open at the gate and [K10] where the walks
    // join a neighbouring park or attraction's.
    perimeter_fence(g, c, 1.4, true);
    let mut taken: Vec<(Vec2, f32)> = Vec::new();
    let sizes = [12.0f32, 10.0, 10.0, 9.0, 9.0, 8.0, 8.0, 7.0];
    let mut biome = 0usize;
    for r0 in sizes {
        // As big as the room allows: smaller pens where the site is tight.
        let Some((p, r)) = [r0, r0 * 0.75, r0 * 0.55].into_iter().find_map(|r| free_spots(c, plan, r, &taken, 1).into_iter().next().map(|p| (p, r))) else { continue };
        taken.push((p, r));
        let w = wv(c, p);
        enclosure(g, pal, rng, w, r, biome);
        biome += 1;
    }
    // The aviary in the biggest spot left.
    if let Some(p) = free_spots(c, plan, 7.0, &taken, 1).into_iter().next() {
        taken.push((p, 7.0));
        let w = wv(c, p);
        let r = 7.0;
        for k in 0..12 {
            let a = k as f32 / 12.0 * TAU;
            let mut prev = Vec3::new(w.x + a.cos() * r, 0.0, w.y + a.sin() * r);
            for j in 1..=6 {
                let e = j as f32 / 6.0 * FRAC_PI_2;
                let q = Vec3::new(w.x + a.cos() * r * e.cos(), r * 0.9 * e.sin(), w.y + a.sin() * r * e.cos());
                g.part(Metal).tube(prev, q, 0.06, 3, rgba([0.85, 0.86, 0.88]));
                prev = q;
            }
        }
        let ring: Vec<Vec3> = (0..24).map(|k| { let a = k as f32 / 24.0 * TAU; Vec3::new(w.x + a.cos() * r, 0.2, w.y + a.sin() * r) }).collect();
        for k in 0..24 {
            g.part(Glow).tube(ring[k], ring[(k + 1) % 24], 0.06, 3, rgba(NEON_CYAN));
        }
        for k in 0..10 {
            let a = k as f32 * 2.4;
            let q = w + Vec2::from_angle(a) * (r * 0.5 * ((k % 3) as f32 * 0.3 + 0.3));
            g.part(Matte).boxed(Vec3::new(q.x, 2.0 + (k % 4) as f32, q.y), Vec3::new(0.5, 0.2, 0.3), a, rgba(pal.awning(k)));
        }
        // [sc-nature] [tree-size] The aviary's tree under its 6.3 m dome
        // (r x 0.9): 5.5 m, crown 4 m across (0.7 x its height, open-grown
        // broadleaf 0.6-1.0, Urban Tree Database), the perched birds in
        // it. Was a 6.5 m tree through the dome's mesh.
        crate::trees::tree(g, w, 0.0, Species::Broadleaf, 5.5, 2.0, pal.bark, pal.foliage);
    }
    // Trees in the corners left.
    for p in free_spots(c, plan, 2.5, &taken, 14) {
        tree_in(g, f, pal, p, rng.random_range(5.0..8.0), rng.random_range(1.8..2.6), mul(pal.foliage, rng.random_range(0.85..1.1)));
    }
    // [r41-civic] Its name stone, the street furniture, bins and boards
    // on the loop, and a board at the rail of each enclosure naming who
    // lives there.
    visitor_grain(g, c, None, None, "CITY ZOO", NEON_AMBER, 0xA7A);
    let mut clear = kit::Clearance::of(g);
    for (p, r) in &taken {
        let w = wv(c, *p);
        let to_path = plan.and_then(|pl| pl.paths.iter().flat_map(|path| path.windows(2)).map(|s| nd_sim::geom::project_on_segment(w, s[0], s[1]).1).min_by(|a, b| a.distance(w).total_cmp(&b.distance(w))));
        let Some(q) = to_path else { continue };
        let dir = (q - w).normalize_or_zero();
        let bp = w + dir * (r + 1.0);
        if c.inside_local(c.frame.to_local(bp)) && clear.free(bp, 0.9) {
            crate::props::info_board(g, bp, dir.perp().to_angle(), [0.25, 0.18, 0.1], false, c.seed ^ (r.to_bits() as u64));
            clear.take(bp, 0.9);
        }
    }
}

/// One enclosure: its ground, a fence and its animals (world).
fn enclosure(g: &mut Geometry, pal: &Palette, rng: &mut impl Rng, w: Vec2, r: f32, biome: usize) {
    let ring = |rr: f32| -> Vec<Vec2> { (0..20).map(|k| w + Vec2::from_angle(k as f32 / 20.0 * TAU) * rr).collect() };
    let (floor, s): ([f32; 3], Surface) = match biome % 6 {
        0 => ([0.74, 0.62, 0.38], Dirt),
        1 => ([0.52, 0.45, 0.36], Dirt),
        2 => ([0.5, 0.5, 0.5], Stone),
        3 => ([0.82, 0.84, 0.86], Concrete),
        4 => ([0.38, 0.5, 0.26], Foliage),
        _ => ([0.6, 0.55, 0.4], Dirt),
    };
    g.part(s).ground_polygon(&ring(r - 0.4), 0.06, rgba(floor));
    // Fence: posts and two rails.
    let posts = ring(r);
    for k in 0..posts.len() {
        let (a, b) = (posts[k], posts[(k + 1) % posts.len()]);
        g.part(Metal).cylinder(a, 0.06, 0.06, 0.0, 1.6, 4, rgba(DARK));
        for y in [0.7f32, 1.5] {
            g.part(Metal).tube(Vec3::new(a.x, y, a.y), Vec3::new(b.x, y, b.y), 0.03, 3, rgba(mul(pal.steel, 0.8)));
        }
    }
    let n = |k: usize| w + Vec2::from_angle(k as f32 * 2.1 + biome as f32) * r * (0.25 + 0.15 * (k % 3) as f32);
    match biome % 6 {
        // Savanna: giraffes and zebras by a lone tree.
        0 => {
            // [sc-nature] [tree-size] An umbrella thorn (Vachellia tortilis,
            // 4-20 m with a flat crown wider than tall; Orwa et al. 2009,
            // Agroforestree Database): 7 m, over the giraffes' 4.5-5.5 m
            // heads, its crown inside the fence (0.5 r out, 0.45 r wide).
            crate::trees::tree(g, w + Vec2::new(r * 0.4, -r * 0.3), 0.0, Species::Broadleaf, 7.0, (r * 0.45).min(4.0), pal.bark, mul(pal.foliage_dry, 1.1));
            for k in 0..2 {
                giraffe(g, n(k), k as f32 * 1.7);
            }
            for k in 2..5 {
                zebra(g, n(k), k as f32 * 2.3);
            }
        }
        // Elephants at a water hole.
        1 => {
            g.part(Matte).ground_polygon(&ring(r * 0.3).iter().map(|p| *p + Vec2::new(r * 0.3, 0.0)).collect::<Vec<_>>(), 0.08, rgba(WATER));
            for k in 0..2 {
                elephant(g, n(k), k as f32 * 2.6 + 0.4, 1.0 - k as f32 * 0.3);
            }
        }
        // Big cats on the rocks.
        2 => {
            for k in 0..3 {
                let q = n(k);
                let rh = 1.6 + k as f32 * 0.6;
                g.part(Stone).boxed(Vec3::new(q.x, rh * 0.5, q.y), Vec3::new(3.0, rh, 2.4), k as f32, rgba(mul(pal.stone, 0.8)));
            }
            for k in 3..5 {
                lion(g, n(k), k as f32 * 1.3);
            }
        }
        // Penguins round a pool.
        3 => {
            g.part(Matte).ground_polygon(&ring(r * 0.55), 0.08, rgba([0.2, 0.55, 0.7]));
            for k in 0..9 {
                let q = w + Vec2::from_angle(k as f32 * 0.7) * r * 0.72;
                g.part(Matte).cylinder_capped(q, 0.2, 0.12, 0.06, 0.65, 6, false, true, rgba([0.08, 0.08, 0.09]));
                g.part(Matte).boxed(Vec3::new(q.x, 0.35, q.y), Vec3::new(0.08, 0.4, 0.24), k as f32, rgba([0.9, 0.9, 0.9]));
            }
        }
        // Bears by a den.
        4 => {
            g.part(Stone).cylinder_capped(w, r * 0.35, r * 0.15, 0.0, 2.4, 7, false, true, rgba(mul(pal.stone, 0.7)));
            for k in 0..2 {
                let q = n(k + 1);
                g.part(Matte).boxed(Vec3::new(q.x, 0.9, q.y), Vec3::new(2.0, 1.2, 1.1), k as f32 * 2.0, rgba([0.32, 0.2, 0.12]));
                let hd = q + Vec2::from_angle(k as f32 * 2.0) * 1.2;
                g.part(Matte).boxed(Vec3::new(hd.x, 1.2, hd.y), Vec3::new(0.7, 0.6, 0.6), k as f32 * 2.0, rgba([0.3, 0.19, 0.11]));
            }
        }
        // Flamingos in a pond.
        _ => {
            g.part(Matte).ground_polygon(&ring(r * 0.6), 0.08, rgba(WATER));
            for k in 0..8 {
                let q = w + Vec2::from_angle(k as f32 * 0.8 + rng.random_range(0.0..0.3)) * r * 0.4;
                let pink = rgba([0.95, 0.45, 0.55]);
                g.part(Matte).cylinder(q, 0.03, 0.03, 0.0, 0.9, 3, rgba([0.7, 0.35, 0.4]));
                g.part(Matte).boxed(Vec3::new(q.x, 1.05, q.y), Vec3::new(0.6, 0.3, 0.3), k as f32, pink);
                let hd = q + Vec2::from_angle(k as f32) * 0.25;
                g.part(Matte).tube(Vec3::new(q.x, 1.15, q.y), Vec3::new(hd.x, 1.7, hd.y), 0.04, 3, pink);
            }
        }
    }
}

fn elephant(g: &mut Geometry, p: Vec2, yaw: f32, scale: f32) {
    let grey = rgba([0.45, 0.44, 0.43]);
    let d = Vec2::from_angle(yaw);
    let s = d.perp();
    let k = scale.clamp(0.6, 1.0);
    g.part(Matte).boxed(Vec3::new(p.x, 2.3 * k, p.y), Vec3::new(3.2, 2.0, 1.9) * k, yaw, grey);
    let head = p + d * 2.0 * k;
    g.part(Matte).boxed(Vec3::new(head.x, 2.7 * k, head.y), Vec3::new(1.2, 1.4, 1.3) * k, yaw, grey);
    for e in [-1.0f32, 1.0] {
        let ear = head + s * e * 0.8 * k - d * 0.2;
        g.part(Matte).boxed(Vec3::new(ear.x, 2.8 * k, ear.y), Vec3::new(0.15, 1.2, 1.0) * k, yaw, grey);
    }
    let tip = head + d * 0.9 * k;
    g.part(Matte).tube(Vec3::new(head.x + d.x * 0.6 * k, 2.4 * k, head.y + d.y * 0.6 * k), Vec3::new(tip.x, 0.4, tip.y), 0.2 * k, 5, grey);
    for (a, b) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let l = p + d * a * 1.1 * k + s * b * 0.6 * k;
        g.part(Matte).cylinder(l, 0.32 * k, 0.32 * k, 0.0, 1.5 * k, 6, grey);
    }
}

fn giraffe(g: &mut Geometry, p: Vec2, yaw: f32) {
    let hide = rgba([0.84, 0.62, 0.3]);
    let d = Vec2::from_angle(yaw);
    let s = d.perp();
    g.part(Matte).boxed(Vec3::new(p.x, 2.2, p.y), Vec3::new(2.0, 1.1, 0.9), yaw, hide);
    let base = p + d * 0.9;
    let head = p + d * 1.6;
    g.part(Matte).tube(Vec3::new(base.x, 2.5, base.y), Vec3::new(head.x, 5.0, head.y), 0.2, 5, hide);
    g.part(Matte).boxed(Vec3::new(head.x + d.x * 0.3, 5.0, head.y + d.y * 0.3), Vec3::new(0.8, 0.35, 0.3), yaw, hide);
    for (a, b) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let l = p + d * a * 0.8 + s * b * 0.3;
        g.part(Matte).cylinder(l, 0.09, 0.09, 0.0, 1.7, 4, hide);
    }
    for k in 0..4 {
        let q = p + d * (k as f32 * 0.5 - 0.75);
        g.part(Matte).boxed(Vec3::new(q.x, 2.76, q.y), Vec3::new(0.3, 0.04, 0.6), yaw, rgba([0.45, 0.28, 0.12]));
    }
}

fn zebra(g: &mut Geometry, p: Vec2, yaw: f32) {
    let d = Vec2::from_angle(yaw);
    let s = d.perp();
    g.part(Matte).boxed(Vec3::new(p.x, 1.15, p.y), Vec3::new(1.6, 0.75, 0.6), yaw, rgba([0.9, 0.9, 0.88]));
    for k in 0..5 {
        let q = p + d * (k as f32 * 0.32 - 0.64);
        g.part(Matte).boxed(Vec3::new(q.x, 1.16, q.y), Vec3::new(0.1, 0.77, 0.62), yaw, rgba([0.06, 0.06, 0.06]));
    }
    let head = p + d * 1.0;
    g.part(Matte).tube(Vec3::new(head.x - d.x * 0.3, 1.3, head.y - d.y * 0.3), Vec3::new(head.x, 1.8, head.y), 0.15, 4, rgba([0.88, 0.88, 0.86]));
    for (a, b) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let l = p + d * a * 0.6 + s * b * 0.2;
        g.part(Matte).cylinder(l, 0.07, 0.07, 0.0, 0.8, 4, rgba([0.85, 0.85, 0.85]));
    }
}

fn lion(g: &mut Geometry, p: Vec2, yaw: f32) {
    let d = Vec2::from_angle(yaw);
    g.part(Matte).boxed(Vec3::new(p.x, 0.7, p.y), Vec3::new(1.7, 0.7, 0.7), yaw, rgba([0.78, 0.6, 0.32]));
    let head = p + d * 0.95;
    g.part(Matte).boxed(Vec3::new(head.x, 0.95, head.y), Vec3::new(0.7, 0.85, 0.9), yaw, rgba([0.5, 0.32, 0.12]));
    g.part(Matte).boxed(Vec3::new(head.x + d.x * 0.35, 0.9, head.y + d.y * 0.35), Vec3::new(0.35, 0.45, 0.45), yaw, rgba([0.78, 0.6, 0.32]));
}

/// An observatory: a terrace with a lit parapet, an art deco hall with a
/// great dome and two lesser ones, telescopes poking out of their slits,
/// telescopes on the terrace, a ringed planet on a plinth, and a green
/// beam from the main dome after dark.
pub fn observatory(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mul(pal.stone, 1.0));
    let wall = offset_poly(&c.lot_poly, 1.2);
    for face in c.faces(&wall) {
        if face.len < 2.0 || face.out.y < -0.5 {
            continue;
        }
        face.bx(g, f, Stone, 0.0, 0.5, 0.0, Vec3::new(face.len, 1.0, 0.4), mul(pal.stone, 0.9));
        face.bx(g, f, Glow, 0.0, 1.05, 0.0, Vec3::new(face.len * 0.96, 0.08, 0.1), mul(NEON_VIOLET, 0.6));
    }
    let hall = share_rect(c, 0.5, 0.6, 0.32, 0.18);
    let h = 8.0;
    let white = [0.9, 0.89, 0.85];
    block(g, c, Plaster, &hall, 0.0, h, white);
    cornice(g, c, &hall, h - 0.6, 0.6, 0.3, Plaster, mul(white, 0.95));
    let front = c.front_face(&hall);
    entrance(g, c, rng, &front, 0.0, (4.0f32).min(front.len * 0.5), 4.5);
    for face in c.faces(&hall) {
        if face.len > 6.0 {
            face.decal(g, f, Glow, 0.0, 3.0, 0.06, 0.2, 5.0, mul(NEON_VIOLET, 0.7));
        }
    }
    // [r41-civic] A stone base course and tall windows set deep under
    // hoods either side of each face's middle (the walls were blank white;
    // the render's patches are `visitor_grain`'s).
    let render = kit::Wall::new(Plaster, white);
    for face in c.faces(&hall) {
        if face.len < 6.0 {
            continue;
        }
        g.lod(crate::surface::Lod::Mid, |g| face.bx(g, f, Stone, 0.0, 0.55, 0.05, Vec3::new(face.len + 0.1, 1.1, 0.2), mul(pal.stone, 1.1)));
        let n = ((face.len - 4.0) / 4.5).floor().clamp(0.0, 6.0) as i32;
        for k in 0..n {
            let side = if k % 2 == 0 { -1.0 } else { 1.0 };
            let t = side * (2.6 + (k / 2) as f32 * 4.5);
            if t.abs() > face.len * 0.5 - 1.2 || (face.is_front && t.abs() < (4.0f32).min(face.len * 0.5) * 0.5 + 1.4) {
                continue;
            }
            face.glaze(g, c, t, 4.6, crate::depth::PANE, 1.1, 2.8, Pane::Dark);
            kit::deep_opening(g, c, &face, t, 4.6, 1.1, 2.8, 0.15, mul(white, 0.95), render, true);
        }
    }
    let (lo, hi) = bounds(&hall);
    let mid = (lo + hi) * 0.5;
    let wide = (hi.x - lo.x).max(hi.y - lo.y);
    let axis = if hi.x - lo.x >= hi.y - lo.y { Vec2::X } else { Vec2::Y };
    let domes = [(mid, (wide * 0.2).clamp(4.0, 9.0), true), (mid - axis * wide * 0.36, (wide * 0.1).clamp(2.5, 4.5), false), (mid + axis * wide * 0.36, (wide * 0.1).clamp(2.5, 4.5), false)];
    // [r41-civic] The flat roof round the drums in its membrane (mid).
    let keep: Vec<(Vec2, f32)> = domes.iter().map(|(p, r, _)| (*p, *r + 0.4)).collect();
    kit::roof_finish(g, c, &hall, h, &keep, 0x0B5);
    for (k, (p, r, main)) in domes.iter().enumerate() {
        let Some(r) = fit_radius(c, *p, *r, 1.5) else { continue };
        let r = &r;
        let drum = if *main { 3.0 } else { 1.6 };
        g.part(Plaster).cylinder_capped(wv(c, *p), *r, *r, h, h + drum, 24, false, false, rgba(white));
        dome(g, c, *p, *r, h + drum, Metal, if *main { COPPER } else { SILVER });
        neon_ring(g, c, *p, *r + 0.06, h + drum, if k == 0 { NEON_GREEN } else { NEON_VIOLET });
        // [r25-viewdeck] (PT30-8) In the city the slit, its shutter and the
        // telescope are the renderer's: the shutter opens at dusk, the dome
        // turns and the telescope tilts through the night (`DomeRig`,
        // `dome_rig_parts`). Elsewhere (thumbnails, the viewer) drawn open,
        // as before.
        if *main {
            // The night beam, straight up from the crown. [r25-viewdeck fix]
            // Drawn before the animated-dome `continue` so the city keeps it.
            let crown = w3(c, *p, h + drum + *r);
            let from = g.get(Glow).positions.len();
            g.part(Glow).tube(crown, crown + Vec3::Y * 70.0, 0.12, 4, rgba(mul(NEON_GREEN, 0.8)));
            // [w1-render] Only after dark: it stood over the hill all day.
            super::parts::mark_glow(g, from, super::parts::NIGHT_MARK);
        }
        if c.animated_rotors {
            g.domes.push(crate::surface::DomeRig { at: w3(c, *p, h + drum), radius: *r, main: *main });
            continue;
        }
        // The slit, open to the sky, and the telescope in it.
        let toward = Vec2::new(0.3, -1.0).normalize();
        for j in 0..6 {
            let e = j as f32 / 6.0 * FRAC_PI_2 * 0.95;
            let q = *p + toward * (*r * e.cos() + 0.05);
            g.part(Matte).boxed(w3(c, q, h + drum + *r * e.sin() + 0.05), Vec3::new(*r * 0.25, 0.12, *r * 0.3), f.yaw() + toward.to_angle(), rgba(DARK));
        }
        let base = w3(c, *p, h + drum + *r * 0.35);
        let tip = w3(c, *p + toward * *r * 1.05, h + drum + *r * 1.0);
        g.part(Metal).tube(base, tip, *r * 0.13, 10, rgba([0.2, 0.22, 0.25]));
    }
    // Telescopes on the terrace and a ringed planet on a plinth.
    for k in 0..3 {
        let p = share_pt(c, 0.25 + k as f32 * 0.25, 0.16);
        if fits(c, p, 1.0, 0.3) {
            let w = wv(c, p);
            for a in 0..3 {
                let foot = w + Vec2::from_angle(a as f32 * TAU / 3.0) * 0.5;
                g.part(Metal).tube(Vec3::new(foot.x, 0.0, foot.y), Vec3::new(w.x, 1.3, w.y), 0.04, 3, rgba(DARK));
            }
            let dir = Vec2::from_angle(k as f32 + 0.5);
            g.part(Metal).tube(Vec3::new(w.x - dir.x * 0.6, 1.1, w.y - dir.y * 0.6), Vec3::new(w.x + dir.x * 0.6, 1.9, w.y + dir.y * 0.6), 0.14, 6, rgba(SILVER));
        }
    }
    city_viewers(g, c, &wall);
    let pl = share_pt(c, 0.12, 0.5);
    if fits(c, pl, 3.0, 0.4) {
        let w = wv(c, pl);
        g.part(Stone).cylinder_capped(w, 1.0, 1.0, 0.0, 1.6, 8, false, true, rgba(mul(pal.stone, 0.95)));
        let planet: Vec<(f32, f32)> = (0..=8).map(|k| { let a = (-FRAC_PI_2 + k as f32 / 8.0 * PI) * 0.94; (a.cos() * 1.4, 3.0 + a.sin() * 1.4) }).collect();
        g.part(Metal).lathe(w, &planet, 16, rgba([0.8, 0.6, 0.35]));
        let ring: Vec<Vec3> = (0..24).map(|k| { let a = k as f32 / 24.0 * TAU; Vec3::new(w.x + a.cos() * 2.4, 3.0 + a.sin() * 0.5, w.y + a.sin() * 2.4) }).collect();
        for k in 0..24 {
            g.part(Glow).tube(ring[k], ring[(k + 1) % 24], 0.06, 3, rgba(NEON_AMBER));
        }
    }
    front_lamps(g, c, 3);
    // [r41-civic] Its name stone, the front furniture, the weather on the
    // white walls and the plant behind the domes.
    visitor_grain(g, c, Some(Hall { poly: &hall, top: h, flat: false, y0: 0.0, wall: kit::Wall::new(Plaster, white), glazed_front: false }), Some(front.at(0.0, 3.0)), "OBSERVATORY", NEON_VIOLET, 0xA7C);
}

/// [r25-viewdeck] Coin-op viewers along the observatory's parapet: up to
/// four on its longest side away from the street (the view over the
/// city), [`VIEWER_GAP`] apart, a metre in from the wall, each a post with
/// a binocular head tipped a little down over the parapet. Where each
/// one's user stands goes to the renderer (`Geometry::viewers`), which
/// stands the real visitors there.
fn city_viewers(g: &mut Geometry, c: &Ctx, wall: &[Vec2]) {
    let f = &c.frame;
    let Some(face) = c.faces(wall).into_iter().filter(|x| x.out.y > -0.5 && x.len >= 5.0).max_by(|a, b| (a.len + a.out.y * 4.0).total_cmp(&(b.len + b.out.y * 4.0))) else { return };
    let n = (((face.len - 2.0) / VIEWER_GAP).floor() as i32 + 1).clamp(1, 4);
    let dark = rgba(mul([0.16, 0.42, 0.36], 1.0));
    for k in 0..n {
        let t = (k as f32 - (n - 1) as f32 * 0.5) * VIEWER_GAP;
        let foot = face.at(t, -1.0);
        if !c.inside_local(foot) {
            continue;
        }
        let out = Vec2::new(face.out.x, face.out.y);
        let w = wv(c, foot);
        let o3 = f.dir3(out);
        let out_w = Vec2::new(o3.x, o3.z).normalize_or_zero();
        // The post and its foot.
        g.part(Metal).cylinder_capped(w, 0.16, 0.12, 0.0, 0.12, 8, false, true, dark);
        g.part(Metal).tube(Vec3::new(w.x, 0.0, w.y), Vec3::new(w.x, 1.12, w.y), 0.06, 8, dark);
        // The head: a housing tipped down 10 degrees, two eyepieces facing
        // the user, two lenses facing the view, a coin box on the post.
        let yaw = f.yaw() + out.to_angle();
        let head = Vec3::new(w.x, 1.3, w.y);
        g.part(Metal).boxed(head, Vec3::new(0.42, 0.24, 0.34), yaw, dark);
        let side = Vec2::new(-out_w.y, out_w.x);
        for s in [-0.08f32, 0.08] {
            let lens = head + Vec3::new(out_w.x * 0.21 + side.x * s, -0.03, out_w.y * 0.21 + side.y * s);
            g.part(Metal).tube(lens, lens + Vec3::new(out_w.x * 0.1, -0.02, out_w.y * 0.1), 0.065, 8, rgba(DARK));
            let eye = head + Vec3::new(-out_w.x * 0.21 + side.x * s, 0.02, -out_w.y * 0.21 + side.y * s);
            g.part(Matte).tube(eye, eye - Vec3::new(out_w.x * 0.07, 0.0, out_w.y * 0.07), 0.03, 6, rgba(DARK));
        }
        g.part(Metal).boxed(Vec3::new(w.x, 0.9, w.y) - Vec3::new(out_w.x, 0.0, out_w.y) * 0.09, Vec3::new(0.1, 0.16, 0.08), yaw, rgba(SILVER));
        // Its user stands at the eyepieces, facing out.
        g.viewers.push(crate::surface::ViewerSpot { at: w - out_w * 0.62, out: out_w });
    }
}

/// [r25-viewdeck] Metres between two coin-op viewers on a deck.
pub const VIEWER_GAP: f32 = 2.6;

/// [r25-viewdeck] Share of the dome's height arc the slit runs up, from
/// the springing (just past the crown, as a real up-and-over shutter's).
pub const SLIT_ARC: f32 = FRAC_PI_2 * 1.06;
/// [r25-viewdeck] The slit's width as a share of the dome's radius (a 6 m
/// dome's slit is about 1.3 m: a 1 m telescope's aperture and room).
pub const SLIT_WIDTH: f32 = 0.22;

/// [r25-viewdeck] An observatory dome's moving parts, each in its own
/// coordinates with the dome's centre (its springing) at the origin and
/// the slit facing +x: the slit (dark, a faint red work light inside it
/// after dark), the shutter that covers it closed (turned about z by the
/// renderer to open it, up and over the crown) and the telescope (a tube
/// one metre long along +x from its pivot, stretched by the renderer to
/// its length and tilted about z to its altitude).
pub fn dome_rig_parts(r: f32, main: bool) -> (Geometry, Geometry, Geometry) {
    let metal = if main { COPPER } else { SILVER };
    let strip = |m: &mut crate::mesh::MeshData, rad: f32, hw: f32, e0: f32, e1: f32, col: [f32; 4]| {
        let n = 10;
        for k in 0..n {
            let (a, b) = (e0 + (e1 - e0) * k as f32 / n as f32, e0 + (e1 - e0) * (k + 1) as f32 / n as f32);
            let p = |e: f32, z: f32| Vec3::new(e.cos() * rad, e.sin() * rad, z);
            let mid = (a + b) * 0.5;
            m.quad_facing([p(a, -hw), p(b, -hw), p(b, hw), p(a, hw)], Vec3::new(mid.cos(), mid.sin(), 0.0), col);
        }
    };
    let hw = r * SLIT_WIDTH * 0.5;
    let mut slit = Geometry::default();
    strip(slit.part(Matte), r + 0.04, hw, 0.0, SLIT_ARC - 0.04, rgba(DARK));
    let from = slit.get(Glow).positions.len();
    strip(slit.part(Glow), r + 0.05, hw * 0.45, 0.05, SLIT_ARC * 0.7, rgba([0.9, 0.12, 0.06]));
    super::parts::mark_glow(&mut slit, from, super::parts::NIGHT_MARK);
    let mut shutter = Geometry::default();
    let sw = hw + r * 0.03;
    strip(shutter.part(Metal), r + 0.12, sw, -0.01, SLIT_ARC, rgba(mul(metal, 0.92)));
    // Its edges, down to the dome, so it reads as a raised leaf.
    for z in [-sw, sw] {
        let n = 10;
        for k in 0..n {
            let (a, b) = (SLIT_ARC * k as f32 / n as f32, SLIT_ARC * (k + 1) as f32 / n as f32);
            let p = |e: f32, rad: f32| Vec3::new(e.cos() * rad, e.sin() * rad, z);
            shutter.part(Metal).quad_facing([p(a, r), p(b, r), p(b, r + 0.12), p(a, r + 0.12)], Vec3::new(0.0, 0.0, z.signum()), rgba(mul(metal, 0.7)));
        }
    }
    let mut scope = Geometry::default();
    scope.part(Metal).tube(Vec3::new(-0.2, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), r * 0.12, 12, rgba([0.86, 0.87, 0.88]));
    scope.part(Matte).tube(Vec3::new(0.97, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), r * 0.125, 12, rgba(DARK));
    (slit, shutter, scope)
}

/// An aquarium: a hall under a rolling wave of a roof, its glass front
/// lit blue by the tanks behind, a shark over the door, a touch pool and
/// a whale's tail fountain.
pub fn aquarium(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mix(pal.paving, [0.7, 0.8, 0.85], 0.3));
    let hall = share_rect(c, 0.5, 0.64, 0.38, 0.26);
    let (lo, hi) = bounds(&hall);
    let n = 16;
    let wall = [0.82, 0.9, 0.92];
    let top = |i: usize| 8.0 + 3.0 * ((i as f32 / n as f32) * TAU * 1.0).sin() + 1.5 * ((i as f32 / n as f32) * TAU * 2.0 + 0.7).sin();
    let x = |i: usize| lo.x + (hi.x - lo.x) * i as f32 / n as f32;
    // Front (glass) and back walls, the roof between them, the ends.
    for i in 0..n {
        let (x0, x1) = (x(i), x(i + 1));
        let (t0, t1) = (top(i), top(i + 1));
        let fa = [w3(c, Vec2::new(x0, lo.y), 0.0), w3(c, Vec2::new(x1, lo.y), 0.0), w3(c, Vec2::new(x1, lo.y), t1), w3(c, Vec2::new(x0, lo.y), t0)];
        let out = c.frame.dir3(Vec2::new(0.0, -1.0));
        g.part(Glass).quad_facing(fa, out, rgba(pick(rng, &pal.glass)));
        let ba = [w3(c, Vec2::new(x0, hi.y), 0.0), w3(c, Vec2::new(x1, hi.y), 0.0), w3(c, Vec2::new(x1, hi.y), t1), w3(c, Vec2::new(x0, hi.y), t0)];
        g.part(Panel).quad_facing(ba, -out, rgba(wall));
        let roof = [w3(c, Vec2::new(x0, lo.y), t0), w3(c, Vec2::new(x1, lo.y), t1), w3(c, Vec2::new(x1, hi.y), t1), w3(c, Vec2::new(x0, hi.y), t0)];
        g.part(Panel).quad_facing(roof, Vec3::Y, rgba(mul(wall, 0.95)));
        // [r41-civic] Standing seams following the wave front to back
        // (mid): the roof read as one white sheet from a few blocks.
        let up = (roof[1] - roof[0]).cross(roof[3] - roof[0]).normalize_or_zero();
        let up = if up.y < 0.0 { -up } else { up };
        kit::roof_seams(g, c, [roof[0], roof[3], roof[2], roof[1]], up, 1.4, 0.09, mul(wall, 0.78), 0xA0A);
        // Tanks glowing behind the glass.
        let mid = Vec2::new((x0 + x1) * 0.5, lo.y - 0.08);
        if i % 2 == 0 && i > 0 && i + 1 < n {
            g.part(Glow).decal(w3(c, mid, t0.min(t1) * 0.42), c.frame.dir3(Vec2::X), Vec3::Y, (x1 - x0) * 1.6, t0.min(t1) * 0.6, out, rgba(if i % 4 == 0 { [0.1, 0.9, 2.2] } else { [0.25, 1.6, 2.0] }));
        }
        // The wave's lit crest.
        g.part(Glow).tube(fa[3] + Vec3::Y * 0.1, fa[2] + Vec3::Y * 0.1, 0.09, 4, rgba(NEON_CYAN));
    }
    for (xe, sgn) in [(lo.x, -1.0f32), (hi.x, 1.0)] {
        let i = if sgn < 0.0 { 0 } else { n };
        let q = [w3(c, Vec2::new(xe, lo.y), 0.0), w3(c, Vec2::new(xe, hi.y), 0.0), w3(c, Vec2::new(xe, hi.y), top(i)), w3(c, Vec2::new(xe, lo.y), top(i))];
        g.part(Panel).quad_facing(q, c.frame.dir3(Vec2::X * sgn), rgba(wall));
    }
    let front = Face::from_edge(Vec2::new(lo.x, lo.y), Vec2::new(hi.x, lo.y));
    aquarium_walls(g, c, &front, lo, hi, n, &top, &x, wall);
    entrance(g, c, rng, &front, 0.0, (6.0f32).min(front.len * 0.5), 4.0);
    marquee(g, c, rng, &front, 0.0, 5.2, ((hi.x - lo.x) * 0.35).min(14.0), 1.0, NEON_CYAN);
    // A shark over the door.
    let sp = Vec2::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
    let sy = top(n / 2) + 2.5;
    let sw = wv(c, sp);
    let d = f.along;
    let grey = rgba([0.4, 0.46, 0.52]);
    let shark = ((hi.x - lo.x) * 0.7).min(10.0);
    let k_s = shark / 10.0;
    // A spindle body of tapering tubes, a dorsal fin, a forked tail.
    let body = |t: f32| -> (Vec3, f32) {
        let q = sw + d * (t - 0.45) * shark;
        let r = 1.15 * k_s * (1.0 - (2.0 * (t - 0.45)).abs().powf(1.8)).max(0.12);
        (Vec3::new(q.x, sy, q.y), r)
    };
    for k in 0..10 {
        let (a, ra) = body(k as f32 / 10.0);
        let (b, rb) = body((k + 1) as f32 / 10.0);
        g.part(Metal).tube(a, b, (ra + rb) * 0.5, 10, grey);
    }
    let d3 = Vec3::new(d.x, 0.0, d.y);
    let side3 = Vec3::new(-d.y, 0.0, d.x);
    let (fin0, _) = body(0.48);
    for s in [1.0f32, -1.0] {
        g.part(Metal).tri_facing(fin0 + Vec3::Y * 0.9 * k_s, fin0 + Vec3::Y * 0.9 * k_s - d3 * 2.2 * k_s, fin0 + Vec3::Y * 2.6 * k_s - d3 * 1.6 * k_s, side3 * s, grey);
    }
    let (tail0, _) = body(0.0);
    for s in [1.0f32, -1.0] {
        for up in [1.0f32, -1.0] {
            g.part(Metal).tri_facing(tail0, tail0 - d3 * 1.6 * k_s + Vec3::Y * 1.9 * k_s * up, tail0 - d3 * 0.6 * k_s + Vec3::Y * 0.4 * up, side3 * s, grey);
        }
    }
    g.part(Glow).boxed(body(0.86).0 + Vec3::Y * 0.3 * k_s + side3 * 0.7 * k_s, Vec3::splat(0.2), 0.0, rgba(NEON_CYAN));
    g.part(Glow).boxed(body(0.86).0 + Vec3::Y * 0.3 * k_s - side3 * 0.7 * k_s, Vec3::splat(0.2), 0.0, rgba(NEON_CYAN));
    g.part(Metal).tube(Vec3::new(sw.x, sy - 1.2, sw.y), Vec3::new(sw.x, top(n / 2), sw.y), 0.12, 4, rgba(DARK));
    // The touch pool and a whale's tail.
    let pool = share_pt(c, 0.25, 0.16);
    if let Some(r) = fit_radius(c, pool, 4.5, 2.0) {
        let ring: Vec<Vec2> = (0..20).map(|k| wv(c, pool) + Vec2::from_angle(k as f32 / 20.0 * TAU) * r).collect();
        g.part(Concrete).cylinder_capped(wv(c, pool), r + 0.3, r + 0.3, 0.0, 0.5, 20, false, false, rgba(mul(pal.concrete(0), 1.1)));
        g.part(Matte).ground_polygon(&ring, 0.42, rgba([0.1, 0.45, 0.55]));
        neon_ring(g, c, pool, r + 0.32, 0.5, NEON_CYAN);
    }
    let tail_at = share_pt(c, 0.78, 0.16);
    if fits(c, tail_at, 2.5, 0.3) {
        let w = wv(c, tail_at);
        for s in [-1.0f32, 1.0] {
            let a = Vec3::new(w.x, 0.3, w.y);
            let b = Vec3::new(w.x + d.x * s * 2.2, 3.6, w.y + d.y * s * 2.2);
            g.part(Metal).beam(a, b, 0.6, grey);
        }
        g.part(Glow).cylinder(w, 1.6, 1.6, 0.02, 0.12, 14, rgba(NEON_CYAN));
    }
    front_lamps(g, c, 4);
    // [r41-civic] Its name stone, the front furniture and a queue along the
    // glass at the doors.
    visitor_grain(g, c, None, Some(front.at(0.0, 3.0)), "AQUARIUM", NEON_CYAN, 0xA7E);
    queue_lines(g, c, &front, -(front.len * 0.25).min(8.0), 2.6, 6.0, [0.05, 0.25, 0.45]);
}

/// [r41-civic] The aquarium's walls as built (a glass sheet and flat white
/// boards before): the curtain wall's mullions and transoms standing proud
/// of the glass (stopped round the tanks), each tank's window set in a
/// deep cast concrete surround with its sill, a cast plinth along the
/// glass; the back and end walls in cladding panels with their seams over
/// a concrete base course, a coping along the wave's back edge (all mid).
#[allow(clippy::too_many_arguments)]
fn aquarium_walls(g: &mut Geometry, c: &Ctx, front: &Face, lo: Vec2, hi: Vec2, n: usize, top: &dyn Fn(usize) -> f32, x: &dyn Fn(usize) -> f32, wall: [f32; 3]) {
    use crate::surface::Lod;
    let f = &c.frame;
    let pal = c.palette;
    let conc = mul(pal.concrete(0), 1.05);
    let cx = (lo.x + hi.x) * 0.5;
    let tank = |i: usize| i % 2 == 0 && i > 0 && i + 1 < n;
    let steel = mul(pal.steel, 0.75);
    // The tanks' surrounds (the glow is 8 cm out of the glass).
    for i in 0..n {
        if !tank(i) {
            continue;
        }
        let (x0, x1) = (x(i), x(i + 1));
        let tmin = top(i).min(top(i + 1));
        let (w, h) = ((x1 - x0) * 1.6, tmin * 0.6);
        kit::deep_opening(g, c, front, (x0 + x1) * 0.5 - cx, tmin * 0.42, w, h, 0.4, conc, kit::Wall::new(Concrete, conc), false);
    }
    g.lod(Lod::Mid, |g| {
        // Mullions at each bay, clear of the tanks' surrounds.
        for k in 0..=n {
            let xt = x(k) - cx;
            let tk = top(k);
            let by_tank = (k >= 1 && tank(k - 1)) || tank(k);
            let y0 = if by_tank { let i = if tank(k) { k } else { k - 1 }; top(i).min(top(i + 1)) * 0.72 + 0.6 } else { 0.6 };
            if tk - y0 > 0.5 {
                front.bx(g, f, Metal, xt, (y0 + tk) * 0.5, 0.08, Vec3::new(0.16, tk - y0, 0.16), steel);
            }
        }
        // Transoms every 3.2 m where the bay is not a tank's.
        for i in 0..n {
            let (x0, x1) = (x(i), x(i + 1));
            let tmin = top(i).min(top(i + 1));
            let mut y = 3.2;
            while y < tmin - 0.4 {
                let blocked = (tank(i) || (i >= 1 && tank(i - 1)) || tank(i + 1)) && y < tmin * 0.75 + 0.5;
                if !blocked {
                    front.bx(g, f, Metal, (x0 + x1) * 0.5 - cx, y, 0.07, Vec3::new(x1 - x0, 0.1, 0.14), steel);
                }
                y += 3.2;
            }
        }
        // The cast plinth along the glass.
        front.bx(g, f, Concrete, 0.0, 0.3, 0.12, Vec3::new(front.len + 0.2, 0.6, 0.3), mul(conc, 0.95));
    });
    // The back and the ends: cladding panels over a base course.
    let back = Face::new(Vec2::new(lo.x, hi.y), Vec2::new(hi.x, hi.y), Vec2::new(0.0, 1.0));
    let ymin = (0..=n).map(top).fold(f32::MAX, f32::min);
    let clad = kit::Wall::new(Panel, wall);
    kit::wall_finish(g, c, &back, 0.0, ymin, 4.0, clad, 0xA71);
    for (k, (xe, sgn)) in [(lo.x, -1.0f32), (hi.x, 1.0)].into_iter().enumerate() {
        let end = Face::new(Vec2::new(xe, lo.y), Vec2::new(xe, hi.y), Vec2::new(sgn, 0.0));
        let i = if sgn < 0.0 { 0 } else { n };
        kit::wall_finish(g, c, &end, 0.0, top(i), 4.0, clad, 0xA72 ^ k as u64);
        g.lod(Lod::Mid, |g| end.bx(g, f, Concrete, 0.0, 0.45, 0.06, Vec3::new(end.len + 0.1, 0.9, 0.14), conc));
    }
    g.lod(Lod::Mid, |g| {
        back.bx(g, f, Concrete, 0.0, 0.45, 0.06, Vec3::new(back.len + 0.1, 0.9, 0.14), conc);
        // The coping along the back's wavy top.
        for i in 0..n {
            let (a, b) = (w3(c, Vec2::new(x(i), hi.y + 0.05), top(i) + 0.08), w3(c, Vec2::new(x(i + 1), hi.y + 0.05), top(i + 1) + 0.08));
            g.part(Metal).beam(a, b, 0.2, rgba(mul(wall, 0.7)));
        }
        // Service doors and louvers on the back (the tanks' plant), where
        // the back is long enough for them.
        for k in 0..2 {
            let t = (k as f32 - 0.5) * back.len * 0.5;
            if t.abs() + 1.5 < back.len * 0.5 {
                back.bx(g, f, Metal, t, 1.5, 0.04, Vec3::new(2.6, 3.0, 0.08), mul(steel, 0.9));
            }
            if (t + 3.2).abs() + 1.2 < back.len * 0.5 && ymin * 0.6 + 0.8 < ymin {
                back.bx(g, f, Metal, t + 3.2, ymin * 0.6, 0.04, Vec3::new(2.0, 1.4, 0.1), mul(DARK, 1.5));
            }
        }
    });
}

/// A botanical garden: the gardens (the sim's plan: beds, pools, a
/// fountain, paths) round a Victorian conservatory of glass, a domed
/// palm house with two vaulted wings, lit warm from within.
pub fn botanical_garden(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pal = c.palette;
    fill_site(g, c, Foliage, 0.02, mul(pal.foliage, 1.0));
    super::park::draw(g, c, rng);
    let centre = nd_sim::geom::polygon_centroid(&c.lot_poly);
    let r = (inradius(&c.lot_poly) * 0.55).clamp(8.0, 18.0);
    let glass = mix(pick(rng, &pal.glass), [0.7, 0.85, 0.8], 0.4);
    let white = rgba([0.92, 0.92, 0.9]);
    let core = r * 0.5;
    if let Some(core) = fit_radius(c, centre, core, 3.0) {
        let w = wv(c, centre);
        g.part(Stone).cylinder_capped(w, core + 0.4, core + 0.4, 0.0, 0.6, 12, false, true, rgba(mul(pal.stone, 1.05)));
        g.part(Glass).cylinder_capped(w, core, core, 0.6, 6.5, 12, false, false, rgba(glass));
        dome(g, c, centre, core, 6.5, Glass, glass);
        for k in 0..12 {
            let a = k as f32 / 12.0 * TAU;
            let q = w + Vec2::from_angle(a) * core;
            g.part(Metal).cylinder(q, 0.1, 0.1, 0.6, 6.5, 4, white);
            let mut prev = Vec3::new(q.x, 6.5, q.y);
            for j in 1..=5 {
                let e = j as f32 / 5.0 * FRAC_PI_2;
                let p = w + Vec2::from_angle(a) * core * e.cos();
                let nx = Vec3::new(p.x, 6.5 + core * e.sin(), p.y);
                g.part(Metal).tube(prev, nx, 0.08, 3, white);
                prev = nx;
            }
        }
        g.part(Glow).cylinder(w, core * 0.9, core * 0.9, 6.4, 6.6, 12, rgba(mul(WARM, 0.9)));
        crate::trees::tree(g, w, 0.6, Species::Palm, 9.0, 2.6, pal.bark, pal.foliage);
        // The wings: vaults either side along the lot's width.
        for s in [-1.0f32, 1.0] {
            let along = Vec2::X * s;
            let len = (r * 0.95).min(distance_to_boundary(centre, &c.lot_poly) - core - 1.0);
            if len < 4.0 {
                continue;
            }
            let half = core * 0.55;
            let a0 = centre + along * (core * 0.8);
            let steps = 8;
            let ribs = ((len / 2.5).ceil() as usize).max(2);
            let arc = |t: f32, k: usize| -> Vec3 {
                let e = k as f32 / steps as f32 * PI;
                let p = a0 + along * t * len + along.perp() * (e.cos() * half);
                w3(c, p, 4.0 + e.sin() * half * 0.8)
            };
            let wall_a: Vec<Vec2> = vec![a0 - along.perp() * half, a0 + along * len - along.perp() * half, a0 + along * len + along.perp() * half, a0 + along.perp() * half];
            if !c.all_inside(&wall_a) {
                continue;
            }
            extrude(g, &c.frame, Glass, &wall_a, 0.0, 4.0, glass);
            for i in 0..ribs {
                let (t0, t1) = (i as f32 / ribs as f32, (i + 1) as f32 / ribs as f32);
                for k in 0..steps {
                    g.part(Glass).quad_facing([arc(t0, k), arc(t1, k), arc(t1, k + 1), arc(t0, k + 1)], Vec3::Y, rgba(glass));
                }
                for k in 0..steps {
                    g.part(Metal).tube(arc(t0, k), arc(t0, k + 1), 0.06, 3, white);
                }
            }
            let end = a0 + along * len * 0.6;
            tree_in(g, &c.frame, pal, end, 4.0, 1.6, mul(pal.foliage, 1.2));
            g.part(Glow).boxed(w3(c, end, 0.4), Vec3::new(1.5, 0.2, 1.5), 0.0, rgba(WARM));
        }
    }
    // [r41-civic] Its name stone and the street furniture; the garden's
    // grain is the park's.
    visitor_grain(g, c, None, None, "BOTANIC GARDEN", NEON_GREEN, 0xA80);
}

/// An opera and concert hall: a podium of steps, a glass foyer, and white
/// sails rising over it, their edges lit at night; a marquee on the
/// podium.
pub fn concert_hall(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mul(pal.paving, 1.08));
    let podium = share_rect(c, 0.5, 0.58, 0.42, 0.32);
    // [r31-island] (PT31-3) The podium 3 m on the old small site, up to 7 m
    // (the Opera House's stands ~6 m over the forecourt).
    let ph = grand_h(c, 3.0, 0.1, 7.0);
    plinth(g, c, &podium, 3, 0.25, 0.9, Stone, mul(pal.stone, 1.1));
    block(g, c, Stone, &podium, 0.0, ph, mul(pal.stone, 1.15));
    let pfront = c.front_face(&podium);
    pfront.decal(g, f, Glow, 0.0, ph - 0.4, 0.05, pfront.len * 0.9, 0.12, NEON_AMBER);
    // [r41-civic] The podium's side windows set deep in its stone.
    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 1.4;
    spec.h = (ph * 0.45).max(1.3);
    spec.spacing = 4.2;
    spec.sill = (ph - spec.h) * 0.45;
    spec.boarded = 0.0;
    spec.ac = 0.0;
    // Dark: backstage, and the hall's card counts no storeys.
    spec.lit = 0.0;
    spec.frame = mul(pal.steel, 0.6);
    for (i, face) in c.faces(&podium).iter().enumerate() {
        if !face.is_front && face.len > 6.0 {
            kit::deep_windows(g, c, rng, face, 0.0, 1, ph, &spec, kit::Wall::new(Stone, mul(pal.stone, 1.15)), 0xA8C ^ (i as u64) << 8);
        }
    }
    led_screen(g, c, rng, &pfront, pfront.len * 0.28, ph * 0.55, (pfront.len * 0.22).min(8.0), ph * 0.6);
    let (lo, hi) = bounds(&podium);
    let along_u = hi.x - lo.x >= hi.y - lo.y;
    let long = if along_u { hi.x - lo.x } else { hi.y - lo.y };
    let short = if along_u { hi.y - lo.y } else { hi.x - lo.x };
    let axis = if along_u { Vec2::X } else { Vec2::Y };
    let mid = (lo + hi) * 0.5;
    // The foyer: low glass under the shells, lit warm.
    let foyer = fit_inside(c, &rect(mid.x, mid.y, if along_u { long * 0.4 } else { short * 0.2 }, if along_u { short * 0.2 } else { long * 0.4 }));
    extrude(g, f, Glass, &foyer, ph, ph + 4.0, pick(rng, &pal.glass));
    ground(g, f, Stone, &foyer, ph + 4.0, mul(pal.stone, 1.1));
    for face in c.faces(&foyer) {
        if face.len > 3.0 {
            // [r41-civic] The foyer's light only after dark (by day it lay
            // over the glass as a tan band), and the glass in bronze
            // mullions and a transom (mid).
            let from = g.get(Glow).positions.len();
            face.decal(g, f, Glow, 0.0, ph + 1.6, 0.05, face.len * 0.9, 2.2, mul(WARM, 0.55));
            mark_glow(g, from, NIGHT_MARK);
            g.lod(crate::surface::Lod::Mid, |g| {
                let k = (face.len / 1.8).round().max(2.0) as i32;
                for i in 1..k {
                    let t = -face.len * 0.5 + face.len * i as f32 / k as f32;
                    face.bx(g, f, Metal, t, ph + 2.0, 0.06, Vec3::new(0.08, 4.0, 0.1), mul(pal.bronze, 0.8));
                }
                face.bx(g, f, Metal, 0.0, ph + 2.9, 0.06, Vec3::new(face.len, 0.08, 0.1), mul(pal.bronze, 0.8));
                face.bx(g, f, Metal, 0.0, ph + 3.95, 0.08, Vec3::new(face.len + 0.1, 0.12, 0.16), mul(pal.bronze, 0.7));
            });
        }
    }
    // The sails: shells like slices of a sphere standing on their corners,
    // in a row along the podium, all opening the same way, stepping down
    // in size; white outside, warm wood within, their rims lit at night.
    let fwd = axis;
    let side = fwd.perp();
    let sails = 3;
    for k in 0..sails {
        let scale = 1.0 - 0.2 * k as f32;
        let mut bw = short * 0.46 * scale;
        let bd = long * 0.16 * scale;
        // [r31-island] (PT31-3) Up to the Opera House's 67 m on a real site
        // (it was held to 30 m).
        let hgt = (short * 0.8 * scale).clamp(8.0, 67.0 * scale);
        let c0 = mid + fwd * (long * 0.3 - k as f32 * long * 0.27);
        // Narrowed until its corners and its bulge stand on the lot.
        while bw > 2.0 && ![c0 + side * bw, c0 - side * bw, c0 - fwd * (bd * 1.5), c0 + fwd * (bd * 0.5)].iter().all(|p| fits(c, *p, 0.3, 0.4)) {
            bw *= 0.85;
        }
        if bw <= 2.0 || bd < 1.0 {
            continue;
        }
        shell(g, c, c0, fwd, side, bw, bd, hgt, ph + 4.0, [NEON_AMBER, NEON_PINK, NEON_CYAN][k % 3]);
        // A smaller shell back to back, as at the harbour.
        if k == 0 {
            shell(g, c, c0 - fwd * bd * 0.9, -fwd, side, bw * 0.55, bd * 0.6, hgt * 0.5, ph + 4.0, NEON_VIOLET);
        }
    }
    front_lamps(g, c, 5);
    // [r41-civic] Its name stone, the front furniture, the podium's weather,
    // poster stands for the season and a queue at the box office.
    visitor_grain(g, c, Some(Hall { poly: &podium, top: ph, flat: false, y0: 0.0, wall: kit::Wall::new(Stone, mul(pal.stone, 1.15)), glazed_front: false }), Some(pfront.at(0.0, 3.0)), "OPERA HOUSE", NEON_AMBER, 0xA82);
    let clear = kit::Clearance::of(g);
    for k in [-1.0f32, 1.0] {
        let p = pfront.at(k * (pfront.len * 0.18 + 2.0), 4.2);
        let w = wv(c, p);
        if fits(c, p, 0.8, 0.4) && clear.free(w, 0.9) {
            let along = c.frame.dir3(pfront.tangent);
            crate::props::info_board(g, w, along.z.atan2(along.x), [0.08, 0.08, 0.09], false, c.seed ^ k.to_bits() as u64);
        }
    }
    queue_lines(g, c, &pfront, -pfront.len * 0.22, 2.2, 5.0, [0.5, 0.05, 0.08]);
}

/// One sail of the opera house: a curved shell from two corners on the
/// podium (`c0 -/+ side * bw`) up to an apex leaning forward, bulging back
/// by `bd`; its rim lit in `neon`. Lot-local centre and directions.
#[allow(clippy::too_many_arguments)]
fn shell(g: &mut Geometry, c: &Ctx, c0: Vec2, fwd: Vec2, side: Vec2, bw: f32, bd: f32, h: f32, y0: f32, neon: [f32; 3]) {
    let (nu, nv) = (12usize, 9usize);
    let apex = c0 + fwd * (bd * 0.35);
    let at = |u: f32, v: f32| -> Vec3 {
        let bulge = (PI * u).sin();
        let base = c0 + side * (bw * (2.0 * u - 1.0)) - fwd * (bd * bulge);
        let v = v.min(0.985);
        let q = base.lerp(apex, v) - fwd * (bd * 0.5 * bulge * (PI * v).sin());
        // The outline narrows towards the apex in a curve, not a cone.
        let y = y0 + h * (1.0 - (1.0 - v).powf(1.35));
        w3(c, q, y)
    };
    let mid = w3(c, c0 - fwd * bd, y0 + h * 0.4);
    for i in 0..nu {
        for j in 0..nv {
            let (u0, u1) = (i as f32 / nu as f32, (i + 1) as f32 / nu as f32);
            let (v0, v1) = (j as f32 / nv as f32, (j + 1) as f32 / nv as f32);
            let q = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)];
            let centre = (q[0] + q[1] + q[2] + q[3]) * 0.25;
            let back = c.frame.dir3(-fwd);
            let out = (centre - mid).normalize_or_zero() * 0.3 + back + Vec3::Y * 0.4;
            g.part(Panel).quad_facing(q, out, rgba(mul(SAIL_WHITE, 0.94 + 0.06 * (j % 2) as f32)));
            g.part(Wood).quad_facing(q, -out, rgba([0.62, 0.42, 0.28]));
        }
    }
    // The rim: up one side, over the apex, down the other.
    let rim: Vec<Vec3> = (0..=nv).map(|j| at(0.0, j as f32 / nv as f32)).chain((0..=nv).rev().map(|j| at(1.0, j as f32 / nv as f32))).collect();
    for w in rim.windows(2) {
        g.part(Glow).tube(w[0], w[1], 0.09, 4, rgba(neon));
    }
    // Uplights at its foot.
    for u in [0.25f32, 0.5, 0.75] {
        let p = at(u, 0.0);
        g.part(Glow).boxed(p + Vec3::Y * 0.15, Vec3::splat(0.35), 0.0, rgba(WARM));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ferris_wheel_and_coaster_draw_something() {
        let pal = crate::palette::default_palette();
        let mut g = Geometry::default();
        ferris_wheel(&mut g, pal, Vec2::ZERO, 0.0, Vec2::X, 10.0);
        coaster(&mut g, Vec2::new(20.0, 0.0), 0.0, Vec2::X, 8.0, 12.0);
        assert!(g.triangle_count() > 500);
    }
}

// ── (D4) the second league: amusement park, convention centre, cathedral,
// casino resort ─────────────────────────────────────────────────────────────

/// A drop tower: a lattice mast, a ring of seats part way up, a lit crown
/// (world).
fn drop_tower(g: &mut Geometry, at: Vec2, y0: f32, h: f32) {
    let steel = [0.75, 0.76, 0.8];
    for k in 0..4 {
        let o = Vec2::from_angle(k as f32 * FRAC_PI_2 + PI / 4.0) * 1.1;
        g.part(Metal).cylinder(at + o, 0.18, 0.14, y0, y0 + h, 6, rgba(steel));
    }
    let mut y = y0 + 3.0;
    while y < y0 + h - 1.0 {
        g.part(Metal).cylinder(at, 1.25, 1.25, y, y + 0.12, 4, rgba(steel));
        y += 3.0;
    }
    let seats = y0 + h * 0.62;
    g.part(Matte).cylinder_capped(at, 2.6, 2.6, seats, seats + 1.1, 16, true, true, rgba([0.95, 0.3, 0.2]));
    g.part(Glow).cylinder(at, 2.65, 2.65, seats + 1.1, seats + 1.25, 16, rgba(NEON_AMBER));
    g.part(Matte).cylinder_capped(at, 1.6, 1.0, y0 + h, y0 + h + 1.6, 8, false, true, rgba(DARK));
    g.part(Glow).cylinder(at, 1.65, 1.65, y0 + h + 0.6, y0 + h + 0.9, 12, rgba(NEON_PINK));
    g.part(Glow).boxed(Vec3::new(at.x, y0 + h + 2.0, at.y), Vec3::splat(0.5), 0.0, rgba(NEON_RED));
}

/// A swing ride: a mast, a tilted crown and chairs hanging off it (world).
fn swing_ride(g: &mut Geometry, pal: &Palette, at: Vec2, y0: f32, r: f32) {
    g.part(Metal).cylinder(at, 0.5, 0.4, y0, y0 + 9.0, 8, rgba(SILVER));
    g.part(Tarp).cylinder_capped(at, r * 0.55, 0.3, y0 + 8.5, y0 + 10.5, 16, true, false, rgba(pal.awning(5)));
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        let top = at + Vec2::from_angle(a) * r * 0.5;
        let seat = at + Vec2::from_angle(a) * r;
        g.part(Metal).tube(Vec3::new(top.x, y0 + 8.5, top.y), Vec3::new(seat.x, y0 + 4.2, seat.y), 0.04, 3, rgba(SILVER));
        g.part(Matte).boxed(Vec3::new(seat.x, y0 + 4.0, seat.y), Vec3::new(0.6, 0.3, 0.6), a, rgba(pal.awning(k)));
    }
    let ring: Vec<Vec3> = (0..20).map(|k| { let p = at + Vec2::from_angle(k as f32 / 20.0 * TAU) * r * 0.55; Vec3::new(p.x, y0 + 8.5, p.y) }).collect();
    for k in 0..20 {
        g.part(Glow).tube(ring[k], ring[(k + 1) % 20], 0.06, 3, rgba(NEON_VIOLET));
    }
}

/// An amusement park: the midway (the sim's loop and benches), a lit gate,
/// and its rides in the clearest ground: a coaster, a ferris wheel, a drop
/// tower, a swing ride, a carousel and food stands along the way.
pub fn amusement_park(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pal = c.palette;
    let f = &c.frame;
    fill_site(g, c, Paving, 0.03, mix(pal.paving, [0.62, 0.55, 0.5], 0.35));
    let plan = c.park.as_ref();
    if let Some(plan) = plan {
        for path in &plan.paths {
            g.part(Paving).ground_strip(path, 4.0, 0.06, rgba(mul(pal.paving, 1.15)));
            // Strings of light along the midway.
            for s in path.windows(2) {
                g.part(Glow).tube(Vec3::new(s[0].x, 4.2, s[0].y), Vec3::new(s[1].x, 4.2, s[1].y), 0.04, 3, rgba(mul(NEON_AMBER, 0.8)));
            }
        }
        for (k, (p, yaw)) in plan.benches.iter().enumerate() {
            bench_world(g, *p, *yaw + FRAC_PI_2, pal.wood, DARK);
            if k % 2 == 0 {
                lamp_post_world(g, *p + Vec2::from_angle(*yaw) * -1.2, 4.4, pal.street_lamp);
            }
        }
        if let Some((at, along)) = street_gate(c, plan) {
            gate_arch_in(g, c, at + along * 1.5, along, 8.0, 7.5, [0.95, 0.85, 0.3], NEON_PINK, "FUNLAND");
        }
    }
    // A fence round it all, open at the ways in.
    perimeter_fence(g, c, 1.8, false);
    let mut taken: Vec<(Vec2, f32)> = Vec::new();
    let dir = f.along;
    // The coaster takes the most room.
    for r in [16.0f32, 12.0, 9.0] {
        if let Some(p) = free_spots(c, plan, r, &taken, 1).into_iter().next() {
            coaster(g, wv(c, p), 0.0, dir, r * 1.4, r * 1.9);
            taken.push((p, r));
            break;
        }
    }
    for r in [11.0f32, 8.0, 6.0] {
        if let Some(p) = free_spots(c, plan, r + 1.5, &taken, 1).into_iter().next() {
            ferris_wheel(g, pal, wv(c, p), 0.0, dir.perp(), r);
            taken.push((p, r + 1.5));
            break;
        }
    }
    if let Some(p) = free_spots(c, plan, 4.0, &taken, 1).into_iter().next() {
        drop_tower(g, wv(c, p), 0.0, 28.0);
        taken.push((p, 4.0));
    }
    if let Some(p) = free_spots(c, plan, 7.0, &taken, 1).into_iter().next() {
        swing_ride(g, pal, wv(c, p), 0.0, 6.0);
        taken.push((p, 6.5));
    }
    if let Some(p) = free_spots(c, plan, 5.0, &taken, 1).into_iter().next() {
        carousel(g, pal, wv(c, p), 0.0, 4.5);
        taken.push((p, 5.0));
    }
    // Food stands beside the midway.
    if let Some(plan) = plan {
        let mut k = 0;
        for path in plan.paths.iter().take(1) {
            for s in path.windows(2).step_by(3) {
                let d = (s[1] - s[0]).normalize_or_zero();
                let at = s[0].lerp(s[1], 0.5) + d.perp() * 4.5;
                if fits(c, f.to_local(at), 2.2, 0.5) && taken.iter().all(|(q, r)| q.distance(f.to_local(at)) > r + 3.0) {
                    food_stand(g, pal, at, 0.0, -d.perp(), k);
                    k += 1;
                }
                if k >= 6 {
                    break;
                }
            }
        }
    }
    for p in free_spots(c, plan, 2.5, &taken, 10) {
        tree_in(g, f, pal, p, rng.random_range(5.0..7.0), rng.random_range(1.6..2.2), mul(pal.foliage, rng.random_range(0.9..1.1)));
    }
    // [r41-civic] Its name stone, the furniture at the gate, bins and
    // boards on the midway.
    visitor_grain(g, c, None, None, "FUN PARK", NEON_PINK, 0xA84);
}

/// A convention centre: a long hall under a shallow barrel roof on steel
/// trusses, a full-height glass front lit warm, a canopy along the plaza,
/// flag poles and a big LED wall.
pub fn convention_centre(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mul(pal.paving, 1.12));
    let hall = share_rect(c, 0.5, 0.62, 0.44, 0.3);
    if hall.len() < 3 {
        return;
    }
    let (lo, hi) = bounds(&hall);
    // [r31-island] (PT31-3) Exhibition halls 13 m on the old small site, up
    // to 26 m on a real one (column-free halls 20-30 m).
    let h = grand_h(c, 13.0, 0.36, 26.0);
    let wall = [0.78, 0.8, 0.84];
    // The back and the ends, panelled; the front all glass.
    extrude(g, f, Panel, &hall, 0.0, h, wall);
    let front = Face::from_edge(Vec2::new(lo.x, lo.y), Vec2::new(hi.x, lo.y));
    let glass = pick(rng, &pal.glass);
    // The glazing as a tinted skin on the front (the doors, sign and screen
    // stand proud of it).
    front.decal(g, f, Panel, 0.0, h * 0.5, 0.03, front.len, h - 0.4, glass);
    for k in 0..((front.len / 6.0) as i32) {
        let t = -front.len * 0.5 + 3.0 + k as f32 * 6.0;
        front.bx(g, f, Metal, t, h * 0.5, 0.15, Vec3::new(0.25, h, 0.25), SILVER);
    }
    // [r41-civic] The halls' light behind the glass only after dark (by day
    // the lit sheet read as a flat tan band across the glass).
    let from = g.get(Glow).positions.len();
    front.decal(g, f, Glow, 0.0, h * 0.42, 0.06, front.len * 0.94, h * 0.6, mul(WARM, 0.45));
    mark_glow(g, from, NIGHT_MARK);
    // [r41-civic] The curtain wall's transoms every 4 m and its cast base
    // (mid), the lighter mullions between the main ones (near): it read as
    // one tinted sheet.
    g.lod(crate::surface::Lod::Mid, |g| {
        let mut y = 4.0;
        while y < h - 0.8 {
            front.bx(g, f, Metal, 0.0, y, 0.1, Vec3::new(front.len, 0.16, 0.2), mul(SILVER, 0.9));
            y += 4.0;
        }
        front.bx(g, f, Concrete, 0.0, 0.3, 0.12, Vec3::new(front.len + 0.1, 0.6, 0.3), mul(pal.concrete(0), 1.05));
        front.bx(g, f, Metal, 0.0, h - 0.2, 0.14, Vec3::new(front.len + 0.1, 0.4, 0.3), mul(SILVER, 0.8));
    });
    g.lod(crate::surface::Lod::Near, |g| {
        let k = (front.len / 1.5) as i32;
        for j in 1..k {
            let t = -front.len * 0.5 + j as f32 * 1.5;
            front.decal(g, f, Metal, t, h * 0.5, 0.075, 0.07, h - 0.8, mul(SILVER, 0.75));
        }
    });
    // A barrel roof over the hall: ribs across, sheeting between.
    let n = 10;
    let span = hi.y - lo.y;
    let arch = |t: f32| h + (span * 0.12).min(5.0) * (1.0 - (2.0 * t - 1.0).powi(2));
    for i in 0..n {
        let (v0, v1) = (lo.y + span * i as f32 / n as f32, lo.y + span * (i + 1) as f32 / n as f32);
        let (y0, y1) = (arch(i as f32 / n as f32), arch((i + 1) as f32 / n as f32));
        let q = [w3(c, Vec2::new(lo.x, v0), y0), w3(c, Vec2::new(lo.x, v1), y1), w3(c, Vec2::new(hi.x, v1), y1), w3(c, Vec2::new(hi.x, v0), y0)];
        g.part(Metal).quad_facing(q, Vec3::Y, rgba(mul(SILVER, 0.9)));
    }
    // [r41-civic] The barrel's ends closed: the walls stopped at the eaves
    // and the sky showed between them and the roof (up to 5 m), and each
    // carries a glazed lunette.
    for (u, s) in [(lo.x, -1.0f32), (hi.x, 1.0)] {
        let out = f.dir3(Vec2::X * s);
        let base = |d: f32| w3(c, Vec2::new(u + s * d, (lo.y + hi.y) * 0.5), h);
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let p = |t: f32, d: f32| w3(c, Vec2::new(u + s * d, lo.y + span * t), arch(t));
            g.part(Panel).tri_facing(base(0.0), p(t0, 0.0), p(t1, 0.0), out, rgba(wall));
            // The lunette: the same fan drawn 70 % of the way up, in glass.
            let q = |t: f32| base(0.05) + (p(t, 0.05) - base(0.05)) * 0.7;
            g.part(Glass).tri_facing(base(0.05), q(t0), q(t1), out, rgba(glass));
        }
    }
    let ribs = ((hi.x - lo.x) / 8.0).ceil() as i32;
    for k in 0..=ribs {
        let u = lo.x + (hi.x - lo.x) * k as f32 / ribs as f32;
        let mut prev = w3(c, Vec2::new(u, lo.y), arch(0.0) + 0.3);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let p = w3(c, Vec2::new(u, lo.y + span * t), arch(t) + 0.3);
            g.part(Metal).tube(prev, p, 0.18, 4, rgba(DARK));
            prev = p;
        }
    }
    // The roof's lit edge over the front.
    g.part(Glow).tube(w3(c, Vec2::new(lo.x, lo.y - 0.2), h + 0.1), w3(c, Vec2::new(hi.x, lo.y - 0.2), h + 0.1), 0.12, 4, rgba(NEON_CYAN));
    // The canopy along the plaza and its columns.
    let canopy_d = ((lo.y - bounds(&c.poly).0.y) * 0.6).clamp(3.0, 9.0);
    front.bx(g, f, Metal, 0.0, 5.2, canopy_d * 0.5, Vec3::new(front.len * 0.8, 0.4, canopy_d), mul(SILVER, 0.95));
    front.decal(g, f, Glow, 0.0, 5.0, canopy_d + 0.05, front.len * 0.78, 0.15, NEON_CYAN);
    for k in 0..5 {
        let t = (k as f32 / 4.0 - 0.5) * front.len * 0.75;
        let p = front.at(t, canopy_d - 0.6);
        g.part(Metal).cylinder(wv(c, p), 0.22, 0.22, 0.0, 5.0, 6, rgba(SILVER));
    }
    entrance(g, c, rng, &front, 0.0, (10.0f32).min(front.len * 0.4), 4.5);
    marquee(g, c, rng, &front, 0.0, h + 1.6, (front.len * 0.45).min(26.0), 1.6, NEON_CYAN);
    led_screen(g, c, rng, &front, front.len * 0.32, h * 0.6, (front.len * 0.18).min(10.0), h * 0.4);
    // Flag poles across the plaza.
    let flags = [NEON_PINK, NEON_AMBER, NEON_GREEN, NEON_VIOLET, NEON_CYAN, NEON_RED];
    for k in 0..6 {
        let t = (k as f32 / 5.0 - 0.5) * front.len * 0.85;
        let p = front.at(t, canopy_d + 3.0);
        if !fits(c, p, 0.5, 0.4) {
            continue;
        }
        let w = wv(c, p);
        g.part(Metal).cylinder(w, 0.08, 0.06, 0.0, 9.0, 5, rgba(SILVER));
        g.part(Tarp).boxed(Vec3::new(w.x, 8.2, w.y) + f.dir3(Vec2::X) * 0.8, Vec3::new(1.5, 1.0, 0.03), f.yaw(), rgba(mul(flags[k], 0.35)));
    }
    front_lamps(g, c, 5);
    // [r41-civic] Its name stone, the front furniture, the hall's weather
    // and plant, banners for the show on the sides, a taxi rank plate and
    // the queue for the doors.
    visitor_grain(g, c, Some(Hall { poly: &hall, top: h, flat: false, y0: 0.0, wall: kit::Wall::new(Panel, wall), glazed_front: true }), Some(front.at(0.0, 3.0)), "CONVENTION CENTER", NEON_CYAN, 0xA86);
    for (i, side) in c.faces(&hall).iter().filter(|fc| !fc.is_front && fc.out.y.abs() < 0.5 && fc.len > 12.0).enumerate() {
        kit::banners(g, c, side, 0.0, h - 1.5, (h * 0.4).min(8.0), 4, 3.0, &[[0.08, 0.25, 0.5], [0.85, 0.5, 0.08], [0.9, 0.9, 0.88]], 0xA87 ^ i as u64);
    }
    queue_lines(g, c, &front, front.len * 0.28, canopy_d * 0.5 + 0.6, 6.0, [0.08, 0.25, 0.5]);
    let tp = front.at(-front.len * 0.42, canopy_d + 1.6);
    if fits(c, tp, 0.5, 0.3) {
        let along = c.frame.dir3(front.tangent);
        crate::props::sign_post(g, wv(c, tp), along.z.atan2(along.x), 2.6, 0.9, 0.45, [0.9, 0.75, 0.1], [0.2, 0.2, 0.22]);
    }
}

/// A cathedral: a stone nave with buttresses down its sides, twin west
/// towers with spires at the front, a lantern over the crossing, a rose
/// window that glows at night, and a square before the doors.
pub fn cathedral(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mul(pal.stone, 0.95));
    let stone = mix(pal.stone, [0.78, 0.74, 0.66], 0.5);
    let (blo, bhi) = bounds(&c.poly);
    // The nave runs back from the front, across the middle of the site.
    let nave = share_rect(c, 0.5, 0.6, 0.16, 0.34);
    if nave.len() < 3 {
        return;
    }
    let (lo, hi) = bounds(&nave);
    // [r31-island] (PT31-3) The nave's walls 16 m on the old small site, up
    // to 30 m on a real one (Notre-Dame's vault 33 m, its towers 69 m).
    let wall_h = grand_h(c, 16.0, 0.4, 30.0);
    block(g, c, Stone, &nave, 0.0, wall_h, stone);
    // A pitched roof of dark lead along the nave.
    let ridge = wall_h + (hi.x - lo.x) * 0.55;
    let mid_u = (lo.x + hi.x) * 0.5;
    for (u0, side) in [(lo.x, -1.0f32), (hi.x, 1.0)] {
        let q = [w3(c, Vec2::new(u0, lo.y), wall_h), w3(c, Vec2::new(u0, hi.y), wall_h), w3(c, Vec2::new(mid_u, hi.y), ridge), w3(c, Vec2::new(mid_u, lo.y), ridge)];
        let n = Vec3::new(f.dir3(Vec2::X).x * side, 0.8, f.dir3(Vec2::X).z * side).normalize();
        g.part(Metal).quad_facing(q, n, rgba([0.28, 0.32, 0.36]));
        // [r41-civic] The lead in rolls up the slope (mid).
        kit::roof_seams(g, c, q, n, 1.2, 0.1, [0.2, 0.23, 0.26], 0xA89 ^ (side > 0.0) as u64);
    }
    for v0 in [lo.y, hi.y] {
        let out = if v0 == lo.y { -1.0 } else { 1.0 };
        g.part(Stone).tri_facing(w3(c, Vec2::new(lo.x, v0), wall_h), w3(c, Vec2::new(hi.x, v0), wall_h), w3(c, Vec2::new(mid_u, v0), ridge), f.dir3(Vec2::Y * out), rgba(stone));
    }
    // Transepts across, two thirds of the way back.
    let cross_v = lo.y + (hi.y - lo.y) * 0.62;
    let tw = (hi.y - lo.y) * 0.1;
    let transept = fit_inside(c, &rect(mid_u, cross_v, (hi.x - lo.x) * 1.15, tw));
    block(g, c, Stone, &transept, 0.0, wall_h * 0.9, stone);
    // [r41-civic] The transept's arms in stone courses with a tall lancet
    // set deep in each end and each side, dark by day and lit after dark like the nave's: they were
    // blank blocks, a dark box beside the front from the street. Only the
    // pieces outside the nave, and only square faces (one clipped to the
    // lot can run askew).
    if transept.len() >= 3 {
        let (tlo, thi) = bounds(&transept);
        let tt = wall_h * 0.9;
        let wall = kit::Wall::new(Stone, stone);
        for face in c.faces(&transept) {
            let segs: Vec<Face> = if face.out.x.abs() > 0.99 {
                if face.len > 2.5 && (face.a.x < lo.x - 0.1 || face.a.x > hi.x + 0.1) { vec![face] } else { vec![] }
            } else if face.out.y.abs() > 0.99 {
                let y = face.a.y;
                [(tlo.x, lo.x), (hi.x, thi.x)].iter().filter(|(x0, x1)| x1 - x0 > 2.5).map(|(x0, x1)| Face::new(Vec2::new(*x0, y), Vec2::new(*x1, y), face.out)).collect()
            } else {
                vec![]
            };
            for sf in segs {
                kit::wall_finish(g, c, &sf, 0.0, tt - 0.5, 6.0, wall, 0xA8B ^ ((sf.mid().x * 8.0) as i64 as u64) ^ ((sf.mid().y * 8.0) as i64 as u64) << 12);
                let ww = (sf.len * 0.3).clamp(1.0, 2.0);
                let wh = (tt * 0.55).min(tt - 3.0);
                sf.glaze(g, c, 0.0, tt * 0.5, crate::depth::PANE, ww, wh, Pane::Dark);
                let from = g.get(Glow).colors.len();
                sf.decal(g, f, Glow, 0.0, tt * 0.5, 0.06, ww, wh, [0.6, 0.35, 1.1]);
                mark_glow(g, from, NIGHT_MARK);
                kit::deep_opening(g, c, &sf, 0.0, tt * 0.5, ww, wh, 0.25, mul(stone, 0.85), wall, false);
            }
        }
    }
    // The lantern over the crossing.
    let crossing = Vec2::new(mid_u, cross_v);
    if let Some(lr) = fit_radius(c, crossing, 3.2, 1.2) {
        g.part(Stone).cylinder_capped(wv(c, crossing), lr, lr, ridge - 1.0, ridge + 6.0, 8, false, true, rgba(stone));
        g.part(Glow).cylinder(wv(c, crossing), lr + 0.05, lr + 0.05, ridge + 2.0, ridge + 4.0, 8, rgba(mul(WARM, 0.9)));
        g.part(Metal).cylinder_capped(wv(c, crossing), lr * 0.94, 0.05, ridge + 6.0, ridge + 14.0, 8, false, false, rgba([0.3, 0.36, 0.4]));
    }
    // Buttresses down both sides, tall windows glowing between them.
    // [r41-civic] The buttresses stand between the bays (they stood in
    // front of the windows' middles), each window set deep in the stone
    // under its head.
    let bays = ((hi.y - lo.y) / 6.0).floor().max(3.0) as i32;
    let bay = (hi.y - lo.y) / bays as f32;
    // (Not at the nave's ends: the west towers and the wall's own pipes
    // and cabinets stand there.)
    for k in 1..bays {
        let v = lo.y + k as f32 * bay;
        for (u, s) in [(lo.x, -1.0f32), (hi.x, 1.0)] {
            let p = Vec2::new(u + s * 1.2, v);
            if fits(c, p, 0.6, 0.2) {
                f.bx(g, Stone, p.x, wall_h * 0.4, p.y, Vec3::new(2.4, wall_h * 0.8, 1.0), mul(stone, 0.9));
            }
        }
    }
    for k in 0..bays {
        let v = lo.y + (k as f32 + 0.5) * bay;
        for (u, s) in [(lo.x, -1.0f32), (hi.x, 1.0)] {
            let side = Face::new(Vec2::new(u, v - 2.0), Vec2::new(u, v + 2.0), Vec2::X * s);
            // [r41-civic] Dark leaded glass by day, the colored light only
            // after dark (by day a violet bar).
            side.glaze(g, c, 0.0, wall_h * 0.5, crate::depth::PANE, 1.6, wall_h * 0.55, Pane::Dark);
            let from = g.get(Glow).colors.len();
            side.decal(g, f, Glow, 0.0, wall_h * 0.5, 0.06, 1.6, wall_h * 0.55, [0.6, 0.35, 1.1]);
            mark_glow(g, from, NIGHT_MARK);
            kit::deep_opening(g, c, &side, 0.0, wall_h * 0.5, 1.6, wall_h * 0.55, 0.25, mul(stone, 0.85), kit::Wall::new(Stone, stone), false);
        }
    }
    // The west front: twin towers and their spires, the rose window and
    // the doors.
    let tower_w = ((hi.x - lo.x) * 0.38).clamp(4.0, 9.0f32.max(wall_h * 0.45));
    let th = wall_h + 18.0f32.max(wall_h * 1.25);
    // Where the towers stand once fitted to the lot (a tower pushed in off
    // the lot's edge can meet the other, their fronts in one line): the
    // second one's stone gets no courses if it meets the first.
    let mut placed: Vec<(Vec2, Vec2)> = Vec::new();
    for s in [-1.0f32, 1.0] {
        let cu = mid_u + s * ((hi.x - lo.x) * 0.5 + tower_w * 0.35);
        let t = fit_inside(c, &rect(cu, lo.y + tower_w * 0.5, tower_w * 0.5, tower_w * 0.5));
        if t.len() < 3 {
            continue;
        }
        block(g, c, Stone, &t, 0.0, th, stone);
        let (tl, thi) = bounds(&t);
        let meets = placed.iter().any(|(a, b)| tl.x < b.x + 0.1 && thi.x > a.x - 0.1 && tl.y < b.y + 0.1 && thi.y > a.y - 0.1);
        placed.push((tl, thi));
        let tc = (tl + thi) * 0.5;
        let r = (thi.x - tl.x).min(thi.y - tl.y) * 0.45;
        g.part(Stone).cylinder_capped(wv(c, tc), r, 0.15, th, th + 16.0, 8, false, false, rgba(mul(stone, 0.95)));
        g.part(Glow).cylinder(wv(c, tc), r + 0.05, r + 0.05, th - 0.4, th - 0.1, 8, rgba(NEON_AMBER));
        // Belfry openings. [r41-civic] By day dark and louvered (they were
        // flat lit squares), lit only after dark; the towers' stone in
        // courses, and a lancet set deep in each stage below the belfry.
        let faces = c.faces(&t);
        let n = faces.len();
        for (i, face) in faces.iter().enumerate() {
            // A tower clipped to the lot can have two edges in one line;
            // their courses would overlap at the joint, so neither gets them.
            let lined = n > 1 && [faces[(i + n - 1) % n].out, faces[(i + 1) % n].out].iter().any(|o| o.dot(face.out) > 0.999);
            if face.len > 2.0 {
                let bw = face.len * 0.35;
                face.decal(g, f, Matte, 0.0, th - 4.0, 0.04, bw, 3.5, [0.06, 0.06, 0.07]);
                let from = g.get(Glow).colors.len();
                face.decal(g, f, Glow, 0.0, th - 4.0, 0.06, bw, 3.5, mul(WARM, 0.7));
                mark_glow(g, from, NIGHT_MARK);
                g.lod(crate::surface::Lod::Mid, |g| {
                    for k in 0..6 {
                        face.bx(g, f, Metal, 0.0, th - 5.55 + k as f32 * 0.55, 0.1, Vec3::new(bw - 0.1, 0.07, 0.06), mul(stone, 0.55));
                    }
                });
                kit::deep_opening(g, c, face, 0.0, th - 4.0, bw, 3.5, 0.25, mul(stone, 0.85), kit::Wall::new(Stone, stone), false);
                // A front's courses stop at the nave's west wall, which has
                // its own (`visitor_grain`) in the same plane.
                let course = if face.out.dot(Vec2::new(0.0, -1.0)) > 0.999 && (face.a.y - lo.y).abs() < 0.05 {
                    let (x0, x1) = if s < 0.0 { (face.a.x.min(face.b.x), lo.x - 0.1) } else { (hi.x + 0.1, face.a.x.max(face.b.x)) };
                    (x1 - x0 > 1.0).then(|| Face::new(Vec2::new(x0, lo.y), Vec2::new(x1, lo.y), face.out))
                } else {
                    Some(*face)
                };
                if let (Some(cf), false, false) = (course, lined, meets) {
                    kit::wall_finish(g, c, &cf, 0.0, th - 6.5, 6.0, kit::Wall::new(Stone, stone), 0xA8A ^ (s > 0.0) as u64 ^ (cf.len * 16.0) as u64);
                }
                if c.reach_out(face) > -0.25 {
                    let mut y = 7.5;
                    while y + 2.0 < th - 7.0 {
                        face.glaze(g, c, 0.0, y, crate::depth::PANE, 0.8, 3.0, Pane::Dark);
                        kit::deep_opening(g, c, face, 0.0, y, 0.8, 3.0, 0.18, mul(stone, 0.85), kit::Wall::new(Stone, stone), true);
                        y += 9.0;
                    }
                }
            }
        }
        g.part(Metal).cylinder(wv(c, tc), 0.08, 0.08, th + 16.0, th + 18.0, 4, rgba([0.85, 0.75, 0.4]));
    }
    let west = Face::from_edge(Vec2::new(lo.x, lo.y), Vec2::new(hi.x, lo.y));
    let rose_y = wall_h * 0.66;
    let rose_r = ((hi.x - lo.x) * 0.28).clamp(1.5, 4.0);
    let rose = wv(c, west.at(0.0, 0.08));
    let out3 = f.dir3(west.out);
    let side3 = f.dir3(west.tangent);
    let centre = Vec3::new(rose.x, rose_y, rose.y);
    let colors = [NEON_VIOLET, NEON_CYAN, NEON_PINK, NEON_AMBER];
    for k in 0..16 {
        let a0 = k as f32 / 16.0 * TAU;
        let a1 = (k + 1) as f32 / 16.0 * TAU;
        let p0 = centre + (side3 * a0.cos() + Vec3::Y * a0.sin()) * rose_r;
        let p1 = centre + (side3 * a1.cos() + Vec3::Y * a1.sin()) * rose_r;
        g.part(Glow).tri_facing(centre + out3 * 0.02, p0, p1, out3, rgba(mul(colors[k % 4], 0.55)));
        g.part(Stone).tube(centre, p0, 0.08, 3, rgba(stone));
        g.part(Stone).tube(p0, p1, 0.12, 3, rgba(stone));
    }
    entrance(g, c, rng, &west, 0.0, ((hi.x - lo.x) * 0.4).min(5.0), 6.0);
    west.decal(g, f, Glow, 0.0, 6.4, 0.1, ((hi.x - lo.x) * 0.42).min(5.4), 0.15, NEON_AMBER);
    // The square: a fountain and lamps.
    let sq = Vec2::new(mid_u, (blo.y + lo.y) * 0.5);
    if let Some(r) = fit_radius(c, sq, 3.0, 1.5) {
        if sq.y < lo.y - r - 1.0 {
            g.part(Stone).cylinder_capped(wv(c, sq), r, r, 0.0, 0.6, 16, false, true, rgba(stone));
            g.part(Matte).ground_polygon(&(0..16).map(|k| wv(c, sq) + Vec2::from_angle(k as f32 / 16.0 * TAU) * (r - 0.3)).collect::<Vec<_>>(), 0.62, rgba(WATER));
            neon_ring(g, c, sq, r + 0.05, 0.6, NEON_CYAN);
        }
    }
    let _ = bhi;
    front_lamps(g, c, 4);
    // [r41-civic] The weather on its stone (streaks down from the eaves,
    // pipes and dirt on the aisles), the front furniture, and the notice
    // board of services by the west door.
    visitor_grain(g, c, Some(Hall { poly: &nave, top: wall_h, flat: false, y0: 0.0, wall: kit::Wall::new(Stone, stone), glazed_front: false }), Some(west.at(0.0, 3.0)), "", NEON_VIOLET, 0xA88);
    let bp = west.at(((hi.x - lo.x) * 0.4).min(5.0) * 0.5 + 2.6, 2.2);
    if fits(c, bp, 0.9, 0.3) {
        let clear = kit::Clearance::of(g);
        let w = wv(c, bp);
        if clear.free(w, 0.9) {
            let along = c.frame.dir3(west.tangent);
            crate::props::info_board(g, w, along.z.atan2(along.x), [0.12, 0.08, 0.06], false, c.seed ^ 0xA89);
        }
    }
}

/// A casino resort: a curved hotel tower of glass over a podium of neon,
/// the casino floor behind a lit facade, a porte-cochère, a pool deck with
/// palms and a tall sign.
pub fn casino_resort(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    forecourt(g, c, mix(pal.paving, [0.3, 0.25, 0.32], 0.5));
    let podium = share_rect(c, 0.5, 0.55, 0.44, 0.3);
    if podium.len() < 3 {
        return;
    }
    let (lo, hi) = bounds(&podium);
    let ph = 9.0;
    block(g, c, Panel, &podium, 0.0, ph, [0.16, 0.12, 0.2]);
    let front = Face::from_edge(Vec2::new(lo.x, lo.y), Vec2::new(hi.x, lo.y));
    // The facade: bands of neon up the podium.
    let bands = [NEON_PINK, NEON_AMBER, NEON_VIOLET];
    for (k, col) in bands.iter().enumerate() {
        front.decal(g, f, Glow, 0.0, 2.0 + k as f32 * 2.6, 0.06, front.len * 0.96, 0.22, *col);
    }
    for face in c.faces(&podium) {
        if face.len > 4.0 && !face.is_front {
            face.decal(g, f, Glow, 0.0, ph - 0.6, 0.05, face.len * 0.9, 0.18, NEON_PINK);
            // [r41-civic] The gaming floor's smoked glass, a ribbon set deep
            // in the cladding.
            if face.len > 10.0 {
                kit::deep_band(g, c, rng, &face, ph * 0.45, face.len * 0.7, 2.4, kit::Wall::new(Panel, [0.16, 0.12, 0.2]));
            }
        }
    }
    entrance(g, c, rng, &front, -front.len * 0.15, (8.0f32).min(front.len * 0.3), 4.5);
    marquee(g, c, rng, &front, front.len * 0.18, ph - 2.6, (front.len * 0.4).min(20.0), 2.0, NEON_AMBER);
    // The porte-cochère over the drive.
    let pc = front.at(-front.len * 0.15, 4.5);
    let pw = 12.0f32.min(front.len * 0.4);
    let corners = [-1.0f32, 1.0].map(|s| [front.at(-front.len * 0.15 + s * pw * 0.5, 1.0), front.at(-front.len * 0.15 + s * pw * 0.5, 8.0)]);
    if corners.iter().flatten().all(|p| fits(c, *p, 0.0, 0.3)) {
        front.bx(g, f, Metal, -front.len * 0.15, 5.2, 4.5, Vec3::new(pw, 0.5, 7.0), [0.85, 0.7, 0.3]);
        for s in [-1.0f32, 1.0] {
            let p = front.at(-front.len * 0.15 + s * (pw * 0.5 - 0.6), 7.5);
            if fits(c, p, 0.4, 0.2) {
                g.part(Metal).cylinder(wv(c, p), 0.3, 0.3, 0.0, 5.0, 6, rgba([0.85, 0.7, 0.3]));
            }
        }
    }
    let _ = pc;
    // The hotel tower: a crescent of glass on the podium's back half.
    let (pu, pv) = ((lo.x + hi.x) * 0.5, lo.y + (hi.y - lo.y) * 0.65);
    let rw = (hi.x - lo.x) * 0.36;
    let rd = ((hi.y - lo.y) * 0.22).max(4.0);
    let th = 58.0;
    let glass = pick(rng, &pal.glass);
    let arc: Vec<Vec2> = (0..=12).map(|k| { let a = PI * (k as f32 / 12.0); Vec2::new(pu - a.cos() * rw, pv + a.sin() * rd) }).collect();
    let inner: Vec<Vec2> = arc.iter().rev().map(|p| Vec2::new(p.x, p.y + ((p.x - pu) / rw).powi(2).mul_add(-rd * 0.6, rd * 0.6) - 6.0)).collect();
    let mut tower: Vec<Vec2> = arc.clone();
    tower.extend(inner);
    let tower = fit_inside(c, &tower);
    if tower.len() >= 3 {
        extrude(g, f, Glass, &tower, ph, ph + th, glass);
        ground(g, f, Panel, &tower, ph + th, [0.2, 0.18, 0.24]);
        // [r41-civic] The crescent is laid clockwise, so its edges' `out`
        // looked in: the lit floors lay inside the glass. Faced out now.
        let area2: f32 = (0..tower.len()).map(|i| { let (a, b) = (tower[i], tower[(i + 1) % tower.len()]); a.x * b.y - b.x * a.y }).sum();
        let out_faces: Vec<Face> = c.faces(&tower).into_iter().map(|fc| if area2 < 0.0 { fc.reversed() } else { fc }).collect();
        // Floors lit warm, a crown of light.
        for face in out_faces.iter() {
            if face.len > 1.5 {
                let mut y = ph + 3.0;
                while y < ph + th - 2.0 {
                    if rng.random_bool(0.55) {
                        face.decal(g, f, Glow, 0.0, y, 0.04, face.len * 0.9, 1.1, mul(WARM, 0.55));
                    }
                    y += 3.4;
                }
                face.decal(g, f, Glow, 0.0, ph + th - 0.6, 0.05, face.len, 0.4, NEON_AMBER);
            }
        }
        // [r41-civic] The tower's skin as a curtain wall reads from a few
        // blocks (a glass sheet with lit stripes before): the floors' slab
        // edges standing proud between the lit bands, bronze mullion fins
        // every 1.6 m, and a crown screen 3 m over the roof on the
        // crescent's outer face (the screen in the base: it is the outline).
        // The crescent's outer faces are picked by where they stand and
        // face (not by index: `fit_inside` may clip the ring): past the
        // arc's chord (v > pv) and facing away from its center.
        let bronze = [0.42, 0.33, 0.2];
        let hub = Vec2::new(pu, pv);
        for face in out_faces.iter() {
            if face.len <= 1.5 {
                continue;
            }
            let mid = face.mid();
            if mid.y > pv + 0.01 && face.out.dot(mid - hub) > 0.0 {
                face.bx(g, f, Metal, 0.0, ph + th + 1.5, -0.1, Vec3::new(face.len + 0.05, 3.0, 0.2), mul(glass, 0.7));
            }
            g.lod(crate::surface::Lod::Mid, |g| {
                let mut y = ph + 4.7;
                while y < ph + th - 1.0 {
                    face.bx(g, f, Panel, 0.0, y, 0.06, Vec3::new(face.len + 0.04, 0.4, 0.24), [0.2, 0.18, 0.24]);
                    y += 3.4;
                }
                let k = (face.len / 1.6).round().max(1.0) as i32;
                for j in 0..k {
                    let t = -face.len * 0.5 + (j as f32 + 0.5) * face.len / k as f32;
                    face.bx(g, f, Metal, t, ph + th * 0.5, 0.13, Vec3::new(0.1, th, 0.32), bronze);
                }
            });
        }
    }
    // The pool deck on the podium's roof, palms round it.
    let pool = fit_inside(c, &rect(pu, lo.y + (hi.y - lo.y) * 0.22, (hi.x - lo.x) * 0.25, (hi.y - lo.y) * 0.1));
    if pool.len() >= 3 {
        ground(g, f, Matte, &pool, ph + 0.08, [0.15, 0.6, 0.75]);
        let (plo, phi) = bounds(&pool);
        neon_line(g, c, &[plo, Vec2::new(phi.x, plo.y), phi, Vec2::new(plo.x, phi.y)], ph + 0.15, true, NEON_CYAN);
        for k in 0..4 {
            let p = Vec2::new(if k % 2 == 0 { plo.x - 1.5 } else { phi.x + 1.5 }, if k < 2 { plo.y } else { phi.y });
            if fits(c, p, 3.6, 0.3) {
                crate::trees::tree(g, wv(c, p), ph, Species::Palm, 6.0, 3.2, pal.bark, mul(pal.foliage, 1.1));
            }
        }
    }
    // The tall sign at the corner of the forecourt.
    let sp = Vec2::new(lo.x + 2.0, (bounds(&c.poly).0.y + lo.y) * 0.5);
    if fits(c, sp, 1.2, 0.3) {
        let w = wv(c, sp);
        g.part(Metal).cylinder(w, 0.6, 0.6, 0.0, 16.0, 8, rgba(DARK));
        let face_dir = f.dir3(Vec2::new(0.0, -1.0));
        let yaw = f.yaw();
        g.part(Matte).boxed(Vec3::new(w.x, 13.0, w.y), Vec3::new(5.0, 6.0, 0.6), yaw, rgba(DARK));
        for (k, col) in [NEON_AMBER, NEON_PINK, NEON_CYAN, NEON_VIOLET].iter().enumerate() {
            g.part(Glow).boxed(Vec3::new(w.x, 10.8 + k as f32 * 1.4, w.y) + face_dir * 0.32, Vec3::new(4.2, 0.9, 0.05), yaw, rgba(*col));
        }
        g.part(Glow).boxed(Vec3::new(w.x, 16.6, w.y), Vec3::new(1.4, 1.4, 1.4), PI / 4.0, rgba(NEON_AMBER));
    }
    front_lamps(g, c, 4);
    // [r41-civic] The podium's weather and plant behind the pool, the front
    // furniture, the valet stand and red ropes at the doors, flags of the
    // house, a taxi rank plate.
    visitor_grain(g, c, Some(Hall { poly: &podium, top: ph, flat: false, y0: 0.0, wall: kit::Wall::new(Panel, [0.16, 0.12, 0.2]), glazed_front: false }), Some(pc), "", NEON_AMBER, 0xA8A);
    queue_lines(g, c, &front, -front.len * 0.15 + pw * 0.5 + 3.0, 2.0, 4.0, [0.6, 0.04, 0.06]);
    let vp = front.at(-front.len * 0.15 - pw * 0.5 - 1.2, 5.0);
    if fits(c, vp, 0.6, 0.3) {
        let w = wv(c, vp);
        g.lod(crate::surface::Lod::Near, |g| {
            g.part(Wood).boxed(Vec3::new(w.x, 0.55, w.y), Vec3::new(0.7, 1.1, 0.5), f.yaw(), rgba([0.35, 0.12, 0.08]));
            g.part(Metal).boxed(Vec3::new(w.x, 1.12, w.y), Vec3::new(0.8, 0.04, 0.6), f.yaw(), rgba([0.75, 0.6, 0.25]));
        });
    }
    kit::flags(g, c, &front, front.len * 0.25, 6.5, 3, 3.0, 10.0);
    let tp = front.at(front.len * 0.42, 6.0);
    if fits(c, tp, 0.5, 0.3) {
        let along = c.frame.dir3(front.tangent);
        crate::props::sign_post(g, wv(c, tp), along.z.atan2(along.x), 2.6, 0.9, 0.45, [0.9, 0.75, 0.1], [0.2, 0.2, 0.22]);
    }
}

impl super::Style {
    /// [r41-civic] The service whose grounds plan a style walks (its paths,
    /// gates and beds come from the plan the sim lays out for the service):
    /// what a preview, the building viewer and the tests pass as
    /// `Extras::service` to draw it as the city does. `None` for a style
    /// without grounds.
    pub fn grounds_service(self) -> Option<nd_sim::ServiceKind> {
        use nd_sim::ServiceKind as K;
        match self {
            super::Style::GrandPark => Some(K::GrandPark),
            super::Style::Zoo => Some(K::Zoo),
            super::Style::BotanicalGarden => Some(K::BotanicalGarden),
            super::Style::PleasurePier => Some(K::Pier),
            super::Style::AmusementPark => Some(K::AmusementPark),
            _ => None,
        }
    }
}

// ── [r41-civic] the visitors' grain ─────────────────────────────────────────

/// The main building of an attraction as the grain sees it: its outline
/// (lot-local), the height of its walls and whether its roof is flat
/// enough for plant.
struct Hall<'a> {
    poly: &'a [Vec2],
    top: f32,
    flat: bool,
    /// [r41-civic] Its walls' foot and material, for the courses, panels
    /// and joints drawn on them and the stains that fade into them.
    y0: f32,
    wall: kit::Wall,
    /// The front is a glass curtain wall (its own mullions and transoms):
    /// no coping streaks or wall courses on it (light streaks over the dark
    /// glass hung like icicles under the roof band).
    glazed_front: bool,
}

/// [r41-civic] What a landmark that crowds come to wears, on top of its
/// own design: its name on a stone at the street corner (lit letters, read
/// at night across the square), the street furniture along its front
/// (`civic_kit::forecourt_furniture`: benches, bins, bike hoops with bikes,
/// a map board), the main building's weather (streaks down from the
/// coping, rainwater pipes, meter cabinets, dirt at the foot) and the plant
/// on a flat roof; on grounds from a plan, a bin by every other bench, the
/// map board at the gates and litter on cheap land. All hashed from the
/// seed, in the shared bands.
fn visitor_grain(g: &mut Geometry, c: &Ctx, hall: Option<Hall>, door: Option<Vec2>, name: &str, neon: [f32; 3], salt: u64) {
    let f = &c.frame;
    let pal = c.palette;
    if let Some(h) = &hall {
        for (i, face) in c.faces(h.poly).iter().enumerate() {
            if face.len < 4.0 {
                continue;
            }
            let k = salt ^ (i as u64) << 8;
            if h.glazed_front && face.is_front {
                continue;
            }
            kit::wall_finish(g, c, face, h.y0, h.top - 0.2, 4.5, h.wall, k ^ 0x42);
            kit::coping_streaks(g, c, face, h.top, (h.top * 0.18).clamp(0.6, 1.6), h.wall, k);
            if !face.is_front && face.len > 7.0 {
                kit::wall_services(g, c, face, h.top, 0.9, h.wall, k ^ 0x40);
            }
        }
        if h.flat {
            kit::roof_plant(g, c, h.poly, h.top, salt ^ 0x41);
        }
    }
    // The name stone at a front corner, where nothing stands.
    let front = c.front_face(&c.lot_poly);
    if front.len > 16.0 && !name.is_empty() {
        let clear = kit::Clearance::of(g);
        let w = (name.len() as f32 * 0.42 + 1.0).min(front.len * 0.3);
        let first = if kit::h01(c, salt ^ 0x42) < 0.5 { -1.0f32 } else { 1.0 };
        for s in [first, -first] {
            let t = s * (front.len * 0.5 - w * 0.5 - 1.6);
            let p = front.at(t, -2.0);
            let ok = [-0.5f32, 0.0, 0.5].iter().all(|k| {
                let q = p + front.tangent * w * *k;
                c.inside_local(q) && distance_to_boundary(q, &c.lot_poly) > 1.0 && clear.free(f.to_world(q.x, q.y), 0.7)
            });
            if !ok {
                continue;
            }
            let stone = mul(pal.stone, 0.55);
            let slab = Face::new(p - front.tangent * (w * 0.5), p + front.tangent * (w * 0.5), front.out);
            g.lod(crate::surface::Lod::Mid, |g| {
                slab.bx(g, f, Stone, 0.0, 0.6, 0.0, Vec3::new(w, 1.2, 0.5), stone);
                slab.bx(g, f, Stone, 0.0, 0.06, 0.0, Vec3::new(w + 0.3, 0.12, 0.8), mul(stone, 0.8));
            });
            // Grounds (a garden, a park, a zoo) carry bronze letters (Mid):
            // lit ones in the base put a big garden over its triangle budget.
            let lit = c.park.is_none();
            kit::lettering(g, c, &slab, 0.0, 0.72, 0.27, w - 0.5, 0.42, name, if lit { neon } else { pal.bronze }, lit);
            break;
        }
    }
    kit::forecourt_furniture(g, c, 2.6, door, salt ^ 0x43);
    // The grounds of a plan: bins by the benches, the gates' map boards.
    if let Some(plan) = c.park.as_ref() {
        let mut clear = kit::Clearance::of(g);
        for (i, (b, facing)) in plan.benches.iter().enumerate() {
            if i % 2 == 1 {
                continue;
            }
            let side = Vec2::from_angle(*facing).perp();
            let p = *b + side * 1.4;
            if c.inside_local(f.to_local(p)) && clear.free(p, 0.35) {
                crate::props::bin(g, p, mul(pal.steel, 0.5));
                clear.take(p, 0.35);
                if c.tier == nd_sim::Tier::Low {
                    crate::props::litter(g, p, 1.2, 4, c.seed ^ salt ^ i as u64);
                }
            }
        }
        for (i, e) in plan.entrances.iter().enumerate() {
            let Some(path) = plan.paths.iter().find(|p| p.first().is_some_and(|q| q.distance(*e) < 3.0) && p.len() >= 2) else { continue };
            let dir = (path[1] - path[0]).normalize_or_zero();
            let p = *e + dir * 3.0 + dir.perp() * 3.2;
            if c.inside_local(f.to_local(p)) && distance_to_boundary(f.to_local(p), &c.lot_poly) > 1.0 && clear.free(p, 0.9) {
                crate::props::info_board(g, p, dir.perp().to_angle(), [0.1, 0.14, 0.13], true, c.seed ^ i as u64);
                clear.take(p, 0.9);
            }
        }
    }
}

/// A queue of posts and belts along a face, `d` out from it, `len` long
/// either side of `t`: two lanes, the way the crowds wait at a ticket hall.
fn queue_lines(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, d: f32, len: f32, belt: [f32; 3]) {
    let f = &c.frame;
    let clear = kit::Clearance::of(g);
    for lane in [0.0f32, 1.1] {
        let (a, b) = (face.at(t - len * 0.5, d + lane), face.at(t + len * 0.5, d + lane));
        let (wa, wb) = (f.to_world(a.x, a.y), f.to_world(b.x, b.y));
        if c.inside_local(a) && c.inside_local(b) && clear.free(wa, 0.25) && clear.free(wb, 0.25) && clear.free(wa.lerp(wb, 0.5), 0.25) {
            crate::props::stanchions(g, wa, wb, belt);
        }
    }
}
