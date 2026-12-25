//! [r45-cars] What stands around the camera, for glossy cars to mirror.
//!
//! The car paint (`car_paint`) looks up where its mirrored ray meets the
//! street. What it looks in is a small map of the ground around the eye:
//! [`SIDE`]² cells of [`CELL`] meters, each with the height of its top (a
//! roof, or the ground) and a color (the wall under that roof, the road,
//! the sidewalk, a lawn). The houses are read from the simplified meshes
//! the far cells already keep (`far_lod::FarParts`), so a car mirrors the
//! real houses beside it in their own colors; the windows in them are
//! drawn by the shader. Beside it lies a second map with the wall that
//! stands in each cell of a house ([`Wall`]): the windows run along the
//! wall as it is built, and there are none where no wall is. A third, coarse
//! map is painted with them: the street's light at night on whatever stands
//! in it, and how much of a neon street it is (`street_lit`).
//!
//! The map is painted beside the frame when the eye has moved
//! [`MOVE`] meters from its middle, or a building in it changed, and only
//! while the eye is low enough to see a car's paint.

use super::far_lod::FarParts;
use super::*;
use crate::camera::OrbitCamera;
use bevy::tasks::{block_on, Task};
use nd_procgen::depth::{ASPHALT_Y, PAVE_Y};

/// Cells per side, and a cell's size (m).
pub(super) const SIDE: usize = 256;
pub(super) const CELL: f32 = 1.0;
/// How far the eye may move from the map's middle (m).
const MOVE: f32 = 24.0;
/// Least time between two maps for a change in the houses alone (s).
const REPAINT_EVERY: f32 = 4.0;
/// Highest eye over the ground that still looks at paint (m).
const EYE_UP: f32 = 110.0;
/// Ground height is sampled this far apart (m).
const GROUND_STEP: f32 = 16.0;
const GROUND_SIDE: usize = (SIDE as f32 * CELL / GROUND_STEP) as usize + 1;

/// A piece of road: its ends with their heights, half the carriageway and
/// half the corridor.
pub(super) struct Way {
    pub a: Vec3,
    pub b: Vec3,
    pub road: f32,
    pub corridor: f32,
}

/// What a map is painted from.
struct Scene {
    corner: Vec2,
    parts: Vec<FarParts>,
    ways: Vec<Way>,
    /// Height of the ground and whether it is water, [`GROUND_SIDE`]².
    ground: Vec<(f32, bool)>,
    asphalt: [f32; 3],
    paving: [f32; 3],
    lot: [f32; 3],
}

/// A wall as the shader needs it: the way it faces (x, z), as long as the wall
/// is wide; how far along that way it stands; and how far to the right, as one
/// faces it, it begins. All zero: none.
type Wall = [f32; 4];

/// The wall a standing triangle belongs to, `out` the way it faces. (A wall is
/// a quad or more; each of its triangles reaches over all its width.)
fn wall_of(corners: [Vec2; 3], out: Vec2) -> Wall {
    let right = Vec2::new(out.y, -out.x);
    let ends = corners.map(|q| q.dot(right));
    let from = ends.into_iter().fold(f32::MAX, f32::min);
    let wide = ends.into_iter().fold(f32::MIN, f32::max) - from;
    [out.x * wide, out.y * wide, corners.iter().map(|q| q.dot(out)).sum::<f32>() / 3.0, from]
}

/// The wall most of what stands in a cell belongs to, found by a running vote:
/// `votes` for it so far, and the area of the triangle it was taken from.
#[derive(Clone, Copy, Default)]
struct Standing {
    wall: Wall,
    votes: f32,
    area: f32,
}

impl Standing {
    /// `votes` more for `wall`, a triangle of `area`, in the cell around `at`.
    fn vote(&mut self, wall: Wall, votes: f32, area: f32, at: Vec2) {
        let out = |w: &Wall| Vec2::new(w[0], w[1]).normalize_or_zero();
        let off = |w: &Wall| at.dot(out(w)) - w[2];
        if out(&self.wall).dot(out(&wall)) > 0.99 && (off(&self.wall) - off(&wall)).abs() < 0.4 {
            // The same wall, or a pane in it: known by its biggest part.
            self.votes += votes;
            if area > self.area {
                (self.wall, self.area) = (wall, area);
            }
        } else if votes > self.votes {
            *self = Standing { wall, votes: votes - self.votes, area };
        } else {
            self.votes -= votes;
        }
    }
}

pub(super) struct Painted {
    corner: Vec2,
    /// Color and top height per cell, row by row (z).
    cells: Vec<[f32; 4]>,
    /// The wall in each cell.
    walls: Vec<Wall>,
    /// The street's light at night (`street_lit::paint`).
    lit: Vec<[f32; 4]>,
    top: f32,
}

#[derive(Resource, Default)]
pub(super) struct StreetMirror {
    /// The middle of the map in use or being painted, and what it shows.
    middle: Option<Vec2>,
    houses: u64,
    roads: u64,
    job: Option<Task<Painted>>,
    since: f32,
    /// The map of the street's light and where it lies (`StreetLit::map`).
    lit: Option<(Handle<Image>, Vec4)>,
}

