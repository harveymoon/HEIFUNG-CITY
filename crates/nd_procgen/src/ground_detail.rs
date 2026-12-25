//! [r36-ground] Near-camera ground detail: grass clumps on lawns and verges,
//! flowers in the beds at house fronts, leaf litter under trees, weeds at the
//! kerbs and in gravel, and a little clutter by land use (pots, bird baths,
//! drums and pallets), at real scale.
//!
//! Two steps, so the city pays only for the ground near the eye:
//!
//! 1. [`collect`] reads a drawn [`Geometry`] (a building chunk's layer, a park,
//!    the vacant lots, the streets) when it is built and keeps the few
//!    triangles that can hold detail ([`Sites`]: flat lawn, green lot ground,
//!    beds, vegetable plots, gravel, the soft back edge and the gutter of a
//!    pavement with its wear from the weathering channel), the lawns' borders
//!    (where the mower misses) and where tree crowns stand over the ground.
//!    A city's sites are a few megabytes.
//! 2. [`generate`] turns one group of sites into a mesh: only for the groups
//!    near the camera (`nd_app`'s `render/ground_detail.rs`, by quality tier,
//!    a few a frame), dropped again when the camera leaves. The same sites
//!    always give the same mesh (every pick is a hash of where it is).
//!
//! Every vertex carries, in the second UV set, its height over its plant's
//! root and the plant's sway phase: the renderer's vertex shader sways the
//! blades in the wind and sinks them into the ground towards the edge of the
//! detail range, so they fade instead of popping. Props (pots, drums, leaves)
//! carry 0 and stand still.
//!
//! How much grows comes from the ground's own data: the lawns' and lots' wear
//! ([`Owner::wear`], the building's grime), the pavements' wear from the
//! weathering channel, the climate's growth (`weathering::climate_grime`).

use crate::mesh::MeshData;
use crate::surface::{Geometry, Surface};
use crate::weathering::{climate_grime, unpack_edge};
use glam::{Vec2, Vec3};
use nd_sim::{Climate, LandUse};
use std::collections::HashMap;

/// What a site is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// A mown lawn: short tufts here and there, clover and a daisy, weeds
    /// by its wear; long grass along its borders.
    Lawn,
    /// Green lot ground and verges: rough grass in clumps, seed heads.
    Rough,
    /// Bare earth (a vacant lot, a yard): a weed or a grass clump now and
    /// then, by its wear.
    Bare,
    /// A flower or shrub bed (mulch): flowers in drifts.
    Bed,
    /// A vegetable plot (soil): rows of leafy plants.
    Veg,
    /// Gravel: weeds by its wear; drums and pallets on industrial lots.
    Gravel,
    /// Pavement slabs with the weathering channel: weeds at the soft back
    /// edge and in the gutter by the kerb, by the street's wear.
    Kerb,
}

/// Who owns a stretch of ground: what it is used for, how worn it is
/// (`0..1`, the building's grime or the street's) and its seed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Owner {
    pub land_use: Option<LandUse>,
    pub wear: f32,
    pub seed: u64,
}

/// One flat triangle that can hold detail.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub ground: Ground,
    pub tri: [Vec3; 3],
    /// The ground's own colour (linear), which the plants' greens follow.
    pub tone: [f32; 3],
    /// [`Ground::Kerb`]: each corner's distance in from the soft edge, and
    /// the strip's span (its kerb), from the weathering channel.
    pub edge: [f32; 3],
    pub span: f32,
    /// Its wear (`0..1`): the owner's, or the pavement's own.
    pub wear: f32,
    pub owner: u16,
}

/// The detail sites of one drawn thing (or of one cell of the streets).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sites {
    pub sites: Vec<Site>,
    /// A lawn's borders (an edge of its outline): the strip the mower
    /// misses, along fences, walls, paths and beds.
    pub borders: Vec<(Vec3, Vec3, u16)>,
    /// Tree crowns over the ground: a 2.5 m cell's centre and the lowest
    /// leaves in it (leaf litter falls under them).
    pub crowns: Vec<(Vec2, f32)>,
    /// Hard ground drawn over the soft (a front path, a drive or a patio
    /// laid on the lawn's polygon): nothing grows under it ([`Covers`]).
    pub covers: Vec<[Vec3; 3]>,
    pub owners: Vec<Owner>,
    pub lo: Vec3,
    pub hi: Vec3,
    /// Whether `lo`/`hi` hold a point yet.
    bounded: bool,
}

impl Sites {
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty() && self.borders.is_empty()
    }

    /// Take `p` into the bounds (the first point starts them).
    fn grow(&mut self, p: Vec3) {
        if !self.bounded {
            self.bounded = true;
            self.lo = p;
            self.hi = p;
        } else {
            self.lo = self.lo.min(p);
            self.hi = self.hi.max(p);
        }
    }

    /// Keep only the lawns' borders for which `keep` says so of their middle:
    /// where a lawn runs on over the lot line the mower misses nothing.
    pub fn keep_borders(&mut self, keep: impl Fn(Vec2) -> bool) {
        self.borders.retain(|(a, b, _)| {
            let m = (*a + *b) * 0.5;
            keep(Vec2::new(m.x, m.z))
        });
    }

    /// [r46-parks] Up by `up` where they are, as the meshes they were found in
    /// are laid on the land: the weeds of an empty lot stayed at the foot of
    /// its hill.
    pub fn lift(&mut self, up: impl Fn(Vec2) -> f32) {
        let raise = |p: &mut Vec3| p.y += up(Vec2::new(p.x, p.z));
        self.sites.iter_mut().flat_map(|s| &mut s.tri).chain(self.covers.iter_mut().flatten()).for_each(raise);
        self.borders.iter_mut().for_each(|(a, b, _)| [a, b].into_iter().for_each(raise));
        self.crowns.iter_mut().for_each(|(at, y)| *y += up(*at));
        self.bounded = false;
        let points: Vec<Vec3> = self.sites.iter().flat_map(|s| s.tri).chain(self.borders.iter().flat_map(|(a, b, _)| [*a, *b])).collect();
        points.into_iter().for_each(|p| self.grow(p));
    }

    /// The middle of their bounds.
    pub fn centre(&self) -> Vec3 {
        (self.lo + self.hi) * 0.5
    }

    /// Split into cells `cell` metres across (the streets are one mesh for
    /// the whole city: its sites are binned so each cell is built and
    /// dropped on its own).
    pub fn binned(self, cell: f32) -> Vec<Sites> {
        let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.z / cell).floor() as i32);
        let mut out: HashMap<(i32, i32), Sites> = HashMap::new();
        let owners = self.owners;
        let owner_in = |s: &mut Sites, o: u16| -> u16 {
            if let Some(k) = s.owners.iter().position(|x| *x == owners[o as usize]) {
                return k as u16;
            }
            s.owners.push(owners[o as usize]);
            (s.owners.len() - 1) as u16
        };
        for mut site in self.sites {
            let c = (site.tri[0] + site.tri[1] + site.tri[2]) / 3.0;
            let s = out.entry(key(c)).or_default();
            site.owner = owner_in(s, site.owner);
            let tri = site.tri;
            s.sites.push(site);
            for p in tri {
                s.grow(p);
            }
        }
        for (a, b, o) in self.borders {
            let s = out.entry(key((a + b) * 0.5)).or_default();
            let o = owner_in(s, o);
            s.borders.push((a, b, o));
            s.grow(a);
            s.grow(b);
        }
        let mut cells: Vec<((i32, i32), Sites)> = out.into_iter().collect();
        cells.sort_by_key(|(k, _)| *k);
        let covers = Covers::new(&self.covers, 8.0);
        for (_, s) in cells.iter_mut() {
            s.crowns = self.crowns.iter().copied().filter(|(c, _)| c.x >= s.lo.x - 4.0 && c.x <= s.hi.x + 4.0 && c.y >= s.lo.z - 4.0 && c.y <= s.hi.z + 4.0).collect();
            s.covers = covers.within(s.lo, s.hi).into_iter().map(|k| self.covers[k]).collect();
        }
        cells.into_iter().map(|(_, s)| s).collect()
    }

    /// Add `other`'s sites (a building's) to these (its chunk's).
    pub fn append(&mut self, other: Sites) {
        let base = self.owners.len() as u16;
        self.owners.extend(other.owners);
        for mut s in other.sites {
            s.owner += base;
            let tri = s.tri;
            self.sites.push(s);
            for p in tri {
                self.grow(p);
            }
        }
        for (a, b, o) in other.borders {
            self.borders.push((a, b, o + base));
            self.grow(a);
            self.grow(b);
        }
        self.crowns.extend(other.crowns);
        self.covers.extend(other.covers);
    }
}

