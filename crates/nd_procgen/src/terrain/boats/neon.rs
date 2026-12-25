//! The night market's ferry: a dark boat hung with paper lanterns, tubes
//! along every edge, a sign over the whole upper deck and nets of bulbs from
//! the mast down to its rails.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::light::lit;
use super::model::*;
use super::sheet::*;
use super::QUAY;
use crate::color::{mul, rgba};
use crate::hash::hash2;
use crate::surface::{Lod, Surface};
use glam::{Vec2, Vec3};
use nd_sim::livery::{Livery, Paint};
use std::f32::consts::{PI, TAU};

const UPPER: f32 = 3.66;
const PAPER: [(Rgb, Rgb); 3] = [([0.56, 0.055, 0.035], [2.1, 0.34, 0.16]), ([0.66, 0.30, 0.06], [2.1, 0.95, 0.22]), ([0.70, 0.62, 0.48], [1.9, 1.45, 0.85])];

fn hull() -> Hull {
    Hull {
        len: 27.0,
        beam: 7.4,
        draft: 1.4,
        deck: 1.12,
        waist: 0.82,
        bow: End { full: 2.7, round: 0.70, square: 0.0, rake: 2.1, rise: 1.05 },
        stern: End { full: 3.6, round: 0.62, square: 0.34, rake: 1.2, rise: 0.55 },
    }
}

