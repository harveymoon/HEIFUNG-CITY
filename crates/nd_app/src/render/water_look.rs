//! [r15-water] The water's surface: a small extension of the standard
//! material for the water sheet (`nd_procgen::terrain::build_water`) and the
//! far water.
//!
//! The sheet was a flat vertex-coloured plane at alpha 0.86, its shading
//! stepping from cell to cell. Now, all in the fragment shader:
//! - ripples and waves as a normal (a few wind waves plus fine chop, rivers'
//!   chop carried down along their current, `uv` = the current in m/s);
//! - how deep the water is under each pixel, from the depth prepass where
//!   the camera has one (the ground behind the sheet), else from the
//!   distance to the shore (`uv_b.x`): clear and pale in the shallows,
//!   murky and dark in deep water;
//! - a lap of foam where the water meets anything it washes against;
//! - the sky reflected (its zenith, horizon and the city's glow band from
//!   `sky::SkyLook`, the sun's glint), and at night streaks of coloured
//!   light broken up by the ripples, as neon smears across a harbour.
//!
//! Frozen water (`uv_b.y`, or the ice's alpha) keeps its flat, still look.
//! No texture is sampled: nothing repeats on a grid.
//!
//! [r43-surf] Off an open coast the swell comes ashore and breaks
//! (`coast_look`), the shallows are clear over the sea floor, and by the
//! camera the water is a fine mesh that stands up with the waves (the vertex
//! shader here).
//!
//! [r18-water] Open water far from any shore (the sea, a wide lake; the
//! far water past the map) is choppier: more and shorter waves, rougher,
//! with whitecaps scattered over it, all the more in a wind; harbours,
//! rivers and canals stay calm. The reflections are weighed by the view
//! angle: looking straight down the water shows little of the sky and the
//! neon smears fade out (they come with the grazing view, as on real
//! water), and at night they are toned down. Every boat under way leaves
//! a wake (`boats::wakes`, up to `MAX_WAKES` nearest the camera): the V of
//! the Kelvin wedge with its feathered wave lines, the transverse waves
//! inside it and a churned foam trail astern, fading with distance behind.

use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::{Shader, ShaderRef};

use super::sky::SkyLook;

pub(super) const WATER_SHADER: Handle<Shader> = uuid_handle!("3b7e1c52-8a94-4f0d-b6e2-71c95a0d4e18");

const WATER_SHADER_SRC: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    mesh_functions,
    mesh_view_bindings::{view, globals},
    view_transformations::{depth_ndc_to_view_z, position_world_to_clip},
}
#ifdef DEPTH_PREPASS
#import bevy_pbr::prepass_utils::prepass_depth
#endif

//#coast
// x: seconds (wrapped), y: night 0..1, z: wave strength (wind), w: wakes.
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> water_clock: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> water_zenith: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<uniform> water_horizon: vec4<f32>;
// rgb: the glow band, w: its height.
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var<uniform> water_glow: vec4<f32>;
// xyz: toward the sun or moon, w: daylight.
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var<uniform> water_sun: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var<uniform> water_glare: vec4<f32>;
// [r18-water] Two per boat under way: (x, z, dir x, dir z), (speed m/s,
// length, beam, unused).
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var<uniform> water_wakes: array<vec4<f32>, 96>;

fn wh(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(vec2<i32>(p) + vec2<i32>(1048576));
    var h = q.x * 1664525u + q.y * 1013904223u + 374761393u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    return f32(h) * (1.0 / 4294967295.0);
}

// Value noise and its gradient.
fn vnoise(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let a = wh(i);
    let b = wh(i + vec2(1.0, 0.0));
    let c = wh(i + vec2(0.0, 1.0));
    let d = wh(i + vec2(1.0, 1.0));
    let k = a - b - c + d;
    let v = a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y;
    return vec3(v, du * vec2(b - a + k * u.y, c - a + k * u.x));
}

