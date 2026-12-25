//! Industry: junkyards and rusted sheds where land is cheap, saw-tooth
//! factories and tank farms in the middle, datacentres and container depots
//! where it is dear.

use super::kit::{gable_roof, squash};
use super::parts::*;
use super::{Ctx, Face};
use crate::mesh::MeshData;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

// ── junkyard ─────────────────────────────────────────────────────────────────

pub fn junkyard(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let poly = yard(g, c, 0.4, Dirt, pal.dirt);
    let front = c.front_face(&poly);
    fence_lot(g, c, &poly, 2.4, true);
    // Hoardings of corrugated sheet just inside the fence on the back and
    // sides, tagged on both faces.
    for face in c.faces(&poly) {
        if face.is_front || face.len < 7.0 || !rng.random_bool(0.7) {
            continue;
        }
        let span = (face.len * rng.random_range(0.45..0.8)).min(24.0);
        let slack = (face.len - span) * 0.5;
        let t = rng.random_range(-slack..slack);
        face.bx(g, f, Metal, t, 1.25, -0.22, Vec3::new(span, 2.5, 0.08), mul(pick(rng, &pal.metal_paint), 0.75));
        let outer = Face::from_edge(face.at(t - span * 0.5, -0.18), face.at(t + span * 0.5, -0.18));
        graffiti(g, c, rng, &outer, 0.1, 2.4, 1.2);
        let inner = Face::from_edge(face.at(t + span * 0.5, -0.26), face.at(t - span * 0.5, -0.26));
        graffiti(g, c, rng, &inner, 0.1, 2.4, 2.0);
        // [r41-industry] Rust run down the sheets from their top edge.
        let skin = Face::from_edge(face.at(t + span * 0.5, -0.265), face.at(t - span * 0.5, -0.265));
        streaks(g, c, &skin, 2.5, (span / 3.0) as i32 + 1, Metal, [0.3, 0.3, 0.3], true, 0x1A00 + (t * 10.0).abs() as u64);
    }

    // [K34] A scrap yard cutting containers: a slab along the back where
    // the boxes wait two high, a pile of cut panels beside it.
    if c.real_boxes {
        let (lo, hi) = bounds(&offset_poly(&poly, 1.5));
        let v = hi.y - 3.0;
        if hi.y - lo.y > 14.0 {
            let slab = clip_v(&offset_poly(&poly, 1.0), v - 2.0, v + 2.0);
            if slab.len() >= 3 {
                ground(g, f, Concrete, &slab, 0.05, mul(pal.concrete(0), 0.75));
            }
            let mut u = lo.x + 7.0;
            while u + 6.3 < hi.x {
                if c.inside_local(Vec2::new(u - 6.2, v)) && c.inside_local(Vec2::new(u + 6.2, v)) {
                    box_slot(g, c, u, v, 0.0, 0.06, 0, true);
                    box_slot(g, c, u, v, 0.0, 0.06, 1, true);
                }
                u += 13.2;
            }
            let p = Vec2::new(lo.x + 3.0, v - 5.0);
            if c.inside_local(p) {
                for k in 0..rng.random_range(4..9) {
                    f.bx_yaw(g, Rust, p.x, 0.08 + k as f32 * 0.09, p.y, Vec3::new(2.3, 0.08, 1.1), mul(pal.rust, rng.random_range(0.7..1.0)), rng.random_range(-0.3..0.3));
                }
            }
        }
    }
    // Piles and wrecks.
    for _ in 0..rng.random_range(2..5) {
        if let Some(p) = c.random_inside(rng, 4.0) {
            let (r, h) = (rng.random_range(2.0..4.0), rng.random_range(1.5..3.5));
            scrap_pile(g, c, rng, p, r, h);
        }
    }
    for _ in 0..rng.random_range(3..9) {
        if let Some(p) = c.random_inside(rng, 3.0) {
            let kind = if rng.random_bool(0.75) { Vehicle::Wreck } else { Vehicle::Van };
            let yaw = rng.random_range(0.0..std::f32::consts::TAU);
            let col = pick(rng, &pal.car_colors);
            if vehicle_fits(c, p, yaw, kind) {
                vehicle(g, f, pal, rng, p, 0.0, yaw, kind, col);
            }
        }
    }
    // Stacked crushed cars: flat boxes.
    if let Some(p) = c.random_inside(rng, 4.0) {
        for k in 0..rng.random_range(3..6) {
            f.bx_yaw(g, Rust, p.x, 0.3 + k as f32 * 0.6, p.y, Vec3::new(3.8, 0.55, 1.7), mul(pick(rng, &pal.car_colors), 0.5), rng.random_range(-0.1..0.1));
        }
    }
    // Office: a container by the gate with a lit window and a sign.
    let office = front.at(front.len * 0.3, -4.5);
    if poly_inside(c, &rect(office.x, office.y, 3.2, 1.4)) {
        let col = pick(rng, &pal.container_colors);
        container_unit(g, c, rng, office.x, office.y, 0.0, CONTAINER_20, CONTAINER_W, CONTAINER_H, 0.0, col);
        // The container's road side, facing the road.
        let of = Face::new(office + Vec2::new(-3.0, -1.22), office + Vec2::new(3.0, -1.22), Vec2::new(0.0, -1.0));
        of.decal(g, f, Glow, -1.0, 1.5, 0.04, 1.0, 0.7, mul(c.style.window_color(0), 0.9));
        sign_board(g, c, rng, &of, 0.5, 2.3, 4.0, 0.5);
        dish(g, f, office, 2.6, 0.6, pal.steel);
    }
    // Gate sign on the fence line.
    sign_board(g, c, rng, &front, -front.len * 0.25, 2.9, (front.len * 0.3).min(6.0), 0.7);
    // Crane claw on a small gantry over the biggest pile.
    if c.fw > 18.0 && c.fd > 14.0 && c.all_inside(&[Vec2::new(-6.0, -c.fd * 0.2), Vec2::new(6.0, -c.fd * 0.2), Vec2::new(-6.0, c.fd * 0.25), Vec2::new(6.0, c.fd * 0.25)]) {
        gantry_crane(g, c, 0.0, -c.fd * 0.2, c.fd * 0.25, 7.0);
    }
    for k in 0..2 {
        let p = front.at((k as f32 - 0.5) * front.len * 0.7, -2.0);
        if c.inside_local(p) {
            floodlight(g, c, p, 8.0);
        }
    }
    drum_fire(g, f, pal, front.at(-front.len * 0.1, -3.0));
    // [r41-industry] Oil and fluids soaked in where the wrecks were drained,
    // tire stacks along the fence, and rust run down the hoardings.
    for k in 0..7u64 {
        let p = Vec2::new(c.fw * (h01(c, 141, k) - 0.5) * 0.8, c.fd * (h01(c, 142, k) - 0.5) * 0.8);
        oil_stain(g, c, p, 0.9 + 1.8 * h01(c, 143, k), 0.04 + 0.0017 * k as f32, 144 + k);
    }
    for k in 0..4 {
        let p = front.at(front.len * (0.12 + 0.08 * k as f32), -1.4);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 0.6 {
            super::kit::tyres(g, f, p, 3 + (h01(c, 145, k as u64) * 5.0) as i32);
        }
    }
    // Dog house and weeds.
    if let Some(p) = c.random_inside(rng, 2.0) {
        f.bx(g, Wood, p.x, 0.5, p.y, Vec3::new(1.2, 1.0, 1.0), pal.plywood);
    }
    weeds(g, c, rng, &poly, 12);
    junkyard_works(g, c, &poly, &front);
}

/// [r41-industry] A scrap yard's working kit, by hash (the yard's stream is
/// left as it was): sorting bays of interlocking concrete blocks with
/// their heaps of copper, steel and aluminum, a material handler with its
/// grab, the weighbridge at the gate and roll-off skips. Each piece only
/// where it lies wholly on the lot and clear of the office.
fn junkyard_works(g: &mut Geometry, c: &Ctx, poly: &[Vec2], front: &Face) {
    let f = &c.frame;
    let pal = c.palette;
    let (lo, hi) = bounds(poly);
    let block = mul(pal.concrete(1), 0.78);
    let office = front.at(front.len * 0.3, -4.5);
    let clear = |r: &[Vec2]| poly_inside(c, r) && r.iter().all(|q| q.distance(office) > 4.5);
    // Sorting bays along the left side, three walls of stacked blocks
    // (1.6 x 0.8 x 0.8 m) each, a heap of one metal in each.
    let bay_w = 5.0;
    let n = (((hi.y - lo.y) * 0.45 / bay_w) as i32).clamp(0, 4);
    let heaps = [[0.55, 0.3, 0.16], [0.36, 0.34, 0.33], [0.7, 0.71, 0.72], [0.42, 0.22, 0.12]];
    for k in 0..n {
        let v = lo.y + (hi.y - lo.y) * 0.45 + k as f32 * bay_w;
        let r = rect(lo.x + 3.2, v + bay_w * 0.5, 2.6, bay_w * 0.5);
        if !clear(&r) {
            continue;
        }
        for (i, layer) in [0.4f32, 1.2, 2.0].iter().enumerate() {
            if i == 2 && h01(c, 0x1A10, k as u64) < 0.5 {
                continue;
            }
            f.bx(g, Concrete, lo.x + 3.2, *layer, v, Vec3::new(5.2, 0.8, 0.8), mul(block, 0.95 + 0.1 * (i % 2) as f32));
        }
        f.bx(g, Concrete, lo.x + 0.95, 0.8, v + bay_w * 0.5, Vec3::new(0.8, 1.6, bay_w), block);
        let hp = Vec2::new(lo.x + 3.4, v + bay_w * 0.5);
        let top = ngon(hp.x, hp.y, 0.5, 7, 0.3);
        let foot = ngon(hp.x, hp.y, 2.0, 7, 0.0);
        loft(g, f, Rust, &foot, &top, 0.0, 1.0 + 0.8 * h01(c, 0x1A11, k as u64), heaps[k as usize % heaps.len()]);
    }
    // The material handler: tracks, the turntable body and cab, a boom and
    // stick down to the grab (yellow, oily).
    let mh = Vec2::new((lo.x + hi.x) * 0.5 + (hi.x - lo.x) * 0.12, lo.y + (hi.y - lo.y) * 0.62);
    if clear(&rect(mh.x, mh.y, 3.0, 3.0)) {
        let yel = mix(SAFETY_YELLOW, [0.3, 0.28, 0.25], 0.25 * c.wear);
        for s in [-1.0f32, 1.0] {
            f.bx(g, Metal, mh.x + s * 1.1, 0.45, mh.y, Vec3::new(0.6, 0.9, 4.0), CHARCOAL);
        }
        f.bx(g, Metal, mh.x, 1.5, mh.y, Vec3::new(2.4, 1.2, 3.0), yel);
        f.bx(g, Metal, mh.x - 0.7, 3.1, mh.y - 0.6, Vec3::new(1.0, 2.0, 1.2), yel);
        f.bx(g, Glass, mh.x - 0.7, 3.4, mh.y - 1.21, Vec3::new(0.85, 1.1, 0.02), pal.glass_dark);
        let a = f.at(mh.x + 0.4, 2.2, mh.y - 0.4);
        let b = f.at(mh.x + 0.4, 6.5, mh.y - 4.0);
        let grab = f.at(mh.x + 0.4, 2.0, mh.y - 5.5);
        g.part(Metal).beam(a, b, 0.45, rgba(yel));
        g.part(Metal).beam(b, grab + Vec3::Y * 0.8, 0.32, rgba(yel));
        g.part(Rust).boxed(grab, Vec3::new(1.4, 1.0, 1.4), f.yaw() + 0.4, rgba(mul(pal.rust, 0.7)));
        oil_stain(g, c, mh, 2.2, 0.046, 0x1A20);
    }
    // The weighbridge in the gateway.
    let wb = front.at(-front.len * 0.05, -4.0);
    let plate = rect(wb.x, wb.y, 1.6, 4.0);
    if clear(&plate) {
        ground(g, f, Metal, &plate, 0.12, mul(pal.steel, 0.5));
        g.lod(Lod::Mid, |g| {
            for dv in [-4.2f32, 4.2] {
                f.bx(g, Concrete, wb.x, 0.06, wb.y + dv, Vec3::new(3.3, 0.12, 0.5), pal.concrete(1));
            }
        });
    }
    // Roll-off skips of sorted scrap.
    for k in 0..2u64 {
        let p = Vec2::new(hi.x - 3.0, lo.y + (hi.y - lo.y) * (0.4 + 0.25 * k as f32));
        if clear(&rect(p.x, p.y, 1.4, 3.2)) {
            let col = mul([[0.15, 0.3, 0.55], [0.55, 0.45, 0.1]][k as usize], 1.0 - 0.3 * c.wear);
            f.bx(g, Metal, p.x, 0.8, p.y, Vec3::new(2.4, 1.6, 6.0), col);
            f.bx(g, Rust, p.x, 1.55, p.y, Vec3::new(2.1, 0.3, 5.6), mul(pal.rust, 0.6 + 0.3 * h01(c, 0x1A30, k)));
            g.lod(Lod::Near, |g| {
                for i in 0..4 {
                    f.bx(g, Metal, p.x + 1.22, 0.8, p.y - 2.2 + i as f32 * 1.45, Vec3::new(0.05, 1.5, 0.12), mul(col, 0.7));
                }
            });
        }
    }
}

// ── rusted warehouse ─────────────────────────────────────────────────────────

