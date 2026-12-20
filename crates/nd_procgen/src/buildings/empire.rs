//! [r25-stories] The Empire District's look (Harvey 2026-12-01: Foundry Row
//! becomes a New York story, "a lot of people and shops and buildings and
//! stuff so probably not factories anymore"): brownstone rows with high
//! stoops, brick walk-ups with fire escapes down their fronts, cast-iron
//! lofts with tall arched bays, pre-war apartment blocks with a limestone
//! base and a doorman's canopy, Art Deco setback towers, bodegas and delis
//! on the corners, and the chrome diner. Water towers stand on the roofs;
//! ghost signs and fire escapes come from the Brick & Steel look it
//! replaces (`brick.rs`, whose lofts the district keeps).
//!
//! [r25-empireind] Its light industry (New York's industrial areas today):
//! the brick warehouse with its loading dock, the food market hall and the
//! studio block, at the end of this file.
//!
//! Every choice comes from the building's seed (its stream and hashes of
//! it), so the same building is the same from every camera. Fine trim
//! (railings, sills, glazing bars) goes into the detail layers.

use super::brick::{chimney_stack, ghost_sign, light, steel_window, wall_lamp, water_tower, Paint};
use super::kit::*;
use super::parts::*;
use super::{Ctx, Face};
use crate::depth::{FRAME, PANE};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

/// Brownstone (sandstone) in its browns.
const BROWNSTONE: [[f32; 3]; 4] = [[0.30, 0.18, 0.13], [0.34, 0.21, 0.15], [0.27, 0.17, 0.13], [0.36, 0.24, 0.18]];
/// New York brick: red, dark red, brown, buff, a yellowish cream.
const NY_BRICK: [[f32; 3]; 5] = [[0.45, 0.20, 0.13], [0.38, 0.17, 0.12], [0.36, 0.24, 0.17], [0.58, 0.46, 0.32], [0.62, 0.54, 0.40]];
/// Limestone of a base, a cornice or a Deco tower.
const LIMESTONE: [f32; 3] = [0.70, 0.66, 0.58];
/// Cast iron painted: cream, pale grey, sage, ochre, white.
const IRON_PAINT: [[f32; 3]; 5] = [[0.78, 0.74, 0.62], [0.62, 0.63, 0.62], [0.48, 0.55, 0.46], [0.70, 0.58, 0.38], [0.84, 0.83, 0.80]];
/// Black iron of railings and fire escapes.
const IRON: [f32; 3] = [0.06, 0.06, 0.07];
/// Doors: oxblood, black, deep green, brown varnish.
const DOORS: [[f32; 3]; 4] = [[0.34, 0.07, 0.06], [0.06, 0.06, 0.07], [0.10, 0.22, 0.15], [0.30, 0.18, 0.10]];
/// Awnings of the corner shops: red, green, yellow, blue.
const AWNINGS: [[f32; 3]; 4] = [[0.62, 0.06, 0.05], [0.06, 0.38, 0.14], [0.85, 0.66, 0.05], [0.07, 0.18, 0.48]];
/// Lit sign colours of a bodega: red, white, yellow, green neon.
const BODEGA_NEON: [[f32; 3]; 4] = [[2.8, 0.3, 0.25], [2.4, 2.4, 2.3], [2.8, 2.2, 0.4], [0.4, 2.6, 0.6]];
/// Diner chrome.
const CHROME: [f32; 3] = [0.78, 0.80, 0.82];

/// One building's paint (`brick::Paint`, for the shared windows).
fn paint(c: &Ctx, rng: &mut impl Rng, wall: [f32; 3]) -> Paint {
    let soot = 1.0 - 0.2 * c.wear;
    Paint { brick: mul(wall, soot * rng.random_range(0.93..1.06)), dark: mul(wall, 0.6), trim: mul(LIMESTONE, 1.0 - 0.25 * c.wear), steel: mul(IRON, rng.random_range(1.0..2.2)), roof: [0.15, 0.14, 0.14], door: pick(rng, &DOORS) }
}

/// How far out from `face` something `w` wide centred `t` may reach, up to
/// `max`, with its two outer corners and its middle still on the lot.
fn room_out(c: &Ctx, face: &Face, t: f32, w: f32, max: f32) -> f32 {
    let mut d = max.min(c.reach_out(face));
    while d > 0.0 {
        if [-0.5f32, 0.0, 0.5].iter().all(|k| c.inside_local(face.at(t + k * w, d))) {
            return d;
        }
        d -= 0.1;
    }
    0.0
}

/// A flat roof inside a low parapet with its coping.
fn flat_top(g: &mut Geometry, c: &Ctx, poly: &[Vec2], h: f32, col: [f32; 3]) {
    parapet(g, c, poly, h, 0.8, 0.3, Brick, col);
    cornice(g, c, poly, h + 0.86, 0.12, 0.08, Stone, LIMESTONE);
    let roof = offset_poly(poly, 0.32);
    if roof.len() >= 3 {
        ground(g, &c.frame, RoofFelt, &roof, h + 0.03, [0.15, 0.14, 0.14]);
    }
}

/// A deep bracketed cornice over a face (the walk-ups' and brownstones'
/// pressed-metal cornice): a slab out over the street on brackets.
fn bracket_cornice(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, col: [f32; 3]) {
    let f = &c.frame;
    let out = room_out(c, face, 0.0, face.len + 0.3, 0.7);
    if out < 0.2 || face.len < 2.0 {
        return;
    }
    // Back faces a little apart (inside the wall: no shared plane).
    // Within its own face (a row's houses each have theirs, end to end).
    face.bx(g, f, Metal, 0.0, y, out * 0.5 + 0.01, Vec3::new(face.len - 0.04, 0.45, out - 0.02), col);
    face.bx(g, f, Metal, 0.0, y - 0.32, out * 0.3 + 0.03, Vec3::new(face.len - 0.05, 0.2, out * 0.6 - 0.02), mul(col, 0.85));
    g.lod(Lod::Mid, |g| {
        let n = (face.len / 1.4).floor().max(2.0) as i32;
        for k in 0..=n {
            let t = (-face.len * 0.5 + face.len * k as f32 / n as f32).clamp(-face.len * 0.5 + 0.25, face.len * 0.5 - 0.25);
            face.bx(g, f, Metal, t, y - 0.55, out * 0.4 + 0.05, Vec3::new(0.18, 0.6, out * 0.8 - 0.06), mul(col, 0.9));
        }
    });
}

/// Iron railing along a face, `d` out from it (detail): posts and rails.
fn railing(g: &mut Geometry, c: &Ctx, face: &Face, t0: f32, t1: f32, d: f32, y: f32) {
    let f = &c.frame;
    g.lod(Lod::Mid, |g| {
        let len = (t1 - t0).abs();
        if len < 0.3 {
            return;
        }
        face.bx(g, f, Matte, (t0 + t1) * 0.5, y + 0.95, d, Vec3::new(len, 0.05, 0.05), IRON);
        g.lod(Lod::Near, |g| {
            let n = (len / 0.14).floor() as i32;
            for k in 0..=n {
                face.bx(g, f, Matte, t0.min(t1) + len * k as f32 / n.max(1) as f32, y + 0.5, d, Vec3::new(0.025, 0.95, 0.025), IRON);
            }
        });
    });
}

/// A stoop: steps from the pavement up to a parlour door `rise` high,
/// `w` wide, `t` along the face, running `run` out from it, with iron
/// rails on both sides.
#[allow(clippy::too_many_arguments)]
fn stoop(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, rise: f32, run: f32, stone: [f32; 3]) {
    let f = &c.frame;
    let steps = (rise / 0.19).round().max(2.0) as i32;
    let sh = rise / steps as f32;
    // Each step a slab of its own, shorter as it rises (no faces shared).
    for k in 0..steps {
        let dep = run * (steps - k) as f32 / steps as f32;
        face.bx(g, f, Stone, t, sh * (k as f32 + 0.5), dep * 0.5, Vec3::new(w, sh, dep), mul(stone, 1.0 - 0.02 * k as f32));
    }
    g.lod(Lod::Mid, |g| {
        for s in [-1.0f32, 1.0] {
            let ts = t + s * (w * 0.5 + 0.06);
            let a = f.at2(face.at(ts, run - 0.1), 1.0);
            let b = f.at2(face.at(ts, 0.3), rise + 1.0);
            g.part(Matte).beam(a, b, 0.05, rgba(IRON));
            // Newel post at the foot.
            face.bx(g, f, Matte, ts, 0.55, run - 0.1, Vec3::new(0.09, 1.1, 0.09), IRON);
        }
    });
}

/// A door with a transom and a stone surround, its sill at `y`.
fn front_door(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, pt: &Paint, stone: [f32; 3]) {
    let f = &c.frame;
    face.decal(g, f, Stone, t, y + h * 0.5 + 0.25, FRAME * 0.5, w + 0.6, h + 0.9, stone);
    face.decal(g, f, Wood, t, y + h * 0.5, FRAME, w, h, pt.door);
    let fan = light(c, &mut nd_sim::rng_for(c.seed ^ (t.to_bits() as u64), 3));
    face.glaze(g, c, t, y + h + 0.3, PANE, w, 0.42, fan);
    g.lod(Lod::Mid, |g| face.bx(g, f, Stone, t, y + h + 0.78, 0.12, Vec3::new(w + 0.9, 0.18, 0.24), stone));
}

