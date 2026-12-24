//! [r45-people] Who wears what: the sim's six outfits, each in several cuts,
//! cloths and colors, picked by the person's own word alone.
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
use super::cloth::{accent, dyed, light, mix, mul, Cloth, Fabric, Pattern, Rgb, Sewn};
use super::look::chance;
use crate::people::{worn, PersonKey, OUTFIT_SWIM};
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
        let c = if s.band >= INSIDE { self.bands[0].lining() } else { self.bands[band] };
        let rgb = if s.level == Level::Far { c.from_afar(s.uv) } else { c.color };
        let lit = s.band < INSIDE && self.lit == Some(band);
        // (1: trim, which goes out by day; a phone's screen has 0.)
        let look = if lit { [1.0, 0.0, 0.0, 0.0] } else { c.look(s.tone, s.crease) };
        Painted { color: [rgb[0], rgb[1], rgb[2], s.sky], stuff: if lit { Stuff::Lit } else { self.stuff }, look }
    }
}

pub struct Dressed {
    pub on: Vec<Garment>,
    pub short_sleeves: bool,
    pub bare_shins: bool,
    /// Something is on the head that hair lies flat under.
    pub hat: bool,
    /// What a bag, an umbrella or a bike may match.
    pub accent: Rgb,
}

// ── palettes, sRGB ───────────────────────────────────────────────────────────

const WHITE: [u8; 3] = [224, 222, 215];
const CREAM: [u8; 3] = [214, 204, 184];
const BLACK: [u8; 3] = [28, 28, 30];
const CHARCOAL: [u8; 3] = [58, 60, 65];
const NAVY: [u8; 3] = [34, 42, 66];
const OLIVE: [u8; 3] = [78, 80, 56];
const GRAY: [u8; 3] = [116, 118, 121];

/// Tops of every day, the common ones more than once.
const TOPS: [[u8; 3]; 16] = [WHITE, WHITE, CREAM, [172, 173, 174], GRAY, CHARCOAL, CHARCOAL, BLACK, BLACK, BLACK, NAVY, NAVY, OLIVE, [172, 154, 126], [140, 160, 184], [84, 62, 49]];
const DENIMS: [[u8; 3]; 9] = [[38, 48, 74], [38, 48, 74], [58, 78, 112], [70, 94, 128], [84, 108, 142], [130, 150, 174], [31, 31, 34], [31, 31, 34], [84, 88, 94]];
const CHINOS: [[u8; 3]; 9] = [[158, 137, 104], [172, 158, 132], [36, 44, 66], [36, 44, 66], OLIVE, [96, 98, 102], BLACK, BLACK, [88, 68, 50]];
const SUITS: [[u8; 3]; 8] = [NAVY, NAVY, CHARCOAL, CHARCOAL, BLACK, [102, 105, 110], [70, 55, 45], [52, 64, 94]];
const COATS: [[u8; 3]; 9] = [[160, 122, 84], [176, 154, 122], BLACK, BLACK, CHARCOAL, NAVY, OLIVE, [120, 122, 126], [84, 38, 45]];
const SHELLS: [[u8; 3]; 9] = [BLACK, BLACK, BLACK, NAVY, NAVY, OLIVE, CHARCOAL, [92, 38, 46], [44, 74, 58]];
const WORKWEAR: [[u8; 3]; 7] = [NAVY, NAVY, [50, 52, 56], BLACK, OLIVE, [122, 88, 56], [168, 84, 36]];
const SHIRTS: [[u8; 3]; 7] = [WHITE, WHITE, WHITE, [186, 200, 218], [186, 200, 218], [218, 196, 198], [196, 198, 200]];
const LEATHERS: [[u8; 3]; 6] = [[32, 29, 28], [32, 29, 28], [32, 29, 28], [70, 47, 35], [128, 88, 56], [76, 36, 35]];
const SNEAKERS: [[u8; 3]; 8] = [[222, 220, 214], [222, 220, 214], [222, 220, 214], [38, 38, 40], [38, 38, 40], [130, 131, 133], [40, 50, 76], [190, 176, 152]];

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

    fn hoodie(&self, up: bool) -> Vec<Garment> {
        let c = self.top(30);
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
        let horn = Cloth::new(Fabric::Rubber, self.one(161, &[[24, 23, 24], [24, 23, 24], [62, 40, 26], [92, 94, 98]]));
        if t < some {
            let mut g = Garment::hard("glasses", horn);
            if self.t(162) < 0.35 {
                // Wire, thin and dark against a face.
                g.bands = [Cloth::new(Fabric::Gloss, if self.t(163) < 0.5 { [0.105, 0.108, 0.115] } else { [0.135, 0.088, 0.036] }); 8];
            }
            return Some(g);
        }
        (self.years >= 14 && t > 0.965).then(|| Garment::hard("sunglasses", horn).band(TRIM, Cloth::new(Fabric::Gloss, [0.012, 0.012, 0.014])))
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
}

