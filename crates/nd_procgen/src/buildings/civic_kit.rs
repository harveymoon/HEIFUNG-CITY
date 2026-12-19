//! [r41-civic] The civic family's street grain, shared by the civic and
//! service buildings, transit buildings and car parks: lettered names,
//! window mullions and the streaks under sills, rainwater pipes, meter
//! cabinets and patched render on the plain walls, dirt where walls meet
//! the ground, roof plant (an air handler, a hatch, drains), entrance
//! fittings and flagpoles. Everything new here is drawn from hashes of the
//! building seed (not the style's random stream), so a style's own layout
//! is what it was and the same seed draws the same building; all of it
//! sits in the shared bands (`docs/rendering_detail.md`): what reads from a
//! few blocks in `Lod::Mid`, the street grain in `Lod::Near`.

use super::parts::*;
use super::{Ctx, Face};
use crate::logo::{sign_line, Ink, Paint};
use crate::depth::PANE;
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::hash::mix01;
use nd_sim::zoning::point_in_polygon;
use rand::Rng;

/// How far the kit's stains stand off their wall: two of the coplanar
/// check's 2 cm steps clear of the wall, a step clear of `grime` (2 cm) and
/// the graffiti layers (2.4-2.8 cm), so none of them shares a plane.
const STAIN: f32 = 0.048;

/// A hashed 0..1 for this building and `salt`.
pub fn h01(c: &Ctx, salt: u64) -> f32 {
    mix01(c.seed, salt)
}

/// How dirty a civic building is: its wear, less for the top tier (kept
/// up), more for the bottom.
pub fn dirt(c: &Ctx) -> f32 {
    let k = match c.tier {
        nd_sim::Tier::Low => 1.25,
        nd_sim::Tier::Mid => 0.9,
        nd_sim::Tier::High => 0.55,
    };
    (0.2 + c.wear * k).clamp(0.0, 1.0)
}

/// A name in letters on a face, `t` along it, its middle at `y`, in a box
/// `w` x `h`, `d` proud. `lit`: lit letters (base mesh, glow, read at
/// night from across town); else raised metal letters (mid detail).
#[allow(clippy::too_many_arguments)]
pub fn lettering(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, d: f32, w: f32, h: f32, text: &str, color: [f32; 3], lit: bool) {
    let f = &c.frame;
    let out = f.dir3(face.out).normalize_or_zero();
    let read = (-out).cross(Vec3::Y).normalize_or_zero();
    let center = f.at2(face.at(t, d), y);
    let paint = Paint { brand: color, deep: mul(color, 0.5), accent: color, light: color, dark: DARK };
    if lit {
        sign_line(g.part(Glow), center, read, out, w, h, None, text, &paint, Ink::Brand);
    } else {
        g.lod(Lod::Mid, |g| sign_line(g.part(Metal), center, read, out, w, h, None, text, &paint, Ink::Brand));
    }
}

/// The window grid [`windows`] lays on a face (same arithmetic): the
/// centers `(t, y)` and the pane size.
pub fn window_grid(face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec) -> (Vec<(f32, f32)>, f32) {
    let usable = face.len - 1.4;
    let count = (usable / spec.spacing).floor() as i32;
    if count < 1 || floors < 1 {
        return (Vec::new(), 0.0);
    }
    let step = usable / count as f32;
    let w = spec.w.min(step * 0.8);
    let mut out = Vec::new();
    for k in 0..floors {
        let y = y0 + k as f32 * fh + spec.sill + spec.h * 0.5;
        for i in 0..count {
            out.push((-usable * 0.5 + (i as f32 + 0.5) * step, y));
        }
    }
    (out, w)
}

/// The grain of punched windows laid by [`windows`] or [`deep_windows`]:
/// a mullion and a transom in front of each pane (near; a replaced
/// window's in white uPVC, the rest in the frame color), and a soft dirty
/// streak running down the wall from under some sills (near; more on a
/// dirtier building), on the wall's own material and fading into it,
/// stopped above the head of the window below.
#[allow(clippy::too_many_arguments)]
pub fn window_grain(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec, wall: Wall, salt: u64) {
    if c.reach_out(face) < -0.25 {
        return;
    }
    let (grid, w) = window_grid(face, y0, floors, fh, spec);
    let f = &c.frame;
    let streaks = 0.15 + 0.6 * dirt(c);
    let border = 0.12f32.min(w * 0.1).max(0.04);
    g.lod(Lod::Near, |g| {
        for (i, &(t, y)) in grid.iter().enumerate() {
            let k = salt ^ (i as u64).wrapping_mul(0x9E37);
            let upvc = h01(c, k ^ 0x51) < 0.08 + 0.12 * c.wear;
            let col = if upvc { [0.78, 0.78, 0.76] } else { mul(spec.frame, 0.85) };
            // 2.1 cm in front of the glass: clear of the pane and the
            // light's dark copy behind it.
            if w > 0.85 {
                face.decal(g, f, Matte, t, y, 0.071, 0.05, spec.h * 0.97, col);
            }
            face.decal(g, f, Matte, t, y + spec.h * 0.22, 0.072, w * 0.98, 0.05, col);
            if h01(c, k ^ 0x52) < streaks {
                // From under the sill, never onto the head of the window
                // below (its lintel or hood) nor into the dirt splashed up
                // the wall's foot (`wall_services`).
                let top = y - spec.h * 0.5 - border - 0.12;
                let below = if y - fh > y0 { y - fh + spec.h * 0.5 + border + 0.45 } else { 1.05 };
                let len = (0.6 + 1.2 * h01(c, k ^ 0x53)).min(top - below);
                if len > 0.4 {
                    let head = mix(wall.color, [0.1, 0.095, 0.085], 0.3 + 0.25 * dirt(c));
                    soft_streak(g, f, face, wall.s, t + (h01(c, k ^ 0x54) - 0.5) * w * 0.3, top, len, w * (0.3 + 0.25 * h01(c, k ^ 0x55)), STAIN, head, wall.color);
                }
            }
        }
    });
}

/// A plain wall's services and wear: a rainwater pipe down one end from a
/// hopper head under the parapet (mid; its brackets and shoe near), an
/// electric meter cabinet with its conduit at the other end (near), dirt
/// splashed up from the ground (near) and a patch or two of newer render
/// (near), up to `clear_below` (the bottom of the lowest window frame).
/// `wall` is the wall's color; the pipe and cabinet stand in the 0.7 m at
/// each end that [`windows`] leaves bare.
pub fn wall_services(g: &mut Geometry, c: &Ctx, face: &Face, y_top: f32, clear_below: f32, wall: Wall, salt: u64) {
    if face.len < 3.0 || c.reach_out(face) < 0.3 {
        return;
    }
    let f = &c.frame;
    let pipe = mix(mul(c.style.trim_color, 0.55), [0.18, 0.18, 0.19], 0.5);
    let tp = face.len * 0.5 - 0.32;
    g.lod(Lod::Mid, |g| {
        face.bx(g, f, Matte, tp, (y_top - 0.35) * 0.5 + 0.1, 0.088, Vec3::new(0.09, y_top - 0.55, 0.09), pipe);
    });
    let y_pipe = y_top - 0.45;
    g.lod(Lod::Near, |g| {
        // Hopper head, shoe, brackets every two meters.
        face.bx(g, f, Matte, tp, y_pipe, 0.11, Vec3::new(0.26, 0.24, 0.2), pipe);
        face.bx(g, f, Matte, tp, 0.2, 0.15, Vec3::new(0.12, 0.12, 0.2), pipe);
        let mut y = 1.6;
        while y < y_pipe - 0.5 {
            face.bx(g, f, Matte, tp, y, 0.06, Vec3::new(0.16, 0.04, 0.05), mul(pipe, 0.8));
            y += 2.0;
        }
        if h01(c, salt ^ 0x11) < 0.3 + 0.6 * dirt(c) {
            let lo = 1.05f32;
            if y_pipe - lo > 1.0 {
                // A leak's stain down from the hopper, fading out.
                let head = mix(wall.color, mul(c.palette.rust_stain, 0.6), 0.45);
                soft_streak(g, f, face, wall.s, tp, y_pipe - 0.1, (y_pipe - lo).min(4.0), 0.5, STAIN, head, wall.color);
            }
        }
        // Meter cabinet and conduit at the other end.
        if face.len > 6.0 && h01(c, salt ^ 0x12) < 0.8 {
            let tm = -face.len * 0.5 + 0.42;
            let cab = mul([0.55, 0.56, 0.54], 1.0 - 0.3 * c.wear);
            face.bx(g, f, Metal, tm, 1.25, 0.1, Vec3::new(0.42, 0.62, 0.2), cab);
            face.decal(g, f, Matte, tm, 1.32, 0.201, 0.1, 0.08, [0.85, 0.7, 0.1]);
            face.bx(g, f, Matte, tm + 0.12, (1.56 + 3.2) * 0.5, 0.04, Vec3::new(0.04, 3.2 - 1.56, 0.04), mul(pipe, 0.9));
        }
        // Dirt splashed up the foot of the wall: a few overlapping smears,
        // darkest at the ground and fading up into the wall.
        let n = (face.len / 3.5).ceil() as i32;
        let dirty = dirt(c);
        for i in 0..n {
            let k = salt ^ 0x200 ^ i as u64;
            if h01(c, k) > 0.35 + 0.6 * dirty {
                continue;
            }
            let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32 + (h01(c, k ^ 1) - 0.5) * 1.2;
            let hgt = (0.35 + 0.55 * h01(c, k ^ 2) * (0.5 + dirty)).min(clear_below).min(1.0);
            if hgt < 0.2 {
                continue;
            }
            let wd = (1.6 + 1.8 * h01(c, k ^ 3)).min(face.len * 0.9);
            let t = t.clamp(-face.len * 0.5 + wd * 0.5, face.len * 0.5 - wd * 0.5);
            // Smears side by side at one depth; where two overlap the
            // later one is lifted a stain's step clear.
            let d = if i % 2 == 0 { STAIN } else { STAIN + 0.021 };
            let foot = mix(mul(wall.color, 0.55), [0.12, 0.1, 0.08], 0.4);
            soft_rise(g, f, face, wall.s, t, 0.0, hgt, wd, d, foot, wall.color);
        }
    });
}

