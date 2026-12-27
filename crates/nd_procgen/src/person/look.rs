//! [r45-people] Who a key is: a body, a face, skin and hair.
//!
//! Everything that shapes someone comes from the [`PersonKey`] alone, so the
//! far, near and closest figure are one body in the same clothes; only the
//! face takes a seed of its own ([`crate::people_near::NearKey::face`]), and
//! only close by. What they wear is [`super::wardrobe`]'s.
//!
//! **What the shader is told.** The mesh carries a color for every vertex and
//! four numbers of its look. On a head the first is a code of small amounts
//! ([`FaceMarks`]) that says how much of the pictures of a face
//! (`tools/people/pictures.py`) shows: stubble, lips, blood, freckles, tired
//! eyes, the lines of age, brows; then how much its scalp is tinted, and the
//! color of brows and beard. Hair carries how much of it is there in its
//! color's alpha: at the closest level the shader leaves out the strands
//! beyond that, one by one, which is what makes a hairline.

use super::body::{add_part, packed, rig_aux_of, unpack_aux, Body, Painted, Painter, Rig, Spot, Stuff};
use super::cloth::{light, mix, mul, Rgb};
use super::pose;
use super::wardrobe::{dress, dress_rider, Dressed, Garment, OverHead};
use crate::hash::hash2;
use crate::people::{hair_rgb, PersonKey, Stance, SKIN_STEPS};
use crate::people_near::NearKey;
use crate::vehicles::RiderWear;
use crate::MeshData;
use glam::Vec3;
use nd_people::{bone, corner, part, Level, Part, INSIDE, SCALP};
use nd_sim::looks::{HairStyle, CHILD_FIGURE_CROWN_M, FIGURE_CROWN_M};

/// A part someone is made of or wears.
struct Wear {
    part: &'static Part,
    without: Option<u8>,
    paint: Box<Painter>,
}

pub struct Look {
    pub rig: Rig,
    /// What a bag or an umbrella may match.
    pub accent: Rgb,
    pub(super) apron: Option<Rgb>,
    stance: Stance,
    mix: [f32; corner::COUNT],
    face: Vec<f32>,
    wears: Vec<Wear>,
}

