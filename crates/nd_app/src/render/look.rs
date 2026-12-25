//! [look] Grounded neon: the camera's realism effects, the graphics quality
//! tiers and the throttler that moves between them to hold the frame rate.
//!
//! - **Effects.** Screen-space ambient occlusion (Bevy's, with a radius
//!   that grows with distance so it reads at a city-builder's camera
//!   distance, `ssao_city.wgsl`), temporal anti-aliasing (lamp posts and
//!   lane markings stop shimmering), volumetric fog in a low layer of haze
//!   round the camera (light shafts between towers at a low sun, a moonlit
//!   murk at night), and reflections of the sky: the dome's colours are
//!   painted into small prefiltered cubemaps for an environment light, so
//!   glass, metal and car paint reflect the sky and the city's glow in it,
//!   and shadowed sides take the sky's colour, instead of a flat ambient.
//! - **Tiers.** [`Quality`] Low, Medium, High pick the effects; the
//!   [`QualitySetting`] (Lighting's `quality`: Auto or a fixed tier) is the
//!   player's. Auto starts at High and lets [`throttle`] step down when the
//!   frame time stays over budget and back up when it has stayed under,
//!   with hysteresis and a back-off so it does not flicker between two.
//!   [r36-light] A step down has to pay: if the frame is no quicker a few
//!   seconds after it (the main thread, not the GPU, fills the frame, as in
//!   every big city), Auto goes back up and holds there. Before, a 27,000
//!   person city fell to Low within seconds and stayed there at the same
//!   frame time as High.
//! - **One place.** [`apply_camera_effects`] derives the whole set of
//!   camera components from the tier and the view (heat vision adds
//!   motion blur and drops the fog) every frame and only touches the
//!   camera when that set changes. Nothing is stored to be put back, so a
//!   mode switched on and off cannot leave an effect behind.

use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::light::{AmbientLight, DirectionalLightShadowMap, EnvironmentMapLight, GlobalAmbientLight, FogVolume, ShadowFilteringMethod, VolumetricFog, VolumetricLight};
use bevy::pbr::ContactShadows;
use bevy::pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
use bevy::post_process::motion_blur::MotionBlur;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::prelude::*;
use bevy::render::camera::{MipBias, TemporalJitter};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use bevy::render::view::Msaa;

use super::{sky, smoothstep, Lighting, Overlays, RenderStats, SunTag};
use crate::camera::OrbitCamera;
use crate::sim::Sim;

/// A graphics quality tier.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub enum Quality {
    /// Multisampling, no ambient occlusion or volumetric fog, small shadows.
    Low,
    /// Temporal anti-aliasing and light ambient occlusion.
    Medium,
    /// Everything: full ambient occlusion, volumetric fog, big shadows.
    #[default]
    High,
}

impl Quality {
    pub fn label(self) -> &'static str {
        match self {
            Quality::Low => "Low",
            Quality::Medium => "Medium",
            Quality::High => "High",
        }
    }

    fn down(self) -> Option<Quality> {
        match self {
            Quality::Low => None,
            Quality::Medium => Some(Quality::Low),
            Quality::High => Some(Quality::Medium),
        }
    }

    fn up(self) -> Option<Quality> {
        match self {
            Quality::Low => Some(Quality::Medium),
            Quality::Medium => Some(Quality::High),
            Quality::High => None,
        }
    }
}

/// The player's graphics setting: a tier, or Auto (the throttler's pick).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum QualitySetting {
    #[default]
    Auto,
    Fixed(Quality),
}

impl QualitySetting {
    pub const ALL: [QualitySetting; 4] = [QualitySetting::Auto, QualitySetting::Fixed(Quality::Low), QualitySetting::Fixed(Quality::Medium), QualitySetting::Fixed(Quality::High)];

    pub fn label(self) -> &'static str {
        match self {
            QualitySetting::Auto => "Auto",
            QualitySetting::Fixed(q) => q.label(),
        }
    }

    /// `auto`, `low`, `medium`, `high` (any case).
    pub fn parse(s: &str) -> Option<QualitySetting> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(QualitySetting::Auto),
            "low" => Some(QualitySetting::Fixed(Quality::Low)),
            "medium" | "med" => Some(QualitySetting::Fixed(Quality::Medium)),
            "high" => Some(QualitySetting::Fixed(Quality::High)),
            _ => None,
        }
    }

    /// The starting setting: `ND_QUALITY` if set to one of the above, else
    /// [settings] the one saved from the Settings window, else Auto.
    pub fn from_env() -> QualitySetting {
        std::env::var("ND_QUALITY").ok().and_then(|v| QualitySetting::parse(&v)).or_else(|| crate::ui::theme::saved_quality().and_then(|v| QualitySetting::parse(&v))).unwrap_or_default()
    }
}

/// What the renderer is running at, for the Dev window and the API.
#[derive(Clone, Debug, Default)]
pub struct Graphics {
    /// The tier in force (the setting's, or Auto's current pick).
    pub tier: Quality,
    /// Frame time, smoothed over about a second, in milliseconds.
    pub frame_ms: f32,
    /// Of which the sim's ticks, smoothed the same way.
    pub sim_ms: f32,
    /// Tier changes Auto has made this run.
    pub steps: u32,
    /// Why Auto last moved (or holds), in a few words.
    pub reason: &'static str,
    /// The effects on the camera now, e.g. "TAA · SSAO high · vol. fog".
    pub effects: String,
    /// [saves] The last [`LONG_FRAMES_KEPT`] frames that took over
    /// [`LONG_FRAME_MS`] (a hitch the player feels), oldest first: the
    /// frame's milliseconds, the sim tick's milliseconds in the frame after
    /// it, and the sim's tick then. Loads and new cities are left out.
    pub long_frames: std::collections::VecDeque<(f32, f32, u64)>,
}

/// [saves] A frame this long is a hitch: kept in [`Graphics::long_frames`].
/// (A 17,000-person city's frames are 150-300 ms anyway: one tick each.)
pub const LONG_FRAME_MS: f32 = 500.0;
/// [saves] Seconds after a load before frames count as hitches.
pub const LONG_FRAME_AFTER: f32 = 5.0;
/// [saves] How many hitches are kept.
pub const LONG_FRAMES_KEPT: usize = 24;

/// Frame time Auto aims at: 60 frames a second.
pub const TARGET_MS: f32 = 1000.0 / 60.0;
/// Step down when the smoothed frame time stays above this (about 53 fps)
/// for [`DOWN_AFTER`] seconds.
const DOWN_MS: f32 = 18.8;
const DOWN_AFTER: f32 = 2.0;
/// Step up when it stays below this (about 58 fps; with vsync on a 60 Hz
/// screen a frame never comes in under 16.7 ms) for the current wait.
const UP_MS: f32 = 17.2;
/// The first wait before trying a tier up; doubled every time a step up
/// has to be taken back, up to [`UP_WAIT_MAX`], and reset after a step up
/// holds for [`UP_HELD`] seconds.
const UP_WAIT: f32 = 8.0;
const UP_WAIT_MAX: f32 = 240.0;
const UP_HELD: f32 = 30.0;
/// After any change, measurements are ignored this long: pipelines for the
/// new effects compile and the first frames are slow for that reason only.
const SETTLE: f32 = 3.0;
/// [r36-light] Seconds measured after a step down (once settled) before
/// judging whether it bought time.
const PROBE: f32 = 3.0;
/// A step down must make the frame at least this much quicker to stay.
const PROBE_GAIN: f32 = 0.9;
/// Seconds a step down that bought nothing is not tried again; doubled
/// each time it is tried and fails, up to [`BLOCK_MAX`].
const BLOCK: f32 = 90.0;
const BLOCK_MAX: f32 = 720.0;

/// The throttler's state.
#[derive(Resource)]
pub(super) struct Throttle {
    tier: Quality,
    ema_ms: f32,
    sim_ms: f32,
    over: f32,
    under: f32,
    settle: f32,
    up_wait: f32,
    /// Seconds since the last step up, while it may still be taken back.
    since_up: Option<f32>,
    steps: u32,
    reason: &'static str,
    /// [saves] Seconds since a city was loaded or started: hitches before
    /// [`LONG_FRAME_AFTER`] are the meshes being built, not play.
    since_city: f32,
    /// [r36-light] A step down on trial: the tier it left, the smoothed
    /// frame time before it, and the seconds measured since it settled.
    probe: Option<(Quality, f32, f32)>,
    /// [r36-light] A tier Auto does not step down from (a step down from it
    /// bought no time), and the seconds left on that.
    blocked: Option<(Quality, f32)>,
    block_for: f32,
    /// [r36-light2] The view (orbit target x, z and distance) when the
    /// block was set: a very different view is another frame, so the block
    /// and its back-off are dropped.
    block_view: Option<Vec3>,
}

