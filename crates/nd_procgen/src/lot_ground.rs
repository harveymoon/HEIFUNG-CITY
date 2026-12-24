//! [r15-hillside] Lots cut out of the coarse ground mesh, and their sides.
//!
//! The renderer draws the landscape's ground as a height field of 8 m cells
//! (`terrain::LandscapeTiles`), straight from vertex to vertex. A lot is
//! levelled to a flat pad (`nd_sim::landscape::Ground`), but a cell that
//! straddles its edge runs from the pad to the hill beyond: on a slope the
//! cells rose through the lot's floor near its edges, or hung under it,
//! and next to a walled terrace they ran up the wall's face in zig-zags
//! (the photographer's "saw-tooth skirts" under ParkHaus 8).
//!
//! Real hillside cities cut and fill each plot to its pad and hold the
//! difference with a wall or a bank. Here every lot whose ground mesh
//! leaves its floor is cut out of the mesh exactly (`lot_holes`, through
//! `holes::cut_holes`), floored with a flat cap at its pad (two on a
//! stepped lot), and where the cut ground meets the lot's edge off the
//! floor's height its side is closed (`lot_ground`): a low earth bank face
//! where the step is small, a retaining wall (board-formed concrete, stone
//! or Hong Kong's shotcrete "chunam" with weep holes) where it is not;
//! a lot stepping down to a lower neighbour shows its wall over it. The
//! sim's own retaining walls (`nd_sim::landscape::Retaining`) are drawn by
//! `terrain::retaining_walls`, which now runs each wall's face down to
//! (or up to) the ground the mesh draws in front of it.

use crate::buildings::parts::{mul, rgba};
use crate::mesh::MeshData;
use crate::palette::Palette;
use glam::{Vec2, Vec3};
use nd_sim::landscape::LotFloor;
use nd_sim::{LotId, World};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

/// The renderer's ground cell (`LandscapeTiles::new(.., 8.0)`).
pub const LAND_CELL: f32 = 8.0;

/// A lot whose ground mesh stands this far off its floor anywhere near it
/// is cut out of the mesh.
pub const CUT_FROM: f32 = 0.12;

/// A side taller than this is drawn as a retaining wall, not an earth face.
pub const SIDE_WALL_FROM: f32 = 1.0;

/// The ground mesh as drawn at `LAND_CELL`: each vertex the built ground a
/// hair under (and held under the streets), each cell two triangles split
/// along the same diagonal as `terrain::LandscapeTiles`, so heights read
/// here are the heights drawn.
pub struct TerrainProbe<'a> {
    world: &'a World,
    cell: f32,
    half: f32,
    /// Per segment: how far it holds the vertices down, and how far out its
    /// own surface lies (NaN: not at all).
    reach: Vec<f32>,
    paved: Vec<f32>,
    max_reach: f32,
    /// Per segment: the bench, cutting or fill it stands in.
    holds: Vec<Option<nd_sim::landscape::Hold>>,
    /// The built ground at each vertex asked for, with what the streets
    /// beside it hold it under and with what they do all told: two `f32`s in
    /// a word (0: not asked yet), in blocks of `BLOCK` by `BLOCK` vertices.
    /// [r44-ground] Read and filled by any number of threads: one probe
    /// serves a whole redraw of the ground.
    cache: Vec<OnceLock<Box<[[AtomicU64; 2]]>>>,
    /// Blocks along a side.
    blocks: usize,
    /// The ground cut out along those ways ([`crate::holes::way_holes`]).
    cut_ways: OnceLock<crate::holes::HoleSet>,
    /// [r44-ground] What several parts of a redraw ask for, worked out once.
    uncut: OnceLock<crate::terrain::coast::Coast>,
    coast: OnceLock<crate::terrain::coast::Coast>,
    cut_lots: OnceLock<Vec<LotId>>,
    cut_shore: OnceLock<Vec<crate::water_edge::ShorePiece>>,
}

const BLOCK: usize = 64;

/// How far apart the points are at which the ground is looked at under a
/// street, and how far under it stays there (the asphalt lies a little over
/// the street's height), meters.
const LOOKS: f32 = 2.0;
const UNDER_STREET: f32 = 0.03;

impl<'a> TerrainProbe<'a> {
    pub fn new(world: &'a World) -> Self {
        Self::with_cell(world, LAND_CELL)
    }

    pub fn with_cell(world: &'a World, cell: f32) -> Self {
        Self::on_streets(world, cell, world.roads.alive_segments())
    }

    /// [r44-ground] For the ground within `r` of `p` only (a building's own
    /// few questions): of the streets, those that may hold it down there.
    pub(crate) fn near(world: &'a World, p: Vec2, r: f32) -> Self {
        /// Farther than any street holds the ground (`street_hold_reach`).
        const HOLDS: f32 = 64.0;
        let r = Vec2::splat(r + HOLDS);
        Self::on_streets(world, LAND_CELL, world.roads.segments_in_box(p - r, p + r).map(|sid| (sid, world.roads.segment(sid))))
    }

