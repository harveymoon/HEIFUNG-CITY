//! [r42-density] The podium tower (`nd_sim::podium`): Hong Kong's ordinary
//! dense building. A podium of shops fills the plot to the sidewalk, three
//! to six floors: shop bays and a deep ledge along the street, big shop
//! windows over them, louvered garage floors up to a paved podium garden.
//! On it stand one or two slender towers: apartments in the cross plan of every
//! Hong Kong estate (a middle bay standing out between two wings, crammed
//! windows, a refuge floor part way up) or an office shaft in curtain wall.
//! Floors drawn are the sim's (`Ctx::floors`), the podium's share of them
//! `podium_floors`. Walls, glass, signs and wear are the palette's and the
//! shared kits', as on every style.

use super::hk;

use super::parts::*;
use super::{facade_kit, tower_kit, Ctx, Face};
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::hash::mix as mix_hash;
use nd_sim::zoning::polygon_area;
use nd_sim::{LandUse, Tier};
use rand::Rng;

/// The podium stands this far in from the plot's edge, m; on the street a
/// little more, so its ledge, awnings and signs hang over its own ground.
const EDGE: f32 = 0.35;
const FRONT: f32 = 1.1;
/// A podium floor is this much taller than an apartment's, m (shop ceilings).
const TALL: f32 = 0.5;
/// How far the middle bay of a tower of apartments stands out from its wings,
/// share of the depth.
const BAY: f32 = 0.11;

/// A tower's plan on the podium: its middle, width along the street, depth.
#[derive(Clone, Copy, Debug)]
struct Plan {
    at: Vec2,
    w: f32,
    d: f32,
}

impl Plan {
    fn poly(&self) -> Vec<Vec2> {
        rect(self.at.x, self.at.y, self.w * 0.5, self.d * 0.5)
    }
}

/// One or two towers over the podium `pod`: `nd_sim::podium::TOWER_COVER`
/// of it between them, two on a long podium, each well inside its edge.
fn plans(pod: &[Vec2]) -> Vec<Plan> {
    let (lo, hi) = bounds(pod);
    let (pw, pd) = (hi.x - lo.x, hi.y - lo.y);
    let want = polygon_area(pod).abs() * nd_sim::podium::TOWER_COVER;
    let two = pw > pd * 1.7 && pw > 44.0;
    let n = if two { 2 } else { 1 };
    let each = want / n as f32;
    // A slab a little wider than deep, or as the podium asks.
    let room = Vec2::new(pw / n as f32 - 4.0, pd - 4.0);
    let mut w = (each * 1.25).sqrt().min(room.x);
    let d = (each / w.max(1.0)).min(room.y).max(6.0);
    w = (each / d).min(room.x).max(7.0);
    let mid = poly_center(pod);
    let mut out: Vec<Plan> = Vec::new();
    for i in 0..n {
        let u = lo.x + pw * (i as f32 + 0.5) / n as f32;
        // Toward the back: the podium's garden faces the street.
        let v = (lo.y + hi.y) * 0.5 + (room.y - d).max(0.0) * 0.15;
        let to = if two { Vec2::new(u, mid.y) } else { mid };
        // On an odd plot, moved to the middle and slimmed until it stands on
        // the podium.
        let stands = |p: &Plan| p.poly().iter().all(|q| nd_sim::zoning::point_in_polygon(*q, pod) && distance_to_boundary(*q, pod) >= 1.0);
        let fit = (0..12).map(|k| k as f32 / 11.0).map(|t| Plan { at: Vec2::new(u, v).lerp(to, t), w: w * (1.0 - 0.45 * t), d: d * (1.0 - 0.45 * t) }).find(stands);
        out.extend(fit);
    }
    // A plot too odd for that: a tower as big as fits around its middle.
    if out.is_empty() {
        let r = inradius(pod).max(4.0);
        out.push(Plan { at: mid, w: r * 1.2, d: r * 1.2 });
    }
    out
}

