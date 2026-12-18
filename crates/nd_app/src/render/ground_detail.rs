//! [r36-ground] The near ground detail (`nd_procgen::ground_detail`): grass
//! clumps, flowers, leaf litter, kerb weeds and garden clutter, built only
//! near the camera.
//!
//! Whatever draws ground keeps its detail sites on a holder entity
//! ([`GroundSites`], spawned with the drawing's own entities so it goes with
//! them): a building chunk's layer (`chunk_jobs::spawn_layer`), a park, the
//! vacant lots, the streets (in 64 m cells). Each frame [`sync_ground_detail`]
//! starts building, on the async pool, the holders whose sites came within
//! the tier's reach of the eye (nearest first, a few at a time), spawns each
//! finished mesh as the holder's child and drops it again once the eye is
//! well away. Nothing is kept for the rest of the city but its sites.
//!
//! One material for all of it ([`DetailMaterial`]): vertex colours, no
//! shadows cast (blades a centimetre wide), and a vertex shader that sways
//! every plant in the wind (the sim's wind direction and strength) and sinks
//! it into the ground over the last stretch of the reach, so the detail
//! fades out instead of popping. The clock and the eye come from Bevy's own
//! view and globals bindings; the material's uniform (wind and reach) is
//! written only when they change, so its bind group is not rebuilt every
//! frame.

use super::*;
use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};
use bevy::tasks::{block_on, Task};
use nd_procgen::ground_detail::{self as gd, Sites};
use std::sync::Arc;

/// The detail's material: the standard one with the sway vertex shader.
pub(super) type DetailMaterial = ExtendedMaterial<StandardMaterial, Sway>;

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub(super) struct SwayParams {
    /// x, y: the wind's direction in plan (world x, z); z: its strength
    /// (0..1); w: the reach (metres) the plants sink into the ground towards.
    pub wind: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub(super) struct Sway {
    #[uniform(100)]
    pub params: SwayParams,
}

impl MaterialExtension for Sway {
    fn vertex_shader() -> ShaderRef {
        SWAY_SHADER.into()
    }
    // The depth prepass moves the blades as the main pass does (else TAA
    // and the ambient occlusion would see them still).
    fn prepass_vertex_shader() -> ShaderRef {
        SWAY_PREPASS_SHADER.into()
    }
    fn enable_shadows() -> bool {
        false
    }
}

const SWAY_SHADER: Handle<Shader> = uuid_handle!("8c3e51a2-7d14-4f0b-9b26-e1a5c0d47f83");
const SWAY_PREPASS_SHADER: Handle<Shader> = uuid_handle!("2f9d0b6e-53c1-4a87-8e42-b7c61d9a05e4");

const MAIN_HEADER: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput},
    mesh_view_bindings::{view, globals},
    view_transformations::position_world_to_clip,
}
fn sway_time() -> f32 {
    return globals.time;
}
"#;

// The prepass view layout has Bevy's globals at binding 1 (the main pass at
// 11), and no WGSL module of Bevy's declares it there.
const PREPASS_HEADER: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    prepass_io::{Vertex, VertexOutput},
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
}
#import bevy_render::globals::Globals
@group(0) @binding(1) var<uniform> prepass_globals: Globals;
fn sway_time() -> f32 {
    return prepass_globals.time;
}
"#;

/// The sway: `hp` is the vertex's height over its plant's root and the
/// plant's phase (the second UV set); a root (height 0) stays put.
pub(super) const SWAY_FN: &str = r#"
struct SwayParams {
    wind: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> sway: SwayParams;

fn swayed(p: vec3<f32>, hp: vec2<f32>) -> vec3<f32> {
    let h = hp.x;
    if h <= 0.0 {
        return p;
    }
    let t = sway_time();
    let ph = hp.y * 6.2831853;
    // Gusts roll across the ground; each plant flutters on its own.
    let gust = 0.55 + 0.45 * sin(t * 0.63 - dot(p.xz, sway.wind.xy) * 0.09);
    let flutter = sin(t * 2.1 + ph + dot(p.xz, vec2(0.37, 0.29))) * 0.35 + sin(t * 3.7 + ph * 1.7) * 0.15;
    let s = sway.wind.z * (gust + flutter);
    // Bent over by the square of the height: the tip of a 30 cm clump
    // moves ~8 cm in a gale, a lawn's 8 cm tuft half a centimetre.
    let bend = h * h * 0.9;
    var q = p + vec3(sway.wind.x, 0.0, sway.wind.y) * s * bend;
    // Towards the edge of the reach the plants sink into the ground.
    let d = distance(p, view.world_position);
    q.y -= h * smoothstep(sway.wind.w * 0.55, sway.wind.w * 0.95, d);
    return q;
}
"#;

const MAIN_VS: &str = r#"
@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    var pos = vertex.position;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
#ifdef VERTEX_NORMALS
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
#endif
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(pos, 1.0));
#ifdef VERTEX_UVS_B
    out.world_position = vec4(swayed(out.world_position.xyz, vertex.uv_b), 1.0);
