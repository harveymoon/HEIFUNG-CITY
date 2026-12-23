//! Street-level society props, drawn by the app from the simulation's
//! state (`nd_sim::homeless`, `nd_sim::trash`): skid row camps (dome tents,
//! tarp lean-tos, shopping carts piled with bags, mattresses, cardboard and
//! a drum fire), the old RVs and vans people live in at the kerb, and the
//! trash that overflows onto the pavement when nobody collects it (wheelie
//! bins or a dumpster with the lids forced up and bags heaped around them).
//!
//! Everything is laid out in world coordinates around a point with an
//! "along" direction (the kerb) and an "out" direction (towards the street),
//! from a seed, so a camp keeps its look as long as its size does not change.

use crate::color::{mix, mul, pick, rgba, DARK};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::rng_for;
use rand::Rng;
use std::f32::consts::TAU;

use crate::depth::{LOT_Y, PAVE_Y};

/// A frame on the ground: `along` the kerb, `out` towards the street.
#[derive(Clone, Copy)]
struct Frame {
    p: Vec2,
    along: Vec2,
    out: Vec2,
    y: f32,
}

impl Frame {
    fn new(p: Vec2, along: Vec2, out: Vec2, y: f32) -> Self {
        let along = along.try_normalize().unwrap_or(Vec2::X);
        let mut out = out.try_normalize().unwrap_or(Vec2::new(-along.y, along.x));
        // Keep `out` square to `along`.
        out = (out - along * out.dot(along)).try_normalize().unwrap_or(Vec2::new(-along.y, along.x));
        Self { p, along, out, y }
    }

    fn at(&self, u: f32, v: f32) -> Vec2 {
        self.p + self.along * u + self.out * v
    }

    fn yaw(&self) -> f32 {
        self.along.y.atan2(self.along.x)
    }

    fn v3(&self, u: f32, v: f32, h: f32) -> Vec3 {
        let q = self.at(u, v);
        Vec3::new(q.x, self.y + h, q.y)
    }
}

fn ring(c: Vec2, r: f32, sides: usize, rot: f32, y: f32) -> Vec<Vec3> {
    MeshData::ngon(c, r, sides, rot, y)
}

/// A dome tent: a low many-sided cone with a rounded top and a dark door.
fn dome_tent(g: &mut Geometry, f: &Frame, u: f32, v: f32, r: f32, h: f32, col: [f32; 3], rng: &mut impl Rng) {
    let c = f.at(u, v);
    let rot = rng.random_range(0.0..TAU);
    let base = ring(c, r, 8, rot, f.y);
    let mid = ring(c, r * 0.72, 8, rot, f.y + h * 0.65);
    let top = ring(c, r * 0.2, 8, rot, f.y + h);
    let m = g.part(Tarp);
    m.frustum(&base, &mid, rgba(col));
    m.frustum(&mid, &top, rgba(mul(col, 0.92)));
    m.cap(&top, Vec3::Y, rgba(mul(col, 0.9)));
    // The door, facing the street, and a guy rope pole.
    let door = f.v3(u, v + r * 0.98, h * 0.3);
    g.part(Matte).boxed(door, Vec3::new(r * 0.7, h * 0.55, 0.05), f.yaw(), rgba(DARK));
}

/// A ridge tent (A-frame) along the kerb.
fn ridge_tent(g: &mut Geometry, f: &Frame, u: f32, v: f32, len: f32, w: f32, h: f32, col: [f32; 3]) {
    let a0 = f.v3(u - len * 0.5, v - w * 0.5, 0.0);
    let a1 = f.v3(u + len * 0.5, v - w * 0.5, 0.0);
    let b0 = f.v3(u - len * 0.5, v + w * 0.5, 0.0);
    let b1 = f.v3(u + len * 0.5, v + w * 0.5, 0.0);
    let r0 = f.v3(u - len * 0.5, v, h);
    let r1 = f.v3(u + len * 0.5, v, h);
    let out3 = Vec3::new(f.out.x, 0.0, f.out.y);
    let al3 = Vec3::new(f.along.x, 0.0, f.along.y);
    let m = g.part(Tarp);
    m.quad_facing([a0, a1, r1, r0], (-out3 + Vec3::Y).normalize(), rgba(col));
    m.quad_facing([b0, b1, r1, r0], (out3 + Vec3::Y).normalize(), rgba(mul(col, 0.9)));
    m.tri_facing(a0, b0, r0, -al3, rgba(mul(col, 0.8)));
    m.tri_facing(a1, b1, r1, al3, rgba(mul(col, 0.8)));
}