impl StreetMirror {
    pub(super) fn lit_map(&self) -> Option<&Handle<Image>> {
        self.lit.as_ref().map(|l| &l.0)
    }

    pub(super) fn lit_at(&self) -> Vec4 {
        self.lit.as_ref().map_or(Vec4::ZERO, |l| l.1)
    }
}

/// A color bright enough to be a material (a few parts carry HDR colors).
fn albedo(c: [f32; 4]) -> Vec3 {
    Vec3::new(c[0], c[1], c[2]).clamp(Vec3::splat(0.012), Vec3::splat(0.8))
}

/// From each cell the way to the nearest house's (in cells), found in two
/// sweeps, over the map and back; none where there is no house on it.
fn to_houses(house: impl Fn(usize) -> bool) -> Vec<Option<IVec2>> {
    let n = SIDE as i32;
    let mut to: Vec<Option<IVec2>> = (0..SIDE * SIDE).map(|k| house(k).then_some(IVec2::ZERO)).collect();
    let long = |v: Option<IVec2>| v.map_or(i32::MAX, |v| v.length_squared());
    for (d, back) in [(-1, false), (1, true)] {
        for s in 0..n * n {
            let k = if back { n * n - 1 - s } else { s };
            for step in [IVec2::new(d, 0), IVec2::new(0, d), IVec2::new(d, d), IVec2::new(-d, d)] {
                let at = IVec2::new(k % n, k / n) + step;
                if at.min_element() < 0 || at.max_element() >= n {
                    continue;
                }
                let by_it = to[(at.y * n + at.x) as usize].map(|v| v + step);
                if long(by_it) < long(to[k as usize]) {
                    to[k as usize] = by_it;
                }
            }
        }
    }
    to
}

