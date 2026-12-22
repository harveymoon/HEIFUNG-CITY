//! [r20-arch] The foot and the corners of every mass, found from the
//! finished base mesh so every style gets them without each generator
//! drawing its own (PD10, PD13 in `todo.md`):
//!
//! - a **base course** (mid detail): a darker cast band 0.55 m high (0.45 m
//!   on sheds) standing 3.4 cm proud where a wall meets the ground, cut
//!   round doors, shopfront glass, roller doors and porches that come down
//!   to the paving;
//! - a **corner bead** (mid detail) up every outside corner of a render,
//!   concrete or panel mass: a narrow paler pilaster wrapping the corner
//!   with a chamfer, so the edge catches the light instead of ending in a
//!   perfect knife edge;
//! - **quoins** (mid detail, cast stone) up the outside corners of stone masses and
//!   about half the brick ones: alternating long and short blocks.
//!
//! Everything is a pure function of the base mesh (and the building seed
//! for the brick quoins): no RNG draws, the same from every camera.

use super::Ctx;
use crate::color::{mix, mul};
use crate::surface::{Geometry, Lod, Surface};
use glam::{Vec2, Vec3};
use Surface::*;

/// The base course's height over the paving (masonry; sheds get
/// [`SHED_COURSE`]).
pub const COURSE: f32 = 0.553;
const SHED_COURSE: f32 = 0.453;
/// How far the base course stands proud of its wall: in front of the
/// frames (3 cm) and graffiti, behind shopfront glass (4 cm).
pub const COURSE_PROUD: f32 = 0.0338;
/// The corner bead's and quoins' depth off the wall.
pub const CORNER_PROUD: f32 = 0.0372;
/// Each arm of a corner bead, along its face.
const BEAD_ARM: f32 = 0.115;
/// The chamfer cut off the bead's corner (each way).
const BEAD_CHAMFER: f32 = 0.04;
/// A wall must stand this tall to count as a mass (not a fence, kerb or
/// planter).
const MIN_WALL: f32 = 2.2;
/// Quoins stop this high (a tall stone or brick mass keeps a plain corner
/// above).
const QUOIN_TOP: f32 = 10.0;

/// What a wall's surface makes its corners.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Corner {
    None,
    Bead,
    Quoin,
}

/// A wall quad's bottom edge: `a` to `b` (world xz) at height `y`, its top
/// at `top`, facing `out`, with the wall's colour and what kind of corner
/// it makes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wall {
    pub a: Vec2,
    pub b: Vec2,
    pub out: Vec2,
    pub y: f32,
    pub top: f32,
    pub col: [f32; 3],
    pub surface: Surface,
    /// [r41-districts] The quad is a rectangle (its top corner stands over
    /// an end of the bottom edge), not a gable's triangle: what is drawn
    /// up to `top` along the whole wall stays on it.
    pub rect: bool,
}

impl Wall {
    fn len(&self) -> f32 {
        self.a.distance(self.b)
    }
    pub(super) fn tangent(&self) -> Vec2 {
        (self.b - self.a).normalize_or_zero()
    }
}

fn wall_kind(s: Surface) -> Option<Corner> {
    Some(match s {
        Plaster | WornPlaster | Concrete | WornConcrete | Panel | Tile | WornPanel | Stucco => Corner::Bead,
        Brick | WornBrick | Stone => Corner::Quoin,
        Metal | WornMetal | Rust | Wood | Siding => Corner::None,
        _ => return None,
    })
}

fn is_shed(s: Surface) -> bool {
    matches!(s, Metal | WornMetal | Rust | Wood)
}

fn v3(p: [f32; 3]) -> Vec3 {
    Vec3::from_array(p)
}

/// Every vertical wall quad's bottom edge in the base mesh's wall
/// surfaces: the triangle of the quad that holds both bottom corners.
fn walls(g: &Geometry) -> Vec<Wall> {
    walls_min(g, MIN_WALL)
}

