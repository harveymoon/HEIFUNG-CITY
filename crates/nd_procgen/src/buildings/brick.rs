//! [r4-brick] The Brick & Steel look of the Foundry Row story: red-brick
//! worker rows, warehouse lofts with steel windows and rooftop water
//! towers, a converted mill, brick workshops, the corner pub, the union
//! hall and a loft estate for the district's rich (the McMansion and the
//! billionaire's mansion of a Foundry Row district). The works themselves
//! (saw-tooth sheds, the foundry, the gas works) are in `brick_works.rs`.
//!
//! The look is stylised and gritty: soot-darkened brick on a plinth of
//! blue engineering brick, stone sills and soldier-course lintels, steel
//! windows of many small panes, slate roofs with chimney stacks, painted
//! ghost signs on blank party walls, fire escapes and hoist beams. At
//! night the windows glow amber and the yards and walls are lit by
//! sodium-orange lamps (lit only after dark, `NIGHT_MARK`).
//!
//! Every choice comes from the building's seed: the mass and the windows
//! from its main stream, the per-window frame and pane grid from a hash
//! of the seed, the face and the window, so the same building is the same
//! from every camera. Sills, lintels, glazing bars, pots and braces go into
//! the detail layers ([`Lod`]) the renderer drops with distance.

use super::kit::*;
use super::parts::*;
use super::{Board, Ctx, Face};
use crate::depth::{FRAME, PANE};
use crate::hash::hash2_salted;
use crate::surface::{Geometry, Lod, Surface::*};
use crate::trees::Species;
use glam::{Vec2, Vec3};
use rand::Rng;

/// Common red bricks, from bright to sooty.
pub(super) const BRICKS: [[f32; 3]; 5] = [[0.42, 0.17, 0.11], [0.48, 0.21, 0.13], [0.36, 0.15, 0.11], [0.45, 0.24, 0.16], [0.32, 0.15, 0.12]];
/// Tar and gravel on a flat roof.
pub(super) const ROOFING: [f32; 3] = [0.15, 0.14, 0.14];
/// Blue engineering brick for plinths, copings and chimney bands.
pub(super) const ENGINEERING: [f32; 3] = [0.17, 0.15, 0.16];
/// Sills, lintels and copings.
pub(super) const STONE: [f32; 3] = [0.62, 0.58, 0.50];
/// Window steel: black, works green, oxide red, gunmetal.
pub(super) const STEELS: [[f32; 3]; 4] = [[0.11, 0.12, 0.13], [0.17, 0.24, 0.21], [0.32, 0.13, 0.10], [0.22, 0.24, 0.27]];
/// Welsh slate.
pub(super) const SLATE: [f32; 3] = [0.13, 0.14, 0.16];
/// A sodium street lamp.
pub(super) const SODIUM: [f32; 3] = [2.3, 1.1, 0.26];
/// The glow of a furnace mouth or a pour.
pub(super) const FURNACE: [f32; 3] = [2.6, 0.85, 0.18];
/// Soot.
pub(super) const SOOT: [f32; 3] = [0.09, 0.08, 0.08];
/// Weathered cedar of a water tower's tank.
const TANK_WOOD: [f32; 3] = [0.40, 0.30, 0.22];
/// Warm window lights: amber, tungsten, sodium spill.
pub(super) const WARM: [[f32; 3]; 4] = [[1.35, 0.85, 0.40], [1.25, 0.95, 0.55], [1.40, 0.72, 0.30], [1.15, 0.90, 0.62]];
/// Painted doors: works green, oxblood, black, faded blue.
const DOORS: [[f32; 3]; 4] = [[0.14, 0.26, 0.18], [0.36, 0.08, 0.07], [0.08, 0.08, 0.09], [0.20, 0.27, 0.36]];
/// Faded paint of a ghost sign: cream, white, ochre.
const GHOST: [[f32; 3]; 3] = [[0.70, 0.64, 0.50], [0.74, 0.72, 0.66], [0.66, 0.50, 0.24]];
/// Salt of the per-window hash.
const PANE_SALT: u64 = 0xB41C_57EE;
/// Depths off a wall: lintels and ghost signs under the frames ([`FRAME`]),
/// glazing bars just proud of the glass ([`PANE`]).
const LINTEL: f32 = 0.012;
const GHOST_INK: f32 = 0.016;
/// A carved band over the lintels and the grime (0.02), under the frames.
const BAND: f32 = 0.0215;
const BAR: f32 = PANE + 0.008;
/// [r41-districts] A coat of paint over brick: over the wall finish's
/// layers (to 4.2 mm), under the blank walls' patches (5.2 mm and up).
const COAT: f32 = 0.0046;

/// One building's colours.
#[derive(Clone, Copy)]
pub(super) struct Paint {
    pub brick: [f32; 3],
    /// The plinth, copings and bands.
    pub dark: [f32; 3],
    pub trim: [f32; 3],
    /// Window steel.
    pub steel: [f32; 3],
    pub roof: [f32; 3],
    pub door: [f32; 3],
}

/// A building's paint: a brick darkened by soot as it wears.
pub(super) fn paint(c: &Ctx, rng: &mut impl Rng) -> Paint {
    let soot = 1.0 - 0.25 * c.wear;
    Paint {
        brick: mul(pick(rng, &BRICKS), soot * rng.random_range(0.92..1.06)),
        dark: mul(ENGINEERING, rng.random_range(0.9..1.15)),
        trim: mul(STONE, 1.0 - 0.3 * c.wear),
        steel: pick(rng, &STEELS),
        roof: mul(SLATE, rng.random_range(0.9..1.1)),
        door: pick(rng, &DOORS),
    }
}

/// A warm window light, or dark glass, by the building's lit chance.
pub(super) fn light(c: &Ctx, rng: &mut impl Rng) -> Pane {
    if coin(rng, c.lit_chance()) { Pane::Lit(mul(pick(rng, &WARM), rng.random_range(0.6..1.0))) } else { Pane::Dark }
}

/// A face's identity for the per-window hash: its middle, to the decimetre.
fn face_key(c: &Ctx, face: &Face) -> u64 {
    let m = face.mid();
    hash2_salted((m.x * 10.0).round() as i64 as u64, (m.y * 10.0).round() as i64 as u64, PANE_SALT ^ c.seed)
}

/// A steel window as main draws it (frame, glass, a lintel and sill at
/// `Mid`, a shallow reveal and glazing bars at `Near`): the Empire styles'
/// (`empire.rs`). [r41-districts] The brick district styles draw
/// [`steel_window_deep`] (set deep in the wall, a gauged arch or lintel).
#[allow(clippy::too_many_arguments)]
pub(super) fn steel_window(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, nu: u32, nv: u32, pane: Pane, pt: &Paint) {
    let f = &c.frame;
    face.decal(g, f, Matte, t, y, FRAME, w + 0.16, h + 0.16, pt.steel);
    face.glaze(g, c, t, y, PANE, w, h, pane);
    g.lod(Lod::Mid, |g| {
        face.decal(g, f, Brick, t, y + h * 0.5 + 0.24, LINTEL, w + 0.5, 0.3, mul(pt.brick, 0.78));
        super::hk::wall_box(g, c, Stone, face, t, y - h * 0.5 - 0.12, 0.0, Vec3::new(w + 0.3, 0.12, 0.14), pt.trim);
    });
    g.lod(Lod::Near, |g| {
        face.reveal(g, c, t, y, w, h, 0.08, REVEAL, pt.steel);
        for i in 1..nu {
            let bt = t - w * 0.5 + w * i as f32 / nu as f32;
            face.decal(g, f, Matte, bt, y, BAR, 0.06, h, pt.steel);
        }
        for j in 1..nv {
            let by = y - h * 0.5 + h * j as f32 / nv as f32;
            face.decal(g, f, Matte, t, by, BAR + 0.002, w, 0.06, pt.steel);
        }
    });
}

/// A steel window `w` by `h` centred `t` along a face at height `y`: a
/// steel frame, the glazing, and (detail) an arch or lintel over it (under a
/// parapet: no eaves to keep below), a stone sill and glazing bars making
/// `nu` by `nv` small panes.
#[allow(clippy::too_many_arguments)]
fn steel_window_deep(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, nu: u32, nv: u32, pane: Pane, pt: &Paint) {
    steel_window_under(g, c, face, t, y, w, h, nu, nv, pane, pt, f32::INFINITY);
}

/// [r41-districts] [`steel_window`] on a wall that ends at `top` (its
/// eaves, gutter or coping): where the gauged arch would run up past it
/// ([`arch_top`]) the head is a soldier course that fits, or none.
#[allow(clippy::too_many_arguments)]
pub(super) fn steel_window_under(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, nu: u32, nv: u32, pane: Pane, pt: &Paint, top: f32) {
    let f = &c.frame;
    face.decal(g, f, Matte, t, y, FRAME, w + 0.16, h + 0.16, pt.steel);
    face.glaze(g, c, t, y, PANE, w, h, pane);
    // [r41-districts] Set deep into the wall (a reveal that reads from a
    // few blocks off) on a stone sill, under its soldier-course lintel.
    // A gauged brick arch over the narrower openings, a soldier course over
    // the wide ones.
    // The reveal is the brick wall's own thickness (its surround in the
    // wall's brick, its returns in shadow): a hole in the wall, not a frame
    // stuck on it. The gauged arch in rubbed brick, a shade lighter and
    // finer than the wall, so it reads from across the street.
    let rubbed = mul(mix(pt.brick, [0.78, 0.52, 0.38], 0.5), 1.08);
    let arch = w < 2.4 && arch_top(w, y, h, 0.08) <= top - 0.05;
    let head = if arch { Head::Arch(Brick, rubbed) } else { Head::None };
    deep_window(g, c, face, t, y, w, h, 0.08, (Brick, mul(pt.brick, 0.94)), Some(pt.trim), head);
    // A soldier course over the wide openings, and over a narrow one
    // whose arch would not fit under the wall's top.
    if !arch && y + h * 0.5 + 0.39 <= top - 0.05 {
        g.lod(Lod::Mid, |g| face.decal(g, f, Brick, t, y + h * 0.5 + 0.24, LINTEL, w + 0.5, 0.3, mul(rubbed, 0.86)));
    }
    // [r41-districts] Soot and rain down from the sill's ends.
    sill_streaks(g, c, face, t, y - h * 0.5 - 0.18, w + 0.3, h * 0.6, Some((Brick, pt.brick)), nd_sim::hash::mix(face_key(c, face), (t * 10.0) as i64 as u64 ^ ((y * 10.0) as u64) << 24));
    // [r41-districts] The steel frame round the glass and the small-pane
    // grid read from a few blocks off: an industrial window is its grid.
    g.lod(Lod::Mid, |g| {
        for s in [-1.0f32, 1.0] {
            face.decal(g, f, Matte, t + s * (w * 0.5 - 0.035), y, BAR, 0.07, h, pt.steel);
            face.decal(g, f, Matte, t, y + s * (h * 0.5 - 0.035), BAR + 0.002, w - 0.14, 0.07, pt.steel);
        }
        for i in 1..nu {
            let bt = t - w * 0.5 + w * i as f32 / nu as f32;
            face.decal(g, f, Matte, bt, y, BAR, 0.06, h - 0.14, pt.steel);
        }
        for j in 1..nv {
            let by = y - h * 0.5 + h * j as f32 / nv as f32;
            face.decal(g, f, Matte, t, by, BAR + 0.002, w - 0.14, 0.06, pt.steel);
        }
    });
}

/// Steel windows across a face, `floors` storeys from `y0`, one a bay of
/// about `spacing`: each `wf` of its bay wide and `hf` of a storey high.
/// The pane grid changes a little from window to window (the hash).
#[allow(clippy::too_many_arguments)]
pub(super) fn window_rows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32, wf: f32, hf: f32, pt: &Paint) {
    let usable = face.len - 1.2;
    let n = (usable / spacing).floor() as i32;
    if n < 1 || floors < 1 {
        return;
    }
    let step = usable / n as f32;
    let (w, h) = ((step * wf).min(3.6), (fh * hf).min(3.2));
    let key = face_key(c, face);
    for k in 0..floors {
        let y = y0 + k as f32 * fh + fh * 0.52;
        for i in 0..n {
            let t = -usable * 0.5 + (i as f32 + 0.5) * step;
            let hh = hash2_salted(key, ((k as u64) << 16) | i as u64, PANE_SALT);
            let nu = 2 + (hh % 3) as u32 * (w > 1.6) as u32;
            let nv = 3 + ((hh >> 8) % 2) as u32;
            let pane = light(c, rng);
            steel_window_deep(g, c, face, t, y, w, h, nu, nv, pane, pt);
        }
    }
}

/// The brick body of a block: the walls on a plinth of engineering brick,
/// a string course every `course` floors and a stone-coped parapet.
#[allow(clippy::too_many_arguments)]
pub(super) fn brick_body(g: &mut Geometry, c: &Ctx, poly: &[Vec2], h: f32, floors: i32, fh: f32, course: i32, parapet_h: f32, pt: &Paint) {
    brick_body_on(g, c, poly, h, floors, fh, course, parapet_h, pt, Brick, (RoofFelt, mul(ROOFING, 1.0 + 0.3 * c.wear)));
}

/// [r41-districts] [`brick_body`] with its walls in `wall` (Plaster where
/// the brick is painted over) and its flat roof in `cover` ([`flat_cover`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn brick_body_on(g: &mut Geometry, c: &Ctx, poly: &[Vec2], h: f32, floors: i32, fh: f32, course: i32, parapet_h: f32, pt: &Paint, wall: crate::surface::Surface, cover: (crate::surface::Surface, [f32; 3])) {
    let f = &c.frame;
    extrude(g, f, wall, poly, 0.0, h, pt.brick);
    cornice(g, c, poly, 0.45, 0.9, 0.06, Brick, pt.dark);
    if course > 0 {
        for k in (course..floors).step_by(course as usize) {
            cornice(g, c, poly, k as f32 * fh, 0.22, 0.07, Stone, pt.trim);
        }
    }
    if parapet_h > 0.0 {
        parapet(g, c, poly, h, parapet_h, 0.35, wall, pt.brick);
        cornice(g, c, poly, h + parapet_h + 0.06, 0.12, 0.08, Stone, pt.trim);
        // The flat roof's tar and gravel inside the parapet.
        let roof = offset_poly(poly, 0.36);
        if roof.len() >= 3 {
            ground(g, f, cover.0, &roof, h + 0.03, cover.1);
        }
    }
}

