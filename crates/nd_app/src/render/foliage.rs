//! [r36-trees] The foliage material: what every leaf card and every bark
//! limb is drawn with (`Surface::Leaves`, `Surface::Bark`).
//!
//! A `StandardMaterial` (the foliage atlas or the bark set; alpha-tested
//! leaves, both faces drawn, light let through from behind: diffuse
//! transmission, so a sunlit crown glows when seen against the sun) with a
//! small extension that
//!
//! - **sways** each vertex in the wind (vertex shader, main and prepass
//!   alike, with the motion of the frame before for TAA): the whole plant
//!   bends with the wind's strength and direction (the sim's
//!   `weather::wind_dir`, `Weather::wind_ms`), in gusts that travel across
//!   the land, the leaves flutter on top. How far a vertex may move is its
//!   colour's alpha (`nd_procgen::trees::sway`), whose plant it belongs to
//!   its second UV set (the plant's place: world x, z for a merged mesh, the
//!   model's own (0, 0) for an instanced tree);
//! - **tints** an instanced tree by its `MeshTag` (the leaf colour of that
//!   tree over the model's white), and turns deciduous leaves autumnal as
//!   the weather cools (`weathering::green_in`, the rule the ground's grass
//!   follows: the game has no calendar), each tree at its own pace;
//! - **dissolves** the forest's detail cards into its base past
//!   [`FADE_AT`]: every fragment of a tree's detail tests the distance from
//!   the main camera to the tree against a dither, so the hand-over is a
//!   smooth dissolve, not a pop (`Lod`); a tree's detail wholly past it is
//!   collapsed in the vertex shader (costs no fragments);
//! - **cuts** what stands between the chase camera and its subject, as the
//!   other scenery materials do (`cutaway`).
//!
//! Every spawner keeps spawning the surface's `StandardMaterial`
//! (`Materials::surface`): [`adopt`] puts this material on them in the same
//! frame, so no spawner needs to know about it.

use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};

use super::cutaway::{cut_wgsl, CutParams};
use super::{Materials, Sim};
use nd_procgen::Surface;

/// The material.
pub(super) type FoliageMaterial = ExtendedMaterial<StandardMaterial, Foliage>;

/// What the shaders take each frame.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub(super) struct FoliageParams {
    /// xy: the way the wind blows (world x, z), z: its strength (about 0.4
    /// on an ordinary day, 1.5 in a gale), w: 1 for leaves (flutter, autumn,
    /// tint), 0 for bark.
    pub wind: Vec4,
    /// xyz: the main camera's eye (y its height over the ground it looks
    /// at); w: the level of detail this material draws: 0 every plant
    /// whole, 1 the near side of the crossfade (the forest's detail cards).
    pub eye: Vec4,
    /// x: the crossfade's distance, y: its half-width (metres), z: how
    /// autumnal the deciduous leaves are (0..1), w: unused.
    pub lod: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct Foliage {
    #[uniform(100)]
    pub cut: CutParams,
    #[uniform(101)]
    pub params: FoliageParams,
}

pub(super) const FOLIAGE_SHADER: Handle<Shader> = uuid_handle!("4f9a2c61-7d3e-4b08-9c15-e2a7b6d40f93");
pub(super) const FOLIAGE_PREPASS_SHADER: Handle<Shader> = uuid_handle!("a83e5d17-c92b-46f0-8d4a-17f6c0e9b25d");

impl MaterialExtension for Foliage {
    fn vertex_shader() -> ShaderRef {
        FOLIAGE_SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        FOLIAGE_SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        FOLIAGE_PREPASS_SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        FOLIAGE_PREPASS_SHADER.into()
    }
}

/// The level of detail a foliage material draws (`FoliageParams::eye.w`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Lod {
    /// Every plant whole: the chunks', parks' and lots' trees, and the
    /// forest's base (its trunks, cores and big inner cards).
    Whole = 0,
    /// The near side of the crossfade: the forest's detail cards, which
    /// dissolve into the base past `FADE_AT`.
    Near = 1,
}

/// [r36-trees] Where the forest's detail cards dissolve into its base
/// (ground metres from the camera, the camera's height over the ground
/// counting 0.8), and over how many metres either side.
pub(super) const FADE_AT: f32 = 150.0;
pub(super) const FADE_HALF: f32 = 18.0;

