//! City services and attractions, each in three tiers: police posts to
//! headquarters with a helipad, fire stations with apparatus bays and a hose
//! tower, clinics to medical centers with an emergency entrance, schools
//! with a yard and a court, 911 dispatch centers under a radio mast,
//! memorials to landmark spires, and stadium bowls with floodlit pitches.
//! The tier comes from `Ctx::tier` (the one the player picked); floors are
//! the generator's own, so a service never grows into a tower by accident.

use super::civic_kit as kit;
use super::parts::*;
use super::{Ctx, Face};
use crate::people::{Duty, StandIn, Stance, BENCH_SEAT};
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::Tier;
use rand::Rng;
use std::f32::consts::{FRAC_PI_2, TAU};

const POLICE_BLUE: [f32; 3] = [0.25, 0.55, 2.4];
const FIRE_RED: [f32; 3] = [0.62, 0.08, 0.06];
const MEDIC_GREEN: [f32; 3] = [0.3, 2.2, 0.8];
const EMERGENCY_RED: [f32; 3] = [2.4, 0.25, 0.2];
const SCHOOL_YELLOW: [f32; 3] = [0.85, 0.7, 0.25];

fn tier_pick<T: Copy>(c: &Ctx, v: [T; 3]) -> T {
    v[c.tier.index()]
}

/// The main block: a rectangle across the lot, `front` of the depth from the
/// road to its face and `share` of the width and depth, fitted onto the lot.
fn main_block(c: &Ctx, front: f32, share_w: f32, share_d: f32) -> Vec<Vec2> {
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    let hd = d * share_d * 0.5;
    fit_inside(c, &rect((lo.x + hi.x) * 0.5, lo.y + d * front + hd, w * share_w * 0.5, hd))
}

/// Walls, punched windows, parapet and grime for a plain civic block.
/// [r41-civic] With the windows set deep in the wall under their heads, the
/// wall's material (courses, panels, joints), the windows' mullions and the
/// streaks under their sills, and on a block standing on the ground the
/// side and back walls' rainwater pipes, meter cabinets, splashed dirt and
/// patched render (`civic_kit`).
#[allow(clippy::too_many_arguments)]
fn block(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], y0: f32, floors: i32, s: Surface, wall: [f32; 3]) -> f32 {
    let fh = c.fh();
    let h = y0 + floors as f32 * fh;
    extrude(g, &c.frame, s, poly, y0, h, wall);
    parapet(g, c, poly, h, 0.9, 0.3, s, mul(wall, 0.85));
    // [r41-civic] A cornice under the parapet: the roofline's shadow line
    // (glass walls keep a plain edge).
    if s != Glass {
        cornice(g, c, poly, h - 0.22, 0.26, 0.24, s, mul(wall, 0.9));
    }
    let mut spec = WindowSpec::from_ctx(c);
    spec.boarded = 0.0;
    spec.ac = 0.05;
    let skin = kit::Wall::new(s, wall);
    for (i, face) in c.faces(poly).into_iter().enumerate() {
        if face.len > 4.0 {
            let salt = 0xB10C ^ (i as u64) << 4 ^ (y0 as u64) << 12;
            kit::deep_windows(g, c, rng, &face, y0, floors, fh, &spec, skin, salt);
            grime(g, c, rng, &face, y0, h, 0.6);
            kit::wall_finish(g, c, &face, y0, h, fh, skin, salt);
            if y0 < 0.1 && !face.is_front {
                kit::wall_services(g, c, &face, h, y0 + spec.sill - 0.15, skin, salt);
            }
        }
    }
    h
}

/// A lit sign band across a face: a dark board with the service's name in
/// lit letters ([r41-civic]: a glowing strip without a word before).
fn sign(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, w: f32, color: [f32; 3], text: &str) {
    let f = &c.frame;
    let w = w.min(face.len * 0.8);
    face.bx(g, f, Matte, 0.0, y, 0.15, Vec3::new(w, 0.9, 0.2), DARK);
    kit::lettering(g, c, face, 0.0, y, 0.272, w * 0.88, 0.56, text, color, true);
}

/// [r41-civic] The yard behind a service building, fenced on the lot's
/// sides and back and closed off level with the back of `main` by a fence
/// on one side and a sliding gate on the other, so the forecourt and the
/// front door stay open to the street (the old fence ran round the whole
/// lot, its gate leaf across the front door).
fn secure_yard(g: &mut Geometry, c: &Ctx, main: &[Vec2], h: f32, barbed: bool) {
    let lot = offset_poly(&c.lot_poly, 0.4);
    for face in c.faces(&lot) {
        if !face.is_front {
            fence(g, c, face.a, face.b, h, barbed);
        }
    }
    let (lo, hi) = bounds(main);
    let (llo, lhi) = bounds(&lot);
    let v = hi.y + 0.25;
    // The side edges' ends, pulled in until they stand on the lot.
    let edge = |from: f32, to: f32| {
        let mut x = from;
        for _ in 0..40 {
            if c.inside_local(Vec2::new(x, v)) && distance_to_boundary(Vec2::new(x, v), &c.lot_poly) > 0.35 {
                return Some(x);
            }
            x += (to - from).signum() * 0.25;
            if (to - x) * (to - from).signum() < 0.0 {
                return None;
            }
        }
        None
    };
    let f = &c.frame;
    if let Some(x0) = edge(llo.x, lo.x) {
        if lo.x - x0 > 0.6 {
            fence(g, c, Vec2::new(x0, v), Vec2::new(lo.x, v), h, barbed);
        }
    }
    if let Some(x1) = edge(lhi.x, hi.x) {
        let span = x1 - hi.x;
        if span > 0.6 {
            // A sliding gate across the drive: posts, a framed leaf on
            // rollers (mid), its bars (near).
            let face = Face::from_edge(Vec2::new(hi.x, v), Vec2::new(x1, v));
            let steel = mul(c.palette.steel, 0.5);
            for side in [-1.0f32, 1.0] {
                face.bx(g, f, Matte, side * span * 0.5, h * 0.55, 0.0, Vec3::new(0.18, h * 1.1, 0.18), steel);
            }
            g.lod(Lod::Mid, |g| {
                for y in [0.15, h - 0.1] {
                    face.bx(g, f, Matte, 0.0, y, 0.12, Vec3::new(span - 0.3, 0.08, 0.06), steel);
                }
            });
            g.lod(Lod::Near, |g| {
                let n = ((span - 0.3) / 0.14) as i32;
                for k in 0..n {
                    let t = -(span - 0.3) * 0.5 + (k as f32 + 0.5) * (span - 0.3) / n as f32;
                    face.bx(g, f, Matte, t, h * 0.5, 0.12, Vec3::new(0.025, h - 0.2, 0.025), steel);
                }
            });
        }
    }
}

/// A cross on a face: two glowing bars.
/// [r41-civic] The lit cross on a white sign standing on the roof at
/// `y_roof`, `t` along `face` and 0.6 m in behind its parapet, on two steel
/// legs (on the wall it lay over the top floor's windows).
fn cross(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y_roof: f32, size: f32, color: [f32; 3]) {
    cross_at(g, c, face, t, y_roof, -0.6, size, color);
}

/// The cross as a roof sign `d` out from `face` (negative: in on its roof).
#[allow(clippy::too_many_arguments)]
fn cross_at(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y_roof: f32, d: f32, size: f32, color: [f32; 3]) {
    let f = &c.frame;
    let y = y_roof + 1.3 + size * 0.55;
    face.bx(g, f, Metal, t, y, d, Vec3::new(size * 1.1, size * 1.1, 0.12), [0.86, 0.87, 0.87]);
    for s in [-1.0f32, 1.0] {
        face.bx(g, f, Metal, t + s * size * 0.3, y_roof + 0.65 + 0.1, d - 0.12, Vec3::new(0.1, 1.5, 0.1), mul(c.palette.steel, 0.6));
    }
    face.decal(g, f, Glow, t, y, d + 0.08, size, size * 0.33, color);
    face.decal(g, f, Glow, t, y, d + 0.09, size * 0.33, size, color);
}

/// Light bar on a parked emergency vehicle (police and ambulances).
fn light_bar(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, a: [f32; 3], b: [f32; 3]) {
    let f = &c.frame;
    f.bx(g, Glow, p.x - 0.35, y, p.y, Vec3::new(0.5, 0.18, 0.3), a);
    f.bx(g, Glow, p.x + 0.35, y, p.y, Vec3::new(0.5, 0.18, 0.3), b);
}

pub fn police_station(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lot = yard(g, c, 0.4, Asphalt, mul(pal.asphalt, 1.2));
    let floors = tier_pick(c, [1, 2, 4]);
    let main = main_block(c, 0.05, 0.62, 0.5);
    let wall = tier_pick(c, [mul(pick(rng, &pal.concrete), 0.85), mul(pick(rng, &pal.panel), 0.8), [0.2, 0.24, 0.32]]);
    let s = if c.tier == Tier::High { Panel } else { Concrete };
    let h = block(g, c, rng, &main, 0.0, floors, s, wall);
    let front = c.front_face(&main);
    // Blue band, the sign, lamps either side of the door.
    extrude(g, f, Glow, &offset_poly(&main, -0.05), c.fh() - 0.35, c.fh() - 0.15, mul(POLICE_BLUE, 0.45));
    sign(g, c, &front, h + 0.6, 9.0, mul(POLICE_BLUE, 0.8), "POLICE");
    entrance(g, c, rng, &front, 0.0, 2.2, 2.8);
    kit::door_fittings(g, c, &front, 0.0, 2.2, 2.8, 0x9011);
    for t in [-1.7f32, 1.7] {
        front.bx(g, f, Glow, t, 3.2, 0.35, Vec3::new(0.35, 0.35, 0.35), POLICE_BLUE);
    }
    barrier(g, c, &front, front.len * 0.35, 2.5, 3.0);
    // Garage: a side wing with roller doors facing the yard behind.
    let (lo, hi) = bounds(&main);
    let bays = tier_pick(c, [1, 2, 3]);
    let garage = fit_inside(c, &rect(hi.x - (hi.x - lo.x) * 0.25, hi.y + 4.0, (hi.x - lo.x) * 0.25, 3.5));
    if polygon_ok(&garage, &main) {
        extrude(g, f, Concrete, &garage, 0.0, 4.2, mul(wall, 0.9));
        let gf = c.faces(&garage).into_iter().max_by(|a, b| a.out.y.total_cmp(&b.out.y)).unwrap();
        for k in 0..bays {
            let t = -gf.len * 0.5 + (k as f32 + 0.5) * gf.len / bays as f32;
            roller_door(g, c, &gf, t, (gf.len / bays as f32 - 0.6).min(3.4), 3.2, mul(pal.steel, 0.6));
        }
    }
    // Patrol cars in the yard, light bars on top.
    let (llo, lhi) = bounds(&lot);
    let v = (hi.y + 10.0).min(lhi.y - 3.0);
    let cars = tier_pick(c, [2, 3, 5]);
    let mut u = llo.x + 2.5;
    let mut n = 0;
    while u < lhi.x - 2.0 && n < cars {
        let p = Vec2::new(u, v);
        if vehicle_fits(c, p, FRAC_PI_2, Vehicle::Car) && !nd_sim::zoning::point_in_polygon(p, &main) && !nd_sim::zoning::point_in_polygon(p, &garage) {
            vehicle(g, f, pal, rng, p, 0.0, FRAC_PI_2, Vehicle::Car, [0.85, 0.87, 0.9]);
            light_bar(g, c, p, 1.85, EMERGENCY_RED, POLICE_BLUE);
            n += 1;
        }
        u += 3.2;
    }
    secure_yard(g, c, &main, 2.4, c.tier != Tier::High);
    floodlight(g, c, front.at(front.len * 0.45, -1.2), 7.0);
    if c.tier == Tier::High {
        let r = (inradius(&main) * 0.8).min(7.0);
        if r > 3.0 {
            helipad(g, c, interior_anchor(&main), h + 0.2, r);
        }
    } else {
        // [r41-civic] The stair core first; the mast and the plant keep
        // clear of it and of the way to its door.
        let keep = kit::roof_core(g, c, &main, h, kit::Wall::new(s, wall), 0x9014);
        let a = interior_anchor(&main) + Vec2::new(1.5, 0.0);
        let a = keep.map_or(a, |k| k.clear(a, 0.8));
        if nd_sim::zoning::point_in_polygon(a, &offset_poly(&main, 0.6)) {
            antenna_mast(g, c, a, h, 6.0 + 4.0 * floors as f32);
        }
        kit::roof_plant_around(g, c, &main, h, keep, 0x9012);
    }
    // [r41-civic] The forecourt: the flags by the door, bollards against
    // ramming, cameras on the corners, the yard's oil-stained asphalt.
    let reach = c.reach_out(&front);
    if reach > 1.6 {
        kit::flags(g, c, &front, -front.len * 0.3, (reach * 0.55).min(3.0), 2, 1.6, 8.0 + 1.5 * floors as f32);
        g.lod(Lod::Near, |g| bollards(g, c, &front, ((front.len / 3.0) as i32).clamp(3, 8), (reach - 0.7).min(1.4)));
    }
    for face in c.faces(&main) {
        g.lod(Lod::Near, |g| super::civic::camera(g, c, &face, face.len * 0.5 - 0.5, h - 0.8));
    }
    kit::oil_stains(g, c, &lot, 0.03, 10, 0x9013);
}

