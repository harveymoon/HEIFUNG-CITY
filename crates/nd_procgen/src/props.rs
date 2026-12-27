//! [r13-detail] The shared small props: one bicycle, the tree family, a
//! bench, a bin, planters and pots, and the washing. Built here once and
//! used by building styles, parks, grounds and the household layer
//! (`crate::yards`). Small look differences are parameters (colour, size,
//! how fine), not copies: a style that wants a bike calls [`bicycle`].
//!
//! Two ways to place them:
//!
//! - world-placed, drawn straight into the geometry being built
//!   ([`tree`], [`bench`], [`bin`], [`planter`], [`tub_tree`]). The small
//!   street furniture keeps its own band: a bench, a bin and a bike always
//!   go to the near layer (`crate::detail::DetailBand::Near`), whoever
//!   draws them; trees stay in the base mesh (they read from afar);
//!   planters go where the caller's `g.lod(..)` puts them;
//! - in their own frame ([`bicycle_local`], [`washing_run`]), placed with a
//!   [`Pose`]: the household layer keeps each look as one mesh the renderer
//!   instances; a style appends it where it stands ([`bicycle`]).
//!
//! What stays out: architecture-bound fixtures (sills, AC units, awnings,
//! fire escapes, the frames of laundry poles and lines) are the styles'
//! own. The washing on those lines is not: a style leaves a
//! [`crate::surface::WashLine`] where washing may hang and the household
//! layer hangs it, by household and weather.

use crate::buildings::kit::{revolve, sides_for, Axis};
use crate::buildings::Frame;
use crate::color::{mul, rgba, DARK};
use crate::mesh::MeshData;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Mat3, Vec2, Vec3};
use nd_sim::hash::mix as hmix;
use std::f32::consts::TAU;
use Surface::{Foliage, Matte, Metal, Tarp, Wood};

use nd_sim::hash::mix01 as h01;

// ── placing ─────────────────────────────────────────────────────────────────

/// Where a prop drawn in its own frame stands: its foot (world) and its
/// turn. The frame: +x out (from the wall), +y up, +z along the wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: Vec3,
    pub rot: Mat3,
}

impl Pose {
    /// Facing sim heading `yaw` (its +x along (cos, sin) on the map), as the
    /// renderer turns an instanced prop.
    pub fn new(at: Vec3, yaw: f32) -> Self {
        Pose { at, rot: Mat3::from_rotation_y(-yaw) }
    }

    /// Its +z (a bike's length) along the map direction `dir`.
    pub fn along(at: Vec3, dir: Vec2) -> Self {
        Self::new(at, dir.y.atan2(dir.x) - std::f32::consts::FRAC_PI_2)
    }

    /// Draw `local` here.
    pub fn place(&self, g: &mut Geometry, local: &Geometry) {
        append_xf(g, local, self.rot, self.at);
    }
}

/// Copy `src` into `dst` turned by `rot` and moved by `off` (into the
/// layer `dst` is drawing).
pub fn append_xf(dst: &mut Geometry, src: &Geometry, rot: Mat3, off: Vec3) {
    for (s, m) in src.iter() {
        let t = dst.part(s);
        let base = t.positions.len() as u32;
        for i in 0..m.positions.len() {
            t.positions.push((rot * Vec3::from(m.positions[i]) + off).to_array());
            t.normals.push((rot * Vec3::from(m.normals[i])).normalize_or_zero().to_array());
            t.colors.push(m.colors[i]);
            t.uvs.push(m.uvs[i]);
            let tg = m.tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let r = rot * Vec3::new(tg[0], tg[1], tg[2]);
            t.tangents.push([r.x, r.y, r.z, tg[3]]);
        }
        t.indices.extend(m.indices.iter().map(|i| i + base));
    }
}

// ── the bicycle ─────────────────────────────────────────────────────────────

/// How a bicycle looks: its frame color, and a cargo box in front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bike {
    pub frame: [f32; 3],
    pub cargo: Option<[f32; 3]>,
}

impl Bike {
    pub fn plain(frame: [f32; 3]) -> Self {
        Bike { frame, cargo: None }
    }
}

/// A wheel: a tyre ring of `segs` tubes in the plane through `c` spanned
/// by `a` and `b` (unit vectors), radius `r`, and two spokes across.
#[allow(clippy::too_many_arguments)]
pub fn wheel(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, r: f32, tyre: f32, segs: usize, col: [f32; 4], hub: [f32; 4]) {
    let p = |k: usize| c + (a * (k as f32 / segs as f32 * TAU).cos() + b * (k as f32 / segs as f32 * TAU).sin()) * r;
    for k in 0..segs {
        m.tube_capped(p(k), p(k + 1), tyre, 4, false, false, col);
    }
    m.tube_capped(c - a * r * 0.92, c + a * r * 0.92, 0.006, 3, false, false, hub);
    m.tube_capped(c - b * r * 0.92, c + b * r * 0.92, 0.006, 3, false, false, hub);
}

/// [r19-flagsR] A rack bike's wheel: an open tyre ring and two spokes
/// across, as flat two-faced bands in the wheel's plane (seen side on,
/// which is how a parked bike shows its wheels; no solid disc). `a` and
/// `b` span the wheel's plane, `x` is its axle.
#[allow(clippy::too_many_arguments)]
fn wheel_coarse(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, x: Vec3, r: f32, tyre: f32, col: [f32; 4], hub: [f32; 4]) {
    // [r20-photo] 12 segments (was 8): a rack bike stands a pace from the
    // pavement and its octagon wheels read as stop signs.
    let segs = 12;
    let dir = |k: usize| a * (k as f32 / segs as f32 * TAU).cos() + b * (k as f32 / segs as f32 * TAU).sin();
    let (ro, ri) = (r + tyre * 0.5, r - tyre * 1.5);
    for side in [-1.0f32, 1.0] {
        let o = x * side * 0.012;
        for k in 0..segs {
            let (d0, d1) = (dir(k), dir(k + 1));
            m.quad_facing([c + o + d0 * ro, c + o + d1 * ro, c + o + d1 * ri, c + o + d0 * ri], x * side, col);
        }
        for d in [a, b] {
            let w = (if d == a { b } else { a }) * 0.012;
            m.quad_facing([c + o - d * ri - w, c + o + d * ri - w, c + o + d * ri + w, c + o - d * ri + w], x * side, hub);
        }
    }
}

/// The one bicycle as it stands in a rack of twenty, upright along local z
/// (wheels at z ±0.525), on the ground at x 0: coarse open rings and thin
/// tubes. (Beside someone: [`bicycle_close`].)
pub fn bicycle_local(g: &mut Geometry, look: Bike) {
    let f = rgba(look.frame);
    let steel = rgba([0.42, 0.42, 0.44]);
    let at = |z: f32, y: f32| Vec3::new(0.0, y, z);
    let r = 0.34;
    let front_z = if look.cargo.is_some() { 1.08 } else { 0.525 };
    let (rear, front) = (at(-0.525, r), at(front_z, r));
    let m = g.part(Matte);
    for c in [rear, front] {
        // [r19-flagsR] (Harvey's flag FL10: parked bikes had solid disc
        // wheels, ridden ones open spoked ones) An open tire ring with two
        // spokes across.
        wheel_coarse(m, c, Vec3::Z, Vec3::Y, Vec3::X, r, 0.03, rgba(DARK), steel);
    }
    let (bb, seat, head, head_lo) = (at(-0.05, 0.28), at(-0.18, 0.82), at(0.38, 0.86), at(0.42, 0.7));
    for (a, b) in [(rear, bb), (rear, seat), (bb, seat), (seat, head), (bb, head_lo), (head_lo, front), (head, head_lo)] {
        m.tube(a, b, 0.018, 3, f);
    }
    // Seat post and saddle, stem and bars.
    let saddle = at(-0.21, 0.95);
    m.tube(seat, saddle, 0.012, 4, steel);
    m.boxed(saddle + Vec3::Y * 0.02, Vec3::new(0.11, 0.045, 0.25), 0.0, rgba(DARK));
    let bar = at(0.34, 0.99);
    m.tube(head, bar, 0.014, 4, steel);
    m.tube(bar - Vec3::X * 0.24, bar + Vec3::X * 0.24, 0.012, 4, steel);
    if let Some(col) = look.cargo {
        g.part(Wood).boxed(at(0.75, 0.62), Vec3::new(0.62, 0.42, 0.7), 0.0, rgba(col));
    }
}

