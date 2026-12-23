//! The sky: a dome of vertex colours round the camera, painted from the
//! colours `update_daylight` picks for the hour. A flat clear colour gave a
//! night sky as black at the horizon as overhead; a real city at night lights
//! its own haze from below, so the dome fades from the fog's colour at the
//! horizon (where the distant ground already dissolves into it, so the two
//! meet without a line) through a band of light pollution, warm sodium and
//! neon magenta over a big city, to a dark zenith. By day the same dome
//! carries a pale horizon and the glare round the sun, a cheap stand-in for
//! atmospheric scattering that costs one small mesh and no extra pass.
//!
//! The dome is far out (the projection has no far plane, so it is always
//! behind the world), unlit, out of the fog and the shadows, and follows the
//! camera's position, never its rotation.
//!
//! [r36-light] By day the dome is a physically based clear sky
//! ([`DaySky`]): single scattering of sunlight by air (Rayleigh) and haze
//! (Mie) over a round earth, with the ozone layer's absorption, integrated
//! along each view ray into a small table over the view's elevation and its
//! angle round from the sun, every time the sun moves a step. The same
//! integral gives the sun's own colour and strength through the air (warm
//! and weak low down) and the colour of the horizon the fog fades into, so
//! the sun, the sky, the haze and the sky's light in the shade (the
//! environment light painted from this dome, `look`) all agree. Grey
//! overcast and the night's light-pollution band are laid over it.
//!
//! [r42-look] (B21) One scattering is all the light there is while the sun
//! is up and next to none of it once it is down: the integral alone goes
//! black at sunset. [`twilight`] adds the rest, the blue hour.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use nd_procgen::MeshData;
use std::sync::Arc;

use super::{smoothstep, Lighting};

/// Radius of the dome: past anything drawn (the fog is solid at
/// `landscape::SIGHT`, a few kilometres).
const RADIUS: f32 = 30_000.0;
/// [r36-light] Finer than the old gradient needed: the glow round the sun
/// is a few degrees wide.
const RINGS: usize = 30;
const SEGMENTS: usize = 96;

/// The sky as `update_daylight` last chose it, linear RGB.
#[derive(Resource, Clone, PartialEq)]
pub(super) struct SkyLook {
    /// Straight up.
    pub zenith: [f32; 3],
    /// At the horizon: the fog's colour.
    pub horizon: [f32; 3],
    /// A band just above the horizon: the city's light pollution at night,
    /// the bright haze by day.
    pub glow: [f32; 3],
    /// How far up the glow band reaches, `0..1` of the way to the zenith.
    pub glow_height: f32,
    /// Toward the sun (or moon): direction and the glare colour round it.
    pub sun_dir: Vec3,
    pub sun_glare: [f32; 3],
    /// [look] How much day it is, `0..1` (night to full day): the haze's
    /// density and colour follow it.
    pub daylight: f32,
    /// [r44-tidy] How overcast it is, `0..1` (`daylight::overcast_of`).
    pub overcast: f32,
    /// [r36-light] The clear day sky, scaled to the screen and faded with
    /// the day (`None` at night).
    pub day: Option<Arc<DaySky>>,
    /// [r36-light] The night's own dome under it, already weighted by how
    /// much night it is: zenith, horizon and the light-pollution band.
    pub night: [[f32; 3]; 3],
    /// [r36-light] Glare the dome draws round `sun_dir` over the day sky
    /// (the moon's halo; the day sky has the sun's own).
    pub halo: [f32; 3],
    /// [r36-light] The ground as the sky's light sees it from above: what
    /// reflections and the shade's fill take from below the horizon.
    pub ground: [f32; 3],
    /// [r36-light2] Stops the camera opens up by, as an eye or a camera
    /// adapts to a dimmer scene (`daylight::adapt_ev`): the grade's.
    pub adapt_ev: f32,
    /// Bumped on every change so the dome is repainted.
    pub version: u64,
}

impl Default for SkyLook {
    fn default() -> Self {
        let n = [[0.01, 0.01, 0.03], [0.05, 0.045, 0.06], [0.05, 0.045, 0.06]];
        Self { zenith: n[0], horizon: n[1], glow: n[2], glow_height: 0.2, sun_dir: Vec3::Y, sun_glare: [0.0; 3], daylight: 1.0, overcast: 0.0, day: None, night: n, halo: [0.0; 3], ground: [0.02; 3], adapt_ev: 0.0, version: 0 }
    }
}

