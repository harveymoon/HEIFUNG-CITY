//! The ground: a flat basin for the city with procedural hills around it, and
//! a scatter pass that puts ground tufts on the open ground (r37-wild: the trees,
//! bushes and rocks are `forest` and `rocks`).

use crate::buildings::parts::{mix, mul, ngon, rgba};
use crate::climate::{self, Flora};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use glam::{Vec2, Vec3};
use nd_sim::rng_for;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};
use rand::Rng;
use nd_sim::landscape::{WaterKind, BANK_HEIGHT, LAND_HALF, WATER_LEVEL};
use nd_sim::ports::PortKind;
use nd_sim::ShipKind;
use nd_sim::{PowerPlantKind, World};

pub mod boats;
/// [r43-surf] Where the beaches, the surf and the hard edges are.
pub mod coast;
mod docks;
mod earthworks;
pub mod forest;
/// [r42-look] The forest floor: litter and undergrowth under dense woods.
pub mod undergrowth;
pub mod rocks;
/// [r43-land] Ridges and gullies cut by water.
pub mod relief;
/// [r43-land] What open country is made of.
pub mod wild_ground;
mod heightfield;
mod junction_look;
mod parapets;
mod retaining;
/// [r43-surf] Boulders, driftwood and dune grass.
pub mod shore_props;
mod water;
mod way_edges;
mod works;

pub use docks::*;
pub use earthworks::*;
pub use heightfield::*;
pub use junction_look::*;
pub use parapets::Floors;
pub(crate) use parapets::{unbroken, STREET};
pub use retaining::*;
pub use water::*;
pub use works::*;

#[derive(Clone, Debug)]
pub struct TerrainConfig {
    pub seed: u32,
    /// Half-size of the terrain mesh in metres.
    pub half_size: f32,
    pub cell: f32,
    /// Radius of the flat basin the city sits in.
    pub basin_radius: f32,
    pub hill_height: f32,
    /// Ways running out through the hills (the highway, the trunk line,
    /// roads off the map): ends and half width. The flat map's roads lie at
    /// height zero, so the hills are levelled along them.
    pub corridors: Vec<(Vec2, Vec2, f32)>,
}

impl Default for TerrainConfig {
    fn default() -> Self {
        Self { seed: 7, half_size: 1800.0, cell: 12.0, basin_radius: 1000.0, hill_height: 160.0, corridors: Vec::new() }
    }
}

pub fn terrain_height(cfg: &TerrainConfig, noise: &Fbm<Perlin>, x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    if r <= cfg.basin_radius {
        return 0.0;
    }
    let t = ((r - cfg.basin_radius) / (cfg.half_size - cfg.basin_radius).max(1e-3)).clamp(0.0, 1.0);
    let ramp = t * t * (3.0 - 2.0 * t);
    let n = noise.get([x as f64 * 0.0025, z as f64 * 0.0025]) as f32 * 0.5 + 0.5;
    let mut level = 1.0f32;
    let p = Vec2::new(x, z);
    for &(a, b, hw) in &cfg.corridors {
        let core = hw + 40.0;
        let reach = core + 160.0;
        if x < a.x.min(b.x) - reach || x > a.x.max(b.x) + reach || z < a.y.min(b.y) - reach || z > a.y.max(b.y) + reach {
            continue;
        }
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
        let d = (a + ab * t).distance(p);
        let k = ((d - core) / (reach - core)).clamp(0.0, 1.0);
        level = level.min(k * k * (3.0 - 2.0 * k));
    }
    ramp * cfg.hill_height * (0.4 + 0.6 * n) * level
}

/// The flat map's ground height anywhere, the hills beyond the drawn
/// square included (they keep their full height out there).
pub fn flat_height(cfg: &TerrainConfig) -> impl Fn(Vec2) -> f32 + '_ {
    let noise = height_noise(cfg);
    move |p: Vec2| terrain_height(cfg, &noise, p.x, p.y)
}

/// The noise the hills are built from, so other passes can sample the same height.
fn height_noise(cfg: &TerrainConfig) -> Fbm<Perlin> {
    Fbm::<Perlin>::new(cfg.seed).set_octaves(4)
}

