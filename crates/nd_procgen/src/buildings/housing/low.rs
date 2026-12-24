//! [r46-estates] The low designs of an estate: the walk-up of the lanes,
//! six floors and three stairs, and the detached house of a subdivision,
//! one plan with small changes.

use super::super::kit::{self, detached_house, felt_roof, PorchKind, RoofLook, R};
use super::super::{hk, Face};
use super::*;
use crate::surface::Lod;

// ── the walk-up ──────────────────────────────────────────────────────────────

const BLOCK: Vec2 = Vec2::new(13.5, 5.25);
/// Its front wall (the balconies stand out from it) and its back wall (the
/// stairs do).
const FRONT: f32 = -4.1;
const BACK: f32 = 4.7;
/// Stairs, and the apartments off each landing.
const UNITS: i32 = 3;

fn block_bar(st: &Stand, grow: f32) -> Vec<Vec2> {
    st.rect(0.0, (FRONT + BACK) * 0.5, BLOCK.x, (BACK - FRONT) * 0.5, grow)
}

pub(super) fn walkup_site(st: &Stand) -> Vec<Vec2> {
    block_bar(st, 0.0)
}

fn sides(c: &Ctx, bar: &[Vec2]) -> (Face, Face, [Face; 2]) {
    let faces = c.faces(bar);
    let front = *faces.iter().max_by(|a, b| (-a.out.y).total_cmp(&-b.out.y)).expect("four sides");
    let back = *faces.iter().max_by(|a, b| a.out.y.total_cmp(&b.out.y)).expect("four sides");
    let right = *faces.iter().max_by(|a, b| a.out.x.total_cmp(&b.out.x)).expect("four sides");
    let left = *faces.iter().max_by(|a, b| (-a.out.x).total_cmp(&-b.out.x)).expect("four sides");
    (front, back, [right, left])
}

pub fn walkup(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let st = Stand::of(c, BlockPlan::Walkup);
    let s = Scheme::of(c, rng);
    let mut h = Stories::of(c, false);
    let k = st.k;
    let bar = block_bar(&st, 0.0);
    extrude(g, f, s.s, &bar, 0.0, h.top, s.wall);
    course(g, c, Concrete, &bar, &block_bar(&st, 0.07), 0.0, 0.85, s.base);
    let (front, back, ends) = sides(c, &bar);
    let unit = BLOCK.x * 2.0 / UNITS as f32;
    // The apartments on the ground floor are apartments like the rest: the
    // grid starts at the ground.
    (h.ground, h.up) = (0.0, c.floors as i32);
    h.fh = c.fh();
    let (mut cf, mut cb): (Vec<Column>, Vec<Column>) = (Vec::new(), Vec::new());
    for i in 0..UNITS {
        let mid = (i as f32 + 0.5 - UNITS as f32 * 0.5) * unit;
        for q in [-1.0f32, 1.0] {
            cf.push(((mid + q * 1.55) * k, 2.7, Fill::Glazed));
            cf.push(((mid + q * 3.7) * k, 1.25, Fill::Window));
            cb.push(((mid + q * 1.95) * k, 0.62, Fill::Small));
            cb.push(((mid + q * 3.35) * k, 1.35, Fill::Window));
        }
    }
    grid(g, c, rng, &s, &h, &front, &cf, k);
    grid(g, c, rng, &s, &h, &back, &cb, k);
    for (i, e) in ends.iter().enumerate() {
        grid(g, c, rng, &s, &h, e, &[(if i == 0 { 2.6 } else { -2.6 } * k, 1.2, Fill::Window)], k);
        grime(g, c, rng, e, 0.9, h.top, 0.6);
    }
    grime(g, c, rng, &front, 0.9, h.top, 0.5);
    // The stairs: a bay up the back to each, a lattice on every landing, a
    // steel door under a little roof.
    for i in 0..UNITS {
        let u = (i as f32 + 0.5 - UNITS as f32 * 0.5) * unit;
        let deep = (BLOCK.y - BACK) * 0.5;
        let bay = st.rect(u, BACK + deep, 1.3, deep, 0.0);
        extrude(g, f, s.s, &bay, 0.0, h.top + 1.9, mix(s.accent, s.wall, 0.12));
        course(g, c, Concrete, &bay, &st.rect(u, BACK + deep, 1.3, deep, 0.12), h.top + 1.7, h.top + 1.95, s.pale);
        let sf = Face::new(st.at(u - 1.3, BLOCK.y), st.at(u + 1.3, BLOCK.y), Vec2::new(0.0, 1.0));
        for q in 0..h.up {
            let y = h.y(q) + h.fh * 1.05;
            if y + 0.8 > h.top + 1.6 {
                continue;
            }
            sf.decal(g, f, Matte, 0.0, y, 0.03, 1.7 * k, 1.3, [0.05, 0.05, 0.055]);
            g.lod(Lod::Mid, |g| {
                for j in -2..=2 {
                    hk::wall_box(g, c, Concrete, &sf, j as f32 * 0.36 * k, y, 0.0, Vec3::new(0.09, 1.3, 0.09), s.pale);
                }
                for j in [-0.35f32, 0.0, 0.35] {
                    hk::wall_box(g, c, Concrete, &sf, 0.0, y + j, 0.0, Vec3::new(1.7 * k, 0.08, 0.09), s.pale);
                }
            });
        }
        // The lamp on every landing.
        let from = g.get(Glow).colors.len();
        for q in 1..h.up {
            sf.decal(g, f, Glow, 0.0, h.y(q) + h.fh * 0.6, 0.034, 0.3, 0.16, mul(c.palette.lamp, 0.9));
        }
        mark_glow(g, from, NIGHT_MARK);
        stair_door(g, c, &s, &sf, k);
    }
    g.lod(Lod::Mid, |g| {
        let line = block_bar(&st, 0.05);
        for q in 1..h.up {
            band(g, f, Concrete, &line, &line, h.y(q) - 0.09, h.y(q) + 0.05, s.pale);
        }
    });
    g.lod(Lod::Near, |g| {
        for i in 0..=UNITS {
            let t = ((i as f32 / UNITS as f32 - 0.5) * back.len).clamp(-back.len * 0.5 + 0.3, back.len * 0.5 - 0.3);
            riser(g, c, &back, t, 0.2, h.top, 0.13, mul(s.pale, 0.8));
            riser(g, c, &front, t, 0.2, h.top, 0.11, mul(s.pale, 0.8));
        }
    });
    walkup_roof(g, c, &st, &s, &h, &bar);
}