/// A tarp strung between two poles and a fence or wall, sloping to the ground.
fn lean_to(g: &mut Geometry, f: &Frame, u: f32, v: f32, w: f32, d: f32, col: [f32; 3]) {
    let hi = 1.5;
    let back = [f.v3(u - w * 0.5, v - d * 0.5, hi), f.v3(u + w * 0.5, v - d * 0.5, hi)];
    let front = [f.v3(u - w * 0.5, v + d * 0.5, 0.25), f.v3(u + w * 0.5, v + d * 0.5, 0.25)];
    let out3 = Vec3::new(f.out.x, 0.0, f.out.y);
    g.part(Tarp).quad_facing([back[0], back[1], front[1], front[0]], (out3 + Vec3::Y).normalize(), rgba(col));
    for k in [-0.5f32, 0.5] {
        let p = f.at(u + w * k, v - d * 0.5);
        g.part(Wood).cylinder(p, 0.04, 0.04, f.y, f.y + hi, 5, rgba(mul([0.45, 0.35, 0.25], 0.8)));
    }
    // A mattress underneath.
    g.part(Matte).boxed(f.v3(u, v - d * 0.1, 0.1), Vec3::new(w * 0.7, 0.18, d * 0.55), f.yaw(), rgba([0.42, 0.38, 0.3]));
}

/// [K31] A cardboard hut: flattened boxes propped into walls (each panel
/// a different brown, a little askew), a plastic sheet or a slab of board
/// over the top weighed down with a tyre or a brick, a doorway left open
/// toward the street.
fn cardboard_hut(g: &mut Geometry, f: &Frame, u: f32, v: f32, pal: &Palette, rng: &mut impl Rng) {
    let (w, d, h) = (rng.random_range(1.4..2.2), rng.random_range(1.1..1.6), rng.random_range(0.8..1.15));
    let yaw = f.yaw();
    let board = |rng: &mut dyn rand::RngCore| -> [f32; 3] { mix(mul(pal.plywood, 1.15), [0.62, 0.5, 0.34], rng.random_range(0.2..0.8)) };
    let t = 0.04;
    // Back and two side walls; the front half open for a door.
    let sag = rng.random_range(0.85..1.0);
    g.part(Wood).boxed(f.v3(u, v - d * 0.5, h * 0.5), Vec3::new(w, h, t), yaw + rng.random_range(-0.05..0.05), rgba(board(rng)));
    for s in [-1.0f32, 1.0] {
        let hh = h * if s < 0.0 { sag } else { 1.0 };
        g.part(Wood).boxed(f.v3(u + s * w * 0.5, v, hh * 0.5), Vec3::new(t, hh, d), yaw + rng.random_range(-0.06..0.06), rgba(board(rng)));
    }
    let door = rng.random_range(0.35..0.55);
    g.part(Wood).boxed(f.v3(u - w * (0.5 - (1.0 - door) * 0.25), v + d * 0.5, h * 0.45), Vec3::new(w * (1.0 - door) * 0.5, h * 0.9, t), yaw, rgba(board(rng)));
    // The lid: a tarp sheet in a camp colour or a slab of board, sloping a
    // little to the back.
    let lid = if rng.random_bool(0.5) { pick(rng, &pal.tarp_colors) } else { mul(board(rng), 0.85) };
    let (a, b) = (f.v3(u, v - d * 0.55, h * sag), f.v3(u, v + d * 0.6, h + 0.05));
    g.part(Tarp).slab(a, b, w + 0.25, 0.03, rgba(lid));
    if rng.random_bool(0.5) {
        let q = f.at(u + w * 0.2, v);
        g.part(Matte).cylinder(q, 0.28, 0.28, f.y + h + 0.03, f.y + h + 0.2, 8, rgba(DARK));
    }
    // A blanket on the floor inside.
    g.part(Matte).boxed(f.v3(u, v - d * 0.1, 0.05), Vec3::new(w * 0.75, 0.1, d * 0.6), yaw, rgba(mix(pick(rng, &pal.tarp_colors), [0.35, 0.32, 0.28], 0.6)));
}

/// A shopping cart heaped with bags.
fn cart(g: &mut Geometry, f: &Frame, u: f32, v: f32, yaw: f32, pal: &Palette, rng: &mut impl Rng) {
    let c = f.at(u, v);
    let (s, co) = yaw.sin_cos();
    let d = Vec2::new(co, s);
    let n = Vec2::new(-s, co);
    let steel = mul(pal.steel, 1.1);
    g.part(Metal).boxed_open(Vec3::new(c.x, f.y + 0.75, c.y), Vec3::new(0.9, 0.5, 0.55), yaw, rgba(steel));
    for (a, b) in [(-0.38f32, -0.22f32), (-0.38, 0.22), (0.38, -0.22), (0.38, 0.22)] {
        let w = c + d * a + n * b;
        g.part(Metal).boxed(Vec3::new(w.x, f.y + 0.3, w.y), Vec3::new(0.04, 0.5, 0.04), yaw, rgba(steel));
        g.part(Matte).boxed(Vec3::new(w.x, f.y + 0.06, w.y), Vec3::new(0.12, 0.12, 0.04), yaw, rgba(DARK));
    }
    let h = c - d * 0.5;
    g.part(Metal).boxed(Vec3::new(h.x, f.y + 1.05, h.y), Vec3::new(0.05, 0.05, 0.6), yaw, rgba(steel));
    // The load: bags and bundles over the top.
    for k in 0..rng.random_range(2..5) {
        let q = c + d * rng.random_range(-0.3..0.3) + n * rng.random_range(-0.15..0.15);
        let col = if rng.random_bool(0.5) { [0.06, 0.06, 0.07] } else { pick(rng, &pal.tarp_colors) };
        g.part(Tarp).boxed(Vec3::new(q.x, f.y + 1.0 + k as f32 * 0.12, q.y), Vec3::new(0.45, 0.35, 0.4), yaw + k as f32, rgba(col));
    }
}

