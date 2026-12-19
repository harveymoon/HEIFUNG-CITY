//! Homes: container piles and brick walk-ups for the poor, concrete slabs and
//! courtyard blocks for the middle, glass and terraces for the rich (the
//! glass castle lives in `towers`).

use crate::trees::Species;
use super::kit::{band_dress, block_weather, cornice_brackets, glass_dress, replaced_frame, Lintel, Muntins, entry_dress, felt_roof, felt_roof_edges, home_windows, spot01, table_along, wall_grain, window_grid, Grain, SetIn};
use super::parts::*;
use super::{Ctx, Face};
use crate::mesh::MeshData;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::seq::IndexedRandom;
use rand::Rng;
use nd_sim::zoning::{point_in_polygon, polygon_area};

// ── the Stacks (their own module) ─────────────────────────────────────────────

pub use super::stacks::stacks;

// ── walk-up tenement ─────────────────────────────────────────────────────────

pub fn tenement(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    // [r25-dense] Rooftop storeys are drawn as a shack layer on the roof
    // (`c.floors` is already the mass under them).
    let floors = (c.floors as i32).clamp(3, 7);
    let h = floors as f32 * fh;
    let brick = mul(pick(rng, &pal.brick), 1.0 - 0.25 * c.wear);
    let poly = &c.poly;
    extrude(g, f, Brick, poly, 0.0, h, brick);
    // string courses and a cornice
    for k in 1..floors {
        cornice(g, c, poly, k as f32 * fh, 0.18, 0.08, Concrete, mul(c.style.trim_color, 1.2));
    }
    cornice(g, c, poly, h - 0.3, 0.6, 0.35, Concrete, mul(c.style.trim_color, 1.25));
    parapet(g, c, poly, h, 0.8, 0.3, Brick, brick);
    felt_roof(g, c, poly, h, 0.3);

    let mut spec = WindowSpec::from_ctx(c);
    spec.w = 1.0;
    spec.h = 1.5;
    spec.spacing = 2.4;
    // [r25-dense] Split flats: a unit (and a window) per room.
    spec.ac = 0.35 + 0.3 * c.wear + 0.22 * c.split as f32;
    spec.boarded = 0.15 + 0.5 * c.wear;
    let look = SetIn::for_wall(c, Brick, brick, spec.frame);
    let faces = c.faces(poly);
    for face in &faces {
        if face.len < 3.0 {
            continue;
        }
        home_windows(g, c, rng, face, 0.0, floors, fh, &spec, &look);
        let (slots, rows) = window_grid(face, &spec, 0.0, floors, fh);
        wall_grain(g, c, face, Brick, brick, 0.0, h, fh, Grain::Brick, &slots, &rows);
        // [r41-homes] The brackets under the cornice, on the piers.
        cornice_brackets(g, c, face, h - 0.6, 0.3, 0.9, Concrete, mul(c.style.trim_color, 1.1), &slots);
        // [r41-homes] Dirt at the foot, streaks off the cornice and the sills.
        block_weather(g, c, face, Brick, brick, h - 0.65, Some((&spec, 0.0, floors, fh)));
        grime(g, c, rng, face, 0.0, h, 2.5);
        graffiti(g, c, rng, face, 0.0, fh, 1.3);
        downpipes(g, c, rng, face, h);
        if c.split > 0 {
            split_dress(g, c, face, floors, fh);
        }
    }
    let front = c.front_face(poly);
    // Stoop and door.
    entrance(g, c, rng, &front, -front.len * 0.25, 1.6, 2.6);
    plinth_steps(g, c, &front, -front.len * 0.25);
    // Fire escape on the longest non-front face, or the front when there is nothing else.
    let fe = faces.iter().filter(|x| !x.is_front && x.len > 6.0).max_by(|a, b| a.len.total_cmp(&b.len)).copied().unwrap_or(front);
    fire_escape(g, c, rng, &fe, 0.0, 0.0, floors, fh);
    // Ground floor shop on big frontages.
    let shop = front.len > 12.0 && rng.random_bool(0.6);
    if shop {
        let sub = Face::from_edge(front.at(0.0, 0.0), front.at(front.len * 0.5, 0.0));
        storefront(g, c, rng, &sub, 0.0, fh);
    }
    // [r41-homes] The intercom and number by the door; the bin store
    // along the front where no shop has it.
    entry_dress(g, c, &front, -front.len * 0.25, 0.0, 1.6, false, !shop && front.len * 0.25 > 5.5);
    roof_gear(g, c, rng, poly, h, 1.0 + c.style.clutter);
    // Laundry lines on the roof.
    let (lo, hi) = bounds(&offset_poly(poly, 1.5));
    if hi.x - lo.x > 6.0 {
        for k in 0..2 {
            let v = lo.y + (hi.y - lo.y) * (0.3 + 0.4 * k as f32);
            if !c.inside_local(Vec2::new(lo.x + 1.0, v)) || !c.inside_local(Vec2::new(hi.x - 1.0, v)) {
                continue;
            }
            let a = f.at(lo.x + 1.0, h + 2.0, v);
            let b = f.at(hi.x - 1.0, h + 2.0, v);
            f.bx(g, Matte, lo.x + 1.0, h + 1.0, v, Vec3::new(0.08, 2.0, 0.08), CHARCOAL);
            f.bx(g, Matte, hi.x - 1.0, h + 1.0, v, Vec3::new(0.08, 2.0, 0.08), CHARCOAL);
            g.part(Matte).wire(a, b, 0.2, 0.03, rgba(DARK));
            // [r13-detail] The washing is the household layer's.
            g.washing.push(crate::surface::WashLine { a, b, sag: 0.2, window: false });
            for _ in 1..5 {
                let _ = pick(rng, &pal.tarp_colors);
            }
        }
    }
    if c.rooftop > 0 {
        rooftop_shacks(g, c, poly, h, c.rooftop);
    }
    if c.rooftop == 0 && rng.random_bool(0.4) {
        let p = Vec2::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
        let bw = (hi.x - lo.x).min(9.0);
        if [-0.5f32, 0.5].iter().all(|s| nd_sim::zoning::point_in_polygon(p + Vec2::new(s * bw, 0.0), poly)) {
            billboard(g, c, rng, p, 0.0, h, bw, 3.0);
        }
    }
}

/// [r25-dense] (Harvey's answer 4) A walk-up whose flats are split: steel
/// cages over the windows (the poor's balconies), a washing pole out of
/// the window above each, from the first floor up; more of them the
/// further it is split. Hashed per slot (no draws: the rest of the style
/// stays as it was).
fn split_dress(g: &mut Geometry, c: &Ctx, face: &Face, floors: i32, fh: f32) {
    if face.len < 4.0 {
        return;
    }
    let f = &c.frame;
    let slots = ((face.len - 1.4) / 2.4).floor().max(1.0) as i32;
    let step = (face.len - 1.4) / slots as f32;
    let share = 0.25 * c.split.min(2) as f32;
    let cage = mul(c.palette.steel, 0.55);
    for k in 1..floors {
        for i in 0..slots {
            let r = nd_sim::hash::hash01(c.seed ^ 0x5B11_7C46, (k * 64 + i) as u64, face.a.x.to_bits() as u64);
            if r >= share {
                continue;
            }
            let t = -(face.len - 1.4) * 0.5 + (i as f32 + 0.5) * step;
            let y = k as f32 * fh + 0.15;
            // The cage: a floor, a roof and the bars' grille, 0.5 m proud.
            face.bx(g, f, Metal, t, y, 0.28, Vec3::new(1.5, 0.06, 0.56), cage);
            face.bx(g, f, Metal, t, y + 1.55, 0.28, Vec3::new(1.5, 0.06, 0.56), cage);
            face.decal(g, f, Matte, t, y + 0.78, 0.56, 1.5, 1.5, mul(cage, 0.8));
            // The washing pole above it.
            let a = f.at2(face.at(t - 0.4, 0.6), y + 1.7);
            let b = f.at2(face.at(t + 0.4, 1.4), y + 1.75);
            g.part(Matte).wire(a, b, 0.0, 0.025, rgba(DARK));
            g.washing.push(crate::surface::WashLine { a, b, sag: 0.05, window: true });
        }
    }
}

