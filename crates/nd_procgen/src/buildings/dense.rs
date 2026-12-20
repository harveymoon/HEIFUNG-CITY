//! The dense city: Kowloon walled blocks, capsule hotels, stepped hillside
//! terraces, night market arcades and neon karaoke towers. Each changes
//! form with its floors.

use crate::trees::Species;
use super::hk;
use super::kit::*;
use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::Tier;
use rand::seq::IndexedRandom;
use rand::Rng;

/// A wall finish for a self-built block: surface and faded colour.
fn patchwork(c: &Ctx, rng: &mut impl Rng) -> (Surface, [f32; 3]) {
    let pal = c.palette;
    let (s, col) = match rng.random_range(0..5) {
        0 | 1 => (Plaster, pick(rng, &pal.plaster)),
        2 => (Concrete, pick(rng, &pal.concrete)),
        3 => (Panel, pick(rng, &pal.panel)),
        _ => (Brick, pick(rng, &pal.brick)),
    };
    (s, mul(col, (1.0 - 0.3 * c.wear) * rng.random_range(0.8..1.05)))
}

// ── Kowloon walled block ─────────────────────────────────────────────────────

pub fn walled_city(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let fh = c.fh().min(2.9);
    let poly = &c.poly;
    let form = Form::of(c.floors);
    let (lo, hi) = bounds(poly);
    let (base, nu, nv) = match form {
        Form::Low => ((c.floors as i32).clamp(3, 5), ((hi.x - lo.x) / 5.5).clamp(2.0, 5.0) as usize, 1 + ((hi.y - lo.y) > 18.0) as usize),
        // [sc-buildings] Blocks of mismatched height round the building's
        // own floors (they stood 3 to 4 floors over it).
        Form::Mid => ((c.floors as i32).clamp(5, 12), ((hi.x - lo.x) / 7.0).clamp(2.0, 4.0) as usize, ((hi.y - lo.y) / 9.0).clamp(1.0, 3.0) as usize),
        Form::High => ((c.floors as i32).clamp(10, 16), ((hi.x - lo.x) / 7.0).clamp(2.0, 4.0) as usize, ((hi.y - lo.y) / 9.0).clamp(1.0, 3.0) as usize),
    };
    let cells = split_cells(rng, poly, nu, nv);
    let cages = if c.tier == Tier::Low { 0.07 } else { 0.03 };
    // [r4-style] The Hong Kong detail (buildings/hk.rs) draws from its own
    // stream: `rng` runs as it always has, so the blocks, windows and signs
    // stand where they did.
    let mut d = hk::stream(c);
    let ledge_col = mul(pick(&mut d, &c.palette.concrete), 0.78 - 0.2 * c.wear);
    let ledge_depth = 1.4;
    let tone = hk::tile_tone(c, &mut d);
    let dress = hk::FlatDress { more_ac: if c.tier == Tier::High { 0.25 } else { 0.45 }, ledge_below: false, deep: true };
    for cell in &cells {
        let floors = (base + rng.random_range(-2..=2)).max(2);
        let h = floors as f32 * fh;
        let (s, col) = patchwork(c, rng);
        extrude(g, f, s, cell, 0.0, h, col);
        let banded = coin(&mut d, 0.35);
        let ledges = hk::ledge_faces(c, cell, poly, ledge_depth);
        for (fi, face) in c.faces(cell).into_iter().enumerate() {
            if face.len < 2.0 || !face_is_outer(&face, poly) {
                continue;
            }
            // Ground floor: shutters and shops on the street, blank elsewhere.
            if face.is_front {
                // The plain shopfront is drawn into nothing so `rng` runs on
                // as before; the Hong Kong shops take its place.
                c.signs.dry(|| storefront(&mut Geometry::default(), c, rng, &face, 0.0, fh));
                hk::shops(g, c, &mut d, &face, 0.0, fh);
            }
            let ledge = ledges.iter().find(|(i, _)| *i == fi).map(|(_, ext)| *ext);
            if let Some(ext) = ledge {
                hk::ledge(g, c, &face, fh + 0.05, ledge_depth.min(c.reach_out(&face) + 0.5), ext, ledge_col);
            }
            if banded && floors > 3 {
                hk::tile_bands(g, c, &face, fh, floors - 2, fh, tone);
            }
            hk::flat_windows_on(g, c, rng, &face, fh, floors - 1, fh, 1.7, 0.16 + 0.15 * c.style.clutter, cages, hk::FlatDress { ledge_below: ledge.is_some(), deep: false, ..dress }, None);
            grime(g, c, rng, &face, 0.0, h, 2.5);
            g.lod(Lod::Near, |g| laundry_poles(g, c, rng, &face, fh, floors - 1, fh, 0.2));
            graffiti(g, c, rng, &face, 0.0, fh * 1.2, 1.0 + c.wear);
            if face.is_front && rng.random_bool(0.6) {
                let (t, y) = (rng.random_range(-face.len * 0.3..face.len * 0.3), fh + 1.0 + rng.random_range(0.0..fh * 2.0));
                hanging_sign(g, c, rng, &face, t, y.max(fh + 0.6 + 0.8), 2.2, 1.6);
            }
            if !face.is_front {
                // A pipe run down the side, and neon on the street corner.
                if coin(&mut d, 0.5) {
                    let t = face.len * if coin(&mut d, 0.5) { 0.38 } else { -0.38 };
                    let n = d.random_range(1..=3);
                    hk::pipe_run(g, c, &mut d, &face, t, 0.0, h, fh, n);
                }
                if floors > 4 && coin(&mut d, 0.35) {
                    hk::corner_neon(g, c, &mut d, &face, hk::street_end(&face), fh + 0.8, ((floors - 2) as f32 * fh).min(fh * 5.0));
                }
            }
        }
        // Each roof is a different height: a step of parapets and junk.
        parapet_bare(g, c, cell, h, 0.7, 0.2, s, mul(col, 0.9));
        g.lod(Lod::Mid, |g| antenna_forest(g, c, rng, &offset_poly(cell, 0.4), h, 1.0));
        hk::roof_clutter(g, c, &mut d, cell, h, 0.7);
        // [r41-districts] Last on the roof: a hut and a tank where it is free.
        hk::roof_huts(g, c, cell, h);
    }
    // Pipes and cable bundles strung across the front.
    let front = c.front_face(poly);
    for k in 0..2 {
        let y = fh * (1.6 + k as f32 * 1.3);
        let a = f.at2(front.at(-front.len * 0.45, 0.25), y);
        let b = f.at2(front.at(front.len * 0.45, 0.25), y + 0.4);
        g.lod(Lod::Near, |g| g.part(Matte).wire(a, b, 0.6, 0.05, rgba(DARK)));
    }
}

