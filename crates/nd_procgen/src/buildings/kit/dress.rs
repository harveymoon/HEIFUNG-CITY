//! [r41-homes] The lived-in layer the homes share: weathering (dirt up the
//! foot of a wall, streaks under sills and copings), the services on a wall
//! (electric and gas meters, an AC condenser on its pad, a tap, the cable
//! up to the eaves), what stands on a pitched roof (a soil vent, solar
//! panels on one slope) and what stands by the door of a block of flats
//! (an intercom, a bank of letter boxes, the number, a bin store).
//!
//! Everything here is placed by a hash of the building's seed and the spot
//! (never a draw from the style's stream), so adding it moves nothing else
//! and the same seed draws the same home. Bands: the dirt, the condenser,
//! the bin store and solar panels read from a few blocks (`Lod::Mid`); the
//! streaks, meters, pipes, vents, letter boxes and bins are street grain
//! (`Lod::Near`). See `docs/rendering_detail.md`.

use super::super::parts::*;
use super::super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};

/// Decal depths off the centimetre grid and clear of `depth::GRIME` (0.02)
/// and the window frames (0.03): dirt at a wall's foot, streaks over it.
pub(crate) const DIRT_D: f32 = 0.0183;
pub(crate) const STREAK_D: f32 = 0.0217;
/// What runs down a wall: soot, algae and dust, toward which a streak's
/// top is mixed.
const GRIME_DARK: [f32; 3] = [0.07, 0.07, 0.06];
/// Splashed earth at the foot of a wall.
const SOIL: [f32; 3] = [0.16, 0.13, 0.10];
/// Gray utility plastic: meter boxes, conduit.
const UTILITY: [f32; 3] = [0.52, 0.52, 0.49];
/// Gas pipe yellow, faded.
const GAS: [f32; 3] = [0.62, 0.50, 0.12];

/// A hash in 0..1 of the building's seed, a salt, a lot-local spot and a
/// counter: the one source of every choice in this module.
pub(crate) fn spot01(c: &Ctx, salt: u64, p: Vec2, k: u64) -> f32 {
    let spot = ((p.x * 10.0).round() as i64 as u64) ^ (((p.y * 10.0).round() as i64 as u64) << 21) ^ (k << 42);
    (crate::hash::hash2_salted(c.seed, spot, salt) & 0xFFFF) as f32 / 65_536.0
}

/// A wall-colored decal on `face` whose top edge is `top` and bottom edge
/// `bottom` (the colors blend between them), in the wall's own surface so
/// its texture runs on: a streak that fades into the wall, a dirt band that
/// darkens toward the ground.
#[allow(clippy::too_many_arguments)]
fn gradient(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, t: f32, y_top: f32, d: f32, w: f32, h: f32, top: [f32; 3], bottom: [f32; 3]) {
    if w <= 0.02 || h <= 0.02 {
        return;
    }
    let f = &c.frame;
    gradient3(g, s, f.at2(face.at(t, d), y_top), f.dir3(face.tangent), f.dir3(face.out), w, h, top, bottom);
}

/// [`gradient`] at a world point: a quad hanging from `top_mid` (the middle
/// of its top edge), `w` along `along` and `h` down, facing `out`, its top
/// edge `top` and its bottom `bottom`. For walls that are not a [`Face`]
/// (a drum's facet, a pod's flank).
#[allow(clippy::too_many_arguments)]
pub(crate) fn gradient3(g: &mut Geometry, s: Surface, top_mid: Vec3, along: Vec3, out: Vec3, w: f32, h: f32, top: [f32; 3], bottom: [f32; 3]) {
    if w <= 0.02 || h <= 0.02 {
        return;
    }
    let centre = top_mid - Vec3::Y * (h * 0.5);
    let m = g.part(s);
    let n0 = m.positions.len();
    m.decal(centre, along, Vec3::Y, w, h, out, rgba(top));
    for i in n0..m.positions.len() {
        if m.positions[i][1] < centre.y {
            m.colors[i] = rgba(bottom);
        }
    }
}

