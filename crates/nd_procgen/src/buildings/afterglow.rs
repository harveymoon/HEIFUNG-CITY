//! [r25-walled] Afterglow Mile's own buildings, homes included: the strip
//! that never sleeps, in a warm palette (amber, red, magenta) that sets it
//! apart from Neo Tokyo Heights' cold blues and cyans.
//!
//! - **Sign-covered venue tower** (a "zakkyo" building, Kabukicho and
//!   Dotonbori): narrow towers side by side along the frontage, one venue a
//!   floor, each floor's band of glass its own warm colour under a painted
//!   name board, a stacked blade of signs up the full height at the corner,
//!   a billboard on the roof. The boards are painted colour, so they read by
//!   day; their edges and the glass glow at night.
//! - **Karaoke tower**: the same, its floors rows of small lit rooms, a
//!   tall "KTV" blade and a lit crown.
//! - **Flats over bars** (homes): three to six floors of flats in warm brick
//!   and render, warm windows, small balconies; the ground floor bars with
//!   warm glass, name boards, lanterns and a red awning.
//!
//! Drawn only from Afterglow Mile's menus (`district::story_styles`).

use super::eatout::face_words;
use super::hk;
use super::kit::*;
use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

/// Made-up venue names.
const VENUES: [&str; 18] = [
    "VELVET 9",
    "NIGHTJAR",
    "AMBER ROOM",
    "KOI SAKE",
    "STAR KTV",
    "LUCKY 8",
    "CHERRY CLUB",
    "MIDNIGHT NOODLE",
    "ROSE BAR",
    "GOLDFISH",
    "SNACK MAMI",
    "LANTERN 3F",
    "HONEY",
    "RUBY LOUNGE",
    "MOTH",
    "PEACH KTV",
    "OWL BAR",
    "EMBER",
];
/// Warm lights: amber, red, magenta, rose, gold.
pub const WARM: [[f32; 3]; 5] = [[1.0, 0.55, 0.15], [1.0, 0.16, 0.12], [0.95, 0.2, 0.7], [1.0, 0.35, 0.45], [1.0, 0.78, 0.3]];
/// Painted board colours (by day) and their ink.
const PAINT: [([f32; 3], [f32; 3]); 5] = [
    ([0.62, 0.06, 0.08], [1.0, 0.88, 0.6]),
    ([0.85, 0.55, 0.06], [0.2, 0.04, 0.04]),
    ([0.55, 0.06, 0.4], [1.0, 0.9, 0.8]),
    ([0.92, 0.88, 0.8], [0.6, 0.06, 0.08]),
    ([0.08, 0.05, 0.06], [1.0, 0.6, 0.2]),
];
/// Dark warm walls.
const WALLS: [[f32; 3]; 4] = [[0.14, 0.09, 0.09], [0.18, 0.11, 0.1], [0.12, 0.1, 0.12], [0.22, 0.13, 0.1]];

fn warm(d: &mut impl Rng) -> [f32; 3] {
    WARM[d.random_range(0..WARM.len())]
}