/// A slate roof on a rectangle: two slopes `rise` high meeting at a ridge
/// along u (`along_u`) or v, the eaves `eave` out over the long walls and
/// brick gables at the ends (the kit's [`house_roof`]: fascia, soffit,
/// barge boards, gutters and ridge tiles; dark painted trim).
#[allow(clippy::too_many_arguments)]
pub(super) fn pitched(g: &mut Geometry, c: &Ctx, r: &R, y: f32, rise: f32, along_u: bool, eave: f32, roof: [f32; 3], gable: [f32; 3]) -> Option<HostRoof> {
    if r.w().min(r.d()) < 0.6 || rise < 0.1 {
        return None;
    }
    let look = RoofLook { cover: (Shingles, roof), wall: (Brick, gable), trim: mul(gable, 0.55), eave, verge: 0.08, gutters: eave > 0.05 };
    Some(house_roof(g, c, &RoofSpan::of(r, along_u), y, rise, HouseRoof::Gable, &look))
}

/// A house chimney stack at lot-local `p` standing from `y` (under the
/// roof) to `top` through the roof at `y_roof` (the roof's surface at the
/// stack: its lead flashing goes there) (the kit's [`house_chimney`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn chimney_stack(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, top: f32, y_roof: f32, w: f32, pt: &Paint) {
    house_chimney(g, c, p, Vec2::X, y, top, y_roof, w, 0.7, mul(pt.brick, 0.85));
}

/// A sodium lamp on a bracket off a face at height `y`: lit after dark.
pub(super) fn wall_lamp(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32) {
    let f = &c.frame;
    g.lod(Lod::Mid, |g| face.bx(g, f, Matte, t, y + 0.12, 0.38, Vec3::new(0.06, 0.06, 0.76), CHARCOAL));
    face.bx(g, f, Matte, t, y, 0.72, Vec3::new(0.46, 0.16, 0.34), CHARCOAL);
    let from = g.get(Glow).colors.len();
    face.bx(g, f, Glow, t, y - 0.2, 0.72, Vec3::new(0.3, 0.22, 0.22), SODIUM);
    mark_glow(g, from, NIGHT_MARK);
}

/// A sodium lamp post on the lot (skipped near the edge), lit after dark.
pub(super) fn yard_lamp(g: &mut Geometry, c: &Ctx, p: Vec2, h: f32) {
    if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < 0.6 {
        return;
    }
    let f = &c.frame;
    let w = f.to_world(p.x, p.y);
    g.part(Matte).cylinder(w, 0.1, 0.07, 0.0, h, 6, rgba(CHARCOAL));
    f.bx(g, Matte, p.x, h + 0.06, p.y - 0.3, Vec3::new(0.3, 0.14, 0.8), CHARCOAL);
    let from = g.get(Glow).colors.len();
    f.bx(g, Glow, p.x, h - 0.14, p.y - 0.4, Vec3::new(0.26, 0.22, 0.56), SODIUM);
    // The pool of orange light it throws on the ground.
    let pool_c = Vec2::new(p.x, p.y - 0.4);
    let r = (h * 0.45).min(distance_to_boundary(pool_c, &c.lot_poly) - 0.2);
    if r > 1.0 {
        ground(g, f, Glow, &ngon(pool_c.x, pool_c.y, r, 12, 0.0), 0.065, mul(SODIUM, 0.11));
    }
    mark_glow(g, from, NIGHT_MARK);
}

/// A timber water tank on a steel stand at lot-local `p` on a roof at
/// `y`: four legs braced (detail), a platform, the barrel with its hoops
/// (detail) and a conical cap.
pub(super) fn water_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, y: f32, r: f32) {
    let f = &c.frame;
    let legs = rng.random_range(2.4..3.6);
    let steel = mul(STEELS[0], 1.4);
    let k = r * 0.72;
    let corners = [(-k, -k), (k, -k), (k, k), (-k, k)];
    for (du, dv) in corners {
        f.bx(g, Matte, p.x + du, y + legs * 0.5, p.y + dv, Vec3::new(0.16, legs, 0.16), steel);
    }
    g.lod(Lod::Near, |g| {
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            g.part(Matte).beam(f.at(p.x + a.0, y + 0.2, p.y + a.1), f.at(p.x + b.0, y + legs - 0.3, p.y + b.1), 0.06, rgba(steel));
            g.part(Matte).beam(f.at(p.x + b.0, y + 0.2, p.y + b.1), f.at(p.x + a.0, y + legs - 0.3, p.y + a.1), 0.06, rgba(steel));
        }
    });
    let w = f.to_world(p.x, p.y);
    let base = y + legs;
    let th = r * rng.random_range(1.4..1.8);
    g.part(Matte).cylinder(w, r + 0.3, r + 0.3, base - 0.16, base, 12, rgba(steel));
    let wood = mul(TANK_WOOD, rng.random_range(0.85..1.1) * (1.0 - 0.2 * c.wear));
    g.part(Wood).cylinder_capped(w, r, r * 0.96, base, base + th, 14, false, false, rgba(wood));
    g.part(Metal).cylinder(w, r + 0.14, 0.1, base + th, base + th + r * 0.6, 14, rgba(mul(SLATE, 0.8)));
    g.lod(Lod::Near, |g| {
        for j in 1..4 {
            let hy = base + th * j as f32 / 4.0;
            g.part(Matte).cylinder_capped(w, r + 0.03, r + 0.03, hy - 0.05, hy + 0.05, 14, false, false, rgba(CHARCOAL));
        }
        g.part(Matte).cylinder(w, 0.05, 0.05, base + th + r * 0.6, base + th + r * 0.6 + 0.6, 4, rgba(CHARCOAL));
    });
}

/// A tall works chimney of brick at lot-local `p`: square and tapering, a
/// band of blue brick, a corbelled cap black with soot and a red light on
/// a tall one.
pub(super) fn works_stack(g: &mut Geometry, c: &Ctx, p: Vec2, y0: f32, h: f32, base: f32, pt: &Paint) {
    let f = &c.frame;
    let top = base * 0.62;
    let at = |k: f32| base + (top - base) * k;
    let shaft = y0 + h * 0.9;
    loft_capped(g, f, Brick, &rect(p.x, p.y, base, base), &rect(p.x, p.y, top, top), y0, shaft, false, false, pt.brick);
    let cap = top * 1.22;
    extrude(g, f, Brick, &rect(p.x, p.y, cap, cap), shaft, y0 + h, mix(pt.brick, SOOT, 0.7));
    ground(g, f, Matte, &rect(p.x, p.y, top * 0.75, top * 0.75), y0 + h + 0.02, SOOT);
    g.lod(Lod::Mid, |g| {
        for kf in [0.3f32, 0.62] {
            let r = at(kf) + 0.06;
            let y = y0 + (shaft - y0) * kf;
            extrude(g, f, Brick, &rect(p.x, p.y, r, r), y, y + 0.6, pt.dark);
        }
    });
    if y0 + h > 22.0 {
        aviation_light_local(g, f, c.palette, p.x, y0 + h + 0.4, p.y, 0.35);
    }
}

/// A faded painted advert on a blank wall between `y0` and `y1`: a cream
/// ground, a dark band and blocky letters, worn by the weather.
pub(super) fn ghost_sign(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y0: f32, y1: f32, w: f32, pt: &Paint) {
    let f = &c.frame;
    let h = y1 - y0;
    if h < 1.5 || w < 3.0 {
        return;
    }
    let ground_col = mix(pick(rng, &GHOST), pt.brick, 0.35 + 0.3 * c.wear);
    face.decal(g, f, Matte, t, (y0 + y1) * 0.5, LINTEL, w, h, ground_col);
    let ink = mix(pick(rng, &[[0.16, 0.12, 0.10], [0.42, 0.10, 0.08], [0.14, 0.20, 0.26]]), ground_col, 0.25);
    face.decal(g, f, Matte, t, y0 + h * 0.18, GHOST_INK, w * 0.92, h * 0.12, ink);
    // [r18-detail] Two lines of painted words in the logo font (they were
    // blocks), faded: strokes gone where the paint has flaked.
    const BIG: [&str; 12] = ["COCOA", "SOAP", "TOBACCO", "FURNITURE", "COAL & COKE", "TEA", "BOOTS", "ALES", "BISCUITS", "MOTOR OIL", "PIANOS", "LAUNDRY"];
    const SMALL: [&str; 8] = ["SINCE 1921", "BEST IN TOWN", "ASK FOR IT", "FINEST QUALITY", "BY APPOINTMENT", "DRINK IT", "SOLD HERE", "EST. 1909"];
    let big = BIG[rng.random_range(0..BIG.len())];
    let small = SMALL[rng.random_range(0..SMALL.len())];
    let fade = 0.12 + 0.25 * c.wear;
    super::eatout::face_words(g, c, face, t, y0 + h * 0.66, GHOST_INK + 0.0025, w * 0.84, h * 0.24, big, Matte, ink, 0.16, fade);
    super::eatout::face_words(g, c, face, t, y0 + h * 0.4, GHOST_INK + 0.0025, w * 0.6, h * 0.13, small, Matte, ink, 0.14, fade);
}

/// Shops along a ground floor `fh` high: per shop a wide steel shop
/// window and a door, under one painted fascia board with each shop's
/// name in lit letters.
fn shop_row(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, fh: f32, pt: &Paint) {
    let f = &c.frame;
    let usable = face.len - 1.0;
    let n = (usable / 5.0).floor().max(1.0) as i32;
    let step = usable / n as f32;
    let board = pick(rng, &[[0.10, 0.18, 0.13], [0.28, 0.08, 0.06], [0.08, 0.08, 0.10], [0.20, 0.16, 0.10]]);
    face.decal(g, f, Wood, 0.0, fh * 0.9, BAND, usable, 0.55, board);
    let from = g.get(Glow).colors.len();
    for k in 0..n {
        let t = -usable * 0.5 + (k as f32 + 0.5) * step;
        let shop = Paint { door: pick(rng, &DOORS), ..*pt };
        steel_window_deep(g, c, face, t - step * 0.12, fh * 0.4, step * 0.55, fh * 0.45, 4, 2, light(c, rng), &shop);
        door(g, c, face, t + step * 0.32, 0.9, 2.2, &shop, light(c, rng));
        let col = mul(pick(rng, &c.palette.sign_colors), 0.8);
        // [r18-detail] Each shop's name in lit letters (they were blocks).
        // [r22-signs] From the sign plan: a business in the building in its
        // own lettering, TO LET, an old name painted out, or a bare board
        // (trade words on the rest said there were shops where none were).
        let salt = nd_sim::hash::mix(c.seed, k as u64 ^ 0xB51C);
        match c.signs.take() {
            Board::Name(mark, name) => {
                let out = f.dir3(face.out).normalize_or_zero();
                let read = (-out).cross(Vec3::Y).normalize_or_zero();
                let paint = crate::logo::Paint::lit(mark, 1.6);
                crate::logo::sign_line(g.part(Glow), f.at2(face.at(t, BAND + 0.004), fh * 0.9), read, out, step * 0.8, 0.4, Some(mark), &name.to_uppercase(), &paint, crate::logo::Ink::Brand);
            }
            Board::ToLet => {
                let word = if salt % 3 == 0 { "FOR LEASE" } else { "TO LET" };
                super::eatout::face_words(g, c, face, t, fh * 0.9, BAND + 0.004, step * 0.6, 0.3, word, Matte, mul(board, 0.25), 0.13, 0.0);
            }
            Board::Ghost | Board::Ad => {
                let word = sign_word(c, salt, step * 0.6 / 0.4);
                super::eatout::face_words(g, c, face, t, fh * 0.9, BAND + 0.004, step * 0.7, 0.3, word, Matte, mix(board, [0.5, 0.48, 0.42], 0.35), 0.13, 0.25);
            }
            Board::Nothing => {}
        }
        let _ = col;
    }
    mark_glow(g, from, NEON_MARK);
}

/// A plain door `w` wide in a face at `t`, with a fanlight over it and a
/// stone step (detail).
fn door(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32, pt: &Paint, fan: Pane) {
    let f = &c.frame;
    face.decal(g, f, Matte, t, h * 0.5 + 0.1, FRAME, w + 0.2, h + 0.1, mul(pt.steel, 1.2));
    face.decal(g, f, Wood, t, h * 0.5 + 0.1, PANE, w, h, pt.door);
    face.glaze(g, c, t, h + 0.45, PANE, w, 0.5, fan);
    g.lod(Lod::Mid, |g| face.bx(g, f, Stone, t, 0.08, 0.2, Vec3::new(w + 0.5, 0.16, 0.4), pt.trim));
}

/// Something low that fits any scrap of a lot: a one-storey brick shed
/// with a slate roof and a steel window.
fn small_shed(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, pt: &Paint) {
    let r = R::of(&c.poly);
    let Some(r) = fit(c, r.inset(0.2), 2.0) else { return };
    let h = c.fh().min(3.4);
    block(g, c, Brick, &r, 0.0, h, pt.brick);
    pitched(g, c, &r, h, (r.d().min(r.w()) * 0.25).min(1.6), r.w() >= r.d(), 0.0, pt.roof, pt.brick);
    let front = r.front();
    if front.len > 1.6 {
        steel_window_deep(g, c, &front, 0.0, h * 0.55, (front.len * 0.5).min(2.0), h * 0.4, 2, 3, light(c, rng), pt);
    }
}

// ── worker rows ──────────────────────────────────────────────────────────────

/// [r41-districts] Salt of the third pass's own looks for the brick kinds
/// (row and house looks, roofs, dormers, paint): hashed from the seed, so
/// the main stream and everything it placed stay as they were.
const LOOK_SALT: u64 = 0xB41C_3A55;
/// [r41-districts] Paint over brick: cream, white, sage, ochre, a pale
/// blue and a dirty gray (a terrace's painted fronts).
const PAINTED: [[f32; 3]; 6] = [[0.76, 0.72, 0.60], [0.80, 0.80, 0.76], [0.52, 0.58, 0.48], [0.70, 0.58, 0.36], [0.58, 0.64, 0.68], [0.46, 0.46, 0.44]];
/// [r41-districts] Yellow London stock brick.
const STOCK: [f32; 3] = [0.60, 0.50, 0.34];
/// [r41-districts] Coverings a house in a row is re-roofed in: new dark
/// slate, red concrete tiles, brown tiles, weathered gray slate.
const REROOF: [[f32; 3]; 4] = [[0.10, 0.11, 0.13], [0.42, 0.22, 0.16], [0.32, 0.24, 0.20], [0.26, 0.27, 0.29]];
/// [r41-districts] White uPVC: a replacement window's frame.
const UPVC: [f32; 3] = [0.84, 0.84, 0.81];
/// [r41-districts] Moss and soot that gather at a slope's eaves.
const MOSS: [f32; 3] = [0.20, 0.23, 0.14];

/// [r41-districts] A building's look hash, `salt`ed: one value per row,
/// house or block, from the seed (no draw from its stream).
pub(super) fn look(c: &Ctx, salt: u64) -> u64 {
    nd_sim::hash::mix(c.seed ^ LOOK_SALT, salt)
}