// The slope of the water surface (dh/dx, dh/dz) at p. `open` 0..1: how
// far out on open water (choppier), 0 in a harbour or on a river.
fn water_slope(p: vec2<f32>, flow: vec2<f32>, t: f32, calm: f32, open: f32) -> vec2<f32> {
    var g = vec2(0.0);
    // Wind waves: a few trains of sines, each at its deep-water speed; out
    // on open water higher, and two short trains more.
    let dirs = array<vec2<f32>, 6>(vec2(0.8, 0.6), vec2(0.96, -0.28), vec2(0.34, 0.94), vec2(-0.55, 0.83), vec2(0.71, 0.71), vec2(0.99, 0.12));
    let lens = array<f32, 6>(11.0, 6.3, 3.7, 2.1, 1.35, 0.85);
    for (var i = 0; i < 6; i = i + 1) {
        let k = 6.2831853 / lens[i];
        let w = sqrt(9.81 * k);
        let steep = select(1.0 + 0.9 * open, 2.4 * open, i >= 4);
        let amp = lens[i] * 0.010 * calm * steep;
        g += dirs[i] * (amp * k * cos(dot(dirs[i], p) * k - w * t + f32(i) * 1.7));
    }
    // Chop, carried by the current; rougher out on open water.
    let q = p - flow * t;
    let n1 = vnoise(q * 0.55 + vec2(t * 0.11, t * 0.07));
    let n2 = vnoise(q * 1.9 - vec2(t * 0.23, -t * 0.17));
    g += n1.yz * 0.55 * 0.16 * (1.0 + 0.8 * open) + n2.yz * 1.9 * 0.05 * (1.0 + 1.6 * open * calm);
    // A river's ripples streak along its course.
    let speed = length(flow);
    if speed > 0.05 {
        let fd = flow / speed;
        let sd = vec2(-fd.y, fd.x);
        let s = vec2(dot(q, fd) * 0.35, dot(q, sd) * 1.4);
        let n3 = vnoise(s + vec2(0.0, t * 0.2));
        g += (fd * n3.y * 0.35 + sd * n3.z * 1.4) * 0.06 * min(speed, 2.0);
    }
    return g;
}

// [r18-water] The wakes of the boats under way at p: (foam, slope x, slope z).
fn wakes_at(p: vec2<f32>, t: f32) -> vec3<f32> {
    var foam = 0.0;
    var g = vec2(0.0);
    let n = i32(water_clock.w);
    for (var i = 0; i < n; i = i + 1) {
        let a = water_wakes[2 * i];
        let b = water_wakes[2 * i + 1];
        let speed = b.x;
        let len = b.y;
        let beam = b.z;
        let reach = clamp(speed * 9.0, 15.0, 180.0);
        let rel = p - a.xy;
        if dot(rel, rel) > (reach + len) * (reach + len) {
            continue;
        }
        let dir = a.zw;
        let side = vec2(-dir.y, dir.x);
        // Metres astern of the stern, and out to the side.
        let back = -dot(rel, dir) - len * 0.5;
        let across = dot(rel, side);
        let ax = abs(across);
        if back < -len * 0.7 {
            continue;
        }
        let age = clamp(back / reach, 0.0, 1.0);
        let fade = (1.0 - age) * (1.0 - age);
        let strength = clamp(speed / 7.0, 0.12, 1.0);
        let bk = max(back, 0.0);
        // The Kelvin wedge's arms, 19.5 degrees off the stern quarters,
        // their wave lines feathered along them.
        let arm_x = beam * 0.5 + bk * 0.354;
        let d = ax - arm_x;
        let wd = 0.45 + bk * 0.022;
        let arm = exp(-d * d / (wd * wd)) * fade * smoothstep(-len * 0.7, -len * 0.3, back);
        // Fine feathered wave lines along the arm (a metre or two apart),
        // their foam only near the boat, broken by noise.
        let k = 6.2831853 / clamp(0.4 + speed * 0.12, 1.0, 2.6);
        let ph = (bk * 0.94 + ax * 0.34) * k - t * 2.6;
        let brk = vnoise(p * 1.7 + dir * t).x;
        let near_stern = exp(-bk / (6.0 + speed * 0.9));
        foam += arm * strength * near_stern * (0.35 + 0.4 * (0.5 + 0.5 * sin(ph))) * (0.55 + 0.6 * brk);
        g += side * sign(across) * arm * strength * cos(ph) * 0.35;
        // The transverse waves inside the V.
        if ax < arm_x && back > 0.0 {
            let kt = 9.81 / max(speed * speed, 2.0);
            g += dir * sin(bk * kt) * 0.16 * strength * fade * (1.0 - ax / max(arm_x, 0.1));
        }
        // The churned wash right astern: a turbulent strip of foam.
        let ww = beam * 0.38 + bk * 0.04;
        let tail = clamp(1.0 - back / (reach * 0.45), 0.0, 1.0);
        let wash = exp(-across * across / (ww * ww)) * tail * tail * smoothstep(-len * 0.5, 0.0, back);
        let nn = vnoise(p * 1.1 - dir * t * 1.4 + vec2(f32(i) * 7.1));
        foam += wash * strength * (0.3 + 0.75 * nn.x);
        g += nn.yz * wash * 0.12;
        // The bow wave curling off either side of the stem.
        let fwd = dot(rel, dir) - len * 0.5;
        if fwd > -len * 0.35 && fwd < 2.0 {
            let bw = exp(-(ax - beam * 0.55) * (ax - beam * 0.55) / 0.5);
            foam += bw * strength * 0.5 * smoothstep(2.0, -len * 0.1, fwd);
        }
    }
    return vec3(min(foam, 1.0), g);
}

