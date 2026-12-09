//! [r22-sky] Clouds and fog you can see (todo SK1-SK3).
//!
//! **Clouds.** One cloud layer: a flat sheet [`LAYER_RADIUS`] wide that
//! follows the camera at the cloud base, its own shader drawing a tiling
//! value-noise field ([`CLOUD_NOISE_WGSL`]) cut by the cover. The cover, the
//! height and how dark it is come from the sim's weather ([`cloud_shape`]):
//! a few fair-weather puffs high up on a clear day, broken cloud, a grey
//! overcast sheet lower down, a dark low storm deck. It drifts with the wind
//! on the scene clock (still while paused) from a start fixed by the map's
//! seed and the day, so a save loads to the same sky. From the street it is
//! the sky overhead, fading into the horizon's haze; zoomed far out the camera
//! rises above it and looks down on it, with a clearing round what the camera
//! looks at so the city stays in view. Lit by the sun (warm at dusk) and at
//! night by the city's glow from below.
//!
//! **Cloud shadows** slide over the city: the sun's shadow in the PBR shader
//! is multiplied by the same noise where the ray to the sun crosses the layer
//! (`pbr_functions_city.wgsl`, a copy of Bevy's with two marked changes). Off
//! at the Low graphics tier, and in a full overcast (the light is already
//! dimmed there).
//!
//! **Fog** (SK2, SK3): the sim's [`nd_sim::weather::Weather::fog`] (morning
//! mist on still damp nights, foggy days by climate) is drawn as a height fog
//! above the water's level, integrated along each ray in the same shader:
//! thick at street level by the water and in low ground, thinning with
//! height so towers and hills stand out of it, a veil from above. It eases in
//! and out over a few real seconds so the hourly weather never pops.
//!
//! The parameters reach Bevy's shader through the camera's `DistanceFog` in
//! its "atmospheric" mode with the fields re-purposed ([`encode_fog`]; the
//! layout is in the shader's header). Everything else that reads the fog's
//! reach goes through [`fog_range`].
//!
//! Cost: one extra transparent quad and a few noise lookups per lit
//! fragment for the shadows (measured in the r22-sky report). Graphics: Low
//! draws the layer with fewer octaves and no shadows; `ND_LOOK_OFF=clouds`
//! turns clouds and their shadows off for profiling, `ND_LOOK_OFF=mist` the
//! fog layer. The View window's weather switch hides both, like rain.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use nd_sim::weather::{Fog, Spell, Weather};

use super::look::{off, Quality};
use super::{sky, smoothstep, Lighting, RenderStats};
use crate::sim::Sim;

/// Size of one cloud cell of the noise, metres.
pub const CLOUD_SCALE: f32 = 1400.0;
/// Cells before the noise repeats (the wind offset wraps at this).
const PERIOD_CELLS: f32 = 32.0;
const PERIOD_M: f32 = CLOUD_SCALE * PERIOD_CELLS;
/// Half the side of the cloud sheet, metres (past the fog and the far
/// ground; the sky dome is further still).
pub const LAYER_RADIUS: f32 = 16_000.0;
/// Scene-clock metres per second the clouds drift per m/s of ground wind
/// (a time-lapse: the wind aloft, and slow enough to read from far out).
const DRIFT_PER_MS: f32 = 5.0;
/// Seconds (real) for the drawn fog to ease to the weather's.
const FOG_EASE_S: f32 = 3.0;
/// The fog's sun-glare exponent (`update_daylight`'s); the cover rides on
/// its fraction.
pub const GLARE_EXPONENT: f32 = 18.0;
/// Visibility (m) past which the fog layer is not drawn.
const NO_FOG_M: f32 = 20_000.0;

/// The tiling cloud noise, shared by the cloud sheet and the PBR shader's
/// cloud shadows (appended to both).
pub const CLOUD_NOISE_WGSL: &str = r#"
// [r22-sky] Tiling value noise for the clouds (`render/clouds.rs`).
fn nd_cloud_hash(p: vec2<i32>) -> f32 {
    var h = (u32(p.x) * 0x8da6b343u) ^ (u32(p.y) * 0xd8163841u);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    h = h ^ (h >> 15u);
    return f32(h & 0xffffffu) / 16777215.0;
}

