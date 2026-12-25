//! [r26-backlots] A neighbour's back plot drawn as its building grows
//! (Harvey 2026-12-02: "extend each architecture in a similar way"):
//!
//! - a house's **back yard**: a white picket fence round a lawn, and a
//!   children's playground or a swimming pool with loungers;
//! - a **granny flat**: a small house in the house's own style, in a
//!   fenced lawn, a path to the house;
//! - a store's **car park**: asphalt, the sim's bays painted, cars in a
//!   share of them, a low kerb round it;
//! - a hotel's or a block of flats' **second block**: the same style (the
//!   one its first block was drawn in) on the plot, joined to the first by
//!   a low link block, and by a glazed skybridge when both stand tall.
//!
//! Placed in world coordinates from the plot's outline; `toward` is the
//! owner's plot centre. The building itself is the style grammar's own
//! (`generate_styled_extras`) on a plot cut to the rectangle the sim sized
//! it by (`nd_sim::estate::back_wing_rect`).

use crate::buildings::kit::{fence_run, hedge_run};
use crate::buildings::parts::{mul, offset_poly, pick, rgba};
use crate::buildings::{generate_styled_extras, BuildingRules, Extras, Style};
use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::rng_for;
use nd_sim::zoning::{point_in_polygon, polygon_area};
use nd_sim::{LandUse, Lot, Tier};
use rand::Rng;

/// White picket fence paint.
const PICKET: [f32; 3] = [0.92, 0.92, 0.9];
/// Pool water (lit a little, so it reads at night too).
const POOL_WATER: [f32; 3] = [0.18, 0.55, 0.78];

fn bx(g: &mut Geometry, s: crate::surface::Surface, p: Vec2, y: f32, size: Vec3, yaw: f32, col: [f32; 3]) {
    g.part(s).boxed(Vec3::new(p.x, y, p.y), size, yaw, rgba(col));
}

/// The plot's outline counter-clockwise, its inset and its edges with
/// their inward normals; None for a scrap.
fn outline(lot: &Lot) -> Option<(Vec<Vec2>, Vec<Vec2>, Vec<(Vec2, Vec2, Vec2)>)> {
    let mut poly = lot.polygon.clone();
    if poly.len() < 3 {
        return None;
    }
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let inner = offset_poly(&poly, 0.25);
    if inner.len() < 3 || polygon_area(&inner).abs() < 4.0 {
        return None;
    }
    let n = poly.len();
    let edges = (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let d = (b - a).normalize_or_zero();
            (a, b, Vec2::new(-d.y, d.x))
        })
        .collect();
    Some((poly, inner, edges))
}

/// A white picket fence round the plot, 1.1 m.
fn picket_fence(g: &mut Geometry, rng: &mut impl Rng, edges: &[(Vec2, Vec2, Vec2)]) {
    for (a, b, inward) in edges {
        let d = (*b - *a).normalize_or_zero();
        if a.distance(*b) > 2.0 {
            let (p, q) = (*a + d * 0.4 + *inward * 0.3, *b - d * 0.4 + *inward * 0.3);
            fence_run(g, rng, p, q, *inward, 1.1, 0.0, PICKET, PICKET);
        }
    }
}

