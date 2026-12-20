//! Plants and docks that live by the water or the hot ground: a run-of-river
//! hydro station, a tidal turbine house, a geothermal well field, a shipping
//! port and a ferry terminal. Lots front the street at low `v`; for the
//! water plants and docks the water lies past the back edge (high `v`). The
//! pier, dam or barrage out in the water is drawn by `terrain::waterworks`,
//! which knows where the water is; everything here stays on the lot.

use super::parts::*;
use super::kit::clip_box;
use nd_sim::zoning::point_in_polygon;
use super::Ctx;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

/// [freight] Width of one turbine bay along a hydro hall or tidal house,
/// meter: a bigger station is more bays side by side, never a stretched
/// hall (`PowerPlantKind::turbine_bays`).
pub const HYDRO_BAY: f32 = 8.0;
pub const TIDAL_BAY: f32 = 7.0;

/// [freight] Gap between two rows of bays, meter.
pub const ROW_GAP: f32 = 3.0;

/// [freight] A station's turbine bays in rows, from the water's edge
/// inward: as many per row as fit across 75% of a lot `w` wide, and a
/// second row in front when they do not all fit and the lot is `d` deep
/// enough for two halls `depth` deep; else one row across up to 92% of the
/// lot (a station too big for a narrow, shallow lot shows the bays that fit).
pub fn bay_rows(scale: f32, w: f32, d: f32, bay: f32, depth: f32) -> Vec<u32> {
    let total = nd_sim::PowerPlantKind::turbine_bays(scale);
    let max_rows = if d * 0.8 >= 2.0 * depth + ROW_GAP { 2 } else { 1 };
    let share = if max_rows == 1 { 0.92 } else { 0.75 };
    let per = ((w * share) / bay).floor().max(1.0) as u32;
    let rows = total.div_ceil(per).min(max_rows).max(1);
    let shown = total.min(per * rows);
    (0..rows).map(|r| shown / rows + u32::from(r < shown % rows)).collect()
}

/// Turbine hall at the back by the water, one bay per turbine with a
/// penstock into each, switchyard in front.
pub fn hydro(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.5, Concrete, mul(pal.concrete(0), 0.8));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    // [freight] Bays of a set width, as many as the station's size: the
    // hall grows in length (and a second hall stands in front on a narrow
    // lot), its depth and height stay a turbine hall's.
    let hd = (d * 0.18).clamp(3.0, 7.0);
    let rows = bay_rows(c.plant_scale, w, d, HYDRO_BAY, 2.0 * hd);
    let h = 12.0;
    let wall = mul(pal.concrete(1), 0.85);
    for (r, &bays) in rows.iter().enumerate() {
        let cv = hi.y - hd - (d * 0.04).max(0.8) - r as f32 * (2.0 * hd + ROW_GAP);
        let hall = fit_inside(c, &rect((lo.x + hi.x) * 0.5, cv, bays as f32 * HYDRO_BAY * 0.5, hd));
        extrude(g, f, Concrete, &hall, 0.0, h, wall);
        cornice(g, c, &hall, h - 0.4, 0.8, 0.3, Concrete, mul(wall, 0.85));
        for (i, face) in c.faces(&hall).iter().enumerate() {
            if face.len > 6.0 {
                band_windows(g, c, rng, face, 3.0, 2, 3.6);
                grime(g, c, rng, face, 0.0, h, 2.0);
            }
            // [r41-industry] Cast in lifts: board marks, pour joints, the
            // tone of each lift, rain runs under the cornice.
            wall_dress(g, c, face, 0.0, h - 0.8, 3.6, WallMat::Concrete, wall, 0x4D00 + (r * 8 + i) as u64);
        }
        // A turbine door on the hall's end, tall enough for a stator.
        let end = c.faces(&hall).into_iter().filter(|fc| fc.len < 2.0 * hd + 1.0 && fc.len > 4.0).max_by(|a, b| a.out.x.total_cmp(&b.out.x));
        if let Some(end) = end {
            dock_door(g, c, &end, 0.0, (end.len * 0.5).min(5.0), 6.0, mul(pal.metal_paint(2), 0.8), Dock::PLAIN, 0x4D10 + r as u64);
        }
        let hc = poly_center(&hall);
        let (hlo, hhi) = bounds(&hall);
        let bay_w = (hhi.x - hlo.x) / bays as f32;
        for k in 0..bays {
            let u = hlo.x + (k as f32 + 0.5) * bay_w;
            // A generator housing on the roof over each turbine.
            f.bx(g, Metal, u, h + 0.9, hc.y, Vec3::new((bay_w * 0.45).min(3.6), 1.8, (hhi.y - hlo.y) * 0.4), mul(pal.metal_paint(1), 0.85));
            // A pilaster between bays on the long faces.
            if k > 0 {
                let x = hlo.x + k as f32 * bay_w;
                for v in [hlo.y - 0.25, hhi.y + 0.25] {
                    f.bx(g, Concrete, x, h * 0.5, v, Vec3::new(0.7, h, 0.5), mul(wall, 0.9));
                }
            }
            // Its penstock: a big pipe from the back edge into the hall
            // (beside the bay in the back row's for the front row).
            let u = if r == 0 { u } else { u + bay_w * 0.3 };
            let back = Vec2::new(u, hi.y - 0.8);
            if !c.inside_local(back) || distance_to_boundary(back, &c.lot_poly) < 1.3 {
                continue;
            }
            let a = f.at(u, 1.6, hi.y - 0.8);
            let b = f.at(u, 1.6, hc.y);
            g.part(Metal).tube(a, b, 1.1, 10, rgba(mul(pal.steel, 0.7)));
            // [r41-industry] Stiffener rings and concrete saddles under it
            // (Mid), rust running down its belly.
            let run = (hi.y - 0.8) - (hhi.y + 0.3);
            if run > 1.5 {
                g.lod(Lod::Mid, |g| {
                    let n = ((run / 2.5) as i32).max(1);
                    for j in 0..=n {
                        let v = hhi.y + 0.3 + run * j as f32 / n as f32;
                        g.part(Metal).tube(f.at(u, 1.6, v - 0.08), f.at(u, 1.6, v + 0.08), 1.22, 10, rgba(mul(pal.steel, 0.6)));
                        if j % 2 == 0 {
                            f.bx(g, Concrete, u, 0.3, v, Vec3::new(2.2, 0.6, 0.8), mul(pal.concrete(1), 0.8));
                        }
                    }
                });
            }
        }
        // Gantry crane over the hall roof for the turbines.
        f.bx(g, Metal, hc.x, h + 2.4, hc.y, Vec3::new(hhi.x - hlo.x, 0.6, 0.6), mul(pal.metal_paint(2), 0.9));
        for x in [hlo.x + 0.3, hhi.x - 0.3] {
            f.bx(g, Metal, x, h + 1.2, hc.y, Vec3::new(0.4, 2.4, 0.4), mul(pal.metal_paint(2), 0.8));
        }
    }
    // Switchyard in front: transformers and a lattice of bus bars.
    let sy = Vec2::new(lo.x + w * 0.25, lo.y + d * 0.28);
    let pen = rect(sy.x, sy.y, (w * 0.18).min(9.0), (d * 0.14).min(6.0));
    if (w * 0.18).min(9.0) >= 5.5 && poly_inside(c, &pen) {
        ground(g, f, Dirt, &pen, 0.05, pal.gravel);
        fence_poly(g, c, &pen, 2.0, None, true);
        for k in 0..3u64 {
            let p = sy + Vec2::new((k as f32 - 1.0) * 3.2, 0.0);
            transformer(g, c, p, mul(pal.metal_paint(1), 0.9), 0x4D20 + k);
        }
    }
    let front = c.front_face(&yard);
    fence_lot(g, c, &yard, 2.2, false);
    floodlight(g, c, front.at(front.len * 0.35, -1.5), 9.0);
    sign_board(g, c, rng, &front, -front.len * 0.2, 2.6, (front.len * 0.35).min(8.0), 0.8);
}