/// Tall sash windows across a face for `floors` storeys from `y0`, `per`
/// windows a bay: with stone lintels (the shared steel window) in pairs.
#[allow(clippy::too_many_arguments)]
fn sash_rows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32, ts: &[f32], w: f32, hf: f32, pt: &Paint) {
    for k in 0..floors {
        let y = y0 + k as f32 * fh + fh * 0.52;
        for &t in ts {
            steel_window(g, c, face, t, y, w, fh * hf, 1, 2, light(c, rng), pt);
        }
    }
}

/// Window positions across `len` at about `spacing`, leaving `margin`.
fn bays(len: f32, spacing: f32, margin: f32) -> Vec<f32> {
    let usable = len - margin * 2.0;
    let n = (usable / spacing).floor().max(1.0) as i32;
    let step = usable / n as f32;
    (0..n).map(|i| -usable * 0.5 + (i as f32 + 0.5) * step).collect()
}

/// A rooftop water tower on a roof `r` at `y`, if there is room.
fn roof_tank(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, r: &R, y: f32) {
    if r.w() < 6.0 || r.d() < 6.0 {
        return;
    }
    let rt = (r.w().min(r.d()) * 0.14).clamp(1.2, 2.2);
    let u = if coin(rng, 0.5) { r.u0 + rt + 1.0 } else { r.u1 - rt - 1.0 };
    let p = Vec2::new(u, r.v1 - rt - 1.0);
    if c.inside_local(p) {
        water_tower(g, c, rng, p, y, rt);
    }
}

/// Something small for a scrap of a lot: a two-storey brick shop.
fn small(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let r = R::of(&c.poly);
    let Some(r) = fit(c, r.inset(0.2), 2.0) else { return };
    let wall = pick(rng, &NY_BRICK);
    let pt = paint(c, rng, wall);
    let h = c.fh().min(3.6) * 2.0;
    block(g, c, Brick, &r, 0.0, h, pt.brick);
    flat_top(g, c, &r.poly(), h, pt.brick);
    let front = r.front();
    if front.len > 1.6 {
        steel_window(g, c, &front, 0.0, h * 0.75, (front.len * 0.5).min(2.0), 1.4, 1, 2, light(c, rng), &pt);
        awning_band(g, c, rng, &front, 0.0, 2.9, front.len * 0.9);
    }
}

/// A shop awning in one of the corner shops' colours.
fn awning_band(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32) {
    let f = &c.frame;
    let out = room_out(c, face, t, w, 1.3);
    if out < 0.4 || w < 0.8 {
        return;
    }
    let col = mul(pick(rng, &AWNINGS), 1.0 - 0.35 * c.wear);
    face.bx(g, f, Tarp, t, y, out * 0.5, Vec3::new(w, 0.08, out), col);
    face.bx(g, f, Tarp, t, y - 0.22, out - 0.02, Vec3::new(w, 0.44, 0.05), col);
}

/// Lit words over a shop (`Glow`, the signs' neon mark).
fn neon_words(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, text: &str, col: [f32; 3]) {
    let from = g.get(Glow).colors.len();
    super::eatout::face_words(g, c, face, t, y, FRAME + 0.006, w, h, text, Glow, col, 0.16, 0.0);
    mark_glow(g, from, super::NEON_MARK);
}

// ── brownstones ──────────────────────────────────────────────────────────────

/// A row of brownstones: three to five storeys of sandstone set back
/// behind an areaway, one house every six metres or so, each with a high
/// stoop up to its parlour door, tall windows with stone hoods, a
/// bracketed cornice, an iron railing along the areaway; basement windows
/// under the stoops. A wide lot builds a wider house (the mansion).
pub fn brownstone(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, mansion: bool) {
    let stone = pick(rng, &BROWNSTONE);
    let pt = paint(c, rng, stone);
    let fh = c.fh().clamp(3.2, 3.6);
    let floors = (c.floors as i32).clamp(3, 5);
    let parlour = 1.5;
    let h = parlour + floors as f32 * fh;
    let area = R::of(&c.poly);
    // The areaway and stoop in front: as deep as the lot allows.
    let set = (area.d() * 0.18).clamp(1.8, 3.0);
    let depth = (area.d() - set - 1.0).clamp(8.0, 16.0);
    let Some(row) = fit(c, R::new(area.u0 + 0.2, area.u1 - 0.2, area.v0 + set, area.v0 + set + depth), 5.0) else {
        small(g, c, rng);
        return;
    };
    let n = if mansion { ((row.w() / 11.0).round() as i32).max(1) } else { ((row.w() / 6.2).round() as i32).max(1) };
    let hw = row.w() / n as f32;
    let room = row.v0 - area.v0;
    for i in 0..n {
        let hr = R::new(row.u0 + i as f32 * hw, row.u0 + (i + 1) as f32 * hw, row.v0, row.v1);
        let tone = mul(stone, rng.random_range(0.92..1.08));
        block(g, c, Stone, &hr, 0.0, h, tone);
        let front = hr.front();
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let dt = side * hw * 0.3;
        // Parlour floor up the stoop; the basement door under it.
        if room > 1.3 {
            stoop(g, c, &front, dt, 1.5, parlour, room.min(2.8) - 0.2, mul(tone, 1.05));
        }
        front_door(g, c, &front, dt, parlour, 1.1, 2.5, &Paint { door: pick(rng, &DOORS), ..pt }, mul(tone, 0.85));
        steel_window(g, c, &front, -dt, 0.6, 1.0, 0.7, 2, 1, light(c, rng), &pt);
        let w = (hw * 0.17).clamp(0.85, 1.25);
        let others: Vec<f32> = if hw > 7.5 { vec![-dt * 0.15, -dt] } else { vec![-dt] };
        for k in 0..floors {
            let y = parlour + k as f32 * fh + fh * 0.5;
            let ts: Vec<f32> = if k == 0 { others.clone() } else if hw > 7.5 { vec![-hw * 0.3, 0.0, hw * 0.3] } else { vec![-hw * 0.25, hw * 0.05, hw * 0.3] };
            for t in ts {
                steel_window(g, c, &front, t, y, w, fh * 0.62, 1, 2, light(c, rng), &pt);
                // A stone hood over each window.
                g.lod(Lod::Mid, |g| front.bx(g, &c.frame, Stone, t, y + fh * 0.36, 0.1, Vec3::new(w + 0.4, 0.22, 0.2), mul(tone, 0.82)));
            }
        }
        bracket_cornice(g, c, &front, h - 0.3, mul(tone, 0.7));
        let back = hr.back();
        sash_rows(g, c, rng, &back, parlour, floors, fh, &[-hw * 0.22, hw * 0.22], w, 0.55, &pt);
        if i > 0 {
            chimney_stack(g, c, Vec2::new(hr.u0, hr.c().y + 2.0), h - 0.4, h + 1.4, h, 0.9, &pt);
        }
        if room > 1.3 {
            // The areaway railing, either side of the stoop.
            let t0 = -hw * 0.5 + 0.2;
            let t1 = hw * 0.5 - 0.2;
            let (a, b) = if side < 0.0 { (dt + 1.0, t1) } else { (t0, dt - 1.0) };
            railing(g, c, &front, a, b, room.min(2.8) - 0.3, 0.0);
        }
        if coin(rng, 0.3) {
            wall_lamp(g, c, &front, dt + side * 1.1, parlour + 2.6);
        }
        grime(g, c, rng, &front, 0.0, h, 0.6 + 1.5 * c.wear);
    }
    let poly = row.poly();
    parapet(g, c, &poly, h, 0.5, 0.3, Stone, mul(stone, 0.9));
    ground(g, &c.frame, RoofFelt, &offset_poly(&poly, 0.32), h + 0.03, [0.15, 0.14, 0.14]);
    for face in [row.left(), row.right()] {
        if face.len > 3.0 {
            downpipes(g, c, rng, &face, h);
        }
    }
    // Back gardens behind a fence.
    if area.v1 - row.v1 > 3.0 {
        ground(g, &c.frame, Foliage, &clip_box(&c.poly, row.u0, row.u1, row.v1 + 0.1, area.v1 - 0.3), 0.04, [0.16, 0.26, 0.11]);
    }
}

// ── walk-ups ─────────────────────────────────────────────────────────────────

