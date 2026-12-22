//! [tenants] Shopfronts on a building let in parts (`nd_sim::buildings::Unit`): one
//! sign over each shop along the street face of the ground floor, lit in
//! a neon of its own when the shop is let, a pale unlit board when it is
//! to let. Placed off the geometry already drawn (the ground floor's
//! extent), like the brands, so it works on any style without redrawing it.

use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};

const BOARD: [f32; 3] = [0.03, 0.03, 0.035];
/// Height of the signs' middle, m: over a shop door.
const SIGN_Y: f32 = 3.3;
/// [r19-feat2] How far a shop's sign stands out from its building's own
/// board over the main door, m.
const PROUD: f32 = 0.35;

/// Signs over the shopfronts in `units` (the others are upper floors).
/// [r17-logos] `marks` (by unit, may be empty): the business's mark and
/// trading name, drawn on its sign as its logo and wordmark.
pub fn draw(g: &mut Geometry, c: &Ctx, units: &[nd_sim::buildings::Unit], marks: &[Option<(crate::logo::Mark, String)>], seed: u64) {
    let shops: Vec<(usize, &nd_sim::buildings::Unit)> = units.iter().enumerate().filter(|(_, u)| u.shopfront).collect();
    if shops.is_empty() {
        return;
    }
    // The ground floor's mass, lot-local; the street is on its low-y side.
    let Some((lo, hi)) = super::brand::extent(g, c, 1.8, SIGN_Y + 0.6) else { return };
    let front = Face::from_edge(Vec2::new(lo.x, lo.y), Vec2::new(hi.x, lo.y));
    if front.len < 4.0 {
        return;
    }
    let n = shops.len() as f32;
    let seg = front.len / n;
    let w = (seg * 0.78).min(8.0);
    // [r19-feat2] A building whose own business has no shopfront (an
    // office, a hotel) hangs its own board over the middle of the front,
    // where a single shop's sign also falls: the shops' signs stand a
    // little proud of it, so the shop shows where its door is.
    let proud = if units.iter().any(|u| u.shopfront && u.occupant == nd_sim::buildings::Occupant::Main) { 0.0 } else { PROUD };
    let mut slots = Vec::new();
    for (i, (ui, _)) in shops.iter().enumerate() {
        let t = -front.len * 0.5 + seg * (i as f32 + 0.5);
        // On the facade; narrower by a corner that leaves the lot (a
        // slanted side line), none if even that does not fit.
        let fits = |w: f32| c.all_inside(&[front.at(t - w * 0.5, 0.0), front.at(t + w * 0.5, 0.0)]);
        let w = if fits(w) { w } else if fits(w * 0.5) { w * 0.5 } else { continue };
        slots.push((*ui, t, w));
    }
    draw_signs(g, c, &front, &slots, units, marks, seed, proud);
}

