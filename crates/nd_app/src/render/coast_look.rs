//! [r43-surf] The coast in the shaders: the drawn coast's map
//! (`nd_procgen::terrain::coast`) as a texture, and one WGSL source
//! ([`coast_wgsl`]) that the water (`water_look`) and the open ground
//! (`weathering`) both read, so the wave that breaks in the water is the one
//! whose wash runs up the sand.
//!
//! How a wave is made: every point off an open coast knows how far it is from
//! the waterline and which point of the waterline it faces (its *foot*). A
//! wave takes `surf_tau(s)` seconds to come in from `s` meters out, over a
//! floor that shoals as `coast::SHELF` says (its speed is the root of g times
//! the depth), so crests crowd together and slow down as they near the
//! beach. Waves come every [`PERIOD`] seconds; each has a number, and the
//! number and the foot say how high it stands there: a crest is only high
//! along some stretches of it, others on the next wave, so what breaks is
//! short pieces in loose rows, never a line. A piece breaks where the water
//! is no deeper than about its height over 0.6: big ones far out, small ones
//! by the sand. It leaves lace behind it that thins out, and when it reaches
//! the beach it runs up it and drains back, on the ground's side.
//!
//! Nothing is a picture sliding about: the foam keeps to its place on the
//! water, and only the waves move.
//!
//! Close to the eye the water is a fine mesh ([`SurfPatch`]) that really
//! stands up with the waves; the flat sheet is left out under it.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat};
use nd_procgen::terrain::coast::{self, Coast};
use nd_sim::Vec2 as SVec2;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use super::water_look::{WaterLook, WaterMaterial};
use super::{LandscapeRender, Materials};
use crate::sim::Sim;

/// Seconds from one wave to the next.
pub(super) const PERIOD: f32 = 6.0;

/// The swell in still air, and what a storm adds to it, meters.
const SWELL: [f32; 2] = [0.6, 1.7];

/// How high the swell stands off an open coast, meters, by the wind (0..1):
/// small in still air, a real sea in a storm.
pub(super) fn swell_height(wind: f32) -> f32 {
    SWELL[0] + SWELL[1] * wind.clamp(0.0, 1.0).powf(1.4)
}

/// What both shaders read of the coast.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub(super) struct CoastParams {
    /// x: half the side of the square the map covers (m); y: grid points a
    /// side; z: 1 with a map, 0 without.
    pub map: Vec4,
    /// x: the swell's height (m); y: the wind, 0..1; z: how clear the water
    /// is (murk a meter); w: how much grows on the sea floor.
    pub sea: Vec4,
    /// The sand's color; w: how wet the rain has made it, 0..1.
    pub sand: Vec4,
    pub shallow: Vec4,
    pub deep: Vec4,
    /// The fine mesh by the camera: x, z of its middle, half its side, 1
    /// when it is drawn.
    pub fine: Vec4,
}

/// The coast's bindings and functions, the texture, its sampler and the
/// parameters bound from `at` on.
pub(super) fn coast_wgsl(at: u32) -> String {
    let consts = format!(
        "const CALM_LO: f32 = {:?};\nconst CALM_HI: f32 = {:?};\nconst OPEN_LO: f32 = {:?};\nconst OPEN_HI: f32 = {:?};\nconst COAST_CELL: f32 = {:?};\nconst COAST_BANK: f32 = {:?};\nconst BEACH_SLOPE: f32 = {:?};\nconst SHELF: f32 = {:?};\nconst SURF_T: f32 = {PERIOD:?};\n",
        coast::CALM_REACH[0],
        coast::CALM_REACH[1],
        coast::OPEN_REACH[0],
        coast::OPEN_REACH[1],
        coast::COAST_CELL,
        nd_sim::landscape::BANK_HEIGHT,
        coast::BEACH_SLOPE,
        coast::SHELF,
    );
    format!(
        "@group(#{{MATERIAL_BIND_GROUP}}) @binding({at}) var coast_map: texture_2d<f32>;\n@group(#{{MATERIAL_BIND_GROUP}}) @binding({}) var coast_sampler: sampler;\n{consts}{COAST_TYPES}@group(#{{MATERIAL_BIND_GROUP}}) @binding({}) var<uniform> coast: CoastParams;\n{COAST_FN_SRC}",
        at + 1,
        at + 2,
    )
}

const COAST_TYPES: &str = r#"
struct CoastParams {
    map: vec4<f32>,
    sea: vec4<f32>,
    sand: vec4<f32>,
    shallow: vec4<f32>,
    deep: vec4<f32>,
    fine: vec4<f32>,
}
"#;

const COAST_FN_SRC: &str = r#"
fn c_hash(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(vec2<i32>(p) + vec2<i32>(1048576));
    var h = q.x * 1664525u + q.y * 1013904223u + 374761393u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    return f32(h) * (1.0 / 4294967295.0);
}

fn c_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(c_hash(i), c_hash(i + vec2(1.0, 0.0)), u.x);
    let b = mix(c_hash(i + vec2(0.0, 1.0)), c_hash(i + vec2(1.0, 1.0)), u.x);
    return mix(a, b, u.y);
}

// Turned axes, so no lattice shows where two noises meet.
fn c_turn(p: vec2<f32>) -> vec2<f32> {
    return vec2(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8);
}

