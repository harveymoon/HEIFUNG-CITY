//! [r45-people] The near figures on the GPU: one material for everyone, and
//! the bones of every figure in one buffer.
//!
//! A look's mesh stands as its parts were drawn, each vertex with up to four
//! bones and what it is made of in the second UV set
//! (`nd_procgen::person::body::rig_aux`). Every frame `near_people` works out
//! each figure's bones (`nd_procgen::person::pose`, the one place for poses)
//! and the vertex shaders below blend them; which figure a mesh belongs to is
//! in its `MeshTag`. So everyone who looks alike shares a mesh, and all of
//! them a material.
//!
//! **The buffer** ([`BoneFrame`]): a header, then two halves, this frame's
//! bones and last frame's, taking turns. The prepass poses each vertex by both:
//! the limbs' own motion is in the motion vectors, which anti-aliasing over
//! time needs to keep a swinging arm sharp. The bones travel with the frame
//! they belong to (extracted, then written in the render world).
//!
//! **The surface** (`people_surface.wgsl`). The fragment shader reads what a
//! vertex is made of (cloth, skin, an eye, hair, leather, something lit,
//! metal), how much sky it sees (the color's alpha, baked in
//! `assets/people`), and in the tangent, which nothing else here needs, the
//! four numbers of its look (`nd_procgen::person::body::add_part`). Weave,
//! patterns, seams, pockets, buttons, brows and stubble are drawn there, none
//! of them finer than a pixel.
//!
//! **Hair.** At the closest level hair is left out strand by strand where it
//! thins: that material may discard ([`Pictures::material`]), and the prepass
//! leaves out the same strands. The near level's thins out to skin instead,
//! so only the few closest cost a fragment in the shadow maps.

use super::dds::dds_layers;
use super::*;
use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::render::render_resource::{AsBindGroup, Buffer, BufferDescriptor, BufferUsages, ShaderType};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use bevy::shader::{Shader, ShaderRef};
use nd_procgen::person::pose::Joint;
use nd_procgen::person::{Bones, Level, SLOTS};
use super::street_lit::{StreetLit, LIT_SRC};

/// Figures the buffer has room for.
pub(super) const FIGURES: usize = 384;
/// The slot whose bones do nothing: for meshes posed for good
/// (`nd_procgen::person::seated`), and what one without a `MeshTag` has.
pub(super) const STILL: u32 = 0;
/// Bytes of one figure's bones: a dual quaternion each.
pub(super) const FIGURE_BYTES: usize = SLOTS * 32;
pub(super) const HEAD_BYTES: usize = 16;
const HALF_BYTES: usize = FIGURES * FIGURE_BYTES;

const RIG_SHADER: Handle<Shader> = uuid_handle!("6b1f2d0e-93c4-4a57-8e21-5d0c7a9e4f36");
const RIG_PREPASS_SHADER: Handle<Shader> = uuid_handle!("0c4e8a71-2f5b-4d93-a6e8-91b7d3c5f024");
const RIG_PREPASS_SURFACE_SHADER: Handle<Shader> = uuid_handle!("5a7d3c19-e8b2-4f06-8d41-c2f96b0a7e58");
const RIG_SURFACE_SHADER: Handle<Shader> = uuid_handle!("e2a94c15-7d38-4b60-9f1c-3a86d5b7c042");

pub(super) type RigMaterial = ExtendedMaterial<StandardMaterial, PeopleRig>;

#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub(super) struct PeopleParams {
    /// x: night (0..1), for what gives light of its own, or [`INDOORS`]; yzw:
    /// the color someone selected or in the spotlight glows in, else 0.
    pub look: Vec4,
    /// [r45-polish] The street's light at night.
    pub lit: StreetLit,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(super) struct PeopleRig {
    #[uniform(100)]
    pub params: PeopleParams,
    #[storage(101, read_only, buffer)]
    pub bones: Buffer,
    /// What people wear, a layer a cloth ([`CLOTHS`]): its grain, and which
    /// way its threads lean; there also folds, pores and hair.
    #[texture(102, dimension = "2d_array")]
    #[sampler(103)]
    pub cloth_color: Handle<Image>,
    #[texture(104, dimension = "2d_array")]
    pub cloth_normal: Handle<Image>,
    /// A face unrolled (`nd_people::picture::FACE`).
    #[texture(105, dimension = "2d_array")]
    pub face_marks: Handle<Image>,
    /// The map of the street's light (`street_lit`).
    #[texture(106, dimension = "2d_array")]
    #[sampler(107)]
    pub lit: Option<Handle<Image>>,
}