/// A long low turbine house on the shore with sluice gates at the back.
pub fn tidal(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.5, Concrete, mul(pal.concrete(2), 0.75));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    // [freight] One module per turbine: a longer house, not a stretched
    // one (a second house in front on a narrow lot).
    let hd = (d * 0.15).clamp(2.5, 5.0);
    let rows = bay_rows(c.plant_scale, w, d, TIDAL_BAY, 2.0 * hd);
    let h = 8.0;
    let wall = mul(pick(rng, &pal.panel), 0.8);
    for (r, &bays) in rows.iter().enumerate() {
        let cv = hi.y - hd - (d * 0.05).max(0.8) - r as f32 * (2.0 * hd + ROW_GAP);
        let house = fit_inside(c, &rect((lo.x + hi.x) * 0.5, cv, bays as f32 * TIDAL_BAY * 0.5, hd));
        extrude(g, f, Panel, &house, 0.0, h, wall);
        for (i, face) in c.faces(&house).iter().enumerate() {
            if face.len > 6.0 {
                band_windows(g, c, rng, face, 2.5, 1, 3.5);
            }
            // [r41-industry] Sheet laps, salt rust running from the eaves.
            cladding(g, c, face, 0.0, h, Panel, wall, 0x7D00 + (r * 8 + i) as u64);
            streaks(g, c, face, h, (face.len / 5.0) as i32 + 1, Panel, wall, true, 0x7D40 + (r * 8 + i) as u64);
        }
        flat_roof_kit(g, c, &house, h, 0x7D80 + r as u64);
        // Sluice gates along the back, one per turbine: tall frames with a
        // lifting gear each.
        let (hlo, hhi) = bounds(&house);
        for k in 0..bays {
            let u = hlo.x + (k as f32 + 0.5) * (hhi.x - hlo.x) / bays as f32;
            let v = hhi.y.min(hi.y - 0.6);
            f.bx(g, Metal, u, h + 2.0, v, Vec3::new((TIDAL_BAY * 0.64).min((hhi.x - hlo.x) / bays as f32 - 0.6), 4.0, 0.6), mul(pal.steel, 0.65));
            f.bx(g, Metal, u, h + 4.4, v, Vec3::new(1.4, 0.8, 1.2), mul(pal.metal_paint(3), 0.9));
            // [r41-industry] The gate's guide columns and the hoist's
            // screw spindles (Mid), a walkway rail (Near).
            let gw = (TIDAL_BAY * 0.64).min((hhi.x - hlo.x) / bays as f32 - 0.6);
            g.lod(Lod::Mid, |g| {
                for s in [-1.0f32, 1.0] {
                    f.bx(g, Concrete, u + s * (gw * 0.5 + 0.3), h + 2.4, v, Vec3::new(0.6, 4.8, 0.9), mul(pal.concrete(1), 0.8));
                    f.bx(g, Metal, u + s * 0.4, h + 5.2, v, Vec3::new(0.12, 0.9, 0.12), GALVANIZED);
                }
            });
            g.lod(Lod::Near, |g| {
                f.bx(g, Metal, u, h + 4.0, v - 0.75, Vec3::new(gw, 0.05, 0.05), SAFETY_YELLOW);
                f.bx(g, Metal, u, h + 3.5, v - 0.75, Vec3::new(gw, 0.05, 0.05), SAFETY_YELLOW);
            });
        }
    }
    // Cable drum and a transformer out front.
    let p = Vec2::new(lo.x + w * 0.3, lo.y + d * 0.3);
    if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 3.0 {
        transformer(g, c, p, mul(pal.metal_paint(1), 0.9), 0x7DA0);
    }
    let front = c.front_face(&yard);
    fence_lot(g, c, &yard, 2.2, false);
    floodlight(g, c, front.at(-front.len * 0.35, -1.5), 9.0);
    sign_board(g, c, rng, &front, front.len * 0.2, 2.6, (front.len * 0.35).min(8.0), 0.8);
    // [r21-detail] The rest of the pad (gallery check: one turbine house in
    // a corner of a bare 129 x 109 m pad): the free land in front of the
    // houses gets a fenced switchyard with a transformer per two turbines
    // and its bus-bar gantries, a two-storey control block with its car
    // park, and painted roadways between; the margins grass.
    let houses_front = hi.y - (d * 0.05).max(0.8) - rows.len() as f32 * (2.0 * hd + ROW_GAP) + ROW_GAP;
    tidal_pad(g, c, rng, lo, hi, houses_front - 2.0, rows.iter().sum::<u32>(), wall);
}

/// [r21-detail] The tidal plant's land side, between the lot's front `lo.y`
/// and `v_end` (in front of the turbine houses). Fixed layout; the control block's
/// window lights draw from `rng` (after everything else).
fn tidal_pad(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, lo: Vec2, hi: Vec2, v_end: f32, turbines: u32, wall: [f32; 3]) {
    let f = &c.frame;
    let pal = c.palette;
    let (v0, v1) = (lo.y + 3.0, v_end);
    let w = hi.x - lo.x;
    if v1 - v0 < 10.0 || w < 24.0 {
        return;
    }
    // Grass margins along the sides, inside the fence.
    for (u0, u1) in [(lo.x + 0.8, lo.x + 3.0), (hi.x - 3.0, hi.x - 0.8)] {
        let strip = clip_box(&c.poly, u0, u1, v0, v1);
        ground(g, f, Foliage, &strip, 0.06, mul(pal.foliage_dry, 0.9));
    }
    // The switchyard: on the right half, as deep as the land allows.
    let sw = ((w - 8.0) * 0.45).min(48.0);
    let sd = ((v1 - v0) * 0.6).min(30.0);
    let sc = Vec2::new(hi.x - 4.0 - sw * 0.5, v0 + 2.0 + sd * 0.5);
    let pen = rect(sc.x, sc.y, sw * 0.5, sd * 0.5);
    if sw >= 10.0 && sd >= 8.0 && poly_inside(c, &pen) {
        ground(g, f, Dirt, &pen, 0.05, pal.gravel);
        fence_poly(g, c, &pen, 2.2, None, true);
        let n = (turbines.div_ceil(2) as i32).clamp(2, ((sw - 4.0) / 4.0).floor().max(2.0) as i32);
        let rows = if sd >= 18.0 { 2 } else { 1 };
        for r in 0..rows {
            let v = sc.y - sd * 0.5 + sd * (r as f32 + 0.5) / rows as f32;
            for k in 0..n {
                let u = sc.x - sw * 0.5 + 2.0 + (sw - 4.0) * (k as f32 + 0.5) / n as f32;
                transformer(g, c, Vec2::new(u, v), mul(pal.metal_paint(1), 0.85), 0x7DB0 + (r * 16 + k) as u64);
            }
            // Bus-bar gantry over the row.
            for u in [sc.x - sw * 0.5 + 1.0, sc.x + sw * 0.5 - 1.0] {
                f.bx(g, Metal, u, 3.5, v, Vec3::new(0.35, 7.0, 0.35), mul(pal.steel, 0.75));
            }
            f.bx(g, Metal, sc.x, 6.9, v, Vec3::new(sw - 2.0, 0.3, 0.3), mul(pal.steel, 0.75));
            f.bx(g, Matte, sc.x, 5.0, v + 0.6, Vec3::new(sw - 2.0, 0.06, 0.06), [0.4, 0.4, 0.4]);
        }
    }
    // The control block and its car park on the left.
    let bw = (w * 0.18).clamp(10.0, 22.0);
    let bc = Vec2::new(lo.x + 4.0 + bw * 0.5, v0 + 7.0);
    let block_r = rect(bc.x, bc.y, bw * 0.5, 4.5);
    if poly_inside(c, &block_r) && bc.x + bw * 0.5 < sc.x - sw * 0.5 - 3.0 {
        let bcol = mix(wall, [0.82, 0.82, 0.8], 0.35);
        extrude(g, f, Panel, &block_r, 0.0, 7.0, bcol);
        for face in c.faces(&block_r) {
            if face.len > 6.0 {
                band_windows(g, c, rng, &face, 0.0, 2, 3.4);
            }
        }
        dress_block(g, c, &block_r, 0.0, 7.0, 3.4, WallMat::Concrete, bcol, 0x7DC0);
        f.bx(g, Concrete, bc.x, 7.15, bc.y, Vec3::new(bw + 0.3, 0.3, 9.3), mul(pal.concrete(1), 0.85));
        // The car park in front of it: asphalt and painted bays.
        let park = clip_box(&c.poly, bc.x - bw * 0.5, bc.x + bw * 0.5, v0 - 1.5, bc.y - 5.5);
        ground(g, f, Asphalt, &park, 0.055, mul(pal.asphalt, 0.95));
        let bays = (bw / 2.6).floor() as i32;
        for k in 0..=bays {
            let u = bc.x - bw * 0.5 + k as f32 * bw / bays.max(1) as f32;
            if c.inside_local(Vec2::new(u, bc.y - 5.6)) && c.inside_local(Vec2::new(u, bc.y - 9.0)) {
                f.bx(g, Matte, u, 0.065, bc.y - 7.3, Vec3::new(0.1, 0.01, 3.4), [0.85, 0.85, 0.8]);
            }
        }
    }
    // A painted roadway down the middle to the houses.
    let mid_u = (bc.x + bw * 0.5 + sc.x - sw * 0.5) * 0.5;
    if mid_u > lo.x + 6.0 && mid_u < hi.x - 6.0 {
        ground(g, f, Asphalt, &clip_box(&c.poly, mid_u - 3.0, mid_u + 3.0, lo.y + 0.5, v1 + 2.0), 0.052, mul(pal.asphalt, 1.05));
        let mut v = lo.y + 2.0;
        while v < v1 {
            if c.inside_local(Vec2::new(mid_u, v - 0.8)) && c.inside_local(Vec2::new(mid_u, v + 0.8)) {
                f.bx(g, Matte, mid_u, 0.06, v, Vec3::new(0.12, 0.01, 1.6), [0.85, 0.82, 0.55]);
            }
            v += 4.0;
        }
    }
}

