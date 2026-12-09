//! [r34-trees] The one tree builder: every plant the game draws (street,
//! garden, park, forest and the styles' looks) is built here, from one
//! species family ([`Species`]), sized in real metres (`h` the whole height,
//! `canopy` the crown's radius). The callers choose the species and the size;
//! the shapes live only here:
//!
//! - [`tree`]: a plant standing at a world point, in full detail (the crown
//!   in the base mesh, the small limbs near detail);
//! - [`pruned`]: a street tree cut back from the facade and lifted over the
//!   traffic ([`street_tree`] picks it);
//! - [`far`]: a few-triangle silhouette of the same plant (the forest's far
//!   tiles);
//! - [`climate_tree`] and [`street_tree`]: the species for the palette's
//!   climate (lot, park and street trees).
//!
//! Directions (lean, branches, turn of the crown) come from the position,
//! so no RNG is drawn: callers that place thousands of trees keep their
//! streams stable.

use crate::buildings::kit::{ball_profile, revolve, Axis};
use crate::buildings::Frame;
use crate::climate::Flora;
use crate::color::{mix, mul, rgba};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Vec2, Vec3};
use nd_sim::hash::mix as hmix;
use nd_sim::hash::mix01 as h01;
use std::f32::consts::TAU;
use Surface::{Foliage, Wood};

/// A plant's turn (radians) from its place: no RNG.
fn turn_of(w: Vec2) -> f32 {
    crate::hash::hash01_sin(w) * TAU
}



/// Every kind of plant the game draws: one family for every caller (the
/// street and garden tree, the park's, the forest's and the styles' looks).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    /// A round-crowned broadleaf: the street, garden and park tree.
    Broadleaf,
    /// A spruce or fir: tiers of drooping skirts.
    Conifer,
    /// Leaning trunk with a crown of fronds.
    Palm,
    /// A broadleaf with pale bark (the caller's bark colour).
    Birch,
    /// Flat-crowned dry-country tree.
    Acacia,
    /// Bare tapering trunk with a few branches, no canopy.
    Dead,
    /// A columnar cactus with two arms (`canopy` the stem's radius).
    Cactus,
    /// A shrub (`canopy` its radius).
    Bush,
    /// A slim trunk and a smooth round crown (`canopy` its radius): the
    /// clipped garden tree of the dome and capsule looks.
    Ball,
}

