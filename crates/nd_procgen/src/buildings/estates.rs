//! [land] Homes by class and density, and the forms bought and merged plots
//! are built in: one-storey shacks, trailer parks and huts for the poor
//! where the city is quiet; suburbs of ordinary houses for the middle
//! class; McMansions (two plots, one house, a pool); billionaires'
//! mansions with grounds and a garden; mega hotels (valet, roof pool,
//! sky-bridges) and museums grown out of galleries.
//!
//! All lot-local: `u` along the frontage, `v` inward from the street (the
//! front is at negative `v`).

use super::kit::*;
use super::parts::*;
use super::Ctx;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::zoning::point_in_polygon;
use nd_sim::Tier;
use rand::Rng;

const LAWN: [f32; 3] = [0.16, 0.30, 0.10];
const LAWN_RICH: [f32; 3] = [0.12, 0.34, 0.09];
const GRAVEL: [f32; 3] = [0.42, 0.40, 0.36];
const WHITE: [f32; 3] = [0.86, 0.85, 0.82];
const CREAM: [f32; 3] = [0.82, 0.76, 0.64];

/// The ridge of a rectangle's gable roof, as a quad of the same vertex
/// order (for `loft`): along its longer side, a hand's width thick.
fn ridge(r: &[Vec2]) -> Vec<Vec2> {
    if r.len() != 4 {
        return r.to_vec();
    }
    let (p0, p1, p2, p3) = (r[0], r[1], r[2], r[3]);
    if p0.distance(p1) >= p1.distance(p2) {
        let (a, b) = (p0.lerp(p3, 0.5), p1.lerp(p2, 0.5));
        let e = (p3 - p0).normalize_or_zero() * 0.06;
        vec![a - e, b - e, b + e, a + e]
    } else {
        let (a, b) = (p0.lerp(p1, 0.5), p3.lerp(p2, 0.5));
        let e = (p1 - p0).normalize_or_zero() * 0.06;
        vec![a - e, a + e, b + e, b - e]
    }
}

/// [r36-houses] A house's look (`kit::HouseLook`).
type Look = HouseLook;

/// Siding colours (painted clapboard): white, pale grey, blue-grey, sage,
/// butter, slate, cream.
const SIDING: [[f32; 3]; 7] = [[0.84, 0.84, 0.81], [0.66, 0.67, 0.66], [0.50, 0.56, 0.62], [0.58, 0.63, 0.52], [0.84, 0.76, 0.50], [0.34, 0.37, 0.40], [0.80, 0.75, 0.62]];
/// Asphalt shingles: grey, charcoal, brown, weathered, green-grey;
/// [r41-homes] (sixth pass) and a red-brown and a blue-gray (the roofs are
/// most of what a street of houses shows from a few blocks).
const SHINGLES: [[f32; 3]; 7] = [[0.33, 0.33, 0.34], [0.19, 0.19, 0.20], [0.31, 0.24, 0.19], [0.40, 0.37, 0.33], [0.26, 0.30, 0.28], [0.36, 0.2, 0.16], [0.24, 0.27, 0.33]];
/// Shutters: black, forest, navy, charcoal, burgundy, slate blue.
const SHUTTERS: [[f32; 3]; 6] = [[0.07, 0.07, 0.08], [0.09, 0.19, 0.12], [0.09, 0.12, 0.24], [0.20, 0.21, 0.22], [0.24, 0.07, 0.08], [0.20, 0.26, 0.32]];
/// Front doors: red, teal, oak, black, white, mustard.
const DOORS: [[f32; 3]; 6] = [[0.50, 0.10, 0.09], [0.12, 0.34, 0.36], [0.40, 0.26, 0.15], [0.07, 0.07, 0.08], [0.84, 0.83, 0.80], [0.70, 0.52, 0.16]];

/// A suburb house's look by tier and a hash `h` (one per house: no draws
/// from the building's stream, so the layout keeps its own).
pub(super) fn suburb_look(c: &Ctx, h: u64) -> Look {
    let pal = c.palette;
    let u = |shift: u32| ((h >> shift) & 0xFFFF) as f32 / 65_536.0;
    let pick_of = |v: &[[f32; 3]], shift: u32| if v.is_empty() { [0.6, 0.6, 0.58] } else { v[((h >> shift) as usize) % v.len()] };
    let fade = |col: [f32; 3]| mix(col, [0.55, 0.55, 0.53], 0.3 * c.wear);
    let wall = match c.tier {
        Tier::Low => if u(0) < 0.6 { (Siding, fade(mul(pick_of(&SIDING, 3), 0.92))) } else { (Stucco, fade(mul(pick_of(&pal.plaster, 5), 0.85))) },
        Tier::Mid => {
            if u(0) < 0.4 { (Siding, fade(pick_of(&SIDING, 3))) } else if u(0) < 0.7 { (Brick, pick_of(&pal.brick, 7)) } else { (Stucco, fade(pick_of(&pal.plaster, 5))) }
        }
        Tier::High => if u(0) < 0.45 { (Siding, pick_of(&SIDING, 3)) } else { (Stucco, mix(pick_of(&pal.plaster, 5), WHITE, 0.4)) },
    };
    let roof = (Shingles, mul(pick_of(&SHINGLES, 11), 1.0 - 0.15 * c.wear));
    let trim = if wall.0 == Siding && wall.1[0] > 0.8 { mul(WHITE, 0.93) } else { fade(WHITE) };
    // [r41-homes] (fifth pass) The house's own shade of its paint, and its
    // own trim.
    let (wall_c, trim) = house_coat(h.rotate_left(17) ^ 0xC0A7, wall, trim);
    let wall = (wall.0, wall_c);
    let accent = fade(pick_of(&SHUTTERS, 13));
    let muntins = match c.tier {
        Tier::Low => if u(16) < 0.7 { Muntins::None } else { Muntins::Cross },
        _ => if u(16) < 0.5 { Muntins::Sash } else if u(16) < 0.75 { Muntins::Upper } else { Muntins::Cross },
    };
    let shutters = (c.tier != Tier::Low && wall.0 != Brick && u(20) < 0.5).then_some(accent);
    // [r36-houses fix 2] The grit: a Low-tier street boards up about one
    // window in ten (as the suburb did before the kit).
    let boarded = if c.tier == Tier::Low { 0.1 } else { 0.0 };
    let gl = Glazing { trim, muntins, shutters, head: wall.0 == Siding, boarded };
    let door_col = if u(24) < 0.4 { accent } else { fade(pick_of(&DOORS, 17)) };
    let door = DoorLook { door: door_col, trim, glazed: u(28) < 0.4, surround: c.tier == Tier::High || u(28) > 0.85 };
    let pr = u(32);
    let porch = match c.tier {
        Tier::Low => (pr < 0.55).then_some(PorchKind::Hood),
        Tier::Mid => Some(if pr < 0.4 { PorchKind::Gabled } else if pr < 0.7 { PorchKind::Veranda } else { PorchKind::Hood }),
        Tier::High => Some(if pr < 0.3 { PorchKind::Portico } else if pr < 0.65 { PorchKind::Veranda } else { PorchKind::Gabled }),
    };
    let kind = if u(36) < if c.tier == Tier::Low { 0.6 } else { 0.35 } { HouseRoof::Hip } else { HouseRoof::Gable };
    let front_gable = kind == HouseRoof::Gable && c.tier != Tier::Low && u(40) < 0.35;
    let pitch = match c.tier {
        Tier::Low => 0.42 + 0.12 * u(44),
        _ => 0.55 + 0.3 * u(44),
    };
    // A portico stands in the middle of a symmetric front.
    let centred_door = porch == Some(PorchKind::Portico);
    Look { wall, roof, trim, gl, door, porch, kind, front_gable, pitch, centred_door }
}

/// [r36-houses fix 2] Between a house's wall and a garage's: the house's
/// eave and gutter (0.45 + 0.17 m) and the garage's (0.3 + 0.17 m), apart.
const EAVE_GAP: f32 = 1.2;
/// Between two kit houses' walls (wings): both eaves and gutters and a
/// path between.
const EAVE_GAP_WIDE: f32 = 1.5;

/// The salt of a house's own detail stream.
const HOUSE_STREAM: u64 = 0x40_05E5;

/// A house on a rectangle fitted to the lot (the kit's
/// [`detached_house`]). The wall outline it stood on, or `None` when it
/// would not fit. [r36-houses fix] Its windows, door and chimney draw
/// from the house's own stream (by the lot's seed and the house's spot),
/// not the lot's, so the yard round it (trees, cars) keeps its draws
/// whatever the house is made of.
#[allow(clippy::too_many_arguments)]
fn house(g: &mut Geometry, c: &Ctx, cu: f32, cv: f32, hw: f32, hd: f32, storeys: u8, look: &Look, door: bool) -> Option<Vec<Vec2>> {
    let p = fit_inside(c, &rect(cu, cv, hw, hd));
    // Pushed off its spot to fit (an odd or small lot): left out rather
    // than stacked onto another house.
    if p.len() != 4 || !poly_inside(c, &p) || p[0].distance(p[1]) < 3.0 || poly_center(&p).distance(Vec2::new(cu, cv)) > 1.5 {
        return None;
    }
    let spot = ((cu * 10.0).round() as i64 as u64) ^ (((cv * 10.0).round() as i64 as u64) << 32);
    let mut rng = nd_sim::rng_for(crate::hash::hash2_salted(c.seed, spot, HOUSE_STREAM), HOUSE_STREAM);
    detached_house(g, c, &mut rng, &R::of(&p), storeys, look, door);
    Some(p)
}

/// Is there lot in front of `face` from `t0` to `t1` along it, `d` out?
fn room(c: &Ctx, face: &super::Face, t0: f32, t1: f32, d: f32) -> bool {
    (0..=6).all(|k| c.inside_local(face.at(t0 + (t1 - t0) * k as f32 / 6.0, d)))
}

/// A row of fence posts and rails (picket or chain-link) from a to b.
fn picket(g: &mut Geometry, c: &Ctx, a: Vec2, b: Vec2, h: f32, color: [f32; 3]) {
    let f = &c.frame;
    let face = super::Face::from_edge(a, b);
    if face.len < 0.5 {
        return;
    }
    face.bx(g, f, Wood, 0.0, h * 0.75, 0.0, Vec3::new(face.len, 0.08, 0.06), color);
    face.bx(g, f, Wood, 0.0, h * 0.3, 0.0, Vec3::new(face.len, 0.08, 0.06), color);
    let n = (face.len / 1.4).ceil() as i32;
    for k in 0..=n {
        let t = -face.len * 0.5 + face.len * k as f32 / n.max(1) as f32;
        face.bx(g, f, Wood, t, h * 0.5, 0.0, Vec3::new(0.09, h, 0.09), color);
    }
}

/// A parked car at `p` if it fits.
pub(super) fn car(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32, paint: Option<[f32; 3]>) {
    if vehicle_fits(c, p, yaw, Vehicle::Car) {
        let col = paint.unwrap_or_else(|| pick(rng, &c.palette.car_colors));
        vehicle(g, &c.frame, c.palette, rng, p, 0.0, yaw, Vehicle::Car, col);
    }
}

// ── shacks ───────────────────────────────────────────────────────────────────

