//! Civic buildings: bunker-like precincts, brutalist ministries, libraries,
//! courthouses and monuments.

use super::civic_kit as kit;
use super::parts::*;
use super::{Ctx, Face};
use crate::mesh::MeshData;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::seq::IndexedRandom;
use rand::Rng;

pub fn precinct(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let floors = 2;
    let h = floors as f32 * fh;
    let poly = &c.poly;
    let concrete = mul(pick(rng, &pal.concrete), 0.8);
    extrude(g, f, Concrete, poly, 0.0, h, concrete);
    cornice(g, c, poly, h - 0.4, 0.8, 0.5, Concrete, mul(concrete, 1.1));
    parapet(g, c, poly, h, 1.2, 0.4, Concrete, concrete);
    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 0.6;
    spec.h = 1.1;
    spec.spacing = 2.2;
    spec.sill = fh * 0.5;
    spec.boarded = 0.0;
    spec.ac = 0.1;
    spec.frame = CHARCOAL;
    let front = c.front_face(poly);
    let wall = kit::Wall::new(Concrete, concrete);
    for (i, face) in c.faces(poly).into_iter().enumerate() {
        if face.len > 3.0 {
            // [r41-civic] Windows deep in the wall, its cast panels;
            // mullions, streaks, pipes, cabinets, dirt.
            kit::deep_windows(g, c, rng, &face, 0.0, floors, fh, &spec, wall, 0x93C ^ (i as u64) << 4);
            grime(g, c, rng, &face, 0.0, h, 1.0);
            kit::wall_finish(g, c, &face, 0.0, h - 0.4, fh, wall, 0x93C ^ (i as u64) << 4);
            if !face.is_front {
                kit::wall_services(g, c, &face, h, spec.sill - 0.15, wall, 0x93C ^ (i as u64) << 4);
            }
        }
    }
    // Sally port, barriers, blue lamps and a cold sign.
    roller_door(g, c, &front, front.len * 0.3, 3.6, 3.4, mul(pal.steel, 0.55));
    entrance(g, c, rng, &front, -front.len * 0.2, 2.0, 2.8);
    kit::door_fittings(g, c, &front, -front.len * 0.2, 2.0, 2.8, 0x93D);
    front.bx(g, f, Glow, -front.len * 0.2 - 1.6, 3.4, 0.3, Vec3::new(0.3, 0.3, 0.3), pal.police_light);
    front.bx(g, f, Glow, -front.len * 0.2 + 1.6, 3.4, 0.3, Vec3::new(0.3, 0.3, 0.3), pal.police_light);
    for k in 0..((front.len / 4.0) as i32).max(1) {
        let t = -front.len * 0.45 + k as f32 * 4.0 + 1.5;
        barrier(g, c, &front, t, 3.5, 3.0);
    }
    front.bx(g, f, Matte, 0.0, h + 0.4, 0.2, Vec3::new((front.len * 0.5).min(10.0), 1.0, 0.15), DARK);
    // [r41-civic] The precinct's number in cold lit letters (a lit strip).
    let n = 1 + (kit::h01(c, 0x93E) * 40.0) as u32;
    kit::lettering(g, c, &front, 0.0, h + 0.4, 0.297, (front.len * 0.45).min(9.0), 0.6, &format!("PRECINCT {n}"), mul([0.5, 0.9, 2.2], 0.7), true);
    // [r41-civic] The stair core on the roof deck (it stood on the
    // parapet's top, 1.2 m over the roof), drawn first: the plant and the
    // mast keep clear of it and of the way to its door.
    let keep = kit::roof_core(g, c, poly, h, kit::Wall::new(Concrete, concrete), 0x940);
    kit::roof_plant_around(g, c, poly, h, keep, 0x93F);
    // Mast, cameras, floodlights, yard with vans behind a barbed fence.
    let mp = poly_center(poly) + Vec2::new(c.fw * 0.25, 0.0);
    let mp = keep.map_or(mp, |k| k.clear(mp, 0.8));
    if nd_sim::zoning::point_in_polygon(mp, &offset_poly(poly, 0.6)) {
        antenna_mast(g, c, mp, h, 14.0);
    }
    for p in &c.poly {
        let inset = toward(*p, poly_center(poly), 0.6);
        f.bx(g, Matte, inset.x, h + 1.0, inset.y, Vec3::new(0.08, 0.6, 0.08), CHARCOAL);
        f.bx(g, Matte, inset.x, h + 1.3, inset.y, Vec3::new(0.25, 0.15, 0.4), DARK);
    }
    let yard = offset_poly(&c.lot_poly, 0.4);
    fence_lot(g, c, &yard, 2.6, true);
    for k in 0..3 {
        let p = Vec2::new(-c.fw * 0.35 + k as f32 * 3.0, c.fd * 0.5 + 3.0);
        if vehicle_fits(c, p, std::f32::consts::FRAC_PI_2, Vehicle::Van) && !nd_sim::zoning::point_in_polygon(p, poly) {
            vehicle(g, f, pal, rng, p, 0.0, std::f32::consts::FRAC_PI_2, Vehicle::Van, [0.08, 0.1, 0.16]);
        }
    }
    floodlight(g, c, front.at(front.len * 0.45, -1.5), 8.0);
    floodlight(g, c, front.at(-front.len * 0.45, -1.5), 8.0);
}

