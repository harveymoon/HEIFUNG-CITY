//! [r20-arch] Gear on bare tower roofs (PD7 in `todo.md`). Found from the
//! finished mesh: a flat roof 7.5 m or more up with next to nothing on it
//! (a style that dresses its own roofs is left alone). It gets what a roof
//! of its kind carries: a block's water tanks on legs and a stair overrun;
//! an office or slab's plant room with louvres, chillers and the pipe run
//! between; a railing round an edge with no parapet. All mid detail (a
//! roof's gear is not seen from past 700 m; Matte and Concrete only, the
//! surfaces the layer has already, as each is a draw call per detail cell), at most 3 m tall (a rooftop
//! deck's stilts clear it), placed from a hash of the building's seed.

use super::footing::{rgba, Wall};
use crate::color::mul;
use super::parts::{louvres, pipe_pair};
use super::adjacency::Family;
use super::{Ctx, Style};
use crate::hash::rank01;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Vec2, Vec3};
use Surface::*;

/// Roofs lower than this are not towers.
const MIN_Y: f32 = 7.5;
/// A roof must be this big (square metres) to carry anything.
const MIN_AREA: f32 = 30.0;
/// Fewer triangles than this standing on it, away from its edge: bare.
const BARE: usize = 24;

/// One flat roof: its triangles (world xz), height and outline edges.
struct Roof {
    y: f32,
    tris: Vec<[Vec2; 3]>,
    edges: Vec<(Vec2, Vec2)>,
    area: f32,
    /// Sloped or flat faces over it (a pitched roof over a wall's top cap,
    /// a canopy): nothing goes where these are.
    cover: Vec<[Vec2; 3]>,
}

impl Roof {
    fn inside(&self, p: Vec2) -> bool {
        self.tris.iter().any(|t| {
            let (a, b, c) = (t[0], t[1], t[2]);
            let d = (b - a).perp_dot(c - a);
            if d.abs() < 1e-6 {
                return false;
            }
            let w0 = (b - p).perp_dot(c - p) / d;
            let w1 = (c - p).perp_dot(a - p) / d;
            w0 >= -1e-4 && w1 >= -1e-4 && 1.0 - w0 - w1 >= -1e-4
        })
    }
    fn edge_distance(&self, p: Vec2) -> f32 {
        self.edges.iter().map(|&(a, b)| seg_dist(p, a, b)).fold(f32::MAX, f32::min)
    }
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let l = ab.length_squared();
    let t = if l < 1e-8 { 0.0 } else { ((p - a).dot(ab) / l).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

/// [r42-look] A flat roof as `coat` asks after it: whether a point of the
/// mesh lies on it.
pub(super) struct Level {
    roof: Roof,
    lo: Vec2,
    hi: Vec2,
}

impl Level {
    pub(super) fn holds(&self, p: Vec3) -> bool {
        let q = Vec2::new(p.x, p.z);
        (p.y - self.roof.y).abs() < 0.12 && q.cmpge(self.lo).all() && q.cmple(self.hi).all() && self.roof.inside(q)
    }
}

/// [r42-look] Every flat roof big enough to read from the air, from a
/// shop's up.
pub(super) fn roof_levels(g: &Geometry) -> Vec<Level> {
    roofs_from(g, 2.8)
        .into_iter()
        .map(|roof| {
            let (lo, hi) = roof.tris.iter().flatten().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
            Level { roof, lo: lo - 0.02, hi: hi + 0.02 }
        })
        .collect()
}

/// The flat roofs of the base mesh (upward faces at one height), with
/// their outlines.
fn roofs(g: &Geometry) -> Vec<Roof> {
    roofs_from(g, MIN_Y)
}

fn roofs_from(g: &Geometry, min_y: f32) -> Vec<Roof> {
    let mut groups: Vec<(i32, Vec<[Vec2; 3]>)> = Vec::new();
    for s in Surface::ALL {
        if s.is_mark() || matches!(s, Glass | Foliage | Lawn | Tarp | Dirt | Asphalt | Paving | Pavers | Soil | Mulch | Gravel | Sand) {
            continue;
        }
        let m = g.get(s);
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            let l = n.length();
            if l < 1e-4 || n.y / l < 0.995 || p[0].y < min_y {
                continue;
            }
            let key = (p[0].y * 20.0).round() as i32;
            let tri = p.map(|q| Vec2::new(q.x, q.z));
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(tri),
                None => groups.push((key, vec![tri])),
            }
        }
    }
    let q = |p: Vec2| ((p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64);
    // Split each height into connected pieces (sharing a corner): the tops
    // of a row of boxes at one height are not one roof.
    let mut pieces: Vec<(i32, Vec<[Vec2; 3]>)> = Vec::new();
    for (key, tris) in groups {
        let mut parent: Vec<usize> = (0..tris.len()).collect();
        fn find(p: &mut [usize], i: usize) -> usize {
            let mut r = i;
            while p[r] != r {
                r = p[r];
            }
            let mut j = i;
            while p[j] != r {
                let n = p[j];
                p[j] = r;
                j = n;
            }
            r
        }
        let mut seen: std::collections::HashMap<(i64, i64), usize> = std::collections::HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            for v in t {
                if let Some(&j) = seen.get(&q(*v)) {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    parent[a] = b;
                } else {
                    seen.insert(q(*v), i);
                }
            }
        }
        let mut by_root: std::collections::BTreeMap<usize, Vec<[Vec2; 3]>> = std::collections::BTreeMap::new();
        for (i, t) in tris.iter().enumerate() {
            let r = find(&mut parent, i);
            by_root.entry(r).or_default().push(*t);
        }
        pieces.extend(by_root.into_values().map(|v| (key, v)));
    }
    pieces
        .into_iter()
        .filter_map(|(key, tris)| {
            let area: f32 = tris.iter().map(|t| (t[1] - t[0]).perp_dot(t[2] - t[0]).abs() * 0.5).sum();
            if area < MIN_AREA {
                return None;
            }
            // Outline: edges used by one triangle only.
            let mut count: std::collections::HashMap<((i64, i64), (i64, i64)), (usize, Vec2, Vec2)> = std::collections::HashMap::new();
            for t in &tris {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let (qa, qb) = (q(a), q(b));
                    let k2 = if qa < qb { (qa, qb) } else { (qb, qa) };
                    count.entry(k2).or_insert((0, a, b)).0 += 1;
                }
            }
            let mut edges: Vec<(Vec2, Vec2)> = count.into_values().filter(|e| e.0 == 1).map(|e| (e.1, e.2)).collect();
            edges.sort_by(|a, b| (a.0.x, a.0.y, a.1.x).partial_cmp(&(b.0.x, b.0.y, b.1.x)).unwrap_or(std::cmp::Ordering::Equal));
            Some(Roof { y: key as f32 / 20.0, tris, edges, area, cover: Vec::new() })
        })
        .collect()
}

