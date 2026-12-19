//! [r25-walled] The Walled Quarter's own buildings: dark and scary, lots
//! of wires (Harvey 2026-12-01).
//!
//! - **Fused perimeter block** (homes): the lot built out to its edges as
//!   one wall of flats of mismatched heights, cut through by a narrow dark
//!   alley (1.6-2.8 m, docs/scale: alleys 1.5-3 m) with cables zigzagging
//!   over it and a dim tube on the wall; walkways join the roofs across the
//!   alley and a bridge crosses it half way up; caged balconies on every
//!   floor, air-con units with dark drip stains under them, cable bundles
//!   down the front, water tanks and an antenna forest on the roofs.
//! - **Clinic and workshop row** (shops and nights out): the same fused
//!   block, lower, its ground floor open workshops and clinics under
//!   stacked hand-painted boards (made-up names), roller shutters half up.
//!
//! Drawn only from the Walled Quarter's menus (`district::story_styles`),
//! never in the plain city. Everything comes from the building's seed; the
//! Hong Kong detail kit (`hk.rs`) draws the windows, cages and shops.

use super::eatout::face_words;
use super::hk;
use super::kit::*;
use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

/// Made-up names for the hand-painted boards.
const BOARDS: [&str; 16] = [
    "DR LAU CLINIC", "WING ON DENTAL", "KAM KEE TOOLS", "HOP SHING RADIO", "TAT FAT METAL", "LUCKY KEY CUT", "MAN YEE NOODLE", "SUN KWONG TAILOR", "CHEUNG BONE SETTER", "FOOK LAM TV REPAIR", "YAT SING PRESS", "HING WO WELDING", "KWAN HERBS", "DR SO EYES", "PO KEE PLASTICS", "ON LEE LOCKS",
];

/// Board colours: faded yellow, red, cream, green, blue; and the ink on each.
const BOARD_COLS: [([f32; 3], [f32; 3]); 5] = [
    ([0.72, 0.6, 0.16], [0.08, 0.05, 0.04]),
    ([0.58, 0.1, 0.07], [0.9, 0.86, 0.72]),
    ([0.8, 0.78, 0.7], [0.55, 0.08, 0.06]),
    ([0.12, 0.32, 0.2], [0.9, 0.86, 0.72]),
    ([0.12, 0.2, 0.42], [0.9, 0.86, 0.72]),
];

/// Dark stained concrete, dirty tile and old paint.
const WALLS: [[f32; 3]; 5] = [[0.34, 0.33, 0.3], [0.4, 0.37, 0.32], [0.3, 0.33, 0.32], [0.42, 0.4, 0.36], [0.36, 0.32, 0.3]];