pub fn ministry(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    super::residential::brutalist_block(g, c, rng, true, false);
    let f = &c.frame;
    let pal = c.palette;
    let front = c.front_face(&c.poly);
    // Flagpoles, an inscription band and a forecourt. [r41-civic] Real
    // flagpoles with their flags (bare 12 m poles before) and the
    // ministry's name in lit letters (a lit strip).
    let reach = c.reach_out(&front);
    // [r41-civic] A heavy concrete porte-cochere over the way in, on two
    // blank piers: the ministry's front from down the avenue (a flat
    // brutalist slab before), lit underneath. It reaches as far out as
    // the civic setback lets it, 0.8 m short of the lot line (it was drawn
    // only past 4.6 m, which no civic lot has: never drawn); the flags
    // stand beside it then.
    let reach_pc = (reach - 0.8).min(2.0);
    let wpc = (front.len * 0.45).clamp(8.0, 15.0);
    let porch = reach_pc >= 1.6 && front.len > 14.0;
    let (flag_t, flag_d) = if porch { (wpc * 0.5 + 1.2 + 2.4, (reach * 0.6).min(1.8)) } else { (0.0, (reach * 0.6).min(3.0)) };
    let gap = if porch { 2.4 } else { 3.0 };
    for k in 0..3 {
        let p = front.at(flag_t + (k as f32 - 1.0) * gap, flag_d);
        if c.inside_local(p) {
            f.bx(g, Glow, p.x, 0.3, p.y, Vec3::new(0.4, 0.1, 0.4), mul(pal.lamp, 0.8));
        }
    }
    kit::flags(g, c, &front, flag_t, flag_d, 3, gap, 12.0);
    const DEPTS: [&str; 6] = ["MINISTRY OF ORDER", "MINISTRY OF LABOR", "MINISTRY OF HOUSING", "MINISTRY OF TRANSPORT", "MINISTRY OF PLENTY", "MINISTRY OF RECORDS"];
    let dept = DEPTS[(kit::h01(c, 0x3A1) * DEPTS.len() as f32) as usize % DEPTS.len()];
    kit::lettering(g, c, &front, 0.0, c.fh() * 1.6 + 1.0, 0.3, (front.len * 0.6).min(16.0), 0.5, dept, mul([1.2, 1.2, 1.15], 0.6), true);
    if reach > 2.0 {
        g.lod(Lod::Near, |g| bollards(g, c, &front, ((front.len / 2.5) as i32).clamp(4, 10), (reach - 0.6).min(4.2)));
    }
    if porch {
        let concrete = mul(pal.concrete(0), 0.95);
        // The piers stand into the plinth's steps; the slab runs out from
        // the wall's line under the first floor; the street number in metal
        // figures on its edge.
        for s in [-1.0f32, 1.0] {
            front.bx(g, f, Concrete, s * (wpc * 0.5 - 0.6), 2.4, reach_pc - 0.5, Vec3::new(1.0, 4.8, 0.9), concrete);
        }
        front.bx(g, f, Concrete, 0.0, 5.25, reach_pc * 0.5 + 0.05, Vec3::new(wpc, 0.9, reach_pc + 0.1), mul(concrete, 0.9));
        front.bx(g, f, Glow, 0.0, 4.77, reach_pc * 0.5, Vec3::new(wpc * 0.7, 0.05, 0.3), mul(pal.lamp, 0.7));
        let wall = kit::Wall::new(Concrete, mul(concrete, 0.9));
        let edge = Face::new(front.at(-wpc * 0.5, reach_pc + 0.1), front.at(wpc * 0.5, reach_pc + 0.1), front.out);
        kit::coping_streaks(g, c, &edge, 5.7, 0.25, wall, 0x3A2);
        // [r41-civic] The street number on the slab's edge (the name is
        // already lit on the band above; twice was once too many).
        let number = format!("{}", 10 + 2 * (kit::h01(c, 0x3A3) * 140.0) as u32);
        // 0.75 m figures, as big as the 0.9 m edge holds (0.55 m did not
        // read from across the street).
        kit::lettering(g, c, &edge, 0.0, 5.25, 0.02, number.len() as f32 * 0.68, 0.75, &number, mul(c.palette.bronze, 1.15), false);
    }
    let fore = [front.at(-front.len * 0.5, 0.0), front.at(front.len * 0.5, 0.0), front.at(front.len * 0.5, -3.5), front.at(-front.len * 0.5, -3.5)];
    ground(g, f, Paving, &fore, 0.06, mul(pal.paving, 1.15));
    for k in 0..2 {
        let p = front.at((k as f32 - 0.5) * front.len * 0.6, -2.5);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.0 {
            bench_world(g, f.to_world(p.x, p.y), f.yaw(), pal.wood, CHARCOAL);
        }
    }
}

pub fn library(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let poly = &c.poly;
    let base_h = fh * 2.0;
    let stone = mul(pal.stone, 1.5);
    extrude(g, f, Stone, poly, 0.0, base_h, stone);
    plinth(g, c, poly, 3, 0.18, 0.5, Stone, mul(stone, 1.1));
    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 1.2;
    spec.h = fh * 1.6;
    spec.spacing = 3.4;
    spec.sill = 0.4;
    spec.boarded = 0.0;
    spec.ac = 0.0;
    spec.lit = c.lit_chance() * 1.2;
    let wall = kit::Wall::new(Stone, stone);
    for (i, face) in c.faces(poly).into_iter().enumerate() {
        if face.len > 4.0 {
            // [r41-civic] Tall windows deep in the stone under their
            // lintels, the stone in courses; mullions, streaks, pipes.
            kit::deep_windows(g, c, rng, &face, 0.0, 1, base_h, &spec, wall, 0x11B ^ (i as u64) << 4);
            kit::wall_finish(g, c, &face, 0.0, base_h, base_h, wall, 0x11B ^ (i as u64) << 4);
            if !face.is_front {
                kit::wall_services(g, c, &face, base_h, spec.sill - 0.15, wall, 0x11B ^ (i as u64) << 4);
            }
        }
    }
    // Reading room: a glass box cantilevered off the base, on slim columns.
    let upper = fit_inside(c, &shift_poly(&scale_poly(poly, 0.8), Vec2::new(c.fw * 0.12, -c.fd * 0.1)));
    let upper_h = fh * 1.5;
    extrude(g, f, Concrete, &upper, base_h, base_h + 0.5, mul(pick(rng, &pal.concrete), 1.1));
    extrude(g, f, Glass, &offset_poly(&upper, 0.3), base_h + 0.5, base_h + 0.5 + upper_h, pick(rng, &pal.glass));
    curtain_lights(g, c, rng, &offset_poly(&upper, 0.3), base_h + 0.5, 1, upper_h);
    extrude(g, f, Concrete, &upper, base_h + 0.5 + upper_h, base_h + 1.0 + upper_h, mul(pick(rng, &pal.concrete), 1.1));
    for p in &upper {
        let inset = toward(*p, poly_center(&upper), 0.8);
        if !nd_sim::zoning::point_in_polygon(inset, poly) {
            f.bx(g, Matte, inset.x, base_h * 0.5, inset.y, Vec3::new(0.4, base_h, 0.4), pal.steel);
        }
    }
    // Roof garden on the base around the reading room.
    let roof = offset_poly(poly, 1.0);
    for face in c.faces(&roof) {
        if face.len > 6.0 {
            let p = face.at(0.0, -1.0);
            if !nd_sim::zoning::point_in_polygon(p, &offset_poly(&upper, -1.0)) {
                face.bx(g, f, Foliage, 0.0, base_h + 0.4, -1.0, Vec3::new(face.len * 0.7, 0.8, 1.2), pal.foliage);
            }
        }
    }
    parapet(g, c, poly, base_h, 0.6, 0.3, Stone, stone);
    // [r41-civic] A stone cornice round the base under its parapet.
    cornice(g, c, poly, base_h - 0.25, 0.32, 0.3, Stone, mul(stone, 1.08));
    let front = c.front_face(poly);
    entrance(g, c, rng, &front, 0.0, 3.5, base_h * 0.7);
    canopy(g, c, &front, 0.0, base_h * 0.72, 7.0, 3.0, mul(pal.steel, 0.9));
    sign_board(g, c, rng, &front, -front.len * 0.3, base_h - 1.0, (front.len * 0.3).min(8.0), 0.8);
    // [r41-civic] PUBLIC LIBRARY in bronze letters on the parapet, the
    // door's lamps and plaque.
    kit::lettering(g, c, &front, 0.0, base_h + 0.3, 0.025, (front.len * 0.5).min(9.0), 0.38, "PUBLIC LIBRARY", mul(c.palette.bronze, 0.4), false);
    kit::door_fittings(g, c, &front, 0.0, 3.5, base_h * 0.7, 0x11C);
    for k in 0..2 {
        let p = front.at((k as f32 - 0.5) * front.len * 0.7, -2.5);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.9 {
            tree_in(g, f, pal, p, 4.0, 3.5, pal.foliage);
            bench_world(g, f.to_world(p.x + 2.0, p.y), f.yaw(), pal.wood, CHARCOAL);
        }
    }
    roof_gear(g, c, rng, &upper, base_h + 1.0 + upper_h, 0.4);
    // [r41-civic] Both roofs in their membrane's sheets and repairs (mid).
    kit::roof_finish(g, c, poly, base_h, &[], 0x15A);
    kit::roof_finish(g, c, &upper, base_h + 1.0 + upper_h, &[], 0x15B);
}