impl Default for Throttle {
    fn default() -> Self {
        Self { tier: Quality::High, ema_ms: TARGET_MS, sim_ms: 0.0, over: 0.0, under: 0.0, settle: SETTLE, up_wait: UP_WAIT, since_up: None, steps: 0, reason: "starting", since_city: 0.0, probe: None, blocked: None, block_for: BLOCK, block_view: None }
    }
}

impl Throttle {
    /// One frame of `dt` seconds, `sim_ms` of it spent ticking the sim.
    /// Returns the tier to draw at.
    fn step(&mut self, setting: QualitySetting, dt: f32, sim_ms: f32) -> Quality {
        let ms = dt * 1000.0;
        // Loads, rebuilds and window drags: not the renderer's steady cost.
        if ms > 250.0 {
            self.over = 0.0;
            self.under = 0.0;
        } else {
            let k = (dt / 0.8).min(1.0);
            self.ema_ms += (ms - self.ema_ms) * k;
            self.sim_ms += (sim_ms - self.sim_ms) * k;
        }
        if let QualitySetting::Fixed(q) = setting {
            if self.tier != q {
                self.tier = q;
                self.probe = None;
                self.reset("fixed by the setting");
            }
            self.reason = "fixed by the setting";
            return q;
        }
        if ms > 250.0 {
            return self.tier;
        }
        if self.settle > 0.0 {
            self.settle -= dt;
            return self.tier;
        }
        if let Some((_, left)) = self.blocked.as_mut() {
            *left -= dt;
            if *left <= 0.0 {
                self.blocked = None;
            }
        }
        // [r36-light] Judge a step down on trial: back up if it bought
        // nothing, and do not try it again for a while.
        if let Some((from, before, measured)) = self.probe.as_mut() {
            *measured += dt;
            if *measured < PROBE {
                return self.tier;
            }
            let (from, before) = (*from, *before);
            self.probe = None;
            if self.ema_ms <= before * PROBE_GAIN {
                // [r36-light2] It paid: the frame is the GPU's again.
                self.block_for = BLOCK;
            } else {
                self.tier = from;
                self.steps += 1;
                self.blocked = Some((from, self.block_for));
                self.block_for = (self.block_for * 2.0).min(BLOCK_MAX);
                self.since_up = None;
                self.reset("holding: a lower tier bought no time (the CPU fills the frame)");
                return self.tier;
            }
        }
        if let Some(t) = self.since_up.as_mut() {
            *t += dt;
            if *t > UP_HELD {
                self.since_up = None;
                self.up_wait = UP_WAIT;
            }
        }
        if self.ema_ms > DOWN_MS {
            self.over += dt;
            self.under = 0.0;
        } else if self.ema_ms < UP_MS {
            self.under += dt;
            self.over = 0.0;
        } else {
            self.over = 0.0;
            self.under = 0.0;
        }
        // A frame the sim fills is not the renderer's fault: cutting
        // effects would not buy it back.
        let sim_bound = self.sim_ms > 0.5 * self.ema_ms;
        if self.over > DOWN_AFTER {
            if sim_bound {
                self.reason = "holding: the sim fills the frame";
                self.over = 0.0;
            } else if self.blocked.is_some_and(|(t, _)| t == self.tier) {
                self.reason = "holding: a lower tier bought no time (the CPU fills the frame)";
                self.over = 0.0;
            } else if let Some(q) = self.tier.down() {
                // A step up that could not hold: wait longer next time.
                if self.since_up.take().is_some() {
                    self.up_wait = (self.up_wait * 2.0).min(UP_WAIT_MAX);
                }
                self.probe = Some((self.tier, self.ema_ms, 0.0));
                self.tier = q;
                self.steps += 1;
                self.reset("stepped down: over budget");
            } else {
                self.reason = "lowest tier, over budget";
                self.over = 0.0;
            }
        } else if self.under > self.up_wait {
            if let Some(q) = self.tier.up() {
                self.tier = q;
                self.steps += 1;
                self.since_up = Some(0.0);
                self.reset("stepped up: under budget");
            } else {
                self.reason = "highest tier";
                self.under = 0.0;
            }
        }
        self.tier
    }

    /// [r36-light2] Another city, or a very different view (the target
    /// moved more than 400 m or the distance changed more than twice): what
    /// a step down buys there is not known, so the block and its back-off
    /// go. `view` is the orbit target's x, z and the distance; `None` a load.
    fn view_changed(&mut self, view: Option<Vec3>) {
        let moved = match (view, self.block_view) {
            (Some(v), Some(b)) => Vec2::new(v.x - b.x, v.y - b.y).length() > 400.0 || (v.z.max(1.0) / b.z.max(1.0)).ln().abs() > std::f32::consts::LN_2,
            (None, _) => true,
            (Some(_), None) => false,
        };
        if moved {
            self.blocked = None;
            self.block_for = BLOCK;
            self.block_view = None;
        }
    }

    fn reset(&mut self, reason: &'static str) {
        self.over = 0.0;
        self.under = 0.0;
        self.settle = SETTLE;
        self.reason = reason;
    }
}

/// Effects switched off for profiling: `ND_LOOK_OFF=env,haze,ssao,taa,volumetric`
/// (and `clouds,mist`, read by `clouds`).
pub(super) fn off(name: &str) -> bool {
    use std::sync::OnceLock;
    static OFF: OnceLock<Vec<String>> = OnceLock::new();
    OFF.get_or_init(|| std::env::var("ND_LOOK_OFF").unwrap_or_default().split(',').map(|s| s.trim().to_ascii_lowercase()).collect()).iter().any(|s| s == name)
}

/// Anti-aliasing: temporal (needs no multisampling), or 4x multisampling.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Aa {
    Taa,
    Msaa4,
}

/// Everything the tier and the view put on the camera.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Fx {
    aa: Aa,
    ssao: Option<ScreenSpaceAmbientOcclusionQualityLevel>,
    /// Volumetric fog ray-march steps.
    volumetric: Option<u32>,
    motion_blur: bool,
    shadow_map: usize,
    bloom_mip: u32,
    /// [r36-light] Screen-space contact shadows (where things meet the
    /// ground and in the corners the shadow map is too coarse for).
    contact: bool,
}

impl Fx {
    fn of(tier: Quality, heat: bool) -> Fx {
        let mut fx = match tier {
            Quality::High => Fx { aa: Aa::Taa, ssao: Some(ScreenSpaceAmbientOcclusionQualityLevel::High), volumetric: Some(40), motion_blur: false, shadow_map: 4096, bloom_mip: 512, contact: true },
            // [r36-light] Medium: SSAO Medium (was Low) and contact
            // shadows: cheap beside the frame's CPU-bound cost.
            Quality::Medium => Fx { aa: Aa::Taa, ssao: Some(ScreenSpaceAmbientOcclusionQualityLevel::Medium), volumetric: None, motion_blur: false, shadow_map: 2048, bloom_mip: 512, contact: true },
            Quality::Low => Fx { aa: Aa::Msaa4, ssao: None, volumetric: None, motion_blur: false, shadow_map: 2048, bloom_mip: 256, contact: false },
        };
        if heat {
            // The drone's sensor smears what moves; its sky is black.
            fx.motion_blur = true;
            fx.volumetric = None;
        }
        if off("ssao") {
            fx.ssao = None;
        }
        if off("volumetric") {
            fx.volumetric = None;
        }
        if off("taa") && fx.aa == Aa::Taa {
            fx.aa = Aa::Msaa4;
        }
        fx
    }

    fn describe(&self) -> String {
        let mut parts = vec![match self.aa {
            Aa::Taa => "TAA".to_string(),
            Aa::Msaa4 => "MSAA 4x".to_string(),
        }];
        if let Some(q) = self.ssao {
            parts.push(format!("SSAO {}", format!("{q:?}").to_lowercase()));
        }
        if let Some(s) = self.volumetric {
            parts.push(format!("vol. fog {s}"));
        }
        if self.motion_blur {
            parts.push("motion blur".into());
        }
        parts.push(format!("shadows {}", self.shadow_map));
        if self.contact {
            parts.push("contact shadows".into());
        }
        parts.join(" · ")
    }
}

pub(super) struct LookPlugin;

/// Bevy's volumetric fog shader with the ambient light scattered in by the
/// fog itself (see the file's header).
const VOLUMETRIC_FOG_WGSL: &str = include_str!("volumetric_fog_city.wgsl");

impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        // The SSAO shader with a city-scale radius in place of Bevy's own
        // (registered under the same embedded path, so Bevy's pipeline
        // loads this one). The default plugins are added before ours.
        if let Some(reg) = app.world().get_resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>() {
            reg.insert_asset(std::path::PathBuf::new(), std::path::Path::new("bevy_pbr/ssao/ssao.wgsl"), include_str!("ssao_city.wgsl").as_bytes());
            // [haze] The volumetric fog shader with its ambient term fixed
            // (Bevy's painted the full, unexposed ambient over anything a
            // few metres from the camera: the white wash of a low view at
            // High). See the header of `volumetric_fog_city.wgsl`.
            reg.insert_asset(std::path::PathBuf::new(), std::path::Path::new("bevy_pbr/volumetric_fog/volumetric_fog.wgsl"), VOLUMETRIC_FOG_WGSL.as_bytes());
        }
        app.init_resource::<Throttle>()
            .init_resource::<SkyCube>()
            .init_resource::<AppliedFx>()
            .add_systems(Update, throttle.before(crate::sim::SimSet::Sync))
            .add_systems(PostUpdate, (apply_camera_effects, sync_sky_reflections, sync_fog_volume, sync_grade).chain().after(super::heat::apply_heat));
    }
}

/// The effects last put on the camera.
#[derive(Resource, Default)]
struct AppliedFx(Option<Fx>);

/// Measure the frame and pick the tier (see [`Throttle`]).
fn throttle(time: Res<Time<Real>>, sim: Res<Sim>, lighting: Res<Lighting>, cams: Query<&OrbitCamera>, mut state: ResMut<Throttle>, mut stats: ResMut<RenderStats>) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let view = cams.iter().next().map(|c| Vec3::new(c.target.x, c.target.z, c.distance));
    if sim.full_rebuild {
        // A city just loaded: the next frames rebuild every mesh.
        state.settle = SETTLE;
        state.since_city = 0.0;
        state.view_changed(None);
    } else if let Some(v) = view {
        state.view_changed(Some(v));
    }
    // The frame that builds the new city's meshes comes after the flag
    // clears: counted from the frame before it.
    let settled = state.since_city > LONG_FRAME_AFTER;
    state.since_city += dt;
    let tier = state.step(lighting.quality, dt, sim.tick_ms);
    if state.blocked.is_some() && state.block_view.is_none() {
        state.block_view = view;
    }
    let g = &mut stats.graphics;
    if dt * 1000.0 > LONG_FRAME_MS && !sim.full_rebuild && settled {
        if g.long_frames.len() >= LONG_FRAMES_KEPT {
            g.long_frames.pop_front();
        }
        g.long_frames.push_back((dt * 1000.0, sim.tick_ms, sim.world.clock.tick));
    }
    g.tier = tier;
    g.frame_ms = state.ema_ms;
    g.sim_ms = state.sim_ms;
    g.steps = state.steps;
    g.reason = state.reason;
}

/// Put the tier's and the view's effects on the camera; reset TAA's
/// history when the camera jumps (a remote pose, a follow starting), so a
/// cut does not smear the old view into the new.
#[allow(clippy::type_complexity)]
fn apply_camera_effects(
    mut commands: Commands,
    lighting: Res<Lighting>,
    mut stats: ResMut<RenderStats>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    mut cams: Query<(Entity, &mut Msaa, &mut Bloom, Option<&mut TemporalAntiAliasing>, &GlobalTransform), With<OrbitCamera>>,
    mut sun: Query<(Entity, Has<VolumetricLight>, &mut DirectionalLight), With<SunTag>>,
    mut applied: ResMut<AppliedFx>,
    mut last_pose: Local<Option<(Vec3, Vec3)>>,
) {
    let Ok((cam, mut msaa, mut bloom, taa, tf)) = cams.single_mut() else { return };
    let fx = Fx::of(stats.graphics.tier, lighting.heat);
    // A cut: more than 40 m or about 10 degrees in one frame.
    let pose = (tf.translation(), tf.forward().as_vec3());
    let cut = last_pose.is_some_and(|(p, f)| p.distance(pose.0) > 40.0 || f.dot(pose.1) < 0.985);
    *last_pose = Some(pose);
    if let Some(mut taa) = taa {
        if cut {
            taa.reset = true;
        }
    }
    for (e, has, _) in &sun {
        if !has {
            commands.entity(e).insert(VolumetricLight);
        }
    }
    if applied.0 == Some(fx) {
        return;
    }
    for (_, _, mut light) in &mut sun {
        light.contact_shadows_enabled = fx.contact;
    }
    applied.0 = Some(fx);
    stats.graphics.effects = fx.describe();
    let mut ec = commands.entity(cam);
    // Off with everything this system manages, then on with the wanted set
    // (TAA's required jitter and mip bias come off with it explicitly:
    // required components stay when the component that pulled them in goes).
    ec.remove::<(TemporalAntiAliasing, TemporalJitter, MipBias, ScreenSpaceAmbientOcclusion, VolumetricFog, MotionBlur, DepthPrepass, NormalPrepass, MotionVectorPrepass, ContactShadows)>();
    // [r36-light] Soft shadow edges: a rotated kernel that TAA averages over
    // frames (no shimmer), else the fixed Gaussian.
    ec.insert(if fx.aa == Aa::Taa { ShadowFilteringMethod::Temporal } else { ShadowFilteringMethod::Gaussian });
    if fx.contact {
        ec.insert(ContactShadows { linear_steps: 8, thickness: 0.35, length: 0.8 });
    }
    let depth = fx.aa == Aa::Taa || fx.ssao.is_some() || fx.motion_blur || fx.volumetric.is_some() || fx.contact;
    if depth {
        ec.insert(DepthPrepass);
    }
    if fx.aa == Aa::Taa || fx.motion_blur {
        ec.insert(MotionVectorPrepass);
    }
    if fx.aa == Aa::Taa {
        ec.insert(TemporalAntiAliasing::default());
    }
    if let Some(q) = fx.ssao {
        // Thickness to match the radius's city scale (`ssao_city.wgsl`).
        ec.insert((NormalPrepass, ScreenSpaceAmbientOcclusion { quality_level: q, constant_object_thickness: 1.0 }));
    }
    if let Some(steps) = fx.volumetric {
        // Ambient light for the haze: set from the sky by `sync_fog_volume`.
        ec.insert(VolumetricFog {
            ambient_color: Color::BLACK,
            ambient_intensity: SKY_NITS,
            // Ray starts dithered per pixel; TAA blends the steps away.
            jitter: if fx.aa == Aa::Taa { 8.0 } else { 0.0 },
            step_count: steps,
        });
    }
    if fx.motion_blur {
        ec.insert(MotionBlur { shutter_angle: 1.25, samples: 3 });
    }
    *msaa = if fx.aa == Aa::Msaa4 { Msaa::Sample4 } else { Msaa::Off };
    if shadow_map.size != fx.shadow_map {
        shadow_map.size = fx.shadow_map;
    }
    bloom.max_mip_dimension = fx.bloom_mip;
}

// ── tone, grade, bloom and the photo focus ──────────────────────────────────

/// [r36-light] The tone curve: how the scene's light is mapped to the
/// screen. ACES by default (the film curve of most realistic games: deep
/// shade and sunlit walls far apart, saturated mid-tones, bright neon
/// rolling towards white); AgX and Tony McMapface came out flat and milky
/// beside it on the same view, and stay for comparing (`graphics {tone}`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ToneCurve {
    Agx,
    TonyMcMapface,
    #[default]
    Aces,
    Filmic,
}

impl ToneCurve {
    pub const ALL: [ToneCurve; 4] = [ToneCurve::Agx, ToneCurve::TonyMcMapface, ToneCurve::Aces, ToneCurve::Filmic];
    pub fn label(self) -> &'static str {
        match self {
            ToneCurve::Agx => "agx",
            ToneCurve::TonyMcMapface => "tony",
            ToneCurve::Aces => "aces",
            ToneCurve::Filmic => "filmic",
        }
    }
    pub fn parse(s: &str) -> Option<ToneCurve> {
        Self::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(s.trim()))
    }
    fn tonemapping(self) -> Tonemapping {
        match self {
            ToneCurve::Agx => Tonemapping::AgX,
            ToneCurve::TonyMcMapface => Tonemapping::TonyMcMapface,
            ToneCurve::Aces => Tonemapping::AcesFitted,
            ToneCurve::Filmic => Tonemapping::BlenderFilmic,
        }
    }
}