// The map at world (x, z): distance to the simulation's waterline (land
// positive), width of the sand outside it, openness to the swell, distance
// to a hard edge. A cubic B-spline (four bilinear reads), so the crests that
// follow it have no corners at the grid's cells.
fn coast_at(p: vec2<f32>) -> vec4<f32> {
    let n = coast.map.y;
    if coast.map.z < 0.5 {
        return vec4(-400.0, 0.0, 0.0, 60.0);
    }
    let g = clamp((p + coast.map.x) / COAST_CELL, vec2(0.0), vec2(n - 1.0));
    let i = floor(g);
    let f = g - i;
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - 3.0 * f + 3.0 * f2 - f3) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let ga = w0 + w1;
    let gb = w2 + w3;
    let a = (i - 0.5 + w1 / ga) / n;
    let b = (i + 1.5 + w3 / gb) / n;
    let t00 = textureSampleLevel(coast_map, coast_sampler, a, 0.0);
    let t10 = textureSampleLevel(coast_map, coast_sampler, vec2(b.x, a.y), 0.0);
    let t01 = textureSampleLevel(coast_map, coast_sampler, vec2(a.x, b.y), 0.0);
    let t11 = textureSampleLevel(coast_map, coast_sampler, b, 0.0);
    var c = mix(mix(t11, t01, ga.x), mix(t10, t00, ga.x), ga.y);
    // Past the map: open water with no beach.
    let out = max(abs(p.x), abs(p.y)) - coast.map.x;
    c.y *= 1.0 - smoothstep(-20.0, 0.0, out);
    return c;
}

// The way up the beach from the water at p.
fn coast_up(p: vec2<f32>) -> vec2<f32> {
    let n = coast.map.y;
    let o = 1.2 / n;
    let q = ((p + coast.map.x) / COAST_CELL + 0.5) / n;
    let dx = textureSampleLevel(coast_map, coast_sampler, q + vec2(o, 0.0), 0.0).x - textureSampleLevel(coast_map, coast_sampler, q - vec2(o, 0.0), 0.0).x;
    let dz = textureSampleLevel(coast_map, coast_sampler, q + vec2(0.0, o), 0.0).x - textureSampleLevel(coast_map, coast_sampler, q - vec2(0.0, o), 0.0).x;
    return normalize(vec2(dx, dz) + vec2(1e-5, 0.0));
}

// How sandy the shore is, 0 rock to 1 sand (`CoastSpot::sand`).
fn coast_sandy(c: vec4<f32>) -> f32 {
    let lo = mix(CALM_LO, OPEN_LO, c.z);
    let hi = mix(CALM_HI, OPEN_HI, c.z);
    return clamp((c.y - lo) / (hi - lo), 0.0, 1.0);
}

// The water's depth s meters out from the drawn waterline.
fn coast_depth(s: f32, reach: f32) -> f32 {
    let o = max(s, 0.0) * max(14.0 / max(reach, 1.0), 1.0);
    return min(BEACH_SLOPE * o, SHELF * pow(o, 0.6667));
}

// Seconds a wave takes to come in from s meters out.
fn surf_tau(s: f32) -> f32 {
    return 1.5 / sqrt(9.81 * SHELF) * pow(max(s, 0.0) + 1.5, 0.6667);
}

// How much later a wave comes in at this stretch of the shore: crests lie
// at a slant to it here and there.
fn surf_late(foot: vec2<f32>) -> f32 {
    return 9.0 * (c_noise(foot * 0.0071 + 3.7) - 0.5) + 3.2 * (c_noise(c_turn(foot) * 0.026) - 0.5);
}

// Wave number id at a foot: x its height over the swell's, y how much of a
// breaker it is there (0 along most of it).
fn surf_piece(id: f32, foot: vec2<f32>) -> vec2<f32> {
    let r = vec2(c_hash(vec2(id, 11.0)), c_hash(vec2(id, 47.0)));
    let q = c_turn(foot) * 0.027 + r * 380.0;
    let m = c_noise(q) * 0.72 + c_noise(q * 2.7 + 9.1) * 0.28;
    let from_ = mix(0.47, 0.36, coast.sea.y);
    let k = smoothstep(from_, from_ + 0.2, m);
    let big = 0.62 + 0.5 * r.x;
    return vec2(big * (0.34 + 0.66 * k), k);
}

struct Surf {
    // Height over still water, its slope up the beach.
    height: f32,
    slope: f32,
    // The breaking crest, the lace behind it (how much of the water it
    // covers), and the wave's smooth face in front.
    white: f32,
    lace: f32,
    face: f32,
}

// How far out a wave h meters high breaks.
fn surf_break(h: f32) -> f32 {
    return pow(max(h, 0.02) / (0.38 * SHELF), 1.5);
}

