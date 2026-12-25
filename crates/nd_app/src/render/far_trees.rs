//! [r46-trees] Far trees: past the hand-over a plant is one flat card
//! turned to the camera, showing the pictures taken of its near model
//! (`nd_procgen::tree_pictures`, on the graphics card in `tree_book`).
//!
//! A mesh here is many plants ([`cards`]): six corners each, every corner
//! carrying where its plant stands, how it is turned and scaled, which
//! model it is and its tint, as the near tree's instance does. The vertex
//! shader works in the plant's own space: it finds the three pictures
//! nearest to the direction the plant is seen from, turns the card to it,
//! and cuts it to the plant's outline. The fragment shader moves each
//! picture by its own depth, so the three fall together, blends them, and
//! puts the point of the crown it shows back into the world: its depth is
//! written in the prepass (and the shadow maps), so a far tree takes the
//! sun, its shadows, the street lamps, haze and fog as the near one does,
//! and stands in the ground and among its neighbors as a solid thing.
//!
//! The hand-over ([`reach`]) is one fade for a whole plant: the near parts
//! (`plants`, `foliage`) are dropped where the card is drawn, by the same
//! noise (`dither_at`). The card sits on the plant's front, so what is hidden behind a
//! house is thrown away before the shader runs; what shows is decided in
//! the prepass, and the main pass draws only what the prepass left. (In a
//! view where they are see-through, `swap`, they are not in the prepass, and
//! the main pass decides.)
//!
//! The materials' parameters (wind, season, night) are the foliage's own
//! (`foliage::sync_foliage`), and so are their stand-ins in the other views
//! (`swap`).

use super::cutaway::CutParams;
use super::foliage::{common_wgsl, say_multisampled, FoliageParams, LEAF_GLOW_SRC};
use super::tree_book::{Table, TreeBook, PAGE, ROWS};
use super::*;
use bevy::asset::uuid_handle;
use bevy::mesh::{Indices, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexFormat};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey};
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::{Shader, ShaderRef};
use nd_procgen::leaf_outline::CORNERS;
use nd_procgen::tree_models::Instance;
use nd_procgen::tree_pictures::{reach, BORDER, BRIGHTEST, GRID, LEVELS, PIXELS};

pub(super) type FarTreeMaterial = ExtendedMaterial<StandardMaterial, FarTree>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct FarTree {
    /// (Nothing is cut this far off: here so the foliage's shader parts
    /// find it.)
    #[uniform(100)]
    pub cut: CutParams,
    #[uniform(101)]
    pub params: FoliageParams,
    #[uniform(102)]
    pub table: Table,
    /// (None: no page yet, so nothing is drawn.)
    #[texture(103, dimension = "2d_array")]
    #[sampler(104)]
    pub color: Option<Handle<Image>>,
    #[texture(105, dimension = "2d_array")]
    pub normal: Option<Handle<Image>>,
    #[texture(106, dimension = "2d_array")]
    pub depth: Option<Handle<Image>>,
}

const SHADER: Handle<Shader> = uuid_handle!("6d1f3b92-08c5-4e7a-b2d4-91f0c7a5e368");
const PREPASS_SHADER: Handle<Shader> = uuid_handle!("e27a90c4-5b1d-43f8-86ce-3d9f14b7a052");

/// Which way a plant is turned (about its foot), its scale along, up and
/// across.
const STAND: MeshVertexAttribute = MeshVertexAttribute::new("PlantStand", 460_001, VertexFormat::Float32x4);
/// Its model's row in the book and, from bit 16 on, which corner of its card
/// this is; its tint and hand-over (`foliage::tint_tag`, [`tagged`]).
const WHO: MeshVertexAttribute = MeshVertexAttribute::new("PlantWho", 460_002, VertexFormat::Uint32x2);

impl MaterialExtension for FarTree {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    fn specialize(_: &MaterialExtensionPipeline, d: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.vertex.buffers = vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), STAND.at_shader_location(1), WHO.at_shader_location(2)])?];
        if !d.vertex.shader_defs.contains(&"PREPASS_PIPELINE".into()) {
            // The color a card hands to the city's own shading comes as a
            // vertex color does.
            d.vertex.shader_defs.push("VERTEX_COLORS".into());
            if let Some(f) = d.fragment.as_mut() {
                f.shader_defs.push("VERTEX_COLORS".into());
            }
            // See-through they are not in the prepass.
            let blend = key.mesh_key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS);
            if blend != MeshPipelineKey::BLEND_OPAQUE {
                if let Some(f) = d.fragment.as_mut() {
                    f.shader_defs.push("SEE_THROUGH".into());
                }
            }
            // The prepass wrote the crowns' own depth: the cards, which stand
            // before them, leave it.
            if key.mesh_key.contains(MeshPipelineKey::DEPTH_PREPASS) {
                if let Some(ds) = d.depth_stencil.as_mut() {
                    ds.depth_write_enabled = Some(false);
                }
            }
        }
        say_multisampled(d, key.mesh_key);
        Ok(())
    }
}