pub fn courthouse(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let floors = (c.floors as i32).clamp(3, 5);
    let h = floors as f32 * fh;
    let poly = &c.poly;
    let stone = mul(pal.stone, 1.7);
    plinth(g, c, poly, 5, 0.2, 0.6, Stone, mul(stone, 1.05));
    let body = offset_poly(poly, 2.5);
    extrude(g, f, Stone, &body, 1.0, 1.0 + h, stone);
    cornice(g, c, &body, 1.0 + h - 0.6, 1.2, 0.8, Stone, mul(stone, 1.1));
    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 1.4;
    spec.h = fh * 0.7;
    spec.spacing = 3.4;
    spec.boarded = 0.0;
    spec.ac = 0.0;
    spec.frame = mul(pal.steel, 0.8);
    let wall = kit::Wall::new(Stone, stone);
    for (i, face) in c.faces(&body).into_iter().enumerate() {
        if face.len > 4.0 {
            // [r41-civic] The stone in courses, rusticated under the string
            // course; the windows deep under their lintels.
            kit::wall_finish(g, c, &face, 1.0, 1.0 + h - 0.6, fh, wall, 0xC0 ^ (i as u64) << 4);
        }
        if face.len > 4.0 && !face.is_front {
            kit::deep_windows(g, c, rng, &face, 1.0, floors, fh, &spec, wall, 0xC0 ^ (i as u64) << 4);
            kit::wall_services(g, c, &face, 1.0 + h, 1.0 + spec.sill - 0.15, wall, 0xC0 ^ (i as u64) << 4);
        }
    }
    // Colonnade across the front, pediment above.
    let front = c.front_face(&body);
    // The porch is as deep as the forecourt allows.
    let porch = (3.8f32).min(c.reach_out(&front) - 0.4).max(1.0);
    let cols = ((front.len / 3.2) as i32).clamp(3, 9);
    for k in 0..cols {
        let t = -front.len * 0.5 + 1.6 + k as f32 * (front.len - 3.2) / (cols - 1).max(1) as f32;
        let p = front.at(t, (porch - 2.0).max(0.8));
        if !c.inside_local(p) {
            continue;
        }
        let w = f.to_world(p.x, p.y);
        g.part(Stone).cylinder(w, 0.55, 0.5, 1.0, 1.0 + h - 1.2, 10, rgba(stone));
        g.part(Stone).boxed(Vec3::new(w.x, 1.0 + h - 1.0, w.y), Vec3::new(1.3, 0.5, 1.3), f.yaw(), rgba(mul(stone, 1.1)));
    }
    front.bx(g, f, Stone, 0.0, 1.0 + h - 0.3, porch * 0.5 - 0.1, Vec3::new(front.len, 1.2, porch), mul(stone, 1.1));
    front.bx(g, f, Stone, 0.0, 1.0 + h + 1.2, porch * 0.5 - 0.1, Vec3::new(front.len * 0.7, 1.8, porch - 0.4), mul(stone, 1.05));
    // [r41-civic] The inscription in lit letters on the frieze (a strip).
    kit::lettering(g, c, &front, 0.0, 1.0 + h + 1.2, porch - 0.278, front.len * 0.6, 1.1, "HALL OF JUSTICE", mul([1.2, 1.15, 1.0], 0.8), true);
    kit::deep_windows(g, c, rng, &front, 1.0, floors, fh, &spec, wall, 0xC1);
    entrance(g, c, rng, &front, 0.0, 4.0, fh * 1.4);
    // Dome.
    let dc = poly_center(&body);
    let dr = (inradius(&body) * 0.45).clamp(3.0, 9.0);
    let dw = f.to_world(dc.x, dc.y);
    g.part(Stone).cylinder(dw, dr, dr, 1.0 + h, 1.0 + h + 2.5, 16, rgba(stone));
    g.part(Glass).frustum(&MeshData::ngon(dw, dr, 16, 0.0, 1.0 + h + 2.5), &MeshData::ngon(dw, dr * 0.6, 16, 0.0, 1.0 + h + 2.5 + dr * 0.6), rgba(pick(rng, &pal.glass)));
    g.part(Glass).frustum(&MeshData::ngon(dw, dr * 0.6, 16, 0.0, 1.0 + h + 2.5 + dr * 0.6), &MeshData::ngon(dw, dr * 0.15, 16, 0.0, 1.0 + h + 2.5 + dr * 0.95), rgba(pick(rng, &pal.glass)));
    g.part(Glow).frustum(&MeshData::ngon(dw, dr * 0.99, 16, 0.0, 1.0 + h + 2.6), &MeshData::ngon(dw, dr * 0.9, 16, 0.0, 1.0 + h + 3.2), rgba(mul(pal.window_warm, 0.6)));
    g.part(Matte).cylinder(dw, 0.3, 0.1, 1.0 + h + 2.5 + dr * 0.95, 1.0 + h + 2.5 + dr * 0.95 + 3.0, 8, rgba(pal.steel));
    aviation_light(g, pal, Vec3::new(dw.x, 1.0 + h + 2.5 + dr * 0.95 + 3.2, dw.y), 0.4);
    // [r41-civic] The roof round the dome in its membrane's sheets, patches
    // and ponding (mid): a white sheet from a few blocks up before.
    kit::roof_finish(g, c, &body, 1.0 + h, &[(dc, dr + 0.4)], 0xC2);
    // Forecourt: lamps, hedges, flag masts, a statue.
    let pf = c.front_face(poly);
    for k in 0..4 {
        let t = -pf.len * 0.45 + k as f32 * pf.len * 0.3;
        lamp_post_in(g, c, pf.at(t, -1.0), 4.0, pal.lamp);
    }
    // [r41-civic] Flagpoles with their flags, on the forecourt in front
    // of the steps (bare poles before, standing half a meter into the
    // walls behind the colonnade).
    let reach = c.reach_out(&pf);
    if reach > 4.0 {
        for s in [-1.0f32, 1.0] {
            kit::flags(g, c, &pf, s * pf.len * 0.3, (reach - 0.6).min(5.0), 1, 0.0, 14.0);
        }
    }
    let sp = pf.at(0.0, -3.2);
    if c.inside_local(sp) {
        f.bx(g, Stone, sp.x, 0.8, sp.y, Vec3::new(1.6, 1.6, 1.6), mul(stone, 0.8));
        f.bx(g, Matte, sp.x, 2.8, sp.y, Vec3::new(0.7, 2.4, 0.7), mul(pal.steel, 0.3));
        f.bx(g, Glow, sp.x, 0.05, sp.y - 1.4, Vec3::new(0.8, 0.06, 0.3), mul(pal.lamp, 0.9));
    }
}