// The surf s meters out from the waterline, in front of `foot`. `amp`: the
// swell's height here. `rag`: seconds the crest is torn back and forth.
fn surf_at(s: f32, foot: vec2<f32>, amp: f32, t: f32, rag: f32) -> Surf {
    var o: Surf;
    let ph = (t + surf_tau(s) + surf_late(foot)) / SURF_T;
    let id = floor(ph);
    // Seconds since the last crest passed, and until the next.
    let u = (ph - id) * SURF_T;
    let v = SURF_T - u;
    let far_ = 1.0 - smoothstep(75.0, 125.0, s);
    let depth = coast_depth(s, 14.0);
    let dtau = 0.6667 * 1.5 / sqrt(9.81 * SHELF) * pow(max(s, 0.0) + 1.5, -0.3333);
    for (var k = 0; k < 2; k = k + 1) {
        let w = surf_piece(id + f32(k), foot);
        let full = amp * w.x;
        let at = surf_break(full);
        // Swell standing up as it shoals, then spent as it runs in.
        var h = full * mix(0.45, 1.0, 1.0 - smoothstep(at, at * 2.2 + 12.0, s)) * far_;
        h = min(h, 0.62 * depth + 0.05 * amp);
        let steep = 1.0 - smoothstep(at, at * 1.8 + 6.0, s);
        let broken = w.y * (1.0 - smoothstep(at * 0.86, at * 1.04, s));
        if k == 0 {
            // Behind its crest: a long back.
            let a = u / 1.25;
            let q = 1.0 / (1.0 + a * a);
            let fade = 1.0 - u / SURF_T;
            o.height += h * q * fade;
            o.slope += -h * (-2.0 * a * q * q / 1.25 * fade - q / SURF_T) * dtau;
            o.face = max(o.face, w.y * w.y * steep * (1.0 - smoothstep(0.0, 1.6, u)) * far_);
            let e = u + rag;
            // (Narrower and torn toward the ends of a piece.)
            let last = mix(0.12, 1.15, broken);
            o.white = max(o.white, smoothstep(0.0, 0.45, broken + rag * 0.5) * smoothstep(-0.12, 0.05, e) * (1.0 - smoothstep(last * 0.3, last, e)));
            o.lace = max(o.lace, broken * smoothstep(0.1, 0.5, u) * exp(-max(u - 0.4, 0.0) / 1.9));
        } else {
            // In front of the next: a steep, smooth face.
            let l = mix(1.1, 0.42, steep);
            let a = v / l;
            let q = 1.0 / (1.0 + a * a);
            let fade = 1.0 - v / SURF_T;
            o.height += h * q * fade;
            o.slope += h * (-2.0 * a * q * q / l * fade - q / SURF_T) * dtau;
            o.face = max(o.face, w.y * w.y * steep * smoothstep(1.5, 0.25, v) * far_);
            o.white = max(o.white, broken * smoothstep(0.22, 0.0, v + rag));
        }
    }
    return o;
}

// The wash on the sand at `foot`: x how far up it stands now (m along the
// sand), y how far this wave ran at most, z seconds since it came, w how far
// the biggest run.
fn surf_wash(foot: vec2<f32>, amp: f32, reach: f32, t: f32) -> vec4<f32> {
    let ph = (t + surf_tau(0.0) + surf_late(foot)) / SURF_T;
    let id = floor(ph);
    let u = (ph - id) * SURF_T;
    let w = surf_piece(id, foot);
    let r = vec2(c_hash(vec2(id, 5.0)) * 90.0, 0.0);
    let lobe = c_noise(foot * 0.16 + r) * 0.6 + c_noise(foot * 0.47 + r) * 0.4;
    let most = min((0.7 + 6.2 * amp) * 0.95, reach * 0.8);
    let run = most * (0.38 + 0.5 * w.y + 0.12 * w.x) * (0.55 + 0.75 * lobe);
    let q = clamp(u / (SURF_T * 0.86), 0.0, 1.0);
    // Up fast, back slowly.
    let x = run * 4.0 * pow(q, 0.72) * (1.0 - pow(q, 0.72));
    return vec4(x, run, u, most);
}

// Torn, netted foam: `cover` 0..1 of the water under it. `px`: the size of
// a pixel on the ground (m), past which the net is its mean.
fn surf_lace(p: vec2<f32>, cover: f32, px: f32) -> f32 {
    let warp = vec2(c_noise(p * 0.7), c_noise(p * 0.7 + 17.0)) * 1.3;
    let q = c_turn(p) + warp;
    let a = 1.0 - abs(2.0 * c_noise(q * 0.62) - 1.0);
    let b = 1.0 - abs(2.0 * c_noise(c_turn(q) * 1.55 + 4.0) - 1.0);
    let c = c_noise(q * 5.0);
    let web = a * 0.45 + b * 0.4 + c * 0.15;
    let from_ = 1.02 - 0.72 * cover;
    // Bubbles in it and a ragged rim, close by.
    let near_ = 1.0 - smoothstep(0.02, 0.14, px);
    let froth = c_noise(p * 8.5) * 0.55 + c_noise(c_turn(p) * 23.0) * 0.45;
    let net = smoothstep(from_, from_ + 0.2, web + (froth - 0.5) * 0.3 * near_) * (1.0 - 0.55 * near_ * smoothstep(0.62, 0.3, froth));
    return mix(net, cover * cover * 0.55, smoothstep(0.7, 2.6, px));
}
"#;

/// The ground's side of the coast: beaches, the wash on them and the floor
/// of the sea.
pub(super) const SHORE_GROUND_SRC: &str = r#"
struct Shore {
    // How much of this is shore at all, its color, how wet it is, the water
    // running over it, foam, and the bend of its normal.
    on: f32,
    rgb: vec3<f32>,
    wet: f32,
    film: f32,
    foam: f32,
    bend: vec3<f32>,
    // 1 under water: no glint of the sun down there.
    sunk: f32,
}

// A field of soft dents (footprints, wind-blown humps) and its slope.
fn shore_dents(p: vec2<f32>) -> vec2<f32> {
    let e = 0.06;
    let h = c_noise(p);
    return vec2(c_noise(p + vec2(e, 0.0)) - h, c_noise(p + vec2(0.0, e)) - h) / e;
}