/// [r25-dense] Rooftop storeys on a full walk-up: a layer of tin and
/// board rooms over most of the roof, a step in from the parapet, one
/// layer a storey.
pub(super) fn rooftop_shacks(g: &mut Geometry, c: &Ctx, poly: &[Vec2], h: f32, storeys: u8) {
    let f = &c.frame;
    let (lo, hi) = bounds(&offset_poly(poly, 1.2));
    if hi.x - lo.x < 4.0 || hi.y - lo.y < 4.0 {
        return;
    }
    let tin = [mul(c.palette.steel, 0.8), [0.42, 0.36, 0.30], [0.30, 0.38, 0.42]];
    let sh = 2.7;
    for s in 0..storeys.min(2) {
        let y0 = h + 0.3 + s as f32 * sh;
        let inset = s as f32 * 1.0;
        let (x0, x1, z0, z1) = (lo.x + inset, hi.x - inset, lo.y + inset, hi.y - inset);
        let cols = ((x1 - x0) / 3.5).floor().max(1.0) as i32;
        let w = (x1 - x0) / cols as f32;
        for i in 0..cols {
            let r = nd_sim::hash::hash01(c.seed ^ 0x2007_5AC4, (s as i32 * 32 + i) as u64, 0);
            let x = x0 + (i as f32 + 0.5) * w;
            let d = (z1 - z0) * (0.55 + 0.35 * r);
            let z = z0 + d * 0.5;
            if !c.inside_local(Vec2::new(x, z)) {
                continue;
            }
            let col = tin[(r * 3.0) as usize % 3];
            f.bx(g, if r < 0.5 { Metal } else { Wood }, x, y0 + sh * 0.5, z, Vec3::new(w * 0.92, sh, d), col);
            // A lit window in each room.
            f.bx(g, Glow, x, y0 + sh * 0.55, z - d * 0.5 - 0.02, Vec3::new(0.8, 0.7, 0.04), mul(c.palette.lamp, 0.8));
        }
    }
}

fn plinth_steps(g: &mut Geometry, c: &Ctx, face: &Face, t: f32) {
    let col = mul(c.palette.stone, 1.3);
    for k in 0..3 {
        face.bx(g, &c.frame, Stone, t, 0.08 + k as f32 * 0.16, 0.6 - k as f32 * 0.2, Vec3::new(2.4, 0.16, 0.4), col);
    }
}

// ── brutalist block ──────────────────────────────────────────────────────────

pub fn brutalist(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let advert = rng.random_bool(0.45);
    brutalist_block_with(g, c, rng, false, advert, true);
}

/// Stacked concrete slabs with alternating overhangs, recessed window bands,
/// fins and optional LED adverts. `monumental` floats the mass on pilotis.
pub fn brutalist_block(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, monumental: bool, advert: bool) {
    brutalist_block_with(g, c, rng, monumental, advert, false);
}

/// [`brutalist_block`]; `homes`: [r41-homes] a block of flats' weather and
/// door (concrete streaks under every slab's edge, dirt at the foot, the
/// intercom, letter boxes and bin store by the entrance).
fn brutalist_block_with(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, monumental: bool, advert: bool, homes: bool) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let concrete = mul(pick(rng, &pal.concrete), 1.0 - 0.3 * c.wear);
    let floors = c.floors as i32;
    let slab_count = if floors >= 6 { rng.random_range(2..=3) } else if floors >= 3 { rng.random_range(1..=2) } else { 1 };
    let mut remaining = floors;
    let mut y = 0.0;
    let mut slabs: Vec<(Vec<Vec2>, f32, f32)> = Vec::new(); // (poly, y0, h)
    for i in 0..slab_count {
        let fl = if i == slab_count - 1 { remaining } else { (remaining / (slab_count - i)).max(1) };
        remaining -= fl;
        let h = fl as f32 * fh;
        let base = if i == 0 { c.poly.clone() } else { scale_poly(&c.poly, rng.random_range(0.72..0.95)) };
        let poly = if i == 0 { base } else { fit_inside(c, &shift_poly(&base, Vec2::new(rng.random_range(-1.8..1.8), rng.random_range(-1.2..1.2)))) };
        slabs.push((poly, y, h));
        y += h;
    }
    let ground_h = if monumental { fh * 1.6 } else { fh };

    for (si, (poly, y0, h)) in slabs.iter().enumerate() {
        let (y0, h) = (*y0, *h);
        if si == 0 && monumental {
            extrude(g, f, Concrete, poly, y0 + ground_h, y0 + h, concrete);
            pilotis(g, c, &offset_poly(poly, 0.8), y0, y0 + ground_h, 4.0, 0.9, Concrete, concrete);
            plinth(g, c, poly, 2, 0.3, 1.2, Concrete, mul(concrete, 0.85));
            // lit lobby core
            let core = scale_poly(poly, 0.45);
            extrude(g, f, Glass, &core, 0.0, ground_h, pal.glass_dark);
            curtain_lights(g, c, rng, &core, 0.0, 1, ground_h);
        } else {
            extrude(g, f, Concrete, poly, y0, y0 + h, concrete);
        }
        // Over the pilotis the floors start where the mass does (1.6 floor
        // heights up), not one floor up: the first band hung under it.
        let start = if si == 0 && monumental { ground_h } else { 0.0 };
        let fl = if start > 0.0 { ((h - start) / fh + 0.05).floor().max(0.0) as i32 } else { (h / fh).round() as i32 };
        for k in 0..fl {
            cornice(g, c, poly, y0 + start + k as f32 * fh + fh * 0.95, 0.35, 0.25, Concrete, mul(concrete, 1.08));
        }
        for face in c.faces(poly) {
            if face.len < 4.0 {
                continue;
            }
            band_windows(g, c, rng, &face, y0 + start, fl, fh);
            if face.is_front {
                let fins = ((face.len / 3.2) as i32).max(2);
                for k in 0..=fins {
                    let t = -face.len * 0.5 + k as f32 * (face.len / fins as f32);
                    face.bx(g, f, Concrete, t, y0 + h * 0.5, 0.3, Vec3::new(0.35, h, 0.6), mul(concrete, 1.05));
                }
            }
            grime(g, c, rng, &face, y0, y0 + h, 1.5);
            if homes {
                block_weather(g, c, &face, Concrete, concrete, y0 + h - 0.06, None);
                // [r41-homes] (third pass) The strips' mullions and head
                // shadow, the precast panels' joints and tones.
                band_dress(g, c, &face, y0 + start, fl, fh, mul(c.style.trim_color, 0.7));
                // [r41-homes] (fifth pass) The panels between the strips,
                // never over their glass (`band_windows`' strips).
                let strips: Vec<(f32, f32)> = (0..fl).map(|k| y0 + start + k as f32 * fh + fh * 0.55).map(|y| (y - fh * 0.23, y + fh * 0.23)).collect();
                wall_grain(g, c, &face, Concrete, concrete, y0 + start, y0 + h, fh, Grain::Panels { w: 3.6 }, &[(0.0, face.len * 0.92)], &strips);
            }
        }
    }
    let top = y;
    let (tpoly, _, _) = slabs.last().unwrap().clone();
    if homes {
        // [r41-homes] (sixth pass) A block of flats' roofs from a few
        // blocks: the top slab behind an upstand with its coping, each
        // slab's roof in bitumen felt (the bare concrete read as one pale
        // lid on every slab), the lower slabs' terraces flush to their
        // edge with no parapet.
        parapet(g, c, &tpoly, top, 0.6, 0.25, Concrete, mul(concrete, 0.95));
        for (si, (poly, y0, h)) in slabs.iter().enumerate() {
            if si + 1 == slabs.len() {
                felt_roof(g, c, poly, top, 0.25);
            } else {
                felt_roof_edges(g, c, poly, y0 + h, &vec![0.0; poly.len()]);
            }
        }
    }
    roof_gear(g, c, rng, &tpoly, top, 0.8 + c.style.clutter);
    if coin(rng, c.rules.roof_antenna_chance) {
        antenna_mast(g, c, poly_center(&tpoly), top, rng.random_range(4.0..10.0));
    }
    if advert {
        let (p0, _, h0) = &slabs[0];
        let front = c.front_face(p0);
        let sw = (front.len * rng.random_range(0.35..0.6)).min(14.0);
        let sh = (sw * 0.56).min(h0 * 0.6);
        let st = rng.random_range(-(front.len * 0.5 - sw * 0.5).max(0.0)..=(front.len * 0.5 - sw * 0.5).max(0.0));
        led_screen(g, c, rng, &front, st, (h0 * 0.55).max(sh * 0.5 + fh), sw, sh);
        if rng.random_bool(0.5) {
            let (lo, hi) = bounds(&tpoly);
            let bw = ((hi.x - lo.x) * 0.7).min(16.0);
            let at = Vec2::new((lo.x + hi.x) * 0.5, lo.y + 2.5);
            if [-0.5f32, 0.5].iter().all(|s| nd_sim::zoning::point_in_polygon(at + Vec2::new(s * bw, 0.0), &tpoly)) {
                billboard(g, c, rng, at, 0.0, top, bw, ((hi.x - lo.x) * 0.28).min(6.0));
            }
        }
    }
    let front = c.front_face(&slabs[0].0);
    if !monumental {
        entrance(g, c, rng, &front, 0.0, 2.6, 3.0);
        if homes {
            entry_dress(g, c, &front, 0.0, 0.0, 3.2, true, true);
        }
    }
}

// ── balcony slab ─────────────────────────────────────────────────────────────