/// [r26-backlots] A house's back yard: lawn, a white picket fence, and a
/// playground (`pool` false) or a pool with its paving and loungers.
pub fn back_yard(g: &mut Geometry, lot: &Lot, toward: Vec2, pool: bool, tier: Tier, seed: u64, pal: &Palette) {
    let mut rng = rng_for(seed, 41);
    let Some((poly, inner, edges)) = outline(lot) else { return };
    g.part(Lawn).ground_polygon(&inner, 0.04, rgba(mix_green(pal)));
    picket_fence(g, &mut rng, &edges);
    let fit = nd_sim::estate::back_wing_rect(&poly, toward);
    if pool {
        if let Some((c, half, yaw)) = fit {
            // The pool in the middle of the space that fits, its paving
            // round it, loungers along one long side.
            let (w, d) = ((half.x * 2.0 - 3.0).clamp(3.0, 12.0), (half.y * 2.0 - 3.0).clamp(2.5, 6.0));
            let along = Vec2::new(yaw.cos(), yaw.sin());
            let across = along.perp();
            bx(g, Paving, c, 0.08, Vec3::new(w + 2.4, 0.16, d + 2.4), yaw, mul(pal.paving, 1.25));
            bx(g, Glow, c, 0.17, Vec3::new(w, 0.04, d), yaw, POOL_WATER);
            g.lod(Lod::Mid, |g| {
                let n = ((w / 2.2) as i32).clamp(1, 4);
                for k in 0..n {
                    let t = (k as f32 + 0.5) / n as f32 - 0.5;
                    let p = c + along * (t * w) + across * (d * 0.5 + 0.8);
                    if point_in_polygon(p, &poly) {
                        bx(g, Matte, p, 0.3, Vec3::new(0.7, 0.12, 1.8), yaw + std::f32::consts::FRAC_PI_2, [0.95, 0.95, 0.93]);
                    }
                }
                // A parasol at one end.
                let p = c - along * (w * 0.5 + 0.6) + across * (d * 0.5 + 0.6);
                if point_in_polygon(p, &poly) {
                    g.part(Metal).cylinder(p, 0.04, 0.04, 0.0, 2.2, 4, rgba(pal.steel));
                    let col = pick(&mut rng, &pal.awning_colors);
                    g.part(Tarp).cylinder_capped(p, 1.2, 0.1, 2.0, 2.35, 8, false, true, rgba(col));
                }
            });
            return;
        }
    }
    // A playground in the largest circle that fits (or a sandpit and a
    // swing on a scrap).
    let (c, r, yaw) = match fit {
        Some((c, half, yaw)) => (c, half.x.min(half.y).clamp(2.0, 6.0), yaw),
        None => (nd_sim::zoning::inner_center(&poly), 2.0, 0.0),
    };
    crate::buildings::park_playground(g, &mut rng, c, r, yaw, tier, pal);
}

fn mix_green(pal: &Palette) -> [f32; 3] {
    crate::buildings::parts::mix(pal.foliage, pal.foliage_dry, 0.1)
}

/// [r26-backlots] A store's car park: asphalt, the sim's bays
/// (`nd_sim::parking_layout::surface_bays`, as many as it counts) painted,
/// cars in `occupancy` of them, a low kerb and lamps.
pub fn back_car_park(g: &mut Geometry, lot: &Lot, occupancy: f32, seed: u64, pal: &Palette) {
    let mut rng = rng_for(seed, 43);
    let Some((poly, inner, edges)) = outline(lot) else { return };
    g.part(Asphalt).ground_polygon(&inner, 0.04, rgba(mul(pal.asphalt, 1.2)));
    let mut l = lot.clone();
    l.polygon = poly.clone();
    let bays = nd_sim::parking_layout::surface_bays(&l);
    let line = mul(pal.lane_marker, 0.7);
    for (i, (p, yaw)) in bays.iter().enumerate() {
        let (sn, cs) = yaw.sin_cos();
        for s in [-1.0f32, 1.0] {
            let q = *p + Vec2::new(-sn, cs) * (1.25 * s);
            g.part(Paint).decal(Vec3::new(q.x, 0.06, q.y), Vec3::new(cs, 0.0, sn), Vec3::new(-sn, 0.0, cs), 4.6, 0.1, Vec3::Y, rgba(line));
        }
        // Cars in a share of the bays, picked by the seed.
        if nd_sim::hash::hash01(seed, i as u64, 0xCA5) < occupancy {
            let col = pick(&mut rng, &pal.car_colors);
            bx(g, Metal, *p, 0.6, Vec3::new(4.3, 0.8, 1.8), *yaw, col);
            let cab = *p - Vec2::new(cs, sn) * 0.3;
            bx(g, Glass, cab, 1.25, Vec3::new(2.2, 0.55, 1.6), *yaw, mul(pal.glass_dark, 0.9));
        }
    }
    for (a, b, inward) in &edges {
        let d = (*b - *a).normalize_or_zero();
        let len = a.distance(*b);
        if len > 2.0 {
            let m = (*a + *b) * 0.5 + *inward * 0.35;
            bx(g, Concrete, m, 0.12, Vec3::new(len - 0.8, 0.24, 0.25), d.y.atan2(d.x), mul(pal.paving, 0.9));
        }
        if len > 14.0 {
            let p = *a + d * (len * 0.5) + *inward * 0.8;
            g.part(Metal).cylinder(p, 0.08, 0.08, 0.0, 6.0, 4, rgba(pal.steel));
            bx(g, Glow, p + *inward * 0.4, 6.0, Vec3::new(0.9, 0.18, 0.4), d.y.atan2(d.x), pal.street_lamp);
        }
    }
}