/// [r41-districts] Bits `s..s+16` of a hash as a number in 0..1.
pub(super) fn bits01(h: u64, s: u32) -> f32 {
    ((h >> s) & 0xFFFF) as f32 / 65_536.0
}

/// [r41-districts] A house's wall finish in a brick row or block: its own
/// shade of the building's brick, a yellow stock brick, or (on a share
/// `painted` of them) brick painted over and faded. From the look hash `h`.
pub(super) fn wall_finish(c: &Ctx, h: u64, brick: [f32; 3], painted: f32) -> [f32; 3] {
    let u = bits01(h, 0);
    if u < painted {
        let p = PAINTED[(h >> 16) as usize % PAINTED.len()];
        mul(mix(p, [0.5, 0.48, 0.44], 0.25 * c.wear), 1.0 - 0.15 * c.wear)
    } else if u < painted + 0.14 {
        mul(STOCK, 1.0 - 0.3 * c.wear)
    } else {
        mul(brick, 0.86 + 0.26 * bits01(h, 24))
    }
}

/// [r41-districts] [`wall_finish`] with the surface to draw it in: paint
/// over brick is smooth (Plaster), not brick.
pub(super) fn wall_finish_s(c: &Ctx, h: u64, brick: [f32; 3], painted: f32) -> (crate::surface::Surface, [f32; 3]) {
    (if bits01(h, 0) < painted { Plaster } else { Brick }, wall_finish(c, h, brick, painted))
}

/// [r41-districts] Where the paint has come off a painted brick front:
/// two or three ragged patches of the brick under it (`brick`), low down
/// (from `y0`) and up under the eaves (`top`), from the look hash `h`. Mid detail.
pub(super) fn peeled(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, top: f32, h: u64, brick: [f32; 3]) {
    let f = &c.frame;
    let n = 2 + (h >> 36) as u32 % 2;
    g.lod(Lod::Mid, |g| {
        for k in 0..n {
            let hk = nd_sim::hash::mix(h, 0x9EE1 + k as u64);
            let w = 0.5 + 1.1 * bits01(hk, 0);
            let ph = 0.4 + 0.9 * bits01(hk, 16);
            let t = (bits01(hk, 32) - 0.5) * (face.len - w - 0.4).max(0.0);
            let y = if k == 0 { y0 + 0.5 + ph * 0.5 } else { y0 + 0.6 + (top - y0 - 0.6 - ph * 0.5) * (0.5 + 0.5 * bits01(hk, 48)) };
            face.decal(g, f, Brick, t, y, COAT + 0.001, w, ph, mul(brick, 0.9));
        }
    });
}

/// [r41-districts] Paint over a brick front: a smooth coat (Matte: no
/// brick texture, and not a wall of its own to the footing) the face's
/// width from `y0` to `top` in `paint`, over the brick `brick` that shows
/// through where it has peeled ([`peeled`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_coat(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, top: f32, h: u64, paint: [f32; 3], brick: [f32; 3]) {
    face.decal(g, &c.frame, Matte, 0.0, (y0 + top) * 0.5, COAT, face.len, top - y0, paint);
    peeled(g, c, face, y0, top, h, brick);
}

/// [r41-districts] A building's finish when a share `painted` of its kind
/// is painted over: (the surface for the boxes in the walls' finish (Matte
/// paint or Brick), the walls' color for those boxes, the bare brick under
/// the paint, the paint if painted). The walls themselves stay brick and
/// take a [`paint_coat`] on each face.
pub(super) fn painted_finish(c: &Ctx, h: u64, brick: [f32; 3], painted: f32) -> (crate::surface::Surface, [f32; 3], [f32; 3], Option<[f32; 3]>) {
    let (ws, tone) = wall_finish_s(c, h, brick, painted);
    if ws == Plaster {
        let bare = mul(brick, 0.86 + 0.26 * bits01(h, 24));
        (Matte, tone, bare, Some(tone))
    } else {
        (Brick, tone, tone, None)
    }
}

/// [r41-districts] Flat roof coverings seen from a few blocks off: old
/// black felt, silver-coated felt, a white membrane, gravel ballast, a
/// sedum roof. Each block its own, from the look hash `h`.
pub(super) fn flat_cover(c: &Ctx, h: u64) -> (crate::surface::Surface, [f32; 3]) {
    let u = bits01(h, 0);
    if u < 0.3 {
        (RoofFelt, mul(ROOFING, 1.0 + 0.3 * c.wear))
    } else if u < 0.55 {
        (RoofFelt, mul([0.58, 0.59, 0.58], 1.0 - 0.25 * c.wear))
    } else if u < 0.7 {
        (RoofFelt, mul([0.76, 0.76, 0.73], 1.0 - 0.3 * c.wear))
    } else if u < 0.9 {
        (Gravel, mul([0.52, 0.49, 0.44], 1.0 - 0.2 * c.wear))
    } else {
        (Lawn, mul([0.28, 0.34, 0.18], 1.0 - 0.2 * c.wear))
    }
}

/// [r41-districts] Patched strips on a flat roof inside `r` at `y` (the
/// covering's height): two or three rolls of new felt laid over the old,
/// darker or lighter, from the look hash `h`. Mid detail.
pub(super) fn roof_repairs(g: &mut Geometry, c: &Ctx, r: &R, y: f32, h: u64, cover: [f32; 3]) {
    let f = &c.frame;
    if r.w() < 3.0 || r.d() < 3.0 {
        return;
    }
    let n = 2 + (h >> 40) as u32 % 2;
    g.lod(Lod::Mid, |g| {
        for k in 0..n {
            let hk = nd_sim::hash::mix(h, 0x2EF0 + k as u64);
            let along_u = hk % 2 == 0;
            let (len, wid) = if along_u { (r.w() * (0.3 + 0.5 * bits01(hk, 8)), 1.0) } else { (r.d() * (0.3 + 0.5 * bits01(hk, 8)), 1.0) };
            let (pw, pd) = if along_u { (len, wid) } else { (wid, len) };
            let cu = r.u0 + pw * 0.5 + (r.w() - pw) * bits01(hk, 24);
            let cv = r.v0 + pd * 0.5 + (r.d() - pd) * bits01(hk, 40);
            let tone = if bits01(hk, 56) < 0.5 { mul(ROOFING, 1.2) } else { mul(cover, 1.15) };
            ground(g, f, RoofFelt, &R::new(cu - pw * 0.5, cu + pw * 0.5, cv - pd * 0.5, cv + pd * 0.5).poly(), y + 0.018 + 0.004 * k as f32, tone);
        }
    });
}

/// [r41-districts] Re-roofed and mossy slopes over a row of houses: over
/// house `u0..u1` of the gable roof `host` (on `span`), a share of the
/// slopes in another covering, every slope a shade darker and greener at
/// its eaves. The roofs of a terrace read house by house from a few blocks
/// off.
#[allow(clippy::too_many_arguments)]
fn row_roofs(g: &mut Geometry, c: &Ctx, host: &HostRoof, span: &RoofSpan, eave: f32, u0: f32, u1: f32, roof: [f32; 3], h: u64) {
    let (a0, a1) = (u0 - span.cen.x + 0.06, u1 - span.cen.x - 0.06);
    for (k, side) in [(0u32, -1.0f32), (20, 1.0)] {
        let u = bits01(h, k);
        let col = if u < 0.42 { REROOF[(h >> (k + 16)) as usize % REROOF.len()] } else { mul(roof, 0.9 + 0.25 * bits01(h, k + 8)) };
        let low = mix(col, MOSS, 0.25 + 0.35 * c.wear);
        let s = if col[0] > col[2] * 1.35 { ClayTile } else { Shingles };
        slope_patch(g, c, host, span, side, a0, a1, 0.14, span.s + eave - 0.04, 0.025, s, col, low);
    }
}

/// [r41-districts] A door's surround on a terrace: a stone hood on two
/// console brackets (`kind` 1) or painted pilasters under an entablature
/// (2); 0 is the plain soldier-course opening. Mid detail.
#[allow(clippy::too_many_arguments)]
fn door_surround(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32, kind: u64, col: [f32; 3]) {
    let f = &c.frame;
    if c.reach_out(face) < 0.3 {
        return;
    }
    let top = h + 0.72;
    g.lod(Lod::Mid, |g| match kind {
        1 => {
            face.bx(g, f, Stone, t, top + 0.11, 0.15, Vec3::new(w + 0.66, 0.2, 0.32), col);
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Stone, t + s * (w * 0.5 + 0.2), top - 0.17, 0.09, Vec3::new(0.14, 0.36, 0.2), mul(col, 0.92));
            }
        }
        2 => {
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, Stone, t + s * (w * 0.5 + 0.23), top * 0.5, 0.065, Vec3::new(0.24, top, 0.11), col);
            }
            face.bx(g, f, Stone, t, top + 0.17, 0.07, Vec3::new(w + 0.86, 0.34, 0.16), col);
        }
        _ => {}
    });
}

