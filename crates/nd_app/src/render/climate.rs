//! [climate] Weather you can see. When the sky is heavy (`world.weather.cloud`
//! over [`CLOUD_START`]) it rains or snows by the air temperature
//! ([`snows_at`], [r17-fixes]; Arctic and Volcanic lean to snow, deserts stay
//! dry): a few blocks of streaks or flakes round the
//! camera, scrolled down (and downwind) every frame, one shared mesh and one
//! material, nothing per particle on the CPU. Off at the Low graphics tier.
//!
//! Steam rises off every hot spot in soft puffs (much more of it on a
//! volcanic map, and in the cold), billboards like the coal smoke's.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use nd_procgen::climate::{look, Precip};
use nd_sim::World;

use super::look::Quality;
use super::{haze, smoothstep, Lighting, RenderStats};
use crate::sim::Sim;

/// Cloud cover at which rain or snow starts; it is heaviest at full cover.
pub const CLOUD_START: f32 = 0.6;
/// Side and height of one block of falling particles, metres.
const TILE: f32 = 120.0;
/// Particles per block.
const RAIN_DROPS: usize = 3000;
const SNOW_FLAKES: usize = 4000;
/// Blocks: 2 x 2 round the camera, 3 high.
const LAYERS: usize = 3;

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

/// [r17-fixes] Air temperature (°C) under which it snows, before the
/// climate's lean: a sleet band of [`SLEET_BAND`] either side of it falls
/// as one or the other, hour by hour.
pub const SNOW_BELOW_C: f32 = 1.0;
pub const SLEET_BAND: f32 = 1.0;

/// Whether what falls at `temp_c` is snow: under [`SNOW_BELOW_C`] (moved up
/// a little where the climate snows, so its sleet leans to snow), and in the
/// sleet band either side of it one or the other by `hour_hash` (0..1, the
/// same for the hour), more often snow the colder it is.
pub fn snows_at(temp_c: f32, snowy_climate: bool, hour_hash: f32) -> bool {
    let line = SNOW_BELOW_C + if snowy_climate { 0.5 } else { 0.0 };
    let snow_share = ((line + SLEET_BAND - temp_c) / (2.0 * SLEET_BAND)).clamp(0.0, 1.0);
    hour_hash < snow_share
}

/// What is falling now and how hard (0..1), if anything. [r17-fixes] Rain
/// or snow by the air temperature (`weather.temp_c`), the climate only a
/// lean (r16 photo F1: a Volcanic city snowed at 8 °C and never rained); a
/// climate that never rains (desert) stays dry.
pub fn precip_now(w: &World) -> Option<(&'static str, f32)> {
    let snowy = match look(w.landscape.params.climate).precip {
        Precip::None => return None,
        Precip::Rain => false,
        Precip::Snow => true,
    };
    let i = ((w.weather.cloud - CLOUD_START) / (1.0 - CLOUD_START)).clamp(0.0, 1.0);
    let kind = if snows_at(w.weather.temp_c, snowy, hash(w.clock.tick as u32 / 60 ^ 0x5EE7)) { "snow" } else { "rain" };
    (i > 0.0).then_some((kind, i))
}

// ── [r17-fixes] flakes and drops fade near the eye ──────────────────────────

/// (photo 2026-11-24 F12) A flake passing a metre from the camera filled
/// the view as a big white star: rain and snow fade out within
/// [`NEAR_FADE`] metres of the eye (by the fragment's distance, in the
/// material), so only the ones a few metres off and beyond are seen.
pub type PrecipMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, NearFade>;

/// Gone nearer than the first, whole from the second (metres).
pub const NEAR_FADE: (f32, f32) = (2.0, 6.0);

#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone)]
pub struct NearFade {
    /// x, y: [`NEAR_FADE`].
    #[uniform(100)]
    pub fade: Vec4,
}

impl bevy::pbr::MaterialExtension for NearFade {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        NEAR_FADE_SHADER.into()
    }
}

const NEAR_FADE_SHADER: Handle<bevy::shader::Shader> = bevy::asset::uuid_handle!("5d0c7e21-94b3-4a6f-8e1d-3b7f2a9c4e60");