/// A brick walk-up: five or six storeys, three to five bays, a zigzag fire
/// escape down the front, a bracketed cornice, a shop or two on the ground
/// floor on commercial land (or a stoop and a door), a water tower.
pub fn walk_up(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let wall = pick(rng, &NY_BRICK);
    let pt = paint(c, rng, wall);
    let fh = c.fh().clamp(3.0, 3.4);
    let floors = (c.floors as i32).clamp(4, 7);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    let depth = (area.d() * 0.75).clamp(9.0, 20.0);
    let Some(r) = fit(c, R::new(area.u0 + 0.2, area.u1 - 0.2, area.v0 + 0.4, area.v0 + 0.4 + depth), 5.0) else {
        small(g, c, rng);
        return;
    };
    let shops = c.land_use != nd_sim::LandUse::Residential || coin(rng, 0.35);
    let poly = r.poly();
    block(g, c, Brick, &r, 0.0, h, pt.brick);
    cornice(g, c, &poly, 0.4, 0.8, 0.05, Brick, pt.dark);
    let front = r.front();
    let ts = bays(front.len, 2.6, 0.8);
    let w = 1.1;
    sash_rows(g, c, rng, &front, fh, floors - 1, fh, &ts, w, 0.58, &pt);
    if !shops {
        // The ground floor's windows either side of the door.
        let ground: Vec<f32> = ts.iter().copied().filter(|t| t.abs() > 1.6).collect();
        sash_rows(g, c, rng, &front, 0.0, 1, fh, &ground, w, 0.5, &pt);
    }
    if shops {
        let units = ((front.len - 1.0) / 6.0).floor().max(1.0) as i32;
        let uw = (front.len - 1.0) / units as f32;
        for k in 0..units {
            let t = -(front.len - 1.0) * 0.5 + (k as f32 + 0.5) * uw;
            face_shop(g, c, rng, &front, t, uw * 0.9, fh);
        }
    } else {
        front_door(g, c, &front, 0.0, 0.3, 1.2, 2.4, &pt, LIMESTONE);
    }
    bracket_cornice(g, c, &front, h - 0.25, mul(pick(rng, &IRON_PAINT), 0.6));
    // Fire escapes down the front over the middle bays.
    if front.len > 7.0 && c.reach_out(&front) > 1.3 {
        fire_escape(g, c, rng, &front, 0.0, 0.0, floors, fh);
    }
    for face in [r.right(), r.back(), r.left()] {
        if face.len < 3.0 {
            continue;
        }
        if face_is_outer(&face, &c.lot_poly) || coin(rng, 0.5) {
            sash_rows(g, c, rng, &face, 0.0, floors, fh, &bays(face.len, 3.2, 1.0), w, 0.5, &pt);
        } else if floors >= 4 && coin(rng, 0.5) {
            ghost_sign(g, c, rng, &face, 0.0, h - fh * 2.2, h - 0.6, (face.len * 0.7).min(12.0), &pt);
        }
    }
    flat_top(g, c, &poly, h, pt.brick);
    roof_tank(g, c, rng, &r, h);
    grime(g, c, rng, &front, 0.0, h, 1.0 + 2.0 * c.wear);
}

/// A corner-shop front `w` wide at `t`: plate glass, a roll-down gate, an
/// awning, a fascia with the shop's lit name.
fn face_shop(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, w: f32, fh: f32) {
    let f = &c.frame;
    let shut = coin(rng, c.wear * 0.5);
    if shut {
        face.decal(g, f, Metal, t, fh * 0.42, FRAME, w * 0.9, fh * 0.78, [0.42, 0.43, 0.44]);
    } else {
        face.glaze(g, c, t, fh * 0.42, PANE, w * 0.85, fh * 0.66, Pane::Lit(mul(pick(rng, &[[1.3, 1.25, 1.1], [1.2, 1.1, 0.85]]), rng.random_range(0.55..0.85))));
        face.decal(g, f, Matte, t + w * 0.33, fh * 0.37, FRAME, 1.0, 2.3, DARK);
    }
    face.decal(g, f, Matte, t, fh * 0.86, FRAME + 0.004, w * 0.98, 0.6, [0.08, 0.08, 0.09]);
    awning_band(g, c, rng, face, t, fh * 0.75, w * 0.9);
}

// ── cast-iron lofts ──────────────────────────────────────────────────────────

/// A cast-iron loft (SoHo): five to seven tall storeys whose front is
/// painted iron, columns between tall arched bays, a heavy cornice, plate
/// glass shops on the ground floor, a fire escape, a water tower.
pub fn cast_iron_loft(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let iron = mul(pick(rng, &IRON_PAINT), 1.0 - 0.2 * c.wear);
    let side_wall = pick(rng, &NY_BRICK);
    let pt = Paint { trim: iron, ..paint(c, rng, side_wall) };
    let fh = c.fh().clamp(3.8, 4.4);
    let floors = (c.floors as i32).clamp(4, 8);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    let Some(r) = fit(c, R::new(area.u0 + 0.2, area.u1 - 0.2, area.v0 + 0.3, area.v1 - (area.d() * 0.15).min(4.0)), 6.0) else {
        small(g, c, rng);
        return;
    };
    let poly = r.poly();
    block(g, c, Brick, &r, 0.0, h, pt.brick);
    let front = r.front();
    // The iron front: a skin over the brick.
    front.decal(g, f, Metal, 0.0, h * 0.5, FRAME * 0.4, front.len, h, iron);
    let ts = bays(front.len, 3.4, 0.6);
    let step = if ts.len() > 1 { ts[1] - ts[0] } else { front.len - 1.2 };
    for k in 1..floors {
        let y = k as f32 * fh + fh * 0.5;
        for &t in &ts {
            let w = (step * 0.7).min(2.6);
            front.glaze(g, c, t, y - 0.15, PANE, w, fh * 0.68, light(c, rng));
            // The arch over the bay, then the column beside it.
            front.decal(g, f, Metal, t, y + fh * 0.3, FRAME, w, 0.35, mul(iron, 0.9));
        }
        // An entablature across each floor.
        g.lod(Lod::Mid, |g| front.bx(g, f, Metal, 0.0, k as f32 * fh, 0.14, Vec3::new(front.len, 0.32, 0.24), mul(iron, 0.95)));
    }
    g.lod(Lod::Mid, |g| {
        let edges: Vec<f32> = ts.iter().map(|t| t - step * 0.5).chain(std::iter::once(ts.last().copied().unwrap_or(0.0) + step * 0.5)).collect();
        for t in edges {
            front.bx(g, f, Metal, t, (h - 1.1) * 0.5, 0.18, Vec3::new(0.34, h - 1.1, 0.28), mul(iron, 1.04));
        }
    });
    // Plate glass shops on the ground floor.
    for &t in &ts {
        front.glaze(g, c, t, fh * 0.45, PANE, (step * 0.85).min(3.2), fh * 0.75, if coin(rng, 0.7) { Pane::Lit(mul([1.25, 1.15, 0.95], rng.random_range(0.5..0.85))) } else { Pane::Dark });
    }
    bracket_cornice(g, c, &front, h - 0.2, mul(iron, 0.85));
    for face in [r.right(), r.left(), r.back()] {
        if face.len > 3.0 && (face_is_outer(&face, &c.lot_poly) || coin(rng, 0.4)) {
            sash_rows(g, c, rng, &face, 0.0, floors, fh, &bays(face.len, 3.6, 1.0), 1.2, 0.55, &pt);
        } else if face.len > 6.0 && floors >= 4 {
            ghost_sign(g, c, rng, &face, 0.0, h - fh * 2.0, h - 0.6, (face.len * 0.7).min(14.0), &pt);
        }
    }
    if r.right().len > 7.0 && c.reach_out(&r.right()) > 1.3 {
        fire_escape(g, c, rng, &r.right(), 0.0, fh, floors - 1, fh);
    }
    flat_top(g, c, &poly, h, pt.brick);
    roof_tank(g, c, rng, &r, h);
    grime(g, c, rng, &front, 0.0, h, 0.6 + 1.5 * c.wear);
}

// ── pre-war apartment blocks ─────────────────────────────────────────────────

/// A pre-war apartment block: eight to sixteen storeys of brick over two
/// of limestone, punched windows in pairs, a band course over the base, a
/// limestone top storey under a cornice, a doorman's canopy out to the kerb,
/// and the water tower in a brick enclosure on the roof.
pub fn pre_war_block(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let wall = pick(rng, &NY_BRICK);
    let pt = paint(c, rng, wall);
    let fh = c.fh().clamp(3.0, 3.3);
    let floors = (c.floors as i32).clamp(6, 18);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    let Some(r) = fit(c, area.inset(0.4), 9.0) else {
        walk_up(g, c, rng);
        return;
    };
    let poly = r.poly();
    let base = 2.0 * fh;
    extrude(g, f, Stone, &poly, 0.0, base, LIMESTONE);
    extrude(g, f, Brick, &poly, base, h - fh, pt.brick);
    extrude(g, f, Stone, &poly, h - fh, h, mul(LIMESTONE, 0.96));
    cornice(g, c, &poly, base, 0.35, 0.12, Stone, mul(LIMESTONE, 0.9));
    cornice(g, c, &poly, h - 0.2, 0.6, 0.5, Stone, mul(LIMESTONE, 0.85));
    for (i, face) in r.faces().iter().enumerate() {
        if face.len < 4.0 || (i > 0 && !face_is_outer(face, &c.lot_poly) && coin(rng, 0.5)) {
            continue;
        }
        let ts = bays(face.len, 2.2, 1.0);
        for k in 0..floors {
            let y = k as f32 * fh + fh * 0.52;
            if i == 0 && k == 0 {
                continue;
            }
            let stone_floor = k < 2 || k == floors - 1;
            let p = if stone_floor { Paint { brick: LIMESTONE, ..pt } } else { pt };
            for &t in &ts {
                steel_window(g, c, face, t, y, 1.05, fh * 0.56, 1, 2, light(c, rng), &p);
            }
        }
        grime(g, c, rng, face, 0.0, h, 0.5 + 1.5 * c.wear);
    }
    // The entrance and its canopy to the kerb.
    let front = r.front();
    front_door(g, c, &front, 0.0, 0.2, 2.2, 2.8, &Paint { door: [0.4, 0.3, 0.12], ..pt }, mul(LIMESTONE, 0.9));
    let reach = room_out(c, &front, 0.0, 2.6, 6.0);
    if reach > 1.5 {
        let d = reach - 0.3;
        front.bx(g, f, Tarp, 0.0, 3.3, d * 0.5, Vec3::new(2.4, 0.3, d), pick(rng, &[[0.1, 0.12, 0.2], [0.24, 0.05, 0.06], [0.06, 0.16, 0.1]]));
        g.lod(Lod::Mid, |g| {
            for s in [-1.0f32, 1.0] {
                front.bx(g, f, Metal, s * 1.15, 1.65, d - 0.1, Vec3::new(0.06, 3.3, 0.06), [0.55, 0.45, 0.2]);
            }
        });
        front.bx(g, f, Glow, 0.0, 3.13, d * 0.5, Vec3::new(1.4, 0.04, d * 0.6), mul(c.palette.lamp, 0.7));
    }
    // On the roof: a brick tank house with the water tower on it.
    parapet(g, c, &poly, h, 1.0, 0.35, Stone, mul(LIMESTONE, 0.9));
    ground(g, f, RoofFelt, &offset_poly(&poly, 0.36), h + 0.03, [0.15, 0.14, 0.14]);
    let th = R::new(r.c().x - 3.0, r.c().x + 3.0, r.c().y, r.c().y + 5.0);
    if r.w() > 12.0 && r.d() > 12.0 {
        block(g, c, Brick, &th, h, h + 4.0, mul(pt.brick, 0.9));
        cornice(g, c, &th.poly(), h + 4.0, 0.3, 0.1, Stone, LIMESTONE);
        let rt = 2.0;
        let p = th.c();
        water_tower(g, c, rng, p, h + 4.0, rt);
    } else {
        roof_tank(g, c, rng, &r, h);
    }
}

