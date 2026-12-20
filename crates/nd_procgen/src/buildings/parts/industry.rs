//! [r41-industry] The industrial fixtures: loading docks and their doors,
//! service doors, cladding joints and patched sheets, rust and rain
//! streaks, roof lights and ventilators on shed roofs, caged ladders and
//! hand rails on tanks, pipe racks, gatehouses with barrier arms, and oil
//! stains. Every factory, warehouse, yard, port, plant and depot draws
//! these from here; looks differ by parameters, not copies.
//!
//! Bands (`docs/rendering_detail.md`): door leaves, lamps, glow, stains and
//! streaks in the base mesh (they read from afar, as weathering does);
//! pipe lines on racks in the base too; shelters, guide channels, roof
//! lights, ventilators, rails and rack frames in
//! `Lod::Mid`; slats, bumpers, bollards, rungs, cages, meters and conduit in
//! `Lod::Near`. Picks are hashes of the building seed and a salt (no draws
//! from the style's stream), so a building keeps the look it had up to the
//! new pieces.

use super::*;
use crate::hash::hash2_salted;

/// Safety yellow (bollards, dock edges, rails).
pub const SAFETY_YELLOW: [f32; 3] = [0.78, 0.6, 0.08];
/// Dock rubber and shelter brush.
pub const RUBBER: [f32; 3] = [0.045, 0.045, 0.05];
/// Translucent roof sheets (GRP) seen from outside: milky, a little green.
pub const ROOFLIGHT: [f32; 3] = [0.66, 0.7, 0.66];
/// Galvanized steel, fresh and dulled.
pub const GALVANIZED: [f32; 3] = [0.6, 0.62, 0.63];

/// 0..1 from the building seed and a salt.
pub fn h01(c: &Ctx, salt: u64, k: u64) -> f32 {
    (hash2_salted(c.seed, k, salt) >> 40) as f32 / (1u64 << 24) as f32
}

/// One of `options`, picked by the building seed and a salt (no draw from
/// the style's random stream).
pub fn hpick(c: &Ctx, salt: u64, options: &[[f32; 3]]) -> [f32; 3] {
    if options.is_empty() {
        return GALVANIZED;
    }
    options[((h01(c, salt, 0) * options.len() as f32) as usize).min(options.len() - 1)]
}

/// How a door meets its loading bay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    /// The sill height: 0 for a drive-in door, ~1.2 m for a dock door
    /// over a raised platform.
    pub sill: f32,
    /// A black brush shelter around the opening (a dock door).
    pub shelter: bool,
    /// Yellow bollards guarding the jambs (a drive-in door).
    pub bollards: bool,
    /// Painted guide lines and an oil stain on the apron, `apron` meters
    /// out (0: none).
    pub apron: f32,
}

impl Dock {
    pub const DRIVE_IN: Dock = Dock { sill: 0.0, shelter: false, bollards: true, apron: 7.0 };
    pub const PLAIN: Dock = Dock { sill: 0.0, shelter: false, bollards: false, apron: 0.0 };
}

/// A roller door `w` by `h` on `face` at `t`, its sill at `dock.sill`: the
/// leaf (one in seven a mismatched replacement), its coil box and lamp,
/// guide channels, slat lines and a bottom rail; a shelter, bollards, guide
/// lines and a stain as `dock` asks. `salt` picks this door's wear.
#[allow(clippy::too_many_arguments)]
pub fn dock_door(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32, color: [f32; 3], dock: Dock, salt: u64) {
    let f = &c.frame;
    let y0 = dock.sill;
    let k = (t * 10.0).round() as i64 as u64;
    // A replaced leaf: galvanized, or a different paint, faded.
    let odd = h01(c, salt, k) < 0.15;
    let leaf = if odd { mix(GALVANIZED, color, 0.25) } else { mul(color, 0.92 + 0.16 * h01(c, salt, k.wrapping_add(1))) };
    face.decal(g, f, Metal, t, y0 + h * 0.5, 0.05, w, h, leaf);
    // The lamp over the door (glow, always).
    face.bx(g, f, Glow, t, y0 + h + 0.62, 0.25, Vec3::new(0.5, 0.16, 0.3), c.palette.street_lamp);
    if dock.shelter {
        // A brush shelter: a padded head and two side pads around the opening.
        g.lod(Lod::Mid, |g| {
            face.bx(g, f, Matte, t, y0 + h + 0.33, 0.323, Vec3::new(w + 1.0, 0.66, 0.6), RUBBER);
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Matte, t + s * (w * 0.5 + 0.26), y0 + h * 0.5, 0.301, Vec3::new(0.48, h, 0.56), mul(RUBBER, 1.3));
            }
            // A yellow-and-black hazard strip down the pads' faces.
            for s in [-1.0f32, 1.0] {
                face.decal(g, f, Matte, t + s * (w * 0.5 + 0.26), y0 + h * 0.5, 0.583, 0.16, h * 0.96, SAFETY_YELLOW);
            }
        });
    } else {
        // The coil box over the opening.
        face.bx(g, f, Matte, t, y0 + h + 0.24, 0.21, Vec3::new(w + 0.36, 0.48, 0.42), mul(leaf, 0.72));
        g.lod(Lod::Mid, |g| {
            // Guide channels up both jambs.
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Matte, t + s * (w * 0.5 + 0.055), y0 + h * 0.5, 0.071, Vec3::new(0.11, h, 0.142), mul(leaf, 0.6));
            }
        });
    }
    g.lod(Lod::Near, |g| {
        // Slat lines and the heavier bottom rail.
        let n = ((h / 0.34) as i32).clamp(2, 24);
        for i in 1..n {
            let y = y0 + h * i as f32 / n as f32;
            face.decal(g, f, Matte, t, y, 0.0563, w * 0.99, 0.022, mul(leaf, 0.66));
        }
        face.decal(g, f, Matte, t, y0 + 0.08, 0.0581, w, 0.16, mul(leaf, 0.5));
        // A handle and a lock on the bottom rail.
        face.bx(g, f, Matte, t + w * 0.3, y0 + 0.42, 0.083, Vec3::new(0.16, 0.05, 0.06), CHARCOAL);
        if dock.bollards && dock.sill < 0.2 {
            for s in [-1.0f32, 1.0] {
                let p = face.at(t + s * (w * 0.5 + 0.42), 0.55);
                if c.inside_local(p) {
                    bollard_post(g, c, p, 1.1);
                }
            }
        }
    });
    if dock.apron > 1.0 {
        let mut reach = dock.apron.min(c.reach_out(face) - 0.4);
        while reach > 2.0 && !(c.inside_local(face.at(t - w * 0.5 - 0.3, reach + 0.4)) && c.inside_local(face.at(t + w * 0.5 + 0.3, reach + 0.4))) {
            reach -= 0.5;
        }
        if reach > 2.0 {
            // Guide lines out from the jambs, and a dark stain where the
            // lorries stand.
            for s in [-1.0f32, 1.0] {
                let p = face.at(t + s * (w * 0.5 + 0.15), reach * 0.5 + 0.3);
                f.flat(g, Matte, p.x, 0.047, p.y, 0.12, reach, face.yaw(), SAFETY_YELLOW);
            }
            let p = face.at(t + (h01(c, salt, k.wrapping_add(2)) - 0.5) * w * 0.5, reach * 0.62);
            oil_stain(g, c, p, 0.7 + 0.9 * h01(c, salt, k.wrapping_add(3)), 0.041, salt ^ k);
        }
    }
}