pub fn monument(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let plaza = yard(g, c, 0.5, Paving, mul(pal.paving, 1.2));
    let center = poly_center(&c.poly);
    let r = (inradius(&c.poly) * 0.28).clamp(1.5, 6.0);
    let sides = *[5usize, 6, 8].choose(rng).unwrap_or(&6);
    let stone = mul(pal.stone, 1.6);
    // Stepped memorial base and a broad faceted glass crown with a lit
    // girdle: no needle obelisk.
    extrude(g, f, Stone, &ngon(center.x, center.y, r * 2.2, sides * 2, 0.3), 0.0, 1.2, stone);
    extrude(g, f, Stone, &ngon(center.x, center.y, r * 1.6, sides * 2, 0.3), 1.2, 2.4, stone);
    extrude(g, f, Stone, &ngon(center.x, center.y, r * 1.2, sides, 0.0), 2.4, 3.6, mul(stone, 1.05));
    let girdle = ngon(center.x, center.y, r * 1.3, sides, 0.0);
    let glass = mul(pick(rng, &pal.glass), 1.2);
    let hh = r * rng.random_range(1.2..1.8);
    loft(g, f, Glass, &ngon(center.x, center.y, r * 0.7, sides, 0.3), &girdle, 3.6, 3.6 + hh * 0.5, glass);
    loft(g, f, Glass, &girdle, &ngon(center.x, center.y, r * 0.5, sides, 0.3), 3.6 + hh * 0.5, 3.6 + hh, mul(glass, 1.1));
    extrude(g, f, Glow, &ngon(center.x, center.y, r * 1.32, sides, 0.0), 3.6 + hh * 0.5 - 0.15, 3.6 + hh * 0.5 + 0.15, mul(pal.window_cold, 0.9));
    g.part(Glow).boxed(f.at2(center, 3.6 + hh + 0.3), Vec3::new(r * 0.6, 0.3, r * 0.6), 0.0, rgba(pal.lamp));
    // Reflecting pool in front, pylons, trees in a grid, benches, uplights.
    let front = c.front_face(&c.poly);
    let pp = front.at(0.0, -(inradius(&c.poly) * 0.5));
    let pw = (front.len * 0.5).min(16.0);
    if c.inside_local(pp + Vec2::new(pw * 0.5, 2.0)) && c.inside_local(pp - Vec2::new(pw * 0.5, 2.0)) && pp.distance(center) > r * 2.5 + 3.0 {
        mirror_pool(g, c, pp.x, pp.y, pw, 3.0, 0.5);
    }
    for k in 0..sides {
        let a = k as f32 / sides as f32 * std::f32::consts::TAU;
        let p = center + Vec2::new(a.cos(), a.sin()) * (r * 3.2);
        if c.inside_local(p) {
            f.bx(g, Stone, p.x, 2.5, p.y, Vec3::new(0.8, 5.0, 0.8), stone);
            f.bx(g, Glow, p.x, 0.1, p.y, Vec3::new(1.0, 0.1, 1.0), mul(pal.lamp, 0.8));
        }
    }
    let (lo, hi) = bounds(&offset_poly(&plaza, 2.0));
    let mut v = lo.y + 2.0;
    while v < hi.y {
        let mut u = lo.x + 2.0;
        while u < hi.x {
            let p = Vec2::new(u, v);
            if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.6 && p.distance(center) > r * 3.6 + 2.0 && (pp.distance(p) > pw * 0.6 + 2.5) {
                tree_in(g, f, pal, p, 3.5, 3.0, pal.foliage);
                if rng.random_bool(0.4) {
                    bench_world(g, f.to_world(p.x + 1.5, p.y), f.yaw(), pal.wood, CHARCOAL);
                }
            }
            u += 8.0;
        }
        v += 8.0;
    }
    for k in 0..3 {
        lamp_post_in(g, c, front.at(-front.len * 0.35 + k as f32 * front.len * 0.35, -1.5), 4.5, pal.lamp);
    }
    // [r41-civic] Its flags' joints, wreaths and the plaque on the road
    // side, the weather down the stepped base.
    kit::paving_joints(g, c, &plaza, 0.03, 1.5, 0x30E);
    kit::memorial_grain(g, c, center, front.out, r * 2.2, 0x30F);
    for (i, face) in c.faces(&ngon(center.x, center.y, r * 1.2, sides, 0.0)).iter().enumerate() {
        kit::patina(g, c, face, 3.6, 1.0, kit::Wall::new(Stone, mul(stone, 1.05)), 0x310 ^ i as u64);
    }
}

// ── [pt-visual] brutalist civic buildings ───────────────────────────────────
// Harvey: "all civic buildings seem to look the same; in the dystopic future
// many will be brutalist and offending, less ornate and more intimidating."

/// A cold searchlight on a short mast.
fn searchlight(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32) {
    let f = &c.frame;
    f.bx(g, Matte, p.x, y + 0.6, p.y, Vec3::new(0.18, 1.2, 0.18), CHARCOAL);
    f.bx(g, Metal, p.x, y + 1.35, p.y, Vec3::new(0.6, 0.45, 0.6), mul(c.palette.steel, 0.6));
    f.bx(g, Glow, p.x, y + 1.35, p.y - 0.31, Vec3::new(0.42, 0.32, 0.04), [2.2, 2.3, 2.5]);
}