/// The fused perimeter block (`trade` false) or the clinic and workshop
/// row (`trade` true).
pub fn fused_block(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, trade: bool) {
    let f = &c.frame;
    let fh = c.fh().min(2.85);
    let poly = &c.poly;
    let (lo, hi) = bounds(poly);
    let (w, dpt) = (hi.x - lo.x, hi.y - lo.y);
    let mut d = hk::stream(c);
    // Up to 14 storeys round the building's own, as the Kowloon Walled
    // City's blocks stood (10-14).
    let base = if trade { (c.floors as i32).clamp(2, 6) } else { (c.floors as i32).clamp(4, 14) };
    // The alley through the block: open to the street, the full depth.
    let alley = (w > 11.0).then(|| (lo.x + w * d.random_range(0.35..0.65), d.random_range(1.6..2.8)));
    let mut spans: Vec<(f32, f32)> = match alley {
        Some((au, aw)) => vec![(lo.x, au - aw * 0.5), (au + aw * 0.5, hi.x)],
        None => vec![(lo.x, hi.x)],
    };
    spans.retain(|(a, b)| b - a > 2.5);
    // Front and back masses (fused, mismatched heights) on a deep lot.
    let split_v = (dpt > 16.0).then(|| lo.y + dpt * d.random_range(0.45..0.6));
    let mut cells: Vec<(Vec<Vec2>, i32)> = Vec::new();
    for (a, b) in &spans {
        let vs: Vec<(f32, f32)> = match split_v {
            Some(m) => vec![(lo.y, m), (m, hi.y)],
            None => vec![(lo.y, hi.y)],
        };
        for (k, (v0, v1)) in vs.into_iter().enumerate() {
            let cell = fit_inside(c, &rect((a + b) * 0.5, (v0 + v1) * 0.5, (b - a) * 0.5, (v1 - v0) * 0.5));
            let floors = (base + d.random_range(-2..=2) + if k == 1 { d.random_range(0..=3) } else { 0 }).clamp(2, 16);
            cells.push((cell, floors));
        }
    }
    if cells.is_empty() {
        return;
    }
    let wall = |d: &mut nd_sim::SimRng| -> (Surface, [f32; 3]) {
        let col = WALLS[d.random_range(0..WALLS.len())];
        let s = [WornConcrete, WornPlaster, WornConcrete, WornPanel][d.random_range(0..4)];
        (s, mul(col, 1.0 - 0.25 * c.wear))
    };
    let cages = if trade { 0.25 } else { 0.55 };
    let dress = hk::FlatDress { more_ac: 0.5, ledge_below: false, deep: false };
    let in_alley = |face: &Face| alley.is_some_and(|(au, aw)| (face.mid().x - au).abs() < aw * 0.5 + 0.3 && face.out.x.abs() > 0.7);
    for (cell, floors) in cells.iter() {
        let h = *floors as f32 * fh;
        let (s, col) = wall(&mut d);
        extrude(g, f, s, cell, 0.0, h, col);
        for face in c.faces(cell) {
            let outer = face_is_outer(&face, poly);
            let alley_face = in_alley(&face);
            if face.len < 2.0 || !(outer || alley_face) {
                continue;
            }
            if face.is_front {
                if trade {
                    workshop_fronts(g, c, &mut d, &face, fh);
                } else {
                    c.signs.dry(|| storefront(&mut Geometry::default(), c, rng, &face, 0.0, fh));
                    hk::shops(g, c, &mut d, &face, 0.0, fh);
                }
                boards(g, c, &mut d, &face, fh, *floors);
            }
            // Caged balconies on the street front (cages on the sides would
            // hang over the next lot), air-con on every face.
            hk::flat_windows(g, c, rng, &face, fh, floors - 1, fh, if alley_face { 2.2 } else { 1.6 }, 0.35, if face.is_front { cages } else { 0.0 }, dress);
            // [r41-homes] (third pass) The windows set into the wall from
            // a few blocks off (not down the alley: nobody sees it from
            // there, and the block's triangles go where they are seen).
            if outer {
                flat_depth(g, c, &face, fh, floors - 1, fh, if alley_face { 2.2 } else { 1.6 }, col);
            }
            drips(g, c, &mut d, &face, fh, *floors);
            grime(g, c, rng, &face, 0.0, h, 3.0);
            if outer {
                wall_patches(g, c, &face, s, col, h, fh, *floors, if alley_face { 2.2 } else { 1.6 });
                if face.is_front {
                    g.lod(Lod::Near, |g| laundry_poles(g, c, rng, &face, fh, floors - 1, fh, 0.35));
                }
                graffiti(g, c, rng, &face, 0.0, fh * 1.3, 1.5 + c.wear);
                cable_bundles(g, c, &mut d, &face, h, fh);
            }
        }
        parapet_bare(g, c, cell, h, 0.8, 0.2, s, mul(col, 0.85));
        // [r41-homes] (fourth pass) The roof sealed in bitumen felt, with
        // its seams, patches, ponding and drains: from a few blocks off
        // the roofs are most of what a block of these shows.
        felt_roof(g, c, cell, h, 0.2);
        // [r41-homes] (fourth pass) What the antennas and the roof clutter
        // stand on: the hut keeps off it as off the tanks.
        let marks = (g.parts.iter().map(|m| m.positions.len()).collect::<Vec<_>>(), g.detail_marks());
        g.lod(Lod::Mid, |g| antenna_forest(g, c, rng, &offset_poly(cell, 0.4), h, 1.0));
        hk::roof_clutter(g, c, &mut d, cell, h, 0.8);
        let clutter = roof_points_since(g, c, &marks.0, &marks.1, h);
        // Water tanks on the roof.
        let (clo, chi) = bounds(cell);
        let mut tanks = Vec::new();
        for k in 0..d.random_range(1..=3) {
            let p = Vec2::new(clo.x + (chi.x - clo.x) * (0.25 + 0.25 * k as f32), clo.y + (chi.y - clo.y) * d.random_range(0.3..0.7));
            if c.inside_local(p) {
                water_tank(g, f, p, h, 0.7, 1.4, Surface::Metal, [0.22, 0.3, 0.42]);
                tanks.push(p);
            }
        }
        if !trade {
            roof_hut(g, c, cell, h, col, &tanks, &clutter);
        }
    }
    // Walkways over the alley: at the lower roof of each pair, and a bridge
    // half way up.
    if let Some((au, aw)) = alley.filter(|_| spans.len() == 2) {
        let rows = if split_v.is_some() { 2 } else { 1 };
        for r in 0..rows {
            let (Some(left), Some(right)) = (cells.get(r), cells.get(r + rows)) else { continue };
            let (l_lo, l_hi) = bounds(&left.0);
            let v = (l_lo.y + l_hi.y) * 0.5;
            let top = (left.1.min(right.1)) as f32 * fh;
            for y in [top, ((left.1.min(right.1) / 2).max(2)) as f32 * fh] {
                if !(c.inside_local(Vec2::new(au - aw * 0.5 - 0.1, v - 0.7)) && c.inside_local(Vec2::new(au + aw * 0.5 + 0.1, v + 0.7)) && c.inside_local(Vec2::new(au - aw * 0.5, v + 0.7)) && c.inside_local(Vec2::new(au + aw * 0.5, v - 0.7))) {
                    continue;
                }
                let a = f.at(au - aw * 0.5 - 0.1, y + 0.1, v);
                let b = f.at(au + aw * 0.5 + 0.1, y + 0.1, v);
                g.part(Rust).slab(a, b, 1.3, 0.15, rgba([0.28, 0.17, 0.12]));
                g.lod(Lod::Near, |g| {
                    for side in [-0.6f32, 0.6] {
                        let o = f.dir3(Vec2::new(0.0, side));
                        g.part(Metal).beam(a + o + Vec3::Y * 1.0, b + o + Vec3::Y * 1.0, 0.05, rgba([0.2, 0.2, 0.19]));
                    }
                });
            }
            // Cables zigzagging over the alley, and a dim tube on its wall.
            g.lod(Lod::Mid, |g| {
                for k in 0..7 {
                    let y = fh * (1.3 + k as f32 * 0.9) + d.random_range(0.0..0.8);
                    let (v0, v1) = (l_lo.y + d.random_range(0.0..(l_hi.y - l_lo.y)), l_lo.y + d.random_range(0.0..(l_hi.y - l_lo.y)));
                    if !(c.inside_local(Vec2::new(au - aw * 0.5, v0)) && c.inside_local(Vec2::new(au + aw * 0.5, v1))) {
                        continue;
                    }
                    let a = f.at(au - aw * 0.5, y, v0);
                    let b = f.at(au + aw * 0.5, y + d.random_range(-0.6..0.6), v1);
                    g.part(Matte).wire(a, b, d.random_range(0.15..0.5), 0.03, rgba([0.03, 0.03, 0.03]));
                }
            });
            let tube = f.at(au - aw * 0.5 + 0.12, fh * 1.1, v);
            let dv = f.dir3(Vec2::new(0.0, 0.5));
            if c.inside_local(Vec2::new(au, v)) {
                g.part(Glow).tube(tube - dv, tube + dv, 0.03, 4, rgba([0.55, 0.75, 0.66]));
            }
        }
        // The alley's floor: dark and wet.
        let (v0, v1) = (lo.y, hi.y);
        let floor = fit_inside(c, &rect(au, (v0 + v1) * 0.5, aw * 0.5, (v1 - v0) * 0.5));
        extrude(g, f, WornConcrete, &floor, 0.0, 0.03, [0.12, 0.12, 0.12]);
    }
}