// ── the hand-over ───────────────────────────────────────────────────────────

/// Half the hand-over's width, as a share of its distance.
pub(super) const HALF: f32 = 0.1;

/// The hand-over's distance is told to the shaders in steps of this many
/// meters (a mesh tag's top byte).
pub(super) const STEP: f32 = 2.0;

/// A plant's tint (`foliage::tint_tag`) with its hand-over.
pub(super) fn tagged(tint: u32, h: f32) -> u32 {
    (tint & 0x00ff_ffff) | ((reach(h) / STEP).round() as u32).clamp(2, 255) << 24
}

/// How far from the camera a plant with this tag is wholly over to its
/// pictures (the shaders' `gone_over`), on a screen 1080 lines high.
pub(super) fn over_at(tag: u32) -> f32 {
    (tag >> 24) as f32 * STEP * (1.0 + HALF)
}

/// How much farther than [`reach`] the hand-over is for this camera: a
/// screen of more lines (or a longer lens) shows a tree larger. By the
/// square root: at twice the lines the pictures are seen a little softer,
/// and twice as many trees are drawn whole, not four times.
pub(super) fn stretch(lines: f32, fov: f32) -> f32 {
    let focal = lines / (2.0 * (fov * 0.5).tan().max(0.01));
    (focal / PIXELS).sqrt().clamp(0.7, 1.6)
}

/// [`stretch`] for a camera and the Nature detail setting (Low draws fewer
/// trees whole).
pub(super) fn stretch_of(projection: &Projection, camera: &Camera, nature: NatureDetail) -> f32 {
    let lines = camera.physical_viewport_size().map_or(1080.0, |s| s.y as f32);
    let fov = if let Projection::Perspective(p) = projection { p.fov } else { std::f32::consts::FRAC_PI_4 };
    stretch(lines, fov) * if nature == NatureDetail::Low { 0.6 } else { 1.0 }
}

// ── the mesh ────────────────────────────────────────────────────────────────

/// A plant's mesh tag, near and far: its tint and where it goes over.
pub(super) fn tag_of(p: &Instance) -> u32 {
    tagged(super::foliage::tint_tag(p.leaf), p.height())
}

/// The cards of many plants as one mesh, and the room they take.
pub(super) fn cards(book: &TreeBook, plants: &[Instance]) -> (Mesh, bevy::camera::primitives::Aabb) {
    let n = plants.len() * CORNERS;
    let (mut foot, mut stand, mut who, mut index) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(plants.len() * (CORNERS - 2) * 3));
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in plants {
        let (base, row, tag) = (foot.len() as u32, book.row(p.key), tag_of(p));
        for k in 0..CORNERS as u32 {
            foot.push(p.at.to_array());
            stand.push([p.turn, p.scale.x, p.scale.y, p.scale.z]);
            who.push([row | k << 16, tag]);
        }
        for k in 1..CORNERS as u32 - 1 {
            index.extend([base, base + k, base + k + 1]);
        }
        // (No model reaches farther out or stands taller than this:
        // `tree_models`' tests.)
        let (wide, tall) = (15.0 * p.scale.x.max(p.scale.z), 1.25 * p.height() + 0.5 * p.scale.y);
        lo = lo.min(p.at - Vec3::new(wide, 1.0, wide));
        hi = hi.max(p.at + Vec3::new(wide, tall + 1.0, wide));
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, foot);
    mesh.insert_attribute(STAND, stand);
    mesh.insert_attribute(WHO, bevy::mesh::VertexAttributeValues::Uint32x2(who));
    mesh.insert_indices(Indices::U32(index));
    (mesh, bevy::camera::primitives::Aabb::from_min_max(lo, hi))
}

// ── the material ────────────────────────────────────────────────────────────

/// The one material every far tree wears.
#[derive(Resource)]
pub(super) struct FarTreeMat(pub Handle<FarTreeMaterial>);

/// What a leaf's own maps (`foliage` set, `orm`) come to on average: how
/// rough, and how much of the sky reaches it.
const LEAF_ROUGH: f32 = 0.47;
const LEAF_OPEN: f32 = 0.85;

/// How much of a leaf's gloss a crown shows as one: its leaves face every
/// way, and a picture has only their mean normal (at full gloss the sun drew
/// white veins over every crown).
const CROWN_GLOSS: f32 = 0.25;