/// The foliage materials: leaves and bark at each level of detail, and
/// the standard materials they stand in for.
#[derive(Resource)]
pub(super) struct FoliageMats {
    pub leaves: [Handle<FoliageMaterial>; 2],
    pub bark: [Handle<FoliageMaterial>; 2],
    std_leaves: AssetId<StandardMaterial>,
    std_bark: AssetId<StandardMaterial>,
}

/// [r36-trees] The look of the leaves' and bark's standard materials (the
/// ones every spawner hands out, and the foliage material's base): leaves
/// alpha-tested at half coverage, both faces drawn with the same normal
/// (the cards' normals are bent out of the crown: a flipped one would face
/// into it), light let through, a soft sheen; bark rough.
pub(super) fn tune(s: Surface, m: &mut StandardMaterial) {
    match s {
        Surface::Leaves => {
            m.alpha_mode = AlphaMode::Mask(0.5);
            m.cull_mode = None;
            m.double_sided = false;
            m.diffuse_transmission = 0.42;
            m.thickness = 0.25;
            m.perceptual_roughness = 0.62;
            m.reflectance = 0.35;
        }
        Surface::Bark => {
            m.perceptual_roughness = 0.95;
            m.reflectance = 0.3;
        }
        _ => {}
    }
}

pub(super) fn setup(mut commands: Commands, mats: Res<Materials>, std_mats: Res<Assets<StandardMaterial>>, mut fol: ResMut<Assets<FoliageMaterial>>) {
    let make = |s: Surface, lod: Lod, fol: &mut Assets<FoliageMaterial>| {
        let base = std_mats.get(&mats.surface(s)).cloned().unwrap_or_default();
        let leafy = if s == Surface::Leaves { 1.0 } else { 0.0 };
        fol.add(FoliageMaterial { base, extension: Foliage { cut: CutParams::default(), params: FoliageParams { wind: Vec4::new(1.0, 0.0, 0.4, leafy), eye: Vec4::new(0.0, 100.0, 0.0, lod as u32 as f32), lod: Vec4::new(FADE_AT, FADE_HALF, 0.0, 0.0) } } })
    };
    let lods = [Lod::Whole, Lod::Near];
    let leaves = lods.map(|l| make(Surface::Leaves, l, &mut fol));
    let bark = lods.map(|l| make(Surface::Bark, l, &mut fol));
    commands.insert_resource(FoliageMats { leaves, bark, std_leaves: mats.surface(Surface::Leaves).id(), std_bark: mats.surface(Surface::Bark).id() });
}

/// Put the foliage material on every new mesh that was given the leaves'
/// or the bark's standard material (in the frame it appears: nothing
/// changes material type after).
pub(super) fn adopt(mut commands: Commands, fm: Option<Res<FoliageMats>>, new: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<MeshMaterial3d<StandardMaterial>>>) {
    let Some(fm) = fm else { return };
    for (e, m) in &new {
        let id = m.0.id();
        let h = if id == fm.std_leaves {
            fm.leaves[0].clone()
        } else if id == fm.std_bark {
            fm.bark[0].clone()
        } else {
            continue;
        };
        commands.entity(e).try_remove::<MeshMaterial3d<StandardMaterial>>().try_insert(MeshMaterial3d(h));
    }
}

/// [r36-trees] The wind's strength the shader takes from the wind over open
/// ground (m/s): about 0.4 on an ordinary breezy day (4 m/s), 1.5 at the
/// gale's 20 m/s, nothing in a calm.
pub(super) fn wind_strength(ms: f32) -> f32 {
    (ms / 11.0).clamp(0.0, 1.6)
}

/// [r36-trees] How autumnal the deciduous leaves are at an air temperature:
/// none while the grass is fully green (`weathering::green_in`, from 8 °C),
/// all of them turned at -4 °C and below.
pub(super) fn autumn(temp_c: f32) -> f32 {
    ((1.0 - super::weathering::green_in(temp_c)) / 0.67).clamp(0.0, 1.0)
}