/// Rocks, scrub, tufts of dead grass and the odd dry tree over the open
/// ground outside the city. A jittered grid is thinned by low-frequency
/// noise so the growth clusters in some washes and leaves other ground bare;
/// `clear(p)`, supplied by the caller, rejects anything near a road or on
/// zoned land. Capped at a few thousand small pieces.
///
/// Every cell draws from its own RNG seeded by its grid position, so a new
/// road that clears one cell leaves every rock downstream exactly where it
/// was instead of re-rolling the whole field.
/// The scatter's grid cells that grow something, each with its own stream
/// already past the draws that placed it: every cell that passes its own
/// chance and `clear`, then the `cap` with the lowest hash of the cell. So
/// clearing a cell (a road through it) changes that cell and at most lets
/// one other in at the cap, instead of shifting where a running count ran
/// out (review §1.5).
fn scatter_cells(cfg: &TerrainConfig, seed: u64, growth: f32, clear: &dyn Fn(Vec2) -> bool) -> Vec<(i32, i32)> {
    const CAP: usize = 3500;
    let cap = (CAP as f32 * growth) as usize;
    let density = Fbm::<Perlin>::new(cfg.seed.wrapping_add(7)).set_octaves(2);
    let n = ((cfg.half_size * 2.0 - 40.0) / SCATTER_STEP) as i32;
    let mut cells: Vec<(u64, i32, i32)> = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let mut rng = scatter_rng(seed, i, j);
            let p = scatter_spot(cfg, &mut rng, i, j);
            let d = density.get([p.x as f64 * 0.004, p.y as f64 * 0.004]) as f32 * 0.5 + 0.5;
            let chance = ((d - 0.35) * 0.45).clamp(0.0, 0.4) * growth;
            if !rng.random_bool(chance as f64) || !clear(p) {
                continue;
            }
            cells.push((rng_for(seed ^ 0x5CA7, ((i as u64) << 20) | j as u64).random::<u64>(), i, j));
        }
    }
    if cells.len() > cap {
        cells.sort_unstable();
        cells.truncate(cap);
        cells.sort_unstable_by_key(|c| (c.2, c.1));
    }
    cells.into_iter().map(|(_, i, j)| (i, j)).collect()
}

const SCATTER_STEP: f32 = 18.0;

/// [r19-wild] The old scatter's pieces and how many of them are trees, over
/// all-clear land (the forest survey's "before").
#[cfg(test)]
pub(crate) fn scatter_cells_for_survey(cfg: &TerrainConfig, seed: u64, growth: f32) -> (usize, usize) {
    let cells = scatter_cells(cfg, seed, growth, &|_| true);
    let mut trees = 0;
    for &(i, j) in &cells {
        let mut rng = scatter_rng(seed, i, j);
        let _ = scatter_spot(cfg, &mut rng, i, j);
        let _: u64 = rng.random();
        let kind = rng.random_range(0..10);
        // The tree picks of `scatter_nature` per flora (Dry 8, Leafy 5..=8, Palms 3..=7, Conifers 0..=4 and 7, Moss 8).
        let g = (growth * 10.0).round() as i32;
        let tree = match g {
            15 => (5..=8).contains(&kind),
            18 => (3..=7).contains(&kind),
            11 => kind <= 4 || kind == 7,
            _ => kind == 8,
        };
        trees += tree as usize;
    }
    (cells.len(), trees)
}

fn scatter_rng(seed: u64, i: i32, j: i32) -> nd_sim::SimRng {
    rng_for(seed, 41 + ((i as u64) << 20 | j as u64) * 0x9E37)
}

/// A cell's jittered spot, drawn first from its stream.
fn scatter_spot(cfg: &TerrainConfig, rng: &mut impl Rng, i: i32, j: i32) -> Vec2 {
    let x = -cfg.half_size + 20.0 + (i as f32 + 0.5 + rng.random_range(-0.45..0.45)) * SCATTER_STEP;
    let z = -cfg.half_size + 20.0 + (j as f32 + 0.5 + rng.random_range(-0.45..0.45)) * SCATTER_STEP;
    Vec2::new(x, z)
}

