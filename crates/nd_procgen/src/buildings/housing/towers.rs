//! [r46-estates] The tall designs of an estate: Hong Kong's cross-plan
//! tower, the long slab with its galleries, the luxury tower. Every floor is
//! the same floor, which is the point: a grid of windows, a strip of the
//! estate's own color, a number on the end wall you can read from the next
//! street.

use super::super::kit::{crown_frame, felt_roof, glow_outline, laundry_poles};
use super::super::{facade_kit, hk, Face};
use super::*;
use crate::surface::Lod;

// ── the cross-plan tower ─────────────────────────────────────────────────────

/// The tower's plan, m about its middle: a middle bay front and back, a slot
/// for the pipes on either side of it, two wings.
const MID: Vec2 = Vec2::new(3.9, 8.5);
const SLOT: Vec2 = Vec2::new(5.3, 5.2);
const WING: Vec2 = Vec2::new(11.5, 6.8);
/// Half the width of the colored strip on its end walls.
const STRIP: f32 = 2.1;

fn tower_outline(st: &Stand, grow: f32) -> Vec<Vec2> {
    let e = grow / st.k;
    let (m, n, w) = (MID.x + e, SLOT.x - e, WING.x + e);
    let (a, b, d) = (MID.y + e, SLOT.y + e, WING.y + e);
    [
        (-m, -a), (m, -a), (m, -b), (n, -b), (n, -d), (w, -d), (w, d), (n, d), (n, b), (m, b),
        (m, a), (-m, a), (-m, b), (-n, b), (-n, d), (-w, d), (-w, -d), (-n, -d), (-n, -b), (-m, -b),
    ]
    .iter()
    .map(|&(u, v)| st.at(u, v))
    .collect()
}

/// The parts of the tower's plan a frame goes up in: its outline without the
/// slots.
pub(super) fn tower_site(st: &Stand) -> Vec<Vec2> {
    let (m, w) = (MID.x + 0.7, WING.x);
    let (a, d) = (MID.y, WING.y);
    [(-m, -a), (m, -a), (m, -d), (w, -d), (w, d), (m, d), (m, a), (-m, a), (-m, d), (-w, d), (-w, -d), (-m, -d)].iter().map(|&(u, v)| st.at(u, v)).collect()
}

pub fn tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let st = Stand::of(c, BlockPlan::Tower);
    let s = Scheme::of(c, rng);
    let h = Stories::of(c, true);
    let k = st.k;
    let poly = tower_outline(&st, 0.0);
    extrude(g, f, s.s, &poly, 0.0, h.top, s.wall);
    // The ground floor in stone, a course over it.
    let foot = h.ground - 0.55;
    course(g, c, Stone, &poly, &tower_outline(&st, 0.11), 0.0, foot, s.base);
    course(g, c, Concrete, &poly, &tower_outline(&st, 0.24), foot, foot + 0.32, s.pale);
    // Living rooms in the middle bay and the bedrooms on the wings: bays on
    // one design, balconies on the next.
    let living = if s.way(0x11F1, 2) == 0 { Fill::Bay } else { Fill::Balcony };
    let bedroom = if living == Fill::Balcony || s.way(0x11F2, 2) == 0 { Fill::Bay } else { Fill::Window };
    for face in c.faces(&poly) {
        let at = st.plan(face.mid());
        let along = if face.out.x.abs() > 0.5 { face.tangent.y } else { face.tangent.x }.signum();
        // A column at `p` along the plan's own axis.
        let col = |p: f32, w: f32, what: Fill| -> Column {
            let mid = if face.out.x.abs() > 0.5 { at.y } else { at.x };
            ((p - mid) * k * along, w, what)
        };
        if face.out.x.abs() > 0.5 {
            if at.x.abs() > 10.0 {
                // An end wall: the strip, two small columns either side.
                hk::wall_box(g, c, Tile, &face, 0.0, (h.ground + h.top + 0.9) * 0.5, 0.0, Vec3::new(STRIP * 2.0 * k, h.top + 0.9 - h.ground, 0.16), s.accent);
                let cols = [col(-5.3, 1.35, Fill::Window), col(-3.3, 0.6, Fill::Small), col(3.3, 0.6, Fill::Small), col(5.3, 1.35, Fill::Window)];
                grid(g, c, rng, &s, &h, &face, &cols, k);
                side_ground(g, c, &s, &face, &h, k);
                grime(g, c, rng, &face, h.ground, h.top, 0.35);
            } else if face.len > 2.6 * k {
                // The flanks of the middle bay look into the slot.
                grid(g, c, rng, &s, &h, &face, &[(0.35 * k * -along * at.y.signum(), 0.62, Fill::Small)], k);
            }
        } else if at.x.abs() < 0.5 {
            // The middle bay: two living rooms, two kitchens between them.
            let w = if living == Fill::Bay { 2.1 } else { 2.7 };
            let u = if living == Fill::Bay { 2.55 } else { 2.42 };
            let cols = [col(-u, w, living), col(-0.55, 0.6, Fill::Small), col(0.55, 0.6, Fill::Small), col(u, w, living)];
            grid(g, c, rng, &s, &h, &face, &cols, k);
            let (w, tall) = ((3.4 * k).max(1.6), (foot - 0.95).min(2.9));
            door(g, c, &s, &face, 0.0, w, tall, 2.3);
            facade_kit::wall_grain(g, c, &face, h.ground, h.top, s.wall, facade_kit::Grain::Render);
        } else if at.x.abs() > 7.0 {
            // A wing: a bedroom by the slot, another by the corner.
            let q = at.x.signum();
            let cols = [col(q * 7.05, 1.9, bedroom), col(q * 9.75, 1.5, Fill::Window)];
            grid(g, c, rng, &s, &h, &face, &cols, k);
            wing_ground(g, c, &s, &face, &h, k);
            grime(g, c, rng, &face, h.ground, h.top, 0.3);
        } else {
            // The back of a slot: its color, and the pipes of forty kitchens.
            face.decal(g, f, Panel, 0.0, (h.ground + h.top) * 0.5, 0.014, face.len - 0.02, h.top - h.ground, s.accent);
            g.lod(Lod::Near, |g| {
                for i in -1..=1 {
                    riser(g, c, &face, i as f32 * 0.34 * k, 0.3, h.top, if i == 0 { 0.17 } else { 0.11 }, mul(s.pale, 0.85));
                }
                for q in 1..h.up / 2 {
                    face.decal(g, f, Matte, 0.0, h.y(q * 2), 0.24, face.len * 0.8, 0.07, mul(s.pale, 0.55));
                }
            });
        }
    }
    // Floor lines: a course at every slab.
    let line = tower_outline(&st, 0.05);
    g.lod(Lod::Mid, |g| {
        for q in 1..h.up {
            band(g, f, Concrete, &line, &line, h.y(q) - 0.1, h.y(q) + 0.06, s.pale);
        }
    });
    if let Some(q) = h.refuge() {
        refuge_floor(g, c, &s, &poly, h.y(q), h.fh);
    }
    tower_roof(g, c, rng, &st, &s, &h, &poly);
}