/// [r41-districts] The walls at least `min_h` tall, gables and all (the
/// wall finish takes the rectangles of sheds and shacks too, from 1.5 m).
pub(super) fn walls_min(g: &Geometry, min_h: f32) -> Vec<Wall> {
    let mut out = Vec::new();
    for s in Surface::ALL {
        if wall_kind(s).is_none() {
            continue;
        }
        let m = g.get(s);
        // The edges of the mesh (corners to 2 cm), to tell a rectangle (an
        // edge along its top) from a gable or a sawtooth's sloped end (whose
        // next tooth's high corner may stand over its low end).
        let key = |p: Vec3| ((p.x * 50.0).round() as i32, (p.y * 50.0).round() as i32, (p.z * 50.0).round() as i32);
        let mut edges: std::collections::HashSet<((i32, i32, i32), (i32, i32, i32))> = std::collections::HashSet::new();
        for t in m.indices.chunks_exact(3) {
            let q = [v3(m.positions[t[0] as usize]), v3(m.positions[t[1] as usize]), v3(m.positions[t[2] as usize])].map(key);
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                edges.insert(if q[i] < q[j] { (q[i], q[j]) } else { (q[j], q[i]) });
            }
        }
        let edge = |a: Vec3, b: Vec3| {
            let (ka, kb) = (key(a), key(b));
            edges.contains(&if ka < kb { (ka, kb) } else { (kb, ka) })
        };
        for tri in m.indices.chunks_exact(3) {
            let p = [v3(m.positions[tri[0] as usize]), v3(m.positions[tri[1] as usize]), v3(m.positions[tri[2] as usize])];
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            let nl = n.length();
            if nl < 1e-6 || (n.y / nl).abs() > 0.02 {
                continue;
            }
            let ymin = p.iter().map(|q| q.y).fold(f32::MAX, f32::min);
            // The two corners on the bottom edge and the one above.
            let low: Vec<usize> = (0..3).filter(|&k| p[k].y < ymin + 0.01).collect();
            if low.len() != 2 {
                continue;
            }
            let hi = 3 - low[0] - low[1];
            let top = p[hi].y;
            if top - ymin < min_h {
                continue;
            }
            let (a, b) = (Vec2::new(p[low[0]].x, p[low[0]].z), Vec2::new(p[low[1]].x, p[low[1]].z));
            if a.distance(b) < 0.8 {
                continue;
            }
            let apex = Vec2::new(p[hi].x, p[hi].z);
            // A rectangle: the apex over one end and a corner as high over
            // the other.
            let (pa, pb) = (p[low[0]], p[low[1]]);
            let rect = (apex.distance(a) < 0.05 && edge(p[hi], Vec3::new(pb.x, top, pb.z))) || (apex.distance(b) < 0.05 && edge(p[hi], Vec3::new(pa.x, top, pa.z)));
            // Facing: the winding (the side drawn, as back faces are
            // culled); a footprint wound either way is drawn outward.
            let o = Vec2::new(n.x, n.z).normalize_or_zero();
            let t = (b - a).normalize_or_zero();
            // Order the ends so the outside is on the right of travel
            // (t.perp_dot(out) < 0), as the corner test below expects.
            let (a, b) = if t.perp_dot(o) < 0.0 { (a, b) } else { (b, a) };
            // The quad's top over this edge: its highest corner (the other
            // triangle holds the rest at the same height for a box face).
            let c = m.colors[tri[0] as usize];
            out.push(Wall { a, b, out: o, y: ymin, top, col: [c[0], c[1], c[2]], surface: s, rect });
        }
    }
    out
}

/// [r25-dense] The walls, for `denser::dress`.
pub(super) fn walls_of(g: &Geometry) -> Vec<Wall> {
    walls(g)
}

#[cfg(test)]
pub(super) fn walls_for_test(g: &Geometry) -> Vec<Wall> {
    walls(g)
}