/// Narrow venue towers along the frontage (`karaoke`: karaoke towers).
pub fn venue_towers(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, karaoke: bool) {
    let f = &c.frame;
    let poly = &c.poly;
    let (lo, hi) = bounds(poly);
    let (w, dpt) = (hi.x - lo.x, hi.y - lo.y);
    let mut d = hk::stream(c);
    // Towers 7-11 m wide, as many as the frontage holds.
    let n = ((w / 8.5) as usize).clamp(1, 4);
    let tw = w / n as f32;
    let fh = 3.4;
    let base = (c.floors as i32).max(if karaoke { 5 } else { 4 });
    // Painted words are costly (strokes): at most this many a building.
    let mut words = 10u32;
    for i in 0..n {
        let u0 = lo.x + tw * i as f32 + 0.15;
        let u1 = u0 + tw - 0.3;
        let depth = dpt.min(d.random_range(12.0..18.0));
        let cell = fit_inside(c, &rect((u0 + u1) * 0.5, lo.y + depth * 0.5, (u1 - u0) * 0.5, depth * 0.5));
        let floors = (base + d.random_range(-2..=3)).max(3);
        let h = floors as f32 * fh;
        let wall = mul(WALLS[d.random_range(0..WALLS.len())], 1.0 - 0.2 * c.wear);
        extrude(g, f, Panel, &cell, 0.0, h, wall);
        let front = c.front_face(&cell);
        // [r41-districts] How many warm windows each side wall (-u, +u)
        // gets: a side left blank keeps its painted sign (`venue_dress`).
        let mut side_lit = [0u32; 2];
        // Ground floor: an open bar front, warm glass and a board.
        face_band(g, c, &mut d, &front, 0.0, fh, true, &mut words);
        for k in 1..floors {
            let y = k as f32 * fh;
            if karaoke {
                // Rows of small rooms, each lit its own colour.
                let m = ((front.len / 1.6) as i32).clamp(2, 6);
                for j in 0..m {
                    let t = -front.len * 0.5 + (j as f32 + 0.5) * front.len / m as f32;
                    front.glaze(g, c, t, y + fh * 0.5, 0.04, front.len / m as f32 - 0.35, fh * 0.55, Pane::Lit(mul(warm(&mut d), 0.9)));
                }
            } else if k < 12 {
                face_band(g, c, &mut d, &front, y, fh, false, &mut words);
            } else {
                front.glaze(g, c, 0.0, y + fh * 0.45, 0.04, front.len - 0.6, fh * 0.5, Pane::Lit(mul(warm(&mut d), 0.5)));
            }
            // Side faces: a few warm windows.
            for side in c.faces(&cell).into_iter().filter(|s| !s.is_front && s.len > 3.0 && s.out.y.abs() < 0.5) {
                if d.random_bool(0.5) {
                    side_lit[(side.out.x > 0.0) as usize] += 1;
                    side.glaze(g, c, side.len * d.random_range(-0.3..0.3), y + fh * 0.5, 0.04, 1.2, 1.1, Pane::Lit(mul(warm(&mut d), 0.6)));
                }
            }
        }
        // The blade: a stack of signs up the corner, the full height.
        let corner = if d.random_bool(0.5) { front.len * 0.5 - 0.5 } else { -front.len * 0.5 + 0.5 };
        blade(g, c, &mut d, &front, corner, fh * 1.2, (h - 0.5).min(fh * 14.0), if karaoke { Some("KTV") } else { None }, &mut words);
        // A billboard on the roof, read from the street by day and night.
        roof_board(g, c, &mut d, &front, h, &mut words);
        parapet_bare(g, c, &cell, h, 0.6, 0.18, Panel, mul(wall, 0.8));
        hk::roof_clutter(g, c, &mut d, &cell, h, 0.6);
        venue_dress(g, c, &cell, &front, floors, fh, i as u64, (i > 0, i + 1 < n), side_lit);
        hk::roof_huts(g, c, &cell, h);
        let _ = rng;
    }
}

