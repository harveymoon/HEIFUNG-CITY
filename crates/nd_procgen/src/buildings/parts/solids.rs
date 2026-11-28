//! Solids from lot-local outlines: extrusions, lofts, bands, ground plates
//! and decals on faces.

#[allow(unused_imports)]
use super::*;

// ── solids ───────────────────────────────────────────────────────────────────

pub fn extrude(g: &mut Geometry, f: &Frame, s: Surface, poly: &[Vec2], y0: f32, y1: f32, color: [f32; 3]) {
    if poly.len() < 3 {
        return;
    }
    g.part(s).frustum(&f.poly3(poly, y0), &f.poly3(poly, y1), rgba(color));
}

/// Solid between two polygons with the same vertex count.
pub fn loft(g: &mut Geometry, f: &Frame, s: Surface, bottom: &[Vec2], top: &[Vec2], y0: f32, y1: f32, color: [f32; 3]) {
    if bottom.len() < 3 || bottom.len() != top.len() {
        return;
    }
    g.part(s).frustum(&f.poly3(bottom, y0), &f.poly3(top, y1), rgba(color));
}

/// [`loft`] with only the caps asked for: a section of a stack whose
/// neighbours share its end rings.
#[allow(clippy::too_many_arguments)]
pub fn loft_capped(g: &mut Geometry, f: &Frame, s: Surface, bottom: &[Vec2], top: &[Vec2], y0: f32, y1: f32, cap_bottom: bool, cap_top: bool, color: [f32; 3]) {
    if bottom.len() < 3 || bottom.len() != top.len() {
        return;
    }
    g.part(s).frustum_capped(&f.poly3(bottom, y0), &f.poly3(top, y1), cap_bottom, cap_top, rgba(color));
}

/// The sides of a solid between two polygons, without its caps: a floor
/// band proud of a shaft, whose caps would lie in the shaft's own.
#[allow(clippy::too_many_arguments)]
pub fn band(g: &mut Geometry, f: &Frame, s: Surface, bottom: &[Vec2], top: &[Vec2], y0: f32, y1: f32, color: [f32; 3]) {
    if bottom.len() < 3 || bottom.len() != top.len() {
        return;
    }
    g.part(s).band(&f.poly3(bottom, y0), &f.poly3(top, y1), rgba(color));
}

pub fn ground(g: &mut Geometry, f: &Frame, s: Surface, poly: &[Vec2], y: f32, color: [f32; 3]) {
    let world: Vec<Vec2> = poly.iter().map(|p| f.to_world(p.x, p.y)).collect();
    let color = if s == Surface::Foliage { lot_lawn(color, f.center) } else { color };
    g.part(s).ground_polygon(&world, y, rgba(color));
}

/// [`ground`] without the lawn toning: parks, whose lawns are already
/// toned by `park.rs lawn_colour`.
pub fn ground_plain(g: &mut Geometry, f: &Frame, s: Surface, poly: &[Vec2], y: f32, color: [f32; 3]) {
    let world: Vec<Vec2> = poly.iter().map(|p| f.to_world(p.x, p.y)).collect();
    g.part(s).ground_polygon(&world, y, rgba(color));
}

/// [r20-scene] (PD11) A lot's lawn, toned the way round 19 toned the parks'
/// (`park.rs lawn_colour`): about a quarter of the way to grey, then drifted
/// towards straw by 4-20 % and lit 0.86-1.0 by a hash of the lot's centre,
/// so neighbouring lawns differ a little and none is the saturated toy green
/// the styles' palettes gave (capsule and garden lawns read sRGB ~110, 180,
/// 100 in sun). Only greens are touched (a coloured mat or plaza laid as
/// `Foliage` keeps its colour). Deterministic: a hash, no RNG.
pub fn lot_lawn(color: [f32; 3], at: Vec2) -> [f32; 3] {
    if !(color[1] > color[0] && color[1] > color[2]) {
        return color;
    }
    let lum = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
    let grey = mix(color, [lum, lum, lum], 0.28);
    let h = crate::hash::hash2((at.x * 4.0).round() as i64 as u64, (at.y * 4.0).round() as i64 as u64);
    let (h1, h2) = ((h & 0xFFFF) as f32 / 65535.0, ((h >> 16) & 0xFFFF) as f32 / 65535.0);
    let straw = [lum * 1.22, lum * 1.08, lum * 0.62];
    mul(mix(grey, straw, 0.04 + 0.16 * h1), 0.86 + 0.14 * h2)
}

/// The parcel inset by `inset`, floored with `s` at ground level: the yard
/// nearly every industrial, transport and civic style starts from.
pub fn yard(g: &mut Geometry, c: &Ctx, inset: f32, s: Surface, color: [f32; 3]) -> Vec<Vec2> {
    let poly = offset_poly(&c.lot_poly, inset);
    ground(g, &c.frame, s, &poly, 0.03, color);
    poly
}