// ── Art Deco setback towers ──────────────────────────────────────────────────

/// An Art Deco setback tower: a limestone and buff-brick shaft that steps
/// back in three or four tiers (the 1916 zoning's wedding cake), each
/// tier's corners chamfered, vertical piers running up between the windows
/// with dark spandrels, a stepped crown with lit fins and a brass-lit
/// lobby. Its height comes from the sim (a tall office or apartment
/// tower; the league towers are `supertall.rs`).
pub fn deco_setback(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let buff = pick(rng, &[[0.68, 0.60, 0.47], [0.72, 0.66, 0.55], [0.60, 0.50, 0.40], LIMESTONE]);
    let fh = c.fh().clamp(3.4, 3.8);
    let floors = (c.floors as i32).clamp(8, 60);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    let Some(r0) = fit(c, area.inset(0.5), 12.0) else {
        pre_war_block(g, c, rng);
        return;
    };
    let tiers = if floors > 30 { 4 } else { 3 };
    let shares: &[f32] = if tiers == 4 { &[0.42, 0.26, 0.18, 0.14] } else { &[0.5, 0.3, 0.2] };
    let spandrel = mul(buff, 0.4);
    let mut y = 0.0;
    let mut r = r0;
    for (i, s) in shares.iter().enumerate() {
        let th = h * s;
        let ch = (r.w().min(r.d()) * 0.12).min(3.0);
        let poly = chamfered(&r, ch);
        let col = if i == 0 { LIMESTONE } else { buff };
        extrude(g, f, Stone, &poly, y, y + th, col);
        cornice(g, c, &poly, y + th, 0.5, 0.15, Stone, mul(col, 0.92));
        // Piers and spandrels: lit windows in vertical strips.
        for face in c.faces(&poly) {
            if face.len < 2.5 {
                continue;
            }
            let ts = bays(face.len, 2.0, 0.8);
            let fl = (th / fh).floor() as i32;
            for k in 0..fl {
                let yy = y + k as f32 * fh + fh * 0.55;
                if i == 0 && k == 0 {
                    continue;
                }
                for &t in &ts {
                    face.glaze(g, c, t, yy, PANE, 1.2, fh * 0.62, light(c, rng));
                }
            }
            g.lod(Lod::Mid, |g| {
                for &t in &ts {
                    face.decal(g, f, Matte, t, y + th * 0.5, FRAME * 0.6, 1.25, th - 0.6, spandrel);
                }
                // [r41-shops] The piers stand proud between the strips and
                // run up through the cornice line (they were the wall).
                let y0 = if i == 0 { y + fh } else { y };
                for w in ts.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let pw = (b - a - 1.45).max(0.15);
                    face.bx(g, f, Stone, (a + b) * 0.5, (y0 + y + th - 0.25) * 0.5, 0.14, Vec3::new(pw, y + th - 0.25 - y0, 0.28), mul(col, 1.04));
                }
            });
            // [r41-shops] (second pass) Each window's head shadow and jamb
            // in its strip, the stone's courses and the rain's streaks.
            for k in 0..fl {
                if i == 0 && k == 0 {
                    continue;
                }
                for &t in &ts {
                    super::facade_kit::opening(g, c, &face, t, y + k as f32 * fh + fh * 0.55, 1.2, fh * 0.62, 0.04, None);
                }
            }
            super::facade_kit::wall_grain(g, c, &face, y, y + th, col, super::facade_kit::Grain::Courses(0.75));
        }
        y += th;
        let inset = (r.w().min(r.d()) * 0.12).max(1.5);
        let next = r.inset(inset);
        if next.w() < 6.0 || next.d() < 6.0 {
            break;
        }
        // [r41-shops] The setback is a roof: a parapet with its coping
        // round the tier's edge, a timber water tank on its legs on one
        // terrace and the tier's plant (mid).
        parapet(g, c, &poly, y, 0.9, 0.25, Stone, mul(col, 0.95));
        g.lod(Lod::Mid, |g| {
            let corner = Vec2::new(r.u0 + (next.u0 - r.u0) * 0.5, r.v1 - (r.v1 - next.v1) * 0.5 - 1.5);
            if i == 0 && next.u0 - r.u0 > 2.6 && c.inside_local(corner) {
                water_tank(g, f, corner, y, 1.0, 2.2, Wood, mul([0.42, 0.30, 0.20], 1.0 - 0.3 * c.wear));
            }
            let ac = Vec2::new(r.u1 - (r.u1 - next.u1) * 0.5, next.c().y);
            if r.u1 - next.u1 > 2.2 {
                f.bx(g, Metal, ac.x, y + 0.6, ac.y, Vec3::new(1.2, 1.2, 2.0), mul(c.palette.steel, 0.85));
                louvres(g, f, ac, y, 2.0, 1.2, 1.2, std::f32::consts::FRAC_PI_2, mul(c.palette.steel, 0.5));
            }
        });
        r = next;
    }
    // The crown: stepped fins lit at night, and a short mast.
    let crown = chamfered(&r.inset((r.w().min(r.d()) * 0.2).max(1.0)), 1.0);
    extrude(g, f, Stone, &crown, y, y + fh * 2.0, buff);
    let from = g.get(Glow).colors.len();
    for face in c.faces(&crown) {
        if face.len < 1.5 {
            continue;
        }
        for k in [-0.3f32, 0.0, 0.3] {
            let hh = fh * (2.6 - k.abs() * 3.0);
            face.bx(g, f, Glow, k * face.len, y + fh * 2.0 + hh * 0.5, 0.05, Vec3::new(0.35, hh, 0.25), [2.6, 2.0, 1.1]);
        }
    }
    mark_glow(g, from, super::NEON_MARK);
    let top = y + fh * 2.0 + fh * 2.6;
    let mp = r.c();
    g.part(Metal).cylinder(f.to_world(mp.x, mp.y), 0.35, 0.08, top - 1.0, top + 8.0, 6, rgba([0.6, 0.58, 0.5]));
    aviation_light_local(g, f, c.palette, mp.x, top + 8.2, mp.y, 0.35);
    // The lobby: bronze doors under a lit transom.
    let front = r0.front();
    let from = g.get(Glow).colors.len();
    front.decal(g, f, Metal, 0.0, 2.2, FRAME, 4.0, 4.4, [0.45, 0.32, 0.14]);
    front.glaze(g, c, 0.0, 1.5, PANE, 3.2, 2.8, Pane::Lit([1.4, 1.1, 0.6]));
    front.bx(g, f, Glow, 0.0, 4.6, 0.06, Vec3::new(3.6, 0.6, 0.06), [2.4, 1.9, 1.0]);
    mark_glow(g, from, NIGHT_MARK);
    // [r41-shops] A stepped granite portal round it, flagpoles over it
    // (mid), and shops in the rest of the street front: the bays' glass,
    // lit at night, framed as real shopfronts ([`bay_dress`]); the lobby
    // floor was a blank stone wall either side of the door.
    // The portal is a frame round the opening (jambs and a head, in two
    // steps), so the bronze doors, their lit glass and the transom sign
    // inside it (to 2.0 m either side, 4.9 m up) stay in view.
    let granite = [0.16, 0.15, 0.15];
    for (k, (x0, x1, top, depth)) in [(2.3f32, 2.6f32, 5.5f32, 0.28f32), (2.0, 2.3, 5.2, 0.16)].into_iter().enumerate() {
        // One finish for both steps: their touching faces share planes.
        let col = granite;
        for s in [-1.0f32, 1.0] {
            front.bx(g, f, Stone, s * (x0 + x1) * 0.5, top * 0.5, depth * 0.5 + 0.01, Vec3::new(x1 - x0, top, depth), col);
        }
        let head0 = if k == 0 { 5.0 } else { 4.95 };
        front.bx(g, f, Stone, 0.0, (head0 + top) * 0.5, depth * 0.5 + 0.01, Vec3::new(2.0 * x0, top - head0, depth), col);
    }
    // The flags lean out only as far as the lot runs in front.
    let reach = (c.reach_out(&front) - 0.3).min(2.3);
    g.lod(Lod::Mid, |g| {
        if reach < 1.2 {
            return;
        }
        for s in [-1.0f32, 1.0] {
            let a = f.at2(front.at(s * 1.6, 0.3), 5.6);
            let b = f.at2(front.at(s * 1.6, reach), 5.6 + 0.5 * reach);
            g.part(Metal).beam(a, b, 0.06, rgba([0.6, 0.58, 0.5]));
            front.bx(g, f, Tarp, s * 1.6, 5.3 + 0.4 * reach, reach - 0.2, Vec3::new(0.02, 0.9, (reach - 1.0).max(0.4)), if s < 0.0 { [0.55, 0.12, 0.12] } else { [0.15, 0.2, 0.45] });
        }
    });
    let shop_h = (fh - 0.4).min(4.0);
    for side in [-1.0f32, 1.0] {
        let (a, b) = (if side < 0.0 { -front.len * 0.5 + 0.8 } else { 3.2 }, if side < 0.0 { -3.2 } else { front.len * 0.5 - 0.8 });
        let n = ((b - a) / 5.0).floor() as i32;
        for k in 0..n {
            let w = (b - a) / n as f32;
            let t = a + (k as f32 + 0.5) * w;
            front.glaze(g, c, t, shop_h * 0.5, PANE, w - 0.3, shop_h, Pane::Dark);
            front.glaze(g, c, t, shop_h * 0.5, PANE + 0.01, w - 0.5, shop_h - 0.4, light(c, rng));
            super::shopfronts::bay_dress(g, c, &front, t, w - 0.1, shop_h, super::shopfronts::Bay::Open, None);
        }
    }
}

