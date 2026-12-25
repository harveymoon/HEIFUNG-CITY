//! The parts boats are fitted out with: rails and posts, benches, windows,
//! lamps, life rings, tires, funnels, awnings, gangways. A part goes into the
//! layer it can be seen in: what holds the boat's shape is always drawn, the
//! fittings within `Lod::Near`, the smallest within `Lod::Close`.

use super::model::*;
use super::sheet::*;
use crate::color::{mix, mul, rgba};
use crate::mesh::MeshData;
use crate::people::BENCH_SEAT;
use crate::surface::{Geometry, Lod, Surface};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

pub(super) const RUBBER: Rgb = [0.028, 0.028, 0.030];
pub(super) const ROPE: Rgb = [0.44, 0.36, 0.23];
pub(super) const STEEL: Rgb = [0.30, 0.31, 0.32];
pub(super) const SOOT: Rgb = [0.018, 0.018, 0.019];
const ORANGE: Rgb = [0.78, 0.13, 0.025];
pub(super) const WHITISH: Rgb = [0.82, 0.82, 0.78];
/// `vehicle_near::kind::GLASS`, as the shader reads it.
const PANE: f32 = 1.0;
const BRASS: Rgb = [0.52, 0.36, 0.12];

/// Side lights and the rest, over 1 as all light.
const RED: Rgb = [3.2, 0.10, 0.06];
const GREEN: Rgb = [0.08, 2.6, 0.55];
const MAST: Rgb = [2.6, 2.5, 2.2];
/// Glass with no light behind it.
const DULL: Rgb = [0.60, 0.58, 0.52];

/// The way `yaw` faces, and the way to the right hand of it.
pub(super) fn ahead(yaw: f32) -> (Vec3, Vec3) {
    let (s, c) = yaw.sin_cos();
    (Vec3::new(c, 0.0, s), Vec3::new(-s, 0.0, c))
}

/// Glow that is out by day.
fn night(c: Rgb) -> [f32; 4] {
    [c[0], c[1], c[2], crate::NIGHT_MARK]
}

/// A round bar swept through points, `r` thick at each.
pub(super) fn swept(m: &mut MeshData, path: &[(Vec3, f32)], sides: usize, color: Rgb) {
    let n = path.len();
    let dir = |k: usize| (path[(k + 1).min(n - 1)].0 - path[k.saturating_sub(1)].0).normalize_or(Vec3::Y);
    let across = if dir(0).y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let mut side = dir(0).cross(across).normalize_or(Vec3::Z);
    let mut rows = Vec::with_capacity(n);
    let mut out = Vec::with_capacity(n);
    for (k, (p, r)) in path.iter().enumerate() {
        let d = dir(k);
        side = (side - d * side.dot(d)).normalize_or(side);
        let up = side.cross(d);
        let round: Vec<Vec3> = (0..=sides).map(|i| (i as f32 / sides as f32 * TAU).sin_cos()).map(|(s, c)| side * c + up * s).collect();
        rows.push(round.iter().map(|o| *p + *o * *r).collect::<Vec<_>>());
        out.push(round);
    }
    curved(m, &rows, Grain::Up, |r, c| out[r][c], |_, _, _| color);
}

/// A mast or a pole, thinner toward its closed head: each end and how thick
/// it is there.
pub(super) fn pole(m: &mut MeshData, foot: (Vec3, f32), head: (Vec3, f32), sides: usize, color: Rgb) {
    swept(m, &[foot, head, (head.0 + (head.0 - foot.0).normalize_or(Vec3::Y) * 0.01, 0.0)], sides, color);
}

/// A bar between two points, open at its ends.
pub(super) fn rod(m: &mut MeshData, a: Vec3, b: Vec3, r: f32, sides: usize, color: Rgb) {
    m.tube_capped(a, b, r, sides, false, false, rgba(color));
}

/// How far from `from`, the way `dir` points, the first thing stands that is
/// drawn so far, if nearer than `within`: what a fitting is set against, hung
/// from or stood on, so that none hangs in the air.
pub(super) fn meets(g: &Geometry, from: Vec3, dir: Vec3, within: f32) -> Option<f32> {
    let mut near = None;
    for (_, m) in g.iter().chain([Lod::Mid, Lod::Near].into_iter().flat_map(|l| g.detail_iter(l))).filter(|(s, _)| !s.is_glow()) {
        for t in m.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let (u, v) = (b - a, c - a);
            let across = dir.cross(v);
            let turn = u.dot(across);
            if turn.abs() < 1e-9 {
                continue;
            }
            let to = (from - a) / turn;
            let q = to.cross(u);
            let (y, z, d) = (to.dot(across), dir.dot(q), v.dot(q));
            if y > -1e-4 && z > -1e-4 && y + z < 1.0001 && d > 1e-4 && d < near.unwrap_or(within) {
                near = Some(d);
            }
        }
    }
    near
}

/// `at` lowered (or raised, by up to `up`) onto what it stands on.
pub(super) fn stood(g: &Geometry, at: Vec3, up: f32) -> Vec3 {
    meets(g, at + Vec3::Y * up, -Vec3::Y, up + 2.4).map_or(at, |d| at + Vec3::Y * (up - d))
}

/// Railings along a line on the deck: round posts and bars, `h` high.
pub(super) fn rail(g: &mut Geometry, line: &[Vec3], h: f32, bars: usize, step: f32, paint: Rgb, grip: Rgb) {
    g.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        for (p, _) in paces(line, step) {
            rod(m, p, p + Vec3::Y * h, 0.018, 5, paint);
        }
        for k in 1..bars {
            let up = Vec3::Y * h * k as f32 / bars as f32;
            line.windows(2).for_each(|w| rod(m, w[0] + up, w[1] + up, 0.011, 4, paint));
        }
        line.windows(2).for_each(|w| rod(m, w[0] + Vec3::Y * h, w[1] + Vec3::Y * h, 0.026, 6, grip));
    });
}

