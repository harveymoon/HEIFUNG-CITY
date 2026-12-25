//! [r46-estates] Housing estates (`nd_sim::housing`): one building, four to
//! twelve times over (Harvey, of China: "the same exact looking building a
//! bunch of times").
//!
//! Shape, height, colors, windows, roof and the dirt on the walls all come
//! from the estate's one design: a block is drawn about the origin from the
//! design alone ([`body`]) and set down where it stands ([`set_down`]), so
//! the copies are the same mesh, whatever plot they stand on and whenever
//! they are drawn again. On top goes what is a block's own: the number
//! painted large on it and the sign over its door ([`marks`]), which of its
//! windows are lit, and its plot (`plot.rs`): the shops at its foot, its
//! piece of the shared garden, the gate.
//!
//! The designs are ordinary styles (`Style::EstateTower` and its sisters:
//! `towers.rs`, `low.rs`), so the building viewer and the tests over every
//! style draw them on any lot.

use super::parts::*;
use super::{Ctx, Extras, Finish, Frame, Style};
use crate::surface::{Geometry, Surface, Surface::*, WashLine};
use glam::{Vec2, Vec2Swizzles, Vec3};
use nd_sim::hash::mix as mix_hash;
use nd_sim::housing::{Block, BlockPlan, HousingEstate, HousingPlot, MAX_BLOCKS};
use nd_sim::landscape::{Grade, LotFloor, APRON};
use nd_sim::{BuildingId, LandUse, Lot, Tier, World};
use rand::Rng;
use std::sync::Arc;

mod low;
mod plot;
#[cfg(test)]
mod tests;
mod towers;
pub(super) use low::{house, walkup};
pub(super) use towers::{luxe, slab, tower};