/// [r25-viewdeck] Signs over shopfronts at given places on `front`: each
/// slot is a unit (index into `units`), the middle of its front along the
/// face and the sign's width. A style that lays out its own shop bays (the
/// ferry terminal's) hangs its tenants' signs over them with this.
#[allow(clippy::too_many_arguments)]
pub fn draw_signs(g: &mut Geometry, c: &Ctx, front: &Face, slots: &[(usize, f32, f32)], units: &[nd_sim::buildings::Unit], marks: &[Option<(crate::logo::Mark, String)>], seed: u64, proud: f32) {
    let f = &c.frame;
    let front = *front;
    let signs = &c.palette.sign_colors;
    for (i, &(ui, t, w)) in slots.iter().enumerate() {
        let Some(u) = units.get(ui) else { continue };
        let ui = &ui;
        // [r19-feat2] Its door, for the renderer (lunch-goers stand there).
        let foot = front.at(t, 0.0);
        let out3 = f.dir3(front.out);
        g.shop_doors.push(crate::surface::ShopDoor { unit: *ui, at: f.to_world(foot.x, foot.y), out: Vec2::new(out3.x, out3.z) });
        if u.vacant() {
            // [r22-signs] Lettered: TO LET or FOR LEASE; none of its own
            // when the style's board over the front says it already.
            if c.signs.let_already_shown() {
                continue;
            }
            to_let_board(g, c, &front, t, SIGN_Y, -0.02, w, 0.4, nd_sim::hash::mix2(seed, *ui as u64 + 0x7E7));
            continue;
        }
        let k = (nd_sim::hash::mix2(seed, i as u64 + 1) % signs.len().max(1) as u64) as usize;
        let col = signs.get(k).copied().unwrap_or([1.0, 0.3, 0.8]);
        front.bx(g, f, Matte, t, SIGN_Y, proud, Vec3::new(w, 0.8, 0.16), BOARD);
        // [r17-logos] The business's own mark and name.
        if let Some((mark, name)) = marks.get(*ui).and_then(|m| m.as_ref()) {
            branded_sign(g, c, &front, t, w, proud, mark, name);
            continue;
        }
        // [r4-leisure-places] A place to eat or go out spells out its trade.
        match u.sign.and_then(nd_sim::leisure::sign_word) {
            Some(word) => {
                let h = ((w * 0.85) / ((4 * word.len()) as f32 - 1.0) * 5.0).min(0.5);
                super::eatout::neon_word(g, c, &front, t, SIGN_Y, proud + 0.1, h, word, mul(col, 1.6));
            }
            None => front.decal(g, f, Glow, t, SIGN_Y, proud + 0.1, w * 0.9, 0.42, mul(col, 2.2)),
        }
    }
}

/// [r17-logos] A shop sign with the business's logo at its left end and
/// its name beside it in the brand's type, lit in the brand colour. Seen
/// from afar it is a strip of the brand colour along the board's foot (in
/// the base mesh); the logo and the letters are close detail (`Lod::Near`).
fn branded_sign(g: &mut Geometry, c: &Ctx, front: &Face, t: f32, w: f32, proud: f32, mark: &crate::logo::Mark, name: &str) {
    use crate::logo::{self, Ink, Paint, Place, Tess};
    let f = &c.frame;
    let paint = Paint::lit(mark, 2.0);
    front.decal(g, f, Glow, t, SIGN_Y - 0.33, proud + 0.09, w * 0.94, 0.06, paint.brand);
    let out = f.dir3(front.out).normalize_or_zero();
    let read = (-out).cross(Vec3::Y).normalize_or_zero();
    let side = 0.62;
    // [r19-feat2] The name reads along `read`, which is the face's
    // `-tangent`: the logo goes at the `+tangent` end and the name runs
    // from it across the board (it began at the other end and ran off the
    // board's end into the air: a tenant's name floated beside the
    // building, as if the shop were next door).
    let lx = t + w * 0.5 - 0.12 - side * 0.5;
    let room = w - side - 0.4;
    let ty = logo::type_of(mark);
    let name = name.to_uppercase();
    let nh = (room / logo::text_w(&name, 1.0, ty)).min(0.42);
    g.lod(crate::surface::Lod::Near, |g| {
        let t3 = logo::tessellate(mark);
        let place = Place { centre: f.at2(front.at(lx, proud + 0.1), SIGN_Y), right: read * (side * 0.5), up: Vec3::Y * (side * 0.5), normal: out, lift: 0.004 };
        logo::emit(g.part(Glow), &t3, &place, &paint, 1.0);
        if nh >= 0.12 {
            let x0 = lx - side * 0.5 - 0.14;
            let (p, _) = logo::text_prims(&name, 0.0, -nh * 0.5, nh, ty, Ink::Brand);
            let mut tt = Tess::default();
            tt.add(&p);
            let place = Place { centre: f.at2(front.at(x0, proud + 0.1), SIGN_Y), right: read, up: Vec3::Y, normal: out, lift: 0.004 };
            logo::emit(g.part(Glow), &tt, &place, &paint, 1.0);
        }
    });
}

// ── [r41-shops] the shop bay ─────────────────────────────────────────────────

