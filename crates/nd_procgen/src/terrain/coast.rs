//! [r43-surf] The drawn coast: how far every point is from the waterline as
//! drawn, how wide the beach is there, how open the water is to the swell of
//! the sea, and how near a hard edge (a dock, a quay, a jetty) stands.
//!
//! One map per landscape, on a 10 m grid over the fine water sheet. The
//! ground mesh takes the beach's slope and the sea floor from it
//! ([`Coast::floor`]), the renderer hands it to the water's and the ground's
//! shaders as a texture (`nd_app` `render/coast_look.rs`), and the shore's
//! props and bathers are set by it, so all of them agree on where the sand
//! ends and where a wave may break.
//!
//! Drawn detail only. The simulation's shoreline (`Landscape::water_distance`
//! = 0), its lots and its ground stay where they are: the sand is laid
//! *outside* that line, sloping from the bank down into the water over
//! [`CoastSpot::reach`] meters, so no lot, street or building ever stands on
//! a beach that was not there before.
//!
//! Where waves come from: a point's *surf* (0..1) is how much of the horizon
//! around it lies open over kilometers of sea ([`FETCH_NEAR`],
//! [`FETCH_FAR`]). A straight open coast sees half of it; the middle of a
//! harbor a kilometer wide only a sliver up and down the channel; a river, a
//! canal, a lake or a frozen sea none.

use super::*;
use crate::hash::hash2_salted;
use nd_sim::geom::{project_on_segment, smoothstep};
use nd_sim::zoning::LandUse;
use nd_sim::Landscape;
use std::sync::{Arc, Mutex};

/// The map's grid step, meters (the water sheet's).
pub const COAST_CELL: f32 = 10.0;
/// Open water shorter than this raises no swell; as long as this, all of it.
pub const FETCH_NEAR: f32 = 3000.0;
pub const FETCH_FAR: f32 = 7000.0;
/// The share of the horizon open to the sea at which surf begins, and at
/// which a coast has all of it.
const OPEN_FROM: f32 = 0.22;
const OPEN_FULL: f32 = 0.38;
/// How wide the drawn sand is, from the bank to the waterline: on a rocky
/// and on a sandy stretch, of calm water and of an open coast.
pub const CALM_REACH: [f32; 2] = [2.5, 6.0];
pub const OPEN_REACH: [f32; 2] = [5.0, 19.0];
/// The sea floor's shape: depth = min([`BEACH_SLOPE`] s, [`SHELF`] s^(2/3))
/// at s meters out (the equilibrium beach of Bruun and Dean, medium sand).
pub const BEACH_SLOPE: f32 = 0.085;
pub const SHELF: f32 = 0.2;
/// How far inside the shoreline the bank is filled up to its height, meters
/// (the simulation's ground is a coarse grid that dips early).
pub const BANK_FILL: f32 = 12.0;
/// How near a cut run of shore the sand is gone, and how far off it is as
/// wide as ever, meters (from the run, the sand itself lying up to 6 m out).
const CUT_TAPER: [f32; 2] = [8.0, 28.0];
/// As far as a hard edge matters, meters.
pub const HARD_REACH: f32 = 60.0;

/// The coast at a point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoastSpot {
    /// Signed distance to the simulation's waterline (negative in water).
    pub d: f32,
    /// Meters of sand drawn outside it (0: no beach, a river's or a dock's
    /// bank). The waterline as drawn is at `d = -reach`.
    pub reach: f32,
    /// How open to the swell, 0 (harbor, river, lake) to 1 (open coast).
    pub surf: f32,
    /// Meters to the nearest hard edge, up to [`HARD_REACH`].
    pub hard: f32,
}

impl CoastSpot {
    /// Meters from the drawn waterline: up the sand positive, out to sea
    /// negative.
    pub fn up(&self) -> f32 {
        self.d + self.reach
    }

    /// Is this a beach on the open coast: sand wide enough to stand for the
    /// shore, where calm water keeps its earth bank or quay wall
    /// (`water_edge`).
    pub fn beach(&self) -> bool {
        self.surf > 0.3 && self.sandy()
    }

    /// Is there sand enough to be the shore itself?
    pub fn sandy(&self) -> bool {
        self.reach > 3.0
    }

    /// How sandy the shore is, 0 (rock) to 1 (sand).
    pub fn sand(&self) -> f32 {
        let lo = CALM_REACH[0] + (OPEN_REACH[0] - CALM_REACH[0]) * self.surf;
        let hi = CALM_REACH[1] + (OPEN_REACH[1] - CALM_REACH[1]) * self.surf;
        ((self.reach - lo) / (hi - lo)).clamp(0.0, 1.0)
    }
}

/// [r44-ground] What the map alone says of a coast, kept between calls: the
/// coast with nothing built, and its shore in pieces
/// (`water_edge::shore_lines`).
pub(crate) struct Map {
    coast: Coast,
    pub(crate) shore: Vec<Vec<crate::water_edge::ShorePiece>>,
}