// ── capsule hotel ────────────────────────────────────────────────────────────

pub fn capsule_hotel(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let poly = &c.poly;
    let form = Form::of(c.floors);
    // Capsule height and width: the Nakagin Capsule Tower's capsules are
    // 2.5 x 4.0 x 2.5 m (Kurokawa, 1972), one a floor.
    let pod = 2.5;
    // [sc-buildings] A capsule a floor, as many as the building has (it
    // drew 1 to 4 more).
    let floors = match form {
        Form::Low => (c.floors as i32).clamp(3, 4),
        Form::Mid => c.floors as i32,
        Form::High => (c.floors as i32).clamp(10, 18),
    };
    // One concrete core (two on a long lot) the pods plug into.
    let (lo, hi) = bounds(poly);
    let two = form != Form::Low && hi.x - lo.x > 28.0;
    let cores: Vec<Vec<Vec2>> = if two {
        let m = (lo.x + hi.x) * 0.5;
        let w = (hi.x - lo.x) * 0.18;
        [(lo.x + m) * 0.5, (m + hi.x) * 0.5].iter().map(|u| fit_inside(c, &rect(*u, (lo.y + hi.y) * 0.5, w, ((hi.y - lo.y) * 0.25).max(2.5)))).collect()
    } else {
        vec![fit_inside(c, &scale_poly(poly, 0.45))]
    };
    let core_col = mul(pick(rng, &pal.concrete), 0.95);
    let pod_cols = [mul(pick(rng, &pal.panel), 1.2), mul([0.82, 0.82, 0.8], 1.0 - 0.3 * c.wear)];
    let h = floors as f32 * pod;
    for core in &cores {
        extrude(g, f, Concrete, core, 0.0, h + 1.5, core_col);
        // Pods around the core on every floor above the lobby.
        for face in c.faces(core) {
            let room = distance_to_boundary(face.at(0.0, 0.0), poly).min(4.2);
            let depth = (room - 0.2).min(4.0);
            if face.len < pod || depth < 2.0 {
                continue;
            }
            let n = (face.len / (pod + 0.1)).floor() as i32;
            let col = pod_cols[rng.random_range(0..2)];
            for k in 1..floors {
                for i in 0..n {
                    if coin(rng, 0.08 + 0.2 * c.wear) {
                        continue; // a pod gone
                    }
                    let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32;
                    let y = k as f32 * pod + pod * 0.5;
                    // Endpoints of the pod must stand on the lot.
                    if !c.inside_local(face.at(t - pod * 0.5, depth)) || !c.inside_local(face.at(t + pod * 0.5, depth)) {
                        continue;
                    }
                    face.bx(g, f, Panel, t, y, depth * 0.5, Vec3::new(pod - 0.12, pod - 0.12, depth), col);
                    // [r41-shops] (second pass) A hood over the porthole (mid):
                    // each pod reads as a box with a window in it, not
                    // a tile.
                    g.lod(Lod::Mid, |g| {
                        face.bx(g, f, Panel, t, y + 0.78, depth + 0.12, Vec3::new(1.5, 0.1, 0.26), mul(col, 0.82));
                    });
                    // The round window: a dark ring and a lit or dark pane.
                    face.decal(g, f, Matte, t, y, depth + 0.02, 1.3, 1.3, DARK);
                    if coin(rng, c.lit_chance()) {
                        let col = mul(pick(rng, &c.style.window_colors), 0.8);
                        face.glaze(g, c, t, y, depth + 0.04, 0.95, 0.95, Pane::Lit(col));
                    } else {
                        face.glaze(g, c, t, y, depth + 0.04, 0.95, 0.95, Pane::Dark);
                    }
                }
            }
        }
        roof_gear(g, c, rng, core, h + 1.5, 1.0);
    }
    // Lobby at the street, a vertical sign up the core.
    let front = c.front_face(poly);
    extrude(g, f, Glass, &offset_poly(poly, 0.3), 0.0, pod, pal.glass(0));
    super::shopfronts::shop_row(g, c, rng, &front, 0.0, pod);
    let cf = c.front_face(&cores[0]);
    vertical_sign(g, c, rng, &cf, 0.0, pod * 1.5, (h - pod * 2.0).max(3.0));
    extrude(g, f, Concrete, &offset_poly(poly, 0.2), pod, pod + 0.3, core_col);
}