pub fn rusty_warehouse(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let poly = &c.poly;
    let h = (c.floors as f32 * c.fh()).clamp(6.0, 12.0);
    let paint = mul(pick(rng, &pal.metal_paint), 1.0 - 0.3 * c.wear);
    extrude(g, f, Metal, poly, 0.0, h, paint);
    // Plinth of concrete block, rust everywhere above it.
    extrude(g, f, Concrete, &offset_poly(poly, -0.1), 0.0, 1.2, mul(pick(rng, &pal.concrete), 0.8));
    gable_roof(g, c, poly, h, (inradius(poly) * 0.35).clamp(1.5, 4.0), mul(paint, 0.85));
    let front = c.front_face(poly);
    for face in c.faces(poly) {
        if face.len < 4.0 {
            continue;
        }
        grime(g, c, rng, &face, 1.2, h, 7.0);
        graffiti(g, c, rng, &face, 1.2, 4.5, 1.2);
        // High clerestory windows, many boarded or broken.
        let mut spec = WindowSpec::from_ctx(c);
        spec.w = 2.2;
        spec.h = 0.9;
        spec.spacing = 3.6;
        spec.sill = h - 2.2;
        spec.lit = c.lit_chance() * 0.6;
        spec.boarded = 0.4 + 0.5 * c.wear;
        spec.ac = 0.0;
        windows(g, c, rng, &face, 0.0, 1, h, &spec);
        // [r41-industry] The clerestory's sheeting rails, a sill angle and
        // a head channel the length of the wall (Mid); block courses in
        // the plinth; the eaves gutter.
        if c.reach_out(&face) > 0.3 {
            g.lod(Lod::Mid, |g| {
                face.bx(g, f, Metal, 0.0, h - 2.3, 0.08, Vec3::new(face.len - 0.2, 0.14, 0.16), mul(paint, 0.7));
                face.bx(g, f, Metal, 0.0, h - 1.2, 0.07, Vec3::new(face.len - 0.2, 0.12, 0.14), mul(paint, 0.7));
                face.bx(g, f, Concrete, 0.0, 1.25, 0.07, Vec3::new(face.len, 0.1, 0.14), mul(pal.concrete(1), 0.7));
            });
        }
        if face.out.dot(front.out).abs() > 0.9 {
            eaves_gutter(g, c, &face, h, mul(paint, 0.6));
        }
        // Rust patches that have eaten through the sheet.
        for _ in 0..((1.0 + 3.0 * c.wear) as i32) {
            let t = rng.random_range(-face.len * 0.4..face.len * 0.4);
            face.decal(g, f, Rust, t, rng.random_range(1.5..h - 1.0), 0.03, rng.random_range(1.0..3.0), rng.random_range(0.8..2.5), c.palette.rust);
        }
        downpipes(g, c, rng, &face, h);
        // [r41-industry] Sheet laps and patched sheets above the block
        // plinth, rust running down from the eaves and the fixings.
        cladding(g, c, &face, 1.2, h, Metal, paint, 11);
        streaks(g, c, &face, h, (face.len / 3.5) as i32 + 2, Metal, paint, true, 12);
        if !face.is_front && face.len > 8.0 {
            service_door(g, c, &face, -face.len * 0.3, mul(paint, 0.8), 13);
            fixture_services(g, c, &face, face.len * 0.32, h, 14);
        }
    }
    // [r41-industry] Block courses in the plinth (its faces stand 0.1 m
    // proud of the sheet).
    for (i, face) in c.faces(&offset_poly(poly, -0.1)).iter().enumerate() {
        wall_dress(g, c, face, 0.0, 1.2, 1.2, WallMat::Stone, mul(pal.concrete(0), 0.8), 0x1B00 + i as u64);
    }
    // [r41-industry] Roof lights (some gone dark), the ridge vent and
    // turbine ventilators.
    gable_roof_kit(g, c, poly, h, (inradius(poly) * 0.35).clamp(1.5, 4.0), mul(paint, 0.85), 15);
    // Roll-up doors on the front, one hanging open.
    let doors = ((front.len / 8.0) as i32).clamp(1, 4);
    for k in 0..doors {
        let t = -front.len * 0.5 + (k as f32 + 0.5) * (front.len / doors as f32);
        let open = rng.random_bool(0.3);
        if open {
            front.bx(g, f, Matte, t, 2.2, -0.2, Vec3::new(4.0, 4.4, 0.3), DARK);
            front.bx(g, f, Glow, t, 2.0, -0.3, Vec3::new(2.0, 1.2, 0.05), mul(c.style.window_color(0), 0.5));
            front.bx(g, f, Metal, t, 4.6, 0.05, Vec3::new(4.0, 0.9, 0.3), mul(paint, 0.7));
        } else {
            dock_door(g, c, &front, t, 4.0, 4.4, mul(paint, 0.75), Dock::DRIVE_IN, 16);
        }
    }
    // Faded sign.
    if rng.random_bool(0.7) {
        front.bx(g, f, Matte, 0.0, h - 1.4, 0.1, Vec3::new((front.len * 0.5).min(12.0), 1.4, 0.12), mul(paint, 0.6));
        sign_board(g, c, rng, &front, 0.0, h - 1.4, (front.len * 0.4).min(10.0), 1.0);
    }
    // Yard: pallets, a van, drums, weeds, a broken fence.
    let yard = offset_poly(&c.lot_poly, 0.5);
    for _ in 0..rng.random_range(2..5) {
        let p = front.at(rng.random_range(-front.len * 0.45..front.len * 0.45), rng.random_range(2.0..5.0));
        if c.inside_local(p) {
            for k in 0..rng.random_range(1..4) {
                f.bx_yaw(g, Wood, p.x, 0.08 + k as f32 * 0.16, p.y, Vec3::new(1.2, 0.14, 1.0), pal.wood, rng.random_range(-0.2..0.2));
            }
        }
    }
    let van = front.at(front.len * 0.4, 3.5);
    if vehicle_fits(c, van, front.yaw() + std::f32::consts::FRAC_PI_2, Vehicle::Van) && rng.random_bool(0.6) {
        let col = pick(rng, &pal.car_colors);
        vehicle(g, f, pal, rng, van, 0.0, front.yaw() + std::f32::consts::FRAC_PI_2, Vehicle::Van, col);
    }
    for _ in 0..rng.random_range(2..6) {
        if let Some(p) = c.random_inside(rng, 1.0) {
            if !nd_sim::zoning::point_in_polygon(p, poly) {
                let w = f.to_world(p.x, p.y);
                let (s, col) = if rng.random_bool(0.5) { (Rust, pal.rust) } else { (Metal, pick(rng, &pal.metal_paint)) };
                g.part(s).cylinder(w, 0.3, 0.3, 0.0, 0.9, 10, rgba(col));
            }
        }
    }
    weeds(g, c, rng, &yard, 10);
    let faces = c.faces(&yard);
    for (i, face) in faces.iter().enumerate() {
        if face.is_front || i % 2 == 0 {
            continue;
        }
        fence(g, c, face.a, face.at(-face.len * 0.1, 0.0), 2.2, false);
    }
    vent_stack(g, f, poly_center(poly), h + 1.0, 0.5, 2.5, mul(pal.steel, 0.6));
    floodlight(g, c, front.at(-front.len * 0.45, 1.5), 7.0);
}

// ── factory ──────────────────────────────────────────────────────────────────

pub fn factory(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let h = (c.floors as f32 * fh).clamp(8.0, 16.0);
    let wall = mul(pick(rng, &c.style.wall_colors), 1.0 - 0.3 * c.wear);
    let poly = &c.poly;
    extrude(g, f, Panel, poly, 0.0, h, wall);
    extrude(g, f, Concrete, &offset_poly(poly, -0.1), 0.0, 1.5, mul(pick(rng, &pal.concrete), 0.85));
    let front = c.front_face(poly);
    // Saw-tooth roof lights running across the footprint.
    let axis = front.out;
    let (lo, hi) = bounds(poly);
    let span = hi.y - lo.y;
    let teeth = ((span / 5.0) as i32).max(1);
    for k in 0..teeth {
        let v0 = lo.y + k as f32 * (span / teeth as f32) + 0.6;
        let v1 = v0 + span / teeth as f32 - 1.2;
        let strip = clip_v(poly, v0, v1);
        if strip.len() < 3 {
            continue;
        }
        let inner = offset_poly(&strip, 0.8);
        if inner.len() < 3 {
            continue;
        }
        let top = squash(&inner, axis, 1.0 - 0.08);
        loft(g, f, Metal, &inner, &shift_poly(&top, Vec2::new(0.0, -(v1 - v0) * 0.46)), h, h + 2.2, mul(wall, 0.9));
        if coin(rng, 0.6 * (1.0 - c.wear)) {
            let lit = squash(&inner, axis, 1.0 - 0.5);
            extrude(g, f, Glow, &shift_poly(&lit, Vec2::new(0.0, (v1 - v0) * 0.2)), h + 0.6, h + 1.6, mul(c.style.window_color(0), 0.6));
        }
    }
    // Loading dock and doors on the front.
    let doors = ((front.len / 7.0) as i32).max(1);
    // Loading dock: as deep as the forecourt allows, shortened until it fits.
    let dock_d = (3.0f32).min(c.reach_out(&front) - 0.3);
    let mut dock_half = front.len * 0.425;
    while dock_half > 2.0 && !(c.inside_local(front.at(-dock_half, dock_d)) && c.inside_local(front.at(dock_half, dock_d))) {
        dock_half -= 0.5;
    }
    let docked = dock_d > 0.8 && dock_half > 2.0;
    // [r41-industry] Dock doors over the platform (sill at its deck, a
    // brush shelter, bumpers and a leveler each), drive-in doors past it.
    let door_paint = mul(pal.steel, 0.6);
    let mut on_dock: Vec<(f32, f32)> = Vec::new();
    for k in 0..doors {
        let t = -front.len * 0.5 + (k as f32 + 0.5) * (front.len / doors as f32);
        if docked && t.abs() + 1.7 < dock_half {
            dock_door(g, c, &front, t, 3.0, 3.2, door_paint, Dock { sill: 1.2, shelter: true, bollards: false, apron: 0.0 }, 21);
            on_dock.push((t, 3.0));
        } else {
            dock_door(g, c, &front, t, 4.0, 4.4, door_paint, Dock::DRIVE_IN, 21);
        }
    }
    if docked {
        loading_dock(g, c, &front, -dock_half, dock_half, dock_d, 1.2, &on_dock, mul(wall, 0.8));
    }
    for face in c.faces(poly) {
        if face.len > 5.0 {
            // On the front the band runs over the dock doors' heads and
            // shelters (up to ~5.1 m), not through them.
            band_windows(g, c, rng, &face, if face.is_front { 4.1 } else { 1.5 }, 1, 4.0);
            band_frame(g, c, &face, if face.is_front { 4.1 } else { 1.5 }, 1, 4.0, c.style.trim_color);
            grime(g, c, rng, &face, 1.5, h, 2.5);
            // [r41-industry] Panel joints, patched panels, rain streaks from
            // the roof edge, a service door and the meters on the sides.
            cladding(g, c, &face, 1.5, h, Panel, wall, 22);
            streaks(g, c, &face, h, (face.len / 5.0) as i32 + 1, Panel, wall, c.wear > 0.45, 23);
            // [r41-industry] A pressed coping on the wall head, block
            // courses in the plinth on the sides (Mid).
            if c.reach_out(&face) > 0.3 {
                g.lod(Lod::Mid, |g| face.bx(g, f, Metal, 0.0, h + 0.15, 0.06, Vec3::new(face.len + 0.24, 0.3, 0.24), mul(wall, 0.7)));
            }

            if !face.is_front && face.len > 10.0 {
                service_door(g, c, &face, face.len * 0.35, mul(pal.steel, 0.75), 24);
                fixture_services(g, c, &face, -face.len * 0.36, h, 25);
            }
        }
    }
    // [r41-industry] Block courses in the plinth on the sides (its faces
    // stand 0.1 m proud of the panels).
    for (i, face) in c.faces(&offset_poly(poly, -0.1)).iter().enumerate() {
        if !face.is_front && face.len > 5.0 {
            wall_dress(g, c, face, 0.0, 1.5, 1.5, WallMat::Stone, mul(pal.concrete(0), 0.85), 0x1B10 + i as u64);
        }
    }
    // Chimneys, tanks and pipes.
    for _ in 0..rng.random_range(1..=3) {
        if let Some(p) = c.random_inside(rng, 4.0) {
            chimney(g, f, p, 1.2, h, rng.random_range(6.0..16.0), mul(pal.steel, 0.7), pal.aviation_light);
        }
    }
    let back = c.faces(poly).into_iter().filter(|x| !x.is_front).max_by(|a, b| a.len.total_cmp(&b.len));
    if let Some(back) = back {
        for k in 0..rng.random_range(0..3) {
            let p = back.at(-back.len * 0.3 + k as f32 * back.len * 0.3, 2.5);
            if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 2.2 {
                let (s, col) = if rng.random_bool(0.5) { (Rust, pal.rust) } else { (Metal, pick(rng, &pal.metal_paint)) };
            tank_vertical(g, f, p, 1.8, 0.0, rng.random_range(4.0..8.0), s, col);
            }
        }
        // Pipe runs along the back wall with elbows down to the ground.
        for k in 0..rng.random_range(1..4) {
            let y = h * (0.35 + 0.18 * k as f32);
            let a = back.at(-back.len * 0.45, 0.35);
            let b = back.at(back.len * 0.45, 0.35);
            let e = back.at(back.len * 0.45, 1.5);
            pipe_run(g, f, &[Vec3::new(a.x, y, a.y), Vec3::new(b.x, y, b.y), Vec3::new(e.x, y, e.y), Vec3::new(e.x, 0.5, e.y)], 0.18, mul(pal.steel, 0.8));
        }
    }
    // Conveyor bridge to an annex when there is room.
    let annex_p = Vec2::new(hi.x - 4.0, (lo.y + hi.y) * 0.5);
    if c.inside_local(annex_p + Vec2::new(3.5, 3.5)) && c.inside_local(annex_p + Vec2::new(3.5, -3.5)) && hi.x - lo.x > 20.0 {
        let annex = fit_inside(c, &rect(hi.x - 1.0, annex_p.y, 3.5, 4.5));
        extrude(g, f, Metal, &annex, 0.0, h * 0.6, mul(wall, 0.9));
        let a = f.at(hi.x - 6.0, h * 0.5, annex_p.y);
        let b = f.at(hi.x - 1.0, h * 0.5, annex_p.y);
        g.part(Metal).boxed(a.lerp(b, 0.5), Vec3::new(a.distance(b), 2.0, 2.0), f.yaw(), rgba(mul(wall, 0.85)));
    }
    if coin(rng, c.rules.sign_chance) {
        sign_board(g, c, rng, &front, -front.len * 0.25, h - 1.5, (front.len * 0.35).min(10.0), 1.1);
    }
    // Yard: trucks at the docks, floodlights, fence at the sides.
    for k in 0..doors.min(3) {
        if !rng.random_bool(0.5) {
            continue;
        }
        let t = -front.len * 0.5 + (k as f32 + 0.5) * (front.len / doors as f32);
        let p = front.at(t, if docked { 6.4 + dock_d } else { 7.5 });
        if vehicle_fits(c, p, front.yaw() + std::f32::consts::FRAC_PI_2, Vehicle::Truck) {
            let col = pick(rng, &pal.car_colors);
            vehicle(g, f, pal, rng, p, 0.0, front.yaw() + std::f32::consts::FRAC_PI_2, Vehicle::Truck, col);
        }
    }
    floodlight(g, c, front.at(-front.len * 0.45, 4.0), 9.0);
    floodlight(g, c, front.at(front.len * 0.45, 4.0), 9.0);
    let yard = offset_poly(&c.lot_poly, 0.4);
    for face in c.faces(&yard) {
        if !face.is_front {
            fence(g, c, face.a, face.b, 2.4, true);
        }
    }
}

