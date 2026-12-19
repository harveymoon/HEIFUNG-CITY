//! Commerce: shophouse rows and market halls at the bottom, retail blocks and
//! podium offices in the middle, corporate slabs, twisting towers and
//! cantilevered malls at the top.

use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

// ── shophouses ───────────────────────────────────────────────────────────────

pub fn shophouse(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let poly = &c.poly;
    let front = c.front_face(poly);
    let depth = inradius(poly).max(3.0) * 1.3;
    let base_floors = 1;
    extrude(g, f, Brick, poly, 0.0, base_floors as f32 * fh, mul(pick(rng, &pal.brick), 0.9));
    let units = ((front.len / 6.0).floor() as i32).clamp(1, 6);
    let uw = front.len / units as f32;
    let mut prev_h = 0.0;
    for i in 0..units {
        let t = -front.len * 0.5 + (i as f32 + 0.5) * uw;
        let floors = (c.floors as i32 + rng.random_range(-1..=1)).clamp(2, 4);
        let h = floors as f32 * fh;
        let (s, col) = match rng.random_range(0..3) {
            0 => (Brick, pick(rng, &pal.brick)),
            1 => (Plaster, pick(rng, &pal.plaster)),
            _ => (Panel, pick(rng, &pal.panel)),
        };
        let col = mul(col, 1.0 - 0.3 * c.wear);
        // Upper floors of this unit, kept inside the footprint: on a wedge
        // or a notched lot the back corners are pulled in until they fit.
        let mut d = depth.min(c.fd * 0.9);
        while d > 3.0 && !(c.inside_local(front.at(t - uw * 0.5, -d)) && c.inside_local(front.at(t + uw * 0.5, -d))) {
            d *= 0.85;
        }
        front.bx(g, f, s, t, (fh + h) * 0.5, -d * 0.5, Vec3::new(uw - 0.1, h - fh, d), col);
        let sub = Face::from_edge(front.at(t - uw * 0.5, 0.0), front.at(t + uw * 0.5, 0.0));
        super::shopfronts::shop_row(g, c, rng, &sub, 0.0, fh);
        let mut spec = WindowSpec::from_ctx(c);
        spec.w = 1.2;
        spec.h = 1.6;
        spec.spacing = 2.0;
        spec.ac = 0.5;
        spec.boarded = 0.1 + 0.5 * c.wear;
        windows(g, c, rng, &sub, fh, floors - 1, fh, &spec);
        // Parapet detail varies per unit.
        let top_kind = rng.random_range(0..3);
        match top_kind {
            0 => sub.bx(g, f, Concrete, 0.0, h + 0.3, -0.2, Vec3::new(uw - 0.1, 0.6, 0.5), mul(col, 1.15)),
            1 => sub.bx(g, f, s, 0.0, h + 0.5, -0.3, Vec3::new(uw * 0.5, 1.0, 0.6), col),
            _ => cornice_face(g, c, &sub, h - 0.2, 0.4, 0.3, mul(col, 1.2)),
        }
        shophouse_front(g, c, &sub, fh, h, floors, s, col, top_kind, &spec);
        if coin(rng, c.rules.vertical_sign_chance + 0.25) {
            vertical_sign(g, c, rng, &sub, uw * 0.4, fh + 0.5, (h - fh - 1.0).max(2.0));
        }
        grime(g, c, rng, &sub, fh, h, 2.0);
        // Roof tanks and dishes, a billboard on one unit.
        let roof_p = front.at(t, -d * 0.5);
        if rng.random_bool(0.5) {
            let (s, col) = if rng.random_bool(0.5) { (Rust, pal.rust) } else { (Metal, mul(pal.steel, 0.8)) };
            water_tank(g, f, roof_p + Vec2::new(0.0, 1.0), h, 0.9, 1.6, s, col);
        }
        if rng.random_bool(0.4) {
            dish(g, f, roof_p + Vec2::new(uw * 0.3, 0.0), h, 0.7, pal.steel);
        }
        if i == units / 2 && rng.random_bool(0.6) && c.inside_local(roof_p + Vec2::new(-uw * 0.45, -0.5)) && c.inside_local(roof_p + Vec2::new(uw * 0.45, -0.5)) {
            billboard(g, c, rng, roof_p + Vec2::new(0.0, -0.5), 0.0, h, (uw * 0.9).min(8.0), 2.8);
        }
        // Wires between neighbouring roofs.
        if i > 0 {
            let a = f.at(front.at(t - uw, 0.3).x, prev_h + 0.3, front.at(t - uw, 0.3).y);
            let b = f.at(front.at(t, 0.3).x, h + 0.3, front.at(t, 0.3).y);
            g.part(Matte).wire(a, b, 0.5, 0.03, rgba(DARK));
        }
        prev_h = h;
    }
    // Side and back faces: plain brick with a few windows.
    for face in c.faces(poly) {
        if face.is_front || face.len < 4.0 {
            continue;
        }
        let mut spec = WindowSpec::from_ctx(c);
        spec.boarded = 0.3 + 0.4 * c.wear;
        windows(g, c, rng, &face, 0.0, 1, fh, &spec);
        super::facade_kit::windows_depth(g, c, &face, 0.0, 1, fh, &spec, Some((Concrete, SILL_STONE)));
        grime(g, c, rng, &face, 0.0, fh, 2.0);
        downpipes(g, c, rng, &face, fh);
    }
    // Pavement life: stalls and a parked van.
    if rng.random_bool(0.5) {
        stall(g, c, rng, &front, -front.len * 0.3, -2.5);
    }
}