/// The estate a building is a block of, for drawing it.
#[derive(Clone, Copy, Debug)]
pub struct BlockLook<'a> {
    pub estate: &'a HousingEstate,
    pub plot: HousingPlot,
    /// The plots of its blocks as they are today: together the garden.
    pub plots: [Option<&'a [Vec2]>; MAX_BLOCKS],
    /// The floors it stands at: the design's, or what is left of them when
    /// a half-built one comes down.
    pub floors: u8,
    /// Its site stands still: its phase has not come, or the money ran out.
    pub held: bool,
    /// The ground the estate's plots share and the level its building stands
    /// at there; `None` where the lots are level.
    pub ground: Option<(&'a Arc<Grade>, f32)>,
}

impl<'a> BlockLook<'a> {
    /// Building `id` as a block of its estate, if it is one.
    pub fn of(world: &'a World, id: BuildingId) -> Option<BlockLook<'a>> {
        let (_, estate, plot) = world.housing_of(id)?;
        let b = &world.buildings[id];
        let outline = |k: &Block| Some(world.lots.get(world.buildings.get(k.building?)?.lot)?.polygon.as_slice());
        Some(BlockLook {
            estate,
            plot,
            plots: std::array::from_fn(|i| estate.blocks.get(i).and_then(outline)),
            floors: estate.design.floors,
            held: b.construction.as_ref().is_some_and(|c| c.held),
            ground: world.ground.graded.get(&b.lot).map(|g| (g, world.lot_pad(b.lot))),
        })
    }

    fn block(&self) -> Option<&'a Block> {
        self.estate.blocks.get((self.plot.no as usize).checked_sub(1)?)
    }

    /// How far the ground at `p` lies over the level its building stands at.
    fn height_at(&self, p: Vec2) -> f32 {
        self.ground.map_or(0.0, |(grade, pad)| grade.at(p) - pad)
    }
}

/// The style an estate of `plan` is drawn in.
pub fn style_of(plan: BlockPlan) -> Style {
    match plan {
        BlockPlan::Tower => Style::EstateTower,
        BlockPlan::Slab => Style::EstateSlab,
        BlockPlan::Walkup => Style::EstateWalkup,
        BlockPlan::Luxe => Style::EstateLuxe,
        BlockPlan::House => Style::EstateHouse,
    }
}

/// Free ground around a design's own footprint, m: room for the canopies
/// and balconies to stand out, none for a sign hung over a street.
const ROOM: f32 = 3.0;
/// The wear every block is drawn with while it is looked after: the same
/// boarded pane and the same stain on each.
const KEPT: f32 = 0.06;
/// From this wear on a block shows its own neglect.
const NEGLECT: f32 = 0.55;
/// How deep what stands on the ground goes into it, m: on a slope nothing
/// hangs in the air.
const FOOTING: f32 = 0.6;

/// The building site of a block on `lot`, going up or coming down: its walls
/// where the block stands, its fence around its plot.
pub(super) fn site<'a>(site: &Ctx<'a>, lot: &Lot, finish: Finish<'a>, extras: &Extras<'a>, b: &BlockLook<'a>) -> Option<Ctx<'a>> {
    let p = plot::Plot::new(lot, finish, extras, b, b.block()?);
    plot::site(&p.fenced_off(), site, b)
}

/// A block of an estate on `lot`: finished, going up or waiting for its
/// turn. `None` when the record does not know it.
pub(super) fn draw(site: &Ctx, lot: &Lot, finish: Finish, rng: &mut nd_sim::SimRng, extras: &Extras, b: &BlockLook) -> Option<Geometry> {
    let block = b.block()?;
    let mut g = Geometry::with_live_trees(extras.live_trees);
    g.live_parked = extras.live_parked;
    let p = plot::Plot::new(lot, finish, extras, b, block);
    if let Some(progress) = extras.construction {
        plot::going_up(&mut g, &p, site, rng, extras, b, progress);
        settle(&mut g, b);
        plot::gate(&mut g, &p, b, false);
        return Some(g);
    }
    let c = design(lot, finish, extras, b, site.wear);
    let mut one = body(&c, extras, b);
    if !b.estate.design.plan.is_house() {
        // Its foundation, seen where the garden falls away beside it.
        extrude(&mut one, &c.frame, Concrete, &rect(0.0, 0.0, c.fw * 0.5 - 0.05, c.fd * 0.5 - 0.05), -FOOTING, -0.01, mul(c.palette.stone, 0.7));
    }
    let mut own = g.like();
    marks(&mut own, &c, b);
    if mirrored(b) {
        mirror(&mut one);
    }
    let yaw = Frame::along_street(block.facing).yaw();
    set_down(&mut g, &one, &c, block.at, yaw);
    set_down(&mut g, &own, &c, block.at, yaw);
    plot::finished(&mut g, &p, extras, b);
    Some(g)
}

/// Set what was laid out on level ground on the ground the estate's plots
/// share: level where the building stands, falling to the streets and to the
/// plots beside it. What lies flat follows it, what stands on it goes up and
/// down with it.
pub(super) fn settle(g: &mut Geometry, b: &BlockLook) {
    let Some((grade, pad)) = b.ground else { return };
    let floor = LotFloor { pad, step: None, grade: Some(Arc::clone(grade)) };
    for (_, m) in g.meshes_mut() {
        crate::lot_ground::set_on_floor(m, (0, 0), &floor, pad);
    }
    crate::terrain::move_places(g, |p| grade.at(p) - pad);
}

/// The lawn of an estate's garden runs on from plot to plot: long grass and
/// flower borders (`ground_detail`) along its outside only, not along the
/// lot lines inside it. A row of houses keeps its fences and theirs.
pub fn one_lawn(sites: &mut crate::ground_detail::Sites, e: &HousingEstate) {
    if !e.design.plan.is_house() {
        sites.keep_borders(|p| plot::outside(e, p));
    }
}

/// Stand something drawn on level ground (a gate, a shop) on that ground as
/// level as it was drawn, at the height of the ground at `at`.
fn stand(g: &mut Geometry, b: &BlockLook, at: Vec2, draw: impl FnOnce(&mut Geometry)) {
    let mut one = g.like();
    draw(&mut one);
    let up = b.height_at(at);
    crate::terrain::raise_geometry(&mut one, up);
    g.append(&one);
}

impl Frame {
    /// A frame at the origin for something that faces `facing` (world).
    fn along_street(facing: Vec2) -> Frame {
        let inward = -facing.normalize_or(Vec2::NEG_Y);
        Frame { center: Vec2::ZERO, along: Vec2::new(inward.y, -inward.x), inward, width: 0.0, depth: 0.0 }
    }
}

/// The context every block of an estate is drawn in: the design's own size
/// about the origin, facing -v, nothing of the lot it stands on.
fn design<'a>(lot: &Lot, finish: Finish<'a>, extras: &Extras<'a>, b: &BlockLook<'a>, wear: f32) -> Ctx<'a> {
    let d = &b.estate.design;
    // Each its own neglect, but the same small wear while looked after.
    let wear = if wear >= NEGLECT { wear } else { KEPT };
    let plain = Extras { powered: extras.powered, dynamic_lights: extras.dynamic_lights, night_story: extras.night_story, look: extras.look, form: extras.form, ..Extras::default() };
    let mut c = Ctx::new(lot, style_of(d.plan), LandUse::Residential, b.floors, d.tier, 1.0 - wear, d.seed, finish, &plain);
    c.frame = Frame { center: Vec2::ZERO, along: Vec2::X, inward: Vec2::Y, width: d.half.x * 2.0, depth: d.half.y * 2.0 };
    c.lot_poly = rect(0.0, 0.0, d.half.x + ROOM, d.half.y + ROOM);
    c.poly = rect(0.0, 0.0, d.half.x, d.half.y);
    (c.fw, c.fd) = (d.half.x * 2.0, d.half.y * 2.0);
    c.shore = None;
    c
}