/// [r26-backlots] A plot cut to a rectangle (centre `c`, half sizes
/// across and along the way to the owner, `yaw` of the across axis),
/// fronting the owner: the plot a granny flat or a second block is drawn
/// on.
pub fn rect_lot(base: &Lot, c: Vec2, half: Vec2, yaw: f32, to_owner: Vec2) -> Lot {
    let across = Vec2::new(yaw.cos(), yaw.sin());
    let to_owner = if to_owner.dot(across.perp()) >= 0.0 { across.perp() } else { -across.perp() };
    // Front edge on the owner's side; counter-clockwise outline.
    let f0 = c + to_owner * half.y - across * half.x;
    let f1 = c + to_owner * half.y + across * half.x;
    let b1 = c - to_owner * half.y + across * half.x;
    let b0 = c - to_owner * half.y - across * half.x;
    // Corners from the front, its inward normal into the plot.
    let along = (f1 - f0).normalize_or_zero();
    let inward = Vec2::new(-along.y, along.x);
    let (a0, a1, a2, a3) = if inward.dot(-to_owner) > 0.0 { (f0, f1, b1, b0) } else { (f1, f0, b0, b1) };
    let mut lot = base.clone();
    let mut poly = vec![a0, a1, a2, a3];
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    lot.polygon = poly;
    lot.corners = [a0, a1, a2, a3];
    lot.front_edge = [a0, a1];
    lot.front_dir = to_owner;
    lot.center = c;
    lot.landlocked = false;
    lot.park = None;
    lot
}

/// What the owner's building looks like, for its granny flat or second
/// block.
pub struct Owner<'a> {
    /// Its plot(s) as drawn (`World::footprint`).
    pub footprint: &'a [Vec2],
    /// Its height over the ground, m.
    pub top: f32,
    pub style: Option<Style>,
    pub land_use: LandUse,
    pub floors: u8,
    pub tier: Tier,
    pub condition: f32,
    pub seed: u64,
}

/// [r26-backlots] A granny flat taller than this (two storeys and a roof)
/// is drawn as a low variant of its style (`low_variant`).
const ADU_MAX_TOP_M: f32 = 11.0;

/// Styles a second block is never drawn in (they stand for one building
/// on its own site): the league towers, arcologies, landmarks, the blocks
/// of a housing estate.
fn copyable(s: Style) -> bool {
    !(s.is_attraction() || matches!(s, Style::Supertall | Style::MegaBlock) || Style::ESTATES.contains(&s))
}

