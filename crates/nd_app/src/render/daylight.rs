//! The sun, sky light, fog and glow through the day, and the sun's shadow cascades.
//!
//! [refactor/app] Split out of `render.rs`.

use super::look::Quality;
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
    /// [r37-app] (audit 78) The same as a fraction of the day, 0..1.
    pub fn shown_day_fraction(&self, clock: &nd_sim::SimClock) -> f32 {
        (self.shown_hour(clock) / 24.0).rem_euclid(1.0)
    }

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

/// [r43-light] How far off (m from the eye) each of the sun's shadow cascades
/// ends. In the street: the sidewalk, the street, the block, the view down
/// the avenue. From above nothing stands near the eye but a tower's top, so
/// the bounds go by the orbit distance `d`: to what the camera looks at, past
/// it, and the far side of the view. (A cascade is as wide as the view at its
/// far end, so one more in the empty air in front of the city bought nothing
/// for its 1.2 ms a frame: each is a pass over the whole city.) Low does
/// without the sidewalk's.
///
/// Before, there were three from 45 m to 1.9 `d`: at the city camera (450 m)
/// two of them lay in the empty air in front of the city and the third drew
/// all of it at 0.36 m a texel (now 0.2 m), and from 1,000 m the shadows
/// stopped short of the far blocks.
pub(super) fn shadow_bounds(orbit: Option<f32>, tier: Quality) -> Vec<f32> {
    match orbit {
        None => [16.0, 55.0, 190.0, 800.0][(tier == Quality::Low) as usize..].to_vec(),
        Some(d) => {
            let d = d.max(30.0);
            vec![1.05 * d, 2.0 * d, (3.6 * d).clamp(650.0, 7000.0).max(2.4 * d)]
        }
    }
}

/// The sun's cascades ([`shadow_bounds`]) for a view.
pub(super) fn sun_cascades(orbit: Option<f32>, tier: Quality) -> bevy::light::CascadeShadowConfig {
    bevy::light::CascadeShadowConfig { bounds: shadow_bounds(orbit, tier), overlap_proportion: 0.2, minimum_distance: 0.5 }
}

/// [sweep-visual] The cascades follow the camera; rewritten only when the
/// orbit distance moves by a tenth (or the tier or the mode changes).
pub(super) fn sun_cascades_follow_camera(
    mode: Res<crate::camera::CameraMode>,
    cams: Query<&crate::camera::OrbitCamera>,
    stats: Res<RenderStats>,
    mut sun: Query<&mut bevy::light::CascadeShadowConfig, With<SunTag>>,
    mut last: Local<Option<(Option<f32>, Quality)>>,
) {
    let d = if mode.street() { None } else { cams.iter().next().map(|c| c.distance) };
    let tier = stats.graphics.tier;
    let same = match (*last, d) {
        (Some((None, t)), None) => t == tier,
        (Some((Some(a), t)), Some(b)) => t == tier && (a / b.max(1.0) - 1.0).abs() < 0.1,
        _ => false,
    };
    if same {
        return;
    }
    *last = Some((d, tier));
    for mut c in sun.iter_mut() {
        *c = sun_cascades(d, tier);
    }
}

