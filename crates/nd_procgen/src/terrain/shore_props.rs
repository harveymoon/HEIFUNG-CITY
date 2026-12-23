//! [r43-surf] What lies and grows on a shore, by the drawn coast
//! (`terrain::coast`): boulders on the rocky stretches, standing in the wash
//! and in the shallows before them, a few alone on the sand; driftwood along
//! the line the highest wash leaves; dune grass in clumps over the back of a
//! beach.
//!
//! Render side only. Every pick is a hash of its grid cell, as the rocks'
//! (`terrain::rocks`), so clearing a cell moves nothing else. The sand
//! outside the simulation's shoreline is never built on but by docks and
//! jetties, which the coast already keeps clear; behind it the caller says
//! what ground is free, and where the shore is cut for a quay wall or a bank:
//! none of it lies there, in front or behind.

use super::coast::{Coast, CoastSpot};
use crate::hash::hash2_salted;
use crate::surface::{Geometry, Lod, Surface};
use crate::MeshData;
use glam::{Vec2, Vec3};
use nd_sim::geom::smoothstep;
use nd_sim::landscape::WATER_LEVEL;
use nd_sim::Climate;
use std::collections::BTreeMap;
use std::f32::consts::TAU;

/// Side of the tiles the pieces come in, meters.
pub const TILE: f32 = 96.0;
/// The placement's grid, meters.
const STEP: f32 = 4.0;

/// What a tile holds, for counts and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub boulders: u32,
    pub driftwood: u32,
    pub grass: u32,
}

struct Pick(u64, u64);