/// [r26-backlots] A granny flat (`adu`) or a second block on the back
/// plot `lot`, `floors` high, in the owner's style (or, when that is one
/// of a kind, one picked for the plot from the same district look): its
/// ground (a fenced lawn for a flat, paving for a block), the building,
/// and for a block a link block to the first and a skybridge when both
/// are tall. `extras` carry the look and story (no units, signs or pads).
#[allow(clippy::too_many_arguments)]
pub fn back_building(g: &mut Geometry, lot: &Lot, adu: bool, floors: u8, toward: Vec2, owner: &Owner, rules: &BuildingRules, pal: &Palette, extras: &Extras) {
    let mut rng = rng_for(owner.seed, 47);
    let Some((poly, inner, edges)) = outline(lot) else { return };
    let Some((c, half, yaw)) = nd_sim::estate::back_wing_rect(&poly, toward) else { return back_yard(g, lot, toward, false, owner.tier, owner.seed, pal) };
    let to_owner = (toward - c).normalize_or(Vec2::Y);
    if adu {
        g.part(Lawn).ground_polygon(&inner, 0.04, rgba(mix_green(pal)));
        picket_fence(g, &mut rng, &edges);
    } else {
        g.part(Paving).ground_polygon(&inner, 0.04, rgba(mul(pal.paving, 1.0)));
        for (a, b, inward) in &edges {
            let d = (*b - *a).normalize_or_zero();
            if a.distance(*b) > 2.0 {
                hedge_run(g, *a + d * 0.5 + *inward * 0.4, *b - d * 0.5 + *inward * 0.4, *inward, 0.8, 0.6, mul(pal.foliage, 0.85));
            }
        }
    }
    // A granny flat is a small house: at most 9 m by 8 m, set back from
    // the fence; a second block fills the room (1.5 m kept for a path).
    let full = half;
    let half = if adu { Vec2::new(half.x.min(4.5), half.y.min(4.0)) } else { Vec2::new((half.x - 0.75).max(3.0), (half.y - 0.75).max(3.0)) };
    let site = rect_lot(lot, c, half, yaw, to_owner);
    let style = match owner.style.filter(|s| copyable(*s)) {
        Some(s) => s,
        None => crate::buildings::choose_style(&site, owner.land_use, floors, owner.tier, owner.seed ^ 0xA22E, rules, extras),
    };
    let extras = &Extras { live_trees: g.live_trees, ..*extras };
    let mut building = generate_styled_extras(&site, owner.land_use, floors.max(1), owner.tier, owner.condition, owner.seed ^ 0xA22E, style, rules, pal, extras);
    // [r26-backlots] (re-review) Some house styles (the McMansion, the
    // mansion) set the house back behind a front garden: on a granny flat's
    // 9 m by 8 m they drew the gate, hedge and palms and no house. The
    // flat's ground is then made bigger (up to the plot's room) until the
    // style draws its house.
    let mut half = half;
    if adu && roofed_area(&building) < ADU_MIN_ROOF_M2 {
        for (hx, hy) in [(6.0f32, 5.5f32), (8.0, 7.0), (10.0, 9.0), (13.0, 11.0)] {
            let h = Vec2::new(full.x.min(hx), full.y.min(hy));
            let g = generate_styled_extras(&rect_lot(lot, c, h, yaw, to_owner), owner.land_use, floors.max(1), owner.tier, owner.condition, owner.seed ^ 0xA22E, style, rules, pal, extras);
            let done = roofed_area(&g) >= ADU_MIN_ROOF_M2;
            (building, half) = (g, h);
            if done || h.x >= full.x && h.y >= full.y {
                break;
            }
        }
    }
    // [r26-backlots] (re-review) Some styles stand taller than the
    // storeys asked (they draw at least 3 or 4: a 1-storey flat in the
    // balcony-slab look came out 15.9 m). Such a granny flat is a low
    // version of the same building: its ground storey and its roof, the
    // storeys between left out (`low_variant`), so it keeps the house's
    // own walls, windows and roof (Harvey's rule: "an ADU in the house's
    // own style"), never another style.
    if adu && top_of(&building) > ADU_MAX_TOP_M {
        low_variant(&mut building, floors.max(1));
        LOW_VARIANTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let top = top_of(&building);
    g.append(&building);
    // The way to the first: from the face toward the owner to its plot's
    // edge and on 3 m into it.
    let face = c + to_owner * half.y;
    let edge = ray_to_outline(face, to_owner, owner.footprint).unwrap_or(face + to_owner * 2.0);
    let end = edge + to_owner * 3.0;
    let gap = face.distance(end);
    let mid = (face + end) * 0.5;
    let link_yaw = to_owner.y.atan2(to_owner.x);
    if adu {
        g.part(Paving).ground_strip(&[face, edge], 1.1, 0.06, rgba(mul(pal.paving, 1.1)));
        return;
    }
    if gap > 0.5 && gap < 40.0 {
        // A link block: two storeys, a third of the block's width, its
        // walls the block's own (the first wall colour the style used).
        let w = (half.x * 2.0 * 0.35).clamp(4.0, 9.0);
        let h = top.min(7.0).max(3.5);
        let wall = pick(&mut rng, &pal.panel);
        bx(g, Panel, mid, h * 0.5, Vec3::new(gap, h, w), link_yaw, wall);
        bx(g, Concrete, mid, h + 0.15, Vec3::new(gap + 0.2, 0.3, w + 0.2), link_yaw, mul(pick(&mut rng, &pal.concrete), 0.85));
        g.lod(Lod::Near, |g| {
            for s in [-1.0f32, 1.0] {
                let p = mid + to_owner.perp() * (w * 0.5 + 0.05) * s;
                bx(g, Glass, p, h * 0.55, Vec3::new(gap * 0.8, h * 0.35, 0.08), link_yaw, pal.glass_dark);
            }
        });
        // A skybridge where both blocks stand tall.
        let low = top.min(owner.top);
        if low >= 18.0 {
            let y = (low * 0.6).max(12.0);
            let sw = 3.2;
            bx(g, Glass, mid, y, Vec3::new(gap, 3.2, sw), link_yaw, mul(pal.glass_dark, 1.1));
            bx(g, Metal, mid, y - 1.75, Vec3::new(gap + 0.2, 0.3, sw + 0.3), link_yaw, mul(pal.steel, 0.8));
            bx(g, Metal, mid, y + 1.75, Vec3::new(gap + 0.2, 0.3, sw + 0.3), link_yaw, mul(pal.steel, 0.8));
            g.lod(Lod::Mid, |g| {
                bx(g, Glow, mid, y + 1.4, Vec3::new(gap * 0.9, 0.06, 0.3), link_yaw, mul(pal.street_lamp, 0.8));
            });
        }
    }
}

/// [r26-backlots] Granny flats drawn as a low variant of their style so
/// far in this process (`low_variant`), for the log and probes.
pub static LOW_VARIANTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Storey height a low variant keeps per storey asked, and the most of the
/// top (roof, parapet, crown) it keeps over them.
const LOW_STOREY_M: f32 = 3.2;
const LOW_ROOF_M: f32 = 4.5;

/// [r26-backlots] (re-review) `g`, a building drawn taller than `floors`
/// storeys, made low: everything up to `floors` storeys stays as drawn, the
/// top [`LOW_ROOF_M`] (the roof, its parapet and gear) is lowered onto
/// them, and what lay between is folded to nothing. The height map is
/// continuous and never decreasing, so walls stay closed: the ground
/// storey keeps its windows and doors, the roof its form, both in the
/// style's own materials.
fn low_variant(g: &mut Geometry, floors: u8) {
    let top = top_of(g);
    let cut = floors as f32 * LOW_STOREY_M;
    // The main roof: the height with the most upward-facing area (not
    // leaves or trunks). All of it and what stands on it is kept when that
    // fits under the cap; else only the top of the crown.
    let mut by_h: std::collections::BTreeMap<i32, f32> = std::collections::BTreeMap::new();
    for (surf, m) in g.iter() {
        if NOT_BUILT.contains(&surf) {
            continue;
        }
        for t in m.indices.chunks_exact(3) {
            let [p, q, r] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let n = (q - p).cross(r - p);
            if n.y > 0.0 && n.y / n.length().max(1e-6) > 0.9 && p.y > cut {
                *by_h.entry((p.y * 10.0).round() as i32).or_default() += n.length() * 0.5;
            }
        }
    }
    let main_roof = by_h.iter().max_by(|a, b| a.1.total_cmp(b.1).then(a.0.cmp(b.0))).map(|(h, _)| *h as f32 / 10.0);
    let room = (ADU_MAX_TOP_M - cut).max(1.0);
    let roof = match main_roof {
        Some(h) if top - h + 0.1 <= room => top - h + 0.1,
        _ => LOW_ROOF_M.min(room),
    }
    .min(top - cut);
    if roof <= 0.0 {
        return;
    }
    let from = top - roof;
    let drop = from - cut;
    let map = |y: f32| {
        if y <= cut {
            y
        } else if y < from {
            cut
        } else {
            y - drop
        }
    };
    // What lies wholly between (a middle storey's balconies, windows,
    // signs) is left out; walls that run through are folded.
    let between = |y: f32| y > cut + 0.05 && y < from - 0.05;
    for m in g.parts.iter_mut().chain(g.detail.iter_mut().flatten()) {
        let pos = &m.positions;
        let keep: Vec<u32> = m.indices.chunks_exact(3).filter(|t| !t.iter().all(|&i| between(pos[i as usize][1]))).flatten().copied().collect();
        m.indices = keep;
        for p in &mut m.positions {
            p[1] = map(p[1]);
        }
    }
    for p in g.lamps.iter_mut().chain(g.pads.iter_mut()).chain(g.trees.iter_mut().map(|t| &mut t.at)) {
        p.y = map(p.y);
    }
    for w in &mut g.washing {
        (w.a.y, w.b.y) = (map(w.a.y), map(w.b.y));
    }
    for gu in &mut g.gutters {
        (gu.a.y, gu.b.y) = (map(gu.a.y), map(gu.b.y));
    }
}

/// What is no roof however flat it lies: leaves, wood (trunks, fences),
/// lawn, lamps and signs. [r46-trees] (`Leaves` and `Bark`, what trees have
/// been drawn with since round 36, were missing: the palms of a front garden
/// passed for the granny flat's roof.)
const NOT_BUILT: [crate::surface::Surface; 6] = [Foliage, Leaves, Bark, Lawn, Wood, Glow];

/// [r26-backlots] A granny flat drawn with less roof than this has no
/// house (only its style's garden, gate or trees).
const ADU_MIN_ROOF_M2: f32 = 15.0;

/// Roof over `g` (m2): upward-facing faces above 2.5 m ([`NOT_BUILT`] left
/// out).
fn roofed_area(g: &Geometry) -> f32 {
    let mut a = 0.0;
    for (surf, m) in g.iter() {
        if NOT_BUILT.contains(&surf) {
            continue;
        }
        for t in m.indices.chunks_exact(3) {
            let [p, q, r] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            if p.y.min(q.y).min(r.y) < 2.5 {
                continue;
            }
            let n = (q - p).cross(r - p);
            if n.length() > 0.0 && n.y.abs() / n.length() > 0.5 {
                a += n.length() * 0.5;
            }
        }
    }
    a
}

/// Every vertex of `g`, its detail layers too.
fn positions(g: &Geometry) -> impl Iterator<Item = [f32; 3]> + '_ {
    g.iter().flat_map(|(_, m)| m.positions.iter().copied()).chain(g.detail.iter().flatten().flat_map(|m| m.positions.iter().copied()))
}

