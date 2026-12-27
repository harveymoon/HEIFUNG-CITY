//! [look] The street at eye level: lamps that light the road at night, roads
//! that go dark and glossy in the rain, and how far you see (and in what
//! colour) by climate, weather and hour.
//!
//! - **Lamps.** Every lamp post records its lantern (`Geometry::lamps`); at
//!   night a small pool of real point lights (no shadows, clustered) is hung
//!   on the lamps in view nearest the camera, fading out at the pool's edge
//!   so moving the camera does not pop them. Every lamp also
//!   throws a cheap pool of light on the ground: an additive disc under the
//!   lantern, one merged mesh per patch of the map, that fades in where the
//!   real lights stop, so a city seen from far off is lit street by street
//!   instead of in a small ring round the middle of the view.
//!   [r46-estates] The lamp posts on lots (an estate's garden, a square, a
//!   mall's deck) do the same, lower and softer ([`LotLamps`]); [r46-boats]
//!   so do the docks'.
//! - **Wet roads.** While it rains the asphalt and paving darken and lose
//!   most of their roughness (the roughness maps keep their variation, so
//!   worn patches stay dull and the smooth ones read as puddles). They dry
//!   slowly after the rain. Snow climates stay dry.
//! - **Fog.** The haze takes a climate's tint (dusty in the desert, cold
//!   and pale in the arctic, wet green-grey in the tropics, sulphur grey on
//!   volcanic maps) and closes in under rain, snow and at night in humid
//!   climates; the falloff follows the camera (walk view sees less).

use bevy::asset::uuid_handle;
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::Vec3A;
use bevy::pbr::{DistanceFog, ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::{Shader, ShaderRef};
use nd_procgen::{MeshData, Surface};
use nd_sim::Climate;
use std::collections::HashMap;

use super::look::Quality;
use super::{sky, smoothstep, to_mesh, Lighting, Materials, RenderStats};
use crate::camera::{CameraMode, OrbitCamera};
use crate::sim::Sim;
use crate::tools::{Depth, ToolState};

/// The lamp heads of the street network (surface layer), as last built.
#[derive(Resource, Default)]
pub(super) struct StreetLamps {
    pub lamps: Vec<Vec3>,
    /// [r46-estates] The lanterns on the lots, in [`by_place`]'s order
    /// ([`gather_lot_lamps`]).
    pub lots: Vec<Vec3>,
    /// Bumped whenever `lamps` or `lots` is rebuilt (the ground pools follow
    /// it).
    pub version: u64,
    /// Where the real lights end, metres from the eye: the ground pools
    /// fade in over this range. `None`: every lamp in view has a real
    /// light (or none is on), and the pools stay dark.
    pub reach: Option<(f32, f32)>,
    /// [r25-walled] The street kits' lamps (`nd_procgen::street::kit`): their
    /// colour, brightness and flicker by `lamp_key`; the rest are plain.
    pub tones: HashMap<(i32, i32), nd_procgen::street::kit::LampTone>,
    /// [r25-stories] The tops of the street kits' steam stacks
    /// (`street_steam.rs` puffs steam out of them).
    pub steam: Vec<Vec3>,
    /// [r46-boats] The lamps of the boats, where they are this frame.
    pub afloat: Vec<AfloatLamp>,
}

/// [r46-boats] A lamp on a boat: its color, and its light against a street's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AfloatLamp {
    pub at: Vec3,
    pub rgb: [f32; 3],
    pub k: f32,
}

impl StreetLamps {
    /// [r25-walled] A lamp's light: colour and brightness (1 plain), and
    /// whether it flickers.
    pub fn tone(&self, p: Vec3) -> ([f32; 3], f32, bool) {
        if let Some(l) = self.afloat.iter().find(|l| l.at == p) {
            return (l.rgb, l.k, false);
        }
        match self.tones.get(&nd_procgen::street::kit::lamp_key(p)) {
            Some(t) => (t.rgb, t.k, t.flicker),
            None if self.lots.binary_search_by(|l| by_place(l, &p)).is_ok() => (LAMP_RGB, LOT_LAMP, false),
            None => (LAMP_RGB, 1.0, false),
        }
    }
}

/// [r46-estates] The lamp posts drawn with a chunk of buildings, [r46-boats]
/// and the lanterns of the docks.
#[derive(Component)]
pub(super) struct LotLamps(pub Vec<Vec3>);

/// A lamp on a lot against a street's: on a post half as high it takes a
/// quarter of the light to be as bright underneath.
const LOT_LAMP: f32 = 0.28;
/// A lantern higher than this over the ground stands on a roof or a deck,
/// which its pool would not lie on, m.
const LOT_POST: f32 = 7.5;

fn by_place(a: &Vec3, b: &Vec3) -> std::cmp::Ordering {
    a.x.total_cmp(&b.x).then(a.z.total_cmp(&b.z)).then(a.y.total_cmp(&b.y))
}