/// Triangles standing on a roof away from its edge (a parapet and its
/// coping are at the edge), base and detail.
fn clutter(g: &Geometry, r: &Roof) -> usize {
    let mut n = 0;
    let mut visit = |m: &crate::mesh::MeshData| {
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
            let (lo, hi) = (p[0].y.min(p[1].y).min(p[2].y), p[0].y.max(p[1].y).max(p[2].y));
            // Standing on it, or sunk a little into it and rising out (a
            // raised pool's water and glow).
            if lo < r.y - 0.3 || hi < r.y + 0.05 || hi > r.y + 12.0 {
                continue;
            }
            let c = (p[0] + p[1] + p[2]) / 3.0;
            let c = Vec2::new(c.x, c.z);
            if r.inside(c) && r.edge_distance(c) > 1.0 {
                n += 1;
            }
        }
    };
    for m in g.iter().map(|(_, m)| m).chain([&g.plants()]) {
        visit(m);
    }
    for l in Lod::DETAIL {
        for (_, m) in g.detail_iter(l) {
            visit(m);
        }
    }
    n
}

/// Faces over a roof (not upright walls) within 15 m above it.
fn cover(g: &Geometry, r: &Roof) -> Vec<[Vec2; 3]> {
    let mut out = Vec::new();
    for m in g.iter().map(|(_, m)| m).chain([&g.plants()]) {
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            let l = n.length();
            if l < 1e-5 || (n.y / l).abs() < 0.2 {
                continue;
            }
            let hi = p[0].y.max(p[1].y).max(p[2].y);
            if hi < r.y + 0.1 || hi > r.y + 15.0 {
                continue;
            }
            let tri = p.map(|q| Vec2::new(q.x, q.z));
            let c = (tri[0] + tri[1] + tri[2]) / 3.0;
            if r.inside(c) || tri.iter().any(|q| r.inside(*q)) {
                out.push(tri);
            }
        }
    }
    out
}

