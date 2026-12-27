//! The ferry of a district of glass: two slim hulls that cut the water, a
//! long glass cabin between and over them with a swept nose, the bridge a pod
//! on its roof, a raked arch aft with the masthead light.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::model::*;
use super::sheet::*;
use super::QUAY;
use crate::color::{mix, mul, rgba};
use crate::mesh::MeshData;
use crate::surface::{Geometry, Lod, Surface};
use glam::Vec3;
use nd_sim::livery::{Livery, Paint};

const DECK: f32 = 1.42;
/// The middle of each hull from the boat's.
const SPLIT: f32 = 2.80;
/// How far a cabin's roof rises over its panes.
const CROWN: f32 = 0.35;
/// The glass, from the deck: its sill and its head.
const PANE: [f32; 2] = [0.55, 2.30];

fn hull() -> Hull {
    Hull {
        len: 25.2,
        beam: 2.16,
        draft: 1.2,
        deck: DECK,
        waist: 0.84,
        // The stem leans back: the hull is longest at the water.
        bow: End { full: 1.7, round: 0.92, square: 0.0, rake: -0.95, rise: 0.10 },
        stern: End { full: 8.0, round: 0.70, square: 0.86, rake: -0.35, rise: 0.0 },
    }
}

pub(super) fn ferry(p: &Paint) -> BoatModel {
    let mut b = BoatModel::default();
    let h = hull();
    let white = p.upper;
    let mut skin = MeshData::default();
    let paint = [(At::Water(-1.2), SOOT), (At::Water(-0.5), SOOT), (At::Water(0.02), SOOT), (At::Water(0.16), SOOT), (At::Water(0.16), p.accent), (At::Water(0.34), p.accent), (At::Water(0.34), white), (At::Deck(-0.3), white), (At::Deck(0.0), white)];
    h.clad(&mut skin, 34, &paint, Grain::Up, Wear { grime: 0.25, streak: DAMP, seed: 0x61A5 });
    let mut top = Geometry::default();
    h.floor(top.part(Surface::RoofFelt), 34, 0.0, 0.03, mul(p.trim, 0.8));
    bar(top.part(Surface::Trim), &h.rim(30, 0.02, 0.0), 0.05, 0.0, 0.07, p.trim);
    // A strip of light along each hull.
    for s in [1.0f32, -1.0] {
        let line: Vec<Vec3> = (0..=16).map(|k| h.skin(-0.8 + 1.6 * k as f32 / 16.0, 0.92, s) + Vec3::Z * 0.02 * s).collect();
        neon(&mut top, &line, 0.022, mul(p.signs[0], 0.8));
    }
    for s in [-1.0f32, 1.0] {
        b.geo.part(Surface::Matte).append_transformed(&skin, Vec3::Z * SPLIT * s, 0.0);
        b.geo.append_transformed(&top, Vec3::Z * SPLIT * s, 0.0);
        // The jets at the stern.
        b.geo.lod(Lod::Near, |g| {
            swept(g.part(Surface::Matte), &[(Vec3::new(-12.6, 0.30, SPLIT * s), 0.30), (Vec3::new(-13.2, 0.26, SPLIT * s), 0.26), (Vec3::new(-13.2, 0.26, SPLIT * s), 0.02)], 10, STEEL);
        });
        bitts(&mut b, Vec3::new(10.9, h.sheer(10.9) + 0.03, SPLIT * s), 0.0);
        bitts(&mut b, Vec3::new(-12.0, DECK + 0.06, 3.1 * s), 0.0);
    }

    // ── the deck across both ──
    let wide = |x: f32| SPLIT + h.half(x) - 0.01;
    let deck = Plan { x: [-12.5, 10.0], ends: [(0.3, 0.96), (0.9, 0.80)], wide: &wide };
    deck.deck(&mut b, DECK + 0.05, 0.05, &[], (Surface::RoofFelt, mul(p.trim, 0.8)), white, mul(white, 0.6));
    // The bridge that carries it from one hull to the other.
    let box_ = |x: f32, y: f32| [SPLIT, -SPLIT].map(|z| Vec3::new(x, y, z)).to_vec();
    let m = b.geo.part(Surface::Matte);
    let (under, over) = (DECK - 0.55, DECK + 0.01);
    sheet(m, &[box_(-12.2, over), box_(-12.0, under), box_(8.9, under), box_(9.6, over)], Grain::Up, |_| -Vec3::Y, |_, _, _| mul(white, 0.8));

    // ── the cabin, its roof out over the after deck like a wing ──
    let foot = DECK + 0.07;
    let shell = Shell { x: [-7.6, 9.2], nose: 4.8, rake: 2.5, wide: 3.36, foot, pane: PANE, wing: 3.8, bridge: 3.0 };
    let y = shell.build(&mut b, p);
    let sit = Rows { x: [-6.0, 5.6], pitch: 1.05, aisles: &[-1.15, 1.15], aisle: 0.75, clear: &[] };
    benches(&mut b, &sit, &|_| foot + 0.03, &|_| 3.06, mix(p.accent, p.trim, 0.45), p.trim);
    let crown = y + 0.32;
    let tip = arch(&mut b, Vec3::new(-6.3, crown - 0.22, 2.95), 2.66, p);
    mast(&mut b.geo, Vec3::new(-8.6, tip + 0.05, 0.0), 7.05 - tip - 0.05, 0.035, p.trim);
    side_lights(&mut b.geo, 2.6, y + 0.36, 1.34);

    // ── the after deck, and rails ──
    let y0 = DECK + 0.05;
    for s in [1.0f32, -1.0] {
        let fore = deck.side(s, [-7.9, 9.9], 0.10, y0);
        rail(&mut b.geo, &fore, 1.02, 3, 1.9, p.trim, p.trim);
        let aft = deck.side(s, [-12.5, -9.6], 0.10, y0);
        rail(&mut b.geo, &aft, 1.02, 3, 1.5, p.trim, p.trim);
        let gate = super::gates(Livery::Glass)[0];
        gangway(&mut b, Vec3::new(gate, y0, wide(gate) * s), 0.95, QUAY, super::PIER, p.trim, p.trim);
        life_ring(&mut b.geo, Vec3::new(-12.51, y0 + 0.55, 2.2 * s), -Vec3::X);
        for (x, z) in [(-11.6f32, 3.35), (-10.2, 3.35), (0.0, 3.57), (8.5, 2.80)] {
            stand(&mut b, Vec3::new(x, y0, z * s), Vec3::Z * s);
        }
        stand(&mut b, Vec3::new(9.55, y0, 0.7 * s), Vec3::X);
        stand(&mut b, Vec3::new(-12.2, y0, 1.2 * s), -Vec3::X);
    }
    rail(&mut b.geo, &[Vec3::new(-12.5, y0, 3.2), Vec3::new(-12.5, y0, -3.2)], 1.02, 3, 1.6, p.trim, p.trim);
    benches(&mut b, &Rows { x: [-10.9, -10.4], pitch: 1.2, aisles: &[0.0], aisle: 1.6, clear: &[] }, &|_| y0, &|_| 2.6, p.trim, p.trim);
    ensign(&mut b.geo, Vec3::new(-12.5, y0 + 0.9, 0.0), 1.3, p.accent, p.trim);

    // Cool light from strips along the ceiling.
    lamps(&mut b, &[-9.6, -5.4, -2.2, 1.0, 4.2], &[-1.7, 1.7], y - 0.01, foot + 0.04, [-3.0, 3.0], [mul(p.trim, 0.7), white], p.lamp, 0.042, &[-9.4, 0.0]);
    b
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A long glass cabin: where it stands, over how long a nose it closes and how
/// far that rakes back, half its width, its foot, the sill and the head of
/// its glass over that, how far its roof runs on behind it, and where on that
/// the bridge is.
pub(super) struct Shell {
    pub x: [f32; 2],
    pub nose: f32,
    pub rake: f32,
    pub wide: f32,
    pub foot: f32,
    pub pane: [f32; 2],
    pub wing: f32,
    pub bridge: f32,
}

impl Shell {
    /// The door aft: two leaves of glass that slide apart, in a portal as deep
    /// as the wall leans in.
    fn door(&self, b: &mut BoatModel, p: &Paint) {
        let at = |x: f32, y: f32, z: f32| Vec3::new(self.x[0] + x, self.foot + y, z);
        let leaf = mix(p.accent, p.trim, 0.3);
        let m = b.geo.part(Surface::Trim);
        m.boxed(at(0.19, 2.09, 0.0), Vec3::new(0.52, 0.09, 1.70), 0.0, rgba(p.trim));
        for s in [-1.0f32, 1.0] {
            m.boxed(at(0.19, 1.035, 0.80 * s), Vec3::new(0.52, 2.02, 0.10), 0.0, rgba(p.trim));
        }
        b.geo.part(Surface::Glass).boxed(at(0.0, 1.035, 0.0), Vec3::new(0.02, 1.98, 1.46), 0.0, rgba([0.045, 0.065, 0.075]));
        b.geo.lod(Lod::Near, |g| {
            let m = g.part(Surface::Matte);
            for s in [-1.0f32, 1.0] {
                for (z, wide) in [(0.035f32, 0.066f32), (0.715, 0.07)] {
                    m.boxed(at(-0.01, 1.035, z * s), Vec3::new(0.05, 2.0, wide), 0.0, rgba(leaf));
                }
                for (y, high) in [(0.115f32, 0.16f32), (1.995, 0.08)] {
                    m.boxed(at(-0.01, y, 0.374 * s), Vec3::new(0.05, high, 0.612), 0.0, rgba(leaf));
                }
                rod(m, at(-0.075, 0.80, 0.045 * s), at(-0.075, 1.35, 0.045 * s), 0.013, 5, STEEL);
                for y in [0.84f32, 1.31] {
                    rod(m, at(-0.03, y, 0.045 * s), at(-0.075, y, 0.045 * s), 0.009, 4, STEEL);
                }
            }
        });
    }

    /// Builds it, and says how high its roof lies.
    pub fn build(&self, b: &mut BoatModel, p: &Paint) -> f32 {
        let white = p.upper;
        let ([x0, x1], w) = (self.x, |_: f32| self.wide);
        let base = Plan { x: self.x, ends: [(0.35, 0.90), (self.nose, 0.30)], wide: &w }.line(self.foot);
        // The nose rakes back as it rises, the sides lean in.
        let lean = |y: f32| -> Vec<Vec3> {
            let t = (y - self.pane[0]).max(0.0) / (self.pane[1] - self.pane[0]);
            base.iter().map(|q| Vec3::new(q.x - self.rake * t * ease((q.x - x1 + self.nose + 1.0) / (self.nose + 0.7)) + 0.5 * t * ease((x0 + 1.2 - q.x) / 1.2), self.foot + y, q.z * (1.0 - 0.075 * t))).collect()
        };
        let (sill, head) = (lean(self.pane[0]), lean(self.pane[1]));
        let away = outward(&base);
        sheet(b.geo.part(Surface::Matte), &[base.clone(), sill.clone()], Grain::Along, |c| away[c], |_, _, _| white);
        sheet(b.geo.part(Surface::Trim), &[moved(&base, -0.05, 0.0), moved(&sill, -0.05, 0.0)], Grain::Along, |c| -away[c], |_, _, _| mul(white, 0.8));
        b.geo.part(Surface::Matte).cap(&moved(&base, -0.05, 0.02)[..base.len() - 1], Vec3::Y, rgba(mul(p.trim, 0.7)));
        panes(b, &sill, &head, 2.2, 0.055, p.trim, mul(p.lamp, 0.55));
        self.door(b, p);
        let y = self.foot + self.pane[1];
        let line = Plan { x: [x0 - self.wing, x1 - self.rake + 0.45], ends: [(1.6, 0.72), (self.nose - 0.4, 0.26)], wide: &w }.line(y);
        roof(&mut b.geo, Surface::Matte, &line, 0.10, 0.13, CROWN - 0.13, white, p.trim, mul(white, 0.9));
        neon(&mut b.geo, &moved(&line, 0.125, 0.055), 0.026, p.signs[0]);
        pod(b, self.bridge, y, p);
        let crown = |z: f32| y + 0.13 + (CROWN - 0.13) * (1.0 - (z / (self.wide + 0.10)).powi(2));
        // Dark cells on it, aft of the bridge.
        let rows: &[f32] = if self.wide > 4.0 { &[1.25, 3.15] } else { &[1.14] };
        for k in 0..((self.bridge - 2.2 - x0) / 1.7) as i32 {
            for z in rows.iter().flat_map(|z| [-z, *z]) {
                b.geo.part(Surface::Glass).boxed(Vec3::new(x0 + 1.2 + 1.7 * k as f32, crown(z) + 0.02, z), Vec3::new(1.55, 0.08, 1.7), 0.0, rgba([0.022, 0.035, 0.075]));
            }
        }
        // The joints of its plates, and two hatches forward.
        b.geo.lod(Lod::Near, |g| {
            let m = g.part(Surface::Matte);
            let across = |x: f32| -> Vec<Vec3> { (-4..=4).map(|k| (self.wide - 0.1) * k as f32 / 4.0).map(|z| Vec3::new(x, crown(z) + 0.004, z)).collect() };
            for k in 0..((x1 - self.nose - x0 + self.wing) / 3.4) as i32 {
                let x = x0 - self.wing + 2.0 + 3.4 * k as f32;
                sheet(m, &[across(x - 0.015), across(x + 0.015)], Grain::Up, |_| Vec3::Y, |_, _, _| mul(white, 0.45));
            }
            for s in [-1.0f32, 1.0] {
                let z = self.wide * 0.62 * s;
                m.boxed(Vec3::new(self.bridge + 0.2, crown(z) + 0.05, z), Vec3::new(0.75, 0.14, 0.75), 0.0, rgba(mul(white, 0.8)));
            }
        });
        y
    }
}

/// The bridge: a pod about `x` on a roof at `y`, its floor on the roof's
/// crown.
fn pod(b: &mut BoatModel, x: f32, y: f32, p: &Paint) {
    let white = p.upper;
    let floor = y + CROWN + 0.02;
    let line = round_house(x, 3.4, 2.7, 1.0, 1.1, y + 0.08);
    let up = |h: f32, back: f32| -> Vec<Vec3> { line.iter().map(|q| Vec3::new(q.x - back * ease((q.x - x + 0.4) / 2.0) + 0.35 * back * ease((x - 1.1 - q.x) / 0.6), q.y + h, q.z * (1.0 - 0.10 * back))).collect() };
    let away = outward(&line);
    sheet(b.geo.part(Surface::Matte), &[up(0.0, 0.0), up(1.05, 0.25)], Grain::Along, |c| away[c], |_, _, _| white);
    panes(b, &up(1.05, 0.25), &up(2.14, 0.95), 1.1, 0.05, p.trim, mul(p.lamp, 0.35));
    roof(&mut b.geo, Surface::Matte, &up(2.14, 0.95), 0.12, 0.08, 0.08, white, p.accent, mul(white, 0.8));
    b.geo.part(Surface::Wood).cap(&line[..line.len() - 1].iter().map(|q| Vec3::new(q.x, floor, q.z * 0.97)).collect::<Vec<_>>(), Vec3::Y, rgba(mul(p.trim, 0.7)));
    helm(b, Vec3::new(x + 0.05, floor + 0.01, 0.0), 0.0, p.trim, mul(p.trim, 0.6));
}

/// An arch raked aft over a roof from its foot to starboard, `tall`, a radome
/// on it; its crown's height.
pub(super) fn arch(b: &mut BoatModel, foot: Vec3, tall: f32, p: &Paint) -> f32 {
    let k = tall / 2.66;
    let half: Vec<(Vec3, f32)> = [(0.0f32, 0.0f32, 1.0f32, 0.26f32), (0.7, 0.32, 0.922, 0.20), (1.6, 0.733, 0.763, 0.15), (2.1, 0.921, 0.525, 0.13), (2.25, 0.985, 0.254, 0.12), (2.3, 1.0, 0.0, 0.12)].iter().map(|(x, up, z, r)| (Vec3::new(foot.x - x * k, foot.y + up * tall, foot.z * z), *r * k.sqrt())).collect();
    let mut whole = half.clone();
    whole.extend(half.iter().rev().skip(1).map(|(q, r)| (Vec3::new(q.x, q.y, -q.z), *r)));
    swept(b.geo.part(Surface::Matte), &whole, 9, p.upper);
    let tip = foot.y + tall;
    let q = Vec3::new(foot.x - 2.3 * k, tip, 0.95);
    swept(b.geo.part(Surface::Matte), &[(q + Vec3::Y * 0.06, 0.05), (q + Vec3::Y * 0.12, 0.27), (q + Vec3::Y * 0.30, 0.25), (q + Vec3::Y * 0.42, 0.03)], 10, p.upper);
    tip
}