/// A terrace of red-brick worker houses along the street: one house every
/// five metres or so, each its own shade of brick, a door with a fanlight
/// and a step, steel sash windows, a slate roof over the row with a
/// chimney stack on every party wall, and back yards behind walls with an
/// outhouse and a washing line. Sodium lamps on a few fronts.
/// [r41-districts] Each row its own: the width of its houses, box bays
/// (one or two storeys) or none, its door surrounds, how many fronts are
/// painted or in yellow stock brick, how many windows were replaced in
/// white uPVC, loft conversions (box dormers) on the back slope, houses
/// re-roofed in other slates or tiles, chimneys of their own heights.
pub fn brick_row(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pt = paint(c, rng);
    let fh = c.fh().min(3.4);
    let floors = (c.floors as i32).clamp(2, 4);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    let depth = if area.d() < 11.0 { area.d() } else { (area.d() * 0.5).clamp(8.0, 11.0) };
    let Some(row) = fit(c, R::new(area.u0, area.u1, area.v0, area.v0 + depth), 4.0) else {
        small_shed(g, c, rng, &pt);
        return;
    };
    let rh = look(c, 1);
    let house_w = 4.7 + 1.5 * bits01(rh, 0);
    let n = ((row.w() / house_w).round() as i32).max(1);
    let hw = row.w() / n as f32;
    let rise = (row.d() * 0.32).clamp(1.2, 3.0);
    let ridge = h + rise;
    let bay_floors = [0, 1, 2, 0][(rh >> 16) as usize % 4].min(floors - 1);
    let surround = (rh >> 20) % 3;
    let painted = 0.12 + 0.3 * bits01(rh, 24);
    let repaired = 0.08 + 0.42 * bits01(rh, 40);
    let lofts = 0.15 + 0.45 * bits01(rh, 48);
    let room_out = c.reach_out(&row.front());
    let mut pass = nd_sim::rng_for(c.seed, LOOK_SALT);
    let mut houses: Vec<(R, u64, [f32; 3], crate::surface::Surface)> = Vec::new();
    for i in 0..n {
        let hr = R::new(row.u0 + i as f32 * hw, row.u0 + (i + 1) as f32 * hw, row.v0, row.v1);
        let hh = look(c, 100 + i as u64);
        let _ = rng.random_range(0.9..1.08f32);
        // A painted front is a smooth coat of paint over the brick (the
        // sides and back stay brick), the brick showing where it has come
        // off; its bay is painted too.
        let (ws, tone) = wall_finish_s(c, hh, pt.brick, painted);
        let hp = Paint { brick: tone, ..pt };
        houses.push((hr, hh, tone, ws));
        let bare = if ws == Plaster { mul(pt.brick, 0.86 + 0.26 * bits01(hh, 24)) } else { tone };
        block(g, c, Brick, &hr, 0.0, h, bare);
        let front = hr.front();
        if ws == Plaster {
            paint_coat(g, c, &front, 0.0, h, hh, tone, bare);
        }
        // The door to one side, the windows beside it and over it.
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let dt = side * hw * 0.27;
        door(g, c, &front, dt, 0.95, 2.2, &Paint { door: pick(rng, &DOORS), ..hp }, light(c, rng));
        let trim = if surround == 2 && bits01(hh, 32) < 0.6 { mix(UPVC, pt.trim, 0.3) } else { pt.trim };
        door_surround(g, c, &front, dt, 0.95, 2.2, surround, trim);
        let ww = (hw * 0.32).clamp(0.8, 1.4);
        // A white uPVC replacement for some of the steel sashes.
        let win = |k: u64| {
            let wh = nd_sim::hash::mix(hh, k);
            if bits01(wh, 0) < repaired { (Paint { steel: UPVC, ..hp }, 1, 2) } else { (hp, 2, 2) }
        };
        // The bay: a box out of the front on the window's side, its own
        // windows, a stone cornice and a lead top.
        let bw = (ww + 0.8).min(hw * 0.5 - 0.15).min(hw * 0.46 - 0.5);
        // (Its edge stays 0.25 m inside the party wall: two bays side by
        // side across it never touch.)
        let bay = bay_floors > 0 && room_out > 1.0 && bw > 1.4;
        let bt = -dt;
        if bay {
            let bu = front.at(bt, 0.0).x;
            let br = R::new(bu - bw * 0.5, bu + bw * 0.5, row.v0 - 0.75, row.v0 + 0.02);
            let bh = bay_floors as f32 * fh - 0.08;
            block(g, c, ws, &br, 0.0, bh, tone);
            g.lod(Lod::Mid, |g| block(g, c, Stone, &R::new(br.u0 - 0.08, br.u1 + 0.08, br.v0 - 0.08, br.v1), bh, bh + 0.18, pt.trim));
            block(g, c, Metal, &R::new(br.u0 - 0.03, br.u1 + 0.03, br.v0 - 0.03, br.v1), bh + 0.17, bh + 0.27, mul(SLATE, 1.6));
            for k in 0..bay_floors {
                let y = k as f32 * fh + fh * 0.52;
                let (wp, nu, nv) = win(10 + k as u64);
                steel_window_under(g, c, &br.front(), 0.0, y, bw - 0.5, fh * 0.5, nu, nv, light(c, &mut pass), &wp, bh);
                for sf in [br.left(), br.right()] {
                    steel_window_under(g, c, &sf, 0.0, y, 0.34, fh * 0.5, 1, 2, light(c, &mut pass), &wp, bh);
                }
            }
        } else {
            let (wp, nu, nv) = win(0);
            steel_window_under(g, c, &front, -dt, fh * 0.52, ww, fh * 0.5, nu, nv, light(c, rng), &wp, h - 0.3);
        }
        if bay {
            let _ = light(c, rng);
        }
        for k in 1..floors {
            let y = k as f32 * fh + fh * 0.52;
            let pairs: &[f32] = if hw > 6.2 { &[-0.25, 0.25] } else { &[0.0] };
            for (j, &tt) in pairs.iter().enumerate() {
                let pane = light(c, rng);
                if bay && k < bay_floors {
                    continue;
                }
                let (wp, nu, nv) = win(20 + (k as u64) * 4 + j as u64);
                steel_window_under(g, c, &front, tt * hw, y, ww, fh * 0.5, nu, nv, pane, &wp, h - 0.3);
            }
        }
        let back = hr.back();
        for k in 0..floors {
            let (wp, nu, nv) = win(60 + k as u64);
            steel_window_under(g, c, &back, side * hw * 0.2, k as f32 * fh + fh * 0.52, ww, fh * 0.45, nu, nv, light(c, rng), &wp, h - 0.3);
        }
        if i > 0 {
            // Each stack its own height and width (rebuilt, cut down).
            let sh = look(c, 300 + i as u64);
            chimney_stack(g, c, Vec2::new(hr.u0, row.c().y), ridge - 0.6, ridge + 0.55 + 1.4 * bits01(sh, 0), ridge, 0.8 + 0.45 * bits01(sh, 16), &pt);
        }
        if i == n / 2 || coin(rng, 0.3) {
            wall_lamp(g, c, &front, -dt * 0.2, 2.9);
        }
        grime(g, c, rng, &front, 0.0, h, 1.0 + 2.0 * c.wear);
        // [r41-districts] A band of brick a shade darker at each floor
        // (mid): the terrace's horizontal lines.
        g.lod(Lod::Mid, |g| {
            for k in 1..floors {
                front.bx(g, f, ws, 0.0, k as f32 * fh - 0.06, 0.03, Vec3::new(hw - 0.02, 0.16, 0.06), mul(tone, if ws == Plaster { 0.88 } else { 0.72 }));
            }
        });
        // [r41-districts] The back outrigger: a narrow wing a floor lower
        // than the house, gabled to the yard, on the half away from the
        // back window, with its own window each floor (a Victorian
        // terrace's scullery and back bedroom).
        let back_room = area.v1 - row.v1;
        if back_room > 6.0 && hw > 4.0 {
            let od = (back_room * 0.38).min(3.4);
            let ow = (hw * 0.42).min(2.6);
            let win_u = back.at(side * hw * 0.2, 0.0).x;
            let at_u1 = win_u < hr.c().x;
            let or = if at_u1 { R::new(hr.u1 - ow, hr.u1 - 0.02, row.v1, row.v1 + od) } else { R::new(hr.u0 + 0.02, hr.u0 + ow, row.v1, row.v1 + od) };
            if poly_inside(c, &or.poly()) {
                let oh = ((floors - 1).max(1)) as f32 * fh;
                block(g, c, Brick, &or, 0.0, oh, mul(bare, 0.96));
                pitched(g, c, &or, oh, (ow * 0.4).min(1.0), false, 0.15, pt.roof, mul(tone, 0.96));
                let yard = if at_u1 { or.left() } else { or.right() };
                for k in 0..(oh / fh).round() as i32 {
                    steel_window_under(g, c, &yard, 0.0, k as f32 * fh + fh * 0.52, 0.8, fh * 0.42, 1, 2, light(c, rng), &hp, oh - 0.3);
                }
            }
        }
    }
    cornice(g, c, &row.poly(), 0.3, 0.6, 0.05, Brick, pt.dark);
    let host = pitched(g, c, &row, h, rise, true, 0.3, pt.roof, pt.brick);
    if let Some(host) = &host {
        let span = RoofSpan::of(&row, true);
        for (i, (hr, hh, tone, ws)) in houses.iter().enumerate() {
            row_roofs(g, c, host, &span, 0.3, hr.u0, hr.u1, pt.roof, nd_sim::hash::mix(*hh, 7));
            // A loft conversion: a box dormer the house's width on the back
            // slope, clad in slates, render or the house's brick, a wide
            // window to the yard.
            if bits01(*hh, 48) < lofts && hw > 3.6 && rise > 1.6 {
                let (u0, u1) = (hr.u0 + if i > 0 { 0.75 } else { 0.35 }, hr.u1 - if i + 1 < n as usize { 0.75 } else { 0.35 });
                let (v0, v1) = (row.c().y + 0.3, row.v1 - 0.55);
                let top = ridge - 0.18;
                let foot = host.cover_at(Vec2::new((u0 + u1) * 0.5, v1)).unwrap_or(h);
                if u1 - u0 > 2.0 && v1 - v0 > 1.0 && top - foot > 1.3 {
                    let dr = R::new(u0, u1, v0, v1);
                    let (ds, dc) = match (hh >> 52) % 3 {
                        0 => (Shingles, mul(pt.roof, 1.1)),
                        1 => (Plaster, mul([0.80, 0.79, 0.74], 1.0 - 0.2 * c.wear)),
                        _ => (*ws, *tone),
                    };
                    block(g, c, ds, &dr, foot - 0.4, top, dc);
                    block(g, c, Metal, &R::new(u0 - 0.06, u1 + 0.06, v0, v1 + 0.08), top, top + 0.1, mul(ROOFING, 1.3));
                    let ww = ((u1 - u0) * 0.55).min(2.6);
                    steel_window_under(g, c, &dr.back(), 0.0, (foot + top) * 0.5 + 0.05, ww, (top - foot) * 0.55, 1, 2, light(c, &mut pass), &Paint { steel: UPVC, ..pt }, top);
                }
            }
        }
    }
    for (face, end) in [(row.left(), -1.0f32), (row.right(), 1.0)] {
        if face.len > 3.0 {
            let sh = look(c, 290 + (end > 0.0) as u64);
            chimney_stack(g, c, Vec2::new(if end < 0.0 { row.u0 + 0.5 } else { row.u1 - 0.5 }, row.c().y), ridge - 0.8, ridge + 0.5 + 1.2 * bits01(sh, 0), ridge, 0.75 + 0.35 * bits01(sh, 16), &pt);
            downpipes(g, c, rng, &face, h);
        }
    }
    // Back yards: a wall between each, an outhouse at the end, a line.
    let back_room = area.v1 - row.v1;
    if back_room > 4.0 {
        let yd = back_room.min(9.0) - 0.4;
        let yw = 1.8;
        for i in 0..=n {
            let u = row.u0 + i as f32 * hw;
            let a = Vec2::new(u, row.v1 + 0.15);
            let b = Vec2::new(u, row.v1 + yd);
            if c.inside_local(a) && c.inside_local(b) {
                f.bx(g, Brick, u, yw * 0.5, (a.y + b.y) * 0.5, Vec3::new(0.24, yw, yd - 0.15), mul(pt.brick, 0.9));
            }
        }
        let wall_v = row.v1 + yd;
        if c.inside_local(Vec2::new(row.u0, wall_v)) && c.inside_local(Vec2::new(row.u1, wall_v)) {
            f.bx(g, Brick, row.c().x, yw * 0.5, wall_v, Vec3::new(row.w(), yw, 0.24), mul(pt.brick, 0.9));
        }
        for i in 0..n {
            let u = row.u0 + (i as f32 + 0.5) * hw;
            let p = Vec2::new(u + hw * 0.22, wall_v - 1.0);
            let shed = rect(p.x, p.y, (hw * 0.18).min(0.9), 0.7);
            if poly_inside(c, &shed) && hw > 3.0 {
                extrude(g, f, Brick, &shed, 0.0, 2.1, mul(pt.brick, 0.95));
                f.bx(g, Panel, p.x, 2.17, p.y, Vec3::new((hw * 0.36).min(1.8) + 0.2, 0.1, 1.6), pt.roof);
            }
            g.lod(Lod::Near, |g| {
                let (a, b) = (f.at(u - hw * 0.35, 1.9, row.v1 + yd * 0.45), f.at(u + hw * 0.3, 1.9, row.v1 + yd * 0.55));
                if c.spans_lot(Vec2::new(u - hw * 0.35, row.v1 + yd * 0.45), Vec2::new(u + hw * 0.3, row.v1 + yd * 0.55)) {
                    g.part(Matte).wire(a, b, 0.15, 0.02, rgba(DARK));
                    // [r13-detail] The washing is the household layer's.
                    g.washing.push(crate::surface::WashLine { a, b, sag: 0.15, window: false });
                    for _ in 1..4 {
                        let _ = pick(rng, &c.palette.tarp_colors);
                    }
                }
            });
        }
        ground(g, f, Paving, &clip_box(&c.poly, row.u0, row.u1, row.v1 + 0.05, wall_v), 0.04, mul(c.palette.paving, 0.75));
        // [r21-detail] The deep leftover past the yard walls.
        super::harbour::back_beyond(g, c, row.u0, row.u1, wall_v + 0.2, area.v1 - 0.2);
    }
}

// ── warehouse lofts ──────────────────────────────────────────────────────────

/// What a loft block carries besides its walls.
#[derive(Clone, Copy)]
struct LoftDress {
    /// Shops or a loading dock on the ground floor.
    shops: bool,
    /// The blank party wall with its ghost sign.
    ghost: bool,
    water_tower: bool,
    /// [r41-districts] The roof's crown, penthouse and plant
    /// ([`loft_roof`]); not on the loft estate, which has its own
    /// penthouse and terrace.
    roof_plant: bool,
    /// [r41-districts] The surface of the boxes in the walls' finish
    /// (piers, the raised parapet): Matte where painted over.
    wall: crate::surface::Surface,
    /// [r41-districts] The paint over the brick walls, if painted.
    coat: Option<[f32; 3]>,
}

/// A brick warehouse block on `r`, `floors` high: brick piers between
/// bays (detail), big steel windows, stacked loading doors under a hoist
/// beam in the middle bay, a fire escape, a blank side with a ghost sign,
/// and on the roof a stair bulkhead and a water tower. Returns the roof
/// height.
fn loft_block(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, r: &R, floors: i32, fh: f32, pt: &Paint, dress: LoftDress) -> f32 {
    let f = &c.frame;
    let h = floors as f32 * fh;
    let poly = r.poly();
    // [r41-districts] Each block's own flat roof (felt, silver, white,
    // gravel, sedum) with strips of repairs: from above, lofts side by
    // side no longer share one black roof.
    let ch = look(c, 0xC0E5 ^ ((r.u0 * 10.0) as i64 as u64) << 12 ^ ((r.v0 * 10.0) as i64 as u64) << 32);
    let cover = flat_cover(c, ch);
    brick_body_on(g, c, &poly, h, floors, fh, 2, 0.9, pt, Brick, cover);
    // The color of what stands in the walls' finish: the paint or the brick.
    let wc = dress.coat.unwrap_or(pt.brick);
    if let Some(p) = dress.coat {
        for face in r.faces() {
            paint_coat(g, c, &face, 0.0, h + 0.9, nd_sim::hash::mix(ch, face.len.to_bits() as u64), p, pt.brick);
        }
    }
    roof_repairs(g, c, &r.inset(0.6), h + 0.03, ch, cover.1);
    let bay = 4.2;
    let faces = r.faces();
    // The blank party wall: the left or right side, by the seed.
    let blank = if dress.ghost { Some(if coin(rng, 0.5) { 3 } else { 1 }) } else { None };
    for (i, face) in faces.iter().enumerate() {
        if face.len < 2.5 {
            continue;
        }
        let y0 = if i == 0 { fh } else { 0.0 };
        let fl = if i == 0 { floors - 1 } else { floors };
        if Some(i) == blank {
            // Windows only on the ground floor; a painted advert up high.
            window_rows(g, c, rng, face, 0.0, 1, fh, bay * 1.3, 0.5, 0.55, pt);
            if floors >= 3 {
                let y1 = h - 0.6;
                let y0 = (y1 - fh * 2.4).max(fh * 1.3);
                let w = (face.len * 0.7).min(16.0);
                ghost_sign(g, c, rng, face, 0.0, y0, y1, w, pt);
            }
        } else if i == 0 && face.len > bay * 2.2 {
            // The middle bay is the loading bay: doors stacked up to a hoist.
            let n = ((face.len - 1.2) / bay).floor().max(1.0) as i32;
            let step = (face.len - 1.2) / n as f32;
            let mid = n / 2;
            let key = face_key(c, face);
            for k in 0..fl {
                let y = y0 + k as f32 * fh + fh * 0.52;
                for b in 0..n {
                    let t = -(face.len - 1.2) * 0.5 + (b as f32 + 0.5) * step;
                    if b == mid {
                        let dw = (step * 0.5).min(2.2);
                        face.decal(g, f, Matte, t, y - fh * 0.06, FRAME, dw + 0.2, fh * 0.78, pt.steel);
                        face.decal(g, f, Wood, t, y - fh * 0.06, PANE, dw, fh * 0.72, mul(pt.door, 0.9));
                        continue;
                    }
                    let hh = hash2_salted(key, ((k as u64) << 16) | b as u64, PANE_SALT);
                    let w = (step * 0.62).min(3.4);
                    steel_window_deep(g, c, face, t, y, w, (fh * 0.6).min(3.0), 3 + (hh % 2) as u32, 3 + ((hh >> 4) % 2) as u32, light(c, rng), pt);
                }
            }
            let ht = -(face.len - 1.2) * 0.5 + (mid as f32 + 0.5) * step;
            let reach = c.reach_out(face).min(1.4) - 0.3;
            if reach > 0.5 {
                g.lod(Lod::Mid, |g| {
                    face.bx(g, f, Matte, ht, h - 0.25, reach * 0.5, Vec3::new(0.22, 0.3, reach), pt.steel);
                    face.bx(g, f, Matte, ht, h - 1.5, reach - 0.1, Vec3::new(0.04, 2.2, 0.04), DARK);
                });
            }
        } else {
            window_rows(g, c, rng, face, y0, fl, fh, bay, 0.62, 0.6, pt);
        }
        // Brick piers between the bays, the height of the wall.
        if Some(i) != blank && face.len > bay * 1.5 {
            let n = ((face.len - 1.2) / bay).floor() as i32;
            let step = (face.len - 1.2) / n.max(1) as f32;
            g.lod(Lod::Mid, |g| {
                for b in 0..=n {
                    let t = -(face.len - 1.2) * 0.5 + b as f32 * step;
                    super::hk::wall_box(g, c, dress.wall, face, t, h * 0.5 + 0.45, 0.0, Vec3::new(0.5, h - 0.9, 0.16), mul(wc, 0.93));
                }
            });
        }
        grime(g, c, rng, face, 0.0, h, 1.5 + 2.5 * c.wear);
    }
    // Ground floor: shopfronts or a loading dock with a steel canopy.
    let front = faces[0];
    if dress.shops && front.len > 6.0 {
        shop_row(g, c, rng, &front, fh, pt);
    } else if front.len > 6.0 {
        let dw = (front.len * 0.55).min(14.0);
        let room = c.reach_out(&front);
        if room > 2.4 {
            front.bx(g, f, Concrete, 0.0, 0.55, 1.0, Vec3::new(dw, 1.1, 2.0), mul(c.palette.concrete(0), 0.8));
            canopy(g, c, &front, 0.0, fh * 0.92, dw + 1.0, 2.2, pt.steel);
        }
        for k in [-1.0f32, 1.0] {
            roller_door(g, c, &front, k * dw * 0.25, (dw * 0.3).min(3.6), (fh * 0.8).min(3.2), mul(pt.steel, 1.6));
        }
    }
    if front.len > 4.0 {
        wall_lamp(g, c, &front, -front.len * 0.38, fh * 0.9);
        wall_lamp(g, c, &front, front.len * 0.38, fh * 0.9);
    }
    // A fire escape up the side that is not blank.
    let fe = if blank == Some(1) { 3 } else { 1 };
    if faces[fe].len > 7.0 && floors >= 3 && c.reach_out(&faces[fe]) > 1.6 {
        fire_escape(g, c, rng, &faces[fe], 0.0, fh, floors - 1, fh);
    }
    // The roof: a stair bulkhead, skylights, the water tower.
    let roof = offset_poly(&poly, 1.2);
    let (lo, hi) = bounds(&roof);
    if hi.x - lo.x > 5.0 && hi.y - lo.y > 5.0 {
        let bh = R::new(hi.x - 3.6, hi.x - 0.4, hi.y - 3.2, hi.y - 0.4);
        block(g, c, Brick, &bh, h, h + 2.8, mul(pt.brick, 0.9));
        pitched(g, c, &bh, h + 2.8, 0.8, true, 0.0, pt.roof, mul(pt.brick, 0.9));
        g.lod(Lod::Mid, |g| {
            let n = (((hi.x - lo.x) - 5.0) / 3.5) as i32;
            for k in 0..n.min(5) {
                let u = lo.x + 1.0 + k as f32 * 3.5;
                let sk = R::new(u, u + 2.2, lo.y + 0.8, lo.y + 2.6);
                if poly_inside_poly(&sk.poly(), &roof) {
                    pitched(g, c, &sk, h, 0.6, true, 0.0, mul(c.palette.glass_dark, 1.4), pt.steel);
                }
            }
        });
        let mut tower_u = lo.x;
        if dress.water_tower && hi.x - lo.x > 7.0 {
            let r_t = ((hi.y - lo.y) * 0.16).clamp(1.3, 2.4);
            let p = Vec2::new(lo.x + r_t + 0.6, (lo.y + hi.y) * 0.5 + 1.0);
            if c.inside_local(p) {
                water_tower(g, c, rng, p, h, r_t);
                tower_u = p.x + r_t + 1.0;
            }
        }
        if dress.roof_plant {
            loft_roof(g, c, r, h, floors, (lo, hi), tower_u, pt, (dress.wall, wc));
        }
    }
    h
}

