//! The green district's ferry: a broad timber punt that runs on the sun, its
//! whole length under one flat roof of cells on forked posts, planters along
//! its rails and hanging from the eaves, two small windmills aft.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::model::*;
use super::sheet::*;
use super::QUAY;
use crate::color::{mix, mul, rgba};
use crate::hash::hash2;
use crate::surface::{Lod, Surface};
use glam::{Vec2, Vec3};
use nd_sim::livery::{Livery, Paint};
use std::f32::consts::TAU;

const ROOF: f32 = 3.72;
const CELL: Rgb = [0.020, 0.034, 0.085];

fn hull() -> Hull {
    Hull {
        len: 27.0,
        beam: 7.5,
        draft: 1.0,
        deck: 1.02,
        waist: 0.92,
        bow: End { full: 5.0, round: 0.55, square: 0.52, rake: 2.6, rise: 0.42 },
        stern: End { full: 5.0, round: 0.55, square: 0.60, rake: 1.7, rise: 0.26 },
    }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let (timber, leaf) = (p.wood, p.accent);
    let paint = [
        (At::Water(-1.0), mul(p.trim, 0.5)),
        (At::Water(-0.4), mul(p.trim, 0.5)),
        (At::Water(0.02), mul(p.trim, 0.5)),
        (At::Water(0.16), mul(p.trim, 0.8)),
        (At::Water(0.16), p.body),
        (At::Water(0.5), p.body),
        (At::Deck(-0.16), p.body),
        (At::Deck(-0.16), p.trim),
        (At::Deck(0.0), p.trim),
    ];
    h.clad(b.geo.part(Surface::Siding), 38, &paint, Grain::Up, Wear { grime: 0.45, streak: DAMP, seed: 0x501A });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 38, -0.14, 0.14, 0.10, mul(timber, 0.75)));
    h.floor(b.geo.part(Surface::Wood), 38, 0.0, 0.03, timber);
    // Timber rails, open at the gates.
    let gate = super::gates(Livery::Solar)[0];
    let mut fence = |line: Vec<Vec3>| {
        fitted(&mut b.geo, Surface::Trim, |m| {
            for (q, _) in paces(&line, 1.5) {
                m.boxed_open(q + Vec3::Y * 0.48, Vec3::new(0.09, 0.96, 0.09), 0.0, rgba(mul(timber, 0.9)));
            }
            bar(m, &line, 0.13, 0.96, 0.05, timber);
        });
        b.geo.lod(Lod::Near, |g| [0.30f32, 0.62].iter().for_each(|y| bar(g.part(Surface::Trim), &line, 0.035, *y, 0.11, mul(timber, 1.05))));
    };
    fence(h.end_line(1.0, 10.2, 0.10, 0.0, 14));
    fence(h.end_line(-1.0, 10.2, 0.10, 0.0, 14));
    for s in [1.0f32, -1.0] {
        fence(h.side(s, -10.2, gate - 0.8, 0.10, 0.0, 0.8));
        fence(h.side(s, gate + 0.8, 10.2, 0.10, 0.0, 0.8));
    }
    for s in [1.0f32, -1.0] {
        gangway(&mut b, Vec3::new(gate, h.sheer(gate), h.half(gate) * s), 0.95, QUAY, super::PIER, timber, timber);
        bitts(&mut b, Vec3::new(11.9, h.sheer(11.9) + 0.03, 1.7 * s), 0.0);
        bitts(&mut b, Vec3::new(-12.2, h.sheer(-12.2) + 0.03, 1.9 * s), 0.0);
    }

    // ── the roof on its forked posts ──
    let reach = [-10.6f32, 9.8];
    let eave = 3.80f32;
    for s in [1.0f32, -1.0] {
        let m = b.geo.part(Surface::Trim);
        for k in 0..6 {
            let x = reach[0] + 1.7 + (reach[1] - reach[0] - 3.4) * k as f32 / 5.0;
            let foot = Vec3::new(x, h.sheer(x), (h.half(x) - 0.10) * s);
            let knee = Vec3::new(x, 2.35, foot.z - 0.05 * s);
            m.beam(foot, knee, 0.17, rgba(timber));
            for e in [-1.0f32, 1.0] {
                m.beam(knee, Vec3::new(x + 1.35 * e, ROOF - 0.12, 3.52 * s), 0.13, rgba(timber));
            }
            m.beam(knee, Vec3::new(x, ROOF - 0.12, 1.9 * s), 0.12, rgba(timber));
        }
        // The purlins it lies on.
        m.beam(Vec3::new(reach[0] + 0.2, ROOF - 0.10, 3.52 * s), Vec3::new(reach[1] - 0.2, ROOF - 0.10, 3.52 * s), 0.16, rgba(mul(timber, 0.95)));
        m.beam(Vec3::new(reach[0] + 0.2, ROOF - 0.10, 1.9 * s), Vec3::new(reach[1] - 0.2, ROOF - 0.10, 1.9 * s), 0.16, rgba(mul(timber, 0.95)));
    }
    let plan = Plan { x: reach, ends: [(0.05, 1.0); 2], wide: &|_| eave };
    let line = [Vec3::new(reach[1], ROOF, eave), Vec3::new(reach[1], ROOF, -eave), Vec3::new(reach[0], ROOF, -eave), Vec3::new(reach[0], ROOF, eave), Vec3::new(reach[1], ROOF, eave)];
    let away = [Vec3::X, -Vec3::Z, -Vec3::X, Vec3::Z];
    let m = b.geo.part(Surface::Trim);
    for k in 0..4 {
        m.quad_facing([line[k], line[k + 1], line[k + 1] + Vec3::Y * 0.17, line[k] + Vec3::Y * 0.17], away[k], rgba(mul(p.trim, 1.0)));
    }
    plan.floor(b.geo.part(Surface::Trim), ROOF + 0.17, &[], 0.5, true, mul(p.upper, 0.8));
    plan.floor(b.geo.part(Surface::Wood), ROOF, &[], 0.5, false, mul(timber, 1.05));
    cells(&mut b, reach, &[-2.85, -1.18, 1.18, 2.85], ROOF + 0.17, 9);
    // Green over the eaves, troughs along the rail inside it.
    for s in [1.0f32, -1.0] {
        for (k, (x, len)) in [(-8.9f32, 2.4f32), (-4.6, 1.8), (-0.6, 2.8), (3.6, 2.0), (7.9, 2.6)].into_iter().enumerate() {
            hanging(&mut b, [x - len * 0.5, x + len * 0.5], (eave - 0.16) * s, ROOF + 0.16, mul(leaf, 0.85 + 0.12 * (k % 3) as f32), k as u64);
        }
        for x in [-3.4f32, 0.0, 3.4, 6.8] {
            trough(&mut b, Vec3::new(x, h.sheer(x) + 0.02, (h.half(x) - 0.42) * s), mul(timber, 0.7), mul(leaf, 1.1));
        }
        for x in [11.3f32, -11.6] {
            crate::props::planter(&mut b.geo, Vec2::new(x, 2.35 * s), h.sheer(x) + 0.02, crate::props::Planter::Tub, 0.36, mul(timber, 0.65), leaf);
        }
    }

    // ── benches back to back, the pilot's cabin forward ──
    let sit = Rows { x: [-9.4, 5.4], pitch: 1.24, aisles: &[0.0], aisle: 1.4, clear: &[(gate, 1.0)] };
    benches(&mut b, &sit, &|x| h.sheer(x) + 0.03, &|x| h.half(x) - 0.78, timber, mul(p.trim, 0.8));
    let foot = h.sheer(7.6) + 0.02;
    let cab = Wall { sill: 0.98, head: 1.96, top: ROOF - 0.01 - foot, pane: 0.8, surface: Surface::Siding, grain: Grain::Up, paint: timber, frame: p.trim, inside: mul(timber, 1.05), lamp: mul(p.lamp, 0.45) };
    house(&mut b, &round_house(7.75, 2.5, 2.9, 1.0, 0.5, foot), &cab, mul(timber, 0.7));
    helm(&mut b, Vec3::new(7.7, foot + 0.04, 0.0), 0.0, timber, mul(timber, 0.8));

    for s in [1.0f32, -1.0] {
        windmill(&mut b, Vec3::new(reach[0] + 0.9, ROOF + 0.17, 2.6 * s), 2.96, 0.86, p.upper);
    }
    mast(&mut b.geo, Vec3::new(7.8, ROOF + 0.17, 0.0), 6.2 - ROOF - 0.17, 0.05, timber);
    side_lights(&mut b.geo, 7.6, ROOF - 0.42, 1.48);
    ensign(&mut b.geo, Vec3::new(-13.0, h.sheer(-13.0) + 0.9, 0.0), 1.5, p.accent, timber);

    for s in [1.0f32, -1.0] {
        for x in [-10.4f32, 9.8] {
            stand(&mut b, Vec3::new(x, h.sheer(x) + 0.03, (h.half(x) - 0.45) * s), Vec3::Z * s);
        }
        stand(&mut b, Vec3::new(12.6, h.sheer(12.6) + 0.03, 0.75 * s), Vec3::X);
        stand(&mut b, Vec3::new(-12.7, h.sheer(-12.7) + 0.03, 0.8 * s), -Vec3::X);
    }
    lamps(&mut b, &[-8.6, -5.2, -1.8, 1.6, 5.0], &[-1.6, 1.6], ROOF - 0.02, h.deck + 0.05, [-3.2, 3.2], [timber, timber], p.lamp, 0.045, &[-6.6, 2.4]);
    b
}

