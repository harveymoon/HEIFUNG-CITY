//! [r46-fix] Still water on a lot: swimming pools on the ground and on roofs,
//! reflecting pools, ponds, the bowls of fountains.
//!
//! One drawing for all of them. By day the water is blue glass under the sky,
//! paler where it is shallow. After dark ([`NIGHT_MARK`]) one sees the light
//! in it: lamps under the water in the long walls, by turns in the one and the
//! other, each a soft patch that fades over a few meters and turns from white
//! to turquoise on its way, as water takes the red out of light first. (Seven
//! places each drew a box of `Glow` in one color, a flat sheet of cyan by day
//! and by night.)

use super::*;
use crate::terrain::boats::sheet::{sheet, Grain};
use std::f32::consts::{FRAC_PI_2, TAU};

type Rgb = [f32; 3];

/// How high things are over what a basin stands on (m): the paving around it,
/// the water, the light seen in it, the coping.
const PAVED: f32 = 0.12;
const WATER: f32 = 0.16;
const LIT: f32 = 0.18;
const COPING: f32 = 0.25;
/// How wide the coping is (m).
const LIP: f32 = 0.32;

/// The water by day at its shallow end and at its deep one, and dark water
/// that shows the sky (a reflecting pool, a pond).
const SHALLOW: Rgb = [0.34, 0.72, 0.76];
const DEEP: Rgb = [0.12, 0.46, 0.60];
const DARK_WATER: [Rgb; 2] = [[0.07, 0.13, 0.14], [0.03, 0.08, 0.10]];
/// What water shows after dark where no lamp reaches.
const NIGHT_WATER: Rgb = [0.012, 0.05, 0.075];
/// A lamp's light on the water over it, and how much of each color a meter of
/// water takes.
const LAMP: Rgb = [0.26, 0.42, 0.41];
const TAKEN: Rgb = [0.75, 0.16, 0.10];
/// A lamp every so many meters of water (m).
const LAMP_EVERY: f32 = 3.4;

/// The water over lamps at `lamps` (distances to them, m), each `strength`.
fn light(away: impl Iterator<Item = f32>, strength: f32) -> Rgb {
    let mut c = NIGHT_WATER;
    for r in away {
        for k in 0..3 {
            c[k] += LAMP[k] * strength / (1.0 + (r / 0.9).powi(2)) * (-r * TAKEN[k]).exp();
        }
    }
    c
}

/// A basin with straight sides: where the middle of its water is, which way
/// its long side runs, how large the water is, and what it stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basin {
    at: Vec2,
    yaw: f32,
    /// The water's long side, then its short one.
    size: Vec2,
    y: f32,
}

impl Basin {
    pub fn new(at: Vec2, yaw: f32, size: Vec2, y: f32) -> Basin {
        if size.x >= size.y {
            Basin { at, yaw, size, y }
        } else {
            Basin { at, yaw: yaw + FRAC_PI_2, size: Vec2::new(size.y, size.x), y }
        }
    }

    /// One in parcel coordinates: `w` along the street and `d` deep, standing
    /// at height `y`.
    pub fn on(f: &Frame, u: f32, v: f32, w: f32, d: f32, y: f32) -> Basin {
        Basin::new(f.to_world(u, v), f.yaw(), Vec2::new(w, d), y)
    }

    /// The place `x` along and `z` across from its middle, `y` over its foot.
    fn p(&self, x: f32, y: f32, z: f32) -> Vec3 {
        let along = Vec2::from_angle(self.yaw);
        let q = self.at + along * x + along.perp() * z;
        Vec3::new(q.x, self.y + y, q.y)
    }

    fn block(&self, g: &mut Geometry, at: Vec2, up: f32, size: Vec2, color: Rgb) {
        g.part(Paving).boxed_open(self.p(at.x, up * 0.5, at.y), Vec3::new(size.x, up, size.y), self.yaw, rgba(color));
    }