/// One-storey shacks of tin, ply and tarp on bare earth, a scrap fence, a
/// drum fire and washing lines between them.
pub fn shacks(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard_poly = yard(g, c, 0.3, Dirt, mul(pal.lot_vacant, 0.85));
    let fi = c.front_face_index(&yard_poly);
    fence_poly(g, c, &yard_poly, 1.7, fi, false);
    let (w, d) = (c.fw, c.fd);
    let cols = ((w / 7.5) as i32).clamp(1, 8);
    let rows = ((d / 8.5) as i32).clamp(1, 8);
    let mut spots: Vec<Vec2> = Vec::new();
    for i in 0..cols {
        for j in 0..rows {
            if rng.random_bool(0.12) {
                continue;
            }
            let cu = -w * 0.5 + (i as f32 + 0.5) * w / cols as f32 + rng.random_range(-0.8..0.8);
            let cv = -d * 0.5 + (j as f32 + 0.5) * d / rows as f32 + rng.random_range(-0.8..0.8);
            let (hw, hd) = (rng.random_range(1.5..2.6), rng.random_range(1.4..2.3));
            let p = fit_inside(c, &rect_yaw(cu, cv, hw, hd, rng.random_range(-0.25..0.25)));
            if p.len() != 4 || !poly_inside(c, &p) || p[0].distance(p[1]) < 2.0 {
                continue;
            }
            let (s, col) = match rng.random_range(0..3) {
                0 => (Rust, mul(pal.rust, rng.random_range(0.8..1.1))),
                1 => (Wood, mul(pal.plywood, rng.random_range(0.75..1.0))),
                _ => (Metal, mul(pick(rng, &pal.metal_paint), 0.7)),
            };
            let h = rng.random_range(2.2..2.6);
            extrude(g, f, s, &p, 0.0, h, col);
            // A tin or tarp roof lid, overhanging.
            let lid = offset_poly(&p, -0.3);
            let roof = if rng.random_bool(0.5) { (Tarp, pick(rng, &pal.tarp_colors)) } else { (Rust, mul(pal.rust, 0.8)) };
            extrude(g, f, roof.0, &lid, h, h + 0.12, roof.1);
            let front = c.front_face(&p);
            front.decal(g, f, Matte, 0.0, 0.95, 0.03, 0.85, 1.85, CHARCOAL);
            let win = rng.random_bool(0.6);
            if win {
                front.glaze(g, c, front.len * 0.28, 1.4, 0.03, 0.6, 0.5, Pane::Dark);
            }
            let tarp = rng.random_bool(0.3);
            if tarp {
                f.bx(g, Tarp, poly_center(&p).x, h + 0.2, poly_center(&p).y, Vec3::new(1.2, 0.05, 1.0), pick(rng, &pal.tarp_colors));
            }
            shack_dress(g, c, &p, h, (s, col), roof, !tarp, win);
            spots.push(poly_center(&p));
        }
    }
    // Washing lines between neighbours, a drum fire and a scrap heap.
    for k in 1..spots.len().min(6) {
        let (a, b) = (spots[k - 1], spots[k]);
        if a.distance(b) < 12.0 {
            string_lights(g, f, Vec3::new(a.x, 2.0, a.y), Vec3::new(b.x, 2.0, b.y), 5, mul(pal.lamp, 0.25));
        }
    }
    if let Some(p) = c.random_inside(rng, 2.0) {
        drum_fire(g, f, pal, p);
    }
    if let Some(p) = c.random_inside(rng, 3.0) {
        scrap_pile(g, c, rng, p, 1.6, 1.2);
    }
    weeds(g, c, rng, &yard_poly, 6);
}

/// [r41-homes] A shack's grain: a door leaf of ply or tin over the dark
/// opening with a hasp, bars and a frame on the window, the tin roof's
/// ribs, stones and a tire holding it down, a patch of other sheet nailed
/// over a wall, dirt up the walls, and a bucket, a gas bottle or a plastic
/// chair by the door. By a hash of the shack's place (the layout keeps
/// its draws). `lid_free`: no tarp over the roof's middle.
#[allow(clippy::too_many_arguments)]
fn shack_dress(g: &mut Geometry, c: &Ctx, p: &[Vec2], h: f32, wall: (crate::surface::Surface, [f32; 3]), roof: (crate::surface::Surface, [f32; 3]), lid_free: bool, win: bool) {
    let f = &c.frame;
    let pal = c.palette;
    let cen = poly_center(p);
    let k = |n: u64| spot01(c, 0x5AC0 + n, cen, 0);
    let front = c.front_face(p);
    for face in c.faces(p) {
        dirt_band(g, c, &face, wall.0, wall.1, 0.0, 0.0, 0.9);
    }
    // The door leaf, a hand smaller than the opening, and its hasp.
    let leaf = if k(1) < 0.5 { (Wood, mul(pal.plywood, 0.8)) } else { (Rust, mul(pal.rust, 0.9)) };
    g.lod(Lod::Mid, |g| front.decal(g, f, leaf.0, 0.05, 0.93, 0.0335, 0.74, 1.78, leaf.1));
    g.lod(Lod::Near, |g| front.bx(g, f, Metal, 0.34, 1.0, 0.05, Vec3::new(0.1, 0.05, 0.04), CHARCOAL));
    // [r41-homes] (third pass) The barred window reads from afar (mid).
    g.lod(Lod::Mid, |g| {
        if win {
            // Bars over the window and a timber frame round it.
            let t = front.len * 0.28;
            front.decal(g, f, Wood, t, 1.4, 0.0227, 0.72, 0.62, mul(pal.wood, 0.7));
            for i in 0..4 {
                front.bx(g, f, Metal, t - 0.24 + i as f32 * 0.16, 1.4, 0.06, Vec3::new(0.025, 0.56, 0.025), CHARCOAL);
            }
        }
    });
    // A patch of other sheet nailed over one side.
    if let Some(side) = c.faces(p).into_iter().find(|x| !x.is_front && x.len > 2.0) {
        let (ps, pc) = if wall.0 == Rust { (Wood, mul(pal.plywood, 0.7)) } else { (Rust, mul(pal.rust, 1.05)) };
        let t = (k(2) - 0.5) * (side.len - 1.4);
        g.lod(Lod::Mid, |g| side.decal(g, f, ps, t, 0.4 + 0.9 * k(3), 0.0241, 1.0, 0.8 + 0.5 * k(4), pc));
    }
    // The roof: ribs across the tin, and what holds it down.
    let lid = offset_poly(p, -0.3);
    if lid.len() != 4 {
        return;
    }
    let top = h + 0.12;
    // A point on the lid by its two fractions (along its first edge, across).
    let on = |s: f32, t: f32| lid[0].lerp(lid[1], s).lerp(lid[3].lerp(lid[2], s), t);
    if roof.0 == Rust {
        g.lod(Lod::Near, |g| {
            let n = (lid[0].distance(lid[1]) / 0.3) as i32;
            let m = g.part(Rust);
            for i in 1..n {
                let s = i as f32 / n as f32;
                let (a, b) = (on(s, 0.01), on(s, 0.99));
                m.beam(f.at2(a, top + 0.018), f.at2(b, top + 0.018), 0.04, rgba(mul(roof.1, 0.75)));
            }
        });
    }
    g.lod(Lod::Near, |g| {
        for i in 0..3u64 {
            let q = on(0.2 + 0.6 * spot01(c, 0x5AD0, cen, i), 0.2 + 0.6 * spot01(c, 0x5AD1, cen, i));
            if !lid_free && q.distance(cen) < 0.8 {
                continue;
            }
            if i == 0 && k(5) < 0.5 {
                // An old tire.
                g.part(Matte).cylinder_capped(f.to_world(q.x, q.y), 0.33, 0.33, top, top + 0.2, 10, false, true, rgba(DARK));
            } else {
                rock_world(g, &mut nd_sim::rng_for(c.seed ^ (spot01(c, 0x5AD4, cen, i) * 1.0e6) as u64, 0x5AD2), f.to_world(q.x, q.y), top, 0.16 + 0.08 * spot01(c, 0x5AD3, cen, i), mul(pal.stone, 0.8));
            }
        }
    });
    // By the door: a bucket, a gas bottle or a plastic chair.
    let q = front.at(-0.9, 0.5);
    if c.inside_local(q) {
        let w = f.to_world(q.x, q.y);
        g.lod(Lod::Near, |g| match (k(6) * 3.0) as i32 {
            0 => g.part(Matte).cylinder_capped(w, 0.14, 0.17, 0.0, 0.32, 8, false, true, rgba([0.16, 0.3, 0.5])),
            1 => {
                g.part(Metal).cylinder_capped(w, 0.16, 0.16, 0.0, 0.58, 8, false, true, rgba([0.62, 0.22, 0.12]));
                g.part(Metal).cylinder_capped(w, 0.05, 0.05, 0.58, 0.68, 6, false, true, rgba([0.5, 0.5, 0.5]));
            }
            _ => {
                let col = [[0.75, 0.74, 0.7], [0.18, 0.3, 0.2], [0.55, 0.2, 0.12]][(k(7) * 3.0) as usize % 3];
                front.bx(g, f, Matte, -0.9, 0.44, 0.5, Vec3::new(0.46, 0.04, 0.44), col);
                front.bx(g, f, Matte, -0.9, 0.7, 0.71, Vec3::new(0.46, 0.5, 0.04), col);
                for (dt, dd) in [(-0.2f32, 0.3f32), (0.2, 0.3), (-0.2, 0.7), (0.2, 0.7)] {
                    front.bx(g, f, Matte, -0.9 + dt, 0.21, dd, Vec3::new(0.035, 0.42, 0.035), col);
                }
            }
        });
    }
}

// ── trailer park ─────────────────────────────────────────────────────────────

/// Mobile homes in two rows off a gravel lane, each with a porch deck, an
/// awning, a propane tank and maybe a car; a sign at the gate.
pub fn trailer_park(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard_poly = yard(g, c, 0.3, Dirt, mix(GRAVEL, pal.lot_vacant, 0.4));
    let (w, d) = (c.fw, c.fd);
    // The lane up the middle.
    let lane = fit_inside(c, &rect(0.0, 0.0, 2.2, d * 0.5));
    ground(g, f, Gravel, &lane, 0.05, mul(GRAVEL, 0.8));
    let pastel = [[0.78, 0.74, 0.62], [0.62, 0.72, 0.74], [0.80, 0.70, 0.66], [0.70, 0.76, 0.64], [0.86, 0.84, 0.80]];
    let side_w = (w * 0.5 - 2.6).max(3.0);
    let per = ((d - 2.0) / 7.0).floor().max(1.0) as i32;
    for side in [-1.0f32, 1.0] {
        for k in 0..per {
            if rng.random_bool(0.1) {
                continue;
            }
            let cv = -d * 0.5 + 1.5 + (k as f32 + 0.5) * (d - 2.0) / per as f32;
            let hl = (side_w * 0.5 - 0.3).clamp(2.5, 7.0);
            let cu = side * (2.6 + hl + 0.2);
            let body = fit_inside(c, &rect(cu, cv, hl, 1.35));
            if body.len() != 4 || !poly_inside(c, &body) || body[0].distance(body[1]) < 4.0 {
                continue;
            }
            let col = pastel[rng.random_range(0..pastel.len())];
            // [r41-homes] (sixth pass) Each home its own from a few blocks
            // (a park of them read as one white row): about half repainted
            // in a stronger coat, the roof's own coating, and on some an
            // owner-built pitched roof over the flat one. By a hash of the
            // spot: the park's draws stay as they were.
            let spot = Vec2::new(cu, cv);
            let hk = |salt: u64| spot01(c, salt, spot, 0);
            let col = if hk(0x7A30) < 0.5 { mix(col, TRAILER_PAINTS[(hk(0x7A31) * TRAILER_PAINTS.len() as f32) as usize % TRAILER_PAINTS.len()], 0.65) } else { col };
            let col = mul(col, 1.0 - 0.3 * c.wear);
            let roof_col = mul(TRAILER_ROOFS[(hk(0x7A32) * TRAILER_ROOFS.len() as f32) as usize % TRAILER_ROOFS.len()], 1.0 - 0.25 * c.wear);
            let roof_over = hk(0x7A33) < 0.3;
            // [r41-homes] The skirting closes the gap under the floor down
            // to the ground (it stood on air from 0.5 m).
            let skirt_col = if spot01(c, 0x7A11, Vec2::new(cu, cv), 0) < 0.5 { mul(col, 0.5) } else { mix(mul(WHITE, 0.75), GRAVEL, 0.3 * c.wear) };
            extrude(g, f, Panel, &offset_poly(&body, 0.06), 0.0, 0.74, skirt_col);
            extrude(g, f, Panel, &body, 0.75, 3.1, col);
            if roof_over {
                let r = R::of(&body);
                let shingle = if hk(0x7A34) < 0.5 { [0.2, 0.19, 0.19] } else { [0.31, 0.24, 0.19] };
                gable_on(g, c, &r, 3.1, 0.75 + 0.2 * hk(0x7A35), r.w() > r.d(), mul(shingle, 1.0 - 0.15 * c.wear));
            } else {
                extrude(g, f, Metal, &offset_poly(&body, -0.08), 3.1, 3.25, roof_col);
            }
            let center = poly_center(&body);
            // Porch deck on the lane side, a step under the door.
            let porch_u = center.x - side * (body[0].distance(body[1]) * 0.5 + 1.2);
            let porch = rect(porch_u, center.y, 1.1, 1.0);
            let deck = poly_inside(c, &porch);
            if deck {
                extrude(g, f, Wood, &porch, 0.0, 0.58, pal.wood);
            }
            trailer_dress(g, c, &body, side, col, skirt_col, deck, !roof_over);
            for face in c.faces(&body) {
                if face.len > 4.0 {
                    let n = (face.len / 2.6) as i32;
                    for i in 0..n {
                        let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32;
                        face.glaze(g, c, t, 1.9, 0.03, 0.9, 0.7, Pane::Dark);
                        if coin(rng, c.lit_chance() * 0.6) {
                            let lc = mul(pick(rng, &c.style.window_colors), 0.6);
                            face.glaze(g, c, t, 1.9, 0.05, 0.8, 0.6, Pane::Lit(lc));
                        }
                    }
                }
            }
            if rng.random_bool(0.5) {
                tank_horizontal(g, f, Vec2::new(center.x + side * 1.0, center.y + 1.9), 0.0, 1.1, 0.35, 0.35, WHITE);
            }
            if rng.random_bool(0.45) {
                car(g, c, rng, Vec2::new(center.x, center.y - 2.4), 0.0, None);
            }
        }
    }
    // A sign at the gate and a couple of lamps.
    let front = c.front_face(&yard_poly);
    if room(c, &front, -4.4, -2.4, -0.7) {
        front.bx(g, f, Wood, -3.4, 1.2, -0.6, Vec3::new(0.15, 2.4, 0.15), pal.wood);
        front.decal(g, f, Glow, -3.4, 2.2, -0.5, 1.8, 0.5, mul(pick(rng, &pal.sign_colors), 0.8));
    }
    for t in [-0.3f32, 0.3] {
        lamp_post_in(g, c, Vec2::new(t * w * 0.5, 0.0), 3.5, mul(pal.lamp, 0.6));
    }
}

