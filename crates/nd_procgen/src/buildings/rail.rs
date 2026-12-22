//! Railway stations and freight yards. Both sit on a lot that fronts a
//! street and back onto the track: the station has its hall at the road
//! and a canopied platform along the rails; the yard has a warehouse at
//! the road, an apron and a gantry crane along the rails.

use super::parts::*;
use super::{BuildingRules, Ctx, Face, Frame};
use crate::palette::Palette;
use nd_sim::{rng_for, LandUse, Tier};
use crate::surface::{Geometry, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;
use std::f32::consts::FRAC_PI_2;

pub fn station(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    if c.rail.is_none() {
        return;
    }
    // Forecourt the whole lot, paved.
    ground(g, f, Paving, &offset_poly(&c.lot_poly, 0.3), 0.04, mul(pal.paving, 1.1));
    // Hall: on the road half of the lot, as wide as the lot allows.
    let poly = &c.poly;
    let (lo, hi) = bounds(poly);
    let hall = fit_inside(c, &rect((lo.x + hi.x) * 0.5, lo.y + (hi.y - lo.y) * 0.32, (hi.x - lo.x) * 0.42, (hi.y - lo.y) * 0.22));
    let h = 8.0;
    let brick = pick(rng, &pal.brick);
    extrude(g, f, Brick, &hall, 0.0, h, brick);
    cornice(g, c, &hall, h - 0.5, 1.0, 0.4, Stone, mul(pal.stone, 1.3));
    let front = c.front_face(&hall);
    // Tall arched glass front with a canopy and a clock.
    front.bx(g, f, Glass, 0.0, h * 0.5, 0.06, Vec3::new((front.len * 0.7).max(3.0), h * 0.7, 0.1), pick(rng, &pal.glass));
    front.bx(g, f, Glow, 0.0, h * 0.5, 0.0, Vec3::new((front.len * 0.66).max(2.6), h * 0.62, 0.08), mul(pal.window_warm, 0.55));
    canopy(g, c, &front, 0.0, 4.0, (front.len * 0.8).max(4.0), 3.0, mul(pal.steel, 0.9));
    front.bx(g, f, Panel, 0.0, h + 1.0, -0.6, Vec3::new(2.0, 2.0, 0.6), mul(pal.plaster(0), 1.1));
    front.decal(g, f, Glow, 0.0, h + 1.0, -0.29, 1.2, 1.2, pal.chalk);
    sign_board(g, c, rng, &front, 0.0, h - 1.4, (front.len * 0.6).min(14.0), 1.0);
    for face in c.faces(&hall) {
        if !face.is_front && face.len > 5.0 {
            station_windows(g, c, &face, h, brick);
        }
        // [r41-industry] Brick piers, a stone string course and plinth, rain
        // runs under the cornice.
        station_dress(g, c, &face, h, brick);
    }
    // [r41-industry] Rebuilt patches in the brick (base), and a hipped
    // slate roof over the hall (base: the station's silhouette), with the
    // kit's fascia and gutters (recorded for the downpipes).
    dress_block(g, c, &hall, 0.6, h - 0.6, h, WallMat::Brick, brick, 0x57A0);
    if super::kit::rectangular_enough(&hall, front.out) {
        let (lo2, hi2) = bounds(&hall);
        let (cx, cy, hw, hd) = ((lo2.x + hi2.x) * 0.5, (lo2.y + hi2.y) * 0.5, (hi2.x - lo2.x) * 0.5 + 0.3, (hi2.y - lo2.y) * 0.5 + 0.3);
        let rise = (hd * 0.55).clamp(1.5, 3.6);
        let ridge_half = (hw - hd).max(0.3);
        let bottom = rect(cx, cy, hw, hd);
        let top = rect(cx, cy, ridge_half, 0.08);
        let slate = mix([0.2, 0.22, 0.25], pal.rust_stain, 0.1 * c.wear);
        loft(g, f, Shingles, &bottom, &top, h + 0.02, h + 0.02 + rise, slate);
        super::kit::roof_trim(g, c, &bottom, &top, h + 0.02, h + 0.02 + rise, slate);
    }
    // [r41-industry] The glass front's mullions and transoms, three doors
    // at its foot on the forecourt (0..2.4 m, the plinth cut back for
    // them), a clock face with hands. Mullions that would cross a door
    // start at the door head's transom.
    let gw = (front.len * 0.7).max(3.0);
    let door_head = STATION_DOOR_H + 0.1;
    g.lod(crate::surface::Lod::Mid, |g| {
        let n = ((gw / 1.6) as i32).max(2);
        let top = h * 0.85;
        for i in 0..=n {
            let t = -gw * 0.5 + gw * i as f32 / n as f32;
            let y0 = if t.abs() < STATION_DOORS_HALF + 0.1 { door_head } else { h * 0.15 };
            front.bx(g, f, Metal, t, (y0 + top) * 0.5, 0.15, Vec3::new(0.09, top - y0, 0.09), mul(pal.steel, 0.45));
        }
        for y in [door_head + 0.04, h * 0.5 + 0.6, h * 0.75] {
            front.bx(g, f, Metal, 0.0, y, 0.15, Vec3::new(gw, 0.08, 0.09), mul(pal.steel, 0.45));
        }
    });
    for k in [-1.0f32, 0.0, 1.0] {
        // A dark frame, the door leaf on it, and a threshold plate.
        front.decal(g, f, Matte, k * 1.5, STATION_DOOR_H * 0.5 + 0.02, 0.12, 1.42, STATION_DOOR_H + 0.04, CHARCOAL);
        front.decal(g, f, Matte, k * 1.5, STATION_DOOR_H * 0.5, 0.13, 1.3, STATION_DOOR_H, mul(pal.steel, 0.3));
        front.bx(g, f, Stone, k * 1.5, 0.055, 0.2, Vec3::new(1.4, 0.03, 0.4), mul(pal.stone, 1.1));
    }
    g.lod(crate::surface::Lod::Near, |g| {
        let at = |a: f32, r: f32| front.at(r * a.cos(), -0.27).extend(h + 1.0 + r * a.sin());
        for (a, r) in [(1.2f32, 0.42f32), (0.2, 0.3)] {
            let c0 = at(0.0, 0.0);
            let e = at(a, r);
            let pa = f.at2(c0.truncate(), c0.z);
            let pb = f.at2(e.truncate(), e.z);
            flat_bar(g.part(Matte), pa, pb, 0.06, f.dir3(front.out), CHARCOAL);
        }
    });
    platform(g, c, rng, poly_center(&hall));
    // Forecourt: taxi rank, bins, bollards, a lamp.
    let gate = c.front_face(&offset_poly(&c.lot_poly, 0.3));
    for s in [-1.0f32, 1.0] {
        let p = gate.at(s * gate.len * 0.3, -4.0);
        if vehicle_fits(c, p, 0.0, Vehicle::Car) {
            let col = pick(rng, &pal.car_colors);
            vehicle(g, f, pal, rng, p, 0.0, 0.0, Vehicle::Car, col);
        }
    }
    // [bike-parking] The bike racks are the city's (`render/bike_racks.rs`,
    // live, with the bikes the sim parks there), not drawn into the mesh.
    bollards(g, c, &gate, 6, -1.0);
    lamp_post(g, f, gate.at(gate.len * 0.42, -1.6), 5.0, pal.lamp);
}

/// [r41-industry] A station hall's side wall windows, one pair a bay
/// between the piers (`station_dress`'s spacing): a tall window under the
/// string course and a shorter clerestory light over it, set into the
/// brick with a stone sill and a brick lintel (`dressed_window`), lit warm by
/// hash.
fn station_windows(g: &mut Geometry, c: &Ctx, face: &Face, h: f32, brick: [f32; 3]) {
    let n = ((face.len / 4.0) as i32).max(1);
    let bay = (face.len - 0.6) / n as f32;
    let look = WinLook { bars: (2, 4), ..WinLook::brick(mul(c.palette.steel, 0.4), brick) };
    let w = (bay * 0.42).min(1.7);
    if w < 0.6 {
        return;
    }
    let k0 = fkey(face);
    for i in 0..n {
        let t = -face.len * 0.5 + 0.3 + (i as f32 + 0.5) * bay;
        for (j, (y, wh)) in [(1.2 + (h * 0.5 - 1.6) * 0.5, h * 0.5 - 1.6), (h * 0.5 + 0.55 + (h * 0.26) * 0.5, h * 0.26)].into_iter().enumerate() {
            let k = k0.wrapping_add((i * 2 + j as i32) as u64);
            let pane = if h01(c, 0x57A1, k) < c.lit_chance() { Pane::Lit(mul(c.palette.window_warm, 0.55 + 0.3 * h01(c, 0x57A2, k))) } else { Pane::Dark };
            dressed_window(g, c, face, t, y, w, wh, &look, pane, k);
        }
    }
}

/// [r41-industry] The station's front doors: three 1.3 m leaves 1.5 m
/// apart, standing on the forecourt.
const STATION_DOOR_H: f32 = 2.4;
const STATION_DOORS_HALF: f32 = 1.5 + 0.71;

/// [r41-industry] A station hall's wall: brick piers every ~4 m, a stone
/// string course and plinth (Mid), rain runs under the cornice (base).
fn station_dress(g: &mut Geometry, c: &Ctx, face: &Face, h: f32, brick: [f32; 3]) {
    let f = &c.frame;
    if face.len < 3.0 {
        return;
    }
    streaks(g, c, face, h - 0.6, (face.len / 4.0) as i32 + 1, Brick, brick, false, 125);
    let stone = mul(c.palette.stone, 1.25);
    g.lod(crate::surface::Lod::Mid, |g| {
        let n = ((face.len / 4.0) as i32).max(1);
        for i in 0..=n {
            let t = -face.len * 0.5 + 0.3 + (face.len - 0.6) * i as f32 / n as f32;
            if face.is_front && t.abs() < (face.len * 0.36).max(1.6) {
                continue;
            }
            face.bx(g, f, Brick, t, (h - 0.6) * 0.5, 0.123, Vec3::new(0.6, h - 0.6, 0.246), mul(brick, 0.92));
        }
        // The plinth, cut back to the ground at the front's doors.
        if face.is_front {
            let gap = STATION_DOORS_HALF + 0.05;
            let side = face.len * 0.5 - gap;
            if side > 0.2 {
                for s in [-1.0f32, 1.0] {
                    face.bx(g, f, Stone, s * (gap + side * 0.5), 0.3, 0.083, Vec3::new(side, 0.6, 0.166), stone);
                }
            }
        } else {
            face.bx(g, f, Stone, 0.0, 0.3, 0.083, Vec3::new(face.len, 0.6, 0.166), stone);
        }
        if !face.is_front {
            face.bx(g, f, Stone, 0.0, h * 0.5, 0.143, Vec3::new(face.len, 0.22, 0.286), stone);
        }
    });
}

/// [sc-street] The platform edge's offset from the track's centre line.
pub const PLATFORM_EDGE: f32 = 1.65;

/// The platform along the track, with a canopy on posts, benches, lamps, a
/// yellow line and name boards, and a ramped path to it from `from` (a
/// lot-local point: the hall's middle). Shared by the railway station and
/// the Central Station (`subway::central_station`), whose platform is the
/// link's longer one.
pub fn platform(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, from: Vec2) {
    let f = &c.frame;
    let pal = c.palette;
    let Some(link) = c.rail.as_ref() else { return };
    let [pa, pb] = link.platform;
    let along = link.along();
    let out = Vec2::new(-along.y, along.x) * link.side;
    let length = pa.distance(pb);
    let concrete = mul(pal.concrete(0), 1.2);
    // [sc-street] The platform's edge 1.65 m off the track's centre line
    // (EN 15273-3 / TSI PRM: about 1.65 m for 550-760 mm platforms on
    // standard gauge), its top 0.95 m over the ground, 0.57 m over the rail
    // (TSI's 550 mm). The edge stood 2.5 m off the centre line: a metre's
    // gap to the side of a 2.86 m coach. Its back stays where it was.
    // [r41-rail] (second pass) With no room across a double line, an
    // island platform between the tracks instead (the near track bent out
    // round it), reached over a footbridge.
    if link.island() {
        island_platform(g, pal, rng, link, out, along);
    } else {
        let edge_in = nd_sim::roads::RAIL_HALF_WIDTH + 1.4 - PLATFORM_EDGE;
        let edge_a = pa - out * edge_in;
        let edge_b = pb - out * edge_in;
        let width = edge_in + 2.7;
        g.part(Concrete).path_box(&[edge_a + out * width * 0.5, edge_b + out * width * 0.5], 0.0, width, 0.0, 0.95, rgba(concrete));
        g.part(Glow).path_strip(&[edge_a + out * 0.5, edge_b + out * 0.5], 0.0, 0.15, 0.96, rgba(pal.platform_line));
        let posts = ((length / 7.0).floor() as i32).max(2);
        for k in 0..=posts {
            let p = pa.lerp(pb, k as f32 / posts as f32) + out * 2.4;
            g.part(Matte).boxed(Vec3::new(p.x, 2.7, p.y), Vec3::new(0.18, 3.5, 0.18), 0.0, rgba(mul(pal.steel, 0.7)));
            if k % 2 == 0 && k < posts {
                let b = pa.lerp(pb, (k as f32 + 0.5) / posts as f32) + out * 1.6;
                bench_world(g, b, along.y.atan2(along.x), pal.wood, CHARCOAL);
            }
        }
        g.part(Panel).path_box(&[pa + out * 2.4, pb + out * 2.4], 0.0, 4.4, 4.4, 4.7, rgba(mul(pick(rng, &pal.metal_paint), 0.9)));
        g.part(Glow).path_box(&[pa + out * 2.4, pb + out * 2.4], 0.0, 0.3, 4.3, 4.4, rgba(mul(pal.lamp, 0.7)));
        for t in [0.3f32, 0.7] {
            let p = pa.lerp(pb, t) + out * 1.2;
            g.part(Matte).boxed(Vec3::new(p.x, 2.0, p.y), Vec3::new(0.1, 2.2, 0.1), 0.0, rgba(mul(pal.steel, 0.6)));
            g.part(Panel).boxed(Vec3::new(p.x, 3.2, p.y), Vec3::new(2.4, 0.5, 0.06), along.y.atan2(along.x), rgba([0.1, 0.2, 0.5]));
            g.part(Glow).boxed(Vec3::new(p.x, 3.2, p.y), Vec3::new(2.2, 0.3, 0.07), along.y.atan2(along.x), rgba([1.3, 1.3, 1.2]));
        }
    }
    // [r41-rail] On a double line with room across it: a platform along
    // the far track too, reached over a footbridge from this one.
    if let Some([fa, fb]) = link.far_line() {
        far_platform(g, pal, rng, link, [fa, fb], out, along);
    }
    // Path from the hall to the platform, ramped up. It leaves the lot at
    // the lot's point nearest the platform, not in a straight line that
    // might cut across a neighbour.
    let hc = from;
    let hw = f.to_world(hc.x, hc.y);
    let pc = if link.island() { pa.lerp(pb, ISLAND_BRIDGE_AT) + out * 2.8 } else { link.centre() + out * 2.8 };
    let exit_l = clamp_into(&c.lot_poly, f.to_local(pc));
    // Step in from the edge so the 3 m path does not spill sideways.
    let exit_l = exit_l + (hc - exit_l).normalize_or_zero() * 1.6;
    let exit = f.to_world(exit_l.x, exit_l.y);
    g.part(Paving).path_strip(&[hw, exit, pc], 0.0, 3.0, 0.05, rgba(mul(pal.paving, 1.2)));
    g.part(Concrete).slab(Vec3::new(exit.x, 0.05, exit.y), Vec3::new(pc.x, 0.95, pc.y), 3.0, 0.15, rgba(concrete));
}

/// [r41-rail] (second pass) Where along an island station its footbridge
/// crosses (0 to 1 from the platform's first end).
const ISLAND_BRIDGE_AT: f32 = 0.85;

/// [r41-rail] (second pass) An island platform between the two tracks of a
/// double line (`RailLink::island_line`), 3.3 m wide with an edge 1.65 m
/// off each track: a canopy on posts down its middle, benches, name
/// boards, yellow lines along both edges, and the footbridge from the
/// station's side over the near track to it (a stair tower at each end,
/// a covered deck 5.8 m up).
fn island_platform(g: &mut Geometry, pal: &Palette, rng: &mut impl Rng, link: &nd_sim::RailLink, out: Vec2, along: Vec2) {
    let Some([ia, ib]) = link.island_line() else { return };
    let concrete = mul(pal.concrete(0), 1.2);
    let half = nd_sim::rail::ISLAND_HALF;
    g.part(Concrete).path_box(&[ia, ib], 0.0, 2.0 * half, 0.0, 0.95, rgba(concrete));
    for side in [-1.0f32, 1.0] {
        let o = out * side * (half - 0.5);
        g.part(Glow).path_strip(&[ia + o, ib + o], 0.0, 0.15, 0.96, rgba(pal.platform_line));
    }
    let length = ia.distance(ib);
    let yaw = along.y.atan2(along.x);
    let posts = ((length / 7.0).floor() as i32).max(2);
    for k in 0..=posts {
        let p = ia.lerp(ib, k as f32 / posts as f32);
        g.part(Matte).boxed(Vec3::new(p.x, 2.7, p.y), Vec3::new(0.18, 3.5, 0.18), 0.0, rgba(mul(pal.steel, 0.7)));
        if k % 2 == 0 && k < posts {
            let b = ia.lerp(ib, (k as f32 + 0.5) / posts as f32);
            for side in [-1.0f32, 1.0] {
                bench_world(g, b + out * side * 0.5, yaw + if side > 0.0 { 0.0 } else { std::f32::consts::PI }, pal.wood, CHARCOAL);
            }
        }
    }
    g.part(Panel).path_box(&[ia, ib], 0.0, 2.0 * half + 0.4, 4.4, 4.7, rgba(mul(pick(rng, &pal.metal_paint), 0.9)));
    g.part(Glow).path_box(&[ia, ib], 0.0, 0.3, 4.3, 4.4, rgba(mul(pal.lamp, 0.7)));
    for t in [0.3f32, 0.6] {
        let p = ia.lerp(ib, t);
        g.part(Panel).boxed(Vec3::new(p.x, 3.2, p.y), Vec3::new(2.4, 0.5, 0.06), yaw, rgba([0.1, 0.2, 0.5]));
        g.part(Glow).boxed(Vec3::new(p.x, 3.2, p.y), Vec3::new(2.2, 0.3, 0.07), yaw, rgba([1.3, 1.3, 1.2]));
    }
    // The footbridge: from the station's side (beyond the bent near
    // track's ballast) to the island's far quarter.
    let [pa, pb] = link.platform;
    let lot_end = pa.lerp(pb, ISLAND_BRIDGE_AT) + out * 2.8;
    let isl_end = ia.lerp(ib, ISLAND_BRIDGE_AT);
    let steel = mul(pal.steel, 0.8);
    g.part(Concrete).boxed(Vec3::new(lot_end.x, 3.3, lot_end.y), Vec3::new(2.6, 6.6, 2.6), yaw, rgba(mul(concrete, 0.9)));
    g.part(Concrete).boxed(Vec3::new(isl_end.x, 3.3, isl_end.y), Vec3::new(4.0, 6.6, 2.2), yaw, rgba(mul(concrete, 0.9)));
    g.part(Concrete).path_box(&[lot_end, isl_end], 0.0, 2.4, 5.8, 6.1, rgba(concrete));
    g.part(Glass).path_box(&[lot_end, isl_end], 1.15, 0.08, 6.1, 7.2, rgba(pick(rng, &pal.glass)));
    g.part(Glass).path_box(&[lot_end, isl_end], -1.15, 0.08, 6.1, 7.2, rgba(pick(rng, &pal.glass)));
    g.part(Metal).path_box(&[lot_end, isl_end], 0.0, 2.7, 7.2, 7.4, rgba(steel));
}

/// [r41-rail] The platform along the far track of a double line (`far`:
/// its line, mirroring the near platform's across both tracks; `out` from
/// the track to the station), 2.6 m wide from 1.65 m off the far track,
/// with lamps, benches and a shelter, and the footbridge over both tracks
/// to the near platform: a stair tower at each end and a covered deck
/// 5.8 m up (over a 4.3 m train with room for the wires' clearance).
fn far_platform(g: &mut Geometry, pal: &Palette, rng: &mut impl Rng, link: &nd_sim::RailLink, far: [Vec2; 2], out: Vec2, along: Vec2) {
    let [fa, fb] = far;
    let concrete = mul(pal.concrete(0), 1.2);
    let edge_in = nd_sim::roads::RAIL_HALF_WIDTH + 1.4 - PLATFORM_EDGE;
    let width = 2.0 * nd_sim::rail::FAR_PLATFORM_HALF;
    // Its edge towards the far track (`out` points that way from here).
    let (ea, eb) = (fa + out * edge_in, fb + out * edge_in);
    g.part(Concrete).path_box(&[ea - out * width * 0.5, eb - out * width * 0.5], 0.0, width, 0.0, 0.95, rgba(concrete));
    g.part(Glow).path_strip(&[ea - out * 0.5, eb - out * 0.5], 0.0, 0.15, 0.96, rgba(pal.platform_line));
    let length = fa.distance(fb);
    let posts = ((length / 14.0).floor() as i32).max(2);
    let yaw = along.y.atan2(along.x);
    for k in 0..=posts {
        let p = fa.lerp(fb, k as f32 / posts as f32) + out * (edge_in - width + 0.5);
        lamp_post_world(g, p, 4.5, pal.lamp);
        if k % 2 == 1 {
            let b = fa.lerp(fb, (k as f32 - 0.5) / posts as f32) + out * (edge_in - width + 0.9);
            bench_world(g, b, yaw + std::f32::consts::PI, pal.wood, CHARCOAL);
        }
    }
    // A shelter in the middle.
    let mid = fa.lerp(fb, 0.35) + out * (edge_in - width * 0.5);
    g.part(Glass).boxed(Vec3::new(mid.x, 2.2, mid.y), Vec3::new(1.4, 2.5, 6.0), yaw + FRAC_PI_2, rgba(pick(rng, &pal.glass)));
    g.part(Panel).boxed(Vec3::new(mid.x, 3.55, mid.y), Vec3::new(1.8, 0.2, 6.6), yaw + FRAC_PI_2, rgba(mul(pick(rng, &pal.metal_paint), 0.9)));
    // The footbridge, at the far quarter of the platforms.
    let [pa, pb] = link.platform;
    let near_end = pa.lerp(pb, 0.75) + out * 0.6;
    let far_end = fa.lerp(fb, 0.75) + out * (edge_in - width * 0.5);
    let steel = mul(pal.steel, 0.8);
    for p in [near_end, far_end] {
        g.part(Concrete).boxed(Vec3::new(p.x, 3.3, p.y), Vec3::new(2.6, 6.6, 2.6), yaw, rgba(mul(concrete, 0.9)));
    }
    g.part(Concrete).path_box(&[near_end, far_end], 0.0, 2.4, 5.8, 6.1, rgba(concrete));
    g.part(Glass).path_box(&[near_end, far_end], 1.15, 0.08, 6.1, 7.2, rgba(pick(rng, &pal.glass)));
    g.part(Glass).path_box(&[near_end, far_end], -1.15, 0.08, 6.1, 7.2, rgba(pick(rng, &pal.glass)));
    g.part(Metal).path_box(&[near_end, far_end], 0.0, 2.7, 7.2, 7.4, rgba(steel));
}

/// [r4] (K33) Height of the yard crane's runway beams. [r15-freight] Over
/// the stacks beside it (four high at most, `MAX_STACK_TIERS`): at 8.4 m
/// the beam ran through the yard's stacks. [sc-cross] The bridge rides
/// 0.65 m over these beams, so at 16.85 m its girder is at 17.5 m, the
/// container yard's gantry height (`industrial.rs`): a rail-mounted gantry
/// stacking one over four lifts 15.2-15.3 m under the spreader and one
/// over five about 18.2 m (Liebherr RTG/RMG data sheet lift heights,
/// SANY RMG 15.3 / 18.2 m), with the trolley and girder above that. At
/// 11.4 m it was 6 m lower than the other yard crane in the same city.
pub const YARD_RUNWAY_Y: f32 = 16.85;

/// [r4] (K33) A freight yard laid out across its track, as offsets along
/// `out` (away from the track, on the yard's side) from the platform line:
/// the main line's centre, the apron's near edge and width, and the crane
/// runways (the near one on the apron, the far one beyond the main line).
/// The yard is drawn to it and the renderer runs the crane on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YardLayout {
    pub main: f32,
    pub sidings: usize,
    pub apron_in: f32,
    pub apron_w: f32,
    pub near_off: f32,
    pub far_off: f32,
}

