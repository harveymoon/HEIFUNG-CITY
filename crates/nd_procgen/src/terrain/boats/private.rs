//! The boats people keep: yachts, sailing boats and runabouts, the same in
//! every town, as they lie at a marina or go out with their owners; and the
//! city's own launches and its works barge.

use super::hull::{At, End, Hull, Wear};
use super::kit::{rod, SOOT, STEEL};
use super::model::{Place, Post};
use super::sheet::{bar, outward, ring, sheet, Grain, Rgb};
use crate::color::{mix, rgba};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::people::BENCH_SEAT;
use glam::{Vec2, Vec3};
use nd_sim::boats::BoatKind;
use nd_sim::ShipKind;
use std::f32::consts::FRAC_PI_2;

const WHITE: Rgb = [0.92, 0.92, 0.9];
/// What keeps weed off a boat's bottom.
const BOTTOM: Rgb = [0.26, 0.055, 0.045];

/// A hull from the keel at `y0` to the deck at `y1`, `len` long and `beam`
/// wide, `bow` of it the bow: flared sides under a sheer, a transom.
fn shape([len, beam, bow]: [f32; 3], [y0, y1]: [f32; 2]) -> Hull {
    Hull {
        len,
        beam,
        draft: -y0,
        deck: y1,
        waist: 0.78,
        bow: End { full: 3.2 - 3.0 * bow / len, round: 0.88, square: 0.0, rake: bow * 0.42, rise: y1 * 0.32 },
        stern: End { full: 9.0, round: 0.5, square: 0.86, rake: 0.04 * beam, rise: 0.0 },
    }
}

/// It, painted: the bottom's paint and a dark line at the water, a rubbing
/// strake, and the deck inside it.
fn build(m: &mut MeshData, h: &Hull, color: Rgb, deck: Rgb) {
    let (y0, y1) = (-h.draft, h.deck);
    let line = (y1 * 0.09).clamp(0.05, 0.22);
    let skin = [(At::Water(y0), BOTTOM), (At::Water(y0 * 0.4), BOTTOM), (At::Water(0.02), BOTTOM), (At::Water(0.02), SOOT), (At::Water(0.02 + line), SOOT), (At::Water(0.02 + line), color), (At::Water(y1 * 0.55), color), (At::Deck(0.0), color)];
    h.clad(m, 18, &skin, Grain::Along, Wear { grime: 0.12, streak: WHITE, seed: (h.len * 10.0) as u64 });
    let (wide, tall) = ((h.beam * 0.022).clamp(0.05, 0.14), (y1 * 0.09).clamp(0.05, 0.14));
    h.strake(m, 18, -tall * 0.4, tall, wide * 0.5, mix(color, deck, 0.7));
    h.floor(m, 18, tall * 0.5, 0.0, deck);
}

fn hull(m: &mut MeshData, size: [f32; 3], y: [f32; 2], color: Rgb, deck: Rgb) -> Hull {
    let h = shape(size, y);
    build(m, &h, color, deck);
    h
}

/// A band painted on both sides of a hull, from `x0` to `x1` and between two
/// heights as shares of the deck's there, `out` before it. (The plates
/// between two rows of the skin stand out a little from its curve.)
fn band(m: &mut MeshData, h: &Hull, [x0, x1]: [f32; 2], [y0, y1]: [f32; 2], out: f32, color: Rgb) {
    let n = ((x1 - x0) / (h.len * 0.05)).ceil().max(1.0) as usize;
    for s in [1.0f32, -1.0] {
        let row = |y: f32| -> Vec<Vec3> { (0..=n).map(|k| x0 + (x1 - x0) * k as f32 / n as f32).map(|x| h.skin(x / (h.len * 0.5), h.sheer(x) * y, s) + Vec3::Z * (out + 0.004 * h.beam) * s).collect() };
        sheet(m, &[row(y0), row(y1)], Grain::Along, |_| Vec3::Z * s, |_, _, _| color);
    }
}