/// Cardboard, a mattress, a camp chair, bags: the clutter round a camp.
fn clutter(g: &mut Geometry, f: &Frame, u: f32, v: f32, pal: &Palette, rng: &mut impl Rng) {
    let yaw = f.yaw() + rng.random_range(-0.4..0.4);
    let q = f.v3(u, v, 0.0);
    match rng.random_range(0..4) {
        0 => {
            // Flattened cardboard and a box or two.
            g.part(Wood).boxed(q + Vec3::Y * 0.02, Vec3::new(1.6, 0.03, 0.9), yaw, rgba(mul(pal.plywood, 0.9)));
            for k in 0..rng.random_range(1..3) {
                let s = rng.random_range(0.35..0.55);
                g.part(Wood).boxed(q + Vec3::new(0.5 * k as f32, s * 0.5, 0.3), Vec3::splat(s), yaw + 0.3 * k as f32, rgba(mul(pal.plywood, 0.8)));
            }
        }
        1 => {
            // An old mattress with a sleeping bag.
            g.part(Matte).boxed(q + Vec3::Y * 0.1, Vec3::new(1.9, 0.18, 0.9), yaw, rgba([0.5, 0.46, 0.36]));
            g.part(Tarp).boxed(q + Vec3::Y * 0.24, Vec3::new(1.5, 0.12, 0.6), yaw, rgba(pick(rng, &pal.tarp_colors)));
        }
        2 => {
            // A folding chair and a crate table.
            let col = pick(rng, &pal.tarp_colors);
            g.part(Tarp).boxed(q + Vec3::Y * 0.45, Vec3::new(0.5, 0.06, 0.5), yaw, rgba(col));
            g.part(Tarp).boxed(q + Vec3::new(0.0, 0.7, 0.0) - Vec3::new(f.out.x, 0.0, f.out.y) * 0.25, Vec3::new(0.5, 0.5, 0.05), yaw, rgba(col));
            g.part(Wood).boxed(q + Vec3::new(f.along.x * 0.7, 0.25, f.along.y * 0.7), Vec3::new(0.5, 0.5, 0.4), yaw, rgba(mul(pal.plywood, 0.7)));
        }
        _ => {
            // Bags in a heap.
            for k in 0..rng.random_range(3..6) {
                let o = Vec3::new(rng.random_range(-0.5..0.5), 0.2 + (k / 3) as f32 * 0.3, rng.random_range(-0.4..0.4));
                let col = if rng.random_bool(0.6) { [0.06, 0.06, 0.07] } else { pick(rng, &pal.tarp_colors) };
                g.part(Tarp).boxed(q + o, Vec3::new(0.5, 0.4, 0.45), yaw + k as f32, rgba(col));
            }
        }
    }
}

