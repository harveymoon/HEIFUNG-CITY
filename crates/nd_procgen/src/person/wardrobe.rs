//! [r45-people] Who wears what: the sim's six outfits, each in several cuts,
//! cloths and colors, picked by the person's own word alone; and over them
//! what their work or the beach asks for ([`Duty`]).
//!
//! **Everyone is dressed, always.** [`dress`] is the one place that says who
//! wears what, and whatever it picks has a top, something on the legs and
//! shoes; skin is drawn only where those leave it open
//! ([`Dressed::short_sleeves`], [`Dressed::bare_shins`]).
//!
//! **Colors.** About three of four people go in dark, neutral, denim or muted
//! colors; a strong one now and then; neon only on what is small
//! ([`accent`]): a shoe, a cap, a bag, a print, and lit trim on a few
//! of the young. At night clothes are as dark as the street lamps leave them.

use super::body::{Painted, Spot, Stuff};
use super::cloth::{accent, apart, dyed, light, mix, mul, Cloth, Fabric, Pattern, Rgb, Sewn, VEST_LIFE, VEST_MEDIC, VEST_POLICE, VEST_SITE};
use super::look::{chance, skin_of};
use crate::people::{worn, Duty, PersonKey};
use crate::vehicles::RiderWear;
use nd_people::{Level, INSIDE};
use nd_sim::looks::{linear, HairStyle, Outfit, COLORS};

// The cloths a part is cut from, by its bands (`tools/people/cuts.py`).
/// The neck's band, a visor, a turned-up edge.
const TRIM: usize = 1;
/// Cuffs, and the waistband under a gathered hem.
const CUFFS: usize = 2;
/// The band on a work jacket; laces.
const BAND: usize = 3;
const COLLAR: usize = 5;
const HOOD: usize = 6;
const TIE: usize = 7;

/// One piece of clothing: a part and the cloth of each of its bands.
#[derive(Clone)]
pub struct Garment {
    pub part: &'static str,
    /// A band not drawn: no tie, a hood that is up.
    pub without: Option<u8>,
    stuff: Stuff,
    bands: [Cloth; 8],
    /// A band that gives light.
    lit: Option<usize>,
}

impl Garment {
    fn of(part: &'static str, c: Cloth) -> Self {
        Garment { part, without: None, stuff: Stuff::Cloth, bands: [c; 8], lit: None }
    }

    /// Of leather, rubber, plastic: nothing lies on it.
    fn hard(part: &'static str, c: Cloth) -> Self {
        Garment { stuff: Stuff::Leather, ..Garment::of(part, c) }
    }

    fn band(mut self, band: usize, c: Cloth) -> Self {
        self.bands[band] = c;
        self
    }

    /// The cloth most of it is cut from.
    pub fn main(&self) -> &Cloth {
        &self.bands[0]
    }

    pub fn painted(&self, s: &Spot) -> Painted {
        let band = (s.band as usize).min(self.bands.len() - 1);
        let main = self.bands[0];
        let c = if s.band >= INSIDE { main.lining() } else { self.bands[band] };
        let rgb = match s.level {
            // (A body has a handful of corners from afar: a dark waistband ran
            // down over half a hoodie. There it is what it is sewn to; below a
            // vest it is seen, and stays.)
            Level::Far if (band == CUFFS || self.lit == Some(band)) && main.pattern != Pattern::Vest => main.from_afar(s.uv),
            Level::Far => c.from_afar(s.uv),
            _ => c.color,
        };
        // (Trim that gives light is seen from close by only.)
        let lit = s.band < INSIDE && self.lit == Some(band) && s.level != Level::Far;
        // (1: trim, which goes out by day; a phone's screen has 0.)
        let look = if lit { [1.0, 0.0, 0.0, 0.0] } else { c.look(s.tone, s.crease) };
        Painted { color: [rgb[0], rgb[1], rgb[2], s.sky], stuff: if lit { Stuff::Lit } else { self.stuff }, look }
    }
}

/// Whoever has none of these on is barefoot.
pub const SHOES: [&str; 3] = ["sneakers", "shoes", "boots"];

/// What the body and the legs are covered with. (Not what goes over that: a
/// coat is a coat in any color.)
const TOPS_WORN: [&str; 7] = ["tee", "swimtop", "shirt", "sweater", "hoodie", "hood", "dress"];
const LEGS_WORN: [&str; 4] = ["pants", "jeans", "shorts", "skirt"];

/// Cloth closer than this to its wearer's skin ([`apart`]) looks like none.
const LIKE_SKIN: f32 = 0.10;

/// What is over the hair: it lies flat under a hat, long hair comes out below
/// it; a raised hood has all of it inside.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverHead {
    Nothing,
    Hat,
    Hood,
}

pub struct Dressed {
    pub on: Vec<Garment>,
    pub short_sleeves: bool,
    pub bare_shins: bool,
    pub over_head: OverHead,
    /// What a bag, an umbrella or a bike may match.
    pub accent: Rgb,
    /// An apron over it: the part of it that hangs free.
    pub apron: Option<Rgb>,
    /// What the hands are in.
    pub gloves: Option<Cloth>,
}

impl Dressed {
    pub fn barefoot(&self) -> bool {
        !self.on.iter().any(|g| SHOES.contains(&g.part))
    }
}

/// What someone has on from the neck to the feet, and whether the arms and
/// the shins show.
struct Clothes {
    on: Vec<Garment>,
    short_sleeves: bool,
    bare_shins: bool,
}

impl Clothes {
    /// Covered to the wrists and the ankles.
    fn long(on: Vec<Garment>) -> Self {
        Clothes { on, short_sleeves: false, bare_shins: false }
    }
}

// ── palettes, sRGB ───────────────────────────────────────────────────────────

const WHITE: [u8; 3] = [224, 222, 215];
const CREAM: [u8; 3] = [214, 204, 184];
/// (Black cloth gives back about a fortieth of the light. At a hundredth its
/// folds were lost, and whoever wore it was a hole in the picture.)
const BLACK: [u8; 3] = [44, 44, 47];
const CHARCOAL: [u8; 3] = [58, 60, 65];
const NAVY: [u8; 3] = [34, 42, 66];
const OLIVE: [u8; 3] = [78, 80, 56];
const GRAY: [u8; 3] = [116, 118, 121];

