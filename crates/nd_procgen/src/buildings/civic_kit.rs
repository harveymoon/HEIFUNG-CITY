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
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::hash::mix01;
use nd_sim::zoning::point_in_polygon;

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

/// The grain of punched windows laid by [`windows`]: a mullion and a
/// transom in front of each pane (near; a replaced window's in white
/// uPVC, the rest in the frame color), and a dirty streak running down
/// the wall from under some sills (near; more on a dirtier building).
#[allow(clippy::too_many_arguments)]
pub fn window_grain(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec, salt: u64) {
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
                // Never down onto the window below nor into the dirt
                // splashed up the wall's foot (`wall_services`).
                let len = 0.5 + 1.1 * h01(c, k ^ 0x53);
                let top = y - spec.h * 0.5 - border - 0.05;
                let len = len.min(top - 1.05).min((fh - spec.h) * 0.55);
                if len > 0.4 {
                    face.decal(g, f, Rust, t + (h01(c, k ^ 0x54) - 0.5) * w * 0.3, top - len * 0.5, STAIN, w * (0.12 + 0.12 * h01(c, k ^ 0x55)), len, mul(mix(c.palette.rust_stain, [0.2, 0.19, 0.17], 0.55), 0.6));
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
pub fn wall_services(g: &mut Geometry, c: &Ctx, face: &Face, y_top: f32, clear_below: f32, wall: [f32; 3], salt: u64) {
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
                face.decal(g, f, Rust, tp, (y_pipe + lo) * 0.5, STAIN, 0.45, y_pipe - lo, mul(c.palette.rust_stain, 0.5));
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
        // Dirt splashed up the foot of the wall: a few overlapping smears.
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
            face.decal(g, f, Rust, t, hgt * 0.5, d, wd, hgt, mix(mul(wall, 0.45), [0.12, 0.1, 0.08], 0.5));
        }
    });
}

/// Roof plant for a flat civic roof inside `poly` at height `y`: an air
/// handler (mid: a long cabinet with its louvered intake, the fan housing
/// and a duct down into the roof), a roof hatch and drains (near). Left
/// out where the roof is too small. Placed at a hashed end of the roof,
/// clear of the middle (where a style puts its mast or helipad).
pub fn roof_plant(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, salt: u64) {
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
    let end = if h01(c, salt) < 0.5 { 0.27f32 } else { 0.73 };
    let p = if along_u { Vec2::new(lo.x + w * end, lo.y + d * 0.25) } else { Vec2::new(lo.x + w * 0.25, lo.y + d * end) };
    let size = if along_u { Vec3::new(len, 1.6, wid) } else { Vec3::new(wid, 1.6, len) };
    let corners = [Vec2::new(-0.5, -0.5), Vec2::new(0.5, -0.5), Vec2::new(0.5, 0.5), Vec2::new(-0.5, 0.5)];
    if corners.iter().all(|k| point_in_polygon(p + Vec2::new(k.x * size.x, k.y * size.z), &inner)) {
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
        if point_in_polygon(q, &inner) {
            f.bx(g, Concrete, q.x, y + 0.2, q.y, Vec3::new(1.0, 0.4, 1.0), mul(c.palette.concrete(0), 0.9));
            f.bx(g, Metal, q.x, y + 0.43, q.y, Vec3::new(0.9, 0.06, 0.9), mul(steel, 0.85));
        }
        for k in poly.iter() {
            let dp = toward(*k, poly_center(poly), 0.9);
            if point_in_polygon(dp, poly) {
                f.flat(g, Matte, dp.x, y + 0.012, dp.y, 0.35, 0.35, 0.0, DARK);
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
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 0.5 {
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