/// [r36-light] The colour grade for the hour: warm sunlit afternoons (white
/// balance follows the sun down), a softer curve by clear day, highlights
/// eased off; cooler at night with the neon's saturation kept. `photo`
/// is photo mode's preset: a touch more color, and more contrast after dark.
pub(super) fn grade(daylight: f32, low_sun: f32, overcast: f32, adapt_ev: f32, photo: bool, legend: bool) -> ColorGrading {
    let night = 1.0 - daylight;
    let clear_day = daylight * (1.0 - overcast);
    let p = if photo { 1.0 } else { 0.0 };
    // [r43-light] The clear day's own curve. The ACES curve crushes what is
    // darkest (a shaded asphalt street was black) and burns out what is
    // brightest: a gamma opens the first, and a stronger one in the highlights
    // rolls the second off, so sunlit concrete, white walls and the sky keep
    // their texture and only the sun, its glint and lit signs reach white.
    // It gives way before sunset: dusk, night and gray days keep the plain one.
    // Bevy blends shadows into midtones through the highlights' numbers, which
    // would draw an edge along every soft shadow, so by then there are no
    // shadows to blend: the midtones reach down to black. Contrast turns
    // around middle gray and would crush them, so it is gone first.
    let clear = if legend { 0.0 } else { clear_day };
    let soft = smoothstep(0.45, 0.8, clear);
    let contrast = 1.0 + (0.07 + 0.05 * p - 0.04 * overcast) * (1.0 - (2.0 * soft).min(1.0));
    let gamma = 1.0 + 0.15 * clear + 0.1 * soft;
    let ev = if legend { 0.25 * clear_day } else { -0.4 * clear - 0.2 * soft };
    ColorGrading {
        global: ColorGradingGlobal {
            // [r43-light] Down by clear day (a quarter stop up before):
            // exposed for the sunlit side, the shade falls into place.
            // [r36-light2] Plus the camera opening up for a dimmer scene (a
            // grey day, the low sun, the twilight: `SkyLook::adapt_ev`).
            // `legend` (a map layer, heat vision: colors that are a scale) keeps
            // the quarter up and the plain curve they were chosen under.
            exposure: ev + adapt_ev,
            temperature: 0.01 * low_sun * clear_day - 0.025 * night,
            tint: 0.0,
            hue: 0.0,
            // The highlights' gamma pales strong colors a little; this gives
            // it back after the curve. (Before it, more than a touch turns a
            // sunlit orange netting lemon yellow: its blue goes below nothing.)
            post_saturation: 1.0 + 0.06 * soft + 0.04 * p,
            midtones_range: (0.2 - 0.35 * (2.0 * soft - 1.0).max(0.0))..0.7,
        },
        shadows: ColorGradingSection { saturation: 0.95 + 0.12 * night, contrast: 1.0, gamma, gain: 1.0, lift: 0.0 },
        midtones: ColorGradingSection { saturation: 1.06 + 0.04 * p, contrast, gamma, gain: 1.0, lift: 0.0 },
        highlights: ColorGradingSection { saturation: 0.92 + 0.1 * night + 0.14 * soft, contrast: 1.0, gamma: gamma + 0.25 * soft, gain: 1.0 - 0.14 * soft, lift: 0.0 },
    }
}

/// [r36-light] Bloom on what is really bright only: the sky round the sun
/// and lamps, neon and lit windows at night. Additive over a threshold
/// (above a sunlit white wall by day), where it was an energy-conserving
/// blend of the whole picture, a soft veil over every view.
fn bloom_for(night: f32) -> (f32, f32) {
    // (intensity, threshold)
    (0.05 + 0.09 * night, 3.2 + (0.8 - 3.2) * night)
}

/// The f-number that blurs something twice as far as the focus by about
/// `coc_px` pixels of a `height_px` view (a miniature's shallow focus; no
/// real lens stops down this far, so it is computed, not chosen).
fn tilt_shift_stops(focus_m: f32, fov: f32, sensor_h: f32, height_px: f32, coc_px: f32) -> f32 {
    let focal = sensor_h / (2.0 * (fov * 0.5).tan());
    (focal * focal * 0.5 * height_px / (focus_m.max(1.0) * sensor_h * coc_px)).max(1e-4)
}

/// [r43-light] By clear day a street camera opens up this many stops (the
/// eye down there is adapted to the shaded street, not to the sunlit roofs),
/// and every camera this much for the low sun.
const STREET_EV: f32 = 0.4;
const LOW_SUN_EV: f32 = 0.5;

/// [r36-light] Tone curve, grade, bloom and photo mode's tilt-shift focus,
/// rewritten only when they change. Heat vision keeps its own bloom.
#[allow(clippy::type_complexity)]
fn sync_grade(
    mut commands: Commands,
    look: Res<sky::SkyLook>,
    lighting: Res<Lighting>,
    flags: Res<crate::ui::UiFlags>,
    mut cams: Query<(Entity, &OrbitCamera, &Projection, &mut Tonemapping, Option<&mut ColorGrading>, &mut Bloom, Option<&mut DepthOfField>)>,
    mode: Res<crate::camera::CameraMode>,
    overlays: Res<Overlays>,
    mut last: Local<Option<(i32, i32, i32, i32, bool, bool, ToneCurve)>>,
) {
    let Ok((cam, orbit, proj, mut tone, grading, mut bloom, dof)) = cams.single_mut() else { return };
    let photo = flags.photo_mode;
    // The focus follows the orbit target every frame.
    let tilt = photo && lighting.tilt_shift && !lighting.heat && !mode.street();
    match (tilt, dof) {
        (true, Some(mut d)) => {
            let fov = if let Projection::Perspective(p) = proj { p.fov } else { 0.8 };
            let stops = tilt_shift_stops(orbit.distance, fov, d.sensor_height, 1080.0, 14.0);
            if (d.focal_distance - orbit.distance).abs() > 0.5 || (d.aperture_f_stops / stops - 1.0).abs() > 0.02 {
                d.focal_distance = orbit.distance;
                d.aperture_f_stops = stops;
            }
        }
        (true, None) => {
            commands.entity(cam).insert(DepthOfField { mode: DepthOfFieldMode::Bokeh, focal_distance: orbit.distance, max_circle_of_confusion_diameter: 40.0, ..default() });
        }
        (false, Some(_)) => {
            commands.entity(cam).remove::<DepthOfField>();
        }
        (false, None) => {}
    }
    let low_sun = 1.0 - smoothstep(0.08, 0.5, look.sun_dir.y.abs());
    let overcast = look.day.as_ref().map_or(0.0, |d| d.overcast);
    // A map layer's colors are a legend and heat vision's a scale: they mean
    // the same at any hour, so neither gets the night's longer exposure.
    let legend = lighting.heat || crate::map_layers::active(&overlays).is_some();
    let plain = !mode.street() && !legend;
    let clear = look.daylight * (1.0 - overcast);
    let open_up = if legend { 0.0 } else { LOW_SUN_EV * low_sun * clear + if mode.street() { STREET_EV * clear } else { 0.0 } };
    let ev = look.adapt_ev + open_up + if plain { wide_night_ev(look.daylight, orbit.distance) } else { 0.0 };
    let key = ((look.daylight * 64.0).round() as i32, (low_sun * 32.0).round() as i32, (overcast * 16.0).round() as i32, (ev * 32.0).round() as i32, photo, legend, lighting.tone);
    if *last == Some(key) && grading.is_some() {
        return;
    }
    *last = Some(key);
    let want = lighting.tone.tonemapping();
    if *tone != want {
        *tone = want;
    }
    let g = grade(look.daylight, low_sun, overcast, ev, photo, legend);
    match grading {
        Some(mut c) => *c = g,
        None => {
            commands.entity(cam).insert(g);
        }
    }
    if !lighting.heat {
        let (intensity, threshold) = bloom_for(1.0 - look.daylight);
        bloom.intensity = intensity;
        bloom.low_frequency_boost = 0.5;
        bloom.composite_mode = BloomCompositeMode::Additive;
        bloom.prefilter = BloomPrefilter { threshold, threshold_softness: 0.5 };
    }
}

/// [r42-look] (B21) How many stops the camera opens up for a wide night view
/// from `distance` meters: a photographer (and the eye) gives a skyline
/// across the harbor two or three times the light of a neon street seen from
/// its sidewalk, whose own lamps are bright enough. None in the street, by
/// day, or over a view whose colors are read off a scale ([`sync_grade`]).
pub(super) fn wide_night_ev(daylight: f32, distance: f32) -> f32 {
    1.35 * (1.0 - smoothstep(0.0, 0.35, daylight)) * smoothstep(200.0, 1400.0, distance)
}