/// The podium's outline: the plot's, in by [`EDGE`], the sides on a street
/// by [`FRONT`].
fn outline(c: &Ctx) -> Vec<Vec2> {
    let all = offset_poly(&c.lot_poly, EDGE);
    let faces = c.faces(&c.lot_poly);
    if faces.len() != c.lot_poly.len() {
        return all;
    }
    let insets: Vec<f32> = faces.iter().map(|f| if c.on_street(f) { FRONT } else { EDGE }).collect();
    let cut = offset_edges(&c.lot_poly, &insets);
    if cut.len() >= 3 && polygon_area(&cut).abs() > polygon_area(&all).abs() * 0.5 { cut } else { all }
}

/// The outlines of the towers on the podium, the tallest first.
pub(super) fn shafts(c: &Ctx) -> Vec<Vec<Vec2>> {
    plans(&outline(c)).iter().map(Plan::poly).collect()
}

pub fn podium_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pod = outline(c);
    let fh = c.fh();
    let pf = nd_sim::podium::podium_floors(c.floors.max(2)) as i32;
    let ph = pf as f32 * (fh + TALL);
    let up = (c.floors as i32 - pf).max(1);
    podium(g, c, rng, &pod, pf, fh + TALL);
    let towers = plans(&pod);
    podium_garden(g, c, rng, &pod, &towers, ph);
    for (i, p) in towers.iter().enumerate() {
        // The second of a pair a few floors lower.
        let n = if i == 0 { up } else { (up - 2 - (mix_hash(c.seed, 0x70D) % 3) as i32).max(1) };
        if c.land_use == LandUse::Commercial {
            office_shaft(g, c, rng, p, ph, n, fh);
        } else {
            apartments(g, c, rng, p, ph, n, fh, i as u64);
        }
    }
}

/// The podium on `pod`, `pf` floors of `fh`.
fn podium(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, pod: &[Vec2], pf: i32, fh: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let ph = pf as f32 * fh;
    let glassy = c.land_use == LandUse::Commercial || c.tier == Tier::High;
    // Floors of big shop windows over the street's, the garage over them:
    // a floor or two of it, none under offices (theirs is underground).
    let shops = if c.land_use == LandUse::Commercial { pf - 1 } else { (pf - 2).max(1) };
    let decks = (pf - 1 - shops).max(0);
    let (s, wall): (Surface, [f32; 3]) = if glassy { (Stone, mul(pal.stone, 1.05 - 0.2 * c.wear)) } else { (Concrete, mul(pick(rng, &pal.concrete), 0.95 - 0.2 * c.wear)) };
    extrude(g, f, s, pod, 0.0, ph, wall);
    let mut d = hk::stream(c);
    // The front first: the names and TO LET boards go up there before the
    // side street's.
    let mut faces = c.faces(pod);
    faces.sort_by_key(|f| !f.is_front);
    // The street front is the long one facing the road.
    let front = c.front_face(pod);
    let steel = mul(pal.steel, 0.7);
    for face in &faces {
        if face.len < 2.5 {
            continue;
        }
        if !c.on_street(face) {
            // A party wall: render, grime, pipes, a fan or two.
            facade_kit::wall_grain(g, c, face, 0.0, ph, wall, facade_kit::Grain::Render);
            grime(g, c, rng, face, 0.0, ph, 1.6);
            if face.len > 6.0 {
                hk::pipe_run(g, c, &mut d, face, face.len * 0.36, 0.0, ph, fh, 2);
            }
            louvers(g, c, face, fh * (1 + shops) as f32, decks, fh, steel);
            continue;
        }
        // Shops along the sidewalk, but for the lobby on the front.
        let lobby = face.is_front && (face.mid() - front.mid()).length() < 0.1 && face.len > 14.0;
        if lobby {
            let side = face.len * 0.5 - 3.4;
            for k in [-1.0f32, 1.0] {
                let (a, b) = (face.at(k * 3.4, 0.0), face.at(k * (3.4 + side), 0.0));
                let part = if k > 0.0 { Face::new(a, b, face.out) } else { Face::new(b, a, face.out) };
                hk::shops(g, c, &mut d, &Face { is_front: true, ..part }, 0.0, fh);
            }
            tower_kit::tower_lobby(g, c, face, 0.0, 5.2, (fh - 0.5).max(3.0), mul(pal.stone, 0.8), true);
        } else {
            hk::shops(g, c, &mut d, face, 0.0, fh);
        }
        // The deep ledge over the shops, the big shop windows over it.
        let depth = 1.3f32.min(c.reach_out(face) + 0.7);
        hk::ledge(g, c, face, fh + 0.05, depth, (0.0, 0.0), mul(wall, 0.85));
        for k in 1..=shops.min(pf - 1) {
            show_windows(g, c, rng, face, fh * k as f32, fh, mul(c.style.trim_color, 0.7));
        }
        louvers(g, c, face, fh * (1 + shops) as f32, decks, fh, steel);
        grime(g, c, rng, face, fh, ph, 1.0);
    }
    // String courses between the shop floors and the garage, a crown.
    let ys: Vec<f32> = (2..=shops + 1).filter(|k| *k < pf).map(|k| fh * k as f32 + 0.15).collect();
    facade_kit::courses(g, c, pod, &ys, 0.3, 0.12, s, mul(wall, 1.08));
    parapet(g, c, pod, ph, 1.05, 0.2, s, mul(wall, 0.92));
    // A billboard over the street and the signs hung out along it.
    if front.len > 12.0 && pf >= 3 {
        let w = (front.len * 0.32).min(11.0);
        let t = if c.seed % 2 == 0 { front.len * 0.27 } else { -front.len * 0.27 };
        hk::podium_billboard(g, c, &mut d, &front, t, fh * 2.4 + 0.6, w, (ph - fh * 2.4 - 0.9).clamp(1.8, 4.6));
    }
    if !glassy {
        hk::sign_forest(g, c, &front, fh + 0.6, ph, fh, None);
    }
    hk::corner_neon(g, c, &mut d, &front, hk::street_end(&front), fh + 0.8, ph - fh - 1.2);
}

