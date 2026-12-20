//! [subway] Metro entrances and the Central Station.
//!
//! A metro station shows nothing of itself at street level but its
//! entrance: a paved plaza with a stairwell going down under an arched
//! glass canopy, a pylon with the lit M, benches, bike racks, trees. The
//! platform is underground and drawn by the app in the Underground view
//! (`nd_procgen::subway`).
//!
//! The Central Station is the city's grand terminus: a hall under a
//! barrel-vaulted glass roof on steel ribs, a stone front pavilion with a
//! great clock and the name in neon, a clock tower, a bus terminal under
//! saw-tooth canopies at one end, a metro entrance in the forecourt, and
//! long canopied platforms along the track (the railway station's own,
//! `rail::platform`).

use super::civic_kit as ck;
use super::parts::*;
use super::{Ctx, Face, Frame};
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;
use std::f32::consts::PI;

/// Neon for the metro sign: the M and the line band.
pub const METRO_CYAN: [f32; 3] = [0.25, 1.5, 1.9];
pub const NEON_MAGENTA: [f32; 3] = [1.9, 0.25, 1.35];
pub const NEON_AMBER: [f32; 3] = [1.9, 1.05, 0.25];

/// [cable] A cable car station's lot: paved, with bollards, benches, a
/// lamp and a tree or two round the edge; the middle is left clear for the
/// station hall the app draws over it.
pub fn cable_plaza(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    ground(g, f, Paving, &offset_poly(&c.lot_poly, 0.3), 0.04, mul(pal.paving, 0.95));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    // Bollards along the front, a lamp at each front corner.
    let face = c.front_face(&offset_poly(&c.lot_poly, 0.3));
    let n = ((face.len - 4.0) / 2.2).floor().max(0.0) as i32;
    for k in 0..n {
        let p = face.at(2.0 + k as f32 * 2.2, -0.9);
        if c.inside_local(p) {
            f.bx(g, Matte, p.x, 0.45, p.y, Vec3::new(0.16, 0.9, 0.16), mul(pal.steel, 0.7));
        }
    }
    for p in [Vec2::new(lo.x + 1.2, lo.y + 1.2), Vec2::new(hi.x - 1.2, lo.y + 1.2)] {
        let p = clamp_into(&c.poly, p);
        lamp_post(g, f, p, 5.5, pal.lamp);
    }
    // Benches and planted trees along the back, out of the hall's way.
    for k in 0..3 {
        let p = clamp_into(&c.poly, Vec2::new(lo.x + w * (0.2 + 0.3 * k as f32), hi.y - 1.6));
        if c.inside_local(p) && d > 16.0 {
            if k == 1 {
                let wp = f.to_world(p.x, p.y);
                bench_world(g, wp, f.yaw(), pal.wood, CHARCOAL);
            } else {
                tree_in(g, f, pal, p, 4.5 + rng.random_range(0.0..2.0), 1.6, pal.foliage);
            }
        }
    }
    // [r41-civic] A plaza people wait on: a ticket machine and a route map
    // by the front corner lamp, bins and bike hoops along the front, gum
    // and litter, the paving's joints (near), and the forecourt furniture
    // where it fits clear of the hall in the middle.
    ck::paving_joints(g, c, &offset_poly(&c.lot_poly, 0.3), 0.045, 1.5, 0xC10);
    let yaw = f.dir3(face.tangent);
    let yaw = yaw.z.atan2(yaw.x);
    for (k, s) in [-1.0f32, 1.0].iter().enumerate() {
        let p = face.at(*s * (face.len * 0.5 - 3.2), -2.4);
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 2.0 || d < 12.0 {
            continue;
        }
        let w = f.to_world(p.x, p.y);
        if k == 0 {
            // The machine in the base mesh with its lit screen (the body in
            // the mid band left the screen floating past 700 m).
            face.bx(g, f, Metal, *s * (face.len * 0.5 - 3.2), 0.85, -2.4, Vec3::new(0.8, 1.7, 0.45), mul(pal.steel, 0.8));
            face.decal(g, f, Glow, *s * (face.len * 0.5 - 3.2), 1.25, -2.4 + 0.237, 0.5, 0.35, mul(METRO_CYAN, 0.5));
        } else {
            crate::props::info_board(g, w, yaw, [0.1, 0.12, 0.14], true, c.seed ^ 0xC11);
        }
        let b = p + face.tangent * -*s * 1.6;
        crate::props::bin(g, f.to_world(b.x, b.y), mul(pal.steel, 0.5));
        crate::props::litter(g, f.to_world(b.x, b.y), 1.4, 4, c.seed ^ 0xC12 ^ k as u64);
    }
    if face.len > 14.0 {
        let p = face.at(0.0, -2.2);
        if c.inside_local(p) {
            crate::props::bike_hoops(g, f.to_world(p.x, p.y), Vec2::new(f.dir3(face.tangent).x, f.dir3(face.tangent).z), 4, 0.5, pal.steel, c.seed ^ 0xC13);
        }
    }
}