/// Well heads, a separator, a cooling tower and pipes looping across the yard.
pub fn geothermal(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.5, Dirt, mul(pal.gravel, 0.9));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    let plant = fit_inside(c, &rect((lo.x + hi.x) * 0.5, lo.y + d * 0.62, w * 0.22, d * 0.14));
    let hall_paint = mul(pick(rng, &pal.metal_paint), 0.85);
    extrude(g, f, Metal, &plant, 0.0, 10.0, hall_paint);
    let pc = poly_center(&plant);
    // [r41-industry] The turbine hall: sheet laps, mineral and rust runs,
    // a roof of lights and fans, a drive-in door for the turbine crews, a
    // service door; two steam separators on saddles beside it.
    if plant.len() >= 3 {
        for (fi, face) in c.faces(&plant).into_iter().enumerate() {
            if face.len < 3.0 {
                continue;
            }
            cladding(g, c, &face, 0.0, 10.0, Metal, hall_paint, 201);
            streaks(g, c, &face, 10.0, (face.len / 3.0) as i32 + 2, Metal, hall_paint, true, 202);
            let gaps = if face.is_front {
                dock_door(g, c, &face, -face.len * 0.2, 4.0, 5.0, mul(pal.steel, 0.6), Dock::DRIVE_IN, 203);
                service_door(g, c, &face, face.len * 0.25, mul(pal.steel, 0.65), 204);
                vec![(-face.len * 0.2 - 2.4, -face.len * 0.2 + 2.4), (face.len * 0.25 - 0.9, face.len * 0.25 + 0.9)]
            } else {
                Vec::new()
            };
            // [r41-industry] The push wall and the light band.
            shed_skirt(g, c, &face, fi, 8.4, &gaps, mul(hall_paint, 0.6), 0x6E00 + fi as u64);
        }
        // [r41-industry] A low pitched roof over the turbine hall (base:
        // silhouette) with its roof lights and ridge fans, where the hall is
        // square enough; else the flat roof's kit.
        if super::kit::rectangular_enough(&plant, c.front_face(&plant).out) {
            super::kit::gable_roof(g, c, &plant, 10.0, 2.4, mul(hall_paint, 0.8));
            gable_roof_kit(g, c, &plant, 10.0, 2.4, mul(hall_paint, 0.8), 205);
        } else {
            flat_roof_kit(g, c, &plant, 10.0, 205);
        }
        let (plo, phi) = bounds(&plant);
        // [r41-industry] The control building on the hall's other side:
        // block walls, windows set in, a coping (`works_hut`).
        let cr = Vec2::new(plo.x - 4.6, pc.y);
        let cr_poly = rect(cr.x, cr.y, 3.2, 2.4);
        if poly_inside(c, &cr_poly) && cr_poly.iter().all(|q| distance_to_boundary(*q, &c.lot_poly) > 1.0) {
            works_hut(g, c, &cr_poly, 1, 3.4, WallMat::Concrete, mul(pal.concrete(1), 1.0), &WinLook::plain(mul(DARK, 1.6)), 0x6E10);
        }
        for k in 0..2 {
            let p = Vec2::new(phi.x + 3.0, plo.y + 1.5 + k as f32 * 3.0);
            if c.inside_local(p + Vec2::new(4.0, 0.0)) && c.inside_local(p - Vec2::new(0.5, 0.0)) && distance_to_boundary(p, &c.lot_poly) > 1.6 {
                tank_horizontal(g, f, p + Vec2::new(1.8, 0.0), 0.0, 4.0, 1.0, 1.6, mul(pal.steel, 1.05));
            }
        }
    }
    // A squat cooling tower with steam.
    let tower = Vec2::new(lo.x + w * 0.78, lo.y + d * 0.7);
    if c.inside_local(tower) && distance_to_boundary(tower, &c.lot_poly) > 9.0 {
        let tw = f.to_world(tower.x, tower.y);
        g.part(Concrete).cylinder(tw, 5.5, 4.2, 0.0, 14.0, 16, rgba(mul(pal.concrete(0), 0.9)));
        for s in 0..4 {
            let y = 14.5 + s as f32 * 2.6;
            g.part(Matte).cylinder(tw + Vec2::splat(s as f32 * 0.4), 3.6 + s as f32 * 0.7, 4.0 + s as f32 * 0.7, y, y + 2.4, 10, rgba([0.86, 0.87, 0.88]));
        }
    }
    // Well heads with pipes to the plant.
    // [plant-scale] More wells on a bigger plant.
    let wells = (((3 + rng.random_range(0..3)) as f32 * c.plant_scale).round() as i32).clamp(2, 10);
    for k in 0..wells {
        let p = Vec2::new(lo.x + w * (0.15 + 0.7 * k as f32 / wells as f32), lo.y + d * (0.25 + 0.12 * (k % 2) as f32));
        if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 2.0 {
            continue;
        }
        f.bx(g, Metal, p.x, 1.0, p.y, Vec3::new(1.4, 2.0, 1.4), mul(pal.steel, 0.8));
        f.bx(g, Metal, p.x, 2.3, p.y, Vec3::new(0.5, 0.6, 0.5), mul(pal.metal_paint(4), 0.9));
        pipe_run(g, f, &[Vec3::new(p.x, 2.0, p.y), Vec3::new(p.x, 2.6, pc.y - 4.0), Vec3::new(pc.x, 2.6, pc.y - 4.0)], 0.35, mul(pal.steel, 0.9));
        // [r41-industry] The line's pipe stands every few meters, a fenced
        // wellhead with its valve wheel and a pressure gauge.
        g.lod(crate::surface::Lod::Mid, |g| {
            let legs = [(p, Vec2::new(p.x, pc.y - 4.0)), (Vec2::new(p.x, pc.y - 4.0), Vec2::new(pc.x, pc.y - 4.0))];
            for (a, b) in legs {
                let n = (a.distance(b) / 5.0) as i32;
                for i in 1..n {
                    let q = a.lerp(b, i as f32 / n as f32);
                    if c.inside_local(q) {
                        f.bx(g, Concrete, q.x, 0.15, q.y, Vec3::new(0.6, 0.3, 0.6), pal.concrete(0));
                        f.bx(g, Metal, q.x, 1.2, q.y, Vec3::new(0.14, 1.8, 0.14), mul(pal.steel, 0.6));
                        f.bx(g, Metal, q.x, 2.18, q.y, Vec3::new(0.9, 0.12, 0.2), mul(pal.steel, 0.6));
                    }
                }
            }
        });
        g.lod(crate::surface::Lod::Near, |g| {
            let wp = f.to_world(p.x, p.y);
            g.part(Matte).cylinder(Vec2::new(wp.x + 0.35, wp.y), 0.32, 0.32, 2.65, 2.7, 10, rgba([0.62, 0.1, 0.08]));
            g.part(Matte).cylinder(Vec2::new(wp.x - 0.4, wp.y), 0.1, 0.1, 2.0, 2.3, 8, rgba([0.9, 0.9, 0.88]));
            let pen = rect(p.x, p.y, 1.8, 1.8);
            if poly_inside(c, &pen) {
                for i in 0..4 {
                    let (a, b) = (pen[i], pen[(i + 1) % 4]);
                    g.part(Matte).beam(f.at2(a, 1.0), f.at2(b, 1.0), 0.04, rgba(SAFETY_YELLOW));
                    g.part(Matte).beam(f.at2(a, 0.0), f.at2(a, 1.0), 0.05, rgba(SAFETY_YELLOW));
                }
            }
        });
        // A wisp of steam from the bleed valve.
        let wp = f.to_world(p.x, p.y);
        g.part(Matte).cylinder(wp, 0.4, 0.9, 2.6, 5.0, 6, rgba([0.85, 0.86, 0.87]));
    }
    let front = c.front_face(&yard);
    fence_lot(g, c, &yard, 2.2, true);
    gatehouse(g, c, front.at(-front.len * 0.38, -2.4), 4.0, [0.78, 0.8, 0.8]);
    floodlight(g, c, front.at(front.len * 0.4, -1.5), 9.0);
    sign_board(g, c, rng, &front, 0.0, 2.6, (front.len * 0.3).min(8.0), 0.8);
}

