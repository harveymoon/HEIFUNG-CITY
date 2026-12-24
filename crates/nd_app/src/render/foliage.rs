//! [r36-trees] The foliage material: what every leaf card and every bark
//! limb is drawn with (`Surface::Leaves`, `Surface::Bark`).
//!
//! A `StandardMaterial` (the foliage atlas or the bark set; alpha-tested
//! leaves, both faces drawn) with a small extension that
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
//!   tree over the model's white), and turns deciduous leaves autumnal in a
//!   cool stretch of days where the climate has seasons ([`autumn`]: the
//!   game has no calendar), each tree at its own pace;
//! - **dissolves** the forest's detail cards into its base past
//!   [`FADE_AT`]: every fragment of a tree's detail tests the distance from
//!   the main camera to the tree against a dither, so the hand-over is a
//!   smooth dissolve, not a pop (`Lod`); a tree's detail wholly past it is
//!   collapsed in the vertex shader (costs no fragments);
//! - **fades a chunk's detail layers** at their band's end by each vertex's
//!   own distance, with noise that moves every frame (`range_drop` in the
//!   WGSL; Bevy measured from the merged mesh's origin, the world origin,
//!   with a fixed 4 x 4 pattern), and **eases the alpha test** from 0.5 up
//!   close to 0.22 in the atlas's small mips (`leaf_cut`), so a distant
//!   crown fills out;
//! - **brings in the far crowns** (`nd_procgen::trees::far_shell`, fix 4):
//!   a solid leafy shell the size of each crown, dithered in over the outer
//!   cards' fade ([`shell_band`]), where the cards are a few pixels and cannot hold the
//!   crown's mass (`shell_mark`, `shell_drop` in the WGSL);
//! - **cuts** what stands between the chase camera and its subject, as the
//!   other scenery materials do (`cutaway`);
//! - **lets the sun through** a leaf (`leaf_glow`), so a sunlit crown glows
//!   when seen against the sun;
//! - **skips** a fragment hidden behind what the depth prepass drew before
//!   lighting it (the cards of a crown lie in many layers).
//!
//! Every spawner keeps spawning the surface's `StandardMaterial`
//! (`Materials::surface`): [`adopt`] puts this material on them in the same
//! frame, so no spawner needs to know about it. Heat vision, the data
//! layers and the ghost views swap it for stand-ins as any other material
//! (`swap::swap_ext`). At night the leaves lose their sheen ([`night_look`]):
//! under the sky's faint light a glossy leaf showed as a grey speckle.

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
    /// x: the crossfade's distance (by tier, [`fade_at`]), y: its half-width (metres), z: how
    /// autumnal the deciduous leaves are (0..1), w: how much farther than on
    /// a screen of 1080 lines a plant is handed over to its pictures
    /// ([r46-trees] `far_trees::stretch`).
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

/// [r36-trees] (fix 4) Where a crown's far shell (`nd_procgen::trees`
/// `far_shell`, the solid crown past the card bands) dissolves in: over
/// the outer cards' own fade, the Near band's last fifth (256-320 m from
/// the camera, as Bevy measures a visibility range), past which a crown's
/// base cards alone thinned to wisps.
/// [r36-trees] (fix 5) The same distances and the same dither as the
/// cards' fade, the shell drawn where the cards are dropped, so the two
/// add up to one crown across the band (the shell full only at 350 m left
/// 250-400 m 13-19 % thinner: review r36-trees fix 4 re-review, B).
pub(super) fn shell_band() -> std::ops::Range<f32> {
    nd_procgen::DetailBand::Near.fade()
}

/// [r36-trees] (fix 2) The crossfade's distance by graphics tier: High
/// [`FADE_AT`], Medium 120 m, Low 90 m (fewer of the forest's detail
/// cards drawn and shadowed on a tier picked to save frame time).
pub(super) fn fade_at(tier: super::look::Quality) -> f32 {
    match tier {
        super::look::Quality::High => FADE_AT,
        super::look::Quality::Medium => 120.0,
        super::look::Quality::Low => 90.0,
    }
}

/// The foliage materials: leaves and bark at each level of detail, and
/// the standard materials they stand in for.
#[derive(Resource)]
pub(super) struct FoliageMats {
    pub leaves: [Handle<FoliageMaterial>; 2],
    pub bark: [Handle<FoliageMaterial>; 2],
    /// [r46-trees] What else an instanced plant is made of (a cactus's
    /// body), so that it is handed over with the rest.
    pub body: Handle<FoliageMaterial>,
    std_leaves: AssetId<StandardMaterial>,
    std_bark: AssetId<StandardMaterial>,
}

/// [r36-trees] The leaves' (roughness, reflectance) by day and by night:
/// a soft sheen in the sun; none at night, when the sky's faint
/// reflection on every card read as grey speckles over the dark crowns
/// (the street lamps light the leaves facing them).
/// [r42-look] By day (0.62, 0.35) before: a crown's solid parts (its core,
/// its far shell) shone like glazed pottery, a white highlight on each.
const LEAF_LOOK: [(f32, f32); 2] = [(0.86, 0.2), (0.94, 0.04)];

/// [r36-trees] (fix pass) The leaves' (roughness, reflectance) at a
/// darkness (`daylight::night_strength`, 0 day .. 1 night).
pub(super) fn night_look(night: f32) -> (f32, f32) {
    let k = night.clamp(0.0, 1.0);
    let [(r0, f0), (r1, f1)] = LEAF_LOOK;
    (r0 + (r1 - r0) * k, f0 + (f1 - f0) * k)
}

