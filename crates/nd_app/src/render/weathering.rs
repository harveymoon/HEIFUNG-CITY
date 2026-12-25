//! [r12-grime] Soft edges and shader grime: the city weathered in the
//! shader, city-wide at once, with no extra triangles and no work a frame.
//!
//! The walls of every building, the pavements and the lot floors carry a
//! weathering pair per vertex in their second UV set (written when their
//! meshes are built anyway: `nd_procgen::weathering`). Those meshes wear
//! a small extension of their surface's own material ([`WeatherMaterial`],
//! one per surface, so no draw call is added) whose fragment shader reads
//! the pair and:
//!
//! - **on walls** lays a dark grime band where the wall meets its ground
//!   (ragged, taller the dirtier), rain streaks hanging under each
//!   storey's sills, dirt in the corners the ambient occlusion finds,
//!   blotchy staining, and damp and moss low on the shaded north side
//!   (and on old roofs) in a damp climate; desert grime is pale dust,
//!   volcanic grime soot;
//! - **on the ground** creeps weeds and grass in ragged clumps over the
//!   pavement from its back edge (and in from a lot's edge over its
//!   gravel), washes soil over the very edge, lays grime along the kerb,
//!   and breaks the paving with patches and cracks, all scaled by the
//!   street's land value, with dirt in the corners again from the AO.
//!
//! [r42-look] And by night the light of its street on a wall: lamps, shop
//! fronts and headlights shine up a facade, strongest at its foot and gone a
//! dozen floors up ([`street_light`]). Real lights reach only the 40 lamps
//! nearest the camera; this is on every building at any distance, so a wide
//! night view shows blocks standing in lit streets, not windows in the black.
//!
//! How much comes from the building (age, condition, tier, land use,
//! style: new, rich and glass stay clean, the capsule domes spotless) or
//! the street (land value), baked when the mesh is built; the climate's
//! colours and damp are uniforms. Fine detail fades with distance, so
//! from far off it reads as a little darkening at the foot of things.
//!
//! The extension keeps the standard lighting and the chase camera's cut
//! (`cutaway`): it takes the cut's uniform at the same binding and uses the
//! cut's own prepass. Each weathered mesh is two entities sharing the mesh,
//! the plain one and a twin wearing the weathering, one of them hidden:
//! outside the normal view (heat vision, focus and ghost views) and with
//! Weathering off in Settings (`ND_WEATHERING=0`) the plain one shows, so
//! the material swapper and the cut work on it as before and nothing is
//! spent. (Switching one entity between material types made Bevy
//! specialise it again every frame.)

use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};
use nd_procgen::weathering::{climate_grime, takes_grime};
use nd_procgen::Surface;

use bevy::camera::primitives::{Aabb, MeshAabb};
use bevy::camera::visibility::VisibilityRange;

use super::cutaway::CutParams;
use super::swap::{Ghost, View};
use super::{Lighting, Materials, Overlays};
use crate::sim::Sim;

/// A surface material with the weathering.
pub(super) type WeatherMaterial = ExtendedMaterial<StandardMaterial, Weathering>;

/// The climate's grime as the shader takes it (linear colours).
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub(super) struct WeatherParams {
    /// rgb: the dirt at the foot of walls and in corners; a: strength.
    pub grime: Vec4,
    /// rgb: moss and algae; a: damp (0..1).
    pub moss: Vec4,
    /// rgb: weeds over paving edges; a: how much grows (0..1).
    pub weeds: Vec4,
    /// x: how strongly this surface takes grime; y: storey height (m);
    /// z: [r14-photofix] how green things grow in today's cold (0..1);
    /// w: [r36-tex] the ground blend ([`ground_kind`]: 1 open ground, 2
    /// mown lawn, 0 none) of the ground's texture sets ([`GroundSets`]).
    pub surface: Vec4,
    /// [r42-look] rgb: the street's light at the foot of a wall now (0 by
    /// day), in the wall's own reflected brightness; a: unused.
    pub street: Vec4,
    /// [r45-crew] Poisoned ground (`Weathering::stain_map`). x: half the side
    /// of the square its map covers (m), 0 where the city has none; y: the
    /// side of a cell (m); z: how much this surface takes ([`stain_share`]).
    pub stain: Vec4,
}

/// [r45-crew] How much of the poisoned ground's stain shows on a surface: all
/// of it on open ground, a trace on what is paved, walked on and swept, none
/// on the walls and on the streets' asphalt.
pub(super) fn stain_share(s: Surface) -> f32 {
    match s {
        Surface::Dirt | Surface::Lawn | Surface::Soil | Surface::Mulch | Surface::Sand => 1.0,
        Surface::Gravel | Surface::WornPaving => 0.4,
        Surface::Paving | Surface::Pavers => 0.15,
        _ => 0.0,
    }
}

/// [r42-look] (B21) The street's light at the foot of a wall at night:
/// sodium lamps, shop fronts, headlights.
pub(super) const STREET_RGB: [f32; 3] = [0.56, 0.36, 0.205];

/// [r42-look] The street's light on the walls at `daylight`: with the lamps
/// (`street_look::lamp_night`), in 24 steps (each a write of every
/// weathering material).
pub(super) fn street_light(daylight: f32) -> Vec4 {
    let k = (super::street_look::lamp_night(daylight) * 24.0).round() / 24.0;
    Vec4::new(STREET_RGB[0] * k, STREET_RGB[1] * k, STREET_RGB[2] * k, 0.0)
}

impl WeatherParams {
    pub(super) fn of(climate: nd_sim::Climate, s: Surface) -> Self {
        Self::of_at(climate, s, 15.0)
    }

    /// [`WeatherParams::of`] at `temp_c` degrees: weeds and moss lose their
    /// green below about 8 °C, to a third at -4 °C and colder.
    pub(super) fn of_at(climate: nd_sim::Climate, s: Surface, temp_c: f32) -> Self {
        let c = climate_grime(climate);
        let v = |rgb: [f32; 3], a: f32| Vec4::new(rgb[0], rgb[1], rgb[2], a);
        // Ground surfaces carry their own wear in the channel: full take.
        // [r36-ground] (review r36-tex 5) Soil, mulch and sand too: they were
        // Dirt before round 36 and took its edge weeds and soil.
        let take = if matches!(s, Surface::Paving | Surface::WornPaving | Surface::Dirt | Surface::Pavers | Surface::Gravel | Surface::Soil | Surface::Mulch | Surface::Sand) { 1.0 } else { takes_grime(s) };
        let ground = ground_kind(s);
        Self { grime: v(c.grime, strength()), moss: v(c.moss, c.damp), weeds: v(c.weeds, c.growth), surface: Vec4::new(take, STOREY, green_in(temp_c), ground), street: Vec4::ZERO, stain: Vec4::new(0.0, 0.0, stain_share(s), 0.0) }
    }

    /// [r36-tex] With the weathering setting off, no grime, damp or weeds
    /// (the open ground's twin still shows, for its texture blend).
    pub(super) fn with_grime(mut self, on: bool) -> Self {
        if !on {
            self.surface.x = 0.0;
        }
        self
    }
}

/// [r14-photofix] How green weeds and moss show at `temp_c`: full from
/// 8 °C, a third at -4 °C and below (the photographer found a saturated
/// green band along the shopfronts in snow at -2 °C).
pub(super) fn green_in(temp_c: f32) -> f32 {
    let t = ((temp_c + 4.0) / 12.0).clamp(0.0, 1.0);
    0.33 + 0.67 * t * t * (3.0 - 2.0 * t)
}

/// [r36-tex] How a surface's weathering twin blends the ground's texture
/// sets (`WeatherParams::surface.w`): 1 open ground (lot ground: grass,
/// earth, gravel, sand, rock by color and slope), 2 a mown lawn (mostly
/// lawn, wilder grass and bare patches here and there), 0 none. [r43-land]
/// The land's own material is 3 ([`LAND_KIND`]): open ground wearing the
/// country's pictures.
pub(super) fn ground_kind(s: Surface) -> f32 {
    match s {
        Surface::Dirt => 1.0,
        Surface::Lawn => 2.0,
        _ => 0.0,
    }
}

/// [r43-land] The land's `ground_kind`.
pub(super) const LAND_KIND: f32 = 3.0;

/// [r43-land] Two square pictures `side` texels wide, each with its `mips`,
/// as the layers of one texture.
fn land_picture(layers: &[&[u8]], side: usize, mips: usize, srgb: bool) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
    let mut img = Image::default();
    img.data = Some(layers.concat());
    img.texture_descriptor.size = Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: layers.len() as u32 };
    img.texture_descriptor.format = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
    img.texture_descriptor.mip_level_count = mips as u32;
    img.texture_descriptor.dimension = TextureDimension::D2;
    img.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    img.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor { anisotropy_clamp: 8, ..bevy::image::ImageSamplerDescriptor::linear() });
    img
}

/// [r43-land] The country's pictures as textures, made off the frame with
/// the ground's meshes.
pub(super) struct LandPictures {
    color: Image,
    shape: Image,
    place: Vec4,
}

