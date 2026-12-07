//! [horizon] The neighbouring towns: where the highway, the railway and
//! the roads off the map lead, a town stands on the far land, seen as a
//! skyline in the haze by day and a field of lights under a glow at night.
//!
//! A town is placed where the ways leaving the map point (one per bearing
//! they share), plus a couple more from the seed alone, each on dry, fairly
//! level far land well past the map. Placement is a pure function of the
//! far land, the ways' bearings and the seed. Later these become real
//! places that trade with the city (`todo.md`, "A big world", step 3).
//!
//! Meshes are in the town's own frame (origin at its centre, on its
//! ground): the renderer puts each at its place, so the translucent
//! skylines sort by distance.
//!
//! [r31-faraway] (P25-3, "far towns float") A town past the fog fades
//! into the haze from the ground up, as a real skyline does in a low haze:
//! the towers show, their feet and the low sprawl go into the haze (the
//! far ground under them lies in solid fog). By night the lights at the
//! ground (the street lights, [`Skyline::streets`]) go as the fog at the
//! town hides its ground, the towers' windows dim with it, and a low glow
//! lies in the haze where the town is (the renderer shades each town's
//! lights by the fog at its distance). The blocks drawn solid are a
//! second mesh ([`Skyline::base`]) the renderer shows as far as the fog at
//! the town lets the ground show (a camera high up, the town nearer):
//! there the town stands built on its ground, its street lights lit. (A
//! land pad under the town was tried first: it read as a disc floating in
//! the haze.)

use super::land::FarLand;
use crate::hash::hash2_salted;
use crate::mesh::MeshData;
use glam::{Vec2, Vec3};

/// Towns stand this far from the centre of the map, and no nearer one another.
pub const NEAREST: f32 = 6200.0;
pub const FARTHEST: f32 = 11500.0;
const APART: f32 = 2600.0;
/// Bearings within this many radians lead to the same town.
const SAME_WAY: f32 = 0.42;

const SALT: u64 = 0x70_57_0E_11;

fn unit(seed: u64, k: u64) -> f32 {
    (hash2_salted(seed, k, SALT) >> 40) as f32 / (1u64 << 24) as f32
}

#[derive(Clone, Debug, PartialEq)]
pub struct FarTown {
    pub pos: Vec2,
    /// Height of the far ground at its centre.
    pub ground: f32,
    /// 0..1: a village to a city.
    pub size: f32,
    /// Built-up radius, metres.
    pub radius: f32,
    /// Its tallest tower, metres.
    pub peak: f32,
    pub seed: u64,
    /// Does a way from the map lead here?
    pub on_way: bool,
}

/// Group bearings (unit directions out of the map) that lead the same way:
/// the mean direction of each group, in a fixed order.
pub fn bearings(exits: &[Vec2]) -> Vec<Vec2> {
    let mut angles: Vec<f32> = exits.iter().filter(|d| d.length_squared() > 1e-6).map(|d| d.y.atan2(d.x)).collect();
    angles.sort_by(|a, b| a.total_cmp(b));
    let mut groups: Vec<Vec<f32>> = Vec::new();
    for a in angles {
        match groups.last_mut() {
            Some(g) if a - g[g.len() - 1] < SAME_WAY => g.push(a),
            _ => groups.push(vec![a]),
        }
    }
    // The first and last groups may meet across ±π.
    if groups.len() > 1 {
        let first = groups[0][0];
        let last = *groups[groups.len() - 1].last().unwrap();
        if first + std::f32::consts::TAU - last < SAME_WAY {
            let tail = groups.pop().unwrap();
            groups[0].extend(tail.into_iter().map(|a| a - std::f32::consts::TAU));
        }
    }
    groups.iter().map(|g| g.iter().fold(Vec2::ZERO, |s, a| s + Vec2::new(a.cos(), a.sin())).normalize_or(Vec2::X)).collect()
}