/// [sc-cross] A quay crane's narrowest rail gauge (m): a feeder / Panamax
/// ship-to-shore crane runs on 15-19 m (Liebherr STS data sheet 2026); the
/// port widens it up to 19 m to stand its legs clear of the stacks.
pub const QUAY_CRANE_GAUGE: f32 = 15.25;

/// Warehouse at the gate, container stacks, straddle carriers and a ship-to-
/// shore crane on the quay at the back.
pub fn shipping_port(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.3, Asphalt, mul(pal.asphalt, 1.25));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    // Quay edge along the back.
    let quay = rect((lo.x + hi.x) * 0.5, hi.y - 2.0, w * 0.49, 1.6);
    if poly_inside(c, &quay) {
        extrude(g, f, Concrete, &quay, 0.0, 0.5, mul(pal.concrete(0), 0.9));
        for k in 0..((w / 9.0) as i32) {
            let u = lo.x + 4.0 + k as f32 * 9.0;
            // [r41-industry] A mushroom bollard (was a cube).
            let wq = f.to_world(u, hi.y - 1.0);
            g.part(Metal).cylinder(wq, 0.3, 0.24, 0.5, 1.05, 10, rgba(mul(pal.steel, 0.4)));
            g.part(Metal).cylinder_capped(wq, 0.42, 0.42, 1.05, 1.18, 10, true, true, rgba(mul(pal.steel, 0.4)));
        }
        // The quay's painted edge and its crane rails' drain covers (Mid).
        g.lod(Lod::Mid, |g| {
            ground(g, f, Paint, &rect((lo.x + hi.x) * 0.5, hi.y - 0.55, w * 0.49, 0.15), 0.51, SAFETY_YELLOW);
        });
    }
    // [r19-port2] (Harvey F10/F11/F15) With real boxes the port is laid
    // out round a one-way truck road: in at the left gate, up the left side
    // to the quay, along it under the crane, down the right side and out
    // at the right gate; the depot bays for the port's own lorries sit
    // between the office and the loading bays.
    let road = c.real_boxes.then(|| quay_road(c, lo, hi));
    // Shed by the gate (a narrow office beside the in-lane with the road).
    let shed = if road.is_some() { fit_inside(c, &rect(lo.x + 9.0, lo.y + d * 0.2, 2.5, d * 0.13)) } else { fit_inside(c, &rect(lo.x + w * 0.2, lo.y + d * 0.2, w * 0.16, d * 0.13)) };
    let shed_h = 9.0;
    let shed_col = mul(pick(rng, &pal.metal_paint), 0.8);
    extrude(g, f, Metal, &shed, 0.0, shed_h, shed_col);
    for (i, face) in c.faces(&shed).iter().enumerate() {
        if face.len > 8.0 && face.out.y < -0.5 {
            dock_door(g, c, face, 0.0, 5.0, 5.0, mul(pal.steel, 0.7), Dock::PLAIN, 211);
        }
        // [r41-industry] Sheet laps, salt rust, the office's window band
        // set in, a door.
        cladding(g, c, face, 0.0, shed_h, Metal, shed_col, 0x5B00 + i as u64);
        streaks(g, c, face, shed_h, (face.len / 4.0) as i32 + 1, Metal, shed_col, true, 0x5B10 + i as u64);
        if face.len > 4.0 && face.out.y > -0.5 {
            dressed_window_grid(g, c, face, 3.0, 1, 3.0, 3.0, 1.8, 1.1, 0.7, &WinLook::plain(mul(shed_col, 0.6)).unlit(), 0.0, 0x5B20 + i as u64);
        }
    }
    flat_roof_kit(g, c, &shed, shed_h, 0x5B30);
    // The gatehouse at the in-gate with its barrier.
    // Beside the truck road's in-lane (3.5 m in from the left edge), clear
    // of the office.
    let gp = Vec2::new(lo.x + 8.4, lo.y + 2.2);
    if road.is_some() && rect(gp.x, gp.y, 1.8, 1.5).iter().all(|q| !point_in_polygon(*q, &shed)) {
        gatehouse(g, c, gp, 3.0, [0.85, 0.86, 0.84]);
    }
    // Container stacks in rows.
    let colors = &pal.container_colors;
    // [r19-port] (Harvey F13: "enlarge these ports a little so that it can
    // handle at least 60 containers") With real boxes the rows run on past
    // the shed (they stand behind it), so the stacks hold at least 60.
    // [r19-port2] With the truck road: four rows of six between the lanes
    // (72 places, as before), clear of the quay lane.
    // [sc-cross] Where stacks stand, so the quay crane's legs keep off them.
    let mut stacks: Vec<Vec2> = Vec::new();
    for row in 0..if road.is_some() { 4 } else { 3 } {
        let v = if road.is_some() { lo.y + d * 0.41 + row as f32 * 5.0 } else { lo.y + d * (0.42 + row as f32 * 0.12) };
        let mut u = if road.is_some() { lo.x + 13.0 } else if c.real_boxes { lo.x + 8.0 } else { lo.x + w * 0.42 };
        while if road.is_some() { u + 6.4 < hi.x - 6.0 } else { u < hi.x - 8.0 } {
            if c.real_boxes {
                // [K34] The port's real boxes, three high.
                if poly_inside(c, &rect(u, v, 6.4, 1.4)) {
                    stacks.push(Vec2::new(u, v));
                    for t in 0..3 {
                        box_slot(g, c, u, v, 0.0, 0.0, t, true);
                    }
                }
                u += 13.0;
                continue;
            }
            let tiers = rng.random_range(1..4);
            if poly_inside(c, &rect(u, v, 6.4, 1.4)) {
                stacks.push(Vec2::new(u, v));
            }
            for t in 0..tiers {
                let col = crate::palette::at(colors, rng.random_range(0..colors.len().max(1)));
                if poly_inside(c, &rect(u, v, 6.4, 1.4)) {
                    container_unit(g, c, rng, u, v, 0.0, CONTAINER_40, CONTAINER_W, CONTAINER_H, t as f32 * CONTAINER_H, col);
                }
            }
            u += 13.0;
        }
    }
    // Ship-to-shore crane straddling the quay: legs, boom out over the water.
    // [sc-cross] Its rails 15.25-19 m apart (a feeder / Panamax STS crane's
    // gauge is 15-19 m, Liebherr STS data sheet; big ones run on 30.48 m):
    // the seaward rail stays 3 m in from the quay edge, under the boom's
    // hinge (`nd_sim::ports::CRANE_HINGE`), and the landside rail moves
    // back. They were 12 m apart. The gauge is the narrowest in that range
    // (in quarter meters) whose landside legs stand clear of the stacks.
    let cu = lo.x + w * 0.62;
    let sea_rail = hi.y - 3.0;
    let leg_clear = |y: f32| stacks.iter().all(|s| [cu - 8.0, cu + 8.0].iter().all(|x| (s.x - x).abs() > 6.4 + 0.8 || (s.y - y).abs() > 1.4 + 0.8));
    let gauge = (0..=15).map(|k| QUAY_CRANE_GAUGE + k as f32 * 0.25).find(|g| leg_clear(sea_rail - g)).unwrap_or(QUAY_CRANE_GAUGE);
    let land_rail = sea_rail - gauge;
    let legs = [Vec2::new(cu - 8.0, sea_rail), Vec2::new(cu + 8.0, sea_rail), Vec2::new(cu - 8.0, land_rail), Vec2::new(cu + 8.0, land_rail)];
    if c.all_inside(&legs) && poly_inside(c, &rect(cu, hi.y - 11.0, 9.5, 10.5)) {
        let crane = mul(pal.metal_paint(0), 1.0);
        for p in legs {
            f.bx(g, Metal, p.x, 14.0, p.y, Vec3::new(1.0, 28.0, 1.0), crane);
        }
        // [r41-industry] The crane's portal beams and sill beams, wheel
        // bogies on its rails, the trolley and cab under the girder, the
        // machinery house (Mid); the leg ladders (Near).
        let mv = (sea_rail + land_rail) * 0.5;
        g.lod(Lod::Mid, |g| {
            for v in [sea_rail, land_rail] {
                f.bx(g, Metal, cu, 12.5, v, Vec3::new(16.0, 1.0, 0.8), mul(crane, 0.92));
                f.bx(g, Metal, cu, 2.2, v, Vec3::new(16.0, 0.8, 0.8), mul(crane, 0.9));
                for u in [cu - 8.0, cu + 8.0] {
                    f.bx(g, Metal, u, 0.55, v, Vec3::new(3.0, 1.1, 1.3), mul(pal.steel, 0.45));
                }
                // The rail as far either way as the lot runs.
                let mut half = 14.0f32;
                while half > 9.0 && !(c.inside_local(Vec2::new(cu - half, v)) && c.inside_local(Vec2::new(cu + half, v))) {
                    half -= 0.5;
                }
                ground(g, f, Metal, &rect(cu, v, half, 0.12), 0.08, mul(pal.steel, 0.6));
            }
            for u in [cu - 8.0, cu + 8.0] {
                f.bx(g, Metal, u, 12.5, mv, Vec3::new(0.8, 1.0, gauge), mul(crane, 0.92));
            }
            f.bx(g, Metal, cu, 27.2, hi.y - 6.0, Vec3::new(3.0, 1.2, 3.4), mul(pal.steel, 0.55));
            f.bx(g, Metal, cu + 0.9, 25.9, hi.y - 6.0, Vec3::new(1.6, 1.5, 1.8), [0.85, 0.86, 0.84]);
            f.bx(g, Glass, cu + 0.9, 25.9, hi.y - 6.92, Vec3::new(1.4, 1.1, 0.04), pal.glass_dark);
            f.bx(g, Metal, cu, 30.6, land_rail + 1.0, Vec3::new(6.0, 3.2, 5.0), mul(crane, 0.85));
        });
        g.lod(Lod::Near, |g| {
            for p in legs {
                for s in [-0.2f32, 0.2] {
                    f.bx(g, Metal, p.x + 0.7, 14.0, p.y + s, Vec3::new(0.04, 26.0, 0.04), CHARCOAL);
                }
                for k in 0..80 {
                    f.bx(g, Metal, p.x + 0.7, 1.2 + k as f32 * 0.33, p.y, Vec3::new(0.03, 0.03, 0.4), CHARCOAL);
                }
            }
        });
        f.bx(g, Metal, cu, 28.5, (sea_rail + land_rail) * 0.5, Vec3::new(18.0, 1.4, gauge + 2.0), crane);
        // The boom reaches back over the land only as far as the lot allows;
        // the seaward part is drawn with the pier.
        f.bx(g, Metal, cu, 31.0, hi.y - 12.0, Vec3::new(2.0, 1.2, 18.0), mul(crane, 0.9));
        aviation_light_local(g, f, pal, cu, 32.0, hi.y - 3.0, 0.6);
    }
    // [r8] Lorry bays in front of the stacks, where the real lorries wait
    // for their boxes (the renderer drives the real straddle carrier and
    // stands the real lorries); else the old dressing.
    if c.real_boxes {
        if road.is_some() {
            // [r19-port2] Four rows of two up to the stacks (all eight the
            // sim has; three rows fitted before), and (F15) the depot bays
            // where the port's own lorries park, between the office and
            // the loading bays.
            lorry_bays(g, c, Vec2::new(lo.x + w * 0.42, lo.y + 1.5), Vec2::new(hi.x - 6.0, lo.y + d * 0.41 - 1.5), 8, 0.03);
            bay_row(g, c, Vec2::new(lo.x + 12.0, lo.y + 1.0), Vec2::new(lo.x + w * 0.42 - 0.5, lo.y + 1.1 + BAY_LEN), 0, 6, 0.03);
        } else {
            lorry_bays(g, c, Vec2::new(lo.x + w * 0.42, lo.y + 3.0), Vec2::new(hi.x - 4.0, (lo.y + d * 0.42 - 2.2).min(lo.y + 3.0 + BAY_LEN + 0.5)), 8, 0.03);
        }
    }
    if let Some(path) = road {
        paint_quay_road(g, c, &path);
    }
    // Straddle carriers and a lorry at the gate.
    for k in 0..if c.real_boxes { 0 } else { 2 } {
        let p = Vec2::new(lo.x + w * (0.5 + 0.2 * k as f32), lo.y + d * 0.3);
        if poly_inside(c, &rect(p.x, p.y, 3.0, 2.0)) {
            for (du, dv) in [(-2.4, -1.6), (2.4, -1.6), (-2.4, 1.6), (2.4, 1.6)] {
                f.bx(g, Metal, p.x + du, 3.5, p.y + dv, Vec3::new(0.4, 7.0, 0.4), mul(pal.metal_paint(3), 1.0));
            }
            f.bx(g, Metal, p.x, 7.2, p.y, Vec3::new(5.4, 0.8, 3.6), mul(pal.metal_paint(3), 0.9));
        }
    }
    let lorry = Vec2::new(lo.x + w * 0.38, lo.y + 6.0);
    if !c.real_boxes && vehicle_fits(c, lorry, 0.0, Vehicle::Truck) {
        let paint = pick(rng, &pal.metal_paint);
        vehicle(g, f, pal, rng, lorry, 0.0, 0.0, Vehicle::Truck, paint);
    }
    // [r41-industry] Painted slots under the stacks: where a box goes.
    if !stacks.is_empty() {
        g.lod(Lod::Mid, |g| {
            for st in &stacks {
                for (du, dv, hw, hd) in [(0.0, -1.35, 6.2, 0.06), (0.0, 1.35, 6.2, 0.06), (-6.15, 0.0, 0.06, 1.3), (6.15, 0.0, 0.06, 1.3)] {
                    let r = rect(st.x + du, st.y + dv, hw, hd);
                    if poly_inside(c, &r) {
                        ground(g, f, Paint, &r, 0.036, [0.82, 0.8, 0.7]);
                    }
                }
            }
        });
    }
    let front = c.front_face(&yard);
    fence_lot(g, c, &yard, 2.6, true);
    floodlight(g, c, front.at(-front.len * 0.4, -1.5), 14.0);
    floodlight(g, c, front.at(front.len * 0.4, -1.5), 14.0);
    floodlight(g, c, Vec2::new(lo.x + w * 0.35, hi.y - 6.0), 16.0);
    sign_board(g, c, rng, &front, -front.len * 0.15, 3.0, (front.len * 0.3).min(12.0), 1.0);
}

