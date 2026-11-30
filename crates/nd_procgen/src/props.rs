//! [r13-detail] The shared small props: one bicycle, the tree family, a
//! bench, a bin, planters and pots, and the washing. Built here once and
//! used by building styles, parks, grounds and the household layer
//! (`crate::yards`). Small look differences are parameters (colour, size,
//! how fine), not copies: a style that wants a bike calls [`bicycle`].
//!
//! Two ways to place them:
//!
//! - world-placed, drawn straight into the geometry being built
//!   ([`tree`], [`bench`], [`bin`], [`planter`], [`tub_tree`]). The small
//!   street furniture keeps its own band: a bench, a bin and a bike always
//!   go to the near layer (`crate::detail::DetailBand::Near`), whoever
//!   draws them; trees stay in the base mesh (they read from afar);
//!   planters go where the caller's `g.lod(..)` puts them;
//! - in their own frame ([`bicycle_local`], [`washing_run`]), placed with a
//!   [`Pose`]: the household layer keeps each look as one mesh the renderer
//!   instances; a style appends it where it stands ([`bicycle`]).
//!
//! What stays out: architecture-bound fixtures (sills, AC units, awnings,
//! fire escapes, the frames of laundry poles and lines) are the styles'
//! own. The washing on those lines is not: a style leaves a
//! [`crate::surface::WashLine`] where washing may hang and the household
//! layer hangs it, by household and weather.

use crate::buildings::kit::{ball_profile, dome_profile, revolve, sides_for, Axis};
use crate::buildings::Frame;
use crate::color::{mul, rgba, DARK};
use crate::mesh::MeshData;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Mat3, Vec2, Vec3};
use nd_sim::hash::mix as hmix;
use std::f32::consts::TAU;
use Surface::{Foliage, Matte, Metal, Tarp, Wood};

use nd_sim::hash::mix01 as h01;

// ── placing ─────────────────────────────────────────────────────────────────

/// Where a prop drawn in its own frame stands: its foot (world) and its
/// turn. The frame: +x out (from the wall), +y up, +z along the wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: Vec3,
    pub rot: Mat3,
}

impl Pose {
    /// Facing sim heading `yaw` (its +x along (cos, sin) on the map), as the
    /// renderer turns an instanced prop.
    pub fn new(at: Vec3, yaw: f32) -> Self {
        Pose { at, rot: Mat3::from_rotation_y(-yaw) }
    }

    /// Its +z (a bike's length) along the map direction `dir`.
    pub fn along(at: Vec3, dir: Vec2) -> Self {
        Self::new(at, dir.y.atan2(dir.x) - std::f32::consts::FRAC_PI_2)
    }

    /// Draw `local` here.
    pub fn place(&self, g: &mut Geometry, local: &Geometry) {
        append_xf(g, local, self.rot, self.at);
    }
}

/// Copy `src` into `dst` turned by `rot` and moved by `off` (into the
/// layer `dst` is drawing).
pub fn append_xf(dst: &mut Geometry, src: &Geometry, rot: Mat3, off: Vec3) {
    for (s, m) in src.iter() {
        let t = dst.part(s);
        let base = t.positions.len() as u32;
        for i in 0..m.positions.len() {
            t.positions.push((rot * Vec3::from(m.positions[i]) + off).to_array());
            t.normals.push((rot * Vec3::from(m.normals[i])).normalize_or_zero().to_array());
            t.colors.push(m.colors[i]);
            t.uvs.push(m.uvs[i]);
            let tg = m.tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let r = rot * Vec3::new(tg[0], tg[1], tg[2]);
            t.tangents.push([r.x, r.y, r.z, tg[3]]);
        }
        t.indices.extend(m.indices.iter().map(|i| i + base));
    }
}

// ── the bicycle ─────────────────────────────────────────────────────────────

/// How a bicycle looks: its frame colour, its size (1 a grown-up's, ~0.6 a
/// child's), how fine (the household layer's, seen from a few metres, or a
/// rack's of many), and a cargo box in front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bike {
    pub frame: [f32; 3],
    pub scale: f32,
    pub fine: bool,
    pub cargo: Option<[f32; 3]>,
}

impl Bike {
    pub fn plain(frame: [f32; 3]) -> Self {
        Bike { frame, scale: 1.0, fine: false, cargo: None }
    }
}