/// [r36-trees] The look of the leaves' and bark's standard materials (the
/// ones every spawner hands out, and the foliage material's base): leaves
/// alpha-tested at half coverage, both faces drawn with the same normal
/// (the cards' normals are bent out of the crown: a flipped one would face
/// into it), a soft sheen; bark rough. The light let through the leaves is
/// the foliage shader's own (`leaf_glow`): Bevy's diffuse transmission lit
/// every leaf a second time by every light and the sky (0.6 ms of GPU time
/// a frame over a wooded suburb).
pub(super) fn tune(s: Surface, m: &mut StandardMaterial) {
    match s {
        Surface::Leaves => {
            // [r36-trees] (fix 5) Atlas UVs as made (`trees::LeafCell`): a
            // tiled set's scale (1 / tile, 1 / (tile x aspect)) doubled the
            // 2:1 atlas's v, so every card drew two cells squashed into one
            // (a spruce's branch half its width: bare spines) and every
            // crown's core and far shell sampled the wrong place (the
            // conifer's fell on empty atlas: no core, no far crown; review
            // r36-trees fix 4 re-review, A).
            m.uv_transform = bevy::math::Affine2::IDENTITY;
            m.alpha_mode = AlphaMode::Mask(0.5);
            m.cull_mode = None;
            m.double_sided = false;
            m.perceptual_roughness = LEAF_LOOK[0].0;
            m.reflectance = LEAF_LOOK[0].1;
        }
        Surface::Bark => {
            m.perceptual_roughness = 0.95;
            m.reflectance = 0.3;
        }
        // [r43-color] The scaffold and the building show through it.
        Surface::Net => {
            m.alpha_mode = AlphaMode::Blend;
            m.perceptual_roughness = 1.0;
            m.reflectance = 0.2;
        }
        _ => {}
    }
}

pub(super) fn setup(mut commands: Commands, mats: Res<Materials>, std_mats: Res<Assets<StandardMaterial>>, mut fol: ResMut<Assets<FoliageMaterial>>) {
    let make = |s: Surface, lod: Lod, fol: &mut Assets<FoliageMaterial>| {
        let base = std_mats.get(&mats.surface(s)).cloned().unwrap_or_default();
        let leafy = if s == Surface::Leaves { 1.0 } else { 0.0 };
        fol.add(FoliageMaterial { base, extension: Foliage { cut: CutParams::default(), params: FoliageParams { wind: Vec4::new(1.0, 0.0, 0.4, leafy), eye: Vec4::new(0.0, 100.0, 0.0, lod as u32 as f32), lod: Vec4::new(FADE_AT, FADE_HALF, 0.0, 1.0) } } })
    };
    let lods = [Lod::Whole, Lod::Near];
    let leaves = lods.map(|l| make(Surface::Leaves, l, &mut fol));
    let bark = lods.map(|l| make(Surface::Bark, l, &mut fol));
    let body = make(Surface::Foliage, Lod::Whole, &mut fol);
    commands.insert_resource(FoliageMats { leaves, bark, body, std_leaves: mats.surface(Surface::Leaves).id(), std_bark: mats.surface(Surface::Bark).id() });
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

/// [r36-trees] (fix pass) How strongly a climate has seasons, 0..1: a real
/// site's by the spread of its monthly mean temperatures (8 °C between the
/// warmest and the coldest month: none; 16 °C: full), a generated map's
/// by its climate (the temperate one; the tropics, the desert, the arctic
/// and the volcanic isles keep their look the year round).
pub(super) fn seasonal(w: &nd_sim::World) -> f32 {
    match w.landscape.site_climate() {
        Some(c) => {
            let hi = c.t_mean_c.iter().copied().fold(f32::MIN, f32::max);
            let lo = c.t_mean_c.iter().copied().fold(f32::MAX, f32::min);
            ((hi - lo - 8.0) / 8.0).clamp(0.0, 1.0)
        }
        None => (w.landscape.params.climate == nd_sim::Climate::Temperate) as u8 as f32,
    }
}

/// [r36-trees] (fix pass) How autumnal the deciduous leaves are. The game
/// has no calendar, so autumn is a cool stretch of days: the weather's
/// slow anomaly (`Weather::temp_anomaly`, which wanders over days; not the
/// hour's temperature, whose night chill and cold snaps would turn the
/// woods orange overnight and green by the afternoon), from 1 °C under the
/// climate's mean (none) to 4.5 °C under (all), where those days' mean is
/// under 14 °C, scaled by how strongly the climate has seasons.
pub(super) fn autumn(seasonal: f32, mean_c: f32, anomaly_c: f32) -> f32 {
    let cool = ((-anomaly_c - 1.0) / 3.5).clamp(0.0, 1.0);
    let cold = ((14.0 - (mean_c + anomaly_c)) / 4.0).clamp(0.0, 1.0);
    seasonal.clamp(0.0, 1.0) * cool * cold
}

/// Each frame: the wind, the eye, the season, the cut.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_foliage(
    sim: Res<Sim>,
    fm: Option<Res<FoliageMats>>,
    cut: Option<Res<crate::camera::CameraCut>>,
    lighting: Res<super::Lighting>,
    overlays: Res<super::Overlays>,
    stats: Res<super::RenderStats>,
    tools: Option<Res<crate::tools::ToolState>>,
    camera: Query<(&GlobalTransform, &Projection, &Camera), With<crate::camera::OrbitCamera>>,
    mut fol: ResMut<Assets<FoliageMaterial>>,
    (mut far, far_mat, book, mut edition): (ResMut<Assets<super::far_trees::FarTreeMaterial>>, Option<Res<super::far_trees::FarTreeMat>>, Res<super::tree_book::TreeBook>, Local<u32>),
) {
    let _t = crate::frame_stats::span("sync_foliage");
    let Some(fm) = fm else { return };
    let w = &sim.world;
    let dir = super::haze::wind_dir(w.clock.tick);
    let strength = wind_strength(w.weather.wind_ms());
    let season = autumn(seasonal(w), w.weather.profile().mean_temp_c, w.weather.temp_anomaly);
    let look = night_look(if lighting.heat { 0.0 } else { super::daylight::night_strength(&sim, &lighting) });
    // The eye's height over the ground under it (as `forest_lod`'s).
    let eye = camera.iter().next().map(|(t, ..)| {
        let p = t.translation();
        Vec3::new(p.x, (p.y - w.ground_height(super::SVec2::new(p.x, p.z))).max(0.0), p.z)
    });
    let stretch = camera.iter().next().map_or(1.0, |(_, p, c)| super::far_trees::stretch_of(p, c, lighting.nature));
    let normal = super::swap::View::wanted(&overlays, &lighting, tools.as_deref().and_then(super::swap::Ghost::wanted)) == super::swap::View::Normal;
    let c = cut.map(|c| c.0).filter(|c| c.on && normal).unwrap_or_default();
    let cut = CutParams::of(&c);
    // Every foliage material: the originals and the views' stand-ins (which
    // keep their own level of detail and kind).
    let ids: Vec<_> = fol.ids().collect();
    for id in ids {
        let Some(m) = fol.get(id) else { continue };
        let p = m.extension.params;
        let want = FoliageParams {
            wind: Vec4::new(dir.x, dir.y, strength, p.wind.w),
            eye: eye.map_or(p.eye, |e| e.extend(p.eye.w)),
            lod: Vec4::new(fade_at(stats.graphics.tier), FADE_HALF, season, stretch),
        };
        if want != p || m.extension.cut != cut {
            if let Some(mut m) = fol.get_mut(id) {
                m.extension.params = want;
                m.extension.cut = cut;
            }
        }
    }
    // [r46-trees] The far trees' pictures: whole leafy plants.
    if let Some(m) = far_mat {
        let params = FoliageParams { wind: Vec4::new(dir.x, dir.y, strength, 1.0), eye: eye.map_or(Vec4::ZERO, |e| e.extend(0.0)), lod: Vec4::new(0.0, 0.0, season, stretch) };
        super::far_trees::sync(&mut far, &book, &mut edition, params, look, m.0.id());
    }
    // The leaves' sheen by day, none at night (the originals: a stand-in
    // has its own flat look).
    for h in &fm.leaves {
        let Some(m) = fol.get(h) else { continue };
        if (m.base.perceptual_roughness - look.0).abs() > 0.01 || (m.base.reflectance - look.1).abs() > 0.005 {
            if let Some(mut m) = fol.get_mut(h) {
                m.base.perceptual_roughness = look.0;
                m.base.reflectance = look.1;
            }
        }
    }
}