/// Stall riser finishes: glazed tile (oxblood, bottle green, cream),
/// black granite, painted timber.
const RISERS: [[f32; 3]; 5] = [[0.36, 0.10, 0.09], [0.10, 0.24, 0.17], [0.74, 0.70, 0.60], [0.10, 0.10, 0.11], [0.30, 0.33, 0.36]];
/// Posters and stickers on the glass: sale red, yellow, white, cyan.
const STICKERS: [[f32; 3]; 4] = [[0.80, 0.14, 0.12], [0.90, 0.78, 0.18], [0.88, 0.88, 0.86], [0.20, 0.62, 0.70]];

/// How a shop bay stands this morning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Bay {
    /// Trading: the glass, the door, the displays.
    Open,
    /// Its roller shutter down (from the box over the opening).
    Shut,
}

/// [r41-shops] What a real shopfront has round its glass, for a bay `w`
/// wide centred `t` along `face`, its glass from the ground to `h` (the
/// caller draws the glass, the lit interior, a shutter's curtain and the
/// fascia's sign; this draws the frame round them): pilasters either side
/// and the shutter box over the opening (mid), a stall riser under the
/// glass, a transom bar at the door head and the glazing bars (mid, open
/// bays); and up close the shutter's guide rails, the door (its frame, a
/// glass panel, a push bar and a threshold), a shelf line or two of the
/// display, a poster or a sticker on the glass, dirt splashed up the riser
/// (near). Every pick is a hash of the seed and the bay: the caller's
/// stream is left as it was. `frame` is the frame's finish (brass on a
/// luxury front); `None` picks a dark metal or the style's trim.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bay_dress(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32, state: Bay, frame: Option<[f32; 3]>) {
    let f = &c.frame;
    if w < 1.6 || h < 2.2 || c.reach_out(face) < -0.25 {
        return;
    }
    let salt = nd_sim::hash::mix(c.seed, (t * 16.0) as i32 as u32 as u64 ^ ((face.mid().x * 4.0) as i32 as u32 as u64) << 24 ^ ((face.mid().y * 4.0) as i32 as u32 as u64) << 44);
    let pick = |k: u64| nd_sim::hash::mix2_01(salt, k);
    let riser = mix(RISERS[(nd_sim::hash::mix(salt, 1) % RISERS.len() as u64) as usize], [0.2, 0.19, 0.17], 0.3 * c.wear);
    let frame = frame.unwrap_or(if pick(2) < 0.5 { mul(c.style.trim_color, 0.6) } else { [0.12, 0.12, 0.13] });
    let rh = 0.38 + 0.2 * pick(3);
    let door_t = t + if pick(4) < 0.5 { -1.0 } else { 1.0 } * (w * 0.5 - 0.75).max(0.0);
    let head = (2.35f32).min(h - 0.3);
    g.lod(Lod::Mid, |g| {
        for s in [-1.0f32, 1.0] {
            face.bx(g, f, Concrete, t + s * (w * 0.5 - 0.11), h * 0.5, 0.09, Vec3::new(0.22, h, 0.18), mul(frame, 1.3));
        }
        face.bx(g, f, Metal, t, h - 0.17, 0.15, Vec3::new(w - 0.22, 0.32, 0.3), mul(frame, 0.9));
        if state == Bay::Open {
            // The riser under the glass, but not across the door.
            let (a, b) = (t - w * 0.5 + 0.22, t + w * 0.5 - 0.22);
            let (da, db) = (door_t - 0.55, door_t + 0.55);
            for (x0, x1) in [(a, da.max(a)), (db.min(b), b)] {
                if x1 - x0 > 0.2 {
                    face.bx(g, f, Concrete, (x0 + x1) * 0.5, rh * 0.5, 0.06, Vec3::new(x1 - x0, rh, 0.12), riser);
                }
            }
            face.bx(g, f, Metal, t, head, 0.07, Vec3::new(w - 0.44, 0.08, 0.1), frame);
            let bars = ((w - 1.2) / 1.6).floor().max(0.0) as i32;
            for i in 0..bars {
                let x = t - w * 0.5 + 0.22 + (i as f32 + 1.0) * (w - 0.44) / (bars + 1) as f32;
                if (x - door_t).abs() > 0.7 {
                    face.bx(g, f, Metal, x, (rh + head) * 0.5, 0.07, Vec3::new(0.06, head - rh, 0.1), frame);
                }
            }
        }
    });
    g.lod(Lod::Near, |g| {
        for s in [-1.0f32, 1.0] {
            face.bx(g, f, Metal, t + s * (w * 0.5 - 0.26), (h - 0.33) * 0.5, 0.06, Vec3::new(0.05, h - 0.33, 0.06), mul(frame, 0.7));
        }
        if state == Bay::Open {
            face.decal(g, f, Matte, door_t, head * 0.5, 0.072, 1.1, head, frame);
            face.decal(g, f, Glass, door_t, head * 0.5 + 0.05, 0.078, 0.9, head - 0.25, mul(c.palette.glass_dark, 0.8));
            face.bx(g, f, Metal, door_t, 1.05, 0.12, Vec3::new(0.7, 0.04, 0.04), [0.7, 0.7, 0.68]);
            if c.reach_out(face) > 0.5 {
                face.bx(g, f, Stone, door_t, 0.04, 0.2, Vec3::new(1.2, 0.08, 0.4), mul(riser, 1.2));
            }
            let (a, b) = (t - w * 0.5 + 0.3, t + w * 0.5 - 0.3);
            for (x0, x1) in [(a, door_t - 0.6), (door_t + 0.6, b)] {
                if x1 - x0 < 0.6 {
                    continue;
                }
                let m = (x0 + x1) * 0.5;
                for (k, y) in [rh + 0.55, rh + 1.2].into_iter().enumerate() {
                    // Decal layers 5 mm apart (shelf, goods, poster), all
                    // behind the glazing bars' faces.
                    if pick(10 + k as u64) < 0.7 {
                        face.decal(g, f, Matte, m, y, 0.066, x1 - x0, 0.04, [0.08, 0.08, 0.08]);
                        let items = ((x1 - x0) / 0.35).floor() as i32;
                        for j in 0..items {
                            let r = pick(20 + (k as u64) * 32 + j as u64);
                            if r < 0.55 {
                                let col = STICKERS[(r * 40.0) as usize % STICKERS.len()];
                                face.decal(g, f, Matte, x0 + (j as f32 + 0.5) * 0.35, y + 0.14, 0.071, 0.22, 0.24 + 0.1 * r, mul(col, 0.55));
                            }
                        }
                    }
                }
                if pick(5) < 0.45 + 0.4 * c.wear {
                    let col = STICKERS[(pick(6) * 4.0) as usize % STICKERS.len()];
                    // Kept inside the display, off the door's frame decal.
                    face.decal(g, f, Matte, x0 + 0.21 + (x1 - x0 - 0.42) * pick(7), rh + 1.6 + 0.3 * pick(8), 0.076, 0.42, 0.58, col);
                }
            }
        }
        // Dirt splashed up the riser (and the shutter's foot); an open
        // bay's door has no riser, so the splash stops either side of it.
        let dirt = mix([0.3, 0.29, 0.27], [0.08, 0.075, 0.07], 0.6 + 0.3 * c.wear);
        let (a, b) = (t - w * 0.5 + 0.15, t + w * 0.5 - 0.15);
        let runs = match state {
            Bay::Shut => vec![(a, b)],
            Bay::Open => vec![(a, door_t - 0.6), (door_t + 0.6, b)],
        };
        for (x0, x1) in runs {
            if x1 - x0 > 0.1 {
                face.decal(g, f, Matte, (x0 + x1) * 0.5, 0.2, 0.128, x1 - x0, 0.4, dirt);
            }
        }
    });
}