/// Its lights on the gunwale: port red, starboard green, a white one astern
/// on a staff from the deck `down` under the gunwale.
fn lights(m: &mut MeshData, g: &mut MeshData, h: &Hull, down: f32) {
    let x = h.len * 0.28;
    for (s, c) in [(-1.0f32, [2.2f32, 0.15, 0.1]), (1.0, [0.1, 2.0, 0.4])] {
        g.boxed(Vec3::new(x, h.sheer(x) + 0.075, (h.half(x) - 0.08) * s), Vec3::new(0.14, 0.12, 0.08), 0.0, rgba(c));
    }
    let astern = Vec3::new(-h.len * 0.5 + 0.30, h.deck + 0.42, 0.0);
    rod(m, astern - Vec3::Y * (0.42 + down), astern, 0.018, 5, STEEL);
    g.boxed(astern, Vec3::new(0.1, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
}

/// A bench a figure sits on ([`BENCH_SEAT`] up) from `a` to `b` across its
/// middle, `deep` to and fro, let a little into the sole.
fn seat(m: &mut MeshData, a: Vec3, b: Vec3, deep: f32, color: Rgb) {
    m.slab(a + Vec3::Y * BENCH_SEAT, b + Vec3::Y * BENCH_SEAT, deep, BENCH_SEAT + 0.04, rgba(color));
}

/// A steering wheel about `hub`, on its shaft from `from`.
fn wheel(m: &mut MeshData, hub: Vec3, from: Vec3, r: f32) {
    let axis = Vec3::new(-0.86, 0.5, 0.0);
    ring(m, hub, axis, r, 0.017, 1.0, [14, 5], |_| SOOT);
    rod(m, from, hub, 0.022, 5, STEEL);
    for k in 0..3 {
        let (s, c) = (k as f32 / 3.0 * std::f32::consts::TAU).sin_cos();
        rod(m, hub, hub + (Vec3::Z * s + Vec3::new(0.5, 0.86, 0.0) * c) * r, 0.012, 4, STEEL);
    }
}

/// A console with a wheel on its aft face, its foot at `at`.
fn console(m: &mut MeshData, at: Vec3, wide: f32, color: Rgb) {
    m.boxed(at + Vec3::Y * 0.50, Vec3::new(0.34, 1.08, wide), 0.0, rgba(color));
    wheel(m, at + Vec3::new(-0.27, 0.98, 0.0), at + Vec3::new(-0.15, 0.91, 0.0), 0.19);
}

/// A thin rail on posts along a line on deck.
fn rails(m: &mut MeshData, line: &[Vec3], h: f32) {
    for w in line.windows(2) {
        rod(m, w[0] + Vec3::Y * h, w[1] + Vec3::Y * h, 0.018, 5, STEEL);
        rod(m, w[0] + Vec3::Y * h * 0.5, w[1] + Vec3::Y * h * 0.5, 0.010, 4, STEEL);
    }
    line.iter().for_each(|p| rod(m, *p, *p + Vec3::Y * h, 0.016, 5, STEEL));
}

/// How a moored boat looks. The berth's size class is its `Mooring::kind`
/// (a yacht's berth or a small boat's); the look varies within it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoatLook {
    Sailboat,
    /// A low open motor boat with a windscreen and twin outboards.
    Speedboat,
    Yacht,
    /// Two hulls, a wide deck, a low saloon.
    Catamaran,
    /// A billionaire's: 60 m, four decks, a helipad, lit in neon at night.
    Superyacht,
}

/// Length and beam of a superyacht.
pub const SUPERYACHT: (f32, f32) = (60.0, 11.0);

/// A white motor yacht with stepped decks.
fn yacht(m: &mut MeshData, glass: [f32; 3]) -> Hull {
    let (len, beam) = super::boat_size(ShipKind::Yacht);
    let h = hull(m, [len, beam, beam * 1.4], [-1.2, 2.0], WHITE, [0.72, 0.6, 0.45]);
    // A dark stripe along the topsides, a swim platform at the stern.
    band(m, &h, [-len * 0.5 + 0.3, len * 0.42], [0.52, 0.70], 0.012, [0.1, 0.14, 0.25]);
    m.boxed(Vec3::new(-len * 0.5 - 0.1, 0.35, 0.0), Vec3::new(2.4, 0.2, beam * 0.72), 0.0, rgba([0.72, 0.6, 0.45]));
    // Saloon deck and its window band.
    m.boxed(Vec3::new(-1.5, 3.0, 0.0), Vec3::new(len * 0.5, 2.0, beam * 0.78), 0.0, rgba(WHITE));
    m.boxed(Vec3::new(-1.5, 3.2, 0.0), Vec3::new(len * 0.5 + 0.05, 0.8, beam * 0.785), 0.0, rgba(glass));
    // Upper deck, set back, then the flybridge and radar arch.
    m.boxed(Vec3::new(-2.0, 4.85, 0.0), Vec3::new(len * 0.32, 1.7, beam * 0.65), 0.0, rgba(WHITE));
    m.boxed(Vec3::new(-0.9, 5.0, 0.0), Vec3::new(len * 0.1, 0.7, beam * 0.655), 0.0, rgba(glass));
    m.boxed(Vec3::new(-3.0, 5.85, 0.0), Vec3::new(len * 0.22, 0.3, beam * 0.7), 0.0, rgba([0.85, 0.85, 0.83]));
    for s in [-1.0f32, 1.0] {
        m.beam(Vec3::new(-3.5, 5.7, s * beam * 0.3), Vec3::new(-3.0, 7.4, s * beam * 0.15), 0.2, rgba(WHITE));
    }
    m.boxed(Vec3::new(-3.0, 7.45, 0.0), Vec3::new(0.6, 0.25, beam * 0.35), 0.0, rgba(WHITE));
    // The flybridge: a wheel, a bench across, rails; and rails about the bow.
    let top = 6.0;
    console(m, Vec3::new(-0.95, top, 0.0), 1.3, WHITE);
    seat(m, Vec3::new(-4.7, top, -1.5), Vec3::new(-4.7, top, 1.5), 0.55, [0.78, 0.74, 0.66]);
    let (x, z) = (len * 0.11, beam * 0.33);
    rails(m, &[Vec3::new(-3.0 + x, top, -z), Vec3::new(-3.0 - x * 0.3, top, -z), Vec3::new(-2.8 - x, top, -z), Vec3::new(-2.8 - x, top, z), Vec3::new(-3.0 - x * 0.3, top, z), Vec3::new(-3.0 + x, top, z)], 0.85);
    for s in [-1.0f32, 1.0] {
        rails(m, &[4.4f32, 6.2, 8.2, 9.8, 10.7].map(|x| Vec3::new(x, h.sheer(x), (h.half(x) - 0.14).max(0.0) * s)), 0.75);
    }
    h
}

/// A small sailing boat, her sails up.
fn sailboat(m: &mut MeshData, glass: [f32; 3]) -> Hull {
    let (len, beam) = super::boat_size(ShipKind::Sailboat);
    let h = hull(m, [len, beam, 2.2], [-0.8, 0.7], WHITE, [0.7, 0.6, 0.45]);
    m.boxed(Vec3::new(-0.6, 1.05, 0.0), Vec3::new(3.2, 0.7, 1.8), 0.0, rgba(WHITE));
    m.boxed(Vec3::new(-0.6, 1.1, 0.0), Vec3::new(3.25, 0.25, 1.85), 0.0, rgba(glass));
    // Mast, boom, mainsail and jib (both faces of each sail).
    let mast = 0.9;
    let top = 11.0;
    m.boxed(Vec3::new(mast, (0.7 + top) * 0.5, 0.0), Vec3::new(0.14, top - 0.7, 0.14), 0.0, rgba([0.8, 0.8, 0.8]));
    m.boxed(Vec3::new(mast - 1.9, 1.9, 0.0), Vec3::new(3.8, 0.12, 0.12), 0.0, rgba([0.8, 0.8, 0.8]));
    let sail = rgba([0.96, 0.95, 0.92]);
    let (a, b, c) = (Vec3::new(mast - 0.1, top - 0.3, 0.0), Vec3::new(mast - 0.1, 2.0, 0.0), Vec3::new(mast - 3.7, 2.0, 0.0));
    m.tri_facing(a, b, c, Vec3::Z, sail);
    m.tri_facing(a, b, c, -Vec3::Z, sail);
    let (a, b, c) = (Vec3::new(mast + 0.1, top - 1.5, 0.0), Vec3::new(len * 0.5 - 0.3, 0.8, 0.0), Vec3::new(mast + 0.2, 1.2, 0.0));
    m.tri_facing(a, b, c, Vec3::Z, sail);
    m.tri_facing(a, b, c, -Vec3::Z, sail);
    // Stays, a bench along either side of the cockpit, the tiller.
    let masthead = Vec3::new(mast, top - 0.1, 0.0);
    for q in [Vec3::new(len * 0.5 - 0.15, 0.95, 0.0), Vec3::new(-len * 0.5 + 0.1, 0.8, 0.0), Vec3::new(mast - 0.3, 0.75, 1.38), Vec3::new(mast - 0.3, 0.75, -1.38)] {
        rod(m, masthead, q, 0.012, 4, STEEL);
    }
    for s in [-1.0f32, 1.0] {
        seat(m, Vec3::new(-4.1, 0.75, 0.98 * s), Vec3::new(-2.35, 0.75, 0.98 * s), 0.44, [0.62, 0.46, 0.28]);
    }
    rod(m, Vec3::new(-4.45, 1.12, 0.0), Vec3::new(-3.45, 1.36, 0.42), 0.026, 5, [0.42, 0.26, 0.12]);
    // The rudder it turns, hung on the transom.
    m.boxed(Vec3::new(-4.5, 0.45, 0.0), Vec3::new(0.36, 1.45, 0.06), 0.0, rgba(WHITE));
    h
}

/// A low open motor boat: a raked windscreen, a wheel, a bench for two and
/// one across the stern, twin outboards.
fn runabout(m: &mut MeshData, paint: Rgb, seats: Rgb, glass: Rgb) -> Hull {
    let (len, beam) = BoatKind::Runabout.size();
    let deck = 0.65;
    let h = hull(m, [len, beam, 2.6], [-0.5, 0.6], paint, [0.85, 0.82, 0.76]);
    let line = |y: f32, back: f32| [(-0.35f32, 1.12f32), (0.45, 1.02), (0.95, 0.62), (1.10, 0.0), (0.95, -0.62), (0.45, -1.02), (-0.35, -1.12)].map(|(x, z)| Vec3::new(x - back, y, z)).to_vec();
    let rows = [line(deck - 0.04, 0.0), line(deck + 0.62, 0.34)];
    let away = outward(&rows[0]);
    sheet(m, &rows, Grain::Along, |c| away[c], |_, _, _| glass);
    sheet(m, &rows, Grain::Along, |c| -away[c], |_, _, _| glass);
    bar(m, &rows[1], 0.03, 0.0, 0.03, STEEL);
    console(m, Vec3::new(0.20, deck, 0.42), 0.62, [0.80, 0.78, 0.72]);
    for (x, half) in [(-1.25f32, 0.86f32), (-3.1, 1.0)] {
        seat(m, Vec3::new(x, deck, -half), Vec3::new(x, deck, half), 0.50, seats);
        m.boxed(Vec3::new(x - 0.29, deck + 0.46, 0.0), Vec3::new(0.09, 0.80, half * 2.0 + 0.04), 0.0, rgba(mix(seats, WHITE, 0.25)));
    }
    for s in [-0.45f32, 0.45] {
        m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.4, s), Vec3::new(0.6, 1.0, 0.4), 0.0, rgba([0.12, 0.12, 0.14]));
    }
    h
}