/// A raised loading dock along `face` from `t0` to `t1`, `depth` out and
/// `height` high, with dock doors in `doors` (t, w): the platform with a
/// steel nosing, rubber bumpers and a leveler plate at each door, steps
/// and a hand rail at one end. The doors are the caller's (`dock_door`
/// with the sill at `height`).
#[allow(clippy::too_many_arguments)]
pub fn loading_dock(g: &mut Geometry, c: &Ctx, face: &Face, t0: f32, t1: f32, depth: f32, height: f32, doors: &[(f32, f32)], concrete: [f32; 3]) {
    let f = &c.frame;
    let (t0, t1) = (t0.min(t1), t0.max(t1));
    let len = t1 - t0;
    if len < 2.0 || depth < 0.8 {
        return;
    }
    let tm = (t0 + t1) * 0.5;
    face.bx(g, f, Concrete, tm, height * 0.5, depth * 0.5, Vec3::new(len, height, depth), concrete);
    g.lod(Lod::Mid, |g| {
        // The steel nosing along the edge, painted yellow on its face.
        face.bx(g, f, Metal, tm, height - 0.06, depth + 0.031, Vec3::new(len, 0.12, 0.06), mul(SAFETY_YELLOW, 0.85));
        // Steps down at the far end, with a rail.
        let steps = ((height / 0.19).round() as i32).max(2);
        let te = t1 - 0.6;
        for s in 0..steps {
            let y = height * (s as f32 + 1.0) / (steps as f32 + 1.0);
            let out = depth + (steps - s) as f32 * 0.28;
            if c.inside_local(face.at(te, out)) {
                face.bx(g, f, Concrete, te, y * 0.5, depth + (steps - s) as f32 * 0.28 - 0.14, Vec3::new(1.1, y, 0.28), mul(concrete, 1.04));
            }
        }
        let top_out = depth + steps as f32 * 0.28;
        if c.inside_local(face.at(te + 0.62, top_out)) {
            let a = f.at2(face.at(te + 0.6, depth - 0.1), height + 1.0);
            let b = f.at2(face.at(te + 0.6, top_out), 1.0);
            g.part(Metal).beam(a, b, 0.05, rgba(SAFETY_YELLOW));
            for (d, y) in [(depth - 0.1, height), (top_out, 0.0)] {
                let p = face.at(te + 0.6, d);
                f.bx(g, Metal, p.x, y + 0.5, p.y, Vec3::new(0.05, 1.0, 0.05), SAFETY_YELLOW);
            }
        }
    });
    g.lod(Lod::Near, |g| {
        for &(t, w) in doors {
            // Rubber bumpers either side of the bay, on the dock face.
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Matte, t + s * (w * 0.5 - 0.25), height - 0.32, depth + 0.07, Vec3::new(0.26, 0.48, 0.14), RUBBER);
            }
            // The leveler: a chequer plate flush with the deck, its lip
            // striped at the edge.
            face.bx(g, f, Metal, t, height + 0.013, depth - 1.0, Vec3::new((w - 0.3).max(1.0), 0.026, 1.96), mul(GALVANIZED, 0.7));
            face.decal(g, f, Matte, t, height - 0.03, depth + 0.0627, (w - 0.3).max(1.0), 0.06, RUBBER);
        }
    });
}

/// A yellow steel bollard filled with concrete, a black band near its top
/// (Near; the caller is inside `Lod::Near` or wants it there).
pub fn bollard_post(g: &mut Geometry, c: &Ctx, p: Vec2, h: f32) {
    let w = c.frame.to_world(p.x, p.y);
    g.part(Metal).cylinder_capped(w, 0.1, 0.1, 0.0, h, 8, false, true, rgba(SAFETY_YELLOW));
    g.part(Matte).cylinder(w, 0.104, 0.104, h - 0.28, h - 0.16, 8, rgba(RUBBER));
}

/// A steel service door with its frame, a hood, a bulkhead lamp, a step
/// and (one in two) a lit exit sign over it.
pub fn service_door(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, color: [f32; 3], salt: u64) {
    let f = &c.frame;
    let k = (t * 10.0).round() as i64 as u64;
    face.decal(g, f, Matte, t, 1.1, 0.031, 1.22, 2.26, mul(color, 0.55));
    face.decal(g, f, Metal, t, 1.06, 0.047, 1.0, 2.1, color);
    face.bx(g, f, Glow, t + 0.85, 2.45, 0.09, Vec3::new(0.22, 0.14, 0.12), c.palette.street_lamp);
    if h01(c, salt, k) < 0.5 {
        face.decal(g, f, Glow, t, 2.42, 0.061, 0.42, 0.16, [0.2, 1.4, 0.45]);
    }
    g.lod(Lod::Mid, |g| {
        let out = (0.9f32).min(c.reach_out(face) - 0.2);
        if out > 0.4 {
            face.bx(g, f, Metal, t, 2.62, out * 0.5, Vec3::new(1.6, 0.08, out), mul(color, 0.7));
            face.bx(g, f, Concrete, t, 0.075, out * 0.5, Vec3::new(1.5, 0.15, out), c.palette.concrete(0));
        }
    });
    g.lod(Lod::Near, |g| {
        // The push bar's handle and a kick plate.
        face.bx(g, f, Matte, t + 0.35, 1.0, 0.075, Vec3::new(0.06, 0.3, 0.05), CHARCOAL);
        face.decal(g, f, Matte, t, 0.17, 0.0523, 0.96, 0.3, mul(color, 0.62));
    });
}