/// [r41-districts] What a loft block's roof and skyline carry besides the
/// bulkhead, skylights and tower, each by the block's look (hashed, so the
/// main stream runs on as before): a raised parapet over the middle of the
/// front with a stone panel (the warehouse's name and date), a penthouse
/// set back behind a roof terrace (glass and dark steel, a loft
/// conversion's), and plant (condensers and vents) behind it. They read in
/// the silhouette from a few blocks off: blocks of one kind no longer
/// share one flat roof line. `roof` is the roof's bounds inside the
/// parapet, `tower_u` where the water tower leaves the roof free.
#[allow(clippy::too_many_arguments)]
fn loft_roof(g: &mut Geometry, c: &Ctx, r: &R, h: f32, floors: i32, roof: (Vec2, Vec2), tower_u: f32, pt: &Paint, (wall, wc): (crate::surface::Surface, [f32; 3])) {
    let f = &c.frame;
    let (lo, hi) = roof;
    let lh = look(c, 0x10F7 ^ ((r.u0 * 10.0) as i64 as u64) << 8);
    let front = r.front();
    // The raised parapet: about half the blocks.
    if bits01(lh, 0) < 0.5 && front.len > 9.0 {
        let cw = (front.len * (0.22 + 0.16 * bits01(lh, 8))).min(9.0);
        let ch = 1.0 + 0.8 * bits01(lh, 16);
        let y0 = h + 0.86;
        front.bx(g, f, wall, 0.0, y0 + ch * 0.5, -0.165, Vec3::new(cw, ch, 0.39), wc);
        front.bx(g, f, Stone, 0.0, y0 + ch + 0.07, -0.165, Vec3::new(cw + 0.2, 0.14, 0.52), pt.trim);
        if (lh >> 24) % 2 == 0 {
            // Stepped shoulders either side.
            for s in [-1.0f32, 1.0] {
                front.bx(g, f, wall, s * (cw * 0.5 + 0.6), y0 + ch * 0.25, -0.165, Vec3::new(1.2, ch * 0.5, 0.39), wc);
                front.bx(g, f, Stone, s * (cw * 0.5 + 0.6), y0 + ch * 0.5 + 0.07, -0.165, Vec3::new(1.3, 0.14, 0.52), pt.trim);
            }
        }
        g.lod(Lod::Mid, |g| front.decal(g, f, Stone, 0.0, y0 + ch * 0.5, 0.045, cw * 0.55, (ch * 0.5).min(0.7), mul(pt.trim, 1.08)));
    }
    let mut free = (tower_u, lo.y + 3.4, hi.x - 4.2, hi.y - 3.6);
    // The penthouse: on about two blocks in five of four floors and more.
    let pw = free.2 - free.0;
    if floors >= 4 && bits01(lh, 32) < 0.42 && pw > 5.0 && free.3 - free.1 > 3.4 {
        let pr = R::new(free.0 + 0.2, free.2 - 0.2, free.1, free.3);
        let ph = 3.0;
        let steel = mul(STEELS[0], 1.2);
        block(g, c, Glass, &pr, h, h + ph, mul(c.palette.glass_dark, 1.3));
        block(g, c, Concrete, &R::new(pr.u0 - 0.4, pr.u1 + 0.4, pr.v0 - 0.6, pr.v1 + 0.2), h + ph, h + ph + 0.22, mul(steel, 1.4));
        let fr = pr.front();
        let bays = ((fr.len / 1.6) as i32).max(2);
        let mut pass = nd_sim::rng_for(c.seed, LOOK_SALT ^ 0x7E47);
        for k in 0..bays {
            let t = -fr.len * 0.5 + (k as f32 + 0.5) * fr.len / bays as f32;
            if coin(&mut pass, c.lit_chance()) {
                fr.glaze(g, c, t, h + ph * 0.45, PANE, fr.len / bays as f32 - 0.2, ph * 0.7, Pane::Lit(mul(pick(&mut pass, &WARM), 0.8)));
            }
        }
        g.lod(Lod::Mid, |g| {
            for k in 0..=bays {
                let t = -fr.len * 0.5 + k as f32 * fr.len / bays as f32;
                fr.decal(g, f, Matte, t, h + ph * 0.5, PANE + 0.012, 0.09, ph, steel);
            }
        });
        free = (free.0, pr.v1 + 0.6, free.2, hi.y - 0.6);
    }
    // Plant: a condenser or two and vents in what is left of the roof.
    if free.2 - free.0 > 3.0 && free.3 - free.1 > 1.6 {
        let n = 1 + (lh >> 40) as usize % 2;
        for k in 0..n {
            let u = free.0 + (free.2 - free.0) * (k as f32 + 0.5) / n as f32;
            let p = Vec2::new(u, (free.1 + free.3) * 0.5);
            let w = (free.2 - free.0) / n as f32 - 0.8;
            if w > 1.6 && c.inside_local(p) {
                chiller(g, c, p, h, w.min(3.6), ((free.3 - free.1) - 0.4).min(1.6), 0.0, mul(c.palette.steel, 0.85));
            }
        }
    }
    if hi.x - lo.x > 6.0 {
        for k in 0..2 {
            let p = Vec2::new(lo.x + 0.8 + k as f32 * 1.4, hi.y - 0.8);
            vent_stack(g, f, p, h, 0.22, 1.1 + 0.9 * bits01(lh, 48 + k * 4), mul(c.palette.steel, 0.7));
        }
    }
}

/// A brick warehouse turned into lofts: four to ten storeys of steel
/// windows over a loading dock or shops, a hoist beam, a fire escape, a
/// ghost sign on its blank side and a water tower on the roof.
pub fn warehouse_loft(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let mut pt = paint(c, rng);
    // [r41-districts] Some painted over (white, cream, a works green or
    // gray), some in yellow stock brick: lofts of one kind side by side
    // read apart from a few blocks off.
    let (wall, _, bare, coat) = painted_finish(c, look(c, 2), pt.brick, 0.28);
    pt.brick = bare;
    let fh = c.fh().clamp(3.4, 4.2);
    let floors = (c.floors as i32).clamp(3, 10);
    let area = R::of(&c.poly);
    let Some(r) = fit(c, area.inset(0.3), 6.0) else {
        small_shed(g, c, rng, &pt);
        return;
    };
    let shops = c.land_use != nd_sim::LandUse::Residential && coin(rng, 0.6);
    let dress = LoftDress { shops, ghost: coin(rng, 0.7), water_tower: coin(rng, 0.85), roof_plant: true, wall, coat };
    loft_block(g, c, rng, &r, floors, fh, &pt, dress);
}

/// A converted cotton mill: a long loft block, a stair tower a storey and
/// more above it with a pyramid cap and a clock, a works chimney kept
/// beside it, and a water tower.
pub fn mill_lofts(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let mut pt = paint(c, rng);
    // [r41-districts] Its own shade of brick, or yellow stock.
    pt.brick = wall_finish(c, look(c, 6), pt.brick, 0.0);
    let fh = c.fh().clamp(3.6, 4.2);
    let floors = (c.floors as i32).clamp(4, 12);
    let area = R::of(&c.poly);
    // The tower stands at one end of the front, the block beside it.
    let tw = 6.0f32.min(area.w() * 0.25);
    let left = coin(rng, 0.5);
    let (tu0, bu0, bu1) = if left { (area.u0 + 0.4, area.u0 + 0.4 + tw, area.u1 - 0.4) } else { (area.u1 - 0.4 - tw, area.u0 + 0.4, area.u1 - 0.4 - tw) };
    let depth = (area.d() * 0.62).clamp(8.0, 26.0);
    let Some(body) = fit(c, R::new(bu0, bu1, area.v0 + 0.4, area.v0 + 0.4 + depth), 6.0) else {
        warehouse_loft(g, c, rng);
        return;
    };
    let dress = LoftDress { shops: c.land_use != nd_sim::LandUse::Residential, ghost: false, water_tower: coin(rng, 0.7), roof_plant: true, wall: Brick, coat: None };
    let h = loft_block(g, c, rng, &body, floors, fh, &pt, dress);
    // The stair tower.
    if tw >= 4.0 {
        let want = R::new(tu0, tu0 + tw, body.v0 + 1.0, body.v0 + 1.0 + tw);
        if let Some(t) = fit(c, want, 3.5) {
            let th = h + fh * 1.6;
            let tp = t.poly();
            brick_body(g, c, &tp, th, floors + 1, fh, 2, 0.0, &pt);
            cornice(g, c, &tp, th - 0.15, 0.4, 0.2, Stone, pt.trim);
            let cap = offset_poly(&tp, -0.3);
            let tip = vec![t.c(); cap.len()].into_iter().enumerate().map(|(i, p)| p + (cap[i] - p) * 0.04).collect::<Vec<_>>();
            loft(g, f, Panel, &cap, &tip, th, th + t.w() * 0.7, pt.roof);
            for face in t.faces() {
                // A tall stair window, then the clock face up top.
                if face.out.y < 0.5 {
                    steel_window_deep(g, c, &face, 0.0, th * 0.5, (face.len * 0.25).min(1.2), th * 0.55, 2, 8, light(c, rng), &pt);
                    let cy = th - 1.6;
                    face.decal(g, f, Stone, 0.0, cy, FRAME, 1.9, 1.9, pt.trim);
                    let from = g.get(Glow).colors.len();
                    face.decal(g, f, Glow, 0.0, cy, PANE, 1.5, 1.5, [1.6, 1.4, 0.95]);
                    mark_glow(g, from, NIGHT_MARK);
                    g.lod(Lod::Near, |g| {
                        face.decal(g, f, Matte, 0.0, cy + 0.3, BAR, 0.08, 0.6, DARK);
                        face.decal(g, f, Matte, 0.18, cy, BAR + 0.002, 0.42, 0.08, DARK);
                    });
                }
            }
        }
    }
    // The old works chimney behind.
    let sp = Vec2::new(if left { body.u1 - 3.0 } else { body.u0 + 3.0 }, body.v1 + 3.2);
    if c.inside_local(sp) && distance_to_boundary(sp, &c.lot_poly) > 2.4 {
        works_stack(g, c, sp, 0.0, (h * 1.25 + 8.0).clamp(24.0, 72.0), 1.6, &pt);
    }
    // A cobbled yard and lamps behind.
    let yard_poly = clip_box(&c.poly, area.u0, area.u1, body.v1 + 0.2, area.v1);
    if yard_poly.len() >= 3 {
        ground(g, f, Paving, &yard_poly, 0.04, mul(c.palette.paving, 0.7));
        let (lo, hi) = bounds(&yard_poly);
        yard_lamp(g, c, Vec2::new(lo.x + 2.0, (lo.y + hi.y) * 0.5), 5.0);
        yard_lamp(g, c, Vec2::new(hi.x - 2.0, (lo.y + hi.y) * 0.5), 5.0);
    }
}

// ── shops and halls ──────────────────────────────────────────────────────────