/// Solar panels in their frames on rails: `nu` rows between two `x`, one
/// column at each of `zs`, on a flat roof at `y`.
pub(super) fn cells(b: &mut BoatModel, x: [f32; 2], zs: &[f32], y: f32, nu: usize) {
    let step = (x[1] - x[0] - 0.7) / nu as f32;
    b.geo.lod(Lod::Near, |g| {
        for z in zs.iter().flat_map(|z| [z - 0.5, z + 0.5]) {
            g.part(Surface::Matte).boxed_open(Vec3::new((x[0] + x[1]) * 0.5, y + 0.022, z), Vec3::new(x[1] - x[0] - 0.5, 0.044, 0.05), 0.0, rgba([0.34, 0.35, 0.36]));
        }
    });
    for u in 0..nu {
        for (v, z) in zs.iter().enumerate() {
            let tone = 0.85 + (hash2(0x501A, (u * 7 + v) as u64) % 40) as f32 * 0.01;
            let at = Vec3::new(x[0] + 0.35 + step * (u as f32 + 0.5), y + 0.08, *z);
            b.geo.part(Surface::Glass).boxed(at, Vec3::new(step - 0.14, 0.05, 1.56), 0.0, rgba(mul(CELL, tone)));
            b.geo.lod(Lod::Near, |g| {
                let m = g.part(Surface::Matte);
                let frame = rgba([0.52, 0.53, 0.54]);
                for e in [-1.0f32, 1.0] {
                    m.boxed(at + Vec3::Z * 0.79 * e, Vec3::new(step - 0.10, 0.075, 0.035), 0.0, frame);
                    m.boxed(at + Vec3::X * (step * 0.5 - 0.06) * e, Vec3::new(0.035, 0.075, 1.6), 0.0, frame);
                }
                for k in 1..4 {
                    m.decal(at + Vec3::new((k as f32 / 4.0 - 0.5) * (step - 0.14), 0.029, 0.0), Vec3::Z, Vec3::X, 1.5, 0.018, Vec3::Y, rgba([0.30, 0.32, 0.36]));
                }
                m.decal(at + Vec3::Y * 0.029, Vec3::X, Vec3::Z, step - 0.2, 0.018, Vec3::Y, rgba([0.30, 0.32, 0.36]));
            });
        }
    }
}