/// [r45-crew] How much of a roof lies under glass or light at its own height:
/// a pool's water between its rims, which is no place for a chiller.
fn glazed(g: &Geometry, r: &Roof) -> f32 {
    let mut over = 0.0;
    for (_, m) in g.iter().filter(|(s, _)| *s == Glass || s.is_mark()) {
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            let c = (p[0] + p[1] + p[2]) / 3.0;
            if n.y > 0.995 * n.length() && (c.y - r.y).abs() < 0.3 && r.inside(Vec2::new(c.x, c.z)) {
                over += n.y * 0.5;
            }
        }
    }
    over / r.area
}

fn in_tri(t: &[Vec2; 3], p: Vec2) -> bool {
    let (a, b, c) = (t[0], t[1], t[2]);
    let d = (b - a).perp_dot(c - a);
    if d.abs() < 1e-6 {
        return false;
    }
    let w0 = (b - p).perp_dot(c - p) / d;
    let w1 = (c - p).perp_dot(a - p) / d;
    w0 >= 0.0 && w1 >= 0.0 && 1.0 - w0 - w1 >= 0.0
}

/// What a roof of this kind carries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kit {
    /// Water tanks on legs and a stair overrun (blocks of flats).
    Tanks,
    /// A plant room, chillers and condensers (offices, slabs, towers).
    Plant,
    /// [r42-look] Rows of solar panels, and the stair overrun.
    Solar,
    /// [r42-look] A roof garden: lawn and beds behind a planter's rim, shrubs.
    Garden,
}

/// [r42-look] What a building's roofs carry: mostly what its kind of
/// building does, some of the others by its seed, so a street of one style
/// is not a street of one roof.
fn kit(style: Style, seed: u64) -> Option<Kit> {
    let menu: &[(Kit, f32)] = match style.def().family {
        Family::Slum | Family::Walkup => &[(Kit::Tanks, 0.62), (Kit::Solar, 0.14), (Kit::Garden, 0.16), (Kit::Plant, 0.08)],
        Family::Slab | Family::Spire | Family::Office | Family::Luxury | Family::Retail | Family::Night | Family::Tech => &[(Kit::Plant, 0.5), (Kit::Garden, 0.2), (Kit::Solar, 0.18), (Kit::Tanks, 0.12)],
        _ => return None,
    };
    let mut r = nd_sim::hash::unit(nd_sim::hash::mix(seed, 0x700F));
    Some(menu.iter().find(|m| { r -= m.1; r < 0.0 }).unwrap_or(&menu[0]).0)
}

/// Dress the bare roofs of a finished building.
pub(super) fn dress(g: &mut Geometry, c: &Ctx, style: Style, walls: &[Wall]) {
    // The walled city's roofs are a jumble of their own (and its detail is
    // at its budget).
    if style == Style::WalledCity {
        return;
    }
    let Some(kit) = kit(style, c.seed) else { return };
    let mut bare: Vec<Roof> = roofs(g).into_iter().filter(|r| clutter(g, r) < BARE && glazed(g, r) < 0.4).collect();
    for r in bare.iter_mut() {
        r.cover = cover(g, r);
    }
    // A roof carrying a rooftop deck keeps its stilts clear.
    bare.retain(|r| !g.pads.iter().any(|p| p.y > r.y && p.y < r.y + 14.0 && r.inside(Vec2::new(p.x, p.z))));
    // The biggest two roofs at most.
    bare.sort_by(|a, b| b.area.total_cmp(&a.area));
    bare.truncate(2);
    if bare.is_empty() {
        return;
    }
    g.lod(Lod::Mid, |g| {
        for (i, r) in bare.iter().enumerate() {
            roof(g, c, kit, r, walls, i);
        }
    });
}

