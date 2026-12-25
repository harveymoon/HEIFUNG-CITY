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
//! [r45-people] **Everyone drawn is this figure**: citizens, visitors, crews
//! at work ([`Duty`]), and those a building or a lot has about it whom the
//! sim does not know by name ([`StandIn`]).

use crate::MeshData;
use glam::Vec3;
use nd_sim::buildings::Tier;
use nd_sim::citizens::ADULT_AGE;
use nd_sim::looks::{linear, Appearance, Build, HairColor, HairStyle, Outfit, ShownHair, COLORS};
use crate::person::{self, Act, Level, Look};

/// Skin tones a figure is quantised to.
pub const SKIN_STEPS: u8 = 10;
/// Triangle budget for a figure on foot or seated.
pub const MAX_TRIS: usize = 200;
/// A rider's bike has round 16-sided wheels and a tube frame.
pub const MAX_RIDER_TRIS: usize = 500;
/// Segments around a bike wheel's tire.
pub const WHEEL_SIDES: usize = 16;
/// A visitor carries a backpack as well, a firefighter their air and a hose.
pub const MAX_LADEN_TRIS: usize = 230;

/// [r45-people] What someone is dressed for, over the outfit of their own
/// (`person::wardrobe::dress`). Their body, face and hair stay theirs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Duty {
    /// Their own day, in their own clothes.
    #[default]
    Own,
    /// [r19-flagsR] A beach (Harvey's flag FL11: people on the beach fully
    /// dressed).
    Swim,
    /// A building site, a wreck, a machine's cab: a hi-vis vest and a hard
    /// hat.
    Site,
    /// A fire: turnout gear with reflective tape, a helmet, air on the back.
    Fire,
    Police,
    Medic,
    /// A kitchen: an apron and a cap.
    Cook,
    /// A bodyguard's black suit and dark glasses.
    Guard,
    /// Their own clothes under a hood, whatever the weather.
    Hooded,
    /// The two teams on a pitch, each in its color with a number.
    Home,
    Away,
    /// Their team's shirt over their own pants.
    HomeFan,
    AwayFan,
    /// Out on the water on something small: swimwear under a life vest.
    Afloat,
}

impl Duty {
    pub const ALL: [Duty; 14] = [Duty::Own, Duty::Swim, Duty::Site, Duty::Fire, Duty::Police, Duty::Medic, Duty::Cook, Duty::Guard, Duty::Hooded, Duty::Home, Duty::Away, Duty::HomeFan, Duty::AwayFan, Duty::Afloat];
}

/// [r45-people] How someone holds themselves who is not up and about; what
/// the renderer knows of nobody else (`person::doing`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stance {
    #[default]
    Up,
    /// [K18] On a bench or a seat, [`BENCH_SEAT`] up.
    Bench,
    /// [K18] On the sidewalk, the sand or the curb, knees up.
    Ground,
    /// On their back, the feet ahead.
    Lie,
    /// Braced behind a hose's branch pipe, pointed so.
    Hose(Tilt),
    /// At a pump's panel, a hand on its levers.
    Panel,
    /// In a machine's seat, a hand on the lever to either side.
    Levers,
    /// In the water up to the shoulders; the surface is where others stand.
    Swim,
    /// On their feet, arms up.
    Cheer,
    /// On one knee, a hand at work on whoever lies before them.
    Kneel,
    /// Astride a saddle, the hands on its grips (`person::Saddle::default`).
    Astride,
    /// [r46-boats] Hauling a net in over the rail before them.
    Haul,
}

impl Stance {
    pub const ALL: [Stance; 12] = [Stance::Up, Stance::Bench, Stance::Ground, Stance::Lie, Stance::Hose(Tilt::LEVEL), Stance::Panel, Stance::Levers, Stance::Swim, Stance::Cheer, Stance::Kneel, Stance::Astride, Stance::Haul];

    /// Whether the figure is on a seat [`BENCH_SEAT`] up.
    pub fn seated(self) -> bool {
        matches!(self, Stance::Bench | Stance::Levers)
    }
}

/// [r45-crew] How steeply up someone points the branch pipe of a hose, in steps
/// of 15 degrees (below 0 down): as the water leaves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tilt(i8);

impl Tilt {
    /// As good as level.
    pub const LEVEL: Tilt = Tilt(1);
    /// From the steepest down to the steepest up.
    pub const ALL: [Tilt; 8] = [Tilt(-3), Tilt(-2), Tilt(-1), Tilt(0), Tilt(1), Tilt(2), Tilt(3), Tilt(4)];

