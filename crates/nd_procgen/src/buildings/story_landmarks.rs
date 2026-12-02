//! [r25-stories] The landmarks of the stories with a height limit (Harvey
//! 2026-12-02: "if it has a height limit it can be something else that is
//! big"). Each is its district's biggest shop or hall
//! (`World::story_landmark_style`), drawn big and its own, the main mass
//! under the story's limit with only a slender top over it (as a spire or a
//! lantern is let through a real height rule):
//! - Old Town Charter: the town hall and its clock tower;
//! - Quiet Acres: a park glasshouse (a Victorian conservatory, lit at night);
//! - Riverbank Shantytown: a market hall under a big water tower;
//! - Eco Village: a timber tower under planted terraces;
//! - The Promenade: a lighthouse hotel.

use super::kit::*;
use super::parts::*;
use super::Ctx;
use crate::depth::{FRAME, PANE};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

/// The landmark's footprint: the lot pulled in, at least `min` across.
fn site(c: &Ctx, inset: f32, min: f32) -> Option<R> {
    fit(c, R::of(&c.poly).inset(inset), min)
}

/// The fallback on a scrap of a lot: a small pavilion.
fn pavilion(g: &mut Geometry, c: &Ctx) {
    let r = R::of(&c.poly);
    let Some(r) = fit(c, r.inset(0.3), 2.0) else { return };
    block(g, c, Stone, &r, 0.0, 4.0, [0.7, 0.67, 0.6]);
    super::brick::pitched(g, c, &r, 4.0, (r.w().min(r.d()) * 0.3).min(2.0), r.w() >= r.d(), 0.3, [0.2, 0.22, 0.24], [0.7, 0.67, 0.6]);
}

/// Old Town Charter: the town hall, a long stone hall of tall arched
/// windows under a steep slate roof with dormers, and its clock tower at the
/// front: a square stone shaft, the four lit clock faces, a belfry and a
/// copper spire with a weathervane.
pub fn town_hall_clock(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let Some(r) = site(c, 1.0, 10.0) else { return pavilion(g, c) };
    let stone = mul([0.72, 0.66, 0.56], 1.0 - 0.15 * c.wear);
    let slate = [0.16, 0.17, 0.2];
    let h = 13.0;
    let hall = R::new(r.u0, r.u1, r.v0 + (r.d() * 0.2).min(5.0), r.v1);
    block(g, c, Stone, &hall, 0.0, h, stone);
    cornice(g, c, &hall.poly(), h, 0.6, 0.25, Stone, mul(stone, 0.9));
    super::brick::pitched(g, c, &hall, h, (hall.d().min(hall.w()) * 0.45).min(7.0), hall.w() >= hall.d(), 0.4, slate, stone);
    for face in hall.faces() {
        if face.len < 4.0 {
            continue;
        }
        let n = ((face.len - 2.0) / 3.4).floor().max(1.0) as i32;
        let step = (face.len - 2.0) / n as f32;
        for k in 0..n {
            let t = -(face.len - 2.0) * 0.5 + (k as f32 + 0.5) * step;
            for (y, hh) in [(3.0f32, 3.6f32), (8.4, 3.8)] {
                face.decal(g, f, Stone, t, y + 0.2, FRAME * 0.5, 1.9, hh + 0.6, mul(stone, 0.85));
                let lit = if coin(rng, 0.7) { Pane::Lit([1.4, 1.05, 0.6]) } else { Pane::Dark };
                face.glaze(g, c, t, y, PANE, 1.4, hh, lit);
            }
        }
    }
    // The clock tower on the front, centred.
    // [r25-stories fix] A tower that reads over the whole 24 m town: a
    // 34 m shaft, the belfry and a tall copper spire (about 55 m in all).
    let tw = (r.w().min(r.d()) * 0.3).clamp(5.5, 8.5);
    let tc = Vec2::new(r.c().x, r.v0 + tw * 0.5 + 0.2);
    let tr = R::new(tc.x - tw * 0.5, tc.x + tw * 0.5, tc.y - tw * 0.5, tc.y + tw * 0.5);
    let shaft = 34.0;
    block(g, c, Stone, &tr, 0.0, shaft, mul(stone, 1.03));
    for k in 1..5 {
        cornice(g, c, &tr.poly(), k as f32 * 6.8, 0.3, 0.12, Stone, mul(stone, 0.9));
    }
    let from = g.get(Glow).colors.len();
    for face in tr.faces() {
        // The clock face: a lit disc, its hands.
        let ax = Axis { origin: f.at2(face.at(0.0, 0.08), shaft - 2.8), dir: f.dir3(face.out), b1: Vec3::Y, b2: f.dir3(face.tangent) };
        revolve(g.part(Glow), &ax, &[(tw * 0.34, 0.0), (0.0, 0.01)], 16, None, rgba([2.2, 2.0, 1.6]));
        face.bx(g, f, Matte, 0.0, shaft - 2.8 + tw * 0.12, 0.14, Vec3::new(0.12, tw * 0.24, 0.04), [0.05, 0.05, 0.05]);
        face.bx(g, f, Matte, tw * 0.08, shaft - 2.8, 0.15, Vec3::new(tw * 0.18, 0.1, 0.04), [0.05, 0.05, 0.05]);
        // The belfry's openings over it.
        face.decal(g, f, Matte, 0.0, shaft + 2.2, 0.02, tw * 0.45, 2.6, [0.06, 0.06, 0.07]);
    }
    mark_glow(g, from, NIGHT_MARK);
    block(g, c, Stone, &tr.inset(0.3), shaft, shaft + 4.0, stone);
    cornice(g, c, &tr.poly(), shaft + 4.0, 0.4, 0.2, Stone, mul(stone, 0.9));
    // The copper spire (a slender top over the limit) and its vane.
    let p = tr.c();
    let w = f.to_world(p.x, p.y);
    g.part(Metal).cylinder(w, tw * 0.5, 0.15, shaft + 4.2, shaft + 4.2 + tw * 2.2, 4, rgba([0.3, 0.52, 0.42]));
    g.lod(Lod::Mid, |g| g.part(Matte).cylinder(w, 0.05, 0.05, shaft + 4.2 + tw * 2.2, shaft + 6.0 + tw * 2.2, 4, rgba([0.1, 0.1, 0.1])));
    let front = tr.front();
    front.decal(g, f, Wood, 0.0, 1.8, FRAME, 2.2, 3.4, [0.3, 0.16, 0.08]);
}

