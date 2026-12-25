//! Roof gear: parapets of plant, water tanks, vents, dishes, solar arrays
//! and antennas.

#[allow(unused_imports)]
use super::*;

// ── roofs ────────────────────────────────────────────────────────────────────

/// Scatter rooftop clutter inside a footprint at height `y`.
pub fn roof_gear(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], y: f32, density: f32) {
    let area = polygon_area(poly).abs();
    let inner = offset_poly(poly, 1.3);
    if inner.len() < 3 {
        return;
    }
    let (lo, hi) = bounds(&inner);
    let n = ((area / 60.0) * density).round().clamp(0.0, 9.0) as i32;
    let f = &c.frame;
    let mut placed = 0;
    // [sc-cross] Stair housings so far: a roof has one (two on a floor
    // plate big enough to need a second escape stair: IBC 1006.3.4 allows
    // a single exit above the first storey only up to 4 flats a storey,
    // taken here as 600 m2 of plate), at least 8 m apart, clear of the
    // other gear. Up to a third of the roof's gear could be housings,
    // overlapping each other and the plant.
    let max_housings = if area > 600.0 { 2 } else { 1 };
    let mut housings: Vec<Vec2> = Vec::new();
    let mut gear: Vec<Vec2> = Vec::new();
    // Any of `pts` on the footprint (and a metre round) of a housing at `h`.
    let in_housing_of = |h: Vec2, pts: &[Vec2]| pts.iter().any(|p| (p.x - h.x).abs() < 1.3 + 1.0 && (p.y - h.y).abs() < 2.3 + 1.0);
    let in_housing = |p: Vec2, hs: &[Vec2]| hs.iter().any(|h| (p.x - h.x).abs() < 1.3 + 1.0 && (p.y - h.y).abs() < 2.3 + 1.0);
    for _ in 0..n * 6 {
        if placed >= n {
            break;
        }
        let p = Vec2::new(rng.random_range(lo.x..=hi.x), rng.random_range(lo.y..=hi.y));
        if !point_in_polygon(p, &inner) || in_housing(p, &housings) {
            continue;
        }
        placed += 1;
        gear.push(p);
        match rng.random_range(0..9) {
            0 | 1 => {
                let s = rng.random_range(0.8..1.6);
                // [r20-arch] A packaged condenser (PD7): the casing on two
                // sleepers, a fan in a guard on top, louvres down its sides
                // and the refrigerant pipes into the roof (near detail; the
                // base keeps the casing and a dark fan well).
                f.bx(g, Metal, p.x, y + 0.08 + s * 0.45, p.y, Vec3::new(s * 1.3, s * 0.9, s), mul(c.palette.steel, 0.85));
                let top = y + 0.08 + s * 0.9;
                g.part(Matte).quad_facing(
                    [
                        f.at(p.x - s * 0.38, top + 0.012, p.y - s * 0.38),
                        f.at(p.x + s * 0.38, top + 0.012, p.y - s * 0.38),
                        f.at(p.x + s * 0.38, top + 0.012, p.y + s * 0.38),
                        f.at(p.x - s * 0.38, top + 0.012, p.y + s * 0.38),
                    ],
                    Vec3::Y,
                    rgba(DARK),
                );
                g.lod(Lod::Near, |g| {
                    for dv in [-0.3f32, 0.3] {
                        f.bx(g, Matte, p.x, y + 0.04, p.y + dv * s, Vec3::new(s * 1.45, 0.08, 0.12), CHARCOAL);
                    }
                    fan_guard(g, f.to_world(p.x, p.y), top + 0.013, s * 0.34, f.yaw(), c.palette.steel);
                    louvres(g, f, Vec2::new(p.x, p.y), y + 0.08, s * 1.3, s * 0.9, s, 0.0, mul(c.palette.steel, 0.55));
                    pipe_pair(g, f, Vec2::new(p.x + s * 0.65, p.y + s * 0.25), y, y + 0.08 + s * 0.3, 0.9, mul(c.palette.steel, 0.5));
                });
            }
            2 => {
                let (s, col) = if rng.random_bool(0.5) { (Rust, c.palette.rust) } else { (Metal, mul(c.palette.steel, 0.8)) };
                water_tank(g, f, p, y, rng.random_range(0.9..1.4), rng.random_range(1.6..2.6), s, col)
            }
            3 => vent_stack(g, f, p, y, rng.random_range(0.25..0.45), rng.random_range(1.2..3.0), mul(c.palette.steel, 0.7)),
            4 => dish(g, f, p, y, rng.random_range(0.5..1.1), c.palette.steel),
            5 => antenna_mast(g, c, p, y, rng.random_range(4.0..10.0)),
            6 => solar_array(g, f, p, y, rng.random_range(2.0..4.0), rng.random_range(1.5..3.0), rng.random_range(0.0..1.5), c.palette.glass_dark),
            _ => {
                // Stair bulkhead over the top flight of a dog-leg stair
                // ([sc-buildings] it was 3.0 x 2.4 m, too short for a
                // stair): two 1.1 m flights side by side and their landings,
                // 2.6 x 4.6 m in plan (Approved Document K / IBC 1011:
                // goings of 0.28 m, 18 risers to a 3.1 m storey), 2.8 m
                // high over the 2.0 m headroom; a 1.0 x 2.1 m door. Left
                // out where it would hang over the roof's edge.
                let col = mul(pick(rng, &c.palette.concrete), 0.9);
                let (hx, hz) = (1.3f32, 2.3f32);
                let room = housings.len() < max_housings && housings.iter().all(|h| h.distance(p) >= 8.0) && !in_housing_of(p, &gear[..gear.len() - 1]);
                if room && [(-hx, -hz), (hx, -hz), (hx, hz), (-hx, hz)].iter().all(|&(du, dv)| point_in_polygon(Vec2::new(p.x + du, p.y + dv), poly)) {
                    housings.push(p);
                    // A centimetre and more apart by the order placed, so two
                    // that overlap never share a roof plane.
                    let bh = 2.8 + 0.013 * placed as f32;
                    f.bx(g, Concrete, p.x, y + bh * 0.5, p.y, Vec3::new(hx * 2.0, bh, hz * 2.0), col);
                    f.bx(g, Matte, p.x, y + 1.05, p.y - hz - 0.05, Vec3::new(1.0, 2.1, 0.08), DARK);
                }
            }
        }
    }
}

