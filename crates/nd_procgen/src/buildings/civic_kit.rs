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
/// `len_max` of `y_top` (keep them off windows below).
pub fn coping_streaks(g: &mut Geometry, c: &Ctx, face: &Face, y_top: f32, len_max: f32, salt: u64) {
    if face.len < 3.0 || len_max < 0.4 || c.reach_out(face) < -0.25 {
        return;
    }
    let f = &c.frame;
    let n = (face.len / 2.6) as i32;
    let dirty = dirt(c);
    // Gray rain dirt with a little rust in it, wide and uneven: narrow
    // dark brown runs in a row read as bars across a cornice.
    let col = mix(c.palette.rust_stain, [0.36, 0.35, 0.34], 0.8);
    g.lod(Lod::Near, |g| {
        for i in 0..n {
            let k = salt ^ 0x5E00 ^ (i as u64) << 6;
            if h01(c, k) > 0.25 + 0.6 * dirty {
                continue;
            }
            let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32 + (h01(c, k ^ 1) - 0.5) * 2.0;
            let len = (0.6 + 2.2 * h01(c, k ^ 2) * (0.4 + dirty)).min(len_max);
            let w = 0.35 + 1.0 * h01(c, k ^ 3);
            if t.abs() > face.len * 0.5 - w {
                continue;
            }
            // 6 mm off the kit's stain plane (a pipe's leak stain lies on
            // it), clear of the coplanar check's 2 cm steps.
            face.decal(g, f, Rust, t, y_top - len * 0.5, STAIN + 0.006 + 0.021 * (i % 2) as f32, w, len, col);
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
            face.decal(g, f, Matte, t, ly, 0.032, lw, w * 0.045, mul(c.palette.bronze, 0.45));
        }
    });
}

/// Green-black patina and bird lime run down from a bronze or stone top
/// at `y_top` over a face (near): the streaks every public statue wears.
pub fn patina(g: &mut Geometry, c: &Ctx, face: &Face, y_top: f32, len: f32, salt: u64) {
    let f = &c.frame;
    g.lod(Lod::Near, |g| {
        let n = ((face.len / 0.5) as i32).clamp(1, 5);
        for i in 0..n {
            let k = salt ^ 0xA7 ^ (i as u64) << 5;
            let t = (h01(c, k) - 0.5) * face.len * 0.8;
            let l = len * (0.4 + 0.6 * h01(c, k ^ 1));
            let col = if i % 3 == 2 { [0.62, 0.62, 0.58] } else { [0.16, 0.26, 0.22] };
            face.decal(g, f, Rust, t, y_top - l * 0.5, STAIN, 0.06 + 0.12 * h01(c, k ^ 2), l, col);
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