/// The highest point of `g` over its ground.
fn top_of(g: &Geometry) -> f32 {
    positions(g).fold(0.0f32, |m, p| m.max(p[1]))
}

/// Where a ray from `from` along `dir` first meets outline `poly`.
fn ray_to_outline(from: Vec2, dir: Vec2, poly: &[Vec2]) -> Option<Vec2> {
    let n = poly.len();
    let mut best: Option<f32> = None;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let e = b - a;
        let den = dir.perp_dot(e);
        if den.abs() < 1e-6 {
            continue;
        }
        let t = (a - from).perp_dot(e) / den;
        let u = (a - from).perp_dot(dir) / den;
        if t >= 0.0 && (0.0..=1.0).contains(&u) && best.is_none_or(|x| t < x) {
            best = Some(t);
        }
    }
    best.map(|t| from + dir * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn lot_of_pub(poly: Vec<Vec2>) -> Lot {
        lot_of(poly)
    }

    fn lot_of(poly: Vec<Vec2>) -> Lot {
        use nd_sim::roads::RoadNetwork;
        use nd_sim::zoning::{generate_lots, Zone, ZoneId};
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-300.0, -40.0), Vec2::new(300.0, -40.0)], 1, 1);
        let zone = Zone { polygon: vec![Vec2::new(-100.0, -34.0), Vec2::new(100.0, -34.0), Vec2::new(100.0, 10.0), Vec2::new(-100.0, 10.0)], land_use: LandUse::Residential };
        let mut lots = slotmap::SlotMap::with_key();
        generate_lots(ZoneId::default(), &zone, &roads, &mut lots, &[]);
        let mut l = lots.values().next().cloned().expect("a lot");
        l.polygon = poly;
        l
    }

    fn inside_all(g: &Geometry, poly: &[Vec2], slack: f32, what: &str) {
        for (_, m) in g.iter() {
            for p in &m.positions {
                let q = Vec2::new(p[0], p[2]);
                assert!(point_in_polygon(q, poly) || crate::buildings::parts::distance_to_boundary(q, poly) < slack, "{what} stays on its plot: {q}");
            }
        }
    }

    /// [r26-backlots] A house's back yard draws its pool or its playground
    /// inside the fence, on a plain plot and on a notched one.
    #[test]
    fn house_yards_draw_inside_their_plot() {
        let pal = Palette::default();
        let square = vec![Vec2::new(0.0, 0.0), Vec2::new(24.0, 0.0), Vec2::new(24.0, 20.0), Vec2::new(0.0, 20.0)];
        let ell = vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 12.0), Vec2::new(12.0, 12.0), Vec2::new(12.0, 30.0), Vec2::new(0.0, 30.0)];
        for poly in [square, ell] {
            let lot = lot_of(poly.clone());
            for pool in [false, true] {
                let mut g = Geometry::default();
                back_yard(&mut g, &lot, Vec2::new(12.0, -20.0), pool, Tier::Mid, 7, &pal);
                assert!(g.triangle_count() > 100, "pool {pool} draws");
                inside_all(&g, &poly, 1.0, if pool { "pool" } else { "playground" });
            }
            let mut g = Geometry::default();
            back_car_park(&mut g, &lot, 0.6, 7, &pal);
            assert!(g.triangle_count() > 0, "car park draws");
            inside_all(&g, &poly, 1.0, "car park");
        }
    }

    /// [r26-backlots] A second block stands in the owner's style on the
    /// plot, reaches the owner with its link, and has a skybridge only
    /// when both are tall; a granny flat is a small house.
    #[test]
    fn a_second_block_is_drawn_in_the_owners_style_and_joined_to_it() {
        let pal = Palette::default();
        let rules = BuildingRules::default();
        let back = vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 25.0), Vec2::new(0.0, 25.0)];
        let own = vec![Vec2::new(0.0, -30.0), Vec2::new(30.0, -30.0), Vec2::new(30.0, 0.0), Vec2::new(0.0, 0.0)];
        let lot = lot_of(back.clone());
        let mk = |floors: u8, top: f32| Owner { footprint: &own, top, style: None, land_use: LandUse::Residential, floors, tier: Tier::Mid, condition: 1.0, seed: 11 };
        let mut tall = Geometry::default();
        back_building(&mut tall, &lot, false, 10, Vec2::new(15.0, -15.0), &mk(10, 34.0), &rules, &pal, &Extras::default());
        let mut low = Geometry::default();
        back_building(&mut low, &lot, false, 3, Vec2::new(15.0, -15.0), &mk(3, 10.0), &rules, &pal, &Extras::default());
        let top = top_of;
        assert!(top(&tall) > 25.0 && top(&low) < 20.0, "as tall as its floors: {} / {}", top(&tall), top(&low));
        // The link reaches into the owner's plot.
        let reach = |g: &Geometry| positions(g).any(|p| p[2] < -1.5);
        assert!(reach(&tall) && reach(&low), "a link block to the first");
        // Skybridge: glass high over the gap only on the tall pair.
        let high_in_gap = |g: &Geometry| positions(g).any(|p| p[2] < -0.5 && p[1] > 12.0);
        assert!(high_in_gap(&tall) && !high_in_gap(&low), "a skybridge between tall blocks only");
        let mut flat = Geometry::default();
        back_building(&mut flat, &lot, true, 1, Vec2::new(15.0, -15.0), &mk(2, 7.0), &rules, &pal, &Extras::default());
        assert!(top(&flat) < 12.0 && flat.triangle_count() > 0, "a granny flat is a small house: {}", top(&flat));
    }
}

