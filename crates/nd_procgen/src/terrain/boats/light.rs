//! What the lamps aboard light after dark: the decks under them and the
//! ceilings over them, as a layer added to what is drawn there
//! ([`BoatModel::lit`]). It is laid when the whole boat stands ([`shine`]), on
//! the deck as it rises to a hull's ends, and it ends where the deck does: a
//! hull narrows, and light that reached past it hung outside as a bright
//! wedge.

use super::model::*;
use super::sheet::{sheet, Grain, Rgb};
use crate::color::mul;
use crate::surface::{Geometry, Lod};
use glam::{Vec2, Vec3};

/// The piece of a floor or a ceiling (`up`: facing up) at about `y` that
/// takes the light, and what it gives back of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    pub x: [f32; 2],
    pub z: [f32; 2],
    pub y: f32,
    pub up: bool,
    pub albedo: Rgb,
}

/// Light the piece of a floor or a ceiling about `y` within `x` and `z`.
pub(super) fn lit(b: &mut BoatModel, x: [f32; 2], z: [f32; 2], y: f32, up: bool, albedo: Rgb) {
    b.rooms.push(Room { x, z, y, up, albedo });
}

/// How far apart a deck is felt for, and how much it may rise or fall over
/// that: a bench on it, or a strake below it on the hull, is another step.
const STEP: f32 = 0.1;
const SLOPE: f32 = 0.07;
/// What is no wider is a stairwell or a skylight in a deck, not its end.
const WELL: f32 = 1.3;

/// The faces about a room that look its way.
struct Flats(Vec<[Vec3; 3]>);

impl Flats {
    fn of(g: &Geometry, r: &Room) -> Flats {
        let layers = g.iter().chain([Lod::Mid, Lod::Near].into_iter().flat_map(|l| g.detail_iter(l))).filter(|(s, _)| !s.is_glow());
        let faces = layers.flat_map(|(_, m)| m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]))));
        Flats(
            faces
                .filter(|t| {
                    let turned = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().y * if r.up { 1.0 } else { -1.0 };
                    let any = |f: &dyn Fn(&Vec3) -> bool| t.iter().any(f);
                    turned > 0.8 && any(&|v| v.y < r.y + 0.8) && any(&|v| v.y > r.y - 0.4) && any(&|v| v.x > r.x[0]) && any(&|v| v.x < r.x[1])
                })
                .collect(),
        )
    }

    /// Those over the line across the boat at `x`, all one needs along it.
    fn across(&self, x: f32) -> Flats {
        Flats(self.0.iter().copied().filter(|t| t.iter().any(|v| v.x <= x + 1e-3) && t.iter().any(|v| v.x >= x - 1e-3)).collect())
    }

    /// How high the one nearest to `y` is at (x, z), if within `reach` of it.
    fn at(&self, x: f32, z: f32, y: f32, reach: f32) -> Option<f32> {
        let p = Vec2::new(x, z);
        let mut best = None;
        for t in &self.0 {
            let [a, b, c] = t.map(|v| Vec2::new(v.x, v.z));
            let d = (b - a).perp_dot(c - a);
            if d.abs() < 1e-7 {
                continue;
            }
            let (u, v) = ((p - a).perp_dot(c - a) / d, (b - a).perp_dot(p - a) / d);
            if u < -1e-4 || v < -1e-4 || u + v > 1.0001 {
                continue;
            }
            let h = t[0].y + u * (t[1].y - t[0].y) + v * (t[2].y - t[0].y);
            if (h - y).abs() < best.map_or(reach, |b: f32| (b - y).abs()) {
                best = Some(h);
            }
        }
        best
    }

    /// The same about the middle `z` of a room, beside what stands or gapes
    /// there.
    fn near(&self, x: f32, z: f32, half: f32, y: f32, reach: f32) -> Option<f32> {
        [0.0f32, 0.18, -0.18, 0.36, -0.36, 0.6, -0.6].into_iter().find_map(|k| self.at(x, z + k * half, y, reach))
    }
}

/// From a place on a deck `far` along a way over it: how high it is at every
/// [`STEP`], None where it gapes, and how far it goes.
fn walk(far: f32, start: f32, at: impl Fn(f32, f32) -> Option<f32>) -> (Vec<Option<f32>>, f32) {
    let (mut y, mut end, mut out) = (start, 0.0, vec![Some(start)]);
    let steps = (far / STEP).floor() as usize;
    for k in 1..=steps {
        let d = k as f32 * STEP;
        let h = at(d, y);
        if let Some(h) = h {
            (y, end) = (h, d);
        } else if d - end > WELL {
            break;
        }
        out.push(h);
    }
    out.truncate((end / STEP).round() as usize + 1);
    (out, end)
}

/// How high a deck is `d` along a walk over it, or before it last gaped.
fn height(way: &[Option<f32>], d: f32) -> Option<f32> {
    let k = ((d / STEP).round() as usize).min(way.len() - 1);
    way[..=k].iter().rev().find_map(|h| *h)
}