/// A run of rust or rain narrowing as it runs down: `w` wide at its top
/// (`top_mid`, color `top`) to 3 cm at its foot `h` below (color
/// `bottom`), along `along`, facing `out`. For streaks on a wall whose
/// own color is not known exactly (a container's jittered paint): the
/// foot ends in a point, not an edge.
#[allow(clippy::too_many_arguments)]
pub(crate) fn taper_streak(g: &mut Geometry, s: Surface, top_mid: Vec3, along: Vec3, out: Vec3, w: f32, h: f32, top: [f32; 3], bottom: [f32; 3]) {
    if w <= 0.04 || h <= 0.05 {
        return;
    }
    let a = along.normalize_or_zero();
    let foot = top_mid - Vec3::Y * h;
    let m = g.part(s);
    let n0 = m.positions.len();
    m.quad_facing([foot - a * 0.015, foot + a * 0.015, top_mid + a * (w * 0.5), top_mid - a * (w * 0.5)], out, rgba(top));
    for i in n0..m.positions.len() {
        if m.positions[i][1] < top_mid.y - h * 0.5 {
            m.colors[i] = rgba(bottom);
        }
    }
}

/// A streak's colors on a wall of `wall`: its dark top (darker with `wear`)
/// and the wall it fades into.
pub(crate) fn streak_colors(c: &Ctx, wall: [f32; 3], strength: f32) -> ([f32; 3], [f32; 3]) {
    (mix(wall, GRIME_DARK, (0.15 + 0.3 * dirt(c)) * strength), wall)
}

/// How dirty a home is: its wear, and a little for every building.
fn dirt(c: &Ctx) -> f32 {
    (0.25 + 0.75 * c.wear).clamp(0.0, 1.0)
}

/// Dirt up the foot of a wall from `y0`: splashed earth darkening the
/// bottom 0.3-0.8 m (more on a worn building), fading up into the wall
/// (`Lod::Mid`), at most `h_max` high, `d` off the face (a plinth's
/// proud). `s` and `wall` are the wall's surface and color.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dirt_band(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, wall: [f32; 3], y0: f32, d: f32, h_max: f32) {
    if face.len < 1.0 {
        return;
    }
    let k = dirt(c);
    let h = (0.3 + 0.5 * k * (0.6 + 0.4 * spot01(c, 0xD127, face.mid(), 1))).min(h_max);
    let foot = mix(wall, mix(SOIL, mul(wall, 0.5), 0.4), 0.25 + 0.4 * k);
    g.lod(Lod::Mid, |g| gradient(g, c, face, s, 0.0, y0 + h, d + DIRT_D, face.len - 0.04, h, wall, foot));
}

/// Streaks run down from a coping, parapet or eave at `y_top`: a few per
/// face where rain carried the dirt off the top, longer on a worn building
/// (`Lod::Near`), never below `y_low`.
pub(crate) fn coping_streaks(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, wall: [f32; 3], y_top: f32, y_low: f32) {
    if face.len < 2.0 || y_top - y_low < 1.0 {
        return;
    }
    let k = dirt(c);
    let n = ((face.len / 2.8) * (0.3 + 0.7 * k)).round() as u64;
    let dark = mix(wall, GRIME_DARK, 0.18 + 0.3 * k);
    g.lod(Lod::Near, |g| {
        for i in 0..n {
            let (r1, r2, r3) = (spot01(c, 0x5743, face.mid(), i), spot01(c, 0x5744, face.mid(), i), spot01(c, 0x5745, face.mid(), i));
            let t = (r1 - 0.5) * (face.len - 0.6);
            let w = 0.15 + 0.5 * r2;
            let h = ((0.6 + 2.6 * r3 * k).min(y_top - y_low)).max(0.3);
            gradient(g, c, face, s, t, y_top - 0.02, STREAK_D, w, h, dark, wall);
        }
    });
}