const NEAR_FADE_SRC: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::main_pass_post_lighting_processing,
    mesh_view_bindings::view,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> near_fade: vec4<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let d = distance(in.world_position.xyz, view.world_position);
    let f = smoothstep(near_fade.x, near_fade.y, d);
    if f <= 0.0 {
        discard;
    }
    var out: FragmentOutput;
    out.color = pbr_input.material.base_color;
    out.color.a = out.color.a * f;
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
"#;

/// Put the near-fade shader in the shader store (at start-up).
pub(super) fn add_precip_shader(mut shaders: ResMut<Assets<bevy::shader::Shader>>) {
    let _ = shaders.insert(NEAR_FADE_SHADER.id(), bevy::shader::Shader::from_wgsl(NEAR_FADE_SRC, "nd_app/precip_near_fade.wgsl"));
}

#[derive(Component)]
pub(super) struct Precipitation {
    block: usize,
}

#[derive(Default)]
pub(super) struct PrecipState {
    rain: Option<Handle<Mesh>>,
    snow: Option<Handle<Mesh>>,
    material: Option<Handle<PrecipMaterial>>,
    spawned: bool,
    shown: Option<Precip>,
}

fn hash(k: u32) -> f32 {
    use nd_sim::hash::{fin32, top24_01, PHI32};
    top24_01(fin32(k.wrapping_mul(PHI32) ^ 0x85EB_CA6B))
}

/// One block of particles: `n` of them in a `TILE` cube (origin at a
/// corner), each two crossed vertical quads (rain: long thin streaks;
/// snow: small flakes with a flat one across).
fn particle_block(snow: bool) -> Mesh {
    let n = if snow { SNOW_FLAKES } else { RAIN_DROPS };
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let salt = if snow { 7_777 } else { 0 };
    for i in 0..n as u32 {
        let k = i * 4 + salt;
        let c = Vec3::new(hash(k) * TILE, hash(k + 1) * TILE, hash(k + 2) * TILE);
        let a = hash(k + 3) * std::f32::consts::PI;
        let (w, h) = if snow { (0.09, 0.09) } else { (0.035, 2.2) };
        let mut quad = |u: Vec3, v: Vec3| {
            let b = pos.len() as u32;
            for p in [c - u * w - v * h, c + u * w - v * h, c + u * w + v * h, c - u * w + v * h] {
                pos.push(p.to_array());
            }
            idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        };
        let u = Vec3::new(a.cos(), 0.0, a.sin());
        quad(u, Vec3::Y * 0.5);
        quad(Vec3::new(-u.z, 0.0, u.x), Vec3::Y * 0.5);
        if snow {
            quad(u, Vec3::new(-u.z, 0.0, u.x));
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; pos.len()];
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    m.insert_indices(Indices::U32(idx));
    m
}

/// Daylight on unlit particles: full by day, dim at night (the city's
/// glow still catches them a little).
fn daylight(w: &World, lighting: &Lighting) -> f32 {
    let t = if lighting.follow_clock { w.clock.day_fraction() } else { (lighting.hour / 24.0).rem_euclid(1.0) };
    let elev = ((t - 0.25) * std::f32::consts::TAU).sin();
    0.22 + 0.78 * smoothstep(-0.12, 0.3, elev)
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
    if !state.spawned {
        state.spawned = true;
        state.rain = Some(meshes.add(particle_block(false)));
        state.snow = Some(meshes.add(particle_block(true)));
        let base = StandardMaterial { base_color: Color::NONE, unlit: true, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, fog_enabled: true, ..default() };
        let mat = materials.add(PrecipMaterial { base, extension: NearFade { fade: Vec4::new(NEAR_FADE.0, NEAR_FADE.1, 0.0, 0.0) } });
        state.material = Some(mat.clone());
        let mesh = state.rain.clone().unwrap_or_default();
        for block in 0..4 * LAYERS {
            commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, Precipitation { block }));
        }
        return;
    }
    let mesh = if snow { state.snow.clone() } else { state.rain.clone() }.unwrap_or_default();
    state.shown = Some(if snow { Precip::Snow } else { Precip::Rain });
    if let Some(mut m) = state.material.as_ref().and_then(|h| materials.get_mut(h)) {
        let light = daylight(w, &lighting);
        let (rgb, a) = if snow { ([0.86, 0.89, 0.95], 0.85) } else { ([0.62, 0.68, 0.78], 0.32) };
        let a = a * (0.35 + 0.65 * intensity);
        let want = Color::linear_rgba(rgb[0] * light, rgb[1] * light, rgb[2] * light, a);
        if m.base.base_color != want {
            m.base.base_color = want;
        }
    }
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
    // [scene-clock] Game time: the snow hangs still while paused.
    let t = clock.t;
    // Rain falls fast and straight; snow slowly, drifting downwind.
    let (fall, drift) = if snow { (1.6, 1.2 + 3.0 * w.weather.wind) } else { (18.0, 1.0 + 4.0 * w.weather.wind) };
    let dir = haze::wind_dir(w.clock.tick);
    let shift = Vec3::new(dir.x * drift * t, 0.0, dir.y * drift * t);
    let shift = Vec3::new(shift.x.rem_euclid(TILE), 0.0, shift.z.rem_euclid(TILE));
    let drop = (t * fall).rem_euclid(TILE);
    let base = Vec3::new(((eye.x - shift.x) / TILE - 0.5).floor() * TILE + shift.x, (eye.y / TILE - 1.0).floor() * TILE - drop, ((eye.z - shift.z) / TILE - 0.5).floor() * TILE + shift.z);
    for (p, mut tf, mut vis, mut m) in &mut blocks {
        let (ix, iz, layer) = (p.block % 2, (p.block / 2) % 2, p.block / 4);
        if m.0 != mesh {
            m.0 = mesh.clone();
        }
        let corner = base + Vec3::new(ix as f32 * TILE, layer as f32 * TILE, iz as f32 * TILE);
        // Each block turned a quarter differently so the repeat does not show.
        let quarter = (p.block % 4) as f32 * std::f32::consts::FRAC_PI_2;
        let centre = corner + Vec3::splat(TILE * 0.5);
        *tf = Transform::from_translation(centre).with_rotation(Quat::from_rotation_y(quarter)) * Transform::from_translation(Vec3::splat(-TILE * 0.5));
        *vis = Visibility::Inherited;
    }
}

