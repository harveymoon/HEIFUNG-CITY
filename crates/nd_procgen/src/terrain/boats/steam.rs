//! The steam ferry of an old brick town: a narrow riveted hull with a
//! straight stem, paddle boxes at its sides, a long low saloon under a
//! promenade deck, and a tall thin funnel.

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
use std::f32::consts::PI;

/// What the hull is plated with.
const SKIN: Surface = Surface::Rust;

const PROMENADE: f32 = 3.22;
const WHEEL: Wheel = Wheel { axle: Vec3::new(0.4, 1.35, 0.0), r: 2.45, out: [2.92, 3.94] };
const GOLD: Rgb = [0.60, 0.40, 0.11];

/// A paddle wheel: its axle, its box's radius, and from where to where it
/// stands out at the side.
pub(super) struct Wheel {
    pub axle: Vec3,
    pub r: f32,
    pub out: [f32; 2],
}

fn hull() -> Hull {
    Hull {
        len: 27.4,
        beam: 6.0,
        draft: 1.6,
        deck: 1.06,
        waist: 0.90,
        bow: End { full: 2.5, round: 0.86, square: 0.0, rake: 0.35, rise: 0.85 },
        stern: End { full: 3.4, round: 0.62, square: 0.0, rake: 2.0, rise: 0.40 },
    }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let cream = p.upper;
    let mut paint = bands(&h, mul(p.accent, 0.5), cream, p.body);
    paint.truncate(paint.len() - 2);
    paint.extend([(At::Deck(-0.20), p.body), (At::Deck(-0.20), GOLD), (At::Deck(-0.13), GOLD), (At::Deck(-0.13), p.body), (At::Deck(0.0), p.body)]);
    h.clad(b.geo.part(SKIN), 40, &paint, Grain::Up, Wear { grime: 0.85, streak: RUST, seed: 0x57EA });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 40, -0.10, 0.12, 0.09, p.trim));
    scuppers(&mut b, &h, SKIN, [-10.0, 11.5], 2.7, 0.22, RUST, 0x57);
    rivets(&mut b, &h, mul(p.body, 1.9));
    h.floor(b.geo.part(Surface::Wood), 40, 0.0, 0.05, mul(p.wood, 0.85));
    let rim = Bulwark { high: 0.78, surface: Surface::Rust, grain: Grain::Up, paint: [p.body, mix(p.body, cream, 0.75)], cap: p.wood, gates: super::gates(Livery::Steam), gate: 0.75, quay: QUAY, wood: p.wood, iron: p.trim };
    bulwark(&mut b, &h, &rim);
    for s in [-1.0f32, 1.0] {
        paddle_box(&mut b, s, &WHEEL, p);
        sponsons(&mut b, s, p);
        bitts(&mut b, Vec3::new(11.0, h.sheer(11.0) + 0.05, 0.75 * s), 0.0);
        bitts(&mut b, Vec3::new(-11.8, h.sheer(-11.8) + 0.05, 1.0 * s), 0.0);
    }

    // ── the saloon and the promenade over it ──
    let foot = h.deck + 0.04;
    let wide = |x: f32| (h.half(x) - 0.42).max(0.4);
    let saloon = Plan { x: [-7.4, 9.0], ends: [(0.9, 0.55); 2], wide: &wide };
    let wall = Wall { sill: 0.86, head: 1.70, top: PROMENADE - 0.14 - foot, pane: 0.82, surface: Surface::Siding, grain: Grain::Along, paint: cream, frame: p.trim, inside: mul(p.wood, 1.2), lamp: mul(p.lamp, 0.55) };
    house(&mut b, &saloon.line(foot), &wall, mul(p.wood, 0.55));
    benches(&mut b, &Rows { x: [-6.0, 7.2], pitch: 1.2, aisles: &[0.0], aisle: 0.95, clear: &[(WHEEL.axle.x, 1.5)] }, &|x| (h.sheer(x) + 0.06).max(foot + 0.02), &|x| wide(x) - 0.12, mul(p.accent, 0.6), GOLD);
    let over = |x: f32| (h.half(x) + 0.02).min(2.95);
    let deck = Plan { x: [-8.0, 10.2], ends: [(1.6, 0.25); 2], wide: &over };
    deck.deck(&mut b, PROMENADE, 0.14, &[], (Surface::Wood, mul(p.wood, 0.9)), GOLD, cream);
    // White stanchions carry its edge.
    b.geo.lod(Lod::Near, |g| {
        for s in [-1.0f32, 1.0] {
            for x in [-7.0f32, -5.0, 3.6, 5.4, 7.2] {
                let q = Vec3::new(x, h.sheer(x) + 0.78, (over(x) - 0.06) * s);
                rod(g.part(Surface::Matte), q, q.with_y(PROMENADE - 0.14), 0.035, 6, cream);
            }
        }
    });
    let edge = moved(&deck.line(PROMENADE), -0.08, 0.0);
    rail(&mut b.geo, &edge, 1.02, 4, 1.5, cream, p.wood);
    benches(&mut b, &Rows { x: [-6.6, -2.8], pitch: 1.25, aisles: &[0.0], aisle: 1.1, clear: &[] }, &|_| PROMENADE, &|x| over(x) - 0.45, p.wood, SOOT);
    benches(&mut b, &Rows { x: [6.3, 8.0], pitch: 1.5, aisles: &[0.0], aisle: 1.1, clear: &[] }, &|_| PROMENADE, &|x| over(x) - 0.5, p.wood, SOOT);
    stairs(&mut b.geo, Vec3::new(-10.4, h.sheer(-10.4) + 0.04, 0.0), Vec3::new(-7.9, PROMENADE, 0.0), 0.8, mul(p.wood, 0.9), GOLD);

    // ── the bridge from box to box, and the wheelhouse on it ──
    let m = b.geo.part(Surface::Wood);
    m.boxed(Vec3::new(1.75, PROMENADE + 0.78, 0.0), Vec3::new(1.5, 0.08, 7.3), 0.0, rgba(mul(p.wood, 0.9)));
    let ends = [Vec3::new(1.05, PROMENADE + 0.82, 3.62), Vec3::new(2.45, PROMENADE + 0.82, 3.62), Vec3::new(2.45, PROMENADE + 0.82, -3.62), Vec3::new(1.05, PROMENADE + 0.82, -3.62)];
    for s in [0usize, 2] {
        rail(&mut b.geo, &ends[s..s + 2], 0.95, 3, 1.4, cream, GOLD);
    }
    let cab = Wall { sill: 0.90, head: 1.70, top: 1.90, pane: 0.55, surface: Surface::Siding, grain: Grain::Up, paint: mul(p.wood, 1.35), frame: mul(p.wood, 1.7), inside: p.wood, lamp: mul(p.lamp, 0.4) };
    wheelhouse(&mut b, &Cab { x: 3.7, face: 1.0, size: [2.2, 2.2, 0.5], foot: PROMENADE, floor: PROMENADE + 0.22, wall: cab, over: 0.20, roof: [[0.42, 0.40, 0.35], GOLD], helm: true }, p.wood);

    // ── the funnel with its bell mouth, stays and whistle ──
    let foot = Vec3::new(-1.35, PROMENADE - 0.02, 0.0);
    let tall = 7.06 - foot.y;
    let buff: Rgb = [0.62, 0.36, 0.10];
    stack(b.geo.part(Surface::Matte), foot, 0.05, &[(0.0, 0.56, 0.56, p.accent), (0.26, 0.42, 0.42, buff), (tall * 0.76, 0.38, 0.38, SOOT), (tall - 0.18, 0.37, 0.37, SOOT), (tall, 0.49, 0.49, SOOT)], 0.05, 18);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        for (x, z) in [(-1.9f32, 1.9f32), (-1.9, -1.9), (1.7, 1.7), (1.7, -1.7)] {
            rod(m, foot + Vec3::new(-0.12 + 0.2 * x.signum(), tall * 0.80, 0.24 * z.signum()), foot + Vec3::new(x, 0.03, z), 0.014, 4, STEEL);
        }
        whistle(m, foot + Vec3::new(0.60, 0.02, 0.0), foot + Vec3::new(0.32, tall * 0.78, 0.0), 0.040, GOLD);
    });
    cowl(&mut b.geo, Vec3::new(-0.2, PROMENADE, 1.1), 1.0, 0.16, 0.0, cream, p.accent);
    cowl(&mut b.geo, Vec3::new(-0.2, PROMENADE, -1.1), 1.0, 0.16, 0.0, cream, p.accent);
    // Pole masts fore and aft, raked with the funnel.
    let m = b.geo.part(Surface::Trim);
    pole(m, (Vec3::new(10.6, h.sheer(10.6), 0.0), 0.09), (Vec3::new(10.2, 6.6, 0.0), 0.045), 7, mul(p.wood, 1.2));
    mast(&mut b.geo, Vec3::new(10.2, 6.55, 0.0), 0.34, 0.03, GOLD);
    ensign(&mut b.geo, Vec3::new(-13.0, h.sheer(-13.0) + 0.7, 0.0), 1.8, p.accent, p.wood);
    side_lights(&mut b.geo, 1.75, PROMENADE + 1.35, 3.62);

    for s in [-1.0f32, 1.0] {
        for x in [-7.2f32, -4.8, 4.4, 9.2] {
            stand(&mut b, Vec3::new(x, PROMENADE, (over(x) - 0.42).min(1.6 + (10.2 - x) * 0.5) * s), Vec3::Z * s);
        }
        stand(&mut b, Vec3::new(11.8, h.sheer(11.8) + 0.05, 0.55 * s), Vec3::new(0.8, 0.0, s));
        life_ring(&mut b.geo, Vec3::new(-5.8, PROMENADE + 0.55, (over(-5.8) - 0.06) * s), Vec3::Z * s);
        life_ring(&mut b.geo, Vec3::new(6.0, PROMENADE + 0.55, (over(6.0) - 0.06) * s), Vec3::Z * s);
    }
    lamps(&mut b, &[-5.4, -2.8, 3.6, 6.2], &[-0.9, 0.9], PROMENADE - 0.16, h.deck + 0.06, [-2.4, 2.4], [mul(p.wood, 0.55), cream], p.lamp, 0.038, &[-4.6, 5.0]);
    for x in [-7.0f32, -3.4, 6.6] {
        // Lanterns on posts along the promenade.
        rod(b.geo.part(Surface::Matte), Vec3::new(x, PROMENADE, 0.0), Vec3::new(x, PROMENADE + 2.0, 0.0), 0.03, 6, SOOT);
        lamp(&mut b, Vec3::new(x, PROMENADE + 2.0, 0.0), p.lamp, 0.054);
    }
    lit(&mut b, [-7.6, -2.0], [-2.5, 2.5], PROMENADE, true, mul(p.wood, 0.9));
    lit(&mut b, [5.2, 9.0], [-2.3, 2.3], PROMENADE, true, mul(p.wood, 0.9));
    glimmer(&mut b, Vec3::new(-5.0, PROMENADE + 1.7, 0.0), p.lamp, 0.120);
    b
}