/// [r45-polish] A bicycle by itself for who stands beside it: the one riders
/// ride (`person::props`), in the frame of [`bicycle_local`].
pub fn bicycle_close(frame: [f32; 3], basket: bool) -> MeshData {
    let mut m = crate::person::props::bicycle(frame, basket);
    // (Ahead is +x there and +z here.)
    for v in m.positions.iter_mut().chain(m.normals.iter_mut()) {
        *v = [-v[2], v[1], v[0]];
    }
    m
}

/// A bicycle standing at `pose` (its length along the pose's +z: see
/// [`Pose::along`]). Always near detail, whoever draws it; [r45-polish] in the
/// city it stands like those at the racks (`nd_app` render/bike_racks.rs):
/// beside someone it is the one its rider rides.
pub fn bicycle(g: &mut Geometry, pose: Pose, look: Bike) {
    if g.live_parked && look.cargo.is_none() {
        let ahead = pose.rot * Vec3::Z;
        g.bikes.push(crate::surface::LeftBike { at: pose.at, yaw: ahead.z.atan2(ahead.x), frame: look.frame });
        return;
    }
    let mut b = Geometry::default();
    bicycle_local(&mut b, look);
    g.lod(Lod::Near, |g| pose.place(g, &b));
}

// ── planters and pots ───────────────────────────────────────────────────────

/// What a planter is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Planter {
    /// A round tub with a clipped ball of shrub (`r` its radius).
    Tub,
    /// A square concrete trough of shrubs, `2r` a side, turned `yaw`.
    Trough { yaw: f32 },
    /// A flower pot `2r` tall with a plant in it, by `seed` tall or bushy
    /// and in flower or not.
    Pot { seed: u64 },
}

/// A planter of `r` at a world point on ground at `y`.
pub fn planter(g: &mut Geometry, w: Vec2, y: f32, kind: Planter, r: f32, tub: [f32; 3], leaf: [f32; 3]) {
    match kind {
        Planter::Tub => {
            let ax = Axis::vertical(&Frame::world(), w, y);
            // [r19-polish] (PH6) Rounder: an eight-sided tub and a ten-sided
            // ball read as octagons close up.
            revolve(g.part(Matte), &ax, &[(r * 0.85, 0.0), (r, 0.5), (r * 0.82, 0.62), (0.0, 0.62)], (sides_for(r) + 6).min(16), None, rgba(tub));
            crate::trees::shrub(g, w, y + 0.55, r * 0.78, r * 0.75, leaf);
        }
        Planter::Trough { yaw } => {
            g.part(Surface::Concrete).boxed(Vec3::new(w.x, y + 0.3, w.y), Vec3::new(r * 2.0, 0.6, r * 2.0), yaw, rgba(tub));
            let d = Vec2::from_angle(yaw) * (r * 0.85);
            crate::trees::hedge(g, w - d, w + d, y + 0.55, 0.4, r * 1.7, leaf);
        }
        Planter::Pot { seed } => {
            let h = r * 2.0;
            let c = w;
            let lift = |p: &[(f32, f32)]| -> Vec<(f32, f32)> { p.iter().map(|&(a, b)| (a, b + y)).collect() };
            g.part(Matte).cylinder(c, r * 0.8, r, y, y + h, 8, rgba(tub));
            g.part(Matte).cylinder_capped(c, r * 1.04, r * 1.06, y + h - 0.04, y + h, 8, false, true, rgba(mul(tub, 0.85)));
            let lf = g.part(Foliage);
            if h01(seed, 1) < 0.4 {
                lf.lathe(c, &lift(&[(r * 0.5, h), (r * 1.5, h + 0.25), (r * 1.2, h + 0.55), (0.0, h + 0.75)]), 6, rgba(leaf));
            } else {
                lf.lathe(c, &lift(&[(r * 0.9, h - 0.02), (r * 1.6, h + 0.12), (r * 1.1, h + 0.26), (0.0, h + 0.32)]), 7, rgba(leaf));
                // A few flowers on the top.
                if h01(seed, 2) < 0.6 {
                    let fl = [[0.62, 0.08, 0.10], [0.75, 0.62, 0.15], [0.62, 0.30, 0.50]][(hmix(seed, 3) % 3) as usize];
                    for k in 0..4 {
                        let a = k as f32 * 1.7 + h01(seed, 4) * TAU;
                        let q = c + Vec2::from_angle(a) * r * 0.9;
                        g.part(Matte).boxed(Vec3::new(q.x, y + h + 0.2, q.y), Vec3::splat(0.05), a, rgba(fl));
                    }
                }
            }
        }
    }
}

// ── street furniture ────────────────────────────────────────────────────────

/// A park bench at a world point, its seat along `yaw`; `broken`: one slat
/// gone, no back, a leg buckled (a run-down park's). Always near detail
/// ([`DetailBand::Near`](crate::detail::DetailBand)), whoever draws it.
pub fn bench(g: &mut Geometry, w: Vec2, yaw: f32, wood: [f32; 3], metal: [f32; 3], broken: bool) {
    g.lod(Lod::Near, |g| bench_in(g, w, yaw, wood, metal, broken));
}

/// [r41-homes] A [`bench`] standing on a deck `y` up (a podium park, a
/// roof garden) instead of the ground. Near detail, as a bench.
pub fn bench_on(g: &mut Geometry, w: Vec2, y: f32, yaw: f32, wood: [f32; 3], metal: [f32; 3], broken: bool) {
    let mut b = Geometry::default();
    bench_in(&mut b, Vec2::ZERO, yaw, wood, metal, broken);
    g.lod(Lod::Near, |g| append_xf(g, &b, Mat3::IDENTITY, Vec3::new(w.x, y, w.y)));
}

fn bench_in(g: &mut Geometry, w: Vec2, yaw: f32, wood: [f32; 3], metal: [f32; 3], broken: bool) {
    let (s, c) = yaw.sin_cos();
    if broken {
        g.part(Wood).boxed(Vec3::new(w.x, 0.42, w.y), Vec3::new(1.8, 0.06, 0.22), yaw, rgba(mul(wood, 0.8)));
        let o = Vec2::new(c, s) * 0.8;
        g.part(Matte).boxed(Vec3::new(w.x + o.x, 0.22, w.y + o.y), Vec3::new(0.08, 0.44, 0.5), yaw, rgba(metal));
        g.part(Matte).boxed(Vec3::new(w.x - o.x, 0.12, w.y - o.y), Vec3::new(0.08, 0.24, 0.5), yaw + 0.5, rgba(metal));
        return;
    }
    // [r19-photo] Slats with gaps on cast frames with armrests (was a
    // solid seat slab and a solid back board: a crate close up).
    let across = Vec2::new(-s, c);
    let at = |o: f32, y: f32| Vec3::new(w.x + across.x * o, y, w.y + across.y * o);
    let m = g.part(Wood);
    for k in 0..3 {
        let o = -0.16 + 0.16 * k as f32;
        m.boxed(at(o, 0.45), Vec3::new(1.8, 0.05, 0.12), yaw, rgba(mul(wood, 0.95 + 0.05 * k as f32)));
    }
    for (o, y) in [(0.25f32, 0.68), (0.28, 0.86)] {
        m.boxed(at(o, y), Vec3::new(1.8, 0.12, 0.04), yaw, rgba(wood));
    }
    let mm = g.part(Matte);
    // [r45-polish] The frames are at the very ends of the slats: 12 cm further
    // in, an armrest went through the hip of whoever sat beside it.
    for side in [-0.87f32, 0.87] {
        let o = Vec2::new(c, s) * side;
        let foot = |off: f32, y: f32, h: f32| Vec3::new(w.x + o.x + across.x * off, y + h * 0.5, w.y + o.y + across.y * off);
        // Front leg, back leg running up into the back rest, the seat
        // bearer and an armrest.
        mm.boxed(foot(-0.2, 0.0, 0.66), Vec3::new(0.06, 0.66, 0.06), yaw, rgba(metal));
        mm.boxed(foot(0.27, 0.0, 0.95), Vec3::new(0.06, 0.95, 0.06), yaw, rgba(metal));
        mm.boxed(foot(0.03, 0.39, 0.04), Vec3::new(0.06, 0.04, 0.52), yaw, rgba(metal));
        mm.boxed(foot(0.02, 0.62, 0.05), Vec3::new(0.07, 0.05, 0.5), yaw, rgba(metal));
    }
}