/// A spot on a roof for a footprint `hx` by `hz` (half sizes along the
/// lot's u and v) clear of its edge by `margin`, of walls rising through
/// it and of the spots taken: tried in hash order on a 1 m grid.
#[allow(clippy::too_many_arguments)]
fn spot(c: &Ctx, r: &Roof, walls: &[Wall], taken: &[(Vec2, f32, f32)], hx: f32, hz: f32, margin: f32, salt: f32) -> Option<Vec2> {
    let f = &c.frame;
    let local: Vec<Vec2> = r.tris.iter().flatten().map(|p| f.to_local(*p)).collect();
    let (lo, hi) = local.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let mut cands: Vec<(f32, Vec2)> = Vec::new();
    let mut v = lo.y + hz + margin;
    while v <= hi.y - hz - margin {
        let mut u = lo.x + hx + margin;
        while u <= hi.x - hx - margin {
            cands.push((rank01([u, v, salt]), Vec2::new(u, v)));
            u += 1.0;
        }
        v += 1.0;
    }
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, p) in cands {
        let corners = [Vec2::new(-hx, -hz), Vec2::new(hx, -hz), Vec2::new(hx, hz), Vec2::new(-hx, hz)].map(|d| f.to_world(p.x + d.x, p.y + d.y));
        let centre = f.to_world(p.x, p.y);
        if !corners.iter().chain(std::iter::once(&centre)).all(|q| r.inside(*q) && r.edge_distance(*q) >= margin) {
            continue;
        }
        // Open to the sky (not under a pitched roof or a canopy).
        if corners.iter().chain(std::iter::once(&centre)).any(|q| r.cover.iter().any(|t| in_tri(t, *q))) {
            continue;
        }
        // Clear of walls standing up through this roof (a tower over its
        // podium), by half a metre.
        let reach = hx.hypot(hz) + 0.5;
        if walls.iter().any(|w| w.y <= r.y + 0.1 && w.top > r.y + 0.4 && seg_dist(centre, w.a, w.b) < reach) {
            continue;
        }
        if taken.iter().any(|&(q, tx, tz)| (p.x - q.x).abs() < hx + tx + 0.8 && (p.y - q.y).abs() < hz + tz + 0.8) {
            continue;
        }
        return Some(p);
    }
    None
}