/// Any tree, standing on ground at height `y` at a world point. Branch and
/// lean directions come from the position so no RNG is consumed: callers
/// that place thousands of trees keep their streams stable.
#[allow(clippy::too_many_arguments)]
pub fn tree(g: &mut Geometry, w: Vec2, y: f32, kind: Species, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    match kind {
        Species::Broadleaf | Species::Birch => round_tree(g, w, y, h, canopy, bark, leaf),
        Species::Acacia => {
            // A short forked trunk and a flat, wide crown.
            // [sc-nature] The crown's top at `h` (it stood 0.45 m over).
            let top = Vec3::new(w.x, y + h * 0.8, w.y);
            g.part(Wood).tube(Vec3::new(w.x, y, w.y), top, trunk_radius(h), 5, rgba(bark));
            let rot = turn_of(w);
            let ring = |r: f32, dy: f32| MeshData::ngon(w, r, 7, rot, y + h + dy);
            g.part(Foliage).strip(&[ring(canopy * 0.55, -0.8), ring(canopy, -0.4), ring(canopy * 0.7, 0.0)], rgba(leaf));
        }
        Species::Cactus => {
            let (col, c) = (rgba(leaf), canopy);
            let m = g.part(Foliage);
            m.cylinder(w, c, c * 0.85, y, y + h, 7, col);
            for k in 0..2 {
                let a = turn_of(w) * 0.955 + k as f32 * 2.6;
                let d = Vec3::new(a.cos(), 0.0, a.sin());
                let y0 = y + h * (0.35 + 0.15 * k as f32);
                let elbow = Vec3::new(w.x, y0, w.y) + d * (c + 0.5);
                m.beam(Vec3::new(w.x, y0, w.y), elbow, c * 0.9, col);
                m.beam(elbow, elbow + Vec3::Y * (h * 0.3), c * 0.8, col);
            }
        }
        Species::Bush => {
            let rot = turn_of(w);
            let b = MeshData::ngon(w, canopy * 0.45, 6, rot, y);
            let m = MeshData::ngon(w, canopy, 6, rot + 0.3, y + h * 0.55);
            let t = MeshData::ngon(w, canopy * 0.35, 6, rot + 0.6, y + h);
            let f = g.part(Foliage);
            f.frustum(&b, &m, rgba(leaf));
            f.frustum(&m, &t, rgba(mul(leaf, 1.1)));
        }
        Species::Conifer => {
            // [sc-nature] Trunk from the height (it was 0.22 m on every
            // size), the crown no wider than a spruce or fir grows: crown
            // width 0.25-0.5 x height (young to mature Picea abies / Abies
            // alba, EUFORGEN species sheets; RHS: 12 m+ tall, 4-8 m spread
            // at 20-50 years), so a radius of at most 0.25 x height (the
            // widest, 0.5 x height across; was 0.27, past the source).
            let canopy = canopy.min(h * 0.25);
            g.part(Wood).cylinder(w, trunk_radius(h), trunk_radius(h) * 0.55, y, y + h * 0.3, 6, rgba(bark));
            // [r19-photo] Each tier a smooth-shaded cone whose skirt hangs
            // in points (alternate rim points lower and further in), not a
            // flat-faceted eight-sided cone.
            // [r20-scene] (PD1) Three to six tiers by height, each standing well out past the
            // one above, its skirt drooping, with a shaded underside back to
            // the trunk: three tiers overlapping by two thirds read from a
            // few storeys up as one tall, flat-faceted cone (the
            // photographer's "single-cone trees" by the Hong Kong towers'
            // park). A tier's points turn with the tree's place, so no RNG.
            // A tier every 3 m or so of height (three on a small tree, six
            // on a tall one), so the steps stay a branch's size.
            let tiers = ((h / 3.0).round() as i32).clamp(3, 6);
            let gap = 0.74 / tiers as f32;
            // [sc-nature] The tip at `h`: the top tier's cone rose to
            // ~1.09 x h, so the near tree stood 9 % over the far one
            // (`draw_tree_far`, tip at 0.95 h) and over the size asked.
            let hs = h / (0.24 + gap * (tiers as f32 - 1.0) + gap * 1.75);
            for k in 0..tiers {
                let kf = k as f32;
                let y0 = y + hs * (0.24 + gap * kf);
                let rr = canopy * (1.0 - 0.72 * kf / tiers as f32);
                let th = hs * gap * if k == tiers - 1 { 1.75 } else { 1.45 };
                let rot = 0.3 * kf + w.x * 0.21;
                let ring = |r_even: f32, r_odd: f32, dy_even: f32, dy_odd: f32| -> Vec<Vec3> {
                    (0..10)
                        .map(|i| {
                            let a = rot + i as f32 * TAU / 10.0;
                            let (r, dy) = if i % 2 == 0 { (r_even, dy_even) } else { (r_odd, dy_odd) };
                            Vec3::new(w.x + a.cos() * r, y0 + dy, w.y + a.sin() * r)
                        })
                        .collect()
                };
                let skirt = ring(rr, rr * 0.78, -0.2 * rr, 0.0);
                let under = ring(rr * 0.3, rr * 0.3, h * 0.07, h * 0.07);
                let mid = ring(rr * 0.48, rr * 0.46, th * 0.4, th * 0.4);
                let tip = ring(rr * 0.05, rr * 0.05, th, th);
                let leaf_k = rgba(mul(leaf, 1.0 - 0.15 * kf / tiers as f32));
                let m = g.part(Foliage);
                // The underside, in the tier's shade: from the trunk out to
                // the skirt, facing down and out.
                let shade = rgba(mul(leaf, 0.6));
                bands(m, &[under, skirt.clone()], |r| (r * 0.35 - Vec3::Y).normalize_or(Vec3::NEG_Y), &[shade, shade]);
                // The cone, lit as a cone (the tube strip's normals were
                // flat out from the axis: every tier lit like a column).
                // The skirt's rim darker than the tier's top, so each tier reads
                // against the one below it even from above.
                let (rim, top) = (rgba(mul(leaf, 0.74)), rgba(mul(leaf, 1.08 - 0.15 * kf / tiers as f32)));
                bands(m, &[skirt, mid, tip], |r| (r * th + Vec3::Y * rr).normalize_or(Vec3::Y), &[rim, leaf_k, top]);
            }
        }
        Species::Palm => {
            let lean = Vec2::new(w.y * 0.013, w.x * 0.011).normalize_or_zero() * 0.9;
            let top = Vec3::new(w.x + lean.x, y + h, w.y + lean.y);
            let mid = Vec3::new(w.x + lean.x * 0.5, y + h * 0.55, w.y + lean.y * 0.5);
            g.part(Wood).beam(Vec3::new(w.x, y, w.y), mid, 0.34, rgba(bark));
            g.part(Wood).beam(mid, top, 0.26, rgba(bark));
            // [r19-photo] Fronds as arched, drooping blades (a V-shaped
            // leaf widening and narrowing along its length, both faces),
            // not two square bars each: the bars read as green planks.
            for k in 0..7 {
                let a = k as f32 / 7.0 * TAU + w.x * 0.37;
                // [sc-nature] Frond length with the palm (was 2.9-3.2 m on every
                // palm): coconut fronds are 4-6 m long on a grown palm (Chan &
                // Elevitch 2006, Species Profiles for Pacific Island
                // Agroforestry: Cocos nucifera), shorter on a young one.
                let len = (0.24 * h).clamp(2.2, 5.5);
                frond(g, top, a, len * (0.92 + 0.1 * ((k * 5 % 7) as f32 / 7.0)), rgba(mul(leaf, 0.88 + 0.04 * (k % 3) as f32)));
            }
            g.part(Foliage).cylinder(Vec2::new(top.x, top.z), 0.5, 0.5, y + h - 0.4, y + h + 0.3, 6, rgba(mul(leaf, 0.8)));
        }
        Species::Dead => {
            let wood = g.part(Wood);
            wood.cylinder(w, 0.18, 0.07, y - 0.1, y + h, 5, rgba(bark));
            let n = 2 + ((w.x * 0.37 + w.y * 0.61).abs() as i32 % 2);
            for k in 0..n {
                let a = k as f32 * 2.1 + w.x * 0.37 + w.y * 0.13;
                let len = (h * 0.3).clamp(0.8, 1.8);
                let from = Vec3::new(w.x, y + h * (0.55 + 0.12 * k as f32), w.y);
                let to = from + Vec3::new(a.cos() * len, len * 0.7, a.sin() * len);
                wood.beam(from, to, 0.08, rgba(bark));
            }
        }
        Species::Ball => {
            let ax = Axis::vertical(&Frame::world(), w, y);
            revolve(g.part(Wood), &ax, &[(0.2, 0.0), (0.13, h - canopy * 0.5)], 6, None, rgba(bark));
            // [r19-photo] Smooth-shaded (a ring strip, not flat facets),
            // the rings nudged in and out a little so the ball is clipped
            // by hand, not turned on a lathe.
            let prof = ball_profile(canopy, canopy * 0.92, h, 6);
            let rings: Vec<Vec<Vec3>> = prof[1..prof.len() - 1]
                .iter()
                .enumerate()
                .map(|(j, &(r, yy))| {
                    (0..10)
                        .map(|i| {
                            let a = i as f32 * TAU / 10.0 + 0.3 * j as f32;
                            let bump = 0.94 + 0.12 * h01(hmix(w.x.to_bits() as u64, w.y.to_bits() as u64), (j * 10 + i) as u64);
                            Vec3::new(w.x + a.cos() * r * bump, y + yy, w.y + a.sin() * r * bump)
                        })
                        .collect()
                })
                .collect();
            let m = g.part(Foliage);
            let from = m.positions.len();
            m.strip(&rings, rgba(leaf));
            let (_, top) = prof[prof.len() - 1];
            let (_, bot) = prof[0];
            crown_normals(m, from, Vec3::new(w.x, y + (top + bot) * 0.5, w.y), canopy, (top - bot) * 0.5);
        }
    }
}