/// Cladding: vertical sheet laps every ~1 m and the sheeting rails'
/// fixings as faint horizontal lines (Near), and a few replaced sheets a
/// different shade (base: they read from afar). On `face` from `y0` to
/// `y1`, in the wall's surface `s` and color.
#[allow(clippy::too_many_arguments)]
pub fn cladding(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, y1: f32, s: Surface, color: [f32; 3], salt: u64) {
    let f = &c.frame;
    let h = y1 - y0;
    if face.len < 3.0 || h < 1.0 {
        return;
    }
    let k0 = (face.mid().x * 7.0 + face.mid().y * 13.0).round() as i64 as u64;
    // Replaced sheets: one to three, a fresher or galvanized or another
    // paint, from the foot up part of the height.
    let n = 1 + (h01(c, salt, k0) * 2.99 * (0.4 + c.wear)) as i32;
    for i in 0..n {
        let r = h01(c, salt, k0.wrapping_add(10 + i as u64));
        let sw = 1.05 * (1.0 + (h01(c, salt, k0.wrapping_add(20 + i as u64)) * 2.5).floor());
        let t = (r - 0.5) * (face.len - sw - 0.4);
        let sh = h * (0.35 + 0.6 * h01(c, salt, k0.wrapping_add(30 + i as u64)));
        let col = match i % 3 {
            0 => mix(GALVANIZED, color, 0.3),
            1 => mul(color, 1.18),
            _ => mix(color, [0.42, 0.44, 0.4], 0.5),
        };
        face.decal(g, f, s, t, y0 + sh * 0.5, 0.0072 + 0.0011 * i as f32, sw, sh, col);
    }
    // [r41-industry] Every fourth lap is a sheet end, darker and wider,
    // and the sheeting rails' fixing lines: both read from a few blocks
    // (Mid); the laps between them only close up (Near).
    let laps = ((face.len / 1.05) as i32).min(90);
    g.lod(Lod::Mid, |g| {
        for i in (4..laps).step_by(4) {
            let t = -face.len * 0.5 + face.len * i as f32 / laps as f32;
            face.decal(g, f, s, t, y0 + h * 0.5, 0.0043, 0.06, h, mul(color, 0.6));
        }
        let rails = ((h / 1.8) as i32).clamp(1, 8);
        for i in 1..=rails {
            let y = y0 + h * i as f32 / (rails as f32 + 1.0);
            face.decal(g, f, s, 0.0, y, 0.0039, face.len, 0.04, mul(color, 0.76));
        }
    });
    g.lod(Lod::Near, |g| {
        for i in 1..laps {
            if i % 4 == 0 {
                continue;
            }
            let t = -face.len * 0.5 + face.len * i as f32 / laps as f32;
            face.decal(g, f, s, t, y0 + h * 0.5, 0.0047, 0.035, h, mul(color, 0.72));
        }
    });
}

/// Rust and rain streaks running down a face from `y_top`: `n` of them,
/// each fading from a dark head to the wall's own color (base mesh, in
/// the wall's surface `s`: it reads from afar as weathering does).
#[allow(clippy::too_many_arguments)]
pub fn streaks(g: &mut Geometry, c: &Ctx, face: &Face, y_top: f32, n: i32, s: Surface, color: [f32; 3], rusty: bool, salt: u64) {
    let f = &c.frame;
    if face.len < 2.0 || y_top < 1.5 {
        return;
    }
    let k0 = (face.mid().x * 11.0 + face.mid().y * 5.0).round() as i64 as u64;
    let out = f.dir3(face.out);
    let along = f.dir3(face.tangent);
    let head = if rusty { mix(c.palette.rust_stain, mul(color, 0.5), 0.35) } else { mul(color, 0.6) };
    for i in 0..n.min(24) {
        let a = h01(c, salt, k0.wrapping_add(3 * i as u64));
        let b = h01(c, salt, k0.wrapping_add(3 * i as u64 + 1));
        let t = (a - 0.5) * (face.len - 0.8);
        let w = 0.18 + 0.9 * b;
        let len = (1.2 + 3.5 * h01(c, salt, k0.wrapping_add(3 * i as u64 + 2))).min(y_top - 0.3);
        // Close to the wall (2.1 / 2.9 mm), under the laps (3.9 / 4.7 mm),
        // sheets, bands, sills and plates the styles put farther out.
        let p = face.at(t, 0.0021 + 0.0008 * (i % 2) as f32);
        let center = f.at2(p, y_top - len * 0.5);
        super::plant::streak_decal(g.part(s), center, along, w, len, out, head, color);
    }
}

/// A dark, ragged stain on the ground at lot-local `p`, `r` across, `y`
/// up (keep stains at their own heights).
pub fn oil_stain(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y: f32, salt: u64) {
    if !c.inside_local(p) {
        return;
    }
    let rot = (salt % 628) as f32 * 0.01;
    let blob: Vec<Vec2> = ngon(p.x, p.y, r, 8, rot).into_iter().enumerate().map(|(i, q)| p + (q - p) * (0.6 + 0.4 * (((salt >> (i * 3)) & 7) as f32 / 7.0))).map(|q| clamp_into(&c.lot_poly, q)).collect();
    ground(g, &c.frame, Asphalt, &blob, y, [0.035, 0.034, 0.033]);
}

/// The trim of a shed's gable roof (`kit::gable_roof`, same geometry):
/// translucent roof-light sheets down both slopes every few bays (Mid), a
/// ridge vent cap and turbine ventilators along the ridge (Mid). Nothing on
/// an odd hall (it got a flat roof).
pub fn gable_roof_kit(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, rise: f32, color: [f32; 3], salt: u64) {
    let front = c.front_face(poly);
    let axis = front.out;
    if !super::super::kit::rectangular_enough(poly, axis) || rise < 0.4 {
        return;
    }
    let f = &c.frame;
    let side = Vec2::new(-axis.y, axis.x);
    let center = poly_center(poly);
    let span = |d: Vec2| poly.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min((*p - center).dot(d)), hi.max((*p - center).dot(d))));
    let (s0, s1) = span(side);
    let (a0, a1) = span(axis);
    let half = (a1 - a0) * 0.5;
    let eave = half + 0.4;
    let ridge_at = 0.04 * half;
    // Height of the roof at `a` along the axis from the center line.
    let roof_y = |a: f32| y + rise * ((eave - a.abs()) / (eave - ridge_at)).clamp(0.0, 1.0);
    let len = s1 - s0;
    if len < 4.0 {
        return;
    }
    let at = |s: f32, a: f32, lift: f32| f.at2(center + side * s + axis * a, roof_y(a) + lift);
    let over = |s: f32, a: f32| point_in_polygon(center + side * s + axis * a, poly);
    // The ridge's own ends over the footprint (an odd hall is narrower
    // along its ridge than across its corners).
    let (mut s0, mut s1) = (s0, s1);
    while s1 - s0 > 4.0 && !over(s0 + 0.3, 0.0) {
        s0 += 0.5;
    }
    while s1 - s0 > 4.0 && !over(s1 - 0.3, 0.0) {
        s1 -= 0.5;
    }
    let len = s1 - s0;
    g.lod(Lod::Mid, |g| {
        // Roof lights: a sheet ~1 m wide from just over the eave to short
        // of the ridge, every third or fourth sheet bay.
        let every = 3.0 + 1.2 * (h01(c, salt, 1) * 2.0).floor();
        let n = ((len - 2.0) / every) as i32;
        let dim = 0.86 + 0.14 * h01(c, salt, 2);
        for i in 0..n.min(30) {
            let s = s0 + 1.0 + every * (i as f32 + 0.5);
            for side_sign in [-1.0f32, 1.0] {
                let lo = side_sign * (half - 0.6);
                let hi = side_sign * (ridge_at + 0.7);
                if (lo - hi).abs() < 1.0 || !(over(s - 0.5, lo) && over(s + 0.5, lo) && over(s - 0.5, hi) && over(s + 0.5, hi)) {
                    continue;
                }
                let q = [at(s - 0.5, lo, 0.031), at(s + 0.5, lo, 0.031), at(s + 0.5, hi, 0.031), at(s - 0.5, hi, 0.031)];
                let n3 = (q[1] - q[0]).cross(q[3] - q[0]);
                let up = if n3.y < 0.0 { -n3 } else { n3 };
                // A dirty sheet: one in five gone dark.
                let col = if h01(c, salt, 10 + i as u64) < 0.2 { mul(ROOFLIGHT, 0.55) } else { mul(ROOFLIGHT, dim) };
                g.part(Matte).quad_facing(q, up, rgba(col));
            }
        }
        // The ridge cap / vent along the top.
        let a = at(s0 + 0.3, 0.0, 0.0);
        let b = at(s1 - 0.3, 0.0, 0.0);
        let mid = a.lerp(b, 0.5);
        g.part(Metal).boxed(Vec3::new(mid.x, y + rise + 0.11, mid.z), Vec3::new(a.distance(b), 0.22, 0.7), f.yaw() + side.y.atan2(side.x), rgba(mul(color, 0.8)));
        // Turbine ventilators along the ridge.
        let vents = ((len / 9.0) as i32).clamp(1, 8);
        for i in 0..vents {
            if h01(c, salt, 40 + i as u64) < 0.25 {
                continue;
            }
            let sv = s0 + len * (i as f32 + 0.5) / vents as f32;
            if !over(sv, 0.0) {
                continue;
            }
            let p = at(sv, 0.0, 0.0);
            let w = Vec2::new(p.x, p.z);
            let base = y + rise + 0.2;
            g.part(Metal).cylinder(w, 0.14, 0.14, base, base + 0.35, 8, rgba(GALVANIZED));
            g.part(Metal).cylinder_capped(w, 0.32, 0.26, base + 0.35, base + 0.75, 8, false, true, rgba(mul(GALVANIZED, 0.9)));
        }
    });
}

