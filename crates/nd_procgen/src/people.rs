//! [looks] The far figure: a citizen from some forty meters on, and the key
//! that says how anyone looks, near or far.
//!
//! A figure is keyed by a small quantized [`PersonKey`] so the renderer can
//! share one mesh between everyone who looks alike and cache the rest; size
//! (a child, a tall adult) is not in the key, it is the entity's scale
//! ([`Appearance::stature`]).
//!
//! [r45-people] The figure itself is [`crate::person`]'s, at its far level
//! and posed for good: the same body in the same clothes as close by.
//!
//! Every vertex's UV points at one cell of a small palette texture
//! ([`emissive_palette`]) that the renderer uses as the emissive map of the
//! one shared material. People point at black (at night clothes are as dark
//! as the street light leaves them); a firefighter's stripes shine.

use crate::MeshData;
use glam::Vec3;
use nd_sim::buildings::Tier;
use nd_sim::citizens::ADULT_AGE;
use nd_sim::looks::{linear, skin_srgb, Appearance, Build, HairColor, HairStyle, Outfit, ShownHair, COLORS};
use crate::person::{self, Act, Doing, Level, Look};

/// Skin tones a figure is quantised to.
pub const SKIN_STEPS: u8 = 10;
/// Triangle budget for a figure on foot or seated.
pub const MAX_TRIS: usize = 200;
/// A rider's bike has round 16-sided wheels and a tube frame.
pub const MAX_RIDER_TRIS: usize = 500;
/// Segments around a bike wheel's tire.
pub const WHEEL_SIDES: usize = 16;
/// A visitor carries a backpack as well.
pub const MAX_TOURIST_TRIS: usize = 220;

/// Everything a figure's mesh depends on, quantised. Ordered, so the
/// figure cache evicts and lends in the same order every run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PersonKey {
    pub style: u8,
    pub outfit: u8,
    pub build: u8,
    /// A child's proportions (bigger head).
    pub child: bool,
    pub skin: u8,
    /// `0..6` natural (`HairColor::ALL`), 6 grey, 7 white, `8 + i` dyed `COLORS[i]`.
    pub hair: u8,
    pub fav: [u8; 2],
    /// Wear of the clothes by class: 0 worn, 1 everyday, 2 crisp.
    pub wear: u8,
    /// On a bike.
    pub ride: bool,
    /// [tourism] A visitor: a backpack and a camera on the strap.
    pub tourist: bool,
    /// [K18] Sitting: 0 standing (or riding), [`SIT_BENCH`] on a bench or
    /// a seat, [`SIT_GROUND`] on the pavement or the kerb, knees up.
    pub sit: u8,
    /// [sc-people] A rider's bike: its scale inside the figure in 1/40ths
    /// ([`bike_fit`]), so it is drawn at its real size whatever the
    /// rider's stature; 0 (not riding, and old keys) is 1.
    pub bike: u8,
    /// [r45-people] Drawn on the source's female shapes, else on its male
    /// ones: picked for the drawing alone ([`womanly`]). The game knows no
    /// sex and shows none.
    pub woman: bool,
    /// [r45-people] The age the body is drawn at, in the steps of
    /// [`YEARS`]; 0 is a grown-up of 30, or a child of 8.
    pub years: u8,
}

/// [r45-people] The ages a body is drawn at.
pub const YEARS: [u8; 14] = [3, 5, 7, 9, 11, 14, 17, 23, 31, 41, 51, 61, 71, 82];

impl PersonKey {
    /// The years its body is drawn at.
    pub fn drawn_years(&self) -> u8 {
        match self.years {
            0 if self.child => 8,
            0 => 30,
            y => y,
        }
    }
}

/// [r45-people] Which of the source's two kinds of shape someone is drawn
/// on. Their height says most of it: `nd_sim::looks` draws grown-ups from
/// women's and men's heights pooled (means 159.5 and 171.3 cm, 7 cm within
/// each), so the odds at a height are those two curves against each other.
/// Hair and clothes say some, chance (their own, always the same) the rest.
pub fn womanly(look: &Appearance, age: u8) -> bool {
    let grown = if nd_sim::looks::child_figure(age) { 0.0 } else { (nd_sim::looks::ADULT_MEAN_M - look.adult_height_m()) * 24.0 };
    let hair = match look.style {
        HairStyle::Bun => 2.6,
        HairStyle::Long => 2.0,
        HairStyle::Short => -0.8,
        HairStyle::Buzz => -2.2,
        HairStyle::Bald => -4.0,
        HairStyle::Mohawk => -0.6,
        HairStyle::Afro => 0.0,
    };
    let dress = if look.outfit == Outfit::Dress { 3.0 } else { -0.3 };
    let h = crate::hash::hash2(u64::from(look.height.to_bits()) << 32 | u64::from(look.genes.skin.to_bits()), 0x7368_6170 ^ u64::from(look.grey_at));
    let u = ((h % 65_536) as f32 + 0.5) / 65_536.0;
    grown + hair + dress + (u / (1.0 - u)).ln() > 0.0
}

/// [sc-people] Outside diameter of the modelled bike wheel at scale 1,
/// metres (a 0.34 m tyre radius).
pub const MODEL_WHEEL_M: f32 = 0.68;