/// The rows of rivets along the plates' laps.
fn rivets(b: &mut BoatModel, h: &Hull, paint: Rgb) {
    b.geo.lod(Lod::Close, |g| {
        let m = g.part(Surface::Matte);
        for s in [1.0f32, -1.0] {
            for (row, y) in [0.52f32, 0.60, 0.92].into_iter().enumerate() {
                for k in 0..96 {
                    let t = -0.94 + (k as f32 + 0.5 * (row % 2) as f32) * 1.88 / 96.0;
                    let q = h.skin(t, y, s);
                    m.boxed_open(q + Vec3::Z * 0.004 * s, Vec3::splat(0.030), 0.0, rgba(paint));
                }
            }
        }
    });
    b.geo.lod(Lod::Near, |g| {
        // The laps themselves.
        for s in [1.0f32, -1.0] {
            for y in [0.56f32, 0.90] {
                let row: Vec<Vec3> = (0..=40).map(|k| h.skin(-0.95 + 1.9 * k as f32 / 40.0, y, s)).collect();
                let line = if s > 0.0 { row } else { row.into_iter().rev().collect() };
                bar(g.part(Surface::Matte), &line, 0.025, -0.014, 0.028, mul(paint, 0.62));
            }
        }
    });
}

/// A paddle wheel in its box at one side, louvered in a fan.
pub(super) fn paddle_box(b: &mut BoatModel, s: f32, w: &Wheel, p: &Paint) {
    let n = 18;
    let arc = |r: f32, z: f32| -> Vec<Vec3> { (0..=n).map(|k| (k as f32 / n as f32 * PI).sin_cos()).map(|(sn, cs)| w.axle + Vec3::new(-cs * r, sn * r, z * s)).collect() };
    let away = |c: usize| { let (sn, cs) = (c as f32 / n as f32 * PI).sin_cos(); Vec3::new(-cs, sn, 0.0) };
    // The rim over the wheel, and the face.
    let m = b.geo.part(Surface::Trim);
    sheet(m, &[arc(w.r, w.out[0] - 0.4), arc(w.r, w.out[1])], Grain::Up, away, |_, _, _| p.upper);
    sheet(m, &[arc(w.r * 0.90, w.out[1] + 0.02), arc(w.r + 0.03, w.out[1] + 0.02)], Grain::Along, |_| Vec3::Z * s, |_, _, _| GOLD);
    m.cap(&arc(w.r, w.out[1]), Vec3::Z * s, rgba(p.trim));
    // The boss, and the louvers fanning out of it.
    sheet(m, &[arc(w.r * 0.25, w.out[1]), arc(w.r * 0.25, w.out[1] + 0.045)], Grain::Up, away, |_, _, _| GOLD);
    m.cap(&arc(w.r * 0.25, w.out[1] + 0.045), Vec3::Z * s, rgba(GOLD));
    m.cap(&arc(w.r * 0.20, w.out[1] + 0.06), Vec3::Z * s, rgba(p.accent));
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Trim);
        for k in 0..13 {
            let (sn, cs) = ((k as f32 + 0.5) / 13.0 * PI).sin_cos();
            let d = Vec3::new(-cs, sn, 0.0);
            let z = Vec3::Z * (w.out[1] + 0.03) * s;
            m.beam(w.axle + d * w.r * 0.27 + z, w.axle + d * w.r * 0.88 + z, 0.035 * w.r, rgba(p.upper));
        }
    });
    // Under the box the wheel itself: floats, rims and spokes, wet.
    let wet: Rgb = [0.11, 0.030, 0.020];
    let z = [w.out[0] + 0.12, w.out[1] - 0.12];
    let spokes = 12;
    let way = |k: usize| { let (sn, cs) = ((k as f32 + 0.5) / spokes as f32 * PI * 2.0).sin_cos(); Vec3::new(cs, sn, 0.0) };
    let m = b.geo.part(Surface::Wood);
    for k in 0..spokes {
        let d = way(k);
        let (lo, hi) = (w.axle + d * (w.r - 0.68), w.axle + d * (w.r - 0.16));
        let across = Vec3::new(-d.y, d.x, 0.0);
        let [z0, z1] = z.map(|z| Vec3::Z * z * s);
        for f in [-1.0f32, 1.0] {
            let o = across * f * 0.025;
            m.quad_facing([lo + z0 + o, lo + z1 + o, hi + z1 + o, hi + z0 + o], across * f, rgba(mul(p.wood, 0.45)));
        }
    }
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        for z in z {
            super::sheet::ring(m, w.axle + Vec3::Z * z * s, Vec3::Z, w.r - 0.70, 0.05, 1.0, [22, 5], |_| wet);
            for k in 0..spokes {
                rod(m, w.axle + Vec3::Z * z * s, w.axle + way(k) * (w.r - 0.2) + Vec3::Z * z * s, 0.035, 5, wet);
            }
        }
        rod(m, w.axle + Vec3::Z * (w.out[0] - 0.3) * s, w.axle + Vec3::Z * (z[1] + 0.1) * s, 0.12, 8, wet);
    });
}