/// Tops of every day, the common ones more than once.
const TOPS: [[u8; 3]; 16] = [WHITE, WHITE, CREAM, [172, 173, 174], GRAY, CHARCOAL, CHARCOAL, BLACK, BLACK, BLACK, NAVY, NAVY, OLIVE, [172, 154, 126], [140, 160, 184], [84, 62, 49]];
const DENIMS: [[u8; 3]; 9] = [[38, 48, 74], [38, 48, 74], [58, 78, 112], [70, 94, 128], [84, 108, 142], [130, 150, 174], [44, 44, 48], [44, 44, 48], [84, 88, 94]];
const CHINOS: [[u8; 3]; 9] = [[158, 137, 104], [172, 158, 132], [36, 44, 66], [36, 44, 66], OLIVE, [96, 98, 102], BLACK, BLACK, [88, 68, 50]];
const SUITS: [[u8; 3]; 8] = [NAVY, NAVY, CHARCOAL, CHARCOAL, BLACK, [102, 105, 110], [70, 55, 45], [52, 64, 94]];
const COATS: [[u8; 3]; 9] = [[160, 122, 84], [176, 154, 122], BLACK, BLACK, CHARCOAL, NAVY, OLIVE, [120, 122, 126], [84, 38, 45]];
const SHELLS: [[u8; 3]; 9] = [BLACK, BLACK, BLACK, NAVY, NAVY, OLIVE, CHARCOAL, [92, 38, 46], [44, 74, 58]];
const WORKWEAR: [[u8; 3]; 7] = [NAVY, NAVY, [50, 52, 56], BLACK, OLIVE, [122, 88, 56], [168, 84, 36]];
const SHIRTS: [[u8; 3]; 7] = [WHITE, WHITE, WHITE, [186, 200, 218], [186, 200, 218], [218, 196, 198], [196, 198, 200]];
const LEATHERS: [[u8; 3]; 6] = [[42, 38, 36], [42, 38, 36], [42, 38, 36], [70, 47, 35], [128, 88, 56], [76, 36, 35]];
const SNEAKERS: [[u8; 3]; 8] = [[222, 220, 214], [222, 220, 214], [222, 220, 214], [38, 38, 40], [38, 38, 40], [130, 131, 133], [40, 50, 76], [190, 176, 152]];

/// The two teams on a stadium's pitch: the shirt, and what is on it.
const HOME: [[u8; 3]; 2] = [[176, 34, 38], WHITE];
const AWAY: [[u8; 3]; 2] = [[222, 220, 212], [34, 52, 104]];

fn pick<T: Copy>(list: &[T], t: f32) -> T {
    list[((t * list.len() as f32) as usize).min(list.len() - 1)]
}

/// A person as their clothes see them.
struct Who<'a> {
    k: &'a PersonKey,
    h: u64,
    years: u8,
}