/// A camera on a bracket off a face.
pub(super) fn camera(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32) {
    let f = &c.frame;
    face.bx(g, f, Matte, t, y, 0.25, Vec3::new(0.08, 0.08, 0.5), CHARCOAL);
    face.bx(g, f, Metal, t, y - 0.12, 0.5, Vec3::new(0.22, 0.2, 0.4), mul(c.palette.steel, 0.7));
    face.bx(g, f, Glow, t, y - 0.12, 0.71, Vec3::new(0.06, 0.06, 0.02), [2.6, 0.2, 0.15]);
}

/// The state's emblem on a face: a lidless eye in a ring, lit.
fn emblem(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, r: f32, color: [f32; 3]) {
    let f = &c.frame;
    let n = 16;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        face.decal(g, f, Glow, a.cos() * r, y + a.sin() * r, 0.08, r * 0.42, 0.14, color);
    }
    face.decal(g, f, Glow, 0.0, y, 0.09, r * 1.1, r * 0.34, mul(color, 0.6));
    face.decal(g, f, Glow, 0.0, y, 0.1, r * 0.3, r * 0.3, [2.6, 0.3, 0.2]);
}

/// Civil defence bunker: battered concrete walls, slit windows, a heavy visor
/// over blast doors, searchlights and cameras behind a barbed fence.
pub fn bunker(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let poly = &c.poly;
    let concrete = mul(pick(rng, &pal.concrete), 0.62);
    let floors = (c.floors as i32).clamp(2, 4);
    let batter_h = fh * 1.3;
    let h = floors as f32 * fh;
    let top = offset_poly(poly, 1.4);
    let battered = top.len() == poly.len();
    if battered {
        loft(g, f, Concrete, poly, &top, 0.0, batter_h, concrete);
    } else {
        extrude(g, f, Concrete, poly, 0.0, batter_h, concrete);
    }
    let body = if battered { top.clone() } else { poly.clone() };
    extrude(g, f, Concrete, &body, batter_h, h, mul(concrete, 1.05));
    // Slit windows: a dark band per floor with a thin lit line in it.
    for face in c.faces(&body) {
        if face.len < 4.0 {
            continue;
        }
        for k in 1..floors {
            let y = k as f32 * fh + fh * 0.55;
            face.decal(g, f, Matte, 0.0, y, 0.03, face.len * 0.8, 0.45, DARK);
            if coin(rng, c.lit_chance()) {
                face.decal(g, f, Glow, 0.0, y, 0.05, face.len * 0.78, 0.08, mul(pal.window_cold, 0.55));
            }
            // [r41-civic] The slot cut deep in the wall under a heavy
            // concrete hood (mid): it read as a painted line.
            if c.reach_out(&face) > -0.25 {
                g.lod(Lod::Mid, |g| {
                    face.reveal(g, c, 0.0, y, face.len * 0.8, 0.45, 0.22, 0.32, mul(concrete, 1.02));
                    face.bx(g, f, Concrete, 0.0, y + 0.225 + 0.22 + 0.12, 0.25, Vec3::new(face.len * 0.8 + 0.6, 0.24, 0.52), mul(concrete, 0.95));
                });
            }
        }
        grime(g, c, rng, &face, 0.0, h, 1.4);
    }
    // A heavy visor over the front, blast doors under it, a red line.
    let front = c.front_face(&body);
    let visor = (c.reach_out(&front) - 0.5).clamp(0.5, 2.5);
    front.bx(g, f, Concrete, 0.0, h - 0.6, visor * 0.5, Vec3::new(front.len, 1.2, visor), mul(concrete, 0.9));
    front.bx(g, f, Glow, 0.0, h - 1.25, visor - 0.1, Vec3::new(front.len * 0.9, 0.08, 0.08), [2.4, 0.15, 0.1]);
    roller_door(g, c, &front, 0.0, 4.4, (batter_h * 0.85).min(3.6), mul(pal.steel, 0.45));
    for s in [-1.0f32, 1.0] {
        camera(g, c, &front, s * front.len * 0.4, h - 1.6);
    }
    parapet(g, c, &body, h, 0.6, 0.5, Concrete, concrete);
    let bc = poly_center(&body);
    for p in body.iter() {
        searchlight(g, c, toward(*p, bc, 1.0), h);
    }
    antenna_mast(g, c, bc, h, rng.random_range(10.0..18.0));
    // [r41-civic] Its plant on the roof; the yard's stains.
    kit::roof_plant(g, c, &body, h, 0xB0C);
    bunker_grain(g, c, &body, &front, h, batter_h, concrete);
    let yard = offset_poly(&c.lot_poly, 0.4);
    fence_lot(g, c, &yard, 3.0, true);
    kit::oil_stains(g, c, &yard, 0.03, 6, 0xB0D);
    for k in 0..((front.len / 4.0) as i32).max(1) {
        let t = -front.len * 0.45 + k as f32 * 4.0 + 1.5;
        barrier(g, c, &front, t, 3.0, 3.0);
    }
}