/// A brick workshop: a one- or two-storey shed with big doors, a painted
/// name board lit after dark, a saw-tooth or slate roof, a yard behind
/// with crates, drums and the firm's van, and a sodium lamp over the door.
pub fn brick_workshop(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let mut pt = paint(c, rng);
    // [r41-districts] Its own walls (a shade of brick or stock brick: its
    // gables are brick, so no paint) and its own roof (the slates, or
    // re-roofed in gray cement sheet, rusty tin or new tiles).
    let lh = look(c, 0x3B07);
    let (wall, tone) = (Brick, wall_finish(c, lh, pt.brick, 0.0));
    pt.brick = tone;
    pt.roof = workshop_roof(c, lh, pt.roof);
    let fh = c.fh().clamp(3.6, 4.4);
    let floors = (c.floors as i32).clamp(1, 2);
    let h = floors as f32 * fh + 0.6;
    let area = R::of(&c.poly);
    let depth = (area.d() * 0.62).clamp(6.0, 22.0);
    let Some(r) = fit(c, R::new(area.u0 + 0.3, area.u1 - 0.3, area.v0 + 0.3, area.v0 + 0.3 + depth), 4.0) else {
        small_shed(g, c, rng, &pt);
        return;
    };
    let poly = r.poly();
    brick_body(g, c, &poly, h, floors, fh, 0, 0.0, &pt);
    let front = r.front();
    // Big doors and a pedestrian door; a flat above on two storeys.
    let doors = ((front.len - 2.0) / 4.5).floor().clamp(1.0, 3.0) as i32;
    for k in 0..doors {
        let t = -front.len * 0.5 + 1.0 + (k as f32 + 0.5) * (front.len * 0.72 - 1.0) / doors as f32;
        roller_door(g, c, &front, t, (front.len * 0.72 / doors as f32 - 1.2).clamp(2.0, 3.8), (fh * 0.8).min(3.4), mul(pick(rng, &DOORS), 1.4));
    }
    door(g, c, &front, front.len * 0.36, 0.9, 2.2, &pt, light(c, rng));
    if floors > 1 {
        window_rows(g, c, rng, &front, fh, 1, fh, 3.0, 0.55, 0.55, &pt);
    }
    // The name board, lit by a lamp after dark.
    let bw = (front.len * 0.6).min(10.0);
    sign_board(g, c, rng, &front, 0.0, h - 0.55, bw, 0.7);
    wall_lamp(g, c, &front, front.len * 0.36, 2.9);
    for face in [r.left(), r.right(), r.back()] {
        if face.len > 3.0 {
            window_rows(g, c, rng, &face, 0.0, floors, fh, 3.6, 0.55, 0.5, &pt);
            grime(g, c, rng, &face, 0.0, h, 2.0 + 2.0 * c.wear);
        }
    }
    // Roof: two or three saw teeth on a wide shed, else slate.
    let rise = (r.d() * 0.22).clamp(1.0, 3.0);
    if r.w() > 9.0 && coin(rng, 0.55) {
        let tooth = (r.w() / 3.0).clamp(3.0, 7.0);
        super::brick_works::saw_teeth(g, c, rng, &r, h, tooth, &pt, 0.35);
        // (The teeth as saw_teeth draws them: the flue stands on one.)
        let tw = r.w() / ((r.w() / tooth).round().max(1.0));
        let t_rise = (tw * 0.42).clamp(1.0, 3.4);
        workshop_plant(g, c, &r, h, None, 0.0, |p| h + t_rise * ((p.x - r.u0) / tw).fract(), lh, &pt);
    } else {
        // [r41-districts] On about half, a parapet front hides the slope
        // (the eaves then stop at the wall).
        let false_front = bits01(lh, 20) < 0.5 && front.len > 6.0;
        let host = pitched(g, c, &r, h, rise, true, if false_front { 0.0 } else { 0.25 }, pt.roof, pt.brick);
        if false_front {
            false_front_parapet(g, c, &front, h, rise, lh, wall, &pt);
        }
        workshop_plant(g, c, &r, h, host.as_ref(), rise, |p| host.as_ref().and_then(|hr| hr.cover_at(p)).unwrap_or(h), lh, &pt);
    }
    // The yard behind.
    let yard_r = R::new(r.u0, r.u1, r.v1 + 0.4, area.v1 - 0.3);
    if yard_r.d() > 4.0 {
        let yp = clip_box(&c.poly, yard_r.u0, yard_r.u1, yard_r.v0, yard_r.v1);
        ground(g, f, Dirt, &yp, 0.04, mix(c.palette.dirt, SOOT, 0.3));
        let van = Vec2::new(yard_r.c().x - yard_r.w() * 0.2, yard_r.c().y);
        if vehicle_fits(c, van, 0.0, Vehicle::Van) {
            let col = pick(rng, &DOORS);
            vehicle(g, f, c.palette, rng, van, 0.04, 0.0, Vehicle::Van, col);
        }
        g.lod(Lod::Mid, |g| {
            for k in 0..4 {
                let p = Vec2::new(yard_r.u1 - 1.2 - (k % 2) as f32 * 1.3, yard_r.v0 + 1.2 + (k / 2) as f32 * 1.3);
                if c.inside_local(p) {
                    if k % 2 == 0 {
                        g.part(Rust).cylinder(f.to_world(p.x, p.y), 0.3, 0.3, 0.04, 0.95, 8, rgba(mul(c.palette.rust, 0.9)));
                    } else {
                        f.bx(g, Wood, p.x, 0.45, p.y, Vec3::new(1.0, 0.8, 1.0), mul(c.palette.wood, 0.8));
                    }
                }
            }
        });
        yard_lamp(g, c, Vec2::new(yard_r.u0 + 1.0, yard_r.c().y), 5.0);
    }
}

/// [r41-districts] A workshop's roof: its slates kept (a shade of them),
/// or re-roofed in gray cement sheet, rusty tin, red tiles or new dark
/// slate. From the look hash `h`.
fn workshop_roof(c: &Ctx, h: u64, roof: [f32; 3]) -> [f32; 3] {
    let u = bits01(h, 4);
    if u < 0.35 {
        mul(roof, 0.85 + 0.35 * bits01(h, 8))
    } else if u < 0.6 {
        mul([0.56, 0.57, 0.55], 1.0 - 0.25 * c.wear)
    } else if u < 0.8 {
        mul(mix(c.palette.rust, [0.42, 0.26, 0.18], 0.5), 1.0 - 0.1 * c.wear)
    } else {
        REROOF[(h >> 12) as usize % REROOF.len()]
    }
}

/// [r41-districts] A parapet front over a workshop's eaves: the front
/// wall carried up past the slope's foot, straight or stepped up in the
/// middle round a stone name panel, under a stone coping. It reads in the
/// skyline from a few blocks off. `rise` is the roof's, `wall` and
/// `pt.brick` the walls'.
#[allow(clippy::too_many_arguments)]
fn false_front_parapet(g: &mut Geometry, c: &Ctx, front: &Face, h: f32, rise: f32, lh: u64, wall: crate::surface::Surface, pt: &Paint) {
    let f = &c.frame;
    let ph = (rise * 0.45).clamp(0.7, 1.4);
    // 2 cm proud of the wall and past each end: no face shares a plane
    // with the walls or the gables.
    let (d, th, len) = (-0.16, 0.36, front.len + 0.04);
    front.bx(g, f, wall, 0.0, h + ph * 0.5, d, Vec3::new(len, ph, th), pt.brick);
    front.bx(g, f, Stone, 0.0, h + ph + 0.06, d, Vec3::new(len + 0.08, 0.12, th + 0.12), pt.trim);
    if (lh >> 28) % 3 != 0 {
        // The stepped middle with its panel.
        let cw = (front.len * 0.34).clamp(3.0, 7.0);
        let up = 0.7 + 0.6 * bits01(lh, 32);
        front.bx(g, f, wall, 0.0, h + ph + 0.12 + up * 0.5, d, Vec3::new(cw, up, th), pt.brick);
        front.bx(g, f, Stone, 0.0, h + ph + 0.12 + up + 0.06, d, Vec3::new(cw + 0.08, 0.12, th + 0.12), pt.trim);
        g.lod(Lod::Mid, |g| front.decal(g, f, Stone, 0.0, h + ph * 0.5 + up * 0.5, 0.025, cw * 0.6, (ph + up) * 0.45, mul(pt.trim, 1.06)));
    }
}

/// [r41-districts] What stands on a workshop's roof: a steel flue from
/// the forge or the stove, its height its own (base: it is in the
/// skyline), and two to four ventilator cowls along the ridge (mid). On
/// the gable roof `host` the cowls sit on the ridge; on a saw-tooth roof
/// (`None`) only the flue, at the back.
/// `roof_at` gives the roof's height at a lot-local point, `rise` the
/// gable's.
#[allow(clippy::too_many_arguments)]
fn workshop_plant(g: &mut Geometry, c: &Ctx, r: &R, h: f32, host: Option<&HostRoof>, rise: f32, roof_at: impl Fn(Vec2) -> f32, lh: u64, pt: &Paint) {
    let f = &c.frame;
    let steel = mul(c.palette.steel, 0.6);
    let side = if lh % 2 == 0 { 1.0 } else { -1.0 };
    let fp = Vec2::new(r.c().x + side * r.w() * (0.22 + 0.16 * bits01(lh, 36)), r.v1 - 1.2);
    let y_foot = roof_at(fp).max(h);
    let fh = 1.8 + 2.8 * bits01(lh, 40);
    if c.inside_local(fp) {
        vent_stack(g, f, fp, y_foot - 0.2, 0.2 + 0.08 * bits01(lh, 44), fh, steel);
    }
    let Some(host) = host else { return };
    let n = 2 + (lh >> 48) as i32 % 3;
    g.lod(Lod::Mid, |g| {
        for k in 0..n {
            let u = r.u0 + r.w() * (k as f32 + 0.5) / n as f32;
            let p = Vec2::new(u, r.c().y);
            if (u - fp.x).abs() < 1.2 {
                continue;
            }
            let Some(y) = host.cover_at(p) else { continue };
            // Down to the slopes either side of the ridge.
            let drop = 0.45 * rise / (r.d() * 0.5).max(0.5) + 0.05;
            f.bx(g, Metal, p.x, y + (0.6 - drop) * 0.5, p.y, Vec3::new(0.9, 0.6 + drop, 0.9), mul(pt.steel, 1.4));
            f.bx(g, Metal, p.x, y + 0.66, p.y, Vec3::new(1.2, 0.12, 1.2), mul(pt.steel, 1.1));
        }
    });
}

/// The corner pub: a chamfered corner with the door in it, a ground floor
/// of glazed tiles and big warm windows under a lettered fascia, a pub
/// sign hung on a bracket, brick upstairs with chimney stacks and a slate
/// roof, and a beer garden behind under strings of bulbs.
pub fn corner_pub(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let mut pt = paint(c, rng);
    // [r41-districts] Upstairs in its own finish: a shade of brick,
    // stock brick, or painted (cream, white, a gray or sage) as many
    // pubs are; the roof in its own slate or tile.
    let lh = look(c, 0x9B0B);
    let (wall, tone, bare, coat) = painted_finish(c, lh, pt.brick, 0.5);
    pt.brick = tone;
    pt.roof = if bits01(lh, 20) < 0.45 { REROOF[(lh >> 24) as usize % REROOF.len()] } else { mul(pt.roof, 0.85 + 0.35 * bits01(lh, 28)) };
    let fh = c.fh().clamp(3.4, 4.0);
    let floors = (c.floors as i32).clamp(2, 3);
    let h = floors as f32 * fh;
    let area = R::of(&c.poly);
    let depth = (area.d() * 0.6).clamp(7.0, 16.0);
    let wide = (area.w() - 0.6).min(18.0);
    let left = coin(rng, 0.5);
    let (u0, u1) = if left { (area.u0 + 0.3, area.u0 + 0.3 + wide) } else { (area.u1 - 0.3 - wide, area.u1 - 0.3) };
    let Some(r) = fit(c, R::new(u0, u1, area.v0 + 0.3, area.v0 + 0.3 + depth), 5.0) else {
        small_shed(g, c, rng, &pt);
        return;
    };
    // The footprint with its street corner cut off.
    let ch = (r.w().min(r.d()) * 0.22).clamp(1.2, 2.6);
    let poly = if left {
        vec![Vec2::new(r.u0 + ch, r.v0), Vec2::new(r.u1, r.v0), Vec2::new(r.u1, r.v1), Vec2::new(r.u0, r.v1), Vec2::new(r.u0, r.v0 + ch)]
    } else {
        vec![Vec2::new(r.u0, r.v0), Vec2::new(r.u1 - ch, r.v0), Vec2::new(r.u1, r.v0 + ch), Vec2::new(r.u1, r.v1), Vec2::new(r.u0, r.v1)]
    };
    let tiles = pick(rng, &[[0.10, 0.22, 0.16], [0.30, 0.07, 0.06], [0.10, 0.12, 0.18], [0.36, 0.26, 0.12]]);
    // Tiled ground floor, a fascia, brick above.
    extrude(g, f, Panel, &poly, 0.0, fh, tiles);
    extrude(g, f, Brick, &poly, fh, h, bare);
    if let Some(p) = coat {
        for face in c.faces(&poly) {
            paint_coat(g, c, &face, fh, h, nd_sim::hash::mix(lh, face.len.to_bits() as u64), p, bare);
        }
    }
    cornice(g, c, &poly, fh + 0.05, 0.7, 0.18, Panel, mul(tiles, 0.8));
    cornice(g, c, &poly, h - 0.3, 0.5, 0.25, Stone, pt.trim);
    // A hipped slate roof over it all.
    let axis = if r.w() >= r.d() { Vec2::Y } else { Vec2::X };
    ridge_roof(g, c, &poly, h, (r.w().min(r.d()) * 0.3).clamp(1.5, 3.5), axis, 0.15, 0.3, Panel, pt.roof);
    let faces = c.faces(&poly);
    let corner = faces.iter().copied().min_by(|a, b| a.len.total_cmp(&b.len)).unwrap();
    for face in &faces {
        let is_corner = face.len == corner.len && face.mid() == corner.mid();
        if is_corner {
            // The door in the cut corner, a lamp over it.
            door(g, c, face, 0.0, (face.len * 0.55).min(1.4), 2.4, &Paint { door: mul(tiles, 0.7), ..pt }, Pane::Lit(WARM[0]));
            wall_lamp(g, c, face, 0.0, 3.1);
            continue;
        }
        if face.len < 2.0 {
            continue;
        }
        let street = face.out.y < -0.5 || face.out.x.abs() > 0.5 && face.mid().y < r.c().y;
        // Big pub windows on the street sides, warm whenever they are lit.
        let n = ((face.len - 1.0) / 2.8).floor() as i32;
        if street && n >= 1 {
            let step = (face.len - 1.0) / n as f32;
            for k in 0..n {
                let t = -(face.len - 1.0) * 0.5 + (k as f32 + 0.5) * step;
                let pane = if coin(rng, (c.lit_chance() + 0.3).min(1.0)) { Pane::Lit(mul(WARM[(k as usize) % 2], 1.1)) } else { Pane::Dark };
                steel_window_deep(g, c, face, t, fh * 0.5, step * 0.7, fh * 0.55, 2, 3, pane, &Paint { steel: mul(tiles, 0.6), ..pt });
            }
            // The lettered fascia: gilt letters on the tile band. [r18-detail]
            // The pub's name (or a pub's words) in the logo font.
            let from = g.get(Glow).colors.len();
            const PUB: [&str; 6] = ["ALES & SPIRITS", "PUBLIC HOUSE", "SALOON BAR", "FREE HOUSE", "WINES & ALES", "LOUNGE BAR"];
            let name = c.own.map(|a| a.name.to_uppercase()).unwrap_or_else(|| PUB[rng.random_range(0..PUB.len())].to_string());
            super::eatout::face_words(g, c, face, 0.0, fh + 0.05, 0.22, face.len * 0.6, 0.38, &name, Glow, [1.5, 1.15, 0.45], 0.15, 0.0);
            mark_glow(g, from, NEON_MARK);
        }
        if floors > 1 && face.len > 2.6 {
            window_rows(g, c, rng, face, fh, floors - 1, fh, 2.8, 0.5, 0.55, &pt);
        }
        grime(g, c, rng, face, fh, h, 1.0 + 2.0 * c.wear);
    }
    // The pub sign on a bracket off the corner: a board between two lamps.
    let fr = r.front();
    let st = if left { -fr.len * 0.5 + ch + 0.9 } else { fr.len * 0.5 - ch - 0.9 };
    if c.reach_out(&fr) > 1.2 {
        g.lod(Lod::Mid, |g| fr.bx(g, f, Matte, st, fh + 1.6, 0.6, Vec3::new(0.08, 0.08, 1.2), CHARCOAL));
        let board = pick(rng, &[[0.30, 0.08, 0.06], [0.08, 0.18, 0.12], [0.08, 0.08, 0.10]]);
        // At right angles to the face: two faces of a thin board.
        let p = fr.at(st, 1.0);
        let yaw = fr.yaw() + std::f32::consts::FRAC_PI_2;
        f.bx_yaw(g, Wood, p.x, fh + 0.95, p.y, Vec3::new(1.0, 1.1, 0.08), board, yaw);
        let from = g.get(Glow).colors.len();
        f.bx_yaw(g, Glow, p.x, fh + 0.95, p.y, Vec3::new(0.7, 0.6, 0.1), mul(pick(rng, &WARM), 1.2), yaw);
        mark_glow(g, from, NEON_MARK);
    }
    // Chimneys on the party walls.
    let ry = h + (r.w().min(r.d()) * 0.3).clamp(1.5, 3.5);
    // (On the hipped ends, 1.6 m in from the end walls: the roof there is
    // the hip's slope, rise over the half-span.)
    let y_roof = (h + 1.6 * (ry - h) / (r.w().min(r.d()) * 0.5)).min(ry);
    for (k, u) in [r.u0 + 1.6, r.u1 - 1.6].into_iter().enumerate() {
        // [r41-districts] Each stack its own height.
        let top = ry + 0.5 + 1.4 * bits01(lh, 32 + 8 * k as u32);
        chimney_stack(g, c, Vec2::new(u, r.c().y), h - 0.5, top, y_roof, 1.2, &pt);
    }
    pub_dress(g, c, &corner, &r, h, lh, wall, &pt);
    // The beer garden behind under strings of warm bulbs, a barrel or two.
    let back = R::new(r.u0, r.u1, r.v1 + 0.4, (area.v1 - 0.3).min(r.v1 + 12.0));
    if back.d() > 4.0 {
        let gp = clip_box(&c.poly, back.u0, back.u1, back.v0, back.v1);
        ground(g, f, Paving, &gp, 0.04, mul(c.palette.paving, 0.8));
        // A low brick wall round the garden.
        for face in c.faces(&gp) {
            if face.len > 1.0 && face.out.y > -0.5 {
                face.bx(g, f, Brick, 0.0, 0.6, -0.15, Vec3::new(face.len, 1.2, 0.3), pt.brick);
            }
        }
        let n = ((back.w() - 2.0) / 3.0).floor() as i32;
        for k in 0..n.min(5) {
            let p = Vec2::new(back.u0 + 1.8 + k as f32 * 3.0, back.v0 + (back.d() * 0.5).min(4.0));
            if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.6 {
                table(g, f, p, 0.04, mul(c.palette.wood, 0.75), None);
            }
        }
        let (a, b) = (Vec2::new(back.u0 + 0.8, back.v0 + 0.6), Vec2::new(back.u1 - 0.8, back.v0 + (back.d() - 0.8).min(7.0)));
        if c.spans_lot(a, b) {
            string_lights(g, f, Vec3::new(a.x, fh * 0.8, a.y), Vec3::new(b.x, 2.6, b.y), ((back.w() / 1.2) as i32).clamp(4, 14), WARM[1]);
        }
        for k in 0..2 {
            let p = Vec2::new(r.u1 - 1.0 - k as f32 * 0.8, back.v0 + 0.6);
            if c.inside_local(p) {
                g.part(Wood).cylinder(f.to_world(p.x, p.y), 0.32, 0.36, 0.04, 0.95, 8, rgba(mul(c.palette.wood, 0.6)));
            }
        }
    }
}

