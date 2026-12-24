//! [horizon] The world past the map, drawn out to the horizon: the far
//! ground and its mountains in rings of ever coarser detail, the far water,
//! the ways running on to the neighboring towns, the
//! towns' skylines and their lights at night, and the shipping lanes.
//!
//! Everything here is a pure function of the saved map (its seed and
//! generated features, [`FarLand`]), the ways leading off it and world
//! coordinates. Nothing is simulated and nothing is written back.
//!
//! The pieces and their budgets (tested):
//! - the far ground: four quadrant meshes, about 600k triangles in all, out
//!   to the horizon ([`GROUND_REACH`]), opaque, lit and fogged; its first row
//!   of vertices is the playable ground's last ([`Seam`]);
//! - the far water: four quadrant meshes in rings from the fine sheet's
//!   edge out to the horizon;
//! - the towns and ways ([`towns`], [`ways`]): a few meshes in all.

pub mod land;
pub mod rings;
pub mod towns;
pub mod ways;

pub use land::{FarLand, FAR_D, HORIZON, SEAM_BLEND};
pub use rings::{Ring, Sample};

use crate::climate;
use crate::color::{mix, mul};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::terrain::wild_ground::wild_vertex;
use crate::terrain::{GroundSpot, LandColours, SpotCover};
use glam::Vec2;
use nd_sim::geom::smoothstep;
use nd_sim::landscape::{BANK_HEIGHT, LAND_HALF, WATER_LEVEL};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// The far ground's rings end here (each boundary rounded onto the next
/// ring's grid), the last at [`HORIZON`]. [r43-land] The mountains past the
/// fog stand on it: they were a translucent layer of their own on a 256 m
/// grid that went clear over low land, and hung over the haze as crescents.
pub const GROUND_REACH: [f32; 4] = [2560.0, 5120.0, 11264.0, HORIZON];
/// The fine water sheet (`terrain::build_water`) reaches this far.
pub const FINE_WATER: f32 = LAND_HALF + 400.0;

/// The far water's rings, from the fine sheet's edge (400 m past the
/// land's, `half`): 40 m cells to the first boundary past it, then each
/// ring twice as coarse.
pub fn water_rings(half: f32) -> Vec<Ring> {
    let steps = [(3200.0, 40.0), (4800.0, 80.0), (8000.0, 160.0), (12800.0, 320.0), (HORIZON, 640.0)];
    let mut out: Vec<Ring> = Vec::new();
    let mut at = half + 400.0;
    for (outer, cell) in steps {
        if outer <= at {
            continue;
        }
        let cell = if out.is_empty() { 40.0 } else { cell };
        out.push(Ring { inner: at, outer, cell });
        at = outer;
    }
    out
}

/// The playable ground's outermost vertices (on the square of half side
/// `half`), as its mesh has them: the far ground's first row is these.
pub struct Seam {
    half: f32,
    cell: f32,
    verts: HashMap<(i32, i32), Sample>,
}

impl Seam {
    /// From the playable ground's meshes (its tiles), whose grid has cell
    /// `cell` and reaches `half`.
    pub fn from_meshes<'m>(meshes: impl IntoIterator<Item = &'m MeshData>, half: f32, cell: f32) -> Self {
        let mut verts = HashMap::new();
        for m in meshes {
            for (i, p) in m.positions.iter().enumerate() {
                if (p[0].abs().max(p[2].abs()) - half).abs() > 0.01 {
                    continue;
                }
                let s = Sample { h: p[1], normal: m.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]), rgba: m.colors.get(i).copied().unwrap_or([1.0; 4]) };
                verts.insert(seam_key(Vec2::new(p[0], p[2])), s);
            }
        }
        Self { half, cell, verts }
    }

    pub fn half(&self) -> f32 {
        self.half
    }

    pub fn cell(&self) -> f32 {
        self.cell
    }

    pub fn get(&self, p: Vec2) -> Option<Sample> {
        self.verts.get(&seam_key(p)).copied()
    }

    pub fn len(&self) -> usize {
        self.verts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.verts.is_empty()
    }
}

fn seam_key(p: Vec2) -> (i32, i32) {
    ((p.x * 4.0).round() as i32, (p.y * 4.0).round() as i32)
}

/// The far ground, mountains and all, out to the horizon.
pub struct FarGround {
    pub ground: [MeshData; 4],
}

impl FarGround {
    pub fn triangles(&self) -> usize {
        self.ground.iter().map(|m| m.indices.len() / 3).sum()
    }
}