/// True when a fitted annex did not collapse into the main block.
fn polygon_ok(annex: &[Vec2], main: &[Vec2]) -> bool {
    annex.len() >= 3 && inradius(annex) > 1.2 && !nd_sim::zoning::point_in_polygon(poly_center(annex), main)
}

pub fn fire_station(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let _lot = yard(g, c, 0.4, Paving, mul(pal.paving, 1.05));
    let floors = tier_pick(c, [1, 2, 3]);
    // The station stands back from the road behind an apron for the engines.
    let main = main_block(c, 0.3, 0.8, 0.55);
    let brick = tier_pick(c, [mul(pick(rng, &pal.brick), 0.9), mul(pick(rng, &pal.brick), 1.0), mul(pick(rng, &pal.panel), 0.85)]);
    let s = if c.tier == Tier::High { Panel } else { Brick };
    let fh = c.fh().max(4.5);
    let h = floors as f32 * fh;
    extrude(g, f, s, &main, 0.0, h, brick);
    parapet(g, c, &main, h, 1.0, 0.35, s, mul(brick, 0.8));
    let front = c.front_face(&main);
    // [r41-civic] The firehouse front's stepped parapet over the bays: a
    // raised center with its coping and a date stone (the front ended in
    // the same flat parapet as the back).
    if front.len > 8.0 {
        let gw = (front.len * 0.42).min(11.0);
        // Two steps, each on the one below, each with its coping.
        for (wk, y0, y1) in [(gw, h + 1.0, h + 2.0), (gw * 0.55, h + 2.0, h + 2.9)] {
            front.bx(g, f, s, 0.0, (y0 + y1) * 0.5, -0.175, Vec3::new(wk, y1 - y0, 0.35), mul(brick, 0.8));
            g.lod(Lod::Mid, |g| front.bx(g, f, Concrete, 0.0, y1 + 0.047, -0.175, Vec3::new(wk + 0.094, 0.093, 0.444), mix(mul(brick, 1.1), SILL_STONE, 0.45)));
        }
        g.lod(Lod::Mid, |g| front.bx(g, f, Stone, 0.0, h + 2.48, 0.02, Vec3::new(1.4, 0.6, 0.08), mix(brick, SILL_STONE, 0.7)));
    }
    // Apparatus bays: tall red doors across the front, lit when open.
    let bays = tier_pick(c, [2, 3, 4]).min(((front.len - 2.0) / 4.4).floor().max(1.0) as i32);
    let bay_w = ((front.len - 1.0) / bays as f32).min(4.6);
    for k in 0..bays {
        let t = -front.len * 0.5 + 0.5 + (k as f32 + 0.5) * bay_w;
        if k % 2 == 0 {
            roller_door(g, c, &front, t, bay_w - 0.7, 4.0, FIRE_RED);
        } else {
            front.decal(g, f, Glow, t, 2.0, 0.08, bay_w - 0.7, 4.0, mul(pal.window_warm, 0.5));
        }
    }
    let company = 1 + (kit::h01(c, 0xF12E) * 48.0) as u32;
    sign(g, c, &front, (h - 0.6).max(4.8), 10.0, mul(EMERGENCY_RED, 0.8), &format!("FIRE STATION {company}"));
    let mut spec = WindowSpec::from_ctx(c);
    spec.boarded = 0.0;
    let skin = kit::Wall::new(s, brick);
    for (i, face) in c.faces(&main).into_iter().enumerate() {
        let salt = 0xF1E0 ^ (i as u64) << 4;
        if !face.is_front && face.len > 4.0 {
            kit::deep_windows(g, c, rng, &face, 0.0, floors, fh, &spec, skin, salt);
            kit::wall_finish(g, c, &face, 0.0, h, fh, skin, salt);
            kit::wall_services(g, c, &face, h, spec.sill - 0.15, skin, salt);
        }
        if face.is_front && floors > 1 {
            kit::deep_windows(g, c, rng, &face, fh, floors - 1, fh, &spec, skin, salt);
            kit::wall_finish(g, c, &face, fh + 0.3, h, fh, skin, salt);
        }
    }
    // [r41-civic] The apparatus floor's front: piers between the bays and
    // a lintel over them in a paler trim (mid), a steel guard post at each
    // jamb in safety yellow (near), and the apron in front of every bay
    // kept clear in yellow hatching (near); the company's number in metal
    // over each door.
    let trim = mix(brick, SILL_STONE, 0.6);
    g.lod(Lod::Mid, |g| {
        for k in 0..=bays {
            let t = -front.len * 0.5 + 0.5 + k as f32 * bay_w;
            front.bx(g, f, Concrete, t, 2.3, 0.1, Vec3::new(0.6, 4.6, 0.2), trim);
        }
        if floors > 1 {
            front.bx(g, f, Concrete, -front.len * 0.5 + 0.5 + bays as f32 * bay_w * 0.5, 4.85, 0.12, Vec3::new(bays as f32 * bay_w + 0.6, 0.35, 0.24), trim);
        }
    });
    let apron = (c.reach_out(&front) - 0.6).min(9.0);
    let yellow = mul([0.85, 0.66, 0.08], 1.0 - 0.45 * c.wear);
    g.lod(Lod::Near, |g| {
        for k in 0..=bays {
            let t = -front.len * 0.5 + 0.5 + k as f32 * bay_w;
            for s in [-0.45f32, 0.45] {
                if (k == 0 && s < 0.0) || (k == bays && s > 0.0) {
                    continue;
                }
                let p = front.at(t + s, 0.35);
                g.part(Metal).cylinder(f.to_world(p.x, p.y), 0.11, 0.11, 0.0, 1.1, 8, rgba(yellow));
            }
        }
        if apron > 2.0 {
            let yaw = front.yaw();
            for k in 0..bays {
                let t = -front.len * 0.5 + 0.5 + (k as f32 + 0.5) * bay_w;
                let w = bay_w - 0.9;
                // Only where the whole box is on the lot (a slanting front
                // edge leaves the end bays a shallower apron).
                let on = |dt: f32, dd: f32| c.inside_local(front.at(t + dt, dd)) && distance_to_boundary(front.at(t + dt, dd), &c.lot_poly) > 0.3;
                if !(on(-w * 0.55, apron) && on(w * 0.55, apron)) {
                    continue;
                }
                for (dt, dd, ww, dd2) in [(-w * 0.5, apron * 0.5, 0.12, apron), (w * 0.5, apron * 0.5, 0.12, apron), (0.0, apron - 0.06, w, 0.12)] {
                    let p = front.at(t + dt, dd);
                    f.flat(g, Matte, p.x, 0.048, p.y, ww, dd2, yaw, yellow);
                }
                let n = (apron / 1.2) as i32;
                for j in 0..n {
                    let p = front.at(t, 0.7 + j as f32 * 1.2);
                    f.flat(g, Matte, p.x, 0.047, p.y, w * 0.9, 0.14, yaw + 0.6, mul(yellow, 0.9));
                }
            }
        }
    });
    for k in 0..if floors > 1 { bays } else { 0 } {
        let t = -front.len * 0.5 + 0.5 + (k as f32 + 0.5) * bay_w;
        kit::lettering(g, c, &front, t, 4.85, 0.262, bay_w * 0.5, 0.24, &format!("{company}"), mul(c.palette.bronze, 1.2), false);
    }
    // Hose tower at a back corner.
    let (lo, hi) = bounds(&main);
    let tw = fit_inside(c, &rect(lo.x + 2.0, hi.y - 2.0, 1.8, 1.8));
    if tw.len() >= 3 && inradius(&tw) > 0.8 {
        let th = h + tier_pick(c, [6.0, 8.0, 10.0]);
        extrude(g, f, s, &tw, h, th, mul(brick, 0.95));
        extrude(g, f, Metal, &offset_poly(&tw, -0.3), th, th + 0.4, mul(pal.steel, 0.7));
        g.part(Glow).boxed(f.at2(interior_anchor(&tw), th + 0.7), Vec3::splat(0.4), 0.0, rgba(EMERGENCY_RED));
    }
    // An engine out on the apron, nose to the road.
    let ap = front.at(-front.len * 0.25, -4.5);
    if vehicle_fits(c, ap, FRAC_PI_2, Vehicle::Truck) && !nd_sim::zoning::point_in_polygon(ap, &main) {
        vehicle(g, f, pal, rng, ap, 0.0, -FRAC_PI_2, Vehicle::Truck, FIRE_RED);
        f.bx(g, Glow, ap.x, 3.05, ap.y + 2.5, Vec3::new(1.6, 0.2, 0.3), EMERGENCY_RED);
    }
    if c.tier == Tier::High {
        let r = (inradius(&main) * 0.7).min(7.0);
        if r > 3.0 {
            helipad(g, c, interior_anchor(&main), h + 0.2, r);
        }
    } else {
        let keep = kit::roof_core(g, c, &main, h, kit::Wall::new(s, brick), 0xF1E3);
        roof_gear(g, c, rng, &keep.map_or(main.clone(), |k| k.rest(&main)), h, 0.25);
        kit::roof_plant_around(g, c, &main, h, keep, 0xF1E1);
    }
    floodlight(g, c, front.at(front.len * 0.5 + 0.8, -1.0), 7.0);
    // [r41-civic] A hydrant at the apron's corner, a flagpole by the
    // side door, the apron's tire-dark stains.
    let hp = front.at(-front.len * 0.5 - 0.6, 1.2);
    if c.inside_local(hp) && distance_to_boundary(hp, &c.lot_poly) > 0.4 {
        crate::props::hydrant(g, f.to_world(hp.x, hp.y), f.yaw(), [0.7, 0.1, 0.06]);
    }
    if apron > 3.0 {
        kit::flags(g, c, &front, front.len * 0.5 - 0.2, apron - 1.2, 1, 0.0, 9.0);
    }
    let apron_poly = [front.at(-front.len * 0.5, 0.2), front.at(front.len * 0.5, 0.2), front.at(front.len * 0.5, apron.max(0.5)), front.at(-front.len * 0.5, apron.max(0.5))];
    kit::oil_stains(g, c, &apron_poly, 0.03, 6, 0xF1E2);
}