/// The block itself, about the origin: the same for every block of the
/// estate (but for its coat and dirt where the houses differ).
fn body(c: &Ctx, extras: &Extras, b: &BlockLook) -> Geometry {
    let plain = Extras { look: extras.look, coat: extras.coat, age_days: extras.age_days, dynamic_lights: extras.dynamic_lights, powered: extras.powered, housing: extras.housing, live_trees: extras.live_trees, ..Extras::default() };
    super::finished(c, style_of(b.estate.design.plan), &mut nd_sim::rng_for(c.seed, 13), &plain)
}

/// A house of an estate with small changes of its own: built the other way
/// around.
fn mirrored(b: &BlockLook) -> bool {
    let d = &b.estate.design;
    !d.same && mix_hash(d.seed ^ 0x3177, b.plot.no as u64) & 1 == 1
}

/// Turn a design about the origin into its mirror image (left for right).
fn mirror(g: &mut Geometry) {
    for (_, m) in g.meshes_mut() {
        for p in &mut m.positions {
            p[0] = -p[0];
        }
        for n in &mut m.normals {
            n[0] = -n[0];
        }
        for t in &mut m.tangents {
            t[0] = -t[0];
            t[3] = -t[3];
        }
        for t in m.indices.chunks_exact_mut(3) {
            t.swap(1, 2);
        }
    }
    let flip = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
    for w in &mut g.washing {
        (w.a, w.b) = (flip(w.a), flip(w.b));
    }
    for l in &mut g.lamps {
        *l = flip(*l);
    }
    for t in &mut g.trees {
        (t.at, t.turn) = (flip(t.at), std::f32::consts::PI - t.turn);
    }
    for b in &mut g.bikes {
        (b.at, b.yaw) = (flip(b.at), std::f32::consts::PI - b.yaw);
    }
}

/// Stand `one`, drawn about the origin, at `at` turned by `yaw`. Which of
/// its windows are lit is the block's own: they are marked again by where
/// each now is.
fn set_down(g: &mut Geometry, one: &Geometry, c: &Ctx, at: Vec2, yaw: f32) {
    let first = g.get(Glow).positions.len();
    let at3 = Vec3::new(at.x, 0.0, at.y);
    g.append_transformed(one, at3, yaw);
    let (s, k) = yaw.sin_cos();
    let turn = |p: Vec3| at3 + Vec3::new(p.x * k - p.z * s, p.y, p.x * s + p.z * k);
    g.washing.extend(one.washing.iter().map(|w| WashLine { a: turn(w.a), b: turn(w.b), ..*w }));
    g.lamps.extend(one.lamps.iter().map(|l| turn(*l)));
    if !c.dynamic_lights {
        return;
    }
    let glow = g.part(Glow);
    let mut i = first;
    while i < glow.positions.len() {
        let mark = glow.colors[i][3];
        let mut j = i + 1;
        while j < glow.positions.len() && glow.colors[j][3] == mark {
            j += 1;
        }
        if mark >= WINDOW_LIGHT_MARK {
            let rank = crate::hash::rank01(glow.positions[i]);
            for col in &mut glow.colors[i..j] {
                col[3] = WINDOW_LIGHT_MARK + rank;
            }
        }
        i = j;
    }
}