/// Instead of the night: someone in a cabin ([`Pictures::indoors`]).
const INDOORS: f32 = -1.0;

/// The cloths by layer (`nd_procgen::person::cloth::Fabric`).
const CLOTHS: [&str; 8] = ["cloth_jersey", "cloth_poplin", "cloth_sweat", "cloth_knit", "cloth_denim", "cloth_wool", "cloth_twill", "cloth_leather"];

/// The pictures of [`PeopleRig`], once for all its materials.
#[derive(Clone)]
pub(super) struct Pictures {
    cloth_color: Handle<Image>,
    cloth_normal: Handle<Image>,
    face_marks: Handle<Image>,
}

impl Pictures {
    pub(super) fn new(images: &mut Assets<Image>, bc: bool) -> Self {
        let sets = CLOTHS.map(|n| nd_textures::get(n).unwrap_or_else(|| panic!("no texture set {n}")));
        let read = |b: &'static [u8]| nd_textures::parse(b).expect("an embedded texture reads");
        // Layers 8, 9 and 10 to 12 are folds, pores and the three kinds of
        // hair.
        use nd_people::picture::{FACE, FOLDS, HAIR, PORES};
        let normals: Vec<_> = sets.iter().map(|s| s.normal).chain([FOLDS, PORES]).chain(HAIR).map(read).collect();
        Pictures {
            cloth_color: images.add(dds_layers(&sets.map(|s| read(s.albedo)), bc)),
            cloth_normal: images.add(dds_layers(&normals, bc)),
            face_marks: images.add(dds_layers(&FACE.map(read), bc)),
        }
    }

    /// For those in a cabin, posed for good: less light comes in, after dark
    /// next to none (the lamps' lights know no roof), and nothing on them
    /// shines then (behind a car's window it was the brightest thing in the
    /// street).
    pub(super) fn indoors(&self, bones: Buffer) -> RigMaterial {
        self.material(Vec4::new(INDOORS, 0.0, 0.0, 0.0), bones, Level::Near)
    }

    /// Everyone's material at a level, glowing by `look`.
    pub(super) fn material(&self, look: Vec4, bones: Buffer, level: Level) -> RigMaterial {
        let params = PeopleParams { look, ..default() };
        RigMaterial { base: base(level), extension: PeopleRig { params, bones, cloth_color: self.cloth_color.clone(), cloth_normal: self.cloth_normal.clone(), face_marks: self.face_marks.clone(), lit: None } }
    }
}

impl MaterialExtension for PeopleRig {
    fn vertex_shader() -> ShaderRef {
        RIG_SHADER.into()
    }
    // [r17-people] The prepass poses the limbs too: without it the figures
    // had no depth or motion vectors, and TAA blended the wall behind them
    // through (stippled, half see-through people close to the camera). The
    // shadow passes use it as well.
    fn prepass_vertex_shader() -> ShaderRef {
        RIG_PREPASS_SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        RIG_PREPASS_SURFACE_SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        RIG_SURFACE_SHADER.into()
    }
}

/// What everyone's material starts from: the vertex colors are the looks;
/// both sides of a cloth are drawn (one sees into collars and cuffs). (The
/// mask itself is not read: it says that fragments may be left out.)
fn base(level: Level) -> StandardMaterial {
    let alpha_mode = if level == Level::Closest { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque };
    StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, reflectance: 0.35, double_sided: true, cull_mode: None, alpha_mode, ..default() }
}

