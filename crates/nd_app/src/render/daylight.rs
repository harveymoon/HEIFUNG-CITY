//! The sun, sky light, fog and glow through the day, and the sun's shadow cascades.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;

/// [r19-wild] Nature detail (Settings, Graphics): how much of the open
/// land's forests and wild animals is drawn. Render only: the sim never sees
/// it. Full: everything; Low: full trees only within 160 m (silhouettes
/// beyond) and about a third of the animal groups; Off: no forest and no
/// animals (the old lone-tree scatter stays). Saved in `settings.ron`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NatureDetail {
    Off,
    Low,
    #[default]
    Full,
}

impl NatureDetail {
    pub const ALL: [NatureDetail; 3] = [NatureDetail::Off, NatureDetail::Low, NatureDetail::Full];
    pub fn label(self) -> &'static str {
        match self {
            NatureDetail::Off => "Off",
            NatureDetail::Low => "Low",
            NatureDetail::Full => "Full",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|n| n.label().eq_ignore_ascii_case(s.trim()))
    }
}

/// Sun and sky control. By default the lighting follows the sim clock; the
/// player can pin the time of day instead.
#[derive(Resource)]
pub struct Lighting {
    pub follow_clock: bool,
    /// Hour of day used when not following the clock, 0..24.
    pub hour: f32,
    /// Drone heat vision: the city through a thermal camera (see
    /// `render/heat.rs`). A view mode like the time of day, so it lives here.
    pub heat: bool,
    /// [look] The graphics setting: Auto (the throttler holds the frame
    /// rate) or a fixed tier. `ND_QUALITY` sets the starting value.
    pub quality: QualitySetting,
    /// [show-weather] Draw the weather: falling rain and snow, the fog it
    /// brings and wet streets (View window, ALSO DRAWN). Off hides them
    /// only; the sim's weather goes on.
    pub show_weather: bool,
    /// [r12-grime] Draw the grime and soft edges (`weathering`): Settings,
    /// Graphics; saved. `ND_WEATHERING=0` turns it off for a run.
    pub weathering: bool,
    /// [r19-wild] Nature detail (forests and wild animals): Settings,
    /// Graphics; saved.
    pub nature: NatureDetail,
    /// [r22-sky] A fog forced for a look (`set_weather {fog}`): `None`
    /// follows the sim's weather; `Some(None)` no fog; `Some(Some(f))` that
    /// fog. For this run only.
    pub fog_override: Option<Option<nd_sim::weather::Fog>>,
    /// [r36-light] The tone curve (`graphics {tone}`, for comparing; for
    /// this run only).
    pub tone: ToneCurve,
    /// [r36-light] Tilt-shift focus in photo mode: the city in sharp focus
    /// round what the camera looks at, blurring nearer and further (View,
    /// Lighting; saved).
    pub tilt_shift: bool,
}

impl Default for Lighting {
    fn default() -> Self {
        Self { follow_clock: true, hour: 14.0, heat: false, quality: QualitySetting::from_env(), show_weather: true, weathering: super::weathering::env_allows() && crate::ui::theme::saved_weathering().unwrap_or(true), nature: crate::ui::theme::saved_nature().and_then(|s| NatureDetail::parse(&s)).unwrap_or_default(), fog_override: None, tone: ToneCurve::default(), tilt_shift: crate::ui::theme::saved_tilt_shift().unwrap_or(false) }
    }
}
impl Lighting {
    /// [r15-polish] The hour the view shows, 0..24: the sim clock's when
    /// following it, else the pinned hour (F14: `status.lighting.hour`
    /// read the pinned 14.0 at night while following the clock).
    pub fn shown_hour(&self, clock: &nd_sim::SimClock) -> f32 {
        if self.follow_clock {
            clock.day_fraction() * 24.0
        } else {
            self.hour
        }
    }
}

/// Near shadow cascade bounds (m): the defaults, kept while the orbit
/// camera is close enough for them to cover what it sees.
pub(super) const SHADOW_FAR: f32 = 650.0;
pub(super) const SHADOW_FIRST: f32 = 45.0;

