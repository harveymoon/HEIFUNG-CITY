//! The big-city harbor ferry, built like a tug: broad and blunt at both ends
//! behind heavy guards and rope fenders, a house as wide as the boat that one
//! can look through from end to end, a pilothouse high over each end and one
//! fat stack between them.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::light::lit;
use super::model::*;
use super::sheet::*;
use super::QUAY;
use crate::color::{mix, mul, rgba};
use crate::surface::{Lod, Surface};
use glam::Vec3;
use nd_sim::livery::{Livery, Paint};

/// What the hull is plated with.
const SKIN: Surface = Surface::Rust;

const HURRICANE: f32 = 4.12;

fn hull() -> Hull {
    let end = End { full: 4.4, round: 0.50, square: 0.0, rake: 0.8, rise: 0.12 };
    Hull { len: 27.2, beam: 7.4, draft: 1.7, deck: 1.42, waist: 0.80, bow: end, stern: end }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let ochre = p.upper;
    h.clad(b.geo.part(SKIN), 44, &bands(&h, mul(p.accent, 0.5), p.trim, p.body), Grain::Up, Wear { grime: 1.0, streak: RUST, seed: 0xE4B1 });
    // The guard: a shelf of timber all around, shod with iron.
    let line = fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 44, -0.34, 0.34, 0.23, mul(p.wood, 0.55)));
    b.geo.lod(Lod::Near, |g| bar(g.part(Surface::Matte), &moved(&line, 0.22, 0.0), 0.04, -0.05, 0.10, SOOT));
    scuppers(&mut b, &h, SKIN, [-11.5, 13.0], 2.2, 0.40, RUST, 0xE4);
    for e in [-1.0f32, 1.0] {
        // A rope pudding over each end, beards of rope hanging from it.
        let line: Vec<Vec3> = moved(&h.end_line(e, 10.9, -0.24, -0.20, 12), 0.0, 0.0);
        swept(b.geo.part(Surface::Tarp), &line.iter().enumerate().map(|(k, q)| (*q, if k == 0 || k + 1 == line.len() { 0.05 } else { 0.23 })).collect::<Vec<_>>(), 9, mul(ROPE, 0.55));
        b.geo.lod(Lod::Near, |g| {
            for (k, (q, _)) in paces(&line, 0.42).into_iter().enumerate().skip(1) {
                let long = 0.40 + 0.10 * (k as f32 * 2.1).sin();
                rod(g.part(Surface::Tarp), q + Vec3::new(e * 0.12, -0.1, 0.0), q + Vec3::new(e * 0.12, -0.1 - long, 0.0), 0.055, 5, mul(ROPE, 0.42));
            }
        });
        for s in [-1.0f32, 1.0] {
            bitts(&mut b, Vec3::new(e * 12.0, h.sheer(12.0) + 0.04, 1.35 * s), 0.0);
        }
    }
    let foot = h.deck + 0.04;
    h.floor(b.geo.part(Surface::Wood), 44, 0.0, 0.04, mul(p.wood, 0.75));

    // ── the house, open at both ends ──
    let wide = |x: f32| h.half(x) - 0.16;
    let reach = 10.5f32;
    for s in [1.0f32, -1.0] {
        let line = Plan { x: [-reach, reach], ends: [(0.1, 1.0); 2], wide: &wide }.side(s, [-reach, reach], 0.0, foot);
        // Its long walls, a door's width open at the gate.
        for (a, z) in [(0.0f32, 0.32f32), (0.40, 0.60), (0.68, 1.0)] {
            wall(&mut b, &part(&line, a, z), p);
        }
        for &x in super::gates(Livery::Empire) {
            gangway(&mut b, Vec3::new(x, foot, wide(x) * s), -0.95 * x.signum(), QUAY, super::PIER, p.wood, p.trim);
        }
        // Panels under the windows, a lifeboat's worth of rings.
        for x in [-8.6f32, -5.0, 0.0, 5.0, 8.6] {
            life_ring(&mut b.geo, Vec3::new(x, foot + 0.48, wide(x) * s), Vec3::Z * s);
        }
    }
    for e in [-1.0f32, 1.0] {
        let x = reach * e;
        let w = wide(x);
        let y = [foot, HURRICANE - 0.16];
        let m = b.geo.part(Surface::Siding);
        for s in [-1.0f32, 1.0] {
            m.boxed(Vec3::new(x, (y[0] + y[1]) * 0.5, s * (w + 1.45) * 0.5), Vec3::new(0.14, y[1] - y[0], w - 1.45), 0.0, rgba(ochre));
        }
        // The round head of the way through.
        let arch: Vec<Vec3> = (0..=10).map(|k| (k as f32 / 10.0 * std::f32::consts::PI).sin_cos()).map(|(sn, cs)| Vec3::new(x, y[1] - 0.95 + 0.62 * sn, 1.45 * cs)).collect();
        let head: Vec<Vec3> = arch.iter().map(|q| q.with_y(y[1])).collect();
        for f in [-1.0f32, 1.0] {
            let o = Vec3::X * f * 0.07;
            sheet(m, &[arch.iter().map(|q| *q + o).collect(), head.iter().map(|q| *q + o).collect()], Grain::Along, |_| Vec3::X * f, |_, _, _| ochre);
        }
        sheet(b.geo.part(Surface::Trim), &[arch.iter().map(|q| *q - Vec3::X * 0.07).collect(), arch.iter().map(|q| *q + Vec3::X * 0.07).collect()], Grain::Along, |_| -Vec3::Y, |_, _, _| p.trim);
        for z in [-2.0f32, -0.7, 0.7, 2.0] {
            stand(&mut b, Vec3::new(e * (12.1 - 0.12 * z * z), h.sheer(12.0) + 0.04, z), Vec3::X * e);
        }
        // A folding gate across the end.
        b.geo.lod(Lod::Near, |g| {
            let m = g.part(Surface::Matte);
            let at = h.end_line(e, 10.75, 0.30, 0.0, 12);
            for w in at.windows(2) {
                for up in [0.35f32, 0.70, 1.02] {
                    rod(m, w[0] + Vec3::Y * up, w[1] + Vec3::Y * up, if up > 1.0 { 0.028 } else { 0.014 }, 5, p.trim);
                }
            }
            for (q, _) in paces(&at, 0.8) {
                rod(m, q, q + Vec3::Y * 1.02, 0.018, 5, p.trim);
            }
        });
    }
    let long = Rows { x: [-9.4, 9.4], pitch: 1.24, aisles: &[0.0], aisle: 2.2, clear: &[(0.0, 2.3), (2.94, 0.95), (-2.94, 0.95)] };
    benches(&mut b, &long, &|x| h.sheer(x) + 0.04, &|x| wide(x) - 0.22, mul(p.wood, 1.2), SOOT);
    // The boiler casing in the middle of it.
    b.geo.part(Surface::Trim).boxed_open(Vec3::new(0.0, (foot + HURRICANE) * 0.5 - 0.05, 0.0), Vec3::new(2.9, HURRICANE - 0.1 - foot, 1.9), 0.0, rgba(mix(ochre, p.body, 0.25)));

    // ── the hurricane deck ──
    let top = Plan { x: [-reach - 0.55, reach + 0.55], ends: [(1.2, 0.35); 2], wide: &|x| wide(x) + 0.18 };
    top.deck(&mut b, HURRICANE, 0.17, &[], (Surface::RoofFelt, [0.17, 0.175, 0.17]), p.trim, mul(ochre, 0.95));
    rail(&mut b.geo, &moved(&top.line(HURRICANE), -0.14, 0.0), 1.0, 3, 1.6, p.trim, p.trim);
    benches(&mut b, &Rows { x: [-5.0, 4.8], pitch: 1.4, aisles: &[0.0], aisle: 2.4, clear: &[] }, &|_| HURRICANE, &|x| top.half(x) - 0.5, p.wood, SOOT);
    for f in [1.0f32, -1.0] {
        let cab = Wall { sill: 0.95, head: 1.80, top: 2.02, pane: 0.52, surface: Surface::Siding, grain: Grain::Up, paint: ochre, frame: p.trim, inside: mul(p.wood, 1.1), lamp: mul(p.lamp, 0.45) };
        wheelhouse(&mut b, &Cab { x: 7.7 * f, face: f, size: [2.35, 2.35, 1.0], foot: HURRICANE, floor: HURRICANE + 0.45, wall: cab, over: 0.24, roof: [mul(p.accent, 0.75), p.trim], helm: f > 0.0 }, p.wood);
        // A gilded ball on its roof.
        let q = Vec3::new(7.7 * f, HURRICANE + 0.45 + 2.02 + 0.13, 0.0);
        swept(b.geo.part(Surface::Matte), &[(q, 0.05), (q + Vec3::Y * 0.10, 0.05), (q + Vec3::Y * 0.15, 0.11), (q + Vec3::Y * 0.22, 0.13), (q + Vec3::Y * 0.29, 0.11), (q + Vec3::Y * 0.33, 0.0)], 8, [0.60, 0.40, 0.10]);
    }
    let base = Vec3::new(0.0, HURRICANE - 0.02, 0.0);
    let tall = 7.06 - base.y;
    stack(b.geo.part(Surface::Rust), base, 0.0, &[(0.0, 1.12, 1.12, SOOT), (0.22, 0.98, 0.98, p.body), (tall * 0.42, 0.95, 0.95, p.trim), (tall * 0.47, 0.95, 0.95, p.accent), (tall * 0.70, 0.94, 0.94, p.trim), (tall * 0.75, 0.94, 0.94, SOOT), (tall - 0.14, 0.93, 0.93, SOOT), (tall - 0.13, 1.0, 1.0, SOOT), (tall, 1.0, 1.0, SOOT)], 0.09, 22);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        whistle(m, base + Vec3::new(1.15, 0.0, 0.0), base + Vec3::new(1.12, tall * 0.90, 0.0), 0.05, [0.52, 0.36, 0.12]);
    });
    for (x, z) in [(3.0f32, 2.1f32), (-3.0, -2.1), (3.0, -2.1), (-3.0, 2.1)] {
        cowl(&mut b.geo, Vec3::new(x, HURRICANE, z * 0.25), 0.95, 0.17, if x > 0.0 { 0.0 } else { std::f32::consts::PI }, mix(ochre, p.trim, 0.3), p.accent);
        stand(&mut b, Vec3::new(x * 2.95, HURRICANE, z), Vec3::Z * z.signum());
    }
    mast(&mut b.geo, Vec3::new(5.6, HURRICANE, 0.0), 7.05 - HURRICANE, 0.05, p.trim);
    side_lights(&mut b.geo, 7.2, HURRICANE + 2.75, 1.19);
    lamps(&mut b, &[-8.4, -5.2, 5.2, 8.4], &[-1.9, 1.9], HURRICANE - 0.18, h.deck + 0.06, [-3.3, 3.3], [mul(p.wood, 0.75), ochre], p.lamp, 0.051, &[-6.8, 6.8]);
    for x in [-3.6f32, 3.6] {
        for z in [-2.6f32, 2.6] {
            rod(b.geo.part(Surface::Matte), Vec3::new(x, HURRICANE, z), Vec3::new(x, HURRICANE + 2.1, z), 0.03, 6, SOOT);
            lamp(&mut b, Vec3::new(x, HURRICANE + 2.1, z), p.lamp, 0.058);
        }
    }
    lit(&mut b, [-5.8, 5.8], [-3.1, 3.1], HURRICANE, true, [0.17, 0.175, 0.17]);
    glimmer(&mut b, Vec3::new(-3.6, HURRICANE + 1.9, 0.0), p.lamp, 0.120);
    glimmer(&mut b, Vec3::new(3.6, HURRICANE + 1.9, 0.0), p.lamp, 0.120);
    b
}

