//! [r34-wild] A campground (`nd_sim::wild`): packed gravel over the plot,
//! a camp host's hut and a timber sign at the gate, a washroom block,
//! a couple of low lamps. The pitches, tents, vans and campfires are the
//! renderer's to draw (live, at the pitches the sim lets).

use super::kit::{dirt_band, spot01};
use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::Vec3;
use rand::Rng;

pub fn campground(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let gravel = mix(pal.ground, [0.33, 0.30, 0.26], 0.55);
    let yard = yard(g, c, 0.6, Gravel, mul(gravel, 0.95 + 0.1 * c.wear));
    let front = c.front_face(&yard);
    let timber = mix(pal.bark, [0.36, 0.25, 0.16], 0.5);
    let roof = mul(pick(rng, &pal.concrete), 0.55);
    let half = front.len * 0.5;
    // A box `w` along the face and `d` deep, centred `t` along and `at`
    // out from it: all four corners well inside the lot.
    let fits = |t: f32, at: f32, w: f32, d: f32| {
        [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].iter().all(|(u, v)| {
            let p = front.at(t + u * w, at + v * d);
            c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 0.6
        })
    };
    // The camp host's hut beside the gate, its roof overhanging.
    let hut_t = -half * 0.45;
    if fits(hut_t, -6.0, 5.4, 4.6) {
        front.bx(g, f, Wood, hut_t, 1.3, -6.0, Vec3::new(4.2, 2.6, 3.4), timber);
        front.bx(g, f, Metal, hut_t, 2.75, -6.0, Vec3::new(5.0, 0.3, 4.2), roof);
        // A lit window.
        decal(g, f, Glow, &front, hut_t, 1.5, -4.28, 1.2, 0.7, [1.0, 0.72, 0.38]);
        // [r41-homes] Its door, the window's frame and a step, firewood
        // stacked for sale, a notice board.
        let hut_face = Face::new(front.at(hut_t - 2.1, -4.3), front.at(hut_t + 2.1, -4.3), front.out);
        dirt_band(g, c, &hut_face, Wood, timber, 0.0, 0.0, 0.6);
        g.lod(Lod::Near, |g| {
            front.decal(g, f, Wood, hut_t + 1.15, 1.0, -4.285, 0.9, 2.0, mul(timber, 0.6));
            front.decal(g, f, Matte, hut_t + 1.15, 1.0, -4.283, 0.08, 0.08, [0.6, 0.55, 0.3]);
            front.decal(g, f, Wood, hut_t, 1.5, -4.288, 1.36, 0.86, mul(timber, 1.3));
            front.bx(g, f, Wood, hut_t + 1.15, 0.08, -4.07, Vec3::new(1.2, 0.16, 0.5), mul(timber, 0.8));
            // Firewood bundles on a pallet.
            for k in 0..6 {
                let (x, y) = ((k % 3) as f32 * 0.42, (k / 3) as f32 * 0.29);
                front.bx(g, f, Wood, hut_t - 1.5 + x, 0.285 + y, -3.95, Vec3::new(0.38, 0.3, 0.55), mix(timber, [0.5, 0.4, 0.28], 0.4 + 0.1 * (k % 2) as f32));
            }
            front.bx(g, f, Wood, hut_t - 1.08, 0.07, -3.95, Vec3::new(1.3, 0.14, 0.62), mul(timber, 0.7));
        });
        g.lod(Lod::Mid, |g| {
            let nb = hut_t + 2.9;
            if fits(nb, -3.6, 1.4, 0.5) {
                front.bx(g, f, Wood, nb - 0.6, 0.95, -3.6, Vec3::new(0.1, 1.9, 0.1), timber);
                front.bx(g, f, Wood, nb + 0.6, 0.95, -3.6, Vec3::new(0.1, 1.9, 0.1), timber);
                front.bx(g, f, Wood, nb, 1.45, -3.6, Vec3::new(1.4, 0.9, 0.06), mul(timber, 1.2));
                front.decal(g, f, Matte, nb, 1.45, -3.565, 1.2, 0.7, [0.75, 0.72, 0.62]);
            }
        });
    }
    // The sign at the gate: a board on two posts.
    let sign_t = -half * 0.1;
    if fits(sign_t, -1.6, 3.2, 0.6) {
    front.bx(g, f, Wood, sign_t - 1.3, 1.1, -1.6, Vec3::new(0.18, 2.2, 0.18), timber);
    front.bx(g, f, Wood, sign_t + 1.3, 1.1, -1.6, Vec3::new(0.18, 2.2, 0.18), timber);
    front.bx(g, f, Wood, sign_t, 1.8, -1.6, Vec3::new(2.9, 0.8, 0.12), mul(timber, 1.25));
    // [r41-homes] A little roof over the board, its routed letters.
    g.lod(Lod::Mid, |g| front.bx(g, f, Wood, sign_t, 2.225, -1.6, Vec3::new(3.3, 0.06, 0.5), mul(timber, 0.7)));
    g.lod(Lod::Near, |g| {
        for k in 0..7 {
            front.decal(g, f, Matte, sign_t - 1.05 + k as f32 * 0.35, 1.8, -1.535, 0.22, 0.34, mul(timber, 0.45));
        }
    });
    }
    // The washroom block, set back off the gate.
    let wash_t = half * 0.4;
    if fits(wash_t, -14.0, 9.0, 5.6) {
        front.bx(g, f, Concrete, wash_t, 1.4, -14.0, Vec3::new(8.0, 2.8, 4.5), mul(pick(rng, &pal.concrete), 0.85));
        front.bx(g, f, Metal, wash_t, 2.95, -14.0, Vec3::new(8.6, 0.25, 5.1), roof);
        decal(g, f, Glow, &front, wash_t - 2.0, 2.2, -11.73, 0.9, 0.35, [0.85, 0.95, 1.0]);
        washroom_life(g, c, &front, wash_t, timber);
    }
    // [r41-homes] The bins by the gate: a bear-proof pair and recycling.
    let bin_t = sign_t + 3.2;
    if fits(bin_t, -2.6, 2.8, 1.0) {
        let cols = [[0.14, 0.2, 0.14], [0.14, 0.2, 0.14], [0.12, 0.22, 0.45]];
        for (k, col) in cols.iter().enumerate() {
            let q = front.at(bin_t - 0.75 + 0.75 * k as f32, -2.6);
            crate::props::wheelie_bin(g, f.to_world(q.x, q.y), f.yaw() + front.yaw(), *col, c.wear);
        }
    }
    // Low lamps along the way in.
    for k in 0..2 {
        let p = front.at(sign_t + if k == 0 { -4.0 } else { 4.0 }, -8.0 - 10.0 * k as f32);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.5 {
            lamp_post_in(g, c, p, 3.2, pal.street_lamp);
        }
    }
}