/// A litter bin at a world point (near detail, as a bench). [sc-street] A
/// round 80-120 l street bin is 0.45-0.6 m across and 0.9-1.05 m tall
/// (makers' catalogues of cast and steel litter bins); this one is 0.54 m
/// across and 0.97 m to the lid's top. It was 0.74 m across and 1.1 m tall,
/// the size of a 240 l wheelie bin's lid on a drum.
pub fn bin(g: &mut Geometry, w: Vec2, color: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        g.part(Metal).cylinder(w, 0.27, 0.27, 0.0, 0.9, 10, rgba(color));
        g.part(Matte).cylinder(w, 0.285, 0.285, 0.9, 0.97, 10, rgba(DARK));
    });
}

/// [r41-shops] A gas bottle (LPG) standing at `w` on `y`: a steel drum
/// `r` round, its shoulder, collar and valve; `color` is the paint (worn
/// blue, red, gray). Near band: street grain behind a stall or kitchen.
pub fn gas_bottle(g: &mut Geometry, w: Vec2, y: f32, r: f32, color: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        let h = r * 4.0;
        g.part(Metal).cylinder(w, r, r, y, y + h, 10, rgba(color));
        g.part(Metal).cylinder(w, r, r * 0.45, y + h, y + h + r * 0.5, 10, rgba(color));
        g.part(Metal).cylinder(w, r * 0.32, r * 0.32, y + h + r * 0.5, y + h + r * 0.9, 8, rgba(mul(color, 0.6)));
        g.part(Metal).cylinder(w, r * 0.08, r * 0.08, y + h + r * 0.9, y + h + r * 1.2, 6, rgba([0.55, 0.45, 0.2]));
    });
}

/// [r41-shops] A stack of `n` plastic market crates at world `w` on `y`,
/// turned `yaw`, `color` their plastic: each 0.55 x 0.3 x 0.38 m with a
/// rim, the top one a little askew by `seed`. Near band.
pub fn crate_stack(g: &mut Geometry, w: Vec2, y: f32, yaw: f32, n: u32, color: [f32; 3], seed: u64) {
    g.lod(Lod::Near, |g| {
        for k in 0..n {
            let skew = if k + 1 == n { (h01(seed, 7) - 0.5) * 0.5 } else { 0.0 };
            let yy = y + k as f32 * 0.3;
            let col = mul(color, 0.95 - 0.1 * k as f32);
            g.part(Matte).boxed(Vec3::new(w.x, yy + 0.145, w.y), Vec3::new(0.55, 0.28, 0.38), yaw + skew, rgba(col));
            g.part(Matte).boxed(Vec3::new(w.x, yy + 0.26, w.y), Vec3::new(0.57, 0.03, 0.4), yaw + skew, rgba(mul(col, 0.7)));
        }
    });
}

// ── washing ─────────────────────────────────────────────────────────────────

/// Washing as it is: greyed whites, faded denim, black, a worn red or
/// mustard now and then (linear, kept dull so it reads in the sun). Three
/// sets of five.
pub const CLOTH: [[[f32; 3]; 5]; 3] = [
    [[0.42, 0.41, 0.38], [0.10, 0.13, 0.20], [0.30, 0.08, 0.07], [0.18, 0.20, 0.17], [0.40, 0.33, 0.22]],
    [[0.08, 0.08, 0.09], [0.38, 0.34, 0.30], [0.10, 0.20, 0.23], [0.44, 0.43, 0.40], [0.24, 0.12, 0.16]],
    [[0.46, 0.45, 0.42], [0.38, 0.27, 0.10], [0.13, 0.15, 0.24], [0.22, 0.06, 0.07], [0.33, 0.33, 0.31]],
];

/// A garment hung from a line at `top` (the line along `along`), `w`
/// across and `drop` down, a shirt, trousers or a towel by `kind`.
pub fn garment(g: &mut Geometry, top: Vec3, along: Vec3, w: f32, drop: f32, col: [f32; 3], kind: u64) {
    let face = Vec3::Y.cross(along).normalize_or_zero();
    let yaw = along.z.atan2(along.x);
    let m = g.part(Tarp);
    match kind % 3 {
        // Trousers: two legs.
        0 => {
            for s in [-1.0, 1.0] {
                m.boxed(top + along * (s * w * 0.24) - Vec3::Y * drop * 0.5, Vec3::new(w * 0.44, drop, 0.02), yaw, rgba(col));
            }
        }
        // A shirt: body and sleeves.
        1 => {
            m.boxed(top - Vec3::Y * drop * 0.5, Vec3::new(w, drop, 0.02), yaw, rgba(col));
            m.boxed(top - Vec3::Y * 0.12 + face * 0.001, Vec3::new(w * 1.6, 0.16, 0.018), yaw, rgba(mul(col, 0.92)));
        }
        // A towel or a sheet.
        _ => m.boxed(top - Vec3::Y * drop * 0.5, Vec3::new(w, drop, 0.015), yaw, rgba(col)),
    }
}

/// Length of line one [`washing_run`] takes, metres.
pub const RUN: f32 = 1.1;