/// Stacked hand-painted boards up the front: clinics, dentists, workshops,
/// a tailor and a bone-setter, each a board of its own colour with its
/// name painted on (made-up names).
fn boards(g: &mut Geometry, c: &Ctx, d: &mut nd_sim::SimRng, face: &Face, fh: f32, floors: i32) {
    let f = &c.frame;
    let n = d.random_range(2..=5).min(floors);
    let t0 = face.len * d.random_range(-0.3..0.3);
    for k in 0..n {
        let (bg, ink) = BOARD_COLS[d.random_range(0..BOARD_COLS.len())];
        let bw = d.random_range(1.8..3.2f32).min(face.len - 0.6);
        if bw < 1.2 {
            return;
        }
        let y = fh * 1.15 + k as f32 * fh * 0.95 + 0.4;
        let t = t0 + d.random_range(-0.4..0.4);
        face.bx(g, f, WornPanel, t, y, 0.12, Vec3::new(bw, 0.75, 0.08), mul(bg, 1.0 - 0.3 * c.wear));
        let name = BOARDS[d.random_range(0..BOARDS.len())];
        face_words(g, c, face, t, y, 0.17, bw * 0.88, 0.42, name, Matte, ink, 0.13, 0.15 * c.wear);
        // One in three lit by a bare tube over it.
        if d.random_bool(0.35) {
            face.bx(g, f, Glow, t, y + 0.45, 0.2, Vec3::new(bw * 0.6, 0.04, 0.04), [0.6, 0.8, 0.7]);
        }
    }
}