/// A floor of big shop windows on `face` from `y0`: a pane every 3.4 m in
/// a dark frame, lit when the shop is open.
fn show_windows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, fh: f32, frame: [f32; 3]) {
    let n = ((face.len - 1.0) / 3.4).floor() as i32;
    if n < 1 {
        return;
    }
    let step = (face.len - 1.0) / n as f32;
    let (w, h) = (step * 0.84, fh * 0.62);
    let y = y0 + fh * 0.52;
    for i in 0..n {
        let t = -(face.len - 1.0) * 0.5 + (i as f32 + 0.5) * step;
        face.window_frame(g, c, t, y, w, h, 0.2, frame);
        if coin(rng, 0.45 + 0.5 * c.lit_chance()) {
            let col = mul(pick(rng, &c.style.window_colors), 0.7);
            face.glaze(g, c, t, y, crate::depth::PANE, w, h, Pane::Lit(col));
        } else {
            face.glaze(g, c, t, y, crate::depth::PANE, w, h, Pane::Dark);
        }
    }
}

/// Garage floors: a dark opening the length of the wall behind three
/// blades a floor.
fn louvers(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, col: [f32; 3]) {
    let f = &c.frame;
    let w = face.len - 1.6;
    if w < 2.0 {
        return;
    }
    for k in 0..floors {
        let y = y0 + k as f32 * fh + fh * 0.55;
        face.decal(g, f, Matte, 0.0, y, 0.014, w, fh * 0.5, [0.05, 0.05, 0.055]);
        g.lod(Lod::Mid, |g| {
            for b in -1..=1 {
                hk::wall_box(g, c, Metal, face, 0.0, y + b as f32 * fh * 0.17, 0.02, Vec3::new(w, 0.12, 0.14), col);
            }
        });
    }
}