/// [r41-homes] (sixth pass) Mobile home coats a park is repainted in:
/// tan, sage, faded blue, brown, cream, gray, yellow (linear).
const TRAILER_PAINTS: [[f32; 3]; 7] = [[0.66, 0.56, 0.42], [0.5, 0.58, 0.46], [0.5, 0.6, 0.7], [0.42, 0.32, 0.24], [0.86, 0.8, 0.64], [0.55, 0.56, 0.56], [0.82, 0.72, 0.42]];
/// [r41-homes] (sixth pass) Their flat roofs' coatings: galvanized, white
/// elastomeric, rust-red primer, gray tar.
const TRAILER_ROOFS: [[f32; 3]; 4] = [[0.58, 0.6, 0.6], [0.8, 0.8, 0.78], [0.4, 0.24, 0.16], [0.28, 0.28, 0.27]];

/// [r41-homes] A mobile home's grain: the trim stripe and the ribs of
/// its metal siding, framed windows with awnings over some, a window AC
/// on a few, the door on the lane end over its deck (rails and a step),
/// roof vents and on some a rooftop AC, the utility post and its cable,
/// a bin by the lane, dirt up the skirting and rust run off the roof's
/// edge. By hashes of the body's place: the park's layout keeps its draws.
#[allow(clippy::too_many_arguments)]
fn trailer_dress(g: &mut Geometry, c: &Ctx, body: &[Vec2], side: f32, col: [f32; 3], skirt: [f32; 3], deck: bool, flat_roof: bool) {
    let f = &c.frame;
    let pal = c.palette;
    let cen = poly_center(body);
    let h = |k: u64| spot01(c, 0x7A00 + k, cen, 0);
    let accent = [[0.36, 0.20, 0.14], [0.16, 0.24, 0.34], [0.22, 0.30, 0.20], [0.40, 0.36, 0.30]][(h(1) * 4.0) as usize % 4];
    let alu = mix([0.72, 0.73, 0.74], [0.45, 0.44, 0.42], c.wear);
    for face in c.faces(body) {
        dirt_band(g, c, &face, Panel, skirt, 0.0, -0.06, 0.72);
        if face.len > 4.0 {
            // The long sides: the stripe, the ribs, framed windows.
            g.lod(Lod::Mid, |g| face.decal(g, f, Matte, 0.0, 2.62, 0.0123, face.len - 0.1, 0.16, mul(accent, 1.0 - 0.3 * c.wear)));
            g.lod(Lod::Near, |g| {
                let n = (face.len / 0.6) as i32;
                for i in 1..n {
                    let t = -face.len * 0.5 + i as f32 * face.len / n as f32;
                    face.decal(g, f, Panel, t, 1.88, 0.0071, 0.03, 2.2, mul(col, 0.86));
                }
            });
            coping_streaks(g, c, &face, Panel, col, 3.08, 0.8);
            let n = (face.len / 2.6) as i32;
            for i in 0..n {
                let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32;
                // [r41-homes] (third pass) The window's aluminum surround,
                // its frame and the head's shadow on the glass: mid.
                g.lod(Lod::Mid, |g| {
                    face.decal(g, f, Metal, t, 1.9, 0.0251, 1.02, 0.82, alu);
                    glass_dress(g, c, &face, t, 1.9, 0.9, 0.7, alu, Muntins::None);
                });
                let r = spot01(c, 0x7A20, face.at(t, 0.0), 0);
                if r < 0.35 {
                    // An aluminum awning over the window.
                    g.lod(Lod::Mid, |g| {
                        face.bx(g, f, Metal, t, 2.42, 0.3, Vec3::new(1.2, 0.05, 0.56), mix(WHITE, accent, 0.3));
                        face.bx(g, f, Metal, t, 2.32, 0.57, Vec3::new(1.2, 0.18, 0.03), mix(WHITE, accent, 0.5));
                    });
                } else if r > 0.82 {
                    ac_unit(g, c, &face, t, 1.2, 0.2);
                }
            }
        } else if face.out.x * side < -0.5 {
            // The lane end: the door over the deck and its light.
            let y0 = 0.75;
            g.lod(Lod::Mid, |g| {
                face.decal(g, f, Panel, 0.0, y0 + 0.98, 0.0285, 0.95, 2.0, mul(WHITE, 0.72));
                face.decal(g, f, Panel, 0.0, y0 + 0.97, 0.0335, 0.82, 1.9, mix(WHITE, accent, 0.25));
            });
            g.lod(Lod::Near, |g| {
                face.decal(g, f, Glass, 0.0, y0 + 1.5, 0.0352, 0.5, 0.45, pal.glass_dark);
                face.bx(g, f, Metal, 0.3, y0 + 0.95, 0.06, Vec3::new(0.05, 0.05, 0.06), [0.7, 0.62, 0.36]);
            });
            face.bx(g, f, Glow, 0.7, y0 + 2.05, 0.06, Vec3::new(0.14, 0.18, 0.08), mul(pal.lamp, 0.7));
            if deck {
                g.lod(Lod::Near, |g| {
                    // Rails along the deck's two sides, and a step off it.
                    for s in [-1.0f32, 1.0] {
                        let e = super::Face::from_edge(face.at(s * 1.0, 0.1), face.at(s * 1.0, 2.25));
                        e.bx(g, f, Wood, 0.0, 1.05, 0.0, Vec3::new(e.len, 0.06, 0.06), mul(pal.wood, 0.9));
                        for k in 0..3 {
                            e.bx(g, f, Wood, -e.len * 0.5 + 0.05 + k as f32 * (e.len - 0.1) * 0.5, 0.82, 0.0, Vec3::new(0.07, 0.48, 0.07), mul(pal.wood, 0.85));
                        }
                    }
                    face.bx(g, f, Wood, 0.0, 0.14, 2.45, Vec3::new(0.9, 0.28, 0.4), mul(pal.wood, 0.8));
                });
            }
            // The utility post off the corner, its meter and the cable in.
            let pp = face.at(-1.7, 0.6);
            if c.inside_local(pp) {
                g.lod(Lod::Near, |g| {
                    f.bx(g, Wood, pp.x, 0.75, pp.y, Vec3::new(0.12, 1.5, 0.12), mul(pal.wood, 0.7));
                    f.bx(g, Metal, pp.x, 1.2, pp.y, Vec3::new(0.26, 0.36, 0.16), mul(alu, 0.9));
                    let a = f.at2(pp, 1.45);
                    let b = f.at2(face.at(-1.2, 0.0), 0.7);
                    g.part(Matte).wire(a, b, 0.15, 0.02, rgba(DARK));
                });
            }
            let bp = face.at(1.6, 0.9);
            if c.inside_local(bp) && h(3) < 0.7 {
                let bw = f.to_world(bp.x, bp.y);
                crate::props::wheelie_bin(g, bw, f.yaw() + face.yaw(), [[0.1, 0.2, 0.12], [0.13, 0.13, 0.14], [0.1, 0.16, 0.34]][(h(4) * 3.0) as usize % 3], c.wear);
            }
        }
    }
    // The roof: vents, and on some an air conditioner (none under a
    // pitched roof built over it).
    if !flat_roof {
        return;
    }
    let r = R::of(body);
    let along = if r.w() > r.d() { Vec2::X } else { Vec2::Y };
    let half = r.w().max(r.d()) * 0.5;
    g.lod(Lod::Near, |g| {
        for k in [-0.55f32, 0.3] {
            let p = cen + along * half * k;
            g.part(Metal).cylinder_capped(f.to_world(p.x, p.y), 0.07, 0.07, 3.2, 3.45, 8, false, true, rgba(alu));
        }
    });
    if h(5) < 0.35 {
        let p = cen + along * half * 0.05;
        g.lod(Lod::Mid, |g| f.bx(g, Metal, p.x, 3.25 + 0.17, p.y, Vec3::new(0.9, 0.34, 0.75), mul(WHITE, 0.72 - 0.2 * c.wear)));
    }
}

/// [r41-homes] The flat of a ten-sided hut wall (`ngon(.., 10, 0.0)`)
/// round `p` nearest the direction `dir`, as a face `half` either side of
/// its middle.
fn hut_flat(p: Vec2, r: f32, dir: Vec2, half: f32) -> super::Face {
    let step = std::f32::consts::TAU / 10.0;
    let a = ((dir.y.atan2(dir.x) - step * 0.5) / step).round() * step + step * 0.5;
    let n = Vec2::new(a.cos(), a.sin());
    let q = p + n * r * (step * 0.5).cos();
    super::Face::new(q - n.perp() * half, q + n.perp() * half, n)
}