fn paint(s: &Scene) -> Painted {
    let n = SIDE as i32;
    let cell = |x: f32, z: f32| -> Option<usize> {
        let (i, j) = (((x - s.corner.x) / CELL).floor() as i32, ((z - s.corner.y) / CELL).floor() as i32);
        (i >= 0 && j >= 0 && i < n && j < n).then(|| (j * n + i) as usize)
    };
    // ── the ground ──
    let at = |i: usize, j: usize| s.ground[j.min(GROUND_SIDE - 1) * GROUND_SIDE + i.min(GROUND_SIDE - 1)];
    let mut ground = vec![0.0f32; SIDE * SIDE];
    let mut color = vec![Vec3::ZERO; SIDE * SIDE];
    let lot = Vec3::from(s.lot);
    for j in 0..SIDE {
        for i in 0..SIDE {
            let (u, v) = ((i as f32 + 0.5) * CELL / GROUND_STEP, (j as f32 + 0.5) * CELL / GROUND_STEP);
            let (a, b) = (u as usize, v as usize);
            let (fu, fv) = (u - a as f32, v - b as f32);
            let (g00, g10, g01, g11) = (at(a, b), at(a + 1, b), at(a, b + 1), at(a + 1, b + 1));
            let k = j * SIDE + i;
            ground[k] = (g00.0 * (1.0 - fu) + g10.0 * fu) * (1.0 - fv) + (g01.0 * (1.0 - fu) + g11.0 * fu) * fv;
            let wet = [g00, g10, g01, g11].iter().filter(|g| g.1).count();
            color[k] = if wet >= 3 { Vec3::new(0.03, 0.05, 0.06) } else { lot };
        }
    }
    let mut top = ground.clone();
    // ── the houses: tops from the faces that look up, colors from the walls ──
    let mut wall = vec![(Vec3::ZERO, 0.0f32); SIDE * SIDE];
    let mut standing = vec![Standing::default(); SIDE * SIDE];
    for part in &s.parts {
        for (surface, m) in part.iter() {
            if matches!(surface, Surface::Leaves | Surface::Bark | Surface::Foliage | Surface::Net | Surface::Paint | Surface::Glow) {
                continue;
            }
            for t in m.indices.chunks_exact(3) {
                let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
                if hi.x < s.corner.x || hi.z < s.corner.y || lo.x > s.corner.x + SIDE as f32 * CELL || lo.z > s.corner.y + SIDE as f32 * CELL {
                    continue;
                }
                let cr = (p[1] - p[0]).cross(p[2] - p[0]);
                let area = cr.length() * 0.5;
                if area < 0.3 {
                    continue;
                }
                let nrm = cr / (area * 2.0);
                let c = (albedo(m.colors[t[0] as usize]) + albedo(m.colors[t[1] as usize]) + albedo(m.colors[t[2] as usize])) / 3.0;
                if nrm.y.abs() > 0.35 {
                    // Fill its cells: the ground of a lot, a roof.
                    let [a, b, c3] = p.map(|q| Vec2::new(q.x, q.z));
                    let d = (b - a).perp_dot(c3 - a);
                    if d.abs() < 1e-4 {
                        continue;
                    }
                    let (i0, i1) = ((((lo.x - s.corner.x) / CELL - 0.5).ceil() as i32).max(0), (((hi.x - s.corner.x) / CELL - 0.5).floor() as i32).min(n - 1));
                    let (j0, j1) = ((((lo.z - s.corner.y) / CELL - 0.5).ceil() as i32).max(0), (((hi.z - s.corner.y) / CELL - 0.5).floor() as i32).min(n - 1));
                    for j in j0..=j1 {
                        for i in i0..=i1 {
                            let q = s.corner + Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * CELL;
                            let (w1, w2) = ((q - a).perp_dot(c3 - a) / d, (b - a).perp_dot(q - a) / d);
                            if w1 < -1e-3 || w2 < -1e-3 || w1 + w2 > 1.001 {
                                continue;
                            }
                            let y = p[0].y + (p[1].y - p[0].y) * w1 + (p[2].y - p[0].y) * w2;
                            let k = (j * n + i) as usize;
                            if y > top[k] - 0.05 {
                                top[k] = y.max(top[k]);
                                color[k] = c;
                            }
                        }
                    }
                } else if hi.y - lo.y > 0.8 {
                    // A wall: along its foot, half a cell inside.
                    let flat = p.map(|q| Vec2::new(q.x, q.z));
                    let (a, b) = [(flat[0], flat[1]), (flat[1], flat[2]), (flat[2], flat[0])].into_iter().max_by(|x, y| x.0.distance_squared(x.1).total_cmp(&y.0.distance_squared(y.1))).unwrap();
                    let steps = (a.distance(b) / (CELL * 0.5)).ceil().max(1.0) as usize;
                    let out = Vec2::new(nrm.x, nrm.z).normalize_or_zero();
                    let this = wall_of(flat, out);
                    for i in 0..=steps {
                        let q = a.lerp(b, i as f32 / steps as f32) - out * CELL * 0.45;
                        let Some(k) = cell(q.x, q.y) else { continue };
                        let w = area / (steps + 1) as f32;
                        wall[k].0 += c * w;
                        wall[k].1 += w;
                        standing[k].vote(this, w, area, q);
                        top[k] = top[k].max(hi.y);
                    }
                }
            }
        }
    }
    // ── the streets, where no house stands ──
    let (asphalt, paving) = (Vec3::from(s.asphalt), Vec3::from(s.paving));
    for walk in [true, false] {
        for w in &s.ways {
            let half = if walk { w.corridor } else { w.road };
            let (a, b) = (Vec2::new(w.a.x, w.a.z), Vec2::new(w.b.x, w.b.z));
            let (lo, hi) = (a.min(b) - half - s.corner, a.max(b) + half - s.corner);
            let (i0, i1) = (((lo.x / CELL) as i32).max(0), ((hi.x / CELL) as i32).min(n - 1));
            let (j0, j1) = (((lo.y / CELL) as i32).max(0), ((hi.y / CELL) as i32).min(n - 1));
            let l2 = a.distance_squared(b).max(1e-4);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let q = s.corner + Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * CELL;
                    let t = ((q - a).dot(b - a) / l2).clamp(0.0, 1.0);
                    let k = (j * n + i) as usize;
                    if q.distance(a.lerp(b, t)) > half || top[k] > ground[k] + 1.5 {
                        continue;
                    }
                    top[k] = w.a.y + (w.b.y - w.a.y) * t + if walk { PAVE_Y } else { ASPHALT_Y };
                    color[k] = if walk { paving } else { asphalt };
                }
            }
        }
    }
    // ── the walls and their colors on the houses' outer cells ──
    let house = |k: usize| top[k] > ground[k] + 1.5;
    for _ in 0..2 {
        let (had, stood) = (wall.clone(), standing.clone());
        for j in 1..SIDE - 1 {
            for i in 1..SIDE - 1 {
                let k = j * SIDE + i;
                if had[k].1 > 0.0 || !house(k) {
                    continue;
                }
                for o in [k - 1, k + 1, k - SIDE, k + SIDE] {
                    wall[k].0 += had[o].0;
                    wall[k].1 += had[o].1;
                    if stood[o].votes > standing[k].votes {
                        standing[k] = stood[o];
                    }
                }
            }
        }
    }
    let mut highest = f32::MIN;
    let cells = (0..SIDE * SIDE)
        .map(|k| {
            let c = if house(k) && wall[k].1 > 0.0 { wall[k].0 / wall[k].1 } else { color[k] };
            highest = highest.max(top[k]);
            [c.x, c.y, c.z, top[k]]
        })
        .collect();
    let walls = (0..SIDE * SIDE).map(|k| if house(k) { standing[k].wall } else { Wall::default() }).collect();
    // ── the street's light at night ──
    let to = to_houses(house);
    let lit = street_lit::paint(&street_lit::Around {
        corner: s.corner,
        wide: SIDE as f32 * CELL,
        ways: &s.ways,
        signs: s.parts.iter().flat_map(|p| p.signs.iter().copied()).collect(),
        house: |p| cell(p.x, p.y).and_then(|k| to[k]).map(|v| v.as_vec2() * CELL),
        // (A sign may hang over the map's edge.)
        ground: |p| {
            let k = ((p - s.corner) / CELL).as_ivec2().clamp(IVec2::ZERO, IVec2::splat(n - 1));
            ground[(k.y * n + k.x) as usize]
        },
    });
    Painted { corner: s.corner, cells, walls, lit, top: highest }
}