/// A camp of `tents` tents around `p`, along `along`, opening towards
/// `out`. On a pavement it is a single file against the lot line; on a
/// vacant lot a loose cluster with a drum fire.
pub fn camp(p: Vec2, along: Vec2, out: Vec2, tents: u8, sidewalk: bool, seed: u64, pal: &Palette) -> Geometry {
    let mut g = Geometry::default();
    let mut rng = rng_for(seed, 0xCA4F);
    let f = Frame::new(p, along, out, if sidewalk { PAVE_Y } else { LOT_Y });
    let n = tents.max(1) as usize;
    let spacing = if sidewalk { 2.3 } else { 3.0 };
    // [K31] Each camp its own mix: some mostly tents, some mostly
    // cardboard huts, and how loosely it sprawls.
    let cardboard = [0.0, 0.15, 0.35, 0.6, 0.9][rng.random_range(0..5)];
    let sprawl = rng.random_range(0.8..1.5);
    let mut along_at = -(n as f32 - 1.0) * 0.5 * spacing;
    for k in 0..n {
        let (u, v, turn) = if sidewalk {
            // Tents in a file against the lot line, a gap to walk past;
            // uneven gaps, some set back, some turned.
            let u = along_at;
            along_at += spacing * rng.random_range(0.9..1.15);
            (u, -0.6 + rng.random_range(-0.25..0.15), rng.random_range(-0.2..0.2))
        } else {
            // A loose sprawl: each shelter turned its own way.
            let a = k as f32 * 2.39996 + rng.random_range(-0.7..0.7);
            let r = (1.2 + (k as f32).sqrt() * 1.9) * sprawl * rng.random_range(0.8..1.25);
            (a.cos() * r, a.sin() * r, rng.random_range(-1.2..1.2))
        };
        // The shelter in its own frame, turned off the camp's.
        let sf = Frame::new(f.at(u, v), Vec2::from_angle(turn).rotate(f.along), Vec2::from_angle(turn).rotate(f.out), f.y);
        let col = pick(&mut rng, &pal.tarp_colors);
        let col = mul(col, rng.random_range(0.7..1.0));
        if rng.random::<f32>() < cardboard {
            cardboard_hut(&mut g, &sf, 0.0, 0.0, pal, &mut rng);
        } else {
            match rng.random_range(0..5) {
                0 | 1 => dome_tent(&mut g, &sf, 0.0, 0.0, rng.random_range(0.75..1.1), rng.random_range(0.9..1.25), col, &mut rng),
                2 | 3 => ridge_tent(&mut g, &sf, 0.0, 0.0, rng.random_range(1.8..2.5), rng.random_range(1.1..1.6), rng.random_range(0.85..1.2), col),
                _ => lean_to(&mut g, &sf, 0.0, 0.0, rng.random_range(1.8..2.6), rng.random_range(1.3..1.8), col),
            }
        }
        // A cart or some clutter between tents.
        if k % 2 == 0 {
            let (cu, cv) = if sidewalk { (u + spacing * 0.5, 0.35) } else { (u * 1.2 + 1.0, v * 1.2) };
            if rng.random_bool(0.55) {
                cart(&mut g, &f, cu, cv, f.yaw() + rng.random_range(-0.6..0.6), pal, &mut rng);
            } else {
                clutter(&mut g, &f, cu, cv, pal, &mut rng);
            }
        }
    }
    // Tarps over everything, pallets, a drum fire for the night.
    if !sidewalk || n >= 4 {
        let (u, v) = if sidewalk { (-(n as f32) * spacing * 0.5 - 1.2, 0.0) } else { (0.0, 0.0) };
        let q = f.at(u, v);
        g.part(Rust).cylinder(q, 0.3, 0.3, f.y, f.y + 0.85, 8, rgba(pal.rust));
        g.part(Glow).boxed(Vec3::new(q.x, f.y + 0.95, q.y), Vec3::new(0.32, 0.28, 0.32), 0.0, rgba([2.0, 0.9, 0.3]));
        if !sidewalk {
            for k in 0..3 {
                let a = k as f32 * TAU / 3.0 + 0.4;
                let w = q + Vec2::from_angle(a) * 1.3;
                g.part(Wood).boxed(Vec3::new(w.x, f.y + 0.07, w.y), Vec3::new(1.1, 0.14, 0.8), a, rgba(mul(pal.plywood, 0.65)));
            }
        }
    }
    g
}