/// Part of a lot-local polygon between two `v` values.
pub(super) fn clip_v(poly: &[Vec2], v0: f32, v1: f32) -> Vec<Vec2> {
    use nd_sim::zoning::clip_halfplane;
    let a = clip_halfplane(poly, Vec2::new(0.0, v0), Vec2::new(0.0, 1.0));
    clip_halfplane(&a, Vec2::new(0.0, v1), Vec2::new(0.0, -1.0))
}

// ── tank farm ────────────────────────────────────────────────────────────────

pub fn tank_farm(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.5, Asphalt, mul(pal.asphalt, 1.6));
    let bund = offset_poly(&yard, 2.0);
    parapet(g, c, &bund, 0.0, 1.0, 0.4, Concrete, mul(pick(rng, &pal.concrete), 0.9));
    let front = c.front_face(&yard);
    // Tanks on a jittered grid.
    let (lo, hi) = bounds(&offset_poly(&bund, 3.0));
    let r = ((hi.x - lo.x).min(hi.y - lo.y) * 0.18).clamp(2.5, 6.0);
    let mut tanks: Vec<(Vec2, f32)> = Vec::new();
    let mut tries = 0;
    while tanks.len() < 7 && tries < 60 {
        tries += 1;
        let p = Vec2::new(rng.random_range(lo.x..=hi.x), rng.random_range(lo.y..=hi.y));
        let rr = r * rng.random_range(0.7..1.0);
        if !nd_sim::zoning::point_in_polygon(p, &offset_poly(&bund, rr + 0.5)) || distance_to_boundary(p, &c.lot_poly) < rr + 1.2 {
            continue;
        }
        if tanks.iter().any(|(q, qr)| q.distance(p) < rr + qr + 1.5) {
            continue;
        }
        let h = rng.random_range(5.0..12.0);
        let rusty = coin(rng, 0.3 + 0.6 * c.wear);
        let (ts, tc) = if rusty { (Rust, pal.rust) } else { (Metal, pick(rng, &pal.metal_paint)) };
        tank_vertical(g, f, p, rr, 0.0, h, ts, tc);
        // [r41-industry] Foundation ring, seams, wind girder, runs down
        // the shell, a spiral stair (a caged ladder on a small tank), the
        // roof rail, a valve at the foot.
        let top = tank_dress(g, c, p, rr, h, ts, tc, front.out, 61);
        let w = f.to_world(p.x, p.y);
        aviation_light(g, pal, Vec3::new(w.x, top + 0.3, w.y), 0.3);
        tanks.push((p, rr));
    }
    // Pipe runs linking tank tops and running to a manifold by the gate.
    for w in tanks.windows(2) {
        let (a, ra) = w[0];
        let (b, _) = w[1];
        // Dog-leg between the tanks when the elbows are on the lot, else straight.
        let (e1, e2) = (Vec2::new(a.x, (a.y + b.y) * 0.5), Vec2::new(b.x, (a.y + b.y) * 0.5));
        if c.inside_local(e1) && c.inside_local(e2) && distance_to_boundary(e1, &c.lot_poly) > 0.5 && distance_to_boundary(e2, &c.lot_poly) > 0.5 {
            pipe_run(g, f, &[Vec3::new(a.x, 1.2, a.y + ra), Vec3::new(e1.x, 1.2, e1.y), Vec3::new(e2.x, 1.2, e2.y), Vec3::new(b.x, 1.2, b.y)], 0.22, mul(pal.steel, 0.8));
        } else {
            pipe_run(g, f, &[Vec3::new(a.x, 1.2, a.y), Vec3::new(b.x, 1.2, b.y)], 0.22, mul(pal.steel, 0.8));
        }
    }
    let manifold = front.at(front.len * 0.3, 4.0);
    if poly_inside(c, &rect(manifold.x + 1.2, manifold.y + 0.5, 1.8, 0.8)) {
        for k in 0..4 {
            let p = manifold + Vec2::new(k as f32 * 0.8, 0.0);
            f.bx(g, Metal, p.x, 0.8, p.y, Vec3::new(0.3, 1.6, 0.3), mul(pal.steel, 0.8));
            f.bx(g, Matte, p.x, 1.4, p.y, Vec3::new(0.5, 0.15, 0.5), mul(pal.warning_light, 0.3));
        }
        f.bx(g, Metal, manifold.x + 1.2, 0.4, manifold.y + 1.0, Vec3::new(3.6, 0.3, 0.3), mul(pal.steel, 0.8));
    }
    // Pump house and flare stack.
    let ph = front.at(-front.len * 0.3, 5.0);
    if c.inside_local(ph) {
        let house = fit_inside(c, &rect(ph.x, ph.y, 3.0, 2.5));
        let _ = pick(rng, &pal.metal_paint);
        // [r41-industry] A brick or block pump house with its windows set
        // in, a coping and its services (`works_hut`).
        let brick = h01(c, 68, 0) < 0.5;
        let (wall, col) = if brick { (WallMat::Brick, mul(hpick(c, 69, &pal.brick), 0.9)) } else { (WallMat::Concrete, mul(pal.concrete(1), 0.95)) };
        let hh = works_hut(g, c, &house, 1, 3.4, wall, col, &WinLook::works(mul(DARK, 1.4)), 67);
        vent_stack(g, f, ph, hh, 0.3, 1.5, mul(pal.steel, 0.7));
    }
    if let Some((p, rr)) = tanks.last() {
        let flare = *p + Vec2::new(rr + 3.0, 0.0);
        if c.inside_local(flare) {
            chimney(g, f, flare, 0.5, 0.0, 18.0, mul(pal.steel, 0.75), mul(pal.warning_light, 1.2));
            let w = f.to_world(flare.x, flare.y);
            g.part(Glow).boxed(Vec3::new(w.x, 18.9, w.y), Vec3::new(0.9, 1.6, 0.9), 0.0, rgba([3.0, 1.4, 0.3]));
        }
    }
    // [r41-industry] Oil soaked into the yard by the manifold and the pump
    // house, a gatehouse with its barrier at the gate.
    for k in 0..4u64 {
        let p = front.at((h01(c, 62, k) - 0.5) * front.len * 0.7, -3.0 - 6.0 * h01(c, 63, k));
        oil_stain(g, c, p, 0.8 + 1.6 * h01(c, 64, k), 0.04 + 0.0017 * k as f32, 65 + k);
    }
    // The hut stands 3 m along from the gate's floodlight (its 3 m wide
    // footprint 1.5 m clear of the pole); its paint is a hash pick.
    gatehouse(g, c, front.at(-front.len * 0.4 + 3.0, -2.2), 4.0, mul(hpick(c, 66, &pal.panel), 0.95));
    // Fence, floodlights, hazard signs.
    fence_lot(g, c, &yard, 2.4, true);
    for p in [front.at(-front.len * 0.4, -1.5), front.at(front.len * 0.4, -1.5)] {
        if c.inside_local(p) {
            floodlight(g, c, p, 10.0);
        }
    }
    for k in 0..3 {
        front.decal(g, f, Glow, -front.len * 0.3 + k as f32 * front.len * 0.3, 1.6, -0.1, 0.6, 0.6, pal.warning_light);
    }
}

// ── datacentre ───────────────────────────────────────────────────────────────

pub fn datacenter(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let h = (c.floors as f32 * c.fh()).clamp(9.0, 18.0);
    let panel = pick(rng, &pal.panel);
    let yard = yard(g, c, 0.5, Asphalt, mul(pal.asphalt, 1.5));
    // Main hall: windowless panel box, set back behind the security yard.
    let hall = offset_poly(&c.poly, 1.5);
    let hall = shift_poly(&hall, Vec2::new(0.0, 2.0));
    let hall = fit_inside(c, &hall);
    extrude(g, f, Panel, &hall, 0.0, h, panel);
    extrude(g, f, Concrete, &offset_poly(&hall, -0.15), 0.0, 1.0, mul(pick(rng, &pal.concrete), 0.8));
    cornice(g, c, &hall, h - 0.4, 0.8, 0.3, Panel, mul(panel, 0.8));
    // Vertical seam fins and a cold status strip along the roof edge.
    for face in c.faces(&hall) {
        if face.len < 4.0 {
            continue;
        }
        let n = (face.len / 6.0).floor() as i32;
        for k in 1..n {
            let t = -face.len * 0.5 + k as f32 * (face.len / n as f32);
            face.bx(g, f, Matte, t, h * 0.5, 0.08, Vec3::new(0.25, h - 1.2, 0.16), mul(panel, 0.6));
        }
        face.decal(g, f, Glow, 0.0, h - 0.9, 0.05, face.len * 0.96, 0.08, mul([0.5, 1.3, 2.2], 0.6));
        // Louvre bands low down. [r41-industry] Set in a frame with a
        // mullion every 3 m and the blades across (Mid), so the intake
        // reads as a grille, not a painted stripe.
        face.decal(g, f, Matte, 0.0, 2.2, 0.06, face.len * 0.9, 1.0, mul(panel, 0.5));
        ribbon_frame(g, c, &face, 2.2, face.len * 0.9, 1.0, mul(panel, 0.75));
        g.lod(Lod::Mid, |g| {
            for k in 0..4 {
                face.decal(g, f, Matte, 0.0, 1.85 + k as f32 * 0.24, 0.067, face.len * 0.9, 0.06, mul(panel, 0.85));
            }
        });
        // [r41-industry] Panel joints and a replaced panel, rain runs from
        // the cornice, a fire exit and the meters on the blind sides.
        cladding(g, c, &face, 1.0, h - 0.4, Panel, panel, 161);
        streaks(g, c, &face, h - 0.8, (face.len / 7.0) as i32 + 1, Panel, panel, false, 162);
        if !face.is_front && face.len > 10.0 {
            service_door(g, c, &face, face.len * 0.2, mul(panel, 0.75), 163);
            fixture_services(g, c, &face, -face.len * 0.2, 4.5, 164);
        }
    }
    // [r41-industry] The plant screen: a louvred wall standing back from
    // the roof's edge around the chillers (base: the stepped top of a
    // real data hall), its blades (Mid).
    let screen = offset_poly(&hall, 1.2);
    if screen.len() >= 3 && nd_sim::zoning::polygon_area(&screen).abs() > 120.0 {
        let sc = mul(panel, 0.72);
        for (i, face) in c.faces(&screen).iter().enumerate() {
            if face.len < 2.0 {
                continue;
            }
            // Ends staggered by face so two never share a plane.
            let over = 0.06 + 0.004 * (i % 2) as f32;
            face.bx(g, f, Panel, 0.0, h + 1.5, 0.06, Vec3::new(face.len + over, 3.0, 0.12), sc);
            g.lod(Lod::Mid, |g| {
                for k in 0..6 {
                    face.decal(g, f, Matte, 0.0, h + 0.4 + k as f32 * 0.45, 0.124, face.len - 0.1, 0.07, mul(sc, 0.6));
                }
            });
        }
    }
    // Roof plant: rows of chillers. [pt-visual] A high-end data center
    // keeps one row of chillers along the front and covers the rest of the
    // roof in solar panels.
    let solar = c.tier == nd_sim::Tier::High && nd_sim::zoning::polygon_area(&hall).abs() > 400.0;
    let (lo, hi) = bounds(&offset_poly(&hall, 3.0));
    let rows = if solar { 1 } else { ((hi.y - lo.y) / 6.0).floor().max(1.0) as i32 };
    let cols = ((hi.x - lo.x) / 5.0).floor().max(1.0) as i32;
    for r in 0..rows {
        for col in 0..cols {
            let p = Vec2::new(lo.x + (col as f32 + 0.5) * (hi.x - lo.x) / cols as f32, lo.y + (r as f32 + 0.5) * (hi.y - lo.y) / rows as f32);
            if nd_sim::zoning::point_in_polygon(p, &offset_poly(&hall, 2.5)) && distance_to_boundary(p, &hall) > 2.2 {
                let p = if solar { Vec2::new(p.x, lo.y + 1.5) } else { p };
                chiller(g, c, p, h, 4.0, 2.0, 0.0, mul(pal.steel, 0.9));
            }
        }
    }
    if solar {
        let (blo, bhi) = bounds(&hall);
        let back = [Vec2::new(blo.x, lo.y + 4.0), Vec2::new(bhi.x, lo.y + 4.0), Vec2::new(bhi.x, bhi.y), Vec2::new(blo.x, bhi.y)];
        let roof: Vec<Vec2> = back.iter().map(|q| clamp_into(&hall, *q)).collect();
        solar_roof(g, c, &roof, h);
    }
    let hc = poly_center(&hall);
    let roof = offset_poly(&hall, 2.0);
    let mast_p = roof.iter().copied().max_by(|a, b| (a.y + a.x * 0.3).total_cmp(&(b.y + b.x * 0.3))).unwrap_or(hc);
    let dish_p = roof.iter().copied().max_by(|a, b| (a.y - a.x * 0.3).total_cmp(&(b.y - b.x * 0.3))).unwrap_or(hc);
    antenna_mast(g, c, mast_p.lerp(hc, 0.1), h, 8.0);
    if dish_p.distance(mast_p) > 3.0 {
        dish(g, f, dish_p.lerp(hc, 0.1), h, 1.4, pal.steel);
    }
    // Generator yard beside the hall.
    let front = c.front_face(&c.lot_poly);
    let gen_p = Vec2::new(lo.x - 5.0, (lo.y + hi.y) * 0.5);
    if poly_inside(c, &rect(gen_p.x, gen_p.y + 1.0, 3.4, 7.2)) && poly_inside(c, &rect(gen_p.x, gen_p.y + 8.0, 1.3, 3.2)) {
        for k in 0..3 {
            let p = gen_p + Vec2::new(0.0, (k as f32 - 1.0) * 3.4);
            f.bx(g, Metal, p.x, 1.3, p.y, Vec3::new(4.5, 2.6, 2.2), mul(pick(rng, &pal.metal_paint), 1.0));
            vent_stack(g, f, p + Vec2::new(1.6, 0.0), 2.6, 0.2, 1.4, mul(pal.steel, 0.6));
        }
        let pen = rect(gen_p.x, gen_p.y, 3.2, 6.0);
        fence_poly(g, c, &pen, 2.2, None, false);
        // diesel tank
        tank_horizontal(g, f, gen_p + Vec2::new(0.0, 8.0), std::f32::consts::FRAC_PI_2, 6.0, 1.1, 1.6, pick(rng, &pal.metal_paint));
    }
    // Security: perimeter fence, gatehouse, bollards, floodlights, cameras.
    fence_lot(g, c, &yard, 2.6, true);
    let gate = front.at(front.len * 0.3, -2.8);
    if c.inside_local(gate) {
        let house = fit_inside(c, &rect(gate.x, gate.y, 1.6, 1.4));
        extrude(g, f, Panel, &house, 0.0, 3.0, mul(panel, 0.9));
        curtain_lights(g, c, rng, &house, 1.0, 1, 1.6);
        let hf = c.front_face(&house);
        if c.inside_local(hf.at(2.6, 0.0)) && c.inside_local(hf.at(2.6, -3.2)) {
            hf.bx(g, f, Matte, 2.6, 0.5, 0.0, Vec3::new(0.2, 1.0, 0.2), pal.steel);
            hf.bx(g, f, Matte, 2.6, 1.0, -1.5, Vec3::new(0.1, 0.1, 3.2), mul(pal.warning_light, 0.4));
        }
    }
    bollards(g, c, &front, 6, -1.4);
    for p in [front.at(-front.len * 0.42, -1.5), front.at(front.len * 0.42, -1.5)] {
        if c.inside_local(p) {
            floodlight(g, c, p, 9.0);
        }
    }
    // Lit logo high on the front face of the hall.
    let hf = c.front_face(&hall);
    sign_board(g, c, rng, &hf, hf.len * 0.2, h - 2.5, (hf.len * 0.3).min(8.0), 1.2);
    entrance(g, c, rng, &hf, -hf.len * 0.3, 2.0, 2.8);
}