/// [r19-photo] A round-crowned tree: a tapering trunk forking into two or
/// three limbs under a lumpy, smooth-shaded crown (rings of seven points
/// pushed in and out by a hash of the tree's place, so no two crowns are
/// alike), the crown leaning a little off the trunk. It was a seven-sided
/// spinning top of two flat-shaded cones, the same on every street ("blocky
/// close up"). About 70 triangles in the base mesh (was 42), the limbs
/// near detail.
fn round_tree(g: &mut Geometry, w: Vec2, y: f32, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    pruned(g, w, y, h, canopy, Vec2::ZERO, 0.0, bark, leaf);
}

/// [sc-nature] The lowest point of a round tree's crown over its foot, for
/// a tree `h` tall with crown radius `canopy` (what [`round_tree`] draws,
/// the rings' jitter included).
pub fn round_crown_base(h: f32, canopy: f32) -> f32 {
    let (h, rr) = (h.max(1.0), canopy.clamp(0.3, h.max(1.0) * 0.6));
    let rx = rr * 0.95;
    let ry = (rr * 0.75).max(h * 0.2).min(h * 0.33);
    h - ry * 1.02 - 0.95 * (ry + 0.08 * rx.min(ry))
}

/// [sc-nature] A round tree pruned the way street trees are (BS 3998:2010
/// crown lifting and building clearance): its crown centre moved `shift`
/// off the trunk (cut back on the building side, grown out over the road)
/// and its crown's lowest point at least `base_min` over its foot (5.2 m
/// over a carriageway, National Highways; 2.4 m over a footway). A
/// `base_min` of 0 is the open-grown tree.
#[allow(clippy::too_many_arguments)]
pub fn pruned(g: &mut Geometry, w: Vec2, y: f32, h: f32, canopy: f32, shift: Vec2, base_min: f32, bark: [f32; 3], leaf: [f32; 3]) {
    let seed = hmix(w.x.to_bits() as u64, w.y.to_bits() as u64);
    let r = |k: u64| h01(seed, k);
    // [sc-nature] `h` is the tree's whole height and `canopy` its crown's
    // radius (as for the conifer and the ball tree). It was the height of
    // the crown's middle with `canopy` near the crown's diameter: every
    // round tree stood 0.6 x canopy taller than asked with a crown a third
    // of its height wide (a lollipop). Real open-grown broadleaf crowns
    // spread 0.6-1.0 x the tree's height (USDA Urban Tree Database,
    // McPherson et al. 2016); never past 1.2 x here.
    let (h, rr) = (h.max(1.0), canopy.clamp(0.3, h.max(1.0) * 0.6));
    let lean = Vec2::from_angle(r(1) * TAU) * rr * 0.06 * r(2);
    // The crown: radius `rx` round (the bumps reach ~1.07 x), `ry` half
    // its height, its top at `h`.
    let rx = rr * 0.95;
    // Crown depth: at least 0.4 x the height (live crown ratio of grown
    // trees 0.3-0.6, forest stands at the low end; US Forest Service FIA
    // crown-ratio field guide), at most 0.66 x, so a narrow forest crown
    // is a tall oval, not a ball on a 15 m pole.
    let ry = (rr * 0.75).max(h * 0.2).min(h * 0.33);
    // A lifted crown is shallower (its lower limbs cut off): the base at
    // `base_min` whatever the jitter (see `round_crown_base`).
    let ry = if base_min > 0.0 { ry.min(((h - base_min) / (1.97 + 0.076)).max(0.3)) } else { ry };
    // (The rings' up-and-down jitter scales with the narrower of the two
    // radii: on a tall narrow crown a share of its height folded the
    // small top ring over.)
    let cy = y + h - ry * 1.02;
    let fork = (cy - ry * (0.55 + 0.15 * r(3))).max(y + h * 0.25);
    let trunk_top = Vec3::new(w.x + lean.x * 0.5 + shift.x * 0.4, fork, w.y + lean.y * 0.5 + shift.y * 0.4);
    let b = rgba(bark);
    // Trunk radius from the height: a 10 m tree ~0.28 m across at breast
    // height, a 25 m one ~0.6 m (Urban Tree Database dbh-height curves).
    g.part(Wood).tube(Vec3::new(w.x, y - 0.05, w.y), trunk_top, trunk_radius(h), 6, b);
    let c = Vec2::new(w.x, w.y) + lean + shift;
    // Limbs from the fork up into the crown: near detail (seen under the
    // crown from close by only).
    let limbs = 2 + (r(4) * 1.99) as usize;
    g.lod(Lod::Near, |g| {
        for k in 0..limbs {
            let a = r(5) * TAU + k as f32 * TAU / limbs as f32;
            let tip = Vec3::new(c.x + a.cos() * rx * 0.55, cy - ry * 0.1, c.y + a.sin() * rx * 0.55);
            g.part(Wood).beam(trunk_top, tip, trunk_radius(h) * 0.65, b);
        }
    });
    // [r20-photo] Five rings closing in small top and bottom (were four
    // rings and wide flat heptagon caps), its
    // normals off the crown's ellipsoid (they were flat out from each ring's
    // centre, so the crown lit like a faceted drum with a lid).
    const SIDES: usize = 7;
    // (height share up the crown -1..1, radius share).
    let rings: [(f32, f32); 5] = [(-0.95, 0.3), (-0.45, 0.93), (0.15, 0.99), (0.62, 0.76), (0.95, 0.22)];
    let turn = r(6) * TAU;
    let pts: Vec<Vec<Vec3>> = rings
        .iter()
        .enumerate()
        .map(|(j, &(fy, fr))| {
            (0..SIDES)
                .map(|i| {
                    let a = turn + (i as f32 + 0.5 * (j % 2) as f32) * TAU / SIDES as f32;
                    let bump = 0.86 + 0.22 * r(10 + (j * SIDES + i) as u64);
                    let rr = rx * fr * bump;
                    Vec3::new(c.x + a.cos() * rr, cy + fy * (ry + (r(60 + i as u64) - 0.5) * 0.16 * rx.min(ry)), c.y + a.sin() * rr)
                })
                .collect()
        })
        .collect();
    // Upward: the bottom ring first.
    let m = g.part(Foliage);
    let from = m.positions.len();
    m.strip(&pts, rgba(mul(leaf, 0.92 + 0.12 * r(7))));
    crown_normals(m, from, Vec3::new(c.x, cy, c.y), rx, ry);
}