/// The refuge floor: open between its columns, dark behind.
fn refuge_floor(g: &mut Geometry, c: &Ctx, s: &Scheme, poly: &[Vec2], y: f32, fh: f32) {
    let f = &c.frame;
    for face in c.faces(poly) {
        if face.len < 2.0 {
            continue;
        }
        face.decal(g, f, Matte, 0.0, y + fh * 0.58, 0.026, face.len - 0.3, fh * 0.68, [0.035, 0.035, 0.04]);
        g.lod(Lod::Mid, |g| {
            let n = (face.len / 2.2).round().max(1.0) as i32;
            for i in 0..n {
                let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32;
                hk::wall_box(g, c, Concrete, &face, t, y + fh * 0.5, 0.0, Vec3::new(0.3, fh, 0.1), s.pale);
            }
            face.bx(g, f, Matte, 0.0, y + 1.05, 0.06, Vec3::new(face.len - 0.2, 0.06, 0.06), s.frame);
        });
    }
}

/// The ground floor of a wing: the meter room's louvers, the bicycles
/// behind a grille.
fn wing_ground(g: &mut Geometry, c: &Ctx, s: &Scheme, face: &Face, h: &Stories, k: f32) {
    let f = &c.frame;
    let top = h.ground - 0.55;
    if top < 2.4 || face.len < 3.0 {
        return;
    }
    let (w, y) = (2.1 * k, top * 0.5 + 0.1);
    for (t, louver) in [(-face.len * 0.25, true), (face.len * 0.25, false)] {
        face.decal(g, f, Matte, t, y, 0.128, w, top - 0.9, [0.045, 0.045, 0.05]);
        g.lod(Lod::Mid, |g| {
            let n = if louver { ((top - 0.9) / 0.32) as i32 } else { (w / 0.24) as i32 };
            for i in 0..n {
                if louver {
                    face.bx(g, f, Metal, t, y - (top - 0.9) * 0.5 + (i as f32 + 0.5) * 0.32, 0.16, Vec3::new(w, 0.13, 0.08), mul(s.frame, 0.8));
                } else {
                    face.decal(g, f, Matte, t - w * 0.5 + (i as f32 + 0.5) * 0.24, y, 0.142, 0.05, top - 0.9, mul(s.frame, 0.7));
                }
            }
        });
    }
}

/// The ground floor of an end wall: a steel door to the switch room, a vent.
fn side_ground(g: &mut Geometry, c: &Ctx, s: &Scheme, face: &Face, h: &Stories, k: f32) {
    let f = &c.frame;
    if h.ground < 3.0 || face.len < 5.0 {
        return;
    }
    face.decal(g, f, Metal, 3.6 * k, 1.1, 0.13, 1.6, 2.2, mul(s.accent, 0.7));
    face.decal(g, f, Matte, -3.4 * k, 2.2, 0.13, 2.0 * k, 0.9, [0.05, 0.05, 0.055]);
    g.lod(Lod::Near, |g| {
        face.decal(g, f, Matte, 3.6 * k, 1.1, 0.136, 0.04, 2.1, DARK);
        face.decal(g, f, Matte, 3.6 * k, 1.75, 0.139, 0.5, 0.3, [0.72, 0.62, 0.12]);
        for i in 0..4 {
            face.bx(g, f, Metal, -3.4 * k, 1.86 + i as f32 * 0.23, 0.16, Vec3::new(2.0 * k, 0.09, 0.07), mul(s.frame, 0.8));
        }
    });
}