impl Who<'_> {
    fn t(&self, n: u64) -> f32 {
        chance(self.h, 1000 + n)
    }

    fn one(&self, n: u64, list: &[[u8; 3]]) -> Rgb {
        linear(pick(list, self.t(n)))
    }

    fn phase(&self) -> u8 {
        (self.t(1) * 8.0) as u8
    }

    fn young(&self) -> bool {
        (14..=31).contains(&self.years)
    }

    /// A top's color: neutral for most, else their favorite, dyed.
    fn top(&self, n: u64) -> Rgb {
        if self.t(n) < if self.k.child { 0.28 } else { 0.45 } { self.one(n + 1, &TOPS) } else { dyed(self.k.fav[0]) }
    }

    /// What goes on a color in stripes or as a print: light on dark, dark on
    /// light, a loud one for some.
    fn over(&self, c: Rgb, n: u64) -> Rgb {
        let t = self.t(n);
        if t < 0.22 {
            return accent(self.k.fav[1]);
        }
        let fav = dyed(self.k.fav[1]);
        if t < 0.45 && (light(fav) - light(c)).abs() > 0.12 {
            return fav;
        }
        linear(if light(c) > 0.18 { pick(&[NAVY, BLACK, CHARCOAL], self.t(n + 1)) } else { pick(&[WHITE, CREAM, [172, 173, 174]], self.t(n + 1)) })
    }

    /// Nothing they are covered with has the color of their own skin: from a few
    /// steps away they would look bare. What has it is another common color, or
    /// for a top one they like, whichever is about as light.
    fn covered(&self, on: &mut [Garment]) {
        let skin = skin_of(self.k.skin);
        let bare = |c: Rgb| apart(c, skin) < LIKE_SKIN;
        let plain = [NAVY, [70, 94, 128], [130, 150, 174], WHITE].map(linear);
        let liked = self.k.fav.map(dyed);
        for g in on {
            let instead: Vec<Rgb> = match g.part {
                p if TOPS_WORN.contains(&p) => plain.into_iter().chain(liked).collect(),
                p if LEGS_WORN.contains(&p) => plain.to_vec(),
                _ => continue,
            };
            let instead: Vec<Rgb> = instead.into_iter().map(|c| worn(c, self.k.wear)).filter(|c| !bare(*c)).collect();
            for c in g.bands.iter_mut().flat_map(|c| [&mut c.color, &mut c.second]).filter(|c| bare(**c)) {
                let off = |o: &Rgb| (light(*o) - light(*c)).abs();
                *c = instead.iter().copied().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(linear(WHITE));
            }
        }
    }

    // ── tops ─────────────────────────────────────────────────────────────────

    fn tee(&self) -> Garment {
        let c = self.top(10);
        let plain = Cloth::new(Fabric::Jersey, c).phase(self.phase()).sewn(Sewn::Tee);
        let over = self.over(c, 12);
        let made = match self.t(14) {
            t if t < 0.40 => plain,
            t if t < 0.66 => plain.with(Pattern::Print, over),
            t if t < 0.79 => plain.with(Pattern::Stripes, over),
            t if t < 0.90 => plain.with(Pattern::Heather, mix(c, [0.45; 3], 0.45)),
            t if t < 0.95 => plain.with(Pattern::FineStripes, over),
            _ => plain.with(Pattern::Block, over),
        };
        let ring = if self.t(15) < 0.14 { over } else { mul(c, 0.94) };
        Garment::of("tee", made).band(TRIM, Cloth::new(Fabric::Rib, ring))
    }

    /// A shirt with a collar: pale for work, checked or in chambray else.
    fn shirt(&self, formal: bool) -> Garment {
        let made = if formal { self.office_cloth() } else { self.casual_cloth() }.phase(self.phase());
        Garment::of("shirt", made.sewn(Sewn::Shirt)).band(TRIM, made).band(CUFFS, made.sewn(Sewn::Cuff)).band(COLLAR, made.sewn(Sewn::Collar))
    }

    fn office_cloth(&self) -> Cloth {
        let c = self.one(20, &SHIRTS);
        let made = Cloth::new(Fabric::Poplin, c);
        match self.t(21) {
            t if t < 0.72 => made,
            t if t < 0.90 => made.with(Pattern::FineStripes, linear([112, 132, 170])),
            _ => made.with(Pattern::Gingham, linear([128, 146, 182])),
        }
    }

    fn casual_cloth(&self) -> Cloth {
        let c = self.top(22);
        match self.t(24) {
            t if t < 0.42 => {
                let ground = if light(c) > 0.25 { mul(c, 0.55) } else { c };
                Cloth::new(Fabric::Twill, ground).with(Pattern::Plaid, self.over(ground, 25))
            }
            t if t < 0.56 => Cloth::new(Fabric::Denim, self.one(27, &DENIMS[3..6])),
            t if t < 0.66 => Cloth::new(Fabric::Poplin, linear(WHITE)).with(Pattern::Gingham, dyed(self.k.fav[0])),
            _ => Cloth::new(Fabric::Poplin, c),
        }
    }

    fn hoodie(&self, up: bool, c: Rgb) -> Vec<Garment> {
        let cords = if light(c) > 0.25 { mul(c, 0.35) } else { linear(WHITE) };
        let plain = Cloth::new(Fabric::Sweat, c).with(Pattern::Plain, cords).phase(self.phase());
        let made = match self.t(32) {
            t if t < 0.50 => plain,
            t if t < 0.78 => plain.with(Pattern::Heather, mix(c, [0.42; 3], 0.45)),
            _ => plain.with(Pattern::Print, self.over(c, 33)),
        };
        let body = made.sewn(if self.t(35) < 0.32 && made.pattern != Pattern::Print { Sewn::ZipHoodie } else { Sewn::Hoodie });
        // (The hood has the ground of the cloth, not the picture.)
        let hood = Cloth { pattern: if made.pattern == Pattern::Print { Pattern::Plain } else { made.pattern }, ..made };
        let rib = Cloth::new(Fabric::Rib, mul(c, 0.92));
        let mut worn = Garment::of("hoodie", body).band(TRIM, rib).band(CUFFS, rib).band(HOOD, hood);
        if !up {
            return vec![worn];
        }
        worn.without = Some(HOOD as u8);
        vec![worn, Garment::of("hood", hood)]
    }

    fn sweater(&self) -> Garment {
        let c = self.top(40);
        let knit = self.t(42) < 0.65;
        let plain = Cloth::new(if knit { Fabric::Knit } else { Fabric::Sweat }, c).phase(self.phase());
        let made = match self.t(43) {
            t if t < 0.62 => plain,
            t if t < 0.82 => plain.with(Pattern::Heather, mix(c, [0.42; 3], 0.45)),
            t if t < 0.92 => plain.with(Pattern::Stripes, self.over(c, 44)),
            _ => plain.with(Pattern::Block, self.over(c, 44)),
        };
        let rib = Cloth::new(Fabric::Rib, mul(c, 0.90));
        Garment::of("sweater", made.sewn(Sewn::Sweater)).band(TRIM, rib).band(CUFFS, rib)
    }

    /// For work outdoors with its reflective band, or of denim, or a bomber.
    fn work_jacket(&self) -> Garment {
        let kind = self.t(50);
        if kind < 0.42 {
            let c = self.one(51, &WORKWEAR);
            let made = Cloth::new(Fabric::Canvas, c).phase(self.phase());
            let tape = Cloth::new(Fabric::Tape, linear([186, 188, 186])).with(Pattern::Plain, if self.t(52) < 0.6 { linear([196, 206, 60]) } else { linear([222, 110, 40]) });
            return Garment::of("workjacket", made.sewn(Sewn::ZipJacket)).band(TRIM, made).band(CUFFS, made.sewn(Sewn::Cuff)).band(BAND, tape).band(COLLAR, made.sewn(Sewn::Collar));
        }
        if kind < 0.68 {
            let c = self.one(51, &DENIMS[2..8]);
            let thread = if light(c) > 0.03 { linear([176, 134, 84]) } else { mul(c, 2.5) };
            let made = Cloth::new(Fabric::Denim, c).with(Pattern::Plain, thread).phase(self.phase());
            return Garment::of("workjacket", made.sewn(Sewn::DenimJacket)).band(TRIM, made).band(CUFFS, made.sewn(Sewn::Cuff)).band(COLLAR, made.sewn(Sewn::Collar));
        }
        let c = self.one(51, &SHELLS);
        let made = Cloth::new(if self.t(53) < 0.2 { Fabric::Leather } else { Fabric::Nylon }, c).phase(self.phase());
        let rib = Cloth::new(Fabric::Rib, mul(c, 0.85));
        let mut g = Garment::of("workjacket", made.sewn(Sewn::ZipJacket)).band(TRIM, rib).band(CUFFS, rib).band(BAND, made).band(COLLAR, rib);
        if self.glows(54, 0.10) {
            (g.bands[BAND].color, g.lit) = (accent(self.neon()), Some(BAND));
        }
        g
    }

    fn puffer(&self) -> Garment {
        let c = if self.t(60) < 0.66 { self.one(61, &SHELLS) } else { dyed(self.k.fav[0]) };
        let made = Cloth::new(Fabric::Nylon, c).phase(self.phase());
        Garment::of("puffer", made.sewn(Sewn::Puffer)).band(TRIM, made).band(CUFFS, Cloth::new(Fabric::Rib, mul(c, 0.8))).band(COLLAR, made)
    }

    /// What a suit's jacket and pants are cut from.
    fn suiting(&self) -> Cloth {
        let c = self.one(70, &SUITS);
        let plain = Cloth::new(Fabric::Wool, c).phase(self.phase());
        let thread = mix(mul(c, 1.8), [0.4; 3], 0.10);
        match self.t(71) {
            t if t < 0.66 => plain,
            t if t < 0.80 => plain.with(Pattern::Pinstripe, mix(c, [0.5; 3], 0.30)),
            t if t < 0.92 => plain.with(Pattern::Herringbone, thread),
            _ => plain.with(Pattern::Plaid, mix(c, thread, 0.45)),
        }
    }

    /// The front of a shirt under a jacket, with a tie or without.
    fn shirt_front(&self, tie: bool) -> Garment {
        let c = self.office_cloth();
        let silk = if self.t(76) < 0.55 { dyed(self.k.fav[1]) } else { self.one(77, &[NAVY, [92, 34, 44], CHARCOAL, [44, 74, 58], BLACK]) };
        let silk = if light(silk) > 0.16 { mul(silk, 0.16 / light(silk)) } else { silk };
        let silk = Cloth::new(Fabric::Satin, silk);
        let mark = mix(mul(silk.color, 2.5), [0.5; 3], 0.25);
        let silk = match self.t(78) {
            t if t < 0.45 => silk,
            t if t < 0.75 => silk.with(Pattern::Slanted, mark),
            _ => silk.with(Pattern::Dots, mark),
        };
        let mut g = Garment::of("shirtfront", c.sewn(Sewn::Shirt)).band(TRIM, c).band(COLLAR, c.sewn(Sewn::Collar)).band(TIE, silk);
        g.without = (!tie).then_some(TIE as u8);
        g
    }

    /// A knit or a T-shirt under a jacket.
    fn crew_front(&self) -> Garment {
        let c = self.one(80, &TOPS);
        let knit = if self.t(82) < 0.5 { Fabric::Knit } else { Fabric::Jersey };
        Garment::of("crewfront", Cloth::new(knit, c)).band(TRIM, Cloth::new(Fabric::Rib, mul(c, 0.92)))
    }

    fn suit_jacket(&self, cloth: Cloth) -> Garment {
        Garment::of("jacket", cloth.sewn(Sewn::SuitJacket)).band(COLLAR, cloth.sewn(Sewn::Collar))
    }

    fn coat(&self) -> Garment {
        let c = self.one(85, &COATS);
        let plain = Cloth::new(if self.t(86) < 0.72 { Fabric::Wool } else { Fabric::Twill }, c).phase(self.phase());
        let made = if self.t(87) < 0.18 { plain.with(Pattern::Herringbone, mix(mul(c, 1.7), [0.4; 3], 0.10)) } else { plain };
        Garment::of("coat", made.sewn(Sewn::Coat)).band(COLLAR, made.sewn(Sewn::Collar))
    }

    fn dress(&self) -> Garment {
        let c = if self.t(90) < 0.36 { self.one(91, &[BLACK, NAVY, [92, 36, 46], OLIVE, CREAM, [142, 160, 184], [150, 108, 84]]) } else { dyed(self.k.fav[0]) };
        let plain = Cloth::new(if self.t(92) < 0.7 { Fabric::Poplin } else { Fabric::Jersey }, c).phase(self.phase());
        let over = self.over(c, 93);
        let made = match self.t(95) {
            t if t < 0.38 => plain,
            t if t < 0.70 => plain.with(Pattern::Floral, over),
            t if t < 0.82 => plain.with(Pattern::Dots, over),
            t if t < 0.92 => plain.with(Pattern::Stripes, over),
            _ => plain.with(Pattern::Gingham, linear(WHITE)),
        };
        Garment::of("dress", made.sewn(Sewn::Dress)).band(TRIM, made)
    }

    // ── on the legs ──────────────────────────────────────────────────────────

    fn jeans(&self) -> Garment {
        let c = self.one(110, &DENIMS);
        // (Black denim has black thread and hardly fades.)
        let blue = c[2] > c[0] * 1.35;
        let thread = if blue { linear([172, 130, 80]) } else { mul(c, 2.2) };
        let made = Cloth::new(Fabric::Denim, c).with(if blue && self.t(111) < 0.75 { Pattern::Faded } else { Pattern::Plain }, thread);
        Garment::of("jeans", made.phase(self.phase()).sewn(Sewn::Jeans))
    }

    fn chinos(&self) -> Garment {
        Garment::of("pants", Cloth::new(Fabric::Twill, self.one(113, &CHINOS)).phase(self.phase()).sewn(Sewn::Chinos))
    }

    fn sweatpants(&self) -> Garment {
        let c = self.one(114, &[BLACK, CHARCOAL, GRAY, NAVY]);
        let made = Cloth::new(Fabric::Sweat, c).phase(self.phase());
        Garment::of("pants", if light(c) > 0.1 { made.with(Pattern::Heather, mix(c, [0.45; 3], 0.4)) } else { made })
    }

    fn work_pants(&self) -> Garment {
        Garment::of("pants", Cloth::new(Fabric::Canvas, self.one(115, &[BLACK, CHARCOAL, NAVY, OLIVE, [104, 84, 62]])).phase(self.phase()).sewn(Sewn::WorkPants))
    }

    fn long_legs(&self, n: u64) -> Garment {
        match self.t(n) {
            t if t < 0.60 => self.jeans(),
            t if t < 0.90 || self.k.outfit != Outfit::Hoodie.index() => self.chinos(),
            _ => self.sweatpants(),
        }
    }

    fn shorts(&self, swim: bool) -> Garment {
        let made = if swim {
            Cloth::new(Fabric::Nylon, if self.t(116) < 0.6 { self.one(117, &[NAVY, BLACK, CHARCOAL, OLIVE, [58, 92, 104]]) } else { dyed(self.k.fav[1]) })
        } else if self.t(118) < 0.30 {
            Cloth::new(Fabric::Denim, self.one(119, &DENIMS[2..6])).with(Pattern::Plain, linear([172, 130, 80]))
        } else {
            Cloth::new(Fabric::Twill, self.one(119, &CHINOS))
        };
        Garment::of("shorts", made.phase(self.phase()).sewn(Sewn::Shorts))
    }

    fn skirt(&self) -> Garment {
        let made = match self.t(120) {
            t if t < 0.35 => Cloth::new(Fabric::Denim, self.one(121, &DENIMS)),
            t if t < 0.80 => Cloth::new(Fabric::Twill, self.one(121, &[BLACK, BLACK, NAVY, CHARCOAL, [150, 122, 92], OLIVE, [92, 36, 46]])),
            _ => {
                let c = self.one(121, &[CHARCOAL, NAVY, [92, 36, 46], [44, 74, 58]]);
                Cloth::new(Fabric::Wool, c).with(Pattern::Plaid, self.over(c, 122))
            }
        };
        Garment::of("skirt", made.phase(self.phase()).sewn(Sewn::Skirt))
    }

    // ── on the feet, on the head ─────────────────────────────────────────────

    fn sneakers(&self) -> Garment {
        let loud = self.young() && self.t(130) < 0.11;
        let c = if loud { accent(self.k.fav[1]) } else { self.one(131, &SNEAKERS) };
        let fabric = pick(&[Fabric::Leather, Fabric::Canvas, Fabric::Jersey], self.t(132));
        let stripe = match self.t(133) {
            t if t < 0.45 => mul(c, 0.72),
            t if t < 0.75 => linear(if light(c) > 0.2 { CHARCOAL } else { WHITE }),
            t if t < 0.90 => dyed(self.k.fav[1]),
            _ => accent(self.k.fav[1]),
        };
        // (A white shoe has a sole that yellowed, or it would be one lump.)
        let white = linear(if light(c) > 0.35 { [178, 170, 152] } else { [204, 201, 192] });
        let sole = Cloth::new(Fabric::Rubber, if self.t(134) < 0.75 { white } else { mul(c, 0.55) }).with(Pattern::Plain, mul(c, 0.6)).sewn(Sewn::Sole);
        let lace = Cloth::new(Fabric::Rib, if self.t(135) < 0.7 && light(c) < 0.35 { white } else { mul(c, 0.62) });
        let mut g = Garment::hard("sneakers", Cloth::new(fabric, c).with(Pattern::Plain, stripe).sewn(Sewn::Sneaker).phase(self.phase())).band(BAND, lace);
        // (Its upper is the band after the sole's.)
        g = g.clone().band(TRIM, g.bands[0]).band(0, sole);
        if self.glows(136, 0.06) {
            (g.bands[0].color, g.lit) = (accent(self.neon()), Some(0));
        }
        g
    }

    fn leather(&self, part: &'static str, list: &[[u8; 3]]) -> Garment {
        let c = self.one(140, list);
        let sole = Cloth::new(Fabric::Rubber, if part == "boots" && self.t(141) < 0.3 { linear([150, 124, 92]) } else { linear([24, 22, 21]) }).sewn(Sewn::Sole);
        let upper = Cloth::new(Fabric::Leather, c).sewn(if part == "boots" { Sewn::Boot } else { Sewn::Shoe }).phase(self.phase());
        Garment::hard(part, sole).band(TRIM, upper).band(BAND, Cloth::new(Fabric::Rib, if part == "boots" && self.t(142) < 0.4 { linear([150, 118, 76]) } else { mul(c, 0.7) }))
    }

    fn shoes(&self) -> Garment {
        self.leather("shoes", &LEATHERS)
    }

    fn boots(&self) -> Garment {
        self.leather("boots", &[[34, 31, 30], [34, 31, 30], [70, 47, 35], [140, 102, 66], [108, 76, 50]])
    }

    /// Few of them, and never over hair that would not fit.
    fn hat(&self, o: Outfit) -> Option<Garment> {
        let style = HairStyle::ALL[(self.k.style as usize).min(HairStyle::ALL.len() - 1)];
        if matches!(style, HairStyle::Mohawk | HairStyle::Afro) || self.k.style == HairStyle::Bun.index() {
            return None;
        }
        let (cap, beanie) = match o {
            Outfit::Tee => (0.12, 0.01),
            Outfit::Hoodie => (0.13, 0.06),
            Outfit::WorkJacket => (0.18, 0.08),
            Outfit::Coat => (0.02, 0.14),
            Outfit::Suit | Outfit::Dress => (0.0, 0.0),
        };
        let t = self.t(150);
        let loud = self.t(151) < 0.14;
        let c = if loud { accent(self.k.fav[1]) } else { self.one(152, &[BLACK, BLACK, NAVY, CHARCOAL, OLIVE, [172, 154, 126], [92, 36, 46], GRAY]) };
        if t < cap {
            let made = Cloth::new(Fabric::Twill, c).with(Pattern::Plain, self.over(c, 153)).phase(self.phase());
            return Some(Garment::of("cap", made.sewn(Sewn::Cap)).band(TRIM, made));
        }
        (t < cap + beanie).then(|| Garment::of("beanie", Cloth::new(Fabric::Knit, c)).band(TRIM, Cloth::new(Fabric::Rib, mul(c, 0.94))))
    }

    /// For the eyes: more of them with the years.
    fn glasses(&self) -> Option<Garment> {
        let some = match self.years {
            0..=13 => 0.08,
            14..=40 => 0.15,
            41..=60 => 0.28,
            _ => 0.45,
        };
        let t = self.t(160);
        if t < some {
            let mut g = Garment::hard("glasses", self.horn());
            if self.t(162) < 0.35 {
                // Wire, thin and dark against a face.
                g.bands = [Cloth::new(Fabric::Gloss, if self.t(163) < 0.5 { [0.105, 0.108, 0.115] } else { [0.135, 0.088, 0.036] }); 8];
            }
            return Some(g);
        }
        (self.years >= 14 && t > 0.965).then(|| self.sunglasses())
    }

    fn horn(&self) -> Cloth {
        Cloth::new(Fabric::Rubber, self.one(161, &[[24, 23, 24], [24, 23, 24], [62, 40, 26], [92, 94, 98]]))
    }

    fn sunglasses(&self) -> Garment {
        Garment::hard("sunglasses", self.horn()).band(TRIM, Cloth::new(Fabric::Gloss, [0.012, 0.012, 0.014]))
    }

    /// Whether they are one of the few with something lit on them, and what
    /// neon it is.
    fn glows(&self, n: u64, share: f32) -> bool {
        self.young() && self.t(n) < share
    }

    fn neon(&self) -> u8 {
        let f = self.k.fav.iter().copied().find(|f| COLORS[(*f as usize).min(COLORS.len() - 1)].neon);
        f.unwrap_or((self.t(170) * 8.0) as u8)
    }

    // ── the sim's outfits, the beach, and work ───────────────────────────────

    /// Their own clothes.
    fn own(&self, o: Outfit, hood_up: bool) -> Clothes {
        let (k, t) = (self.k, self.t(2));
        let mut c = Clothes::long(Vec::with_capacity(8));
        match o {
            Outfit::Tee => {
                c.short_sleeves = t < 0.76;
                c.on.push(if c.short_sleeves { self.tee() } else { self.shirt(false) });
                let t = self.t(3);
                if t < if k.child { 0.5 } else { 0.18 } {
                    c.bare_shins = true;
                    c.on.push(self.shorts(false));
                } else if k.woman && t > 0.80 {
                    c.bare_shins = true;
                    c.on.push(self.skirt());
                } else {
                    c.on.push(self.long_legs(4));
                }
                c.on.push(if self.t(5) < 0.90 { self.sneakers() } else { self.boots() });
            }
            Outfit::Hoodie => {
                // (Whoever has the hood up in the rain has one: over a sweater, of its color.)
                let sweater = t >= 0.68;
                if hood_up || !sweater { c.on.extend(self.hoodie(hood_up, self.top(if sweater { 40 } else { 30 }))) } else { c.on.push(self.sweater()) }
                c.on.extend([self.long_legs(4), if self.t(5) < 0.88 { self.sneakers() } else { self.boots() }]);
            }
            Outfit::WorkJacket => {
                let jacket = if t < 0.82 { self.work_jacket() } else { self.puffer() };
                let heavy = jacket.main().fabric == Fabric::Canvas;
                c.on.push(jacket);
                c.on.push(if heavy && self.t(4) < 0.7 { self.work_pants() } else { self.long_legs(4) });
                c.on.push(if self.t(5) < if heavy { 0.85 } else { 0.35 } { self.boots() } else { self.sneakers() });
            }
            Outfit::Suit if k.child => c.on.extend([self.shirt(true), self.chinos(), self.shoes()]),
            Outfit::Suit => {
                let cloth = self.suiting();
                if k.woman && t < 0.38 {
                    // A blouse, a skirt or pants with it.
                    c.on.push(self.shirt(true));
                } else {
                    let tie = !k.woman && self.t(3) < 0.62;
                    c.on.extend([self.suit_jacket(cloth), if k.woman && self.t(4) < 0.55 { self.crew_front() } else { self.shirt_front(tie) }]);
                }
                if k.woman && self.t(6) < 0.40 {
                    c.bare_shins = true;
                    c.on.push(Garment::of("skirt", cloth.sewn(Sewn::Skirt)));
                } else {
                    c.on.push(Garment::of("pants", cloth.sewn(Sewn::Chinos)));
                }
                c.on.push(self.shoes());
            }
            Outfit::Dress if k.woman && t < if k.child { 0.55 } else { 0.68 } => {
                (c.short_sleeves, c.bare_shins) = (true, true);
                c.on.extend([self.dress(), if self.t(5) < 0.45 { self.sneakers() } else { self.shoes() }]);
            }
            Outfit::Dress if k.woman => {
                (c.short_sleeves, c.bare_shins) = (self.t(3) < 0.6, true);
                c.on.push(if c.short_sleeves { self.tee() } else { self.shirt(false) });
                c.on.extend([self.skirt(), if self.t(5) < 0.55 { self.sneakers() } else { self.shoes() }]);
            }
            Outfit::Dress => c.on.extend([self.shirt(false), self.chinos(), if self.t(5) < 0.5 { self.sneakers() } else { self.shoes() }]),
            Outfit::Coat => {
                if t < 0.36 || k.child {
                    c.on.push(self.puffer());
                } else {
                    let tie = !k.woman && k.wear == 2 && self.t(3) < 0.5;
                    c.on.extend([self.coat(), if tie || self.t(4) < 0.35 { self.shirt_front(tie) } else { self.crew_front() }]);
                }
                c.on.push(self.long_legs(6));
                c.on.push(match self.t(5) {
                    t if t < 0.40 => self.boots(),
                    t if t < 0.70 && !k.child => self.shoes(),
                    _ => self.sneakers(),
                });
            }
        }
        c
    }

    /// Grown-ups in swimwear, a close swim shirt and swim shorts; children in
    /// a T-shirt and shorts. Barefoot.
    fn for_the_beach(&self) -> Clothes {
        let top = if self.k.child {
            self.tee()
        } else {
            let c = if self.t(3) < 0.4 { self.one(4, &[BLACK, NAVY, [58, 92, 104], CHARCOAL]) } else { dyed(self.k.fav[0]) };
            let made = Cloth::new(Fabric::Satin, c).phase(self.phase());
            Garment::of("swimtop", if self.t(5) < 0.4 { made.with(Pattern::Block, self.over(c, 6)) } else { made })
        };
        Clothes { on: vec![top, self.shorts(!self.k.child)], short_sleeves: true, bare_shins: true }
    }

    /// The same under a life vest.
    fn for_the_water(&self) -> Clothes {
        let mut c = self.for_the_beach();
        let vest = self.one(205, &[[214, 92, 30], [206, 178, 44], [176, 38, 38]]);
        let top = c.on.remove(0);
        c.on.insert(0, Who::vested(top, vest, VEST_LIFE));
        c
    }

    /// A top of one color, for what goes over it.
    fn plain_top(&self, c: Rgb) -> (Garment, bool) {
        let rib = Cloth::new(Fabric::Rib, mul(c, 0.92));
        match self.t(200) {
            t if t < 0.42 => (Garment::of("tee", Cloth::new(Fabric::Jersey, c).sewn(Sewn::Tee)).band(TRIM, rib), true),
            t if t < 0.72 => (Garment::of("sweater", Cloth::new(Fabric::Sweat, c).sewn(Sewn::Sweater)).band(TRIM, rib).band(CUFFS, rib), false),
            _ => {
                let made = Cloth::new(Fabric::Sweat, c);
                (Garment::of("hoodie", made.sewn(Sewn::Hoodie)).band(TRIM, rib).band(CUFFS, rib).band(HOOD, made), false)
            }
        }
    }

    /// A vest over a top.
    fn vested(top: Garment, vest: Rgb, kind: u8) -> Garment {
        let under = *top.main();
        top.band(0, Cloth { color: vest, ..under.with(Pattern::Vest, under.color).sewn(Sewn::Vest).phase(kind) })
    }

    /// A building site's, a clean-up's: orange or yellow over whatever is
    /// warm enough, heavy pants, boots.
    fn for_a_site(&self) -> Clothes {
        let (top, short_sleeves) = self.plain_top(self.one(201, &[CHARCOAL, CHARCOAL, NAVY, GRAY, BLACK, OLIVE, [150, 148, 142]]));
        let vest = linear(if self.t(202) < 0.62 { [206, 214, 52] } else { [226, 104, 34] });
        let legs = if self.t(4) < 0.65 { self.work_pants() } else { self.jeans() };
        Clothes { on: vec![Who::vested(top, vest, VEST_SITE), legs, self.boots()], short_sleeves, bare_shins: false }
    }

    /// Turnout gear: a heavy dark coat and pants with lime and silver tape.
    fn for_a_fire(&self) -> Clothes {
        let shell = Cloth::new(Fabric::Canvas, linear([52, 50, 48])).with(Pattern::Taped, linear([198, 214, 48])).phase(self.phase());
        let collar = Cloth { pattern: Pattern::Plain, ..shell };
        Clothes::long(vec![
            Garment::of("workjacket", shell.sewn(Sewn::ZipJacket)).band(CUFFS, collar.sewn(Sewn::Cuff)).band(TRIM, collar).band(COLLAR, collar.sewn(Sewn::Collar)),
            Garment::of("pants", shell.sewn(Sewn::WorkPants)),
            self.leather("boots", &[[34, 31, 30]]),
        ])
    }

    /// A uniform shirt under a vest with its word on it.
    fn in_uniform(&self, shirt: Rgb, vest: Rgb, legs: Rgb, kind: u8) -> Clothes {
        let made = Cloth::new(Fabric::Twill, shirt);
        let top = Garment::of("shirt", made.sewn(Sewn::Shirt)).band(TRIM, made).band(CUFFS, made.sewn(Sewn::Cuff)).band(COLLAR, made.sewn(Sewn::Collar));
        Clothes::long(vec![Who::vested(top, vest, kind), Garment::of("pants", Cloth::new(Fabric::Twill, legs).phase(self.phase()).sewn(Sewn::WorkPants)), self.leather("boots", &[[30, 28, 28]])])
    }

    fn for_a_kitchen(&self) -> Clothes {
        let c = self.one(203, &[WHITE, WHITE, BLACK, CHARCOAL, [172, 173, 174]]);
        let apron = if light(c) > 0.2 { self.one(204, &[BLACK, CHARCOAL, NAVY, [92, 36, 46]]) } else { self.one(204, &[[150, 122, 92], [172, 173, 174], [92, 36, 46]]) };
        let top = Garment::of("tee", Cloth::new(Fabric::Jersey, c).with(Pattern::Apron, apron).sewn(Sewn::Tee)).band(TRIM, Cloth::new(Fabric::Rib, mul(c, 0.94)));
        Clothes { on: vec![top, self.long_legs(4), self.sneakers()], short_sleeves: true, bare_shins: false }
    }

    /// A black suit, a black tie.
    fn as_a_guard(&self) -> Clothes {
        let cloth = Cloth::new(Fabric::Wool, linear([24, 24, 27])).phase(self.phase());
        let white = Cloth::new(Fabric::Poplin, linear(WHITE));
        let front = Garment::of("shirtfront", white.sewn(Sewn::Shirt)).band(TRIM, white).band(COLLAR, white.sewn(Sewn::Collar)).band(TIE, Cloth::new(Fabric::Satin, linear([20, 20, 23])));
        Clothes::long(vec![self.suit_jacket(cloth), front, Garment::of("pants", cloth.sewn(Sewn::Chinos)), self.leather("shoes", &[[32, 29, 28]])])
    }

    /// A team's shirt with a player's number, in its colors.
    fn team_shirt(&self, [shirt, other]: [Rgb; 2]) -> Garment {
        Garment::of("tee", Cloth::new(Fabric::Jersey, shirt).with(Pattern::Number, other).sewn(Sewn::Tee).phase(self.phase())).band(TRIM, Cloth::new(Fabric::Rib, other))
    }

    /// With its shorts.
    fn on_a_team(&self, team: [Rgb; 2]) -> Clothes {
        let shorts = Garment::of("shorts", Cloth::new(Fabric::Nylon, mul(team[0], 0.92)).with(Pattern::Plain, team[1]).sewn(Sewn::Shorts));
        Clothes { on: vec![self.team_shirt(team), shorts, self.sneakers()], short_sleeves: true, bare_shins: true }
    }

    /// Over their own pants.
    fn for_a_team(&self, team: [Rgb; 2]) -> Clothes {
        Clothes { on: vec![self.team_shirt(team), self.long_legs(4), self.sneakers()], short_sleeves: true, bare_shins: false }
    }

    /// What goes on the head with it, whatever hair is under it.
    fn duty_hat(&self) -> Option<Garment> {
        let cap = |c: Rgb, mark: Rgb| {
            let made = Cloth::new(Fabric::Twill, c).with(Pattern::Plain, mark).phase(1);
            Garment::of("cap", made.sewn(Sewn::Cap)).band(TRIM, made)
        };
        let helmet = |part, c: Rgb, shield: Rgb| Garment::hard(part, Cloth::new(Fabric::Rubber, c).with(Pattern::Plain, shield).sewn(Sewn::Helmet).phase(u8::from(part == "firehelmet"))).band(TRIM, Cloth::new(Fabric::Rubber, c));
        Some(match self.k.duty {
            Duty::Site => {
                let c = self.one(210, &[[224, 186, 40], [224, 186, 40], [214, 212, 204], [214, 212, 204], [210, 100, 34], [52, 92, 150]]);
                helmet("hardhat", c, mul(c, 0.55))
            }
            Duty::Fire => helmet("firehelmet", linear([216, 170, 34]), linear([196, 40, 34])),
            Duty::Police => cap(linear([26, 32, 50]), linear([206, 202, 188])),
            Duty::Cook if self.t(211) < 0.75 => {
                let c = self.one(212, &[BLACK, WHITE, CHARCOAL, [92, 36, 46]]);
                cap(c, c)
            }
            _ => return None,
        })
    }
}