/// A run of washing pegged on a line through the origin along local z,
/// [`RUN`] long, hanging down from it: three or four garments in cloth set
/// `set`, cut by `seed`. What the household layer hangs on a style's lines
/// and poles ([`crate::surface::WashLine`]).
pub fn washing_run(g: &mut Geometry, set: usize, seed: u64) {
    let cl = CLOTH[set % 3];
    let n = 3 + (hmix(seed, 1) % 2) as usize;
    let step = RUN / n as f32;
    for k in 0..n {
        let z = -RUN * 0.5 + step * (k as f32 + 0.5);
        let w = (step * (0.7 + 0.25 * h01(seed, 10 + k as u64))).min(0.5);
        let drop = 0.35 + 0.3 * h01(seed, 20 + k as u64);
        garment(g, Vec3::new(0.0, 0.0, z), Vec3::Z, w, drop, cl[(k + set) % 5], hmix(seed, 30 + k as u64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tris(g: &Geometry) -> usize {
        g.triangle_count()
    }

    #[test]
    fn a_racks_bike_is_cheap_and_open() {
        let mut coarse = Geometry::default();
        bicycle_local(&mut coarse, Bike::plain([0.4, 0.1, 0.1]));
        // [r20-photo] 240 (was 200): twelve-segment wheels (were eight,
        // octagons a pace from the pavement); racks are Near detail.
        assert!(tris(&coarse) < 240, "a rack bike stays cheap: {}", tris(&coarse));
        // [r19-flagsR] FL10: a rack bike's wheels are open rings, not discs:
        // nothing of the wheel near its hub but the two spokes.
        let r = 0.34;
        let mut solid = 0;
        for (_, m) in coarse.iter() {
            for t in m.indices.chunks(3) {
                let c = t.iter().fold(Vec3::ZERO, |a, &i| a + Vec3::from(m.positions[i as usize])) / 3.0;
                let (dz, dy) = (c.z + 0.525, c.y - r);
                let d = (dz * dz + dy * dy).sqrt();
                // Inside the ring, off the spokes and the frame tubes (which
                // leave the hub up and forward).
                if d > 0.06 && d < r * 0.75 && dz.abs() > 0.03 && dy.abs() > 0.03 && dz < 0.0 {
                    solid += 1;
                }
            }
        }
        assert_eq!(solid, 0, "a rack bike's rear wheel is open");
        // Placed along +x the bike runs along x.
        let mut g = Geometry::default();
        bicycle(&mut g, Pose::along(Vec3::new(10.0, 0.0, 5.0), Vec2::X), Bike::plain([0.4, 0.1, 0.1]));
        assert_eq!(g.iter().count(), 0, "a placed bike is near detail only");
        let xs: Vec<f32> = g.detail_iter(Lod::Near).flat_map(|(_, m)| m.positions.iter().map(|p| p[0])).collect();
        let span = xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
        assert!(span > 1.4, "length along x: {span}");
    }

    /// [r45-polish] A bike left out of the mesh stands where it would have been
    /// drawn, whatever its building is turned and moved by.
    #[test]
    fn a_bike_left_out_stands_where_it_was_drawn() {
        let draw = |live: bool| {
            let mut one = Geometry::default();
            one.live_parked = live;
            bicycle(&mut one, Pose::along(Vec3::new(3.0, 0.4, -2.0), Vec2::new(0.8, 0.6)), Bike::plain([0.4, 0.1, 0.1]));
            let mut g = one.like();
            g.append_transformed(&one, Vec3::new(50.0, 2.0, 20.0), 1.1);
            crate::terrain::move_places(&mut g, |_| 0.0);
            g
        };
        let (drawn, left) = (draw(false), draw(true));
        assert!(drawn.bikes.is_empty() && left.triangle_count() == 0);
        let [b] = left.bikes[..] else { panic!("one bike: {:?}", left.bikes) };
        let mut again = Geometry::default();
        bicycle(&mut again, Pose::along(b.at, Vec2::from_angle(b.yaw)), Bike::plain(b.frame));
        let corners = |g: &Geometry| g.detail_iter(Lod::Near).flat_map(|(_, m)| m.positions.clone()).map(Vec3::from).collect::<Vec<_>>();
        let (a, b) = (corners(&drawn), corners(&again));
        assert!(a.len() > 100 && a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.distance(*b) < 1e-3));
    }

    /// [r45-polish] The bike beside someone is the one their neighbor rides:
    /// as long and as high as the coarse one it takes over from, on the ground,
    /// with round wheels.
    #[test]
    fn a_bike_up_close_is_the_one_riders_ride() {
        let close = bicycle_close([0.4, 0.1, 0.1], false);
        assert!(close.positions.len() < bicycle_close([0.4, 0.1, 0.1], true).positions.len(), "some have a basket");
        let mut g = Geometry::default();
        bicycle_local(&mut g, Bike::plain([0.4, 0.1, 0.1]));
        let bounds = |ps: &mut dyn Iterator<Item = [f32; 3]>| ps.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p.into()), hi.max(p.into())));
        let (lo, hi) = bounds(&mut close.positions.iter().copied());
        let (clo, chi) = bounds(&mut g.iter().flat_map(|(_, m)| m.positions.iter().copied()));
        assert!(lo.y.abs() < 0.01 && (hi.z - lo.z - chi.z + clo.z).abs() < 0.12 && (hi.y - chi.y).abs() < 0.2, "{lo} to {hi}, the coarse one {clo} to {chi}");
        assert!(lo.z < -0.8 && hi.z > 0.8 && hi.x - lo.x < 0.75, "along z: {lo} to {hi}");
        // Corners of a tire's outer edge.
        let at_rim = |p: &&[f32; 3]| (((p[2] - 0.53).hypot(p[1] - 0.34)) - 0.34).abs() < 1e-3;
        let mut turns: Vec<i32> = close.positions.iter().filter(at_rim).map(|p| ((p[1] - 0.34).atan2(p[2] - 0.53) * 100.0).round() as i32).collect();
        turns.sort_unstable();
        turns.dedup();
        assert!(turns.len() >= 20, "a tire of {} corners", turns.len());
        assert!(close.indices.len() / 3 < 2_000, "{} triangles", close.indices.len() / 3);
        assert!(close.aux.is_empty() && close.tangents.is_empty(), "nothing left of its rider's rig");
    }

    /// [r45-polish] Three sit on a bench, the outer two against its armrests,
    /// not in them.
    #[test]
    fn the_armrests_leave_room_for_those_beside_them() {
        use nd_sim::world::benches::{seat_positions, SEATS_PER_BENCH};
        for yaw in [0.0f32, 0.7, -2.1] {
            let mut g = Geometry::default();
            bench(&mut g, Vec2::ZERO, yaw, [0.4; 3], [0.1; 3], false);
            let along = Vec2::from_angle(yaw);
            // (The sitters face across the bench.)
            let seats = seat_positions(Vec2::ZERO, yaw + std::f32::consts::FRAC_PI_2);
            assert_eq!(seats.len(), SEATS_PER_BENCH);
            for (_, m) in g.detail_iter(Lod::Near).filter(|(s, _)| *s == Matte) {
                for p in m.positions.iter().filter(|p| p[1] > 0.5) {
                    let gap = seats.iter().map(|s| (s.dot(along) - Vec2::new(p[0], p[2]).dot(along)).abs()).fold(f32::MAX, f32::min);
                    assert!(gap > 0.23, "an armrest {gap} m from the middle of a seat");
                }
            }
        }
    }

    #[test]
    fn a_washing_run_hangs_below_its_line_and_keeps_its_length() {
        let mut g = Geometry::default();
        washing_run(&mut g, 1, 42);
        for (_, m) in g.iter() {
            for p in &m.positions {
                assert!(p[1] <= 0.01 && p[1] > -0.8, "{p:?}");
                assert!(p[2].abs() <= RUN * 0.5 + 0.2, "{p:?}");
            }
        }
        assert!(tris(&g) > 0);
    }

    #[test]
    fn every_tree_and_planter_stands_on_its_ground() {
        use crate::trees::Species;
        for kind in [Species::Broadleaf, Species::Conifer, Species::Palm, Species::Dead, Species::Ball] {
            let mut g = Geometry::default();
            crate::trees::tree(&mut g, Vec2::new(3.0, 4.0), 2.0, kind, 4.0, 2.0, [0.3, 0.2, 0.1], [0.1, 0.3, 0.1]);
            let lo = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(f32::MAX, f32::min);
            assert!((1.85..=2.05).contains(&lo), "{kind:?} foot at {lo}");
        }
        for kind in [Planter::Tub, Planter::Trough { yaw: 0.3 }, Planter::Pot { seed: 7 }] {
            let mut g = Geometry::default();
            planter(&mut g, Vec2::ZERO, 1.0, kind, 0.4, [0.5; 3], [0.1, 0.3, 0.1]);
            let lo = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(f32::MAX, f32::min);
            assert!((lo - 1.0).abs() < 0.02, "{kind:?} foot at {lo}");
        }
    }
}

// ── [r41-homes] at the door ─────────────────────────────────────────────────

/// A two-wheeled 240 l wheelie bin at a world point, its front (the lid's
/// lip) facing `yaw` + 90 degrees off its local -z, as `MeshData::boxed`
/// turns: 0.58 m wide, 0.74 deep and 1.07 m to the lid (makers' sheets for
/// EN 840 bins). `wear` scuffs it toward gray. Near detail, as a bin.
pub fn wheelie_bin(g: &mut Geometry, w: Vec2, yaw: f32, color: [f32; 3], wear: f32) {
    let col = crate::color::mix(color, [0.2, 0.2, 0.19], 0.35 * wear.clamp(0.0, 1.0));
    let (s, c) = yaw.sin_cos();
    let at = |x: f32, y: f32, z: f32| Vec3::new(w.x + x * c - z * s, y, w.y + x * s + z * c);
    g.lod(Lod::Near, |g| {
        let m = g.part(Matte);
        m.boxed(at(0.0, 0.52, 0.0), Vec3::new(0.56, 0.96, 0.68), yaw, rgba(col));
        // The lid, a little wider, with its lip over the front.
        m.boxed(at(0.0, 1.03, -0.02), Vec3::new(0.6, 0.06, 0.76), yaw, rgba(mul(col, 0.85)));
        // The handle bar and the wheels at the back.
        m.boxed(at(0.0, 0.98, 0.38), Vec3::new(0.5, 0.05, 0.05), yaw, rgba(mul(col, 0.7)));
        for side in [-1.0f32, 1.0] {
            m.boxed(at(side * 0.24, 0.1, 0.3), Vec3::new(0.07, 0.2, 0.2), yaw, rgba(DARK));
        }
    });
}

/// A letter box on a post at a world point (a rural or suburban curbside
/// box): a 1.05 m timber post and a rounded steel box along `yaw`'s local
/// -z (toward the street) with its flag. Near detail.
pub fn mailbox(g: &mut Geometry, w: Vec2, yaw: f32, color: [f32; 3]) {
    let (s, c) = yaw.sin_cos();
    let at = |x: f32, y: f32, z: f32| Vec3::new(w.x + x * c - z * s, y, w.y + x * s + z * c);
    g.lod(Lod::Near, |g| {
        g.part(Wood).boxed(at(0.0, 0.52, 0.0), Vec3::new(0.09, 1.04, 0.09), yaw, rgba([0.33, 0.25, 0.17]));
        let m = g.part(Metal);
        m.boxed(at(0.0, 1.16, -0.05), Vec3::new(0.2, 0.2, 0.48), yaw, rgba(color));
        m.boxed(at(0.0, 1.27, -0.05), Vec3::new(0.15, 0.05, 0.46), yaw, rgba(color));
        g.part(Matte).boxed(at(0.115, 1.25, 0.05), Vec3::new(0.02, 0.2, 0.05), yaw, rgba([0.6, 0.1, 0.08]));
    });
}

// ── [r41-civic] civic street furniture ──────────────────────────────────────