fn nd_cloud_vnoise(p: vec2<f32>, period: i32) -> f32 {
    let fl = floor(p);
    let f = p - fl;
    let u = f * f * (3.0 - 2.0 * f);
    let i = vec2<i32>(fl);
    let i0 = ((i % period) + vec2<i32>(period)) % period;
    let i1 = (i0 + vec2<i32>(1)) % period;
    let a = nd_cloud_hash(i0);
    let b = nd_cloud_hash(vec2<i32>(i1.x, i0.y));
    let c = nd_cloud_hash(vec2<i32>(i0.x, i1.y));
    let d = nd_cloud_hash(i1);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn nd_cloud_noise(xz: vec2<f32>, off: vec2<f32>, octaves: i32) -> f32 {
    var p = (xz + off) / CLOUD_SCALE_M;
    var amp = 0.5;
    var sum = 0.0;
    var norm = 0.0;
    var period = CLOUD_PERIOD_CELLS;
    for (var o = 0; o < octaves; o = o + 1) {
        sum += amp * nd_cloud_vnoise(p, period);
        norm += amp;
        p = p * 2.03;
        period = period * 2;
        amp = amp * 0.5;
    }
    return sum / max(norm, 1e-4);
}

// How much cloud at `xz` for a cover of `cover` (0..1): puffs, broken
// cloud, a sheet.
fn nd_cloud_density(xz: vec2<f32>, off: vec2<f32>, cover: f32, octaves: i32) -> f32 {
    if cover <= 0.01 {
        return 0.0;
    }
    let n = nd_cloud_noise(xz, off, octaves);
    let t = mix(0.7, 0.3, cover);
    return max(smoothstep(t, t + 0.16, n), smoothstep(0.8, 0.97, cover) * (0.8 + 0.2 * n));
}
"#;

/// The noise with its constants filled in.
fn noise_src() -> String {
    // p * 2.03 per octave (not 2) keeps the octaves' lattices from lining
    // up; the period still wraps since the offset is wrapped at the base
    // period and the sheet's own coordinates are bounded.
    CLOUD_NOISE_WGSL.replace("CLOUD_SCALE_M", &format!("{CLOUD_SCALE:.1}")).replace("CLOUD_PERIOD_CELLS", &format!("{}", PERIOD_CELLS as i32))
}

/// What the clouds are like for a weather.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudShape {
    /// Share of the sky covered, `0..1` (the sim's cloud).
    pub cover: f32,
    /// Cloud base, metres above the water.
    pub height: f32,
    /// How grey and heavy, `0..1` (overcast, rain, a storm).
    pub dark: f32,
    /// How deep their shadows on the city, `0..0.99`.
    pub shadow: f32,
}

/// The clouds for the sim's weather: fair-weather puffs at about 850 m (a
/// camera zoomed out looks down on them), lower and greyer as the sky
/// fills, a dark storm deck at about 400 m.
pub fn cloud_shape(w: &Weather) -> CloudShape {
    let cover = w.cloud.clamp(0.0, 1.0);
    let storm = if w.spell == Spell::Storm { smoothstep(0.45, 0.8, cover) } else { 0.0 };
    let filling = smoothstep(0.45, 0.85, cover);
    let height = 850.0 - 250.0 * filling - 200.0 * storm;
    let dark = (0.55 * smoothstep(0.55, 1.0, cover) + 0.4 * storm).min(0.9);
    // Deepest under broken cloud; in a full overcast the light is already flat.
    let shadow = 0.6 * smoothstep(0.05, 0.3, cover) * (1.0 - smoothstep(0.8, 0.97, cover));
    CloudShape { cover, height, dark, shadow }
}

