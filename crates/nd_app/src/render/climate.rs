//! [climate] Weather you can see. When it rains or snows in the sim
//! (`Weather::precip`: heavy cloud or a storm, rain or snow by the air
//! temperature; Arctic and Volcanic lean to snow, deserts stay dry but in
//! a storm): a few blocks of streaks or flakes round the
//! camera, scrolled down (and downwind) every frame, one shared mesh and one
//! material, nothing per particle on the CPU. Off at the Low graphics tier.
//!
//! Steam rises off every hot spot in soft puffs (much more of it on a
//! volcanic map, and in the cold), billboards like the coal smoke's.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use nd_procgen::climate::look;
use nd_sim::weather::Fall;
use nd_sim::World;

use super::look::Quality;
use super::street_lit::{StreetLit, LIT_SRC};
use super::{haze, smoothstep, Lighting, RenderStats};
use crate::sim::Sim;

/// [r45-rain] What falls, in two sets of blocks, each 2 x 2 around the camera:
/// many drops close by, thin as they are, and fewer all the way out.
#[derive(Clone, Copy, Debug)]
struct Fallout {
    /// Side and height of a block, meters.
    tile: f32,
    /// How many blocks stand on each other.
    layers: usize,
    drops: usize,
    /// [r45-polish] Snow comes in squares of air that face the eye: how many of
    /// them in a block, half a square's side (m), and how many cells a side it
    /// has, with a flake in each.
    airs: usize,
    half: f32,
    cells: f32,
}

const FAR: Fallout = Fallout { tile: 120.0, layers: 3, drops: 5000, airs: 20000, half: 1.25, cells: 5.0 };
const NEAR: Fallout = Fallout { tile: 32.0, layers: 2, drops: 9000, airs: 20000, half: 0.35, cells: 6.0 };
/// The near set gives way to the far one between these, meters from the eye
/// (its blocks reach half a side at the least).
const HANDOVER: (f32, f32) = (10.0, 16.0);
/// How long a streak of rain is far out, meters. (Close by it is shorter: what
/// falls past in the moment the eye sees as one.) `NEAR_FADE_SRC` holds half of
/// it; the tests go by this one.
#[cfg(test)]
const STREAK: f32 = 2.2;

/// [scene-clock] The clock weather, smoke and rotors animate on: game
/// time, not real time. It stands still while the game is paused and runs
/// faster on fast-forward, but sublinearly (the square root of the speed
/// against the default 16x, held to 0.25x..6x): snow at 1024x would be a
/// grey blur, and at 1x a crawl.
#[derive(Resource, Default)]
pub struct SceneClock {
    /// Seconds of scene time since the app started.
    pub t: f32,
    /// Scene seconds per real second this frame (0 while paused).
    pub rate: f32,
}

impl SceneClock {
    /// Scene seconds per real second at a game-speed multiple, 0 paused.
    pub fn rate_for(paused: bool, multiple: f32) -> f32 {
        if paused {
            0.0
        } else {
            (multiple / crate::sim::SPEEDS[crate::sim::DEFAULT_SPEED].1).sqrt().clamp(0.25, 6.0)
        }
    }
}

/// Advance the [`SceneClock`] by this frame.
pub(super) fn tick_scene_clock(time: Res<Time>, sim: Res<Sim>, mut clock: ResMut<SceneClock>) {
    clock.rate = SceneClock::rate_for(sim.paused, crate::sim::SPEEDS[sim.speed_index].1);
    clock.t += time.delta_secs() * clock.rate;
}

/// [show-weather] What is falling now as drawn: [`precip_now`] unless the
/// player turned the weather off in the View window (the sim's weather is
/// unchanged; only the rain, snow, fog and wet streets go).
pub fn precip_shown(w: &World, lighting: &Lighting) -> Option<(&'static str, f32)> {
    precip_now(w).filter(|_| lighting.show_weather)
}

/// [r17-people] Heavier than this (0..1, [`precip_now`]) people put an
/// umbrella (or a hood) up.
pub const UMBRELLA_PRECIP: f32 = 0.3;

/// [r18-motion] Umbrellas up: heavy rain or snow as drawn (Harvey's flag of
/// 2026-11-26, an umbrella up at night with no rain to be seen: the figures
/// read the sim's weather even with the weather turned off in the View
/// window). Day or night alike.
pub fn umbrella_weather(w: &World, lighting: &Lighting) -> bool {
    precip_shown(w, lighting).is_some_and(|(_, i)| i > UMBRELLA_PRECIP)
}

/// What is falling now and how hard (0..1), if anything: the sim's
/// weather (`Weather::precip`, the one rain rule: r37-wild item 14).
pub fn precip_now(w: &World) -> Option<(&'static str, f32)> {
    w.weather.precip(w.clock.tick).map(|(f, i)| (f.key(), i))
}