fn tower_roof(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, st: &Stand, s: &Scheme, h: &Stories, poly: &[Vec2]) {
    let f = &c.frame;
    let (k, y) = (st.k, h.top);
    parapet(g, c, poly, y, 1.0, 0.18, s.s, s.wall);
    let roof = [[0.34, 0.33, 0.31], [0.20, 0.27, 0.22], [0.36, 0.24, 0.19]][s.way(0x2F, 3) as usize];
    ground_plain(g, f, Concrete, &tower_outline(st, -0.2), y + 0.02, roof);
    // The elevator room over the middle, its tank on it.
    let core = st.rect(0.0, 0.0, 2.9, 3.6, 0.0);
    let cap = 3.9;
    extrude(g, f, s.s, &core, y, y + cap, s.wall);
    course(g, c, Concrete, &core, &st.rect(0.0, 0.0, 2.9, 3.6, 0.3), y + cap - 0.25, y + cap + 0.05, s.pale);
    let tank = st.at(0.9, -0.8);
    let stairs = st.at(-1.2, 1.2);
    f.bx(g, Concrete, tank.x, y + cap + 1.0, tank.y, Vec3::new(3.0 * k, 1.9, 3.4 * k), mul(s.pale, 0.8));
    f.bx(g, Concrete, stairs.x, y + cap + 0.6, stairs.y, Vec3::new(1.6 * k, 1.2, 1.6 * k), mul(s.pale, 0.9));
    let wing = |q: f32, grow: f32| st.rect(q * (SLOT.x + WING.x) * 0.5, 0.0, (WING.x - SLOT.x) * 0.5, WING.y, grow);
    match s.way(0x3C, 3) {
        // Frames of the second color standing on the wings.
        0 => {
            for q in [-1.0f32, 1.0] {
                let ring = wing(q, -0.55);
                crown_frame(g, c, &ring, y, 4.4, 0.5 * k, Panel, s.accent, &[]);
                for face in c.faces(&ring) {
                    face.bx(g, f, Panel, 0.0, y + 4.4, 0.0, Vec3::new(face.len + 0.5 * k, 0.55, 0.55 * k), s.accent);
                }
            }
            for v in [-1.0f32, 1.0] {
                let (a, b) = (st.at(-MID.x + 0.2, v * (MID.y - 0.4)), st.at(MID.x - 0.2, v * (MID.y - 0.4)));
                let face = Face::new(a, b, Vec2::new(0.0, v));
                for t in [-0.5f32, 0.5] {
                    face.bx(g, f, Panel, t * face.len, y + 3.1, 0.0, Vec3::new(0.5 * k, 6.2, 0.5 * k), s.accent);
                }
                face.bx(g, f, Panel, 0.0, y + 6.2, 0.0, Vec3::new(face.len + 0.5 * k, 0.6, 0.55 * k), s.accent);
            }
        }
        // Little tiled roofs, the way a developer says "Europe".
        1 => {
            let tile = mix(s.accent, [0.30, 0.13, 0.08], 0.35);
            for q in [-1.0f32, 1.0] {
                let (low, high) = (wing(q, 0.45), st.rect(q * (SLOT.x + WING.x) * 0.5, 0.0, 0.3, WING.y - (WING.x - SLOT.x) * 0.5, 0.0));
                loft(g, f, ClayTile, &low, &high, y + 1.0, y + 3.9, tile);
                course(g, c, Concrete, &wing(q, 0.0), &low, y + 0.78, y + 1.0, s.pale);
            }
            let (low, high) = (st.rect(0.0, 0.0, 2.9, 3.6, 0.55), st.rect(0.0, 0.0, 0.25, 1.0, 0.0));
            extrude(g, f, s.s, &st.rect(0.0, 0.0, 2.9, 3.6, 0.0), y + cap, y + cap + 2.6, s.wall);
            loft(g, f, ClayTile, &low, &high, y + cap + 2.6, y + cap + 5.4, tile);
        }
        // The middle bay carried up as two fins with a beam across.
        _ => {
            for q in [-1.0f32, 1.0] {
                let fin = st.rect(q * (MID.x - 0.25), 0.0, 0.25, MID.y, 0.0);
                extrude(g, f, s.s, &fin, y, y + 5.6, s.wall);
                let edge = st.rect(q * (MID.x - 0.25), 0.0, 0.32, MID.y + 0.05, 0.0);
                extrude(g, f, Panel, &edge, y + 5.6, y + 6.1, s.accent);
            }
            for v in [-0.75f32, 0.0, 0.75] {
                let p = st.at(0.0, v * MID.y);
                f.bx(g, Panel, p.x, y + 5.3, p.y, Vec3::new((MID.x - 0.5) * 2.0 * k, 0.5, 0.45 * k), s.accent);
            }
            for q in [-1.0f32, 1.0] {
                let hut = st.rect(q * 8.4, 2.6, 2.0, 2.2, 0.0);
                extrude(g, f, s.s, &hut, y, y + 2.7, mul(s.wall, 0.97));
                course(g, c, Concrete, &hut, &st.rect(q * 8.4, 2.6, 2.0, 2.2, 0.2), y + 2.55, y + 2.8, s.pale);
            }
        }
    }
    // What the tenants put up there.
    for q in [-1.0f32, 1.0] {
        let p = st.at(q * 9.6, -3.6);
        g.lod(Lod::Mid, |g| {
            water_tank(g, f, p, y, 0.75 * k, 1.5, Metal, mul(c.palette.steel, 0.9));
            vent_stack(g, f, st.at(q * 6.4, 4.6), y, 0.22, 1.5, mul(c.palette.steel, 0.7));
        });
        g.lod(Lod::Near, |g| {
            dish(g, f, st.at(q * 7.6, -5.2), y, 0.55, c.palette.steel);
            antenna_mast(g, c, st.at(q * 10.4, 4.8), y, 2.6);
        });
    }
    let top = y + cap + 2.0;
    f.bx(g, Matte, st.o.x, top + 2.2, st.o.y, Vec3::new(0.16, 4.4, 0.16), c.palette.steel);
    if y > 45.0 {
        aviation_light_local(g, f, c.palette, st.o.x, top + 4.5, st.o.y, 0.3);
    }
    let _ = rng;
}