// [r43-surf] Is p in the fine mesh's part of the water: by the camera,
// off an open coast? The sheet leaves it out, the fine mesh draws only it.
fn in_fine(p: vec2<f32>, c: vec4<f32>) -> bool {
    let q = abs(p - coast.fine.xy);
    return coast.fine.w > 0.5 && max(q.x, q.y) < coast.fine.z - 1.0 && c.z > 0.02 && c.y > 0.25 && -(c.x + c.y) < 128.0;
}

// The swell off this stretch of coast, meters.
fn swell_at(c: vec4<f32>) -> f32 {
    return coast.sea.x * c.z * smoothstep(0.25, 3.0, c.y);
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let model = mesh_functions::get_world_from_local(v.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(model, vec4(v.position, 1.0));
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
#ifdef VERTEX_UVS_A
    out.uv = v.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = v.uv_b;
    // [r43-surf] The fine mesh stands up with the waves.
    if v.uv_b.y > 1.5 {
        let p = out.world_position.xz;
        let c = coast_at(p);
        let s = -(c.x + c.y);
        if c.z > 0.02 && c.y > 0.25 && s > -4.0 {
            let q = abs(p - coast.fine.xy);
            let rim = 1.0 - smoothstep(coast.fine.z - 26.0, coast.fine.z - 4.0, max(q.x, q.y));
            let f = surf_at(s, p + coast_up(p) * s, swell_at(c), globals.time, 0.0);
            out.world_position.y += f.height * rim;
        }
    }
#endif
#ifdef VERTEX_COLORS
    out.color = v.color;
#endif
    out.position = position_world_to_clip(out.world_position.xyz);
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = v.instance_index;
#endif
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let px = length(fwidth(in.world_position.xz)) * 0.7;
    let c = coast_at(in.world_position.xz);
    var is_fine = false;
#ifdef VERTEX_UVS_B
    is_fine = in.uv_b.y > 1.5;
#endif
    if in_fine(in.world_position.xz, c) != is_fine {
        discard;
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let t = water_clock.x;
    let night = water_clock.y;
    let p = in.world_position.xz;
    let base = pbr_input.material.base_color;
    var flow = vec2(0.0);
    // [r18-water] The far water (no shore distance) is the open sea.
    var shore = -400.0;
    var frozen = base.a > 0.93;
#ifdef VERTEX_UVS_B
    flow = in.uv;
    shore = in.uv_b.x;
    shore = select(shore, c.x, is_fine);
    frozen = frozen || (in.uv_b.y > 0.5 && !is_fine);
#endif
    let to_eye = view.world_position - in.world_position.xyz;
    let dist = length(to_eye);
    let V = to_eye / max(dist, 1e-3);

    // How deep the water is under this pixel.
    // (Without the depth picture, on Low: as the coast's map has it.)
    var thick = select(clamp(-shore, 0.0, 40.0) * 0.3 + 0.4, coast_depth(-(c.x + c.y), c.y), coast.map.z > 0.5 && c.y > 0.5);
#ifdef DEPTH_PREPASS
    let raw = prepass_depth(in.position, 0u);
    if raw > 0.0 {
        let along = max(depth_ndc_to_view_z(in.position.z) - depth_ndc_to_view_z(raw), 0.0);
        thick = along * max(V.y, 0.08);
    } else {
        thick = 60.0;
    }
#endif

    // [r18-water] How far out on open water: away from every shore and
    // still (a river's or canal's current keeps it calm).
    let open = smoothstep(35.0, 260.0, -shore) * (1.0 - smoothstep(0.05, 0.5, length(flow))) * mix(0.25, 1.0, c.z);
    // [r43-surf] The surf: meters out from the drawn waterline, and the
    // wave there.
    let s = -(c.x + c.y);
    let swell = swell_at(c);
    let ashore = coast_up(p);
    var surf: Surf;
    let in_surf = !frozen && swell > 0.02 && s > -14.0 && s < 126.0;
    // The ripples, fading with distance so they never shimmer (open water's
    // further out: its waves are bigger); the wakes on top.
    var N = vec3(0.0, 1.0, 0.0);
    var wake = vec3(0.0);
    if !frozen {
        let fade = 1.0 / (1.0 + dist / (220.0 + 380.0 * open));
        var g = water_slope(p, flow, t, water_clock.z, open) * fade;
        if water_clock.w > 0.5 && dist < 1400.0 {
            wake = wakes_at(p, t);
            g += wake.yz * (1.0 / (1.0 + dist / 400.0));
        }
        if in_surf {
            let rag = 0.75 * (c_noise(p * 0.55) - 0.5) + 0.45 * (c_noise(c_turn(p) * 1.9) - 0.5);
            surf = surf_at(s, p + ashore * s, swell, t, rag * (1.0 - smoothstep(0.8, 3.0, px)));
            g += ashore * clamp(surf.slope, -1.1, 1.1) * (1.0 / (1.0 + dist / 1100.0));
            // Broken water is rough.
            g += (vec2(c_noise(p * 2.3), c_noise(p * 2.3 + 40.0)) - 0.5) * 1.1 * max(surf.white, surf.lace * 0.5) * (1.0 - smoothstep(0.2, 1.0, px));
        }
        N = normalize(vec3(-g.x, 1.0, -g.y));
    }
    pbr_input.N = N;
    pbr_input.V = V;

    var rgb = base.rgb;
    var alpha = base.a;
    var foam = 0.0;
    if !frozen {
        // [r43-surf] Clear over the shallows, so the sea floor shows, then
        // turquoise, green and the blue of the deep, by how much water the
        // light goes through and how clear it is here.
        // (Past the shelf the bed falls away faster than the ground's coarse
        // mesh does.)
        // (The map's distance: one field over the near and the far sheet. Past
        // the map, the sheet's own.)
        let off = -mix(c.x, shore, max(1.0 - coast.map.z, smoothstep(-60.0, 0.0, max(abs(p.x), abs(p.y)) - coast.map.x)));
        let deeper = mix(thick, 60.0, smoothstep(30.0, 95.0, off) * smoothstep(30.0, 95.0, off));
        let murk = 1.0 - exp(-deeper * coast.sea.z * 1.25);
        let body = 1.0 - exp(-deeper * 0.42);
        let blue = smoothstep(25.0, 130.0, off) * 0.94;
        let green = mix(coast.shallow.rgb, coast.deep.rgb, 0.62) * vec3(0.8, 1.12, 0.92);
        rgb = mix(coast.shallow.rgb * 0.62, green, smoothstep(0.1, 0.72, body));
        rgb = mix(rgb, coast.deep.rgb * vec3(0.5, 0.62, 0.8), max(smoothstep(0.6, 0.97, body) * 0.75, blue));
        alpha = mix(0.06, 0.96, murk);
        // Foam lapping at whatever the water washes against: a thin edge on
        // sand, a slap on a wall, a quay or a pile.
        let n = vnoise(p * 0.9 + vec2(t * 0.25, -t * 0.18)).x;
        let wall = 1.0 - smoothstep(6.0, 22.0, c.w);
        let slap = wall * (0.35 + 0.65 * c.z) * (0.4 + 0.6 * coast.sea.y) * pow(0.5 + 0.5 * sin(t * 0.84 + n * 5.0 + dot(p, vec2(0.13, 0.09))), 3.0);
        let edge = 1.0 - smoothstep(0.0, (0.22 + 0.18 * n) * mix(1.0, 0.3, smoothstep(1.0, 4.0, c.y)) + 0.9 * slap, thick);
        let lap = 0.5 + 0.5 * sin(thick * 16.0 - t * 1.7 + n * 4.0);
        foam = edge * (0.45 + 0.55 * lap) * smoothstep(0.25, 0.65, n + 0.3 * edge + 0.3 * slap);
        // (A pond's or a river's edge hardly foams.)
        foam *= mix(0.3, 1.0, max(smoothstep(0.0, 0.3, c.z), slap));
        rgb = mix(rgb, vec3(0.7, 0.75, 0.76), foam * 0.6);
        alpha = max(alpha, foam * 0.75);
        // The breakers: a smooth dark face the light comes green through, a
        // torn white crest, lace left lying behind.
        if in_surf {
            // (Over deep water no greener than a shade off the water around it.)
            let face = mix(mix(green, coast.shallow.rgb, 0.3) * 0.75, rgb * vec3(0.8, 1.2, 1.05), 0.8 * smoothstep(0.03, 0.75, blue));
            rgb = mix(rgb, face, surf.face * 0.7);
            alpha = max(alpha, surf.face * 0.88);
            let torn = 0.62 + 0.38 * smoothstep(0.25, 0.6, c_noise(p * 1.7) * 0.6 + c_noise(c_turn(p) * 4.3) * 0.4);
            let froth = c_noise(p * 6.0) * 0.5 + c_noise(c_turn(p) * 17.0) * 0.5;
            let crest = surf.white * mix(torn, 0.85, smoothstep(0.8, 2.5, px)) * mix(1.0, 0.62 + 0.55 * froth, 1.0 - smoothstep(0.03, 0.2, px));
            let lace = surf_lace(p, surf.lace, px) * 0.85;
            let w = clamp(max(crest, lace), 0.0, 1.0);
            rgb = mix(rgb, vec3(0.74, 0.79, 0.8) * mix(0.8, 1.0, crest), w * 0.92);
            alpha = max(alpha, w * 0.95);
            foam = max(foam, w);
        }
        // [r18-water] Whitecaps scattered over open water, more in a wind:
        // short-lived flecks where two noises crest together.
        let wind = clamp(water_clock.z - 0.6, 0.0, 1.0);
        // On the crests of the wind waves (their height, not slope), where
        // a slow, coarse noise says this patch is breaking; the foam torn
        // into streaks by finer noise on rotated axes (no grid shows).
        var h = 0.0;
        let wd = array<vec2<f32>, 3>(vec2(0.8, 0.6), vec2(0.96, -0.28), vec2(0.34, 0.94));
        let wl = array<f32, 3>(11.0, 6.3, 3.7);
        for (var i = 0; i < 3; i = i + 1) {
            let k = 6.2831853 / wl[i];
            h += sin(dot(wd[i], p) * k - sqrt(9.81 * k) * t + f32(i) * 1.7) * (0.5 - 0.1 * f32(i));
        }
        let crest = smoothstep(0.45, 0.95, h);
        let r1 = vec2(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8);
        let gate = smoothstep(0.6 - 0.1 * wind, 0.85, vnoise(r1 * 0.045 + vec2(t * 0.04, -t * 0.03)).x);
        let r2 = vec2(p.x * 0.28 + p.y * 0.96, -p.x * 0.96 + p.y * 0.28);
        let tear = vnoise(r2 * vec2(0.9, 2.6) + vec2(t * 0.35, 0.0)).x * 0.65 + vnoise(r1 * 3.3 - vec2(0.0, t * 0.5)).x * 0.35;
        let cap = crest * gate * smoothstep(0.45, 0.8, tear) * open * (0.45 + 0.8 * wind) * (1.0 - smoothstep(300.0, 1100.0, dist));
        // The wakes' foam.
        let wf = wake.x * (1.0 - smoothstep(500.0, 1400.0, dist));
        let white = clamp(cap + wf, 0.0, 1.0);
        rgb = mix(rgb, vec3(0.82, 0.86, 0.88), white * 0.7);
        alpha = max(alpha, white * 0.8);
        foam = max(foam, white);
        // [r43-surf] Foam does not shine.
        pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.85, foam);
        // Open water is less glassy.
        pbr_input.material.perceptual_roughness = pbr_input.material.perceptual_roughness + 0.1 * open;
    }
    // [r18-water] At night, looking down, the lamps' highlights spread and
    // dim (a rougher sheen) rather than stand as hard mirrors.
    let down = smoothstep(0.35, 0.9, V.y);
    pbr_input.material.perceptual_roughness = pbr_input.material.perceptual_roughness + 0.14 * night * down;
    pbr_input.material.base_color = vec4(rgb, alpha);
    var color = apply_pbr_lighting(pbr_input);

    // The sky, mirrored: zenith to horizon, the glow band low down, the
    // sun's (or moon's) glint.
    let R = reflect(-V, N);
    let up = clamp(R.y, 0.0, 1.0);
    var sky = mix(water_horizon.rgb, water_zenith.rgb, sqrt(up));
    sky += water_glow.rgb * (1.0 - smoothstep(0.0, max(water_glow.w, 0.02), up));
    sky += water_glare.rgb * pow(max(dot(R, water_sun.xyz), 0.0), 220.0) * 4.0;
    let fres = 0.02 + 0.98 * pow(1.0 - max(dot(N, V), 0.0), 5.0);
    // [r18-water] Toned down at night (the sky's glow mirrored less).
    var refl = sky * fres * select(0.5, 0.25, frozen) * (1.0 - 0.35 * night) * (1.0 - 0.9 * foam);
    // At night, the city's neon smeared across the water: streaks toward
    // the eye, broken up by the ripples.
    if night > 0.02 && !frozen {
        // Columns of light running toward the eye (as a lit window or a
        // sign across the water draws one), wavering with the ripples.
        let toward = normalize(view.world_position.xz - p);
        let side = vec2(-toward.y, toward.x);
        let a = dot(p, side);
        let b = dot(p, toward);
        let col = 0.5 + 0.5 * sin(a * 0.21 + 2.5 * sin(a * 0.047) + N.x * 6.0 + N.z * 4.0);
        let streak = pow(col, 14.0) * (0.55 + 0.45 * sin(b * 0.9 - t * 0.8 + N.z * 8.0));
        let hue = 0.5 + 0.5 * sin(a * 0.013 + 1.3);
        let neon = mix(vec3(1.0, 0.15, 0.6), vec3(0.1, 0.75, 1.0), hue);
        let near = 1.0 - smoothstep(250.0, 900.0, dist);
        // [r18-water] By the view angle: a reflection is a grazing-angle
        // thing. Looking straight down there are no smears (they were
        // drawn as spokes round the point under the eye), at a low angle
        // they shimmer as before; weaker over all.
        // Far out on open water there is no city to mirror.
        let graze = (1.0 - smoothstep(0.22, 0.62, V.y)) * (1.0 - 0.75 * open);
        refl += mix(water_glow.rgb * 2.0, neon, 0.6) * streak * night * near * graze * mix(0.25, 1.0, fres) * 0.3;
    }
    color = vec4(color.rgb + refl * color.a, color.a);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, color);
    return out;
}
"#;

