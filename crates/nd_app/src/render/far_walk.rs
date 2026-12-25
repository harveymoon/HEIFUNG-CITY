//! [r45-walk] Everyone far off walks.
//!
//! Past the near figures' reach (`near_people`, some 45 m from the usual
//! camera, 60 on the street) a figure used to be posed for good in half a
//! step and slid along so. Now the mesh of someone on their feet stands as
//! their body was made (`nd_procgen::people::far_figure`), and the graphics
//! card holds a table of ready-made poses (`nd_procgen::person::gait`): a
//! stride in 64, and a few ways to stand, for each kind of body. Which of them
//! a figure is in is its `MeshTag`, one number, worked out here from how far
//! it went ([`walk_on`]): the feet hold the ground whatever the game's speed,
//! up to a hurried two strides a second. Whoever sits, lies or rides is posed
//! for good as before (their meshes have no rig channel, and the shader leaves
//! them alone).
//!
//! The vertex shader is the near figures' own (`people_rig`), with a table
//! that never changes in place of this frame's bones; the surface is the plain
//! one of `StandardMaterial`. A near figure takes over the stride of the far
//! one it stands in for, and hands it back ([`Gait::phase`]).

use super::*;
use bevy::asset::uuid_handle;
use bevy::mesh::MeshTag;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::render::render_resource::AsBindGroup;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::{Shader, ShaderRef};
use nd_procgen::person::gait::{self, Walker};

const FAR_SHADER: Handle<Shader> = uuid_handle!("8f3a61d2-4c7e-4b05-9a18-e27d5b90c364");
const FAR_PREPASS_SHADER: Handle<Shader> = uuid_handle!("d19c0b57-6ea3-48f2-b7d4-03a5f8e61c29");

pub(super) type FarPeopleMaterial = ExtendedMaterial<StandardMaterial, FarPeople>;

/// The poses far figures share, over a plain material.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(super) struct FarPeople {
    #[storage(101, read_only)]
    pub poses: Handle<ShaderBuffer>,
}

impl MaterialExtension for FarPeople {
    fn vertex_shader() -> ShaderRef {
        FAR_SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        FAR_PREPASS_SHADER.into()
    }
}

/// The far figures' materials: in their own looks, selected, in the spotlight,
/// and the plain stand-in's.
#[derive(Clone)]
pub(super) struct Worn {
    pub own: Handle<FarPeopleMaterial>,
    pub selected: Handle<FarPeopleMaterial>,
    pub spotlight: Handle<FarPeopleMaterial>,
    pub plain: Handle<FarPeopleMaterial>,
}

/// What a far figure's materials are made with.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Wardrobe<'w> {
    plain: Res<'w, Assets<StandardMaterial>>,
    far: ResMut<'w, Assets<FarPeopleMaterial>>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
}

impl Wardrobe<'_> {
    pub(super) fn made(&mut self, mats: &Materials) -> Worn {
        let poses = self.buffers.add(ShaderBuffer::new(&table(), bevy::asset::RenderAssetUsages::RENDER_WORLD));
        let mut over = |base: StandardMaterial| self.far.add(FarPeopleMaterial { base, extension: FarPeople { poses: poses.clone() } });
        let like = |h: &Handle<StandardMaterial>| self.plain.get(h).cloned().unwrap_or_default();
        Worn {
            own: over(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.85, reflectance: 0.3, ..default() }),
            selected: over(like(&mats.citizen_selected)),
            spotlight: over(like(&mats.citizen_spotlight)),
            plain: over(like(&mats.citizen)),
        }
    }
}

/// Every pose as the shader reads it, after a head it does not use.
fn table() -> Vec<u8> {
    let mut out = vec![0u8; people_rig::HEAD_BYTES];
    for b in gait::poses() {
        out.extend_from_slice(&people_rig::bone_bytes(&b));
    }
    out
}

/// How a far figure goes.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Gait {
    /// Whose steps they take; none: posed for good.
    pub walker: Option<Walker>,
    /// On their way, by where the last tick had them.
    pub walking: bool,
    /// Theirs alone: how they stand.
    pub seed: u32,
    /// How far into a stride they are, 0 to 1.
    pub phase: f32,
    last: Vec2,
}

impl Gait {
    pub(super) fn new(seed: u32) -> Self {
        Gait { seed, phase: (seed % 997) as f32 / 997.0, ..default() }
    }

    /// Someone who goes so (see [`Self::walker`] and [`Self::walking`]).
    pub(super) fn going(self, walker: Option<Walker>, walking: bool) -> Self {
        Gait { walker, walking, ..self }
    }