/// A sign's picture in a box one high: a fish, a wave, a bowl that steams, a
/// moon, a star.
fn picture(k: usize) -> (Vec<Vec<Vec2>>, f32) {
    let arc = |c: Vec2, r: Vec2, a0: f32, a1: f32, n: usize| -> Vec<Vec2> { (0..=n).map(|i| a0 + (a1 - a0) * i as f32 / n as f32).map(|a| c + Vec2::new(a.cos() * r.x, a.sin() * r.y)).collect() };
    match k {
        0 => (
            vec![
                (0..=14).map(|i| i as f32 / 14.0).map(|t| Vec2::new(-0.62 + 1.12 * t, 0.30 * (t * PI).sin() - 0.20 * (1.0 - t).powi(6))).collect(),
                (0..=14).map(|i| i as f32 / 14.0).map(|t| Vec2::new(-0.62 + 1.12 * t, -0.30 * (t * PI).sin() + 0.20 * (1.0 - t).powi(6))).collect(),
                vec![Vec2::new(-0.62, 0.20), Vec2::new(-0.62, -0.20)],
                arc(Vec2::new(0.24, 0.07), Vec2::splat(0.045), 0.0, TAU, 6),
            ],
            1.4,
        ),
        1 => ((0..2).map(|r| (0..=20).map(|i| i as f32 / 20.0).map(|t| Vec2::new(-1.0 + 2.0 * t, 0.17 - 0.34 * r as f32 + 0.13 * (t * TAU * 2.5).sin())).collect()).collect(), 2.2),
        2 => (
            vec![
                arc(Vec2::new(0.0, 0.0), Vec2::new(0.42, 0.40), PI, TAU, 10),
                vec![Vec2::new(-0.50, 0.0), Vec2::new(0.50, 0.0)],
                (0..=8).map(|i| i as f32 / 8.0).map(|t| Vec2::new(-0.13 + 0.05 * (t * TAU).sin(), 0.10 + 0.34 * t)).collect(),
                (0..=8).map(|i| i as f32 / 8.0).map(|t| Vec2::new(0.13 + 0.05 * (t * TAU).sin(), 0.10 + 0.34 * t)).collect(),
            ],
            1.2,
        ),
        3 => (vec![arc(Vec2::ZERO, Vec2::splat(0.42), 0.9, TAU - 0.9, 14), arc(Vec2::new(0.33, 0.0), Vec2::splat(0.335), 1.42, TAU - 1.42, 10)], 1.0),
        _ => (vec![(0..=10).map(|i| (i as f32 / 10.0 * TAU + PI * 0.5, if i % 2 == 0 { 0.45 } else { 0.18 })).map(|(a, r)| Vec2::new(a.cos() * r, a.sin() * r)).collect()], 1.0),
    }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let mut paint = bands(&h, mul(p.accent, 0.4), p.accent, p.body);
    paint.truncate(paint.len() - 2);
    paint.extend([(At::Deck(-0.30), p.body), (At::Deck(-0.30), p.canvas), (At::Deck(0.0), p.canvas)]);
    h.clad(b.geo.part(Surface::Trim), 38, &paint, Grain::Up, Wear { grime: 0.5, streak: DAMP, seed: 0x4E0 });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 38, -0.34, 0.08, 0.085, p.trim));
    let rim = Bulwark { high: 0.62, surface: Surface::Trim, grain: Grain::Along, paint: [p.body, p.upper], cap: p.wood, gates: super::gates(Livery::Neon), gate: 0.75, quay: QUAY, wood: p.wood, iron: p.trim };
    bulwark(&mut b, &h, &rim);
    h.floor(b.geo.part(Surface::Wood), 38, 0.0, 0.04, mul(p.wood, 0.9));
    for s in [1.0f32, -1.0] {
        // A tube along the sheer, under the rail.
        neon(&mut b.geo, &moved(&h.side(s, -9.6, 12.9, 0.0, 0.0, 0.7), 0.012, 0.40), 0.026, p.signs[0]);
        bitts(&mut b, Vec3::new(10.9, h.sheer(10.9) + 0.04, 0.95 * s), 0.0);
        bitts(&mut b, Vec3::new(-12.4, h.sheer(-12.4) + 0.04, 1.4 * s), 0.0);
        for x in [-6.4f32, -2.2, 2.0, 6.2] {
            tire(&mut b.geo, h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0] + Vec3::new(0.0, -0.36, 0.09 * s), Vec3::Z * s, 0.34);
        }
    }

    // ── the saloon ──
    let wide = |x: f32| h.half(x) - 0.52;
    let foot = h.deck + 0.05;
    let saloon = Plan { x: [-9.4, 7.6], ends: [(0.5, 0.86), (1.4, 0.50)], wide: &wide };
    let wall = Wall { sill: 0.66, head: 2.00, top: UPPER - 0.15 - foot, pane: 1.0, surface: Surface::Trim, grain: Grain::Along, paint: p.upper, frame: p.canvas, inside: mul(p.wood, 1.1), lamp: mul(p.lamp, 0.75) };
    house(&mut b, &saloon.line(foot), &wall, mul(p.wood, 0.7));
    benches(&mut b, &Rows { x: [-7.8, 5.4], pitch: 1.2, aisles: &[0.0], aisle: 1.0, clear: &[] }, &|x| (h.sheer(x) + 0.06).max(foot + 0.02), &|x| wide(x) - 0.2, p.canvas, SOOT);

    // ── the upper deck, wide over it, lanterns under its eaves ──
    let eave = |x: f32| (h.half(x) + 0.06).min(3.72);
    let deck = Plan { x: [-10.4, 8.8], ends: [(1.2, 0.45), (1.8, 0.35)], wide: &eave };
    deck.deck(&mut b, UPPER, 0.15, &[], (Surface::Wood, mul(p.wood, 0.85)), p.canvas, p.upper);
    let edge = deck.line(UPPER);
    neon(&mut b.geo, &moved(&edge, 0.03, -0.17), 0.030, p.signs[1]);
    lanterns(&mut b, &moved(&edge, -0.10, -0.15), 1.16, 0x4E0);
    rail(&mut b.geo, &moved(&edge, -0.14, 0.0), 1.02, 4, 1.7, p.trim, p.canvas);
    neon(&mut b.geo, &moved(&edge, -0.14, 1.07), 0.022, p.signs[3]);
    stairs(&mut b.geo, Vec3::new(-12.4, h.sheer(-12.2) + 0.04, 0.0), Vec3::new(-10.3, UPPER, 0.0), 0.8, p.wood, p.trim);
    benches(&mut b, &Rows { x: [-8.6, 2.0], pitch: 1.32, aisles: &[0.0], aisle: 1.2, clear: &[] }, &|_| UPPER, &|x| eave(x) - 0.55, p.wood, SOOT);
    let cab = Wall { sill: 0.88, head: 1.66, top: 1.86, pane: 0.7, surface: Surface::Trim, grain: Grain::Along, paint: p.body, frame: p.canvas, inside: p.wood, lamp: mul(p.lamp, 0.4) };
    wheelhouse(&mut b, &Cab { x: 5.4, face: 1.0, size: [2.5, 2.9, 0.4], foot: UPPER, floor: UPPER, wall: cab, over: 0.26, roof: [p.upper, p.accent], helm: true }, p.wood);
    let brow: Vec<Vec3> = moved(&round_house(5.4, 2.5, 2.9, 1.0, 0.4, UPPER + 1.91), 0.30, 0.0);
    neon(&mut b.geo, &brow, 0.026, p.signs[2]);

    // ── the sign over the upper deck ──
    let (from, to, lo, hi) = (-8.0f32, 2.9f32, 5.72f32, 6.86f32);
    let steel = mul(p.trim, 0.7);
    let m = b.geo.part(Surface::Matte);
    for x in [from + 0.5, (from + to) * 0.5, to - 0.5] {
        for z in [-0.28f32, 0.28] {
            m.beam(Vec3::new(x, UPPER, z), Vec3::new(x, hi + 0.05, z), 0.09, rgba(steel));
        }
        m.beam(Vec3::new(x, UPPER + 1.95, -2.9), Vec3::new(x, lo + 0.25, 0.0), 0.06, rgba(steel));
        m.beam(Vec3::new(x, UPPER + 1.95, 2.9), Vec3::new(x, lo + 0.25, 0.0), 0.06, rgba(steel));
        m.beam(Vec3::new(x, UPPER, -2.9), Vec3::new(x, UPPER + 1.95, -2.9), 0.06, rgba(steel));
        m.beam(Vec3::new(x, UPPER, 2.9), Vec3::new(x, UPPER + 1.95, 2.9), 0.06, rgba(steel));
    }
    sign(&mut b, [from, to], [lo, hi], p);

    // ── nets of bulbs from the mast ──
    let head = Vec3::new(3.35, 7.0, 0.0);
    pole(b.geo.part(Surface::Matte), (Vec3::new(3.35, UPPER, 0.0), 0.07), (head, 0.045), 6, steel);
    mast(&mut b.geo, head - Vec3::Y * 0.05, 0.10, 0.03, p.trim);
    let bow = Vec3::new(13.1, h.sheer(13.1) + 0.7, 0.0);
    bulbs(&mut b.geo, head, bow, 0.5, 0.42, [2.4, 1.6, 0.7]);
    for s in [1.0f32, -1.0] {
        for (k, x) in [10.6f32, 8.2].into_iter().enumerate() {
            bulbs(&mut b.geo, head, Vec3::new(x, if k == 0 { h.sheer(x) + 0.66 } else { UPPER + 1.05 }, if k == 0 { h.half(x) } else { eave(8.2) * 0.75 } * s), 0.45, 0.42, [2.4, 1.6, 0.7]);
        }
        for x in [-8.6f32, -5.2, -1.8] {
            bulbs(&mut b.geo, Vec3::new(x, hi + 0.03, 0.18 * s), Vec3::new(x, UPPER + 1.05, (eave(x) - 0.14) * s), 0.30, 0.42, [2.4, 1.6, 0.7]);
        }
    }
    side_lights(&mut b.geo, 5.6, UPPER + 2.15, 1.48);

    for s in [1.0f32, -1.0] {
        for x in [-9.4f32, 2.9, 6.9] {
            stand(&mut b, Vec3::new(x, UPPER, (deck.half(x) - 0.45) * s), Vec3::Z * s);
        }
        stand(&mut b, Vec3::new(9.4, h.sheer(9.4) + 0.04, 1.2 * s), Vec3::new(0.6, 0.0, s));
    }
    lamps(&mut b, &[-7.6, -4.2, -0.8, 2.6], &[-1.4, 1.4], UPPER - 0.16, foot + 0.04, [-3.0, 3.0], [mul(p.wood, 0.7), p.upper], p.lamp, 0.048, &[-5.8, 2.4]);
    for z in [-2.0f32, 2.0] {
        // Lanterns over the benches, on cables from stay to stay of the sign.
        let cable = |x: f32| Vec3::new(x, UPPER + 2.06, z);
        b.geo.lod(Lod::Near, |g| rod(g.part(Surface::Matte), cable(from + 0.5), cable(to - 0.5), 0.010, 4, SOOT));
        for x in [-6.6f32, -2.4, 1.6] {
            let light = PAPER[1];
            paper_lantern(&mut b.geo, Vec3::new(x, UPPER + 2.05, z), 0.36, light.0, light.1);
            b.lamps.push(DeckLamp { at: Vec3::new(x, UPPER + 1.7, z), rgb: [1.0, 0.62, 0.30], k: 0.048, real: false });
        }
    }
    lit(&mut b, [-9.4, 3.4], [-3.0, 3.0], UPPER, true, mul(p.wood, 0.85));
    glimmer(&mut b, Vec3::new(-5.0, UPPER + 1.9, 2.2), [1.0, 0.45, 0.62], 0.120);
    glimmer(&mut b, Vec3::new(-1.0, UPPER + 1.9, -2.2), [1.0, 0.45, 0.62], 0.120);
    b
}