/// Flat-roof kit for a shed or hall `poly` at `y`: rows of roof-light
/// domes or strips, extract fans, a roof hatch (Mid), and a safety rail
/// around the hatch (Near).
pub fn flat_roof_kit(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, salt: u64) {
    let f = &c.frame;
    let inner = offset_poly(poly, 2.0);
    if inner.len() < 3 || polygon_area(&inner).abs() < 40.0 {
        return;
    }
    let (lo, hi) = bounds(&inner);
    let strips = h01(c, salt, 1) < 0.5;
    g.lod(Lod::Mid, |g| {
        let (du, dv) = if strips { (6.0, 7.0) } else { (5.0, 6.0) };
        let mut v = lo.y + dv * 0.5;
        let mut row = 0;
        while v < hi.y && row < 12 {
            let mut u = lo.x + du * 0.5;
            let mut col = 0;
            while u < hi.x && col < 16 {
                let (hw, hd) = if strips { (0.6, 2.4) } else { (0.75, 0.75) };
                let r = rect(u, v, hw, hd);
                if r.iter().all(|p| point_in_polygon(*p, &inner)) {
                    let k = (row * 16 + col) as u64;
                    let dirty = h01(c, salt, 100 + k) < 0.2;
                    // Upstand and the light.
                    extrude(g, f, Concrete, &offset_poly(&r, -0.12), y, y + 0.28, c.palette.concrete(1));
                    let top = if dirty { mul(ROOFLIGHT, 0.5) } else { ROOFLIGHT };
                    if strips {
                        loft(g, f, Matte, &r, &rect(u, v, 0.12, hd), y + 0.28, y + 0.62, top);
                    } else {
                        loft(g, f, Matte, &r, &rect(u, v, 0.3, 0.3), y + 0.28, y + 0.58, top);
                    }
                }
                u += du;
                col += 1;
            }
            v += dv;
            row += 1;
        }
        // Extract fans in the gaps.
        for i in 0..3u64 {
            let p = Vec2::new(lo.x + (hi.x - lo.x) * h01(c, salt, 200 + i), lo.y + (hi.y - lo.y) * h01(c, salt, 210 + i));
            let p = Vec2::new(p.x, (((p.y - lo.y) / dv).floor() + 1.0) * dv + lo.y - 0.0);
            if point_in_polygon(p, &inner) && distance_to_boundary(p, &inner) > 0.8 {
                let w = f.to_world(p.x, p.y);
                g.part(Metal).cylinder(w, 0.5, 0.5, y, y + 0.7, 10, rgba(GALVANIZED));
                g.part(Metal).cylinder_capped(w, 0.62, 0.62, y + 0.85, y + 0.95, 10, true, true, rgba(mul(GALVANIZED, 0.8)));
                for a in 0..3 {
                    let ang = a as f32 * 2.09;
                    let q = w + Vec2::new(ang.cos(), ang.sin()) * 0.48;
                    g.part(Matte).boxed(Vec3::new(q.x, y + 0.78, q.y), Vec3::new(0.04, 0.16, 0.04), 0.0, rgba(CHARCOAL));
                }
            }
        }
    });
}

/// A vertical ladder up the side of a round tank at lot-local `p` (radius
/// `r`, from `y0` to `y1`), on the side facing `dir`, with a safety cage
/// above 2.4 m and a hand rail around the top. Stiles and the top rail
/// Mid; rungs and cage hoops Near.
#[allow(clippy::too_many_arguments)]
pub fn tank_ladder(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y0: f32, y1: f32, dir: Vec2, color: [f32; 3]) {
    let f = &c.frame;
    let dir = dir.normalize_or_zero();
    if dir == Vec2::ZERO || y1 - y0 < 2.0 {
        return;
    }
    let side = Vec2::new(-dir.y, dir.x);
    let foot = p + dir * (r + 0.2);
    // The cage stands 0.9 m out from the shell: keep it on the lot.
    if !c.inside_local(foot + dir * 0.8) || distance_to_boundary(foot + dir * 0.8, &c.lot_poly) < 0.2 {
        return;
    }
    let w = |q: Vec2, y: f32| f.at2(q, y);
    let (s, color) = outdoor_steel(c, color);
    let s = if s == Rust { Rust } else { Matte };
    let wc = f.to_world(p.x, p.y);
    g.lod(Lod::Mid, |g| {
        for k in [-0.23f32, 0.23] {
            g.part(s).beam(w(foot + side * k, y0), w(foot + side * k, y1 + 1.0), 0.05, rgba(color));
        }
        // The hand rail and knee rail around the top, on posts.
        for (yy, th) in [(y1 + 1.05, 0.05f32), (y1 + 0.55, 0.035)] {
            g.part(Matte).cylinder_capped(wc, r + 0.02, r + 0.02, yy - th, yy, 14, false, false, rgba(color));
        }
        for i in 0..7 {
            let a = i as f32 * std::f32::consts::TAU / 7.0;
            let q = p + Vec2::new(a.cos(), a.sin()) * (r - 0.02);
            g.part(Matte).beam(w(q, y1 + 0.15), w(q, y1 + 1.05), 0.04, rgba(color));
        }
    });
    g.lod(Lod::Near, |g| {
        let rungs = (((y1 - y0) / 0.3) as i32).min(60);
        for i in 0..rungs {
            let y = y0 + 0.25 + i as f32 * 0.3;
            g.part(s).beam(w(foot - side * 0.23, y), w(foot + side * 0.23, y), 0.03, rgba(color));
        }
        // Cage hoops every 0.9 m from 2.4 m, with three straps up them.
        let out = foot + dir * 0.7;
        let hoop = |y: f32| [foot - side * 0.36, foot - side * 0.36 + dir * 0.5, out, foot + side * 0.36 + dir * 0.5, foot + side * 0.36].map(|q| w(q, y));
        let mut y = y0 + 2.4;
        while y < y1 + 0.9 {
            let h = hoop(y);
            for k in 0..4 {
                g.part(s).beam(h[k], h[k + 1], 0.035, rgba(color));
            }
            y += 0.9;
        }
        let top = y - 0.9;
        if top > y0 + 2.4 {
            for k in [1usize, 2, 3] {
                g.part(s).beam(hoop(y0 + 2.4)[k], hoop(top)[k], 0.03, rgba(color));
            }
        }
    });
}