/// The coast of one landscape. The distances and the openness depend on the
/// map alone; the beach's width gives way to what is built on the water.
#[derive(Clone)]
pub struct Coast {
    half: f32,
    n: usize,
    d: Vec<f32>,
    surf: Vec<f32>,
    /// The width of the sand with nothing built.
    wild: Vec<f32>,
    reach: Vec<f32>,
    /// The same before it narrows beside a cut run of shore, whose bank is
    /// filled up as behind the sand.
    laid: Vec<f32>,
    hard: Vec<f32>,
}

/// What stands in or on the water with an edge a wave slaps against: each a
/// line and how far out from it the edge is.
fn hard_edges(world: &World) -> Vec<(Vec2, Vec2, f32)> {
    let mut out = afloat(world);
    for l in world.lots.values().filter(|l| l.land_use == LandUse::Industrial && l.shore.is_waterfront()) {
        for k in 0..l.polygon.len() {
            out.push((l.polygon[k], l.polygon[(k + 1) % l.polygon.len()], 0.0));
        }
    }
    out
}

/// Those of them that are no lots: docks, jetties and boats' landings.
fn afloat(world: &World) -> Vec<(Vec2, Vec2, f32)> {
    let mut out = Vec::new();
    for p in world.ports.ports.values() {
        let foot = p.footprint();
        for k in 0..foot.len() {
            out.push((foot[k], foot[(k + 1) % foot.len()], 0.0));
        }
        out.push((p.pier[0], p.pier[1], 3.0));
        out.push((p.pier[1], p.berth, 3.0));
    }
    for (_, j) in &world.shore.jetties {
        out.push((j.root, j.tip, 1.5));
        out.push((j.tip, j.berth, 1.5));
    }
    for [a, z] in world.boats.boats.values().filter_map(|b| b.jetty) {
        out.push((a, z, 3.0));
    }
    out
}

/// The public beaches: middle and radius.
fn public_beaches(world: &World) -> Vec<(Vec2, f32)> {
    world.lots.values().filter(|l| l.shore.beach).map(|l| (l.center, l.polygon.iter().map(|p| p.distance(l.center)).fold(0.0f32, f32::max))).collect()
}

/// What of the city the coast is drawn from, as one number: the ground by
/// the water is drawn again when it changes.
pub fn built_key(world: &World) -> u64 {
    let beaches = public_beaches(world).into_iter().flat_map(|(c, r)| [c.x, c.y, r]);
    key(hard_edges(world).into_iter().flat_map(edge_numbers).chain(beaches))
}

/// The part of [`built_key`] that no version of the world's covers, cheap
/// enough for every frame; the rest goes with the lots' version.
pub fn afloat_key(world: &World) -> u64 {
    key(afloat(world).into_iter().flat_map(edge_numbers))
}

fn edge_numbers((a, b, r): (Vec2, Vec2, f32)) -> [f32; 5] {
    [a.x, a.y, b.x, b.y, r]
}

fn key(of: impl Iterator<Item = f32>) -> u64 {
    of.fold(0, |h, v| hash2_salted(h, v.to_bits() as u64, 0xC0A57))
}

/// The width of the sand where it would be `wild` wide with nothing built,
/// `beach` meters outside a public beach's radius (it is sand whatever the
/// shore was) and `hard` meters from a hard edge (it gives way).
fn built_reach(wild: f32, surf: f32, beach: f32, hard: f32) -> f32 {
    if wild <= 0.0 {
        return 0.0;
    }
    let sandy = CALM_REACH[1] + (OPEN_REACH[1] * 0.8 - CALM_REACH[1]) * surf;
    let t = 1.0 - smoothstep(5.0, 50.0, beach);
    (wild + (sandy - wild).max(0.0) * t) * smoothstep(8.0, 42.0, hard)
}

/// A smooth patchwork in 0..1, `scale` meters a patch.
fn patches(seed: u64, p: Vec2, scale: f32, salt: u64) -> f32 {
    let q = p / scale;
    let (i, j) = (q.x.floor(), q.y.floor());
    let h = |a: f32, b: f32| (hash2_salted(((a as i32 as u32 as u64) << 32) | b as i32 as u32 as u64, seed, salt) >> 40) as f32 / (1u64 << 24) as f32;
    let (u, v) = (smoothstep(0.0, 1.0, q.x - i), smoothstep(0.0, 1.0, q.y - j));
    let top = h(i, j) * (1.0 - u) + h(i + 1.0, j) * u;
    let bot = h(i, j + 1.0) * (1.0 - u) + h(i + 1.0, j + 1.0) * u;
    top * (1.0 - v) + bot * v
}

/// A square grid of numbers read between its points, held at its edges.
struct Field {
    half: f32,
    cell: f32,
    n: usize,
    v: Vec<f32>,
}

impl Field {
    fn new(half: f32, cell: f32, f: impl Fn(Vec2) -> f32 + Sync) -> Self {
        let n = (half * 2.0 / cell).ceil() as usize + 1;
        let v = super::heightfield::by_rows(n, |i, j| f(Vec2::new(-half + i as f32 * cell, -half + j as f32 * cell)));
        Self { half, cell, n, v }
    }

    fn at(&self, p: Vec2) -> f32 {
        bilinear(&self.v, self.n, self.half, self.cell, p)
    }
}