impl LandPictures {
    pub(super) fn of(m: &nd_procgen::terrain::wild_ground::WildMap) -> Self {
        use nd_procgen::terrain::wild_ground::{mip_count, GRAD_RANGE, SIDE};
        let mips = mip_count(SIDE);
        Self {
            color: land_picture(&[&m.near.color, &m.far.color], SIDE, mips, true),
            shape: land_picture(&[&m.near.shape, &m.far.shape], SIDE, mips, false),
            place: Vec4::new(m.near.half, m.far.half, m.base, GRAD_RANGE),
        }
    }

    /// Lay them on the land's material (the last map's go).
    pub(super) fn lay(self, mats: &Materials, images: &mut Assets<Image>, weather_mats: &mut Assets<WeatherMaterial>) {
        if let Some(mut m) = mats.land.as_ref().and_then(|h| weather_mats.get_mut(h)) {
            m.extension.land_color = images.add(self.color);
            m.extension.land_shape = images.add(self.shape);
            m.extension.land.place = self.place;
        }
    }
}

/// [r43-land] On the ground of the land itself (the map's tiles, the flat
/// map's hills, the far ground): its twin wears the land's material
/// (`Materials::land`), not the lots' earth.
#[derive(Component)]
pub(super) struct LandGround;

/// [r36-tex] The standard part of a surface's weathering twin: its own
/// material, except that the open ground's drops its one texture set (the
/// twin blends the ground's sets in its place; sampling both cost a third
/// of the ground's texture reads for nothing).
pub(super) fn twin_base(s: Surface, m: &StandardMaterial) -> StandardMaterial {
    let mut b = m.clone();
    if ground_kind(s) > 0.0 {
        b.base_color_texture = None;
        b.normal_map_texture = None;
        b.metallic_roughness_texture = None;
        b.occlusion_texture = None;
    }
    b
}

/// [r36-tex] Whether a mesh of surface `s` gets a weathering twin: it
/// carries the weathering channel, or it is open ground (which wears the
/// twin for the ground's blend of texture sets).
pub(super) fn wants_twin(s: Surface, has_channel: bool) -> bool {
    // [r36-trees] Leaves and bark carry their plant in the second UV set,
    // not the weathering channel.
    (has_channel && !matches!(s, Surface::Leaves | Surface::Bark)) || ground_kind(s) > 0.0
}

/// Storey height the sill streaks repeat at (the styles' usual floor).
const STOREY: f32 = 3.2;

/// `ND_WEATHERING_K` scales the grime (dev, for judging the look); 1 by
/// default.
fn strength() -> f32 {
    std::env::var("ND_WEATHERING_K").ok().and_then(|v| v.parse::<f32>().ok()).map_or(1.0, |k| k.clamp(0.0, 4.0))
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct Weathering {
    /// [chase-cam] The cut, at the binding the cut's prepass reads.
    #[uniform(100)]
    pub cut: CutParams,
    #[uniform(101)]
    pub params: WeatherParams,
    /// [r36-tex] The ground's texture sets as arrays (every weathering
    /// material binds the same ones; only the ground reads them).
    #[texture(102, dimension = "2d_array")]
    #[sampler(103)]
    pub ground_albedo: Handle<Image>,
    #[texture(104, dimension = "2d_array")]
    pub ground_normal: Handle<Image>,
    #[texture(105, dimension = "2d_array")]
    pub ground_orm: Handle<Image>,
    #[uniform(106)]
    pub ground: GroundParams,
    /// [r43-land] The open country around the map drawn from above
    /// (`nd_procgen::terrain::wild_ground`), over the map and out to the
    /// horizon: its color, and its relief. Only the land's material
    /// ([`LandGround`]) has them.
    #[uniform(107)]
    pub land: LandParams,
    #[texture(108, dimension = "2d_array")]
    #[sampler(109)]
    pub land_color: Handle<Image>,
    #[texture(110, dimension = "2d_array")]
    pub land_shape: Handle<Image>,
    /// [r43-surf] The drawn coast (`coast_look`), for the open ground's.
    #[texture(111)]
    #[sampler(112)]
    pub coast_map: Handle<Image>,
    #[uniform(113)]
    pub coast: super::coast_look::CoastParams,
    /// [r45-crew] How poisoned the ground is, a texel a cell (`grime::stain_image`).
    #[texture(114)]
    pub stain_map: Handle<Image>,
}

/// [r43-land] Where the pictures of the country lie, and how far its high
/// ground stands out of the haze.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub(super) struct LandParams {
    /// x, y: half the side of the near and the far picture, meters; z: the
    /// low ground's height; w: the steepest relief a texel holds.
    pub place: Vec4,
    /// x: how much of high ground's own light shows through the haze
    /// (`far::clarity`: none in walk view's fog or heavy weather).
    pub haze: Vec4,
}

impl Weathering {
    pub(super) fn new(params: WeatherParams, ground: &GroundSets) -> Self {
        Self { cut: CutParams::default(), params, ground_albedo: ground.albedo.clone(), ground_normal: ground.normal.clone(), ground_orm: ground.orm.clone(), ground: ground.params, land: LandParams::default(), land_color: ground.blank.clone(), land_shape: ground.blank.clone(), coast_map: Handle::default(), coast: Default::default(), stain_map: Handle::default() }
    }
}

/// [r36-tex] The ground sets' tile sizes (metres a repeat, in
/// `nd_procgen::GROUND_SETS` order).
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub(super) struct GroundParams {
    pub tiles_a: Vec4,
    pub tiles_b: Vec4,
    /// x: metres from the eye within which the ground samples its sets
    /// ([`ground_near`], by quality tier; 0 none).
    pub near: Vec4,
}

/// [r36-tex] The open ground's texture sets (`nd_procgen::GROUND_SETS`) as
/// three texture arrays, made once at start-up.
#[derive(Clone, Default)]
pub(super) struct GroundSets {
    pub albedo: Handle<Image>,
    pub normal: Handle<Image>,
    pub orm: Handle<Image>,
    /// [r43-land] One clear texel, for the materials with no country to draw.
    pub blank: Handle<Image>,
    pub params: GroundParams,
}

impl GroundSets {
    pub(super) fn new(images: &mut Assets<Image>, bc: bool) -> Self {
        let sets: Vec<&nd_textures::Set> = nd_procgen::GROUND_SETS.iter().map(|n| nd_textures::get(n).expect("a ground texture set")).collect();
        let layers = |pick: fn(&nd_textures::Set) -> &'static [u8]| sets.iter().map(|s| nd_textures::parse(pick(s)).expect("a ground set reads")).collect::<Vec<_>>();
        let t = |k: usize| sets.get(k).map_or(1.0, |s| s.tile);
        Self {
            albedo: images.add(super::dds::dds_layers(&layers(|s| s.albedo), bc)),
            normal: images.add(super::dds::dds_layers(&layers(|s| s.normal), bc)),
            orm: images.add(super::dds::dds_layers(&layers(|s| s.orm), bc)),
            blank: images.add(land_picture(&[&[0, 0, 0, 0], &[0, 0, 0, 0]], 1, 1, false)),
            params: GroundParams { tiles_a: Vec4::new(t(0), t(1), t(2), t(3)), tiles_b: Vec4::new(t(4), t(5), t(6), t(7)), near: Vec4::new(ground_near(super::look::Quality::High), 0.0, 0.0, 0.0) },
        }
    }
}

impl MaterialExtension for Weathering {
    fn fragment_shader() -> ShaderRef {
        WEATHER_SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        super::cutaway::CUT_PREPASS_SHADER.into()
    }
}

const WEATHER_SHADER: Handle<Shader> = uuid_handle!("5d0e7c21-9a43-4b8e-b6f1-2c84e09a7d36");

const WEATHER_HEAD_SRC: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
    pbr_functions::alpha_discard,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    mesh_view_bindings::{view, globals},
    mesh_view_bindings as view_bindings,
    mesh_view_types,
    shadows,
    view_transformations,
    pbr_fragment::nd_macro,
}
"#;