/// [sweep-visual] The sun's cascades for the camera: the defaults up close;
/// zoomed out past where the 650 m cascade reaches, they stretch with the
/// orbit distance (to 3 km), so a long view over the skyline keeps its
/// towers' shadows instead of losing every shadow at once. Walk view keeps
/// the defaults. Only rewritten when the reach moves by a tenth.
pub(super) fn sun_cascades_follow_camera(
    mode: Res<crate::camera::CameraMode>,
    cams: Query<&crate::camera::OrbitCamera>,
    mut sun: Query<&mut bevy::light::CascadeShadowConfig, With<SunTag>>,
    mut last: Local<f32>,
) {
    let d = if mode.street() { 0.0 } else { cams.iter().next().map_or(0.0, |c| c.distance) };
    let far = (d * 1.9).clamp(SHADOW_FAR, 3000.0);
    if *last > 0.0 && (far / *last - 1.0).abs() < 0.1 {
        return;
    }
    *last = far;
    let first = SHADOW_FIRST * far / SHADOW_FAR;
    for mut c in sun.iter_mut() {
        *c = CascadeShadowConfigBuilder { num_cascades: 3, minimum_distance: 0.5, maximum_distance: far, first_cascade_far_bound: first, ..default() }.build();
    }
}

/// [r36-light] The latitude the sun is drawn for, degrees, by the map's
/// climate (a generated map has no place on the globe; a real site's
/// climate is the nearest match): its noon stands at 90 degrees less this.
fn latitude(c: nd_sim::Climate) -> f32 {
    match c {
        nd_sim::Climate::Temperate => 40.0,
        nd_sim::Climate::Desert => 33.0,
        nd_sim::Climate::Tropical => 15.0,
        nd_sim::Climate::Arctic => 64.0,
        nd_sim::Climate::Volcanic => 64.0,
    }
}

/// [r36-light] Where the sun is at day fraction `t` (0 midnight): the
/// equinox's path at the climate's [`latitude`], rising in the east (+x) at
/// 06:00, highest at noon towards +z (the equator's side), setting in the
/// west at 18:00. The sim's day keeps those hours (`nd_sim::power::
/// sun_direction`, which solar output follows); only the drawn sun leans.
/// Before it stood straight overhead at noon in every climate: no shadows
/// to speak of in the middle of the day.
pub(super) fn sun_path(t: f32, climate: nd_sim::Climate) -> Vec3 {
    let a = (t - 0.25) * std::f32::consts::TAU;
    let lat = latitude(climate).to_radians();
    Vec3::new(a.cos(), a.sin() * lat.cos(), a.sin() * lat.sin())
}

/// [r36-light] The drawn sun's elevation (sine) for the hour the view shows:
/// the one place the renderer asks how high the sun is.
pub(super) fn sun_elev(world: &nd_sim::World, lighting: &Lighting) -> f32 {
    sun_path(lighting.shown_hour(&world.clock) / 24.0, world.landscape.params.climate).y
}

/// How dark it is, `0` (day) to `1` (night), from the same sun the
/// lighting uses.
pub(super) fn night_strength(sim: &Sim, lighting: &Lighting) -> f32 {
    1.0 - smoothstep(-0.12, 0.30, sun_elev(&sim.world, lighting))
}

/// [r36-light] The sun's light above the air, in the renderer's lux (the
/// camera's exposure makes 1000 of them one unit on the screen): about
/// 11,000 reach a city at noon through clear air, as the old fixed sun did.
const SUN_TOP: f32 = 14_500.0;
/// [r36-light] The single-scattering sky is darker and bluer than a real
/// one (no light scattered twice, thin haze): this gain brings its
/// brightness to a clear sky's, about a sixth of a sunlit white wall overhead.
const SKY_GAIN: f32 = 2.6;
/// [r36-light] Haze scattering at sea level per metre, by climate: dusty
/// desert and humid tropics whiter, the clean polar air bluest.
fn haze_scatter(c: nd_sim::Climate) -> f32 {
    match c {
        nd_sim::Climate::Temperate => 2.2e-5,
        nd_sim::Climate::Desert => 3.6e-5,
        nd_sim::Climate::Tropical => 3.4e-5,
        nd_sim::Climate::Arctic => 1.0e-5,
        nd_sim::Climate::Volcanic => 2.6e-5,
    }
}
/// [r36-light] The ground's albedo as the sky sees it (roofs, roads, grass).
const GROUND_ALBEDO: f32 = 0.16;