/// [r37-wild] (item 33) The open land's ground tufts: a patch of grass,
/// moss or dry growth at each scatter cell the caller's `clear` lets grow.
/// Only tufts: the trees and bushes of the open land are the forest
/// field's (`terrain::forest`) and its boulders `terrain::rocks`'. The
/// scatter drew lone trees, scrub and rocks too, over land those passes
/// already cover, so they stacked (and felled or burnt ground kept its
/// scatter trees).
pub fn scatter_nature(cfg: &TerrainConfig, palette: &Palette, seed: u64, clear: &dyn Fn(Vec2) -> bool) -> Geometry {
    let mut g = Geometry::default();
    let heights = height_noise(cfg);
    let dry = palette.foliage_dry;
    let leaf = palette.foliage;
    // [climate] Lusher climates grow more.
    let growth = palette.flora.growth();
    for (i, j) in scatter_cells(cfg, seed, growth, clear) {
        let mut rng = scatter_rng(seed, i, j);
        let p = scatter_spot(cfg, &mut rng, i, j);
        // The chance draw `scatter_cells` made, then the piece's kind (no
        // longer read: kept so the sizes and tints stay the cells' own).
        let _: u64 = rng.random();
        let _kind = rng.random_range(0..10);
        let size: f32 = rng.random();
        let tint: f32 = rng.random();
        // Sunk a little so nothing floats where the mesh cuts a corner.
        let y = terrain_height(cfg, &heights, p.x, p.y) - 0.1;
        let (c, r) = match palette.flora {
            Flora::Dry => (mul(dry, 0.9), 0.8 + size * 1.2),
            Flora::Leafy => (mul(leaf, 0.8 + tint * 0.3), 1.0 + size * 1.6),
            Flora::Palms => (mul(leaf, 0.9 + tint * 0.3), 1.2 + size * 1.8),
            Flora::Conifers => (mul(leaf, 0.75 + tint * 0.2), 0.8 + size * 1.0),
            Flora::Moss => (mul(mix(leaf, dry, tint * 0.4), 0.8 + tint * 0.4), 1.4 + size * 2.4),
        };
        g.part(Surface::Lawn).ground_polygon(&ngon(p.x, p.y, r, 6, tint * std::f32::consts::TAU), y + 0.12, rgba(c));
    }
    g
}

/// Raise every vertex of `geo` by one height (a building on its pad).
pub fn raise_geometry(geo: &mut Geometry, dy: f32) {
    if dy == 0.0 {
        return;
    }
    for (_, part) in geo.meshes_mut() {
        for p in part.positions.iter_mut() {
            p[1] += dy;
        }
    }
    move_places(geo, |_| dy);
}

/// All that `geo` keeps beside its meshes up by `up` where it stands.
/// ([r46-estates] Lamps too: left at the building's own zero, the light of
/// every lamp post on a lot came from under the ground.)
pub fn move_places(geo: &mut Geometry, up: impl Fn(Vec2) -> f32) {
    let raise = |p: &mut Vec3| p.y += up(Vec2::new(p.x, p.z));
    geo.pads.iter_mut().chain(geo.lamps.iter_mut()).for_each(raise);
    for rig in geo.cranes.iter_mut() {
        let dy = up(rig.pos);
        raise_geometry(&mut rig.head, dy);
        // [r34-builders] Its sizes for the pick and the cab's glass.
        rig.mast_top += dy;
        rig.cab.y += dy;
    }
    geo.box_slots.iter_mut().for_each(|s| raise(&mut s.at));
    geo.parked.iter_mut().for_each(|c| raise(&mut c.at));
    geo.bikes.iter_mut().for_each(|b| raise(&mut b.at));
    geo.trees.iter_mut().for_each(|t| raise(&mut t.at));
    geo.domes.iter_mut().for_each(|d| raise(&mut d.at));
    geo.people.iter_mut().map(|s| &mut s.at).chain(geo.footholds.iter_mut()).for_each(raise);
    for rig in geo.games.iter_mut() {
        // (A pitch is level.)
        let middle = rig.pitch.parts.iter().find_map(|m| m.positions.first()).map_or(Vec2::ZERO, |p| Vec2::new(p[0], p[2]));
        raise_geometry(&mut rig.pitch, up(middle));
        rig.stands.iter_mut().chain(rig.players.iter_mut()).chain(rig.outside.iter_mut()).for_each(|s| raise(&mut s.at));
        rig.slots.iter_mut().for_each(|s| raise(&mut s.0));
    }
}