/// [r41-shops] A shophouse unit's front over its shop, second pass: the
/// openings set in (lintels on brick and render, the shadow in each), a
/// string course over the shop, a sill course under the second floor's
/// windows, the wall's grain and streaks, and brackets under the cornice
/// where the top is a cornice (or a coping with a drip on a plain
/// parapet). Hash picks only.
#[allow(clippy::too_many_arguments)]
fn shophouse_front(g: &mut Geometry, c: &Ctx, sub: &Face, fh: f32, h: f32, floors: i32, s: Surface, col: [f32; 3], top_kind: u32, spec: &WindowSpec) {
    use super::facade_kit as fk;
    let f = &c.frame;
    let trim = mix(col, SILL_STONE, 0.6);
    let lintel = match s {
        Brick => Some((Stone, mix(col, SILL_STONE, 0.75))),
        Plaster => Some((Plaster, mul(col, 1.1))),
        _ => None,
    };
    fk::windows_depth(g, c, sub, fh, floors - 1, fh, spec, lintel);
    let grain = match s {
        Brick => fk::Grain::Brick,
        Panel => fk::Grain::Panels(1.2, 0.9),
        _ => fk::Grain::Render,
    };
    fk::wall_grain(g, c, sub, fh, h, col, grain);
    g.lod(Lod::Mid, |g| {
        sub.bx(g, f, Concrete, 0.0, fh + 0.12, 0.09, Vec3::new(sub.len - 0.12, 0.24, 0.2), trim);
        if floors > 2 {
            sub.bx(g, f, Concrete, 0.0, fh * 2.0 + 0.1, 0.05, Vec3::new(sub.len - 0.12, 0.14, 0.12), mul(trim, 0.95));
        }
        if top_kind == 2 && c.reach_out(sub) > 0.4 {
            let n = ((sub.len - 0.6) / 0.8).floor().max(2.0) as i32;
            for i in 0..=n {
                let t = -sub.len * 0.5 + 0.3 + i as f32 * (sub.len - 0.6) / n as f32;
                sub.bx(g, f, Concrete, t, h - 0.62, 0.13, Vec3::new(0.16, 0.44, 0.26), mul(col, 1.1));
            }
        } else if top_kind == 0 {
            sub.bx(g, f, Concrete, 0.0, h + 0.64, -0.2, Vec3::new(sub.len - 0.02, 0.08, 0.62), mul(trim, 1.05));
        }
    });
}

fn cornice_face(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, h: f32, proud: f32, color: [f32; 3]) {
    face.bx(g, &c.frame, Concrete, 0.0, y, proud * 0.5, Vec3::new(face.len, h, proud + 0.02), color);
}

// ── market hall ──────────────────────────────────────────────────────────────

