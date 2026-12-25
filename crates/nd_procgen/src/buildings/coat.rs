//! [r42-look] Every building's own coat: its wall material and color, the
//! tint of its glass, its roof and how dirty it has got. One rule for every
//! style, laid over the finished mesh, so two buildings of a style read as
//! two buildings from the next block and from far up (until round 42 a
//! district of one look was one color: a hundred charcoal towers, a hundred
//! tan blocks).
//!
//! - **What there is to pick from** is a menu of believable finishes
//!   ([`menu`]) for the kind of building (its style's `Family`) or, where the
//!   district look has materials of its own, for the look (Old Town stays
//!   stone, the harbor pastel). Each finish comes in three tones.
//! - **Which one** ([`pick`]) is the finish least like those already standing
//!   around it: a hash of the building's seed decides between equals, and
//!   every older neighbor counts against what looks like it, a neighbor of
//!   the same style the most and up to [`SAME_STYLE_REACH`] away. The
//!   `StyleBook` picks in build order, once in a building's life: the pick
//!   ([`Paint`]) is kept in the city (`World::paintwork`, saved), and
//!   [`painted`] gives the same coat back whatever has come and gone next
//!   door since.
//! - **How it is laid on** ([`apply`]): the color most of the walls have (the
//!   style's own main wall color) becomes the coat's, lighter and darker
//!   parts of it with it; accents of another color (painted doors, signs,
//!   colored panels) stay. The main wall changes material too where one
//!   masonry can stand for another. The same for the glass. The big flat
//!   roofs take the coat's roof finish.
//! - **Dirt** ([`soil`]): the building's grime (`weathering::building_grime`:
//!   age, condition, tier, use, style) by its own upkeep, darkening and
//!   browning the walls as a whole: the shader's streaks and grime bands are
//!   close-up detail, this is what reads from far off.
//!
//! What the city or one architect built (services, plants, landmarks) and a
//! preview of a style (no coat in its `Extras`) keep the generator's colors.
//! No draws from a style's random stream: hashes only.

use super::adjacency::Family;
use super::Style;
use crate::color::{mix, mul};
use crate::mesh::MeshData;
use crate::surface::{Geometry, Surface};
use glam::Vec3;
use nd_sim::districts::Look;
use nd_sim::hash::{mix as hmix, unit};
use nd_sim::paintwork::Paint;
use nd_sim::{LandUse, Tier};
use Surface::*;

/// How far off a building of the same style still counts against a finish.
pub const SAME_STYLE_REACH: f32 = 200.0;
/// And one of another style.
pub const OTHER_STYLE_REACH: f32 = 90.0;
/// Two wall colors nearer than this (CIE76 in Lab) look the same from a few
/// blocks off.
pub const LOOKS_SAME: f32 = 11.0;

/// One finish of a menu: the wall's material and color and the glass tint,
/// sRGB as `0xRRGGBB` (what a color picker on a photo reads).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    pub wall: Surface,
    pub color: u32,
    pub glass: u32,
    /// How common it is, `0..1`: a city is mostly gray, buff and white, with
    /// a colored one now and then.
    pub common: f32,
}

const fn f(wall: Surface, color: u32, glass: u32, common: f32) -> Finish {
    Finish { wall, color, glass, common }
}

/// What a big flat roof is covered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoofCover {
    /// Black bitumen felt.
    Felt,
    /// Pale single-ply membrane.
    Membrane,
    /// The green waterproofing paint of Asian walk-ups.
    GreenPaint,
    /// Red-brown quarry tiles.
    Tiles,
    /// Loose ballast.
    Ballast,
    /// Silver bitumen paint.
    Silver,
    /// Bare weathered concrete.
    Bare,
}

impl RoofCover {
    pub const ALL: [RoofCover; 7] = [RoofCover::Felt, RoofCover::Membrane, RoofCover::GreenPaint, RoofCover::Tiles, RoofCover::Ballast, RoofCover::Silver, RoofCover::Bare];

    fn look(self) -> (Surface, [f32; 3]) {
        match self {
            RoofCover::Felt => (RoofFelt, linear(0x4C4D50)),
            RoofCover::Membrane => (RoofFelt, linear(0xCFCEC8)),
            RoofCover::GreenPaint => (RoofFelt, linear(0x6F8378)),
            RoofCover::Tiles => (Pavers, linear(0x86675A)),
            RoofCover::Ballast => (Gravel, linear(0xA39C8E)),
            RoofCover::Silver => (RoofFelt, linear(0x9FA5AA)),
            RoofCover::Bare => (Concrete, linear(0x8B8880)),
        }
    }
}