/// Everything `k` has on. `h`: their own word; `hood_up`: against the rain.
pub fn dress(k: &PersonKey, h: u64, hood_up: bool) -> Dressed {
    let w = Who { k, h, years: k.drawn_years() };
    let o = Outfit::ALL[(k.outfit as usize).min(Outfit::ALL.len() - 1)];
    let hood_up = k.duty == Duty::Hooded || hood_up && k.duty == Duty::Own;
    let Clothes { mut on, short_sleeves, bare_shins } = match k.duty {
        Duty::Own => w.own(o, hood_up),
        Duty::Hooded => w.own(Outfit::Hoodie, true),
        Duty::Swim => w.for_the_beach(),
        Duty::Site => w.for_a_site(),
        Duty::Fire => w.for_a_fire(),
        Duty::Police => w.in_uniform(linear([42, 50, 74]), linear([24, 25, 29]), linear([30, 35, 52]), VEST_POLICE),
        Duty::Medic => w.in_uniform(linear([206, 206, 202]), linear([186, 40, 34]), linear([36, 42, 60]), VEST_MEDIC),
        Duty::Cook => w.for_a_kitchen(),
        Duty::Guard => w.as_a_guard(),
        Duty::Home => w.on_a_team(HOME.map(linear)),
        Duty::Away => w.on_a_team(AWAY.map(linear)),
        Duty::HomeFan => w.for_a_team(HOME.map(linear)),
        Duty::AwayFan => w.for_a_team(AWAY.map(linear)),
        Duty::Afloat => w.for_the_water(),
    };
    let hat = match k.duty {
        Duty::Own if !hood_up => w.hat(o),
        _ => w.duty_hat(),
    };
    let over_head = if hood_up { OverHead::Hood } else if hat.is_some() { OverHead::Hat } else { OverHead::Nothing };
    on.extend(hat);
    on.extend(match k.duty {
        Duty::Guard => Some(w.sunglasses()),
        // (Nobody swims or plays in their glasses.)
        Duty::Swim | Duty::Afloat | Duty::Home | Duty::Away => None,
        _ => w.glasses(),
    });
    // Clothes are washed out and scuffed, or not, by what their owner has.
    for g in &mut on {
        for c in &mut g.bands {
            (c.color, c.second) = (worn(c.color, k.wear), worn(c.second, k.wear));
        }
    }
    w.covered(&mut on);
    let bag = if w.t(180) < 0.08 { accent(k.fav[1]) } else if w.t(180) < 0.45 { dyed(k.fav[1]) } else { w.one(181, &[BLACK, BLACK, NAVY, CHARCOAL, OLIVE, [120, 92, 66]]) };
    let apron = on.iter().map(Garment::main).find(|c| c.pattern == Pattern::Apron).map(|c| c.second);
    Dressed { on, short_sleeves, bare_shins, over_head, accent: worn(bag, k.wear), apron, gloves: None }
}