/// The fog drawn now: the sim's, a remote override, or none with the
/// weather hidden.
pub fn fog_shown(w: &nd_sim::World, lighting: &Lighting) -> Option<Fog> {
    if !lighting.show_weather {
        return None;
    }
    match lighting.fog_override {
        Some(f) => f,
        None => w.weather.fog(w.clock.tick, w.landscape.params.seed),
    }
}

/// [r22-sky] A fog the remote API can force for a look (`set_weather fog`).
pub fn fog_preset(name: &str) -> Option<Option<Option<Fog>>> {
    match name {
        "auto" => Some(None),
        "none" | "clear" => Some(Some(None)),
        "mist" => Some(Some(Some(Fog { visibility_m: 900.0, depth_m: 12.0, fog_day: false }))),
        "fog" | "thick" => Some(Some(Some(Fog { visibility_m: 320.0, depth_m: 60.0, fog_day: true }))),
        _ => None,
    }
}

/// The height fog for a fog: density at the water (per metre: 3.9 over the
/// visibility, the 2% contrast rule) and its scale height.
pub fn mist_params(f: Option<Fog>) -> (f32, f32) {
    match f {
        Some(f) if f.visibility_m < NO_FOG_M => (3.9 / f.visibility_m.max(30.0), f.depth_m.max(1.0)),
        _ => (0.0, 10.0),
    }
}

/// What the sky is drawing now, kept between frames.
#[derive(Resource)]
pub struct CloudSky {
    /// The noise's wind offset, metres (wrapped at the period).
    pub offset: Vec2,
    pub shape: CloudShape,
    /// Shadow strength in force (0 at Low, with the weather hidden ...).
    pub shadow: f32,
    /// Height fog in force: density at the water per metre, scale height.
    pub mist: (f32, f32),
    /// The layer is drawn.
    pub shown: bool,
    /// The map the offset was started for.
    seed: Option<u64>,
}

impl Default for CloudSky {
    fn default() -> Self {
        Self { offset: Vec2::ZERO, shape: CloudShape { cover: 0.0, height: 850.0, dark: 0.0, shadow: 0.0 }, shadow: 0.0, mist: (0.0, 10.0), shown: false, seed: None }
    }
}

/// Where the clouds start for a map and day: the same sky for the same save.
pub fn start_offset(seed: u64, tick: u64) -> Vec2 {
    let a = nd_sim::hash::hash01(seed ^ 0xC10D, tick / 1440, 1);
    let b = nd_sim::hash::hash01(seed ^ 0xC10D, tick / 1440, 2);
    Vec2::new(a, b) * PERIOD_M
}

/// The city's fog for the camera, its parameters packed into an
/// "atmospheric" falloff (layout in `pbr_functions_city.wgsl`).
pub fn encode_fog(start: f32, end: f32, sky: &CloudSky) -> (FogFalloff, f32, f32) {
    let falloff = FogFalloff::Atmospheric { extinction: Vec3::new(start, end, sky.mist.0), inscattering: Vec3::new(sky.mist.1, sky.offset.x, sky.offset.y) };
    // (exponent, alpha): the sun-glare exponent (kept at the daylight's 18;
    // 0 would make Bevy's pow(0, 0) a NaN that TAA spreads over the screen)
    // plus the cover, and the cloud height + shadow strength.
    let cover = if sky.shadow > 0.0 { sky.shape.cover } else { 0.0 };
    (falloff, GLARE_EXPONENT + 0.99 * cover.clamp(0.0, 1.0), sky.shape.height.round() + sky.shadow.clamp(0.0, 0.99))
}

/// [r33-fixes] A camera fog unpacked (`encode_fog`'s layout, or a plain
/// linear fog): its linear reach and the low mist layer (density per metre
/// at the water, falling off over `mist_scale` metres up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogParts {
    pub start: f32,
    pub end: f32,
    pub mist: f32,
    pub mist_scale: f32,
}