/// Points on the deck of a room in rows along the boat, as high as it is
/// there and as far as it goes, and whether there is a deck at each. None:
/// nothing of the kind is there.
fn net(b: &BoatModel, r: &Room) -> Option<Vec<Vec<(Vec3, bool)>>> {
    let flats = Flats::of(&b.geo, r);
    let (mid, half) = (Vec2::new(r.x[0] + r.x[1], r.z[0] + r.z[1]) * 0.5, (r.z[1] - r.z[0]) * 0.5);
    let start = flats.near(mid.x, mid.y, half, r.y, 0.5)?;
    // Along its middle to where it ends, then from there to either side.
    let [aft, fore] = [-1.0f32, 1.0].map(|s| walk((r.x[1] - r.x[0]) * 0.5, start, |d, y| flats.near(mid.x + d * s, mid.y, half, y, SLOPE)));
    let (from, long) = (mid.x - aft.1, aft.1 + fore.1);
    if long < 1.0 {
        return None;
    }
    let nx = ((long / 1.2).ceil() as usize).max(2);
    let nz = (((r.z[1] - r.z[0]) / 0.9).ceil() as usize).max(2);
    // Across it `t` of the way from its one end to the other (a hair inside
    // them): the faces there, and the walks to port and starboard.
    let across = |t: f32| {
        let x = from + 0.02 + (long - 0.04) * t;
        let y = height(if x < mid.x { &aft.0 } else { &fore.0 }, (x - mid.x).abs()).unwrap_or(start);
        let there = flats.across(x);
        let sides = [-1.0f32, 1.0].map(|s| walk(half, y, |d, y| there.at(x, mid.y + d * s, y, SLOPE)));
        (x, y, there, sides)
    };
    let columns: Vec<_> = (0..=nx).map(|c| across(c as f32 / nx as f32)).collect();
    let mut wide: Vec<[f32; 2]> = columns.iter().map(|c| [c.3[0].1, c.3[1].1]).collect();
    for (c, t) in (0..nx).flat_map(|c| [0.25f32, 0.5, 0.75].map(|t| (c, t))) {
        // (The deck may be narrower between two of them.)
        let here = across((c as f32 + t) / nx as f32).3;
        for s in 0..2 {
            let over = (wide[c][s] + (wide[c + 1][s] - wide[c][s]) * t - here[s].1).max(0.0);
            [c, c + 1].into_iter().for_each(|c| wide[c][s] = (wide[c][s] - over).max(0.0));
        }
    }
    let point = |((x, y, there, sides), wide): (&(f32, f32, Flats, [(Vec<Option<f32>>, f32); 2]), &[f32; 2]), i: usize| {
        let off = -wide[0] + (wide[0] + wide[1]) * i as f32 / nz as f32;
        let y = height(&sides[(off > 0.0) as usize].0, off.abs()).unwrap_or(*y);
        let h = there.at(*x, mid.y + off, y, SLOPE);
        (Vec3::new(*x, h.unwrap_or(y) + if r.up { 0.012 } else { -0.012 }, mid.y + off), h.is_some())
    };
    Some((0..=nz).map(|i| columns.iter().zip(&wide).map(|c| point(c, i)).collect()).collect())
}

/// What `lamps` throw on a piece of deck or ceiling at `p`.
fn light(lamps: &[DeckLamp], p: Vec3, r: &Room) -> Rgb {
    let mut sum = [0.0f32; 3];
    for l in lamps {
        let to = l.at - p;
        // (A ceiling takes what the room sends back, not the lamp under it.)
        let rise = if r.up { to.y } else { 1.2 };
        if (r.up && to.y < 0.0) || to.y.abs() > 3.4 {
            continue;
        }
        let d2 = to.x * to.x + to.z * to.z + rise * rise;
        let e = l.k * rise / (d2 * d2.sqrt()) * if r.up { 1.0 } else { 0.45 };
        (0..3).for_each(|k| sum[k] += l.rgb[k] * e);
    }
    std::array::from_fn(|k| sum[k] * r.albedo[k])
}

/// Lay the light of every room.
pub(super) fn shine(mut b: BoatModel) -> BoatModel {
    let lamps: Vec<DeckLamp> = b.lamps.iter().copied().filter(|l| !l.real).collect();
    for r in std::mem::take(&mut b.rooms) {
        let Some(net) = net(&b, &r) else { continue };
        let rows: Vec<Vec<Vec3>> = net.iter().map(|row| row.iter().map(|p| p.0).collect()).collect();
        let (last, end) = (net.len() - 1, net[0].len() - 1);
        sheet(&mut b.lit, &rows, Grain::Up, |_| if r.up { Vec3::Y } else { -Vec3::Y }, |p, row, c| {
            // (None over a stairwell, less along its edges.)
            let k = if !net[row][c].1 { 0.0 } else if row == 0 || c == 0 || row == last || c == end { 0.35 } else { 1.0 };
            mul(light(&lamps, p, &r), k)
        });
    }
    b
}