// ── hillside terraces ────────────────────────────────────────────────────────

pub fn hillside_steps(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let poly = &c.poly;
    let form = Form::of(c.floors);
    let (lo, hi) = bounds(poly);
    let tiers = match form {
        Form::Low => 2,
        Form::Mid => 3 + (hi.y - lo.y > 24.0) as usize,
        Form::High => 5,
    };
    // [sc-buildings] The building's floors over the tiers (it added 3).
    // [sc-cross] Every form: tier t tops out at its share of the building's
    // floors, rounded up, so the top tier has exactly the sim's floors (Mid
    // drew 2 a tier whatever they were: 6 or 8 for 5-9, a 6-floor one
    // 25.5 m tall) and every tier is at least a floor over the one before.
    let floors = c.floors.max(1) as usize;
    let top_of = |t: usize| ((t + 1) * floors).div_ceil(tiers).max(t + 1);
    let wall = mul(pick(rng, &pal.plaster), 1.15 - 0.3 * c.wear);
    let depth = (hi.y - lo.y) / tiers as f32;
    let mut stair_side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    for t in 0..tiers {
        // Each tier runs from its own front line to the back of the lot,
        // one step taller than the tier in front.
        let v0 = lo.y + t as f32 * depth;
        let band = clip_box(poly, lo.x, hi.x, v0, hi.y);
        if band.is_empty() {
            break;
        }
        let fl = top_of(t);
        let per = fl - if t == 0 { 0 } else { top_of(t - 1) };
        let h = fl as f32 * fh;
        let y0 = (fl - per) as f32 * fh;
        extrude(g, f, Plaster, &band, y0, h, wall);
        let front = c.front_face(&band);
        // The terrace face: glazing set back, a planted balustrade.
        let mut spec = WindowSpec::from_ctx(c);
        spec.w = 2.2;
        spec.h = fh * 0.7;
        spec.spacing = 3.0;
        spec.sill = fh * 0.15;
        spec.ac = 0.05;
        windows(g, c, rng, &front, y0, per as i32, fh, &spec);
        front.bx(g, f, Foliage, 0.0, h + 0.4, -0.5, Vec3::new(front.len * 0.9, 0.6, 0.8), mul(pal.foliage, rng.random_range(0.85..1.15)));
        front.bx(g, f, Concrete, 0.0, h + 0.15, -0.5, Vec3::new(front.len * 0.95, 0.3, 1.0), mul(wall, 0.9));
        if t > 0 && rng.random_bool(0.4) && front.len > 6.0 {
            // [sc-nature] [tree-size] A planter tree on this tier's roof
            // terrace (PLANTER_TREE_H), 1.5-2.5 m in from its front, its
            // crown 1 m clear of the next tier's facade. It stood at the
            // tier's floor, inside the building.
            let d_in = (depth * 0.4).clamp(1.5, 2.5);
            let room = if t + 1 < tiers { depth - d_in - crate::trees::FACADE_CLEAR } else { PLANTER_TREE_R };
            let p = front.at(rng.random_range(-front.len * 0.3..front.len * 0.3), -d_in);
            if distance_to_boundary(p, &c.lot_poly) > 1.8 && room >= 0.6 {
                crate::trees::tree(g, f.to_world(p.x, p.y), h, Species::Broadleaf, PLANTER_TREE_H, room.min(PLANTER_TREE_R), pal.bark, pal.foliage);
            }
        }
        for face in c.faces(&band) {
            if !face.is_front && face.len > 3.0 && face_is_outer(&face, poly) {
                windows(g, c, rng, &face, y0, per as i32, fh, &WindowSpec::from_ctx(c));
                grime(g, c, rng, &face, y0, h, 1.0);
            }
        }
        // Outdoor stair up to this terrace, at alternate ends.
        if t > 0 {
            let u = if stair_side > 0.0 { hi.x - 0.8 } else { lo.x + 0.8 };
            let rise = per as f32 * fh;
            let p0 = Vec2::new(u, v0 - depth * 0.5);
            if c.inside_local(p0) && c.inside_local(Vec2::new(u, v0 - 0.2)) && c.inside_local(Vec2::new(u, v0 - depth * 0.85)) && distance_to_boundary(Vec2::new(u, v0 - depth * 0.85), &c.lot_poly) > 0.4 {
                let (s, col) = outdoor_steel(c, mul(pal.steel, 0.7));
                let a = f.at(u, y0 - rise + 0.1, v0 - depth * 0.85);
                let b = f.at(u, y0 + 0.1, v0 - 0.2);
                g.part(s).slab(a, b, 1.0, 0.2, rgba(col));
            }
            stair_side = -stair_side;
        }
    }
    let front = c.front_face(poly);
    entrance(g, c, rng, &front, 0.0, 2.4, fh * 0.85);
    if form == Form::High {
        roof_gear(g, c, rng, &clip_box(poly, lo.x, hi.x, lo.y + (tiers - 1) as f32 * depth, hi.y), top_of(tiers - 1) as f32 * fh, 0.6);
    }
}