/// A building's own coat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat {
    pub wall: Surface,
    /// Linear RGB, the finish's color in this building's tone.
    pub color: [f32; 3],
    pub glass: [f32; 3],
    pub roof: RoofCover,
    /// How well it is kept, `0.55` (washed every year) to `1.5` (never).
    pub upkeep: f32,
    /// What the city keeps of it ([`painted`]); its netting is one of
    /// [`NETS`].
    pub paint: Paint,
    /// `color` and `glass` in Lab: every younger building near compares its
    /// own with them.
    labs: [Vec3; 2],
}

/// [r42-look] (B22) Debris netting on a tower going up, the contractor's own
/// (sRGB): every league tower wore the same green, and with the same pale
/// glazing five of them on one street read as one tower copied. [r43-color]
/// The one list for every scaffold in town, as such nets look after a summer:
/// green, blue gray, off-white, charcoal, tan, gray.
pub const NETS: [u32; 6] = [0x5E7567, 0x5C6F84, 0xB4B1A6, 0x4A4C50, 0x9C8A70, 0x827E76];

impl Coat {
    /// The netting's color, linear.
    pub fn netting(&self) -> [f32; 3] {
        linear(NETS[self.paint.net as usize % NETS.len()])
    }
}

/// `0xRRGGBB` sRGB to linear.
pub fn linear(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| {
        let c = ((hex >> s) & 0xFF) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

/// Linear RGB to CIE Lab (D65).
pub fn lab(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|x| x.max(0.0));
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.9505);
    let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
    let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.089);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// How different two linear colors look (CIE76).
pub fn difference(a: [f32; 3], b: [f32; 3]) -> f32 {
    seen(a).distance(seen(b))
}

/// A linear color where the eye puts it (Lab): how far apart two stand is
/// how different they look.
fn seen(c: [f32; 3]) -> Vec3 {
    Vec3::from(lab(c))
}

// ── the menus ──────────────────────────────────────────────────────────────

/// Homes: brick, tile, stucco and concrete, as a dense Asian city wears.
const HOMES: &[Finish] = &[
    f(Brick, 0x9A5644, 0x7C8E98, 0.35),
    f(Brick, 0x6B4C40, 0x6F7C84, 0.40),
    f(Brick, 0xB09A7C, 0x7F908E, 0.80),
    f(Tile, 0xD6D3CA, 0x8A9FAE, 1.00),
    f(Plaster, 0xD2C3A2, 0x7C8E98, 1.00),
    f(Tile, 0xC4A092, 0x86949A, 0.50),
    f(Plaster, 0xA3B09E, 0x768A87, 0.45),
    f(Plaster, 0x9DAAB4, 0x7990A0, 0.55),
    f(Plaster, 0xB8936A, 0x7F8888, 0.35),
    f(Concrete, 0x99968F, 0x7C8890, 1.00),
    f(Tile, 0x5E6266, 0x647078, 0.60),
    f(Plaster, 0xA06E5A, 0x7F8888, 0.25),
    f(Tile, 0x8A9C97, 0x6F8785, 0.50),
    f(Plaster, 0xDEDACF, 0x8A9CA6, 1.00),
];

/// Offices and high towers: glass, metal and stone.
const TOWERS: &[Finish] = &[
    f(Panel, 0xB4B9BC, 0x6F8CA3, 1.00),
    f(Stone, 0xD6D0C4, 0x7C95A0, 1.00),
    f(Panel, 0x6B5846, 0x7C6C58, 0.35),
    f(Panel, 0x3E4246, 0x48535C, 0.55),
    f(Stone, 0xB5A48A, 0x71897F, 0.80),
    f(Panel, 0x737C78, 0x5F8478, 0.50),
    f(Panel, 0x9A8C74, 0x8F8470, 0.30),
    f(Stone, 0x9C8880, 0x7C868E, 0.55),
    f(Panel, 0x4C5A6C, 0x4A6684, 0.50),
    f(Concrete, 0xA3A19B, 0x74899A, 1.00),
    f(Panel, 0xE2E2DE, 0x93A9B8, 1.00),
    f(Brick, 0x8A5244, 0x717D84, 0.20),
];