/// Things in front of a wall that come down to its foot: an interval
/// along the wall (from `a`) the base course leaves out.
fn cuts(g: &Geometry, w: &Wall) -> Vec<(f32, f32)> {
    let t = w.tangent();
    let len = w.len();
    let mut out = Vec::new();
    for s in Surface::ALL {
        let m = g.get(s);
        if m.indices.is_empty() {
            continue;
        }
        for tri in m.indices.chunks_exact(3) {
            let p = [v3(m.positions[tri[0] as usize]), v3(m.positions[tri[1] as usize]), v3(m.positions[tri[2] as usize])];
            let ymin = p[0].y.min(p[1].y).min(p[2].y);
            let ymax = p[0].y.max(p[1].y).max(p[2].y);
            if ymin > w.y + 0.45 || ymax < w.y + 0.9 {
                continue;
            }
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            if n.y.abs() > 0.1 || Vec2::new(n.x, n.z).dot(w.out).abs() < 0.9 {
                continue;
            }
            let (mut dmin, mut dmax, mut umin, mut umax) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for q in p {
                let r = Vec2::new(q.x, q.z) - w.a;
                let d = r.dot(w.out);
                let u = r.dot(t);
                dmin = dmin.min(d);
                dmax = dmax.max(d);
                umin = umin.min(u);
                umax = umax.max(u);
            }
            // In front of the course (glass, roller doors, porches), or a
            // door or gate at frame depth that reaches the paving (not
            // graffiti or grime, which sit behind 2.8 cm).
            let in_front = dmin > COURSE_PROUD + 0.002 && dmax < 0.9;
            let door = dmin > 0.028 && dmax < 0.9 && ymin < w.y + 0.06 && ymax > w.y + 1.5;
            if !(in_front || door) || umax < 0.0 || umin > len {
                continue;
            }
            out.push((umin.max(0.0), umax.min(len)));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// What is left of `0..len` with the `cuts` taken out (pieces under 25 cm
/// dropped).
fn keep(len: f32, cuts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut at = 0.0f32;
    for &(a, b) in cuts {
        if a > at + 0.25 {
            out.push((at, a));
        }
        at = at.max(b);
    }
    if len > at + 0.25 {
        out.push((at, len));
    }
    out
}

/// An opaque vertex colour, clamped to `0..=1`.
pub(super) fn rgba(c: [f32; 3]) -> [f32; 4] {
    [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), 1.0]
}

/// The base course's colour under a wall of colour `wall`.
pub fn course_colour(wall: [f32; 3]) -> [f32; 3] {
    mix(mul(wall, 0.62), [0.33, 0.32, 0.3], 0.45)
}

#[cfg(test)]
thread_local! {
    /// Tests draw a building with and without its footing to compare.
    pub(super) static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Add the base courses, corner beads and quoins to a finished building.
/// Skipped for geometry with no ground walls (parks, yards, domes).
pub fn dress(g: &mut Geometry, c: &Ctx, style: super::Style) {
    #[cfg(test)]
    if OFF.with(|o| o.get()) {
        return;
    }
    let walls = walls(g);
    if walls.is_empty() {
        return;
    }
    // [PD3] Big blank walls first, while nothing of the footing stands in
    // front of them.
    let flanks = super::flank::blank(g, &walls);
    super::flank::dress(g, &flanks, c.seed);
    // [r41-districts] Every wall's own finish, for the styles that wear it.
    if style.finished_walls() {
        let all = walls_min(g, 1.5);
        super::flank::finish(g, &all, &flanks, c.seed, c.wear, c.fh());
    }
    // [PD7] Gear on bare tower roofs.
    super::rooftop::dress(g, c, style, &walls);
    // [r21-detail] Downpipes from the gutters, down the walls under them.
    super::downpipes::dress(g, &walls, c.seed);
    // Base courses: walls standing on the ground.
    let mut courses: Vec<(Wall, Vec<(f32, f32)>)> = Vec::new();
    for w in walls.iter().filter(|w| w.y.abs() < 0.03) {
        let pieces = keep(w.len(), &cuts(g, w));
        if !pieces.is_empty() {
            courses.push((*w, pieces));
        }
    }
    g.lod(Lod::Mid, |g| {
        for (w, pieces) in &courses {
            course(g, w, pieces);
        }
    });
    // Corners: two walls meeting at an outside corner, same foot height.
    let mut corners: Vec<(Vec2, Vec2, Vec2, Vec2, Vec2, f32, f32, [f32; 3], Corner, Surface)> = Vec::new();
    for wi in &walls {
        let Some(kind) = wall_kind(wi.surface) else { continue };
        if kind == Corner::None {
            continue;
        }
        for wj in &walls {
            if wj.a.distance(wi.b) > 0.03 || (wj.y - wi.y).abs() > 0.03 || wall_kind(wj.surface) != Some(kind) {
                continue;
            }
            let (ti, tj) = (wi.tangent(), wj.tangent());
            // Outside corner, turning at least ~12 degrees and not a spike.
            if ti.dot(wj.out) < 0.2 || wi.out.dot(wj.out) < -0.6 {
                continue;
            }
            let y0 = if wi.y.abs() < 0.03 { wi.y + if is_shed(wi.surface) { SHED_COURSE } else { COURSE } } else { wi.y };
            let y1 = wi.top.min(wj.top);
            if y1 - y0 < 1.0 {
                continue;
            }
            corners.push((wi.b, ti, wi.out, tj, wj.out, y0, y1, wi.col, kind, wi.surface));
        }
    }
    // Stack corners one above another (a tower drawn floor by floor) into
    // one run, so a bead is one piece up the whole height.
    corners.sort_by(|a, b| (a.0.x, a.0.y, a.5).partial_cmp(&(b.0.x, b.0.y, b.5)).unwrap_or(std::cmp::Ordering::Equal));
    let mut runs: Vec<(Vec2, Vec2, Vec2, Vec2, Vec2, f32, f32, [f32; 3], Corner, Surface)> = Vec::new();
    for k in corners {
        if let Some(last) = runs.last_mut() {
            if last.0.distance(k.0) < 0.03 && last.1.dot(k.1) > 0.99 && last.3.dot(k.3) > 0.99 && k.5 <= last.6 + 0.05 {
                last.6 = last.6.max(k.6);
                continue;
            }
        }
        runs.push(k);
    }
    // About half the brick masses wear stone quoins; the rest a plain brick
    // corner. Stone always does.
    let brick_quoins = crate::hash::rank01([(c.seed % 100_003) as f32, 7.31, 0.0]) < 0.5;
    for (v, ti, oi, tj, oj, y0, y1, col, kind, surf) in runs {
        match kind {
            Corner::Bead => g.lod(Lod::Mid, |g| bead(g, surf, v, ti, oi, tj, oj, y0, y1, col)),
            Corner::Quoin => {
                let brickish = col[0] > col[2] * 1.25 && col[0] > col[1] * 1.1;
                if brickish && !brick_quoins {
                    continue;
                }
                let stone = if brickish { mix([0.74, 0.71, 0.64], col, 0.2) } else { mul(col, 1.14) };
                g.lod(Lod::Mid, |g| quoins(g, v, ti, oi, tj, oj, y0, y1.min(QUOIN_TOP), stone));
            }
            Corner::None => {}
        }
    }
}

/// One wall's base course: the front and top of each kept piece, and an
/// end where a door or shopfront cuts it.
fn course(g: &mut Geometry, w: &Wall, pieces: &[(f32, f32)]) {
    let t = w.tangent();
    let len = w.len();
    let h = if is_shed(w.surface) { SHED_COURSE } else { COURSE };
    let col = rgba(course_colour(w.col));
    let top_col = rgba(mul(course_colour(w.col), 1.12));
    let y = w.y;
    let at = |u: f32, d: f32, yy: f32| {
        let p = w.a + t * u + w.out * d;
        Vec3::new(p.x, yy, p.y)
    };
    let out3 = Vec3::new(w.out.x, 0.0, w.out.y);
    let t3 = Vec3::new(t.x, 0.0, t.y);
    let m = g.part(Concrete);
    for &(u0, u1) in pieces {
        // Run past the wall's own ends to close an outside corner with the
        // neighbouring wall's course.
        let (e0, e1) = (if u0 < 0.01 { -COURSE_PROUD } else { 0.0 }, if u1 > len - 0.01 { COURSE_PROUD } else { 0.0 });
        let (a, b) = (u0 + e0, u1 + e1);
        let d = COURSE_PROUD;
        m.quad_facing([at(a, d, y), at(b, d, y), at(b, d, y + h), at(a, d, y + h)], out3, col);
        m.quad_facing([at(a, 0.0, y + h), at(b, 0.0, y + h), at(b, d, y + h), at(a, d, y + h)], Vec3::Y, top_col);
        if e0 == 0.0 {
            m.quad_facing([at(a, 0.0, y), at(a, d, y), at(a, d, y + h), at(a, 0.0, y + h)], -t3, col);
        }
        if e1 == 0.0 {
            m.quad_facing([at(b, 0.0, y), at(b, d, y), at(b, d, y + h), at(b, 0.0, y + h)], t3, col);
        }
    }
}

/// The point where the two offset lines `d` out from faces `oi` and `oj`
/// meet at corner `v` (the mitre).
fn mitre(v: Vec2, oi: Vec2, oj: Vec2, d: f32) -> Vec2 {
    let bis = (oi + oj).normalize_or_zero();
    let cos = bis.dot(oi).max(0.3);
    v + bis * (d / cos)
}

pub(super) fn w3(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

fn d3(p: Vec2) -> Vec3 {
    Vec3::new(p.x, 0.0, p.y)
}

/// A corner bead from `y0` to `y1`: an arm along each face meeting in a
/// chamfer, and the arms' returns back to the wall. Ten triangles.
#[allow(clippy::too_many_arguments)]
fn bead(g: &mut Geometry, s: Surface, v: Vec2, ti: Vec2, oi: Vec2, tj: Vec2, oj: Vec2, y0: f32, y1: f32, wall: [f32; 3]) {
    let d = CORNER_PROUD;
    let x = mitre(v, oi, oj, d);
    let (q1, q2) = (x - ti * BEAD_CHAMFER, x + tj * BEAD_CHAMFER);
    let (e1, e2) = (v - ti * BEAD_ARM + oi * d, v + tj * BEAD_ARM + oj * d);
    let (w1, w2) = (v - ti * BEAD_ARM, v + tj * BEAD_ARM);
    let col = rgba(mix(mul(wall, 1.1), [0.82, 0.8, 0.76], 0.25));
    let edge = rgba(mix(mul(wall, 1.18), [0.86, 0.84, 0.8], 0.3));
    let side = rgba(mul(wall, 0.92));
    // Painted (Matte): the layer's few surfaces are each a draw call per
    // detail cell, so the footing keeps to Matte and Concrete.
    let _ = s;
    let m = g.part(Matte);
    let quad = |m: &mut crate::mesh::MeshData, a: Vec2, b: Vec2, n: Vec2, c: [f32; 4]| m.quad_facing([w3(a, y0), w3(b, y0), w3(b, y1), w3(a, y1)], d3(n), c);
    quad(m, e1, q1, oi, col);
    quad(m, q1, q2, (oi + oj).normalize_or_zero(), edge);
    quad(m, q2, e2, oj, col);
    quad(m, w1, e1, -ti, side);
    quad(m, e2, w2, tj, side);
}

/// Quoins from `y0` to `y1`: blocks of alternating long and short arms on
/// the two faces, a mortar gap between. Four triangles a block.
#[allow(clippy::too_many_arguments)]
fn quoins(g: &mut Geometry, v: Vec2, ti: Vec2, oi: Vec2, tj: Vec2, oj: Vec2, y0: f32, y1: f32, stone: [f32; 3]) {
    let d = CORNER_PROUD;
    let x = mitre(v, oi, oj, d);
    let (block, gap) = (0.31f32, 0.024f32);
    let n = ((y1 - y0) / block).floor() as i32;
    let m = g.part(Concrete);
    for k in 0..n {
        let (ya, yb) = (y0 + k as f32 * block + gap * 0.5, y0 + (k + 1) as f32 * block - gap * 0.5);
        let (li, lj) = if k % 2 == 0 { (0.44, 0.24) } else { (0.24, 0.44) };
        // A shade's difference block to block (a hash of the course), so
        // the run is not one strip.
        let shade = 0.94 + 0.12 * crate::hash::rank01([v.x, ya, v.y]);
        let col = rgba(mul(stone, shade));
        let (ei, ej) = (v - ti * li + oi * d, v + tj * lj + oj * d);
        m.quad_facing([w3(ei, ya), w3(x, ya), w3(x, yb), w3(ei, yb)], d3(oi), col);
        m.quad_facing([w3(x, ya), w3(ej, ya), w3(ej, yb), w3(x, yb)], d3(oj), col);
    }
}
