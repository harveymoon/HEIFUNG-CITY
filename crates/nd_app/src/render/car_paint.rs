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
//!   metallic flakes that glint close up, a pearl's hue that shifts towards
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
//!   towards there (`mode.zw`);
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
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct CarPaint {
    #[uniform(100)]
    pub params: CarPaintParams,
    /// [r45-cars] What stands around the camera (`street_mirror`).
    #[texture(101, sample_type = "float", filterable = false)]
    pub street: Option<Handle<Image>>,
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
    mesh_view_bindings::{view, lights, light_probes},
    lighting::F_AB,
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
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
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> car: CarPaintParams;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var street_map: texture_2d<f32>;

const PAINT: u32 = 0u;
const GLASS: u32 = 1u;
const TIRE: u32 = 2u;
const CHROME: u32 = 3u;
const GLOSS_BLACK: u32 = 7u;
const LENS: u32 = 10u;
const PLATE: u32 = 11u;

fn c_hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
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
        case 1u: { s.rough = 0.035; }
        case 2u: { s.rough = 0.88; s.refl = 0.25; }
        case 3u: { s.rough = 0.1; s.metal = 1.0; }
        case 4u: { s.rough = 0.58; s.refl = 0.35; }
        case 5u: { s.rough = 0.28; s.metal = 0.85; }
        case 6u: { s.rough = 0.92; s.refl = 0.3; }
        case 8u: { s.rough = 0.95; s.refl = 0.2; }
        case 9u: { s.rough = 0.55; s.refl = 0.35; }
        case 10u: { s.rough = 0.05; }
        case 11u: { s.rough = 0.42; s.refl = 0.4; }
        default: { s.rough = 0.1; s.coat = 1.0; s.coat_rough = 0.04; }
    }
    // Road dirt: browner, rougher, the coat dulled (glass keeps a little).
    let d = select(dirt, dirt * 0.35, kind == GLASS || kind == LENS);
    s.base = mix(s.base, vec3(0.13, 0.115, 0.095) * 0.6 + s.base * 0.4, d * 0.6);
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