/// A wheel: a tyre ring of `segs` tubes in the plane through `c` spanned
/// by `a` and `b` (unit vectors), radius `r`, and two spokes across.
#[allow(clippy::too_many_arguments)]
pub fn wheel(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, r: f32, tyre: f32, segs: usize, col: [f32; 4], hub: [f32; 4]) {
    let p = |k: usize| c + (a * (k as f32 / segs as f32 * TAU).cos() + b * (k as f32 / segs as f32 * TAU).sin()) * r;
    for k in 0..segs {
        m.tube_capped(p(k), p(k + 1), tyre, 4, false, false, col);
    }
    m.tube_capped(c - a * r * 0.92, c + a * r * 0.92, 0.006, 3, false, false, hub);
    m.tube_capped(c - b * r * 0.92, c + b * r * 0.92, 0.006, 3, false, false, hub);
}

/// [r19-flagsR] A rack bike's wheel: an open tyre ring and two spokes
/// across, as flat two-faced bands in the wheel's plane (seen side on,
/// which is how a parked bike shows its wheels; no solid disc). `a` and
/// `b` span the wheel's plane, `x` is its axle.
#[allow(clippy::too_many_arguments)]
fn wheel_coarse(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, x: Vec3, r: f32, tyre: f32, col: [f32; 4], hub: [f32; 4]) {
    // [r20-photo] 12 segments (was 8): a rack bike stands a pace from the
    // pavement and its octagon wheels read as stop signs.
    let segs = 12;
    let dir = |k: usize| a * (k as f32 / segs as f32 * TAU).cos() + b * (k as f32 / segs as f32 * TAU).sin();
    let (ro, ri) = (r + tyre * 0.5, r - tyre * 1.5);
    for side in [-1.0f32, 1.0] {
        let o = x * side * 0.012;
        for k in 0..segs {
            let (d0, d1) = (dir(k), dir(k + 1));
            m.quad_facing([c + o + d0 * ro, c + o + d1 * ro, c + o + d1 * ri, c + o + d0 * ri], x * side, col);
        }
        for d in [a, b] {
            let w = (if d == a { b } else { a }) * 0.012;
            m.quad_facing([c + o - d * ri - w, c + o + d * ri - w, c + o + d * ri + w, c + o - d * ri + w], x * side, hub);
        }
    }
}

/// The one bicycle, upright along local z (wheels at z ±0.525 × scale), on
/// the ground at x 0. Fine: tyre rings and spokes; else coarse open rings
/// and thinner tubes (a rack of twenty).
pub fn bicycle_local(g: &mut Geometry, look: Bike) {
    let s = look.scale;
    let f = rgba(look.frame);
    let steel = rgba([0.42, 0.42, 0.44]);
    let at = |z: f32, y: f32| Vec3::new(0.0, y * s, z * s);
    let r = 0.34;
    let front_z = if look.cargo.is_some() { 1.08 } else { 0.525 };
    let (rear, front) = (at(-0.525, r), at(front_z, r));
    let sides = if look.fine { 5 } else { 3 };
    let m = g.part(Matte);
    for c in [rear, front] {
        if look.fine {
            wheel(m, c, Vec3::Z, Vec3::Y, r * s, 0.022 * s.max(0.8), 18, rgba(DARK), steel); // [r20-photo] 18 (was 10): a parked bike is seen from a pace away
        } else {
            // [r19-flagsR] (Harvey's flag FL10: parked bikes had solid disc
            // wheels, ridden ones open spoked ones) An open tyre ring with
            // two spokes across, like the fine bike's, only coarser.
            wheel_coarse(m, c, Vec3::Z, Vec3::Y, Vec3::X, r * s, 0.03 * s.max(0.8), rgba(DARK), steel);
        }
    }
    let (bb, seat, head, head_lo) = (at(-0.05, 0.28), at(-0.18, 0.82), at(0.38, 0.86), at(0.42, 0.7));
    for (a, b) in [(rear, bb), (rear, seat), (bb, seat), (seat, head), (bb, head_lo), (head_lo, front), (head, head_lo)] {
        m.tube(a, b, 0.018 * s.max(0.8), sides, f);
    }
    // Seat post and saddle, stem and bars, a chainring.
    let saddle = at(-0.21, 0.95);
    m.tube(seat, saddle, 0.012, 4.min(sides + 1), steel);
    m.boxed(saddle + Vec3::Y * 0.02 * s, Vec3::new(0.11, 0.045, 0.25) * s, 0.0, rgba(DARK));
    let bar = at(0.34, 0.99);
    m.tube(head, bar, 0.014, 4.min(sides + 1), steel);
    m.tube(bar - Vec3::X * 0.24 * s, bar + Vec3::X * 0.24 * s, 0.012, 4.min(sides + 1), steel);
    if look.fine {
        m.pipe(Vec2::new(0.04, bb.z), Vec2::X, 0.015, 0.09 * s, bb.y, 8, rgba([0.2, 0.2, 0.21]));
    }
    if let Some(col) = look.cargo {
        g.part(Wood).boxed(at(0.75, 0.62), Vec3::new(0.62, 0.42, 0.7) * s, 0.0, rgba(col));
    }
}