pub fn hospital(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let _lot = yard(g, c, 0.4, Paving, mul(pal.paving, 1.15));
    let white = [0.82, 0.84, 0.86];
    // Podium for every tier; the medical center adds a ward tower.
    let podium = main_block(c, 0.18, 0.78, 0.55);
    let pf = tier_pick(c, [1, 2, 3]);
    let ph = block(g, c, rng, &podium, 0.0, pf, Plaster, white);
    let front = c.front_face(&podium);
    // Colored band and the green cross. [r41-civic] The band, 0.27 m proud,
    // runs round the parapet over the cornice, clear of the top floor's
    // window heads (on the wall it lay on them); the cross stands on the
    // roof over the front (it covered a window).
    // A deep green fascia (the bright green washed out the white name by
    // day), tall enough for the name to read from across the street.
    let ring = offset_poly(&podium, -0.27);
    // A wall 25 cm thick round the parapet, capped (as a solid its top lay
    // over the whole roof, green from above).
    parapet(g, c, &ring, ph + 0.05, 0.9, 0.25, Panel, mul(MEDIC_GREEN, 0.075));
    cross(g, c, &front, front.len * 0.32, ph, 1.8, MEDIC_GREEN);
    entrance(g, c, rng, &front, -front.len * 0.15, 3.0, 3.0);
    // Emergency entrance: a deep canopy over the ambulance bay with a red sign.
    let t = front.len * 0.3;
    let mut depth = 6.0f32;
    while depth > 1.0 && !(c.inside_local(front.at(t - 3.8, depth + 0.3)) && c.inside_local(front.at(t + 3.8, depth + 0.3))) {
        depth -= 0.5;
    }
    if depth > 1.0 {
        canopy(g, c, &front, t, 3.6, 7.0, depth, mul(c.style.trim_color, 0.9));
    }
    // [r41-civic] EMERGENCY in lit letters over the bay (a red strip
    // before), the hospital's name along the podium, the bay painted for
    // ambulances only, bollards along the drop-off.
    front.decal(g, f, Matte, t, 4.4, 0.24, 5.2, 0.75, mul(EMERGENCY_RED, 0.06));
    kit::lettering(g, c, &front, t, 4.4, 0.262, 5.0, 0.6, "EMERGENCY", EMERGENCY_RED, true);
    let name = tier_pick(c, ["CLINIC", "COMMUNITY HOSPITAL", "MEDICAL CENTER"]);
    // On the band in lit white letters (dark green on green could not be
    // read by day), as tall as the band takes.
    kit::lettering(g, c, &front, -front.len * 0.15, ph + 0.5, 0.292, (front.len * 0.55).min(name.len() as f32 * 0.62), 0.64, name, [1.7, 1.75, 1.7], true);
    if depth > 2.5 {
        let yellow = mul([0.85, 0.66, 0.08], 1.0 - 0.4 * c.wear);
        g.lod(Lod::Near, |g| {
            for (dt, w, d) in [(-3.4f32, 0.12f32, depth), (3.4, 0.12, depth), (0.0, 6.9, 0.12)] {
                let p = front.at(t + dt, if d < 1.0 { depth - 0.2 } else { depth * 0.5 });
                f.flat(g, Matte, p.x, 0.048, p.y, w, d, front.yaw(), yellow);
            }
            for j in 0..((depth - 1.0) / 1.1) as i32 {
                let p = front.at(t, 0.8 + j as f32 * 1.1);
                f.flat(g, Matte, p.x, 0.047, p.y, 6.4, 0.14, front.yaw() + 0.5, mul(yellow, 0.9));
            }
        });
    }
    let reach = c.reach_out(&front);
    if reach > 2.0 {
        g.lod(Lod::Near, |g| {
            for k in 0..5 {
                let p = front.at(-front.len * 0.42 + k as f32 * 1.6, (reach - 0.8).min(5.0));
                if c.inside_local(p) && !nd_sim::zoning::point_in_polygon(p, &podium) {
                    g.part(Matte).cylinder(f.to_world(p.x, p.y), 0.12, 0.11, 0.0, 0.95, 8, rgba(mul(c.palette.steel, 0.65)));
                }
            }
        });
    }
    kit::door_fittings(g, c, &front, -front.len * 0.15, 3.0, 3.0, 0x4E5);
    let bay = front.at(t, -3.5);
    if vehicle_fits(c, bay, 0.0, Vehicle::Van) && !nd_sim::zoning::point_in_polygon(bay, &podium) {
        vehicle(g, f, pal, rng, bay, 0.0, front.yaw(), Vehicle::Van, [0.9, 0.9, 0.88]);
        light_bar(g, c, bay, 2.3, EMERGENCY_RED, mul(pal.lamp, 1.2));
    }
    let top = if c.tier == Tier::Low {
        let keep = kit::roof_core(g, c, &podium, ph, kit::Wall::new(Plaster, white), 0x4E8);
        roof_gear(g, c, rng, &keep.map_or(podium.clone(), |k| k.rest(&podium)), ph, 0.3);
        kit::roof_plant_around(g, c, &podium, ph, keep, 0x4E6);
        ph
    } else {
        // Ward block on the podium, slimmer, with a lit cross high up.
        let wards = fit_inside(c, &scale_poly(&podium, 0.62));
        let wf = tier_pick(c, [0, 2, 5]);
        let wh = block(g, c, rng, &wards, ph, wf, Panel, mul(white, 0.95));
        let wfront = c.front_face(&wards);
        // [r41-civic] The podium's roof round the ward block and the ward
        // block's own roof in membrane sheets (mid), clear of the block, the
        // plant penthouse and the helipad.
        let (wlo, whi) = bounds(&wards);
        let wc = (wlo + whi) * 0.5;
        kit::roof_finish(g, c, &podium, ph, &[(wc, (whi - wlo).length() * 0.5 + 0.4)], 0x4E9);
        let ward_keep = (inradius(&wards) * 0.85).min(8.0) + 1.0;
        kit::roof_finish(g, c, &wards, wh, &[(interior_anchor(&wards), if c.tier == Tier::High { ward_keep } else { inradius(&wards) * 0.75 + 0.5 })], 0x4EA);
        if c.tier == Tier::High {
            // [r41-civic] The helipad takes the ward roof: the cross stands
            // on the podium roof in front of the ward block, clear of the
            // pad's rim (it stood on it); on the ward roof if the podium
            // has no room before it.
            let gap = (1..=8).map(|k| k as f32 * 0.5).take_while(|d| nd_sim::zoning::point_in_polygon(wfront.at(0.0, *d), &offset_poly(&podium, 0.9))).last();
            match gap {
                Some(d) if d >= 1.5 => cross_at(g, c, &wfront, 0.0, ph, (d * 0.5).max(1.0), 2.6, MEDIC_GREEN),
                _ => {
                    // On the ward block's wall under the roof edge.
                    let y = wh - 2.6 * 0.75;
                    wfront.bx(g, f, Metal, 0.0, y, 0.08, Vec3::new(2.86, 2.86, 0.12), [0.86, 0.87, 0.87]);
                    wfront.decal(g, f, Glow, 0.0, y, 0.15, 2.6, 2.6 * 0.33, MEDIC_GREEN);
                    wfront.decal(g, f, Glow, 0.0, y, 0.16, 2.6 * 0.33, 2.6, MEDIC_GREEN);
                }
            }
        } else {
            cross(g, c, &wfront, 0.0, wh, 2.6, MEDIC_GREEN);
        }
        if c.tier == Tier::Mid {
            // [r41-civic] The plant penthouse every ward block carries: a
            // louvered steel box set back on the roof (the loose air handler
            // where the roof is too small for one).
            let pent = offset_poly(&wards, (inradius(&wards) * 0.35).max(1.5));
            if pent.len() < 3 || inradius(&pent) <= 1.5 {
                kit::roof_plant(g, c, &wards, wh, 0x4E7);
            } else {
                extrude(g, f, Metal, &pent, wh, wh + 3.2, mul(c.palette.steel, 0.75));
                parapet(g, c, &pent, wh + 3.2, 0.3, 0.15, Metal, mul(c.palette.steel, 0.6));
                g.lod(Lod::Near, |g| {
                    for face in c.faces(&pent) {
                        for k in 0..6 {
                            face.decal(g, f, Matte, 0.0, wh + 1.0 + k as f32 * 0.28, 0.021, face.len * 0.8, 0.06, mul(c.palette.steel, 0.35));
                        }
                    }
                });
            }
        }
        wh
    };
    // [r41-civic] The bulk oxygen tank every hospital keeps outside, in a
    // caged compound by a back corner (mid; the cage near).
    let (plo, phi) = bounds(&podium);
    let o2 = Vec2::new(phi.x + 2.2, phi.y - 2.0);
    if c.inside_local(o2) && distance_to_boundary(o2, &c.lot_poly) > 2.0 && !nd_sim::zoning::point_in_polygon(o2, &podium) {
        g.lod(Lod::Mid, |g| tank_vertical(g, f, o2, 0.75, 0.31, 5.0, Metal, [0.78, 0.79, 0.8]));
        g.lod(Lod::Near, |g| {
            f.bx(g, Concrete, o2.x, 0.15, o2.y, Vec3::new(2.4, 0.3, 2.4), mul(c.palette.concrete(0), 1.05));
            for (a, b) in [((-1.3f32, -1.3f32), (1.3f32, -1.3f32)), ((1.3, -1.3), (1.3, 1.3)), ((1.3, 1.3), (-1.3, 1.3)), ((-1.3, 1.3), (-1.3, -1.3))] {
                fence(g, c, o2 + Vec2::new(a.0, a.1), o2 + Vec2::new(b.0, b.1), 1.8, false);
            }
        });
    }
    let _ = plo;
    if c.tier == Tier::High {
        let base = fit_inside(c, &scale_poly(&podium, 0.62));
        let r = (inradius(&base) * 0.85).min(8.0);
        if r > 3.0 {
            helipad(g, c, interior_anchor(&base), top + 0.2, r);
            g.part(Glow).boxed(f.at2(interior_anchor(&base), top + 0.6), Vec3::new(r * 0.3, 0.06, r * 0.9), 0.0, rgba(EMERGENCY_RED));
        }
    }
    // A few trees and benches on the forecourt.
    for k in 0..3 {
        let p = front.at(-front.len * 0.4 + k as f32 * 3.0, -3.0);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.5 && !nd_sim::zoning::point_in_polygon(p, &podium) {
            tree_in(g, f, pal, p, 3.5, 2.4, pal.foliage);
        }
    }
}

pub fn school(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let _lot = yard(g, c, 0.4, Paving, mul(pal.paving, 1.0));
    let floors = tier_pick(c, [1, 2, 3]);
    // Classroom wing along the road; the yard behind it.
    let wing = main_block(c, 0.04, 0.85, 0.38);
    let wall = tier_pick(c, [mul(pick(rng, &pal.plaster), 1.0), mul(pick(rng, &pal.brick), 1.0), mul(pick(rng, &pal.glass), 0.9)]);
    let s = if c.tier == Tier::High { Glass } else { Plaster };
    let h = block(g, c, rng, &wing, 0.0, floors, s, wall);
    let front = c.front_face(&wing);
    // [r41-civic] The gym hall at one end of the wing, a storey and a half
    // over the classrooms, its clerestory band under the roof: the school's
    // shape from down the street (one long flat box before).
    if c.tier != Tier::High {
        let (wlo, whi) = bounds(&wing);
        let gw = ((whi.x - wlo.x) * 0.28).clamp(8.0, 18.0);
        let east = kit::h01(c, 0x5C5) < 0.5;
        let (u0, u1) = if east { (whi.x - gw, whi.x - 0.3) } else { (wlo.x + 0.3, wlo.x + gw) };
        let gym = fit_inside(c, &rect((u0 + u1) * 0.5, (wlo.y + whi.y) * 0.5, (u1 - u0) * 0.5, (whi.y - wlo.y) * 0.5 - 0.3));
        if gym.len() >= 3 && inradius(&gym) > 2.5 {
            let gh = h + 1.2 + c.fh() * 0.6;
            extrude(g, f, s, &gym, h, gh, mul(wall, 0.96));
            parapet(g, c, &gym, gh, 0.6, 0.25, s, mul(wall, 0.85));
            for face in c.faces(&gym) {
                if face.len > 4.0 && c.reach_out(&face) > -0.25 {
                    face.decal(g, f, Glass, 0.0, gh - 1.0, 0.05, face.len - 1.2, 1.1, pal.glass_dark);
                    g.lod(Lod::Mid, |g| face.reveal(g, c, 0.0, gh - 1.0, face.len - 1.2, 1.1, 0.12, kit::DEEP_REVEAL, mul(wall, 0.9)));
                }
            }
        }
    }
    entrance(g, c, rng, &front, 0.0, 3.0, 3.0);
    front.bx(g, f, Panel, 0.0, h + 0.5, 0.2, Vec3::new((front.len * 0.5).min(10.0), 1.0, 0.2), SCHOOL_YELLOW);
    // [r41-civic] The school's name on its board (a lit strip before), a
    // flag by the door, the bike racks, the door's lamps and number.
    let name = tier_pick(c, ["ELEMENTARY SCHOOL", "MIDDLE SCHOOL", "HIGH SCHOOL"]);
    kit::lettering(g, c, &front, 0.0, h + 0.5, 0.322, (front.len * 0.5).min(10.0) - 0.4, 0.62, name, mul([0.05, 0.08, 0.2], 1.0), false);
    front.decal(g, f, Glow, 0.0, h - 0.08, 0.32, (front.len * 0.4).min(8.0), 0.08, mul(pal.lamp, 0.7));
    kit::door_fittings(g, c, &front, 0.0, 3.0, 3.0, 0x5C0);
    let reach = c.reach_out(&front);
    if reach > 1.8 {
        // The pole stands off the name board's end (in front of it the
        // flag hid the name).
        kit::flags(g, c, &front, -((front.len * 0.5).min(10.0) * 0.5 + 2.2), (reach * 0.5).min(2.5), 1, 0.0, 9.0);
        let n = (((reach - 0.6).min(3.0)) / 0.8) as i32;
        for k in 0..n.min(5) {
            let p = front.at(3.4 + k as f32 * 0.75, (reach * 0.5).min(1.6));
            if c.inside_local(p) && kit::h01(c, 0x5C1 + k as u64) < 0.8 {
                let col = pick(&mut nd_sim::rng_for(c.seed, 0x5C2 + k as u64), &pal.car_colors);
                crate::props::bicycle(g, crate::props::Pose::along(f.at2(p, 0.0), f.to_world(front.out.x, front.out.y) - f.to_world(0.0, 0.0)), crate::props::Bike::plain(col));
            }
        }
    }
    if c.tier == Tier::High {
        // College: a glass atrium and a taller lecture block.
        let atrium = fit_inside(c, &scale_poly(&wing, 0.4));
        extrude(g, f, Glass, &atrium, h, h + 6.0, mul(pal.glass_dark, 1.2));
        curtain_lights(g, c, rng, &atrium, h, 1, 6.0);
    } else {
        roof_gear(g, c, rng, &wing, h, 0.2);
    }
    // [r41-civic] The wing's roof in its membrane's sheets and repairs (mid).
    kit::roof_finish(g, c, &wing, h, &[], 0x5C9);
    // The yard: a court with lines and hoops, a fence, trees on the edge.
    let (_, hi) = bounds(&wing);
    let (llo, lhi) = bounds(&c.lot_poly);
    let yv = (hi.y + lhi.y) * 0.5;
    let court = fit_inside(c, &rect((llo.x + lhi.x) * 0.5, yv, ((lhi.x - llo.x) * 0.3).min(14.0), ((lhi.y - hi.y) * 0.3).clamp(1.0, 8.0)));
    if court.len() >= 3 && inradius(&court) > 2.0 && !nd_sim::zoning::point_in_polygon(poly_center(&court), &wing) {
        ground(g, f, Matte, &court, 0.06, [0.2, 0.35, 0.55]);
        let (clo, chi) = bounds(&court);
        let cm = poly_center(&court);
        f.bx(g, Matte, cm.x, 0.08, cm.y, Vec3::new(0.12, 0.02, chi.y - clo.y), [0.9, 0.9, 0.9]);
        for x in [clo.x + 0.6, chi.x - 0.6] {
            if c.inside_local(Vec2::new(x, cm.y)) {
                f.bx(g, Matte, x, 1.5, cm.y, Vec3::new(0.12, 3.0, 0.12), mul(pal.steel, 0.7));
                f.bx(g, Panel, x, 3.1, cm.y, Vec3::new(0.1, 0.9, 1.4), [0.9, 0.9, 0.9]);
            }
        }
    }
    for k in 0..6 {
        let p = Vec2::new(llo.x + 2.5 + k as f32 * (lhi.x - llo.x - 5.0) / 5.0, lhi.y - 2.5);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.6 && !nd_sim::zoning::point_in_polygon(p, &wing) && !nd_sim::zoning::point_in_polygon(p, &court) {
            tree_in(g, f, pal, p, 4.0, 2.6, pal.foliage);
        }
    }
    fence_lot(g, c, &offset_poly(&c.lot_poly, 0.4), 1.8, false);
    // [r41-civic] A climbing frame and swings on the yard when it has room
    // beside the court, and the scuffed paving where the children run.
    let (_, whi) = bounds(&wing);
    let room = lhi.y - whi.y;
    let pg = Vec2::new(llo.x + (lhi.x - llo.x) * 0.18, (whi.y + lhi.y) * 0.5);
    let r = (room * 0.3).min(5.0);
    if r > 2.5 && c.inside_local(pg) && distance_to_boundary(pg, &c.lot_poly) > r + 0.5 && (court.len() < 3 || (!nd_sim::zoning::point_in_polygon(pg, &court) && poly_center(&court).distance(pg) > r + inradius(&court) + 1.0)) {
        let w = f.to_world(pg.x, pg.y);
        super::park_playground(g, &mut nd_sim::rng_for(c.seed, 0x5C3), w, r, f.yaw(), c.tier, pal);
    }
    let yard_poly = [Vec2::new(llo.x, whi.y + 0.5), Vec2::new(lhi.x, whi.y + 0.5), Vec2::new(lhi.x, lhi.y), Vec2::new(llo.x, lhi.y)];
    kit::oil_stains(g, c, &yard_poly, 0.03, 5, 0x5C4);
}