/// A leafy point of a crown looks for its shadow this much of the plant's
/// radius nearer to the sun: a texel's depth is the mean of the leaves it
/// shows, so it lies behind the foremost of them, and in their shadow it was a
/// dark pit. (Bark is solid, and stays in the shade it stands in.)
const SHADE_FREE: f32 = 0.17;

pub(super) fn setup(mut commands: Commands, mats: Res<Materials>, std_mats: Res<Assets<StandardMaterial>>, mut far: ResMut<Assets<FarTreeMaterial>>) {
    // The leaves' own material without their maps: the pictures have them.
    let mut base = std_mats.get(&mats.surface(Surface::Leaves)).cloned().unwrap_or_default();
    base.base_color_texture = None;
    base.normal_map_texture = None;
    base.metallic_roughness_texture = None;
    base.occlusion_texture = None;
    base.perceptual_roughness *= LEAF_ROUGH;
    base.reflectance *= CROWN_GLOSS;
    let extension = FarTree { cut: default(), params: FoliageParams { wind: Vec4::new(1.0, 0.0, 0.4, 1.0), eye: Vec4::ZERO, lod: Vec4::new(0.0, 0.0, 0.0, 1.0) }, table: Table::default(), color: None, normal: None, depth: None };
    commands.insert_resource(FarTreeMat(far.add(FarTreeMaterial { base, extension })));
}

/// Give every far-tree material (the original and the views' stand-ins) the
/// frame's parameters and, when it changed, the book.
pub(super) fn sync(far: &mut Assets<FarTreeMaterial>, book: &TreeBook, seen: &mut u32, params: FoliageParams, look: (f32, f32), original: AssetId<FarTreeMaterial>) {
    let new = *seen != book.edition;
    *seen = book.edition;
    let maps = book.maps.clone().map_or([None, None, None], |m| m.map(Some));
    let ids: Vec<_> = far.ids().collect();
    for id in ids {
        let Some(m) = far.get(id) else { continue };
        let (rough, gloss) = (look.0 * LEAF_ROUGH, look.1 * CROWN_GLOSS);
        let night = id == original && ((m.base.perceptual_roughness - rough).abs() > 0.005 || (m.base.reflectance - gloss).abs() > 0.002);
        if !new && !night && m.extension.params == params && m.extension.color == maps[0] {
            continue;
        }
        let Some(mut m) = far.get_mut(id) else { continue };
        m.extension.params = params;
        if new || m.extension.color != maps[0] {
            m.extension.table = book.table.clone();
            [m.extension.color, m.extension.normal, m.extension.depth] = maps.clone();
        }
        if night {
            m.base.perceptual_roughness = rough;
            m.base.reflectance = gloss;
        }
    }
}

// ── the shaders ─────────────────────────────────────────────────────────────

fn consts() -> String {
    format!(
        "const GRID: f32 = {:?};
const BORDER: f32 = {BORDER:?};
const PAGE: f32 = {:?};
const LAST_LEVEL: f32 = {:?};
const PICTURE_GAIN: f32 = {:?};
const LEAF_OPEN: f32 = {LEAF_OPEN:?};
const SHADE_FREE: f32 = {SHADE_FREE:?};
",
        GRID as f32,
        PAGE as f32,
        LEVELS as f32 - 1.0,
        // (What the material's own color puts back: `materials::ALBEDO_GAIN`.)
        BRIGHTEST / nd_procgen::tree_pictures::ALBEDO_GAIN,
    )
}

/// What both passes share: the table, the card, the pictures.
fn cards_wgsl() -> String {
    format!("{}{}{}", consts(), CARDS_SRC.replace("#{ROWS}", &ROWS.to_string()), common_wgsl())
}