/// [r41-homes] The washroom block's life (the block 8 by 4.5 m centred
/// `t` along the front and 14 m in): its two doors with their signs, a
/// vent pipe, the drinking-water tap and a washing-up sink by it
/// (`Lod::Near`), dirt up its foot and a downpipe (`Lod::Mid`).
fn washroom_life(g: &mut Geometry, c: &Ctx, front: &Face, t: f32, timber: [f32; 3]) {
    let f = &c.frame;
    let wall_d = -14.0 + 2.25;
    let face = Face::new(front.at(t - 4.0, wall_d), front.at(t + 4.0, wall_d), front.out);
    let conc = mul(c.palette.concrete.first().copied().unwrap_or(c.palette.paving), 0.85);
    dirt_band(g, c, &face, Concrete, conc, 0.0, 0.0, 0.7);
    g.lod(Lod::Near, |g| {
        for (k, dt) in [-0.2f32, 1.9].iter().enumerate() {
            face.decal(g, f, Wood, *dt, 1.05, 0.012, 0.9, 2.1, mul(timber, 0.75));
            face.decal(g, f, Matte, *dt, 2.25, 0.014, 0.3, 0.3, if k == 0 { [0.12, 0.25, 0.5] } else { [0.5, 0.12, 0.15] });
        }
        // The tap on its post and the sink trough.
        let tq = face.at(3.2, 0.9);
        f.bx(g, Wood, tq.x, 0.5, tq.y, Vec3::new(0.12, 1.0, 0.12), timber);
        f.bx(g, Metal, tq.x, 0.95, tq.y, Vec3::new(0.05, 0.05, 0.2), [0.55, 0.5, 0.3]);
        face.bx(g, f, Metal, -2.7, 0.85, 0.3, Vec3::new(1.4, 0.25, 0.55), [0.62, 0.63, 0.64]);
        for k in [-1.0f32, 1.0] {
            face.bx(g, f, Metal, -2.7 + k * 0.6, 0.37, 0.3, Vec3::new(0.05, 0.74, 0.05), [0.45, 0.45, 0.46]);
        }
    });
    g.lod(Lod::Mid, |g| {
        let side = if spot01(c, 0xCA4, face.mid(), 0) < 0.5 { -1.0 } else { 1.0 };
        face.bx(g, f, Metal, side * 3.85, 1.4, 0.08, Vec3::new(0.09, 2.8, 0.09), [0.4, 0.4, 0.4]);
        let v = face.at(1.0, -1.6);
        f.bx(g, Matte, v.x, 3.3, v.y, Vec3::new(0.12, 0.7, 0.12), [0.2, 0.2, 0.2]);
    });
}