pub fn dispatch_center(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let _lot = yard(g, c, 0.4, Asphalt, mul(pal.asphalt, 1.25));
    let floors = tier_pick(c, [1, 2, 5]);
    let main = main_block(c, 0.15, 0.6, 0.6);
    let wall = tier_pick(c, [mul(pick(rng, &pal.concrete), 0.7), mul(pick(rng, &pal.panel), 0.7), [0.12, 0.13, 0.16]]);
    let fh = c.fh();
    let h = floors as f32 * fh;
    extrude(g, f, Panel, &main, 0.0, h, wall);
    parapet(g, c, &main, h, 0.8, 0.3, Panel, mul(wall, 0.8));
    // The ops room: a continuous band of screen-lit glass on every floor.
    // [r41-civic] Set in a reveal (near) over a sill (mid), with mullions
    // every 1.5 m (near); the side and back walls' pipes and cabinets.
    for (i, face) in c.faces(&main).into_iter().enumerate() {
        if face.len > 3.0 {
            for k in 0..floors {
                let y = k as f32 * fh + fh * 0.55;
                let (w, bh) = (face.len - 1.2, fh * 0.35);
                // [r41-civic] Lit bay by bay, the screens behind each pane
                // brighter or dimmer by hash (one even blue band read as a
                // painted stripe), the bays' steel mullions from a few
                // blocks (they were near only, and thin).
                let n = (w / 1.5).round().max(1.0) as i32;
                let base = 0.35 + 0.3 * c.lit_chance();
                for j in 0..n {
                    let t = -w * 0.5 + (j as f32 + 0.5) * w / n as f32;
                    let v = 0.55 + kit::h01(c, 0xD3A ^ ((i as u64) << 12) ^ ((k as u64) << 6) ^ j as u64) * 0.75;
                    let tint = mix([0.3, 0.9, 1.6], [0.5, 0.75, 1.3], kit::h01(c, 0xD3B ^ ((i as u64) << 12) ^ ((k as u64) << 6) ^ j as u64));
                    face.decal(g, f, Glow, t, y, 0.06, w / n as f32, bh, mul(tint, base * v));
                }
                if c.reach_out(&face) > -0.25 {
                    // [r41-civic] The ribbon's reveal 19 cm deep, from a few
                    // blocks (it was near only).
                    g.lod(Lod::Mid, |g| face.reveal(g, c, 0.0, y, w, bh, 0.1, kit::DEEP_REVEAL, mul(wall, 0.85)));
                    g.lod(Lod::Mid, |g| {
                        for j in 1..n {
                            face.bx(g, f, Metal, -w * 0.5 + j as f32 * w / n as f32, y, 0.09, Vec3::new(0.1, bh, 0.06), mul(c.palette.steel, 0.35));
                        }
                        face.bx(g, f, Metal, 0.0, y + bh * 0.18, 0.09, Vec3::new(w, 0.06, 0.05), mul(c.palette.steel, 0.35));
                    });
                    g.lod(Lod::Mid, |g| face.bx(g, f, Concrete, 0.0, y - bh * 0.5 - 0.08 + 0.03, 0.079, Vec3::new(w + 0.254, 0.07, 0.182), mix(wall, SILL_STONE, 0.5)));
                }
            }
            if !face.is_front {
                kit::wall_services(g, c, &face, h, fh * 0.55 - fh * 0.175 - 0.15, kit::Wall::new(Panel, wall), 0xD15 ^ (i as u64) << 4);
            }
            // [r41-civic] The cladding's panels and seams.
            kit::wall_finish(g, c, &face, 0.0, h, fh, kit::Wall::new(Panel, wall), 0xD1A ^ (i as u64) << 4);
        }
        g.lod(Lod::Near, |g| super::civic::camera(g, c, &face, face.len * 0.5 - 0.5, h - 0.6));
    }
    let front = c.front_face(&main);
    // [r41-civic] Deep concrete sun fins across the front every 3 m, from
    // the ground to the parapet (the box read flat from a few blocks), and
    // a stair tower standing out at one front corner, taller than the roof,
    // with its slit windows.
    const SIGN_W: f32 = 8.0;
    let fin_col = mul(pal.concrete(0), 0.9);
    // The fins stop short of the '911 DISPATCH' board over the parapet (it
    // sits at h + 0.6, 0.9 m tall: a fin through it hid the '9').
    let sign_w = SIGN_W.min(front.len * 0.8);
    g.lod(Lod::Mid, |g| {
        let n = ((front.len - 2.0) / 3.0).floor().max(1.0) as i32;
        for k in 0..=n {
            let t = -front.len * 0.5 + 1.0 + k as f32 * (front.len - 2.0) / n as f32;
            if t.abs() < (sign_w * 0.5 + 0.3).max(1.6) {
                continue;
            }
            front.bx(g, f, Concrete, t, (h + 0.8) * 0.5, 0.4, Vec3::new(0.2, h + 0.8, 0.8), fin_col);
        }
    });
    let side = if kit::h01(c, 0xD1B) < 0.5 { -1.0f32 } else { 1.0 };
    let tw = 3.2f32;
    // 0.45 m into the block's end (at 0.6 m its side lay in the plane of
    // the front ribbon's jamb).
    let tc = front.at(side * (front.len * 0.5 + tw * 0.5 - 0.45), -tw * 0.5 + 1.0);
    let corners = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0)];
    if floors >= 2 && corners.iter().all(|o| { let q = tc + front.tangent * o.x * tw * 0.5 + front.out * o.y * tw * 0.5; c.inside_local(q) && distance_to_boundary(q, &c.lot_poly) > 0.5 }) {
        let th = h + 2.4;
        let tf = Face::new(tc - front.tangent * tw * 0.5 + front.out * tw * 0.5, tc + front.tangent * tw * 0.5 + front.out * tw * 0.5, front.out);
        tf.bx(g, f, Concrete, 0.0, th * 0.5, -tw * 0.5, Vec3::new(tw, th, tw), fin_col);
        tf.bx(g, f, Concrete, 0.0, th + 0.1, -tw * 0.5, Vec3::new(tw + 0.2, 0.2, tw + 0.2), mul(fin_col, 1.1));
        let mut y = fh * 0.75;
        while y < th - 1.0 {
            tf.glaze(g, c, 0.0, y, crate::depth::PANE, 0.5, 1.6, Pane::Dark);
            kit::deep_opening(g, c, &tf, 0.0, y, 0.5, 1.6, 0.1, fin_col, kit::Wall::new(Concrete, fin_col), true);
            y += fh;
        }
        kit::wall_finish(g, c, &tf, 0.0, th, fh, kit::Wall::new(Concrete, fin_col), 0xD1C);
    }
    sign(g, c, &front, h + 0.6, SIGN_W, mul(EMERGENCY_RED, 0.7), "911 DISPATCH");
    entrance(g, c, rng, &front, 0.0, 2.0, 2.8);
    kit::door_fittings(g, c, &front, 0.0, 2.0, 2.8, 0xD16);
    // [r41-civic] The standby generator in its housing behind, its exhaust
    // stack and day tank (mid), the stains round it (near).
    let (mlo, mhi) = bounds(&main);
    let gen = Vec2::new((mlo.x + mhi.x) * 0.5, mhi.y + 3.2);
    if [Vec2::new(-3.4, -1.6), Vec2::new(3.4, -1.6), Vec2::new(3.4, 1.6), Vec2::new(-3.4, 1.6)].iter().all(|o| c.inside_local(gen + *o) && distance_to_boundary(gen + *o, &c.lot_poly) > 0.6) {
        let body = mul(c.palette.steel, 0.75);
        g.lod(Lod::Mid, |g| {
            f.bx(g, Concrete, gen.x, 0.1, gen.y, Vec3::new(6.6, 0.2, 3.0), mul(c.palette.concrete(0), 1.0));
            f.bx(g, Metal, gen.x - 0.6, 0.2 + 1.25, gen.y, Vec3::new(4.6, 2.5, 2.4), body);
            f.bx(g, Metal, gen.x - 0.6 + 1.6, 2.7 + 1.1, gen.y + 0.6, Vec3::new(0.35, 2.2, 0.35), mul(CHARCOAL, 1.2));
            tank_horizontal(g, f, Vec2::new(gen.x + 2.5, gen.y), std::f32::consts::FRAC_PI_2, 2.4, 0.6, 0.9, mul(body, 1.1));
        });
        g.lod(Lod::Near, |g| {
            louvres(g, f, Vec2::new(gen.x - 0.6, gen.y), 0.2, 4.6, 2.5, 2.4, 0.0, mul(body, 0.6));
        });
        kit::oil_stains(g, c, &[gen + Vec2::new(-4.0, -2.2), gen + Vec2::new(4.0, -2.2), gen + Vec2::new(4.0, 2.2), gen + Vec2::new(-4.0, 2.2)], 0.03, 4, 0xD17);
    }
    // Radio mast and dishes; a taller mast with aviation lights at the top tier.
    let keep = kit::roof_core(g, c, &main, h, kit::Wall::new(Panel, wall), 0xD19);
    // [r41-civic] The mast moved past the core must still stand on the roof
    // (0.6 m in from the parapet, as at the police station); else it takes
    // the middle of the roof beside the core, and on a roof too narrow for
    // either it is left out with its dishes and light.
    let on_roof = |p: Vec2| nd_sim::zoning::point_in_polygon(p, &offset_poly(&main, 0.6));
    let a = interior_anchor(&main);
    let a = keep.map_or(a, |k| k.clear(a, 0.8));
    let a = if on_roof(a) {
        Some(a)
    } else {
        keep.map(|k| interior_anchor(&k.rest(&main))).filter(|p| on_roof(*p) && keep.is_none_or(|k| !k.overlaps(*p, Vec2::splat(0.8))))
    };
    if let Some(a) = a {
        let mast = tier_pick(c, [10.0, 16.0, 26.0]);
        antenna_mast(g, c, a, h, mast);
        for (k, d) in [Vec2::new(2.5, 1.5), Vec2::new(-2.5, -1.0)].iter().enumerate() {
            let p = a + *d;
            if nd_sim::zoning::point_in_polygon(p, &main) && keep.is_none_or(|kp| !kp.overlaps(p, Vec2::splat(1.4))) && k < tier_pick(c, [1, 2, 2]) {
                dish(g, f, p, h, 1.0 + k as f32 * 0.4, [0.85, 0.85, 0.85]);
            }
        }
        aviation_light(g, pal, f.at2(a, h + mast + 0.3), 0.5);
    }
    kit::roof_plant_around(g, c, &main, h, keep, 0xD18);
    secure_yard(g, c, &main, 2.4, true);
    floodlight(g, c, front.at(front.len * 0.4, -1.2), 6.0);
}