pub fn balcony_slab(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let floors = (c.floors as i32).clamp(4, 14);
    let h = floors as f32 * fh;
    let wall = mul(pick(rng, &pal.plaster), 1.0 - 0.25 * c.wear);
    let poly = &c.poly;
    extrude(g, f, Plaster, poly, 0.0, h, wall);
    let slab = mul(pick(rng, &pal.concrete), 1.1);
    let rail = mul(c.style.trim_color, 0.8);
    for face in c.faces(poly) {
        if face.len < 6.0 {
            continue;
        }
        let n = (face.len / 4.2).floor().max(1.0) as i32;
        let step = face.len / n as f32;
        for k in 1..floors {
            let y = k as f32 * fh;
            for i in 0..n {
                let t = -face.len * 0.5 + (i as f32 + 0.5) * step;
                balcony(g, c, &face, t, y, step * 0.86, 1.5, slab, rail);
                // door and window behind
                face.decal(g, f, Matte, t, y + 1.2, 0.03, 2.2, 2.3, c.style.trim_color);
                if coin(rng, c.lit_chance()) {
                    let col = mul(pick(rng, &c.style.window_colors), 0.8);
                    face.glaze(g, c, t, y + 1.2, 0.05, 2.0, 2.1, Pane::Lit(col));
                } else {
                    face.glaze(g, c, t, y + 1.2, 0.05, 2.0, 2.1, Pane::Dark);
                }
                // [r41-homes] (third pass) The balcony door's frame: a
                // door and a side light, the head's shadow on the glass.
                let (frame, bars) = replaced_frame(c, &face, t, y + 1.2, 0.15 + 0.3 * c.wear, c.style.trim_color, Muntins::Cross);
                g.lod(Lod::Mid, |g| glass_dress(g, c, &face, t, y + 1.2, 2.0, 2.1, frame, bars));
                if coin(rng, c.style.clutter * 0.5) {
                    face.bx(g, f, Tarp, t + step * 0.2, y + 0.9, 1.0, Vec3::new(0.6, 0.5, 0.6), pick(rng, &pal.tarp_colors));
                }
            }
        }
        // ground floor
        let mut spec = WindowSpec::from_ctx(c);
        spec.spacing = 3.0;
        home_windows(g, c, rng, &face, 0.0, 1, fh, &spec, &SetIn::for_wall(c, Plaster, wall, spec.frame));
        block_weather(g, c, &face, Plaster, wall, h - 0.02, Some((&spec, 0.0, 1, fh)));
        // [r41-homes] (third pass) The render's repairs, cracks and fade.
        let (slots, rows) = window_grid(&face, &spec, 0.0, 1, fh);
        wall_grain(g, c, &face, Plaster, wall, 0.0, h, fh, Grain::Render, &slots, &rows);
        balcony_life(g, c, &face, floors, fh, n, step, rail);
        grime(g, c, rng, &face, 0.0, h, 1.2);
    }
    parapet(g, c, poly, h, 1.0, 0.25, Plaster, wall);
    // [r41-homes] (sixth pass) The roof in felt inside the parapet (it was
    // the bare pale slab from a few blocks).
    felt_roof(g, c, poly, h, 0.25);
    // lift and stair core rising above the roof
    let core = fit_inside(c, &shift_poly(&scale_poly(poly, 0.22), Vec2::new(c.fw * 0.2, 0.0)));
    extrude(g, f, Concrete, &core, h, h + 3.5, mul(slab, 0.9));
    roof_gear(g, c, rng, poly, h, 0.6 + c.style.clutter * 0.5);
    let front = c.front_face(poly);
    entrance(g, c, rng, &front, 0.0, 2.4, 2.8);
    entry_dress(g, c, &front, 0.0, 0.0, 2.4 + 0.6, true, true);
    bollards(g, c, &front, 4, 2.0);
}

/// [r41-homes] What a balcony slab's balconies hold beyond their slab and
/// panel: a steel top rail and corner posts on each, and on some a pot of
/// plants, a satellite dish clamped to the rail or a storage box (hashed
/// by the balcony's place; the household layer brings the washing).
#[allow(clippy::too_many_arguments)]
fn balcony_life(g: &mut Geometry, c: &Ctx, face: &Face, floors: i32, fh: f32, n: i32, step: f32, rail: [f32; 3]) {
    use crate::surface::Lod;
    let f = &c.frame;
    let w = step * 0.86;
    let depth = 1.5;
    for k in 1..floors {
        let y = k as f32 * fh;
        for i in 0..n {
            let t = -face.len * 0.5 + (i as f32 + 0.5) * step;
            g.lod(Lod::Near, |g| {
                face.bx(g, f, Metal, t, y + 1.235, depth - 0.04, Vec3::new(w, 0.05, 0.06), mul(rail, 0.85));
                // [r41-homes] The posts' four sides only (their ends are
                // in the slab and under the rail): 8 triangles, not 12.
                for s in [-1.0f32, 1.0] {
                    post_sides(g, c, face, t + s * (w * 0.5 - 0.03), y + 0.13, y + 1.23, depth - 0.04, 0.05, mul(rail, 0.85));
                }
                let r = spot01(c, 0xBA1C, face.at(t, 0.0), k as u64);
                if r < 0.22 {
                    let q = face.at(t + w * 0.32, depth - 0.35);
                    crate::props::planter(g, f.to_world(q.x, q.y), y + 0.11, crate::props::Planter::Pot { seed: (r * 1.0e6) as u64 }, 0.2, [0.5, 0.3, 0.2], mul(c.palette.foliage, 0.9));
                } else if r < 0.3 {
                    face.bx(g, f, Matte, t - w * 0.3, y + 0.4, depth - 0.5, Vec3::new(0.8, 0.6, 0.5), [0.55, 0.55, 0.5]);
                }
            });
        }
    }
}

/// [r41-homes] A square post `w` thick from `y0` to `y1`, `t` along `face`
/// and `d` out, drawn as its four sides (its ends sit in what it joins).
#[allow(clippy::too_many_arguments)]
fn post_sides(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y0: f32, y1: f32, d: f32, w: f32, color: [f32; 3]) {
    let f = &c.frame;
    let (a, o) = (f.dir3(face.tangent) * (w * 0.5), f.dir3(face.out) * (w * 0.5));
    let base = f.at2(face.at(t, d), y0);
    let up = Vec3::Y * (y1 - y0);
    let col = rgba(color);
    let pm = g.part(Metal);
    for (side, along) in [(o, a), (-o, -a), (a, -o), (-a, o)] {
        let c0 = base + side;
        pm.quad_facing([c0 - along, c0 + along, c0 + along + up, c0 - along + up], side, col);
    }
}

// ── courtyard block ──────────────────────────────────────────────────────────

pub fn courtyard(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    courtyard_with(g, c, rng, false);
}