/// The weathering itself: hashes, noise, the wall and the ground looks.
/// Kept apart from the entry point so a test can validate it with naga.
pub(super) const WEATHER_FN_SRC: &str = r#"
struct WeatherParams {
    grime: vec4<f32>,
    moss: vec4<f32>,
    weeds: vec4<f32>,
    surface: vec4<f32>,
    street: vec4<f32>,
    stain: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> weather: WeatherParams;
@group(#{MATERIAL_BIND_GROUP}) @binding(114) var stain_map: texture_2d<f32>;

// A cheap 2D hash in 0..1 (no sines: steady at a city's coordinates).
fn w_hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

// Smooth value noise in 0..1, lattice spacing 1.
fn w_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let s = f * f * (3.0 - 2.0 * f);
    let a = w_hash(i);
    let b = w_hash(i + vec2(1.0, 0.0));
    let c = w_hash(i + vec2(0.0, 1.0));
    let d = w_hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// [r45-crew] How poisoned the ground is at p, 0 clean to 1, blended between
// the middles of the cells as the city's own `Contamination::at`.
fn stain_at(p: vec2<f32>) -> f32 {
    let q = (p + weather.stain.x) / weather.stain.y - 0.5;
    let i = vec2<i32>(floor(q));
    let f = q - floor(q);
    let last = vec2<i32>(textureDimensions(stain_map)) - 1;
    let lo = clamp(i, vec2(0), last);
    let hi = clamp(i + 1, vec2(0), last);
    let near_ = mix(textureLoad(stain_map, lo, 0).r, textureLoad(stain_map, vec2(hi.x, lo.y), 0).r, f.x);
    let far_ = mix(textureLoad(stain_map, vec2(lo.x, hi.y), 0).r, textureLoad(stain_map, hi, 0).r, f.x);
    return mix(near_, far_, f.y);
}

// [r45-crew] Poisoned ground on what faces up by `up`: a sickly yellow-green
// where it is light, a dead brown where it is bad, in ragged blotches.
fn stained(base: vec3<f32>, p: vec2<f32>, up: f32) -> vec3<f32> {
    let takes = weather.stain.z * smoothstep(0.35, 0.65, up);
    if weather.stain.x <= 0.0 || takes <= 0.0 {
        return base;
    }
    let warp = vec2(w_noise(p * 0.06 + 2.7), w_noise(p * 0.06 + 11.9)) - 0.5;
    let t = stain_at(p + warp * 24.0);
    if t < 0.01 {
        return base;
    }
    let blot = w_noise(p * 0.07 + 5.1) * 0.6 + w_noise(p * 0.31 + 1.3) * 0.4;
    let k = clamp(t * (0.4 + 1.2 * blot), 0.0, 1.0);
    let sick = mix(vec3(0.3, 0.34, 0.08), vec3(0.24, 0.2, 0.06), min(k / 0.4, 1.0));
    let rgb = mix(sick, vec3(0.12, 0.08, 0.04), max(k - 0.4, 0.0) / 0.6);
    return mix(base, rgb, min(0.05 + 0.5 * k, 0.5) * smoothstep(0.01, 0.07, k) * takes);
}

// How much of the fine detail shows at this distance: all of it close
// up, none from far off (where it would only shimmer).
fn w_near(world: vec3<f32>, eye: vec3<f32>) -> f32 {
    return 1.0 - smoothstep(120.0, 650.0, distance(world, eye));
}

// A wall standing on ground at `ground` (world y), worn `wear`. `ao` is
// the ambient occlusion here (1 open, 0 shut in). Returns the colour.
fn weather_wall(base: vec3<f32>, world: vec3<f32>, n: vec3<f32>, wear_in: f32, ground: f32, ao: f32, near: f32) -> vec3<f32> {
    let wear = clamp(wear_in * weather.surface.x * weather.grime.a, 0.0, 1.5);
    if wear <= 0.001 {
        return base;
    }
    // How much of it shows: quick to take hold, full from about 0.55.
    let wk = min(wear * 1.8, 1.0);
    let h = world.y - ground;
    let upright = 1.0 - abs(n.y);
    let roof = smoothstep(0.6, 0.9, n.y);
    // Along the wall, for streaks and the band's ragged top.
    let t = normalize(vec2(-n.z, n.x) + vec2(1e-4, 0.0));
    let u = dot(world.xz, t);
    let big = w_noise(vec2(u * 0.13, h * 0.11) + world.xz * 0.02);
    // Grime band at the foot: splash-back and soil, ragged at its top.
    let band_h = 0.3 + 1.0 * wear;
    let rag = (w_noise(vec2(u * 1.9, 3.1)) - 0.5) * 0.45 * band_h;
    let band = (1.0 - smoothstep(0.0, band_h, h + rag)) * upright;
    // Rain streaks under each storey's sill line, in narrow columns.
    let storey = weather.surface.y;
    let below = fract((0.95 - h) / storey) * storey;
    let lane = floor((h - 0.95) / storey);
    // [r14-photofix] Each storey of each building its own: the columns, how
    // far they run and how dark they are vary by storey and by where the
    // wall stands (a 23 m cell, about a building), so the streaks do not
    // repeat floor after floor (photo report 2026-11-22, finding 11).
    let site = w_hash(floor(world.xz / 23.0) + vec2(lane * 3.7, 11.0));
    let col = smoothstep(0.55, 0.85, w_noise(vec2(u * 2.6 + site * 17.0, lane * 7.31)));
    let len = (0.35 + 1.8 * wear) * (0.45 + 1.1 * site);
    let streak = col * (0.35 + 0.65 * w_hash(vec2(floor(u * 1.3), lane + site * 5.0))) * exp(-below / len) * step(1.6, h) * upright * near;
    // Corners and recesses: where the occlusion is, the dirt is.
    let corner = clamp((1.0 - ao) * 1.6, 0.0, 1.0);
    // Blotchy staining over the whole face, broad and faint.
    let stain = (big - 0.45) * 0.5 * near;
    let dirt = clamp(band * (0.75 + 0.2 * wk) + streak * 0.7 + corner * 0.6 + max(stain, 0.0) * (0.45 + 0.35 * roof), 0.0, 0.92) * wk;
    var c = mix(base, weather.grime.rgb, dirt);
    // Damp and moss: low on the shaded (north, -z) side, patchy; on old
    // roofs in patches; rising damp a little everywhere at the foot.
    let damp = weather.moss.a;
    if damp > 0.001 {
        let shade = smoothstep(0.1, 0.85, -n.z) * upright;
        let low = 1.0 - smoothstep(0.0, 1.2 + 2.6 * wear, h);
        let patchy = smoothstep(0.42, 0.78, w_noise(world.xz * 0.9 + vec2(0.0, h * 1.4)) * 0.7 + big * 0.3);
        let wet = damp * wk * (shade * low + 0.35 * band);
        c *= 1.0 - 0.35 * wet;
        let moss = damp * wk * patchy * (shade * low * 0.8 + roof * 0.45 * smoothstep(0.35, 0.8, wear)) * (0.4 + 0.6 * near) * weather.surface.z;
        c = mix(c, weather.moss.rgb, clamp(moss, 0.0, 0.85));
    }
    return c;
}

// Ground `packed` in from a soft edge (`weathering::pack_edge`), worn
// `wear`. Returns the colour.
fn weather_ground(base: vec3<f32>, world: vec3<f32>, wear_in: f32, packed: f32, ao: f32, near: f32) -> vec3<f32> {
    let wear = clamp(wear_in * weather.surface.x * weather.grime.a, 0.0, 1.5);
    if wear <= 0.001 {
        return base;
    }
    let wk = min(wear * 1.5, 1.0);
    let k = floor(packed / 16.0);
    let span = k / 10.0;
    let d = packed - 16.0 * k - 0.5;
    let p = world.xz;
    let rag = w_noise(p * 2.3) * 0.6 + w_noise(p * 6.7) * 0.4;
    // Weeds creep in clumps along the edge, further the more neglected.
    // [r14-photofix] In tufts hugging the edge (most within 30-60 cm),
    // patchy, a grey-green, and fewer in the cold: a band up to 1.9 m
    // deep of saturated green, cut off hard where a shop's step met the
    // pavement, read as paint (photo report 2026-11-22, finding 10).
    let growth = weather.weeds.a * weather.surface.z;
    let clump = smoothstep(0.25, 0.8, w_noise(p * 0.42 + vec2(5.3, 1.7)));
    let reach = (0.12 + 0.45 * wk) * (0.35 + 1.15 * clump);
    let patchy_w = smoothstep(0.3, 0.7, w_noise(p * 3.1 + vec2(4.4, 0.9)));
    let weeds = (1.0 - smoothstep(0.0, reach, d + (rag - 0.5) * 0.3)) * growth * (0.35 + 0.65 * patchy_w);
    let tuft = 0.55 + 0.6 * w_noise(p * 11.0);
    let lum = dot(weather.weeds.rgb, vec3(0.2126, 0.7152, 0.0722));
    let weed_rgb = mix(vec3(lum, lum, lum * 0.9), weather.weeds.rgb, 0.55);
    // Soil washed over the very edge, and grime along the hard edge
    // across (the kerb), in the gutter of the slabs.
    let soil = (1.0 - smoothstep(0.0, 0.2 + 0.45 * wk, d + (rag - 0.5) * 0.15)) * wk;
    let front = select(99.0, span - d, span > 0.05);
    let gutter = (1.0 - smoothstep(0.0, 0.18 + 0.25 * wk, front + (rag - 0.5) * 0.08)) * wk;
    // Patched slabs, cracks (contours of a noise), dirt in the corners.
    let pn = w_noise(p * 0.55 + vec2(17.3, 4.1));
    let patched = smoothstep(0.80 - 0.2 * wk, 0.83 - 0.2 * wk, pn) * wk;
    // [r14-photofix] The contour of a warped noise: unwarped, it ringed the
    // lattice points in little closed loops (hearts) on a grid.
    let warp = vec2(w_noise(p * 0.31 + vec2(7.1, 2.3)), w_noise(p * 0.31 + vec2(1.9, 8.4))) * 1.6;
    let crack = (1.0 - smoothstep(0.0, 0.03, abs(w_noise(p * 1.15 + warp + vec2(3.7, 9.2)) - 0.5))) * smoothstep(0.4, 0.85, w_noise(p * 0.27)) * smoothstep(0.45, 0.6, w_noise(p * 4.3 + vec2(2.2, 0.7))) * wk * near;
    let corner = clamp((1.0 - ao) * 1.6, 0.0, 1.0) * min(wk + 0.2, 1.0);
    var c = base;
    c = mix(c, c * vec3(0.74, 0.73, 0.72), patched * 0.8);
    c = mix(c, weather.grime.rgb, clamp(soil * 0.55 + gutter * 0.6 + corner * 0.5 + crack * 0.6, 0.0, 0.9));
    c = mix(c, weed_rgb * tuft, clamp(weeds * 0.8 + crack * growth * 0.25, 0.0, 0.85));
    return c;
}

// [r36-tex] The open ground (terrain and lot ground: the Dirt surface) blends
// real texture sets in place of its one dirt texture: wild grass and mown
// lawn where the ground is green (patchy between the two, so a field is not
// one flat green), packed earth where it is brown, gravel where grey, sand
// where pale and warm, rock on slopes over about 40 degrees (projected from
// the side), each set's height deciding who wins at the edges (a height
// blend, not a smear). The vertex colour still sets the hue; the sets give
// the grain, the bumps and the roughness. Layers in `GROUND_SETS` order.
struct GroundParams {
    tiles_a: vec4<f32>,
    tiles_b: vec4<f32>,
    near: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var ground_albedo: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var ground_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var ground_normal: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var ground_orm: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var<uniform> ground: GroundParams;

struct Ground {
    // The blended colour multiplier (about 1 on average), the world-space
    // bend of the normal, roughness and occlusion.
    albedo: vec3<f32>,
    bend: vec3<f32>,
    rough: f32,
    ao: f32,
}

fn g_tile(k: i32) -> f32 {
    if k < 4 {
        return ground.tiles_a[k];
    }
    return ground.tiles_b[k - 4];
}

struct GLayer {
    alb: vec3<f32>,
    orm: vec3<f32>,
    bend: vec3<f32>,
}

// One ground set sampled: in plan (x, -z), or the rock (layer 3) from the
// side; its normal as a bend in world space.
fn g_sample(k: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, ruv: vec2<f32>, rdx: vec2<f32>, rdy: vec2<f32>, r_axis: vec3<f32>) -> GLayer {
    let s = 1.0 / g_tile(k);
    var q = uv * s;
    var gx = dx * s;
    var gy = dy * s;
    var t_axis = vec3(1.0, 0.0, 0.0);
    var b_axis = vec3(0.0, 0.0, 1.0);
    if k == 3 {
        q = ruv * s;
        gx = rdx * s;
        gy = rdy * s;
        t_axis = r_axis;
        b_axis = vec3(0.0, -1.0, 0.0);
    }
    var o: GLayer;
    o.alb = textureSampleGrad(ground_albedo, ground_sampler, q, k, gx, gy).rgb;
    o.orm = textureSampleGrad(ground_orm, ground_sampler, q, k, gx, gy).rgb;
    let nxy = textureSampleGrad(ground_normal, ground_sampler, q, k, gx, gy).rg * 2.0 - 1.0;
    o.bend = t_axis * nxy.x + b_axis * nxy.y;
    return o;
}

// [r36-ground] A colour's hue in degrees (0 red, 60 yellow, 120 green).
fn g_hue(c: vec3<f32>, hi: f32, lo: f32) -> f32 {
    let d = max(hi - lo, 1e-5);
    var h = 0.0;
    if hi == c.r {
        h = (c.g - c.b) / d;
        if h < 0.0 {
            h += 6.0;
        }
    } else if hi == c.g {
        h = (c.b - c.r) / d + 2.0;
    } else {
        h = (c.r - c.g) / d + 4.0;
    }
    return h * 60.0;
}

// [r43-land] The open country drawn from above (`wild_ground::WildMap`): one
// picture over the map, one out to the horizon, crossing over near the first
// one's edge.
struct LandParams {
    place: vec4<f32>,
    haze: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var<uniform> land: LandParams;
@group(#{MATERIAL_BIND_GROUP}) @binding(108) var land_color: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(109) var land_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(110) var land_shape: texture_2d_array<f32>;

struct Land {
    // The ground's color, its normal bent by the relief, how open to the
    // sky it lies and how much of it is rock.
    rgb: vec3<f32>,
    n: vec3<f32>,
    open: f32,
    rock: f32,
}

fn land_at(vcol: vec3<f32>, world: vec3<f32>, n: vec3<f32>) -> Land {
    var out: Land;
    out.rgb = vcol;
    out.n = n;
    out.open = 1.0;
    out.rock = 0.0;
    let dx = dpdx(world.xz);
    let dy = dpdy(world.xz);
    if land.place.x <= 0.0 {
        return out;
    }
    let out_there = smoothstep(land.place.x - 420.0, land.place.x - 60.0, max(abs(world.x), abs(world.z)));
    var c = vec4(0.0);
    var s = vec4(0.0);
    if out_there < 1.0 {
        let k = 0.5 / land.place.x;
        c = textureSampleGrad(land_color, land_sampler, world.xz * k + 0.5, 0, dx * k, dy * k);
        s = textureSampleGrad(land_shape, land_sampler, world.xz * k + 0.5, 0, dx * k, dy * k);
    }
    if out_there > 0.0 {
        let k = 0.5 / land.place.y;
        c = mix(c, textureSampleGrad(land_color, land_sampler, world.xz * k + 0.5, 1, dx * k, dy * k), out_there);
        s = mix(s, textureSampleGrad(land_shape, land_sampler, world.xz * k + 0.5, 1, dx * k, dy * k), out_there);
    }
    // The pictures know the natural land; ground the city leveled keeps no
    // rock face and no gully: they show by the slope the ground is drawn at.
    let steep = length(n.xz) / max(n.y, 0.05);
    let own = c.a * mix(1.0, smoothstep(0.08, 0.26, steep), s.a);
    out.rgb = mix(vcol, c.rgb, own);
    out.rock = s.a * own;
    let cut = smoothstep(0.03, 0.13, steep);
    let rise = (s.rg * 2.0 - 1.0) * land.place.w * cut;
    out.n = normalize(n - vec3(rise.x, 0.0, rise.y) * max(n.y, 0.05));
    out.open = mix(1.0, s.b, cut);
    // A wall by the water, where the pictures give way to the bank's own
    // colors: stone, not grass hanging down it.
    let wall = smoothstep(0.75, 1.3, steep) * (1.0 - own);
    out.rgb = mix(out.rgb, dot(out.rgb, vec3(0.2126, 0.7152, 0.0722)) * vec3(1.12, 1.0, 0.86), wall * 0.85);
    out.rock = max(out.rock, wall);
    return out;
}

// [r43-land] How much of the land's own light at `world` stands out of the
// haze: none at a mountain's foot, which meets the haze's color, more with
// height (haze lies low), less the farther off.
fn land_clear(world: vec3<f32>, eye: vec3<f32>) -> f32 {
    let up = world.y - land.place.z;
    return land.haze.x * 0.62 * smoothstep(25.0, 420.0, up) * exp(-distance(world, eye) / 16000.0);
}

// [r44-ground] The rock face from 50 m to 2 km off, where the rock set's own
// grain (3 m) has mipped away: the same picture laid from the side at larger
// sizes, the next size taking over as one gets too fine. Its color around 1.
const CLIFF_REACH: f32 = 2200.0;
fn g_cliff(rock: f32, world: vec3<f32>, n: vec3<f32>, away: f32) -> GLayer {
    var o: GLayer;
    o.alb = vec3(1.0);
    o.orm = vec3(1.0, 0.9, 0.5);
    o.bend = vec3(0.0);
    let show = rock * smoothstep(25.0, 90.0, away) * (1.0 - smoothstep(CLIFF_REACH * 0.6, CLIFF_REACH, away));
    let dxw = dpdx(world);
    let dyw = dpdy(world);
    if show <= 0.01 {
        return o;
    }
    // 11 m at 90 m off, twice that at twice the way, in whole steps.
    let step = clamp(log2(max(away, 1.0) / 90.0), 0.0, 4.0);
    let size = 11.0 * exp2(floor(step));
    let next = smoothstep(0.55, 1.0, fract(step));
    // From the side the slope faces, both where it faces between the two.
    let turn = smoothstep(0.4, 0.6, abs(n.x) / max(abs(n.x) + abs(n.z), 1e-4));
    var alb = vec3(0.0);
    var bend = vec3(0.0);
    for (var k = 0; k < 4; k++) {
        let by_x = (k & 1) == 1;
        let big = k > 1;
        let part = select(1.0 - turn, turn, by_x) * select(1.0 - next, next, big);
        if part <= 0.01 {
            continue;
        }
        let s = 1.0 / (size * select(1.0, 2.0, big));
        let q = select(world.xy, world.zy, by_x) * s;
        let gx = select(dxw.xy, dxw.zy, by_x) * s;
        let gy = select(dyw.xy, dyw.zy, by_x) * s;
        alb += part * textureSampleGrad(ground_albedo, ground_sampler, q, 3, gx, gy).rgb;
        let b = textureSampleGrad(ground_normal, ground_sampler, q, 3, gx, gy).rg * 2.0 - 1.0;
        bend += part * (select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), by_x) * b.x - vec3(0.0, b.y, 0.0));
    }
    o.alb = mix(vec3(1.0), alb * 2.0, show);
    o.bend = bend * show;
    return o;
}

// [r44-ground] The normal to light the ground with, turned out of the sun
// where the ground as drawn (`own`, its smooth normal) turns away from it.
// The normal it is shaded with is finer than the mesh (the pictures' gullies)
// or smoother (held level by the streets), so it could face a sun its whole
// triangle turned its back on: the triangle's own shadow then stood on a lit
// slope as a dark block 8 m wide. Level ground keeps all its light.
fn sun_leaves(n: vec3<f32>, own: vec3<f32>, to: vec3<f32>) -> vec3<f32> {
    let lit = dot(n, to);
    if lit <= 0.0 || to.y <= 0.0 {
        return n;
    }
    let full = clamp(to.y, 0.02, 0.45);
    let left = smoothstep(full * 0.3, full, dot(own, to));
    return normalize(n - to * lit * (1.0 - left));
}

fn ground_blend(vcol: vec3<f32>, world: vec3<f32>, n: vec3<f32>, kind: f32, bare: f32, eye: vec3<f32>) -> Ground {
    let lum = dot(vcol, vec3(0.2126, 0.7152, 0.0722));
    let hi = max(vcol.r, max(vcol.g, vcol.b));
    let lo = min(vcol.r, min(vcol.g, vcol.b));
    let sat = (hi - lo) / max(hi, 1e-3);
    // [r36-ground] (review r36-tex 3) Green by hue, from olive and dry grass
    // (about 50 degrees) to blue-green, once there is a little colour: the
    // old test (green over the mean of red and blue, x2.2) sent a dull,
    // greyed verge to gravel or earth. Earth (about 30 degrees) and sand
    // (40) stay out. A lawn counts as green unless it reads as snow (pale and
    // grey, as `climate::snow_cover` leaves it; `ground_detail::is_snow` is
    // the same test) or has gone brown (its hue under ~35 degrees).
    let hue = g_hue(vcol, hi, lo);
    let by_hue = smoothstep(42.0, 58.0, hue) * (1.0 - smoothstep(165.0, 190.0, hue)) * smoothstep(0.05, 0.13, sat);
    let snowy = smoothstep(0.42, 0.55, lum) * (1.0 - smoothstep(0.12, 0.25, sat));
    let lawn = smoothstep(28.0, 40.0, hue) * (1.0 - smoothstep(165.0, 190.0, hue)) * (1.0 - snowy);
    let green = select(by_hue, max(by_hue * (1.0 - snowy), lawn), kind > 1.5 && kind < 2.5);
    let warm = clamp((vcol.r - vcol.b) / max(lum, 0.02), 0.0, 1.0);
    let slope = 1.0 - clamp(n.y, 0.0, 1.0);
    let rock = max(smoothstep(0.22, 0.42, slope), smoothstep(0.35, 0.75, bare));
    let flat = 1.0 - rock;
    let sand = smoothstep(0.3, 0.5, lum) * smoothstep(0.3, 0.7, warm) * (1.0 - green);
    let grey = (1.0 - smoothstep(0.06, 0.22, sat)) * (1.0 - green) * (1.0 - smoothstep(0.5, 0.7, lum));
    // Wild grass and lawn in patches tens of metres across.
    let patchy = smoothstep(0.3, 0.7, w_noise(world.xz * 0.045 + vec2(2.3, 5.1)) * 0.75 + w_noise(world.xz * 0.21 + vec2(7.7, 0.4)) * 0.25);
    // A mown lawn is mostly lawn, with rougher grass and worn, bare
    // patches here and there; open ground is wild grass with some lawn.
    let mown = select(0.0, 1.0, kind > 1.5 && kind < 2.5);
    let worn = smoothstep(0.72, 0.9, w_noise(world.xz * 0.13 + vec2(4.4, 9.1))) * mown;
    var w: array<f32, 6>;
    w[0] = green * flat * mix(0.3 + 0.7 * patchy, 0.25 * patchy, mown);
    w[5] = green * flat * mix(0.7 * (1.0 - patchy), 1.0, mown);
    w[3] = rock;
    w[4] = sand * flat;
    w[2] = grey * flat * 0.8;
    w[1] = max(0.0, 1.0 - green - sand - grey * 0.8) * flat + 0.04 + worn * 0.7;
    // Warp the ground a little (metres) so no set lines up with its repeat.
    let p = world.xz + (vec2(w_noise(world.xz * 0.09 + vec2(1.3, 8.1)), w_noise(world.xz * 0.09 + vec2(6.2, 3.3))) - 0.5) * 1.6;
    let uv = vec2(p.x, -p.y);
    let dx = dpdx(vec2(world.x, -world.z));
    let dy = dpdy(vec2(world.x, -world.z));
    // Rock from the side: along whichever axis the slope faces more.
    let side_x = abs(n.x) > abs(n.z);
    let away = distance(world, eye);
    let cliff = g_cliff(rock, world, n, away);
    let ruv = vec2(select(world.x, world.z, side_x), world.y);
    let rdx = dpdx(ruv);
    let rdy = dpdy(ruv);
    let r_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), side_x);
    // Only the two strongest sets are sampled, and only within ground.near.x
    // metres of the eye (by quality tier, `weathering::ground_near`): further off their grain has mipped away to their
    // mean (stored at 0.5), so the ground takes the mean and its tone.
    var i1 = 0;
    var i2 = 1;
    if w[1] > w[0] {
        i1 = 1;
        i2 = 0;
    }
    for (var k = 2; k < 6; k++) {
        if w[k] > w[i1] {
            i2 = i1;
            i1 = k;
        } else if w[k] > w[i2] {
            i2 = k;
        }
    }
    var out: Ground;
    out.albedo = vec3(1.0);
    out.bend = vec3(0.0);
    out.rough = 0.9;
    out.ao = 1.0;
    let fade = 1.0 - smoothstep(ground.near.x * 0.7, ground.near.x, away);
    if fade > 0.0 {
        let a = g_sample(i1, uv, dx, dy, ruv, rdx, rdy, r_axis);
        var b = a;
        var sb = -1.0;
        if w[i2] > 0.02 {
            b = g_sample(i2, uv, dx, dy, ruv, rdx, rdy, r_axis);
            sb = w[i2] + b.orm.b * 0.5;
        }
        // Height blend: the higher set wins at the edges.
        let sa = w[i1] + a.orm.b * 0.5;
        let top = max(sa, sb);
        let fa = max(sa - top + 0.22, 0.0);
        let fb = max(sb - top + 0.22, 0.0);
        let inv = 1.0 / max(fa + fb, 1e-4);
        out.albedo = mix(vec3(1.0), (a.alb * fa + b.alb * fb) * inv * 2.0, fade);
        out.bend = (a.bend * fa + b.bend * fb) * inv * fade;
        out.rough = mix(0.9, (a.orm.g * fa + b.orm.g * fb) * inv, fade);
        out.ao = mix(1.0, (a.orm.r * fa + b.orm.r * fb) * inv, fade);
    }
    out.albedo *= cliff.alb;
    out.bend += cliff.bend;
    // Lush and dry patches (a few metres and a metre across): the texture's
    // own grain is gone a few dozen metres off, so the tone carries the
    // grass from there; bare ground varies lighter and darker.
    let t1 = w_noise(world.xz * 0.31 + vec2(3.3, 1.1));
    let t2 = w_noise(world.xz * 1.27 + vec2(8.8, 2.6));
    let tone = clamp(t1 * 0.7 + t2 * 0.3, 0.0, 1.0);
    let veg = mix(vec3(0.74, 0.88, 0.72), vec3(1.2, 1.12, 0.8), smoothstep(0.2, 0.8, tone));
    out.albedo *= mix(vec3(0.86 + 0.28 * tone), veg, green);
    // [r36-ground] (review 9) A mown lawn's stripes, 0.9 m bands one way or
    // the other in each ~28 m plot: the grain the near detail gives is gone
    // from 60-80 m up, the stripes still read there; fading where a band is
    // finer than a couple of pixels.
    let plot = floor((world.xz + vec2(w_noise(world.xz * 0.05), w_noise(world.xz * 0.05 + vec2(3.0, 7.0))) * 6.0) / 28.0);
    let across = select(world.x, world.z, w_noise(plot * 1.37 + vec2(0.5, 0.5)) > 0.5) / 0.9;
    let band = clamp(sin(across * 3.14159) * 2.5, -1.0, 1.0);
    let stripe_k = 0.075 * mown * green * (1.0 - snowy) * (1.0 - smoothstep(0.25, 0.6, fwidth(across)));
    out.albedo *= 1.0 + band * stripe_k;
    // Snow and slush: the white wants its own smoothness, not grass blades.
    let snow = smoothstep(0.55, 0.8, lum) * (1.0 - smoothstep(0.05, 0.2, sat));
    out.albedo = mix(out.albedo, vec3(1.0), snow * 0.8);
    out.bend *= 1.0 - snow * 0.7;
    return out;
}

// [r42-look] The street's light on a wall at `world`, its ground at
// `aux.y`: from below, so strongest at the foot and under what juts out,
// fading up the facade to the glow of the whole city's streets; in pools
// along the street, not one even wash; none on a roof.
fn street_on_wall(world: vec3<f32>, n: vec3<f32>, aux: vec2<f32>) -> vec3<f32> {
    if aux.x <= 0.0 || weather.street.r <= 0.0 {
        return vec3(0.0);
    }
    let h = max(world.y - aux.y, 0.0);
    let t = normalize(vec2(-n.z, n.x) + vec2(1e-4, 0.0));
    let along = w_noise(vec2(dot(world.xz, t) * 0.07, 2.7) + floor(world.xz / 60.0));
    let pools = mix(0.55 + 0.9 * along, 1.0, smoothstep(4.0, 30.0, h));
    let rise = 0.84 * exp(-h / 15.0) + 0.16 * exp(-h / 90.0);
    return weather.street.rgb * rise * pools * smoothstep(0.75, 0.1, n.y);
}

fn weather_color(base: vec3<f32>, world: vec3<f32>, n: vec3<f32>, aux: vec2<f32>, ao: f32, eye: vec3<f32>) -> vec3<f32> {
    if aux.x == 0.0 {
        return base;
    }
    let near = w_near(world, eye);
    if aux.x > 0.0 {
        return weather_wall(base, world, n, aux.x, aux.y, ao, near);
    }
    return weather_ground(base, world, -aux.x, aux.y, ao, near);
}
"#;

pub(super) const WEATHER_MAIN_SRC: &str = r#"
#ifdef DISTANCE_FOG
// The sun's glow in the haze in front of a far slope that lies in shade. The
// haze takes the glow away wherever its last point is shaded, right close up
// (shafts between towers) but not out here: the air in front of the slope is
// lit, and the shaded slopes toward a low sun stood in the glow as flat gray
// shards. This gives it back over 250 to 900 m.
fn haze_glow(world: vec4<f32>, frag: vec2<f32>) -> vec3<f32> {
    let fog = view_bindings::fog;
    let to = world.xyz - view.world_position;
    let dist = length(to);
    let far = smoothstep(250.0, 900.0, dist);
    if far <= 0.0 || fog.directional_light_color.a <= 0.0 {
        return vec3(0.0);
    }
    let dir = to / dist;
    let view_z = view_transformations::position_world_to_view(world.xyz).z;
    var glow = vec3(0.0);
    for (var i = 0u; i < view_bindings::lights.n_directional_lights; i++) {
        let light = view_bindings::lights.directional_lights[i];
        let k = pow(max(dot(dir, light.direction_to_light), 0.0), fog.directional_light_exponent);
        if k < 0.002 || (light.flags & mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u {
            continue;
        }
        let shade = 1.0 - shadows::fetch_directional_shadow(i, world, -dir, view_z, frag);
        glow += k * shade * light.color.rgb * view.exposure;
    }
    let haze = smoothstep(fog.be.x, max(fog.be.y, fog.be.x + 1.0), dist);
    return glow * far * haze * fog.directional_light_color.rgb * fog.directional_light_color.a;
}
#else
fn haze_glow(world: vec4<f32>, frag: vec2<f32>) -> vec3<f32> {
    return vec3(0.0);
}
#endif

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    if cut_away(in.world_position.xyz, in.position.xy, view.world_position) {
        discard;
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);
#ifdef VERTEX_COLORS
    // [r36-tex] The open ground blends its texture sets.
    if weather.surface.w > 0.5 {
        var here: Land;
        here.rgb = in.color.rgb;
        here.n = normalize(in.world_normal);
        here.open = 1.0;
        here.rock = 0.0;
        if weather.surface.w > 2.5 {
            here = land_at(in.color.rgb, in.world_position.xyz, here.n);
            pbr_input.N = here.n;
        }
        // [r43-surf] Beaches, the wash and the floor of the sea (the
        // terrain only: a lot's own ground has its second UV set), laid over
        // the country, whose pictures give way by the water.
        var shore: Shore;
        shore.rgb = here.rgb;
#ifdef VERTEX_UVS_B
        let lot = weather.surface.w < 2.5;
#else
        let lot = false;
#endif
        if !lot {
            shore = shore_ground(here.rgb, in.world_position.xyz, here.n, view.world_position, globals.time);
        }
        let g = ground_blend(shore.rgb, in.world_position.xyz, here.n, weather.surface.w, here.rock * (1.0 - shore.on), view.world_position);
        let rgb = pbr_functions::nd_plant_color(nd_macro(shore.rgb * g.albedo * GROUND_GAIN, in.world_position.xyz, here.n, GROUND_MACRO));
        pbr_input.material.base_color = vec4(rgb * mix(0.72, 1.0, here.open), pbr_input.material.base_color.a);
        pbr_input.N = normalize(pbr_input.N + g.bend);
        pbr_input.material.perceptual_roughness = g.rough;
        pbr_input.diffuse_occlusion = min(pbr_input.diffuse_occlusion, vec3(g.ao * here.open));
        // Grass and earth do not shine: a low sun laid a glare like wet stone
        // over an open field ([r45-homes] and over every lawn in town). Wet sand
        // does (the ground's own material is dull: `materials::surface_material`).
        let shiny = max(shore.wet, shore.film) * (1.0 - shore.sunk);
        pbr_input.material.perceptual_roughness = max(g.rough, 0.94);
        pbr_input.material.reflectance *= mix(1.0, 2.86, shiny);
        if shore.on > 0.0 {
            // Wet sand is darker and smoother, with the water's own skin
            // over it while the wash runs; foam is white and dull.
            var wet_rgb = pbr_input.material.base_color.rgb * mix(1.0, 0.5, shore.wet);
            wet_rgb = mix(wet_rgb, coast.shallow.rgb * 0.55, shore.film * 0.3);
            wet_rgb = mix(wet_rgb, vec3(0.7, 0.74, 0.75), shore.foam * 0.9);
            pbr_input.material.base_color = vec4(wet_rgb, pbr_input.material.base_color.a);
            pbr_input.N = normalize(pbr_input.N + shore.bend * (1.0 - shore.film));
            pbr_input.N = normalize(mix(pbr_input.N, here.n, 0.85 * max(shore.film, shore.wet * 0.6)));
            var rough = mix(pbr_input.material.perceptual_roughness, 0.42, shore.wet);
            rough = mix(rough, 0.12, shore.film);
            rough = mix(rough, 1.0, shore.sunk);
            pbr_input.material.perceptual_roughness = mix(rough, 0.85, shore.foam);
        }
#ifdef VERTEX_UVS_B
        if !lot {
            let own = vec3(in.uv_b.x, sqrt(max(1.0 - dot(in.uv_b, in.uv_b), 0.0)), in.uv_b.y);
            for (var i = 0u; i < view_bindings::lights.n_directional_lights; i++) {
                pbr_input.N = sun_leaves(pbr_input.N, own, view_bindings::lights.directional_lights[i].direction_to_light);
            }
        }
#endif
    }
#endif
    pbr_input.material.base_color = vec4(stained(pbr_input.material.base_color.rgb, in.world_position.xz, in.world_normal.y), pbr_input.material.base_color.a);
#ifdef VERTEX_UVS_B
    let ao = pbr_input.diffuse_occlusion.g;
    // (The land's second UV set is its own normal.)
    let grime = select(in.uv_b, vec2(0.0), weather.surface.w > 2.5);
    let rgb = weather_color(pbr_input.material.base_color.rgb, in.world_position.xyz, normalize(in.world_normal), grime, ao, view.world_position);
    pbr_input.material.base_color = vec4(rgb, pbr_input.material.base_color.a);
#endif
    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
#ifdef VERTEX_UVS_B
        // (Under the fog, which `main_pass_post_lighting_processing` lays.)
        let lit = pbr_input.material.base_color.rgb * pbr_input.diffuse_occlusion * street_on_wall(in.world_position.xyz, normalize(in.world_normal), grime);
        out.color = vec4(out.color.rgb + lit, out.color.a);
#endif
    } else {
        out.color = pbr_input.material.base_color;
    }
    let lit_color = out.color;
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    if weather.surface.w > 2.5 {
        out.color = vec4(out.color.rgb + haze_glow(in.world_position, in.position.xy), out.color.a);
        out.color = vec4(mix(out.color.rgb, lit_color.rgb, land_clear(in.world_position.xyz, view.world_position)), out.color.a);
    }
    return out;
}
"#;