/// [r41-homes] A round hut's grain: a mud plinth round its foot, dirt up
/// the wall, the thatch's ragged eave and the binding at its peak, a
/// timber door frame and a plank door ajar, two small window holes, a
/// stack of firewood against the back wall and a water pot by the door.
/// [r41-homes] (fourth pass) The wall's finish (a limewashed hut's
/// painted dado, a daub hut's mud smears, a stone hut's courses, the
/// eave's drip stain), the thatch's courses, and the door and windows set
/// in thick surrounds (`Lod::Mid`).
/// By a hash of the hut's place (the village keeps its draws).
fn hut_dress(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, door: &super::Face, wall: (crate::surface::Surface, [f32; 3]), thatch: [f32; 3]) {
    let f = &c.frame;
    let pal = c.palette;
    let h = |k: u64| spot01(c, 0x4A70 + k, p, 0);
    let mud = mix(wall.1, [0.30, 0.24, 0.17], 0.55);
    // The plinth: a low ring of packed mud a hand proud of the wall.
    extrude(g, f, Dirt, &ngon(p.x, p.y, r + 0.12, 10, 0.0), 0.0, 0.32, mul(mud, 0.9));
    g.lod(Lod::Mid, |g| {
        // The thatch's eave: a ragged, darker fringe under the cone's foot,
        // and the binding knot at the peak.
        loft(g, f, Tarp, &ngon(p.x, p.y, r + 0.56, 10, 0.17), &ngon(p.x, p.y, r + 0.36, 10, 0.17), 1.86, 2.04, mul(thatch, 0.72));
        g.part(Tarp).cylinder_capped(f.to_world(p.x, p.y), 0.22, 0.05, 3.62, 4.15, 6, false, true, rgba(mul(thatch, 0.6)));
    });
    // Dirt up the wall, round the ring's ten flats. [r41-homes] (fourth
    // pass) And the wall's own finish there, from a few blocks: a
    // limewashed hut's painted earth-red dado and its stripe, the mud
    // showing through where the wash has worn; a daub hut's smears of
    // newer mud; a stone one's coursing; the eave's drip stain round the
    // top of every wall.
    let ring = ngon(p.x, p.y, r, 10, 0.0);
    let dado = [[0.46, 0.22, 0.14], [0.52, 0.36, 0.16], [0.2, 0.2, 0.22]][(h(5) * 3.0) as usize % 3];
    for k in 0..ring.len() {
        let e = super::Face::from_edge(ring[k], ring[(k + 1) % ring.len()]);
        let e = if (e.mid() - p).dot(e.out) < 0.0 { e.reversed() } else { e };
        dirt_band(g, c, &e, wall.0, wall.1, 0.32, 0.0, 0.7);
        let is_door = e.mid().distance(door.mid()) < 0.3;
        let kk = k as u64;
        g.lod(Lod::Mid, |g| {
            let len = e.len - 0.02;
            match wall.0 {
                Stucco => {
                    if !is_door {
                        e.decal(g, f, Stucco, 0.0, 0.32 + 0.3, 0.006, len, 0.6, mul(dado, 0.9 + 0.2 * h(6)));
                    }
                    e.decal(g, f, Stucco, 0.0, 0.32 + 0.64, 0.007, len, 0.07, mul(dado, 0.6));
                    if spot01(c, 0x4A71, e.mid(), kk) < 0.25 + 0.4 * c.wear {
                        let (t, w) = ((spot01(c, 0x4A72, e.mid(), kk) - 0.5) * (len - 0.6), 0.3 + 0.4 * spot01(c, 0x4A73, e.mid(), kk));
                        e.decal(g, f, Plaster, t, 1.3 + 0.4 * spot01(c, 0x4A74, e.mid(), kk), 0.008, w, 0.25 + 0.3 * spot01(c, 0x4A75, e.mid(), kk), mix(wall.1, [0.45, 0.33, 0.22], 0.7));
                    }
                }
                Plaster => {
                    let (t, w) = ((spot01(c, 0x4A76, e.mid(), kk) - 0.5) * (len - 0.5), 0.4 + 0.5 * spot01(c, 0x4A77, e.mid(), kk));
                    e.decal(g, f, Plaster, t, 0.9 + 0.5 * spot01(c, 0x4A78, e.mid(), kk), 0.006, w.min(len), 0.5 + 0.6 * spot01(c, 0x4A79, e.mid(), kk), mul(wall.1, 0.82 + 0.3 * spot01(c, 0x4A7A, e.mid(), kk)));
                }
                _ => {}
            }
            // The drip stain under the eave.
            super::kit::gradient3(g, wall.0, f.at2(e.at(0.0, 0.009), 1.99), f.dir3(e.tangent), f.dir3(e.out), len, 0.45, mul(wall.1, 0.55), wall.1);
        });
        if wall.0 == Stone {
            g.lod(Lod::Near, |g| {
                for j in 1..5 {
                    e.decal(g, f, Stone, 0.0, 0.32 + j as f32 * 0.34, 0.01, e.len - 0.02, 0.025, mix(mul(wall.1, 0.6), [0.7, 0.68, 0.62], 0.2));
                }
            });
        }
    }
    // The thatch laid in courses: a step at each, a shade darker.
    g.lod(Lod::Mid, |g| {
        for y in [2.55f32, 3.1] {
            let rr = |y: f32| (r + 0.5) - (r + 0.35) * (y - 2.0) / 1.8;
            loft(g, f, Tarp, &ngon(p.x, p.y, rr(y) + 0.1, 10, 0.0), &ngon(p.x, p.y, rr(y + 0.12) - 0.005, 10, 0.0), y - 0.06, y + 0.12, mul(thatch, 0.8));
        }
    });
    let wood = mul(pal.wood, 0.75);
    // [r41-homes] (fourth pass) The openings as openings, from a few
    // blocks: the door in a thick surround with a timber lintel and a stone
    // step, two windows set in deep reveals with a shutter each.
    let surround = if wall.0 == Stucco { mix(wall.1, [0.95, 0.94, 0.9], 0.4) } else { mul(wall.1, 0.92) };
    g.lod(Lod::Mid, |g| {
        door.reveal(g, c, 0.0, 0.9, 0.8, 1.7, 0.12, 0.2, surround);
        door.bx(g, f, Wood, 0.0, 1.84, 0.12, Vec3::new(1.2, 0.12, 0.24), wood);
        door.bx(g, f, Stone, 0.0, 0.05, 0.3, Vec3::new(1.1, 0.1, 0.5), mul(pal.stone, 0.85));
        for s in [-1.0f32, 1.0] {
            let a = s * 1.26;
            let wf = hut_flat(p, r, door.out * a.cos() + door.tangent * a.sin(), 0.3);
            wf.decal(g, f, Matte, 0.0, 1.35, 0.012, 0.42, 0.34, DARK);
            wf.reveal(g, c, 0.0, 1.35, 0.42, 0.34, 0.06, 0.16, surround);
            // A shutter folded back on the wall.
            wf.decal(g, f, Wood, s * 0.38, 1.35, 0.03, 0.26, 0.4, mul(pal.wood, 0.85 + 0.2 * h(7)));
        }
    });
    g.lod(Lod::Near, |g| {
        // The door's frame and its leaf ajar.
        for s in [-1.0f32, 1.0] {
            door.bx(g, f, Wood, s * 0.46, 0.95, 0.04, Vec3::new(0.09, 1.9, 0.1), wood);
        }
        let hinge = door.at(-0.42, 0.08);
        let open = 0.6 + 0.6 * h(1);
        let dir = (door.tangent * open.cos() + door.out * open.sin()).normalize_or_zero();
        let mid = hinge + dir * 0.4;
        f.bx_yaw(g, Wood, mid.x, 0.92, mid.y, Vec3::new(0.8, 1.7, 0.05), mul(pal.wood, 0.9), dir.y.atan2(dir.x));
        // The windows' sill boards.
        for s in [-1.0f32, 1.0] {
            let a = s * 1.26;
            let wf = hut_flat(p, r, door.out * a.cos() + door.tangent * a.sin(), 0.3);
            wf.bx(g, f, Wood, 0.0, 1.14, 0.1, Vec3::new(0.6, 0.05, 0.2), wood);
        }
        // Firewood against the back wall: split logs in a stack.
        let back = -door.out;
        let fw = p + back * (r + 0.3);
        if c.inside_local(fw + back * 0.4) {
            let along = back.perp();
            for row in 0..3 {
                for k in 0..(4 - row) {
                    let q = fw + along * ((k as f32 - (3 - row) as f32 * 0.5) * 0.2);
                    let w = f.to_world(q.x, q.y);
                    let y = 0.1 + row as f32 * 0.17;
                    let (a, b) = (Vec3::new(w.x, y, w.y) - f.dir3(along) * 0.35, Vec3::new(w.x, y, w.y) + f.dir3(along) * 0.35);
                    // (Its color's alpha is how far the wind moves it, as a tree's.)
                    let [r, green, b_] = mul(pal.wood, 0.6 + 0.08 * ((k + row) % 2) as f32);
                    g.part(Bark).beam(a, b, 0.16, [r, green, b_, 0.0]);
                }
            }
        }
        // A clay water pot by the door.
        let pot = door.at(0.9 + 0.2 * h(2), 0.45);
        if c.inside_local(pot) {
            g.part(Dirt).cylinder_capped(f.to_world(pot.x, pot.y), 0.2, 0.26, 0.0, 0.55, 8, false, true, rgba([0.46, 0.27, 0.16]));
        }
    });
}

// ── huts ─────────────────────────────────────────────────────────────────────

/// Round huts with thatched cones round a fire pit, vegetable rows and
/// water barrels: the poorest homes on the cheapest quiet land.
pub fn huts(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard_poly = yard(g, c, 0.3, Dirt, mul(pal.lot_vacant, 0.95));
    let centre = interior_anchor(&yard_poly);
    let r_ring = (c.fw.min(c.fd) * 0.5 - 3.4).max(2.5);
    // Fire pit.
    extrude(g, f, Stone, &ngon(centre.x, centre.y, 1.1, 8, 0.0), 0.0, 0.3, pal.stone);
    drum_fire(g, f, pal, centre);
    let n = ((r_ring * std::f32::consts::TAU / 6.5) as usize).clamp(3, 9);
    let thatch = mix(pal.foliage_dry, pal.wood, 0.4);
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU + rng.random_range(-0.15..0.15);
        let p = centre + Vec2::new(a.cos(), a.sin()) * r_ring;
        let r = rng.random_range(1.8..2.5);
        let ring = ngon(p.x, p.y, r, 10, 0.0);
        if !poly_inside(c, &ring) {
            continue;
        }
        // [r41-homes] (fourth pass) Limewashed plaster, or (by a hash: the
        // village keeps its draws) bare mud daub or dry stone; boards were
        // a shed's wall, not a hut's. Each roof's thatch its own age: new
        // straw golden, old gone gray.
        let limewash = rng.random_bool(0.5);
        let wall = if limewash {
            (Stucco, mul(pick(rng, &pal.plaster), 0.75))
        } else if spot01(c, 0x4A61, p, 0) < 0.6 {
            (Plaster, mix(pal.lot_vacant, [0.5, 0.36, 0.24], 0.6))
        } else {
            (Stone, mul(pal.stone, 0.9))
        };
        let thatch = mix(mul(thatch, 1.0 + 0.15 * spot01(c, 0x4A62, p, 0)), [0.36, 0.34, 0.3], 0.55 * spot01(c, 0x4A63, p, 0));
        extrude(g, f, wall.0, &ring, 0.0, 2.0, wall.1);
        loft(g, f, Tarp, &ngon(p.x, p.y, r + 0.5, 10, 0.0), &ngon(p.x, p.y, 0.15, 10, 0.0), 2.0, 3.8, thatch);
        // The door faces the fire. [r41-homes] On the wall's flat nearest
        // the fire (it stood on the circle, up to 12 cm off the wall).
        let door = hut_flat(p, r, (centre - p).normalize_or_zero(), 0.6);
        door.decal(g, f, Matte, 0.0, 0.9, 0.012, 0.8, 1.7, DARK);
        hut_dress(g, c, p, r, &door, wall, thatch);
    }
    // Vegetable rows along the back.
    for k in 0..4 {
        let v = c.fd * 0.5 - 2.0 - k as f32 * 1.4;
        let row = fit_inside(c, &rect(0.0, v, c.fw * 0.3, 0.4));
        if poly_inside(c, &row) {
            ground(g, f, Foliage, &row, 0.08, mul(pal.foliage, 0.9));
        }
    }
    for _ in 0..3 {
        if let Some(p) = c.random_inside(rng, 2.0) {
            g.part(Rust).cylinder(f.to_world(p.x, p.y), 0.35, 0.35, 0.0, 0.95, 10, rgba(mul(pal.metal_paint(0), 0.6)));
        }
    }
}