/// Quiet Acres: a park glasshouse: a long glass house with a tall central
/// dome on white iron ribs, lit warm at night, palms showing through,
/// lawns and gravel paths round it.
pub fn glasshouse(g: &mut Geometry, c: &Ctx, _rng: &mut impl Rng) {
    let f = &c.frame;
    let Some(r) = site(c, 2.0, 10.0) else { return pavilion(g, c) };
    ground(g, f, Foliage, &c.poly, 0.04, lot_lawn([0.2, 0.34, 0.14], c.lot_poly[0]));
    let white = [0.9, 0.9, 0.88];
    let glass = [0.55, 0.68, 0.66];
    let long = r.w() >= r.d();
    let (len, wid) = if long { (r.w(), r.d().min(16.0)) } else { (r.d(), r.w().min(16.0)) };
    let c0 = r.c();
    let wing = if long { R::new(c0.x - len * 0.5, c0.x + len * 0.5, c0.y - wid * 0.5, c0.y + wid * 0.5) } else { R::new(c0.x - wid * 0.5, c0.x + wid * 0.5, c0.y - len * 0.5, c0.y + len * 0.5) };
    // The plinth, the glass walls, a glass barrel roof.
    block(g, c, Stone, &wing, 0.0, 0.8, [0.7, 0.68, 0.62]);
    block(g, c, Glass, &wing, 0.8, 5.5, glass);
    super::brick::pitched(g, c, &wing, 5.5, wid * 0.32, long, 0.0, glass, glass);
    for face in wing.faces() {
        let n = (face.len / 1.6).floor().max(2.0) as i32;
        g.lod(Lod::Mid, |g| {
            for k in 0..=n {
                let t = -face.len * 0.5 + face.len * k as f32 / n as f32;
                face.bx(g, f, Metal, t.clamp(-face.len * 0.5 + 0.1, face.len * 0.5 - 0.1), 3.15, 0.05, Vec3::new(0.12, 4.7, 0.1), white);
            }
        });
        let from = g.get(Glow).colors.len();
        face.decal(g, f, Glow, 0.0, 3.2, 0.03, face.len * 0.9, 3.4, [1.3, 1.1, 0.6]);
        mark_glow(g, from, NIGHT_MARK);
    }
    // The dome in the middle: ribs and glass, a lantern on top.
    let dr = (wid * 0.62).max(5.0).min(distance_to_boundary(c0, &c.lot_poly) - 0.4).max(2.0);
    let ax = Axis::vertical(f, c0, 0.8);
    revolve(g.part(Glass), &ax, &[(dr, 0.0), (dr, 6.0), (dr * 0.85, 10.0), (dr * 0.5, 13.5), (0.0, 15.0)], 20, None, rgba(glass));
    g.lod(Lod::Mid, |g| {
        for i in 0..12 {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            let d = Vec2::new(a.cos(), a.sin());
            let pts = [(dr, 0.0f32), (dr, 6.0), (dr * 0.85, 10.0), (dr * 0.5, 13.5), (0.0, 15.0)];
            for w in pts.windows(2) {
                let a3 = f.at2(c0 + d * (w[0].0 + 0.08), 0.8 + w[0].1);
                let b3 = f.at2(c0 + d * (w[1].0 + 0.08), 0.8 + w[1].1);
                g.part(Metal).beam(a3, b3, 0.14, rgba(white));
            }
        }
    });
    let from = g.get(Glow).colors.len();
    let ax2 = Axis::vertical(f, c0, 0.8);
    revolve(g.part(Glow), &ax2, &[(dr - 0.15, 0.5), (dr - 0.15, 5.5), (0.0, 5.6)], 20, None, rgba([1.2, 1.05, 0.6]));
    mark_glow(g, from, NIGHT_MARK);
    g.part(Metal).cylinder(f.to_world(c0.x, c0.y), 0.9, 0.6, 15.8, 18.0, 8, rgba(white));
    // Palms inside, showing through the glass.
    for k in 0..4 {
        let p = c0 + Vec2::new((k as f32 - 1.5) * dr * 0.3, (((k * 7) % 3) as f32 - 1.0) * dr * 0.2);
        tree_world(g, f.to_world(p.x, p.y), 6.0 + k as f32, 3.0, [0.35, 0.26, 0.16], [0.16, 0.36, 0.12]);
    }
}