/// A small entrance on its plaza.
pub fn metro_entrance(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    // The whole lot is a paved plaza.
    ground(g, f, Paving, &offset_poly(&c.lot_poly, 0.3), 0.04, mul(pal.paving, 1.15));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    // The stairs run back from the street, so people walk straight in.
    let at = Vec2::new((lo.x + hi.x) * 0.5, lo.y + (d * 0.4).clamp(3.5, 9.0));
    let long = w < d;
    let turn = if long { 0.0 } else { PI * 0.5 };
    let len = (d.min(w) * 0.6).clamp(4.0, 7.0);
    // The canopy where it fits: as laid out, shorter, turned, or in the
    // lot's deep middle; on a scrap of a lot only the pylon shows.
    let anchor = interior_anchor(&c.lot_poly);
    let tries = [(at, turn, len), (at, turn, 4.0), (at, turn + PI * 0.5, 4.0), (anchor, turn, 4.0), (anchor, turn + PI * 0.5, 4.0), (anchor, turn, 3.0)];
    let mut taken: Vec<Vec2> = Vec::new();
    let pylon = clamp_into(&c.poly, Vec2::new(lo.x + w * 0.2, lo.y + 1.2));
    let lamp = clamp_into(&c.poly, Vec2::new(hi.x - 1.0, lo.y + 1.0));
    if let Some(&(p, t, l)) = tries.iter().find(|(p, t, l)| kiosk_fits(c, *p, *t, *l)) {
        kiosk(g, f, p, t, l, pal);
        // [r41-civic] Yellow tactile paving across the head of the stairs
        // (near).
        let (sin, cos) = t.sin_cos();
        let h = p + Vec2::new(0.45 * sin, -0.45 * cos);
        g.lod(Lod::Near, |g| f.flat(g, Matte, h.x, 0.047, h.y, 2.9, 0.4, t, [0.7, 0.55, 0.08]));
        taken = entrance_works(g, c, p, t, l, &[pylon, lamp, pylon + Vec2::new(1.6, 0.3)]);
    }
    // The pylon by the kerb: the M that says "metro" from down the street.
    metro_pylon(g, f, pylon, 5.6, pal);
    // Benches, a bin and trees where there is room.
    for s in [-1.0f32, 1.0] {
        let p = clamp_into(&c.poly, at + Vec2::new(s * (w * 0.32).max(2.5), 0.5));
        if c.inside_local(p) && p.distance(at) > 2.4 && taken.iter().all(|q| q.distance(p) > 2.6) {
            let wp = f.to_world(p.x, p.y);
            bench_world(g, wp, f.yaw() + PI * 0.5, pal.wood, CHARCOAL);
        }
    }
    let back = Vec2::new((lo.x + hi.x) * 0.5, hi.y - 2.0);
    if d > 12.0 && c.inside_local(back) {
        for k in 0..3 {
            let p = back + Vec2::new((k as f32 - 1.0) * (w * 0.3), 0.0);
            if c.inside_local(p) && p.distance(at) > 4.0 && taken.iter().all(|q| q.distance(p) > 3.0) {
                tree_in(g, f, pal, p, 5.0 + rng.random_range(0.0..2.0), 1.8, pal.foliage);
            }
        }
    }
    // [bike-parking] The bike racks are the city's (`render/bike_racks.rs`,
    // live, with the bikes the sim parks there), not drawn into the mesh.
    lamp_post(g, f, lamp, 5.0, pal.lamp);
    // [r41-civic] The street grain: a lit network map on its stand beside
    // the pylon (its frame mid), a bin by each bench, bollards along the
    // curb, worn and patched paving slabs (near).
    let map = clamp_into(&c.poly, pylon + Vec2::new(1.6, 0.3));
    if c.inside_local(map) && map.distance(at) > 2.2 && taken.iter().all(|q| q.distance(map) > 2.4) {
        f.bx(g, Metal, map.x, 1.15, map.y, Vec3::new(1.3, 2.3, 0.14), mul(CHARCOAL, 1.4));
        for side in [-1.0f32, 1.0] {
            f.bx(g, Glow, map.x, 1.3, map.y + side * 0.081, Vec3::new(1.1, 1.5, 0.01), mul([0.75, 0.78, 0.8], 0.55));
        }
        f.bx(g, Glow, map.x, 2.18, map.y - 0.081, Vec3::new(1.1, 0.14, 0.01), METRO_CYAN);
    }
    for s in [-1.0f32, 1.0] {
        let p = clamp_into(&c.poly, at + Vec2::new(s * (w * 0.32).max(2.5) + s * 1.3, 0.5));
        if c.inside_local(p) && p.distance(at) > 2.4 && taken.iter().all(|q| q.distance(p) > 2.2) {
            crate::props::bin(g, f.to_world(p.x, p.y), mul(CHARCOAL, 1.5));
        }
    }
    let curb = c.front_face(&offset_poly(&c.lot_poly, 0.3));
    let n = ((curb.len - 3.0) / 1.8).floor().max(0.0) as i32;
    g.lod(Lod::Near, |g| {
        for k in 0..n {
            let p = curb.at(-curb.len * 0.5 + 1.5 + k as f32 * 1.8, -0.5);
            if c.inside_local(p) && p.distance(pylon) > 1.2 && p.distance(at) > 2.4 {
                g.part(Metal).cylinder(f.to_world(p.x, p.y), 0.1, 0.09, 0.04, 0.95, 8, rgba(mul(pal.steel, 0.6)));
            }
        }
        let wear = 0.3 + c.wear;
        for k in 0..(4.0 + 10.0 * wear) as u64 {
            let q = Vec2::new(lo.x + w * nd_sim::hash::mix01(c.seed, 0x3E7 ^ k << 4), lo.y + d * nd_sim::hash::mix01(c.seed, 0x3E8 ^ k << 4));
            if c.inside_local(q) && q.distance(at) > 2.5 && distance_to_boundary(q, &c.lot_poly) > 0.8 {
                let col = mul(pal.paving, 0.8 + 0.5 * nd_sim::hash::mix01(c.seed, 0x3E9 ^ k << 4));
                f.flat(g, Paving, q.x, 0.043 + 0.0004 * (k % 4) as f32, q.y, 0.6, 0.6, 0.0, col);
            }
        }
    });
}