#endif
    out.position = position_world_to_clip(out.world_position.xyz);
#ifdef VERTEX_UVS_A
    out.uv = vertex.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = vertex.uv_b;
#endif
#ifdef VERTEX_TANGENTS
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex.instance_index);
#endif
#ifdef VERTEX_COLORS
    out.color = vertex.color;
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = vertex.instance_index;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex.instance_index, world_from_local[3]);
#endif
    return out;
}
"#;

const PREPASS_VS: &str = r#"
@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    var pos = vertex.position;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(pos, 1.0));
#ifdef VERTEX_UVS_B
    out.world_position = vec4(swayed(out.world_position.xyz, vertex.uv_b), 1.0);
#endif
    out.position = position_world_to_clip(out.world_position.xyz);
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
#endif
#ifdef VERTEX_UVS_A
    out.uv = vertex.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = vertex.uv_b;
#endif
#ifdef NORMAL_PREPASS_OR_DEFERRED_PREPASS
#ifdef VERTEX_NORMALS
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
#endif
#ifdef VERTEX_TANGENTS
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex.instance_index);
#endif
#endif
#ifdef VERTEX_COLORS
    out.color = vertex.color;
#endif
#ifdef MOTION_VECTOR_PREPASS
    let prev_model = mesh_functions::get_previous_world_from_local(vertex.instance_index);
    out.previous_world_position = mesh_functions::mesh_position_local_to_world(prev_model, vec4<f32>(pos, 1.0));
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = vertex.instance_index;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex.instance_index, world_from_local[3]);
#endif
    return out;
}
"#;

pub(super) fn add_shaders(mut shaders: ResMut<Assets<Shader>>) {
    let _ = shaders.insert(SWAY_SHADER.id(), Shader::from_wgsl(format!("{MAIN_HEADER}{SWAY_FN}{MAIN_VS}"), "nd_app/ground_detail.wgsl"));
    let _ = shaders.insert(SWAY_PREPASS_SHADER.id(), Shader::from_wgsl(format!("{PREPASS_HEADER}{SWAY_FN}{PREPASS_VS}"), "nd_app/ground_detail_prepass.wgsl"));
}

/// The one detail material.
#[derive(Resource)]
pub(super) struct DetailMat(pub Handle<DetailMaterial>);

pub(super) fn setup(mut commands: Commands, mut mats: ResMut<Assets<DetailMaterial>>) {
    let base = StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.82, reflectance: 0.3, cull_mode: None, double_sided: false, ..default() };
    commands.insert_resource(DetailMat(mats.add(DetailMaterial { base, extension: Sway::default() })));
}

/// A drawing's ground detail sites, and the detail built from them (a child
/// entity) or being built.
#[derive(Component)]
pub(super) struct GroundSites {
    sites: Arc<Sites>,
    built: Option<Entity>,
    job: Option<Task<Mesh>>,
}

/// A holder's built detail.
#[derive(Component)]
pub(super) struct GroundDetailTag(usize);

/// Spawn a holder for `sites` (None when there are none), tagged like the
/// drawing it belongs to so it goes with it.
pub(super) fn spawn_sites(commands: &mut Commands, sites: Sites, tag: impl Bundle) -> Option<Entity> {
    if sites.is_empty() {
        return None;
    }
    Some(commands.spawn((Transform::IDENTITY, Visibility::Inherited, GroundSites { sites: Arc::new(sites), built: None, job: None }, tag)).id())
}