const CARDS_SRC: &str = r#"
struct PlantRow {
    body: vec4<f32>,
    page: vec3<f32>,
    leaf: vec4<f32>,
    place: vec4<f32>,
    rim: array<vec4<f32>, 3>,
}
struct PlantTable {
    rows: array<PlantRow, #{ROWS}>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> plants: PlantTable;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var color_map: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var map_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var normal_map: texture_2d_array<f32>;
// x: how much of the color is leaf; y: the depth.
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var depth_map: texture_2d_array<f32>;

struct CardIn {
    @builtin(instance_index) instance_index: u32,
    @location(0) foot: vec3<f32>,
    // How it is turned, its scale along, up and across.
    @location(1) stand: vec4<f32>,
    // Its row and corner; its tint and hand-over.
    @location(2) who: vec2<u32>,
}

struct CardOut {
    @builtin(position) position: vec4<f32>,
    // The point seen through the card here on the plane through the plant's
    // middle, square to the view.
    @location(0) mid: vec3<f32>,
    // Each picture's place (0..1) for that plane, and how far in front of the
    // plane its own middle lies (all in the plant's own meters).
    @location(1) at01: vec4<f32>,
    @location(2) at2: vec2<f32>,
    @location(3) near0: vec3<f32>,
    // The same for a depth of 1 in the picture.
    @location(4) @interpolate(flat) step01: vec4<f32>,
    // xy: the third picture's; z: the level of detail; w: how far the plant
    // has gone over to its picture (0..1).
    @location(5) @interpolate(flat) step2: vec4<f32>,
    // w: how long one of the plant's own meters toward the eye is.
    @location(6) @interpolate(flat) near1: vec4<f32>,
    @location(7) @interpolate(flat) shares: vec3<f32>,
    // The three pictures (across | up << 8), the row.
    @location(8) @interpolate(flat) cells: vec4<u32>,
    // The turn's cosine and sine, the scale along and up.
    @location(9) @interpolate(flat) stand: vec4<f32>,
    // xyz: the leaves' tint; w: the scale across.
    @location(10) @interpolate(flat) tint: vec4<f32>,
    @location(11) @interpolate(flat) instance_index: u32,
#ifdef MOTION_VECTOR_PREPASS
    // How far the wind moved it since the last frame.
    @location(12) moved: vec3<f32>,
#endif
}

// Turned about the upright by the angle whose cosine and sine are `t`.
fn turned(p: vec3<f32>, t: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(p.x * t.x + p.z * t.y, p.y, p.z * t.x - p.x * t.y);
}

// The direction a picture was taken from (`tree_pictures::direction`).
fn picture_from(cell: vec2<f32>) -> vec3<f32> {
    let p = cell * (2.0 / (GRID - 1.0)) - 1.0;
    let x = (p.x + p.y) * 0.5;
    let z = (p.x - p.y) * 0.5;
    return normalize(vec3<f32>(x, 1.0 - abs(x) - abs(z), z));
}

// A picture's axis across (its up is `cross(to, across)`).
fn across(to: vec3<f32>) -> vec3<f32> {
    let l = length(to.xz);
    if l < 0.0001 {
        return vec3<f32>(1.0, 0.0, 0.0);
    }
    return vec3<f32>(to.z, 0.0, -to.x) / l;
}

// The half width and height of the picture taken from `to` and what a depth
// of 1 in it is, in meters (`tree_pictures::Body::view`).
fn frame_of(radius: f32, half: f32, to: vec3<f32>) -> vec3<f32> {
    let e = abs(to.y);
    let c = sqrt(max(1.0 - e * e, 0.0));
    return vec3<f32>(radius * BORDER, (half * c + radius * e) * BORDER, radius * c + half * e);
}

// Whether this view looks along parallel lines (the sun's shadow maps).
fn parallel() -> bool {
    return view.clip_from_view[3][3] > 0.5;
}

fn card(v: CardIn, time: f32, before: f32) -> CardOut {
    var out: CardOut;
    let row = v.who.x & 0xffffu;
    let body = plants.rows[row].body;
    let page = plants.rows[row].page;
    let t = vec2<f32>(cos(v.stand.x), sin(v.stand.x));
    let size = v.stand.yzw;
    let foot = (mesh_functions::get_world_from_local(v.instance_index) * vec4<f32>(v.foot, 1.0)).xyz;
    let middle = foot + turned(body.xyz * size, t);
    // From the plant's middle to the eye, in the plant's own space.
    let eye = select(view.world_position - middle, view.world_from_view[2].xyz, parallel());
    let own = turned(eye, vec2<f32>(t.x, -t.y)) / size;
    let away = length(own);
    let to = own / away;
    let right = across(to);
    let up = cross(to, right);
    let frame = frame_of(body.w, page.x, to);
    let corner = v.who.x >> 16u;
    let pair = plants.rows[row].rim[corner >> 1u];
    let q = (select(pair.xy, pair.zw, (corner & 1u) == 1u) * 2.0 - 1.0) * frame.xy;
    let flat_to = right * q.x + up * q.y;
    // The card stands at the plant's front (everything of it lies behind),
    // drawn in so that it covers what the plane through the middle would.
    let front = select(1.0 - frame.z / away, 1.0, parallel());
    // The wind bends it as it bends the near tree.
    let h = 2.0 * page.x;
    let rise = clamp((body.y + flat_to.y) / h, 0.0, 1.0);
    let sway = rise * rise * min(SWAY_A_METER * h, SWAY_MOST);
    let wind = wind_at(vec3<f32>(0.0), sway, foot.xz, size.y, vec3<f32>(0.0), time);
    out.mid = foot + turned((body.xyz + flat_to) * size, t) + wind;
    out.position = position_world_to_clip(foot + turned((body.xyz + flat_to * front + to * frame.z) * size, t) + wind);

    let g = clamp(to.y, 0.0, 1.0);
    let s = vec3<f32>(to.x, g, to.z) / max(abs(to.x) + g + abs(to.z), 0.000001);
    let grid = (vec2<f32>(s.x + s.z, s.x - s.z) * 0.5 + 0.5) * (GRID - 1.0);
    var c = clamp(floor(grid), vec2<f32>(0.0), vec2<f32>(GRID - 2.0));
    let f = clamp(grid - c, vec2<f32>(0.0), vec2<f32>(1.0));
    let side = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), f.x >= f.y);
    out.shares = vec3<f32>(1.0 - max(f.x, f.y), abs(f.x - f.y), min(f.x, f.y));
    // (A shadow map takes no more than an outline and a depth: the nearest
    // picture has both. Three blended there took a millisecond of a frame and
    // changed no shadow.)
    if parallel() {
        c = clamp(floor(grid + 0.5), vec2<f32>(0.0), vec2<f32>(GRID - 1.0));
        out.shares = vec3<f32>(1.0, 0.0, 0.0);
    }
    let a = placed(c, to, flat_to, body.w, page.x);
    let b = placed(c + side, to, flat_to, body.w, page.x);
    let d = placed(c + vec2<f32>(1.0), to, flat_to, body.w, page.x);
    out.at01 = vec4<f32>(a.at, b.at);
    out.at2 = d.at;
    out.near0 = vec3<f32>(a.near.x, b.near.x, d.near.x);
    out.step01 = vec4<f32>(a.step, b.step);
    out.near1 = vec4<f32>(a.near.y, b.near.y, d.near.y, length(to * size));
    out.cells = vec4<u32>(cell_code(c), cell_code(c + side), cell_code(c + vec2<f32>(1.0)), row);
    // Texels to a pixel. (Half a level sharper where the frames are blended.)