/// Open workshops and clinics: dark openings, roller shutters half up,
/// a lit counter, a bench and crates on the pavement edge of the lot.
fn workshop_fronts(g: &mut Geometry, c: &Ctx, d: &mut nd_sim::SimRng, face: &Face, fh: f32) {
    let f = &c.frame;
    let n = ((face.len / 3.6) as i32).max(1);
    let step = face.len / n as f32;
    for i in 0..n {
        let t = -face.len * 0.5 + (i as f32 + 0.5) * step;
        let w = step - 0.4;
        let up = d.random_range(0.5..1.0f32);
        face.decal(g, f, Matte, t, fh * 0.45, 0.02, w, fh * 0.85, [0.03, 0.03, 0.03]);
        // The shutter, rolled up to `up`.
        face.bx(g, f, WornMetal, t, fh * 0.9 - (1.0 - up) * fh * 0.4, 0.08, Vec3::new(w, (1.0 - up) * fh * 0.8 + 0.2, 0.06), [0.42, 0.42, 0.4]);
        if d.random_bool(0.7) {
            let col = [[0.9, 0.95, 0.85], [1.0, 0.7, 0.35], [0.7, 0.95, 0.9]][d.random_range(0..3)];
            face.decal(g, f, Glow, t, fh * 0.35, 0.03, w * 0.8, fh * 0.35, mul(col, 0.55));
        }
        g.lod(Lod::Near, |g| {
            face.bx(g, f, Wood, t - w * 0.3, 0.4, 0.5, Vec3::new(0.8, 0.8, 0.5), [0.3, 0.2, 0.12]);
            if d.random_bool(0.5) {
                face.bx(g, f, Matte, t + w * 0.25, 0.25, 0.45, Vec3::new(0.5, 0.5, 0.4), [0.1, 0.25, 0.5]);
            }
        });
    }
}

/// Air-con units with dark drip stains running down from each.
fn drips(g: &mut Geometry, c: &Ctx, d: &mut nd_sim::SimRng, face: &Face, fh: f32, floors: i32) {
    let f = &c.frame;
    let n = ((face.len / 3.0) as i32).max(1);
    for k in 1..floors.min(10) {
        for i in 0..n {
            if !d.random_bool(0.18) {
                continue;
            }
            let t = -face.len * 0.5 + (i as f32 + d.random_range(0.2..0.8)) * face.len / n as f32;
            let y = k as f32 * fh + fh * 0.15;
            g.lod(Lod::Near, |g| ac_unit(g, c, face, t, y, 0.0));
            let run = d.random_range(1.0..2.6f32).min(y - 0.2);
            face.decal(g, f, Matte, t, y - 0.25 - run * 0.5, 0.015, 0.18, run, [0.08, 0.08, 0.07]);
        }
    }
}

/// Cable bundles down the front from the roof, and wires sagging across
/// it between floors.
fn cable_bundles(g: &mut Geometry, c: &Ctx, d: &mut nd_sim::SimRng, face: &Face, h: f32, fh: f32) {
    let f = &c.frame;
    let n = d.random_range(1..=3);
    g.lod(Lod::Mid, |g| {
        for _ in 0..n {
            let t = face.len * d.random_range(-0.35..0.3);
            for k in 0..3 {
                let off = 0.12 + 0.07 * k as f32;
                let a = f.at2(face.at(t + 0.08 * k as f32, off), h - 0.2);
                let b = f.at2(face.at(t + 0.08 * k as f32 + 0.2, off), fh * 0.95);
                g.part(Matte).beam(a, b, 0.045, rgba([0.03, 0.03, 0.03]));
            }
        }
        let rows = ((h / fh) as i32 / 2).clamp(1, 5);
        for r in 0..rows {
            let y = fh * (1.8 + r as f32 * 2.0) + d.random_range(-0.3..0.3);
            if y > h - 0.5 {
                break;
            }
            let a = f.at2(face.at(-face.len * 0.42, 0.2), y);
            let b = f.at2(face.at(face.len * 0.42, 0.2), y + d.random_range(-0.4..0.4));
            g.part(Matte).wire(a, b, d.random_range(0.3..0.9), 0.035, rgba([0.03, 0.03, 0.03]));
        }
    });
}