/// [sc-people] Outside diameter of the wheels under a rider this tall,
/// metres: the ISO 5775 bead-seat diameter plus twice the tyre. Grown-ups'
/// bikes (every grown-up's, and children grown out of 24"): 622 mm (700C) with a 28-35 mm
/// tyre 0.68-0.69 m, 584 (27.5") or 559 (26") with a 2" MTB tyre 0.66-0.68,
/// so 0.66-0.70 m. Children ride smaller wheels by height (makers' size
/// charts: Halfords 127-135 cm 20"-24", 136-144 cm 24"-26"; Tredz 112-125
/// cm 16", 125-136 cm 20", 136+ cm 24"): 24" is BSD 507 + 2 x 1.95" tyre
/// = 0.61 m, 20" 406 + 2 x 1.95" = 0.51 m, 16" 305 + 2 x 2.125" = 0.41 m.
pub fn bike_wheel_m(height_m: f32, age: u8) -> f32 {
    if age >= ADULT_AGE || height_m >= 1.45 {
        MODEL_WHEEL_M
    } else if height_m >= 1.36 {
        0.61
    } else if height_m >= 1.25 {
        0.51
    } else {
        0.41
    }
}

/// [sc-people] [`PersonKey::bike`] for a rider this tall drawn at this
/// stature: the bike's wheel over the modelled wheel at the rider's scale,
/// in 1/40ths (within 1.3% of the real wheel).
pub fn bike_fit(height_m: f32, age: u8, stature: f32) -> u8 {
    (bike_wheel_m(height_m, age) / (MODEL_WHEEL_M * stature.max(0.1)) * 40.0).round().clamp(1.0, 255.0) as u8
}

/// [sc-people] The scale of the bike inside a rider's figure (1 for keys
/// with no fit).
pub fn bike_scale(k: &PersonKey) -> f32 {
    if k.bike == 0 {
        1.0
    } else {
        k.bike as f32 / 40.0
    }
}

/// [r19-flagsR] (Harvey's flag FL11: people on the beach fully dressed)
/// [`PersonKey::outfit`] for swimwear: bare arms and legs, the torso in a
/// swimsuit of their favourite colour. Not one of the sim's outfits (the
/// renderer sets it for people on a beach).
pub const OUTFIT_SWIM: u8 = 64;

/// [`PersonKey::sit`]: on a bench, the seat 0.46 m up.
pub const SIT_BENCH: u8 = 1;
/// [`PersonKey::sit`]: on the ground (the kerb, the pavement), knees up.
pub const SIT_GROUND: u8 = 2;
/// Seat height of a bench figure, metres.
pub const BENCH_SEAT: f32 = 0.46;

/// The silhouette part of a key: the same shape in other colours.
pub fn shape_of(k: &PersonKey) -> (u8, u8, u8, bool, bool, u8) {
    (k.style, k.outfit, k.build, k.child, k.ride, k.sit)
}

pub fn person_key(look: &Appearance, age: u8, class: Tier, ride: bool) -> PersonKey {
    let hair = match look.shown_hair(age) {
        ShownHair::Natural(c) => HairColor::ALL.iter().position(|h| *h == c).unwrap_or(0) as u8,
        ShownHair::Grey => 6,
        ShownHair::White => 7,
        ShownHair::Dyed(i) => 8 + i.min(COLORS.len() as u8 - 1),
    };
    PersonKey {
        style: look.style.index(),
        outfit: look.outfit.index(),
        build: match look.build {
            Build::Slim => 0,
            Build::Average => 1,
            Build::Broad => 2,
        },
        child: nd_sim::looks::child_figure(age),
        skin: ((look.genes.skin.clamp(0.0, 1.0) * SKIN_STEPS as f32) as u8).min(SKIN_STEPS - 1),
        hair,
        fav: look.fav.map(|f| f.min(COLORS.len() as u8 - 1)),
        wear: if age < ADULT_AGE {
            1
        } else {
            match class {
                Tier::Low => 0,
                Tier::Mid => 1,
                Tier::High => 2,
            }
        },
        ride,
        tourist: false,
        sit: 0,
        bike: if ride { bike_fit(look.height_m(age), age, look.stature(age)) } else { 0 },
        woman: womanly(look, age),
        years: YEARS.iter().copied().min_by_key(|y| y.abs_diff(age)).unwrap_or(0),
    }
}

/// [tourism] A visitor's figure: their look with a backpack and camera.
pub fn tourist_key(look: &Appearance, age: u8, class: Tier) -> PersonKey {
    PersonKey { tourist: true, ..person_key(look, age, class, false) }
}

// ── the emissive palette ───────────────────────────────────────────────────

/// Cells in the emissive palette: black, each colour bright, each dim.
pub const EMISSIVE_CELLS: usize = 1 + 2 * COLORS.len();
const DIM: f32 = 0.11;

pub(crate) fn bright_cell(i: u8) -> usize {
    1 + i as usize
}

pub(crate) fn dim_cell(i: u8) -> usize {
    1 + COLORS.len() + i as usize
}

pub(crate) fn cell_uv(cell: usize) -> [f32; 2] {
    [(cell as f32 + 0.5) / EMISSIVE_CELLS as f32, 0.5]
}

/// The emissive palette, linear RGB, one entry per cell: what each cell
/// glows at full night strength. Bright cells are the colour pushed to full
/// intensity (black and greys become a soft white), so even a navy trim
/// reads after dark.
pub fn emissive_palette() -> Vec<[f32; 3]> {
    let mut out = vec![[0.0; 3]; EMISSIVE_CELLS];
    for (i, sw) in COLORS.iter().enumerate() {
        let c = linear(sw.srgb);
        let m = c[0].max(c[1]).max(c[2]);
        let bright = if m < 0.05 {
            [0.55, 0.57, 0.6]
        } else {
            let k = 1.0 / m;
            [c[0] * k, c[1] * k, c[2] * k]
        };
        out[bright_cell(i as u8)] = bright;
        out[dim_cell(i as u8)] = bright.map(|v| v * DIM);
    }
    out
}

// ── the figure ─────────────────────────────────────────────────────────────

use crate::color::rgba;