/// [r31-island] The highest the eye sees rain or snow falling round it,
/// metres (about a rain cloud's base).
const PRECIP_CEILING: f32 = 1500.0;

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
    let t = if lighting.follow_clock { w.clock.day_fraction() } else { (lighting.hour / 24.0).rem_euclid(1.0) };
    let light = haze::smoke_light(((t - 0.25) * std::f32::consts::TAU).sin());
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
    /// [r17-fixes] (photo 2026-11-24 F1) Rain or snow by the air: a storm
    /// at 8 °C rains even where the climate leans to snow, frost snows
    /// anywhere, and the sleet band falls as either.
    #[test]
    fn rain_or_snow_by_the_temperature() {
        for h in [0.0, 0.3, 0.7, 0.99] {
            assert!(!super::snows_at(8.0, true, h), "8 °C rains on a snowy map");
            assert!(!super::snows_at(4.0, false, h));
            assert!(super::snows_at(-3.0, false, h), "frost snows anywhere");
            assert!(super::snows_at(-0.5, true, h));
        }
        assert!(super::snows_at(1.0, false, 0.2) && !super::snows_at(1.0, false, 0.8), "the sleet band falls as either");
    }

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

    /// [show-weather] Hidden weather is still the sim's weather.
    #[test]
    fn hiding_the_weather_hides_only_the_drawing() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        w.landscape.params.climate = nd_sim::Climate::Temperate;
        w.weather.cloud = 0.95;
        let mut l = Lighting { show_weather: true, ..Lighting::default() };
        assert!(precip_shown(&w, &l).is_some());
        l.show_weather = false;
        assert!(precip_shown(&w, &l).is_none());
        assert!(precip_now(&w).is_some());
    }
}