/// [r41-districts] What makes a corner pub read from a few blocks off:
/// over the cut corner a raised gable of the upper wall's finish with a
/// stone coping and a name panel (the pub's crown in the skyline); and up the back wall the kitchen's
/// steel extract duct to over the eaves with a condenser at its foot
/// (mid). From the look hash `lh`.
#[allow(clippy::too_many_arguments)]
fn pub_dress(g: &mut Geometry, c: &Ctx, corner: &Face, r: &R, h: f32, lh: u64, wall: crate::surface::Surface, pt: &Paint) {
    let f = &c.frame;
    let gw = corner.len + 0.04;
    let gh = 1.4 + 1.0 * bits01(lh, 40);
    let (d, th) = (-0.2, 0.44);
    corner.bx(g, f, wall, 0.0, h + gh * 0.5, d, Vec3::new(gw, gh, th), pt.brick);
    corner.bx(g, f, Stone, 0.0, h + gh + 0.07, d, Vec3::new(gw + 0.16, 0.14, th + 0.14), pt.trim);
    // A ball finial or a little pediment on top.
    if lh % 2 == 0 {
        corner.bx(g, f, Stone, 0.0, h + gh + 0.4, d, Vec3::new(0.5, 0.52, 0.5), pt.trim);
    } else {
        corner.bx(g, f, Stone, 0.0, h + gh + 0.32, d, Vec3::new(gw * 0.6, 0.36, th), pt.trim);
    }
    g.lod(Lod::Mid, |g| corner.decal(g, f, Stone, 0.0, h + gh * 0.5, 0.025, gw * 0.62, gh * 0.5, mul(pt.trim, 1.06)));
    let back = r.back();
    if back.len > 4.0 && c.reach_out(&back) > 0.8 {
        let t = back.len * (0.25 - 0.5 * bits01(lh, 48));
        let steel = [0.62, 0.63, 0.62];
        // Clear of the eaves (0.3 out), on brackets back to the wall.
        g.lod(Lod::Mid, |g| {
            back.bx(g, f, Metal, t, (h + 1.2) * 0.5, 0.62, Vec3::new(0.5, h + 1.2, 0.5), mul(steel, 1.0 - 0.2 * c.wear));
            back.bx(g, f, Metal, t, h + 1.35, 0.62, Vec3::new(0.7, 0.2, 0.7), mul(steel, 0.8));
            for k in 1..=((h / 2.5) as i32).max(1) {
                back.bx(g, f, Matte, t, k as f32 * 2.5 - 0.6, 0.19, Vec3::new(0.08, 0.08, 0.38), CHARCOAL);
            }
            back.bx(g, f, Metal, t + 1.2, 0.5, 0.45, Vec3::new(0.9, 0.9, 0.6), [0.82, 0.82, 0.78]);
        });
    }
}

/// The union hall: a tall hall with its gable to the street on a stone
/// plinth with steps, a stone pediment line and a round window in the
/// gable, tall windows between brick pilasters, red banners hung down the
/// front, a carved name band, globe lamps at the door and a flag on the
/// roof.
pub fn union_hall(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let mut pt = paint(c, rng);
    // [r41-districts] Its own walls (a brick shade or stock brick: its
    // gables are brick, so no paint) and its own slates.
    let lh = look(c, 0x0A11);
    let (wall, tone) = (Brick, wall_finish(c, lh, pt.brick, 0.0));
    pt.brick = tone;
    pt.roof = if bits01(lh, 20) < 0.4 { REROOF[(lh >> 24) as usize % REROOF.len()] } else { mul(pt.roof, 0.85 + 0.35 * bits01(lh, 28)) };
    let fh = c.fh().clamp(3.6, 4.4);
    let floors = (c.floors as i32).clamp(2, 4);
    let h = floors as f32 * fh + 1.0;
    let area = R::of(&c.poly);
    let w = (area.w() - 1.0).clamp(4.0, 24.0);
    let d = (area.d() * 0.75).clamp(8.0, 34.0);
    let Some(r) = fit(c, R::new(area.c().x - w * 0.5, area.c().x + w * 0.5, area.v0 + 1.6, area.v0 + 1.6 + d), 5.0) else {
        small_shed(g, c, rng, &pt);
        return;
    };
    let poly = r.poly();
    brick_body(g, c, &poly, h, floors, fh, 0, 0.0, &pt);
    plinth(g, c, &poly, 2, 0.25, 0.35, Stone, pt.trim);
    cornice(g, c, &poly, h - 0.15, 0.4, 0.22, Stone, pt.trim);
    let rise = (r.w() * 0.3).clamp(1.5, 5.0);
    let host = pitched(g, c, &r, h, rise, false, 0.35, pt.roof, pt.brick);
    let front = r.front();
    hall_crown(g, c, &r, &front, h, rise, host.as_ref(), lh, wall, &pt);
    // The round window in the gable and the stone line under it.
    let gy = h + rise * 0.38;
    let gr = (rise * 0.28).min(1.1);
    if gr > 0.4 {
        face_disc(g, c, &front, 0.0, gy, gr + 0.18, FRAME, pt.trim);
        let pane = if coin(rng, c.lit_chance()) { Pane::Lit(WARM[1]) } else { Pane::Dark };
        let col = match pane {
            Pane::Lit(col) => col,
            _ => c.palette.glass_dark,
        };
        if matches!(pane, Pane::Lit(_)) {
            window_light(g, c, |g| face_disc_s(g, c, &front, 0.0, gy, gr, PANE, Glow, col));
        } else {
            face_disc_s(g, c, &front, 0.0, gy, gr, PANE, Glass, col);
        }
    }
    // Tall windows between pilasters, the door in the middle.
    let dw = (front.len * 0.2).clamp(1.6, 3.0);
    for (i, face) in r.faces().iter().enumerate() {
        if face.len < 3.0 {
            continue;
        }
        let n = ((face.len - 1.0) / 3.4).floor().max(1.0) as i32;
        let step = (face.len - 1.0) / n as f32;
        for k in 0..n {
            let t = -(face.len - 1.0) * 0.5 + (k as f32 + 0.5) * step;
            if i == 0 && t.abs() < dw * 0.5 + (step * 0.25).min(0.9) + 0.4 {
                continue;
            }
            let wh = (h - 2.4).min(fh * 1.6);
            steel_window_deep(g, c, face, t, 1.0 + wh * 0.5 + 0.4, (step * 0.5).min(1.8), wh, 2, 6, light(c, rng), &pt);
            if i == 0 && k + 1 < n {
                g.lod(Lod::Mid, |g| super::hk::wall_box(g, c, wall, face, t + step * 0.5, h * 0.5, 0.0, Vec3::new(0.6, h - 0.4, 0.2), mul(pt.brick, 0.9)));
            }
        }
        if i != 0 {
            grime(g, c, rng, face, 0.0, h, 1.5 + 2.0 * c.wear);
        }
    }
    // The doors under a stone hood, globe lamps either side.
    door(g, c, &front, 0.0, dw, 3.0, &Paint { door: DOORS[1], ..pt }, light(c, rng));
    front.bx(g, f, Stone, 0.0, 3.55, 0.4, Vec3::new(dw + 1.0, 0.25, 0.8), pt.trim);
    for s in [-1.0f32, 1.0] {
        let from = g.get(Glow).colors.len();
        front.bx(g, f, Glow, s * (dw * 0.5 + 0.8), 2.9, 0.35, Vec3::new(0.36, 0.36, 0.36), [1.7, 1.45, 0.9]);
        mark_glow(g, from, NIGHT_MARK);
    }
    // The carved name band over the door: stone, letters cut dark.
    let bw = (front.len * 0.7).min(14.0);
    front.decal(g, f, Stone, 0.0, h - 1.3, BAND, bw, 0.9, pt.trim);
    // [r18-detail] Its name cut in the stone (the letters were blocks).
    const HALL: [&str; 5] = ["UNION HALL", "WORKERS INSTITUTE", "MECHANICS HALL", "TRADES HALL", "LABOUR HALL"];
    let name = c.own.map(|a| a.name.to_uppercase()).unwrap_or_else(|| HALL[(nd_sim::hash::mix(c.seed, 0x4A11) % HALL.len() as u64) as usize].to_string());
    super::eatout::face_words(g, c, &front, 0.0, h - 1.3, BAND + 0.002, bw * 0.9, 0.5, &name, Matte, mul(pt.trim, 0.35), 0.16, 0.0);
    // Red banners down the front between the windows.
    let banner = pick(rng, &[[0.62, 0.06, 0.05], [0.55, 0.10, 0.06], [0.10, 0.18, 0.42]]);
    let n = ((front.len - 1.0) / 3.4).floor().max(1.0) as i32;
    if n >= 3 {
        let step = (front.len - 1.0) / n as f32;
        for s in [-1.0f32, 1.0] {
            let t = s * step;
            front.decal(g, f, Tarp, t, h - 3.4, 0.09, 0.9, (h - 5.0).max(2.0).min(5.0), banner);
            g.lod(Lod::Mid, |g| front.bx(g, f, Matte, t, h - 1.95, 0.12, Vec3::new(1.2, 0.06, 0.12), CHARCOAL));
        }
    }
    // A flag on the ridge.
    let fp = Vec2::new(r.c().x, r.v0 + 1.0);
    flagpole(g, f, fp, h + rise * 0.8 + 4.0, banner, false);
    yard_lamp(g, c, Vec2::new(r.u0 - 0.2, area.v0 + 1.0), 5.5);
}