/// [r41-civic] A civil defence bunker's grain: the tie holes and lift
/// lines of its formwork and patched spalls on the walls (near), streaks
/// run down from the parapet (near), mushroom vents and filter housings
/// for the air plant on the roof (mid), intake grilles low on the walls,
/// a hazard-striped frame and the stenciled SHELTER and its number round
/// the blast doors (mid), the fallout shelter sign by them, and its
/// warning plates on the fence (near).
fn bunker_grain(g: &mut Geometry, c: &Ctx, body: &[Vec2], front: &Face, h: f32, batter_h: f32, concrete: [f32; 3]) {
    let f = &c.frame;
    let pal = c.palette;
    for (i, face) in c.faces(body).iter().enumerate() {
        if face.len < 4.0 {
            continue;
        }
        let salt = 0xB40 ^ (i as u64) << 8;
        let wall = kit::Wall::new(Concrete, mul(concrete, 1.05));
        // [r41-civic] The body's cast panels, each pour its own gray, with
        // their joints (mid): from a few blocks it read as one flat gray.
        kit::wall_finish(g, c, face, batter_h, h, c.fh(), wall, salt ^ 0x20);
        kit::coping_streaks(g, c, face, h, (h - batter_h - 0.6).min(2.4), wall, salt);
        g.lod(Lod::Near, |g| {
            // Form tie holes in rows, a lift line every 1.2 m.
            let mut y = batter_h + 0.6;
            while y < h - 0.8 {
                face.decal(g, f, Matte, 0.0, y + 0.6, 0.031, face.len * 0.96, 0.03, mul(concrete, 0.78));
                let n = (face.len / 0.9) as i32;
                for k in 0..n {
                    let t = -face.len * 0.5 + (k as f32 + 0.5) * face.len / n as f32;
                    face.decal(g, f, Matte, t, y, 0.032, 0.05, 0.05, mul(concrete, 0.55));
                }
                y += 1.2;
            }
            // A spall or two, patched in a paler mortar.
            for k in 0..2u64 {
                if kit::h01(c, salt ^ 0x10 ^ k) < 0.3 + 0.5 * kit::dirt(c) {
                    let t = (kit::h01(c, salt ^ 0x11 ^ k) - 0.5) * face.len * 0.7;
                    let y = batter_h + 0.8 + kit::h01(c, salt ^ 0x12 ^ k) * (h - batter_h - 2.0).max(0.1);
                    face.decal(g, f, Concrete, t, y, 0.033, 0.6 + 0.6 * kit::h01(c, salt ^ 0x13 ^ k), 0.4 + 0.4 * kit::h01(c, salt ^ 0x14 ^ k), mul(concrete, 1.18));
                }
            }
        });
        // Air intake grilles low in the body, over the batter, between the
        // floors' slot windows (one stood over a lit slot, cutting it).
        let fh = c.fh();
        let mut yc = batter_h + 0.9;
        while (0..8).any(|k| (yc - (k as f32 * fh + fh * 0.55)).abs() < 0.75) && yc < h - 1.5 {
            yc += 0.1;
        }
        if !face.is_front && face.len > 8.0 && yc < h - 1.5 {
            g.lod(Lod::Mid, |g| {
                for s in [-0.25f32, 0.25] {
                    face.bx(g, f, Metal, s * face.len, yc, 0.06, Vec3::new(1.4, 0.9, 0.12), mul(pal.steel, 0.45));
                }
            });
            g.lod(Lod::Near, |g| {
                for s in [-0.25f32, 0.25] {
                    for k in 0..5 {
                        face.decal(g, f, Matte, s * face.len, yc - 0.35 + k as f32 * 0.17, 0.125, 1.3, 0.05, DARK);
                    }
                }
            });
        }
    }
    // The air plant on the roof: mushroom vents and filter housings.
    let bc = poly_center(body);
    let (lo, hi) = bounds(body);
    g.lod(Lod::Mid, |g| {
        for k in 0..3u64 {
            let p = Vec2::new(lo.x + (hi.x - lo.x) * (0.2 + 0.6 * kit::h01(c, 0xB50 ^ k)), lo.y + (hi.y - lo.y) * (0.6 + 0.25 * kit::h01(c, 0xB51 ^ k)));
            if !nd_sim::zoning::point_in_polygon(p, body) || distance_to_boundary(p, body) < 1.2 || p.distance(bc) < 1.5 {
                continue;
            }
            let w = f.to_world(p.x, p.y);
            g.part(Concrete).cylinder(w, 0.45, 0.45, h, h + 1.4, 10, rgba(mul(concrete, 1.1)));
            g.part(Concrete).cylinder_capped(w, 0.85, 0.55, h + 1.6, h + 1.95, 10, true, true, rgba(mul(concrete, 1.05)));
            g.part(Metal).cylinder(w, 0.5, 0.5, h + 1.4, h + 1.6, 10, rgba(mul(pal.steel, 0.4)));
        }
    });
    // The blast doors: a hazard-striped frame, SHELTER stenciled over them
    // with its number, the fallout sign beside.
    if front.len > 6.0 {
        let dh = (batter_h * 0.85).min(3.6);
        g.lod(Lod::Mid, |g| {
            for s in [-1.0f32, 1.0] {
                let n = 6;
                for k in 0..n {
                    let col = if k % 2 == 0 { [0.75, 0.6, 0.05] } else { [0.05, 0.05, 0.05] };
                    front.decal(g, f, Matte, s * 2.45, (k as f32 + 0.5) * dh / n as f32, 0.07, 0.3, dh / n as f32, col);
                }
            }
        });
        let num = format!("SHELTER {}", 1 + (kit::h01(c, 0xB60) * 48.0) as u32);
        kit::lettering(g, c, front, 0.0, dh + 0.7, 0.06, (front.len * 0.5).min(5.0), 0.45, &num, [0.72, 0.7, 0.62], false);
        if c.inside_local(front.at(3.4, 0.4)) {
            g.lod(Lod::Near, |g| {
                front.bx(g, f, Matte, 3.4, 2.0, 0.04, Vec3::new(0.6, 0.6, 0.03), [0.85, 0.72, 0.05]);
                front.decal(g, f, Matte, 3.4, 2.0, 0.056, 0.3, 0.3, [0.04, 0.04, 0.04]);
            });
        }
    }
    // Warning plates on the fence: red on white, every 12 m of the front.
    let yard = offset_poly(&c.lot_poly, 0.4);
    let lf = c.front_face(&yard);
    g.lod(Lod::Near, |g| {
        let n = (lf.len / 12.0) as i32;
        for k in 0..n {
            let t = -lf.len * 0.5 + (k as f32 + 0.5) * lf.len / n as f32;
            lf.bx(g, f, Matte, t, 1.6, 0.06, Vec3::new(0.6, 0.4, 0.02), [0.85, 0.85, 0.82]);
            lf.decal(g, f, Matte, t, 1.66, 0.072, 0.5, 0.12, [0.65, 0.05, 0.05]);
        }
    });
}

