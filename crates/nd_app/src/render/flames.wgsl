// [r45-fire] What burns, smokes and sprays (`render/flames.rs`). Nothing here
// is a shape: every mesh is a handful of cards, all their corners at one place,
// which this spreads toward the eye.

#import bevy_pbr::{
    forward_io::{Vertex, FragmentOutput},
    mesh_functions,
    mesh_view_bindings::view,
    pbr_types,
    pbr_functions::main_pass_post_lighting_processing,
    view_transformations::{position_world_to_clip, depth_ndc_to_view_z},
}
#ifdef DEPTH_PREPASS
#import bevy_pbr::prepass_utils
#endif

struct Air {
    // x: seconds; yz: the wind (m/s along x and z); w: 1 seen by a heat camera.
    now: vec4<f32>,
    // Toward the sun or the moon.
    sun: vec4<f32>,
    // What something white takes from it, and from the sky all around.
    sunlight: vec4<f32>,
    skylight: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> air: Air;
// Burning gas filmed from the side: how bright, how much of what is behind it
// is covered.
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var film: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var between: sampler;
// Puffs of smoke by age: covered, and how much light gets to what is seen; how
// much more of it from the right and from above than from the left and below.
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var puffs: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var puffs_lit: texture_2d_array<f32>;

struct Seen {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    // Where on its picture; which picture of the film, or how old (0 to 1); what
    // it is and which of its kind.
    @location(1) at: vec4<f32>,
    // How well it covers; how white; how much the fire under it lights it; over
    // how many meters it gives way before something solid.
    @location(2) own: vec4<f32>,
    // Which way the sun is and which way is up, as its picture stands.
    @location(3) sun: vec3<f32>,
    @location(4) up: vec3<f32>,
}

const FLAME: u32 = 0u;
const SPARK: u32 = 1u;
const PUFF: u32 = 2u;
const WATER: u32 = 3u;

@vertex
fn vertex(v: Vertex) -> Seen {
    let stood = mesh_functions::get_world_from_local(v.instance_index);
    // How hard it burns (thick it is, runs), a number of its own, how white
    // (of a fire: how high it may get, of 20 m), how much the fire lights it.
    let tag = unpack4x8unorm(mesh_functions::get_tag(v.instance_index));
    let kind = u32(v.uv_b.x + 0.5);
    let r = fract(v.normal + tag.y * vec3<f32>(37.13, 53.71, 71.37));
    let foot = (stood * vec4<f32>(v.position.x, 0.0, v.position.z, 1.0)).xyz;
    let high = length(stood[1].xyz);
    var out: Seen;
    out.sun = vec3<f32>(0.0);
    out.up = vec3<f32>(0.0);
    if kind == FLAME {
        let tall = high * mix(0.6, 1.15, r.x) * mix(0.55, 1.0, tag.x);
        let wide = tall * 0.5 * mix(0.95, 1.4, r.y);
        let to_eye = view.world_position - foot;
        let d = max(length(to_eye), 0.01);
        // Upright in the wind, and from above leaning away, so as not to be
        // seen edge on.
        let above = smoothstep(0.35, 0.95, to_eye.y / d);
        let up = normalize(vec3<f32>(air.now.y * 0.05, 1.0, air.now.z * 0.05) + view.world_from_view[1].xyz * above * 1.6);
        let side = normalize(cross(up, to_eye / d));
        out.world = foot + side * v.uv.x * wide * 0.5 + up * (v.uv.y - 0.03) * tall;
        // Large flames are slow ones. (By what it may grow to: a pace that
        // went with how hard it burns would throw it about in its film.)
        let loop_seconds = 3.84 * sqrt(tag.z * 20.0 * mix(0.35, 0.60, r.y) / 14.0);
        out.at = vec4<f32>(v.uv.x * select(-0.5, 0.5, r.x > 0.5) + 0.5, 1.0 - v.uv.y, fract(air.now.x / loop_seconds + r.z) * FILM, f32(kind));
        out.own = vec4<f32>(smoothstep(0.0, 0.25, tag.x) * smoothstep(0.2 * wide, 0.8 * wide, d), mix(0.8, 1.0, tag.x), 0.0, 0.2 * wide);
    } else if kind == SPARK {
        let life = mix(1.2, 3.0, r.x) * sqrt(max(tag.z * 20.0, 0.5) * 0.25);
        let age = fract(air.now.x / life + r.z * 17.0);
        let up = high * mix(0.8, 2.4, r.y) * pow(age, 0.8);
        let sway = vec2<f32>(sin(age * 9.0 + r.x * 40.0), cos(age * 7.0 + r.y * 40.0)) * 0.12 * up;
        let at = foot + vec3<f32>(sway.x + air.now.y * age * life * 0.5, up, sway.y + air.now.z * age * life * 0.5);
        let d = distance(at, view.world_position);
        let px = 2.0 * d / (view.clip_from_view[1][1] * view.viewport.w);
        let size = max(0.03, 0.9 * px);
        out.world = at + (view.world_from_view[0].xyz * v.uv.x + view.world_from_view[1].xyz * v.uv.y) * size;
        out.at = vec4<f32>(v.uv, age, f32(kind));
        // (Too small to be drawn as small as it is: fainter instead.)
        out.own = vec4<f32>(tag.x * (1.0 - age) * min(1.0, 0.05 / size), 1.0, 0.0, 0.05);
    } else if kind == PUFF {
        let young = length(stood[0].xyz);
        let old = length(stood[2].xyz);
        // (By its width, which stays the same while a fire grows and dies.)
        let life = min(1.5 + 0.3 * old, 14.0);
        let age = fract(air.now.x / life + v.uv_b.y);
        let rise = high * (1.0 - pow(1.0 - age, 1.7));
        // The wind gets hold of it by and by.
        let drift = air.now.yz * life * age * mix(0.35, 0.75, age) + (r.xy - 0.5) * old * 0.35 * age;
        let size = mix(young * 0.8, old, pow(age, 0.65)) * mix(0.8, 1.2, r.z);
        let at = (stood * vec4<f32>(0.0, 0.0, 0.0, 1.0)).xyz + vec3<f32>(v.position.x * young * 0.6 + drift.x, rise + 0.2 * young, v.position.z * young * 0.6 + drift.y);
        // Each turned its own way in its picture.
        let a = r.x * 6.2832 + (r.y - 0.5) * 1.2 * age;
        let c = vec2<f32>(cos(a), sin(a));
        let toward = view.world_from_view[2].xyz;
        let right = view.world_from_view[0].xyz * c.x + view.world_from_view[1].xyz * c.y;
        let over = view.world_from_view[1].xyz * c.x - view.world_from_view[0].xyz * c.y;
        out.world = at + (right * v.uv.x + over * v.uv.y) * size * 0.5;
        out.at = vec4<f32>(v.uv.x * 0.5 + 0.5, 0.5 - v.uv.y * 0.5, age, f32(kind) + 0.1 * floor(r.y * 3.999));
        // Not on the lens: it would lay its color over the whole view.
        let near = smoothstep(0.3 * size, 0.95 * size, distance(at, view.world_position));
        out.own = vec4<f32>(tag.x * smoothstep(0.0, 0.06, age) * sqrt(1.0 - age) * near, tag.z, tag.w * exp(-7.0 * age), 0.18 * size);
        out.sun = vec3<f32>(dot(air.sun.xyz, right), dot(air.sun.xyz, over), dot(air.sun.xyz, toward));
        out.up = vec3<f32>(right.y, over.y, toward.y);
    } else {
        // Along an arc: `u` of the way, across it by `uv.x`, in one of three
        // sheets, the first of them the jet itself.
        let u = v.uv.y;
        let sheet = v.uv_b.y;
        let along = stood[0].xyz;
        let far = length(along);
        let start = stood[3].xyz;
        let here = start + along * u + vec3<f32>(0.0, high * 4.0 * u * (1.0 - u), 0.0);
        let going = normalize(along + vec3<f32>(0.0, high * 4.0 * (1.0 - 2.0 * u), 0.0));
        let to_eye = view.world_position - here;
        let d = max(length(to_eye), 0.01);
        let side = cross(going, to_eye / d);
        let px = 2.0 * d / (view.clip_from_view[1][1] * view.viewport.w);
        // Two fingers thick where it leaves the pipe, it opens as it breaks up,
        // and the drops fall out of it.
        let open = mix(0.10, 1.05, sheet) * (0.25 + 0.75 * far / 30.0) * u * u + mix(0.005, 0.012, sheet) * min(u * far, 6.0) + mix(0.011, 0.017, sheet);
        let half_width = max(open, 0.7 * px);
        out.world = here + side * v.uv.x * half_width - vec3<f32>(0.0, sheet * u * u * 0.05 * far, 0.0);
        out.at = vec4<f32>(v.uv.x, u * far, u, f32(kind) + 0.1 * floor(sheet * 2.0 + 0.5));
        // (`tag.x`: how far the water has got.)
        let runs = smoothstep(0.0, 0.06, tag.x - u);
        out.own = vec4<f32>(runs * min(1.0, open / half_width), 1.0, tag.w * u, 0.15);
        out.sun = air.sun.xyz;
        out.up = to_eye / d;
    }
    out.position = position_world_to_clip(out.world);
    return out;
}

fn scatter(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

// Smooth noise, 0 to 1, one swing to a unit.
fn ripple(p: vec2<f32>) -> f32 {
    let c = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(scatter(c), scatter(c + vec2<f32>(1.0, 0.0)), w.x), mix(scatter(c + vec2<f32>(0.0, 1.0)), scatter(c + vec2<f32>(1.0, 1.0)), w.x), w.y);
}

// What burning gas looks like, from the last dull red to the hottest.
fn glowing(heat: f32) -> vec3<f32> {
    let dull = vec3<f32>(0.50, 0.045, 0.004);
    let orange = vec3<f32>(2.3, 0.56, 0.045);
    let yellow = vec3<f32>(3.6, 1.75, 0.42);
    return mix(mix(dull, orange, smoothstep(0.05, 0.60, heat)), yellow, smoothstep(0.55, 1.0, heat));
}

// Light on a flame: its picture between two of the film. The gas goes up from
// one to the next, slowly at its foot: each is moved to where it would be.
fn flame(at: vec3<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec2<f32> {
    let n = i32(floor(at.z));
    let k = at.z - floor(at.z);
    let goes = GOES * sqrt(clamp(1.0 - at.y, 0.0, 1.0));
    let a = textureSampleGrad(film, between, at.xy + vec2<f32>(0.0, goes * k), n % i32(FILM), dx, dy).rg;
    let b = textureSampleGrad(film, between, at.xy - vec2<f32>(0.0, goes * (1.0 - k)), (n + 1) % i32(FILM), dx, dy).rg;
    return mix(a, b, k);
}

@fragment
fn fragment(in: Seen) -> FragmentOutput {
    let kind = u32(in.at.w + 0.05);
    let one = u32(fract(in.at.w + 0.05) * 10.0);
    let dx = dpdx(in.at.xy);
    let dy = dpdy(in.at.xy);
    var color = vec3<f32>(0.0);
    var cover = in.own.x;
    if kind == FLAME {
        let s = flame(in.at.xyz, dx, dy);
        // Thin flames shine without hiding much.
        let hides = 0.35 + 0.60 * s.y;
        let hot = s.x * in.own.y;
        // (A heat camera sees how hot it is, not what color it has.)
        color = mix(glowing(hot), vec3<f32>(BURNING * mix(0.3, 1.0, smoothstep(0.0, 0.5, hot))), air.now.w) / hides;
        cover *= s.y * hides;
    } else if kind == SPARK {
        color = mix(mix(vec3<f32>(6.0, 2.6, 0.5), vec3<f32>(2.5, 0.35, 0.03), in.at.z), vec3<f32>(BURNING), air.now.w);
        cover *= 1.0 - smoothstep(0.3, 1.0, length(in.at.xy));
    } else if kind == PUFF {
        let k = in.at.z * f32(AGES - 1);
        let n = i32(one) * AGES + i32(min(floor(k), f32(AGES - 2)));
        let w = k - min(floor(k), f32(AGES - 2));
        let s = mix(textureSampleGrad(puffs, between, in.at.xy, n, dx, dy).rg, textureSampleGrad(puffs, between, in.at.xy, n + 1, dx, dy).rg, w);
        let lean = mix(textureSampleGrad(puffs_lit, between, in.at.xy, n, dx, dy).rg, textureSampleGrad(puffs_lit, between, in.at.xy, n + 1, dx, dy).rg, w) * 2.0 - 1.0;
        // How much light from there gets to what is seen of it. (Toward the eye
        // is the side one sees.)
        let sides = vec3<f32>(lean, 0.30 * s.x - 0.09);
        let sunlit = max(s.y + dot(sides, in.sun), 0.0);
        let skylit = max(s.y + dot(sides, in.up), 0.0);
        let firelit = max(s.y - dot(sides, in.up), 0.0);
        color = mix(0.05, 0.95, in.own.y) * (air.sunlight.rgb * sunlit + air.skylight.rgb * skylit + vec3<f32>(2.6, 0.62, 0.06) * firelit * in.own.z);
        cover *= s.x;
    } else {
        // Going by at some 24 m a second, torn into streaks, then into drops.
        let past = in.at.y - air.now.x * 24.0;
        let sheet = f32(one);
        let torn = ripple(vec2<f32>(past * 0.8, in.at.x * 2.0 + sheet * 7.0)) * 0.55 + ripple(vec2<f32>(past * 3.1, in.at.x * 5.0 + sheet * 13.0)) * 0.45;
        let breaks = smoothstep(0.05, 0.75, in.at.z) * select(1.0, 0.75, one == 0u);
        let middle = 1.0 - in.at.x * in.at.x;
        // Before it breaks up it is a rope of threads, clear in between, its
        // skin ragged from the first meter on.
        let threads = ripple(vec2<f32>(past * 0.6, in.at.x * 3.5 + sheet * 5.0)) * 0.6 + ripple(vec2<f32>(past * 2.3, in.at.x * 8.0 + sheet * 11.0)) * 0.4;
        let rope = mix(0.45, 1.0, smoothstep(0.25, 0.70, threads)) * smoothstep(0.0, 0.35, middle - 0.55 * (1.0 - threads) * smoothstep(0.2, 2.5, in.at.y));
        cover *= mix(rope, middle * smoothstep(0.38, 0.85, torn), breaks) * mix(0.85, select(0.42, 0.7, one == 0u), breaks);
        // Drops light up against the sun; a thread is darker than its edge.
        let against = pow(max(-dot(in.sun, in.up), 0.0), 6.0);
        color = (air.skylight.rgb * 0.95 + air.sunlight.rgb * (0.45 + 1.6 * against)) * mix(mix(0.55, 1.15, threads), 1.0, breaks) + vec3<f32>(1.2, 0.35, 0.05) * in.own.z;
        color = mix(color, vec3<f32>(COLD), air.now.w);
    }
#ifdef DEPTH_PREPASS
    // Where it stands in something solid it gives way instead of being cut.
    let behind = -depth_ndc_to_view_z(prepass_utils::prepass_depth(in.position, 0u));
    let here = -depth_ndc_to_view_z(in.position.z);
    cover *= clamp((behind - here) / max(in.own.w, 0.01), 0.0, 1.0);
#endif
    if cover <= 0.004 {
        discard;
    }
    var seen = pbr_types::pbr_input_new();
    seen.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT | pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_BLEND;
    seen.world_position = vec4<f32>(in.world, 1.0);
    seen.frag_coord = in.position;
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(seen, vec4<f32>(color, min(cover, 1.0)));
    return out;
}
