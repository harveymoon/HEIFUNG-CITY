//! [r45-people] Cloth: what it is woven of, how it is dyed, its pattern, and
//! what is sewn on it.
//!
//! A garment's mesh is only its cut. Weave, pattern, seams, pockets, buttons
//! and zippers are drawn by the shader (`nd_app`
//! `render/people_surface.wgsl`) in the garment's own cloth coordinates,
//! which count in meters from where a tailor would
//! (`tools/people/cuts.py`, `Cut._unwrap`): the numbers of the enums here
//! are what tells it which. From some forty meters on none of that can be
//! seen and [`Cloth::from_afar`] is all there is.

use super::body::packed;
use nd_sim::looks::{linear, COLORS};

pub type Rgb = [f32; 3];

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    crate::color::mix(a, b, t)
}

pub fn mul(c: Rgb, k: f32) -> Rgb {
    c.map(|v| (v * k).clamp(0.0, 1.0))
}

pub fn light(c: Rgb) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

/// What it is made of (the shader's table of cloths goes by the numbers; the
/// first eight are layers of its pictures).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Fabric {
    Jersey = 0,
    Poplin = 1,
    Sweat = 2,
    Knit = 3,
    Denim = 4,
    Wool = 5,
    Twill = 6,
    Leather = 7,
    /// A shell jacket's, a pack's.
    Nylon = 8,
    Canvas = 9,
    /// Ribbed cuffs and necks.
    Rib = 10,
    /// Soles, plastic.
    Rubber = 11,
    /// A tie's, some dresses'.
    Satin = 12,
    /// The reflective band on a work jacket.
    Tape = 13,
    /// Lenses.
    Gloss = 14,
}

/// How its second color lies on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pattern {
    /// None; the second color is that of cords and threads.
    Plain = 0,
    Heather = 1,
    Stripes = 2,
    FineStripes = 3,
    Plaid = 4,
    Pinstripe = 5,
    Dots = 6,
    /// A picture on the chest, one of eight by the phase.
    Print = 7,
    /// The upper chest in the second color.
    Block = 8,
    /// Denim worn pale over the thighs and knees.
    Faded = 9,
    Gingham = 10,
    Herringbone = 11,
    Floral = 12,
    /// Across, as ties have them.
    Slanted = 13,
    /// A vest over it, one of `VEST_*` by the phase: the second color is that
    /// of the top under it, on the sleeves and in the V at the neck.
    Vest = 14,
    /// Reflective tape around the body, the sleeves and the legs, its edges
    /// in the second color.
    Taped = 15,
    /// An apron over it, in the second color.
    Apron = 16,
    /// A player's number on the back and the chest, by the phase.
    Number = 17,
}

/// [`Pattern::Vest`]s: hi-vis with tape; the police's and the medics' with
/// their word on the back and the chest; a life vest with its straps.
pub const VEST_SITE: u8 = 0;
pub const VEST_POLICE: u8 = 1;
pub const VEST_MEDIC: u8 = 2;
pub const VEST_LIFE: u8 = 3;

/// What is sewn on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Sewn {
    Nothing = 0,
    Tee = 1,
    Sweater = 2,
    Hoodie = 3,
    Shirt = 4,
    SuitJacket = 5,
    ZipJacket = 6,
    Coat = 7,
    Jeans = 8,
    Chinos = 9,
    Puffer = 10,
    Dress = 11,
    DenimJacket = 12,
    Collar = 13,
    Cuff = 14,
    Cap = 15,
    Sneaker = 16,
    Shoe = 17,
    Boot = 18,
    Sole = 19,
    ZipHoodie = 20,
    WorkPants = 21,
    Shorts = 22,
    Skirt = 23,
    /// A vest's edges, its closing and pockets.
    Vest = 24,
    /// A helmet's shield in front, and its band of tape.
    Helmet = 25,
}