    /// The paving around it, `wide` beyond the water, and its coping.
    pub fn edge(&self, g: &mut Geometry, wide: f32, paving: Rgb) {
        let coping = mix(mul(paving, 1.12), [0.82, 0.81, 0.77], 0.5);
        if wide > LIP {
            self.block(g, Vec2::ZERO, PAVED, self.size + Vec2::splat(wide * 2.0), paving);
        }
        let out = (self.size + Vec2::splat(LIP)) * 0.5;
        for s in [-1.0f32, 1.0] {
            self.block(g, Vec2::new(0.0, out.y * s), COPING, Vec2::new(self.size.x + LIP * 2.0, LIP), coping);
            self.block(g, Vec2::new(out.x * s, 0.0), COPING, Vec2::new(LIP, self.size.y), coping);
        }
    }

    /// The water by day, from one end's color to the other's.
    fn water(&self, g: &mut Geometry, [shallow, deep]: [Rgb; 2]) {
        let h = self.size * 0.5;
        let along = [-h.x, -h.x * 0.4, h.x * 0.4, h.x];
        let rows = [-h.y, h.y].map(|z| along.map(|x| self.p(x, WATER, z)).to_vec());
        still(g, |m| sheet(m, &rows, Grain::Up, |_| Vec3::Y, |_, _, c| mix(shallow, deep, [0.0, 0.25, 0.85, 1.0][c])));
    }

    /// The light in the water after dark.
    fn lit(&self, g: &mut Geometry, strength: f32) {
        let (h, n) = (self.size * 0.5, (self.size.x / LAMP_EVERY).round().max(1.0) as usize);
        let x = |k: usize, of: usize| self.size.x * (k as f32 / of as f32 - 0.5);
        let lamps: Vec<Vec2> = (1..2 * n).map(|k| Vec2::new(x(k, 2 * n), if k % 2 == 1 { -h.y } else { h.y })).collect();
        // Closer rows by the walls, where the light changes most.
        let mut across: Vec<f32> = [0.0f32, 0.35, 0.9, 1.7, 2.8, 4.4].into_iter().filter(|o| *o < h.y - 0.15).map(|o| o - h.y).collect();
        let back: Vec<f32> = across.iter().rev().map(|z| -z).collect();
        across.push(0.0);
        across.extend(back);
        let rows: Vec<Vec<Vec3>> = across.iter().map(|z| (0..=4 * n).map(|k| self.p(x(k, 4 * n), LIT, *z)).collect()).collect();
        let from = g.part(Glow).positions.len();
        sheet(g.part(Glow), &rows, Grain::Up, |_| Vec3::Y, |_, r, k| {
            let q = Vec2::new(x(k, 4 * n), across[r]);
            light(lamps.iter().map(|l| l.distance(q)), strength)
        });
        mark_glow(g, from, NIGHT_MARK);
    }

    /// A swimming pool's water, lit after dark as strongly as `keep` says
    /// (1 well kept), and its ladder.
    pub fn swimming(&self, g: &mut Geometry, keep: f32) {
        self.water(g, [mul(SHALLOW, 0.7 + 0.3 * keep), mul(DEEP, 0.7 + 0.3 * keep)]);
        self.lit(g, keep);
        // Out of the deep end on the side no lamp is at.
        let (x, z) = (self.size.x * 0.5 - 0.75, self.size.y * 0.5);
        g.lod(Lod::Near, |g| {
            let m = g.part(Metal);
            for s in [-0.25f32, 0.25] {
                let way = [(z + 0.22, COPING), (z + 0.22, 0.98), (z + 0.02, 1.08), (z - 0.16, 0.92), (z - 0.16, WATER)].map(|(z, y)| self.p(x + s, y, z));
                way.windows(2).for_each(|w| m.beam(w[0], w[1], 0.045, rgba([0.75, 0.76, 0.78])));
            }
        });
    }

    /// Dark water that shows the sky: a reflecting pool with a few faint lamps,
    /// or a pond with none (`strength` 0).
    pub fn mirror(&self, g: &mut Geometry, strength: f32) {
        self.water(g, DARK_WATER);
        if strength > 0.0 {
            self.lit(g, strength);
        }
    }
}