fn roof(g: &mut Geometry, c: &Ctx, kit: Kit, r: &Roof, walls: &[Wall], i: usize) {
    let f = &c.frame;
    let pal = c.palette;
    let y = r.y;
    let h = |k: u32| rank01([(c.seed % 7919) as f32 + i as f32 * 3.1, k as f32 * 1.37, y]);
    let mut taken: Vec<(Vec2, f32, f32)> = Vec::new();
    match kit {
        Kit::Tanks => {
            // One or two tanks on legs, and the stair overrun.
            let tanks = if r.area > 120.0 && h(1) < 0.6 { 2 } else { 1 };
            for k in 0..tanks {
                let rad = 0.8 + 0.35 * h(2 + k);
                if let Some(p) = spot(c, r, walls, &taken, rad, rad, 0.9, 11.0 + k as f32) {
                    taken.push((p, rad, rad));
                    let rust = h(5 + k) < 0.4 + 0.4 * c.wear;
                    let col = if rust { pal.rust } else { mul(pal.steel, 0.8) };
                    tank(g, c, p, y, rad, Matte, col);
                }
            }
            if let Some(p) = spot(c, r, walls, &taken, 1.3, 2.4, 0.8, 21.0) {
                taken.push((p, 1.3, 2.4));
                overrun(g, c, p, y, mul(pal.concrete(c.seed as usize), 0.9));
            }
        }
        Kit::Plant => {
            let (pw, pd) = ((r.area.sqrt() * 0.35).clamp(3.0, 7.0), (r.area.sqrt() * 0.22).clamp(2.4, 4.5));
            if let Some(p) = spot(c, r, walls, &taken, pw * 0.5, pd * 0.5, 1.0, 31.0) {
                taken.push((p, pw * 0.5, pd * 0.5));
                plant_room(g, c, p, y, pw, pd, mul(pal.concrete(c.seed as usize + 1), 0.92));
            }
            let chillers = if r.area > 200.0 { 2 } else { 1 };
            for k in 0..chillers {
                let w = 2.6 + 1.2 * h(40 + k);
                if let Some(p) = spot(c, r, walls, &taken, w * 0.5, 0.9, 1.0, 41.0 + k as f32) {
                    taken.push((p, w * 0.5, 0.9));
                    chiller_unit(g, c, p, y + 0.137, w, 1.7, mul(pal.steel, 0.88));
                    // The plinth it stands on.
                    f.bx(g, Concrete, p.x, y + 0.0685, p.y, Vec3::new(w + 0.3, 0.137, 2.0), mul(pal.concrete(0), 0.85));
                    // The pipe run to the plant room on low stands.
                    if let Some(&(q, qx, _)) = taken.first().filter(|t| t.0 != p) {
                        let a = Vec2::new(p.x + if q.x > p.x { w * 0.5 } else { -w * 0.5 }, p.y + 0.3);
                        let b = Vec2::new(q.x + if q.x > p.x { -qx } else { qx }, a.y);
                        if (b.x - a.x).abs() > 0.6 && r.inside(f.to_world(a.x, a.y)) && r.inside(f.to_world(b.x, b.y)) && r.inside(f.to_world((a.x + b.x) * 0.5, a.y)) {
                            let m = g.part(Matte);
                            for (dv, col) in [(0.0f32, mul(pal.steel, 0.6)), (0.22, [0.62, 0.62, 0.6])] {
                                m.beam(f.at(a.x, y + 0.55, a.y + dv), f.at(b.x, y + 0.55, b.y + dv), 0.14, rgba(col));
                            }
                            let n = ((b.x - a.x).abs() / 2.0).ceil() as i32;
                            for s in 0..=n {
                                let u = a.x + (b.x - a.x) * s as f32 / n as f32;
                                f.bx(g, Matte, u, y + 0.24, a.y + 0.11, Vec3::new(0.08, 0.48, 0.5), mul(pal.steel, 0.5));
                            }
                        }
                    }
                }
            }
            // A few condensers.
            for k in 0..(1 + (r.area / 150.0) as u32).min(3) {
                let s = 0.9 + 0.3 * h(60 + k);
                if let Some(p) = spot(c, r, walls, &taken, s * 0.7, s * 0.55, 0.9, 61.0 + k as f32) {
                    taken.push((p, s * 0.7, s * 0.55));
                    condenser(g, c, p, y, s);
                }
            }
        }
        Kit::Solar => {
            if let Some(p) = spot(c, r, walls, &taken, 1.3, 2.4, 0.8, 21.0) {
                taken.push((p, 1.3, 2.4));
                overrun(g, c, p, y, mul(pal.concrete(c.seed as usize), 0.9));
            }
            for k in 0..((r.area / 26.0) as u32).clamp(2, 14) {
                let w = 4.2 + 1.6 * (k % 2) as f32;
                if let Some(p) = spot(c, r, walls, &taken, w * 0.5, 0.75, 0.8, 71.0) {
                    taken.push((p, w * 0.5, 0.75));
                    solar_row(g, c, p, y, w);
                }
            }
        }
        Kit::Garden => {
            if let Some(p) = spot(c, r, walls, &taken, 1.3, 2.4, 0.8, 21.0) {
                taken.push((p, 1.3, 2.4));
                overrun(g, c, p, y, mul(pal.concrete(c.seed as usize), 0.9));
            }
            for k in 0..((r.area / 45.0) as u32).clamp(1, 6) {
                let (hx, hz) = (2.0 + 1.4 * h(80 + k), 1.4 + 1.2 * h(90 + k));
                if let Some(p) = spot(c, r, walls, &taken, hx, hz, 0.9, 81.0 + k as f32) {
                    taken.push((p, hx, hz));
                    bed(g, c, p, y, hx, hz, k);
                }
            }
        }
    }
    // [r42-look] The edge of a roof with no parapet of its own: a railing
    // (posts and two rails, 30 cm in from it) or a wall, low or high.
    let perimeter: f32 = r.edges.iter().map(|(a, b)| a.distance(*b)).sum();
    if i == 0 && perimeter < 160.0 && r.cover.is_empty() && !parapeted(g, r) {
        match (h(70) * 3.0) as u32 {
            0 => railing(g, r, y, mul(pal.steel, 0.55)),
            k => {
                let col = walls.iter().filter(|w| (w.top - y).abs() < 0.3).map(|w| (w.surface.base(), w.col)).next().unwrap_or((Concrete, pal.concrete(0)));
                parapet(g, r, y, if k == 1 { 0.72 } else { 1.38 }, col);
            }
        }
    }
}