/// 0..1 from a word and a number.
pub(super) fn chance(h: u64, n: u64) -> f32 {
    (hash2(h, 0x6C6F_6F6B ^ n) % 65_536) as f32 / 65_536.0
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A word from everything in a key that is the same standing, sitting and
/// riding, on duty and off: neither what someone is made of nor what they
/// wear changes when they sit down.
pub(super) fn word(k: &PersonKey) -> u64 {
    let a = u64::from_le_bytes([k.style, k.build, k.skin, k.hair, k.fav[0], k.fav[1], k.wear, k.woman as u8]);
    hash2(a, u64::from(k.years) | u64::from(k.outfit) << 8)
}

/// The body of a key.
pub fn body(k: &PersonKey) -> Body {
    let h = word(k);
    let about = |n: u64| chance(h, n) * 2.0 - 1.0;
    let years = f32::from(k.drawn_years());
    let (weight, muscle) = match k.build {
        0 => (-0.38, -0.25),
        2 => (0.42, 0.30),
        _ => (0.02, 0.0),
    };
    let skin = (f32::from(k.skin) + 0.5) / f32::from(SKIN_STEPS);
    let african = smooth(0.52, 0.86, skin + about(3) * 0.10);
    let asian = (1.0 - african) * smooth(0.40, 0.62, chance(h, 4));
    Body {
        man: !k.woman,
        years,
        weight: (weight + about(1) * 0.22).clamp(-1.0, 1.0),
        muscle: (muscle + about(2) * 0.28).clamp(-1.0, 1.0),
        kinds: [african, asian, 1.0 - african - asian],
    }
}

/// A face's sliders from its seed: small steps from the average, a little
/// more to one side than the other, lids and mouth at ease.
fn face(seed: u32, child: bool) -> Vec<f32> {
    let h = hash2(u64::from(seed), 0x6661_6365);
    let normal = |n: u64| (-2.0 * chance(h, 2 * n + 100).max(1e-5).ln()).sqrt() * (chance(h, 2 * n + 101) * std::f32::consts::TAU).cos();
    nd_people::body()
        .sliders
        .iter()
        .enumerate()
        .map(|(i, name)| match name.as_str() {
            "lids" => 0.22,
            "calm" | "smile" => 0.2,
            n => {
                // (A skull's own measures add up: any more and it is an egg.)
                let much = if n.starts_with("asym") || n.starts_with("head-") { 0.10 } else if child { 0.12 } else { 0.17 };
                (normal(i as u64) * much).clamp(-2.6 * much, 2.6 * much)
            }
        })
        .collect()
}

/// The sim's skin tone (a step of `SKIN_STEPS`) as skin gives light back: how
/// much of the red, green and blue. The sim's own colors are drawn for
/// portraits on a screen: under a sun the palest of them would be porcelain
/// and the middle ones orange.
pub(super) fn skin_of(step: u8) -> Rgb {
    const STOPS: [(f32, Rgb); 7] = [
        (0.0, [0.555, 0.345, 0.250]),
        (0.18, [0.510, 0.305, 0.210]),
        (0.36, [0.46, 0.265, 0.168]),
        (0.52, [0.37, 0.200, 0.120]),
        (0.68, [0.265, 0.137, 0.082]),
        (0.84, [0.165, 0.084, 0.052]),
        (1.0, [0.085, 0.045, 0.031]),
    ];
    let tone = (f32::from(step.min(SKIN_STEPS - 1)) + 0.5) / f32::from(SKIN_STEPS);
    let i = STOPS.iter().position(|s| s.0 >= tone).unwrap_or(STOPS.len() - 1).max(1);
    let (a, b) = (STOPS[i - 1], STOPS[i]);
    mix(a.1, b.1, (tone - a.0) / (b.0 - a.0))
}

// ── hair ─────────────────────────────────────────────────────────────────────

/// A key's hair as a head of it shows: between the strands it is dark, so all
/// of it is deeper and duller than one lock; fair hair is warmer in there; a
/// dye sits on dark hair.
fn strands(k: &PersonKey) -> Rgb {
    let c = hair_rgb(k);
    let l = light(c);
    let (dull, much) = match k.hair {
        8.. => (0.35, 0.42),
        6 | 7 => (0.0, 0.50),
        _ => (0.25, 0.60),
    };
    let fair = if k.hair < 6 { smooth(0.10, 0.45, l) } else { 0.0 };
    let c = mul(mix(c, [l; 3], dull), much);
    [c[0], c[1] * (1.0 - 0.14 * fair), c[2] * (1.0 - 0.22 * fair)]
}

/// The cut someone wears of the sim's seven styles, two or three of each, and
/// how their hair grows.
fn hair_cut(k: &PersonKey, h: u64, african: f32, over: OverHead) -> (Option<&'static str>, Stuff) {
    let style = HairStyle::ALL[(k.style as usize).min(HairStyle::ALL.len() - 1)];
    let t = chance(h, 40);
    let coily = african > 0.55;
    let grows = match chance(h, 41) {
        _ if coily => Stuff::CoilyHair,
        t if t < 0.55 => Stuff::Hair,
        _ => Stuff::WavyHair,
    };
    let of = |cuts: &[(f32, &'static str)]| cuts.iter().find(|c| t < c.0).unwrap_or(&cuts[cuts.len() - 1]).1;
    let cut = match style {
        // (Few shave their heads. The rest of those the sim calls bald keep it
        // clipped, or older men what grows around a bare crown.)
        HairStyle::Bald if t < if k.woman { 0.12 } else { 0.30 } => return (None, grows),
        HairStyle::Long | HairStyle::Bun if over == OverHead::Hat => "hair_flatlong",
        _ if over != OverHead::Nothing => "hair_flat",
        HairStyle::Bald if k.woman || k.drawn_years() < 45 => of(&[(0.70, "hair_buzz"), (1.0, "hair_crew")]),
        HairStyle::Bald => of(&[(0.72, "hair_ring"), (1.0, "hair_buzz")]),
        HairStyle::Buzz if k.woman || coily => "hair_buzz",
        HairStyle::Buzz => of(&[(0.45, "hair_buzz"), (1.0, "hair_crew")]),
        HairStyle::Short if coily => of(&[(0.60, "hair_coils"), (1.0, "hair_buzz")]),
        HairStyle::Short if k.woman => of(&[(0.40, "hair_bob"), (0.68, "hair_curls"), (1.0, "hair_swept")]),
        HairStyle::Short => of(&[(0.48, "hair_short"), (0.80, "hair_swept"), (1.0, "hair_curls")]),
        HairStyle::Long if k.woman => of(&[(0.55, "hair_long"), (0.82, "hair_tail"), (1.0, "hair_bob")]),
        // (A bob is rare on a man: he looks out of it as out of a helmet.)
        HairStyle::Long => of(&[(0.10, "hair_bob"), (0.50, "hair_long"), (1.0, "hair_tail")]),
        HairStyle::Bun => of(&[(0.50, "hair_bun"), (0.80, "hair_knot"), (1.0, "hair_tail")]),
        HairStyle::Mohawk => of(&[(0.50, "hair_mohawk"), (1.0, "hair_hawk")]),
        HairStyle::Afro => of(&[(0.62, "hair_afro"), (1.0, "hair_coils")]),
    };
    let grows = match cut {
        "hair_afro" | "hair_coils" => Stuff::CoilyHair,
        "hair_curls" => Stuff::WavyHair,
        _ => grows,
    };
    (Some(cut), grows)
}

/// Hair as the shader takes it. `clipped`: too short to lie in locks; `gray`:
/// how far its strands go apart between dark and white; `skin`: what it thins
/// out to where strands are not cut one by one.
fn hair_paint(color: Rgb, grows: Stuff, clipped: bool, gray: f32, skin: Rgb) -> impl Fn(&Spot) -> Painted {
    move |s| {
        let how = u8::from(s.level != Level::Closest) + 2 * u8::from(clipped);
        // (From afar as dark as its locks and what is between them together.)
        let (alpha, k) = if s.level == Level::Far { (s.sky, if clipped || grows == Stuff::CoilyHair { 1.0 } else { BETWEEN_LOCKS }) } else { (s.tone, 1.0) };
        Painted { color: [color[0] * k, color[1] * k, color[2] * k, alpha], stuff: grows, look: [f32::from(how), gray, s.sky, packed(skin)] }
    }
}

/// How dark the locks of a head of hair make it on the whole (`hair` in
/// `people_surface.wgsl`).
const BETWEEN_LOCKS: f32 = 0.86;

// ── the face ─────────────────────────────────────────────────────────────────

/// How much of each picture of a face shows on someone, 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
struct FaceMarks {
    stubble: f32,
    lips: f32,
    blood: f32,
    freckles: f32,
    tired: f32,
    lines: f32,
    brows: f32,
}

impl FaceMarks {
    /// As two numbers the shader takes apart (`skin` there), the first never
    /// 0: 0 is skin without a face. [r45-polish] Both small: one of 23 bits
    /// came out of the triangles a unit off in some pixels, and a boy had a
    /// full beard in those (black specks, where nothing blends the frames).
    fn codes(&self) -> [f32; 2] {
        let q = |v: f32, bits: u32| (v.clamp(0.0, 1.0) * ((1 << bits) - 1) as f32).round() as u32;
        [q(self.stubble, 4) | q(self.lips, 3) << 4 | q(self.blood, 3) << 7 | 1 << 10, q(self.freckles, 3) | q(self.tired, 3) << 3 | q(self.lines, 4) << 6 | q(self.brows, 3) << 10].map(|n| n as f32)
    }

    fn of(k: &PersonKey, f: u64) -> FaceMarks {
        let years = f32::from(k.drawn_years());
        let t = |n: u64| chance(f, n);
        let pale = smooth(4.0, 0.0, f32::from(k.skin));
        FaceMarks {
            stubble: if k.woman || years < 16.5 { 0.0 } else { smooth(15.0, 23.0, years) * match t(50) { t if t < 0.36 => 0.12, t if t < 0.68 => 0.30, t if t < 0.90 => 0.52, _ => 0.80 } },
            // (Some women's are made up a little.)
            lips: if k.child { 0.28 } else if !k.woman { 0.14 } else if t(51) < 0.35 { 0.72 + 0.28 * t(52) } else { 0.43 },
            blood: (0.30 + 0.45 * pale) * (0.6 + 0.8 * t(53)),
            freckles: if k.skin <= 3 && t(54) < 0.22 { 0.5 + 0.5 * t(55) } else { 0.10 + 0.35 * smooth(55.0, 80.0, years) },
            tired: (0.12 + 0.35 * t(56) + 0.20 * smooth(35.0, 70.0, years)) * if k.child { 0.4 } else { 1.0 },
            lines: smooth(32.0, 82.0, years) * (0.75 + 0.25 * t(57)),
            brows: if k.child { 0.70 } else if k.woman { 0.85 } else { 1.0 },
        }
    }
}

/// What hangs over the hips, and what is on the legs under it.
const TOPS: [&str; 8] = ["tee", "sweater", "shirt", "hoodie", "workjacket", "puffer", "jacket", "coat"];
const LEGS: [&str; 4] = ["pants", "jeans", "shorts", "skirt"];
/// What hangs around both legs.
const AROUND: [&str; 3] = ["coat", "dress", "skirt"];

/// What hangs down behind, and what it may lie on.
const HANGING: [&str; 4] = ["hair_long", "hair_flatlong", "hair_bob", "hair_tail"];
const OVER: [&str; 10] = ["tee", "swimtop", "sweater", "shirt", "hoodie", "workjacket", "puffer", "jacket", "coat", "dress"];
const HATS: [&str; 4] = ["cap", "beanie", "hardhat", "firehelmet"];

/// How far over the cloth hair lies at each level, in meters: the fewer its
/// corners, the more a round back comes through between them.
const ON_IT: [f32; 3] = [0.020, 0.018, 0.010];

/// Someone seen from behind, centimeter by centimeter: how far back (-X)
/// something reaches there, or how much of something there is.
struct Behind {
    low: f32,
    rows: Vec<[f32; Behind::WIDE]>,
}

impl Behind {
    const CELL: f32 = 0.01;
    const WIDE: usize = 41;

    fn new(low: f32, high: f32) -> Self {
        Behind { low, rows: vec![[f32::NAN; Behind::WIDE]; ((high - low) / Behind::CELL).max(0.0) as usize + 2] }
    }

    /// A place in columns and rows.
    fn place(&self, p: Vec3) -> [f32; 2] {
        [p.z / Behind::CELL + (Behind::WIDE / 2) as f32, (p.y - self.low) / Behind::CELL]
    }

    /// One more face; of several at a place the outermost is kept, or the
    /// innermost.
    fn draw(&mut self, f: [Vec3; 3], outermost: bool) {
        let at = f.map(|p| self.place(p));
        let cross = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let all = cross(at[0], at[1], at[2]);
        if all == 0.0 {
            return;
        }
        let span = |i: usize, n: usize| {
            let (a, b) = at.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[i]), b.max(p[i])));
            a.ceil().max(0.0) as usize..(b.floor() + 1.0).clamp(0.0, n as f32) as usize
        };
        for row in span(1, self.rows.len()) {
            for col in span(0, Behind::WIDE) {
                let p = [col as f32, row as f32];
                let w = [cross(at[1], at[2], p) / all, cross(at[2], at[0], p) / all, cross(at[0], at[1], p) / all];
                if w.iter().all(|w| *w >= -1e-3) {
                    let x = w[0] * f[0].x + w[1] * f[1].x + w[2] * f[2].x;
                    let to = &mut self.rows[row][col];
                    *to = if outermost { to.min(x) } else { to.max(x) };
                }
            }
        }
    }

    /// What is around a place gets a share too, less by so much for every meter
    /// up, down and to the sides.
    fn hand_on(&mut self, up: f32, down: f32, aside: f32) {
        let [up, down, aside] = [up, down, aside].map(|by| by * Behind::CELL);
        let n = self.rows.len();
        for (to, from, less) in (1..n).map(|r| (r, r - 1, up)).chain((0..n - 1).rev().map(|r| (r, r + 1, down))) {
            for c in 0..Behind::WIDE {
                self.rows[to][c] = self.rows[to][c].max(self.rows[from][c] - less);
            }
        }
        for row in &mut self.rows {
            for (to, from) in (1..Behind::WIDE).map(|c| (c, c - 1)).chain((0..Behind::WIDE - 1).rev().map(|c| (c, c + 1))) {
                row[to] = row[to].max(row[from] - aside);
            }
        }
    }

    /// What there is at a place, between the four around it.
    fn at(&self, p: Vec3) -> f32 {
        let [c, r] = self.place(p);
        let last = |n: usize| (n - 1) as f32 - 0.001;
        let (c, r) = (c.clamp(0.0, last(Behind::WIDE)), r.clamp(0.0, last(self.rows.len())));
        let (i, j) = (r as usize, c as usize);
        let across = |row: &[f32; Behind::WIDE]| row[j] + (row[j + 1] - row[j]) * c.fract();
        let (a, b) = (across(&self.rows[i]), across(&self.rows[i + 1]));
        a + (b - a) * r.fract()
    }
}