/// The podium's roof around the towers: paved, planters and trees along the
/// street edge, a pool on an expensive one, plant along the back.
fn podium_garden(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, pod: &[Vec2], towers: &[Plan], y: f32) {
    let f = &c.frame;
    let pal = c.palette;
    ground(g, f, Paving, &offset_poly(pod, 0.22), y + 0.03, mul(pal.paving, 0.9));
    let clear = |p: Vec2, r: f32| nd_sim::zoning::point_in_polygon(p, pod) && distance_to_boundary(p, pod) >= r + 0.3 && towers.iter().all(|t| (p.x - t.at.x).abs() > t.w * 0.5 + r || (p.y - t.at.y).abs() > t.d * 0.5 + r);
    let front = c.front_face(pod);
    let n = (front.len / 4.5).floor() as i32;
    for i in 0..n {
        let p = front.at(-front.len * 0.5 + (i as f32 + 0.5) * front.len / n as f32, -1.5);
        if !clear(p, 0.7) {
            continue;
        }
        f.bx(g, Concrete, p.x, y + 0.35, p.y, Vec3::new(2.4, 0.7, 1.0), mul(pal.stone, 0.9));
        g.lod(Lod::Mid, |g| f.bx(g, Foliage, p.x, y + 0.85, p.y, Vec3::new(2.1, 0.5, 0.75), mul(pal.foliage, 0.9)));
        if i % 2 == 0 {
            // [tree-size] A planter tree as every roof terrace's
            // (`PLANTER_TREE_H`, `PLANTER_TREE_R`).
            crate::trees::tree(g, f.to_world(p.x, p.y), y + 0.7, crate::trees::Species::Broadleaf, PLANTER_TREE_H, PLANTER_TREE_R.min(1.2), pal.bark, pal.foliage);
        }
    }
    let (lo, hi) = bounds(pod);
    // The pool of an expensive block, on whichever side has the room.
    if c.tier == Tier::High && c.land_use != LandUse::Commercial {
        for u in [lo.x + 5.0, hi.x - 5.0] {
            let p = Vec2::new(u, (lo.y + hi.y) * 0.5);
            if clear(p, 3.2) {
                f.bx(g, Stone, p.x, y + 0.2, p.y, Vec3::new(4.6, 0.4, 6.4), mul(pal.stone, 1.15));
                f.flat(g, Glass, p.x, y + 0.43, p.y, 3.8, 5.6, 0.0, [0.10, 0.42, 0.52]);
                break;
            }
        }
    }
    // Plant along the back edge.
    let back = hi.y - 2.2;
    let mut u = lo.x + 3.0;
    while u < hi.x - 3.0 {
        let p = Vec2::new(u, back);
        if clear(p, 1.3) && coin(rng, 0.6) {
            chiller(g, c, p, y, 2.0, 1.4, 0.0, mul(pal.steel, 0.85 - 0.2 * c.wear));
        }
        u += 4.2;
    }
}

/// A tower of apartments: the cross plan, floor over floor of small windows,
/// a refuge floor, tanks and elevator rooms on its roof.
#[allow(clippy::too_many_arguments)]
fn apartments(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: &Plan, y0: f32, floors: i32, fh: f32, which: u64) {
    let f = &c.frame;
    let pal = c.palette;
    let h = mix_hash(c.seed, 0xF1A7 + which);
    let s = [Plaster, Panel, Concrete][(h % 3) as usize];
    let tone = match s {
        Concrete => pick(rng, &pal.concrete),
        _ => pick(rng, &pal.plaster),
    };
    let wall = mul(tone, 1.0 - 0.2 * c.wear);
    let bay = mul(wall, if h & 8 == 0 { 1.1 } else { 0.8 });
    let top = y0 + floors as f32 * fh;
    let mid_w = p.w * 0.4;
    let wing_w = p.w * 0.3;
    let wing_d = p.d * (1.0 - 2.0 * BAY);
    let mid = rect(p.at.x, p.at.y, mid_w * 0.5, p.d * 0.5);
    let wing = |k: f32| rect(p.at.x + k * (mid_w + wing_w) * 0.5, p.at.y, wing_w * 0.5, wing_d * 0.5);
    let refuge = if floors >= 24 { Some(floors / 2) } else { None };
    let bands = (h & 16 == 0).then(|| hk::tile_tone(c, &mut hk::stream(c)));
    let cages = if c.tier == Tier::Low { 0.05 } else { 0.0 };
    let dress = hk::FlatDress { more_ac: if c.tier == Tier::High { 0.12 } else { 0.3 }, ledge_below: false, deep: true };
    let mut dress_face = |g: &mut Geometry, face: &Face, col: [f32; 3], spacing: f32| {
        if face.len < 2.2 {
            return;
        }
        if let Some(t) = bands {
            hk::tile_bands(g, c, face, y0, floors - 1, fh, t);
        }
        // Two runs of floors, the refuge floor between them left open.
        let cut = refuge.unwrap_or(floors);
        hk::flat_windows_on(g, c, rng, face, y0, cut, fh, spacing, 0.12 + 0.15 * c.style.clutter, cages, dress, Some((s, col)));
        if let Some(r) = refuge {
            hk::flat_windows_on(g, c, rng, face, y0 + (r + 1) as f32 * fh, floors - r - 1, fh, spacing, 0.12 + 0.15 * c.style.clutter, cages, dress, Some((s, col)));
            face.decal(g, f, Matte, 0.0, y0 + (r as f32 + 0.5) * fh, 0.026, face.len - 0.3, fh * 0.6, [0.04, 0.04, 0.05]);
        }
        grime(g, c, rng, face, y0, top, 0.7);
    };
    extrude(g, f, s, &mid, y0, top, bay);
    for face in c.faces(&mid) {
        // Its two flanks stand against the wings.
        if face.out.y.abs() > 0.5 {
            dress_face(g, &face, bay, 2.1);
        }
    }
    for k in [-1.0f32, 1.0] {
        let poly = wing(k);
        extrude(g, f, s, &poly, y0, top, wall);
        for face in c.faces(&poly) {
            if face.out.x * k > -0.5 {
                dress_face(g, &face, wall, 2.1);
            }
        }
        parapet(g, c, &poly, top, 0.9, 0.18, s, mul(wall, 0.9));
    }
    // The middle bay goes on up as the elevator room and the tanks.
    let cap = rect(p.at.x, p.at.y, mid_w * 0.42, p.d * 0.3);
    parapet(g, c, &mid, top, 0.9, 0.18, s, mul(bay, 0.9));
    extrude(g, f, s, &cap, top, top + 4.2, mul(bay, 0.95));
    extrude(g, f, Concrete, &offset_poly(&cap, -0.25), top + 4.2, top + 4.5, mul(bay, 0.8));
    let mut d = hk::stream(c);
    for k in [-1.0f32, 1.0] {
        hk::roof_clutter(g, c, &mut d, &wing(k), top, 0.9);
        if c.tier == Tier::Low {
            hk::roof_huts(g, c, &wing(k), top);
        }
    }
    mast(g, c, p.at, top + 4.5);
}