/// One quad on a face: `w` along it, `h` high, centred `t` from the middle
/// and `d` proud of the wall, facing the way the face does. Two triangles,
/// four vertices, for every pane, frame, sign letter, LED cell and stain
/// that a closed box used to spend twelve on.
#[allow(clippy::too_many_arguments)]
pub fn decal(g: &mut Geometry, f: &Frame, s: Surface, face: &Face, t: f32, y: f32, d: f32, w: f32, h: f32, color: [f32; 3]) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let centre = f.at2(face.at(t, d), y);
    let along = f.dir3(face.tangent);
    let out = f.dir3(face.out);
    g.part(s).decal(centre, along, Vec3::Y, w, h, out, rgba(color));
}

/// Low wall along every edge of a footprint, on the inside of the edge.
/// [r20-photo] Capped with a coping (mid detail): a pale slab 5 cm wider than the wall
/// each side (so it throws a drip shadow down the face), set 2 cm into the
/// wall's top so the two never share a plane. A roof edge used to end in
/// the wall's own square top.
pub fn parapet(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, h: f32, thick: f32, s: Surface, color: [f32; 3]) {
    let coping = mix(mul(color, 1.1), super::SILL_STONE, 0.45);
    for face in c.faces(poly) {
        face.bx(g, &c.frame, s, 0.0, y + h * 0.5, -thick * 0.5, Vec3::new(face.len + thick, h, thick), color);
        if h >= 0.25 && thick >= 0.08 {
            g.lod(Lod::Mid, |g| face.bx(g, &c.frame, Concrete, 0.0, y + h + 0.027, -thick * 0.5, Vec3::new(face.len + thick + 0.094, 0.093, thick + 0.094), coping));
        }
    }
}

/// [r20-photo] A base course (mid detail) round a mass's foot: a darker band of cast
/// stone 0.55 m high standing 3.5 cm proud of the wall, so the building
/// meets its paving with a plinth instead of a wall cut off at the ground.
/// Behind shopfront glass (4 cm), roller doors (5 cm) and the entrances'
/// porches; in front of the frames and grime (2-3 cm).
pub fn base_course(g: &mut Geometry, c: &Ctx, poly: &[Vec2], wall: [f32; 3]) {
    let col = mix(mul(wall, 0.62), [0.33, 0.32, 0.3], 0.45);
    g.lod(Lod::Mid, |g| cornice(g, c, poly, 0.275, 0.55, 0.025, Concrete, col));
}

/// [`parapet`] without the coping: the walled city's rough cells, whose
/// roofs are a jumble of bare wall tops (and whose detail is at its budget).
pub fn parapet_bare(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, h: f32, thick: f32, s: Surface, color: [f32; 3]) {
    for face in c.faces(poly) {
        face.bx(g, &c.frame, s, 0.0, y + h * 0.5, -thick * 0.5, Vec3::new(face.len + thick, h, thick), color);
    }
}

/// Band that stands proud of every edge (floor plates, string courses).
pub fn cornice(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, h: f32, proud: f32, s: Surface, color: [f32; 3]) {
    for face in c.faces(poly) {
        face.bx(g, &c.frame, s, 0.0, y, proud * 0.5, Vec3::new(face.len + proud * 2.0, h, proud + 0.02), color);
    }
}

/// Columns spaced along the edges of a footprint, slightly inside it.
#[allow(clippy::too_many_arguments)]
pub fn pilotis(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y0: f32, y1: f32, spacing: f32, size: f32, s: Surface, color: [f32; 3]) {
    for face in c.faces(poly) {
        if face.len < size * 2.5 {
            continue;
        }
        let n = (face.len / spacing).floor().max(1.0) as i32;
        for k in 0..=n {
            let t = -face.len * 0.5 + k as f32 * (face.len / n as f32);
            let t = t.clamp(-face.len * 0.5 + size, face.len * 0.5 - size);
            face.bx(g, &c.frame, s, t, (y0 + y1) * 0.5, -size * 0.6, Vec3::new(size, y1 - y0, size), color);
        }
    }
}

/// Steps around a footprint.
pub fn plinth(g: &mut Geometry, c: &Ctx, poly: &[Vec2], steps: usize, rise: f32, tread: f32, s: Surface, color: [f32; 3]) {
    for k in 0..steps {
        let p = offset_poly(poly, -(tread * (steps - k) as f32));
        // Steps that would spill over the lot edge are dropped.
        let p = if c.all_inside(&p) { p } else { fit_inside(c, &p) };
        extrude(g, &c.frame, s, &p, 0.0, rise * (k + 1) as f32, color);
    }
}