/// [r41-civic] What a real metro entrance has round its stairwell, so it
/// reads as built from a few blocks (it was a glass canopy on a flat
/// plaza): granite cheek walls under the balustrades with their copings
/// (mid), a dark granite border round the well's head (mid), deep steel
/// fascias along the canopy (mid), the station's name lit on a panel under
/// the canopy's front, and beside the stairs a glass lift with its steel
/// frame or a vent shaft with its louvers (hashed: both where they fit,
/// one where one does), so two entrances are not alike.
/// Returns where the lift and the vent stand (lot-local; 2.2 m clear round
/// each), so the benches and bins keep out of them.
fn entrance_works(g: &mut Geometry, c: &Ctx, at: Vec2, turn: f32, len: f32, avoid: &[Vec2]) -> Vec<Vec2> {
    let mut taken = Vec::new();
    let f = &c.frame;
    let pal = c.palette;
    let (sin, cos) = turn.sin_cos();
    let rot = |u: f32, v: f32| at + Vec2::new(u * cos - v * sin, u * sin + v * cos);
    let granite = mix(pal.stone, [0.33, 0.33, 0.35], 0.6);
    let coping = mul(granite, 1.3);
    g.lod(Lod::Mid, |g| {
        // Cheek walls outside the glass, the back wall across the end.
        for s in [-1.0f32, 1.0] {
            let m = rot(s * 1.72, len * 0.5);
            f.bx_yaw(g, Stone, m.x, 0.4, m.y, Vec3::new(0.36, 0.8, len + 0.08), granite, turn);
            f.bx_yaw(g, Stone, m.x, 0.84, m.y, Vec3::new(0.46, 0.08, len + 0.18), coping, turn);
        }
        let b = rot(0.0, len + 0.22);
        f.bx_yaw(g, Stone, b.x, 0.4, b.y, Vec3::new(3.8, 0.8, 0.36), granite, turn);
        f.bx_yaw(g, Stone, b.x, 0.84, b.y, Vec3::new(3.9, 0.08, 0.46), coping, turn);
        // The well head's border, a step of dark granite slabs.
        let hd = rot(0.0, -0.55);
        f.flat(g, Stone, hd.x, 0.052, hd.y, 4.4, 0.7, turn, mul(granite, 0.85));
        // The canopy's fascias, 30 cm deep under the arch's springing.
        for s in [-1.0f32, 1.0] {
            let m = rot(s * 1.85, len * 0.5);
            f.bx_yaw(g, Metal, m.x, 2.45, m.y, Vec3::new(0.12, 0.3, len), mul(pal.steel, 0.55), turn);
        }
    });
    // The station's name under the canopy's front, lit.
    const NAMES: [&str; 8] = ["CENTRAL", "MARKET ST", "HARBOR", "CIVIC CTR", "UNION SQ", "5TH AVE", "RIVERSIDE", "CANAL ST"];
    let name = NAMES[(ck::h01(c, 0x3E0) * NAMES.len() as f32) as usize % NAMES.len()];
    let front = Face::new(rot(-1.85, -0.1), rot(1.85, -0.1), Vec2::new(sin, -cos));
    front.bx(g, f, Metal, 0.0, 2.42, -0.05, Vec3::new(3.7, 0.36, 0.1), DARK);
    ck::lettering(g, c, &front, 0.0, 2.42, 0.01, (name.len() as f32 * 0.3).min(3.3), 0.24, name, [1.6, 1.6, 1.55], true);
    // Beside the stairs: a lift and a vent shaft, on either side.
    let lift_side = if ck::h01(c, 0x3E1) < 0.5 { -1.0f32 } else { 1.0 };
    let want_vent = ck::h01(c, 0x3E2) < 0.65;
    let free = |p: Vec2, r: f32| c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > r && avoid.iter().all(|q| q.distance(p) > r + 0.8);
    let lift = rot(lift_side * 3.4, len * 0.45);
    let mut built = false;
    if free(lift, 1.8) {
        built = true;
        taken.push(lift);
        let glass = mul(pick_glass(pal), 1.15);
        f.bx_yaw(g, Glass, lift.x, 1.7, lift.y, Vec3::new(2.0, 3.4, 2.0), glass, turn);
        f.bx_yaw(g, Metal, lift.x, 3.5, lift.y, Vec3::new(2.3, 0.24, 2.3), mul(pal.steel, 0.6), turn);
        g.lod(Lod::Mid, |g| {
            for (u, v) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let q = rot(lift_side * 3.4 + u * 1.0, len * 0.45 + v * 1.0);
                f.bx_yaw(g, Metal, q.x, 1.7, q.y, Vec3::new(0.14, 3.4, 0.14), mul(pal.steel, 0.7), turn);
            }
            for y in [0.12f32, 1.15] {
                f.bx_yaw(g, Metal, lift.x, y, lift.y, Vec3::new(2.06, 0.08, 2.06), mul(pal.steel, 0.7), turn);
            }
        });
        // The lift's doors face the street; its call light.
        let lf = Face::new(rot(lift_side * 3.4 - 0.6, len * 0.45 - 1.0), rot(lift_side * 3.4 + 0.6, len * 0.45 - 1.0), Vec2::new(sin, -cos));
        lf.decal(g, f, Metal, 0.0, 1.1, 0.02, 1.0, 2.1, mul(pal.steel, 0.9));
        lf.decal(g, f, Glow, 0.75, 1.2, 0.03, 0.12, 0.2, mul(METRO_CYAN, 0.6));
    }
    let vent = rot(-lift_side * 3.6, len * 0.55);
    if (want_vent || !built) && free(vent, 1.4) {
        let conc = mul(pal.concrete(0), 0.9);
        taken.push(vent);
        f.bx_yaw(g, Concrete, vent.x, 0.7, vent.y, Vec3::new(1.6, 1.4, 3.2), conc, turn);
        f.bx_yaw(g, Concrete, vent.x, 1.45, vent.y, Vec3::new(1.75, 0.1, 3.35), mul(conc, 1.1), turn);
        g.lod(Lod::Mid, |g| {
            // Grilles on both long sides, rust under them (near).
            for s in [-1.0f32, 1.0] {
                let q = rot(-lift_side * 3.6 + s * 0.81, len * 0.55);
                f.bx_yaw(g, Metal, q.x, 0.8, q.y, Vec3::new(0.04, 0.9, 2.7), mul(CHARCOAL, 1.3), turn);
            }
        });
        g.lod(Lod::Near, |g| {
            for s in [-1.0f32, 1.0] {
                let vf = Face::new(rot(-lift_side * 3.6 + s * 0.8, len * 0.55 - 1.6), rot(-lift_side * 3.6 + s * 0.8, len * 0.55 + 1.6), rot_dir(turn) * s);
                for k in 0..7 {
                    vf.decal(g, f, Metal, 0.0, 0.42 + k as f32 * 0.12, 0.03, 2.6, 0.035, mul(pal.steel, 0.45));
                }
                ck::soft_streak(g, f, &vf, Concrete, 0.0, 0.34, 0.3, 2.4, 0.012, mix(conc, [0.4, 0.24, 0.14], 0.5), conc);
            }
        });
    }
    taken
}

/// The stairwell down to the platform: a dark slot with steps, glass
/// balustrades and an arched glass canopy over it, its edge lit in the
/// metro's cyan. `at` is the head of the stairs (lot-local), `turn` the
/// extra yaw (0: the stairs run inward from the street), `len` their run.
pub fn kiosk(g: &mut Geometry, f: &Frame, at: Vec2, turn: f32, len: f32, pal: &crate::palette::Palette) {
    let (sin, cos) = turn.sin_cos();
    let rot = |u: f32, v: f32| at + Vec2::new(u * cos - v * sin, u * sin + v * cos);
    let half_w = 1.5;
    // The well: a dark floor with lighter treads stepping down out of sight.
    let mid = rot(0.0, len * 0.5);
    f.flat(g, Matte, mid.x, 0.06, mid.y, half_w * 2.0, len, turn + PI * 0.5, DARK);
    let treads = (len / 0.6) as i32;
    for k in 0..treads {
        let p = rot(0.0, 0.3 + k as f32 * 0.6);
        let shade = 0.55 - 0.4 * k as f32 / treads.max(1) as f32;
        f.flat(g, Concrete, p.x, 0.07, p.y, half_w * 1.9, 0.12, turn, mul(pal.concrete(0), shade));
    }
    // Glass balustrades on three sides with steel caps.
    let glass = mul(pick_glass(pal), 1.1);
    for s in [-1.0f32, 1.0] {
        let a = rot(s * half_w, 0.0);
        let b = rot(s * half_w, len);
        let (wa, wb) = (f.to_world(a.x, a.y), f.to_world(b.x, b.y));
        g.part(Glass).path_box(&[wa, wb], 0.0, 0.08, 0.0, 1.1, rgba(glass));
        g.part(Metal).path_box(&[wa, wb], 0.0, 0.12, 1.1, 1.18, rgba(mul(pal.steel, 1.1)));
    }
    let (ba, bb) = (rot(-half_w, len), rot(half_w, len));
    let (wa, wb) = (f.to_world(ba.x, ba.y), f.to_world(bb.x, bb.y));
    g.part(Glass).path_box(&[wa, wb], 0.0, 0.08, 0.0, 1.1, rgba(glass));
    // The canopy: posts and an arched glass roof along the stairs.
    let (span, rise, base) = (half_w + 0.35, 1.1, 2.6);
    for v in [0.2, len - 0.2] {
        for s in [-1.0f32, 1.0] {
            let p = rot(s * span, v);
            f.bx(g, Metal, p.x, base * 0.5, p.y, Vec3::new(0.14, base, 0.14), mul(pal.steel, 0.8));
        }
    }
    let a3 = |u: f32, y: f32, v: f32| {
        let p = rot(u, v);
        f.at(p.x, y, p.y)
    };
    vault(g, Glass, rgba(mul(glass, 0.9)), 6, span, rise, base, 0.0, len, &a3);
    // Ribs at both ends and the lit edge.
    for v in [0.0, len] {
        rib(g, Metal, rgba(mul(pal.steel, 0.7)), 6, span, rise, base, v, 0.1, &a3);
    }
    let (e0, e1) = (a3(-span, base, 0.0), a3(-span, base, len));
    g.part(Glow).beam(e0, e1, 0.08, rgba(METRO_CYAN));
    let (e0, e1) = (a3(span, base, 0.0), a3(span, base, len));
    g.part(Glow).beam(e0, e1, 0.08, rgba(METRO_CYAN));
    // The M over the head of the stairs, facing the street.
    // Facing the street: the stairs run away from it along +v.
    let m = rot(0.0, -0.05);
    let face = Face::new(m - rot_dir(turn), m + rot_dir(turn), Vec2::new(sin, -cos));
    neon_text(g, f, &face, "M", 0.0, base + rise * 0.45, 0.7, 0.05, METRO_CYAN);
}

