//! The working ferry of a town with no look of its own: a steel boat with a
//! high bow and a square stern, one closed saloon, an open deck on its roof
//! and the wheelhouse forward of that.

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

/// The open deck over the saloon, and the wheelhouse's floor on it.
const ROOF: f32 = 3.86;

fn hull() -> Hull {
    Hull {
        len: 27.4,
        beam: 7.6,
        draft: 1.6,
        deck: 1.32,
        waist: 0.88,
        bow: End { full: 2.7, round: 0.80, square: 0.0, rake: 2.3, rise: 0.95 },
        stern: End { full: 9.0, round: 0.60, square: 0.82, rake: 0.25, rise: 0.0 },
    }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let pale = mul(p.upper, 0.95);
    h.clad(b.geo.part(SKIN), 40, &bands(&h, mul(p.accent, 0.45), p.upper, p.body), Grain::Up, Wear { grime: 0.8, streak: RUST, seed: 0x91A1 });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 40, -0.40, 0.20, 0.10, mul(RUBBER, 1.4)));
    scuppers(&mut b, &h, SKIN, [-12.5, 9.0], 2.3, 0.42, RUST, 0x91);
    let steel = [0.15, 0.175, 0.165];
    h.floor(b.geo.part(Surface::RoofFelt), 40, 0.0, 0.04, steel);
    let rim = Bulwark { high: 0.92, surface: Surface::Rust, grain: Grain::Up, paint: [p.body, mix(p.body, pale, 0.6)], cap: mul(p.wood, 1.0), gates: super::gates(Livery::Plain), gate: 0.8, quay: QUAY, wood: mul(p.wood, 1.1), iron: p.trim };
    bulwark(&mut b, &h, &rim);
    for s in [-1.0f32, 1.0] {
        for x in [-11.8f32, -8.6, -5.4, -2.2, 1.0, 4.2] {
            tire(&mut b.geo, h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0] + Vec3::new(0.0, -0.42, 0.085 * s), Vec3::Z * s, 0.42);
        }
        bitts(&mut b, Vec3::new(10.6, h.sheer(10.6) + 0.04, 1.15 * s), 0.0);
        bitts(&mut b, Vec3::new(-12.6, h.deck + 0.04, 2.3 * s), 0.0);
    }

    // ── the saloon ──
    let wide = |x: f32| h.half(x) - 0.14;
    let foot = h.deck + 0.03;
    let saloon = Plan { x: [-9.2, 6.9], ends: [(0.25, 0.92), (1.6, 0.35)], wide: &wide };
    let wall = Wall { sill: 0.95, head: 1.95, top: ROOF - 0.14 - foot, pane: 1.35, surface: Surface::Matte, grain: Grain::Up, paint: pale, frame: p.trim, inside: mul(pale, 0.9), lamp: mul(p.lamp, 0.55) };
    house(&mut b, &saloon.line(foot), &wall, mul(p.wood, 0.55));
    benches(&mut b, &Rows { x: [-7.6, 4.4], pitch: 1.2, aisles: &[0.0], aisle: 1.0, clear: &[] }, &|_| foot + 0.02, &|x| wide(x) - 0.2, mix(p.body, [0.3; 3], 0.4), STEEL);
    b.geo.lod(Lod::Near, |g| {
        // A red line along it, the door aft.
        let line = saloon.line(foot);
        bar(g.part(Surface::Trim), &moved(&line, 0.008, 0.0), 0.03, 0.62, 0.10, p.accent);
        g.part(Surface::Matte).boxed(Vec3::new(-9.23, foot + 1.0, 0.9), Vec3::new(0.05, 1.95, 1.3), 0.0, rgba(mix(p.body, pale, 0.25)));
    });

    // ── the deck on its roof ──
    let top = Plan { x: [-9.7, 7.2], ends: [(0.3, 0.92), (1.7, 0.35)], wide: &|x| wide(x) + 0.10 };
    top.deck(&mut b, ROOF, 0.14, &[], (Surface::RoofFelt, mul(steel, 1.15)), p.accent, mul(pale, 0.9));
    let edge = top.line(ROOF);
    rail(&mut b.geo, &moved(&edge, -0.12, 0.0), 1.05, 4, 1.8, p.trim, p.trim);
    benches(&mut b, &Rows { x: [-7.9, -1.0], pitch: 1.35, aisles: &[0.0], aisle: 1.2, clear: &[] }, &|_| ROOF, &|x| top.half(x) - 0.5, p.wood, STEEL);
    stairs(&mut b.geo, Vec3::new(-12.0, foot, -1.7), Vec3::new(-9.6, ROOF, -1.7), 0.8, STEEL, p.trim);
    let cab = Wall { sill: 0.92, head: 1.82, top: 2.02, pane: 0.8, surface: Surface::Matte, grain: Grain::Up, paint: pale, frame: p.trim, inside: mul(p.wood, 0.8), lamp: mul(p.lamp, 0.4) };
    wheelhouse(&mut b, &Cab { x: 3.6, face: 1.0, size: [3.2, 3.5, 0.45], foot: ROOF, floor: ROOF, wall: cab, over: 0.22, roof: [[0.50, 0.52, 0.51], p.accent], helm: true }, p.wood);
    let crown = ROOF + 2.02 + 0.1;
    mast(&mut b.geo, Vec3::new(2.7, crown, 0.0), 7.05 - crown, 0.05, p.trim);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        m.boxed(Vec3::new(3.9, crown + 0.42, 0.0), Vec3::new(0.14, 0.12, 1.5), 0.0, rgba(WHITISH));
        rod(m, Vec3::new(3.9, crown, 0.0), Vec3::new(3.9, crown + 0.38, 0.0), 0.05, 6, p.trim);
        rod(m, Vec3::new(2.9, crown, 0.9), Vec3::new(2.7, crown + 0.8, 0.95), 0.012, 4, STEEL);
        rod(m, Vec3::new(2.9, crown, -0.9), Vec3::new(2.7, crown + 0.8, -0.95), 0.012, 4, STEEL);
    });
    // Two exhausts behind it.
    for s in [-1.0f32, 1.0] {
        stack(b.geo.part(Surface::Matte), Vec3::new(0.7, ROOF, 1.75 * s), 0.10, &[(0.0, 0.30, 0.24, p.accent), (1.35, 0.28, 0.22, SOOT), (1.75, 0.26, 0.20, SOOT)], 0.04, 12);
        raft(&mut b.geo, Vec3::new(5.9, ROOF, 1.1 * s), std::f32::consts::FRAC_PI_2);
        for x in [-7.0f32, -3.0] {
            life_ring(&mut b.geo, Vec3::new(x, ROOF + 0.55, (top.half(x) - 0.10) * s), Vec3::Z * s);
        }
        for x in [-9.1f32, -4.6, 0.6] {
            stand(&mut b, Vec3::new(x, ROOF, (top.half(x) - 0.5) * s), Vec3::Z * s);
        }
        stand(&mut b, Vec3::new(8.6, h.sheer(8.6) + 0.04, 1.5 * s), Vec3::new(0.6, 0.0, s));
        stand(&mut b, Vec3::new(-11.4, foot, 2.6 * s), Vec3::Z * s);
    }
    ensign(&mut b.geo, Vec3::new(-13.3, h.deck + 0.9, 0.0), 1.7, p.accent, p.trim);
    side_lights(&mut b.geo, 4.2, ROOF + 2.30, 1.76);
    lamps(&mut b, &[-7.0, -2.5, 2.0], &[-1.6, 1.6], ROOF - 0.16, foot + 0.02, [-3.3, 3.3], [mul(p.wood, 0.55), pale], p.lamp, 0.048, &[-5.0, 1.5]);
    lamp(&mut b, Vec3::new(1.85, ROOF + 1.9, 1.2), p.lamp, 0.048);
    lamp(&mut b, Vec3::new(1.85, ROOF + 1.9, -1.2), p.lamp, 0.048);
    glimmer(&mut b, Vec3::new(-0.6, ROOF + 2.1, 0.0), p.lamp, 0.120);
    lit(&mut b, [-6.0, 1.6], [-2.8, 2.8], ROOF, true, mul(steel, 1.15));
    b
}