    fn on_streets(world: &'a World, cell: f32, streets: impl Iterator<Item = (nd_sim::SegmentId, &'a nd_sim::Segment)>) -> Self {
        let n = world.roads.segments.len();
        let (mut reach, mut paved, mut max_reach) = (vec![f32::NAN; n], vec![f32::NAN; n], 0.0f32);
        let mut holds = vec![None; n];
        for (sid, s) in streets {
            let k = sid.0 as usize;
            holds[k] = nd_sim::landscape::earthwork_hold(&world.landscape, &world.roads, &world.road_z, &world.road_inner, sid);
            if let Some(r) = crate::terrain::street_on_ground(world, s) {
                paved[k] = r;
                max_reach = max_reach.max(r);
            }
            if let Some(r) = crate::terrain::street_hold_reach(world, s, holds[k], cell) {
                reach[k] = r;
                max_reach = max_reach.max(r);
            }
        }
        let half = world.landscape.land_half();
        let blocks = ((half * 2.0 / cell).ceil() as usize + 1).div_ceil(BLOCK);
        let cache = (0..blocks * blocks).map(|_| OnceLock::new()).collect();
        Self { world, cell, half, reach, paved, max_reach, holds, cache, blocks, cut_ways: OnceLock::new(), uncut: OnceLock::new(), coast: OnceLock::new(), cut_lots: OnceLock::new(), cut_shore: OnceLock::new() }
    }

    /// The ground cut out along the ways in benches, cuttings and fills.
    pub(crate) fn cut_ways(&self) -> &crate::holes::HoleSet {
        self.cut_ways.get_or_init(|| crate::holes::HoleSet::new(crate::holes::way_holes(self.world, &self.holds)))
    }

    /// The coast as the world stands, its sand narrowed beside the cut shore.
    pub fn coast(&self) -> &crate::terrain::coast::Coast {
        self.coast.get_or_init(|| self.uncut_coast().beside_cuts(self.cut_shore()))
    }

    pub(crate) fn into_coast(self) -> crate::terrain::coast::Coast {
        self.coast();
        self.coast.into_inner().expect("just worked out")
    }

    /// The coast before the shore is cut.
    pub(crate) fn uncut_coast(&self) -> &crate::terrain::coast::Coast {
        self.uncut.get_or_init(|| crate::terrain::coast::Coast::uncut(self.world))
    }

    /// The lots cut out of the ground mesh ([`cut_lots_with`]).
    pub fn cut_lots(&self) -> &[LotId] {
        self.cut_lots.get_or_init(|| cut_lots_with(self.world, self))
    }

    /// The shore cut out of it (`water_edge::cut_pieces`).
    pub fn cut_shore(&self) -> &[crate::water_edge::ShorePiece] {
        self.cut_shore.get_or_init(|| crate::water_edge::cut_pieces(self.world, self))
    }

    /// World position of grid vertex (i, j).
    pub fn at(&self, i: i32, j: i32) -> Vec2 {
        Vec2::new(-self.half + i as f32 * self.cell, -self.half + j as f32 * self.cell)
    }

    /// The drawn height of grid vertex (i, j).
    pub fn vertex(&self, i: i32, j: i32) -> f32 {
        let (h, hold) = self.graded(i, j);
        h.min(hold)
    }

    /// The ground as built at grid vertex (i, j).
    pub(crate) fn built(&self, i: i32, j: i32) -> f32 {
        self.graded(i, j).0 + 0.08
    }

    /// The built ground at grid vertex (i, j), a hair under it, and what the
    /// streets hold it under.
    fn graded(&self, i: i32, j: i32) -> (f32, f32) {
        self.once(1, i, j, || {
            let (h, hold) = self.beside_streets(i, j);
            let press = self.pressed(i, j);
            (h, if press > 0.0 { h.min(hold) - press } else { hold })
        })
    }

    /// `work`'s answer for grid vertex (i, j), kept as its word `k`.
    fn once(&self, k: usize, i: i32, j: i32, work: impl FnOnce() -> (f32, f32)) -> (f32, f32) {
        let (x, y) = (i as usize, j as usize);
        if i < 0 || j < 0 || x >= self.blocks * BLOCK || y >= self.blocks * BLOCK {
            return work();
        }
        let block = self.cache[y / BLOCK * self.blocks + x / BLOCK].get_or_init(|| (0..BLOCK * BLOCK).map(|_| Default::default()).collect());
        let kept = &block[y % BLOCK * BLOCK + x % BLOCK][k];
        let v = kept.load(Ordering::Relaxed);
        if v != 0 {
            return (f32::from_bits((v >> 32) as u32), f32::from_bits(v as u32));
        }
        let (h, hold) = work();
        kept.store((h.to_bits() as u64) << 32 | hold.to_bits() as u64, Ordering::Relaxed);
        (h, hold)
    }

    /// [`Self::graded`] with each street piece holding the vertices beside
    /// itself down to its own height, as if it ran on sideways.
    fn beside_streets(&self, i: i32, j: i32) -> (f32, f32) {
        self.once(0, i, j, || {
            let w = self.world;
            let p = self.at(i, j);
            let mut hold = f32::INFINITY;
            for (sid, a, b, reach) in self.streets_near(p, 1.0, &self.reach) {
                let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
                if q.distance(p) <= reach {
                    hold = hold.min(w.road_height(sid, t) - 0.08);
                }
            }
            (w.ground_height(p) - 0.08, hold)
        })
    }

    /// [r44-bends] How much farther down grid vertex (i, j) goes so that no
    /// triangle around it comes up through a street. A piece holds down only
    /// what lies beside itself, so in a bend, at the foot of a ramp, or where
    /// a street leaves its bench, the grass between two vertices lay over the
    /// asphalt. Each point of a street found covered asks the corners of the
    /// triangle over it down, each by its share there; a vertex goes by the
    /// most it is asked.
    fn pressed(&self, i: i32, j: i32) -> f32 {
        let (w, vertex) = (self.world, self.at(i, j));
        let around = self.cell * std::f32::consts::SQRT_2;
        let off = |p: Vec2, a: Vec2, b: Vec2| nd_sim::roads::project_on_segment(p, a, b).1.distance(p);
        let near: Vec<_> = self.streets_near(vertex, self.cell, &self.paved).filter(|&(_, a, b, paved)| off(vertex, a, b) < paved + around).collect();
        if near.is_empty() {
            return 0.0;
        }
        let height = |i: i32, j: i32| {
            let (h, hold) = self.beside_streets(i, j);
            h.min(hold)
        };
        let highest = [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (1, -1), (-1, 1)].map(|(x, y)| height(i + x, j + y)).into_iter().fold(f32::MIN, f32::max);
        let mut press = 0.0f32;
        for &(sid, a, b, paved) in &near {
            let (len, dir) = (a.distance(b), (b - a).normalize_or_zero());
            let level = |s: f32| w.road_height(sid, (s / len.max(1e-3)).clamp(0.0, 1.0)) - UNDER_STREET;
            // The points of it within reach: along it, around its ends too
            // (a bend's outer corner), and across it from edge to edge.
            let middle = (vertex - a).dot(dir);
            let (from, to) = (((middle - around).max(-paved) / LOOKS).ceil() as i32, ((middle + around).min(len + paved) / LOOKS).floor() as i32);
            let across = (paved * 2.0 / LOOKS).ceil() as i32;
            for s in (from..=to).map(|s| s as f32 * LOOKS) {
                let z = level(s);
                if highest <= z {
                    continue;
                }
                let past = (-s).max(s - len).max(0.0);
                let half = (paved * paved - past * past).max(0.0).sqrt();
                for k in 0..=across {
                    let p = a + dir * s + dir.perp() * half * (k as f32 / across as f32 * 2.0 - 1.0);
                    let corners = self.corners(p);
                    let Some(own) = corners.iter().find(|c| (c.0, c.1) == (i, j)).map(|c| c.2) else { continue };
                    let over = corners.iter().map(|&(i, j, share)| share * height(i, j)).sum::<f32>() - z;
                    // (Past its end, not where the next piece is nearer: that
                    // one lies at its own height there.)
                    let covered = over > 0.0 && !(past > 0.0 && near.iter().any(|&(_, c, d, paved)| off(p, c, d) < paved.min(off(p, a, b) - 0.01)));
                    if covered && !self.cut_ways().contains(p) {
                        press = press.max(over * own / corners.iter().map(|c| c.2 * c.2).sum::<f32>());
                    }
                }
            }
        }
        press
    }

    /// The streets that may reach within `slack` of `p`, by how far each does
    /// from its middle (`reach`), with their ends.
    fn streets_near<'s>(&'s self, p: Vec2, slack: f32, reach: &'s [f32]) -> impl Iterator<Item = (nd_sim::SegmentId, Vec2, Vec2, f32)> + 's {
        let roads = &self.world.roads;
        let r = Vec2::splat(self.max_reach + slack);
        let found = (self.max_reach > 0.0).then(|| roads.segments_in_box(p - r, p + r));
        found.into_iter().flatten().filter_map(move |sid| {
            let r = reach.get(sid.0 as usize).copied().filter(|r| !r.is_nan())?;
            let (a, b) = roads.segment_points(sid);
            Some((sid, a, b, r))
        })
    }

    /// The drawn ground's height at `p` (on the cell's triangle).
    pub fn height(&self, p: Vec2) -> f32 {
        self.height_by(p, &|i, j| self.vertex(i, j))
    }

    /// [r43-surf] The same by the shore and out over the water, where the mesh
    /// is raised to the drawn bank, beach and sea floor (`terrain::coast`).
    pub fn height_with_coast(&self, coast: &crate::terrain::coast::Coast, p: Vec2) -> f32 {
        self.height_by(p, &|i, j| self.vertex_with_coast(coast, i, j).1)
    }

    /// The height of grid vertex (i, j) with the coast: of the ground as
    /// built there, and as drawn, held under the streets.
    pub(crate) fn vertex_with_coast(&self, coast: &crate::terrain::coast::Coast, i: i32, j: i32) -> (f32, f32) {
        let (h, hold) = self.graded(i, j);
        let raw = coast.floor(self.at(i, j)).map_or(h, |f| h.max(f - 0.08));
        (raw, raw.min(hold))
    }

    /// The height at `p` on the grid's triangles with these corner heights.
    fn height_by(&self, p: Vec2, vertex: &dyn Fn(i32, i32) -> f32) -> f32 {
        let [(i, j, _), b, c] = self.corners(p);
        let a = vertex(i, j);
        a + (vertex(b.0, b.1) - a) * b.2 + (vertex(c.0, c.1) - a) * c.2
    }

    /// The grid's triangle over `p`: its corners, and the share of each in
    /// the height there.
    fn corners(&self, p: Vec2) -> [(i32, i32, f32); 3] {
        let fx = (p.x + self.half) / self.cell;
        let fy = (p.y + self.half) / self.cell;
        let (i, j) = (fx.floor() as i32, fy.floor() as i32);
        let (u, v) = (fx - i as f32, fy - j as f32);
        // Corners a (i, j), b (i+1, j), c (i, j+1), d (i+1, j+1); the
        // triangles a-c-b and b-c-d (split along b-c).
        if u + v <= 1.0 {
            [(i, j, 1.0 - u - v), (i + 1, j, u), (i, j + 1, v)]
        } else {
            [(i + 1, j + 1, u + v - 1.0), (i, j + 1, 1.0 - u), (i + 1, j, 1.0 - v)]
        }
    }

    /// Where the drawn ground bends along the line from `a` to `b`: the
    /// parameters (0 and 1 included, ascending) at which it crosses a cell
    /// edge or diagonal. Between two of them the ground is a straight line.
    pub fn breaks(&self, a: Vec2, b: Vec2) -> Vec<f32> {
        let mut ts = vec![0.0f32, 1.0];
        let d = b - a;
        let c = self.cell;
        let mut cross = |from: f32, delta: f32, origin: f32| {
            // Lines origin + k * c crossed by from + delta * t, t in (0, 1).
            if delta.abs() < 1e-6 {
                return;
            }
            let (lo, hi) = if delta > 0.0 { (from, from + delta) } else { (from + delta, from) };
            let k0 = ((lo - origin) / c).ceil() as i64;
            let k1 = ((hi - origin) / c).floor() as i64;
            for k in k0..=k1 {
                let t = (origin + k as f32 * c - from) / delta;
                if t > 1e-4 && t < 1.0 - 1e-4 {
                    ts.push(t);
                }
            }
        };
        cross(a.x, d.x, -self.half);
        cross(a.y, d.y, -self.half);
        // The diagonals: x + z = -2 half + k cell.
        cross(a.x + a.y, d.x + d.y, -2.0 * self.half);
        ts.sort_by(|x, y| x.total_cmp(y));
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-4);
        ts
    }
}