/// The towns: one where each group of `exits` leads (if dry land can be
/// found that way), then a few from the seed alone. `ground` is the far
/// ground's height.
pub fn place(far: &FarLand, exits: &[Vec2], ground: &dyn Fn(Vec2) -> f32) -> Vec<FarTown> {
    let seed = far.landscape().params.seed;
    let mut towns: Vec<FarTown> = Vec::new();
    // [r25-site] On a real site a town stands only on real dry land the
    // site has data for, and only where a way from the map leads: none are
    // made up from the seed.
    let site = far.landscape().site_ground().is_some();
    let fits = |p: Vec2, towns: &[FarTown]| p.length() <= FARTHEST + 2500.0 && towns.iter().all(|t| t.pos.distance(p) > APART) && far.town_ground(p) && far.landscape().site_data_edge(p) > 600.0;
    let settle = |dir: Vec2, k: u64, on_way: bool, towns: &mut Vec<FarTown>| {
        let side = Vec2::new(-dir.y, dir.x);
        let start = NEAREST + unit(seed, k) * (FARTHEST - NEAREST) * 0.6;
        for step in 0..14 {
            let along = start + step as f32 * 300.0;
            for lateral in [0.0, 450.0, -450.0, 900.0, -900.0, 1500.0, -1500.0] {
                let p = dir * along + side * lateral;
                if fits(p, towns.as_slice()) {
                    let size = if on_way { 0.45 + 0.55 * unit(seed, k + 1) } else { 0.15 + 0.5 * unit(seed, k + 1) };
                    towns.push(FarTown { pos: p, ground: ground(p), size, radius: 450.0 + 900.0 * size, peak: 45.0 + 230.0 * size * size, seed: hash2_salted(seed, k, SALT ^ 0xFF), on_way });
                    return;
                }
            }
        }
    };
    for (i, dir) in bearings(exits).into_iter().enumerate() {
        settle(dir, 100 + i as u64 * 7, true, &mut towns);
    }
    if site {
        return towns;
    }
    let extra = 2 + (unit(seed, 3) * 2.0) as u64;
    for k in 0..extra * 3 {
        if towns.iter().filter(|t| !t.on_way).count() as u64 >= extra {
            break;
        }
        let a = unit(seed, 500 + k) * std::f32::consts::TAU;
        settle(Vec2::new(a.cos(), a.sin()), 900 + k * 13, false, &mut towns);
    }
    towns
}

/// [r31-faraway] Over this many metres above its ground a town's blocks
/// come out of the haze (alpha 0 at the ground, 1 from here up). The
/// walls carry vertex rings at half and all of it, so the fade runs over
/// these metres and not over a tower's whole height.
pub const HAZE_LAYER: f32 = 70.0;

/// [r31-faraway] How much of a block shows `above` metres over its town's
/// ground, past the fog (see [`HAZE_LAYER`]).
pub fn haze_fade(above: f32) -> f32 {
    nd_sim::geom::smoothstep(0.0, HAZE_LAYER, above)
}

/// One town's meshes, in its own frame.
pub struct Skyline {
    /// Towers and blocks: colour is a shade of the haze (1 at the foot,
    /// darker up the towers), drawn in the fog's colour; [r31-faraway]
    /// alpha is how much shows past the fog ([`haze_fade`]).
    pub towers: MeshData,
    /// [r31-faraway] The same blocks, solid (alpha 1): what shows where the
    /// fog lets the ground at the town show.
    pub base: MeshData,
    /// Lit windows and red lamps on the tallest roofs: drawn additive at
    /// night.
    pub lights: MeshData,
    /// [r31-faraway] The street lights, at the ground: drawn additive at
    /// night, as bright as the fog at the town lets its ground show.
    pub streets: MeshData,
    /// The orange glow over the town at night, additive.
    pub glow: MeshData,
}

impl Skyline {
    /// The triangles drawn for it in the haze ([`Skyline::base`] stands
    /// in for the towers only where the town's ground shows).
    pub fn triangles(&self) -> usize {
        (self.towers.indices.len() + self.lights.indices.len() + self.streets.indices.len() + self.glow.indices.len()) / 3
    }
}

/// A light seen from any side: two crossed upright quads and a flat one.
pub fn light_dot(m: &mut MeshData, at: Vec3, size: f32, rgb: [f32; 3]) {
    let c = [rgb[0], rgb[1], rgb[2], 1.0];
    let s = size * 0.5;
    for (u, v) in [(Vec3::X * s, Vec3::Y * s), (Vec3::Z * s, Vec3::Y * s), (Vec3::X * s, Vec3::Z * s)] {
        double_quad(m, [at - u - v, at + u - v, at + u + v, at - u + v], c);
    }
}