/// Roof plant for a flat civic roof inside `poly` at height `y`: an air
/// handler (mid: a long cabinet with its louvered intake, the fan housing
/// and a duct down into the roof), a roof hatch and drains (near). Left
/// out where the roof is too small. Placed at a hashed end of the roof,
/// clear of the middle (where a style puts its mast or helipad).
pub fn roof_plant(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, salt: u64) {
    roof_plant_around(g, c, poly, y, None, salt);
}

/// [`roof_plant`] on a roof with a stair core on it: the air handler at
/// whichever end of the roof leaves the core and the way to its door clear
/// (left out if neither does), the hatch likewise.
pub fn roof_plant_around(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, keep: Option<RoofKeep>, salt: u64) {
    let inner = offset_poly(poly, 1.6);
    if inner.len() < 3 || inradius(&inner) < 2.2 {
        return;
    }
    let f = &c.frame;
    let (lo, hi) = bounds(&inner);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    let steel = mul(c.palette.steel, 0.8);
    let along_u = w >= d;
    let len = (if along_u { w } else { d } * 0.3).clamp(2.6, 6.0);
    let wid = 1.5;
    let size = if along_u { Vec3::new(len, 1.6, wid) } else { Vec3::new(wid, 1.6, len) };
    let at = |end: f32| if along_u { Vec2::new(lo.x + w * end, lo.y + d * 0.25) } else { Vec2::new(lo.x + w * 0.25, lo.y + d * end) };
    let first = if h01(c, salt) < 0.5 { 0.27f32 } else { 0.73 };
    // The other end where the first would stand in the core's way.
    let clear_of_core = |e: f32| keep.is_none_or(|k| !k.overlaps(at(e), Vec2::new(size.x, size.z) * 0.5 + 0.3));
    let end = if clear_of_core(first) { Some(first) } else if clear_of_core(1.0 - first) { Some(1.0 - first) } else { None };
    let p = at(end.unwrap_or(first));
    let end = end.unwrap_or(first);
    let corners = [Vec2::new(-0.5, -0.5), Vec2::new(0.5, -0.5), Vec2::new(0.5, 0.5), Vec2::new(-0.5, 0.5)];
    if clear_of_core(end) && corners.iter().all(|k| point_in_polygon(p + Vec2::new(k.x * size.x, k.y * size.z), &inner)) {
        g.lod(Lod::Mid, |g| {
            // On two steel bearers, a centimeter off the roof.
            f.bx(g, Metal, p.x, y + 0.25 + 0.8, p.y, size, steel);
            f.bx(g, Matte, p.x, y + 0.13, p.y, Vec3::new(size.x * 0.9, 0.24, size.z * 0.9), CHARCOAL);
            // The fan housing at one end, the duct down at the other.
            let (fe, de) = if along_u { (Vec2::new(size.x * 0.32, 0.0), Vec2::new(-size.x * 0.38, 0.0)) } else { (Vec2::new(0.0, size.z * 0.32), Vec2::new(0.0, -size.z * 0.38)) };
            f.bx(g, Metal, p.x + fe.x, y + 1.85 + 0.35, p.y + fe.y, Vec3::new(1.1, 0.7, 1.1), mul(steel, 0.9));
            f.bx(g, Metal, p.x + de.x, y + 0.6, p.y + de.y, Vec3::new(0.7, 1.2, 0.7), mul(steel, 0.75));
        });
        g.lod(Lod::Near, |g| {
            // Louvers down the long sides.
            let n = (len / 0.5) as i32;
            for side in [-1.0f32, 1.0] {
                for k in 0..n {
                    let s = -len * 0.5 + (k as f32 + 0.5) * len / n as f32;
                    let (u, v) = if along_u { (p.x + s, p.y + side * (wid * 0.5 + 0.012)) } else { (p.x + side * (wid * 0.5 + 0.012), p.y + s) };
                    let sz = if along_u { Vec3::new(len / n as f32 * 0.7, 0.9, 0.02) } else { Vec3::new(0.02, 0.9, len / n as f32 * 0.7) };
                    f.bx(g, Matte, u, y + 1.05, v, sz, mul(steel, 0.45));
                }
            }
        });
    }
    g.lod(Lod::Near, |g| {
        // A roof hatch with its curb, and the drains in the corners.
        let q = Vec2::new(lo.x + w * (1.0 - end * 0.9), hi.y - d * 0.2);
        if point_in_polygon(q, &inner) && keep.is_none_or(|k| !k.overlaps(q, Vec2::splat(0.8))) {
            f.bx(g, Concrete, q.x, y + 0.2, q.y, Vec3::new(1.0, 0.4, 1.0), mul(c.palette.concrete(0), 0.9));
            f.bx(g, Metal, q.x, y + 0.43, q.y, Vec3::new(0.9, 0.06, 0.9), mul(steel, 0.85));
        }
        for k in poly.iter() {
            let dp = toward(*k, poly_center(poly), 0.9);
            if point_in_polygon(dp, poly) {
                f.flat(g, Matte, dp.x, y + 0.03, dp.y, 0.35, 0.35, 0.0, DARK);
            }
        }
    });
    roof_finish(g, c, poly, y, &[], salt ^ 0x7F);
}