/// The floor of lot `id`: the pad it is levelled to (its building's, for
/// every plot of a merged site, as its gravel is laid), with its step onto a
/// second pad or the ground it shares with the plots beside it, if any.
pub fn lot_floor(world: &World, id: LotId) -> Option<LotFloor> {
    let lot = world.lots.get(id)?;
    let own = lot.building.and_then(|b| world.buildings.get(b)).map_or(id, |b| b.lot);
    if own == id { world.ground.floor(id) } else { Some(LotFloor::level(*world.ground.pads.get(&own)?)) }
}

/// [r46-estates] Up to this height over the ground a thing goes up and down
/// with the ground under each of its corners, and from this one on none of it
/// does: a crane's foot follows a slope, its jib stays level.
const FOOT: f32 = 3.0;
const RIGID: f32 = 12.0;
/// What lies flat no higher than this is laid on the ground: paths over
/// lawns, lines over paths. The rest stands on it, m.
const LAID: f32 = 0.1;
/// A thing that stands on the ground bends with it where it would leave it by
/// this much otherwise, m.
const GAP: f32 = 0.02;

fn on(p: [f32; 3]) -> Vec2 {
    Vec2::new(p[0], p[2])
}

/// [r46-estates] What was added to `m` since it held `from` (vertices,
/// indices), drawn as if the ground were level at height 0, set on `floor`,
/// with heights counted from `base`: what is laid on it is cut where the
/// floor bends or steps and lies on it exactly, so layers a hair apart stay
/// in their order; what stands on it goes up and down with it.
pub fn set_on_floor(m: &mut MeshData, from: (usize, usize), floor: &LotFloor, base: f32) {
    let (verts, first) = from;
    if floor.step.is_some() || floor.grade.as_ref().is_some_and(|g| !g.is_level()) {
        for t in m.indices.split_off(first).chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
            let laid = p.iter().all(|q| q[1] <= LAID && (q[1] - p[0][1]).abs() < 1e-3);
            if laid || floor.step.is_some() {
                lay(m, t.to_vec(), floor);
            } else {
                bend(m, [t[0], t[1], t[2]], floor);
            }
        }
    }
    for k in verts..m.positions.len() {
        let p = m.positions[k];
        let foot = 1.0 - ((p[1] - FOOT) / (RIGID - FOOT)).clamp(0.0, 1.0);
        m.positions[k][1] += floor.pad - base + (floor.at(on(p)) - floor.pad) * foot;
        if let (Some(g), Some(n)) = (&floor.grade, m.normals.get_mut(k).filter(|n| n[1] > 0.999)) {
            *n = g.up(on(p));
        }
    }
}

/// Lay `piece` (corners of `m`, in order) on `floor`, cut wherever that
/// bends.
fn lay(m: &mut MeshData, piece: Vec<u32>, floor: &LotFloor) {
    let mut todo = vec![piece];
    while let Some(piece) = todo.pop() {
        let outline: Vec<Vec2> = piece.iter().map(|i| on(m.positions[*i as usize])).collect();
        match floor.crease(&outline).map(|line| m.cut_piece(&piece, &line)) {
            Some(sides) if sides.iter().all(|p| p.len() > 2) => todo.extend(sides),
            _ => (1..piece.len() - 1).for_each(|k| m.indices.extend_from_slice(&[piece[0], piece[k], piece[k + 1]])),
        }
    }
}

/// Bend a triangle of something that stands on `floor`: its level edges get
/// the corners they need to follow the ground.
fn bend(m: &mut MeshData, t: [u32; 3], floor: &LotFloor) {
    let edges = [0, 1, 2].map(|k| bent_edge(m, t[k], t[(k + 1) % 3], floor));
    let mut todo = vec![(t, edges)];
    while let Some((t, edges)) = todo.pop() {
        let k = (0..3).max_by_key(|k| edges[*k].len()).unwrap_or(0);
        let [mut first, next, last] = [0, 1, 2].map(|q| edges[(k + q) % 3].clone());
        if first.is_empty() {
            m.indices.extend_from_slice(&t);
            continue;
        }
        // Parted at the middle corner of the edge with the most.
        let (i, j, o) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let rest = first.split_off(first.len() / 2);
        todo.extend([([i, rest[0], o], [first, Vec::new(), last]), ([rest[0], j, o], [rest[1..].to_vec(), next, Vec::new()])]);
    }
}

/// The corners an edge of `m` from `i` to `j` needs to stay within `GAP` of
/// the ground, in order. None where it slants (what crosses an upright face
/// stays in it) or lies too high to go with the ground. The two triangles
/// along an edge get the same ones.
fn bent_edge(m: &mut MeshData, i: u32, j: u32, floor: &LotFloor) -> Vec<u32> {
    let (p, q) = (m.positions[i as usize], m.positions[j as usize]);
    let Some(g) = floor.grade.as_ref().filter(|_| p[1] <= FOOT && (p[1] - q[1]).abs() < 1e-3) else { return Vec::new() };
    let back = p > q;
    let (i, j, a, b) = if back { (j, i, on(q), on(p)) } else { (i, j, on(p), on(q)) };
    let at: Vec<(f32, f32)> = [0.0].into_iter().chain(g.crossings(a, b)).chain([1.0]).map(|s| (s, g.at(a.lerp(b, s)))).collect();
    let mut parts: Vec<f32> = Vec::new();
    let mut todo = vec![(0, at.len() - 1)];
    while let Some((from, to)) = todo.pop() {
        let ((s0, z0), (s1, z1)) = (at[from], at[to]);
        let off = |k: &usize| (at[*k].1 - z0 - (z1 - z0) * (at[*k].0 - s0) / (s1 - s0).max(1e-6)).abs();
        if let Some(k) = (from + 1..to).max_by(|x, y| off(x).total_cmp(&off(y))).filter(|k| off(k) > GAP) {
            parts.push(at[k].0);
            todo.extend([(from, k), (k, to)]);
        }
    }
    parts.sort_by(f32::total_cmp);
    if back {
        parts.reverse();
    }
    parts.into_iter().map(|s| m.lerp_vertex(i, j, s)).collect()
}

/// The lots cut out of the ground mesh: on a landscape with relief, every
/// lot with a pad (not a park, which lies on the ground, nor a nature park
/// [r19-nature], nor a strip mine's pit) whose drawn ground near it stands `CUT_FROM` or more off its floor.
pub fn cut_lots(world: &World) -> Vec<LotId> {
    cut_lots_with(world, &TerrainProbe::new(world))
}

pub fn cut_lots_with(world: &World, probe: &TerrainProbe) -> Vec<LotId> {
    if !world.relief || world.landscape.is_flat() {
        return Vec::new();
    }
    let pits = crate::holes::holed_lots(world);
    let mut out: Vec<LotId> = world.lots.iter().filter(|(id, _)| !pits.contains(id) && lot_cut_with(world, probe, *id)).map(|(id, _)| id).collect();
    out.sort();
    out
}