/// [pt-visual] A courtyard block; `luxe` is the high-end version a big
/// garden-tower lot gets (F41): white plaster, tall glass, a planted roof
/// on every wing and a pool in the garden court.
fn courtyard_with(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, luxe: bool) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let floors = (c.floors as i32).clamp(3, 8);
    let h = floors as f32 * fh;
    let wall = if luxe { mul(pick(rng, &pal.plaster), 1.25) } else { mul(pick(rng, &pal.brick), 1.0 - 0.2 * c.wear) };
    let skin = if luxe { Plaster } else { Brick };
    let poly = &c.poly;
    let mut spec = WindowSpec::from_ctx(c);
    spec.spacing = 2.6;
    spec.w = 1.2;
    spec.h = 1.6;
    if luxe {
        spec.w = 2.0;
        spec.h = fh * 0.62;
        spec.spacing = 2.8;
        spec.sill = (fh - spec.h) * 0.4;
        spec.ac = 0.0;
        spec.boarded = 0.0;
    }
    // [pt-visual] The wings are the ring between the lot's outline and the
    // courtyard: one quad per edge, sharing its inner corners with the next
    // wing, so every outer and inner face has a wall behind it (F39: wings
    // were boxes shortened on a wedge while their windows ran the whole
    // edge, so windows floated in the air at the sharp corners). A lot too
    // small or too twisted for a ring is one solid block.
    let Some((inner, depth)) = courtyard_ring(poly) else {
        extrude(g, f, skin, poly, 0.0, h, wall);
        for face in c.faces(poly) {
            if face.len >= 4.0 {
                flats_face(g, c, rng, &face, floors, fh, &spec, skin, wall, h);
                grime(g, c, rng, &face, 0.0, h, 1.2);
            }
        }
        cornice(g, c, poly, h - 0.3, 0.5, 0.3, Concrete, mul(c.style.trim_color, 1.2));
        parapet(g, c, poly, h, 0.7, 0.3, skin, wall);
        let front = c.front_face(poly);
        entrance(g, c, rng, &front, 0.0, 2.4, 2.8);
        if luxe {
            green_roof(g, c, poly, h);
        } else {
            roof_gear(g, c, rng, poly, h, 0.8);
        }
        return;
    };
    let n = poly.len();
    let wings: Vec<Vec<Vec2>> = (0..n).map(|i| vec![poly[i], poly[(i + 1) % n], inner[(i + 1) % n], inner[i]]).collect();
    for wing in &wings {
        extrude(g, f, skin, wing, 0.0, h, wall);
    }
    for face in c.faces(poly) {
        if face.len < 4.0 {
            continue;
        }
        flats_face(g, c, rng, &face, floors, fh, &spec, skin, wall, h);
        // [r41-homes] Dirt at the foot, streaks off the cornice and sills.
        block_weather(g, c, &face, skin, wall, h - 0.65, Some((&spec, 0.0, floors, fh)));
        grime(g, c, rng, &face, 0.0, h, 1.2);
    }
    // Inner faces look onto the courtyard.
    for face in c.faces(&inner) {
        let inward_face = Face::from_edge(face.b, face.a);
        if inward_face.len < 3.0 {
            continue;
        }
        flats_face(g, c, rng, &inward_face, floors, fh, &spec, skin, wall, h);
        block_weather(g, c, &inward_face, skin, wall, h - 0.05, Some((&spec, 0.0, floors, fh)));
        for k in 1..floors {
            balcony(g, c, &inward_face, 0.0, k as f32 * fh, (inward_face.len * 0.9).min(6.0), 1.2, mul(pick(rng, &pal.concrete), 1.1), c.style.trim_color);
        }
    }
    cornice(g, c, poly, h - 0.3, 0.5, 0.3, Concrete, mul(c.style.trim_color, 1.2));
    if !luxe {
        for face in c.faces(poly).iter().filter(|x| x.len >= 4.0) {
            cornice_brackets(g, c, face, h - 0.55, 0.25, 1.2, Concrete, mul(c.style.trim_color, 1.1), &window_grid(face, &spec, 0.0, floors, fh).0);
        }
    }
    parapet(g, c, poly, h, 0.7, 0.3, skin, wall);
    // The courtyard's own parapet, the wall seen from inside.
    let inner_rev: Vec<Vec2> = inner.iter().rev().copied().collect();
    parapet(g, c, &inner_rev, h, 0.7, 0.3, skin, wall);
    // Courtyard garden.
    ground(g, f, Paving, &inner, 0.05, pal.paving);
    let cc = poly_center(&inner);
    let r = inradius(&inner);
    if luxe && r > 6.0 && point_in_polygon(cc, &inner) {
        pool(g, c, cc.x, cc.y, (r * 0.9).min(14.0), (r * 0.5).min(6.0));
        for k in 0..6 {
            let a = k as f32 / 6.0 * std::f32::consts::TAU + 0.3;
            let p = cc + Vec2::new(a.cos(), a.sin()) * r * 0.75;
            if point_in_polygon(p, &inner) && distance_to_boundary(p, &inner) > 1.5 {
                tree_in(g, f, pal, p, 4.0, 3.0, pal.foliage);
            }
        }
    } else if r > 3.0 && point_in_polygon(cc, &inner) {
        tree_in(g, f, pal, cc, 4.5, 4.0, pal.foliage);
        for k in 0..3 {
            let a = k as f32 / 3.0 * std::f32::consts::TAU;
            let p = cc + Vec2::new(a.cos(), a.sin()) * r * 0.55;
            if !point_in_polygon(p, &inner) {
                continue;
            }
            lamp_post(g, f, p, 3.2, pal.lamp);
            bench_world(g, f.to_world(p.x + 0.8, p.y), f.yaw() + a, pal.wood, CHARCOAL);
        }
    }
    // Arched gateway on the front.
    let front = c.front_face(poly);
    front.bx(g, f, Matte, 0.0, 2.2, -depth * 0.5, Vec3::new(3.4, 4.4, depth + 0.3), DARK);
    // [r41-homes] Its intercom, number and letter boxes.
    entry_dress(g, c, &front, 0.0, 0.0, 3.4, true, false);
    front.bx(g, f, Glow, 0.0, 4.0, -depth * 0.5, Vec3::new(2.0, 0.1, 1.0), mul(pal.lamp, 0.8));
    // Roof gear on the wings' roofs, not over the courtyard: the two
    // longest wings carry it.
    let mut by_len: Vec<usize> = (0..n).collect();
    by_len.sort_by(|&a, &b| poly[(b + 1) % n].distance(poly[b]).total_cmp(&poly[(a + 1) % n].distance(poly[a])));
    if luxe {
        for wing in &wings {
            green_roof(g, c, wing, h);
        }
        return;
    }
    for &i in by_len.iter().take(2) {
        roof_gear(g, c, rng, &wings[i], h, 0.8);
    }
    // [r41-homes] Felt on the wings' roofs (they were the wall's brick).
    // [r41-homes] (sixth pass) Inside the outer and the courtyard's
    // parapets (0.3 m thick; the felt ran under them and the moss out
    // through the wall), and on across the diagonal joins between wings,
    // where there is no parapet and no dirt strip.
    for wing in &wings {
        felt_roof_edges(g, c, wing, h, &[0.3, 0.0, 0.3, 0.0]);
    }
}

/// [r41-homes] (third pass) One face of a block of flats (walls of `s` in
/// `wall`, `h` high): [`windows`]' openings set into the wall
/// ([`home_windows`]) and the wall's material ([`wall_grain`]).
#[allow(clippy::too_many_arguments)]
fn flats_face(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, floors: i32, fh: f32, spec: &WindowSpec, s: crate::surface::Surface, wall: [f32; 3], h: f32) {
    home_windows(g, c, rng, face, 0.0, floors, fh, spec, &SetIn::for_wall(c, s, wall, spec.frame));
    let grain = match s.base() {
        Brick => Grain::Brick,
        Concrete | Panel => Grain::Panels { w: 3.6 },
        _ => Grain::Render,
    };
    let (slots, rows) = window_grid(face, spec, 0.0, floors, fh);
    wall_grain(g, c, face, s, wall, 0.0, h, fh, grain, &slots, &rows);
}

/// [pt-visual] The courtyard of a courtyard block: the lot's outline offset
/// inward by the wing depth, every vertex kept so edge `i` of the courtyard
/// is the back of wing `i`. Shallower wings are tried before giving up;
/// `None` when no ring fits (the courtyard would turn inside out, cross
/// itself or leave the lot).
pub(crate) fn courtyard_ring(poly: &[Vec2]) -> Option<(Vec<Vec2>, f32)> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    let area = polygon_area(poly);
    let ir = inradius(poly);
    let depth0 = (ir * 0.42).clamp(5.0, 10.0);
    for depth in [depth0, depth0 * 0.8, 5.0f32.min(depth0)] {
        if depth > ir * 0.7 {
            continue;
        }
        let inner = offset_edges(poly, &vec![depth; n]);
        let a = polygon_area(&inner);
        if a.signum() != area.signum() || a.abs() < 30.0 || a.abs() >= area.abs() {
            continue;
        }
        if nd_sim::geom::self_intersects(&inner) || !inner.iter().all(|q| point_in_polygon(*q, poly) && distance_to_boundary(*q, poly) > 2.0) {
            continue;
        }
        // Every wing must keep its own side of the courtyard: no wing quad
        // may fold over (inner edge running backwards against its outer one).
        let folded = (0..n).any(|i| (poly[(i + 1) % n] - poly[i]).dot(inner[(i + 1) % n] - inner[i]) <= 0.0);
        if folded {
            continue;
        }
        return Some((inner, depth));
    }
    None
}

// ── crystal towers ───────────────────────────────────────────────────────────