// ── night market arcade ──────────────────────────────────────────────────────

pub fn night_market(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let poly = offset_poly(&c.lot_poly, 0.6);
    let form = Form::of(c.floors);
    let (lo, hi) = bounds(&poly);
    ground(g, f, Paving, &poly, 0.04, mul(pal.paving, 0.8));
    let roof_y = 5.0;
    // Steel frame on posts over the whole lot, a ribbed roof above.
    let frame = offset_poly(&poly, 0.4);
    pilotis(g, c, &frame, 0.0, roof_y, 5.0, 0.25, Metal, mul(pal.steel, 0.6));
    let roof = offset_poly(&poly, 0.2);
    let tin = if c.wear > 0.4 { (Rust, pal.rust) } else { (Metal, mul(pick(rng, &pal.metal_paint), 0.75)) };
    if form == Form::Low {
        loft(g, f, tin.0, &roof, &scale_poly(&roof, 0.9), roof_y, roof_y + 1.2, tin.1);
    } else {
        // Upper floors over the market: a block bristling with signs.
        let fl = (c.floors as i32 - 1).clamp(2, 6);
        let fh = c.fh();
        let block = fit_inside(c, &offset_poly(&poly, 1.2));
        let (s, col) = patchwork(c, rng);
        extrude(g, f, s, &block, roof_y, roof_y + fl as f32 * fh, col);
        for face in c.faces(&block) {
            if face.len > 3.0 {
                dense_windows(g, c, rng, &face, roof_y, fl, fh, 2.0, 0.2, 0.02);
                // [r41-shops] (second pass) The patchwork's grain.
                let grain = match s {
                    Brick => super::facade_kit::Grain::Brick,
                    Panel | Metal => super::facade_kit::Grain::Panels(1.2, fh * 0.5),
                    _ => super::facade_kit::Grain::Render,
                };
                super::facade_kit::wall_grain(g, c, &face, roof_y, roof_y + fl as f32 * fh, col, grain);
            }
            if face.is_front {
                for k in 0..fl.min(3) {
                    let t = rng.random_range(-face.len * 0.25..face.len * 0.25);
                    sign_board(g, c, rng, &face, t, roof_y + k as f32 * fh + fh * 0.5, (face.len * 0.4).min(7.0), 0.9);
                }
                vertical_sign(g, c, rng, &face, face.len * 0.42, roof_y + 0.5, fl as f32 * fh - 1.0);
            }
        }
        extrude(g, f, tin.0, &roof, roof_y - 0.3, roof_y, tin.1);
        antenna_forest(g, c, rng, &offset_poly(&block, 0.5), roof_y + fl as f32 * fh, 0.6);
    }
    // Entrance arch with a big lit name board.
    let front = c.front_face(&poly);
    front.bx(g, f, Matte, 0.0, roof_y + 0.2, -0.3, Vec3::new(front.len * 0.7, 1.4, 0.3), DARK);
    let sc = pick(rng, &pal.sign_colors);
    let letters = ((front.len * 0.6 / 1.2) as i32).clamp(2, 10);
    for i in 0..letters {
        let t = -front.len * 0.3 + (i as f32 + 0.5) * front.len * 0.6 / letters as f32;
        front.decal(g, f, Glow, t, roof_y + 0.2, -0.13, 0.8, 1.0, mul(sc, 1.1 - 0.5 * c.wear));
    }
    // Two rows of stalls down a central aisle, lanterns and string lights.
    let aisle_u = (lo.x + hi.x) * 0.5;
    let rows = [lo.x + 2.0, hi.x - 2.0];
    let mut v = lo.y + 3.0;
    while v < hi.y - 2.0 {
        for (ri, u) in rows.iter().enumerate() {
            let p = Vec2::new(*u, v);
            if !(c.inside_local(p + Vec2::new(-1.6, -1.2)) && c.inside_local(p + Vec2::new(1.6, 1.2)) && c.inside_local(p + Vec2::new(1.6, -1.2)) && c.inside_local(p + Vec2::new(-1.6, 1.2))) {
                continue;
            }
            let face = Face::from_edge(Vec2::new(*u, v - 1.4), Vec2::new(*u, v + 1.4));
            let face = if ri == 0 { face } else { face.reversed() };
            // Counter, canopy, goods and a lit strip.
            let tc = mul(pick(rng, &pal.tarp_colors), 0.9);
            face.bx(g, f, Wood, 0.0, 0.5, 0.0, Vec3::new(2.6, 1.0, 1.4), pal.wood);
            face.bx(g, f, Tarp, 0.0, 2.6, 0.2, Vec3::new(3.0, 0.1, 2.0), tc);
            face.bx(g, f, Tarp, 0.0, 1.15, 0.0, Vec3::new(2.2, 0.3, 1.0), pick(rng, &pal.awning_colors));
            face.decal(g, f, Glow, 0.0, 2.35, 1.21, 2.4, 0.3, mul(pick(rng, &pal.sign_colors), 0.9 - 0.4 * c.wear));
            if rng.random_bool(0.4) {
                // Steam from a cooking pot.
                face.bx(g, f, Metal, 0.6, 1.25, 0.2, Vec3::new(0.5, 0.4, 0.5), mul(pal.steel, 0.8));
                face.bx(g, f, Tarp, 0.6, 1.9, 0.2, Vec3::new(0.4, 0.8, 0.4), [0.75, 0.75, 0.78]);
            }
        }
        // Lantern pair over the aisle.
        let lc = if rng.random_bool(0.6) { [2.0, 0.35, 0.2] } else { pal.lamp };
        let lp = Vec2::new(aisle_u + rng.random_range(-0.8..0.8), v);
        if c.inside_local(lp) && distance_to_boundary(lp, &c.lot_poly) > 0.5 {
            f.bx(g, Glow, lp.x, roof_y - 1.0, lp.y, Vec3::new(0.5, 0.7, 0.5), lc);
        }
        v += 3.4;
    }
    let n_lines = ((hi.y - lo.y) / 6.0) as i32;
    for k in 0..n_lines.max(1) {
        let vv = lo.y + 2.0 + k as f32 * 6.0;
        if c.inside_local(Vec2::new(lo.x + 0.8, vv)) && c.inside_local(Vec2::new(hi.x - 0.8, vv + 2.0)) {
            string_lights(g, f, Vec3::new(lo.x + 0.8, roof_y - 0.4, vv), Vec3::new(hi.x - 0.8, roof_y - 0.4, vv + 2.0), 9, *[pal.lamp, [1.6, 0.5, 0.9]].choose(rng).unwrap());
        }
    }
    // Plastic tables and stools in the aisle.
    for _ in 0..((hi.y - lo.y) / 5.0) as i32 {
        let p = Vec2::new(aisle_u + rng.random_range(-0.6..0.6), rng.random_range(lo.y + 2.0..hi.y - 1.5));
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.0 {
            f.bx(g, Matte, p.x, 0.38, p.y, Vec3::new(0.7, 0.06, 0.7), mul(pick(rng, &pal.awning_colors), 1.1));
            f.bx(g, Matte, p.x, 0.19, p.y, Vec3::new(0.08, 0.38, 0.08), CHARCOAL);
            for s in [-0.6f32, 0.6] {
                f.bx(g, Matte, p.x + s, 0.22, p.y, Vec3::new(0.3, 0.44, 0.3), [0.7, 0.15, 0.12]);
            }
        }
    }
    for face in c.faces(&poly) {
        if !face.is_front && face.len > 3.0 {
            graffiti(g, c, rng, &face, 0.0, 2.5, 0.6 + c.wear);
        }
    }
    market_dress(g, c, &poly, roof_y, &rows, aisle_u);
}