/// [r41-homes] A fused block's face as years left it: the dirt up its foot
/// (`Lod::Mid`), streaks down from the parapet, and patches where it was
/// mended in other concrete and plaster, newer and paler or darker than the
/// wall round them (`Lod::Near`). By hashes of the face. `floors` and
/// `spacing` are the face's flats' windows (`hk::flat_windows` over the
/// ground storey): the mends and the grain keep off their glass, and on
/// the front the shop storey is left to the shops.
#[allow(clippy::too_many_arguments)]
fn wall_patches(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, col: [f32; 3], h: f32, fh: f32, floors: i32, spacing: f32) {
    if face.len < 3.0 {
        return;
    }
    let f = &c.frame;
    dirt_band(g, c, face, s, col, 0.0, 0.0, 1.0);
    coping_streaks(g, c, face, s, col, h, h - fh * 2.5);
    // [r41-homes] (third pass) The mends read from the street and a few
    // blocks off (mid detail, bigger, paler or darker by more): the pass
    // before left the block looking as it was.
    let (slots, rows) = flat_grid(face, fh, floors - 1, fh, spacing);
    let n = (face.len / 4.0 * (0.8 + c.wear)).round() as u64;
    g.lod(Lod::Mid, |g| {
        for k in 0..n {
            let hh = |salt: u64| spot01(c, salt, face.mid(), k);
            let ph = 0.7 + 1.9 * hh(0xFA02);
            // Each mend in its own stretch of the face: two at one depth
            // must not overlap (they would z-fight).
            let Some((t, w)) = slot(face.len, n, k, 0.9 + 2.6 * hh(0xFA01), hh(0xFA03)) else { continue };
            let y = fh * 0.6 + (h - fh * 1.2 - ph).max(0.0) * hh(0xFA04);
            let mend = match (hh(0xFA05) * 3.0) as u32 {
                0 => mix(col, [0.7, 0.69, 0.64], 0.6),
                1 => mix(col, [0.12, 0.11, 0.1], 0.5),
                _ => mix(col, [0.55, 0.42, 0.3], 0.4),
            };
            // [r41-homes] (fifth pass) Round the windows, never over the
            // glass.
            for (tt, yy, ww, hh2) in clear_of_windows(t - w * 0.5, t + w * 0.5, y, y + ph, &slots, &rows, 0.1) {
                face.decal(g, f, s, tt, yy, 0.011, ww, hh2, mend);
            }
        }
    });
    // The wall's own grain: render repairs and fade, or the panels.
    let grain = if s.base() == Plaster { Grain::Render } else { Grain::Panels { w: 3.0 } };
    let y0 = if face.is_front { fh } else { 0.0 };
    wall_grain(g, c, face, s, col, y0, h, fh, grain, &slots, &rows);
}

/// [r41-homes] (fourth pass) The lot-local spots (one per 0.5 m cell) of
/// whatever `g` drew since the marks (`base`: each base part's vertex
/// count; `detail`: [`Geometry::detail_marks`]) higher than 5 cm over the
/// roof at `y`: what a roof hut must keep off.
fn roof_points_since(g: &Geometry, c: &Ctx, base: &[usize], detail: &[Vec<(usize, usize)>; 3], y: f32) -> Vec<Vec2> {
    let mut cells = std::collections::BTreeSet::new();
    let mut take = |m: &crate::mesh::MeshData, from: usize| {
        for p in &m.positions[from.min(m.positions.len())..] {
            if p[1] > y + 0.05 {
                let q = c.frame.to_local(Vec2::new(p[0], p[2]));
                cells.insert(((q.x * 2.0).round() as i32, (q.y * 2.0).round() as i32));
            }
        }
    };
    for (k, m) in g.parts.iter().enumerate() {
        take(m, base.get(k).copied().unwrap_or(0));
    }
    for (layer, marks) in g.detail.iter().zip(detail) {
        for (k, m) in layer.iter().enumerate() {
            take(m, marks.get(k).map_or(0, |x| x.0));
        }
    }
    cells.into_iter().map(|(u, v)| Vec2::new(u as f32 * 0.5, v as f32 * 0.5)).collect()
}