/// [r45] What `k` wears on a motorcycle or a scooter, and gloves with it. On a
/// motorcycle a padded jacket closed up to the chin, the yoke in the helmet's
/// color and the collar a line of light, over leather or dark denim and boots
/// (a cruiser's rider has an old leather jacket); on a scooter a street jacket
/// with the line around it, over their own pants and shoes. (The helmet is
/// `props::helmet`: all hair is under it.)
pub fn dress_rider(k: &PersonKey, h: u64, wear: &RiderWear) -> Dressed {
    let w = Who { k, h, years: k.drawn_years() };
    let made = Cloth::new(if wear.leathers { Fabric::Leather } else { Fabric::Nylon }, wear.jacket).phase(w.phase()).sewn(Sewn::ZipJacket);
    let edge = Cloth::new(Fabric::Rib, mul(wear.jacket, 0.8));
    let line = Cloth::new(Fabric::Tape, painted(wear.line, 0.75));
    let padded = wear.leathers && wear.lit;
    let mut jacket = if padded {
        Garment::of("puffer", made.with(Pattern::Block, wear.helmet)).band(TRIM, made).band(CUFFS, made.sewn(Sewn::Cuff))
    } else {
        Garment::of("workjacket", made).band(TRIM, edge).band(CUFFS, edge).band(COLLAR, made.sewn(Sewn::Collar))
    };
    if wear.lit {
        let at = if padded { COLLAR } else { BAND };
        (jacket.bands[at], jacket.lit) = (line, Some(at));
    }
    let dark = |c: [u8; 3]| Cloth::new(Fabric::Denim, linear(c)).phase(w.phase()).sewn(Sewn::Jeans);
    let legs = match w.t(4) {
        _ if !wear.leathers => w.long_legs(4),
        t if t < 0.45 => Garment::of("pants", Cloth::new(Fabric::Leather, linear([31, 30, 31])).phase(w.phase()).sewn(Sewn::WorkPants)),
        t if t < 0.75 => Garment::of("jeans", dark([31, 31, 34])),
        _ => Garment::of("jeans", dark([38, 48, 74])),
    };
    let shoes = if wear.leathers { w.leather("boots", &[[34, 31, 30]]) } else if w.t(5) < 0.8 { w.sneakers() } else { w.boots() };
    let gloves = Cloth::new(Fabric::Leather, linear([30, 29, 30]));
    let mut on = vec![jacket, legs, shoes];
    w.covered(&mut on);
    Dressed { on, short_sleeves: false, bare_shins: false, over_head: OverHead::Hood, accent: painted(wear.line, 0.5), apron: None, gloves: Some(gloves) }
}