pub fn market_hall(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let poly = &c.poly;
    let h = 6.0;
    let steel = mul(pick(rng, &pal.metal_paint), 1.0 - 0.3 * c.wear);
    ground(g, f, Concrete, poly, 0.05, mul(pick(rng, &pal.concrete), 0.85));
    pilotis(g, c, &offset_poly(poly, 0.5), 0.0, h, 5.0, 0.4, Matte, steel);
    // Roof: metal deck with a raised clerestory ridge.
    extrude(g, f, Metal, &offset_poly(poly, -0.4), h, h + 0.35, steel);
    let ridge = offset_poly(poly, inradius(poly) * 0.45);
    if ridge.len() >= 3 {
        extrude(g, f, Metal, &ridge, h + 0.35, h + 2.0, mul(steel, 0.9));
        extrude(g, f, Glow, &offset_poly(&ridge, -0.05), h + 0.8, h + 1.5, mul(pal.window_warm, 0.5));
        // [r41-shops] (second pass) The clerestory's glazing bars and a
        // sill and head rail (mid): a lantern of windows, not a lit strip;
        // a fascia board round the deck's edge.
        g.lod(Lod::Mid, |g| {
            for face in c.faces(&ridge) {
                let n = (face.len / 1.2).floor().max(1.0) as i32;
                for i in 0..=n {
                    face.bx(g, f, Metal, -face.len * 0.5 + i as f32 * face.len / n as f32, h + 1.15, 0.09, Vec3::new(0.08, 0.72, 0.1), mul(steel, 0.75));
                }
                for y in [h + 0.78, h + 1.52] {
                    face.bx(g, f, Metal, 0.0, y, 0.1, Vec3::new(face.len, 0.08, 0.14), mul(steel, 0.75));
                }
            }
            for face in c.faces(&offset_poly(poly, -0.4)) {
                face.bx(g, f, Metal, 0.0, h + 0.2, 0.04, Vec3::new(face.len + 0.1, 0.42, 0.08), mul(steel, 0.85));
            }
        });
    }
    // [r41-shops] What a real market shed has over its stalls: standing
    // seams down the roof deck and two roof-light strips (the seams mid,
    // the glass base), lattice trusses under the deck seen through the open
    // front, a gutter along each eave with a downpipe at every other post
    // (mid), and the pigeon spikes and the stains under the gutters (near).
    let deck = offset_poly(poly, -0.4);
    let (dlo, dhi) = bounds(&deck);
    let roof_top = h + 0.35;
    let inside_deck = |p: Vec2| nd_sim::zoning::point_in_polygon(p, &deck) && distance_to_boundary(p, &deck) > 0.3;
    for k in [0.3f32, 0.7] {
        let u = dlo.x + (dhi.x - dlo.x) * k;
        let (a, b) = (Vec2::new(u, dlo.y + 1.5), Vec2::new(u, dhi.y - 1.5));
        if inside_deck(a) && inside_deck(b) && (ridge.len() < 3 || !(nd_sim::zoning::point_in_polygon(a, &ridge) || nd_sim::zoning::point_in_polygon(b, &ridge))) {
            f.bx(g, Glass, u, roof_top + 0.06, (a.y + b.y) * 0.5, Vec3::new(1.4, 0.12, b.y - a.y), mul(pal.glass_dark, 1.3));
        }
    }
    g.lod(Lod::Mid, |g| {
        let n = ((dhi.x - dlo.x) / 0.9).floor() as i32;
        for i in 1..n {
            let u = dlo.x + i as f32 * (dhi.x - dlo.x) / n as f32;
            let (a, b) = (Vec2::new(u, dlo.y + 0.2), Vec2::new(u, dhi.y - 0.2));
            if inside_deck(Vec2::new(u, (a.y + b.y) * 0.5)) && c.inside_local(a) && c.inside_local(b) {
                f.bx(g, Metal, u, roof_top + 0.02, (a.y + b.y) * 0.5, Vec3::new(0.05, 0.05, b.y - a.y), mul(steel, 0.8));
            }
        }
        // Trusses front to back every five metres under the deck.
        let cols = ((dhi.x - dlo.x) / 5.0).floor() as i32;
        for i in 1..cols {
            let u = dlo.x + i as f32 * (dhi.x - dlo.x) / cols as f32;
            let (v0, v1) = (dlo.y + 0.6, dhi.y - 0.6);
            if !(inside_deck(Vec2::new(u, v0)) && inside_deck(Vec2::new(u, v1))) {
                continue;
            }
            let (y0, y1) = (h - 1.1, h - 0.1);
            g.part(Metal).beam(f.at(u, y0, v0), f.at(u, y0, v1), 0.12, rgba(steel));
            let bays = ((v1 - v0) / 2.5).floor().max(1.0) as i32;
            for b in 0..bays {
                let (va, vb) = (v0 + b as f32 * (v1 - v0) / bays as f32, v0 + (b + 1) as f32 * (v1 - v0) / bays as f32);
                let (ya, yb) = if b % 2 == 0 { (y0, y1) } else { (y1, y0) };
                g.part(Metal).beam(f.at(u, ya, va), f.at(u, yb, vb), 0.07, rgba(steel));
            }
        }
        // Gutters on the eaves and downpipes down the posts.
        for face in c.faces(&deck) {
            if face.len < 3.0 || c.reach_out(&face) < 0.3 {
                continue;
            }
            face.bx(g, f, Metal, 0.0, h + 0.15, 0.1, Vec3::new(face.len, 0.16, 0.2), mul(steel, 0.7));
            // A downpipe at each end, by the corner post, off the gutter
            // by a swan neck.
            for s in [-1.0f32, 1.0] {
                let t = s * (face.len * 0.5 - 1.25);
                face.bx(g, f, Metal, t, (h - 0.4) * 0.5, -0.6, Vec3::new(0.1, h - 0.4, 0.1), mul(steel, 0.7));
                g.part(Metal).beam(f.at2(face.at(t, 0.1), h + 0.1), f.at2(face.at(t, -0.6), h - 0.45), 0.1, rgba(mul(steel, 0.7)));
            }
        }
    });
    // Low wall around three sides, open front.
    for face in c.faces(poly) {
        if face.is_front {
            continue;
        }
        face.bx(g, f, Brick, 0.0, 0.6, -0.3, Vec3::new(face.len, 1.2, 0.3), pick(rng, &pal.brick));
        // corrugated infill above the wall on the back
        face.bx(g, f, Metal, 0.0, 1.2 + (h - 1.2) * 0.5, -0.25, Vec3::new(face.len * 0.98, h - 1.2, 0.1), mul(steel, 0.9));
    }
    // Stalls in rows under the roof, facing the aisles.
    let (lo, hi) = bounds(&offset_poly(poly, 2.5));
    let rows = ((hi.y - lo.y) / 6.0).floor().max(1.0) as i32;
    for r in 0..rows {
        let v = lo.y + (r as f32 + 0.5) * (hi.y - lo.y) / rows as f32;
        let row = Face::from_edge(Vec2::new(lo.x, v + 1.2), Vec2::new(hi.x, v + 1.2));
        let n = ((hi.x - lo.x) / 5.0).floor().max(1.0) as i32;
        for k in 0..n {
            let t = -(hi.x - lo.x) * 0.5 + (k as f32 + 0.5) * (hi.x - lo.x) / n as f32;
            if rng.random_bool(0.2) {
                continue;
            }
            let p = row.at(t, 0.0);
            if c.inside_local(p) {
                stall(g, c, rng, &row, t, 0.0);
            }
        }
        // hanging lamps along the aisle
        for k in 0..n {
            let t = -(hi.x - lo.x) * 0.5 + (k as f32 + 0.5) * (hi.x - lo.x) / n as f32;
            let p = row.at(t, -2.4);
            if c.inside_local(p) {
                f.bx(g, Matte, p.x, h - 0.6, p.y, Vec3::new(0.03, 1.2, 0.03), DARK);
                f.bx(g, Glow, p.x, h - 1.3, p.y, Vec3::new(0.5, 0.2, 0.5), mul(pal.lamp, 0.9));
            }
        }
    }
    let front = c.front_face(poly);
    sign_board(g, c, rng, &front, 0.0, h + 0.9, (front.len * 0.5).min(14.0), 1.2);
    // Strings of bulbs under the roof, in rows back from the open front.
    for k in 0..3 {
        let a = front.at(-front.len * 0.45, -(1.0 + k as f32 * 4.0));
        let b = front.at(front.len * 0.45, -(1.0 + k as f32 * 4.0));
        if c.inside_local(a) && c.inside_local(b) {
            string_lights(g, f, Vec3::new(a.x, h - 0.2, a.y), Vec3::new(b.x, h - 0.2, b.y), 10, mul(pal.window_warm, 1.2));
        }
    }
    // Crates and a delivery van outside.
    let side = front.at(front.len * 0.42, -2.0);
    if c.inside_local(side) {
        for k in 0..3 {
            f.bx(g, Wood, side.x, 0.4 + k as f32 * 0.8, side.y, Vec3::new(1.0, 0.8, 1.0), pal.wood);
        }
    }
}