impl Pick {
    fn f(&mut self) -> f32 {
        self.1 += 1;
        (hash2_salted(self.0, self.1, 0xBEAC) >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

/// Dune grass and stone by climate: grass at its foot and tip, how much of
/// it grows, and the rock.
fn tones(c: Climate) -> ([f32; 3], [f32; 3], f32, [f32; 3]) {
    match c {
        Climate::Tropical => ([0.09, 0.13, 0.04], [0.36, 0.38, 0.15], 0.9, [0.33, 0.30, 0.25]),
        Climate::Desert => ([0.14, 0.13, 0.06], [0.44, 0.38, 0.2], 0.4, [0.42, 0.31, 0.21]),
        Climate::Temperate => ([0.1, 0.12, 0.05], [0.4, 0.38, 0.18], 1.0, [0.29, 0.28, 0.26]),
        Climate::Arctic => ([0.12, 0.12, 0.08], [0.38, 0.35, 0.24], 0.25, [0.32, 0.33, 0.34]),
        Climate::Volcanic => ([0.08, 0.12, 0.04], [0.3, 0.33, 0.12], 0.5, [0.075, 0.073, 0.076]),
    }
}

/// The shore's pieces, tile by tile. `clear`: is the ground at a point free;
/// `cut`: is it cut out of the ground mesh (`LandscapeTiles::is_cut`).
pub fn shore_props(coast: &Coast, climate: Climate, seed: u64, clear: &(dyn Fn(Vec2) -> bool + Sync), cut: &(dyn Fn(Vec2) -> bool + Sync), draw_y: &(dyn Fn(Vec2) -> f32 + Sync)) -> BTreeMap<(i32, i32), (Geometry, Counts)> {
    let (_, half) = coast.size();
    let reach = half - 420.0;
    let n = (reach * 2.0 / STEP) as i32;
    let boulder = [stone_mesh(9, 6, 1), stone_mesh(8, 5, 2), stone_mesh(9, 6, 3), stone_mesh(5, 3, 4)];
    // Coarse squares with no shore in them are passed over.
    const SQUARE: i32 = 8;
    let rows: Vec<i32> = (0..=n / SQUARE).collect();
    let rows = crate::par::par_map(&rows, 2, |&sj| {
        let mut out: BTreeMap<(i32, i32), (Geometry, Counts)> = BTreeMap::new();
        for si in 0..=n / SQUARE {
            let mid = Vec2::new(-reach + ((si * SQUARE) as f32 + 4.0) * STEP, -reach + ((sj * SQUARE) as f32 + 4.0) * STEP);
            if coast.at(mid).is_none_or(|s| s.d.abs() > 60.0) {
                continue;
            }
            for j in sj * SQUARE..(sj + 1) * SQUARE {
                for i in si * SQUARE..(si + 1) * SQUARE {
                    let mut r = Pick(hash2_salted(((i as u32 as u64) << 32) | j as u32 as u64, seed, 0x5409), 0);
                    let p = Vec2::new(-reach + (i as f32 + r.f()) * STEP, -reach + (j as f32 + r.f()) * STEP);
                    let Some(s) = coast.at(p).filter(|s| s.reach > 2.0 && s.up() > -18.0 && s.d < 24.0) else { continue };
                    if (s.d >= 0.0 && !clear(p)) || by_a_wall(p, cut) {
                        continue;
                    }
                    let key = ((p.x / TILE).floor() as i32, (p.y / TILE).floor() as i32);
                    let slot = out.entry(key).or_default();
                    cell(&mut slot.0, &mut slot.1, &mut r, p, &s, climate, &boulder, draw_y);
                }
            }
        }
        out
    });
    // A tile's pieces in the order of its rows.
    let mut out: BTreeMap<(i32, i32), (Geometry, Counts)> = BTreeMap::new();
    for (key, (g, n)) in rows.into_iter().flatten() {
        let slot = out.entry(key).or_default();
        slot.0.append(&g);
        slot.1 = Counts { boulders: slot.1.boulders + n.boulders, driftwood: slot.1.driftwood + n.driftwood, grass: slot.1.grass + n.grass };
    }
    out.retain(|_, (_, c)| *c != Counts::default());
    out
}

/// Is the ground cut out within a few meters of `p`: a wall or a bank in the
/// strip of water along the shore, a lot's floor behind it.
fn by_a_wall(p: Vec2, cut: &(dyn Fn(Vec2) -> bool + Sync)) -> bool {
    cut(p) || [3.5, 7.0].iter().any(|r| (0..8).any(|k| cut(p + Vec2::from_angle(k as f32 / 8.0 * TAU) * *r)))
}

#[allow(clippy::too_many_arguments)]
fn cell(g: &mut Geometry, n: &mut Counts, r: &mut Pick, p: Vec2, s: &CoastSpot, climate: Climate, unit: &[MeshData; 4], draw_y: &dyn Fn(Vec2) -> f32) {
    let (foot, tip, grows, stone) = tones(climate);
    let (up, sandy) = (s.up(), s.sand());
    // Boulders: thick on the rocky stretches, thinning out into the water
    // and up the bank; on sand one now and then. Calm water has washed out
    // few, and none lie up on the grass behind it.
    let rocky = 1.0 - smoothstep(0.1, 0.5, sandy);
    let band = smoothstep(-18.0, -4.0, up) * (1.0 - smoothstep(1.0, 2.5 + 6.5 * s.surf, s.d)) * (0.3 + 0.7 * smoothstep(0.0, 0.5, s.surf));
    if r.f() < band * (0.55 * rocky + 0.004) {
        let many = 1 + (r.f() * 4.6 * rocky) as u32;
        for k in 0..many {
            let q = p + Vec2::from_angle(r.f() * TAU) * if k == 0 { 0.0 } else { r.range(0.8, 2.6) };
            let big = (0.35 + 1.9 * r.f().powi(3)) * if k == 0 { 1.0 } else { 0.6 };
            let y = draw_y(q);
            let size = Vec3::new(big * r.range(0.8, 1.3), big * r.range(0.8, 1.25), big);
            // The small ones only close by.
            g.lod(if big > 0.7 { Lod::Mid } else { Lod::Near }, |g| {
                stone_at(g, &unit[if big < 0.6 { 3 } else { (r.f() * 3.0) as usize }], Vec3::new(q.x, y - size.y * 0.15, q.y), size, r.f() * TAU, stone, r.range(0.75, 1.25));
            });
            n.boulders += 1;
        }
        return;
    }
    // Driftwood, bleached, lying more or less along the shore where the wash
    // left it.
    let line = 5.5 + 6.0 * s.surf;
    if up > line - 2.5 && up < line + 3.5 && s.reach > 4.0 && r.f() < 0.028 + 0.03 * (1.0 - sandy) {
        let along = shoreward(p, draw_y).perp();
        let dir = Vec2::from_angle(along.to_angle() + r.range(-0.6, 0.6));
        let len = r.range(0.8, 1.6) + 3.4 * r.f().powi(3);
        let thick = 0.035 + 0.035 * len * r.range(0.7, 1.3);
        let c = [0.30, 0.27, 0.23].map(|v| v * r.range(0.7, 1.15));
        g.lod(if len > 2.6 { Lod::Mid } else { Lod::Near }, |g| {
            let m = g.part(Surface::Wood);
            let at = |t: f32, up: f32| {
                let q = p + dir * (t * len) + dir.perp() * (t * t * 0.18 * len);
                Vec3::new(q.x, draw_y(q) + thick * 0.55 + up, q.y)
            };
            let col = [c[0], c[1], c[2], 1.0];
            m.tube_capped(at(-0.5, 0.0), at(0.05, 0.02), thick, 6, true, false, col);
            m.tube_capped(at(0.05, 0.02), at(0.5, 0.1), thick * 0.72, 6, false, true, col);
            if len > 1.8 {
                let b = at(0.12, 0.03);
                let side = dir.perp() * if r.f() < 0.5 { 1.0 } else { -1.0 } + dir * 0.8;
                m.tube_capped(b, b + Vec3::new(side.x, 0.45, side.y) * 0.2 * len, thick * 0.35, 5, false, true, col);
            }
        });
        n.driftwood += 1;
        return;
    }
    // Dune grass, in drifts over the back of the sand.
    let drift = {
        let q = p * 0.045;
        (q.x.sin() + (q.y * 1.3 + q.x * 0.6).sin() + ((q.x + q.y) * 2.1).sin() * 0.6) * 0.38
    };
    let back = smoothstep(-0.22 * s.reach, 2.0, s.d) * (1.0 - smoothstep(9.0, 20.0, s.d));
    if s.reach > 4.0 && r.f() < back * grows * (0.12 + 0.75 * smoothstep(0.0, 0.5, drift)) {
        let clumps = 2 + (r.f() * 3.0) as u32;
        g.lod(Lod::Near, |g| {
            let m = g.part(Surface::Foliage);
            for _ in 0..clumps {
                let q = p + Vec2::from_angle(r.f() * TAU) * r.range(0.0, 1.7);
                let root = Vec3::new(q.x, draw_y(q) - 0.03, q.y);
                let tall = r.range(0.45, 0.95);
                let tone = r.range(0.75, 1.2);
                for _ in 0..15 {
                    blade(m, r, root, tall, foot.map(|v| v * tone), tip.map(|v| v * tone));
                }
            }
        });
        n.grass += clumps;
    }
}

/// The way up the beach at `p` by the drawn ground.
fn shoreward(p: Vec2, draw_y: &dyn Fn(Vec2) -> f32) -> Vec2 {
    let e = 4.0;
    Vec2::new(draw_y(p + Vec2::X * e) - draw_y(p - Vec2::X * e), draw_y(p + Vec2::Y * e) - draw_y(p - Vec2::Y * e)).normalize_or(Vec2::X)
}

/// One arching blade, seen from both sides.
fn blade(m: &mut MeshData, r: &mut Pick, root: Vec3, tall: f32, foot: [f32; 3], tip: [f32; 3]) {
    let a = r.f() * TAU;
    let out = Vec3::new(a.cos(), 0.0, a.sin());
    let side = Vec3::new(-out.z, 0.0, out.x);
    let wide = side * r.range(0.013, 0.024);
    let base = root + out * r.range(0.0, 0.16);
    let h = tall * r.range(0.6, 1.1);
    let lean = r.range(0.15, 0.8) * h;
    let mid = base + out * lean * 0.35 + Vec3::Y * h * 0.62;
    let top = base + out * lean + Vec3::Y * h * 0.95;
    let half = [0, 1, 2].map(|k| (foot[k] + tip[k]) * 0.5);
    let n = (Vec3::Y * 0.8 + out * 0.3).normalize().to_array();
    let i = m.positions.len() as u32;
    for (q, c) in [(base - wide, foot), (base + wide, foot), (mid - wide, half), (mid + wide, half), (top, tip)] {
        m.positions.push(q.to_array());
        m.normals.push(n);
        m.colors.push([c[0], c[1], c[2], 1.0]);
        m.uvs.push([q.x, q.y]);
        m.tangents.push([side.x, side.y, side.z, 1.0]);
        if !m.aux.is_empty() {
            m.aux.push([0.0, 0.0]);
        }
    }
    for t in [[0u32, 1, 2], [2, 1, 3], [2, 3, 4]] {
        m.indices.extend_from_slice(&[i + t[0], i + t[1], i + t[2], i + t[0], i + t[2], i + t[1]]);
    }
}

/// A stone about a unit in radius, its foot at -0.3: a squarish ball knocked
/// out of shape and planed off here and there, so it has flats and edges.
fn stone_mesh(sides: usize, rings: usize, salt: u64) -> MeshData {
    let mut m = MeshData::default();
    let mut r = Pick(hash2_salted(salt, 77, 0x570E), 0);
    let mut way = || Vec3::new(r.range(-1.0, 1.0), r.range(-0.4, 1.0), r.range(-1.0, 1.0)).normalize_or(Vec3::Y);
    let cuts: Vec<(Vec3, f32)> = (0..9).map(|k| (way(), 0.62 + 0.035 * k as f32)).collect();
    let out = |p: Vec3| {
        let mut q = p * (1.0 + 0.07 * (p.x * 5.1 + p.y * 3.3 + salt as f32).sin() + 0.06 * (p.z * 6.7 - p.x * 2.9 + salt as f32 * 2.0).sin());
        for (n, d) in &cuts {
            let over = q.dot(*n) - d;
            if over > 0.0 {
                q -= *n * over;
            }
        }
        q
    };
    m.positions.push(out(Vec3::Y).to_array());
    for j in 1..=rings {
        let a = j as f32 / rings as f32 * 1.95;
        for i in 0..sides {
            let b = (i as f32 + 0.5 * (j % 2) as f32) / sides as f32 * TAU;
            m.positions.push(out(Vec3::new(a.sin() * b.cos(), a.cos(), a.sin() * b.sin())).to_array());
        }
    }
    let at = |j: usize, i: usize| (1 + (j - 1) * sides + i % sides) as u32;
    for i in 0..sides {
        m.indices.extend_from_slice(&[0, at(1, i + 1), at(1, i)]);
        for j in 1..rings {
            // (Every other ring is turned by half a side.)
            let (a, b, c, d) = (at(j, i), at(j, i + 1), at(j + 1, i), at(j + 1, i + 1));
            if j % 2 == 1 {
                m.indices.extend_from_slice(&[a, b, d, a, d, c]);
            } else {
                m.indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
    }
    let mut n = vec![Vec3::ZERO; m.positions.len()];
    for t in m.indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|k| Vec3::from(m.positions[k as usize]));
        let f = (b - a).cross(c - a);
        t.iter().for_each(|k| n[*k as usize] += f);
    }
    m.normals = n.iter().map(|v| v.normalize_or(Vec3::Y).to_array()).collect();
    m
}

/// A stone from a unit mesh: rough and dry above, dark and slick below the
/// reach of the water (each face goes to the one surface or the other).
fn stone_at(g: &mut Geometry, unit: &MeshData, at: Vec3, size: Vec3, yaw: f32, tone: [f32; 3], light: f32) {
    let mut m = MeshData::default();
    let turn = glam::Quat::from_rotation_y(yaw) * glam::Quat::from_rotation_x(0.25 * (yaw * 3.0).sin());
    for (k, p) in unit.positions.iter().enumerate() {
        let q = at + turn * (Vec3::from(*p) * size);
        let nrm = (turn * (Vec3::from(unit.normals[k]) / size)).normalize_or(Vec3::Y);
        let wet = 1.0 - smoothstep(WATER_LEVEL + 0.15, WATER_LEVEL + 0.5, q.y);
        let grain = 0.86 + 0.28 * ((hash2_salted(k as u64, yaw.to_bits() as u64, 7) >> 40) as f32 / (1u64 << 24) as f32);
        let c = [0, 1, 2].map(|c| {
            let dry = tone[c] * light * grain;
            let slick = dry * [0.42, 0.47, 0.38][c];
            dry + (slick - dry) * wet
        });
        m.positions.push(q.to_array());
        m.normals.push(nrm.to_array());
        m.colors.push([c[0], c[1], c[2], 1.0]);
        // (A slanted cut through the grain, which no upright or level face
        // lies along.)
        m.uvs.push([q.x + 0.6 * q.y, q.z + 0.6 * q.y]);
        // (Its own: one worked out from the UVs can come out empty, and the
        // stone black.)
        let t = nrm.any_orthonormal_vector();
        m.tangents.push([t.x, t.y, t.z, 1.0]);
    }
    let (wet, dry): (Vec<[u32; 3]>, Vec<[u32; 3]>) = unit.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).partition(|t| t.iter().map(|k| m.positions[*k as usize][1]).sum::<f32>() / 3.0 < WATER_LEVEL + 0.3);
    for (faces, surface) in [(wet, Surface::Matte), (dry, Surface::WornConcrete)] {
        if !faces.is_empty() {
            let mut part = m.clone();
            part.indices = faces.into_iter().flatten().collect();
            part.drop_unused();
            g.part(surface).append(&part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::landscape::{LandscapeParams, LandscapePreset};
    use nd_sim::{World, WorldConfig};

    fn isle() -> World {
        World::new(WorldConfig { landscape: LandscapeParams { climate: Climate::Tropical, ..LandscapeParams::preset(LandscapePreset::Islands, 3) }, ..WorldConfig::default() })
    }

    /// Every kind lies on an island's shores, on the drawn ground, and none
    /// on ground that is not clear.
    #[test]
    fn shores_have_boulders_driftwood_and_grass() {
        let w = isle();
        let coast = Coast::of(&w);
        let y = |p: Vec2| w.ground_height(p).max(coast.floor(p).unwrap_or(f32::MIN));
        let total = |v: &BTreeMap<(i32, i32), (Geometry, Counts)>| v.values().fold(Counts::default(), |a, (_, c)| Counts { boulders: a.boulders + c.boulders, driftwood: a.driftwood + c.driftwood, grass: a.grass + c.grass });
        let all = shore_props(&coast, Climate::Tropical, 3, &|_| true, &|_| false, &y);
        let n = total(&all);
        assert!(n.boulders > 100 && n.driftwood > 20 && n.grass > 200, "{n:?}");
        for (g, _) in all.values() {
            for m in Lod::DETAIL.into_iter().flat_map(|l| g.detail_iter(l)).map(|(_, m)| m).filter(|m| !m.tangents.is_empty()) {
                assert_eq!(m.tangents.len(), m.positions.len());
            }
        }
        let tris: usize = all.values().map(|(g, _)| g.triangle_count()).sum();
        assert!(tris < 1_300_000, "{tris} triangles");
        let built = shore_props(&coast, Climate::Tropical, 3, &|_| false, &|_| false, &y);
        assert!(total(&built).grass < n.grass / 2, "grass keeps off built ground");
        // Stone is rough where it is dry; the slick part is the wet foot.
        for (g, _) in all.values() {
            for (s, m) in Lod::DETAIL.into_iter().flat_map(|l| g.detail_iter(l)) {
                let high = m.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
                assert!(s != Surface::Matte || high < WATER_LEVEL + 1.8, "a slick stone face {high} m up");
            }
        }
        // The stones face out all the way around.
        for salt in 1..4 {
            let m = stone_mesh(9, 6, salt);
            let inward = m.positions.iter().zip(&m.normals).filter(|(p, n)| Vec3::from(**p).dot(Vec3::from(**n)) <= 0.0).count();
            assert_eq!(inward, 0, "stone {salt}");
        }
        // Nor any along a shore cut for walls, in front of them or behind.
        assert!(shore_props(&coast, Climate::Tropical, 3, &|_| true, &|_| true, &y).is_empty());
        // A river has none of it.
        let river = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
        assert!(shore_props(&Coast::of(&river), Climate::Temperate, 8, &|_| true, &|_| false, &|_| 0.0).is_empty());
    }

    /// [r43-surf] A harbor city's quays and banks have no boulders on the
    /// lawn behind them or in the water under them.
    #[test]
    fn no_boulders_by_a_quay_wall() {
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::CoastalRiver, 2);
        let coast = Coast::of(&w);
        let holes = crate::holes::HoleSet::new(crate::holes::ground_holes(&w));
        let pieces = crate::water_edge::cut_pieces(&w, &crate::lot_ground::TerrainProbe::new(&w));
        let near = |coast: &Coast, cut: &(dyn Fn(Vec2) -> bool + Sync)| {
            let props = shore_props(coast, w.landscape.params.climate, 2, &|_| true, cut, &|p| w.ground_height(p).max(coast.floor(p).unwrap_or(f32::MIN)));
            let at: Vec<Vec2> = props.values().flat_map(|(g, _)| Lod::DETAIL.into_iter().flat_map(|l| g.detail_iter(l)).flat_map(|(_, m)| m.positions.iter().step_by(3)).map(|p| Vec2::new(p[0], p[2]))).collect();
            at.iter().filter(|p| pieces.iter().any(|e| nd_sim::geom::project_on_segment(**p, e.a, e.b).1.distance(**p) < 4.0)).count()
        };
        let (was, now) = (near(&Coast::uncut(&w), &|_| false), near(&coast, &|p| holes.contains(p)));
        assert!(was > 50 && now == 0, "{now} of {was} left by the walls");
    }
}