/// [r33-fixes] (r31 review (s)) The one place `encode_fog`'s packing is
/// read back (`fog_range`, `far::FogCurve`); `None` for a fog the city
/// does not use.
pub fn decode_fog(f: &FogFalloff) -> Option<FogParts> {
    match f {
        FogFalloff::Linear { start, end } => Some(FogParts { start: *start, end: *end, mist: 0.0, mist_scale: 1.0 }),
        FogFalloff::Atmospheric { extinction, inscattering } => Some(FogParts { start: extinction.x, end: extinction.y, mist: extinction.z, mist_scale: inscattering.x }),
        _ => None,
    }
}

/// The linear reach `(start, end)` of the camera's fog, either encoding.
pub fn fog_range(f: &FogFalloff) -> Option<(f32, f32)> {
    decode_fog(f).map(|d| (d.start, d.end))
}

/// Write the fog's reach (and the clouds' and mist's parameters) on a
/// camera fog. Returns whether anything changed.
pub fn apply_fog(fog: &mut DistanceFog, start: f32, end: f32, sky: &CloudSky) -> bool {
    let (falloff, exponent, alpha) = encode_fog(start, end, sky);
    let mut changed = false;
    let differs = match (&fog.falloff, &falloff) {
        (FogFalloff::Atmospheric { extinction: a, inscattering: b }, FogFalloff::Atmospheric { extinction: c, inscattering: d }) => (*a - *c).abs().max_element() > 1e-4 * (1.0 + c.abs().max_element()) || (*b - *d).abs().max_element() > 0.01,
        _ => true,
    };
    if differs {
        fog.falloff = falloff;
        changed = true;
    }
    if (fog.directional_light_exponent - exponent).abs() > 1e-3 {
        fog.directional_light_exponent = exponent;
        changed = true;
    }
    let c = fog.color.to_linear();
    if (c.alpha - alpha).abs() > 1e-3 {
        fog.color = Color::linear_rgba(c.red, c.green, c.blue, alpha);
        changed = true;
    }
    changed
}

// ── the shaders ─────────────────────────────────────────────────────────────

/// The PBR functions with the clouds' shadows and the city's fog.
const PBR_FUNCTIONS_CITY: &str = include_str!("pbr_functions_city.wgsl");

/// Register the patched PBR functions under Bevy's own path (at plugin
/// build, after the default plugins) and reload it, so every material's
/// lighting and fog use it.
pub(super) fn register_pbr_functions(app: &mut App) {
    let src = format!("{PBR_FUNCTIONS_CITY}\n{}", noise_src());
    let path = "bevy_pbr/render/pbr_functions.wgsl";
    if let Some(reg) = app.world().get_resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>() {
        reg.insert_asset(std::path::PathBuf::new(), std::path::Path::new(path), src.into_bytes());
    }
    // Bevy queued its own copy's load while building its plugin; load it
    // again now that ours is in place (the embedded source reads the bytes
    // at load time).
    if let Some(server) = app.world().get_resource::<AssetServer>() {
        server.reload(format!("embedded://{path}"));
    }
}

pub type CloudMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, CloudLayer>;

#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone)]
pub struct CloudLayer {
    /// (offset x, offset z, cover, octaves)
    #[uniform(100)]
    pub a: Vec4,
    /// (target x, target z, clearing radius, far fade)
    #[uniform(101)]
    pub b: Vec4,
    /// (to the sun xyz, daylight)
    #[uniform(102)]
    pub sun: Vec4,
    /// Sunlit cloud colour, alpha the opacity.
    #[uniform(103)]
    pub lit: Vec4,
    /// Cloud in its own shade.
    #[uniform(104)]
    pub shade: Vec4,
    /// The horizon's haze the far clouds fade into.
    #[uniform(105)]
    pub horizon: Vec4,
}

impl bevy::pbr::MaterialExtension for CloudLayer {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        CLOUD_SHADER.into()
    }
}

const CLOUD_SHADER: Handle<bevy::shader::Shader> = bevy::asset::uuid_handle!("8a3e51c2-7d04-4b9f-a1e6-2c5f90d7b318");