// ── suburb ───────────────────────────────────────────────────────────────────

/// Ordinary detached houses on lawns behind a front yard: a bungalow
/// behind chain-link for the cheap tier, a two-storey house with a garage
/// and a picket fence for the middle, a bigger one with hedges and a pool
/// for the top.
pub fn suburb(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lawn = if c.tier == Tier::Low { mix(LAWN, pal.foliage_dry, 0.5) } else { LAWN };
    yard(g, c, 0.2, Foliage, lawn);
    let (w, d) = (c.fw, c.fd);
    let n = ((w / 17.0) as i32).clamp(1, 3);
    let bay = w / n as f32;
    let storeys = match c.tier {
        Tier::Low => 1,
        Tier::Mid => c.floors.clamp(1, 2),
        Tier::High => 2,
    };
    for k in 0..n {
        // [r36-houses] Each house its own look (siding or brick, roof,
        // porch, windows), from a hash: a street of them is varied.
        let look = suburb_look(c, crate::hash::hash2_salted(c.seed, k as u64, 0x5_0B0B));
        // [r41-homes] (fourth pass) Each house its own shape, so a street
        // of them reads as different houses from a few blocks: its own
        // width, depth and setback, a one-storey house among two-storey
        // ones, a carport by a small one, a family-room addition behind a
        // big one. By a hash of the house: the lot's draws are kept.
        let hv = crate::hash::hash2_salted(c.seed, k as u64, 0x5_0B0C);
        let u = |shift: u32| ((hv >> shift) & 0xFFFF) as f32 / 65_536.0;
        let cu = -w * 0.5 + (k as f32 + 0.5) * bay;
        let garage = c.tier != Tier::Low && bay > 14.0;
        let carport = !garage && bay > 12.5 && u(48) < 0.45;
        let hw = (((bay * 0.5) - if garage { 4.4 } else if carport { 3.4 } else { 1.8 }) * (0.86 + 0.2 * u(0))).clamp(3.0, 7.5);
        let hd = ((d * 0.3).clamp(3.5, 5.5) * (0.88 + 0.24 * u(16))).clamp(3.3, 6.2);
        let cv = -d * 0.5 + 5.5 + hd + ((u(32) - 0.35) * 2.6).clamp(-0.6, (d * 0.5 - 6.0 - 2.0 * hd).max(-0.6));
        let hu = cu - if garage { 1.6 } else if carport { 1.6 } else { 0.0 };
        let storeys = if storeys == 2 && c.tier == Tier::Mid && u(56) < 0.35 { 1 } else { storeys };
        let wall = look.wall;
        let Some(h) = house(g, c, hu, cv, hw, hd, storeys, &look, true) else { continue };
        if storeys >= 2 && u(60) < 0.5 {
            family_room(g, c, &h, &look, u(8) < 0.5, hv);
        }
        let hc = poly_center(&h);
        let right = h.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        if garage {
            // [r36-houses fix 2] Clear of the house's eaves and gutter (0.62 m
            // out) and its own (0.47 m): no fascia in the other's wall.
            let gu = right + EAVE_GAP + 1.9;
            let gp = fit_inside(c, &rect(gu, hc.y - hd * 0.3, 1.9, 3.0));
            if poly_inside(c, &gp) {
                extrude(g, f, wall.0, &gp, 0.0, 2.8, wall.1);
                let gr = R::of(&gp);
                let gl = RoofLook { eave: 0.3, verge: 0.25, ..RoofLook::new(look.roof, wall, look.trim) };
                house_roof(g, c, &RoofSpan::of(&gr, false), 2.8, (gr.w() * 0.5 * look.pitch).min(1.4), HouseRoof::Gable, &gl);
                let gf = c.front_face(&gp);
                roller_door(g, c, &gf, 0.0, 2.8, 2.2, mul(WHITE, 0.85));
                // The drive from the street to the garage door.
                let front_v = -d * 0.5;
                let gfront = gp.iter().map(|p| p.y).fold(f32::MAX, f32::min);
                let drive = fit_inside(c, &rect(gu, (front_v + gfront) * 0.5, 1.5, ((gfront - front_v) * 0.5).max(0.5)));
                ground(g, f, Pavers, &drive, 0.05, mul(pal.paving, 1.05));
                car(g, c, rng, Vec2::new(gu, (front_v + gfront) * 0.5), std::f32::consts::FRAC_PI_2, None);
            }
        } else if carport {
            // A carport against the house's side, under its eaves, the car
            // in it.
            let cp = fit_inside(c, &rect(right + 1.75, cv - hd + 2.4, 1.6, 2.9));
            if poly_inside(c, &cp) {
                suburb_carport(g, c, &R::of(&cp), &look, u(4));
                car(g, c, rng, Vec2::new(right + 1.75, cv - hd + 2.2), std::f32::consts::FRAC_PI_2, None);
            }
        } else if c.tier != Tier::Low || rng.random_bool(0.4) {
            car(g, c, rng, Vec2::new(right + 1.6, cv - hd - 1.0), std::f32::consts::FRAC_PI_2, None);
        }
        // Path to the door.
        let path = fit_inside(c, &rect(hu, (-d * 0.5 + cv - hd) * 0.5, 0.6, ((cv - hd + d * 0.5) * 0.5).max(0.3)));
        ground(g, f, Paving, &path, 0.06, mul(pal.paving, 1.15));
        // The front boundary.
        let (a, b) = (Vec2::new(cu - bay * 0.5 + 0.4, -d * 0.5 + 0.5), Vec2::new(cu + bay * 0.5 - 0.4, -d * 0.5 + 0.5));
        let gap_l = Vec2::new(hu - 0.9, a.y);
        let gap_r = Vec2::new(if garage || carport { right + 3.6 } else { hu + 0.9 }, a.y);
        // [r34-trees] (fix pass 2) Each run stopped either side of a kept
        // wild tree (`Ctx::kept_runs`: the whole run on a lot that keeps none).
        match c.tier {
            Tier::Low if c.all_inside(&[a, b]) => {
                for (a, b) in c.kept_runs(a, b, 1.1) {
                    fence(g, c, a, b, 1.2, false);
                }
            }
            Tier::Low => {}
            Tier::Mid => {
                if c.all_inside(&[a, gap_l]) {
                    for (a, b) in c.kept_runs(a, gap_l, 1.1) {
                        picket(g, c, a, b, 1.0, WHITE);
                    }
                }
                if c.all_inside(&[gap_r, b]) {
                    for (a, b) in c.kept_runs(gap_r, b, 1.1) {
                        picket(g, c, a, b, 1.0, WHITE);
                    }
                }
            }
            Tier::High => {
                if c.all_inside(&[a, gap_l]) {
                    for (a, b) in c.kept_runs(a, gap_l, 1.1) {
                        hedge(g, c, a, b, 1.4, 0.8, pal.foliage);
                    }
                }
                if c.all_inside(&[gap_r, b]) {
                    for (a, b) in c.kept_runs(gap_r, b, 1.1) {
                        hedge(g, c, a, b, 1.4, 0.8, pal.foliage);
                    }
                }
            }
        }
        // Back garden: a tree, and the top tier's pool.
        // [r34-trees] (fix pass 2) Both laid out round the wild trees the
        // lot keeps: no pool dug under one, and a garden in the woods plants
        // no tree of its own (its wild ones stand there).
        let back = (cv + hd + d * 0.5) * 0.5;
        if c.tier == Tier::High && poly_inside(c, &rect(hu, back + 1.5, 3.9, 2.4)) && !c.kept_in(&rect(hu, back + 1.5, 3.0, 1.5), 2.0) {
            pool(g, c, hu, back + 1.5, 6.0, 3.0);
        } else {
            let p = Vec2::new(cu + rng.random_range(-bay * 0.3..bay * 0.3), back + 2.0);
            let canopy = rng.random_range(2.5..4.0);
            if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > canopy {
                let h = rng.random_range(4.0..6.5);
                if !c.wooded() && !c.near_kept(p, canopy + 1.5) {
                    tree_in(g, f, pal, p, h, canopy, pal.foliage);
                }
            }
        }
        // A mailbox by the path, its door to the street ([r41-homes] the
        // library's: was a 1.2 m box).
        let mb = Vec2::new(hu + 1.2, -d * 0.5 + 1.0);
        if c.inside_local(mb) {
            let col = mul(pick(rng, &pal.metal_paint), 0.8);
            crate::props::mailbox(g, f.to_world(mb.x, mb.y), f.yaw(), col);
        }
    }
}

/// [r41-homes] (fourth pass) A one-storey family room built on behind a
/// two-storey house (`h`, its wall outline): a box against the back wall
/// toward one side (`left`), in the house's wall, under a lean-to roof
/// from the house's wall, its glazed doors to the garden and a window on
/// its side. None where it would leave the lot. `key` is the house's own
/// hash: each family room on a lot gets its own side window.
fn family_room(g: &mut Geometry, c: &Ctx, h: &[Vec2], look: &Look, left: bool, key: u64) {
    let f = &c.frame;
    let front = c.front_face(h);
    let Some(back) = c.faces(h).into_iter().find(|x| x.out.dot(front.out) < -0.5) else { return };
    let w = (back.len * 0.5).clamp(3.0, 5.0);
    let depth = 3.4;
    let t = if left { -back.len * 0.5 + w * 0.5 + 0.3 } else { back.len * 0.5 - w * 0.5 - 0.3 };
    let poly = vec![back.at(t - w * 0.5, 0.0), back.at(t + w * 0.5, 0.0), back.at(t + w * 0.5, depth), back.at(t - w * 0.5, depth)];
    if !poly.iter().all(|p| c.inside_local(*p)) || !poly_inside(c, &poly) || poly.iter().any(|p| distance_to_boundary(*p, &c.lot_poly) < 0.8) {
        return;
    }
    let (y0, y1) = (HOUSE_PLINTH, HOUSE_PLINTH + 2.75);
    foundation(g, f, &poly, y0, 0.05, Concrete, [0.58, 0.57, 0.54]);
    extrude(g, f, look.wall.0, &poly, y0, y1, look.wall.1);
    lean_to_roof(g, f, &back, t, w, depth, y1, 0.55, &RoofLook { eave: 0.3, verge: 0.2, ..RoofLook::new(look.roof, look.wall, look.trim) });
    // The side walls filled up under the slope.
    for e in [-1.0f32, 1.0] {
        let a = t + e * w * 0.5;
        g.part(look.wall.0).tri_facing(f.at2(back.at(a, 0.0), y1), f.at2(back.at(a, depth), y1), f.at2(back.at(a, 0.0), y1 + 0.55), f.dir3(back.tangent * e), rgba(look.wall.1));
    }
    // Its garden face: glazed doors in a frame; the side: a window.
    let garden = super::Face::new(back.at(t + w * 0.5, depth), back.at(t - w * 0.5, depth), back.out);
    let dw = (w - 1.2).min(2.4);
    garden.decal(g, f, Glass, 0.0, y0 + 1.05, 0.02, dw, 2.1, c.palette.glass_dark);
    g.lod(Lod::Mid, |g| {
        garden.reveal(g, c, 0.0, y0 + 1.05, dw, 2.1, 0.08, 0.1, look.trim);
        garden.decal(g, f, Matte, 0.0, y0 + 1.05, 0.024, 0.07, 2.1, look.trim);
        house_steps(g, c, &garden, 0.0, y0, dw + 0.4, 0.0, mul(c.palette.paving, 1.1));
    });
    let sd = if left { -1.0 } else { 1.0 };
    let side = super::Face::new(back.at(t + sd * w * 0.5, 0.0), back.at(t + sd * w * 0.5, depth), back.tangent * sd);
    let side = if (side.mid() - back.at(t, depth * 0.5)).dot(side.out) < 0.0 { side.reversed() } else { side };
    house_window(g, c, &mut nd_sim::rng_for(crate::hash::hash2_salted(c.seed, key, 0x5_0B0D), 0x5_0B0D), &side, 0.0, y0 + WINDOW_Y, 1.0, WINDOW_H, &look.gl);
    dirt_band(g, c, &garden, look.wall.0, look.wall.1, y0, 0.0, 0.8);
}