fn bilinear(v: &[f32], n: usize, half: f32, cell: f32, p: Vec2) -> f32 {
    let q = ((p + Vec2::splat(half)) / cell).clamp(Vec2::ZERO, Vec2::splat((n - 1) as f32 - 1e-3));
    let (i, j) = (q.x as usize, q.y as usize);
    let (u, w) = (q.x - i as f32, q.y - j as f32);
    let k = j * n + i;
    (v[k] * (1.0 - u) + v[k + 1] * u) * (1.0 - w) + (v[k + n] * (1.0 - u) + v[k + n + 1] * u) * w
}

impl Coast {
    /// The coast as `world` stands now (the map's part kept between calls;
    /// a redraw of the ground asks its probe, which keeps it).
    pub fn of(world: &World) -> Coast {
        crate::lot_ground::TerrainProbe::new(world).into_coast()
    }

    /// The coast before the shore is cut: what says where it may be
    /// (`water_edge::cut_pieces`).
    pub(crate) fn uncut(world: &World) -> Coast {
        let mut c = Self::map_of(world).coast.clone();
        c.update(world);
        c
    }

    /// [r44-ground] This coast with the shore `cut` out of it for banks and
    /// walls: the sand narrows to nothing over the last [`CUT_TAPER`] meters
    /// before a cut run, whose water starts at the simulation's own line.
    /// The two met in a square notch as deep as the sand was wide.
    pub(crate) fn beside_cuts(&self, cut: &[crate::water_edge::ShorePiece]) -> Coast {
        let mut c = self.clone();
        if c.n == 0 {
            return c;
        }
        let mut far = vec![f32::MAX; c.n * c.n];
        let [from, to] = CUT_TAPER;
        for pc in cut {
            c.near(pc.a, pc.b, to, |k, d| far[k] = far[k].min(d));
        }
        for (r, d) in c.reach.iter_mut().zip(far).filter(|(_, d)| *d < to) {
            *r *= smoothstep(from, to, d);
        }
        c
    }

    /// The coast of `world` at one point: what [`Coast::of`] says there, for
    /// a building's own few questions, with only the map around it looked at.
    pub fn spot(world: &World, p: Vec2) -> Option<CoastSpot> {
        let map = Self::map_of(world);
        let (edges, beaches) = (hard_edges(world), public_beaches(world));
        // (reach, hard) at a grid point, as `update` has them.
        let uncut = |q: Vec2| {
            let s = map.coast.at(q).unwrap_or_default();
            let hard = edges.iter().map(|&(a, b, r)| (project_on_segment(q, a, b).1.distance(q) - r).max(0.0)).fold(HARD_REACH, f32::min);
            let beach = beaches.iter().map(|(c, r)| c.distance(q) - r).fold(f32::MAX, f32::min);
            [built_reach(s.reach, s.surf, beach, hard), hard]
        };
        let s = map.coast.between(p, &uncut)?;
        if s.reach <= 0.0 {
            return Some(s);
        }
        // [r44-ground] And narrowed beside the cut shore (`beside_cuts`).
        let [from, to] = CUT_TAPER;
        let cut = crate::water_edge::cut_near(world, p, to + COAST_CELL * std::f32::consts::SQRT_2, &|q| map.coast.between(q, &uncut));
        map.coast.between(p, &|q| {
            let d = cut.iter().map(|pc| project_on_segment(q, pc.a, pc.b).1.distance(q)).fold(f32::MAX, f32::min);
            let [reach, hard] = uncut(q);
            [reach * smoothstep(from, to, d), hard]
        })
    }