/// The two end walls of the tower and the two fronts its doors are in.
fn tower_faces(c: &Ctx, st: &Stand) -> ([Face; 2], [Face; 2]) {
    let faces = c.faces(&tower_outline(st, 0.0));
    ([faces[5], faces[15]], [faces[0], faces[10]])
}

pub(super) fn tower_marks(g: &mut Geometry, c: &Ctx, no: u8) {
    let st = Stand::of(c, BlockPlan::Tower);
    let h = Stories::of(c, true);
    let s = Scheme::of(c, &mut nd_sim::rng_for(c.seed, 13));
    let (ends, fronts) = tower_faces(c, &st);
    // As high as the widest number of any estate fits its strip.
    let high = if no > 9 { 3.3 } else { 4.3 };
    let paint = [0.80, 0.79, 0.75];
    for face in &ends {
        number(g, c, face, 0.0, h.top - 2.6, 0.18, (STRIP * 2.0 - 0.5) * st.k, high * st.k, no, paint);
        // And one at the foot, for whoever is looking for the door.
        number(g, c, face, 0.0, 2.6f32.min(h.ground - 1.6), 0.135, 1.6 * st.k, 1.2 * st.k, no, mul(s.pale, 1.1));
    }
    let foot = h.ground - 0.55;
    for face in &fronts {
        door_sign(g, c, face, 0.0, (3.4 * st.k).max(1.6), (foot - 0.95).min(2.9), &format!("BLOCK {no}"));
    }
}

// ── the slab ─────────────────────────────────────────────────────────────────

/// The slab's plan: the bar of apartments from `BAR.0` to `BAR.1` across,
/// galleries along its back as far as `DECK`, the elevator tower and the
/// end stairs standing out to its full depth.
const BAR: (f32, f32) = (-6.5, 3.6);
const DECK: f32 = 5.0;
const SLAB: Vec2 = Vec2::new(18.0, 6.5);
const SHAFT: f32 = 3.3;
const STAIRS: f32 = 2.9;
const HOMES: i32 = 10;

fn slab_bar(st: &Stand, grow: f32) -> Vec<Vec2> {
    st.rect(0.0, (BAR.0 + BAR.1) * 0.5, SLAB.x, (BAR.1 - BAR.0) * 0.5, grow)
}

pub(super) fn slab_site(st: &Stand) -> Vec<Vec2> {
    st.rect(0.0, 0.0, SLAB.x, SLAB.y, 0.0)
}

