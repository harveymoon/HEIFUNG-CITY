//! [r45-polish] What a shader needs of the street's light after dark, and the
//! function everyone in the street is lit by (`street_lit` keeps the map; the
//! people stage, `examples/people_stage.rs`, draws with this part only).

use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;

/// What a shader needs for [`LIT_SRC`].
#[derive(ShaderType, Reflect, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct StreetLit {
    /// The map's corner (x, z) and how wide it is (m; 0: there is none yet).
    pub map: Vec4,
    /// The street's light now, as on its walls (`weathering::street_light`);
    /// w: how much night it is for the lamps, 0 to 1.
    pub lamp: Vec4,
}

/// The light on somebody or something that stands free.
pub(crate) const LIT_SRC: &str = r#"
struct StreetLit {
    map: vec4<f32>,
    lamp: vec4<f32>,
}

// What there is of the street's light around `p`: how much, the way it comes
// from (x, z; 0.5 is from above), how much of a neon street it is. (Off the
// map, and before there is one: a street like any other, without signs.)
fn street_around(p: vec3<f32>, lit: StreetLit, maps: texture_2d_array<f32>, between: sampler, layer: i32) -> vec4<f32> {
    let q = (p.xz - lit.map.xy) / max(lit.map.z, 1.0);
    if lit.map.z <= 0.0 || any(q < vec2(0.0)) || any(q > vec2(1.0)) {
        return select(vec4(0.0), vec4(0.5, 0.5, 0.5, 0.0), layer == 0);
    }
    return textureSampleLevel(maps, between, q, layer, 0.0);
}

// The street's light after dark on a side that faces `n`, at `p`, of a body
// that stands free: from where the street is and a little from above, less on
// its other side; and there the color of the signs on the walls.
fn street_on_body(p: vec3<f32>, n: vec3<f32>, lit: StreetLit, maps: texture_2d_array<f32>, between: sampler) -> vec3<f32> {
    if lit.lamp.w <= 0.0 {
        return vec3(0.0);
    }
    let here = street_around(p, lit, maps, between, 0);
    let side = here.yz * 2.0 - vec2(1.0);
    let ahead = 0.5 + 0.5 * dot(n, normalize(vec3(side.x, 0.6, side.y)));
    let behind = 0.5 - 0.5 * dot(n, normalize(vec3(side.x, -0.4, side.y)));
    let neon = street_around(p, lit, maps, between, 1).rgb;
    return lit.lamp.rgb * (here.x * mix(0.20, 1.0, ahead * ahead)) + neon * (lit.lamp.w * mix(0.15, 1.0, behind * behind));
}
"#;