pub fn crystal(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    let height = c.height().max(fh * 8.0);
    let lit_chance = c.lit_chance();
    let shards = rng.random_range(1..=3);
    let max_r = (inradius(&c.poly) * 0.95).max(3.0);
    let mut shard_centers: Vec<(Vec2, Vec2, f32)> = Vec::new();
    let mut shard_radii: Vec<f32> = Vec::new();

    let podium_h = fh * 1.2;
    extrude(g, f, Stone, &c.poly, 0.0, podium_h, mul(pal.stone, 1.4));
    let front = c.front_face(&c.poly);
    front.decal(g, f, Glow, 0.0, podium_h * 0.5, 0.05, front.len * 0.8, podium_h * 0.5, mul(c.style.window_color(0), 0.8));
    let pc = poly_center(&c.poly);

    for s in 0..shards {
        let main = s == 0;
        let r = if main { max_r * rng.random_range(0.7..0.95) } else { max_r * rng.random_range(0.35..0.6) };
        let h = if main { height } else { height * rng.random_range(0.35..0.8) };
        let sides = *[4usize, 5, 6, 6, 7, 8].choose(rng).unwrap();
        let rot = rng.random_range(0.0..std::f32::consts::TAU);
        let local = if main { pc } else { pc + Vec2::new(rng.random_range(-max_r * 0.6..max_r * 0.6), rng.random_range(-max_r * 0.6..max_r * 0.6)) };
        let center = f.to_world(local.x, local.y);
        let taper = rng.random_range(0.25..0.75);
        let lean = Vec2::new(rng.random_range(-0.12..0.12), rng.random_range(-0.12..0.12)) * h;
        // The top ring must stay over the podium: lean at most what the
        // taper frees up.
        let top_center = center + lean.clamp_length_max((max_r / 0.95 - r * taper - 0.3).clamp(0.0, r * 0.8));
        let bottom = MeshData::ngon(center, r, sides, rot, podium_h);
        let top = MeshData::ngon(top_center, r * taper, sides, rot + rng.random_range(-0.4..0.4), podium_h + h);
        let glass = pick(rng, &pal.glass);
        g.part(Glass).frustum(&bottom, &top, rgba(mul(glass, 1.0 - 0.3 * c.wear)));
        shard_grain(g, c, &bottom, &top, center, top_center, h, fh);
        shard_centers.push((center, top_center, h));
        shard_radii.push(r);
        let floors_here = (h / fh) as i32;
        for k in 1..floors_here {
            if !coin(rng, lit_chance) {
                continue;
            }
            let t0 = k as f32 / floors_here as f32;
            let t1 = t0 + 0.35 / floors_here as f32;
            let ring = |t: f32| -> Vec<Vec3> {
                bottom
                    .iter()
                    .zip(top.iter())
                    .map(|(b, tp)| {
                        let p = b.lerp(*tp, t);
                        let cc = Vec3::new(center.x, 0.0, center.y).lerp(Vec3::new(top_center.x, 0.0, top_center.y), t);
                        p + Vec3::new(p.x - cc.x, 0.0, p.z - cc.z) * 0.02
                    })
                    .collect()
            };
            let wc = pick(rng, &c.style.window_colors);
            let col = rgba(mul(wc, rng.random_range(0.5..0.9)));
            window_light(g, c, |g| g.part(Glow).frustum(&ring(t0), &ring(t1), col));
        }
        let crown = top.iter().fold(Vec3::ZERO, |a, p| a + *p) / top.len() as f32;
        if main {
            // A faceted, lit cap rather than a needle: the top ring lifted
            // into a short shallow prism with a glowing seam.
            let cap_top = MeshData::ngon(top_center, r * taper * 0.55, sides, rot + 0.3, podium_h + h + (r * taper * 0.6).clamp(1.5, 5.0));
            g.part(Glass).frustum(&top, &cap_top, rgba(mul(glass, 1.15)));
            g.part(Glow).frustum(&top.iter().map(|p| *p + Vec3::Y * 0.02).collect::<Vec<_>>(), &top.iter().map(|p| *p + Vec3::Y * 0.22).collect::<Vec<_>>(), rgba(mul(pal.window_cold, 0.8)));
            let top_y = cap_top[0].y;
            aviation_light(g, pal, Vec3::new(crown.x, top_y + 0.15, crown.z), 0.4);
        } else {
            aviation_light(g, pal, Vec3::new(crown.x, podium_h + h + 0.15, crown.z), 0.4);
        }
    }
    if shard_centers.len() >= 2 && rng.random_bool(0.6) {
        let (b0, t0, h0) = shard_centers[0];
        let (b1, t1, h1) = shard_centers[1];
        let y = podium_h + h0.min(h1) * rng.random_range(0.3..0.6);
        let p0 = b0.lerp(t0, (y - podium_h) / h0);
        let p1 = b1.lerp(t1, (y - podium_h) / h1);
        let mid = (p0 + p1) * 0.5;
        let d = p1 - p0;
        g.part(Glass).boxed(Vec3::new(mid.x, y, mid.y), Vec3::new(d.length() + 2.0, 2.2, 2.5), d.y.atan2(d.x), rgba(pal.glass(0)));
        g.part(Matte).boxed(Vec3::new(mid.x, y - 1.2, mid.y), Vec3::new(d.length() + 2.0, 0.3, 2.6), d.y.atan2(d.x), rgba(pal.steel));
    }
    for k in 0..4 {
        let t = -front.len * 0.375 + k as f32 * front.len * 0.25;
        front.bx(g, f, Glow, t, 0.45, -0.8, Vec3::new(0.25, 0.9, 0.25), mul(pal.lamp, 0.7));
    }
    entrance(g, c, rng, &front, 0.0, 3.0, podium_h * 0.8);
    crystal_podium(g, c, podium_h, &shard_centers.iter().zip(&shard_radii).map(|((b, _, _), r)| (*b, *r)).collect::<Vec<_>>());
}

/// [r41-homes] A glass shard's grain (from its `bottom` ring to its `top`,
/// axis from `center` to `top_center`, `h` tall in floors of `fh`): the
/// slab edge at every floor as a dark band round the glass (`Lod::Mid`, it
/// reads as floors from blocks away) and the vertical mullions on every
/// facet about 1.6 m apart, heavier at the corners (`Lod::Near`).
#[allow(clippy::too_many_arguments)]
fn shard_grain(g: &mut Geometry, c: &Ctx, bottom: &[Vec3], top: &[Vec3], center: Vec2, top_center: Vec2, h: f32, fh: f32) {
    let n = bottom.len();
    if n < 3 || h < fh * 2.0 {
        return;
    }
    let frame = mul(c.palette.steel, 0.55);
    let axis = |t: f32| Vec3::new(center.x, 0.0, center.y).lerp(Vec3::new(top_center.x, 0.0, top_center.y), t);
    // A point of the shard at height fraction `t` on the ring between
    // corner `i` and the next at `s`, pushed `off` of its distance out.
    let at = |i: usize, s: f32, t: f32, off: f32| -> Vec3 {
        let j = (i + 1) % n;
        let p = bottom[i].lerp(bottom[j], s).lerp(top[i].lerp(top[j], s), t);
        let cc = axis(t);
        p + Vec3::new(p.x - cc.x, 0.0, p.z - cc.z) * off
    };
    let floors = (h / fh) as i32;
    g.lod(Lod::Mid, |g| {
        let m = g.part(Metal);
        for k in 1..floors {
            let t0 = (k as f32 * fh - 0.32) / h;
            let t1 = (k as f32 * fh + 0.08) / h;
            let lo: Vec<Vec3> = (0..n).map(|i| at(i, 0.0, t0, 0.026)).collect();
            let hi: Vec<Vec3> = (0..n).map(|i| at(i, 0.0, t1, 0.026)).collect();
            m.frustum(&lo, &hi, rgba(frame));
        }
    });
    // [r41-homes] (third pass) The mullions read from a few blocks (mid;
    // they were near): the glass reads as framed panes, not one sheet.
    g.lod(Lod::Mid, |g| {
        let m = g.part(Metal);
        for i in 0..n {
            let j = (i + 1) % n;
            let len = bottom[i].distance(bottom[j]);
            let cols = (len / 1.6).floor().max(1.0) as i32;
            for k in 0..cols {
                let s = k as f32 / cols as f32;
                let w = if k == 0 { 0.16 } else { 0.07 };
                let (b, t) = (at(i, s, 0.0, 0.024), at(i, s, 1.0, 0.024));
                let along = (bottom[j] - bottom[i]).normalize_or_zero() * (w * 0.5);
                let along_t = (top[j] - top[i]).normalize_or_zero() * (w * 0.5);
                let out = (b - axis(0.0)).with_y(0.0).normalize_or_zero();
                m.quad_facing([b - along, b + along, t + along_t, t - along_t], out, rgba(frame));
            }
        }
    });
}

/// [r41-homes] The crystal tower's podium: a coping and dirt at its foot,
/// streaks down its stone, the door's intercom, letter boxes and bin store,
/// and plant on its roof clear of the shards (`shards`: each one's foot and
/// radius, world).
fn crystal_podium(g: &mut Geometry, c: &Ctx, podium_h: f32, shards: &[(Vec2, f32)]) {
    let f = &c.frame;
    let stone = mul(c.palette.stone, 1.4);
    for face in c.faces(&c.poly) {
        block_weather(g, c, &face, Stone, stone, podium_h, None);
        g.lod(Lod::Mid, |g| face.bx(g, f, Concrete, 0.0, podium_h + 0.04, 0.03, Vec3::new(face.len + 0.12, 0.14, 0.24), mix(stone, SILL_STONE, 0.5)));
    }
    let front = c.front_face(&c.poly);
    if c.land_use == nd_sim::LandUse::Residential {
        entry_dress(g, c, &front, 0.0, 0.0, 3.6, true, true);
    }
    // Chillers on the podium roof, where no shard stands.
    let (lo, hi) = bounds(&c.poly);
    let clear = |q: Vec2, r: f32| {
        let w = f.to_world(q.x, q.y);
        c.inside_local(q) && distance_to_boundary(q, &c.poly) > r + 0.6 && shards.iter().all(|(b, sr)| w.distance(*b) > sr + r + 1.0)
    };
    let mut placed = 0;
    for k in 0..12u64 {
        let q = Vec2::new(lo.x + (hi.x - lo.x) * spot01(c, 0xC7A1, Vec2::ZERO, k), lo.y + (hi.y - lo.y) * spot01(c, 0xC7A2, Vec2::ZERO, k));
        if clear(q, 2.4) {
            g.lod(Lod::Mid, |g| chiller(g, c, q, podium_h, 3.2, 1.8, 0.0, mix(c.palette.steel, [0.5, 0.5, 0.48], 0.3)));
            placed += 1;
            if placed == 2 {
                break;
            }
        }
    }
}