/// [r41-civic] A flat roof's membrane as laid (mid): bays about 5 m square,
/// each sheet its own tone (sun-faded, fresher, dirtier), a few patched
/// repairs in a darker bitumen and the dark ponding round the drains.
/// From a few blocks up a civic roof was one flat gray. `keep` holds
/// circles (center, radius) where something of the style's own lies on
/// the roof (a dome's foot, a helipad): no sheet is drawn there.
pub fn roof_finish(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, keep: &[(Vec2, f32)], salt: u64) {
    let inner = offset_poly(poly, 0.45);
    if inner.len() < 3 || inradius(&inner) < 2.0 {
        return;
    }
    let f = &c.frame;
    let (lo, hi) = bounds(&inner);
    let base = mul(c.palette.concrete(0), 0.78);
    let nu = (((hi.x - lo.x) / 5.0).round() as i32).clamp(1, 24);
    let nv = (((hi.y - lo.y) / 5.0).round() as i32).clamp(1, 24);
    let (bu, bv) = ((hi.x - lo.x) / nu as f32, (hi.y - lo.y) / nv as f32);
    let free = |p: Vec2, r: f32| keep.iter().all(|(q, kr)| q.distance(p) > kr + r);
    g.lod(Lod::Mid, |g| {
        for i in 0..nu {
            for j in 0..nv {
                let p = Vec2::new(lo.x + (i as f32 + 0.5) * bu, lo.y + (j as f32 + 0.5) * bv);
                let half = Vec2::new(bu, bv) * 0.5 - 0.06;
                let corners = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0)];
                if !corners.iter().all(|k| point_in_polygon(p + *k * half, &inner)) || !free(p, half.length()) {
                    continue;
                }
                let k = salt ^ 0x900 ^ (i as u64) << 8 ^ j as u64;
                // Wide enough a spread to read in full sun from a few blocks
                // (0.92-1.08 washed out on a white roof).
                let tone = mul(base, 0.84 + 0.3 * h01(c, k));
                f.flat(g, Matte, p.x, y + 0.015, p.y, bu - 0.12, bv - 0.12, 0.0, tone);
            }
        }
        // Repairs: a few patches of darker bitumen, larger on worn roofs.
        let n = 2 + (3.0 * dirt(c)) as u64;
        for k in 0..n {
            let kk = salt ^ 0x940 ^ k;
            let p = Vec2::new(lo.x + (hi.x - lo.x) * (0.1 + 0.8 * h01(c, kk)), lo.y + (hi.y - lo.y) * (0.1 + 0.8 * h01(c, kk ^ 1)));
            let (pw, pd) = (1.2 + 2.6 * h01(c, kk ^ 2), 0.8 + 1.8 * h01(c, kk ^ 3));
            if point_in_polygon(p, &inner) && distance_to_boundary(p, &inner) > pw.max(pd) * 0.6 && free(p, pw.max(pd)) {
                f.flat(g, Matte, p.x, y + 0.022 + 0.0007 * k as f32, p.y, pw, pd, 0.0, mul(base, 0.55));
            }
        }
        // The ponding stains round the drains at the corners.
        for q in poly.iter() {
            let dp = toward(*q, poly_center(poly), 1.3);
            if point_in_polygon(dp, &inner) && free(dp, 1.2) {
                f.flat(g, Matte, dp.x, y + 0.024, dp.y, 1.6, 1.6, 0.7, mul(base, 0.68));
            }
        }
    });
}

/// A doorway's fittings: wall lamps either side (their glow in the base
/// mesh, the brackets near), a bronze plaque and the street number.
#[allow(clippy::too_many_arguments)]
pub fn door_fittings(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32, salt: u64) {
    let f = &c.frame;
    for s in [-1.0f32, 1.0] {
        let tt = t + s * (w * 0.5 + 0.75);
        if tt.abs() > face.len * 0.5 - 0.3 {
            continue;
        }
        face.bx(g, f, Glow, tt, h * 0.8, 0.2, Vec3::new(0.18, 0.28, 0.14), mul(c.palette.lamp, 0.9));
        g.lod(Lod::Near, |g| face.bx(g, f, Metal, tt, h * 0.8 - 0.22, 0.12, Vec3::new(0.1, 0.16, 0.18), CHARCOAL));
    }
    let tp = t - w * 0.5 - 0.75;
    if tp.abs() < face.len * 0.5 - 0.4 {
        g.lod(Lod::Near, |g| face.bx(g, f, Metal, tp, 1.55, 0.02, Vec3::new(0.36, 0.26, 0.04), c.palette.bronze));
    }
    let num = format!("{}", 2 + (h01(c, salt ^ 0x31) * 240.0) as u32);
    lettering(g, c, face, t, h + 0.65, 0.06, 1.2, 0.3, &num, mul(c.palette.chalk, 0.9), false);
}

/// Flagpoles in a row of `n` at `p` (lot-local) along the face, `gap`
/// apart: the city's, the state's and the service's flags.
pub fn flags(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, d: f32, n: i32, gap: f32, h: f32) {
    let f = &c.frame;
    const BANDS: [[[f32; 3]; 3]; 4] = [
        [[0.5, 0.05, 0.06], [0.75, 0.74, 0.72], [0.05, 0.1, 0.4]],
        [[0.05, 0.2, 0.45], [0.05, 0.2, 0.45], [0.62, 0.5, 0.1]],
        [[0.08, 0.3, 0.12], [0.75, 0.74, 0.72], [0.08, 0.3, 0.12]],
        [[0.7, 0.7, 0.68], [0.5, 0.05, 0.06], [0.7, 0.7, 0.68]],
    ];
    let first = (h01(c, 0xF1A6) * 4.0) as usize;
    for k in 0..n {
        let tt = t + (k as f32 - (n - 1) as f32 * 0.5) * gap;
        let p = face.at(tt, d);
        // [r41-civic] The flag's tip too: it flies h * 0.16 along the face.
        let tip = face.at(tt + h * 0.16 + 0.2, d);
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 0.5 || !c.inside_local(tip) {
            continue;
        }
        // The flags fly along the face, downwind the same way.
        let yaw = (f.dir3(face.tangent).z).atan2(f.dir3(face.tangent).x);
        crate::props::flagpole(g, f.to_world(p.x, p.y), h, yaw, BANDS[(first + k as usize) % 4], c.palette.steel);
    }
}

/// Oil stains and tire-dark patches on a yard or deck at `y` (near):
/// `n` of them at hashed spots inside `poly`.
pub fn oil_stains(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, n: usize, salt: u64) {
    let (lo, hi) = bounds(poly);
    let f = &c.frame;
    g.lod(Lod::Near, |g| {
        for i in 0..n {
            let k = salt ^ 0x700 ^ (i as u64) << 8;
            let p = Vec2::new(lo.x + (hi.x - lo.x) * h01(c, k), lo.y + (hi.y - lo.y) * h01(c, k ^ 1));
            if !point_in_polygon(p, poly) || distance_to_boundary(p, poly) < 0.8 || !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 1.0 {
                continue;
            }
            let s = 0.6 + 1.2 * h01(c, k ^ 2);
            f.flat(g, Matte, p.x, y + 0.006 + 0.0007 * (i % 5) as f32, p.y, s, s * (0.5 + 0.5 * h01(c, k ^ 3)), h01(c, k ^ 4) * 3.0, [0.03, 0.03, 0.035]);
        }
    });
}

// ── [r41-civic] second pass: forecourts, grounds and walls of the public
// buildings (attractions, landmarks, stations, monuments) ────────────────────

/// What already stands on the ground of a building as drawn so far: the
/// map boxes of every triangle that rises over 0.18 m and starts under
/// 2.6 m (walls, posts, trunks, plinths, benches; not paving, painted lines
/// or canopies overhead), so street furniture added afterwards is put down
/// only where nothing stands.
pub struct Clearance {
    boxes: Vec<[f32; 4]>,
}

impl Clearance {
    pub fn of(g: &Geometry) -> Self {
        let mut boxes = Vec::new();
        let layers = g.iter().map(|(_, m)| m).chain(Lod::DETAIL.iter().flat_map(|l| g.detail_iter(*l).map(|(_, m)| m)));
        for m in layers {
            for t in m.indices.chunks_exact(3) {
                let p = [m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize]];
                let (y0, y1) = (p[0][1].min(p[1][1]).min(p[2][1]), p[0][1].max(p[1][1]).max(p[2][1]));
                if y1 < 0.18 || y0 > 2.6 {
                    continue;
                }
                let (x0, x1) = (p[0][0].min(p[1][0]).min(p[2][0]), p[0][0].max(p[1][0]).max(p[2][0]));
                let (z0, z1) = (p[0][2].min(p[1][2]).min(p[2][2]), p[0][2].max(p[1][2]).max(p[2][2]));
                boxes.push([x0, z0, x1, z1]);
            }
        }
        Clearance { boxes }
    }

    /// Nothing stands within `r` of the world point `w`.
    pub fn free(&self, w: Vec2, r: f32) -> bool {
        self.boxes.iter().all(|b| w.x + r < b[0] || w.x - r > b[2] || w.y + r < b[1] || w.y - r > b[3])
    }

    /// Count `w` (radius `r`) as taken.
    pub fn take(&mut self, w: Vec2, r: f32) {
        self.boxes.push([w.x - r, w.y - r, w.x + r, w.y + r]);
    }
}