/// [sc-nature] A tree trunk's radius at the foot for a tree `h` tall:
/// about 0.012 x height + 0.02 m (dbh against height of open-grown and
/// street trees, USDA Urban Tree Database, McPherson et al. 2016: 10 m ~
/// 0.28 m dbh, 25 m ~ 0.64 m).
pub fn trunk_radius(h: f32) -> f32 {
    (0.012 * h + 0.02).clamp(0.05, 0.45)
}

/// [r20-photo] Point the normals of vertices `from..` out of an ellipsoid
/// crown (centre, radius `rx` round, `ry` half-height), so a lumpy crown of
/// few rings shades round instead of in flat bands.
pub fn crown_normals(m: &mut crate::mesh::MeshData, from: usize, centre: Vec3, rx: f32, ry: f32) {
    let (ix, iy) = (1.0 / (rx * rx).max(1e-4), 1.0 / (ry * ry).max(1e-4));
    for i in from..m.positions.len() {
        let d = Vec3::from(m.positions[i]) - centre;
        let n = Vec3::new(d.x * ix, d.y * iy, d.z * ix).normalize_or(Vec3::Y);
        m.normals[i] = n.to_array();
    }
}

/// [r20-scene] Bands between rings of equal length, no caps, each vertex's
/// normal from its horizontal direction out from the rings' axis
/// (`normal(radial)`), each ring its colour (`colors`, the last repeated),
/// wound to face the way the normals do.
fn bands(m: &mut MeshData, rings: &[Vec<Vec3>], normal: impl Fn(Vec3) -> Vec3, colors: &[[f32; 4]]) {
    let n = rings.iter().map(|r| r.len()).min().unwrap_or(0);
    if rings.len() < 2 || n < 3 {
        return;
    }
    let base = m.positions.len() as u32;
    for (ri, ring) in rings.iter().enumerate() {
        let color = colors[ri.min(colors.len() - 1)];
        let c = ring[..n].iter().copied().sum::<Vec3>() / n as f32;
        for i in 0..n {
            let radial = Vec3::new(ring[i].x - c.x, 0.0, ring[i].z - c.z).normalize_or(Vec3::X);
            let nrm = normal(radial);
            let tangent = (ring[(i + 1) % n] - ring[i]).normalize_or(Vec3::X);
            m.positions.push(ring[i].to_array());
            m.normals.push(nrm.to_array());
            m.colors.push(color);
            m.uvs.push([ring[i].y, i as f32 / n as f32]);
            m.tangents.push([tangent.x, tangent.y, tangent.z, 1.0]);
        }
    }
    // Winding from the first quad against its vertices' normals.
    let (p0, p1, p2) = (rings[0][0], rings[0][1], rings[1][1]);
    let flip = (p1 - p0).cross(p2 - p0).dot(Vec3::from(m.normals[base as usize])) < 0.0;
    for r in 0..rings.len() - 1 {
        let a = base + (r * n) as u32;
        let b = base + ((r + 1) * n) as u32;
        for i in 0..n as u32 {
            let j = (i + 1) % n as u32;
            if flip {
                m.indices.extend_from_slice(&[a + i, b + j, a + j, a + i, b + i, b + j]);
            } else {
                m.indices.extend_from_slice(&[a + i, a + j, b + j, a + i, b + j, b + i]);
            }
        }
    }
}