pub(super) fn add_shader(mut shaders: ResMut<Assets<Shader>>) {
    let cut = super::cutaway::cut_wgsl(100);
    let main = format!("{WEATHER_HEAD_SRC}{cut}{}{WEATHER_FN_SRC}{}{}{}", ground_consts(), super::coast_look::coast_wgsl(111), super::coast_look::SHORE_GROUND_SRC, WEATHER_MAIN_SRC);
    let _ = shaders.insert(WEATHER_SHADER.id(), Shader::from_wgsl(main, "nd_app/weathering.wgsl"));
}

/// [r36-tex] Metres from the eye within which the ground samples its
/// texture sets (fading out over the last 30 %), by quality tier: further
/// off they have mipped to their mean, and sampling them cost a large share
/// of the GPU frame over a big city's open land (the review's fix pass: Low
/// keeps the street-level grain only, so a weak GPU does not pay for it).
pub(super) fn ground_near(tier: super::look::Quality) -> f32 {
    match tier {
        super::look::Quality::Low => 70.0,
        super::look::Quality::Medium => 150.0,
        super::look::Quality::High => 240.0,
    }
}

/// [r36-tex] The ground's brightness (its sets are stored at a mean of 0.5;
/// the blend doubles them) and macro variation, as the surfaces' own.
fn ground_consts() -> String {
    format!("const GROUND_GAIN: f32 = {:?};
const GROUND_MACRO: f32 = {:?};
", super::materials::ALBEDO_GAIN / 2.0, nd_procgen::anti_tiling(Surface::Dirt).1)
}

/// A mesh whose vertices carry the weathering channel, drawn on this
/// surface. It keeps its plain surface material (so the material swapper
/// and the cut work on it as on any mesh) and gets a [`Twin`]: the same
/// mesh with the surface's [`WeatherMaterial`]. One of the two is shown.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Weathered(pub Surface);

/// On a weathered mesh: its twin (read by the tests; the twin finds its
/// mesh through [`TwinOf`]).
#[derive(Component)]
pub(super) struct Twin(#[allow(dead_code)] Entity);

/// On a twin: the weathered mesh it stands in for (gone: the twin goes).
#[derive(Component)]
pub(super) struct TwinOf(Entity);

/// Whether the weathering is drawn: the setting (Settings, Graphics),
/// unless `ND_WEATHERING=0` turns it off for the run.
pub(super) fn env_allows() -> bool {
    std::env::var("ND_WEATHERING").map_or(true, |v| v != "0")
}

/// One weathering material per lit surface (index = `Surface::index()`;
/// none for glow), each a copy of the surface's material.
pub(super) fn make_materials(surfaces: &[Handle<StandardMaterial>], std_mats: &Assets<StandardMaterial>, weather_mats: &mut Assets<WeatherMaterial>, ground: &GroundSets) -> Vec<Option<Handle<WeatherMaterial>>> {
    Surface::ALL
        .iter()
        .zip(surfaces)
        .map(|(&s, h)| {
            let base = std_mats.get(h).filter(|_| !s.is_glow())?;
            Some(weather_mats.add(WeatherMaterial { base: twin_base(s, base), extension: Weathering::new(WeatherParams::of(nd_sim::Climate::default(), s), ground) }))
        })
        .collect()
}

/// [r43-land] The land's material: the open ground's, with the country's
/// pictures to come ([`LandPictures`]).
pub(super) fn land_material(weather: &[Option<Handle<WeatherMaterial>>], weather_mats: &mut Assets<WeatherMaterial>) -> Option<Handle<WeatherMaterial>> {
    let mut m = weather.get(Surface::Dirt.index())?.as_ref().and_then(|h| weather_mats.get(h))?.clone();
    m.extension.params.surface.w = LAND_KIND;
    Some(weather_mats.add(m))
}

/// Keep the weathering copies looking like their surfaces: a surface
/// material changed (wet streets, a reloaded look) is copied over, and the
/// climate's grime set when the city's climate changes. Nothing to do on
/// an ordinary frame.
pub(super) fn sync_weather_materials(
    sim: Res<Sim>,
    mats: Res<Materials>,
    lighting: Res<Lighting>,
    look: Res<super::sky::SkyLook>,
    stats: Res<super::RenderStats>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    std_mats: Res<Assets<StandardMaterial>>,
    mut weather_mats: ResMut<Assets<WeatherMaterial>>,
    mut climate: Local<Option<(nd_sim::Climate, i32, bool, super::look::Quality, i32)>>,
) {
    let _t = crate::frame_stats::span("sync_weather_materials");
    // [r14-photofix] And the temperature, in 2 degree steps (the green of
    // the weeds and moss follows it).
    let now = sim.world.landscape.params.climate;
    let step = (sim.world.weather.temp_c / 2.0).round() as i32;
    // [r36-tex] And the weathering setting (off: the open ground still
    // wears its twin for the blend of grass, earth and rock, without the
    // grime) and the quality tier (how far out the ground samples its sets).
    // [r42-look] And the street's light on the walls, by the hour.
    let street = street_light(look.daylight);
    let key = (now, step, lighting.weathering, stats.graphics.tier, (street.x * 1000.0) as i32);
    if *climate != Some(key) {
        *climate = Some(key);
        let land = std::iter::once((Surface::Dirt, mats.land.as_ref(), true));
        for (s, h, is_land) in Surface::ALL.iter().zip(&mats.weather).map(|(&s, h)| (s, h.as_ref(), false)).chain(land) {
            if let Some(mut m) = h.and_then(|h| weather_mats.get_mut(h)) {
                // (The stain is `grime::sync_stain`'s.)
                let stain = m.extension.params.stain;
                m.extension.params = WeatherParams { street, stain, ..WeatherParams::of_at(now, s, step as f32 * 2.0).with_grime(lighting.weathering) };
                if is_land {
                    m.extension.params.surface.w = LAND_KIND;
                }
                m.extension.ground.near.x = ground_near(stats.graphics.tier);
            }
        }
    }
    for ev in events.read() {
        let AssetEvent::Modified { id } = ev else { continue };
        let Some(k) = mats.surfaces.iter().position(|h| h.id() == *id) else { continue };
        let (Some(o), Some(Some(h))) = (std_mats.get(*id), mats.weather.get(k)) else { continue };
        let s = Surface::ALL[k];
        for h in std::iter::once(h).chain(mats.land.as_ref().filter(|_| s == Surface::Dirt)) {
            if let Some(mut m) = weather_mats.get_mut(h) {
                m.base = twin_base(s, o);
            }
        }
    }
}

/// Show the weathering: each weathered mesh gets a twin (the same mesh,
/// wearing its surface's weathering material) when it first appears, and
/// one of the two is shown: the twin in the normal view with the setting
/// on, the plain mesh otherwise (heat vision, the focus and ghost views,
/// setting off). The map view hides and restores both itself. Twins whose mesh is gone
/// go too. Nothing changes material type: an entity switched between
/// material types was specialised again every frame (300 ms frames).
#[allow(clippy::type_complexity)]
pub(super) fn apply_weathering(
    mut commands: Commands,
    lighting: Res<Lighting>,
    overlays: Res<Overlays>,
    tools: Option<Res<crate::tools::ToolState>>,
    mats: Res<Materials>,
    meshes: Res<Assets<Mesh>>,
    mut new: Query<(Entity, &Weathered, &Mesh3d, &Transform, &mut Visibility, Option<&Aabb>, Option<&VisibilityRange>, (Option<&super::far_lod::DrawnTris>, Option<&super::far_lod::LodCell>, Option<&super::far_lod::DetailShadow>), (Has<LandGround>, Has<bevy::light::NotShadowCaster>)), Without<Twin>>,
    mut plain: Query<(&Twin, &Weathered, &mut Visibility), Without<TwinOf>>,
    mut twins: Query<(Entity, &TwinOf, &mut Visibility), Without<Weathered>>,
) {
    let normal = View::wanted(&overlays, &lighting, tools.as_deref().and_then(Ghost::wanted)) == View::Normal;
    // [r36-tex] The open ground's twin shows with the setting off too (its
    // blend of grass, earth and rock; the grime is off in its params,
    // `sync_weather_materials`): else terrain wore one earth set all over.
    let view_ok = normal && !overlays.map;
    let wants = |s: Surface| view_ok && (lighting.weathering || ground_kind(s) > 0.0);
    let (show, hide) = (Visibility::Inherited, Visibility::Hidden);
    for (e, w, mesh, tf, mut vis, aabb, range, marks, (is_land, no_shadow)) in &mut new {
        let own = if is_land { mats.land.as_ref() } else { mats.weather.get(w.0.index()).and_then(|h| h.as_ref()) };
        let Some(h) = own else { continue };
        let want = wants(w.0);
        let mut t = commands.spawn((Mesh3d(mesh.0.clone()), MeshMaterial3d(h.clone()), *tf, TwinOf(e), if want { show } else { hide }));
        // Its bounds: the mesh's own (render-world meshes keep their data
        // only until uploaded, in the frame they were added).
        if let Some(b) = aabb.copied().or_else(|| meshes.get(&mesh.0).and_then(|m| m.compute_aabb())) {
            t.insert(b);
        }
        if let Some(r) = range {
            t.insert(r.clone());
        }
        // [r21-lod] Its triangles, far cell and detail shadow distance:
        // the twin is the mesh drawn.
        super::far_lod::copy_marks(&mut t, marks);
        if no_shadow {
            t.insert(bevy::light::NotShadowCaster);
        }
        let id = t.id();
        commands.entity(e).insert(Twin(id));
        if want {
            vis.set_if_neq(hide);
        }
    }
    // The map view hides every mesh itself (`mapview::hide_for_map`) and
    // brings back what it hid.
    let map = overlays.map;
    if !map {
        for (_, w, mut vis) in &mut plain {
            vis.set_if_neq(if wants(w.0) { hide } else { show });
        }
    }
    for (t, of, mut vis) in &mut twins {
        let Ok((_, w, _)) = plain.get(of.0) else {
            commands.entity(t).try_despawn();
            continue;
        };
        if !map {
            vis.set_if_neq(if wants(w.0) { show } else { hide });
        }
    }
}

/// [chase-cam] The weathering materials cut like the rest (`cutaway`).
pub(super) fn set_cut(mats: &Materials, weather_mats: &mut Assets<WeatherMaterial>, params: CutParams) {
    for h in mats.weather.iter().flatten().chain(&mats.land) {
        if let Some(mut m) = weather_mats.get_mut(h) {
            m.extension.cut = params;
        }
    }
}

/// Does this mesh carry the weathering channel (so it should wear the
/// weathering)?
pub(super) fn has_channel(data: &nd_procgen::MeshData) -> bool {
    data.aux.iter().any(|a| a[0] != 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weathering WGSL is valid: the functions with a fragment that
    /// calls them (a reserved word or a type slip would leave every
    /// building undrawn).
    #[test]
    fn the_weathering_shader_parses_and_validates() {
        let src = format!(
            "{}
@fragment fn main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{
    let a = weather_color(vec3(0.5), p.xyz, vec3(0.0, 0.0, -1.0), vec2(0.6, 1.0), 0.8, vec3(0.0));
    let b = weather_color(a, p.xyz, vec3(0.0, 1.0, 0.0), vec2(-0.5, 37.2), 1.0, vec3(0.0));
    let l = land_at(b, p.xyz, vec3(0.0, 1.0, 0.0));
    let g = ground_blend(l.rgb, p.xyz, sun_leaves(l.n, p.xyz, p.zyx), 3.0, l.rock, vec3(0.0));
    let s = street_on_wall(p.xyz, vec3(0.0, 0.0, -1.0), vec2(0.6, 1.0));
    return vec4(stained(b, p.xy, 1.0) * g.albedo * GROUND_GAIN + g.bend + s, g.rough * land_clear(p.xyz, vec3(0.0)) * l.open);
}}",
            format!("{}{WEATHER_FN_SRC}", ground_consts()).replace("#{MATERIAL_BIND_GROUP}", "2")
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
    }

    /// [r12-grime] A weathered mesh gets a twin with the weathering; the
    /// twin shows and the plain mesh hides with the setting on, the other
    /// way round with it off, and the twin goes with its mesh. Neither
    /// ever changes material type.
    #[test]
    fn twins_show_with_the_setting_and_go_with_their_mesh() {
        use bevy::render::render_resource::PrimitiveTopology;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(AssetPlugin::default());
        app.init_asset::<StandardMaterial>().init_asset::<WeatherMaterial>().init_asset::<super::super::lights::WindowMaterial>().init_asset::<Mesh>();
        app.init_resource::<Lighting>().init_resource::<Overlays>();
        app.world_mut().resource_mut::<Lighting>().weathering = true;
        let brick = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let grimy = app.world_mut().resource_mut::<Assets<WeatherMaterial>>().add(WeatherMaterial { base: StandardMaterial::default(), extension: Weathering::new(WeatherParams::default(), &GroundSets::default()) });
        let mut mats = Materials::for_test(brick.clone(), Handle::default());
        mats.weather = vec![None; Surface::ALL.len()];
        mats.weather[Surface::Brick.index()] = Some(grimy.clone());
        mats.weather[Surface::Lawn.index()] = Some(grimy.clone());
        app.insert_resource(mats);
        app.add_systems(Update, apply_weathering);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Mesh::new(PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::all()));
        let wall = app.world_mut().spawn((Mesh3d(mesh.clone()), MeshMaterial3d(brick.clone()), Transform::IDENTITY, Visibility::Inherited, Weathered(Surface::Brick))).id();
        let lawn = app.world_mut().spawn((Mesh3d(mesh.clone()), MeshMaterial3d(brick.clone()), Transform::IDENTITY, Visibility::Inherited, Weathered(Surface::Lawn))).id();
        app.update();
        app.update();
        let lawn_twin = app.world().get::<Twin>(lawn).expect("a lawn twin").0;
        let twin = app.world().get::<Twin>(wall).expect("a twin").0;
        let w = app.world();
        assert_eq!(w.get::<MeshMaterial3d<WeatherMaterial>>(twin).map(|m| m.0.clone()), Some(grimy.clone()));
        assert_eq!(w.get::<Mesh3d>(twin).map(|m| m.0.clone()), Some(mesh.clone()));
        assert_eq!(w.get::<Visibility>(twin), Some(&Visibility::Inherited));
        assert_eq!(w.get::<Visibility>(wall), Some(&Visibility::Hidden));
        // Setting off: the plain mesh shows; materials untouched.
        app.world_mut().resource_mut::<Lighting>().weathering = false;
        app.update();
        let w = app.world();
        assert_eq!(w.get::<Visibility>(twin), Some(&Visibility::Hidden));
        assert_eq!(w.get::<Visibility>(wall), Some(&Visibility::Inherited));
        assert!(w.get::<MeshMaterial3d<StandardMaterial>>(wall).is_some() && w.get::<MeshMaterial3d<WeatherMaterial>>(wall).is_none());
        // [r36-tex] The open ground keeps its twin (the texture blend).
        assert_eq!(w.get::<Visibility>(lawn_twin), Some(&Visibility::Inherited));
        assert_eq!(w.get::<Visibility>(lawn), Some(&Visibility::Hidden));
        // Heat vision wants the plain mesh even with the setting on.
        app.world_mut().resource_mut::<Lighting>().weathering = true;
        app.world_mut().resource_mut::<Lighting>().heat = true;
        app.update();
        assert_eq!(app.world().get::<Visibility>(wall), Some(&Visibility::Inherited));
        app.world_mut().resource_mut::<Lighting>().heat = false;
        app.update();
        assert_eq!(app.world().get::<Visibility>(wall), Some(&Visibility::Hidden));
        // The mesh goes: its twin follows.
        app.world_mut().despawn(wall);
        app.update();
        app.update();
        assert!(app.world().get_entity(twin).is_err());
    }

    /// The edge packing the shader unpacks round-trips, and interpolates
    /// linearly across a strip of one span.
    #[test]
    fn edge_packing_round_trips_and_interpolates() {
        use nd_procgen::weathering::{pack_edge, unpack_edge};
        for (d, span) in [(0.0, 2.6), (2.6, 2.6), (1.3, 2.6), (0.0, 0.0), (7.5, 0.0)] {
            let (d2, s2) = unpack_edge(pack_edge(d, span));
            assert!((d2 - d).abs() < 1e-3 && (s2 - span).abs() < 1e-3, "{d} {span} -> {d2} {s2}");
        }
        let (a, b) = (pack_edge(0.0, 2.6), pack_edge(2.6, 2.6));
        let (mid, _) = unpack_edge((a + b) * 0.5);
        assert!((mid - 1.3).abs() < 1e-3);
    }

    /// [r42-look] (B21) The street lights the walls by night and not by day,
    /// warm, coming on with the lamps.
    #[test]
    fn the_street_lights_the_walls_at_night() {
        assert_eq!(street_light(1.0), Vec4::ZERO);
        let (dusk, night) = (street_light(0.4), street_light(0.0));
        assert!(dusk.x > 0.0 && dusk.x < night.x);
        assert!(night.x > night.y && night.y > night.z && night.x > 0.2);
        assert!(WEATHER_MAIN_SRC.contains("street_on_wall("));
    }

    /// Ground surfaces take their wear from the channel; walls by their
    /// material; glow never gets a weathering material.
    #[test]
    fn params_follow_the_surface_and_climate() {
        let p = WeatherParams::of(nd_sim::Climate::Tropical, Surface::Brick);
        assert_eq!(p.surface.x, 1.0);
        assert!(WeatherParams::of(nd_sim::Climate::Tropical, Surface::Glass).surface.x < 0.5);
        assert_eq!(WeatherParams::of(nd_sim::Climate::Desert, Surface::Paving).surface.x, 1.0);
        assert_eq!(WeatherParams::of(nd_sim::Climate::Desert, Surface::Brick).moss.w, 0.0);
        assert!(p.moss.w > 0.5);
        // [r14-photofix] Weeds and moss lose their green in the cold.
        let warm = WeatherParams::of_at(nd_sim::Climate::Volcanic, Surface::Paving, 20.0).surface.z;
        let snow = WeatherParams::of_at(nd_sim::Climate::Volcanic, Surface::Paving, -2.0).surface.z;
        assert_eq!(warm, 1.0);
        assert!(snow < 0.5 && snow >= 0.33, "{snow}");
        // [r45-crew] Poison stains the ground, not the walls and the asphalt.
        let takes = |s| WeatherParams::of(nd_sim::Climate::Tropical, s).stain.z;
        assert_eq!((takes(Surface::Dirt), takes(Surface::Lawn), takes(Surface::Brick), takes(Surface::Asphalt)), (1.0, 1.0, 0.0, 0.0));
        assert!((0.0..0.5).contains(&takes(Surface::Paving)));
    }
}