/// An oval bowl of terraces round a floodlit pitch; the top tier gets a
/// roof ring and a band of LED screens.
pub fn stadium(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let _plaza = yard(g, c, 0.4, Paving, pal.paving);
    let center = interior_anchor(&c.poly);
    let (lo, hi) = bounds(&c.poly);
    let room = inradius(&c.poly).max(3.0);
    // Ellipse along the longer axis, kept inside the footprint.
    let (ax, ay) = if hi.x - lo.x > hi.y - lo.y { (1.35f32, 1.0f32) } else { (1.0, 1.35) };
    let n = 24;
    let oval = |r: f32| -> Vec<Vec2> { (0..n).map(|i| { let a = i as f32 / n as f32 * TAU; center + Vec2::new(a.cos() * r * ax, a.sin() * r * ay) }).collect() };
    let mut r = room * 0.95;
    let mut outer = oval(r);
    for _ in 0..12 {
        if poly_inside(c, &outer) {
            break;
        }
        r *= 0.9;
        outer = oval(r);
    }
    // [r31-island] (PT31-3) On a site of a real stadium's size the stands
    // rise with the bowl (a 15-25,000 seat stadium is 20-35 m to the rim);
    // the old small sites keep their tier's height.
    let h = (r * 0.3).clamp(tier_pick(c, [6.0, 12.0, 20.0]), tier_pick(c, [16.0, 28.0, 40.0]));
    let inner = oval(r * 0.62);
    let panel = pick(rng, &pal.panel);
    // Pitch, raking stands from the touchline up to the rim, and the open
    // outer wall: quads, not solids, so nothing caps the bowl.
    ground(g, f, Foliage, &inner, 0.06, [0.15, 0.42, 0.18]);
    let rim = oval(r * 0.96);
    let center3 = f.at2(center, 0.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (f.at2(inner[i], 0.6), f.at2(inner[j], 0.6));
        let (cc, d) = (f.at2(rim[j], h), f.at2(rim[i], h));
        g.part(Concrete).quad_facing([a, b, cc, d], (center3 - (a + b) * 0.5).normalize_or_zero() + Vec3::Y, rgba(mul(pal.concrete(0), 0.9)));
        // Seats: a coloured band halfway up.
        let (sa, sb) = (a.lerp(d, 0.45), b.lerp(cc, 0.45));
        let (sc, sd) = (b.lerp(cc, 0.55), a.lerp(d, 0.55));
        g.part(Matte).quad_facing([sa + Vec3::Y * 0.05, sb + Vec3::Y * 0.05, sc + Vec3::Y * 0.05, sd + Vec3::Y * 0.05], Vec3::Y, rgba(if i % 2 == 0 { [0.55, 0.1, 0.12] } else { [0.12, 0.2, 0.5] }));
        let (oa, ob) = (f.at2(outer[i], 0.0), f.at2(outer[j], 0.0));
        let (oc, od) = (f.at2(outer[j], h + 0.8), f.at2(outer[i], h + 0.8));
        let out = ((oa + ob) * 0.5 - center3).normalize_or_zero();
        g.part(Panel).quad_facing([oa, ob, oc, od], out, rgba(mul(panel, 0.9)));
        g.part(Panel).quad_facing([oa, ob, oc, od], -out, rgba(mul(panel, 0.6)));
        // Lip joining wall and stands.
        g.part(Panel).quad_facing([od, oc, cc + Vec3::Y * 0.8, d + Vec3::Y * 0.8], Vec3::Y, rgba(mul(panel, 0.8)));
    }
    // [r45-people] The rows themselves close up: a bench along each on a low
    // step of the rake (`game_rig` seats the crowd on them).
    g.lod(Lod::Near, |g| {
        let rows = stand_rows(h);
        for row in 0..rows {
            let (k, y) = stand_row(row, rows, h);
            let deep = 0.21 / (r * k);
            let (front, back) = (oval(r * k * (1.0 - deep)), oval(r * k * (1.0 + deep)));
            for i in 0..n {
                let j = (i + 1) % n;
                let q = |p: Vec2, y: f32| f.at2(p, y);
                let inward = (center3 - q((front[i] + front[j]) * 0.5, 0.0)).normalize_or_zero();
                let seat = rgba(if i % 2 == 0 { [0.40, 0.09, 0.10] } else { [0.10, 0.16, 0.36] });
                g.part(Matte).quad_facing([q(front[i], y), q(front[j], y), q(back[j], y), q(back[i], y)], Vec3::Y, seat);
                g.part(Matte).quad_facing([q(front[i], y - 0.06), q(front[j], y - 0.06), q(front[j], y), q(front[i], y)], inward, seat);
                g.part(Concrete).quad_facing([q(front[i], y - 0.55), q(front[j], y - 0.55), q(front[j], y - 0.06), q(front[i], y - 0.06)], inward, rgba(mul(pal.concrete(0), 0.55)));
            }
        }
    });
    stadium_facade(g, c, rng, center, &outer, h, panel);
    // Centre circle and halfway line.
    let ring = |k: f32| -> Vec<Vec2> { (0..n).map(|i| { let a = i as f32 / n as f32 * TAU; center + Vec2::new(a.cos(), a.sin()) * r * 0.12 * k }).collect() };
    let (c0, c1) = (ring(1.0), ring(0.85));
    for i in 0..n {
        let j = (i + 1) % n;
        g.part(Matte).quad_facing([f.at2(c1[i], 0.09), f.at2(c1[j], 0.09), f.at2(c0[j], 0.09), f.at2(c0[i], 0.09)], Vec3::Y, rgba([0.9, 0.9, 0.9]));
    }
    let across = if ax > ay { Vec2::Y } else { Vec2::X };
    let (la, lb) = (center - across * r * 0.6, center + across * r * 0.6);
    let side = Vec2::new(-across.y, across.x) * 0.08;
    g.part(Matte).quad_facing([f.at2(la - side, 0.09), f.at2(lb - side, 0.09), f.at2(lb + side, 0.09), f.at2(la + side, 0.09)], Vec3::Y, rgba([0.9, 0.9, 0.9]));
    // LED band round the outside.
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (outer[i], outer[j]);
        let mid = (a + b) * 0.5;
        let out = (mid - center).normalize_or_zero() * 0.08;
        let led = mul(crate::palette::at(&pal.led_colors, i), 0.8);
        g.part(Glow).quad_facing([f.at2(a + out, h * 0.55), f.at2(b + out, h * 0.55), f.at2(b + out, h * 0.62), f.at2(a + out, h * 0.62)], f.at2(mid + out * 10.0, 0.0) - f.at2(mid, 0.0), rgba(led));
    }
    // Gates at the road side.
    let front = c.front_face(&c.poly);
    for k in 0..3 {
        let p = center + (front.mid() - center).normalize_or_zero() * r * if ax > ay { 1.0 } else { 1.35 } * 0.98 + front.tangent * ((k as f32 - 1.0) * r * 0.3);
        f.bx(g, Glow, p.x, 3.4, p.y, Vec3::new(2.2, 0.3, 0.3), mul(pal.lamp, 0.9));
    }
    // Floodlight masts on four sides of the bowl.
    let mast_h = h + tier_pick(c, [8.0, 14.0, 18.0]);
    for k in 0..4 {
        let a = (k as f32 + 0.5) / 4.0 * TAU;
        let p = center + Vec2::new(a.cos() * r * ax * 0.86, a.sin() * r * ay * 0.86);
        if c.inside_local(p) {
            f.bx(g, Matte, p.x, mast_h * 0.5, p.y, Vec3::new(0.6, mast_h, 0.6), mul(pal.steel, 0.7));
            f.bx(g, Matte, p.x, mast_h + 0.6, p.y, Vec3::new(3.0, 1.6, 0.6), CHARCOAL);
            f.bx(g, Glow, p.x, mast_h + 0.6, p.y, Vec3::new(2.8, 1.4, 0.7), mul(pal.street_lamp, 1.6));
        }
    }
    game_rig(g, c, center, r, ax, ay, h, n, mast_h);
    if c.tier == Tier::High {
        // Roof ring on posts over the stands: an open annulus.
        let ring_o = oval(r * 1.0);
        let ring_i = oval(r * 0.78);
        for i in 0..n {
            let j = (i + 1) % n;
            let q = [f.at2(ring_i[i], h + 4.5), f.at2(ring_i[j], h + 4.5), f.at2(ring_o[j], h + 4.5), f.at2(ring_o[i], h + 4.5)];
            g.part(Metal).quad_facing(q, Vec3::Y, rgba(mul(pal.steel, 0.85)));
            g.part(Metal).quad_facing(q.map(|p| p - Vec3::Y * 0.3), -Vec3::Y, rgba(mul(pal.steel, 0.5)));
        }
        for (k, p) in ring_i.iter().enumerate() {
            if k % 3 == 0 {
                f.bx(g, Matte, p.x, h + 2.0, p.y, Vec3::new(0.4, 4.0, 0.4), mul(pal.steel, 0.6));
            }
        }
    }
    stadium_grain(g, c, center, r, ax, ay, h, &oval(r));
}

