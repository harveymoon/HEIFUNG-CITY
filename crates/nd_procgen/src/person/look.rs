//! [r45-people] Who a key is: a body, a face, clothes and their colors.
//!
//! Everything that shapes someone comes from the [`PersonKey`] alone, so the
//! far, near and closest figure are one body in the same clothes; only the
//! face takes a seed of its own ([`crate::people_near::NearKey::face`]), and
//! only close by.
//!
//! **Everyone is dressed, always.** [`outfit`] is the one place that says who
//! wears what, and every outfit has a top, something on the legs and shoes;
//! skin parts are cut to what those leave open.

use super::body::{add_part, Body, Rig, Spot, Stuff};
use crate::hash::hash2;
use crate::people::{hair_rgb, worn, PersonKey, OUTFIT_SWIM, SKIN_STEPS};
use crate::MeshData;
use nd_people::{corner, part, Level, Part, INSIDE};
use nd_sim::looks::{linear, skin_srgb, HairStyle, Outfit, CHILD_FIGURE_CROWN_M, COLORS, FIGURE_CROWN_M};

type Rgb = [f32; 3];
type Paint = Box<dyn Fn(Spot) -> Rgb + Send + Sync>;

/// A part someone is made of or wears.
struct Wear {
    part: &'static Part,
    stuff: Stuff,
    paint: Paint,
}

pub struct Look {
    pub rig: Rig,
    /// What a bag or an umbrella may match.
    pub accent: Rgb,
    mix: [f32; corner::COUNT],
    face: Vec<f32>,
    wears: Vec<Wear>,
}

/// 0..1 from a word and a number.
fn chance(h: u64, n: u64) -> f32 {
    (hash2(h, 0x6C6F_6F6B ^ n) % 65_536) as f32 / 65_536.0
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    crate::color::mix(a, b, t)
}

fn mul(c: Rgb, k: f32) -> Rgb {
    c.map(|v| (v * k).clamp(0.0, 1.0))
}

/// A word from everything in a key that is the same standing, sitting and
/// riding: what someone wears does not change when they sit down.
fn word(k: &PersonKey) -> u64 {
    let a = u64::from_le_bytes([k.style, k.build, k.skin, k.hair, k.fav[0], k.fav[1], k.wear, k.woman as u8]);
    hash2(a, u64::from(k.years) | u64::from(k.outfit.min(8)) << 8)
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
            "lids" => 0.1,
            "calm" | "smile" => 0.2,
            n => {
                let much = if n.starts_with("asym") { 0.10 } else if child { 0.12 } else { 0.17 };
                (normal(i as u64) * much).clamp(-0.45, 0.45)
            }
        })
        .collect()
}

/// The sim's skin tone (a step of `SKIN_STEPS`) as skin gives light back.
/// The sim's tones are drawn for portraits on a screen; under a sun the
/// palest of them would be porcelain. Real skin gives back about 0.62, 0.43
/// and 0.33 of the red, green and blue light where it is palest, and a tenth
/// of that where it is deepest.
fn skin_of(step: u8) -> Rgb {
    let tone = (f32::from(step.min(SKIN_STEPS - 1)) + 0.5) / f32::from(SKIN_STEPS);
    let c = mul(linear(skin_srgb(tone)), 0.66 + 0.34 * smooth(0.30, 1.0, tone));
    let pale = smooth(0.30, 0.0, tone);
    [c[0], c[1] * (1.0 - 0.10 * pale), c[2] * (1.0 - 0.12 * pale)]
}

/// A hair color as a head of hair shows it: between the strands it is dark,
/// so all of it is deeper and duller than one lock; a dye sits on dark hair.
fn strands(c: Rgb, dyed: bool) -> Rgb {
    let l = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
    let (dull, light) = if dyed { (0.35, 0.42) } else { (0.25, 0.60) };
    mul(mix(c, [l; 3], dull), light)
}

// ── clothes ──────────────────────────────────────────────────────────────────