// ── the clear day sky: single scattering ────────────────────────────────────

const R_GROUND: f32 = 6_360_000.0;
const R_TOP: f32 = 6_420_000.0;
/// Scale heights of the air and the haze, m.
const H_AIR: f32 = 8_000.0;
const H_HAZE: f32 = 1_200.0;
/// Rayleigh scattering at sea level for red, green and blue, per metre.
const BETA_AIR: [f32; 3] = [5.8e-6, 13.5e-6, 33.1e-6];
/// Ozone absorption (per metre at the layer's peak, 25 km up): it takes
/// red and green out of the long low light, the blue of the twilight.
const BETA_OZONE: [f32; 3] = [0.65e-6, 1.881e-6, 0.085e-6];
/// Haze's forward scattering (Henyey-Greenstein `g`).
const MIE_G: f32 = 0.76;
/// The camera's height for the sky, m (a city's rooftops).
const EYE: f32 = 60.0;
/// Rows of the table (view elevation, packed towards the horizon) and
/// columns (angle round from the sun, 0..180 degrees).
const LUT_EL: usize = 40;
const LUT_AZ: usize = 24;
/// The lowest elevation in the table, radians (a little under the horizon:
/// the camera is above the ground).
const EL_MIN: f32 = -0.06;
/// Steps along a view ray and towards the sun.
const VIEW_STEPS: usize = 20;
const SUN_STEPS: usize = 8;

/// Density of the air, the haze and the ozone at height `h` (m).
fn densities(h: f32) -> (f32, f32, f32) {
    let h = h.max(0.0);
    ((-h / H_AIR).exp(), (-h / H_HAZE).exp(), (1.0 - (h - 25_000.0).abs() / 15_000.0).max(0.0))
}

/// Distance from radius `r` along a ray whose cosine to the local up is `mu`
/// to the sphere of radius `big` (which encloses the point).
fn exit_distance(r: f32, mu: f32, big: f32) -> f32 {
    let disc = r * r * (mu * mu - 1.0) + big * big;
    (-r * mu + disc.max(0.0).sqrt()).max(0.0)
}

/// Distance to the ground along the ray, if it reaches it.
fn ground_distance(r: f32, mu: f32) -> Option<f32> {
    if mu >= 0.0 {
        return None;
    }
    let disc = r * r * (mu * mu - 1.0) + R_GROUND * R_GROUND;
    (disc >= 0.0).then(|| -r * mu - disc.sqrt()).filter(|t| *t > 0.0)
}

/// Optical depth (air, haze, ozone) from radius `r` towards the sun at
/// cosine `mu_s` to the local up; `None` when the earth is in the way.
fn depth_to_sun(r: f32, mu_s: f32) -> Option<[f32; 3]> {
    if ground_distance(r, mu_s).is_some() {
        return None;
    }
    let len = exit_distance(r, mu_s, R_TOP);
    let dt = len / SUN_STEPS as f32;
    let mut d = [0.0; 3];
    for i in 0..SUN_STEPS {
        let t = (i as f32 + 0.5) * dt;
        let h = (r * r + t * t + 2.0 * r * t * mu_s).sqrt() - R_GROUND;
        let (a, m, o) = densities(h);
        d[0] += a * dt;
        d[1] += m * dt;
        d[2] += o * dt;
    }
    Some(d)
}

fn extinction(depth: [f32; 3], haze: f32) -> [f32; 3] {
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = (-(BETA_AIR[i] * depth[0] + haze * 1.11 * depth[1] + BETA_OZONE[i] * depth[2])).exp();
    }
    out
}

fn phase_air(cos: f32) -> f32 {
    3.0 / (16.0 * std::f32::consts::PI) * (1.0 + cos * cos)
}

fn phase_haze(cos: f32) -> f32 {
    let g2 = MIE_G * MIE_G;
    // Cornette-Shanks: Henyey-Greenstein with the Rayleigh-like bump.
    3.0 / (8.0 * std::f32::consts::PI) * (1.0 - g2) * (1.0 + cos * cos) / ((2.0 + g2) * (1.0 + g2 - 2.0 * MIE_G * cos).powf(1.5))
}