/// The far ground round the playable ground: `near(p)` is the map's own
/// ground under it (the built ground, graded to the ways running out, or
/// the flat map's hills), and the far land adds its coast, rivers, islands
/// and ranges past the seam. `ways` are the map's, some running on out there;
/// `seam` holds the playable ground's edge. None once `halt` says stop.
pub fn far_ground(far: &FarLand, near: &(dyn Fn(Vec2) -> f32 + Sync), ways: &[ways::WayPiece], seam: &Seam, palette: &Palette, halt: &(dyn Fn() -> bool + Sync)) -> Option<FarGround> {
    let land = far.landscape();
    let colours = LandColours::for_land(land, palette);
    let fine = Fbm::<Perlin>::new(land.params.seed as u32 ^ 99).set_octaves(3);
    let coarse = Fbm::<Perlin>::new(land.params.seed as u32 ^ 91).set_octaves(3);
    let half = seam.half();
    // A hair under the map's ground at the seam (as its tiles are), half a
    // metre a cell out, so the ways out there are never covered.
    let sink = |p: Vec2| 0.08 + 0.42 * smoothstep(half, half + seam.cell(), p.x.abs().max(p.y.abs()));
    let height = |p: Vec2| land_height(far, near(p), p);
    // [r4-edge-bridges] Within a cell or so of the water the ground runs
    // through the waterline linearly in the distance to it, so the shore
    // the water sheet draws on these coarse cells follows the true shore.
    // With the banks' step (a flat bed, a flat strip a metre above the
    // water) the waterline fell at the same fraction of every cell side
    // and ran along the grid: a staircase of straight water borders past
    // the map's edge (Harvey's flag "weird straight borders on the water").
    let shore = |p: Vec2, cell: f32| -> f32 {
        let d = far.water_distance(p);
        // [r43-land] A gorge narrower than a few cells cannot be drawn out
        // here: its walls came out as a row of saw teeth across a mountain.
        // It is filled to its lower rim, more and more with the distance;
        // a valley open to one side, or a wide one, stays.
        let deep = smoothstep(5600.0, 8800.0, p.x.abs().max(p.y.abs())) * (1.0 - smoothstep(FAR_D * 0.8, FAR_D * 0.99, d));
        let h = height(p);
        let h = if deep > 0.0 {
            // (From the foot of its walls to past a bed 150 m wide.)
            let rim = [cell.max(110.0), cell.max(200.0), (cell * 1.5 + 90.0).max(320.0)]
                .iter()
                .flat_map(|r| [Vec2::X, Vec2::Y, Vec2::ONE, Vec2::new(1.0, -1.0)].map(|e| e * *r))
                .map(|o| height(p + o).min(height(p - o)))
                .fold(h, f32::max);
            h + (rim - h) * deep * smoothstep(15.0, 60.0, rim - h)
        } else {
            h
        };
        if deep > 0.0 && h > WATER_LEVEL + 20.0 {
            return h;
        }
        // Linear in the distance within a cell and a half of the water (so
        // a cell side, even across, from one side of the shore to the
        // other crosses the waterline where the shore is), eased back
        // into the ground over as far again.
        // [r43-land] Never as far as the water distance is known
        // ([`FAR_D`]): with cells of 64 m and more every place reads "by the
        // water", and the whole far land, its mountains too, was drawn down
        // to a bank a meter or two high.
        let band = (cell * 3.0).min(FAR_D * 0.95);
        let lin = band * 0.5;
        if d.abs() >= band {
            return h;
        }
        // Not on the first ring, the map's own cells, where the far ground
        // meets the map's ground (whose 8 m cells draw the shore well).
        let reach = smoothstep(half + seam.cell(), half + 5.0 * seam.cell(), p.x.abs().max(p.y.abs()));
        if reach <= 0.0 {
            return h;
        }
        // (The ground is drawn `sink` under its height: the line is drawn
        // through the water's level.)
        let line = WATER_LEVEL + sink(p) + BANK_HEIGHT * d / lin;
        let soft = line + (h - line) * smoothstep(lin, band, d.abs());
        h + (soft - h) * reach
    };
    // Each vertex's height once, then what else it needs: a normal reads its
    // four neighbors', most of which are vertices too.
    let grid = rings::grid(&rings::layout(half, seam.cell(), &GROUND_REACH), &|_, _| true);
    let stopped = AtomicBool::new(false);
    let stop = || {
        let now = stopped.load(Ordering::Relaxed) || halt();
        if now {
            stopped.store(true, Ordering::Relaxed);
        }
        now
    };
    let mut heights = rings::par_map(&grid.verts, |&(p, cell)| if stop() { 0.0 } else { shore(p, cell) });
    // [r44-bends] The cuttings the ways run out in are narrower than these
    // cells: from one vertex to the next the ground ran over the highway, and
    // it showed only in stretches. No corner of a cell a way crosses stands
    // higher than the way does there.
    for way in ways {
        let at = |t: f32| way.a.y + (way.b.y - way.a.y) * t;
        grid.along(Vec2::new(way.a.x, way.a.z), Vec2::new(way.b.x, way.b.z), way.half, |k, from, to| heights[k] = heights[k].min(at(from)).min(at(to)));
    }
    let heights = heights;
    let sample = |k: usize| -> Sample {
        let (p, cell) = grid.verts[k];
        if let Some(s) = seam.get(p) {
            return s;
        }
        let shaded = |q: Vec2| grid.at(q, cell).map_or_else(|| shore(q, cell), |i| heights[i]) - sink(q);
        let h = heights[k];
        let w = FarLand::blend(p);
        let v_fine = fine.get([p.x as f64 * 0.02, p.y as f64 * 0.02]) as f32 * 0.5 + 0.5;
        let v_far = coarse.get([p.x as f64 * 0.004, p.y as f64 * 0.004]) as f32 * 0.5 + 0.5;
        // [r25-site] A real site's cover out to its edge: no trees are
        // drawn out here, so the ground carries the forests' green.
        let d = far.colour_distance(p);
        let (wild, _) = wild_vertex(&colours, &height, p, d, SpotCover::at(land, p, 1.0), cell);
        let spot = GroundSpot { v: v_fine + (v_far - v_fine) * w, d, hot: None, wild, rock: 0.0, talus: 0.0 };
        let rgb = colours.rgb(spot, h);
        let normal = rings::normal_of(&shaded, p, cell);
        Sample { h: h - sink(p), normal, rgba: [rgb[0], rgb[1], rgb[2], 1.0] }
    };
    let all: Vec<usize> = (0..grid.verts.len()).collect();
    let samples = rings::par_map(&all, |&k| if stop() { Sample { h: 0.0, normal: [0.0, 1.0, 0.0], rgba: [1.0; 4] } } else { sample(k) });
    (!stopped.load(Ordering::Relaxed)).then(|| FarGround { ground: grid.meshes(&samples) })
}