/// Gather the lots' lamps again when a chunk with some was drawn or went.
pub(super) fn gather_lot_lamps(mut lamps: ResMut<StreetLamps>, all: Query<&LotLamps>, new: Query<(), Added<LotLamps>>, mut gone: RemovedComponents<LotLamps>) {
    if gone.read().count() == 0 && new.is_empty() {
        return;
    }
    let mut lots: Vec<Vec3> = all.iter().flat_map(|l| l.0.iter().copied()).collect();
    lots.sort_by(by_place);
    // (Most redraws leave them where they were.)
    if lots != lamps.lots {
        lamps.lots = lots;
        lamps.version += 1;
    }
}

/// [r25-walled] A flickering lamp's brightness now (0..1): mostly on, with
/// stutters and short dark spells, each lamp on its own beat.
pub(super) fn flicker(t: f32, p: Vec3) -> f32 {
    let ph = (p.x * 0.37 + p.z * 0.11).fract() * 17.0;
    let slow = ((t * 0.7 + ph).sin() * 0.5 + 0.5).powf(0.25);
    let fast = (t * 31.0 + ph * 3.0).sin() + (t * 47.0 + ph).sin();
    if slow < 0.55 { 0.05 } else if fast > 1.3 { 0.25 } else { 1.0 }
}

#[derive(Component)]
pub(super) struct LampLight;

/// Most real lights at once, by tier. [r45-raised] (Low had none: the glow
/// meant for lamps far away lay flat over the paving, the lawns and the cars
/// right in front of the camera.)
pub(super) fn lamp_pool(tier: Quality) -> usize {
    match tier {
        Quality::High => 40,
        Quality::Medium => 18,
        Quality::Low => 8,
    }
}
/// Farthest a lamp gets a real light, metres from the focus (the eye, for
/// the street lamps).
pub(super) const LAMP_REACH: f32 = 320.0;
/// Light of one lamp (lumens; the scene's sun is 11 klx by day, the moon
/// 650 lx, so a lamp has to be bright to show under it).
const LAMP_LUMENS: f32 = 2.6e6;
const LAMP_RANGE: f32 = 30.0;
/// Sodium-white.
const LAMP_RGB: [f32; 3] = [1.0, 0.72, 0.45];

/// The point the lamps gather round: the walker's eye, or the orbit
/// camera's target (what the player is looking at), pulled towards the eye
/// when it is low.
pub(super) fn lamp_focus(mode: CameraMode, eye: Vec3, cam: &OrbitCamera) -> Vec3 {
    match mode {
        CameraMode::Walk | CameraMode::Drive => eye,
        CameraMode::Orbit => {
            let low = 1.0 - smoothstep(30.0, 160.0, eye.y - cam.target.y);
            cam.target.lerp(eye, low * 0.5)
        }
    }
}

/// How much night it is for the lamps, 0..1.
pub(super) fn lamp_night(daylight: f32) -> f32 {
    1.0 - smoothstep(0.2, 0.6, daylight)
}