/// Whether a kiosk at `at` turned `turn` with stairs `len` long stands
/// wholly on the lot, canopy included.
pub fn kiosk_fits(c: &Ctx, at: Vec2, turn: f32, len: f32) -> bool {
    let (sin, cos) = turn.sin_cos();
    let rot = |u: f32, v: f32| at + Vec2::new(u * cos - v * sin, u * sin + v * cos);
    let w = 1.5 + 0.5;
    poly_inside(c, &[rot(-w, -0.4), rot(w, -0.4), rot(w, len + 0.4), rot(-w, len + 0.4)])
}

fn rot_dir(turn: f32) -> Vec2 {
    Vec2::new(turn.cos(), turn.sin())
}

fn pick_glass(pal: &crate::palette::Palette) -> [f32; 3] {
    pal.glass.first().copied().unwrap_or([0.3, 0.45, 0.55])
}

/// A tall dark pylon with the lit M in a ring at the top.
pub fn metro_pylon(g: &mut Geometry, f: &Frame, p: Vec2, h: f32, pal: &crate::palette::Palette) {
    // [w1-render] A lit cube with the M on all four sides, big enough to
    // find an entrance from the usual height over the city (it was a
    // 1.3 m board, two-sided, a speck from more than a block away).
    let k = 2.0;
    let half = k * 0.5;
    f.bx(g, Panel, p.x, h * 0.5, p.y, Vec3::new(0.5, h, 0.5), mul(CHARCOAL, 1.2));
    f.bx(g, Panel, p.x, h + half, p.y, Vec3::new(k, k, k), DARK);
    for n in [Vec2::new(0.0, -1.0), Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0)] {
        let right = Vec2::new(-n.y, n.x);
        let c = p + n * half;
        let face = Face::new(c - right * (half - 0.1), c + right * (half - 0.1), n);
        neon_text(g, f, &face, "M", 0.0, h + half, k * 0.62, 0.08, METRO_CYAN);
    }
    // Cyan rims top and bottom, and the lamp under the cube.
    for y in [h + 0.06, h + k - 0.06] {
        f.bx(g, Glow, p.x, y, p.y, Vec3::new(k + 0.1, 0.12, k + 0.1), mul(METRO_CYAN, 0.8));
    }
    f.bx(g, Glow, p.x, h - 0.4, p.y, Vec3::new(0.52, 0.18, 0.52), mul(pal.lamp, 0.8));
}

/// A barrel vault of `segs` facets: across `-span..span` (local u) rising
/// `rise` above `base`, from `v0` to `v1` along the axis. Both faces drawn.
#[allow(clippy::too_many_arguments)]
fn vault(g: &mut Geometry, s: Surface, color: [f32; 4], segs: usize, span: f32, rise: f32, base: f32, v0: f32, v1: f32, at: &dyn Fn(f32, f32, f32) -> Vec3) {
    let arc = |k: usize| {
        let t = PI * k as f32 / segs as f32;
        (-span * t.cos(), base + rise * t.sin())
    };
    for k in 0..segs {
        let (u0, y0) = arc(k);
        let (u1, y1) = arc(k + 1);
        let q = [at(u0, y0, v0), at(u1, y1, v0), at(u1, y1, v1), at(u0, y0, v1)];
        g.part(s).quad(q, color);
        g.part(s).quad([q[0], q[3], q[2], q[1]], color);
    }
}

/// One rib of a vault at `v`, a bar `thick` square.
#[allow(clippy::too_many_arguments)]
fn rib(g: &mut Geometry, s: Surface, color: [f32; 4], segs: usize, span: f32, rise: f32, base: f32, v: f32, thick: f32, at: &dyn Fn(f32, f32, f32) -> Vec3) {
    for k in 0..segs {
        let t0 = PI * k as f32 / segs as f32;
        let t1 = PI * (k + 1) as f32 / segs as f32;
        g.part(s).beam(at(-span * t0.cos(), base + rise * t0.sin(), v), at(-span * t1.cos(), base + rise * t1.sin(), v), thick, color);
    }
}

/// Strokes of a tiny neon font on a 2 by 4 grid (x 0..2, y 0..4, y up).
fn glyph(ch: char) -> &'static [[f32; 4]] {
    match ch {
        'A' => &[[0.0, 0.0, 0.0, 3.0], [0.0, 3.0, 1.0, 4.0], [1.0, 4.0, 2.0, 3.0], [2.0, 3.0, 2.0, 0.0], [0.0, 2.0, 2.0, 2.0]],
        'B' => &[[0.0, 0.0, 0.0, 4.0], [0.0, 4.0, 1.5, 4.0], [1.5, 4.0, 2.0, 3.0], [2.0, 3.0, 1.5, 2.0], [0.0, 2.0, 1.5, 2.0], [1.5, 2.0, 2.0, 1.0], [2.0, 1.0, 1.5, 0.0], [1.5, 0.0, 0.0, 0.0]],
        'C' => &[[2.0, 4.0, 0.0, 4.0], [0.0, 4.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0]],
        'E' => &[[2.0, 4.0, 0.0, 4.0], [0.0, 4.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0], [0.0, 2.0, 1.5, 2.0]],
        'L' => &[[0.0, 4.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0]],
        'M' => &[[0.0, 0.0, 0.0, 4.0], [0.0, 4.0, 1.0, 2.0], [1.0, 2.0, 2.0, 4.0], [2.0, 4.0, 2.0, 0.0]],
        'N' => &[[0.0, 0.0, 0.0, 4.0], [0.0, 4.0, 2.0, 0.0], [2.0, 0.0, 2.0, 4.0]],
        'O' => &[[0.0, 0.0, 0.0, 4.0], [0.0, 4.0, 2.0, 4.0], [2.0, 4.0, 2.0, 0.0], [2.0, 0.0, 0.0, 0.0]],
        'R' => &[[0.0, 0.0, 0.0, 4.0], [0.0, 4.0, 2.0, 4.0], [2.0, 4.0, 2.0, 2.0], [2.0, 2.0, 0.0, 2.0], [0.6, 2.0, 2.0, 0.0]],
        'T' => &[[0.0, 4.0, 2.0, 4.0], [1.0, 4.0, 1.0, 0.0]],
        'S' => &[[2.0, 4.0, 0.0, 4.0], [0.0, 4.0, 0.0, 2.0], [0.0, 2.0, 2.0, 2.0], [2.0, 2.0, 2.0, 0.0], [2.0, 0.0, 0.0, 0.0]],
        'I' => &[[1.0, 0.0, 1.0, 4.0]],
        'U' => &[[0.0, 4.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0], [2.0, 0.0, 2.0, 4.0]],
        _ => &[],
    }
}