/// Posing a vertex: `uv_b` as `rig_aux` packs it, `at` where the figure's
/// bones start. (`pose_vertex` in `nd_procgen` is the same in Rust.)
const POSE_FN: &str = r#"
struct PeopleBones {
    // x: which half is this frame's.
    head: vec4<u32>,
    at: array<vec4<f32>>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<storage, read> people_bones: PeopleBones;

struct Posed {
    pos: vec3<f32>,
    nrm: vec3<f32>,
}

fn rig_turn(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

fn posed(p: vec3<f32>, n: vec3<f32>, uv_b: vec2<f32>, at: u32) -> Posed {
    var b = u32(uv_b.x);
    let w = u32(uv_b.y);
    var weight = vec4<f32>(f32(w & 255u), f32((w >> 8u) & 255u), f32((w >> 16u) & 255u), 0.0) / 255.0;
    weight.w = max(1.0 - weight.x - weight.y - weight.z, 0.0);
    let i0 = at + (b % SLOTSu) * 2u;
    let first = people_bones.at[i0];
    var r = first * weight.x;
    var d = people_bones.at[i0 + 1u] * weight.x;
    for (var k = 1u; k < 4u; k = k + 1u) {
        let wk = weight[k];
        b = b / SLOTSu;
        if (wk > 0.002) {
            let i = at + (b % SLOTSu) * 2u;
            let q = people_bones.at[i];
            let s = select(wk, -wk, dot(q, first) < 0.0);
            r = r + q * s;
            d = d + people_bones.at[i + 1u] * s;
        }
    }
    let l = 1.0 / max(length(r), 0.000001);
    r = r * l;
    d = d * l;
    let move_ = 2.0 * (r.w * d.xyz - d.w * r.xyz + cross(r.xyz, d.xyz));
    return Posed(rig_turn(r, p) + move_, rig_turn(r, n));
}

// What a vertex is made of (`Stuff`).
fn made_of(uv_b: vec2<f32>) -> f32 {
    return f32(u32(uv_b.x) / (SLOTSu * SLOTSu * SLOTSu * SLOTSu));
}

// Where a figure's bones start in this frame's half, or (`last`) the other.
fn bones_of(slot: u32, last: bool) -> u32 {
    let half = select(people_bones.head.x, 1u - people_bones.head.x, last);
    return (half * FIGURESu + slot) * SLOTSu * 2u;
}
"#;

const MAIN_HEAD: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput},
    view_transformations::position_world_to_clip,
}
"#;

const PREPASS_HEAD: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    prepass_io::{Vertex, VertexOutput},
    view_transformations::position_world_to_clip,
}
"#;

const MAIN_VS: &str = r#"
@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
#ifdef VERTEX_UVS_B
    let at = bones_of(mesh_functions::get_tag(vertex.instance_index), false);
    let q = posed(vertex.position, vertex.normal, vertex.uv_b, at);
#else
    // (Posed for good.)
    let q = Posed(vertex.position, vertex.normal);