/// [r41-civic] A flagpole at a world point: a tapered pole `h` tall with a
/// gilt ball on top (mid detail: it reads from a few blocks), a flag of
/// three bands `bands` (top to bottom) flying along `yaw`, both sides drawn
/// (mid), and a concrete footing with a cleat (near). A 9-12 m pole flies a
/// 1.5-1.8 m flag.
pub fn flagpole(g: &mut Geometry, w: Vec2, h: f32, yaw: f32, bands: [[f32; 3]; 3], metal: [f32; 3]) {
    let fly = h * 0.16;
    let hoist = fly * 0.62;
    let along = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    g.lod(Lod::Mid, |g| {
        g.part(Metal).cylinder(w, 0.075, 0.045, 0.0, h, 6, rgba(metal));
        g.part(Metal).boxed(Vec3::new(w.x, h + 0.08, w.y), Vec3::splat(0.16), yaw, rgba([0.62, 0.48, 0.18]));
        let top = h - 0.25;
        for (k, col) in bands.iter().enumerate() {
            let bh = hoist / 3.0;
            let cy = top - bh * (k as f32 + 0.5);
            // Rippled: the fly end a touch lower and turned, so the flag is
            // not a board.
            let center = Vec3::new(w.x, cy, w.y) + along * (0.06 + fly * 0.5);
            let side = Vec3::new(-along.z, 0.0, along.x);
            let m = g.part(Matte);
            m.decal(center, along + side * 0.12, Vec3::Y, fly, bh, side, rgba(*col));
            m.decal(center, along + side * 0.12, Vec3::Y, fly, bh, -side, rgba(mul(*col, 0.85)));
        }
    });
    g.lod(Lod::Near, |g| {
        g.part(Matte).cylinder(w, 0.28, 0.3, 0.0, 0.22, 8, rgba([0.42, 0.41, 0.39]));
        let cleat = Vec3::new(w.x, 1.3, w.y) + along * 0.07;
        g.part(Metal).boxed(cleat, Vec3::new(0.05, 0.2, 0.05), yaw, rgba(metal));
    });
}

/// [r41-civic] A pay station on a car park or at a curb: a steel cabinet on
/// a plinth facing along `yaw` (its screen and slot side), a dark screen, a
/// lit card slot, a blue "P" plate on top. Near detail (street grain).
pub fn pay_station(g: &mut Geometry, w: Vec2, yaw: f32, body: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        let face = Vec3::new(yaw.cos(), 0.0, yaw.sin());
        let side = Vec3::new(-face.z, 0.0, face.x);
        g.part(Matte).boxed(Vec3::new(w.x, 0.05, w.y), Vec3::new(0.42, 0.1, 0.52), yaw, rgba([0.4, 0.4, 0.39]));
        g.part(Metal).boxed(Vec3::new(w.x, 0.8, w.y), Vec3::new(0.32, 1.4, 0.42), yaw, rgba(body));
        let front = Vec3::new(w.x, 0.0, w.y) + face * 0.162;
        let m = g.part(Matte);
        m.decal(front + Vec3::Y * 1.18, side, Vec3::Y, 0.24, 0.17, face, rgba(DARK));
        m.decal(front + Vec3::Y * 0.9, side, Vec3::Y, 0.16, 0.05, face, rgba([0.08, 0.08, 0.09]));
        m.decal(front + Vec3::Y * 0.62, side, Vec3::Y, 0.2, 0.12, face, rgba([0.06, 0.06, 0.07]));
        g.part(Matte).boxed(Vec3::new(w.x, 1.66, w.y), Vec3::new(0.06, 0.12, 0.3), yaw, rgba([0.08, 0.2, 0.62]));
    });
}

/// [r41-civic] A fire hydrant at a world point: barrel, bonnet and two
/// hose outlets, painted `color` (near detail, street grain).
pub fn hydrant(g: &mut Geometry, w: Vec2, yaw: f32, color: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        let m = g.part(Metal);
        m.cylinder(w, 0.13, 0.13, 0.0, 0.08, 8, rgba(mul(color, 0.8)));
        m.cylinder(w, 0.1, 0.1, 0.08, 0.62, 8, rgba(color));
        m.cylinder(w, 0.12, 0.05, 0.62, 0.76, 8, rgba(color));
        for s in [-1.0f32, 1.0] {
            let d = Vec3::new(yaw.cos(), 0.0, yaw.sin()) * (0.12 * s);
            m.boxed(Vec3::new(w.x, 0.45, w.y) + d, Vec3::new(0.1, 0.08, 0.08), yaw, rgba(mul(color, 0.9)));
        }
    });
}

/// [r41-civic] A precast wheel stop at the head of a parking bay: 1.8 m
/// long, 15 cm high, across the bay along `yaw`, faded paint by `wear`
/// (near detail; a lot has dozens).
pub fn wheel_stop(g: &mut Geometry, w: Vec2, y: f32, yaw: f32, wear: f32) {
    g.lod(Lod::Near, |g| {
        let col = [0.33 - 0.1 * wear, 0.32 - 0.1 * wear, 0.3 - 0.09 * wear];
        g.part(Surface::Concrete).boxed_open(Vec3::new(w.x, y + 0.065, w.y), Vec3::new(1.8, 0.13, 0.2), yaw, rgba(col));
    });
}

// ── [r41-civic] park, plaza and forecourt furniture ─────────────────────────

/// A unit vector along map heading `yaw`, and the one across it.
fn axes(yaw: f32) -> (Vec3, Vec3) {
    let d = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    (d, Vec3::new(-d.z, 0.0, d.x))
}

/// [r41-civic] A picnic table with its two bench seats at a world point,
/// its length along `yaw` (near). [sc-street] A six-seat park table is
/// 1.8 m long, its top 0.75 m up and 0.7 m wide, its seats 0.45 m up and
/// 0.55 m out each side, on two A-frames.
pub fn picnic_table(g: &mut Geometry, w: Vec2, yaw: f32, wood: [f32; 3], frame: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        let (d, n) = axes(yaw);
        let at = |a: f32, y: f32, c: f32| Vec3::new(w.x, y, w.y) + d * a + n * c;
        for k in 0..3 {
            let c = -0.24 + 0.24 * k as f32;
            g.part(Wood).boxed(at(0.0, 0.75, c), Vec3::new(1.8, 0.05, 0.22), yaw, rgba(mul(wood, 0.94 + 0.04 * k as f32)));
        }
        for s in [-1.0f32, 1.0] {
            g.part(Wood).boxed(at(0.0, 0.45, s * 0.58), Vec3::new(1.8, 0.05, 0.26), yaw, rgba(mul(wood, 0.9)));
            // The A-frame at each end: two splayed legs and the seat bearer.
            let e = s * 0.62;
            for c in [-1.0f32, 1.0] {
                g.part(Matte).beam(at(e, 0.0, c * 0.7), at(e, 0.73, c * 0.12), 0.06, rgba(frame));
            }
            g.part(Matte).boxed(at(e, 0.41, 0.0), Vec3::new(0.06, 0.05, 1.45), yaw, rgba(frame));
        }
    });
}

/// [r41-civic] A drinking fountain at a world point facing `yaw`: a
/// pedestal 0.95 m high, its bowl and spout, a grate and a wet patch at
/// its foot (near).
pub fn drinking_fountain(g: &mut Geometry, w: Vec2, yaw: f32, body: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        let (d, n) = axes(yaw);
        g.part(Metal).cylinder(w, 0.17, 0.14, 0.0, 0.88, 8, rgba(body));
        g.part(Metal).cylinder(w + Vec2::new(d.x, d.z) * 0.08, 0.24, 0.2, 0.86, 0.96, 10, rgba(mul(body, 1.1)));
        let spout = Vec3::new(w.x, 1.0, w.y) + d * 0.1;
        g.part(Metal).boxed(spout, Vec3::new(0.06, 0.08, 0.04), yaw, rgba([0.7, 0.7, 0.68]));
        let m = g.part(Matte);
        m.decal(Vec3::new(w.x, 0.012, w.y) + d * 0.45, n, d, 0.5, 0.3, Vec3::Y, rgba([0.1, 0.1, 0.11]));
        m.decal(Vec3::new(w.x, 0.009, w.y) + d * 0.5, n, d, 1.1, 0.8, Vec3::Y, rgba([0.16, 0.16, 0.15]));
    });
}