    /// A step on to `at`, `dt` seconds later, at a size of `stature`: the pose
    /// they are in.
    fn on_to(&mut self, at: Vec2, stature: f32, dt: f32) -> u32 {
        let moved = at.distance(std::mem::replace(&mut self.last, at));
        let Some(w) = self.walker else { return gait::AS_MADE };
        if !self.walking {
            return w.stand(self.seed);
        }
        // (Set down somewhere else, or out of sight until now: no stride.)
        if moved < 6.0 {
            self.phase = (self.phase + (moved / (w.stride() * stature).max(0.2)).min(2.0 * dt)).fract();
        }
        w.step(self.phase)
    }
}

/// Everyone shown a step on, now that all stand where this frame has them.
pub(super) fn walk_on(time: Res<Time>, mut q: Query<(&Transform, &Visibility, &mut Gait, &mut MeshTag)>) {
    let _t = crate::frame_stats::span("walk_on");
    let dt = time.delta_secs().clamp(1e-4, 0.25);
    q.par_iter_mut().for_each(|(t, vis, mut gait, mut tag)| {
        if *vis == Visibility::Hidden {
            return;
        }
        let pose = gait.on_to(Vec2::new(t.translation.x, t.translation.z), t.scale.x, dt);
        if tag.0 != pose {
            tag.0 = pose;
        }
    });
}

fn add_shaders(mut shaders: ResMut<Assets<Shader>>) {
    let _ = shaders.insert(FAR_SHADER.id(), Shader::from_wgsl(people_rig::vertex_src(false, 0), "nd_app/far_people.wgsl"));
    let _ = shaders.insert(FAR_PREPASS_SHADER.id(), Shader::from_wgsl(people_rig::vertex_src(true, 0), "nd_app/far_people_prepass.wgsl"));
}

pub(super) struct FarPeoplePlugin;

impl Plugin for FarPeoplePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<FarPeopleMaterial>::default()).add_systems(Startup, add_shaders);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_procgen::people::{far_figure, PersonKey, Stance};

    fn someone() -> Gait {
        Gait { walker: Walker::of(&PersonKey::default()), walking: true, ..Gait::new(7) }
    }

    /// A stride goes by with the ground: as many poses as there are for it,
    /// and the same one again a stride on; standing still, none.
    #[test]
    fn the_feet_go_with_the_ground() {
        let mut g = someone();
        let stride = g.walker.unwrap().stride() * 0.95;
        g.on_to(Vec2::ZERO, 0.95, 0.016);
        let first = g.phase;
        let mut seen = std::collections::BTreeSet::new();
        for i in 1..=128 {
            seen.insert(g.on_to(Vec2::new(stride * i as f32 / 128.0, 0.0), 0.95, 0.016));
        }
        assert_eq!(seen.len() as u32, gait::STEPS);
        assert!((g.phase - first).abs() < 0.01 || (g.phase - first).abs() > 0.99, "{first} to {}", g.phase);
        let held = g.on_to(Vec2::new(stride, 0.0), 0.95, 0.016);
        assert_eq!(g.on_to(Vec2::new(stride, 0.0), 0.95, 0.016), held, "a paused city holds its step");
        g.walking = false;
        assert!(!seen.contains(&g.on_to(Vec2::new(stride, 0.0), 0.95, 0.016)), "stopped, they stand");
        g.walker = None;
        assert_eq!(g.on_to(Vec2::new(stride, 0.0), 0.95, 0.016), gait::AS_MADE);
    }

    /// At sixteen times the speed the legs do not whirl, and someone set down
    /// across the city does not start with a jump of the legs.
    #[test]
    fn nobody_whirls() {
        let mut g = someone();
        g.on_to(Vec2::ZERO, 1.0, 0.016);
        let was = g.phase;
        g.on_to(Vec2::new(0.4, 0.0), 1.0, 0.016);
        assert!((g.phase - was).rem_euclid(1.0) <= 0.0321, "{was} to {}", g.phase);
        let was = g.phase;
        g.on_to(Vec2::new(900.0, 0.0), 1.0, 0.016);
        assert_eq!(g.phase, was);
    }

    /// The table holds every pose a figure may be told to take, and only the
    /// meshes of those on their feet have bones to pose.
    #[test]
    fn the_table_holds_every_pose() {
        let rows = (table().len() - people_rig::HEAD_BYTES) / people_rig::FIGURE_BYTES;
        assert_eq!(rows, gait::poses().len());
        for child in [false, true] {
            for woman in [false, true] {
                let k = PersonKey { child, woman, ..default() };
                let w = Walker::of(&k).unwrap();
                assert!((w.step(0.999) as usize) < rows && (w.stand(u32::MAX) as usize) < rows);
                assert_eq!(far_figure(&k).aux.len(), far_figure(&k).positions.len());
                assert!(far_figure(&PersonKey { stance: Stance::Bench, ..k }).aux.is_empty() && far_figure(&PersonKey { ride: true, ..k }).aux.is_empty());
            }
        }
    }
}