/// The neon and night looks: dark walls, but each its own dark, and a pale
/// or a brick one among them.
const DARK: &[Finish] = &[
    f(Panel, 0x3C3D41, 0x465058, 1.00),
    f(Brick, 0x63382F, 0x57514E, 0.35),
    f(Panel, 0x3A4656, 0x3F5A74, 0.70),
    f(Panel, 0x38463F, 0x446458, 0.45),
    f(Panel, 0x62503C, 0x75624A, 0.45),
    f(Plaster, 0x4E444E, 0x565260, 0.25),
    f(Stone, 0x8A8680, 0x6C8089, 1.00),
    f(Concrete, 0x6C6F72, 0x566B78, 1.00),
    f(Panel, 0xB5AFA3, 0x7C919E, 0.80),
    f(Brick, 0x7F5C4A, 0x6B7270, 0.40),
    f(Panel, 0x78848E, 0x607F97, 0.70),
    f(Panel, 0x857860, 0x827660, 0.30),
];

/// Works, yards and farms: painted sheet, brick and block.
const WORKS: &[Finish] = &[
    f(Metal, 0xB0B4B4, 0x7C8A92, 1.00),
    f(Metal, 0x84948A, 0x7C8A92, 0.60),
    f(Metal, 0x86503F, 0x7C8A92, 0.40),
    f(Metal, 0x5C7284, 0x7C8A92, 0.60),
    f(Metal, 0xC8C1AC, 0x7C8A92, 1.00),
    f(Brick, 0x8A5344, 0x7C8A92, 0.50),
    f(Concrete, 0x96948C, 0x7C8A92, 1.00),
    f(Metal, 0x5D5F60, 0x7C8A92, 0.70),
    f(Brick, 0xA58E72, 0x7C8A92, 0.60),
    f(Metal, 0xAE9466, 0x7C8A92, 0.25),
];

/// Old Town: stone, lime wash and brick.
const OLD: &[Finish] = &[
    f(Stone, 0xC9B48C, 0x74848C, 0.80),
    f(Stone, 0x9C9A92, 0x74848C, 0.80),
    f(Brick, 0x96523F, 0x74848C, 0.80),
    f(Plaster, 0xDDD0B2, 0x74848C, 0.80),
    f(Plaster, 0xC79A62, 0x74848C, 0.80),
    f(Stone, 0xB08A6A, 0x74848C, 0.80),
    f(Plaster, 0xBE8672, 0x74848C, 0.80),
    f(Brick, 0x74493C, 0x74848C, 0.80),
    f(Plaster, 0xB7B49E, 0x74848C, 0.80),
];

/// Brick quarters (Foundry Row, the Empire District).
const BRICKS: &[Finish] = &[
    f(Brick, 0x99503C, 0x74848C, 0.65),
    f(Brick, 0x7A3A30, 0x74848C, 0.55),
    f(Brick, 0xBF9C6C, 0x74848C, 0.70),
    f(Brick, 0x5C4038, 0x74848C, 0.80),
    f(Brick, 0xB0705A, 0x74848C, 0.80),
    f(Brick, 0xD4CCBC, 0x74848C, 1.00),
    f(Stone, 0xC2B598, 0x74848C, 1.00),
    f(Stone, 0x7C5847, 0x74848C, 0.80),
    f(Brick, 0x54585C, 0x74848C, 0.80),
    f(Brick, 0x8F7A62, 0x74848C, 0.80),
];

/// The harbor's salt-faded pastels.
const PASTEL: &[Finish] = &[
    f(Plaster, 0xA9CDB4, 0x86A2AC, 0.80),
    f(Plaster, 0xA2C0D6, 0x86A2AC, 0.80),
    f(Plaster, 0xEAD49A, 0x86A2AC, 0.80),
    f(Plaster, 0xE4AC9C, 0x86A2AC, 0.80),
    f(Plaster, 0xBFB2D2, 0x86A2AC, 0.80),
    f(Plaster, 0xEDE6D4, 0x86A2AC, 0.80),
    f(Siding, 0x6E93A8, 0x86A2AC, 0.80),
    f(Plaster, 0xD98A74, 0x86A2AC, 0.80),
    f(Plaster, 0xE2B66C, 0x86A2AC, 0.80),
    f(Siding, 0xCBD6D0, 0x86A2AC, 0.80),
];