/// Riverbank Shantytown: the market hall under its water tower: a broad
/// tin roof on posts over stalls, and beside it a tall steel water tower,
/// its tank painted with the market's name and a lamp on top.
pub fn water_tower_market(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let Some(r) = site(c, 1.0, 8.0) else { return pavilion(g, c) };
    let tin = [0.48, 0.47, 0.45];
    let rust = [0.42, 0.22, 0.12];
    let hall = R::new(r.u0, r.u1 - (r.w() * 0.25).min(6.0), r.v0, r.v1);
    // Posts and the tin roof (a low pitch), stalls under it.
    let ph = 5.0;
    for (u, v) in [(hall.u0, hall.v0), (hall.u1, hall.v0), (hall.u0, hall.v1), (hall.u1, hall.v1), (hall.c().x, hall.v0), (hall.c().x, hall.v1)] {
        f.bx(g, Wood, u + (hall.c().x - u).signum() * 0.2, ph * 0.5, v + (hall.c().y - v).signum() * 0.2, Vec3::new(0.3, ph, 0.3), [0.3, 0.22, 0.14]);
    }
    super::brick::pitched(g, c, &hall, ph, (hall.d().min(hall.w()) * 0.18).min(2.0), hall.w() >= hall.d(), 0.6, if coin(rng, 0.5) { tin } else { rust }, tin);
    let nst = ((hall.w() - 2.0) / 3.0).floor().max(1.0) as i32;
    for k in 0..nst {
        let u = hall.u0 + 1.5 + k as f32 * 3.0;
        for v in [hall.v0 + 2.0, hall.v1 - 2.0] {
            let col = pick(rng, &c.palette.tarp_colors);
            f.bx(g, Wood, u, 0.45, v, Vec3::new(2.2, 0.9, 1.2), [0.35, 0.26, 0.16]);
            f.bx(g, Tarp, u, 0.98, v, Vec3::new(2.2, 0.06, 1.2), col);
        }
    }
    let from = g.get(Glow).colors.len();
    for k in 0..nst {
        let u = hall.u0 + 1.5 + k as f32 * 3.0;
        f.bx(g, Glow, u, ph - 0.6, hall.c().y, Vec3::new(0.2, 0.25, 0.2), [2.4, 1.6, 0.6]);
    }
    mark_glow(g, from, NIGHT_MARK);
    // The water tower: four steel legs braced, a big round tank (the
    // landmark from afar), a conical cap and a lamp.
    let p = Vec2::new(r.u1 - (r.w() * 0.12).clamp(2.5, 4.0), r.c().y);
    let legs = 9.0;
    let tr = 3.6;
    let k = tr * 0.7;
    let steel = [0.32, 0.33, 0.34];
    for (du, dv) in [(-k, -k), (k, -k), (k, k), (-k, k)] {
        if c.inside_local(Vec2::new(p.x + du, p.y + dv)) {
            f.bx(g, Metal, p.x + du, legs * 0.5, p.y + dv, Vec3::new(0.3, legs, 0.3), steel);
        }
    }
    g.lod(Lod::Mid, |g| {
        for (a, b) in [((-k, -k), (k, k)), ((k, -k), (-k, k))] {
            g.part(Metal).beam(f.at(p.x + a.0, 0.5, p.y + a.1), f.at(p.x + b.0, legs - 0.5, p.y + b.1), 0.12, rgba(steel));
        }
    });
    let w = f.to_world(p.x, p.y);
    g.part(Metal).cylinder_capped(w, tr, tr, legs, legs + 5.5, 16, true, false, rgba([0.62, 0.6, 0.56]));
    g.part(Metal).cylinder(w, tr + 0.1, 0.2, legs + 5.5, legs + 7.5, 16, rgba(rust));
    let from = g.get(Glow).colors.len();
    g.part(Glow).cylinder_capped(w, 0.35, 0.35, legs + 7.5, legs + 8.1, 8, true, true, rgba([2.6, 1.9, 0.8]));
    mark_glow(g, from, NIGHT_MARK);
}