    /// Radians up from level.
    pub fn angle(self) -> f32 {
        f32::from(self.0) * std::f32::consts::PI / 12.0
    }
}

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
    /// `0..6` natural (`HairColor::ALL`), 6 gray, 7 white, `8 + i` dyed `COLORS[i]`.
    pub hair: u8,
    pub fav: [u8; 2],
    /// Wear of the clothes by class: 0 worn, 1 everyday, 2 crisp.
    pub wear: u8,
    /// On a bike.
    pub ride: bool,
    /// [tourism] A visitor: a backpack and a camera on the strap.
    pub tourist: bool,
    pub stance: Stance,
    pub duty: Duty,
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
/// meters (a 0.34 m tire radius).
pub const MODEL_WHEEL_M: f32 = 0.68;

/// [sc-people] Outside diameter of the wheels under a rider this tall,
/// meters: the ISO 5775 bead-seat diameter plus twice the tire. Grown-ups'
/// bikes (every grown-up's, and children grown out of 24"): 622 mm (700C) with a 28-35 mm
/// tire 0.68-0.69 m, 584 (27.5") or 559 (26") with a 2" MTB tire 0.66-0.68,
/// so 0.66-0.70 m. Children ride smaller wheels by height (makers' size
/// charts: Halfords 127-135 cm 20"-24", 136-144 cm 24"-26"; Tredz 112-125
/// cm 16", 125-136 cm 20", 136+ cm 24"): 24" is BSD 507 + 2 x 1.95" tire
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

/// Seat height of a bench figure, metres.
pub const BENCH_SEAT: f32 = 0.46;

/// How far a seated figure is lifted for its seat to stay at that height at a
/// stature under 1.
pub fn seat_lift(k: &PersonKey, stature: f32) -> f32 {
    if k.stance.seated() { BENCH_SEAT * (1.0 - stature) } else { 0.0 }
}

/// The silhouette part of a key: the same shape in other colors.
pub type Shape = (u8, u8, u8, bool, bool, Stance, Duty);

pub fn shape_of(k: &PersonKey) -> Shape {
    (k.style, k.outfit, k.build, k.child, k.ride, k.stance, k.duty)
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
        stance: Stance::Up,
        duty: Duty::Own,
        bike: if ride { bike_fit(look.height_m(age), age, look.stature(age)) } else { 0 },
        woman: womanly(look, age),
        years: YEARS.iter().copied().min_by_key(|y| y.abs_diff(age)).unwrap_or(0),
    }
}

/// [tourism] A visitor's figure: their look with a backpack and camera.
pub fn tourist_key(look: &Appearance, age: u8, class: Tier) -> PersonKey {
    PersonKey { tourist: true, ..person_key(look, age, class, false) }
}

/// [r45-people] Someone a building or a lot has about it, or an event brings,
/// whom the sim does not know by name: fans at a game, swimmers, the dealers
/// of a park let go. The renderer draws them as it draws everyone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandIn {
    /// Where their feet are (or the seat's floor, or the water's surface).
    pub at: Vec3,
    /// The way they face: radians from +X toward +Z.
    pub yaw: f32,
    pub key: PersonKey,
    pub stature: f32,
    /// Theirs alone: a face, how they stand and look about.
    pub seed: u64,
}

impl StandIn {
    /// Someone drawn from a seed, as citizens are.
    pub fn new(seed: u64, age: u8, class: Tier, at: Vec3, yaw: f32) -> StandIn {
        let look = Appearance::of_seed(seed, age, class);
        StandIn { at, yaw, key: person_key(&look, age, class, false), stature: look.stature(age), seed }
    }

    /// A citizen, where the sim has them only aboard or indoors.
    pub fn of(c: &nd_sim::Citizen, at: Vec3, yaw: f32) -> StandIn {
        let look = c.appearance();
        StandIn { at, yaw, key: person_key(&look, c.age, c.class(), false), stature: look.stature(c.age), seed: c.seed }
    }

    /// Dressed for something, and holding themselves some way.
    pub fn as_(mut self, duty: Duty, stance: Stance) -> StandIn {
        (self.key.duty, self.key.stance) = (duty, stance);
        self
    }

    /// The same person with another's face and habits: a crowd needs fewer
    /// looks than heads.
    pub fn faced(self, seed: u64) -> StandIn {
        StandIn { seed, ..self }
    }
}

// ── the figure ─────────────────────────────────────────────────────────────

use crate::color::rgba;