/// A streak under a window sill at `y` (the sill's underside), `w` wide:
/// on about a third of the windows of a clean house and most of a worn
/// one's (`Lod::Near`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sill_streak(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, wall: [f32; 3], t: f32, y: f32, w: f32) {
    let at = face.at(t, 0.0);
    let r = spot01(c, 0x5111, at, (y * 10.0) as u64);
    let k = dirt(c);
    if r > 0.2 + 0.6 * k || y < 0.8 {
        return;
    }
    let h = (0.4 + 1.1 * spot01(c, 0x5112, at, (y * 10.0) as u64) * k).min(y - 0.3);
    let dark = mix(wall, GRIME_DARK, 0.15 + 0.25 * k);
    g.lod(Lod::Near, |g| gradient(g, c, face, s, t, y - 0.01, STREAK_D + 0.0011, w * (0.55 + 0.4 * r), h, dark, wall));
}

/// The services on one wall of a house or a small block, from its floor at
/// `y0` (the ground floor's level) to its eaves at `y_top`, near one end of
/// the face: the electric meter box with its conduit up to the eaves (where
/// the supply comes in), a gas meter and its yellow riser on most, an
/// outdoor tap, and an AC condenser on a concrete pad on the ground in
/// front where there is lot for it. `ac` is the chance of the condenser.
pub(crate) fn wall_services(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, y_top: f32, ac: f32) {
    if face.len < 3.0 || c.reach_out(face) < -0.25 {
        return;
    }
    let side = if spot01(c, 0x5E01, face.mid(), 0) < 0.5 { -1.0 } else { 1.0 };
    let t0 = side * (face.len * 0.5 - 0.45);
    let f = &c.frame;
    let box_col = mix(UTILITY, GRIME_DARK, 0.25 * c.wear);
    g.lod(Lod::Near, |g| {
        // The electric meter cabinet, its window, and the conduit up.
        face.bx(g, f, Metal, t0, y0 + 1.35, 0.1, Vec3::new(0.4, 0.55, 0.2), box_col);
        face.decal(g, f, Glass, t0, y0 + 1.42, 0.2011, 0.18, 0.12, c.palette.glass_dark);
        let top = (y_top - 0.25).max(y0 + 1.9);
        face.bx(g, f, Matte, t0, (y0 + 1.62 + top) * 0.5, 0.035, Vec3::new(0.05, top - y0 - 1.62, 0.05), mul(box_col, 0.9));
        // The gas meter low down, and its riser out of the ground.
        if spot01(c, 0x5E02, face.mid(), 0) < 0.65 {
            let tg = t0 - side * 0.75;
            face.bx(g, f, Metal, tg, y0 + 0.62, 0.13, Vec3::new(0.34, 0.4, 0.24), mul(box_col, 1.05));
            face.bx(g, f, Metal, tg + side * 0.1, (y0 + 0.42) * 0.5, 0.08, Vec3::new(0.045, y0 + 0.42, 0.045), GAS);
        }
        // An outdoor tap.
        let tt = t0 - side * 1.35;
        face.bx(g, f, Metal, tt, y0 + 0.55, 0.05, Vec3::new(0.06, 0.06, 0.1), [0.55, 0.45, 0.25]);
    });
    // The condenser on its pad, its fan's grille and the line set into the wall.
    if spot01(c, 0x5E03, face.mid(), 0) < ac {
        let ta = t0 - side * 2.2;
        if [-0.2f32, 0.05, 0.3, 0.55, 0.8].iter().all(|d| c.inside_local(face.at(ta - 0.6, d + 0.3)) && c.inside_local(face.at(ta + 0.6, d + 0.3))) {
            let unit = mul(c.palette.steel, 0.95 - 0.25 * c.wear);
            g.lod(Lod::Mid, |g| {
                face.bx(g, f, Concrete, ta, 0.04, 0.55, Vec3::new(1.05, 0.08, 0.6), mul(c.palette.paving, 0.95));
                face.bx(g, f, Metal, ta, 0.08 + 0.36, 0.55, Vec3::new(0.86, 0.72, 0.34), unit);
            });
            g.lod(Lod::Near, |g| {
                face.decal(g, f, Matte, ta - 0.08, 0.44, 0.7213, 0.52, 0.52, mul(unit, 0.35));
                for k in 0..4 {
                    face.decal(g, f, Matte, ta - 0.08, 0.24 + 0.13 * k as f32, 0.7239, 0.52, 0.025, mul(unit, 1.1));
                }
                face.bx(g, f, Matte, ta + 0.36, 0.62, 0.21, Vec3::new(0.07, 0.07, 0.36), CHARCOAL);
            });
        }
    }
}