/// [r42-look] A wall around a roof's edge, 20 cm thick, in the building's
/// own wall, with a coping: drawn at every distance (it is the building's
/// top line from afar).
fn parapet(g: &mut Geometry, r: &Roof, y: f32, high: f32, (s, col): (Surface, [f32; 3])) {
    g.lod(Lod::Base, |g| {
        for &(a, b) in &r.edges {
            let len = a.distance(b);
            if len < 0.5 {
                continue;
            }
            let t = (b - a) / len;
            let n = if r.inside((a + b) * 0.5 + t.perp() * 0.5) { t.perp() } else { -t.perp() };
            let mid = (a + b) * 0.5 + n * 0.115;
            let yaw = t.y.atan2(t.x);
            g.part(s).boxed(Vec3::new(mid.x, y + high * 0.5, mid.y), Vec3::new(len, high, 0.2), yaw, rgba(col));
            g.part(Concrete).boxed(Vec3::new(mid.x, y + high + 0.045, mid.y), Vec3::new(len + 0.06, 0.09, 0.3), yaw, rgba(mul(col, 1.18)));
        }
    });
}

/// [r42-look] One row of solar panels on a frame, tilted to the sun.
fn solar_row(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, w: f32) {
    let f = &c.frame;
    let (y0, y1, d) = (y + 0.25, y + 0.72, 0.68);
    let up = [f.at(p.x - w * 0.5, y0, p.y - d), f.at(p.x + w * 0.5, y0, p.y - d), f.at(p.x + w * 0.5, y1, p.y + d), f.at(p.x - w * 0.5, y1, p.y + d)];
    // The panels read from the air: always drawn, two faces.
    g.lod(Lod::Base, |g| {
        let m = g.part(Matte);
        m.quad_facing(up, Vec3::Y, rgba([0.016, 0.028, 0.075]));
        m.quad_facing([up[3], up[2], up[1], up[0]], Vec3::NEG_Y, rgba([0.2, 0.2, 0.2]));
    });
    let steel = mul(c.palette.steel, 0.6);
    let n = (w / 1.05).round() as i32;
    let m = g.part(Matte);
    for k in 0..=n {
        let t = k as f32 / n as f32;
        // The frames between the panels, a hair over them.
        m.beam(up[0].lerp(up[1], t) + Vec3::Y * 0.012, up[3].lerp(up[2], t) + Vec3::Y * 0.012, 0.025, rgba(steel));
        if k % 2 == 0 {
            let (a, b) = (up[0].lerp(up[1], t), up[3].lerp(up[2], t));
            m.beam(Vec3::new(a.x, y, a.z), a, 0.05, rgba(mul(steel, 0.7)));
            m.beam(Vec3::new(b.x, y, b.z), b, 0.05, rgba(mul(steel, 0.7)));
        }
    }
}

/// [r42-look] A bed of a roof garden: a planter's rim, grass in it and a few
/// shrubs.
fn bed(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, hx: f32, hz: f32, k: u32) {
    let f = &c.frame;
    let leaf = c.palette.foliage;
    g.lod(Lod::Base, |g| {
        f.bx(g, Concrete, p.x, y + 0.19, p.y, Vec3::new(hx * 2.0, 0.38, hz * 2.0), mul(c.palette.concrete(1), 0.9));
        let q = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(u, v)| f.at(p.x + u * (hx - 0.15), y + 0.41, p.y + v * (hz - 0.15)));
        g.part(Lawn).quad_facing(q, Vec3::Y, rgba(leaf));
        let n = 2 + (nd_sim::hash::mix(c.seed, k as u64) % 2) as i32;
        for s in 0..n {
            let u = p.x + (s as f32 + 0.5) / n as f32 * 2.0 * (hx - 0.6) - (hx - 0.6);
            let v = p.y + (rank01([u, k as f32, y]) - 0.5) * (hz - 0.6);
            let r = 0.45 + 0.35 * rank01([v, s as f32, y]);
            crate::trees::tree_tinted(g, f.to_world(u, v), y + 0.38, crate::trees::Species::Bush, r * 1.7, r, c.palette.bark, mul(leaf, 0.8 + 0.4 * rank01([u, v, 3.0])));
        }
    });
}