/// [r4] (K33) The layout of the yard on `link` with lot outline `lot`
/// (world coordinates).
pub fn yard_layout(link: &nd_sim::RailLink, lot: &[Vec2]) -> YardLayout {
    let [pa, pb] = link.platform;
    let along = link.along();
    let out = Vec2::new(-along.y, along.x) * link.side;
    let length = pa.distance(pb);
    // The platform line sits 3.8 m off the track centre; sidings every 4.6 m.
    let main = -(nd_sim::roads::RAIL_HALF_WIDTH + 1.4);
    let sidings = if length > 80.0 { 3 } else { 2 };
    let apron_in = main + 4.6 * sidings as f32 + 3.4;
    // The apron ends inside the lot: its far edge is the lot's extent
    // across the track, measured from the platform line.
    let lot_across = lot.iter().map(|p| (*p - pa).dot(out)).fold(f32::MIN, f32::max);
    let apron_w = (lot_across - 0.6 - apron_in).clamp(3.0, 9.0);
    // [r41-rail] (second pass) On a double line freight trains stand on
    // the yard's own loading track (siding 1, `RailLink::loading_track`),
    // off the running lines: the far runway stands between it and the near
    // main track, so the crane spans the sidings and the apron and the
    // main line runs outside it. (It stood between the two main tracks,
    // and the far track's trains stood beyond the crane's reach.)
    let far_off = if link.double { main + nd_sim::rail::YARD_SIDING_SPACING * 0.5 } else { main - 3.0 };
    YardLayout { main, sidings, apron_in, apron_w, near_off: apron_in + apron_w - 0.6, far_off }
}