/// The map (color and height), its walls and the street's light.
fn images_of(p: &Painted) -> [Image; 3] {
    let image = |side: usize, bytes: Vec<u8>, format: TextureFormat| Image::new(Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 1 }, TextureDimension::D2, bytes, format, RenderAssetUsages::RENDER_WORLD);
    let mut map = image(SIDE, p.cells.iter().flatten().flat_map(|v| super::coast_look::f16_bits(*v).to_le_bytes()).collect(), TextureFormat::Rgba16Float);
    map.sampler = ImageSampler::linear();
    let walls = image(SIDE, p.walls.iter().flatten().flat_map(|v| v.to_le_bytes()).collect(), TextureFormat::Rgba32Float);
    [map, walls, street_lit::image(&p.lit)]
}

/// Keep the map around the eye, and the car paints looking in it.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_street_mirror(
    sim: Res<Sim>,
    time: Res<Time<Real>>,
    assets: Res<GameAssets>,
    state: Res<RenderState>,
    vr: Res<VehicleRender>,
    cams: Query<&GlobalTransform, With<OrbitCamera>>,
    mut sm: ResMut<StreetMirror>,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<super::car_paint::CarPaintMaterial>>,
) {
    let _t = crate::frame_stats::span("sync_street_mirror");
    let sm = &mut *sm;
    sm.since += time.delta_secs();
    if let Some(job) = sm.job.take_if(|j| j.is_finished()) {
        let p = block_on(job);
        let [map, walls, lit] = images_of(&p).map(|i| images.add(i));
        // (`street_lit::sync_street_lit` lays this one on.)
        sm.lit = Some((lit, Vec4::new(p.corner.x, p.corner.y, SIDE as f32 * CELL, 0.0)));
        for m in [&vr.paint, &vr.glass].into_iter().flatten() {
            if let Some(mut m) = mats.get_mut(m) {
                m.extension.street = Some(map.clone());
                m.extension.walls = Some(walls.clone());
                m.extension.params.street = Vec4::new(p.corner.x, p.corner.y, CELL, SIDE as f32);
                m.extension.params.mode.y = p.top;
            }
        }
    }
    if sm.job.is_some() {
        return;
    }
    let Ok(cam) = cams.single() else { return };
    let eye = cam.translation();
    let w = &sim.world;
    let here = Vec2::new(eye.x, eye.z);
    if eye.y - w.surface_height(SVec2::new(eye.x, eye.z)) > EYE_UP {
        return;
    }
    let (houses, roads) = (state.far.version(), w.roads.version);
    let moved = sm.middle.is_none_or(|m| m.distance(here) > MOVE);
    if !moved && ((houses, roads) == (sm.houses, sm.roads) || sm.since < REPAINT_EVERY) {
        return;
    }
    (sm.middle, sm.houses, sm.roads, sm.since) = (Some(here), houses, roads, 0.0);
    let half = SIDE as f32 * CELL * 0.5;
    let corner = (here - Vec2::splat(half)).round();
    let (lo, hi) = (SVec2::new(corner.x, corner.y), SVec2::new(corner.x + half * 2.0, corner.y + half * 2.0));
    let ways = w
        .roads
        .segments_near_box(lo, hi)
        .into_iter()
        .filter_map(|id| {
            let s = w.roads.segment(id);
            if s.tunnel || s.viaduct || s.is_rail() {
                return None;
            }
            let (a, b) = w.roads.segment_points(id);
            Some(Way { a: Vec3::new(a.x, w.road_height(id, 0.0), a.y), b: Vec3::new(b.x, w.road_height(id, 1.0), b.y), road: s.half_width(), corridor: s.corridor_half_width() })
        })
        .collect();
    let flat = w.landscape.is_flat();
    let ground = (0..GROUND_SIDE * GROUND_SIDE)
        .map(|k| {
            let p = SVec2::new(corner.x + (k % GROUND_SIDE) as f32 * GROUND_STEP, corner.y + (k / GROUND_SIDE) as f32 * GROUND_STEP);
            (if w.relief { w.surface_height(p) } else { 0.0 }, !flat && w.landscape.is_water(p))
        })
        .collect();
    let pal = &assets.palette;
    let scene = Scene { corner, parts: state.far.parts_between(lo, hi), ways, ground, asphalt: pal.asphalt, paving: pal.paving, lot: pal.lot_vacant };
    sm.job = Some(super::first_build::pool().spawn(async move { paint(&scene) }));
}

#[cfg(test)]
pub(super) mod tests {
    use super::far_lod::Sign;
    use super::*;