/// Lantern Alley and the walled lanes: stained stucco and faded tile.
const LANES: &[Finish] = &[
    f(Plaster, 0xCFC09C, 0x7F8C8C, 0.80),
    f(Plaster, 0x8CA894, 0x7F8C8C, 0.80),
    f(Plaster, 0xC99C5C, 0x7F8C8C, 0.80),
    f(Plaster, 0xC48C80, 0x7F8C8C, 0.80),
    f(Brick, 0x7C4436, 0x7F8C8C, 0.80),
    f(Tile, 0x7C9C9C, 0x7F8C8C, 0.80),
    f(Concrete, 0x8F8D86, 0x7F8C8C, 0.80),
    f(Plaster, 0xA5523C, 0x7F8C8C, 0.80),
    f(Tile, 0xBCC2BC, 0x7F8C8C, 0.80),
    f(Plaster, 0x7C90A8, 0x7F8C8C, 0.80),
];

/// Garden suburbs and the eco village: stucco, brick, boards, clay.
const GREEN: &[Finish] = &[
    f(Plaster, 0xE0D8C0, 0x86A2AC, 0.80),
    f(Brick, 0xA05C46, 0x86A2AC, 0.80),
    f(Siding, 0xB8BFAA, 0x86A2AC, 0.80),
    f(Siding, 0x9C7850, 0x86A2AC, 0.80),
    f(Plaster, 0xCFA47C, 0x86A2AC, 0.80),
    f(Siding, 0x8CA0AC, 0x86A2AC, 0.80),
    f(Brick, 0xBC9670, 0x86A2AC, 0.80),
    f(Plaster, 0xB4B49C, 0x86A2AC, 0.80),
    f(Siding, 0xE4E2D8, 0x86A2AC, 0.80),
    f(Brick, 0x7C4C3C, 0x86A2AC, 0.80),
];

/// The campuses: pale panels, a dark or a bright one, tinted glass.
const CAMPUS: &[Finish] = &[
    f(Panel, 0xE2E2DC, 0x8CB4C8, 1.00),
    f(Panel, 0xA8B0B4, 0x6C98B8, 0.80),
    f(Panel, 0x54585C, 0x587482, 0.80),
    f(Concrete, 0xB4B0A6, 0x7CA49C, 1.00),
    f(Panel, 0xC87C4C, 0x8C9CA4, 0.40),
    f(Panel, 0x7CA48C, 0x74A894, 0.55),
    f(Brick, 0xA86C54, 0x7C94A0, 0.80),
    f(Panel, 0x5C84A4, 0x5C90B8, 0.55),
    f(Panel, 0xD6BC7C, 0xA89C74, 0.45),
    f(Siding, 0xA88460, 0x86A2AC, 0.80),
];

/// The capsule domes: white shells, each its own white.
const SHELLS: &[Finish] = &[
    f(Panel, 0xF0F0EC, 0x7CA0B8, 0.80),
    f(Panel, 0xF0E4DC, 0x9C948C, 0.80),
    f(Panel, 0xDCE8F0, 0x6C98B8, 0.80),
    f(Panel, 0xE0ECE0, 0x7CA898, 0.80),
    f(Panel, 0xF0E8CC, 0xA89C74, 0.80),
    f(Panel, 0xD4D6D8, 0x74848C, 0.80),
    f(Panel, 0xECDCE4, 0x948CA4, 0.80),
];

/// [r46-estates] Housing estates in the Chinese looks: mosaic tile and paint
/// in the pale colors a developer orders by the ton, a stronger one now and
/// then.
const ESTATES: &[Finish] = &[
    f(Tile, 0xE4DCC6, 0x7C95A0, 1.00),
    f(Tile, 0xDDC2B2, 0x86949A, 0.90),
    f(Tile, 0xE6E4DC, 0x7F98A8, 1.00),
    f(Plaster, 0xE2CC98, 0x7F908E, 0.80),
    f(Tile, 0xBFD0BC, 0x768A87, 0.70),
    f(Tile, 0xBECDD6, 0x7990A0, 0.80),
    f(Plaster, 0xD8B596, 0x7F8888, 0.70),
    f(Plaster, 0xC9C6BC, 0x7C8890, 0.90),
    f(Tile, 0xCDA08C, 0x7F8888, 0.45),
    f(Tile, 0xB9B08E, 0x7F908E, 0.50),
];