#[derive(Clone, Copy, Debug)]
pub struct Cloth {
    pub fabric: Fabric,
    pub color: Rgb,
    pub pattern: Pattern,
    pub second: Rgb,
    pub sewn: Sewn,
    /// 0 to 7: where on the bolt it was cut, which of the prints it has.
    pub phase: u8,
}

impl Cloth {
    pub fn new(fabric: Fabric, color: Rgb) -> Self {
        // (Thread shows a little on any cloth.)
        let second = if light(color) > 0.25 { mul(color, 0.7) } else { mix(mul(color, 1.6), [0.5; 3], 0.06) };
        Cloth { fabric, color, pattern: Pattern::Plain, second, sewn: Sewn::Nothing, phase: 0 }
    }

    pub fn with(self, pattern: Pattern, second: Rgb) -> Self {
        Cloth { pattern, second, ..self }
    }

    pub fn sewn(self, sewn: Sewn) -> Self {
        Cloth { sewn, ..self }
    }

    /// The same colors in another weave, nothing sewn on.
    pub fn woven(self, fabric: Fabric) -> Self {
        Cloth { fabric, sewn: Sewn::Nothing, ..self }
    }

    pub fn phase(self, phase: u8) -> Self {
        Cloth { phase: phase & 7, ..self }
    }

    /// The inside of it, as far as one sees in.
    pub fn lining(self) -> Self {
        Cloth::new(self.fabric, mul(self.color, 0.5))
    }

    /// The four numbers the shader draws it by.
    pub fn look(&self, tone: f32, crease: f32) -> [f32; 4] {
        let code = self.fabric as u32 | (self.pattern as u32) << 4 | (self.sewn as u32) << 9 | u32::from(self.phase & 7) << 14;
        [code as f32, tone, crease, packed(self.second)]
    }

    /// Its color where the pattern can no longer be told, at a place on it.
    pub fn from_afar(&self, uv: [f32; 2]) -> Rgb {
        let torso = uv[0].abs() < 0.5;
        let share = match self.pattern {
            Pattern::Plain | Pattern::Print | Pattern::Number => 0.0,
            Pattern::Vest => f32::from(u8::from(!torso)),
            // (In front: a corner beside the chest is half cook.)
            Pattern::Apron => f32::from(u8::from(torso && uv[0].abs() < 0.20 && uv[1] > -0.40)),
            Pattern::Taped => 0.10,
            Pattern::Heather => 0.35,
            Pattern::Stripes => 0.45,
            Pattern::FineStripes | Pattern::Slanted => 0.35,
            Pattern::Plaid => 0.42,
            Pattern::Pinstripe => 0.05,
            Pattern::Dots => 0.12,
            Pattern::Gingham => 0.50,
            Pattern::Herringbone => 0.40,
            Pattern::Floral => 0.28,
            Pattern::Block => f32::from(u8::from(uv[1] < BLOCK_AT && torso)),
            Pattern::Faded => return mul(self.color, 1.25),
        };
        mix(self.color, self.second, share)
    }
}

/// Where a two-colored top changes its color, as its cloth coordinates count.
pub const BLOCK_AT: f32 = -0.335;

/// The sim's favorite colors as cloth takes them: dyed and washed, never
/// paint. In the order of `nd_sim::looks::COLORS`, whose names and swatches
/// (what a person says they like) stay as they are.
const DYED: [[u8; 3]; COLORS.len()] = [
    [32, 102, 102],  // teal: a deep green-blue cotton
    [126, 48, 88],   // magenta: berry
    [84, 144, 170],  // cyan: washed sky blue
    [170, 120, 64],  // amber: ochre
    [88, 68, 128],   // violet: aubergine
    [124, 138, 66],  // acid green: moss
    [186, 104, 120], // hot pink: old rose
    [48, 74, 140],   // electric blue: cobalt
    [44, 44, 47],    // black
    [58, 60, 65],    // charcoal
    [221, 219, 212], // white
    [34, 42, 68],    // navy
    [86, 88, 60],    // olive
    [96, 36, 46],    // burgundy
    [180, 156, 122], // tan
    [76, 100, 132],  // denim
    [130, 132, 135], // gray
    [92, 68, 50],    // brown
    [152, 44, 42],   // red: madder
    [174, 138, 62],  // mustard
    [44, 76, 56],    // forest green
    [224, 214, 192], // cream
];