// ── reflections of the sky ──────────────────────────────────────────────────

/// Side of each face of the sharpest level of the reflection cubemap; each
/// further level halves it, down to 1 (six levels), and stands for a
/// rougher surface (Bevy samples level `roughness * 5`).
const SPECULAR: u32 = 32;
/// Side of the faces of the diffuse (irradiance) cubemap.
const DIFFUSE: u32 = 8;
/// Brightness of the reflections against the dome: the dome is unlit (its
/// colours go to the screen as they are), lit surfaces are scaled by the
/// camera's exposure (EV100 9.7 by default, about 1/1000), so 1000 makes a
/// mirror show the dome as bright as the dome itself.
const SKY_NITS: f32 = 1000.0;
/// The reflections are kept below the dome's brightness: at a grazing
/// angle every surface turns mirror (Fresnel), and full-strength
/// reflections of the glowing horizon washed the colour out of paint and
/// asphalt alike. The sky's diffuse light stays at full strength.
const SPECULAR_SCALE: f32 = 0.18;
/// At night the environment light is dimmed further: the dome's haze is
/// painted brighter than the light it really gives, so the streets stay
/// dark between the neon.
const NIGHT_ENV: f32 = 0.55;
/// [r45-crew] In the street at night the eye adapts to the dark between the
/// lamps: there the light off the sky, the haze and the walls counts this many
/// times what it does in a view over the city. A street lay a hundred times
/// darker there than under its lamps, and the people in it were black; under a
/// lamp it changes next to nothing.
const STREET_FILL: f32 = 3.0;
/// Seconds between repaints at most: the sky changes slowly, and a repaint
/// is a couple of milliseconds on the main thread.
const REPAINT_EVERY: f32 = 0.5;

#[derive(Resource, Default)]
pub(super) struct SkyCube {
    maps: Option<(Handle<Image>, Handle<Image>)>,
    painted: Option<u64>,
    /// Seconds since the maps were last repainted.
    age: f32,
}

/// Linear float to half float bits (no NaN or denormal handling: sky
/// colours are small and positive).
fn half(x: f32) -> [u8; 2] {
    let b = x.max(0.0).to_bits();
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let h: u16 = if exp <= 0 {
        0
    } else if exp >= 31 {
        0x7bff
    } else {
        ((exp as u16) << 10) | ((b & 0x7f_ffff) >> 13) as u16
    };
    h.to_le_bytes()
}

/// The direction through texel `(x, y)` of cube face `face` (+X, -X, +Y,
/// -Y, +Z, -Z, as wgpu lays out a cube texture).
fn cube_dir(face: u32, x: u32, y: u32, n: u32) -> Vec3 {
    let u = 2.0 * (x as f32 + 0.5) / n as f32 - 1.0;
    let v = 2.0 * (y as f32 + 0.5) / n as f32 - 1.0;
    let d = match face {
        0 => Vec3::new(1.0, -v, -u),
        1 => Vec3::new(-1.0, -v, u),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v),
        4 => Vec3::new(u, -v, 1.0),
        _ => Vec3::new(-u, -v, -1.0),
    };
    d.normalize()
}

/// What a reflection sees in direction `d`: the dome above the horizon;
/// below it the city, the haze near the horizon fading into the ground
/// (`SkyLook::ground`: [r36-light] sunlit and skylit by day, the warm
/// bounce in the shade).
fn env_radiance(look: &sky::SkyLook, d: Vec3) -> [f32; 3] {
    if d.y < 0.0 {
        let k = (1.0 + d.y * 4.0).max(0.0);
        let (h, g) = (look.horizon, look.ground);
        [g[0] + (h[0] - g[0]) * k, g[1] + (h[1] - g[1]) * k, g[2] + (h[2] - g[2]) * k]
    } else {
        sky::sky_color(look, d)
    }
}

/// The sky blurred over a cone of half-angle `spread` (radians) round `d`:
/// the centre and two rings, weighted towards the middle as a glossy lobe
/// is.
fn env_blurred(look: &sky::SkyLook, d: Vec3, spread: f32) -> [f32; 3] {
    if spread < 0.01 {
        return env_radiance(look, d);
    }
    let t = d.any_orthonormal_vector();
    let b = d.cross(t);
    let mut sum = env_radiance(look, d);
    let mut w = 1.0;
    for (angle, count, weight) in [(spread * 0.5, 6, 0.8), (spread, 10, 0.45)] {
        let (s, c) = angle.sin_cos();
        for i in 0..count {
            let a = i as f32 / count as f32 * std::f32::consts::TAU + angle;
            let dir = (d * c + (t * a.cos() + b * a.sin()) * s).normalize();
            let r = env_radiance(look, dir);
            for k in 0..3 {
                sum[k] += r[k] * weight;
            }
            w += weight;
        }
    }
    [sum[0] / w, sum[1] / w, sum[2] / w]
}

fn push_rgba(out: &mut Vec<u8>, c: [f32; 3]) {
    for ch in [c[0], c[1], c[2], 1.0] {
        out.extend_from_slice(&half(ch));
    }
}

/// The reflection cubemap with its levels, face by face (each face with
/// all its levels, Bevy's default layout): level `i` blurred as a surface
/// of perceptual roughness `i / 5` would see it.
fn specular_bytes(look: &sky::SkyLook) -> Vec<u8> {
    let levels = SPECULAR.trailing_zeros() + 1;
    let mut out = Vec::new();
    for face in 0..6 {
        for level in 0..levels {
            let n = SPECULAR >> level;
            let roughness = level as f32 / (levels - 1) as f32;
            // GGX's lobe widens with the square of the roughness.
            let spread = (roughness * roughness * 1.4).min(1.2);
            for y in 0..n {
                for x in 0..n {
                    let c = env_blurred(look, cube_dir(face, x, y, n), spread);
                    push_rgba(&mut out, [c[0] * SPECULAR_SCALE, c[1] * SPECULAR_SCALE, c[2] * SPECULAR_SCALE]);
                }
            }
        }
    }
    out
}

/// [r43-light] How much of the clear sky's light a shaded wall gets, and level
/// ground (over the sky's own: the sunlit walls around it light it too, and
/// asphalt in the shade was close to black), and how far its blue is taken to
/// gray.
const SHADE_WALL: f32 = 0.65;
const SHADE_GROUND: f32 = 1.35;
const SHADE_NEUTRAL: f32 = 0.4;

/// [r43-light] The sky's light on a surface in the shade. On a clear day a
/// street's shade is lit by a slice of the sky and by the sunlit walls and
/// ground around it, not by the whole blue dome over an open field: less of
/// it on the walls, and closer to neutral. Under an overcast, and at dusk and
/// night, the sky is the light and stays as it is.
fn shade_light(look: &sky::SkyLook, up: f32, c: [f32; 3]) -> [f32; 3] {
    let clear = look.daylight * (1.0 - look.day.as_ref().map_or(0.0, |d| d.overcast));
    let l = sky::lum3(c);
    let open = SHADE_WALL + (SHADE_GROUND - SHADE_WALL) * smoothstep(0.3, 1.0, up);
    let k = 1.0 - (1.0 - open) * clear;
    let gray = SHADE_NEUTRAL * clear;
    c.map(|x| (x + (l - x) * gray) * k)
}

/// The diffuse cubemap: for each normal, the cosine-weighted average of
/// the sky round it (what a matte surface facing that way is lit by).
fn diffuse_bytes(look: &sky::SkyLook) -> Vec<u8> {
    // The sky sampled once in 128 directions spread over the sphere.
    const N: usize = 128;
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    let samples: Vec<(Vec3, [f32; 3])> = (0..N)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / N as f32;
            let r = (1.0 - y * y).sqrt();
            let a = golden * i as f32;
            let d = Vec3::new(a.cos() * r, y, a.sin() * r);
            (d, env_radiance(look, d))
        })
        .collect();
    let mut out = Vec::new();
    for face in 0..6 {
        for y in 0..DIFFUSE {
            for x in 0..DIFFUSE {
                let n = cube_dir(face, x, y, DIFFUSE);
                let (mut sum, mut w) = ([0.0f32; 3], 0.0);
                for (d, c) in &samples {
                    let k = n.dot(*d);
                    if k > 0.0 {
                        for i in 0..3 {
                            sum[i] += c[i] * k;
                        }
                        w += k;
                    }
                }
                push_rgba(&mut out, shade_light(look, n.y, [sum[0] / w, sum[1] / w, sum[2] / w]));
            }
        }
    }
    out
}