/// The deck runs out to the paddle box's face before and behind it.
fn sponsons(b: &mut BoatModel, s: f32, p: &Paint) {
    for e in [-1.0f32, 1.0] {
        let x = |r: f32| WHEEL.axle.x + e * (WHEEL.r + r);
        let y = hull().deck + 0.06;
        let tri = [Vec3::new(x(-0.35), y, 2.6 * s), Vec3::new(x(-0.35), y, WHEEL.out[1] * s), Vec3::new(x(0.45), y, WHEEL.out[1] * s), Vec3::new(x(2.6), y, 2.6 * s)];
        b.geo.part(Surface::Wood).cap(&tri, Vec3::Y, rgba(mul(p.wood, 0.85)));
        let low = tri.map(|q| q - Vec3::Y * 0.30);
        let m = b.geo.part(Surface::Trim);
        m.cap(&low, -Vec3::Y, rgba(mul(p.body, 1.2)));
        for (a, z) in [(1usize, 2usize), (2, 3)] {
            let out = Vec3::new(e * if a == 2 { 0.45 } else { 0.0 }, 0.0, s);
            m.quad_facing([low[a], low[z], tri[z], tri[a]], out, rgba(p.trim));
        }
        rail(&mut b.geo, &[tri[1], tri[2], tri[3]], 0.95, 3, 1.0, p.upper, p.wood);
    }
}

