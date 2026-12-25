//! [r17-cars] Car paint: one material for every vehicle body, near and far.
//!
//! The vehicle meshes (`nd_procgen::vehicles`) carry per vertex what each
//! part is (`uv.x`, `vehicles::kind`: paint, glass, tire, chrome, black
//! trim, alloy, rough, gloss black, cloth, leather, lamp cover, number
//! plate), the paint's finish (`uv.y`'s whole part: solid, gloss, metallic,
//! pearl, matte wrap, worn), how dirty it is there (`uv.y`'s fraction), a
//! position on the body (the second UV set) and, in the color's alpha, how
//! much of the daylight reaches the part. This extension of the standard
//! material reads them and sets the surface per fragment before the
//! standard lighting:
//!
//! - **paint**: a clear coat over the base on all but worn and matte cars,
//!   metallic flakes that glint close up, a pearl's hue that shifts toward
//!   the edges;
//! - **the street in it** ([r45-cars]): glossy parts look up what stands
//!   where they mirror (`street_ray`): the houses along the street in their
//!   own colors with their rows of windows, sunlit or in shade, the road
//!   low on the doors, and over the roofs the sky the rest of the city is
//!   lit by. The houses come from a map of the streets around the camera
//!   (`street_mirror`);
//! - **glass**: the closest models' windows and lamp covers are a mesh of
//!   their own in a second, see-through copy of the material (`mode.x`):
//!   reflections by the angle, tint, dust and rain beads; farther out glass
//!   is an opaque dark part of the body, and the clear panes grow opaque
//!   toward there (`mode.zw`);
//! - **dirt** low on the body: browner, rougher, the coat dulled;
//! - **rain**: a water film (glossier, darker on rough parts, the coat
//!   full) and beads on the upper surfaces, following the wet streets;
//! - **night**: the neon of the street reflected in the bodywork and the
//!   glass, as vertical sign strips around the horizon that slide over the
//!   car as it moves (`neon_env`), strongest at grazing angles;
//! - **plates**: each car's own number, written from its mesh tag.
//!
//! One material instance for every body keeps every variant's cars in one
//! batch. The swapper (`swap.rs`) gives stand-in views (heat, focus,
//! ghost) their own copies with the effects off (`look.z`).

use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};

use super::street_lit::{StreetLit, LIT_SRC};
use super::Lighting;
use crate::sim::Sim;