/// The street furniture along a public building's front: benches facing
/// the street, bins beside them, a stand of bike hoops with bikes locked
/// to it, a map board, and litter by the bins on cheap land (all near),
/// put down `inset` in from the lot's front where nothing stands
/// ([`Clearance`]) and clear of the way in (`door`, a lot-local point).
pub fn forecourt_furniture(g: &mut Geometry, c: &Ctx, inset: f32, door: Option<Vec2>, salt: u64) {
    let f = &c.frame;
    let pal = c.palette;
    let front = c.front_face(&c.lot_poly);
    if front.len < 10.0 {
        return;
    }
    let mut clear = Clearance::of(g);
    let wood = mul(pal.wood, 0.9 - 0.2 * c.wear);
    let steel = mul(pal.steel, 0.6);
    let litter = dirt(c);
    // Every 3.2 m along the front; what stands there by a hashed turn.
    let n = ((front.len - 4.0) / 3.2) as i32;
    let mut placed = 0;
    for i in 0..n.max(0) {
        let t = -front.len * 0.5 + 2.0 + (i as f32 + 0.5) * (front.len - 4.0) / n as f32;
        let p = front.at(t, -inset);
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 0.8 || door.is_some_and(|d| d.distance(p) < 3.5) {
            continue;
        }
        let w = f.to_world(p.x, p.y);
        let kind = (h01(c, salt ^ (i as u64) << 3) * 6.0) as u32 + placed;
        let yaw_in = f.dir3(-front.out);
        let face_yaw = yaw_in.z.atan2(yaw_in.x);
        match kind % 6 {
            0 | 3 if clear.free(w, 1.1) => {
                // A bench looking out at the street, a bin at its end.
                crate::props::bench(g, w, face_yaw - std::f32::consts::FRAC_PI_2, wood, CHARCOAL, false);
                clear.take(w, 1.1);
                let b = f.to_world(front.at(t + 1.4, -inset).x, front.at(t + 1.4, -inset).y);
                if clear.free(b, 0.35) {
                    crate::props::bin(g, b, steel);
                    clear.take(b, 0.35);
                    if litter > 0.5 {
                        crate::props::litter(g, b, 1.2, (litter * 6.0) as usize, salt ^ i as u64);
                    }
                }
                placed += 1;
            }
            1 if clear.free(w, 1.6) && front.len > 20.0 => {
                let along = f.dir3(front.tangent);
                crate::props::bike_hoops(g, w, Vec2::new(along.x, along.z), 4, 0.35 + 0.4 * h01(c, salt ^ 0x77 ^ i as u64), steel, c.seed ^ salt ^ i as u64);
                clear.take(w, 1.8);
                placed += 1;
            }
            2 if clear.free(w, 0.9) => {
                let along = f.dir3(front.tangent);
                crate::props::info_board(g, w, along.z.atan2(along.x), [0.12, 0.14, 0.13], true, c.seed ^ salt);
                clear.take(w, 0.9);
                placed += 1;
            }
            4 if clear.free(w, 0.4) => {
                crate::props::bin(g, w, steel);
                clear.take(w, 0.4);
            }
            _ => {}
        }
    }
}

/// Vertical banners hung off a facade on brackets (an exhibition's, the
/// season's): `n` of them across the face, 1.1 m wide and `h` long, their
/// tops at `y_top` (mid: they read from a few blocks), in `colors`.
#[allow(clippy::too_many_arguments)]
pub fn banners(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y_top: f32, h: f32, n: i32, gap: f32, colors: &[[f32; 3]], salt: u64) {
    if colors.is_empty() || face.len < 4.0 {
        return;
    }
    let f = &c.frame;
    let first = (h01(c, salt) * colors.len() as f32) as usize;
    g.lod(Lod::Mid, |g| {
        for k in 0..n {
            let tt = t + (k as f32 - (n - 1) as f32 * 0.5) * gap;
            if tt.abs() > face.len * 0.5 - 0.8 {
                continue;
            }
            let col = colors[(first + k as usize) % colors.len()];
            face.bx(g, f, Metal, tt, y_top + 0.05, 0.45, Vec3::new(0.05, 0.05, 0.9), mul(c.palette.steel, 0.7));
            face.bx(g, f, Matte, tt, y_top - h * 0.5, 0.82, Vec3::new(1.1, h, 0.02), col);
            face.bx(g, f, Matte, tt, y_top - h * 0.82, 0.8, Vec3::new(0.7, h * 0.12, 0.03), mul(col, 0.45));
        }
    });
}

/// Weathering streaks run down a plain stretch of wall from its coping:
/// darker, longer and more of them on a dirtier building (near), within
/// `len_max` of `y_top` (callers stop them above the next ledge, cornice or
/// window head), on the wall's own material, fading into it (a solid
/// decal read as a tan or brown board on the wall).
pub fn coping_streaks(g: &mut Geometry, c: &Ctx, face: &Face, y_top: f32, len_max: f32, wall: Wall, salt: u64) {
    if face.len < 3.0 || len_max < 0.4 || c.reach_out(face) < -0.25 {
        return;
    }
    let f = &c.frame;
    let n = (face.len / 2.6) as i32;
    let dirty = dirt(c);
    // Gray rain dirt with a little rust in it, wide and uneven.
    let head = mix(wall.color, mix(c.palette.rust_stain, [0.2, 0.2, 0.19], 0.75), 0.35 + 0.25 * dirty);
    g.lod(Lod::Near, |g| {
        for i in 0..n {
            let k = salt ^ 0x5E00 ^ (i as u64) << 6;
            if h01(c, k) > 0.25 + 0.6 * dirty {
                continue;
            }
            let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32 + (h01(c, k ^ 1) - 0.5) * 2.0;
            let len = (0.6 + 2.2 * h01(c, k ^ 2) * (0.4 + dirty)).min(len_max);
            let w = 0.45 + 1.0 * h01(c, k ^ 3);
            if t.abs() > face.len * 0.5 - w {
                continue;
            }
            // 6 mm off the kit's stain plane (a pipe's leak stain lies on
            // it), clear of the coplanar check's 2 cm steps.
            soft_streak(g, f, face, wall.s, t, y_top - 0.05, len, w, STAIN + 0.006 + 0.021 * (i % 2) as f32, head, wall.color);
        }
    });
}

/// A plaque on a plinth or a wall: a bronze plate with raised lines of
/// letters, `w` wide at height `y` (near).
pub fn plaque(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32) {
    let f = &c.frame;
    g.lod(Lod::Near, |g| {
        face.bx(g, f, Metal, t, y, 0.015, Vec3::new(w, w * 0.62, 0.03), c.palette.bronze);
        for k in 0..4 {
            let ly = y + w * 0.2 - k as f32 * w * 0.12;
            let lw = w * if k == 0 { 0.7 } else { 0.82 - 0.1 * (k % 2) as f32 };
            face.decal(g, f, Matte, t, ly, 0.045, lw, w * 0.045, mul(c.palette.bronze, 0.45));
        }
    });
}

/// Patina and bird lime run down from a bronze or stone top at `y_top`
/// over a face (near): the streaks every public statue wears. A few wide
/// runs in a dark, dull green-gray (bright teal slits read as lit slots),
/// fading into the stone below, now and then a paler run of lime.
pub fn patina(g: &mut Geometry, c: &Ctx, face: &Face, y_top: f32, len: f32, wall: Wall, salt: u64) {
    let f = &c.frame;
    g.lod(Lod::Near, |g| {
        let n = ((face.len / 1.6) as i32).clamp(1, 3);
        for i in 0..n {
            let k = salt ^ 0xA7 ^ (i as u64) << 5;
            let t = (h01(c, k) - 0.5) * face.len * 0.6;
            let l = len * (0.5 + 0.5 * h01(c, k ^ 1));
            let tint = if i % 3 == 2 { [0.55, 0.55, 0.52] } else { [0.17, 0.21, 0.19] };
            let head = mix(wall.color, tint, 0.55);
            let w = (0.3 + 0.35 * h01(c, k ^ 2)).min(face.len * 0.45);
            soft_streak(g, f, face, wall.s, t, y_top - 0.03, l, w, STAIN + 0.021 * (i % 2) as f32, head, wall.color);
        }
    });
}