    fn quad(m: &mut MeshData, p: [Vec3; 4], c: [f32; 4]) {
        let b = m.positions.len() as u32;
        for q in p {
            m.positions.push(q.to_array());
            m.normals.push([0.0; 3]);
            m.colors.push(c);
        }
        m.indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    /// A red house of 12 m beside a street: its outer cells are 12 m high
    /// and red, the street in front of it asphalt at the ground's height.
    #[test]
    fn a_house_beside_a_street_is_on_the_map_in_its_own_color() {
        let red = [0.4, 0.05, 0.04, 1.0];
        let (mut walls, mut roof) = (MeshData::default(), MeshData::default());
        let (x0, x1, z0, z1, h) = (20.0, 40.0, 10.0, 30.0, 12.0);
        let v = Vec3::new;
        quad(&mut walls, [v(x0, 0.0, z0), v(x0, h, z0), v(x1, h, z0), v(x1, 0.0, z0)], red);
        quad(&mut walls, [v(x1, 0.0, z0), v(x1, h, z0), v(x1, h, z1), v(x1, 0.0, z1)], red);
        quad(&mut roof, [v(x0, h, z0), v(x0, h, z1), v(x1, h, z1), v(x1, h, z0)], [0.1, 0.1, 0.1, 1.0]);
        let scene = Scene {
            corner: Vec2::ZERO,
            parts: vec![std::sync::Arc::new(vec![(Surface::Brick, walls), (Surface::RoofFelt, roof)].into())],
            ways: vec![Way { a: v(0.0, 0.0, 4.0), b: v(60.0, 0.0, 4.0), road: 3.0, corridor: 5.5 }],
            ground: vec![(0.0, false); GROUND_SIDE * GROUND_SIDE],
            asphalt: [0.05; 3],
            paving: [0.25; 3],
            lot: [0.1; 3],
        };
        let p = paint(&scene);
        let at = |x: usize, z: usize| p.cells[z * SIDE + x];
        let front = at(30, 10);
        assert!((front[3] - h).abs() < 0.01 && front[0] > 0.3 && front[1] < 0.1, "{front:?}");
        assert_eq!(at(30, 4), [0.05, 0.05, 0.05, ASPHALT_Y], "the road, as high as it is drawn");
        assert_eq!(at(30, 8)[0], 0.25, "the sidewalk");
        assert!((p.top - h).abs() < 0.01);
        assert_eq!(at(200, 200)[3], 0.0);
        // The wall in it faces the street at z = 10, 20 m wide; it begins on
        // the right as the map lies, the left as one faces it.
        assert_eq!(p.walls[10 * SIDE + 30], [0.0, z0 - z1, -z0, -x1]);
        assert_eq!(p.walls[4 * SIDE + 30], Wall::default(), "none in the road");
    }

    /// Two rows of houses along a street that runs aslant, `at` its middle,
    /// and a steep bank of grass past them. The map around it, and the ways
    /// the houses' four sides face.
    fn aslant(at: Vec2) -> (Painted, [Vec2; 4]) {
        let (along, across) = (Vec2::from_angle(0.3), Vec2::from_angle(0.3).perp());
        let mut walls = MeshData::default();
        for side in [-1.0f32, 1.0] {
            for k in -4..4 {
                let c = at + along * (k as f32 * 15.0 + 7.0) + across * side * 14.0;
                let h = 9.0 + (k + 4) as f32;
                let q = [(-6.0, -5.0), (6.0, -5.0), (6.0, 5.0), (-6.0, 5.0)].map(|(x, z)| c + along * x + across * z);
                for i in 0..4 {
                    let (a, b) = (q[i], q[(i + 1) % 4]);
                    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
                    quad(&mut walls, [v(a, 0.0), v(a, h), v(b, h), v(b, 0.0)], [0.5, 0.4, 0.3, 1.0]);
                }
                quad(&mut walls, [q[0], q[3], q[2], q[1]].map(|p| Vec3::new(p.x, h, p.y)), [0.2, 0.2, 0.2, 1.0]);
            }
        }
        let corner = at - Vec2::splat(SIDE as f32 * CELL * 0.5);
        // The ground climbs 30 m from 64 to 80 m east of the middle.
        let ground = (0..GROUND_SIDE * GROUND_SIDE).map(|k| (if k % GROUND_SIDE > 12 { 30.0 } else { 0.0 }, false)).collect();
        let scene = Scene { corner, parts: vec![std::sync::Arc::new(vec![(Surface::Brick, walls)].into())], ways: Vec::new(), ground, asphalt: [0.05; 3], paving: [0.25; 3], lot: [0.1; 3] };
        (paint(&scene), [across * -1.0, along, across, along * -1.0])
    }

    /// The rays off a meter of a car's door in that street, a little bowed as
    /// doors are, seen from the sidewalk 2 m off: rows of [`ROW`].
    fn door(at: Vec2) -> Vec<(Vec3, Vec3)> {
        let (along, across) = (Vec2::from_angle(0.3), Vec2::from_angle(0.3).perp());
        let v = |q: Vec2, y: f32| Vec3::new(q.x, y, q.y);
        let eye = v(at - across * 3.0, 1.5);
        (0..ROW * 8)
            .map(|k| {
                let (u, h) = ((k % ROW) as f32 / ROW as f32 - 0.5, (k / ROW) as f32 / 8.0 - 0.5);
                let p = v(at + along * u - across, 0.9 + h * 0.4);
                let n = v(along * u * 0.3 - across, 0.25 + h * 0.3).normalize();
                (p, (p - eye).normalize().reflect(n))
            })
            .collect()
    }
    const ROW: usize = 240;

    /// The computer's own software renderer (part of Windows), one for all
    /// tests and one look at a time: each used to set up and take down its
    /// own, up to three at once, and `d3d10warp.dll` crashed in that once.
    static SOFT: std::sync::LazyLock<std::sync::Mutex<bevy::render::settings::RenderResources>> = std::sync::LazyLock::new(|| {
        use bevy::render::settings::{Backends, WgpuSettings};
        let options = WgpuSettings { backends: Some(Backends::DX12), force_fallback_adapter: true, ..default() };
        std::sync::Mutex::new(block_on(bevy::render::renderer::initialize_renderer(Backends::DX12, None, &options)))
    });

    /// What the car paint's shader finds in a map for each ray (from, along):
    /// how far along a wall, the wall's number, how much of it is window,
    /// whether it has windows, the way it faces, whether anything was met,
    /// and the red in its color.
    fn mirrored(p: &Painted, rays: &[(Vec3, Vec3)], jitter: Vec2, melts: bool) -> Vec<[f32; 8]> {
        let main = format!(
            "let m = street_ray(given[i * 2u].xyz, given[i * 2u + 1u].xyz, vec2({:?}, {:?}));
    let f = facade(m, 0.0, 0.03, 1.0);
    found[i * 2u] = vec4(m.along, m.wall, f.glass, select(0.0, 1.0, has_windows(m, 0.0)));
    found[i * 2u + 1u] = vec4(m.normal.xz, m.hit, m.color.r);",
            jitter.x, jitter.y
        );
        let given: Vec<Vec4> = rays.iter().flat_map(|(a, b)| [a.extend(0.0), b.extend(0.0)]).collect();
        worked_out(p, melts, &main, &given, rays.len(), 2).chunks_exact(8).map(|c| c.try_into().unwrap()).collect()
    }

    /// What `main`, a few lines over the paint's functions, answers for each
    /// of `n` numbers `i`: it reads `given` and writes `each` lots of four to
    /// `found`. Worked out by the software renderer ([`SOFT`]), so it is the
    /// same on any card and does not need one.
    pub(in crate::render) fn worked_out(p: &Painted, melts: bool, main: &str, given: &[Vec4], n: usize, each: usize) -> Vec<f32> {
        worked_out_with("", p, melts, main, given, n, each)
    }

    /// The same with functions of `more` to call.
    pub(in crate::render) fn worked_out_with(more: &str, p: &Painted, melts: bool, main: &str, given: &[Vec4], n: usize, each: usize) -> Vec<f32> {
        use bevy::render::render_resource::encase::UniformBuffer;
        use bevy::render::render_resource::*;
        let r = SOFT.lock().unwrap_or_else(|e| e.into_inner());
        let (device, queue) = (&r.0, &r.1);
        let src = format!(
            "const MELTS: bool = {melts};
{more}{}{}
@group(1) @binding(0) var<storage, read> given: array<vec4<f32>>;
@group(1) @binding(1) var<storage, read_write> found: array<vec4<f32>>;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
    let i = id.x;
    // (All that is bound has to be used.)
    _ = textureSampleLevel(street_map, street_between, vec2(0.0), 0.0) + textureLoad(street_walls, vec2(0), 0) + textureLoad(street_lit, vec2(0), 0, 0) + car.look;
    if i >= {n}u {{
        return;
    }}
    {main}
}}",
            street_lit::LIT_SRC,
            super::super::car_paint::CAR_FN_SRC.replace("#{MATERIAL_BIND_GROUP}", "0"),
        );
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(src.into()) });
        let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("main"), compilation_options: default(), cache: None });
        let neon = Vec4::new(1.0, 0.3, 0.8, 1.0);
        // (Panes close from 10 to 20 m; it is night, the lamps a plain white.)
        let lit = street_lit::StreetLit { map: Vec4::new(p.corner.x, p.corner.y, SIDE as f32 * CELL, 0.0), lamp: Vec4::ONE };
        let params = super::super::car_paint::CarPaintParams { street: Vec4::new(p.corner.x, p.corner.y, CELL, SIDE as f32), mode: Vec4::new(0.0, p.top, 10.0, 20.0), neon_a: neon, neon_b: neon, neon_c: neon, lit, ..default() };
        let mut uniform = UniformBuffer::new(Vec::<u8>::new());
        uniform.write(&params).unwrap();
        let buffer = |contents: &[u8], usage: BufferUsages| device.create_buffer_with_data(&BufferInitDescriptor { label: None, contents, usage });
        let uniform = buffer(&uniform.into_inner(), BufferUsages::UNIFORM);
        let views = images_of(p).map(|i| device.create_texture_with_data(queue, &i.texture_descriptor, TextureDataOrder::default(), &i.data.unwrap()).create_view(&default()));
        let sampler = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() });
        let flat: Vec<u8> = given.iter().flat_map(|v| v.to_array()).flat_map(f32::to_le_bytes).collect();
        let size = (n * each * 16) as u64;
        let given = buffer(&flat, BufferUsages::STORAGE);
        let found = device.create_buffer(&BufferDescriptor { label: None, size, usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC, mapped_at_creation: false });
        let out = device.create_buffer(&BufferDescriptor { label: None, size, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        let entry = |binding, resource| BindGroupEntry { binding, resource };
        let scene = device.create_bind_group(None, &pipeline.get_bind_group_layout(0).into(), &[entry(100, uniform.as_entire_binding()), entry(101, BindingResource::TextureView(&views[0])), entry(102, BindingResource::Sampler(&sampler)), entry(103, BindingResource::TextureView(&views[1])), entry(104, BindingResource::TextureView(&views[2]))]);
        let work = device.create_bind_group(None, &pipeline.get_bind_group_layout(1).into(), &[entry(0, given.as_entire_binding()), entry(1, found.as_entire_binding())]);
        let mut e = device.create_command_encoder(&default());
        {
            let mut pass = e.begin_compute_pass(&default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &scene, &[]);
            pass.set_bind_group(1, &work, &[]);
            pass.dispatch_workgroups(n.div_ceil(64) as u32, 1, 1);
        }
        e.copy_buffer_to_buffer(&found, 0, &out, 0, size);
        queue.submit([e.finish()]);
        out.slice(..).map_async(MapMode::Read, |r| r.unwrap());
        device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = out.slice(..).get_mapped_range().to_vec();
        bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
    }

    /// The map of flat land with these streets, houses (gray walls 12 m high
    /// around these boxes) and lit signs on it, its corner at the origin.
    pub(in crate::render) fn land(ways: Vec<Way>, houses: &[(Vec2, Vec2)], signs: Vec<Sign>) -> Painted {
        let mut walls = MeshData::default();
        for &(lo, hi) in houses {
            let c = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
            let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
            for i in 0..4 {
                let (a, b) = (c[i], c[(i + 1) % 4]);
                quad(&mut walls, [v(a, 0.0), v(a, 12.0), v(b, 12.0), v(b, 0.0)], [0.4, 0.4, 0.4, 1.0]);
            }
            quad(&mut walls, [c[0], c[3], c[2], c[1]].map(|p| v(p, 12.0)), [0.2, 0.2, 0.2, 1.0]);
        }
        let mut chunk = super::super::far_lod::FarChunk::from(vec![(Surface::Brick, walls)]);
        chunk.signs = signs;
        paint(&Scene { corner: Vec2::ZERO, parts: vec![std::sync::Arc::new(chunk)], ways, ground: vec![(0.0, false); GROUND_SIDE * GROUND_SIDE], asphalt: [0.05; 3], paving: [0.25; 3], lot: [0.1; 3] })
    }

    /// A map of nothing at all, for what does not look at one.
    pub(in crate::render) fn empty_land() -> Painted {
        land(Vec::new(), &[], Vec::new())
    }

    /// Neon lies in the road where lit signs hang over it, and only there:
    /// not on the empty highway past the houses, nor under a sign on the
    /// twentieth floor. (It lay on every road, and a car's doors shone pink
    /// and cyan with no sign for a mile.)
    #[test]
    fn neon_lies_in_the_road_only_by_lit_signs() {
        // Signs of 3 m² over 60 m of street, the road going on past them;
        // as many again high up on a tower.
        let along = |x: f32, y: f32| Sign { at: Vec3::new(x, y, 20.0), area: 3.0, color: Vec3::X };
        let signs: Vec<Sign> = (0..12).map(|k| along(20.0 + 5.0 * k as f32, 4.0)).chain((0..12).map(|k| along(200.0 + 2.0 * k as f32, 60.0))).collect();
        let p = land(Vec::new(), &[], signs);
        let at: Vec<Vec4> = [50.0, 110.0, 150.0, 212.0].map(|x| Vec4::new(x, 1.0, 26.0, 0.0)).to_vec();
        let r = worked_out(&p, true, "found[i] = vec4(signs_near(given[i].xyz), dot(neon_env(normalize(vec3(0.4, -0.2, 0.9)), given[i].xyz), vec3(1.0)), 0.0, 0.0);", &at, at.len(), 1);
        let near: Vec<f32> = r.chunks_exact(4).map(|c| c[0]).collect();
        assert!(near[0] > 0.9 && near[1] > 0.02 && near[1] < near[0] && near[2] == 0.0 && near[3] == 0.0, "{near:?}");
        assert!(r.chunks_exact(4).all(|c| c[1] > 0.0), "there is neon to lay: {r:?}");
        // (And before there is a map, and in every shot that takes it off.)
        assert!(super::super::car_paint::CAR_FN_SRC.contains("if car.street.w < 1.0 {\n        return 1.0;"));
    }

    /// The houses in a door hold still, 2.5 km out as in the middle of the
    /// map: each wall faces as it is built, its windows lie where they would
    /// in the middle, close together where the door's points are, and the
    /// wander of the look does not move them. (The walls' direction used to be
    /// felt out along each ray, and the windows measured by it from the middle
    /// of the map: there they raced over the door in zebra stripes.)
    #[test]
    fn houses_hold_still_in_a_door_far_from_the_middle_of_the_map() {
        let out_there = Vec2::new(1700.0, -1900.0);
        let ((near, _), (far, sides)) = (aslant(Vec2::ZERO), aslant(out_there));
        for melts in [true, false] {
            let home = mirrored(&near, &door(Vec2::ZERO), Vec2::ZERO, melts);
            let out = mirrored(&far, &door(out_there), Vec2::ZERO, melts);
            let wandered = mirrored(&far, &door(out_there), Vec2::new(0.4, -0.3), melts);
            let on_wall = |f: &&[f32; 8]| f[1] >= 0.0;
            let n = out.iter().filter(on_wall).count();
            assert!(n * 2 > out.len(), "{n} of {} rays meet a wall", out.len());
            for f in out.iter().filter(on_wall) {
                assert!(sides.iter().any(|s| s.distance(Vec2::new(f[4], f[5])) < 1e-3), "no side of a house faces {:?}", &f[4..6]);
                assert!(f[3] == 1.0, "a house without windows: {f:?}");
            }
            // (Where the map's squares end one house and the next begins, or
            // its roof, a few points see the other.)
            let other = |a: &[[f32; 8]], b: &[[f32; 8]]| a.iter().zip(b).filter(|(a, b)| (a[2] - b[2]).abs() > 0.05).count() * 100 / a.len();
            let (moved, wander) = (other(&home, &out), other(&out, &wandered));
            let neighbors = |v: &[[f32; 8]]| -> Vec<[[f32; 8]; 2]> { v.chunks(ROW).flat_map(|r| r.windows(2).map(|w| [w[0], w[1]])).filter(|w| w[0][1] >= 0.0 && w[0][1] == w[1][1]).collect() };
            let jump = neighbors(&out).iter().map(|w| (w[0][0] - w[1][0]).abs()).fold(0.0, f32::max);
            let edges = |v: &[[f32; 8]]| neighbors(v).iter().filter(|w| (w[0][2] > 0.5) != (w[1][2] > 0.5)).count();
            assert!(moved < 5, "melts {melts}: {moved} % see something else than in the middle");
            assert!(wander < 12, "melts {melts}: {wander} % see something else a look later");
            assert!(jump < 2.0, "melts {melts}: the wall jumps {jump} m from one point of the door to the next");
            assert!(edges(&out) < edges(&home) * 3 / 2, "melts {melts}: stripes: {} edges of windows over the door, {} in the middle", edges(&out), edges(&home));
        }
    }

    /// A wall's color holds still while the look wanders, where the map's
    /// squares of it differ: it used to be the color of the one square each
    /// look came down in, and a grain lay over the houses in every window.
    #[test]
    fn a_walls_color_holds_still() {
        let (mut map, _) = aslant(Vec2::ZERO);
        for (k, c) in map.cells.iter_mut().enumerate().filter(|(_, c)| c[3] > 5.0) {
            c[0] = if (k % SIDE + k / SIDE) % 2 == 0 { 0.6 } else { 0.1 };
        }
        for melts in [true, false] {
            let [a, b] = [Vec2::ZERO, Vec2::new(0.4, -0.3)].map(|j| mirrored(&map, &door(Vec2::ZERO), j, melts));
            let same: Vec<f32> = a.iter().zip(&b).filter(|(a, b)| a[1] >= 0.0 && a[1] == b[1] && a[4..6] == b[4..6]).map(|(a, b)| (a[7] - b[7]).abs()).collect();
            let moved = same.iter().filter(|d| **d > 0.02).count();
            assert!(same.len() * 2 > a.len() && moved * 100 < same.len(), "melts {melts}: {moved} of {} points of a wall change color", same.len());
        }
    }

    /// A steep bank of grass is met, and has no windows.
    #[test]
    fn a_steep_bank_of_grass_is_no_house() {
        let (map, _) = aslant(Vec2::ZERO);
        let along = Vec2::from_angle(0.3);
        let rays: Vec<(Vec3, Vec3)> = (0..20).map(|k| (Vec3::new(0.0, 1.0, 0.0), Vec3::new(along.x, 0.01 * k as f32, along.y).normalize())).collect();
        for f in mirrored(&map, &rays, Vec2::ZERO, true) {
            assert!(f[6] > 0.9 && f[1] < 0.0 && f[3] == 0.0, "{f:?}");
        }
    }
}