fn shore_ground(base: vec3<f32>, world: vec3<f32>, n: vec3<f32>, eye: vec3<f32>, t: f32) -> Shore {
    var o: Shore;
    o.rgb = base;
    let p = world.xz;
    if coast.map.z < 0.5 || world.y > 6.0 || max(abs(p.x), abs(p.y)) > coast.map.x {
        return o;
    }
    let c = coast_at(p);
    if c.y < 0.25 || c.x > 34.0 || c.x < -170.0 {
        return o;
    }
    let is_shore = smoothstep(0.25, 2.0, c.y);
    let sandy = coast_sandy(c);
    let px = distance(world, eye) * 0.0011;
    // Meters up the beach from the drawn waterline: by the map, and close to
    // the water by the drawn ground's own height, so the wash starts where
    // the water's surface meets this very triangle.
    var up = c.x + c.y;
    let y = world.y + 0.08;
    let by_height = select(y / BEACH_SLOPE, y * c.y / COAST_BANK, y > 0.0);
    up = mix(up, by_height, smoothstep(-0.7, -0.35, y) * (1.0 - smoothstep(0.8, 1.15, y)) * step(-20.0, c.x));
    let n1 = c_noise(p * 0.11 + 2.0);
    let n2 = c_noise(c_turn(p) * 0.43);
    let n3 = c_noise(p * 1.9);

    // The sand, paler and rougher up by the grass; shingle and rock on the
    // rocky stretches, in patches.
    let inland = mix(3.0, 15.0, sandy) * (0.55 + 0.9 * n1) + 2.6 * (n2 - 0.5);
    let edge = 1.0 - smoothstep(inland - 1.2, inland + 1.6, c.x + 1.1 * (n3 - 0.5));
    let low = 1.0 - smoothstep(2.3, 3.4, world.y);
    let flat_ = smoothstep(0.8, 0.93, n.y);
    let ground = is_shore * edge * low * flat_;
    var sand = coast.sand.rgb * vec3(0.9, 0.86, 0.79) * (0.86 + 0.2 * n1 + 0.1 * n3);
    let gray = dot(coast.sand.rgb, vec3(0.3, 0.55, 0.15));
    let stone = mix(vec3(gray * 0.42), coast.sand.rgb * 0.42, 0.35) * (0.7 + 0.6 * n3);
    let stony = smoothstep(0.55, 0.2, sandy + 0.5 * (n2 - 0.5));
    sand = mix(sand, stone, stony * 0.85);
    // Thin grass coming in over the back of the sand.
    let tufts = smoothstep(0.55, 0.8, n2 + 0.35 * (c.x / max(inland, 1.0)) + 0.2 * (n3 - 0.5));
    var rgb = mix(base, mix(sand, base, tufts * 0.55 * step(0.0, c.x)), ground);
    var bend = vec2(0.0);

    // The wash and what it leaves.
    let amp = coast.sea.x * c.z + 0.1;
    let nup = coast_up(p);
    let foot = p - nup * up;
    if up > -2.0 && ground > 0.0 {
        let w = surf_wash(foot, amp, c.y, t);
        let ragged = 0.35 * (n3 - 0.5) + 0.5 * (n2 - 0.5);
        let cover = smoothstep(0.12, -0.12, up + ragged - w.x) * step(0.02, w.x);
        o.film = cover * ground;
        // Lace on the water while it runs, a line of foam at its edge, and
        // the line left lying at the top as it drains.
        let rim = smoothstep(0.55, 0.05, abs(up + ragged - w.x + 0.12)) * smoothstep(0.0, 0.3, w.x);
        let spent = clamp(w.z / SURF_T, 0.0, 1.0);
        let net = surf_lace(p, clamp(0.85 - 0.75 * spent, 0.0, 1.0) * smoothstep(0.1, 0.8, amp), px) * cover;
        let mark = smoothstep(0.3, 0.05, abs(up + ragged * 1.4 - w.y)) * smoothstep(SURF_T * 0.3, SURF_T * 0.45, w.z) * (1.0 - spent) * n3;
        o.foam = clamp(max(rim * (0.9 - 0.4 * spent), max(net, mark)), 0.0, 1.0) * ground * mix(1.0, 0.5, stony);
        // Wet as high as the water has been, drying out above it.
        let top = w.w * (0.86 + 0.3 * n1) + 0.6 * (n2 - 0.5);
        o.wet = max(1.0 - smoothstep(top - 0.8, top + 0.9, up), o.film) * ground;
        // Rain wets the rest, not quite as dark.
        o.wet = max(o.wet, 0.8 * coast.sand.w * ground);
        // A broken line of weed and drift at the top of the tide.
        let line = top + 1.6 + 1.6 * (n1 - 0.5);
        let wrack = smoothstep(0.7, 0.0, abs(up - line + 1.4 * (n3 - 0.5))) * smoothstep(0.42, 0.75, c_noise(p * 0.6 + 31.0)) * smoothstep(0.45, 0.62, c_noise(p * 7.0)) * smoothstep(1.2, 0.3, px);
        rgb = mix(rgb, vec3(0.055, 0.045, 0.028), wrack * 0.75 * ground);
        let dry = ground * (1.0 - o.wet);
        // Humps and footprints in the dry sand, wind ripples, a pair of
        // wheel tracks here and there.
        let close = smoothstep(0.14, 0.03, px);
        bend += (shore_dents(p * 1.45) * 0.17 + shore_dents(c_turn(p) * 3.4) * 0.11) * dry * close;
        bend += shore_dents(p * 0.28) * 0.055 * dry;
        let rip = dot(p, vec2(0.92, 0.39)) * 27.0 + 5.0 * c_noise(p * 0.8);
        bend += vec2(0.92, 0.39) * cos(rip) * 0.07 * dry * smoothstep(0.035, 0.012, px) * smoothstep(0.4, 0.7, n1);
        let track = up - top - 3.2 - 2.4 * sin(dot(foot, vec2(-nup.y, nup.x)) * 0.02 + n1 * 2.0);
        let rut = smoothstep(0.2, 0.08, abs(abs(track) - 0.85)) * smoothstep(0.52, 0.62, c_noise(foot * 0.006 + 51.0)) * dry * sandy;
        rgb *= 1.0 - 0.2 * rut * smoothstep(0.5, 0.1, px);
        bend += nup * sign(abs(track) - 0.85) * rut * 0.25 * close;
    }
    // The floor of the shallows: rippled sand, weed and stones on it, light
    // gathered in nets by the waves.
    let under = smoothstep(0.6, -0.6, up);
    if under > 0.0 {
        let deep = coast_depth(-up, c.y);
        var bed = sand * 0.8;
        let g1 = c_noise(p * 0.045 + 7.0) * 0.6 + n1 * 0.25 + n3 * 0.15;
        let grow = smoothstep(0.62 - 0.22 * coast.sea.w, 0.72 - 0.16 * coast.sea.w, g1) * smoothstep(0.5, 1.6, deep);
        bed = mix(bed, vec3(0.022, 0.034, 0.016) * (0.7 + 0.8 * n3), grow * 0.85);
        let rocks = smoothstep(0.6, 0.75, n2 * 0.6 + n1 * 0.4 + 0.35 * stony) * smoothstep(0.0, 0.6, deep);
        bed = mix(bed, stone * 0.7, rocks);
        let net = c_noise(c_turn(p) * 1.1 + vec2(t * 0.35, -t * 0.2)) - c_noise(p * 1.3 - vec2(t * 0.3, t * 0.22) + 9.0);
        bed *= 1.0 + 0.5 * smoothstep(0.1, 0.0, abs(net)) * smoothstep(0.1, 0.5, deep) * (1.0 - smoothstep(1.5, 3.0, deep)) * smoothstep(0.35, 0.1, px);
        rgb = mix(rgb, bed, under * is_shore * smoothstep(-170.0, -130.0, c.x));
        o.wet = max(o.wet, under * is_shore);
        let rib = dot(p, nup) * 9.0 + 4.0 * n2;
        bend += nup * cos(rib) * 0.12 * under * smoothstep(0.1, 0.03, px) * (1.0 - rocks) * smoothstep(2.4, 0.8, deep);
        o.sunk = under * is_shore * smoothstep(0.0, 0.4, deep);
    }
    o.rgb = rgb;
    o.on = max(ground, under * is_shore);
    o.bend = vec3(bend.x, 0.0, bend.y);
    return o;
}
"#;