/// [r41-civic] A notice board or map board on two posts at a world point,
/// its face along `yaw` (both faces drawn): a 1.4 x 0.95 m panel 1.45 m up
/// under a little roof; `map` paints the park's plan on it (blocks of
/// green, paths and a "you are here" dot), else pinned notices (near).
pub fn info_board(g: &mut Geometry, w: Vec2, yaw: f32, frame: [f32; 3], map: bool, salt: u64) {
    g.lod(Lod::Near, |g| {
        let (d, n) = axes(yaw);
        let c = Vec3::new(w.x, 0.0, w.y);
        for s in [-0.75f32, 0.75] {
            g.part(Matte).boxed(c + d * s + Vec3::Y * 1.05, Vec3::new(0.09, 2.1, 0.09), yaw, rgba(frame));
        }
        g.part(Matte).boxed(c + Vec3::Y * 1.45, Vec3::new(1.5, 1.05, 0.08), yaw, rgba(frame));
        g.part(Matte).boxed(c + Vec3::Y * 2.08, Vec3::new(1.7, 0.06, 0.34), yaw, rgba(mul(frame, 0.8)));
        for side in [-1.0f32, 1.0] {
            let face = c + Vec3::Y * 1.45 + n * (0.041 * side);
            let m = g.part(Matte);
            m.decal(face, d, Vec3::Y, 1.36, 0.92, n * side, rgba([0.82, 0.8, 0.74]));
            let f2 = face + n * (0.004 * side);
            if map {
                m.decal(f2 + d * -0.25 + Vec3::Y * 0.12, d, Vec3::Y, 0.6, 0.45, n * side, rgba([0.36, 0.55, 0.3]));
                m.decal(f2 + d * 0.32 - Vec3::Y * 0.18, d, Vec3::Y, 0.5, 0.3, n * side, rgba([0.3, 0.45, 0.62]));
                m.decal(f2 + Vec3::Y * 0.02, d, Vec3::Y, 1.2, 0.05, n * side, rgba([0.9, 0.86, 0.7]));
                m.decal(f2 + d * 0.05, Vec3::Y, d, 0.8, 0.05, n * side, rgba([0.9, 0.86, 0.7]));
                m.decal(f2 + d * 0.1 - Vec3::Y * 0.05 + n * (0.002 * side), d, Vec3::Y, 0.07, 0.07, n * side, rgba([0.85, 0.12, 0.1]));
                m.decal(f2 + Vec3::Y * 0.38, d, Vec3::Y, 1.2, 0.1, n * side, rgba([0.12, 0.25, 0.15]));
            } else {
                for k in 0..5u64 {
                    let a = h01(salt, k * 4 + (side > 0.0) as u64 * 64);
                    let x = -0.5 + 0.25 * k as f32 + (a - 0.5) * 0.08;
                    let y = (h01(salt, k * 4 + 1) - 0.5) * 0.4;
                    let col = [[0.95, 0.94, 0.9], [0.9, 0.85, 0.4], [0.75, 0.85, 0.95], [0.95, 0.7, 0.7]][(hmix(salt, k) % 4) as usize];
                    m.decal(f2 + d * x + Vec3::Y * y, d, Vec3::Y, 0.2, 0.28, n * side, rgba(col));
                }
            }
        }
    });
}

/// [r41-civic] A sign plate on a post at a world point, the plate across
/// `yaw` (both faces), `plate_w` x `plate_h` with its top at `h` (near).
#[allow(clippy::too_many_arguments)]
pub fn sign_post(g: &mut Geometry, w: Vec2, yaw: f32, h: f32, plate_w: f32, plate_h: f32, plate: [f32; 3], post: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        g.part(Metal).cylinder(w, 0.035, 0.035, 0.0, h, 6, rgba(post));
        g.part(Matte).boxed(Vec3::new(w.x, h - plate_h * 0.5, w.y), Vec3::new(plate_w, plate_h, 0.03), yaw, rgba(plate));
    });
}

/// [r41-civic] Litter round a world point: `n` cups, cans, wrappers and
/// paper within `r`, flat on the ground (near). Hashed from `salt`: the
/// same spot always has the same litter.
pub fn litter(g: &mut Geometry, w: Vec2, r: f32, n: usize, salt: u64) {
    const COL: [[f32; 3]; 6] = [[0.86, 0.85, 0.8], [0.75, 0.2, 0.18], [0.3, 0.55, 0.8], [0.62, 0.62, 0.6], [0.85, 0.75, 0.3], [0.2, 0.2, 0.22]];
    g.lod(Lod::Near, |g| {
        for i in 0..n as u64 {
            let a = h01(salt, i * 5) * TAU;
            let p = w + Vec2::from_angle(a) * r * h01(salt, i * 5 + 1).sqrt();
            let col = COL[(hmix(salt, i * 5 + 2) % 6) as usize];
            let yaw = h01(salt, i * 5 + 3) * TAU;
            if h01(salt, i * 5 + 4) < 0.3 {
                // A can or a cup on its side.
                g.part(Metal).boxed(Vec3::new(p.x, 0.035, p.y), Vec3::new(0.12, 0.065, 0.065), yaw, rgba(col));
            } else {
                g.part(Matte).boxed(Vec3::new(p.x, 0.012, p.y), Vec3::new(0.22, 0.01, 0.16), yaw, rgba(col));
            }
        }
    });
}

/// [r41-civic] Black trash bags heaped at a world point: `n` of them
/// (near), hashed from `salt`.
pub fn bin_bags(g: &mut Geometry, w: Vec2, n: usize, salt: u64) {
    g.lod(Lod::Near, |g| {
        for i in 0..n as u64 {
            let p = w + Vec2::from_angle(h01(salt, i * 3) * TAU) * 0.35 * h01(salt, i * 3 + 1);
            let col = if i % 4 == 3 { [0.25, 0.3, 0.45] } else { [0.05, 0.05, 0.06] };
            trash_bag(g.part(Tarp), p, 0.0, 0.4 + 0.2 * h01(salt, i * 3 + 2), col);
        }
    });
}

/// [r47-small] One full trash bag standing on `y`, `s` meters high to its
/// shoulder: it bulges, and is tied off in a tuft.
pub fn trash_bag(m: &mut MeshData, w: Vec2, y: f32, s: f32, color: [f32; 3]) {
    let turn = w.x * 1.7 + w.y;
    let ring = |r: f32, up: f32, k: f32| MeshData::ngon(w, s * r, 7, turn + k, y + s * up);
    let rings = [ring(0.4, 0.0, 0.0), ring(0.56, 0.3, 0.2), ring(0.45, 0.68, 0.5), ring(0.1, 0.94, 0.8), ring(0.17, 1.08, 1.0)];
    for (k, two) in rings.windows(2).enumerate() {
        m.frustum_capped(&two[0], &two[1], false, k == 3, rgba(mul(color, 0.85 + 0.1 * k as f32)));
    }
}

/// [r47-small] A newspaper box standing on `y`, its door toward `out`: a
/// steel cabinet half a meter wide on a post, its hood sloping to the front,
/// the paper behind the window and the coin lock on top, 1.2 m in all.
pub fn news_box(m: &mut MeshData, w: Vec2, y: f32, out: Vec2, color: [f32; 3]) {
    let (front, along) = (Vec3::new(out.x, 0.0, out.y), Vec3::new(-out.y, 0.0, out.x));
    let yaw = along.z.atan2(along.x);
    let at = |a: f32, up: f32, f: f32| Vec3::new(w.x, y + up, w.y) + along * a + front * f;
    let (steel, dark) = (rgba(mul(color, 0.45)), rgba(DARK));
    m.boxed_open(at(0.0, 0.015, 0.0), Vec3::new(0.42, 0.03, 0.36), yaw, dark);
    m.boxed_open(at(0.0, 0.2, 0.0), Vec3::new(0.16, 0.36, 0.16), yaw, dark);
    m.boxed(at(0.0, 0.66, 0.0), Vec3::new(0.48, 0.58, 0.4), yaw, rgba(color));
    // The hood: high at the back.
    let (b, f, top) = (-0.2, 0.2, 1.09);
    m.quad_facing([at(-0.24, 0.95, f), at(0.24, 0.95, f), at(0.24, top, b), at(-0.24, top, b)], front + Vec3::Y, rgba(mul(color, 1.1)));
    m.quad_facing([at(-0.24, 0.95, b), at(0.24, 0.95, b), at(0.24, top, b), at(-0.24, top, b)], -front, rgba(color));
    for s in [-1.0f32, 1.0] {
        let e = 0.24 * s;
        m.quad_facing([at(e, 0.95, b), at(e, 0.95, f), at(e, top, b), at(e, top, b)], along * s, rgba(color));
    }
    m.boxed(at(0.13, 1.11, -0.1), Vec3::new(0.14, 0.2, 0.15), yaw, steel);
    // The window with today's paper, the handle, the paper's name.
    let face = |up: f32, f: f32| at(0.0, up, 0.2 + f);
    m.decal(face(0.78, 0.004), along, Vec3::Y, 0.4, 0.28, front, dark);
    m.decal(face(0.77, 0.007), along, Vec3::Y, 0.33, 0.23, front, rgba([0.78, 0.77, 0.72]));
    m.decal(face(0.84, 0.01), along, Vec3::Y, 0.29, 0.045, front, rgba([0.12, 0.12, 0.13]));
    m.decal(face(0.74, 0.01), along, Vec3::Y, 0.15, 0.11, front, rgba([0.4, 0.4, 0.42]));
    m.boxed(face(0.6, 0.02), Vec3::new(0.24, 0.03, 0.04), yaw, steel);
    m.decal(face(0.47, 0.004), along, Vec3::Y, 0.4, 0.11, front, rgba(crate::color::mix(color, [0.95, 0.95, 0.92], 0.8)));
}