/// Rooftop tank on four legs. `s` is the drum's surface (rusted or painted
/// steel), passed explicitly rather than guessed from the colour.
#[allow(clippy::too_many_arguments)]
pub fn water_tank(g: &mut Geometry, f: &Frame, p: Vec2, y: f32, r: f32, h: f32, s: Surface, color: [f32; 3]) {
    let w = f.to_world(p.x, p.y);
    let legs = 1.0;
    for (du, dv) in [(-0.6f32, -0.6f32), (0.6, -0.6), (0.6, 0.6), (-0.6, 0.6)] {
        f.bx(g, Matte, p.x + du * r, y + legs * 0.5, p.y + dv * r, Vec3::new(0.12, legs, 0.12), CHARCOAL);
    }
    g.part(s).cylinder(w, r, r, y + legs, y + legs + h, 12, rgba(color));
    g.part(Metal).cylinder(w, r, r * 0.3, y + legs + h, y + legs + h + 0.5, 12, rgba(mul(color, 0.8)));
}

pub fn vent_stack(g: &mut Geometry, f: &Frame, p: Vec2, y: f32, r: f32, h: f32, color: [f32; 3]) {
    let w = f.to_world(p.x, p.y);
    g.part(Metal).cylinder(w, r, r, y, y + h, 10, rgba(color));
    g.part(Metal).cylinder(w, r * 1.4, r * 1.4, y + h, y + h + 0.3, 10, rgba(mul(color, 0.8)));
}