/// The coast as the shaders have it: made afresh when the drawn coast moves.
#[derive(Resource, Default)]
pub(super) struct CoastLook {
    image: Handle<Image>,
    params: CoastParams,
    /// The swell's height, easing after the wind.
    swell: Option<f32>,
}

/// The fine mesh of water by the camera, one per way of looking (its rows
/// run from the far side to the near one, so a crest covers the water behind
/// it: the water is blended, and nothing sorts it within a mesh).
#[derive(Component)]
pub(super) struct SurfPatch(usize);

/// Half the fine mesh's side and its cell, meters.
const FINE_HALF: f32 = 96.0;
const FINE_CELL: f32 = 1.0;
/// The fine mesh is drawn with the eye lower than this over the water.
const FINE_EYE: f32 = 70.0;

/// A 16-bit float (the map's numbers: hundreds of meters at most).
pub(super) fn f16_bits(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32 - 112;
    if exp <= 0 {
        return sign;
    }
    let man = b & 0x7f_ffff;
    sign | (((exp.min(30) as u32) << 10) + ((man + 0x1000) >> 13)) as u16
}

fn coast_image(coast: &Coast) -> Image {
    let (n, _) = coast.size();
    let mut data = Vec::with_capacity(n * n * 8);
    for t in coast.texels() {
        for v in t {
            data.extend_from_slice(&f16_bits(v).to_le_bytes());
        }
    }
    let mut im = Image::new(Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    im.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::ClampToEdge, address_mode_v: ImageAddressMode::ClampToEdge, mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, ..default() });
    im
}

/// How clear the water is over the shallows (murk a meter down) and how much
/// grows on its floor, by climate.
fn water_by_climate(c: nd_sim::Climate) -> (f32, f32) {
    use nd_sim::Climate as C;
    match c {
        C::Tropical => (0.42, 0.45),
        C::Desert => (0.55, 0.3),
        C::Temperate => (0.85, 0.7),
        C::Arctic => (0.8, 0.3),
        C::Volcanic => (0.7, 0.6),
    }
}

