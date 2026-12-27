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
use nd_sim::{LotId, SegmentId, World};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

mod seams;
pub(crate) use seams::Seams;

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
    on_mesh: OnceLock<Vec<LotId>>,
    lot_index: OnceLock<LotIndex>,
    seams: OnceLock<Arc<Seams>>,
    cut_shore: OnceLock<Vec<crate::water_edge::ShorePiece>>,
}

const BLOCK: usize = 64;

/// How far apart the points are at which the ground is looked at under a
/// street, and how far under it stays there (the asphalt lies a little over
/// the street's height), meters.
const LOOKS: f32 = 2.0;
const UNDER_STREET: f32 = 0.03;
/// How far under a way the floor of its cut lies at the lowest.
const UNDER_WAYS: f32 = 0.05;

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
            if let Some(r) = crate::terrain::way_on_ground(world, s) {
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
        Self { world, cell, half, reach, paved, max_reach, holds, cache, blocks, cut_ways: OnceLock::new(), uncut: OnceLock::new(), coast: OnceLock::new(), cut_lots: OnceLock::new(), on_mesh: OnceLock::new(), lot_index: OnceLock::new(), seams: OnceLock::new(), cut_shore: OnceLock::new() }
    }

    /// Does way `sid` stand in a bench on a hillside (its verges reach to the walls)?
    pub(crate) fn benched(&self, sid: nd_sim::SegmentId) -> bool {
        self.holds.get(sid.0 as usize) == Some(&Some(nd_sim::landscape::Hold::Bench))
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

    fn lot_index(&self) -> &LotIndex {
        self.lot_index.get_or_init(|| LotIndex::new(self.world, self.cut_lots()))
    }

    /// The strips between them that are cut out as well.
    pub(crate) fn seams(&self) -> &Arc<Seams> {
        self.seams.get_or_init(|| Arc::new(Seams::between(self)))
    }

    /// The floor at `p` of the lot cut out of the ground there, other than
    /// `but` (a strip mine's pit counts as none: its hole is its own), or of
    /// the strip between such lots.
    pub(crate) fn lot_floor_at(&self, p: Vec2, but: Option<LotId>) -> Option<f32> {
        let index = self.lot_index();
        match index.at(self.world, p, but) {
            Some(id) => Some(index.floors[&id].at(p)),
            None => self.seams().floor_at(p),
        }
    }

    /// [r45-homes] What the ways take of the ground from `lo` to `hi`, in
    /// convex pieces: their cuts, and the bands of those that lie on it.
    fn ways_on(&self, lo: Vec2, hi: Vec2) -> Vec<Vec<Vec2>> {
        let cuts = self.cut_ways();
        let cut = cuts.near((lo, hi)).into_iter().map(|k| cuts.holes[k as usize].clone());
        let bands = self.streets_near((lo + hi) * 0.5, lo.distance(hi) * 0.5, &self.paved).map(|(_, a, b, reach)| {
            let side = (b - a).normalize_or_zero().perp() * reach;
            vec![a - side, b - side, b + side, a + side]
        });
        cut.chain(bands).collect()
    }

    /// [r45-homes] Where the ground is cut out for ways: the lowest that is
    /// drawn there, the floor and the verges beside them lying at their height
    /// or that of a lower one.
    pub(crate) fn way_floor_at(&self, p: Vec2) -> Option<f32> {
        self.way_under(p).map(|sid| self.floor_of(sid, p))
    }

    /// The floor of `sid`'s cut beside `p`.
    fn floor_of(&self, sid: SegmentId, p: Vec2) -> f32 {
        let (a, b) = self.world.roads.segment_points(sid);
        self.world.road_height(sid, nd_sim::roads::project_on_segment(p, a, b).0) - UNDER_WAYS
    }

    /// The way whose floor that is.
    fn way_under(&self, p: Vec2) -> Option<SegmentId> {
        /// More than any way's band is wide, and what it may be off at a corner.
        const FAR: f32 = 40.0;
        const SLACK: f32 = 2.0;
        if !self.cut_ways().contains(p) {
            return None;
        }
        let (w, r) = (self.world, Vec2::splat(FAR));
        let beside = w.roads.segments_in_box(p - r, p + r).filter_map(|sid| {
            let k = sid.0 as usize;
            let reach = self.holds[k].map_or(self.paved[k], |h| nd_sim::landscape::held_band(w.roads.segment(sid), h).0);
            let (a, b) = w.roads.segment_points(sid);
            let (_, q) = nd_sim::roads::project_on_segment(p, a, b);
            (q.distance(p) < reach + SLACK).then(|| (sid, self.floor_of(sid, p)))
        });
        beside.min_by(|a, b| a.1.total_cmp(&b.1)).map(|w| w.0)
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
            (self.hill(p).unwrap_or_else(|| w.ground_height(p)) - 0.08, hold)
        })
    }

    /// [r45-homes] How high the hill lies at grid vertex `p`, where the ground
    /// is held at the floor of a lot walled into it. The lot is cut out of the
    /// mesh, its floor and walls drawn by themselves; with a corner of a cell
    /// at that floor, the land outside rose and fell along the walls from cell
    /// to cell, and their tops with it. None within a cell of a way, or of
    /// what lies on the mesh itself.
    fn hill(&self, p: Vec2) -> Option<f32> {
        /// More than any way's band is wide.
        const FAR: f32 = 40.0;
        let w = self.world;
        let (lot, z) = w.ground.hill_at_terrace(&w.landscape, p)?;
        let around = self.cell * std::f32::consts::SQRT_2;
        let beside = |id: &LotId| {
            w.lots.get(*id).is_some_and(|l| {
                let (lo, hi) = nd_sim::geom::bounds(&l.polygon);
                p.cmpge(lo - around).all() && p.cmple(hi + around).all() && (l.contains(p) || nd_sim::geom::distance_to_outline(p, &l.polygon) < around)
            })
        };
        if self.on_mesh().iter().any(|id| *id == lot || beside(id)) {
            return None;
        }
        let r = Vec2::splat(around + FAR);
        let by_way = w.roads.segments_in_box(p - r, p + r).any(|sid| {
            let k = sid.0 as usize;
            let out = self.holds[k].map_or(self.paved[k], |h| nd_sim::landscape::held_band(w.roads.segment(sid), h).0);
            let (a, b) = w.roads.segment_points(sid);
            nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < out + around
        });
        (!by_way).then_some(z)
    }

    /// The lots that are never cut out of the mesh and lie on it as it is: the
    /// parks, and the plots of strip mines (`crate::holes`). Nature parks have
    /// no floor the ground is held at.
    fn on_mesh(&self) -> &[LotId] {
        self.on_mesh.get_or_init(|| {
            let parks = self.world.lots.iter().filter(|(id, l)| lies_on_mesh(self.world, *id, l) && !l.shore.nature).map(|(id, _)| id);
            parks.chain(crate::holes::holed_lots(self.world)).collect()
        })
    }

    /// [r44-bends] How much farther down grid vertex (i, j) goes so that no
    /// triangle around it comes up through a street. A piece holds down only
    /// what lies beside itself, so in a bend, at the foot of a ramp, or where
    /// a street leaves its bench, the grass between two vertices lay over the
    /// asphalt. ([r45-raised] A track or a footpath holds down nothing beside
    /// itself, so it needs this all along: half the tracks of a hilly city
    /// lay under the grass.) Each point of a way found covered asks the
    /// corners of the triangle over it down, each by its share there; a
    /// vertex goes by the most it is asked.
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
    let own = site_of(world, id)?;
    if own == id { world.ground.floor(id) } else { Some(LotFloor::level(*world.ground.pads.get(&own)?)) }
}