/// [r41-shops] What a covered night market has under its roof besides the
/// stalls: purlins and tie beams under the tin, a gutter along the front
/// and back with a downpipe at each end, a drain channel down the aisle
/// (mid); at each stall crates of stock stacked by the counter, a gas
/// bottle at the cooking ones, a price board, rubbish bags at the back,
/// wet patches on the paving (near, props from `crate::props`). Hash
/// picks: the stalls' own draws are untouched.
fn market_dress(g: &mut Geometry, c: &Ctx, poly: &[Vec2], roof_y: f32, rows: &[f32; 2], aisle_u: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let (lo, hi) = bounds(poly);
    let pick = |a: u64, b: u64| nd_sim::hash::mix2_01(nd_sim::hash::mix(c.seed, a), b);
    let steel = mul(pal.steel, 0.55);
    g.lod(Lod::Mid, |g| {
        // Purlins along the hall under the roof, tie beams across.
        let mut u = lo.x + 1.0;
        while u < hi.x - 0.5 {
            let (a, b) = (Vec2::new(u, lo.y + 0.6), Vec2::new(u, hi.y - 0.6));
            if c.spans_lot(a, b) {
                f.bx(g, Metal, u, roof_y - 0.12, (a.y + b.y) * 0.5, Vec3::new(0.08, 0.16, b.y - a.y), steel);
            }
            u += 2.5;
        }
        let mut v = lo.y + 2.5;
        while v < hi.y - 1.0 {
            let (a, b) = (Vec2::new(lo.x + 0.6, v), Vec2::new(hi.x - 0.6, v));
            if c.spans_lot(a, b) {
                f.bx(g, Metal, (a.x + b.x) * 0.5, roof_y - 0.32, v, Vec3::new(b.x - a.x, 0.2, 0.1), mul(steel, 0.9));
            }
            v += 5.0;
        }
        // The drain down the aisle.
        let (a, b) = (Vec2::new(aisle_u, lo.y + 1.0), Vec2::new(aisle_u, hi.y - 1.0));
        if c.spans_lot(a, b) {
            f.bx(g, Metal, aisle_u, 0.045, (a.y + b.y) * 0.5, Vec3::new(0.3, 0.012, b.y - a.y), [0.08, 0.08, 0.08]);
        }
        // Gutters on the long edges and a downpipe at each end.
        for face in c.faces(poly) {
            if face.len < 4.0 || c.reach_out(&face) < 0.2 {
                continue;
            }
            face.bx(g, f, Metal, 0.0, roof_y - 0.05, 0.35, Vec3::new(face.len - 0.4, 0.14, 0.16), mul(steel, 1.2));
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Metal, s * (face.len * 0.5 - 0.5), (roof_y - 0.1) * 0.5, 0.35, Vec3::new(0.09, roof_y - 0.1, 0.09), mul(steel, 1.2));
            }
        }
    });
    // The stalls stand where `night_market` put them: two rows, every 3.4 m.
    let mut v = lo.y + 3.0;
    let mut k = 0u64;
    while v < hi.y - 2.0 {
        for (ri, u) in rows.iter().enumerate() {
            let p = Vec2::new(*u, v);
            let fits = [(-1.6, -1.2), (1.6, 1.2), (1.6, -1.2), (-1.6, 1.2)].iter().all(|(du, dv)| c.inside_local(p + Vec2::new(*du, *dv)));
            if !fits {
                continue;
            }
            k += 1;
            // Behind the counter (away from the aisle) and beside it.
            let back = if ri == 0 { -1.0 } else { 1.0 };
            let side = if pick(0x5A11, k) < 0.5 { -1.0 } else { 1.0 };
            let q = Vec2::new(*u + back * 0.25, v + side * 1.65);
            if c.inside_local(q) {
                let w = f.to_world(q.x, q.y);
                let col = [[0.15, 0.3, 0.55], [0.6, 0.15, 0.1], [0.2, 0.45, 0.2], [0.55, 0.5, 0.15]][(pick(0x5A12, k) * 4.0) as usize % 4];
                crate::props::crate_stack(g, w, 0.04, f.yaw(), 1 + (pick(0x5A13, k) * 3.0) as u32, col, nd_sim::hash::mix(c.seed, k));
            }
            if pick(0x5A14, k) < 0.45 {
                let q = Vec2::new(*u + back * 1.0, v - side * 0.9);
                if c.inside_local(q) {
                    let col = [[0.15, 0.25, 0.5], [0.55, 0.12, 0.1], [0.5, 0.5, 0.48]][(pick(0x5A15, k) * 3.0) as usize % 3];
                    crate::props::gas_bottle(g, f.to_world(q.x, q.y), 0.04, 0.15, mul(col, 1.0 - 0.3 * c.wear));
                }
            }
            g.lod(Lod::Near, |g| {
                // A price board on a stick at the counter's aisle corner.
                let pb = Vec2::new(*u - back * 0.75, v + side * 1.0);
                f.bx(g, Wood, pb.x, 1.45, pb.y, Vec3::new(0.03, 0.5, 0.03), pal.wood);
                f.bx(g, Matte, pb.x, 1.75, pb.y, Vec3::new(0.04, 0.32, 0.45), [0.05, 0.06, 0.05]);
                // Rubbish bags at the back of every other stall.
                if pick(0x5A16, k) < 0.5 {
                    let rb = Vec2::new(*u + back * 1.2, v + side * 0.5);
                    if c.inside_local(rb) {
                        let w = f.to_world(rb.x, rb.y);
                        g.part(Matte).cylinder(w, 0.28, 0.18, 0.04, 0.6, 7, rgba([0.04, 0.04, 0.045]));
                    }
                }
                // Wet paving where they wash up.
                f.bx(g, Matte, *u - back * 1.1, 0.043, v, Vec3::new(0.9, 0.004, 1.6), mul(pal.paving, 0.55));
            });
        }
        v += 3.4;
    }
}