/// Sun, ambient light, sky, fog and glow strength follow the sim clock.
///
/// Everything is written only when the quantised time of day moves, which
/// is far below a visible step, and the shared Glow material (whose rewrite re-uploads it and breaks the
/// batches of every glow mesh) is rounded to 1/64 of its range, so a full
/// day costs at most a few dozen material updates instead of one per frame.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_daylight(
    sim: Res<Sim>,
    lighting: Res<Lighting>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut window_materials: ResMut<Assets<lights::WindowMaterial>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform), With<SunTag>>,
    mut fog: Query<&mut DistanceFog>,
    mut sky_look: ResMut<sky::SkyLook>,
    mut day_cache: Local<Option<(i64, std::sync::Arc<sky::DaySky>)>>,
) {
    let _t = crate::frame_stats::span("update_daylight");
    let pal = &assets.palette;
    let t = lighting.shown_hour(&sim.world.clock) / 24.0;
    // Quantised to 1/4096 of a day (about 20 sim seconds, a 0.09 degree
    // step of the sun), so at 1x speed the lighting is written a few times a
    // second rather than every frame.
    // [look] The fog's tint follows the climate and the rain or snow too.
    // [r36-light] And the cloud cover (the overcast greys the sky).
    let climate = sim.world.landscape.params.climate;
    let precip = climate::precip_shown(&sim.world, &lighting).map(|(_, i)| i).unwrap_or(0.0);
    let cover = if lighting.show_weather { sim.world.weather.cloud.clamp(0.0, 1.0) } else { 0.0 };
    let climate_ix = nd_sim::Climate::ALL.iter().position(|c| *c == climate).unwrap_or(0) as i32;
    let daylight_key = (t * 4096.0).round() as i32 + 8192 * (climate_ix * 16 + (precip * 15.0).round() as i32) + 8192 * 16 * 8 * (cover * 20.0).round() as i32;
    if state.daylight_key == Some(daylight_key) && !assets.palette_changed {
        return;
    }
    state.daylight_key = Some(daylight_key);
    let sun_now = sun_path(t, climate);
    let elev = sun_now.y;
    let daylight = smoothstep(-0.12, 0.30, elev);
    let night = 1.0 - daylight;
    // [r36-light] An overcast hides the sun and greys the sky; broken
    // cloud leaves the sun (its shadows move over the city, `clouds`).
    let overcast = smoothstep(0.72, 1.0, cover).max(0.7 * precip);

    // [r36-light] The clear sky and the sun through it, for this sun
    // (rebuilt when the sun moves about a fifth of a degree).
    let haze = haze_scatter(climate) * (1.0 + 2.0 * precip);
    let day = if elev > -0.2 {
        let key = (elev * 300.0).round() as i64 * 1_000_000 + (haze * 1e7).round() as i64 * 100 + (overcast * 40.0).round() as i64 + ((sun_now.x.atan2(sun_now.z) * 60.0).round() as i64) * 1_000_000_000;
        match day_cache.as_ref() {
            Some((k, d)) if *k == key => Some(d.clone()),
            _ => {
                let d = std::sync::Arc::new(sky::DaySky::new(sun_now, haze, SUN_TOP / 1000.0 * SKY_GAIN, overcast));
                *day_cache = Some((key, d.clone()));
                Some(d)
            }
        }
    } else {
        None
    };
    let through = day.as_ref().map_or([0.0; 3], |d| d.sun_through);
    let through_max = through[0].max(through[1]).max(through[2]).max(1e-6);
    let sun_tint = [through[0] / through_max, through[1] / through_max, through[2] / through_max];
    // The sun's light at the ground, lux (the overcast takes most of it).
    let sun_lux = SUN_TOP * sky::lum3(through) * (1.0 - 0.88 * overcast);

    // Moonlight plus the city's own glow off the haze: night stays night
    // (the sky is dark, the shadows soft and blue) but streets read.
    let moon_lux = 650.0 * night;
    // Light pollution grows with the city: a village barely tints its sky,
    // a few hundred lit buildings make the low clouds glow.
    let city = (sim.world.buildings.len() as f32 / 350.0).clamp(0.2, 1.0);
    let pollution = night * city;
    // Sodium orange under neon magenta, as the haze over a big city at night.
    let glow_color = [0.26, 0.10, 0.22];
    // The sun while it is up; the moon (a fixed high light) once it is down.
    let use_sun = elev > 0.02;
    let (light_color, light_lux, light_dir) = if use_sun { (sun_tint, sun_lux, sun_now) } else { (pal.moon, moon_lux.max(sun_lux), Vec3::new(0.4, 0.75, -0.5).normalize()) };
    for (mut light, mut tf) in &mut sun {
        light.color = Color::linear_rgb(light_color[0], light_color[1], light_color[2]);
        light.illuminance = light_lux;
        tf.translation = light_dir * 1000.0;
        tf.look_at(Vec3::ZERO, Vec3::Y);
    }

    // The night's dome and fog from the palette, weighted by the night.
    let night_fog = [pal.fog[0] + glow_color[0] * 0.15 * pollution, pal.fog[1] + glow_color[1] * 0.15 * pollution, pal.fog[2] + glow_color[2] * 0.15 * pollution];
    let night_zenith = lerp3(pal.sky, [0.003, 0.004, 0.016], 0.85);
    let night_band = [pal.fog[0] + glow_color[0] * 0.35 * pollution, pal.fog[1] + glow_color[1] * 0.35 * pollution, pal.fog[2] + glow_color[2] * 0.35 * pollution];
    let nk = night;
    let night_dome = [night_zenith.map(|c| c * nk), night_fog.map(|c| c * nk), night_band.map(|c| c * nk)];
    // [r36-light] The day's horizon is the sky's own (the haze between the
    // eye and the distance is lit by the same sun): the fog fades the city
    // into it, which is the aerial perspective of the reference shots.
    let (day_h, day_z, day_hs) = day.as_ref().map_or(([0.0; 3], [0.0; 3], [0.0; 3]), |d| (d.horizon, d.zenith, d.horizon_sun));
    let fog_c = [day_h[0] + night_dome[1][0], day_h[1] + night_dome[1][1], day_h[2] + night_dome[1][2]];
    let fog_c = street_look::tint_fog(fog_c, climate, daylight, precip);
    let zenith = [day_z[0] + night_dome[0][0], day_z[1] + night_dome[0][1], day_z[2] + night_dome[0][2]];
    clear.0 = Color::linear_rgb(zenith[0], zenith[1], zenith[2]);
    // Scattering: the fog brightens towards the sun (the day sky's horizon
    // there over its average); the moon lends a faint cold halo.
    let toward = [(day_hs[0] - day_h[0]).max(0.0), (day_hs[1] - day_h[1]).max(0.0), (day_hs[2] - day_h[2]).max(0.0)];
    let moon_glare = pal.moon.map(|c| c * 0.03 * night);
    for mut f in &mut fog {
        f.color = Color::linear_rgb(fog_c[0], fog_c[1], fog_c[2]);
        f.directional_light_color = Color::linear_rgba(toward[0] + moon_glare[0], toward[1] + moon_glare[1], toward[2] + moon_glare[2], 0.6);
        f.directional_light_exponent = 18.0;
    }
    // The ground under the sky: sunlit and skylit roofs, roads and grass by
    // day; the haze's dark below it at night.
    let fill = day.as_ref().map_or([0.0; 3], |d| d.fill);
    let sun_on_ground = sun_lux * elev.max(0.0) / 1000.0 / std::f32::consts::PI;
    let ground = [0, 1, 2].map(|i| GROUND_ALBEDO * (sun_on_ground * sun_tint[i] + fill[i] * std::f32::consts::PI * 0.5) + fog_c[i] * 0.35 * night);
    let glare_k = 0.35 * daylight + 0.9 * (1.0 - smoothstep(0.0, 0.22, elev.abs())) * 0.8 + 0.04 * night;
    let glare_c = if use_sun { sun_tint } else { pal.moon };
    let next = sky::SkyLook {
        zenith,
        horizon: fog_c,
        glow: [fog_c[0] * 1.05 + night_dome[2][0], fog_c[1] * 1.05 + night_dome[2][1], fog_c[2] * 1.05 + night_dome[2][2]],
        glow_height: 0.12 + 0.18 * pollution + 0.25 * daylight,
        // The real sun while it is near or over the horizon (its glow
        // lingers after sunset), else the moon the night light comes from.
        sun_dir: if elev > -0.2 { Vec3::new(sun_now.x, sun_now.y.max(0.0), sun_now.z).normalize_or_zero() } else { light_dir },
        sun_glare: glare_c.map(|c| c * glare_k),
        daylight,
        day,
        night: night_dome,
        halo: pal.moon.map(|c| c * 0.04 * night * (!use_sun) as u8 as f32),
        ground,
        version: sky_look.version + 1,
    };
    *sky_look = next;
    // [r36-light] The flat ambient is what the sky's environment light
    // (`look`, painted from this dome, blue from above, the warm ground
    // from below) leaves out: light bounced between the buildings. By day
    // a little warm fill; at night the city's light off the haze, violet.
    ambient.brightness = 0.6 * (95.0 + 105.0 * pollution) + DAY_BOUNCE * daylight * (1.0 - 0.5 * overcast);
    let amb_night = lerp3([0.35, 0.45, 0.9], [0.85, 0.5, 0.85], 0.45 * city);
    let amb = lerp3(amb_night, [1.0, 0.93, 0.84], daylight);
    ambient.color = Color::linear_rgb(amb[0], amb[1], amb[2]);
    // [r36-light] Bloom and the colour grade: `look::sync_grade`.

    let glow_key = ((1.0 - 0.7 * daylight) * 64.0).round() as i32;
    if state.glow_key != Some(glow_key) || assets.palette_changed {
        state.glow_key = Some(glow_key);
        let glow_k = glow_key as f32 / 64.0;
        if let Some(mut m) = materials.get_mut(&mats.glow()) {
            m.base_color = Color::linear_rgb(glow_k, glow_k, glow_k);
        }
        if let Some(mut m) = window_materials.get_mut(&mats.windows) {
            m.base.base_color = Color::linear_rgb(glow_k, glow_k, glow_k);
        }
        // Road paint goes the other way from glow: full at night (as the
        // markings always were) and brighter by day, so lane lines and
        // arrows read as white paint on sunlit asphalt, not dark grey.
        let paint_k = 1.0 + 0.8 * daylight;
        if let Some(mut m) = materials.get_mut(&mats.surface(Surface::Paint)) {
            m.base_color = Color::linear_rgb(paint_k, paint_k, paint_k);
        }
        // [r15-polish] Night ground (F17): terrain and bare lots away from
        // the lamps went pitch black and read as holes in the map. A faint
        // cold fill (moonlight and the city's glow off the clouds) on the
        // ground only; buildings and the neon keep the dark.
        let fill = night_ground_fill() * (1.0 - daylight);
        if let Some(mut m) = materials.get_mut(&mats.surface(Surface::Dirt)) {
            m.emissive = LinearRgba::rgb(NIGHT_GROUND_TINT[0] * fill, NIGHT_GROUND_TINT[1] * fill, NIGHT_GROUND_TINT[2] * fill);
        }
    }
}

/// [r36-light] The flat fill by day (cd/m², times the camera's exposure):
/// light bounced off the sunlit street and the walls opposite. It was 420
/// and drowned the sky's blue in the shade with a flat grey.
const DAY_BOUNCE: f32 = 110.0;

/// [r15-polish] The night ground fill's colour (moonlit blue-grey, a touch
/// of the haze's violet) and strength (linear, added before tone mapping).
const NIGHT_GROUND_TINT: [f32; 3] = [0.62, 0.66, 1.0];
const NIGHT_GROUND_FILL: f32 = 0.012;

/// The fill, `ND_NIGHT_GROUND=<k>` scaling it for a run (0 turns it off).
fn night_ground_fill() -> f32 {
    static K: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    NIGHT_GROUND_FILL * *K.get_or_init(|| std::env::var("ND_NIGHT_GROUND").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.0, 10.0))
}