/// [r19-photo] One palm frond from `top`, heading `a` (radians), `len` long:
/// four stations along an arch that rises a little and droops, a rib with
/// a blade either side folded down into a shallow V.
fn frond(g: &mut Geometry, top: Vec3, a: f32, len: f32, c: [f32; 4]) {
    let dir = Vec3::new(a.cos(), 0.0, a.sin());
    let side = Vec3::new(-a.sin(), 0.0, a.cos());
    let st: Vec<(Vec3, f32)> = (0..4)
        .map(|i| {
            let t = i as f32 / 3.0;
            let p = top + dir * (len * t) + Vec3::Y * (len * (0.28 * t - 0.62 * t * t));
            (p, 0.08 + 0.5 * (std::f32::consts::PI * t.min(0.92)).sin())
        })
        .collect();
    let m = g.part(Foliage);
    for i in 0..3 {
        let ((p0, w0), (p1, w1)) = (st[i], st[i + 1]);
        for s in [1.0f32, -1.0] {
            let (e0, e1) = (p0 + side * (s * w0) - Vec3::Y * (w0 * 0.35), p1 + side * (s * w1) - Vec3::Y * (w1 * 0.35));
            let q = [p0, p1, e1, e0];
            m.quad_facing(q, Vec3::Y, c);
            m.quad_facing(q, -Vec3::Y, c);
        }
    }
}