const CLOUD_SRC: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::main_pass_post_lighting_processing,
    mesh_view_bindings::view,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> cl_a: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> cl_b: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> cl_sun: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var<uniform> cl_lit: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var<uniform> cl_shade: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var<uniform> cl_horizon: vec4<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let p = in.world_position.xyz;
    let eye = view.world_position;
    let dist = distance(p, eye);
    let far = cl_b.w;
    var a = 1.0 - smoothstep(0.55 * far, far, dist);
    let below = eye.y < p.y;
    if below {
        // Seen edge on from just under the sheet: nothing.
        a *= smoothstep(20.0, 250.0, p.y - eye.y);
    } else {
        // From above: fades in as the camera climbs, with a clearing round
        // what it looks at so the city stays in view.
        a *= smoothstep(40.0, 400.0, eye.y - p.y);
        let r = distance(p.xz, cl_b.xy);
        a *= mix(0.15, 1.0, smoothstep(0.45 * cl_b.z, 1.4 * cl_b.z, r));
    }
    if a <= 0.002 {
        discard;
    }
    let octaves = i32(cl_a.w);
    let d = nd_cloud_density(p.xz, cl_a.xy, cl_a.z, octaves);
    if d <= 0.01 {
        discard;
    }
    // Self-shade: cloud lying toward the sun shades this bit (underside
    // darker where thick; from above, the far side of each puff).
    let to_sun = normalize(cl_sun.xz + vec2<f32>(1e-4, 0.0));
    let ds = nd_cloud_density(p.xz + to_sun * 450.0, cl_a.xy, cl_a.z, max(octaves - 1, 1));
    var k: f32;
    if below {
        k = clamp(0.35 + 0.5 * d + 0.4 * (ds - d), 0.0, 1.0);
    } else {
        k = clamp(0.15 + 0.7 * max(ds - d, 0.0), 0.0, 1.0);
    }
    var rgb = mix(cl_lit.rgb, cl_shade.rgb, k);
    // Far cloud melts into the horizon's haze.
    rgb = mix(rgb, cl_horizon.rgb, 0.85 * smoothstep(2500.0, far, dist));
    a *= smoothstep(0.0, 0.55, d) * cl_lit.a;
    if !below {
        // Tops: sunlit by day, dim under the moon at night (the city's
        // glow lights the cloud base, not the top), and thinner at night
        // so the lit streets show through.
        rgb = rgb * mix(0.3, 1.0, cl_sun.w);
        a = min(a, 0.8) * mix(0.55, 1.0, cl_sun.w);
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, vec4<f32>(rgb, a));
    return out;
}
"#;

/// Put the cloud sheet's shader in the shader store (at start-up).
pub(super) fn add_cloud_shader(mut shaders: ResMut<Assets<bevy::shader::Shader>>) {
    let src = format!("{CLOUD_SRC}\n{}", noise_src());
    let _ = shaders.insert(CLOUD_SHADER.id(), bevy::shader::Shader::from_wgsl(src, "nd_app/cloud_layer.wgsl"));
}

#[derive(Component)]
pub(super) struct CloudSheet;

fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The cloud colours for the sky and the clouds: (sunlit, shade).
pub(super) fn cloud_colors(look: &sky::SkyLook, shape: &CloudShape) -> ([f32; 3], [f32; 3]) {
    let day = look.daylight;
    let white = (lum(look.horizon) * 1.6).max(0.02);
    let mut lit = [0.0; 3];
    let mut shade = [0.0; 3];
    for i in 0..3 {
        // By day white with the sun's warmth at dusk; at night the city's
        // glow from below on the cloud base.
        let day_lit = white + look.sun_glare[i] * 0.5;
        let night_lit = look.glow[i] * 1.6 + look.zenith[i] * 0.6;
        let l = night_lit + (day_lit - night_lit) * day;
        lit[i] = l * (1.0 - 0.6 * shape.dark);
        let s = l * 0.45 + look.zenith[i] * 0.15;
        shade[i] = s * (1.0 - 0.45 * shape.dark);
    }
    (lit, shade)
}