/// Everything `k` has on. `h`: their own word; `hood_up`: against the rain.
pub fn dress(k: &PersonKey, h: u64, hood_up: bool) -> Dressed {
    let w = Who { k, h, years: k.drawn_years() };
    let beach = k.outfit == OUTFIT_SWIM;
    let o = Outfit::ALL[(k.outfit as usize).min(Outfit::ALL.len() - 1)];
    let mut on: Vec<Garment> = Vec::with_capacity(8);
    let (mut short_sleeves, mut bare_shins) = (false, false);
    let t = w.t(2);
    if beach {
        // Grown-ups in swimwear, a close swim shirt and swim shorts; children
        // in a T-shirt and shorts.
        (short_sleeves, bare_shins) = (true, true);
        if k.child {
            on.push(w.tee());
        } else {
            let c = if w.t(3) < 0.4 { w.one(4, &[BLACK, NAVY, [58, 92, 104], CHARCOAL]) } else { dyed(k.fav[0]) };
            let made = Cloth::new(Fabric::Satin, c).phase(w.phase());
            on.push(Garment::of("swimtop", if w.t(5) < 0.4 { made.with(Pattern::Block, w.over(c, 6)) } else { made }));
        }
        on.extend([w.shorts(!k.child), w.sneakers()]);
    } else {
        match o {
            Outfit::Tee => {
                short_sleeves = t < 0.76;
                on.push(if short_sleeves { w.tee() } else { w.shirt(false) });
                let t = w.t(3);
                if t < if k.child { 0.5 } else { 0.18 } {
                    bare_shins = true;
                    on.push(w.shorts(false));
                } else if k.woman && t > 0.80 {
                    bare_shins = true;
                    on.push(w.skirt());
                } else {
                    on.push(w.long_legs(4));
                }
                on.push(if w.t(5) < 0.90 { w.sneakers() } else { w.boots() });
            }
            Outfit::Hoodie => {
                // (Someone with the hood up in the rain has one.)
                if hood_up || t < 0.68 { on.extend(w.hoodie(hood_up)) } else { on.push(w.sweater()) }
                on.extend([w.long_legs(4), if w.t(5) < 0.88 { w.sneakers() } else { w.boots() }]);
            }
            Outfit::WorkJacket => {
                let jacket = if t < 0.82 { w.work_jacket() } else { w.puffer() };
                let heavy = jacket.main().fabric == Fabric::Canvas;
                on.push(jacket);
                on.push(if heavy && w.t(4) < 0.7 { w.work_pants() } else { w.long_legs(4) });
                on.push(if w.t(5) < if heavy { 0.85 } else { 0.35 } { w.boots() } else { w.sneakers() });
            }
            Outfit::Suit if k.child => on.extend([w.shirt(true), w.chinos(), w.shoes()]),
            Outfit::Suit => {
                let cloth = w.suiting();
                if k.woman && t < 0.38 {
                    // A blouse, a skirt or pants with it.
                    on.push(w.shirt(true));
                } else {
                    let tie = !k.woman && w.t(3) < 0.62;
                    on.extend([w.suit_jacket(cloth), if k.woman && w.t(4) < 0.55 { w.crew_front() } else { w.shirt_front(tie) }]);
                }
                if k.woman && w.t(6) < 0.40 {
                    bare_shins = true;
                    on.push(Garment::of("skirt", cloth.sewn(Sewn::Skirt)));
                } else {
                    on.push(Garment::of("pants", cloth.sewn(Sewn::Chinos)));
                }
                on.push(w.shoes());
            }
            Outfit::Dress if k.woman && t < if k.child { 0.55 } else { 0.68 } => {
                (short_sleeves, bare_shins) = (true, true);
                on.extend([w.dress(), if w.t(5) < 0.45 { w.sneakers() } else { w.shoes() }]);
            }
            Outfit::Dress if k.woman => {
                (short_sleeves, bare_shins) = (w.t(3) < 0.6, true);
                on.push(if short_sleeves { w.tee() } else { w.shirt(false) });
                on.extend([w.skirt(), if w.t(5) < 0.55 { w.sneakers() } else { w.shoes() }]);
            }
            Outfit::Dress => on.extend([w.shirt(false), w.chinos(), if w.t(5) < 0.5 { w.sneakers() } else { w.shoes() }]),
            Outfit::Coat => {
                if t < 0.36 || k.child {
                    on.push(w.puffer());
                } else {
                    let tie = !k.woman && k.wear == 2 && w.t(3) < 0.5;
                    on.extend([w.coat(), if tie || w.t(4) < 0.35 { w.shirt_front(tie) } else { w.crew_front() }]);
                }
                on.push(w.long_legs(6));
                on.push(match w.t(5) {
                    t if t < 0.40 => w.boots(),
                    t if t < 0.70 && !k.child => w.shoes(),
                    _ => w.sneakers(),
                });
            }
        }
    }
    let hat = if hood_up || beach { None } else { w.hat(o) };
    let has_hat = hood_up || hat.is_some();
    on.extend(hat);
    on.extend(w.glasses());
    // Clothes are washed out and scuffed, or not, by what their owner has.
    for g in &mut on {
        for c in &mut g.bands {
            (c.color, c.second) = (worn(c.color, k.wear), worn(c.second, k.wear));
        }
    }
    let bag = if w.t(180) < 0.25 { accent(k.fav[1]) } else if w.t(180) < 0.60 { dyed(k.fav[1]) } else { w.one(181, &[BLACK, BLACK, NAVY, CHARCOAL, OLIVE, [120, 92, 66]]) };
    Dressed { on, short_sleeves, bare_shins, hat: has_hat, accent: worn(bag, k.wear) }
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
            let large = |g: &&Garment| !["sneakers", "shoes", "boots", "cap", "beanie", "glasses", "sunglasses", "shirtfront", "crewfront"].contains(&g.part);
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