/// A long sign on edge over the middle of the boat, pictures in tubes on both
/// its faces.
pub(super) fn sign(b: &mut BoatModel, [from, to]: [f32; 2], [lo, hi]: [f32; 2], p: &Paint) {
    b.geo.part(Surface::Trim).boxed(Vec3::new((from + to) * 0.5, (lo + hi) * 0.5, 0.0), Vec3::new(to - from, hi - lo, 0.36), 0.0, rgba([0.022, 0.018, 0.032]));
    let k = (hi - lo) * 0.70;
    for s in [1.0f32, -1.0] {
        let at = |x: f32, y: f32| Vec3::new(x, y, 0.21 * s);
        neon(&mut b.geo, &[at(from + 0.10, lo + 0.09), at(to - 0.10, lo + 0.09), at(to - 0.10, hi - 0.09), at(from + 0.10, hi - 0.09), at(from + 0.10, lo + 0.09)], 0.032, p.signs[0]);
        let mut x = from + 0.45;
        for (i, n) in [3usize, 0, 1, 2, 4, 0, 1].into_iter().enumerate() {
            let (lines, w) = picture(n);
            if x + w * k > to - 0.3 {
                break;
            }
            let mid = at(x + w * k * 0.5, (lo + hi) * 0.5);
            for l in &lines {
                // (Read the same way from either side.)
                neon(&mut b.geo, &l.iter().map(|q| mid + Vec3::new(q.x * k * s, q.y * k, 0.0)).collect::<Vec<_>>(), 0.030, p.signs[(i * 3 + 1) % 4]);
            }
            x += w * k + 0.22;
        }
    }
}

/// Paper lanterns all along `line`, `step` apart.
pub(super) fn lanterns(b: &mut BoatModel, line: &[Vec3], step: f32, seed: u64) {
    for (k, (q, _)) in paces(line, step).into_iter().enumerate() {
        let n = hash2(seed, k as u64);
        let (paper, light) = PAPER[(n % 5) as usize % 3];
        paper_lantern(&mut b.geo, q, 0.34 + 0.02 * (n >> 8 & 3) as f32, paper, mul(light, 0.8 + 0.1 * (n >> 12 & 3) as f32));
    }
}