/// Each frame: the wind, the eye, the season, the cut.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_foliage(
    sim: Res<Sim>,
    fm: Option<Res<FoliageMats>>,
    cut: Option<Res<crate::camera::CameraCut>>,
    lighting: Res<super::Lighting>,
    overlays: Res<super::Overlays>,
    tools: Option<Res<crate::tools::ToolState>>,
    camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut fol: ResMut<Assets<FoliageMaterial>>,
) {
    let _t = crate::frame_stats::span("sync_foliage");
    let Some(fm) = fm else { return };
    let w = &sim.world;
    let dir = super::haze::wind_dir(w.clock.tick);
    let strength = wind_strength(w.weather.wind_ms());
    let season = autumn(w.weather.temp_c);
    // The eye's height over the ground under it (as `forest_lod`'s).
    let eye = camera.iter().next().map(|t| {
        let p = t.translation();
        Vec3::new(p.x, (p.y - w.ground_height(super::SVec2::new(p.x, p.z))).max(0.0), p.z)
    });
    let normal = super::swap::View::wanted(&overlays, &lighting, tools.as_deref().and_then(super::swap::Ghost::wanted)) == super::swap::View::Normal;
    let c = cut.map(|c| c.0).filter(|c| c.on && normal).unwrap_or_default();
    let cut = CutParams::of(&c);
    for (leafy, set) in [(1.0, &fm.leaves), (0.0, &fm.bark)] {
        for h in set.iter() {
            let Some(m) = fol.get(h) else { continue };
            let p = m.extension.params;
            let want = FoliageParams {
                wind: Vec4::new(dir.x, dir.y, strength, leafy),
                eye: eye.map_or(p.eye, |e| e.extend(p.eye.w)),
                lod: Vec4::new(FADE_AT, FADE_HALF, season, 0.0),
            };
            if want != p || m.extension.cut != cut {
                if let Some(mut m) = fol.get_mut(h) {
                    m.extension.params = want;
                    m.extension.cut = cut;
                }
            }
        }
    }
}

/// [r36-trees] The leaf colour an instanced tree is tinted by (its leaves'
/// colour over the model's white), packed for its `MeshTag`: 8 bits a
/// channel of the colour x 128 (so up to 2), and 1 in the top byte so a
/// tagged tree is never 0 (an untagged mesh's tag: no tint).
pub(super) fn tint_tag(c: [f32; 3]) -> u32 {
    let q = |v: f32| ((v * 128.0).round().clamp(0.0, 255.0)) as u32;
    1 << 24 | q(c[2]) << 16 | q(c[1]) << 8 | q(c[0])
}