    /// The coast at `p` with the sand's width and the nearest hard edge read
    /// between what `of` says of the four grid points around it.
    fn between(&self, p: Vec2, of: &dyn Fn(Vec2) -> [f32; 2]) -> Option<CoastSpot> {
        let s = self.at(p)?;
        let o = ((p + Vec2::splat(self.half)) / COAST_CELL).floor() * COAST_CELL - Vec2::splat(self.half);
        let v = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|c| of(o + c * COAST_CELL));
        let read = |k: usize| bilinear(&v.map(|v| v[k]), 2, 0.0, COAST_CELL, p - o);
        Some(CoastSpot { reach: read(0), hard: read(1), ..s })
    }

    /// The part that depends on the map alone, worked out once per landscape.
    pub(crate) fn map_of(world: &World) -> Arc<Map> {
        let land: &Landscape = &world.landscape;
        static KEPT: Mutex<Vec<((u64, u32, u64), Arc<Map>)>> = Mutex::new(Vec::new());
        let key = (world.landscape.version(), land.land_half().to_bits(), land.params.seed);
        if let Some((_, c)) = KEPT.lock().expect("coast maps").iter().find(|(k, _)| *k == key) {
            return c.clone();
        }
        let c = Arc::new(Map { coast: Self::new(land), shore: crate::water_edge::shore_lines(land) });
        let mut kept = KEPT.lock().expect("coast maps");
        if kept.len() >= 4 {
            kept.remove(0);
        }
        kept.push((key, c.clone()));
        c
    }

    fn new(land: &Landscape) -> Coast {
        let half = land.land_half() + 400.0;
        let n = (half * 2.0 / COAST_CELL).round() as usize + 1;
        if land.is_flat() {
            return Coast { half, n: 0, d: Vec::new(), surf: Vec::new(), wild: Vec::new(), reach: Vec::new(), laid: Vec::new(), hard: Vec::new() };
        }
        let far = crate::horizon::FarLand::new(land);
        let edge = land.land_half();
        let inside = |p: Vec2| p.x.abs() <= edge && p.y.abs() <= edge;
        let dist = |p: Vec2| if inside(p) { land.water_distance(p) } else { far.water_distance(p) };
        let sea = |p: Vec2| if inside(p) { land.in_sea(p) } else { far.is_sea(p) };
        let mut d = super::heightfield::by_rows(n, |i, j| dist(Vec2::new(-half + i as f32 * COAST_CELL, -half + j as f32 * COAST_CELL)));
        even_out(&mut d, n);
        // Which water is the sea, a cell or so soft at a river's mouth and
        // carried up the beach.
        let salt = Field::new(half, 40.0, |p| {
            let near = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|o| p + o * 25.0);
            let wet = near.iter().filter(|q| dist(**q) < 0.0).count();
            if wet == 0 { -1.0 } else { near.iter().filter(|q| sea(**q)).count() as f32 / wet as f32 }
        });
        // How much of the horizon is open, by marching out over the water.
        let look = climate::look(land.params.climate);
        let open = if look.sea_ice <= 0.0 && salt.v.iter().any(|v| *v > 0.5) {
            let reach = Field::new(half + FETCH_FAR, 60.0, |p| dist(p));
            Field::new(half, 40.0, |p| {
                if dist(p) >= 0.0 {
                    return -1.0;
                }
                openness(p, &|q| reach.at(q))
            })
        } else {
            Field { half, cell: 40.0, n: (half * 2.0 / 40.0).ceil() as usize + 1, v: vec![0.0; ((half * 2.0 / 40.0).ceil() as usize + 1).pow(2)] }
        };
        let (salt, open) = (carried_ashore(salt), carried_ashore(open));
        let surf: Vec<f32> = grid(n, half).map(|p| (open.at(p) * smoothstep(0.5, 0.95, salt.at(p))).clamp(0.0, 1.0)).collect();
        let seed = land.params.seed;
        let wild: Vec<f32> = grid(n, half)
            .zip(&surf)
            .map(|(p, &s)| {
                // Coves of sand between rocky stretches, a few hundred meters
                // each, their edges and their width uneven.
                let k = patches(seed, p, 210.0, 0x5A_4D) * 0.75 + patches(seed, p, 70.0, 0x5A_4E) * 0.25;
                let k = smoothstep(0.34, 0.6, k);
                let calm = CALM_REACH[0] + (CALM_REACH[1] - CALM_REACH[0]) * k;
                let wide = OPEN_REACH[0] + (OPEN_REACH[1] - OPEN_REACH[0]) * k * (0.72 + 0.28 * patches(seed, p, 95.0, 0x5A_4F));
                (calm + (wide - calm) * s) * smoothstep(0.35, 0.9, salt.at(p))
            })
            .collect();
        Coast { half, n, d, surf, reach: wild.clone(), laid: wild.clone(), hard: vec![HARD_REACH; n * n], wild }
    }

    /// Read what is built on the water again: the sand gives way to docks,
    /// quays and jetties, and a public beach is sand whatever the shore was.
    /// Says whether anything moved.
    pub fn update(&mut self, world: &World) -> bool {
        if self.n == 0 {
            return false;
        }
        let mut hard = vec![HARD_REACH; self.n * self.n];
        for (a, b, r) in hard_edges(world) {
            self.near(a, b, HARD_REACH + r, |k, d| hard[k] = hard[k].min((d - r).max(0.0)));
        }
        let mut beach = vec![f32::MAX; self.n * self.n];
        for (c, r) in public_beaches(world) {
            self.near(c, c, r + 50.0, |k, d| beach[k] = beach[k].min(d - r));
        }
        let reach: Vec<f32> = (0..self.n * self.n).map(|k| built_reach(self.wild[k], self.surf[k], beach[k], hard[k])).collect();
        let moved = hard != self.hard || reach != self.reach;
        self.hard = hard;
        self.laid = reach.clone();
        self.reach = reach;
        moved
    }

    /// [r44-ground] Is `other` (of the same map) the same coast: neither
    /// built on nor given a beach anywhere since.
    pub fn same_as(&self, other: &Coast) -> bool {
        self.hard == other.hard && self.reach == other.reach && self.laid == other.laid
    }

    /// `f(index, distance)` for every grid point within `r` of a segment.
    fn near(&self, a: Vec2, b: Vec2, r: f32, mut f: impl FnMut(usize, f32)) {
        let at = |v: f32| ((v + self.half) / COAST_CELL).clamp(0.0, (self.n - 1) as f32);
        let (lo, hi) = (a.min(b) - Vec2::splat(r), a.max(b) + Vec2::splat(r));
        for j in at(lo.y).ceil() as usize..=at(hi.y).floor() as usize {
            for i in at(lo.x).ceil() as usize..=at(hi.x).floor() as usize {
                let p = Vec2::new(-self.half + i as f32 * COAST_CELL, -self.half + j as f32 * COAST_CELL);
                let d = project_on_segment(p, a, b).1.distance(p);
                if d <= r {
                    f(j * self.n + i, d);
                }
            }
        }
    }

    /// The coast at `p` (`None` on the flat map and past the fine water).
    pub fn at(&self, p: Vec2) -> Option<CoastSpot> {
        if self.n == 0 || p.x.abs() > self.half || p.y.abs() > self.half {
            return None;
        }
        let read = |v: &[f32]| bilinear(v, self.n, self.half, COAST_CELL, p);
        Some(CoastSpot { d: read(&self.d), reach: read(&self.reach), surf: read(&self.surf), hard: read(&self.hard) })
    }

    /// The height of the sand or the sea floor at `p`, where the drawn beach
    /// lies outside the simulation's waterline, and the bank it starts from:
    /// the ground there is raised to it, never lowered.
    pub fn floor(&self, p: Vec2) -> Option<f32> {
        let s = self.at(p)?;
        let sand = if s.d < 0.0 { s.reach } else { bilinear(&self.laid, self.n, self.half, COAST_CELL, p) };
        if sand <= 0.5 || s.d > BANK_FILL {
            return None;
        }
        // Just inside the shoreline the simulation's coarse ground already
        // dips to the sea bed: filled to the bank, or a ditch of water lay
        // between the grass and the sand.
        Some(if s.d < 0.0 { floor_height(&s) } else { WATER_LEVEL + BANK_HEIGHT * (1.0 - smoothstep(0.5 * BANK_FILL, BANK_FILL, s.d)) })
    }

    /// Side of the grid, and half the side of the square it covers, meters.
    pub fn size(&self) -> (usize, f32) {
        (self.n, self.half)
    }

    /// The map row by row for the shaders: distance to the simulation's
    /// waterline, width of the sand, openness to the swell, distance to a
    /// hard edge.
    pub fn texels(&self) -> impl Iterator<Item = [f32; 4]> + '_ {
        (0..self.n * self.n).map(|k| [self.d[k], self.reach[k], self.surf[k], self.hard[k]])
    }
}