/// What stands by the door of a block of flats on `face` at `t` (a door
/// `w` wide at floor `y0`): the intercom panel and the house number beside
/// it, a bank of letter boxes on the other side when `letterboxes`
/// (`Lod::Near`), and when `bins` a bin
/// store (a low enclosure with the bins' lids showing over it) along the
/// face a few meters off, where the lot allows (`Lod::Mid`, the bins
/// `Lod::Near` from the prop library).
pub(crate) fn entry_dress(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y0: f32, w: f32, letterboxes: bool, bins: bool) {
    if c.reach_out(face) < -0.25 {
        return;
    }
    let f = &c.frame;
    let steel = [0.55, 0.56, 0.57];
    g.lod(Lod::Near, |g| {
        // The intercom: a brushed panel with a grille and buttons.
        let ti = t + w * 0.5 + 0.35;
        face.bx(g, f, Metal, ti, y0 + 1.4, 0.03, Vec3::new(0.18, 0.34, 0.05), steel);
        for k in 0..4 {
            face.decal(g, f, Matte, ti, y0 + 1.31 + 0.05 * k as f32, 0.0563, 0.1, 0.025, CHARCOAL);
        }
        // The number, white on blue.
        face.decal(g, f, Matte, ti, y0 + 1.9, 0.0261, 0.3, 0.2, [0.07, 0.15, 0.36]);
        face.decal(g, f, Matte, ti, y0 + 1.9, 0.0279, 0.16, 0.12, [0.8, 0.8, 0.78]);
        if !letterboxes {
            return;
        }
        // Letter boxes, two rows.
        let tl = t - w * 0.5 - 0.75;
        let n = 3 + (spot01(c, 0xE771, face.mid(), 0) * 3.0) as i32;
        let lw = 0.28;
        for k in 0..n {
            for row in 0..2 {
                let x = tl - (k as f32 - (n - 1) as f32 * 0.5) * (lw + 0.02);
                face.bx(g, f, Metal, x, y0 + 1.1 + row as f32 * 0.32, 0.1, Vec3::new(lw, 0.3, 0.2), mul(steel, 0.8 + 0.05 * ((k + row) % 2) as f32));
                face.decal(g, f, Matte, x, y0 + 1.16 + row as f32 * 0.32, 0.2011, lw * 0.6, 0.03, DARK);
            }
        }
    });
    // The bin store: on the side of the door away from the letter boxes,
    // clear of the door's canopy and steps.
    let tb = t + w * 0.5 + 2.6;
    if bins && tb + 1.4 < face.len * 0.5 && [0.3f32, 1.3].iter().all(|d| c.inside_local(face.at(tb - 1.3, *d)) && c.inside_local(face.at(tb + 1.3, *d))) {
        let wood = mix([0.36, 0.27, 0.18], [0.3, 0.3, 0.28], c.wear);
        g.lod(Lod::Mid, |g| {
            face.bx(g, f, Wood, tb, 0.6, 1.48, Vec3::new(2.6, 1.2, 0.06), wood);
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Wood, tb + s * 1.27, 0.6, 0.8, Vec3::new(0.06, 1.2, 1.3), wood);
            }
        });
        let cols = [[0.08, 0.2, 0.1], [0.12, 0.12, 0.13], [0.1, 0.16, 0.35], [0.12, 0.12, 0.13]];
        for k in 0..3 {
            let q = face.at(tb - 0.8 + 0.8 * k as f32, 0.8);
            let p = f.to_world(q.x, q.y);
            crate::props::wheelie_bin(g, p, f.yaw() + face.yaw(), cols[(k + (spot01(c, 0xB175, face.mid(), 0) * 4.0) as usize) % 4], c.wear);
        }
    }
}

/// A soil vent pipe through a pitched roof at lot-local `p`, where the
/// roof's covering is at `cover` (`Lod::Near`).
pub(crate) fn soil_vent(g: &mut Geometry, c: &Ctx, p: Vec2, cover: f32) {
    let w = c.frame.to_world(p.x, p.y);
    g.lod(Lod::Near, |g| {
        g.part(Matte).cylinder_capped(w, 0.055, 0.055, cover - 0.2, cover + 0.55, 8, false, true, rgba([0.16, 0.16, 0.17]));
        g.part(Matte).cylinder_capped(w, 0.12, 0.09, cover - 0.05, cover + 0.06, 8, false, true, rgba([0.3, 0.31, 0.33]));
    });
}