/// Whether a roof's edge has a wall standing round it (a parapet).
fn parapeted(g: &Geometry, r: &Roof) -> bool {
    let mut hits = 0;
    let probes: Vec<Vec2> = r.edges.iter().map(|&(a, b)| (a + b) * 0.5).collect();
    for s in Surface::ALL {
        let m = g.get(s);
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
            let (lo, hi) = (p[0].y.min(p[1].y).min(p[2].y), p[0].y.max(p[1].y).max(p[2].y));
            if hi < r.y + 0.4 || lo > r.y + 0.2 {
                continue;
            }
            let ce = (p[0] + p[1] + p[2]) / 3.0;
            let ce = Vec2::new(ce.x, ce.z);
            if probes.iter().any(|q| q.distance(ce) < 3.0) {
                hits += 1;
            }
        }
    }
    hits >= probes.len().max(1)
}

fn railing(g: &mut Geometry, r: &Roof, y: f32, col: [f32; 3]) {
    let m = g.part(Matte);
    let c4 = rgba(col);
    for &(a, b) in &r.edges {
        let len = a.distance(b);
        if len < 1.0 {
            continue;
        }
        let t = (b - a) / len;
        // Inward: the side of the edge the roof is on.
        let mut n = t.perp();
        let mid = (a + b) * 0.5;
        if !r.inside(mid + n * 0.5) {
            n = -n;
        }
        let (a, b) = (a + n * 0.3 + t * 0.15, b + n * 0.3 - t * 0.15);
        let p3 = |p: Vec2, yy: f32| Vec3::new(p.x, yy, p.y);
        m.beam(p3(a, y + 1.063), p3(b, y + 1.063), 0.05, c4);
        m.beam(p3(a, y + 0.571), p3(b, y + 0.571), 0.035, c4);
        let posts = (len / 2.4).ceil().max(1.0) as i32;
        for k in 0..=posts {
            let p = a + (b - a) * (k as f32 / posts as f32);
            m.beam(p3(p, y), p3(p, y + 1.047), 0.045, c4);
        }
    }
}

/// A water tank on four legs: a drum with a domed lid, a ladder.
fn tank(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, r: f32, s: Surface, col: [f32; 3]) {
    let f = &c.frame;
    let w = f.to_world(p.x, p.y);
    let legs = 0.55;
    for (du, dv) in [(-0.6f32, -0.6f32), (0.6, -0.6), (0.6, 0.6), (-0.6, 0.6)] {
        f.bx(g, Matte, p.x + du * r, y + legs * 0.5, p.y + dv * r, Vec3::new(0.1, legs, 0.1), mul(col, 0.5));
    }
    let drum = 1.5;
    g.part(s).cylinder(w, r, r, y + legs, y + legs + drum, 12, rgba(col));
    g.part(s).cylinder(w, r, r * 0.25, y + legs + drum, y + legs + drum + 0.35, 12, rgba(mul(col, 0.85)));
    // Hoops round the drum and a ladder up one side.
    for k in [0.3f32, 0.75, 1.2] {
        g.part(Matte).cylinder(w, r + 0.012, r + 0.012, y + legs + k, y + legs + k + 0.05, 12, rgba(mul(col, 0.6)));
    }
    let lad = f.dir3(Vec2::new(0.0, -1.0));
    let base = Vec3::new(w.x, 0.0, w.y) + lad * (r + 0.12);
    let side = Vec3::new(lad.z, 0.0, -lad.x) * 0.2;
    let m = g.part(Matte);
    for sd in [-1.0f32, 1.0] {
        m.beam(base + side * sd + Vec3::Y * y, base + side * sd + Vec3::Y * (y + legs + drum + 0.2), 0.04, rgba(mul(col, 0.45)));
    }
    let mut yy = y + 0.3;
    while yy < y + legs + drum {
        m.beam(base - side + Vec3::Y * yy, base + side + Vec3::Y * yy, 0.03, rgba(mul(col, 0.45)));
        yy += 0.3;
    }
}

/// A stair overrun: a small concrete box with a door and a vent.
fn overrun(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, col: [f32; 3]) {
    let f = &c.frame;
    // [sc-buildings] Housing for the top flight of a dog-leg stair: two
    // 1.1 m flights and their landings, 2.6 x 4.8 m in plan (Approved
    // Document K / IBC 1011: 0.28 m goings, 18 risers to a 3.1 m storey;
    // it was 2.6 x 2.2 m, too short for any stair), 2.8 m high over the
    // 2.0 m headroom.
    let (w, d, h) = (2.6f32, 4.8f32, 2.8f32);
    f.bx(g, Concrete, p.x, y + h * 0.5, p.y, Vec3::new(w, h, d), col);
    f.bx(g, Concrete, p.x, y + h + 0.06, p.y, Vec3::new(w + 0.16, 0.12, d + 0.16), mul(col, 1.1));
    // The door on the -v side (towards the street) and a louvre over it.
    let door = [Vec2::new(p.x - 0.45, p.y - d * 0.5 - 0.012), Vec2::new(p.x + 0.45, p.y - d * 0.5 - 0.012)];
    let out = f.dir3(Vec2::new(0.0, -1.0));
    let m = g.part(Matte);
    m.quad_facing([f.at(door[0].x, y + 0.02, door[0].y), f.at(door[1].x, y + 0.02, door[1].y), f.at(door[1].x, y + 2.1, door[1].y), f.at(door[0].x, y + 2.1, door[0].y)], out, rgba([0.3, 0.32, 0.33]));
}