pub(crate) type CarPaintMaterial = ExtendedMaterial<StandardMaterial, CarPaint>;

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub(crate) struct CarPaintParams {
    /// x: night (0..1), y: wet (0..1), z: 1 for a stand-in (no effects),
    /// w: the neon reflections' strength.
    pub look: Vec4,
    pub neon_a: Vec4,
    pub neon_b: Vec4,
    pub neon_c: Vec4,
    /// [r45-cars] The street map's corner (x, z), the size of a cell (m) and
    /// cells per side (0: no map yet).
    pub street: Vec4,
    /// [r45-cars] x: 1 for the clear parts, y: the highest top on the street
    /// map, zw: the distances from the eye over which clear glass closes.
    pub mode: Vec4,
    /// [r45-polish] The street's light at night.
    pub lit: StreetLit,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct CarPaint {
    #[uniform(100)]
    pub params: CarPaintParams,
    /// [r45-cars] What stands around the camera (`street_mirror`), the
    /// walls of it, and the map of the street's light (`street_lit`).
    #[texture(101)]
    #[sampler(102)]
    pub street: Option<Handle<Image>>,
    #[texture(103, filterable = false)]
    pub walls: Option<Handle<Image>>,
    #[texture(104, dimension = "2d_array")]
    pub lit: Option<Handle<Image>>,
}

impl MaterialExtension for CarPaint {
    fn fragment_shader() -> ShaderRef {
        CAR_SHADER.into()
    }
}

const CAR_SHADER: Handle<Shader> = uuid_handle!("3c9e2f71-6b8a-4d05-a1e7-58c2d4f90b16");

const CAR_HEAD_SRC: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    mesh_view_bindings as bindings,
    mesh_view_bindings::{view, lights, light_probes, globals},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    lighting::F_AB,
    shadows,
    utils::interleaved_gradient_noise,
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif
// Whether a filter over time (TAA) melts the grain of one frame away.
#ifdef SHADOW_FILTER_METHOD_TEMPORAL
const MELTS: bool = true;
#else
const MELTS: bool = false;
#endif
"#;

/// The paint itself. Kept apart from the entry point so a test can
/// validate it with naga.
pub(crate) const CAR_FN_SRC: &str = r#"
struct CarPaintParams {
    look: vec4<f32>,
    neon_a: vec4<f32>,
    neon_b: vec4<f32>,
    neon_c: vec4<f32>,
    street: vec4<f32>,
    mode: vec4<f32>,
    lit: StreetLit,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> car: CarPaintParams;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var street_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var street_between: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var street_walls: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var street_lit: texture_2d_array<f32>;

const PI: f32 = 3.14159265;
const PAINT: u32 = 0u;
const GLASS: u32 = 1u;
const TIRE: u32 = 2u;
const CHROME: u32 = 3u;
const GLOSS_BLACK: u32 = 7u;
const LENS: u32 = 10u;
const PLATE: u32 = 11u;
const RUST: u32 = 12u;

fn c_hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

// Smooth noise, 0..1, one swing to a unit.
fn grain(p: vec2<f32>) -> f32 {
    let c = floor(p);
    let f = fract(p);
    let w = f * f * (vec2(3.0) - 2.0 * f);
    return mix(mix(c_hash(c), c_hash(c + vec2(1.0, 0.0)), w.x), mix(c_hash(c + vec2(0.0, 1.0)), c_hash(c + vec2(1.0, 1.0)), w.x), w.y);
}

struct CarSurf {
    base: vec3<f32>,
    rough: f32,
    metal: f32,
    refl: f32,
    coat: f32,
    coat_rough: f32,
}

// The surface of a part (`nd_procgen::vehicles::kind`), paint by its finish
// `fin`; `dirt` 0..1 here, `wet` 0..1 now.
fn car_surface(base: vec3<f32>, kind: u32, fin: u32, dirt: f32, wet: f32) -> CarSurf {
    var s: CarSurf;
    s.base = base;
    s.rough = 0.5;
    s.metal = 0.0;
    s.refl = 0.5;
    s.coat = 0.0;
    s.coat_rough = 0.1;
    switch kind {
        case 0u: {
            switch fin {
                case 0u: { s.rough = 0.46; s.coat = 0.6; s.coat_rough = 0.12; }
                case 1u: { s.rough = 0.38; s.coat = 1.0; s.coat_rough = 0.05; }
                case 2u: { s.rough = 0.36; s.metal = 0.5; s.coat = 1.0; s.coat_rough = 0.035; }
                case 3u: { s.rough = 0.32; s.metal = 0.28; s.coat = 1.0; s.coat_rough = 0.03; }
                case 4u: { s.rough = 0.62; s.metal = 0.06; }
                default: { s.rough = 0.72; s.coat = 0.12; s.coat_rough = 0.3; }
            }
        }
        // (The street and the sky in it are laid on apart; this is the glint
        // of the sun and the lamps, which would drown half the windshield.)
        case 1u: { s.rough = 0.035; s.refl = 0.13; }
        case 2u: { s.rough = 0.88; s.refl = 0.25; }
        case 3u: { s.rough = 0.1; s.metal = 1.0; }
        case 4u: { s.rough = 0.58; s.refl = 0.35; }
        case 5u: { s.rough = 0.28; s.metal = 0.85; }
        case 6u: { s.rough = 0.92; s.refl = 0.3; }
        case 8u: { s.rough = 0.95; s.refl = 0.2; }
        case 9u: { s.rough = 0.55; s.refl = 0.35; }
        case 10u: { s.rough = 0.05; s.refl = 0.16; }
        case 11u: { s.rough = 0.42; s.refl = 0.4; }
        default: { s.rough = 0.1; s.refl = 0.2; s.coat = 1.0; s.coat_rough = 0.04; }
    }
    // Road dirt: browner, rougher, the coat dulled (glass keeps a little).
    let d = select(dirt, dirt * 0.35, kind == GLASS || kind == LENS);
    s.base = mix(s.base, vec3(0.15, 0.135, 0.115) * 0.6 + s.base * 0.4, d * 0.6);
    s.rough = mix(s.rough, 0.9, d * 0.75);
    s.coat = s.coat * (1.0 - d * 0.8);
    // A film of water: glossier, rough parts darker, a full coat. The
    // cabin's cloth and leather stay dry.
    let film = wet * select(select(1.0, 0.55, kind == TIRE), 0.0, kind == 8u || kind == 9u);
    s.base = s.base * mix(1.0, 0.8, film * smoothstep(0.3, 0.8, s.rough));
    s.rough = mix(s.rough, s.rough * 0.35, film);
    s.coat = max(s.coat, film * 0.9);
    s.coat_rough = mix(s.coat_rough, 0.02, film);
    return s;
}

// How the dirt lies at `q` (meters over the body): in drifts a hand wide,
// and in runs down the sides. Around 1.
fn drifts(q: vec2<f32>) -> f32 {
    return 0.35 + 0.8 * grain(q * vec2(4.3, 5.1)) + 0.5 * grain(vec2(q.x * 26.0, q.y * 3.1 + 7.0));
}

// Bare spots at `q`: chips that stones and doors knock out, and hairline
// scratches. x how much of the paint is gone, y how light what shows is.
fn knocks(q: vec2<f32>, wear: f32) -> vec2<f32> {
    let c = q * 64.0;
    let cell = floor(c);
    var o = vec2(0.0);
    if c_hash(cell + 5.9) < wear * 0.035 {
        let m = fract(c) - vec2(0.5);
        let r = 0.12 + 0.3 * c_hash(cell + 1.1);
        let edge = length(m * vec2(1.0, 0.75 + 0.6 * c_hash(cell + 2.2))) + 0.10 * (grain(q * 420.0) - 0.5);
        o = vec2(1.0 - smoothstep(r - 0.05, r + 0.05, edge), c_hash(cell + 8.4));
    }
    // One scratch to a patch of 30 cm at most, any way it likes.
    let s = q * 3.3;
    let tile = floor(s);
    if c_hash(tile + 3.3) < wear * 0.55 {
        let a = 6.2831853 * c_hash(tile + 6.1);
        let way = vec2(cos(a), 0.35 * sin(a));
        let m = fract(s) - vec2(0.5) - 0.25 * (vec2(c_hash(tile + 0.7), c_hash(tile + 9.2)) - vec2(0.5));
        let l = dot(m, normalize(way));
        let off = dot(m, normalize(vec2(-way.y, way.x))) + 0.012 * sin(l * 9.0);
        let on = (1.0 - smoothstep(0.0022, 0.0050, abs(off))) * (1.0 - smoothstep(0.14, 0.34, abs(l))) * smoothstep(0.25, 0.45, grain(vec2(l * 40.0, tile.x)));
        o = mix(o, vec2(1.0, 0.7), on * 0.8);
    }
    return o;
}

// Water on the body at `q` (meters over it). Both give the slope of its
// surface (xy, by the drop's own size) and how much of the place it wets (z).
//
// Beads: one to a cell of a grid of `n` to a meter, `share` of the cells.
fn beads(q: vec2<f32>, n: f32, share: f32) -> vec3<f32> {
    let c = q * n;
    let cell = floor(c);
    if c_hash(cell + 2.3) > share {
        return vec3(0.0);
    }
    let r = 0.15 + 0.2 * c_hash(cell + 7.7);
    let m = fract(c) - vec2(0.5) - (vec2(c_hash(cell + 9.1), c_hash(cell + 4.7)) - vec2(0.5)) * (1.0 - 2.0 * r);
    let on = 1.0 - smoothstep(0.7, 1.0, length(m) / r);
    return vec3(m / r * on, on);
}

// What runs down a door or a window: thin threads, each with a drop at its
// lower end.
fn trickle(q: vec2<f32>) -> vec3<f32> {
    let column = floor(q.x * 24.0);
    let h = c_hash(vec2(column, 3.0));
    let run = q.y * 2.6 + h * 9.0;
    if c_hash(vec2(column, floor(run))) > 0.4 {
        return vec3(0.0);
    }
    let f = fract(run);
    let x = fract(q.x * 24.0) - 0.5 - 0.16 * sin(q.y * 31.0 + h * 40.0);
    let drop = 1.0 - smoothstep(0.03, 0.06, f);
    let w = mix(0.05, 0.10, drop);
    let on = (1.0 - smoothstep(0.55 * w, w, abs(x))) * smoothstep(0.0, 0.02, f) * (1.0 - smoothstep(0.6, 0.95, f));
    return vec3(x / w * on, -0.6 * drop * on, on);
}

// Where drops lie on a body at `p` (from its middle), on a side of it that
// faces `n`: the place in meters on the body as it is seen from above, from the
// side or from its end, whichever shows this side of it best, and the ways the
// two axes of that run in the world. (By the body's one drawing, `uv_b`, which
// is seen aslant, the drops on whatever stood along the look were smeared into
// slanted bars: the ribs of a garbage truck, the crease of a hood.)
struct Laid {
    at: vec2<f32>,
    u: vec3<f32>,
    v: vec3<f32>,
}
fn laid(p: vec3<f32>, n: vec3<f32>, body: mat3x3<f32>) -> Laid {
    let q = p * body;
    let a = abs(n * body);
    if a.y > max(a.x, a.z) {
        return Laid(q.xz, body[0], body[2]);
    }
    if a.z > a.x {
        return Laid(q.xy, body[0], body[1]);
    }
    return Laid(q.zy, body[2], body[1]);
}

// How far the panes of a vehicle have closed, its middle at `middle`: all of
// them at once, by how far off the nearest of it is (its middle is `beyond` cm
// farther than a car's would be: `close_cars::beyond`). They are closed where
// the near model, whose glass is dark, begins to show behind them.
fn closing(eye: vec3<f32>, middle: vec3<f32>, beyond: u32) -> f32 {
    return smoothstep(car.mode.z, car.mode.w, distance(eye, middle) - f32(beyond) * 0.01);
}

// How much of a neon street it is around `p`: 0 where no lit sign is near, 1
// among them (and as long as there is no map).
fn signs_near(p: vec3<f32>) -> f32 {
    if car.street.w < 1.0 {
        return 1.0;
    }
    return street_around(p, car.lit, street_lit, street_between, 0).w;
}

// The light of the street's neon in the road (often wet), as seen along `r`
// from `p`: soft streaks of three colors, sliding as the car moves, and
// their glow. Seen from the game's cameras (above the cars) a door mirrors
// mostly the road. (The signs themselves are on the walls: `signs`.)
fn neon_env(r: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let el = r.y;
    if el > 0.75 {
        return vec3(0.0);
    }
    let az = atan2(r.z, r.x);
    // (A whole number of places around, so none is cut at the seam.)
    let a = az * 44.0 / 6.2831853 + dot(p.xz, vec2(0.13, 0.10));
    let k = floor(a);
    let f = fract(a);
    let lit = step(0.52, c_hash(vec2(k, 17.0))) * (0.4 + 0.8 * c_hash(vec2(k, 23.0)));
    let wide = 0.3 + 0.35 * c_hash(vec2(k, 29.0));
    let strip = smoothstep(0.0, 0.33, f) * (1.0 - smoothstep(wide, wide + 0.33, f));
    let lo = -0.45 + 0.3 * c_hash(vec2(k + 5.0, 3.0));
    let v = smoothstep(lo - 0.18, lo + 0.10, el) * (1.0 - smoothstep(-0.06, 0.04, el));
    let pick = c_hash(vec2(k * 1.3, 11.0));
    var col = car.neon_c.rgb;
    if pick < 0.36 {
        col = car.neon_a.rgb;
    } else if pick < 0.7 {
        col = car.neon_b.rgb;
    }
    // The glow of all of it, strongest around the horizon and in the road.
    let glow = (car.neon_a.rgb + car.neon_b.rgb + car.neon_c.rgb) * ((1.0 - smoothstep(0.0, 0.6, abs(el + 0.1))) * 0.02);
    return col * (lit * strip * v * 0.6) + glow;
}

// ── the street in the paint ──

// A cell of the street map: the color of its wall or ground, and the height
// of its top. Off the map: nothing.
fn street_cell(x: vec2<f32>) -> vec4<f32> {
    let c = (x - car.street.xy) / car.street.z;
    if min(c.x, c.y) < 0.0 || max(c.x, c.y) >= car.street.w {
        return vec4(0.0, 0.0, 0.0, -1000.0);
    }
    return textureLoad(street_map, vec2<i32>(c), 0);
}

// The map at `x`. Where a filter over time follows, the jitter of the look
// melts its squares into each other; else they are run together here.
fn street_at(x: vec2<f32>) -> vec4<f32> {
    let c = (x - car.street.xy) / (car.street.z * car.street.w);
    if MELTS || min(c.x, c.y) < 0.0 || max(c.x, c.y) >= 1.0 {
        return street_cell(x);
    }
    return textureSampleLevel(street_map, street_between, c, 0.0);
}

// The wall of the house in the cell at `x`: which way it faces, as long as it
// is wide (xy), how far along that way it stands (z), and where it begins, to
// the right as one faces it (w). All zero: none stands there.
fn street_wall(x: vec2<f32>) -> vec4<f32> {
    let c = (x - car.street.xy) / car.street.z;
    if min(c.x, c.y) < 0.0 || max(c.x, c.y) >= car.street.w {
        return vec4(0.0);
    }
    return textureLoad(street_walls, vec2<i32>(c), 0);
}

// The color of a wall as high as `y`, half a cell inside it at `x`: that of
// the house's cells around there, run together. (One cell's alone would be a
// grain over the wall as the look wanders from one to the next.)
fn wall_color(x: vec2<f32>, y: f32, plain: vec3<f32>) -> vec3<f32> {
    let q = (x - car.street.xy) / car.street.z - vec2(0.5);
    let f = fract(q);
    var sum = vec4(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2(f32(k % 2), f32(k / 2));
        let c = street_cell(car.street.xy + (floor(q) + o + 0.5) * car.street.z);
        let part = mix(vec2(1.0) - f, f, o);
        sum += vec4(c.rgb, 1.0) * (part.x * part.y * step(y, c.a));
    }
    return select(plain, sum.rgb / max(sum.a, 1e-4), sum.a > 0.01);
}

// A cell, and those beside it.
const BESIDE = array<vec2<f32>, 5>(vec2(0.0), vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0));

struct Met {
    color: vec3<f32>,
    // 1 where the ray met something, less as that is far off.
    hit: f32,
    at: vec3<f32>,
    // The height of the top of what it met.
    top: f32,
    normal: vec3<f32>,
    dist: f32,
    // On a house's wall: how far along it, from its left end as one faces it,
    // and a number of the wall's own. -1: no wall.
    along: f32,
    wall: f32,
}

// What the ray from `p` along `r` meets first in the street: growing steps
// over the map's heights, then the crossing narrowed down, and on a house the
// wall itself.
// `jitter` (each -0.5..0.5, another every frame) moves the look by up to half
// a cell, so the map's squares melt into each other.
fn street_ray(place: vec3<f32>, r: vec3<f32>, jitter: vec2<f32>) -> Met {
    var m: Met;
    m.normal = vec3(0.0, 1.0, 0.0);
    m.wall = -1.0;
    if car.street.w < 1.0 {
        return m;
    }
    let p = place + vec3(jitter.x, 0.0, jitter.y) * car.street.z;
    let ahead = normalize(r.xz + vec2(1e-4)) * car.street.z;
    var t = 1.1 + 0.4 * jitter.x;
    var before = 0.0;
    for (var i = 0; i < 18; i++) {
        let q = p + r * t;
        if r.y > 0.0 && q.y > car.mode.y {
            break;
        }
        if street_at(q.xz).a > q.y {
            var lo = before;
            var hi = t;
            for (var k = 0; k < select(7, 4, MELTS); k++) {
                let mid = 0.5 * (lo + hi);
                let qm = p + r * mid;
                if street_at(qm.xz).a > qm.y {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            var x = p.xz + r.xz * hi;
            m.at = place + r * hi;
            var c = street_at(x);
            if !MELTS {
                // (Run together, the ground climbs to a roof over a square:
                // what stands there is found a step further in.)
                let d = street_cell(x + ahead * 0.8);
                if d.a > m.at.y + 0.5 {
                    c = d;
                    x += ahead * 0.8;
                }
            }
            m.color = c.rgb;
            m.top = c.a;
            m.dist = hi;
            m.hit = 1.0 - smoothstep(85.0, 125.0, hi);
            if c.a - m.at.y > 0.5 {
                // The wall there, exactly where it is built, or the squares it
                // is found by would show in it: of those that stand in this
                // cell and beside it the first the ray meets. (If it passes
                // the ends of all of them, the corner between: plain wall.)
                var best = 1e9;
                for (var k = 0; k < 5; k++) {
                    let w = street_wall(x + BESIDE[k] * car.street.z);
                    let wide = length(w.xy);
                    let n = w.xy / max(wide, 1e-4);
                    let toward = dot(n, r.xz);
                    let to = (w.z - dot(n, place.xz)) / min(toward, -1e-4);
                    if toward > -0.01 || to < hi - 2.2 * car.street.z || abs(dot(n, x) - w.z) > 2.5 * car.street.z {
                        continue;
                    }
                    let along = dot(place.xz + r.xz * to, vec2(n.y, -n.x)) - w.w;
                    let past = max(max(-along, along - wide) - 0.02, 0.0);
                    if to + 1e3 * past < best {
                        best = to + 1e3 * past;
                        let on = past == 0.0;
                        m.at = place + r * select(hi, to, on);
                        m.dist = select(hi, to, on);
                        m.normal = vec3(n.x, 0.0, n.y);
                        m.along = along;
                        m.wall = select(-1.0, floor(97.0 * c_hash(floor(n * w.z + vec2(n.y, -n.x) * w.w + 0.37))), on);
                    }
                }
                if m.wall >= 0.0 {
                    m.color = wall_color(m.at.xz - m.normal.xz * 0.5 * car.street.z, m.at.y, c.rgb);
                }
            } else {
                // On the ground: where the ray comes down on it, and not a
                // hand's breadth under it, in the ground's own shadow.
                if r.y < -0.01 {
                    m.at = place + r * clamp((c.a - p.y) / r.y, lo, hi);
                }
                m.at.y = c.a;
            }
            return m;
        }
        before = t;
        t = t * 1.26 + 0.5;
    }
    return m;
}

// Whether what was met has windows: a wall, and not a fence, a box or a shed.
fn has_windows(m: Met, ground: f32) -> bool {
    return m.wall >= 0.0 && m.top > ground + 2.8;
}

struct Facade {
    albedo: vec3<f32>,
    // How much of it is window glass, and the light from lit rooms.
    glass: f32,
    glow: vec3<f32>,
}

// The wall met at `m`: its own color with rows of windows, a darker, more
// glazed ground floor, some of the rooms lit after dark. Far off, where the
// rows would be finer than the mirror shows, their average.
fn facade(m: Met, ground: f32, rough: f32, night: f32) -> Facade {
    var f: Facade;
    let up = (m.at.y - ground) / 3.3;
    let cell = floor(vec2(m.along / 2.7, up)) + vec2(m.wall, 0.0);
    let q = fract(vec2(m.along / 2.7, up));
    let e = clamp(0.02 + m.dist * 0.004 + rough * 0.5, 0.02, 0.3);
    let shop = 1.0 - step(1.0, up);
    let lo = mix(vec2(0.2, 0.3), vec2(0.06, 0.1), shop);
    let hi = mix(vec2(0.8, 0.8), vec2(0.94, 0.84), shop);
    let w = smoothstep(lo - e, lo + e, q) * (1.0 - smoothstep(hi - e, hi + e, q));
    let sharp = 1.0 - smoothstep(0.15, 0.6, rough + m.dist * 0.003);
    f.glass = mix(0.34, w.x * w.y, sharp);
    f.albedo = mix(m.color, vec3(0.03, 0.035, 0.04), f.glass);
    let lit = step(mix(0.62, 0.35, shop), c_hash(cell + vec2(3.0, 41.0)));
    let warm = mix(vec3(1.0, 0.72, 0.42), vec3(0.8, 0.9, 1.0), step(0.7, c_hash(cell + vec2(7.0, 5.0))));
    f.glow = warm * (mix(0.4, lit, sharp) * f.glass * night * (0.5 + shop));
    return f;
}

// A line of made-up letters: `u` letters along, `v` up its height (0..1).
fn letters(u: f32, v: f32, id: f32) -> f32 {
    let place = floor(u);
    let g = u32(c_hash(vec2(place, id)) * 32.99);
    let at = vec2((u - place - 0.14) / 0.72 * 5.0, (1.0 - v) * 7.0) - vec2(0.5);
    let c = vec2<i32>(floor(at));
    let w = smoothstep(vec2(0.0), vec2(1.0), fract(at));
    return mix(mix(glyph_dot(g, c), glyph_dot(g, c + vec2(1, 0)), w.x), mix(glyph_dot(g, c + vec2(0, 1)), glyph_dot(g, c + vec2(1, 1)), w.x), w.y);
}

fn sign_color(h: f32) -> vec3<f32> {
    if h < 0.34 {
        return car.neon_a.rgb;
    }
    return select(car.neon_c.rgb, car.neon_b.rgb, h < 0.67);
}

// One lit sign, `at` meters from its middle, `half` its half size: letters
// of `tall` meters along its longer side in a thin frame, and its glow on
// the wall. Far off, where the letters would be finer than the mirror
// shows, their average (`fine` 0).
fn one_sign(at: vec2<f32>, half: vec2<f32>, tall: f32, id: f32, fine: f32) -> f32 {
    let q = abs(at) - half;
    let out = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
    let inside = 1.0 - smoothstep(-0.03, 0.03, out);
    let frame = 1.0 - smoothstep(0.025, 0.06, abs(out + 0.07));
    var ink = 0.0;
    if half.x > half.y {
        let v = at.y / tall + 0.5;
        ink = letters((at.x + half.x) / (0.82 * tall), v, id) * step(0.0, v) * step(v, 1.0);
    } else {
        // Down a blade: one letter to a line.
        let line = (half.y - at.y) / (1.16 * tall);
        let v = (1.0 - fract(line)) * 1.16 - 0.08;
        ink = letters(at.x / (0.82 * tall) + 0.5, v, id + floor(line) * 3.0) * step(0.0, v) * step(v, 1.0) * step(abs(at.x), 0.41 * tall);
    }
    return mix(0.36, max(ink, frame * 0.8), fine) * inside + 0.07 * exp(-1.6 * max(out, 0.0));
}

// The signs on the wall met at `m`: a strip over the shops, and blades down
// the floors over it.
fn signs(m: Met, ground: f32, rough: f32) -> vec3<f32> {
    let y = m.at.y - ground;
    let fine = 1.0 - smoothstep(0.12, 0.34, rough + m.dist * 0.006);
    var light = vec3(0.0);
    if y < 5.6 {
        let bay = floor(m.along / 7.0);
        let id = bay + m.wall;
        let h = c_hash(vec2(id, 61.0));
        if h > 0.42 {
            let half = vec2(1.3 + 1.5 * c_hash(vec2(id, 67.0)), 0.40);
            light += sign_color(c_hash(vec2(id, 71.0))) * (one_sign(vec2(m.along - (bay + 0.5) * 7.0, y - 3.75), half, 0.52, id + 7.0, fine) * (0.5 + h));
        }
    }
    let part = floor(m.along / 9.5);
    let k = part + m.wall;
    let h = c_hash(vec2(k, 83.0));
    if h > 0.5 {
        let half = vec2(0.46, 1.5 + 1.9 * c_hash(vec2(k, 89.0)));
        let x = m.along - (part + 0.25 + 0.5 * c_hash(vec2(k, 97.0))) * 9.5;
        light += sign_color(c_hash(vec2(k, 101.0))) * (one_sign(vec2(x, y - 5.2 - half.y), half, 0.66, k + 31.0, fine) * (0.4 + h));
    }
    return light;
}

// ── license plates ──

const GLYPHS = array<vec2<u32>, 33>(vec2(588826158u, 14u), vec2(138547588u, 14u), vec2(545457710u, 31u), vec2(35062846u, 30u), vec2(100214978u, 2u), vec2(571537951u, 14u), vec2(589251086u, 14u), vec2(276957247u, 8u), vec2(588727854u, 14u), vec2(35112494u, 14u), vec2(589284910u, 17u), vec2(589252158u, 30u), vec2(587743790u, 14u), vec2(588826174u, 30u), vec2(554648095u, 31u), vec2(554648095u, 16u), vec2(589021742u, 14u), vec2(589284913u, 17u), vec2(606144583u, 12u), vec2(625758801u, 17u), vec2(554189328u, 31u), vec2(588961649u, 17u), vec2(588896049u, 17u), vec2(554649150u, 16u), vec2(625952318u, 17u), vec2(35078671u, 30u), vec2(138547359u, 4u), vec2(588826161u, 14u), vec2(353945137u, 4u), vec2(928695857u, 17u), vec2(581052977u, 17u), vec2(138553905u, 4u), vec2(545392703u, 31u));

fn glyph_dot(g: u32, c: vec2<i32>) -> f32 {
    if c.x < 0 || c.x > 4 || c.y < 0 || c.y > 6 {
        return 0.0;
    }
    var font = GLYPHS;
    let bits = font[g];
    let row = select((bits.x >> (5u * u32(min(c.y, 5)))) & 31u, bits.y, c.y == 6);
    return f32((row >> u32(4 - c.x)) & 1u);
}

// The plate's color at (`u`, `v`) (0..1 across and up) for the number `id`:
// three letters and four digits, rounded off between the font's dots.
fn plate(u: f32, v: f32, style: f32, id: u32) -> vec3<f32> {
    var ground = vec3(0.72, 0.73, 0.70);
    var ink = vec3(0.02, 0.03, 0.09);
    var band = vec3(0.02, 0.07, 0.30);
    if style > 1.5 {
        ground = vec3(0.70, 0.46, 0.03);
        ink = vec3(0.015);
        band = vec3(0.015);
    } else if style > 0.5 {
        band = vec3(0.36, 0.03, 0.03);
    }
    let edge = min(min(u, 1.0 - u) * 4.0, min(v, 1.0 - v));
    var col = mix(ink, ground, smoothstep(0.015, 0.045, edge));
    if v > 0.83 && edge > 0.045 {
        return band;
    }
    // Seven places with a gap after the third.
    let x = (u - 0.055) / 0.89 * 7.6;
    let place = select(floor(x), floor(x - 0.6), x > 3.3);
    if x < 0.0 || place < 0.0 || place > 6.0 || (x > 3.0 && x < 3.6) {
        return col;
    }
    let k = u32(place);
    var g = 0u;
    if k < 3u {
        var n = id;
        for (var i = 0u; i < k; i++) {
            n = n / 23u;
        }
        g = 10u + n % 23u;
    } else {
        var n = id / 12167u;
        for (var i = 3u; i < k; i++) {
            n = n / 10u;
        }
        g = n % 10u;
    }
    let f = fract(select(x, x - 0.6, x > 3.3));
    let at = vec2((f - 0.12) / 0.76 * 5.0, (0.78 - v) / 0.68 * 7.0) - vec2(0.5);
    let c = vec2<i32>(floor(at));
    let w = fract(at);
    let ink_here = mix(mix(glyph_dot(g, c), glyph_dot(g, c + vec2(1, 0)), w.x), mix(glyph_dot(g, c + vec2(0, 1)), glyph_dot(g, c + vec2(1, 1)), w.x), w.y);
    return mix(col, ink, smoothstep(0.36, 0.56, ink_here));
}
"#;

const CAR_ENV_SRC: &str = r#"
// The sky over the city along `r`, blurred by `rough` (the camera's
// environment map; nothing stands in front of it here).
fn sky(r: vec3<f32>, rough: f32) -> vec3<f32> {
#ifdef ENVIRONMENT_MAP
    let level = rough * f32(light_probes.smallest_specular_mip_level_for_view);
    let d = vec3(r.xy, -r.z);
#ifdef MULTIPLE_LIGHT_PROBES_IN_ARRAY
    if light_probes.view_cubemap_index >= 0 {
        return textureSampleLevel(bindings::specular_environment_maps[light_probes.view_cubemap_index], bindings::environment_map_sampler, d, level).rgb * light_probes.intensity_for_view;
    }
#else
    if light_probes.view_cubemap_index >= 0 {
        return textureSampleLevel(bindings::specular_environment_map, bindings::environment_map_sampler, d, level).rgb * light_probes.intensity_for_view;
    }
#endif
#endif
    return vec3(0.0);
}

// Whether the sun reaches the ground at `at`, from the shadow map (the car's
// own shadow is in it, and the trees'): x, and whether the map knows: y.
// (Looked up a foot over the ground: the street map does not know its height
// any better, and just under it begins the ground's own shadow.)
fn sun_on_ground(at: vec3<f32>) -> vec2<f32> {
    let light = &lights.directional_lights[0];
    if ((*light).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u {
        return vec2(0.0);
    }
    let m = view.view_from_world;
    let c = shadows::get_cascade_index(0u, dot(vec4(m[0].z, m[1].z, m[2].z, m[3].z), vec4(at, 1.0)));
    if c >= (*light).num_cascades {
        return vec2(0.0);
    }
    let q = shadows::world_to_directional_light_local(0u, c, vec4(at + vec3(0.0, 0.35, 0.0) + (*light).direction_to_light * 0.04, 1.0));
    if q.w == 0.0 {
        return vec2(0.0);
    }
#ifdef NO_ARRAY_TEXTURES_SUPPORT
    return vec2(0.0);
#else
    let layer = i32((*light).depth_texture_base_index + c);
    return vec2(textureSampleCompareLevel(bindings::directional_shadow_textures, bindings::directional_shadow_textures_comparison_sampler, q.xy, layer, q.z), 1.0);
#endif
}

// The daylight on a wall or the ground met by a mirrored ray: the sun where
// nothing stands in its way, and the sky.
fn daylight(at: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var light = sky(normalize(n + vec3(0.0, 0.6, 0.0)), 1.0) * 0.55;
    if lights.n_directional_lights > 0u {
        let l = lights.directional_lights[0].direction_to_light;
        var sun = max(dot(n, l), 0.0);
        var known = vec2(0.0);
        if sun > 0.0 && n.y > 0.5 {
            known = sun_on_ground(at);
        }
        if known.y > 0.5 {
            sun *= known.x;
        } else if sun > 0.0 {
            let from_wall = at + n * 0.9 + vec3(0.0, 0.3, 0.0);
            var t = 2.5;
            for (var i = 0; i < 6; i++) {
                let q = from_wall + l * t;
                if street_cell(q.xz).a > q.y {
                    sun = 0.0;
                    break;
                }
                t = t * 1.8 + 1.0;
            }
        }
        light += lights.directional_lights[0].color.rgb * sun / PI;
    }
    return light;
}

// What the street sends along `r` to `p`: the light, and how much of the sky
// behind it that hides.
fn street_light(p: vec3<f32>, r: vec3<f32>, rough: f32, night: f32, jitter: vec2<f32>) -> vec4<f32> {
    let m = street_ray(p, r, jitter);
    if m.hit <= 0.0 {
        return vec4(0.0);
    }
    var seen = daylight(m.at, m.normal);
    // (The street, not a roof the car stands under.)
    let ground = min(street_cell(p.xz).a, p.y);
    if car.lit.lamp.w > 0.0 {
        // After dark the street's own light is on it, as it is on the walls
        // themselves (`weathering::street_on_wall`).
        let h = max(m.at.y - ground, 0.0);
        let up = select(0.84 * exp(-h / 15.0) + 0.16 * exp(-h / 90.0), 0.4, m.normal.y > 0.5);
        seen += car.lit.lamp.rgb * (up * street_around(m.at, car.lit, street_lit, street_between, 0).x / max(view.exposure, 1e-9));
    }
    if has_windows(m, ground) {
        let f = facade(m, ground, rough, car.look.x);
        seen *= f.albedo;
        // Window glass mirrors the sky over the street.
        seen += sky(normalize(vec3(-r.x, abs(r.y) + 0.25, -r.z)), 0.3) * f.glass * 0.16;
        seen += f.glow * 0.35 / max(view.exposure, 1e-9);
        if night > 0.01 {
            seen += signs(m, ground, rough) * (signs_near(m.at) * night / max(view.exposure, 1e-9));
        }
    } else {
        seen *= m.color;
    }
    return vec4(seen * m.hit, m.hit);
}

// What the street sends to `p` from `away` m off the eye. Where TAA follows,
// each look goes off by up to half a map square, on a walk (the R2 sequence)
// that fills the square evenly. Its two parts must step on by amounts of their
// own: in step with each other they keep a pixel to one line for good, and a
// net stays over the picture. TAA takes in only what the pixels around show at
// the moment, so close by one look a frame is not enough.
fn street_seen(p: vec3<f32>, r: vec3<f32>, rough: f32, night: f32, pixel: vec2<f32>, away: f32) -> vec4<f32> {
    if !MELTS {
        return street_light(p, r, rough, night, vec2(0.0));
    }
    let looks = select(select(1u, 2u, away < 20.0), 4u, away < 9.0);
    let start = vec2(interleaved_gradient_noise(pixel, 0u), interleaved_gradient_noise(pixel.yx + 17.3, 0u));
    var seen = vec4(0.0);
    for (var k = 0u; k < looks; k++) {
        let step = f32((globals.frame_count * looks + k) % 1024u);
        seen += street_light(p, r, rough, night, fract(start + vec2(0.7548777, 0.5698403) * step) - vec2(0.5));
    }
    return seen / f32(looks);
}

// What a glossy part mirrors along `r`: `sharp` in a clear coat or glass,
// `soft` in the paint under it.
struct Mirrored {
    sharp: vec3<f32>,
    soft: vec3<f32>,
}

fn mirrored(p: vec3<f32>, r: vec3<f32>, sharp_rough: f32, soft_rough: f32, detail: f32, night: f32, pixel: vec2<f32>, away: f32) -> Mirrored {
    var o: Mirrored;
    o.sharp = sky(r, sharp_rough);
    o.soft = sky(r, soft_rough);
    if detail <= 0.0 {
        return o;
    }
    let seen = street_seen(p, r, sharp_rough, night, pixel, away) * detail;
    o.sharp = o.sharp * (1.0 - seen.a) + seen.rgb;
    o.soft = o.soft * (1.0 - 0.85 * seen.a) + 0.85 * seen.rgb;
    return o;
}
"#;

const CAR_MAIN_SRC: &str = r#"
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    // With a normal prepass the standard input reads its normal back from
    // there, too coarse for a mirror, and leaves the coat's at zero.
    pbr_input.clearcoat_N = normalize(in.world_normal);
#ifdef VERTEX_UVS_B
    // How far the body's own drawing (`uv_b`, meters) goes on in a pixel.
    let q_x = dpdx(in.uv_b);
    let q_y = dpdy(in.uv_b);
#endif
    // The body as it stands: the ways it has ahead, up and to its right, and
    // its middle.
    let stands = mesh_functions::get_world_from_local(in.instance_index);
    var add = vec3(0.0);
    var alpha = pbr_input.material.base_color.a;
    let unlit = (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u;
    var clear_part = false;
#ifdef VERTEX_UVS_A
    if car.look.z < 0.5 && !unlit {
        var kind = u32(in.uv.x + 0.5);
        let fin = u32(floor(in.uv.y + 0.001));
        var dirt = clamp(in.uv.y - f32(fin), 0.0, 0.95);
        clear_part = car.mode.x > 0.5;
        var base = pbr_input.material.base_color.rgb;
        // How much light reaches it, or how much a clear part holds back.
        var reach = 1.0;
#ifdef VERTEX_COLORS
        reach = in.color.a;
        if kind == PLATE {
            base = plate(in.color.r, in.color.g, in.color.b, mesh_functions::get_tag(in.instance_index));
        }
#endif
        // Closed panes: as dark as the cabin that shows through a clear one.
        if kind == GLASS && !clear_part {
            base = vec3(0.018, 0.020, 0.022);
        }
        let away = distance(in.world_position.xyz, view.world_position.xyz);
        // ── years on the road ──
        var bare = 0.0;
        var eaten = 0.0;
#ifdef VERTEX_UVS_B
        let worn = smoothstep(0.10, 0.60, dirt + select(0.0, 0.12, fin == 5u));
        let fine = 1.0 - smoothstep(9.0, 16.0, away);
        dirt = clamp(dirt * mix(1.0, drifts(in.uv_b), 1.0 - smoothstep(22.0, 34.0, away)), 0.0, 0.95);
        if kind == PAINT && fine > 0.0 && worn > 0.0 {
            let k = knocks(in.uv_b, worn);
            bare = k.x * fine;
            base = mix(base, mix(vec3(0.085, 0.05, 0.035), vec3(0.36, 0.35, 0.33), k.y), bare);
        }
        if kind == RUST {
            // The light says how deep in the patch this is: eaten out from
            // there, blistered around it.
            let q = in.uv_b;
            let n = 0.55 * grain(q * 34.0) + 0.3 * grain(q * 95.0) + 0.15 * grain(q * 260.0);
            let depth = reach + (n - 0.5) * 1.15;
            eaten = smoothstep(0.50, 0.58, depth);
            let red = mix(vec3(0.075, 0.032, 0.018), vec3(0.27, 0.105, 0.035), smoothstep(0.25, 0.75, grain(q * 61.0 + 3.0)));
            base = mix(base * mix(1.0, 0.72, smoothstep(0.36, 0.50, depth)), red, eaten);
            reach = 1.0;
            kind = PAINT;
        }
#endif
        // Rain wets the outside, not the cabin or the wheel wells.
        let wet = car.look.y * select(smoothstep(0.5, 0.8, reach), 1.0, clear_part);
        var s = car_surface(base, kind, fin, dirt, wet);
        let gone = max(bare, eaten);
        if gone > 0.0 {
            s.rough = mix(s.rough, mix(0.92, 0.45, wet), gone);
            s.metal = s.metal * (1.0 - gone);
            s.coat = s.coat * (1.0 - gone * (1.0 - 0.7 * wet));
        }
        let v = pbr_input.V;
        let world = in.world_position.xyz;
        let ndv = clamp(dot(pbr_input.N, v), 0.0, 1.0);
        if kind == PAINT && fin == 3u {
            // Pearl: the hue turns towards the edges.
            let edge = pow(1.0 - ndv, 2.0);
            s.base = mix(s.base, s.base.gbr * 0.55 + s.base * 0.45 + vec3(0.03), edge * 0.65);
        }
        var bead = 0.0;
#ifdef VERTEX_UVS_B
        var close = 1.0 - smoothstep(1.5, 6.0, away);
        if !MELTS {
            // Flakes finer than a pixel would be noise.
            close *= 1.0 - smoothstep(0.7, 1.6, 900.0 * max(length(q_x), length(q_y)));
        }
        if kind == PAINT && (fin == 2u || fin == 3u) && close > 0.0 {
            // Metallic flakes under the coat: some cells tilt their normal a
            // little and catch the light.
            let cell = floor(in.uv_b * 900.0);
            let j = vec3(c_hash(cell + 1.7), c_hash(cell + 3.1), c_hash(cell + 5.3)) - vec3(0.5);
            pbr_input.N = normalize(pbr_input.N + j * 0.2 * close * step(0.55, c_hash(cell)));
        }
        let drops = wet * (1.0 - smoothstep(3.0, 10.0, away));
        if drops > 0.05 && kind != TIRE {
            // Rain: beads on what lies flat, fewer and with threads running
            // down between them on what stands.
            let flat = smoothstep(0.3, 0.7, abs(pbr_input.clearcoat_N.y));
            let on = laid(world - stands[3].xyz, pbr_input.clearcoat_N, mat3x3<f32>(stands[0].xyz, stands[1].xyz, stands[2].xyz));
            var w = beads(on.at, 90.0, mix(0.22, 0.55, flat));
            let big = beads(on.at + vec2(3.7, 1.9), 34.0, mix(0.04, 0.12, flat));
            w = mix(w, big, big.z);
            let run = trickle(on.at);
            w = mix(w, run, run.z * (1.0 - flat));
            bead = w.z * drops;
            s.base = s.base * (1.0 - bead * 0.12);
            s.rough = mix(s.rough, 0.05, bead);
            s.coat = max(s.coat, bead);
            s.coat_rough = mix(s.coat_rough, 0.02, bead);
            let bump = (on.u * w.x + on.v * w.y) * drops;
            pbr_input.N = normalize(pbr_input.N + bump);
            pbr_input.clearcoat_N = normalize(pbr_input.clearcoat_N + bump);
        }
#endif
        pbr_input.material.metallic = s.metal;
        pbr_input.material.reflectance = vec3(s.refl);
        // (The lights' own shine: under a rain sky the sun is a bright patch
        // of cloud, not a spot. The mirror image below keeps its sharpness.)
        let veil = car.look.y * (1.0 - car.look.x);
        pbr_input.material.perceptual_roughness = max(s.rough, 0.42 * veil);
        // (A black pillar stands flat beside the glass: as wide a glint as the
        // paint's would turn all of it white.)
        pbr_input.material.clearcoat = s.coat * select(1.0, 0.12, kind == GLOSS_BLACK);
        pbr_input.material.clearcoat_perceptual_roughness = max(s.coat_rough, 0.42 * veil);
        // ── what it mirrors ──
        let glossy = kind == PAINT || kind == GLASS || kind == CHROME || kind == GLOSS_BLACK || kind == LENS;
        let night = car.look.x * car.look.w;
        if glossy {
            let n = pbr_input.clearcoat_N;
            let cv = clamp(dot(n, v), 0.0, 1.0);
            var r = reflect(-v, n);
            let detail = 1.0 - smoothstep(55.0, 75.0, away);
            let grazing = pow(1.0 - cv, 5.0);
            let glass = kind == GLASS || kind == LENS;
            let env = mirrored(world, r, select(s.coat_rough, s.rough, glass || kind == CHROME), s.rough, detail, night, in.position.xy, away);
            // The neon of the street after dark. (Something flat shows the
            // streaks in the road as they are, so on a dry road there is
            // little of them: a pane, the glass of a mirror.)
            var neon = vec3(0.0);
            if night > 0.01 {
                neon = neon_env(r, world) * (night * signs_near(world));
            }
            let on_flat = mix(0.25, 1.0, car.look.y);
            if glass {
                // Both faces of the pane.
                let f = min(0.15 + 0.85 * grazing, 1.0);
                add = env.sharp * f * view.exposure + neon * f * select(on_flat, 0.35, kind == LENS);
                if clear_part {
                    let closed = select(0.0, closing(view.world_position.xyz, stands[3].xyz, mesh_functions::get_tag(in.instance_index)), kind == GLASS);
                    var hold = mix(reach, 1.0, closed);
                    // Dust, thicker low down and in the corners the wipers miss.
                    let dust = select(0.0, dirt * 0.30, kind == GLASS);
                    s.base = mix(base * hold, vec3(0.30, 0.27, 0.23), dust);
                    hold = 1.0 - (1.0 - hold) * (1.0 - dust) * (1.0 - bead * 0.15);
                    alpha = 1.0 - (1.0 - hold) * (1.0 - f);
                    reach = 1.0;
                }
            } else {
                // As the standard lighting lays a coat over its base
                // (`environment_map_light_clearcoat`).
                // (A little more than a real coat gives back head on, 0.04:
                // the pictures are exposed for the street, not for the car.)
                let fc = (0.065 + 0.935 * grazing) * s.coat;
                let ab = F_AB(s.rough, ndv);
                let f0 = mix(vec3(0.16 * s.refl * s.refl), s.base, s.metal);
                let gloss = max(s.coat * (1.0 - s.coat_rough * 4.0), (1.0 - s.rough) * 0.5);
                add = (env.soft * (f0 * ab.x + ab.y) * (1.0 - fc) * (1.0 - fc) + env.sharp * fc) * view.exposure;
                add += neon * select((0.04 + 0.96 * grazing) * gloss, on_flat, kind == CHROME);
            }
            add *= reach;
            // (Said above, so the standard sky reflection is not added again.)
            pbr_input.specular_occlusion = 0.0;
        } else {
            pbr_input.specular_occlusion *= reach;
        }
        pbr_input.diffuse_occlusion *= reach;
        pbr_input.material.base_color = vec4(s.base, 1.0);
        if !clear_part {
            alpha = 1.0;
            // The street's light on it after dark, as on whoever stands by.
            add += s.base * (1.0 - s.metal) * pbr_input.diffuse_occlusion * street_on_body(world, pbr_input.N, car.lit, street_lit, street_between);
        }
    }
#endif
    var out: FragmentOutput;
    if unlit {
        out.color = pbr_input.material.base_color;
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
        return out;
    }
    out.color = apply_pbr_lighting(pbr_input);
    out.color = vec4(out.color.rgb + add, alpha);
    if clear_part {
        // The fog in front belongs to what is seen through the pane as far
        // as it lets it through.
        let fogged = main_pass_post_lighting_processing(pbr_input, out.color);
        let fog = main_pass_post_lighting_processing(pbr_input, vec4(0.0, 0.0, 0.0, alpha));
        out.color = vec4(max(fogged.rgb - fog.rgb * (1.0 - alpha), vec3(0.0)), alpha);
    } else {
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    }
    return out;
}
"#;

pub(crate) fn add_shader(mut shaders: ResMut<Assets<Shader>>) {
    let main = format!("{CAR_HEAD_SRC}{LIT_SRC}{CAR_FN_SRC}{CAR_ENV_SRC}{CAR_MAIN_SRC}");
    let _ = shaders.insert(CAR_SHADER.id(), Shader::from_wgsl(main, "nd_app/car_paint.wgsl"));
}

/// The base every car's paint starts from: white (the vertex colors are
/// the paint), a clear coat so the shader's coat is compiled in.
pub(crate) fn base_paint() -> StandardMaterial {
    StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.4, metallic: 0.0, reflectance: 0.5, clearcoat: 1.0, clearcoat_perceptual_roughness: 0.05, ..default() }
}

/// The street's three neon colors (linear) for the reflections.
fn neons(pal: &nd_procgen::Palette) -> [Vec4; 3] {
    let at = |i: usize| -> Vec4 {
        let c = pal.vehicle_neon.get(i % pal.vehicle_neon.len().max(1)).copied().unwrap_or([1.0, 0.3, 1.0]);
        // The palette's neon is HDR and as bright as the sign itself; most
        // signs stand some way off down the street.
        Vec4::new(c[0] * 0.5, c[1] * 0.5, c[2] * 0.5, 1.0)
    };
    [at(0), at(1), at(3)]
}

/// The shared paint, and its clear copies for windows and lamp covers: made
/// once at startup (`VehicleRender::paint`, `VehicleRender::glass`,
/// `VehicleRender::cabin_glass`).
pub(super) fn setup_car_paint(mut vr: ResMut<super::VehicleRender>, assets: Res<crate::assets::GameAssets>, mut mats: ResMut<Assets<CarPaintMaterial>>) {
    if vr.paint.is_some() {
        return;
    }
    let [a, b, c] = neons(&assets.palette);
    let params = CarPaintParams { look: Vec4::new(0.0, 0.0, 0.0, neon_strength()), neon_a: a, neon_b: b, neon_c: c, ..default() };
    vr.paint = Some(mats.add(CarPaintMaterial { base: base_paint(), extension: CarPaint { params, street: None, walls: None, lit: None } }));
    let mut clear = |closes: std::ops::Range<f32>| {
        let params = CarPaintParams { mode: Vec4::new(1.0, 0.0, closes.start, closes.end), ..params };
        Some(mats.add(CarPaintMaterial { base: StandardMaterial { alpha_mode: AlphaMode::Premultiplied, ..base_paint() }, extension: CarPaint { params, street: None, walls: None, lit: None } }))
    };
    // (How far a car's is clear is set with the closest models' reach.)
    vr.glass = clear(1e6..2e6);
    vr.cabin_glass = clear(nd_procgen::DetailBand::Close.fade());
}

/// `ND_CAR_NEON` scales the night reflections (dev, for judging the look).
fn neon_strength() -> f32 {
    std::env::var("ND_CAR_NEON").ok().and_then(|v| v.parse::<f32>().ok()).map_or(1.0, |k| k.clamp(0.0, 4.0))
}

/// Keep the paint's night and wet with the sky and the streets: the
/// streets' own wetting (`sync_wet_roads`: soaks in about 12 s of rain,
/// dries in 45 s). Written only when a quantized value moves.
pub(super) fn sync_car_paint(sim: Res<Sim>, time: Res<Time>, lighting: Res<Lighting>, vr: Res<super::VehicleRender>, mut mats: ResMut<Assets<CarPaintMaterial>>, mut wet: Local<f32>, mut applied: Local<Option<(i32, i32)>>) {
    let _t = crate::frame_stats::span("sync_car_paint");
    // Rain, or snow melting on the bodywork above freezing.
    let warm = sim.world.weather.temp_c > 0.5;
    let rain = super::climate::precip_shown(&sim.world, &lighting).filter(|(k, _)| *k == "rain" || warm).map(|(_, i)| i).unwrap_or(0.0);
    let dt = time.delta_secs().min(0.25);
    *wet = if rain > *wet { (*wet + dt / 12.0).min(rain.max(0.35)) } else { (*wet - dt / 45.0).max(rain) };
    if !lighting.show_weather {
        *wet = 0.0;
    }
    let night = super::daylight::night_strength(&sim, &lighting);
    let key = ((night * 32.0).round() as i32, (*wet * 32.0).round() as i32);
    if *applied == Some(key) {
        return;
    }
    *applied = Some(key);
    for h in vr.paints() {
        if let Some(mut m) = mats.get_mut(h) {
            m.extension.params.look.x = key.0 as f32 / 32.0;
            m.extension.params.look.y = key.1 as f32 / 32.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The paint's WGSL is valid: its functions with a fragment that calls
    /// them (a slip would leave every car undrawn).
    #[test]
    fn the_car_paint_shader_parses_and_validates() {
        for melts in [true, false] {
            let src = format!(
                "const MELTS: bool = {melts};
{LIT_SRC}{}
@fragment fn main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{
    var acc = vec3(0.0);
    for (var k = 0u; k < 12u; k++) {{
        let s = car_surface(vec3(0.4, 0.1, 0.1), k, k % 6u, 0.3, 0.5);
        acc += s.base * s.rough + vec3(s.metal + s.refl + s.coat + s.coat_rough);
    }}
    acc += neon_env(normalize(vec3(1.0, 0.1, 0.3)), p.xyz);
    let on = laid(p.xyz, normalize(p.zyx), mat3x3<f32>(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0));
    acc += beads(on.at, 90.0, 0.5) + trickle(on.at) + on.u * on.v + vec3(closing(p.xyz, p.zyx, 120u) * signs_near(p.xyz));
    acc += street_on_body(p.xyz, normalize(p.zyx), car.lit, street_lit, street_between);
    let m = street_ray(p.xyz, normalize(vec3(0.3, 0.1, 0.8)), vec2(0.2, -0.3));
    let f = facade(m, 0.0, 0.05, 0.5);
    acc += f.albedo + f.glow + signs(m, 0.0, 0.05) + plate(p.x, p.y, 1.0, 4711u) + select(0.0, 1.0, has_windows(m, 0.0));
    return vec4(acc, 1.0);
}}",
                CAR_FN_SRC.replace("#{MATERIAL_BIND_GROUP}", "2")
            );
            let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
        }
    }

    /// Rain lies on every side of a body as it does on a flat hood: whichever
    /// way a side faces and the body stands, a step over it is more than half
    /// that step in the drawing the drops are laid by, in any direction. (In
    /// the body's one drawing a step along the look at it was none.)
    #[test]
    fn drops_are_drops_on_every_side_of_a_body() {
        use super::super::street_mirror::tests::{empty_land, worked_out};
        let stands = Mat3::from_quat(Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.06));
        // Ways to face, evenly all around, and the one the drawing is seen from.
        let mut faces: Vec<Vec3> = (0..400).map(|k| (1.0 - (k as f32 + 0.5) / 200.0, k as f32 * 2.399_963)).map(|(y, a)| Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt())).collect();
        faces.push(Vec3::new(0.0, 1.0, 0.53).normalize());
        let at = Vec3::new(1.2, 0.8, -0.9);
        let ways = |n: Vec3| [n.any_orthonormal_vector(), n.any_orthonormal_vector().cross(n)];
        let given: Vec<Vec4> = faces.iter().flat_map(|n| {
            let n = stands * *n;
            let [a, b] = ways(n);
            [n, at, at + a * 0.01, at + b * 0.01].map(|v| v.extend(0.0))
        }).collect();
        let [x, y, z] = [stands.x_axis, stands.y_axis, stands.z_axis];
        let main = format!(
            "let body = mat3x3<f32>({:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {:?});
    let n = given[i * 4u].xyz;
    let a = laid(given[i * 4u + 1u].xyz, n, body);
    let b = laid(given[i * 4u + 2u].xyz, n, body);
    let c = laid(given[i * 4u + 3u].xyz, n, body);
    found[i * 3u] = vec4(b.at - a.at, c.at - a.at) * 100.0;
    found[i * 3u + 1u] = vec4(a.u, 0.0);
    found[i * 3u + 2u] = vec4(a.v, 0.0);",
            x.x, x.y, x.z, y.x, y.y, y.z, z.x, z.y, z.z
        );
        let r = worked_out(&empty_land(), true, &main, &given, faces.len(), 3);
        for (n, f) in faces.iter().zip(r.chunks_exact(12)) {
            let steps = Mat2::from_cols(Vec2::new(f[0], f[1]), Vec2::new(f[2], f[3]));
            let least = (0..180).map(|d| (steps * Vec2::from_angle((d as f32).to_radians())).length()).fold(f32::MAX, f32::min);
            assert!(least > 0.55, "facing {n}: {least} of a step");
            // And the drawing's axes run in the world as it says.
            let (u, v) = (Vec3::new(f[4], f[5], f[6]), Vec3::new(f[8], f[9], f[10]));
            for (w, d) in ways(stands * *n).into_iter().zip([steps.x_axis, steps.y_axis]) {
                assert!((Vec2::new(w.dot(u), w.dot(v)) - d).length() < 1e-2, "facing {n}");
            }
        }
    }

    /// The look into the mirrored street wanders over all of a map square in
    /// a second, wherever a pixel starts. (Its two parts used to step on
    /// together, so each pixel kept to a line of its own, and a net lay over
    /// windows and doors.)
    #[test]
    fn a_look_wanders_over_all_of_a_square() {
        let steps = CAR_ENV_SRC.split("fract(start + vec2(").nth(1).and_then(|s| s.split(')').next()).expect("the jitter's steps");
        let steps: Vec<f32> = steps.split(',').map(|s| s.trim().parse().unwrap()).collect();
        for start in [(0.0, 0.0), (0.37, 0.81), (0.62, 0.13), (0.95, 0.5)] {
            let part = |from: f32, step: f32, frame: u32| ((from + step * frame as f32).fract() * 4.0) as u32;
            let seen: std::collections::HashSet<(u32, u32)> = (0..60).map(|f| (part(start.0, steps[0], f), part(start.1, steps[1], f))).collect();
            assert_eq!(seen.len(), 16, "from {start:?}: {seen:?}");
        }
    }
}