/// A stair's street door: steel, a lattice of its own, a slab over it.
fn stair_door(g: &mut Geometry, c: &Ctx, s: &Scheme, face: &Face, k: f32) {
    let f = &c.frame;
    let w = 1.5 * k.max(0.7);
    face.decal(g, f, Metal, 0.0, 1.12, 0.06, w, 2.2, mix(s.accent, [0.12, 0.16, 0.14], 0.5));
    face.decal(g, f, Glow, w * 0.2, 1.75, 0.066, w * 0.3, 0.5, mul(c.palette.lamp, 0.5));
    hk::wall_box(g, c, Concrete, face, 0.0, 2.48, 0.0, Vec3::new(w + 1.0, 0.16, 1.15 * k), s.pale);
    g.lod(Lod::Near, |g| {
        for j in -2..=2 {
            face.decal(g, f, Matte, j as f32 * w * 0.19, 1.12, 0.071, 0.035, 2.1, [0.42, 0.42, 0.40]);
        }
        // Mail boxes, the entry phone, small ads for movers and pipes.
        face.bx(g, f, Metal, -w * 0.5 - 0.2, 1.45, 0.05, Vec3::new(0.3, 0.7, 0.12), [0.30, 0.40, 0.34]);
        for (j, col) in [[0.70, 0.66, 0.30], [0.72, 0.72, 0.70], [0.62, 0.30, 0.26]].into_iter().enumerate() {
            face.decal(g, f, Matte, w * 0.5 + 0.12, 1.0 + j as f32 * 0.24, 0.034, 0.17, 0.17, col);
        }
    });
}