/// [r41-districts] What a real zakkyo building has round its signs: a slab
/// edge at every floor and mullions in the glass (the front), AC
/// condensers stacked up the side walls on brackets with their pipes, a few
/// small side windows with grilles, a steel fire stair down the back, and
/// grime. From the tower's own stream (the signs' `d` runs as before).
///
/// `next` says whether another tower of the row stands on the -u and the +u
/// side: 0.3 m off, so nothing hangs on a side wall that faces it.
/// `side_lit`: the warm windows the signs' stream put on each side wall.
#[allow(clippy::too_many_arguments)]
fn venue_dress(g: &mut Geometry, c: &Ctx, cell: &[Vec2], front: &Face, floors: i32, fh: f32, i: u64, next: (bool, bool), side_lit: [u32; 2]) {
    let f = &c.frame;
    let mut r = nd_sim::rng_for(c.seed ^ (i + 1).wrapping_mul(0x9E37), 0x41_A6);
    let slab = mul([0.32, 0.3, 0.29], 1.0 - 0.3 * c.wear);
    g.lod(Lod::Mid, |g| {
        for k in 1..=floors {
            front.bx(g, f, Concrete, 0.0, k as f32 * fh - 0.09, 0.07, Vec3::new(front.len - 0.02, 0.18, 0.14), slab);
        }
    });
    let gw = front.len - 0.6;
    let n = (gw / 1.3).floor() as i32;
    g.lod(Lod::Near, |g| {
        for k in 0..floors {
            let y = k as f32 * fh + fh * 0.42;
            for j in 1..n {
                let t = -gw * 0.5 + j as f32 * gw / n as f32;
                front.decal(g, f, Matte, t, y, 0.052, 0.06, fh * 0.5, [0.08, 0.07, 0.07]);
            }
            front.decal(g, f, Matte, 0.0, y + fh * 0.25 - 0.03, 0.052, gw, 0.06, [0.08, 0.07, 0.07]);
        }
    });
    for side in c.faces(cell).into_iter().filter(|s| !s.is_front && s.len > 3.0) {
        let back = side.out.y > 0.5;
        if back {
            if floors > 2 && c.reach_out(&side) > 1.6 && [-2.3f32, 2.3].iter().all(|&dt| c.inside_local(side.at(side.len * 0.2 + dt, 1.3))) {
                fire_escape(g, c, &mut r, &side, side.len * 0.2, 0.0, floors, fh);
            }
            hk::pipe_run(g, c, &mut r, &side, -side.len * 0.35, 0.0, floors as f32 * fh, fh, 2);
        } else if (if side.out.x < 0.0 { next.0 } else { next.1 }) || c.reach_out(&side) <= 0.6 {
            // (fix) A side wall 0.3 m from the next tower's, or on the lot
            // line: no room for condensers or windows.
        } else if (side_lit[(side.out.x > 0.0) as usize] as f32 * 1.32) < 0.02 * side.len * floors as f32 * fh {
            // [r41-districts third pass] A side wall the signs' stream left
            // blank (next to no windows) stays blank, as on main: a big
            // blank wall gets its painted sign or scar (`flank::dress`),
            // which the condensers and windows had covered (VenueTower v0's
            // side wall sign).
            continue;
        } else {
            // Condensers stacked up the side, one or two a floor.
            let tt = side.len * r.random_range(-0.3..0.3);
            g.lod(Lod::Near, |g| {
                for k in 1..floors {
                    if !coin(&mut r, 0.7) {
                        continue;
                    }
                    let y = k as f32 * fh + 0.5;
                    let col = mul([0.78, 0.77, 0.72], 1.0 - 0.35 * c.wear);
                    hk::wall_box(g, c, Metal, &side, tt, y, 0.05, Vec3::new(0.8, 0.55, 0.32), col);
                    side.decal(g, f, Matte, tt + 0.1, y, 0.385, 0.42, 0.4, DARK);
                    for s in [-0.3f32, 0.3] {
                        side.bx(g, f, Matte, tt + s, y - 0.3, 0.2, Vec3::new(0.035, 0.035, 0.4), mul(c.palette.steel, 0.4));
                    }
                }
                // Their pipes in one trunk down to the street.
                side.bx(g, f, Metal, tt - 0.55, floors as f32 * fh * 0.5, 0.08, Vec3::new(0.16, floors as f32 * fh, 0.12), [0.7, 0.7, 0.68]);
            });
            // A small window a floor with a grille, some lit.
            for k in 1..floors {
                if !coin(&mut r, 0.45) {
                    continue;
                }
                let t = side.len * r.random_range(-0.35..0.35);
                if (t - tt).abs() < 1.3 {
                    continue;
                }
                let y = k as f32 * fh + fh * 0.55;
                let pane = if coin(&mut r, c.lit_chance()) { Pane::Lit(mul(WARM[r.random_range(0..WARM.len())], 0.55)) } else { Pane::Dark };
                side.glaze(g, c, t, y, 0.04, 0.7, 0.8, pane);
                // [r41-districts] Set deep in the side wall, on a cast sill.
                deep_window(g, c, &side, t, y, 0.7, 0.8, 0.06, (Matte, [0.5, 0.5, 0.48]), Some([0.55, 0.54, 0.5]), Head::None);
                g.lod(Lod::Near, |g| {
                    for b in [-0.2f32, 0.0, 0.2] {
                        side.bx(g, f, Matte, t + b, y, 0.08, Vec3::new(0.025, 0.85, 0.025), CHARCOAL);
                    }
                });
            }
        }
        grime(g, c, &mut r, &side, 0.0, floors as f32 * fh, 1.5);
    }
}