pub fn dish(g: &mut Geometry, f: &Frame, p: Vec2, y: f32, r: f32, color: [f32; 3]) {
    f.bx(g, Matte, p.x, y + 0.6, p.y, Vec3::new(0.1, 1.2, 0.1), CHARCOAL);
    let w = f.to_world(p.x, p.y);
    g.part(Metal).frustum(&MeshData::ngon(w, r * 0.2, 10, 0.0, y + 1.0), &MeshData::ngon(w + Vec2::new(0.0, 0.3), r, 10, 0.0, y + 1.4), rgba(color));
}

pub fn antenna_mast(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, h: f32) {
    let f = &c.frame;
    f.bx(g, Matte, p.x, y + h * 0.5, p.y, Vec3::new(0.25, h, 0.25), c.palette.steel);
    f.bx(g, Matte, p.x, y + h * 0.7, p.y, Vec3::new(1.4, 0.06, 0.06), c.palette.steel);
    aviation_light_local(g, f, c.palette, p.x, y + h + 0.15, p.y, 0.35);
}

#[allow(clippy::too_many_arguments)]
pub fn solar_array(g: &mut Geometry, f: &Frame, p: Vec2, y: f32, w: f32, d: f32, yaw: f32, color: [f32; 3]) {
    f.bx_yaw(g, Glass, p.x, y + 0.6, p.y, Vec3::new(w, 0.08, d), color, yaw);
    f.bx_yaw(g, Matte, p.x, y + 0.3, p.y, Vec3::new(w * 0.8, 0.6, 0.1), CHARCOAL, yaw);
}

/// The paint of a landing pad, its ring and its H, and the lamps on its rim.
const PAD_DECK: [f32; 3] = [0.062, 0.078, 0.072];
const PAD_LINE: [f32; 3] = [0.60, 0.59, 0.54];
const PAD_LAMP: [f32; 3] = [0.4, 2.0, 0.6];

/// A landing pad of radius `r`, its deck `y + 0.36` up: dark paint with a
/// white ring and an H on it, and small lamps around the rim that are lit
/// after dark. [r45-polish] Paint, not light: a deck that glowed took no
/// shadow, and what stood on it seemed to float.
pub fn helipad(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, r: f32) {
    const SIDES: usize = 24;
    let f = &c.frame;
    let w = f.to_world(p.x, p.y);
    let top = y + 0.36;
    g.part(Concrete).cylinder(w, r, r, y, y + 0.3, SIDES, rgba(mul(c.palette.concrete(0), 0.8)));
    let m = g.part(Matte);
    m.cylinder_capped(w, r * 0.92, r * 0.92, y + 0.3, top, SIDES, false, false, rgba(PAD_DECK));
    // The paint lies side by side at one height, no sheet over another.
    let ring = |k: f32| MeshData::ngon(w, r * k, SIDES, 0.0, top);
    for (out, inn, col) in [(ring(0.92), ring(0.80), PAD_DECK), (ring(0.80), ring(0.74), PAD_LINE)] {
        for i in 0..SIDES {
            let j = (i + 1) % SIDES;
            m.quad_facing([out[i], out[j], inn[j], inn[i]], Vec3::Y, rgba(col));
        }
    }
    m.cap(&ring(0.74), Vec3::Y, rgba(PAD_DECK));
    let stroke = r * 0.09;
    f.bx(g, Matte, p.x, top + 0.01, p.y, Vec3::new(r * 0.7 - stroke, 0.04, stroke), PAD_LINE);
    for side in [-0.35, 0.35] {
        f.bx(g, Matte, p.x + r * side, top + 0.01, p.y, Vec3::new(stroke, 0.04, r * 0.8), PAD_LINE);
    }
    let from = g.part(Glow).positions.len();
    for k in 0..12 {
        let a = (k as f32 + 0.5) * std::f32::consts::TAU / 12.0;
        let q = p + Vec2::new(a.cos(), a.sin()) * (r * 0.96);
        f.bx(g, Glow, q.x, y + 0.36, q.y, Vec3::new(0.18, 0.12, 0.18), PAD_LAMP);
    }
    mark_glow(g, from, NIGHT_MARK);
    g.pads.push(Vec3::new(w.x, top, w.y));
}