/// A small tree in a square timber tub standing at `y` (a balcony's or a
/// terrace's): the tub turned `yaw` (radians, as `MeshData::boxed`).
#[allow(clippy::too_many_arguments)]
pub fn tub_tree(g: &mut Geometry, w: Vec2, y: f32, yaw: f32, tub: [f32; 3], bark: [f32; 3], leaf: [f32; 3]) {
    g.part(Wood).boxed(Vec3::new(w.x, y + 0.275, w.y), Vec3::new(0.7, 0.55, 0.7), yaw, rgba(tub));
    g.part(Wood).cylinder(w, 0.07, 0.05, y + 0.6, y + 1.3, 5, rgba(bark));
    g.part(Foliage).cylinder_capped(w, 0.55, 0.35, y + 1.1, y + 2.1, 7, true, true, rgba(leaf));
}

// ── far silhouettes ─────────────────────────────────────────────────────────

/// A double cone: apex at `y0`, a ring of `sides` at `ym` of radius `r`,
/// apex at `y1`. The far trees' crown: 2 x `sides` triangles.
#[allow(clippy::too_many_arguments)]
fn spindle(m: &mut MeshData, p: Vec2, r: f32, y0: f32, ym: f32, y1: f32, sides: usize, rot: f32, color: [f32; 4]) {
    let lo = Vec3::new(p.x, y0, p.y);
    let hi = Vec3::new(p.x, y1, p.y);
    let mid = Vec3::new(p.x, ym, p.y);
    let ring: Vec<Vec3> = (0..sides)
        .map(|i| {
            let a = rot + i as f32 * TAU / sides as f32;
            Vec3::new(p.x + a.cos() * r, ym, p.y + a.sin() * r)
        })
        .collect();
    for i in 0..sides {
        let (a, b) = (ring[i], ring[(i + 1) % sides]);
        let out = (a + b) * 0.5 - mid;
        m.tri_facing(a, b, hi, out + Vec3::Y * r, color);
        m.tri_facing(a, b, lo, out - Vec3::Y * r, color);
    }
}

/// A plant as a far-away silhouette: a crown of a few triangles and a
/// trunk stub (bushes are not drawn far). About a tenth of [`tree`], the
/// same height and spread.
#[allow(clippy::too_many_arguments)]
pub fn far(g: &mut Geometry, w: Vec2, y: f32, kind: Species, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    let leaf = rgba(leaf);
    let (p, c) = (w, canopy);
    let rot = turn_of(w) * 0.477;
    let m = g.part(Foliage);
    match kind {
        Species::Broadleaf | Species::Birch | Species::Ball => {
            // [sc-nature] The near round tree's crown (`round_tree`):
            // radius ~canopy, half-height min(0.75 canopy, 0.33 h), top at h.
            let rr = c.clamp(0.3, h.max(1.0) * 0.6);
            let ry = (rr * 0.75).max(h * 0.2).min(h * 0.33);
            let cy = h - ry;
            spindle(m, p, rr, y + cy - ry, y + cy - ry * 0.1, y + h, 5, rot, leaf);
            // A trunk stub so a crown does not float over open ground.
            spindle(m, p, trunk_radius(h) * 1.2, y, y + 0.2, y + cy - ry * 0.6, 3, rot, rgba(bark));
        }
        Species::Conifer => spindle(m, p, c.min(h * 0.25), y + h * 0.18, y + h * 0.25, y + h, 5, rot, leaf),
        Species::Palm => {
            // [sc-nature] The fronds' full reach (`tree`: 0.24 h, 2.2-5.5 m).
            let reach = (0.24 * h).clamp(2.2, 5.5);
            spindle(m, p, 0.3, y, y + 0.3, y + h, 3, rot, rgba(bark));
            spindle(m, p, reach, y + h - 1.2, y + h - 0.4, y + h + 0.4, 5, rot, leaf);
        }
        Species::Acacia => spindle(m, p, c, y + h - 0.8, y + h - 0.4, y + h, 5, rot, leaf),
        Species::Cactus | Species::Dead => spindle(m, p, 0.35, y, y + 0.3, y + h, 3, rot, leaf),
        Species::Bush => {}
    }
}