/// A key's hair colour, linear: natural shades 0..=5, grey 6, white 7,
/// 8 and up dyed in `COLORS` (the near figure's too).
pub(crate) fn hair_rgb(k: &PersonKey) -> [f32; 3] {
    match k.hair {
        h @ 0..=5 => linear(HairColor::ALL[h as usize].srgb()),
        6 => linear(ShownHair::Grey.srgb()),
        7 => linear(ShownHair::White.srgb()),
        d => linear(COLORS[(d - 8) as usize].srgb),
    }
}

/// Clothes by wear: worn ones faded and a little dark.
pub(crate) fn worn(c: [f32; 3], wear: u8) -> [f32; 3] {
    match wear {
        0 => {
            let l = c[0] * 0.3 + c[1] * 0.55 + c[2] * 0.15;
            c.map(|v| (v + (l - v) * 0.35) * 0.8)
        }
        _ => c,
    }
}

struct Builder<'a> {
    m: &'a mut MeshData,
}

impl Builder<'_> {
    /// An axis-aligned box from `lo` to `hi`, its UVs on `cell`. `bottom`
    /// keeps the underside (things seen from below: arms, hair, a hood).
    fn part(&mut self, lo: Vec3, hi: Vec3, color: [f32; 3], cell: usize, bottom: bool) {
        let v0 = self.m.positions.len();
        let (c, s) = ((lo + hi) * 0.5, hi - lo);
        if bottom {
            self.m.boxed(c, s, 0.0, rgba(color));
        } else {
            self.m.boxed_open(c, s, 0.0, rgba(color));
        }
        self.paint(v0, cell);
    }

    /// A round tube from `a` to `b` (four sides, open ends: too thin for
    /// anyone to see in), its UVs on `cell`.
    fn tube(&mut self, a: Vec3, b: Vec3, r: f32, color: [f32; 3], cell: usize) {
        let v0 = self.m.positions.len();
        self.m.tube_capped(a, b, r, 4, false, false, rgba(color));
        self.paint(v0, cell);
    }

    /// A bike wheel in the XY plane centred on `c`: a tyre ring of
    /// `WHEEL_SIDES` segments (both flat faces and the tread) from radius
    /// `inner` to `outer`, `half_w` either side of z = `c.z`, and three
    /// thin spokes across the hub, seen from both sides.
    fn wheel(&mut self, c: Vec3, outer: f32, inner: f32, half_w: f32, color: [f32; 3]) {
        let v0 = self.m.positions.len();
        let col = rgba(color);
        let at = |i: usize, r: f32, z: f32| {
            let t = i as f32 / WHEEL_SIDES as f32 * std::f32::consts::TAU;
            Vec3::new(c.x + t.cos() * r, c.y + t.sin() * r, c.z + z)
        };
        for i in 0..WHEEL_SIDES {
            let j = i + 1;
            let mid = (i as f32 + 0.5) / WHEEL_SIDES as f32 * std::f32::consts::TAU;
            let radial = Vec3::new(mid.cos(), mid.sin(), 0.0);
            for s in [-1.0f32, 1.0] {
                let z = s * half_w;
                self.m.quad_facing([at(i, inner, z), at(j, inner, z), at(j, outer, z), at(i, outer, z)], Vec3::Z * s, col);
            }
            self.m.quad_facing([at(i, outer, -half_w), at(j, outer, -half_w), at(j, outer, half_w), at(i, outer, half_w)], radial, col);
        }
        for k in 0..3 {
            let t = k as f32 / 3.0 * std::f32::consts::PI + 0.3;
            let (d, w) = (Vec3::new(t.cos(), t.sin(), 0.0) * inner, Vec3::new(-t.sin(), t.cos(), 0.0) * 0.008);
            for s in [-1.0f32, 1.0] {
                let z = Vec3::Z * (s * 0.006);
                self.m.quad_facing([c - d - w + z, c + d - w + z, c + d + w + z, c - d + w + z], Vec3::Z * s, col);
            }
        }
        self.paint(v0, 0);
    }

    fn paint(&mut self, from: usize, cell: usize) {
        let uv = cell_uv(cell);
        for u in &mut self.m.uvs[from..] {
            *u = uv;
        }
    }
}

/// The far figure for `k`, standing, sitting or riding at the origin facing
/// +X: its crown as high as `nd_sim::looks` has it, scaled by the citizen's
/// stature.
pub fn person_mesh(k: &PersonKey) -> MeshData {
    let look = Look::of(k, None);
    let mut m = look.mesh(Level::Far);
    // The material here knows nothing of the sky each vertex sees: half of
    // it goes into the color.
    for c in &mut m.colors {
        let k = 0.5 + 0.5 * c[3];
        *c = [c[0] * k, c[1] * k, c[2] * k, 1.0];
    }
    // On their feet: a short step, one foot ahead, some the left and some the
    // right, which reads as standing and as walking.
    let h = crate::hash::hash2(u64::from(k.skin) << 24 | u64::from(k.hair) << 16 | u64::from(k.fav[0]) << 8 | u64::from(k.fav[1]), 0x6661_725F);
    let act = Act {
        doing: match k {
            k if k.ride => Doing::Ride,
            k if k.sit == SIT_BENCH => Doing::Bench,
            k if k.sit == SIT_GROUND => Doing::Ground,
            _ => Doing::Up,
        },
        pace: 0.35,
        phase: [0.10, 0.60, 0.16, 0.66][(h % 4) as usize],
        seed: (h >> 8) as u32,
        bike: bike_scale(k),
        ..Act::default()
    };
    person::pose::bake(&mut m, &person::pose::bones(&look.rig, &act));
    let mut b = Builder { m: &mut m };
    b.paint(0, 0);
    if k.tourist {
        // A visitor's pack in a loud outdoor color: what marks them from
        // above.
        const PACKS: [[f32; 3]; 5] = [[0.50, 0.14, 0.03], [0.50, 0.33, 0.04], [0.03, 0.20, 0.32], [0.36, 0.04, 0.05], [0.09, 0.27, 0.12]];
        let pack = PACKS[(k.fav[0] as usize + k.skin as usize) % PACKS.len()];
        b.part(Vec3::new(-0.31, 0.94, -0.165), Vec3::new(-0.12, 1.42, 0.165), pack, 0, true);
    }
    if k.ride {
        far_bike(&mut b, k, look.accent);
    }
    m
}