/// What is fitted along a hull or a house and shows as a line from a few
/// blocks off: strakes, caps, posts, sashes.
pub(super) fn fitted<R>(g: &mut Geometry, surface: Surface, body: impl FnOnce(&mut MeshData) -> R) -> R {
    g.lod(Lod::Mid, |g| body(g.part(surface)))
}

/// Square posts along a line, from `y0` to `y1` over it. Returns where.
pub(super) fn posts(g: &mut Geometry, line: &[Vec3], step: f32, y: [f32; 2], w: f32, color: Rgb) -> Vec<Vec3> {
    fitted(g, Surface::Trim, |m| {
        paces(line, step)
            .into_iter()
            .map(|(p, d)| {
                let c = p + Vec3::Y * (y[0] + y[1]) * 0.5;
                m.boxed_open(c, Vec3::new(w, y[1] - y[0], w), d.z.atan2(d.x), rgba(color));
                p
            })
            .collect()
    })
}

/// A slatted bench: its seat's middle over `at`, sat on facing `yaw`, `len`
/// long, with room for `seats`.
pub(super) fn bench(b: &mut BoatModel, at: Vec3, yaw: f32, len: f32, seats: usize, wood: Rgb, iron: Rgb) {
    let (f, s) = ahead(yaw);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Trim);
        for (k, off) in [-0.17f32, -0.055, 0.06, 0.175].into_iter().enumerate() {
            let tone = mul(wood, 0.92 + 0.05 * k as f32);
            m.boxed(at + f * off + Vec3::Y * (BENCH_SEAT - 0.016), Vec3::new(0.095, 0.032, len), yaw, rgba(tone));
        }
        for (k, up) in [0.60f32, 0.73, 0.86].into_iter().enumerate() {
            m.boxed(at - f * (0.235 + 0.025 * k as f32) + Vec3::Y * up, Vec3::new(0.026, 0.095, len), yaw, rgba(mul(wood, 1.0 - 0.05 * k as f32)));
        }
        // Irons that carry the slats: one leaning back behind those of the
        // back, a leg, and a bar under those of the seat.
        let m = g.part(Surface::Matte);
        for e in [-0.46f32, 0.0, 0.46] {
            let q = at + s * (e * len);
            m.beam(q - f * 0.147, q - f * 0.320 + Vec3::Y * 0.90, 0.035, rgba(iron));
            m.boxed_open(q + f * 0.17 + Vec3::Y * 0.21, Vec3::new(0.035, 0.42, 0.045), yaw, rgba(iron));
            m.boxed(q - f * 0.02 + Vec3::Y * (BENCH_SEAT - 0.046), Vec3::new(0.40, 0.028, 0.045), yaw, rgba(iron));
        }
    });
    for k in 0..seats {
        let off = ((k as f32 + 0.5) / seats as f32 - 0.5) * len;
        b.places.push(Place { at: at + s * off, yaw, post: Post::Seat });
    }
}

/// A life ring hung flat against what faces `out` at `at`.
pub(super) fn life_ring(g: &mut Geometry, at: Vec3, out: Vec3) {
    g.lod(Lod::Near, |g| ring(g.part(Surface::Matte), at + out * 0.042, out, 0.275, 0.062, 0.75, [16, 6], |t| if (t * 4.0 + 0.12).fract() < 0.24 { WHITISH } else { ORANGE }));
}

/// A tire against the hull at about `at`, hung on two ropes from what stands
/// there `up` meters over it.
pub(super) fn tire(g: &mut Geometry, at: Vec3, out: Vec3, up: f32) {
    let along = Vec3::Y.cross(out);
    let face = |q: Vec3| meets(g, q + out * 0.6, -out, 1.0).map(|d| 0.6 - d);
    let hull = [(0.234f32, 0.135f32), (-0.234, 0.135), (0.0, -0.27)].into_iter().filter_map(|(x, y)| face(at + along * x + Vec3::Y * y)).reduce(f32::max).unwrap_or(0.0);
    let knots = [-0.19f32, 0.19].map(|x| { let q = at + along * x + Vec3::Y * up; q + out * face(q).unwrap_or(0.0) });
    let at = at + out * (hull + 0.088);
    g.lod(Lod::Near, |g| ring(g.part(Surface::Matte), at, out, 0.27, 0.115, 0.9, [16, 6], |_| RUBBER));
    g.lod(Lod::Close, |g| knots.into_iter().zip([-0.12f32, 0.12]).for_each(|(knot, x)| rod(g.part(Surface::Matte), at + along * x + Vec3::Y * 0.26, knot, 0.014, 4, ROPE)));
}

/// A lamp hung from what is over it, a dull glass by day and lit after dark;
/// `k` its light against a street lamp's.
pub(super) fn lamp(b: &mut BoatModel, at: Vec3, rgb: Rgb, k: f32) {
    let stem = meets(&b.geo, at + Vec3::Y * 0.02, Vec3::Y, 1.6).filter(|d| *d > 0.08);
    b.geo.part(Surface::Glow).boxed(at, Vec3::new(0.17, 0.07, 0.17), 0.0, night(rgb));
    b.geo.lod(Lod::Close, |g| {
        let m = g.part(Surface::Matte);
        let turned = |m: &mut MeshData, rings: [(f32, f32); 3], c: Rgb| swept(m, &rings.map(|(y, r)| (at + Vec3::Y * y, r)), 8, c);
        turned(m, [(0.03, 0.125), (0.075, 0.125), (0.095, 0.0)], STEEL);
        turned(m, [(-0.028, 0.0), (-0.010, 0.075), (0.032, 0.118)], DULL);
        if let Some(d) = stem {
            rod(m, at + Vec3::Y * 0.08, at + Vec3::Y * (d + 0.03), 0.014, 5, STEEL);
        }
    });
    let top = rgb[0].max(rgb[1]).max(rgb[2]).max(1e-3);
    b.lamps.push(DeckLamp { at: at - Vec3::Y * 0.1, rgb: mul(rgb, 1.0 / top), k, real: false });
}