/// Neon letters standing on a face: `text` centred `t` along it, its
/// middle at height `y`, letters `h` tall, `d` proud of the face.
#[allow(clippy::too_many_arguments)]
pub fn neon_text(g: &mut Geometry, f: &Frame, face: &Face, text: &str, t: f32, y: f32, h: f32, d: f32, color: [f32; 3]) {
    let unit = h / 4.0;
    let advance = 3.0 * unit;
    let n = text.chars().count() as f32;
    let start = t - (n * advance - unit) * 0.5;
    let tube = (h * 0.07).clamp(0.05, 0.35);
    for (i, ch) in text.chars().enumerate() {
        let x0 = start + i as f32 * advance;
        // Mirrored about `t`: a face's tangent runs right to left as seen
        // from outside, and the text must read from the street.
        for s in glyph(ch) {
            let a = face.at(2.0 * t - (x0 + s[0] * unit), d);
            let b = face.at(2.0 * t - (x0 + s[2] * unit), d);
            let (ya, yb) = (y - h * 0.5 + s[1] * unit, y - h * 0.5 + s[3] * unit);
            g.part(Glow).beam(f.at(a.x, ya, a.y), f.at(b.x, yb, b.y), tube, rgba(color));
        }
    }
}

/// A clock face on `face`: a bronze rim, a lit dial and two hands.
#[allow(clippy::too_many_arguments)]
pub fn clock(g: &mut Geometry, f: &Frame, face: &Face, t: f32, y: f32, r: f32, d: f32, pal: &crate::palette::Palette) {
    let sides = 20;
    let ring = |rad: f32, dd: f32| -> Vec<Vec3> {
        (0..sides)
            .map(|k| {
                let a = 2.0 * PI * k as f32 / sides as f32;
                let p = face.at(t + rad * a.cos(), dd);
                f.at(p.x, y + rad * a.sin(), p.y)
            })
            .collect()
    };
    let out = f.dir3(face.out);
    g.part(Metal).cap(&ring(r * 1.12, d), out, rgba(pal.bronze));
    g.part(Glow).cap(&ring(r, d + 0.05), out, rgba(mul(pal.window_warm, 1.1)));
    // Hands: ten past ten, the shop-window time.
    let centre = face.at(t, d + 0.1);
    let c3 = f.at(centre.x, y, centre.y);
    for (ang, len) in [(PI * 0.5 + PI / 3.0, 0.55), (PI * 0.5 - PI / 3.0 * 0.5, 0.85)] {
        let p = face.at(t + r * len * ang.cos(), d + 0.1);
        g.part(Matte).beam(c3, f.at(p.x, y + r * len * ang.sin(), p.y), r * 0.08, rgba(DARK));
    }
    // Hour marks.
    for k in 0..12 {
        let a = 2.0 * PI * k as f32 / 12.0;
        let (p0, p1) = (face.at(t + r * 0.8 * a.cos(), d + 0.08), face.at(t + r * 0.93 * a.cos(), d + 0.08));
        g.part(Matte).beam(f.at(p0.x, y + r * 0.8 * a.sin(), p0.y), f.at(p1.x, y + r * 0.93 * a.sin(), p1.y), r * 0.05, rgba(DARK));
    }
}

/// The Central Station.
pub fn central_station(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    ground(g, f, Paving, &offset_poly(&c.lot_poly, 0.3), 0.04, mul(pal.paving, 1.2));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    // The hall takes the left three fifths, the bus terminal the rest.
    let (u0, u1) = (lo.x + w * 0.04, lo.x + w * 0.6);
    let (v0, v1) = (lo.y + d * 0.2, lo.y + d * 0.72);
    let hall = fit_inside(c, &[Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1), Vec2::new(u0, v1)]);
    let (hlo, hhi) = bounds(&hall);
    let hd = hhi.y - hlo.y;
    let wall = (hd * 0.28).clamp(5.0, 11.0);
    let stone = mul(pal.stone, 1.25);
    // Stone base, glass clerestory above it.
    extrude(g, f, Stone, &hall, 0.0, wall * 0.45, stone);
    for face in c.faces(&hall) {
        face.bx(g, f, Glass, 0.0, wall * 0.72, -0.15, Vec3::new(face.len, wall * 0.54, 0.2), pick(rng, &pal.glass));
        let mullions = ((face.len / 4.0) as i32).max(1);
        for k in 0..=mullions {
            let t = -face.len * 0.5 + face.len * k as f32 / mullions as f32;
            face.bx(g, f, Metal, t, wall * 0.72, 0.0, Vec3::new(0.18, wall * 0.54, 0.3), mul(pal.steel, 0.75));
        }
    }
    // [r41-civic] The stone base's windows punched deep under lintels and
    // keystones (a ribbon of glass on the wall before), the stone in
    // courses, rusticated low down.
    let base_h = wall * 0.45;
    let skin = ck::Wall::new(Stone, stone);
    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 1.5;
    spec.h = (base_h - 1.5).clamp(1.2, 2.8);
    spec.spacing = 3.6;
    spec.sill = (base_h - spec.h) * 0.45;
    spec.boarded = 0.0;
    spec.ac = 0.0;
    spec.frame = mul(pal.steel, 0.6);
    for (i, face) in c.faces(&hall).iter().enumerate() {
        if face.len > 8.0 && !face.is_front {
            ck::deep_windows(g, c, rng, face, 0.0, 1, base_h, &spec, skin, 0xC30 ^ (i as u64) << 8);
        }
        ck::wall_finish(g, c, face, 0.0, base_h - 0.1, base_h, skin, 0xC31 ^ (i as u64) << 8);
    }
    cornice(g, c, &hall, wall - 0.4, 0.8, 0.5, Stone, mul(stone, 0.9));
    let rise = station_vault(g, c, rng, &hall, wall);
    // The front pavilion: stone, the great clock, the name in neon.
    let front = c.front_face(&hall);
    let pav_w = (front.len * 0.38).clamp(8.0, 28.0);
    let pav_h = wall + rise * 0.9;
    let pav = fit_inside(c, &rect(front.mid().x, front.mid().y - 1.5, pav_w * 0.5, 4.0));
    extrude(g, f, Stone, &pav, 0.0, pav_h, stone);
    cornice(g, c, &pav, pav_h - 0.6, 1.0, 0.6, Stone, mul(stone, 0.85));
    // [r41-civic] A balustrade on the pavilion's cornice, its stone in
    // courses, the sides' tall windows deep in the wall.
    parapet(g, c, &pav, pav_h, 1.1, 0.35, Stone, mul(stone, 0.95));
    for (i, face) in c.faces(&pav).iter().enumerate() {
        ck::wall_finish(g, c, face, 0.0, pav_h - 0.7, pav_h, skin, 0xC32 ^ (i as u64) << 8);
        if !face.is_front && face.len > 5.0 && face.out.y > -0.5 && face.out.y < 0.5 {
            let n = ((face.len - 2.0) / 3.0).floor().max(1.0) as i32;
            for k in 0..n {
                let t = -(face.len - 2.0) * 0.5 + (k as f32 + 0.5) * (face.len - 2.0) / n as f32;
                let y = (wall * 0.5).max(3.0);
                let hh = (wall * 0.55).min(pav_h - 3.0).max(2.0);
                face.glaze(g, c, t, y, crate::depth::PANE, 1.3, hh, Pane::Lit(mul(pal.window_warm, 0.6)));
                ck::deep_opening(g, c, face, t, y, 1.3, hh, 0.2, mul(stone, 0.85), skin, false);
            }
        }
    }
    let pf = c.front_face(&pav);
    // Three tall arched doorways, lit from inside.
    // [r41-civic] Glazed by day in steel frames and transoms (mid), the
    // hall's light behind them only after dark: by day they were three tan
    // boards under the name.
    for k in [-1.0f32, 0.0, 1.0] {
        let t = k * pf.len * 0.28;
        let (dw, dh) = (pf.len * 0.18, wall * 0.8);
        pf.bx(g, f, Glass, t, wall * 0.42, 0.03, Vec3::new(dw, dh, 0.06), pal.glass_dark);
        let from = g.get(Glow).colors.len();
        // Just in front of the glass, a little smaller (a glow the glass's
        // size shared its planes).
        pf.bx(g, f, Glow, t, wall * 0.42, 0.068, Vec3::new(dw - 0.04, dh - 0.04, 0.006), mul(pal.window_warm, 0.75));
        mark_glow(g, from, NIGHT_MARK);
        pf.bx(g, f, Stone, t, wall * 0.84, 0.15, Vec3::new(pf.len * 0.2, 0.6, 0.3), mul(stone, 0.8));
        g.lod(Lod::Mid, |g| {
            let steel = mul(pal.steel, 0.5);
            let n = (dw / 1.2).round().max(2.0) as i32;
            for j in 0..=n {
                pf.bx(g, f, Metal, t - dw * 0.5 + dw * j as f32 / n as f32, wall * 0.42, 0.12, Vec3::new(0.12, dh, 0.08), steel);
            }
            for y in [wall * 0.02 + 2.6, wall * 0.02 + 2.65 + (dh - 2.6) * 0.5] {
                pf.bx(g, f, Metal, t, y, 0.12, Vec3::new(dw, 0.1, 0.08), steel);
            }
        });
    }
    canopy(g, c, &pf, 0.0, 4.2, pf.len * 0.9, 3.5, mul(pal.steel, 0.9));
    let clock_r = (pav_w * 0.16).clamp(1.2, 3.4);
    clock(g, f, &pf, 0.0, pav_h - clock_r - 1.4, clock_r, 0.12, pal);
    neon_text(g, f, &pf, "CENTRAL", 0.0, wall * 0.98, (pav_w / 9.0).clamp(0.6, 2.6), 0.4, NEON_MAGENTA);
    // A thin cyan frame round the name.
    let nw = pav_w * 0.86;
    let nh = (pav_w / 9.0).clamp(0.6, 2.6) * 1.5;
    for (a, b) in [((-0.5f32, -0.5f32), (0.5f32, -0.5f32)), ((0.5, -0.5), (0.5, 0.5)), ((0.5, 0.5), (-0.5, 0.5)), ((-0.5, 0.5), (-0.5, -0.5))] {
        let pa = pf.at(a.0 * nw, 0.35);
        let pb = pf.at(b.0 * nw, 0.35);
        g.part(Glow).beam(f.at(pa.x, wall * 0.98 + a.1 * nh, pa.y), f.at(pb.x, wall * 0.98 + b.1 * nh, pb.y), 0.1, rgba(METRO_CYAN));
    }
    clock_tower(g, c, &hall, pav_h);
    bus_terminal(g, c, rng, lo, hi);
    // The metro entrance in the forecourt, its pylon by the kerb.
    let mk = clamp_into(&c.poly, Vec2::new(lo.x + w * 0.62 - 3.0, lo.y + 1.0));
    if kiosk_fits(c, mk, 0.0, 5.0) {
        kiosk(g, f, mk, 0.0, 5.0, pal);
    }
    metro_pylon(g, f, clamp_into(&c.poly, Vec2::new(lo.x + w * 0.62 + 0.5, lo.y + 0.8)), 5.0, pal);
    // Taxi rank and lamps along the front.
    let gate = c.front_face(&offset_poly(&c.lot_poly, 0.3));
    for k in 0..3 {
        let p = gate.at(-gate.len * 0.12 + k as f32 * 5.0, -4.0);
        if vehicle_fits(c, p, 0.0, Vehicle::Car) {
            vehicle(g, f, pal, rng, p, 0.0, 0.0, Vehicle::Car, [0.95, 0.75, 0.1]);
        }
    }
    for k in 0..5 {
        lamp_post(g, f, gate.at(-gate.len * 0.45 + gate.len * 0.22 * k as f32, -1.4), 6.0, pal.lamp);
    }
    // Platforms along the track, as at any station.
    super::rail::platform(g, c, rng, poly_center(&hall));
    station_grain(g, c, &hall, wall, &pf, pav_h, &gate);
}