/// [r41-homes] (fourth pass) A suburb carport on `r` (lot-local): four
/// posts in the house's trim and a flat roof, in sheet metal or roofed to
/// match the house (`v` picks), with its fascia; the posts' feet and the
/// slab are `Lod::Mid`.
fn suburb_carport(g: &mut Geometry, c: &Ctx, r: &R, look: &Look, v: f32) {
    let f = &c.frame;
    let roof = if v < 0.5 { (Metal, [0.55, 0.56, 0.55]) } else { (look.roof.0, mul(look.roof.1, 0.95)) };
    block(g, c, roof.0, &r.inset(-0.15), 2.5, 2.62, roof.1);
    block(g, c, TRIM_S, &r.inset(-0.17), 2.42, 2.5, look.trim);
    for q in r.inset(0.12).poly() {
        f.bx(g, TRIM_S, q.x, 1.21, q.y, Vec3::new(0.13, 2.42, 0.13), look.trim);
    }
    g.lod(Lod::Mid, |g| {
        ground(g, f, Concrete, &r.inset(0.05).poly(), 0.06, mul(c.palette.paving, 1.02));
        for q in r.inset(0.12).poly() {
            f.bx(g, Concrete, q.x, 0.08, q.y, Vec3::new(0.26, 0.16, 0.26), [0.6, 0.59, 0.56]);
        }
    });
}

// ── McMansion ────────────────────────────────────────────────────────────────

/// Two plots, one house: a two-storey main block with jutting gabled
/// wings, a columned porch, a three-car garage, a looping drive with a
/// fountain, a long pool behind on a patio, hedges and ornamental trees.
pub fn mcmansion(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard_poly = yard(g, c, 0.2, Foliage, LAWN_RICH);
    let (w, d) = (c.fw, c.fd);
    let wall = (Stucco, mix(pick(rng, &pal.plaster), CREAM, 0.6));
    let roof = [0.22, 0.20, 0.22];
    let hw = (w * 0.26).clamp(6.0, 13.0);
    let hd = (d * 0.2).clamp(5.0, 9.0);
    let cv = -d * 0.5 + 9.0 + hd;
    // [r36-houses] A hipped main block with a portico, gabled wings,
    // shutters and six-over-six sashes: the kit's parts.
    let shutter = SHUTTERS[(c.seed % SHUTTERS.len() as u64) as usize];
    let gl = Glazing { trim: WHITE, muntins: Muntins::Sash, shutters: Some(shutter), head: true, boarded: 0.0 };
    let look = Look {
        wall,
        roof: (Shingles, roof),
        trim: WHITE,
        gl,
        door: DoorLook { door: shutter, trim: WHITE, glazed: true, surround: true },
        porch: Some(PorchKind::Portico),
        kind: HouseRoof::Hip,
        front_gable: false,
        pitch: 0.55,
        centred_door: true,
    };
    let main = house(g, c, 0.0, cv, hw, hd, 2, &look, true);
    let Some(main) = main else {
        super::residential::villas(g, c, rng);
        return;
    };
    let mc = poly_center(&main);
    // [r36-houses fix 2] Wings and garage stand a path's width apart, room
    // for both their eaves and gutters (they used to stand 0.6 m off the
    // main block, the garage in the right wing), each as wide as the lot
    // leaves (a wing 4.4-6.8 m, the garage one to three bays): the garage
    // beyond the right wing, or in its place where the lot has no room for
    // both.
    let side_room = w * 0.5 - 1.0 - (mc.x.abs() + hw) - EAVE_GAP_WIDE;
    let ww = (side_room * 0.5).min(3.4);
    let garage_hw = |room: f32| (room * 0.5).min(4.6);
    let beyond_room = side_room - 2.0 * ww - EAVE_GAP_WIDE;
    let right_wing = ww >= 2.2 && garage_hw(beyond_room) >= 1.7;
    let (gu, ghw) = if right_wing {
        let g = garage_hw(beyond_room);
        (mc.x + hw + EAVE_GAP_WIDE + 2.0 * ww + EAVE_GAP_WIDE + g, g)
    } else {
        let g = garage_hw(side_room);
        (mc.x + hw + EAVE_GAP_WIDE + g, g)
    };
    let gp = fit_inside(c, &rect(gu, mc.y - hd * 0.2, ghw, 3.2));
    // Wings either side, set forward, with their own gables.
    if ww >= 2.2 {
        for side in [-1.0f32, 1.0] {
            if side > 0.0 && !right_wing {
                continue;
            }
            let wing = Look { kind: HouseRoof::Gable, front_gable: true, pitch: 0.75, ..look };
            let _ = house(g, c, mc.x + side * (hw + EAVE_GAP_WIDE + ww), mc.y - 1.5, ww, hd * 0.75, 2, &wing, false);
        }
    }
    // Garage wing: up to three doors.
    if ghw >= 1.7 && poly_inside(c, &gp) {
        extrude(g, f, wall.0, &gp, 0.0, 3.0, wall.1);
        let gr = R::of(&gp);
        let gl = RoofLook::new((Shingles, roof), wall, WHITE);
        house_roof(g, c, &RoofSpan::of(&gr, true), 3.0, 1.6, HouseRoof::Hip, &gl);
        let gf = c.front_face(&gp);
        // Up to three doors, as many as the wing's face holds once fitted.
        let n = ((gf.len - 0.4) / 2.9).floor().clamp(0.0, 3.0) as i32;
        for k in 0..n {
            roller_door(g, c, &gf, (k as f32 - (n - 1) as f32 * 0.5) * 2.9, 2.5, 2.2, WHITE);
        }
    }
    // Looping drive with a fountain in the middle.
    let front_v = -d * 0.5 + 0.4;
    let drive_v = (front_v + main.iter().map(|p| p.y).fold(f32::MAX, f32::min)) * 0.5;
    let loop_outer = fit_inside(c, &rect(0.0, drive_v, (hw + 1.0).min(w * 0.45), (drive_v - front_v).max(1.5)));
    ground(g, f, Paving, &loop_outer, 0.05, mul(pal.paving, 1.2));
    let lawn_in = offset_poly(&loop_outer, 2.6);
    if lawn_in.len() >= 3 {
        ground(g, f, Foliage, &lawn_in, 0.07, LAWN_RICH);
        let fc = poly_center(&lawn_in);
        extrude(g, f, Stone, &ngon(fc.x, fc.y, 1.3, 12, 0.0), 0.0, 0.5, WHITE);
        extrude(g, f, Glow, &ngon(fc.x, fc.y, 1.0, 12, 0.0), 0.5, 0.55, mul(pal.water, 0.8));
        extrude(g, f, Stone, &ngon(fc.x, fc.y, 0.2, 8, 0.0), 0.5, 1.8, WHITE);
    }
    car(g, c, rng, Vec2::new(-2.5, drive_v), 0.0, None);
    car(g, c, rng, Vec2::new(gu, front_v + 3.0), std::f32::consts::FRAC_PI_2, None);
    // Patio and a long pool behind.
    let back_v = main.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let pool_v = back_v + 5.0;
    let patio = fit_inside(c, &rect(0.0, pool_v, (hw * 0.8).min(9.0), 3.6));
    let pool_w = (hw * 1.1).min(12.0);
    if poly_inside(c, &patio) && poly_inside(c, &rect(0.0, pool_v, pool_w * 0.5 + 0.9, 2.6)) {
        ground(g, f, Pavers, &patio, 0.06, mul(pal.paving, 1.25));
        pool(g, c, 0.0, pool_v, pool_w, 3.4);
        for k in -2..=2 {
            f.bx(g, Panel, k as f32 * 1.6, 0.35, pool_v - 2.8, Vec3::new(0.7, 0.3, 1.8), WHITE);
        }
    }
    // Hedge round the sides and back, ornamental trees, gate posts.
    let fi = c.front_face_index(&yard_poly);
    for (i, face) in c.faces(&yard_poly).iter().enumerate() {
        if Some(i) != fi {
            hedge(g, c, face.a, face.b, 1.8, 0.9, pal.foliage);
        }
    }
    for _ in 0..rng.random_range(4..8) {
        if let Some(p) = c.random_inside(rng, 2.5) {
            if main.iter().all(|q| q.distance(p) > 4.0) && !point_in_polygon(p, &loop_outer) {
                tree_in(g, f, pal, p, rng.random_range(3.5..6.0), rng.random_range(1.6..2.6), mul(pal.foliage, 1.1));
            }
        }
    }
    for s in [-1.0f32, 1.0] {
        let p = Vec2::new(s * 3.0, front_v + 0.3);
        if c.all_inside(&rect(p.x, p.y, 0.5, 0.5)) {
            f.bx(g, Stone, p.x, 1.2, p.y, Vec3::new(0.7, 2.4, 0.7), WHITE);
            f.bx(g, Glow, p.x, 2.5, p.y, Vec3::new(0.4, 0.3, 0.4), mul(pal.lamp, 0.8));
        }
    }
}

// ── mansion ──────────────────────────────────────────────────────────────────