// ── neon tower ───────────────────────────────────────────────────────────────

/// [r23-fix] A neon board with no words: a dark board ringed with a tube
/// of light, two or three bars across it in a second colour, a dead tube
/// or two on a worn building.
#[allow(clippy::too_many_arguments)]
fn neon_panel(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32, h: f32) {
    let f = &c.frame;
    let a = mul(pick(rng, &c.palette.sign_colors), 1.6);
    let b = mul(pick(rng, &c.palette.sign_colors), 1.3);
    face.bx(g, f, Matte, t, y, 0.16, Vec3::new(w + 0.2, h + 0.2, 0.12), [0.05, 0.05, 0.07]);
    let tube = 0.07;
    // The ring round the edge.
    for dy in [-1.0f32, 1.0] {
        face.bx(g, f, Glow, t, y + dy * (h * 0.5 - 0.05), 0.25, Vec3::new(w - 0.1, tube, tube), a);
    }
    for dx in [-1.0f32, 1.0] {
        face.bx(g, f, Glow, t + dx * (w * 0.5 - 0.05), y, 0.25, Vec3::new(tube, h - 0.1, tube), a);
    }
    // Bars across, some dark where the gas has gone.
    let bars = if h > 1.6 { 3 } else { 2 };
    for k in 0..bars {
        let yy = y - h * 0.5 + h * (k as f32 + 1.0) / (bars as f32 + 1.0);
        if coin(rng, c.wear * 0.4) {
            continue;
        }
        let bw = w * rng.random_range(0.45f32..0.85);
        face.bx(g, f, Glow, t, yy, 0.25, Vec3::new(bw, tube, tube), b);
    }
}