/// The Central Station's vault: ribs every 7 m along the hall, glass
/// between, a neon ridge and glass fans closing its ends. Its rise.
fn station_vault(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, hall: &[Vec2], wall: f32) -> f32 {
    let (f, pal) = (&c.frame, c.palette);
    let (hlo, hhi) = bounds(hall);
    let (hw, hd) = (hhi.x - hlo.x, hhi.y - hlo.y);
    let span = hd * 0.5;
    let rise = (span * 0.75).min(16.0);
    let mid_v = (hlo.y + hhi.y) * 0.5;
    let at = |u: f32, y: f32, v: f32| f.at(v, y, mid_v + u);
    // Local axes: the vault's axis runs along the frame's u; `at(u, y, v)`
    // here takes the arch coordinate first (across the hall, local v).
    let segs = if hd > 20.0 { 10 } else { 6 };
    vault(g, Glass, rgba(mul(pick(rng, &pal.glass), 1.15)), segs, span, rise, wall, hlo.x, hhi.x, &at);
    let ribs = ((hw / 7.0) as i32).max(1);
    for k in 0..=ribs {
        let u = hlo.x + hw * k as f32 / ribs as f32;
        rib(g, Metal, rgba(mul(pal.steel, 0.6)), segs, span, rise, wall, u, 0.45, &at);
    }
    g.part(Glow).beam(at(0.0, wall + rise + 0.25, hlo.x), at(0.0, wall + rise + 0.25, hhi.x), 0.22, rgba(NEON_MAGENTA));
    for s in [-1.0f32, 1.0] {
        g.part(Glow).beam(at(s * span, wall + 0.1, hlo.x), at(s * span, wall + 0.1, hhi.x), 0.12, rgba(METRO_CYAN));
    }
    // Glass fans close the vault's ends. [r41-civic] By day glass (the warm
    // light filled them flat tan), lit only after dark, behind a fan of
    // steel mullions and two arched transoms that read from blocks away.
    let glass = rgba(mul(pal.glass.get((c.seed % pal.glass.len().max(1) as u64) as usize).copied().unwrap_or(pal.glass_dark), 0.9));
    let steel = rgba(mul(pal.steel, 0.55));
    for u in [hlo.x, hhi.x] {
        let sign = if u == hlo.x { -1.0 } else { 1.0 };
        let out = Vec3::new(f.along.x, 0.0, f.along.y) * sign;
        let tint = rgba(mul(pal.window_warm, 0.45));
        let arc = |r: f32, t: f32, d: f32| at(-span * r * t.cos(), wall + rise * r * t.sin(), u + sign * d);
        let from = g.get(Glow).colors.len();
        for k in 0..segs {
            let t0 = PI * k as f32 / segs as f32;
            let t1 = PI * (k + 1) as f32 / segs as f32;
            for (part, d, col) in [(Glow, 0.0f32, tint), (Glass, -0.15, glass)] {
                let centre = at(0.0, wall, u + sign * d);
                let (a, b) = (arc(1.0, t0, d), arc(1.0, t1, d));
                g.part(part).tri_facing(centre, a, b, out, col);
                g.part(part).tri_facing(centre, a, b, -out, col);
            }
        }
        mark_glow(g, from, NIGHT_MARK);
        let hub = at(0.0, wall, u + sign * 0.12);
        for k in 1..segs {
            let t = PI * k as f32 / segs as f32;
            g.part(Metal).beam(hub, arc(1.0, t, 0.12), 0.16, steel);
        }
        for r in [0.45f32, 0.78] {
            for k in 0..segs * 2 {
                let (t0, t1) = (PI * k as f32 / (segs * 2) as f32, PI * (k + 1) as f32 / (segs * 2) as f32);
                g.part(Metal).beam(arc(r, t0, 0.12), arc(r, t1, 0.12), 0.14, steel);
            }
        }
    }
    rise
}