// ── by climate ──────────────────────────────────────────────────────────────

/// A street, park or garden tree for the palette's climate, standing at
/// `w` on the ground: what used to be a round tree everywhere. The kind
/// comes from a hash of the position, so no RNG is drawn and the callers'
/// streams stay as they were.
///
/// [sc-nature] `h` is the whole height and `canopy` the crown's radius for
/// every kind. A palm used to be drawn 1.7 x h + 1.5 m tall and a conifer
/// 1.8 x h + 1 m from the same call (a 10 m garden tree became a 19 m
/// spruce or palm, over the four-storey block beside it). Trees planted
/// together grow to about the same height whatever the kind (street
/// palms and broadleaf street trees both put on ~0.5 m a year), so a
/// palm or a conifer takes the height asked; the conifer keeps its
/// narrower crown, the stunted lava-field trees stay a little lower.
pub fn climate_tree(g: &mut Geometry, pal: &Palette, w: Vec2, h: f32, canopy: f32, leaf: [f32; 3]) {
    let y = 0.0;
    let r = crate::hash::hash01_sin(w);
    match pal.flora {
        Flora::Dry | Flora::Leafy => tree(g, w, y, Species::Broadleaf, h, canopy, pal.bark, leaf),
        Flora::Palms => {
            if r < 0.6 {
                tree(g, w, y, Species::Palm, h, canopy, mul(pal.bark, 1.3), mul(leaf, 1.1));
            } else {
                tree(g, w, y, Species::Broadleaf, h, canopy, pal.bark, leaf);
            }
        }
        Flora::Conifers => tree(g, w, y, Species::Conifer, h, canopy * 0.7, pal.bark, leaf),
        Flora::Moss => {
            if r < 0.5 {
                tree(g, w, y, Species::Conifer, h * 0.9, canopy * 0.55, pal.bark, leaf);
            } else {
                // A stunted birch: pale bark, small crown (Icelandic downy
                // birch woods stand 2-8 m, Icelandic Forest Service).
                tree(g, w, y, Species::Broadleaf, h * 0.8, canopy * 0.7, [0.55, 0.53, 0.5], mix(leaf, [0.2, 0.24, 0.08], 0.3));
            }
        }
    }
}

/// [sc-nature] Crown clearances for street trees: 1 m from a facade
/// (building clearance pruning, BS 3998:2010; the cross-lane check asked
/// trunk-to-facade minus about 1 m), 5.2 m over a carriageway and 2.4 m
/// over a footway (National Highways vegetation clearances; county
/// guidance gives 5.1-5.3 m and 2.4-2.6 m).
pub const FACADE_CLEAR: f32 = 1.0;
pub const ROAD_HEADROOM: f32 = 5.2;
pub const FOOTWAY_HEADROOM: f32 = 2.4;