/// [r19-port2] (Harvey F10/F11) The port's one-way truck road, lot-local:
/// the in-gate at the front left, up the left side to the quay, the stop
/// under the crane, along the quay to the right side and down it to the
/// out-gate at the front right.
pub fn quay_road(c: &Ctx, lo: Vec2, hi: Vec2) -> [Vec2; 5] {
    let w = hi.x - lo.x;
    let _ = c;
    let (x_in, x_out, y_q) = (lo.x + 3.5, hi.x - 3.5, hi.y - 9.0);
    [Vec2::new(x_in, lo.y + 0.5), Vec2::new(x_in, y_q), Vec2::new(lo.x + w * 0.62, y_q), Vec2::new(x_out, y_q), Vec2::new(x_out, lo.y + 0.5)]
}

/// [r19-port2] Paint the truck road (edge lines, a dashed center on the
/// quay, arrows the way it runs) and hand its points to the renderer as
/// marker slots of tier [`QUAY_TIER`], in order, so the lorries drive it.
fn paint_quay_road(g: &mut Geometry, c: &Ctx, path: &[Vec2; 5]) {
    let f = &c.frame;
    let y = 0.045;
    let white = [0.62, 0.62, 0.58];
    let line = |g: &mut Geometry, a: Vec2, b: Vec2, wid: f32, col: [f32; 3]| {
        if !(c.inside_local(a) && c.inside_local(b)) {
            return;
        }
        let dir = (b - a).normalize_or_zero();
        let side = Vec2::new(-dir.y, dir.x) * wid * 0.5;
        let q = [f.at2(a - side, y), f.at2(b - side, y), f.at2(b + side, y), f.at2(a + side, y)];
        g.part(Matte).quad_facing(q, Vec3::Y, rgba(col));
    };
    const HALF: f32 = 2.0;
    for k in 0..path.len() - 1 {
        let (a, b) = (path[k], path[k + 1]);
        if a.distance(b) < 1.0 {
            continue;
        }
        let dir = (b - a).normalize_or_zero();
        let side = Vec2::new(-dir.y, dir.x);
        // Solid edges, stopping short of the corners.
        for s in [-HALF, HALF] {
            line(g, a + dir * HALF + side * s, b - dir * HALF + side * s, 0.12, white);
        }
        // Arrows every 14 m the way the lorries go.
        let len = a.distance(b);
        let mut t = 6.0;
        while t + 3.0 < len {
            let p = a + dir * t;
            line(g, p - dir * 1.4, p + dir * 0.6, 0.18, white);
            line(g, p + dir * 1.2, p + dir * 0.2 + side * 0.7, 0.16, white);
            line(g, p + dir * 1.2, p + dir * 0.2 - side * 0.7, 0.16, white);
            t += 14.0;
        }
    }
    // The stop line under the crane, across the quay lane.
    let (cr, dir) = (path[2], (path[3] - path[2]).normalize_or_zero());
    let side = Vec2::new(-dir.y, dir.x);
    line(g, cr + side * HALF, cr - side * HALF, 0.35, [0.5, 0.43, 0.16]);
    for p in path {
        g.box_slots.push(BoxSlot { at: f.at2(*p, 0.03), yaw: 0.0, tier: QUAY_TIER, forty: true });
    }
}

