//! Bus depot and bus stops. The depot is a big shed with roller doors, a
//! yard of parked buses, a fuel island, a wash and an office. Stops are a
//! pole with a sign and, on busier ground, the shelter.

use super::civic_kit as kit;
use super::kit::R;
use super::parts::*;
use super::Ctx;
use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

pub fn bus_depot(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.5, Asphalt, mul(pal.asphalt, 1.25));
    let poly = &c.poly;
    let (lo, hi) = bounds(poly);
    let w = hi.x - lo.x;
    let d = hi.y - lo.y;
    // Shed across the back half, doors facing the yard.
    let shed = fit_inside(c, &rect((lo.x + hi.x) * 0.5, lo.y + d * 0.7, w * 0.44, d * 0.26));
    let h = 7.5;
    let panel = mul(pick(rng, &pal.panel), 0.9);
    extrude(g, f, Panel, &shed, 0.0, h, panel);
    cornice(g, c, &shed, h - 0.4, 0.8, 0.3, Panel, mul(panel, 0.8));
    let front = c.front_face(&shed);
    let doors = ((front.len / 5.0).floor() as i32).clamp(1, 5);
    for k in 0..doors {
        let t = -front.len * 0.5 + (k as f32 + 0.5) * front.len / doors as f32;
        roller_door(g, c, &front, t, 4.0, 5.0, mul(pal.metal_paint(0), 0.9));
    }
    sign_board(g, c, rng, &front, 0.0, h - 1.2, (front.len * 0.5).min(10.0), 0.9);
    let skin = kit::Wall::new(Panel, panel);
    for (i, face) in c.faces(&shed).into_iter().enumerate() {
        // [r41-civic] The cladding's panels and seams on every face.
        kit::wall_finish(g, c, &face, 0.0, h - 0.7, h, skin, 0xB07 ^ (i as u64) << 4);
        if !face.is_front && face.len > 6.0 {
            // The side lights set deep in the cladding, under the cornice
            // (the band ran into it).
            kit::deep_band(g, c, rng, &face, h * 0.55 + 1.6, face.len * 0.92, 1.5, skin);
            grime(g, c, rng, &face, 0.0, h, 2.0);
            // [r41-civic] Pipes, cabinets and dirt on the shed's walls.
            kit::wall_services(g, c, &face, h - 0.4, h * 0.55 - 0.15, kit::Wall::new(Panel, panel), 0xB05 ^ (i as u64) << 4);
        }
    }
    // [r41-civic] A long monitor down the roof's middle, glazed both sides
    // (the exhaust and the daylight of a bus garage; flat rooflights
    // before), and the vents on the roof in front of it.
    let (slo, shi) = bounds(&shed);
    let vc = (slo.y + shi.y) * 0.5;
    let mon = R::new(slo.x + 2.0, shi.x - 2.0, vc - 1.3, vc + 1.3);
    if mon.w() > 4.0 && shi.y - slo.y > 6.0 {
        extrude(g, f, Panel, &mon.poly(), h, h + 1.5, mul(panel, 0.92));
        extrude(g, f, Metal, &mon.inset(-0.12).poly(), h + 1.5, h + 1.62, mul(pal.steel, 0.7));
        for face in [mon.front(), mon.back()] {
            face.glaze(g, c, 0.0, h + 0.85, crate::depth::FRAME, face.len - 0.6, 0.8, Pane::Dark);
            g.lod(Lod::Near, |g| {
                let n = ((face.len - 0.6) / 1.2) as i32;
                for k in 1..n {
                    face.decal(g, f, Matte, -(face.len - 0.6) * 0.5 + k as f32 * (face.len - 0.6) / n as f32, h + 0.85, 0.05, 0.06, 0.8, mul(pal.steel, 0.5));
                }
            });
        }
    }
    roof_gear(g, c, rng, &nd_sim::geom::clip_half_plane(&shed, Vec2::new(0.0, vc - 1.8), Vec2::Y), h, 0.3);
    // [r41-civic] The roof's metal deck as laid: standing seams every
    // 1.5 m front to back, a few sheets replaced in a fresher or a rustier
    // tone (mid), a gutter along the front and downpipes between the doors
    // (mid): from a few blocks the roof was one flat gray.
    let (rlo, rhi) = bounds(&offset_poly(&shed, 0.45));
    let roof_col = mul(panel, 0.85);
    if rhi.x - rlo.x > 4.0 && rhi.y - rlo.y > 4.0 {
        g.lod(Lod::Mid, |g| {
            let n = ((rhi.x - rlo.x) / 1.5).floor() as i32;
            for k in 1..n {
                let u = rlo.x + (rhi.x - rlo.x) * k as f32 / n as f32;
                f.flat(g, Matte, u, h + 0.025, (rlo.y + rhi.y) * 0.5, 0.07, rhi.y - rlo.y, 0.0, mul(roof_col, 0.72));
                let key = 0xB08 ^ k as u64;
                if kit::h01(c, key) < 0.12 + 0.2 * c.wear {
                    let tone = if kit::h01(c, key ^ 1) < 0.5 { mul(roof_col, 1.15) } else { mix(roof_col, c.palette.rust_stain, 0.35) };
                    let len = (rhi.y - rlo.y) * (0.3 + 0.5 * kit::h01(c, key ^ 2));
                    let v = rlo.y + len * 0.5 + (rhi.y - rlo.y - len) * kit::h01(c, key ^ 3);
                    f.flat(g, Matte, u - 0.75, h + 0.02, v, 1.42, len, 0.0, tone);
                }
            }
        });
    }
    g.lod(Lod::Mid, |g| {
        front.bx(g, f, Metal, 0.0, h - 0.95, 0.42, Vec3::new(front.len, 0.18, 0.2), mul(pal.steel, 0.6));
        // Between the doors and at the ends, clear of the name board.
        let board = (front.len * 0.5).min(10.0) * 0.5 + 0.3;
        for k in 0..=doors {
            let t = (-front.len * 0.5 + k as f32 * front.len / doors as f32).clamp(-front.len * 0.5 + 0.4, front.len * 0.5 - 0.4);
            if t.abs() < board {
                continue;
            }
            front.bx(g, f, Metal, t, (h - 0.95) * 0.5, 0.1, Vec3::new(0.12, h - 0.95, 0.12), mul(pal.steel, 0.55));
        }
    });
    // [r41-civic] The shed's front: each door's number in white over it
    // (mid), yellow guard posts at the jambs (near); rooflight strips down
    // the roof (mid).
    let yellow = mul([0.85, 0.66, 0.08], 1.0 - 0.4 * c.wear);
    for k in 0..doors {
        let t = -front.len * 0.5 + (k as f32 + 0.5) * front.len / doors as f32;
        kit::lettering(g, c, &front, t + 1.4, 5.6, 0.04, 0.7, 0.35, &format!("{}", k + 1), [0.8, 0.8, 0.78], false);
        g.lod(Lod::Near, |g| {
            for s in [-1.0f32, 1.0] {
                let p = front.at(t + s * 2.3, 0.4);
                if c.inside_local(p) {
                    g.part(Metal).cylinder(f.to_world(p.x, p.y), 0.11, 0.11, 0.0, 1.1, 8, rgba(yellow));
                }
            }
        });
    }
    // Bus bays in the front half, nose-in, a few empty.
    let bay_w = 3.6;
    let n = ((w * 0.9) / bay_w).floor() as i32;
    let bay_v = lo.y + d * 0.3;
    for k in 0..n {
        let u = lo.x + w * 0.05 + (k as f32 + 0.5) * bay_w;
        let p = Vec2::new(u, bay_v);
        if [Vec2::new(0.0, 6.5), Vec2::new(0.0, -6.5), Vec2::new(-bay_w * 0.5, 6.5), Vec2::new(-bay_w * 0.5, -6.5)].iter().any(|o| !c.inside_local(p + *o)) || !vehicle_fits(c, p, std::f32::consts::FRAC_PI_2, Vehicle::Bus) {
            continue;
        }
        f.flat(g, Matte, u - bay_w * 0.5, 0.05, bay_v, 0.12, 13.0, 0.0, mul(pal.lane_marker, 0.7));
        if rng.random_bool(0.6) {
            let col = pick(rng, &pal.car_colors);
            vehicle(g, f, pal, rng, p, 0.0, std::f32::consts::FRAC_PI_2, Vehicle::Bus, col);
        }
    }
    // Fuel island and wash arch by one side, office by the gate.
    let fuel = Vec2::new(hi.x - 6.0, lo.y + d * 0.5);
    if c.all_inside(&[Vec2::new(3.0, 4.8), Vec2::new(-3.0, 4.8), Vec2::new(3.0, -4.8), Vec2::new(-3.0, -4.8)].map(|o| fuel + o)) {
        f.bx(g, Concrete, fuel.x, 0.1, fuel.y, Vec3::new(2.0, 0.2, 7.0), mul(pal.concrete(0), 1.1));
        for k in 0..2 {
            f.bx(g, Metal, fuel.x, 0.9, fuel.y - 2.0 + k as f32 * 4.0, Vec3::new(0.8, 1.6, 0.6), mul(pal.metal_paint(1), 0.9));
        }
        for s in [-1.0f32, 1.0] {
            f.bx(g, Matte, fuel.x + s * 1.6, 2.4, fuel.y, Vec3::new(0.2, 4.8, 0.2), mul(pal.steel, 0.7));
        }
        f.bx(g, Panel, fuel.x, 4.9, fuel.y, Vec3::new(5.0, 0.3, 9.0), mul(pal.panel(0), 0.85));
        f.bx(g, Glow, fuel.x, 4.7, fuel.y, Vec3::new(4.0, 0.05, 8.0), mul(pal.lamp, 0.8));
    }
    let wash = Vec2::new(lo.x + 5.0, lo.y + d * 0.5);
    if [Vec2::new(2.5, 3.5), Vec2::new(-2.5, 3.5), Vec2::new(2.5, -3.5), Vec2::new(-2.5, -3.5)].iter().all(|o| c.inside_local(wash + *o)) {
        for s in [-1.0f32, 1.0] {
            f.bx(g, Metal, wash.x + s * 2.0, 2.2, wash.y, Vec3::new(0.3, 4.4, 6.0), mul(pal.metal_paint(2), 0.9));
        }
        f.bx(g, Metal, wash.x, 4.5, wash.y, Vec3::new(4.3, 0.3, 6.0), mul(pal.steel, 0.8));
        for k in 0..3 {
            f.bx(g, Matte, wash.x, 2.0, wash.y - 2.0 + k as f32 * 2.0, Vec3::new(3.4, 2.6, 0.6), [0.2, 0.3, 0.6]);
        }
    }
    let gate = c.front_face(&yard);
    let office = gate.at(gate.len * 0.3, -4.0);
    if c.inside_local(office) {
        // [r41-civic] The depot office: a rendered block with its windows
        // set deep in the wall under hoods, a parapet with its coping, the
        // render patched and cracked (a panel box with lit strips before).
        let ob = fit_inside(c, &rect(office.x, office.y, 3.0, 2.2));
        let render = mul(pick(rng, &[[0.78, 0.74, 0.66], [0.7, 0.72, 0.7], [0.8, 0.76, 0.7]]), 1.0 - 0.2 * c.wear);
        let oh = 3.4;
        extrude(g, f, Plaster, &ob, 0.0, oh, render);
        parapet(g, c, &ob, oh, 0.5, 0.2, Plaster, mul(render, 0.92));
        let oskin = kit::Wall::new(Plaster, render);
        let mut spec = WindowSpec::from_ctx(c);
        spec.w = 1.3;
        spec.h = 1.2;
        spec.spacing = 2.4;
        spec.sill = 1.0;
        spec.boarded = 0.0;
        spec.ac = 0.3;
        spec.frame = mul(pal.steel, 0.7);
        for (i, face) in c.faces(&ob).iter().enumerate() {
            if face.is_front && face.len > 4.5 {
                // The door in the middle, a window either side of it.
                face.decal(g, f, Metal, 0.0, 1.05, 0.03, 1.0, 2.1, mul(pal.steel, 0.5));
                kit::door_fittings(g, c, face, 0.0, 1.0, 2.1, 0xB0A);
                for s in [-1.0f32, 1.0] {
                    let t = s * (face.len * 0.5 - 1.2);
                    let lit = kit::h01(c, 0xB0B ^ (i as u64) << 2 ^ (s > 0.0) as u64) < c.lit_chance();
                    face.glaze(g, c, t, 1.6, crate::depth::PANE, 1.3, 1.2, if lit { Pane::Lit(mul(pal.window_cold, 0.8)) } else { Pane::Dark });
                    kit::deep_opening(g, c, face, t, 1.6, 1.3, 1.2, 0.12, spec.frame, oskin, !lit);
                }
            } else if face.len > 3.0 {
                kit::deep_windows(g, c, rng, face, 0.0, 1, oh, &spec, oskin, 0xB08 ^ (i as u64) << 4);
            }
            kit::wall_finish(g, c, face, 0.0, oh - 0.1, oh, oskin, 0xB09 ^ (i as u64) << 4);
        }
    }
    fence_lot(g, c, &yard, 2.2, false);
    floodlight(g, c, gate.at(-gate.len * 0.4, -1.5), 9.0);
    barrier(g, c, &gate, -gate.len * 0.1, -1.0, 3.5);
    // [r41-civic] The yard's oil, where the buses stand and idle.
    kit::oil_stains(g, c, &yard, 0.03, 18, 0xB06);
}