/// A color that may give light as paint has it: no part of it over `most`.
pub fn painted(c: Rgb, most: f32) -> Rgb {
    let k = most / c[0].max(c[1]).max(c[2]).max(most);
    c.map(|v| v * k)
}

#[cfg(test)]
mod tests {
    use super::super::cloth;
    use super::*;
    use crate::people::person_key;
    use nd_sim::buildings::Tier;
    use nd_sim::looks::Appearance;

    fn crowd(n: u64) -> impl Iterator<Item = (PersonKey, Dressed)> {
        (0..n).map(|i| {
            let age = 6 + (i * 7 % 72) as u8;
            let class = Tier::ALL[(i % 3) as usize];
            let k = person_key(&Appearance::of_seed(i.wrapping_mul(0x9E37_79B9_7F4A_7C15), age, class), age, class, false);
            (k, dress(&k, super::super::look::word(&k), false))
        })
    }

    /// About three of four people wear nothing on the body or the legs that
    /// catches the eye in a crowd; it was confetti when everyone wore their
    /// favorite as the screen shows it. Neon is only ever on small things.
    #[test]
    fn a_crowd_is_not_confetti() {
        let (mut quiet, mut dark, mut all) = (0, 0, 0);
        for (k, d) in crowd(3000) {
            let large = |g: &&Garment| !SHOES.contains(&g.part) && !["cap", "beanie", "glasses", "sunglasses", "shirtfront", "crewfront"].contains(&g.part);
            let c: Vec<Rgb> = d.on.iter().filter(large).map(|g| g.main().from_afar([0.0, -0.2])).collect();
            all += 1;
            quiet += u32::from(!c.iter().any(|c| cloth::is_strong(*c)));
            dark += u32::from(c.iter().all(|c| light(*c) < 0.16));
            for c in c {
                let (hi, lo) = (c.iter().copied().fold(0.0, f32::max), c.iter().copied().fold(1.0, f32::min));
                assert!(hi - lo < 0.42, "{k:?} is painted in {c:?}");
            }
        }
        let (quiet, dark) = (quiet as f32 / all as f32, dark as f32 / all as f32);
        println!("{quiet:.2} quiet, {dark:.2} dark all over");
        assert!((0.70..0.90).contains(&quiet), "{quiet} in muted colors");
        assert!((0.25..0.60).contains(&dark), "{dark} dark all over");
    }