/// The land's height at `p` out to the horizon, `near` the map's own ground
/// there. A real site's heights only repeat past its data: a range at the
/// data's edge would run on as a wall to the horizon. The ground eases down
/// to the site's low ground there instead.
pub fn land_height(far: &FarLand, near: f32, p: Vec2) -> f32 {
    let h = near + far.extra(p);
    let past = -far.landscape().site_data_edge(p);
    if past <= 0.0 {
        return h;
    }
    h + (far.landscape().base_level() - h).min(0.0) * smoothstep(0.0, PAST_DATA, past)
}

/// How far past a real site's data its ground comes down to the low, meters.
const PAST_DATA: f32 = 2500.0;

/// The far water: the sea and rivers past the fine sheet out to the
/// horizon, in rings, deep-coloured (sea ice along an Arctic shore).
pub fn far_water(far: &FarLand, palette: &Palette) -> [MeshData; 4] {
    let land = far.landscape();
    if land.is_flat() {
        return Default::default();
    }
    let look = climate::look(land.params.climate);
    let (shallow, deep) = look.water.unwrap_or((mix(mul(palette.water, 0.45), [0.2, 0.3, 0.28], 0.4), mul(palette.water, 0.22)));
    // The sea ice as the fine sheet draws it (`terrain::build_water`).
    let crack = Fbm::<Perlin>::new(land.params.seed as u32 ^ 0x1CE).set_octaves(3);
    let sample = |p: Vec2, _cell: f32| -> Sample {
        let d = far.water_distance(p);
        let t = ((-d) / 25.0).clamp(0.0, 1.0);
        let reach = look.sea_ice * (0.5 + 0.9 * (crack.get([p.x as f64 * 0.004, p.y as f64 * 0.004]) as f32 * 0.5 + 0.5));
        let (rgb, a) = match look.ice {
            // [r4-edge-bridges] The sea's ice only: rivers keep running.
            Some(ice) if d < 0.0 && d > -reach && far.is_sea(p) => {
                let v = crack.get([p.x as f64 * 0.03, p.y as f64 * 0.03]) as f32;
                (mul(ice, 0.85 + 0.3 * v.abs() + 0.15 * (1.0 - t)), 0.97)
            }
            _ => (mix(shallow, deep, t), 0.86),
        };
        Sample { h: WATER_LEVEL, normal: [0.0, 1.0, 0.0], rgba: [rgb[0], rgb[1], rgb[2], a] }
    };
    // A cell with water at a corner, its middle or within half a cell of
    // them: the banks hide the sheet's edge under the land.
    let keep = |c: Vec2, cell: f32| {
        let k = cell * 0.5;
        [Vec2::ZERO, Vec2::new(-k, -k), Vec2::new(k, -k), Vec2::new(-k, k), Vec2::new(k, k)].iter().any(|o| far.water_distance(c + *o) < k)
    };
    rings::build(&water_rings(land.land_half()), &sample, &keep)
}

#[cfg(test)]
mod tests;