/// A billionaire's estate over the merged plots: a stone wall with a gate
/// and a guardhouse, a long drive to a forecourt with a fountain, a
/// three-storey house with wings and a colonnade, a formal garden of
/// hedges and gravel walks, a pool and pool house, a tennis court, a
/// helipad, and supercars at the door.
pub fn mansion(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard_poly = yard(g, c, 0.2, Foliage, LAWN_RICH);
    let (w, d) = (c.fw, c.fd);
    let stone = mix(pal.stone, CREAM, 0.5);
    // Wall round the grounds, a gate in the middle of the front.
    let fi = c.front_face_index(&yard_poly);
    let faces = c.faces(&yard_poly);
    for (i, face) in faces.iter().enumerate() {
        if Some(i) == fi {
            let side = (face.len - 6.0) * 0.5;
            if side > 0.5 {
                face.bx(g, f, Stone, -(3.0 + side * 0.5), 1.3, -0.3, Vec3::new(side, 2.6, 0.5), stone);
                face.bx(g, f, Stone, 3.0 + side * 0.5, 1.3, -0.3, Vec3::new(side, 2.6, 0.5), stone);
            }
            for s in [-3.2f32, 3.2] {
                face.bx(g, f, Stone, s, 1.8, -0.3, Vec3::new(0.9, 3.6, 0.9), stone);
                face.bx(g, f, Glow, s, 3.75, -0.3, Vec3::new(0.5, 0.3, 0.5), mul(pal.lamp, 0.9));
            }
            face.bx(g, f, Metal, 0.0, 1.4, -0.3, Vec3::new(5.4, 2.6, 0.1), DARK);
            // Guardhouse inside the gate.
            if room(c, face, 4.0, 7.0, -4.0) {
                face.bx(g, f, Stone, 5.5, 1.4, -2.6, Vec3::new(2.6, 2.8, 2.4), stone);
                face.bx(g, f, Glass, 5.5, 1.8, -1.35, Vec3::new(2.0, 1.0, 0.06), pal.glass_dark);
            }
        } else {
            face.bx(g, f, Stone, 0.0, 1.3, -0.3, Vec3::new(face.len, 2.6, 0.5), stone);
        }
    }
    // The house: a central block and two wings, set well back.
    let hw = (w * 0.2).clamp(8.0, 16.0);
    let hd = (d * 0.13).clamp(6.0, 10.0);
    let cv = (-d * 0.5 + d * 0.38).min(d * 0.5 - hd - 14.0).max(-d * 0.5 + hd + 12.0);
    let wall = (Stone, stone);
    let roof = [0.20, 0.22, 0.25];
    let look = Look {
        wall,
        roof: (Shingles, roof),
        trim: WHITE,
        gl: Glazing { trim: WHITE, muntins: Muntins::Sash, shutters: None, head: true, boarded: 0.0 },
        door: DoorLook { door: [0.10, 0.12, 0.10], trim: WHITE, glazed: true, surround: true },
        porch: None,
        kind: HouseRoof::Hip,
        front_gable: false,
        pitch: 0.6,
        centred_door: true,
    };
    let main = house(g, c, 0.0, cv, hw, hd, 3, &look, true);
    let Some(main) = main else {
        mcmansion(g, c, rng);
        return;
    };
    let mc = poly_center(&main);
    for s in [-1.0f32, 1.0] {
        let wing = Look { kind: HouseRoof::Gable, front_gable: true, pitch: 0.7, ..look };
        // [r36-houses fix 2] A path's width from the main block (was 0.8 m:
        // the eaves met).
        let _ = house(g, c, mc.x + s * (hw + EAVE_GAP_WIDE + 5.0), mc.y + 1.5, 5.0, hd * 0.8, 2, &wing, false);
    }
    // Colonnade across the front.
    let front = c.front_face(&main);
    if room(c, &front, -front.len * 0.5, front.len * 0.5, 4.4) {
        let ncol = ((front.len - 2.0) / 2.2) as i32;
        for k in 0..=ncol {
            let t = -front.len * 0.5 + 1.0 + k as f32 * (front.len - 2.0) / ncol.max(1) as f32;
            front.bx(g, f, Stone, t, 3.6, 2.6, Vec3::new(0.6, 7.2, 0.6), WHITE);
        }
        front.bx(g, f, Stone, 0.0, 7.4, 2.6, Vec3::new(front.len, 0.5, 3.4), WHITE);
    }
    // (The steps up to the door are the kit's.)
    // Drive from the gate to a forecourt with a fountain.
    let front_v = -d * 0.5 + 0.5;
    let fore_v = mc.y - hd - 7.0;
    let drive = fit_inside(c, &rect(0.0, (front_v + fore_v) * 0.5, 2.6, ((fore_v - front_v) * 0.5).max(1.0)));
    ground(g, f, Gravel, &drive, 0.05, mix(GRAVEL, WHITE, 0.3));
    let court = ngon(0.0, fore_v, 7.5, 20, 0.0);
    if poly_inside(c, &court) {
        ground(g, f, Gravel, &court, 0.06, mix(GRAVEL, WHITE, 0.3));
        extrude(g, f, Stone, &ngon(0.0, fore_v, 2.6, 16, 0.0), 0.0, 0.6, WHITE);
        extrude(g, f, Glow, &ngon(0.0, fore_v, 2.2, 16, 0.0), 0.6, 0.65, mul(pal.water, 0.9));
        extrude(g, f, Stone, &ngon(0.0, fore_v, 0.35, 8, 0.0), 0.6, 2.6, WHITE);
        extrude(g, f, Stone, &ngon(0.0, fore_v, 1.0, 12, 0.0), 2.0, 2.2, WHITE);
        // Supercars at the door.
        let paints = [[0.55, 0.02, 0.02], [0.9, 0.55, 0.0], [0.02, 0.02, 0.025], [0.85, 0.85, 0.82]];
        for (k, s) in [-4.6f32, 4.6].iter().enumerate() {
            let paint = paints[(k + rng.random_range(0..2)) % paints.len()];
            car(g, c, rng, Vec2::new(*s, fore_v + 1.0), std::f32::consts::FRAC_PI_2, Some(paint));
        }
    }
    for t in [-0.5f32, 0.5] {
        for k in 0..4 {
            let p = Vec2::new(t * 7.0, front_v + 4.0 + k as f32 * (fore_v - front_v - 8.0).max(0.0) / 4.0);
            if c.inside_local(p) {
                tree_in(g, f, pal, p, 7.0, 1.4, mul(pal.foliage, 0.9));
            }
        }
    }
    // Formal garden behind: a grid of low hedges on gravel walks.
    let back_v = main.iter().map(|p| p.y).fold(f32::MIN, f32::max) + 3.0;
    let garden_d = (d * 0.5 - back_v - 3.0).max(0.0);
    if garden_d > 8.0 {
        let gw = (w * 0.5 - 4.0).min(28.0);
        let gpoly = fit_inside(c, &rect(-gw * 0.35, back_v + garden_d * 0.5, gw * 0.55, garden_d * 0.5));
        ground(g, f, Gravel, &gpoly, 0.05, mix(GRAVEL, WHITE, 0.4));
        let gc = poly_center(&gpoly);
        for i in -1..=1 {
            for j in -1..=1 {
                let p = Vec2::new(gc.x + i as f32 * gw * 0.32, gc.y + j as f32 * garden_d * 0.3);
                let bed = rect(p.x, p.y, gw * 0.12, garden_d * 0.1);
                if poly_inside(c, &bed) {
                    extrude(g, f, Foliage, &bed, 0.0, 0.9, mul(pal.foliage, 0.85));
                    extrude(g, f, Foliage, &rect(p.x, p.y, 0.4, 0.4), 0.9, 2.4, mul(pal.foliage, 0.75));
                }
            }
        }
        // Pool and pool house on the other side.
        let pu = gw * 0.42;
        if poly_inside(c, &rect(pu, back_v + 5.0, 6.0, 3.2)) {
            pool(g, c, pu, back_v + 5.0, 10.0, 4.4);
            let ph = fit_inside(c, &rect(pu, back_v + 10.5, 3.2, 2.0));
            if poly_inside(c, &ph) {
                extrude(g, f, Glass, &ph, 0.0, 3.0, mix(pal.glass_dark, WHITE, 0.2));
                extrude(g, f, Stone, &offset_poly(&ph, -0.5), 3.0, 3.3, WHITE);
            }
        }
        // Tennis court at the back.
        let tc = fit_inside(c, &rect(pu, back_v + garden_d - 8.0, 5.5, 11.0));
        if poly_inside(c, &tc) && garden_d > 26.0 {
            ground(g, f, Paving, &tc, 0.07, [0.10, 0.28, 0.20]);
            let tcc = poly_center(&tc);
            f.bx(g, Glow, tcc.x, 0.09, tcc.y, Vec3::new(10.0, 0.02, 0.08), mul(WHITE, 0.6));
            f.bx(g, Matte, tcc.x, 0.5, tcc.y, Vec3::new(10.5, 1.0, 0.05), DARK);
        }
    }
    // Helipad for the very rich, on the lawn to one side.
    let hp = Vec2::new(-(w * 0.5 - 9.0).max(0.0), mc.y);
    if c.tier == Tier::High && poly_inside(c, &ngon(hp.x, hp.y, 6.5, 12, 0.0)) && main.iter().all(|q| q.distance(hp) > 8.0) {
        helipad(g, c, hp, 0.0, 5.5);
    }
    for _ in 0..rng.random_range(6..12) {
        if let Some(p) = c.random_inside(rng, 3.0) {
            if main.iter().all(|q| q.distance(p) > 6.0) && !point_in_polygon(p, &court) && !point_in_polygon(p, &drive) {
                tree_in(g, f, pal, p, rng.random_range(6.0..10.0), rng.random_range(2.5..4.5), pal.foliage);
            }
        }
    }
}

// ── mega hotel ───────────────────────────────────────────────────────────────

/// A hotel grown over its neighbours: a podium with a valet drop-off under
/// a long lit canopy (cars queuing, a valet stand), two or three towers
/// joined by glass sky-bridges, a pool deck on the podium roof and an
/// infinity pool on the tallest tower.
pub fn mega_hotel(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let (w, d) = (c.fw, c.fd);
    yard(g, c, 0.2, Paving, mul(pal.paving, 1.1));
    let fh = c.fh();
    let podium_h = fh * 2.0;
    let pod = fit_inside(c, &offset_poly(&c.poly, 0.5));
    if pod.len() < 3 {
        return;
    }
    let glass = pick(rng, &pal.glass);
    let trim = if c.tier == Tier::High { [0.80, 0.68, 0.40] } else { mul(WHITE, 0.8) };
    extrude(g, f, Concrete, &pod, 0.0, podium_h, mul(pal.concrete(1), 1.05));
    for face in c.faces(&pod) {
        if face.len > 3.0 {
            band_windows(g, c, rng, &face, 0.0, 2, fh);
        }
    }
    // Valet drop-off: a long canopy over the front, cars in line, the stand.
    let front = c.front_face(&pod);
    let cw = (front.len * 0.6).min(28.0);
    let reach = c.reach_out(&front);
    if room(c, &front, -cw * 0.5, cw * 0.5, reach.min(6.0) - 0.3) {
        canopy(g, c, &front, 0.0, 4.2, cw, 6.0, trim);
    }
    if reach > 3.5 && room(c, &front, front.len * 0.32 - 0.6, front.len * 0.32 + 0.6, 1.6) {
        let n = ((front.len * 0.5) / 5.5) as i32;
        for k in 0..n.max(1) {
            let t = -front.len * 0.25 + k as f32 * 5.5;
            let p = front.at(t, 2.2);
            car(g, c, rng, p, front.yaw() - f.yaw(), None);
        }
        let s = front.at(front.len * 0.32, 1.2);
        f.bx(g, Wood, s.x, 0.6, s.y, Vec3::new(0.9, 1.2, 0.6), pal.wood);
        f.bx(g, Glow, s.x, 1.35, s.y, Vec3::new(0.8, 0.3, 0.1), mul(pick(rng, &pal.sign_colors), 1.0));
    }
    entrance(g, c, rng, &front, 0.0, 4.0, 3.4);
    sign_board(g, c, rng, &front, 0.0, podium_h - 1.2, (front.len * 0.4).min(16.0), 1.6);
    // Towers on the podium.
    let towers = if w > 60.0 { 3 } else { 2 };
    let tw = (w / towers as f32 * 0.5 - 4.0).clamp(4.0, 12.0);
    let td = (d * 0.25).clamp(5.0, 12.0);
    let tv = (d * 0.12).min(d * 0.5 - td - 3.0);
    let mut tops: Vec<(Vec2, f32, Vec<Vec2>)> = Vec::new();
    for k in 0..towers {
        let tu = -w * 0.5 + (k as f32 + 0.5) * w / towers as f32;
        let floors = (c.floors as f32 * (0.75 + 0.25 * ((k + 1) % 2) as f32)).max(6.0) as i32;
        let tp = fit_inside(c, &rect(tu, tv, tw, td));
        if !poly_inside(c, &tp) {
            continue;
        }
        let h = podium_h + floors as f32 * fh;
        extrude(g, f, Glass, &tp, podium_h, h, glass);
        curtain_lights(g, c, rng, &tp, podium_h, floors, fh);
        // Trim fins at the corners and a crown.
        for p in &tp {
            f.bx(g, Metal, p.x, (podium_h + h) * 0.5, p.y, Vec3::new(0.4, h - podium_h, 0.4), trim);
        }
        extrude(g, f, Metal, &offset_poly(&tp, -0.2), h, h + 1.2, trim);
        extrude(g, f, Glow, &offset_poly(&tp, 0.3), h + 1.2, h + 1.35, mul(pick(rng, &pal.glow_colors), 0.8));
        tops.push((poly_center(&tp), h, tp));
    }
    // Sky-bridges between neighbouring towers, at two heights.
    for k in 1..tops.len() {
        let (a, ha, _) = &tops[k - 1];
        let (b, hb, _) = &tops[k];
        let span = a.distance(*b) - 2.0 * tw;
        if span <= 0.5 {
            continue;
        }
        let mid = (*a + *b) * 0.5;
        for frac in [0.45f32, 0.8] {
            let y = podium_h + (ha.min(*hb) - podium_h) * frac;
            f.bx(g, Glass, mid.x, y, mid.y, Vec3::new(span + 1.0, 3.0, 4.0), mix(glass, WHITE, 0.25));
            f.bx(g, Glow, mid.x, y - 1.55, mid.y, Vec3::new(span + 1.0, 0.1, 3.6), mul(pal.lamp, 0.7));
        }
    }
    // Pool deck on the podium roof, behind the towers.
    let deck_v = (tv + td + d * 0.5) * 0.5;
    if poly_inside(c, &rect(0.0, deck_v, 6.0, 2.5)) && d * 0.5 - (tv + td) > 7.0 {
        f.bx(g, Paving, 0.0, podium_h + 0.1, deck_v, Vec3::new(14.0, 0.2, 6.0), mul(pal.paving, 1.2));
        f.bx(g, Glow, 0.0, podium_h + 0.25, deck_v, Vec3::new(11.0, 0.1, 3.6), mul(pal.water, 0.8));
        for k in -3..=3 {
            f.bx(g, Panel, k as f32 * 1.7, podium_h + 0.45, deck_v - 2.6, Vec3::new(0.7, 0.3, 1.8), WHITE);
        }
    }
    // Infinity pool on the tallest tower.
    if let Some((p, h, tp)) = tops.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
        let (lo, hi) = bounds(tp);
        let (pw, pd) = ((hi.x - lo.x) * 0.8, (hi.y - lo.y) * 0.5);
        f.bx(g, Glass, p.x, h + 1.5, p.y, Vec3::new(pw + 0.6, 0.6, pd + 0.6), mix(glass, WHITE, 0.3));
        f.bx(g, Glow, p.x, h + 1.85, p.y, Vec3::new(pw, 0.12, pd), mul(pal.water, 0.95));
    }
}