/// The middle of a stop's shelter.
fn shelter_at(p: Vec2, d: Vec2, out: Vec2) -> Vec2 {
    p + out * 2.4 - d * 1.5
}

/// [r46-bends] The line a stop's shelter stands along, from end to end.
pub fn shelter_ground(p: Vec2, d: Vec2, out: Vec2) -> [Vec2; 2] {
    [-1.9, 1.9].map(|s| shelter_at(p, d, out) + d * s)
}

/// Stops for the renderer: (kerb point, travel direction, outward normal).
/// Every stop gets a pole and a sign; stops get a shelter too.
pub fn bus_stops(stops: &[(Vec2, Vec2, Vec2)], pal: &Palette) -> Geometry {
    let mut g = Geometry::default();
    for &(p, d, out) in stops {
        let yaw = d.y.atan2(d.x);
        let pole = p + out * 0.9;
        g.part(Matte).boxed(Vec3::new(pole.x, 1.4, pole.y), Vec3::new(0.08, 2.8, 0.08), yaw, rgba(mul(pal.steel, 0.6)));
        g.part(Panel).boxed(Vec3::new(pole.x, 2.6, pole.y), Vec3::new(0.5, 0.5, 0.04), yaw, rgba([0.9, 0.85, 0.2]));
        g.part(Matte).boxed(Vec3::new(pole.x, 2.6, pole.y), Vec3::new(0.3, 0.3, 0.05), yaw, rgba(DARK));
        // Kerb marking: one painted quad.
        let mark = p + out * 0.1;
        g.part(Matte).decal(Vec3::new(mark.x, 0.058, mark.y), Vec3::new(d.x, 0.0, d.y), Vec3::new(-d.y, 0.0, d.x), 12.0, 0.12, Vec3::Y, rgba(mul(pal.lane_marker, 0.9)));
        shelter(&mut g, pal, shelter_at(p, d, out), d, out);
        stop_grain(&mut g, pal, p, d, out);
    }
    g
}