/// The `n` lamps nearest `focus` within reach, nearest first, with their
/// distance.
pub(super) fn nearest_lamps(lamps: &[Vec3], focus: Vec3, n: usize, out: &mut Vec<(f32, Vec3)>) {
    out.clear();
    if n == 0 {
        return;
    }
    out.extend(lamps.iter().map(|p| (p.distance(focus), *p)).filter(|(d, _)| *d < LAMP_REACH));
    if out.len() > n {
        out.select_nth_unstable_by(n - 1, |a, b| a.0.total_cmp(&b.0));
        out.truncate(n);
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
}

/// The `n` lamps nearest the eye among those `visible` (their light, not
/// just the lantern, in the view), within reach, nearest first, with their
/// distance. [w1-render] Picked round the orbit target instead, zoomed out
/// the lit lamps were a small ring in the middle of the view.
pub(super) fn lamps_in_view<'a>(lamps: impl IntoIterator<Item = &'a Vec3>, eye: Vec3, n: usize, visible: impl Fn(Vec3) -> bool, out: &mut Vec<(f32, Vec3)>) {
    out.clear();
    if n == 0 {
        return;
    }
    out.extend(lamps.into_iter().map(|p| (p.distance(eye), *p)).filter(|(d, p)| *d < LAMP_REACH && visible(*p)));
    if out.len() > n {
        out.select_nth_unstable_by(n - 1, |a, b| a.0.total_cmp(&b.0));
        out.truncate(n);
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_lamp_lights(
    mut commands: Commands,
    mut lamps: ResMut<StreetLamps>,
    look: Res<sky::SkyLook>,
    stats: Res<RenderStats>,
    lighting: Res<Lighting>,
    cams: Query<(&GlobalTransform, Option<&Frustum>), With<OrbitCamera>>,
    mut pool: Query<(&mut PointLight, &mut Transform, &mut Visibility), With<LampLight>>,
    mut near: Local<Vec<(f32, Vec3)>>,
    mut spawned: Local<usize>,
    time: Res<Time>,
) {
    let _t = crate::frame_stats::span("sync_lamp_lights");
    let want = lamp_pool(stats.graphics.tier);
    if *spawned < want {
        for _ in *spawned..want {
            commands.spawn((
                PointLight { color: Color::linear_rgb(LAMP_RGB[0], LAMP_RGB[1], LAMP_RGB[2]), intensity: 0.0, range: LAMP_RANGE, radius: nd_procgen::surface::LAMP_RADIUS, shadow_maps_enabled: false, ..default() },
                super::offstage(),
                Visibility::Hidden,
                NotShadowCaster,
                LampLight,
            ));
        }
        *spawned = want;
        return;
    }
    let night = lamp_night(look.daylight);
    let on = night > 0.01 && !lighting.heat;
    let Some((tf, frustum)) = cams.iter().next() else { return };
    if on {
        // A lamp counts as in view while its light could reach into it.
        let seen = |p: Vec3| frustum.is_none_or(|f| f.intersects_sphere(&Sphere { center: Vec3A::from(p), radius: LAMP_RANGE }, true));
        lamps_in_view(lamps.lamps.iter().chain(&lamps.lots).chain(lamps.afloat.iter().map(|l| &l.at)), tf.translation(), want, seen, &mut near);
    } else {
        near.clear();
    }
    // Fade the farthest of the pool out, so a lamp entering or leaving it
    // eases in rather than pops.
    let edge = near.last().map(|n| n.0).unwrap_or(0.0).max(30.0);
    // The ground pools take over where the real lights fade: from the
    // start of that fade when the pool is full, nowhere when every lamp in
    // view has its light.
    let reach = if !on {
        None
    } else if near.len() >= want {
        Some((edge * 0.75, edge * 1.001))
    } else {
        Some((LAMP_REACH * 0.9, LAMP_REACH))
    };
    if lamps.reach != reach {
        lamps.reach = reach;
    }
    let mut lit = near.iter();
    for (mut light, mut ltf, mut vis) in &mut pool {
        match lit.next() {
            Some((d, p)) => {
                let fade = 1.0 - smoothstep(edge * 0.75, edge * 1.001, *d) * if near.len() >= want { 1.0 } else { 0.0 };
                // [r25-walled] A kit lamp's own colour, brightness and flicker.
                let (rgb, tk, flick) = lamps.tone(*p);
                let tk = if flick { tk * flicker(time.elapsed_secs(), *p) } else { tk };
                let k = LAMP_LUMENS * night * fade.max(0.0) * tk;
                if (light.intensity - k).abs() > k * 0.01 + 1.0 {
                    light.intensity = k;
                }
                let c = Color::linear_rgb(rgb[0], rgb[1], rgb[2]);
                if light.color != c {
                    light.color = c;
                }
                if ltf.translation != *p {
                    ltf.translation = *p;
                }
                if *vis != Visibility::Inherited {
                    *vis = Visibility::Inherited;
                }
            }
            None => {
                if *vis != Visibility::Hidden {
                    *vis = Visibility::Hidden;
                }
            }
        }
    }
}

// ── lamp pools: every lamp's light on the ground, cheaply ────────────────────

pub(super) const POOL_SHADER: Handle<Shader> = uuid_handle!("3c5e8a1f-7b20-4d6e-9f13-a8c4b2e6d071");

/// The pool's colour (base colour times the vertex colour: lamp tint and
/// falloff), faded in by the distance from the eye where the real lights
/// stop, and added to what is behind it (alpha 0: `AlphaMode::Add`).
const POOL_SHADER_SRC: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
}

// x, y: the fade in, metres from the eye; z: strength.
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> pool_fade: vec4<f32>;
// x, y: the distance fog's start and end (the pools fade into it as the
// lit scene does; fog itself would add its colour, the pools being added).
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> pool_fog: vec4<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let pbr_input = pbr_input_from_standard_material(in, is_front);
    let d = distance(in.world_position.xyz, view.world_position);
    var k = pool_fade.z;
    if pool_fade.y > pool_fade.x {
        k = k * smoothstep(pool_fade.x, pool_fade.y, d);
    }
    if pool_fog.y > pool_fog.x {
        k = k * clamp((pool_fog.y - d) / (pool_fog.y - pool_fog.x), 0.0, 1.0);
    }
    var out: FragmentOutput;
    out.color = vec4(pbr_input.material.base_color.rgb * k, 0.0);
    return out;
}
"#;

/// The ground pools' material: an unlit additive disc.
pub(super) type PoolMaterial = ExtendedMaterial<StandardMaterial, LampPools>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct LampPools {
    /// x, y: the fade in (metres from the eye); z: strength (night).
    #[uniform(100)]
    pub fade: Vec4,
    /// x, y: the distance fog's linear start and end.
    #[uniform(101)]
    pub fog: Vec4,
}