/// [r25-flags] The ferry hall's vaulted roof: panels along its arc, how far
/// the arc rises over its springing, the springing over the walls' heads
/// (the ring beam's depth), the shell's thickness and its eave past the
/// walls, meter.
pub const FERRY_ROOF_PANELS: usize = 12;
pub const FERRY_ROOF_RISE: f32 = 1.6;
pub const FERRY_ROOF_SPRING: f32 = 0.45;
pub const FERRY_ROOF_THICK: f32 = 0.25;
pub const FERRY_EAVE: f32 = 0.5;

/// [r25-viewdeck] The ferry terminal's hall, lot-local (what
/// [`ferry_terminal`] draws, for its shop row's signs).
pub fn ferry_hall(c: &Ctx) -> Option<Vec<Vec2>> {
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    Some(fit_inside(c, &rect((lo.x + hi.x) * 0.5, lo.y + d * 0.55, w * 0.32, d * 0.2)))
}

/// A glazed waiting hall with a curved roof, a canopy to the gangway, a
/// forecourt with a taxi rank, and a timetable board.
pub fn ferry_terminal(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.3, Paving, mul(pal.paving, 1.0));
    let (lo, hi) = bounds(&c.poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    let hall = ferry_hall(c).unwrap_or_default();
    let h = 7.0;
    let glass = pick(rng, &pal.glass);
    extrude(g, f, Glass, &hall, 0.0, h, glass);
    // A shallow vaulted roof.
    // [r25-flags] (PT30-4, Harvey: "floating panes on the roof of this
    // building") It was six flat strips, each at its own height on the
    // arc with up to a meter of air between one and the next and nothing
    // under them. Now one shell: sloped panels edge to edge along the arc
    // with an eave past the walls, a ring beam on the walls' heads under
    // it, and the two gable ends glazed up to the arc.
    let (hlo, hhi) = bounds(&hall);
    let cu = (hlo.x + hhi.x) * 0.5;
    let (hl, hd) = (hhi.x - hlo.x, hhi.y - hlo.y);
    let arc = |v: f32| {
        let t = ((v - (hlo.y - FERRY_EAVE)) / (hd + 2.0 * FERRY_EAVE)).clamp(0.0, 1.0);
        h + FERRY_ROOF_SPRING + FERRY_ROOF_RISE * (1.0 - (2.0 * t - 1.0).powi(2))
    };
    let steel = rgba(mul(pal.steel, 1.05));
    for k in 0..FERRY_ROOF_PANELS {
        let v = |j: usize| hlo.y - FERRY_EAVE + (hd + 2.0 * FERRY_EAVE) * j as f32 / FERRY_ROOF_PANELS as f32;
        let (v0, v1) = (v(k), v(k + 1));
        g.part(Metal).slab(f.at(cu, arc(v0), v0), f.at(cu, arc(v1), v1), hl + 2.0 * FERRY_EAVE, FERRY_ROOF_THICK, steel);
    }
    // The ring beam on the walls' heads, under the shell.
    for (u, v, su, sv) in [(cu, hlo.y, hl, 0.3), (cu, hhi.y, hl, 0.3), (hlo.x, (hlo.y + hhi.y) * 0.5, 0.3, hd), (hhi.x, (hlo.y + hhi.y) * 0.5, 0.3, hd)] {
        f.bx(g, Metal, u, h + FERRY_ROOF_SPRING * 0.5, v, Vec3::new(su, FERRY_ROOF_SPRING, sv), mul(pal.steel, 0.85));
    }
    // The gable ends: glass from the walls' heads up to the shell.
    for u in [hlo.x, hhi.x] {
        for k in 0..FERRY_ROOF_PANELS {
            let v = |j: usize| hlo.y + hd * j as f32 / FERRY_ROOF_PANELS as f32;
            let ring = |v: f32| {
                let top = arc(v) - FERRY_ROOF_THICK * 0.5;
                [f.at(u - 0.1, h, v), f.at(u + 0.1, h, v), f.at(u + 0.1, top, v), f.at(u - 0.1, top, v)]
            };
            g.part(Glass).frustum(&ring(v(k)), &ring(v(k + 1)), rgba(glass));
        }
    }
    for face in c.faces(&hall) {
        if face.out.y < -0.5 && face.len > 6.0 {
            entrance(g, c, rng, &face, 0.0, 4.0, 3.2);
        }
    }
    // [r41-industry] The curtain wall's frame: mullions every 1.5 m and two
    // transoms standing out of the glass, a granite plinth (Mid); the
    // shell's arched ribs over each bay (Mid).
    g.lod(Lod::Mid, |g| {
        let mull = mul(pal.steel, 0.55);
        for face in c.faces(&hall) {
            if face.len < 2.0 {
                continue;
            }
            let n = ((face.len / 1.5) as i32).clamp(1, 80);
            for k in 1..n {
                face.bx(g, f, Metal, -face.len * 0.5 + face.len * k as f32 / n as f32, h * 0.5, 0.06, Vec3::new(0.09, h, 0.12), mull);
            }
            for y in [3.0f32, 5.2] {
                face.bx(g, f, Metal, 0.0, y, 0.05, Vec3::new(face.len, 0.1, 0.1), mull);
            }
            face.bx(g, f, Stone, 0.0, 0.2, 0.08, Vec3::new(face.len + 0.16, 0.4, 0.16), [0.42, 0.42, 0.44]);
        }
        let ribs = ((hl / 6.0) as i32).max(1);
        for k in 0..=ribs {
            let u = hlo.x + hl * k as f32 / ribs as f32;
            for j in 0..FERRY_ROOF_PANELS {
                let v = |i: usize| hlo.y - FERRY_EAVE + (hd + 2.0 * FERRY_EAVE) * i as f32 / FERRY_ROOF_PANELS as f32;
                let (v0, v1) = (v(j), v(j + 1));
                g.part(Metal).beam(f.at(u, arc(v0) + FERRY_ROOF_THICK * 0.5 + 0.12, v0), f.at(u, arc(v1) + FERRY_ROOF_THICK * 0.5 + 0.12, v1), 0.22, rgba(mul(pal.steel, 0.7)));
            }
        }
    });
    // [r25-viewdeck] (PT30-4) The ground floor's shops on the street side:
    // the ticket office, and the cafe and kiosk the terminal lets.
    shop_row(g, c, rng, &hall);
    // Canopy from the hall to the back edge, where the gangway meets the pier.
    let v0 = hhi.y;
    let v1 = hi.y - 0.5;
    if v1 > v0 + 1.0 && poly_inside(c, &rect(cu, (v0 + v1) * 0.5, 1.8, (v1 - v0) * 0.5)) {
        f.bx(g, Metal, cu, 3.4, (v0 + v1) * 0.5, Vec3::new(3.2, 0.2, v1 - v0), mul(pal.steel, 0.9));
        for k in 0..=((v1 - v0) / 4.0) as i32 {
            let v = v0 + k as f32 * 4.0;
            for du in [-1.5, 1.5] {
                f.bx(g, Metal, cu + du, 1.7, v, Vec3::new(0.15, 3.4, 0.15), mul(pal.steel, 0.7));
            }
        }
    }
    // Timetable board and lamps on the forecourt.
    let front = c.front_face(&yard);
    // [r41-industry] Bollards along the drop-off, a bike rack by the door.
    g.lod(Lod::Near, |g| {
        let n = ((front.len * 0.6) / 1.6) as i32;
        for k in 0..n {
            let p = front.at(-front.len * 0.3 + k as f32 * 1.6, -2.2);
            if c.inside_local(p) && !point_in_polygon(p, &hall) {
                let w = f.to_world(p.x, p.y);
                g.part(Metal).cylinder_capped(w, 0.1, 0.1, 0.0, 0.95, 8, false, true, rgba([0.2, 0.21, 0.22]));
            }
        }
    });
    for k in 0..4 {
        let p = front.at(front.len * 0.38 + k as f32 * 0.8, -1.2);
        if c.inside_local(p) && !point_in_polygon(p, &hall) && distance_to_boundary(p, &c.lot_poly) > 0.8 {
            let d = f.dir3(front.out);
            g.lod(Lod::Near, |g| crate::props::bicycle(g, crate::props::Pose::along(f.at2(p, 0.0), Vec2::new(d.x, d.z)), crate::props::Bike::plain([0.2, 0.3, 0.5])));
        }
    }
    led_screen(g, c, rng, &front, front.len * 0.25, 2.2, 3.0, 1.4);
    for k in 0..3 {
        let p = Vec2::new(lo.x + w * (0.2 + 0.3 * k as f32), lo.y + d * 0.2);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.0 {
            lamp_post_in(g, c, p, 4.5, pal.lamp);
        }
    }
    // The taxi rank by the street, clear of the shops.
    let taxi = Vec2::new(lo.x + w * 0.22, lo.y + d * 0.1);
    if vehicle_fits(c, taxi, 0.0, Vehicle::Car) {
        vehicle(g, f, pal, rng, taxi, 0.0, 0.0, Vehicle::Car, [0.9, 0.75, 0.1]);
    }
    sign_board(g, c, rng, &front, -front.len * 0.25, 3.0, (front.len * 0.3).min(9.0), 0.9);
}