/// [r20-scene] (PD6) One cross-section of an RV's shell at `u` along it:
/// a rectangle `hw` half wide from `y0` to `y1`, its top corners rounded by
/// `rt` and its bottom ones by `rb` (three points a corner).
fn shell_ring(f: &Frame, u: f32, hw: f32, y0: f32, y1: f32, rt: f32, rb: f32) -> Vec<Vec3> {
    let (rt, rb) = (rt.min((y1 - y0) * 0.45).min(hw * 0.9), rb.min((y1 - y0) * 0.3).min(hw * 0.9));
    let corners = [(hw - rb, y0 + rb, rb, -0.5f32), (hw - rt, y1 - rt, rt, 0.0), (-hw + rt, y1 - rt, rt, 0.5), (-hw + rb, y0 + rb, rb, 1.0)];
    let mut out = Vec::with_capacity(12);
    for (cx, cy, r, a0) in corners {
        for k in 0..3 {
            let a = (a0 + k as f32 * 0.25) * std::f32::consts::PI;
            out.push(f.v3(u, cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    out
}

/// [r20-scene] The world direction of the RV's side `s` (+1 its `out`).
fn f3(f: &Frame, s: f32) -> Vec3 {
    Vec3::new(f.out.x * s, 0.0, f.out.y * s)
}

/// [r20-scene] A quad flat on the RV's side plane `v` across, from `u0` to
/// `u1` along and `y0` to `y1` up.
fn side_quad(f: &Frame, v: f32, u0: f32, u1: f32, y0: f32, y1: f32) -> [Vec3; 4] {
    [f.v3(u0, v, y0), f.v3(u1, v, y0), f.v3(u1, v, y1), f.v3(u0, v, y1)]
}

/// [r37-app] (audit 48) A camper's or old van's length, width and height
/// as drawn (the pick box reads it too).
pub fn rv_size(camper: bool) -> (f32, f32, f32) {
    if camper { (7.0, 2.4, 2.9) } else { (5.2, 2.0, 2.2) }
}

/// An RV (camper) or an old van someone lives in, parked at `p` facing
/// `heading`: rust, a cracked windscreen covered in cardboard, curtains,
/// a blue tarp over the roof and a chair on the pavement side.
pub fn rv(p: Vec2, heading: f32, camper: bool, seed: u64, pal: &Palette) -> Geometry {
    rv_kept(p, heading, camper, seed, false, pal)
}

/// [feat/pt-ux] An RV or van, lived in or `abandoned`: left at the kerb it
/// is darker and rustier, with no light inside, nothing on the pavement and
/// a smashed side window.
pub fn rv_kept(p: Vec2, heading: f32, camper: bool, seed: u64, abandoned: bool, pal: &Palette) -> Geometry {
    let mut g = Geometry::default();
    let mut rng = rng_for(seed, 0x2F7);
    let along = Vec2::from_angle(heading);
    let right = Vec2::new(along.y, -along.x);
    let f = Frame::new(p, along, right, 0.0);
    let yaw = f.yaw();
    let body = mix(pick(&mut rng, &pal.car_colors), [0.75, 0.72, 0.66], if camper { 0.75 } else { 0.35 });
    let body = if abandoned { mul(mix(body, [0.35, 0.3, 0.25], 0.4), 0.7) } else { body };
    let (len, w, h) = rv_size(camper);
    // [r20-scene] (PD6) A rounded shell lofted from cross-sections (round
    // roof edges, a rounded tail, a raked windscreen down to a short
    // bonnet; on a camper the bunk over the cab), turned tyres with rims in
    // dark wheel arches, bumpers and lamps: the near vehicles' treatment.
    // It was built of grid-panel boxes. The draws from its stream are the
    // same as before, in the same order, so every RV keeps its colours.
    let cab = if camper { 1.4 } else { 1.0 };
    let floor = 0.38;
    let paint = rgba(body);
    let fr = len * 0.5;
    if camper {
        // The living box, its front running on over the cab as the bunk.
        let stations = [(-fr, 0.94, 0.9), (-fr + 0.18, 1.0, 1.0), (fr - cab - 0.2, 1.0, 1.0), (fr - cab + 0.02, 1.0, 1.0), (fr - 0.35, 0.98, 0.97), (fr - 0.05, 0.9, 0.9)];
        let rings: Vec<Vec<Vec3>> = stations
            .iter()
            .map(|&(u, ws, hs)| {
                let y0 = if u > fr - cab + 0.01 { h * 0.62 } else { floor };
                shell_ring(&f, u, w * 0.5 * ws, y0, h * hs, 0.32, 0.12)
            })
            .collect();
        g.part(Matte).strip(&rings, paint);
        // The cab under the bunk: its roof tucked under, the windscreen
        // raked down to the bonnet.
        let cab_st = [(fr - cab - 0.02, 0.98, h * 0.62 + 0.02), (fr - 0.75, 0.98, h * 0.62 + 0.02), (fr - 0.2, 0.94, h * 0.4), (fr, 0.86, h * 0.33)];
        let rings: Vec<Vec<Vec3>> = cab_st.iter().map(|&(u, ws, top)| shell_ring(&f, u, w * 0.5 * ws, floor, top, 0.16, 0.12)).collect();
        g.part(Matte).strip(&rings, rgba(mul(body, 0.95)));
        // A stripe along the side.
        let stripe = pick(&mut rng, &pal.awning_colors);
        for s in [-1.0f32, 1.0] {
            g.part(Matte).quad_facing(side_quad(&f, s * (w * 0.5 + 0.006), -fr + 0.25, fr - cab - 0.1, h * 0.55 - 0.09, h * 0.55 + 0.09), f3(&f, s), rgba(stripe));
        }
    } else {
        // A van: one shell, high roof to a raked windscreen and a short nose.
        let stations = [(-fr, 0.93, h * 0.94), (-fr + 0.15, 1.0, h), (fr - 1.05, 1.0, h), (fr - 0.55, 0.97, h * 0.66), (fr - 0.12, 0.92, h * 0.5), (fr, 0.86, h * 0.44)];
        let rings: Vec<Vec<Vec3>> = stations.iter().map(|&(u, ws, top)| shell_ring(&f, u, w * 0.5 * ws, floor, top, 0.24, 0.1)).collect();
        g.part(Matte).strip(&rings, paint);
    }
    // The windscreen, covered in cardboard: on the rake from the cab's roof
    // line (`ua`, `ya`) down to the bonnet (`ub`, `yb`).
    let (ua, ya, ub, yb) = if camper { (fr - 0.75, h * 0.62 + 0.02, fr - 0.2, h * 0.4) } else { (fr - 1.05, h, fr - 0.55, h * 0.66) };
    let fwd = Vec3::new(f.along.x, 0.0, f.along.y);
    let n_ws = (fwd * (ya - yb) + Vec3::Y * (ub - ua)).normalize_or(fwd);
    let hw = if camper { w * 0.4 } else { w * 0.36 };
    let on_rake = |t: f32, v: f32, k: f32| f.v3(ua + (ub - ua) * t, v, ya + (yb - ya) * t) + n_ws * k;
    g.part(Glass).quad_facing([on_rake(0.1, -hw, 0.012), on_rake(0.1, hw, 0.012), on_rake(0.88, hw * 0.95, 0.012), on_rake(0.88, -hw * 0.95, 0.012)], n_ws, rgba(pal.glass_dark));
    g.part(Wood).quad_facing([on_rake(0.2, -hw * 0.8, 0.027), on_rake(0.2, hw * 0.75, 0.027), on_rake(0.8, hw * 0.75, 0.027), on_rake(0.8, -hw * 0.8, 0.027)], n_ws, rgba(mul(pal.plywood, 0.9)));
    // Side windows with curtains.
    for k in 0..if camper { 3 } else { 1 } {
        let u = -len * 0.35 + k as f32 * 1.6;
        for s in [-1.0f32, 1.0] {
            let side = s * (w * 0.5 + 0.008);
            g.part(Glass).quad_facing(side_quad(&f, side, u - 0.45, u + 0.45, h * 0.62 - 0.275, h * 0.62 + 0.275), f3(&f, s), rgba(pal.glass_dark));
            let side = s * (w * 0.5 + 0.016);
            g.part(Matte).quad_facing(side_quad(&f, side, u - 0.4, u, h * 0.64 - 0.25, h * 0.64 + 0.25), f3(&f, s), rgba(pick(&mut rng, &pal.tarp_colors)));
        }
    }
    // Bumpers, lamps and the dark wheel arches; the wheels come after the
    // stream's other draws (below).
    for (u, d) in [(fr + 0.04, 1.0f32), (-fr - 0.04, -1.0)] {
        g.part(Matte).boxed(f.v3(u, 0.0, 0.48), Vec3::new(0.14, 0.2, w * 0.96), yaw, rgba(mul(pal.steel, 0.45)));
        for s in [-1.0f32, 1.0] {
            let lamp = if d > 0.0 { [0.85, 0.82, 0.7] } else { [0.6, 0.06, 0.04] };
            g.part(Matte).boxed(f.v3(u - d * 0.04, s * (w * 0.5 - 0.22), if d > 0.0 { h * 0.33 - 0.12 } else { 0.9 }), Vec3::new(0.06, 0.14, 0.26), yaw, rgba(lamp));
        }
    }
    for u in [len * 0.32, -len * 0.32] {
        for s in [-1.0f32, 1.0] {
            let c = f.v3(u, s * (w * 0.5 + 0.004), 0.38);
            let rim: Vec<Vec3> = (0..=8)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 8.0;
                    c + fwd * (a.cos() * 0.5) + Vec3::Y * (a.sin() * 0.5)
                })
                .collect();
            let m = g.part(Matte);
            for i in 0..8 {
                m.tri_facing(c, rim[i], rim[i + 1], f3(&f, s), rgba(DARK));
            }
        }
    }
    // Turned tyres with steel rims and hubs, flush with the body's sides.
    for u in [len * 0.32, -len * 0.32] {
        for s in [-1.0f32, 1.0] {
            g.part(Matte).pipe(f.at(u, s * (w * 0.5 - 0.12)), right, 0.27, 0.38, 0.38, 14, rgba([0.06, 0.06, 0.065]));
            g.part(Metal).pipe(f.at(u, s * (w * 0.5 + 0.012)), right, 0.03, 0.22, 0.38, 12, rgba(mul(pal.steel, 0.75)));
            g.part(Matte).pipe(f.at(u, s * (w * 0.5 + 0.03)), right, 0.02, 0.07, 0.38, 8, rgba(mul(pal.steel, 0.4)));
        }
    }
    if abandoned {
        // Rust spreading, a smashed window gaping black, and nobody home.
        for _ in 0..rng.random_range(4..8) {
            let u = rng.random_range(-len * 0.45..len * 0.4);
            let s = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
            g.part(Rust).boxed(f.v3(u, s * (w * 0.5 + 0.016), rng.random_range(0.4..h * 0.8)), Vec3::new(rng.random_range(0.4..1.2), rng.random_range(0.2..0.6), 0.02), yaw, rgba(pal.rust));
        }
        g.part(Matte).boxed(f.v3(-len * 0.35, w * 0.5 + 0.025, h * 0.62), Vec3::new(0.95, 0.6, 0.03), yaw, rgba(DARK));
        return g;
    }
    // A warm light inside, after dark it reads as somebody home.
    g.part(Glow).boxed(f.v3(-len * 0.35, w * 0.5 + 0.03, h * 0.62), Vec3::new(0.3, 0.2, 0.02), yaw, rgba([1.4, 0.8, 0.35]));
    // Rust patches and a mismatched door.
    for _ in 0..rng.random_range(2..5) {
        let u = rng.random_range(-len * 0.45..len * 0.4);
        let s = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        g.part(Rust).boxed(f.v3(u, s * (w * 0.5 + 0.015), rng.random_range(0.45..0.9)), Vec3::new(rng.random_range(0.3..0.9), rng.random_range(0.15..0.4), 0.02), yaw, rgba(pal.rust));
    }
    // A blue tarp over a leak.
    g.part(Tarp).boxed(f.v3(rng.random_range(-1.0..0.5), 0.0, h + 0.02), Vec3::new(rng.random_range(1.4..2.4), 0.04, w * 1.05), yaw + rng.random_range(-0.1..0.1), rgba([0.12, 0.3, 0.75]));
    // On the pavement side (the right, parked with the traffic): a chair, a generator.
    let side = 1.0;
    g.part(Tarp).boxed(f.v3(-0.5, side * (w * 0.5 + 1.0), 0.45), Vec3::new(0.5, 0.06, 0.5), yaw, rgba(pick(&mut rng, &pal.tarp_colors)));
    if rng.random_bool(0.6) {
        g.part(Metal).boxed(f.v3(1.2, side * (w * 0.5 + 0.8), 0.3), Vec3::new(0.6, 0.45, 0.4), yaw, rgba(mul([0.75, 0.55, 0.1], 0.9)));
    }
    g
}


/// [r19-photo] A bin bag standing at `foot` (its base centre), `size` across
/// (x, z) and tall (y), turned `yaw`: a soft lump with a pinched, tied neck,
/// smooth-shaded (bags were boxes: piles of black crates on the pavement).
fn bag(g: &mut Geometry, foot: Vec3, size: Vec3, yaw: f32, c: [f32; 4]) {
    let (sn, cs) = yaw.sin_cos();
    let ring = |r: f32, y: f32, turn: f32| -> Vec<Vec3> {
        (0..6)
            .map(|k| {
                let a = turn + k as f32 * TAU / 6.0;
                let (x, z) = (a.cos() * size.x * 0.5 * r, a.sin() * size.z * 0.5 * r);
                foot + Vec3::new(x * cs - z * sn, y * size.y, x * sn + z * cs)
            })
            .collect()
    };
    let rings = vec![ring(0.8, 0.0, 0.0), ring(1.0, 0.4, 0.2), ring(0.75, 0.75, 0.1), ring(0.2, 0.95, 0.3), ring(0.12, 1.12, 0.3)];
    g.part(Tarp).strip(&rings, c);
}

/// Bins on the pavement at a building's front, overflowing by `level` (0
/// = full to the lid, 1 = as much again on the ground, 2+ a heap):
/// wheelie bins for homes, a dumpster for shops and industry; lids forced
/// up, bags heaped around and spilling towards the kerb.
pub fn trash_pile(p: Vec2, along: Vec2, out: Vec2, level: f32, dumpster: bool, seed: u64, _pal: &Palette) -> Geometry {
    let mut g = Geometry::default();
    let mut rng = rng_for(seed, 0x7A54);
    let f = Frame::new(p, along, out, PAVE_Y);
    let yaw = f.yaw();
    if dumpster {
        let col = mul(pick(&mut rng, &[[0.12, 0.32, 0.18], [0.15, 0.2, 0.42], [0.35, 0.3, 0.12]]), 0.9);
        g.part(Metal).boxed(f.v3(0.0, -0.5, 0.65), Vec3::new(1.9, 1.2, 1.2), yaw, rgba(col));
        // The lid thrown back, bags showing over the rim.
        g.part(Matte).boxed(f.v3(0.0, -1.15, 1.35), Vec3::new(1.9, 0.9, 0.06), yaw, rgba(DARK));
        for k in 0..3 {
            g.part(Tarp).boxed(f.v3(-0.6 + k as f32 * 0.6, -0.5, 1.3), Vec3::new(0.55, 0.4, 0.5), yaw + k as f32, rgba([0.06, 0.06, 0.07]));
        }
    } else {
        for k in 0..3 {
            let col = [[0.2, 0.22, 0.24], [0.12, 0.3, 0.14], [0.14, 0.2, 0.4]][k % 3];
            let u = -0.9 + k as f32 * 0.75;
            g.part(Panel).boxed(f.v3(u, -0.55, 0.52), Vec3::new(0.6, 1.04, 0.7), yaw, rgba(col));
            // Lid propped up on the bags inside.
            g.part(Matte).boxed(f.v3(u, -0.68, 1.15), Vec3::new(0.62, 0.05, 0.6), yaw, rgba(mul(col, 0.8)));
            g.part(Tarp).boxed(f.v3(u, -0.5, 1.12), Vec3::new(0.45, 0.25, 0.45), yaw + k as f32, rgba([0.06, 0.06, 0.07]));
        }
    }
    // Bags on the ground, more the worse it is, spreading along the wall.
    // [r14-photofix] Kept within about 1.6 m of the lot's line, so a clear
    // walking strip stays along the kerb (photo report 2026-11-22, finding
    // 12: the heap left half a metre of footway).
    let bags = ((1.0 + level * 6.0) as usize).min(16);
    for k in 0..bags {
        let spread = 1.0 + level.min(2.5) * 0.9;
        let u = rng.random_range(-spread..spread);
        let v = rng.random_range(-0.6..(0.0 + level.min(2.0) * 0.18));
        let tier = (k / 6) as f32;
        let col = if rng.random_bool(0.7) { [0.05, 0.05, 0.06] } else if rng.random_bool(0.5) { [0.1, 0.18, 0.45] } else { [0.55, 0.5, 0.42] };
        let (sx, sz) = (rng.random_range(0.4..0.6), rng.random_range(0.35..0.5));
        bag(&mut g, f.v3(u, v, tier * 0.3), Vec3::new(sx, 0.45, sz), yaw + rng.random_range(0.0..TAU), rgba(col));
    }
    // Loose litter: cups, boxes, a split bag.
    for _ in 0..((level * 5.0) as usize).min(10) {
        let u = rng.random_range(-2.2..2.2);
        let v = rng.random_range(-0.5..0.6);
        let s = rng.random_range(0.12..0.3);
        let col = pick(&mut rng, &[[0.8, 0.78, 0.7], [0.6, 0.45, 0.3], [0.7, 0.15, 0.12], [0.2, 0.5, 0.7]]);
        g.part(Matte).boxed(f.v3(u, v, s * 0.3), Vec3::new(s, s * 0.6, s * 0.8), rng.random_range(0.0..TAU), rgba(col));
    }
    crate::old_paint::fade(&mut g, crate::old_paint::OLD, seed);
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(g: &Geometry) -> (Vec3, Vec3, usize) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        let mut n = 0;
        for (_, m) in g.iter() {
            for p in &m.positions {
                let v = Vec3::from(*p);
                assert!(v.is_finite());
                lo = lo.min(v);
                hi = hi.max(v);
                n += 1;
            }
        }
        (lo, hi, n)
    }

    #[test]
    fn camps_rvs_and_trash_stay_near_their_spot_and_grow_with_size() {
        let pal = Palette::default();
        let p = Vec2::new(100.0, -40.0);
        let mut last = 0;
        for tents in [1u8, 3, 6, 10] {
            for sidewalk in [true, false] {
                let g = camp(p, Vec2::X, Vec2::Y, tents, sidewalk, 9, &pal);
                let (lo, hi, n) = bounds(&g);
                assert!(n > 0);
                assert!(lo.y >= -0.01 && hi.y < 3.0, "a camp stays low: {lo} {hi}");
                assert!(Vec2::new(lo.x, lo.z).distance(p) < 16.0 && Vec2::new(hi.x, hi.z).distance(p) < 16.0, "{tents} tents spill: {lo} {hi}");
                if sidewalk {
                    assert!(n >= last, "more tents, more camp");
                    last = n;
                    // A pavement camp is a file along the kerb: deep at most a few metres.
                    assert!(hi.z - lo.z < 5.0, "a pavement camp keeps the street clear");
                }
            }
        }
        for camper in [true, false] {
            let g = rv(p, 0.3, camper, 4, &pal);
            let (lo, hi, n) = bounds(&g);
            assert!(n > 0 && hi.y < 3.6 && lo.y >= -0.01);
            assert!(Vec2::new(hi.x, hi.z).distance(p) < 7.0);
        }
        let small = bounds(&trash_pile(p, Vec2::X, Vec2::Y, 0.1, false, 3, &pal)).2;
        let big = bounds(&trash_pile(p, Vec2::X, Vec2::Y, 2.0, true, 3, &pal)).2;
        assert!(big > small, "a worse overflow is a bigger heap");
        // [r14-photofix] Even the worst heap keeps off the walking strip:
        // no more than 0.85 m towards the kerb from its spot (0.95 m out
        // from the lot's line).
        for dumpster in [false, true] {
            let (_, hi, _) = bounds(&trash_pile(p, Vec2::X, Vec2::Y, 2.5, dumpster, 3, &pal));
            assert!(hi.z - p.y < 0.85, "the heap reaches {} m towards the kerb", hi.z - p.y);
        }
    }
}
