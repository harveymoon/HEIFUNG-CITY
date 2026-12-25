//! Parking: surface lots where land is cheap, multi-storey car parks in the
//! middle. The share of bays that hold a car follows the sim's occupancy, so
//! a full lot looks full.

use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Surface, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::rng_for;
use rand::seq::SliceRandom;
use rand::Rng;

use nd_sim::parking_layout::{BAY_D, BAY_W};

/// [taxis] The bays a surface lot on `lot` paints, in world coordinates
/// with each bay's heading (the way a car parked in it faces), in the
/// order the lot draws them: what `parking_lot` lays out, so the renderer
/// can stand vehicles of its own (a taxi yard's cabs) in the painted bays.
pub fn surface_lot_bays_world(lot: &nd_sim::Lot) -> Vec<(Vec2, f32)> {
    // [parking] The sim's own layout: its spaces are these bays.
    nd_sim::parking_layout::surface_bays(lot)
}

/// Paint the bay lines and put cars in a share of the bays.
pub(super) fn fill_bays(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, bays: &[(Vec2, f32)], y: f32, occupancy: f32, (paint, line): (Surface, [f32; 3])) {
    let f = &c.frame;
    for (p, yaw) in bays {
        // Side lines of the bay, along its depth: painted, so one quad each.
        for s in [-1.0f32, 1.0] {
            let (sn, cs) = yaw.sin_cos();
            let off = Vec2::new(-sn, cs) * (BAY_W * 0.5 * s);
            let q = *p + off;
            f.flat(g, paint, q.x, y + 0.012, q.y, BAY_D * 0.9, 0.1, *yaw, line);
        }
    }
    // [r41-civic] A precast wheel stop at the head of each bay and the
    // oil dripped where cars stand (near).
    for (i, (p, yaw)) in bays.iter().enumerate() {
        let head = *p + Vec2::from_angle(*yaw) * (BAY_D * 0.5 - 0.55);
        let (wh, wd) = (f.to_world(head.x, head.y), f.to_world(head.x - yaw.sin(), head.y + yaw.cos()));
        crate::props::wheel_stop(g, wh, y, (wd.y - wh.y).atan2(wd.x - wh.x), c.wear);
        if super::civic_kit::h01(c, 0x0115 ^ i as u64) < 0.25 + 0.4 * c.wear {
            let q = *p + Vec2::from_angle(*yaw) * 0.6;
            g.lod(crate::surface::Lod::Near, |g| f.flat(g, Matte, q.x, y + 0.008, q.y, 0.9, 0.6, *yaw, [0.03, 0.03, 0.035]));
        }
    }
    let n = ((bays.len() as f32) * occupancy.clamp(0.0, 1.0)).round() as usize;
    let mut order: Vec<usize> = (0..bays.len()).collect();
    let mut pick_rng = rng_for(c.seed, 77);
    order.shuffle(&mut pick_rng);
    for &i in order.iter().take(n) {
        let (p, yaw) = bays[i];
        let col = pick(rng, &c.palette.car_colors);
        vehicle(g, f, c.palette, rng, p, y, yaw, Vehicle::Car, col);
    }
}