// ── container depot ──────────────────────────────────────────────────────────

pub fn depot(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.5, Asphalt, mul(pal.asphalt, 1.5));
    let front = c.front_face(&yard);
    let (lo, hi) = bounds(&c.poly);
    // Warehouse along the back of the parcel with docks facing the yard.
    let depth = ((hi.y - lo.y) * 0.4).clamp(8.0, 22.0);
    let shed = clip_v(&c.poly, hi.y - depth, hi.y);
    let shed = fit_inside(c, &shed);
    let h = 9.0;
    let panel = pick(rng, &pal.panel);
    if shed.len() >= 3 {
        extrude(g, f, Panel, &shed, 0.0, h, panel);
        extrude(g, f, Concrete, &offset_poly(&shed, -0.1), 0.0, 1.3, mul(pick(rng, &pal.concrete), 0.85));
        cornice(g, c, &shed, h - 0.3, 0.6, 0.2, Panel, mul(panel, 0.8));
        let dock = c.front_face(&shed);
        let docks = ((dock.len / 5.0) as i32).max(1);
        // [r41-industry] A raised dock along the shed's yard face: dock
        // doors with shelters, bumpers and levelers, steps at the end.
        let dock_d = (2.4f32).min(c.reach_out(&dock) - 0.3);
        let raised = dock_d > 1.2;
        let mut bays: Vec<(f32, f32)> = Vec::new();
        for k in 0..docks {
            let t = -dock.len * 0.5 + (k as f32 + 0.5) * (dock.len / docks as f32);
            let d = if raised { Dock { sill: 1.2, shelter: true, bollards: false, apron: 0.0 } } else { Dock::DRIVE_IN };
            dock_door(g, c, &dock, t, 3.0, if raised { 3.0 } else { 4.0 }, mul(pal.steel, 0.65), d, 31);
            bays.push((t, 3.0));
            if !raised {
                f.bx(g, Matte, dock.at(t, 0.3).x, 1.1, dock.at(t, 0.3).y, Vec3::new(1.2, 0.5, 0.4), DARK);
            }
            if rng.random_bool(0.5) {
                let p = dock.at(t, 6.0 + if raised { dock_d } else { 0.0 });
                if vehicle_fits(c, p, dock.yaw() + std::f32::consts::FRAC_PI_2, Vehicle::Truck) {
                    let col = pick(rng, &pal.car_colors);
                    vehicle(g, f, pal, rng, p, 0.0, dock.yaw() + std::f32::consts::FRAC_PI_2, Vehicle::Truck, col);
                }
            }
        }
        if raised {
            loading_dock(g, c, &dock, -dock.len * 0.46, dock.len * 0.46, dock_d, 1.2, &bays, mul(hpick(c, 37, &pal.concrete), 0.85));
        }
        canopy(g, c, &dock, 0.0, 5.0, dock.len * 0.95, 3.0, mul(panel, 0.85));
        sign_board(g, c, rng, &dock, 0.0, h - 1.2, (dock.len * 0.4).min(12.0), 1.3);
        roof_gear(g, c, rng, &shed, h, 0.5);
        flat_roof_kit(g, c, &shed, h, 32);
        for face in c.faces(&shed) {
            if !face.is_front && face.len > 6.0 {
                band_windows(g, c, rng, &face, 5.5, 1, 3.0);
                band_frame(g, c, &face, 5.5, 1, 3.0, c.style.trim_color);
            }
            if face.len > 5.0 {
                cladding(g, c, &face, 1.3, h - 0.7, Panel, panel, 33);
                streaks(g, c, &face, h - 0.7, (face.len / 6.0) as i32 + 1, Panel, panel, false, 34);
            }
            if !face.is_front && face.len > 10.0 {
                service_door(g, c, &face, -face.len * 0.3, mul(panel, 0.7), 35);
            }
        }
    }
    // Office block at one front corner.
    let office = fit_inside(c, &rect(lo.x + 5.0, lo.y + 5.0, 4.5, 4.0));
    if nd_sim::zoning::polygon_area(&office).abs() > 20.0 {
        extrude(g, f, Panel, &office, 0.0, 7.0, mul(panel, 0.95));
        for face in c.faces(&office) {
            band_windows(g, c, rng, &face, 0.0, 2, 3.5);
            band_frame(g, c, &face, 0.0, 2, 3.5, c.style.trim_color);
        }
        parapet(g, c, &office, 7.0, 0.5, 0.2, Panel, mul(panel, 0.8));
        let of = c.front_face(&office);
        entrance(g, c, rng, &of, 0.0, 1.6, 2.6);
    }
    // [r8] Lorry bays along the front, beside the office, where the real
    // lorries wait for the carrier.
    if c.real_boxes {
        // [r19-port2] (F15) Three loading bays, then depot bays for the
        // yard's own lorries where the row has room.
        bay_row(g, c, Vec2::new(lo.x + 11.0, lo.y + 0.8), Vec2::new(hi.x - 2.0, lo.y + 9.4), 3, 4, 0.03);
    }
    // Container rows in the yard with a gantry crane over them.
    let yard_lo = Vec2::new(lo.x + 1.0, lo.y + 10.0);
    let yard_hi = Vec2::new(hi.x - 1.0, hi.y - depth - 4.0);
    if yard_hi.x - yard_lo.x > 14.0 && yard_hi.y - yard_lo.y > 4.0 {
        let rows = ((yard_hi.y - yard_lo.y) / 3.6).floor() as i32;
        let cols = ((yard_hi.x - yard_lo.x) / 13.0).floor() as i32;
        for r in 0..rows {
            for col in 0..cols {
                let u = yard_lo.x + 6.5 + col as f32 * 13.0;
                let v = yard_lo.y + 1.5 + r as f32 * 3.6;
                if c.real_boxes {
                    // [K34] Real boxes stand here, three high at most.
                    let forty = c.inside_local(Vec2::new(u + CONTAINER_40 * 0.5, v)) && c.inside_local(Vec2::new(u - CONTAINER_40 * 0.5, v));
                    if forty || (c.inside_local(Vec2::new(u + CONTAINER_20 * 0.5, v)) && c.inside_local(Vec2::new(u - CONTAINER_20 * 0.5, v))) {
                        for k in 0..3 {
                            box_slot(g, c, u, v, 0.0, 0.0, k, forty);
                        }
                    }
                    continue;
                }
                if rng.random_bool(0.25) {
                    continue;
                }
                let stack = rng.random_range(1..=3);
                // [r25-flagsb] (PT30-15) Corner castings on corner castings:
                // a forty-footer on a forty-footer or on two twenty-footers
                // end to end, twenty-footers only on twenty-footers. (Each
                // tier picked its own length, so a forty-footer stood on one
                // twenty-footer, both ends in the air.)
                let room_forty = c.inside_local(Vec2::new(u + CONTAINER_40 * 0.5, v)) && c.inside_local(Vec2::new(u - CONTAINER_40 * 0.5, v));
                let mut on_forty = false;
                for k in 0..stack {
                    let forty = room_forty && (on_forty || rng.random_bool(0.7));
                    if !room_forty && (!c.inside_local(Vec2::new(u + CONTAINER_20 * 0.5, v)) || !c.inside_local(Vec2::new(u - CONTAINER_20 * 0.5, v))) {
                        break;
                    }
                    // [r4] (K33) The standard box, in a line's colors.
                    let y = k as f32 * CONTAINER_H;
                    if forty || !room_forty {
                        // (A place too short for a forty-footer: twenties, one on one.)
                        let line = shipping_line(rng.random());
                        iso_container(g, c, rng, u, v, 0.0, forty, y, line, BoxLook::Dry);
                        on_forty = forty;
                    } else {
                        for side in [-1.0, 1.0] {
                            let line = shipping_line(rng.random());
                            iso_container(g, c, rng, u + side * TWENTY_SHIFT, v, 0.0, false, y, line, BoxLook::Dry);
                        }
                    }
                }
            }
        }
        // [sc-buildings] 14 m: one over three needs 12.2 m under the
        // spreader (four high-cube boxes and clearance; RTG / RMG data
        // sheets); at 11 m a box could not pass over a three-high stack.
        gantry_crane(g, c, (yard_lo.x + yard_hi.x) * 0.5, yard_lo.y - 1.0, yard_hi.y + 1.0, 14.0);
    }
    // Perimeter, gate, lights.
    fence_lot(g, c, &yard, 2.6, true);
    for p in [front.at(-front.len * 0.42, -2.0), front.at(front.len * 0.42, -2.0), Vec2::new(lo.x + 2.0, hi.y - depth - 2.0), Vec2::new(hi.x - 2.0, hi.y - depth - 2.0)] {
        if c.inside_local(p) {
            floodlight(g, c, p, 12.0);
        }
    }
    // Lane markings in the yard: painted lines, one quad each.
    for k in 0..3 {
        let t = -front.len * 0.3 + k as f32 * front.len * 0.3;
        let p = front.at(t, -5.0);
        if c.inside_local(front.at(t, -1.0)) && c.inside_local(front.at(t, -9.0)) {
            f.flat(g, Paint, p.x, 0.06, p.y, 0.15, 8.0, front.yaw(), mul(pal.lane_marker, 0.5));
        }
    }
}

// ── industry sub-zones ───────────────────────────────────────────────────────
//
// The looks of the industry kinds (`nd_sim::industry`): farms, oil fields,
// refineries, container yards, fish processing and truck lots. Each is
// forced by the business on the lot (see `choose_style`).

/// Strips of a polygon across `v`, `width` wide with `gap` between them.
fn bands(poly: &[Vec2], width: f32, gap: f32) -> Vec<Vec<Vec2>> {
    let (lo, hi) = bounds(poly);
    let mut out = Vec::new();
    let mut v = lo.y;
    while v < hi.y && out.len() < 40 {
        let strip = clip_v(poly, v, (v + width).min(hi.y));
        if strip.len() >= 3 && nd_sim::zoning::polygon_area(&strip).abs() > 2.0 {
            out.push(strip);
        }
        v += width + gap;
    }
    out
}