/// [r41-civic] A stop's street grain, hashed from where it stands (a stop
/// has no seed of its own): the shelter's end panel and roof gutter
/// (mid); the timetable case on the pole, a bin by the shelter, BUS
/// painted on the road, gum, litter and a cigarette end or two (near).
fn stop_grain(g: &mut Geometry, pal: &Palette, p: Vec2, d: Vec2, out: Vec2) {
    let key = nd_sim::hash::mix(p.x.to_bits() as u64, p.y.to_bits() as u64);
    let yaw = d.y.atan2(d.x);
    let sp = shelter_at(p, d, out);
    g.lod(Lod::Mid, |g| {
        let end = sp + d * 1.75 + out * 0.4;
        g.part(Glass).boxed(Vec3::new(end.x, 1.4, end.y), Vec3::new(0.05, 2.2, 0.8), yaw, rgba(pal.glass_dark));
        let gut = sp - out * 0.9;
        g.part(Metal).boxed(Vec3::new(gut.x, 2.66, gut.y), Vec3::new(3.8, 0.1, 0.1), yaw, rgba(mul(pal.steel, 0.6)));
    });
    g.lod(Lod::Near, |g| {
        let pole = p + out * 0.9;
        let tc = pole + out * 0.06;
        g.part(Matte).boxed(Vec3::new(tc.x, 1.55, tc.y), Vec3::new(0.32, 0.45, 0.06), yaw, rgba([0.92, 0.92, 0.88]));
        let bin = sp + d * 2.3 + out * 0.2;
        crate::props::bin(g, bin, mul(pal.steel, 0.5));
        let mark = p - out * 1.3 - d * 1.5;
        g.part(Matte).decal(Vec3::new(mark.x, 0.058, mark.y), Vec3::new(-out.x, 0.0, -out.y), Vec3::new(d.x, 0.0, d.y), 1.6, 0.9, Vec3::Y, rgba(mul(pal.lane_marker, 0.85)));
    });
    crate::props::litter(g, sp - out * 0.2, 1.6, 3 + (key % 3) as usize, key);
}