// ── retail block ─────────────────────────────────────────────────────────────

pub fn retail_block(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    super::residential::brutalist_block(g, c, rng, false, true);
    let fh = c.fh();
    let front = c.front_face(&c.poly);
    super::shopfronts::shop_row(g, c, rng, &front, 0.0, fh);
    for face in c.faces(&c.poly) {
        if !face.is_front && face.len > 10.0 && rng.random_bool(0.5) {
            super::shopfronts::shop_row(g, c, rng, &face, 0.0, fh);
        }
    }
    if rng.random_bool(0.6) {
        vertical_sign(g, c, rng, &front, front.len * 0.42, fh + 1.0, (c.height() * 0.5).clamp(3.0, 12.0));
    }
    retail_dress(g, c, fh);
}

/// [r41-shops] The retail block, second pass: a fascia band with its
/// cornice over the shops on every face, the concrete's panel joints and
/// streaks, and on a four-sided block's top slab a crowning cornice on
/// modillions with the roof drained down the back.
fn retail_dress(g: &mut Geometry, c: &Ctx, fh: f32) {
    use super::facade_kit as fk;
    let f = &c.frame;
    let stone = mul(c.palette.stone, 1.15 - 0.25 * c.wear);
    let concrete = mul(c.palette.concrete.first().copied().unwrap_or(c.palette.stone), 1.0 - 0.3 * c.wear);
    for face in c.faces(&c.poly).into_iter().filter(|x| x.len > 4.0) {
        g.lod(Lod::Mid, |g| {
            face.bx(g, f, Stone, 0.0, fh - 0.05, 0.16, Vec3::new(face.len + 0.2, 0.3, 0.32), stone);
            face.bx(g, f, Stone, 0.0, fh + 0.16, 0.2, Vec3::new(face.len + 0.28, 0.12, 0.4), mul(stone, 0.92));
        });
        fk::wall_grain(g, c, &face, fh, (c.floors as f32 * fh).min(fh * 3.0), concrete, fk::Grain::Panels(3.2, fh));
    }
    // The top slab: its extent under the roof's edge (the fins on the
    // front stand 0.6 m out of it).
    let top = c.floors as f32 * fh;
    if c.poly.len() == 4 && c.floors >= 2 {
        if let Some((lo, hi)) = super::brand::extent(g, c, top - fh * 0.75, top - fh * 0.6) {
            let r = [Vec2::new(lo.x, lo.y + 0.6), Vec2::new(hi.x, lo.y + 0.6), Vec2::new(hi.x, hi.y), Vec2::new(lo.x, hi.y)];
            if c.all_inside(&r) && hi.x - lo.x > 6.0 && hi.y - lo.y > 6.0 {
                fk::crown(g, c, &r, top + 0.5, 0.45, Concrete, mul(concrete, 1.08));
                fk::roof_drains(g, c, &r, top, mul(c.palette.steel, 0.55));
            }
        }
    }
}