/// A pipe rack from lot-local `a` to `b`: the `pipes` lines at `y` in the
/// base mesh (a plant's process lines read from afar), the steel portal
/// frames every ~6 m that carry them (Mid). With no room for a frame the
/// lines still run over the part of `a`..`b` on the lot.
#[allow(clippy::too_many_arguments)]
pub fn pipe_rack(g: &mut Geometry, c: &Ctx, a: Vec2, b: Vec2, y: f32, pipes: &[(f32, [f32; 3])], steel: [f32; 3]) {
    let f = &c.frame;
    let len = a.distance(b);
    if len < 3.0 || pipes.is_empty() {
        return;
    }
    let dir = (b - a) / len;
    let side = Vec2::new(-dir.y, dir.x);
    let width = pipes.iter().map(|(r, _)| r * 2.0 + 0.25).sum::<f32>().max(1.2);
    let frames = ((len / 6.0).ceil() as i32).max(1);
    let stands = |i: i32| {
        let p = a + dir * (len * i as f32 / frames as f32);
        c.inside_local(p - side * (width * 0.5 + 0.1)) && c.inside_local(p + side * (width * 0.5 + 0.1))
    };
    let lines = |g: &mut Geometry, a: Vec2, b: Vec2| {
        let mut off = -width * 0.5;
        for (r, col) in pipes {
            let o = off + r + 0.125;
            off += r * 2.0 + 0.25;
            g.part(Metal).tube(f.at2(a + side * o, y + r), f.at2(b + side * o, y + r), *r, 8, rgba(*col));
        }
    };
    // With no room for two frames, the lines alone over the stretch of
    // `a`..`b` that lies on the lot.
    let bare = |g: &mut Geometry| {
        let on = |t: f32| {
            let p = a + dir * t;
            c.inside_local(p - side * (width * 0.5)) && c.inside_local(p + side * (width * 0.5))
        };
        let steps = (len / 0.5) as i32;
        let t0 = (0..=steps).map(|i| i as f32 * 0.5).find(|t| on(*t));
        let t1 = (0..=steps).rev().map(|i| i as f32 * 0.5).find(|t| on(*t));
        if let (Some(t0), Some(t1)) = (t0, t1) {
            if t1 - t0 > 1.0 {
                lines(g, a + dir * t0, a + dir * t1);
            }
        }
    };
    let first = (0..=frames).find(|i| stands(*i));
    let last = (0..=frames).rev().find(|i| stands(*i));
    let (Some(first), Some(last)) = (first, last) else {
        bare(g);
        return;
    };
    if last == first {
        bare(g);
        return;
    }
    let (a, b) = (a + dir * (len * first as f32 / frames as f32), a + dir * (len * last as f32 / frames as f32));
    let (len, frames) = (a.distance(b), last - first);
    lines(g, a, b);
    g.lod(Lod::Mid, |g| {
        for i in 0..=frames {
            let p = a + dir * (len * i as f32 / frames as f32);
            let l = p - side * (width * 0.5 + 0.1);
            let r = p + side * (width * 0.5 + 0.1);
            if !(c.inside_local(l) && c.inside_local(r)) {
                continue;
            }
            for q in [l, r] {
                g.part(Metal).beam(f.at2(q, 0.0), f.at2(q, y + 0.15), 0.22, rgba(steel));
            }
            g.part(Metal).beam(f.at2(l, y - 0.12), f.at2(r, y - 0.12), 0.24, rgba(steel));
        }
    });
}

/// A gatehouse at lot-local `p`, its window toward the road, with
/// a barrier arm across `arm` meters of the drive beside it: a block on a
/// plinth, a glazed band lit at night, a flat roof with an overhang, a
/// door; the arm striped red and white on its pedestal (Mid).
pub fn gatehouse(g: &mut Geometry, c: &Ctx, p: Vec2, arm: f32, wall: [f32; 3]) {
    let f = &c.frame;
    let house = rect(p.x, p.y, 1.5, 1.2);
    if !poly_inside(c, &house) {
        return;
    }
    extrude(g, f, Concrete, &house, 0.0, 0.3, c.palette.concrete(0));
    extrude(g, f, Panel, &offset_poly(&house, 0.05), 0.3, 2.9, wall);
    extrude(g, f, Metal, &offset_poly(&house, -0.3), 2.9, 3.1, mul(wall, 0.7));
    // The window band toward the road and down one side, lit inside.
    let hf = c.front_face(&house);
    // A night glow, not a window light: a yard's hut is no storey of the
    // building (the yard styles count none).
    let from = g.get(Glow).colors.len();
    hf.decal(g, f, Glow, 0.0, 1.85, 0.021, 2.4, 1.0, [1.3, 1.15, 0.85]);
    mark_glow(g, from, NIGHT_MARK);
    g.lod(Lod::Mid, |g| {
        hf.decal(g, f, Matte, 0.0, 1.85, 0.034, 2.6, 0.08, CHARCOAL);
        hf.decal(g, f, Matte, 0.0, 1.3, 0.047, 2.7, 0.1, mul(wall, 0.6));
        for k in [-0.6f32, 0.6] {
            hf.decal(g, f, Matte, k, 1.85, 0.043, 0.06, 1.05, CHARCOAL);
        }
    });
    // The barrier: its pedestal beside the house, the arm across the drive.
    let ped = hf.at(1.9, -0.4);
    if arm > 1.5 && c.inside_local(ped) && c.inside_local(hf.at(2.2 + arm, -0.4)) && distance_to_boundary(hf.at(2.2 + arm, -0.4), &c.lot_poly) > 0.3 {
        f.bx(g, Metal, ped.x, 0.55, ped.y, Vec3::new(0.35, 1.1, 0.35), [0.85, 0.85, 0.82]);
        g.lod(Lod::Mid, |g| {
            let n = ((arm / 0.6) as i32).max(2);
            for i in 0..n {
                let t0 = 1.9 + 0.2 + arm * i as f32 / n as f32;
                let t1 = 1.9 + 0.2 + arm * (i + 1) as f32 / n as f32;
                let a3 = f.at2(hf.at(t0, -0.4), 1.0);
                let b3 = f.at2(hf.at(t1, -0.4), 1.0);
                let col = if i % 2 == 0 { [0.75, 0.08, 0.06] } else { [0.88, 0.88, 0.85] };
                g.part(Matte).beam(a3, b3, 0.09, rgba(col));
            }
        });
    }
}