/// The WGSL both passes share: the parameters, the wind, the plant, the
/// crossfade.
fn common_wgsl() -> String {
    format!(
        "{cut}{own}",
        cut = cut_wgsl(100),
        own = r#"
struct FoliageParams {
    wind: vec4<f32>,
    eye: vec4<f32>,
    lod: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> foliage: FoliageParams;

fn f_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

// The plant a vertex belongs to (world x, z): its second UV set through
// the model (world for a merged mesh, (0, 0) for an instanced one).
fn plant_of(world_from_local: mat4x4<f32>, uv_b: vec2<f32>) -> vec2<f32> {
    return (world_from_local * vec4<f32>(uv_b.x, 0.0, uv_b.y, 1.0)).xz;
}

// How far the wind moves a vertex at time t: the plant bends with the
// wind in gusts that travel over the land, the leaves flutter.
fn wind_at(normal: vec3<f32>, sway: f32, plant: vec2<f32>, scale: f32, local: vec3<f32>, t: f32) -> vec3<f32> {
    let dir = foliage.wind.xy;
    let s = foliage.wind.z;
    let ph = f_hash(floor(plant * 4.0)) * 6.2832;
    let gust = 0.55 + 0.45 * sin(t * 0.6 - dot(plant, dir) * 0.035 + ph * 0.3);
    let bend = sway * scale * s * (0.55 * gust + 0.22 * sin(t * 1.7 + ph) + 0.1 * sin(t * 3.1 + ph * 2.3));
    var d = vec3<f32>(dir.x, 0.0, dir.y) * bend;
    if foliage.wind.w > 0.5 {
        let f = sin(t * 7.3 + dot(local, vec3<f32>(2.1, 1.7, 2.9)) + ph * 3.0);
        d = d + normal * (0.04 * s * min(sway * 6.0, 1.0) * f);
    }
    return d;
}

// The crossfade: 0 on the near side, 1 past it.
fn lod_fade(plant: vec2<f32>) -> f32 {
    let g = distance(plant, foliage.eye.xz);
    let d = sqrt(g * g + (foliage.eye.y * 0.8) * (foliage.eye.y * 0.8));
    return smoothstep(foliage.lod.x - foliage.lod.y, foliage.lod.x + foliage.lod.y, d);
}

// Whether a whole plant's detail is past the crossfade (collapsed in the
// vertex shader: it costs no fragments).
fn lod_gone(plant: vec2<f32>) -> bool {
    return foliage.eye.w > 0.5 && lod_fade(plant) >= 1.0;
}

// Whether this fragment of the detail is dropped: a dither against the
// crossfade, so the detail dissolves into the base over its width. The
// noise moves every frame (`frame`), so TAA blends the dissolve instead of
// showing a fixed screen-door pattern.
fn lod_drop(plant: vec2<f32>, frag: vec2<f32>, frame: u32) -> bool {
    if foliage.eye.w < 0.5 {
        return false;
    }
    let f = floor(frag) + vec2<f32>(5.588238, 5.588238) * f32(frame % 64u);
    let n = fract(52.9829189 * fract(dot(f, vec2<f32>(0.06711056, 0.00583715))));
    return n < lod_fade(plant);
}

// An instanced tree's tint (its mesh tag), the autumn, on a leaf colour.
fn leaf_colour(c: vec3<f32>, tag: u32, uv: vec2<f32>, plant: vec2<f32>) -> vec3<f32> {
    var col = c;
    if tag != 0u {
        col = col * vec3<f32>(f32(tag & 255u), f32((tag >> 8u) & 255u), f32((tag >> 16u) & 255u)) / 128.0;
    }
    if foliage.wind.w > 0.5 && foliage.lod.z > 0.0 {
        // The atlas cell: the tropical, conifer and frond cells stay green.
        let cell = u32(clamp(floor(uv.x * 4.0), 0.0, 3.0)) + 4u * u32(clamp(floor((1.0 - uv.y) * 2.0), 0.0, 1.0));
        if cell < 4u || cell == 7u {
            let h = f_hash(floor(plant * 2.0) + vec2<f32>(7.0, 3.0));
            let a = clamp(foliage.lod.z * 1.7 - h * 0.7, 0.0, 1.0);
            let l = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
            let tone = mix(vec3<f32>(0.85, 0.55, 0.12), vec3<f32>(0.7, 0.2, 0.06), f_hash(plant + vec2<f32>(1.0, 9.0)));
            col = mix(col, tone * l * 2.2, a);
        }
    }
    return col;
}
"#
    )
}

const MAIN_SRC: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::{view, globals},
}

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    var nrm = vec3<f32>(0.0, 1.0, 0.0);
#ifdef VERTEX_NORMALS
    nrm = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
#endif
    var uvb = vec2<f32>(0.0, 0.0);
#ifdef VERTEX_UVS_B
    uvb = vertex.uv_b;
#endif
    let plant = plant_of(world_from_local, uvb);
    var col = vec4<f32>(1.0, 1.0, 1.0, 1.0);
    var sway = 0.0;
#ifdef VERTEX_COLORS
    col = vertex.color;
    sway = col.a;
    col.a = 1.0;
#endif
    let scale = length(world_from_local[1].xyz);
    var world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    world = vec4<f32>(world.xyz + wind_at(nrm, sway, plant, scale, vertex.position, globals.time), 1.0);
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
    if lod_gone(plant) {
        out.position = vec4<f32>(10.0, 10.0, 10.0, 1.0);
    }
#ifdef VERTEX_NORMALS
    out.world_normal = nrm;
#endif
    var uv = vec2<f32>(0.0, 0.0);
#ifdef VERTEX_UVS_A
    uv = vertex.uv;
    out.uv = vertex.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = plant;
#endif
#ifdef VERTEX_TANGENTS
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex.instance_index);
#endif
#ifdef VERTEX_COLORS
    out.color = vec4<f32>(leaf_colour(col.rgb, mesh_functions::get_tag(vertex.instance_index), uv, plant), 1.0);
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = vertex.instance_index;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex.instance_index, world_from_local[3]);
#endif
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VERTEX_UVS_B
    let plant = in.uv_b;