// ── podium office ────────────────────────────────────────────────────────────

pub fn podium_office(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let poly = &c.poly;
    let podium_h = fh * 2.0;
    let glass = pick(rng, &pal.glass);
    extrude(g, f, Glass, poly, 0.0, podium_h, glass);
    curtain_lights(g, c, rng, poly, 0.0, 2, fh);
    extrude(g, f, Concrete, &offset_poly(poly, -0.4), podium_h, podium_h + 0.6, mul(pick(rng, &pal.concrete), 1.1));
    // [r41-shops] The podium's curtain wall: one grid of mullions,
    // transoms, blinds and odd panes (it had a second, unaligned set of
    // mullion boxes at 2.5 m under this one).
    for face in c.faces(poly) {
        super::tower_kit::curtain_grid(g, c, &face, 0.0, 2, fh, 1.25, mul(c.style.trim_color, 0.8));
    }
    // Tower set back on the podium.
    let floors = (c.floors as i32 - 2).max(4);
    let tower = fit_inside(c, &shift_poly(&offset_poly(poly, 3.0), Vec2::new(0.0, 1.5)));
    let th = floors as f32 * fh;
    let panel = pick(rng, &pal.panel);
    extrude(g, f, Panel, &tower, podium_h + 0.6, podium_h + 0.6 + th, panel);
    // [r41-shops] Sun shades over the bands on the sunny side of one in
    // two (a hash, so the stream is as before): a slatted blade on
    // brackets over each floor's glass (mid).
    let shades = nd_sim::hash::mix(c.seed, 0x5AD) % 2 == 0;
    for face in c.faces(&tower) {
        if face.len > 3.0 {
            band_windows(g, c, rng, &face, podium_h + 0.6, floors, fh);
            // [r41-shops] (second pass) Mullions in the bands and their
            // heads' shadow, the spandrels' panels (mid).
            super::facade_kit::band_depth(g, c, &face, podium_h + 0.6, floors, fh, 1.5, mul(c.palette.steel, 0.5), Some(mul(c.palette.concrete.first().copied().unwrap_or(c.palette.stone), 0.9)));
            if shades && face.out.y < 0.3 && c.reach_out(&face) > 0.9 {
                g.lod(Lod::Mid, |g| {
                    for k in 0..floors {
                        let yy = podium_h + 0.6 + k as f32 * fh + fh * 0.55 + fh * 0.23 + 0.12;
                        face.bx(g, f, Metal, 0.0, yy, 0.45, Vec3::new(face.len * 0.92, 0.05, 0.7), mul(pal.steel, 0.9));
                        let nb = ((face.len * 0.92) / 3.0).floor() as i32;
                        for b in 0..=nb {
                            let t = -face.len * 0.46 + b as f32 * face.len * 0.92 / nb.max(1) as f32;
                            face.bx(g, f, Metal, t, yy - 0.08, 0.4, Vec3::new(0.05, 0.12, 0.8), mul(pal.steel, 0.7));
                        }
                    }
                });
            }
        }
    }
    cornice(g, c, &tower, podium_h + 0.6 + th - 0.5, 1.0, 0.4, Panel, mul(panel, 0.8));
    // [pt-visual] High-end offices plant the podium roof round the tower
    // and put solar panels on the tower's.
    if c.tier == nd_sim::Tier::High {
        green_roof(g, c, poly, podium_h + 0.6);
        solar_roof(g, c, &tower, podium_h + 0.6 + th);
    } else {
        roof_gear(g, c, rng, &tower, podium_h + 0.6 + th, 0.7);
        if floors >= 8 {
            super::tower_kit::bmu(g, c, &tower, podium_h + 0.6 + th, mix([0.86, 0.85, 0.80], pal.rust, 0.25 * c.wear));
        }
    }
    let tf = c.front_face(&tower);
    sign_board(g, c, rng, &tf, 0.0, podium_h + 0.6 + th - 2.2, (tf.len * 0.5).min(10.0), 1.4);
    // Plaza in the setback: trees, bollards, flagless masts.
    let front = c.front_face(poly);
    entrance(g, c, rng, &front, 0.0, 3.0, podium_h * 0.7);
    bollards(g, c, &front, 5, 1.6);
    for k in 0..2 {
        let p = front.at((k as f32 - 0.5) * front.len * 0.6, -1.4);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.6 {
            tree_in(g, f, pal, p, 3.5, 3.0, pal.foliage);
        }
    }
}

// ── corporate slab ───────────────────────────────────────────────────────────