/// Ministry tower: an inverted ziggurat, every floor reaching further out
/// than the one below over a recessed, columned ground floor; deep concrete
/// fins, a heavy crown and the emblem over the street.
pub fn civic_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let poly = &c.poly;
    let concrete = mul(pick(rng, &pal.concrete), 0.85);
    let floors = (c.floors as i32).clamp(4, 10);
    let lobby_h = fh * 1.4;
    let step = (inradius(poly) * 0.35 / floors as f32).clamp(0.3, 0.9);
    // The recessed lobby on columns.
    let lobby = offset_poly(poly, step * floors as f32 + 1.0);
    extrude(g, f, Glass, &lobby, 0.0, lobby_h, pal.glass_dark);
    curtain_lights(g, c, rng, &lobby, 0.0, 1, lobby_h);
    pilotis(g, c, &offset_poly(poly, step * floors as f32 * 0.5 + 0.8), 0.0, lobby_h, 5.0, 1.1, Concrete, concrete);
    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 1.0;
    spec.spacing = 2.4;
    spec.boarded = 0.0;
    spec.ac = 0.0;
    spec.frame = CHARCOAL;
    let mut y = lobby_h;
    let mut last = poly.clone();
    for k in 0..floors {
        let inset = step * (floors - 1 - k) as f32;
        let plate = offset_poly(poly, inset);
        extrude(g, f, Concrete, &plate, y, y + fh, mul(concrete, 1.0 + 0.02 * (k % 2) as f32));
        for face in c.faces(&plate) {
            if face.len < 4.0 {
                continue;
            }
            // [r41-civic] Windows deep in the plate, its cast panels;
            // mullions and the streaks under the sills.
            let wall = kit::Wall::new(Concrete, mul(concrete, 1.0 + 0.02 * (k % 2) as f32));
            let salt = 0x70E ^ (k as u64) << 8 ^ face.len.to_bits() as u64;
            kit::deep_windows(g, c, rng, &face, y, 1, fh, &spec, wall, salt);
            kit::wall_finish(g, c, &face, y, y + fh - 0.55, fh, wall, salt);
            // Fins every couple of windows.
            let fins = ((face.len / 4.8) as i32).max(1);
            for i in 0..=fins {
                let t = -face.len * 0.5 + i as f32 * face.len / fins as f32;
                face.bx(g, f, Concrete, t, y + fh * 0.5, 0.35, Vec3::new(0.4, fh, 0.7), mul(concrete, 1.08));
            }
        }
        cornice(g, c, &plate, y + fh - 0.35, 0.35, 0.3, Concrete, mul(concrete, 0.95));
        y += fh;
        last = plate;
    }
    // The crown: a blind band, the emblem on the road side, cameras.
    let crown_h = fh * 1.2;
    extrude(g, f, Concrete, &last, y, y + crown_h, mul(concrete, 0.9));
    let front = c.front_face(&last);
    emblem(g, c, &front, y + crown_h * 0.5, (crown_h * 0.38).min(front.len * 0.2), mul(pal.window_cold, 1.2));
    for face in c.faces(&last) {
        if face.len > 6.0 {
            camera(g, c, &face, face.len * 0.4, y + 0.4);
        }
    }
    parapet(g, c, &last, y + crown_h, 0.5, 0.4, Concrete, concrete);
    let top = y + crown_h;
    antenna_mast(g, c, poly_center(&last), top, rng.random_range(6.0..14.0));
    roof_gear(g, c, rng, &last, top, 0.5);
    let lf = c.front_face(&lobby);
    entrance(g, c, rng, &lf, 0.0, 3.0, lobby_h * 0.8);
    // [r41-civic] The door's fittings, the ministry's name in metal over
    // the lobby, a security booth and barrier by the way in, the plant on
    // the roof and the streaks under the crown's parapet; flags from the
    // shared flagpole (the forecourt's own masts were flat boards).
    kit::door_fittings(g, c, &lf, 0.0, 3.0, lobby_h * 0.8, 0x7A0);
    let names = ["MINISTRY OF ORDER", "MINISTRY OF LABOR", "MINISTRY OF WORKS", "MINISTRY OF PLENTY", "STATE PLANNING OFFICE"];
    let name = names[(kit::h01(c, 0x7A1) * names.len() as f32) as usize % names.len()];
    let pf = c.front_face(poly);
    kit::lettering(g, c, &pf, 0.0, lobby_h + 0.9, 0.75, (pf.len * 0.6).min(name.len() as f32 * 0.7), 0.6, name, [0.75, 0.72, 0.62], false);
    kit::flags(g, c, &pf, 0.0, -1.6, 4, 3.2, 12.0);
    kit::roof_plant(g, c, &last, top, 0x7A2);
    for (i, face) in c.faces(&last).iter().enumerate() {
        kit::coping_streaks(g, c, face, top, crown_h - 0.5, kit::Wall::new(Concrete, mul(concrete, 0.9)), 0x7A3 ^ (i as u64) << 8);
    }
    let bp = pf.at(pf.len * 0.38, -2.4);
    if c.inside_local(bp) && distance_to_boundary(bp, &c.lot_poly) > 1.4 {
        // The booth in the base mesh with its lit window (the body in the
        // mid band left the glow floating past 700 m), square to the
        // front, the window on its street side.
        let tb = pf.len * 0.38;
        pf.bx(g, f, Panel, tb, 1.25, -2.4, Vec3::new(1.6, 2.5, 1.6), mul(concrete, 0.8));
        pf.bx(g, f, Concrete, tb, 2.6, -2.4, Vec3::new(2.0, 0.2, 2.0), mul(concrete, 0.7));
        pf.decal(g, f, Glow, tb, 1.55, -2.4 + 0.8 + 0.012, 1.1, 0.7, mul(pal.window_cold, 0.6));
        g.lod(Lod::Near, |g| {
            let arm = pf.at(pf.len * 0.38 - 0.9 - 2.0, -2.4);
            f.bx(g, Matte, arm.x, 1.0, arm.y, Vec3::new(4.0, 0.08, 0.08), [0.85, 0.85, 0.82]);
            for k in 0..4 {
                f.bx(g, Matte, arm.x - 1.5 + k as f32 * 1.0, 1.0, arm.y, Vec3::new(0.4, 0.085, 0.085), [0.75, 0.08, 0.06]);
            }
        });
    }
    kit::forecourt_furniture(g, c, 3.6, Some(lf.at(0.0, 2.0)), 0x7A4);
}