#else
    let plant = in.world_position.xz;
#endif
    if lod_drop(plant, in.position.xy, globals.frame_count) {
        discard;
    }
    if cut_at(in.world_position.xyz, plant, in.position.xy, view.world_position) {
        discard;
    }
#ifdef VISIBILITY_RANGE_DITHER
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
"#;

/// The prepass (depth, normals, motion; the shadow maps): the same sway
/// and crossfade, so depth and shadows match what is drawn.
const PREPASS_SRC: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    prepass_io,
    prepass_io::{Vertex, VertexOutput},
    view_transformations::position_world_to_clip,
    pbr_prepass_functions,
    pbr_bindings,
    pbr_types,
    pbr_functions,
    pbr_functions::SampleBias,
    mesh_bindings::mesh,
    mesh_view_bindings::view,
}
#import bevy_render::bindless::{bindless_samplers_filtering, bindless_textures_2d}
#import bevy_render::globals::Globals
// (The prepass's view layout has the globals at binding 1, which the main
// pass's `mesh_view_bindings` gives the lights.)
@group(0) @binding(1) var<uniform> globals: Globals;
#ifdef BINDLESS
#import bevy_pbr::pbr_bindings::material_indices
#endif

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    var uvb = vec2<f32>(0.0, 0.0);
#ifdef VERTEX_UVS_B
    uvb = vertex.uv_b;
#endif
    let plant = plant_of(world_from_local, uvb);
    var sway = 0.0;
#ifdef VERTEX_COLORS
    sway = vertex.color.a;
#endif
    // (The flutter's normal: the prepass has none without the normal
    // prepass; up does for the shadow maps.)
    var nrm = vec3<f32>(0.0, 1.0, 0.0);
#ifdef NORMAL_PREPASS_OR_DEFERRED_PREPASS
#ifdef VERTEX_NORMALS
    nrm = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
#endif
#endif
    let scale = length(world_from_local[1].xyz);
    var world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    world = vec4<f32>(world.xyz + wind_at(nrm, sway, plant, scale, vertex.position, globals.time), 1.0);
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
    if lod_gone(plant) {
        out.position = vec4<f32>(10.0, 10.0, 10.0, 1.0);
    }
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
#endif
#ifdef VERTEX_UVS_A
    out.uv = vertex.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = plant;
#endif
#ifdef NORMAL_PREPASS_OR_DEFERRED_PREPASS
#ifdef VERTEX_NORMALS
    out.world_normal = nrm;
#endif
#ifdef VERTEX_TANGENTS
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex.instance_index);
#endif
#endif
#ifdef VERTEX_COLORS
    out.color = vec4<f32>(vertex.color.rgb, 1.0);
#endif
#ifdef MOTION_VECTOR_PREPASS
    let prev_model = mesh_functions::get_previous_world_from_local(vertex.instance_index);
    let prev = mesh_functions::mesh_position_local_to_world(prev_model, vec4<f32>(vertex.position, 1.0));
    out.previous_world_position = vec4<f32>(prev.xyz + wind_at(nrm, sway, plant, scale, vertex.position, globals.time - globals.delta_time), 1.0);
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = vertex.instance_index;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex.instance_index, world_from_local[3]);
#endif
    return out;
}