/// A pitched-roof shed: walls, a gable roof and a door on its front.
pub(super) fn shed(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], h: f32, wall: [f32; 3], s: crate::surface::Surface) {
    let f = &c.frame;
    extrude(g, f, s, poly, 0.0, h, wall);
    gable_roof(g, c, poly, h, (inradius(poly) * 0.45).clamp(1.0, 3.5), mul(wall, 0.7));
    let front = c.front_face(poly);
    if front.len > 4.0 {
        dock_door(g, c, &front, 0.0, (front.len * 0.35).min(4.0), (h - 0.6).min(4.0), mul(c.palette.steel, 0.6), Dock::PLAIN, 113);
    }
    // [r41-industry] Sheet laps and replaced sheets, rust and rain runs,
    // roof lights and vents on the ridge, gutters along the eaves.
    let rusty = matches!(s, crate::surface::Surface::WornMetal | crate::surface::Surface::Rust);
    for (i, face) in c.faces(poly).iter().enumerate() {
        cladding(g, c, face, 0.0, h, s, wall, 0x5ED0 + i as u64);
        streaks(g, c, face, h, (face.len / 4.0) as i32 + 1, s, wall, rusty, 0x5ED8 + i as u64);
    }
    gable_roof_kit(g, c, poly, h, (inradius(poly) * 0.45).clamp(1.0, 3.5), mul(wall, 0.7), 0x5EE0);
    for face in [front, c.faces(poly).into_iter().find(|f| f.out.dot(front.out) < -0.9).unwrap_or(front)] {
        eaves_gutter(g, c, &face, h, mul(wall, 0.6));
    }
    let _ = rng;
}

// ── farm ─────────────────────────────────────────────────────────────────────

/// Fields in rows behind a barn, a farmhouse, silos and a greenhouse.
pub fn farmstead(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lot = offset_poly(&c.lot_poly, 0.4);
    ground(g, f, Dirt, &lot, 0.02, mix(pal.dirt, pal.foliage_dry, 0.3));
    let (lo, hi) = bounds(&lot);
    let depth = hi.y - lo.y;
    // The farmyard along the front, the fields behind.
    let yard_d = (depth * 0.38).clamp(8.0, 18.0);
    let fields = clip_v(&lot, lo.y + yard_d, hi.y);
    let crop = if coin(rng, 0.5) { pal.foliage } else { mix(pal.foliage, pal.foliage_dry, 0.5) };
    for (i, strip) in bands(&fields, 2.2, 0.9).iter().enumerate() {
        let col = if i % 2 == 0 { mul(crop, 0.9 + 0.1 * (i % 3) as f32) } else { mul(crop, 0.75) };
        ground(g, f, Foliage, strip, 0.08, col);
    }
    // A hedge or fence on the field margin.
    let margin = c.faces(&fields);
    for face in margin.iter().filter(|fc| !fc.is_front && fc.len > 6.0).take(3) {
        if coin(rng, 0.6) {
            hedge(g, c, face.at(-face.len * 0.45, 0.6), face.at(face.len * 0.45, 0.6), 1.2, 0.8, mul(pal.foliage, 0.7));
        }
    }
    let front = c.front_face(&lot);
    // Barn.
    let barn_c = front.at(-front.len * 0.18, -yard_d * 0.5);
    let barn = fit_inside(c, &rect(barn_c.x, barn_c.y, (front.len * 0.18).clamp(3.0, 8.0), (yard_d * 0.32).clamp(2.5, 5.0)));
    if nd_sim::zoning::polygon_area(&barn).abs() > 12.0 {
        let red = mix([0.45, 0.12, 0.08], pick(rng, &pal.metal_paint), 0.3);
        shed(g, c, rng, &barn, 4.5, red, Wood);
        barn_dress(g, c, &barn, 4.5, red);
        // [r41-industry] Board-and-batten: the boards' lines (Mid) and the
        // grayed, replaced boards (base), so the barn reads as timber
        // (`barn_dress` has drawn its rain runs).
        for (i, face) in c.faces(&barn).iter().enumerate() {
            wall_dress(g, c, face, 0.0, 4.5, 4.5, WallMat::Timber, red, 0xBA2E + i as u64 * 7);
        }
    }
    // Silos beside it.
    let silos = rng.random_range(1..=3);
    for k in 0..silos {
        let p = front.at(front.len * (0.05 + 0.1 * k as f32), -yard_d * 0.55);
        let r = 1.8;
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > r + 0.6 {
            let h = rng.random_range(8.0..13.0);
            tank_vertical(g, f, p, r, 0.0, h, Metal, mul(pal.steel, 1.1));
            let w = f.to_world(p.x, p.y);
            g.part(Metal).cylinder(w, r * 1.02, 0.25, h + 1.0, h + 2.4, 12, rgba(mul(pal.steel, 0.9)));
            // [r41-industry] A caged ladder up the silo, runs down its
            // side, the auger chute from its top.
            tank_ladder(g, c, p, r, 0.0, h + 1.0, Vec2::new(0.0, -1.0), mul(pal.steel, 0.7));
            tank_dress_runs(g, c, p, r, h, Metal, mul(pal.steel, 1.1), 101 + k as u64);
            g.lod(crate::surface::Lod::Mid, |g| {
                let a = f.at2(p + Vec2::new(r * 0.6, 0.0), h + 1.6);
                let b = f.at2(p + Vec2::new(r + 2.2, 0.4), 2.2);
                if c.inside_local(p + Vec2::new(r + 2.2, 0.4)) {
                    g.part(Metal).tube(a, b, 0.14, 6, rgba(mul(pal.steel, 0.8)));
                }
            });
        }
    }
    // Greenhouse at the far end of the yard.
    let gh_c = front.at(front.len * 0.32, -yard_d * 0.5);
    let gh = fit_inside(c, &rect(gh_c.x, gh_c.y, (front.len * 0.12).clamp(2.0, 6.0), (yard_d * 0.3).clamp(2.0, 4.5)));
    if nd_sim::zoning::polygon_area(&gh).abs() > 8.0 {
        extrude(g, f, Glass, &gh, 0.0, 2.6, mul(pick(rng, &pal.glass), 1.1));
        gable_roof(g, c, &gh, 2.6, 1.2, mul(pick(rng, &pal.glass), 1.2));
        // [r41-industry] The glasshouse's white bars every 0.8 m and its
        // eaves rail (Mid): it reads as a glasshouse, not a glass box.
        g.lod(Lod::Mid, |g| {
            for face in c.faces(&gh) {
                let n = ((face.len / 0.8) as i32).clamp(1, 30);
                for k in 0..=n {
                    let t = -face.len * 0.5 + face.len * k as f32 / n as f32;
                    face.bx(g, f, Matte, t.clamp(-face.len * 0.5 + 0.03, face.len * 0.5 - 0.03), 1.3, 0.02, Vec3::new(0.05, 2.6, 0.04), [0.86, 0.87, 0.85]);
                }
                face.bx(g, f, Matte, 0.0, 2.55, 0.03, Vec3::new(face.len, 0.1, 0.06), [0.86, 0.87, 0.85]);
                face.bx(g, f, Concrete, 0.0, 0.2, 0.04, Vec3::new(face.len, 0.4, 0.08), mix(hpick(c, 0x6E, &pal.brick), [0.5, 0.5, 0.48], 0.3));
            }
        });
        ground(g, f, Foliage, &offset_poly(&gh, 0.4), 0.1, pal.foliage);
    }
    // A tractor (a van will do at this scale) and a water trough.
    let t = front.at(-front.len * 0.4, -3.5);
    if vehicle_fits(c, t, front.yaw(), Vehicle::Van) {
        vehicle(g, f, pal, rng, t, 0.0, front.yaw(), Vehicle::Van, mix([0.2, 0.45, 0.15], pal.foliage, 0.2));
    }
    water_tank(g, f, front.at(front.len * 0.2, -2.5), 0.0, 0.8, 1.2, Metal, mul(pal.steel, 0.8));
    farmyard(g, c, &front, yard_d, &lot);
    // Low fence along the road.
    if front.len > 6.0 {
        fence(g, c, front.at(-front.len * 0.48, -0.3), front.at(-front.len * 0.05, -0.3), 1.1, false);
    }
}

/// [r41-industry] A barn's front: a pair of sliding doors on a track with
/// braced boards, a hayloft door over them, white trim at the corners and
/// a vented cupola on the ridge; weathered boards down the walls.
fn barn_dress(g: &mut Geometry, c: &Ctx, barn: &[Vec2], h: f32, red: [f32; 3]) {
    let f = &c.frame;
    let front = c.front_face(barn);
    if front.len < 4.0 {
        return;
    }
    let white = [0.82, 0.8, 0.74];
    let dw = (front.len * 0.35).min(4.0);
    for face in c.faces(barn) {
        streaks(g, c, &face, h, (face.len / 2.5) as i32 + 1, Wood, red, false, 111);
    }
    g.lod(crate::surface::Lod::Mid, |g| {
        // The door track and the trim boards around the doors.
        front.bx(g, f, Matte, 0.0, (h - 0.6).min(4.0) + 0.12, 0.12, Vec3::new(dw * 2.0 + 0.4, 0.12, 0.1), CHARCOAL);
        for s in [-1.0f32, 1.0] {
            front.decal(g, f, Matte, s * dw * 0.5, (h - 0.6).min(4.0) * 0.5, 0.071, 0.14, (h - 0.6).min(4.0), white);
            front.decal(g, f, Matte, s * (front.len * 0.5 - 0.08), h * 0.5, 0.012, 0.16, h, white);
        }
        // The hayloft door up each gable end (the short faces under the
        // ridge's ends; the front is an eave): a framed door standing
        // proud of the gable, which leans in from the 0.4 m overhang at
        // the eave to the wall line at the ridge (`kit::gable_roof`).
        let rise = (inradius(barn) * 0.45).clamp(1.0, 3.5);
        if super::kit::rectangular_enough(barn, front.out) {
            for face in c.faces(barn) {
                if face.out.dot(front.out).abs() > 0.5 || face.len < 3.0 {
                    continue;
                }
                let dh = (rise * 0.5).min(1.4);
                let yb = h + 0.15;
                let half_top = (face.len * 0.5 + 0.4) * (1.0 - (yb + dh - h) / rise);
                let dw = (half_top * 2.0 - 0.4).min(1.3);
                if dw < 0.6 {
                    continue;
                }
                let proud = 0.4 * (1.0 - 0.15 / rise) + 0.06;
                face.bx(g, f, Matte, 0.0, yb + dh * 0.5, proud * 0.5, Vec3::new(dw + 0.2, dh + 0.2, proud), white);
                face.bx(g, f, Wood, 0.0, yb + dh * 0.5, proud * 0.5 + 0.02, Vec3::new(dw, dh, proud), mul(red, 0.8));
            }
        }
        // The cupola on the ridge.
        let ctr = poly_center(barn);
        let ridge = h + rise;
        f.bx(g, Wood, ctr.x, ridge + 0.35, ctr.y, Vec3::new(1.1, 0.9, 1.1), white);
        let w = f.to_world(ctr.x, ctr.y);
        g.part(Metal).cylinder(w, 0.85, 0.05, ridge + 0.8, ridge + 1.5, 4, rgba(mul(red, 0.6)));
    });
    g.lod(crate::surface::Lod::Near, |g| {
        // Braces: a white X on each leaf.
        let dh = (h - 0.6).min(4.0);
        for s in [-1.0f32, 1.0] {
            let tc = s * dw * 0.25;
            for (a, b) in [((-1.0f32, -1.0f32), (1.0f32, 1.0f32)), ((-1.0, 1.0), (1.0, -1.0))] {
                let pa = f.at2(front.at(tc + a.0 * dw * 0.22, 0.083), dh * 0.5 + a.1 * dh * 0.42);
                let pb = f.at2(front.at(tc + b.0 * dw * 0.22, 0.083), dh * 0.5 + b.1 * dh * 0.42);
                flat_bar(g.part(Matte), pa, pb, 0.13, f.dir3(front.out), white);
            }
        }
    });
}

/// [r41-industry] The farmyard: a dirt track from the gate through the
/// yard to the fields, round bales stacked by the barn, a muck heap, a
/// trough, a trailer, and post-and-wire fencing along the field margin.
fn farmyard(g: &mut Geometry, c: &Ctx, front: &Face, yard_d: f32, lot: &[Vec2]) {
    let f = &c.frame;
    let pal = c.palette;
    let a = front.at(-front.len * 0.02, 0.0);
    let b = front.at(-front.len * 0.02, -yard_d - 2.0);
    let track = [a, b];
    let track3: Vec<Vec2> = track.iter().map(|p| clamp_into(lot, *p)).collect();
    g.part(Dirt).path_strip(&track3.iter().map(|p| f.to_world(p.x, p.y)).collect::<Vec<_>>(), 0.0, 3.2, 0.045, rgba(mul(pal.dirt, 0.78)));
    g.lod(crate::surface::Lod::Mid, |g| {
        // Round bales two high, ends to the yard.
        let base = front.at(-front.len * 0.38, -yard_d * 0.8);
        let straw = mix(pal.foliage_dry, [0.75, 0.62, 0.32], 0.6);
        for k in 0..5 {
            let row = if k < 3 { 0.0 } else { 1.0 };
            let q = base + front.tangent * ((k % 3) as f32 * 1.6 + row * 0.8);
            if !c.inside_local(q) || distance_to_boundary(q, &c.lot_poly) < 1.0 {
                continue;
            }
            let w = f.to_world(q.x, q.y);
            let d = f.dir3(front.out);
            g.part(Foliage).pipe(w - Vec2::new(d.x, d.z) * 0.6, Vec2::new(d.x, d.z), 1.2, 0.75, 0.75 + row * 1.45, 10, rgba(mul(straw, 0.9 + 0.1 * (k % 2) as f32)));
        }
        // The muck heap and a trailer.
        let m = front.at(front.len * 0.42, -yard_d * 0.75);
        if c.inside_local(m) && distance_to_boundary(m, &c.lot_poly) > 2.0 {
            g.part(Dirt).cylinder(f.to_world(m.x, m.y), 1.8, 0.5, 0.0, 1.1, 8, rgba([0.2, 0.16, 0.1]));
        }
        let t = front.at(-front.len * 0.3, -2.0);
        if c.inside_local(t) && distance_to_boundary(t, &c.lot_poly) > 1.6 {
            front.bx(g, f, Metal, -front.len * 0.3, 0.9, -2.0, Vec3::new(4.0, 0.5, 2.0), mix([0.2, 0.35, 0.6], pal.steel, 0.3));
            front.bx(g, f, Metal, -front.len * 0.3, 1.35, -1.02, Vec3::new(4.0, 0.4, 0.06), mix([0.2, 0.35, 0.6], pal.steel, 0.3));
            front.bx(g, f, Metal, -front.len * 0.3, 1.35, -2.98, Vec3::new(4.0, 0.4, 0.06), mix([0.2, 0.35, 0.6], pal.steel, 0.3));
            for s in [-1.0f32, 1.0] {
                front.bx(g, f, Matte, -front.len * 0.3 + 0.3 * s, 0.4, -2.0 + s * 1.05, Vec3::new(0.8, 0.8, 0.3), CHARCOAL);
            }
        }
    });
    g.lod(crate::surface::Lod::Near, |g| {
        // Post and wire along the field margin.
        let (lo, hi) = bounds(lot);
        let v = lo.y + yard_d - 0.4;
        let mut u = lo.x + 1.0;
        let mut last: Option<Vec3> = None;
        while u < hi.x - 1.0 {
            let q = Vec2::new(u, v);
            if c.inside_local(q) && (u - a.x).abs() > 2.2 {
                let w = f.to_world(q.x, q.y);
                g.part(Wood).cylinder(w, 0.06, 0.06, 0.0, 1.2, 5, rgba(mul(pal.wood, 0.7)));
                let top = Vec3::new(w.x, 1.05, w.y);
                if let Some(l) = last {
                    g.part(Matte).beam(l, top, 0.015, rgba(mul(GALVANIZED, 0.7)));
                    g.part(Matte).beam(l - Vec3::Y * 0.45, top - Vec3::Y * 0.45, 0.015, rgba(mul(GALVANIZED, 0.7)));
                }
                last = Some(top);
            } else {
                last = None;
            }
            u += 2.5;
        }
    });
}