// ── [r17-fixes] flakes and drops fade near the eye ──────────────────────────

/// (photo 2026-11-24 F12) A flake passing a meter from the camera filled the
/// view as a big white star: rain and snow fade out within [`NEAR_FADE`]
/// meters of the eye (by the fragment's distance, in the material).
/// [r45-rain] And each is drawn as thin as it is, or a pixel and a half wide
/// where that is more: a quad 7 cm wide and 2.2 m long, whole, was a white
/// pole a few meters off. It faces the eye (the vertex shader spreads its
/// corners from its middle): of the flakes turned every way half were seen from
/// the side, as nothing.
pub type PrecipMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, NearFade>;

/// Gone nearer than the first, whole from the second (meters).
pub const NEAR_FADE: (f32, f32) = (0.5, 1.5);

#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone)]
pub struct NearFade {
    /// x, y: [`NEAR_FADE`]; z, w: whole up to the first, gone from the second
    /// (0: never).
    #[uniform(100)]
    pub fade: Vec4,
    /// Which way it falls (xyz, one long); w: 1 for snow.
    #[uniform(100)]
    pub fall: Vec4,
    /// [r45-polish] Of a square of snowy air: half its side (m), its cells a
    /// side, and how many of them have a flake (0 to 1); w: how high the
    /// ground is where the eye is.
    #[uniform(100)]
    pub air: Vec4,
    /// [r45-polish] The street's light, for what falls through it at night.
    #[uniform(100)]
    pub lit: StreetLit,
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    pub lit_map: Option<Handle<Image>>,
}

impl bevy::pbr::MaterialExtension for NearFade {
    fn vertex_shader() -> bevy::shader::ShaderRef {
        NEAR_FADE_SHADER.into()
    }
    fn fragment_shader() -> bevy::shader::ShaderRef {
        NEAR_FADE_SHADER.into()
    }
}

const NEAR_FADE_SHADER: Handle<bevy::shader::Shader> = bevy::asset::uuid_handle!("5d0c7e21-94b3-4a6f-8e1d-3b7f2a9c4e60");

const NEAR_FADE_SRC: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    mesh_functions,
    pbr_functions::main_pass_post_lighting_processing,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
}