/// A bed of green on a roof's edge at `y`, trailing over it.
pub(super) fn hanging(b: &mut BoatModel, x: [f32; 2], z: f32, y: f32, leaf: Rgb, seed: u64) {
    crate::trees::hedge(&mut b.geo, Vec2::new(x[0], z), Vec2::new(x[1], z), y, 0.34, 0.42, leaf);
    b.geo.lod(Lod::Near, |g| {
        for i in 0..((x[1] - x[0]) / 0.34) as u64 {
            let n = hash2(seed * 31 + u64::from(z > 0.0), i);
            let long = 0.30 + (n % 64) as f32 * 0.010;
            crate::trees::shrub(g, Vec2::new(x[0] + 0.17 + 0.34 * i as f32, z + 0.18 * z.signum()), y - 0.06 - long, 0.11, long * 0.5, mul(leaf, 0.8 + (n >> 8 & 31) as f32 * 0.014));
        }
    });
}

/// A trough of green along the rail, on the deck at `at`.
pub(super) fn trough(b: &mut BoatModel, at: Vec3, wood: Rgb, leaf: Rgb) {
    b.geo.part(Surface::Trim).boxed(at + Vec3::Y * 0.22, Vec3::new(1.7, 0.44, 0.40), 0.0, rgba(wood));
    crate::trees::hedge(&mut b.geo, Vec2::new(at.x - 0.78, at.z), Vec2::new(at.x + 0.78, at.z), at.y + 0.42, 0.42, 0.40, leaf);
}

/// A small windmill on a pole `tall`: three blades `r` out, wound a third of
/// the way around it.
pub(super) fn windmill(b: &mut BoatModel, foot: Vec3, tall: f32, r: f32, paint: Rgb) {
    let m = b.geo.part(Surface::Matte);
    rod(m, foot, foot + Vec3::Y * tall, 0.055, 7, paint);
    let (from, high) = (foot.y + tall * 0.19, tall * 0.76);
    for k in 0..3 {
        let blade = |t: f32, out: f32| {
            let a = (k as f32 / 3.0 + t * 0.34) * TAU;
            let r = r * (1.0 - (2.0 * t - 1.0).powi(4) * 0.35) + out;
            Vec3::new(foot.x + a.cos() * r, from + high * t, foot.z + a.sin() * r)
        };
        for off in [0.0f32, 0.03] {
            let edge = |w: f32| -> Vec<Vec3> { (0..=9).map(|i| blade(i as f32 / 9.0, off)).map(|q| { let round = (q - foot).with_y(0.0).normalize(); q + Vec3::new(-round.z, 0.0, round.x) * w }).collect() };
            let mid = (blade(0.5, 0.0) - foot).with_y(0.0);
            sheet(m, &[edge(-0.15 * r), edge(0.15 * r)], Grain::Along, |_| mid * if off > 0.0 { 1.0 } else { -1.0 }, |_, _, _| mix(paint, [0.9; 3], 0.5));
        }
        for t in [0.12f32, 0.88] {
            let q = blade(t, 0.0);
            rod(m, Vec3::new(foot.x, q.y, foot.z), q, 0.026, 5, paint);
        }
    }
}
