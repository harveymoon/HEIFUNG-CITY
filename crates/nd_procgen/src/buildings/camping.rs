//! [r34-wild] A campground (`nd_sim::wild`): packed gravel over the plot,
//! a camp host's hut and a timber sign at the gate, a washroom block,
//! a couple of low lamps. The pitches, tents, vans and campfires are the
//! renderer's to draw (live, at the pitches the sim lets).

use super::parts::*;
use super::Ctx;
use crate::surface::{Geometry, Surface::*};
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
    }
    // The sign at the gate: a board on two posts.
    let sign_t = -half * 0.1;
    if fits(sign_t, -1.6, 3.2, 0.6) {
    front.bx(g, f, Wood, sign_t - 1.3, 1.1, -1.6, Vec3::new(0.18, 2.2, 0.18), timber);
    front.bx(g, f, Wood, sign_t + 1.3, 1.1, -1.6, Vec3::new(0.18, 2.2, 0.18), timber);
    front.bx(g, f, Wood, sign_t, 1.8, -1.6, Vec3::new(2.9, 0.8, 0.12), mul(timber, 1.25));
    }
    // The washroom block, set back off the gate.
    let wash_t = half * 0.4;
    if fits(wash_t, -14.0, 9.0, 5.6) {
        front.bx(g, f, Concrete, wash_t, 1.4, -14.0, Vec3::new(8.0, 2.8, 4.5), mul(pick(rng, &pal.concrete), 0.85));
        front.bx(g, f, Metal, wash_t, 2.95, -14.0, Vec3::new(8.6, 0.25, 5.1), roof);
        decal(g, f, Glow, &front, wash_t - 2.0, 2.2, -11.73, 0.9, 0.35, [0.85, 0.95, 1.0]);
    }
    // Low lamps along the way in.
    for k in 0..2 {
        let p = front.at(sign_t + if k == 0 { -4.0 } else { 4.0 }, -8.0 - 10.0 * k as f32);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.5 {
            lamp_post_in(g, c, p, 3.2, pal.street_lamp);
        }
    }
}