/// A favorite color, dyed.
pub fn dyed(i: u8) -> Rgb {
    linear(DYED[(i as usize).min(DYED.len() - 1)])
}

/// A favorite color at full strength, for what is small: a shoe, a cap, a
/// bag, a stripe. Only the neons shout.
pub fn accent(i: u8) -> Rgb {
    let sw = &COLORS[(i as usize).min(COLORS.len() - 1)];
    if !sw.neon {
        return dyed(i);
    }
    let c = linear(sw.srgb);
    mul(mix([light(c); 3], c, 0.86), 0.72)
}

/// A color as the eye has it (Oklab): how light it is, how far toward red
/// from green, and toward yellow from blue.
fn oklab(c: Rgb) -> [f32; 3] {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let l = [[0.4122, 0.5363, 0.0515], [0.2119, 0.6807, 0.1074], [0.0883, 0.2817, 0.6300]].map(|m| dot(m, c).max(0.0).cbrt());
    [[0.2105, 0.7936, -0.0041], [1.9780, -2.4286, 0.4506], [0.0259, 0.7828, -0.8087]].map(|m| dot(m, l))
}

/// How far apart two colors look: black and white are 1 apart.
pub fn apart(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (oklab(a), oklab(b));
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum::<f32>().sqrt()
}

/// Whether cloth of this color catches the eye in a crowd: neither dark nor
/// a shade of gray, earth or denim.
#[cfg(test)]
pub fn is_strong(c: Rgb) -> bool {
    let [light, a, b] = oklab(c);
    a.hypot(b) > 0.070 && light > 0.36
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every favorite color keeps its place and gets quieter: no cloth is as
    /// loud as the swatch on a screen, the neons least of all.
    #[test]
    fn favorites_are_dyed_not_painted() {
        let pull = |c: Rgb| c.iter().copied().fold(0.0, f32::max) - c.iter().copied().fold(1.0, f32::min);
        for (i, sw) in COLORS.iter().enumerate() {
            let (cloth, screen) = (dyed(i as u8), linear(sw.srgb));
            assert!(pull(cloth) <= pull(screen) + 0.02, "{}: {cloth:?}", sw.name);
            assert!(cloth.iter().all(|v| *v < 0.75), "{}: no cloth is paper white", sw.name);
            if sw.neon {
                assert!(pull(cloth) < 0.40 * pull(screen), "{} is still a neon: {cloth:?}", sw.name);
                assert!(pull(accent(i as u8)) > 0.45 * pull(screen), "{} as an accent", sw.name);
            }
        }
    }

    /// The numbers go into a float that holds them exactly.
    #[test]
    fn a_look_reads_back() {
        let c = Cloth::new(Fabric::Tape, [0.2, 0.3, 0.4]).with(Pattern::Slanted, [1.0, 0.0, 0.25]).sewn(Sewn::WorkPants).phase(7);
        let l = c.look(0.5, 0.25);
        let code = l[0] as u32;
        assert_eq!((code & 15, (code >> 4) & 31, (code >> 9) & 31, code >> 14), (13, 13, 21, 7));
        // (The most a code can be is still a whole number of a float's.)
        assert!((1u32 << 17) - 1 < 1 << 24);
        assert_eq!((l[1], l[2]), (0.5, 0.25));
        let n = l[3] as u32;
        assert_eq!([n >> 12, (n >> 6) & 63, n & 63], [63, 0, 32]);
        assert_eq!(l[3] as u32 as f32, l[3]);
    }
}