/// [r41-districts] A union hall's skyline: its street gable carried up
/// as a parapet over the roof, either stepped (crow steps, each with a
/// stone cap) or straight under a stone coping with kneelers at its feet
/// and a stone block at its apex; and a louvred ventilator lantern under
/// a little slate roof on the ridge. They read from a few blocks off.
/// From the look hash `lh`.
#[allow(clippy::too_many_arguments)]
fn hall_crown(g: &mut Geometry, c: &Ctx, r: &R, front: &Face, h: f32, rise: f32, host: Option<&HostRoof>, lh: u64, wall: crate::surface::Surface, pt: &Paint) {
    let f = &c.frame;
    let half = front.len * 0.5;
    let at = |t: f32, y: f32, d: f32| f.at2(front.at(t, d), y);
    match (lh >> 36) % 3 {
        0 => {
            // Crow steps: each a block of the wall up 0.5 over the slope.
            let n = ((half / 1.1) as i32).clamp(3, 8);
            let step = half / n as f32;
            for side in [-1.0f32, 1.0] {
                for k in 0..n {
                    let t0 = side * (half - k as f32 * step);
                    let tc = t0 - side * step * 0.5;
                    let slope_y = h + rise * (k as f32 + 1.0) / n as f32;
                    let y0 = h + rise * k as f32 / n as f32;
                    let top = slope_y + 0.5;
                    // (10 cm proud: clear of the verge's 8 cm.)
                    front.bx(g, f, wall, tc, (y0 + top) * 0.5, -0.12, Vec3::new(step + 0.02, top - y0, 0.44), pt.brick);
                    front.bx(g, f, Stone, tc, top + 0.06, -0.12, Vec3::new(step + 0.1, 0.12, 0.56), pt.trim);
                }
            }
        }
        1 => {
            // A straight coping up both slopes, kneelers, an apex block.
            let m = g.part(Stone);
            let col = rgba(pt.trim);
            for side in [-1.0f32, 1.0] {
                m.beam(at(side * (half + 0.05), h + 0.26, -0.12), at(0.0, h + rise + 0.26, -0.12), 0.48, col);
            }
            for side in [-1.0f32, 1.0] {
                front.bx(g, f, Stone, side * (half - 0.2), h + 0.25, -0.12, Vec3::new(0.62, 0.5, 0.62), pt.trim);
            }
            front.bx(g, f, Stone, 0.0, h + rise + 0.75, -0.12, Vec3::new(0.7, 0.9, 0.62), pt.trim);
        }
        _ => {}
    }
    // The ventilator lantern on the ridge, a third of the way back.
    if let Some(host) = host {
        let p = Vec2::new(r.c().x, r.v0 + r.d() * (0.3 + 0.3 * bits01(lh, 44)));
        if let Some(y) = host.cover_at(p) {
            let (lw, lhh) = ((r.w() * 0.12).clamp(1.2, 2.4), 1.2 + 0.6 * bits01(lh, 52));
            let lr = R::new(p.x - lw * 0.5, p.x + lw * 0.5, p.y - lw * 0.5, p.y + lw * 0.5);
            // Its foot down to where the slopes are under its sides.
            let drop = lw * 0.5 * rise / (r.w() * 0.5).max(0.5) + 0.1;
            block(g, c, Wood, &lr, y - drop, y + lhh, mul(pt.trim, 0.8));
            pitched(g, c, &lr, y + lhh, lw * 0.45, false, 0.15, pt.roof, mul(pt.trim, 0.8));
            g.lod(Lod::Mid, |g| {
                for face in lr.faces() {
                    face.decal(g, f, Matte, 0.0, y + lhh * 0.5, 0.012, lw * 0.7, lhh * 0.6, mul(DARK, 1.2));
                }
            });
        }
    }
}

/// A disc on a face (16 sides) `d` proud of it in Stone.
fn face_disc(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, r: f32, d: f32, col: [f32; 3]) {
    face_disc_s(g, c, face, t, y, r, d, Stone, col);
}

/// A disc on a face in surface `s`.
#[allow(clippy::too_many_arguments)]
fn face_disc_s(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, r: f32, d: f32, s: crate::surface::Surface, col: [f32; 3]) {
    let f = &c.frame;
    let centre = f.at2(face.at(t, d), y);
    let along = f.dir3(face.tangent);
    let out = f.dir3(face.out);
    let ring: Vec<Vec3> = (0..16)
        .map(|i| {
            let a = i as f32 / 16.0 * std::f32::consts::TAU;
            centre + along * a.cos() * r + Vec3::Y * a.sin() * r
        })
        .collect();
    g.part(s).cap(&ring, out, rgba(col));
}

// ── the loft estate ──────────────────────────────────────────────────────────

/// [r4-brick] A Foundry Row family's big house (two plots) or a
/// billionaire's estate (up to four): a brick warehouse made over, behind a
/// brick wall with iron gates between lamp-lit piers. Huge steel windows,
/// a glass penthouse on the roof with a planted terrace, the water tower
/// and the works chimney kept, a cobbled forecourt with the cars, a pool
/// in the old loading yard, a garden of birches and a string of lights.
/// On the bigger lot a second warehouse wing becomes the garage and a
/// gallery, and an old gantry stands over the pool.
pub fn loft_estate(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let pt = Paint { brick: mul(pick(rng, &BRICKS[..4]), 1.05), ..paint(c, rng) };
    let fh = c.fh().clamp(3.8, 4.4);
    let area = R::of(&c.poly);
    let big = area.w() * area.d() > 2600.0;
    let floors = (c.floors as i32).clamp(3, if big { 5 } else { 4 });
    let yard_poly = yard(g, c, 0.2, Paving, mul(pal.paving, 0.62));
    // The house: the warehouse in the back half.
    let w = (area.w() * if big { 0.5 } else { 0.62 }).clamp(10.0, 40.0);
    let d = (area.d() * 0.36).clamp(9.0, 22.0);
    let hu = if big { area.u0 + 3.0 + w * 0.5 } else { area.c().x };
    let hv = area.v1 - 3.0 - d * 0.5;
    let Some(house) = fit(c, R::new(hu - w * 0.5, hu + w * 0.5, hv - d * 0.5, hv + d * 0.5), 6.0) else {
        warehouse_loft(g, c, rng);
        return;
    };
    let dress = LoftDress { shops: false, ghost: coin(rng, 0.5), water_tower: false, roof_plant: false, wall: Brick, coat: None };
    let h = loft_block(g, c, rng, &house, floors, fh, &pt, dress);
    // The glass penthouse set back on the roof, its terrace planted.
    let ph = house.inset(2.2);
    if ph.w() > 4.0 && ph.d() > 4.0 {
        let pr = R::new(ph.u0, ph.u0 + ph.w() * 0.6, ph.v0 + ph.d() * 0.25, ph.v1);
        extrude(g, f, Glass, &pr.poly(), h, h + 3.4, mul(pal.glass_dark, 1.3));
        extrude(g, f, Matte, &pr.inset(-0.25).poly(), h + 3.4, h + 3.65, CHARCOAL);
        for face in pr.faces() {
            let n = (face.len / 2.2) as i32;
            for k in 0..=n {
                let t = -face.len * 0.5 + k as f32 * face.len / n.max(1) as f32;
                face.bx(g, f, Matte, t.clamp(-face.len * 0.5 + 0.06, face.len * 0.5 - 0.06), h + 1.7, 0.04, Vec3::new(0.1, 3.4, 0.1), CHARCOAL);
            }
            if face.out.y < 0.5 {
                let lit = coin(rng, c.lit_chance());
                if lit {
                    window_light(g, c, |g| face.decal(g, f, Glow, 0.0, h + 1.6, 0.03, face.len - 0.6, 2.6, mul(WARM[3], 0.9)));
                }
            }
        }
        // Planters along the terrace edge, a rail round the roof.
        g.lod(Lod::Mid, |g| {
            let tr = R::new(pr.u1 + 0.6, ph.u1, ph.v0, ph.v1);
            if tr.w() > 1.5 {
                for k in 0..((tr.d() / 2.4) as i32).max(1) {
                    let p = Vec2::new(tr.u1 - 0.5, tr.v0 + 1.2 + k as f32 * 2.4);
                    f.bx(g, Concrete, p.x, h + 0.35, p.y, Vec3::new(0.8, 0.7, 1.8), mul(pal.concrete(0), 0.7));
                    // [sc-nature] [tree-size] In the planter on the roof
                    // terrace (it stood on the ground under it): a
                    // standard (2.5-3.0 m, Hillier trade sizes after BS
                    // 3936-1), crown 1.2 m across, planters 2.4 m apart.
                    crate::trees::tree(g, f.to_world(p.x, p.y), h + 0.7, Species::Broadleaf, 2.8, 0.6, pal.bark, mul(pal.foliage, 1.1));
                }
            }
        });
    }
    // The water tower and the works chimney, kept.
    let wt = Vec2::new(house.u1 - 2.6, house.v1 - 2.6);
    if house.w() > 9.0 {
        water_tower(g, c, rng, wt, h, 1.8);
    }
    let sp = Vec2::new(house.u0 + 2.0, house.v1 - 2.0);
    if house.w() > 12.0 {
        works_stack(g, c, sp, h, (h * 0.9).clamp(12.0, 26.0), 1.2, &pt);
    }
    // The second wing on a big lot: a low warehouse, garage doors.
    let mut wing_r: Option<R> = None;
    if big {
        let ww = (area.u1 - house.u1 - 6.0).min(26.0);
        if ww > 8.0 {
            let want = R::new(house.u1 + 4.0, house.u1 + 4.0 + ww, house.v1 - (d * 0.75).min(16.0), house.v1);
            if let Some(wr) = fit(c, want, 6.0) {
                let wh = 2.0 * fh;
                brick_body(g, c, &wr.poly(), wh, 2, fh, 0, 0.6, &pt);
                let wf = wr.front();
                let n = ((wf.len - 1.0) / 3.6).floor().clamp(1.0, 4.0) as i32;
                for k in 0..n {
                    let t = -(wf.len - 1.0) * 0.5 + (k as f32 + 0.5) * (wf.len - 1.0) / n as f32;
                    roller_door(g, c, &wf, t, 2.8, 2.6, mul(pt.steel, 1.8));
                }
                window_rows(g, c, rng, &wf, fh, 1, fh, 3.0, 0.6, 0.6, &pt);
                for face in [wr.left(), wr.right(), wr.back()] {
                    window_rows(g, c, rng, &face, 0.0, 2, fh, 3.6, 0.6, 0.55, &pt);
                }
                super::brick_works::saw_teeth(g, c, rng, &wr, wh + 0.6, 4.0, &pt, 0.8);
                wing_r = Some(wr);
            }
        }
    }
    // The pool in the old loading yard in front of the house, a gantry over it.
    let pool_v = house.v0 - 5.0;
    let pool_w = (house.w() * 0.55).min(18.0);
    let pool_c = Vec2::new(house.c().x, pool_v);
    if poly_inside(c, &rect(pool_c.x, pool_c.y, pool_w * 0.5 + 1.2, 2.8)) {
        ground(g, f, Stone, &rect(pool_c.x, pool_c.y, pool_w * 0.5 + 1.2, 2.8), 0.06, mul(pt.trim, 1.15));
        pool(g, c, pool_c.x, pool_c.y, pool_w, 3.4);
        if big {
            let gy = 6.5;
            g.lod(Lod::Mid, |g| {
                let steel = mul(pt.steel, 2.0);
                for s in [-1.0f32, 1.0] {
                    let u = pool_c.x + s * (pool_w * 0.5 + 0.8);
                    for dv in [-2.4f32, 2.4] {
                        f.bx(g, Matte, u, gy * 0.5, pool_v + dv, Vec3::new(0.3, gy, 0.3), steel);
                    }
                    f.bx(g, Matte, u, gy, pool_v, Vec3::new(0.4, 0.5, 5.2), steel);
                }
                f.bx(g, Metal, pool_c.x, gy + 0.5, pool_v, Vec3::new(pool_w + 2.4, 0.7, 0.8), steel);
            });
        }
        for k in 0..((pool_w / 2.0) as i32).min(6) {
            let p = Vec2::new(pool_c.x - pool_w * 0.5 + 1.0 + k as f32 * 2.0, pool_v + 2.3);
            g.lod(Lod::Mid, |g| f.bx(g, Wood, p.x, 0.3, p.y, Vec3::new(0.7, 0.24, 1.8), mul(pal.wood, 0.9)));
        }
    }
    // The forecourt: a drive, the cars, birches in the lawn.
    let drive_v = area.v0 + 6.0;
    for k in 0..if big { 3 } else { 2 } {
        let p = Vec2::new(area.u0 + 6.0 + k as f32 * 4.0, drive_v);
        let yaw = std::f32::consts::FRAC_PI_2;
        if vehicle_fits(c, p, yaw, Vehicle::Car) {
            let col = pick(rng, &[[0.06, 0.06, 0.07], [0.42, 0.08, 0.06], [0.20, 0.30, 0.26], [0.70, 0.70, 0.68]]);
            vehicle(g, f, pal, rng, p, 0.06, yaw, Vehicle::Car, col);
        }
    }
    let lawn = R::new(area.c().x + 2.0, area.u1 - 2.0, area.v0 + 2.0, pool_v - 3.6);
    if lawn.w() > 4.0 && lawn.d() > 3.0 {
        let lp = clip_box(&yard_poly, lawn.u0, lawn.u1, lawn.v0, lawn.v1);
        if lp.len() >= 3 {
            ground(g, f, Foliage, &lp, 0.08, mix(pal.foliage, [0.30, 0.42, 0.22], 0.5));
            for _ in 0..rng.random_range(3..7) {
                if let Some(p) = random_in_poly(rng, &lp, 1.5) {
                    tree_in(g, f, pal, p, rng.random_range(5.0..8.0), rng.random_range(1.2..2.0), pal.foliage);
                }
            }
        }
    }
    let (a, b) = (Vec2::new(house.u0 + 1.0, house.v0 - 1.0), Vec2::new(house.u1 - 1.0, house.v0 - 1.0));
    if c.spans_lot(a, b) {
        string_lights(g, f, Vec3::new(a.x, 3.2, a.y), Vec3::new(b.x, 3.2, b.y), ((house.w() / 1.4) as i32).clamp(4, 18), WARM[1]);
    }
    // The wall round it, piers with lamps at the gate.
    let fi = c.front_face_index(&yard_poly);
    for (i, face) in c.faces(&yard_poly).iter().enumerate() {
        if face.len < 1.0 {
            continue;
        }
        if Some(i) == fi {
            // Two runs of wall either side of the gate.
            let gw = 6.0f32.min(face.len * 0.4);
            for s in [-1.0f32, 1.0] {
                let len = face.len * 0.5 - gw * 0.5;
                if len > 0.5 {
                    face.bx(g, f, Brick, s * (gw * 0.5 + len * 0.5), 1.1, -0.2, Vec3::new(len, 2.2, 0.4), pt.brick);
                }
                face.bx(g, f, Brick, s * gw * 0.5, 1.5, -0.3, Vec3::new(0.7, 3.0, 0.7), mul(pt.brick, 0.85));
                let from = g.get(Glow).colors.len();
                face.bx(g, f, Glow, s * gw * 0.5, 3.25, -0.3, Vec3::new(0.34, 0.4, 0.34), SODIUM);
                mark_glow(g, from, NIGHT_MARK);
            }
            gate(g, c, face.at(-gw * 0.5 + 0.4, -0.2), face.at(gw * 0.5 - 0.4, -0.2), 2.4);
        } else {
            face.bx(g, f, Brick, 0.0, 1.1, -0.2, Vec3::new(face.len, 2.2, 0.4), pt.brick);
        }
    }
    if let Some(wr) = wing_r {
        yard_lamp(g, c, Vec2::new(wr.c().x, wr.v0 - 2.0), 5.5);
    }
    yard_lamp(g, c, Vec2::new(area.u0 + 2.5, area.v0 + 2.5), 5.5);
}