/// Surveillance bureau: a near windowless monolith of dark concrete, thin
/// lit slits running up it, a ring of cameras and an eye over the door.
pub fn panopticon(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let concrete = mul(pick(rng, &pal.concrete), 0.45);
    let floors = (c.floors as i32).clamp(5, 14);
    let h = floors as f32 * fh;
    // A plinth the full lot, the monolith set back on it.
    plinth(g, c, &c.poly, 3, 0.25, 0.8, Concrete, mul(concrete, 1.4));
    let body = offset_poly(&c.poly, (inradius(&c.poly) * 0.25).clamp(1.5, 6.0));
    let body = if body.len() >= 3 { body } else { c.poly.clone() };
    extrude(g, f, Concrete, &body, 0.75, h, concrete);
    // [r41-civic] The slits over the door start above the bureau's name
    // (one ran through its letters) and its lit door frame.
    let (_, name_w, name_y) = bureau_name(c, &c.front_face(&body), fh);
    let front_mid = c.front_face(&body).mid();
    for face in c.faces(&body) {
        if face.len < 5.0 {
            continue;
        }
        let slits = ((face.len / 3.0) as i32).clamp(2, 12);
        let is_front = face.mid().distance(front_mid) < 0.1;
        for i in 0..slits {
            let t = -face.len * 0.42 + i as f32 * face.len * 0.84 / (slits - 1).max(1) as f32;
            let (y0, y1) = (fh + 1.0, h - fh + 1.0);
            let y0 = if is_front && t.abs() < name_w * 0.5 + 0.45 { name_y + 0.21 + 0.6 } else { y0 };
            if y1 - y0 < 1.5 {
                continue;
            }
            let (ym, sh) = ((y0 + y1) * 0.5, y1 - y0);
            face.decal(g, f, Matte, t, ym, 0.03, 0.3, sh, DARK);
            if coin(rng, 0.6) {
                face.decal(g, f, Glow, t, ym, 0.05, 0.08, sh - fh * 0.2, mul(pal.window_cold, 0.5));
            }
            // [r41-civic] Each slit deep in the monolith (mid): flat dark
            // stripes before.
            if c.reach_out(&face) > -0.25 {
                g.lod(Lod::Mid, |g| face.reveal(g, c, t, ym, 0.3, sh, 0.16, 0.36, mul(concrete, 1.05)));
            }
        }
        grime(g, c, rng, &face, 0.75, h, 1.0);
        camera(g, c, &face, 0.0, h - 0.8);
    }
    let front = c.front_face(&body);
    emblem(g, c, &front, h - fh * 1.5, (fh * 1.1).min(front.len * 0.22), [2.4, 0.3, 0.25]);
    // A deep dark doorway with a lit frame.
    front.bx(g, f, Matte, 0.0, 0.75 + fh * 0.7, 0.05, Vec3::new(3.0, fh * 1.4, 0.12), DARK);
    front.decal(g, f, Glow, 0.0, 0.75 + fh * 1.42, 0.13, 3.2, 0.1, mul(pal.window_cold, 0.8));
    // The roof: a crown of masts and a radar dome.
    parapet(g, c, &body, h, 1.2, 0.5, Concrete, mul(concrete, 1.1));
    let cc = poly_center(&body);
    let cw = f.to_world(cc.x, cc.y);
    let dr = (inradius(&body) * 0.35).clamp(1.5, 5.0);
    g.part(Metal).cylinder(cw, dr, dr * 0.95, h, h + 1.0, 12, rgba(mul(pal.steel, 0.9)));
    g.part(Panel).frustum(&MeshData::ngon(cw, dr * 0.95, 12, 0.0, h + 1.0), &MeshData::ngon(cw, dr * 0.2, 12, 0.0, h + 1.0 + dr * 0.9), rgba([0.85, 0.86, 0.88]));
    for p in body.iter() {
        let q = toward(*p, cc, 1.0);
        antenna_mast(g, c, q, h, rng.random_range(3.0..7.0));
    }
    aviation_light(g, pal, Vec3::new(cw.x, h + 1.0 + dr * 0.9 + 0.3, cw.y), 0.35);
    let pf = c.front_face(&c.poly);
    bollards(g, c, &pf, 6, 1.4);
    for s in [-1.0f32, 1.0] {
        let p = pf.at(s * pf.len * 0.38, -1.2);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.0 {
            searchlight(g, c, p, 0.0);
        }
    }
    panopticon_grain(g, c, &body, &front, h, fh, concrete);
}

/// [r41-civic] The surveillance bureau's name over its door: the text, its
/// width and the height of its middle (one place for the slits that keep
/// clear of it and the letters).
fn bureau_name(c: &Ctx, front: &Face, fh: f32) -> (&'static str, f32, f32) {
    let names = ["CITY SECURITY BUREAU", "DEPARTMENT OF PUBLIC SAFETY", "OFFICE OF CIVIC INFORMATION"];
    let name = names[(kit::h01(c, 0x9A0) * 3.0) as usize % 3];
    (name, (front.len * 0.7).min(name.len() as f32 * 0.5), 0.75 + fh * 1.42 + 0.9)
}

/// [r41-civic] The surveillance bureau's grain: its name in raised steel
/// over the door, streaks run down from the parapet above the slits
/// (near), panel joints scored across the monolith (near), the plant on
/// the roof, a guard post with its lit window and a barrier arm at the
/// plinth's foot (mid / near), NO PHOTOGRAPHY plates on posts and a
/// card reader by the door (near).
fn panopticon_grain(g: &mut Geometry, c: &Ctx, body: &[Vec2], front: &Face, h: f32, fh: f32, concrete: [f32; 3]) {
    let f = &c.frame;
    let pal = c.palette;
    let (name, name_w, name_y) = bureau_name(c, front, fh);
    kit::lettering(g, c, front, 0.0, name_y, 0.08, name_w, 0.42, name, [0.55, 0.56, 0.58], false);
    for (i, face) in c.faces(body).iter().enumerate() {
        if face.len < 5.0 {
            continue;
        }
        kit::coping_streaks(g, c, face, h, (fh * 2.0 - 1.4).max(0.5), kit::Wall::new(Concrete, concrete), 0x9A1 ^ (i as u64) << 8);
        g.lod(Lod::Near, |g| {
            // Horizontal joints between its precast bands, every 3 m.
            let mut y = 0.75 + 3.0;
            while y < h - 0.5 {
                face.decal(g, f, Matte, 0.0, y, 0.026, face.len * 0.98, 0.03, mul(concrete, 0.6));
                y += 3.0;
            }
        });
    }
    kit::roof_plant(g, c, body, h, 0x9A2);
    // The card reader and an intercom by the door.
    g.lod(Lod::Near, |g| {
        front.bx(g, f, Metal, 2.1, 1.25, 0.06, Vec3::new(0.16, 0.24, 0.08), mul(pal.steel, 0.7));
        front.bx(g, f, Matte, 2.1, 1.25, 0.105, Vec3::new(0.1, 0.06, 0.01), [0.05, 0.05, 0.06]);
    });
    // The guard post and the barrier at the foot of the plinth.
    let pf = c.front_face(&c.poly);
    let gp = pf.at(-pf.len * 0.3, -2.8);
    if c.inside_local(gp) && distance_to_boundary(gp, &c.lot_poly) > 1.6 {
        // In the base mesh with its lit window on the street side (see
        // the civic tower's booth).
        let tg = -pf.len * 0.3;
        pf.bx(g, f, Concrete, tg, 1.35, -2.8, Vec3::new(1.8, 2.7, 1.8), mul(concrete, 1.3));
        pf.bx(g, f, Concrete, tg, 2.85, -2.8, Vec3::new(2.3, 0.3, 2.3), mul(concrete, 1.1));
        pf.decal(g, f, Glow, tg, 1.7, -2.8 + 0.9 + 0.012, 1.2, 0.6, mul(pal.window_cold, 0.55));
        g.lod(Lod::Near, |g| {
            let arm = pf.at(-pf.len * 0.3 + 3.2, -2.8);
            f.bx(g, Matte, arm.x, 1.0, arm.y, Vec3::new(4.2, 0.08, 0.08), [0.85, 0.85, 0.82]);
            for k in 0..4 {
                f.bx(g, Matte, arm.x - 1.6 + k as f32 * 1.05, 1.0, arm.y, Vec3::new(0.4, 0.085, 0.085), [0.75, 0.08, 0.06]);
            }
        });
    }
    for s in [-1.0f32, 1.0] {
        let p = pf.at(s * pf.len * 0.2, -0.8);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 0.4 {
            let w = f.to_world(p.x, p.y);
            crate::props::sign_post(g, w, pf.yaw() + c.frame.yaw(), 2.3, 0.55, 0.4, [0.88, 0.88, 0.85], mul(pal.steel, 0.6));
        }
    }
}