/// [r41-shops] A row of shops along a face, as `parts::storefront` lays it
/// (a bay per six metres of the face's middle 90 %): each bay its glass
/// and lit interior or its shutter down, its frame ([`bay_dress`]), a
/// fascia over it with a moulded cap and its sign by the sign plan, a
/// retractable awning on some ([`shop_awning`]).
pub(crate) fn shop_row(g: &mut Geometry, c: &Ctx, rng: &mut impl rand::Rng, face: &Face, y0: f32, h: f32) {
    let f = &c.frame;
    let len = face.len * 0.9;
    let units = (len / 6.0).floor().max(1.0) as i32;
    let unit = len / units as f32;
    for i in 0..units {
        let t = -len * 0.5 + (i as f32 + 0.5) * unit;
        let shuttered = coin(rng, c.wear * 0.7);
        let gh = h * 0.86;
        face.glaze(g, c, t, y0 + gh * 0.5, 0.04, unit * 0.9, gh, Pane::Dark);
        if shuttered {
            let col = mul(pick(rng, &c.palette.metal_paint), 0.8);
            face.decal(g, f, Metal, t, y0 + (gh - 0.33) * 0.5, 0.06, unit * 0.86, gh - 0.33, col);
            g.lod(Lod::Near, |g| {
                for j in 1..((gh - 0.33) / 0.3).floor() as i32 {
                    face.decal(g, f, Matte, t, y0 + j as f32 * 0.3, 0.062, unit * 0.86, 0.03, mul(col, 0.6));
                }
            });
            grime(g, c, rng, face, y0, y0 + h, 2.0);
        } else if coin(rng, 0.5 + 0.4 * c.lit_chance()) {
            let wc = pick(rng, &c.palette.glow_colors);
            face.glaze(g, c, t, y0 + gh * 0.5, 0.06, unit * 0.86, gh * 0.9, Pane::Lit(mul(wc, 0.6)));
        }
        bay_dress(g, c, face, t, unit * 0.96, gh, if shuttered { Bay::Shut } else { Bay::Open }, None);
        face.bx(g, f, Matte, t, y0 + h * 0.93, 0.12, Vec3::new(unit * 0.98, h * 0.14, 0.2), mul(c.style.trim_color, 0.8));
        g.lod(Lod::Mid, |g| face.bx(g, f, Concrete, t, y0 + h + 0.03, 0.16, Vec3::new(unit, 0.08, 0.28), mul(c.style.trim_color, 0.95)));
        if coin(rng, c.rules.sign_chance) {
            sign_board(g, c, rng, face, t, y0 + h * 0.93, unit * 0.7, h * 0.1);
        }
        if rng.random_bool(0.35) {
            g.lod(Lod::Mid, |g| shop_awning(g, c, face, t, y0 + gh - 0.05, unit * 0.86, nd_sim::hash::mix(c.seed, i as u64 ^ 0xA7)));
        }
    }
}