/// [r41-civic] The bowl's outside as a real stadium shows it from a few
/// blocks (it was one smooth panel wall): a concrete frame of piers at each
/// bay standing proud of the skin and past the rim, the concourse floors'
/// slab edges, the ground concourse's openings set deep between the piers,
/// the open concourses above as dark ribbons in reveals (lit after dark),
/// the cladding's panels and seams, and four ramp towers with their landings
/// round the bowl's diagonals (all mid; the base keeps the skin).
#[allow(clippy::too_many_arguments)]
fn stadium_facade(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, center: Vec2, outer: &[Vec2], h: f32, panel: [f32; 3]) {
    let f = &c.frame;
    let pal = c.palette;
    let n = outer.len();
    let top = h + 0.8;
    let frame_col = mul(pal.concrete(0), 0.92);
    let skin = kit::Wall::new(Panel, mul(panel, 0.9));
    let conc = kit::Wall::new(Concrete, frame_col);
    let led_lo = h * 0.55;
    let led_hi = h * 0.62;
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (outer[i], outer[j]);
        let out = ((a + b) * 0.5 - center).normalize_or_zero();
        let face = Face::new(a, b, out);
        if face.len < 3.0 {
            continue;
        }
        let bay = face.len - 1.4;
        // The panels' seams and the floors' joints over the whole skin.
        kit::wall_finish(g, c, &face, 0.0, top, 4.4, skin, 0x57A ^ (i as u64) << 6);
        g.lod(Lod::Mid, |g| {
            // The pier at the bay's start, proud of the skin and 1.2 m past the rim.
            let pa = a + out * 0.0;
            let pf = Face::new(pa - face.tangent * 0.6, pa + face.tangent * 0.6, out);
            pf.bx(g, f, Concrete, 0.0, (top + 1.2) * 0.5, 0.3, Vec3::new(1.2, top + 1.2, 0.8), frame_col);
            pf.bx(g, f, Concrete, 0.0, top + 1.25, 0.3, Vec3::new(1.4, 0.1, 1.0), mul(frame_col, 1.08));
            // The concourse floor's slab edge over the ground concourse.
            if h >= 6.0 {
                face.bx(g, f, Concrete, 0.0, 4.4, 0.12, Vec3::new(face.len, 0.4, 0.36), frame_col);
            }
        });
        // The ground concourse's openings, two per bay, deep in the frame.
        // Lit after dark, so no head shadow on the glass (it lay over the
        // top of the glow); each a little dimmer or warmer than the next
        // (hashed), split by steel mullions and a transom (near).
        if h >= 6.0 {
            for (q, k) in [-0.25f32, 0.25].into_iter().enumerate() {
                let w = (bay * 0.38).min(6.0);
                let key = 0x57B ^ (i as u64) << 6 ^ q as u64;
                let warm = mix(pal.window_warm, [1.0, 0.55, 0.22], 0.4 + kit::h01(c, key) * 0.6);
                let lit = kit::h01(c, key ^ 0x11) < 0.85;
                kit::night_pane(g, c, &face, k * bay, 1.8, w, 3.2, mul(warm, 0.16 + 0.16 * kit::h01(c, key ^ 0x22)), lit);
                kit::deep_opening(g, c, &face, k * bay, 1.8, w, 3.2, 0.18, frame_col, conc, !lit);
                g.lod(Lod::Mid, |g| {
                    let m = ((w / 1.4).round() as i32).max(2);
                    for j in 1..m {
                        face.decal(g, f, Matte, k * bay - w * 0.5 + j as f32 * w / m as f32, 1.8, 0.071, 0.07, 3.15, mul(c.palette.steel, 0.4));
                    }
                    face.decal(g, f, Matte, k * bay, 2.7, 0.0715, w * 0.99, 0.07, mul(c.palette.steel, 0.4));
                });
            }
        }
        // The open concourses above: below the LED band and over it.
        let lo_band = (5.0, led_lo - 0.5);
        let hi_band = (led_hi + 0.6, top - 1.3);
        for (y0, y1) in [lo_band, hi_band] {
            if y1 - y0 >= 1.8 {
                // Dark by day, the concourse lights after dark (a stadium's
                // card counts no storeys: no window lights).
                let bh = (y1 - y0).min(3.2);
                let y = (y0 + y1) * 0.5;
                let lit = rng.random_bool(0.6);
                let dim = 0.2 + 0.2 * kit::h01(c, 0x57C ^ (i as u64) << 6 ^ y.to_bits() as u64);
                kit::night_pane(g, c, &face, 0.0, y, bay, bh, mul(mix(pal.window_cold, pal.window_warm, dim), dim), lit);
                kit::deep_opening(g, c, &face, 0.0, y, bay, bh, 0.1, c.style.trim_color, skin, !lit);
                g.lod(Lod::Mid, |g| {
                    let n = ((bay / 1.5) as i32).max(1);
                    for k in 1..n {
                        face.decal(g, f, Matte, -bay * 0.5 + k as f32 * bay / n as f32, y, 0.071, 0.06, bh * 0.98, mul(c.style.trim_color, 0.8));
                    }
                });
            }
        }
    }
    // Ramp towers at the diagonals, outside the wall.
    let (lo, hi) = bounds(outer);
    let ext = (hi - lo) * 0.5;
    for k in 0..4 {
        let ang = (k as f32 + 0.5) / 4.0 * TAU;
        let dir = Vec2::new(ang.cos() * ext.x, ang.sin() * ext.y);
        let rad = (h * 0.16).clamp(2.5, 5.0);
        let p = center + dir + dir.normalize_or_zero() * (rad - 0.6);
        let w = f.to_world(p.x, p.y);
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < rad + 0.5 {
            continue;
        }
        let th = top - 0.6;
        g.lod(Lod::Mid, |g| {
            g.part(Concrete).cylinder_capped(w, rad, rad, 0.0, th, 16, false, true, rgba(frame_col));
            let mut y = 3.2;
            while y < th - 0.8 {
                g.part(Concrete).cylinder_capped(w, rad + 0.25, rad + 0.25, y - 0.35, y, 16, true, true, rgba(mul(frame_col, 1.08)));
                g.part(Matte).cylinder(w, rad + 0.02, rad + 0.02, y + 0.6, y + 1.8, 16, rgba(mul(pal.glass_dark, 0.8)));
                y += 3.2;
            }
            g.part(Metal).cylinder_capped(w, rad + 0.3, rad + 0.3, th, th + 0.25, 16, false, true, rgba(mul(pal.steel, 0.7)));
        });
    }
}

/// [games] A stadium's game-day dressing, kept out of its mesh: the crowd
/// in the stands, the two teams on a floodlit pitch, fans milling at the
/// gates, and the bays on the plaza the away fans' cars stand in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameRig {
    /// The building it dresses (set by whoever draws the building).
    pub building: Option<nd_sim::BuildingId>,
    pub stands: Vec<StandIn>,
    /// The two teams; the pitch under its lights, the ball and the lamps.
    pub players: Vec<StandIn>,
    pub pitch: Geometry,
    /// [r45-people] The floodlights' light as one: where it is over the middle
    /// of the pitch, how high, and the angle from straight down to the rim.
    pub light: Option<(Vec3, f32, f32)>,
    pub outside: Vec<StandIn>,
    /// Car bays on the plaza, nearest the gates first: center (world, at
    /// the ground) and heading.
    pub slots: Vec<(Vec3, f32)>,
}

/// Rows of seats up a stadium's rake, `h` from the ground to the rim.
fn stand_rows(h: f32) -> usize {
    (h / 1.4).clamp(3.0, 9.0) as usize
}

/// A row's place on the rake: its share of the bowl's radius and its height
/// (the seat's).
fn stand_row(row: usize, rows: usize, h: f32) -> (f32, f32) {
    let t = 0.12 + 0.76 * (row as f32 + 0.5) / rows as f32;
    (0.62 + (0.96 - 0.62) * t, 0.6 + (h - 0.6) * t)
}

/// [r45-people] How many looks a stadium's crowd is made of; each of them
/// has a face of their own.
const FAN_LOOKS: u64 = 72;

/// Someone come to the game (`look` of the crowd's, `h`: their own number):
/// about half in the shirt of the home side, a few in the visitors', the rest
/// as they go out.
fn fan(seed: u64, look: u64, h: u64, at: Vec3, yaw: f32, stance: Stance) -> StandIn {
    let l = nd_sim::hash::mix(seed ^ 0xFA4, look);
    let duty = match look * 100 / FAN_LOOKS {
        0..=44 => Duty::HomeFan,
        45..=55 => Duty::AwayFan,
        _ => Duty::Own,
    };
    let age = if l % 9 == 0 { 7 + (l >> 8) % 8 } else { 17 + (l >> 8) % 52 } as u8;
    StandIn::new(l, age, Tier::ALL[((l >> 20) % 3) as usize], at, yaw).as_(duty, stance).faced(nd_sim::hash::mix(h, seed))
}

/// [games] Build the stadium's `GameRig` (see `stadium` for the bowl's
/// shape: the oval of radius `r` scaled by `ax`/`ay`, stands `h` high).
#[allow(clippy::too_many_arguments)]
fn game_rig(g: &mut Geometry, c: &Ctx, center: Vec2, r: f32, ax: f32, ay: f32, h: f32, n: usize, mast_h: f32) {
    let f = &c.frame;
    let seed = c.seed;
    let at = |a: f32, k: f32| center + Vec2::new(a.cos() * r * k * ax, a.sin() * r * k * ay);
    let mut rig = GameRig::default();
    let toward = |from: Vec3, to: Vec3| (to.z - from.z).atan2(to.x - from.x);
    let middle = f.at2(center, 0.0);
    // Everyone's looks in an order of the stadium's own, each row a stretch
    // further along it, so that nobody sits beside their double.
    let mut looks: Vec<u64> = (0..FAN_LOOKS).collect();
    looks.sort_by_key(|l| nd_sim::hash::mix(seed ^ 0x100C, *l));
    // The stands: rows of spectators up the rake, from just above the
    // touchline to under the rim.
    let rows = stand_rows(h);
    for row in 0..rows {
        let (k, y) = stand_row(row, rows, h);
        // Seven to a stretch of a real stadium's row; a seat's width each on
        // a small one's.
        let per_seg = ((r * k * ax.min(ay) * TAU / n as f32 / 0.62) as usize).clamp(1, 7);
        for i in 0..n {
            for col in 0..per_seg {
                let a = (i as f32 + (col as f32 + 0.5) / per_seg as f32) / n as f32 * TAU;
                let key = (i * 1000 + col * 50 + row) as u64;
                // A few empty seats.
                if nd_sim::hash::mix(seed, key ^ 0xE0) % 9 == 0 {
                    continue;
                }
                // [r45-people] Seated on their row's bench, the feet down the
                // rake before it; one in eight up on them with the arms in
                // the air.
                let p = f.at2(at(a, k), y);
                let yaw = toward(p, middle);
                let up = nd_sim::hash::mix(seed, key ^ 0xC4) % 8 == 0;
                let ahead = Vec3::new(yaw.cos(), 0.0, yaw.sin());
                let look = looks[(i * per_seg + col + row * 29) % looks.len()];
                rig.stands.push(if up { fan(seed, look, key, p + ahead * 0.42 - Vec3::Y * 0.34, yaw, Stance::Cheer) } else { fan(seed, look, key, p + ahead * 0.10 - Vec3::Y * BENCH_SEAT, yaw, Stance::Bench) });
            }
        }
    }
    // The pitch under the lights, and the two teams on it.
    let pitch: Vec<Vec2> = (0..n).map(|i| at(i as f32 / n as f32 * TAU, 0.6)).collect();
    for i in 0..n {
        let j = (i + 1) % n;
        rig.pitch.part(Glow).quad_facing([f.at2(center, 0.08), f.at2(pitch[j], 0.08), f.at2(pitch[i], 0.08), f.at2(center, 0.08)].map(|p| p), Vec3::Y, rgba([0.16, 0.42, 0.18]));
    }
    for k in 0..22u64 {
        let side = if k < 11 { -1.0 } else { 1.0 };
        let u = (nd_sim::hash::mix(seed, 0x9100 + k) % 1000) as f32 / 1000.0;
        let v = (nd_sim::hash::mix(seed, 0x9200 + k) % 1000) as f32 / 1000.0;
        let a = if ax > ay { Vec2::new(side * (0.05 + 0.42 * u), v * 0.8 - 0.4) } else { Vec2::new(v * 0.8 - 0.4, side * (0.05 + 0.42 * u)) };
        let p = f.at2(center + Vec2::new(a.x * r * ax * 0.6, a.y * r * ay * 0.6), 0.10);
        let h = nd_sim::hash::mix(seed, 0x9300 + k);
        rig.players.push(StandIn::new(h, 19 + (h % 15) as u8, Tier::Mid, p, toward(p, middle)).as_(if k < 11 { Duty::Home } else { Duty::Away }, Stance::Up));
    }
    // The ball, a real one's size.
    let ball = f.at2(center + Vec2::new(r * 0.04, 0.0), 0.21);
    let round: Vec<(f32, f32)> = (0..=6).map(|k| (k as f32 / 6.0 * std::f32::consts::PI).sin_cos()).map(|(s, c)| (0.11 * s, ball.y - 0.11 * c)).collect();
    rig.pitch.part(Matte).lathe(Vec2::new(ball.x, ball.z), &round, 10, rgba([0.92, 0.92, 0.90]));
    let wide = r * ax.max(ay);
    // (High up, so that little of it falls outside the walls.)
    let high = h + 3.0 * wide;
    rig.light = Some((f.at2(center, high), high, (wide / (high - h)).atan()));
    // Brighter lamps on the masts while the game is on.
    for k in 0..4 {
        let a = (k as f32 + 0.5) / 4.0 * TAU;
        let p = center + Vec2::new(a.cos() * r * ax * 0.86, a.sin() * r * ay * 0.86);
        if c.inside_local(p) {
            rig.pitch.part(Glow).boxed(f.at2(p, mast_h + 0.6), Vec3::new(3.4, 1.8, 0.9), 0.0, rgba([2.4, 2.4, 2.1]));
        }
    }
    // Fans at the gates on the road side and round the bowl.
    let front = c.front_face(&c.poly);
    let gate = center + (front.mid() - center).normalize_or_zero() * r * if ax > ay { 1.0 } else { 1.35 } * 1.04;
    for k in 0..90u64 {
        let u = (nd_sim::hash::mix(seed, 0xA100 + k) % 1000) as f32 / 1000.0 - 0.5;
        let v = (nd_sim::hash::mix(seed, 0xA200 + k) % 1000) as f32 / 1000.0;
        let p = f.at2(gate + front.tangent * u * r * 0.9 + (front.mid() - center).normalize_or_zero() * v * 6.0, 0.02);
        // (Nobody in somebody else.)
        if c.inside_local(f.to_local(Vec2::new(p.x, p.z))) && rig.outside.iter().all(|o| o.at.distance(p) > 0.75) {
            let h = nd_sim::hash::mix(seed, 0xA300 + k);
            // By twos and threes, turned to someone near by, or to the gate.
            let near = rig.outside.iter().map(|o| o.at).filter(|o| o.distance(p) < 2.2).min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
            rig.outside.push(fan(seed, looks[rig.outside.len() % looks.len()], h, p, toward(p, near.unwrap_or(f.at2(gate, 0.0))), Stance::Up));
        }
    }
    // Car bays on the plaza clear of the bowl, nearest the gates first.
    let (lo, hi) = bounds(&c.poly);
    let mut bays: Vec<(f32, Vec2)> = Vec::new();
    let mut v = lo.y + 3.0;
    while v < hi.y - 3.0 {
        let mut u = lo.x + 2.0;
        while u < hi.x - 2.0 {
            let p = Vec2::new(u, v);
            let e = Vec2::new((p.x - center.x) / (r * ax), (p.y - center.y) / (r * ay));
            let corners = [p + Vec2::new(-1.2, -2.4), p + Vec2::new(1.2, -2.4), p + Vec2::new(-1.2, 2.4), p + Vec2::new(1.2, 2.4)];
            if e.length() > 1.12 && corners.iter().all(|q| c.inside_local(*q)) {
                bays.push((p.distance(gate), p));
            }
            u += 2.8;
        }
        v += 5.6;
    }
    bays.sort_by(|a, b| a.0.total_cmp(&b.0));
    rig.slots = bays.into_iter().take(160).map(|(_, p)| (f.at2(p, 0.0), f.yaw() + std::f32::consts::FRAC_PI_2)).collect();
    g.games.push(rig);
}