/// Whether a corner goes with an arm.
fn on_an_arm(aux: [f32; 2]) -> bool {
    let (b, w, _) = unpack_aux(aux);
    bone::SIDE.iter().any(|s| b.iter().zip(w).any(|(b, w)| w > 0.4 && (s + bone::UPPER_ARM..=s + bone::THUMB).contains(b)))
}

impl Look {
    /// The joints of a key's body in its clothes, without the rest of its
    /// look.
    pub fn rig_of(k: &PersonKey, hood_up: bool) -> Rig {
        Look::rig(k, &body(k).mix(), &dress(k, word(k), hood_up))
    }

    fn rig(k: &PersonKey, mix: &[f32; corner::COUNT], clothes: &Dressed) -> Rig {
        let wears: Vec<_> = clothes.on.iter().map(|g| g.part).collect();
        Rig::new(mix, if k.child { CHILD_FIGURE_CROWN_M } else { FIGURE_CROWN_M }, &wears)
    }

    /// Someone, with a face of their own if it can be seen.
    pub fn of(k: &PersonKey, face_seed: Option<u32>) -> Look {
        Look::dressed(k, face_seed, false)
    }

    /// Someone near, in the rain perhaps with the hood up.
    pub fn near(key: &NearKey) -> Look {
        Look::dressed(&key.base, Some(key.face), key.extras.hood_up)
    }

    /// [r45] Someone near on a motorcycle or a scooter, in what they wear for
    /// it but the helmet ([`super::props::helmet`]).
    pub fn rider(key: &NearKey, wear: &RiderWear) -> Look {
        Look::wearing(&key.base, Some(key.face), dress_rider(&key.base, word(&key.base), wear))
    }

    fn dressed(k: &PersonKey, face_seed: Option<u32>, hood_up: bool) -> Look {
        Look::wearing(k, face_seed, dress(k, word(k), hood_up))
    }