/// [r41-civic] Posts and a sagging chain between world points `a` and `b`
/// round a memorial or a lawn: cast posts 0.75 m high every 1.8 m, the
/// chain hanging in two links between each pair (near).
pub fn post_and_chain(g: &mut Geometry, a: Vec2, b: Vec2, post: [f32; 3], chain: [f32; 3]) {
    let len = a.distance(b);
    if len < 0.5 {
        return;
    }
    g.lod(Lod::Near, |g| {
        let n = (len / 1.8).ceil().max(1.0) as usize;
        let pts: Vec<Vec2> = (0..=n).map(|k| a.lerp(b, k as f32 / n as f32)).collect();
        for p in &pts {
            g.part(Metal).cylinder(*p, 0.06, 0.05, 0.0, 0.72, 6, rgba(post));
            g.part(Metal).cylinder(*p, 0.075, 0.0, 0.72, 0.82, 6, rgba(post));
        }
        for s in pts.windows(2) {
            let m = s[0].lerp(s[1], 0.5);
            let (p0, p1, pm) = (Vec3::new(s[0].x, 0.62, s[0].y), Vec3::new(s[1].x, 0.62, s[1].y), Vec3::new(m.x, 0.45, m.y));
            g.part(Metal).tube(p0, pm, 0.014, 3, rgba(chain));
            g.part(Metal).tube(pm, p1, 0.014, 3, rgba(chain));
        }
    });
}

/// [r41-civic] A ground uplight at a world point aimed at a statue or a
/// wall: the lens a small glow in the base mesh (lit at night from
/// afar), its steel ring near.
pub fn uplight(g: &mut Geometry, w: Vec2, color: [f32; 3]) {
    g.part(Surface::Glow).cylinder_capped(w, 0.1, 0.1, 0.02, 0.045, 8, false, true, rgba(color));
    g.lod(Lod::Near, |g| g.part(Metal).cylinder(w, 0.16, 0.16, 0.0, 0.04, 8, rgba([0.3, 0.3, 0.31])));
}

/// [r41-civic] A wreath laid against a plinth at a world point, facing
/// `yaw`: a ring of leaves with a red ribbon, on a little stand (near).
pub fn wreath(g: &mut Geometry, w: Vec2, yaw: f32, leaf: [f32; 3]) {
    g.lod(Lod::Near, |g| {
        let (d, n) = axes(yaw);
        let c = Vec3::new(w.x, 0.55, w.y);
        let k = 10;
        for i in 0..k {
            let a0 = i as f32 / k as f32 * TAU;
            let a1 = (i + 1) as f32 / k as f32 * TAU;
            let p = |a: f32| c + n * (a.cos() * 0.32) + Vec3::Y * (a.sin() * 0.32) - d * 0.0;
            g.part(Foliage).tube(p(a0), p(a1), 0.07, 4, rgba(mul(leaf, 0.8 + 0.1 * (i % 2) as f32)));
        }
        g.part(Matte).boxed(c - Vec3::Y * 0.3 + d * 0.02, Vec3::new(0.04, 0.22, 0.12), yaw, rgba([0.65, 0.06, 0.08]));
        g.part(Matte).beam(Vec3::new(w.x, 0.0, w.y) - d * 0.2, c - d * 0.05, 0.025, rgba([0.2, 0.18, 0.15]));
    });
}

/// [r41-civic] Queue posts with a belt between world points `a` and `b`:
/// chromed posts 0.95 m high on round bases every 2 m, a belt of `belt`
/// between them (near).
pub fn stanchions(g: &mut Geometry, a: Vec2, b: Vec2, belt: [f32; 3]) {
    let len = a.distance(b);
    if len < 0.5 {
        return;
    }
    g.lod(Lod::Near, |g| {
        let n = (len / 2.0).ceil().max(1.0) as usize;
        let pts: Vec<Vec2> = (0..=n).map(|k| a.lerp(b, k as f32 / n as f32)).collect();
        for p in &pts {
            g.part(Metal).cylinder(*p, 0.17, 0.17, 0.0, 0.03, 10, rgba([0.2, 0.2, 0.21]));
            g.part(Metal).cylinder(*p, 0.03, 0.03, 0.03, 0.95, 6, rgba([0.72, 0.72, 0.74]));
        }
        let dir = (b - a).normalize_or_zero();
        let side = Vec3::new(-dir.y, 0.0, dir.x);
        for s in pts.windows(2) {
            let m = s[0].lerp(s[1], 0.5);
            let l = s[0].distance(s[1]);
            let m3 = Vec3::new(m.x, 0.86, m.y);
            g.part(Matte).decal(m3, Vec3::new(dir.x, 0.0, dir.y), Vec3::Y, l, 0.05, side, rgba(belt));
            g.part(Matte).decal(m3, Vec3::new(dir.x, 0.0, dir.y), Vec3::Y, l, 0.05, -side, rgba(belt));
        }
    });
}

/// [r41-civic] A life ring on its post by a pond or a quay, facing `yaw`
/// (near).
pub fn life_ring(g: &mut Geometry, w: Vec2, yaw: f32) {
    g.lod(Lod::Near, |g| {
        let (d, n) = axes(yaw);
        g.part(Wood).boxed(Vec3::new(w.x, 0.8, w.y), Vec3::new(0.1, 1.6, 0.1), yaw, rgba([0.45, 0.32, 0.2]));
        g.part(Wood).boxed(Vec3::new(w.x, 1.55, w.y) + d * 0.05, Vec3::new(0.06, 0.5, 0.75), yaw, rgba([0.75, 0.72, 0.66]));
        let c = Vec3::new(w.x, 1.2, w.y) + d * 0.12;
        let k = 12;
        for i in 0..k {
            let a0 = i as f32 / k as f32 * TAU;
            let a1 = (i + 1) as f32 / k as f32 * TAU;
            let p = |a: f32| c + n * (a.cos() * 0.3) + Vec3::Y * (a.sin() * 0.3);
            let col = if (i / 3) % 2 == 0 { [0.9, 0.35, 0.08] } else { [0.88, 0.88, 0.85] };
            g.part(Matte).tube(p(a0), p(a1), 0.06, 4, rgba(col));
        }
    });
}

/// [r41-civic] A stand of `n` hoops for bikes along map direction `along`
/// from a world point, 0.9 m apart, with bikes locked to some (`fill` of
/// the places, hashed from `salt`): a forecourt's or a park's own rack,
/// not one the sim counts (near).
pub fn bike_hoops(g: &mut Geometry, w: Vec2, along: Vec2, n: usize, fill: f32, steel: [f32; 3], salt: u64) {
    let along = along.normalize_or(Vec2::X);
    let across = along.perp();
    const FRAMES: [[f32; 3]; 6] = [[0.08, 0.08, 0.09], [0.55, 0.08, 0.07], [0.1, 0.22, 0.45], [0.7, 0.7, 0.68], [0.12, 0.3, 0.16], [0.6, 0.45, 0.1]];
    for i in 0..n {
        let p = w + along * (i as f32 - (n as f32 - 1.0) * 0.5) * 0.9;
        g.lod(Lod::Near, |g| {
            // An inverted U of tube, 0.8 m high and 0.7 m long, across the row.
            let (a, b) = (p - across * 0.35, p + across * 0.35);
            let m = g.part(Metal);
            m.tube(Vec3::new(a.x, 0.0, a.y), Vec3::new(a.x, 0.7, a.y), 0.03, 6, rgba(steel));
            m.tube(Vec3::new(b.x, 0.0, b.y), Vec3::new(b.x, 0.7, b.y), 0.03, 6, rgba(steel));
            m.tube(Vec3::new(a.x, 0.7, a.y), Vec3::new(b.x, 0.7, b.y), 0.03, 6, rgba(steel));
        });
        if h01(salt, i as u64) < fill {
            let side = if hmix(salt, i as u64 + 50) % 2 == 0 { 1.0 } else { -1.0 };
            let q = p + along * (0.2 * side);
            let col = FRAMES[(hmix(salt, i as u64 + 90) % 6) as usize];
            bicycle(g, Pose::along(Vec3::new(q.x, 0.0, q.y), across * if hmix(salt, i as u64 + 7) % 2 == 0 { 1.0 } else { -1.0 }), Bike::plain(col));
        }
    }
}

