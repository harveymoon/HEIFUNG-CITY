//! [r34-offroad] Dust behind vehicles on a dry gravel road or dirt track:
//! a few soft camera-facing puffs (the haze's puff texture) trailing each
//! moving vehicle, rising, spreading and thinning behind it, more and
//! bigger the faster it goes and the rougher the track (a dirt track more
//! than gravel). None in the mud (`World::tracks_muddy`). Only the vehicles
//! nearest the camera are dusted; the puffs hang still while the game is
//! paused (the scene clock).

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

use crate::sim::Sim;

/// Puffs behind each vehicle.
const PUFFS: usize = 7;
/// Seconds (scene clock) a puff takes from the wheels to gone.
const LIFE: f32 = 2.6;
/// Vehicles further than this from the eye raise no dust drawn (m).
const REACH: f32 = 500.0;
/// At most this many vehicles dusted at once (the nearest).
const MAX_CARS: usize = 32;

#[derive(Component)]
pub(super) struct DustPuff {
    k: usize,
}

#[derive(Default)]
pub(super) struct DustState {
    quad: Option<Handle<Mesh>>,
    mat: Option<Handle<StandardMaterial>>,
    spawned: bool,
    /// This frame's dusty vehicles: distance², rear point, direction, speed,
    /// roughness, a phase.
    near: Vec<(f32, Vec3, Vec2, f32, f32, f32)>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_dust(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    clock: Res<super::climate::SceneClock>,
    mut state: Local<DustState>,
    cams: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut puffs: Query<(&DustPuff, &mut Transform, &mut Visibility)>,
) {
    let _t = crate::frame_stats::span("sync_dust");
    let w = &sim.world;
    if w.way_surfaces.is_empty() && !state.spawned {
        return;
    }
    if state.quad.is_none() {
        state.quad = Some(meshes.add(Rectangle::new(1.0, 1.0)));
        let tex = images.add(super::haze::puff_image());
        state.mat = Some(materials.add(StandardMaterial {
            base_color: Color::linear_rgba(0.42, 0.36, 0.27, 0.5),
            base_color_texture: Some(tex),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            ..default()
        }));
    }
    if !state.spawned {
        let (quad, mat) = (state.quad.clone().unwrap(), state.mat.clone().unwrap());
        for k in 0..PUFFS * MAX_CARS {
            commands.spawn((Mesh3d(quad.clone()), MeshMaterial3d(mat.clone()), Transform::from_scale(Vec3::ZERO), Visibility::Hidden, NotShadowCaster, NotShadowReceiver, DustPuff { k }));
        }
        state.spawned = true;
        return;
    }
    let Some(cam) = cams.iter().next() else { return };
    let face = cam.compute_transform().rotation;
    let eye = cam.translation();
    let mut near = std::mem::take(&mut state.near);
    near.clear();
    if !w.tracks_muddy() {
        let f = sim.frac();
        let net = &w.traffic.net;
        for (id, car) in w.traffic.cars.iter() {
            let Some(lane) = car.route.get(car.idx).and_then(|&l| net.lanes.get(l as usize)) else { continue };
            if !lane.track || car.v < 2.0 {
                continue;
            }
            let (pos, heading) = car.body_pose_at(f);
            let d = Vec2::new(heading.cos(), heading.sin());
            let back = pos - d * 2.4;
            let y = w.car_height_at(car, pos);
            let p = Vec3::new(back.x, y, back.y);
            let d2 = p.distance_squared(eye);
            if d2 < REACH * REACH {
                near.push((d2, p, d, car.v, lane.rough, (slotmap::Key::data(&id).as_ffi() % 113) as f32 * 0.091));
            }
        }
        if near.len() > MAX_CARS {
            near.select_nth_unstable_by(MAX_CARS - 1, |a, b| a.0.total_cmp(&b.0));
            near.truncate(MAX_CARS);
        }
    }
    let now = clock.t;
    for (puff, mut tf, mut vis) in &mut puffs {
        let slot = puff.k / PUFFS;
        let i = puff.k % PUFFS;
        let Some(&(_, at, d, v, rough, ph)) = near.get(slot) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        let age = (now / LIFE + i as f32 / PUFFS as f32 + ph).fract();
        // Left behind at about the vehicle's speed, slowing in the air.
        let behind = v * LIFE * 0.45 * (1.0 - (1.0 - age).powi(2));
        let side = Vec2::new(-d.y, d.x) * ((i as f32 * 1.7 + ph * 9.0).sin() * (0.4 + 1.6 * age));
        let q = Vec2::new(at.x, at.z) - d * behind + side;
        let rise = 0.4 + 2.2 * age.powf(0.8);
        let pos = Vec3::new(q.x, at.y + rise, q.y);
        let k = (0.6 + rough) * (v / 9.0).clamp(0.4, 1.3);
        let size = k * (1.2 + 4.0 * age.powf(0.6)) * (1.0 - age).powf(0.5);
        let fade = super::haze::near_fade(eye.distance(pos), size);
        if fade < 0.05 || size < 0.05 {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        tf.translation = pos;
        tf.rotation = face;
        tf.scale = Vec3::splat(size * fade);
    }
    state.near = near;
}