/// The finishes a building may wear, by its district look where that has
/// materials of its own, else by its style's family; empty: it keeps the
/// generator's colors (see the file's header).
pub fn menu(style: Style, look: Option<Look>, land_use: LandUse) -> &'static [Finish] {
    let family = style.def().family;
    if style == Style::Supertall {
        return TOWERS;
    }
    if family == Family::Special && land_use != LandUse::Residential {
        return &[];
    }
    // Homes piled of real boxes, tin and tarp have their colors by the piece.
    if matches!(style, Style::Stacks | Style::Shacks | Style::TrailerPark | Style::Huts | Style::TinShacks | Style::PatchStack) {
        return &[];
    }
    if Style::CAPSULE.contains(&style) {
        return SHELLS;
    }
    if matches!(style, Style::EstateTower | Style::EstateSlab | Style::EstateWalkup) {
        return ESTATES;
    }
    let works = matches!(family, Family::Heavy | Family::Logistics | Family::Farm);
    match look {
        Some(Look::Historic) => OLD,
        Some(Look::BrickSteel | Look::Empire) => BRICKS,
        Some(Look::HarbourPastel) => PASTEL,
        Some(Look::Lantern | Look::NightMarket | Look::Patchwork) => LANES,
        Some(Look::Garden | Look::Suburban | Look::Eco | Look::SolarpunkGreen) => GREEN,
        Some(Look::GlassCampus | Look::TechCampus) if !works => CAMPUS,
        Some(Look::NeonStrip | Look::SkylineLuxe) => DARK,
        Some(Look::Capsule) => SHELLS,
        _ => match family {
            Family::Slum | Family::Walkup | Family::Slab | Family::Special => HOMES,
            Family::Retail => HOMES,
            Family::Night => DARK,
            Family::Spire | Family::Office | Family::Luxury => TOWERS,
            Family::Tech => CAMPUS,
            Family::Heavy | Family::Logistics | Family::Farm => WORKS,
        },
    }
}

/// The tones a finish comes in (its color times this).
const TONES: [f32; 3] = [0.62, 1.0, 1.36];
/// How far a finish is grayed: weather, dust and the camera take that much
/// of a paint card's color, the pale tones more.
const FADED: f32 = 0.22;
/// [r43-color] And of a wall color still strong after that, what a wall that
/// stands in all weather keeps (`old_paint::faded`).
const KEPT: f32 = 0.6;
/// No paint is whiter than this (linear).
const WHITEST: f32 = 0.86;

/// A finish's color in tone `k`, as it stands in the street.
fn weathered_tone(hex: u32, k: f32) -> [f32; 3] {
    let c = linear(hex);
    let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    crate::old_paint::faded(toned(mix(c, [l; 3], FADED + 0.22 * (k - 1.0).max(0.0)), k), KEPT)
}

fn toned(c: [f32; 3], k: f32) -> [f32; 3] {
    let k = k.min(WHITEST / c[0].max(c[1]).max(c[2]).max(1e-3));
    mul(c, k)
}

/// A building already standing near the one being painted.
#[derive(Clone, Copy, Debug)]
pub struct Beside {
    pub coat: Coat,
    /// Of the same style, or both of the tall glass kinds ([`akin`]).
    pub akin: bool,
    /// Lot center to lot center, meters.
    pub distance: f32,
}

/// Whether two styles are taken for one another from afar: the same style,
/// or two towers of glass and stone (which read by color more than by form).
pub fn akin(a: Style, b: Style) -> bool {
    a == b || (glassy(a) && glassy(b))
}

fn glassy(s: Style) -> bool {
    matches!(s.def().family, Family::Spire | Family::Office) || s == Style::Supertall
}

/// How much a finish's rarity (`1 - common`) weighs beside the chance of a
/// seed (0.8) and the likeness of a neighbor next door (up to 12).
const TASTE: f32 = 1.3;

/// What a tone other than the finish's own costs: the poor quarters go to
/// the darker one and leave the pale, the rich the other way around.
fn off_tone(tier: Tier, tone: usize) -> f32 {
    match (tone, tier) {
        (1, _) => 0.0,
        (0, Tier::High) | (2, Tier::Low) => 0.5,
        _ => 0.15,
    }
}