/// [r23-fix] A corner blade with no name (where `vertical_sign` would
/// spell one): its dark board with two tubes of light up the edges and
/// rungs across.
fn neon_blade(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y0: f32, h: f32) {
    let f = &c.frame;
    let a = mul(pick(rng, &c.palette.sign_colors), 1.6);
    let w = 1.1;
    face.bx(g, f, Matte, t, y0 + h * 0.5, 0.8, Vec3::new(w + 0.2, h + 0.2, 0.3), [0.05, 0.05, 0.07]);
    for dx in [-1.0f32, 1.0] {
        face.bx(g, f, Glow, t + dx * w * 0.5, y0 + h * 0.5, 0.98, Vec3::new(0.07, h, 0.07), a);
    }
    let rungs = (h / 1.5).floor() as i32;
    for k in 0..rungs {
        if coin(rng, c.wear * 0.3) {
            continue;
        }
        face.bx(g, f, Glow, t, y0 + 0.75 + k as f32 * 1.5, 0.98, Vec3::new(w, 0.07, 0.07), a);
    }
}

pub fn neon_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let form = Form::of(c.floors);
    let (lo, hi) = bounds(&c.poly);
    // Narrow: a karaoke tower takes the front of the lot, a car lift behind.
    let td = ((hi.y - lo.y) * 0.7).clamp(8.0, 22.0);
    let body = clip_box(&c.poly, lo.x, hi.x, lo.y, lo.y + td);
    let body = if body.is_empty() { c.poly.clone() } else { body };
    let floors = match form {
        // At least 3: its signs are laid out for 3+ floors (on 1-2 floors they
        // floated over the roof). Drawing 1-2 floor lots at their real height
        // needs the signs reworked: todo.md (scale pass).
        Form::Low => (c.floors as i32).clamp(3, 4),
        // [sc-buildings] The building's floors (it drew 2 to 3 more).
        Form::Mid => c.floors as i32,
        Form::High => (c.floors as i32).clamp(10, 24),
    };
    let h = floors as f32 * fh;
    let dark = mul(pick(rng, &pal.panel), 0.45);
    extrude(g, f, Panel, &body, 0.0, h, dark);
    let front = c.front_face(&body);
    super::shopfronts::shop_row(g, c, rng, &front, 0.0, fh);
    // The front is signs from the first floor up: stacked boards of
    // different widths, a screen, and vertical blades on the corners.
    let mut y = fh + 0.6;
    let mut screen = false;
    // [r41-shops] Each board's place (centre, middle height, width and
    // height), for its brackets below.
    let mut boards: Vec<(f32, f32, f32, f32)> = Vec::new();
    while y < h - 1.5 {
        let bh = rng.random_range(1.0f32..2.2).min(h - y - 0.5);
        if !screen && bh > 1.6 && rng.random_bool(0.35) && front.len > 6.0 {
            led_screen(g, c, rng, &front, 0.0, y + bh * 0.5 + 0.6, front.len * 0.7, bh + 1.0);
            y += bh + 1.6;
            screen = true;
            continue;
        }
        let w = front.len * rng.random_range(0.45..0.85);
        let t = rng.random_range(-(front.len - w) * 0.5..=(front.len - w) * 0.5);
        // [r23-fix] Boards the sign plan has no business, to-let or ad for
        // are plain neon (since r22-signs they were left bare and the
        // style lost its look).
        boards.push((t, y + bh * 0.5, w, bh));
        if c.signs.has_board() {
            sign_board(g, c, rng, &front, t, y + bh * 0.5, w, bh);
        } else {
            neon_panel(g, c, rng, &front, t, y + bh * 0.5, w, bh);
        }
        y += bh + rng.random_range(0.3..1.0);
    }
    for side in [-1.0f32, 1.0] {
        let (t, y0, bh) = (side * (front.len * 0.5 - 0.7), fh + 0.5, (h - fh - 1.0).max(2.0));
        if c.signs.next_name().is_some() {
            vertical_sign(g, c, rng, &front, t, y0, bh);
        } else {
            neon_blade(g, c, rng, &front, t, y0, bh);
        }
    }
    for face in c.faces(&body) {
        if face.is_front || face.len < 3.0 {
            continue;
        }
        band_windows(g, c, rng, &face, fh, floors - 1, fh);
        if face_is_outer(&face, &c.poly) && rng.random_bool(0.5) {
            hanging_sign(g, c, rng, &face, -face.len * 0.3, fh * 2.0, 2.0, 3.0);
        }
        grime(g, c, rng, &face, 0.0, h, 1.5);
    }
    // Crown: a lit billboard frame, or a ring of light when tall.
    if form == Form::High {
        let ring = offset_poly(&body, 0.3);
        let lit = [mul(pick(rng, &pal.sign_colors), 1.0), mul(pick(rng, &pal.sign_colors), 0.8)];
        crown_frame(g, c, &ring, h, 5.0, 0.25, Matte, CHARCOAL, &[(5.0, 0.35, lit[0]), (1.0, 0.2, lit[1])]);
    } else {
        let p = poly_center(&body);
        let bw = (front.len * 0.8).min(9.0);
        if c.inside_local(p + Vec2::new(-bw * 0.5, 0.0)) && c.inside_local(p + Vec2::new(bw * 0.5, 0.0)) {
            billboard(g, c, rng, p, 0.0, h, bw, 3.0);
        }
    }
    roof_gear(g, c, rng, &body, h, 0.5);
    // [r41-shops] Behind the signs the front has its storeys' windows (it
    // was a blank wall between the boards), the boards' steel straps and
    // the cable runs feeding them (near), and the window bands of the
    // floors over the shops on a hash, so the stream above is as before.
    let mut wr = <rand_chacha::ChaCha8Rng as rand::SeedableRng>::seed_from_u64(nd_sim::hash::mix(c.seed, 0x4E0F));
    band_windows(g, c, &mut wr, &front, fh, floors - 1, fh);
    // [r41-shops] (second pass) Every face's bands with their mullions and
    // head shadows (mid), the render's grain.
    for face in c.faces(&body) {
        if face.len < 3.0 {
            continue;
        }
        super::facade_kit::band_depth(g, c, &face, fh, floors - 1, fh, 1.5, CHARCOAL, None);
        super::facade_kit::wall_grain(g, c, &face, 0.0, h, mul(pal.concrete.first().copied().unwrap_or(pal.stone), 0.7), super::facade_kit::Grain::Render);
    }
    g.lod(Lod::Near, |g| {
        // Two steel straps behind each board, between it and the wall,
        // showing a hand's width above and below it.
        for (t, yc, w, bh) in &boards {
            for s in [-1.0f32, 1.0] {
                front.bx(g, f, Metal, t + s * w * 0.35, *yc, 0.055, Vec3::new(0.08, bh + 0.6, 0.08), mul(pal.steel, 0.45));
            }
        }
        for k in 0..3 {
            let t = -front.len * 0.5 + 0.35 + k as f32 * 0.09;
            front.bx(g, f, Matte, t, (fh + h) * 0.5, 0.04, Vec3::new(0.035, h - fh, 0.035), DARK);
        }
    });
}