/// [r19-hillground] Whether `cut_lots` cuts the lot `id` out of the ground
/// mesh (its own floor and sides drawn), the strip mines' pits aside.
pub fn lot_cut_with(world: &World, probe: &TerrainProbe, id: LotId) -> bool {
    let Some(l) = world.lots.get(id) else { return false };
    // [r19 merge] A nature park keeps its ground: never cut out (r19-nature).
    if l.polygon.len() < 3 || (l.building.is_none() && l.park.is_some()) || l.shore.nature {
        return false;
    }
    let Some(floor) = lot_floor(world, id) else { return false };
    // The mesh's coarse cells do not follow a ground of its own.
    if floor.grade.is_some() {
        return true;
    }
    let (lo_f, hi_f) = floor.step.map_or((floor.pad, floor.pad), |s| (floor.pad.min(s.back), floor.pad.max(s.back)));
    let (lo, hi) = nd_sim::geom::bounds(&l.polygon);
    let c = probe.cell;
    let i0 = ((lo.x + probe.half) / c).floor() as i32;
    let i1 = ((hi.x + probe.half) / c).floor() as i32 + 1;
    let j0 = ((lo.y + probe.half) / c).floor() as i32;
    let j1 = ((hi.y + probe.half) / c).floor() as i32 + 1;
    for j in j0..=j1 {
        for i in i0..=i1 {
            let v = probe.vertex(i, j) + 0.08;
            if v > hi_f + CUT_FROM || v < lo_f - CUT_FROM {
                return true;
            }
        }
    }
    false
}

/// The holes `cut_lots` leaves in the ground mesh: each lot's outline in
/// triangles (the holes must be convex).
pub fn lot_holes(world: &World, probe: &TerrainProbe) -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    for &id in probe.cut_lots() {
        let Some(l) = world.lots.get(id) else { continue };
        for t in crate::mesh::triangulate(&l.polygon) {
            let tri = vec![l.polygon[t[0]], l.polygon[t[1]], l.polygon[t[2]]];
            if (tri[1] - tri[0]).perp_dot(tri[2] - tri[0]).abs() > 1e-3 {
                out.push(tri);
            }
        }
    }
    out
}

/// Cut lots by square of 32 m, to find the one beyond an edge.
struct LotIndex<'a> {
    world: &'a World,
    bins: HashMap<(i32, i32), Vec<LotId>>,
}

impl<'a> LotIndex<'a> {
    fn new(world: &'a World, ids: &[LotId]) -> Self {
        let mut bins: HashMap<(i32, i32), Vec<LotId>> = HashMap::new();
        let b = |v: f32| (v / 32.0).floor() as i32;
        for &id in ids {
            let Some(l) = world.lots.get(id) else { continue };
            let (lo, hi) = nd_sim::geom::bounds(&l.polygon);
            for j in b(lo.y)..=b(hi.y) {
                for i in b(lo.x)..=b(hi.x) {
                    bins.entry((i, j)).or_default().push(id);
                }
            }
        }
        Self { world, bins }
    }

    fn at(&self, p: Vec2, not: LotId) -> Option<LotId> {
        let key = ((p.x / 32.0).floor() as i32, (p.y / 32.0).floor() as i32);
        self.bins.get(&key)?.iter().copied().find(|&o| o != not && self.world.lots.get(o).is_some_and(|l| l.contains(p)))
    }
}

/// How a hillside lot's side is faced where it is tall enough for a wall:
/// board-formed concrete, dressed stone or shotcrete ("chunam", Hong Kong's
/// sprayed slope cover, grey-beige with rows of weep holes), by the lot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallFace {
    Concrete,
    Stone,
    Chunam,
}

pub fn wall_face(at: Vec2) -> WallFace {
    match crate::hash::hash2(at.x.to_bits() as u64, at.y.to_bits() as u64) % 3 {
        0 => WallFace::Concrete,
        1 => WallFace::Stone,
        _ => WallFace::Chunam,
    }
}

pub fn wall_colour(face: WallFace, palette: &Palette) -> [f32; 3] {
    match face {
        WallFace::Concrete => mul(palette.concrete(0), 0.92),
        WallFace::Stone => mul(palette.stone, 0.85),
        WallFace::Chunam => [0.62, 0.58, 0.49],
    }
}

/// The floors of the cut lots and their sides: `(earth, walls)`, the caps
/// and low banks in the ground's colour, the tall sides as walls.
pub fn lot_ground(world: &World, palette: &Palette) -> (MeshData, MeshData) {
    lot_ground_cells(palette, &TerrainProbe::new(world), f32::INFINITY).pop().unwrap_or_default()
}

/// [r44-ground] [`lot_ground`] in squares `side` meters wide, by the lots'
/// centers, drawn on several threads.
pub fn lot_ground_cells(palette: &Palette, probe: &TerrainProbe, side: f32) -> Vec<(MeshData, MeshData)> {
    let world = probe.world;
    let ids = probe.cut_lots();
    let ground = rgba(mul(palette.ground, 0.9));
    let bank = rgba(mul(palette.ground, 0.7));
    let index = LotIndex::new(world, ids);
    let floors: HashMap<LotId, LotFloor> = ids.iter().filter_map(|&id| lot_floor(world, id).map(|f| (id, f))).collect();
    let mut walls_of: HashMap<LotId, Vec<&nd_sim::landscape::Retaining>> = HashMap::new();
    for r in &world.ground.retaining {
        walls_of.entry(r.lot).or_default().push(r);
    }
    let mut squares: std::collections::BTreeMap<(i32, i32), Vec<LotId>> = std::collections::BTreeMap::new();
    for &id in ids {
        let c = world.lots[id].center / side;
        squares.entry((c.x.floor() as i32, c.y.floor() as i32)).or_default().push(id);
    }
    let squares: Vec<Vec<LotId>> = squares.into_values().collect();
    crate::par::par_map(&squares, 2, |ids| {
    let (mut earth, mut walls) = (MeshData::default(), MeshData::default());
    for &id in ids {
        let (Some(lot), Some(floor)) = (world.lots.get(id), floors.get(&id)) else { continue };
        // The floor: a cap over the lot, either side of its step or along its
        // grade.
        let from = (earth.positions.len(), earth.indices.len());
        earth.ground_polygon(&lot.polygon, -0.03, ground);
        set_on_floor(&mut earth, from, floor, 0.0);
        // Into the lot: left of each edge on a counter-clockwise outline.
        let ccw = {
            let n = lot.polygon.len();
            (0..n).map(|k| lot.polygon[k].perp_dot(lot.polygon[(k + 1) % n])).sum::<f32>() > 0.0
        };
        // (One wall around plots graded as one, an estate's.)
        let face = wall_face(floor.grade.as_ref().map_or(lot.center, |g| g.corner()));
        let wall_col = rgba(wall_colour(face, palette));
        let dark = rgba(mul(wall_colour(face, palette), 0.3));
        for (a, b) in nd_sim::landscape::lot_edges(&lot.polygon, floor.step.as_ref()) {
            let len = a.distance(b);
            if len < 0.05 {
                continue;
            }
            let mid = a.lerp(b, 0.5);
            // (Beside a step the edge lies on one side of it.)
            let floor_by = |p: Vec2| floor.at(if floor.step.is_some() { mid } else { p });
            let f = floor_by(mid);
            // The sim's own walls along this edge are drawn by
            // `terrain::retaining_walls`.
            let walled = walls_of.get(&id).is_some_and(|v| v.iter().any(|r| nd_sim::geom::project_on_segment(mid, r.a, r.b).1.distance(mid) < 0.05));
            if walled {
                continue;
            }
            let d = (b - a) / len;
            let inward = if ccw { Vec2::new(-d.y, d.x) } else { Vec2::new(d.y, -d.x) };
            // [r19-beach left, r19-fix3] A public beach lies at the water,
            // under its street: along the street the drop is a straight
            // promenade wall from the pavement's height, with steps down
            // to the sand at intervals. Read off the coarse ground mesh
            // beyond, it was an 8 m saw-tooth of earth.
            if lot.shore.beach {
                let (s0, s1) = (pavement_beyond(world, a - inward * 0.3), pavement_beyond(world, b - inward * 0.3));
                if let (Some(z0), Some(z1)) = (s0, s1) {
                    if z0.min(z1) > f + 0.3 {
                        promenade_wall(&mut walls, a, b, f - 0.03, z0, z1, inward, wall_col);
                        continue;
                    }
                }
            }
            // Bends of the ground, and every 2 m to find what lies beyond.
            let mut ts = probe.breaks(a, b);
            let extra = (len / 2.0).floor() as usize;
            for k in 1..=extra {
                ts.push(k as f32 / (extra + 1) as f32);
            }
            ts.sort_by(|x, y| x.total_cmp(y));
            ts.dedup_by(|x, y| (*x - *y).abs() < 1e-4);
            for w in ts.windows(2) {
                let (p0, p1) = (a.lerp(b, w[0]), a.lerp(b, w[1]));
                let beyond = p0.lerp(p1, 0.5) - inward * 0.3;
                let (f0, f1) = (floor_by(p0), floor_by(p1));
                // What the side meets: a neighbouring cut lot's floor (the
                // higher of the two draws the step), else the drawn ground.
                let (g0, g1) = match index.at(beyond, id).and_then(|o| floors.get(&o)) {
                    Some(next) => {
                        let (n0, n1) = (next.at(p0 - inward * 0.3), next.at(p1 - inward * 0.3));
                        if n0 >= f0 - 0.02 && n1 >= f1 - 0.02 {
                            continue;
                        }
                        (n0.min(f0) - 0.03, n1.min(f1) - 0.03)
                    }
                    None => (probe.height(p0), probe.height(p1)),
                };
                draw_side(&mut earth, &mut walls, (p0, p1), (f0 - 0.03, f1 - 0.03), (g0, g1), inward, bank, wall_col, dark, face);
            }
        }
    }
    (earth, walls)
    })
}