/// The bike under a far rider: round wheels (a 16-sided tire ring with three
/// spokes across), a diamond frame of round tubes, a saddle, a stem and bars
/// ([round-wheels], [sc-people]: a 1.06 m wheelbase and 0.68 m wheels at
/// scale 1, both at the bike's own scale, [`bike_scale`]; the saddle, bars
/// and cranks where the rider reaches them, as [`person::pose`] has them).
fn far_bike(b: &mut Builder, k: &PersonKey, paint: [f32; 3]) {
    let dark = [0.03, 0.03, 0.035];
    let steel = [0.35, 0.36, 0.4];
    let f = bike_scale(k);
    for x in [-0.53f32 * f, 0.53 * f] {
        b.wheel(Vec3::new(x, 0.34 * f, 0.0), 0.34 * f, 0.29 * f, 0.028, dark);
    }
    let (rear, front) = (Vec3::new(-0.53 * f, 0.34 * f, 0.0), Vec3::new(0.53 * f, 0.34 * f, 0.0));
    let bb = person::pose::BIKE_BRACKET;
    let seat = Vec3::new(-0.15, 0.86, 0.0);
    let head_top = Vec3::new(0.36, 0.98, 0.0);
    let head_low = Vec3::new(0.41, 0.8, 0.0);
    for (a, c) in [(bb, seat), (seat, head_top), (bb, head_low), (head_top, head_low), (bb, rear), (seat - Vec3::new(0.0, 0.05, 0.0), rear)] {
        b.tube(a, c, 0.022, paint, 0);
    }
    // Fork, stem and the bars across.
    let g = person::pose::BIKE_GRIP;
    b.tube(head_low, front, 0.018, steel, 0);
    b.tube(head_top, Vec3::new(0.37, g.y, 0.0), 0.02, steel, 0);
    b.tube(Vec3::new(g.x + 0.03, g.y, -g.z - 0.03), Vec3::new(g.x + 0.03, g.y, g.z + 0.03), 0.018, dark, 0);
    b.part(Vec3::new(-0.28, 0.90, -0.06), Vec3::new(-0.04, 0.95, 0.06), dark, 0, true);
}

// ── [fire-scene] firefighters ──────────────────────────────────────────────

/// What a firefighter on scene is doing with their arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FirePose {
    /// Walking or standing by: arms at the sides.
    Stand,
    /// On a hose line or the ladder's nozzle: both hands forward on the
    /// branch pipe, braced.
    Nozzle,
    /// At the pump panel: one hand on the levers.
    Pump,
}

impl FirePose {
    pub const ALL: [FirePose; 3] = [FirePose::Stand, FirePose::Nozzle, FirePose::Pump];
}

/// Most triangles a firefighter takes (a few on screen at a time, so
/// richer than a passer-by).
pub const MAX_FIREFIGHTER_TRIS: usize = 280;