/// [r36-trees] The leaf colour an instanced tree is tinted by (its leaves'
/// colour over the model's white), packed for its `MeshTag`: 8 bits a
/// channel of the colour x 128 (so up to 2), and 1 in the top byte so a
/// tagged tree is never 0 (an untagged mesh's tag: no tint). [r46-trees]
/// More than 1 there is where the plant is handed over to its pictures
/// (`far_trees::tagged`).
pub(super) fn tint_tag(c: [f32; 3]) -> u32 {
    let q = |v: f32| ((v * 128.0).round().clamp(0.0, 255.0)) as u32;
    1 << 24 | q(c[2]) << 16 | q(c[1]) << 8 | q(c[0])
}

/// The WGSL both passes share: the parameters, the wind, the plant, the
/// crossfade.
pub(super) fn common_wgsl() -> String {
    use super::far_trees::{HALF, STEP};
    use nd_procgen::trees::{LeafCell, SWAY_A_METER, SWAY_MOST};
    let turning = LeafCell::ALL.iter().filter(|c| !c.evergreen()).fold(0u32, |m, c| m | 1 << *c as u32);
    format!(
        "{cut}{consts}{own}",
        cut = cut_wgsl(100),
        consts = format!("const SHELL_U: f32 = {:?};
const SHELL_FROM: f32 = {:?};
const SHELL_TO: f32 = {:?};
const LOWEST_CUT: f32 = {:?};
const TURNING: u32 = {turning}u;
const SWAY_A_METER: f32 = {SWAY_A_METER:?};
const SWAY_MOST: f32 = {SWAY_MOST:?};
const OVER_STEP: f32 = {STEP:?};
const OVER_HALF: f32 = {HALF:?};
", nd_procgen::trees::SHELL_U, shell_band().start, shell_band().end, nd_procgen::leaf_outline::LOWEST_CUT),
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

// A plant's distance from the eye for the fades (the eye's height over
// the ground counting 0.8).
fn eye_dist(plant: vec2<f32>) -> f32 {
    let g = distance(plant, foliage.eye.xz);
    return sqrt(g * g + (foliage.eye.y * 0.8) * (foliage.eye.y * 0.8));
}

// The crossfade: 0 on the near side, 1 past it.
fn lod_fade(plant: vec2<f32>) -> f32 {
    let d = eye_dist(plant);
    return smoothstep(foliage.lod.x - foliage.lod.y, foliage.lod.x + foliage.lod.y, d);
}

// [r36-trees] (fix 4) The far crown (`trees::far_shell`): a shell's UVs
// are its cell's solid patch moved SHELL_U over. How far it has come in at
// a plant `d` metres from the camera, 0 near .. 1 past the outer cards'
// band: linear over their fade (`foliage::shell_band`, SHELL_FROM ..
// SHELL_TO), as Bevy's visibility-range dither level is, so with the same
// dither the shell fills exactly what the cards leave (`range_drop`).
fn shell_fade(d: f32) -> f32 {
    return clamp((d - SHELL_FROM) / (SHELL_TO - SHELL_FROM), 0.0, 1.0);
}

// [r36-trees] (fix 6) The one point a plant's far crown is measured from
// and collapses to: the plant's x, z at one height for every plant (the
// ground under the camera, `cam` the camera the visibility ranges
// measure from, plus SHELL_Y, a crown's middle). Fix 5 measured each
// vertex at its own height, so a shell across SHELL_FROM had some
// vertices collapsed off screen and others not: long green streaks
// (review r36-trees fix 5 re-review). One distance per plant, one point
// a collapsed shell shares: a split can never stretch a triangle.
const SHELL_Y: f32 = 5.0;
fn shell_point(plant: vec2<f32>, cam: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(plant.x, cam.y - foliage.eye.y + SHELL_Y, plant.y);
}

// What a vertex passes on in its colour's alpha (which the leaves never
// use: their sway is taken out before): 1 for any leaf, 2 + the fade for
// a far shell's; 0 when the whole shell is not drawn yet (the vertex is
// collapsed: it costs no fragments).
fn shell_mark(uv: vec2<f32>, d: f32) -> f32 {
    if uv.x < SHELL_U - 0.5 || foliage.wind.w < 0.5 {
        return 1.0;
    }
    let f = shell_fade(d);
    if f <= 0.0 {
        return 0.0;
    }
    return 2.0 + f;
}

// Whether a fragment of a far shell is dropped (`mark` as `shell_mark`):
// dithered in over its band.
fn shell_drop(mark: f32, frag: vec2<f32>, frame: u32) -> bool {
    return mark > 1.5 && dither_at(frag, frame) >= mark - 2.0;
}

// Whether a whole plant's detail is past the crossfade (collapsed in the
// vertex shader: it costs no fragments).
fn lod_gone(plant: vec2<f32>) -> bool {
    return foliage.eye.w > 0.5 && lod_fade(plant) >= 1.0;
}

// A dither threshold 0..1 at a pixel (interleaved gradient noise), moved
// every frame (`frame`), so TAA blends a dissolve instead of showing a
// fixed screen-door pattern.
fn dither_at(frag: vec2<f32>, frame: u32) -> f32 {
    let f = floor(frag) + vec2<f32>(5.588238, 5.588238) * f32(frame % 64u);
    return fract(52.9829189 * fract(dot(f, vec2<f32>(0.06711056, 0.00583715))));
}

// Whether this fragment of the detail is dropped: a dither against the
// crossfade, so the detail dissolves into the base over its width.
fn lod_drop(plant: vec2<f32>, frag: vec2<f32>, frame: u32) -> bool {
    if foliage.eye.w < 0.5 {
        return false;
    }
    return dither_at(frag, frame) < lod_fade(plant);
}

// [r36-trees] (fix 2) Bevy's visibility-range crossfade (a chunk's detail
// layers fading out at their band's end: `level` -16..16, as
// `pbr_functions::visibility_range_dither` takes it) with the moving
// noise above instead of Bevy's fixed 4 x 4 pattern: over alpha-cut leaf
// cards that pattern showed as a still checkerboard on every park and
// garden tree in the fade (review r36-trees round 2, B).
fn range_drop(frag: vec2<f32>, level: i32, frame: u32) -> bool {
    if level == 0 {
        return false;
    }
    if level <= -16 || level >= 16 {
        return true;
    }
    let n = dither_at(frag, frame);
    let k = f32(abs(level)) / 16.0;
    if level > 0 {
        return n < k;
    }
    return n >= 1.0 - k;
}

// [r36-trees] (fix 2) The leaves' alpha test at this fragment: half
// coverage where a leaf is drawn as large as its texels or larger (up
// close: every leaf cut sharp), easing to 0.22 as the cards shrink into
// the atlas's small mips (from about 50 m on). The mips keep the
// full-size coverage at 0.5 (`tools/textures/atlas.py` coverage_mips),
// but a spray is a third leaves: a crown of them read as loose wisps
// from the city view (review r36-trees round 2, A). Past that, a lower
// cut lets each spray's blurred mip fill out into the solid clump a
// distant crown is. (Derivatives: called before any discard.)
// [r36-trees] (fix 3) Further out, where a whole card is a few pixels
// (its 512-texel cell in the 6th to 8th mip: a park tree from ~400 m, any
// tree in a far cell), the cut falls on to 0.03 and the card is drawn
// near whole, an opaque patch of leaves: past the bands that hold a
// crown's outer cards, its few base cards at 0.22 were faint dark specks
// and a park of young trees all but vanished from 700 m out (review
// r36-trees fix 2 re-review, the far parks). The atlas's empty texels
// carry their leaves' colour, normal and shade (`atlas.py` push_pull), so
// a whole card reads as leaves, not a grey square.
// [r36-trees] (fix 4) The level of detail from the geometric mean of the
// two screen derivatives, not the larger: a card seen near edge on is
// thin one way only, and took the high level (and the near-whole cut) of a
// card a few pixels across, drawing a straight-edged sliver (review
// r36-trees fix 3 re-review). `far`: whether the near-whole cut may apply
// at all; not in a sun's shadow cascade (`ortho`), whose coarse texels made
// every card a few texels and cast card-shaped blocks at 60-150 m (the far
// crowns' shells cast the far shadows).
fn leaf_cut(uv: vec2<f32>, far: bool) -> f32 {
    let t = uv * vec2<f32>(2048.0, 1024.0);
    let d = sqrt(max(dot(dpdx(t), dpdx(t)), 1e-8) * max(dot(dpdy(t), dpdy(t)), 1e-8));
    let lod = 0.5 * log2(max(d, 1e-8));
    // [r46-trees] (The cards are cut to what LOWEST_CUT can show.)
    return mix(0.5, LOWEST_CUT, smoothstep(1.0, 4.5, lod)) - select(0.0, 0.19 * smoothstep(5.5, 7.5, lod), far);
}

// [r46-trees] How far an instanced plant has gone over to its pictures
// (`far_trees`): 0 the plant itself .. 1 its card alone. `tag`'s top byte
// says where, in steps of OVER_STEP meters (1 or none: it has no pictures);
// `eye` is the main camera's, also in a shadow view.
fn gone_over(tag: u32, foot: vec3<f32>, eye: vec3<f32>) -> f32 {
    let code = tag >> 24u;
    if code < 2u {
        return 0.0;
    }
    let far = distance(foot, eye) / (f32(code) * OVER_STEP * foliage.lod.w);
    return clamp((far - 1.0) / (2.0 * OVER_HALF) + 0.5, 0.0, 1.0);
}

// What a vertex passes on of it in its color's alpha (`shell_mark`), and
// whether a fragment of the near plant is dropped: where its card is drawn.
const OVER_MARK: f32 = 4.0;
fn over_drop(mark: f32, frag: vec2<f32>, frame: u32) -> bool {
    return mark >= OVER_MARK && dither_at(frag, frame) < mark - OVER_MARK;
}

// Whether the leaves at a place of the atlas turn in autumn
// (`trees::LeafCell::evergreen`: the tropical, conifer and frond cells stay
// green). (A crown's middle has its u one atlas to the left:
// `LeafCell::in_core`.)
fn turns(uv: vec2<f32>) -> bool {
    let cell = u32(clamp(floor(select(uv.x, uv.x + 1.0, uv.x < 0.0) * 4.0), 0.0, 3.0)) + 4u * u32(clamp(floor((1.0 - uv.y) * 2.0), 0.0, 1.0));
    return (TURNING & (1u << cell)) != 0u;
}

// An instanced tree's tint (its mesh tag), the autumn, on a leaf colour
// (`turning`: of a kind that turns).
fn leaf_colour(c: vec3<f32>, tag: u32, turning: bool, plant: vec2<f32>) -> vec3<f32> {
    var col = c;
    if tag != 0u {
        col = col * vec3<f32>(f32(tag & 255u), f32((tag >> 8u) & 255u), f32((tag >> 16u) & 255u)) / 128.0;
    }
    if turning && foliage.wind.w > 0.5 && foliage.lod.z > 0.0 {
        let h = f_hash(floor(plant * 2.0) + vec2<f32>(7.0, 3.0));
        let a = clamp(foliage.lod.z * 1.7 - h * 0.7, 0.0, 1.0);
        let l = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let tone = mix(vec3<f32>(0.85, 0.55, 0.12), vec3<f32>(0.7, 0.2, 0.06), f_hash(plant + vec2<f32>(1.0, 9.0)));
        col = mix(col, tone * l * 2.2, a);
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
    mesh_view_bindings::{view, globals, lights},
    prepass_utils,
    pbr_types,
    shadows,
    mesh_view_types,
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
    var mark = 1.0;
#ifdef VERTEX_UVS_A
    // (From the camera the visibility ranges measure from, also in a
    // shadow view, to the plant's one point: `shell_point`.)
    let sp = shell_point(plant, view.lod_view_world_position);
    mark = shell_mark(vertex.uv, distance(view.lod_view_world_position, sp));
    uv = vertex.uv - vec2<f32>(select(0.0, SHELL_U, mark != 1.0), 0.0);
    out.uv = uv;
    if mark == 0.0 {
        out.position = position_world_to_clip(sp);
    }
#endif
    // [r46-trees] An instanced plant goes over to its pictures whole; wholly
    // over, all of it is in one point.
    let over = gone_over(mesh_functions::get_tag(vertex.instance_index), world_from_local[3].xyz, view.lod_view_world_position);
    if over > 0.0 {
        mark = OVER_MARK + over;
        if over >= 1.0 {
            out.position = position_world_to_clip(world_from_local[3].xyz);
        }
    }
#ifdef VERTEX_UVS_B
    out.uv_b = plant;
#endif
#ifdef VERTEX_TANGENTS
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, vertex.instance_index);
#endif
#ifdef VERTEX_COLORS
    out.color = vec4<f32>(leaf_colour(col.rgb, mesh_functions::get_tag(vertex.instance_index), turns(uv), plant), mark);
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = vertex.instance_index;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    // [r36-trees] (fix 2) Measured from the vertex, not the mesh's origin:
    // a chunk's detail layer is a merged mesh at the world's origin, so
    // Bevy's level (from `world_from_local[3]`) faded every chunk's leaf
    // cards by the camera's distance from the map's centre (the DC2 park,
    // 700 m out, drew none of its trees' near cards: wisps; review r36-trees
    // round 2, A and B). The CPU side culls by the layer's box
    // (`use_aabb`); this fades each part by its own distance.
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex.instance_index, world);
#endif
    return out;
}

@fragment
fn fragment(vin: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var in = vin;
#ifdef VERTEX_COLORS
    if shell_drop(in.color.a, in.position.xy, globals.frame_count) || over_drop(in.color.a, in.position.xy, globals.frame_count) {
        discard;
    }
    in.color.a = 1.0;
#endif
#ifdef VERTEX_UVS_B
    let plant = in.uv_b;
#else
    let plant = in.world_position.xz;
#endif
#ifdef VERTEX_UVS_A
    let cut = leaf_cut(in.uv, true);
#else
    let cut = 0.5;
#endif
#ifdef DEPTH_PREPASS
    // [r36-trees] (fix pass) A fragment behind what the depth prepass drew
    // here is dropped before any texture or light is looked at. (A
    // shader that may discard gets no early depth test: every layer of
    // cards in a crown was lit in full and then thrown away by the depth
    // test, which doubled the main pass over a wooded suburb.)
    if in.position.z < prepass_utils::prepass_depth(in.position, 0u) * 0.9995 {
        discard;
    }
#endif
    if lod_drop(plant, in.position.xy, globals.frame_count) {
        discard;
    }
    if cut_at(in.world_position.xyz, plant, in.position.xy, view.world_position) {
        discard;
    }
#ifdef VISIBILITY_RANGE_DITHER
    if range_drop(in.position.xy, in.visibility_range_dither, globals.frame_count) {
        discard;
    }
#endif
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.alpha_cutoff = cut;
    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);
    var out: FragmentOutput;
    // (Unlit: heat vision's and the data layers' flat stand-ins.)
    if (pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
        if foliage.wind.w > 0.5 {
            out.color = vec4<f32>(out.color.rgb + leaf_glow(pbr_input.material.base_color.rgb, pbr_input.N, in.world_position, in.position.xy), out.color.a);
        }
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
"#;

/// [r46-trees] The light through a leaf, near and far (`far_trees`).
pub(super) const LEAF_GLOW_SRC: &str = r#"
// [r36-trees] (fix pass) The sun let through a leaf: a sunlit crown glows
// from behind. The sun's diffuse light on the leaf's back face, at the
// share a thin leaf lets through (0.42), where the sun reaches it (one
// shadow look-up, so a wood's shaded inside and a crown in a building's
// shadow stay dark). Bevy's diffuse transmission lit every leaf a second
// time by every light and the sky, at twice the cost, and took no shadow.
fn leaf_glow(base: vec3<f32>, n: vec3<f32>, world: vec4<f32>, frag: vec2<f32>) -> vec3<f32> {
    if lights.n_directional_lights == 0u {
        return vec3<f32>(0.0);
    }
    let l = lights.directional_lights[0].direction_to_light.xyz;
    let back = clamp(dot(-n, l), 0.0, 1.0);
    if back <= 0.0 {
        return vec3<f32>(0.0);
    }
    var lit = 1.0;
    if (lights.directional_lights[0].flags & mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let view_z = dot(vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), world);
        lit = shadows::fetch_directional_shadow(0u, world, -n, view_z, frag);
    }
    return base * (0.42 / 3.14159265) * back * lit * lights.directional_lights[0].color.rgb * view.exposure;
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

// [r36-trees] (fix 3) The frame the fade dithers take their noise from:
// the main camera's (moving: TAA blends it), but a fixed one in a sun's
// shadow cascade (an orthographic view). A shadow map has no TAA under
// it: the moving noise made the leaf shadows in a band's fade shimmer
// every frame (review r36-trees fix 2 re-review). (A spot or point
// light's shadow view is a perspective one, but no lamp casts shadows
// from the leaves' far bands.)
fn dither_frame() -> u32 {
    if ortho() {
        return 0u;
    }
    return globals.frame_count;
}

// Whether this view is a sun's shadow cascade (orthographic).
fn ortho() -> bool {
    return view.clip_from_view[3][3] > 0.5;
}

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
    var mark = 1.0;
#ifdef VERTEX_UVS_A
    // (From the camera the visibility ranges measure from, also in a
    // shadow view, to the plant's one point: `shell_point`.)
    let sp = shell_point(plant, view.lod_view_world_position);
    mark = shell_mark(vertex.uv, distance(view.lod_view_world_position, sp));
    out.uv = vertex.uv - vec2<f32>(select(0.0, SHELL_U, mark != 1.0), 0.0);
    if mark == 0.0 {
        out.position = position_world_to_clip(sp);
    }
#endif
    // [r46-trees] An instanced plant goes over to its pictures whole; wholly
    // over, all of it is in one point.
    let over = gone_over(mesh_functions::get_tag(vertex.instance_index), world_from_local[3].xyz, view.lod_view_world_position);
    if over > 0.0 {
        mark = OVER_MARK + over;
        if over >= 1.0 {
            out.position = position_world_to_clip(world_from_local[3].xyz);
        }
    }
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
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
    out.color = vec4<f32>(vertex.color.rgb, mark);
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
    // [r36-trees] (fix 2) Measured from the vertex, not the mesh's origin:
    // a chunk's detail layer is a merged mesh at the world's origin, so
    // Bevy's level (from `world_from_local[3]`) faded every chunk's leaf
    // cards by the camera's distance from the map's centre (the DC2 park,
    // 700 m out, drew none of its trees' near cards: wisps; review r36-trees
    // round 2, A and B). The CPU side culls by the layer's box
    // (`use_aabb`); this fades each part by its own distance.
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex.instance_index, world);
#endif
    return out;
}

// [r36-trees] (fix 2) `pbr_prepass_functions::prepass_alpha_discard`
// with the leaves' own cut (`leaf_cut`), so depth and shadows match the
// main pass.
// RE-CHECK ON EVERY BEVY UPGRADE: this copies Bevy 0.19.1's internal
// prepass_alpha_discard (bevy_pbr/src/render/pbr_prepass_functions.wgsl),
// including the bindless material-index layout (`material_indices`,
// `material_array`, the mesh's bind-group slot). Only one of its two
// paths runs on a given GPU; the test
// `leaf_alpha_discard_compiles_with_and_without_bindless` checks both
// against Bevy 0.19.1's declarations and fails when bevy_pbr's version
// in Cargo.lock changes, so whoever upgrades looks here.
fn leaf_alpha_discard(in: prepass_io::VertexOutput, cut: f32) {
#ifdef MAY_DISCARD
#ifdef VERTEX_UVS_A
#ifdef BINDLESS
    let slot = mesh[in.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    let mi = material_indices[slot].material;
    var a = pbr_bindings::material_array[mi].base_color.a;
    let flags = pbr_bindings::material_array[mi].flags;
    let uv = (pbr_bindings::material_array[mi].uv_transform * vec3(in.uv, 1.0)).xy;
    if (flags & pbr_types::STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT) != 0u {
        a = a * textureSampleBias(bindless_textures_2d[material_indices[slot].base_color_texture], bindless_samplers_filtering[material_indices[slot].base_color_sampler], uv, view.mip_bias).a;
    }
#else
    var a = pbr_bindings::material.base_color.a;
    let flags = pbr_bindings::material.flags;
    let uv = (pbr_bindings::material.uv_transform * vec3(in.uv, 1.0)).xy;
    if (flags & pbr_types::STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT) != 0u {
        a = a * textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv, view.mip_bias).a;
    }
#endif
    if (flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS) == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK && a < cut {
        discard;
    }
#else
    pbr_prepass_functions::prepass_alpha_discard(in);
#endif
#endif
}

#ifdef PREPASS_FRAGMENT
@fragment
fn fragment(in: prepass_io::VertexOutput, @builtin(front_facing) is_front: bool) -> prepass_io::FragmentOutput {
#ifdef VERTEX_UVS_B
    let plant = in.uv_b;
#else
    let plant = in.world_position.xz;
#endif
#ifdef VERTEX_UVS_A
    let cut = leaf_cut(in.uv, !ortho());
#else
    let cut = 0.5;
#endif
    if lod_drop(plant, in.position.xy, dither_frame()) {
        discard;
    }
#ifdef VERTEX_COLORS
    if shell_drop(in.color.a, in.position.xy, dither_frame()) || over_drop(in.color.a, in.position.xy, dither_frame()) {
        discard;
    }
#endif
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
    if range_drop(in.position.xy, in.visibility_range_dither, dither_frame()) {
        discard;
    }
#endif
    leaf_alpha_discard(in, cut);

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
#ifdef VERTEX_UVS_A
    let cut = leaf_cut(in.uv, !ortho());
#else
    let cut = 0.5;
#endif
    if lod_drop(plant, in.position.xy, dither_frame()) {
        discard;
    }
#ifdef VERTEX_COLORS
    if shell_drop(in.color.a, in.position.xy, dither_frame()) || over_drop(in.color.a, in.position.xy, dither_frame()) {
        discard;
    }
#endif
#ifdef VISIBILITY_RANGE_DITHER
    if range_drop(in.position.xy, in.visibility_range_dither, dither_frame()) {
        discard;
    }
#endif
    leaf_alpha_discard(in, cut);
}
#endif
"#;

pub(super) fn add_shader(mut shaders: ResMut<Assets<Shader>>) {
    let common = common_wgsl();
    let _ = shaders.insert(FOLIAGE_SHADER.id(), Shader::from_wgsl(format!("{MAIN_SRC}{LEAF_GLOW_SRC}{common}"), "nd_app/foliage.wgsl"));
    let _ = shaders.insert(FOLIAGE_PREPASS_SHADER.id(), Shader::from_wgsl(format!("{PREPASS_SRC}{common}"), "nd_app/foliage_prepass.wgsl"));
}

/// A small `#ifdef` / `#else` / `#endif` preprocessor (nested), as
/// Bevy's shader composer runs over these blocks.
#[cfg(test)]
pub(super) fn preprocess(src: &str, defs: &[&str]) -> String {
    let mut out = String::new();
    let mut stack: Vec<(bool, bool)> = Vec::new(); // (parent on, this branch on)
    for line in src.lines() {
        let t = line.trim();
        let on = stack.last().map_or(true, |s| s.0 && s.1);
        if let Some(d) = t.strip_prefix("#ifdef ") {
            stack.push((on, defs.contains(&d.split_whitespace().next().unwrap_or(""))));
        } else if t.starts_with("#else") {
            let s = stack.last_mut().expect("an #ifdef");
            s.1 = !s.1;
        } else if t.starts_with("#endif") {
            stack.pop().expect("an #ifdef");
        } else if on {
            out.push_str(line);
            out.push('\n');
        }
    }
    assert!(stack.is_empty(), "balanced");
    out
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
    let c = leaf_cut(p.xy * 0.001, true);
    let m = shell_mark(p.xy, p.z);
    if shell_drop(m, p.xy, 3u) {{ discard; }}
    if lod_drop(p.xy, p.xy, 3u) || lod_gone(p.zw) || range_drop(p.xy, 5, 3u) || c < 0.2 {{ discard; }}
    let w = wind_at(vec3(0.0, 1.0, 0.0), 0.3, p.xy, 1.0, p.xyz, 1.0);
    if over_drop(gone_over(3u, p.xyz, p.xyz), p.xy, 3u) {{ discard; }}
    return vec4(leaf_colour(w, 16843009u, turns(p.xy), p.zw), 1.0);
}}",
            common_wgsl().replace("#{MATERIAL_BIND_GROUP}", "2")
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
    }

    /// [r36-trees] (fix pass) Every leaf cell's solid patch (where a
    /// crown's core takes its UVs, `trees::LeafCell::solid`) lies inside
    /// the atlas's leaves, opaque all over with 3 texels to spare, so a
    /// core never goes see-through (a rebuilt atlas must move them).
    #[test]
    fn leaf_cells_solid_patches_are_opaque() {
        use nd_procgen::trees::LeafCell;
        let set = nd_textures::get("foliage").expect("the foliage set");
        let dds = nd_textures::parse(set.albedo).expect("the atlas");
        let rgba = nd_textures::decode_rgba8(&dds);
        let (w, h) = (dds.width as i32, dds.height as i32);
        for cell in [LeafCell::Broadleaf, LeafCell::Oak, LeafCell::Plane, LeafCell::Birch, LeafCell::Tropical, LeafCell::Conifer, LeafCell::Frond, LeafCell::Shrub] {
            let ([u, v], half) = cell.solid();
            let [u0, v0, u1, v1] = cell.rect();
            assert!((u0..u1).contains(&u) && (v0..v1).contains(&v), "{cell:?}: its patch is in its own cell");
            assert_eq!((w, h), (2048, 1024), "the patches are in texels of a 2048 x 1024 atlas");
            // (A texture's v runs down its rows.)
            let (x, y, r) = ((u * w as f32) as i32, (v * h as f32) as i32, half as i32 + 3);
            for dy in -r..=r {
                for dx in -r..=r {
                    let (px, py) = ((x + dx).clamp(0, w - 1), (y + dy).clamp(0, h - 1));
                    let a = rgba[((py * w + px) * 4 + 3) as usize];
                    // (Well over the alpha test's 0.5.)
                    assert!(a >= 140, "{cell:?}: alpha {a} at {px}, {py}");
                }
            }
        }
    }

    /// [r36-trees] (fix 5) The leaves sample the atlas at the UVs the
    /// trees are made with (what `leaf_cells_solid_patches_are_opaque`
    /// checks): a tiled set's scale left on the leaves' material doubled
    /// the atlas's v, and no spruce had a core or a far crown.
    #[test]
    fn leaves_sample_the_atlas_unscaled() {
        let mut m = StandardMaterial { uv_transform: bevy::math::Affine2::from_scale(Vec2::new(1.0, 2.0)), ..default() };
        tune(Surface::Leaves, &mut m);
        assert_eq!(m.uv_transform, bevy::math::Affine2::IDENTITY);
    }

    /// The WGSL between `start` and the next top-level `}` line.
    fn wgsl_fn(src: &str, start: &str) -> String {
        let i = src.find(start).expect("the function");
        let end = src[i..].find("\n}\n").expect("its end") + i + 3;
        src[i..end].to_string()
    }

    /// [r36-trees] (fix 3) The prepass's copy of Bevy's alpha test
    /// (`leaf_alpha_discard`) compiles on both of its paths, bindless and
    /// not, against Bevy 0.19.1's declarations of the material, its
    /// bindless indices and the mesh's slot (only one path runs on a given
    /// GPU). Bevy's version is pinned here: an upgrade fails this test, so
    /// the copy is compared with the new `prepass_alpha_discard` (review
    /// r36-trees fix 2 re-review).
    #[test]
    fn leaf_alpha_discard_compiles_with_and_without_bindless() {
        let lock = include_str!("../../../../Cargo.lock");
        let pbr = lock.split("[[package]]").find(|p| p.contains("name = \"bevy_pbr\"")).expect("bevy_pbr in Cargo.lock");
        assert!(pbr.contains("version = \"0.19.1\""), "bevy_pbr changed: re-check `leaf_alpha_discard` (foliage.rs) against bevy_pbr's prepass_alpha_discard and these declarations, then move this pin");
        let body = wgsl_fn(PREPASS_SRC, "fn leaf_alpha_discard(").replace("pbr_bindings::", "").replace("pbr_types::", "").replace("prepass_io::", "");
        // (Bevy 0.19.1: pbr_types.wgsl, pbr_bindings.wgsl, mesh_types.wgsl,
        // the fields used.)
        let common = r#"
struct StandardMaterial { base_color: vec4<f32>, uv_transform: mat3x3<f32>, flags: u32, alpha_cutoff: f32 }
const STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT: u32 = 1u;
const STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS: u32 = 3758096384u;
const STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK: u32 = 536870912u;
struct VertexOutput { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) @interpolate(flat) instance_index: u32 }
struct Mesh { material_and_lightmap_bind_group_slot: u32 }
struct View { mip_bias: f32 }
@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<storage> mesh: array<Mesh>;
"#;
        let bindless = r#"