pub fn slab(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let st = Stand::of(c, BlockPlan::Slab);
    let s = Scheme::of(c, rng);
    let h = Stories::of(c, true);
    let k = st.k;
    let bar = slab_bar(&st, 0.0);
    extrude(g, f, s.s, &bar, 0.0, h.top, s.wall);
    let foot = h.ground - 0.55;
    course(g, c, Stone, &bar, &slab_bar(&st, 0.11), 0.0, foot, s.base);
    course(g, c, Concrete, &bar, &slab_bar(&st, 0.24), foot, foot + 0.32, s.pale);
    // The elevator tower and the two stairs behind the bar, over its roof.
    let depth = (SLAB.y - BAR.1) * 0.5;
    let shaft = st.rect(0.0, BAR.1 + depth, SHAFT, depth, 0.0);
    let stair = |q: f32| st.rect(q * (SLAB.x - STAIRS * 0.5), BAR.1 + depth, STAIRS * 0.5, depth, 0.0);
    extrude(g, f, Tile, &shaft, 0.0, h.top + 4.6, s.accent);
    for q in [-1.0f32, 1.0] {
        extrude(g, f, s.s, &stair(q), 0.0, h.top + 2.4, s.wall);
    }
    let faces = c.faces(&bar);
    let front = *faces.iter().max_by(|a, b| (-a.out.y).total_cmp(&-b.out.y)).expect("four sides");
    let back = *faces.iter().max_by(|a, b| a.out.y.total_cmp(&b.out.y)).expect("four sides");
    // The front: a window and a kitchen to every apartment, fins between
    // them, poles for the laundry.
    let each = front.len / k / HOMES as f32;
    let mut cols: Vec<Column> = Vec::new();
    let glazed = s.way(0x51A, 2) == 0;
    for i in 0..HOMES {
        let mid = (i as f32 + 0.5 - HOMES as f32 * 0.5) * each;
        // Handed in pairs, wet rooms together.
        let q = if i % 2 == 0 { 1.0 } else { -1.0 };
        cols.push(((mid - q * 0.5) * k, 1.75, if glazed { Fill::Bay } else { Fill::Window }));
        cols.push(((mid + q * 1.15) * k, 0.62, Fill::Small));
    }
    grid(g, c, rng, &s, &h, &front, &cols, k);
    for i in (0..=HOMES).step_by(2) {
        let t = ((i as f32 - HOMES as f32 * 0.5) * each * k).clamp(-front.len * 0.5 + 0.2, front.len * 0.5 - 0.2);
        hk::wall_box(g, c, Panel, &front, t, (h.ground + h.top + 0.6) * 0.5, 0.0, Vec3::new(0.34 * k, h.top + 0.6 - h.ground, 0.75 * k), if i % 4 == 0 { s.accent } else { s.pale });
    }
    laundry_poles(g, c, rng, &front, h.ground, h.up, h.fh, 0.35 * if better(c) { 0.3 } else { 1.0 });
    grime(g, c, rng, &front, h.ground, h.top, 0.4);
    galleries(g, c, rng, &st, &s, &h, &back);
    // The end walls: windowless, one field of color with the number on it.
    for face in faces.iter().filter(|x| x.out.x.abs() > 0.5) {
        hk::wall_box(g, c, Tile, face, 0.0, (h.ground + h.top + 0.9) * 0.5, 0.0, Vec3::new(face.len * 0.62, h.top + 0.9 - h.ground, 0.14), s.accent);
        for q in 0..h.up {
            face.glaze(g, c, face.len * 0.41, h.y(q) + h.fh * 0.6, 0.04, 0.55 * k, h.fh * 0.4, Pane::Dark);
        }
        grime(g, c, rng, face, h.ground, h.top, 0.5);
    }
    g.lod(Lod::Mid, |g| {
        for q in 1..h.up {
            hk::wall_box(g, c, Concrete, &front, 0.0, h.y(q) - 0.02, 0.0, Vec3::new(front.len, 0.16, 0.09), s.pale);
        }
    });
    if let Some(q) = h.refuge() {
        refuge_floor(g, c, &s, &bar, h.y(q), h.fh);
    }
    let (w, tall) = ((3.6 * k).max(1.6), (foot - 0.95).min(2.9));
    door(g, c, &s, &front, 0.0, w, tall, 2.3);
    let rear = c.faces(&shaft).into_iter().max_by(|a, b| a.out.y.total_cmp(&b.out.y)).expect("four sides");
    door(g, c, &s, &rear, 0.0, w * 0.8, tall, 2.0);
    // The roof: the tank room over the elevators, a frame along the front.
    parapet(g, c, &bar, h.top, 1.0, 0.18, s.s, s.wall);
    ground_plain(g, f, Concrete, &slab_bar(&st, -0.2), h.top + 0.02, [0.33, 0.32, 0.30]);
    let tank = st.at(0.0, BAR.1 - 1.8);
    f.bx(g, Concrete, tank.x, h.top + 1.6, tank.y, Vec3::new(5.4 * k, 3.2, 3.2 * k), mul(s.pale, 0.85));
    course(g, c, Concrete, &shaft, &st.rect(0.0, BAR.1 + depth, SHAFT, depth, 0.25), h.top + 4.3, h.top + 4.6, s.pale);
    if s.way(0x3D, 2) == 0 {
        let line = Face::new(st.at(-SLAB.x + 0.4, BAR.0 + 0.5), st.at(SLAB.x - 0.4, BAR.0 + 0.5), Vec2::new(0.0, -1.0));
        for i in 0..=5 {
            line.bx(g, f, Panel, (i as f32 / 5.0 - 0.5) * line.len, h.top + 1.9, 0.0, Vec3::new(0.4 * k, 3.8, 0.4 * k), s.accent);
        }
        line.bx(g, f, Panel, 0.0, h.top + 3.8, 0.0, Vec3::new(line.len + 0.4 * k, 0.5, 0.9 * k), s.accent);
    } else {
        for q in [-1.0f32, 1.0] {
            let hut = st.rect(q * 11.0, -1.0, 2.6, 2.6, 0.0);
            extrude(g, f, s.s, &hut, h.top, h.top + 2.9, s.wall);
            course(g, c, Concrete, &hut, &st.rect(q * 11.0, -1.0, 2.6, 2.6, 0.25), h.top + 2.7, h.top + 3.0, s.accent);
        }
    }
    g.lod(Lod::Mid, |g| {
        for (u, v) in [(-14.0f32, -3.0f32), (-6.0, -2.0), (6.0, -3.2), (14.5, -2.0)] {
            water_tank(g, f, st.at(u, v), h.top, 0.7 * k, 1.4, Metal, mul(c.palette.steel, 0.9));
        }
    });
    g.lod(Lod::Near, |g| {
        for u in [-16.0f32, -9.0, 3.5, 8.5, 16.2] {
            antenna_mast(g, c, st.at(u, -4.6), h.top, 2.4);
        }
    });
    if h.top > 45.0 {
        aviation_light_local(g, f, c.palette, shaft[0].x + 0.5, h.top + 5.0, shaft[0].y + 0.5, 0.3);
    }
}