/// One floor's front: a band of warm glass, a painted name board over it
/// with lit edges (the ground floor's bar has a door and lanterns).
fn face_band(g: &mut Geometry, c: &Ctx, d: &mut nd_sim::SimRng, face: &Face, y: f32, fh: f32, street: bool, words: &mut u32) {
    let f = &c.frame;
    let glow = warm(d);
    let gw = face.len - 0.6;
    face.glaze(g, c, 0.0, y + fh * 0.42, 0.04, gw, fh * 0.5, Pane::Lit(mul(glow, 0.75)));
    let (bg, ink) = PAINT[d.random_range(0..PAINT.len())];
    let by = y + fh * 0.84;
    let bw = gw.min(7.0);
    face.bx(g, f, Panel, 0.0, by, 0.1, Vec3::new(bw, 0.62, 0.12), bg);
    let name = VENUES[d.random_range(0..VENUES.len())];
    if *words > 0 {
        *words -= 1;
        face_words(g, c, face, 0.0, by, 0.17, bw * 0.85, 0.42, name, Matte, ink, 0.15, 0.0);
    }
    face.bx(g, f, Glow, 0.0, by - 0.33, 0.17, Vec3::new(bw, 0.04, 0.04), mul(glow, 1.4));
    if street && c.inside_local(face.at(-gw * 0.3, 0.5)) {
        // A door, two lanterns either side, a cloth over it.
        face.decal(g, f, Matte, -gw * 0.3, fh * 0.45, 0.05, 1.0, 2.1, [0.04, 0.02, 0.02]);
        g.lod(Lod::Near, |g| {
            for s in [-0.8f32, 0.8] {
                let p = f.at2(face.at(-gw * 0.3 + s, 0.35), 0.0);
                g.part(Glow).cylinder_capped(Vec2::new(p.x, p.z), 0.16, 0.16, 2.0, 2.5, 8, true, true, rgba(mul([1.0, 0.25, 0.12], 1.6)));
            }
        });
        face.bx(g, f, Tarp, -gw * 0.3, 2.65, 0.3, Vec3::new(1.4, 0.5, 0.04), [0.55, 0.05, 0.08]);
    }
}

/// A stacked blade of signs up the face at `t`, standing out 0.9 m: boxes
/// of painted colour with lit edges; `word` painted on the lowest ones.
#[allow(clippy::too_many_arguments)]
fn blade(g: &mut Geometry, c: &Ctx, d: &mut nd_sim::SimRng, face: &Face, t: f32, y0: f32, y1: f32, word: Option<&str>, words: &mut u32) {
    let f = &c.frame;
    let mut y = y0;
    let side = Face::new(face.at(t, 0.0), face.at(t, 1.0), face.tangent);
    while y < y1 - 0.8 {
        let hh = d.random_range(1.2..2.6f32).min(y1 - y);
        let (bg, ink) = PAINT[d.random_range(0..PAINT.len())];
        let glow = warm(d);
        let mid = y + hh * 0.5;
        face.bx(g, f, Panel, t, mid, 0.5, Vec3::new(0.22, hh - 0.1, 0.9), bg);
        // Lit edges on the street side.
        face.bx(g, f, Glow, t, mid, 0.96, Vec3::new(0.24, hh - 0.1, 0.03), mul(glow, 1.5));
        // A name on both faces, letters turned to run down.
        if *words > 0 {
            *words -= 1;
            for s in [side, side.reversed()] {
                let name = word.unwrap_or(VENUES[d.random_range(0..VENUES.len())]);
                let short: String = name.chars().filter(|ch| *ch != ' ').take(3).collect();
                face_words(g, c, &s, 0.0, mid, 0.12, 0.75, hh * 0.3, &short, Matte, ink, 0.18, 0.0);
            }
        }
        y += hh;
    }
}