fn walkup_roof(g: &mut Geometry, c: &Ctx, st: &Stand, s: &Scheme, h: &Stories, bar: &[Vec2]) {
    let f = &c.frame;
    let k = st.k;
    let y = h.top;
    if s.way(0x40F, 2) == 0 {
        // The pitched roof the city put on when it did the block up, in the
        // same colored steel as all the others.
        let steel = [[0.10, 0.19, 0.33], [0.36, 0.12, 0.08], [0.16, 0.27, 0.22]][s.way(0x41F, 3) as usize];
        let low = block_bar(st, 0.55);
        let high = st.rect(0.0, (FRONT + BACK) * 0.5, BLOCK.x - 3.4, 0.12, 0.0);
        course(g, c, Concrete, bar, &low, y - 0.12, y + 0.1, s.pale);
        loft(g, f, Metal, &low, &high, y + 0.1, y + 2.9, steel);
        g.lod(Lod::Mid, |g| {
            let ridge = Face::new(st.at(-BLOCK.x + 3.4, (FRONT + BACK) * 0.5), st.at(BLOCK.x - 3.4, (FRONT + BACK) * 0.5), Vec2::new(0.0, -1.0));
            ridge.bx(g, f, Metal, 0.0, y + 2.92, 0.0, Vec3::new(ridge.len, 0.14, 0.5), mul(steel, 1.2));
            for u in [-8.6f32, 0.4, 9.2] {
                vent_stack(g, f, st.at(u, 1.6), y + 0.8, 0.14, 1.6, c.palette.steel);
            }
        });
        return;
    }
    parapet(g, c, bar, y, 0.8, 0.16, s.s, s.wall);
    felt_roof(g, c, bar, y, 0.2);
    // Flat roof: a water heater to every apartment, in ranks.
    let rows = 2;
    let n = 9;
    for r in 0..rows {
        for i in 0..n {
            let (u, v) = ((i as f32 + 0.5 - n as f32 * 0.5) * 2.85, FRONT + 1.7 + r as f32 * 3.0);
            let p = st.at(u, v);
            f.bx(g, Metal, p.x, y + 1.32, p.y + 0.55 * k, Vec3::new(1.7 * k, 0.46, 0.46), [0.72, 0.73, 0.74]);
            g.part(Glass).quad_facing(
                [f.at(p.x - 0.8 * k, y + 0.25, p.y - 0.8 * k), f.at(p.x + 0.8 * k, y + 0.25, p.y - 0.8 * k), f.at(p.x + 0.8 * k, y + 1.18, p.y + 0.4 * k), f.at(p.x - 0.8 * k, y + 1.18, p.y + 0.4 * k)],
                f.dir3(Vec2::new(0.0, -0.6)) + Vec3::Y,
                rgba([0.05, 0.06, 0.10]),
            );
            g.lod(Lod::Mid, |g| {
                for q in [-0.7f32, 0.7] {
                    f.bx(g, Matte, p.x + q * k, y + 0.55, p.y + 0.5 * k, Vec3::new(0.05, 1.1, 0.05), [0.5, 0.5, 0.5]);
                }
            });
        }
    }
    g.lod(Lod::Near, |g| {
        for u in [-11.0f32, -3.0, 6.5] {
            antenna_mast(g, c, st.at(u, 3.6), y, 2.2);
        }
    });
}

pub(super) fn walkup_marks(g: &mut Geometry, c: &Ctx, no: u8) {
    let f = &c.frame;
    let st = Stand::of(c, BlockPlan::Walkup);
    let top = c.height();
    let (_, _, ends) = sides(c, &block_bar(&st, 0.0));
    // The number in a white disc on each end wall, and a plate by every
    // stair with its unit.
    for (i, e) in ends.iter().enumerate() {
        let t = if i == 0 { -1.1 } else { 1.1 } * st.k;
        let y = top - 3.4;
        let r = 1.75 * st.k;
        let ring: Vec<Vec3> = (0..20).map(|j| {
            let a = j as f32 / 20.0 * std::f32::consts::TAU;
            f.at2(e.at(t + r * a.cos(), 0.028), y + r * a.sin())
        }).collect();
        g.part(Matte).cap(&ring, f.dir3(e.out), rgba([0.74, 0.73, 0.69]));
        number(g, c, e, t, y, 0.036, r * 1.35, r * 1.15, no, [0.42, 0.05, 0.04]);
    }
    let unit = BLOCK.x * 2.0 / UNITS as f32;
    for i in 0..UNITS {
        let u = (i as f32 + 0.5 - UNITS as f32 * 0.5) * unit;
        let sf = Face::new(st.at(u - 1.3, BLOCK.y), st.at(u + 1.3, BLOCK.y), Vec2::new(0.0, 1.0));
        g.lod(Lod::Mid, |g| {
            sf.bx(g, f, Panel, 0.0, 2.86, 0.04, Vec3::new(1.5 * st.k, 0.42, 0.06), [0.05, 0.12, 0.26]);
            super::super::eatout::face_words(g, c, &sf, 0.0, 2.86, 0.076, 1.35 * st.k, 0.26, &format!("{no}-{}", i + 1), Matte, [0.82, 0.82, 0.80], 0.17, 0.0);
        });
    }
}