/// [r41-civic] The mesh of a chain-link fence from `a` to `b` (world), from
/// `y0` to `y0 + h`: a grid of 1.6 cm wires both ways every 0.3 m, each a
/// quad facing either side, so what stands behind shows through. Only in
/// `Lod::Close` (in the near band its fine wires shimmered); the caller's
/// posts and rails carry the fence from farther off. One for every
/// chain-link (the park courts' ball-stops, the undercroft's fences).
pub fn chain_link_mesh(g: &mut Geometry, a: Vec2, b: Vec2, y0: f32, h: f32, col: [f32; 3]) {
    let len = a.distance(b);
    if len < 0.5 || h < 0.3 {
        return;
    }
    let along = (b - a) / len;
    let (a3, n3) = (Vec3::new(along.x, 0.0, along.y), Vec3::new(-along.y, 0.0, along.x));
    let wire = 0.016;
    g.lod(Lod::Close, |g| {
        let m = g.part(Matte);
        let cols = (len / 0.3).ceil() as i32;
        for k in 1..cols {
            let p = a + along * (len * k as f32 / cols as f32);
            for side in [n3, -n3] {
                m.decal(Vec3::new(p.x, y0 + h * 0.5, p.y), a3, Vec3::Y, wire, h, side, rgba(col));
            }
        }
        let rows = (h / 0.3).ceil() as i32;
        let mid = (a + b) * 0.5;
        for k in 1..rows {
            for side in [n3, -n3] {
                m.decal(Vec3::new(mid.x, y0 + h * k as f32 / rows as f32, mid.y), a3, Vec3::Y, len, wire, side, rgba(col));
            }
        }
    });
}

/// [r41-civic] A window set deep in a wall drawn in world space, where no
/// building `Face` is to hand (the app's cable stations): the dark glass at
/// `p` (the opening's middle on the wall's surface), its jambs and head
/// standing 20 cm proud as a deep surround, a sill 30 cm proud under it and
/// the head's shadow on the glass (mid). `tan` runs along the wall, `out`
/// off it (both unit, level). The same build as the building kit's
/// `civic_kit::deep_opening`, which works on a `Face`.
#[allow(clippy::too_many_arguments)]
pub fn deep_window(g: &mut Geometry, p: Vec3, tan: Vec3, out: Vec3, w: f32, h: f32, wall: [f32; 3]) {
    let yaw = tan.z.atan2(tan.x);
    g.part(Surface::Glass).boxed(p + out * 0.01, Vec3::new(w, h, 0.04), yaw, rgba(mul(DARK, 1.5)));
    g.lod(Lod::Mid, |g| {
        let surround = rgba(mul(wall, 1.08));
        for s in [-1.0f32, 1.0] {
            g.part(Surface::Concrete).boxed(p + tan * (s * (w * 0.5 + 0.09)) + out * 0.1, Vec3::new(0.18, h + 0.36, 0.2), yaw, surround);
        }
        g.part(Surface::Concrete).boxed(p + Vec3::Y * (h * 0.5 + 0.09) + out * 0.1, Vec3::new(w + 0.36, 0.18, 0.2), yaw, surround);
        g.part(Surface::Concrete).boxed(p - Vec3::Y * (h * 0.5 + 0.05) + out * 0.15, Vec3::new(w + 0.5, 0.1, 0.3), yaw, rgba(mul(wall, 1.2)));
        // The surround's shadow on the glass under the head.
        g.part(Matte).boxed(p + Vec3::Y * (h * 0.5 - h * 0.1) + out * 0.035, Vec3::new(w, h * 0.2, 0.01), yaw, rgba(mul(DARK, 0.8)));
    });
}

// ── [r41-districts] plant access: rails, ring walks, caged ladders ──────────

/// [r41-districts] A guard rail along `a`..`b` (world points at deck level):
/// posts at most `1.6` m apart, a top rail at `h` and a knee rail at half
/// height, `size` thick. Into `m` (the caller's band: plant rails are `Mid`
/// on a tower, `Near` on a low shed).
pub fn guard_rail(m: &mut MeshData, a: Vec3, b: Vec3, h: f32, size: f32, color: [f32; 3]) {
    let len = a.distance(b);
    if len < 0.1 {
        return;
    }
    let col = rgba(color);
    let up = Vec3::Y * h;
    m.beam(a + up, b + up, size, col);
    m.beam(a + up * 0.5, b + up * 0.5, size * 0.8, col);
    let n = (len / 1.6).ceil().max(1.0) as i32;
    for k in 0..=n {
        let p = a.lerp(b, k as f32 / n as f32);
        m.beam(p, p + up, size, col);
    }
}

/// [r41-districts] A ring walkway round a round tower (a furnace, a stack,
/// a tank) at world `centre`, the tower's radius `r` there: a grating deck
/// `width` wide at `y` and a guard rail round its outer edge (`segs` sides).
#[allow(clippy::too_many_arguments)]
pub fn ring_walk(g: &mut Geometry, centre: Vec2, r: f32, y: f32, width: f32, segs: usize, deck: [f32; 3], rail: [f32; 3]) {
    let ro = r + width;
    g.part(Metal).cylinder_capped(centre, ro, ro, y - 0.08, y, segs, true, true, rgba(deck));
    let m = g.part(Matte);
    let at = |k: usize| {
        let a = TAU * k as f32 / segs as f32;
        Vec3::new(centre.x + ro * a.cos(), y, centre.y + ro * a.sin())
    };
    for k in 0..segs {
        guard_rail(m, at(k), at(k + 1), 1.05, 0.05, rail);
    }
}

/// [r41-districts] A caged ladder up a wall or a tower: two stiles from
/// `foot` to `top` (world) and, from 2.4 m over the foot, safety hoops every
/// 0.9 m standing `out` (unit, horizontal) off the wall with three straps
/// (`Near`), and its rungs every 0.3 m (`Close`: from further off they are
/// a hatch no one sees, and on a forty-metre stack they are most of it).
pub fn caged_ladder(g: &mut Geometry, foot: Vec3, top: Vec3, out: Vec3, color: [f32; 3]) {
    let h = top.y - foot.y;
    if h < 0.6 {
        return;
    }
    let col = rgba(color);
    let side = Vec3::Y.cross(out).normalize_or_zero() * 0.22;
    let off = out * 0.18;
    g.lod(Lod::Near, |g| {
        let m = g.part(Matte);
        for s in [side, -side] {
            m.beam(foot + s + off, top + s + off, 0.05, col);
        }
        if h > 3.0 {
            let hoops = ((h - 2.4) / 0.9) as i32;
            for k in 0..=hoops {
                let p = foot + Vec3::Y * (2.4 + k as f32 * 0.9).min(h) + off;
                let (a, b, c2, d) = (p - side * 1.6, p - side * 1.6 + out * 0.62, p + side * 1.6 + out * 0.62, p + side * 1.6);
                m.beam(a, b, 0.04, col);
                m.beam(b, c2, 0.04, col);
                m.beam(c2, d, 0.04, col);
            }
            // Three straps up the cage.
            for s in [-1.6f32, 0.0, 1.6] {
                let o = side * s + out * if s == 0.0 { 0.62 } else { 0.31 };
                m.beam(foot + Vec3::Y * 2.4 + off + o, top + off + o, 0.03, col);
            }
        }
    });
    g.lod(Lod::Close, |g| {
        let m = g.part(Matte);
        let rungs = (h / 0.3) as i32;
        for k in 1..rungs {
            let p = foot.lerp(top, k as f32 / rungs as f32) + off;
            m.beam(p - side, p + side, 0.03, col);
        }
    });
}