/// A lamp held out from `from` (a mast) by an arm.
pub(super) fn arm_lamp(b: &mut BoatModel, from: Vec3, at: Vec3, rgb: Rgb, k: f32) {
    b.geo.lod(Lod::Near, |g| rod(g.part(Surface::Matte), from, at + Vec3::Y * 0.085, 0.020, 5, STEEL));
    lamp(b, at, rgb, k);
}

/// The light of a room's lamps as one real light ([`DeckLamp::real`]), a
/// ball of [`LAMP_RADIUS`](crate::surface::LAMP_RADIUS) that must hang free.
pub(super) fn glimmer(b: &mut BoatModel, at: Vec3, rgb: Rgb, k: f32) {
    let top = rgb[0].max(rgb[1]).max(rgb[2]).max(1e-3);
    b.lamps.push(DeckLamp { at, rgb: mul(rgb, 1.0 / top), k, real: true });
}

/// Red to port, green to starboard, each in its box about `z` off the boat's
/// middle: against the wall that stands there, or on the roof under it.
pub(super) fn side_lights(g: &mut Geometry, x: f32, y: f32, z: f32) {
    for (s, c, glass) in [(-1.0f32, RED, [0.30, 0.020, 0.016]), (1.0, GREEN, [0.016, 0.17, 0.075])] {
        let wall = meets(g, Vec3::new(x, y, (z + 0.6) * s), Vec3::NEG_Z * s, 1.5).map(|d| z + 0.6 - d);
        let at = match wall {
            Some(z) => Vec3::new(x, y, (z + 0.040) * s),
            None => stood(g, Vec3::new(x, y, z * s), 0.0) + Vec3::Y * 0.135,
        };
        fitted(g, Surface::Matte, |m| {
            m.boxed(at + Vec3::Z * s * 0.05 - Vec3::X * 0.07, Vec3::new(0.05, 0.26, 0.20), 0.0, rgba(SOOT));
            m.boxed(at + Vec3::Z * s * 0.10 - Vec3::Y * 0.12, Vec3::new(0.22, 0.03, 0.20), 0.0, rgba(SOOT));
            // (Not to be seen from the other side, nor across the bow.)
            m.boxed(at + Vec3::new(0.09, 0.0, -0.03 * s), Vec3::new(0.48, 0.28, 0.025), 0.0, rgba(SOOT));
        });
        let lamp = at + Vec3::Z * s * 0.10;
        g.part(Surface::Glow).boxed(lamp, Vec3::new(0.10, 0.15, 0.11), 0.0, night(c));
        g.lod(Lod::Close, |g| swept(g.part(Surface::Matte), &[(-0.108f32, 0.046f32), (0.060, 0.046), (0.072, 0.0)].map(|(y, r)| (lamp + Vec3::Y * y, r)), 8, glass));
    }
}

/// A tube along `path` that glows after dark.
pub(super) fn neon(g: &mut Geometry, path: &[Vec3], r: f32, rgb: Rgb) {
    let m = g.part(Surface::Glow);
    let from = m.colors.len();
    // (Light has no shape: three sides do, all around the tube.)
    swept(m, &path.iter().map(|p| (*p, r * 1.15)).collect::<Vec<_>>(), 3, rgb);
    m.colors[from..].iter_mut().for_each(|c| c[3] = crate::NIGHT_MARK);
    // By day the dead tube, pale with a little of its color in it.
    let top = rgb[0].max(rgb[1]).max(rgb[2]).max(1e-3);
    g.lod(Lod::Near, |g| swept(g.part(Surface::Matte), &path.iter().map(|p| (*p, r * 0.55)).collect::<Vec<_>>(), 5, mix([0.55; 3], mul(rgb, 0.6 / top), 0.45)));
}

/// A string of bare bulbs hung from `a` to `z`, `step` apart.
pub(super) fn bulbs(g: &mut Geometry, a: Vec3, z: Vec3, sag: f32, step: f32, rgb: Rgb) {
    let n = (a.distance(z) / step).ceil().max(2.0) as usize;
    g.lod(Lod::Near, |g| g.part(Surface::Matte).wire(a, z, sag, 0.012, rgba(SOOT)));
    for k in 1..n {
        let t = k as f32 / n as f32;
        let q = a.lerp(z, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t) + 0.05);
        // (Light has no shape: two corners on four.)
        let (m, r) = (g.part(Surface::Glow), 0.052);
        let round = [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z];
        for i in 0..4 {
            for tip in [Vec3::Y, -Vec3::Y] {
                let (a, b) = (round[i], round[(i + 1) % 4]);
                m.tri_facing(q + a * r, q + b * r, q + tip * r, a + b + tip, night(rgb));
            }
        }
        g.lod(Lod::Near, |g| g.part(Surface::Matte).boxed(q, Vec3::splat(0.050), 0.6, rgba([0.62, 0.58, 0.48])));
    }
}