#ifdef PREPASS_FRAGMENT
@fragment
fn fragment(in: prepass_io::VertexOutput, @builtin(front_facing) is_front: bool) -> prepass_io::FragmentOutput {
#ifdef VERTEX_UVS_B
    let plant = in.uv_b;
#else
    let plant = in.world_position.xz;
#endif
    if lod_drop(plant, in.position.xy, globals.frame_count) {
        discard;
    }
    if cut_at(in.world_position.xyz, plant, in.position.xy, view.world_position) {
        discard;
    }
#ifdef BINDLESS
    let slot = mesh[in.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    let flags = pbr_bindings::material_array[material_indices[slot].material].flags;
    let uv_transform = pbr_bindings::material_array[material_indices[slot].material].uv_transform;
#else
    let flags = pbr_bindings::material.flags;
    let uv_transform = pbr_bindings::material.uv_transform;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    pbr_prepass_functions::prepass_alpha_discard(in);

    var out: prepass_io::FragmentOutput;
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.frag_depth = in.unclipped_depth;
#endif
#ifdef NORMAL_PREPASS
    let world_normal = pbr_functions::prepare_world_normal(in.world_normal, false, is_front);
    var normal = world_normal;
#ifdef VERTEX_UVS
#ifdef VERTEX_TANGENTS
#ifdef STANDARD_MATERIAL_NORMAL_MAP
    let uv = (uv_transform * vec3(in.uv, 1.0)).xy;
    var bias: SampleBias;
    bias.mip_bias = view.mip_bias;
    let Nt = textureSampleBias(
#ifdef BINDLESS
        bindless_textures_2d[material_indices[slot].normal_map_texture],
        bindless_samplers_filtering[material_indices[slot].normal_map_sampler],
#else
        pbr_bindings::normal_map_texture,
        pbr_bindings::normal_map_sampler,
#endif
        uv,
        bias.mip_bias,
    ).rgb;
    let TBN = pbr_functions::calculate_tbn_mikktspace(normal, in.world_tangent);
    normal = pbr_functions::apply_normal_mapping(flags, TBN, false, is_front, Nt);
#endif
#endif
#endif
    out.normal = vec4(normal * 0.5 + vec3(0.5), 1.0);
#endif
#ifdef MOTION_VECTOR_PREPASS
    out.motion_vector = pbr_prepass_functions::calculate_motion_vector(in.world_position, in.previous_world_position);
#endif
    return out;
}
#else
@fragment
fn fragment(in: prepass_io::VertexOutput) {
#ifdef VERTEX_UVS_B
    let plant = in.uv_b;
#else
    let plant = in.world_position.xz;
#endif
    if lod_drop(plant, in.position.xy, globals.frame_count) {
        discard;
    }
    pbr_prepass_functions::prepass_alpha_discard(in);
}
#endif
"#;

pub(super) fn add_shader(mut shaders: ResMut<Assets<Shader>>) {
    let common = common_wgsl();
    let _ = shaders.insert(FOLIAGE_SHADER.id(), Shader::from_wgsl(format!("{MAIN_SRC}{common}"), "nd_app/foliage.wgsl"));
    let _ = shaders.insert(FOLIAGE_PREPASS_SHADER.id(), Shader::from_wgsl(format!("{PREPASS_SRC}{common}"), "nd_app/foliage_prepass.wgsl"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shared WGSL (wind, plant, crossfade, tint) parses and
    /// validates on its own.
    #[test]
    fn the_foliage_wgsl_parses_and_validates() {
        let src = format!(
            "{}
@fragment fn main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{
    if lod_drop(p.xy, p.xy, 3u) || lod_gone(p.zw) {{ discard; }}
    let w = wind_at(vec3(0.0, 1.0, 0.0), 0.3, p.xy, 1.0, p.xyz, 1.0);
    return vec4(leaf_colour(w, 16843009u, p.xy, p.zw), 1.0);
}}",
            common_wgsl().replace("#{MATERIAL_BIND_GROUP}", "2")
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
    }

    /// The tint tag carries the colour (to 1/128) and is never 0.
    #[test]
    fn tint_tags_round_trip() {
        for c in [[0.0f32, 0.0, 0.0], [0.3, 0.5, 0.12], [1.0, 1.0, 1.0], [1.9, 0.2, 0.05]] {
            let t = tint_tag(c);
            assert_ne!(t, 0);
            let back = [(t & 255) as f32 / 128.0, ((t >> 8) & 255) as f32 / 128.0, ((t >> 16) & 255) as f32 / 128.0];
            for k in 0..3 {
                assert!((back[k] - c[k]).abs() <= 0.5 / 128.0 + 1e-6, "{c:?} -> {back:?}");
            }
        }
    }

    /// The wind's strength and the autumn follow the weather.
    #[test]
    fn wind_and_season_follow_the_weather() {
        assert_eq!(wind_strength(0.0), 0.0);
        assert!((0.3..0.5).contains(&wind_strength(4.0)));
        assert!(wind_strength(25.0) <= 1.6);
        assert_eq!(autumn(15.0), 0.0);
        assert!(autumn(2.0) > 0.3 && autumn(2.0) < 1.0);
        assert!((autumn(-10.0) - 1.0).abs() < 1e-3);
    }
}