// ── garden tower ─────────────────────────────────────────────────────────────

pub fn garden_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    // [pt-visual] A big lot with few floors is a garden courtyard, not a
    // squat terraced pile with a tree on its roof (F41).
    if c.floors < 7 && inradius(&c.poly) > 11.0 && courtyard_ring(&c.poly).is_some() {
        courtyard_with(g, c, rng, true);
        return;
    }
    let f = &c.frame;
    let pal = c.palette;
    let fh = c.fh();
    // [r4-flags-look] (flag day 46 at (-427,329), "this building is coming
    // through my elevated road") As many floors as the building has: a
    // one-storey garden house under a walkway deck (held to one floor by
    // the deck's clearance) was drawn six storeys high, up through the deck.
    let floors = (c.floors as i32).clamp(1, 22);
    let white = mul(pick(rng, &pal.plaster), 1.2);
    let base = c.poly.clone();
    let step = (inradius(&base) * 0.7 / floors as f32).clamp(0.12, 0.6);
    let twist = rng.random_range(-0.03..0.03);
    let mut prev = base.clone();
    for k in 0..floors {
        let y0 = k as f32 * fh;
        let plate = rotate_poly(&offset_poly(&base, step * k as f32), twist * k as f32);
        let plate = if plate.len() == base.len() { plate } else { scale_poly(&base, 1.0 - 0.6 * k as f32 / floors as f32) };
        let plate = fit_inside(c, &plate);
        // floor slab proud of the glass, glass walls set back
        extrude(g, f, Concrete, &plate, y0, y0 + 0.35, white);
        let glass_poly = offset_poly(&plate, 1.6);
        extrude(g, f, Glass, &glass_poly, y0 + 0.35, y0 + fh, pick(rng, &pal.glass));
        curtain_lights(g, c, rng, &glass_poly, y0 + 0.35, 1, fh - 0.35);
        terrace_life(g, c, &plate, &glass_poly, y0, fh, k, k + 1 == floors);
        // terrace planting along the slab edge
        for face in c.faces(&plate) {
            if face.len < 3.0 {
                continue;
            }
            face.bx(g, f, Matte, 0.0, y0 + 0.9, -0.1, Vec3::new(face.len * 0.96, 1.1, 0.04), mul(pal.glass_dark, 1.6));
            // [r41-homes] A terrace with a table is a sitting terrace: no
            // trough, planting or tree under the table (the draws are kept).
            let sitting = terrace_table(c, &face, k).is_some();
            if rng.random_bool(0.7) {
                let col = mul(pal.foliage, rng.random_range(0.8..1.2));
                if !sitting {
                    face.bx(g, f, Foliage, 0.0, y0 + 0.7, -0.6, Vec3::new(face.len * 0.8, 0.7, 0.8), col);
                }
            }
            if rng.random_bool(0.25) && face.len > 5.0 {
                // [sc-nature] [tree-size] A standard (bay or olive, 1.5-2.5
                // m with a 0.8-1.2 m head; RHS) on the 1.6 m terrace under
                // the next slab. [r41-homes] Planted in the trough, on its
                // soil 0.8 m up (it stood inside the trough), its head 0.9 m
                // across clear of the glass and 0.4 m under the slab.
                let p = face.at(rng.random_range(-face.len * 0.3..face.len * 0.3), -0.6);
                if !sitting {
                    crate::trees::tree(g, f.to_world(p.x, p.y), y0 + 0.8, Species::Broadleaf, (fh - 1.25).clamp(1.2, 2.0), 0.45, pal.bark, pal.foliage);
                }
            }
        }
        prev = plate;
    }
    let top = floors as f32 * fh;
    extrude(g, f, Concrete, &prev, top, top + 0.35, white);
    let roof = offset_poly(&prev, 1.0);
    // A low garden house (under a deck, say) has a planted roof, no pool
    // terrace, tree or mast standing up off it.
    let low = floors < 4;
    if roof.len() >= 3 && inradius(&roof) > 3.0 && !low {
        // [r41-homes] The pool on the roof (`pool` lays one on the ground:
        // it was drawn inside the tower's foot), its coping, the water lit.
        let (pc, ir) = (poly_center(&roof), inradius(&roof));
        pool_at(g, c, pc.x, pc.y, ir * 0.8, ir * 0.5, top + 0.35);
        roof_edge(g, c, &prev, top + 0.35);
        // [sc-nature] [tree-size] A planter tree beside the pool (it stood
        // in it), PLANTER_TREE_H, its crown inside the roof's edge.
        let w = f.to_world(pc.x, pc.y + ir * 0.75);
        crate::trees::tree(g, w, top + 0.35, Species::Broadleaf, PLANTER_TREE_H, PLANTER_TREE_R.min(ir * 0.25 + 0.9), pal.bark, pal.foliage);
        // [r41-homes] The mast on the far side from the tree, off the
        // pool's surround (which reaches ir * 0.25 + 0.8 from its middle)
        // and inside the roof's inscribed circle (it stood in the pool).
        antenna_mast(g, c, Vec2::new(pc.x + ir * 0.45, pc.y - ir * 0.75), top + 0.35, 4.0);
    } else if !low {
        antenna_mast(g, c, poly_center(&prev), top + 0.35, 4.0);
    }
    if low && prev.len() >= 3 && inradius(&prev) > 2.0 {
        green_roof(g, c, &prev, top + 0.35);
    }
    let front = c.front_face(&base);
    entrance(g, c, rng, &front, 0.0, 3.2, 3.4);
    for k in 0..3 {
        lamp_post_in(g, c, front.at(-front.len * 0.35 + k as f32 * front.len * 0.35, -1.5), 3.0, pal.lamp);
    }
    // [r41-homes] The door's intercom, letter boxes and bin store.
    if c.land_use == nd_sim::LandUse::Residential && front.len > 8.0 {
        entry_dress(g, c, &front, 0.0, 0.0, 3.2, true, true);
    }
}

/// [r41-homes] A garden tower's terrace on floor `k` (slab `plate` at `y0`,
/// the glass set back to `glass`, floors `fh`): the glass's mullions
/// (`Lod::Near`), a steel handrail on the balustrade, planter troughs under
/// the planting, privacy fins between flats and lights under the slab over
/// it (`Lod::Mid`), and an AC condenser and a table on some (`Lod::Near`).
/// By hashes of the spot: the tower keeps its draws.
#[allow(clippy::too_many_arguments)]
fn terrace_life(g: &mut Geometry, c: &Ctx, plate: &[Vec2], glass: &[Vec2], y0: f32, fh: f32, k: i32, last: bool) {
    let f = &c.frame;
    let pal = c.palette;
    let steel = mix(pal.steel, [0.3, 0.3, 0.3], 0.3 * c.wear);
    let conc = mul(pal.concrete.first().copied().unwrap_or(pal.paving), 0.9);
    let wall_h = fh - 0.35;
    // [r41-homes] (third pass) The glass's mullions in the mid band (they
    // were near): framed glass from a few blocks.
    g.lod(Lod::Mid, |g| {
        for face in c.faces(glass).into_iter().filter(|f| f.len > 0.3) {
            let n = (face.len / 1.5).floor() as i32;
            for j in 0..=n {
                let t = -face.len * 0.5 + face.len * j as f32 / n.max(1) as f32;
                face.decal(g, f, Metal, t.clamp(-face.len * 0.5 + 0.04, face.len * 0.5 - 0.04), y0 + 0.35 + wall_h * 0.5, 0.062, if j == 0 || j == n { 0.08 } else { 0.05 }, wall_h, steel);
            }
            face.decal(g, f, Metal, 0.0, y0 + 0.35 + 0.05, 0.063, face.len - 0.08, 0.1, steel);
        }
    });
    for face in c.faces(plate) {
        if face.len < 3.0 {
            continue;
        }
        g.lod(Lod::Near, |g| {
            face.bx(g, f, Metal, 0.0, y0 + 1.47, -0.1, Vec3::new(face.len * 0.96, 0.06, 0.07), steel);
        });
        let sit = terrace_table(c, &face, k);
        g.lod(Lod::Mid, |g| {
            // The trough the planting stands in (not on a sitting terrace).
            if sit.is_none() {
                face.bx(g, f, Concrete, 0.0, y0 + 0.36 + 0.22, -0.6, Vec3::new(face.len * 0.82, 0.44, 0.86), conc);
            }
            // Fins between the flats' terraces, and a light in each bay.
            let bays = (face.len / 7.0).floor().max(1.0) as i32;
            let from = g.get(Glow).colors.len();
            for b in 0..bays {
                let tb = -face.len * 0.5 + face.len * (b as f32 + 0.5) / bays as f32;
                if !last {
                    g.part(Glow).decal(f.at2(face.at(tb, -1.0), y0 + fh - 0.012), f.dir3(face.tangent), f.dir3(face.out), 0.3, 0.3, Vec3::NEG_Y, rgba(mul(pal.lamp, 0.6)));
                }
                if b > 0 {
                    let tf = -face.len * 0.5 + face.len * b as f32 / bays as f32;
                    // From 0.13 m in (clear of the balustrade's face, 0.08-0.12 m) to the glass.
                    face.bx(g, f, Glass, tf, y0 + 0.35 + wall_h * 0.5, -0.845, Vec3::new(0.06, wall_h - 0.02, 1.43), mix(pal.glass_dark, [0.7, 0.72, 0.72], 0.5));
                }
            }
            mark_glow(g, from, NIGHT_MARK);
        });
        // A condenser by the glass, a table and chairs on some.
        g.lod(Lod::Near, |g| {
            if let Some(t) = terrace_condenser(c, &face, k) {
                face.bx(g, f, Metal, t, y0 + 0.35 + 0.36, -1.32, Vec3::new(0.86, 0.72, 0.34), mul(pal.steel, 0.95 - 0.25 * c.wear));
                face.decal(g, f, Matte, t - 0.08, y0 + 0.35 + 0.4, -1.149, 0.5, 0.5, mul(pal.steel, 0.35));
            }
            if let Some(t) = sit {
                // Mid-terrace (0.12-1.6 m in), the chairs along the glass.
                table_along(g, f, face.at(t, -0.86), y0 + 0.35, pal.wood, None, face.tangent);
            }
        });
    }
}

