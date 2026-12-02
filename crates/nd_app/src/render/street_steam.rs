//! [r25-stories] Steam from the street: the Empire District's street kit
//! stands orange-and-white steam stacks over manholes
//! (`nd_procgen::street::kit::grid_clutter`), and this puffs white steam out
//! of their tops. A few soft camera-facing puffs per stack (the haze's puff
//! texture), rising, growing and thinning as they go; only stacks near the
//! camera are drawn, and the steam hangs still while the game is paused.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

use super::street_look::StreetLamps;

/// Puffs in flight per stack.
const PUFFS: usize = 5;
/// Seconds (game clock) a puff takes from the stack to gone.
const LIFE: f32 = 5.5;
/// Stacks further than this from the eye are not puffed (m).
const REACH: f32 = 420.0;
/// At most this many stacks puff at once (the nearest).
const MAX_STACKS: usize = 48;

#[derive(Component)]
pub(super) struct SteamPuff {
    k: usize,
}

#[derive(Default)]
pub(super) struct SteamState {
    quad: Option<Handle<Mesh>>,
    mat: Option<Handle<StandardMaterial>>,
    /// Spawned puffs, `PUFFS` per slot, `MAX_STACKS` slots.
    spawned: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_street_steam(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lamps: Res<StreetLamps>,
    clock: Res<super::climate::SceneClock>,
    mut state: Local<SteamState>,
    cams: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut puffs: Query<(&SteamPuff, &mut Transform, &mut Visibility)>,
) {
    let _t = crate::frame_stats::span("sync_street_steam");
    if lamps.steam.is_empty() && !state.spawned {
        return;
    }
    if state.quad.is_none() {
        state.quad = Some(meshes.add(Rectangle::new(1.0, 1.0)));
        let tex = images.add(super::haze::puff_image());
        state.mat = Some(materials.add(StandardMaterial {
            base_color: Color::linear_rgba(0.9, 0.9, 0.92, 0.42),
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
        for k in 0..PUFFS * MAX_STACKS {
            commands.spawn((Mesh3d(quad.clone()), MeshMaterial3d(mat.clone()), Transform::from_scale(Vec3::ZERO), Visibility::Hidden, NotShadowCaster, NotShadowReceiver, SteamPuff { k }));
        }
        state.spawned = true;
        return;
    }
    let Some(cam) = cams.iter().next() else { return };
    let face = cam.compute_transform().rotation;
    let eye = cam.translation();
    // The nearest stacks in reach, nearest first.
    let mut near: Vec<(f32, Vec3)> = lamps.steam.iter().map(|p| (p.distance_squared(eye), *p)).filter(|(d, _)| *d < REACH * REACH).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MAX_STACKS);
    let now = clock.t;
    for (puff, mut tf, mut vis) in &mut puffs {
        let slot = puff.k / PUFFS;
        let i = puff.k % PUFFS;
        let Some(&(_, top)) = near.get(slot) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        // Age 0..1, the puffs of a stack evenly spaced in time, each stack
        // offset by its place.
        let off = (top.x * 0.37 + top.z * 0.61).fract().abs();
        let age = (now / LIFE + i as f32 / PUFFS as f32 + off).fract();
        let rise = 4.2 * (1.0 - (1.0 - age).powi(2));
        let sway = (now * 0.8 + i as f32 * 2.1 + off * 6.0).sin() * 0.5 * age;
        let pos = top + Vec3::new(sway, rise, sway * 0.6);
        // Grows as it rises; shrinks away at the end of its life (the one
        // material's alpha stays: thinning is drawn as fading size).
        let size = (0.9 + 2.6 * age.powf(0.7)) * (1.0 - age).powf(0.35);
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
}