/// Draw water into the glass: as a window's pane it would show bars.
fn still(g: &mut Geometry, draw: impl FnOnce(&mut MeshData)) {
    let m = g.part(Glass);
    let from = m.uvs.len();
    draw(m);
    m.uvs[from..].fill([0.75, 1.5]);
}

/// A round bowl of water `r` across to its middle, standing at `foot`, its rim
/// at `rim` over the ground: the wall, the rim, the water a little under it, lit
/// from its middle after dark.
pub fn bowl(g: &mut Geometry, at: Vec2, r: f32, foot: f32, rim: f32, stone: Rgb) {
    let sides = ((r * 9.0) as usize).clamp(12, 32);
    let wall = (r * 0.12).clamp(0.08, 0.3);
    let ring = |r: f32, y: f32| -> Vec<Vec3> { (0..=sides).map(|k| at + Vec2::from_angle((k % sides) as f32 / sides as f32 * TAU) * r).map(|p| Vec3::new(p.x, y, p.y)).collect() };
    let out = |k: usize| Vec3::new(((k % sides) as f32 / sides as f32 * TAU).cos(), 0.0, ((k % sides) as f32 / sides as f32 * TAU).sin());
    let inner = r - wall;
    let m = g.part(Stone);
    sheet(m, &[ring(r, foot), ring(r, rim)], Grain::Up, out, |_, _, _| stone);
    sheet(m, &[ring(inner, rim), ring(r, rim)], Grain::Up, |_| Vec3::Y, |_, _, _| mul(stone, 1.08));
    sheet(m, &[ring(inner, rim - 0.2), ring(inner, rim)], Grain::Up, |k| -out(k), |_, _, _| mul(stone, 0.8));
    // Out to under the rim's edge, that no gap shows.
    let water = inner + wall * 0.3;
    still(g, |m| sheet(m, &[ring(water, rim - 0.12), ring(0.0, rim - 0.12)], Grain::Up, |_| Vec3::Y, |_, r, _| DARK_WATER[r].map(|c| c * 1.8)));
    let from = g.part(Glow).positions.len();
    let shown = [water, water * 0.65, water * 0.35, water * 0.12];
    let rows: Vec<Vec<Vec3>> = shown.iter().map(|r| ring(*r, rim - 0.10)).collect();
    sheet(g.part(Glow), &rows, Grain::Up, |_| Vec3::Y, |_, r, _| light([shown[r]; 2].into_iter(), 0.8));
    mark_glow(g, from, NIGHT_MARK);
}

/// A jet of water `h` high out of the ground or a bowl at `foot`: white by day,
/// lit from under it after dark.
pub fn jet(g: &mut Geometry, at: Vec2, foot: f32, h: f32) {
    let w = (h * 0.035).clamp(0.03, 0.09);
    // Up, and out over the top on its way down.
    let shape = [(0.0f32, 1.0f32), (0.7, 1.3), (0.96, 2.2), (1.0, 3.4), (0.93, 4.6), (0.8, 5.4)];
    let ring = |(up, r): (f32, f32), wide: f32| -> Vec<Vec3> {
        (0..=8).map(|k| at + Vec2::from_angle((k % 8) as f32 / 8.0 * TAU) * (r * w + wide)).map(|p| Vec3::new(p.x, foot + h * up, p.y)).collect()
    };
    let out = |k: usize| Vec3::new(((k % 8) as f32 / 8.0 * TAU).cos(), 0.4, ((k % 8) as f32 / 8.0 * TAU).sin());
    let rows = |wide: f32| shape.map(|s| ring(s, wide)).to_vec();
    sheet(g.part(Matte), &rows(0.0), Grain::Up, out, |_, _, _| [0.72, 0.80, 0.84]);
    let from = g.part(Glow).positions.len();
    sheet(g.part(Glow), &rows(0.012), Grain::Up, out, |_, r, _| mul([0.42, 0.62, 0.64], [1.0, 0.7, 0.5, 0.45, 0.35, 0.2][r]));
    mark_glow(g, from, NIGHT_MARK);
}