// ── the house ────────────────────────────────────────────────────────────────

/// The house on its footprint: the body on the left, the garage against its
/// right side.
const BODY: (f32, f32) = (-4.8, 1.45);
const GARAGE: (f32, f32) = (1.45, 4.8);
const DEEP: f32 = 4.7;
/// Where the garage's door is, m to the right of the house's middle.
pub(super) const GARAGE_DOOR: f32 = (GARAGE.0 + GARAGE.1) * 0.5 - 0.15;

pub(super) fn house_site(st: &Stand) -> Vec<Vec2> {
    st.rect((BODY.0 + BODY.1) * 0.5, 0.0, (BODY.1 - BODY.0) * 0.5, DEEP - 0.4, 0.0)
}

pub fn house(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, extras: &Extras) {
    let f = &c.frame;
    let st = Stand::of(c, BlockPlan::House);
    let k = st.k;
    let mut look = super::super::estates::suburb_look(c, mix_hash(c.seed, 0x4005E));
    look.centred_door = false;
    // One plan, but each its own porch where the houses differ.
    if let Some(b) = extras.housing.filter(|b| !b.estate.design.same) {
        let kinds = [PorchKind::Hood, PorchKind::Gabled, PorchKind::Veranda];
        look.porch = Some(kinds[(mix_hash(c.seed ^ 0x90C4, b.plot.no as u64) % 3) as usize]);
    }
    let poly = house_site(&st);
    let stories = c.floors.clamp(1, 2);
    detached_house(g, c, rng, &R::of(&poly), stories, &look, true);
    // The garage: its roof leans on the house's side wall.
    let gw = (GARAGE.1 - GARAGE.0) * 0.5 - 0.15;
    let garage = st.rect(GARAGE_DOOR, -0.7, gw, 3.1, 0.0);
    extrude(g, f, look.wall.0, &garage, 0.0, 2.75, look.wall.1);
    let side = Face::new(st.at(BODY.1, -0.7 - 3.1), st.at(BODY.1, -0.7 + 3.1), Vec2::new(1.0, 0.0));
    let roof = RoofLook { eave: 0.3, verge: 0.25, ..RoofLook::new(look.roof, look.wall, look.trim) };
    kit::lean_to_roof(g, f, &side, 0.0, side.len, gw * 2.0 * k, 2.75, 1.05, &roof);
    let gf = c.front_face(&garage);
    roller_door(g, c, &gf, 0.0, 2.7 * k.max(0.6), 2.2, mul(look.trim, 0.92));
    g.lod(Lod::Mid, |g| {
        for i in 1..4 {
            gf.decal(g, f, Matte, 0.0, i as f32 * 0.55, 0.058, 2.7 * k.max(0.6), 0.035, mul(look.trim, 0.5));
        }
    });
}

pub(super) fn house_marks(g: &mut Geometry, c: &Ctx, no: u8, mirrored: bool) {
    let st = Stand::of(c, BlockPlan::House);
    let q = if mirrored { -1.0 } else { 1.0 };
    // The number on the garage, where the mail carrier sees it.
    let (a, b) = (st.at(q * GARAGE.0, -3.8), st.at(q * (GARAGE.1 - 0.3), -3.8));
    let face = Face::new(a, b, Vec2::new(0.0, -1.0));
    g.lod(Lod::Near, |g| {
        face.bx(g, &c.frame, Matte, 0.0, 2.58, 0.05, Vec3::new(0.62, 0.3, 0.05), [0.06, 0.06, 0.07]);
        number(g, c, &face, 0.0, 2.58, 0.078, 0.5, 0.2, no, [0.80, 0.79, 0.74]);
    });
}

/// Where the front door is, m from the middle of the plot's house along the
/// street (`detached_house` puts it by the design's first draw).
pub(super) fn door_at(seed: u64) -> f32 {
    let off = nd_sim::rng_for(seed, 13).random::<f32>();
    let len = BODY.1 - BODY.0;
    (BODY.0 + BODY.1) * 0.5 + ((off - 0.5) * len * 0.3).clamp(-len * 0.5 + 1.2, len * 0.5 - 1.2)
}