/// Eco Village: a timber tower: a square tower of exposed timber floors
/// and glass, every other storey stepping out into a planted terrace, a
/// wind turbine and solar crown on top, its edges lined with green.
pub fn timber_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let Some(r) = site(c, 1.5, 10.0) else { return pavilion(g, c) };
    let timber = [0.58, 0.42, 0.26];
    let leaf = [0.18, 0.36, 0.14];
    let fh = 3.4;
    let floors = 11;
    let side = (r.w().min(r.d()) * 0.7).min(18.0);
    let core = R::new(r.c().x - side * 0.5, r.c().x + side * 0.5, r.c().y - side * 0.5, r.c().y + side * 0.5);
    for k in 0..floors {
        let y0 = k as f32 * fh;
        // Every other storey turned and stepped out a little: a stack of
        // offset boxes, each a terrace for the one over it.
        let out = if k % 2 == 0 { 0.0 } else { 1.2 };
        let fr = R::new(core.u0 - out, core.u1 - out * 0.3, core.v0 + out * 0.3, core.v1 + out);
        let fr = fit(c, fr, 4.0).unwrap_or(core);
        block(g, c, Glass, &fr.inset(0.25), y0, y0 + fh - 0.35, mul(c.palette.glass_dark, 1.2));
        block(g, c, Wood, &fr, y0 + fh - 0.35, y0 + fh, timber);
        for face in fr.faces() {
            let n = (face.len / 2.4).floor().max(1.0) as i32;
            for j in 0..n {
                let t = -face.len * 0.5 + (j as f32 + 0.5) * face.len / n as f32;
                face.bx(g, f, Wood, t, y0 + fh * 0.5, 0.0, Vec3::new(0.28, fh - 0.35, 0.28), timber);
                if coin(rng, 0.55) {
                    let from = g.get(Glow).colors.len();
                    face.decal(g, f, Glow, t + face.len / n as f32 * 0.5, y0 + fh * 0.45, 0.27, (face.len / n as f32 - 0.5).max(0.3), fh * 0.5, [1.3, 1.05, 0.65]);
                    mark_glow(g, from, WINDOW_LIGHT_MARK);
                }
            }
            // Planters along the slab's edge.
            g.lod(Lod::Mid, |g| face.bx(g, f, Foliage, 0.0, y0 + fh + 0.35, 0.35, Vec3::new(face.len - 0.4, 0.7, 0.6), leaf));
        }
    }
    let top = floors as f32 * fh;
    green_roof(g, c, &core.inset(0.5).poly(), top + 0.05);
    let p = core.c();
    let w = f.to_world(p.x, p.y);
    g.part(Metal).cylinder(w, 0.25, 0.2, top, top + 9.0, 6, rgba([0.85, 0.85, 0.84]));
    for i in 0..3 {
        let a = i as f32 / 3.0 * std::f32::consts::TAU;
        g.part(Metal).beam(f.at(p.x, top + 9.0, p.y), f.at(p.x + a.cos() * 3.5, top + 9.0 + a.sin() * 3.5, p.y + 0.3), 0.25, rgba([0.9, 0.9, 0.88]));
    }
}