/// A piece of the house's long wall: boards, tall windows with round heads.
fn wall(b: &mut BoatModel, line: &[Vec3], p: &Paint) {
    let away = outward(line);
    let (sill, head, top) = (0.92f32, 2.02f32, HURRICANE - 0.16 - line[0].y);
    let m = b.geo.part(Surface::Siding);
    for (y0, y1) in [(0.0, sill), (head, top)] {
        sheet(m, &[moved(line, 0.0, y0), moved(line, 0.0, y1)], Grain::Along, |c| away[c], |_, _, _| p.upper);
    }
    let m = b.geo.part(Surface::Trim);
    for (y0, y1) in [(0.02, sill), (head, top)] {
        sheet(m, &[moved(line, -0.07, y0), moved(line, -0.07, y1)], Grain::Along, |c| -away[c], |_, _, _| mul(p.wood, 1.2));
    }
    let mut posts = windows(b, line, sill, head, 0.92, p.trim, mul(p.lamp, 0.5));
    let last = line[line.len() - 1] + Vec3::Y * head;
    if posts.last().is_some_and(|q| q.distance(last) > 0.2) {
        posts.push(last);
    }
    b.geo.lod(Lod::Near, |g| {
        // The corners over each pane, cut to an arch.
        for w in posts.windows(2) {
            let (a, z) = (w[0], w[1]);
            let out = Vec3::Z * a.z.signum();
            let d = z - a;
            for (c, e) in [(a, 1.0f32), (z, -1.0)] {
                g.part(Surface::Trim).cap(&[c + out * 0.02, c + d * 0.24 * e + out * 0.02, c + d * 0.07 * e - Vec3::Y * 0.10 + out * 0.02, c - Vec3::Y * 0.30 + out * 0.02], out, rgba(p.trim));
            }
        }
        bar(g.part(Surface::Trim), &moved(line, 0.015, 0.0), 0.05, 0.02, 0.16, p.trim);
        bar(g.part(Surface::Trim), &moved(line, 0.015, 0.0), 0.05, top - 0.14, 0.14, p.trim);
    });
}