/// A rectangle with its corners cut off by `k`.
fn chamfered(r: &R, k: f32) -> Vec<Vec2> {
    let k = k.min(r.w() * 0.3).min(r.d() * 0.3);
    vec![
        Vec2::new(r.u0 + k, r.v0),
        Vec2::new(r.u1 - k, r.v0),
        Vec2::new(r.u1, r.v0 + k),
        Vec2::new(r.u1, r.v1 - k),
        Vec2::new(r.u1 - k, r.v1),
        Vec2::new(r.u0 + k, r.v1),
        Vec2::new(r.u0, r.v1 - k),
        Vec2::new(r.u0, r.v0 + k),
    ]
}

// ── the corner shops ─────────────────────────────────────────────────────────

/// A bodega or deli on the corner: a three- or four-storey walk-up whose
/// ground floor is the shop, lit all night, a bright awning wrapping the
/// corner with its name on it ("DELI GROCERY"), lit signs in the window,
/// flowers and fruit on the pavement, a roll-down gate half up; flats over
/// it with a fire escape.
pub fn bodega(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let wall = pick(rng, &NY_BRICK);
    let pt = paint(c, rng, wall);
    let fh = c.fh().clamp(3.0, 3.4);
    let floors = (c.floors as i32).clamp(2, 5);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    let Some(r) = fit(c, R::new(area.u0 + 0.2, area.u1 - 0.2, area.v0 + 0.5, area.v0 + 0.5 + (area.d() * 0.8).clamp(7.0, 16.0)), 5.0) else {
        small(g, c, rng);
        return;
    };
    let poly = r.poly();
    block(g, c, Brick, &r, 0.0, h, pt.brick);
    let front = r.front();
    sash_rows(g, c, rng, &front, fh, floors - 1, fh, &bays(front.len, 2.6, 0.8), 1.1, 0.58, &pt);
    // The shop: lit glass across the front and round the corner.
    let side = if coin(rng, 0.5) { r.left() } else { r.right() };
    let names = ["DELI GROCERY", "BODEGA", "DELI & GRILL", "GROCERY", "MINI MARKET", "CORNER DELI"];
    let name = names[(c.seed % names.len() as u64) as usize];
    let neon = pick(rng, &BODEGA_NEON);
    let awn = pick(rng, &AWNINGS);
    for face in [front, side] {
        if face.len < 3.0 {
            continue;
        }
        let w = face.len - 1.0;
        face.glaze(g, c, 0.0, fh * 0.42, PANE, w * 0.95, fh * 0.66, Pane::Lit([1.35, 1.3, 1.15]));
        face.decal(g, f, Metal, -w * 0.48, fh * 0.42, FRAME, 0.3, fh * 0.8, [0.4, 0.4, 0.42]);
        let out = room_out(c, &face, 0.0, w, 1.5);
        if out > 0.5 {
            face.bx(g, f, Tarp, 0.0, fh * 0.8, out * 0.5, Vec3::new(w, 0.1, out), awn);
            face.bx(g, f, Tarp, 0.0, fh * 0.8 - 0.3, out - 0.02, Vec3::new(w, 0.6, 0.05), awn);
            // The name on the awning's valance.
            super::eatout::face_words(g, c, &face, 0.0, fh * 0.8 - 0.3, out + 0.01, w * 0.7, 0.36, name, Matte, [0.95, 0.94, 0.9], 0.18, 0.0);
        }
        // Lit signs in the window: OPEN 24 HRS, LOTTO, ATM.
        let signs = ["OPEN 24 HRS", "LOTTO", "ATM", "COLD BEER", "HOT FOOD"];
        for (k, t) in [-0.3f32, 0.05, 0.32].iter().enumerate() {
            if w > 4.0 {
                neon_words(g, c, &face, t * w, fh * 0.55, (w * 0.22).min(2.0), 0.28, signs[(c.seed as usize + k) % signs.len()], if k == 0 { neon } else { pick(rng, &BODEGA_NEON) });
            }
        }
    }
    // Fruit and flowers on the pavement under the awning.
    let out = room_out(c, &front, 0.0, front.len - 1.0, 1.4);
    if out > 1.2 {
        g.lod(Lod::Mid, |g| {
            let n = ((front.len - 2.0) / 1.6).floor().max(0.0) as i32;
            for k in 0..n.min(5) {
                let t = -front.len * 0.4 + k as f32 * 1.6;
                front.bx(g, f, Wood, t, 0.45, 0.6, Vec3::new(1.2, 0.9, 0.7), [0.36, 0.26, 0.16]);
                let fruit = pick(rng, &[[0.85, 0.12, 0.05], [0.95, 0.6, 0.05], [0.35, 0.6, 0.1], [0.9, 0.3, 0.5]]);
                front.bx(g, f, Foliage, t, 0.95, 0.6, Vec3::new(1.1, 0.14, 0.6), fruit);
            }
        });
    }
    if floors >= 3 && front.len > 7.0 && c.reach_out(&front) > 1.3 {
        fire_escape(g, c, rng, &front, front.len * 0.15, fh, floors - 1, fh);
    }
    let cornice_col = mul(pick(rng, &IRON_PAINT), 0.6);
    bracket_cornice(g, c, &front, h - 0.25, cornice_col);
    flat_top(g, c, &poly, h, pt.brick);
    if floors >= 4 {
        roof_tank(g, c, rng, &r, h);
    }
    bodega_dress(g, c, &r, &side, h, fh, floors, &pt, cornice_col);
}

/// [r41-shops] The bodega as a New York corner shop is: cast-iron
/// pilasters at the shop's corners and between its windows, a cornice
/// over the shop under the first floor's sills, its riser under the glass,
/// the roll-down shutters' boxes over the windows, the door framed; the
/// side street's windows above (same sashes as the front, drawn from a
/// stream of their own) and the brick's grain; drains off the back.
#[allow(clippy::too_many_arguments)]
fn bodega_dress(g: &mut Geometry, c: &Ctx, r: &R, side: &Face, h: f32, fh: f32, floors: i32, pt: &Paint, iron: [f32; 3]) {
    use super::eatout::{door_frame, ledge, pilaster, riser};
    use super::facade_kit as fk;
    let f = &c.frame;
    let front = r.front();
    for face in [front, *side] {
        if face.len < 3.0 {
            continue;
        }
        let w = face.len - 1.0;
        for k in [-0.5f32, 0.0, 0.5] {
            if k == 0.0 && w < 6.0 {
                continue;
            }
            pilaster(g, c, &face, k * (w + 0.4), 0.34, fh * 0.78, Metal, iron);
        }
        riser(g, c, &face, 0.0, w * 0.95, 0.55, Metal, mul(iron, 0.8));
        ledge(g, c, &face, 0.0, face.len, fh - 0.12, Metal, iron);
        g.lod(Lod::Mid, |g| face.bx(g, f, Metal, 0.0, fh * 0.8 + 0.42, 0.11, Vec3::new(w * 0.95, 0.3, 0.22), [0.36, 0.37, 0.38]));
        fk::wall_grain(g, c, &face, fh, h, pt.brick, fk::Grain::Brick);
    }
    door_frame(g, c, &front, -front.len * 0.32, 1.0, 2.2, iron);
    if side.len > 4.0 {
        let mut sr = nd_sim::rng_for(c.seed, 0xB0DE);
        sash_rows(g, c, &mut sr, side, fh, floors - 1, fh, &bays(side.len, 2.6, 0.8), 1.1, 0.58, pt);
    }
    fk::roof_drains(g, c, &r.poly(), h, mul(IRON, 2.0));
}