/// Sky radiance in direction `d` for the sun in `sun` (unit vectors, y
/// up), per unit of sunlight above the air; `haze` is the haze's
/// scattering at sea level per metre.
fn scatter(d: Vec3, sun: Vec3, haze: f32) -> [f32; 3] {
    let r0 = R_GROUND + EYE;
    let mu = d.y;
    let len = ground_distance(r0, mu).unwrap_or_else(|| exit_distance(r0, mu, R_TOP));
    let cos = d.dot(sun);
    let (pa, ph) = (phase_air(cos), phase_haze(cos));
    let mut depth = [0.0f32; 3];
    let mut sum = [0.0f32; 3];
    // Steps packed towards the eye, where the air and the haze are thick.
    let mut prev = 0.0;
    for i in 0..VIEW_STEPS {
        let u = (i as f32 + 1.0) / VIEW_STEPS as f32;
        let t1 = len * u * u;
        let dt = t1 - prev;
        let t = prev + 0.5 * dt;
        prev = t1;
        // The point: from the earth's centre, eye at (0, r0).
        let p = Vec3::new(d.x * t, r0 + d.y * t, d.z * t);
        let r = p.length();
        let up = p / r;
        let (a, m, o) = densities(r - R_GROUND);
        depth[0] += a * dt;
        depth[1] += m * dt;
        depth[2] += o * dt;
        let Some(to_sun) = depth_to_sun(r, up.dot(sun)) else { continue };
        let tr = extinction([depth[0] + to_sun[0], depth[1] + to_sun[1], depth[2] + to_sun[2]], haze);
        for c in 0..3 {
            sum[c] += tr[c] * (BETA_AIR[c] * a * pa + haze * m * ph) * dt;
        }
    }
    sum
}

/// [r36-light2] The clear sky's table for one height of the sun, with the
/// sun at azimuth 0 (the table only depends on the sun's elevation: its
/// columns are angles round from the sun), plus the sun's light through the
/// air. The expensive part (about 1.8 ms): `update_daylight` keeps the ones
/// it has built, builds new ones off the main thread and blends the two
/// either side of the sun's height, so the sky moves smoothly.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SkyTable {
    /// Radiance, already scaled to the screen: `LUT_EL` rows of `LUT_AZ`.
    lut: Vec<[f32; 3]>,
    /// The sun's colour through the air at the ground (per unit above it).
    sun_through: [f32; 3],
}

impl SkyTable {
    /// The table for the sun at elevation sine `sun_y`, with `haze` (see
    /// [`scatter`]) and `scale` from radiance per unit sunlight to the screen.
    pub fn build(sun_y: f32, haze: f32, scale: f32) -> SkyTable {
        let y = sun_y.clamp(-1.0, 1.0);
        let sun = Vec3::new((1.0 - y * y).max(0.0).sqrt(), y, 0.0);
        let mut lut = Vec::with_capacity(LUT_EL * LUT_AZ);
        for i in 0..LUT_EL {
            let el = el_of_row(i);
            for j in 0..LUT_AZ {
                let az = j as f32 / (LUT_AZ - 1) as f32 * std::f32::consts::PI;
                let d = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
                let c = scatter(d, sun, haze);
                lut.push([c[0] * scale, c[1] * scale, c[2] * scale]);
            }
        }
        let sun_through = match depth_to_sun(R_GROUND + EYE, sun.y) {
            Some(dep) => extinction(dep, haze),
            None => [0.0; 3],
        };
        SkyTable { lut, sun_through }
    }

    /// `a` towards `b` by `t` (0..1), cell by cell.
    pub fn blend(a: &SkyTable, b: &SkyTable, t: f32) -> SkyTable {
        let mix = |x: [f32; 3], y: [f32; 3]| [x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t];
        SkyTable { lut: a.lut.iter().zip(&b.lut).map(|(x, y)| mix(*x, *y)).collect(), sun_through: mix(a.sun_through, b.sun_through) }
    }
}