// The street's neon as seen along `r` from `p`: lit sign strips of three
// colors around the car, sliding as it moves, and the glow of the lit,
// often wet street under them. Seen from the game's cameras (above the
// cars) a door reflects mostly what is below the horizon, so the signs
// are spread over both: shopfronts and their reflections in the road.
fn neon_env(r: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let el = r.y;
    if el > 0.75 {
        return vec3(0.0);
    }
    let az = atan2(r.z, r.x);
    let a = az * 3.2 + dot(p.xz, vec2(0.061, 0.047));
    let k = floor(a);
    let f = fract(a);
    let lit = step(0.3, c_hash(vec2(k, 17.0))) * (0.6 + 0.8 * c_hash(vec2(k, 23.0)));
    let strip = smoothstep(0.04, 0.12, f) * (1.0 - smoothstep(0.42, 0.52, f));
    let lo = -0.45 + 0.4 * c_hash(vec2(k + 5.0, 3.0));
    let hi = lo + 0.18 + 0.35 * c_hash(vec2(k + 9.0, 7.0));
    let v = smoothstep(lo - 0.03, lo + 0.02, el) * (1.0 - smoothstep(hi - 0.03, hi + 0.02, el));
    let pick = c_hash(vec2(k * 1.3, 11.0));
    var col = car.neon_c.rgb;
    if pick < 0.36 {
        col = car.neon_a.rgb;
    } else if pick < 0.7 {
        col = car.neon_b.rgb;
    }
    // The street's glow, strongest around the horizon and in the road.
    let glow = (1.0 - smoothstep(0.0, 0.6, abs(el + 0.1))) * 0.14;
    return col * (lit * strip * v + glow);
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

struct Met {
    color: vec3<f32>,
    // 1 where the ray met something, less as that is far off.
    hit: f32,
    at: vec3<f32>,
    // How far under its top it was met: a wall, else the ground or a roof.
    under: f32,
    normal: vec3<f32>,
    dist: f32,
}

// What the ray from `p` along `r` meets first in the street: growing steps
// over the map's heights, then the crossing narrowed down.
fn street_ray(p: vec3<f32>, r: vec3<f32>, jitter: f32) -> Met {
    var m: Met;
    m.normal = vec3(0.0, 1.0, 0.0);
    if car.street.w < 1.0 {
        return m;
    }
    var t = 0.9 + 0.5 * jitter;
    var before = 0.0;
    for (var i = 0; i < 18; i++) {
        let q = p + r * t;
        if r.y > 0.0 && q.y > car.mode.y {
            break;
        }
        var c = street_cell(q.xz);
        if c.a > q.y {
            var lo = before;
            var hi = t;
            for (var k = 0; k < 4; k++) {
                let mid = 0.5 * (lo + hi);
                let qm = p + r * mid;
                let cm = street_cell(qm.xz);
                if cm.a > qm.y {
                    hi = mid;
                    c = cm;
                } else {
                    lo = mid;
                }
            }
            m.at = p + r * hi;
            m.color = c.rgb;
            m.under = c.a - m.at.y;
            m.dist = hi;
            m.hit = 1.0 - smoothstep(85.0, 125.0, hi);
            if m.under > 0.5 {
                // The way the ground falls away from the top: the wall's face.
                let e = 1.5 * car.street.z;
                let x = m.at.xz;
                let g = vec2(clamp(street_cell(x + vec2(e, 0.0)).a - street_cell(x - vec2(e, 0.0)).a, -9.0, 9.0),
                             clamp(street_cell(x + vec2(0.0, e)).a - street_cell(x - vec2(0.0, e)).a, -9.0, 9.0));
                let n = -g - normalize(r.xz + vec2(1e-4)) * 0.8;
                m.normal = normalize(vec3(n.x, 0.0, n.y));
            }
            return m;
        }
        before = t;
        t = t * 1.26 + 0.5;
    }
    return m;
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
    let along = dot(m.at.xz, vec2(-m.normal.z, m.normal.x)) / 2.7;
    let up = (m.at.y - ground) / 3.3;
    let cell = floor(vec2(along, up));
    let q = fract(vec2(along, up));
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

// ── number plates ──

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
const PI: f32 = 3.14159265;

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

// The daylight on a wall or the ground met by a mirrored ray: the sun where
// no house stands in its way, and the sky.
fn daylight(at: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var light = sky(normalize(n + vec3(0.0, 0.6, 0.0)), 1.0) * 0.55;
    if lights.n_directional_lights > 0u {
        let l = lights.directional_lights[0].direction_to_light;
        var sun = max(dot(n, l), 0.0);
        if sun > 0.0 {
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

// What a glossy part mirrors along `r`: `sharp` in a clear coat or glass,
// `soft` in the paint under it.
struct Mirrored {
    sharp: vec3<f32>,
    soft: vec3<f32>,
}

fn mirrored(p: vec3<f32>, r: vec3<f32>, sharp_rough: f32, soft_rough: f32, detail: f32, jitter: f32) -> Mirrored {
    var o: Mirrored;
    o.sharp = sky(r, sharp_rough);
    o.soft = sky(r, soft_rough);
    if detail <= 0.0 {
        return o;
    }
    let m = street_ray(p, r, jitter);
    if m.hit > 0.0 {
        let ground = street_cell(p.xz).a;
        var seen = vec3(0.0);
        if m.under > 0.5 {
            let f = facade(m, ground, sharp_rough, car.look.x);
            seen = f.albedo * daylight(m.at, m.normal);
            // Window glass mirrors the sky over the street.
            seen += sky(normalize(vec3(-r.x, abs(r.y) + 0.25, -r.z)), 0.3) * f.glass * 0.16;
            seen += f.glow * 0.35 / max(view.exposure, 1e-9);
        } else {
            seen = m.color * daylight(m.at, vec3(0.0, 1.0, 0.0));
        }
        let w = m.hit * detail;
        o.sharp = mix(o.sharp, seen, w);
        o.soft = mix(o.soft, seen, w * 0.85);
    }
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
    var add = vec3(0.0);
    var alpha = pbr_input.material.base_color.a;
    let unlit = (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u;
    var clear_part = false;
#ifdef VERTEX_UVS_A
    if car.look.z < 0.5 && !unlit {
        let kind = u32(in.uv.x + 0.5);
        let fin = u32(floor(in.uv.y + 0.001));
        let dirt = clamp(in.uv.y - f32(fin), 0.0, 0.95);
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
        var s = car_surface(base, kind, fin, dirt, car.look.y);
        let v = pbr_input.V;
        let world = in.world_position.xyz;
        let away = distance(world, view.world_position.xyz);
        let near = 1.0 - smoothstep(4.0, 22.0, away);
        let ndv = clamp(dot(pbr_input.N, v), 0.0, 1.0);
        if kind == PAINT && fin == 3u {
            // Pearl: the hue turns towards the edges.
            let edge = pow(1.0 - ndv, 2.0);
            s.base = mix(s.base, s.base.gbr * 0.55 + s.base * 0.45 + vec3(0.03), edge * 0.65);
        }
        var bead = 0.0;
#ifdef VERTEX_UVS_B
        if kind == PAINT && (fin == 2u || fin == 3u) && near > 0.0 {
            // Metallic flakes under the coat: a few cells tilt their
            // normal and catch the light.
            let cell = floor(in.uv_b * 700.0);
            let h = c_hash(cell);
            let j = vec3(c_hash(cell + 1.7), c_hash(cell + 3.1), c_hash(cell + 5.3)) - vec3(0.5);
            pbr_input.N = normalize(pbr_input.N + j * 0.5 * near * step(0.55, h));
        }
        if car.look.y > 0.05 {
            // Beads of rain on the upper surfaces, and on the windows.
            let up = select(smoothstep(0.35, 0.85, pbr_input.N.y), 0.75, clear_part);
            let cell = floor(in.uv_b * 55.0);
            let drop = c_hash(cell);
            let mid = fract(in.uv_b * 55.0) - vec2(0.5) + (vec2(c_hash(cell + 9.1), c_hash(cell + 4.7)) - vec2(0.5)) * 0.4;
            bead = step(0.7, drop) * (1.0 - smoothstep(0.12, 0.3, length(mid) * (1.6 - drop))) * up * car.look.y * near;
            s.base = s.base * (1.0 - bead * 0.35);
            s.rough = mix(s.rough, 0.05, bead);
            if bead > 0.0 {
                let bump = vec3(mid.x, 0.0, mid.y) * 1.6 * bead;
                pbr_input.N = normalize(pbr_input.N + bump);
                pbr_input.clearcoat_N = normalize(pbr_input.clearcoat_N + bump);
            }
        }
#endif
        pbr_input.material.metallic = s.metal;
        pbr_input.material.reflectance = vec3(s.refl);
        pbr_input.material.perceptual_roughness = s.rough;
        pbr_input.material.clearcoat = s.coat;
        pbr_input.material.clearcoat_perceptual_roughness = s.coat_rough;
        // ── what it mirrors ──
        let glossy = kind == PAINT || kind == GLASS || kind == CHROME || kind == GLOSS_BLACK || kind == LENS;
        let night = car.look.x * car.look.w;
        if glossy {
            let n = normalize(select(pbr_input.N, pbr_input.clearcoat_N, s.coat > 0.0));
            let cv = clamp(dot(n, v), 0.0, 1.0);
            var r = reflect(-v, n);
            let jitter = fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715))));
            let detail = 1.0 - smoothstep(55.0, 75.0, away);
            let grazing = pow(1.0 - cv, 5.0);
            let glass = kind == GLASS || kind == LENS;
            let env = mirrored(world, r, select(s.coat_rough, s.rough, glass || kind == CHROME), s.rough, detail, jitter);
            // The neon of the street after dark.
            var neon = vec3(0.0);
            if night > 0.01 {
                neon = neon_env(r, world) * night;
            }
            if glass {
                let f = min(0.075 + 0.925 * grazing, 1.0);
                add = env.sharp * f * view.exposure + neon * f;
                if clear_part {
                    let closed = select(0.0, smoothstep(car.mode.z, car.mode.w, away), kind == GLASS);
                    var hold = mix(reach, 1.0, closed);
                    // Dust, thicker low down and in the corners the wipers miss.
                    let dust = select(0.0, dirt * 0.30, kind == GLASS);
                    s.base = mix(base * hold, vec3(0.30, 0.27, 0.23), dust);
                    hold = 1.0 - (1.0 - hold) * (1.0 - dust) * (1.0 - bead * 0.35);
                    alpha = 1.0 - (1.0 - hold) * (1.0 - f);
                    reach = 1.0;
                }
            } else {
                // As the standard lighting lays a coat over its base
                // (`environment_map_light_clearcoat`).
                let fc = (0.04 + 0.96 * grazing) * s.coat;
                let ab = F_AB(s.rough, ndv);
                let f0 = mix(vec3(0.16 * s.refl * s.refl), s.base, s.metal);
                let gloss = max(s.coat * (1.0 - s.coat_rough * 4.0), (1.0 - s.rough) * 0.5);
                add = (env.soft * (f0 * ab.x + ab.y) * (1.0 - fc) * (1.0 - fc) + env.sharp * fc) * view.exposure;
                add += neon * select((0.04 + 0.96 * grazing) * gloss, 1.0, kind == CHROME);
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
    let main = format!("{CAR_HEAD_SRC}{CAR_FN_SRC}{CAR_ENV_SRC}{CAR_MAIN_SRC}");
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
        // The palette's neon is HDR; a sign seen in glossy paint at a grazing
        // angle is about as bright as the sign.
        Vec4::new(c[0] * 1.5, c[1] * 1.5, c[2] * 1.5, 1.0)
    };
    [at(0), at(1), at(3)]
}

/// The shared paint, and its clear copy for windows and lamp covers: made
/// once at startup (`VehicleRender::paint`, `VehicleRender::glass`).
pub(super) fn setup_car_paint(mut vr: ResMut<super::VehicleRender>, assets: Res<crate::assets::GameAssets>, mut mats: ResMut<Assets<CarPaintMaterial>>) {
    if vr.paint.is_some() {
        return;
    }
    let [a, b, c] = neons(&assets.palette);
    let params = CarPaintParams { look: Vec4::new(0.0, 0.0, 0.0, neon_strength()), neon_a: a, neon_b: b, neon_c: c, ..default() };
    vr.paint = Some(mats.add(CarPaintMaterial { base: base_paint(), extension: CarPaint { params, street: None } }));
    let clear = CarPaintParams { mode: Vec4::new(1.0, 0.0, 1e6, 2e6), ..params };
    vr.glass = Some(mats.add(CarPaintMaterial { base: StandardMaterial { alpha_mode: AlphaMode::Premultiplied, ..base_paint() }, extension: CarPaint { params: clear, street: None } }));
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
    for h in [&vr.paint, &vr.glass].into_iter().flatten() {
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
        let src = format!(
            "{}
@fragment fn main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{
    var acc = vec3(0.0);
    for (var k = 0u; k < 12u; k++) {{
        let s = car_surface(vec3(0.4, 0.1, 0.1), k, k % 6u, 0.3, 0.5);
        acc += s.base * s.rough + vec3(s.metal + s.refl + s.coat + s.coat_rough);
    }}
    acc += neon_env(normalize(vec3(1.0, 0.1, 0.3)), p.xyz);
    let m = street_ray(p.xyz, normalize(vec3(0.3, 0.1, 0.8)), 0.4);
    let f = facade(m, 0.0, 0.05, 0.5);
    acc += f.albedo + f.glow + plate(p.x, p.y, 1.0, 4711u);
    return vec4(acc, 1.0);
}}",
            CAR_FN_SRC.replace("#{MATERIAL_BIND_GROUP}", "2")
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
    }
}