/// [r36-ground] Hard ground over the soft, in a grid of `cell`-metre cells:
/// is a point under a path, a drive or a patio?
pub struct Covers<'a> {
    tris: &'a [[Vec3; 3]],
    cell: f32,
    grid: HashMap<(i32, i32), Vec<u32>>,
}

impl<'a> Covers<'a> {
    pub fn new(tris: &'a [[Vec3; 3]], cell: f32) -> Self {
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (k, t) in tris.iter().enumerate() {
            let lo = t[0].min(t[1]).min(t[2]);
            let hi = t[0].max(t[1]).max(t[2]);
            for i in (lo.x / cell).floor() as i32..=(hi.x / cell).floor() as i32 {
                for j in (lo.z / cell).floor() as i32..=(hi.z / cell).floor() as i32 {
                    grid.entry((i, j)).or_default().push(k as u32);
                }
            }
        }
        Self { tris, cell, grid }
    }

    /// The covers whose cells touch the box `lo`-`hi` (each once).
    fn within(&self, lo: Vec3, hi: Vec3) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for i in (lo.x / self.cell).floor() as i32..=(hi.x / self.cell).floor() as i32 {
            for j in (lo.z / self.cell).floor() as i32..=(hi.z / self.cell).floor() as i32 {
                if let Some(v) = self.grid.get(&(i, j)) {
                    out.extend(v.iter().map(|&k| k as usize));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether `p` lies under a cover: inside it in plan, with the cover at
    /// or a little over `p` (laid on the lawn), not far over it (a roof).
    pub fn over(&self, p: Vec3) -> bool {
        let key = ((p.x / self.cell).floor() as i32, (p.z / self.cell).floor() as i32);
        let Some(v) = self.grid.get(&key) else { return false };
        v.iter().any(|&k| {
            let [a, b, c] = self.tris[k as usize];
            let (e1, e2, q) = (Vec2::new(b.x - a.x, b.z - a.z), Vec2::new(c.x - a.x, c.z - a.z), Vec2::new(p.x - a.x, p.z - a.z));
            let det = e1.perp_dot(e2);
            if det.abs() < 1e-6 {
                return false;
            }
            let u = q.perp_dot(e2) / det;
            let w = e1.perp_dot(q) / det;
            if u < -0.01 || w < -0.01 || u + w > 1.01 {
                return false;
            }
            let y = a.y + (b.y - a.y) * u + (c.y - a.y) * w;
            y > p.y - 0.03 && y < p.y + 1.5
        })
    }
}

/// [r36-ground] Whether a ground colour reads as green (by hue, as the
/// ground shader's `ground_blend` sorts it): olive and dry grass to
/// blue-green, once it has a little colour.
pub fn is_green(c: [f32; 3]) -> f32 {
    let hi = c[0].max(c[1]).max(c[2]);
    let lo = c[0].min(c[1]).min(c[2]);
    let sat = (hi - lo) / hi.max(1e-3);
    let d = (hi - lo).max(1e-5);
    let h = if hi == c[0] {
        let h = (c[1] - c[2]) / d;
        if h < 0.0 { h + 6.0 } else { h }
    } else if hi == c[1] {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    } * 60.0;
    smooth(42.0, 58.0, h) * (1.0 - smooth(165.0, 190.0, h)) * smooth(0.05, 0.13, sat)
}

/// [r36-ground] Whether a ground colour reads as snow (pale and grey, as
/// `climate::snow_cover` leaves it; the ground shader's `ground_blend` uses
/// the same test to keep a snowed lawn out of the grass sets).
pub fn is_snow(c: [f32; 3]) -> f32 {
    let hi = c[0].max(c[1]).max(c[2]);
    let lo = c[0].min(c[1]).min(c[2]);
    let sat = (hi - lo) / hi.max(1e-3);
    let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    smooth(0.42, 0.55, lum) * (1.0 - smooth(0.12, 0.25, sat))
}

/// Hard ground that can be laid over a lawn or a bed in the same drawing.
fn is_hard(s: Surface) -> bool {
    matches!(
        s,
        Surface::Paving | Surface::WornPaving | Surface::Pavers | Surface::Concrete | Surface::WornConcrete | Surface::Asphalt | Surface::WornAsphalt | Surface::Gravel | Surface::Tactile | Surface::Stone | Surface::Wood | Surface::Sand
    )
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Collect the detail sites of `g` (world coordinates, as drawn) for `owner`.
pub fn collect(g: &Geometry, owner: Owner, out: &mut Sites) {
    let o = out.owners.len() as u16;
    out.owners.push(owner);
    let first = out.sites.len();
    out.crowns.extend(g.trees.iter().flat_map(crown_cells));
    for (s, m) in g.iter() {
        let kind = match s {
            Surface::Lawn => Some(Ground::Lawn),
            Surface::Dirt => None,
            Surface::Mulch => Some(Ground::Bed),
            Surface::Soil => Some(Ground::Veg),
            Surface::Gravel => Some(Ground::Gravel),
            Surface::Paving | Surface::WornPaving if !m.aux.is_empty() => Some(Ground::Kerb),
            // [r36-trees] (merge) A crown is leaf cards (`Leaves`) since
            // round 36; `Foliage` is what stays solid (hedge bodies).
            Surface::Foliage | Surface::Leaves => {
                crowns(m, &mut out.crowns);
                continue;
            }
            _ => continue,
        };
        let mut lawn_edges: HashMap<((i32, i32), (i32, i32)), (Vec3, Vec3, u32, Vec3)> = HashMap::new();
        let mut lawn: Vec<[Vec2; 3]> = Vec::new();
        for t in m.indices.chunks_exact(3) {
            let [ia, ib, ic] = [t[0] as usize, t[1] as usize, t[2] as usize];
            let tri = [Vec3::from(m.positions[ia]), Vec3::from(m.positions[ib]), Vec3::from(m.positions[ic])];
            let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
            let area = n.length() * 0.5;
            // Level ground, and the planted banks of a garden on a slope.
            let level = if kind == Some(Ground::Lawn) { 0.8 } else { 0.92 };
            if n.y.abs() <= level * n.length() {
                continue;
            }
            // A lawn's outline counts every piece of it, however thin (a
            // lawn bent over a slope is cut into many).
            if kind == Some(Ground::Lawn) {
                lawn.push(tri.map(|p| Vec2::new(p.x, p.z)));
                for (p, q, third) in [(tri[0], tri[1], tri[2]), (tri[1], tri[2], tri[0]), (tri[2], tri[0], tri[1])] {
                    let (kp, kq) = (qkey(p), qkey(q));
                    let k = if kp < kq { (kp, kq) } else { (kq, kp) };
                    lawn_edges.entry(k).or_insert((p, q, 0, third)).2 += 1;
                }
            }
            if area < 0.05 {
                continue;
            }
            let col = |i: usize| m.colors.get(i).map_or([0.3, 0.3, 0.25], |c| [c[0], c[1], c[2]]);
            let tone = {
                let (a, b, c) = (col(ia), col(ib), col(ic));
                [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0]
            };
            let ground = match kind {
                Some(k) => k,
                // Lot ground: green is rough grass, the rest bare earth.
                None => {
                    if is_green(tone) > 0.5 {
                        Ground::Rough
                    } else {
                        Ground::Bare
                    }
                }
            };
            let mut site = Site { ground, tri, tone, edge: [0.0; 3], span: 0.0, wear: owner.wear, owner: o };
            if ground == Ground::Kerb {
                let aux = |i: usize| m.aux.get(i).copied().unwrap_or([0.0, 0.0]);
                let (a, b, c) = (aux(ia), aux(ib), aux(ic));
                if a[0] >= 0.0 || b[0] >= 0.0 || c[0] >= 0.0 {
                    continue;
                }
                let (da, sa) = unpack_edge(a[1]);
                let (db, _) = unpack_edge(b[1]);
                let (dc, _) = unpack_edge(c[1]);
                site.edge = [da, db, dc];
                site.span = sa;
                site.wear = -(a[0] + b[0] + c[0]) / 3.0;
                // Only the strips by the soft edge or the kerb.
                let near_back = da.min(db).min(dc) < 0.5;
                let near_kerb = sa > 0.05 && da.max(db).max(dc) > sa - 0.4;
                if !near_back && !near_kerb {
                    continue;
                }
            }
            out.sites.push(site);
            for p in tri {
                out.grow(p);
            }
        }
        // A lawn's outline: the edges its triangles do not share, where no
        // lawn lies on the other side. (Two pieces of one lawn may be cut at
        // corners of their own: they share no edge and still are one.)
        let mut edges: Vec<_> = lawn_edges.into_iter().filter(|(_, e)| e.2 % 2 == 1).collect();
        edges.sort_by_key(|(k, _)| *k);
        for (_, (a, b, _, third)) in edges {
            if a.distance(b) > 0.3 {
                // Ordered so the lawn lies to the left ([`inward`]).
                let inside = inward(a, b).dot(third - (a + b) * 0.5) > 0.0;
                let (a, b) = if inside { (a, b) } else { (b, a) };
                let beyond = (a + b) * 0.5 - inward(a, b) * 0.05;
                let beyond = Vec2::new(beyond.x, beyond.z);
                if !lawn.iter().any(|[a, b, c]| crate::mesh::point_in_tri(beyond, *a, *b, *c)) {
                    out.borders.push((a, b, o));
                }
            }
        }
    }
    // [r36-ground] The paths, drives and patios laid over these lawns and
    // beds (the yards draw them on top of the lawn's whole polygon): keep
    // the flat hard triangles that touch a 2 m cell of soft ground.
    let mut soft: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
    for site in &out.sites[first..] {
        if matches!(site.ground, Ground::Kerb | Ground::Gravel) {
            continue;
        }
        let lo = site.tri[0].min(site.tri[1]).min(site.tri[2]);
        let hi = site.tri[0].max(site.tri[1]).max(site.tri[2]);
        for i in (lo.x / 2.0).floor() as i32..=(hi.x / 2.0).floor() as i32 {
            for j in (lo.z / 2.0).floor() as i32..=(hi.z / 2.0).floor() as i32 {
                soft.insert((i, j));
            }
        }
    }
    if soft.is_empty() {
        return;
    }
    for (s, m) in g.iter() {
        if !is_hard(s) {
            continue;
        }
        for t in m.indices.chunks_exact(3) {
            let tri = [Vec3::from(m.positions[t[0] as usize]), Vec3::from(m.positions[t[1] as usize]), Vec3::from(m.positions[t[2] as usize])];
            let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
            if n.length() < 1e-4 || n.y.abs() < 0.92 * n.length() {
                continue;
            }
            let lo = tri[0].min(tri[1]).min(tri[2]);
            let hi = tri[0].max(tri[1]).max(tri[2]);
            let touches = ((lo.x / 2.0).floor() as i32..=(hi.x / 2.0).floor() as i32).any(|i| ((lo.z / 2.0).floor() as i32..=(hi.z / 2.0).floor() as i32).any(|j| soft.contains(&(i, j))));
            if touches {
                out.covers.push(tri);
            }
        }
    }
}

/// The unit direction into the lawn from its border `a`-`b` (borders are
/// stored with the lawn on this side).
pub fn inward(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(-(b.z - a.z), 0.0, b.x - a.x).normalize_or_zero()
}

fn qkey(p: Vec3) -> (i32, i32) {
    ((p.x * 50.0).round() as i32, (p.z * 50.0).round() as i32)
}

/// [r46-trees] The 2.5 m cells a plant's crown covers, with its lowest leaves.
fn crown_cells(t: &crate::tree_models::Instance) -> impl Iterator<Item = (Vec2, f32)> + '_ {
    let low = t.at.y + t.crown_base();
    t.cover().flat_map(move |(c, r)| {
        let cell = |v: f32| (v / 2.5).floor() as i32;
        (cell(c.x - r)..=cell(c.x + r)).flat_map(move |i| (cell(c.y - r)..=cell(c.y + r)).map(move |j| (Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * 2.5, low))).filter(move |(p, _)| p.distance(c) < r + 1.25)
    })
}

/// Tree crowns in a foliage mesh: 2.5 m cells holding leaves, with the
/// lowest leaves in each (a hedge's leaves reach the ground: the litter
/// test below wants a crown well over it).
fn crowns(m: &MeshData, out: &mut Vec<(Vec2, f32)>) {
    let mut cells: HashMap<(i32, i32), f32> = HashMap::new();
    for t in m.indices.chunks_exact(3) {
        let c = (Vec3::from(m.positions[t[0] as usize]) + Vec3::from(m.positions[t[1] as usize]) + Vec3::from(m.positions[t[2] as usize])) / 3.0;
        let k = ((c.x / 2.5).floor() as i32, (c.z / 2.5).floor() as i32);
        let e = cells.entry(k).or_insert(f32::MAX);
        *e = e.min(c.y);
    }
    let mut v: Vec<_> = cells.into_iter().collect();
    v.sort_by_key(|(k, _)| *k);
    out.extend(v.into_iter().map(|((i, j), y)| (Vec2::new((i as f32 + 0.5) * 2.5, (j as f32 + 0.5) * 2.5), y)));
}

/// A small stateless random stream from a seed (every pick a hash).
struct Pick(u64);

impl Pick {
    fn at(seed: u64, p: Vec3, salt: u64) -> Pick {
        let q = (((p.x * 20.0).round() as i64 as u64) << 1) ^ (((p.z * 20.0).round() as i64 as u64).rotate_left(29));
        Pick(crate::hash::hash2_salted(seed, q, salt))
    }
    fn f(&mut self) -> f32 {
        self.0 = crate::hash::hash2(self.0, 0x9E37_79B9_7F4A_7C15);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

/// How the detail is drawn: the climate and a density factor (the quality
/// tier's: 1 full, less on weaker tiers).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub climate: Climate,
    pub density: f32,
}

/// Most plants one group of sites may hold (a park's worth of lawn).
pub const MAX_ITEMS: usize = 60_000;

/// The ground detail of `sites` as one mesh (world coordinates; the second
/// UV set is each vertex's height over its plant's root and the plant's
/// sway phase).
pub fn generate(sites: &Sites, look: Look) -> MeshData {
    let mut m = MeshData::default();
    let gc = climate_grime(look.climate);
    // How much grows at all in this climate (a desert lawn is watered; its
    // verges are dust and dry tufts).
    let growth = (0.25 + 0.75 * gc.growth).min(1.0);
    let dry = matches!(look.climate, Climate::Desert) as u8 as f32 * 0.6 + matches!(look.climate, Climate::Arctic) as u8 as f32 * 0.25;
    let crowns: HashMap<(i32, i32), f32> = sites.crowns.iter().map(|(c, y)| (((c.x / 2.5).floor() as i32, (c.y / 2.5).floor() as i32), *y)).collect();
    let under_crown = |p: Vec3| -> bool {
        let (i, j) = ((p.x / 2.5).floor() as i32, (p.z / 2.5).floor() as i32);
        (-1..=1).any(|di| (-1..=1).any(|dj| crowns.get(&(i + di, j + dj)).is_some_and(|y| *y - p.y > 1.6 && *y - p.y < 30.0)))
    };
    let mut items = 0usize;
    let mut props_done: Vec<bool> = vec![false; sites.owners.len()];
    // [r36-ground] Nothing grows under a path laid over the lawn.
    let covers = Covers::new(&sites.covers, 2.0);
    // Snow on the ground: no flowers or props, fewer tufts, in the
    // climate's dry weed colour (not the snow's white); an owner whose
    // lawns are snowed on has snowed borders too.
    let weeds = [gc.weeds[0] * 3.0, gc.weeds[1] * 3.0, gc.weeds[2] * 3.0];
    let mut snowed: Vec<bool> = vec![false; sites.owners.len()];
    for site in &sites.sites {
        if matches!(site.ground, Ground::Lawn | Ground::Bed | Ground::Rough) && is_snow(site.tone) > 0.5 {
            if let Some(x) = snowed.get_mut(site.owner as usize) {
                *x = true;
            }
        }
    }
    for site in &sites.sites {
        if items >= MAX_ITEMS {
            break;
        }
        let snow = site.ground != Ground::Kerb && is_snow(site.tone) > 0.5;
        let owner = sites.owners.get(site.owner as usize).copied().unwrap_or(Owner { land_use: None, wear: 0.3, seed: 1 });
        let [a, b, c] = site.tri;
        let area = (b - a).cross(c - a).length() * 0.5;
        let wear = site.wear.clamp(0.0, 1.0);
        let park = owner.land_use == Some(LandUse::Park);
        // Plants per square metre.
        let dens = match site.ground {
            // A sward reads as grass only with a couple of clumps a square
            // metre (fewer read as dots on a flat green); a lawn is watered,
            // so the climate thins it less than wild ground.
            Ground::Lawn => (1.8 + 1.2 * wear) * (0.6 + 0.4 * growth),
            Ground::Rough => (1.6 + 0.8 * wear) * growth,
            Ground::Bare => (0.05 + 0.25 * wear) * growth,
            Ground::Bed => 2.6,
            Ground::Veg => 3.0,
            Ground::Gravel => (0.03 + 0.3 * wear) * growth,
            Ground::Kerb => 2.4 * (0.2 + wear) * growth,
        } * look.density
            * if snow { 0.3 } else { 1.0 };
        let mut pk = Pick::at(owner.seed, (a + b + c) / 3.0, 0x6D0D);
        let expect = area * dens;
        let n = expect.floor() as usize + usize::from(pk.f() < expect.fract());
        for _ in 0..n.min(4000) {
            let (u, v) = (pk.f(), pk.f());
            let (u, v) = if u + v > 1.0 { (1.0 - u, 1.0 - v) } else { (u, v) };
            let p = a + (b - a) * u + (c - a) * v;
            if !matches!(site.ground, Ground::Kerb | Ground::Gravel) && covers.over(p) {
                continue;
            }
            let mut r = Pick::at(owner.seed, p, 0x9A55);
            let (q, q2) = (r.f(), r.f());
            if snow {
                // Dry stalks through the snow.
                tuft(&mut m, p, &mut r, weeds, lerp(0.08, 0.25, q), 5, 0.6);
                items += 1;
                continue;
            }
            match site.ground {
                Ground::Lawn => {
                    // Leaf litter under trees (most in parks), else the
                    // lawn's own life: tufts, clover, a daisy, a dandelion.
                    if under_crown(p) && r.f() < if park { 0.8 } else { 0.5 } {
                        leaves(&mut m, p, &mut r, 3 + (q2 * 5.0) as usize);
                    } else {
                        let x = r.f();
                        if x < 0.8 {
                            // A clump the mower left (rye, a tussock): some
                            // darker and coarser, some fresh and paler.
                            let shade = if q2 < 0.5 { 0.7 } else { 1.05 };
                            tuft(&mut m, p, &mut r, mulc(site.tone, shade), lerp(0.07, 0.18, q), 6, 0.25 + 0.4 * dry);
                        } else if x < 0.8 + 0.15 * (0.4 + wear) {
                            rosette(&mut m, p, &mut r, site.tone, if q2 < 0.5 { Some([0.85, 0.62, 0.02]) } else { None });
                        } else {
                            flowers(&mut m, p, &mut r, &DAISY, 2, (0.05, 0.1));
                        }
                    }
                }
                Ground::Rough => {
                    if under_crown(p) && r.f() < 0.5 {
                        leaves(&mut m, p, &mut r, 4 + (q2 * 5.0) as usize);
                    } else if r.f() < 0.85 {
                        tuft(&mut m, p, &mut r, site.tone, lerp(0.18, 0.45, q), 7, 0.25 + 0.5 * dry);
                    } else {
                        seed_heads(&mut m, p, &mut r, site.tone);
                    }
                }
                Ground::Bare | Ground::Gravel => {
                    if site.ground == Ground::Gravel && owner.land_use == Some(LandUse::Industrial) && !props_done[site.owner as usize] {
                        props_done[site.owner as usize] = true;
                        yard_clutter(&mut m, p, &mut r);
                    } else if r.f() < 0.6 {
                        tuft(&mut m, p, &mut r, [gc.weeds[0] * 3.0, gc.weeds[1] * 3.0, gc.weeds[2] * 3.0], lerp(0.08, 0.3, q), 6, 0.3 + 0.5 * dry);
                    } else {
                        rosette(&mut m, p, &mut r, [gc.weeds[0] * 3.0, gc.weeds[1] * 3.0, gc.weeds[2] * 3.0], (q2 < 0.4).then_some([0.85, 0.62, 0.02]));
                    }
                }
                Ground::Bed => {
                    // Drifts: one kind of flower in each 1.6 m patch of a bed.
                    let cell = Vec3::new((p.x / 1.6).floor(), 0.0, (p.z / 1.6).floor());
                    let mut d = Pick::at(owner.seed, cell, 0xF10);
                    let kind = &FLOWERS[(d.f() * FLOWERS.len() as f32) as usize % FLOWERS.len()];
                    flowers(&mut m, p, &mut r, kind, 3 + (q2 * 4.0) as usize, kind.height);
                    if !props_done[site.owner as usize] && matches!(owner.land_use, Some(LandUse::Residential) | None) {
                        props_done[site.owner as usize] = true;
                        garden_props(&mut m, p, &mut r);
                    }
                }
                Ground::Veg => {
                    // Rows 0.4 m apart: snap across to a row.
                    let q = Vec3::new(p.x, p.y, (p.z / 0.4).round() * 0.4);
                    rosette(&mut m, q, &mut r, [0.07, 0.16, 0.04], None);
                }
                Ground::Kerb => {
                    // Interpolated distance from the soft edge: weeds hug
                    // it (most within 30 cm), and the gutter by the kerb.
                    let w = 1.0 - u - v;
                    let d = site.edge[0] * w + site.edge[1] * u + site.edge[2] * v;
                    let back = 1.0 - smooth(0.04, 0.4, d);
                    let kerb = if site.span > 0.05 { 1.0 - smooth(0.03, 0.18, site.span - d) } else { 0.0 };
                    if r.f() > back.max(kerb * 0.6) {
                        continue;
                    }
                    let tone = [gc.weeds[0] * 3.2, gc.weeds[1] * 3.2, gc.weeds[2] * 3.2];
                    if r.f() < 0.7 {
                        tuft(&mut m, p, &mut r, tone, lerp(0.05, 0.22, q) * (0.5 + wear), 5, 0.3 + 0.4 * dry);
                    } else {
                        rosette(&mut m, p, &mut r, tone, (q2 < 0.5).then_some([0.85, 0.62, 0.02]));
                    }
                }
            }
            items += 1;
        }
    }
    // Along a lawn's borders: on a home's or a park's lawn some runs are a
    // flower border (a strip of mixed flowers in drifts, 0.5-0.9 m deep),
    // the rest the long grass the mower misses along fences, walls and
    // paths (more where it is let go).
    for &(a, b, o) in &sites.borders {
        if items >= MAX_ITEMS {
            break;
        }
        let owner = sites.owners.get(o as usize).copied().unwrap_or(Owner { land_use: None, wear: 0.3, seed: 1 });
        let len = a.distance(b);
        let mut pk = Pick::at(owner.seed, (a + b) * 0.5, 0xB0D);
        let side = inward(a, b);
        let snow = snowed.get(o as usize).copied().unwrap_or(false);
        let gardened = !snow && matches!(owner.land_use, Some(LandUse::Residential) | Some(LandUse::Park) | Some(LandUse::Civic));
        let border = gardened && len > 1.5 && pk.f() < 0.4 * (1.0 - 0.6 * owner.wear);
        if border {
            let depth = pk.range(0.5, 0.9);
            let n = (len * depth * 4.5 * look.density) as usize;
            for _ in 0..n.min(500) {
                let p = a.lerp(b, pk.range(0.03, 0.97)) + side * pk.range(0.08, depth);
                if covers.over(p) {
                    continue;
                }
                let mut r = Pick::at(owner.seed, p, 0x7F);
                let cell = Vec3::new((p.x / 1.4).floor(), 0.0, (p.z / 1.4).floor());
                let mut d = Pick::at(owner.seed, cell, 0xF11);
                let kind = &FLOWERS[(d.f() * FLOWERS.len() as f32) as usize % FLOWERS.len()];
                let stems = 3 + (r.f() * 4.0) as usize;
                flowers(&mut m, p, &mut r, kind, stems, kind.height);
                items += 1;
            }
            if !props_done[o as usize] && owner.land_use == Some(LandUse::Residential) {
                props_done[o as usize] = true;
                let p = a.lerp(b, pk.f()) + side * (depth + 0.3);
                if !covers.over(p) {
                    let mut r = Pick::at(owner.seed, p, 0x5A);
                    garden_props(&mut m, p, &mut r);
                }
            }
            continue;
        }
        let per_m = (1.6 + 3.0 * owner.wear) * growth * look.density * if snow { 0.4 } else { 1.0 };
        let n = (len * per_m) as usize;
        for _ in 0..n.min(600) {
            let on = a.lerp(b, pk.f());
            // Hugging the line, a clump spilling a little over it, but not
            // where a path runs out over the lawn's edge.
            let p = on + side * pk.range(-0.05, 0.18);
            if covers.over(p) || covers.over(on + side * 0.1) {
                continue;
            }
            let mut r = Pick::at(owner.seed, p, 0x77);
            let q = r.f();
            let tone = if snow { weeds } else { [0.06, 0.13, 0.035] };
            tuft(&mut m, p, &mut r, tone, lerp(0.16, 0.38, q) * (0.75 + 0.5 * owner.wear), 9, 0.3 + 0.4 * dry);
            items += 1;
        }
    }
    m
}

/// A flower: its petals' colour (linear) and the plants' height range.
pub struct Flower {
    pub petals: [f32; 3],
    pub centre: [f32; 3],
    pub size: f32,
    pub height: (f32, f32),
}

/// Bedding and border flowers of real gardens, at their real heights and
/// head sizes (linear colours): geraniums, French marigolds, lavender,
/// roses, salvias, white alyssum, purple petunias, yellow coreopsis.
pub const FLOWERS: [Flower; 8] = [
    Flower { petals: [0.62, 0.03, 0.05], centre: [0.4, 0.02, 0.03], size: 0.05, height: (0.25, 0.4) },
    Flower { petals: [0.85, 0.32, 0.01], centre: [0.5, 0.12, 0.0], size: 0.045, height: (0.15, 0.3) },
    Flower { petals: [0.24, 0.17, 0.5], centre: [0.2, 0.14, 0.42], size: 0.03, height: (0.35, 0.55) },
    Flower { petals: [0.75, 0.16, 0.3], centre: [0.6, 0.12, 0.2], size: 0.07, height: (0.4, 0.7) },
    Flower { petals: [0.5, 0.02, 0.04], centre: [0.4, 0.01, 0.03], size: 0.025, height: (0.3, 0.5) },
    Flower { petals: [0.8, 0.8, 0.76], centre: [0.75, 0.7, 0.4], size: 0.025, height: (0.08, 0.15) },
    Flower { petals: [0.28, 0.06, 0.42], centre: [0.9, 0.85, 0.3], size: 0.06, height: (0.15, 0.3) },
    Flower { petals: [0.9, 0.7, 0.03], centre: [0.4, 0.2, 0.02], size: 0.04, height: (0.3, 0.5) },
];

/// Lawn daisies.
const DAISY: Flower = Flower { petals: [0.85, 0.85, 0.82], centre: [0.9, 0.7, 0.05], size: 0.018, height: (0.04, 0.08) };

/// One vertex: position, a normal leaning up (so a clump lights like a
/// canopy, not like flat cards), colour, its height over the root and the
/// plant's phase.
fn vert(m: &mut MeshData, p: Vec3, n: Vec3, c: [f32; 3], h: f32, phase: f32) -> u32 {
    let k = m.positions.len() as u32;
    m.positions.push(p.into());
    m.normals.push(n.normalize_or(Vec3::Y).into());
    m.colors.push([c[0], c[1], c[2], 1.0]);
    m.uvs.push([0.0, h]);
    m.aux.push([h, phase]);
    k
}

fn mulc(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn mixc(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Straw: dry grass tips.
const STRAW: [f32; 3] = [0.42, 0.36, 0.16];

/// One blade: a thin triangle from the root, leaning `lean` (a unit
/// direction in plan) by `bend` of its height, dark at the foot.
#[allow(clippy::too_many_arguments)]
fn blade(m: &mut MeshData, root: Vec3, lean: Vec2, h: f32, w: f32, foot: [f32; 3], tip: [f32; 3], phase: f32, bend: f32) {
    let side = Vec3::new(-lean.y, 0.0, lean.x) * (w * 0.5);
    let top = root + Vec3::new(lean.x * h * bend, h, lean.y * h * bend);
    let face = side.cross(top - root).normalize_or(Vec3::Y);
    let face = if face.y < 0.0 { -face } else { face };
    let n = face * 0.35 + Vec3::Y * 0.65;
    let a = vert(m, root - side, n, foot, 0.0, phase);
    let b = vert(m, root + side, n, foot, 0.0, phase);
    let c = vert(m, top, n, tip, h, phase);
    m.indices.extend_from_slice(&[a, b, c]);
}

/// A clump of grass: `blades` blades round a point, `h` tall, its greens
/// from the ground's `tone`, `dry` (0..1) of its tips straw.
fn tuft(m: &mut MeshData, p: Vec3, r: &mut Pick, tone: [f32; 3], h: f32, blades: usize, dry: f32) {
    let phase = r.f();
    let base = mixc(mulc(tone, 0.55), [0.03, 0.05, 0.02], 0.35);
    let spin = r.f() * std::f32::consts::TAU;
    for k in 0..blades {
        let a = spin + k as f32 / blades as f32 * std::f32::consts::TAU + r.range(-0.4, 0.4);
        let lean = Vec2::new(a.cos(), a.sin());
        let off = Vec3::new(lean.x, 0.0, lean.y) * r.range(0.0, 0.03);
        let hk = h * r.range(0.55, 1.1);
        let tip = mixc(mulc(tone, r.range(1.15, 1.6)), STRAW, (dry * r.range(0.3, 1.3)).clamp(0.0, 1.0));
        blade(m, p + off + Vec3::Y * 0.01, lean, hk, r.range(0.016, 0.03), base, tip, phase, r.range(0.25, 0.6));
    }
}

/// A flat rosette of broad leaves (a dandelion, plantain, a lettuce), with
/// a flower in it now and then.
fn rosette(m: &mut MeshData, p: Vec3, r: &mut Pick, tone: [f32; 3], bloom: Option<[f32; 3]>) {
    let phase = r.f();
    let n = 5 + (r.f() * 3.0) as usize;
    let spin = r.f() * std::f32::consts::TAU;
    let len = r.range(0.06, 0.14);
    let leaf = mixc(mulc(tone, 0.95), [0.05, 0.12, 0.03], 0.5);
    for k in 0..n {
        let a = spin + k as f32 / n as f32 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let s = Vec3::new(-d.z, 0.0, d.x) * len * 0.22;
        let o = p + Vec3::Y * 0.012;
        let tip = o + d * len + Vec3::Y * len * 0.25;
        let mid = o + d * len * 0.5 + Vec3::Y * len * 0.15;
        let i0 = vert(m, o, Vec3::Y, mulc(leaf, 0.6), 0.0, phase);
        let i1 = vert(m, mid - s, Vec3::Y, leaf, 0.0, phase);
        let i2 = vert(m, tip, Vec3::Y, mulc(leaf, 1.2), len * 0.25, phase);
        let i3 = vert(m, mid + s, Vec3::Y, leaf, 0.0, phase);
        m.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
    }
    if let Some(c) = bloom {
        let h = r.range(0.08, 0.2);
        let lean = Vec2::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0)).normalize_or(Vec2::X);
        blade(m, p, lean, h, 0.006, [0.05, 0.1, 0.03], [0.08, 0.16, 0.04], phase, 0.1);
        head(m, p + Vec3::new(lean.x * h * 0.1, h, lean.y * h * 0.1), 0.02, c, mulc(c, 0.7), h, phase, r);
    }
}

/// A flower head: a small disc of petals facing up and out (two crossed
/// four-petal stars), its centre darker.
#[allow(clippy::too_many_arguments)]
fn head(m: &mut MeshData, c: Vec3, size: f32, petals: [f32; 3], centre: [f32; 3], h: f32, phase: f32, r: &mut Pick) {
    let spin = r.f() * std::f32::consts::TAU;
    let tilt = Vec3::new(r.range(-0.3, 0.3), 1.0, r.range(-0.3, 0.3)).normalize();
    let mid = vert(m, c + tilt * size * 0.15, tilt, centre, h, phase);
    let petal_n = 6;
    let ring: Vec<u32> = (0..petal_n * 2)
        .map(|k| {
            let a = spin + k as f32 / (petal_n * 2) as f32 * std::f32::consts::TAU;
            let rr = if k % 2 == 0 { size } else { size * 0.45 };
            let d = Vec3::new(a.cos(), 0.0, a.sin());
            let d = (d - tilt * d.dot(tilt)).normalize_or(d);
            vert(m, c + d * rr - tilt * size * 0.1 * (k % 2) as f32, tilt, petals, h, phase)
        })
        .collect();
    for k in 0..ring.len() {
        m.indices.extend_from_slice(&[mid, ring[k], ring[(k + 1) % ring.len()]]);
    }
}

/// A clump of one kind of flower: `stems` stems with a head each and a few
/// leaves at the foot.
fn flowers(m: &mut MeshData, p: Vec3, r: &mut Pick, f: &Flower, stems: usize, height: (f32, f32)) {
    let phase = r.f();
    let leaf_tip = [0.07, 0.17, 0.04];
    for _ in 0..3 {
        let a = r.f() * std::f32::consts::TAU;
        blade(m, p, Vec2::new(a.cos(), a.sin()), height.0 * r.range(0.4, 0.7), 0.035, [0.02, 0.05, 0.015], leaf_tip, phase, 0.7);
    }
    for _ in 0..stems {
        let a = r.f() * std::f32::consts::TAU;
        let lean = Vec2::new(a.cos(), a.sin());
        let off = Vec3::new(lean.x, 0.0, lean.y) * r.range(0.0, 0.07);
        let h = r.range(height.0, height.1);
        let bend = r.range(0.05, 0.2);
        blade(m, p + off, lean, h, 0.007, [0.03, 0.07, 0.02], [0.06, 0.14, 0.035], phase, bend);
        let top = p + off + Vec3::new(lean.x * h * bend, h, lean.y * h * bend);
        let shade = r.range(0.8, 1.1);
        head(m, top, f.size * r.range(0.8, 1.2), mulc(f.petals, shade), f.centre, h, phase, r);
    }
}

/// Grass gone to seed: a few tall stalks with a pale head.
fn seed_heads(m: &mut MeshData, p: Vec3, r: &mut Pick, tone: [f32; 3]) {
    let phase = r.f();
    for _ in 0..3 {
        let a = r.f() * std::f32::consts::TAU;
        let lean = Vec2::new(a.cos(), a.sin());
        let h = r.range(0.45, 0.8);
        let tip = mixc(mulc(tone, 1.3), STRAW, 0.7);
        blade(m, p, lean, h, 0.008, mulc(tone, 0.5), tip, phase, 0.2);
        let top = p + Vec3::new(lean.x * h * 0.2, h, lean.y * h * 0.2);
        blade(m, top - Vec3::Y * 0.09, lean, 0.11, 0.025, STRAW, mulc(STRAW, 1.2), phase, 0.15);
    }
}

/// Fallen leaves: small flat ovals on the ground, browns, ochres and the
/// odd green one.
fn leaves(m: &mut MeshData, p: Vec3, r: &mut Pick, n: usize) {
    const COLS: [[f32; 3]; 5] = [[0.25, 0.11, 0.03], [0.36, 0.2, 0.04], [0.18, 0.09, 0.03], [0.45, 0.28, 0.05], [0.12, 0.14, 0.04]];
    for _ in 0..n {
        let c = COLS[(r.f() * COLS.len() as f32) as usize % COLS.len()];
        let q = p + Vec3::new(r.range(-0.35, 0.35), 0.012 + r.f() * 0.01, r.range(-0.35, 0.35));
        let a = r.f() * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin()) * r.range(0.03, 0.055);
        let s = Vec3::new(-d.z, 0.0, d.x) * 0.55;
        let n = Vec3::new(r.range(-0.2, 0.2), 1.0, r.range(-0.2, 0.2));
        let i = [vert(m, q - d, n, c, 0.0, 0.0), vert(m, q + s, n, c, 0.0, 0.0), vert(m, q + d, n, mulc(c, 0.85), 0.0, 0.0), vert(m, q - s + Vec3::Y * 0.004, n, mulc(c, 1.1), 0.0, 0.0)];
        m.indices.extend_from_slice(&[i[0], i[1], i[2], i[0], i[2], i[3]]);
    }
}

/// A box with flat-shaded faces (props).
fn boxed(m: &mut MeshData, c: Vec3, size: Vec3, yaw: f32, col: [f32; 3]) {
    let start = m.positions.len();
    m.boxed(c, size, yaw, [col[0], col[1], col[2], 1.0]);
    pad_aux(m, start);
}

fn pad_aux(m: &mut MeshData, start: usize) {
    let n = m.positions.len();
    m.aux.resize(start, [0.0; 2]);
    m.aux.resize(n, [0.0; 2]);
    m.uvs.resize(n, [0.0; 2]);
}

/// A garden's bits by its beds: terracotta pots with a plant (a pair or a
/// trio), sometimes a bird bath or a gnome.
fn garden_props(m: &mut MeshData, p: Vec3, r: &mut Pick) {
    let terracotta = [0.45, 0.16, 0.07];
    let pots = 1 + (r.f() * 3.0) as usize;
    for k in 0..pots {
        let q = p + Vec3::new(r.range(-0.6, 0.6), 0.0, r.range(-0.6, 0.6)) + Vec3::X * k as f32 * 0.4;
        let rad = r.range(0.12, 0.22);
        let h = rad * r.range(1.1, 1.5);
        let start = m.positions.len();
        m.lathe(Vec2::new(q.x, q.z), &[(rad * 0.65, q.y), (rad, q.y + h), (rad * 1.08, q.y + h), (rad * 1.08, q.y + h + 0.03), (rad * 0.9, q.y + h + 0.03), (0.0, q.y + h - 0.02)], 10, [terracotta[0], terracotta[1], terracotta[2], 1.0]);
        pad_aux(m, start);
        let f = &FLOWERS[(r.f() * FLOWERS.len() as f32) as usize % FLOWERS.len()];
        flowers(m, q + Vec3::Y * (h - 0.02), r, f, 4, (f.height.0 * 0.6, f.height.1 * 0.6));
    }
    if r.f() < 0.3 {
        // A concrete bird bath (bowl ~0.5 m across on a 0.7 m pedestal).
        let q = p + Vec3::new(r.range(-1.5, 1.5), 0.0, r.range(-1.5, 1.5));
        let start = m.positions.len();
        let y = q.y;
        m.lathe(Vec2::new(q.x, q.z), &[(0.16, y), (0.12, y + 0.06), (0.07, y + 0.1), (0.06, y + 0.6), (0.1, y + 0.66), (0.26, y + 0.72), (0.27, y + 0.76), (0.22, y + 0.74), (0.0, y + 0.7)], 12, [0.42, 0.41, 0.38, 1.0]);
        pad_aux(m, start);
    } else if r.f() < 0.25 {
        // A garden gnome, 0.3 m: red hat, blue coat, white beard.
        let q = p + Vec3::new(r.range(-1.0, 1.0), 0.0, r.range(-1.0, 1.0));
        let start = m.positions.len();
        m.lathe(Vec2::new(q.x, q.z), &[(0.07, q.y), (0.075, q.y + 0.12), (0.0, q.y + 0.13)], 8, [0.06, 0.12, 0.4, 1.0]);
        m.lathe(Vec2::new(q.x, q.z), &[(0.05, q.y + 0.12), (0.055, q.y + 0.18), (0.0, q.y + 0.19)], 8, [0.75, 0.75, 0.72, 1.0]);
        m.lathe(Vec2::new(q.x, q.z), &[(0.055, q.y + 0.18), (0.0, q.y + 0.31)], 8, [0.6, 0.03, 0.03, 1.0]);
        pad_aux(m, start);
    }
}

/// An industrial yard's leavings on its gravel: a stack of pallets and a
/// couple of oil drums, weeds round them.
fn yard_clutter(m: &mut MeshData, p: Vec3, r: &mut Pick) {
    let yaw = r.f() * std::f32::consts::TAU;
    let wood = [0.32, 0.22, 0.12];
    let stack = 1 + (r.f() * 5.0) as usize;
    for k in 0..stack {
        boxed(m, p + Vec3::Y * (0.072 + k as f32 * 0.144), Vec3::new(1.2, 0.144, 1.0), yaw + r.range(-0.08, 0.08), wood);
    }
    let drums = (r.f() * 3.0) as usize;
    const DRUM: [[f32; 3]; 3] = [[0.08, 0.15, 0.35], [0.4, 0.06, 0.04], [0.25, 0.25, 0.24]];
    for k in 0..drums {
        let q = p + Vec3::new(yaw.cos(), 0.0, yaw.sin()) * (1.2 + k as f32 * 0.62);
        let c = DRUM[(r.f() * 3.0) as usize % 3];
        let start = m.positions.len();
        m.cylinder_capped(Vec2::new(q.x, q.z), 0.29, 0.29, q.y, q.y + 0.88, 12, false, true, [c[0], c[1], c[2], 1.0]);
        pad_aux(m, start);
    }
    tuft(m, p + Vec3::new(0.7, 0.0, -0.6), r, [0.08, 0.14, 0.05], 0.35, 7, 0.4);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::MeshData;

    fn lawn_geo() -> Geometry {
        let mut g = Geometry::default();
        let sq = [Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0), Vec2::new(0.0, 10.0)];
        g.part(Surface::Lawn).ground_polygon(&sq, 0.03, [0.22, 0.34, 0.18, 1.0]);
        let bed = [Vec2::new(0.0, 10.0), Vec2::new(10.0, 10.0), Vec2::new(10.0, 11.0), Vec2::new(0.0, 11.0)];
        g.part(Surface::Mulch).ground_polygon(&bed, 0.05, [0.2, 0.12, 0.07, 1.0]);
        // A tree's crown over the lawn and a wall (ignored).
        g.part(Surface::Foliage).boxed(Vec3::new(5.0, 6.0, 5.0), Vec3::new(4.0, 3.0, 4.0), 0.0, [0.1, 0.2, 0.1, 1.0]);
        g.part(Surface::Brick).boxed(Vec3::new(20.0, 3.0, 5.0), Vec3::new(4.0, 6.0, 4.0), 0.0, [0.5, 0.2, 0.1, 1.0]);
        g
    }

    /// [r36-ground] A lawn and a bed give sites, the lawn's outline its
    /// borders, the crown its cells; walls give nothing.
    #[test]
    fn collect_finds_lawns_beds_borders_and_crowns() {
        let mut s = Sites::default();
        collect(&lawn_geo(), Owner { land_use: Some(LandUse::Residential), wear: 0.4, seed: 7 }, &mut s);
        assert!(s.sites.iter().any(|x| x.ground == Ground::Lawn));
        assert!(s.sites.iter().any(|x| x.ground == Ground::Bed));
        assert_eq!(s.borders.len(), 4, "the lawn's four sides: {:?}", s.borders);
        assert!(!s.crowns.is_empty());
        assert!(s.hi.x <= 10.01 && s.lo.x >= -0.01, "{:?} {:?}", s.lo, s.hi);
    }

    /// [r36-ground] The detail is the same every time for the same sites,
    /// has plants at a real scale, flowers in the bed and leaves under the
    /// crown, and a second UV per vertex (height over the root, phase).
    #[test]
    fn generate_is_deterministic_real_scale_and_swayable() {
        let mut s = Sites::default();
        collect(&lawn_geo(), Owner { land_use: Some(LandUse::Park), wear: 0.4, seed: 7 }, &mut s);
        let look = Look { climate: Climate::Temperate, density: 1.0 };
        let a = generate(&s, look);
        assert_eq!(a, generate(&s, look));
        assert!(a.indices.len() / 3 > 300, "{} triangles", a.indices.len() / 3);
        assert_eq!(a.aux.len(), a.positions.len());
        assert_eq!(a.uvs.len(), a.positions.len());
        let top = a.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!(top < 1.2 && top > 0.15, "plants a few dm tall, pots under a metre: {top}");
        assert!(a.aux.iter().all(|x| x[0] >= 0.0 && x[0] < 1.0 && x[1] >= 0.0 && x[1] <= 1.0));
        // Petals: some vertex far redder or bluer than any green.
        assert!(a.colors.iter().any(|c| c[0] > c[1] * 2.0 || c[2] > c[1] * 1.5), "flowers in the bed");
        // Leaf litter: flat, unswayed, brown, under the crown at (3..7).
        assert!(a.positions.iter().zip(&a.colors).zip(&a.aux).any(|((p, c), x)| x[0] == 0.0 && c[0] > c[1] * 1.3 && c[2] < 0.06 && p[1] < 0.06 && (3.0..7.0).contains(&p[0])));
        // A thinner tier: fewer.
        let thin = generate(&s, Look { density: 0.4, ..look });
        assert!(thin.indices.len() < a.indices.len());
    }

    /// [r36-ground] Paving with the weathering channel grows weeds at the
    /// soft back edge, more on a worn street.
    #[test]
    fn kerb_weeds_follow_the_wear() {
        let count = |wear: f32| {
            let mut g = Geometry::default();
            let m: &mut MeshData = g.part(Surface::Paving);
            m.ground_polygon(&[Vec2::new(0.0, 0.0), Vec2::new(40.0, 0.0), Vec2::new(40.0, 3.0), Vec2::new(0.0, 3.0)], 0.16, [0.5, 0.5, 0.5, 1.0]);
            // Back edge at z 0 (d 0), the kerb at z 3 (d 3, span 3).
            m.set_aux_with(0, |p| crate::weathering::edge_aux(wear, crate::weathering::pack_edge(p[2], 3.0)));
            let mut s = Sites::default();
            collect(&g, Owner { land_use: None, wear, seed: 3 }, &mut s);
            let out = generate(&s, Look { climate: Climate::Temperate, density: 1.0 });
            let near_back = out.positions.iter().filter(|p| p[2] < 0.6).count();
            let middle = out.positions.iter().filter(|p| p[2] > 1.2 && p[2] < 2.4).count();
            (out.indices.len() / 3, near_back, middle)
        };
        let (clean, _, _) = count(0.1);
        let (worn, back, mid) = count(0.8);
        assert!(worn > clean, "{worn} vs {clean}");
        assert!(back > 0 && mid == 0, "weeds hug the edge: {back} at the back, {mid} mid-pavement");
    }

    /// [r36-ground] Green by hue: a dull olive verge is green, earth is not.
    #[test]
    fn green_by_hue() {
        assert!(is_green([0.30, 0.30, 0.14]) > 0.5, "dry grass");
        assert!(is_green([0.2, 0.23, 0.19]) > 0.5, "a dull, greyed verge");
        assert!(is_green([0.34, 0.29, 0.22]) < 0.1, "earth");
        assert!(is_green([0.3, 0.3, 0.3]) < 0.1, "grey");
    }

    /// [r36-ground] (review 2) A front path laid over the lawn's polygon:
    /// nothing grows on it (no tufts, flowers or border), and the lawn beside
    /// it keeps its detail; binning carries the path along.
    #[test]
    fn nothing_grows_on_a_path_over_the_lawn() {
        let mut g = lawn_geo();
        // A 1.2 m path across the lawn, 2 cm over it.
        g.part(Surface::Paving).ground_polygon(&[Vec2::new(4.4, -0.5), Vec2::new(5.6, -0.5), Vec2::new(5.6, 11.5), Vec2::new(4.4, 11.5)], 0.05, [0.6, 0.6, 0.58, 1.0]);
        let mut s = Sites::default();
        collect(&g, Owner { land_use: Some(LandUse::Residential), wear: 0.4, seed: 7 }, &mut s);
        assert!(!s.covers.is_empty());
        let look = Look { climate: Climate::Temperate, density: 1.0 };
        let on_path = |m: &MeshData| m.positions.iter().zip(&m.aux).filter(|(p, x)| x[0] == 0.0 && p[0] > 4.5 && p[0] < 5.5).count();
        let a = generate(&s, look);
        assert_eq!(on_path(&a), 0, "roots on the path");
        assert!(a.indices.len() / 3 > 300, "the rest of the lawn still grows");
        let bins = s.clone().binned(4.0);
        let n: usize = bins.iter().map(|b| on_path(&generate(b, look))).sum();
        assert_eq!(n, 0, "roots on the path after binning");
    }

    /// [r46-estates] Two pieces of a lawn that meet within a hair are one
    /// lawn, wherever their corners lie and whether they share them or not:
    /// only its outline is a border.
    #[test]
    fn pieces_of_a_lawn_that_meet_have_no_border_between_them() {
        for x in [5.0, 5.01 - 1e-5, 5.0033] {
            for corner in [None, Some(3.0), Some(0.03)] {
                let mut g = Geometry::default();
                let mut lay = |x0: f32, x1: f32, y0: f32, y1: f32| g.part(Surface::Lawn).ground_polygon(&[Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)], 0.03, [0.2, 0.4, 0.15, 1.0]);
                lay(0.0, x, 0.0, 8.0);
                match corner {
                    None => lay(x + 2e-5, 10.0, 0.0, 8.0),
                    Some(y) => {
                        lay(x + 2e-5, 10.0, 0.0, y);
                        lay(x + 2e-5, 10.0, y, 8.0);
                    }
                }
                let mut s = Sites::default();
                collect(&g, Owner { land_use: Some(LandUse::Residential), wear: 0.4, seed: 7 }, &mut s);
                assert!(s.borders.iter().all(|(a, b, _)| [a.x, b.x].iter().all(|v| *v < 0.01) || [a.x, b.x].iter().all(|v| *v > 9.99) || a.z == b.z && (a.z == 0.0 || a.z == 8.0)), "cut at {x}, {corner:?}: {:?}", s.borders);
                let long: f32 = s.borders.iter().map(|(a, b, _)| a.distance(*b)).sum();
                assert!((long - 36.0).abs() < 0.1, "cut at {x}, {corner:?}: {long} m of border");
            }
        }
    }

    /// [r36-ground] (review 5) A snowed lawn and bed: no flowers, no white
    /// blades, fewer tufts.
    #[test]
    fn snow_has_no_flowers_and_no_white_grass() {
        let mut g = lawn_geo();
        crate::climate::snow_cover(&mut g, 1.0);
        let mut s = Sites::default();
        collect(&g, Owner { land_use: Some(LandUse::Residential), wear: 0.4, seed: 7 }, &mut s);
        assert!(s.sites.iter().filter(|x| x.ground == Ground::Lawn).all(|x| is_snow(x.tone) > 0.5));
        let look = Look { climate: Climate::Arctic, density: 1.0 };
        let snowy = generate(&s, look);
        assert!(!snowy.colors.iter().any(|c| c[0] > c[1] * 2.0 || c[2] > c[1] * 1.5), "no flowers in snow");
        assert!(!snowy.colors.iter().any(|c| is_snow([c[0], c[1], c[2]]) > 0.5 && c[0] > 0.45), "no white blades");
        let mut green = Sites::default();
        collect(&lawn_geo(), Owner { land_use: Some(LandUse::Residential), wear: 0.4, seed: 7 }, &mut green);
        assert!(snowy.indices.len() < generate(&green, look).indices.len() / 2);
        assert!(is_snow([0.22, 0.34, 0.18]) < 0.1 && is_snow(crate::climate::SNOW) > 0.9);
    }

    /// [r36-ground] Binning keeps every site and border, each with its owner.
    #[test]
    fn binning_keeps_everything() {
        let mut s = Sites::default();
        let mut g = lawn_geo();
        g.part(Surface::Lawn).ground_polygon(&[Vec2::new(200.0, 0.0), Vec2::new(210.0, 0.0), Vec2::new(210.0, 10.0), Vec2::new(200.0, 10.0)], 0.03, [0.22, 0.34, 0.18, 1.0]);
        collect(&g, Owner { land_use: None, wear: 0.2, seed: 1 }, &mut s);
        let (n, b) = (s.sites.len(), s.borders.len());
        let bins = s.binned(64.0);
        assert!(bins.len() >= 2);
        assert_eq!(bins.iter().map(|x| x.sites.len()).sum::<usize>(), n);
        assert_eq!(bins.iter().map(|x| x.borders.len()).sum::<usize>(), b);
        assert!(bins.iter().all(|x| x.sites.iter().all(|s| (s.owner as usize) < x.owners.len())));
    }
}