/// Metres from the eye the detail is built within, by quality tier, and
/// how dense it is drawn there.
pub(super) fn reach(tier: look::Quality) -> (f32, f32) {
    match tier {
        look::Quality::Low => (70.0, 0.5),
        look::Quality::Medium => (110.0, 0.75),
        look::Quality::High => (150.0, 1.0),
    }
}

/// Detail builds out at once, and started a frame.
const MAX_JOBS: usize = 4;
const STARTS_PER_FRAME: usize = 2;
/// Dropped once the eye is this much further than the reach.
const DROP: f32 = 1.3;
/// Not built at all with the eye this high (the band could not show it).
const MAX_EYE: f32 = 260.0;

/// The detail as a mesh: positions, up-leaning normals, colours and the
/// sway pair (second UV set); no tangents (no textures).
pub(super) fn detail_mesh(m: &MeshData) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normals.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, m.colors.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uvs.clone())
        .with_inserted_indices(Indices::U32(m.indices.clone()));
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, m.aux_full());
    super::mesh_util::non_empty(mesh)
}

#[derive(Default)]
pub(super) struct DetailState {
    /// What the built detail was made for: the tier, the climate and the
    /// Nature detail setting.
    key: Option<(look::Quality, nd_sim::Climate, NatureDetail)>,
    pub(super) built: usize,
    /// Each built detail and its holder (the detail goes when the holder
    /// does: a chunk redrawn, a park rebuilt).
    pairs: Vec<(Entity, Entity)>,
}