#ifdef MULTISAMPLED
    let sharper = 0.0;
#else
    let sharper = select(0.5, 0.0, parallel());
#endif
    let pixels = abs(view.clip_from_view[1][1]) * view.viewport.w * 0.5 / max(out.position.w, 0.001);
    let level = log2(page.z / (pow(size.x * size.y * size.z, 1.0 / 3.0) * max(pixels, 0.000001))) - sharper;
    let over = gone_over(v.who.y, foot, view.lod_view_world_position);
    out.step2 = vec4<f32>(d.step, clamp(level, 0.0, LAST_LEVEL), over);
    out.stand = vec4<f32>(t, size.xy);
    // (In autumn the tone goes on the color of the leaves, as on the near
    // plant's; their texels keep what they differ by.)
    let leaf = plants.rows[row].leaf;
    let fresh = max(leaf.xyz, vec3<f32>(0.001));
    out.tint = vec4<f32>(in_autumn(fresh * tint_of(v.who.y), autumn_of(leaf.w > 0.5, foot.xz)) / fresh, size.z);
    out.instance_index = v.instance_index;
#ifdef MOTION_VECTOR_PREPASS
    out.moved = wind - wind_at(vec3<f32>(0.0), sway, foot.xz, size.y, vec3<f32>(0.0), before);
#endif
    // The near tree is drawn, or its pictures are not in, or there is next to
    // nothing of it to see: every corner in one point.
    if over <= 0.0 || page.y < 0.0 || h * size.y * pixels < LEAST {
        out.position = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return out;
}

// A plant is drawn from this many pixels tall.
const LEAST: f32 = 0.4;

fn cell_code(c: vec2<f32>) -> u32 {
    return u32(c.x) | u32(c.y) << 8u;
}

// Where a point `p` of the plane through the plant's middle, seen from `to`,
// lies in the picture at `cell`: for a depth of nothing, and what a depth of
// 1 adds; and how far toward the eye it is then.
struct Placed {
    at: vec2<f32>,
    step: vec2<f32>,
    near: vec2<f32>,
}
fn placed(cell: vec2<f32>, to: vec3<f32>, p: vec3<f32>, radius: f32, half: f32) -> Placed {
    let from_ = picture_from(cell);
    let a = across(from_);
    let u = cross(from_, a);
    let frame = frame_of(radius, half, from_);
    let slope = max(dot(to, from_), 0.2);
    let z = -dot(p, from_) / slope;
    let o = p + to * z;
    var out: Placed;
    out.at = vec2<f32>(dot(o, a), dot(o, u)) / frame.xy * 0.5 + 0.5;
    out.step = vec2<f32>(dot(to, a), dot(to, u)) * (frame.z / slope) / frame.xy * 0.5;
    out.near = vec2<f32>(z, frame.z / slope);
    return out;
}