/// A paper lantern hung from `top`, `s` across, on a cord from what is over it.
pub(super) fn paper_lantern(g: &mut Geometry, top: Vec3, s: f32, paper: Rgb, light: Rgb) {
    let cord = meets(g, top - Vec3::Y * 0.02, Vec3::Y, 1.6);
    let ball = |k: f32, of: &[(f32, f32)]| -> Vec<(Vec3, f32)> { of.iter().map(|(y, r)| (top - Vec3::Y * (0.06 + y * s), r * s * 0.5 * k)).collect() };
    let m = g.part(Surface::Glow);
    let from = m.colors.len();
    // Its light, all around the paper, fainter where that is gathered.
    let sides = 9;
    swept(m, &ball(1.0, &[(-0.02, 0.50), (0.22, 1.0), (0.53, 1.075), (0.84, 1.0), (1.08, 0.50)]), sides, light);
    for (k, c) in m.colors[from..].iter_mut().enumerate() {
        *c = night(mul(light, [0.35, 0.8, 1.05, 1.1, 0.6][k / (sides + 1)]));
    }
    g.lod(Lod::Near, |g| {
        swept(g.part(Surface::Tarp), &ball(1.0, &[(0.0, 0.42), (0.12, 0.74), (0.30, 0.95), (0.53, 1.0), (0.77, 0.93), (0.95, 0.70), (1.06, 0.42)]), 11, paper);
        let m = g.part(Surface::Matte);
        for y in [0.04, 0.06 + 1.07 * s] {
            m.boxed(top - Vec3::Y * y, Vec3::new(s * 0.40, 0.05, s * 0.40), 0.0, rgba(SOOT));
        }
        m.boxed(top - Vec3::Y * (0.14 + 1.07 * s), Vec3::new(0.05, 0.16, 0.05), 0.0, rgba([0.72, 0.52, 0.14]));
        if let Some(d) = cord {
            rod(m, top - Vec3::Y * 0.04, top + Vec3::Y * d, 0.008, 3, SOOT);
        }
    });
}

/// A mast `h` high on what stands at `foot`, its white light on top.
pub(super) fn mast(g: &mut Geometry, foot: Vec3, h: f32, r: f32, color: Rgb) {
    let (top, foot) = (foot + Vec3::Y * h, stood(g, foot, 0.5));
    pole(g.part(Surface::Matte), (foot, r), (top, r * 0.6), 6, color);
    g.part(Surface::Glow).boxed(top - Vec3::Y * 0.05, Vec3::splat(0.12), 0.0, night(MAST));
    g.lod(Lod::Close, |g| swept(g.part(Surface::Matte), &[(-0.105f32, 0.0f32), (-0.095, 0.054), (0.0, 0.054), (0.008, 0.0)].map(|(y, r)| (top + Vec3::Y * y, r)), 8, DULL));
}

/// The light lamps throw on a flat piece of a room, floor or ceiling (`up`:
/// facing up), into the layer that is added after dark.
pub(super) fn lit(b: &mut BoatModel, x: [f32; 2], z: [f32; 2], y: f32, up: bool, albedo: Rgb) {
    let (nx, nz) = ((((x[1] - x[0]) / 1.2).ceil() as usize).max(2), (((z[1] - z[0]) / 0.9).ceil() as usize).max(2));
    let face = if up { Vec3::Y } else { -Vec3::Y };
    let lamps = b.lamps.clone();
    let light = |p: Vec3| -> Rgb {
        let mut sum = [0.0f32; 3];
        for l in lamps.iter().filter(|l| !l.real) {
            let to = l.at - p;
            // (A ceiling takes what the room sends back, not the lamp under it.)
            let rise = if up { to.y } else { 1.2 };
            if (up && to.y < 0.0) || to.y.abs() > 3.4 {
                continue;
            }
            let d2 = to.x * to.x + to.z * to.z + rise * rise;
            let e = l.k * rise / (d2 * d2.sqrt()) * if up { 1.0 } else { 0.45 };
            (0..3).for_each(|k| sum[k] += l.rgb[k] * e);
        }
        std::array::from_fn(|k| sum[k] * albedo[k])
    };
    let rows: Vec<Vec<Vec3>> = (0..=nz).map(|r| (0..=nx).map(|c| Vec3::new(x[0] + (x[1] - x[0]) * c as f32 / nx as f32, y + face.y * 0.012, z[0] + (z[1] - z[0]) * r as f32 / nz as f32)).collect()).collect();
    sheet(&mut b.lit, &rows, Grain::Up, |_| face, |p, r, c| if r == 0 || c == 0 || r == nz || c == nx { mul(light(p), 0.35) } else { light(p) });
}

/// A band of windows along a wall at `line`, `sill` to `head` over it, with
/// posts every `step`: clear panes near by, dark ones farther off, lit after
/// dark with `lamp`. Returns the heads of the posts.
pub(super) fn windows(b: &mut BoatModel, line: &[Vec3], sill: f32, head: f32, step: f32, frame: Rgb, lamp: Rgb) -> Vec<Vec3> {
    let set = moved(line, -0.035, 0.0);
    let heads = panes(b, &moved(&set, 0.0, sill), &moved(&set, 0.0, head), step, 0.065, frame, lamp);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Trim);
        // (From before the wall to its inner face.)
        bar(m, &moved(line, -0.018, 0.0), 0.11, sill - 0.035, 0.05, frame);
        bar(m, &moved(line, -0.018, 0.0), 0.11, head - 0.015, 0.05, frame);
    });
    heads
}