pub fn freight_yard(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let Some(link) = c.rail.as_ref() else { return };
    let yard = yard(g, c, 0.4, Concrete, mul(pal.concrete(0), 0.95));
    // Warehouse by the road, doors to the yard.
    let poly = &c.poly;
    let (lo, hi) = bounds(poly);
    let shed = fit_inside(c, &rect((lo.x + hi.x) * 0.5, lo.y + (hi.y - lo.y) * 0.28, (hi.x - lo.x) * 0.4, (hi.y - lo.y) * 0.2));
    let h = 9.0;
    let panel = mul(pick(rng, &pal.panel), 0.85);
    extrude(g, f, Panel, &shed, 0.0, h, panel);
    cornice(g, c, &shed, h - 0.4, 0.8, 0.3, Panel, mul(panel, 0.8));
    for (fi, face) in c.faces(&shed).into_iter().enumerate() {
        if face.len < 6.0 {
            continue;
        }
        let doors = ((face.len / 6.0).floor() as i32).clamp(1, 4);
        let mut gaps = Vec::new();
        for k in 0..doors {
            let t = -face.len * 0.5 + (k as f32 + 0.5) * face.len / doors as f32;
            // [r41-industry] Drive-in doors with slats, channels and bollards.
            dock_door(g, c, &face, t, 4.0, 4.5, mul(pal.metal_paint(0), 0.9), Dock { apron: 5.0, ..Dock::DRIVE_IN }, 121);
            gaps.push((t - 2.4, t + 2.4));
        }
        // [r41-industry] The concrete push wall between the doors and the
        // band of roof-light sheets under the cornice (`shed_skirt`).
        shed_skirt(g, c, &face, fi, h - 1.8, &gaps, mul(panel, 0.6), 0x12A0 + fi as u64);
        grime(g, c, rng, &face, 0.0, h, 2.5);
        cladding(g, c, &face, 0.0, h - 0.8, Panel, panel, 122);
        streaks(g, c, &face, h - 0.8, (face.len / 6.0) as i32 + 1, Panel, panel, c.wear > 0.5, 123);
    }
    sign_board(g, c, rng, &c.front_face(&shed), 0.0, h - 1.3, 8.0, 0.9);
    roof_gear(g, c, rng, &shed, h, 0.2);
    flat_roof_kit(g, c, &shed, h, 124);
    // [r8] Lorry bays on the forecourt before the shed, else beside it.
    if c.real_boxes {
        let (slo, _) = bounds(&shed);
        let n = lorry_bays(g, c, Vec2::new(lo.x + 2.0, lo.y + 1.5), Vec2::new(hi.x - 2.0, slo.y - 1.0), 5, 0.03);
        if n < 5 {
            let (_, shi) = bounds(&shed);
            lorry_bays(g, c, Vec2::new(shi.x + 1.5, lo.y + 1.5), Vec2::new(hi.x - 2.0, lo.y + (hi.y - lo.y) * 0.45), 5 - n, 0.03);
        }
    }
    // Sidings fan off the main line beside the apron, as many as the yard
    // is long for, under a gantry that spans them all.
    let [pa, pb] = link.platform;
    let along = link.along();
    let out = Vec2::new(-along.y, along.x) * link.side;
    let length = pa.distance(pb);
    let lot_world: Vec<Vec2> = c.lot_poly.iter().map(|p| f.to_world(p.x, p.y)).collect();
    let lay = yard_layout(link, &lot_world);
    let sidings = lay.sidings;
    // [r41-rail] (second pass) Laid by the sim's own rule
    // (`RailLink::yard_siding`: its turnouts kept to the lot's length, so a
    // yard does not lay rail through its neighbors), which freight trains
    // run through on a double line.
    for k in 1..=sidings {
        let pts = link.yard_siding(k, &lot_world);
        railway_track(g, pal, &pts, 4.4);
    }
    let (apron_in, apron_w) = (lay.apron_in, lay.apron_w);
    g.part(Concrete).path_box(&[pa + out * (apron_in + apron_w * 0.5), pb + out * (apron_in + apron_w * 0.5)], 0.0, apron_w, 0.0, 0.3, rgba(mul(pal.concrete(0), 1.1)));
    g.part(Glow).path_strip(&[pa + out * (apron_in + 0.3), pb + out * (apron_in + 0.3)], 0.0, 0.12, 0.32, rgba(pal.platform_line));
    // Gantry: legs on the apron and beyond the main line carrying the two
    // runway beams along the track. [r4] (K33) The crane's bridge, trolley
    // and spreader ride them, drawn and moved by the renderer from the
    // train's real load (`YardLayout`).
    let steel = mul(pal.metal_paint(0), 1.1);
    let (far_off, near_off) = (lay.far_off, lay.near_off);
    for t in [0.25f32, 0.75] {
        let p = pa.lerp(pb, t);
        let near = p + out * near_off;
        let far = p + out * far_off;
        for q in [near, far] {
            g.part(Metal).boxed(Vec3::new(q.x, (YARD_RUNWAY_Y - 0.4) * 0.5, q.y), Vec3::new(0.5, YARD_RUNWAY_Y - 0.4, 0.5), 0.0, rgba(steel));
        }
    }
    for off in [near_off, far_off] {
        g.part(Metal).beam(Vec3::new(pa.x + out.x * off, YARD_RUNWAY_Y, pa.y + out.y * off), Vec3::new(pb.x + out.x * off, YARD_RUNWAY_Y, pb.y + out.y * off), 0.4, rgba(steel));
    }
    aviation_light(g, pal, Vec3::new(pa.x + out.x * near_off, YARD_RUNWAY_Y + 0.5, pa.y + out.y * near_off), 0.35);
    // Container stacks on the apron's far edge, towards the shed.
    // [r11-box-stock] With real boxes, forty-foot places (a forty-footer
    // or two twenties each), so every box the yard holds has one.
    let n = if c.real_boxes { ((length / 13.6) as i32).clamp(1, 5) } else { ((length / 7.0) as i32).clamp(1, 10) };
    for k in 0..n {
        let p = pa.lerp(pb, (k as f32 + 0.5) / n as f32) + out * (apron_in + apron_w + 1.8);
        let lp = f.to_local(p);
        let half_len = if c.real_boxes { 6.3 } else { 3.1 };
        if !poly_inside(c, &rect_yaw(lp.x, lp.y, half_len, 1.3, along.y.atan2(along.x) - f.yaw())) {
            continue;
        }
        if c.real_boxes {
            // [K34] The yard's real boxes stand here.
            for level in 0..3 {
                box_slot(g, c, lp.x, lp.y, along.y.atan2(along.x) - f.yaw(), 0.0, level, true);
            }
            continue;
        }
        let stack = rng.random_range(1..=3);
        for level in 0..stack {
            // [r4] (K33) The standard box, in a line's colours.
            let line = shipping_line(rng.random());
            iso_container(g, c, rng, lp.x, lp.y, along.y.atan2(along.x) - f.yaw(), false, level as f32 * CONTAINER_H, line, BoxLook::Dry);
        }
    }
    // Forklift and lorries at the doors.
    let fp = pa.lerp(pb, 0.5) + out * (apron_in + apron_w + 5.5);
    let yaw = rng.random_range(0.0..3.0);
    if vehicle_fits(c, f.to_local(fp), yaw, Vehicle::Van) {
        vehicle(g, f, pal, rng, f.to_local(fp), 0.0, yaw, Vehicle::Van, [0.9, 0.7, 0.1]);
    }
    let front = c.front_face(&shed);
    for s in [-1.0f32, 1.0] {
        let p = front.at(s * front.len * 0.25, 5.5);
        if vehicle_fits(c, p, FRAC_PI_2, Vehicle::Truck) {
            let col = pick(rng, &pal.car_colors);
            vehicle(g, f, pal, rng, p, 0.0, FRAC_PI_2, Vehicle::Truck, col);
        }
    }
    // Fence, gate, floodlights, weighbridge.
    let gate = c.front_face(&yard);
    // [r41-rail] (third pass) Open where its sidings pass (the loading
    // track runs on past the lot's ends, through the fence's corner on
    // dc2's Yard 21): no fence within 2.6 m of a siding's middle.
    let tracks: Vec<Vec<Vec2>> = (1..=sidings).map(|k| link.yard_siding(k, &lot_world).iter().map(|p| f.to_local(*p)).collect()).collect();
    let on_track = |p: Vec2| tracks.iter().any(|t| t.windows(2).any(|w| nd_sim::geom::project_on_segment(p, w[0], w[1]).1.distance(p) < 2.6));
    let gate_face = c.front_face_index(&yard);
    for i in 0..yard.len() {
        let (a, b) = (yard[i], yard[(i + 1) % yard.len()]);
        if gate_face == Some(i) {
            super::parts::gate(g, c, a, b, 2.4);
            continue;
        }
        let steps = (a.distance(b) / 0.5).ceil().max(1.0) as usize;
        let mut run: Option<Vec2> = None;
        for k in 0..=steps {
            let p = a.lerp(b, k as f32 / steps as f32);
            match (run, on_track(p) || k == steps) {
                (Some(r), true) => {
                    fence(g, c, r, if on_track(p) { a.lerp(b, (k.max(1) - 1) as f32 / steps as f32) } else { p }, 2.4, true);
                    run = None;
                }
                (None, false) => run = Some(p),
                _ => {}
            }
        }
    }
    barrier(g, c, &gate, gate.len * 0.2, -1.0, 3.5);
    for p in [gate.at(-gate.len * 0.4, -1.5), Vec2::new(lo.x + 2.0, hi.y - 2.0), Vec2::new(hi.x - 2.0, hi.y - 2.0)] {
        if c.inside_local(p) {
            floodlight(g, c, p, 11.0);
        }
    }
    let wb = gate.at(-gate.len * 0.2, -5.0);
    if poly_inside(c, &rect(wb.x, wb.y, 1.6, 4.6)) {
        f.bx(g, Metal, wb.x, 0.08, wb.y, Vec3::new(3.0, 0.16, 9.0), mul(pal.steel, 0.5));
    }
}