// What a card shows at a fragment (`tree_pictures::Pictures::seen`): how much
// of it is plant, how much of that is leaf, how far toward the eye it lies,
// the color of what is not leaf and of what is, the normal (in the plant's own
// space).
struct Shown {
    share: f32,
    leafy: f32,
    near: f32,
    wood: vec3<f32>,
    leaf: vec3<f32>,
    normal: vec3<f32>,
}

fn add_picture(s: ptr<function, Shown>, code: u32, share: f32, at: vec2<f32>, step: vec2<f32>, near0: f32, near1: f32, row: u32, level: f32) {
    if share < 0.004 {
        return;
    }
    let place = plants.rows[row].place;
    let layer = i32(plants.rows[row].page.y);
    let cell = vec2<f32>(f32(code & 255u), f32(code >> 8u));
    let corner = place.xy + cell * place.zw;
    // (Half a texel of the coarser level read inside the picture: nothing of
    // the next one.)
    let edge = 0.5 * exp2(ceil(max(level, 1.0))) / (place.zw * PAGE);
    let low = max(level - 1.0, 0.0);
    var uv = corner + clamp(at, edge, 1.0 - edge) * place.zw;
    var z = textureSampleLevel(depth_map, map_sampler, uv, layer, low).y * 2.0 - 1.0;
    uv = corner + clamp(at + step * z, edge, 1.0 - edge) * place.zw;
    if !parallel() {
        z = textureSampleLevel(depth_map, map_sampler, uv, layer, low).y * 2.0 - 1.0;
        uv = corner + clamp(at + step * z, edge, 1.0 - edge) * place.zw;
    }
    let there = textureSampleLevel(depth_map, map_sampler, uv, layer, low).xy;
    let color = textureSampleLevel(color_map, map_sampler, uv, layer, level);
    let k = share * color.a;
    let from_ = picture_from(cell);
    let a = across(from_);
    // (`tree_pictures::unpack_normal`)
    let p = textureSampleLevel(normal_map, map_sampler, uv, layer, low).xy * 2.0 - 1.0;
    let nz = 1.0 - abs(p.x) - abs(p.y);
    let t = max(-nz, 0.0);
    let n = normalize(vec3<f32>(p.x - select(-t, t, p.x >= 0.0), p.y - select(-t, t, p.y >= 0.0), nz));
    (*s).share += k;
    (*s).leafy += k * there.x;
    (*s).near += k * (near0 + near1 * (there.y * 2.0 - 1.0));
    (*s).wood += color.rgb * (k * (1.0 - there.x));
    (*s).leaf += color.rgb * (k * there.x);
    (*s).normal += (a * n.x + cross(from_, a) * n.y + from_ * n.z) * k;
}

fn shown(in: CardOut) -> Shown {
    var s: Shown;
    let row = in.cells.w;
    let level = in.step2.z;
    add_picture(&s, in.cells.x, in.shares.x, in.at01.xy, in.step01.xy, in.near0.x, in.near1.x, row, level);
    add_picture(&s, in.cells.y, in.shares.y, in.at01.zw, in.step01.zw, in.near0.y, in.near1.y, row, level);
    add_picture(&s, in.cells.z, in.shares.z, in.at2, in.step2.xy, in.near0.z, in.near1.z, row, level);
    let k = 1.0 / max(s.share, 0.00001);
    s.leafy *= k;
    s.near *= k;
    s.wood *= k * PICTURE_GAIN;
    s.leaf *= k * PICTURE_GAIN;
    // (A normal goes by the inverse of the scale.)
    let n = turned(s.normal / vec3<f32>(in.stand.z, in.stand.w, in.tint.w), in.stand.xy);
    s.normal = n / max(length(n), 0.00001);
    return s;
}

// The point of the plant a fragment shows.
fn surface_at(in: CardOut, near: f32) -> vec3<f32> {
    let eye = select(normalize(view.world_position - in.mid), view.world_from_view[2].xyz, parallel());
    return in.mid + eye * (near * in.near1.w);
}

// Whether the near tree is drawn at this fragment (`foliage`'s `over_drop`
// the other way about).
fn not_yet(in: CardOut, frame: u32) -> bool {
    return dither_at(in.position.xy, frame) >= in.step2.w;
}

// Whether the sky shows at a fragment that is `share` plant. Where the frames
// are blended (High and Medium) by a moving noise of its own, which the
// blending makes a soft edge; at half where nothing blends it: in a shadow map,
// and in a multisampled picture (Low), whose every far tree the noise made
// flicker.
fn hole(share: f32, frag: vec2<f32>, frame: u32) -> bool {
    if parallel() {
        return share < 0.5;
    }
#ifdef MULTISAMPLED
    return share < 0.5;
#else
    return share < 0.5 + (dither_at(frag.yx + vec2<f32>(17.0, 61.0), frame) - 0.5) * SOFT;
#endif
}
const SOFT: f32 = 0.8;
"#;