/// A favorite color as cloth takes it: dyed and washed, never paint.
pub fn cloth(i: u8) -> Rgb {
    let sw = &COLORS[(i as usize).min(COLORS.len() - 1)];
    let c = linear(sw.srgb);
    let l = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
    // The neons lose most of their pull, and half their light.
    let (keep, light) = if sw.neon { (0.42, 0.42) } else { (0.75, 0.80) };
    mul(c.map(|v| l + (v - l) * keep), light)
}

/// Neutral tops, pants and shoes, linear.
const PLAIN: [Rgb; 10] = [[0.55, 0.54, 0.51], [0.32, 0.32, 0.33], [0.16, 0.165, 0.17], [0.045, 0.047, 0.052], [0.016, 0.016, 0.018], [0.020, 0.028, 0.066], [0.085, 0.090, 0.045], [0.38, 0.31, 0.22], [0.095, 0.022, 0.032], [0.13, 0.19, 0.28]];
const LEGS: [Rgb; 10] = [[0.018, 0.030, 0.068], [0.018, 0.030, 0.068], [0.045, 0.080, 0.150], [0.115, 0.175, 0.265], [0.013, 0.013, 0.015], [0.013, 0.013, 0.015], [0.040, 0.041, 0.045], [0.27, 0.21, 0.135], [0.070, 0.074, 0.038], [0.070, 0.044, 0.028]];
const SHOES: [Rgb; 6] = [[0.52, 0.52, 0.50], [0.016, 0.016, 0.018], [0.17, 0.17, 0.175], [0.022, 0.030, 0.062], [0.095, 0.052, 0.030], [0.45, 0.44, 0.41]];

fn pick(list: &[Rgb], t: f32) -> Rgb {
    list[((t * list.len() as f32) as usize).min(list.len() - 1)]
}

/// Who wears what: the parts of a top and of what is on the legs.
struct Outfitted {
    top: &'static str,
    short_sleeves: bool,
    legs: &'static str,
    short_legs: bool,
}

/// The cuts there are so far stand in for the sim's six outfits: a T-shirt,
/// or a sweater for everything warmer, over pants. On a beach grown-ups and
/// children alike wear a T-shirt and shorts (a child never less than that).
fn outfit(k: &PersonKey) -> Outfitted {
    let h = word(k);
    let beach = k.outfit == OUTFIT_SWIM;
    let o = Outfit::ALL[(k.outfit as usize).min(Outfit::ALL.len() - 1)];
    let tee = beach || o == Outfit::Tee || (k.child && o == Outfit::Dress);
    let shorts = beach || (tee && !k.ride && chance(h, 20) < if k.child { 0.6 } else { 0.18 });
    Outfitted { top: if tee { "tee" } else { "sweater" }, short_sleeves: tee, legs: if shorts { "shorts" } else { "pants" }, short_legs: shorts }
}

impl Look {
    /// The joints of a key's body, without the rest of its look.
    pub fn rig_of(k: &PersonKey) -> Rig {
        Rig::new(&body(k).mix(), if k.child { CHILD_FIGURE_CROWN_M } else { FIGURE_CROWN_M })
    }