/// [r4] (K33) Draw with `draw` in a bare world frame (no lot): for the
/// containers the renderer puts on vehicles.
fn draw_free(seed: u64, wear: f32, pal: &Palette, draw: impl FnOnce(&mut Geometry, &Ctx)) -> Geometry {
    let rules = BuildingRules::default();
    let sq = vec![Vec2::new(-40.0, -40.0), Vec2::new(40.0, -40.0), Vec2::new(40.0, 40.0), Vec2::new(-40.0, 40.0)];
    let c = Ctx {
        frame: Frame { center: Vec2::ZERO, along: Vec2::X, inward: Vec2::Y, width: 80.0, depth: 80.0 },
        rules: rules.for_land_use(LandUse::Industrial),
        style: rules.style(Tier::Mid),
        palette: pal,
        land_use: LandUse::Industrial,
        tier: Tier::Mid,
        floors: 1,
        wear: wear.clamp(0.0, 1.0),
        fw: 80.0,
        fd: 80.0,
        lot_poly: sq.clone(),
        poly: sq,
        seed,
        parking: None,
        powered: 1.0,
        park: None,
        rail: None,
        animated_rotors: false,
        field: None,
        animated_cranes: false,
        dynamic_lights: false,
        room_light: super::RoomLight::Own,
        light_accent: 0.0,
        battery: None,
        plant_scale: 1.0,
        shore: None,
        pier: None,
        park_look: None,
        boxes: Vec::new(),
        real_boxes: false,
        overhead: Vec::new(),
        waste_fill: 0.0,
        site: None,
        pile: Vec::new(),
        by_water: false,
        crew: 0,
        crane_clear: 0.0,
        ads: None,
        own: None,
        signs: Default::default(),
        ground: None,
        split: 0,
        rooftop: 0,
        kept: Vec::new(),
        keep: 0.0,
        net: [0.18, 0.32, 0.22],
        street_edges: Vec::new(),
    };
    let mut g = Geometry::default();
    draw(&mut g, &c);
    g
}