#[cfg(test)]
mod adu_low_variant_tests {
    use super::*;

    /// [r26-backlots] (re-review) A granny flat behind a house whose style
    /// draws taller than its storeys (the balcony slab draws at least four)
    /// is that same building made low: under the cap, its walls' colours
    /// (the house styles a house, however far back they set it)
    /// all the style's own, its roof kept; and every style that can be
    /// copied comes out under the cap.
    #[test]
    fn a_granny_flat_too_tall_in_its_style_is_a_low_version_of_that_style() {
        let pal = Palette::default();
        let rules = BuildingRules::default();
        let back = vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 25.0), Vec2::new(0.0, 25.0)];
        let own = vec![Vec2::new(0.0, -30.0), Vec2::new(30.0, -30.0), Vec2::new(30.0, 0.0), Vec2::new(0.0, 0.0)];
        let lot = super::tests::lot_of_pub(back);
        let colours = |g: &Geometry| -> std::collections::BTreeSet<[u32; 4]> { g.iter().flat_map(|(_, m)| m.colors.iter().map(|c| c.map(f32::to_bits))).collect() };
        let mut low = 0;
        for s in Style::ALL.into_iter().filter(|s| copyable(*s)) {
            let owner = Owner { footprint: &own, top: 7.0, style: Some(s), land_use: LandUse::Residential, floors: 2, tier: Tier::Mid, condition: 1.0, seed: 11 };
            let before = LOW_VARIANTS.load(std::sync::atomic::Ordering::Relaxed);
            let mut flat = Geometry::default();
            back_building(&mut flat, &lot, true, 1, Vec2::new(15.0, -15.0), &owner, &rules, &pal, &Extras::default());
            assert!(top_of(&flat) <= ADU_MAX_TOP_M + 0.01 && flat.triangle_count() > 0, "{s:?}: a granny flat is low: {}", top_of(&flat));
            // The house styles draw a house, not only their front garden
            // (the McMansion drew its gate and palms and no house).
            if matches!(s, Style::McMansion | Style::Mansion | Style::Villas | Style::Suburb | Style::BalconySlab | Style::Brutalist | Style::Stacks) {
                assert!(roofed_area(&flat) >= ADU_MIN_ROOF_M2, "{s:?}: a granny flat has a house: {} m2 of roof", roofed_area(&flat));
            }
            if s == Style::BalconySlab {
                assert!(LOW_VARIANTS.load(std::sync::atomic::Ordering::Relaxed) > before, "the balcony slab's flat is its low version");
                // The same building drawn tall, in its own colours.
                let Some((c, half, yaw)) = nd_sim::estate::back_wing_rect(&lot.polygon, Vec2::new(15.0, -15.0)) else { panic!("a rect") };
                let site = rect_lot(&lot, c, Vec2::new(half.x.min(4.5), half.y.min(4.0)), yaw, (Vec2::new(15.0, -15.0) - c).normalize_or(Vec2::Y));
                let tall = generate_styled_extras(&site, LandUse::Residential, 1, Tier::Mid, 1.0, 11 ^ 0xA22E, s, &rules, &pal, &Extras::default());
                let (own_c, flat_c) = (colours(&tall), colours(&flat));
                let alien = flat_c.iter().filter(|c| !own_c.contains(*c)).count();
                // The yard's lawn, fence and path are the flat's ground, not its walls.
                assert!(alien <= 8, "the flat's walls and roof are the slab's own: {alien} other colours");
                assert!(top_of(&flat) > 5.0, "it keeps its roof over the storey: {}", top_of(&flat));
                low += 1;
            }
        }
        assert_eq!(low, 1);
    }
}

#[cfg(test)]
mod adu_size_probe {
    use super::*;
    /// Probe: each style's granny flat, its height and roof.
    /// `cargo test -p nd_procgen adu_sizes -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn adu_sizes() {
        let pal = Palette::default();
        let rules = BuildingRules::default();
        let back = vec![Vec2::new(0.0, 0.0), Vec2::new(40.0, 0.0), Vec2::new(40.0, 35.0), Vec2::new(0.0, 35.0)];
        let own = vec![Vec2::new(0.0, -30.0), Vec2::new(40.0, -30.0), Vec2::new(40.0, 0.0), Vec2::new(0.0, 0.0)];
        let lot = super::tests::lot_of_pub(back);
        for s in Style::ALL.into_iter().filter(|s| copyable(*s)) {
            let owner = Owner { footprint: &own, top: 9.0, style: Some(s), land_use: LandUse::Residential, floors: 2, tier: Tier::High, condition: 1.0, seed: 11 };
            let mut g = Geometry::default();
            back_building(&mut g, &lot, true, 1, Vec2::new(20.0, -15.0), &owner, &rules, &pal, &Extras::default());
            println!("{s:?}: top {:.1} roof {:.0}", top_of(&g), roofed_area(&g));
        }
    }
}