/// Glass from one line up to another with as many points, with bars `thick`
/// about every `step`. Returns the heads of the bars.
pub(super) fn panes(b: &mut BoatModel, lo: &[Vec3], hi: &[Vec3], step: f32, thick: f32, frame: Rgb, lamp: Rgb) -> Vec<Vec3> {
    let away = outward(lo);
    let rows = |o: f32| -> [Vec<Vec3>; 2] { [lo, hi].map(|l| l.iter().zip(&away).map(|(p, a)| *p + *a * o).collect()) };
    let start = b.glass.positions.len();
    sheet(&mut b.glass, &rows(0.0), Grain::Up, |c| away[c], |_, _, _| [0.055, 0.075, 0.080]);
    glass_marks(&mut b.glass, start);
    sheet(b.afar.part(Surface::Glass), &rows(0.0), Grain::Up, |c| away[c], |_, _, _| [0.035, 0.050, 0.058]);
    if lamp != [0.0; 3] {
        let glow = b.afar.part(Surface::Glow);
        let from = glow.positions.len();
        sheet(glow, &rows(0.006), Grain::Up, |c| away[c], |p, _, _| mul(lamp, 0.30 + 0.14 * (p.x * 1.7).sin().abs()));
        glow.colors[from..].iter_mut().for_each(|c| c[3] = crate::NIGHT_MARK);
    }
    fitted(&mut b.geo, Surface::Trim, |m| {
        let n = lo.len() - 1;
        let mut since = f32::MAX;
        let mut heads = Vec::new();
        for k in 0..=n {
            // (The line's own points, so that a bar stands on both lines.)
            let last = k == n && lo[0].distance_squared(lo[n]) < 1e-6;
            if since >= step * 0.72 && !last {
                m.beam(lo[k], hi[k], thick, rgba(frame));
                heads.push(hi[k]);
                since = 0.0;
            }
            if k < n {
                since += lo[k].distance(lo[k + 1]);
            }
        }
        heads
    })
}

/// The panes from `start` on, marked as the vehicles' clear glass is (their
/// kind, and how dusty they are), with how much light they hold back.
fn glass_marks(m: &mut MeshData, start: usize) {
    m.set_aux_with(start, |p| [p[0], p[1]]);
    m.uvs[start..].iter_mut().for_each(|uv| *uv = [PANE, 0.22]);
    m.colors[start..].iter_mut().for_each(|c| c[3] = 0.24);
}

/// A plan with a round front: a house `len` long and `wide` across about
/// (`x`, 0), its front to `face` (+1 the bow) and bulging `bulge`, as a
/// closed line at height `y`.
pub(super) fn round_house(x: f32, len: f32, wide: f32, face: f32, bulge: f32, y: f32) -> Vec<Vec3> {
    let (h, w) = (len * 0.5, wide * 0.5);
    let r = 0.18f32.min(w * 0.4);
    let mut half: Vec<(f32, f32)> = vec![(-h, 0.0), (-h, w - r), (-h + r * 0.3, w - r * 0.3), (-h + r, w)];
    half.push((h - bulge - r, w));
    for k in 0..=5 {
        let a = k as f32 / 5.0;
        // From the side around to the middle of the front.
        half.push((h - bulge * (1.0 - (a * PI * 0.5).sin()).powf(1.2), (w - r * 0.4 * a) * (1.0 - a)));
    }
    let star: Vec<Vec3> = half.iter().map(|(px, pz)| Vec3::new(x + px * face, y, *pz)).collect();
    let mut line: Vec<Vec3> = if face > 0.0 { star.clone() } else { star.iter().rev().copied().collect() };
    let port: Vec<Vec3> = line.iter().rev().map(|p| Vec3::new(p.x, p.y, -p.z)).collect();
    line.extend(port);
    line.dedup_by(|a, b| a.distance_squared(*b) < 1e-6);
    if line[0].distance_squared(line[line.len() - 1]) > 1e-6 {
        line.push(line[0]);
    }
    line
}

/// A closed line around a rectangle with round corners.
pub(super) fn round_rect(x: [f32; 2], wide: f32, r: f32, y: f32) -> Vec<Vec3> {
    let w = wide * 0.5;
    let mut line = Vec::new();
    for (cx, cz, a0) in [(x[1] - r, w - r, 1.0f32), (x[1] - r, -w + r, 0.0), (x[0] + r, -w + r, -1.0), (x[0] + r, w - r, -2.0)] {
        for k in 0..=4 {
            let a = (a0 - k as f32 / 4.0) * PI * 0.5;
            line.push(Vec3::new(cx + a.cos() * r, y, cz + a.sin() * r));
        }
    }
    line.push(line[0]);
    line
}

/// A roof or an upper deck over a closed line: a plate `thick` with an edge
/// of its own color and `camber`, `over` hanging out over the line.
#[allow(clippy::too_many_arguments)]
pub(super) fn roof(g: &mut Geometry, surface: Surface, line: &[Vec3], over: f32, thick: f32, camber: f32, top: Rgb, edge: Rgb, under: Rgb) {
    let foot = moved(line, over, 0.0);
    let head = moved(&foot, 0.0, thick);
    let away = outward(line);
    sheet(g.part(Surface::Trim), &[foot.clone(), head.clone()], Grain::Up, |c| away[c], |_, _, _| edge);
    let mid = foot[..foot.len() - 1].iter().sum::<Vec3>() / (foot.len() - 1) as f32;
    // Rings in toward the middle line, up by the camber.
    let half = head.iter().map(|p| p.z.abs()).fold(0.1, f32::max);
    let ring = |l: &[Vec3], t: f32, up: f32| -> Vec<Vec3> { l.iter().map(|p| { let z = p.z * (1.0 - t); Vec3::new(p.x + (mid.x - p.x) * t * 0.35, p.y + up * (1.0 - (z / half).powi(2)) , z) }).collect() };
    let rows: Vec<Vec<Vec3>> = [0.0f32, 0.35, 0.7, 1.0].iter().map(|t| ring(&head, *t, camber)).collect();
    sheet(g.part(surface), &rows, Grain::Up, |_| Vec3::Y, |_, _, _| top);
    sheet(g.part(Surface::Trim), &[foot.clone(), ring(&foot, 1.0, 0.0)], Grain::Up, |_| -Vec3::Y, |_, _, _| under);
}