/// A quad seen from both sides (the light materials cull back faces).
fn double_quad(m: &mut MeshData, q: [Vec3; 4], c: [f32; 4]) {
    let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(Vec3::Y);
    let base = m.positions.len() as u32;
    for p in q {
        m.positions.push(p.to_array());
        m.normals.push(n.to_array());
        m.colors.push(c);
        m.uvs.push([0.0, 0.0]);
    }
    m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base, base + 3, base + 2]);
}

/// A box tower: four sides and a roof, `shade` from 1 at the foot to
/// `top` at the roof (the haze is thickest low down). [r31-faraway]
/// `haze`: the town's ground level, the alpha at each height being
/// [`haze_fade`] over it, with the walls split at rings over it so the
/// fade follows [`HAZE_LAYER`]; `None` solid.
#[allow(clippy::too_many_arguments)]
fn tower(m: &mut MeshData, at: Vec3, w: f32, d: f32, h: f32, yaw: f32, top: f32, haze: Option<f32>) {
    let (s, c) = yaw.sin_cos();
    let rot = |x: f32, z: f32| Vec3::new(x * c - z * s, 0.0, x * s + z * c);
    let corners = [rot(-w, -d), rot(w, -d), rot(w, d), rot(-w, d)].map(|v| v * 0.5 + at);
    let colour = |y: f32| {
        let k = 1.0 + (top - 1.0) * (y / h.max(1e-3)).clamp(0.0, 1.0);
        let a = haze.map_or(1.0, |g| haze_fade(at.y + y - g));
        [k, k, k, a]
    };
    // The heights the walls are cut at: the foot, the haze rings, the roof.
    let mut cuts = vec![0.0];
    if let Some(g) = haze {
        for ring in [HAZE_LAYER * 0.5, HAZE_LAYER] {
            let y = g + ring - at.y;
            if y > 0.5 && y < h - 0.5 {
                cuts.push(y);
            }
        }
    }
    cuts.push(h);
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let n = Vec3::Y.cross(b - a).normalize_or(Vec3::X);
        for pair in cuts.windows(2) {
            let (lo, hi) = (Vec3::Y * pair[0], Vec3::Y * pair[1]);
            let (cl, ch) = (colour(pair[0]), colour(pair[1]));
            let base = m.positions.len() as u32;
            for (p, col) in [(a + lo, cl), (b + lo, cl), (b + hi, ch), (a + hi, ch)] {
                m.positions.push(p.to_array());
                m.normals.push(n.to_array());
                m.colors.push(col);
                m.uvs.push([0.0, 0.0]);
            }
            // (a, b+up, b) faces out.
            m.indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    let roof = colour(h);
    let up = Vec3::Y * h;
    let base = m.positions.len() as u32;
    for p in corners {
        m.positions.push((p + up).to_array());
        m.normals.push([0.0, 1.0, 0.0]);
        m.colors.push(roof);
        m.uvs.push([0.0, 0.0]);
    }
    m.indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
}

/// Warm sodium, cold white, the odd neon.
fn light_colour(r: f32) -> [f32; 3] {
    if r < 0.62 {
        [1.0, 0.52, 0.16]
    } else if r < 0.9 {
        [0.75, 0.82, 1.0]
    } else if r < 0.95 {
        [1.0, 0.2, 0.75]
    } else {
        [0.2, 0.9, 1.0]
    }
}

/// The town's skyline and lights. `ground(offset)` is the far ground's
/// height at an offset from its centre, less the centre's.
pub fn skyline(t: &FarTown, ground: &dyn Fn(Vec2) -> f32) -> Skyline {
    let r = |k: u64| unit(t.seed, k);
    let mut towers = MeshData::default();
    let mut base = MeshData::default();
    let mut lights = MeshData::default();
    let mut streets = MeshData::default();
    let count = 30 + (t.size * 120.0) as u64;
    let lit = |k: u64| r(k) < 0.6;
    for i in 0..count {
        let k = 1000 + i * 17;
        let ang = r(k) * std::f32::consts::TAU;
        let dist = t.radius * r(k + 1).powf(1.35);
        let off = Vec2::new(ang.cos(), ang.sin()) * dist;
        let core = 1.0 - dist / t.radius;
        let tall = r(k + 2);
        // Towers in the middle, low wide blocks out in the sprawl.
        let (w, d, h) = if tall < 0.35 + 0.4 * core {
            let h = 14.0 + t.peak * core.powf(1.6) * (0.3 + 0.7 * r(k + 3));
            let w = 18.0 + 22.0 * r(k + 4) + h * 0.12;
            (w, w * (0.7 + 0.5 * r(k + 5)), h)
        } else {
            (50.0 + 70.0 * r(k + 4), 40.0 + 60.0 * r(k + 5), 9.0 + 12.0 * r(k + 3))
        };
        // [r31-faraway] Down to the lowest ground under it (a wide block
        // on a slope stood on its middle, its low corners over the land).
        let reach = 0.5 * w.hypot(d);
        let foot = [Vec2::ZERO, Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].iter().map(|k| ground(off + *k * reach)).fold(f32::INFINITY, f32::min) - 4.0;
        let at = Vec3::new(off.x, foot, off.y);
        let top = 0.86 - 0.32 * (h / (t.peak + 20.0)).min(1.0);
        // [r31-faraway] Out of the haze from the ground up; solid in `base`.
        let yaw = r(k + 6) * 1.6;
        let g = foot + 4.0;
        tower(&mut towers, at, w, d, h + 4.0, yaw, top, Some(g));
        tower(&mut base, at, w, d, h + 4.0, yaw, top, None);
        // Lit floors: a few bands of windows on two faces.
        if h > 20.0 {
            let bands = 1 + (h / 30.0) as u64;
            for b in 0..bands {
                if !lit(k + 20 + b) {
                    continue;
                }
                let y = foot + 6.0 + (h - 8.0) * (b as f32 + 0.3 + 0.4 * r(k + 40 + b)) / bands as f32;
                let warm = light_colour(r(k + 60 + b) * 0.9);
                // [r31-faraway] Dimmer low down, in the haze.
                let glow = (0.35 + 0.4 * r(k + 80 + b)) * haze_fade(y - g).max(0.25);
                let rgb = [warm[0] * glow, warm[1] * glow, warm[2] * glow];
                let band = (h / bands as f32 * 0.45).clamp(6.0, 22.0);
                light_dot(&mut lights, Vec3::new(off.x, y, off.y), band.max(w * 0.55), rgb);
            }
            if h > 110.0 {
                light_dot(&mut lights, Vec3::new(off.x, foot + h + 7.0, off.y), 7.0, [1.6, 0.05, 0.03]);
            }
        }
    }
    // Street lights along a loose grid of streets out into the sprawl.
    let street_count = 80 + (t.size * 320.0) as u64;
    for i in 0..street_count {
        let k = 50_000 + i * 11;
        let ang = r(k) * std::f32::consts::TAU;
        let dist = t.radius * 1.35 * r(k + 1).sqrt();
        let mut off = Vec2::new(ang.cos(), ang.sin()) * dist;
        // Onto the grid: one coordinate snapped to a street every 90 m.
        if r(k + 2) < 0.5 {
            off.x = (off.x / 90.0).round() * 90.0;
        } else {
            off.y = (off.y / 90.0).round() * 90.0;
        }
        let c = light_colour(r(k + 3));
        let k2 = 0.5 + 0.5 * r(k + 4);
        light_dot(&mut streets, Vec3::new(off.x, ground(off) + 6.0, off.y), 11.0, [c[0] * k2, c[1] * k2, c[2] * k2]);
    }
    Skyline { towers, base, lights, streets, glow: glow_dome(t.radius * 1.7, t.radius * 0.45 + t.peak) }
}

/// The warm haze of light over the town at night: soft discs of glow
/// hanging over it, brightest in the middle and fading to nothing at their
/// rims, so from far off they read as a glow hugging the town and from
/// above as a soft pool. [r31-faraway] (P25-3) The lowest lies just over
/// the ground: where the fog hides the town's streets, the haze there
/// glows with their light (the lights do not hang over a dark band). Drawn additive, so the fade is in the colour (an
/// additive material ignores alpha), and from both sides.
/// [r31-faraway] The lowest disc of glow, metres over the town's ground.
pub const GLOW_LOW: f32 = 12.0;

fn glow_dome(radius: f32, height: f32) -> MeshData {
    let mut m = MeshData::default();
    let (segs, rings) = (32usize, 6usize);
    for (y, k) in [(GLOW_LOW, 0.8), (height * 0.25, 1.0), (height * 0.7, 0.55)] {
        let start = m.positions.len() as u32;
        for j in 0..=rings {
            let v = j as f32 / rings as f32;
            let fade = (1.0 - v).powf(2.2) * k;
            for i in 0..=segs {
                let u = i as f32 / segs as f32 * std::f32::consts::TAU;
                m.positions.push([radius * v * u.cos(), y, radius * v * u.sin()]);
                m.normals.push([0.0, 1.0, 0.0]);
                m.colors.push([0.30 * fade, 0.14 * fade, 0.05 * fade, 1.0]);
                m.uvs.push([u, v]);
            }
        }
        let row = segs as u32 + 1;
        for j in 0..rings as u32 {
            for i in 0..segs as u32 {
                let a = start + j * row + i;
                let (b, c, d) = (a + 1, a + row, a + row + 1);
                m.indices.extend_from_slice(&[a, c, b, b, c, d, a, b, c, b, d, c]);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r31-faraway] (fix pass) The fade runs over the lowest
    /// [`HAZE_LAYER`] metres, not up a tower's whole height: the walls are
    /// cut at rings there, so a tall tower is solid from 70 m up and a low
    /// block's roof shows as much as its height says.
    #[test]
    fn a_towers_haze_runs_over_its_lowest_metres() {
        let mut m = MeshData::default();
        // A 200 m tower on ground 0, its foot 4 m under it.
        tower(&mut m, Vec3::new(0.0, -4.0, 0.0), 30.0, 30.0, 204.0, 0.0, 0.6, Some(0.0));
        let at = |y: f32| m.positions.iter().zip(&m.colors).filter(|(p, _)| (p[1] - y).abs() < 1e-3).map(|(_, c)| c[3]).collect::<Vec<_>>();
        assert!(!at(HAZE_LAYER).is_empty(), "a ring at the top of the haze");
        assert!(at(HAZE_LAYER).iter().all(|&a| a == 1.0), "solid from {HAZE_LAYER} m up");
        assert!(at(HAZE_LAYER * 0.5).iter().all(|&a| (a - 0.5).abs() < 1e-6), "half way: half");
        assert!(at(-4.0).iter().all(|&a| a == 0.0), "nothing at the foot");
        for (p, c) in m.positions.iter().zip(&m.colors) {
            assert!((c[3] - haze_fade(p[1])).abs() < 1e-6, "every vertex has its height's fade");
        }
        // Over the haze rings the step to the next vertex is linear: the
        // mesh's fade is never more than a little off the smoothstep.
        for y in (0..=70).map(|y| y as f32) {
            let lin = if y < 35.0 { 0.5 * y / 35.0 } else { 0.5 + 0.5 * (y - 35.0) / 35.0 };
            assert!((lin - haze_fade(y)).abs() < 0.13, "{y} m: {lin} vs {}", haze_fade(y));
        }
        // A 20 m block: no ring inside it, its roof as faded as 20 m says.
        let mut b = MeshData::default();
        tower(&mut b, Vec3::new(0.0, -4.0, 0.0), 60.0, 50.0, 24.0, 0.0, 0.8, Some(0.0));
        assert_eq!(b.positions.len(), 4 * 4 + 4, "four walls of one quad and a roof");
        let roof = b.colors.last().unwrap()[3];
        assert!((roof - haze_fade(20.0)).abs() < 1e-6 && roof > 0.15, "{roof}");
        // Solid: one quad a wall, alpha 1.
        let mut s = MeshData::default();
        tower(&mut s, Vec3::new(0.0, -4.0, 0.0), 30.0, 30.0, 204.0, 0.0, 0.6, None);
        assert_eq!(s.positions.len(), 4 * 4 + 4);
        assert!(s.colors.iter().all(|c| c[3] == 1.0));
    }
}