/// Solar panels on a pitched roof's slope: an `nu` by `nv` grid of 1.0 by
/// 1.7 m modules centred on lot-local `p`, the rows along `ax` (the ridge),
/// laid on the covering as `cover_at` gives it (`Lod::Mid`: they read from a
/// few blocks; the cell lines `Lod::Near`). Left out unless the whole
/// array sits on one plane of the roof.
pub(crate) fn roof_solar(g: &mut Geometry, c: &Ctx, cover_at: &dyn Fn(Vec2) -> Option<f32>, p: Vec2, ax: Vec2, nu: i32, nv: i32) {
    let across = ax.perp();
    let (hu, hv) = (nu as f32 * 0.52, nv as f32 * 0.86);
    let pt = |a: f32, b: f32| p + ax * a + across * b;
    let corners = [pt(-hu, -hv), pt(hu, -hv), pt(hu, hv), pt(-hu, hv)];
    let Some(ys) = corners.iter().map(|q| cover_at(*q)).collect::<Option<Vec<f32>>>() else { return };
    // One plane: the middle and each edge's middle as the corners'.
    let mid = cover_at(p);
    if mid.is_none_or(|m| (m - ys.iter().sum::<f32>() * 0.25).abs() > 0.02) {
        return;
    }
    for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
        if cover_at((corners[i] + corners[j]) * 0.5).is_none_or(|m| (m - (ys[i] + ys[j]) * 0.5).abs() > 0.02) {
            return;
        }
    }
    let f = &c.frame;
    let lift = 0.11;
    let w = |q: Vec2, y: f32| f.at2(q, y);
    let a = w(corners[0], ys[0]);
    let n = (w(corners[1], ys[1]) - a).cross(w(corners[3], ys[3]) - a).normalize_or_zero();
    let n = if n.y < 0.0 { -n } else { n };
    let cell = [0.04, 0.06, 0.12];
    g.lod(Lod::Mid, |g| {
        let top: Vec<Vec3> = corners.iter().zip(&ys).map(|(q, y)| w(*q, *y) + n * lift).collect();
        g.part(Glass).quad_facing([top[0], top[1], top[2], top[3]], n, rgba(cell));
        // The frame's skirt down to the tiles.
        let m = g.part(Metal);
        for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            let (bi, bj) = (w(corners[i], ys[i]) + n * 0.03, w(corners[j], ys[j]) + n * 0.03);
            let out = ((top[i] + top[j]) * 0.5 - (top[0] + top[2]) * 0.5).normalize_or_zero();
            m.quad_facing([bi, bj, top[j], top[i]], out, rgba([0.6, 0.61, 0.63]));
        }
    });
    g.lod(Lod::Near, |g| {
        // The modules' joints.
        let m = g.part(Metal);
        let lw = 0.025;
        for k in 1..nu {
            let a0 = -hu + k as f32 * 2.0 * hu / nu as f32;
            let (q0, q1) = (pt(a0, -hv), pt(a0, hv));
            let (y0, y1) = (cover_at(q0).unwrap_or(ys[0]), cover_at(q1).unwrap_or(ys[3]));
            let s = f.dir3(ax) * lw;
            let (b0, b1) = (w(q0, y0) + n * (lift + 0.004), w(q1, y1) + n * (lift + 0.004));
            m.quad_facing([b0 - s, b0 + s, b1 + s, b1 - s], n, rgba([0.55, 0.56, 0.58]));
        }
        for k in 1..nv {
            let b0v = -hv + k as f32 * 2.0 * hv / nv as f32;
            let (q0, q1) = (pt(-hu, b0v), pt(hu, b0v));
            let (y0, y1) = (cover_at(q0).unwrap_or(ys[0]), cover_at(q1).unwrap_or(ys[1]));
            let s = f.dir3(across) * lw;
            let (b0, b1) = (w(q0, y0) + n * (lift + 0.005), w(q1, y1) + n * (lift + 0.005));
            m.quad_facing([b0 - s, b1 - s, b1 + s, b0 + s], n, rgba([0.55, 0.56, 0.58]));
        }
    });
}