/// The clear sky by day for one position of the sun, as a table, plus the
/// sun's light through the air (see the file's header).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DaySky {
    /// Radiance, already scaled to the screen: `LUT_EL` rows of `LUT_AZ`.
    lut: Vec<[f32; 3]>,
    /// The sun's colour through the air at the ground (per unit above it).
    pub sun_through: [f32; 3],
    /// The horizon averaged all round, and towards the sun.
    pub horizon: [f32; 3],
    pub horizon_sun: [f32; 3],
    pub zenith: [f32; 3],
    /// The cosine-weighted average of the sky over the upper half: what a
    /// level surface in the shade is lit by.
    pub fill: [f32; 3],
    /// How overcast, `0..1`: the table is greyed towards a bright
    /// overcast of the same light, brightest overhead and round the sun.
    pub overcast: f32,
    /// [r36-light2] The overcast's brightness: about the clear sky's
    /// average at 20 degrees up (worked out once per sky).
    overcast_l: f32,
    sun: Vec3,
}

fn el_of_row(i: usize) -> f32 {
    let u = i as f32 / (LUT_EL - 1) as f32;
    EL_MIN + (std::f32::consts::FRAC_PI_2 - EL_MIN) * u * u
}

fn row_of_el(el: f32) -> f32 {
    let u = ((el - EL_MIN) / (std::f32::consts::FRAC_PI_2 - EL_MIN)).clamp(0.0, 1.0).sqrt();
    u * (LUT_EL - 1) as f32
}

/// What a level surface in the shade is lit by: the cosine-weighted average
/// of the table `cell` (row, column) over the upper half.
fn fill_of(cell: &dyn Fn(usize, usize) -> [f32; 3]) -> [f32; 3] {
    let (mut f, mut w) = ([0.0f32; 3], 0.0f32);
    for i in 0..LUT_EL - 1 {
        let (e0, e1) = (el_of_row(i).max(0.0), el_of_row(i + 1).max(0.0));
        // The band's share of a level surface's light: sin^2 between.
        let k = e1.sin().powi(2) - e0.sin().powi(2);
        for j in 0..LUT_AZ {
            let c = cell(i, j);
            for n in 0..3 {
                f[n] += c[n] * k;
            }
        }
        w += k * LUT_AZ as f32;
    }
    f.map(|x| x / w.max(1e-6))
}

/// [r42-look] (B21) The twilight: the light of a sky whose sun is at or
/// under the horizon (elevation sine `sun_y`), scattered down from the high
/// air still in the sun, on the screen's scale, toward a point `up` (sine of
/// its elevation) and `az` radians around from where the sun went down. It
/// comes in as the sun nears the horizon and fades through the civil and the
/// nautical twilight (about an hour and a quarter by the clock), as the eye
/// takes the fall: real dusk loses its light evenly in stops. Deep blue
/// overhead (the ozone's), slate toward the horizon, the afterglow over the
/// sunset while the sun is less than about 8 degrees down ([`sunward`]: the
/// blue keeps off it).
fn twilight(sun_y: f32, up: f32, az: f32) -> [f32; 3] {
    let come = smoothstep(0.14, -0.01, sun_y);
    if come <= 0.0 {
        return [0.0; 3];
    }
    let down = ((0.02 - sun_y).max(0.0) / 0.095).powf(1.3);
    // (Nothing left at the twilight's end.)
    let level = 0.15 * come * (-down).exp() * smoothstep(-0.25, -0.19, sun_y);
    let (zenith, horizon, glow) = ([0.42, 0.72, 1.75], [0.92, 0.98, 1.42], [3.4, 1.3, 0.35]);
    let k = up.clamp(0.0, 1.0).sqrt();
    let toward = (0.5 + 0.5 * az.cos()).powi(3);
    let after = 1.5 * toward * (-7.0 * up).exp() * smoothstep(-0.15, -0.01, sun_y);
    let blue = 1.0 - SUNSET_KEEPS * sunward(up, az);
    [0, 1, 2].map(|i| level * ((horizon[i] + (zenith[i] - horizon[i]) * k) * blue + glow[i] * after))
}