/// What tells one block from the next: its number, painted large where the
/// design keeps a wall for it, and the sign over its doors. About the
/// origin, like the block.
fn marks(g: &mut Geometry, c: &Ctx, b: &BlockLook) {
    let no = b.plot.no;
    match b.estate.design.plan {
        BlockPlan::Tower => towers::tower_marks(g, c, no),
        BlockPlan::Slab => towers::slab_marks(g, c, no),
        BlockPlan::Luxe => towers::luxe_marks(g, c, no),
        BlockPlan::Walkup => low::walkup_marks(g, c, no),
        BlockPlan::House => low::house_marks(g, c, no, mirrored(b)),
    }
}

// ── what the designs share ───────────────────────────────────────────────────

/// Where a plan stands: its middle, and how far it is shrunk to fit (1 on an
/// estate's own plot; the viewer and the tests put it on any lot).
#[derive(Clone, Copy, Debug)]
struct Stand {
    o: Vec2,
    k: f32,
}

impl Stand {
    fn of(c: &Ctx, plan: BlockPlan) -> Stand {
        let half = plan.fit().half;
        let o = poly_center(&c.poly);
        let fits = |k: f32| nd_sim::geom::poly_inside(&c.poly, &rect(o.x, o.y, half.x * k - 0.01, half.y * k - 0.01));
        let k = (0..=30).map(|i| 1.0 - i as f32 * 0.03).find(|k| fits(*k)).unwrap_or(0.1);
        Stand { o, k }
    }

    /// A point of the plan (meters about its middle), lot-local.
    fn at(&self, u: f32, v: f32) -> Vec2 {
        self.o + Vec2::new(u, v) * self.k
    }

    /// The outline of a plan's rectangle, `grow` m larger all around.
    fn rect(&self, cu: f32, cv: f32, hw: f32, hd: f32, grow: f32) -> Vec<Vec2> {
        let p = self.at(cu, cv);
        rect(p.x, p.y, hw * self.k + grow, hd * self.k + grow)
    }

    /// Where a lot-local point lies on the plan.
    fn plan(&self, p: Vec2) -> Vec2 {
        (p - self.o) / self.k
    }
}

/// How a building's height is dealt out: a taller ground floor for the
/// lobby and the meters, the rest even. Its top is where the sim has it.
#[derive(Clone, Copy, Debug)]
struct Stories {
    ground: f32,
    fh: f32,
    /// Floors over the ground floor.
    up: i32,
    top: f32,
}

impl Stories {
    fn of(c: &Ctx, tall: bool) -> Stories {
        let (n, top) = (c.floors as i32, c.height());
        let ground = if tall && n >= 6 { c.fh() * 1.48 } else { c.fh() };
        Stories { ground, fh: if n > 1 { (top - ground) / (n - 1) as f32 } else { c.fh() }, up: n - 1, top }
    }

    /// The level of floor `k` over the ground floor.
    fn y(&self, k: i32) -> f32 {
        self.ground + k as f32 * self.fh
    }

    /// The refuge floor of a tall tower, left open part way up.
    fn refuge(&self) -> Option<i32> {
        (self.up >= 23).then_some(self.up / 2)
    }
}

/// An estate's second color: on its strips, its crown and its rails.
/// Terracotta, jade, mustard, dusty rose, blue-gray, burgundy, teal, clay.
const ACCENTS: [[f32; 3]; 8] = [[0.40, 0.15, 0.09], [0.13, 0.30, 0.22], [0.52, 0.35, 0.11], [0.47, 0.24, 0.22], [0.17, 0.25, 0.36], [0.22, 0.06, 0.06], [0.08, 0.24, 0.27], [0.36, 0.22, 0.14]];
/// Window frames: white, bronze, gray and green-tinted aluminum.
const FRAMES: [[f32; 3]; 4] = [[0.72, 0.72, 0.69], [0.13, 0.09, 0.06], [0.36, 0.37, 0.38], [0.22, 0.32, 0.28]];

