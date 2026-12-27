// [r45-people] What people are made of: cloth and what is sewn on it, skin, a
// face, eyes, hair, leather. Four parts, parted by the lines of marks: what
// is taken from the engine, hair's strands (the prepass needs them too, to
// leave the same ones out), the surfaces (a test validates these two by
// themselves), and the entry point.
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::lights,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}
#ifdef VISIBILITY_RANGE_DITHER
#import bevy_pbr::pbr_functions::visibility_range_dither
#endif
// ---- hair ----
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var cloth_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var cloth_normal: texture_2d_array<f32>;

// Which of its pictures hair of a kind (`person::Stuff`) has; 0: not hair.
fn hair_layer(kind: u32) -> u32 {
    return select(0u, 10u, kind == 3u) + select(0u, 11u, kind == 7u) + select(0u, 12u, kind == 8u);
}

// Six centimeters of strands: how they lean across, how high each lies.
fn strands(layer: u32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec2<f32> {
    return textureSampleGrad(cloth_normal, cloth_sampler, uv * 16.0, layer, dx * 16.0, dy * 16.0).xy;
}

// How much hair is at a place: what its vertices say, and a loose lock (its u
// lies around 4, `LOCK_AT` in tools/people/hair.py) thins out to both edges.
fn hair_there(u: f32, alpha: f32) -> f32 {
    return alpha * select(1.0, smoothstep(0.009, 0.003, abs(u - 4.0)), u > 3.5);
}

// Where hair thins out (`there` under 1) the lowest strands go first.
fn no_hair(high: f32, there: f32) -> bool {
    return high < 1.0 - smoothstep(0.02, 0.85, there);
}
// ---- surfaces ----
struct People {
    // x: night (0..1), or below 0 for those in a cabin; yzw: what someone
    // marked glows in.
    look: vec4<f32>,
    // The street's light at night (`street_lit.rs`).
    lit: StreetLit,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> people: People;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var street_lit: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var street_between: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var cloth_color: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var face_marks: texture_2d_array<f32>;

struct PersonSurface {
    base: vec3<f32>,
    rough: f32,
    metal: f32,
    refl: f32,
    glow: f32,
    // The way the surface leans, along u and v.
    lean: vec2<f32>,
}

// What a vertex says: `kind` (`person::Stuff`), its color and alpha, texture
// coordinates (and how they change from pixel to pixel), the four numbers of
// its look; how squarely we look at it (`ndv`) and the sun stands on it.
struct Spot {
    kind: u32,
    color: vec4<f32>,
    uv: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    look: vec4<f32>,
    ndv: f32,
    sun: f32,
}

// How many meters of cloth a pixel covers: nothing finer is drawn.
var<private> px: f32;
// How long a meter of cloth is here, along u and v: cloth coordinates go
// around the body evenly, but a coat stands off it.
var<private> stretch: vec2<f32>;

// The second color of a look: six bits a channel, square rooted.
fn second_color(packed: f32) -> vec3<f32> {
    let n = u32(packed + 0.5);
    let c = vec3<f32>(f32((n >> 12u) & 63u), f32((n >> 6u) & 63u), f32(n & 63u)) / 63.0;
    return c * c;
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.547);
}

// ── lines and shapes, as much of them as a pixel sees ───────────────────────

// How much of a pixel a line `half` wide to each side covers, `d` beside it.
fn line(d: f32, half: f32) -> f32 {
    return clamp(half + 0.5 * px - abs(d), 0.0, min(2.0 * half, px)) / px;
}

// Stripes `period` apart, `share` of it wide.
fn stripes(at: f32, period: f32, share: f32) -> f32 {
    let d = (fract(at / period) - 0.5) * period;
    return mix(line(d, share * period * 0.5), share, smoothstep(0.35, 0.8, px / period));
}

fn disc(p: vec2<f32>, r: f32) -> f32 {
    return clamp((r - length(p)) / px + 0.5, 0.0, 1.0) * min(1.0, 3.0 * r * r / (px * px));
}

fn block(p: vec2<f32>, half: vec2<f32>) -> f32 {
    return line(p.x, half.x) * line(p.y, half.y);
}

// ── what is sewn on ─────────────────────────────────────────────────────────

// The way cloth leans at its seams, how dark it is in them, and how much of a
// pixel is thread, a cord, a button or metal.
var<private> lean: vec2<f32>;
var<private> shade: f32;
var<private> thread: f32;
var<private> cord: f32;
var<private> button: f32;
var<private> metal: f32;

// A seam `d` beside this place; `g`: which way `d` grows.
fn seam(d: f32, g: vec2<f32>, wide: f32, deep: f32) {
    let w = max(wide, px * 0.75);
    let t = d / w;
    let e = exp(-t * t) * wide / w;
    lean -= g * (t * e * 2.3 * deep);
    shade *= 1.0 - 0.5 * deep * e;
}

// The edge of something laid on, which begins where `d` is 0.
fn edge(d: f32, g: vec2<f32>, high: f32) {
    let w = max(0.0016, px * 0.75);
    let t = d / w;
    let k = 0.0016 / w;
    lean -= g * (exp(-t * t) * high * k);
    shade *= 1.0 - 0.5 * high * exp(-(t + 0.9) * (t + 0.9)) * k;
}

// A row of stitches `d` beside this place, `along` it.
fn stitches(d: f32, along: f32) {
    thread = max(thread, line(d, 0.0005) * mix(1.0, line((fract(along / 0.0034) - 0.5) * 0.0034, 0.0012), step(px, 0.0015)));
}

fn two_stitches(d: f32, along: f32) {
    stitches(d, along);
    stitches(d - 0.005, along);
}

fn one_button(at: vec2<f32>, r: f32) {
    let p = at * stretch;
    let l = length(p);
    let c = disc(p, r);
    button = max(button, c);
    let away = p / max(l, 0.0001);
    edge(r - l, -away, 0.9 * step(l, r * 1.8));
    if (px < 0.0012) {
        let q = abs(abs(p) - vec2(r * 0.26));
        shade *= 1.0 - 0.7 * step(max(q.x, q.y), r * 0.10);
    }
}

// A pocket sewn on: the distance to its nearest edge (inside positive) and the
// way that grows.
fn into_box(p: vec2<f32>, half: vec2<f32>) -> vec3<f32> {
    let q = half - abs(p);
    if (q.x < q.y) { return vec3(q.x, -sign(p.x), 0.0); }
    return vec3(q.y, 0.0, -sign(p.y));
}

fn pocket(p: vec2<f32>, half: vec2<f32>, high: f32) {
    let b = into_box(p, half);
    edge(b.x, b.yz, high);
    if (b.x > 0.0) { stitches(b.x - 0.004, p.x + p.y); }
}

// A flap over a pocket, its lower edge pointed by `tip`.
fn flap(p: vec2<f32>, half: vec2<f32>, tip: f32) {
    let low = half.y - tip * abs(p.x) / half.x;
    let d = min(half.x - abs(p.x), min(low - p.y, p.y + half.y));
    if (p.y + half.y < 0.002) { seam(p.y + half.y, vec2(0.0, 1.0), 0.0014, 0.6 * step(abs(p.x), half.x)); return; }
    if (half.x - abs(p.x) < low - p.y) { edge(half.x - abs(p.x), vec2(-sign(p.x), 0.0), 0.9 * step(p.y, low)); }
    else { edge(low - p.y, vec2(0.0, -1.0), 1.0 * step(abs(p.x), half.x)); }
    if (d > 0.0) { stitches(d - 0.004, p.x + p.y); }
}

fn zipper(x: f32, v: f32) {
    seam(abs(x) - 0.0085, vec2(sign(x), 0.0), 0.0018, 0.8);
    metal = max(metal, line(x, 0.0026) * mix(0.75, 0.55 + 0.45 * step(0.5, fract(v / 0.003 + 0.5 * step(0.0, x))), step(px, 0.0012)));
    shade *= 1.0 - 0.35 * line(x, 0.0075);
}

// Where a sleeve is set in, as its own cloth counts.
fn armhole(x: f32) -> f32 {
    return -0.056 + 0.126 * smoothstep(0.02, 0.19, abs(x));
}

// How far down each garment's lower edge is (`Sewn` for the numbers).
const HEM = array<f32, 26>(0.0, 0.0235, 0.0, 0.0, 0.037, 0.090, 0.0505, 0.370, 0.781, 0.787, 0.0, 0.3435, 0.0505, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.787, 0.343, 0.3045, 0.0, 0.0);

// `chart`: 0 the torso, 1 and 2 the arms, 3 and 4 the legs; `x`, `v`: meters
// beside its middle and down it (`tools/people/cuts.py`, `_unwrap`); `rim`:
// how far the cloth's border is, up to 5 cm.
fn sew(kind: u32, chart: i32, x: f32, v: f32, rim: f32, phase: u32, wool: bool) {
    let side = abs(x) - 0.212;
    let back = 0.424 - abs(x);
    let out = vec2(sign(x), 0.0);
    let arm = chart == 1 || chart == 2;
    let left = vec2(x, v);
    // How far it is to the lower edge.
    let low = select(HEM[min(kind, 25u)], 0.128, arm && kind == 1u) - v;
    if (arm && (kind < 13u || kind == 20u)) {
        let a = v - armhole(x);
        seam(a, vec2(0.0, 1.0), 0.0016, 0.8);
        if (kind == 6u || kind == 12u) { stitches(a + 0.004, x); }
    }
    switch kind {
        case 1u: { // a T-shirt: the hems' double stitch
            stitches(low - 0.020, x);
            stitches(low - 0.025, x);
            if (v < -0.4) { stitches(rim - 0.022, x); }
        }
        case 2u: {
            if (chart == 0) { seam(side, out, 0.0014, 0.4); }
        }
        case 3u, 20u: { // a hoodie: its pouch, cords, some with a zipper
            if (chart == 0) {
                let wide = mix(0.088, 0.132, clamp((v + 0.190) / 0.075, 0.0, 1.0));
                let b = min((wide - abs(x)) * 0.86, v + 0.190);
                if (v > -0.196 && v < -0.045) {
                    let up = v + 0.190 < (wide - abs(x)) * 0.86;
                    edge(b, select(vec2(-sign(x) * 0.86, 0.5), vec2(0.0, 1.0), up), 1.1);
                    if (b > 0.0) { stitches(b - 0.006, v); }
                }
                let hang = 0.33 + 0.02 * f32(phase & 1u) * sign(x);
                let c = abs(x) - 0.031 - 0.004 * sin(v * 21.0);
                if (v > -0.52 && v < -hang + 0.012) {
                    let there = line(c, 0.0027);
                    if (v < -hang) { cord = max(cord, there); } else { metal = max(metal, there); }
                    lean += vec2(sign(x) * c / 0.0027, 0.0) * 0.7 * there;
                    shade *= 1.0 - 0.3 * line(c - 0.004, 0.0025);
                }
                if (kind == 20u) { zipper(x, v); }
            }
        }
        case 4u: { // a shirt: its front strip, buttons, a pocket
            if (chart == 0) {
                if (abs(x) < 0.04 && v < 0.05) {
                    seam(abs(x) - 0.0165, out, 0.0012, 0.55);
                    stitches(abs(x) - 0.0125, v);
                    one_button(vec2(x, (fract((v + 0.475) / 0.086) - 0.5) * 0.086), 0.0052);
                }
                if ((phase & 3u) != 0u) {
                    let p = left - vec2(0.092, -0.335);
                    flap(p + vec2(0.0, 0.0), vec2(0.052, 0.060), 0.014);
                    if (abs(p.x) < 0.052 && p.y > -0.060) { stitches(p.y + 0.042, x); }
                }
                if (back < 0.18) { seam(v + 0.470, vec2(0.0, 1.0), 0.0014, 0.7); stitches(v + 0.474, x); }
                seam(side, out, 0.0014, 0.4);
                stitches(low - 0.007, x);
            }
        }
        case 5u, 7u: { // a suit's jacket, a coat: the closing edge, buttons, flaps
            let long = kind == 7u;
            let closes = select(-0.175, -0.255, long);
            let double_ = long && (phase & 1u) == 1u;
            if (chart == 0) {
                if (v > closes && back > 0.2) {
                    // The left front lies over the right one, and swings away below.
                    let open = select(max(v + 0.03, 0.0), 0.0, long);
                    let at = select(0.018, 0.078, double_) - 4.5 * open * open;
                    let d = at - x;
                    edge(d, vec2(-1.0, 0.0), 1.2);
                    stitches(d - 0.006, v);
                    let first = select(-0.158, -0.232, long);
                    let step_ = select(0.105, 0.118, long);
                    let n = floor((v - first) / step_ + 0.5);
                    if (n >= 0.0 && n < select(2.0, 4.0, long)) {
                        let y = v - first - n * step_;
                        one_button(vec2(select(x, abs(x) - 0.052, double_), y), select(0.0078, 0.0105, long));
                    }
                }
                let low = select(-0.012, 0.050, long);
                let p = vec2(abs(x) - 0.150, v - low - 0.10 * (abs(x) - 0.150));
                if (back > 0.17) { flap(p, select(vec2(0.066, 0.024), vec2(0.078, 0.032), long), 0.0); }
                if (!long) {
                    let q = vec2(x - 0.092, v + 0.352 + 0.14 * (x - 0.092));
                    let b = into_box(q, vec2(0.046, 0.011));
                    edge(b.x, b.yz, 0.8);
                }
                seam(back, vec2(-sign(x), 0.0), 0.0016, select(0.35, 1.0, v > select(-0.03, 0.12, long)));
                if (v > -0.30 && v < low) { seam(abs(x) - 0.095, out, 0.0014, 0.25); }
            } else if (arm) {
                // Buttons at the cuff.
                let y = v - select(0.415, 0.425, long);
                if (y > -0.01 && y < 0.05) { one_button(vec2(x + 0.092, (fract(y / 0.015) - 0.5) * 0.015), 0.0052); }
                seam(x + 0.105, vec2(1.0, 0.0), 0.0014, 0.4);
            }
        }
        case 6u: { // a jacket with a zipper
            if (chart == 0) {
                if (back > 0.2) {
                    zipper(x, v);
                    stitches(abs(x) - 0.017, v);
                    flap(vec2(abs(x) - 0.112, v + 0.358), vec2(0.054, 0.020), 0.0);
                    // The slanted pockets for the hands.
                    let along = clamp((v + 0.155) / 0.115, 0.0, 1.0);
                    let d = abs(x) - 0.130 - 0.034 * along;
                    if (v > -0.158 && v < -0.036) { seam(d, vec2(sign(x), -0.28), 0.0028, 1.0); stitches(d - 0.008, v); }
                }
                seam(side, out, 0.0014, 0.4);
            }
            if (chart == 0) { seam(low - 0.034, vec2(0.0, -1.0), 0.0014, 0.6); stitches(low - 0.031, x); }
        }
        case 12u: { // a denim jacket
            if (chart == 0) {
                if (back > 0.2) {
                    seam(abs(x) - 0.021, out, 0.0014, 0.6);
                    two_stitches(abs(x) - 0.012, v);
                    let y = (fract((v + 0.49) / 0.082) - 0.5) * 0.082;
                    metal = max(metal, disc(vec2(x, y), 0.0082));
                    edge(0.0082 - length(vec2(x, y)), -normalize(vec2(x, y) + 0.00001), 0.8 * step(length(vec2(x, y)), 0.014));
                    flap(vec2(abs(x) - 0.105, v + 0.385), vec2(0.056, 0.026), 0.014);
                    // Two seams from each pocket down to the waist.
                    let down = clamp((v + 0.36) / 0.36, 0.0, 1.0);
                    if (v > -0.362) {
                        for (var i = 0; i < 2; i++) {
                            let at = select(0.070 - 0.024 * down, 0.143 - 0.030 * down, i == 1);
                            seam(abs(x) - at, out, 0.0014, 0.6);
                            two_stitches(abs(x) - at + 0.003, v);
                        }
                    }
                }
                seam(v + 0.412, vec2(0.0, 1.0), 0.0014, 0.7);
                two_stitches(v + 0.415, x);
            }
            if (chart == 0) { seam(low - 0.040, vec2(0.0, -1.0), 0.0014, 0.8); stitches(low - 0.036, x); stitches(low - 0.004, x); }
        }
        case 8u, 9u, 21u, 22u: { // on the legs
            let jeans = kind == 8u;
            let front = x - 0.137;
            let behind = x + 0.137;
            // The waistband, which runs higher behind, and its loops.
            let top = v + 0.0755 - 0.079 * x;
            if (top < 0.045) {
                seam(top - 0.037, vec2(0.0, 1.0), 0.0016, 0.9);
                stitches(top - 0.034, x);
                stitches(top - 0.004, x);
                let loop_ = into_box(vec2(abs(abs(x + 0.02) - 0.095), top - 0.019), vec2(0.006, 0.022));
                edge(loop_.x, loop_.yz, 0.8);
            }
            seam(x, vec2(1.0, 0.0), 0.0015, 0.6);
            if (jeans || kind == 21u) { two_stitches(x - 0.003, v); }
            // The fly.
            if (v > -0.06 && v < 0.075 && x > 0.15) {
                seam(x - 0.2125, vec2(1.0, 0.0), 0.0016, 0.9);
                if (chart == 3) {
                    let bend = max(v - 0.030, 0.0);
                    two_stitches(x - 0.180 - 18.0 * bend * bend, v);
                }
            }
            if (jeans) {
                // A scoop from the waistband to the side.
                let p = vec2(x - 0.002, v + 0.072);
                let r = length(p / vec2(0.090, 0.088));
                if (x > 0.0 && v > -0.040) {
                    let g = normalize(p + 0.00001);
                    edge((r - 1.0) * 0.088, g, 1.0);
                    if (r > 1.0) { two_stitches((r - 1.0) * 0.088 - 0.003, x - v); }
                }
                metal = max(metal, max(disc(p - vec2(0.086, 0.026), 0.0042), disc(p - vec2(0.010, 0.084), 0.0042)));
            } else {
                // A slanted pocket.
                let along = (v + 0.040) / 0.125;
                let d = x - 0.080 + 0.058 * along;
                if (along > 0.0 && along < 1.0 && x > 0.0) { seam(d, vec2(0.9, 0.42), 0.0022, 1.0); stitches(d + 0.006, v); }
            }
            // Behind: the yoke and two pockets.
            if (x < -0.01 && x > -0.27) {
                if (jeans) {
                    let y = v + 0.022 - 0.16 * (x + 0.137);
                    seam(y, vec2(-0.16, 1.0), 0.0015, 0.8);
                    two_stitches(y - 0.003, x);
                    flap(vec2(behind, v - 0.082), vec2(0.064, 0.072), 0.020);
                } else {
                    let b = into_box(vec2(behind, v - 0.030), vec2(0.062, 0.005));
                    seam(b.x, b.yz, 0.0014, 0.9);
                    one_button(vec2(behind, v - 0.048), 0.0050);
                }
            }
            if (kind == 21u) {
                // Pockets on the thighs, a second layer over the knees.
                let p = vec2(x + 0.010, v - 0.300);
                pocket(p, vec2(0.072, 0.085), 1.0);
                flap(p + vec2(0.0, 0.070), vec2(0.075, 0.022), 0.0);
                pocket(vec2(front, v - 0.430), vec2(0.072, 0.120), 0.8);
            }
            // Pressed pants have an edge in front and behind.
            if (wool && v > 0.10) {
                seam(front, vec2(1.0, 0.0), 0.0040, -0.55);
                seam(behind, vec2(1.0, 0.0), 0.0040, -0.45);
            }
            if (!wool) { stitches(low - select(0.028, 0.012, jeans), x); }
        }
        case 10u: { // a filled jacket, quilted
            let q = fract(v / 0.058);
            let y = (q - 0.5) * 0.058;
            lean.y += (q - 0.5) * 1.15;
            seam(select(0.029 - y, -0.029 - y, y < 0.0), vec2(0.0, -1.0), 0.0022, 1.0);
            // Little pulls beside the quilting.
            lean.x += sin(x * 330.0 + 3.0 * sin(v * 90.0)) * exp(-(0.029 - abs(y)) / 0.007) * 0.28 * smoothstep(0.004, 0.001, px);
            if (chart == 0 && back > 0.2) { zipper(x, v); }
        }
        case 11u, 23u: { // a dress, a skirt
            if (chart == 0) {
                if (kind == 11u) {
                    let below = v + 0.152;
                    seam(below, vec2(0.0, 1.0), 0.0020, 0.9);
                    if (below > 0.0) { lean.x += sin(x * 260.0 + 2.0 * sin(x * 37.0)) * exp(-below / 0.05) * 0.35; }
                }
                seam(side, out, 0.0014, 0.4);
                stitches(low - 0.018, x);
            }
        }
        case 13u: { // a collar, lapels: stitched along the fold's far edge
            stitches(abs(v - 0.1) - 0.006, x);
        }
        case 14u: { // a cuff
            stitches(rim - 0.004, x);
            seam(v - 0.412, vec2(0.0, 1.0), 0.0014, 0.8);
            one_button(vec2(x + 0.115, v - 0.442), 0.0052);
        }
        case 15u: { // a cap: six panels, a mark in front
            let p = (fract(x / 0.1) - 0.5) * 0.1;
            let d = 0.05 - abs(p);
            seam(d, vec2(-sign(p), 0.0), 0.0014, 0.8);
            two_stitches(d - 0.003, v);
            if ((phase & 3u) != 0u) { cord = max(cord, select(block(vec2(x, v + 0.785), vec2(0.024, 0.011)), disc(vec2(x, v + 0.787), 0.016), (phase & 1u) == 0u)); }
        }
        case 16u: { // a sneaker: around from the toe, up from the sole
            let a = abs(x);
            seam(v - 0.050 + 2.6 * x * x, vec2(5.2 * x, 1.0), 0.0016, 0.9 * step(a, 0.115));
            stitches(v - 0.054 + 2.6 * x * x, x * 1.0 + step(0.115, a) * 9.0);
            if (a < 0.20) { let e = 0.016 + 0.010 * smoothstep(0.10, 0.18, a); edge(e - v, vec2(0.0, -1.0), 0.7); }
            if (v > 0.052) {
                seam(a - 0.066, out, 0.0016, 0.9);
                stitches(a - 0.070, v);
                shade *= 1.0 - 0.8 * disc(vec2(a - 0.050, (fract((v - 0.052) / 0.017) - 0.5) * 0.017), 0.0024);
            }
            let s = a - 0.150 + (v - 0.05) * 0.55;
            if (v > 0.014 && v < 0.088) {
                switch phase & 3u {
                    case 1u: { cord = max(cord, max(line(s, 0.0050), max(line(s - 0.020, 0.0050), line(s + 0.020, 0.0050)))); }
                    case 2u: { cord = max(cord, line(v - 0.036 - 1.6 * (a - 0.20) * (a - 0.20), 0.0085) * step(0.105, a)); }
                    case 3u: { cord = max(cord, line(s, 0.0110)); }
                    default: {}
                }
            }
            if (a > 0.24) { let e = a - 0.282; edge(e, out, 0.8); cord = max(cord, clamp(e / px + 0.5, 0.0, 1.0)); }
        }
        case 17u, 18u: { // a leather shoe, a boot
            let a = abs(x);
            if ((phase & 3u) != 0u || kind == 18u) { seam(v - 0.058 + 2.2 * x * x, vec2(4.4 * x, 1.0), 0.0016, 0.9 * step(a, 0.12)); }
            if (v > 0.050) { edge(a - 0.064, out, 0.9); }
            seam(a - 0.300, out, 0.0016, 0.7);
            if (kind == 18u) { stitches(v - 0.003, x); shade *= 1.0 - 0.3 * line(v, 0.003); }
        }
        case 19u: { // a sole
            seam(v + 0.012, vec2(0.0, 1.0), 0.0016, 0.7);
            shade *= 1.0 - 0.45 * stripes(x, 0.0075, 0.4) * step(v, -0.0185);
        }
        case 24u: { // a vest over it: its edges, its closing, what is on it
            if (chart == 0) {
                let at = in_vest(0, x, v);
                edge(at, select(vec2(sign(x) * 0.9, 0.42), normalize(vec2(-sign(x) * back, max(v + 0.580, 0.0) + 1e-4)), back < 0.2), 1.3);
                if (at > 0.0) {
                    stitches(at - 0.007, v);
                    if (back > 0.2) {
                        zipper(x, v);
                        if (phase == 1u) {
                            // Pouches along the waist, a radio at the shoulder.
                            if (abs(x) > 0.030) { pocket(vec2((fract((abs(x) - 0.030) / 0.062) - 0.5) * 0.062, v + 0.115), vec2(0.026, 0.045), 1.6); }
                            pocket(vec2(x - 0.095, v + 0.385), vec2(0.020, 0.040), 1.6);
                        } else {
                            pocket(vec2(abs(x) - 0.100, v + 0.100), vec2(0.050, 0.055), 0.9);
                            pocket(vec2(x - 0.095, v + 0.375), vec2(0.032, 0.036), 0.9);
                        }
                    }
                }
            } else if (arm) {
                edge(in_vest(chart, x, v), vec2(0.0, -1.0), 1.3);
            }
        }
        case 25u: { // a helmet: a shield in front, tape around it
            let p = vec2(x, v + 0.795);
            let tall = select(0.017, 0.030, phase == 1u);
            cord = max(cord, clamp((tall - max(abs(p.y), abs(p.x) * 1.15 + max(p.y, 0.0) * 0.6)) / px + 0.5, 0.0, 1.0));
            if (phase == 1u) { tape = max(tape, line(v + 0.752, 0.0055) * step(0.040, abs(x))); }
        }
        default: {}
    }
}

// ── words and numbers ───────────────────────────────────────────────────────

// How far a place is from a box (inside negative).
fn beside(p: vec2<f32>, at: vec2<f32>, half: vec2<f32>) -> f32 {
    let q = abs(p - at) - half;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
}

// How far it is from a stroke between two places.
fn stroke(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, half: f32) -> f32 {
    let q = b - a;
    return length(p - a - q * clamp(dot(p - a, q) / dot(q, q), 0.0, 1.0)) - half;
}

// How far it is from a letter 1 high and 0.6 wide around the origin, v down:
// P O L I C E M D by number.
fn letter(which: u32, p: vec2<f32>) -> f32 {
    let post = beside(p, vec2(-0.215, 0.0), vec2(0.085, 0.5));
    let ring = abs(beside(p, vec2(0.0), vec2(0.075, 0.275)) - 0.14) - 0.085;
    switch which {
        case 0u: { // P: a post and a bow
            let bow = abs(beside(p, vec2(0.02, -0.20), vec2(0.05, 0.06)) - 0.155) - 0.085;
            return min(post, max(bow, -0.20 - p.x));
        }
        case 1u: { return ring; }
        case 2u: { return min(post, beside(p, vec2(0.0, 0.415), vec2(0.30, 0.085))); }
        case 3u: { return beside(p, vec2(0.0), vec2(0.085, 0.5)); }
        case 4u: { return max(ring, min(p.x - 0.03, 0.17 - abs(p.y))); }
        case 5u: { return min(post, min(beside(p, vec2(0.0, 0.0), vec2(0.26, 0.080)), beside(vec2(p.x, abs(p.y)), vec2(0.0, 0.415), vec2(0.30, 0.085)))); }
        case 6u: { return min(beside(vec2(abs(p.x), p.y), vec2(0.225, 0.0), vec2(0.078, 0.5)), stroke(vec2(abs(p.x), p.y), vec2(0.20, -0.42), vec2(0.0, 0.10), 0.075)); }
        default: { // D: a post and a wide bow
            let bow = abs(beside(p, vec2(-0.06, 0.0), vec2(0.10, 0.235)) - 0.18) - 0.085;
            return min(post, max(bow, -0.20 - p.x));
        }
    }
}

// A numeral of straight strokes, as on a player's back. By number which
// strokes it has: top, upper right, lower right, foot, lower left, upper
// left, middle.
const STROKES = array<u32, 10>(63u, 6u, 91u, 79u, 102u, 109u, 125u, 7u, 127u, 111u);
fn numeral(n: u32, p: vec2<f32>) -> f32 {
    if (n == 1u) { return min(beside(p, vec2(0.0), vec2(0.095, 0.5)), stroke(p, vec2(-0.13, -0.32), vec2(0.0, -0.42), 0.075)); }
    let has = STROKES[min(n, 9u)];
    var d = 1.0;
    if ((has & 1u) != 0u) { d = min(d, beside(p, vec2(0.0, -0.41), vec2(0.30, 0.09))); }
    if ((has & 2u) != 0u) { d = min(d, beside(p, vec2(0.21, -0.24), vec2(0.09, 0.26))); }
    if ((has & 4u) != 0u) { d = min(d, beside(p, vec2(0.21, 0.24), vec2(0.09, 0.26))); }
    if ((has & 8u) != 0u) { d = min(d, beside(p, vec2(0.0, 0.41), vec2(0.30, 0.09))); }
    if ((has & 16u) != 0u) { d = min(d, beside(p, vec2(-0.21, 0.24), vec2(0.09, 0.26))); }
    if ((has & 32u) != 0u) { d = min(d, beside(p, vec2(-0.21, -0.24), vec2(0.09, 0.26))); }
    if ((has & 64u) != 0u) { d = min(d, beside(p, vec2(0.0, 0.0), vec2(0.30, 0.085))); }
    return d;
}

// A word `high` meters high around `p`: POLICE or MEDIC.
const LETTERS = array<u32, 11>(0u, 1u, 2u, 3u, 4u, 5u, 6u, 5u, 7u, 3u, 4u);
fn word(p: vec2<f32>, high: f32, medic: bool) -> f32 {
    let q = p / high;
    if (abs(q.y) > 0.6) { return 0.0; }
    let n = select(6.0, 5.0, medic);
    let at = q.x / 0.74 + 0.5 * n;
    let i = floor(at);
    if (i < 0.0 || i >= n) { return 0.0; }
    let d = letter(LETTERS[u32(i) + select(0u, 6u, medic)], vec2((at - i - 0.5) * 0.74, q.y));
    // (Too small to read it is a gray bar.)
    return mix(clamp(0.5 - d * high / px, 0.0, 1.0), 0.45, smoothstep(0.10, 0.30, px / high));
}

// The players' numbers.
const NUMBERS = array<u32, 8>(1u, 2u, 3u, 4u, 5u, 7u, 9u, 10u);

// ── cloth ───────────────────────────────────────────────────────────────────

// Of what is silver by what reflects light: tape, a badge.
var<private> tape: f32;
const SILVER = vec3<f32>(0.49, 0.50, 0.49);

// How far inside a vest's edge a place on the clothes under it is.
fn in_vest(chart: i32, x: f32, v: f32) -> f32 {
    if (chart != 0) { return 0.012 - v + armhole(x); }
    let a = abs(x);
    // Open at the neck to a point in front, a little round behind, and over
    // the shoulders between.
    if (a < 0.212) { return max((a - 0.075 * clamp((-0.300 - v) / 0.160, 0.0, 1.6)) * 0.905, (v + 0.300) * 0.42); }
    return (length(vec2((0.424 - a) / 0.095, max(v + 0.580, 0.0) / 0.070)) - 1.0) * 0.070;
}

// By fabric (`person::cloth::Fabric`): its layer in the pictures, the meters a
// repeat covers, how rough it is, how much it mirrors.
const WEAVE = array<vec4<f32>, 15>(
    vec4(0.0, 0.26, 0.90, 0.26), vec4(1.0, 0.29, 0.82, 0.30), vec4(2.0, 0.27, 0.95, 0.22), vec4(3.0, 0.27, 0.95, 0.22),
    vec4(4.0, 0.27, 0.88, 0.26), vec4(5.0, 0.27, 0.92, 0.24), vec4(6.0, 0.27, 0.86, 0.28), vec4(7.0, 0.30, 0.48, 0.42),
    vec4(1.0, 0.20, 0.54, 0.38), vec4(6.0, 0.36, 0.90, 0.26), vec4(0.0, 0.26, 0.92, 0.24), vec4(1.0, 0.20, 0.66, 0.36),
    vec4(1.0, 0.15, 0.44, 0.42), vec4(1.0, 0.15, 0.34, 0.50), vec4(1.0, 0.15, 0.08, 0.55),
);
// And how much of its fuzz, its grain, its threads and its folds show.
const FEEL = array<vec4<f32>, 15>(
    vec4(0.55, 0.90, 0.80, 0.70), vec4(0.30, 0.80, 0.70, 0.90), vec4(0.80, 1.00, 0.90, 0.55), vec4(0.90, 1.00, 1.00, 0.40),
    vec4(0.25, 1.00, 0.80, 0.65), vec4(0.60, 0.90, 0.80, 0.45), vec4(0.30, 0.90, 0.80, 0.65), vec4(0.00, 0.70, 0.70, 0.45),
    vec4(0.10, 0.25, 0.30, 0.90), vec4(0.25, 1.00, 1.00, 0.55), vec4(0.60, 0.60, 0.40, 0.20), vec4(0.00, 0.10, 0.10, 0.00),
    vec4(0.35, 0.25, 0.25, 0.80), vec4(0.00, 0.25, 0.25, 0.30), vec4(0.00, 0.00, 0.00, 0.00),
);

// One of eight pictures on a chest, `p` from -1 to 1 across it.
fn print(p: vec2<f32>, which: u32) -> f32 {
    let was = px;
    px = px / 0.085;
    var c = 0.0;
    switch which {
        case 0u: { // three lines of letters
            let row = floor(p.y / 0.42 + 0.5);
            let y = p.y - row * 0.42;
            let col = floor(p.x / 0.17);
            let tall = line(y, 0.13) * line((fract(p.x / 0.17) - 0.5) * 0.17, 0.060);
            c = tall * step(0.18, hash2(vec2(col, row))) * step(abs(p.x), 0.86) * step(abs(row), 1.0);
            c *= 1.0 - block(vec2((fract(p.x / 0.17) - 0.5) * 0.17, y + 0.03 - 0.06 * hash2(vec2(row, col))), vec2(0.022, 0.045));
        }
        case 1u: { // a low sun, cut by lines
            c = disc(p, 0.78);
            if (p.y > 0.0) { c *= 1.0 - line((fract(p.y / 0.18) - 0.5) * 0.18, 0.016 + 0.05 * p.y); }
        }
        case 2u: { c = disc(p - vec2(0.95, -0.35), 0.17) - disc(p - vec2(0.95, -0.35), 0.09); }
        case 3u: { // a bar with a word left out
            let q = (fract(p.x / 0.20) - 0.5) * 0.20;
            c = block(p, vec2(0.92, 0.19)) * (1.0 - block(vec2(q, p.y), vec2(0.066, 0.10)) * step(0.2, hash2(vec2(floor(p.x / 0.20), 4.0))) * step(abs(p.x), 0.80));
        }
        case 4u: { // mountains over a line
            let h = min(abs(p.x + 0.28) * 1.25 - 0.55, abs(p.x - 0.36) * 1.1 - 0.30);
            c = clamp((p.y - h) / px + 0.5, 0.0, 1.0) * clamp((0.25 - p.y) / px + 0.5, 0.0, 1.0) * step(abs(p.x), 0.85);
            c = max(c, block(p - vec2(0.0, 0.42), vec2(0.70, 0.035)));
        }
        case 5u: { c = disc(p, 0.80) - disc(p, 0.62) + block(p, vec2(0.34, 0.09)) + block(p, vec2(0.09, 0.34)); }
        case 6u: { // dots that thin out
            let q = (fract(p / 0.13) - 0.5) * 0.13;
            c = disc(q, 0.056 * clamp(1.15 - length(p), 0.0, 1.0)) * step(length(p), 1.05);
        }
        default: { // two numerals
            for (var i = 0; i < 2; i++) {
                let q = p - vec2(-0.32 + 0.64 * f32(i), 0.0);
                c = max(c, block(q, vec2(0.24, 0.55)) - block(q - vec2(0.05 - 0.1 * f32(i), -0.24), vec2(0.10, 0.12)) - block(q + vec2(0.05 - 0.1 * f32(i), -0.26), vec2(0.10, 0.12)));
            }
        }
    }
    px = was;
    return clamp(c, 0.0, 1.0);
}

fn patterned(which: u32, chart: i32, x: f32, v: f32, base: vec3<f32>, second: vec3<f32>, fabric: u32, phase: u32, grain: f32, fold: f32) -> vec3<f32> {
    var t = 0.0;
    switch which {
        case 1u: { t = clamp((grain - 0.5) * 1.9 + 0.37 + fold * 0.12, 0.0, 1.0); }
        case 2u: { t = stripes(v, 0.024 + 0.006 * f32(phase & 3u), 0.44); }
        case 3u: { t = stripes(select(v, x, fabric == 1u), 0.0075, 0.36); }
        case 4u: {
            let s = 0.058 + 0.010 * f32(phase & 3u);
            let a = stripes(x, s, 0.46);
            let b = stripes(v, s, 0.46);
            t = 0.42 * (a + b);
            let thin = max(stripes(x + s * 0.5, s, 0.06), stripes(v + s * 0.5, s, 0.06));
            return mix(mix(base, second, t), mix(second, vec3(0.6), 0.5), thin * 0.55);
        }
        case 5u: { t = stripes(x, 0.017, 0.055) * 0.9; }
        case 6u: {
            let s = select(0.024, 0.011, fabric == 12u);
            let row = floor(v / s);
            let q = vec2(fract(x / s + 0.5 * f32(i32(row) & 1)) - 0.5, fract(v / s) - 0.5) * s;
            t = mix(disc(q, s * 0.19), 0.11, smoothstep(0.35, 0.9, px / s));
        }
        case 7u: {
            if (chart == 0 && abs(x) < 0.12) { t = print(vec2(x, v + 0.335) / 0.085, phase) * (0.80 + 0.20 * grain * 2.0); }
        }
        case 8u: { if (chart == 0) { t = clamp((-0.335 - v) / px + 0.5, 0.0, 1.0); } else if (chart < 3) { t = clamp((0.055 - v) / px + 0.5, 0.0, 1.0); } }
        case 9u: {
            // Denim worn pale: over the thighs, the knees and the seat.
            let f = (x - 0.137) / 0.072;
            let b = (x + 0.137) / 0.075;
            let leg = exp(-f * f) * smoothstep(0.02, 0.14, v) * smoothstep(0.66, 0.42, v);
            let seat = exp(-b * b - (v - 0.07) * (v - 0.07) / 0.006);
            // (The folds only break it up: drawn any stronger they are wood.)
            let w = clamp((leg + 0.7 * seat) * (0.90 + 0.28 * fold) + 0.06, 0.0, 1.0);
            let l = dot(base, vec3(0.3, 0.5, 0.2));
            return mix(base, vec3(l) * vec3(1.9, 2.0, 2.15) + 0.030 + base * 0.9, w * 0.62);
        }
        case 10u: { t = 0.5 * (stripes(x, 0.0125, 0.5) + stripes(v, 0.0125, 0.5)); }
        case 11u: {
            let c = floor(x / 0.013);
            let way = select(-1.0, 1.0, (i32(c) & 1) == 0);
            t = stripes(v + way * x, 0.0052, 0.5) * 0.8;
        }
        case 12u: {
            // Flowers strewn on it, no two alike.
            let s = 0.020 + 0.004 * f32(phase & 3u);
            let cell = floor(vec2(x, v) / s);
            let r = vec2(hash2(cell + f32(phase)), hash2(cell.yx + 7.0));
            let q = (fract(vec2(x, v) / s) - 0.5) * s - (r - 0.5) * s * 0.42;
            let a = atan2(q.y, q.x) + r.x * 6.0;
            let petals = s * (0.13 + 0.15 * r.y * r.y) * (1.0 + 0.22 * cos(5.0 * a));
            let l = length(q);
            let near = smoothstep(0.7, 0.3, px / s);
            let flower = clamp((petals - l) / px + 0.5, 0.0, 1.0);
            let leaf = clamp((s * 0.11 - length((q - vec2(s * 0.26, s * 0.17) * (r - 0.3)) * vec2(1.0, 2.1))) / px + 0.5, 0.0, 1.0);
            var c = mix(base, base * vec3(0.45, 0.62, 0.42) + vec3(0.02, 0.05, 0.02), leaf * near);
            c = mix(c, second, flower * near);
            c = mix(c, mix(second, vec3(0.55, 0.36, 0.06), 0.7), clamp((s * 0.05 - l) / px + 0.5, 0.0, 1.0) * near);
            return mix(c, second, 0.24 * (1.0 - near));
        }
        case 13u: { t = max(stripes(x + v * 0.8, 0.021, 0.26), stripes(x + v * 0.8 + 0.007, 0.021, 0.05)); }
        case 14u: {
            // A vest: the top under it shows at the neck and on the arms.
            let on = clamp(in_vest(chart, x, v) / px + 0.5, 0.0, 1.0);
            if (chart == 0 && on > 0.0) {
                let a = abs(x);
                let xb = x - 0.424 * sign(x);
                if (phase == 0u) {
                    let up = min(a, 0.424 - a);
                    let brace = line(up - 0.112, 0.024) * step(v, -0.200);
                    tape = on * max(max(line(v + 0.200, 0.024), line(v + 0.055, 0.024)), brace);
                } else if (phase == 3u) {
                    // Foam in panels, two black straps around it.
                    let strap = max(line(v + 0.235, 0.012), line(v + 0.105, 0.012));
                    return mix(second, mix(base, vec3(0.022), strap), on);
                } else {
                    let medic = phase == 2u;
                    var w = word(vec2(xb, v + 0.335), select(0.062, 0.068, medic), medic);
                    w = max(w, word(vec2(x + 0.092, v + 0.372), select(0.0185, 0.021, medic), medic));
                    if (medic) { tape = on * max(line(v + 0.230, 0.022), line(v + 0.055, 0.022)); }
                    return mix(second, mix(base, vec3(0.62, 0.63, 0.61), w), on);
                }
            }
            t = 1.0 - on;
        }
        case 15u: {
            // Tape between two edges of a loud color, all around.
            var d = 1.0;
            if (chart == 0) { d = min(abs(v + 0.235), abs(v - 0.015)); }
            else if (chart < 3) { d = min(abs(v - 0.140), abs(v - 0.385)); }
            else { d = abs(v - 0.610); }
            tape = line(d, 0.0165);
            t = line(d, 0.033);
        }
        case 16u: {
            // An apron: a bib on two straps, wide from the waist down.
            if (chart == 0) {
                let a = abs(x);
                let wide = mix(0.088, 0.198, smoothstep(-0.250, -0.130, v));
                let bib = min(wide - a, v + 0.345);
                let strap = 0.0085 - abs(a - 0.078 + 0.35 * (v + 0.345));
                let tie = 0.007 - abs(v + 0.120);
                t = clamp(max(bib, max(select(-1.0, strap, v < -0.340 && a < 0.2), tie)) / px + 0.5, 0.0, 1.0);
            }
        }
        case 17u: {
            // A number, large on the back and small in front; a stripe at the
            // sleeves' hems.
            if (chart == 0) {
                let n = NUMBERS[phase & 7u];
                let behind = abs(x) > 0.212;
                let q = select(vec2(x - 0.085, v + 0.375) / 0.062, vec2(x - 0.424 * sign(x), v + 0.285) / 0.215, behind);
                var d = 1.0;
                if (n < 10u) { d = numeral(n, q); } else { d = min(numeral(1u, q + vec2(0.30, 0.0)), numeral(0u, q - vec2(0.20, 0.0))); }
                t = clamp(0.5 - d * select(0.062, 0.215, behind) / px, 0.0, 1.0);
            } else if (chart < 3) {
                t = line(v - 0.095, 0.007);
            }
        }
        default: {}
    }
    return mix(base, second, t);
}

fn cloth(s: Spot) -> PersonSurface {
    let code = u32(s.look.x + 0.5);
    let fabric = min(code & 15u, 14u);
    let which = (code >> 4u) & 31u;
    let sewn = (code >> 9u) & 31u;
    let phase = code >> 14u;
    let weave = WEAVE[fabric];
    let feel = FEEL[fabric];
    let chart = floor(s.uv.x + 0.5);
    let x = s.uv.x - chart;
    let v = s.uv.y;
    let second = second_color(s.look.w);
    px = max(max(length(s.dx), length(s.dy)), 0.00005);
    lean = vec2(0.0);
    shade = 1.0;
    thread = 0.0;
    cord = 0.0;
    button = 0.0;
    metal = 0.0;
    tape = 0.0;

    // The weave.
    let at = s.uv / weave.y;
    let grain = mix(vec3(1.0), textureSampleGrad(cloth_color, cloth_sampler, at, u32(weave.x), s.dx / weave.y, s.dy / weave.y).rgb * 2.0, feel.y);
    let yarn = textureSampleGrad(cloth_normal, cloth_sampler, at, u32(weave.x), s.dx / weave.y, s.dy / weave.y).xy * 2.0 - 1.0;
    let slid = s.uv * 2.0 + vec2(0.37, 0.19) * f32(phase);
    let fold = textureSampleGrad(cloth_normal, cloth_sampler, slid, 8, s.dx * 2.0, s.dy * 2.0).xy * 2.0 - 1.0;

    var base = patterned(which, i32(chart), x, v, s.color.rgb, second, fabric, phase, dot(grain, vec3(0.1667)), fold.y);
    if (sewn != 0u && px < 0.009) { sew(sewn, i32(chart), x, v, s.look.y * 0.05, phase, fabric == 5u); }
    if (fabric == 10u) {
        // Ribs.
        let near = smoothstep(0.0032, 0.0012, px);
        let a = x * 6.2832 / 0.0046;
        lean.x += sin(a) * 0.75 * near;
        shade *= 1.0 - 0.22 * near * (0.5 - 0.5 * cos(a));
    }
    var o = PersonSurface(base * grain * shade, weave.z, 0.0, weave.w, 0.0, vec2(0.0));
    if (fabric == 13u) {
        // Tape: silver between two edges of a loud color.
        tape = line(v - select(-0.220, 0.119, chart > 0.5), select(0.0205, 0.0105, chart > 0.5));
        o.base = second;
        o.rough = 0.8;
    }
    o.base = mix(o.base, SILVER * (0.85 + 0.15 * grain) * shade, tape);
    o.metal = 0.45 * tape;
    o.rough = mix(o.rough, 0.36, tape);
    if (which == 0u || sewn == 16u) {
        o.base = mix(o.base, second, thread * 0.85);
        o.base = mix(o.base, second * mix(vec3(1.0), grain, 0.5) * shade, cord);
    } else {
        // A pattern has the second color: threads and cords go by the first.
        let l = dot(s.color.rgb, vec3(0.3, 0.5, 0.2));
        o.base = mix(o.base, select(s.color.rgb * 1.7 + 0.02, s.color.rgb * 0.62, l > 0.2), thread * 0.6);
        o.base = mix(o.base, vec3(0.55, 0.54, 0.51), cord);
    }
    let shell = select(vec3(0.030, 0.027, 0.025), vec3(0.50, 0.49, 0.46), dot(s.color.rgb, vec3(0.3, 0.5, 0.2)) > 0.22);
    o.base = mix(o.base, shell * shade, button);
    o.base = mix(o.base, vec3(0.46, 0.45, 0.43) * shade, metal);
    o.metal = max(o.metal, metal * 0.9);
    o.rough = mix(o.rough, 0.36, max(button, metal));
    o.refl = mix(o.refl, 0.45, button);
    o.lean = yarn * feel.z * (1.0 - max(button, metal)) + fold * feel.w * (0.12 + 0.75 * s.look.z) + lean;
    // The light caught in its fuzz at the edges.
    o.base += (o.base * 0.6 + vec3(0.012)) * pow(1.0 - s.ndv, 3.0) * feel.x;
    return o;
}

// ── skin ────────────────────────────────────────────────────────────────────

// A head's chart in meters, near enough.
const FACE_SIZE = vec2<f32>(0.377, 0.250);

fn skin(s: Spot) -> PersonSurface {
    var o = PersonSurface(s.color.rgb, 0.55, 0.0, 0.36, 0.0, vec2(0.0));
    let marks = u32(s.look.x + 0.5);
    let scale = select(vec2(1.0), FACE_SIZE, marks != 0u) / 0.06;
    let pore = textureSampleGrad(cloth_normal, cloth_sampler, s.uv * scale, 9, s.dx * scale, s.dy * scale).xy * 2.0 - 1.0;
    o.lean = pore * 0.16;
    // Skin is never one color: patches of it, and the pores' shade.
    let patches = dot(textureSampleGrad(cloth_normal, cloth_sampler, s.uv * scale * 0.19 + 0.31, 9, s.dx * scale * 0.19, s.dy * scale * 0.19).xy - 0.5, vec2(1.0));
    o.base *= (1.0 + patches * vec3(0.20, 0.34, 0.34)) * (1.0 - 0.10 * length(pore));
    if (marks != 0u) {
        // (Behind the ears the chart has nothing.)
        let at = clamp(s.uv, vec2(0.002), vec2(0.998));
        let hairs = textureSampleGrad(face_marks, cloth_sampler, at, 0, s.dx, s.dy).xy;
        let blood = textureSampleGrad(face_marks, cloth_sampler, at, 1, s.dx, s.dy).xy;
        let lines = textureSampleGrad(face_marks, cloth_sampler, at, 2, s.dx, s.dy).xy * 2.0 - 1.0;
        let spots = textureSampleGrad(face_marks, cloth_sampler, at, 3, s.dx, s.dy).xy;
        // (`FaceMarks::codes`: two numbers, as a large one does not come
        // through a triangle whole.)
        let rest = u32(s.look.z + 0.5);
        let some = vec4(f32(marks & 15u) / 15.0, f32((marks >> 4u) & 7u) / 7.0, f32((marks >> 7u) & 7u) / 7.0, f32(rest & 7u) / 7.0);
        let more = vec3(f32((rest >> 3u) & 7u) / 7.0, f32((rest >> 6u) & 15u) / 15.0, f32((rest >> 10u) & 7u) / 7.0);
        let root = second_color(s.look.w);
        o.base *= mix(vec3(1.0), vec3(1.06, 0.72, 0.70), blood.x * some.z);
        o.base *= mix(vec3(1.0), vec3(0.72, 0.62, 0.68), spots.x * more.x);
        o.base *= mix(vec3(1.0), vec3(0.56, 0.43, 0.34), spots.y * some.w * 0.8);
        // Lips are redder than pale skin; on deep skin they are nearer to it
        // and more of a plum.
        let deep = 1.0 - smoothstep(0.12, 0.36, s.color.r);
        let bare = mix(vec3(0.94, 0.66, 0.64), vec3(0.88, 0.75, 0.80), deep);
        let made_up = mix(vec3(0.72, 0.27, 0.30), vec3(0.84, 0.38, 0.47), deep);
        let lip = s.color.rgb * mix(bare, made_up, some.y);
        let on_lips = min(blood.y * 1.4, 1.0);
        o.base = mix(o.base, lip, on_lips * 0.85) * (1.0 - 0.72 * smoothstep(0.76, 0.98, blood.y));
        o.rough = mix(o.rough, mix(0.50, 0.36, some.y), on_lips);
        // A beard's hairs come in their own order, each by itself (only under
        // a full one is there no skin left between them); the roots of dark
        // ones show through as a gray shade.
        let first = max(1.02 - some.x, select(0.40, 0.02, some.x > 0.95));
        let beard = smoothstep(first, first + 0.28, hairs.y) * step(0.01, some.x);
        let luma = vec3(0.3, 0.5, 0.2);
        let dark = dot(root, luma) < dot(s.color.rgb, luma);
        let grown = select(mix(root, s.color.rgb, 0.45), root * 0.8 + s.color.rgb * 0.10, dark);
        o.base *= mix(vec3(1.0), vec3(0.55, 0.60, 0.68), min(hairs.y / 0.30, 1.0) * some.x * select(0.0, 0.62, dark));
        o.base = mix(o.base, grown, beard * select(0.26, 0.66, dark));
        // The scalp under hair.
        let scalp = clamp(s.look.y, 0.0, 1.0);
        o.base = mix(o.base, root * 0.75 + s.color.rgb * 0.04, scalp);
        // (Brows are fine hairs that shade each other: more than their share.)
        o.base = mix(o.base, min(root * 0.55, s.color.rgb * 0.34), min(1.0 - pow(1.0 - min(hairs.x, 0.98), 0.3 + 1.1 * more.z), 0.92));
        o.lean = pore * 0.14 * (1.0 - 0.6 * on_lips) + lines * (0.25 + 1.5 * more.y) * more.y;
        o.rough = mix(o.rough, 0.62, max(scalp, beard));
    }
    // Light goes a little way in: where the sun only grazes it comes out red.
    let graze = smoothstep(-0.15, 0.12, s.sun) * smoothstep(0.62, 0.12, s.sun);
    o.base *= mix(vec3(1.0), vec3(1.08, 0.94, 0.90), graze);
    // Where it falls square on pale skin, the way to the screen washes the
    // color out (china in a low sun): there it is deeper.
    let full = smoothstep(0.30, 0.95, s.sun) * smoothstep(0.10, 0.45, s.color.r);
    o.base *= mix(vec3(1.0), vec3(0.94, 0.82, 0.74), full);
    o.base += o.base * pow(1.0 - s.ndv, 4.0) * 0.35;
    return o;
}

fn eye(s: Spot) -> PersonSurface {
    // An eye from its rings: pupil, iris, its dark rim, the white.
    let v = s.uv.y;
    let turn = s.uv.x * 6.2832;
    let ray = 0.78 + 0.22 * sin(turn * 25.0) * sin(turn * 14.0 + 1.3) + 0.35 * smoothstep(0.31, 0.19, v);
    var c = mix(vec3(0.004), s.color.rgb * ray * (1.0 - 0.45 * sin(turn)), smoothstep(0.155, 0.185, v));
    c = mix(c, s.color.rgb * 0.16, smoothstep(0.34, 0.445, v));
    let white = mix(vec3(0.47, 0.44, 0.415), vec3(0.42, 0.26, 0.23), smoothstep(0.72, 1.0, v) * 0.8);
    c = mix(c, white, smoothstep(0.455, 0.53, v));
    // The upper lid and its lashes throw their shade on it.
    let up = sin(turn) * v;
    return PersonSurface(c * (1.0 - 0.66 * smoothstep(0.02, 0.38, up)), 0.07, 0.0, 0.60, 0.0, vec2(0.0));
}

fn hair(s: Spot, layer: u32) -> PersonSurface {
    let strand = strands(layer, s.uv, s.dx, s.dy);
    // (From afar a lock is as dark as its strands and the gaps together.)
    let high = strand.y;
    let coily = layer == 12u;
    // (Light goes through fair hair: less shade between its strands.)
    let deep = mix(0.42, 0.24, smoothstep(0.03, 0.22, dot(s.color.rgb, vec3(0.3, 0.5, 0.2))));
    var c = s.color.rgb * select(mix(1.0 - deep, 1.0 + deep, high), mix(0.28, 1.72, high), coily);
    // Strands lie in locks one to three centimeters wide, with shade between
    // them; without those a head of hair is a smooth cap.
    // (`look.x`: 1 not cut strand by strand, 2 clipped close, which has none.)
    let how = u32(s.look.x + 0.5);
    let wide = vec2(0.17, 0.055);
    let lock = select(strands(layer, s.uv * wide + 0.37, s.dx * wide, s.dy * wide), vec2(0.5, 0.7), coily || (how & 2u) != 0u);
    c *= mix(1.0 - 1.15 * deep, 1.12, smoothstep(0.0, 0.62, lock.y));
    // Gray hair is white hair among dark. (Less so from so close that a pixel
    // is thinner than a strand: they were stripes.)
    let close = 1.0 - smoothstep(0.0003, 0.0009, max(length(s.dx), length(s.dy)));
    c = mix(c, mix(s.color.rgb * mix(0.42, 0.74, close), s.color.rgb * mix(1.50, 1.20, close), smoothstep(0.20, 0.80, high)), s.look.y);
    if ((how & 1u) != 0u) {
        // It thins out to skin (coils do not, they end in a round edge).
        c = mix(second_color(s.look.w), c, smoothstep(0.02, select(0.32, 0.08, coily), s.color.a));
    }
    // (Light gets lost between coils.)
    let lean = (strand.x * 2.0 - 1.0) * select(0.8, 1.6, coily) + (lock.x * 2.0 - 1.0) * 0.55;
    return PersonSurface(c, select(0.56, 0.72, coily), 0.0, select(mix(0.08, 0.27, lock.y), 0.30, coily), 0.0, vec2(lean, 0.0));
}

fn person_surface(s: Spot) -> PersonSurface {
    let strands_of = hair_layer(s.kind);
    if (strands_of > 0u) { return hair(s, strands_of); }
    switch s.kind {
        case 1u: { return skin(s); }
        case 2u: { return eye(s); }
        // What gives light: a screen, and by night some trim and a bike's lamp
        // (brighter by `look.y`).
        case 5u: { return PersonSurface(s.color.rgb, 0.25, 0.0, 0.30, select(mix(0.7, 2.6, people.look.x), 1.7 * people.look.x * (1.0 + s.look.y), s.look.x > 0.5) * step(0.0, people.look.x), vec2(0.0)); }
        case 6u: { return PersonSurface(s.color.rgb, 0.34, 1.0, 0.30, 0.0, vec2(0.0)); }
        default: { return cloth(s); }
    }
}

// A normal leaned along the texture's axes, found from how position and
// texture coordinates change across the screen.
fn leaned(n: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>, dux: vec2<f32>, duy: vec2<f32>, by: vec2<f32>) -> vec3<f32> {
    let a = cross(dpy, n);
    let b = cross(n, dpx);
    let t = a * dux.x + b * duy.x;
    let u = a * dux.y + b * duy.y;
    let k = inverseSqrt(max(max(dot(t, t), dot(u, u)), 1e-20));
    return normalize(n + (t * by.x + u * by.y) * k);
}

// Which way strands run: where the texture's v grows, along the surface.
fn along_v(n: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>, dux: vec2<f32>, duy: vec2<f32>) -> vec3<f32> {
    let t = cross(dpy, n) * dux.y + cross(n, dpx) * duy.y;
    return t * inverseSqrt(max(dot(t, t), 1e-20));
}

// A strand is round: light glances off it wherever the half way `h` between
// sun and eye stands square on it, which draws a band across hair and not a
// spot on it.
fn combed(n: vec3<f32>, along: vec3<f32>, h: vec3<f32>) -> vec3<f32> {
    let to = h - along * dot(h, along);
    let square = to * inverseSqrt(max(dot(to, to), 1e-8));
    return normalize(n + square * 0.45 * smoothstep(-0.1, 0.5, dot(square, n)));
}
// ---- entry ----
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
#ifdef VISIBILITY_RANGE_DITHER
    visibility_range_dither(in.position, in.visibility_range_dither);
#endif
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let kind = u32(in.uv_b.x + 0.5);
    let strands_of = hair_layer(kind);
#ifdef MAY_DISCARD
    let there = hair_there(in.uv.x, in.color.a);
    if (strands_of > 0u && there < 0.85 && no_hair(strands(strands_of, in.uv, dx, dy).y, there)) { discard; }
#endif
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    // Cloth seen from behind is lit from there. (The engine leaves that to
    // us, as the mesh has tangents.) A lock of hair has no wrong side: it is
    // lit as the head is.
    if (strands_of == 0u && !is_front) { pbr_input.N = -pbr_input.N; pbr_input.world_normal = -pbr_input.world_normal; }
    let ndv = clamp(dot(pbr_input.N, pbr_input.V), 0.0, 1.0);
    var sun = 1.0;
    if (lights.n_directional_lights > 0u) { sun = dot(pbr_input.N, lights.directional_lights[0].direction_to_light); }
    let wx = dpdx(in.world_position.xyz);
    let wy = dpdy(in.world_position.xyz);
    stretch = clamp(vec2(length(wx * dy.y - wy * dx.y), length(wy * dx.x - wx * dy.x)) / max(abs(dx.x * dy.y - dx.y * dy.x), 1e-12), vec2(0.5), vec2(2.5));
    let s = person_surface(Spot(kind, in.color, in.uv, dx, dy, in.world_tangent, ndv, sun));
    // How open to the sky it is; the inside of a collar or a sleeve hardly.
    var sky = select(in.color.a, in.world_tangent.z, strands_of > 0u) * select(0.35, 1.0, is_front || strands_of > 0u);
    // (A head of coils is mostly air: light comes through to its hollows.)
    if (strands_of == 12u) { sky = mix(0.5, 1.0, sky); }
    pbr_input.N = leaned(pbr_input.N, wx, wy, dx, dy, s.lean);
    if (strands_of > 0u && lights.n_directional_lights > 0u) {
        pbr_input.N = combed(pbr_input.N, along_v(pbr_input.N, wx, wy, dx, dy), normalize(pbr_input.V + lights.directional_lights[0].direction_to_light));
    }
    // (In the hollows of skin the light between is red.)
    let shade_ = select(vec3(mix(0.62, 1.0, sky)), mix(vec3(0.78, 0.56, 0.52), vec3(1.0), sky), kind == 1u);
    // (Less light comes into a cabin, by its windows; after dark hardly any of
    // the lamps', whose lights know no roof.)
    let cabin = people.look.x < 0.0;
    let night = people.lit.lamp.w;
    let shown = s.base * shade_ * select(1.0, 0.62, cabin);
    pbr_input.material.base_color = vec4(shown * select(1.0, mix(1.0, 0.32, night), cabin), 1.0);
    pbr_input.material.perceptual_roughness = s.rough;
    pbr_input.material.metallic = s.metal;
    pbr_input.material.reflectance = vec3(s.refl);
    pbr_input.diffuse_occlusion *= sky;
    // (Between houses there is little of the night sky to mirror.)
    pbr_input.specular_occlusion *= sky * mix(1.0, 0.3, night);
    // Selected or spotlit: lit in their own colors, bright at the edges.
    let marked = (s.base * 0.45 + 0.4 * pow(1.0 - ndv, 2.5)) * people.look.yzw;
    pbr_input.material.emissive += vec4(in.color.rgb * s.glow + marked, 0.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    // The street's light after dark, as on the walls behind them. (Metal has
    // it from around and not from ahead: half as much.)
    let street = street_on_body(in.world_position.xyz, pbr_input.N, people.lit, street_lit, street_between);
    out.color = vec4(out.color.rgb + shown * pbr_input.diffuse_occlusion * street * (1.0 - 0.5 * s.metal), out.color.a);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
