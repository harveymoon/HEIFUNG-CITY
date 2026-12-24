//! [r45-cars] What stands around the camera, for glossy cars to mirror.
//!
//! The car paint (`car_paint`) looks up where its mirrored ray meets the
//! street. What it looks in is a small map of the ground around the eye:
//! [`SIDE`]² cells of [`CELL`] meters, each with the height of its top (a
//! roof, or the ground) and a color (the wall under that roof, the road,
//! the sidewalk, a lawn). The houses are read from the simplified meshes
//! the far cells already keep (`far_lod::FarParts`), so a car mirrors the
//! real houses beside it in their own colors; the windows in them are
//! drawn by the shader.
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
struct Way {
    a: Vec3,
    b: Vec3,
    road: f32,
    corridor: f32,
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

struct Painted {
    corner: Vec2,
    /// Color and top height per cell, row by row (z).
    cells: Vec<[f32; 4]>,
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
    image: Option<Handle<Image>>,
}

/// A color bright enough to be a material (a few parts carry HDR colors).
fn albedo(c: [f32; 4]) -> Vec3 {
    Vec3::new(c[0], c[1], c[2]).clamp(Vec3::splat(0.012), Vec3::splat(0.8))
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
                    let inside = Vec2::new(nrm.x, nrm.z).normalize_or_zero() * CELL * 0.45;
                    for i in 0..=steps {
                        let q = a.lerp(b, i as f32 / steps as f32) - inside;
                        let Some(k) = cell(q.x, q.y) else { continue };
                        let w = area / (steps + 1) as f32;
                        wall[k].0 += c * w;
                        wall[k].1 += w;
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
    // ── the walls' colors on the houses' outer cells ──
    let house = |k: usize| top[k] > ground[k] + 1.5;
    for _ in 0..2 {
        let had = wall.clone();
        for j in 1..SIDE - 1 {
            for i in 1..SIDE - 1 {
                let k = j * SIDE + i;
                if had[k].1 > 0.0 || !house(k) {
                    continue;
                }
                for o in [k - 1, k + 1, k - SIDE, k + SIDE] {
                    wall[k].0 += had[o].0;
                    wall[k].1 += had[o].1;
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
    Painted { corner: s.corner, cells, top: highest }
}

fn image_of(p: &Painted) -> Image {
    let bytes: Vec<u8> = p.cells.iter().flatten().flat_map(|v| super::coast_look::f16_bits(*v).to_le_bytes()).collect();
    let mut img = Image::new(Extent3d { width: SIDE as u32, height: SIDE as u32, depth_or_array_layers: 1 }, TextureDimension::D2, bytes, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    img.sampler = ImageSampler::linear();
    img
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
        let img = image_of(&p);
        let h = match &sm.image {
            Some(h) => {
                let _ = images.insert(h.id(), img);
                h.clone()
            }
            None => sm.image.insert(images.add(img)).clone(),
        };
        for m in [&vr.paint, &vr.glass].into_iter().flatten() {
            if let Some(mut m) = mats.get_mut(m) {
                m.extension.street = Some(h.clone());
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
mod tests {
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
            parts: vec![std::sync::Arc::new(vec![(Surface::Brick, walls), (Surface::RoofFelt, roof)])],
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
    }
}