/// A billboard frame on the roof facing the street, its board painted and
/// lit along the bottom.
fn roof_board(g: &mut Geometry, c: &Ctx, d: &mut nd_sim::SimRng, face: &Face, h: f32, words: &mut u32) {
    if !d.random_bool(0.6) {
        return;
    }
    let f = &c.frame;
    let w = (face.len - 1.0).clamp(3.0, 9.0);
    let bh = d.random_range(2.0..3.5f32);
    let (bg, ink) = PAINT[d.random_range(0..PAINT.len())];
    for s in [-0.4f32, 0.4] {
        face.bx(g, f, Metal, w * s, h + 0.8, -1.2, Vec3::new(0.15, 1.6, 0.15), [0.12, 0.12, 0.12]);
    }
    face.bx(g, f, Panel, 0.0, h + 1.6 + bh * 0.5, -1.0, Vec3::new(w, bh, 0.2), bg);
    let name = VENUES[d.random_range(0..VENUES.len())];
    if *words > 0 {
        *words -= 1;
        face_words(g, c, face, 0.0, h + 1.6 + bh * 0.5, -0.88, w * 0.85, bh * 0.5, name, Matte, ink, 0.16, 0.0);
    }
    face.bx(g, f, Glow, 0.0, h + 1.55, -0.85, Vec3::new(w, 0.06, 0.06), mul(warm(d), 1.6));
}