/// The joints of a slab paving laid at `y` over `poly` (lot-local): thin
/// dark lines every `step` meters both ways, clipped to the outline's
/// inside, a few slabs cracked or relaid in a fresher gray (near). Reads as
/// stone flags close up where a flat color read as a painted floor.
pub fn paving_joints(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, step: f32, salt: u64) {
    if poly.len() < 3 {
        return;
    }
    let f = &c.frame;
    let (lo, hi) = bounds(poly);
    // On the paving's own material and dark: a lighter, smoother Matte
    // line read as a bright grid at night under the lamps.
    let joint = mul(c.palette.paving, 0.38);
    let yy = y + 0.006;
    g.lod(Lod::Near, |g| {
        // Lines along the frame's u, then along v, in runs inside the outline.
        for (along_u, a0, a1, b0, b1) in [(true, lo.x, hi.x, lo.y, hi.y), (false, lo.y, hi.y, lo.x, hi.x)] {
            let mut b = b0 + step;
            while b < b1 {
                let mut a = a0;
                let mut run: Option<f32> = None;
                while a <= a1 + 0.5 {
                    let p = if along_u { Vec2::new(a, b) } else { Vec2::new(b, a) };
                    let inside = a <= a1 && point_in_polygon(p, poly) && distance_to_boundary(p, poly) > 0.3;
                    match (inside, run) {
                        (true, None) => run = Some(a),
                        (false, Some(s)) => {
                            let (m, l) = ((s + a - 0.5) * 0.5, a - 0.5 - s);
                            if l > 0.4 {
                                let (u, v, w, d) = if along_u { (m, b, l, 0.025) } else { (b, m, 0.025, l) };
                                f.flat(g, Paving, u, yy, v, w, d, 0.0, joint);
                            }
                            run = None;
                        }
                        _ => {}
                    }
                    a += 0.5;
                }
                b += step;
            }
        }
        // Cracked or relaid slabs.
        let n = ((hi.x - lo.x) * (hi.y - lo.y) / (step * step) * (0.03 + 0.05 * dirt(c))) as u64;
        for k in 0..n.min(60) {
            let i = (h01(c, salt ^ 0xC00 ^ k << 3) * (hi.x - lo.x) / step) as i32;
            let j = (h01(c, salt ^ 0xC01 ^ k << 3) * (hi.y - lo.y) / step) as i32;
            let p = Vec2::new(lo.x + (i as f32 + 0.5) * step, lo.y + (j as f32 + 0.5) * step);
            if !point_in_polygon(p, poly) || distance_to_boundary(p, poly) < step {
                continue;
            }
            if k % 3 == 0 {
                f.flat(g, Matte, p.x, yy + 0.001, p.y, step * 0.9, 0.02, 0.5 + h01(c, salt ^ 0xC02 ^ k), joint);
            } else {
                f.flat(g, Paving, p.x, yy - 0.003, p.y, step * 0.94, step * 0.94, 0.0, mul(c.palette.paving, 1.05 + 0.15 * h01(c, salt ^ 0xC03 ^ k)));
            }
        }
    });
}

/// What stands round a monument at `center` (lot-local) whose own
/// footprint reaches `keep`: a ring of posts and chain with a gap toward
/// the road, uplights at its corners, wreaths and flowers at its road
/// side, a bronze plaque on a stone lectern in front (all near) and worn
/// paving where people stand to look.
pub fn memorial_grain(g: &mut Geometry, c: &Ctx, center: Vec2, toward_road: Vec2, keep: f32, salt: u64) {
    let f = &c.frame;
    let pal = c.palette;
    let out = toward_road.normalize_or(Vec2::NEG_Y);
    let side = out.perp();
    let r = keep + 1.2;
    let clear = Clearance::of(g);
    let wp = |p: Vec2| f.to_world(p.x, p.y);
    let ok = |p: Vec2| c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 0.6 && clear.free(wp(p), 0.3);
    // The chain ring: an octagon round it, open on the road side, each
    // side put up only where nothing stands on it.
    let post = mul(pal.steel, 0.35);
    let base = out.to_angle();
    let corner = |k: i32| center + Vec2::from_angle(base + std::f32::consts::PI / 8.0 + k as f32 * std::f32::consts::FRAC_PI_4) * r;
    for k in 0..8 {
        let (a, b) = (corner(k), corner(k + 1));
        // The side facing the road (k = 7: from -22.5 to +22.5 degrees) is
        // the way in.
        if k == 7 || !(ok(a) && ok(b) && ok(a.lerp(b, 0.5))) {
            continue;
        }
        crate::props::post_and_chain(g, wp(a), wp(b), post, post);
        if k % 2 == 0 {
            crate::props::uplight(g, wp(toward(a, center, 0.5)), mul(pal.lamp, 0.9));
        }
    }
    // Wreaths and flowers laid at its foot on the road side.
    let n = 1 + (h01(c, salt ^ 0xD0) * 3.0) as i32;
    let d3 = f.dir3(out);
    let yaw = d3.z.atan2(d3.x);
    for k in 0..n {
        let p = center + out * (keep + 0.35) + side * ((k as f32 - (n - 1) as f32 * 0.5) * 0.9);
        if c.inside_local(p) {
            crate::props::wreath(g, f.to_world(p.x, p.y), yaw, mul(pal.foliage, 0.7));
        }
    }
    g.lod(Lod::Near, |g| {
        let colors = [[0.75, 0.1, 0.12], [0.9, 0.85, 0.75], [0.85, 0.65, 0.1], [0.55, 0.2, 0.5]];
        for k in 0..(4 + (h01(c, salt ^ 0xD1) * 6.0) as u64) {
            let p = center + out * (keep + 0.25 + 0.4 * h01(c, salt ^ 0xD2 ^ k << 2)) + side * ((h01(c, salt ^ 0xD3 ^ k << 2) - 0.5) * 3.0);
            if !c.inside_local(p) {
                continue;
            }
            let w = f.to_world(p.x, p.y);
            g.part(Foliage).cylinder(w, 0.08, 0.16, 0.02, 0.3, 5, rgba(mul(pal.foliage, 0.75)));
            g.part(Matte).cylinder(w, 0.18, 0.12, 0.3, 0.42, 6, rgba(colors[(k % 4) as usize]));
        }
        // Worn paving where people stop to read.
        let p = center + out * (keep + 2.2);
        if c.inside_local(p) {
            f.flat(g, Matte, p.x, 0.037, p.y, 2.0, 3.2, out.to_angle(), mul(c.palette.paving, 0.72));
        }
    });
    // The plaque on its lectern.
    let lp = center + out * (r + 1.6);
    if ok(lp) {
        let w = f.to_world(lp.x, lp.y);
        g.lod(Lod::Near, |g| {
            g.part(Stone).boxed(Vec3::new(w.x, 0.5, w.y), Vec3::new(0.5, 1.0, 0.5), yaw, rgba(mul(pal.stone, 1.3)));
            g.part(Metal).slab(Vec3::new(w.x, 1.02, w.y) - d3 * 0.22, Vec3::new(w.x, 1.12, w.y) + d3 * 0.18, 0.62, 0.03, rgba(pal.bronze));
        });
    }
}

// ── [r41-civic] third pass: depth and materials. Harvey on the first
// pass's sheets: up close the change is real, but from a few blocks the
// buildings looked as before, because the walls were one flat color, the
// windows flat squares and the shapes barely changed. What follows reads at
// the mid camera: windows set back in deep reveals under a head, the wall's
// material in courses, panels and joints, string courses at the floors.

/// A wall's surface and color: what the grain drawn on it matches, so a
/// stain fades into the wall instead of standing on it as a board.
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub s: Surface,
    pub color: [f32; 3],
}

impl Wall {
    pub fn new(s: Surface, color: [f32; 3]) -> Self {
        Wall { s, color }
    }
}

/// How far the wall's material grain stands off the wall: the tone of a
/// course or a panel ([`SKIN`]) and the joints over it ([`JOINT`]), both
/// behind the grime (2 cm) and the window frames (3 cm).
pub const SKIN: f32 = 0.0087;
pub const JOINT: f32 = 0.0136;
/// The depth of a civic window's reveal: 19 cm, twice the generic one, so
/// the opening's returns and the shadow under its head read from a few
/// blocks (it is drawn in `Lod::Mid`).
pub const DEEP_REVEAL: f32 = 0.193;

/// A run of dirt down a wall: a quad on the wall's own surface, `w` wide at
/// its head (at `y_top`) and narrowing to half that at its foot `len` below,
/// in `head` at the top fading to the wall's own color at the foot, so it
/// melts into the wall instead of ending in an edge.
#[allow(clippy::too_many_arguments)]
pub fn soft_streak(g: &mut Geometry, f: &super::Frame, face: &Face, s: Surface, t: f32, y_top: f32, len: f32, w: f32, d: f32, head: [f32; 3], wall: [f32; 3]) {
    if len <= 0.05 || w <= 0.02 {
        return;
    }
    let along = f.dir3(face.tangent);
    let out = f.dir3(face.out);
    let top = f.at2(face.at(t, d), y_top);
    let bot = f.at2(face.at(t, d), y_top - len);
    let (a, b) = (along * (w * 0.5), along * (w * 0.26));
    let m = g.part(s);
    let n0 = m.positions.len();
    m.quad_facing([bot - b, bot + b, top + a, top - a], out, rgba(head));
    for i in n0..m.positions.len() {
        if m.positions[i][1] < y_top - len * 0.5 {
            m.colors[i] = rgba(wall);
        }
    }
}