/// Steps from `a` up to `b`, `wide` across, with their stringers and grips.
pub(super) fn stairs(g: &mut Geometry, a: Vec3, b: Vec3, wide: f32, tread: Rgb, paint: Rgb) {
    let run = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    let (yaw, len) = (run.z.atan2(run.x), run.length());
    let side = Vec3::new(-run.z, 0.0, run.x).normalize_or(Vec3::Z) * wide * 0.5;
    g.lod(Lod::Near, |g| {
        let n = ((b.y - a.y) / 0.21).round().max(2.0) as usize;
        let m = g.part(Surface::Trim);
        for k in 1..n {
            let p = a.lerp(b, k as f32 / n as f32);
            m.boxed(p, Vec3::new(len / n as f32 + 0.05, 0.04, wide), yaw, rgba(tread));
        }
        for s in [-1.0f32, 1.0] {
            m.beam(a + side * s, b + side * s, 0.12, rgba(paint));
        }
        let m = g.part(Surface::Matte);
        let up = Vec3::Y * 0.9;
        for (a, b) in [-1.0f32, 1.0].map(|s| (a + side * s, b + side * s)) {
            rod(m, a + up, b + up, 0.022, 5, paint);
            rod(m, a, a + up, 0.02, 5, paint);
            rod(m, b, b + up, 0.02, 5, paint);
        }
    });
}

/// A dock's bollard of cast iron: a foot, a waist for the lines and a head to
/// hold them.
pub fn bollard(m: &mut MeshData, at: Vec3, iron: Rgb) {
    swept(m, &[(0.34, 0.0), (0.33, 0.05), (0.21, 0.09), (0.17, 0.32), (0.19, 0.40), (0.29, 0.47), (0.29, 0.53), (0.17, 0.60), (0.0, 0.615)].map(|(r, y)| (at + Vec3::Y * y, r)), 14, iron);
}

/// A pair of bitts on the deck, and a place for a mooring line.
pub(super) fn bitts(b: &mut BoatModel, at: Vec3, yaw: f32) {
    let (f, _) = ahead(yaw);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        m.boxed(at + Vec3::Y * 0.03, Vec3::new(0.62, 0.06, 0.22), yaw, rgba(SOOT));
        for s in [-0.18f32, 0.18] {
            swept(m, &[(at + f * s, 0.075), (at + f * s + Vec3::Y * 0.30, 0.075), (at + f * s + Vec3::Y * 0.31, 0.105), (at + f * s + Vec3::Y * 0.36, 0.105), (at + f * s + Vec3::Y * 0.37, 0.0)], 8, SOOT);
        }
    });
    b.cleats.push(at + Vec3::Y * 0.2);
}

/// A steam pipe from `a` up to the whistle at its end, `z`.
pub(super) fn whistle(m: &mut MeshData, a: Vec3, z: Vec3, r: f32, color: Rgb) {
    let up = (z - a).normalize_or(Vec3::Y);
    rod(m, a, z, r, 6, color);
    swept(m, &[(z, r), (z + up * 0.02, r * 1.7), (z + up * 0.24, r * 1.7), (z + up * 0.27, 0.0)], 8, color);
}

/// A ventilator: a trunk and a wide mouth turned to `yaw`.
pub(super) fn cowl(g: &mut Geometry, at: Vec3, h: f32, r: f32, yaw: f32, paint: Rgb, mouth: Rgb) {
    let (f, _) = ahead(yaw);
    g.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        let top = at + Vec3::Y * h;
        swept(m, &[(at, r), (top - Vec3::Y * r * 1.4, r), (top - Vec3::Y * r * 0.4 + f * r * 0.25, r * 1.15), (top + f * r * 1.0, r * 1.55), (top + f * r * 1.6, r * 1.75)], 9, paint);
        let mut face: Vec<Vec3> = Vec::new();
        let (s, u) = (Vec3::Y.cross(f), Vec3::Y);
        for k in 0..9 {
            let (sn, cs) = (k as f32 / 9.0 * TAU).sin_cos();
            face.push(top + f * r * 1.45 + (s * cs + u * sn) * r * 1.62);
        }
        m.cap(&face, f, rgba(mouth));
    });
}

/// A life raft in its white canister on a cradle, lying along `yaw`.
pub(super) fn raft(g: &mut Geometry, at: Vec3, yaw: f32) {
    let (f, _) = ahead(yaw);
    g.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        let c = at + Vec3::Y * 0.36;
        let r = 0.27;
        swept(m, &[(c - f * 0.60, 0.0), (c - f * 0.59, r * 0.82), (c - f * 0.50, r), (c - f * 0.03, r), (c - f * 0.02, r * 1.05), (c + f * 0.02, r * 1.05), (c + f * 0.03, r), (c + f * 0.50, r), (c + f * 0.59, r * 0.82), (c + f * 0.60, 0.0)], 10, WHITISH);
        for e in [-0.32f32, 0.32] {
            m.boxed(at + f * e + Vec3::Y * 0.07, Vec3::new(0.06, 0.14, 0.50), yaw, rgba(STEEL));
        }
    });
}

/// A canvas awning between two lines (its long edges), in stripes across
/// it, with a scalloped edge hanging from both.
#[allow(clippy::too_many_arguments)]
pub(super) fn awning(g: &mut Geometry, a: &[Vec3], b: &[Vec3], crown: f32, stripe: f32, colors: [Rgb; 2], hem: f32) {
    let len: f32 = a.windows(2).map(|w| w[0].distance(w[1])).sum();
    let n = (len / stripe).round().max(1.0) as usize;
    let away = Vec3::Z * (a[0].z - b[0].z).signum();
    let m = g.part(Surface::Tarp);
    for k in 0..n {
        let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
        let (pa, pb) = (part(a, t0, t1), part(b, t0, t1));
        let c = colors[k % 2];
        let rows: Vec<Vec<Vec3>> = (0..=6)
            .map(|r| {
                let t = r as f32 / 6.0;
                let up = crown * (1.0 - (2.0 * t - 1.0).abs().powf(2.2));
                [(&pa[0], &pb[0]), (&pa[pa.len() - 1], &pb[pb.len() - 1])].iter().map(|(p, q)| p.lerp(**q, t) + Vec3::Y * up).collect()
            })
            .collect();
        sheet(m, &rows, Grain::Up, |_| Vec3::Y, |_, _, _| c);
        let below: Vec<Vec<Vec3>> = rows.iter().map(|r| r.iter().map(|p| *p - Vec3::Y * 0.015).collect()).collect();
        sheet(m, &below, Grain::Up, |_| -Vec3::Y, |_, _, _| mul(c, 0.72));
        for (edge, o) in [(&pa, away), (&pb, -away)] {
            let (p, q) = (edge[0], edge[edge.len() - 1]);
            let d = q - p;
            let hang: [Vec3; 5] = [p, p - Vec3::Y * hem * 0.72, p + d * 0.5 - Vec3::Y * hem, q - Vec3::Y * hem * 0.72, q];
            for (face, off) in [(o, 0.004f32), (-o, -0.004)] {
                m.cap(&hang.map(|h| h + o * off), face, rgba(if off > 0.0 { c } else { mul(c, 0.72) }));
            }
        }
    }
}