/// A key's hair color, linear: natural shades 0..=5, gray 6, white 7,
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
    /// An axis-aligned box from `lo` to `hi`.
    fn part(&mut self, lo: Vec3, hi: Vec3, color: [f32; 3]) {
        self.m.boxed((lo + hi) * 0.5, hi - lo, 0.0, rgba(color));
    }

    /// A round tube from `a` to `b` (four sides, open ends: too thin for
    /// anyone to see in).
    fn tube(&mut self, a: Vec3, b: Vec3, r: f32, color: [f32; 3]) {
        self.m.tube_capped(a, b, r, 4, false, false, rgba(color));
    }

    /// A bike wheel in the XY plane centered on `c`: a tire ring of
    /// `WHEEL_SIDES` segments (both flat faces and the tread) from radius
    /// `inner` to `outer`, `half_w` either side of z = `c.z`, and three
    /// thin spokes across the hub, seen from both sides.
    fn wheel(&mut self, c: Vec3, outer: f32, inner: f32, half_w: f32, color: [f32; 3]) {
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
    }
}

/// The far figure for `k`, holding itself as its [`Stance`] says at the
/// origin facing +X: its crown as high as `nd_sim::looks` has it, scaled by
/// the citizen's stature.
pub fn person_mesh(k: &PersonKey) -> MeshData {
    far(k, true)
}

/// [r45-walk] The far figure as the city draws it: someone on their feet or
/// on a bike as their body was made, each vertex with its bones, to walk,
/// stand and pedal by the poses of [`person::gait`]; anyone else as
/// [`person_mesh`] has them.
pub fn far_figure(k: &PersonKey) -> MeshData {
    far(k, person::gait::Walker::of(k).is_none())
}

fn far(k: &PersonKey, for_good: bool) -> MeshData {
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
        doing: person::held(k),
        pace: 0.35,
        phase: [0.10, 0.60, 0.16, 0.66][(h % 4) as usize],
        seed: (h >> 8) as u32,
        bike: bike_scale(k),
        ..Act::default()
    };
    let bones = if for_good { person::pose::bones(&look.rig, &act) } else { [person::pose::Joint::REST; person::SLOTS] };
    if for_good {
        person::pose::bake(&mut m, &bones);
    }
    let mut b = Builder { m: &mut m };
    if k.tourist {
        // A visitor's pack in a loud outdoor color: what marks them from
        // above.
        const PACKS: [[f32; 3]; 5] = [[0.50, 0.14, 0.03], [0.50, 0.33, 0.04], [0.03, 0.20, 0.32], [0.36, 0.04, 0.05], [0.09, 0.27, 0.12]];
        let pack = PACKS[(k.fav[0] as usize + k.skin as usize) % PACKS.len()];
        b.part(Vec3::new(-0.31, 0.94, -0.165), Vec3::new(-0.12, 1.42, 0.165), pack);
    }
    if k.duty == Duty::Fire {
        // The air on their back, and the pipe in their hands.
        let c = bones[nd_people::bone::CHEST];
        let sh = look.rig.side(0, nd_people::bone::UPPER_ARM).y;
        b.tube(c.at(Vec3::new(-0.20, sh - 0.52, 0.0)), c.at(Vec3::new(-0.20, sh - 0.02, 0.0)), 0.085, person::props::AIR_YELLOW);
        if let Stance::Hose(tilt) = k.stance {
            let (from, to) = person::pose::hose(&look.rig, tilt);
            b.tube(from, to, 0.032, person::props::PIPE);
        }
    }
    let worn = b.m.positions.len();
    if k.ride {
        far_bike(&mut b, k, look.accent);
    } else if !for_good {
        far_umbrella(&mut b, person::props::umbrella_cloth(k));
    }
    if !for_good {
        // What is on their back goes with it; a bike holds still, and an
        // umbrella is there in the poses that have one.
        for (end, bone) in [(worn, nd_people::bone::CHEST), (m.positions.len(), person::gait::BIKE)] {
            m.aux.resize(end, person::body::rig_aux([bone as u8; 4], [255, 0, 0, 0], person::Stuff::Leather));
        }
    }
    m
}