/// The colors of a design, all from its seed.
#[derive(Clone, Copy, Debug)]
struct Scheme {
    /// The walls (the coat paints them) and what they are faced in.
    wall: [f32; 3],
    s: Surface,
    /// Floor lines and slabs: a paler shade of the walls.
    pale: [f32; 3],
    /// The stone at its foot.
    base: [f32; 3],
    accent: [f32; 3],
    frame: [f32; 3],
    /// For choices of the design.
    h: u64,
}

impl Scheme {
    fn of(c: &Ctx, rng: &mut impl Rng) -> Scheme {
        let h = mix_hash(c.seed, 0xE57A7E);
        let of = |salt: u64, n: usize| (mix_hash(h, salt) % n as u64) as usize;
        let wall = mul(pick(rng, &c.palette.plaster), 1.0 - 0.15 * c.wear);
        Scheme {
            wall,
            s: [Tile, Plaster, Panel][of(1, 3)],
            pale: mix(mul(wall, 1.18), [0.82, 0.81, 0.78], 0.45),
            base: mul(mix(c.palette.stone, [0.30, 0.27, 0.24], 0.4), 0.9),
            accent: ACCENTS[of(2, ACCENTS.len())],
            frame: FRAMES[of(3, FRAMES.len())],
            h,
        }
    }

    /// A 0..1 choice of the design.
    fn u(&self, salt: u64) -> f32 {
        nd_sim::hash::unit(mix_hash(self.h, salt))
    }

    /// One of `n` ways to do something.
    fn way(&self, salt: u64, n: u64) -> u64 {
        mix_hash(self.h, salt) % n
    }
}

/// What fills one opening of the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fill {
    /// A bay window: a glass box over the slab it stands on, an air
    /// conditioner on the ledge under some.
    Bay,
    /// A window set into the wall.
    Window,
    /// A kitchen's or a bathroom's.
    Small,
    /// A balcony with its glass door.
    Balcony,
    /// A balcony its owner's builder glazed in.
    Glazed,
}

/// One column of windows on a face: its middle along the face, its width,
/// what it is.
type Column = (f32, f32, Fill);

/// The windows of one face, the same on every floor: the grid that makes a
/// street of copies.
#[allow(clippy::too_many_arguments)]
fn grid(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, s: &Scheme, st: &Stories, face: &super::Face, cols: &[Column], k: f32) {
    let refuge = st.refuge();
    let salt = ((face.mid().x * 8.0) as i32 as u32 as u64) << 32 | (face.mid().y * 8.0) as i32 as u32 as u64;
    for floor in 0..st.up {
        if refuge == Some(floor) {
            continue;
        }
        for (i, &(t, w, what)) in cols.iter().enumerate() {
            let w = w * k;
            if w < 0.3 || t.abs() + w * 0.5 > face.len * 0.5 - 0.02 {
                continue;
            }
            let r = nd_sim::hash::unit(mix_hash(s.h ^ salt, (floor as u64) << 8 | i as u64));
            opening(g, c, rng, s, face, t, w, what, st.y(floor), st.fh, k, r);
        }
    }
}

/// The glass of one pane: most can be lit.
fn pane(c: &Ctx, rng: &mut impl Rng) -> Pane {
    let r = rng.random::<f32>();
    let col = mul(pick(rng, &c.style.window_colors), rng.random_range(0.5..0.95));
    if r < c.wear * 0.3 - 0.03 {
        Pane::Boarded
    } else if r < c.lit_chance() {
        Pane::Lit(col)
    } else {
        Pane::Dark
    }
}