/// Bus shelter: two posts, a roof, a back panel and a lit advert.
fn shelter(g: &mut Geometry, pal: &Palette, p: Vec2, d: Vec2, out: Vec2) {
    let yaw = d.y.atan2(d.x);
    for s in [-1.6f32, 1.6] {
        let q = p + d * s;
        g.part(Matte).boxed(Vec3::new(q.x, 1.3, q.y), Vec3::new(0.1, 2.6, 0.1), yaw, rgba(CHARCOAL));
    }
    g.part(Panel).boxed(Vec3::new(p.x, 2.65, p.y), Vec3::new(3.8, 0.12, 1.8), yaw, rgba(mul(pal.steel, 0.9)));
    let back = p + out * 0.8;
    g.part(Glass).boxed(Vec3::new(back.x, 1.4, back.y), Vec3::new(3.6, 2.2, 0.05), yaw, rgba(pal.glass_dark));
    let ad = p + out * 0.78 + d * 1.0;
    g.part(Glow).decal(Vec3::new(ad.x, 1.5, ad.y), Vec3::new(d.x, 0.0, d.y), Vec3::Y, 1.2, 1.6, Vec3::new(-out.x, 0.0, -out.y), rgba(mul(pal.led(2), 0.45)));
    g.part(Glow).boxed(Vec3::new(p.x, 2.57, p.y), Vec3::new(2.0, 0.05, 0.4), yaw, rgba(mul(pal.lamp, 0.6)));
    let seat = p + out * 0.4;
    g.part(Wood).boxed(Vec3::new(seat.x, 0.5, seat.y), Vec3::new(2.4, 0.08, 0.4), yaw, rgba(pal.wood));
}