// ── oil field ────────────────────────────────────────────────────────────────

/// Pumpjacks nodding over a stained, oily yard; a derrick, tanks and a flare.
pub fn oil_field(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lot = yard(g, c, 0.4, Dirt, mul(pal.dirt, 0.75));
    // Black stains where the oil has soaked in.
    for _ in 0..rng.random_range(4..9) {
        if let Some(p) = c.random_inside(rng, 3.0) {
            let r = rng.random_range(1.5..4.5);
            let stain: Vec<Vec2> = ngon(p.x, p.y, r, 7, rng.random_range(0.0..1.0)).into_iter().map(|q| clamp_into(&lot, q)).collect();
            ground(g, f, Asphalt, &stain, 0.05, mul(DARK, 0.7));
        }
    }
    fence_lot(g, c, &lot, 2.0, true);
    // Pumpjacks on a loose grid.
    let (lo, hi) = bounds(&offset_poly(&lot, 4.0));
    let mut jacks = 0;
    let mut taken: Vec<(Vec2, f32)> = Vec::new();
    let (mut v, steel) = (lo.y + 3.0, pick(rng, &pal.metal_paint));
    while v < hi.y && jacks < 6 {
        let mut u = lo.x + 3.0;
        while u < hi.x && jacks < 6 {
            let p = Vec2::new(u + rng.random_range(-1.5..1.5), v);
            if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 4.0 {
                pumpjack(g, c, rng, p, steel);
                taken.push((p, 4.0));
                jacks += 1;
            }
            u += 11.0;
        }
        v += 10.0;
    }
    // A derrick if there is room.
    if let Some(p) = c.random_inside(rng, 5.0) {
        if distance_to_boundary(p, &c.lot_poly) > 4.0 {
            derrick(g, c, p, rng.random_range(14.0..22.0));
            taken.push((p, 3.6));
        }
    }
    // Storage tanks and a flare by the gate.
    let front = c.front_face(&lot);
    for k in 0..2 {
        let p = front.at(front.len * (0.25 + 0.15 * k as f32), -4.5);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 3.0 {
            tank_vertical(g, f, p, 2.2, 0.0, 5.0, Rust, pal.rust);
            // [r41-industry] A caged ladder, seams, the valve and runs.
            tank_dress(g, c, p, 2.2, 5.0, Rust, pal.rust, front.out, 171 + k as u64);
        }
    }
    let flare = front.at(-front.len * 0.38, -3.0);
    if c.inside_local(flare) && distance_to_boundary(flare, &c.lot_poly) > 1.0 {
        chimney(g, f, flare, 0.35, 0.0, 12.0, mul(pal.steel, 0.7), [2.4, 1.0, 0.25]);
    }
    // [r41-industry] The lease's operator cabin by the gate: block walls,
    // set-in windows, a coping (`works_hut`), where no pumpjack swings.
    let cab = front.at(-front.len * 0.1, -3.6);
    let cab_poly = rect(cab.x, cab.y, 2.4, 1.5);
    if poly_inside(c, &cab_poly) && cab_poly.iter().all(|q| distance_to_boundary(*q, &c.lot_poly) > 0.8) && taken.iter().all(|(p, r)| p.distance(cab) > r + 3.2) {
        works_hut(g, c, &cab_poly, 1, 3.0, WallMat::Concrete, mul(hpick(c, 172, &pal.panel), 0.95), &WinLook::plain(mul(DARK, 1.6)), 173);
    }
    weeds(g, c, rng, &lot, 6);
}

/// One pumpjack: a sampson post, a walking beam with a horse head, the
/// counterweight crank and a wellhead.
fn pumpjack(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, color: [f32; 3]) {
    let f = &c.frame;
    let yaw = rng.random_range(0.0..std::f32::consts::TAU);
    let d = Vec2::new(yaw.cos(), yaw.sin());
    let tilt = rng.random_range(-0.25..0.25);
    f.bx_yaw(g, Concrete, p.x, 0.2, p.y, Vec3::new(5.5, 0.4, 1.6), mul(c.palette.concrete(0), 0.8), yaw);
    // Sampson post (A-frame).
    for s in [-0.5f32, 0.5] {
        let q = p + Vec2::new(-d.y, d.x) * s;
        f.bx(g, Matte, q.x, 1.7, q.y, Vec3::new(0.25, 3.0, 0.25), mul(color, 0.8));
    }
    // Walking beam, tilted by the phase of the stroke.
    let top = Vec3::new(p.x, 3.3, p.y);
    let a = top + Vec3::new(d.x * 2.8, 2.8 * tilt, d.y * 2.8);
    let b = top - Vec3::new(d.x * 2.4, 2.4 * tilt, d.y * 2.4);
    g.part(Metal).beam(f.at(a.x, a.y, a.z), f.at(b.x, b.y, b.z), 0.35, rgba(color));
    // Horse head over the well.
    let head = p + d * 3.0;
    f.bx_yaw(g, Metal, head.x, 3.3 + 3.0 * tilt, head.y, Vec3::new(0.6, 1.4, 0.5), mul(color, 0.9), yaw);
    f.bx(g, Matte, head.x, 1.1, head.y, Vec3::new(0.08, 2.0, 0.08), CHARCOAL);
    f.bx(g, Metal, head.x, 0.4, head.y, Vec3::new(0.5, 0.8, 0.5), mul(c.palette.steel, 0.7));
    // Crank and counterweights at the back.
    let crank = p - d * 2.4;
    f.bx_yaw(g, Matte, crank.x, 1.0, crank.y, Vec3::new(1.2, 1.6, 1.0), CHARCOAL, yaw);
    f.bx_yaw(g, Metal, crank.x, 1.4, crank.y, Vec3::new(0.4, 1.0, 1.4), mul(c.palette.warning_light, 0.4), yaw);
}

/// A lattice drilling derrick: four legs tapering to a crown, with braces.
fn derrick(g: &mut Geometry, c: &Ctx, p: Vec2, h: f32) {
    let f = &c.frame;
    let steel = mul(c.palette.steel, 0.85);
    let base = 2.2;
    let top = 0.5;
    let corners = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0)];
    for q in corners {
        let a = f.at(p.x + q.x * base, 0.0, p.y + q.y * base);
        let b = f.at(p.x + q.x * top, h, p.y + q.y * top);
        g.part(Metal).beam(a, b, 0.18, rgba(steel));
    }
    // Braces every few meters.
    let levels = (h / 4.0) as i32;
    for k in 1..levels {
        let t = k as f32 / levels as f32;
        let r = base + (top - base) * t;
        for i in 0..4 {
            let (q0, q1) = (corners[i], corners[(i + 1) % 4]);
            g.part(Metal).beam(f.at(p.x + q0.x * r, h * t, p.y + q0.y * r), f.at(p.x + q1.x * r, h * t, p.y + q1.y * r), 0.1, rgba(steel));
        }
    }
    f.bx(g, Metal, p.x, h + 0.4, p.y, Vec3::new(1.6, 0.8, 1.6), steel);
    aviation_light_local(g, f, c.palette, p.x, h + 1.0, p.y, 0.3);
    f.bx(g, Concrete, p.x, 0.3, p.y, Vec3::new(5.0, 0.6, 5.0), mul(c.palette.concrete(0), 0.75));
}

// ── refinery ─────────────────────────────────────────────────────────────────

/// Distillation columns in a pipe rack, tanks, a cracking unit and flares.
pub fn refinery(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lot = yard(g, c, 0.4, Asphalt, mul(pal.asphalt, 1.4));
    // [dirty-industry] Oil and soot soaked into the yard.
    super::dirty::soot_stains(g, c, rng, &lot, 0.7, false);
    fence_lot(g, c, &lot, 2.6, true);
    let (lo, hi) = bounds(&offset_poly(&lot, 3.0));
    let mid = (lo + hi) * 0.5;
    let steel = mul(pal.steel, 1.05);
    // Columns along the middle, linked by a pipe rack.
    let n = (((hi.x - lo.x) / 7.0) as i32).clamp(1, 5);
    let mut tops: Vec<Vec3> = Vec::new();
    for k in 0..n {
        let u = lo.x + (k as f32 + 0.5) * (hi.x - lo.x) / n as f32;
        let p = Vec2::new(u, mid.y);
        let r = rng.random_range(1.0..1.8);
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < r + 1.0 {
            continue;
        }
        let h = rng.random_range(16.0..30.0);
        let w = f.to_world(p.x, p.y);
        g.part(Metal).cylinder(w, r, r * 0.9, 0.0, h, 12, rgba(steel));
        // [r41-industry] The column's dished head and its skirt on a
        // concrete plinth (base: the column reads as a vessel, not a
        // post), insulation bands down the shell (Mid).
        {
            let a = MeshData::ngon(w, r * 0.9, 12, 0.0, h);
            let b = MeshData::ngon(w, r * 0.55, 12, 0.0, h + r * 0.35);
            let top = MeshData::ngon(w, r * 0.12, 12, 0.0, h + r * 0.5);
            g.part(Metal).frustum_capped(&a, &b, false, false, rgba(mul(steel, 0.95)));
            g.part(Metal).frustum_capped(&b, &top, false, true, rgba(mul(steel, 0.9)));
            g.part(Concrete).cylinder_capped(w, r + 0.45, r + 0.45, 0.0, 0.9, 12, false, true, rgba(pal.concrete(1)));
            g.lod(Lod::Mid, |g| {
                let mut y = 3.0;
                while y < h - 2.0 {
                    let rr = r - (r * 0.1) * y / h + 0.03;
                    g.part(Matte).cylinder_capped(w, rr, rr, y - 0.08, y + 0.08, 12, false, false, rgba(mul(steel, 0.72)));
                    y += 3.0;
                }
            });
        }
        // [r41-industry] A caged ladder up the column, toward the road.
        tank_ladder(g, c, p, r * 0.95, 0.0, h, Vec2::new(0.0, -1.0), mix(SAFETY_YELLOW, CHARCOAL, 0.3));
        // Platforms ring the column.
        for k in 1..(h / 6.0) as i32 {
            g.part(Matte).cylinder(w, r + 0.6, r + 0.6, k as f32 * 6.0, k as f32 * 6.0 + 0.15, 12, rgba(mul(pal.warning_light, 0.35)));
        }
        aviation_light_local(g, f, pal, p.x, h + 0.4, p.y, 0.3);
        tops.push(Vec3::new(p.x, h * 0.6, p.y));
    }
    if tops.len() >= 2 {
        let a = tops[0];
        let b = tops[tops.len() - 1];
        // [r41-industry] The lines on a pipe rack of portal frames.
        let paint = mul(pick(rng, &pal.metal_paint), 0.9);
        pipe_rack(g, c, Vec2::new(a.x - 1.5, a.z + 2.5), Vec2::new(b.x + 1.5, b.z + 2.5), 5.4, &[(0.35, mul(pal.steel, 0.75)), (0.25, paint), (0.18, mix(SAFETY_YELLOW, pal.steel, 0.4)), (0.14, mul(pal.steel, 0.9))], mul(pal.rust, 0.8));
        for t in &tops {
            if c.inside_local(Vec2::new(t.x, t.z + 2.5)) {
                f.bx(g, Matte, t.x, 3.0, t.z + 2.5, Vec3::new(0.3, 6.0, 0.3), CHARCOAL);
            }
        }
    }
    // Spherical-ish storage (short fat tanks) at the back.
    for k in 0..3 {
        let p = Vec2::new(lo.x + (k as f32 + 0.5) * (hi.x - lo.x) / 3.0, hi.y - 4.0);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 3.5 {
            tank_vertical(g, f, p, 3.0, 0.0, 4.5, Metal, mul(pal.steel, 1.15));
            tank_dress(g, c, p, 3.0, 4.5, Metal, mul(pal.steel, 1.15), Vec2::new(0.0, -1.0), 71);
        }
    }
    // A cracking unit: a boxy furnace with a stack.
    let fu = Vec2::new(lo.x + 4.0, lo.y + 4.0);
    let furnace = fit_inside(c, &rect(fu.x, fu.y, 3.0, 2.5));
    if nd_sim::zoning::polygon_area(&furnace).abs() > 10.0 {
        extrude(g, f, Rust, &furnace, 0.0, 7.0, mul(pal.rust, 0.9));
        // [r41-industry] The furnace's casing sheets, burner rows and soot.
        for (i, face) in c.faces(&furnace).iter().enumerate() {
            cladding(g, c, face, 0.0, 7.0, Rust, mul(pal.rust, 0.9), 0x7EF0 + i as u64);
            streaks(g, c, face, 7.0, (face.len / 2.0) as i32 + 1, Rust, [0.09, 0.08, 0.08], true, 0x7EF8 + i as u64);
            if face.len > 3.0 {
                g.lod(Lod::Mid, |g| {
                    face.bx(g, f, Metal, 0.0, 1.4, 0.18, Vec3::new(face.len - 0.6, 0.3, 0.36), mul(pal.steel, 0.55));
                });
            }
        }
        let stack = poly_center(&furnace);
        if nd_sim::zoning::point_in_polygon(stack, &furnace) && distance_to_boundary(stack, &furnace) > 0.7 {
            chimney(g, f, stack, 0.6, 7.0, 14.0, mul(pal.steel, 0.6), pal.aviation_light);
        }
    }
    // Flare stacks, burning.
    for (k, p) in [Vec2::new(hi.x - 2.0, lo.y + 2.0), Vec2::new(hi.x - 2.0, hi.y - 9.0)].into_iter().enumerate() {
        if k == 1 && !coin(rng, 0.5) {
            continue;
        }
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.0 {
            let h = rng.random_range(22.0..34.0);
            chimney(g, f, p, 0.4, 0.0, h, mul(pal.steel, 0.65), [2.6, 1.1, 0.25]);
            let w = f.to_world(p.x, p.y);
            g.part(Glow).cylinder(w, 0.5, 0.05, h + 0.6, h + 3.2, 6, rgba([3.0, 1.3, 0.3]));
        }
    }
    let front = c.front_face(&lot);
    // [r41-industry] The blast-proof control room by the gate: cast
    // concrete with its panel joints, few small windows set deep, a
    // coping (`works_hut`), where no column stands.
    let cr = front.at(-front.len * 0.02, -5.5);
    let cr_poly = rect(cr.x, cr.y, 3.6, 2.4);
    if poly_inside(c, &cr_poly) && cr_poly.iter().all(|q| distance_to_boundary(*q, &c.lot_poly) > 1.0) && tops.iter().all(|t| Vec2::new(t.x, t.z).distance(cr) > 7.0) && furnace.iter().all(|q| q.distance(cr) > 5.0) {
        works_hut(g, c, &cr_poly, 1, 3.6, WallMat::Concrete, mul(pal.concrete(0), 1.05), &WinLook::plain(mul(DARK, 1.6)), 0x7EC0);
    }
    sign_board(g, c, rng, &front, front.len * 0.1, 2.4, (front.len * 0.3).min(8.0), 0.8);
    gatehouse(g, c, front.at(-front.len * 0.3, -2.4), 4.0, [0.82, 0.82, 0.8]);
    for p in [front.at(-front.len * 0.45, -1.5), front.at(front.len * 0.45, -1.5)] {
        floodlight(g, c, p, 10.0);
    }
}