/// One opening on the floor at `y0`; `r` (0..1) decides its small things.
#[allow(clippy::too_many_arguments)]
fn opening(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, s: &Scheme, face: &super::Face, t: f32, w: f32, what: Fill, y0: f32, fh: f32, k: f32, r: f32) {
    use crate::surface::Lod;
    let f = &c.frame;
    let p = pane(c, rng);
    // How far down from a full floor height its openings are.
    let m = (fh / 3.0).min(1.0);
    match what {
        Fill::Window | Fill::Small => {
            let (h, y) = if what == Fill::Window { (1.5 * m, y0 + 1.62 * m) } else { (0.95 * m, y0 + 1.85 * m) };
            if what == Fill::Window {
                face.window_frame(g, c, t, y, w, h, 0.18, s.frame);
            }
            face.glaze(g, c, t, y, crate::depth::PANE, w, h, p);
            g.lod(Lod::Mid, |g| {
                if what == Fill::Window {
                    face.deep_reveal(g, c, t, y, w, h, 0.09, (s.s, s.wall));
                    face.decal(g, f, Matte, t + w * 0.16, y, crate::depth::PANE + 0.012, 0.055, h, s.frame);
                }
            });
            g.lod(Lod::Near, |g| {
                if what == Fill::Small {
                    face.reveal(g, c, t, y, w, h, 0.06, REVEAL, mul(s.wall, 0.9));
                    // A gas heater's flue, or the kitchen fan.
                    if r < 0.4 {
                        super::hk::wall_box(g, c, Metal, face, t + w * 0.5 + 0.22, y - 0.1, 0.0, Vec3::new(0.2, 0.2, 0.22), [0.5, 0.5, 0.48]);
                    }
                }
            });
            if what == Fill::Window && r < 0.62 {
                g.lod(Lod::Mid, |g| {
                    let y = y - h * 0.5 - 0.5 * m;
                    super::hk::wall_box(g, c, Concrete, face, t, y - 0.33, 0.0, Vec3::new((w + 0.3).min(1.5), 0.08, 0.55 * k.max(0.6)), s.pale);
                    ac_unit(g, c, face, t + if r < 0.31 { 0.18 } else { -0.18 } * w, y, 0.27);
                });
            }
        }
        Fill::Bay => {
            let (h, d) = (1.72 * m, 0.55 * k);
            let y = y0 + 0.52 * m + h * 0.5;
            super::hk::wall_box(g, c, Concrete, face, t, y, 0.0, Vec3::new(w, h + 0.26 * m, d), s.pale);
            face.glaze(g, c, t, y, d + 0.026, w - 0.14, h, p);
            g.lod(Lod::Mid, |g| {
                // The slab lines standing past the glass, its bars, the panes
                // at its ends.
                for side in [-1.0f32, 1.0] {
                    super::hk::wall_box(g, c, Concrete, face, t, y + side * (h * 0.5 + 0.075 * m), 0.0, Vec3::new(w + 0.12, 0.13 * m, d + 0.09), mul(s.pale, 1.04));
                    face.decal(g, f, Matte, t + side * w * 0.2, y, d + 0.041, 0.06, h, s.frame);
                    let at = f.at2(face.at(t + side * (w * 0.5 + 0.012), d * 0.5), y);
                    let (along, out) = (f.dir3(face.tangent), f.dir3(face.out));
                    g.part(Glass).decal(at, out, Vec3::Y, d - 0.12, h - 0.05, along * side, rgba(c.palette.glass_dark));
                }
                if r < 0.55 {
                    ac_unit(g, c, face, t + if r < 0.28 { 0.24 } else { -0.24 } * w, y0 + 0.1, 0.27);
                }
            });
        }
        Fill::Balcony => {
            let d = 1.25 * k;
            let y = y0 + 1.16 * m;
            face.window_frame(g, c, t, y, w - 0.7, 2.1 * m, 0.14, s.frame);
            face.glaze(g, c, t, y, crate::depth::PANE, w - 0.7, 2.1 * m, p);
            super::hk::wall_box(g, c, Concrete, face, t, y0, 0.0, Vec3::new(w, 0.2, d), s.pale);
            let rail = if s.way(0xBA1C, 2) == 0 { s.accent } else { mul(s.pale, 0.95) };
            super::hk::wall_box(g, c, if s.way(0xBA1C, 2) == 0 { Panel } else { Concrete }, face, t, y0 + 0.62 * m, d - 0.09, Vec3::new(w, 1.02 * m, 0.09), rail);
            g.lod(Lod::Mid, |g| {
                for side in [-1.0f32, 1.0] {
                    face.bx(g, f, Matte, t + side * (w * 0.5 - 0.03), y0 + 1.1 * m, d * 0.5, Vec3::new(0.05, 0.06, d - 0.1), s.frame);
                    face.bx(g, f, Matte, t + side * (w * 0.5 - 0.03), y0 + 0.62 * m, d * 0.5, Vec3::new(0.05, 0.05, d - 0.1), s.frame);
                }
                face.decal(g, f, Matte, t, y, crate::depth::PANE + 0.012, 0.07, 2.1 * m, s.frame);
                if r < 0.5 {
                    ac_unit(g, c, face, t + if r < 0.25 { 1.0 } else { -1.0 } * (w * 0.5 - 0.5), y0 + 0.45, 0.32);
                }
            });
            if r > 0.35 && d > 0.9 {
                // A line under the balcony above, along the wall.
                let (a, b) = (face.at(t - w * 0.4, d * 0.62), face.at(t + w * 0.4, d * 0.62));
                g.washing.push(WashLine { a: f.at2(a, y0 + 2.45 * m), b: f.at2(b, y0 + 2.45 * m), sag: 0.03, window: true });
            }
        }
        Fill::Glazed => {
            let d = 1.15 * k;
            super::hk::wall_box(g, c, Concrete, face, t, y0 + 0.42 * m, 0.0, Vec3::new(w, 1.05 * m, d), s.pale);
            let (h, y) = (1.62 * m, y0 + 1.78 * m);
            // Every owner had it done: most in white, some in green or bronze.
            let col = if r < 0.7 { [0.74, 0.74, 0.71] } else if r < 0.86 { [0.20, 0.33, 0.28] } else { [0.16, 0.11, 0.08] };
            super::hk::wall_box(g, c, Panel, face, t, y, 0.0, Vec3::new(w, h, d - 0.02), col);
            face.glaze(g, c, t, y, d + 0.012, w - 0.16, h - 0.14, p);
            g.lod(Lod::Mid, |g| {
                for q in [-0.25f32, 0.0, 0.25] {
                    face.decal(g, f, Matte, t + q * w, y, d + 0.027, 0.055, h - 0.1, col);
                }
                face.decal(g, f, Matte, t, y + h * 0.2, d + 0.029, w - 0.1, 0.05, col);
                if r < 0.45 {
                    ac_unit(g, c, face, t + if r < 0.2 { 0.27 } else { -0.27 } * w, y0 + 0.36, d + 0.2);
                }
            });
        }
    }
}