struct Falling {
    fade: vec4<f32>,
    fall: vec4<f32>,
    air: vec4<f32>,
    lit: StreetLit,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> falling: Falling;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var street_lit: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var street_between: sampler;

// All four corners of a quad come in at its middle.
@vertex
fn vertex(v: Vertex) -> VertexOutput {
    let at = (mesh_functions::get_world_from_local(v.instance_index) * vec4<f32>(v.position, 1.0)).xyz;
    let to_eye = view.world_position - at;
    let d = max(length(to_eye), 0.01);
    // A pixel's side, at that distance.
    let px = 2.0 * d / (view.clip_from_view[1][1] * view.viewport.w);
    var spread: vec3<f32>;
    if falling.fall.w > 0.5 {
        // A square of air (the fragment shader sets its flakes on it).
        spread = (view.world_from_view[0].xyz * v.uv.x + view.world_from_view[1].xyz * v.uv.y) * falling.air.x;
    } else {
        // A streak along its fall: 4 mm or a pixel and a half wide, and as long
        // as the eye sees it (2.2 m far out).
        let side = cross(falling.fall.xyz, to_eye);
        spread = side / max(length(side), 0.001) * v.uv.x * max(0.002, 0.75 * px) + falling.fall.xyz * v.uv.y * 1.1 * min(0.1 + 0.03 * d, 1.0);
    }
    var out: VertexOutput;
    out.world_position = vec4<f32>(at + spread, 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    // (Nothing is lit here: this quad's numbers for the fragment shader.)
    out.world_normal = v.normal;
    out.uv = v.uv;
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = v.instance_index;
#endif
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let to_eye = view.world_position - in.world_position.xyz;
    let d = length(to_eye);
    var f = smoothstep(falling.fade.x, falling.fade.y, d);
    if falling.fade.w > 0.0 {
        f *= 1.0 - smoothstep(falling.fade.z, falling.fade.w, d);
    }
    var shade = 1.0;
    if falling.fall.w > 0.5 {
        let goes = vec2(dot(falling.fall.xyz, view.world_from_view[0].xyz), dot(falling.fall.xyz, view.world_from_view[1].xyz)) * 0.006;
        f *= flake(in.uv, in.world_normal, falling.air, 2.0 * d / (view.clip_from_view[1][1] * view.viewport.w), goes);
        // Against the sky one sees a flake's shaded side: gray on white.
        shade = mix(1.0, 0.6, smoothstep(0.02, 0.3, -to_eye.y / d));
    } else {
        f *= (1.0 - smoothstep(0.3, 1.0, abs(in.uv.x))) * (1.0 - smoothstep(0.3, 1.0, abs(in.uv.y)));
    }
    if f <= 0.004 {
        discard;
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let base = pbr_input.material.base_color;
    // At night it shines where it falls through the street's light, up to the
    // lamps, and is hardly seen over the roofs.
    let lamps = falling.lit.lamp.rgb * street_around(in.world_position.xyz, falling.lit, street_lit, street_between, 0).x;
    let under = 1.0 - smoothstep(6.0, 20.0, in.world_position.y - falling.air.w);
    let color = vec4<f32>(base.rgb * shade + lamps * under, base.a);
    var out: FragmentOutput;
    out.color = color;
    out.color.a = out.color.a * f;
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
"#;

/// [r45-polish] The flakes of a square of snowy air.
const FLAKE_SRC: &str = r#"
// Three numbers from 0 to 1 for cell `k` of the square whose own numbers these
// are.
fn numbers(own: vec3<f32>, k: f32) -> vec3<f32> {
    // (`particle_block` gives out whole 1024ths: the same for every pixel.)
    var h = vec3<u32>(round(own * 1024.0)) * vec3(1597334677u, 3812015801u, 2798796415u) + u32(k + 1.0) * vec3(2654435769u, 2246822507u, 3266489909u);
    h = (h ^ (h.yzx >> vec3(15u))) * 2146121005u;
    h = (h ^ (h.zxy >> vec3(13u))) * 2221713035u;
    return vec3<f32>(h >> vec3(8u)) / 16777216.0;
}

// How much of a flake there is at `uv` (-1 to 1 both ways) of a square of
// snowy air. `air`: as `Falling`'s; `px`: a pixel's side there (m); `goes`: half
// the way, on the square, that a flake falls while the eye sees it as one (m).
// A flake is 5 to 14 mm across, and no smaller than a pixel and a half: where it
// would be, it is as much fainter.
fn flake(uv: vec2<f32>, own: vec3<f32>, air: vec4<f32>, px: f32, goes: vec2<f32>) -> f32 {
    let wide = 2.0 * air.x / air.y;
    let q = (uv * 0.5 + 0.5) * air.y;
    let cell = clamp(floor(q), vec2(0.0), vec2(air.y - 1.0));
    let n = numbers(own, cell.x + cell.y * air.y);
    if fract(n.x * 13.0 + n.y * 7.0) > air.z {
        return 0.0;
    }
    let size = mix(0.0025, 0.007, n.z * n.z);
    let r = max(size, 0.75 * px);
    // (All of it in its cell.)
    let room = max(1.0 - 2.0 * (r + length(goes)) / wide, 0.0);
    let rel = (q - cell - 0.5 - (n.xy - 0.5) * room) * wide;
    let off = rel - goes * clamp(dot(rel, goes) / max(dot(goes, goes), 1e-9), -1.0, 1.0);
    return (1.0 - smoothstep(0.35, 1.0, length(off) / r)) * min(size / r, 1.0);
}
"#;

/// Put the near-fade shader in the shader store (at start-up).
pub(super) fn add_precip_shader(mut shaders: ResMut<Assets<bevy::shader::Shader>>) {
    let _ = shaders.insert(NEAR_FADE_SHADER.id(), bevy::shader::Shader::from_wgsl([NEAR_FADE_SRC, FLAKE_SRC, LIT_SRC].concat(), "nd_app/precip_near_fade.wgsl"));
}

#[derive(Component)]
pub(super) struct Precipitation {
    block: usize,
    near: bool,
}

/// One set of blocks (`Fallout`) as spawned.
#[derive(Default)]
struct Sheet {
    rain: Handle<Mesh>,
    snow: Handle<Mesh>,
    material: Handle<PrecipMaterial>,
}

#[derive(Default)]
pub(super) struct PrecipState {
    /// Far and near.
    sheets: Option<[Sheet; 2]>,
    shown: Option<Fall>,
}

fn hash(k: u32) -> f32 {
    use nd_sim::hash::{fin32, top24_01, PHI32};
    top24_01(fin32(k.wrapping_mul(PHI32) ^ 0x85EB_CA6B))
}

/// One block of about `n` particles in a cube (origin at a corner), a quad
/// each: all four corners at its middle, for the material to spread, and which
/// corner each is (-1 or 1 both ways). Instead of a normal three numbers from 0
/// to 1, the quad's own: which flakes a square of snow has.
/// [r45-polish] Each stands somewhere in a cell of its own, so they are as thick
/// everywhere: thrown down anywhere, they stood in clumps.
fn particle_block(n: usize, of: &Fallout, salt: u32) -> Mesh {
    let side = (n as f32).cbrt().round() as u32;
    let n = side.pow(3);
    let cell = |i: u32| Vec3::new((i % side) as f32, (i / side % side) as f32, (i / side / side) as f32);
    let middles = (0..n).map(|i| ((cell(i) + Vec3::new(hash(i * 3 + salt), hash(i * 3 + salt + 1), hash(i * 3 + salt + 2))) * of.tile / side as f32).to_array());
    let pos: Vec<[f32; 3]> = middles.flat_map(|c| [c; 4]).collect();
    let idx: Vec<u32> = (0..n).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|k| i * 4 + k)).collect();
    let own = (0..n).flat_map(|i| [[1, 2, 3].map(|k| (hash(i * 3 + salt + 100_000 * k) * 1024.0).floor() / 1024.0); 4]);
    let numbers: Vec<[f32; 3]> = own.collect();
    let on_quad: Vec<[f32; 2]> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].into_iter().cycle().take(pos.len()).collect();
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, on_quad);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, numbers);
    m.insert_indices(Indices::U32(idx));
    m
}