/// Entrance booth, barrier arm and a lit P sign on the front face.
fn gate(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, front: &Face, y: f32) {
    let f = &c.frame;
    let t = -front.len * 0.3;
    if !c.inside_local(front.at(t - 3.1, -0.7)) || !c.inside_local(front.at(t - 1.3, -2.5)) {
        return;
    }
    front.bx(g, f, Panel, t - 2.2, y + 1.3, -1.6, Vec3::new(1.8, 2.6, 1.8), mul(pick(rng, &c.palette.panel), 0.95));
    front.decal(g, f, Glow, t - 2.2, y + 1.6, -0.68, 1.2, 0.8, mul(c.style.window_color(0), 0.7));
    front.bx(g, f, Matte, t, y + 0.5, -1.0, Vec3::new(0.3, 1.0, 0.3), CHARCOAL);
    front.bx(g, f, Matte, t + 1.9, y + 1.0, -1.0, Vec3::new(4.0, 0.08, 0.08), mul(c.palette.warning_light, 0.4));
    front.bx(g, f, Matte, t + 1.9, y + 1.0, -1.0, Vec3::new(4.0, 0.06, 0.12), c.palette.chalk);
    // P sign
    front.bx(g, f, Matte, front.len * 0.35, y + 3.2, -0.6, Vec3::new(0.15, 3.6, 0.15), c.palette.steel);
    front.bx(g, f, Glow, front.len * 0.35, y + 4.6, -0.6, Vec3::new(1.2, 1.2, 0.1), c.palette.parking_sign);
    front.decal(g, f, Matte, front.len * 0.35, y + 4.6, -0.54, 0.5, 0.8, c.palette.chalk);
    // [r41-civic] The pay station by the barrier and the ticket post the
    // arm hangs from, the arm's red and white bands (near).
    let ps = front.at(t - 3.6, -2.2);
    if c.inside_local(ps) && distance_to_boundary(ps, &c.lot_poly) > 0.6 {
        let w = f.to_world(ps.x, ps.y);
        let o = f.dir3(front.out);
        let yaw = o.z.atan2(o.x);
        crate::props::pay_station(g, w, yaw, mul(c.palette.steel, 0.9));
    }
    g.lod(crate::surface::Lod::Near, |g| {
        for k in 0..4 {
            front.bx(g, f, Matte, t + 0.5 + k as f32 * 1.0, y + 1.0, -1.0 + 0.065, Vec3::new(0.45, 0.07, 0.01), [0.6, 0.06, 0.05]);
        }
        front.bx(g, f, Metal, t - 0.5, y + 0.6, -1.0, Vec3::new(0.35, 1.2, 0.3), mul(c.palette.steel, 0.8));
    });
}

/// [r41-civic] Two accessible bays nearest the gate painted blue with the
/// white wheelchair sign (near): every public lot has them by the way in.
fn accessible_bays(g: &mut Geometry, c: &Ctx, bays: &[(Vec2, f32)], y: f32, front: &Face) {
    let f = &c.frame;
    let gate = front.at(-front.len * 0.3, -3.0);
    let mut near: Vec<&(Vec2, f32)> = bays.iter().collect();
    near.sort_by(|a, b| a.0.distance(gate).total_cmp(&b.0.distance(gate)));
    g.lod(crate::surface::Lod::Near, |g| {
        for (p, yaw) in near.into_iter().take(2) {
            f.flat(g, Matte, p.x, y + 0.009, p.y, BAY_D * 0.85, BAY_W * 0.85, *yaw, [0.05, 0.16, 0.5]);
            let q = *p + Vec2::from_angle(*yaw) * 0.4;
            f.flat(g, Matte, q.x, y + 0.0105, q.y, 0.9, 0.9, *yaw, [0.75, 0.75, 0.75]);
            f.flat(g, Matte, q.x, y + 0.012, q.y, 0.55, 0.55, *yaw + 0.785, [0.05, 0.16, 0.5]);
        }
    });
}

/// Surface lot: asphalt, painted bays, a booth, a barrier, lamps and a fence.
pub fn parking_lot(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pal = c.palette;
    let occupancy = c.parking.unwrap_or(0.3);
    let yard = yard(g, c, 0.4, Asphalt, mul(pal.asphalt, 1.2 + 0.4 * c.wear));
    let front = c.front_face(&yard);
    // [parking] The bays the sim counts as the lot's spaces
    // (`nd_sim::parking_layout`), so the cars drawn are the cars parked.
    let b = nd_sim::parking_layout::bays_local(&c.lot_poly);
    fill_bays(g, c, rng, &b, 0.045, occupancy, (Paint, mul(pal.lane_marker, 0.6)));
    accessible_bays(g, c, &b, 0.045, &front);
    gate(g, c, rng, &front, 0.0);
    // [r41-civic] A curb round the lot's edge (mid) and its tired asphalt:
    // patched squares a shade off the rest (near).
    for face in c.faces(&yard) {
        if !face.is_front {
            g.lod(crate::surface::Lod::Mid, |g| face.bx(g, &c.frame, Concrete, 0.0, 0.1, -0.12, Vec3::new(face.len - 0.3, 0.14, 0.22), mul(pal.concrete(0), 1.0 - 0.3 * c.wear)));
        }
    }
    let (lo, hi) = bounds(&yard);
    g.lod(crate::surface::Lod::Near, |g| {
        for k in 0..(3.0 + 8.0 * c.wear) as u64 {
            let p = Vec2::new(lo.x + (hi.x - lo.x) * super::civic_kit::h01(c, 0x9A7 ^ k << 4), lo.y + (hi.y - lo.y) * super::civic_kit::h01(c, 0x9A8 ^ k << 4));
            if nd_sim::zoning::point_in_polygon(p, &yard) && distance_to_boundary(p, &yard) > 1.5 {
                let s = 1.2 + 2.0 * super::civic_kit::h01(c, 0x9A9 ^ k << 4);
                c.frame.flat(g, Asphalt, p.x, 0.04 + 0.0004 * (k % 4) as f32, p.y, s, s * 0.7, 0.0, mul(pal.asphalt, 0.85 + 0.4 * super::civic_kit::h01(c, 0x9AA ^ k << 4)));
            }
        }
    });
    for (i, face) in c.faces(&yard).iter().enumerate() {
        if face.is_front {
            continue;
        }
        fence(g, c, face.a, face.b, 1.8, false);
        if i % 2 == 0 && face.len > 10.0 {
            lamp_post_in(g, c, face.at(0.0, -1.2), 7.0, pal.street_lamp);
        }
    }
    lamp_post_in(g, c, front.at(front.len * 0.1, -1.4), 7.0, pal.street_lamp);
    if c.wear > 0.4 {
        weeds(g, c, rng, &yard, 6);
    }
}