/// Wall services on a face at `t`: a meter cabinet, a conduit run up to a
/// junction box and a bulkhead lamp (Near), the lamp's glow (base).
pub fn fixture_services(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y_top: f32, salt: u64) {
    let f = &c.frame;
    let k = (t * 10.0).round() as i64 as u64;
    face.bx(g, f, Glow, t + 0.9, (y_top - 0.6).min(4.2), 0.1, Vec3::new(0.26, 0.14, 0.12), c.palette.street_lamp);
    g.lod(Lod::Near, |g| {
        let gray = mul(GALVANIZED, 0.75 + 0.2 * h01(c, salt, k));
        face.bx(g, f, Metal, t, 1.2, 0.15, Vec3::new(0.7, 0.9, 0.3), gray);
        face.decal(g, f, Matte, t, 1.2, 0.302, 0.62, 0.02, mul(gray, 0.5));
        let top = (y_top - 0.8).max(2.4);
        let a = f.at2(face.at(t + 0.2, 0.06), 1.65);
        let b = f.at2(face.at(t + 0.2, 0.06), top);
        g.part(Matte).beam(a, b, 0.05, rgba(mul(GALVANIZED, 0.7)));
        face.bx(g, f, Metal, t + 0.2, top + 0.12, 0.08, Vec3::new(0.24, 0.24, 0.12), gray);
    });
}

/// The dress of a vertical storage tank already drawn (`tank_vertical`) at
/// lot-local `p`, radius `r`, `h` tall: a ring foundation, shell course
/// seams (Near), a wind girder under the top (Mid), rust and rain runs
/// down the shell (base), and the way up: a spiral stair around a big tank
/// (Mid) or a caged ladder on a small one, a hand rail around the roof, a
/// valve and pipe stub at the foot (Near). `facing` is the side the way up
/// starts (toward the yard's road). Returns the height of the roof's top.
#[allow(clippy::too_many_arguments)]
pub fn tank_dress(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, h: f32, s: Surface, color: [f32; 3], facing: Vec2, salt: u64) -> f32 {
    let f = &c.frame;
    let w = f.to_world(p.x, p.y);
    let k = ((p.x * 10.0).round() as i64 as u64).wrapping_mul(31) ^ (p.y * 10.0).round() as i64 as u64;
    // The ring foundation, a hand's width proud of the shell.
    g.part(Concrete).cylinder_capped(w, r + 0.35, r + 0.35, 0.0, 0.22, 14, false, true, rgba(c.palette.concrete(0)));
    tank_dress_runs(g, c, p, r, h, s, color, salt ^ k);
    // [r41-industry] The roof, which tells a tank from a few blocks: most
    // carry a low cone roof in the shell's paint over the dark rim (base,
    // silhouette); the rest are floating-roof tanks, open at the top, with
    // a product band painted around the shell under the rim (base).
    let cone = h01(c, salt ^ k, 7) < 0.6;
    if cone {
        let a = MeshData::ngon(w, r * 0.99, 14, 0.0, h + 0.95);
        let b = MeshData::ngon(w, r * 0.1, 14, 0.0, h + 1.0 + r * 0.2);
        g.part(s).frustum_capped(&a, &b, false, true, rgba(mul(color, 0.93)));
        // The roof's center vent.
        g.part(Metal).cylinder_capped(w, r * 0.1, r * 0.1, h + 1.0 + r * 0.2, h + 1.5 + r * 0.2, 8, false, true, rgba(mul(color, 0.7)));
    } else {
        let band = [[0.12, 0.32, 0.2], [0.62, 0.12, 0.08], [0.1, 0.22, 0.45], [0.78, 0.6, 0.08]];
        let col = band[((h01(c, salt ^ k, 8) * 4.0) as usize).min(3)];
        g.part(Matte).cylinder_capped(w, r + 0.03, r + 0.03, h - 2.3, h - 1.3, 14, false, false, rgba(mix(col, color, 0.15 * c.wear)));
    }
    g.lod(Lod::Mid, |g| {
        // The wind girder under the top.
        g.part(Matte).cylinder_capped(w, r + 0.14, r + 0.14, h - 0.9, h - 0.76, 14, false, false, rgba(mul(color, 0.7)));
    });
    g.lod(Lod::Near, |g| {
        // Shell course seams every ~2.4 m.
        let mut y = 2.4;
        while y < h - 1.0 {
            g.part(Matte).cylinder_capped(w, r + 0.006, r + 0.006, y - 0.02, y + 0.02, 14, false, false, rgba(mul(color, 0.75)));
            y += 2.4;
        }
        // A valve on a pipe stub at the foot, on the yard side.
        let d = facing.normalize_or_zero();
        if d != Vec2::ZERO {
            let side = Vec2::new(-d.y, d.x);
            let a = p + (d * 0.6 + side * 0.75).normalize() * r;
            let b = a + d * 1.1;
            if c.inside_local(b) {
                g.part(Metal).tube(f.at2(a, 0.7), f.at2(b, 0.7), 0.16, 8, rgba(mul(GALVANIZED, 0.8)));
                g.part(Matte).cylinder(f.to_world(b.x, b.y), 0.22, 0.22, 0.55, 0.85, 8, rgba([0.62, 0.1, 0.08]));
                g.part(Matte).cylinder(f.to_world(b.x, b.y), 0.05, 0.05, 0.85, 1.25, 6, rgba(CHARCOAL));
                g.part(Matte).cylinder(f.to_world(b.x, b.y), 0.25, 0.25, 1.25, 1.29, 8, rgba([0.62, 0.1, 0.08]));
            }
        }
    });
    // Galvanized steel, gone dull: the safety yellow is for the cages only.
    let steel = mix(GALVANIZED, CHARCOAL, 0.3);
    if r >= 3.0 && h >= 5.0 {
        spiral_stair(g, c, p, r, h, facing.y.atan2(facing.x) - 0.6, steel);
    } else {
        tank_ladder(g, c, p, r, 0.0, h, facing, steel);
    }
    // The top of what stands on the tank (for a light over it).
    if cone { h + 1.5 + r * 0.2 } else { h + 1.0 }
}