fn cube_image(size: u32, levels: u32, data: Vec<u8>) -> Image {
    let mut img = Image::new(Extent3d { width: size, height: size, depth_or_array_layers: 6 }, TextureDimension::D2, Vec::new(), TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = levels;
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img
}

/// How many times the fill light counts at `daylight` for the camera, in the
/// `street` or over the city ([`STREET_FILL`]).
fn night_fill(daylight: f32, street: bool) -> f32 {
    let k = std::env::var("ND_STREET_FILL").ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|v| v.split_whitespace().next()?.parse().ok()).unwrap_or(STREET_FILL);
    if street { k + (1.0 - k) * smoothstep(0.05, 0.4, daylight) } else { 1.0 }
}

/// Keep the sky's reflection and diffuse cubemaps painted like the dome
/// (prefiltered here on the CPU, a couple of milliseconds at most twice a
/// second: Bevy's realtime filter of a generated map cost tens of
/// milliseconds a frame) and the camera's environment light on them. Heat
/// vision and the focus views draw in flat stand-ins, which take no
/// reflections anyway; the light is dimmed out under heat to be sure. The
/// flat share of the fill is the camera's own too, for the street's
/// ([`night_fill`]).
#[allow(clippy::type_complexity)]
fn sync_sky_reflections(
    mut commands: Commands,
    time: Res<Time<Real>>,
    look: Res<sky::SkyLook>,
    lighting: Res<Lighting>,
    mut cube: ResMut<SkyCube>,
    mut images: ResMut<Assets<Image>>,
    mode: Res<crate::camera::CameraMode>,
    flat: Res<GlobalAmbientLight>,
    mut cams: Query<(Entity, Option<&mut EnvironmentMapLight>, Option<&mut AmbientLight>), With<OrbitCamera>>,
) {
    let _t = crate::frame_stats::span("sync_sky_reflections");
    let Ok((cam, env, own)) = cams.single_mut() else { return };
    let fill = night_fill(look.daylight, mode.street());
    let ambient = AmbientLight { color: flat.color, brightness: flat.brightness * fill, affects_lightmapped_meshes: true };
    match own {
        Some(mut a) if a.color != ambient.color || (a.brightness - ambient.brightness).abs() > 0.2 => *a = ambient,
        Some(_) => {}
        None => {
            commands.entity(cam).insert(ambient);
        }
    }
    if off("env") {
        return;
    }
    cube.age += time.delta_secs();
    let (specular, diffuse) = match &cube.maps {
        Some(m) => m.clone(),
        None => {
            let s = images.add(cube_image(SPECULAR, SPECULAR.trailing_zeros() + 1, specular_bytes(&look)));
            let d = images.add(cube_image(DIFFUSE, 1, diffuse_bytes(&look)));
            cube.maps = Some((s.clone(), d.clone()));
            cube.painted = Some(look.version);
            cube.age = 0.0;
            (s, d)
        }
    };
    if cube.painted != Some(look.version) && cube.age > REPAINT_EVERY {
        if let Some(mut img) = images.get_mut(&specular) {
            img.data = Some(specular_bytes(&look));
        }
        if let Some(mut img) = images.get_mut(&diffuse) {
            img.data = Some(diffuse_bytes(&look));
        }
        cube.painted = Some(look.version);
        cube.age = 0.0;
    }
    let intensity = if lighting.heat { 0.0 } else { SKY_NITS * (NIGHT_ENV + (1.0 - NIGHT_ENV) * look.daylight) * fill };
    match env {
        Some(mut e) => {
            if (e.intensity - intensity).abs() > 0.5 {
                e.intensity = intensity;
            }
        }
        None => {
            commands.entity(cam).insert(EnvironmentMapLight { diffuse_map: diffuse, specular_map: specular, intensity, ..default() });
        }
    }
}

// ── volumetric haze ─────────────────────────────────────────────────────────

/// The haze: a slab of fog lying on the city round the camera, as wide as
/// the view usually reaches and as high as the towers. It exists only while
/// the camera has volumetric fog (High): Bevy keeps a camera's volumetric
/// fog in the render world after the component is removed, so taking the
/// fog off means taking away the volume it would draw.
#[derive(Component)]
struct HazeVolume;

const HAZE_WIDTH: f32 = 2400.0;
const HAZE_HEIGHT: f32 = 140.0;