/// A bicycle standing at `pose` (its length along the pose's +z: see
/// [`Pose::along`]). Always near detail, whoever draws it.
pub fn bicycle(g: &mut Geometry, pose: Pose, look: Bike) {
    let mut b = Geometry::default();
    bicycle_local(&mut b, look);
    g.lod(Lod::Near, |g| pose.place(g, &b));
}

// ── trees ───────────────────────────────────────────────────────────────────

/// The one tree family. `Round` is the street and garden tree; the others
/// come from parks, open ground and the styles' looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    /// Trunk with a two-tier faceted canopy.
    Round,
    /// Three stacked cones.
    Conifer,
    /// Leaning trunk with a crown of fronds.
    Palm,
    /// Bare tapering trunk with a few branches, no canopy.
    Dead,
    /// A slim trunk and a smooth round crown (`canopy` its radius): the
    /// clipped garden tree of the dome and capsule looks.
    Ball,
}

/// Any tree, standing on ground at height `y` at a world point. Branch and
/// lean directions come from the position so no RNG is consumed: callers
/// that place thousands of trees keep their streams stable.
#[allow(clippy::too_many_arguments)]
pub fn tree(g: &mut Geometry, w: Vec2, y: f32, kind: TreeKind, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    match kind {
        TreeKind::Round => round_tree(g, w, y, h, canopy, bark, leaf),
        TreeKind::Conifer => {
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
        TreeKind::Palm => {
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
        TreeKind::Dead => {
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
        TreeKind::Ball => {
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
    round_tree_pruned(g, w, y, h, canopy, Vec2::ZERO, 0.0, bark, leaf);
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
pub fn round_tree_pruned(g: &mut Geometry, w: Vec2, y: f32, h: f32, canopy: f32, shift: Vec2, base_min: f32, bark: [f32; 3], leaf: [f32; 3]) {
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

// ── planters and pots ───────────────────────────────────────────────────────

/// What a planter is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Planter {
    /// A round tub with a clipped ball of shrub (`r` its radius).
    Tub,
    /// A square concrete trough of shrubs, `2r` a side, turned `yaw`.
    Trough { yaw: f32 },
    /// A flower pot `2r` tall with a plant in it, by `seed` tall or bushy
    /// and in flower or not.
    Pot { seed: u64 },
}

/// A planter of `r` at a world point on ground at `y`.
pub fn planter(g: &mut Geometry, w: Vec2, y: f32, kind: Planter, r: f32, tub: [f32; 3], leaf: [f32; 3]) {
    match kind {
        Planter::Tub => {
            let ax = Axis::vertical(&Frame::world(), w, y);
            // [r19-polish] (PH6) Rounder: an eight-sided tub and a ten-sided
            // ball read as octagons close up.
            revolve(g.part(Matte), &ax, &[(r * 0.85, 0.0), (r, 0.5), (r * 0.82, 0.62), (0.0, 0.62)], (sides_for(r) + 6).min(16), None, rgba(tub));
            revolve(g.part(Foliage), &ax, &dome_profile(r * 0.78, 0.55, r * 0.75, 4), 14, None, rgba(leaf));
        }
        Planter::Trough { yaw } => {
            g.part(Surface::Concrete).boxed(Vec3::new(w.x, y + 0.3, w.y), Vec3::new(r * 2.0, 0.6, r * 2.0), yaw, rgba(tub));
            g.part(Foliage).boxed(Vec3::new(w.x, y + 0.75, w.y), Vec3::new(r * 1.7, 0.4, r * 1.7), yaw, rgba(leaf));
        }
        Planter::Pot { seed } => {
            let h = r * 2.0;
            let c = w;
            let lift = |p: &[(f32, f32)]| -> Vec<(f32, f32)> { p.iter().map(|&(a, b)| (a, b + y)).collect() };
            g.part(Matte).cylinder(c, r * 0.8, r, y, y + h, 8, rgba(tub));
            g.part(Matte).cylinder_capped(c, r * 1.04, r * 1.06, y + h - 0.04, y + h, 8, false, true, rgba(mul(tub, 0.85)));
            let lf = g.part(Foliage);
            if h01(seed, 1) < 0.4 {
                lf.lathe(c, &lift(&[(r * 0.5, h), (r * 1.5, h + 0.25), (r * 1.2, h + 0.55), (0.0, h + 0.75)]), 6, rgba(leaf));
            } else {
                lf.lathe(c, &lift(&[(r * 0.9, h - 0.02), (r * 1.6, h + 0.12), (r * 1.1, h + 0.26), (0.0, h + 0.32)]), 7, rgba(leaf));
                // A few flowers on the top.
                if h01(seed, 2) < 0.6 {
                    let fl = [[0.62, 0.08, 0.10], [0.75, 0.62, 0.15], [0.62, 0.30, 0.50]][(hmix(seed, 3) % 3) as usize];
                    for k in 0..4 {
                        let a = k as f32 * 1.7 + h01(seed, 4) * TAU;
                        let q = c + Vec2::from_angle(a) * r * 0.9;
                        g.part(Matte).boxed(Vec3::new(q.x, y + h + 0.2, q.y), Vec3::splat(0.05), a, rgba(fl));
                    }
                }
            }
        }
    }
}

// ── street furniture ────────────────────────────────────────────────────────

/// A park bench at a world point, its seat along `yaw`; `broken`: one slat
/// gone, no back, a leg buckled (a run-down park's). Always near detail
/// ([`DetailBand::Near`](crate::detail::DetailBand)), whoever draws it.
pub fn bench(g: &mut Geometry, w: Vec2, yaw: f32, wood: [f32; 3], metal: [f32; 3], broken: bool) {
    g.lod(Lod::Near, |g| bench_in(g, w, yaw, wood, metal, broken));
}

fn bench_in(g: &mut Geometry, w: Vec2, yaw: f32, wood: [f32; 3], metal: [f32; 3], broken: bool) {
    let (s, c) = yaw.sin_cos();
    if broken {
        g.part(Wood).boxed(Vec3::new(w.x, 0.42, w.y), Vec3::new(1.8, 0.06, 0.22), yaw, rgba(mul(wood, 0.8)));
        let o = Vec2::new(c, s) * 0.8;
        g.part(Matte).boxed(Vec3::new(w.x + o.x, 0.22, w.y + o.y), Vec3::new(0.08, 0.44, 0.5), yaw, rgba(metal));
        g.part(Matte).boxed(Vec3::new(w.x - o.x, 0.12, w.y - o.y), Vec3::new(0.08, 0.24, 0.5), yaw + 0.5, rgba(metal));
        return;
    }
    // [r19-photo] Slats with gaps on cast frames with armrests (was a
    // solid seat slab and a solid back board: a crate close up).
    let across = Vec2::new(-s, c);
    let at = |o: f32, y: f32| Vec3::new(w.x + across.x * o, y, w.y + across.y * o);
    let m = g.part(Wood);
    for k in 0..3 {
        let o = -0.16 + 0.16 * k as f32;
        m.boxed(at(o, 0.45), Vec3::new(1.8, 0.05, 0.12), yaw, rgba(mul(wood, 0.95 + 0.05 * k as f32)));
    }
    for (o, y) in [(0.25f32, 0.68), (0.28, 0.86)] {
        m.boxed(at(o, y), Vec3::new(1.8, 0.12, 0.04), yaw, rgba(wood));
    }
    let mm = g.part(Matte);
    for side in [-0.75f32, 0.75] {
        let o = Vec2::new(c, s) * side;
        let foot = |off: f32, y: f32, h: f32| Vec3::new(w.x + o.x + across.x * off, y + h * 0.5, w.y + o.y + across.y * off);
        // Front leg, back leg running up into the back rest, the seat
        // bearer and an armrest.
        mm.boxed(foot(-0.2, 0.0, 0.66), Vec3::new(0.06, 0.66, 0.06), yaw, rgba(metal));
        mm.boxed(foot(0.27, 0.0, 0.95), Vec3::new(0.06, 0.95, 0.06), yaw, rgba(metal));
        mm.boxed(foot(0.03, 0.39, 0.04), Vec3::new(0.06, 0.04, 0.52), yaw, rgba(metal));
        mm.boxed(foot(0.02, 0.62, 0.05), Vec3::new(0.07, 0.05, 0.5), yaw, rgba(metal));
    }
}

/// A litter bin at a world point (near detail, as a bench). [sc-street] A
/// round 80-120 l street bin is 0.45-0.6 m across and 0.9-1.05 m tall
/// (makers' catalogues of cast and steel litter bins); this one is 0.54 m
/// across and 0.97 m to the lid's top. It was 0.74 m across and 1.1 m tall,
/// the size of a 240 l wheelie bin's lid on a drum.
pub fn bin(g: &mut Geometry, w: Vec2, color: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        g.part(Metal).cylinder(w, 0.27, 0.27, 0.0, 0.9, 10, rgba(color));
        g.part(Matte).cylinder(w, 0.285, 0.285, 0.9, 0.97, 10, rgba(DARK));
    });
}

// ── washing ─────────────────────────────────────────────────────────────────

/// Washing as it is: greyed whites, faded denim, black, a worn red or
/// mustard now and then (linear, kept dull so it reads in the sun). Three
/// sets of five.
pub const CLOTH: [[[f32; 3]; 5]; 3] = [
    [[0.42, 0.41, 0.38], [0.10, 0.13, 0.20], [0.30, 0.08, 0.07], [0.18, 0.20, 0.17], [0.40, 0.33, 0.22]],
    [[0.08, 0.08, 0.09], [0.38, 0.34, 0.30], [0.10, 0.20, 0.23], [0.44, 0.43, 0.40], [0.24, 0.12, 0.16]],
    [[0.46, 0.45, 0.42], [0.38, 0.27, 0.10], [0.13, 0.15, 0.24], [0.22, 0.06, 0.07], [0.33, 0.33, 0.31]],
];

/// A garment hung from a line at `top` (the line along `along`), `w`
/// across and `drop` down, a shirt, trousers or a towel by `kind`.
pub fn garment(g: &mut Geometry, top: Vec3, along: Vec3, w: f32, drop: f32, col: [f32; 3], kind: u64) {
    let face = Vec3::Y.cross(along).normalize_or_zero();
    let yaw = along.z.atan2(along.x);
    let m = g.part(Tarp);
    match kind % 3 {
        // Trousers: two legs.
        0 => {
            for s in [-1.0, 1.0] {
                m.boxed(top + along * (s * w * 0.24) - Vec3::Y * drop * 0.5, Vec3::new(w * 0.44, drop, 0.02), yaw, rgba(col));
            }
        }
        // A shirt: body and sleeves.
        1 => {
            m.boxed(top - Vec3::Y * drop * 0.5, Vec3::new(w, drop, 0.02), yaw, rgba(col));
            m.boxed(top - Vec3::Y * 0.12 + face * 0.001, Vec3::new(w * 1.6, 0.16, 0.018), yaw, rgba(mul(col, 0.92)));
        }
        // A towel or a sheet.
        _ => m.boxed(top - Vec3::Y * drop * 0.5, Vec3::new(w, drop, 0.015), yaw, rgba(col)),
    }
}

/// Length of line one [`washing_run`] takes, metres.
pub const RUN: f32 = 1.1;

/// A run of washing pegged on a line through the origin along local z,
/// [`RUN`] long, hanging down from it: three or four garments in cloth set
/// `set`, cut by `seed`. What the household layer hangs on a style's lines
/// and poles ([`crate::surface::WashLine`]).
pub fn washing_run(g: &mut Geometry, set: usize, seed: u64) {
    let cl = CLOTH[set % 3];
    let n = 3 + (hmix(seed, 1) % 2) as usize;
    let step = RUN / n as f32;
    for k in 0..n {
        let z = -RUN * 0.5 + step * (k as f32 + 0.5);
        let w = (step * (0.7 + 0.25 * h01(seed, 10 + k as u64))).min(0.5);
        let drop = 0.35 + 0.3 * h01(seed, 20 + k as u64);
        garment(g, Vec3::new(0.0, 0.0, z), Vec3::Z, w, drop, cl[(k + set) % 5], hmix(seed, 30 + k as u64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tris(g: &Geometry) -> usize {
        g.triangle_count()
    }

    #[test]
    fn one_bike_coarse_for_racks_fine_for_the_door() {
        let mut fine = Geometry::default();
        bicycle_local(&mut fine, Bike { fine: true, ..Bike::plain([0.4, 0.1, 0.1]) });
        let mut coarse = Geometry::default();
        bicycle_local(&mut coarse, Bike::plain([0.4, 0.1, 0.1]));
        assert!(tris(&coarse) * 2 < tris(&fine), "coarse {} fine {}", tris(&coarse), tris(&fine));
        // [r20-photo] 240 (was 200): twelve-segment wheels (were eight,
        // octagons a pace from the pavement); racks are Near detail.
        assert!(tris(&coarse) < 240, "a rack bike stays cheap: {}", tris(&coarse));
        // [r19-flagsR] FL10: a rack bike's wheels are open rings, not discs:
        // nothing of the wheel near its hub but the two spokes.
        let r = 0.34;
        let mut solid = 0;
        for (_, m) in coarse.iter() {
            for t in m.indices.chunks(3) {
                let c = t.iter().fold(Vec3::ZERO, |a, &i| a + Vec3::from(m.positions[i as usize])) / 3.0;
                let (dz, dy) = (c.z + 0.525, c.y - r);
                let d = (dz * dz + dy * dy).sqrt();
                // Inside the ring, off the spokes and the frame tubes (which
                // leave the hub up and forward).
                if d > 0.06 && d < r * 0.75 && dz.abs() > 0.03 && dy.abs() > 0.03 && dz < 0.0 {
                    solid += 1;
                }
            }
        }
        assert_eq!(solid, 0, "a rack bike's rear wheel is open");
        // Placed along +x the bike runs along x.
        let mut g = Geometry::default();
        bicycle(&mut g, Pose::along(Vec3::new(10.0, 0.0, 5.0), Vec2::X), Bike::plain([0.4, 0.1, 0.1]));
        assert_eq!(g.iter().count(), 0, "a placed bike is near detail only");
        let xs: Vec<f32> = g.detail_iter(Lod::Near).flat_map(|(_, m)| m.positions.iter().map(|p| p[0])).collect();
        let span = xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
        assert!(span > 1.4, "length along x: {span}");
    }

    #[test]
    fn a_washing_run_hangs_below_its_line_and_keeps_its_length() {
        let mut g = Geometry::default();
        washing_run(&mut g, 1, 42);
        for (_, m) in g.iter() {
            for p in &m.positions {
                assert!(p[1] <= 0.01 && p[1] > -0.8, "{p:?}");
                assert!(p[2].abs() <= RUN * 0.5 + 0.2, "{p:?}");
            }
        }
        assert!(tris(&g) > 0);
    }

    #[test]
    fn every_tree_and_planter_stands_on_its_ground() {
        for kind in [TreeKind::Round, TreeKind::Conifer, TreeKind::Palm, TreeKind::Dead, TreeKind::Ball] {
            let mut g = Geometry::default();
            tree(&mut g, Vec2::new(3.0, 4.0), 2.0, kind, 4.0, 2.0, [0.3, 0.2, 0.1], [0.1, 0.3, 0.1]);
            let lo = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(f32::MAX, f32::min);
            assert!((1.85..=2.05).contains(&lo), "{kind:?} foot at {lo}");
        }
        for kind in [Planter::Tub, Planter::Trough { yaw: 0.3 }, Planter::Pot { seed: 7 }] {
            let mut g = Geometry::default();
            planter(&mut g, Vec2::ZERO, 1.0, kind, 0.4, [0.5; 3], [0.1, 0.3, 0.1]);
            let lo = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(f32::MAX, f32::min);
            assert!((lo - 1.0).abs() < 0.02, "{kind:?} foot at {lo}");
        }
    }
}