/// The lot whose pad lot `id` lies at: its own, or its building's on a site
/// merged from several plots.
fn site_of(world: &World, id: LotId) -> Option<LotId> {
    Some(world.lots.get(id)?.building.and_then(|b| world.buildings.get(b)).map_or(id, |b| b.lot))
}

/// [r45-homes] The sim's own walls that are drawn. Not those of a plot merged
/// into another's site: they stand at the pad it had to itself, and its garden
/// hung in the air meters over them.
pub(crate) fn standing_walls(world: &World) -> impl Iterator<Item = &nd_sim::landscape::Retaining> {
    world.ground.retaining.iter().filter(|r| site_of(world, r.lot) == Some(r.lot))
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
    set_down(m, from, floor, base, FOOT);
}

/// [r46-parks] A park's drawing set on the ground it shares with the park's
/// other lots, heights counted from `base`: its meshes and all that is kept
/// beside them. The tall things too go with the ground under them: they stand
/// on level parts of it.
pub fn settle(g: &mut crate::Geometry, floor: &LotFloor, base: f32) {
    for (_, m) in g.meshes_mut() {
        set_down(m, (0, 0), floor, base, f32::INFINITY);
    }
    crate::terrain::move_places(g, |p| floor.at(p) - base);
}

/// The ground lot `id` shares with the other lots of a park, if it does.
pub fn park_floor(world: &World, id: LotId) -> Option<LotFloor> {
    let park = |l: &nd_sim::Lot| l.building.and_then(|b| world.buildings.get(b)).is_none_or(|b| b.plot.housing.is_none());
    lot_floor(world, id).filter(|f| f.grade.is_some() && world.lots.get(id).is_some_and(park))
}