/// Keep the haze round the camera, its density and colour following the
/// hour: thin by day (light shafts between the towers at a low sun),
/// thicker at night, glowing with the city's light from below. Its own
/// light is the horizon's colour, so where it is thick it fades into the
/// same haze as the distance fog and the dome.
fn sync_fog_volume(
    mut commands: Commands,
    look: Res<sky::SkyLook>,
    applied: Res<AppliedFx>,
    mut cams: Query<(&OrbitCamera, Option<&mut VolumetricFog>)>,
    mut haze: Query<(Entity, &mut Transform, &mut FogVolume), With<HazeVolume>>,
) {
    let _t = crate::frame_stats::span("sync_fog_volume");
    let Ok((cam, vol)) = cams.single_mut() else { return };
    let wanted = applied.0.is_some_and(|fx| fx.volumetric.is_some()) && !off("haze");
    if !wanted {
        for (e, ..) in &haze {
            commands.entity(e).despawn();
        }
        return;
    }
    let Ok((_, mut tf, mut fog)) = haze.single_mut() else {
        commands.spawn((FogVolume::default(), Transform::from_scale(Vec3::new(HAZE_WIDTH, HAZE_HEIGHT, HAZE_WIDTH)), HazeVolume));
        return;
    };
    let centre = Vec3::new(cam.target.x, HAZE_HEIGHT * 0.5 - 4.0, cam.target.z);
    if tf.translation.distance(centre) > 1.0 {
        tf.translation = centre;
    }
    let day = look.daylight;
    let night = 1.0 - day;
    // [r42-look] (Was 0.0011 at night: over a wide view a gray veil on the
    // lights.)
    let density = 0.00025 * day + 0.0007 * night;
    // A touch of the light-pollution band's tint in the fog itself at night.
    let g = look.glow;
    let lum = (g[0] + g[1] + g[2]).max(1e-4) / 3.0;
    let tint = Color::linear_rgb(1.0 * day + (g[0] / lum).min(2.0) * night, 1.0 * day + (g[1] / lum).min(2.0) * night, 1.0 * day + (g[2] / lum).min(2.0) * night);
    if (fog.density_factor - density).abs() > 1e-6 || fog.fog_color != tint {
        fog.density_factor = density;
        fog.fog_color = tint;
        fog.absorption = 0.08;
        fog.scattering = 0.3;
        fog.scattering_asymmetry = 0.65;
    }
    if let Some(mut v) = vol {
        let h = look.horizon;
        let ambient = Color::linear_rgb(h[0], h[1], h[2]);
        if v.ambient_color != ambient {
            v.ambient_color = ambient;
            // Scaled like the sky's reflections (`SKY_NITS`): lit by the
            // horizon's colour, the haze converges on it.
            v.ambient_intensity = SKY_NITS;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [haze] The ambient goes in scaled by the fog's coverage and the
    /// exposure, not as Bevy's `exp(-length) * ambient` that whitened the
    /// near view.
    #[test]
    fn fog_shader_ambient_follows_coverage() {
        assert!(!VOLUMETRIC_FOG_WGSL.contains("exp(-ray_length_view * (absorption + scattering)) * ambient_color"));
        assert!(VOLUMETRIC_FOG_WGSL.contains("ambient_color * ambient_intensity * exposure * albedo * (1.0 - background_alpha)"));
        assert!(VOLUMETRIC_FOG_WGSL.contains("@fragment"));
    }

    fn run(t: &mut Throttle, setting: QualitySetting, ms: f32, secs: f32) -> Quality {
        run_by(t, setting, |_| ms, secs)
    }

    /// Run with the frame time a function of the tier in force (a renderer
    /// whose cost the tiers change).
    fn run_by(t: &mut Throttle, setting: QualitySetting, ms: impl Fn(Quality) -> f32, secs: f32) -> Quality {
        let mut q = t.tier;
        let mut left = secs * 1000.0;
        while left > 0.0 {
            let f = ms(q);
            q = t.step(setting, f / 1000.0, 0.0);
            left -= f;
        }
        q
    }

    #[test]
    fn steps_down_when_slow_and_holds() {
        let mut t = Throttle::default();
        assert_eq!(run(&mut t, QualitySetting::Auto, 16.7, 10.0), Quality::High);
        // The GPU is the bottleneck: each tier buys time. 40 fps at High:
        // down a tier after the settle and the wait, then another.
        let gpu = |q: Quality| match q {
            Quality::High => 40.0,
            Quality::Medium => 30.0,
            Quality::Low => 22.0,
        };
        assert_eq!(run_by(&mut t, QualitySetting::Auto, gpu, 5.6), Quality::Medium);
        assert_eq!(run_by(&mut t, QualitySetting::Auto, gpu, 12.0), Quality::Low);
        // Over budget at the lowest tier: it stays there.
        assert_eq!(run_by(&mut t, QualitySetting::Auto, gpu, 20.0), Quality::Low);
    }

    /// [r36-light] A big city: the main thread fills the frame whatever the
    /// tier. A step down buys nothing, so Auto goes back to High and stays.
    #[test]
    fn a_step_down_that_buys_nothing_is_taken_back() {
        let mut t = Throttle::default();
        let (mut high, mut low) = (0, 0);
        for _ in 0..600 {
            match run(&mut t, QualitySetting::Auto, 25.0, 0.5) {
                Quality::High => high += 1,
                Quality::Low => low += 1,
                Quality::Medium => {}
            }
        }
        assert_eq!(low, 0, "never fell to Low");
        assert!(high > 540, "High most of the time: {high} of 600 half-seconds ({})", t.reason);
        // One trial per block, the block doubling: a handful in 5 minutes.
        assert!(t.steps <= 8, "{} steps", t.steps);
    }

    /// [r36-light2] The back-off is forgotten for another city or a very
    /// different view, and kept for a small move.
    #[test]
    fn the_block_resets_for_another_view() {
        let mut t = Throttle::default();
        run(&mut t, QualitySetting::Auto, 25.0, 60.0);
        assert!(t.blocked.is_some() && t.block_for > BLOCK, "{} {}", t.reason, t.block_for);
        t.block_view = Some(Vec3::new(0.0, 0.0, 300.0));
        t.view_changed(Some(Vec3::new(100.0, 50.0, 400.0)));
        assert!(t.blocked.is_some(), "a small move keeps it");
        t.view_changed(Some(Vec3::new(900.0, 0.0, 300.0)));
        assert!(t.blocked.is_none() && t.block_for == BLOCK);
        run(&mut t, QualitySetting::Auto, 25.0, 60.0);
        t.block_view = Some(Vec3::new(0.0, 0.0, 300.0));
        t.view_changed(Some(Vec3::new(0.0, 0.0, 900.0)));
        assert!(t.blocked.is_none(), "zoomed out three times");
        run(&mut t, QualitySetting::Auto, 25.0, 60.0);
        t.view_changed(None);
        assert!(t.blocked.is_none() && t.block_for == BLOCK, "a load");
    }

    /// Medium buys time, Low does not: Auto settles on Medium.
    #[test]
    fn stops_at_the_tier_that_pays() {
        let mut t = Throttle::default();
        let ms = |q: Quality| match q {
            Quality::High => 32.0,
            Quality::Medium => 23.0,
            Quality::Low => 22.5,
        };
        run_by(&mut t, QualitySetting::Auto, ms, 60.0);
        assert_eq!(t.tier, Quality::Medium, "{}", t.reason);
    }

    #[test]
    fn steps_up_when_fast_with_back_off() {
        let mut t = Throttle { tier: Quality::Low, ..default() };
        // Fast frames: up after the settle and the first wait.
        assert_eq!(run(&mut t, QualitySetting::Auto, 10.0, SETTLE + UP_WAIT + 1.0), Quality::Medium);
        // Medium is too slow: it is taken back, and the next try waits twice as long.
        let ms = |q: Quality| if q == Quality::Low { 10.0 } else { 25.0 };
        assert_eq!(run_by(&mut t, QualitySetting::Auto, ms, SETTLE + DOWN_AFTER + 1.5), Quality::Low);
        assert_eq!(t.up_wait, UP_WAIT * 2.0);
        assert_eq!(run(&mut t, QualitySetting::Auto, 10.0, SETTLE + UP_WAIT + 1.0), Quality::Low);
        // (The step down to Low is on trial for PROBE seconds first.)
        assert_eq!(run(&mut t, QualitySetting::Auto, 10.0, UP_WAIT + PROBE), Quality::Medium);
    }

    #[test]
    fn noise_around_the_target_does_not_flicker() {
        let mut t = Throttle::default();
        let mut changes = 0;
        let mut last = t.tier;
        // Frames alternating 15 and 20 ms (an average just over 60 fps
        // with stutter): the smoothed time sits between the thresholds.
        for i in 0..6000 {
            let ms = if i % 2 == 0 { 15.0 } else { 20.0 };
            let q = t.step(QualitySetting::Auto, ms / 1000.0, 0.0);
            if q != last {
                changes += 1;
                last = q;
            }
        }
        assert_eq!(changes, 0);
    }

    #[test]
    fn a_fixed_setting_pins_the_tier() {
        let mut t = Throttle::default();
        assert_eq!(run(&mut t, QualitySetting::Fixed(Quality::Medium), 40.0, 20.0), Quality::Medium);
        assert_eq!(run(&mut t, QualitySetting::Fixed(Quality::High), 40.0, 20.0), Quality::High);
    }

    #[test]
    fn a_full_sim_frame_holds_the_tier() {
        let mut t = Throttle::default();
        for _ in 0..1000 {
            t.step(QualitySetting::Auto, 0.025, 15.0);
        }
        assert_eq!(t.tier, Quality::High);
    }

    #[test]
    fn heat_vision_adds_motion_blur_and_drops_the_fog() {
        let fx = Fx::of(Quality::High, true);
        assert!(fx.motion_blur && fx.volumetric.is_none());
        let fx = Fx::of(Quality::High, false);
        assert!(!fx.motion_blur && fx.volumetric.is_some());
        assert_eq!(Fx::of(Quality::Low, false).aa, Aa::Msaa4);
    }

    /// [r42-look] (B21) A wide night view gets a longer exposure, the street
    /// and the day none, and zooming out opens it smoothly.
    #[test]
    fn a_wide_night_view_opens_up() {
        assert_eq!(wide_night_ev(0.0, 60.0), 0.0);
        assert_eq!(wide_night_ev(0.5, 3000.0), 0.0);
        assert!(wide_night_ev(0.0, 1400.0) > 1.2);
        let mut last = 0.0;
        for d in (0..3000).step_by(50) {
            let ev = wide_night_ev(0.0, d as f32);
            assert!(ev >= last && ev - last < 0.12, "{d}");
            last = ev;
        }
    }

    /// [r45-crew] The dark between the lamps opens up for a camera in the
    /// street, by night only; a view over the city keeps its own.
    #[test]
    fn the_night_street_gets_more_fill() {
        assert_eq!([night_fill(0.0, true), night_fill(0.0, false), night_fill(1.0, true)], [STREET_FILL, 1.0, 1.0]);
        let ambient = |mode: crate::camera::CameraMode| {
            let mut app = App::new();
            app.insert_resource(sky::SkyLook { daylight: 0.0, ..default() }).insert_resource(mode).insert_resource(GlobalAmbientLight { brightness: 50.0, ..default() });
            app.init_resource::<Time<Real>>().init_resource::<Lighting>().init_resource::<SkyCube>().init_resource::<Assets<Image>>().add_systems(Update, sync_sky_reflections);
            app.world_mut().spawn(OrbitCamera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.5, distance: 1200.0, lift: 0.0 });
            app.update();
            let (own, env) = app.world_mut().query::<(&AmbientLight, &EnvironmentMapLight)>().single(app.world()).expect("lit");
            [own.brightness, env.intensity]
        };
        let [over, walk] = [crate::camera::CameraMode::default(), crate::camera::CameraMode::Walk].map(ambient);
        assert_eq!(over[0], 50.0);
        assert_eq!(walk, over.map(|k| k * STREET_FILL));
    }

    /// [r42-look] ... but not over colors that are read off a scale: with a
    /// map layer or heat vision on, the picture is exposed as it is up close.
    #[test]
    fn a_map_layer_keeps_its_colors_at_night() {
        let exposure = |set: &dyn Fn(&mut Overlays, &mut Lighting)| {
            let (mut overlays, mut lighting) = (Overlays::default(), Lighting::default());
            set(&mut overlays, &mut lighting);
            let mut app = App::new();
            app.insert_resource(sky::SkyLook { daylight: 0.0, ..default() }).insert_resource(overlays).insert_resource(lighting);
            app.init_resource::<crate::ui::UiFlags>().init_resource::<crate::camera::CameraMode>().add_systems(Update, sync_grade);
            app.world_mut().spawn((OrbitCamera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.5, distance: 1200.0, lift: 0.0 }, Projection::default(), Tonemapping::default(), Bloom::default()));
            app.update();
            app.world_mut().query::<&ColorGrading>().single(app.world()).expect("graded").global.exposure
        };
        assert!(exposure(&|_, _| {}) > 1.0);
        assert_eq!(exposure(&|o, _| o.traffic = true), 0.0);
        assert_eq!(exposure(&|o, _| o.land = Some(nd_sim::survey::LandLayer::ALL[0])), 0.0);
        assert_eq!(exposure(&|_, l| l.heat = true), 0.0);
    }

    /// [r36-light] Warm by a clear low sun, cool at night; photo mode a
    /// little punchier; bloom only over what is brighter than a sunlit wall
    /// by day.
    #[test]
    fn the_grade_follows_the_hour() {
        let noon = grade(1.0, 0.0, 0.0, 0.0, false, false);
        let evening = grade(1.0, 1.0, 0.0, 0.5, false, false);
        let night = grade(0.0, 0.0, 0.0, 0.0, false, false);
        assert!(evening.global.temperature > noon.global.temperature && noon.global.temperature == 0.0);
        assert!(night.global.temperature < 0.0);
        // Photo mode: more contrast at night (by clear day it would crush the
        // shade), more color at any hour.
        assert!(grade(0.0, 0.0, 0.0, 0.0, true, false).midtones.contrast > night.midtones.contrast);
        assert!(grade(1.0, 0.0, 0.0, 0.0, true, false).global.post_saturation > noon.global.post_saturation);
        assert!(bloom_for(0.0).1 > 2.5 && bloom_for(1.0).1 < 1.0);
        assert_eq!(ToneCurve::default(), ToneCurve::Aces);
        assert_eq!(ToneCurve::parse("AgX"), Some(ToneCurve::Agx));
    }

    /// What the screen shows (0..1) of a gray of `x` (1 = 1,000 lux off a
    /// surface): Bevy's sectional grade and the ACES curve, for a gray.
    fn shown(x: f32, g: &ColorGrading) -> f32 {
        let (lo, hi) = (g.global.midtones_range.start, g.global.midtones_range.end);
        let up = |at: f32| ((x - at) * 5.0 + 0.5).clamp(0.0, 1.0);
        // Bevy's own blend: shadows go to midtones by way of the highlights.
        let (s, m, h) = if x < lo - 0.1 {
            (1.0, 0.0, 0.0)
        } else if x < lo + 0.1 {
            (0.0, up(lo), 1.0 - up(lo))
        } else {
            (0.0, 1.0 - up(hi), up(hi))
        };
        let of = |f: fn(&ColorGradingSection) -> f32| s * f(&g.shadows) + m * f(&g.midtones) + h * f(&g.highlights);
        let y = ((0.5 + (x - 0.5) * of(|c| c.contrast)) * of(|c| c.gain)).max(0.0).powf(1.0 / of(|c| c.gamma)) * g.global.exposure.exp2();
        let f = (y * (y + 0.0245786) - 0.000090537) / (y * (0.983729 * y + 0.432951) + 0.238081);
        let f = f.clamp(0.0, 1.0);
        if f <= 0.0031308 { 12.92 * f } else { 1.055 * f.powf(1.0 / 2.4) - 0.055 }
    }

    /// [r43-light] The clear day's curve in the street: a sunlit white wall
    /// (about 3) stays below white, the sun's glint reaches it, shaded asphalt
    /// (about 0.03) is not black; and at no hour or cloud between day and
    /// night does a brighter thing show darker or the shade get crushed.
    #[test]
    fn highlights_roll_off_and_the_shade_opens() {
        let g = grade(1.0, 0.0, 0.0, STREET_EV, false, false);
        assert!(shown(3.0, &g) < 0.92 && shown(100.0, &g) > 0.98, "{} {}", shown(3.0, &g), shown(100.0, &g));
        assert!(shown(0.03, &g) > 0.1, "{}", shown(0.03, &g));
        for photo in [false, true] {
            for k in 0..=40 {
                let day = k as f32 / 40.0;
                for g in [grade(day, 0.0, 0.0, 0.0, photo, false), grade(1.0, 0.0, day, 0.0, photo, false)] {
                    let mut last = 0.0;
                    for i in 1..400 {
                        let v = shown((i as f32 * 0.02).powi(2), &g);
                        assert!(v >= last - 1e-3, "day {day} photo {photo}: {v} after {last} at {}", (i as f32 * 0.02).powi(2));
                        last = v;
                    }
                    assert!(shown(0.03, &g) > 0.04, "day {day} photo {photo}: {}", shown(0.03, &g));
                }
            }
        }
    }

    /// [r43-light] A clear day is exposed for its sunlit side and its midtones
    /// reach down to black, so Bevy's blend of shadows into midtones (which runs
    /// through the highlights' numbers) draws no edge along a soft shadow; the
    /// night is as it was, and a map layer's colors stay put.
    #[test]
    fn the_day_is_exposed_for_the_sun_and_legends_keep_their_colors() {
        let noon = grade(1.0, 0.0, 0.0, 0.0, false, false);
        assert!(noon.global.exposure < 0.0 && noon.shadows.gamma > 1.0);
        assert!(noon.global.midtones_range.start < -0.1 && noon.midtones.contrast == 1.0);
        assert!(noon.highlights.saturation <= 1.07, "orange netting in the sun turns yellow");
        let legend = grade(1.0, 0.0, 0.0, 0.0, false, true);
        assert_eq!((legend.global.exposure, legend.shadows.gamma, legend.highlights.gain, legend.midtones.contrast), (0.25, 1.0, 1.0, 1.07));
        for g in [grade(0.0, 0.0, 0.0, 0.0, false, false), grade(1.0, 0.0, 1.0, 0.0, false, false)] {
            assert_eq!((g.global.exposure, g.shadows.gamma), (0.0, 1.0), "night and overcast untouched");
        }
    }

    /// [r43-light] By clear day a shaded wall gets two thirds of the sky's light,
    /// closer to gray; level ground gets twice the wall's; at night and under an
    /// overcast the sky's light is left alone.
    #[test]
    fn the_shade_is_dark_and_neutral_on_walls_and_open_on_the_street() {
        let day = sky::SkyLook { daylight: 1.0, ..default() };
        let blue = [0.3, 0.45, 0.8];
        let wall = shade_light(&day, 0.0, blue);
        assert!(sky::lum3(wall) < 0.7 * sky::lum3(blue));
        assert!(wall[2] / wall[0] < blue[2] / blue[0]);
        assert!(sky::lum3(shade_light(&day, 1.0, blue)) > 2.0 * sky::lum3(wall));
        assert_eq!(shade_light(&sky::SkyLook { daylight: 0.0, ..default() }, 0.0, blue), blue);
    }

    /// [r43-light] The occlusion's reach, depth and strength at city scale.
    #[test]
    fn the_occlusion_reaches_the_foot_of_a_wall_from_the_city_camera() {
        let s = include_str!("ssao_city.wgsl");
        assert!(s.contains("clamp(-pixel_position.z * 0.018, 1.2, 9.0)"));
        assert!(s.contains("let back = thickness * effect_radius / 1.2;") && s.contains("n, samples_per_slice_side * 2.0, back, &bitmask"));
        assert!(s.contains("pow(visibility, 1.4)"));
    }

    /// The tilt-shift's aperture: twice as far as the focus blurs by the
    /// asked pixels, whatever the distance.
    #[test]
    fn tilt_shift_blurs_by_the_asked_amount() {
        let (fov, sensor, h) = (0.8f32, 0.01866f32, 1080.0f32);
        for s in [40.0f32, 120.0, 600.0] {
            let n = tilt_shift_stops(s, fov, sensor, h, 14.0);
            let f = sensor / (2.0 * (fov * 0.5).tan());
            let d = 2.0 * s;
            let coc = f * f * (d - s) / (n * d * (s - f)) / sensor * h;
            assert!((coc - 14.0).abs() < 0.5, "{s}: {coc}");
        }
    }

    #[test]
    fn half_floats() {
        assert_eq!(half(1.0), 0x3c00u16.to_le_bytes());
        assert_eq!(half(0.5), 0x3800u16.to_le_bytes());
        assert_eq!(half(0.0), [0, 0]);
    }

    #[test]
    fn cube_faces_point_outward() {
        for face in 0..6 {
            let d = cube_dir(face, 4, 4, 8);
            let axis = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z][face as usize];
            assert!(d.dot(axis) > 0.97, "face {face}: {d}");
        }
    }
}