/// An office shaft in curtain wall, its plant behind a screen on the roof.
fn office_shaft(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: &Plan, y0: f32, floors: i32, fh: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let poly = p.poly();
    let top = y0 + floors as f32 * fh;
    let glass = pick(rng, &pal.glass);
    extrude(g, f, Glass, &poly, y0, top, glass);
    curtain_lights(g, c, rng, &poly, y0, floors, fh);
    let frame = mul(c.style.trim_color, 0.8);
    for face in c.faces(&poly) {
        tower_kit::curtain_grid(g, c, &face, y0, floors, fh, 1.5, frame);
    }
    // The plant floors read as dark bands from across the harbor.
    let band_y = [floors / 3, floors * 2 / 3];
    for k in band_y.into_iter().filter(|_| floors >= 18) {
        for face in c.faces(&poly) {
            face.bx(g, f, Metal, 0.0, y0 + (k as f32 + 0.5) * fh, 0.1, Vec3::new(face.len, fh * 0.9, 0.24), mul(pal.steel, 0.35));
        }
    }
    let screen = offset_poly(&poly, 1.2);
    extrude(g, f, Metal, &screen, top, top + 3.4, mul(pal.steel, 0.55));
    parapet(g, c, &poly, top, 1.1, 0.2, Metal, mul(pal.steel, 0.6));
    tower_kit::bmu(g, c, &poly, top, mix([0.86, 0.85, 0.80], pal.rust, 0.25 * c.wear));
    let front = c.front_face(&poly);
    sign_board(g, c, rng, &front, 0.0, top - 1.8, (front.len * 0.6).min(12.0), 1.5);
    mast(g, c, p.at, top + 3.4);
}