/// How much a point of the sky, as [`twilight`] takes it, is of the sunset
/// itself: `1` where the sun goes down .. `0` across from it and overhead.
fn sunward(up: f32, az: f32) -> f32 {
    (0.5 + 0.5 * az.cos()).powi(2) * (-2.0 * up).exp()
}

/// The share of the blue light laid over a low sun's sky that the sunset
/// itself is spared: spread evenly over the whole sky, it turned the orange
/// around a setting sun to a pale pink.
const SUNSET_KEEPS: f32 = 0.92;

impl DaySky {
    /// The sky for the sun in `sun`, with `haze` (see [`scatter`]),
    /// `scale` from radiance per unit sunlight to the screen and
    /// `overcast` `0..1`, its table built here (tests; the game keeps its
    /// tables, [`SkyTable`]).
    #[cfg(test)]
    pub fn new(sun: Vec3, haze: f32, scale: f32, overcast: f32) -> DaySky {
        DaySky::from_table(SkyTable::build(sun.y, haze, scale), sun, overcast)
    }

    /// The sky for the sun in `sun` from a table built for its height
    /// (cheap: the summaries only), with the light scattered more than once
    /// laid over it: the twilight ([`twilight`]) and, under a low sun, the
    /// sky's own light in the haze along the horizon (one scattering leaves
    /// the long way through it a flat orange with no blue at all; toward the
    /// sun that is what a sunset looks like, and it stays).
    pub fn from_table(table: SkyTable, sun: Vec3, overcast: f32) -> DaySky {
        let SkyTable { mut lut, sun_through } = table;
        // How low the sun is, for what only matters then.
        let low = smoothstep(0.42, 0.12, sun.y);
        let clear_fill = fill_of(&|i, j| lut[i * LUT_AZ + j]);
        for i in 0..LUT_EL {
            let up = el_of_row(i).max(0.0).sin();
            let haze_light = 0.55 * low * (-6.0 * up).exp();
            for j in 0..LUT_AZ {
                let az = j as f32 / (LUT_AZ - 1) as f32 * std::f32::consts::PI;
                let tw = twilight(sun.y, up, az);
                let haze_light = haze_light * (1.0 - SUNSET_KEEPS * sunward(up, az));
                let c = &mut lut[i * LUT_AZ + j];
                for k in 0..3 {
                    c[k] += clear_fill[k] * haze_light + tw[k];
                }
            }
        }
        let mut sky = DaySky { lut, sun_through, horizon: [0.0; 3], horizon_sun: [0.0; 3], zenith: [0.0; 3], fill: [0.0; 3], overcast: overcast.clamp(0.0, 1.0), overcast_l: 0.0, sun };
        sky.overcast_l = lum3(sky.mean_clear());
        // The summaries, read through the overcast.
        // [r42-look] The horizon all the way around, under a low sun mostly
        // that away from it: the fog takes this color in every direction (its
        // glow toward the sun is its own), and an average with the glare
        // around a setting sun in it drowned the whole city in amber.
        let row = row_of_el(0.0).round() as usize;
        let (mut h, mut n) = ([0.0; 3], 0.0);
        for j in 0..LUT_AZ {
            let c = sky.cell(row, j);
            let away = 0.5 - 0.5 * (j as f32 / (LUT_AZ - 1) as f32 * std::f32::consts::PI).cos();
            let w = 1.0 + (away * away - 1.0) * low;
            for k in 0..3 {
                h[k] += c[k] * w;
            }
            n += w;
        }
        sky.horizon = h.map(|x| x / n);
        sky.horizon_sun = sky.cell(row, 0);
        sky.zenith = sky.cell(LUT_EL - 1, 0);
        sky.fill = fill_of(&|i, j| sky.cell(i, j));
        sky
    }

    /// A cell of the table with the overcast laid over it.
    fn cell(&self, i: usize, j: usize) -> [f32; 3] {
        let c = self.lut[i * LUT_AZ + j];
        self.overcast_over(c, el_of_row(i), j as f32 / (LUT_AZ - 1) as f32 * std::f32::consts::PI)
    }