/// The Promenade: the lighthouse hotel: a round white-and-red banded tower
/// with a lit lantern room and gallery, a broad hotel wing of balconies
/// curving round its foot, flags on the roof.
pub fn lighthouse_hotel(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let Some(r) = site(c, 1.0, 10.0) else { return pavilion(g, c) };
    let white = [0.92, 0.9, 0.86];
    let red = [0.66, 0.1, 0.08];
    let fh = 3.2;
    // The hotel wing: a long block of balconies along the street.
    let wing = R::new(r.u0, r.u1, r.v0 + 1.0, r.v0 + 1.0 + (r.d() * 0.5).clamp(8.0, 14.0));
    let floors = 6;
    let h = floors as f32 * fh;
    block(g, c, Plaster, &wing, 0.0, h, mul(pick(rng, &[[0.86, 0.78, 0.66], [0.76, 0.86, 0.88], [0.9, 0.8, 0.8]]), 1.0));
    let front = wing.front();
    let n = (front.len / 3.4).floor().max(1.0) as i32;
    for k in 1..floors {
        let y = k as f32 * fh;
        for j in 0..n {
            let t = -front.len * 0.5 + (j as f32 + 0.5) * front.len / n as f32;
            let lit = if coin(rng, 0.6) { Pane::Lit([1.3, 1.05, 0.7]) } else { Pane::Dark };
            front.glaze(g, c, t, y + fh * 0.5, PANE, 1.6, fh * 0.6, lit);
            if c.reach_out(&front) > 1.4 {
                g.lod(Lod::Mid, |g| balcony(g, c, &front, t, y, 2.4, 1.1, white, [0.5, 0.6, 0.65]));
            }
        }
    }
    parapet(g, c, &wing.poly(), h, 0.9, 0.3, Plaster, white);
    // The lighthouse at the corner furthest from the street.
    let rr = (r.w().min(r.d()) * 0.16).clamp(3.0, 5.0);
    let p = Vec2::new(r.u1 - rr - 0.5, r.v1 - rr - 0.5);
    let tower_h = 44.0;
    let w = f.to_world(p.x, p.y);
    let bands = 6;
    for k in 0..bands {
        let (y0, y1) = (tower_h * k as f32 / bands as f32, tower_h * (k + 1) as f32 / bands as f32);
        let (r0, r1) = (rr * (1.0 - 0.25 * k as f32 / bands as f32), rr * (1.0 - 0.25 * (k + 1) as f32 / bands as f32));
        g.part(Plaster).cylinder_capped(w, r0, r1, y0, y1, 16, k == 0, false, rgba(if k % 2 == 0 { white } else { red }));
    }
    let top_r = rr * 0.75;
    g.part(Metal).cylinder_capped(w, top_r + 1.0, top_r + 1.0, tower_h, tower_h + 0.4, 16, true, true, rgba([0.15, 0.15, 0.16]));
    let from = g.get(Glow).colors.len();
    g.part(Glow).cylinder(w, top_r * 0.8, top_r * 0.8, tower_h + 0.4, tower_h + 3.6, 12, rgba([2.6, 2.3, 1.4]));
    mark_glow(g, from, NIGHT_MARK);
    g.part(Metal).cylinder(w, top_r, 0.2, tower_h + 3.6, tower_h + 6.0, 12, rgba(red));
    // Flags on the wing's roof.
    g.lod(Lod::Mid, |g| {
        for k in 0..3 {
            let u = wing.u0 + 2.0 + k as f32 * (wing.w() - 4.0) / 2.0;
            let q = f.to_world(u, wing.c().y);
            g.part(Metal).cylinder(q, 0.05, 0.05, h + 0.9, h + 5.5, 4, rgba([0.8, 0.8, 0.8]));
            f.bx(g, Tarp, u + 0.6, h + 5.0, wing.c().y, Vec3::new(1.2, 0.7, 0.03), pick(rng, &[[0.1, 0.25, 0.55], [0.7, 0.1, 0.1], [0.9, 0.75, 0.1]]));
        }
    });
}