/// [r25-viewdeck] How deep the ferry hall's row of shops is, how high, and
/// the bays along it: the passage to the hall's doors in the middle, the
/// ticket office on one side, the cafe and the kiosk on the other (wide,
/// m, at full size; a short hall scales them down to [`SHOP_ROW_MIN`]).
pub const SHOP_ROW_DEPTH: f32 = 4.5;
pub const SHOP_ROW_H: f32 = 4.0;
pub const SHOP_PASSAGE: f32 = 5.0;
pub const SHOP_BAYS: [f32; 3] = [6.0, 8.0, 4.5];
pub const SHOP_ROW_MIN: f32 = 0.6;

/// [r25-viewdeck] The ferry hall's shop row as laid out on `hall` (lot-local):
/// its street face, and each bay's middle and width along it: [ticket
/// office, cafe, kiosk]. None for a hall too short for the row.
pub fn ferry_shop_bays(hall: &[Vec2]) -> Option<(super::Face, [(f32, f32); 3])> {
    let (hlo, hhi) = bounds(hall);
    let half = (hhi.x - hlo.x) * 0.5 - 0.5;
    let full = SHOP_PASSAGE * 0.5 + SHOP_BAYS[1] + SHOP_BAYS[2];
    let k = (half / full).min(1.0);
    if k < SHOP_ROW_MIN {
        return None;
    }
    let v = hlo.y - SHOP_ROW_DEPTH;
    let front = super::Face::new(Vec2::new(hlo.x, v), Vec2::new(hhi.x, v), Vec2::new(0.0, -1.0));
    let p = SHOP_PASSAGE * 0.5;
    let [office, cafe, kiosk] = SHOP_BAYS.map(|b| b * k);
    Some((front, [(-(p + office * 0.5), office), (p + cafe * 0.5, cafe), (p + cafe + kiosk * 0.5, kiosk)]))
}