/// Big HVAC / chiller unit with fan rings on top.
#[allow(clippy::too_many_arguments)]
pub fn chiller(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, w: f32, d: f32, yaw: f32, color: [f32; 3]) {
    let f = &c.frame;
    let h = 2.2;
    f.bx_yaw(g, Panel, p.x, y + h * 0.5, p.y, Vec3::new(w, h, d), color, yaw);
    let fans = (w / 2.2).floor().max(1.0) as i32;
    let (s, co) = yaw.sin_cos();
    for i in 0..fans {
        let t = -w * 0.5 + (i as f32 + 0.5) * (w / fans as f32);
        let q = Vec2::new(p.x + t * co, p.y + t * s);
        let wq = f.to_world(q.x, q.y);
        let fr = (0.9f32).min(d * 0.4);
        g.part(Matte).cylinder(wq, fr, fr, y + h, y + h + 0.3, 12, rgba(DARK));
        // [r20-arch] A guard over the fan (near detail).
        g.lod(Lod::Near, |g| fan_guard(g, wq, y + h + 0.323, fr * 0.96, f.yaw() + yaw, mul(color, 0.8)));
    }
    // [r20-arch] Louvred coil panels down the long sides and the chilled
    // water pipes out of one end into the roof (near detail; PD7).
    g.lod(Lod::Near, |g| {
        louvres(g, f, p, y, w, h * 0.8, d, yaw, mul(color, 0.6));
        // Out of whichever end has roof (lot) beyond it, else none.
        for side in [1.0f32, -1.0] {
            let end = Vec2::new(p.x + side * (w * 0.5 + 0.05) * co, p.y + side * (w * 0.5 + 0.05) * s);
            let reach = 1.1 * side;
            let tip = end + Vec2::new(reach, 0.16);
            if c.inside_local(end) && c.inside_local(tip) && c.inside_local(Vec2::new(tip.x, end.y)) {
                pipe_pair(g, f, end, y, y + 0.7, reach, mul(color, 0.7));
                break;
            }
        }
    });
}

/// [r20-arch] A fan guard lying on a unit's top at world `w`, height `y`:
/// a ring and two crossed bars over the dark fan well, turned by `yaw`.
pub fn fan_guard(g: &mut Geometry, w: Vec2, y: f32, r: f32, yaw: f32, color: [f32; 3]) {
    let m = g.part(Matte);
    let col = rgba(color);
    let ring: Vec<Vec3> = MeshData::ngon(w, r, 12, 0.0, y);
    let inner: Vec<Vec3> = MeshData::ngon(w, r * 0.86, 12, 0.0, y);
    for i in 0..12 {
        let j = (i + 1) % 12;
        m.quad_facing([inner[i], inner[j], ring[j], ring[i]], Vec3::Y, col);
    }
    // The hub and the bars across it.
    let (sn, cs) = yaw.sin_cos();
    for (ax, az) in [(cs, sn), (-sn, cs)] {
        let a = Vec3::new(ax, 0.0, az);
        let b = Vec3::new(-az, 0.0, ax) * 0.025;
        let o = Vec3::new(w.x, y + 0.004, w.y);
        m.quad_facing([o - a * r - b, o + a * r - b, o + a * r + b, o - a * r + b], Vec3::Y, col);
    }
    let hub: Vec<Vec3> = MeshData::ngon(w, r * 0.16, 6, 0.0, y + 0.008);
    m.quad_facing([hub[0], hub[1], hub[2], hub[3]], Vec3::Y, col);
    m.quad_facing([hub[3], hub[4], hub[5], hub[0]], Vec3::Y, col);
}

