//! The Kowloon harbor ferry: double-ended, a wheelhouse at each end of a long
//! flat roof, two decks of slatted benches with open sides, stout posts and
//! canvas, green below and white above, one stubby funnel in the middle.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::model::*;
use super::sheet::*;
use super::QUAY;
use crate::color::{mix, mul};
use crate::surface::{Lod, Surface};
use glam::Vec3;
use nd_sim::livery::{Livery, Paint};
use std::f32::consts::PI;

/// What the hull is plated with.
const SKIN: Surface = Surface::Rust;

/// The upper deck's floor, its ceiling and the roof's top over the water.
const UPPER: f32 = 3.42;
const CEILING: f32 = 5.50;
/// Between two posts.
const BAY: f32 = 1.55;

pub(super) fn hull() -> Hull {
    let end = End { full: 3.4, round: 0.58, square: 0.0, rake: 1.5, rise: 0.40 };
    Hull { len: 27.7, beam: 7.6, draft: 1.6, deck: 1.18, waist: 0.86, bow: end, stern: end }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let (green, white, trim) = (p.body, p.upper, p.trim);
    let inside = mix(green, [0.50, 0.55, 0.47], 0.62);
    let ceiling = mul(white, 0.92);
    skin(&mut b, &h, p);

    // ── the main deck ──
    h.floor(b.geo.part(Surface::Wood), 44, 0.0, 0.05, mul(p.wood, 0.72));
    let w = Bulwark { high: 0.94, surface: Surface::Rust, grain: Grain::Up, paint: [green, inside], cap: mul(p.wood, 1.05), gates: super::gates(Livery::Kowloon), gate: 0.75, quay: QUAY, wood: mul(p.wood, 1.1), iron: trim };
    bulwark(&mut b, &h, &w);
    for s in [1.0f32, -1.0] {
        // Stout posts from the bulwark to the deck above, all along the
        // saloon; a header over the openings.
        let line = h.side(s, -10.075, 10.075, 0.11, 0.0, 0.7);
        posts(&mut b.geo, &line, BAY, [0.94, UPPER - h.deck - 0.22], 0.13, trim);
        let head = h.side(s, -10.6, 10.6, 0.03, 0.0, 0.7).into_iter().map(|q| Vec3::new(q.x, 0.0, q.z)).collect::<Vec<_>>();
        fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&head, -0.09, 0.0), 0.17, UPPER - 0.40, 0.24, white));
        blinds(&mut b, &line, BAY, UPPER - 0.42, 1.0, p.canvas, 11);
    }
    // The saloon's ends: a bulkhead with a wide way through.
    for e in [-1.0f32, 1.0] {
        let x = 10.35 * e;
        let w = h.half(x) - 0.12;
        for s in [1.0f32, -1.0] {
            let y0 = h.sheer(x);
            let m = b.geo.part(Surface::Trim);
            m.boxed(Vec3::new(x, (y0 + UPPER - 0.16) * 0.5, s * (w + 0.95) * 0.5), Vec3::new(0.09, UPPER - 0.16 - y0, w - 0.95), 0.0, crate::color::rgba(white));
        }
        b.geo.part(Surface::Trim).boxed(Vec3::new(x, UPPER - 0.36, 0.0), Vec3::new(0.09, 0.40, 1.9), 0.0, crate::color::rgba(white));
        // The working deck outside it.
        for s in [-1.0f32, 1.0] {
            bitts(&mut b, Vec3::new(e * 12.1, h.sheer(12.1), s * 1.0), 0.0);
        }
        b.geo.lod(Lod::Near, |g| {
            let m = g.part(Surface::Matte);
            // A coil of rope.
            for k in 0..4 {
                ring(m, Vec3::new(e * 11.4, h.sheer(11.4) + 0.05 + 0.055 * k as f32, 0.95 * e), Vec3::Y, 0.24 - 0.015 * k as f32, 0.034, 1.0, [12, 5], |_| mul(ROPE, 0.85 + 0.06 * k as f32));
            }
        });
    }

    // ── the upper deck ──
    let deck = |x: f32| (h.half(x * 1.06) - 0.03).max(0.6);
    let plan = Plan { x: [-11.7, 11.7], ends: [(1.5, 0.0); 2], wide: &deck };
    let outline = plan.line(UPPER);
    // Open over the stairs.
    plan.deck(&mut b, UPPER, 0.16, &[[-4.55, -1.95], [1.95, 4.55]], (Surface::Wood, mul(p.wood, 0.70)), green, ceiling);
    // White panels around it, the rings on them, posts to the roof, canvas.
    plate(&mut b.geo, Surface::Trim, &moved(&outline, -0.03, 0.0), 0.86, 0.06, Grain::Along, [white, mul(white, 0.95)]);
    fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&outline, -0.06, 0.0), 0.14, 0.86, 0.05, mul(p.wood, 1.05)));
    for s in [1.0f32, -1.0] {
        let line = plan.side(s, [-7.75, 7.75], 0.10, UPPER);
        let at = posts(&mut b.geo, &line, BAY, [0.86, CEILING - UPPER - 0.01], 0.11, trim);
        // Frames that divide the panels, under the posts.
        b.geo.lod(Lod::Near, |g| at.iter().for_each(|q| g.part(Surface::Trim).boxed(*q + Vec3::new(0.0, 0.42, 0.10 * s), Vec3::new(0.09, 0.80, 0.035), 0.0, crate::color::rgba(mul(green, 1.2)))));
        for w in at.windows(2).step_by(2) {
            let q = (w[0] + w[1]) * 0.5;
            life_ring(&mut b.geo, q + Vec3::new(0.0, 0.46, 0.075 * s), Vec3::Z * s);
        }
        blinds(&mut b, &line, BAY, CEILING - 0.03, 0.88, p.canvas, 29);
        // The green line under the panels and the board over the open sides.
        fitted(&mut b.geo, Surface::Trim, |m| bar(m, &line, 0.13, CEILING - UPPER - 0.17, 0.17, white));
    }

    // ── roof, wheelhouses, funnel ──
    let over = |x: f32| deck(x) + 0.10;
    let top = Plan { x: [-9.3, 9.3], ends: [(1.5, 0.0); 2], wide: &over }.line(CEILING);
    roof(&mut b.geo, Surface::Matte, &top, 0.12, 0.13, 0.13, mul([0.58, 0.60, 0.57], 1.0), green, ceiling);
    for f in [1.0f32, -1.0] {
        wheelhouse_at(&mut b, 9.95 * f, f, p);
    }
    let crown = CEILING + 0.20;
    stack(b.geo.part(Surface::Matte), Vec3::new(0.0, crown, 0.0), 0.0, &[(0.0, 1.02, 0.62, green), (0.38, 1.0, 0.60, white), (0.88, 0.97, 0.58, SOOT), (1.30, 0.95, 0.56, SOOT)], 0.07, 20);
    for (x, z) in [(3.1f32, 1.5f32), (3.1, -1.5), (-3.1, 1.5), (-3.1, -1.5)] {
        cowl(&mut b.geo, Vec3::new(x, crown - 0.05, z), 0.72, 0.13, if x > 0.0 { 0.0 } else { PI }, white, p.accent);
    }
    for x in [-5.6f32, -4.2, 4.2, 5.6] {
        for s in [-1.0f32, 1.0] {
            raft(&mut b.geo, Vec3::new(x, crown - 0.09, 2.55 * s), 0.0);
        }
    }

    // ── what is inside ──
    casing(&mut b, &h, p);
    let below = Rows { x: [-9.24, 9.24], pitch: 1.32, aisles: &[0.0], aisle: 1.56, clear: &[(-6.2, 1.15), (6.2, 1.15)] };
    benches(&mut b, &below, &|x| h.sheer(x) + 0.03, &|x| h.half(x) - 0.42, p.wood, mul(green, 1.3));
    benches(&mut b, &Rows { x: [-7.26, 7.26], clear: &[], ..below }, &|_| UPPER, &|x| deck(x) - 0.42, p.wood, mul(green, 1.3));
    // Those who would rather stand: at the ends of the upper deck, and by
    // the bulwark on the open deck below.
    for e in [1.0f32, -1.0] {
        for (x, z) in [(8.15f32, 2.35f32), (8.15, -2.35)] {
            stand(&mut b, Vec3::new(x * e, UPPER, z), Vec3::Z * z.signum());
        }
        for (x, z) in [(12.35f32, 0.45f32), (11.2, 1.75), (11.2, -1.75), (12.35, -0.45)] {
            stand(&mut b, Vec3::new(x * e, h.sheer(x) + 0.03, z), Vec3::new(e, 0.0, z.signum() * 0.9));
        }
        for z in [0.55f32, -0.55] {
            stand(&mut b, Vec3::new(11.25 * e, UPPER, z), Vec3::X * e);
        }
    }

    // ── lamps ──
    lamps(&mut b, &[-7.75, -3.9, 3.9, 7.75], &[-1.75, 1.75], UPPER - 0.17, h.deck + 0.06, [-3.4, 3.4], [p.wood, ceiling], p.lamp, 0.048, &[-5.6, 5.6]);
    lamps(&mut b, &[-5.4, 0.0, 5.4], &[-1.75, 1.75], CEILING, UPPER, [-3.3, 3.3], [p.wood, ceiling], p.lamp, 0.048, &[-5.0, 5.0]);
    side_lights(&mut b.geo, 9.6, CEILING + 1.30, 1.54);
    b
}