/// [r41-homes] Where a garden tower's terrace on floor `k` along `face` has
/// its condenser by the glass (along the face), by a hash of the spot.
fn terrace_condenser(c: &Ctx, face: &Face, k: i32) -> Option<f32> {
    let h = |salt: u64| spot01(c, salt, face.mid(), k as u64 * 32);
    (face.len >= 3.0 && h(0x7E01) < 0.45).then(|| (h(0x7E02) - 0.5) * (face.len - 2.0))
}

/// [r41-homes] Where a garden tower's terrace on floor `k` along `face` has
/// a table and chairs (along the face), if it has one: a sitting terrace,
/// with no trough or planting. Never within reach of the condenser.
fn terrace_table(c: &Ctx, face: &Face, k: i32) -> Option<f32> {
    let h = |salt: u64| spot01(c, salt, face.mid(), k as u64 * 32);
    if face.len <= 6.0 || h(0x7E03) >= 0.35 {
        return None;
    }
    let t = (h(0x7E04) - 0.5) * (face.len - 4.0);
    // Clear of the privacy fins between bays (every face.len / bays).
    let bays = (face.len / 7.0).floor().max(1.0) as i32;
    let by_fin = (1..bays).any(|b| (t - (-face.len * 0.5 + face.len * b as f32 / bays as f32)).abs() < 1.2);
    match terrace_condenser(c, face, k) {
        _ if by_fin => None,
        Some(tc) if (t - tc).abs() < 1.45 => None,
        _ => Some(t),
    }
}

/// [r41-homes] A roof terrace's edge (the roof `poly` at `y`): a glass
/// balustrade on a low upstand with a steel top rail.
fn roof_edge(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32) {
    let f = &c.frame;
    let steel = mix(c.palette.steel, [0.3, 0.3, 0.3], 0.3 * c.wear);
    for face in c.faces(poly) {
        g.lod(Lod::Mid, |g| {
            face.bx(g, f, Concrete, 0.0, y + 0.12, -0.12, Vec3::new(face.len - 0.02, 0.24, 0.2), mul(c.palette.concrete.first().copied().unwrap_or(c.palette.paving), 0.95));
            face.bx(g, f, Metal, 0.0, y + 1.1, -0.12, Vec3::new(face.len - 0.02, 0.06, 0.08), steel);
        });
        g.lod(Lod::Near, |g| face.bx(g, f, Glass, 0.0, y + 0.66, -0.12, Vec3::new(face.len - 0.1, 0.86, 0.025), mix(c.palette.glass_dark, [0.7, 0.72, 0.72], 0.5)));
    }
}

/// [r41-homes] A modern villa's grain: slim aluminum mullions and a
/// transom in its big windows, a timber-clad panel behind one face's
/// windows, a glass balustrade round the lower roof's terrace where an
/// upper storey steps back, downpipes at two corners, a wall light and the
/// number by the door, the meters and the AC condenser on a side wall, a
/// drip line of streaks under each slab edge, dirt at the foot, and a
/// skylight and a condenser on the top roof. By hashes of the villa's
/// place (the cluster keeps its draws).
fn villa_dress(g: &mut Geometry, c: &Ctx, house: &[Vec2], upper: Option<&[Vec2]>, h1: f32, wall: [f32; 3], spec: &WindowSpec) {
    use super::kit::{coping_streaks, dirt_band, wall_services};
    use crate::surface::Lod;
    let f = &c.frame;
    let pal = c.palette;
    let cen = poly_center(house);
    let k = |n: u64| spot01(c, 0x71A0 + n, cen, 0);
    let alu = mix([0.16, 0.16, 0.17], [0.7, 0.7, 0.68], if k(1) < 0.6 { 0.0 } else { 1.0 });
    let cedar = [0.42, 0.27, 0.16];
    let clad = (k(2) * 8.0) as usize;
    let storeys: Vec<(Vec<Face>, f32)> = std::iter::once((c.faces(house), 0.0)).chain(upper.map(|u| (c.faces(u), h1 + 0.3))).collect();
    let top_y = if upper.is_some() { h1 * 2.0 + 0.3 } else { h1 };
    for (si, (faces, y0)) in storeys.iter().enumerate() {
        for (fi, face) in faces.iter().enumerate() {
            if face.len < 1.0 {
                continue;
            }
            // The windows' mullions and transom, where `windows` put them
            // ([r41-homes] third pass: mid detail, they read from afar).
            let usable = face.len - 1.4;
            let count = (usable / spec.spacing).floor() as i32;
            if count >= 1 {
                let step = usable / count as f32;
                let w = spec.w.min(step * 0.8);
                let y = y0 + spec.sill + spec.h * 0.5;
                g.lod(Lod::Mid, |g| {
                    for i in 0..count {
                        let t = -usable * 0.5 + (i as f32 + 0.5) * step;
                        face.decal(g, f, Metal, t, y, 0.0615, 0.05, spec.h, alu);
                        face.decal(g, f, Metal, t, y + spec.h * 0.28, 0.0623, w, 0.045, alu);
                    }
                });
            }
            // One face of the villa clad in cedar boards behind its glass.
            if si == storeys.len() - 1 && fi == clad % faces.len() && face.len > 3.0 {
                let hh = if si == 0 { h1 } else { h1 };
                g.lod(Lod::Mid, |g| face.decal(g, f, Wood, 0.0, y0 + hh * 0.5, 0.0127, face.len - 0.3, hh - 0.1, mix(cedar, [0.45, 0.43, 0.4], 0.6 * c.wear)));
                g.lod(Lod::Near, |g| {
                    let n = (face.len / 0.18) as i32;
                    for i in 1..n {
                        let t = -face.len * 0.5 + 0.15 + i as f32 * (face.len - 0.3) / n as f32;
                        face.decal(g, f, Wood, t, y0 + hh * 0.5, 0.0139, 0.015, hh - 0.1, mul(cedar, 0.6));
                    }
                });
            }
            let slab = y0 + h1;
            coping_streaks(g, c, face, Plaster, if si == 0 { wall } else { mul(wall, 0.95) }, slab - 0.01, y0 + 0.3);
            if si == 0 {
                dirt_band(g, c, face, Plaster, wall, 0.0, 0.0, 0.6);
            }
        }
    }
    // The lower roof's terrace: a glass balustrade along its edge, in
    // runs a panel long, left out where the upper storey stands.
    let fs = c.faces(house);
    if let Some(u) = upper {
        let keep_out = offset_poly(u, -0.45);
        let y = h1 + 0.3;
        for face in &fs {
            let n = (face.len / 1.2).floor() as i32;
            for i in 0..n {
                let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32;
                let w = face.len / n as f32;
                if [-0.5f32, 0.0, 0.5].iter().any(|s| nd_sim::zoning::point_in_polygon(face.at(t + s * w, 0.12), &keep_out)) {
                    continue;
                }
                g.lod(Lod::Mid, |g| face.decal(g, f, Glass, t, y + 0.55, 0.12, w - 0.06, 0.95, mix(pal.glass_dark, [0.5, 0.6, 0.62], 0.4)));
                g.lod(Lod::Near, |g| {
                    face.bx(g, f, Metal, t, y + 1.06, 0.12, Vec3::new(w, 0.05, 0.06), alu);
                    face.bx(g, f, Metal, t - w * 0.5 + 0.03, y + 0.53, 0.12, Vec3::new(0.05, 1.06, 0.05), alu);
                });
            }
        }
    }
    // Downpipes at two corners, from the slab to the ground.
    for (n, face) in fs.iter().enumerate().filter(|(n, x)| x.len > 3.0 && (*n as u64 + (k(3) * 4.0) as u64) % 2 == 0).take(2) {
        let _ = n;
        g.lod(Lod::Mid, |g| face.bx(g, f, Metal, face.len * 0.5 - 0.25, h1 * 0.5 + 0.1, 0.07, Vec3::new(0.09, h1 + 0.2, 0.09), mul(alu, 0.9)));
    }
    // The door's wall light and the number.
    let front = c.front_face(house);
    face_light(g, c, &front, -1.25, 2.1);
    g.lod(Lod::Near, |g| {
        front.decal(g, f, Metal, 1.2, 1.7, 0.0247, 0.34, 0.16, mul(alu, 1.1));
    });
    // Meters and the condenser on the side most out of the way.
    if let Some(side) = fs.iter().filter(|x| x.out.dot(front.out).abs() < 0.5 && x.len > 3.0).max_by(|a, b| a.len.total_cmp(&b.len)) {
        wall_services(g, c, side, 0.0, h1, 0.95);
    }
    // The top roof: a skylight and a condenser on rails.
    let roof = upper.unwrap_or(house);
    let rc = poly_center(roof);
    let ry = top_y + 0.3;
    let r = super::kit::R::of(roof);
    let along = if r.w() > r.d() { Vec2::X } else { Vec2::Y };
    let span = r.w().max(r.d());
    let sk = rc - along * span * 0.25;
    let ac = rc + along * span * 0.3 + along.perp() * 0.6;
    if [sk, ac].iter().all(|p| nd_sim::zoning::point_in_polygon(*p, &offset_poly(roof, 0.8))) {
        g.lod(Lod::Mid, |g| {
            f.bx(g, Glass, sk.x, ry + 0.2, sk.y, Vec3::new(1.2, 0.4, 0.9), pal.glass_dark);
            f.bx(g, Metal, ac.x, ry + 0.5, ac.y, Vec3::new(0.9, 0.7, 0.4), mul(pal.steel, 0.95));
        });
    }
}