/// The openings [`windows`] lays out on `face` for `spec` (the one layout:
/// a mirror of it): each window's place along the face and its width.
fn window_slots(face: &Face, spec: &WindowSpec) -> Vec<(f32, f32)> {
    let usable = face.len - 1.4;
    let count = (usable / spec.spacing).floor() as i32;
    if count < 1 {
        return Vec::new();
    }
    let step = usable / count as f32;
    let w = spec.w.min(step * 0.8);
    (0..count).map(|i| (-usable * 0.5 + (i as f32 + 0.5) * step, w)).collect()
}

/// How far a wall dish reaches along the wall from its post.
const DISH_R: f32 = 0.33;

/// The weather on a block of flats' face (walls `s` in `wall`, from the
/// ground to `top`): dirt up its foot, streaks down from its coping, and,
/// where its windows are [`windows`]' (`spec`, `floors` from `y0` every
/// `fh`), a streak under some sills and a satellite dish on a bracket by a
/// few windows (more on a worn block).
#[allow(clippy::too_many_arguments)]
pub(crate) fn block_weather(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, wall: [f32; 3], top: f32, windows: Option<(&WindowSpec, f32, i32, f32)>) {
    if face.len < 2.0 {
        return;
    }
    dirt_band(g, c, face, s, wall, 0.0, 0.0, 1.0);
    coping_streaks(g, c, face, s, wall, top, top * 0.45);
    let Some((spec, y0, floors, fh)) = windows else { return };
    let slots = window_slots(face, spec);
    let f = &c.frame;
    for k in 0..floors {
        let y = y0 + k as f32 * fh + spec.sill + spec.h * 0.5;
        for &(t, w) in &slots {
            sill_streak(g, c, face, s, wall, t, y - spec.h * 0.5 - 0.15, w);
            // A dish on a bracket beside the window, its face turned a
            // little up and toward the sky.
            if k > 0 && spot01(c, 0xD15A, face.at(t, 0.0), k as u64) < 0.04 + 0.08 * c.wear && c.reach_out(face) > 0.6 {
                // On the side the hash picks, else the other: the dish (0.32
                // m round its post) clear of every window's span and of the
                // face's ends, so it never covers a lit pane.
                let first = if spot01(c, 0xD15B, face.at(t, 0.0), k as u64) < 0.5 { -1.0 } else { 1.0 };
                let clear = |td: f32| td.abs() + DISH_R < face.len * 0.5 - 0.1 && slots.iter().all(|&(ts, ws)| (td - ts).abs() > ws * 0.5 + DISH_R + 0.08);
                let Some(td) = [first, -first].into_iter().map(|side| t + side * (w * 0.5 + 0.45)).find(|td| clear(*td)) else { continue };
                let yd = y + spec.h * 0.2;
                g.lod(Lod::Near, |g| {
                    face.bx(g, f, Metal, td, yd, 0.2, Vec3::new(0.05, 0.05, 0.4), [0.4, 0.4, 0.4]);
                    let col = [0.74, 0.74, 0.72];
                    // The dish: a square and a diamond make its octagon.
                    let centre = f.at2(face.at(td, 0.46), yd + 0.05);
                    let out = (f.dir3(face.out) + Vec3::Y * 0.35).normalize();
                    let along = f.dir3(face.tangent);
                    let up = out.cross(along).normalize() * -1.0;
                    let m = g.part(Metal);
                    let r = 0.3;
                    m.decal(centre, along, up, r * 1.5, r * 1.5, out, rgba(col));
                    let (a2, u2) = ((along + up).normalize(), (up - along).normalize());
                    m.decal(centre + out * 0.004, a2, u2, r * 1.5, r * 1.5, out, rgba(col));
                    m.beam(centre, centre + out * 0.35 - up * 0.1, 0.03, rgba([0.3, 0.3, 0.3]));
                });
            }
        }
    }
}