/// [r20-arch] Louvre slats down the two long sides of a unit `w` long,
/// `h` high, `d` deep standing at lot-local `p` on `y`, turned `yaw` from
/// the frame: a dark slat decal every 12 cm, 1 cm proud.
#[allow(clippy::too_many_arguments)]
pub fn louvres(g: &mut Geometry, f: &Frame, p: Vec2, y: f32, w: f32, h: f32, d: f32, yaw: f32, color: [f32; 3]) {
    let (sn, cs) = yaw.sin_cos();
    let along = Vec2::new(cs, sn);
    let across = Vec2::new(-sn, cs);
    let n = ((h - 0.2) / 0.12).floor().clamp(1.0, 14.0) as i32;
    let m = g.part(Matte);
    let col = rgba(color);
    for side in [-1.0f32, 1.0] {
        let out = across * side;
        let o3 = f.dir3(out);
        let base = p + out * (d * 0.5 + 0.011);
        for k in 0..n {
            let yy = y + 0.12 + k as f32 * 0.12;
            let (a, b) = (base - along * (w * 0.5 - 0.1), base + along * (w * 0.5 - 0.1));
            m.quad_facing([f.at(a.x, yy, a.y), f.at(b.x, yy, b.y), f.at(b.x, yy + 0.05, b.y), f.at(a.x, yy + 0.05, a.y)], o3, col);
        }
    }
}

/// [r20-arch] Two insulated pipes from a unit's side at lot-local `p`,
/// height `y1`, out `reach` m along the frame's u and down into the roof
/// at `y0`.
pub fn pipe_pair(g: &mut Geometry, f: &Frame, p: Vec2, y0: f32, y1: f32, reach: f32, color: [f32; 3]) {
    let m = g.part(Matte);
    let col = rgba(color);
    for (k, dv) in [0.0f32, 0.16].into_iter().enumerate() {
        let yy = y1 - k as f32 * 0.14;
        let a = f.at(p.x, yy, p.y + dv);
        let b = f.at(p.x + reach, yy, p.y + dv);
        let c = f.at(p.x + reach, y0, p.y + dv);
        m.beam(a, b, 0.07, col);
        m.beam(b + Vec3::Y * 0.035, c, 0.07, col);
    }
}

// ── [pt-visual] green and solar roofs ───────────────────────────────────────

/// A planted roof on a flat roof at `y`: sedum over the whole roof inside
/// the parapet, shrub beds in rows, a gravel path down the middle. No random
/// draws: high-end buildings that take one keep the rest of their look.
pub fn green_roof(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let inner = super::offset_poly(poly, 0.7);
    if inner.len() < 3 || polygon_area(&inner).abs() < 12.0 {
        return;
    }
    super::ground(g, f, Foliage, &inner, y + 0.12, super::mul(pal.foliage, 0.75));
    let (lo, hi) = super::bounds(&inner);
    // Shrub beds on a 3 m grid, with a gap row for the path.
    let mid = (lo.y + hi.y) * 0.5;
    let mut v = lo.y + 1.5;
    while v < hi.y - 1.0 {
        if (v - mid).abs() > 1.2 {
            let mut u = lo.x + 1.5;
            while u < hi.x - 1.0 {
                let p = Vec2::new(u, v);
                if point_in_polygon(p, &inner) && super::distance_to_boundary(p, &inner) > 0.8 {
                    let k = ((u * 7.3 + v * 3.1).abs() as i32) % 3;
                    let s = [0.9f32, 1.2, 0.7][k as usize];
                    f.bx(g, Foliage, p.x, y + 0.12 + s * 0.3, p.y, Vec3::new(s, s * 0.6, s), super::mul(pal.foliage, 0.9 + 0.1 * k as f32));
                }
                u += 4.0;
            }
        }
        v += 4.0;
    }
    let path = [Vec2::new(lo.x, mid - 0.5), Vec2::new(hi.x, mid - 0.5), Vec2::new(hi.x, mid + 0.5), Vec2::new(lo.x, mid + 0.5)];
    let clipped: Vec<Vec2> = path.iter().map(|p| super::clamp_into(&inner, *p)).collect();
    if polygon_area(&clipped).abs() > 2.0 {
        super::ground(g, f, Paving, &clipped, y + 0.16, super::mul(pal.paving, 1.1));
    }
}