/// The skin in its colors, the strake with its tires.
fn skin(b: &mut BoatModel, h: &Hull, p: &Paint) {
    h.clad(b.geo.part(SKIN), 44, &bands(h, mul(p.accent, 0.42), p.upper, p.body), Grain::Up, Wear { grime: 0.75, streak: RUST, seed: 0x6b6f_77 });
    // The rubbing strake: a baulk of timber shod with rubber.
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 44, -0.27, 0.23, 0.105, mul(RUBBER, 1.4)));
    for s in [1.0f32, -1.0] {
        for k in 0..11 {
            let x = -10.4 + 2.08 * k as f32;
            if (x.abs() - 6.24).abs() < 0.1 {
                continue;
            }
            let out = (h.side(s, x - 0.2, x + 0.2, 0.0, 0.0, 0.4), Vec3::Z * s);
            let q = (out.0[0] + out.0[1]) * 0.5;
            tire(&mut b.geo, q + Vec3::new(0.0, -0.36, 0.085 * s), out.1, 0.40);
        }
    }
    // What the scuppers have run down the paint.
    scuppers(b, h, SKIN, [-10.9, 12.5], 2.6, 0.28, RUST, 7);
}

/// The engine's casing up through both decks, with the stairs at its ends.
fn casing(b: &mut BoatModel, h: &Hull, p: &Paint) {
    let wall = mix(p.upper, p.body, 0.12);
    let y0 = h.deck + 0.03;
    b.geo.part(Surface::Trim).boxed_open(Vec3::new(0.0, (y0 + UPPER - 0.17) * 0.5, 0.0), Vec3::new(3.3, UPPER - 0.17 - y0, 1.25), 0.0, crate::color::rgba(wall));
    b.geo.part(Surface::Trim).boxed_open(Vec3::new(0.0, (UPPER + CEILING) * 0.5, 0.0), Vec3::new(2.2, CEILING - UPPER, 1.1), 0.0, crate::color::rgba(wall));
    for e in [1.0f32, -1.0] {
        let (lo, hi) = (Vec3::new(e * 4.6, y0, 0.0), Vec3::new(e * 1.95, UPPER, 0.0));
        stairs(&mut b.geo, lo, hi, 0.82, mul(p.wood, 0.8), p.trim);
        // A rail around the well above.
        let well = [Vec3::new(e * 1.95, UPPER, 0.5), Vec3::new(e * 4.55, UPPER, 0.5), Vec3::new(e * 4.55, UPPER, -0.5), Vec3::new(e * 1.95, UPPER, -0.5)];
        rail(&mut b.geo, &well, 0.95, 3, 1.0, p.trim, p.wood);
    }
    // Doors in the casing, and a rack of life jackets.
    b.geo.lod(Lod::Near, |g| {
        for s in [-1.0f32, 1.0] {
            g.part(Surface::Matte).boxed(Vec3::new(0.0, y0 + 0.98, 0.64 * s), Vec3::new(0.78, 1.9, 0.03), 0.0, crate::color::rgba(mul(p.body, 1.5)));
            g.part(Surface::Matte).boxed(Vec3::new(1.05, y0 + 1.35, 0.66 * s), Vec3::new(0.55, 0.8, 0.09), 0.0, crate::color::rgba([0.62, 0.15, 0.03]));
        }
    });
}

/// A wheelhouse on the upper deck's end, up through the roof line, looking
/// out to `f`; the one at the bow has someone at the wheel.
fn wheelhouse_at(b: &mut BoatModel, x: f32, f: f32, p: &Paint) {
    let wall = Wall { sill: 1.0, head: 1.92, top: 2.10, pane: 0.78, surface: Surface::Trim, grain: Grain::Along, paint: p.upper, frame: p.trim, inside: mul(p.wood, 0.9), lamp: mul(p.lamp, 0.55) };
    wheelhouse(b, &Cab { x, face: f, size: [2.35, 3.1, 0.42], foot: UPPER, floor: 4.42, wall, over: 0.20, roof: [[0.58, 0.60, 0.57], p.body], helm: f > 0.0 }, p.wood);
    let (foot, back) = (4.42 + wall.top + 0.10, x - f * 0.4);
    if f > 0.0 {
        mast(&mut b.geo, Vec3::new(back, foot, 0.0), 0.46, 0.035, p.trim);
    } else {
        b.geo.lod(Lod::Near, |g| rod(g.part(Surface::Matte), Vec3::new(back, foot, 0.0), Vec3::new(back, foot + 0.42, 0.0), 0.03, 6, p.trim));
    }
}