/// A firefighter in turnout gear: a dark coat and trousers banded with
/// reflective stripes (lit at night, on the acid-green trim cell), boots, a
/// breathing-air cylinder on the back and a yellow helmet with a brim. At
/// the origin facing +X, about 1.85 m tall: scale it by stature. `skin` is
/// a step of `SKIN_STEPS`.
pub fn firefighter_mesh(skin: u8, pose: FirePose) -> MeshData {
    let mut m = MeshData::default();
    let mut b = Builder { m: &mut m };
    let skin = linear(skin_srgb((skin.min(SKIN_STEPS - 1) as f32 + 0.5) / SKIN_STEPS as f32));
    let coat = [0.03, 0.032, 0.036];
    let coat_cell = dim_cell(9);
    let stripe = [0.75, 0.95, 0.08];
    // Acid green: the stripes glow at night like the real retroreflectors.
    let stripe_cell = bright_cell(5);
    let silver = [0.6, 0.62, 0.65];
    let boots = [0.012, 0.012, 0.014];
    let helmet = [0.95, 0.68, 0.04];
    let (tw, td) = (0.5, 0.3);
    let hip = 0.84;
    let top = 1.46;
    // Legs, boots and the trouser stripe.
    for s in [-1.0f32, 1.0] {
        let z = s * 0.1;
        let lean = if pose == FirePose::Nozzle { s * 0.06 } else { 0.0 };
        b.part(Vec3::new(-0.09 + lean, 0.16, z - 0.085), Vec3::new(0.09 + lean, hip, z + 0.085), coat, coat_cell, false);
        b.part(Vec3::new(-0.1 + lean, 0.0, z - 0.09), Vec3::new(0.13 + lean, 0.18, z + 0.09), boots, 0, false);
        b.part(Vec3::new(-0.095 + lean, 0.3, z - 0.09), Vec3::new(0.095 + lean, 0.36, z + 0.09), stripe, stripe_cell, false);
    }
    // The coat: long, over the hips.
    b.part(Vec3::new(-td / 2.0, 0.62, -tw / 2.0), Vec3::new(td / 2.0, top, tw / 2.0), coat, coat_cell, true);
    // Stripes round the hem and the chest, silver between yellow.
    let band = |b: &mut Builder, y0: f32, y1: f32, c: [f32; 3], cell: usize| b.part(Vec3::new(-td / 2.0 - 0.012, y0, -tw / 2.0 - 0.012), Vec3::new(td / 2.0 + 0.012, y1, tw / 2.0 + 0.012), c, cell, false);
    band(&mut b, 0.68, 0.75, stripe, stripe_cell);
    band(&mut b, 0.75, 0.78, silver, stripe_cell);
    band(&mut b, 1.17, 1.24, stripe, stripe_cell);
    // The air cylinder on the back.
    b.part(Vec3::new(-td / 2.0 - 0.17, 0.92, -0.09), Vec3::new(-td / 2.0, 1.42, 0.09), silver, 0, true);
    // Arms, by what they are doing; cuffs striped.
    for s in [-1.0f32, 1.0] {
        let z = s * (tw / 2.0 + 0.06);
        let forward = match pose {
            FirePose::Stand => false,
            FirePose::Nozzle => true,
            FirePose::Pump => s > 0.0,
        };
        if forward {
            // Upper arm down, forearm out in front at chest height.
            b.part(Vec3::new(-0.06, 1.1, z - 0.06), Vec3::new(0.08, top - 0.02, z + 0.06), coat, coat_cell, true);
            let zf = if pose == FirePose::Nozzle { z * 0.55 } else { z };
            b.part(Vec3::new(0.0, 1.06, zf - 0.06), Vec3::new(0.52, 1.18, zf + 0.06), coat, coat_cell, true);
            b.part(Vec3::new(0.4, 1.05, zf - 0.065), Vec3::new(0.46, 1.19, zf + 0.065), stripe, stripe_cell, false);
        } else {
            b.part(Vec3::new(-0.065, 0.78, z - 0.06), Vec3::new(0.065, top - 0.02, z + 0.06), coat, coat_cell, true);
            b.part(Vec3::new(-0.07, 0.84, z - 0.065), Vec3::new(0.07, 0.9, z + 0.065), stripe, stripe_cell, false);
        }
    }
    if pose == FirePose::Nozzle {
        // The branch pipe in the hands, and the hose falling away behind.
        b.part(Vec3::new(0.3, 1.08, -0.045), Vec3::new(0.95, 1.17, 0.045), silver, 0, true);
        b.part(Vec3::new(-0.1, 1.06, -0.06), Vec3::new(0.32, 1.16, 0.06), [0.75, 0.55, 0.12], 0, true);
    }
    // Collar up, head, then the helmet with its brim and a reflective band.
    b.part(Vec3::new(-td / 2.0, top - 0.04, -0.17), Vec3::new(td / 2.0 - 0.04, top + 0.08, 0.17), coat, coat_cell, false);
    let hb = top + 0.03;
    b.part(Vec3::new(-0.12, hb, -0.11), Vec3::new(0.12, hb + 0.25, 0.11), skin, 0, false);
    b.part(Vec3::new(-0.2, hb + 0.17, -0.18), Vec3::new(0.22, hb + 0.2, 0.18), helmet, 0, true);
    b.part(Vec3::new(-0.15, hb + 0.2, -0.14), Vec3::new(0.15, hb + 0.37, 0.14), helmet, 0, true);
    b.part(Vec3::new(-0.155, hb + 0.24, -0.145), Vec3::new(0.155, hb + 0.28, 0.145), silver, stripe_cell, false);
    m
}

// ── the figure cache ───────────────────────────────────────────────────────

/// Figures (meshes, or anything a renderer makes of one) by look, bounded
/// at `cap`. A look used this frame (`touch`, `get_or_build`) is never
/// evicted; when the cache is full of looks on screen, a newcomer borrows a
/// cached figure of the same silhouette (or gets none) instead of growing it.
pub struct FigureCache<H> {
    cap: usize,
    /// In key order (not a `HashMap`'s), so which look is evicted among
    /// equally old ones and which figure a newcomer borrows are the same
    /// every run.
    entries: std::collections::BTreeMap<PersonKey, (H, u64)>,
    frame: u64,
    /// What each silhouette borrowed this frame, so borrowers agree.
    lent: std::collections::BTreeMap<(u8, u8, u8, bool, bool, u8), Option<H>>,
    /// Figures built over the run.
    pub built: usize,
    /// Figures borrowed this frame.
    pub borrowed: usize,
    /// [r6-perf] Every cached look was used this frame (found by a scan
    /// for one to evict that came up empty): nothing is evicted again until
    /// the next frame, since a look only ever becomes current. With more
    /// looks outdoors than the cap (Harvey's day-65 city: 7,500 against
    /// 1,024) every newcomer scanned the whole cache, 15 ms a frame.
    full_frame: u64,
}