/// The water's material: the standard one (vertex colours, blended) plus
/// the surface above.
pub(super) type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterSurface>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct WaterSurface {
    /// x: seconds (wrapped); y: night 0..1; z: wave strength.
    #[uniform(100)]
    pub clock: Vec4,
    #[uniform(101)]
    pub zenith: Vec4,
    #[uniform(102)]
    pub horizon: Vec4,
    /// rgb: the glow band; w: its height.
    #[uniform(103)]
    pub glow: Vec4,
    /// xyz: toward the sun or moon; w: daylight.
    #[uniform(104)]
    pub sun: Vec4,
    #[uniform(105)]
    pub glare: Vec4,
    /// [r18-water] The wakes: two vec4 per boat under way (see the shader).
    #[uniform(106)]
    pub wakes: [Vec4; MAX_WAKES * 2],
    /// [r43-surf] The drawn coast (`coast_look`).
    #[texture(107)]
    #[sampler(108)]
    pub coast_map: Handle<Image>,
    #[uniform(109)]
    pub coast: super::coast_look::CoastParams,
}

/// [r18-water] Boats whose wakes the water draws, the nearest the camera.
pub(super) const MAX_WAKES: usize = 48;

impl Default for WaterSurface {
    fn default() -> Self {
        Self { clock: Vec4::ZERO, zenith: Vec4::ZERO, horizon: Vec4::ZERO, glow: Vec4::ZERO, sun: Vec4::ZERO, glare: Vec4::ZERO, wakes: [Vec4::ZERO; MAX_WAKES * 2], coast_map: Handle::default(), coast: Default::default() }
    }
}