/// The chrome diner: a long low railcar of stainless steel with a band of
/// windows lit warm, a coloured stripe, a stepped barrel roof, a neon
/// DINER sign on the roof and a pole sign, a small car park beside it.
pub fn diner(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let area = R::of(&c.poly);
    let len = (area.w() - 1.2).clamp(8.0, 20.0);
    let d = (area.d() * 0.45).clamp(5.0, 7.5);
    let u0 = area.c().x - len * 0.5;
    let Some(r) = fit(c, R::new(u0, u0 + len, area.v0 + 1.5, area.v0 + 1.5 + d), 4.0) else {
        small(g, c, rng);
        return;
    };
    let h = 3.6;
    let poly = r.poly();
    let stripe = pick(rng, &[[0.62, 0.05, 0.05], [0.05, 0.3, 0.45], [0.06, 0.32, 0.18]]);
    extrude(g, f, Metal, &poly, 0.0, 0.9, mul(CHROME, 0.85));
    extrude(g, f, Metal, &poly, 0.9, h, CHROME);
    // A barrel roof: a few stepped slabs.
    for (k, s) in [(0.0f32, 0.0f32), (0.3, 0.6), (0.5, 1.3)] {
        let rr = R::new(r.u0, r.u1, r.v0 + s, r.v1 - s);
        if rr.d() > 0.5 {
            block(g, c, Metal, &rr, h + k * 0.9, h + (k + 0.35) * 0.9 + 0.1, mul(CHROME, 0.92));
        }
    }
    for face in r.faces() {
        if face.len < 3.0 {
            continue;
        }
        face.decal(g, f, crate::surface::Surface::Matte, 0.0, 1.05, FRAME * 0.5, face.len, 0.22, stripe);
        face.glaze(g, c, 0.0, 2.1, PANE, face.len - 1.0, 1.25, Pane::Lit(mul([1.4, 1.05, 0.6], rng.random_range(0.75..1.0))));
        face.decal(g, f, crate::surface::Surface::Matte, 0.0, 3.05, FRAME * 0.5, face.len, 0.14, stripe);
    }
    let front = r.front();
    front.decal(g, f, Matte, front.len * 0.3, 1.2, FRAME, 1.1, 2.3, [0.15, 0.15, 0.16]);
    chrome_dress(g, c, &r, h, stripe);
    // The roof sign.
    let from = g.get(Glow).colors.len();
    let neon = pick(rng, &[[2.8, 0.35, 0.3], [0.4, 2.4, 2.6], [2.8, 1.6, 0.3]]);
    front.bx(g, f, Matte, 0.0, h + 1.5, -d * 0.4, Vec3::new((len * 0.4).min(6.0), 1.1, 0.2), [0.08, 0.08, 0.09]);
    super::eatout::face_words(g, c, &front, 0.0, h + 1.5, -d * 0.4 + 0.12, (len * 0.36).min(5.4), 0.8, "DINER", Glow, neon, 0.2, 0.0);
    mark_glow(g, from, super::NEON_MARK);
    // The car park beside it, and a pole sign at the kerb.
    let lot_r = R::new(area.u0 + 0.4, area.u1 - 0.4, r.v1 + 0.6, area.v1 - 0.4);
    if lot_r.d() > 4.0 {
        ground(g, f, Asphalt, &clip_box(&c.poly, lot_r.u0, lot_r.u1, lot_r.v0, lot_r.v1), 0.03, mul(c.palette.asphalt, 0.9));
    }
    let pole = Vec2::new(area.u1 - 1.0, area.v0 + 0.8);
    if c.inside_local(pole) {
        let w = f.to_world(pole.x, pole.y);
        g.part(Metal).cylinder(w, 0.12, 0.12, 0.0, 6.5, 6, rgba(CHROME));
        let from = g.get(Glow).colors.len();
        f.bx(g, Glow, pole.x, 6.8, pole.y, Vec3::new(2.6, 1.0, 0.25), neon);
        mark_glow(g, from, super::NEON_MARK);
    }
}

/// [r41-shops] The chrome diner as the Worcester and O'Mahony cars were
/// built: fluted stainless on the skirt under the stripe, the windows'
/// band of chrome mullions with a sill and head rail, rounded end caps at
/// the corners, a glass vestibule at the door, the kitchen's hood and a
/// rooftop unit on the barrel roof.
fn chrome_dress(g: &mut Geometry, c: &Ctx, r: &R, h: f32, stripe: [f32; 3]) {
    let f = &c.frame;
    for face in r.faces() {
        if face.len < 3.0 {
            continue;
        }
        g.lod(Lod::Mid, |g| {
            let n = ((face.len - 0.6) / 0.25).floor() as i32;
            for k in 0..=n.min(80) {
                face.bx(g, f, Metal, -face.len * 0.5 + 0.3 + k as f32 * (face.len - 0.6) / n.max(1) as f32, 0.45, 0.02, Vec3::new(0.06, 0.78, 0.05), mul(CHROME, 1.08));
            }
            let w = face.len - 1.0;
            let m = (w / 0.95).round().max(2.0) as i32;
            for k in 0..=m {
                face.bx(g, f, Metal, -w * 0.5 + k as f32 * w / m as f32, 2.1, 0.04, Vec3::new(0.07, 1.3, 0.07), mul(CHROME, 1.1));
            }
            face.bx(g, f, Metal, 0.0, 1.43, 0.06, Vec3::new(w + 0.1, 0.07, 0.14), mul(CHROME, 1.12));
            face.bx(g, f, Metal, 0.0, 2.78, 0.047, Vec3::new(w + 0.1, 0.06, 0.08), mul(CHROME, 1.12));
        });
    }
    g.lod(Lod::Mid, |g| {
        for p in r.poly() {
            g.part(Metal).cylinder(f.to_world(p.x, p.y), 0.18, 0.18, 0.0, h, 10, rgba(mul(CHROME, 0.95)));
        }
        // Clear of the barrel roof's steps' faces (1.0 in from the back put its
        // face in the plane of the top step's).
        let hood = Vec2::new(r.u1 - 1.4, r.v1 - 1.05);
        f.bx(g, Metal, hood.x, h + 0.9, hood.y, Vec3::new(1.0, 0.7, 0.8), mul(CHROME, 0.7));
        let unit = Vec2::new(r.u0 + 1.6, r.c().y);
        f.bx(g, Metal, unit.x, h + 1.0, unit.y, Vec3::new(1.4, 0.8, 1.0), [0.55, 0.56, 0.55]);
    });
    let front = r.front();
    super::eatout::vestibule(g, c, &front, front.len * 0.3, 2.0, 1.6, 2.7, mix(CHROME, stripe, 0.15));
}

// ── light industry ───────────────────────────────────────────────────────────
// [r25-empireind] The Empire District's works (Harvey 2026-12-02, "Ya let's
// do that": New York's industrial areas as they are today): the brick
// warehouse with its loading dock (Red Hook, Sunset Park), the food market
// hall (Hunts Point, Essex Street), and the studio block (Silvercup,
// Steiner). Its makers work in the cast-iron lofts and Brick & Steel's
// workshops and warehouse lofts (`choose::empire_works`).

/// Concrete of a loading dock and a stage wall.
const DOCK_CONCRETE: [f32; 3] = [0.46, 0.45, 0.43];
/// Roll-up door paint: grey, faded green, oxide red, dark blue.
const SHUTTERS: [[f32; 3]; 4] = [[0.42, 0.43, 0.44], [0.20, 0.32, 0.24], [0.42, 0.16, 0.11], [0.12, 0.18, 0.30]];
/// A stage block's painted walls: pale grey, cream, putty, slate.
const STAGE_PAINT: [[f32; 3]; 4] = [[0.62, 0.62, 0.60], [0.72, 0.68, 0.58], [0.55, 0.52, 0.46], [0.36, 0.38, 0.40]];

/// A steel canopy `out` deep over a face at `y`, on hangers (detail).
fn dock_canopy(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, out: f32, col: [f32; 3]) {
    let f = &c.frame;
    let out = room_out(c, face, t, w, out);
    if out < 0.6 || w < 1.0 {
        return;
    }
    face.bx(g, f, Metal, t, y, out * 0.5, Vec3::new(w, 0.16, out), col);
    face.bx(g, f, Metal, t, y - 0.24, out - 0.07, Vec3::new(w - 0.06, 0.34, 0.08), mul(col, 0.8));
    g.lod(Lod::Mid, |g| {
        let n = (w / 3.0).floor().max(1.0) as i32;
        for k in 0..=n {
            let tk = t - w * 0.5 + 0.1 + (w - 0.2) * k as f32 / n as f32;
            let a = f.at2(face.at(tk, out - 0.1), y + 0.05);
            let b = f.at2(face.at(tk, 0.05), y + 1.4);
            g.part(Matte).beam(a, b, 0.03, rgba(IRON));
        }
    });
}