/// [r4] (K33) One standard container on its own, for the renderer to put
/// on a train, a lorry or a crane's spreader: centred on the origin, its
/// floor at height 0, its length along +x, drawn exactly as the yards and
/// stacks draw theirs ([`iso_container`]), in the line and paint `seed`
/// picks, as worn as `wear`.
pub fn container_geometry(forty: bool, look: BoxLook, seed: u64, wear: f32, pal: &Palette) -> Geometry {
    draw_free(seed, wear, pal, |g, c| {
        let mut rng = rng_for(seed, 0xC0E7);
        iso_container(g, c, &mut rng, 0.0, 0.0, 0.0, forty, 0.0, shipping_line(seed), look);
    })
}

/// [K34] One real box on its own, as its record says (line, build, wear,
/// marks; its number on when `numbered`), placed like
/// [`container_geometry`]'s.
pub fn real_box_geometry(face: &nd_sim::containers::BoxFace, numbered: bool, pal: &Palette) -> Geometry {
    draw_free(face.seed, face.wear, pal, |g, c| real_box(g, c, 0.0, 0.0, 0.0, 0.0, face, numbered))
}

/// [K34] A box's number alone (both sides and the door), in the same
/// place: the renderer lays it over the shared box mesh close up.
pub fn box_number_mesh(face: &nd_sim::containers::BoxFace) -> crate::mesh::MeshData {
    let f = Frame { center: Vec2::ZERO, along: Vec2::X, inward: Vec2::Y, width: 80.0, depth: 80.0 };
    let mut m = crate::mesh::MeshData::default();
    if !matches!(face.kind, nd_sim::rail::BoxKind::Tank | nd_sim::rail::BoxKind::FlatRack) {
        box_number(&mut m, &f, 0.0, 0.0, 0.0, 0.0, face, box_life(face).door);
    }
    m
}