/// [r41-shops] A retractable shop awning over a bay at `t`, its roller box
/// on the wall at `y`, `w` wide: the canvas sloping out and down on its
/// folding arms, a valance along its front edge, striped or plain by the
/// hash `h`; only as far out as the lot allows.
pub(crate) fn shop_awning(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: u64) {
    let f = &c.frame;
    let reach = 1.6f32.min(c.reach_out(face) - 0.2);
    if reach < 0.6 || w < 1.0 {
        return;
    }
    let n_cols = c.palette.awning_colors.len().max(1) as u64;
    let base = c.palette.awning_colors.get((h % n_cols) as usize).copied().unwrap_or([0.6, 0.2, 0.2]);
    let col = mul(base, 1.0 - 0.4 * c.wear);
    let drop = reach * 0.45;
    let out = f.dir3(face.out);
    let p = |u: f32, d: f32, yy: f32| f.at2(face.at(t + u, d), yy);
    let (hw, y1) = (w * 0.5, y - drop);
    let n_up = (Vec3::Y * reach + out * drop).normalize_or_zero();
    {
        let m = g.part(Tarp);
        m.quad_facing([p(-hw, 0.1, y), p(hw, 0.1, y), p(hw, reach, y1), p(-hw, reach, y1)], n_up, rgba(col));
        m.quad_facing([p(-hw, 0.1, y - 0.02), p(-hw, reach, y1 - 0.02), p(hw, reach, y1 - 0.02), p(hw, 0.1, y - 0.02)], -n_up, rgba(mul(col, 0.7)));
        if h % 3 == 0 {
            let k = ((w / 0.5).floor() as i32).max(2);
            for j in (0..k).step_by(2) {
                let (u0, u1) = (-hw + j as f32 * w / k as f32, -hw + (j + 1) as f32 * w / k as f32);
                m.quad_facing([p(u0, 0.1, y + 0.012), p(u1, 0.1, y + 0.012), p(u1, reach, y1 + 0.012), p(u0, reach, y1 + 0.012)], n_up, rgba(mix(col, [0.9, 0.88, 0.82], 0.7)));
            }
        }
    }
    face.bx(g, f, Tarp, t, y1 - 0.13, reach, Vec3::new(w, 0.26, 0.03), mul(col, 0.9));
    face.bx(g, f, Metal, t, y + 0.06, 0.1, Vec3::new(w + 0.1, 0.14, 0.18), [0.25, 0.25, 0.26]);
    for s in [-1.0f32, 1.0] {
        let a = p(s * (hw - 0.08), 0.05, y - 0.55);
        let b = p(s * (hw - 0.08), reach - 0.05, y1 + 0.02);
        g.part(Metal).beam(a, b, 0.04, rgba([0.3, 0.3, 0.31]));
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::surface::Surface;
    use nd_sim::buildings::{Occupant, Unit};
    use nd_sim::world::{World, WorldConfig};

    /// [tenants] A block of flats with three shopfronts, two let and one
    /// to let, wears up to two lit signs (and boards) over its street front,
    /// low down, on almost every style; without units it is drawn as before.
    #[test]
    fn a_sign_over_each_shop_on_the_street_front() {
        let mut w = World::new(WorldConfig::default());
        w.add_road(&[glam::Vec2::new(-200.0, 0.0), glam::Vec2::new(200.0, 0.0)], 1, 1);
        w.add_zone(vec![glam::Vec2::new(-150.0, 8.0), glam::Vec2::new(150.0, 8.0), glam::Vec2::new(150.0, 80.0), glam::Vec2::new(-150.0, 80.0)], LandUse::Residential);
        let mut lots: Vec<Lot> = w.lots.values().filter(|l| l.usable()).cloned().collect();
        lots.sort_by(|a, b| b.area().total_cmp(&a.area()));
        let lot = &lots[0];
        let (rules, pal) = (BuildingRules::default(), Palette::default());
        let unit = |occupant| Unit { lo: 0, hi: 0, share: 1.0 / 3.0, area: 80.0, shopfront: true, jobs: 3, occupant, vacant_since: 0, role: Default::default(), sign: None, post_m2: 0.0 };
        let units = [unit(Occupant::Main), unit(Occupant::Vacant), unit(Occupant::Main)];
        let mut drawn = 0;
        for seed in 0..12u64 {
            let plain = generate_building(lot, LandUse::Residential, 6, Tier::Mid, 1.0, seed, &rules, &pal, &Extras::default());
            let signed = generate_building(lot, LandUse::Residential, 6, Tier::Mid, 1.0, seed, &rules, &pal, &Extras { units: &units, ..Extras::default() });
            let glow = |g: &crate::surface::Geometry| g.parts.get(Surface::Glow.index()).map_or(0, |m| m.positions.len());
            let matte = |g: &crate::surface::Geometry| g.parts.get(Surface::Matte.index()).map_or(0, |m| m.positions.len());
            if glow(&signed) > glow(&plain) {
                drawn += 1;
                // Two lit signs (a quad each), boards for all three.
                assert!(glow(&signed) - glow(&plain) <= 2 * 4, "seed {seed}");
                assert!(matte(&signed) > matte(&plain));
                let new: Vec<_> = signed.parts[Surface::Glow.index()].positions[glow(&plain)..].to_vec();
                assert!(new.iter().all(|p| p[1] > 2.5 && p[1] < 4.0), "over the shop doors: {new:?}");
            }
        }
        assert!(drawn >= 10, "signs on most styles: {drawn} of 12");
    }

    /// [r22-signs] (Harvey's flags 2 of 11-29 and 24 of 11-28) The style's
    /// own boards name the businesses really there, each once; a home with
    /// no shop gets none (it read LOANS); spare boards on a shop building
    /// are a couple of framed ads, on a run-down one an old painted word,
    /// never a made-up live trade; boards drawn into a throwaway mesh are
    /// not used up; tenants upstairs get a board each.
    #[test]
    fn sign_boards_follow_the_tenants() {
        use crate::ads::Ad;
        use crate::logo::Mark;
        use nd_sim::BuildingId;
        let unit = |shopfront, occupant| Unit { lo: 0, hi: 0, share: 0.5, area: 80.0, shopfront, jobs: 3, occupant, vacant_since: 0, role: Default::default(), sign: None, post_m2: 0.0 };
        let src = |_: u64| Vec::new();
        let live = || Some(crate::ads::AdSource(&src));
        fn take_all<'a>(p: &SignPlan<'a>) -> Vec<Board<'a>> {
            (0..6).map(|_| p.take()).collect()
        }
        // A block of flats with an empty shop (Habitat 19-E): the style's
        // first board says TO LET (the shopfront then hangs none of its
        // own), the rest nothing (it said LOANS).
        let units = [unit(true, Occupant::Vacant)];
        let flats = SignPlan::new(Style::Tenement, LandUse::Residential, 0.0, &Extras { units: &units, ads: live(), ..Extras::default() });
        let boards = take_all(&flats);
        assert_eq!(boards[0], Board::ToLet);
        assert!(boards[1..].iter().all(|b| *b == Board::Nothing));
        assert!(flats.let_already_shown() && !flats.let_already_shown());
        let walkup = SignPlan::new(Style::Tenement, LandUse::Residential, 0.0, &Extras::default());
        assert!(take_all(&walkup).iter().all(|b| *b == Board::Nothing));
        // An office tower (Helix Data): its name once, then two ads.
        let helix = Ad { mark: Mark::local("Helix Data"), name: "Helix Data".into(), slogan: String::new() };
        let units = [unit(true, Occupant::Vacant), unit(false, Occupant::Main), unit(false, Occupant::Main)];
        let ex = Extras { units: &units, own: Some(&helix), business: Some(nd_sim::BusinessKind::Office), ads: live(), ..Extras::default() };
        let tower = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &ex);
        let boards = take_all(&tower);
        assert!(matches!(boards[0], Board::Name(_, "Helix Data")), "{boards:?}");
        assert_eq!(&boards[1..], &[Board::ToLet, Board::Ad, Board::Ad, Board::Nothing, Board::Nothing]);
        // Run down: one old painted word after the name, no ads.
        let worn = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.7, &ex);
        assert_eq!(&take_all(&worn)[1..4], &[Board::ToLet, Board::Ghost, Board::Nothing]);
        // A throwaway draw takes nothing.
        let dry = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &ex);
        assert_eq!(dry.dry(|| dry.take()), Board::Nothing);
        assert!(matches!(dry.take(), Board::Name(_, "Helix Data")));
        // A shop whose own business has the shopfront: its sign is the
        // shopfront's, not the style's again; a tenant upstairs has a board.
        let tid = BuildingId::default();
        let units = [unit(true, Occupant::Main), unit(false, Occupant::Tenant(tid))];
        let marks = [Some((Mark::local("Helix Data"), "Helix Data".to_string())), Some((Mark::local("Opal Dental"), "Opal Dental".to_string()))];
        let ex = Extras { units: &units, shop_marks: &marks, own: Some(&helix), business: Some(nd_sim::BusinessKind::Office), ads: live(), ..Extras::default() };
        let shop = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &ex);
        let boards = take_all(&shop);
        assert!(matches!(boards[0], Board::Name(_, "Opal Dental")), "{boards:?}");
        assert!(!boards.iter().any(|b| matches!(b, Board::Name(_, "Helix Data"))));
        // An empty shop building in a live city: TO LET, then ads.
        let empty = SignPlan::new(Style::SlabTower, LandUse::Commercial, 0.1, &Extras { ads: live(), ..Extras::default() });
        assert_eq!(&take_all(&empty)[..3], &[Board::ToLet, Board::Ad, Board::Ad]);
    }

    /// [r22-signs] Drawn: on a home with no shop, sign boards and hanging
    /// signs put nothing up (they spelled trade words in neon); on an
    /// office, the first board spells its business and the next is a
    /// framed ad (steel frame and lit screen).
    #[test]
    fn sign_boards_on_a_home_and_an_office() {
        use crate::surface::Geometry;
        let mut w = World::new(WorldConfig::default());
        w.add_road(&[glam::Vec2::new(-200.0, 0.0), glam::Vec2::new(200.0, 0.0)], 1, 1);
        w.add_zone(vec![glam::Vec2::new(-150.0, 8.0), glam::Vec2::new(150.0, 8.0), glam::Vec2::new(150.0, 80.0), glam::Vec2::new(-150.0, 80.0)], LandUse::Residential);
        let lot = w.lots.values().find(|l| l.usable()).cloned().expect("a lot");
        let (rules, pal) = (BuildingRules::default(), Palette::default());
        let finish = |lu| Finish { rules: rules.for_land_use(lu), style: rules.style(Tier::Mid), palette: &pal };
        let face = Face::from_edge(glam::Vec2::new(-4.0, -4.0), glam::Vec2::new(4.0, -4.0));
        let home = Ctx::new(&lot, Style::Tenement, LandUse::Residential, 4, Tier::Mid, 0.9, 3, finish(LandUse::Residential), &Extras::default());
        let mut g = Geometry::default();
        let mut rng = <rand_chacha::ChaCha8Rng as rand::SeedableRng>::seed_from_u64(1);
        for _ in 0..4 {
            super::super::parts::sign_board(&mut g, &home, &mut rng, &face, 0.0, 3.3, 4.0, 0.6);
            super::super::parts::vertical_sign(&mut g, &home, &mut rng, &face, 1.0, 4.0, 6.0);
        }
        assert_eq!(g.triangle_count(), 0, "a home put up a sign");
        let ad = crate::ads::Ad { mark: crate::logo::Mark::local("Helix Data"), name: "Helix Data".into(), slogan: String::new() };
        let ex = Extras { own: Some(&ad), business: Some(nd_sim::BusinessKind::Office), ..Extras::default() };
        let office = Ctx::new(&lot, Style::SlabTower, LandUse::Commercial, 8, Tier::Mid, 0.9, 3, finish(LandUse::Commercial), &ex);
        let glow = |g: &Geometry| g.parts.get(Surface::Glow.index()).map_or(0, |m| m.positions.len());
        let metal = |g: &Geometry| g.parts.get(Surface::Metal.index()).map_or(0, |m| m.positions.len());
        // A hanging sign too short for the name leaves it to the boards.
        let mut short = Geometry::default();
        super::super::parts::vertical_sign(&mut short, &office, &mut rng, &face, 1.0, 4.0, 1.0);
        assert_eq!(short.triangle_count(), 0);
        let mut name = Geometry::default();
        super::super::parts::sign_board(&mut name, &office, &mut rng, &face, 0.0, 3.3, 4.0, 0.6);
        assert!(glow(&name) > 40 && metal(&name) == 0, "the name in letters: {}", glow(&name));
        let mut framed = Geometry::default();
        super::super::parts::sign_board(&mut framed, &office, &mut rng, &face, 0.0, 3.3, 4.0, 0.6);
        assert!(glow(&framed) > 0 && metal(&framed) > 0, "an ad in a frame");
    }
}