/// Step the clouds and the drawn fog, and keep the cloud sheet over the camera.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_clouds(
    mut commands: Commands,
    sim: Res<Sim>,
    lighting: Res<Lighting>,
    stats: Res<RenderStats>,
    look: Res<sky::SkyLook>,
    time: Res<Time>,
    clock: Res<super::climate::SceneClock>,
    mut state: ResMut<CloudSky>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<CloudMaterial>>,
    cams: Query<(&GlobalTransform, &crate::camera::OrbitCamera)>,
    mode: Res<crate::camera::CameraMode>,
    mut sheet: Query<(&MeshMaterial3d<CloudMaterial>, &mut Transform, &mut Visibility), With<CloudSheet>>,
) {
    let _t = crate::frame_stats::span("sync_clouds");
    let w = &sim.world;
    let seed = w.landscape.params.seed;
    if state.seed != Some(seed) {
        state.seed = Some(seed);
        state.offset = start_offset(seed, w.clock.tick);
    }
    // Drift with the wind on the scene clock.
    let dir = super::haze::wind_dir(w.clock.tick);
    let step = DRIFT_PER_MS * w.weather.wind_ms() * time.delta_secs().min(0.25) * clock.rate;
    let o = state.offset + Vec2::new(dir.x, dir.y) * step;
    state.offset = Vec2::new(o.x.rem_euclid(PERIOD_M), o.y.rem_euclid(PERIOD_M));
    let tier = stats.graphics.tier;
    let clouds_on = lighting.show_weather && !lighting.heat && !off("clouds");
    state.shape = cloud_shape(&w.weather);
    state.shadow = if clouds_on && tier != Quality::Low { state.shape.shadow } else { 0.0 };
    // The fog eases to the weather's.
    let target = if lighting.heat || off("mist") { (0.0, 10.0) } else { mist_params(fog_shown(w, &lighting)) };
    let k = 1.0 - (-time.delta_secs() / FOG_EASE_S).exp();
    let (d0, h0) = state.mist;
    let (d1, h1) = target;
    let jump = (d1 - d0).abs() > 0.02 || time.delta_secs() > 1.0;
    state.mist = if jump { target } else { (d0 + (d1 - d0) * k, h0 + (h1 - h0) * k) };
    if state.mist.0 < 1e-5 {
        state.mist.0 = 0.0;
    }
    let show = clouds_on && state.shape.cover > 0.02;
    state.shown = show;

    let Ok((mat, mut tf, mut vis)) = sheet.single_mut() else {
        let mesh = meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(LAYER_RADIUS)).mesh().subdivisions(0));
        let base = StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, fog_enabled: false, ..default() };
        let ext = CloudLayer { a: Vec4::ZERO, b: Vec4::new(0.0, 0.0, 1.0, LAYER_RADIUS), sun: Vec4::Y, lit: Vec4::ONE, shade: Vec4::ONE, horizon: Vec4::ONE };
        let m = materials.add(CloudMaterial { base, extension: ext });
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, CloudSheet, bevy::camera::visibility::NoFrustumCulling));
        return;
    };
    let want = if show { Visibility::Inherited } else { Visibility::Hidden };
    if *vis != want {
        *vis = want;
    }
    if !show {
        return;
    }
    let Some((cam_tf, orbit)) = cams.iter().next() else { return };
    let eye = cam_tf.translation();
    tf.translation = Vec3::new(eye.x, state.shape.height, eye.z);
    // The clearing: round the orbit target, as wide as a share of the view.
    let (target, clear) = if mode.street() { (Vec2::new(eye.x, eye.z), 1.0) } else { (Vec2::new(orbit.target.x, orbit.target.z), 0.65 * orbit.distance) };
    let octaves = match tier {
        Quality::Low => 3.0,
        Quality::Medium => 4.0,
        Quality::High => 5.0,
    };
    let (lit, shade) = cloud_colors(&look, &state.shape);
    let opacity = 0.92 - 0.1 * (1.0 - state.shape.dark);
    let sun = look.sun_dir;
    let ext = CloudLayer {
        a: Vec4::new(state.offset.x, state.offset.y, state.shape.cover, octaves),
        b: Vec4::new(target.x, target.y, clear.max(1.0), LAYER_RADIUS),
        sun: Vec4::new(sun.x, sun.y, sun.z, look.daylight),
        lit: Vec4::new(lit[0], lit[1], lit[2], opacity),
        shade: Vec4::new(shade[0], shade[1], shade[2], 1.0),
        horizon: Vec4::new(look.horizon[0], look.horizon[1], look.horizon[2], 1.0),
    };
    if let Some(m) = materials.get(&mat.0) {
        if m.extension.a == ext.a && m.extension.b == ext.b && m.extension.lit == ext.lit && m.extension.sun == ext.sun && m.extension.horizon == ext.horizon {
            return;
        }
    }
    if let Some(mut m) = materials.get_mut(&mat.0) {
        m.extension = ext;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::Climate;

    #[test]
    fn the_sky_fills_lowers_and_darkens_with_the_weather() {
        let mut w = Weather::for_climate(Climate::Temperate);
        w.cloud = 0.15;
        let fair = cloud_shape(&w);
        w.cloud = 0.5;
        let broken = cloud_shape(&w);
        w.cloud = 0.92;
        let overcast = cloud_shape(&w);
        w.spell = Spell::Storm;
        let storm = cloud_shape(&w);
        assert!(fair.height > overcast.height && overcast.height > storm.height, "{fair:?} {overcast:?} {storm:?}");
        assert!(fair.dark < overcast.dark && overcast.dark < storm.dark);
        // Shadows deepest under broken cloud, faint in an overcast.
        assert!(broken.shadow > fair.shadow && broken.shadow > overcast.shadow);
        assert!(storm.shadow < 0.2);
        w.cloud = 0.0;
        assert_eq!(cloud_shape(&w).shadow, 0.0);
    }

    #[test]
    fn the_fog_encoding_round_trips_and_the_same_save_starts_the_same_sky() {
        let sky = CloudSky { offset: Vec2::new(1234.5, 99.0), shape: CloudShape { cover: 0.5, height: 700.0, dark: 0.1, shadow: 0.4 }, shadow: 0.4, mist: (0.01, 12.0), shown: true, seed: Some(1) };
        let mut fog = DistanceFog::default();
        assert!(apply_fog(&mut fog, 300.0, 2600.0, &sky));
        assert_eq!(fog_range(&fog.falloff), Some((300.0, 2600.0)));
        // [r33-fixes] The one decoder gives the mist back as it went in.
        assert_eq!(decode_fog(&fog.falloff), Some(FogParts { start: 300.0, end: 2600.0, mist: 0.01, mist_scale: 12.0 }));
        assert_eq!(decode_fog(&FogFalloff::Linear { start: 5.0, end: 9.0 }).map(|d| (d.mist, d.mist_scale)), Some((0.0, 1.0)));
        let a = fog.color.to_linear().alpha;
        assert_eq!(a.floor(), 700.0);
        assert!((a - 700.0 - 0.4).abs() < 1e-3);
        assert!((fog.directional_light_exponent - GLARE_EXPONENT - 0.99 * 0.5).abs() < 1e-5);
        assert!(!apply_fog(&mut fog, 300.0, 2600.0, &sky), "nothing to change");
        assert_eq!(start_offset(7, 1440 * 3 + 5), start_offset(7, 1440 * 3 + 900));
        assert_ne!(start_offset(7, 1440 * 3), start_offset(8, 1440 * 3));
        // Mist: thicker for less visibility; none past the limit.
        assert!(mist_params(fog_preset("fog").unwrap().unwrap()).0 > mist_params(fog_preset("mist").unwrap().unwrap()).0);
        assert_eq!(mist_params(None).0, 0.0);
        assert_eq!(fog_preset("auto"), Some(None));
    }
}