    /// The overcast laid over clear-sky radiance `c` at elevation `el`,
    /// `az` radians round from the sun.
    fn overcast_over(&self, c: [f32; 3], el: f32, az: f32) -> [f32; 3] {
        if self.overcast <= 0.0 {
            return c;
        }
        // An overcast's light: about the clear sky's average, a cool grey,
        // three times as bright overhead as at the horizon (CIE overcast).
        // [r36-light2] Through a thin or broken deck the sun's place stays
        // a brighter, warmer patch (it fades as the deck thickens): a
        // realistic grey day, not a flat grey card.
        let o = self.overcast;
        let grey = self.overcast_l * 0.9 * (1.0 + 2.0 * el.max(0.0).sin()) / 2.2;
        let el_s = self.sun.y.clamp(-1.0, 1.0).asin();
        let cos_sun = (el.cos() * el_s.cos() * az.cos() + el.sin() * el_s.sin()).max(0.0);
        let patch = 1.4 * (1.0 - 0.75 * o) * cos_sun.powi(6) * smoothstep(-0.05, 0.1, self.sun.y);
        let tint = [0.96 + 0.08 * patch, 1.0, 1.04 - 0.06 * patch];
        let g = grey * (1.0 + patch);
        [c[0] + (g * tint[0] - c[0]) * o, c[1] + (g * tint[1] - c[1]) * o, c[2] + (g * tint[2] - c[2]) * o]
    }

    fn mean_clear(&self) -> [f32; 3] {
        let row = row_of_el(0.35).round() as usize;
        let mut m = [0.0; 3];
        for j in 0..LUT_AZ {
            let c = self.lut[row * LUT_AZ + j];
            for k in 0..3 {
                m[k] += c[k] / LUT_AZ as f32;
            }
        }
        m
    }

    /// Radiance on the screen in direction `d` (y up).
    pub fn sample(&self, d: Vec3) -> [f32; 3] {
        let el = d.y.clamp(-1.0, 1.0).asin();
        let flat = Vec2::new(d.x, d.z);
        let sflat = Vec2::new(self.sun.x, self.sun.z);
        let cos_az = if flat.length_squared() > 1e-8 && sflat.length_squared() > 1e-8 { flat.normalize().dot(sflat.normalize()) } else { 1.0 };
        let fi = row_of_el(el);
        let fj = cos_az.clamp(-1.0, 1.0).acos() / std::f32::consts::PI * (LUT_AZ - 1) as f32;
        let (i0, j0) = (fi.floor() as usize, fj.floor() as usize);
        let (i1, j1) = ((i0 + 1).min(LUT_EL - 1), (j0 + 1).min(LUT_AZ - 1));
        let az = cos_az.clamp(-1.0, 1.0).acos();
        let (ti, tj) = (fi - i0 as f32, fj - j0 as f32);
        let at = |i: usize, j: usize| self.lut[i * LUT_AZ + j];
        let mut c = [0.0; 3];
        for k in 0..3 {
            let a = at(i0, j0)[k] + (at(i0, j1)[k] - at(i0, j0)[k]) * tj;
            let b = at(i1, j0)[k] + (at(i1, j1)[k] - at(i1, j0)[k]) * tj;
            c[k] = a + (b - a) * ti;
        }
        self.overcast_over(c, el, az)
    }
}