fn fine_mesh(way: usize) -> Mesh {
    let n = (FINE_HALF * 2.0 / FINE_CELL) as usize + 1;
    let at = |i: usize| -FINE_HALF + i as f32 * FINE_CELL;
    let mut m = nd_procgen::MeshData::default();
    for j in 0..n {
        for i in 0..n {
            m.positions.push([at(i), nd_sim::landscape::WATER_LEVEL, at(j)]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.colors.push([1.0, 1.0, 1.0, 0.86]);
            m.uvs.push([0.0, 0.0]);
            // (2: the fine mesh, see the water's shader.)
            m.aux.push([-60.0, 2.0]);
        }
    }
    // Rows from far to near for an eye looking along +x, -x, +z, -z.
    for a in 0..n - 1 {
        for b in 0..n - 1 {
            let row = if way % 2 == 0 { n - 2 - a } else { a };
            let (i, j) = if way < 2 { (row, b) } else { (b, row) };
            let k = (j * n + i) as u32;
            let w = n as u32;
            m.indices.extend_from_slice(&[k, k + w, k + 1, k + 1, k + w, k + w + 1]);
        }
    }
    super::to_mesh(&m, false)
}

/// Hand the coast to the water and the ground: the map when the drawn coast
/// moves, the swell as the wind changes, and the fine mesh under the camera.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync_coast(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    assets: Res<crate::assets::GameAssets>,
    land: Res<LandscapeRender>,
    mats: Res<Materials>,
    mut look: ResMut<CoastLook>,
    mut water_look: ResMut<WaterLook>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut water_mats: ResMut<Assets<WaterMaterial>>,
    mut weather_mats: ResMut<Assets<super::weathering::WeatherMaterial>>,
    cams: Query<&GlobalTransform, With<Camera3d>>,
    rain: Res<super::street_look::GroundWet>,
    mut fine: Query<(&SurfPatch, &mut Transform, &mut Visibility)>,
    mut last: Local<Option<(u64, u64)>>,
) {
    let _t = crate::frame_stats::span("sync_coast");
    let w = &sim.world;
    let coast = land.tiles.as_ref().map(|t| t.coast()).filter(|_| !w.landscape.is_flat());
    let mut p = look.params;
    // The map: the drawn ground is what it goes with.
    let key = (sim.generation, land.coast_moved);
    if *last != Some(key) || assets.palette_changed || sim.full_rebuild {
        *last = Some(key);
        p = CoastParams::default();
        if let Some(c) = coast {
            look.image = images.add(coast_image(c));
            let (n, half) = c.size();
            p.map = Vec4::new(half, n as f32, 1.0, 0.0);
            let (sand, shallow, deep) = nd_procgen::terrain::coast_colors(&w.landscape, &assets.palette);
            let v = |c: [f32; 3]| Vec4::new(c[0], c[1], c[2], 0.0);
            (p.sand, p.shallow, p.deep) = (v(sand), v(shallow), v(deep));
        }
    }
    // The swell follows the wind over several seconds, in steps too small to
    // see (each is a write of the ground's material).
    let wind = w.weather.wind.clamp(0.0, 1.0);
    let want = swell_height(wind);
    let swell = look.swell.map_or(want, |s| s + (want - s) * (1.0 - (-time.delta_secs() / 6.0).exp()));
    look.swell = Some(swell);
    let (clear, weed) = water_by_climate(w.landscape.params.climate);
    let step = |v: f32, by: f32| (v / by).round() * by;
    p.sea = Vec4::new(step(swell, 0.02), step((swell - SWELL[0]) / SWELL[1], 0.02), clear, weed);
    p.sand.w = step(rain.0, 0.04);
    let ground = CoastParams { fine: Vec4::ZERO, ..p };
    // The land's own material, and the plain earth's.
    for h in mats.land.iter().chain(mats.weather[nd_procgen::Surface::Dirt.index()].iter()) {
        if weather_mats.get(h).is_some_and(|m| m.extension.coast != ground || m.extension.coast_map != look.image) {
            if let Some(mut m) = weather_mats.get_mut(h) {
                m.extension.coast = ground;
                m.extension.coast_map = look.image.clone();
            }
        }
    }
    // The fine mesh: ahead of a low eye, over surf.
    let mut show = None;
    if let (Some(cam), Some(c)) = (cams.iter().next(), coast) {
        let (eye, dir) = (cam.translation(), cam.forward());
        let flat = Vec2::new(dir.x, dir.z).normalize_or(Vec2::X);
        let at = Vec2::new(eye.x, eye.z) + flat * 62.0;
        let near = |q: Vec2| c.at(nd_sim::Vec2::new(q.x, q.y)).is_some_and(|s| s.surf > 0.05 && s.d.abs() < 150.0);
        if eye.y < FINE_EYE && (near(at) || near(Vec2::new(eye.x, eye.z))) {
            let way = if flat.x.abs() > flat.y.abs() { usize::from(flat.x < 0.0) } else { 2 + usize::from(flat.y < 0.0) };
            show = Some(((at / 4.0).round() * 4.0, way));
        }
    }
    p.fine = show.map_or(Vec4::ZERO, |(at, _)| Vec4::new(at.x, at.y, FINE_HALF, 1.0));
    if show.is_some() && fine.is_empty() {
        let mat = water_look.material(&mut water_mats);
        for way in 0..4 {
            commands.spawn((Mesh3d(meshes.add(fine_mesh(way))), MeshMaterial3d(mat.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, SurfPatch(way)));
        }
        // Drawn from the next frame on.
        p.fine = Vec4::ZERO;
    }
    for (k, mut tf, mut vis) in &mut fine {
        vis.set_if_neq(if show.is_some_and(|(_, way)| way == k.0) { Visibility::Inherited } else { Visibility::Hidden });
        if let Some((at, _)) = show {
            tf.translation = Vec3::new(at.x, 0.0, at.y);
        }
    }
    look.params = p;
    if let Some(mut m) = water_look.mat.as_ref().and_then(|h| water_mats.get_mut(h)) {
        m.extension.coast = p;
        m.extension.coast_map = look.image.clone();
    }
}

/// A tile of what lies and grows on the shore (`shore_props`).
#[derive(Component, Clone)]
pub(super) struct ShorePropTag;

fn tile_middle((i, j): (i32, i32)) -> Vec3 {
    let side = nd_procgen::terrain::shore_props::TILE;
    Vec3::new((i as f32 + 0.5) * side, 0.0, (j as f32 + 0.5) * side)
}

/// One tile's meshes, each with its origin in the middle of the tile: Bevy
/// measures a detail layer's fade from there. With the world's as theirs
/// they cast shadows and were not drawn a few hundred meters from the middle
/// of the map.
fn tile_meshes(g: &nd_procgen::Geometry, k: (i32, i32)) -> Vec<super::cell_jobs::ReadyMesh> {
    let at = tile_middle(k);
    super::mesh_util::geometry_layers(g)
        .map(|(lod, s, m)| {
            let mut m = m.clone();
            for p in &mut m.positions {
                *p = [p[0] - at.x, p[1], p[2] - at.z];
            }
            (s, super::to_mesh(&m, true), lod)
        })
        .collect()
}

/// The ground taken by lots, zones and clearings, each with its bounds.
fn taken_ground<'a>(w: &'a nd_sim::World, cleared: &'a [Vec<SVec2>]) -> impl Iterator<Item = (SVec2, SVec2, &'a [SVec2])> {
    let polys = w.zones.values().map(|z| z.polygon.as_slice()).chain(w.lots.values().map(|l| l.polygon.as_slice())).chain(cleared.iter().map(|p| p.as_slice()));
    polys.filter(|poly| poly.len() >= 3).map(|poly| {
        let (lo, hi) = nd_sim::geom::bounds(poly);
        (lo, hi, poly)
    })
}