/// The height of the beach and of the shelf in front of it at a spot in the
/// (simulation's) water.
pub fn floor_height(s: &CoastSpot) -> f32 {
    let up = s.up();
    if up >= 0.0 {
        return WATER_LEVEL + BANK_HEIGHT * (up / s.reach.max(0.1)).min(1.0);
    }
    // A narrow beach falls away faster.
    let out = -up * (14.0 / s.reach.max(1.0)).max(1.0);
    WATER_LEVEL - (BEACH_SLOPE * out).min(SHELF * out.powf(2.0 / 3.0))
}

/// Distances out over the water with no jumps: the simulation's own is only
/// exact near the shore, and stepped by tens of meters about a hundred out
/// (a hard edge in the color of the sea). Nowhere further from the shore than
/// a neighbor by more than the way between them.
fn even_out(d: &mut [f32], n: usize) {
    let near = |d: &[f32], k: usize, i: usize, j: usize, s: i32| {
        let mut out = -d[k];
        for (a, b, w) in [(-1, 0, 1.0f32), (0, -1, 1.0), (-1, -1, 1.4142), (1, -1, 1.4142)] {
            let (x, y) = (i as i32 + a * s, j as i32 + b * s);
            if x >= 0 && y >= 0 && x < n as i32 && y < n as i32 {
                out = out.min((-d[y as usize * n + x as usize]).max(0.0) + w * COAST_CELL);
            }
        }
        -out
    };
    for k in (0..n * n).chain((0..n * n).rev().map(|k| k + n * n)) {
        let (k, s) = if k < n * n { (k, 1) } else { (k - n * n, -1) };
        if d[k] < 0.0 {
            d[k] = near(d, k, k % n, k / n, s);
        }
    }
}

/// How open the water at `p` is to the swell, 0..1: the share of the horizon
/// with kilometers of sea before the next land (`dist`: signed distance to
/// the water, negative in it).
fn openness(p: Vec2, dist: &dyn Fn(Vec2) -> f32) -> f32 {
    const WAYS: usize = 32;
    let mut sum = 0.0;
    for k in 0..WAYS {
        let dir = Vec2::from_angle(k as f32 / WAYS as f32 * std::f32::consts::TAU);
        let mut t = 25.0f32;
        while t < FETCH_FAR {
            let q = dist(p + dir * t);
            if q > 8.0 {
                break;
            }
            t += (-q).clamp(25.0, 160.0);
        }
        sum += smoothstep(FETCH_NEAR, FETCH_FAR, t);
    }
    smoothstep(OPEN_FROM, OPEN_FULL, sum / WAYS as f32)
}

/// A field known over water (-1 on land), carried up the beach from the
/// water beside it.
fn carried_ashore(mut f: Field) -> Field {
    let n = f.n;
    for _ in 0..4 {
        let was = f.v.clone();
        for j in 0..n {
            for i in 0..n {
                if was[j * n + i] >= 0.0 {
                    continue;
                }
                let (mut sum, mut m) = (0.0, 0.0f32);
                for (a, b) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (x, y) = (i as i32 + a, j as i32 + b);
                    if x >= 0 && y >= 0 && (x as usize) < n && (y as usize) < n && was[y as usize * n + x as usize] >= 0.0 {
                        sum += was[y as usize * n + x as usize];
                        m += 1.0;
                    }
                }
                if m > 0.0 {
                    f.v[j * n + i] = sum / m;
                }
            }
        }
    }
    for v in &mut f.v {
        *v = v.max(0.0);
    }
    f
}