pub(super) fn lum3(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[derive(Component)]
#[require(super::depth::Shown = super::depth::both())]
pub(super) struct SkyDome;

/// Colour of the dome in direction `d` (unit vector, y up). Also paints
/// the cubemap the sky's reflections come from (`look`).
pub(super) fn sky_color(l: &SkyLook, d: Vec3) -> [f32; 3] {
    if d.y < 0.0 {
        // Below the horizon: the fog, so a glimpse under the ground's edge
        // is the haze the ground fades into.
        return l.horizon;
    }
    let up = d.y;
    // [r36-light] The night's dome (weighted by the night already):
    // horizon to glow band to zenith, the band fading out quickly as the
    // haze thins with height.
    let [zenith, horizon, glow] = l.night;
    let band = (1.0 - up / l.glow_height.max(0.02)).clamp(0.0, 1.0);
    let band = band * band;
    let k = up.powf(0.55);
    let mut c = [0.0; 3];
    for i in 0..3 {
        let base = horizon[i] + (zenith[i] - horizon[i]) * k;
        // [r42-look] (From the haze's own color at the horizon, so the far
        // ground and the sky meet without a line, up into the glow.)
        c[i] = base + (glow[i] - base) * band * smoothstep(0.0, 0.07, up);
    }
    // The clear day sky over it.
    if let Some(day) = &l.day {
        let s = day.sample(d);
        for i in 0..3 {
            c[i] += s[i];
        }
    }
    let cosang = d.dot(l.sun_dir).max(0.0);
    // [r42-look] Out of the haze along the horizon: the last three degrees
    // of sky are the color the far ground fades into, so the two meet without
    // a line (not toward the sun, where the haze glows by itself).
    let haze = (1.0 - smoothstep(0.0, 0.055, up)) * (1.0 - cosang.powi(3));
    for i in 0..3 {
        c[i] += (l.horizon[i] - c[i]) * haze;
    }
    // Glare around the moon: a broad halo and a tighter core.
    let halo = cosang.powf(6.0) * 0.45 + cosang.powf(48.0) * 1.2;
    let low = 1.0 - up * 0.6;
    for i in 0..3 {
        c[i] += l.halo[i] * halo * low;
    }
    c
}

/// The dome: a sphere seen from inside, denser near the horizon where the
/// colours change fastest.
fn dome_mesh(l: &SkyLook) -> MeshData {
    let mut m = MeshData::default();
    // Elevation of each ring, from a little under the horizon to the top.
    let elev: Vec<f32> = (0..=RINGS)
        .map(|r| {
            let t = r as f32 / RINGS as f32;
            -0.15 + (std::f32::consts::FRAC_PI_2 + 0.15) * t * t
        })
        .collect();
    for e in &elev {
        for s in 0..=SEGMENTS {
            let a = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let d = Vec3::new(e.cos() * a.cos(), e.sin(), e.cos() * a.sin());
            let p = d * RADIUS;
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([-d.x, -d.y, -d.z]);
            let c = sky_color(l, d);
            m.colors.push([c[0], c[1], c[2], 1.0]);
            m.uvs.push([0.0, 0.0]);
        }
    }
    let row = SEGMENTS as u32 + 1;
    for r in 0..RINGS as u32 {
        for s in 0..SEGMENTS as u32 {
            let i = r * row + s;
            // Wound to face inwards.
            m.indices.extend_from_slice(&[i, i + 1, i + row, i + 1, i + row + 1, i + row]);
        }
    }
    m
}

fn repaint(mesh: &mut Mesh, l: &SkyLook) {
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
    let colors: Vec<[f32; 4]> = pos
        .iter()
        .map(|p| {
            let c = sky_color(l, Vec3::from_array(*p).normalize_or_zero());
            [c[0], c[1], c[2], 1.0]
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
}

/// Spawn the dome on first use, repaint it when the sky changes, keep it
/// on the camera, and hide it under heat vision (whose sky is black).
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    look: Res<SkyLook>,
    lighting: Res<Lighting>,
    cams: Query<&GlobalTransform, (With<crate::camera::OrbitCamera>, Without<SkyDome>)>,
    mut dome: Query<(&Mesh3d, &mut Transform, &mut Visibility), With<SkyDome>>,
    mut painted: Local<Option<u64>>,
) {
    let _t = crate::frame_stats::span("sync_sky");
    let Ok((mesh, mut tf, mut vis)) = dome.single_mut() else {
        let data = dome_mesh(&look);
        let mat = materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, fog_enabled: false, cull_mode: None, ..default() });
        commands.spawn((Mesh3d(meshes.add(super::shared_mesh(&data, false))), MeshMaterial3d(mat), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, SkyDome, bevy::camera::visibility::NoFrustumCulling));
        *painted = Some(look.version);
        return;
    };
    if let Some(cam) = cams.iter().next() {
        let p = cam.translation();
        tf.translation = Vec3::new(p.x, 0.0, p.z);
    }
    let want = if lighting.heat { Visibility::Hidden } else { Visibility::Inherited };
    if *vis != want {
        *vis = want;
    }
    if *painted != Some(look.version) {
        *painted = Some(look.version);
        if let Some(mut m) = meshes.get_mut(&mesh.0) {
            repaint(&mut m, &look);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sun_at(el_deg: f32) -> Vec3 {
        let e = el_deg.to_radians();
        Vec3::new(e.cos(), e.sin(), 0.0)
    }

    /// [r36-light] A clear sky is blue overhead, paler at the horizon,
    /// brightest round the sun; the sun is white high up and orange low.
    #[test]
    fn the_day_sky_is_blue_and_the_low_sun_is_warm() {
        let sky = DaySky::new(sun_at(40.0), 2.0e-5, 1.0, 0.0);
        let z = sky.zenith;
        assert!(z[2] > z[1] && z[1] > z[0], "zenith blue: {z:?}");
        let h = sky.horizon;
        assert!(h[2] / h[0] < z[2] / z[0], "horizon paler than the zenith: {h:?} {z:?}");
        assert!(lum3(sky.horizon_sun) > lum3(sky.horizon), "brighter towards the sun");
        let high = sky.sun_through;
        let low = DaySky::new(sun_at(3.0), 2.0e-5, 1.0, 0.0).sun_through;
        assert!(high[2] / high[0] > 0.6, "high sun near white: {high:?}");
        assert!(low[2] / low[0] < 0.25, "low sun orange: {low:?}");
        assert!(lum3(low) < 0.5 * lum3(high));
        // Below the horizon no direct sun.
        assert_eq!(DaySky::new(sun_at(-4.0), 2.0e-5, 1.0, 0.0).sun_through, [0.0; 3]);
    }

    /// [r42-look] (B21) The haze under a setting sun keeps some blue: warm in
    /// the last degrees, never a flat amber, and no brighter than the sky over
    /// the sunset.
    #[test]
    fn the_sunset_haze_is_warm_not_amber() {
        for deg in [2.0, 4.0, 7.0] {
            let sky = DaySky::new(sun_at(deg), 2.2e-5, 37.7, 0.0);
            let h = sky.horizon;
            assert!(deg > 5.0 || h[0] > h[2], "{deg}: warm {h:?}");
            assert!(h[2] > 0.3 * h[0], "{deg}: amber {h:?}");
            assert!(lum3(h) < 0.5 * lum3(sky.horizon_sun), "{deg}: {h:?} {:?}", sky.horizon_sun);
        }
    }

    /// [r42-look] ... and the sky around the setting sun stays orange: the
    /// blue laid over the rest of the sky keeps off it (it came out a pale
    /// pink: red over blue 2.1 to 2.5 seven degrees up, now 2.9 and more),
    /// while the sky across from it is no warmer than its haze.
    #[test]
    fn the_sunset_is_orange_around_the_sun() {
        for deg in [0.0, 1.5, 3.0] {
            let sky = DaySky::new(sun_at(deg), 2.2e-5, 37.7, 0.0);
            for (row, az) in [(0.03f32, 0usize), (0.03, 4), (0.12, 0), (0.12, 4)] {
                let c = sky.cell(row_of_el(row).round() as usize, az);
                assert!(c[0] > 1.5 * c[1] && c[0] > 2.7 * c[2], "{deg} at {row}, {az}: pale {c:?}");
            }
            let across = sky.cell(row_of_el(0.03).round() as usize, LUT_AZ - 1);
            assert!(across[2] > 0.3 * across[0], "{deg}: {across:?}");
        }
    }

    #[test]
    fn overcast_greys_the_sky() {
        let sky = DaySky::new(sun_at(40.0), 2.0e-5, 1.0, 1.0);
        let z = sky.zenith;
        assert!((z[2] / z[0]) < 1.1, "grey: {z:?}");
        assert!(lum3(sky.zenith) > lum3(sky.horizon), "brighter overhead");
    }

    #[test]
    fn the_table_matches_the_integral() {
        let sun = sun_at(25.0);
        let sky = DaySky::new(sun, 2.0e-5, 1.0, 0.0);
        for d in [Vec3::new(0.3, 0.5, 0.8).normalize(), Vec3::new(-0.9, 0.1, 0.2).normalize(), Vec3::Y] {
            let (a, b) = (sky.sample(d), scatter(d, sun, 2.0e-5));
            assert!((lum3(a) / lum3(b) - 1.0).abs() < 0.12, "{d}: {a:?} vs {b:?}");
        }
    }
}