    /// Whoever it is and whatever they like, on a street, on a beach or in a
    /// kitchen, in the rain as well: no cloth on the body or the legs, nor what is
    /// on it, has the color of the skin beside it (one bather in seventy looked bare
    /// to the waist), and a raised hood is of one color with the rest (one in six was
    /// not: only the rest had been changed).
    #[test]
    fn nobody_wears_their_own_skin() {
        let mut changed = 0;
        for (i, (k, _)) in crowd(4000).enumerate() {
            for (skin, duty) in (0..crate::people::SKIN_STEPS).flat_map(|s| [Duty::Own, Duty::Swim, Duty::Afloat, Duty::Cook, Duty::Site].map(|d| (s, d))) {
                let k = PersonKey { skin, duty, fav: [(i % COLORS.len()) as u8, (i / COLORS.len() % COLORS.len()) as u8], ..k };
                for hood_up in [false, true] {
                    let d = dress(&k, super::super::look::word(&k), hood_up);
                    let covers = |g: &&Garment| TOPS_WORN.contains(&g.part) || LEGS_WORN.contains(&g.part);
                    assert!(d.on.iter().filter(covers).count() >= 1, "{k:?} has nothing on");
                    for g in d.on.iter().filter(covers) {
                        let near = g.bands.iter().flat_map(|c| [c.color, c.second]).map(|c| apart(c, skin_of(skin))).fold(1.0, f32::min);
                        assert!(near >= LIKE_SKIN, "{k:?}: the {} is {near:.3} from the skin", g.part);
                    }
                    if let [Some(hood), Some(rest)] = ["hood", "hoodie"].map(|p| d.on.iter().find(|g| g.part == p)) {
                        assert_eq!(hood.main().color, rest.main().color, "{k:?}: a hood of another color");
                    }
                }
                changed += 1;
            }
        }
        assert!(changed > 100_000);
        // The rule does something: a sandy tee is another one on sandy skin.
        let k = PersonKey { skin: 4, ..PersonKey::default() };
        let mut tee = [Garment::of("tee", Cloth::new(Fabric::Jersey, skin_of(4)))];
        Who { k: &k, h: 1, years: 30 }.covered(&mut tee);
        assert!(apart(tee[0].main().color, skin_of(4)) >= LIKE_SKIN);
    }