pub fn slab_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let floors = (c.floors as i32).max(10);
    let glass = pick(rng, &pal.glass);
    let base = c.poly.clone();
    // Up to two setbacks.
    let steps = rng.random_range(1..=3);
    let mut y = 0.0;
    let mut poly = base.clone();
    let mut remaining = floors;
    for s in 0..steps {
        let fl = if s == steps - 1 { remaining } else { (remaining as f32 * rng.random_range(0.45..0.65)) as i32 };
        remaining -= fl;
        let h = fl as f32 * fh;
        extrude(g, f, Glass, &poly, y, y + h, glass);
        curtain_lights(g, c, rng, &poly, y, fl, fh);
        // vertical fins
        for face in c.faces(&poly) {
            let n = (face.len / 3.0).floor() as i32;
            for k in 0..=n {
                let t = -face.len * 0.5 + k as f32 * (face.len / n.max(1) as f32);
                face.bx(g, f, Matte, t, y + h * 0.5, 0.1, Vec3::new(0.2, h, 0.25), c.style.trim_color);
            }
        }
        // [r41-shops] The curtain wall's frame between the fins: mullions,
        // a transom at every slab, blinds and odd panes behind the glass.
        for face in c.faces(&poly) {
            super::tower_kit::curtain_grid(g, c, &face, y, fl, fh, 1.5, mul(c.style.trim_color, 0.85));
        }
        extrude(g, f, Panel, &offset_poly(&poly, -0.3), y + h, y + h + 0.5, mul(pick(rng, &pal.panel), 0.9));
        y += h + 0.5;
        if s < steps - 1 {
            // [pt-visual] A planted terrace on each setback of a high-end slab.
            if c.tier == nd_sim::Tier::High {
                green_roof(g, c, &poly, y);
            }
            poly = fit_inside(c, &shift_poly(&scale_poly(&poly, rng.random_range(0.65..0.85)), Vec2::new(rng.random_range(-1.5..1.5), rng.random_range(-1.0..1.0))));
            roof_gear(g, c, rng, &poly, y, 0.3);
        }
    }
    // Crown: plant screen and aviation lights.
    let crown = offset_poly(&poly, 1.0);
    let screen = mul(pick(rng, &pal.panel), 0.7);
    extrude(g, f, Panel, &crown, y, y + 2.5, screen);
    // [r41-shops] The plant screen is louvred (mid), with a door into it.
    g.lod(Lod::Mid, |g| {
        for face in c.faces(&crown) {
            if face.len > 2.0 {
                for k in 0..((2.5f32 - 0.4) / 0.14).floor() as i32 {
                    face.decal(g, f, Matte, 0.0, y + 0.3 + k as f32 * 0.14, 0.012, face.len - 0.6, 0.05, mul(screen, 0.55));
                }
            }
        }
        let cf = c.front_face(&crown);
        if cf.len > 3.0 {
            cf.decal(g, f, Metal, cf.len * 0.3, y + 1.05, 0.02, 0.9, 2.05, mul(screen, 0.8));
        }
    });
    for p in &poly {
        aviation_light(g, pal, f.at2(*p, y + 0.3), 0.4);
    }
    // With a helipad on top the mast stands at the edge, not through the pad.
    // A pad needs a roof wide enough for its 2 m minimum radius.
    let pad = rng.random_bool(0.5) && inradius(&poly) >= 3.4;
    let mast = if pad && !poly.is_empty() { poly_center(&poly).lerp(poly[0], 0.85) } else { poly_center(&poly) };
    antenna_mast(g, c, mast, y + 2.5, 9.0);
    if pad {
        helipad(g, c, poly_center(&poly), y + 2.5, (inradius(&poly) * 0.6).clamp(2.0, 6.0));
    } else {
        // [r41-shops] The window-cleaning gantry runs on the crown's lid
        // (the screen fills the roof below it); not beside a helipad.
        super::tower_kit::bmu(g, c, &crown, y + 2.5, mix([0.86, 0.85, 0.80], pal.rust, 0.25 * c.wear));
    }
    let front = c.front_face(&base);
    entrance(g, c, rng, &front, 0.0, 4.0, fh * 1.5);
    canopy(g, c, &front, 0.0, fh * 1.6, front.len * 0.6, 4.0, mul(pal.steel, 0.9));
    bollards(g, c, &front, 6, 2.0);
    sign_board(g, c, rng, &front, 0.0, fh * 2.6, (front.len * 0.3).min(8.0), 1.0);
}

// ── twist tower ──────────────────────────────────────────────────────────────