/// [r41-homes] A hut built on a fused block's roof (the cell `cell` at
/// `y`), as the Walled City's roofs held them: block walls, a door, a
/// sloping tin roof weighed down with a tire, a bulb by the door
/// (`Lod::Mid`). On about half the roofs, in the first corner (from one the
/// hash picks) that keeps 1 m off every water tank's drum (`tanks`, 0.7 m
/// round) and 0.75 m in from the cell's edge (the parapet is 0.2 m thick
/// and the roof rail stands on it); ([r41-homes] fourth pass) and 0.4 m off
/// every spot in `clutter` (the antennas and roof clutter); none if no
/// corner is clear.
#[allow(clippy::too_many_arguments)]
fn roof_hut(g: &mut Geometry, c: &Ctx, cell: &[Vec2], y: f32, col: [f32; 3], tanks: &[Vec2], clutter: &[Vec2]) {
    let f = &c.frame;
    let (lo, hi) = bounds(cell);
    if hi.x - lo.x < 6.0 || hi.y - lo.y < 6.0 {
        return;
    }
    let pick = |salt: u64| spot01(c, salt, lo, 0);
    if pick(0xA710) > 0.55 {
        return;
    }
    let (w, d, wh) = (2.6, 2.2, 2.2);
    const IN: f32 = 0.75;
    let (us, vs) = ([lo.x + IN + w * 0.5, hi.x - IN - w * 0.5], [lo.y + IN + d * 0.5, hi.y - IN - d * 0.5]);
    let first = (pick(0xA711) < 0.5) as usize + 2 * (pick(0xA712) < 0.5) as usize;
    let fits = |cu: f32, cv: f32| {
        let corners = [Vec2::new(cu - w * 0.5, cv - d * 0.5), Vec2::new(cu + w * 0.5, cv + d * 0.5), Vec2::new(cu - w * 0.5, cv + d * 0.5), Vec2::new(cu + w * 0.5, cv - d * 0.5)];
        let edge_ok = corners.iter().all(|q| c.inside_local(*q) && nd_sim::zoning::point_in_polygon(*q, cell) && distance_to_boundary(*q, cell) >= IN - 0.01);
        // The nearest point of the hut's box to each tank's middle.
        let tanks_ok = tanks.iter().all(|t| {
            let near = Vec2::new(t.x.clamp(cu - w * 0.5, cu + w * 0.5), t.y.clamp(cv - d * 0.5, cv + d * 0.5));
            near.distance(*t) > 0.7 + 0.3
        });
        // And 0.4 m off any antenna, AC box or vent drawn there.
        let clutter_ok = clutter.iter().all(|p| (p.x - cu).abs() > w * 0.5 + 0.4 || (p.y - cv).abs() > d * 0.5 + 0.4);
        edge_ok && tanks_ok && clutter_ok
    };
    let Some((cu, cv)) = (0..4).map(|k| (first + k) % 4).map(|k| (us[k & 1], vs[k >> 1])).find(|&(cu, cv)| fits(cu, cv)) else { return };
    let tin = mix(c.palette.rust, [0.4, 0.4, 0.4], 0.3);
    let door_v = if cv < (lo.y + hi.y) * 0.5 { 1.0 } else { -1.0 };
    g.lod(Lod::Mid, |g| {
        f.bx(g, WornPlaster, cu, y + wh * 0.5, cv, Vec3::new(w, wh, d), mix(col, [0.55, 0.52, 0.46], 0.4));
        // The roof, falling to the back, 15 cm over the walls.
        let a = f.at(cu, y + wh + 0.14, cv + door_v * (d * 0.5 + 0.15));
        let b = f.at(cu, y + wh - 0.06, cv - door_v * (d * 0.5 + 0.15));
        g.part(Rust).slab(a, b, w + 0.3, 0.05, rgba(tin));
        g.part(Matte).decal(f.at(cu - w * 0.2, y + 0.95, cv + door_v * (d * 0.5 + 0.012)), f.dir3(Vec2::X), Vec3::Y, 0.8, 1.9, f.dir3(Vec2::new(0.0, door_v)), rgba([0.18, 0.13, 0.1]));
        let from = g.get(Glow).colors.len();
        f.bx(g, Glow, cu + w * 0.2, y + 2.0, cv + door_v * (d * 0.5 + 0.06), Vec3::new(0.08, 0.1, 0.08), mul(c.palette.street_lamp, 0.85));
        mark_glow(g, from, NIGHT_MARK);
    });
    g.lod(Lod::Near, |g| {
        let q = f.to_world(cu + w * 0.15, cv);
        g.part(Matte).cylinder_capped(q, 0.33, 0.33, y + wh + 0.05, y + wh + 0.21, 10, false, true, rgba([0.06, 0.06, 0.06]));
    });
}