/// [r4] (K33) A container ship's deck cargo: bays of forty-foot boxes across
/// the deck between the bow and the deckhouse, one to three high, each in
/// its own line's colours. In the ship's frame (bow along +x) with the
/// lowest tier on `deck`; `len` and `beam` are the hull's.
pub fn freighter_cargo(seed: u64, len: f32, beam: f32, deck: f32, pal: &Palette) -> Geometry {
    draw_free(seed, 0.35, pal, |g, c| {
        let mut rng = rng_for(seed, 0x5419);
        let half = len * 0.5;
        let rows = ((beam * 0.86) / (CONTAINER_W + 0.06)).floor().max(1.0) as i32;
        let pitch = CONTAINER_40 + 0.5;
        let bays = (((len - 26.0) / pitch).floor() as i32).max(1);
        for k in 0..bays {
            let x = -half + 16.0 + pitch * 0.5 + k as f32 * pitch;
            for r in 0..rows {
                let z = (r as f32 - (rows - 1) as f32 * 0.5) * (CONTAINER_W + 0.06);
                let tiers = 1 + ((k * 7 + r * 3 + seed as i32) % 3);
                for t in 0..tiers {
                    let line = shipping_line(rng.random());
                    let look = if coin(&mut rng, 0.12) { BoxLook::Reefer } else { BoxLook::Dry };
                    iso_container(g, c, &mut rng, x, z, 0.0, true, deck + t as f32 * CONTAINER_H, line, look);
                }
            }
        }
    })
}