/// [r43-final] A key for the taken ground the shore's props could lie on.
/// They were laid again whenever a building anywhere in the city was
/// finished, 0.1 to 0.16 s in one frame every few seconds of fast growth.
fn shore_taken_key(w: &nd_sim::World, coast: &nd_procgen::terrain::coast::Coast) -> u64 {
    let mut h = DefaultHasher::new();
    for (lo, hi, poly) in taken_ground(w, &w.cleared_ground()) {
        // (Props lie up to 24 m inland; the map's distances are read between
        // its 10 m grid points.)
        let reach = (hi - lo).length() * 0.5 + 24.0 + 2.0 * nd_procgen::terrain::coast::COAST_CELL;
        if coast.at((lo + hi) * 0.5).is_some_and(|s| s.d.abs() < reach) {
            poly.len().hash(&mut h);
            for p in poly {
                (p.x.to_bits(), p.y.to_bits()).hash(&mut h);
            }
        }
    }
    h.finish()
}

/// [r44-ground] The shore's props of one world, laid beside those on screen.
pub(super) struct ShoreLaid {
    /// The roads and the taken ground they keep off.
    roads: u64,
    taken: u64,
    /// Every tile with any: its fingerprint, and its meshes if it is not on
    /// screen as it is.
    tiles: Vec<((i32, i32), u64, Option<Vec<super::cell_jobs::ReadyMesh>>)>,
}

/// The shore's props on screen: each tile's fingerprint and entities.
#[derive(Resource, Default)]
pub(super) struct ShoreProps {
    drawn: HashMap<(i32, i32), (u64, Vec<Entity>)>,
}

impl ShoreProps {
    /// The tiles as they lie, for [`lay_shore`]; None with nature `off`.
    pub(super) fn lie(&self, off: bool) -> Option<HashMap<(i32, i32), u64>> {
        (!off).then(|| self.drawn.iter().map(|(k, d)| (*k, d.0)).collect())
    }
}

/// Boulders, driftwood and dune grass on `w`'s shore, on the ground as
/// `drawn`; meshes only for the tiles that do not lie so already.
pub(super) fn lay_shore(w: &nd_sim::World, coast: &Coast, drawn: &nd_procgen::drawn_ground::DrawnGround, lie: &HashMap<(i32, i32), u64>) -> ShoreLaid {
    let half = w.landscape.land_half();
    let ways = super::ground::Corridors::new(&w.roads, 1.0, half);
    let cleared = w.cleared_ground();
    let taken: Vec<(SVec2, SVec2, &[SVec2])> = taken_ground(w, &cleared).collect();
    let bins = super::ground::ZoneBins::new(&taken, half, 0.0);
    let clear = |p: SVec2| !ways.inside(p) && !bins.at(p).iter().any(|&i| nd_sim::zoning::point_in_polygon(p, taken[i as usize].2) || nd_sim::geom::distance_to_outline(p, taken[i as usize].2) < 1.5);
    let props = nd_procgen::terrain::shore_props::shore_props(coast, w.landscape.params.climate, w.config.seed, &clear, &|p| drawn.is_cut(p), &|p| drawn.height(w, p));
    let props: Vec<_> = props.into_iter().collect();
    let tiles = super::mesh_util::par_map(&props, 4, |(k, (g, _))| {
        let made = g.fingerprint();
        (*k, made, (lie.get(k) != Some(&made)).then(|| tile_meshes(g, *k)))
    });
    ShoreLaid { roads: w.roads.version, taken: shore_taken_key(w, coast), tiles }
}