impl<H: Clone> FigureCache<H> {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), entries: Default::default(), frame: 0, lent: Default::default(), built: 0, borrowed: 0, full_frame: u64::MAX }
    }

    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.borrowed = 0;
        self.lent.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, key: &PersonKey) -> bool {
        self.entries.contains_key(key)
    }

    /// Give the looks on screen (each once, the nearest first) their places,
    /// as many as there are: those cached keep theirs, and those returned are
    /// to be built, each with a place waiting for it in `get_or_build`.
    pub fn claim(&mut self, looks: &[PersonKey]) -> Vec<PersonKey> {
        let frame = self.frame;
        let mut room = self.cap.saturating_sub(self.entries.values().filter(|e| e.1 >= frame).count());
        let mut missing = Vec::new();
        for k in looks {
            match self.entries.get_mut(k) {
                Some(e) if e.1 >= frame => continue,
                _ if room == 0 => break,
                Some(e) => e.1 = frame,
                None => missing.push(*k),
            }
            room -= 1;
        }
        missing
    }

    /// Mark a look as on screen this frame.
    pub fn touch(&mut self, key: &PersonKey) {
        if let Some(e) = self.entries.get_mut(key) {
            e.1 = self.frame;
        }
    }

    pub fn get_or_build(&mut self, key: PersonKey, build: impl FnOnce(&PersonKey) -> H) -> Option<H> {
        let frame = self.frame;
        if let Some(e) = self.entries.get_mut(&key) {
            e.1 = frame;
            return Some(e.0.clone());
        }
        if self.entries.len() >= self.cap {
            let oldest = if self.full_frame == frame { None } else { self.entries.iter().filter(|(_, e)| e.1 < frame).min_by_key(|(_, e)| e.1).map(|(k, _)| *k) };
            if oldest.is_none() {
                self.full_frame = frame;
            }
            match oldest {
                Some(k) => {
                    self.entries.remove(&k);
                }
                None => {
                    self.borrowed += 1;
                    let shape = shape_of(&key);
                    let entries = &self.entries;
                    return self.lent.entry(shape).or_insert_with(|| entries.iter().find(|(k, _)| shape_of(k) == shape).map(|(_, e)| e.0.clone())).clone();
                }
            }
        }
        let h = build(&key);
        self.built += 1;
        self.entries.insert(key, (h.clone(), frame));
        Some(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_key() -> impl Iterator<Item = PersonKey> {
        let mut out = Vec::new();
        for style in 0..HairStyle::ALL.len() as u8 {
            for outfit in 0..Outfit::ALL.len() as u8 {
                for build in 0..3 {
                    for (child, ride, tourist) in [(false, false, false), (true, false, false), (false, true, false), (true, true, false), (false, false, true)] {
                        for (hair, fav, wear) in [(0u8, [0u8, 8u8], 0u8), (7, [10, 11], 1), (8 + 4, [5, 3], 2)] {
                            let years = if child { YEARS[(style as usize + build as usize) % 5] } else { YEARS[5 + (style + outfit + build * 3 + wear) as usize % 9] };
                            let k = PersonKey { style, outfit, build, child, skin: (style * 3 + outfit) % SKIN_STEPS, hair, fav, wear, ride, tourist, sit: 0, bike: 0, woman: (style + outfit + build) % 2 == 0, years };
                            out.push(k);
                            if !ride && !tourist {
                                out.extend([SIT_BENCH, SIT_GROUND].map(|sit| PersonKey { sit, ..k }));
                            }
                        }
                    }
                }
            }
        }
        out.into_iter()
    }

    #[test]
    fn figures_are_finite_and_within_budget() {
        for k in every_key() {
            let m = person_mesh(&k);
            let tris = m.indices.len() / 3;
            let budget = if k.ride { MAX_RIDER_TRIS } else if k.tourist { MAX_TOURIST_TRIS } else { MAX_TRIS };
            assert!(tris > 20 && tris <= budget, "{k:?}: {tris} triangles");
            assert_eq!(m.uvs.len(), m.positions.len());
            assert_eq!(m.colors.len(), m.positions.len());
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
            for p in &m.positions {
                assert!(p.iter().all(|v| v.is_finite()));
                // (Someone on the ground sits on the hem of their sweater or skirt.)
                assert!(p[1] >= if k.sit == SIT_GROUND { -0.14 } else { -0.02 } && p[1] < 2.2, "{k:?}: {p:?}");
            }
            assert!(m.colors.iter().flatten().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
            for uv in &m.uvs {
                assert!(uv[0] > 0.0 && uv[0] < 1.0);
            }
        }
    }

    /// [K18] Seated figures sit at their seat with their feet on the
    /// ground, full size (not a standing figure squashed into the ground).
    #[test]
    fn seated_figures_sit_on_their_seat_above_the_ground() {
        for k in every_key().filter(|k| k.sit != 0) {
            let m = person_mesh(&k);
            let ys: Vec<f32> = m.positions.iter().map(|p| p[1]).collect();
            let (lo, hi) = (ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
            assert!(lo >= if k.sit == SIT_GROUND { -0.14 } else { -0.02 } && lo < 0.1, "{k:?}: feet at {lo}");
            let seat = if k.sit == SIT_BENCH { BENCH_SEAT } else { 0.0 };
            let want = seat + if k.child { 0.95 } else { 0.9 };
            assert!(hi > want * 0.85 && hi < want + 0.35, "{k:?}: head top {hi} (seat {seat})");
        }
    }

    #[test]
    fn bike_wheels_are_round() {
        // [round-wheels] A box wheel touched the ground along its whole
        // width; a round one only right under the axle.
        for k in every_key().filter(|k| k.ride) {
            let m = person_mesh(&k);
            for p in m.positions.iter().filter(|p| p[1] < 0.02) {
                let off = (p[0].abs() - 0.53).abs();
                assert!(off < 0.07, "{k:?}: ground contact at {p:?}");
            }
            let rim = m.positions.iter().filter(|p| ((p[0].abs() - 0.53).hypot(p[1] - 0.34) - 0.34).abs() < 1e-3).count();
            assert!(rim >= 2 * WHEEL_SIDES * 4, "{k:?}: only {rim} rim vertices");
        }
    }

    #[test]
    fn firefighters_are_finite_lit_and_within_budget() {
        for skin in 0..SKIN_STEPS {
            for pose in FirePose::ALL {
                let m = firefighter_mesh(skin, pose);
                let tris = m.indices.len() / 3;
                assert!(tris > 40 && tris <= MAX_FIREFIGHTER_TRIS, "{pose:?}: {tris} triangles");
                assert_eq!(m.uvs.len(), m.positions.len());
                assert!(m.positions.iter().flatten().all(|v| v.is_finite()));
                let top = m.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
                assert!((1.8..2.0).contains(&top), "{top}");
                let lit = m.uvs.iter().filter(|uv| (uv[0] * EMISSIVE_CELLS as f32) as usize == bright_cell(5)).count();
                assert!(lit > 0, "the stripes glow");
            }
        }
    }

    /// [sc-people] The figures' crown (a bald head's top) is where
    /// `nd_sim::looks` takes it to be when it scales them to a citizen's
    /// height in meters (a figure on its feet is a little lower: knees
    /// bend), and they are realistically wide.
    #[test]
    fn the_crown_is_where_the_looks_scale_it_from() {
        use nd_sim::looks::{CHILD_FIGURE_CROWN_M, FIGURE_CROWN_M};
        let bald = HairStyle::ALL.iter().position(|s| *s == HairStyle::Bald).unwrap() as u8;
        for (child, want) in [(false, FIGURE_CROWN_M), (true, CHILD_FIGURE_CROWN_M)] {
            for (build, woman) in [(0, false), (1, false), (2, false), (0, true), (1, true), (2, true)] {
                let k = PersonKey { style: bald, build, child, woman, skin: 3, fav: [0, 1], wear: 1, ..PersonKey::default() };
                let look = Look::of(&k, None);
                let m = look.mesh(Level::Far);
                let top = m.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
                assert!((top - want).abs() < 0.015, "child {child}: crown {top}, looks has {want}");
                // Over the arms at the shoulders, scaled to an average
                // grown-up (1.654 m): Bodyspace bideltoid 0.395-0.465 m,
                // p99 men about 0.53 m, and the clothes over it.
                let shoulder = look.rig.side(0, nd_people::bone::UPPER_ARM).y;
                let wide = person_mesh(&k).positions.iter().filter(|p| (p[1] - shoulder).abs() < 0.12 * want / FIGURE_CROWN_M).map(|p| p[2].abs()).fold(0.0, f32::max) * 2.0 * 1.654 / FIGURE_CROWN_M;
                assert!((0.34..0.58).contains(&wide), "build {build} child {child} woman {woman}: {wide} m over the arms");
            }
        }
    }

    /// [sc-people] The figure actually drawn (the child mesh under
    /// `CHILD_FIGURE_AGE`, the adult one from it) times the stature puts the
    /// crown at the citizen's height in meters, far and near, at every age
    /// either side of the switch (it was 3.7% short at 12-17), less what
    /// knees bend on the way.
    #[test]
    fn the_drawn_crown_is_the_citizens_height() {
        use crate::people_near::{Carry, NearExtras, NearKey};
        let top = |m: &MeshData| m.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
        let mut seen = 0;
        for seed in [1u64, 77, 4242, 0x9E37_79B9] {
            for age in [5u8, 11, 12, 15, 17, 18, 40, 70] {
                let mut look = Appearance::of_seed(seed, age, Tier::Mid);
                look.style = HairStyle::Bald;
                let k = person_key(&look, age, Tier::Mid, false);
                assert_eq!(k.child, age < 12, "age {age}");
                if person::Look::of(&k, Some(0)).parts().iter().any(|p| matches!(*p, "cap" | "beanie")) {
                    continue; // A hat's crown is over its wearer's.
                }
                seen += 1;
                let want = look.height_m(age);
                let far = top(&person_mesh(&k)) * look.stature(age);
                assert!((-0.05..0.015).contains(&(far - want)), "seed {seed} age {age}: far crown {far:.3} m, height {want:.3} m");
                let plain = NearExtras { carry: Carry::None, umbrella: false, hood_up: false, old: false };
                let near = top(&person::posed(&NearKey { base: k, extras: plain, face: 0 }, Level::Near, &Act::default())) * look.stature(age);
                assert!((-0.035..0.015).contains(&(near - want)), "seed {seed} age {age}: near crown {near:.3} m, height {want:.3} m");
            }
        }
        assert!(seen > 24, "bare heads: {seen}");
    }

    /// [sc-people] A rider's bike is drawn at its real size whatever the
    /// rider's stature: grown-ups' wheels 0.66-0.70 m (ISO 5775), children's
    /// the size for their height (`bike_wheel_m`), far and near.
    #[test]
    fn a_riders_wheels_are_real_whatever_their_height() {
        use crate::people_near::{Carry, NearExtras, NearKey};
        let mut seen_adult = (f32::MAX, f32::MIN);
        for seed in 0..60u64 {
            for age in [7u8, 10, 13, 16, 18, 30, 50, 70, 85] {
                let look = Appearance::of_seed(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15), age, Tier::Mid);
                let k = person_key(&look, age, Tier::Mid, true);
                let f = bike_scale(&k);
                let s = look.stature(age);
                let want = bike_wheel_m(look.height_m(age), age);
                let plain = NearExtras { carry: Carry::None, umbrella: false, hood_up: false, old: false };
                let near = NearKey { base: k, extras: plain, face: 0 };
                for (which, m) in [("far", person_mesh(&k)), ("near", person::posed(&near, Level::Near, &Act { phase: 0.0, ..person::act_of(&near, 1) }))] {
                    // The rear wheel's top, straight over its axle.
                    let ax = -0.53 * f;
                    let wheel = m.positions.iter().filter(|p| (p[0] - ax).abs() < 1e-3 && p[1] > 0.4 * f).map(|p| p[1]).fold(0.0, f32::max) * s;
                    assert!((wheel / want - 1.0).abs() < 0.015, "{which} seed {seed} age {age}: wheel {wheel:.3} m, want {want:.3}");
                    if age >= 18 {
                        seen_adult = (seen_adult.0.min(wheel), seen_adult.1.max(wheel));
                        assert!((0.66..=0.70).contains(&wheel), "{which} age {age}: grown-up's wheel {wheel:.3} m");
                    }
                }
            }
        }
        assert!(seen_adult.1 - seen_adult.0 < 0.02, "the same wheel under short and tall: {seen_adult:?}");
    }

    #[test]
    fn the_figure_matches_the_old_one_in_size() {
        let k = PersonKey { build: 1, skin: 3, fav: [0, 1], wear: 1, ..PersonKey::default() };
        let m = person_mesh(&k);
        let top = m.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
        // The old box figure stood 1.75 m (plus the 0.16 m lift).
        assert!((1.7..1.9).contains(&top), "{top}");
    }

    /// [r45-people] At night clothes are as dark as the street light leaves
    /// them: nothing anyone wears gives light of its own.
    #[test]
    fn nobody_glows_in_the_dark() {
        let pal = emissive_palette();
        assert_eq!(pal.len(), EMISSIVE_CELLS);
        assert_eq!(pal[0], [0.0; 3]);
        assert!(pal.iter().flatten().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        for k in every_key().step_by(7) {
            assert!(person_mesh(&k).uvs.iter().all(|uv| (uv[0] * EMISSIVE_CELLS as f32) as usize == 0), "{k:?}");
        }
    }

    /// [r45-people] About half are drawn on each kind of shape, and their
    /// mean heights are women's and men's (`nd_sim::looks` pools 159.5 and
    /// 171.3 cm).
    #[test]
    fn half_the_grown_ups_are_drawn_as_women() {
        let (mut n, mut sum) = ([0u32; 2], [0.0f32; 2]);
        for i in 0..6000u64 {
            let look = Appearance::of_seed(i.wrapping_mul(0x9E37_79B9_7F4A_7C15), 35, Tier::Mid);
            let w = usize::from(womanly(&look, 35));
            n[w] += 1;
            sum[w] += look.adult_height_m();
        }
        let share = n[1] as f32 / 6000.0;
        let mean = [0, 1].map(|w| sum[w] / n[w] as f32);
        println!("women {share:.2}; mean heights: men {:.3} m, women {:.3} m", mean[0], mean[1]);
        assert!((0.42..0.58).contains(&share), "{share}");
        assert!((1.68..1.74).contains(&mean[0]) && (1.57..1.63).contains(&mean[1]), "{mean:?}");
    }

    #[test]
    fn a_city_needs_a_bounded_number_of_figures() {
        // 3,000 people of all ages and classes: how many distinct meshes.
        let mut keys = std::collections::HashSet::new();
        let mut shapes = std::collections::HashSet::new();
        for i in 0..3000u64 {
            let seed = i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xABCD;
            let age = (i * 37 % 88) as u8;
            let tier = Tier::ALL[(i % 3) as usize];
            let look = Appearance::of_seed(seed, age, tier);
            let k = person_key(&look, age, tier, i % 10 == 0);
            shapes.insert(shape_of(&k));
            keys.insert(k);
        }
        println!("3000 people: {} distinct figures, {} silhouettes", keys.len(), shapes.len());
        assert!(shapes.len() <= HairStyle::ALL.len() * Outfit::ALL.len() * 3 * 4);
        assert!(keys.len() <= 3000);
    }

    #[test]
    fn the_figure_cache_stays_bounded() {
        let key = |i: u32| PersonKey { style: (i % 7) as u8, outfit: (i % 6) as u8, build: (i % 3) as u8, skin: ((i / 484) % 10) as u8, hair: (i % 8) as u8, fav: [(i % 22) as u8, ((i / 22) % 22) as u8], wear: 1, ..PersonKey::default() };
        let cap = 64;
        let mut c: FigureCache<u32> = FigureCache::new(cap);
        let mut n = 0u32;
        for _ in 0..40 {
            c.begin_frame();
            for _ in 0..30 {
                n += 1;
                assert!(c.get_or_build(key(n), |_| n).is_some());
                assert!(c.len() <= cap);
            }
        }
        assert_eq!(c.len(), cap);
        assert_eq!(c.built, 1200);
        // Looks on screen this frame are never evicted: with all of them in
        // use a newcomer borrows instead of building.
        c.begin_frame();
        let on_screen: Vec<PersonKey> = c.entries.keys().copied().collect();
        for k in &on_screen {
            c.touch(k);
        }
        let built = c.built;
        let _ = c.get_or_build(key(100_000), |_| 0);
        assert_eq!(c.built, built, "nothing built while every figure is in use");
        assert_eq!(c.borrowed, 1);
        assert!(on_screen.iter().all(|k| c.contains(k)));
        // Next frame the oldest look makes room again.
        c.begin_frame();
        assert_eq!(c.get_or_build(key(100_000), |_| 7), Some(7));
        assert_eq!(c.len(), cap);
    }

    /// [r45-people] More looks on screen than places: the nearest have them,
    /// what is claimed is what gets built, and a street that stands still
    /// builds nothing.
    #[test]
    fn only_looks_that_get_a_place_are_built() {
        let key = |i: u32| PersonKey { hair: (i % 14) as u8, fav: [(i / 14 % 22) as u8, 3], ..PersonKey::default() };
        let mut c: FigureCache<u32> = FigureCache::new(64);
        let mut frame = |looks: &[PersonKey], held: &[PersonKey]| {
            c.begin_frame();
            held.iter().for_each(|k| c.touch(k));
            let claimed = c.claim(looks);
            let mut built = Vec::new();
            for k in looks {
                c.get_or_build(*k, |k| {
                    built.push(*k);
                    0
                });
            }
            assert_eq!(built, claimed, "built what was not claimed");
            assert!(c.len() <= 64 && looks.iter().take(64 - held.len()).all(|k| c.contains(k)));
            built.len()
        };
        let street: Vec<PersonKey> = (0..200).map(key).collect();
        assert_eq!(frame(&street, &[]), 64);
        assert_eq!(frame(&street, &[]), 0, "the same street again");
        // The other way around (the camera went to its far end), and there
        // looking at a part of it while those nearest keep their places.
        let back: Vec<PersonKey> = street.iter().rev().copied().collect();
        assert_eq!(frame(&back, &[]), 64);
        assert_eq!(frame(&back[100..], &back[..40]), 24);
        assert_eq!(frame(&back[100..], &back[..40]), 0);
    }
}