/// Canvas in the opening between two posts: rolled up under the header and
/// tied, or let down `drop` of the way.
pub(super) fn blind(g: &mut Geometry, a: Vec3, b: Vec3, out: Vec3, drop: f32, color: Rgb) {
    let d = b - a;
    let l = d.length();
    if drop < 0.05 {
        g.lod(Lod::Near, |g| {
            let m = g.part(Surface::Tarp);
            let at = |t: f32, sag: f32| a + d * t - Vec3::Y * (0.075 + sag);
            swept(m, &[(at(0.03, 0.0), 0.03), (at(0.05, 0.0), 0.062), (at(0.35, 0.012), 0.066), (at(0.65, 0.012), 0.062), (at(0.95, 0.0), 0.064), (at(0.97, 0.0), 0.03)], 7, color);
            let m = g.part(Surface::Matte);
            for t in [0.22f32, 0.78] {
                ring(m, at(t, 0.008), d, 0.066, 0.009, 1.0, [8, 3], |_| ROPE);
            }
        });
        return;
    }
    let m = g.part(Surface::Tarp);
    let n = (l / 0.16).ceil() as usize;
    let fold = |k: usize| (k as f32 * 1.9).sin() * 0.5 + (k as f32 * 0.83).cos() * 0.5;
    for (face, off) in [(out, 0.006f32), (-out, -0.006)] {
        let rows: Vec<Vec<Vec3>> = (0..=3)
            .map(|r| {
                let t = r as f32 / 3.0;
                (0..=n).map(|k| a + d * (k as f32 / n as f32) - Vec3::Y * drop * (1.0 - t) + out * (off + 0.022 * fold(k) * (1.0 - t))).collect()
            })
            .collect();
        sheet(m, &rows, Grain::Up, |_| face, |_, _, k| mul(color, (0.86 + 0.10 * fold(k + 1)) * if off > 0.0 { 1.0 } else { 0.75 }));
    }
    rod(g.part(Surface::Matte), a + d * 0.02 - Vec3::Y * drop, a + d * 0.98 - Vec3::Y * drop, 0.018, 5, mul(ROPE, 0.6));
}

/// A flag at the stern, its staff leaning aft from what stands under `foot`
/// to `h` over that.
pub(super) fn ensign(g: &mut Geometry, foot: Vec3, h: f32, color: Rgb, staff: Rgb) {
    let low = stood(g, foot, 0.3);
    g.lod(Lod::Near, |g| {
        let top = foot + Vec3::new(-0.28 * h, h, 0.0);
        rod(g.part(Surface::Matte), low, top, 0.016, 5, staff);
        let m = g.part(Surface::Tarp);
        let hoist = (low - top).normalize_or(Vec3::NEG_Y);
        for (face, off) in [(Vec3::Z, 0.004f32), (Vec3::NEG_Z, -0.004)] {
            let rows: Vec<Vec<Vec3>> = [0.52f32, 0.26, 0.0]
                .iter()
                .map(|dn| (0..=6).map(|k| { let t = k as f32 / 6.0; top + hoist * (0.04 + dn) - Vec3::X * 0.78 * t - Vec3::Y * 0.16 * t * t + Vec3::Z * (off + 0.07 * (t * 5.2 + dn * 2.0).sin() * t) }).collect())
                .collect();
            sheet(m, &rows, Grain::Up, |_| face, |_, _, _| color);
        }
    });
}

/// A gangway from the deck's edge at `rim` to a pier whose edge is `quay` off
/// the boat's middle and whose deck is `pier` over the water. Over the pier it
/// lies clear of the deck: the boat rides a little, and from a deck lower than
/// the pier's a straight plank would go through its edge.
pub(super) fn gangway(b: &mut BoatModel, rim: Vec3, hand: f32, quay: f32, pier: f32, wood: Rgb, paint: Rgb) {
    let side = Side::of(rim.z);
    let s = side.sign();
    let g = b.when(When::Alongside(side));
    let (a, e) = (Vec3::new(rim.x, rim.y + 0.05, rim.z - s * 0.45), Vec3::new(rim.x, pier + 0.10, s * (quay + 0.75)));
    let edge = a.lerp(e, (quay - 0.12 - a.z.abs()) / (e.z.abs() - a.z.abs()));
    let edge = edge.with_y(edge.y.max(e.y));
    let w = super::GANGWAY;
    for (p, q) in [(a, edge), (edge, e)] {
        g.part(Surface::Wood).slab(p, q, w * 2.0, 0.06, rgba(wood));
        let n = (p.distance(q) / 0.42).round().max(1.0) as usize;
        for k in 0..n {
            let at = p.lerp(q, (k as f32 + 0.5) / n as f32);
            g.part(Surface::Trim).boxed(at + Vec3::Y * 0.012, Vec3::new(w * 1.9, 0.028, 0.045), 0.0, rgba(mul(wood, 0.7)));
        }
    }
    let m = g.part(Surface::Matte);
    for q in [-w, w] {
        // Its rails, a post at either end and one or two between.
        let way = [a.lerp(edge, 0.03), edge, e.lerp(edge, 0.05)].map(|p| p + Vec3::X * q);
        let mid = (way[0].distance(way[1]) > 2.0).then(|| way[0].lerp(way[1], 0.5));
        for p in way.into_iter().chain(mid) {
            rod(m, p, p + Vec3::Y * 1.0, 0.02, 5, paint);
        }
        for (up, r) in [(0.5f32, 0.014), (1.0, 0.024)] {
            way.windows(2).for_each(|w| rod(m, w[0] + Vec3::Y * up, w[1] + Vec3::Y * up, r, 5, paint));
        }
    }
    gate(b, rim, Some(When::Closed(side)));
    b.places.push(Place { at: Vec3::new(rim.x + hand, rim.y, rim.z - s * 0.7), yaw: s * PI * 0.5, post: Post::Gangway(side) });
}