/// The meshes of a boat look, bow along +x, waterline at 0: the lit body,
/// and its glow (navigation lights, the superyacht's neon).
pub fn boat_look_mesh(look: BoatLook, palette: &Palette) -> (MeshData, MeshData) {
    let mut m = MeshData::default();
    let mut glow = MeshData::default();
    let glass = palette.glass_dark;
    match look {
        BoatLook::Sailboat => {
            sailboat(&mut m, glass);
        }
        BoatLook::Yacht => {
            yacht(&mut m, glass);
        }
        BoatLook::Speedboat => {
            runabout(&mut m, [0.08, 0.12, 0.22], [0.8, 0.3, 0.2], glass);
            glow.boxed(Vec3::new(3.0, 0.75, 0.0), Vec3::new(0.12, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        BoatLook::Catamaran => {
            let (len, beam) = (18.0f32, 8.0f32);
            for s in [-1.0f32, 1.0] {
                let mut h = MeshData::default();
                hull(&mut h, [len, 2.4, 3.0], [-0.9, 1.3], WHITE, [0.75, 0.65, 0.5]);
                m.append_transformed(&h, Vec3::new(0.0, 0.0, s * (beam * 0.5 - 1.2)), 0.0);
            }
            m.boxed(Vec3::new(-1.0, 1.55, 0.0), Vec3::new(len * 0.8, 0.5, beam * 0.9), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(-2.0, 2.65, 0.0), Vec3::new(len * 0.36, 1.7, beam * 0.75), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(-2.0, 2.75, 0.0), Vec3::new(len * 0.365, 0.8, beam * 0.755), 0.0, rgba(glass));
            m.boxed(Vec3::new(-3.0, 3.6, 0.0), Vec3::new(len * 0.2, 0.25, beam * 0.6), 0.0, rgba([0.85, 0.85, 0.83]));
            // On the roof the wheel, a bench, rails.
            console(&mut m, Vec3::new(-1.45, 3.725, 0.0), 1.1, WHITE);
            seat(&mut m, Vec3::new(-4.45, 3.725, -1.2), Vec3::new(-4.45, 3.725, 1.2), 0.5, [0.78, 0.74, 0.66]);
            rails(&mut m, &[(-1.3f32, -2.3f32), (-3.0, -2.3), (-4.7, -2.3), (-4.7, 2.3), (-3.0, 2.3), (-1.3, 2.3)].map(|(x, z)| Vec3::new(x, 3.725, z)), 0.8);
            rod(&mut m, Vec3::new(-3.3, 3.72, 1.6), Vec3::new(-3.3, 6.0, 1.6), 0.04, 6, WHITE);
            glow.boxed(Vec3::new(-3.3, 6.08, 1.6), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
            for (s, c) in [(-1.0f32, [2.2f32, 0.15, 0.1]), (1.0, [0.1, 2.0, 0.4])] {
                glow.boxed(Vec3::new(4.6, 1.855, 3.50 * s), Vec3::new(0.14, 0.12, 0.08), 0.0, rgba(c));
            }
        }
        BoatLook::Superyacht => {
            let (len, beam) = SUPERYACHT;
            let hull_c = [0.06, 0.07, 0.09];
            let h = hull(&mut m, [len, beam, beam * 1.8], [-3.0, 3.2], hull_c, [0.62, 0.5, 0.36]);
            // White superstructure in four decks stepping back from the bow,
            // each with a band of dark glass, and a swim deck astern.
            let decks = [(0.0f32, 0.62f32, 0.86f32), (2.7, 0.5, 0.8), (5.2, 0.36, 0.7), (7.5, 0.2, 0.55)];
            for (k, (dy, l, b)) in decks.iter().enumerate() {
                let y = 3.2 + dy;
                let x = -len * 0.08 - k as f32 * 2.0;
                let tall = decks.get(k + 1).map_or(2.5, |next| next.0 - dy);
                m.boxed(Vec3::new(x, y + tall * 0.5, 0.0), Vec3::new(len * l, tall, beam * b), 0.0, rgba(WHITE));
                m.boxed(Vec3::new(x, y + 1.35, 0.0), Vec3::new(len * l + 0.06, 1.1, beam * b + 0.06), 0.0, rgba(glass));
                // A neon line under each deck's overhang.
                glow.boxed(Vec3::new(x, y + 0.05, 0.0), Vec3::new(len * l * 0.98, 0.08, beam * b + 0.1), 0.0, rgba([0.2, 1.3, 2.2]));
            }
            m.boxed(Vec3::new(-len * 0.5 - 0.4, 0.5, 0.0), Vec3::new(4.0, 0.3, beam * 0.72), 0.0, rgba([0.62, 0.5, 0.36]));
            // A helipad on the foredeck, a mast and radar dome on top.
            let pad = Vec3::new(len * 0.28, 3.35, 0.0);
            m.cylinder(Vec2::new(pad.x, pad.z), beam * 0.36, beam * 0.36, 3.2, 3.4, 16, rgba([0.18, 0.2, 0.22]));
            glow.frustum(&MeshData::ngon(Vec2::new(pad.x, pad.z), beam * 0.33, 16, 0.0, 3.42), &MeshData::ngon(Vec2::new(pad.x, pad.z), beam * 0.33, 16, 0.0, 3.47), rgba([1.6, 1.4, 0.5]));
            m.boxed(Vec3::new(-len * 0.12, 14.5, 0.0), Vec3::new(0.3, 4.0, 0.3), 0.0, rgba(WHITE));
            m.cylinder(Vec2::new(-len * 0.12 - 1.5, 0.0), 0.9, 0.9, 12.7, 13.6, 10, rgba(WHITE));
            // Underwater lights around the stern, a neon stripe on the hull.
            band(&mut glow, &h, [-len * 0.49, len * 0.44], [0.48, 0.52], 0.03, [1.8, 0.2, 1.4]);
            glow.boxed(Vec3::new(-len * 0.45, -0.25, 0.0), Vec3::new(4.0, 0.05, beam * 0.9), 0.0, rgba([0.2, 1.1, 1.8]));
        }
    }
    (m, glow)
}

/// The looks of a private boat (`nd_sim::boats::Boat`): its kind and a
/// variant (0..4) from its seed, so a marina's boats are not all alike.
pub fn private_boat_variants(kind: BoatKind) -> u8 {
    match kind {
        BoatKind::Yacht => 2,
        // [r18-eboats] The city's boats all look alike.
        k if k.is_emergency() => 1,
        _ => 3,
    }
}

/// [r45-people] Where a jet ski's rider sits (their hips): over its seat, the
/// bars where `person::Saddle::default` has them.
pub const JET_SKI_SEAT: Vec3 = Vec3::new(-0.05, 0.84, 0.0);

/// Where people are on a private boat that is out: first whoever steers it,
/// then those with them, as many as there is room for. (Whoever is in the
/// closed cabin of a launch or a barge is not seen.)
pub fn private_boat_places(kind: BoatKind, variant: u8) -> &'static [Place] {
    const fn at(x: f32, y: f32, z: f32, yaw: f32, post: Post) -> Place {
        Place { at: Vec3::new(x, y, z), yaw, post }
    }
    match kind {
        BoatKind::Runabout => const { &[at(-0.50, 0.65, 0.42, 0.0, Post::Helm), at(-1.25, 0.65, -0.42, 0.0, Post::Seat), at(-3.1, 0.65, 0.55, 0.0, Post::Seat), at(-3.1, 0.65, -0.50, 0.0, Post::Seat)] },
        BoatKind::Sailboat => const { &[at(-3.55, 0.75, 0.98, -FRAC_PI_2, Post::Seat), at(-2.80, 0.75, -0.98, FRAC_PI_2, Post::Seat), at(-2.75, 0.75, 0.98, -FRAC_PI_2, Post::Seat), at(-3.65, 0.75, -0.98, FRAC_PI_2, Post::Seat)] },
        BoatKind::Yacht if variant == 1 => const { &[at(-2.12, 3.725, 0.0, 0.0, Post::Helm), at(-4.45, 3.725, 0.7, 0.0, Post::Seat), at(-4.45, 3.725, -0.6, 0.0, Post::Seat), at(-2.9, 3.725, -1.95, -FRAC_PI_2, Post::Rail)] },
        BoatKind::Yacht => const { &[at(-1.62, 6.0, 0.0, 0.0, Post::Helm), at(-4.7, 6.0, 0.8, 0.0, Post::Seat), at(-4.7, 6.0, -0.7, 0.0, Post::Seat), at(-3.0, 6.0, 1.62, FRAC_PI_2, Post::Rail)] },
        BoatKind::JetSki => const { &[at(JET_SKI_SEAT.x, JET_SKI_SEAT.y, JET_SKI_SEAT.z, 0.0, Post::Helm)] },
        BoatKind::FishingBoat => const { &[at(-0.88, 0.70, 0.0, 0.0, Post::Helm), at(-2.35, 0.70, 0.62, 2.5, Post::Rail), at(-2.0, 0.70, -0.68, -2.2, Post::Rail), at(1.7, 0.70, 0.42, 1.2, Post::Rail)] },
        BoatKind::PoliceBoat | BoatKind::Fireboat | BoatKind::WaterAmbulance | BoatKind::WorksBarge => &[],
    }
}

/// [r23-islands] Deck height of the works barge (its cargo stands on it).
pub const WORKS_BARGE_DECK_Y: f32 = 1.2;

/// A private boat's meshes, bow along +x, waterline at 0: the lit body,
/// its glow (navigation lights) and what is not always there:
/// [r18-eboats] an emergency boat's light bar (shown, flashing, on a call),
/// a laden barge's cargo.
pub fn private_boat_mesh(kind: BoatKind, variant: u8, palette: &Palette) -> (MeshData, MeshData, MeshData) {
    let mut m = MeshData::default();
    let mut glow = MeshData::default();
    let mut extra = MeshData::default();
    let glass = palette.glass_dark;
    const HULLS: [[f32; 3]; 3] = [[0.92, 0.92, 0.9], [0.1, 0.16, 0.3], [0.55, 0.1, 0.12]];
    let tint = HULLS[variant as usize % HULLS.len()];
    match kind {
        BoatKind::Runabout => {
            let h = runabout(&mut m, tint, [[0.8, 0.3, 0.2], [0.85, 0.82, 0.76], [0.2, 0.25, 0.3]][variant as usize % 3], glass);
            lights(&mut m, &mut glow, &h, 0.0);
        }
        BoatKind::Sailboat => {
            let h = sailboat(&mut m, glass);
            if variant > 0 {
                // A colored hull stripe.
                band(&mut m, &h, [-4.3, 3.9], [0.58, 0.80], 0.008, tint);
            }
            glow.boxed(Vec3::new(0.9, 11.1, 0.0), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
            lights(&mut m, &mut glow, &h, 0.0);
        }
        BoatKind::Yacht => {
            if variant == 1 {
                (m, glow) = boat_look_mesh(BoatLook::Catamaran, palette);
            } else {
                let h = yacht(&mut m, glass);
                lights(&mut m, &mut glow, &h, 0.0);
                glow.boxed(Vec3::new(-3.0, 7.68, 0.0), Vec3::new(0.2, 0.2, 0.2), 0.0, rgba([2.0, 2.0, 1.8]));
            }
        }
        BoatKind::JetSki => {
            let (len, beam) = kind.size();
            let body = [[0.95, 0.95, 0.95], [0.1, 0.5, 0.95], [0.95, 0.75, 0.1]][variant as usize % 3];
            hull(&mut m, [len, beam, 1.2], [-0.25, 0.45], body, [0.15, 0.15, 0.17]);
            // The seat and the handlebar pod.
            m.boxed(Vec3::new(-0.4, 0.62, 0.0), Vec3::new(1.5, 0.3, 0.5), 0.0, rgba([0.12, 0.12, 0.14]));
            m.boxed(Vec3::new(0.55, 0.67, 0.0), Vec3::new(0.35, 0.51, 0.8), 0.0, rgba(body));
            m.boxed(Vec3::new(0.6, 0.95, 0.0), Vec3::new(0.08, 0.08, 0.9), 0.0, rgba([0.1, 0.1, 0.1]));
            glow.boxed(Vec3::new(len * 0.45, 0.55, 0.0), Vec3::new(0.08, 0.08, 0.08), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        BoatKind::FishingBoat => {
            let (len, beam) = kind.size();
            let h = hull(&mut m, [len, beam, 2.0], [-0.55, 0.65], tint, [0.82, 0.8, 0.74]);
            // The center console with its T-top and the rod holders aft.
            m.boxed(Vec3::new(0.2, 1.05, 0.0), Vec3::new(1.2, 0.8, 1.1), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(0.7, 1.4, 0.0), Vec3::new(0.12, 0.45, 1.0), 0.0, rgba(glass));
            wheel(&mut m, Vec3::new(-0.52, 1.36, 0.0), Vec3::new(-0.38, 1.27, 0.0), 0.18);
            for s in [-0.45f32, 0.45] {
                m.beam(Vec3::new(-0.3, 1.0, s), Vec3::new(-0.3, 2.4, s), 0.05, rgba([0.75, 0.75, 0.75]));
                m.beam(Vec3::new(0.7, 1.0, s), Vec3::new(0.7, 2.4, s), 0.05, rgba([0.75, 0.75, 0.75]));
            }
            m.boxed(Vec3::new(0.2, 2.45, 0.0), Vec3::new(1.6, 0.08, 1.4), 0.0, rgba([0.2, 0.3, 0.45]));
            for k in 0..4 {
                let z = (k as f32 - 1.5) * 0.45;
                m.beam(Vec3::new(-len * 0.5 + 0.8, 0.7, z), Vec3::new(-len * 0.5 - 0.4, 2.6, z * 1.6), 0.03, rgba([0.15, 0.15, 0.15]));
            }
            m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.4, 0.0), Vec3::new(0.6, 1.0, 0.45), 0.0, rgba([0.12, 0.12, 0.14]));
            lights(&mut m, &mut glow, &h, 0.0);
            glow.boxed(Vec3::new(0.2, 2.55, 0.0), Vec3::new(0.12, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
        }
        // [r18-eboats] The city's emergency boats.
        BoatKind::PoliceBoat => {
            // A dark-blue launch: a white band with a checkered stripe
            // along the sheer, a cabin forward, twin outboards, a blue
            // light bar and a searchlight on the cabin roof.
            let (len, beam) = kind.size();
            let navy = [0.06, 0.1, 0.24];
            let h = hull(&mut m, [len, beam, 3.0], [-0.7, 0.9], navy, [0.55, 0.56, 0.58]);
            band(&mut m, &h, [-len * 0.5 + 0.2, len * 0.36], [0.48, 0.78], 0.010, WHITE);
            for k in 0..8 {
                let x = -len * 0.5 + 1.0 + k as f32 * 0.98;
                band(&mut m, &h, [x, x + 0.49], [0.55, 0.71], 0.020, [0.1, 0.25, 0.75]);
            }
            m.boxed(Vec3::new(0.9, 1.7, 0.0), Vec3::new(3.6, 1.6, beam * 0.78), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(1.0, 2.05, 0.0), Vec3::new(3.65, 0.7, beam * 0.8), 0.0, rgba(glass));
            m.boxed(Vec3::new(0.9, 2.58, 0.0), Vec3::new(3.9, 0.12, beam * 0.86), 0.0, rgba([0.2, 0.22, 0.26]));
            m.beam(Vec3::new(0.0, 2.6, 0.0), Vec3::new(0.0, 3.8, 0.0), 0.05, rgba([0.75, 0.75, 0.75]));
            m.boxed(Vec3::new(1.9, 2.8, 0.0), Vec3::new(0.35, 0.3, 0.35), 0.0, rgba([0.25, 0.25, 0.27]));
            // The fender around the hull, black, under the gunwale's strake.
            h.strake(&mut m, 18, -0.21, 0.17, 0.11, [0.08, 0.08, 0.09]);
            for s in [-0.6f32, 0.6] {
                m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.45, s), Vec3::new(0.6, 1.1, 0.45), 0.0, rgba([0.12, 0.12, 0.14]));
            }
            lights(&mut m, &mut glow, &h, 0.0);
            glow.boxed(Vec3::new(0.0, 3.85, 0.0), Vec3::new(0.12, 0.12, 0.12), 0.0, rgba([2.0, 2.0, 1.8]));
            glow.boxed(Vec3::new(2.1, 2.8, 0.0), Vec3::new(0.06, 0.2, 0.2), 0.0, rgba([2.4, 2.4, 2.2]));
            extra.boxed(Vec3::new(0.9, 2.75, -beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([0.2, 0.45, 3.2]));
            extra.boxed(Vec3::new(0.9, 2.75, beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([0.25, 0.5, 3.0]));
        }
        BoatKind::Fireboat => {
            // A red fireboat: a white deckhouse, a tower with a monitor at
            // its top and two more at the bow, hose reels, a red light bar.
            let (len, beam) = kind.size();
            let red = [0.62, 0.06, 0.05];
            let h = hull(&mut m, [len, beam, 4.0], [-1.3, 1.5], red, [0.4, 0.4, 0.42]);
            band(&mut m, &h, [-len * 0.5 + 0.2, len * 0.42], [0.76, 0.94], 0.012, WHITE);
            m.boxed(Vec3::new(-1.2, 2.85, 0.0), Vec3::new(6.0, 2.7, beam * 0.74), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(0.6, 3.5, 0.0), Vec3::new(2.2, 0.8, beam * 0.76), 0.0, rgba(glass));
            m.boxed(Vec3::new(-1.05, 4.25, 0.0), Vec3::new(6.5, 0.16, beam * 0.8), 0.0, rgba([0.25, 0.25, 0.27]));
            // The tower and its monitor.
            let steel = rgba([0.8, 0.12, 0.08]);
            for (dz, dx) in [(-0.7f32, -0.7f32), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
                m.beam(Vec3::new(-2.2 + dx, 4.3, dz), Vec3::new(-2.2 + dx * 0.4, 8.6, dz * 0.4), 0.09, steel);
            }
            m.boxed(Vec3::new(-2.2, 8.7, 0.0), Vec3::new(1.4, 0.3, 1.4), 0.0, steel);
            m.boxed(Vec3::new(-1.6, 9.0, 0.0), Vec3::new(1.2, 0.35, 0.35), 0.0, rgba([0.82, 0.78, 0.7]));
            m.beam(Vec3::new(-2.6, 8.8, 0.0), Vec3::new(-2.6, 9.5, 0.0), 0.05, rgba([0.75, 0.75, 0.75]));
            // Bow monitors.
            for z in [-1.2f32, 1.2] {
                m.beam(Vec3::new(len * 0.5 - 3.6, 1.5, z), Vec3::new(len * 0.5 - 3.6, 2.3, z), 0.12, steel);
                m.boxed(Vec3::new(len * 0.5 - 3.2, 2.4, z), Vec3::new(1.0, 0.25, 0.25), 0.0, rgba([0.82, 0.78, 0.7]));
            }
            // Hose reels aft.
            for z in [-1.4f32, 1.4] {
                m.boxed(Vec3::new(-len * 0.5 + 2.0, 1.9, z), Vec3::new(1.0, 0.8, 0.6), 0.0, rgba([0.9, 0.75, 0.1]));
            }
            lights(&mut m, &mut glow, &h, 0.0);
            glow.boxed(Vec3::new(-2.6, 9.5, 0.0), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
            extra.boxed(Vec3::new(0.2, 4.45, -beam * 0.2), Vec3::new(0.4, 0.2, beam * 0.3), 0.0, rgba([3.2, 0.2, 0.15]));
            extra.boxed(Vec3::new(0.2, 4.45, beam * 0.2), Vec3::new(0.4, 0.2, beam * 0.3), 0.0, rgba([3.0, 0.35, 0.1]));
        }
        BoatKind::WaterAmbulance => {
            // A white rescue boat: a yellow and green checkered band, a
            // cabin with a stretcher bay aft, blue and red lights.
            let (len, beam) = kind.size();
            let h = hull(&mut m, [len, beam, 3.2], [-0.75, 0.95], WHITE, [0.6, 0.62, 0.64]);
            for k in 0..20 {
                let x = -len * 0.5 + 0.3 + k as f32 * 0.52;
                band(&mut m, &h, [x, x + 0.52], [0.52, 0.90], 0.010, if k % 2 == 0 { [0.95, 0.85, 0.05] } else { [0.1, 0.55, 0.2] });
            }
            m.boxed(Vec3::new(0.4, 1.8, 0.0), Vec3::new(4.6, 1.7, beam * 0.8), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(1.6, 2.15, 0.0), Vec3::new(2.0, 0.7, beam * 0.82), 0.0, rgba(glass));
            // A red cross each side of the cabin.
            for z in [-1.0f32, 1.0] {
                let zz = z * beam * 0.405;
                m.boxed(Vec3::new(-0.6, 1.9, zz), Vec3::new(1.0, 0.3, 0.04), 0.0, rgba([0.8, 0.05, 0.05]));
                m.boxed(Vec3::new(-0.6, 1.9, zz), Vec3::new(0.3, 1.0, 0.04), 0.0, rgba([0.8, 0.05, 0.05]));
            }
            m.boxed(Vec3::new(0.4, 2.72, 0.0), Vec3::new(4.9, 0.12, beam * 0.86), 0.0, rgba([0.3, 0.3, 0.32]));
            for s in [-0.6f32, 0.6] {
                m.boxed(Vec3::new(-len * 0.5 - 0.3, 0.45, s), Vec3::new(0.6, 1.1, 0.45), 0.0, rgba([0.12, 0.12, 0.14]));
            }
            lights(&mut m, &mut glow, &h, 0.0);
            extra.boxed(Vec3::new(1.2, 2.86, -beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([0.2, 0.45, 3.2]));
            extra.boxed(Vec3::new(1.2, 2.86, beam * 0.22), Vec3::new(0.35, 0.18, beam * 0.36), 0.0, rgba([3.2, 0.2, 0.15]));
        }
        BoatKind::WorksBarge => {
            // [r22-islands] A self-propelled deck barge (a landing craft):
            // a flat steel box hull, low bulwarks, the wheelhouse aft and
            // the bow ramp raised forward. The third mesh is its deck
            // cargo (shown while laden): pallets of blocks, rebar bundles,
            // bagged cement and a gravel skip, and a small excavator.
            let (len, beam) = kind.size();
            let hullc = [[0.75, 0.42, 0.08], [0.18, 0.3, 0.42], [0.3, 0.32, 0.3]][variant as usize % 3];
            let steel = [0.36, 0.37, 0.38];
            let deck_y = WORKS_BARGE_DECK_Y;
            m.boxed(Vec3::new(0.0, 0.1, 0.0), Vec3::new(len, 2.2, beam), 0.0, rgba(hullc));
            m.boxed(Vec3::new(0.0, deck_y + 0.02, 0.0), Vec3::new(len - 0.6, 0.06, beam - 0.6), 0.0, rgba(steel));
            // Bulwarks either side, black rubbing strake.
            for z in [-1.0f32, 1.0] {
                m.boxed(Vec3::new(-0.5, deck_y + 0.45, z * (beam * 0.5 - 0.15)), Vec3::new(len - 3.0, 0.9, 0.3), 0.0, rgba(hullc));
                m.boxed(Vec3::new(0.0, 0.85, z * beam * 0.5), Vec3::new(len + 0.1, 0.3, 0.2), 0.0, rgba([0.08, 0.08, 0.09]));
            }
            // The bow ramp, raised and tilted back a little, its hinges.
            let ramp_x = len * 0.5 - 0.2;
            let (foot, head) = (Vec3::new(ramp_x, deck_y - 0.02, 0.0), Vec3::new(ramp_x + 0.40, deck_y + 3.2, 0.0));
            m.slab(foot, head, beam - 0.8, 0.30, rgba(steel));
            for z in [-1.0f32, 1.0] {
                let z = Vec3::Z * z * (beam * 0.5 - 0.5);
                m.beam(Vec3::new(ramp_x - 2.5, deck_y + 0.04, 0.0) + z, foot.lerp(head, 0.92) + z, 0.06, rgba([0.2, 0.2, 0.2]));
            }
            // The wheelhouse aft on its deckhouse, a mast with the lights.
            let wx = -len * 0.5 + 2.6;
            m.boxed(Vec3::new(wx, deck_y + 1.1, 0.0), Vec3::new(4.2, 2.2, beam - 1.2), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(wx + 0.2, deck_y + 3.1, 0.0), Vec3::new(2.6, 1.8, 3.2), 0.0, rgba(WHITE));
            m.boxed(Vec3::new(wx + 0.25, deck_y + 3.4, 0.0), Vec3::new(2.65, 0.7, 3.25), 0.0, rgba(glass));
            m.boxed(Vec3::new(wx + 0.2, deck_y + 4.05, 0.0), Vec3::new(3.0, 0.12, 3.6), 0.0, rgba([0.25, 0.25, 0.27]));
            m.beam(Vec3::new(wx, deck_y + 4.1, 0.0), Vec3::new(wx, deck_y + 6.3, 0.0), 0.06, rgba([0.8, 0.8, 0.78]));
            // Bollards along the deck.
            for k in 0..3 {
                for z in [-1.0f32, 1.0] {
                    m.boxed(Vec3::new(-len * 0.25 + k as f32 * len * 0.3, deck_y + 0.25, z * (beam * 0.5 - 0.6)), Vec3::new(0.35, 0.5, 0.35), 0.0, rgba([0.12, 0.12, 0.13]));
                }
            }
            lights(&mut m, &mut glow, &Hull { deck: deck_y + 0.9 - 0.02, bow: End { full: 9.0, round: 0.5, square: 1.0, rake: 0.0, rise: 0.0 }, ..shape([len, beam, 1.0], [-1.0, deck_y]) }, 0.9);
            glow.boxed(Vec3::new(wx, deck_y + 6.35, 0.0), Vec3::new(0.15, 0.15, 0.15), 0.0, rgba([2.0, 2.0, 1.8]));
            // Deck cargo.
            let wood = rgba([0.55, 0.42, 0.26]);
            for (i, x) in [-4.5f32, -1.8, 0.9].into_iter().enumerate() {
                for z in [-1.6f32, 1.6] {
                    extra.boxed(Vec3::new(x, deck_y + 0.12, z), Vec3::new(2.2, 0.24, 2.2), 0.0, wood);
                    let blocks = if i == 1 { [0.82, 0.8, 0.74] } else { [0.6, 0.6, 0.62] };
                    extra.boxed(Vec3::new(x, deck_y + 0.85, z), Vec3::new(2.0, 1.2, 2.0), 0.0, rgba(blocks));
                }
            }
            // Rebar bundles, rust red.
            for z in [-2.4f32, -1.6, 1.6, 2.4] {
                extra.boxed(Vec3::new(4.6, deck_y + 0.3, z), Vec3::new(6.0, 0.35, 0.5), 0.0, rgba([0.45, 0.2, 0.1]));
            }
            // A gravel skip.
            extra.boxed(Vec3::new(4.4, deck_y + 0.75, 0.0), Vec3::new(3.0, 1.5, 2.0), 0.0, rgba([0.85, 0.65, 0.1]));
            extra.boxed(Vec3::new(4.4, deck_y + 1.55, 0.0), Vec3::new(2.6, 0.3, 1.7), 0.0, rgba([0.55, 0.52, 0.48]));
            // A small excavator by the ramp.
            let yellow = rgba([0.95, 0.72, 0.08]);
            extra.boxed(Vec3::new(8.6, deck_y + 0.35, 0.0), Vec3::new(2.4, 0.7, 2.2), 0.0, rgba([0.12, 0.12, 0.12]));
            extra.boxed(Vec3::new(8.4, deck_y + 1.3, 0.0), Vec3::new(2.0, 1.2, 1.9), 0.0, yellow);
            extra.boxed(Vec3::new(8.0, deck_y + 2.3, -0.45), Vec3::new(1.0, 1.0, 0.9), 0.0, rgba(glass));
            extra.beam(Vec3::new(9.2, deck_y + 1.8, 0.4), Vec3::new(10.6, deck_y + 3.2, 0.4), 0.18, yellow);
            extra.beam(Vec3::new(10.6, deck_y + 3.2, 0.4), Vec3::new(11.4, deck_y + 0.9, 0.4), 0.14, yellow);
        }
    }
    (m, glow, extra)
}