/// [r19-fix3] The top of the pavement at `p` when `p` is on a street's
/// corridor at grade (its road's height and the kerb), else `None`.
fn pavement_beyond(world: &World, p: Vec2) -> Option<f32> {
    let r = Vec2::splat(30.0);
    world
        .roads
        .segments_in_box(p - r, p + r)
        .filter_map(|sid| {
            let s = world.roads.segment(sid);
            if !s.alive || !s.is_street() || s.bridge || s.tunnel || s.viaduct {
                return None;
            }
            let (a, b) = world.roads.segment_points(sid);
            let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
            let d = q.distance(p);
            (d <= s.corridor_half_width() + 0.6).then(|| (d, world.road_height(sid, t) + crate::depth::KERB_H))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map(|(_, z)| z)
}

/// Promenade steps every this many metres along a beach's wall.
const PROMENADE_STEPS_EVERY: f32 = 24.0;

/// [r19-fix3] A beach's promenade wall along its street edge `a`-`b`: a
/// straight face from the sand `f` up to the pavement (`z0` at `a`, `z1`
/// at `b`), a coping along its top, and a flight of steps down onto the
/// sand every [`PROMENADE_STEPS_EVERY`] (one at least on a short edge).
#[allow(clippy::too_many_arguments)]
fn promenade_wall(walls: &mut MeshData, a: Vec2, b: Vec2, f: f32, z0: f32, z1: f32, inward: Vec2, col: [f32; 4]) {
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let out = Vec3::new(inward.x, 0.0, inward.y);
    let len = a.distance(b);
    let dir = (b - a) / len.max(1e-3);
    // The face, into the beach.
    walls.quad_facing([v(a, f), v(b, f), v(b, z1), v(a, z0)], out, col);
    // The coping: a lip a little proud of the pavement.
    let (c0, c1) = (a + inward * 0.3, b + inward * 0.3);
    walls.quad_facing([v(a, z0 + 0.1), v(b, z1 + 0.1), v(c1, z1 + 0.1), v(c0, z0 + 0.1)], Vec3::Y, col);
    walls.quad_facing([v(c0, z0), v(c1, z1), v(c1, z1 + 0.1), v(c0, z0 + 0.1)], out, col);
    // Steps: a flight down from the wall into the sand, 2.4 m wide.
    if len < 6.0 {
        return;
    }
    let n = ((len / PROMENADE_STEPS_EVERY).floor() as usize).max(1);
    let step = |walls: &mut MeshData, at: Vec2, top: f32| {
        let drop = top - f;
        let k = ((drop / 0.18).ceil() as usize).clamp(2, 40);
        let (rise, run, half) = (drop / k as f32, 0.3, 1.2);
        for i in 0..k {
            // Step i: its tread at top - (i + 1) * rise, from the wall out.
            let y = top - (i as f32 + 1.0) * rise;
            let (n0, n1) = (i as f32 * run, (i as f32 + 1.0) * run);
            let (l, r) = (at - dir * half, at + dir * half);
            let (l0, r0, l1, r1) = (l + inward * n0, r + inward * n0, l + inward * n1, r + inward * n1);
            walls.quad_facing([v(l0, y), v(r0, y), v(r1, y), v(l1, y)], Vec3::Y, col);
            walls.quad_facing([v(l1, f), v(r1, f), v(r1, y), v(l1, y)], out, col);
            // The flight's two sides.
            walls.quad_facing([v(l0, f), v(l1, f), v(l1, y), v(l0, y)], -Vec3::new(dir.x, 0.0, dir.y), col);
            walls.quad_facing([v(r0, f), v(r1, f), v(r1, y), v(r0, y)], Vec3::new(dir.x, 0.0, dir.y), col);
        }
    };
    for k in 0..n {
        let s = (k as f32 + 0.5) / n as f32;
        step(walls, a.lerp(b, s), z0 + (z1 - z0) * s);
    }
}

/// One piece of a lot's side from `p0` to `p1` on its edge: between the
/// floor (`f0`, `f1` at its ends) and the ground beyond (`g0`, `g1`), split
/// where they cross; faced into the lot where the ground stands over the floor
/// (a cut bank), out where it lies under it (the lot's fill held up).
#[allow(clippy::too_many_arguments)]
fn draw_side(earth: &mut MeshData, walls: &mut MeshData, (p0, p1): (Vec2, Vec2), (f0, f1): (f32, f32), (g0, g1): (f32, f32), inward: Vec2, bank: [f32; 4], wall: [f32; 4], dark: [f32; 4], face: WallFace) {
    let (d0, d1) = (g0 - f0, g1 - f1);
    if d0.abs() < 0.02 && d1.abs() < 0.02 {
        return;
    }
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let into = Vec3::new(inward.x, 0.0, inward.y);
    if d0 * d1 < 0.0 {
        let s = d0 / (d0 - d1);
        let (x, fx) = (p0.lerp(p1, s), f0 + (f1 - f0) * s);
        draw_side(earth, walls, (p0, x), (f0, fx), (g0, fx), inward, bank, wall, dark, face);
        draw_side(earth, walls, (x, p1), (fx, f1), (fx, g1), inward, bank, wall, dark, face);
        return;
    }
    // Facing into the lot where the ground beyond stands over the floor.
    let hill = d0 + d1 > 0.0;
    let out2 = if hill { inward } else { -inward };
    let out = Vec3::new(out2.x, 0.0, out2.y);
    let tall = d0.abs().max(d1.abs()) >= SIDE_WALL_FROM;
    let m = if tall { &mut *walls } else { &mut *earth };
    let col = if tall { wall } else { bank };
    // A wall holding the hill back tops out a little proud of the ground
    // behind it; one holding the lot up runs a little under the ground in
    // front of it.
    let (e0, e1) = match (tall, hill) {
        (true, true) => (g0 + 0.3, g1 + 0.3),
        (true, false) => (g0 - 0.3, g1 - 0.3),
        _ => (g0, g1),
    };
    if !tall {
        // [r20-scene] (PD2) A step between pads over 5 cm is a cast kerb,
        // not a bank of earth: its face in the walls' concrete a shade
        // paler, and a coping 22 cm wide along its top, on the higher side,
        // 4 cm proud. The earth-coloured face (the ground's colour x 0.7)
        // read as a dark trench cut between the lots wherever two pads met
        // a few centimetres apart (the photographer's pastel-terrace backs).
        if d0.abs().max(d1.abs()) >= 0.05 {
            let kerb = [(wall[0] * 1.12).min(1.0), (wall[1] * 1.12).min(1.0), (wall[2] * 1.1).min(1.0), wall[3]];
            let (t0, t1) = (f0.max(e0) + 0.04, f1.max(e1) + 0.04);
            walls.quad_facing([v(p0, f0.min(e0) - 0.02), v(p1, f1.min(e1) - 0.02), v(p1, t1), v(p0, t0)], out, kerb);
            let (c0, c1) = (p0 - out2 * 0.22, p1 - out2 * 0.22);
            walls.quad_facing([v(p0, t0), v(p1, t1), v(c1, t1), v(c0, t0)], Vec3::Y, kerb);
            return;
        }
        m.quad_facing([v(p0, f0), v(p1, f1), v(p1, e1), v(p0, e0)], out, col);
        return;
    }
    m.quad_facing([v(p0, f0), v(p1, f1), v(p1, e1), v(p0, e0)], out, col);
    // The coping along the wall's top, the wall's thickness behind its
    // face: over the hill side, or as a lip on the lot's edge.
    let (top0, top1) = if hill { (e0, e1) } else { (f0, f1) };
    let (c0, c1) = (p0 - out2 * 0.35, p1 - out2 * 0.35);
    m.quad_facing([v(p0, top0 + 0.12), v(p1, top1 + 0.12), v(c1, top1 + 0.12), v(c0, top0 + 0.12)], Vec3::Y, col);
    m.quad_facing([v(p0, top0), v(p1, top1), v(p1, top1 + 0.12), v(p0, top0 + 0.12)], out, col);
    let _ = into;
    // Weep holes in a chunam face: a row every 1.5 m up, every 2 m along.
    if face == WallFace::Chunam {
        let len = p0.distance(p1);
        let n = (len / 2.0).floor() as i32;
        let dir = (p1 - p0).normalize_or_zero();
        for k in 0..n {
            let s = (k as f32 + 0.5) / n as f32;
            let p = p0.lerp(p1, s) + out2 * 0.02;
            let (g, f) = (e0 + (e1 - e0) * s, f0 + (f1 - f0) * s);
            let (lo, hi) = (f.min(g), f.max(g));
            let mut y = lo + 1.0;
            while y < hi - 0.6 {
                let (q0, q1) = (p - dir * 0.06, p + dir * 0.06);
                m.quad_facing([v(q0, y), v(q1, y), v(q1, y + 0.12), v(q0, y + 0.12)], out, dark);
                y += 1.5;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe's heights are the ground mesh's: at its vertices and inside
    /// its triangles, against the landscape's mesh built at the same cell.
    #[test]
    fn the_probe_reads_the_drawn_ground() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        assert!(w.relief);
        let pal = Palette::default();
        let mesh = crate::terrain::build_landscape_terrain(&w, &pal, LAND_CELL);
        let probe = TerrainProbe::new(&w);
        let mut checked = 0;
        for t in mesh.indices.chunks_exact(3).step_by(97) {
            let p: Vec<Vec3> = t.iter().map(|&i| Vec3::from(mesh.positions[i as usize])).collect();
            let c = (p[0] + p[1] + p[2]) / 3.0;
            let h = probe.height(Vec2::new(c.x, c.z));
            // [r43-land] Out in open country the mesh has gullies cut into it
            // (never raised); the probe is for what stands by ways and lots.
            if crate::terrain::ground_is_open(&w, Vec2::new(c.x, c.z)) {
                assert!(c.y < h + 0.02 && c.y > h - crate::terrain::relief::MAX_DEPTH - 0.02, "open country at ({:.1},{:.1}): mesh {:.2}, probe {h:.2}", c.x, c.z, c.y);
                continue;
            }
            assert!((h - c.y).abs() < 0.02, "triangle centre at ({:.1},{:.1}): mesh {:.2}, probe {h:.2}", c.x, c.z, c.y);
            checked += 1;
        }
        assert!(checked > 100);
    }

    /// [r44-bends] Nowhere does the drawn ground come up through a street: not
    /// in the bends of a road zigzagging over hills, nor where it leaves a
    /// bench or crosses another. (Each piece holding down only the vertices
    /// beside itself left grass over the asphalt there.)
    #[test]
    fn no_grass_comes_up_through_a_street() {
        let landscape = nd_sim::landscape::LandscapeParams { relief: 1.0, ..Default::default() };
        let mut w = World::new(nd_sim::WorldConfig { landscape, ..Default::default() });
        w.economy.treasury = 1.0e9;
        let zigzag = |y: f32| (0..16).map(|k| Vec2::new(k as f32 * 75.0 - 560.0, y + if k % 2 == 0 { 0.0 } else { 65.0 })).collect();
        for points in [zigzag(300.0), zigzag(-420.0), vec![Vec2::new(-200.0, 520.0), Vec2::new(-140.0, -520.0)]] {
            w.add_gesture(nd_sim::Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: nd_sim::roads::RoadKind::Street, elevation: Vec::new(), car_only: None });
        }
        w.implement();
        let probe = TerrainProbe::new(&w);
        let holes = crate::holes::HoleSet::new(crate::holes::ground_holes_with(&w, &probe));
        let piece_by_piece = |i, j| {
            let (h, hold) = probe.beside_streets(i, j);
            h.min(hold)
        };
        // Every meter of them, at the height of the piece nearest there.
        let mut surface = std::collections::BTreeMap::<(i32, i32), (f32, f32, Vec2)>::new();
        for (sid, s) in w.roads.alive_segments() {
            let Some(r) = crate::terrain::street_on_ground(&w, s) else { continue };
            let (a, b) = w.roads.segment_points(sid);
            let (lo, hi) = ((a.min(b) - r).floor(), (a.max(b) + r).ceil());
            for (x, y) in (lo.y as i32..=hi.y as i32).flat_map(|y| (lo.x as i32..=hi.x as i32).map(move |x| (x, y))) {
                let p = Vec2::new(x as f32 + 0.3, y as f32 + 0.7);
                let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
                let off = q.distance(p);
                if off <= r && surface.get(&(x, y)).is_none_or(|&(least, ..)| off < least) {
                    surface.insert((x, y), (off, w.road_height(sid, t), p));
                }
            }
        }
        let shown: Vec<(f32, Vec2)> = surface.values().map(|&(_, z, p)| (z, p)).filter(|&(_, p)| !holes.contains(p)).collect();
        let covered = shown.iter().filter(|&&(z, p)| probe.height_by(p, &piece_by_piece) > z + 0.05).count();
        assert!(shown.len() > 10_000 && covered > 50, "{covered} of {} points covered with each piece alone: too tame a road", shown.len());
        let (over, at) = shown.iter().map(|&(z, p)| (probe.height(p) - z, p)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        assert!(over < 0.05, "the ground lies {over:.2} m over the street at {at}");
    }

    /// [r46-estates] Nor over a railway: through the hills in its shallow
    /// cuttings, and along the foot of plots built up a few meters over it.
    #[test]
    fn no_grass_lies_over_a_railway() {
        use nd_sim::roads::{RoadKind, RAIL_HALF_WIDTH};
        let landscape = nd_sim::landscape::LandscapeParams { relief: 1.0, ..Default::default() };
        let mut w = World::new(nd_sim::WorldConfig { landscape, ..Default::default() });
        w.economy.treasury = 1.0e9;
        let lay = |w: &mut World, kind, lanes: u8, points: [(f32, f32); 2]| {
            w.add_gesture(nd_sim::Gesture::Road { points: points.map(Vec2::from).to_vec(), lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind, elevation: Vec::new(), car_only: None });
        };
        lay(&mut w, RoadKind::Rail, 1, [(-600.0, 300.0), (600.0, 420.0)]);
        lay(&mut w, RoadKind::Street, 1, [(-500.0, 360.0), (500.0, 460.0)]);
        w.implement();
        let probe = TerrainProbe::new(&w);
        let holes = crate::holes::HoleSet::new(crate::holes::ground_holes_with(&w, &probe));
        // The bed under the ground as drawn, and by the ground as built alone.
        let mut over: [Vec<(f32, Vec2)>; 2] = Default::default();
        for (sid, s) in w.roads.alive_segments().filter(|(_, s)| s.is_rail() && !s.bridge && !s.viaduct && !s.tunnel) {
            let (a, b) = w.roads.segment_points(sid);
            let side = (b - a).normalize_or_zero().perp();
            let n = (a.distance(b) / 2.0).ceil() as usize;
            for (k, x) in (0..=n).flat_map(|k| [-1.0, -0.5, 0.0, 0.5, 1.0].map(|x| (k, x * RAIL_HALF_WIDTH))) {
                let t = k as f32 / n as f32;
                let p = a.lerp(b, t) + side * x;
                if p.abs().max_element() < 700.0 && !holes.contains(p) {
                    for (over, z) in over.iter_mut().zip([probe.height(p), probe.height_by(p, &|i, j| probe.graded(i, j).0)]) {
                        over.push((z - w.road_height(sid, t), p));
                    }
                }
            }
        }
        let [drawn, built] = over;
        let covered = |over: &[(f32, Vec2)]| over.iter().filter(|x| x.0 > 0.05).count();
        assert!(drawn.len() > 1000 && covered(&built) > 50, "{} of {} points under the ground as built: too tame a railway", covered(&built), built.len());
        let (most, at) = drawn.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        assert!(most < 0.05, "of {} points {} lie under the grass, by {most:.2} m at {at}", drawn.len(), covered(&drawn));
    }

    /// The area of the triangles of `m` in plan, m2.
    fn area(m: &MeshData) -> f32 {
        let tri = |t: &[u32]| [t[0], t[1], t[2]].map(|i| on(m.positions[i as usize]));
        m.indices.chunks_exact(3).map(tri).map(|[a, b, c]| (b - a).perp_dot(c - a).abs() * 0.5).sum()
    }

    /// [r19-flagsR] (FL16/FL14) On a stepped lot no triangle of its fill has
    /// corners on both sides of the step (it hung between the two pads, a
    /// slope of gravel across the building), and none of the fill is lost.
    #[test]
    fn a_fill_is_cut_along_a_step() {
        use nd_sim::landscape::PadStep;
        let mut m = MeshData::default();
        // (The step ends in a corner of the outline.)
        m.ground_polygon(&[Vec2::new(0.0, 0.0), Vec2::new(12.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 20.0), Vec2::new(0.0, 20.0)], 0.03, [0.2, 0.5, 0.2, 1.0]);
        let step = PadStep { a: Vec2::new(12.0, 0.0), b: Vec2::new(8.0, 20.0), back_dir: Vec2::new(1.0, 0.2).normalize(), back: 7.0 };
        let floor = LotFloor { step: Some(step), ..LotFloor::level(4.0) };
        set_on_floor(&mut m, (0, 0), &floor, 0.0);
        assert!((area(&m) - 600.0).abs() < 0.2, "{} m2 of 600", area(&m));
        let height = |t: &[u32]| [t[0], t[1], t[2]].map(|i| m.positions[i as usize][1]);
        let on_back = m.indices.chunks_exact(3).map(height).inspect(|h| assert!(h.iter().all(|z| *z == h[0]), "a tilted sheet: {h:?}")).filter(|h| h[0] == 7.03).count();
        assert!(on_back > 0 && on_back < m.indices.len() / 3);
        assert!([m.colors.len(), m.uvs.len(), m.normals.len()].iter().all(|n| *n == m.positions.len()));
    }

    /// [r46-estates] On ground graded for a whole estate what is laid lies on
    /// it exactly, in about as many pieces as that has flat ones (it was fifty
    /// to a square of the grid, slivers all of them), edge to edge, and a
    /// fence follows it in a few long ones.
    #[test]
    fn what_is_laid_on_a_slope_lies_on_it_in_few_pieces() {
        use nd_sim::landscape::{Footing, Grade, GradedPlot, GRADE_CELL};
        let corners = |x: f32| vec![Vec2::new(x, 0.0), Vec2::new(x + 30.0, 0.0), Vec2::new(x + 30.0, 40.0), Vec2::new(x, 40.0)];
        let plots: Vec<(Vec<Vec2>, f32)> = [(0.0, 10.0), (30.0, 11.0), (60.0, 12.5)].map(|(x, z)| (corners(x), z)).into();
        let graded: Vec<GradedPlot> = plots.iter().map(|(p, level)| GradedPlot { outline: p, footing: Footing { lot: LotId::default(), at: p[0] + Vec2::new(15.0, 14.0), facing: Vec2::NEG_Y, half: Vec2::new(9.0, 7.0) }, level: *level }).collect();
        let floor = LotFloor { grade: Some(Grade::of(&graded, &[], &[], None)), ..LotFloor::level(11.0) };
        let whole = [Vec2::ZERO, Vec2::new(90.0, 0.0), Vec2::new(90.0, 40.0), Vec2::new(0.0, 40.0)];
        let mut m = MeshData::default();
        m.ground_polygon(&whole, 0.03, [0.2, 0.5, 0.2, 1.0]);
        set_on_floor(&mut m, (0, 0), &floor, 11.0);
        assert!((area(&m) - 3600.0).abs() < 1.0, "{} m2 of 3600", area(&m));
        let mut tilted = 0;
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let mid = (p[0] + p[1] + p[2]) / 3.0;
            let over = mid.y - (floor.at(Vec2::new(mid.x, mid.z)) - 11.0);
            assert!((over - 0.03).abs() < 2e-3, "{over} over the ground at {mid}");
            tilted += usize::from(p.iter().any(|q| (q.y - mid.y).abs() > 0.01));
        }
        // Each edge inside it has a triangle on either side, so no grass
        // takes it for the lawn's border.
        let at = |i: u32| m.positions[i as usize].map(|x| (x * 200.0).round() as i32);
        let mut sides = std::collections::BTreeMap::new();
        for t in m.indices.chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].map(|(a, b)| (at(a), at(b))).into_iter().filter(|(a, b)| a != b) {
                *sides.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        let edge = |p: &[i32; 3]| [0, 18_000].contains(&p[0]) || [0, 8_000].contains(&p[2]);
        let open: Vec<_> = sides.iter().filter(|((a, b), n)| **n != 2 && !(edge(a) && edge(b))).collect();
        assert!(open.is_empty(), "{} edges with one side, {:?}", open.len(), open[0]);
        let cells = 3600.0 / (GRADE_CELL * GRADE_CELL);
        assert!(tilted > 100 && ((m.indices.len() / 3) as f32) < cells * 2.6, "{} triangles, {tilted} of them tilted, on {cells} squares", m.indices.len() / 3);
        // A fence along the middle of it.
        let mut m = MeshData::default();
        let at = |x: f32, y: f32| Vec3::new(x, y, 30.0);
        m.quad_facing([at(1.0, 0.0), at(89.0, 0.0), at(89.0, 2.0), at(1.0, 2.0)], Vec3::Z, [0.4, 0.3, 0.2, 1.0]);
        set_on_floor(&mut m, (0, 0), &floor, 11.0);
        let size: f32 = m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]))).map(|p| (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5).sum();
        assert!((size - 176.0).abs() < 1.0 && m.indices.len() / 3 < 90, "{size} m2 of 176 in {} triangles of fence", m.indices.len() / 3);
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            for q in (0..3).flat_map(|k| (0..=8).map(move |s| (k, s as f32 / 8.0))).map(|(k, s)| p[k].lerp(p[(k + 1) % 3], s)) {
                let over = q.y - (floor.at(Vec2::new(q.x, q.z)) - 11.0);
                assert!(over > -GAP - 1e-3 && over < 2.0 + GAP + 1e-3, "{over} over the ground at {q}");
            }
            // It stands upright, all of one piece.
            assert!((p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z).z > 0.999, "{p:?}");
        }
    }

    /// [r46-estates] Two pieces side by side are cut at the same points of the
    /// edge between them, also where a corner of it lies a hair past a crease
    /// that the edge crosses at a slant.
    #[test]
    fn pieces_side_by_side_are_cut_at_the_same_points() {
        use nd_sim::landscape::{Footing, Grade, GradedPlot};
        let corners = |x: f32| vec![Vec2::new(x, 0.0), Vec2::new(x + 30.0, 0.0), Vec2::new(x + 30.0, 40.0), Vec2::new(x, 40.0)];
        let plots: Vec<(Vec<Vec2>, f32)> = [(0.0, 10.0), (30.0, 12.0)].map(|(x, z)| (corners(x), z)).into();
        let graded: Vec<GradedPlot> = plots.iter().map(|(p, level)| GradedPlot { outline: p, footing: Footing { lot: LotId::default(), at: p[0] + Vec2::new(15.0, 14.0), facing: Vec2::NEG_Y, half: Vec2::new(9.0, 7.0) }, level: *level }).collect();
        let floor = LotFloor { grade: Some(Grade::of(&graded, &[], &[], None)), ..LotFloor::level(11.0) };
        let around = Vec2::new(30.0, 30.0);
        let mut slanted = 0;
        for turn in 0..3 {
            let r = Vec2::from_angle(turn as f32 * 1.1) * 3.0;
            let line = floor.crease(&[around - r, around + r.perp(), around + r]).unwrap();
            let on_line = around - line.across * (around - line.at).dot(line.across);
            for (past, slant) in (1..=30).flat_map(|k| [0.01f32, 0.05, 0.2, 1.0].map(|s| (k as f32 * 1e-4, s))) {
                let a = on_line + line.across * past;
                let b = a + (line.across.perp() - line.across * slant).normalize() * 5.0;
                let cut = |c: Vec2| {
                    let mut m = MeshData::default();
                    m.ground_polygon(&[a, b, c], 0.03, [0.2, 0.5, 0.2, 1.0]);
                    set_on_floor(&mut m, (0, 0), &floor, 11.0);
                    let along = |p: Vec2| ((p - a).perp_dot((b - a) / 5.0).abs() < 1e-4).then(|| (p - a).dot(b - a) / 25.0);
                    let mut at: Vec<f32> = m.indices.iter().filter_map(|i| along(on(m.positions[*i as usize]))).collect();
                    at.sort_by(f32::total_cmp);
                    at.dedup_by(|x, y| (*x - *y).abs() < 1e-3);
                    at
                };
                let mid = a.lerp(b, 0.5);
                let (before, beyond) = (cut(mid - line.across * 1.5), cut(mid + line.across * 1.5));
                assert!(before.len() == beyond.len() && before.iter().zip(&beyond).all(|(x, y)| (x - y).abs() < 2e-3), "{past} past the line, falling {slant}: {before:?} and {beyond:?}");
                slanted += usize::from(before.len() > 2);
            }
        }
        assert!(slanted > 100, "{slanted} edges cut");
    }

    fn built_demo() -> World {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let empty: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.park.is_none()).map(|(id, _)| id).collect();
        for l in empty {
            w.build_on(l);
        }
        w
    }

    /// [r15-hillside] Every lot whose drawn ground leaves its floor is cut
    /// out of the ground mesh: no triangle of the mesh is left inside one,
    /// and every lot left in the mesh has its ground within a hair of its
    /// floor at every vertex near it.
    #[test]
    fn hillside_lots_are_cut_out_of_the_ground_mesh() {
        let w = built_demo();
        let pal = Palette::default();
        let probe = TerrainProbe::new(&w);
        let cut = cut_lots_with(&w, &probe);
        assert!(cut.len() >= 5, "lots cut: {}", cut.len());
        let index = LotIndex::new(&w, &cut);
        let mesh = crate::terrain::build_landscape_terrain(&w, &pal, LAND_CELL);
        let mut left = 0;
        for t in mesh.indices.chunks_exact(3) {
            let p: Vec<Vec2> = t.iter().map(|&i| Vec2::new(mesh.positions[i as usize][0], mesh.positions[i as usize][2])).collect();
            let c = (p[0] + p[1] + p[2]) / 3.0;
            if (p[1] - p[0]).perp_dot(p[2] - p[0]).abs() < 0.02 {
                continue;
            }
            // Well inside a cut lot (not a sliver along its edge).
            if let Some(id) = index.at(c, LotId::default()) {
                let l = &w.lots[id];
                let edge = (0..l.polygon.len()).map(|k| nd_sim::geom::project_on_segment(c, l.polygon[k], l.polygon[(k + 1) % l.polygon.len()]).1.distance(c)).fold(f32::MAX, f32::min);
                if edge > 0.05 {
                    left += 1;
                }
            }
        }
        assert_eq!(left, 0, "ground triangles left inside cut lots");
        // A lot not cut: its ground stands within `CUT_FROM` of its floor.
        let cut: std::collections::HashSet<LotId> = cut.into_iter().collect();
        for (id, l) in w.lots.iter() {
            let Some(LotFloor { pad, step, .. }) = lot_floor(&w, id) else { continue };
            if cut.contains(&id) || l.polygon.len() < 3 || l.park.is_some() || step.is_some() {
                continue;
            }
            for v in &l.polygon {
                assert!((probe.height(*v) + 0.08 - pad).abs() <= CUT_FROM + 1e-3, "lot {id:?} left in the mesh off its floor at {v:?}");
            }
        }
    }

    /// [r15-hillside] A lot's side runs from its floor exactly to the ground
    /// beyond at both ends, split where the two cross (a bank face into the
    /// lot where the hill stands over it, a wall face out where the lot
    /// stands over the drop), and a tall side is a wall, not earth.
    #[test]
    fn a_lots_side_meets_the_ground_at_both_ends() {
        let (mut earth, mut walls) = (MeshData::default(), MeshData::default());
        let (p0, p1) = (Vec2::new(0.0, 0.0), Vec2::new(8.0, 0.0));
        let inward = Vec2::new(0.0, 1.0);
        draw_side(&mut earth, &mut walls, (p0, p1), (10.0, 10.0), (14.0, 6.0), inward, [1.0; 4], [0.5, 0.5, 0.5, 1.0], [0.1, 0.1, 0.1, 1.0], WallFace::Concrete);
        assert!(earth.positions.is_empty(), "a 4 m side is a wall");
        let span = |x: f32| {
            walls.positions.iter().filter(|p| (p[0] - x).abs() < 1e-3 && p[2].abs() < 1e-3).fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])))
        };
        let (lo0, hi0) = span(0.0);
        assert!(lo0 <= 10.0 + 1e-3 && hi0 >= 14.0, "at the hill end: {lo0}..{hi0}");
        let (lo1, hi1) = span(8.0);
        assert!(lo1 <= 6.0 && hi1 >= 10.0 - 1e-3, "at the drop end: {lo1}..{hi1}");
        // Where they cross (the middle) the side closes to the floor (less
        // the wall's lip over the ground and its coping).
        let (lo_m, hi_m) = span(4.0);
        assert!(lo_m >= 9.6 && hi_m <= 10.5, "at the crossing: {lo_m}..{hi_m}");
        // [r20-scene] (PD2) A small step is a kerb with a coping on its
        // higher side (it was an earth face, read as a dark trench); a
        // step of a few centimetres stays an earth face.
        let (mut earth, mut walls) = (MeshData::default(), MeshData::default());
        draw_side(&mut earth, &mut walls, (p0, p1), (10.0, 10.0), (10.4, 10.6), inward, [1.0; 4], [0.5; 4], [0.1; 4], WallFace::Stone);
        assert!(earth.positions.is_empty() && !walls.positions.is_empty(), "a 0.4-0.6 m step is a kerb");
        let top = walls.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!((top - 10.64).abs() < 1e-3, "the coping stands 4 cm over the higher side: {top}");
        assert!(walls.positions.iter().any(|p| p[2] < -0.2), "the coping lies on the higher ground beyond the lot");
        let (mut earth, mut walls) = (MeshData::default(), MeshData::default());
        draw_side(&mut earth, &mut walls, (p0, p1), (10.0, 10.0), (10.03, 10.04), inward, [1.0; 4], [0.5; 4], [0.1; 4], WallFace::Stone);
        assert!(walls.positions.is_empty() && !earth.positions.is_empty(), "a 3 cm step stays earth");
    }

    /// [r19-fix3] A beach's promenade wall is one straight face from the
    /// sand to the pavement (no saw-tooth), with a flight of steps down
    /// every 24 m, each step lower and further out onto the sand.
    #[test]
    fn a_beach_promenade_is_a_straight_wall_with_steps() {
        let (a, b, inward) = (Vec2::new(0.0, 0.0), Vec2::new(60.0, 0.0), Vec2::new(0.0, -1.0));
        let mut walls = MeshData::default();
        promenade_wall(&mut walls, a, b, 1.2, 3.6, 3.8, inward, [0.5; 4]);
        // The face: its four corners on the edge line, the sand to the pavement.
        let face = &walls.positions[..4];
        assert!(face.iter().all(|p| p[2].abs() < 1e-4), "{face:?}");
        let tops: Vec<f32> = face.iter().map(|p| p[1]).collect();
        assert!(tops.contains(&3.6) && tops.contains(&3.8) && tops.iter().filter(|&&y| (y - 1.2).abs() < 1e-4).count() == 2, "{tops:?}");
        // Two flights on a 60 m edge, stepping down onto the sand.
        let treads: Vec<[f32; 3]> = walls.positions.iter().copied().filter(|p| p[2] < -0.05 && p[1] > 1.2 + 1e-3 && p[1] < 3.55).collect();
        let lowest = treads.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let furthest = treads.iter().map(|p| -p[2]).fold(0.0, f32::max);
        assert!(lowest < 1.5 && furthest > 3.0, "steps reach the sand: lowest {lowest} furthest {furthest}");
        let near = |x: f32| treads.iter().any(|p| (p[0] - x).abs() < 1.3);
        assert!(near(15.0) && near(45.0) && !near(30.0), "a flight every 24 m");
    }
}