/// [r36-light] The latitude the sun is drawn for, degrees, by the map's
/// climate (a generated map has no place on the globe; a real site's
/// climate is the nearest match): its noon stands at 90 degrees less this.
fn latitude(c: nd_sim::Climate) -> f32 {
    match c {
        nd_sim::Climate::Temperate => 45.0,
        nd_sim::Climate::Desert => 38.0,
        nd_sim::Climate::Tropical => 32.0,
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
pub(crate) fn sun_elev(world: &nd_sim::World, lighting: &Lighting) -> f32 {
    sun_path(lighting.shown_hour(&world.clock) / 24.0, world.landscape.params.climate).y
}

/// [r37-app] (audit 78) How light it is, `0` (night) to `1` (day), from the
/// same sun: the one dusk ramp the smoke, the hover glow, the particles
/// and the city's sound read.
pub(crate) fn day_share(world: &nd_sim::World, lighting: &Lighting) -> f32 {
    day_of(sun_elev(world, lighting))
}

/// [r42-look] (B21) How light it is with the sun at elevation (sine) `elev`:
/// half at sunset, gone when the twilight is (the sun 14 degrees down: 19:12
/// at a temperate latitude, 19:00 in the tropics). It was 0.2 at sunset and
/// nothing 25 minutes later, so the night's colors were laid over a sky
/// still light.
pub(super) fn day_of(elev: f32) -> f32 {
    smoothstep(-0.24, 0.22, elev)
}

/// How dark it is, `0` (day) to `1` (night), from the same sun the
/// lighting uses.
pub(super) fn night_strength(sim: &Sim, lighting: &Lighting) -> f32 {
    1.0 - day_share(&sim.world, lighting)
}

/// [r36-light] The sun's light above the air, in the renderer's lux (the
/// camera's exposure makes 1000 of them one unit on the screen): about
/// 11,000 reach a city at noon through clear air, as the old fixed sun did.
/// [r43-light] A quarter more than that sun (14,500 before): the picture is
/// exposed for the sunlit side and the shade gets less fill, so a sunlit wall
/// and a shaded one of the same building read apart.
const SUN_TOP: f32 = 18_100.0;

/// [r43-light] The low sun drawn up to a third stronger than the air lets
/// through (from 27 degrees up down to 6): the morning's and the late
/// afternoon's long shadows need a sun that carries over the sky's light.
fn low_sun_gain(elev: f32) -> f32 {
    1.0 + 0.3 * (1.0 - smoothstep(0.1, 0.45, elev))
}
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
    mut tables: Local<SkyTables>,
) {
    let _t = crate::frame_stats::span("update_daylight");
    // [r36-light2] A sky table finished off the main thread: draw with it.
    if tables.collect() {
        state.daylight_key = None;
    }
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
    let daylight = day_of(elev);
    let night = 1.0 - daylight;
    // [r36-light] An overcast hides the sun and greys the sky; broken
    // cloud leaves the sun (its shadows move over the city, `clouds`).
    let overcast = overcast_of(cover, precip);

    // [r36-light2] The clear sky and the sun through it, for this sun: the
    // two tables either side of its height, blended (the tables are kept
    // and built off the main thread, `SkyTables`), so the sky moves on
    // smoothly instead of in steps and never stalls the frame.
    let precip_q = (precip * 8.0).round() as i32;
    let haze_key = climate_ix * 16 + precip_q;
    let haze = haze_scatter(climate) * (1.0 + 2.0 * precip_q as f32 / 8.0);
    let day = (elev > TWILIGHT_END).then(|| {
        // (Past 8 degrees down the table is black: the twilight's own light,
        // `sky::twilight`, is all there is.)
        let f = elev.max(-0.14) * ELEV_STEPS;
        let k = f.floor() as i32;
        let table = tables.blended(k, f - k as f32, haze_key, haze);
        std::sync::Arc::new(sky::DaySky::from_table(table, sun_now, overcast))
    });
    let through = day.as_ref().map_or([0.0; 3], |d| d.sun_through);
    let through_max = through[0].max(through[1]).max(through[2]).max(1e-6);
    let sun_tint = [through[0] / through_max, through[1] / through_max, through[2] / through_max];
    // The sun's light at the ground, lux (the overcast takes most of it).
    let sun_lux = SUN_TOP * low_sun_gain(elev) * sky::lum3(through) * sun_through_cloud(overcast);

    // Moonlight plus the city's own glow off the haze: night stays night
    // (the sky is dark, the shadows soft and blue) but streets read.
    // [r42-look] (Was 650: the hills, the roofs and the water between the
    // lights went black in a wide view.)
    let moon_lux = 1000.0 * night;
    // Light pollution grows with the city: a village barely tints its sky,
    // a few hundred lit buildings make the low clouds glow.
    let city = (sim.world.buildings.len() as f32 / 350.0).clamp(0.2, 1.0);
    let pollution = night * city;
    // Sodium orange under neon magenta, as the haze over a big city at night.
    let glow_color = [0.26, 0.10, 0.22];
    // The sun while it is up; the moon (a fixed high light) once it is down.
    // [r36-light2] One light does both, so it cannot blend direction: the
    // sun fades out over its last few degrees and the moon in below the
    // horizon, both through nothing at the switch (the sky's light carries
    // the scene there). It used to swap a few hundred lux of orange sun
    // for 500 lux of blue moon pointing elsewhere in one frame.
    let use_sun = elev > SUN_MOON_SWITCH;
    let (light_color, light_lux, light_dir) = if use_sun {
        (sun_tint, sun_lux * smoothstep(SUN_MOON_SWITCH, SUN_MOON_SWITCH + 0.06, elev), sun_now)
    } else {
        // [r42-look] The moon's shadows come in as the twilight goes, not at
        // sunset under a sky still brighter than it.
        (pal.moon, moon_lux * smoothstep(-0.05, TWILIGHT_END, elev), Vec3::new(0.4, 0.75, -0.5).normalize())
    };
    for (mut light, mut tf) in &mut sun {
        light.color = Color::linear_rgb(light_color[0], light_color[1], light_color[2]);
        light.illuminance = light_lux;
        tf.translation = light_dir * 1000.0;
        tf.look_at(Vec3::ZERO, Vec3::Y);
    }

    // The night's dome and fog from the palette, weighted by the night.
    // [r42-look] The haze between the eye and the far streets is dark, tinted
    // by the city's light; the glow stands over the skyline (the band). Both
    // were near as bright, and a wide night view was a gray veil with the
    // city's lights behind it.
    let night_fog = [0, 1, 2].map(|i| pal.fog[i] * NIGHT_HAZE + glow_color[i] * 0.075 * pollution);
    let night_zenith = lerp3(pal.sky, [0.003, 0.004, 0.016], 0.85);
    let night_band = [pal.fog[0] + glow_color[0] * 0.35 * pollution, pal.fog[1] + glow_color[1] * 0.35 * pollution, pal.fog[2] + glow_color[2] * 0.35 * pollution];
    let nk = night;
    let night_dome = [night_zenith.map(|c| c * nk), night_fog.map(|c| c * nk), night_band.map(|c| c * nk)];
    // [r36-light] The day's horizon is the sky's own (the haze between the
    // eye and the distance is lit by the same sun): the fog fades the city
    // into it, which is the aerial perspective of the reference shots.
    let (day_h, day_z, day_hs) = day.as_ref().map_or(([0.0; 3], [0.0; 3], [0.0; 3]), |d| (d.horizon, d.zenith, d.horizon_sun));
    let fog_c = [day_h[0] + night_dome[1][0], day_h[1] + night_dome[1][1], day_h[2] + night_dome[1][2]];
    let fog_c = haze_color(fog_c, daylight);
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
    // [r36-light2] The glare round the sun dims under cloud, and its colour
    // goes from the sun's own to the afterglow's as it sets (it was the
    // moon's blue from the switch on, a pop in the sky at sunset).
    let glare_k = (0.35 * daylight + 0.9 * (1.0 - smoothstep(0.0, 0.22, elev.abs())) * 0.8 + 0.04 * night) * (1.0 - 0.85 * overcast);
    let glare_c = lerp3(AFTERGLOW, sun_tint, smoothstep(0.0, 0.03, elev));
    let next = sky::SkyLook {
        zenith,
        horizon: fog_c,
        glow: [fog_c[0] * 1.05 + night_dome[2][0], fog_c[1] * 1.05 + night_dome[2][1], fog_c[2] * 1.05 + night_dome[2][2]],
        glow_height: 0.12 + 0.18 * pollution + 0.25 * daylight,
        // The real sun while it is near or over the horizon (its glow
        // lingers after sunset), else the moon the night light comes from.
        sun_dir: if elev > TWILIGHT_END { Vec3::new(sun_now.x, sun_now.y.max(0.0), sun_now.z).normalize_or_zero() } else { light_dir },
        sun_glare: glare_c.map(|c| c * glare_k),
        daylight,
        overcast,
        day,
        night: night_dome,
        // The moon's halo once the dome's glare has left the sun for it.
        halo: pal.moon.map(|c| c * 0.04 * night * smoothstep(TWILIGHT_END, TWILIGHT_END - 0.08, elev)),
        ground,
        adapt_ev: adapt_ev(sun_lux * elev.max(0.0) + std::f32::consts::PI * sky::lum3(fill) * 1000.0, elev),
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
        // [r45-crew] Road paint is lit like the road it lies on, and by night
        // a little bright of itself: from above the lanes can be told where
        // no lamp reaches. (Unlit, it shone like a row of windows.)
        let own = PAINT_BY_NIGHT * (1.0 - daylight);
        if let Some(mut m) = materials.get_mut(&mats.surface(Surface::Paint)) {
            m.emissive = LinearRgba::rgb(own, own, own);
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

/// [r36-light2] How overcast the sky is drawn, `0..1`, for the sim's cloud
/// cover and what falls (`0..1`): greying begins with broken cloud and
/// rises smoothly to a full deck (the climate's average cover of about 0.5
/// a third of the way); rain or snow, from the first drop, means a deck
/// overhead (at least 0.8, a full one as it falls harder: at 0.6 the
/// light rain still fell from a half-blue sky in half sun). Before,
/// greying began at 0.72 and light rain fell from a clear blue sky.
pub(super) fn overcast_of(cover: f32, precip: f32) -> f32 {
    let deck = smoothstep(0.3, 0.92, cover);
    let rain = smoothstep(0.0, 0.015, precip) * (0.8 + 0.2 * smoothstep(0.0, 0.5, precip));
    deck.max(rain)
}

/// [r36-light2] The share of the direct sun that gets through an overcast
/// of `o`: broken cloud's own shadows (`clouds`) do the rest; a full deck
/// lets through under a tenth, enough for faint soft shadows.
pub(super) fn sun_through_cloud(o: f32) -> f32 {
    1.0 - 0.92 * o.clamp(0.0, 1.0)
}

/// [r36-light2] Light on open ground (lux) down to which the camera keeps
/// the exposure the clear day was tuned at (a clear afternoon is about
/// 5,000, noon about 10,000).
const ADAPT_FROM_LUX: f32 = 5_000.0;
/// [r36-light2] The most it opens up, stops (more blew out the lamp-lit
/// walls at dusk).
const ADAPT_MAX: f32 = 1.5;

/// [r36-light2] How many stops the camera opens up for a scene lit by
/// `lux` on open ground with the sun at `elev`: half the drop under
/// [`ADAPT_FROM_LUX`] (a camera, like the eye, adapts but not all the way,
/// so a grey day and a sunset read darker than day but not murky), at most [`ADAPT_MAX`],
/// fading out as the twilight ends (the night keeps its tuned look: lamps
/// and neon in the dark). Before, dusk was a whole lot darker than the old
/// palette dusk, and a grey day as dark as the light it lost.
pub(super) fn adapt_ev(lux: f32, elev: f32) -> f32 {
    (0.5 * (ADAPT_FROM_LUX / lux.max(1.0)).log2()).clamp(0.0, ADAPT_MAX) * smoothstep(TWILIGHT_END, -0.1, elev)
}

/// [r42-look] (B21) The sun's elevation (sine) at which the last of the
/// twilight is gone.
const TWILIGHT_END: f32 = -0.25;

/// [r42-look] The night haze's share of the palette's fog color.
const NIGHT_HAZE: f32 = 0.42;

/// [r36-light2] The glare's colour round a sun just set (the afterglow).
const AFTERGLOW: [f32; 3] = [1.0, 0.45, 0.15];

/// [r36-light2] The sun's elevation (sine) where the one directional light
/// changes from the sun to the moon.
const SUN_MOON_SWITCH: f32 = 0.02;

/// [r36-light2] Sky tables per unit of the sun's elevation sine (one
/// every 0.4 degrees near the horizon).
const ELEV_STEPS: f32 = 150.0;

/// [r36-light2] The clear-sky tables built so far, by (elevation step,
/// haze key), and the ones being built on the task pool. A table is about
/// 1.8 ms of work: building one on the main thread every time the sun moved
/// a step was a hitch several times a second at 64x and over (r36-light's
/// review); a day's tables are kept, so later days build none.
#[derive(Default)]
pub(super) struct SkyTables {
    built: std::collections::HashMap<(i32, i32), std::sync::Arc<sky::SkyTable>>,
    pending: Vec<((i32, i32), bevy::tasks::Task<sky::SkyTable>)>,
}

impl SkyTables {
    /// At most this many tables are kept (a day is about 180 per haze).
    const KEEP: usize = 1200;

    /// Take in the finished builds; true if there were any.
    fn collect(&mut self) -> bool {
        let mut any = false;
        let mut i = 0;
        while i < self.pending.len() {
            if self.pending[i].1.is_finished() {
                let (key, task) = self.pending.swap_remove(i);
                let t = bevy::tasks::block_on(task);
                self.built.insert(key, std::sync::Arc::new(t));
                any = true;
            } else {
                i += 1;
            }
        }
        any
    }

    fn spawn(&mut self, key: (i32, i32), haze: f32) {
        if self.built.contains_key(&key) || self.pending.iter().any(|(k, _)| *k == key) || self.pending.len() >= 4 {
            return;
        }
        let task = super::first_build::pool().spawn(async move { sky::SkyTable::build(key.0 as f32 / ELEV_STEPS, haze, SUN_TOP / 1000.0 * SKY_GAIN) });
        self.pending.push((key, task));
    }

    /// The table for step `k` (built here if it is far from any built one:
    /// a jump of the hour; else the nearest built while it is on its way).
    fn get(&mut self, k: i32, hz: i32, haze: f32) -> std::sync::Arc<sky::SkyTable> {
        if let Some(t) = self.built.get(&(k, hz)) {
            return t.clone();
        }
        for d in 1..=2 {
            for kk in [k - d, k + d] {
                if let Some(t) = self.built.get(&(kk, hz)).cloned() {
                    self.spawn((k, hz), haze);
                    return t;
                }
            }
        }
        // Built here instead: drop a build of it already on its way.
        self.pending.retain(|(key, _)| *key != (k, hz));
        if self.built.len() > Self::KEEP {
            self.built.clear();
        }
        let t = std::sync::Arc::new(sky::SkyTable::build(k as f32 / ELEV_STEPS, haze, SUN_TOP / 1000.0 * SKY_GAIN));
        self.built.insert((k, hz), t.clone());
        t
    }

    /// The sky for elevation step `k` plus `frac` of the next, and the
    /// neighbours started ahead (the sun goes either way past noon).
    fn blended(&mut self, k: i32, frac: f32, hz: i32, haze: f32) -> sky::SkyTable {
        let a = self.get(k, hz, haze);
        let b = self.get(k + 1, hz, haze);
        for kk in [k + 2, k - 1] {
            self.spawn((kk, hz), haze);
        }
        sky::SkyTable::blend(&a, &b, frac)
    }
}

/// [r36-light] The flat fill by day (cd/m², times the camera's exposure):
/// light bounced off the sunlit street and the walls opposite. It was 420
/// and drowned the sky's blue in the shade with a flat grey.
const DAY_BOUNCE: f32 = 110.0;

/// [r43-light] The haze between the eye and the city, from the sky's color
/// at the horizon: by day the light in it has been scattered many times, so it
/// is whiter than the clear sky behind it (a third less blue) and as bright as
/// sunlit air. (The blue horizon itself lay over everything past 500 m: the
/// far half of every day view was one pale blue sheet.)
fn haze_color(horizon: [f32; 3], daylight: f32) -> [f32; 3] {
    let l = sky::lum3(horizon);
    let (white, bright) = (0.35 * daylight, 1.0 + 0.35 * daylight);
    horizon.map(|c| (c + (l - c) * white) * bright)
}

/// [r45-crew] How bright road paint is of itself by night (linear, before tone
/// mapping; the asphalt between two lamps is about 0.01).
const PAINT_BY_NIGHT: f32 = 0.035;

/// [r15-polish] The night ground fill's colour (moonlit blue-grey, a touch
/// of the haze's violet) and strength (linear, added before tone mapping).
const NIGHT_GROUND_TINT: [f32; 3] = [0.62, 0.66, 1.0];
const NIGHT_GROUND_FILL: f32 = 0.012;

/// The fill, `ND_NIGHT_GROUND=<k>` scaling it for a run (0 turns it off).
fn night_ground_fill() -> f32 {
    static K: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    NIGHT_GROUND_FILL * *K.get_or_init(|| std::env::var("ND_NIGHT_GROUND").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.0, 10.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r43-light] From the city camera (450 m) the map drawn over what it
    /// looks at is finer than a balcony (it was 0.36 m a texel), and from
    /// 1,000 m the shadows reach the far blocks.
    #[test]
    fn the_shadow_cascades_are_fine_where_the_camera_looks() {
        // A cascade's square covers the view's slice corner to corner
        // (45 degrees high, 16:9).
        let texel = |near: f32, far: f32| {
            let half = |z: f32| Vec2::new(z * 0.414 * 16.0 / 9.0, z * 0.414);
            let across = (half(far).extend(far) - (-half(near)).extend(near)).length().max(2.0 * half(far).length());
            across / 4096.0
        };
        let b = shadow_bounds(Some(450.0), Quality::High);
        let k = b.iter().position(|x| *x >= 450.0).unwrap();
        assert!(texel(0.0, b[k]) < 0.25, "{}", texel(0.0, b[k]));
        assert!(*shadow_bounds(Some(1000.0), Quality::High).last().unwrap() >= 3000.0);
        for tier in [Quality::Low, Quality::Medium, Quality::High] {
            for d in [None, Some(5.0), Some(60.0), Some(450.0), Some(3000.0), Some(8000.0)] {
                let b = shadow_bounds(d, tier);
                assert_eq!(b.len(), if tier == Quality::Low || d.is_some() { 3 } else { 4 });
                assert!(b.windows(2).all(|w| w[0] < w[1]), "{d:?} {b:?}");
            }
        }
        let s = include_str!("pbr_functions_city.wgsl");
        assert!(s.contains("nd_sun_shadow(") && s.contains("ND_SUN_SPREAD"));
    }

    /// [r43-light] How high the noon sun stands in each climate, and that a
    /// building throws a shadow of a real length at noon and a long one at
    /// 08:00 and 17:00 everywhere.
    #[test]
    fn the_sun_stands_low_enough_for_shadows_all_day() {
        use nd_sim::Climate::*;
        for (c, noon) in [(Temperate, 45.0), (Tropical, 58.0), (Desert, 52.0), (Arctic, 26.0), (Volcanic, 26.0)] {
            let up = |h: f32| sun_path(h / 24.0, c).y.asin();
            assert!((up(12.0).to_degrees() - noon).abs() < 0.1, "{c:?}: {}", up(12.0).to_degrees());
            assert!(1.0 / up(12.0).tan() > 0.6, "{c:?} noon");
            assert!(1.0 / up(8.0).tan() > 1.9 && 1.0 / up(17.0).tan() > 4.0, "{c:?}: {} {}", 1.0 / up(8.0).tan(), 1.0 / up(17.0).tan());
        }
        assert!(low_sun_gain(0.1) > 1.25 && low_sun_gain(0.7) == 1.0);
    }

    /// [r43-light] By day the haze is less blue than the sky's horizon and
    /// no darker; at night it is the horizon.
    #[test]
    fn the_haze_is_whiter_than_the_sky() {
        let sky = [0.35, 0.5, 0.8];
        let h = haze_color(sky, 1.0);
        assert!(h[2] / h[0] < 0.85 * sky[2] / sky[0] && sky::lum3(h) > sky::lum3(sky), "{h:?}");
        assert_eq!(haze_color(sky, 0.0), sky);
    }

    /// [r36-light2] The overcast rises smoothly with the cover, the
    /// climate's average cover is partly grey, and rain never falls from a
    /// clear sky.
    #[test]
    fn the_overcast_follows_cover_and_rain() {
        let mut last = 0.0;
        for i in 0..=100 {
            let c = i as f32 / 100.0;
            let o = overcast_of(c, 0.0);
            assert!(o >= last && o - last < 0.05, "smooth at {c}: {last} -> {o}");
            last = o;
        }
        assert!(overcast_of(0.2, 0.0) < 0.01, "fair weather is clear");
        let avg = overcast_of(0.51, 0.0);
        assert!(avg > 0.2 && avg < 0.5, "the average cover partly grey: {avg}");
        assert!(overcast_of(0.6, 0.02) >= 0.8, "light rain under a deck");
        assert!(overcast_of(0.95, 0.9) > 0.95);
        assert!(sun_through_cloud(0.0) == 1.0 && sun_through_cloud(0.6) < 0.5 && sun_through_cloud(1.0) < 0.1);
    }

    /// [r36-light2] The camera opens up for dimmer scenes, by half the
    /// drop, at most two stops, and not at night.
    #[test]
    fn the_exposure_adapts_partly() {
        assert_eq!(adapt_ev(10_000.0, 0.8), 0.0, "noon as tuned");
        assert_eq!(adapt_ev(ADAPT_FROM_LUX, 0.4), 0.0);
        assert!((adapt_ev(ADAPT_FROM_LUX / 4.0, 0.8) - 1.0).abs() < 1e-4, "a quarter of the light: one stop");
        assert_eq!(adapt_ev(10.0, 0.0), ADAPT_MAX);
        assert_eq!(adapt_ev(1.0, -0.5), 0.0, "night keeps its look");
        assert!(adapt_ev(1.0, -0.15) > 0.3 && adapt_ev(1.0, -0.15) < ADAPT_MAX, "fading out through the twilight");
    }

    /// [r42-look] (B21) Dusk has a real length: from 17:00 to 19:30 by the
    /// game's clock the light on open ground (sun, sky, moon, as the camera
    /// opens up) falls all the way, no six minutes take more than a sixth of
    /// the whole fall in stops, and half an hour after sunset there is still
    /// a blue sky well over the night's. (Before: the sky alone fell a
    /// hundredfold in the 24 minutes around sunset.)
    #[test]
    fn dusk_falls_slowly_through_a_blue_hour() {
        for climate in [nd_sim::Climate::Temperate, nd_sim::Climate::Tropical] {
            let at = |h: f32| {
                let sun = sun_path(h / 24.0, climate);
                let e = sun.y;
                let sky = (e > TWILIGHT_END).then(|| sky::DaySky::from_table(sky::SkyTable::build(e.max(-0.14), haze_scatter(climate), SUN_TOP / 1000.0 * SKY_GAIN), sun, 0.0));
                let (through, fill) = sky.as_ref().map_or(([0.0; 3], [0.0; 3]), |d| (d.sun_through, d.fill));
                let sun_lux = SUN_TOP * sky::lum3(through) * smoothstep(SUN_MOON_SWITCH, SUN_MOON_SWITCH + 0.06, e) * e.max(0.0);
                let night = 1.0 - day_of(e);
                let lux = sun_lux + std::f32::consts::PI * sky::lum3(fill) * 1000.0;
                // (The night's own: its sky, the moon, the haze.)
                let own = night * (25.0 + 1000.0 * 0.75 * smoothstep(-0.05, TWILIGHT_END, e) * 0.2) + 20.0;
                ((lux + own) * adapt_ev(lux, e).exp2(), sky.map_or([0.0; 3], |d| d.zenith))
            };
            let light: Vec<f32> = (0..=25).map(|k| at(17.0 + k as f32 * 0.1).0.log2()).collect();
            let fall = light[0] - light[25];
            for (k, w) in light.windows(2).enumerate() {
                let step = w[0] - w[1];
                assert!(step > -0.12, "{climate:?}: lighter again at {:.1}", 17.0 + k as f32 * 0.1);
                assert!(step < fall / 6.0, "{climate:?}: {step:.2} of {fall:.2} stops in the six minutes from {:.1}", 17.0 + k as f32 * 0.1);
            }
            let blue = at(18.4).1;
            assert!(blue[2] > 1.6 * blue[0] && sky::lum3(blue) > 0.01, "{climate:?}: the blue hour's sky {blue:?}");
            assert!((0.4..0.6).contains(&day_of(0.0)) && day_of(TWILIGHT_END) == 0.0);
        }
    }

    /// [r36-light2] The sky's tables blend, a missing table stands in with
    /// its built neighbour while it is built off the main thread, and a far
    /// one (a jump of the hour) is built at once.
    #[test]
    fn sky_tables_blend_and_build_ahead() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        let haze = haze_scatter(nd_sim::Climate::Temperate);
        let (a, b) = (sky::SkyTable::build(0.2, haze, 1.0), sky::SkyTable::build(0.3, haze, 1.0));
        assert_eq!(sky::SkyTable::blend(&a, &b, 0.0), a);
        assert_eq!(sky::SkyTable::blend(&a, &b, 1.0), b);
        let mut t = SkyTables::default();
        let first = t.get(30, 0, haze);
        assert_eq!(t.built.len(), 1, "nothing near: built at once");
        let next = t.get(31, 0, haze);
        assert!(std::sync::Arc::ptr_eq(&first, &next), "the neighbour stands in");
        assert_eq!(t.pending.len(), 1, "31 on its way");
        while !t.collect() {
            std::thread::yield_now();
        }
        assert!(t.built.contains_key(&(31, 0)));
    }
}