    /// No cloth on the body or the legs is darker than black cloth is.
    #[test]
    fn black_cloth_is_no_hole() {
        let mut least = (1.0f32, String::new());
        for (k, d) in crowd(6000) {
            for g in d.on.iter().filter(|g| TOPS_WORN.contains(&g.part) || LEGS_WORN.contains(&g.part)) {
                let l = light(g.main().color);
                if l < least.0 {
                    least = (l, format!("{k:?}: the {} is {:?}", g.part, g.main().color));
                }
            }
        }
        assert!(least.0 > 0.018, "{} of the light: {}", least.0, least.1);
    }

    /// Something lit is on a few of the young and on nobody else.
    #[test]
    fn few_wear_anything_lit() {
        let (mut young, mut lit) = (0, 0);
        for (k, d) in crowd(4000) {
            let glows = d.on.iter().any(|g| g.lit.is_some());
            let y = (14..=31).contains(&k.drawn_years());
            assert!(y || !glows, "{k:?}");
            young += u32::from(y);
            lit += u32::from(glows);
        }
        assert!(lit > 0 && lit * 100 < young * 12, "{lit} of {young}");
    }

    /// Glasses, sunglasses and hats are on as many as one meets with them.
    #[test]
    fn few_wear_glasses_or_a_hat() {
        let of = |what: &[&str]| crowd(6000).filter(|(k, d)| !k.child && d.on.iter().any(|g| what.contains(&g.part))).count() as f32 / crowd(6000).filter(|(k, _)| !k.child).count() as f32;
        let (clear, dark, hats) = (of(&["glasses"]), of(&["sunglasses"]), of(&["cap", "beanie"]));
        println!("{clear:.3} glasses, {dark:.3} sunglasses, {hats:.3} hats");
        assert!((0.18..0.34).contains(&clear) && (0.02..0.06).contains(&dark) && (0.06..0.18).contains(&hats), "{clear} {dark} {hats}");
    }

    /// Each of the sim's outfits comes in several cuts.
    #[test]
    fn an_outfit_has_several_cuts() {
        let mut cuts: std::collections::BTreeMap<u8, std::collections::BTreeSet<Vec<&str>>> = Default::default();
        for (k, d) in crowd(6000).filter(|(k, _)| !k.child) {
            let parts = d.on.iter().map(|g| g.part).filter(|p| !["cap", "beanie", "glasses", "sunglasses"].contains(p)).collect();
            cuts.entry(k.outfit).or_default().insert(parts);
        }
        assert_eq!(cuts.len(), Outfit::ALL.len());
        for (o, c) in cuts {
            assert!(c.len() >= 4, "outfit {o}: {c:?}");
        }
    }
}