/// Flats over bars: three to six floors of homes in warm brick and render,
/// a bar on the ground floor.
pub fn bar_flats(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let poly = &c.poly;
    let (lo, hi) = bounds(poly);
    let mut d = hk::stream(c);
    let fh = c.fh().min(3.1);
    let floors = (c.floors as i32).clamp(3, 7);
    let w = hi.x - lo.x;
    // One or two narrow buildings on the frontage, the back a yard.
    let n = if w > 16.0 { 2 } else { 1 };
    let bw = w / n as f32;
    for i in 0..n {
        let u0 = lo.x + bw * i as f32 + 0.1;
        let u1 = u0 + bw - 0.2;
        let depth = (hi.y - lo.y).min(d.random_range(10.0..15.0));
        let cell = fit_inside(c, &rect((u0 + u1) * 0.5, lo.y + depth * 0.5, (u1 - u0) * 0.5, depth * 0.5));
        let fl = (floors + d.random_range(-1..=1)).max(3);
        let h = fl as f32 * fh;
        let (s, col) = match d.random_range(0..3) {
            0 => (Brick, mul([0.42, 0.2, 0.16], 1.0 - 0.2 * c.wear)),
            1 => (Plaster, mul([0.55, 0.36, 0.28], 1.0 - 0.2 * c.wear)),
            _ => (Plaster, mul([0.36, 0.2, 0.24], 1.0 - 0.2 * c.wear)),
        };
        extrude(g, f, s, &cell, 0.0, h, col);
        let front = c.front_face(&cell);
        let mut words = 3u32;
        face_band(g, c, &mut d, &front, 0.0, fh, true, &mut words);
        // The bar's awning.
        if c.inside_local(front.at(-front.len * 0.5 + 0.3, 1.5)) && c.inside_local(front.at(front.len * 0.5 - 0.3, 1.5)) {
            g.lod(Lod::Mid, |g| hk::awning(g, c, &front, 0.0, fh * 0.95, front.len - 0.6, 1.4, [0.6, 0.08, 0.1], Some([0.9, 0.55, 0.1])));
        }
        // Flats: warm windows two a floor, small balconies with rails.
        for k in 1..fl {
            let y = k as f32 * fh + fh * 0.5;
            let m = ((front.len / 2.6) as i32).max(1);
            for j in 0..m {
                let t = -front.len * 0.5 + (j as f32 + 0.5) * front.len / m as f32;
                let lit = d.random_bool(c.lit_chance() as f64);
                let pane = if lit { Pane::Lit(mul([1.0, 0.62, 0.3], d.random_range(0.5..0.9))) } else { Pane::Dark };
                front.glaze(g, c, t, y, 0.04, 1.1, 1.3, pane);
                // [r41-districts] Set into the wall with a sill, the frames
                // a different paint flat by flat.
                let fc = [[0.82, 0.8, 0.74], [0.2, 0.16, 0.14], [0.45, 0.12, 0.1]][(nd_sim::hash::mix(c.seed, (k * 16 + j) as u64) % 3) as usize];
                deep_window(g, c, &front, t, y, 1.1, 1.3, 0.08, (Matte, fc), Some(mul(col, 1.15)), Head::None);
                if d.random_bool(0.4) {
                    g.lod(Lod::Mid, |g| {
                        front.bx(g, f, Concrete, t, y - 0.75, 0.45, Vec3::new(1.6, 0.12, 0.9), mul(col, 0.8));
                        // [r41-districts] A railing of bars, not a sheet: a top
                        // rail, posts and balusters.
                        let rail = [0.12, 0.1, 0.1];
                        front.bx(g, f, Metal, t, y + 0.25, 0.86, Vec3::new(1.6, 0.05, 0.05), rail);
                        front.bx(g, f, Metal, t, y - 0.6, 0.86, Vec3::new(1.6, 0.04, 0.04), rail);
                        for b in 0..7 {
                            front.bx(g, f, Metal, t - 0.75 + b as f32 * 0.25, y - 0.17, 0.86, Vec3::new(0.025, 0.85, 0.025), rail);
                        }
                        // The returns to the wall: a top rail and two balusters a side.
                        for e in [-0.78f32, 0.78] {
                            front.bx(g, f, Metal, t + e, y + 0.25, 0.45, Vec3::new(0.03, 0.03, 0.84), rail);
                            for dd in [0.2f32, 0.5] {
                                front.bx(g, f, Metal, t + e, y - 0.17, dd, Vec3::new(0.025, 0.85, 0.025), rail);
                            }
                        }
                    });
                }
            }
            if k == 1 && d.random_bool(0.6) {
                // A small hanging sign for the bar, lit.
                let p = front.len * 0.5 - 0.4;
                front.bx(g, f, Panel, p, y, 0.6, Vec3::new(0.12, 1.3, 0.8), PAINT[d.random_range(0..PAINT.len())].0);
                front.bx(g, f, Glow, p, y, 1.02, Vec3::new(0.14, 1.3, 0.03), mul(warm(&mut d), 1.4));
            }
        }
        for side in c.faces(&cell).into_iter().filter(|s| !s.is_front && s.len > 3.0) {
            grime(g, c, rng, &side, 0.0, h, 1.0);
        }
        // [r41-districts] A downpipe at each front corner, a rust run where
        // it leaks, and the bar's extract duct up the side.
        let mut r = nd_sim::rng_for(c.seed ^ (i as u64 + 1), 0x41_BF);
        g.lod(Lod::Mid, |g| {
            for e in [-1.0f32, 1.0] {
                front.bx(g, f, Metal, e * (front.len * 0.5 - 0.15), h * 0.5, 0.08, Vec3::new(0.12, h, 0.12), [0.18, 0.16, 0.15]);
            }
        });
        // (fix) Not on a side wall facing the other building of the pair,
        // 0.2 m off.
        let open = |s: &Face| if s.out.x < 0.0 { i == 0 } else { i + 1 == n };
        if let Some(side) = c.faces(&cell).into_iter().find(|s| !s.is_front && s.len > 3.0 && s.out.y.abs() < 0.5 && open(s) && c.reach_out(s) > 0.6) {
            let t = side.len * r.random_range(-0.2..0.3);
            g.lod(Lod::Mid, |g| {
                side.bx(g, f, Metal, t, (h + 1.2) * 0.5 + 0.6, 0.3, Vec3::new(0.45, h + 0.6, 0.45), mul(c.palette.steel, 0.75 - 0.2 * c.wear));
            });
        }
        g.lod(Lod::Near, |g| laundry_poles(g, c, rng, &front, fh, fl - 1, fh, 0.15));
        parapet_bare(g, c, &cell, h, 0.7, 0.2, s, mul(col, 0.85));
        hk::roof_clutter(g, c, &mut d, &cell, h, 0.7);
        hk::roof_huts(g, c, &cell, h);
    }
}