struct StandardMaterialBindings { material: u32, base_color_texture: u32, base_color_sampler: u32 }
@group(2) @binding(0) var<storage> material_indices: array<StandardMaterialBindings>;
@group(2) @binding(10) var<storage> material_array: array<StandardMaterial>;
@group(3) @binding(0) var bindless_textures_2d: binding_array<texture_2d<f32>>;
@group(3) @binding(1) var bindless_samplers_filtering: binding_array<sampler>;
"#;
        let plain = r#"
@group(2) @binding(0) var<uniform> material: StandardMaterial;
@group(2) @binding(1) var base_color_texture: texture_2d<f32>;
@group(2) @binding(2) var base_color_sampler: sampler;
"#;
        for with in [true, false] {
            let mut defs = vec!["MAY_DISCARD", "VERTEX_UVS_A"];
            if with {
                defs.push("BINDLESS");
            }
            let src = format!("{common}{}{}\n@fragment fn main(in: VertexOutput) {{ leaf_alpha_discard(in, 0.3); }}\n", if with { bindless } else { plain }, preprocess(&body, &defs));
            let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("bindless {with}: {}", e.emit_to_string(&src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|e| panic!("bindless {with}: {e:?}"));
        }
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

    /// The wind's strength follows the weather; the autumn follows a cool
    /// stretch of days, only where the climate has seasons, never the
    /// hour's chill; the leaves lose their sheen at night.
    #[test]
    fn wind_and_season_follow_the_weather() {
        assert_eq!(wind_strength(0.0), 0.0);
        assert!((0.3..0.5).contains(&wind_strength(4.0)));
        assert!(wind_strength(25.0) <= 1.6);
        // Temperate (13 °C): an ordinary stretch none, a cool one some, a
        // cold one all.
        assert_eq!(autumn(1.0, 13.0, 0.0), 0.0);
        assert_eq!(autumn(1.0, 13.0, -0.8), 0.0);
        assert!(autumn(1.0, 13.0, -3.0) > 0.3 && autumn(1.0, 13.0, -3.0) < 1.0);
        assert!((autumn(1.0, 13.0, -6.0) - 1.0).abs() < 1e-3);
        // No seasons (the arctic at -6 °C, the volcanic isles at 3 °C): green.
        assert_eq!(autumn(0.0, -6.0, -5.0), 0.0);
        assert_eq!(autumn(0.0, 3.0, -5.0), 0.0);
        // A warm climate's cool week stays green.
        assert_eq!(autumn(1.0, 25.0, -5.0), 0.0);
        let world = |climate| nd_sim::World::new(nd_sim::WorldConfig { seed: 1, emergencies: false, society: false, landscape: nd_sim::landscape::LandscapeParams { climate, ..nd_sim::landscape::LandscapeParams::flat() }, ..Default::default() });
        assert_eq!(seasonal(&world(nd_sim::landscape::Climate::Arctic)), 0.0);
        assert_eq!(seasonal(&world(nd_sim::landscape::Climate::Temperate)), 1.0);
        assert_eq!(night_look(0.0), LEAF_LOOK[0]);
        assert!(night_look(1.0).1 < 0.05);
    }
}