/// A jail: cell blocks inside a high wall with watchtowers at the corners
/// and floodlights over an exercise yard; the penitentiary gets more blocks.
pub fn prison(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let _yard = yard(g, c, 0.4, Concrete, mul(pal.concrete(0), 0.8));
    let wall = offset_poly(&c.lot_poly, 0.8);
    let grey = mul(pick(rng, &pal.concrete), 0.7);
    // The wall: thin slabs along every edge, a lit strip on top.
    let wh = tier_pick(c, [3.5, 5.0, 6.5]);
    for face in c.faces(&wall) {
        if face.len < 1.0 {
            continue;
        }
        face.bx(g, f, Concrete, 0.0, wh * 0.5, -0.3, Vec3::new(face.len, wh, 0.5), grey);
        face.bx(g, f, Glow, 0.0, wh + 0.05, -0.3, Vec3::new(face.len * 0.98, 0.08, 0.1), mul(pal.street_lamp, 0.6));
        // [r41-civic] Razor wire in coils along the top on angled brackets
        // (mid); the precast panels' joints and the rust run down from
        // their fixings on the street side (near).
        let (a, b) = (f.at2(face.at(-face.len * 0.49, -0.1), wh + 0.45), f.at2(face.at(face.len * 0.49, -0.1), wh + 0.45));
        g.lod(Lod::Mid, |g| {
            g.part(Metal).tube(a, b, 0.22, 6, rgba(mul(pal.steel, 0.55)));
            let n = (face.len / 3.0).floor().max(1.0) as i32;
            for k in 0..=n {
                let t = -face.len * 0.49 + k as f32 * face.len * 0.98 / n as f32;
                let (p0, p1) = (f.at2(face.at(t, -0.3), wh), f.at2(face.at(t, -0.05), wh + 0.6));
                g.part(Matte).beam(p0, p1, 0.05, rgba(mul(pal.steel, 0.5)));
            }
        });
        // [r41-civic] On the street side, a precast post at every third
        // panel joint and a coping along the top (mid); on the front, the
        // sally port: a steel vehicle gate between two concrete piers
        // (the wall was one blank slab at street level).
        let gate_w = if face.is_front && face.len > 14.0 { 5.0 } else { 0.0 };
        g.lod(Lod::Mid, |g| {
            let n = (face.len / 3.0).floor().max(1.0) as i32;
            for k in (3..n).step_by(3) {
                let t = -face.len * 0.5 + k as f32 * face.len / n as f32;
                if gate_w > 0.0 && t.abs() < gate_w * 0.5 + 1.2 {
                    continue;
                }
                face.bx(g, f, Concrete, t, wh * 0.5, -0.05 + 0.09, Vec3::new(0.45, wh, 0.18), mul(grey, 0.93));
            }
            face.bx(g, f, Concrete, 0.0, wh - 0.07, -0.3, Vec3::new(face.len, 0.12, 0.7), mul(grey, 1.08));
        });
        if gate_w > 0.0 {
            let gh = wh - 0.5;
            face.bx(g, f, Metal, 0.0, gh * 0.5, -0.05 + 0.04, Vec3::new(gate_w, gh, 0.08), mul(pal.steel, 0.42));
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Concrete, s * (gate_w * 0.5 + 0.35), (wh + 0.6) * 0.5, -0.05 + 0.2, Vec3::new(0.7, wh + 0.6, 0.4), mul(grey, 0.88));
            }
            face.bx(g, f, Concrete, 0.0, wh - 0.2, -0.05 + 0.16, Vec3::new(gate_w + 0.1, 0.5, 0.32), mul(grey, 0.9));
            g.lod(Lod::Mid, |g| {
                // The gate's leaves, ribbed, a seam down the middle, hazard
                // stripes along the foot.
                let n = 8;
                for k in 1..n {
                    let t = -gate_w * 0.5 + gate_w * k as f32 / n as f32;
                    face.bx(g, f, Metal, t, gh * 0.5, -0.05 + 0.1, Vec3::new(if k == n / 2 { 0.12 } else { 0.07 }, gh - 0.2, 0.06), mul(pal.steel, 0.32));
                }
                for k in 0..10 {
                    let t = -gate_w * 0.5 + gate_w * (k as f32 + 0.5) / 10.0;
                    let col = if k % 2 == 0 { [0.85, 0.68, 0.1] } else { CHARCOAL };
                    face.decal(g, f, Matte, t, 0.25, -0.05 + 0.095, gate_w / 10.0, 0.3, col);
                }
            });
        }
        g.lod(Lod::Near, |g| {
            let n = (face.len / 3.0).floor().max(1.0) as i32;
            for k in 1..n {
                let t = -face.len * 0.5 + k as f32 * face.len / n as f32;
                if gate_w > 0.0 && t.abs() < gate_w * 0.5 + 0.8 {
                    continue;
                }
                face.decal(g, f, Matte, t, wh * 0.5, -0.05 + 0.021, 0.03, wh, mul(grey, 0.6));
                if kit::h01(c, 0x7A1 ^ (k as u64) << 4 ^ face.len.to_bits() as u64) < 0.3 + 0.5 * c.wear {
                    // A soft run fading into the concrete (a hard rust bar before).
                    kit::soft_streak(g, f, &face, Concrete, t + 0.2, wh * 0.92, wh * 0.6, 0.35, -0.05 + 0.048, mix(grey, mul(pal.rust_stain, 0.55), 0.55), grey);
                }
            }
        });
    }
    // Cell blocks: one, two or three slabs side by side.
    let blocks = tier_pick(c, [1, 2, 3]);
    let floors = tier_pick(c, [1, 2, 3]);
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    for k in 0..blocks {
        let cu = lo.x + w * (k as f32 + 0.5) / blocks as f32;
        let b = fit_inside(c, &rect(cu, lo.y + d * 0.42, w * 0.4 / blocks as f32, d * 0.24));
        if b.len() < 3 || inradius(&b) < 1.0 {
            continue;
        }
        let h = floors as f32 * c.fh();
        extrude(g, f, Concrete, &b, 0.0, h, mul(grey, 1.15));
        parapet(g, c, &b, h, 0.8, 0.3, Concrete, grey);
        // [r41-civic] The stair tower at the block's end, 1.6 m over its
        // roof, with a glazed slit up its face (the blocks were plain boxes
        // from a few blocks).
        let (blo, bhi) = bounds(&b);
        let east = kit::h01(c, 0x7A7 ^ k as u64) < 0.5;
        // Standing 0.4 m out past the block's end and its long sides, so no
        // face of it lies in a face of the block.
        let sx = if east { bhi.x - 1.2 } else { blo.x + 1.2 };
        let sy = (blo.y + bhi.y) * 0.5;
        let hy = (bhi.y - blo.y) * 0.5;
        let stair = fit_inside(c, &rect(sx, sy, 1.6, if hy > 3.6 { 2.4 } else { hy + 0.4 }));
        if stair.len() >= 3 && inradius(&stair) > 0.8 {
            extrude(g, f, Concrete, &stair, 0.0, h + 1.6, mul(grey, 1.05));
            g.lod(Lod::Mid, |g| extrude(g, f, Concrete, &offset_poly(&stair, -0.08), h + 1.6, h + 1.72, mul(grey, 1.2)));
            let dir = if east { 1.0 } else { -1.0 };
            let sf = c.faces(&stair).into_iter().max_by(|a, b| (a.out.x * dir).total_cmp(&(b.out.x * dir))).unwrap_or_else(|| c.front_face(&stair));
            sf.glaze(g, c, 0.0, (h + 1.6) * 0.5, crate::depth::PANE, 0.5, h - 0.6, Pane::Dark);
            kit::deep_opening(g, c, &sf, 0.0, (h + 1.6) * 0.5, 0.5, h - 0.6, 0.12, mul(grey, 1.05), kit::Wall::new(Concrete, mul(grey, 1.05)), true);
        }
        // [r41-civic] Roof plant, the walls' pipes and dirt; on every other
        // block a caged recreation deck on the roof instead (a painted
        // court in a steel cage: blocks in one jail differ from above).
        let cage = if k % 2 == 1 { rec_cage(g, c, &b, h, east, 0x7A8 ^ k as u64) } else { false };
        if !cage {
            kit::roof_plant(g, c, &b, h, 0x7A2 ^ k as u64);
        }
        for (i, face) in c.faces(&b).into_iter().enumerate() {
            // [r41-civic] Its cast panels and joints.
            kit::wall_finish(g, c, &face, 0.0, h, c.fh(), kit::Wall::new(Concrete, mul(grey, 1.15)), 0x7A5 ^ (k as u64) << 8 ^ i as u64);
            // Not where the block stands against the perimeter wall.
            if !face.is_front && c.reach_out(&face) > 2.5 {
                kit::wall_services(g, c, &face, h, c.fh() * 0.6 - 0.6, kit::Wall::new(Concrete, mul(grey, 1.15)), 0x7A3 ^ (k as u64) << 8 ^ i as u64);
            }
        }
        for face in c.faces(&b) {
            if face.len > 3.0 {
                // Slit windows, barred; [r41-civic] 1.5 m tall (they were
                // lost from a few blocks), each column of cells between
                // precast fins 0.3 m proud (mid) where the face looks out
                // on the yard.
                let n = (face.len / 2.2) as i32;
                if c.reach_out(&face) > 2.5 && n >= 2 {
                    g.lod(Lod::Mid, |g| {
                        for i in 1..n {
                            let t = -face.len * 0.5 + i as f32 * face.len / n as f32;
                            // Clear of the stair tower at the block's end.
                            if t.abs() > face.len * 0.5 - 3.2 {
                                continue;
                            }
                            face.bx(g, f, Concrete, t, h * 0.5, 0.15, Vec3::new(0.3, h, 0.3), mul(grey, 1.22));
                        }
                    });
                }
                for i in 0..n.max(1) {
                    let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n.max(1) as f32;
                    for fl in 0..floors {
                        let y = fl as f32 * c.fh() + c.fh() * 0.55;
                        // [r41-civic] Dark by day, lit as the city lights
                        // windows (a lit slit on every cell read as flat
                        // squares), set deep in the concrete under a precast
                        // head (mid), barred (near).
                        let key = 0x7A6 ^ (k as u64) << 12 ^ (i as u64) << 4 ^ fl as u64 ^ face.len.to_bits() as u64;
                        let lit = kit::h01(c, key) < c.lit_chance() * 0.6;
                        kit::night_pane(g, c, &face, t, y, 0.3, 1.5, mul(pal.window_cold, 0.6), lit);
                        kit::deep_opening(g, c, &face, t, y, 0.3, 1.5, 0.12, mul(grey, 1.05), kit::Wall::new(Concrete, mul(grey, 1.15)), !lit);
                        g.lod(Lod::Near, |g| {
                            for bx in [-0.08f32, 0.0, 0.08] {
                                face.decal(g, f, Matte, t + bx, y, 0.071, 0.025, 1.5, CHARCOAL);
                            }
                        });
                    }
                }
            }
        }
    }
    // Watchtowers at the corners of the wall and floodlights on the yard.
    // [r41-civic] Each stands in the corner just inside the wall (its
    // inner face 0.55 m in, the tower 0.8 m either side of its center):
    // pulled 1.6 m along the diagonal it stood half in the wall, its
    // corner beads and base course buried in the wall's face.
    for inset in offset_poly(&wall, 1.4) {
        if !c.inside_local(inset) || distance_to_boundary(inset, &c.lot_poly) < 1.0 {
            continue;
        }
        let th = wh + 4.0;
        f.bx(g, Concrete, inset.x, th * 0.5, inset.y, Vec3::new(1.6, th, 1.6), grey);
        f.bx(g, Glass, inset.x, th + 0.8, inset.y, Vec3::new(2.0, 1.6, 2.0), pal.glass_dark);
        f.bx(g, Metal, inset.x, th + 1.7, inset.y, Vec3::new(2.4, 0.2, 2.4), mul(pal.steel, 0.7));
        f.bx(g, Glow, inset.x, th + 0.9, inset.y, Vec3::new(2.05, 0.15, 2.05), mul(pal.street_lamp, 1.2));
        // [r41-civic] A ladder up the tower's side and a searchlight (near).
        g.lod(Lod::Near, |g| {
            for r in 0..((th / 0.3) as i32) {
                f.bx(g, Matte, inset.x + 0.86, 0.2 + r as f32 * 0.3, inset.y, Vec3::new(0.04, 0.04, 0.45), CHARCOAL);
            }
            f.bx(g, Metal, inset.x, th + 1.95, inset.y, Vec3::new(0.5, 0.3, 0.5), mul(pal.steel, 0.6));
        });
    }
    let front = c.front_face(&wall);
    f.bx(g, Metal, front.at(0.0, -0.3).x, 2.0, front.at(0.0, -0.3).y, Vec3::new(4.0, 4.0, 0.6), mul(pal.steel, 0.5));
    sign(g, c, &front, wh + 1.0, 6.0, mul(pal.window_cold, 0.6), "CITY JAIL");
    kit::oil_stains(g, c, &wall, 0.03, 8, 0x7A4);
    floodlight(g, c, poly_center(&c.poly) + Vec2::new(0.0, d * 0.3), wh + 3.0);
}