/// A mast with its aviation light.
fn mast(g: &mut Geometry, c: &Ctx, at: Vec2, y: f32) {
    c.frame.bx(g, Matte, at.x, y + 2.5, at.y, Vec3::new(0.2, 5.0, 0.2), c.palette.steel);
    aviation_light_local(g, &c.frame, c.palette, at.x, y + 5.2, at.y, 0.35);
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::palette::Palette;
    use nd_sim::estate::Form;

    fn site(w: f32, d: f32) -> Lot {
        let mut lot = super::super::tests::many_lots(nd_sim::LandUse::Residential).into_iter().next().expect("a lot");
        let (a, along) = (lot.corners[0], (lot.corners[1] - lot.corners[0]).normalize());
        let inward = Vec2::new(-along.y, along.x);
        lot.corners = [a, a + along * w, a + along * w + inward * d, a + inward * d];
        lot.polygon = lot.corners.to_vec();
        lot.front_edge = [lot.corners[0], lot.corners[1]];
        lot.center = a + along * w * 0.5 + inward * d * 0.5;
        lot
    }

    fn draw(lot: &Lot, lu: LandUse, floors: u8, tier: Tier, seed: u64) -> Geometry {
        let extras = Extras { form: Some(Form::PodiumTower), prime_site: true, ..Extras::default() };
        assert_eq!(choose_style(lot, lu, floors, tier, seed, &BuildingRules::default(), &extras), Style::PodiumTower);
        generate_building(lot, lu, floors, tier, 0.9, seed, &BuildingRules::default(), &Palette::default(), &extras)
    }

    /// The podium fills the plot, the tower over it is slender and as tall
    /// as the sim says, and nothing hangs more than a sign's reach over the
    /// street.
    #[test]
    fn a_podium_fills_the_plot_and_a_slender_tower_stands_on_it() {
        for (w, d) in [(24.0, 26.0), (40.0, 28.0), (56.0, 24.0)] {
            let lot = site(w, d);
            for (lu, floors) in [(LandUse::Residential, 32u8), (LandUse::Residential, 58), (LandUse::Commercial, 40)] {
                let g = draw(&lot, lu, floors, Tier::Mid, 7 + floors as u64);
                let (frame, _) = Frame::lot_local(&lot);
                let span = |y0: f32, y1: f32| {
                    let mut lo = Vec2::splat(f32::MAX);
                    let mut hi = Vec2::splat(f32::MIN);
                    for (_, m) in g.iter() {
                        for p in m.positions.iter().filter(|p| p[1] > y0 && p[1] < y1) {
                            let q = frame.to_local(Vec2::new(p[0], p[2]));
                            lo = lo.min(q);
                            hi = hi.max(q);
                        }
                    }
                    hi - lo
                };
                let low = span(-0.1, 14.0);
                assert!(low.x > w * 0.95 && low.y > d * 0.9, "{lu:?} {w}x{d}: the podium spans {low:?}");
                assert!(low.x < w + 4.0 && low.y < d + 4.0, "{lu:?} {w}x{d}: nothing far over the street: {low:?}");
                let fh = BuildingRules::default().for_land_use(lu).floor_height;
                let high = span(floors as f32 * fh * 0.6, floors as f32 * fh * 0.9);
                assert!(high.x * high.y < w * d * 0.62, "{lu:?} {w}x{d}: a slender shaft: {high:?}");
                let top = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(0.0, f32::max);
                assert!(top > floors as f32 * fh && top < floors as f32 * fh + 16.0, "{lu:?} {floors} floors: {top:.0} m");
            }
        }
    }

    /// Under construction it goes up in its own shape: over the podium the
    /// site is as slender as the tower will be (it was a slab over the whole
    /// plot, which shrank to the tower on the day it opened), and a pair of
    /// towers has a deck each, none across the gap.
    #[test]
    fn a_site_goes_up_as_the_tower_it_will_be() {
        for (w, d) in [(24.0, 26.0), (40.0, 28.0), (56.0, 24.0)] {
            let lot = site(w, d);
            for (lu, floors) in [(LandUse::Residential, 32u8), (LandUse::Commercial, 48)] {
                let at = |progress: Option<f32>| {
                    let extras = Extras { form: Some(Form::PodiumTower), prime_site: true, animated_cranes: true, construction: progress, ..Extras::default() };
                    generate_building(&lot, lu, floors, Tier::Mid, 0.9, 11, &BuildingRules::default(), &Palette::default(), &extras)
                };
                let (frame, _) = Frame::lot_local(&lot);
                let ph = nd_sim::podium::podium_floors(floors) as f32 * 4.6;
                // The triangles between two heights, on the plan, and their
                // areas (the crane's mast stands there too: thin steel).
                let tris = |g: &Geometry, y0: f32, y1: f32| -> Vec<([Vec2; 3], f32)> {
                    let mut out = Vec::new();
                    for (_, m) in g.iter() {
                        for t in m.indices.chunks_exact(3) {
                            let v = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
                            if v.iter().all(|p| p[1] > y0 && p[1] < y1) {
                                let [a, b, c] = v.map(Vec3::from);
                                out.push((v.map(|p| frame.to_local(Vec2::new(p[0], p[2]))), (b - a).cross(c - a).length() * 0.5));
                            }
                        }
                    }
                    out
                };
                for progress in [0.4, 0.7, 0.9] {
                    let g = at(Some(progress));
                    let name = format!("{lu:?} {floors} floors on {w}x{d} at {progress}");
                    let top = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(0.0, f32::max);
                    assert!(top > ph + 15.0, "{name}: {top:.0} m so far");
                    let (sw, sd) = (w * 0.5 - 1.8, d * 0.5 - 1.8);
                    let edge: f32 = tris(&g, ph + 1.5, top + 1.0).iter().filter(|(t, _)| t.iter().any(|p| p.x.abs() > sw || p.y.abs() > sd)).map(|t| t.1).sum();
                    assert!(edge < 20.0, "{name}: {edge:.0} m2 of walls over the podium's edges");
                    // The gap between a pair is open from the podium up.
                    if w > 50.0 {
                        let across = tris(&g, ph + 1.5, top + 1.0).iter().filter(|(t, _)| t.iter().any(|p| p.x < -3.0) && t.iter().any(|p| p.x > 3.0)).count();
                        assert_eq!(across, 0, "{name}: no deck across the gap");
                    }
                    assert_eq!(g.cranes.len(), 1, "{name}: its crane");
                }
            }
        }
    }

    /// On a corner plot the podium has shops along both streets, a blank
    /// party wall only where a neighbor may stand.
    #[test]
    fn a_corner_podium_has_shops_on_both_streets() {
        let lot = site(30.0, 34.0);
        let (frame, _) = Frame::lot_local(&lot);
        let draw = |street_edges: &[[Vec2; 2]]| {
            let extras = Extras { form: Some(Form::PodiumTower), prime_site: true, street_edges, ..Extras::default() };
            generate_building(&lot, LandUse::Residential, 36, Tier::Mid, 0.9, 5, &BuildingRules::default(), &Palette::default(), &extras)
        };
        // Glass (dark or lit) at the sidewalk within a meter of a side wall.
        let glass = |g: &Geometry, side: f32| {
            let mut area = 0.0;
            for (_, m) in g.iter().filter(|(s, _)| matches!(s, Surface::Glass | Surface::Glow)) {
                for t in m.indices.chunks_exact(3) {
                    let v = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                    let on = v.iter().all(|p| p.y < 9.0 && (frame.to_local(Vec2::new(p.x, p.z)).x * side - 15.0).abs() < 1.4);
                    let flat = (v[1] - v[0]).cross(v[2] - v[0]);
                    if on && flat.y.abs() < 0.1 * flat.length() {
                        area += flat.length() * 0.5;
                    }
                }
            }
            area
        };
        let c = &lot.corners;
        let front = [c[0], c[1]];
        let one = draw(&[front]);
        assert!(glass(&one, 1.0) < 2.0 && glass(&one, -1.0) < 2.0, "party walls are blank");
        for (edge, side) in [([c[1], c[2]], 1.0), ([c[3], c[0]], -1.0)] {
            let g = draw(&[front, edge]);
            let (street, wall) = (glass(&g, side), glass(&g, -side));
            assert!(street > 40.0 && wall < 2.0, "{street:.0} m2 of shop windows on the side street, {wall:.0} m2 on the party wall");
        }
    }

    #[test]
    fn it_is_drawn_the_same_every_time() {
        let lot = site(30.0, 30.0);
        let (a, b) = (draw(&lot, LandUse::Residential, 40, Tier::Low, 3), draw(&lot, LandUse::Residential, 40, Tier::Low, 3));
        assert_eq!(a.iter().map(|(_, m)| m.positions.len()).sum::<usize>(), b.iter().map(|(_, m)| m.positions.len()).sum::<usize>());
    }
}