impl MaterialExtension for WaterSurface {
    fn vertex_shader() -> ShaderRef {
        WATER_SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        WATER_SHADER.into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

pub(super) fn add_water_shader(mut shaders: ResMut<Assets<Shader>>) {
    // `ND_WATER_SHADER=<file.wgsl>`: the surface from a file instead, for
    // tuning the look without a rebuild (a restart picks it up).
    let src = std::env::var("ND_WATER_SHADER").ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_else(|| WATER_SHADER_SRC.to_string());
    // [r43-surf] The coast and its waves, after the imports.
    let src = src.replacen("//#coast", &super::coast_look::coast_wgsl(107), 1);
    let _ = shaders.insert(WATER_SHADER.id(), Shader::from_wgsl(src, "nd_app/water_surface.wgsl"));
}

/// The one water material, shared by the sheet and the far water.
#[derive(Resource, Default)]
pub(super) struct WaterLook {
    pub mat: Option<Handle<WaterMaterial>>,
}

impl WaterLook {
    pub(super) fn material(&mut self, materials: &mut Assets<WaterMaterial>) -> Handle<WaterMaterial> {
        self.mat
            .get_or_insert_with(|| {
                materials.add(WaterMaterial {
                    base: StandardMaterial { base_color: Color::WHITE, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.08, reflectance: 0.35, metallic: 0.0, ..default() },
                    extension: WaterSurface { clock: Vec4::new(0.0, 0.0, 1.0, 0.0), ..default() },
                })
            })
            .clone()
    }
}

/// Every frame: the waves' clock, and the sky the water mirrors.
/// [r18-water] The wind's strength and the boats' wakes too.
pub(super) fn sync_water_look(time: Res<Time>, sky: Res<SkyLook>, look: Res<WaterLook>, sim: Res<crate::sim::Sim>, cams: Query<&GlobalTransform, With<Camera3d>>, mut materials: ResMut<Assets<WaterMaterial>>) {
    let _t = crate::frame_stats::span("sync_water_look");
    let Some(h) = &look.mat else { return };
    let eye = cams.iter().next().map_or(nd_sim::Vec2::ZERO, |g| nd_sim::Vec2::new(g.translation().x, g.translation().z));
    let wakes = super::boats::wakes(&sim.world, sim.frac(), eye, MAX_WAKES);
    let Some(mut m) = materials.get_mut(h) else { return };
    let v3 = |c: [f32; 3], w: f32| Vec4::new(c[0], c[1], c[2], w);
    let e = &mut m.extension;
    // The waves stand higher in a wind (0.75 in a calm, 1.5 in a gale).
    let wind = sim.world.weather.wind.clamp(0.0, 1.0);
    for (i, k) in wakes.iter().enumerate() {
        e.wakes[i * 2] = Vec4::new(k.at.x, k.at.y, k.dir.x, k.dir.y);
        e.wakes[i * 2 + 1] = Vec4::new(k.speed, k.len, k.beam, 0.0);
    }
    e.clock = Vec4::new(time.elapsed_secs_wrapped() % 3600.0, (1.0 - sky.daylight).clamp(0.0, 1.0), 0.75 + 0.75 * wind, wakes.len() as f32);
    e.zenith = v3(sky.zenith, 0.0);
    e.horizon = v3(sky.horizon, 0.0);
    e.glow = v3(sky.glow, sky.glow_height);
    e.sun = Vec4::new(sky.sun_dir.x, sky.sun_dir.y, sky.sun_dir.z, sky.daylight);
    e.glare = v3(sky.sun_glare, 0.0);
}