// ── museum ───────────────────────────────────────────────────────────────────

/// A gallery grown into a museum: steps up to a long colonnaded hall
/// with a pediment, a glass dome over the atrium, a new wing (glass for the
/// top tier, a converted brick warehouse below it), banners and a sculpture
/// court with lit abstract pieces.
pub fn museum(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let (w, d) = (c.fw, c.fd);
    yard(g, c, 0.2, Paving, mix(pal.paving, WHITE, 0.25));
    let stone = mix(pal.stone, CREAM, 0.55);
    let fh = 5.0;
    let hall_w = (w * 0.32).clamp(8.0, 26.0);
    let hall_d = (d * 0.25).clamp(7.0, 16.0);
    let hv = -d * 0.5 + 9.0 + hall_d;
    let hall = fit_inside(c, &rect(-w * 0.12, hv, hall_w, hall_d));
    if !poly_inside(c, &hall) {
        super::civic::library(g, c, rng);
        return;
    }
    let h = fh * 2.0;
    extrude(g, f, Stone, &hall, 0.0, h, stone);
    cornice(g, c, &hall, h, 0.8, 0.5, Stone, WHITE);
    let hc = poly_center(&hall);
    let front = c.front_face(&hall);
    // Colonnade and pediment, banners between the columns.
    let n = ((front.len - 2.0) / 2.6) as i32;
    if room(c, &front, -front.len * 0.5, front.len * 0.5, 4.4) {
        for k in 0..=n {
            let t = -front.len * 0.5 + 1.0 + k as f32 * (front.len - 2.0) / n.max(1) as f32;
            front.bx(g, f, Stone, t, h * 0.5, 2.4, Vec3::new(0.8, h, 0.8), WHITE);
        }
        front.bx(g, f, Stone, 0.0, h + 0.3, 2.4, Vec3::new(front.len, 0.6, 3.6), WHITE);
        let pp = front.at(0.0, 2.4);
        let pr = rect(pp.x, pp.y, front.len * 0.5, 1.8);
        loft(g, f, Stone, &pr, &ridge(&pr), h + 0.6, h + 3.4, WHITE);
        for k in 0..n.min(6) {
            let t = -front.len * 0.5 + 2.3 + k as f32 * (front.len - 2.0) / n.max(1) as f32;
            front.decal(g, f, Glow, t, h * 0.6, 3.0, 1.0, 3.6, mul(pick(rng, &pal.sign_colors), 0.7));
        }
    }
    let steps = rect(hc.x, front.mid().y - 6.5, front.len * 0.45, 2.4);
    if poly_inside(c, &offset_poly(&steps, -1.0)) {
        plinth(g, c, &steps, 5, 0.2, 0.6, Stone, WHITE);
    }
    // Dome over the atrium: stacked frustums of glass ribbed with metal.
    let r = (inradius(&hall) * 0.85).clamp(2.0, 9.0);
    let steps = 5;
    for k in 0..steps {
        let a0 = k as f32 / steps as f32 * std::f32::consts::FRAC_PI_2;
        let a1 = (k + 1) as f32 / steps as f32 * std::f32::consts::FRAC_PI_2;
        let (r0, r1) = (r * a0.cos(), (r * a1.cos()).max(0.3));
        let (y0, y1) = (h + 1.0 + r * a0.sin(), h + 1.0 + r * a1.sin());
        // Sides only: the sections meet ring to ring, the first stands on
        // the drum, and only the last is capped.
        let (lo, hi) = (ngon(hc.x, hc.y, r0, 16, 0.0), ngon(hc.x, hc.y, r1, 16, 0.0));
        let glass = mix(pal.glass_dark, WHITE, 0.15);
        band(g, f, Glass, &lo, &hi, y0, y1, glass);
        if k + 1 == steps {
            g.part(Glass).cap(&f.poly3(&hi, y1), glam::Vec3::Y, rgba(glass));
        }
    }
    extrude(g, f, Stone, &ngon(hc.x, hc.y, r + 0.4, 16, 0.0), h, h + 1.0, WHITE);
    f.bx(g, Glow, hc.x, h + 1.0 + r + 0.3, hc.y, Vec3::new(0.6, 0.6, 0.6), mul(pal.lamp, 1.2));
    // The new wing.
    let wu = hc.x + hall_w + (w * 0.5 - hc.x - hall_w) * 0.5;
    let wing = fit_inside(c, &rect(wu, hv + 2.0, ((w * 0.5 - hc.x - hall_w) * 0.5 - 1.0).max(3.0), hall_d * 0.9));
    if poly_inside(c, &wing) {
        if c.tier == Tier::High {
            extrude(g, f, Glass, &wing, 0.0, h * 1.3, mix(pick(rng, &pal.glass), WHITE, 0.2));
            curtain_lights(g, c, rng, &wing, 0.0, 3, h * 1.3 / 3.0);
            extrude(g, f, Metal, &offset_poly(&wing, -0.4), h * 1.3, h * 1.3 + 0.5, WHITE);
        } else {
            extrude(g, f, Brick, &wing, 0.0, h, pick(rng, &pal.brick));
            for face in c.faces(&wing) {
                if face.len > 4.0 {
                    band_windows(g, c, rng, &face, 0.0, 2, fh);
                }
            }
            let we = offset_poly(&wing, -0.3);
            loft(g, f, Metal, &we, &ridge(&we), h, h + 2.0, mul(pal.steel, 0.8));
        }
    }
    // Sculpture court out front.
    for k in 0..rng.random_range(3..6) {
        let p = Vec2::new(-w * 0.35 + k as f32 * 5.0, -d * 0.5 + 4.0);
        if c.inside_local(p) {
            let yaw = rng.random_range(0.0..std::f32::consts::PI);
            f.bx(g, Stone, p.x, 0.4, p.y, Vec3::new(1.4, 0.8, 1.4), WHITE);
            f.bx_yaw(g, Metal, p.x, 2.0, p.y, Vec3::new(0.5, 2.6, 1.6), mul(pal.steel, 1.2), yaw);
            f.bx_yaw(g, Glow, p.x, 3.4, p.y, Vec3::new(0.3, 0.3, 1.8), mul(pick(rng, &pal.glow_colors), 0.6), yaw + 0.8);
        }
    }
    for _ in 0..4 {
        if let Some(p) = c.random_inside(rng, 2.0) {
            if !point_in_polygon(p, &hall) && !point_in_polygon(p, &wing) {
                tree_in(g, f, pal, p, 5.0, 2.0, pal.foliage);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{generate_building, BuildingRules, Extras};
    use crate::palette::Palette;
    use glam::Vec2;
    use nd_sim::estate::{lots_touch, merged_lot, Form};
    use nd_sim::roads::RoadNetwork;
    use nd_sim::zoning::{generate_lots, point_in_polygon, Zone, ZoneId};
    use nd_sim::{LandUse, Lot, Tier};
    use slotmap::SlotMap;

    fn lots(lu: LandUse) -> Vec<Lot> {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-300.0, -40.0), Vec2::new(300.0, -40.0)], 1, 1);
        let zone = Zone { polygon: vec![Vec2::new(-200.0, -30.0), Vec2::new(200.0, -30.0), Vec2::new(200.0, 40.0), Vec2::new(-200.0, 40.0)], land_use: lu };
        let mut lots = SlotMap::with_key();
        generate_lots(ZoneId::default(), &zone, &roads, &mut lots, &[]);
        lots.values().cloned().collect()
    }

    /// Two touching plots that make one compact block.
    fn pair(lu: LandUse) -> (Lot, Lot, Lot) {
        let all = lots(lu);
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                if lots_touch(a, b) {
                    if let Some(m) = merged_lot(a, &[b]) {
                        return (a.clone(), b.clone(), m);
                    }
                }
            }
        }
        panic!("no touching pair among {} plots", all.len());
    }

    fn points_in(g: &crate::surface::Geometry, poly: &[Vec2]) -> usize {
        g.iter().map(|(_, m)| m.positions.iter().filter(|p| point_in_polygon(Vec2::new(p[0], p[2]), poly)).count()).sum()
    }

    /// A building over merged plots is one building drawn on their combined
    /// footprint: geometry stands on both plots and stays within the merged
    /// outline (an oil field without a fence between its wells, a works or
    /// a hotel across the seam, one house over two gardens).
    #[test]
    fn merged_plots_are_drawn_as_one_building() {
        let rules = BuildingRules::default();
        let pal = Palette::default();
        for (lu, extras) in [
            (LandUse::Industrial, Extras { business: Some(nd_sim::BusinessKind::OilWell), ..Extras::default() }),
            (LandUse::Industrial, Extras { form: Some(Form::Merged), ..Extras::default() }),
            (LandUse::Commercial, Extras { business: Some(nd_sim::BusinessKind::Hotel), form: Some(Form::MegaHotel), ..Extras::default() }),
            (LandUse::Residential, Extras { form: Some(Form::McMansion), ..Extras::default() }),
            (LandUse::Residential, Extras { form: Some(Form::Mansion), ..Extras::default() }),
        ] {
            let (a, b, m) = pair(lu);
            assert!(m.area() >= (a.area() + b.area()) * 0.99, "the footprint covers both plots");
            let g = generate_building(&m, lu, 3, Tier::High, 1.0, 7, &rules, &pal, &extras);
            assert!(g.triangle_count() > 0);
            assert!(points_in(&g, &a.polygon) > 20 && points_in(&g, &b.polygon) > 20, "{lu:?} {:?}: drawn on both plots", extras.form);
            let outside: usize = g
                .iter()
                .map(|(_, m2)| m2.positions.iter().filter(|p| {
                    let q = Vec2::new(p[0], p[2]);
                    !point_in_polygon(q, &m.polygon) && nd_sim::geom::distance_to_outline(q, &m.polygon) > 1.2
                }).count())
                .sum();
            assert_eq!(outside, 0, "{lu:?} {:?}: nothing beyond the merged plot", extras.form);
        }
    }
}