/// Solar panels in rows across a flat roof at `y`, tilted towards the
/// equator side of the lot, a walkway every few rows. Hash-free and
/// draw-free like [`green_roof`].
pub fn solar_roof(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let inner = super::offset_poly(poly, 1.2);
    if inner.len() < 3 || polygon_area(&inner).abs() < 16.0 {
        return;
    }
    let (lo, hi) = super::bounds(&inner);
    let (pw, pd) = (1.9f32, 1.1f32);
    let mut row = 0;
    let mut v = lo.y + pd;
    while v < hi.y - pd * 0.5 {
        row += 1;
        if row % 4 != 0 {
            let mut u = lo.x + pw * 0.5 + 0.2;
            while u < hi.x - pw * 0.5 {
                let corners = [Vec2::new(u - pw * 0.5, v - pd * 0.5), Vec2::new(u + pw * 0.5, v - pd * 0.5), Vec2::new(u + pw * 0.5, v + pd * 0.5), Vec2::new(u - pw * 0.5, v + pd * 0.5)];
                if corners.iter().all(|p| point_in_polygon(*p, &inner)) {
                    // One tilted quad a panel (a roof holds hundreds), low
                    // edge to the front.
                    let (x0, x1, v0, v1) = (u - pw * 0.5 + 0.05, u + pw * 0.5 - 0.05, v - pd * 0.5, v + pd * 0.5);
                    g.part(Glass).quad_facing([f.at(x0, y + 0.3, v0), f.at(x1, y + 0.3, v0), f.at(x1, y + 0.75, v1), f.at(x0, y + 0.75, v1)], Vec3::Y, rgba(pal.glass_dark));
                }
                u += pw + 0.15;
            }
            // The row's rack: a rail under its high edge.
            let rv = v + pd * 0.4;
            let xs: Vec<f32> = (0..=((hi.x - lo.x) as i32)).map(|k| lo.x + k as f32).filter(|x| point_in_polygon(Vec2::new(*x, rv), &inner)).collect();
            if let (Some(&x0), Some(&x1)) = (xs.first(), xs.last()) {
                let (a, b) = (Vec2::new(x0, rv), Vec2::new(x1, rv));
                g.part(Matte).beam(f.at(a.x, y + 0.36, a.y), f.at(b.x, y + 0.36, b.y), 0.12, rgba(CHARCOAL));
            }
        }
        v += pd + 0.55;
    }
}

/// [r41-districts] A patch of other covering on one slope of a gable roof
/// that `house_roof` drew (`host`, over `span`): from `a0` to `a1` along
/// the ridge and from `b0` to `b1` out from it (metres, on the side `side`
/// of the ridge, +1 or -1), `lift` over the covering, in surface `s`, its
/// colour `top` at the ridge end and `low` at the eave end (vertex
/// colours: moss and soot gather low). The base mesh, two triangles: a
/// house in a terrace re-roofed in other slates or concrete tiles, a slope
/// gone green, is what tells one roof from the next from a few blocks off
/// (a row under one flat colour read as one long lid). Nothing is drawn
/// where a corner is off the roof.
#[allow(clippy::too_many_arguments)]
pub(crate) fn slope_patch(
    g: &mut Geometry,
    c: &Ctx,
    host: &super::super::kit::HostRoof,
    span: &super::super::kit::RoofSpan,
    side: f32,
    a0: f32,
    a1: f32,
    b0: f32,
    b1: f32,
    lift: f32,
    s: Surface,
    top: [f32; 3],
    low: [f32; 3],
) {
    let f = &c.frame;
    let mut q = [Vec3::ZERO; 4];
    for (k, (a, b)) in [(a0, b0), (a1, b0), (a1, b1), (a0, b1)].into_iter().enumerate() {
        let p = span.at(a, side * b);
        let Some(y) = host.cover_at(p) else { return };
        q[k] = f.at2(p, y + lift);
    }
    let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
    let n = if n.y < 0.0 { -n } else { n };
    let m = g.part(s);
    let first = m.positions.len();
    m.quad_facing(q, n, rgba(top));
    // Ridge end `top`, eave end `low`.
    let (ya, yb) = (q[0].y.min(q[3].y), q[0].y.max(q[3].y));
    for v in first..m.positions.len() {
        let t = ((m.positions[v][1] - ya) / (yb - ya).max(1e-3)).clamp(0.0, 1.0);
        m.colors[v] = rgba(mix(low, top, t));
    }
}