/// The galleries along the back of a slab: a deck and a colored rail to
/// every floor, front doors and kitchen windows behind it, a row of lamps
/// over them all night.
#[allow(clippy::too_many_arguments)]
fn galleries(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, st: &Stand, s: &Scheme, h: &Stories, back: &Face) {
    let f = &c.frame;
    let k = st.k;
    let each = back.len / k / HOMES as f32;
    let refuge = h.refuge();
    // From the elevator tower to the stair at each end.
    let (a, b) = (SHAFT * k, (SLAB.x - STAIRS) * k);
    let deep = (DECK - BAR.1) * k;
    let doors = ACCENTS[(s.way(0xD00, ACCENTS.len() as u64)) as usize];
    let lamps = g.get(Glow).colors.len();
    for q in 0..h.up {
        let y = h.y(q);
        for side in [-1.0f32, 1.0] {
            let (t, len) = (side * (a + b) * 0.5, b - a);
            if len < 1.0 {
                continue;
            }
            hk::wall_box(g, c, Concrete, back, t, y - 0.02, 0.0, Vec3::new(len, 0.18, deep), s.pale);
            hk::wall_box(g, c, Panel, back, t, y + 0.6, deep - 0.09, Vec3::new(len, 0.98, 0.09), if q % 2 == 0 { s.accent } else { mix(s.accent, s.pale, 0.35) });
            if refuge == Some(q) {
                continue;
            }
            for i in 0..HOMES / 2 {
                let mid = side * (i as f32 + 0.5) * each * k;
                if mid.abs() < a + 0.7 || mid.abs() > b - 0.7 {
                    continue;
                }
                back.decal(g, f, Wood, mid - 0.8 * k, y + 1.1, 0.032, 0.86 * k, 2.0, doors);
                let p = pane(c, rng);
                back.glaze(g, c, mid + 0.55 * k, y + 1.65, crate::depth::PANE, 1.15 * k, 1.0, p);
                g.lod(Lod::Near, |g| {
                    // Behind the steel gate every door has.
                    for j in -2..=2 {
                        back.decal(g, f, Matte, mid - 0.8 * k + j as f32 * 0.16 * k, y + 1.1, 0.061, 0.03, 2.0, [0.45, 0.45, 0.43]);
                    }
                    back.reveal(g, c, mid + 0.55 * k, y + 1.65, 1.15 * k, 1.0, 0.07, REVEAL, mul(s.wall, 0.9));
                });
            }
            for i in 0..2 {
                let at = back.at(side * (a + (b - a) * (i as f32 + 0.5) / 2.0), deep * 0.5);
                f.flat(g, Glow, at.x, y + h.fh - 0.13, at.y, 0.9, 0.12, 0.0, mul(c.palette.lamp, 0.8));
                let m = g.part(Glow);
                // Looked at from below.
                let n = m.indices.len();
                m.indices[n - 6..].chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
                let v = m.normals.len();
                m.normals[v - 4..].iter_mut().for_each(|n| *n = [0.0, -1.0, 0.0]);
            }
        }
        // Slits up the stairs, a wide one at each elevator lobby.
        let shaft = Face::new(st.at(-SHAFT, SLAB.y), st.at(SHAFT, SLAB.y), Vec2::new(0.0, 1.0));
        shaft.glaze(g, c, 0.0, y + h.fh * 0.55, 0.045, 2.4 * k, h.fh * 0.42, Pane::Lit(mul(c.palette.window_cold, 0.6)));
        for side in [-1.0f32, 1.0] {
            let u = side * (SLAB.x - STAIRS * 0.5);
            let sf = Face::new(st.at(u - STAIRS * 0.5, SLAB.y), st.at(u + STAIRS * 0.5, SLAB.y), Vec2::new(0.0, 1.0));
            sf.decal(g, f, Matte, 0.0, y + h.fh * 0.62, 0.03, 1.5 * k, h.fh * 0.5, [0.05, 0.05, 0.055]);
            g.lod(Lod::Near, |g| {
                for j in -2..=2 {
                    sf.decal(g, f, Matte, j as f32 * 0.3 * k, y + h.fh * 0.62, 0.05, 0.07, h.fh * 0.5, s.pale);
                }
            });
        }
    }
    mark_glow(g, lamps, NIGHT_MARK);
}

pub(super) fn slab_marks(g: &mut Geometry, c: &Ctx, no: u8) {
    let st = Stand::of(c, BlockPlan::Slab);
    let h = Stories::of(c, true);
    let bar = c.faces(&slab_bar(&st, 0.0));
    let paint = [0.82, 0.81, 0.77];
    for face in bar.iter().filter(|x| x.out.x.abs() > 0.5) {
        number(g, c, face, 0.0, h.top - 4.0, 0.16, face.len * 0.5, 5.6 * st.k, no, paint);
        number(g, c, face, 0.0, 2.6f32.min(h.ground - 1.6), 0.135, 1.6 * st.k, 1.2 * st.k, no, paint);
    }
    let (w, tall) = ((3.6 * st.k).max(1.6), (h.ground - 1.5).min(2.9));
    if let Some(front) = bar.iter().max_by(|a, b| (-a.out.y).total_cmp(&-b.out.y)) {
        door_sign(g, c, front, 0.0, w, tall, &format!("BLOCK {no}"));
    }
    let rear = Face::new(st.at(-SHAFT, SLAB.y), st.at(SHAFT, SLAB.y), Vec2::new(0.0, 1.0));
    door_sign(g, c, &rear, 0.0, w * 0.8, tall, &format!("BLOCK {no}"));
    // Its number high on the elevator tower too, seen over the trees.
    number(g, c, &rear, 0.0, h.top + 2.2, 0.02, 4.2 * st.k, 2.9 * st.k, no, paint);
}