/// Build the holders near the eye, drop the ones it left; keep the sway
/// uniform (wind and reach) current, written only when it changes.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_ground_detail(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    mut stats: ResMut<RenderStats>,
    lighting: Res<Lighting>,
    overlays: Res<Overlays>,
    tools: Option<Res<crate::tools::ToolState>>,
    mat: Option<Res<DetailMat>>,
    mut mats: ResMut<Assets<DetailMaterial>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut holders: Query<(Entity, &mut GroundSites, &mut Visibility)>,
    mut details: Query<(&GroundDetailTag, &mut Visibility), Without<GroundSites>>,
    mut st: Local<DetailState>,
) {
    let _t = crate::frame_stats::span("sync_ground_detail");
    let Some(mat) = mat else { return };
    let Some(eye) = cams.iter().filter(|(c, _)| c.is_active).map(|(_, g)| g.translation()).next() else { return };
    let tier = stats.graphics.tier;
    // [r36-ground] The Settings' Nature detail rules it too: Off draws none
    // (and gives its cost as a number: the frame with and without), Low half
    // as dense.
    let nature = lighting.nature;
    let (far, density) = reach(tier);
    let density = if nature == NatureDetail::Low { density * 0.5 } else { density };
    let climate = sim.world.landscape.params.climate;
    let w = &sim.world;
    {
        // Steps of about a degree and a hundredth of strength: the wind
        // turns slowly, so the material changes now and then, not each frame.
        let dir = nd_sim::weather::wind_dir(w.clock.tick);
        let strength = 0.12 + 0.88 * w.weather.wind.clamp(0.0, 1.0);
        let q = |v: f32, k: f32| (v * k).round() / k;
        let want = SwayParams { wind: Vec4::new(q(dir.x, 64.0), q(dir.y, 64.0), q(strength, 100.0), far) };
        if mats.get(&mat.0).is_some_and(|m| m.extension.params != want) {
            if let Some(mut m) = mats.get_mut(&mat.0) {
                m.extension.params = want;
            }
        }
    }
    // A new tier or climate: everything is built again.
    let key = (tier, climate, nature);
    let fresh = st.key != Some(key);
    st.key = Some(key);
    let view_ok = super::swap::View::wanted(&overlays, &lighting, tools.as_deref().and_then(super::swap::Ghost::wanted)) == super::swap::View::Normal && !overlays.map && !tools.as_deref().is_some_and(|t| t.depth == crate::tools::Depth::Underground);
    let high = eye.y - w.surface_height(SVec2::new(eye.x, eye.z)) > MAX_EYE || nature == NatureDetail::Off;
    let look = gd::Look { climate, density };
    // Detail whose holder is gone goes too; hidden with its holder's view.
    st.pairs.retain(|&(h, c)| {
        let alive = holders.contains(h);
        if !alive {
            commands.entity(c).try_despawn();
        }
        alive
    });
    for (_, mut v) in &mut details {
        v.set_if_neq(if view_ok { Visibility::Inherited } else { Visibility::Hidden });
    }
    let mut want: Vec<(f32, Entity)> = Vec::new();
    let mut jobs = 0;
    let tris: usize = details.iter().map(|t| t.0 .0).sum();
    stats.ground_detail = [holders.iter().len(), details.iter().len(), tris, 0];
    for (e, mut h, mut vis) in &mut holders {
        vis.set_if_neq(if view_ok { Visibility::Inherited } else { Visibility::Hidden });
        let d = {
            let (lo, hi) = (h.sites.lo, h.sites.hi);
            (eye.clamp(lo, hi) - eye).length()
        };
        let drop = fresh || high || d > far * DROP;
        if drop {
            h.job = None;
            if let Some(c) = h.built.take() {
                commands.entity(c).try_despawn();
                st.built = st.built.saturating_sub(1);
                st.pairs.retain(|p| p.1 != c);
            }
            if fresh && !high && d < far {
                want.push((d, e));
            }
            continue;
        }
        // A finished build: its mesh, under the holder.
        if h.job.as_ref().is_some_and(|j| j.is_finished()) {
            let mesh = block_on(h.job.take().expect("a job"));
            let tris = mesh.indices().map_or(0, |i| i.len() / 3);
            // Not a child of the holder, and no VisibilityRange: either hid
            // it (the holder carries no mesh bounds); the vertex shader
            // sinks it towards the reach, and it is dropped past it.
            let child = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.0.clone()), Transform::IDENTITY, NotShadowCaster, GroundDetailTag(tris))).id();
            st.pairs.push((e, child));
            h.built = Some(child);
            st.built += 1;
        }
        if h.job.is_some() {
            jobs += 1;
        } else if h.built.is_none() && d < far {
            want.push((d, e));
        }
    }
    stats.ground_detail[3] = jobs;
    if !view_ok || want.is_empty() {
        return;
    }
    want.sort_by(|a, b| a.0.total_cmp(&b.0));
    let pool = super::first_build::pool();
    for (_, e) in want.into_iter().take(STARTS_PER_FRAME.min(MAX_JOBS.saturating_sub(jobs))) {
        if let Ok((_, mut h, _)) = holders.get_mut(e) {
            let sites = h.sites.clone();
            h.job = Some(pool.spawn(async move { detail_mesh(&gd::generate(&sites, look)) }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sway WGSL parses and validates (with a vertex entry calling it).
    #[test]
    fn the_sway_shader_validates() {
        let src = format!(
            "{}
struct View {{ world_position: vec3<f32>, }}
@group(0) @binding(0) var<uniform> view: View;
fn sway_time() -> f32 {{ return 1.0; }}
@vertex fn main(@location(0) p: vec3<f32>, @location(1) hp: vec2<f32>) -> @builtin(position) vec4<f32> {{
    return vec4(swayed(p, hp), 1.0);
}}",
            SWAY_FN.replace("#{MATERIAL_BIND_GROUP}", "2")
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
    }

    /// The tiers' reach and density step down; the detail mesh keeps one
    /// sway pair per vertex.
    #[test]
    fn tiers_step_down_and_the_mesh_carries_the_sway() {
        let (l, h) = (reach(look::Quality::Low), reach(look::Quality::High));
        assert!(l.0 < h.0 && l.1 < h.1);
        let mut g = Geometry::default();
        g.part(Surface::Lawn).ground_polygon(&[SVec2::new(0.0, 0.0), SVec2::new(8.0, 0.0), SVec2::new(8.0, 8.0), SVec2::new(0.0, 8.0)], 0.0, [0.2, 0.3, 0.15, 1.0]);
        let mut s = Sites::default();
        gd::collect(&g, gd::Owner { land_use: None, wear: 0.5, seed: 1 }, &mut s);
        let m = gd::generate(&s, gd::Look { climate: nd_sim::Climate::Temperate, density: 1.0 });
        let mesh = detail_mesh(&m);
        assert_eq!(mesh.attribute(Mesh::ATTRIBUTE_UV_1).map(|a| a.len()), Some(m.positions.len()));
    }
}