/// Daylight on unlit particles: full by day, dim at night (the city's
/// glow still catches them a little; the lamps' light is the shader's).
fn daylight(w: &World, lighting: &Lighting) -> f32 {
    0.07 + 0.93 * super::daylight::day_share(w, lighting)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_precipitation(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PrecipMaterial>>,
    sim: Res<Sim>,
    lighting: Res<Lighting>,
    stats: Res<RenderStats>,
    clock: Res<SceneClock>,
    (street, look): (Res<super::street_mirror::StreetMirror>, Res<super::sky::SkyLook>),
    mut state: Local<PrecipState>,
    cams: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut blocks: Query<(&Precipitation, &mut Transform, &mut Visibility, &mut Mesh3d)>,
) {
    let _t = crate::frame_stats::span("sync_precipitation");
    let w = &sim.world;
    let now = precip_shown(w, &lighting).filter(|_| stats.graphics.tier != Quality::Low && !lighting.heat);
    let Some((kind, intensity)) = now else {
        if state.shown.take().is_some() {
            for (_, _, mut vis, _) in &mut blocks {
                *vis = Visibility::Hidden;
            }
        }
        return;
    };
    let snow = kind == "snow";
    let Some(sheets) = &state.sheets else {
        state.sheets = Some([(FAR, false), (NEAR, true)].map(|(of, near)| {
            let base = StandardMaterial { base_color: Color::NONE, unlit: true, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, fog_enabled: true, ..default() };
            let material = materials.add(PrecipMaterial { base, extension: NearFade { fade: Vec4::ZERO, fall: Vec4::ZERO, air: Vec4::ZERO, lit: StreetLit::default(), lit_map: None } });
            let [rain, snow] = [(of.drops, 0), (of.airs, 7_777)].map(|(n, salt)| meshes.add(particle_block(n, &of, salt)));
            for block in 0..4 * of.layers {
                commands.spawn((Mesh3d(rain.clone()), MeshMaterial3d(material.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, Precipitation { block, near }));
            }
            Sheet { rain, snow, material }
        }));
        return;
    };
    let Some(cam) = cams.iter().next() else { return };
    let eye = cam.translation();
    // [r31-island] (Zoom out further) Above the rain: from high up the
    // streaks round the eye hung in the sky over the city far below.
    if eye.y > PRECIP_CEILING {
        for (_, _, mut vis, _) in &mut blocks {
            vis.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    let up = eye.y - w.surface_height(nd_sim::Vec2::new(eye.x, eye.z));
    let light = daylight(w, &lighting);
    let (rgb, a) = if snow { ([0.86, 0.89, 0.95], 0.85) } else { ([0.62, 0.68, 0.78], 0.32) };
    // (The harder it snows the more flakes there are, not the whiter ones.)
    let thick = 0.35 + 0.65 * intensity;
    let a = if snow { a } else { a * thick };
    let color = Color::linear_rgba(rgb[0] * light, rgb[1] * light, rgb[2] * light, a);
    // Rain falls fast, slanting in the wind; snow slowly, drifting downwind.
    let (fall, drift) = if snow { (1.6, 1.2 + 3.0 * w.weather.wind) } else { (18.0, 1.0 + 4.0 * w.weather.wind) };
    let dir = haze::wind_dir(w.clock.tick);
    let falls = Vec3::new(dir.x * drift, -fall, dir.y * drift);
    let along = falls.normalize().extend(snow as u8 as f32);
    let (lit, lit_map) = super::street_lit::now(&street, &look);
    let ground = (eye.y - up).round();
    for (sheet, (near, of)) in sheets.iter().zip([(false, FAR), (true, NEAR)]) {
        if let Some(mut m) = materials.get_mut(&sheet.material) {
            if m.base.base_color != color {
                m.base.base_color = color;
            }
            let (fade, air) = (fade_of(near, up), Vec4::new(of.half, of.cells, thick, ground));
            if (m.extension.fade, m.extension.fall, m.extension.air) != (fade, along, air) {
                (m.extension.fade, m.extension.fall, m.extension.air) = (fade, along, air);
            }
            if m.extension.lit != lit || m.extension.lit_map.as_ref() != lit_map {
                (m.extension.lit, m.extension.lit_map) = (lit, lit_map.cloned());
            }
        }
    }
    // [scene-clock] Game time: the snow hangs still while paused.
    let moved = falls * clock.t;
    // (From high up nothing of the near set is seen.)
    let near_seen = near_fade(up).0 < HANDOVER.1;
    for (p, mut tf, mut vis, mut m) in &mut blocks {
        let (of, sheet) = if p.near { (NEAR, &sheets[1]) } else { (FAR, &sheets[0]) };
        vis.set_if_neq(if p.near && !near_seen { Visibility::Hidden } else { Visibility::Inherited });
        let mesh = if snow { &sheet.snow } else { &sheet.rain };
        if m.0 != *mesh {
            m.0 = mesh.clone();
        }
        *tf = block_at(&of, p.block, eye, moved);
    }
    state.shown = Some(if snow { Fall::Snow } else { Fall::Rain });
}

/// Where block `k` of a set stands around `eye`, all of it `moved` that far.
fn block_at(of: &Fallout, k: usize, eye: Vec3, moved: Vec3) -> Transform {
    let first = ((eye - moved) / of.tile - Vec3::new(0.5, of.layers as f32 * 0.5 - 0.5, 0.5)).floor() * of.tile + moved;
    let corner = first + Vec3::new((k % 2) as f32, (k / 4) as f32, (k / 2 % 2) as f32) * of.tile;
    let half = Vec3::splat(of.tile * 0.5);
    // Each block turned a quarter differently so the repeat does not show.
    let quarter = (k % 4) as f32 * std::f32::consts::FRAC_PI_2;
    Transform::from_translation(corner + half).with_rotation(Quat::from_rotation_y(quarter)) * Transform::from_translation(-half)
}

/// The fades of a set (`NearFade::fade`) with the eye `up` meters over the
/// ground.
fn fade_of(near: bool, up: f32) -> Vec4 {
    let (gone, whole) = near_fade(up);
    if near {
        Vec4::new(gone, whole, HANDOVER.0, HANDOVER.1)
    } else {
        Vec4::new(gone.max(HANDOVER.0), whole.max(HANDOVER.1), 0.0, 0.0)
    }
}

/// [r31-island] The highest the eye sees rain or snow falling round it,
/// meters (about a rain cloud's base).
const PRECIP_CEILING: f32 = 1500.0;

/// [r39-roads] (P25-7) The near fade with the eye `up` meters over the
/// ground: [`NEAR_FADE`] down in the streets, wider from higher up, to
/// [`NEAR_FADE_MOST`]. A drop a few meters from a high eye is seen against
/// the city far below and stood over whole blocks: streaks like poles
/// hundreds of meters tall, flakes like big white squares over the map. Only
/// those nearest the eye go; the blocks reach well past the widest fade.
fn near_fade(up: f32) -> (f32, f32) {
    let gone = (up * 0.1).clamp(NEAR_FADE.0, NEAR_FADE_MOST);
    (gone, (gone * 1.5).max(NEAR_FADE.1))
}

/// The widest the near fade gets, meters.
const NEAR_FADE_MOST: f32 = 50.0;

// ── steam over hot spots ────────────────────────────────────────────────────

/// Puffs per vent at the base steam scale.
const STEAM_PUFFS: usize = 7;
/// Vents per hot spot.
const VENTS: usize = 3;
/// Seconds a puff takes from the vent to gone.
const STEAM_LIFE: f32 = 9.0;
const STEAM_STEPS: usize = 8;
const STEAM_RGB: [f32; 3] = [0.84, 0.86, 0.9];

#[derive(Component)]
pub(super) struct Steam {
    vent: usize,
    /// This puff and how many share the vent.
    k: usize,
    per: usize,
}

#[derive(Default)]
pub(super) struct SteamState {
    key: Option<(u64, usize, u64)>,
    vents: Vec<Vec3>,
    entities: Vec<Entity>,
    quad: Option<Handle<Mesh>>,
    materials: Vec<Handle<StandardMaterial>>,
    light_key: Option<i32>,
    scale: f32,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_steam(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    lighting: Res<Lighting>,
    clock: Res<SceneClock>,
    mut state: Local<SteamState>,
    cams: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut puffs: Query<(&Steam, &mut Transform, &mut MeshMaterial3d<StandardMaterial>, &mut Visibility, Option<&super::swap::SwapOriginal>)>,
) {
    let _t = crate::frame_stats::span("sync_steam");
    let w = &sim.world;
    if state.quad.is_none() {
        state.quad = Some(meshes.add(Rectangle::new(1.0, 1.0)));
        let tex = images.add(haze::puff_image());
        for k in 0..STEAM_STEPS {
            let a = 0.7 * (k + 1) as f32 / STEAM_STEPS as f32;
            state.materials.push(materials.add(StandardMaterial {
                base_color: Color::linear_rgba(STEAM_RGB[0], STEAM_RGB[1], STEAM_RGB[2], a),
                base_color_texture: Some(tex.clone()),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                ..default()
            }));
        }
    }
    let land = &w.landscape;
    let key = (sim.generation, land.hot_spots.len(), land.params.seed ^ land.params.climate as u64 ^ w.roads.version << 8 ^ (w.buildings.len() as u64) << 40);
    if state.key != Some(key) || sim.full_rebuild {
        state.key = Some(key);
        for e in state.entities.drain(..) {
            commands.entity(e).despawn();
        }
        state.vents.clear();
        let scale = look(land.params.climate).steam;
        state.scale = scale;
        let per = ((STEAM_PUFFS as f32 * scale.sqrt()).round() as usize).max(3);
        let quad = state.quad.clone().unwrap_or_default();
        let mat = state.materials[0].clone();
        for (i, s) in land.hot_spots.iter().enumerate() {
            for v in 0..VENTS {
                let a = hash(i as u32 * 31 + v as u32 * 7 + 1) * std::f32::consts::TAU;
                let r = hash(i as u32 * 31 + v as u32 * 7 + 2) * s.radius * 0.6;
                let p = s.pos + nd_sim::Vec2::from_angle(a) * r;
                if !nd_procgen::climate::vent_clear(w, p) {
                    continue;
                }
                let y = nd_procgen::drawn_ground::height(w, p);
                let vent = state.vents.len();
                state.vents.push(Vec3::new(p.x, y, p.y));
                for k in 0..per {
                    let e = commands.spawn((Mesh3d(quad.clone()), MeshMaterial3d(mat.clone()), Transform::from_scale(Vec3::ZERO), NotShadowCaster, NotShadowReceiver, Steam { vent, k, per })).id();
                    state.entities.push(e);
                }
            }
        }
    }
    if state.entities.is_empty() {
        return;
    }
    // [r17-fixes] (photo F7) Steam takes the smoke's light: lit in the
    // dusk glow, not dark against it.
    let light = haze::smoke_light(super::daylight::sun_elev(w, &lighting));
    let light_key = (light * 48.0).round() as i32;
    if state.light_key != Some(light_key) {
        state.light_key = Some(light_key);
        for (k, h) in state.materials.iter().enumerate() {
            let a = 0.7 * (k + 1) as f32 / STEAM_STEPS as f32;
            if let Some(mut m) = materials.get_mut(h) {
                m.base_color = Color::linear_rgba(STEAM_RGB[0] * light, STEAM_RGB[1] * light, STEAM_RGB[2] * light, a * haze::smoke_alpha(light));
            }
        }
    }
    let Some(cam) = cams.iter().next() else { return };
    let face = cam.compute_transform().rotation;
    let eye = cam.translation();
    let now = clock.t;
    let dir = haze::wind_dir(w.clock.tick);
    let wind = w.weather.wind.clamp(0.05, 1.0);
    let along = Vec3::new(dir.x, 0.0, dir.y);
    let scale = state.scale;
    for (s, mut tf, mut mat, mut vis, orig) in &mut puffs {
        let Some(vent) = state.vents.get(s.vent) else { continue };
        let (k, per) = (s.k, s.per.max(1));
        let age = (now / STEAM_LIFE + k as f32 / per as f32 + hash(s.vent as u32) * 3.0).fract();
        let rise = (6.0 + 16.0 * scale) * age.powf(0.7);
        let pos = *vent + Vec3::Y * (1.0 + rise) + along * (age * age * (4.0 + 14.0 * wind) * scale.sqrt());
        let size = 1.5 + (4.0 + 5.0 * scale) * age.powf(0.8);
        let a = smoothstep(0.0, 0.1, age) * (1.0 - age).powf(1.5) * (0.6 + 0.25 * scale).min(1.0) * haze::near_fade(eye.distance(pos), size);
        if a < 0.5 / STEAM_STEPS as f32 {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        let step = ((a * STEAM_STEPS as f32).round() as usize).clamp(1, STEAM_STEPS) - 1;
        // [refactor/app] Against the original under heat or focus (no swap ping-pong).
        if *orig.map_or(&mat.0, |o| &o.0) != state.materials[step] {
            mat.0 = state.materials[step].clone();
        }
        tf.translation = pos;
        tf.rotation = face;
        tf.scale = Vec3::splat(size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [scene-clock] Paused, the weather stands still; faster game speeds
    /// run it faster, never slower, within bounds.
    #[test]
    fn the_scene_clock_follows_the_game_speed() {
        assert_eq!(SceneClock::rate_for(true, 16.0), 0.0);
        assert_eq!(SceneClock::rate_for(false, 16.0), 1.0);
        let rates: Vec<f32> = crate::sim::SPEEDS.iter().map(|(_, m)| SceneClock::rate_for(false, *m)).collect();
        assert!(rates.windows(2).all(|r| r[1] >= r[0]), "{rates:?}");
        assert!(rates.iter().all(|r| (0.25..=6.0).contains(r)), "{rates:?}");
    }

    /// [r39-roads] (P25-7) From high up no drop stands over whole blocks,
    /// and most of the rain is still seen; in the streets nothing changes.
    #[test]
    fn only_the_drops_nearest_a_high_eye_go() {
        assert_eq!(near_fade(2.0), NEAR_FADE);
        for up in [20.0f32, 70.0, 150.0, 400.0, 1400.0] {
            let (gone, whole) = near_fade(up);
            // A streak covers this much of the ground straight below.
            let streak = STREAK * (0.1 + 0.03 * gone).min(1.0);
            assert!(streak * up / gone < up * 0.05 + 6.0, "{up} m up: {gone}");
            let (most, all) = (4.0 / 3.0 * std::f32::consts::PI * whole.powi(3), 4.0 * FAR.layers as f32 * FAR.tile.powi(3));
            assert!(most < 0.1 * all, "{up} m up: whole from {whole} m");
        }
    }

    /// [r45-rain] Wherever the eye is and however far all has fallen, the near
    /// drops are around it as far as they are seen, and one set starts where the
    /// other ends.
    #[test]
    fn the_drops_are_all_around_the_eye() {
        for of in [NEAR, FAR] {
            for (eye, t) in [(Vec3::new(3.0, 2.0, -7.0), 0.0), (Vec3::new(-1203.7, 41.0, 655.2), 13.37), (Vec3::new(900.0, 260.0, -31.9), 777.7)] {
                let moved = Vec3::new(2.1, -18.0, -1.3) * t;
                let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
                for k in 0..4 * of.layers {
                    let tf = block_at(&of, k, eye, moved);
                    for c in [Vec3::ZERO, Vec3::splat(of.tile)] {
                        let p = tf.transform_point(c);
                        (lo, hi) = (lo.min(p), hi.max(p));
                    }
                }
                let least = (eye - lo).min(hi - eye).min_element();
                assert!(least >= of.tile * 0.5 - 0.1, "{of:?}, {eye}: {least} m to the end of the blocks");
                assert!(((hi - lo) - Vec3::new(2.0, of.layers as f32, 2.0) * of.tile).abs().max_element() < 0.1);
            }
        }
        assert!(HANDOVER.1 <= NEAR.tile * 0.5);
        let (near, far) = (fade_of(true, 2.0), fade_of(false, 2.0));
        assert_eq!((near.z, near.w), (far.x, far.y));
    }

    /// [r45-rain] A quad for each drop, its corners together at its middle and
    /// told apart by where on it they are; and the shader draws a streak as long
    /// as the tests here take it to be.
    #[test]
    fn a_drop_is_one_quad_around_its_middle() {
        let m = particle_block(NEAR.drops, &NEAR, 0);
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no positions") };
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(on)) = m.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!("no corners") };
        let n = pos.len() / 4;
        assert!(on.len() == n * 4 && n.abs_diff(NEAR.drops) * 20 < NEAR.drops, "{n} drops");
        for (p, c) in pos.chunks(4).zip(on.chunks(4)) {
            assert!(p.iter().all(|q| *q == p[0]) && p[0].iter().all(|x| (0.0..=NEAR.tile).contains(x)), "{p:?}");
            assert_eq!(c, [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]);
        }
        // (Its flakes lie elsewhere on it than its neighbors'.)
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(own)) = m.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!("no numbers") };
        assert!(own.chunks(4).all(|p| p.iter().all(|q| *q == p[0] && q.iter().all(|x| (0.0..=1.0).contains(x)))));
        assert!(own.chunks(4).zip(own.chunks(4).skip(1)).all(|(p, q)| p[0] != q[0]));
        // (No two at one place: all over the block.)
        let near_a_corner = pos.chunks(4).filter(|p| p[0].iter().all(|x| *x < NEAR.tile * 0.5)).count() as f32;
        assert!((near_a_corner / n as f32 - 0.125).abs() < 0.03, "{near_a_corner} of {n} in an eighth of the block");
        assert!(NEAR_FADE_SRC.contains(&format!("v.uv.y * {:?} * min(0.1 + 0.03 * d, 1.0)", STREAK * 0.5)));
    }

    /// [r45-polish] Snow is as thick in one place as in the next. (Its squares
    /// lay anywhere in a block: here three on each other, there a hole.)
    #[test]
    fn snow_does_not_clump() {
        for of in [NEAR, FAR] {
            let m = particle_block(of.airs, &of, 7_777);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no positions") };
            const N: usize = 6;
            let mut thick = [0u32; N * N * N];
            for p in pos.chunks(4) {
                let [x, y, z] = p[0].map(|v| ((v / of.tile * N as f32) as usize).min(N - 1));
                thick[(z * N + y) * N + x] += 1;
            }
            let mean = pos.len() as f32 / 4.0 / thick.len() as f32;
            let (lo, hi) = (*thick.iter().min().unwrap() as f32, *thick.iter().max().unwrap() as f32);
            assert!(lo > mean * 0.75 && hi < mean * 1.25, "{of:?}: {lo} to {hi} squares in a cell, {mean} on average");
        }
    }

    /// [r45-polish] Each flake of a square is whole, inside its own cell, a few
    /// millimeters across from close by; from farther off it is a pixel and a
    /// half wide and only as much fainter as it is smaller than that. (They were
    /// 3 cm across, a few white balls, and as white 40 m off.)
    #[test]
    fn a_flake_is_small_and_whole() {
        use crate::render::street_mirror::tests::{empty_land, worked_out_with};
        // One square of the near set, every 1.75 mm.
        const N: usize = 396;
        let own = [381.0, 77.0, 940.0].map(|v| v / 1024.0);
        let spots: Vec<Vec4> = (0..N * N).map(|k| Vec4::new((k % N) as f32 + 0.5, (k / N) as f32 + 0.5, 0.0, 0.0) * (2.0 / N as f32) - Vec4::new(1.0, 1.0, 0.0, 0.0)).collect();
        let seen = |away: f32, share: f32| {
            let px = 2.0 * away * (0.4f32).tan() / 900.0;
            let main = format!("found[i] = vec4(flake(given[i].xy, vec3({:?}, {:?}, {:?}), vec4({:?}, {:?}, {share:?}, 0.0), {px:?}, vec2(0.002, -0.005)), 0.0, 0.0, 0.0);", own[0], own[1], own[2], NEAR.half, NEAR.cells);
            let f = worked_out_with(FLAKE_SRC, &empty_land(), true, &main, &spots, N * N, 1);
            f.chunks_exact(4).map(|c| c[0]).collect::<Vec<f32>>()
        };
        let step = 2.0 * NEAR.half / N as f32;
        let per = N / NEAR.cells as usize;
        for away in [1.5f32, 6.0, 12.0] {
            let f = seen(away, 1.0);
            let (mut flakes, mut white) = (0, 0.0f32);
            for c in 0..(NEAR.cells * NEAR.cells) as usize {
                let (cx, cy) = (c % NEAR.cells as usize, c / NEAR.cells as usize);
                let of = |x: usize, y: usize| f[(cy * per + y) * N + cx * per + x];
                let on: Vec<(usize, usize)> = (0..per * per).map(|k| (k % per, k / per)).filter(|&(x, y)| of(x, y) > 0.02).collect();
                let most = on.iter().map(|&(x, y)| of(x, y)).fold(0.0, f32::max);
                let wide = (on.iter().map(|p| p.0).max().unwrap_or(0) - on.iter().map(|p| p.0).min().unwrap_or(0)) as f32 * step;
                flakes += (most > 0.05) as u32;
                white = white.max(most);
                assert!(wide > 0.002 && wide < 0.022 + 0.0028 * away, "{away} m off a flake is {wide} m wide");
                assert!((0..per).all(|k| of(k, 0) + of(0, k) < 0.05), "{away} m off a flake is cut off");
            }
            assert_eq!(flakes, 36, "{away} m off");
            assert!(if away < 7.0 { white > 0.99 } else { white < 0.9 }, "{away} m off: {white}");
        }
        // Half as heavy a snowfall has about half the flakes.
        let sum = |share: f32| seen(1.5, share).iter().sum::<f32>();
        let half = sum(0.5) / sum(1.0);
        assert!((0.3..0.7).contains(&half), "{half}");
    }

    /// [show-weather] Hidden weather is still the sim's weather.
    #[test]
    fn hiding_the_weather_hides_only_the_drawing() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        w.landscape.params.climate = nd_sim::Climate::Temperate;
        w.weather.climate = nd_sim::Climate::Temperate;
        w.weather.cloud = 0.95;
        let mut l = Lighting { show_weather: true, ..Lighting::default() };
        assert!(precip_shown(&w, &l).is_some());
        l.show_weather = false;
        assert!(precip_shown(&w, &l).is_none());
        assert!(precip_now(&w).is_some());
    }
}