/// [r25-viewdeck] The hall's ground-floor shops: a single-storey row along
/// its street face with the passage to its doors open in the middle; each
/// bay a shopfront of glass on a stall riser under a fascia, lit inside
/// after dark (window lights), with piers between. The ticket office (the
/// terminal's own) has its sign here; the cafe's and the kiosk's are their
/// tenants' (`shopfronts::draw_signs`, from `generate_building`).
fn shop_row(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, hall: &[Vec2]) {
    let Some((front, bays)) = ferry_shop_bays(hall) else { return };
    let f = &c.frame;
    let pal = c.palette;
    let wall = mul(pal.steel, 0.75);
    let warm = [1.0, 0.78, 0.5];
    for (k, &(t, w)) in bays.iter().enumerate() {
        // The bay's box, back to the hall's wall.
        front.bx(g, f, Panel, t, SHOP_ROW_H * 0.5, -SHOP_ROW_DEPTH * 0.5, Vec3::new(w, SHOP_ROW_H, SHOP_ROW_DEPTH), wall);
        front.bx(g, f, Metal, t, SHOP_ROW_H + 0.1, -SHOP_ROW_DEPTH * 0.5 + 0.1, Vec3::new(w + 0.2, 0.2, SHOP_ROW_DEPTH + 0.2), mul(pal.steel, 0.6));
        // Piers at its ends, the stall riser, the glass, lit inside.
        for e in [-0.5f32, 0.5] {
            front.bx(g, f, Concrete, t + e * (w - 0.3), SHOP_ROW_H * 0.5, 0.08, Vec3::new(0.3, SHOP_ROW_H, 0.16), mul(pal.stone, 0.9));
        }
        front.bx(g, f, Matte, t, 0.25, 0.07, Vec3::new(w - 0.6, 0.5, 0.14), DARK);
        let (gw, gy, gh) = (w - 0.7, 0.5 + 1.15, 2.3);
        front.glaze(g, c, t, gy, 0.125, gw, gh, Pane::Dark);
        // Lit inside after dark (the shop's lights, on while the terminal
        // runs: not a home's window that may be dark).
        let col = mul(warm, if k == 1 { 1.3 } else { 1.1 });
        let from = g.get(Glow).positions.len();
        front.decal(g, f, Glow, t, gy, 0.145, gw * 0.96, gh * 0.94, col);
        super::parts::mark_glow(g, from, super::parts::NIGHT_MARK);
        // Mullions: a door at one end, panes over the rest.
        let n = ((gw / 2.2).round() as i32).max(1);
        for j in 1..n {
            let x = t - gw * 0.5 + gw * j as f32 / n as f32;
            front.bx(g, f, Metal, x, gy, 0.17, Vec3::new(0.08, gh, 0.06), DARK);
        }
        // The fascia the signs hang on.
        front.bx(g, f, Matte, t, 3.3, 0.06, Vec3::new(w - 0.3, 0.9, 0.12), mul(DARK, 1.2));
    }
    // The ticket office's own sign and its window hatch.
    let (t, w) = bays[0];
    front.bx(g, f, Matte, t, 3.3, 0.35, Vec3::new((w * 0.8).min(5.0), 0.8, 0.16), DARK);
    super::eatout::neon_word(g, c, &front, t, 3.3, 0.45, (w * 0.12).min(0.42), b"TICKETS", [0.4, 1.6, 2.4]);
    front.bx(g, f, Metal, t + w * 0.25, 1.05, 0.3, Vec3::new(1.2, 0.08, 0.45), mul(pal.steel, 1.1));
    // A cafe's awning and its two tables out front when there is room.
    let (t, w) = bays[1];
    if c.reach_out(&front) > 3.5 {
        awning(g, c, rng, &front, t, 2.9, w * 0.9);
        for e in [-0.25f32, 0.25] {
            let p = front.at(t + e * w, 1.6);
            let wp = f.to_world(p.x, p.y);
            g.part(Metal).cylinder(wp, 0.04, 0.04, 0.0, 0.72, 6, rgba(DARK));
            g.part(Metal).cylinder_capped(wp, 0.35, 0.35, 0.72, 0.76, 10, false, true, rgba(mul(pal.steel, 1.1)));
        }
    }
    // The passage's canopy over the hall's doors.
    front.bx(g, f, Glass, 0.0, SHOP_ROW_H - 0.15, -SHOP_ROW_DEPTH * 0.5, Vec3::new(SHOP_PASSAGE, 0.1, SHOP_ROW_DEPTH), pal.glass_dark);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::Surface;

    /// A street along y = 0 and a lot `w` wide and `d` deep fronting it.
    fn lot(w: f32, d: f32) -> nd_sim::Lot {
        let mut roads = nd_sim::RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        let poly = vec![Vec2::new(-w * 0.5, 6.0), Vec2::new(w * 0.5, 6.0), Vec2::new(w * 0.5, 6.0 + d), Vec2::new(-w * 0.5, 6.0 + d)];
        nd_sim::zoning::make_lot(nd_sim::zoning::ZoneId::default(), nd_sim::LandUse::Industrial, poly, Vec2::new(0.0, 6.0 + d * 0.5), &roads).expect("a lot")
    }

    fn mesh(kind: nd_sim::PowerPlantKind, lot: &nd_sim::Lot, scale: f32) -> Geometry {
        let extras = super::super::Extras { plant: Some(kind), plant_scale: scale, ..Default::default() };
        super::super::generate_building(lot, nd_sim::LandUse::Industrial, 1, nd_sim::Tier::Mid, 1.0, 11, &super::super::BuildingRules::default(), &crate::palette::Palette::default(), &extras)
    }

    /// Length along the street and top of what `s` draws above `y0`.
    fn extent(g: &Geometry, s: Surface, y0: f32) -> (f32, f32) {
        let pts: Vec<[f32; 3]> = g.iter().filter(|(k, _)| *k == s).flat_map(|(_, m)| m.positions.iter().copied()).filter(|p| p[1] > y0).collect();
        let lo = pts.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        let hi = pts.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        (hi - lo, pts.iter().map(|p| p[1]).fold(0.0, f32::max))
    }

    /// [freight] On the same lot a bigger station is a longer hall of the
    /// same bays, the same height: composed, not stretched.
    #[test]
    fn hydro_and_tidal_stations_grow_by_bays_not_by_stretching() {
        let site = lot(120.0, 40.0);
        for (kind, surface, y0, bay) in [(nd_sim::PowerPlantKind::Hydro, Surface::Concrete, 11.0, HYDRO_BAY), (nd_sim::PowerPlantKind::Tidal, Surface::Panel, 7.0, TIDAL_BAY)] {
            let (lo, hi) = kind.size_range();
            let mut last = 0.0;
            let mut top = None;
            for scale in [lo, 1.0, hi] {
                let g = mesh(kind, &site, scale);
                assert_eq!(g.triangle_count(), mesh(kind, &site, scale).triangle_count(), "deterministic");
                let (len, h) = extent(&g, surface, y0);
                // Every bay fits across this lot in one row: the hall is
                // exactly its bays long.
                assert_eq!(bay_rows(scale, 114.0, 40.0, bay, 8.0).len(), 1);
                let bays = nd_sim::PowerPlantKind::turbine_bays(scale) as f32;
                assert!((len - bays * bay).abs() < 2.5, "{kind:?} at {scale}: hall {len} m for {bays} bays");
                assert!(len > last, "{kind:?}: longer with more bays");
                last = len;
                let t = *top.get_or_insert(h);
                assert!((h - t).abs() < 0.5, "{kind:?}: the same height ({h} and {t})");
            }
        }
        // A narrow lot: the bays in two rows, as many as fit across it.
        let hi = nd_sim::PowerPlantKind::Hydro.size_range().1;
        assert_eq!(bay_rows(1.0, 80.0, 40.0, HYDRO_BAY, 12.0), vec![3]);
        assert_eq!(bay_rows(1.0, 24.0, 60.0, HYDRO_BAY, 12.0), vec![2, 1], "three bays, two to a row");
        assert_eq!(bay_rows(hi, 24.0, 60.0, HYDRO_BAY, 12.0), vec![2, 2], "only what fits");
        assert_eq!(bay_rows(1.0, 24.0, 20.0, HYDRO_BAY, 12.0), vec![2], "too shallow for a second row");
        assert_eq!(bay_rows(1.0, 27.0, 20.0, HYDRO_BAY, 12.0), vec![3], "one row across more of the lot instead");
        // A bigger station on a narrow, deep lot draws more halls.
        let narrow = lot(26.0, 70.0);
        let (one, two) = (mesh(nd_sim::PowerPlantKind::Hydro, &narrow, 0.45), mesh(nd_sim::PowerPlantKind::Hydro, &narrow, 1.0));
        assert!(two.triangle_count() > one.triangle_count());
    }
}