// ── the luxury tower ─────────────────────────────────────────────────────────

const LUXE: Vec2 = Vec2::new(12.0, 11.0);
/// Its corners are cut by this much.
const CUT: f32 = 3.0;

fn luxe_outline(st: &Stand, half: Vec2, cut: f32, grow: f32) -> Vec<Vec2> {
    let (w, d, q) = (half.x + grow / st.k, half.y + grow / st.k, cut + grow / st.k * 0.586);
    [(-w + q, -d), (w - q, -d), (w, -d + q), (w, d - q), (w - q, d), (-w + q, d), (-w, d - q), (-w, -d + q)].iter().map(|&(u, v)| st.at(u, v)).collect()
}

pub(super) fn luxe_site(st: &Stand) -> Vec<Vec2> {
    luxe_outline(st, LUXE - Vec2::splat(1.3), CUT - 0.6, 0.0)
}

pub fn luxe(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let st = Stand::of(c, BlockPlan::Luxe);
    let s = Scheme::of(c, rng);
    let h = Stories::of(c, true);
    let k = st.k;
    let core = LUXE - Vec2::splat(1.3);
    let glass = pick(rng, &c.palette.glass);
    let stone = mix(s.pale, [0.80, 0.77, 0.70], 0.5);
    let poly = luxe_outline(&st, core, CUT - 0.6, 0.0);
    // The lobby floor in stone and tall glass, the shaft in glass over it.
    extrude(g, f, Glass, &poly, 0.0, h.top, glass);
    let foot = h.ground - 0.35;
    course(g, c, Stone, &poly, &luxe_outline(&st, core, CUT - 0.6, 0.9), foot, h.ground + 0.05, stone);
    let refuge = h.refuge();
    let faces = c.faces(&poly);
    let deck_out = luxe_outline(&st, LUXE, CUT, 0.0);
    let lit = mul(c.palette.window_warm, 0.6);
    for q in 0..h.up {
        let y = h.y(q);
        // A deck around every other floor all the way, between them only
        // the corners: the same rhythm up the whole tower.
        let ring = if q % 2 == 0 { &deck_out } else { &luxe_outline(&st, LUXE - Vec2::splat(0.55), CUT, 0.0) };
        band(g, f, Stone, ring, ring, y - 0.14, y + 0.1, stone);
        let (a, b) = (f.poly3(&poly, y + 0.1), f.poly3(ring, y + 0.1));
        let (lo, hi) = (f.poly3(&poly, y - 0.14), f.poly3(ring, y - 0.14));
        let m = g.part(Stone);
        for i in 0..poly.len() {
            let j = (i + 1) % poly.len();
            m.quad_facing([a[i], a[j], b[j], b[i]], Vec3::Y, rgba(mul(stone, 0.92)));
            m.quad_facing([lo[i], lo[j], hi[j], hi[i]], -Vec3::Y, rgba(mul(stone, 0.7)));
        }
        if refuge == Some(q) {
            for face in &faces {
                face.decal(g, f, Matte, 0.0, y + h.fh * 0.5, 0.026, face.len - 0.2, h.fh * 0.7, [0.05, 0.05, 0.055]);
            }
            continue;
        }
        for face in &faces {
            let n = (face.len / 3.1).round().max(1.0) as i32;
            for i in 0..n {
                let t = (i as f32 + 0.5 - n as f32 * 0.5) * face.len / n as f32;
                let p = match pane(c, rng) {
                    Pane::Lit(col) => Pane::Lit(mix(col, lit, 0.4)),
                    p => p,
                };
                face.glaze(g, c, t, y + h.fh * 0.5, crate::depth::PANE, face.len / n as f32 - 0.22, h.fh * 0.72, p);
            }
        }
        g.lod(Lod::Mid, |g| {
            // Glass rails with a steel handrail, set back from the edge.
            let rail = luxe_outline(&st, if q % 2 == 0 { LUXE } else { LUXE - Vec2::splat(0.55) }, CUT, -0.1);
            band(g, f, Glass, &rail, &rail, y + 0.1, y + 1.15, mul(glass, 1.25));
            for r in c.faces(&rail) {
                r.bx(g, f, Metal, 0.0, y + 1.18, 0.0, Vec3::new(r.len, 0.05, 0.06), [0.62, 0.62, 0.60]);
            }
            for face in &faces {
                let n = (face.len / 3.1).round().max(1.0) as i32;
                for i in 0..=n {
                    face.bx(g, f, Metal, (i as f32 / n as f32 - 0.5) * face.len, y + h.fh * 0.5, 0.07, Vec3::new(0.09, h.fh, 0.13), mul(s.frame, 0.8));
                }
            }
        });
    }
    // Stone blades up the four corners tie the decks together.
    for (i, face) in faces.iter().enumerate() {
        if i % 2 == 1 {
            hk::wall_box(g, c, Stone, face, 0.0, (h.top + 3.0) * 0.5, 0.0, Vec3::new(0.7 * k, h.top + 3.0, 1.15 * k), stone);
        }
    }
    let front = c.front_face(&poly);
    let rear = faces.iter().copied().max_by(|a, b| a.out.y.total_cmp(&b.out.y)).expect("eight sides");
    for face in [&front, &rear] {
        facade_lobby(g, c, &s, face, foot, stone);
    }
    // The crown: a lantern of glass inside a stone frame.
    let y = h.top;
    course(g, c, Stone, &poly, &deck_out, y - 0.1, y + 0.35, stone);
    felt_roof(g, c, &luxe_outline(&st, core, CUT - 0.6, 0.0), y + 0.35, 0.3);
    let inner = luxe_outline(&st, core - Vec2::splat(2.2), CUT - 1.0, 0.0);
    extrude(g, f, Glass, &inner, y + 0.3, y + 5.2, mul(glass, 1.1));
    let from = g.get(Glow).colors.len();
    glow_outline(g, c, &luxe_outline(&st, core - Vec2::splat(2.0), CUT - 1.0, 0.0), y + 0.8, 0.14, mul(c.palette.window_warm, 1.2));
    glow_outline(g, c, &luxe_outline(&st, core - Vec2::splat(2.0), CUT - 1.0, 0.0), y + 5.3, 0.16, mul(c.palette.window_warm, 1.4));
    mark_glow(g, from, NIGHT_MARK);
    let ring = luxe_outline(&st, core - Vec2::splat(0.4), CUT - 0.6, 0.0);
    crown_frame(g, c, &ring, y + 0.3, 5.4, 0.42 * k, Stone, stone, &[]);
    for r in c.faces(&ring) {
        r.bx(g, f, Stone, 0.0, y + 5.9, 0.0, Vec3::new(r.len + 0.3, 0.5, 0.8 * k), stone);
    }
    if y > 45.0 {
        aviation_light_local(g, f, c.palette, st.o.x, y + 5.6, st.o.y, 0.35);
    }
}