/// The clock tower at the hall's left front corner.
fn clock_tower(g: &mut Geometry, c: &Ctx, hall: &[Vec2], pav_h: f32) {
    let (f, pal) = (&c.frame, c.palette);
    let (hlo, hhi) = bounds(hall);
    let hw = hhi.x - hlo.x;
    let stone = mul(pal.stone, 1.25);
    let tower_s = (hw * 0.08).clamp(4.0, 8.0);
    let tc = clamp_into(&c.poly, Vec2::new(hlo.x + tower_s * 0.5 + 0.5, hlo.y - tower_s * 0.2));
    let tower = fit_inside(c, &rect(tc.x, tc.y, tower_s * 0.5, tower_s * 0.5));
    let tower_h = (pav_h * 1.8).clamp(18.0, 42.0);
    extrude(g, f, Stone, &tower, 0.0, tower_h, mul(stone, 0.95));
    cornice(g, c, &tower, tower_h - 0.6, 0.8, 0.4, Stone, mul(stone, 0.8));
    let skin = ck::Wall::new(Stone, mul(stone, 0.95));
    for (i, face) in c.faces(&tower).iter().enumerate() {
        if face.len > 2.0 {
            clock(g, f, face, 0.0, tower_h - tower_s * 0.55, tower_s * 0.32, 0.1, pal);
            face.bx(g, f, Glow, 0.0, tower_h * 0.5, 0.04, Vec3::new(0.25, tower_h * 0.55, 0.08), NEON_AMBER);
            // [r41-civic] Its stone in courses and a pair of slit windows
            // deep in it every 6 m up, either side of the neon.
            ck::wall_finish(g, c, face, 0.0, tower_h - 0.8, tower_h, skin, 0xC33 ^ (i as u64) << 8);
            let mut y = 5.0;
            // Not where the face stands against the hall (the back and the
            // side toward it, up to the vault's top).
            let inward = face.out.y > 0.5 || face.out.x > 0.5;
            while y < tower_h - tower_s * 0.55 - tower_s * 0.32 - 2.4 {
                if inward && y < pav_h + 1.5 {
                    y += 6.0;
                    continue;
                }
                for s in [-1.0f32, 1.0] {
                    let t = s * face.len * 0.27;
                    face.glaze(g, c, t, y, crate::depth::PANE, 0.55, 2.0, Pane::Dark);
                    ck::deep_opening(g, c, face, t, y, 0.55, 2.0, 0.15, mul(stone, 0.8), skin, true);
                }
                y += 6.0;
            }
        }
    }
    let tcen = poly_center(&tower);
    f.bx(g, Metal, tcen.x, tower_h + 2.0, tcen.y, Vec3::new(tower_s * 0.5, 4.0, tower_s * 0.5), mul(pal.steel, 0.6));
    f.bx(g, Glow, tcen.x, tower_h + 4.2, tcen.y, Vec3::new(tower_s * 0.55, 0.3, tower_s * 0.55), NEON_MAGENTA);
    f.bx(g, Metal, tcen.x, tower_h + 7.0, tcen.y, Vec3::new(0.25, 6.0, 0.25), mul(pal.steel, 0.5));
    aviation_light_local(g, f, pal, tcen.x, tower_h + 10.1, tcen.y, 0.4);
}

/// The bus terminal beside the hall: saw-tooth canopies over drive-through
/// bays, islands with shelters, buses in every other bay.
fn bus_terminal(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, lo: Vec2, hi: Vec2) {
    let (f, pal) = (&c.frame, c.palette);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    let term = fit_inside(c, &rect((lo.x + w * 0.64 + hi.x - 1.0) * 0.5, lo.y + d * 0.4, (hi.x - 1.0 - lo.x - w * 0.64) * 0.5, d * 0.28));
    let (tlo, thi) = bounds(&term);
    let (b0, b1) = (tlo.x, thi.x);
    if b1 - b0 > 10.0 && thi.y - tlo.y > 8.0 && poly_inside(c, &term) {
        let bays = (((b1 - b0) / 7.0) as i32).clamp(1, 8);
        let (bv0, bv1) = (tlo.y, thi.y);
        for k in 0..bays {
            let u = b0 + (k as f32 + 0.5) * (b1 - b0) / bays as f32;
            // Island with a shelter and the bay's lit number post.
            let island = fit_inside(c, &rect(u + 2.4, (bv0 + bv1) * 0.5, 0.8, (bv1 - bv0) * 0.45));
            extrude(g, f, Concrete, &island, 0.0, 0.18, mul(pal.concrete(0), 1.2));
            let ic = poly_center(&island);
            f.bx(g, Glow, ic.x, 2.4, bv0 + 1.5, Vec3::new(0.3, 0.8, 0.3), NEON_AMBER);
            bench_world(g, f.to_world(ic.x, ic.y), f.yaw() + PI * 0.5, pal.wood, CHARCOAL);
            // Bay markings.
            f.flat(g, Glow, u - 0.6, 0.06, (bv0 + bv1) * 0.5, 0.12, (bv1 - bv0) * 0.9, 0.0, mul(NEON_AMBER, 0.5));
            if k % 2 == 0 {
                let p = Vec2::new(u - 0.6, (bv0 + bv1) * 0.5);
                if vehicle_fits(c, p, PI * 0.5, Vehicle::Bus) {
                    let col = pick(rng, &pal.car_colors);
                    vehicle(g, f, pal, rng, p, 0.0, PI * 0.5, Vehicle::Bus, col);
                }
            }
        }
        // The canopy: a saw-tooth of sloping glass on steel columns.
        let teeth = bays;
        for k in 0..teeth {
            let ua = b0 + (b1 - b0) * k as f32 / teeth as f32;
            let ub = b0 + (b1 - b0) * (k + 1) as f32 / teeth as f32;
            let q = [f.at(ua, 6.0, bv0), f.at(ub, 7.6, bv0), f.at(ub, 7.6, bv1), f.at(ua, 6.0, bv1)];
            g.part(Glass).quad(q, rgba(mul(pick_glass(pal), 1.2)));
            g.part(Glass).quad([q[0], q[3], q[2], q[1]], rgba(mul(pick_glass(pal), 1.2)));
            g.part(Metal).beam(f.at(ub, 6.0, bv0), f.at(ub, 7.6, bv0), 0.25, rgba(mul(pal.steel, 0.7)));
            g.part(Metal).beam(f.at(ub, 6.0, bv1), f.at(ub, 7.6, bv1), 0.25, rgba(mul(pal.steel, 0.7)));
            g.part(Metal).beam(f.at(ua, 6.0, bv0), f.at(ub, 6.0, bv0), 0.25, rgba(mul(pal.steel, 0.7)));
            g.part(Metal).beam(f.at(ua, 6.0, bv1), f.at(ub, 6.0, bv1), 0.25, rgba(mul(pal.steel, 0.7)));
            for v in [bv0 + 0.5, bv1 - 0.5] {
                f.bx(g, Metal, ua + 0.3, 3.0, v, Vec3::new(0.35, 6.0, 0.35), mul(pal.steel, 0.7));
            }
        }
        let sign = Face::new(Vec2::new(b0, bv0 - 0.2), Vec2::new(b1, bv0 - 0.2), Vec2::new(0.0, -1.0));
        neon_text(g, f, &sign, "BUS", 0.0, 8.6, 1.2, 0.0, NEON_AMBER);
    }
}