/// Dirt rising up a wall from `y0` to `y0 + h`: darkest (`foot`) at the
/// bottom, the wall's own color at the top, `w` wide.
#[allow(clippy::too_many_arguments)]
pub fn soft_rise(g: &mut Geometry, f: &super::Frame, face: &Face, s: Surface, t: f32, y0: f32, h: f32, w: f32, d: f32, foot: [f32; 3], wall: [f32; 3]) {
    if h <= 0.05 || w <= 0.02 {
        return;
    }
    let along = f.dir3(face.tangent) * (w * 0.5);
    let out = f.dir3(face.out);
    let lo = f.at2(face.at(t, d), y0);
    let hi = f.at2(face.at(t, d), y0 + h);
    let m = g.part(s);
    let n0 = m.positions.len();
    m.quad_facing([lo - along, lo + along, hi + along * 0.8, hi - along * 0.8], out, rgba(wall));
    for i in n0..m.positions.len() {
        if m.positions[i][1] < y0 + h * 0.5 {
            m.colors[i] = rgba(foot);
        }
    }
}

/// A hairline crack in a render or concrete wall: a few thin kinked
/// strokes from `(t, y)` (near).
#[allow(clippy::too_many_arguments)]
pub fn crack(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, len: f32, d: f32, col: [f32; 3], salt: u64) {
    let f = &c.frame;
    let out = f.dir3(face.out);
    let mut p = Vec2::new(t, y);
    let mut ang = -1.2 - 0.7 * h01(c, salt);
    let n = 3 + (h01(c, salt ^ 1) * 3.0) as u64;
    let seg = len / n as f32;
    for k in 0..n {
        ang += (h01(c, salt ^ 0x10 ^ k) - 0.5) * 0.9;
        let q = p + Vec2::from_angle(ang) * seg;
        if q.x.abs() > face.len * 0.5 - 0.1 || q.y < 0.3 {
            break;
        }
        let (a, b) = (f.at2(face.at(p.x, d), p.y), f.at2(face.at(q.x, d), q.y));
        let dir = (b - a).normalize_or_zero();
        let side = out.cross(dir).normalize_or_zero() * (0.012 + 0.008 * h01(c, salt ^ 0x20 ^ k));
        g.part(Matte).quad_facing([a - side, b - side, b + side, a + side], out, rgba(col));
        p = q;
    }
}

/// Punched windows set back into the wall: [`windows`]'s openings, panes,
/// lights and AC units (the same random draws, so the style's stream after
/// them is as it was), but with the reveal 19 cm deep in the wall's own
/// color and drawn in `Lod::Mid` (it reads from a few blocks; the generic
/// one is 9 cm and near only), a projecting sill under it (mid), a head
/// over it as the wall's material has it (mid: a soldier course over
/// brick, a lintel with a keystone over stone, a hood over render, a
/// precast head over concrete; none on panels and glass), the shadow the
/// head throws on the dark panes (mid), and [`window_grain`] (near).
#[allow(clippy::too_many_arguments)]
pub fn deep_windows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec, wall: Wall, salt: u64) {
    let usable = face.len - 1.4;
    let count = (usable / spec.spacing).floor() as i32;
    if count < 1 || floors < 1 {
        return;
    }
    let step = usable / count as f32;
    let w = spec.w.min(step * 0.8);
    let border = 0.15f32.min((step - w) * 0.38).max(0.05);
    let reach = c.reach_out(face) > -0.25;
    let hh = spec.h * 0.5;
    for k in 0..floors {
        let y = y0 + k as f32 * fh + spec.sill + hh;
        for i in 0..count {
            let t = -usable * 0.5 + (i as f32 + 0.5) * step;
            face.window_frame(g, c, t, y, w, spec.h, 0.24, spec.frame);
            let r: f32 = rng.random();
            let dark = if r < spec.boarded {
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Boarded);
                false
            } else if coin(rng, spec.lit) {
                let wc = pick(rng, &c.style.window_colors);
                let col = mul(wc, rng.random_range(0.55..1.0));
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Lit(col));
                false
            } else {
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Dark);
                true
            };
            if coin(rng, spec.ac) {
                ac_unit(g, c, face, t + w * 0.25, y - hh - 0.35, 0.32);
            }
            if reach {
                deep_opening(g, c, face, t, y, w, spec.h, border, spec.frame, wall, dark);
            }
        }
    }
    window_grain(g, c, face, y0, floors, fh, spec, wall, salt);
}

/// [r41-civic] One opening of [`deep_windows`] set into the wall, for the
/// styles that lay their own windows (tall arched hall windows, ribbons,
/// lancets, a stair's landing lights): `w` by `h` at `(t, y)` on `face`,
/// its glass (or light) already drawn at [`PANE`]. The reveal 19 cm deep
/// in the wall's own color (in `frame` mixed with the wall's on cladding
/// and glass), a projecting sill 27 cm proud, the head the wall's material
/// has (a soldier course over brick; a lintel over stone, with a keystone
/// over an opening up to 3 m wide; a hood over render; a precast head over
/// concrete; none on panels) and, over dark glass, the head's shadow on
/// it. All in `Lod::Mid`: it reads from a few blocks.
#[allow(clippy::too_many_arguments)]
pub fn deep_opening(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, border: f32, frame: [f32; 3], wall: Wall, dark: bool) {
    if c.reach_out(face) < -0.25 || w <= 0.05 || h <= 0.05 {
        return;
    }
    let f = &c.frame;
    let masonry = matches!(wall.s, Brick | WornBrick | Stone | Plaster | WornPlaster | Stucco | Concrete | WornConcrete);
    let surround = if masonry { mul(wall.color, 0.97) } else { mix(frame, wall.color, 0.4) };
    let hh = h * 0.5;
    let (ow, oh) = (w * 0.5 + border, hh + border);
    g.lod(Lod::Mid, |g| {
        face.reveal(g, c, t, y, w, h, border, DEEP_REVEAL, surround);
        // The sill: under the surround, wider than it, 27 cm proud.
        face.bx(g, f, Concrete, t, y - oh - 0.042, 0.133, Vec3::new(ow * 2.0 + 0.12, 0.08, 0.272), mix(surround, SILL_STONE, 0.6));
        // Each head's back sunk into the wall at its own depth (a back
        // face in the wall's plane met another's there).
        match wall.s {
            Brick | WornBrick => head(g, f, face, wall.s, t, y + oh + 0.12, 0.062, 0.011, Vec3::new(ow * 2.0 + 0.16, 0.24, 0.0), mul(wall.color, 0.82)),
            Stone => {
                head(g, f, face, Stone, t, y + oh + 0.16, 0.092, 0.017, Vec3::new(ow * 2.0 + 0.3, 0.32, 0.0), mix(wall.color, SILL_STONE, 0.35));
                if w <= 3.0 {
                    head(g, f, face, Stone, t, y + oh + 0.2, 0.142, 0.023, Vec3::new(0.3, 0.42, 0.0), mix(wall.color, SILL_STONE, 0.5));
                }
            }
            Plaster | WornPlaster | Stucco => head(g, f, face, wall.s, t, y + oh + 0.06, 0.236, 0.029, Vec3::new(ow * 2.0 + 0.2, 0.12, 0.0), mul(wall.color, 1.05)),
            Concrete | WornConcrete => head(g, f, face, Concrete, t, y + oh + 0.1, 0.044, 0.035, Vec3::new(ow * 2.0 + 0.1, 0.2, 0.0), mul(wall.color, 1.08)),
            _ => {}
        }
        if dark {
            // The head's shadow on the glass, 6 mm in front of it.
            face.decal(g, f, Matte, t, y + hh - h * 0.11, PANE + 0.0063, w * 0.995, h * 0.22, mul(c.palette.glass_dark, 0.45));
        }
    });
}