    /// Someone, with a face of their own if it can be seen.
    pub fn of(k: &PersonKey, face_seed: Option<u32>) -> Look {
        let h = word(k);
        let mix_ = body(k).mix();
        let rig = Rig::new(&mix_, if k.child { CHILD_FIGURE_CROWN_M } else { FIGURE_CROWN_M });
        let f = u64::from(face_seed.unwrap_or(0));
        let mut wears = Vec::with_capacity(9);
        let mut wear = |name: &str, stuff: Stuff, paint: Paint| wears.push(Wear { part: part(name), stuff, paint });

        // Skin: redder at the lips, dark inside the mouth.
        let skin = skin_of(k.skin);
        let lips = [skin[0] * 0.86, skin[1] * 0.52, skin[2] * 0.54];
        let bare = move |s: Spot| if s.band == INSIDE { [skin[0] * 0.30, skin[1] * 0.12, skin[2] * 0.11] } else { mix(skin, lips, s.tone) };
        wear("head", Stuff::Skin, Box::new(bare));

        // Eyes: brown for most, lighter ones only with light skin.
        let e = chance(f, 31);
        let iris: Rgb = if k.skin <= 3 && e < 0.45 {
            pick(&[[0.055, 0.095, 0.150], [0.085, 0.115, 0.140], [0.060, 0.085, 0.050], [0.105, 0.070, 0.030]], chance(f, 32))
        } else {
            pick(&[[0.055, 0.026, 0.012], [0.095, 0.045, 0.018], [0.030, 0.015, 0.009]], chance(f, 32))
        };
        // (The shader draws pupil, iris and white from the texture
        // coordinates; from further off the vertex colors have to do.)
        wear("eyes", Stuff::Eye, Box::new(move |s| if s.uv[1] < 0.47 { iris } else { [0.52, 0.49, 0.46] }));

        // Hair, and brows a shade nearer the skin.
        let hair = strands(hair_rgb(k), k.hair >= 8);
        let brow = if k.hair >= 8 { [0.035, 0.022, 0.015] } else { mul(hair, 0.8) };
        let brow = mix(brow, skin, if k.child { 0.55 } else { 0.38 });
        wear("brows", Stuff::Hair, Box::new(move |_| brow));
        let style = HairStyle::ALL[(k.style as usize).min(HairStyle::ALL.len() - 1)];
        match style {
            HairStyle::Bald => {}
            HairStyle::Buzz | HairStyle::Mohawk => wear("hair_buzz", Stuff::Hair, Box::new(move |_| mix(hair, skin, 0.18))),
            _ => wear("hair_short", Stuff::Hair, Box::new(move |_| hair)),
        }

        // Clothes: muted, most of them plain; a favorite now and then.
        let o = outfit(k);
        let fav = k.fav.map(cloth);
        let top = worn(if chance(h, 21) < 0.55 { pick(&PLAIN, chance(h, 22)) } else { fav[0] }, k.wear);
        let suit = !k.child && k.outfit as usize == Outfit::Suit.index() as usize;
        let legs = worn(if suit { pick(&PLAIN[2..6], chance(h, 23)) } else { pick(&LEGS, chance(h, 23)) }, k.wear);
        let shoe = if chance(h, 24) < 0.14 { fav[1] } else { pick(&SHOES, chance(h, 25)) };
        let hem = |c: Rgb, ribbed: f32| -> Paint { Box::new(move |s: Spot| if s.band == INSIDE { mul(c, 0.55) } else if s.band > 0 { mul(c, ribbed) } else { c }) };
        wear(o.top, Stuff::Cloth, hem(top, 0.88));
        wear(o.legs, Stuff::Cloth, hem(legs, 0.92));
        wear(if o.short_sleeves { "arms" } else { "hands" }, Stuff::Skin, Box::new(bare));
        if o.short_legs {
            wear("shins", Stuff::Skin, Box::new(bare));
        }
        let sole = if chance(h, 26) < 0.7 { [0.50, 0.49, 0.46] } else { mul(shoe, 0.6) };
        let lace = if shoe[1] > 0.3 { [0.40, 0.40, 0.39] } else { [0.45, 0.45, 0.44] };
        wear("sneakers", Stuff::Leather, Box::new(move |s| match s.band {
            0 => sole,
            3 => lace,
            INSIDE => mul(shoe, 0.35),
            _ => shoe,
        }));
        Look { rig, accent: worn(fav[1], k.wear), mix: mix_, face: face_seed.map_or(Vec::new(), |s| face(s, k.child)), wears }
    }

    /// The parts put together at a level, standing as they were drawn.
    pub fn mesh(&self, level: Level) -> MeshData {
        let mut m = MeshData::default();
        for w in &self.wears {
            add_part(&mut m, w.part, level, &self.mix, &self.face, &self.rig, w.stuff, &w.paint);
        }
        m
    }

    /// The names of the parts, for the tests.
    #[cfg(test)]
    pub(super) fn parts(&self) -> Vec<&'static str> {
        self.wears.iter().map(|w| w.part.name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