/// A door to a block: two stone piers and a lintel standing out from the
/// wall, lit glass between them, a canopy over the step. The same on every
/// block; its sign is the block's own ([`door_sign`]).
#[allow(clippy::too_many_arguments)]
fn door(g: &mut Geometry, c: &Ctx, s: &Scheme, face: &super::Face, t: f32, w: f32, h: f32, reach: f32) {
    use crate::surface::Lod;
    let f = &c.frame;
    let stone = mul(s.base, 1.15);
    for side in [-1.0f32, 1.0] {
        super::hk::wall_box(g, c, Stone, face, t + side * (w * 0.5 + 0.3), h * 0.5, 0.0, Vec3::new(0.6, h, 0.42), stone);
    }
    super::hk::wall_box(g, c, Stone, face, t, h + 0.36, 0.0, Vec3::new(w + 1.24, 0.72, 0.46), stone);
    face.glaze(g, c, t, h * 0.5, 0.05, w, h, Pane::Dark);
    let lamp = mul(c.palette.window_warm, 0.75);
    face.decal(g, f, Glow, t, h * 0.5, 0.066, w * 0.94, h * 0.94, lamp);
    let d = reach.min(c.reach_out(face) - 0.2);
    if d > 0.7 {
        face.bx(g, f, Panel, t, h + 0.03, 0.46 + (d - 0.46) * 0.5, Vec3::new(w + 1.7, 0.18, d - 0.46), mul(s.accent, 0.9));
        face.bx(g, f, Glow, t, h - 0.075, d * 0.55, Vec3::new(w * 0.7, 0.03, 0.3), mul(c.palette.lamp, 0.8));
        // The doorstep, a block the ground may fall away from.
        let (mid, half) = (face.at(t, d.min(APRON) * 0.5 - 0.05), Vec2::new(w * 0.5 + 0.8, d.min(APRON) * 0.5 + 0.05));
        let half = if face.out.x.abs() > 0.5 { half.yx() } else { half };
        extrude(g, f, Pavers, &rect(mid.x, mid.y, half.x, half.y), -FOOTING, 0.09, mul(c.palette.paving, 1.05));
    }
    g.lod(Lod::Mid, |g| {
        let n = ((w / 1.1).round() as i32).max(2);
        for i in 0..=n {
            let x = t - w * 0.5 + w * i as f32 / n as f32;
            face.bx(g, f, Metal, x, h * 0.5, 0.09, Vec3::new(0.07, h, 0.1), [0.30, 0.29, 0.27]);
        }
        face.bx(g, f, Metal, t, h * 0.76, 0.09, Vec3::new(w, 0.07, 0.1), [0.30, 0.29, 0.27]);
        for side in [-1.0f32, 1.0] {
            if d > 1.6 {
                face.bx(g, f, Metal, t + side * (w * 0.5 + 0.6), (h - FOOTING) * 0.5, d - 0.14, Vec3::new(0.13, h + FOOTING, 0.13), mul(s.accent, 0.8));
            }
        }
    });
    g.lod(Lod::Near, |g| {
        // The entry phone, the notices behind the glass.
        face.bx(g, f, Metal, t + w * 0.5 + 0.3, 1.4, 0.45, Vec3::new(0.24, 0.42, 0.06), [0.55, 0.55, 0.53]);
        face.decal(g, f, Matte, t - w * 0.36, 1.55, 0.072, 0.5, 0.7, [0.82, 0.80, 0.72]);
        face.decal(g, f, Matte, t - w * 0.2, 1.5, 0.074, 0.3, 0.42, [0.72, 0.30, 0.22]);
    });
}