/// [sc-nature] A street tree in the kerb-side furniture zone for the
/// palette's climate, `h` tall with a crown radius of up to `canopy`,
/// pruned to fit its street: `out` points from the road to the buildings,
/// `kerb` is the trunk's distance to the kerb face and `facade` its
/// distance to the nearest facade the street allows. The crown is cut back
/// on the building side to `facade` - [`FACADE_CLEAR`] and grows out over
/// the road instead (by up to half its radius), lifted to
/// [`ROAD_HEADROOM`] where it reaches past the kerb. In cold climates the
/// street tree is a birch, not a conifer: Nordic cities' street trees are
/// lindens, rowans, birches and maples, conifers almost never (Sjöman et
/// al. 2012, Urban Forestry & Urban Greening 11: ten Nordic cities), and a
/// spruce cannot be crown-lifted over a pavement. Palms stand as drawn.
#[allow(clippy::too_many_arguments)]
pub fn street_tree(g: &mut Geometry, pal: &Palette, w: Vec2, out: Vec2, h: f32, canopy: f32, kerb: f32, facade: f32, leaf: [f32; 3]) {
    let r = crate::hash::hash01_sin(w);
    let (h, canopy, bark, leaf) = match pal.flora {
        Flora::Palms if r < 0.6 => {
            tree(g, w, 0.0, Species::Palm, h, canopy, mul(pal.bark, 1.3), mul(leaf, 1.1));
            return;
        }
        Flora::Conifers | Flora::Moss => (h * 0.8, canopy * 0.7, [0.55, 0.53, 0.5], mix(leaf, [0.2, 0.24, 0.08], 0.3)),
        _ => (h, canopy, pal.bark, leaf),
    };
    let (rr, shift, base) = street_crown(canopy, kerb, facade);
    pruned(g, w, 0.0, h, rr, -out.normalize_or_zero() * shift, base, bark, leaf);
}

/// [sc-nature] The pruned street crown (radius, shift toward the road,
/// lowest point) for a crown asking a radius `canopy`.
pub fn street_crown(canopy: f32, kerb: f32, facade: f32) -> (f32, f32, f32) {
    let back = (facade - FACADE_CLEAR).max(0.4);
    // The crown's bumps reach 1.07 x its radius (`round_tree`).
    let rr = canopy.min(back / (1.07 - 0.5));
    let shift = (rr * 1.07 - back).clamp(0.0, rr * 0.5);
    let base = if rr * 1.07 + shift > kerb { ROAD_HEADROOM } else { FOOTWAY_HEADROOM };
    (rr, shift, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [sc-nature] Every direct round-tree caller is sized on purpose: a
    /// `climate_tree` or broadleaf `trees::tree` call outside the
    /// tree library must carry a `[tree-size]` note (its real size and
    /// source) in the lines above it. Changing what the tree arguments mean
    /// once left 17 callers unconverted; a new or missed one fails here.
    #[test]
    fn every_round_tree_caller_is_sized() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let skip = ["trees.rs", "props.rs", "climate.rs", "site.rs", "forest.rs", "golden_tests.rs"];
        let mut missed = Vec::new();
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let path = e.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                if !name.ends_with(".rs") || skip.contains(&name.as_str()) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                for (i, l) in lines.iter().enumerate() {
                    let code = l.split("//").next().unwrap_or("");
                    let call = code.contains("climate_tree(") || (code.contains("Species::Broadleaf") && code.contains("trees::tree("));
                    if call && !lines[i.saturating_sub(12)..i].iter().any(|x| x.contains("[tree-size]")) {
                        missed.push(format!("{}:{}", name, i + 1));
                    }
                }
            }
        }
        assert!(missed.is_empty(), "round-tree callers with no [tree-size] note: {missed:?}");
    }

    /// [sc-nature] A street tree's crown clears the facades by 1 m and sits
    /// 5.2 m over the road wherever it reaches past the kerb.
    #[test]
    fn street_crowns_clear_facades_and_traffic() {
        for (kerb, facade) in [(1.1f32, 2.4f32), (1.1, 4.0), (1.1, 6.0)] {
            for canopy in [2.0f32, 2.5, 4.0] {
                for h in [9.0f32, 12.0] {
                    let (rr, shift, base) = street_crown(canopy, kerb, facade);
                    assert!(rr * 1.07 - shift <= facade - FACADE_CLEAR + 1e-4, "crown in the facade: {h} {canopy} {facade}");
                    assert!(shift <= rr * 0.5 + 1e-4);
                    if rr * 1.07 + shift > kerb {
                        assert_eq!(base, ROAD_HEADROOM);
                    }
                    // Draw it and measure: the foliage's lowest point.
                    let mut g = Geometry::default();
                    pruned(&mut g, Vec2::new(3.3, 7.1), 0.0, h, rr, Vec2::new(0.0, -shift), base, [0.3; 3], [0.2, 0.5, 0.2]);
                    let low = g.part(Surface::Foliage).positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
                    assert!(low >= base - 0.05, "crown base {low} under {base} (h {h}, r {rr})");
                }
            }
        }
    }
}
