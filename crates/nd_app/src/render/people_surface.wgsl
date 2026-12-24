// [r45-people] What people are made of: cloth, skin, eyes, hair, leather.
// Three parts, parted by the lines of marks: what is taken from the engine,
// the surfaces (which a test validates by themselves), and the entry point.
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif
// ---- surfaces ----
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> people: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var cloth_color: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var cloth_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var cloth_normal: texture_2d_array<f32>;

struct PersonSurface {
    base: vec3<f32>,
    rough: f32,
    metal: f32,
    refl: f32,
    glow: f32,
    // The way the surface leans, along u and v.
    lean: vec2<f32>,
}

// What a vertex says: `kind` (`person::Stuff`), its color, texture
// coordinates, the four numbers of its look; `ndv`: how squarely we look at it.
struct Spot {
    kind: u32,
    color: vec3<f32>,
    uv: vec2<f32>,
    look: vec4<f32>,
    ndv: f32,
}

// The second color of a look: six bits a channel, square rooted.
fn second_color(packed: f32) -> vec3<f32> {
    let n = u32(packed + 0.5);
    let c = vec3<f32>(f32((n >> 12u) & 63u), f32((n >> 6u) & 63u), f32(n & 63u)) / 63.0;
    return c * c;
}

// Meters a repeat of each cloth covers.
const CLOTH_TILE = array<f32, 9>(0.26, 0.29, 0.27, 0.27, 0.27, 0.27, 0.27, 0.30, 0.50);

fn cloth(s: Spot) -> PersonSurface {
    var o = PersonSurface(s.color, 0.92, 0.0, 0.26, 0.0, vec2(0.0));
    let code = u32(s.look.x + 0.5);
    let fabric = code & 15u;
    let at = s.uv / CLOTH_TILE[min(fabric, 8u)];
    let grain = textureSample(cloth_color, cloth_sampler, at, fabric).rgb * 2.0;
    let thread = textureSample(cloth_normal, cloth_sampler, at, fabric).xy * 2.0 - 1.0;
    let fold = textureSample(cloth_normal, cloth_sampler, s.uv / CLOTH_TILE[8], 8).xy * 2.0 - 1.0;
    o.base = s.color * grain;
    o.lean = thread + fold * (0.25 + 0.75 * s.look.z);
    // The light caught in its fuzz at the edges.
    o.base += (o.base * 0.6 + vec3(0.012)) * pow(1.0 - s.ndv, 3.0) * 0.55;
    return o;
}

fn person_surface(s: Spot) -> PersonSurface {
    var o = PersonSurface(s.color, 0.92, 0.0, 0.30, 0.0, vec2(0.0));
    let c = cloth(s);
    switch s.kind {
        case 0u: { o = c; }
        case 1u: { o.rough = 0.56; o.refl = 0.38; }
        case 2u: {
            // An eye from its rings: pupil, iris, its dark rim, the white.
            let v = s.uv.y;
            let ray = 0.86 + 0.14 * sin(s.uv.x * 157.0) * sin(s.uv.x * 88.0 + 1.3);
            var i = mix(vec3(0.004), s.color * ray, smoothstep(0.16, 0.20, v));
            i = mix(i, s.color * 0.30, smoothstep(0.38, 0.46, v));
            o.base = mix(i, vec3(0.43, 0.40, 0.375), smoothstep(0.455, 0.53, v));
            o.rough = 0.09;
            o.refl = 0.55;
        }
        case 3u: { o.rough = 0.62; o.refl = 0.35; }
        case 4u: { o.rough = 0.58; o.refl = 0.42; }
        case 5u: { o.rough = 0.25; o.glow = 1.0; }
        default: { o.rough = 0.34; o.metal = 1.0; }
    }
    return o;
}

// A normal leaned along the texture's axes, found from how position and
// texture coordinates change across the screen.
fn leaned(n: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>, dux: vec2<f32>, duy: vec2<f32>, lean: vec2<f32>) -> vec3<f32> {
    let a = cross(dpy, n);
    let b = cross(n, dpx);
    let t = a * dux.x + b * duy.x;
    let u = a * dux.y + b * duy.y;
    let k = inverseSqrt(max(max(dot(t, t), dot(u, u)), 1e-20));
    return normalize(n + (t * lean.x + u * lean.y) * k);
}
// ---- entry ----
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let ndv = clamp(dot(pbr_input.N, pbr_input.V), 0.0, 1.0);
    let s = person_surface(Spot(u32(in.uv_b.x + 0.5), in.color.rgb, in.uv, in.world_tangent, ndv));
    // The inside of a collar or a sleeve sees little sky.
    let sky = in.color.a * select(0.35, 1.0, is_front);
    pbr_input.N = leaned(pbr_input.N, dpdx(in.world_position.xyz), dpdy(in.world_position.xyz), dpdx(in.uv), dpdy(in.uv), s.lean);
    pbr_input.material.base_color = vec4(s.base * mix(0.62, 1.0, sky), 1.0);
    pbr_input.material.perceptual_roughness = s.rough;
    pbr_input.material.metallic = s.metal;
    pbr_input.material.reflectance = vec3(s.refl);
    pbr_input.diffuse_occlusion *= sky;
    pbr_input.specular_occlusion *= sky;
    // Selected or spotlit: lit in their own colors, bright at the edges.
    let marked = (s.base * 0.45 + 0.4 * pow(1.0 - ndv, 2.5)) * people.yzw;
    pbr_input.material.emissive += vec4(in.color.rgb * s.glow * mix(0.7, 2.6, people.x) + marked, 0.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