/// Pallets and crates stacked under a canopy (detail).
fn crates(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t0: f32, t1: f32, d: f32, y: f32) {
    let f = &c.frame;
    let out = room_out(c, face, (t0 + t1) * 0.5, (t1 - t0).abs(), d + 0.7);
    if out < d + 0.5 {
        return;
    }
    g.lod(Lod::Mid, |g| {
        let n = (((t1 - t0).abs()) / 1.5).floor().clamp(0.0, 6.0) as i32;
        for k in 0..n {
            if !coin(rng, 0.6) {
                continue;
            }
            let t = t0 + 0.75 + k as f32 * 1.5;
            let stack = rng.random_range(1..4) as f32;
            face.bx(g, f, Wood, t, y + 0.07, d, Vec3::new(1.1, 0.14, 1.0), [0.42, 0.32, 0.2]);
            let col = pick(rng, &[[0.36, 0.26, 0.16], [0.7, 0.62, 0.45], [0.12, 0.3, 0.55], [0.55, 0.12, 0.08]]);
            face.bx(g, f, Wood, t, y + 0.14 + stack * 0.22, d, Vec3::new(1.0, stack * 0.44, 0.9), col);
        }
    });
}

/// A brick warehouse with its loading dock: three to six storeys of brick
/// on a concrete base, a raised dock along the street front with roll-up
/// doors under a steel canopy, rows of steel windows above, a painted name
/// band at the top, a ghost sign on a blank side, sodium lamps over the
/// doors and the water tower on the roof.
pub fn ny_warehouse(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let wall = pick(rng, &NY_BRICK);
    let pt = paint(c, rng, wall);
    let fh = c.fh().clamp(3.6, 4.2);
    let floors = (c.floors as i32).clamp(2, 6).max(3);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    // The dock apron in front: the building stands back from the street.
    let apron = (area.d() * 0.18).clamp(2.0, 6.0);
    let Some(r) = fit(c, R::new(area.u0 + 0.3, area.u1 - 0.3, area.v0 + apron, area.v1 - 0.3), 7.0) else {
        small(g, c, rng);
        return;
    };
    let poly = r.poly();
    block(g, c, Concrete, &r, 0.0, 1.2, DOCK_CONCRETE);
    block(g, c, Brick, &r, 1.2, h, pt.brick);
    let front = r.front();
    // The loading dock: a concrete platform, roll-up doors, a canopy.
    let doors = ((front.len - 3.0) / 4.2).floor().clamp(1.0, 6.0) as i32;
    let span = front.len - 3.0;
    let shutter = pick(rng, &SHUTTERS);
    for k in 0..doors {
        let t = -front.len * 0.5 + 1.0 + (k as f32 + 0.5) * span / doors as f32;
        roller_door(g, c, &front, t, (span / doors as f32 - 1.0).clamp(2.4, 3.6), 1.2 + (fh * 0.85).min(3.4), mul(shutter, 1.0 - 0.3 * c.wear));
    }
    let dock = room_out(c, &front, 0.0, span, 1.6);
    if dock > 0.8 {
        front.bx(g, f, Concrete, -0.75, 0.6, dock * 0.5, Vec3::new(span, 1.2, dock), mul(DOCK_CONCRETE, 0.95));
    }
    dock_canopy(g, c, &front, -0.75, 1.2 + (fh * 0.85).min(3.4) + 0.9, span + 0.4, 2.6, mul(pick(rng, &IRON_PAINT), 0.7));
    crates(g, c, rng, &front, -front.len * 0.5 + 0.6, front.len * 0.5 - 2.0, 0.8, if dock > 0.8 { 1.2 } else { 0.0 });
    // The office door at the end, up steps.
    front.decal(g, f, Wood, front.len * 0.5 - 1.1, 1.2 + 1.1, FRAME, 1.0, 2.2, pt.door);
    wall_lamp(g, c, &front, front.len * 0.5 - 1.1, 3.9);
    // Steel windows on the floors above the doors, in bays.
    let door_top = 1.2 + (fh * 0.85).min(3.4) + 1.3;
    let ts = bays(front.len, 3.2, 0.8);
    for k in 1..floors {
        let y = 1.2 + k as f32 * fh + fh * 0.5;
        if y - fh * 0.3 < door_top {
            continue;
        }
        if y + fh * 0.3 > h - 1.6 {
            break;
        }
        for &t in &ts {
            steel_window(g, c, &front, t, y, 2.0, fh * 0.55, 3, 3, light(c, rng), &pt);
        }
    }
    // The painted name band (the building's sign plan: its firm's name).
    let bw = (front.len * 0.7).min(16.0);
    front.decal(g, f, Matte, 0.0, h - 0.9, FRAME * 0.6, bw + 0.8, 1.2, mul(pt.brick, 0.55));
    sign_board(g, c, rng, &front, 0.0, h - 0.9, bw, 0.8);
    for face in [r.right(), r.left(), r.back()] {
        if face.len > 3.0 && face_is_outer(&face, &c.lot_poly) {
            if face.len > 8.0 && coin(rng, 0.5) {
                ghost_sign(g, c, rng, &face, 0.0, h - fh * 2.2, h - 0.8, (face.len * 0.7).min(16.0), &pt);
            } else {
                sash_rows(g, c, rng, &face, 1.2, floors - 1, fh, &bays(face.len, 3.6, 1.0), 1.6, 0.5, &pt);
            }
        }
    }
    flat_top(g, c, &poly, h, pt.brick);
    roof_tank(g, c, rng, &r, h);
    if r.w() > 14.0 && coin(rng, 0.4) {
        chimney_stack(g, c, Vec2::new(r.u1 - 1.6, r.v1 - 1.6), h, h + 4.0, h, 1.1, &pt);
    }
    grime(g, c, rng, &front, 1.2, h, 0.8 + 1.6 * c.wear);
}

/// A food market hall: a long low hall of brick under a raised clerestory,
/// a deep steel canopy the length of its front over the loading bays where
/// the trucks back in at night, crates and pallets under it, a lit MARKET
/// sign, and the bays glowing while the market works (it trades through
/// the night, as Hunts Point does).
pub fn food_market(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let wall = pick(rng, &NY_BRICK);
    let pt = paint(c, rng, wall);
    let h = (c.fh().clamp(4.0, 4.6) * 1.6).max(6.5);
    let area = R::of(&c.poly);
    let apron = (area.d() * 0.16).clamp(2.5, 7.0);
    let Some(r) = fit(c, R::new(area.u0 + 0.3, area.u1 - 0.3, area.v0 + apron, area.v1 - 0.4), 8.0) else {
        small(g, c, rng);
        return;
    };
    let poly = r.poly();
    block(g, c, Brick, &r, 0.0, h, pt.brick);
    let front = r.front();
    // Bays: lit openings where the stalls load, alternating with brick piers.
    let ts = bays(front.len, 4.2, 1.0);
    let step = if ts.len() > 1 { ts[1] - ts[0] } else { front.len - 2.0 };
    for &t in &ts {
        let w = (step * 0.72).min(3.4);
        let open = coin(rng, 0.45 + 0.5 * c.lit_chance());
        if open {
            front.glaze(g, c, t, 1.7, PANE, w, 3.2, Pane::Lit(mul([1.3, 1.2, 0.95], rng.random_range(0.55..0.9))));
        } else {
            roller_door(g, c, &front, t, w, 3.4, mul(pick(rng, &SHUTTERS), 1.0 - 0.3 * c.wear));
        }
    }
    // The canopy, the whole length of the front, and the produce under it.
    dock_canopy(g, c, &front, 0.0, 4.4, front.len - 0.4, 4.0, mul(pick(rng, &AWNINGS), 0.75));
    crates(g, c, rng, &front, -front.len * 0.5 + 0.5, front.len * 0.5 - 0.5, 1.2, 0.0);
    // The market's name, in lit letters over the canopy.
    let names = ["MARKET", "FOOD MARKET", "PRODUCE MARKET", "MEAT MARKET", "FISH MARKET", "TERMINAL MARKET"];
    let name = names[(c.seed % names.len() as u64) as usize];
    neon_words(g, c, &front, 0.0, h - 0.95, (front.len * 0.6).min(14.0), 0.9, name, pick(rng, &BODEGA_NEON));
    for face in [r.right(), r.left()] {
        if face.len > 4.0 {
            let w = (face.len * 0.35).min(4.0);
            roller_door(g, c, &face, face.len * 0.2, w, 3.4, mul(pick(rng, &SHUTTERS), 0.9));
            wall_lamp(g, c, &face, -face.len * 0.2, 4.2);
        }
    }
    // The clerestory: a raised strip of glass down the middle of the roof.
    let cw = (r.w() * 0.3).clamp(2.0, 8.0);
    let mid = (r.u0 + r.u1) * 0.5;
    let clere = R::new(mid - cw * 0.5, mid + cw * 0.5, r.v0 + 1.5, r.v1 - 1.5);
    if clere.d() > 3.0 {
        flat_top(g, c, &poly, h, pt.brick);
        block(g, c, Glass, &clere, h + 0.05, h + 1.8, [0.16, 0.20, 0.22]);
        ground(g, f, Metal, &clere.poly(), h + 1.82, [0.22, 0.22, 0.22]);
        if coin(rng, 0.6 + 0.4 * c.lit_chance()) {
            let from = g.get(Glow).colors.len();
            for face in [clere.left(), clere.right()] {
                face.decal(g, f, Glow, 0.0, h + 0.95, FRAME, face.len - 0.6, 1.2, mul([1.3, 1.15, 0.85], 0.45));
            }
            mark_glow(g, from, NIGHT_MARK);
        }
    } else {
        flat_top(g, c, &poly, h, pt.brick);
    }
    grime(g, c, rng, &front, 0.0, h, 0.6 + 1.2 * c.wear);
    food_market_dress(g, c, &r, &clere, h, &ts, step, pt.brick);
}