/// The walking beam of a side-wheeler's engine, `half` long to either side: an
/// iron diamond on a gallows frame `tall` over the roof at `foot`, and the
/// rods from its ends down to the engine and the paddles' crank.
pub(super) fn walking_beam(b: &mut BoatModel, foot: Vec3, tall: f32, half: f32, p: &Paint) {
    let pin = foot + Vec3::Y * tall;
    let frame = mul(p.upper, 0.95);
    let iron = p.body;
    let m = b.geo.part(Surface::Trim);
    for s in [-1.0f32, 1.0] {
        let z = Vec3::Z * 0.62 * s;
        for e in [-1.0f32, 1.0] {
            m.beam(foot + z * 1.5 + Vec3::X * 1.75 * e, pin + z + Vec3::new(0.10 * e, 0.12, 0.0), 0.26, rgba(frame));
        }
        let cross = |t: f32| [-1.0f32, 1.0].map(|e| (foot + z * 1.5 + Vec3::X * 1.75 * e).lerp(pin + z, t));
        for t in [0.32f32, 0.64] {
            let [a, c] = cross(t);
            m.beam(a, c, 0.16, rgba(frame));
        }
    }
    // Caught halfway down its stroke.
    let (d, up) = (Vec3::new(0.97, 0.243, 0.0), Vec3::new(-0.243, 0.97, 0.0));
    let [fore, aft, top, low] = [pin + d * half, pin - d * half, pin + up * half * 0.25, pin - up * half * 0.25];
    let m = b.geo.part(Surface::Matte);
    for (a, c) in [(fore, top), (top, aft), (aft, low), (low, fore)] {
        m.beam(a, c, 0.22, rgba(iron));
    }
    m.beam(aft, fore, 0.13, rgba(iron));
    m.beam(top, low, 0.17, rgba(iron));
    for t in [-0.5f32, 0.5] {
        m.beam(pin + d * half * t + up * half * 0.125, pin + d * half * t - up * half * 0.125, 0.10, rgba(iron));
    }
    for (q, x) in [(fore, 0.0f32), (aft, 0.7)] {
        rod(m, q, Vec3::new(q.x + x, foot.y, 0.0), 0.075, 7, GOLD);
    }
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        rod(m, pin - Vec3::Z * 0.85, pin + Vec3::Z * 0.85, 0.11, 9, GOLD);
        for q in [fore, aft] {
            rod(m, q - Vec3::Z * 0.24, q + Vec3::Z * 0.24, 0.10, 8, GOLD);
        }
    });
}