/// [r41-homes] A wall light on `face` at `t`, `y`: a lamp box (lit,
/// base mesh: it reads at night from afar) on a small back plate.
fn face_light(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32) {
    let f = &c.frame;
    face.bx(g, f, Metal, t, y, 0.04, Vec3::new(0.14, 0.26, 0.08), CHARCOAL);
    face.bx(g, f, Glow, t, y - 0.02, 0.1, Vec3::new(0.1, 0.16, 0.04), mul(c.palette.lamp, 0.8));
}

// ── villa cluster ────────────────────────────────────────────────────────────

pub fn villas(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let poly = yard(g, c, 0.6, Foliage, mul(pal.foliage, 0.8));
    // Hedge and a gate along the parcel edge.
    let front = c.front_face(&poly);
    let front_i = c.front_face_index(&poly);
    for (i, face) in c.faces(&poly).iter().enumerate() {
        if Some(i) == front_i {
            let side = (face.len - 4.0) * 0.5;
            if side > 1.0 {
                hedge(g, c, face.a, face.at(-2.0, 0.0), 1.8, 1.0, pal.foliage);
                hedge(g, c, face.at(2.0, 0.0), face.b, 1.8, 1.0, pal.foliage);
            }
            for s in [-2.2f32, 2.2] {
                face.bx(g, f, Stone, s, 1.1, -0.5, Vec3::new(0.5, 2.2, 0.5), mul(pal.stone, 1.3));
                face.bx(g, f, Glow, s, 2.3, -0.5, Vec3::new(0.3, 0.2, 0.3), mul(pal.lamp, 0.8));
            }
            face.bx(g, f, Matte, -1.0, 1.0, -0.5, Vec3::new(1.9, 1.8, 0.06), CHARCOAL);
        } else {
            hedge(g, c, face.a, face.b, 2.0, 1.0, pal.foliage);
        }
    }
    // Houses.
    let n = ((nd_sim::zoning::polygon_area(&poly).abs() / 260.0) as i32).clamp(1, 4);
    let mut placed: Vec<(Vec2, f32)> = Vec::new();
    for _ in 0..n * 8 {
        if placed.len() as i32 >= n {
            break;
        }
        let Some(p) = c.random_inside(rng, 6.0) else { break };
        if placed.iter().any(|(q, _)| q.distance(p) < 12.0) {
            continue;
        }
        let yaw = rng.random_range(-0.35..0.35);
        placed.push((p, yaw));
        let w = rng.random_range(8.0..12.0);
        let d = rng.random_range(7.0..10.0);
        let wall = mul(pick(rng, &pal.plaster), 1.15);
        let h1 = 3.4;
        let two = rng.random_bool(0.7);
        let house = rect_yaw(p.x, p.y, w * 0.5, d * 0.5, yaw);
        let house = fit_inside(c, &house);
        extrude(g, f, Plaster, &house, 0.0, h1, wall);
        extrude(g, f, Concrete, &offset_poly(&house, -0.3), h1, h1 + 0.3, mul(wall, 0.9));
        let mut spec = WindowSpec::from_ctx(c);
        spec.w = 2.6;
        spec.h = 2.2;
        spec.spacing = 3.6;
        spec.sill = 0.6;
        spec.ac = 0.0;
        spec.boarded = 0.0;
        // [r41-homes] (third pass) Big glass set into the render, plain
        // frames (the mullions are `villa_dress`'s); the render's grain.
        let look = SetIn { frame: spec.frame, wall, muntins: Muntins::None, lintel: Lintel::None, replaced: 0.0 };
        for face in c.faces(&house) {
            home_windows(g, c, rng, &face, 0.0, 1, h1, &spec, &look);
            let (slots, rows) = window_grid(&face, &spec, 0.0, 1, h1);
            wall_grain(g, c, &face, Plaster, wall, 0.0, h1, h1, Grain::Render, &slots, &rows);
        }
        let mut upper_poly = None;
        if two {
            let upper = fit_inside(c, &shift_poly(&scale_poly(&house, 0.7), Vec2::new(rng.random_range(-1.5..1.5), rng.random_range(-1.0..1.0))));
            extrude(g, f, Plaster, &upper, h1 + 0.3, h1 + 0.3 + h1, mul(wall, 0.95));
            extrude(g, f, Concrete, &offset_poly(&upper, -0.3), h1 * 2.0 + 0.3, h1 * 2.0 + 0.6, mul(wall, 0.9));
            for face in c.faces(&upper) {
                home_windows(g, c, rng, &face, h1 + 0.3, 1, h1, &spec, &look);
                let (slots, rows) = window_grid(&face, &spec, h1 + 0.3, 1, h1);
                wall_grain(g, c, &face, Plaster, mul(wall, 0.95), h1 + 0.3, h1 * 2.0 + 0.3, h1, Grain::Render, &slots, &rows);
            }
            solar_array(g, f, poly_center(&upper), h1 * 2.0 + 0.6, 3.0, 2.0, yaw, pal.glass_dark);
            upper_poly = Some(upper);
        }
        villa_dress(g, c, &house, upper_poly.as_deref(), h1, wall, &spec);
        let hf = c.front_face(&house);
        // The porch canopy stands out from the door: only where there is lot.
        if [-1.6f32, 0.0, 1.6].iter().all(|t| c.inside_local(hf.at(*t, 1.6))) {
            entrance(g, c, rng, &hf, 0.0, 1.4, 2.4);
        }
        if rng.random_bool(0.6) {
            let pp = p + Vec2::new(0.0, d * 0.5 + 4.0);
            if poly_inside(c, &rect(pp.x, pp.y, 4.4, 2.7)) {
                pool(g, c, pp.x, pp.y, 7.0, 3.5);
            }
        }
        if rng.random_bool(0.6) {
            let pp = p + Vec2::new(-w * 0.5 - 3.0, -1.0);
            if vehicle_fits(c, pp, yaw + std::f32::consts::FRAC_PI_2, Vehicle::Car) {
                let col = pick(rng, &pal.car_colors);
                vehicle(g, f, pal, rng, pp, 0.0, yaw + std::f32::consts::FRAC_PI_2, Vehicle::Car, col);
            }
        }
    }
    for _ in 0..rng.random_range(3..7) {
        if let Some(p) = c.random_inside(rng, 3.2) {
            if placed.iter().all(|(q, _)| q.distance(p) > 8.0) {
                tree_in(g, f, pal, p, rng.random_range(4.0..7.0), rng.random_range(3.5..6.0), pal.foliage);
            }
        }
    }
    // Drive from the gate.
    let drive = [front.at(-1.0, -3.0), front.at(1.0, -3.0), front.at(1.0, -0.2), front.at(-1.0, -0.2)];
    ground(g, f, Pavers, &drive, 0.05, mul(pal.paving, 1.1));
    lamp_post_in(g, c, front.at(-3.5, -3.0), 3.0, pal.lamp);
}