    fn wearing(k: &PersonKey, face_seed: Option<u32>, clothes: Dressed) -> Look {
        let h = word(k);
        let body = body(k);
        let mix_ = body.mix();
        let f = u64::from(face_seed.unwrap_or(0));
        let rig = Look::rig(k, &mix_, &clothes);
        let mut wears: Vec<Wear> = Vec::with_capacity(12);
        let mut wear = |name: &str, without: Option<u8>, paint: Box<Painter>| wears.push(Wear { part: part(name), without, paint });

        // Hair as it is, and as it grows (brows, beards and roots stay
        // undyed).
        let shown = strands(k);
        let root = match k.hair {
            // (Dark brown, or black with dark skin.)
            8.. => if k.skin > 4 { [0.011, 0.008, 0.007] } else { [0.030, 0.019, 0.013] },
            6 | 7 => mix(shown, [0.050, 0.041, 0.034], 0.60),
            _ => shown,
        };
        let gray = if k.hair == 6 { 1.0 } else if k.hair == 7 { 0.35 } else { 0.0 };
        let skin = skin_of(k.skin);
        let (cut, grows) = hair_cut(k, h, body.kinds[0], clothes.over_head);
        let bearded = !k.woman && k.years >= 23 && chance(h, 42) < 0.15;

        // Skin: redder at the lips, dark inside the mouth. A scalp has the
        // color of the hair on it, or its shadow where it is shaved.
        let mut marks = FaceMarks::of(k, f);
        if bearded {
            marks.stubble = 1.0;
        }
        let [code, more] = marks.codes();
        let cover = match cut {
            None => if k.woman || k.drawn_years() < 20 { 0.10 } else { 0.22 },
            Some("hair_ring") => 0.10,
            Some(_) => 0.92,
        };
        let bare = move |s: &Spot| {
            let c = if s.band == INSIDE { [skin[0] * 0.30, skin[1] * 0.12, skin[2] * 0.11] } else { skin };
            Painted { color: [c[0], c[1], c[2], s.sky], stuff: Stuff::Skin, look: [0.0, 0.0, 0.0, 0.0] }
        };
        // (What lies under a full head of hair came through a close crop.)
        let under = cut.is_some_and(|c| c != "hair_ring").then_some(SCALP);
        wear("head", under, Box::new(move |s| {
            let mut p = bare(s);
            if s.band == INSIDE {
                return p;
            }
            // From further off it is as the hair over it, which it comes
            // through here and there.
            let full = s.level == Level::Near && cover > 0.5;
            if full || s.level == Level::Far {
                let c = mix(skin, if cover > 0.5 { shown } else { root }, s.tone * cover);
                p.color = [c[0], c[1], c[2], s.sky];
            }
            p.look = [code, if full { 0.0 } else { s.tone * cover }, more, packed(root)];
            p
        }));

        // Eyes: brown for most; lighter ones with light skin, and few of them
        // with black hair.
        let light_eyes = if k.skin > 3 || body.kinds[1] > 0.4 { 0.0 } else if k.hair == 0 { 0.12 } else { 0.50 };
        let pick = |list: &[Rgb], t: f32| list[((t * list.len() as f32) as usize).min(list.len() - 1)];
        let iris: Rgb = if chance(f, 31) < light_eyes {
            pick(&[[0.044, 0.066, 0.092], [0.062, 0.076, 0.086], [0.046, 0.058, 0.034], [0.084, 0.054, 0.025]], chance(f, 32))
        } else {
            pick(&[[0.055, 0.026, 0.012], [0.095, 0.045, 0.018], [0.030, 0.015, 0.009]], chance(f, 32))
        };
        // (The shader draws pupil, iris and white from the texture
        // coordinates.)
        wear("eyes", None, Box::new(move |s| {
            let c = if s.uv[1] < 0.47 { iris } else { [0.52, 0.49, 0.46] };
            Painted { color: [c[0], c[1], c[2], s.sky], stuff: Stuff::Eye, look: [0.0; 4] }
        }));

        if let Some(cut) = cut {
            wear(cut, None, Box::new(hair_paint(shown, grows, ["hair_buzz", "hair_mohawk", "hair_ring"].contains(&cut), gray, skin)));
        }
        if bearded {
            wear("beard", None, Box::new(hair_paint(root, if grows == Stuff::Hair { Stuff::WavyHair } else { grows }, true, gray, skin)));
        }
        match clothes.gloves {
            Some(c) => wear("hands", None, Box::new(move |s| Painted { color: [c.color[0], c.color[1], c.color[2], s.sky], stuff: Stuff::Leather, look: c.look(s.tone, s.crease) })),
            None => wear(if clothes.short_sleeves { "arms" } else { "hands" }, None, Box::new(bare)),
        }
        if clothes.bare_shins {
            wear("shins", None, Box::new(bare));
        }
        if clothes.barefoot() {
            wear("feet", None, Box::new(bare));
        }
        wears.extend(clothes.on.into_iter().map(|g: Garment| Wear { part: part(g.part), without: g.without, paint: Box::new(move |s| g.painted(s)) }));
        Look { rig, stance: k.stance, apron: clothes.apron, accent: clothes.accent, mix: mix_, face: face_seed.map_or(Vec::new(), |s| face(s, k.child)), wears }
    }

    /// The parts one after the other, and at which corner and which index each
    /// of them begins.
    fn put_together(&self, level: Level) -> (MeshData, Vec<[usize; 2]>) {
        let (mut m, mut from) = (MeshData::default(), vec![[0; 2]]);
        for w in &self.wears {
            add_part(&mut m, w.part, level, &self.mix, &self.face, &self.rig, w.without, &w.paint);
            from.push([m.positions.len(), m.indices.len()]);
        }
        if level == Level::Far {
            self.tuck_in(&mut m, &from);
        }
        self.hang(&mut m, &from);
        self.lay(&mut m, &from, level);
        (m, from)
    }