const MAIN_SRC: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    forward_io::{VertexOutput, FragmentOutput},
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::{view, globals, lights},
    prepass_utils,
    pbr_types,
    shadows,
    mesh_view_types,
}

@vertex
fn vertex(v: CardIn) -> CardOut {
    return card(v, globals.time, globals.time);
}

@fragment
fn fragment(in: CardOut) -> FragmentOutput {
#ifdef DEPTH_PREPASS
    let drawn = prepass_utils::prepass_depth(in.position, 0u);
    if in.position.z < drawn {
        discard;
    }
#endif
    if not_yet(in, globals.frame_count) {
        discard;
    }
    let s = shown(in);
    let world = surface_at(in, s.near);
    let clip = position_world_to_clip(world);
    let depth = clip.z / clip.w;
    var chosen = false;
#ifdef DEPTH_PREPASS
#ifdef SEE_THROUGH
    if depth < drawn {
        discard;
    }
#else
    // The prepass chose what is seen here: this plant, or something else.
    chosen = true;
    if s.share < 0.01 || abs(depth - drawn) > drawn * 0.0005 {
        discard;
    }
#endif
#endif
    if !chosen && hole(s.share, in.position.xy, globals.frame_count) {
        discard;
    }
    var v: VertexOutput;
    v.position = vec4<f32>(in.position.xy, depth, in.position.w);
    let free = plants.rows[in.cells.w].body.w * max(in.stand.z, in.tint.w) * SHADE_FREE * s.leafy;
    v.world_position = vec4<f32>(world + lights.directional_lights[0].direction_to_light * free, 1.0);
    v.world_normal = s.normal;
    let leaf = s.leaf * in.tint.xyz;
    v.color = vec4<f32>(s.wood + leaf, 1.0);
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    v.instance_index = in.instance_index;
#endif
    var pbr_input = pbr_input_from_standard_material(v, true);
    var out: FragmentOutput;
    if (pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        pbr_input.diffuse_occlusion = min(pbr_input.diffuse_occlusion, vec3<f32>(LEAF_OPEN));
        out.color = apply_pbr_lighting(pbr_input);
        let green = pbr_input.material.base_color.rgb * (leaf / max(s.wood + leaf, vec3<f32>(0.00001)));
        out.color = vec4<f32>(out.color.rgb + leaf_glow(green, pbr_input.N, v.world_position, in.position.xy), out.color.a);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
"#;

const PREPASS_SRC: &str = r#"
#import bevy_pbr::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    pbr_prepass_functions,
    mesh_view_bindings::view,
}
#import bevy_render::globals::Globals
@group(0) @binding(1) var<uniform> globals: Globals;

@vertex
fn vertex(v: CardIn) -> CardOut {
    return card(v, globals.time, globals.time - globals.delta_time);
}

struct Drawn {
#ifdef NORMAL_PREPASS
    @location(0) normal: vec4<f32>,
#endif
#ifdef MOTION_VECTOR_PREPASS
    @location(1) motion_vector: vec2<f32>,
#endif
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fragment(in: CardOut) -> Drawn {
    let frame = select(globals.frame_count, 0u, parallel());
    if not_yet(in, frame) {
        discard;
    }
    let s = shown(in);
    if hole(s.share, in.position.xy, frame) {
        discard;
    }
    let world = surface_at(in, s.near);
    let clip = position_world_to_clip(world);
    var out: Drawn;
    out.depth = clip.z / clip.w;
#ifdef NORMAL_PREPASS
    out.normal = vec4<f32>(s.normal * 0.5 + 0.5, 1.0);
#endif
#ifdef MOTION_VECTOR_PREPASS
    out.motion_vector = pbr_prepass_functions::calculate_motion_vector(vec4<f32>(world, 1.0), vec4<f32>(world - in.moved, 1.0));
#endif
    return out;
}
"#;

pub(super) fn add_shaders(mut shaders: ResMut<Assets<Shader>>) {
    let cards = cards_wgsl();
    let _ = shaders.insert(SHADER.id(), Shader::from_wgsl(format!("{MAIN_SRC}{LEAF_GLOW_SRC}{cards}"), "nd_app/far_trees.wgsl"));
    let _ = shaders.insert(PREPASS_SHADER.id(), Shader::from_wgsl(format!("{PREPASS_SRC}{cards}"), "nd_app/far_trees_prepass.wgsl"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cards' mesh: six corners and four triangles a plant, each corner
    /// knowing its plant, and a box around them all.
    #[test]
    fn a_plant_is_one_card() {
        use nd_procgen::trees::Species;
        let at = |sp: Species, x: f32, h: f32| Instance::grown(sp, Vec3::new(x, 3.0, -x), h, 0.3 * h, false, [0.5, 1.0, 0.25]);
        let plants = [at(Species::Oak, 10.0, 18.0), at(Species::Bush, -40.0, 1.0)];
        // (A book that knows neither: the row that is never in.)
        let (m, b) = cards(&TreeBook::default(), &plants);
        assert_eq!((m.count_vertices(), m.indices().unwrap().len()), (12, 24));
        assert!(b.min().x < -45.0 && b.max().x > 15.0 && b.max().y > 20.0);
        let Some(bevy::mesh::VertexAttributeValues::Uint32x2(who)) = m.attribute(WHO) else { panic!("who") };
        assert_eq!(who.iter().map(|w| (w[0] & 0xffff, w[0] >> 16)).collect::<Vec<_>>(), (0..12).map(|k| (ROWS as u32 - 1, k % 6)).collect::<Vec<_>>());
        let tag = who[0][1];
        assert_eq!((tag & 255, tag >> 8 & 255, tag >> 16 & 255), (64, 128, 32));
        assert_eq!((tag >> 24) as f32 * STEP, 216.0, "an 18 m tree is handed over at 216 m");
    }

    /// Small plants go over sooner than tall ones, none under a hundred
    /// meters; a larger screen moves all of it out, but less than it is
    /// larger.
    #[test]
    fn the_hand_over_goes_by_size_on_the_screen() {
        assert!(reach(1.5) >= 100.0 && reach(1.5) < reach(12.0) && reach(12.0) < reach(22.0));
        let fov = std::f32::consts::FRAC_PI_4;
        assert!((stretch(1080.0, fov) - 1.0).abs() < 0.01);
        let large = stretch(2160.0, fov);
        assert!((1.35..1.5).contains(&large), "{large}");
    }

    /// The cards' WGSL as a pass with these defs has it, parsed and validated
    /// (Bevy's own functions stubbed; what the main pass adds is Bevy's
    /// lighting and `leaf_glow`, run by the game).
    fn compiled(defs: &[&str]) -> (naga::Module, naga::valid::ModuleInfo) {
        let bevy = r#"
struct View { clip_from_view: mat4x4<f32>, world_from_view: mat4x4<f32>, clip_from_world: mat4x4<f32>, lod_view_world_position: vec3<f32>, world_position: vec3<f32>, viewport: vec4<f32> }
struct Globals { time: f32, delta_time: f32, frame_count: u32 }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> stood: mat4x4<f32>;
fn get_world_from_local(i: u32) -> mat4x4<f32> { return stood * f32(i); }
fn position_world_to_clip(p: vec3<f32>) -> vec4<f32> { return view.clip_from_world * vec4<f32>(p, 1.0); }
fn calculate_motion_vector(a: vec4<f32>, b: vec4<f32>) -> vec2<f32> { return a.xy - b.xy; }
"#;
        let own = PREPASS_SRC.split_once("var<uniform> globals: Globals;").expect("after the imports").1;
        let src = format!("{bevy}{own}{}", cards_wgsl()).replace("#{MATERIAL_BIND_GROUP}", "2").replace("mesh_functions::", "").replace("pbr_prepass_functions::", "");
        let src = foliage::preprocess(&src, defs);
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{defs:?}: {}", e.emit_to_string(&src)));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap_or_else(|e| panic!("{defs:?}: {e:?}"));
        (module, info)
    }

    #[test]
    fn the_cards_wgsl_parses_and_validates() {
        for defs in [&["NORMAL_PREPASS", "MOTION_VECTOR_PREPASS"][..], &["NORMAL_PREPASS"], &["MOTION_VECTOR_PREPASS", "MULTISAMPLED"], &[]] {
            compiled(defs);
        }
    }

    /// A card's edge, and the noise by which a plant goes over to its card,
    /// change with the frame's number only where the frames are blended: in a
    /// multisampled picture (Low) they stand still. (They moved there too, and
    /// every far tree flickered with the camera at rest.)
    #[test]
    fn far_trees_stand_still_where_no_frames_are_blended() {
        for (defs, moves) in [(&["MULTISAMPLED"][..], false), (&[], true)] {
            let (module, info) = compiled(defs);
            for name in ["hole", "dither_at"] {
                let (at, f) = module.functions.iter().find(|(_, f)| f.name.as_deref() == Some(name)).expect(name);
                let frame = f.arguments.iter().position(|a| a.name.as_deref() == Some("frame")).expect("the frame") as u32;
                let read = f.expressions.iter().any(|(e, x)| matches!(x, naga::Expression::FunctionArgument(i) if *i == frame) && info[at][e].ref_count > 0);
                assert_eq!(read, moves, "{name} {defs:?}");
            }
        }
    }
}