#endif
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(q.nrm, vertex.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(q.pos, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
#ifdef VERTEX_UVS_A
    out.uv = vertex.uv;
#endif
#ifdef VERTEX_UVS_B
    // On to the surface: what this is made of, and its look.
    out.uv_b = vec2<f32>(made_of(vertex.uv_b), 0.0);
#endif
#ifdef VERTEX_TANGENTS
    out.world_tangent = vertex.tangent;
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
    var nrm = vec3<f32>(0.0, 1.0, 0.0);
#ifdef NORMAL_PREPASS_OR_DEFERRED_PREPASS
#ifdef VERTEX_NORMALS
    nrm = vertex.normal;
#endif
#endif
#ifdef VERTEX_UVS_B
    let slot = mesh_functions::get_tag(vertex.instance_index);
    let q = posed(vertex.position, nrm, vertex.uv_b, bones_of(slot, false));
#else
    let q = Posed(vertex.position, nrm);
#endif
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(q.pos, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
#endif
#ifdef VERTEX_UVS_A
    out.uv = vertex.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = vec2<f32>(made_of(vertex.uv_b), 0.0);
#endif
#ifdef NORMAL_PREPASS_OR_DEFERRED_PREPASS
#ifdef VERTEX_NORMALS
    out.world_normal = mesh_functions::mesh_normal_local_to_world(q.nrm, vertex.instance_index);
#endif
#endif
#ifdef VERTEX_COLORS
    out.color = vertex.color;
#endif
#ifdef MOTION_VECTOR_PREPASS
    // Where this vertex was last frame, by last frame's bones.
#ifdef VERTEX_UVS_B
    let was = posed(vertex.position, nrm, vertex.uv_b, bones_of(slot, true));
#else
    let was = q;
#endif
    let world_before = mesh_functions::get_previous_world_from_local(vertex.instance_index);
    out.previous_world_position = mesh_functions::mesh_position_local_to_world(world_before, vec4<f32>(was.pos, 1.0));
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

/// The surface of what a vertex is made of.
const SURFACE: &str = include_str!("people_surface.wgsl");

/// The prepass has the engine's own fragment but for hair, which it leaves
/// out where the surface does (`people_surface.wgsl`, its part on hair goes
/// between these two).
const PREPASS_FS_HEAD: &str = r#"
#import bevy_pbr::{prepass_io, pbr_prepass_functions, pbr_functions}
"#;
const PREPASS_FS: &str = r#"
fn thin_out(in: prepass_io::VertexOutput) {
#ifdef MAY_DISCARD
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let layer = hair_layer(u32(in.uv_b.x + 0.5));
    let there = hair_there(in.uv.x, in.color.a);
    if (layer > 0u && there < 0.85 && no_hair(strands(layer, in.uv, dx, dy).y, there)) { discard; }
#endif
}

#ifdef PREPASS_FRAGMENT
@fragment
fn fragment(in: prepass_io::VertexOutput, @builtin(front_facing) is_front: bool) -> prepass_io::FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    thin_out(in);
    var out: prepass_io::FragmentOutput;
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.frag_depth = in.unclipped_depth;
#endif
#ifdef NORMAL_PREPASS
    let hair = hair_layer(u32(in.uv_b.x + 0.5)) > 0u;
    out.normal = vec4(select(-in.world_normal, in.world_normal, is_front || hair) * 0.5 + vec3(0.5), 1.0);
#endif
#ifdef MOTION_VECTOR_PREPASS
    out.motion_vector = pbr_prepass_functions::calculate_motion_vector(in.world_position, in.previous_world_position);
#endif
    return out;
}
#else
@fragment
fn fragment(in: prepass_io::VertexOutput) {
    thin_out(in);
}
#endif
"#;

/// A part of the surface shader, by its line of marks.
fn section<'a>(source: &'a str, name: &str) -> &'a str {
    let from = source.split("// ---- ").find_map(|s| s.strip_prefix(name)?.strip_prefix(" ----"));
    from.expect("a part of the surface shader")
}

/// The vertex shader for a buffer whose halves hold `figures` each (0: one
/// table for good, [`super::far_walk`]).
pub(super) fn vertex_src(prepass: bool, figures: usize) -> String {
    let (head, vs) = if prepass { (PREPASS_HEAD, PREPASS_VS) } else { (MAIN_HEAD, MAIN_VS) };
    format!("{head}{}{vs}", POSE_FN.replace("FIGURES", &figures.to_string()).replace("SLOTS", &SLOTS.to_string()))
}

fn add_shaders(mut shaders: ResMut<Assets<Shader>>) {
    let _ = shaders.insert(RIG_SHADER.id(), Shader::from_wgsl(vertex_src(false, FIGURES), "nd_app/people_rig.wgsl"));
    let _ = shaders.insert(RIG_PREPASS_SHADER.id(), Shader::from_wgsl(vertex_src(true, FIGURES), "nd_app/people_rig_prepass.wgsl"));
    set_surface(&mut shaders, SURFACE);
}

pub(super) fn set_surface(shaders: &mut Assets<Shader>, source: &str) {
    let prepass = format!("{PREPASS_FS_HEAD}{}{PREPASS_FS}", section(source, "hair"));
    let _ = shaders.insert(RIG_PREPASS_SURFACE_SHADER.id(), Shader::from_wgsl(prepass, "nd_app/people_rig_prepass_surface.wgsl"));
    let _ = shaders.insert(RIG_SURFACE_SHADER.id(), Shader::from_wgsl(format!("{source}{LIT_SRC}"), "nd_app/people_surface.wgsl"));
}