/// A fountain of two bowls, the small one on a stem over the large one, whose
/// rim is `rim` over the ground: `r` across to its middle, a jet out of the
/// upper bowl.
pub fn tiered_fountain(g: &mut Geometry, at: Vec2, r: f32, rim: f32, stone: Rgb) {
    bowl(g, at, r, 0.0, rim, stone);
    let (up, dish) = (rim + 0.55 + r * 0.22, r * 0.42);
    let m = g.part(Stone);
    m.cylinder_capped(at, r * 0.13, r * 0.09, rim - 0.3, up - 0.12, 10, false, false, rgba(stone));
    m.cylinder_capped(at, r * 0.09, dish, up - 0.16, up, 16, false, false, rgba(stone));
    bowl(g, at, dish, up, up + 0.24, stone);
    jet(g, at, up + 0.1, 0.5 + r * 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glow(b: &Basin) -> Geometry {
        let mut g = Geometry::default();
        b.swimming(&mut g, 1.0);
        g
    }

    /// Lamps are soft patches in dark water, not one flat sheet: at a lamp the
    /// water is bright and nearly white, between them it is far darker and has
    /// lost its red.
    #[test]
    fn a_pool_is_lit_by_its_lamps() {
        for (w, d) in [(3.0f32, 2.5f32), (7.0, 3.5), (12.0, 4.0), (22.0, 16.0)] {
            let g = glow(&Basin::new(Vec2::new(40.0, -7.0), 0.6, Vec2::new(w, d), 12.0));
            let m = g.get(Glow);
            let bright = |c: &[f32; 4]| c[0] + c[1] + c[2];
            let (hi, lo) = m.colors.iter().fold((m.colors[0], m.colors[0]), |(h, l), c| (if bright(c) > bright(&h) { *c } else { h }, if bright(c) < bright(&l) { *c } else { l }));
            assert!(bright(&hi) > 2.2 * bright(&lo), "{w} by {d} m: {hi:?} at the brightest, {lo:?} at the darkest");
            assert!(hi[1] < 0.75 && hi[1] > 0.35, "{w} by {d} m: a lamp of {hi:?}");
            assert!(hi[0] / hi[2] > 1.5 * lo[0] / lo[2], "{w} by {d} m: red goes first: {hi:?}, {lo:?}");
            assert!(m.colors.iter().all(|c| (c[3] - NIGHT_MARK).abs() < 1e-3), "only after dark");
        }
    }

    /// All of the water lies within the coping, over the paving and under the
    /// coping's top, and covers the whole basin, whichever side is the longer.
    #[test]
    fn a_pools_water_fills_its_coping() {
        for (w, d) in [(9.0f32, 4.0f32), (4.0, 9.0), (5.0, 5.0)] {
            let b = Basin::on(&Frame::world(), 3.0, -2.0, w, d, 0.5);
            let mut g = Geometry::default();
            b.edge(&mut g, 0.8, [0.5, 0.5, 0.5]);
            b.swimming(&mut g, 1.0);
            let bounds = |m: &MeshData| m.positions.iter().map(|p| Vec3::from(*p)).fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
            for s in [Glass, Glow] {
                let (lo, hi) = bounds(g.get(s));
                assert!((hi - lo - Vec3::new(w, 0.0, d)).length() < 1e-3, "{s:?}: {lo} to {hi} for {w} by {d} m");
                assert!(lo.y > 0.5 + PAVED && hi.y < 0.5 + COPING);
            }
            let (lo, hi) = bounds(g.get(Paving));
            assert!((hi - lo - Vec3::new(w + 1.6, COPING, d + 1.6)).length() < 1e-3, "{lo} to {hi}");
            // Every face of the water is seen from above.
            for m in [g.get(Glass), g.get(Glow)] {
                for t in m.indices.chunks_exact(3) {
                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                    assert!((b - a).cross(c - a).y > 0.0, "a face that looks down");
                }
            }
        }
    }
}