/// [r41-civic] A jail block's caged recreation deck on its roof: a painted
/// court (two tones and its lines) inside a steel cage 3.6 m tall, posts
/// every 3 m and a frame of top rails over it (mid), chain-link on every
/// side (close), at the end of the roof away from the
/// stair tower (`east` says where it stands). Left out on a roof too small
/// for a 6 x 6 m cage; returns whether it was drawn.
fn rec_cage(g: &mut Geometry, c: &Ctx, roof: &[Vec2], y: f32, east: bool, salt: u64) -> bool {
    let f = &c.frame;
    let (lo, hi) = bounds(&offset_poly(roof, 1.2));
    let w = ((hi.x - lo.x) * 0.55).min(18.0);
    let d = (hi.y - lo.y).min(14.0);
    if w < 6.0 || d < 6.0 {
        return false;
    }
    let cx = if east { lo.x + w * 0.5 } else { hi.x - w * 0.5 };
    let cy = (lo.y + hi.y) * 0.5;
    // The rest of the roof in its membrane.
    kit::roof_finish(g, c, roof, y, &[(Vec2::new(cx, cy), Vec2::new(w, d).length() * 0.5 + 0.3)], salt ^ 0x5);
    let court = [[0.22, 0.36, 0.3], [0.3, 0.32, 0.4], [0.42, 0.3, 0.26]][(kit::h01(c, salt) * 2.99) as usize];
    g.lod(Lod::Mid, |g| {
        f.flat(g, Matte, cx, y + 0.03, cy, w, d, 0.0, court);
        f.flat(g, Matte, cx, y + 0.035, cy, w * 0.7, d * 0.7, 0.0, mul(court, 1.25));
        f.flat(g, Matte, cx, y + 0.04, cy, 0.08, d * 0.7, 0.0, [0.8, 0.8, 0.76]);
    });
    let steel = mul(c.palette.steel, 0.65);
    let ch = 3.6;
    let corners = [Vec2::new(cx - w * 0.5, cy - d * 0.5), Vec2::new(cx + w * 0.5, cy - d * 0.5), Vec2::new(cx + w * 0.5, cy + d * 0.5), Vec2::new(cx - w * 0.5, cy + d * 0.5)];
    g.lod(Lod::Mid, |g| {
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let n = ((a.distance(b) / 3.0).ceil() as i32).max(1);
            for k in 0..n {
                let p = a.lerp(b, k as f32 / n as f32);
                f.bx(g, Metal, p.x, y + ch * 0.5, p.y, Vec3::new(0.1, ch, 0.1), steel);
            }
            g.part(Metal).beam(f.at2(a, y + ch), f.at2(b, y + ch), 0.08, rgba(steel));
            g.part(Metal).beam(f.at2(a, y + 1.2), f.at2(b, y + 1.2), 0.05, rgba(steel));
        }
        // The top's frame across the cage every 3 m.
        let m = ((w / 3.0).ceil() as i32).max(1);
        for k in 1..m {
            let x = cx - w * 0.5 + w * k as f32 / m as f32;
            g.part(Metal).beam(f.at2(Vec2::new(x, cy - d * 0.5), y + ch), f.at2(Vec2::new(x, cy + d * 0.5), y + ch), 0.06, rgba(steel));
        }
    });
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        crate::props::chain_link_mesh(g, f.to_world(a.x, a.y), f.to_world(b.x, b.y), y, ch, steel);
    }
    true
}

/// [r41-civic] A stadium's street grain, round the bowl:
/// - at each of the three gates, a lettered GATE sign over it, turnstile
///   blocks (mid) and crowd barriers in front (near);
/// - ticket booths and a merchandise kiosk on the plaza (mid), bins and
///   litter by them, flyers blown against the wall (near);
/// - the wall's weather: streaks down from the rim (near);
/// - the pitch: penalty boxes and the touchline painted (near), goals at
///   the ends (mid).
#[allow(clippy::too_many_arguments)]
fn stadium_grain(g: &mut Geometry, c: &Ctx, center: Vec2, r: f32, ax: f32, ay: f32, h: f32, outer: &[Vec2]) {
    let f = &c.frame;
    let pal = c.palette;
    let front = c.front_face(&c.poly);
    let toward = (front.mid() - center).normalize_or_zero();
    let reach = r * if ax > ay { 1.0 } else { 1.35 } * 0.98;
    let mut clear = kit::Clearance::of(g);
    for k in 0..3 {
        let p = center + toward * reach + front.tangent * ((k as f32 - 1.0) * r * 0.3);
        let out = (p - center).normalize_or_zero();
        let side = out.perp();
        let face = Face::new(p - side * 1.6 + out * 0.15, p + side * 1.6 + out * 0.15, out);
        let name = ["GATE A", "GATE B", "GATE C"][k];
        kit::lettering(g, c, &face, 0.0, 4.2, 0.05, 2.4, 0.5, name, mul(pal.lamp, 1.1), true);
        g.lod(Lod::Mid, |g| {
            for j in 0..3 {
                let q = face.at(-1.1 + j as f32 * 1.1, 0.9);
                if c.inside_local(q) {
                    f.bx(g, Metal, q.x, 0.55, q.y, Vec3::new(0.5, 1.1, 0.8), mul(pal.steel, 0.7));
                }
            }
        });
        let (a, b) = (face.at(-2.2, 3.0), face.at(2.2, 3.0));
        if c.inside_local(a) && c.inside_local(b) {
            g.lod(Lod::Near, |g| {
                for (u, v) in [(a, a.lerp(b, 0.45)), (a.lerp(b, 0.55), b)] {
                    g.part(Metal).beam(f.at(u.x, 1.0, u.y), f.at(v.x, 1.0, v.y), 0.03, rgba(mul(pal.steel, 0.9)));
                    g.part(Metal).beam(f.at(u.x, 0.2, u.y), f.at(v.x, 0.2, v.y), 0.03, rgba(mul(pal.steel, 0.9)));
                    for q in [u, v] {
                        g.part(Metal).beam(f.at(q.x, 0.0, q.y), f.at(q.x, 1.0, q.y), 0.03, rgba(mul(pal.steel, 0.9)));
                    }
                }
            });
        }
        clear.take(f.to_world(p.x, p.y), 3.5);
    }
    // Booths and the kiosk on the plaza between the gates and the street.
    for (k, s) in [-1.0f32, 1.0, 0.0].iter().enumerate() {
        let p = center + toward * (reach + 6.0) + front.tangent * (s * r * 0.55);
        let w = f.to_world(p.x, p.y);
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 2.0 || !clear.free(w, 1.8) {
            continue;
        }
        clear.take(w, 1.8);
        let col = if k == 2 { [0.6, 0.08, 0.1] } else { [0.85, 0.85, 0.82] };
        // In the base mesh (its lit window floated past 700 m with the body
        // in the mid band), square to the way out, the window on that side.
        let bf = Face::new(p - toward.perp() * 1.2, p + toward.perp() * 1.2, toward);
        bf.bx(g, f, Panel, 0.0, 1.25, -0.9, Vec3::new(2.4, 2.5, 1.8), col);
        bf.bx(g, f, Panel, 0.0, 2.6, -0.9, Vec3::new(2.8, 0.2, 2.2), mul(col, 0.7));
        bf.decal(g, f, Glow, 0.0, 1.5, 0.012, 1.4, 0.6, mul(pal.window_warm, 0.6));
        let b = p + toward * 2.0 + front.tangent * 1.8;
        if c.inside_local(b) && distance_to_boundary(b, &c.lot_poly) > 2.2 {
            crate::props::bin(g, f.to_world(b.x, b.y), mul(pal.steel, 0.5));
            crate::props::litter(g, f.to_world(b.x, b.y), 2.0, 6, c.seed ^ 0xD10 ^ k as u64);
        }
    }
    // The wall's weather, from the rim down.
    let n = outer.len();
    g.lod(Lod::Near, |g| {
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b) = (outer[i], outer[j]);
            let out = ((a + b) * 0.5 - center).normalize_or_zero();
            // Gray rain dirt, not rust, on some panels only (two rust-brown
            // runs on every panel read as a fence of bars round the rim).
            let key = 0xD20 ^ (i as u64) << 4;
            if kit::h01(c, key) < 0.55 {
                let t = 0.15 + 0.7 * kit::h01(c, key ^ 0x3);
                let q = a.lerp(b, t) + out * 0.1;
                let len = 1.0 + 2.5 * kit::h01(c, key ^ 0x9);
                let wd = 0.5 + 1.2 * kit::h01(c, key ^ 0x5);
                g.part(Rust).decal(f.at2(q, h + 0.8 - len * 0.5), f.dir3((b - a).normalize_or_zero()), Vec3::Y, wd, len, f.dir3(out), rgba([0.42, 0.42, 0.41]));
            }
        }
    });
    // The pitch: boxes and touchline (near), goals (mid).
    let along = if ax > ay { Vec2::X } else { Vec2::Y };
    let across = along.perp();
    let (pl, pw) = (r * 0.62 * ax.max(ay) * 0.85, r * 0.62 * ax.min(ay) * 0.8);
    let white = rgba([0.9, 0.9, 0.9]);
    let line = |g: &mut Geometry, a: Vec2, b: Vec2| {
        let d = (b - a).normalize_or_zero();
        g.part(Matte).decal(f.at2((a + b) * 0.5, 0.09), f.dir3(d), f.dir3(d.perp()), a.distance(b), 0.1, Vec3::Y, white);
    };
    g.lod(Lod::Near, |g| {
        let cn = [center - along * pl - across * pw, center + along * pl - across * pw, center + along * pl + across * pw, center - along * pl + across * pw];
        for k in 0..4 {
            line(g, cn[k], cn[(k + 1) % 4]);
        }
        for s in [-1.0f32, 1.0] {
            let e = center + along * pl * s;
            let bd = pl * 0.16;
            let bw = pw * 0.6;
            let a = e - across * bw;
            let b = e - along * s * bd - across * bw;
            let cc = e - along * s * bd + across * bw;
            let d = e + across * bw;
            line(g, a, b);
            line(g, b, cc);
            line(g, cc, d);
        }
    });
    g.lod(Lod::Mid, |g| {
        for s in [-1.0f32, 1.0] {
            let e = center + along * (pl * s);
            for t in [-1.0f32, 1.0] {
                let q = e + across * 3.6 * t;
                g.part(Metal).cylinder(f.to_world(q.x, q.y), 0.06, 0.06, 0.0, 2.4, 6, white);
            }
            let (a, b) = (e - across * 3.6, e + across * 3.6);
            g.part(Metal).beam(f.at(a.x, 2.4, a.y), f.at(b.x, 2.4, b.y), 0.06, white);
        }
    });
}