/// The lobby of the luxury tower: two floors of glass between stone fins
/// under a deep canopy.
fn facade_lobby(g: &mut Geometry, c: &Ctx, s: &Scheme, face: &Face, top: f32, stone: [f32; 3]) {
    let f = &c.frame;
    let w = face.len - 1.2;
    let h = (top - 0.5).max(2.4);
    face.glaze(g, c, 0.0, h * 0.5 + 0.1, 0.05, w, h - 0.2, Pane::Dark);
    face.decal(g, f, Glow, 0.0, h * 0.5 + 0.1, 0.066, w * 0.96, h - 0.4, mul(c.palette.window_warm, 0.85));
    let n = (w / 2.4).round().max(2.0) as i32;
    for i in 0..=n {
        let t = (i as f32 / n as f32 - 0.5) * w;
        if t.abs() > 1.4 {
            hk::wall_box(g, c, Stone, face, t, h * 0.5, 0.0, Vec3::new(0.32, h, 0.7), stone);
        }
    }
    canopy(g, c, face, 0.0, h * 0.72 + 0.3, 6.4f32.min(w), 2.7, mul(s.frame, 0.6));
    g.lod(Lod::Mid, |g| {
        for t in [-1.0f32, 0.0, 1.0] {
            face.bx(g, f, Metal, t, 1.25, 0.1, Vec3::new(0.08, 2.5, 0.1), [0.45, 0.38, 0.22]);
        }
        face.bx(g, f, Metal, 0.0, 2.5, 0.1, Vec3::new(2.1, 0.1, 0.1), [0.45, 0.38, 0.22]);
        for t in [-2.9f32, 2.9] {
            if t.abs() < w * 0.5 {
                let p = face.at(t, 1.5);
                crate::props::planter(g, f.to_world(p.x, p.y), 0.0, crate::props::Planter::Tub, 0.55, mul(stone, 0.6), c.palette.foliage);
            }
        }
    });
}

pub(super) fn luxe_marks(g: &mut Geometry, c: &Ctx, no: u8) {
    let st = Stand::of(c, BlockPlan::Luxe);
    let h = Stories::of(c, true);
    let poly = luxe_outline(&st, LUXE - Vec2::splat(1.3), CUT - 0.6, 0.0);
    let faces = c.faces(&poly);
    // Discreet: "TOWER 3" in lit letters along the canopy, front and back.
    let y = (h.ground - 0.85).max(2.4) * 0.72 + 0.3;
    for face in faces.iter().filter(|x| x.out.y.abs() > 0.9) {
        super::super::eatout::face_words(g, c, face, 0.0, y + 0.42, 2.6, 4.6, 0.55, &format!("TOWER {no}"), Glow, mul(c.palette.window_warm, 1.7), 0.14, 0.0);
    }
    // And its number on the crown, on the stone of the end walls.
    let ring = luxe_outline(&st, LUXE - Vec2::splat(1.7), CUT - 0.6, 0.0);
    for r in c.faces(&ring).iter().filter(|x| x.out.x.abs() > 0.9) {
        number(g, c, r, 0.0, h.top + 3.2, 0.03, 3.4 * st.k, 2.6 * st.k, no, mul([0.80, 0.77, 0.70], 1.0));
    }
}