/// Multi-storey car park: open concrete decks with parapets, a ramp, a
/// stair core, cars along the open edges and on the roof.
pub fn car_park(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let occupancy = c.parking.unwrap_or(0.3);
    let floors = (c.floors as i32).clamp(2, 6);
    let fh = 3.0;
    let poly = &c.poly;
    let concrete = mul(pick(rng, &pal.concrete), 1.0 - 0.25 * c.wear);
    let front = c.front_face(poly);
    // [r25-flags] (PT30-5) The decks are laid out as a surface lot is
    // (`nd_sim::parking_layout`): rows both sides of each aisle across the
    // whole deck, whatever its shape, less the bays the stair core stands
    // in. (`bays` here began at the outline's bounding box and kept whole
    // modules: 36 bays on a 1,670 m2 deck.)
    let core_rect = fit_inside(c, &rect(c.fw * 0.35, -c.fd * 0.2, 2.5, 3.0));
    let (clo, chi) = bounds(&core_rect);
    let reach = BAY_D * 0.5 + 0.3;
    let clear = |p: Vec2| p.x < clo.x - reach || p.x > chi.x + reach || p.y < clo.y - reach || p.y > chi.y + reach;
    let deck_bays: Vec<(Vec2, f32)> = nd_sim::parking_layout::bays_in(poly, 1.8).into_iter().filter(|(p, _)| clear(*p)).collect();
    for k in 0..=floors {
        let y = k as f32 * fh;
        // Deck slab and parapet; the ground floor has no slab of its own.
        if k > 0 {
            extrude(g, f, Concrete, poly, y - 0.4, y, concrete);
        }
        if k < floors {
            parapet(g, c, poly, y, 1.1, 0.25, Concrete, mul(concrete, 1.05));
            pilotis(g, c, &offset_poly(poly, 0.6), y, y + fh, 7.5, 0.5, Concrete, mul(concrete, 0.95));
            // Cars visible along the open edges of each deck.
            let edge_bays: Vec<(Vec2, f32)> = deck_bays.iter().copied().filter(|(p, _)| !nd_sim::zoning::point_in_polygon(*p, &offset_poly(poly, 7.0))).collect();
            fill_bays(g, c, rng, &edge_bays, y + 0.01, occupancy * 0.9, (Paint, mul(pal.lane_marker, 0.5)));
        } else {
            // Roof deck: full bay layout, lamps and the lift head.
            fill_bays(g, c, rng, &deck_bays, y + 0.01, occupancy, (Paint, mul(pal.lane_marker, 0.6)));
            parapet(g, c, poly, y, 1.1, 0.25, Concrete, mul(concrete, 1.05));
            for face in c.faces(poly) {
                if face.len > 12.0 {
                    let p = face.at(0.0, -1.0);
                    let w = f.to_world(p.x, p.y);
                    g.part(Matte).cylinder(w, 0.1, 0.08, y, y + 5.0, 8, rgba(CHARCOAL));
                    g.part(Glow).boxed(Vec3::new(w.x, y + 4.9, w.y), Vec3::new(0.5, 0.15, 0.5), 0.0, rgba(pal.street_lamp));
                }
            }
        }
    }
    let top = floors as f32 * fh;
    // Ramp: a sloped slab along the back face, one storey per run.
    let back = c.faces(poly).into_iter().filter(|x| !x.is_front).max_by(|a, b| a.len.total_cmp(&b.len));
    if let Some(back) = back {
        // Shorten the run until the 5 m wide slab is on the lot (a wedge
        // narrows behind its back face).
        let mut run = back.len * 0.4;
        while run > 4.0 && ![-run, run].iter().all(|t| c.inside_local(back.at(*t, -1.0)) && c.inside_local(back.at(*t, -6.0))) {
            run -= 1.0;
        }
        for k in 0..floors.min(if run > 4.0 { floors } else { 0 }) {
            let y0 = k as f32 * fh;
            let a = f.at2(back.at(-run, -3.5), y0 + 0.2);
            let b = f.at2(back.at(run, -3.5), y0 + fh + 0.2);
            let (a, b) = if k % 2 == 0 { (a, b) } else { (Vec3::new(b.x, a.y, b.z), Vec3::new(a.x, b.y, a.z)) };
            g.part(Concrete).slab(a, b, 5.0, 0.4, rgba(mul(concrete, 0.9)));
        }
    }
    // Stair and lift core, P sign, barrier at the entrance.
    let core = fit_inside(c, &rect(c.fw * 0.35, -c.fd * 0.2, 2.5, 3.0));
    extrude(g, f, Concrete, &core, 0.0, top + 3.0, mul(concrete, 0.85));
    // [r41-civic] The core in cast panels with their joints, a coping on
    // its top (mid).
    for (i, face) in c.faces(&core).iter().enumerate() {
        super::civic_kit::wall_finish(g, c, face, 0.0, top + 2.1, fh, super::civic_kit::Wall::new(Concrete, mul(concrete, 0.85)), 0xCAB ^ (i as u64) << 4);
    }
    g.lod(crate::surface::Lod::Mid, |g| extrude(g, f, Concrete, &offset_poly(&core, -0.08), top + 3.0, top + 3.12, mix(mul(concrete, 0.95), SILL_STONE, 0.4)));
    // [r41-civic] The core's head over the roof deck as built: the lift's
    // motor room standing over one end, slit windows on the stair set deep
    // in the concrete, the roof door on the face toward the deck under a
    // canopy and a lit EXIT sign (a lit band 0.2 m inside the concrete
    // stood there before, never seen).
    let core_wall = super::civic_kit::Wall::new(Concrete, mul(concrete, 0.85));
    let (klo, khi) = bounds(&core);
    // Fitted to the core, not only the lot: a core too small for a 1.2 m
    // deep room gets none (it would overhang the core and float over the
    // deck).
    let motor = rect(klo.x + (khi.x - klo.x) * 0.3, (klo.y + khi.y) * 0.5, ((khi.x - klo.x) * 0.3).min(1.2), (khi.y - klo.y) * 0.5 - 0.3);
    let on_core = offset_poly(&core, -0.01);
    let motor_fits = (khi.y - klo.y) * 0.5 - 0.3 >= 0.6 && motor.iter().all(|p| nd_sim::zoning::point_in_polygon(*p, &on_core));
    let motor = if motor_fits { fit_inside(c, &motor) } else { Vec::new() };
    if motor.len() >= 3 {
        extrude(g, f, Concrete, &motor, top + 3.0, top + 4.4, mul(concrete, 0.8));
        g.lod(crate::surface::Lod::Mid, |g| extrude(g, f, Concrete, &offset_poly(&motor, -0.06), top + 4.4, top + 4.5, mix(mul(concrete, 0.95), SILL_STONE, 0.4)));
    }
    let mid_deck = interior_anchor(poly);
    let door_face = c.faces(&core).into_iter().filter(|fc| fc.len > 1.5).max_by(|a, b| a.out.dot((mid_deck - a.mid()).normalize_or_zero()).total_cmp(&b.out.dot((mid_deck - b.mid()).normalize_or_zero())));
    for fc in c.faces(&core).into_iter().filter(|fc| fc.len > 1.5) {
        let is_door = door_face.as_ref().is_some_and(|d| d.mid().distance(fc.mid()) < 0.01);
        let t = if is_door { fc.len * 0.25 } else { 0.0 };
        fc.glaze(g, c, t, top + 1.7, crate::depth::PANE, 0.45, 1.3, Pane::Dark);
        super::civic_kit::deep_opening(g, c, &fc, t, top + 1.7, 0.45, 1.3, 0.1, mul(concrete, 0.8), core_wall, true);
    }
    if let Some(d) = door_face {
        let t = -d.len * 0.2;
        d.decal(g, f, Metal, t, top + 1.05, 0.03, 1.0, 2.1, mul(pal.steel, 0.55));
        d.bx(g, f, Concrete, t, top + 2.3, 0.45, Vec3::new(1.6, 0.14, 0.9), mul(concrete, 0.95));
        d.decal(g, f, Glow, t, top + 2.62, 0.03, 0.5, 0.18, [0.2, 1.6, 0.4]);
    }
    gate(g, c, rng, &front, 0.0);
    // [r41-civic] PUBLIC PARKING in lit letters on a dark board (a blank
    // lit panel before), and each deck's level in lit letters by the
    // stair end (they were warm squares).
    let sw = (front.len * 0.5).min(10.0);
    front.decal(g, f, Matte, 0.0, fh * 0.5 + 0.4, 0.05, sw, 0.8, mul(pal.parking_sign, 0.06));
    super::civic_kit::lettering(g, c, &front, 0.0, fh * 0.5 + 0.4, 0.071, sw - 0.4, 0.55, "PUBLIC PARKING", pal.parking_sign, true);
    for k in 1..floors {
        front.decal(g, f, Matte, -front.len * 0.4, k as f32 * fh + 0.6, 0.05, 1.3, 0.6, DARK);
        super::civic_kit::lettering(g, c, &front, -front.len * 0.4, k as f32 * fh + 0.6, 0.071, 1.2, 0.45, &format!("P{}", k + 1), mul(pal.window_warm, 0.8), true);
    }
    grime(g, c, rng, &front, 0.0, top, 2.0);
    // [r41-civic] The decks' grain: a steel guard rail on the parapets (mid),
    // the joints of the precast spandrels and the rust run down from them
    // (near), the lights under every deck (glow), the sprinkler main along
    // the soffits and the oil on the decks (near), the height bar over the
    // way in and the stair core's door and lit landings.
    let steel = mul(pal.steel, 0.7);
    for (i, face) in c.faces(poly).into_iter().enumerate() {
        if face.len < 4.0 {
            continue;
        }
        let along = f.dir3(face.tangent).normalize_or_zero();
        for k in 0..floors {
            let y = k as f32 * fh;
            g.lod(crate::surface::Lod::Mid, |g| {
                face.bx(g, f, Metal, 0.0, y + 1.1 + 0.18, -0.12, Vec3::new(face.len - 0.4, 0.07, 0.07), steel);
            });
            g.lod(crate::surface::Lod::Near, |g| {
                let n = (face.len / 3.0).floor().max(1.0) as i32;
                for j in 1..n {
                    let t = -face.len * 0.5 + j as f32 * face.len / n as f32;
                    face.decal(g, f, Matte, t, y + 0.55, 0.004, 0.03, 1.06, mul(concrete, 0.55));
                    face.bx(g, f, Metal, t, y + 1.1 + 0.09, -0.12, Vec3::new(0.06, 0.18, 0.06), steel);
                    if super::civic_kit::h01(c, 0xCA9 ^ (i as u64) << 8 ^ (k as u64) << 16 ^ j as u64) < 0.2 + 0.5 * c.wear {
                        face.decal(g, f, Rust, t + 0.12, y + 0.8, 0.003, 0.18, 0.5, mul(pal.rust_stain, 0.6));
                    }
                }
                if k > 0 {
                    face.bx(g, f, Metal, 0.0, y - 0.55, -1.6, Vec3::new(face.len - 2.0, 0.1, 0.1), [0.55, 0.12, 0.1]);
                }
            });
            if k > 0 {
                // Strip lights under the deck above: one every 7.5 m, 2 m in.
                let n = (face.len / 7.5).floor().max(1.0) as i32;
                for j in 0..n {
                    let p = face.at(-face.len * 0.5 + (j as f32 + 0.5) * face.len / n as f32, -2.0);
                    g.part(Glow).decal(f.at2(p, y - 0.41), along, f.dir3(face.out), 1.2, 0.12, -Vec3::Y, rgba(mul(pal.window_cold, 0.7)));
                }
            }
        }
    }
    for k in 0..=floors {
        let deck = offset_poly(poly, 1.0);
        super::civic_kit::oil_stains(g, c, &deck, if k == 0 { 0.04 } else { k as f32 * fh - 0.003 }, 8, 0xCAA ^ (k as u64) << 8);
    }
    // Height bar over the way in: yellow and black, on two posts (mid).
    let t = -front.len * 0.3;
    if c.inside_local(front.at(t - 2.2, -1.6)) && c.inside_local(front.at(t + 2.2, -1.6)) {
        g.lod(crate::surface::Lod::Mid, |g| {
            for s in [-1.0f32, 1.0] {
                front.bx(g, f, Metal, t + s * 2.0, 1.25, -1.6, Vec3::new(0.12, 2.5, 0.12), steel);
            }
            for k in 0..8 {
                let col = if k % 2 == 0 { [0.85, 0.66, 0.08] } else { [0.04, 0.04, 0.04] };
                front.bx(g, f, Metal, t - 1.75 + k as f32 * 0.5, 2.35, -1.6, Vec3::new(0.5, 0.2, 0.12), col);
            }
        });
        g.lod(crate::surface::Lod::Mid, |g| front.bx(g, f, Matte, t, 2.62, -1.6, Vec3::new(1.6, 0.3, 0.12), [0.78, 0.78, 0.76]));
        super::civic_kit::lettering(g, c, &front, t, 2.62, -1.535, 1.4, 0.2, "MAX 2.1 M", [0.04, 0.04, 0.05], false);
    }
    let cf = c.front_face(&core);
    if cf.len > 1.5 {
        cf.decal(g, f, Matte, -0.8, 1.05, 0.03, 1.0, 2.1, mul(pal.steel, 0.5));
        for k in 0..floors {
            let y = k as f32 * fh + fh * 0.5;
            // Plain glow, not a window light: a car park's card counts no
            // floors (`storeys_tests`). [r41-civic] Set deep in the core's
            // concrete under a precast head.
            cf.decal(g, f, Glow, 0.8, y, crate::depth::PANE, 0.5, 1.2, mul(pal.window_cold, 0.55));
            super::civic_kit::deep_opening(g, c, &cf, 0.8, y, 0.5, 1.2, 0.1, mul(concrete, 0.8), super::civic_kit::Wall::new(Concrete, mul(concrete, 0.85)), false);
        }
        g.lod(crate::surface::Lod::Near, |g| {
            let w = f.to_world(cf.at(1.1, 0.4).x, cf.at(1.1, 0.4).y);
            let o = f.dir3(cf.out);
            crate::props::pay_station(g, w, o.z.atan2(o.x), mul(pal.steel, 0.9));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [K30] A long thin wedge lying across the frame (a car park on a
    /// slanting street) still gets its bays, in rows along its length.
    #[test]
    fn a_slanting_wedge_gets_bays_along_it() {
        let (d, n) = (Vec2::from_angle(0.6), Vec2::from_angle(0.6).perp());
        let poly = vec![Vec2::ZERO, d * 80.0 + n * 4.0, d * 80.0 + n * 20.0, n * 18.0];
        // [r25-flags] The decks' layout is the sim's now (`bays_in`).
        let along = nd_sim::parking_layout::bays_in(&poly, 1.8);
        assert!(along.len() >= 20, "{} bays", along.len());
        for (p, yaw) in &along {
            assert!(nd_sim::zoning::point_in_polygon(*p, &poly));
            // [r31-faraway] (r25-flags review: the test lost its point)
            // The rows run along the wedge: every car faces square to it.
            let heading = Vec2::from_angle(*yaw);
            assert!(heading.dot(d).abs() < 0.05, "a bay at {p} faces {yaw:.2} rad, not square to the wedge");
        }
    }
}

/// [bike-parking] A public bike park: paving, rows of rack rails laid out
/// where the sim counts its places (`nd_sim::bike_parking::BikeRack::slot`,
/// a block of rows centered on the plot), lamps, and over a covered one a
/// shelter roof on posts. The bikes are the city's to draw (live, at the
/// places the sim fills).
pub fn bike_park(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, covered: bool) {
    use nd_sim::bike_parking::{BikeParkSize, BikeRack, RackKind, ROW, SLOT};
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.3, Paving, mul(pal.asphalt, 1.7 + 0.3 * c.wear));
    let size = if covered { BikeParkSize::Large } else { BikeParkSize::Small };
    // The same block the sim lays out (`World::refresh_bike_racks`).
    let (row, cap, fits) = nd_sim::bike_parking::park_block(size, &c.lot_poly, Vec2::ZERO, Vec2::X, f.width, f.depth);
    let front = c.front_face(&yard);
    lamp_post_in(g, c, front.at(front.len * 0.08, -1.0), 5.0, pal.street_lamp);
    lamp_post_in(g, c, front.at(front.len * 0.92, -1.0), 5.0, pal.street_lamp);
    // [r41-civic] A BIKE PARKING sign on a post by the way in (mid), a
    // repair stand with its pump and a bin (near), worn slabs (near).
    let sp = front.at(-front.len * 0.3, -0.7);
    if c.inside_local(sp) && distance_to_boundary(sp, &c.lot_poly) > 0.3 {
        let plate = Face::new(sp + front.tangent * 0.6, sp - front.tangent * 0.6, front.out);
        g.lod(crate::surface::Lod::Mid, |g| {
            f.bx(g, Metal, sp.x, 1.2, sp.y, Vec3::new(0.08, 2.4, 0.08), mul(pal.steel, 0.7));
            plate.bx(g, f, Matte, 0.0, 2.2, -0.0, Vec3::new(1.2, 0.4, 0.04), [0.08, 0.32, 0.18]);
        });
        super::civic_kit::lettering(g, c, &plate, 0.0, 2.2, 0.025, 1.1, 0.22, "BIKE PARKING", [0.8, 0.8, 0.78], false);
    }
    let rp = front.at(front.len * 0.3, -1.2);
    if c.inside_local(rp) && distance_to_boundary(rp, &c.lot_poly) > 0.6 {
        let w = f.to_world(rp.x, rp.y);
        g.lod(crate::surface::Lod::Near, |g| {
            g.part(Metal).cylinder(w, 0.06, 0.06, 0.0, 1.45, 8, rgba([0.1, 0.4, 0.22]));
            g.part(Metal).boxed(Vec3::new(w.x, 1.45, w.y), Vec3::new(0.5, 0.06, 0.06), f.yaw(), rgba(mul(pal.steel, 0.8)));
            g.part(Metal).cylinder(w + Vec2::new(0.45, 0.0), 0.05, 0.05, 0.0, 0.9, 6, rgba([0.1, 0.4, 0.22]));
        });
        crate::props::bin(g, w + Vec2::new(-0.9, 0.0), mul(pal.steel, 0.5));
    }
    let (ylo, yhi) = bounds(&yard);
    g.lod(crate::surface::Lod::Near, |g| {
        for k in 0..(3.0 + 6.0 * c.wear) as u64 {
            let q = Vec2::new(ylo.x + (yhi.x - ylo.x) * super::civic_kit::h01(c, 0xB1C ^ k << 4), ylo.y + (yhi.y - ylo.y) * super::civic_kit::h01(c, 0xB1D ^ k << 4));
            if nd_sim::zoning::point_in_polygon(q, &yard) && distance_to_boundary(q, &yard) > 0.6 {
                f.flat(g, Paving, q.x, 0.035 + 0.0004 * (k % 4) as f32, q.y, 0.6, 0.6, 0.0, mul(pal.asphalt, 1.5 + 0.6 * super::civic_kit::h01(c, 0xB1E ^ k << 4)));
            }
        }
    });
    if !fits {
        // An odd plot the block does not fit: paving and lamps only.
        return;
    }
    let rack = BikeRack { kind: RackKind::Park(size), pos: Vec2::ZERO, along: Vec2::X, capacity: cap, used: 0, building: None, row };
    let n_rows = rack.rows();
    let rail = mul(c.palette.steel, 0.75);
    let len = row.min(cap) as f32 * SLOT;
    g.lod(crate::surface::Lod::Mid, |g| {
        for r in 0..n_rows {
            let p = rack.slot(r * row);
            let q = rack.slot((r * row + row - 1).min(cap - 1));
            let m = (p + q) * 0.5;
            let ends = [m - Vec2::X * (len * 0.5 + 0.3), m + Vec2::X * (len * 0.5 + 0.3)];
            if !ends.iter().all(|e| c.inside_local(*e) && distance_to_boundary(*e, &c.lot_poly) > 0.3) {
                continue;
            }
            // A low rail and a hoop every second place.
            f.bx(g, Matte, m.x, 0.42, m.y, Vec3::new(len, 0.05, 0.05), rail);
            f.bx(g, Matte, m.x, 0.21, m.y, Vec3::new(len, 0.04, 0.04), rail);
        }
    });
    // [r41-civic] Its bikes. In the city the renderer stands the bikes the
    // sim parks here (`Geometry::live_parked`); the building viewer and
    // the previews, which have none, get a day's worth from the seed. A
    // long-abandoned one (rusted, flat tires) stays at the end of a row
    // either way: the sim does not count it.
    const FRAMES: [[f32; 3]; 6] = [[0.08, 0.08, 0.09], [0.55, 0.08, 0.07], [0.1, 0.22, 0.45], [0.7, 0.7, 0.68], [0.12, 0.3, 0.16], [0.6, 0.45, 0.1]];
    let out = f.dir3(Vec2::Y);
    let across = Vec2::new(out.x, out.z);
    if !g.live_parked {
        // At most 36 bikes (a bike is ~250 triangles): a big park's racks
        // filled to the day's share ran to 200 bikes and 50,000 triangles
        // in the viewer, over the detail allowance; 36 read as a busy park.
        let fill = 0.45 + 0.35 * super::civic_kit::h01(c, 0xB1F);
        let mut placed = 0;
        for i in 0..cap {
            if super::civic_kit::h01(c, 0xB20 ^ (i as u64) << 4) > fill || placed >= 36 {
                continue;
            }
            let p = rack.slot(i);
            if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 0.4 {
                continue;
            }
            let w = f.to_world(p.x, p.y);
            let skew = (super::civic_kit::h01(c, 0xB21 ^ (i as u64) << 4) - 0.5) * 0.25;
            let dir = Vec2::from_angle(across.to_angle() + skew);
            let col = FRAMES[(nd_sim::hash::mix(c.seed, i as u64) % 6) as usize];
            crate::props::bicycle(g, crate::props::Pose::along(Vec3::new(w.x, 0.0, w.y), dir), crate::props::Bike::plain(col));
            placed += 1;
        }
    }
    let end = rack.slot((row.min(cap)).saturating_sub(1)) + Vec2::X * (SLOT + 0.2);
    if c.inside_local(end) && distance_to_boundary(end, &c.lot_poly) > 0.6 {
        let w = f.to_world(end.x, end.y);
        let rust = mix(mul(c.palette.rust, 0.8), [0.2, 0.15, 0.12], 0.3);
        let tilt = glam::Mat3::from_rotation_y(-(across.to_angle() - std::f32::consts::FRAC_PI_2)) * glam::Mat3::from_rotation_z(0.16);
        let mut b = Geometry::default();
        crate::props::bicycle_local(&mut b, crate::props::Bike::plain(rust));
        g.lod(crate::surface::Lod::Near, |g| crate::props::Pose { at: Vec3::new(w.x, 0.0, w.y), rot: tilt }.place(g, &b));
    }
    let w = len + 1.0;
    let d = n_rows as f32 * ROW + 0.6;
    let roof_in = [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].iter().all(|(u, v)| {
        let e = Vec2::new(u * (w + 0.6), v * (d + 0.6));
        c.inside_local(e) && distance_to_boundary(e, &c.lot_poly) > 0.2
    });
    if covered && roof_in {
        // Posts down the aisles and a light roof over the block.
        let roof = mul(pick(rng, &pal.concrete), 0.9);
        let h = 2.7;
        for (u, v) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.0, -0.5), (0.0, 0.5)] {
            f.bx(g, Matte, u * w, h * 0.5, v * d, Vec3::new(0.14, h, 0.14), rail);
        }
        f.bx(g, Metal, 0.0, h + 0.06, 0.0, Vec3::new(w + 0.6, 0.12, d + 0.6), roof);
        // A green fascia so it reads as the city's.
        f.bx(g, Matte, 0.0, h - 0.12, -d * 0.5 - 0.3, Vec3::new(w + 0.6, 0.3, 0.06), [0.15, 0.55, 0.32]);
    }
}
