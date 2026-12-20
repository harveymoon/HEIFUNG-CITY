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

use super::civic_kit as ck;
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
    let rise = (hall.d().min(hall.w()) * 0.45).min(7.0);
    let along_u = hall.w() >= hall.d();
    super::brick::pitched(g, c, &hall, h, rise, along_u, 0.4, slate, stone);
    // [r41-civic] The tall hall windows set deep in the stone under their
    // lintels and keystones (a flat surround before), the stone in courses
    // with a string course between the storeys and the ground floor
    // rusticated.
    let skin = ck::Wall::new(Stone, stone);
    for (i, face) in hall.faces().iter().enumerate() {
        if face.len < 4.0 {
            continue;
        }
        let n = ((face.len - 2.0) / 3.4).floor().max(1.0) as i32;
        let step = (face.len - 2.0) / n as f32;
        for k in 0..n {
            let t = -(face.len - 2.0) * 0.5 + (k as f32 + 0.5) * step;
            for (y, hh) in [(3.0f32, 3.6f32), (8.4, 3.8)] {
                let lit = coin(rng, 0.7);
                face.glaze(g, c, t, y, PANE, 1.4, hh, if lit { Pane::Lit([1.4, 1.05, 0.6]) } else { Pane::Dark });
                ck::deep_opening(g, c, face, t, y, 1.4, hh, 0.22, mul(stone, 0.85), skin, !lit);
            }
        }
        ck::wall_finish(g, c, face, 0.0, h, 5.7, skin, 0x5B5 ^ (i as u64) << 8);
    }
    // Dormers in the slate over the street, either side of the tower: a
    // stone cheek and front with a small window under a slate gable.
    let tw = (r.w().min(r.d()) * 0.3).clamp(5.5, 8.5);
    if along_u && hall.d() > 8.0 {
        let slope = rise / (hall.d() * 0.5);
        let vf = hall.v0 + 1.1;
        let yf = h + slope * 1.1;
        let deep = 2.2;
        let top = yf + 1.75f32.min(slope * deep - 0.15);
        let n = ((hall.w() - 3.0) / 4.2).floor() as i32;
        for k in 0..n.max(0) {
            let u = hall.u0 + 1.5 + (k as f32 + 0.5) * (hall.w() - 3.0) / n as f32;
            if (u - r.c().x).abs() < tw * 0.5 + 1.6 || top - yf < 1.0 {
                continue;
            }
            let dr = R::new(u - 0.85, u + 0.85, vf, vf + deep);
            block(g, c, Stone, &dr, yf - 0.4, top, mul(stone, 0.95));
            super::brick::pitched(g, c, &dr, top, 0.7, false, 0.12, slate, stone);
            let df = dr.front();
            // A lit attic as plain glow, not a window light: the hall's
            // card counts its three storeys (`storeys_tests`).
            let (y, hh) = ((yf + top) * 0.5 + 0.05, (top - yf) * 0.6);
            if coin(rng, 0.5) {
                df.decal(g, f, Glow, 0.0, y, PANE, 0.8, hh, [0.9, 0.68, 0.4]);
            } else {
                df.glaze(g, c, 0.0, y, PANE, 0.8, hh, Pane::Dark);
            }
            df.window_frame(g, c, 0.0, (yf + top) * 0.5 + 0.05, 0.8, (top - yf) * 0.6, 0.16, mul(stone, 0.7));
        }
    }
    // The clock tower on the front, centered.
    // [r25-stories fix] A tower that reads over the whole 24 m town: a
    // 34 m shaft, the belfry and a tall copper spire (about 55 m in all).
    let tc = Vec2::new(r.c().x, r.v0 + tw * 0.5 + 0.2);
    let tr = R::new(tc.x - tw * 0.5, tc.x + tw * 0.5, tc.y - tw * 0.5, tc.y + tw * 0.5);
    let shaft = 34.0;
    block(g, c, Stone, &tr, 0.0, shaft, mul(stone, 1.03));
    for k in 1..5 {
        cornice(g, c, &tr.poly(), k as f32 * 6.8, 0.3, 0.12, Stone, mul(stone, 0.9));
    }
    // [r41-civic] The shaft's stone in courses, and a lancet set deep in
    // each stage between its bands (on the sides and back only over the
    // hall's roof).
    for (i, face) in tr.faces().iter().enumerate() {
        ck::wall_finish(g, c, face, 0.0, shaft, shaft, ck::Wall::new(Stone, mul(stone, 1.03)), 0x5B6 ^ (i as u64) << 8);
        for y in [10.2f32, 17.0, 23.8].iter() {
            if !face.is_front && *y - 1.4 < h + rise + 0.5 {
                continue;
            }
            // Dark (a stair's lights would count as storeys on the card).
            face.glaze(g, c, 0.0, *y, PANE, 0.7, 2.6, Pane::Dark);
            ck::deep_opening(g, c, face, 0.0, *y, 0.7, 2.6, 0.18, mul(stone, 0.85), ck::Wall::new(Stone, mul(stone, 1.03)), true);
        }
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
    // [r41-civic] The dials by day (the lit disc is left out until dark,
    // and the hands stood on bare stone): an enameled dial behind the
    // glow, a dark bronze bezel round it and the hour marks on it.
    for face in tr.faces() {
        let at = |d: f32| Axis { origin: f.at2(face.at(0.0, d), shaft - 2.8), dir: f.dir3(face.out), b1: Vec3::Y, b2: f.dir3(face.tangent) };
        revolve(g.part(Matte), &at(0.06), &[(tw * 0.36, 0.0), (0.0, 0.005)], 20, None, rgba([0.86, 0.85, 0.8]));
        revolve(g.part(Metal), &at(0.04), &[(tw * 0.4, 0.0), (tw * 0.4, 0.07), (tw * 0.355, 0.07)], 20, None, rgba([0.1, 0.085, 0.06]));
        g.lod(Lod::Mid, |g| {
            for k in 0..12 {
                let a = k as f32 * std::f32::consts::TAU / 12.0;
                let s = if k % 3 == 0 { 0.2 } else { 0.11 };
                face.bx(g, f, Matte, a.sin() * tw * 0.28, shaft - 2.8 + a.cos() * tw * 0.28, 0.1, Vec3::new(s, s, 0.02), [0.06, 0.06, 0.06]);
            }
        });
    }
    block(g, c, Stone, &tr.inset(0.3), shaft, shaft + 4.0, stone);
    cornice(g, c, &tr.poly(), shaft + 4.0, 0.4, 0.2, Stone, mul(stone, 0.9));
    // The copper spire (a slender top over the limit) and its vane.
    let p = tr.c();
    let w = f.to_world(p.x, p.y);
    g.part(Metal).cylinder(w, tw * 0.5, 0.15, shaft + 4.2, shaft + 4.2 + tw * 2.2, 4, rgba([0.3, 0.52, 0.42]));
    g.lod(Lod::Mid, |g| g.part(Matte).cylinder(w, 0.05, 0.05, shaft + 4.2 + tw * 2.2, shaft + 6.0 + tw * 2.2, 4, rgba([0.1, 0.1, 0.1])));
    let front = tr.front();
    front.decal(g, f, Wood, 0.0, 1.8, FRAME, 2.2, 3.4, [0.3, 0.16, 0.08]);
    // [r41-civic] TOWN HALL over the door in bronze letters, its lamps and
    // plaque, two steps up to it, the flags in front, the weather on the
    // stone (streaks under the cornices, pipes and dirt on the hall), the
    // square's furniture.
    ck::lettering(g, c, &front, 0.0, 4.25, FRAME + 0.04, (tw - 1.0).min(5.5), 0.5, "TOWN HALL", c.palette.bronze, false);
    ck::door_fittings(g, c, &front, 0.0, 2.2, 3.4, 0x5B0);
    ck::plaque(g, c, &front, 1.9, 1.7, 0.5);
    g.lod(Lod::Mid, |g| {
        front.bx(g, f, Stone, 0.0, 0.08, 0.6, Vec3::new(3.6, 0.16, 1.2), mul(stone, 0.92));
        front.bx(g, f, Stone, 0.0, 0.24, 0.3, Vec3::new(3.2, 0.16, 0.6), mul(stone, 0.95));
    });
    let lf = c.front_face(&c.lot_poly);
    ck::flags(g, c, &lf, 0.0, -1.4, 3, 2.6, 10.0);
    for (i, face) in hall.faces().iter().enumerate() {
        ck::coping_streaks(g, c, face, h, 0.9, ck::Wall::new(Stone, stone), 0x5B1 ^ (i as u64) << 8);
        if !face.is_front && face.len > 7.0 {
            ck::wall_services(g, c, face, h, 1.0, ck::Wall::new(Stone, stone), 0x5B2 ^ (i as u64) << 8);
        }
    }
    // Under the shaft's top only: a row under every band read as
    // slit windows up the shaft.
    for (i, face) in tr.faces().iter().enumerate() {
        ck::coping_streaks(g, c, face, shaft, 1.6, ck::Wall::new(Stone, mul(stone, 1.03)), 0x5B3 ^ (i as u64) << 8);
    }
    ck::forecourt_furniture(g, c, 2.4, Some(front.at(0.0, 3.0)), 0x5B4);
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
        // [r41-civic] Lit bay by bay after dark, dimmer and greener where
        // the planting stands thick against the glass: one even tan band
        // read as a lit wall, not a glasshouse.
        let from = g.get(Glow).colors.len();
        for k in 0..n {
            let t = -face.len * 0.5 + face.len * (k as f32 + 0.5) / n as f32;
            let key = (k as u64) ^ ((face.a.x.to_bits() as u64) << 8) ^ 0x6A5;
            let leaf = ck::h01(c, key);
            let lit = 0.35 + ck::h01(c, key ^ 0x51) * 0.4;
            let col = mul(mix([1.3, 1.1, 0.6], [0.55, 0.95, 0.45], leaf * 0.7), lit);
            face.decal(g, f, Glow, t, 3.2, 0.03, face.len / n as f32 - 0.16, 3.4, col);
        }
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
        tree(g, f, p, 6.0 + k as f32, 3.0, [0.35, 0.26, 0.16], [0.16, 0.36, 0.12]);
    }
    // [r41-civic] Beds of planting along the long sides (mid), the
    // gardeners' labels and green algae on the plinth (near), the roof
    // vents propped open, the path's furniture and the notice board.
    for (i, face) in wing.faces().iter().enumerate() {
        if face.len < 6.0 || distance_to_boundary(face.at(0.0, 1.6), &c.lot_poly) < 1.0 || !c.inside_local(face.at(0.0, 1.6)) {
            continue;
        }
        let n = ((face.len - 2.0) / 2.2) as i32;
        g.lod(Lod::Mid, |g| {
            for k in 0..n {
                let t = -face.len * 0.5 + 1.0 + (k as f32 + 0.5) * (face.len - 2.0) / n as f32;
                let (q0, q1) = (face.at(t - 1.0, 2.2), face.at(t + 1.0, 2.2));
                if !c.inside_local(q0) || !c.inside_local(q1) || distance_to_boundary(q0, &c.lot_poly) < 0.3 || distance_to_boundary(q1, &c.lot_poly) < 0.3 {
                    continue;
                }
                let hh = 0.4 + 0.5 * ck::h01(c, 0x5C0 ^ (i as u64) << 8 ^ k as u64);
                face.bx(g, f, Foliage, t, hh * 0.5, 1.4, Vec3::new(2.0, hh, 1.6), mul([0.2, 0.34, 0.14], 0.8 + 0.3 * ck::h01(c, 0x5C1 ^ k as u64)));
            }
        });
        g.lod(Lod::Near, |g| {
            for k in 0..((face.len / 1.3) as i32) {
                let t = -face.len * 0.5 + 0.65 + k as f32 * 1.3;
                face.decal(g, f, Rust, t, 0.45, 0.048, 0.5 + 0.4 * ck::h01(c, 0x5C2 ^ k as u64), 0.5, [0.16, 0.24, 0.12]);
            }
        });
    }
    g.lod(Lod::Near, |g| {
        let long_u = long;
        for k in 0..((len / 3.0) as i32) {
            let s = -len * 0.5 + 1.5 + k as f32 * 3.0;
            let p = if long_u { Vec2::new(c0.x + s, c0.y + wid * 0.16) } else { Vec2::new(c0.x + wid * 0.16, c0.y + s) };
            if p.distance(c0) < dr + 0.5 {
                continue;
            }
            let size = if long_u { Vec3::new(1.1, 0.06, 0.8) } else { Vec3::new(0.8, 0.06, 1.1) };
            f.bx(g, Glass, p.x, 5.5 + wid * 0.32 * 0.68 + 0.25, p.y, size, glass);
        }
    });
    ck::forecourt_furniture(g, c, 2.0, Some(wing.front().at(0.0, 3.0)), 0x5C3);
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
    let roof = if coin(rng, 0.5) { tin } else { rust };
    let rise = (hall.d().min(hall.w()) * 0.18).min(2.0);
    let along_u = hall.w() >= hall.d();
    super::brick::pitched(g, c, &hall, ph, rise, along_u, 0.6, roof, tin);
    // [r41-civic] The roof's timber seen from under it (mid): a tie beam
    // across the hall every 3 m with a king post up to a ridge beam, and
    // purlins along both slopes. From the street the roof's underside was
    // one dark sheet.
    g.lod(Lod::Mid, |g| {
        let timber = [0.34, 0.25, 0.16];
        let (len, span) = if along_u { (hall.w(), hall.d()) } else { (hall.d(), hall.w()) };
        let at = |a: f32, b: f32| if along_u { (hall.u0 + a, hall.v0 + b) } else { (hall.u0 + b, hall.v0 + a) };
        let size = |l: f32, h: f32, w: f32| if along_u { Vec3::new(w, h, l) } else { Vec3::new(l, h, w) };
        let bays = (len / 3.0).round().max(2.0) as i32;
        for i in 0..=bays {
            let a = (0.2 + (len - 0.4) * i as f32 / bays as f32).clamp(0.2, len - 0.2);
            let (u, v) = at(a, span * 0.5);
            f.bx(g, Wood, u, ph - 0.12, v, size(span - 0.2, 0.22, 0.16), timber);
            f.bx(g, Wood, u, ph + (rise - 0.2) * 0.5, v, size(0.14, rise - 0.2, 0.14), timber);
        }
        let (u, v) = at(len * 0.5, span * 0.5);
        f.bx(g, Wood, u, ph + rise - 0.22, v, size(0.16, 0.2, len - 0.2), timber);
        for frac in [0.25f32, 0.75] {
            let (u, v) = at(len * 0.5, span * frac);
            let y = ph + rise * (1.0 - (frac - 0.5).abs() * 2.0) - 0.2;
            f.bx(g, Wood, u, y, v, size(0.12, 0.14, len - 0.2), mul(timber, 0.9));
        }
    });
    // [r41-civic] A louvered lantern along the ridge, the smoke and heat of
    // the stalls let out under its own little roof (the market's roofline
    // from across the river); its slats near.
    let lan = if along_u { R::new(hall.u0 + 1.5, hall.u1 - 1.5, hall.c().y - 0.9, hall.c().y + 0.9) } else { R::new(hall.c().x - 0.9, hall.c().x + 0.9, hall.v0 + 1.5, hall.v1 - 1.5) };
    if lan.w().max(lan.d()) > 3.0 {
        let y0 = ph + rise - 0.25;
        for (u, v) in [(lan.u0, lan.v0), (lan.u1, lan.v0), (lan.u1, lan.v1), (lan.u0, lan.v1)] {
            f.bx(g, Wood, u + (lan.c().x - u).signum() * 0.08, y0 + 0.5, v + (lan.c().y - v).signum() * 0.08, Vec3::new(0.14, 1.0, 0.14), [0.3, 0.22, 0.14]);
        }
        super::brick::pitched(g, c, &lan.inset(-0.3), y0 + 1.0, 0.45, along_u, 0.2, mul(roof, 0.9), tin);
        g.lod(Lod::Near, |g| {
            for face in lan.faces() {
                if face.len < 2.0 {
                    continue;
                }
                for k in 0..3 {
                    face.decal(g, f, Wood, 0.0, y0 + 0.3 + k as f32 * 0.25, 0.0, face.len - 0.3, 0.1, [0.28, 0.2, 0.13]);
                }
            }
        });
    }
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
    // [r41-civic] The catwalk round the tank's foot with its railing (mid),
    // the tank's riveted hoops (near).
    g.lod(Lod::Mid, |g| {
        g.part(Metal).cylinder_capped(w, tr + 0.9, tr + 0.9, legs - 0.12, legs - 0.02, 16, true, true, rgba(mul(steel, 0.8)));
        g.part(Metal).cylinder(w, tr + 0.86, tr + 0.86, legs + 1.0, legs + 1.06, 16, rgba(steel));
        for k in 0..16 {
            let a = Vec2::from_angle(k as f32 / 16.0 * std::f32::consts::TAU) * (tr + 0.86);
            let d = f.dir3(a);
            g.part(Metal).cylinder(w + Vec2::new(d.x, d.z), 0.025, 0.025, legs - 0.02, legs + 1.04, 4, rgba(steel));
        }
    });
    g.lod(Lod::Near, |g| {
        for k in 1..4 {
            g.part(Metal).cylinder(w, tr + 0.02, tr + 0.02, legs + k as f32 * 1.37, legs + k as f32 * 1.37 + 0.06, 16, rgba([0.5, 0.48, 0.44]));
        }
    });
    g.part(Metal).cylinder_capped(w, tr, tr, legs, legs + 5.5, 16, true, false, rgba([0.62, 0.6, 0.56]));
    g.part(Metal).cylinder(w, tr + 0.1, 0.2, legs + 5.5, legs + 7.5, 16, rgba(rust));
    let from = g.get(Glow).colors.len();
    g.part(Glow).cylinder_capped(w, 0.35, 0.35, legs + 7.5, legs + 8.1, 8, true, true, rgba([2.6, 1.9, 0.8]));
    mark_glow(g, from, NIGHT_MARK);
    // [r41-civic] Produce and crates on the stalls, sacks and handcarts,
    // rubbish bags by the posts (near), a ladder up a leg of the tower and
    // rust run down its tank (mid / near).
    g.lod(Lod::Near, |g| {
        let fruit = [[0.75, 0.2, 0.1], [0.85, 0.6, 0.1], [0.3, 0.5, 0.15], [0.55, 0.15, 0.35], [0.9, 0.85, 0.5]];
        for k in 0..nst {
            let u = hall.u0 + 1.5 + k as f32 * 3.0;
            for (j, v) in [hall.v0 + 2.0, hall.v1 - 2.0].iter().enumerate() {
                for m in 0..4u64 {
                    let key = 0x5D0 ^ (k as u64) << 8 ^ (j as u64) << 4 ^ m;
                    let col = fruit[(ck::h01(c, key) * 5.0) as usize % 5];
                    f.bx(g, Matte, u - 0.8 + m as f32 * 0.53, 1.07, *v, Vec3::new(0.45, 0.12, 0.9), col);
                }
                if ck::h01(c, 0x5D1 ^ (k as u64) << 4 ^ j as u64) < 0.5 {
                    f.bx(g, Wood, u + 1.3, 0.2, *v + if j == 0 { -0.9 } else { 0.9 }, Vec3::new(0.5, 0.4, 0.4), [0.5, 0.38, 0.22]);
                    f.bx(g, Wood, u + 1.3, 0.6, *v + if j == 0 { -0.9 } else { 0.9 }, Vec3::new(0.5, 0.4, 0.4), [0.46, 0.35, 0.2]);
                }
            }
        }
    });
    for (i, (u, v)) in [(hall.u0, hall.v0), (hall.u1, hall.v1)].iter().enumerate() {
        let q = Vec2::new(u + (hall.c().x - u).signum() * 0.9, v + (hall.c().y - v).signum() * 0.9);
        if c.inside_local(q) {
            crate::props::bin_bags(g, f.to_world(q.x, q.y), 3, c.seed ^ 0x5D2 ^ i as u64);
        }
    }
    let lp = Vec2::new(p.x - k, p.y - k);
    if c.inside_local(lp) {
        g.lod(Lod::Mid, |g| {
            for s in [-0.2f32, 0.2] {
                g.part(Metal).beam(f.at(lp.x + s, 0.0, lp.y - 0.35), f.at(lp.x + s, legs, lp.y - 0.35), 0.04, rgba(steel));
            }
        });
        g.lod(Lod::Near, |g| {
            let mut y = 0.3;
            while y < legs {
                g.part(Metal).beam(f.at(lp.x - 0.2, y, lp.y - 0.35), f.at(lp.x + 0.2, y, lp.y - 0.35), 0.03, rgba(steel));
                y += 0.3;
            }
        });
    }
    g.lod(Lod::Near, |g| {
        for i in 0..10u64 {
            let a = ck::h01(c, 0x5D3 ^ i) * std::f32::consts::TAU;
            let len = 1.0 + 3.5 * ck::h01(c, 0x5D4 ^ i);
            let d = Vec2::new(a.cos(), a.sin());
            let at = f.at2(p + d * (tr + 0.03), legs + 5.5 - len * 0.5);
            let along = f.dir3(d.perp());
            g.part(Rust).decal(at, along, Vec3::Y, 0.25 + 0.3 * ck::h01(c, 0x5D5 ^ i), len, f.dir3(d), rgba(mul(c.palette.rust_stain, 0.8)));
        }
    });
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
        // [r41-civic] Each storey's timber its own shade, silvered more
        // low down where the weather reaches it.
        let timber = mix(mul(timber, 0.88 + 0.22 * ck::h01(c, 0x5E2 ^ k as u64)), [0.5, 0.49, 0.46], (0.35 - 0.04 * k as f32).max(0.0) * (0.5 + c.wear));
        block(g, c, Glass, &fr.inset(0.25), y0, y0 + fh - 0.35, mul(c.palette.glass_dark, 1.2));
        block(g, c, Wood, &fr, y0 + fh - 0.35, y0 + fh, timber);
        for face in fr.faces() {
            let n = (face.len / 2.4).floor().max(1.0) as i32;
            let bay = face.len / n as f32;
            // The slab edge's dark drip flashing (mid); a mullion down the
            // middle of each glass bay and its transom, set in front of the
            // glass between the posts (mid / near).
            g.lod(Lod::Mid, |g| {
                face.bx(g, f, Metal, 0.0, y0 + fh - 0.37, 0.02, Vec3::new(face.len + 0.04, 0.05, 0.05), [0.12, 0.12, 0.12]);
                for j in 0..n - 1 {
                    let t = -face.len * 0.5 + (j as f32 + 1.0) * bay;
                    face.bx(g, f, Metal, t, y0 + (fh - 0.35) * 0.5, -0.2, Vec3::new(0.06, fh - 0.35, 0.04), [0.16, 0.15, 0.14]);
                }
            });
            g.lod(Lod::Near, |g| {
                for j in 0..n {
                    let t = -face.len * 0.5 + (j as f32 + 0.5) * bay;
                    face.bx(g, f, Metal, t, y0 + 2.1, -0.2, Vec3::new(bay - 0.3, 0.05, 0.04), [0.16, 0.15, 0.14]);
                }
            });
            for j in 0..n {
                let t = -face.len * 0.5 + (j as f32 + 0.5) * bay;
                face.bx(g, f, Wood, t, y0 + fh * 0.5, 0.0, Vec3::new(0.28, fh - 0.35, 0.28), timber);
                if coin(rng, 0.55) {
                    // [r41-civic] The room's light between this post and the
                    // next, a few centimeters in front of the glass (the
                    // glass stands 25 cm in): it stood 27 cm proud of the
                    // posts and its last one ran out past the corner, a
                    // flat tan panel by day.
                    let from = g.get(Glow).colors.len();
                    if j + 1 < n {
                        face.decal(g, f, Glow, t + bay * 0.5, y0 + fh * 0.45, -0.25 + 0.031, (bay - 0.5).max(0.3), fh * 0.5, [1.3, 1.05, 0.65]);
                    }
                    mark_glow(g, from, WINDOW_LIGHT_MARK);
                }
            }
            // Planters along the slab's edge.
            g.lod(Lod::Mid, |g| face.bx(g, f, Foliage, 0.0, y0 + fh + 0.35, 0.35, Vec3::new(face.len - 0.4, 0.7, 0.6), leaf));
        }
    }
    let top = floors as f32 * fh;
    green_roof(g, c, &core.inset(0.5).poly(), top + 0.05);
    // [r41-civic] A glass balustrade round the roof garden on timber posts
    // (mid): the roofline's edge.
    g.lod(Lod::Mid, |g| {
        for face in core.faces() {
            face.bx(g, f, Glass, 0.0, top + 0.6, -0.15, Vec3::new(face.len - 0.3, 1.0, 0.03), mul(c.palette.glass_dark, 1.6));
            face.bx(g, f, Wood, 0.0, top + 1.12, -0.15, Vec3::new(face.len - 0.2, 0.06, 0.12), timber);
        }
    });
    let p = core.c();
    let w = f.to_world(p.x, p.y);
    g.part(Metal).cylinder(w, 0.25, 0.2, top, top + 9.0, 6, rgba([0.85, 0.85, 0.84]));
    for i in 0..3 {
        let a = i as f32 / 3.0 * std::f32::consts::TAU;
        g.part(Metal).beam(f.at(p.x, top + 9.0, p.y), f.at(p.x + a.cos() * 3.5, top + 9.0 + a.sin() * 3.5, p.y + 0.3), 0.25, rgba([0.9, 0.9, 0.88]));
    }
    // [r41-civic] Its foot: bike hoops full of bikes (an eco village rides),
    // a water butt and planters at the door, gray weathering on the timber
    // edges low down, the forecourt's furniture.
    let lf = c.front_face(&c.lot_poly);
    let along = f.dir3(lf.tangent);
    for s in [-1.0f32, 1.0] {
        let bp = lf.at(s * (lf.len * 0.25), -1.8);
        let ends = [lf.at(s * (lf.len * 0.25) - 2.4, -1.8), lf.at(s * (lf.len * 0.25) + 2.4, -1.8)];
        if [bp, ends[0], ends[1]].iter().all(|q| c.inside_local(*q) && distance_to_boundary(*q, &c.lot_poly) > 1.0) {
            crate::props::bike_hoops(g, f.to_world(bp.x, bp.y), Vec2::new(along.x, along.z), 4, 0.75, c.palette.steel, c.seed ^ s.to_bits() as u64);
        }
    }
    let cf = core.front();
    g.lod(Lod::Near, |g| {
        let wb = cf.at(cf.len * 0.5 - 0.9, 1.1);
        if c.inside_local(wb) && distance_to_boundary(wb, &c.lot_poly) > 0.5 {
            g.part(Matte).cylinder(f.to_world(wb.x, wb.y), 0.45, 0.45, 0.0, 1.1, 10, rgba([0.12, 0.25, 0.15]));
        }
        for (i, face) in core.faces().iter().enumerate() {
            for k in 0..((face.len / 2.4) as i32) {
                let t = -face.len * 0.5 + (k as f32 + 0.5) * 2.4;
                face.decal(g, f, Rust, t, 0.9, 0.15, 0.3, 1.6, mix(timber, [0.45, 0.45, 0.43], 0.6 + 0.2 * ck::h01(c, 0x5E0 ^ (i as u64) << 6 ^ k as u64)));
            }
        }
    });
    for s in [-1.0f32, 1.0] {
        let pp = cf.at(s * 2.4, 1.0);
        if c.inside_local(pp) {
            if distance_to_boundary(pp, &c.lot_poly) < 0.6 {
                continue;
            }
            crate::props::planter(g, f.to_world(pp.x, pp.y), 0.0, crate::props::Planter::Tub, 0.45, timber, leaf);
        }
    }
    ck::forecourt_furniture(g, c, 2.2, Some(cf.at(0.0, 3.0)), 0x5E1);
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
    let render = mul(pick(rng, &[[0.86, 0.78, 0.66], [0.76, 0.86, 0.88], [0.9, 0.8, 0.8]]), 1.0);
    block(g, c, Plaster, &wing, 0.0, h, render);
    let front = wing.front();
    // [r41-civic] Every window set deep in the render under its hood (they
    // were panes on the wall), the lobby's tall windows either side of the
    // door, windows down the sides and the back (blank before), the render
    // in patches with its cracks, a cornice under the parapet.
    let skin = ck::Wall::new(Plaster, render);
    let n = (front.len / 3.4).floor().max(1.0) as i32;
    for k in 1..floors {
        let y = k as f32 * fh;
        for j in 0..n {
            let t = -front.len * 0.5 + (j as f32 + 0.5) * front.len / n as f32;
            let lit = coin(rng, 0.6);
            front.glaze(g, c, t, y + fh * 0.5, PANE, 1.6, fh * 0.6, if lit { Pane::Lit([1.3, 1.05, 0.7]) } else { Pane::Dark });
            ck::deep_opening(g, c, &front, t, y + fh * 0.5, 1.6, fh * 0.6, 0.12, white, skin, !lit);
            if c.reach_out(&front) > 1.4 {
                g.lod(Lod::Mid, |g| balcony(g, c, &front, t, y, 2.4, 1.1, white, [0.5, 0.6, 0.65]));
            }
        }
    }
    for j in 0..n {
        let t = -front.len * 0.5 + (j as f32 + 0.5) * front.len / n as f32;
        if t.abs() < 3.4 {
            continue;
        }
        front.glaze(g, c, t, 1.45, PANE, 2.2, 2.1, Pane::Lit([1.2, 0.95, 0.65]));
        ck::deep_opening(g, c, &front, t, 1.45, 2.2, 2.1, 0.12, white, skin, false);
    }
    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 1.3;
    spec.h = 1.6;
    spec.spacing = 3.2;
    spec.sill = 0.9;
    spec.boarded = 0.0;
    spec.ac = 0.08;
    spec.frame = white;
    for (i, face) in wing.faces().iter().enumerate() {
        if !face.is_front && face.len > 4.0 {
            ck::deep_windows(g, c, rng, face, 0.0, floors, fh, &spec, skin, 0x5F3 ^ (i as u64) << 8);
        }
        ck::wall_finish(g, c, face, 0.0, h - 0.3, fh, skin, 0x5F4 ^ (i as u64) << 8);
    }
    cornice(g, c, &wing.poly(), h - 0.2, 0.3, 0.26, Plaster, mul(white, 0.95));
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
    // [r41-civic] Its name lit along the parapet over the street, the
    // canopy over the door with its lamps, the weather down the white
    // render, the promenade's furniture.
    let name = "LIGHTHOUSE HOTEL";
    ck::lettering(g, c, &front, 0.0, h + 0.45, 0.32, (front.len * 0.6).min(name.len() as f32 * 0.75), 0.7, name, [2.2, 1.8, 1.0], true);
    let door_t = 0.0;
    canopy(g, c, &front, door_t, fh - 0.3, 4.0, 2.2, [0.1, 0.25, 0.5]);
    ck::door_fittings(g, c, &front, door_t, 2.0, fh - 0.5, 0x5F0);
    for (i, face) in wing.faces().iter().enumerate() {
        ck::coping_streaks(g, c, face, h, fh * 0.5, ck::Wall::new(Plaster, render), 0x5F1 ^ (i as u64) << 8);
    }
    ck::forecourt_furniture(g, c, 2.0, Some(front.at(door_t, 3.0)), 0x5F2);
}