/// [r41-civic] The Central Station's street grain: what a traveler sees
/// from the forecourt.
/// - The front canopy hung from the wall on tie rods, its glazing bars
///   (mid); a departure board under it (lit), two hanging clocks
///   ([`clock`]) over the side doors.
/// - The taxi rank: a lit TAXI sign on a post, the bay box painted yellow,
///   a queue rail for the fares (mid / near).
/// - The way in: way-finding pylons, bins, bike hoops full of bikes, the
///   paving's joints, gum and litter (near).
/// - The building's weather: streaks under the cornices and the stone's
///   rainwater pipes (near).
fn station_grain(g: &mut Geometry, c: &Ctx, hall: &[Vec2], wall: f32, pf: &Face, pav_h: f32, gate: &Face) {
    let (f, pal) = (&c.frame, c.palette);
    let steel = mul(pal.steel, 0.75);
    // The canopy's tie rods and glazing bars.
    let cd = 3.5f32.min(c.reach_out(pf) - 0.2);
    if cd >= 0.5 {
        let w = pf.len * 0.9;
        g.lod(Lod::Mid, |g| {
            for k in 0..5 {
                let t = (k as f32 / 4.0 - 0.5) * w * 0.9;
                let a = pf.at(t, 0.05);
                let b = pf.at(t, cd - 0.2);
                g.part(Metal).beam(f.at(a.x, 7.4, a.y), f.at(b.x, 4.35, b.y), 0.05, rgba(steel));
            }
            let bars = ((w / 1.2) as i32).max(2);
            for k in 0..=bars {
                let t = -w * 0.5 + w * k as f32 / bars as f32;
                pf.bx(g, f, Metal, t, 4.36, cd * 0.5, Vec3::new(0.06, 0.05, cd), steel);
            }
        });
        // The departure board under the canopy, at the middle door.
        pf.bx(g, f, Matte, 0.0, 3.55, cd * 0.35, Vec3::new(3.2, 0.9, 0.12), DARK);
        let board = f.at2(pf.at(0.0, cd * 0.35 + 0.07), 3.55);
        g.part(Glow).decal(board, f.dir3(pf.tangent), Vec3::Y, 3.0, 0.75, f.dir3(pf.out), rgba(mul(NEON_AMBER, 0.6)));
        g.lod(Lod::Near, |g| {
            for s in [-1.4f32, 1.4] {
                let a = pf.at(s, cd * 0.35);
                g.part(Metal).beam(f.at(a.x, 4.0, a.y), f.at(a.x, 4.22, a.y), 0.03, rgba(steel));
            }
        });
        for s in [-1.0f32, 1.0] {
            clock(g, f, pf, s * pf.len * 0.28, 3.3, 0.45, cd * 0.7, pal);
        }
    }
    // The weather on the stone.
    for (i, face) in c.faces(hall).iter().enumerate() {
        let skin = ck::Wall::new(Stone, mul(pal.stone, 1.25));
        ck::coping_streaks(g, c, face, wall * 0.45, 1.2, skin, 0xC20 ^ (i as u64) << 8);
        if !face.is_front && face.len > 8.0 {
            ck::wall_services(g, c, face, wall * 0.45, 0.8, skin, 0xC21 ^ (i as u64) << 8);
        }
    }
    for (i, face) in [pf].iter().enumerate() {
        ck::coping_streaks(g, c, face, pav_h - 0.6, 1.8, ck::Wall::new(Stone, mul(pal.stone, 1.25)), 0xC22 ^ i as u64);
    }
    // The taxi rank: its sign, the bay box and a queue rail.
    let along = f.dir3(gate.tangent);
    let yaw = along.z.atan2(along.x);
    let t0 = -gate.len * 0.12;
    let sp = gate.at(t0 - 3.2, -2.0);
    if c.inside_local(sp) {
        let w = f.to_world(sp.x, sp.y);
        crate::props::sign_post(g, w, yaw, 3.0, 1.0, 0.45, [0.95, 0.8, 0.1], [0.2, 0.2, 0.22]);
        g.part(Glow).decal(f.at2(sp - gate.out * 0.03, 2.78), along, Vec3::Y, 0.8, 0.25, -f.dir3(gate.out), rgba(mul([1.9, 1.5, 0.3], 0.6)));
        let (a, b) = (gate.at(t0 - 2.6, -2.3), gate.at(t0 + 12.4, -2.3));
        g.lod(Lod::Near, |g| {
            if !c.inside_local(a) || !c.inside_local(b) {
                return;
            }
            g.part(Metal).beam(f.at(a.x, 0.95, a.y), f.at(b.x, 0.95, b.y), 0.03, rgba(steel));
            for k in 0..6 {
                let q = a.lerp(b, k as f32 / 5.0);
                g.part(Metal).cylinder(f.to_world(q.x, q.y), 0.025, 0.025, 0.0, 0.95, 4, rgba(steel));
            }
        });
    }
    g.lod(Lod::Mid, |g| {
        let (a, b) = (gate.at(t0 - 2.5, -4.0), gate.at(t0 + 12.5, -4.0));
        for (q, l, wd) in [(a.lerp(b, 0.5) - gate.out * 1.1, 15.0, 0.12), (a.lerp(b, 0.5) + gate.out * 1.1, 15.0, 0.12)] {
            if c.inside_local(q - gate.tangent * 7.6) && c.inside_local(q + gate.tangent * 7.6) {
                g.part(Matte).decal(f.at2(q, 0.06), along, f.dir3(gate.out), l, wd, Vec3::Y, rgba([0.85, 0.7, 0.1]));
            }
        }
    });
    // Way-finding pylons and the forecourt's furniture.
    for (k, s) in [-0.42f32, 0.38].iter().enumerate() {
        let p = gate.at(gate.len * s, -3.0);
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 3.2 {
            continue;
        }
        let w = f.to_world(p.x, p.y);
        g.lod(Lod::Mid, |g| {
            g.part(Panel).boxed(Vec3::new(w.x, 1.3, w.y), Vec3::new(0.9, 2.6, 0.3), yaw, rgba([0.12, 0.14, 0.18]));
        });
        g.part(Glow).decal(f.at2(p - gate.out * 0.16, 2.2), along, Vec3::Y, 0.7, 0.5, -f.dir3(gate.out), rgba(mul(METRO_CYAN, 0.45)));
        ck::paving_joints(g, c, &rect(p.x, p.y, 3.0, 2.0), 0.045, 1.5, 0xC23 ^ k as u64);
    }
    ck::forecourt_furniture(g, c, 2.4, Some(pf.at(0.0, cd.max(0.5) + 2.0)), 0xC24);
}