/// [r41-civic] A pane for a kind whose card counts no storeys (a stadium's
/// concourse, a jail's cell slit, a booth's window): dark glass by day and,
/// when `lit`, a light only after dark ([`super::parts::NIGHT_MARK`]), never
/// a window light (those count storeys, `storeys_tests`, and a lit pane on
/// every cell read as flat squares by day).
#[allow(clippy::too_many_arguments)]
pub fn night_pane(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, col: [f32; 3], lit: bool) {
    let f = &c.frame;
    face.decal(g, f, Glass, t, y, PANE, w, h, c.palette.glass_dark);
    if lit {
        let from = g.get(Glow).positions.len();
        face.decal(g, f, Glow, t, y, PANE + 0.004, w * 0.96, h * 0.96, col);
        super::parts::mark_glow(g, from, super::parts::NIGHT_MARK);
    }
}

/// [r41-civic] A ribbon of glass along a face, set deep into the wall (a
/// depot's or a hall's side lights): the dark band `len` by `h` at `y`, lit
/// stretches in it as [`band_windows`] lights them, its mullions every
/// 1.5 m (near) and the band's reveal, sill and head ([`deep_opening`]).
#[allow(clippy::too_many_arguments)]
pub fn deep_band(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y: f32, len: f32, h: f32, wall: Wall) {
    let f = &c.frame;
    // The dark band at the frame's depth, the lit stretches at the pane's
    // (2 cm apart, as `band_windows` has them).
    face.glaze(g, c, 0.0, y, crate::depth::FRAME, len, h, Pane::Dark);
    let lit = c.lit_chance();
    let segs = (len / 3.0).floor().max(1.0) as i32;
    let seg = len / segs as f32;
    for i in 0..segs {
        if !coin(rng, lit) {
            continue;
        }
        let t = -len * 0.5 + (i as f32 + 0.5) * seg;
        let wc = pick(rng, &c.style.window_colors);
        let col = mul(wc, rng.random_range(0.5..0.95));
        face.glaze(g, c, t, y, PANE, seg * 0.9, h * 0.85, Pane::Lit(col));
    }
    deep_opening(g, c, face, 0.0, y, len, h, 0.1, c.style.trim_color, wall, true);
    g.lod(Lod::Near, |g| {
        let n = ((len / 1.5) as i32).max(1);
        for k in 1..n {
            face.decal(g, f, Matte, -len * 0.5 + k as f32 * len / n as f32, y, 0.071, 0.06, h * 0.98, mul(c.style.trim_color, 0.8));
        }
    });
}

/// A box on a wall standing `front` proud, its back `sunk` into the wall
/// (each kind of head and course at its own depth, so no two back faces
/// share a plane inside the wall); `size.z` is ignored.
#[allow(clippy::too_many_arguments)]
fn head(g: &mut Geometry, f: &super::Frame, face: &Face, s: Surface, t: f32, y: f32, front: f32, sunk: f32, size: Vec3, color: [f32; 3]) {
    face.bx(g, f, s, t, y, (front - sunk) * 0.5, Vec3::new(size.x, size.y, front + sunk), color);
}

/// The material of a wall between `y0` and `y1` (`fh` a floor), drawn so it
/// reads from a few blocks (mid) where a flat color read as paint: brick in
/// lifts of a slightly different burn with a projecting course at each
/// floor; stone in courses of alternating tone with a string course over
/// the ground floor and its joints rusticated below it; concrete in cast
/// panels, each its own gray, with their joints; render in patches of
/// fresher and older paint with a cracked skin (near); cladding in panels
/// with their seams. Behind the windows' frames and the grime.
#[allow(clippy::too_many_arguments)]
pub fn wall_finish(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, y1: f32, fh: f32, wall: Wall, salt: u64) {
    if face.len < 2.5 || y1 - y0 < 1.0 || c.reach_out(face) < -0.25 {
        return;
    }
    let f = &c.frame;
    let len = face.len - 0.04;
    let tone = |k: u64, amp: f32| mul(wall.color, 1.0 + (h01(c, salt ^ k) - 0.5) * 2.0 * amp);
    let floors = (((y1 - y0) / fh).round() as i32).max(1);
    match wall.s {
        Brick | WornBrick => g.lod(Lod::Mid, |g| {
            // Lifts of a different burn, then a projecting course at each floor.
            for k in 0..floors {
                let a = y0 + k as f32 * fh;
                let b = (a + fh).min(y1);
                face.decal(g, f, wall.s, 0.0, (a + b) * 0.5, SKIN, len, b - a, tone(0xB00 ^ k as u64, 0.06));
                if k > 0 {
                    head(g, f, face, wall.s, 0.0, a + 0.05, 0.07, 0.047, Vec3::new(len, 0.17, 0.0), mul(wall.color, 0.78));
                }
            }
            // Patches of replaced brick in a mismatched color.
            for k in 0..2u64 {
                if h01(c, salt ^ 0xB10 ^ k) < 0.35 + 0.5 * dirt(c) {
                    let pw = 0.8 + 1.6 * h01(c, salt ^ 0xB11 ^ k);
                    let ph = 0.6 + 1.2 * h01(c, salt ^ 0xB12 ^ k);
                    let t = (h01(c, salt ^ 0xB13 ^ k) - 0.5) * (len - pw);
                    let y = y0 + 0.8 + ph * 0.5 + h01(c, salt ^ 0xB14 ^ k) * (y1 - y0 - ph - 1.2).max(0.0);
                    face.decal(g, f, wall.s, t, y, JOINT, pw, ph, mix(wall.color, [0.62, 0.3, 0.2], 0.35));
                }
            }
        }),
        Stone => g.lod(Lod::Mid, |g| {
            let course = 0.62;
            let n = ((y1 - y0) / course) as i32;
            for k in 0..n {
                let y = y0 + (k as f32 + 0.5) * course;
                face.decal(g, f, Stone, 0.0, y, SKIN, len, course, tone(0x5A0 ^ k as u64, 0.05));
            }
            if y1 - y0 > fh + 1.0 {
                // The string course over the ground floor; the ground
                // floor's joints cut deep (rusticated) under it.
                head(g, f, face, Stone, 0.0, y0 + fh + 0.04, 0.14, 0.041, Vec3::new(len, 0.26, 0.0), mix(wall.color, SILL_STONE, 0.3));
                let mut y = y0 + 0.9;
                while y < y0 + fh - 0.2 {
                    face.decal(g, f, Matte, 0.0, y, JOINT, len, 0.045, mul(wall.color, 0.45));
                    y += 0.5;
                }
            }
        }),
        Concrete | WornConcrete => g.lod(Lod::Mid, |g| {
            // Cast panels, a hashed width per building, each its own gray;
            // a few stained darker.
            let pw = 2.6 + 1.6 * h01(c, salt ^ 0xC0);
            let cols = ((len / pw).round() as i32).max(1);
            let pw = len / cols as f32;
            for k in 0..floors {
                let a = y0 + k as f32 * fh;
                let b = (a + fh).min(y1);
                for j in 0..cols {
                    let key = 0xC10 ^ (k as u64) << 8 ^ j as u64;
                    let stained = h01(c, salt ^ key ^ 0x5) < 0.12 + 0.25 * dirt(c);
                    let col = if stained { mul(wall.color, 0.86) } else { tone(key, 0.05) };
                    face.decal(g, f, wall.s, -len * 0.5 + (j as f32 + 0.5) * pw, (a + b) * 0.5, SKIN, pw, b - a, col);
                }
                if k > 0 {
                    face.decal(g, f, Matte, 0.0, a, JOINT, len, 0.035, mul(wall.color, 0.5));
                }
            }
            for j in 1..cols {
                face.decal(g, f, Matte, -len * 0.5 + j as f32 * pw, (y0 + y1) * 0.5, JOINT, 0.035, y1 - y0, mul(wall.color, 0.5));
            }
        }),
        Plaster | WornPlaster | Stucco => {
            g.lod(Lod::Mid, |g| {
                // Patches of fresher and older paint: a repair painted in,
                // a stretch never repainted.
                // Each in its own slot along the wall, so none overlaps.
                let n = ((len / 6.0) as u64).clamp(1, 4);
                let slot = len / n as f32;
                for k in 0..n {
                    if h01(c, salt ^ 0x9A4 ^ k) > 0.7 {
                        continue;
                    }
                    let pw = slot * (0.45 + 0.5 * h01(c, salt ^ 0x9A0 ^ k));
                    let ph = (1.4 + 3.0 * h01(c, salt ^ 0x9A1 ^ k)).min(y1 - y0 - 0.2);
                    let t = -len * 0.5 + (k as f32 + 0.5) * slot + (h01(c, salt ^ 0x9A2 ^ k) - 0.5) * (slot - pw);
                    let y = y0 + ph * 0.5 + h01(c, salt ^ 0x9A3 ^ k) * (y1 - y0 - ph);
                    let fresh = h01(c, salt ^ 0x9A5 ^ k) < 0.5;
                    face.decal(g, f, wall.s, t, y, SKIN, pw, ph, mul(wall.color, if fresh { 1.07 } else { 0.9 }));
                }
            });
            g.lod(Lod::Near, |g| {
                let n = 1 + (h01(c, salt ^ 0x9B0) * (1.0 + 4.0 * dirt(c))) as u64;
                for k in 0..n {
                    let t = (h01(c, salt ^ 0x9B1 ^ k) - 0.5) * (len - 1.0);
                    let y = y0 + 1.0 + h01(c, salt ^ 0x9B2 ^ k) * (y1 - y0 - 1.5).max(0.1);
                    crack(g, c, face, t, y, 0.8 + 1.4 * h01(c, salt ^ 0x9B3 ^ k), JOINT + 0.002, mul(wall.color, 0.42), salt ^ 0x9B4 ^ k);
                }
            });
        }
        Panel | WornPanel => g.lod(Lod::Mid, |g| {
            // Cladding panels with their seams; a few faded or replaced.
            let pw = 1.2 + 0.4 * h01(c, salt ^ 0xD0);
            let cols = ((len / pw).round() as i32).max(1);
            let pw = len / cols as f32;
            for j in 0..cols {
                let key = 0xD10 ^ j as u64;
                if h01(c, salt ^ key) < 0.18 + 0.3 * c.wear {
                    let faded = mix(wall.color, [0.55, 0.55, 0.53], 0.25);
                    face.decal(g, f, wall.s, -len * 0.5 + (j as f32 + 0.5) * pw, (y0 + y1) * 0.5, SKIN, pw, y1 - y0, faded);
                }
                if j > 0 {
                    face.decal(g, f, Matte, -len * 0.5 + j as f32 * pw, (y0 + y1) * 0.5, JOINT, 0.03, y1 - y0, mul(wall.color, 0.55));
                }
            }
            for k in 1..floors {
                face.decal(g, f, Matte, 0.0, y0 + k as f32 * fh, JOINT, len, 0.04, mul(wall.color, 0.55));
            }
        }),
        _ => {}
    }
}