/// A block's sign over a door that [`door`] drew.
fn door_sign(g: &mut Geometry, c: &Ctx, face: &super::Face, t: f32, w: f32, h: f32, text: &str) {
    super::eatout::face_words(g, c, face, t, h + 0.37, 0.485, w + 0.6, 0.44, text, Glow, mul(c.palette.window_warm, 1.5), 0.17, 0.0);
}

/// A number painted `h` high on a wall, `d` proud of it.
#[allow(clippy::too_many_arguments)]
fn number(g: &mut Geometry, c: &Ctx, face: &super::Face, t: f32, y: f32, d: f32, w: f32, h: f32, no: u8, col: [f32; 3]) {
    super::eatout::face_words(g, c, face, t, y, d, w, h, &no.to_string(), Matte, col, 0.2, 0.0);
}

/// A thin course around `ring` from `y0` to `y1`, `proud` of it: its face,
/// its top and its underside (`outer` is the ring grown by `proud`).
fn course(g: &mut Geometry, c: &Ctx, s: Surface, ring: &[Vec2], outer: &[Vec2], y0: f32, y1: f32, col: [f32; 3]) {
    let f = &c.frame;
    if ring.len() != outer.len() || ring.len() < 3 {
        return;
    }
    band(g, f, s, outer, outer, y0, y1, col);
    let (a0, b0, a1, b1) = (f.poly3(ring, y0), f.poly3(outer, y0), f.poly3(ring, y1), f.poly3(outer, y1));
    let m = g.part(s);
    for i in 0..ring.len() {
        let j = (i + 1) % ring.len();
        m.quad_facing([a1[i], a1[j], b1[j], b1[i]], Vec3::Y, rgba(col));
        m.quad_facing([a0[i], a0[j], b0[j], b0[i]], -Vec3::Y, rgba(mul(col, 0.7)));
    }
}

/// A pipe up a wall from `y0` to `y1`, near detail.
fn riser(g: &mut Geometry, c: &Ctx, face: &super::Face, t: f32, y0: f32, y1: f32, r: f32, col: [f32; 3]) {
    if y1 - y0 > 0.5 {
        super::hk::wall_box(g, c, Metal, face, t, (y0 + y1) * 0.5, 0.05, Vec3::new(r, y1 - y0, r), col);
    }
}

/// How dirty the money makes it: the plain estate keeps its plaster, the
/// better one its stone.
fn better(c: &Ctx) -> bool {
    c.tier != Tier::Low
}