/// A stair winding up the outside of a round tank from the ground to its
/// roof, starting at angle `a0` (lot-local, radians) and climbing at about
/// 40 degrees: stringer and treads as one sloped slab a segment, an outer
/// hand rail on posts (Mid), and a rail around the roof (Mid).
pub fn spiral_stair(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, h: f32, a0: f32, color: [f32; 3]) {
    let f = &c.frame;
    let run = h / 0.84; // tan 40 degrees
    let sweep = (run / (r + 0.45)).min(std::f32::consts::PI * 1.6);
    let segs = ((sweep / 0.35).ceil() as i32).clamp(3, 16);
    let at = |i: i32, out: f32| -> (Vec2, f32) {
        let k = i as f32 / segs as f32;
        let a = a0 + sweep * k;
        (p + Vec2::new(a.cos(), a.sin()) * (r + out), h * k)
    };
    // Is every foot of the stair on the lot?
    if !(0..=segs).all(|i| c.inside_local(at(i, 1.0).0)) {
        return;
    }
    let wc = f.to_world(p.x, p.y);
    g.lod(Lod::Mid, |g| {
        for i in 0..segs {
            let (a, ya) = at(i, 0.45);
            let (b, yb) = at(i + 1, 0.45);
            g.part(Matte).slab(f.at2(a, ya + 0.05), f.at2(b, yb + 0.05), 0.8, 0.12, rgba(mul(color, 0.8)));
            let (ra, _) = at(i, 0.85);
            let (rb, _) = at(i + 1, 0.85);
            g.part(Matte).beam(f.at2(ra, ya + 1.0), f.at2(rb, yb + 1.0), 0.05, rgba(color));
            g.part(Matte).beam(f.at2(ra, ya), f.at2(ra, ya + 1.0), 0.045, rgba(color));
        }
        let (top, _) = at(segs, 0.85);
        g.part(Matte).beam(f.at2(top, h), f.at2(top, h + 1.0), 0.045, rgba(color));
        // The roof rail: an open ring (a capped one would paint the roof).
        g.part(Matte).cylinder_capped(wc, r - 0.05, r - 0.05, h + 1.0, h + 1.05, 14, false, false, rgba(color));
        for i in 0..7 {
            let a = i as f32 * std::f32::consts::TAU / 7.0;
            let q = p + Vec2::new(a.cos(), a.sin()) * (r - 0.05);
            g.part(Matte).beam(f.at2(q, h + 0.15), f.at2(q, h + 1.05), 0.04, rgba(color));
        }
    });
}

/// Rain and rust runs down a round tank or silo's shell (base mesh, in its
/// surface `s`): narrow, so flat quads sit on the curve, each a hair
/// further out than the last.
#[allow(clippy::too_many_arguments)]
pub fn tank_dress_runs(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, h: f32, s: Surface, color: [f32; 3], salt: u64) {
    let f = &c.frame;
    let k = 0u64;
    let runs = 3 + (h01(c, salt, k) * 5.0) as i32;
    for i in 0..runs {
        let a = h01(c, salt, k.wrapping_add(1 + i as u64)) * std::f32::consts::TAU;
        let d = Vec2::new(a.cos(), a.sin());
        let dw = f.dir3(d);
        let along = f.dir3(Vec2::new(-d.y, d.x));
        let len = (h * (0.25 + 0.5 * h01(c, salt, k.wrapping_add(20 + i as u64)))).min(h - 0.2);
        let q = p + d * (r + 0.012 + 0.002 * (i % 5) as f32);
        let center = f.at2(q, h - len * 0.5);
        let head = mix(c.palette.rust_stain, mul(color, 0.55), if s == Rust { 0.5 } else { 0.2 });
        super::plant::streak_decal(g.part(s), center, along, 0.22 + 0.25 * h01(c, salt, k.wrapping_add(40 + i as u64)), len, dw, head, color);
    }
}

/// [r41-industry] A cluster of `n` 200-liter drums at lot-local `p` (oil,
/// solvent, waste), each a hashed paint with a rusty rim, one in four on
/// its side (Near: they are street grain).
pub fn drums(g: &mut Geometry, c: &Ctx, p: Vec2, n: i32, salt: u64) {
    const PAINT: [[f32; 3]; 5] = [[0.12, 0.22, 0.45], [0.55, 0.1, 0.08], [0.1, 0.3, 0.14], [0.6, 0.45, 0.08], [0.18, 0.18, 0.2]];
    let f = &c.frame;
    g.lod(Lod::Near, |g| {
        for i in 0..n.min(8) {
            let a = i as f32 * 2.4;
            let q = p + Vec2::new(a.cos(), a.sin()) * if i == 0 { 0.0 } else { 0.62 };
            if !c.inside_local(q) {
                continue;
            }
            let col = mix(PAINT[((h01(c, salt, i as u64) * 5.0) as usize).min(4)], c.palette.rust, 0.25 * c.wear);
            let w = f.to_world(q.x, q.y);
            if h01(c, salt, 20 + i as u64) < 0.25 && i > 0 {
                g.part(Metal).boxed(Vec3::new(w.x, 0.3, w.y), Vec3::new(0.88, 0.58, 0.58), f.yaw() + a, rgba(col));
            } else {
                g.part(Metal).cylinder_capped(w, 0.29, 0.29, 0.0, 0.88, 10, false, true, rgba(col));
                g.part(Rust).cylinder(w, 0.3, 0.3, 0.84, 0.9, 10, rgba(mul(c.palette.rust, 0.8)));
            }
        }
    });
}

/// [r41-industry] An eaves gutter along `face` at height `y` (the roof
/// edge): the kit's gutter (`kit::gutter_box`, Mid), recorded in
/// `Geometry::gutters` so `footing`'s downpipes plan the pipes down the
/// wall under it (swan necks, brackets and shoes, as every family's); the
/// hangers (Near). The gutter stands just off the wall.
pub fn eaves_gutter(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, color: [f32; 3]) {
    if face.len < 2.0 || y < 1.5 || c.reach_out(face) < 0.15 {
        return;
    }
    let f = &c.frame;
    let o3 = f.dir3(face.out);
    g.lod(Lod::Mid, |g| {
        let p = |u: f32, yy: f32, d: f32| f.at2(face.a + face.tangent * u + face.out * d, yy);
        crate::buildings::kit::gutter_box(g, &p, o3, 0.0, face.len, 0.03, 0.18, y - 0.14, y - 0.01, color);
    });
    g.lod(Lod::Near, |g| {
        let n = ((face.len / 1.2) as i32).min(40);
        for i in 0..=n {
            let t = -face.len * 0.5 + face.len * i as f32 / n.max(1) as f32;
            face.bx(g, f, Matte, t, y - 0.16, 0.06, Vec3::new(0.03, 0.03, 0.12), CHARCOAL);
        }
    });
}

/// [r41-industry] A power transformer at lot-local `p` (the long side
/// along u): its tank and bushing post (base), the radiator banks down one
/// side and the conservator drum on top (Mid), porcelain sheds up the
/// bushing and an oil stain under it (Near / base). `color` is the paint.
pub fn transformer(g: &mut Geometry, c: &Ctx, p: Vec2, color: [f32; 3], salt: u64) {
    let f = &c.frame;
    f.bx(g, Metal, p.x, 1.2, p.y, Vec3::new(1.6, 2.4, 1.2), color);
    f.bx(g, Matte, p.x, 3.3, p.y, Vec3::new(0.15, 1.8, 0.15), [0.45, 0.45, 0.42]);
    oil_stain(g, c, p + Vec2::new(0.0, -0.9), 0.8, 0.07 + 0.0013 * (salt % 3) as f32, salt);
    g.lod(Lod::Mid, |g| {
        for i in 0..5 {
            f.bx(g, Metal, p.x - 0.6 + i as f32 * 0.3, 1.2, p.y + 0.82, Vec3::new(0.06, 1.9, 0.45), mul(color, 0.9));
        }
        let a = f.to_world(p.x - 0.75, p.y - 0.2);
        let b = f.to_world(p.x + 0.05, p.y - 0.2);
        g.part(Metal).tube(Vec3::new(a.x, 2.75, a.y), Vec3::new(b.x, 2.75, b.y), 0.26, 10, rgba(color));
        f.bx(g, Metal, p.x - 0.35, 2.5, p.y - 0.2, Vec3::new(0.08, 0.25, 0.08), mul(color, 0.8));
    });
    g.lod(Lod::Near, |g| {
        let w = f.to_world(p.x, p.y);
        for i in 0..5 {
            let y = 2.65 + i as f32 * 0.3;
            g.part(Matte).cylinder_capped(w, 0.2, 0.2, y, y + 0.06, 8, true, true, rgba([0.52, 0.32, 0.2]));
        }
    });
}