impl MaterialExtension for LampPools {
    fn fragment_shader() -> ShaderRef {
        POOL_SHADER.into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

pub(super) fn add_pool_shader(mut shaders: ResMut<Assets<Shader>>) {
    let _ = shaders.insert(POOL_SHADER.id(), Shader::from_wgsl(POOL_SHADER_SRC, "nd_app/lamp_pools.wgsl"));
}

#[derive(Component)]
pub(super) struct LampPoolTag;

#[derive(Default)]
pub(super) struct PoolState {
    version: Option<u64>,
    material: Option<Handle<PoolMaterial>>,
    applied: Option<[i32; 5]>,
    /// [r44-ground] The patches as drawn: their mesh's number and entity.
    patches: HashMap<(i32, i32), (u64, Entity)>,
}

/// Radius of a lamp's pool on the ground, metres.
pub(super) const POOL_R: f32 = 10.0;
/// Side of the patches the pools are merged into (one mesh each, so the
/// patches out of view are culled).
const POOL_PATCH: f32 = 300.0;
/// The falloff from the middle out: (radius share, brightness).
const POOL_RINGS: [(f32, f32); 3] = [(0.3, 0.55), (0.62, 0.18), (1.0, 0.0)];
const POOL_SIDES: usize = 10;
/// Pool brightness at full night, against the lamp's tint. [r42-look] (B21)
/// Was 0.2: from the city view the streets were dim dots, not lit lines.
const POOL_STRENGTH: f32 = 0.42;
/// [r19-polish] (W1) How far under a lamp's head its pool looks for the
/// surface it stands on (a park or footpath lamp is 4 m tall), and the most
/// a pool's ring may rise or fall from it before it folds in.
const POST_PROBE: f32 = 4.2;
const POOL_STEP: f32 = 2.0;

/// The pools of `lamps`, each vertex set on the ground at `ground(p,
/// lantern)` (the surface under the lamp nearest its lantern: the deck of
/// a viaduct, the street under it) a little over the kerb top.
#[cfg(test)]
pub(super) fn pool_mesh(lamps: &[Vec3], ground: impl Fn(Vec2, f32) -> f32) -> MeshData {
    pool_mesh_toned(lamps, ground, |_| (LAMP_RGB, 1.0))
}

/// [r25-walled] [`pool_mesh`] with each lamp's own colour and brightness.
pub(super) fn pool_mesh_toned(lamps: &[Vec3], ground: impl Fn(Vec2, f32) -> f32, tone: impl Fn(Vec3) -> ([f32; 3], f32)) -> MeshData {
    let mut m = MeshData::default();
    let lift = nd_procgen::depth::KERB_H + 0.04;
    for l in lamps {
        let c = Vec2::new(l.x, l.z);
        // [r19-polish] (W1) The surface the lamp stands on: looked for just
        // under a low path lamp's head (4 m) rather than a street lamp's
        // (6.8 m), which on a raised footpath found the ground under the
        // deck, and the pool lit the ground beneath the walkway. Its rings
        // keep to that surface: a point over the deck's edge (the ground
        // far below, or a deck above) folds into the middle, so a raised
        // path's pool lies along its deck instead of spilling off it.
        let h0 = ground(c, l.y - POST_PROBE);
        let base = m.positions.len() as u32;
        let (rgb, tk) = tone(*l);
        let push = |p: Vec2, k: f32, m: &mut MeshData| {
            let h = ground(p, h0);
            let (p, h) = if (h - h0).abs() > POOL_STEP { (c, h0) } else { (p, h) };
            let k = k * tk;
            m.positions.push([p.x, h + lift, p.y]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.colors.push([rgb[0] * k, rgb[1] * k, rgb[2] * k, 1.0]);
            m.uvs.push([0.0, 0.0]);
        };
        push(c, 1.0, &mut m);
        for (r, k) in POOL_RINGS {
            for i in 0..POOL_SIDES {
                let a = i as f32 / POOL_SIDES as f32 * std::f32::consts::TAU;
                push(c + Vec2::new(a.cos(), a.sin()) * POOL_R * r, k, &mut m);
            }
        }
        let n = POOL_SIDES as u32;
        let ring = |r: u32, i: u32| base + 1 + r * n + i % n;
        for i in 0..n {
            // Wound to face up.
            m.indices.extend_from_slice(&[base, ring(0, i + 1), ring(0, i)]);
            for r in 0..(POOL_RINGS.len() as u32 - 1) {
                m.indices.extend_from_slice(&[ring(r, i), ring(r, i + 1), ring(r + 1, i + 1), ring(r, i), ring(r + 1, i + 1), ring(r + 1, i)]);
            }
        }
    }
    m
}

/// Rebuild the ground pools when the street lamps change, and fade them
/// with the night and the real lights' reach. Hidden by day, in heat
/// vision and underground.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_lamp_pools(
    mut commands: Commands,
    sim: Res<Sim>,
    lamps: Res<StreetLamps>,
    look: Res<sky::SkyLook>,
    lighting: Res<Lighting>,
    tools: Res<ToolState>,
    fogs: Query<&DistanceFog, With<OrbitCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PoolMaterial>>,
    mut pools: Query<&mut Visibility, With<LampPoolTag>>,
    mut state: Local<PoolState>,
) {
    let _t = crate::frame_stats::span("sync_lamp_pools");
    let material = state
        .material
        .get_or_insert_with(|| {
            materials.add(PoolMaterial {
                base: StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Add, fog_enabled: false, double_sided: true, cull_mode: None, ..default() },
                extension: LampPools { fade: Vec4::ZERO, fog: Vec4::ZERO },
            })
        })
        .clone();
    if state.version != Some(lamps.version) {
        state.version = Some(lamps.version);
        let w = &sim.world;
        let mut patches: HashMap<(i32, i32), Vec<Vec3>> = HashMap::new();
        // [r46-boats] (Under a pier's lantern is the water.)
        let on_ground = |l: &&Vec3| {
            let p = nd_sim::Vec2::new(l.x, l.z);
            !w.landscape.is_water(p) && l.y - w.surface_height_near(p, l.y - POST_PROBE) < LOT_POST
        };
        for l in lamps.lamps.iter().chain(lamps.lots.iter().filter(on_ground)) {
            patches.entry(((l.x / POOL_PATCH).floor() as i32, (l.z / POOL_PATCH).floor() as i32)).or_default().push(*l);
        }
        let mut keys: Vec<_> = patches.keys().copied().collect();
        keys.sort_unstable();
        let data = super::mesh_util::par_map(&keys, 4, |k| {
            pool_mesh_toned(&patches[k], |p, hint| w.surface_height_near(nd_sim::Vec2::new(p.x, p.y), hint), |l| {
                let (rgb, k, _) = lamps.tone(l);
                (rgb, k)
            })
        });
        // [r44-ground] A patch whose pools came out as they lie is left.
        let mut old = std::mem::take(&mut state.patches);
        for (k, data) in keys.into_iter().zip(data) {
            let made = data.fingerprint();
            let e = match old.remove(&k) {
                Some((was, e)) if was == made => e,
                gone => {
                    if let Some((_, e)) = gone {
                        commands.entity(e).despawn();
                    }
                    commands.spawn((Mesh3d(meshes.add(to_mesh(&data, false))), MeshMaterial3d(material.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, LampPoolTag)).id()
                }
            };
            state.patches.insert(k, (made, e));
        }
        for (_, e) in old.into_values() {
            commands.entity(e).despawn();
        }
        state.applied = None;
        return;
    }
    let night = lamp_night(look.daylight);
    let show = night > 0.01 && !lighting.heat && tools.depth != Depth::Underground && lamps.reach.is_some();
    let want = if show { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut pools {
        if *v != want {
            *v = want;
        }
    }
    if !show {
        return;
    }
    let (start, end) = lamps.reach.unwrap_or((0.0, 0.0));
    let (f0, f1) = fogs.iter().next().and_then(|f| super::clouds::fog_range(&f.falloff)).unwrap_or((0.0, 0.0));
    let key = [start.round() as i32, end.round() as i32, (night * 64.0).round() as i32, (f0 / 10.0).round() as i32, (f1 / 10.0).round() as i32];
    if state.applied == Some(key) {
        return;
    }
    state.applied = Some(key);
    if let Some(mut m) = materials.get_mut(&material) {
        m.extension.fade = Vec4::new(key[0] as f32, key[1] as f32, POOL_STRENGTH * key[2] as f32 / 64.0, 0.0);
        m.extension.fog = Vec4::new(key[3] as f32 * 10.0, key[4] as f32 * 10.0, 0.0, 0.0);
    }
}

// ── wet roads ───────────────────────────────────────────────────────────────

/// The street surfaces that get wet.
/// [r36-ground] And drives' pavers. [r45-crew] And the paint on them.
const WET_SURFACES: [Surface; 7] = [Surface::Asphalt, Surface::WornAsphalt, Surface::Paving, Surface::WornPaving, Surface::Tactile, Surface::Pavers, Surface::Paint];
/// Seconds (real) to soak through at full rain, and to dry.
const WET_UP_S: f32 = 12.0;
const DRY_S: f32 = 45.0;

/// How a surface looks at wetness `wet` (0..1): its base colour multiplier
/// and its roughness multiplier (the maps hold the absolute roughness).
pub(super) fn wet_look(wet: f32) -> (f32, f32) {
    let wet = wet.clamp(0.0, 1.0);
    (1.0 - 0.45 * wet, 1.0 - 0.78 * wet)
}

/// [r43-surf] How wet the ground lies under the sky, 0..1: soaking in the
/// rain, drying after it (the streets here, the sand in `coast_look`).
#[derive(Resource, Default)]
pub(super) struct GroundWet(pub f32);

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_wet_roads(sim: Res<Sim>, time: Res<Time>, lighting: Res<Lighting>, mats: Res<Materials>, mut materials: ResMut<Assets<StandardMaterial>>, mut ground: ResMut<GroundWet>, mut applied: Local<Option<i32>>) {
    let _t = crate::frame_stats::span("sync_wet_roads");
    let rain = super::climate::precip_shown(&sim.world, &lighting).filter(|(k, _)| *k == "rain").map(|(_, i)| i).unwrap_or(0.0);
    let dt = time.delta_secs().min(0.25);
    let wet = &mut ground.0;
    *wet = if rain > *wet { (*wet + dt / WET_UP_S).min(rain.max(0.35)) } else { (*wet - dt / DRY_S).max(rain) };
    // [show-weather] Weather hidden: the streets dry at once.
    if !lighting.show_weather {
        *wet = 0.0;
    }
    let key = (*wet * 48.0).round() as i32;
    if *applied == Some(key) {
        return;
    }
    *applied = Some(key);
    let (dark, rough) = wet_look(key as f32 / 48.0);
    for s in WET_SURFACES {
        if let Some(mut m) = materials.get_mut(&mats.surface(s)) {
            // [r36-ground] On the sets' brightness gain (this set 1.0 and
            // left the streets at two thirds of their tuned brightness).
            let k = dark * super::materials::ALBEDO_GAIN;
            m.base_color = Color::linear_rgb(k, k, k);
            m.perceptual_roughness = rough * s.roughness_scale();
            m.reflectance = super::materials::reflectance(s, key as f32 / 48.0);
            // [r36-ground] Puddles in the hollows as it gets wetter.
            m.parallax_mapping_method = bevy::pbr::ParallaxMappingMethod::Relief { max_steps: super::materials::with_wetness(super::materials::surface_code(s), key as f32 / 48.0) };
        }
    }
}

// ── fog by climate, weather and hour ────────────────────────────────────────

/// A climate's haze: its tint (relative; luminance is kept) and how far
/// one sees in clear weather against the temperate default.
pub(super) fn climate_haze(c: Climate) -> ([f32; 3], f32) {
    match c {
        Climate::Temperate => ([1.0, 1.0, 1.0], 1.0),
        Climate::Desert => ([1.18, 1.0, 0.78], 0.9),
        Climate::Tropical => ([0.92, 1.04, 0.98], 0.78),
        Climate::Arctic => ([0.9, 0.98, 1.14], 0.86),
        Climate::Volcanic => ([1.04, 1.0, 0.9], 0.72),
    }
}

fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The fog colour `update_daylight` chose, tinted for the climate (most by
/// day; the city's glow owns the night) and greyed under rain or snow.
pub(super) fn tint_fog(fog: [f32; 3], climate: Climate, daylight: f32, precip: f32) -> [f32; 3] {
    let (tint, _) = climate_haze(climate);
    let l = lum(fog);
    let tl = lum(tint).max(1e-4);
    let k = 0.25 + 0.75 * daylight;
    let mut out = [0.0; 3];
    for i in 0..3 {
        let tinted = fog[i] * (1.0 + (tint[i] / tl - 1.0) * k);
        // Rain and snow: towards a flat grey of the same brightness, a
        // little darker.
        out[i] = (tinted + (l - tinted) * 0.6 * precip) * (1.0 - 0.15 * precip * daylight);
    }
    out
}

/// How far the fog lets you see, against the clear default: climate,
/// rain or snow, and a humid night's mist.
pub(super) fn visibility(climate: Climate, daylight: f32, precip: f32) -> f32 {
    let (_, clear) = climate_haze(climate);
    let humid = matches!(climate, Climate::Tropical | Climate::Temperate) as u8 as f32;
    clear * (1.0 - 0.5 * precip) * (1.0 - 0.15 * humid * (1.0 - daylight))
}

/// The falloff for the camera mode, scaled by [`visibility`], with the
/// orbit camera `distance` metres from what it looks at. Walk view sees
/// less (the far ground is not drawn at street level).
pub(super) fn fog_falloff(mode: CameraMode, vis: f32, distance: f32) -> (f32, f32) {
    // [r43-light] Weather closes the view in faster than it dims it.
    let vis = vis.powf(1.5);
    match mode {
        CameraMode::Walk => (200.0 * vis, 3200.0 * vis),
        // [r5-drive] At a car's speed the street ahead needs more reach.
        CameraMode::Drive => (300.0 * vis, 3600.0 * vis),
        // The far end stays at the edge of what is drawn, a little nearer
        // in thick weather. [w1-render] Pulled back as the camera does:
        // the city under a camera zoomed far out sits 2-3 km away, and
        // with the fog fixed round the eye it was drowned in haze. Up
        // close the haze is as it was; zoomed right out it starts about
        // where the city does and is solid well past the map's edge.
        CameraMode::Orbit => {
            let out = smoothstep(250.0, 2500.0, distance);
            (900.0 * vis + 0.9 * distance * out, 7500.0 * vis + 1.1 * distance * out)
        }
    }
}

/// `(start, end)` kept solid before the edge of the far ground, `edge`
/// metres from the eye at its nearest: past it is only the sky dome.
pub(super) fn fog_short_of_edge((start, end): (f32, f32), edge: f32) -> (f32, f32) {
    let cut = end.min(edge.max(nd_sim::landscape::SIGHT));
    if cut < end {
        (start.min(cut - 600.0), cut)
    } else {
        (start, end)
    }
}

/// [r43-light] Heat vision's own reach, meters.
const HEAT_REACH: (f32, f32) = (200.0, nd_sim::landscape::SIGHT);

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_fog_reach(sim: Res<Sim>, look: Res<sky::SkyLook>, mode: Res<CameraMode>, lighting: Res<Lighting>, clouds: Res<super::clouds::CloudSky>, cams: Query<(&OrbitCamera, &GlobalTransform)>, mut fogs: Query<&mut DistanceFog, With<OrbitCamera>>) {
    let _t = crate::frame_stats::span("sync_fog_reach");
    if lighting.heat {
        // [r22-sky] The mist and the cloud shadows go in heat vision
        // (`CloudSky` has them off under heat). [r43-light] Its black falloff
        // is the instrument's, not the weather's: with a clear day's reach
        // the far water, lit by the sky, read as hot.
        for mut fog in &mut fogs {
            super::clouds::apply_fog(&mut fog, HEAT_REACH.0, HEAT_REACH.1, &clouds);
        }
        return;
    }
    let w = &sim.world;
    let precip = super::climate::precip_shown(w, &lighting).map(|(_, i)| i).unwrap_or(0.0);
    let vis = visibility(w.landscape.params.climate, look.daylight, precip);
    let Some((cam, tf)) = cams.iter().next() else { return };
    let eye = tf.translation();
    // [horizon] The opaque far ground's edge (the ridges and the sky dome's
    // fog-coloured horizon lie past it).
    let reach = *nd_procgen::horizon::GROUND_REACH.last().unwrap_or(&nd_sim::landscape::FAR_GROUND);
    let edge = (reach - eye.x.abs().max(eye.z.abs())).hypot(eye.y.max(0.0)) - 150.0;
    let (start, end) = fog_short_of_edge(fog_falloff(*mode, vis, cam.distance), edge);
    // [r22-sky] The reach, with the fog layer and the clouds' shadows
    // packed in (`clouds::encode_fog`).
    for mut fog in &mut fogs {
        let (start, end) = match super::clouds::fog_range(&fog.falloff) {
            Some((s, e)) if (s - start).abs() <= 1.0 && (e - end).abs() <= 1.0 => (s, e),
            _ => (start, end),
        };
        super::clouds::apply_fog(&mut fog, start, end, &clouds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_lamps_picks_the_closest_in_reach() {
        let lamps: Vec<Vec3> = (0..50).map(|i| Vec3::new(i as f32 * 10.0, 7.0, 0.0)).collect();
        let mut out = Vec::new();
        nearest_lamps(&lamps, Vec3::new(105.0, 1.7, 0.0), 4, &mut out);
        assert_eq!(out.len(), 4);
        let xs: Vec<f32> = out.iter().map(|(_, p)| p.x).collect();
        assert!(xs[0] == 100.0 || xs[0] == 110.0, "{xs:?}");
        assert!(out.windows(2).all(|w| w[0].0 <= w[1].0));
        assert!(xs.iter().all(|x| (80.0..=130.0).contains(x)));
        // Out of reach: none.
        nearest_lamps(&lamps, Vec3::new(5000.0, 0.0, 0.0), 4, &mut out);
        assert!(out.is_empty());
    }

    /// [r45-raised] On a street lit on both sides every 30 m the lamps for 40 m
    /// about have real light at every tier: at Low nothing but the far glow lit
    /// it, a flat patch over sidewalk, grass and cars.
    #[test]
    fn the_street_about_the_eye_is_really_lit_at_every_tier() {
        let lamps: Vec<Vec3> = (-20..20).map(|i| Vec3::new(i as f32 * 15.0, 7.0, if i % 2 == 0 { 8.0 } else { -8.0 })).collect();
        for tier in [Quality::Low, Quality::Medium, Quality::High] {
            let mut out = Vec::new();
            lamps_in_view(&lamps, Vec3::new(3.0, 1.7, 6.0), lamp_pool(tier), |_| true, &mut out);
            // (The ground's glow begins at three quarters of the way to the last.)
            assert!(out.last().is_some_and(|l| l.0 * 0.75 > 40.0), "{tier:?}: {out:?}");
        }
    }

    #[test]
    fn lamps_in_view_are_the_nearest_the_eye_and_seen() {
        let lamps: Vec<Vec3> = (0..50).map(|i| Vec3::new(i as f32 * 10.0, 7.0, 0.0)).collect();
        let mut out = Vec::new();
        // Only x >= 200 is in view: the nearest seen to an eye at 0.
        lamps_in_view(&lamps, Vec3::new(0.0, 50.0, 0.0), 3, |p| p.x >= 200.0, &mut out);
        let xs: Vec<f32> = out.iter().map(|(_, p)| p.x).collect();
        assert_eq!(xs, vec![200.0, 210.0, 220.0]);
        // Out of reach of the eye: none.
        lamps_in_view(&lamps, Vec3::new(0.0, 2000.0, 0.0), 3, |_| true, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn lamp_pools_lie_on_the_ground_and_face_up() {
        let lamps = [Vec3::new(0.0, 6.8, 0.0), Vec3::new(40.0, 10.8, 0.0)];
        // A slope: the pool follows it vertex by vertex.
        let m = pool_mesh(&lamps, |p, _| p.x * 0.1);
        let per = 1 + POOL_RINGS.len() * POOL_SIDES;
        assert_eq!(m.positions.len(), 2 * per);
        let lift = nd_procgen::depth::KERB_H + 0.04;
        for (i, p) in m.positions.iter().enumerate() {
            assert!((p[1] - (p[0] * 0.1 + lift)).abs() < 1e-4, "{p:?}");
            let c = if i < per { 0.0 } else { 40.0 };
            assert!(((p[0] - c).powi(2) + p[2].powi(2)).sqrt() <= POOL_R + 1e-3);
        }
        // Bright in the middle, black at the rim.
        assert!(m.colors[0][0] > 0.9 && m.colors[per - 1][0] == 0.0);
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            assert!((b - a).cross(c - a).y > 0.0, "a triangle faces down");
        }
    }

    /// [r19-polish] (W1) A 4 m lamp on a raised footpath's narrow deck:
    /// its pool lies on the deck, the rings that would fall to the ground
    /// beside it folded into the middle, none under the walkway.
    #[test]
    fn a_raised_path_lamps_pool_stays_on_its_deck() {
        let deck = 20.0;
        let lamps = [Vec3::new(0.0, deck + 3.8, 0.0)];
        // The deck runs along x, 4 m wide; beside it the ground is 20 m down.
        let m = pool_mesh(&lamps, |p, hint| if p.y.abs() <= 2.0 && (hint - deck).abs() < 6.0 { deck } else { 0.0 });
        let lift = nd_procgen::depth::KERB_H + 0.04;
        assert!(m.positions.iter().all(|p| (p[1] - (deck + lift)).abs() < 1e-4 && p[2].abs() <= 2.0 + 1e-4), "a pool point off the deck");
    }

    #[test]
    fn lamps_are_off_by_day_and_on_at_night() {
        assert_eq!(lamp_night(1.0), 0.0);
        assert_eq!(lamp_night(0.0), 1.0);
    }

    #[test]
    fn wet_roads_are_darker_and_glossier() {
        assert_eq!(wet_look(0.0), (1.0, 1.0));
        let (dark, rough) = wet_look(1.0);
        assert!(dark < 0.7 && rough < 0.3);
    }

    #[test]
    fn fog_closes_in_under_rain_and_keeps_its_brightness() {
        for c in Climate::ALL {
            assert!(visibility(c, 1.0, 1.0) < visibility(c, 1.0, 0.0));
            let fog = [0.5, 0.55, 0.6];
            let t = tint_fog(fog, c, 1.0, 0.0);
            assert!((lum(t) - lum(fog)).abs() < 0.06, "{c:?}: {t:?}");
        }
        assert_eq!(tint_fog([0.3, 0.3, 0.3], Climate::Temperate, 1.0, 0.0), [0.3, 0.3, 0.3]);
        let (s, e) = fog_falloff(CameraMode::Walk, 1.0, 0.0);
        assert!(s < e && e < fog_falloff(CameraMode::Orbit, 1.0, 100.0).1);
    }

    /// [r43-light] A clear day's haze: hardly there over the near city, a
    /// matter of the far hills past 2-3 km, and solid before the drawn ground
    /// ends. In fog and heavy rain it still closes in.
    #[test]
    fn a_clear_days_haze_is_for_the_far_hills() {
        let at = |vis: f32, orbit: f32, d: f32| {
            let (start, end) = fog_falloff(CameraMode::Orbit, vis, orbit);
            super::super::far::FogCurve { start, end, mist: 0.0, scale: 1.0 }.at(Vec3::ZERO, Vec3::X * d)
        };
        // ([r44-tidy] Fixed limits the old haze, from 500 m on, does not
        // meet: 1.5% at 1 km, 20% at 2.5 km.)
        assert!(at(1.0, 450.0, 1000.0) < 0.005, "{}", at(1.0, 450.0, 1000.0));
        assert!(at(1.0, 450.0, 2500.0) < 0.17 && at(1.0, 450.0, 2500.0) > 0.03, "{}", at(1.0, 450.0, 2500.0));
        assert!(at(1.0, 450.0, 7500.0) > 0.99);
        let vis = visibility(Climate::Temperate, 1.0, 1.0);
        assert!(at(vis, 450.0, 2500.0) > 0.8, "heavy rain: {}", at(vis, 450.0, 2500.0));
        for orbit in [450.0, 1300.0, 3000.0] {
            assert!(fog_falloff(CameraMode::Orbit, 1.0, orbit).1 < nd_procgen::horizon::GROUND_REACH.into_iter().fold(0.0, f32::max), "{orbit}");
        }
    }

    /// [w1-render] Zoomed far out, the fog starts past the city under the
    /// camera rather than in front of it; up close it is as it was.
    #[test]
    fn fog_draws_back_with_the_camera() {
        let sight = nd_sim::landscape::SIGHT;
        assert_eq!(fog_falloff(CameraMode::Orbit, 1.0, 120.0), (900.0, 7500.0));
        let (s, e) = fog_falloff(CameraMode::Orbit, 1.0, 2500.0);
        assert!(s >= 2500.0 && e > s + 2000.0, "{s} {e}");
        // Never past the far ground's edge.
        assert_eq!(fog_short_of_edge((2750.0, 5350.0), 3400.0), (2750.0, 3400.0));
        assert_eq!(fog_short_of_edge((2750.0, 5350.0), 1000.0), (sight - 600.0, sight));
        // It recedes steadily as the camera pulls back.
        let mut last = fog_falloff(CameraMode::Orbit, 0.6, 0.0);
        for d in (100..=2500).step_by(100) {
            let now = fog_falloff(CameraMode::Orbit, 0.6, d as f32);
            assert!(now.0 >= last.0 && now.1 >= last.1 && now.0 < now.1);
            last = now;
        }
    }
}