/// A gate in the rail at `rim`: two posts, and two chains between them, for
/// good or only `when` no gangway lies in it.
pub(super) fn gate(b: &mut BoatModel, rim: Vec3, when: Option<When>) {
    // As far out as there is deck to stand on.
    let foot = |x: f32| (1..8).map(|k| rim + Vec3::new(x, 0.2, rim.z.signum() * -0.05 * k as f32)).find_map(|q| meets(&b.geo, q, -Vec3::Y, 0.45).map(|d| q - Vec3::Y * d)).unwrap_or(rim + Vec3::X * x);
    let feet = [-0.76f32, 0.76].map(foot);
    let post = |k: usize, up: f32| feet[k] + Vec3::Y * up;
    b.geo.lod(Lod::Near, |g| [0, 1].into_iter().for_each(|k| rod(g.part(Surface::Matte), post(k, 0.0), post(k, 0.93), 0.022, 5, STEEL)));
    let g = match when {
        Some(w) => b.when(w),
        None => &mut b.geo,
    };
    g.lod(Lod::Near, |g| [0.45f32, 0.86].into_iter().for_each(|up| g.part(Surface::Matte).wire(post(0, up), post(1, up), 0.09, 0.02, rgba(STEEL))));
}

/// Someone's place at the rail, looking out over it.
pub(super) fn stand(b: &mut BoatModel, at: Vec3, out: Vec3) {
    b.places.push(Place { at, yaw: out.z.atan2(out.x), post: Post::Rail });
}

/// A wheel and its console before whoever stands at `at` facing `yaw`, and
/// their place.
pub(super) fn helm(b: &mut BoatModel, at: Vec3, yaw: f32, wood: Rgb, paint: Rgb) {
    let (f, s) = ahead(yaw);
    b.geo.lod(Lod::Close, |g| {
        g.part(Surface::Trim).boxed(at + f * 0.78 + Vec3::Y * 0.50, Vec3::new(0.34, 1.0, 1.5), yaw, rgba(paint));
        g.part(Surface::Trim).boxed(at + f * 0.76 + Vec3::Y * 1.015, Vec3::new(0.42, 0.03, 1.56), yaw, rgba(wood));
        g.part(Surface::Glow).boxed(at + f * 0.70 + s * 0.45 + Vec3::Y * 1.09, Vec3::new(0.03, 0.12, 0.30), yaw, night([0.10, 0.55, 0.30]));
        let hub = at + f * 0.52 + Vec3::Y * 1.0;
        ring(g.part(Surface::Trim), hub, f, 0.33, 0.020, 1.0, [16, 5], |_| wood);
        for k in 0..3 {
            let (sn, cs) = (k as f32 / 3.0 * PI).sin_cos();
            let d = s * cs + Vec3::Y * sn;
            rod(g.part(Surface::Trim), hub - d * 0.44, hub + d * 0.44, 0.014, 4, wood);
        }
        rod(g.part(Surface::Matte), hub, hub + f * 0.12, 0.05, 6, BRASS);
    });
    b.places.push(Place { at, yaw, post: Post::Helm });
}

/// Rust, soot or damp run down a side. `on` is the side as it is, so many
/// meters along from the streak's middle, so far down it (0 its top, 1 its
/// end): nothing but the dirt tells the streak from what it lies on.
pub(super) fn run(m: &mut MeshData, on: impl Fn(f32, f32) -> Option<Spot>, wide: f32, dirt: Rgb) {
    const DOWN: [(f32, f32); 5] = [(1.0, 0.0), (0.72, 0.30), (0.45, 0.55), (0.2, 0.72), (0.0, 0.85)];
    let spots: Option<Vec<Spot>> = DOWN.iter().flat_map(|(t, _)| [-1.0f32, 0.0, 1.0].map(|k| (*t, wide * k * (1.0 - 0.55 * t)))).map(|(t, aside)| on(aside, t)).collect();
    let Some(spots) = spots else { return };
    let base = m.positions.len() as u32;
    for (k, s) in spots.iter().enumerate() {
        m.positions.push((s.at + s.normal * 0.007).to_array());
        m.normals.push(s.normal.to_array());
        m.tangents.push(s.tangent);
        m.uvs.push(s.uv);
        m.colors.push(rgba(if k % 3 == 1 { mix(s.color, dirt, DOWN[k / 3].1) } else { s.color }));
    }
    for q in [0u32, 1, 3, 4, 6, 7, 9, 10] {
        for t in [[q, q + 1, q + 4], [q, q + 4, q + 3]] {
            let [a, b, c] = t.map(|i| spots[i as usize].at);
            let front = (b - a).cross(c - a).dot(spots[q as usize].normal) > 0.0;
            m.indices.extend((if front { t } else { [t[0], t[2], t[1]] }).map(|i| base + i));
        }
    }
}