// ── container yard ───────────────────────────────────────────────────────────

/// Container stacks in blocks with a gantry and reach stackers, a lorry
/// loading lane along the front.
pub fn container_yard(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lot = yard(g, c, 0.4, Asphalt, mul(pal.asphalt, 1.5));
    fence_lot(g, c, &lot, 2.6, true);
    let (lo, hi) = bounds(&offset_poly(&lot, 1.5));
    // Loading lane along the front, with lorries.
    let lane_v = lo.y + 4.0;
    let front = c.front_face(&lot);
    // [r8] With real boxes, painted bays along the loading lane where the
    // real lorries stand (the renderer draws them and the carrier).
    if c.real_boxes {
        // [r19-port2] (F15) Three loading bays, then depot bays for the
        // yard's (or hub's) own lorries where the row has room.
        bay_row(g, c, Vec2::new(lo.x + 0.5, lo.y + 0.2), Vec2::new(hi.x - 0.5, lane_v + 4.7), 3, 4, 0.03);
    }
    for k in 0..if c.real_boxes { 0 } else { 3 } {
        let p = Vec2::new(lo.x + 7.0 + k as f32 * 13.0, lane_v);
        if vehicle_fits(c, p, 0.0, Vehicle::Truck) && coin(rng, 0.6) {
            let col = pick(rng, &pal.car_colors);
            vehicle(g, f, pal, rng, p, 0.0, 0.0, Vehicle::Truck, col);
        }
    }
    let line = clip_v(&offset_poly(&lot, 1.0), lane_v + 3.1, lane_v + 3.25);
    if line.len() >= 3 {
        ground(g, f, Paint, &line, 0.06, mul(pal.lane_marker, 0.6));
    }
    // Stacks: rows of 12 m boxes, two to four high.
    let mut v = lane_v + 6.0;
    let mut rows = 0;
    let mut stood = 0;
    // [r19-port] (Harvey F9) The ground the stacks cover, so the gantry
    // straddles them instead of standing in them.
    let mut cover: Option<(Vec2, Vec2)> = None;
    let covers = |cover: &mut Option<(Vec2, Vec2)>, a: Vec2, b: Vec2| {
        *cover = Some(match *cover {
            Some((lo, hi)) => (lo.min(a), hi.max(b)),
            None => (a, b),
        });
    };
    while v + 2.6 < hi.y && rows < 12 {
        let mut u = lo.x + 6.5;
        while u + 6.1 < hi.x {
            let p = Vec2::new(u, v);
            let fits = c.inside_local(p + Vec2::new(-6.2, -1.3)) && c.inside_local(p + Vec2::new(6.2, 1.3)) && c.inside_local(p + Vec2::new(6.2, -1.3)) && c.inside_local(p + Vec2::new(-6.2, 1.3));
            if fits {
                stood += 1;
                covers(&mut cover, p - Vec2::new(6.2, 1.3), p + Vec2::new(6.2, 1.3));
            }
            if fits && c.real_boxes {
                // [K34] The yard's real boxes, four high at most.
                for k in 0..4 {
                    box_slot(g, c, u, v, 0.0, 0.0, k, true);
                }
            } else if fits && !coin(rng, 0.15) {
                let high = rng.random_range(2..=4);
                for k in 0..high {
                    // [r4] (K33) The standard box, in a line's colors.
                    let line = shipping_line(rng.random());
                    let look = if coin(rng, 0.12) { BoxLook::Reefer } else { BoxLook::Dry };
                    iso_container(g, c, rng, u, v, 0.0, true, k as f32 * CONTAINER_H, line, look);
                }
            }
            u += 13.0;
        }
        v += if rows % 2 == 0 { 2.8 } else { 6.0 };
        rows += 1;
    }
    // [K34] A yard too narrow for rows across it stacks its boxes in
    // rows down its depth instead.
    if stood == 0 {
        let half = std::f32::consts::FRAC_PI_2;
        let mut u = lo.x + 2.0;
        while u + 1.3 < hi.x {
            let mut v = lane_v + 9.5;
            while v + 6.2 < hi.y {
                let p = Vec2::new(u, v);
                let fits = [Vec2::new(-1.3, -6.2), Vec2::new(1.3, 6.2), Vec2::new(1.3, -6.2), Vec2::new(-1.3, 6.2)].iter().all(|d| c.inside_local(p + *d));
                if fits {
                    covers(&mut cover, p - Vec2::new(1.3, 6.2), p + Vec2::new(1.3, 6.2));
                }
                if fits && c.real_boxes {
                    for k in 0..3 {
                        box_slot(g, c, u, v, half, 0.0, k, true);
                    }
                } else if fits && !coin(rng, 0.2) {
                    for k in 0..rng.random_range(1..=3) {
                        let line = shipping_line(rng.random());
                        iso_container(g, c, rng, u, v, half, true, k as f32 * CONTAINER_H, line, BoxLook::Dry);
                    }
                }
                v += 13.2;
            }
            u += if ((u - lo.x) / 2.8) as i32 % 2 == 0 { 2.8 } else { 5.0 };
        }
    }
    // A rail-mounted gantry over the stacks: [r19-port] (Harvey F9: "the
    // crane is sitting inside the containers") its legs run on rails
    // either side of the block, clear of every stack, and its girder spans
    // the block high over the top tier.
    if let Some((blo, bhi)) = cover {
        // Rows across the lot (boxes along u): the girder spans the rows
        // (along v), its rails along u at the block's front and back.
        // Rows down the depth (boxes along v): the girder spans along u.
        let across_v = stood > 0;
        let (a0, a1, cross) = if across_v { (blo.y - 0.6, bhi.y + 0.6, (blo.x + bhi.x) * 0.5) } else { (blo.x - 0.9, bhi.x + 0.9, (blo.y + bhi.y) * 0.5) };
        let at = |a: f32, x: f32| if across_v { Vec2::new(cross + x, a) } else { Vec2::new(a, cross + x) };
        let posts = [at(a0, -1.8), at(a0, 1.8), at(a1, -1.8), at(a1, 1.8)];
        if a1 - a0 > 12.0 && c.all_inside(&posts) {
            // [sc-buildings] Girders at 17.5 m: a rail-mounted gantry
            // stacking one over four lifts its spreader 15.2-15.3 m
            // (Liebherr RTG/RMG data sheets, SANY RMG 15.3 m: five 2.9 m
            // high-cube boxes and clearance), the girder and trolley above
            // that; the game's 2.59 m boxes need less, so this is the
            // high-cube machine. At 14 m a box would barely clear a
            // four-high stack. [sc-cross] The freight yard's runway
            // (`rail.rs` `YARD_RUNWAY_Y`) now carries its bridge at 17.5 m too.
            yard_gantry(g, c, a0, a1, cross, 17.5, across_v);
        }
    }
    // Gatehouse and lights.
    let gate = front.at(front.len * 0.42, -2.5);
    let gate_paint = hpick(c, 85, &pal.panel);
    // [r41-industry] The gatehouse with its window to the road and a
    // barrier arm; oil where the lorries wait on the loading lane.
    gatehouse(g, c, gate, 0.0, gate_paint);
    for k in 0..5u64 {
        let p = Vec2::new(lo.x + 4.0 + (hi.x - lo.x - 8.0) * h01(c, 81, k), lane_v + 0.6 * (h01(c, 82, k) - 0.5));
        oil_stain(g, c, p, 0.7 + 1.0 * h01(c, 83, k), 0.04 + 0.0017 * k as f32, 84 + k);
    }
    for p in [front.at(-front.len * 0.45, -1.5), Vec2::new(lo.x + 1.5, hi.y - 1.5), Vec2::new(hi.x - 1.5, hi.y - 1.5)] {
        floodlight(g, c, p, 14.0);
    }
}

/// [r19-port] A rail-mounted gantry crane straddling a container block:
/// legs at `a0` and `a1` along the girder (on rails either side of the
/// block), the girder at height `h` along u at v = `cross` (or, with
/// `across_v`, along v at u = `cross`), a trolley and spreader hanging
/// over the top tier, the spreader along the boxes (across the girder).
fn yard_gantry(g: &mut Geometry, c: &Ctx, a0: f32, a1: f32, cross: f32, h: f32, across_v: bool) {
    let f = &c.frame;
    let steel = mul(c.palette.metal_paint(0), 1.1);
    // A box at (along, cross offset) with size (along, up, across).
    let bx = |g: &mut Geometry, s: crate::surface::Surface, a: f32, x: f32, y: f32, size: Vec3, col: [f32; 3]| {
        if across_v {
            f.bx(g, s, cross + x, y, a, Vec3::new(size.z, size.y, size.x), col);
        } else {
            f.bx(g, s, a, y, cross + x, size, col);
        }
    };
    for a in [a0, a1] {
        // The rail it runs on, and two legs on their bogies.
        bx(g, Matte, a, 0.0, 0.08, Vec3::new(0.3, 0.16, 7.0), DARK);
        for x in [-1.8f32, 1.8] {
            bx(g, Matte, a, x, 0.4, Vec3::new(0.7, 0.8, 1.2), CHARCOAL);
            bx(g, Matte, a, x, h * 0.5, Vec3::new(0.45, h, 0.45), steel);
        }
        bx(g, Matte, a, 0.0, h * 0.55, Vec3::new(0.3, 0.3, 3.6), steel);
    }
    // Twin girders, and the trolley with its spreader above the top tier.
    let span = a1 - a0;
    for x in [-1.5f32, 1.5] {
        bx(g, Metal, (a0 + a1) * 0.5, x, h + 0.5, Vec3::new(span + 0.6, 1.0, 0.5), steel);
    }
    let t = a0 + span * 0.38;
    bx(g, Matte, t, 0.0, h + 1.3, Vec3::new(2.6, 0.7, 3.6), CHARCOAL);
    bx(g, Matte, t - 1.0, 1.2, h + 1.9, Vec3::new(1.2, 1.0, 1.0), steel);
    // [r41-industry] The driver's cab slung beside the trolley, and the
    // electrical house riding the girders at one end (base: they make the
    // crane read as a machine from a few blocks); the house's louvres (Mid).
    bx(g, Glass, t, 2.65, h - 0.7, Vec3::new(1.8, 1.7, 1.6), mul(c.palette.glass_dark, 1.2));
    bx(g, Matte, t, 2.65, h + 0.25, Vec3::new(2.0, 0.2, 1.8), mul(steel, 0.8));
    let eh = a1 - 2.4;
    bx(g, Metal, eh, 0.0, h + 2.2, Vec3::new(3.6, 2.4, 3.4), mul(steel, 0.92));
    g.lod(Lod::Mid, |g| {
        for x in [-1.72f32, 1.72] {
            bx(g, Matte, eh, x, h + 2.3, Vec3::new(2.4, 0.8, 0.05), mul(DARK, 1.3));
        }
        bx(g, Matte, eh, 0.0, h + 3.45, Vec3::new(3.8, 0.1, 3.6), mul(steel, 0.7));
    });
    let low = 4.0 * crate::CONTAINER_H + 1.2;
    for x in [-0.8f32, 0.8] {
        bx(g, Matte, t, x, (h + low) * 0.5, Vec3::new(0.05, h - low, 0.05), DARK);
    }
    bx(g, Matte, t, 0.0, low, Vec3::new(2.3, 0.3, 12.0), mul(steel, 0.8));
    let light = if across_v { Vec2::new(cross, a0) } else { Vec2::new(a0, cross) };
    aviation_light_local(g, f, c.palette, light.x, h + 1.1, light.y, 0.3);
}