pub fn twist_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let floors = (c.floors as i32).max(12);
    let glass = pick(rng, &pal.glass);
    let podium_h = fh * 1.5;
    extrude(g, f, Stone, &c.poly, 0.0, podium_h, mul(pal.stone, 1.3));
    let base = fit_inside(c, &scale_poly(&c.poly, 0.8));
    let total_twist = rng.random_range(0.6..1.6) * if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    let taper = rng.random_range(0.55..0.85);
    // [r41-shops] Dark bronze or silver mullions, by the seed.
    let mullion = if nd_sim::hash::mix(c.seed, 0x7715) % 2 == 0 { [0.16, 0.14, 0.12] } else { [0.62, 0.64, 0.66] };
    let mut prev = base.clone();
    let mut y = podium_h;
    for k in 0..floors {
        let t = (k + 1) as f32 / floors as f32;
        let plate = fit_inside(c, &rotate_poly(&scale_poly(&base, 1.0 - (1.0 - taper) * t), total_twist * t));
        // Each floor keeps its caps: the rooftop deck (`air::roof_site`)
        // reads the roof heights off them.
        loft(g, f, Glass, &prev, &plate, y, y + fh, glass);
        // floor plate edge
        // The plate's edge: a band without caps, which would lie in the
        // glass's own top and the next floor's bottom.
        // [r12-odd-lots] Round this floor's top outline, top and bottom:
        // run from the floor below's outline (turned back by a step of the
        // twist) it slanted out of the glass at the corners (the gallery's
        // twist tower; the glass ledges the twist leaves are todo.md's).
        band(g, f, Panel, &offset_poly(&plate, -0.12), &offset_poly(&plate, -0.12), y + fh - 0.25, y + fh, mul(pick(rng, &pal.panel), 0.8));
        // [r41-shops] The curtain wall's mullions on the twisted glass.
        super::facade_kit::loft_grid(g, c, &prev, &plate, y, fh, 0, 1.5, mullion);
        if k % 2 == 0 {
            // Lit at mid-floor, on the facade where the glass is there.
            // [r21-detail] Laid on the twisted glass itself (gallery check:
            // flat panes on the mid-floor outline crossed the twisted
            // facets and showed as white wedges at every floor after dark).
            if prev.len() == plate.len() {
                lofted_curtain_lights(g, c, rng, &prev, &plate, y, fh);
            } else {
                curtain_lights(g, c, rng, &prev, y, 1, fh);
            }
        }
        prev = plate;
        y += fh;
    }
    extrude(g, f, Panel, &prev, y, y + 0.6, mul(pal.steel, 0.8));
    // A cut glass crown, not a needle.
    let top = super::kit::crystal_crown(g, c, rng, &prev, y + 0.6, glass);
    aviation_light(g, pal, f.at2(poly_center(&prev), top + 0.3), 0.4);
    band(g, f, Glow, &offset_poly(&prev, -0.05), &offset_poly(&prev, -0.05), y - 0.6, y, mul(c.style.window_color(0), 0.9));
    let front = c.front_face(&c.poly);
    // [r41-shops] The lobby takes the plain entrance's place (drawn into
    // nothing, so the stream runs on as before).
    entrance(&mut Geometry::default(), c, rng, &front, 0.0, 3.5, podium_h * 0.8);
    bollards(g, c, &front, 5, 1.6);
    for k in 0..3 {
        lamp_post_in(g, c, front.at(-front.len * 0.35 + k as f32 * front.len * 0.35, -1.5), 3.5, pal.lamp);
    }
    twist_base(g, c, &front, podium_h);
}

/// [r41-shops] The twist tower's stone podium as built: a lobby in the
/// middle of the front (a stone frame, double-height glass, revolving
/// door, canopy), the stone in courses with a dark base and a cornice
/// over it, shop glazing either side of the lobby, the podium roof's edge
/// coped and drained; at the back a service door and its lamp.
fn twist_base(g: &mut Geometry, c: &Ctx, front: &Face, podium_h: f32) {
    use super::facade_kit as fk;
    let f = &c.frame;
    let stone = mul(c.palette.stone, 1.3);
    let w = (front.len * 0.3).clamp(4.0, 9.0);
    super::tower_kit::tower_lobby(g, c, front, 0.0, w, (podium_h - 1.0).max(3.2), mul(stone, 0.85), true);
    for face in c.faces(&c.poly) {
        fk::wall_grain(g, c, &face, 0.0, podium_h, stone, fk::Grain::Courses(0.6));
    }
    fk::crown(g, c, &c.poly, podium_h + 0.3, 0.35, Stone, mul(stone, 1.05));
    fk::roof_drains(g, c, &c.poly, podium_h, mul(c.palette.steel, 0.6));
    // The shops' glass either side of the lobby, framed in bronze.
    let room = (front.len - w) * 0.5 - 1.6;
    if room > 2.5 {
        for s in [-1.0f32, 1.0] {
            let t = s * (w * 0.5 + 0.9 + room * 0.5);
            front.glaze(g, c, t, 1.75, crate::depth::PANE, room, 2.7, Pane::Lit(mul(c.palette.window_warm, 0.55)));
            g.lod(Lod::Mid, |g| {
                let n = (room / 1.8).round().max(1.0) as i32;
                for k in 0..=n {
                    let tt = t - room * 0.5 + k as f32 * room / n as f32;
                    front.bx(g, f, Metal, tt, 1.75, 0.06, Vec3::new(0.09, 2.8, 0.12), [0.2, 0.16, 0.12]);
                }
                front.bx(g, f, Metal, t, 3.15, 0.06, Vec3::new(room + 0.1, 0.1, 0.12), [0.2, 0.16, 0.12]);
            });
        }
    }
    if let Some(back) = c.faces(&c.poly).into_iter().filter(|x| !x.is_front && x.len > 4.0).max_by(|a, b| a.len.total_cmp(&b.len)) {
        g.lod(Lod::Mid, |g| back.decal(g, f, Metal, 0.0, 1.1, 0.03, 1.1, 2.2, mul(stone, 0.4)));
        fk::wall_lamp(g, c, &back, 0.0, 2.6);
    }
}

// ── cantilever mall ──────────────────────────────────────────────────────────