/// Lay the shore's props again when the ground or what is built by the shore
/// changes; only the tiles that came out different are redrawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync_shore_props(
    mut commands: Commands,
    sim: Res<Sim>,
    mut land: ResMut<LandscapeRender>,
    mats: Res<Materials>,
    lighting: Res<super::Lighting>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last: Local<Option<(u64, u64, u64, bool)>>,
    mut laid: Local<Option<(u64, u64, u64, bool, u64)>>,
    mut props: ResMut<ShoreProps>,
) {
    let w = &sim.world;
    let off = lighting.nature == super::NatureDetail::Off;
    let key = (sim.generation, land.coast_version, w.cleared_ground_stamp(), off);
    if *last == Some(key) && !sim.full_rebuild {
        return;
    }
    let _t = crate::frame_stats::span("sync_shore_props");
    *last = Some(key);
    // [r44-ground] Those made with the ground, if they are this city's.
    let ready = land.bypass_change_detection().shore_ready.take();
    let coast = land.tiles.as_ref().map(|t| t.coast()).filter(|_| !w.landscape.is_flat() && !off);
    // Something was built or cleared somewhere: by the shore?
    let now = (sim.generation, land.coast_version, w.roads.version, off, coast.map_or(0, |c| shore_taken_key(w, c)));
    if *laid == Some(now) && !sim.full_rebuild {
        return;
    }
    *laid = Some(now);
    let drawn = &mut props.drawn;
    if sim.full_rebuild {
        drawn.drain().flat_map(|(_, d)| d.1).for_each(|e| commands.entity(e).despawn());
    }
    let tiles = match (coast, nd_procgen::drawn_ground::current(w)) {
        (Some(c), ground) => {
            let ready = ready.filter(|r| (r.roads, r.taken) == (now.2, now.4) && !sim.full_rebuild);
            ready.unwrap_or_else(|| lay_shore(w, c, &ground.unwrap_or_else(|| nd_procgen::drawn_ground::DrawnGround::new(w).into()), &drawn.iter().map(|(k, d)| (*k, d.0)).collect())).tiles
        }
        _ => Vec::new(),
    };
    let mut old = std::mem::take(drawn);
    for (k, made, parts) in tiles {
        let ents = match (parts, old.remove(&k)) {
            (None, was) => was.map_or_else(Vec::new, |w| w.1),
            (Some(parts), was) => {
                was.into_iter().flat_map(|w| w.1).for_each(|e| commands.entity(e).despawn());
                let at = tile_middle(k);
                let ents = super::cell_jobs::spawn_meshes(&mut commands, &mut meshes, &mats, parts, ShorePropTag);
                ents.iter().for_each(|e| {
                    commands.entity(*e).insert(Transform::from_translation(at));
                });
                ents
            }
        };
        drawn.insert(k, (made, ents));
    }
    old.into_values().flat_map(|d| d.1).for_each(|e| commands.entity(e).despawn());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The coast's WGSL is valid, on the water's side and the ground's.
    #[test]
    fn the_coast_shader_parses_and_validates() {
        let src = format!(
            "{}{SHORE_GROUND_SRC}
@fragment fn main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{
    let c = coast_at(p.xz);
    let up = coast_up(p.xz);
    let s = surf_at(-c.x - c.y, p.xz + up, 1.0, 3.0, 0.1);
    let g = shore_ground(vec3(0.5), p.xyz, vec3(0.0, 1.0, 0.0), vec3(0.0), 3.0);
    return vec4(g.rgb + g.bend, s.height + s.slope + s.white + s.lace + s.face + g.foam + g.film + g.wet + g.on + g.sunk);
}}",
            coast_wgsl(0)
        )
        .replace("#{MATERIAL_BIND_GROUP}", "2");
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
    }

    /// [r43-final] What is built inland does not lay the shore's props anew;
    /// what is built by the water does.
    #[test]
    fn only_building_by_the_shore_lays_its_props_again() {
        let (mut w, _, _) = nd_procgen::citygen::generate_world(nd_procgen::citygen::CityPreset::CoastalRiver, 2);
        let coast = nd_procgen::terrain::coast::Coast::of(&w);
        let from = |l: &nd_sim::Lot| coast.at(l.center).map_or(f32::MAX, |s| s.d);
        let inland = w.lots.iter().find(|(_, l)| (120.0..1e6).contains(&from(l))).map(|(id, _)| id).expect("a lot inland");
        let shore = w.lots.iter().find(|(_, l)| (0.0..30.0).contains(&from(l))).map(|(id, _)| id).expect("a lot by the water");
        let was = shore_taken_key(&w, &coast);
        w.lots.remove(inland);
        assert_eq!(shore_taken_key(&w, &coast), was, "a lot inland counted");
        w.lots.remove(shore);
        assert_ne!(shore_taken_key(&w, &coast), was, "a lot by the water did not count");
    }

    #[test]
    fn half_floats_come_back() {
        for v in [0.0f32, 1.0, -1.0, 0.36, 19.0, -161.0, 60.0, 0.001] {
            let b = f16_bits(v) as u32;
            let (s, e, m) = (b >> 15, (b >> 10) & 31, b & 1023);
            let back = if e == 0 { 0.0 } else { (1.0 + m as f32 / 1024.0) * 2.0f32.powi(e as i32 - 15) } * if s == 1 { -1.0 } else { 1.0 };
            assert!((back - v).abs() <= v.abs() * 0.001 + 1e-4, "{v} -> {back}");
        }
    }

    #[test]
    fn the_swell_grows_with_the_wind() {
        let h: Vec<f32> = [0.0, 0.3, 0.6, 1.0].iter().map(|w| swell_height(*w)).collect();
        assert!(h.windows(2).all(|w| w[1] > w[0]), "{h:?}");
        assert!(h[0] <= 0.6 && h[3] >= 2.0, "{h:?}");
    }
}