/// [r41-civic] The roof a stair core ([`roof_core`]) takes: its footprint
/// with 0.6 m round it and the 1.8 m approach to its door, lot-local; the
/// plant, masts and gear put on the roof after it keep out of it.
#[derive(Clone, Copy, Debug)]
pub struct RoofKeep {
    pub lo: Vec2,
    pub hi: Vec2,
    /// The core stands at the roof's low-u end (its door faces +u).
    pub left: bool,
}

impl RoofKeep {
    /// A box of half size `half` at `p` reaches into the keep.
    pub fn overlaps(&self, p: Vec2, half: Vec2) -> bool {
        p.x + half.x > self.lo.x && p.x - half.x < self.hi.x && p.y + half.y > self.lo.y && p.y - half.y < self.hi.y
    }

    /// `p` (a thing of radius `r`) moved along u past the keep's far side
    /// if it stood in it; else `p`.
    pub fn clear(&self, p: Vec2, r: f32) -> Vec2 {
        if !self.overlaps(p, Vec2::splat(r)) {
            p
        } else if self.left {
            Vec2::new(self.hi.x + r, p.y)
        } else {
            Vec2::new(self.lo.x - r, p.y)
        }
    }

    /// The part of the roof `poly` beside the keep (for scattered gear).
    pub fn rest(&self, poly: &[Vec2]) -> Vec<Vec2> {
        if self.left {
            nd_sim::geom::clip_half_plane(poly, Vec2::new(self.hi.x, 0.0), Vec2::new(-1.0, 0.0))
        } else {
            nd_sim::geom::clip_half_plane(poly, Vec2::new(self.lo.x, 0.0), Vec2::new(1.0, 0.0))
        }
    }
}

/// The stair and lift overrun a flat civic roof carries at a back corner
/// (base mesh: it is the roofline's shape from across town): a box in the
/// wall's material with its own parapet coping (mid), a steel door on its
/// side and a vent on its roof (near). Left out where the roof is too
/// small for it. Drawn before the rest of the roof's plant, which keeps out
/// of the [`RoofKeep`] it returns.
pub fn roof_core(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, wall: Wall, salt: u64) -> Option<RoofKeep> {
    let inner = offset_poly(poly, 1.0);
    if inner.len() < 3 || inradius(&inner) < 3.0 {
        return None;
    }
    let f = &c.frame;
    let (lo, hi) = bounds(&inner);
    let (w, d) = (2.6 + 0.8 * h01(c, salt), 3.0 + 0.8 * h01(c, salt ^ 1));
    let left = h01(c, salt ^ 2) < 0.5;
    let p = Vec2::new(if left { lo.x + w * 0.5 + 0.4 } else { hi.x - w * 0.5 - 0.4 }, hi.y - d * 0.5 - 0.4);
    let corners = [Vec2::new(-0.5, -0.5), Vec2::new(0.5, -0.5), Vec2::new(0.5, 0.5), Vec2::new(-0.5, 0.5)];
    if !corners.iter().all(|k| point_in_polygon(p + Vec2::new(k.x * w, k.y * d), &inner)) {
        return None;
    }
    let ch = 2.9 + 0.5 * h01(c, salt ^ 3);
    f.bx(g, wall.s, p.x, y + ch * 0.5, p.y, Vec3::new(w, ch, d), mul(wall.color, 0.93));
    g.lod(Lod::Mid, |g| {
        f.bx(g, Concrete, p.x, y + ch + 0.05, p.y, Vec3::new(w + 0.12, 0.1, d + 0.12), mix(wall.color, SILL_STONE, 0.5));
    });
    let side = if left { 1.0 } else { -1.0 };
    let face = Face::new(Vec2::new(p.x + side * w * 0.5, p.y - d * 0.5), Vec2::new(p.x + side * w * 0.5, p.y + d * 0.5), Vec2::new(side, 0.0));
    g.lod(Lod::Near, |g| {
        // The door on the side toward the roof's middle, a vent cowl.
        face.decal(g, f, Metal, 0.0, y + 1.05, 0.02, 0.95, 2.1, mul(c.palette.steel, 0.55));
        g.part(Metal).cylinder(f.to_world(p.x - side * w * 0.2, p.y), 0.18, 0.18, y + ch + 0.1, y + ch + 0.7, 8, rgba(mul(c.palette.steel, 0.7)));
    });
    // The lamp over its door (glow stays in the base mesh).
    face.bx(g, f, Glow, 0.0, y + 2.35, 0.1, Vec3::new(0.25, 0.12, 0.12), mul(c.palette.lamp, 0.8));
    let (a, b) = (p - Vec2::new(w, d) * 0.5 - 0.6, p + Vec2::new(w, d) * 0.5 + 0.6);
    Some(if left { RoofKeep { lo: a, hi: Vec2::new(b.x + 1.8, b.y), left } } else { RoofKeep { lo: Vec2::new(a.x - 1.8, a.y), hi: b, left } })
}

/// [r41-civic] Standing seams or lead rolls up a pitched roof (mid): on the
/// slope `q` (eave start, eave end, ridge end, ridge start; world), a strip
/// `w` wide from the eave to the ridge every `every` meters along the eave,
/// lifted 2 cm off the slope along `n` (its outward normal), a few sheets
/// weathered lighter or darker by the hash. From a few blocks a pitched
/// roof was one flat color.
pub fn roof_seams(g: &mut Geometry, c: &Ctx, q: [Vec3; 4], n: Vec3, every: f32, w: f32, color: [f32; 3], salt: u64) {
    let along = q[1] - q[0];
    let len = along.length();
    if len < every * 2.0 {
        return;
    }
    let dir = along / len;
    let lift = n.normalize_or_zero() * 0.02;
    let k = (len / every).floor() as i32;
    g.lod(Lod::Mid, |g| {
        for i in 1..k {
            let t = i as f32 / k as f32;
            let a = q[0].lerp(q[1], t) + lift;
            let b = q[3].lerp(q[2], t) + lift;
            let tone = if h01(c, salt ^ i as u64) < 0.15 { mul(color, 1.25) } else { color };
            g.part(Metal).quad_facing([a - dir * w * 0.5, a + dir * w * 0.5, b + dir * w * 0.5, b - dir * w * 0.5], n, rgba(tone));
        }
    });
}