/// The coat a building of `style` puts on beside `near` (the older buildings
/// around it): the finish and tone least like theirs, by its seed between
/// equals. `None`: it keeps the generator's colors.
pub fn pick(style: Style, look: Option<Look>, land_use: LandUse, tier: Tier, seed: u64, near: &[Beside]) -> Option<Coat> {
    let glassy = glassy(style);
    // Each neighbor in reach: its colors, and how much it counts. Next door
    // counts far more than the other end of the street.
    let others: Vec<([Vec3; 2], f32, f32)> = near
        .iter()
        .filter_map(|n| {
            let (reach, weight) = if n.akin { (SAME_STYLE_REACH, 3.0) } else { (OTHER_STYLE_REACH, 1.2) };
            let k = 1.0 - n.distance / reach;
            (k > 0.0).then(|| (n.coat.labs, weight, k + 3.0 * k.powi(6)))
        })
        .collect();
    let mut best: Option<(f32, usize, &Finish)> = None;
    for (i, fin) in menu(style, look, land_use).iter().enumerate() {
        let glass = seen(weathered_tone(fin.glass, 1.0));
        for (j, k) in TONES.iter().enumerate() {
            let wall = seen(weathered_tone(fin.color, *k));
            let taste = unit(hmix(seed, (0xC0A7 + i * 8 + j) as u64)) * 0.8 + off_tone(tier, j) + (1.0 - fin.common) * TASTE;
            let likeness = |(labs, weight, close): &([Vec3; 2], f32, f32)| {
                // A glass tower is told from the next by its glass as much
                // as its frame.
                let walls = labs[0].distance(wall);
                let d = if glassy { 0.5 * walls + 0.5 * labs[1].distance(glass) } else { walls };
                weight * (-(d / LOOKS_SAME).powi(2) * 0.7).exp() * close
            };
            let cost = taste + others.iter().map(likeness).sum::<f32>();
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, j, fin));
            }
        }
    }
    let (_, tone, fin) = best?;
    // The debris netting of its site: the one least worn around it.
    let net = (0..NETS.len()).min_by_key(|&k| (near.iter().filter(|n| n.akin && n.coat.paint.net == k as u8).count(), hmix(seed, 0x9E7 + k as u64))).unwrap_or(0) as u8;
    Some(wear(fin, Paint { finish: fin.color, tone: tone as u8, net }, style, seed))
}

/// The coat of a building painted before ([`pick`], kept as `paint`).
/// `None`: a building of this kind wears no such finish (it was of another
/// kind then, or the menus have changed): it is painted anew.
pub fn painted(style: Style, look: Option<Look>, land_use: LandUse, seed: u64, paint: Paint) -> Option<Coat> {
    let fin = menu(style, look, land_use).iter().find(|f| f.color == paint.finish)?;
    (usize::from(paint.tone) < TONES.len()).then(|| wear(fin, paint, style, seed))
}

/// Finish `fin` as `paint` says, on a building of `style`: its roof and its
/// upkeep are its own, by its seed.
fn wear(fin: &Finish, paint: Paint, style: Style, seed: u64) -> Coat {
    let covers = roof_covers(style.def().family);
    let total: f32 = covers.iter().map(|c| c.1).sum();
    let mut r = unit(hmix(seed, 0xB00F)) * total;
    let roof = covers.iter().find(|c| { r -= c.1; r < 0.0 }).unwrap_or(&covers[0]).0;
    let (color, glass) = (weathered_tone(fin.color, TONES[usize::from(paint.tone)]), weathered_tone(fin.glass, 1.0));
    Coat { wall: fin.wall, color, glass, roof, paint, upkeep: 0.55 + 0.95 * unit(hmix(seed, 0x5011)), labs: [seen(color), seen(glass)] }
}

/// The flat-roof covers of a kind of building, with their weights.
fn roof_covers(family: Family) -> &'static [(RoofCover, f32)] {
    use RoofCover::*;
    match family {
        Family::Slum | Family::Walkup | Family::Slab | Family::Retail | Family::Night | Family::Special => &[(Felt, 1.0), (GreenPaint, 0.45), (Tiles, 0.45), (Silver, 0.8), (Bare, 1.0), (Ballast, 0.9), (Membrane, 0.5)],
        Family::Spire | Family::Office | Family::Luxury | Family::Tech => &[(Membrane, 1.0), (Felt, 1.0), (Ballast, 1.0), (Silver, 0.7), (Bare, 0.5), (Tiles, 0.3), (GreenPaint, 0.2)],
        Family::Heavy | Family::Logistics | Family::Farm => &[(Silver, 1.0), (Felt, 1.0), (Bare, 0.8), (Membrane, 0.5), (Ballast, 0.4)],
    }
}

// ── laying it on ───────────────────────────────────────────────────────────

/// The surfaces a wall is made of.
fn is_wall(s: Surface) -> bool {
    matches!(s.base(), Concrete | Plaster | Brick | Stone | Panel | Tile | Metal | Siding | Stucco)
}