// ── fish processing ──────────────────────────────────────────────────────────

/// Long processing sheds, an ice plant with its cooling towers, crates and
/// a boat on blocks.
pub fn fish_processing(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lot = yard(g, c, 0.4, Paving, mul(pal.paving, 0.85));
    let (lo, hi) = bounds(&offset_poly(&lot, 1.5));
    let depth = hi.y - lo.y;
    // Processing shed along the back half.
    let shed_poly = fit_inside(c, &clip_v(&offset_poly(&c.poly, 0.5), lo.y + depth * 0.45, hi.y));
    let paint = mix([0.75, 0.82, 0.86], pick(rng, &pal.panel), 0.3);
    let h = 3.0 + 3.2 * c.floors.min(2) as f32;
    if shed_poly.len() >= 3 && nd_sim::zoning::polygon_area(&shed_poly).abs() > 20.0 {
        shed(g, c, rng, &shed_poly, h, paint, Metal);
        let sf = c.front_face(&shed_poly);
        sign_board(g, c, rng, &sf, sf.len * 0.25, h - 1.0, (sf.len * 0.3).min(7.0), 0.9);
        band_windows(g, c, rng, &sf, 0.5, 1, 2.6);
        band_frame(g, c, &sf, 0.5, 1, 2.6, c.style.trim_color);
        // [r41-industry] Sheet laps, salt-rust runs, a service door and
        // the wet yard where the crates are hosed down.
        for face in c.faces(&shed_poly) {
            cladding(g, c, &face, 0.0, h, Metal, paint, 181);
            streaks(g, c, &face, h, (face.len / 3.0) as i32 + 1, Metal, paint, true, 182);
            if !face.is_front && face.len > 7.0 {
                service_door(g, c, &face, face.len * 0.25, mul(paint, 0.7), 183);
            }
        }
        gable_roof_kit(g, c, &shed_poly, h, (inradius(&shed_poly) * 0.45).clamp(1.0, 3.5), mul(paint, 0.7), 184);
    }
    // Ice plant: a white block with cooling fans on the roof.
    let ice = fit_inside(c, &rect(lo.x + 4.0, lo.y + depth * 0.25, 3.0, (depth * 0.15).clamp(2.0, 3.5)));
    if nd_sim::zoning::polygon_area(&ice).abs() > 10.0 {
        extrude(g, f, Panel, &ice, 0.0, 5.0, [0.85, 0.88, 0.9]);
        let ic = poly_center(&ice);
        chiller(g, c, ic, 5.0, 2.4, 1.6, 0.0, mul(pal.steel, 0.9));
        vent_stack(g, f, ic + Vec2::new(1.5, 0.0), 5.0, 0.3, 1.8, mul(pal.steel, 0.7));
    }
    // Crates and nets in the yard, a refrigerated lorry at the dock.
    for _ in 0..rng.random_range(3..7) {
        if let Some(p) = c.random_inside(rng, 2.0) {
            if !nd_sim::zoning::point_in_polygon(p, &shed_poly) && !nd_sim::zoning::point_in_polygon(p, &ice) {
                for k in 0..rng.random_range(1..4) {
                    f.bx_yaw(g, Matte, p.x, 0.3 + k as f32 * 0.6, p.y, Vec3::new(1.2, 0.55, 0.8), mix([0.2, 0.45, 0.75], [0.85, 0.5, 0.15], (k % 2) as f32), rng.random_range(-0.2..0.2));
                }
            }
        }
    }
    let front = c.front_face(&lot);
    let truck = front.at(front.len * 0.15, -4.0);
    if vehicle_fits(c, truck, front.yaw(), Vehicle::Truck) {
        vehicle(g, f, pal, rng, truck, 0.0, front.yaw(), Vehicle::Truck, [0.88, 0.9, 0.92]);
    }
    // A boat hauled out on blocks.
    if let Some(p) = c.random_inside(rng, 5.0) {
        if !nd_sim::zoning::point_in_polygon(p, &shed_poly) && distance_to_boundary(p, &c.lot_poly) > 4.0 {
            let hull = mix([0.15, 0.3, 0.55], pick(rng, &pal.metal_paint), 0.3);
            f.bx(g, Wood, p.x, 0.8, p.y, Vec3::new(7.0, 1.4, 2.4), hull);
            f.bx(g, Wood, p.x - 1.0, 2.1, p.y, Vec3::new(2.4, 1.4, 1.8), [0.85, 0.85, 0.82]);
            f.bx(g, Matte, p.x + 0.8, 3.6, p.y, Vec3::new(0.12, 3.0, 0.12), CHARCOAL);
        }
    }
    for p in [front.at(-front.len * 0.45, -1.5), front.at(front.len * 0.45, -1.5)] {
        floodlight(g, c, p, 8.0);
    }
}

// ── truck and bus lot ────────────────────────────────────────────────────────

/// Marked bays for lorries and buses, a fuel island and a small office;
/// the share of bays in use follows the sim (`Ctx::parking`).
pub fn truck_lot(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let lot = yard(g, c, 0.4, Asphalt, mul(pal.asphalt, 1.3));
    fence_lot(g, c, &lot, 2.2, false);
    let (lo, hi) = bounds(&offset_poly(&lot, 1.0));
    let occupancy = c.parking.unwrap_or(0.5).clamp(0.0, 1.0);
    // Long bays across the lot, nose to the back, an aisle at the front.
    let bay_w = 4.0;
    let bay_d = 13.0;
    let v0 = lo.y + 7.0;
    let mut bays: Vec<Vec2> = Vec::new();
    let mut v = v0;
    while v + bay_d <= hi.y + 0.1 && bays.len() < 40 {
        let mut u = lo.x + bay_w * 0.5;
        while u + bay_w * 0.5 <= hi.x {
            let p = Vec2::new(u, v + bay_d * 0.5);
            if c.all_inside(&[Vec2::new(-bay_w * 0.5, -bay_d * 0.5), Vec2::new(bay_w * 0.5, bay_d * 0.5), Vec2::new(-bay_w * 0.5, bay_d * 0.5), Vec2::new(bay_w * 0.5, -bay_d * 0.5)].map(|q| p + q)) {
                bays.push(p);
            }
            u += bay_w;
        }
        v += bay_d + 7.0;
    }
    for (i, p) in bays.iter().enumerate() {
        for s in [-1.0f32, 1.0] {
            f.flat(g, Paint, p.x + s * bay_w * 0.5, 0.05, p.y, 0.12, bay_d * 0.95, 0.0, mul(pal.lane_marker, 0.6));
        }
        // [r41-industry] A wheel stop at the head of the bay and oil
        // dripped where the engines stand.
        let k = i as u64;
        oil_stain(g, c, Vec2::new(p.x + (h01(c, 91, k) - 0.5) * 1.2, p.y + bay_d * 0.3), 0.5 + 0.6 * h01(c, 92, k), 0.04 + 0.0011 * (i % 7) as f32, 93 + k);
        g.lod(crate::surface::Lod::Near, |g| {
            f.bx(g, Concrete, p.x, 0.08, p.y + bay_d * 0.5 - 0.5, Vec3::new(1.8, 0.16, 0.25), mix(SAFETY_YELLOW, pal.concrete(0), 0.4));
        });
    }
    let n = ((bays.len() as f32) * occupancy).round() as usize;
    let mut order: Vec<usize> = (0..bays.len()).collect();
    // A fixed order from the seed, so the lot fills the same way.
    order.sort_by_key(|i| (nd_sim::rng_for(c.seed, *i as u64 + 91).random::<u32>(), *i));
    for &i in order.iter().take(n) {
        let p = bays[i];
        let yaw = std::f32::consts::FRAC_PI_2;
        let kind = if i % 4 == 3 { Vehicle::Bus } else { Vehicle::Truck };
        let col = if kind == Vehicle::Bus { mix(pal.hi_vis, [0.9, 0.9, 0.85], 0.5) } else { pick(rng, &pal.car_colors) };
        if vehicle_fits(c, p, yaw, kind) {
            vehicle(g, f, pal, rng, p, 0.0, yaw, kind, col);
        }
    }
    // Fuel island and a portakabin office by the gate.
    let front = c.front_face(&lot);
    let fuel = front.at(-front.len * 0.3, -3.5);
    if poly_inside(c, &rect(fuel.x, fuel.y, 2.5, 1.2)) {
        f.bx(g, Concrete, fuel.x, 0.15, fuel.y, Vec3::new(5.0, 0.3, 1.6), mul(pal.concrete(0), 0.9));
        for k in [-1.0f32, 1.0] {
            f.bx(g, Metal, fuel.x + k * 1.2, 0.95, fuel.y, Vec3::new(0.6, 1.3, 0.5), mul(pal.warning_light, 0.5));
        }
        f.bx(g, Matte, fuel.x, 4.2, fuel.y, Vec3::new(6.0, 0.3, 3.0), mul(pal.steel, 0.9));
        // [r41-industry] The canopy's fascia stripe and downlights, crash
        // bollards around the pumps, a spill kit bin.
        for s in [-1.0f32, 1.0] {
            let fa = Face::new(fuel + Vec2::new(-3.0, s * 1.5), fuel + Vec2::new(3.0, s * 1.5), Vec2::new(0.0, s));
            fa.decal(g, f, Glow, 0.0, 4.2, 0.012, 5.8, 0.12, mul(pal.hi_vis, 0.8));
        }
        for k in [-1.6f32, 0.0, 1.6] {
            f.bx(g, Glow, fuel.x + k, 4.03, fuel.y, Vec3::new(0.4, 0.04, 0.4), mul(pal.street_lamp, 1.1));
        }
        g.lod(crate::surface::Lod::Near, |g| {
            for k in [-2.2f32, 2.2] {
                for s in [-0.55f32, 0.55] {
                    bollard_post(g, c, fuel + Vec2::new(k, s), 0.9);
                }
            }
            f.bx(g, Matte, fuel.x + 2.9, 0.45, fuel.y + 1.1, Vec3::new(0.8, 0.9, 0.6), [0.75, 0.62, 0.08]);
        });
        for k in [-1.0f32, 1.0] {
            f.bx(g, Matte, fuel.x + k * 2.6, 2.1, fuel.y, Vec3::new(0.2, 4.2, 0.2), mul(pal.steel, 0.7));
        }
    }
    let office = front.at(front.len * 0.35, -3.0);
    // [r41-industry] Most fleet yards keep their office in a block
    // building by the gate (two storeys, brick or block, windows set in,
    // a coping: `works_hut`); the rest in a cabin.
    let block_office = rect(office.x, office.y + 0.5, 3.2, 2.0);
    let col = pick(rng, &pal.container_colors);
    if h01(c, 148, 0) < 0.6 && poly_inside(c, &block_office) && block_office.iter().all(|q| distance_to_boundary(*q, &c.lot_poly) > 0.5) && bays.iter().all(|b| (b.y - bay_d * 0.5) > office.y + 0.5 + 2.6) {
        let brick = h01(c, 149, 0) < 0.5;
        let (wall, wc) = if brick { (WallMat::Brick, hpick(c, 150, &pal.brick)) } else { (WallMat::Render, mix(hpick(c, 151, &pal.panel), [0.85, 0.84, 0.8], 0.5)) };
        let look = if brick { WinLook::brick([0.9, 0.9, 0.88], wc) } else { WinLook::render(UPVC, wc) };
        works_hut(g, c, &block_office, 2, 3.0, wall, wc, &look, 152);
    } else if poly_inside(c, &rect(office.x, office.y, 3.0, 1.3)) {
        container_unit(g, c, rng, office.x, office.y, 0.0, CONTAINER_20, CONTAINER_W, CONTAINER_H, 0.0, col);
        let of = Face::new(office + Vec2::new(-3.0, -1.22), office + Vec2::new(3.0, -1.22), Vec2::new(0.0, -1.0));
        of.decal(g, f, Glow, 0.8, 1.5, 0.04, 1.2, 0.7, mul(c.style.window_color(0), 0.9));
        // [r41-industry] The cabin's door, steps up to it, a lamp, an AC
        // box on its end wall.
        of.decal(g, f, Matte, -1.4, 1.1, 0.041, 0.9, 2.0, mul(col, 0.6));
        of.bx(g, f, Glow, -1.4, 2.35, 0.12, Vec3::new(0.24, 0.12, 0.12), pal.street_lamp);
        g.lod(crate::surface::Lod::Mid, |g| {
            of.bx(g, f, Concrete, -1.4, 0.1, 0.45, Vec3::new(1.2, 0.2, 0.8), pal.concrete(0));
            of.bx(g, f, Metal, 1.8, 1.9, 0.25, Vec3::new(0.8, 0.55, 0.45), [0.85, 0.85, 0.82]);
        });
    }
    gatehouse(g, c, front.at(front.len * 0.05, -2.2), 4.0, mul(hpick(c, 147, &pal.panel), 0.9));
    for p in [front.at(-front.len * 0.46, -1.0), front.at(front.len * 0.46, -1.0), Vec2::new(lo.x + 1.0, hi.y - 1.0), Vec2::new(hi.x - 1.0, hi.y - 1.0)] {
        floodlight(g, c, p, 9.0);
    }
}