    /// The corners of some of the parts.
    fn corners<'a>(&'a self, from: &'a [[usize; 2]], list: &'a [&str]) -> impl Iterator<Item = usize> + 'a {
        self.wears.iter().enumerate().filter(move |(_, w)| list.contains(&w.part.name)).flat_map(move |(i, _)| from[i][0]..from[i + 1][0])
    }

    /// [r45-polish] What hangs around both legs goes ahead with the leading
    /// thigh and back with the trailing one ([`pose::LEAD`], [`pose::TAIL`]);
    /// at the sides with its own. (Shared out between the two its front and back
    /// stood still, and at every step the legs came out.)
    fn hang(&self, m: &mut MeshData, from: &[[usize; 2]]) {
        let axis = self.rig.joint[bone::PELVIS].x;
        let deep = 0.24 * self.rig.side(0, bone::THIGH).distance(self.rig.side(0, bone::SHIN));
        let thigh = bone::SIDE.map(|s| s + bone::THIGH);
        for i in self.corners(from, &AROUND).collect::<Vec<_>>() {
            let (b, w, stuff) = unpack_aux(m.aux[i]);
            let out = (m.positions[i][0] - axis) / deep;
            let share = smooth(0.15, 0.85, out.abs());
            if share == 0.0 || !b.iter().zip(w).any(|(b, w)| thigh.contains(b) && w > 0.0) {
                continue;
            }
            let mut all = [0.0; super::SLOTS];
            for (b, w) in b.into_iter().zip(w) {
                let side = thigh.iter().position(|t| *t == b);
                let goes = if side.is_some() { w * share } else { 0.0 };
                all[b] += w - goes;
                all[if out > 0.0 { pose::LEAD } else { pose::TAIL }[side.unwrap_or(0)]] += goes;
            }
            debug_assert_eq!(stuff, Stuff::Cloth as u32);
            m.aux[i] = rig_aux_of(&all, Stuff::Cloth);
        }
    }

    /// [r45-polish] Hair that hangs down behind lies on what they wear, over its
    /// collar and over a hood that is down, and goes with the back there. (It
    /// went in at the collar and came out again between the shoulder blades.)
    /// The hair above and beside goes along with it little by little, so that a
    /// lock bends and does not break, also when the head turns.
    fn lay(&self, m: &mut MeshData, from: &[[usize; 2]], level: Level) {
        let neck = self.rig.joint[bone::NECK];
        let behind = |p: &[f32; 3]| p[0] < neck.x + 0.03;
        let hair: Vec<usize> = self.corners(from, &HANGING).filter(|i| behind(&m.positions[*i])).collect();
        let Some(low) = hair.iter().map(|i| m.positions[*i][1]).reduce(f32::min) else { return };
        let seen = |list: &[&str], outermost: bool| {
            let mut s = Behind::new(low, neck.y + 0.30);
            for (i, _) in self.wears.iter().enumerate().filter(|(_, w)| list.contains(&w.part.name)) {
                for f in m.indices[from[i][1]..from[i + 1][1]].chunks_exact(3) {
                    let f = [0, 1, 2].map(|c| m.positions[f[c] as usize]);
                    if f.iter().all(behind) {
                        s.draw(f.map(Vec3::from), outermost);
                    }
                }
            }
            s
        };
        // Where the innermost of it would be in the cloth it goes back, all its
        // layers as far, and the back holds it.
        let (cloth, mut push) = (seen(&OVER, true), seen(&HANGING, false));
        for (hair, cloth) in push.rows.iter_mut().flatten().zip(cloth.rows.iter().flatten()) {
            *hair = (*hair - cloth + ON_IT[level as usize]).max(0.0);
        }
        let mut held = Behind { low, rows: push.rows.iter().map(|r| r.map(|p| f32::from(u8::from(p > 0.0)))).collect() };
        push.hand_on(0.45, 0.20, 0.40);
        held.hand_on(1.0 / 0.16, 0.0, 1.0 / 0.10);
        let hat = self.corners(from, &HATS).map(|i| m.positions[i]).filter(|p| p[0] < neck.x).map(|p| p[1]).fold(f32::MAX, f32::min);
        for i in hair {
            let p = Vec3::from(m.positions[i]);
            // (What comes down before the ears hangs before the shoulders, and
            // what is under a hat stays there.)
            let share = smooth(-0.30, 0.0, (neck.x - p.x) / p.z.abs().max(0.01)) * smooth(0.0, 0.10, hat - p.y);
            m.positions[i][0] -= push.at(p) * share;
            // Below the neck it sees as much of the sky as the back it lies on.
            // (Its own shade is that of hair inside of a coat: black.)
            let sky = if level == Level::Far { &mut m.colors[i][3] } else { &mut m.tangents[i][2] };
            *sky = sky.max(0.92 * share * smooth(0.06, 0.0, p.y - neck.y));
            let (b, w, stuff) = unpack_aux(m.aux[i]);
            let mut all = [0.0; super::SLOTS];
            b.iter().zip(w).for_each(|(b, w)| all[*b] += w);
            let goes = (held.at(p) * share - all[bone::CHEST]).clamp(0.0, all[bone::HEAD]);
            if goes > 0.0 {
                all[bone::HEAD] -= goes;
                all[bone::CHEST] += goes;
                let stuff = [Stuff::Hair, Stuff::WavyHair, Stuff::CoilyHair].into_iter().find(|s| *s as u32 == stuff).expect("hair");
                m.aux[i] = rig_aux_of(&all, stuff);
            }
        }
    }

    /// At the far level's few corners a top fits so loosely that what is on
    /// the legs came out through it, dark specks along a light shirt's hem:
    /// what is under the top there is drawn in by a few centimeters.
    fn tuck_in(&self, m: &mut MeshData, from: &[[usize; 2]]) {
        let hem = self.corners(from, &TOPS).filter(|i| !on_an_arm(m.aux[*i])).map(|i| m.positions[i][1]).fold(f32::MAX, f32::min);
        let axis = self.rig.joint[bone::PELVIS].x;
        for i in self.corners(from, &LEGS).collect::<Vec<_>>() {
            let p = &mut m.positions[i];
            let k = 1.0 - 0.28 * ((p[1] - hem) / 0.02).clamp(0.0, 1.0);
            (p[0], p[2]) = (axis + (p[0] - axis) * k, p[2] * k);
        }
    }

    /// The parts put together at a level, standing as they were drawn.
    pub fn mesh(&self, level: Level) -> MeshData {
        let mut m = self.put_together(level).0;
        // What they wear lies flat on what they sit or lie on.
        if let Some((doing, on)) = pose::resting(self.stance) {
            pose::press(&mut m, &self.rig, doing, on);
        }
        m
    }

    /// The names of the parts, for the tests.
    #[cfg(test)]
    pub(crate) fn parts(&self) -> Vec<&'static str> {
        self.wears.iter().map(|w| w.part.name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::pose::{Act, Doing};
    use super::*;
    use crate::people::{Duty, YEARS};
    use crate::people_near::NearExtras;

    impl Look {
        /// The faces of one of its parts, but those of the arms.
        fn faces(&self, name: &str, level: Level) -> Vec<[Vec3; 3]> {
            let i = self.wears.iter().position(|w| w.part.name == name).expect("a part of it");
            let (m, from) = self.put_together(level);
            m.indices[from[i][1]..from[i + 1][1]].chunks_exact(3).filter(|t| !t.iter().any(|i| on_an_arm(m.aux[*i as usize]))).map(|t| [0, 1, 2].map(|i| m.positions[t[i] as usize].into())).collect()
        }

        /// The same of a few of its parts, while they are doing something.
        fn faces_of(&self, names: &[&str], level: Level, bones: &pose::Bones) -> Vec<[Vec3; 3]> {
            let (m, from) = self.put_together(level);
            let duals = bones.map(|b| b.dual());
            let at = |i: u32| pose::pose_vertex(m.positions[i as usize].into(), Vec3::Y, m.aux[i as usize], &duals).0;
            let of = self.wears.iter().enumerate().filter(|(_, w)| names.contains(&w.part.name)).flat_map(|(i, _)| m.indices[from[i][1]..from[i + 1][1]].chunks_exact(3));
            of.map(|t| [at(t[0]), at(t[1]), at(t[2])]).collect()
        }
    }

    /// How far out faces reach along a ray from inside of them (0: it meets
    /// none).
    fn reach(faces: &[[Vec3; 3]], from: Vec3, dir: Vec3) -> f32 {
        let meets = |[a, b, c]: &[Vec3; 3]| {
            let (e, f, s) = (*b - *a, *c - *a, from - *a);
            let h = dir.cross(f);
            let k = 1.0 / e.dot(h);
            let q = s.cross(e);
            let (u, v) = (s.dot(h) * k, dir.dot(q) * k);
            (k.is_finite() && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(f.dot(q) * k)
        };
        faces.iter().filter_map(meets).fold(0.0, f32::max)
    }

    /// A top hangs over what is on the legs: just over its hem it is the top
    /// that one sees, all around. (Skirts came out through it.)
    #[test]
    fn a_top_hangs_over_what_is_on_the_legs() {
        let mut seen = std::collections::BTreeMap::<_, usize>::new();
        let mut afar = (0, 0);
        for i in 0..900u64 {
            let years = YEARS[(i % YEARS.len() as u64) as usize];
            let k = PersonKey { woman: i % 4 != 0, years, child: years < 13, build: (i / 5 % 3) as u8, outfit: [0, 4, 1, 2, 4, 0, 3][(i % 7) as usize], wear: (i * 37 % 256) as u8, fav: [(i % 22) as u8, 3], ..PersonKey::default() };
            let look = Look::of(&k, None);
            let one = |list: &[&'static str]| look.parts().into_iter().find(|p| list.contains(p));
            let (Some(top), Some(legs)) = (one(&TOPS[..7]), one(&LEGS)) else { continue };
            // (Some of each pair, on different bodies.)
            let n = seen.entry((top, legs)).or_default();
            *n += 1;
            if *n > 5 {
                continue;
            }
            for level in [Level::Far, Level::Near, Level::Closest] {
                let (over, under) = (look.faces(top, level), look.faces(legs, level));
                let hem = over.iter().flatten().map(|p| p.y).fold(f32::MAX, f32::min);
                let axis = look.rig.joint[bone::PELVIS];
                let (mut met, mut out) = (0, 0);
                for up in [0.012, 0.025, 0.04] {
                    for a in 0..48 {
                        let (s, c) = (a as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
                        let ray = |f: &[[Vec3; 3]]| reach(f, Vec3::new(axis.x, hem + up, 0.0), Vec3::new(c, 0.0, s));
                        let (o, u) = (ray(&over), ray(&under));
                        met += usize::from(o > 0.0 && u > 0.0);
                        out += usize::from(o > 0.0 && u > o);
                    }
                }
                // (From afar, on a dozen corners, here and there. What is open
                // in front, or gathered at the hem, shows them as it should.)
                if level == Level::Far {
                    afar = if ["jacket", "sweater"].contains(&top) { afar } else { (afar.0 + out, afar.1 + met) };
                    continue;
                }
                assert!(met > 90 && out * 40 <= met, "{legs} out of {top} at {out} of {met} places, {level:?}: {k:?}");
            }
        }
        assert!(afar.0 * 9 <= afar.1, "what is on the legs comes out at {} of {} places from afar", afar.0, afar.1);
        assert!(seen.keys().filter(|(_, legs)| *legs == "skirt").count() >= 2 && seen.len() >= 12, "{seen:?}");
    }

    /// [r45-polish] And it does at every step and however they stand: neither
    /// the leading leg comes out through the front of a coat, a dress or a skirt
    /// nor the trailing one through its back, nor a foot set apart at the side.
    #[test]
    fn a_hem_goes_with_both_legs() {
        let mut worn = std::collections::BTreeMap::<&str, (usize, usize, usize)>::new();
        for i in 0..400u64 {
            let years = YEARS[(i % YEARS.len() as u64) as usize];
            let k = PersonKey { woman: i % 3 != 0, years, child: years < 13, build: (i / 5 % 3) as u8, outfit: (i % 7) as u8, wear: (i * 37 % 256) as u8, ..PersonKey::default() };
            let look = Look::of(&k, None);
            let Some(over) = look.parts().into_iter().find(|p| ["coat", "dress", "skirt"].contains(p)) else { continue };
            let n = worn.entry(over).or_default();
            if n.0 >= 5 {
                continue;
            }
            n.0 += 1;
            let legs = ["pants", "jeans", "shorts", "shins", "skirt"].into_iter().filter(|p| *p != over).collect::<Vec<_>>();
            let steps = (0..8).map(|i| Act { pace: 1.0, phase: i as f32 / 8.0, ..Act::default() });
            let stands = (0..10u32).map(|i| Act { seed: i * 7 + n.0 as u32, time: i as f32 * 3.1, doing: if i % 4 == 3 { Doing::Talk } else { Doing::Up }, ..Act::default() });
            for act in steps.chain(stands) {
                let bones = pose::bones(&look.rig, &act);
                let (cloth, under) = (look.faces_of(&[over], Level::Closest, &bones), look.faces_of(&legs, Level::Closest, &bones));
                let hips = bones[bone::PELVIS].at(look.rig.joint[bone::PELVIS]);
                let hem = cloth.iter().flatten().map(|p| p.y).fold(f32::MAX, f32::min);
                for up in [0.03, 0.07, 0.12] {
                    for a in 0..40 {
                        let (s, c) = (a as f32 / 40.0 * std::f32::consts::TAU).sin_cos();
                        let ray = |f: &[[Vec3; 3]]| reach(f, Vec3::new(hips.x, hem + up, 0.0), Vec3::new(c, 0.0, s));
                        let (o, u) = (ray(&cloth), ray(&under));
                        n.1 += usize::from(o > 0.0 && u > 0.0);
                        n.2 += usize::from(o > 0.0 && u > o + 0.002);
                    }
                }
            }
        }
        println!("{worn:?}");
        assert_eq!(worn.len(), 3, "{worn:?}");
        assert!(worn.values().all(|(_, met, out)| *met > 300 && out * 100 <= *met), "(seen, met, come out) {worn:?}");
    }

    /// [r45-polish] Seen from behind, long hair lies on whatever they wear,
    /// standing and walking; and none that has gone in under a collar for 3 cm
    /// comes out again below. (It did between the shoulder blades, a tuft.)
    #[test]
    fn long_hair_lies_on_what_they_wear() {
        let mut worn = std::collections::BTreeMap::<(&str, &str), (usize, usize, usize, usize)>::new();
        let (mut whole, mut torn, mut worst, mut hats) = (0.0, 0.0, 0.0f32, 0);
        for i in 0..1400u64 {
            let years = YEARS[(i % YEARS.len() as u64) as usize];
            let style = [HairStyle::Long, HairStyle::Bun, HairStyle::Short][(i % 3) as usize].index();
            let k = PersonKey { style, woman: i % 4 != 0, years, child: years < 13, build: (i / 5 % 3) as u8, outfit: (i / 2 % 7) as u8, wear: (i * 37 % 256) as u8, ..PersonKey::default() };
            let look = Look::of(&k, Some(i as u32));
            let one = |list: &[&'static str]| look.parts().into_iter().find(|p| list.contains(p));
            let (Some(hair), Some(top)) = (one(&HANGING), one(&OVER)) else { continue };
            let n = worn.entry((hair, top)).or_default();
            if n.0 >= 4 {
                continue;
            }
            n.0 += 1;
            // The same hair, on nobody's clothes.
            let mut bare = Look::of(&k, Some(i as u32));
            bare.wears.retain(|w| !OVER.contains(&w.part.name));
            if look.parts().iter().any(|p| HATS.contains(p)) {
                hats += 1;
                let [(m, was), (b, from)] = [bare.put_together(Level::Closest), look.put_together(Level::Closest)];
                let rim = look.corners(&from, &HATS).map(|i| b.positions[i]).filter(|p| p[0] < look.rig.joint[bone::NECK].x).map(|p| p[1]).fold(f32::MAX, f32::min);
                assert!(bare.corners(&was, &[hair]).zip(look.corners(&from, &[hair])).all(|(i, j)| m.positions[i][1] < rim || (m.positions[i] == b.positions[j] && m.aux[i] == b.aux[j])), "{hair} moves under a hat");
            }
            let acts = [Act::default(), Act { pace: 1.0, phase: 0.3, ..Act::default() }, Act { doing: Doing::Phone, time: 4.0, seed: i as u32, ..Act::default() }, Act { doing: Doing::Talk, time: 2.0, seed: i as u32, ..Act::default() }];
            for (act, level) in acts.iter().flat_map(|a| [(a, Level::Near), (a, Level::Closest)]) {
                let bones = pose::bones(&look.rig, act);
                let (cloth, under) = (look.faces_of(&[top], level, &bones), look.faces_of(&[hair], level, &bones));
                let (mut all, mut bad) = (0.0, 0.0);
                for (f, was) in under.iter().zip(bare.faces_of(&[hair], level, &bones)) {
                    let area = (was[1] - was[0]).cross(was[2] - was[0]).length();
                    let long = |f: &[Vec3; 3], c: usize| f[c].distance(f[(c + 1) % 3]).max(1e-9);
                    all += area;
                    bad += if (0..3).all(|c| (0.6..1.5).contains(&(long(f, c) / long(&was, c)))) { 0.0 } else { area };
                }
                (whole, torn, worst) = (whole + all, torn + bad, worst.max(bad / all));
                let neck = look.rig.joint[bone::NECK];
                let chest = &bones[bone::CHEST];
                for z in -7..=7 {
                    let mut gone = 0;
                    for down in -4..=30 {
                        let from = chest.at(neck + Vec3::new(0.0, down as f32 * -0.01, z as f32 * 0.01));
                        let ray = |f: &[[Vec3; 3]]| reach(f, from, chest.q * Vec3::NEG_X);
                        let (o, u) = (ray(&cloth), ray(&under));
                        if o > 0.0 && u > 0.0 {
                            n.1 += 1;
                            n.2 += usize::from(u < o);
                            n.3 += usize::from(gone >= 3 && u > o + 0.001);
                            gone = if u < o { gone + 1 } else if gone < 3 { 0 } else { gone };
                        }
                    }
                }
            }
        }
        for hair in ["hair_long", "hair_flatlong"] {
            for level in [Level::Far, Level::Near, Level::Closest] {
                let k = PersonKey { style: HairStyle::Long.index(), woman: true, ..PersonKey::default() };
                let looks = (0..400u64).map(|i| Look::of(&PersonKey { outfit: (i % 7) as u8, wear: (i * 37 % 256) as u8, ..k }, None));
                let look = looks.into_iter().find(|l| l.parts().contains(&hair)).expect(hair);
                let (m, from) = look.put_together(level);
                let neck = look.rig.joint[bone::NECK];
                let sky: Vec<f32> = look.corners(&from, &[hair]).filter(|i| m.positions[*i][0] < neck.x - 0.05 && m.positions[*i][1] < neck.y).map(|i| if level == Level::Far { m.colors[i][3] } else { m.tangents[i][2] }).collect();
                // (Beside the neck it is half in its shade.)
                assert!(!sky.is_empty() && sky.iter().all(|s| *s > 0.6), "{hair} on a back, {level:?}, is as dark as {sky:?}");
            }
        }
        for (of, (looks, met, hid, again)) in &worn {
            println!("{of:?}: {looks} looks, {met} places, {hid} under the cloth, {again} out of it again");
        }
        assert!(worn.len() >= 20, "{:?}", worn.keys());
        let of = |hair: &[&str]| worn.iter().filter(|((h, _), _)| hair.contains(h)).fold([0; 3], |a, (_, n)| [a[0] + n.1, a[1] + n.2, a[2] + n.3]);
        let (loose, all) = (of(&["hair_long"]), of(&HANGING));
        assert!(loose[0] > 50_000 && loose[1] * 100 <= loose[0], "of {} places of long hair {} are under the cloth", loose[0], loose[1]);
        assert!(all[2] * 200 <= all[0], "of {} places {} come out from under it again", all[0], all[2]);
        // (Where it parts, behind the shoulder and before it, a lock may.)
        println!("{:.1} % of it torn or squeezed, on one {:.1} %; {hats} with a hat", 100.0 * torn / whole, 100.0 * worst);
        assert!(torn < 0.06 * whole && worst < 0.30 && hats > 10, "{torn} of {whole} torn or squeezed, {worst} on one, {hats} with a hat");
    }

    /// Hair and skin stay under a hat, on every kind of head.
    #[test]
    fn nothing_comes_out_through_a_hat() {
        let mut hats = [0; 4];
        for i in 0..1500u64 {
            let years = YEARS[(i % YEARS.len() as u64) as usize];
            let k = PersonKey { style: (i % 5) as u8, woman: i % 2 == 0, years, child: years < 13, build: (i / 3 % 3) as u8, outfit: [2, 5, 0][(i % 3) as usize], wear: (i * 37 % 256) as u8, skin: (i % 10) as u8, ..PersonKey::default() };
            let k = PersonKey { duty: [Duty::Own, Duty::Own, Duty::Site, Duty::Own, Duty::Own, Duty::Fire][(i % 6) as usize], ..k };
            let look = Look::of(&k, Some(i as u32));
            let Some((n, hat)) = HATS.iter().enumerate().find(|(_, h)| look.parts().contains(h)) else { continue };
            let n = &mut hats[n];
            *n += 1;
            if *n > 12 {
                continue;
            }
            let under: Vec<_> = look.parts().into_iter().filter(|p| *p == "head" || p.starts_with("hair")).collect();
            assert!(under.iter().all(|p| ["head", "hair_flat", "hair_flatlong"].contains(p)), "{under:?} under a hat");
            for level in [Level::Near, Level::Closest] {
                let (over, under) = (look.faces(hat, level), under.iter().flat_map(|p| look.faces(p, level)).collect::<Vec<_>>());
                let top = over.iter().flatten().fold(Vec3::MIN, |a, p| a.max(*p)).y;
                let from = Vec3::new(look.rig.joint[bone::HEAD].x, top - 0.10 * look.rig.joint[bone::HEAD].y / 1.55, 0.0);
                let (mut met, mut out) = (0, 0);
                for a in 0..40 {
                    for up in [0.35f32, 0.6, 0.9, 1.2] {
                        let (s, c) = (a as f32 / 40.0 * std::f32::consts::TAU).sin_cos();
                        let dir = Vec3::new(c * up.cos(), up.sin(), s * up.cos());
                        let (o, u) = (reach(&over, from, dir), reach(&under, from, dir));
                        met += usize::from(o > 0.0);
                        out += usize::from(o > 0.0 && u > o + 0.0005);
                    }
                }
                assert!(met > 150 && out * 60 <= met, "{under_} out of a {hat} at {out} of {met} places, {level:?}: {k:?}", under_ = "hair or skin");
            }
        }
        assert!(hats.iter().all(|n| *n > 12), "{hats:?} {HATS:?}");
    }

    /// With its hood up a hoodie has none on its back: neither that cloth nor
    /// its lining (which stayed, black, on the shoulders).
    #[test]
    fn a_raised_hood_is_off_the_back() {
        let base = PersonKey { outfit: 1, ..PersonKey::default() };
        let look = Look::near(&NearKey { base, extras: NearExtras { hood_up: true, ..NearExtras::NONE }, face: 3 });
        let worn = look.wears.iter().find(|w| w.part.name == "hoodie").expect("a hoodie");
        let hood = worn.without.expect("no hood on its back");
        let l = &worn.part.levels[Level::Closest as usize];
        let of_it = |f: &&[u16]| f.iter().all(|&i| worn.part.band[i as usize] % INSIDE == hood);
        let all = l.indices.len() / 3;
        let its = l.indices.chunks_exact(3).filter(of_it).count();
        let mut m = MeshData::default();
        add_part(&mut m, worn.part, Level::Closest, &look.mix, &look.face, &look.rig, worn.without, &worn.paint);
        assert!(its > 200, "{its} faces of a hood");
        assert_eq!(m.indices.len() / 3, all - its);
    }

    /// A raised hood hangs from the neck of its hoodie: whoever bows or turns
    /// the head shows no neck between the two, nor any hair out of it.
    #[test]
    fn a_raised_hood_is_sewn_on() {
        for i in 0..18u64 {
            let years = YEARS[(i % YEARS.len() as u64) as usize];
            let base = PersonKey { outfit: 1, style: (i % 7) as u8, woman: i % 2 == 0, years, child: years < 13, build: (i / 3 % 3) as u8, ..PersonKey::default() };
            let look = Look::near(&NearKey { base, extras: NearExtras { hood_up: true, ..NearExtras::NONE }, face: i as u32 });
            for (n, doing) in [Doing::Up, Doing::Phone, Doing::Talk, Doing::Bench].into_iter().enumerate() {
                let bones = pose::bones(&look.rig, &Act { doing, time: 3.0 + 5.3 * (n as f32 + i as f32), seed: i as u32, ..Act::default() });
                let neck = bones[bone::NECK].at(look.rig.joint[bone::NECK].lerp(look.rig.joint[bone::HEAD], 0.4));
                // Around the back, from one shoulder to the other. (A turned
                // head has its face over the shoulder.)
                let chest = bones[bone::CHEST].q * Vec3::X;
                let ahead = chest.z.atan2(chest.x);
                for level in [Level::Near, Level::Closest] {
                    let (cloth, bare) = (look.faces_of(&["hood", "hoodie"], level, &bones), look.faces_of(&["head", "hair_flat"], level, &bones));
                    let mut out = Vec::new();
                    for (a, up) in (-20..=20).flat_map(|a| [-0.35f32, -0.15, 0.05, 0.25, 0.5].map(|up| (a as f32 * 0.065 + std::f32::consts::PI, up))) {
                        let (s, c) = (ahead + a).sin_cos();
                        let dir = Vec3::new(c * up.cos(), up.sin(), s * up.cos());
                        if reach(&bare, neck, dir) > reach(&cloth, neck, dir) {
                            out.push((a.to_degrees() as i32, up));
                        }
                    }
                    assert!(out.is_empty(), "bare at {out:?}, {doing:?}, {level:?}: {base:?}");
                }
            }
        }
    }

    /// The seven styles of the sim are more than seven heads of hair: each has
    /// at least two cuts, and all of it lies flat under a hat.
    #[test]
    fn a_style_has_several_cuts() {
        let mut cuts: [std::collections::BTreeSet<Option<&str>>; 7] = Default::default();
        for i in 0..4000u64 {
            let k = PersonKey { style: (i % 7) as u8, woman: i % 2 == 0, years: 18 + (i * 13 % 60) as u8, skin: (i % 10) as u8, ..PersonKey::default() };
            let (h, african) = (hash2(i, 9), [0.0, 0.8][(i / 14 % 2) as usize]);
            let cut = hair_cut(&k, h, african, OverHead::Nothing).0;
            assert!(!k.woman || cut != Some("hair_ring"), "a woman bald the way men go bald: {k:?}");
            cuts[k.style as usize].insert(cut);
            let under = [OverHead::Hat, OverHead::Hood].map(|over| hair_cut(&k, h, african, over).0);
            assert!(matches!(under, [None | Some("hair_flat" | "hair_flatlong"), None | Some("hair_flat")]), "{under:?} under a hat and in a hood");
        }
        for (style, c) in HairStyle::ALL.iter().zip(&cuts) {
            assert!(c.len() >= 2, "{style:?}: {c:?}");
        }
    }

    /// [r45-polish] The numbers a look is told by are small enough for a
    /// triangle to bring them to its pixels as they are, give or take some
    /// steps of a float.
    #[test]
    fn a_look_is_told_in_small_numbers() {
        for i in 0..60u64 {
            let years = 6 + (i * 7 % 75) as u8;
            let k = PersonKey { woman: i % 2 == 0, years, child: years < 13, style: (i % 7) as u8, skin: (i % 10) as u8, outfit: (i % 5) as u8, ..PersonKey::default() };
            let (m, _) = Look::of(&k, Some(i as u32)).put_together(Level::Closest);
            for n in m.tangents.iter().flat_map(|t| [t[0], t[2], t[3]]) {
                assert!(n.fract() != 0.0 || [1.0 - 1e-6, 1.0 + 1e-6].iter().all(|off| (n * off + 0.5) as u32 == n as u32), "{n}: {k:?}");
            }
        }
    }

    /// Beards and stubble are for men: nobody else has a hair on the chin.
    #[test]
    fn only_men_have_beards() {
        let mut beards = 0;
        for i in 0..3000u64 {
            let years = 6 + (i % 75) as u8;
            let k = PersonKey { woman: i % 2 == 0, years, child: years < 13, style: (i % 7) as u8, build: (i % 3) as u8, skin: (i % 10) as u8, ..PersonKey::default() };
            let (marks, bearded) = (FaceMarks::of(&k, i), Look::of(&k, Some(i as u32)).parts().contains(&"beard"));
            assert!(!(k.woman || years < 16) || marks.stubble == 0.0 && !bearded, "{k:?}");
            assert_eq!(marks.lines > 0.0, years > 32, "lines of age: {k:?}");
            beards += u32::from(bearded);
        }
        assert!((60..300).contains(&beards), "{beards} beards among 1500 men and boys");
    }

    /// Each step of skin gives back less light than the one before, in every
    /// color, and the palest no more than skin does.
    #[test]
    fn skin_deepens_step_by_step() {
        let all: Vec<Rgb> = (0..SKIN_STEPS).map(skin_of).collect();
        assert!(all[0][0] < 0.66 && all[0][2] < 0.36, "{:?}", all[0]);
        for (a, b) in all.iter().zip(&all[1..]) {
            assert!((0..3).all(|i| b[i] < a[i]), "{a:?} then {b:?}");
        }
    }
}