fn grid(n: usize, half: f32) -> impl Iterator<Item = Vec2> {
    (0..n * n).map(move |k| Vec2::new(-half + (k % n) as f32 * COAST_CELL, -half + (k / n) as f32 * COAST_CELL))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::landscape::{LandscapeParams, LandscapePreset};
    use nd_sim::WorldConfig;

    fn world(preset: LandscapePreset, seed: u64, climate: nd_sim::Climate) -> World {
        World::new(WorldConfig { landscape: LandscapeParams { climate, ..LandscapeParams::preset(preset, seed) }, ..WorldConfig::default() })
    }

    /// Every grid point in the water within `off` meters of the shore.
    fn shallows(w: &World, off: f32) -> Vec<(Vec2, CoastSpot)> {
        let c = Coast::of(w);
        let half = w.landscape.land_half();
        grid(c.n, c.half).filter(|p| p.abs().max_element() < half - 20.0).filter_map(|p| Some((p, c.at(p)?))).filter(|(_, s)| s.d < -5.0 && s.d > -off).collect()
    }

    /// Waves come ashore on the open coasts of an island map, and nowhere on
    /// a river, a lake, or a sea under ice.
    #[test]
    fn waves_break_on_open_coasts_and_nowhere_inland() {
        let isle = world(LandscapePreset::Islands, 3, nd_sim::Climate::Tropical);
        let near = shallows(&isle, 40.0);
        let sea: Vec<_> = near.iter().filter(|(p, _)| isle.landscape.in_sea(*p)).collect();
        let open = sea.iter().filter(|(_, s)| s.surf > 0.6 && s.reach > 4.0).count();
        assert!(open * 2 > sea.len(), "{open} of {} shore points have surf", sea.len());
        for (p, s) in &near {
            let (_, river) = isle.landscape.rivers.iter().map(|r| { let (_, _, d) = r.nearest(*p); (0, d) }).fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
            if river < 5.0 && !(-60..=60).step_by(30).any(|k| isle.landscape.in_sea(*p + Vec2::new(k as f32, 0.0)) || isle.landscape.in_sea(*p + Vec2::new(0.0, k as f32))) {
                assert!(s.surf < 0.05 && s.reach < 0.6, "surf {} and {} m of sand up a river at {p}", s.surf, s.reach);
            }
        }
        for (preset, climate) in [(LandscapePreset::RiverValley, nd_sim::Climate::Temperate), (LandscapePreset::Plains, nd_sim::Climate::Temperate), (LandscapePreset::Islands, nd_sim::Climate::Arctic)] {
            let w = world(preset, 8, climate);
            let worst = shallows(&w, 400.0).iter().map(|(_, s)| s.surf).fold(0.0f32, f32::max);
            assert!(worst < 0.02, "{preset:?} {climate:?}: surf {worst}");
        }
    }

    /// A harbor two and a half kilometers across is calm on both its shores
    /// however long it is (Victoria Harbor broke with surf at first); a
    /// straight open coast has all its waves.
    #[test]
    fn a_wide_harbor_is_calm() {
        let harbor = |p: Vec2| p.y.abs() - 1250.0;
        assert!(openness(Vec2::new(0.0, 1240.0), &harbor) < 0.05, "{}", openness(Vec2::new(0.0, 1240.0), &harbor));
        assert!(openness(Vec2::ZERO, &harbor) < 0.05);
        assert!(openness(Vec2::new(0.0, -10.0), &|p| p.y) > 0.95);
    }

    /// The beach runs from the bank down into the water without a step, no
    /// steeper than a beach is, and the sea floor falls away from it.
    #[test]
    fn a_beach_slopes_into_the_water() {
        for (reach, surf) in [(17.0, 1.0), (8.0, 0.5), (5.0, 0.0)] {
            let h = |d: f32| floor_height(&CoastSpot { d, reach, surf, hard: HARD_REACH });
            assert!((h(-0.01) - BANK_HEIGHT).abs() < 0.02, "level with the bank");
            assert!(h(-reach).abs() < 0.02, "the waterline is where the map says");
            let mut last = h(0.0);
            for k in 1..=300 {
                let z = h(-(k as f32) * 0.5);
                assert!(z <= last + 1e-4 && last - z < 0.16, "{last} -> {z} at {} m", k as f32 * 0.5);
                last = z;
            }
            assert!(last < -3.0);
        }
    }

    /// The distance to the shore has no jumps out at sea.
    #[test]
    fn the_sea_deepens_without_a_step() {
        let w = world(LandscapePreset::Islands, 3, nd_sim::Climate::Tropical);
        let c = Coast::of(&w);
        for k in 0..c.d.len() - c.n {
            for q in [k + 1, k + c.n] {
                if q % c.n != 0 && c.d[k] < 0.0 && c.d[q] < 0.0 {
                    assert!((c.d[k] - c.d[q]).abs() <= COAST_CELL * 1.01, "{} beside {}", c.d[k], c.d[q]);
                }
            }
        }
    }

    /// Drawn only: the land inside the simulation's shoreline keeps its
    /// height, and the ground outside it is raised, never lowered.
    #[test]
    fn the_land_does_not_move() {
        let w = world(LandscapePreset::Islands, 3, nd_sim::Climate::Tropical);
        let c = Coast::of(&w);
        let half = w.landscape.land_half();
        let (mut land, mut sand) = (0, 0);
        for p in grid(c.n, c.half).filter(|p| p.abs().max_element() < half - 20.0) {
            if !w.landscape.is_water(p) {
                assert!(c.floor(p).is_none_or(|f| f <= WATER_LEVEL + BANK_HEIGHT && c.at(p).unwrap().d <= BANK_FILL), "at {p}");
                land += 1;
            } else if c.floor(p).is_some_and(|f| f > WATER_LEVEL && w.ground_height(p) < WATER_LEVEL) {
                sand += 1;
            }
        }
        assert!(land > 1000 && sand > 100, "{land} land, {sand} sand");
        // The drawn ground is that sand, with no ditch behind it.
        let drawn = crate::drawn_ground::DrawnGround::new(&w);
        let (mut walked, mut wet) = (0, 0);
        for (p, _) in shallows(&w, 9.0).into_iter().filter(|(_, s)| s.reach > 14.0) {
            let d = |o: Vec2| c.at(p + o).map_or(0.0, |s| s.d);
            let up = Vec2::new(d(Vec2::X * 8.0) - d(Vec2::X * -8.0), d(Vec2::Y * 8.0) - d(Vec2::Y * -8.0)).normalize_or(Vec2::X);
            for k in 0..10 {
                walked += 1;
                wet += (drawn.height(&w, p + up * k as f32 * 2.0) < WATER_LEVEL) as u32;
            }
        }
        assert!(walked > 500 && wet * 50 < walked, "{wet} of {walked} points behind the sand are under water");
        let (p, s) = shallows(&w, 9.0).into_iter().find(|(_, s)| s.reach > 14.0 && s.d < -6.0).expect("a beach");
        assert!(drawn.height(&w, p) > 0.1 && w.ground_height(p) < 0.0, "{s:?}: drawn {} over {}", drawn.height(&w, p), w.ground_height(p));
    }

    /// No sand at a real dock, jetty or industrial quay, and the ground there
    /// is drawn again when one is built.
    #[test]
    fn docks_jetties_and_quays_keep_deep_water() {
        // Docks placed on an island's shores, each taken away again.
        let isle = world(LandscapePreset::Islands, 3, nd_sim::Climate::Tropical);
        let mut w = isle.clone();
        w.relief = true;
        for kind in [nd_sim::ports::PortKind::FerryTerminal, nd_sim::ports::PortKind::MarinaLarge] {
            let placed = shallows(&isle, 12.0).into_iter().filter(|(_, s)| s.reach > 8.0).step_by(5).any(|(p, _)| {
                (0..8).any(|k| w.place_port(kind, p + Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * 26.0).is_ok())
            });
            assert!(placed, "a {kind:?} on the island's shore");
        }
        let keys = |w: &World| (built_key(w), afloat_key(w));
        let built = Coast::of(&w);
        let mut sandy = 0;
        for (id, port) in w.ports.ports.iter() {
            let mut bare = w.clone();
            bare.ports.ports.remove(id);
            assert!(keys(&bare).0 != keys(&w).0 && keys(&bare).1 != keys(&w).1, "a {:?} is noticed", port.kind);
            let wild = Coast::of(&bare);
            for k in 0..=8 {
                let p = port.pier[0].lerp(port.pier[1], k as f32 / 8.0);
                let s = built.at(p).unwrap();
                // (Half a meter or less is not drawn: `Coast::floor`.)
                assert!(s.reach <= 0.5 && s.hard < 8.0, "{} m of sand at the pier of a {:?}", s.reach, port.kind);
                sandy += (wild.at(p).unwrap().reach > 1.0) as u32;
            }
        }
        assert!(sandy > 0, "there would be sand without them");
        // A lot on the water turned into an industrial quay.
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::CoastalRiver, 2);
        let id = w.lots.iter().find(|(_, l)| l.land_use != LandUse::Industrial && !l.shore.beach && l.polygon.len() >= 3).expect("a lot").0;
        let mut mill = w.clone();
        mill.lots[id].shore.frontage = 30.0;
        let before = built_key(&mill);
        mill.lots[id].land_use = LandUse::Industrial;
        assert!(built_key(&mill) != before);
        // (Within a cell of the coast's grid, which the drawn sand is read from.)
        assert!(Coast::spot(&mill, mill.lots[id].polygon[0]).unwrap().hard < COAST_CELL);
        // A jetty on an island's beach.
        let (p, s) = shallows(&isle, 12.0).into_iter().find(|(_, s)| s.reach > 14.0).expect("a beach");
        let sea = Vec2::X;
        let mut jetty = isle.clone();
        let kind = nd_sim::shore::JettyKind::Pier;
        let tip = p + sea * kind.size().0;
        jetty.shore.jetties.insert(Default::default(), nd_sim::shore::Jetty { kind, root: p, tip, berth: tip, seaward: sea, water: nd_sim::landscape::WaterKind::Sea, built: 0, loads: 0, last_load: 0 });
        assert!(keys(&jetty).0 != keys(&isle).0 && keys(&jetty).1 != keys(&isle).1);
        assert!(s.reach > 14.0 && Coast::of(&jetty).at(p).unwrap().reach < 0.1);
    }

    /// A dock keeps deep water at its quay, and one point asked alone agrees
    /// with the whole map.
    #[test]
    fn sand_gives_way_to_docks() {
        let w = world(LandscapePreset::Islands, 3, nd_sim::Climate::Tropical);
        let (p, s) = shallows(&w, 12.0).into_iter().find(|(_, s)| s.reach > 14.0).expect("a beach");
        assert_eq!(built_reach(s.reach, s.surf, f32::MAX, 5.0), 0.0);
        assert!((built_reach(s.reach, s.surf, f32::MAX, HARD_REACH) - s.reach).abs() < 1e-4);
        assert!(built_reach(OPEN_REACH[0], 1.0, 0.0, HARD_REACH) > 14.0, "a public beach is sand on a rocky shore");
        assert_eq!(built_reach(0.0, 0.0, 0.0, HARD_REACH), 0.0, "but not up a river");
        let one = Coast::spot(&w, p).expect("on the map");
        assert!((one.reach - s.reach).abs() < 0.05 && (one.surf - s.surf).abs() < 0.01, "{one:?} {s:?}");
    }

    /// [r44-ground] The sand narrows to nothing toward a cut run of shore,
    /// with no step, and is as wide as ever 30 m from it. A sandy calm shore
    /// whose ground is low is cut only between two runs with no room for sand
    /// between them, where it always is: walls stopped short there.
    #[test]
    fn the_sand_ends_before_a_cut_run_begins() {
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::CoastalRiver, 2);
        let probe = crate::lot_ground::TerrainProbe::new(&w);
        let (cut, wide, c) = (probe.cut_shore(), probe.uncut_coast(), probe.coast());
        assert!(!cut.is_empty());
        let away = |p: Vec2| cut.iter().map(|pc| project_on_segment(p, pc.a, pc.b).1.distance(p)).fold(f32::MAX, f32::min);
        let (mut gone, mut kept) = (0, 0);
        for (k, p) in grid(c.n, c.half).enumerate().filter(|(k, _)| wide.reach[*k] > 1.0) {
            let d = away(p);
            assert!(c.reach[k] <= wide.reach[k]);
            if d <= CUT_TAPER[0] {
                assert_eq!(c.reach[k], 0.0, "{d} m from a cut run at {p}");
                gone += 1;
            } else if d >= CUT_TAPER[1] {
                assert_eq!(c.reach[k], wide.reach[k]);
                kept += 1;
            }
        }
        assert!(gone > 10 && kept > 1000, "{gone} {kept}");
        use crate::water_edge::{ShorePiece, SAND_ROOM, WALL_FROM};
        let low_sand = |pc: &ShorePiece| wide.at(pc.at(0.5, 0.0)).unwrap().sandy() && [0.0, 0.5, 1.0].iter().all(|&t| probe.height(pc.a.lerp(pc.b, t)) <= WALL_FROM);
        for line in &Coast::map_of(&w).shore {
            let is_cut: Vec<bool> = line.iter().map(|pc| cut.iter().any(|c| c.a == pc.a && c.b == pc.b)).collect();
            let own: Vec<usize> = (0..line.len()).filter(|&k| is_cut[k] && !low_sand(&line[k])).collect();
            let mut between = vec![false; line.len()];
            for gap in own.windows(2).map(|o| o[0] + 1..o[1]) {
                let room = line[gap.clone()].iter().map(ShorePiece::len).sum::<f32>() >= SAND_ROOM;
                if !room && is_cut[gap.clone()].contains(&true) {
                    assert!(is_cut[gap.clone()].iter().all(|c| *c), "a wall open at {}", line[gap.start].a);
                    between[gap].fill(true);
                }
            }
            for k in (0..line.len()).filter(|&k| is_cut[k] && low_sand(&line[k])) {
                assert!(between[k], "a notch in the sand at {}", line[k].a);
            }
        }
        // One point asked for alone (how far a building's jetty has to run
        // over the sand) has the same answer, beside the cuts and away.
        for narrowed in [true, false] {
            let sandy = grid(c.n, c.half).enumerate().filter(|(k, p)| wide.reach[*k] > 1.0 && p.abs().max_element() < c.half - 20.0);
            let at: Vec<Vec2> = sandy.filter(|(k, _)| (wide.reach[*k] > c.reach[*k] + 0.5) == narrowed).map(|(_, p)| p + Vec2::new(2.5, 1.0)).collect();
            assert!(at.len() > 40, "{} places", at.len());
            for p in at.iter().step_by(at.len() / 40) {
                let (one, all) = (Coast::spot(&w, *p).unwrap(), c.at(*p).unwrap());
                assert!((one.reach - all.reach).abs() < 0.02 && (one.hard - all.hard).abs() < 0.02, "at {p}: {one:?}, drawn {all:?}");
            }
        }
    }
}