/// Walls that may stand for one another (sheet walls keep their ribs, and
/// masonry never becomes sheet).
fn masonry(s: Surface) -> bool {
    matches!(s.base(), Concrete | Plaster | Brick | Stone | Panel | Tile | Stucco | Siding)
}

/// A vertex normal of an upright face.
fn upright(n: [f32; 3]) -> bool {
    n[1].abs() < 0.5
}

/// Area of triangle `t` of `m`.
fn area(m: &MeshData, t: &[u32]) -> f32 {
    let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
    (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5
}

/// The main wall color of a finished building and its area (m²): what it is
/// from a few blocks off.
pub fn main_wall(g: &Geometry) -> Option<([f32; 3], f32)> {
    main_color(g, is_wall)
}

/// The color most of the upright area of the base meshes `pick` lets through
/// has, and that area: areas are gathered by color to a coarse step in Lab,
/// the biggest group's mean taken.
fn main_color(g: &Geometry, pick: impl Fn(Surface) -> bool) -> Option<([f32; 3], f32)> {
    let mut groups: std::collections::BTreeMap<[i32; 3], (f32, [f32; 3])> = Default::default();
    for (_, m) in g.iter().filter(|(s, _)| pick(*s)) {
        for t in m.indices.chunks_exact(3) {
            let i = t[0] as usize;
            if !upright(m.normals[i]) {
                continue;
            }
            let a = area(m, t);
            let c = m.colors[i];
            let c = [c[0], c[1], c[2]];
            let key = lab(c).map(|x| (x / 9.0).round() as i32);
            let e = groups.entry(key).or_insert((0.0, [0.0; 3]));
            e.0 += a;
            for k in 0..3 {
                e.1[k] += c[k] * a;
            }
        }
    }
    groups.into_values().max_by(|a, b| a.0.total_cmp(&b.0)).filter(|g| g.0 > 0.0).map(|(a, c)| (c.map(|x| x / a), a))
}

/// How much `c` is a shade of `main`, `1` the same hue .. `0` an accent of
/// its own: lightness counts a third of what hue and chroma do.
fn shade_of(c: [f32; 3], main: [f32; 3]) -> f32 {
    let (a, b) = (lab(c), lab(main));
    let d = ((a[0] - b[0]) * 0.33).hypot((a[1] - b[1]).hypot(a[2] - b[2]));
    1.0 - nd_sim::geom::smoothstep(9.0, 20.0, d)
}

/// `c`, a shade of `main`, as the same shade of `to`.
fn repaint(c: [f32; 3], main: [f32; 3], to: [f32; 3], share: f32) -> [f32; 3] {
    let l = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    // The shade keeps its lightness beside the main color, within what paint
    // can be (a near black trim over a charcoal wall is not white over cream).
    let k = (l(c) / l(main).max(0.01)).clamp(0.45, 1.6);
    mix(c, toned(to, k), share)
}

/// The dirt on a building's walls as a whole, `0..=0.5`, from its grime
/// (`weathering::building_grime`) and its upkeep.
pub fn soil(grime: f32, upkeep: f32) -> f32 {
    (grime * upkeep * 0.55).clamp(0.0, 0.5)
}

/// `c` under dirt `k`: darker, and toward the brown gray of soot and rust.
fn soiled(c: [f32; 3], k: f32) -> [f32; 3] {
    let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let dirt = [l * 0.62, l * 0.54, l * 0.45];
    mix(c, dirt, k)
}

/// Paint a finished building with its coat (`grime` as `soil` takes it).
pub fn apply(g: &mut Geometry, coat: &Coat, grime: f32) {
    let dirt = soil(grime, coat.upkeep);
    if let Some((main, _)) = main_color(g, is_wall) {
        let to = soiled(coat.color, dirt);
        let swap_to = if masonry(coat.wall) { Some(coat.wall) } else { None };
        for layer in std::iter::once(&mut g.parts).chain(g.detail.iter_mut().filter(|l| !l.is_empty())) {
            let mut moved = MeshData::default();
            for s in Surface::ALL.into_iter().filter(|s| is_wall(*s)) {
                let m = &mut layer[s.index()];
                if m.is_empty() {
                    continue;
                }
                let shares: Vec<f32> = m.colors.iter().zip(&m.normals).map(|(c, n)| if upright(*n) { shade_of([c[0], c[1], c[2]], main) } else { 0.0 }).collect();
                for (c, k) in m.colors.iter_mut().zip(&shares) {
                    if *k > 0.0 {
                        let n = repaint([c[0], c[1], c[2]], main, to, *k);
                        *c = [n[0], n[1], n[2], c[3]];
                    }
                }
                if swap_to.is_some_and(|t| t != s) && masonry(s) && !s.is_worn() {
                    moved.append(&take_triangles(m, |t| t.iter().all(|i| shares[*i as usize] > 0.5)));
                }
            }
            if let Some(t) = swap_to.filter(|_| !moved.is_empty()) {
                layer[t.index()].append(&moved);
            }
        }
    }
    glaze(g, coat, dirt);
    roofs(g, coat, dirt);
}

/// The glass alone (a tower still going up: its bare frame stays concrete).
pub fn glaze(g: &mut Geometry, coat: &Coat, dirt: f32) {
    let Some((main, _)) = main_color(g, |s| s == Glass) else { return };
    let to = soiled(coat.glass, dirt * 0.4);
    for (_, m) in g.meshes_mut().filter(|(s, _)| *s == Glass) {
        for (c, n) in m.colors.iter_mut().zip(&m.normals) {
            if upright(*n) {
                let old = [c[0], c[1], c[2]];
                let new = repaint(old, main, to, shade_of(old, main));
                *c = [new[0], new[1], new[2], c[3]];
            }
        }
    }
}

/// Take the triangles `want` says yes to out of `m`, with their vertices.
fn take_triangles(m: &mut MeshData, want: impl Fn(&[u32]) -> bool) -> MeshData {
    let mut out = MeshData::default();
    let mut map = std::collections::HashMap::new();
    let aux = m.aux_full();
    let mut keep = Vec::with_capacity(m.indices.len());
    for t in m.indices.chunks_exact(3) {
        if !want(t) {
            keep.extend_from_slice(t);
            continue;
        }
        for &i in t {
            let j = *map.entry(i).or_insert_with(|| {
                let k = i as usize;
                out.positions.push(m.positions[k]);
                out.normals.push(m.normals[k]);
                out.colors.push(m.colors[k]);
                out.uvs.push(m.uvs[k]);
                out.tangents.push(m.tangents[k]);
                if let Some(a) = aux.get(k) {
                    out.aux.push(*a);
                }
                out.positions.len() as u32 - 1
            });
            out.indices.push(j);
        }
    }
    if out.is_empty() {
        return out;
    }
    m.indices = keep;
    m.drop_unused();
    out
}

/// The flat roofs: every big plain one takes the coat's cover.
fn roofs(g: &mut Geometry, coat: &Coat, dirt: f32) {
    let found = super::rooftop::roof_levels(g);
    if found.is_empty() {
        return;
    }
    let (cover, color) = coat.roof.look();
    let color = soiled(color, dirt * 0.6);
    let l = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let mut moved = MeshData::default();
    for s in Surface::ALL.into_iter().filter(|s| matches!(s, Concrete | Plaster | Panel | Stone | Brick | Stucco | RoofFelt | Pavers | Matte)) {
        let m = &mut g.parts[s.index()];
        if m.is_empty() {
            continue;
        }
        let on: Vec<bool> = (0..m.positions.len())
            .map(|i| {
                let (p, n, k) = (m.positions[i], m.normals[i], m.colors[i]);
                // A plain roof, not a painted deck, a court or a pool's rim.
                let lb = lab([k[0], k[1], k[2]]);
                n[1] > 0.99 && lb[1].hypot(lb[2]) < 16.0 && found.iter().any(|r| r.holds(Vec3::from(p)))
            })
            .collect();
        let (mut sum, mut n) = (0.0, 0);
        for (k, _) in m.colors.iter().zip(&on).filter(|(_, on)| **on) {
            sum += l([k[0], k[1], k[2]]);
            n += 1;
        }
        if n == 0 {
            continue;
        }
        let mean = (sum / n as f32).max(0.01);
        for (k, _) in m.colors.iter_mut().zip(&on).filter(|(_, on)| **on) {
            // Sheets and patches keep their tone beside the roof's own.
            let t = (l([k[0], k[1], k[2]]) / mean).clamp(0.75, 1.3);
            let n = toned(color, t);
            *k = [n[0], n[1], n[2], k[3]];
        }
        if s != cover {
            moved.append(&take_triangles(m, |t| t.iter().all(|i| on[*i as usize])));
        }
    }
    if !moved.is_empty() {
        g.parts[cover.index()].append(&moved);
    }
}

#[cfg(test)]
#[path = "coat_tests.rs"]
mod coat_tests;