/// [r41-shops] (second pass) The food market's brick reads at mid
/// distance: piers between the bays and stone heads over them, a coping on
/// the parapet, brick grain above the canopy and on the sides, glazing bars
/// in the clerestory, downpipes. No rng draws: the market is the same
/// building as before for the same seed.
#[allow(clippy::too_many_arguments)]
fn food_market_dress(g: &mut Geometry, c: &Ctx, r: &R, clere: &R, h: f32, ts: &[f32], step: f32, brick: [f32; 3]) {
    use super::facade_kit as fk;
    let f = &c.frame;
    let front = r.front();
    let stone = [0.62, 0.58, 0.52];
    let w = (step * 0.72).min(3.4);
    g.lod(Lod::Mid, |g| {
        // Piers at the ends and halfway between the bays, up to the canopy
        // (above it the name runs along the brick).
        let mut piers: Vec<f32> = ts.windows(2).map(|p| (p[0] + p[1]) * 0.5).collect();
        piers.push(-front.len * 0.5 + 0.35);
        piers.push(front.len * 0.5 - 0.35);
        for t in piers {
            front.bx(g, f, Brick, t, 2.2, 0.09, Vec3::new(0.6, 4.4, 0.18), mul(brick, 0.92));
        }
        // A stone head over each bay.
        for &t in ts {
            front.bx(g, f, Concrete, t, 3.45, 0.07, Vec3::new(w + 0.4, 0.3, 0.14), stone);
        }
        // The clerestory's glazing bars.
        if clere.d() > 3.0 {
            for face in [clere.left(), clere.right()] {
                let n = (face.len / 1.5).floor() as i32;
                for i in 1..n {
                    let t = -face.len * 0.5 + i as f32 * face.len / n as f32;
                    face.decal(g, f, Metal, t, h + 0.92, FRAME + 0.01, 0.07, 1.72, [0.2, 0.2, 0.2]);
                }
            }
        }
    });
    // A stone coping on the parapet.
    cornice(g, c, &r.poly(), h - 0.05, 0.3, 0.12, Concrete, stone);
    fk::wall_grain(g, c, &front, 4.5, h - 1.5, brick, fk::Grain::Brick);
    for face in [r.right(), r.left()] {
        if face.len > 3.0 {
            fk::wall_grain(g, c, &face, 3.8, h, brick, fk::Grain::Brick);
        }
    }
    fk::roof_drains(g, c, &r.poly(), h, mul(IRON, 2.0));
}

/// A studio block: a tall windowless sound stage painted pale, its stage
/// number big on the wall, an elephant door, roof plant, a brick office
/// wing on the street with lit windows and a lit STUDIOS sign on the roof.
pub fn studio_block(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let wall = pick(rng, &NY_BRICK);
    let pt = paint(c, rng, wall);
    let area = R::of(&c.poly);
    let Some(r) = fit(c, R::new(area.u0 + 0.3, area.u1 - 0.3, area.v0 + 0.4, area.v1 - 0.4), 10.0) else {
        ny_warehouse(g, c, rng);
        return;
    };
    // The office wing: a strip of brick on the street, two or three storeys.
    let fh = c.fh().clamp(3.4, 3.8);
    let of = (c.floors as i32).clamp(2, 3);
    let oh = of as f32 * fh;
    let wing_d = (r.d() * 0.25).clamp(4.0, 9.0);
    let wing = R::new(r.u0, r.u1, r.v0, r.v0 + wing_d);
    let stage = R::new(r.u0 + 0.6, r.u1 - 0.6, r.v0 + wing_d + 0.2, r.v1);
    block(g, c, Brick, &wing, 0.0, oh, pt.brick);
    let front = wing.front();
    sash_rows(g, c, rng, &front, 0.0, of, fh, &bays(front.len, 2.8, 0.8), 1.5, 0.55, &pt);
    front.decal(g, f, Wood, 0.0, 1.2, FRAME * 1.4, 2.2, 2.4, pt.door);
    canopy(g, c, &front, 0.0, 2.8, 3.6, 1.8, mul(IRON, 2.0));
    flat_top(g, c, &wing.poly(), oh, pt.brick);
    if stage.d() < 6.0 || stage.w() < 8.0 {
        roof_tank(g, c, rng, &wing, oh);
        studio_dress(g, c, &wing, oh, None, pt.brick);
        return;
    }
    // The stage: tall, blank, painted; the number big on its street side.
    let sh = (oh + 6.0).max(13.0).min(18.0);
    let col = mul(pick(rng, &STAGE_PAINT), 1.0 - 0.2 * c.wear);
    block(g, c, Panel, &stage, 0.0, sh, col);
    parapet(g, c, &stage.poly(), sh, 0.6, 0.25, Panel, mul(col, 0.85));
    ground(g, f, Concrete, &offset_poly(&stage.poly(), 0.3), sh + 0.03, [0.2, 0.2, 0.21]);
    let n = 1 + (c.seed % 9) as u32;
    let up = stage.front();
    super::eatout::face_words(g, c, &up, 0.0, (oh + sh) * 0.5 + 0.5, FRAME + 0.01, (up.len * 0.4).min(9.0), ((sh - oh) * 0.45).clamp(1.2, 3.2), &format!("STAGE {n}"), Matte, [0.92, 0.9, 0.86], 0.2, 0.0);
    // The elephant door on a side, and a lamp over it.
    for face in [stage.right(), stage.left()] {
        if face.len > 8.0 && face_is_outer(&face, &c.lot_poly) {
            let w = (face.len * 0.3).clamp(4.0, 7.0);
            face.decal(g, f, Metal, 0.0, sh * 0.35, 0.05, w, sh * 0.7, mul(col, 0.7));
            g.lod(Lod::Mid, |g| face.bx(g, f, Metal, 0.0, sh * 0.72, 0.15, Vec3::new(w + 0.6, 0.2, 0.3), IRON));
            wall_lamp(g, c, &face, w * 0.5 + 0.8, 4.0);
        }
    }
    // Roof plant: air handlers and ducts.
    g.lod(Lod::Mid, |g| {
        for k in 0..3 {
            let u = stage.u0 + 2.0 + k as f32 * (stage.w() - 4.0) / 2.0;
            let v = (stage.v0 + stage.v1) * 0.5;
            if c.inside_local(Vec2::new(u, v)) {
                f.bx(g, Metal, u, sh + 0.8, v, Vec3::new(2.2, 1.6, 1.6), [0.5, 0.5, 0.5]);
            }
        }
    });
    // The lit STUDIOS sign on the stage roof, facing the street.
    let names = ["STUDIOS", "SOUNDSTAGES", "FILM STUDIOS", "STAGES"];
    let name = names[(c.seed as usize / 7) % names.len()];
    let from = g.get(Glow).colors.len();
    super::eatout::face_words(g, c, &up, 0.0, sh + 1.3, FRAME + 0.02, (up.len * 0.6).min(14.0), 1.3, name, Glow, [2.6, 2.4, 2.0], 0.18, 0.0);
    mark_glow(g, from, super::NEON_MARK);
    grime(g, c, rng, &up, 0.0, sh, 0.4 + 1.2 * c.wear);
    studio_dress(g, c, &wing, oh, Some((&stage, sh, col)), pt.brick);
}

/// [r41-shops] (second pass) The studio block at mid distance: the office
/// wing's brick grain, a stone cornice and downpipes; the stage's tilt-up
/// panels with their joints, steel pilasters down its long sides (clear of
/// the elephant door), a fire stair on the back and downpipes. No rng
/// draws.
fn studio_dress(g: &mut Geometry, c: &Ctx, wing: &R, oh: f32, stage: Option<(&R, f32, [f32; 3])>, brick: [f32; 3]) {
    use super::facade_kit as fk;
    let f = &c.frame;
    for face in wing.faces() {
        if face.len > 2.0 {
            fk::wall_grain(g, c, &face, 0.0, oh, brick, fk::Grain::Brick);
        }
    }
    cornice(g, c, &wing.poly(), oh - 0.25, 0.3, 0.14, Concrete, [0.62, 0.58, 0.52]);
    fk::roof_drains(g, c, &wing.poly(), oh, mul(IRON, 2.0));
    let Some((st, sh, col)) = stage else { return };
    let door_w = |len: f32| (len * 0.3).clamp(4.0, 7.0);
    for face in st.faces() {
        if face.len < 4.0 {
            continue;
        }
        fk::wall_grain(g, c, &face, 0.0, sh, col, fk::Grain::Panels(3.0, sh));
        if face.is_front {
            continue;
        }
        let clear = if face.len > 8.0 { door_w(face.len) * 0.5 + 0.6 } else { 0.0 };
        g.lod(Lod::Mid, |g| {
            let n = (face.len / 6.0).floor() as i32;
            for i in 1..n {
                let t = -face.len * 0.5 + i as f32 * face.len / n as f32;
                if t.abs() < clear {
                    continue;
                }
                face.bx(g, f, Metal, t, (sh - 0.6) * 0.5, 0.1, Vec3::new(0.3, sh - 0.6, 0.2), mul(col, 0.8));
            }
        });
    }
    let back = st.back();
    if back.len > 6.0 {
        fk::fire_exit(g, c, &back, back.len * 0.3, mul(IRON, 1.6));
    }
    fk::roof_drains(g, c, &st.poly(), sh, mul(col, 0.6));
}