/// `foot`: how high what goes wholly with the ground under it reaches.
fn set_down(m: &mut MeshData, from: (usize, usize), floor: &LotFloor, base: f32, foot: f32) {
    let (verts, first) = from;
    if floor.step.is_some() || floor.grade.as_ref().is_some_and(|g| !g.is_level()) {
        for t in m.indices.split_off(first).chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
            let laid = p.iter().all(|q| q[1] <= LAID && (q[1] - p[0][1]).abs() < 1e-3);
            if laid || floor.step.is_some() {
                lay(m, t.to_vec(), floor);
            } else {
                bend(m, [t[0], t[1], t[2]], floor, foot);
            }
        }
    }
    for k in verts..m.positions.len() {
        let p = m.positions[k];
        let share = if p[1] <= foot { 1.0 } else { 1.0 - ((p[1] - foot) / (RIGID - foot)).clamp(0.0, 1.0) };
        m.positions[k][1] += floor.pad - base + (floor.at(on(p)) - floor.pad) * share;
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
fn bend(m: &mut MeshData, t: [u32; 3], floor: &LotFloor, foot: f32) {
    let edges = [0, 1, 2].map(|k| bent_edge(m, t[k], t[(k + 1) % 3], floor, foot));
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
fn bent_edge(m: &mut MeshData, i: u32, j: u32, floor: &LotFloor, foot: f32) -> Vec<u32> {
    let (p, q) = (m.positions[i as usize], m.positions[j as usize]);
    let Some(g) = floor.grade.as_ref().filter(|_| p[1] <= foot && (p[1] - q[1]).abs() < 1e-3) else { return Vec::new() };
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

/// Does lot `id` lie on the ground mesh as it is? A park nobody has built on
/// yet does, but for [r46-parks] one that has its own ground with the park's
/// other lots.
pub fn lies_on_mesh(world: &World, id: LotId, l: &nd_sim::Lot) -> bool {
    l.building.is_none() && l.park.is_some() && !world.ground.graded.contains_key(&id)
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
    if l.polygon.len() < 3 || lies_on_mesh(world, id, l) || l.shore.nature {
        return false;
    }
    let Some(floor) = lot_floor(world, id) else { return false };
    if world.beach_steps(id).is_some() {
        return true;
    }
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
/// triangles (the holes must be convex), and the strips between lots that go
/// with them (`seams`).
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
    out.extend(probe.seams().list.iter().map(|s| s.outline.clone()));
    out
}

/// Cut lots by square of 32 m, to find the one beyond an edge, and the floor
/// of each.
struct LotIndex {
    bins: HashMap<(i32, i32), Vec<LotId>>,
    floors: HashMap<LotId, LotFloor>,
}

impl LotIndex {
    fn new(world: &World, ids: &[LotId]) -> Self {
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
        Self { bins, floors: ids.iter().filter_map(|&id| lot_floor(world, id).map(|f| (id, f))).collect() }
    }

    fn at(&self, world: &World, p: Vec2, but: Option<LotId>) -> Option<LotId> {
        let key = ((p.x / 32.0).floor() as i32, (p.y / 32.0).floor() as i32);
        self.bins.get(&key)?.iter().copied().find(|&o| Some(o) != but && world.lots.get(o).is_some_and(|l| l.contains(p)))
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

/// How far beside an edge is looked for a strip between lots, m: closer than
/// for the next lot, or a thin one would be jumped over.
const BESIDE: f32 = 0.02;

/// Where the side along the edge from `a` to `b` of a cut starts anew (0 and 1
/// included): at each bend of the ground, and where something else lies beyond
/// (`next_to` a place along it).
fn side_parts<K: PartialEq>(probe: &TerrainProbe, a: Vec2, b: Vec2, next_to: impl Fn(f32) -> K) -> Vec<f32> {
    // Bends of the ground, and every 2 m to find what lies beyond.
    let mut ts = probe.breaks(a, b);
    let extra = (a.distance(b) / 2.0).floor() as usize;
    ts.extend((1..=extra).map(|k| k as f32 / (extra + 1) as f32));
    ts.extend(probe.seams().corners_on(a, b));
    ts.sort_by(f32::total_cmp);
    let starts: Vec<f32> = ts
        .windows(2)
        .filter(|w| next_to(w[0]) != next_to(w[1]))
        .map(|w| {
            let (mut same, mut other) = (w[0], w[1]);
            for _ in 0..12 {
                let mid = (same + other) * 0.5;
                *if next_to(mid) == next_to(w[0]) { &mut same } else { &mut other } = mid;
            }
            other
        })
        .collect();
    ts.extend(starts);
    ts.sort_by(f32::total_cmp);
    ts.dedup_by(|x, y| (*x - *y).abs() < 1e-4);
    ts
}

/// [r44-ground] [`lot_ground`] in squares `side` meters wide, by the lots'
/// centers, drawn on several threads.
pub fn lot_ground_cells(palette: &Palette, probe: &TerrainProbe, side: f32) -> Vec<(MeshData, MeshData)> {
    let world = probe.world;
    let ids = probe.cut_lots();
    let ground = rgba(mul(palette.ground, 0.9));
    let bank = rgba(mul(palette.ground, 0.7));
    let (index, seams) = (probe.lot_index(), probe.seams());
    let mut walls_of: HashMap<LotId, Vec<&nd_sim::landscape::Retaining>> = HashMap::new();
    for r in standing_walls(world) {
        walls_of.entry(r.lot).or_default().push(r);
    }
    let mut seams_of: HashMap<LotId, Vec<usize>> = HashMap::new();
    for (k, s) in seams.list.iter().enumerate() {
        seams_of.entry(s.lot).or_default().push(k);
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
        let (Some(lot), Some(floor)) = (world.lots.get(id), index.floors.get(&id)) else { continue };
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
        // [r45-crowd] A beach's steps, where the people in the sim climb them.
        let steps = world.beach_steps(id);
        if let Some(s) = &steps {
            beach_steps(&mut walls, s, wall_col);
        }
        for (a, b) in nd_sim::landscape::lot_edges(&lot.polygon, floor.step.as_ref()) {
            let len = a.distance(b);
            if len < 0.05 {
                continue;
            }
            let mid = a.lerp(b, 0.5);
            // (Beside a step the edge lies on one side of it.)
            let floor_by = |p: Vec2| floor.at(if floor.step.is_some() { mid } else { p });
            let f = floor_by(mid);
            // The sim's own wall along this edge is drawn by
            // `terrain::retaining_walls`: all of it where it holds the hill
            // back, else up to the lot's floor.
            let wall = walls_of.get(&id).and_then(|v| v.iter().find(|r| nd_sim::geom::project_on_segment(mid, r.a, r.b).1.distance(mid) < 0.05));
            if wall.is_some_and(|r| r.holds_back) {
                continue;
            }
            let d = (b - a) / len;
            let inward = if ccw { Vec2::new(-d.y, d.x) } else { Vec2::new(d.y, -d.x) };
            // [r19-beach left, r19-fix3] A public beach lies at the water,
            // under its street: along the street the drop is a straight
            // promenade wall from the pavement's height, with steps down
            // to the sand at its door. Read off the coarse ground mesh
            // beyond, it was an 8 m saw-tooth of earth.
            if lot.shore.beach {
                let door = steps.as_ref().filter(|s| nd_sim::geom::project_on_segment(s.a, a, b).1.distance(s.a) < 0.05).map(|s| (s.a, s.za));
                let top = |p: Vec2| world.promenade_top(p - inward * 0.3).or(door.map(|d| d.1));
                if let (Some(z0), Some(z1)) = (top(a), top(b)) {
                    if z0.min(z1) > f + nd_sim::shore::PROMENADE_FROM || door.is_some() {
                        promenade_wall(&mut walls, (a, z0), (b, z1), door, f - 0.03, inward, wall_col);
                        continue;
                    }
                }
            }
            // [r45-homes] And where another floor (the next lot's, or a step
            // in it) or the cut for a way starts beyond. ([r47-small] Or for the next
            // way: around a corner of a street on a slope its floor is the lower one's.)
            let next_to = |t: f32| {
                let q = a.lerp(b, t) - inward * 0.3;
                if let Some(strip) = seams.at(a.lerp(b, t) - inward * BESIDE, None) {
                    return (Some(strip), None, None);
                }
                // (By the lot and the side of its step: on a slope the floor is
                // another at every point.)
                let next = index.at(world, q, Some(id)).map(|o| (o, index.floors[&o].step.map(|s| s.pad_at(q, index.floors[&o].pad))));
                (None, next, probe.way_under(q))
            };
            for w in side_parts(probe, a, b, next_to).windows(2) {
                let (p0, p1) = (a.lerp(b, w[0]), a.lerp(b, w[1]));
                let beyond = p0.lerp(p1, 0.5) - inward * 0.3;
                let (f0, f1) = (floor_by(p0), floor_by(p1));
                // What the side meets: a neighboring cut lot's floor (the
                // higher of the two draws the step), the floor of a way's cut,
                // else the drawn ground. ([r45-homes] The mesh is not drawn
                // where it is cut out: a side that ended on it over a lower
                // cut had the sky under it.) A strip between lots draws no side
                // to either of them.
                let strip = seams.at(p0.lerp(p1, 0.5) - inward * BESIDE, None);
                let over_strip = strip.map(|k| [p0, p1].map(|p| seams.list[k].floor.at(p) - 0.03).into());
                let next = || match index.at(world, beyond, Some(id)).map(|o| &index.floors[&o]) {
                    Some(next) => {
                        let (n0, n1) = (next.at(p0 - inward * 0.3), next.at(p1 - inward * 0.3));
                        (n0 < f0 - 0.02 || n1 < f1 - 0.02).then(|| (n0.min(f0) - 0.03, n1.min(f1) - 0.03))
                    }
                    None => Some(match probe.way_under(beyond) {
                        Some(way) => [p0, p1].map(|p| probe.floor_of(way, p - inward * 0.3)).into(),
                        None => (probe.height(p0), probe.height(p1)),
                    }),
                };
                let Some((g0, g1)) = over_strip.or_else(next) else { continue };
                // ([r45-homes] For a part of a long edge the hill may stand over
                // the wall that holds the lot up along the rest.)
                let (g0, g1) = if wall.is_some() { (g0.max(f0 - 0.03), g1.max(f1 - 0.03)) } else { (g0, g1) };
                draw_side(&mut earth, &mut walls, (p0, p1), (f0 - 0.03, f1 - 0.03), (g0, g1), inward, bank, wall_col, dark, face);
            }
        }
        // [r45-homes] The strips its floor goes on over, and where one ends.
        for &k in seams_of.get(&id).into_iter().flatten() {
            let seams::Seam { outline, floor, .. } = &seams.list[k];
            let from = (earth.positions.len(), earth.indices.len());
            earth.ground_polygon(outline, -0.03, ground);
            set_on_floor(&mut earth, from, floor, 0.0);
            for (i, &a) in outline.iter().enumerate() {
                let b = outline[(i + 1) % outline.len()];
                let inward = (b - a).normalize_or_zero().perp();
                let beside = |p: Vec2| p - inward * BESIDE;
                let next_to = |t: f32| {
                    let q = beside(a.lerp(b, t));
                    (index.at(world, q, None), seams.at(q, Some(k)), probe.way_under(q))
                };
                for w in side_parts(probe, a, b, next_to).windows(2) {
                    let ends = [a.lerp(b, w[0]), a.lerp(b, w[1])];
                    let q = beside(ends[0].lerp(ends[1], 0.5));
                    if index.at(world, q, None).is_some() {
                        continue;
                    }
                    let own = ends.map(|p| floor.at(p));
                    let next = match (seams.at(q, Some(k)), probe.way_under(q)) {
                        // (The higher of two draws the step.)
                        (Some(o), _) => {
                            let next = ends.map(|p| seams.list[o].floor.at(p));
                            if next[0] >= own[0] - 0.02 && next[1] >= own[1] - 0.02 {
                                continue;
                            }
                            [next[0].min(own[0]) - 0.03, next[1].min(own[1]) - 0.03]
                        }
                        (_, Some(way)) => ends.map(|p| probe.floor_of(way, beside(p))),
                        _ => ends.map(|p| probe.height(p)),
                    };
                    draw_side(&mut earth, &mut walls, ends.into(), own.map(|f| f - 0.03).into(), next.into(), inward, bank, wall_col, dark, face);
                }
            }
        }
    }
    (earth, walls)
    })
}

/// How far a promenade's coping goes down behind the sidewalk's edge, m: the
/// edge of the lot and that of the sidewalk are not one line to the
/// centimeter, and through what is left between them one sees its side.
const COPING_FOOT: f32 = 0.4;

/// [r19-fix3] A beach's promenade wall along its street edge `a`-`b`, each
/// with the top of the sidewalk there: a straight face from the sand `f` up
/// to the sidewalk, and a coping along its top, open at the lot's `door`
/// (with the sidewalk's height) if that is on this edge.
fn promenade_wall(walls: &mut MeshData, a: (Vec2, f32), b: (Vec2, f32), door: Option<(Vec2, f32)>, f: f32, inward: Vec2, col: [f32; 4]) {
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let out = Vec3::new(inward.x, 0.0, inward.y);
    let dir = (b.0 - a.0).normalize_or_zero();
    // [r45-crowd] Its ends, and the two sides of the door.
    let mut line = vec![a];
    if let Some((p, z)) = door {
        line.extend([-1.0, 1.0].map(|k| (p + dir * k * nd_sim::walk::BEACH_STEPS_HALF, z)));
    }
    line.push(b);
    for (k, w) in line.windows(2).enumerate() {
        let ((p, y0), (q, y1)) = (w[0], w[1]);
        // The face, into the beach.
        walls.quad_facing([v(p, f), v(q, f), v(q, y1), v(p, y0)], out, col);
        if door.is_some() && k == 1 {
            continue;
        }
        // The coping: a lip a little proud of the sidewalk. ([r46-fix] Closed
        // on every side, and toward the street down behind the sidewalk's
        // edge: with a top and a face to the beach alone it hung in the air
        // beside the sidewalk, the bare ground in sight under it.)
        let (c0, c1) = (p + inward * 0.3, q + inward * 0.3);
        walls.quad_facing([v(p, y0 + 0.1), v(q, y1 + 0.1), v(c1, y1 + 0.1), v(c0, y0 + 0.1)], Vec3::Y, col);
        walls.quad_facing([v(p, y0), v(q, y1), v(c1, y1), v(c0, y0)], -Vec3::Y, col);
        walls.quad_facing([v(c0, y0), v(c1, y1), v(c1, y1 + 0.1), v(c0, y0 + 0.1)], out, col);
        walls.quad_facing([v(p, y0 - COPING_FOOT), v(q, y1 - COPING_FOOT), v(q, y1 + 0.1), v(p, y0 + 0.1)], -out, col);
        let along = Vec3::new(dir.x, 0.0, dir.y);
        for (e, c, y, k) in [(p, c0, y0, -1.0), (q, c1, y1, 1.0)] {
            walls.quad_facing([v(e, y), v(c, y), v(c, y + 0.1), v(e, y + 0.1)], along * k, col);
        }
    }
}

/// [r45-crowd] The steps down to a beach (`World::beach_steps`): each tread
/// where a foot is set, the block of them closed at the front and the sides.
fn beach_steps(walls: &mut MeshData, s: &nd_sim::walk::Flight, col: [f32; 4]) {
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let (n, rise, tread) = s.steps();
    let inward = (s.b - s.a).normalize_or_zero();
    let side = inward.perp();
    let (out, right) = (Vec3::new(inward.x, 0.0, inward.y), Vec3::new(side.x, 0.0, side.y));
    let foot = s.zb - 0.03;
    // (The last step is down on to the sand.)
    for i in 0..n.saturating_sub(1) {
        let y = s.za - (i as f32 + 1.0) * rise;
        let (near, far) = (s.a + inward * (i as f32 * tread), s.a + inward * ((i + 1) as f32 * tread));
        let at = |p: Vec2, k: f32| p + side * k * nd_sim::walk::BEACH_STEPS_HALF;
        walls.quad_facing([v(at(near, -1.0), y), v(at(near, 1.0), y), v(at(far, 1.0), y), v(at(far, -1.0), y)], Vec3::Y, col);
        walls.quad_facing([v(at(far, -1.0), foot), v(at(far, 1.0), foot), v(at(far, 1.0), y), v(at(far, -1.0), y)], out, col);
        // The flight's two sides.
        for k in [-1.0, 1.0] {
            walls.quad_facing([v(at(near, k), foot), v(at(far, k), foot), v(at(far, k), y), v(at(near, k), y)], right * k, col);
        }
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
        let (looked, covered, over, at) = ground_over_ways(&w);
        assert!(looked > 10_000 && covered > 50, "{covered} of {looked} points covered with each piece alone: too tame a road");
        assert!(over < 0.05, "the ground lies {over:.2} m over the street at {at}");
    }

    /// [r45-raised] Nor over a track or a footpath: half of the tracks in a
    /// hilly city ran under the grass, and the odd flight of stairs. (The
    /// grass runs straight between points 8 m apart, and the land beside a
    /// way rises 2 m in 5.)
    #[test]
    fn no_grass_comes_up_through_a_track_or_a_footpath() {
        let landscape = nd_sim::landscape::LandscapeParams { relief: 1.0, ..Default::default() };
        let mut w = World::new(nd_sim::WorldConfig { landscape, ..Default::default() });
        w.economy.treasury = 1.0e9;
        let wave = |y: f32| (0..16).map(|k| Vec2::new(k as f32 * 75.0 - 560.0, y + if k % 4 < 2 { 0.0 } else { 40.0 })).collect::<Vec<_>>();
        use nd_sim::roads::RoadKind::{Path, Rail};
        for (kind, points) in [(Rail, wave(300.0)), (Rail, wave(-420.0)), (Path, wave(100.0)), (Path, wave(-200.0))] {
            w.add_gesture(nd_sim::Gesture::Road { points, lanes_fwd: 0, lanes_bwd: 0, curved: false, kind, elevation: Vec::new(), car_only: None });
        }
        w.implement();
        for rail in [true, false] {
            let laid: f32 = w.roads.alive_segments().filter(|(_, s)| s.is_rail() == rail && !s.is_street()).map(|(s, _)| w.roads.segment_points(s)).map(|(a, b)| a.distance(b)).sum();
            assert!(laid > 1500.0, "only {laid} m of {} laid", if rail { "track" } else { "path" });
        }
        let (looked, covered, over, at) = ground_over_ways(&w);
        assert!(looked > 5_000 && covered > 500, "{covered} of {looked} points covered with no press: too tame a land");
        assert!(over < 0.05, "the ground lies {over:.2} m over the track or path at {at}");
    }

    /// The ways of `w` on the ground, looked at every meter: how many points,
    /// how many of them the ground would cover if each piece only held down
    /// what lies beside itself, and the most it still covers, with where.
    fn ground_over_ways(w: &World) -> (usize, usize, f32, Vec2) {
        let probe = TerrainProbe::new(w);
        let holes = crate::holes::HoleSet::new(crate::holes::ground_holes_with(w, &probe));
        let piece_by_piece = |i, j| {
            let (h, hold) = probe.beside_streets(i, j);
            h.min(hold)
        };
        // Every meter of them (not past the loose end of one, where nothing
        // is drawn), at the height of the piece nearest there.
        let loose = |n| w.roads.node(n).segments.iter().filter(|&&s| w.roads.segment(s).alive).count() < 2;
        let mut surface = std::collections::BTreeMap::<(i32, i32), (f32, f32, Vec2)>::new();
        for (sid, s) in w.roads.alive_segments() {
            let Some(r) = crate::terrain::way_on_ground(w, s) else { continue };
            let (a, b) = w.roads.segment_points(sid);
            let (lo, hi) = ((a.min(b) - r).floor(), (a.max(b) + r).ceil());
            for (x, y) in (lo.y as i32..=hi.y as i32).flat_map(|y| (lo.x as i32..=hi.x as i32).map(move |x| (x, y))) {
                let p = Vec2::new(x as f32 + 0.3, y as f32 + 0.7);
                let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
                let off = q.distance(p);
                if (t <= 0.0 && loose(s.a)) || (t >= 1.0 && loose(s.b)) {
                    continue;
                }
                if off <= r && surface.get(&(x, y)).is_none_or(|&(least, ..)| off < least) {
                    surface.insert((x, y), (off, w.road_height(sid, t), p));
                }
            }
        }
        let shown: Vec<(f32, Vec2)> = surface.values().map(|&(_, z, p)| (z, p)).filter(|&(_, p)| !holes.contains(p)).collect();
        let covered = shown.iter().filter(|&&(z, p)| probe.height_by(p, &piece_by_piece) > z + 0.05).count();
        let (over, at) = shown.iter().map(|&(z, p)| (probe.height(p) - z, p)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        (shown.len(), covered, over, at)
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
        for (sid, _) in w.roads.alive_segments().filter(|(_, s)| s.is_rail() && !s.bridge && !s.viaduct && !s.tunnel) {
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
        use nd_sim::landscape::{Footing, Grade, GradedPlot, Skin, GRADE_CELL};
        let corners = |x: f32| vec![Vec2::new(x, 0.0), Vec2::new(x + 30.0, 0.0), Vec2::new(x + 30.0, 40.0), Vec2::new(x, 40.0)];
        let plots: Vec<(Vec<Vec2>, f32)> = [(0.0, 10.0), (30.0, 11.0), (60.0, 12.5)].map(|(x, z)| (corners(x), z)).into();
        let graded = plots.iter().map(|(p, level)| GradedPlot { outline: p, footing: Some(Footing { lot: LotId::default(), at: p[0] + Vec2::new(15.0, 14.0), facing: Vec2::NEG_Y, half: Vec2::new(9.0, 7.0) }), level: *level }).collect();
        let floor = LotFloor { grade: Some(Grade::of(&Skin { plots: graded, ..Skin::default() }, None)), ..LotFloor::level(11.0) };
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
        use nd_sim::landscape::{Footing, Grade, GradedPlot, Skin};
        let corners = |x: f32| vec![Vec2::new(x, 0.0), Vec2::new(x + 30.0, 0.0), Vec2::new(x + 30.0, 40.0), Vec2::new(x, 40.0)];
        let plots: Vec<(Vec<Vec2>, f32)> = [(0.0, 10.0), (30.0, 12.0)].map(|(x, z)| (corners(x), z)).into();
        let graded = plots.iter().map(|(p, level)| GradedPlot { outline: p, footing: Some(Footing { lot: LotId::default(), at: p[0] + Vec2::new(15.0, 14.0), facing: Vec2::NEG_Y, half: Vec2::new(9.0, 7.0) }), level: *level }).collect();
        let floor = LotFloor { grade: Some(Grade::of(&Skin { plots: graded, ..Skin::default() }, None)), ..LotFloor::level(11.0) };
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
        build_all(&mut w);
        w
    }

    fn build_all(w: &mut World) {
        let empty: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.park.is_none()).map(|(id, _)| id).collect();
        for l in empty {
            w.build_on(l);
        }
    }

    /// Streets, tracks and footpaths over steep land, homes along them.
    /// [r46-parks] A park on a hillside as drawn: its lots are cut out of the
    /// ground mesh and lie on the one ground they share, lawn on lawn over the
    /// line between two of them; all on it goes up and down with it, trees and
    /// people too; and its pond is level.
    #[test]
    fn a_park_goes_with_the_ground_its_lots_share() {
        let landscape = nd_sim::landscape::LandscapeParams { relief: 1.0, ..Default::default() };
        let mut w = World::new(nd_sim::WorldConfig { landscape, ..Default::default() });
        w.economy.treasury = 1.0e9;
        for k in 0..4 {
            let y = k as f32 * 220.0 - 330.0;
            w.add_road(&[Vec2::new(-500.0, y), Vec2::new(500.0, y)], 1, 1);
            w.add_zone(vec![Vec2::new(-460.0, y + 6.0), Vec2::new(460.0, y + 6.0), Vec2::new(460.0, y + 100.0), Vec2::new(-460.0, y + 100.0)], nd_sim::LandUse::Park);
        }
        let (probe, ground) = (TerrainProbe::new(&w), crate::drawn_ground::DrawnGround::new(&w));
        let (mut lawns, mut seams, mut ponds, mut trees) = (0, 0, 0, 0);
        let (mut before, mut after) = (0, 0);
        let own: Vec<LotId> = w.lots.iter().filter(|(id, l)| l.park.is_some() && park_floor(&w, *id).is_some()).map(|(id, _)| id).collect();
        assert!(own.len() > 6, "{} lots of parks on a slope", own.len());
        for &id in &own {
            let (lot, floor) = (&w.lots[id], park_floor(&w, id).unwrap());
            assert!(probe.cut_lots().contains(&id));
            let grade = floor.grade.as_ref().unwrap();
            for (a, b) in &lot.park.as_ref().unwrap().seams {
                let p = a.lerp(*b, 0.5);
                if let Some(o) = own.iter().find(|o| **o != id && w.lots[**o].contains(p + (p - lot.center).normalize_or_zero() * 0.3)) {
                    assert!((park_floor(&w, *o).unwrap().at(p) - floor.at(p)).abs() < 1e-4, "a step over the line between two lots at {p}");
                    seams += 1;
                }
            }
            let inside = nd_sim::zoning::inner_center(&lot.polygon);
            assert!((ground.lie(&w, inside) - grade.at(inside)).abs() < 0.01, "who stands at {inside}");
            let layout = lot.park.as_ref().unwrap();
            let extras = crate::Extras { park: Some(layout), live_trees: true, ..Default::default() };
            let flat = crate::generate_building(lot, nd_sim::LandUse::Park, 1, layout.tier, 1.0, 7, &crate::BuildingRules::default(), &Palette::default(), &extras);
            let mut g = flat.clone();
            settle(&mut g, &floor, 0.0);
            (before, after) = (before + flat.triangle_count(), after + g.triangle_count());
            for (now, was) in g.trees.iter().zip(&flat.trees) {
                assert!((now.at.y - was.at.y - floor.at(Vec2::new(was.at.x, was.at.z))).abs() < 1e-3);
                trees += 1;
            }
            // What lies flat lies on it as high as it was drawn.
            for s in [crate::Surface::Lawn, crate::Surface::Pavers, crate::Surface::Gravel, crate::Surface::Dirt] {
                let heights: Vec<f32> = flat.get(s).positions.iter().map(|p| p[1]).filter(|y| *y <= LAID).collect();
                for t in g.get(s).indices.chunks_exact(3) {
                    let mid = t.iter().map(|i| Vec3::from(g.get(s).positions[*i as usize])).sum::<Vec3>() / 3.0;
                    let over = mid.y - floor.at(Vec2::new(mid.x, mid.z));
                    if over < LAID - 0.02 && !heights.is_empty() {
                        assert!(heights.iter().any(|h| (h - over).abs() < 0.03), "{s:?} at {mid}: {over} over the ground");
                        lawns += 1;
                    }
                }
            }
            for f in layout.features.iter().filter(|f| matches!(f.kind, nd_sim::park::ParkFeature::Pond | nd_sim::park::ParkFeature::Lake)) {
                let rim: Vec<f32> = (0..16).map(|k| f.pos + Vec2::from_angle(k as f32 * 0.3927) * f.radius).filter(|p| lot.contains(*p)).map(|p| grade.at(p)).collect();
                let (lo, hi) = rim.iter().fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(*z), hi.max(*z)));
                assert!(rim.is_empty() || hi - lo < 0.02, "the water at {} leans by {}", f.pos, hi - lo);
                ponds += 1;
            }
        }
        println!("{} lots: {before} triangles, {after} on the ground they share; {lawns} pieces of lawn, {seams} lines, {trees} trees, {ponds} ponds", own.len());
        assert!(lawns > 500 && seams > 3 && trees > 50, "{lawns} pieces of lawn, {seams} lines, {trees} trees, {ponds} ponds");
    }

    fn town_on_hills() -> World {
        let landscape = nd_sim::landscape::LandscapeParams { relief: 1.0, ..Default::default() };
        let mut w = World::new(nd_sim::WorldConfig { landscape, ..Default::default() });
        w.economy.treasury = 1.0e9;
        let wave = |y: f32| (0..16).map(|k| Vec2::new(k as f32 * 75.0 - 560.0, y + if k % 4 < 2 { 0.0 } else { 50.0 })).collect::<Vec<_>>();
        use nd_sim::roads::RoadKind::{Path, Street};
        for (points, kind) in [(wave(300.0), Street), (wave(210.0), Street), (wave(-420.0), Street), (wave(-330.0), Street), (wave(255.0), Path), (wave(-375.0), Path), (vec![Vec2::new(-200.0, 520.0), Vec2::new(-140.0, -520.0)], Street)] {
            if points.len() > 2 && kind == Street {
                let polygon = points.iter().map(|p| *p - Vec2::Y * 45.0).chain(points.iter().rev().map(|p| *p + Vec2::Y * 45.0)).collect();
                w.add_gesture(nd_sim::Gesture::Zone { polygon, land_use: nd_sim::LandUse::Residential });
            }
            let lanes = (kind == Street) as u8;
            w.add_gesture(nd_sim::Gesture::Road { points, lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind, elevation: Vec::new(), car_only: None });
        }
        w.implement();
        build_all(&mut w);
        w
    }

    /// The same town, its lots drawn in a little: strips of ground between them.
    fn town_with_gaps() -> World {
        let mut w = town_on_hills();
        for l in w.lots.values_mut() {
            // (Not one whose short edges would cross each other.)
            let inner = nd_sim::geom::inset_ring(&l.polygon, 0.8);
            if !inner.is_empty() && !nd_sim::geom::self_intersects(&inner) {
                l.polygon = inner;
            }
        }
        let ground = nd_sim::landscape::Ground::build(&w.landscape, &w.roads, &w.road_z, &w.road_inner, &w.lots, w.ground_half());
        w.ground.set(ground);
        w
    }

    /// [r45-homes] Where two lots are dug into the hill a meter or two apart, no
    /// fin of it is left standing between them, nor a slit between two on fill.
    #[test]
    fn neither_fin_nor_slit_is_left_between_two_lots() {
        let w = town_with_gaps();
        let probe = TerrainProbe::new(&w);
        let index = probe.lot_index();
        let holes = crate::holes::HoleSet::new(crate::holes::ground_holes_with(&w, &probe));
        let drawn = crate::drawn_ground::DrawnGround::new(&w);
        let (mut strips, mut fins, mut slits, mut left) = (0, 0, 0, Vec::new());
        for &id in probe.cut_lots() {
            let l = &w.lots[id];
            let out = if nd_sim::geom::polygon_area(&l.polygon) > 0.0 { -1.0 } else { 1.0 };
            for k in 0..l.polygon.len() {
                let (a, b) = (l.polygon[k], l.polygon[(k + 1) % l.polygon.len()]);
                let n = (b - a).normalize_or_zero().perp() * out;
                for s in 0..(a.distance(b) * 2.0) as i32 {
                    let p = a + (b - a).normalize() * (s as f32 * 0.5 + 0.1);
                    let Some((q, next)) = (1..=38).map(|i| p + n * i as f32 * 0.1).find_map(|q| Some((q, index.at(&w, q, None)?))) else { continue };
                    let way = |x: Vec2| probe.ways_on(x, x).iter().any(|h| nd_sim::geom::point_in_polygon(x, h));
                    let mid = p.lerp(q, 0.5);
                    if (0..=10).any(|i| way(p.lerp(q, i as f32 / 10.0))) || index.at(&w, mid, None).is_some() {
                        continue;
                    }
                    strips += 1;
                    let (own, other) = (index.floors[&id].at(p), index.floors[&next].at(q));
                    // (By how much it is off, up or down.)
                    let off = |z: f32| (z - own.max(other)).max(own.min(other) - z);
                    let hill = probe.height(mid);
                    if off(hill) > 1.0 {
                        *if hill > own { &mut fins } else { &mut slits } += 1;
                    }
                    let floor = probe.lot_floor_at(mid, None);
                    assert_eq!(floor.is_some(), holes.contains(mid), "at {mid}");
                    // (What is set down there stands on it.)
                    assert!((drawn.height(&w, mid) - floor.unwrap_or(hill)).abs() < 0.01 || floor.is_none(), "at {mid}: {} and {floor:?}", drawn.height(&w, mid));
                    let now = off(floor.unwrap_or(hill));
                    if now > 0.35 {
                        left.push((now, mid, q.distance(p), hill > own));
                    }
                }
            }
        }
        left.sort_by(|x, y| y.0.total_cmp(&x.0));
        println!("{strips} half meters along strips, the hill more than 1 m over both floors at {fins}, under both at {slits}, left {}: {:?}", left.len(), &left[..left.len().min(12)]);
        assert!(strips > 1000 && fins > 3 && slits > 100, "too tame a land: {strips}, {fins}, {slits}");
        // (One in a hundred: open hillside may end in a point between two.)
        assert!(left.len() * 100 < fins + slits, "{} left, the worst {:?}", left.len(), left[0]);
    }

    /// [r45-homes] The hill beside a lot walled into it is drawn as it lies,
    /// right up to the wall. (The ground's mesh took the lot's floor at every
    /// corner of a cell in the lot: the land outside dipped down to it and rose
    /// again from cell to cell, and the tops of the walls with it.)
    #[test]
    fn the_hill_beside_a_walled_lot_is_whole() {
        let w = town_on_hills();
        let probe = TerrainProbe::new(&w);
        let as_it_was = |i, j| w.ground_height(probe.at(i, j));
        // The same mesh over the land with nothing built on it.
        let as_it_lies = |i, j| w.landscape.height(probe.at(i, j)) - 0.08;
        let (mut n, mut worst, mut was, mut what) = (0, (0.0f32, Vec2::ZERO), 0.0f32, String::new());
        for &id in probe.cut_lots() {
            let l = &w.lots[id];
            if !w.ground.retaining.iter().any(|r| r.lot == id && r.holds_back) {
                continue;
            }
            let out = if nd_sim::geom::polygon_area(&l.polygon) > 0.0 { -1.0 } else { 1.0 };
            for k in 0..l.polygon.len() {
                let (a, b) = (l.polygon[k], l.polygon[(k + 1) % l.polygon.len()]);
                for s in 0..a.distance(b) as i32 {
                    let p = a + (b - a).normalize() * s as f32 + (b - a).normalize().perp() * out * 0.3;
                    // (Where nothing is near any corner of the cell that has a height of its
                    // own, and the hill no farther from the floor than a wall stands high.)
                    let floor = w.ground.pad_near(id, p).unwrap();
                    let grid = probe.corners(p).map(|c| (c.0, c.1));
                    let corners = grid.map(|(i, j)| probe.at(i, j));
                    let held = |c: Vec2| {
                        w.lots.iter().any(|(o, l)| o != id && (l.contains(c) || nd_sim::geom::distance_to_outline(c, &l.polygon) < 14.0))
                            || !w.roads.segments_near(c, 40.0).is_empty()
                            || w.landscape.is_water(c)
                            || (w.landscape.height(c) - floor).abs() > 11.5
                    };
                    if corners.into_iter().any(held) {
                        continue;
                    }
                    n += 1;
                    let off = |h: f32| (h - probe.height_by(p, &as_it_lies)).abs();
                    was = was.max(off(probe.height_by(p, &as_it_was)));
                    if off(probe.height(p)) > worst.0 {
                        worst = (off(probe.height(p)), p);
                        what = format!("floor {floor:.2}; {:.2?}", corners.map(|c| (c.x, c.y, w.landscape.height(c), w.ground_height(c), w.ground.hill_at_terrace(&w.landscape, c).map(|h| h.1), probe.hill(c))));
                    }
                }
            }
        }
        println!("{n} meters of hill beside walled lots, off by up to {worst:?}, before {was:.1}");
        assert!(n > 60 && was > 1.0, "{n} meters looked at, off by {was:.1} the old way: too tame a land");
        assert!(worst.0 < 0.3, "the hill is drawn {:.1} m off the land at {} ({what})", worst.0, worst.1);
    }

    /// [r45-homes] Where a lot cut out of the ground and what lies beside it
    /// are not level, a wall or a bank closes the step, turned to whoever sees
    /// it. (The sky showed under the walls over a lower lot or a way's cut, where
    /// the mesh they ended on is not drawn; over the wall under a lot where the
    /// hill beyond stands higher still; and through the walls of an outline that
    /// turns in on itself, which stood inside out.)
    #[test]
    fn every_step_beside_a_cut_lot_is_closed() {
        for (w, strips) in [(town_on_hills(), false), (town_with_gaps(), true)] {
            every_step_is_closed(&w, strips);
        }
    }

    /// `strips`: between its lots too.
    fn every_step_is_closed(w: &World, strips: bool) {
        let (pal, probe) = (Palette::default(), TerrainProbe::new(w));
        let (rw, lg) = (crate::terrain::retaining_walls(w, &pal), lot_ground(w, &pal));
        let (mesh, works) = (crate::terrain::build_landscape_terrain(w, &pal, LAND_CELL), crate::terrain::waterworks(w, &pal));
        let cell = |v: f32| (v / 8.0).floor() as i32;
        let mut drawn: HashMap<(i32, i32), Vec<[Vec3; 3]>> = HashMap::new();
        for m in [&rw.0, &rw.1, &lg.0, &lg.1, &mesh].into_iter().chain(works.iter().map(|p| p.1)) {
            for t in m.indices.chunks_exact(3) {
                let v = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                let (lo, hi) = (v[0].min(v[1]).min(v[2]) - 1.0, v[0].max(v[1]).max(v[2]) + 1.0);
                for c in (cell(lo.x)..=cell(hi.x)).flat_map(|x| (cell(lo.z)..=cell(hi.z)).map(move |z| (x, z))) {
                    drawn.entry(c).or_default().push(v);
                }
            }
        }
        // Does whoever looks from `p` to `q` see a face between them?
        let closed = |p: Vec3, q: Vec3| {
            drawn.get(&(cell(p.x), cell(p.z))).into_iter().flatten().any(|&[a, b, c]| {
                let n = (b - a).cross(c - a);
                let (hp, hq) = ((p - a).dot(n), (q - a).dot(n));
                let at = p.lerp(q, hp / (hp - hq));
                let inside = |u: Vec3, v: Vec3| (v - u).cross(at - u).dot(n) >= -1e-3 * n.length_squared();
                hp > 0.0 && hq < 0.0 && inside(a, b) && inside(b, c) && inside(c, a)
            })
        };
        let mut walls: HashMap<LotId, Vec<&nd_sim::landscape::Retaining>> = HashMap::new();
        standing_walls(w).for_each(|r| walls.entry(r.lot).or_default().push(r));
        let v = |q: Vec2, y: f32| Vec3::new(q.x, y, q.y);
        // Where a step from `f` at `p` to `g` beyond it (`out`) can be seen
        // through, from the lower side, if anywhere.
        let gap = |p: Vec2, out: Vec2, f: f32, g: f32| {
            let (low, high, seen) = if f > g { (g, f, out) } else { (f, g, -out) };
            let steps = ((high - low - 0.3) / 0.5).ceil() as i32;
            (0..=steps).map(|k| low + 0.15 + (high - low - 0.3) * k as f32 / steps as f32).find(|&y| !closed(v(p + seen * 0.45, y), v(p - seen * 0.6, y)))
        };
        let (mut looked, mut open) = (std::collections::BTreeMap::<&str, i32>::new(), Vec::new());
        for &id in probe.cut_lots() {
            let (l, floor) = (&w.lots[id], lot_floor(w, id).unwrap());
            let ccw = nd_sim::geom::polygon_area(&l.polygon) > 0.0;
            for (a, b) in nd_sim::landscape::lot_edges(&l.polygon, floor.step.as_ref()) {
                let (mid, out) = (a.lerp(b, 0.5), (b - a).normalize_or_zero().perp() * if ccw { -1.0 } else { 1.0 });
                let wall = walls.get(&id).and_then(|v| v.iter().find(|r| nd_sim::geom::project_on_segment(mid, r.a, r.b).1.distance(mid) < 0.05));
                let turned_in = (l.center - a).dot(out) > 0.0;
                let f = floor.at(mid);
                for s in 1..(a.distance(b) as i32) {
                    let p = a + (b - a).normalize() * s as f32;
                    let beyond = p + out * 0.3;
                    let next = probe.lot_floor_at(p + out * BESIDE, Some(id)).or_else(|| probe.lot_floor_at(beyond, Some(id)));
                    let ground = probe.height(p + out * 0.02);
                    let g = next.or_else(|| probe.way_floor_at(beyond)).unwrap_or(ground);
                    if (f - g).abs() < 0.5 {
                        continue;
                    }
                    *looked.entry("in all").or_default() += 1;
                    let cases = [
                        ("over a lower lot, where the mesh ends higher", next.is_some() && f > g && ground - g > 0.2),
                        ("over a way's lower floor, where the mesh ends higher", next.is_none() && f > g && ground - g > 0.2),
                        ("under the hill on a wall that holds the lot up", wall.is_some_and(|r| !r.holds_back) && g > f),
                        ("on a wall, the lot's center behind it", wall.is_some() && turned_in),
                    ];
                    cases.iter().filter(|c| c.1).for_each(|c| *looked.entry(c.0).or_default() += 1);
                    if let Some(y) = gap(p, out, f, g) {
                        open.push((id, p, f, g, y, cases.map(|c| c.1), wall.map(|r| r.holds_back)));
                    }
                }
            }
        }
        // Where a strip between lots ends, on the hill or on a lower one.
        for (k, s) in probe.seams().list.iter().enumerate() {
            for (i, &a) in s.outline.iter().enumerate() {
                let b = s.outline[(i + 1) % s.outline.len()];
                let out = -(b - a).normalize_or_zero().perp();
                for t in 0..(a.distance(b) * 4.0) as i32 {
                    let p = a + (b - a).normalize() * (t as f32 + 0.5) * 0.25;
                    let q = p + out * BESIDE;
                    if probe.lot_index().at(w, q, None).is_some() {
                        continue;
                    }
                    let f = s.floor.at(p);
                    let g = probe.seams().at(q, Some(k)).map(|o| probe.seams().list[o].floor.at(p)).or_else(|| probe.way_floor_at(q)).unwrap_or_else(|| probe.height(q));
                    if (f - g).abs() < 0.5 {
                        continue;
                    }
                    *looked.entry("at the end of a strip").or_default() += 1;
                    if let Some(y) = gap(p, out, f, g) {
                        open.push((s.lot, p, f, g, y, [false; 4], None));
                    }
                }
            }
        }
        println!("meters of steps {looked:?}, open {}", open.len());
        for o in open.iter().take(40) {
            println!("  {o:?}");
        }
        let enough = if strips { looked["at the end of a strip"] > 500 } else { looked.len() == 5 && looked.values().all(|n| *n >= 5) };
        assert!(enough, "too tame a land: {looked:?}");
        assert!(open.is_empty(), "{} of {} meters of steps are open: {:?}", open.len(), looked["in all"], &open[..open.len().min(6)]);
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
            if let Some(id) = index.at(&w, c, None) {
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
    /// sand to the sidewalk (no saw-tooth), its coping open at the door.
    /// [r45-crowd] The steps there are drawn where a foot is set on them.
    #[test]
    fn a_beach_promenade_is_a_straight_wall_with_steps_at_its_door() {
        let (a, b, inward) = (Vec2::new(0.0, 0.0), Vec2::new(60.0, 0.0), Vec2::new(0.0, -1.0));
        let door = Vec2::new(30.0, 0.0);
        let mut walls = MeshData::default();
        promenade_wall(&mut walls, (a, 3.6), (b, 3.8), Some((door, 3.7)), 1.2, inward, [0.5; 4]);
        // The face, all along: on the edge line, from the sand to the sidewalk.
        let on_line = |x: f32, y: f32, out: f32| walls.positions.chunks_exact(4).zip(walls.normals.chunks_exact(4)).any(|(q, n)| {
            let (lo, hi) = (q.iter().map(|p| p[0]).fold(f32::MAX, f32::min), q.iter().map(|p| p[0]).fold(f32::MIN, f32::max));
            let (y0, y1) = (q.iter().map(|p| p[1]).fold(f32::MAX, f32::min), q.iter().map(|p| p[1]).fold(f32::MIN, f32::max));
            n[0][2] * out > 0.9 && q.iter().all(|p| p[2].abs() < 1e-4) && lo <= x && hi >= x && y0 <= y && y1 >= y
        });
        let along = |x: f32, y: f32| on_line(x, y, -1.0);
        assert!((0..=60).all(|x| along(x as f32, 1.25) && along(x as f32, 3.55)));
        // [r46-fix] And the coping's side to the street, from behind the
        // sidewalk's edge up to its top, but for the door.
        for x in 0..=60 {
            let x = x as f32;
            let top = 3.6 + 0.2 * x / 60.0;
            assert_eq!(on_line(x, top - 0.3, 1.0) && on_line(x, top + 0.09, 1.0), (x - 30.0).abs() > 1.2, "under the coping one sees the ground at {x}");
        }
        let closed = |x: f32| walls.positions.chunks_exact(4).zip(walls.normals.chunks_exact(4)).any(|(q, n)| n[0][0].abs() > 0.9 && q.iter().all(|p| (p[0] - x).abs() < 1e-3));
        assert!([0.0, 28.8, 31.2, 60.0].into_iter().all(closed), "its ends are open");
        let coped = |x: f32| walls.positions.chunks_exact(4).any(|q| q.iter().all(|p| p[1] > 3.69 && p[1] < 3.91) && q.iter().any(|p| p[0] <= x) && q.iter().any(|p| p[0] >= x));
        assert!(coped(10.0) && coped(50.0) && coped(28.0) && !coped(30.0), "a gap in the coping at the door");
        // The steps: a tread wherever someone on them stands.
        let s = nd_sim::walk::Flight { a: door, za: 3.7, b: door + inward * 4.2, zb: 1.23 };
        let mut m = MeshData::default();
        beach_steps(&mut m, &s, [0.5; 4]);
        let (n, _, tread) = s.steps();
        assert_eq!(n, 14);
        for i in 0..n - 1 {
            let p = door + inward * ((i as f32 + 0.5) * tread);
            let z = s.height(p);
            let on = m.positions.chunks_exact(4).zip(m.normals.chunks_exact(4)).any(|(q, up)| up[0][1] > 0.9 && (q[0][1] - z).abs() < 1e-3 && q.iter().any(|v| -v[2] <= (i as f32 + 0.1) * tread) && q.iter().any(|v| -v[2] >= (i as f32 + 0.9) * tread));
            assert!(on, "no tread at {z:.2} where step {i} is");
        }
    }
}