/// [r41-shops] One of the cantilever mall's boxes as built: a glass box
/// framed (mullions, transoms, corner posts), a panel box in its panels
/// with the joints and streaks; each with a metal coping and a base band
/// (the boxes' edges read from a few blocks).
fn cantilever_box(g: &mut Geometry, c: &Ctx, plate: &[Vec2], y: f32, h: f32, s: Surface, col: [f32; 3]) {
    use super::facade_kit as fk;
    let f = &c.frame;
    let frame = mul(c.palette.steel, 0.5);
    for face in c.faces(plate) {
        if s == Glass {
            super::tower_kit::curtain_grid(g, c, &face, y, 1, h, 1.6, frame);
        } else {
            fk::wall_grain(g, c, &face, y, y + h, col, fk::Grain::Panels(1.5, (h / 3.0).max(1.2)));
        }
        g.lod(Lod::Mid, |g| {
            face.bx(g, f, Metal, 0.0, y + h + 0.05, 0.06, Vec3::new(face.len + 0.14, 0.14, 0.14), mul(frame, 1.2));
            face.bx(g, f, Metal, 0.0, y + 0.12, 0.04, Vec3::new(face.len + 0.1, 0.24, 0.1), frame);
        });
    }
}

pub fn cantilever_mall(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh() * 1.3;
    let boxes = rng.random_range(3..=5).min((c.floors as i32).max(3));
    let mut below = c.poly.clone();
    let mut y = 0.0;
    for i in 0..boxes {
        let h = fh * if i == 0 { 1.4 } else { 1.0 };
        let shift = if i == 0 { Vec2::ZERO } else { Vec2::new(rng.random_range(-0.3..0.3) * c.fw, rng.random_range(-0.25..0.25) * c.fd) };
        let plate = if i == 0 { below.clone() } else { shift_poly(&scale_poly(&c.poly, rng.random_range(0.6..0.9)), shift) };
        let plate = fit_inside(c, &plate);
        // Keep at least half the plate over the box below; otherwise pull it back.
        let plate = {
            let mut p = plate;
            for _ in 0..6 {
                let (lo, hi) = bounds(&p);
                let mut inside = 0;
                let mut total = 0;
                for ix in 0..5 {
                    for iy in 0..5 {
                        let q = Vec2::new(lo.x + (ix as f32 + 0.5) / 5.0 * (hi.x - lo.x), lo.y + (iy as f32 + 0.5) / 5.0 * (hi.y - lo.y));
                        if nd_sim::zoning::point_in_polygon(q, &p) {
                            total += 1;
                            if nd_sim::zoning::point_in_polygon(q, &below) {
                                inside += 1;
                            }
                        }
                    }
                }
                if total == 0 || inside as f32 >= total as f32 * 0.55 {
                    break;
                }
                let d = poly_center(&below) - poly_center(&p);
                p = shift_poly(&p, d * 0.3);
            }
            // Pulling it back may have pushed it over the lot edge.
            fit_inside(c, &p)
        };
        let col = pick(rng, &pal.panel);
        let s = if i % 2 == 0 { Panel } else { Glass };
        extrude(g, f, s, &plate, y, y + h, if s == Glass { pick(rng, &pal.glass) } else { col });
        cantilever_box(g, c, &plate, y, h, s, col);
        if s == Glass {
            curtain_lights(g, c, rng, &plate, y, 1, h);
        } else {
            // LED strip along the box edges
            let strip = mul(pick(rng, &pal.led_colors), 0.28);
            for face in c.faces(&plate) {
                face.decal(g, f, Glow, 0.0, y + h - 0.15, 0.04, face.len * 0.98, 0.07, strip);
            }
        }
        // Columns under corners that overhang the box below.
        if i > 0 {
            for p in &plate {
                let inset = toward(*p, poly_center(&plate), 0.8);
                if !nd_sim::zoning::point_in_polygon(inset, &below) {
                    let base_y = if c.inside_local(inset) { 0.0 } else { y };
                    f.bx(g, Matte, inset.x, (base_y + y) * 0.5, inset.y, Vec3::new(0.5, y - base_y, 0.5), mul(pal.steel, 0.8));
                }
            }
        }
        y += h;
        below = plate;
    }
    roof_gear(g, c, rng, &below, y, 0.6);
    let front = c.front_face(&c.poly);
    led_screen(g, c, rng, &front, 0.0, fh * 1.4 + 3.0, (front.len * 0.6).min(18.0), (front.len * 0.3).min(8.0));
    super::shopfronts::shop_row(g, c, rng, &front, 0.0, fh * 1.4);
    // Escalator tube up the front, inside the forecourt.
    let td = (1.0f32).min(c.reach_out(&front) - 1.4);
    let a = f.at2(front.at(-front.len * 0.3, td), 1.0);
    let b = f.at2(front.at(front.len * 0.1, td), fh * 1.4 + 1.0);
    g.part(Glass).beam(a, b, 2.4, rgba(pick(rng, &pal.glass)));
    g.part(Glow).beam(a + Vec3::Y * 0.4, b + Vec3::Y * 0.4, 0.3, rgba(mul(pal.window_cold, 0.7)));
    bollards(g, c, &front, 6, 2.0);
}