// ── the bones' way to the GPU ────────────────────────────────────────────────

/// Every figure's bones this frame, on their way to the buffer.
#[derive(Resource, Default)]
pub(super) struct BoneFrame {
    /// [`FIGURE_BYTES`] for each slot. What is not written again stays as it
    /// was a few frames ago: only figures out of view may be left so.
    pub at: Vec<u8>,
    /// Slots whose figure was not on screen last frame: they have no last
    /// frame to move from, so both halves get this one.
    pub fresh: Vec<u32>,
    /// Slots in use, counted from the first.
    pub used: usize,
    half: u32,
    buffer: Option<Buffer>,
}

impl BoneFrame {
    /// The buffer, made on first use and again after a lost device.
    pub(super) fn buffer(&mut self, device: &RenderDevice, lost: bool) -> Buffer {
        if lost || self.buffer.is_none() {
            self.buffer = Some(device.create_buffer(&BufferDescriptor {
                label: Some("people bones"),
                size: (HEAD_BYTES + 2 * HALF_BYTES) as u64,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        self.buffer.clone().unwrap()
    }

    /// Start a frame: the other half's turn.
    pub(super) fn begin(&mut self) {
        self.half ^= 1;
        self.fresh.clear();
        self.at.resize(HALF_BYTES, 0);
        self.at[STILL as usize * FIGURE_BYTES..][..FIGURE_BYTES].copy_from_slice(&bone_bytes(&[Joint::REST; SLOTS]));
        self.used = STILL as usize + 1;
    }
}

/// A figure's bones as the buffer has them.
pub(super) fn bone_bytes(bones: &Bones) -> [u8; FIGURE_BYTES] {
    let mut out = [0u8; FIGURE_BYTES];
    for (b, o) in bones.iter().zip(out.chunks_exact_mut(32)) {
        for (v, o) in b.dual().iter().flatten().zip(o.chunks_exact_mut(4)) {
            o.copy_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// [`BoneFrame`] in the render world.
#[derive(Resource, Default)]
struct BonesThere(BoneFrame);

fn extract_bones(mut main: ResMut<MainWorld>, mut there: ResMut<BonesThere>) {
    let Some(mut here) = main.get_resource_mut::<BoneFrame>() else { return };
    let (here, there) = (here.bypass_change_detection(), &mut there.0);
    std::mem::swap(&mut here.at, &mut there.at);
    std::mem::swap(&mut here.fresh, &mut there.fresh);
    (there.used, there.half) = (here.used, here.half);
    there.buffer.clone_from(&here.buffer);
}

fn write_bones(bones: Res<BonesThere>, queue: Res<RenderQueue>) {
    let b = &bones.0;
    let Some(buffer) = b.buffer.as_ref().filter(|_| b.used > 0) else { return };
    let half = |h: u32| (HEAD_BYTES + h as usize * HALF_BYTES) as u64;
    let mut head = [0u8; HEAD_BYTES];
    head[..4].copy_from_slice(&b.half.to_le_bytes());
    queue.write_buffer(buffer, 0, &head);
    queue.write_buffer(buffer, half(b.half), &b.at[..b.used.min(FIGURES) * FIGURE_BYTES]);
    for &s in &b.fresh {
        let at = s as usize * FIGURE_BYTES;
        queue.write_buffer(buffer, half(1 - b.half) + at as u64, &b.at[at..at + FIGURE_BYTES]);
    }
}

pub(super) struct PeopleRigPlugin;

impl Plugin for PeopleRigPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<RigMaterial>::default()).init_resource::<BoneFrame>().add_systems(Startup, add_shaders);
        if let Some(r) = app.get_sub_app_mut(RenderApp) {
            r.init_resource::<BonesThere>().add_systems(ExtractSchedule, extract_bones).add_systems(Render, write_bones.in_set(RenderSystems::PrepareResources));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(src: &str) {
        let src = src.replace("#{MATERIAL_BIND_GROUP}", "2");
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
    }

    /// A slip in the shaders would leave everyone undrawn.
    #[test]
    fn the_shaders_parse_and_validate() {
        let pose = POSE_FN.replace("FIGURES", &FIGURES.to_string()).replace("SLOTS", &SLOTS.to_string());
        valid(&format!(
            "{pose}
@vertex fn main(@builtin(vertex_index) i: u32, @location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) b: vec2<f32>) -> @builtin(position) vec4<f32> {{
    let q = posed(p, n, b, bones_of(i, i == 1u));
    return vec4(q.pos + q.nrm, 1.0);
}}"
        ));
        valid(&format!(
            "{LIT_SRC}{}{}
@fragment fn main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{
    let s = person_surface(Spot(u32(p.x), p, p.xy, p.xy, p.yx, p, p.z, p.w));
    if (no_hair(p.x, hair_there(p.x, p.y))) {{ discard; }}
    let n = combed(leaned(s.base, dpdx(p.xyz), dpdy(p.xyz), p.xy, p.yx, s.lean), along_v(s.base, p.xyz, p.yzx, p.xy, p.yx), p.xyz);
    return vec4(n * s.rough + vec3(s.metal + s.refl + s.glow) + street_on_body(p.xyz, n, people.lit, street_lit, street_between), 1.0);
}}",
            section(SURFACE, "hair"),
            section(SURFACE, "surfaces")
        ));
    }

    /// The numbers the looks are told by are those the shader goes by.
    #[test]
    fn the_shader_knows_every_cloth_and_kind_of_hair() {
        use nd_procgen::person::cloth::{Fabric, Pattern, Sewn};
        use nd_procgen::person::Stuff;
        // (A checkout on Windows has CRLF.)
        let surfaces = section(SURFACE, "surfaces").replace("\r\n", "\n");
        for table in ["WEAVE", "FEEL"] {
            assert!(surfaces.contains(&format!("const {table} = array<vec4<f32>, {}>", Fabric::Gloss as u32 + 1)), "{table}");
        }
        let between = |from: &str, to: &str| surfaces.split_once(from).unwrap().1.split_once(to).unwrap().0;
        let (sewn, patterns) = (between("fn sew(", "\n}\n"), between("fn patterned(", "\n}\n"));
        let knows = |part: &str, n: u32| part.contains(&format!("case {n}u")) || part.contains(&format!(", {n}u: ")) || part.contains(&format!(", {n}u, "));
        assert!((1..=Sewn::Helmet as u32).all(|n| knows(sewn, n)) && !knows(sewn, Sewn::Helmet as u32 + 1));
        assert!((1..=Pattern::Number as u32).all(|n| knows(patterns, n)) && !knows(patterns, Pattern::Number as u32 + 1));
        for (k, layer) in [(Stuff::Hair, 10), (Stuff::WavyHair, 11), (Stuff::CoilyHair, 12)] {
            assert!(section(SURFACE, "hair").contains(&format!("select(0u, {layer}u, kind == {}u)", k as u32)));
        }
        assert!(CLOTHS.iter().zip([Fabric::Jersey, Fabric::Poplin, Fabric::Sweat, Fabric::Knit, Fabric::Denim, Fabric::Wool, Fabric::Twill, Fabric::Leather]).enumerate().all(|(i, (name, f))| f as usize == i && name.contains(&format!("{f:?}").to_lowercase())));
        assert!(surfaces.contains(&format!("(-0.335 - v)")) && nd_procgen::person::cloth::BLOCK_AT == -0.335);
    }

    #[test]
    fn the_buffer_holds_bones_as_the_shader_reads_them() {
        let rig = nd_procgen::person::Look::rig_of(&nd_procgen::people::PersonKey::default(), false);
        let bones = nd_procgen::person::pose::bones(&rig, &nd_procgen::person::Act { pace: 1.0, phase: 0.3, ..default() });
        let b = bone_bytes(&bones);
        let f = |i: usize| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        for (i, j) in bones.iter().enumerate() {
            let d = j.dual();
            assert_eq!([f(i * 8), f(i * 8 + 3), f(i * 8 + 4), f(i * 8 + 7)], [d[0][0], d[0][3], d[1][0], d[1][3]]);
        }
        assert!(FIGURES > near_people::NEAR_CAP, "a slot for everyone near, and one for those who hold still");
    }
}