/// A plant room: a panel box with louvre bands, a door and a coping.
fn plant_room(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, w: f32, d: f32, col: [f32; 3]) {
    let f = &c.frame;
    let h = 2.8f32;
    f.bx(g, Concrete, p.x, y + h * 0.5, p.y, Vec3::new(w, h, d), col);
    f.bx(g, Concrete, p.x, y + h + 0.07, p.y, Vec3::new(w + 0.2, 0.14, d + 0.2), mul(col, 1.08));
    louvres(g, f, p, y + 0.9, w * 0.8, 1.5, d, 0.0, mul(col, 0.45));
    let out = f.dir3(Vec2::new(-1.0, 0.0));
    let x = p.x - w * 0.5 - 0.012;
    g.part(Matte).quad_facing([f.at(x, y + 0.02, p.y - 0.5), f.at(x, y + 0.02, p.y + 0.5), f.at(x, y + 2.1, p.y + 0.5), f.at(x, y + 2.1, p.y - 0.5)], out, rgba([0.28, 0.3, 0.31]));
    // A vent hood on top.
    f.bx(g, Matte, p.x + w * 0.25, y + h + 0.35, p.y, Vec3::new(0.7, 0.4, 0.7), mul(c.palette.steel, 0.75));
}

/// A packaged condenser on sleepers with its fan guard and louvres.
fn condenser(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, s: f32) {
    let f = &c.frame;
    let steel = c.palette.steel;
    f.bx(g, Matte, p.x, y + 0.083 + s * 0.45, p.y, Vec3::new(s * 1.3, s * 0.9, s), mul(steel, 0.85));
    for dv in [-0.3f32, 0.3] {
        f.bx(g, Matte, p.x, y + 0.0415, p.y + dv * s, Vec3::new(s * 1.45, 0.083, 0.12), mul(steel, 0.4));
    }
    let top = y + 0.083 + s * 0.9;
    let w = f.to_world(p.x, p.y);
    g.part(Matte).cylinder(w, s * 0.36, s * 0.36, top, top + 0.04, 12, rgba(mul(steel, 0.2)));
    super::parts::fan_guard(g, w, top + 0.045, s * 0.34, f.yaw(), steel);
    louvres(g, f, p, y + 0.083, s * 1.3, s * 0.9, s, 0.0, mul(steel, 0.55));
    pipe_pair(g, f, Vec2::new(p.x + s * 0.65, p.y + s * 0.25), y, y + 0.083 + s * 0.3, 0.6, mul(steel, 0.5));
}

/// A chiller in the layer's own surfaces: a casing, fans in guards on top,
/// louvred sides (cf. `parts::chiller`, which draws in panel and metal).
fn chiller_unit(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, w: f32, d: f32, col: [f32; 3]) {
    let f = &c.frame;
    let h = 2.1;
    f.bx(g, Matte, p.x, y + h * 0.5, p.y, Vec3::new(w, h, d), col);
    let fans = (w / 2.0).floor().max(1.0) as i32;
    for i in 0..fans {
        let u = p.x - w * 0.5 + (i as f32 + 0.5) * (w / fans as f32);
        let wq = f.to_world(u, p.y);
        let fr = (0.85f32).min(d * 0.42);
        g.part(Matte).cylinder(wq, fr, fr, y + h, y + h + 0.25, 12, rgba(mul(col, 0.25)));
        super::parts::fan_guard(g, wq, y + h + 0.263, fr * 0.96, f.yaw(), mul(col, 0.8));
    }
    louvres(g, f, p, y, w, h * 0.8, d, 0.0, mul(col, 0.6));
}