/// Windsock orange.
pub const WINDSOCK: [f32; 3] = [0.95, 0.35, 0.05];

/// A windsock on a mast at lot-local `p`, standing on `y`, `h` tall, the
/// sock `len` long streaming toward +u: the mast and its red obstruction
/// light at the top in the base mesh (the light must never hang in the
/// air), the sock in `Lod::Mid`.
#[allow(clippy::too_many_arguments)]
pub fn windsock(g: &mut Geometry, f: &Frame, pal: &Palette, p: Vec2, y: f32, h: f32, len: f32, mast: [f32; 3]) {
    f.bx(g, Metal, p.x, y + h * 0.5, p.y, Vec3::new(0.08, h, 0.08), mast);
    aviation_light_local(g, f, pal, p.x, y + h + 0.1, p.y, 0.14);
    g.lod(Lod::Mid, |g| {
        f.bx(g, Tarp, p.x + len * 0.5 + 0.05, y + h - 0.25, p.y, Vec3::new(len, 0.3, 0.3), WINDSOCK);
    });
}

/// [r41-industry] A works building that reads as built, not as a box,
/// from a few blocks: `poly` raised `floors` storeys of `fh` in `wall`
/// (its course lines, panels or boards and patches, `wall_dress`), a
/// parapet with its coping, rows of deep windows (`dressed_window_grid`, Mid
/// reveals and sills) on the long faces, a steel door on the face that
/// looks at the road, wall services on the end beside it, rain runs (on a
/// worn wall) and the roof kit on a big enough roof. The
/// pump houses, control rooms, site offices, inverter and switch houses of
/// the yards and plants. Returns the roof height. `salt` keys its picks.
#[allow(clippy::too_many_arguments)]
pub fn works_hut(g: &mut Geometry, c: &Ctx, poly: &[Vec2], floors: i32, fh: f32, wall: WallMat, color: [f32; 3], look: &WinLook, salt: u64) -> f32 {
    let f = &c.frame;
    let floors = floors.max(1);
    let h = floors as f32 * fh + 0.4;
    if poly.len() < 3 {
        return 0.0;
    }
    extrude(g, f, wall.surface(), poly, 0.0, h, color);
    parapet(g, c, poly, h, 0.45, 0.18, wall.surface(), mul(color, 0.9));
    dress_block(g, c, poly, 0.0, h, fh, wall, color, salt);
    let faces = c.faces(poly);
    let fi = c.front_face_index(poly).unwrap_or(0);
    let front = faces[fi];
    // The door: on the front's right end when it is long enough, else the
    // middle of the front and no windows there.
    let door_t = if front.len > 6.0 { front.len * 0.5 - 1.4 } else { 0.0 };
    for (i, face) in faces.iter().enumerate() {
        if face.len < 2.6 {
            continue;
        }
        if i == fi {
            // Windows on the part of the front the door leaves free.
            let free = if front.len > 6.0 { front.len - 2.8 } else { 0.0 };
            if free > 2.4 {
                let sub = Face::new(face.a, face.a + face.tangent * free, face.out);
                dressed_window_grid(g, c, &sub, 0.0, floors, fh, 2.6, 1.3, 1.35, 0.95, look, 0.0, salt ^ 0x51);
            }
        } else if face.len > 4.0 && (i + fi) % 2 == 0 {
            dressed_window_grid(g, c, face, 0.0, floors, fh, 3.0, 1.3, 1.35, 0.95, look, 0.04 * c.wear, salt ^ (0x52 + i as u64));
        }
    }
    service_door(g, c, &front, door_t, mul(color, 0.6), salt ^ 0x53);
    // The meter cabinet and conduit on the windowless end next to the front.
    let end = faces[(fi + 1) % faces.len()];
    if end.len > 2.6 {
        fixture_services(g, c, &end, 0.0, h - 0.3, salt ^ 0x54);
    }
    flat_roof_kit(g, c, poly, h, salt ^ 0x56);
    h
}

/// [r41-industry] The skirt and the light of a clad waste or works shed,
/// on one face (not the open front): a precast concrete push wall 2.5 m
/// high standing 14 cm proud of the sheet (base: the change of material
/// reads from a few blocks), its panels and joints on its face
/// (`wall_dress`), broken where `gaps` (spans of `t`: doors, meters) need
/// the sheet; and a band of translucent sheets under the eaves at
/// `y_light` in its frame (`ribbon_frame`, Mid). `i` is the face's index
/// (it staggers the wall tops so two faces' never share a plane).
#[allow(clippy::too_many_arguments)]
pub fn shed_skirt(g: &mut Geometry, c: &Ctx, face: &Face, i: usize, y_light: f32, gaps: &[(f32, f32)], frame: [f32; 3], salt: u64) {
    let f = &c.frame;
    if face.len < 4.0 {
        return;
    }
    let wh = 2.5 + 0.006 * (i % 2) as f32;
    let col = mul(c.palette.concrete(1), 0.82);
    // The spans of the wall: the face (with 14 cm past each corner) less
    // the gaps.
    let mut spans: Vec<(f32, f32)> = vec![(-face.len * 0.5 - 0.14, face.len * 0.5 + 0.14)];
    for &(a, b) in gaps {
        spans = spans
            .into_iter()
            .flat_map(|(s0, s1)| {
                if b <= s0 || a >= s1 {
                    vec![(s0, s1)]
                } else {
                    [(s0, a), (b, s1)].into_iter().filter(|(x, y)| y > x).collect()
                }
            })
            .collect();
    }
    let skin = Face::new(face.a + face.out * 0.14, face.b + face.out * 0.14, face.out);
    for (s0, s1) in spans {
        let (t, w) = ((s0 + s1) * 0.5, s1 - s0);
        if w < 0.4 {
            continue;
        }
        face.bx(g, f, Concrete, t, wh * 0.5, 0.07, Vec3::new(w, wh, 0.14), col);
        // A sub-face over this span for the panel dress.
        let a = skin.at(s0.max(-face.len * 0.5), 0.0);
        let b = skin.at(s1.min(face.len * 0.5), 0.0);
        if a.distance(b) > 2.0 {
            wall_dress(g, c, &Face::new(a, b, face.out), 0.0, wh, wh, WallMat::Concrete, col, salt ^ ((t * 10.0).round() as i64 as u64));
        }
    }
    // The light band: milky sheets over the ribs, in a frame.
    if y_light > wh + 1.0 {
        face.decal(g, f, Panel, 0.0, y_light, 0.105, face.len * 0.9, 0.9, mul(ROOFLIGHT, 0.85));
        ribbon_frame(g, c, face, y_light, face.len * 0.9, 0.9, frame);
    }
}