/// [r45-polish] The umbrella over a far walker, its grip at the origin: a
/// canopy seen from both sides, and its shaft (the near one's:
/// [`person::props`]).
fn far_umbrella(b: &mut Builder, cloth: [f32; 3]) {
    const PANELS: u32 = 8;
    let from = b.m.positions.len() as u32;
    let top = Vec3::new(0.0, 0.82, 0.0);
    let rim = |i: u32| {
        let (s, c) = (i as f32 / PANELS as f32 * std::f32::consts::TAU).sin_cos();
        Vec3::new(c * 0.52, 0.59, s * 0.52)
    };
    // (Lit as the round it is.)
    for (side, k) in [(1.0f32, 1.0f32), (-1.0, 0.45)] {
        let c = rgba(cloth.map(|v| v * k));
        for i in 0..=PANELS {
            let (p, n) = if i == PANELS { (top, Vec3::Y) } else { (rim(i), Vec3::new(rim(i).x, 0.62, rim(i).z).normalize()) };
            b.m.positions.push(p.into());
            b.m.normals.push((n * side).into());
            b.m.colors.push(c);
            b.m.uvs.push([0.0; 2]);
        }
    }
    let under = from + PANELS + 1;
    for i in 0..PANELS {
        let j = (i + 1) % PANELS;
        b.m.indices.extend([from + PANELS, from + j, from + i, under + PANELS, under + i, under + j]);
    }
    b.tube(Vec3::new(0.0, -0.05, 0.0), top, 0.008, [0.10, 0.10, 0.11]);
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
        b.tube(a, c, 0.022, paint);
    }
    // Fork, stem and the bars across.
    let g = person::pose::BIKE_GRIP;
    b.tube(head_low, front, 0.018, steel);
    b.tube(head_top, Vec3::new(0.37, g.y, 0.0), 0.02, steel);
    b.tube(Vec3::new(g.x + 0.03, g.y, -g.z - 0.03), Vec3::new(g.x + 0.03, g.y, g.z + 0.03), 0.018, dark);
    b.part(Vec3::new(-0.28, 0.90, -0.06), Vec3::new(-0.04, 0.95, 0.06), dark);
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
    lent: std::collections::BTreeMap<Shape, Option<H>>,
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
    use glam::Vec4;

    fn every_key() -> impl Iterator<Item = PersonKey> {
        let mut out = Vec::new();
        for style in 0..HairStyle::ALL.len() as u8 {
            for outfit in 0..Outfit::ALL.len() as u8 {
                for build in 0..3 {
                    for (child, ride, tourist) in [(false, false, false), (true, false, false), (false, true, false), (true, true, false), (false, false, true)] {
                        for (hair, fav, wear) in [(0u8, [0u8, 8u8], 0u8), (7, [10, 11], 1), (8 + 4, [5, 3], 2)] {
                            let years = if child { YEARS[(style as usize + build as usize) % 5] } else { YEARS[5 + (style + outfit + build * 3 + wear) as usize % 9] };
                            let k = PersonKey { style, outfit, build, child, skin: (style * 3 + outfit) % SKIN_STEPS, hair, fav, wear, ride, tourist, stance: Stance::Up, duty: Duty::Own, bike: 0, woman: (style + outfit + build) % 2 == 0, years };
                            out.push(k);
                            if !ride && !tourist {
                                out.extend([Stance::Bench, Stance::Ground].map(|stance| PersonKey { stance, ..k }));
                                let (duty, stance) = (Duty::ALL[(style + build * 3 + outfit) as usize % Duty::ALL.len()], Stance::ALL[(style * 2 + outfit + build) as usize % Stance::ALL.len()]);
                                out.push(PersonKey { duty, stance, ..k });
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
            let budget = if k.ride { MAX_RIDER_TRIS } else if k.tourist || k.duty == Duty::Fire { MAX_LADEN_TRIS } else { MAX_TRIS };
            assert!(tris > 20 && tris <= budget, "{k:?}: {tris} triangles");
            // (As the city draws them, too: the engine cuts all of a mesh to
            // the shortest of its lists.)
            for m in [&m, &far_figure(&k)] {
                for list in [m.normals.len(), m.colors.len(), m.uvs.len()] {
                    assert_eq!(list, m.positions.len(), "{k:?}");
                }
                assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
            }
            for p in &m.positions {
                assert!(p.iter().all(|v| v.is_finite()));
                // (Someone on the ground sits on the hem of their sweater or
                // skirt; a swimmer's feet are deep down.)
                let low = match k.stance {
                    Stance::Swim => -1.6,
                    // (On the air on their back.)
                    Stance::Lie if k.duty == Duty::Fire => -0.25,
                    // (The hips are the origin.)
                    Stance::Astride => -0.75,
                    Stance::Ground | Stance::Lie => -0.14,
                    _ => -0.02,
                };
                assert!(p[1] >= low && p[1] < 2.35, "{k:?}: {p:?}");
            }
            assert!(m.colors.iter().flatten().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        }
    }

    /// [K18] Seated figures sit at their seat with their feet on the
    /// ground, full size (not a standing figure squashed into the ground).
    #[test]
    fn seated_figures_sit_on_their_seat_above_the_ground() {
        for k in every_key().filter(|k| k.stance == Stance::Ground || k.stance.seated()) {
            let m = person_mesh(&k);
            let ys: Vec<f32> = m.positions.iter().map(|p| p[1]).collect();
            let (lo, hi) = (ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
            assert!(lo >= if k.stance == Stance::Ground { -0.14 } else { -0.02 } && lo < 0.1, "{k:?}: feet at {lo}");
            let seat = if k.stance.seated() { BENCH_SEAT } else { 0.0 };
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

    /// [r45-people] What someone is at shows from a street away: a crew's
    /// vests are loud, a fire crew's coats dark with a helmet of another
    /// color, two teams are of two colors; and they are the same people. (A
    /// medic's red vest and a builder's orange one are the closest: there the
    /// white sleeves and the hard hat tell, which this leaves out.)
    #[test]
    fn everyone_on_duty_is_told_apart() {
        let own = PersonKey { skin: 3, build: 1, years: 31, wear: 1, ..PersonKey::default() };
        // The mean color between hip and shoulder, seen from the front.
        let chest = |duty: Duty| {
            let m = person_mesh(&PersonKey { duty, ..own });
            let (mut sum, mut all) = (Vec3::ZERO, 0.0);
            for t in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(m.positions[t[i] as usize]));
                let (mid, seen) = ((a + b + c) / 3.0, (b - a).cross(c - a).x.max(0.0));
                if (1.0..1.5).contains(&mid.y) && mid.x > -0.05 {
                    sum += t.iter().map(|v| Vec4::from(m.colors[*v as usize]).truncate()).sum::<Vec3>() / 3.0 * seen;
                    all += seen;
                }
            }
            assert!(all > 0.05, "{duty:?}");
            (sum / all).to_array()
        };
        let far = |a: Duty, b: Duty| (0..3).map(|i| (chest(a)[i] - chest(b)[i]).powi(2)).sum::<f32>().sqrt();
        for (a, b, least) in [(Duty::Site, Duty::Police, 0.25), (Duty::Site, Duty::Fire, 0.25), (Duty::Medic, Duty::Police, 0.15), (Duty::Home, Duty::Away, 0.25), (Duty::Medic, Duty::Site, 0.12)] {
            assert!(far(a, b) > least, "{a:?} {:?} and {b:?} {:?}", chest(a), chest(b));
        }
        for duty in Duty::ALL {
            let k = PersonKey { duty, ..own };
            assert_eq!(person::look::body(&k), person::look::body(&own), "{duty:?} is someone else");
        }
    }

    /// [r45-people] A stand-in is someone a citizen of that age could be, and
    /// the same one every time.
    #[test]
    fn a_stand_in_is_drawn_from_a_seed() {
        let a = StandIn::new(77, 34, Tier::Mid, Vec3::ZERO, 0.0);
        assert_eq!(a, StandIn::new(77, 34, Tier::Mid, Vec3::ZERO, 0.0));
        let b = a.as_(Duty::Home, Stance::Cheer).faced(9);
        assert_eq!((b.key.style, b.key.skin, b.key.duty, b.seed), (a.key.style, a.key.skin, Duty::Home, 9));
        assert!((0.8..1.2).contains(&a.stature));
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
                // (Most of those the sim calls bald have some hair left.)
                let k = PersonKey { style: bald, build, child, woman, skin: 3, fav: [0, 1], wear: 1, ..PersonKey::default() };
                let bare = |k: &PersonKey| !Look::of(k, None).parts().iter().any(|p| p.starts_with("hair") || matches!(*p, "cap" | "beanie"));
                let k = (0..200u8).map(|i| PersonKey { fav: [i / 14, i % 14], ..k }).find(bare).expect("some shave their heads");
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
        use crate::people_near::{NearExtras, NearKey};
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
                let plain = NearExtras::NONE;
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
        use crate::people_near::{NearExtras, NearKey};
        let mut seen_adult = (f32::MAX, f32::MIN);
        for seed in 0..60u64 {
            for age in [7u8, 10, 13, 16, 18, 30, 50, 70, 85] {
                let look = Appearance::of_seed(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15), age, Tier::Mid);
                let k = person_key(&look, age, Tier::Mid, true);
                let f = bike_scale(&k);
                let s = look.stature(age);
                let want = bike_wheel_m(look.height_m(age), age);
                let plain = NearExtras::NONE;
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
