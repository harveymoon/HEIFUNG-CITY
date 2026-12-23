//! [r43-land] What open country is made of, and the map-wide pictures of it
//! the ground shader reads.
//!
//! One rule ([`LandColours::wild`]) says what lies at a place: green or dry
//! grass by how water gathers there, bare earth where the ground is worn or
//! steep, rock on the steep crests with broken stone below, brush in the
//! beds of the gullies and dark scrub on the lower slopes, a faint worn path
//! here and there. Its colors are the climate's row (`climate::WildLook`), and
//! its shape is the water's ([`relief`](super::relief)).
//!
//! The ground mesh's vertices stand 8 m apart on the map and up to 256 m
//! apart near the horizon, far too coarse for a gully. So the same rule is
//! also drawn into two square pictures ([`WildMap`]), one over the map and
//! the country round it, one out to the horizon: a color, and the relief's
//! bend of the normal with how shut in and how rocky the place is.

use super::heightfield::{by_rows, GroundSpot, LandColours, SpotCover};
use super::relief::{carve, Relief};
use crate::color::{mix, mul};
use glam::Vec2;
use nd_sim::geom::smoothstep;
use nd_sim::landscape::far::FarLand;

/// Smooth value noise in 0..1, `size` meters between its points.
pub(crate) fn patch(seed: u64, p: Vec2, size: f32) -> f32 {
    let q = p / size;
    let i = q.floor();
    let f = q - i;
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let at = |x: i64, y: i64| nd_sim::hash::lattice01(seed, i.x as i64 + x, i.y as i64 + y);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * u.x;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * u.x;
    top + (low - top) * u.y
}

/// A place in open country, as the rule sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WildSpot {
    pub p: Vec2,
    /// The natural ground: its height, and its slope by x and z.
    pub h: f32,
    pub slope: Vec2,
    pub relief: Relief,
    /// Meters to the nearest water.
    pub water: f32,
    pub cover: Option<SpotCover>,
    /// The finest patches worth drawing, meters.
    pub finest: f32,
}

/// What lies there: its color (rock and all), and how much of it is rock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Wild {
    pub rgb: [f32; 3],
    pub rock: f32,
}

impl LandColours {
    /// What open country is made of at `s`.
    pub(crate) fn wild(&self, s: WildSpot) -> Wild {
        let look = &self.wild_look;
        let seed = self.seed;
        let (r, p) = (s.relief, s.p);
        let steep = s.slope.length();
        let full = (s.slope + r.grad).length();
        // Patches: hundreds of meters, tens, and a few.
        let broad = patch(seed ^ 0xA1, p, 310.0) * 0.6 + patch(seed ^ 0xA2, p, 120.0) * 0.4;
        let mid = if s.finest < 60.0 { patch(seed ^ 0xA3, p, 47.0) * 0.6 + patch(seed ^ 0xA4, p, 19.0) * 0.4 } else { 0.5 };
        let fine = if s.finest < 12.0 { patch(seed ^ 0xA5, p, 8.0) } else { 0.5 };
        // Dry where water runs off (crests, slopes, high ground), wet by
        // the water and in the beds.
        let lift = s.h - self.base;
        let dry = look.dryness + (broad - 0.5) * 1.15 + (mid - 0.5) * 0.65 + (fine - 0.5) * 0.25 + r.crest * 0.22 + 0.25 * smoothstep(0.15, 0.6, steep) - 0.22 * (1.0 - smoothstep(15.0, 160.0, s.water));
        let mut rgb = mix(look.green, look.dry, smoothstep(0.22, 0.86, dry));
        // Bare earth: worn spots on the flat, more of it as the slope grows.
        let worn = patch(seed ^ 0xB1, p, 73.0) * 0.55 + mid * 0.45;
        let earth = smoothstep(0.70, 0.86, worn) * 0.55 + smoothstep(0.24, 0.62, full + (worn - 0.5) * 0.45) * 0.72 * (0.45 + 0.55 * smoothstep(-0.35, 0.25, r.crest));
        rgb = mix(rgb, look.earth, (earth * (0.55 + 0.45 * smoothstep(0.1, 0.7, dry))).min(0.88));
        // A faint worn path: the line between two broad patches.
        if s.finest < 12.0 && steep < 0.42 {
            let warp = Vec2::new(patch(seed ^ 0xC2, p, 60.0), patch(seed ^ 0xC3, p, 60.0)) * 46.0;
            let line = (patch(seed ^ 0xC1, p + warp, 260.0) - 0.5).abs() * 260.0;
            let path = (1.0 - smoothstep(0.8, 3.4, line)) * smoothstep(0.45, 0.62, broad) * (1.0 - smoothstep(0.25, 0.42, steep));
            rgb = mix(rgb, mul(look.earth, 1.12), path * 0.6);
        }
        // Dark scrub in patches low on the slopes, and what gathers in the
        // beds of the gullies, high or low.
        let low = 1.0 - smoothstep(90.0, 330.0, lift);
        let clump = broad * 0.45 + mid * 0.4 + fine * 0.15 - r.crest * 0.16;
        let scrub = smoothstep(0.66 - 0.30 * look.scrubby, 0.80 - 0.30 * look.scrubby, clump) * (0.35 + 0.65 * low) * smoothstep(0.04, 0.16, steep + 0.06 * look.scrubby);
        rgb = mix(rgb, look.scrub, scrub * 0.9);
        let bed = smoothstep(0.12, 0.62, -r.crest) * smoothstep(0.05, 0.4, r.cut) * (1.0 - 0.45 * smoothstep(330.0, 620.0, lift));
        rgb = mix(rgb, look.bed, bed * 0.88);
        if let Some(c) = s.cover {
            rgb = self.covered(rgb, c, broad);
        }
        // Rock: on the steep crests first, everywhere on a cliff; scree
        // (paler broken stone) round and below it.
        let show = full * 0.55 + steep * 0.6 + r.crest * 0.17 + (mid - 0.5) * 0.30 + (fine - 0.5) * 0.12 + 0.12 * smoothstep(150.0, 480.0, lift);
        let rock = smoothstep(look.bare_from - 0.03, look.bare_from + 0.26, show).max(smoothstep(0.95, 1.25, steep));
        let scree = smoothstep(look.bare_from - 0.16, look.bare_from + 0.08, show) * (1.0 - rock) * smoothstep(0.40, 0.72, mid);
        let face = self.face(s.h, broad * 0.4 + mid * 0.35 + fine * 0.25);
        rgb = mix(rgb, mix(mul(face, 1.15), look.earth, 0.35), scree * 0.6);
        rgb = mix(rgb, face, rock * 0.94);
        let up = 1.0 / (1.0 + steep * steep).sqrt();
        Wild { rgb: self.snowed(rgb, s.h, up, r.crest), rock }
    }

    /// [`wild`](Self::wild) at `p` on the natural ground `height`, with the
    /// water's relief down to `finest` meters.
    pub(crate) fn wild_at(&self, height: &dyn Fn(Vec2) -> f32, p: Vec2, step: f32, water: f32, cover: Option<SpotCover>, finest: f32) -> (Wild, Relief) {
        let h = height(p);
        let slope = super::relief::slope_of(height, p, step);
        let relief = carve(self.seed, p, slope, h - self.base, finest);
        (self.wild(WildSpot { p, h, slope, relief, water, cover, finest }), relief)
    }
}

/// How far each way the slope is read, meters: wide enough to smooth the
/// sim's 10 m cells away.
pub(crate) const SLOPE_STEP: f32 = 15.0;

/// One square picture of the country, in mip levels, `side` texels along an
/// edge at the first.
pub struct WildLevel {
    /// Half the side of the square it covers, meters, round the map's middle.
    pub half: f32,
    pub side: usize,
    /// sRGB color; alpha how far the ground's own vertex colors give way to
    /// it (none by the water, whose strip is its own).
    pub color: Vec<u8>,
    /// The relief's rise by x and by z ([`GRAD_RANGE`] either way), how
    /// open to the sky the place is, and how much of it is rock.
    pub shape: Vec<u8>,
}

/// The steepest relief a texel can hold, rise over run.
pub const GRAD_RANGE: f32 = 1.25;

/// The country round one map, for the ground shader.
pub struct WildMap {
    pub near: WildLevel,
    pub far: WildLevel,
    /// The low ground's height, meters.
    pub base: f32,
}

/// Texels along the side of either level.
pub const SIDE: usize = 2048;
/// How far past the land the near level reaches, meters.
const NEAR_PAST: f32 = 1700.0;

impl WildMap {
    /// Draw the country of `far`'s map. `height` is its natural ground, out
    /// to the horizon (without what the city graded).
    pub fn build(far: &FarLand, height: &(dyn Fn(Vec2) -> f32 + Sync), half: f32, palette: &crate::Palette) -> Self {
        let colours = LandColours::for_land(far.landscape(), palette);
        let near = level(&colours, far, height, half + NEAR_PAST, SIDE, half);
        let out = level(&colours, far, height, nd_sim::landscape::far::HORIZON, SIDE, half);
        Self { near, far: out, base: colours.base }
    }

    /// Bytes on the graphics card.
    pub fn bytes(&self) -> usize {
        [&self.near, &self.far].iter().map(|l| l.color.len() + l.shape.len()).sum()
    }
}

fn level(colours: &LandColours, far: &FarLand, height: &(dyn Fn(Vec2) -> f32 + Sync), half: f32, side: usize, land_half: f32) -> WildLevel {
    let texel = half * 2.0 / side as f32;
    let at = |i: isize, j: isize| Vec2::new(-half + (i as f32 + 0.5) * texel, -half + (j as f32 + 0.5) * texel);
    // The heights once each, with a margin for the slopes.
    let reach = (SLOPE_STEP / texel).round().max(1.0) as usize;
    let n = side + 2 * reach;
    let heights = by_rows(n, |i, j| height(at(i as isize - reach as isize, j as isize - reach as isize)));
    // The way to water changes slowly and is dear to find: every fourth texel.
    const SKIP: usize = 4;
    let m = side / SKIP + 2;
    let water = by_rows(m, |i, j| far.colour_distance(at((i * SKIP) as isize, (j * SKIP) as isize)));
    let step = reach as f32 * texel;
    let texels = by_rows(side, |i, j| {
        let (ci, cj) = (i + reach, j + reach);
        let h = heights[cj * n + ci];
        let slope = Vec2::new(heights[cj * n + ci + reach] - heights[cj * n + ci - reach], heights[(cj + reach) * n + ci] - heights[(cj - reach) * n + ci]) / (2.0 * step);
        let (fi, fj) = ((i % SKIP) as f32 / SKIP as f32, (j % SKIP) as f32 / SKIP as f32);
        let (wi, wj) = (i / SKIP, j / SKIP);
        let w = |a: usize, b: usize| water[b * m + a];
        let d = (w(wi, wj) * (1.0 - fi) + w(wi + 1, wj) * fi) * (1.0 - fj) + (w(wi, wj + 1) * (1.0 - fi) + w(wi + 1, wj + 1) * fi) * fj;
        let weight = smoothstep(16.0, 34.0, d);
        if weight <= 0.0 && d < -40.0 {
            return ([0u8; 4], [128, 128, 255, 0]);
        }
        let p = at(i as isize, j as isize);
        let finest = texel * 2.2;
        let relief = carve(colours.seed, p, slope, h - colours.base, finest);
        // Past the land no trees are drawn: the ground carries their green.
        let canopy = smoothstep(land_half - 40.0, land_half + 60.0, p.x.abs().max(p.y.abs()));
        let cover = SpotCover::at(far.landscape(), p, canopy);
        let wild = colours.wild(WildSpot { p, h, slope, relief, water: d, cover, finest });
        let rgb = wild.rgb;
        let open = 1.0 - 0.42 * smoothstep(0.0, 0.9, -relief.crest) * relief.cut;
        let bend = |g: f32| ((g * weight / GRAD_RANGE * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        let unit = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        ([srgb(rgb[0]), srgb(rgb[1]), srgb(rgb[2]), unit(weight)], [bend(relief.grad.x), bend(relief.grad.y), unit(open), unit(wild.rock * weight)])
    });
    let color = mips(texels.iter().map(|t| t.0).collect(), side);
    let shape = mips(texels.iter().map(|t| t.1).collect(), side);
    WildLevel { half, side, color, shape }
}

fn srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// Mip levels a picture `side` texels wide has here (down to 8 texels or an
/// odd side).
pub fn mip_count(side: usize) -> usize {
    let (mut s, mut n) = (side, 1);
    while s % 2 == 0 && s > 8 {
        s /= 2;
        n += 1;
    }
    n
}

/// The picture and its smaller copies, one after another.
fn mips(top: Vec<[u8; 4]>, side: usize) -> Vec<u8> {
    let mut out: Vec<u8> = top.iter().flatten().copied().collect();
    let (mut prev, mut s) = (top, side);
    for _ in 1..mip_count(side) {
        let half = s / 2;
        let from = &prev;
        let next = by_rows(half, |i, j| {
            let mut c = [0u8; 4];
            for (k, v) in c.iter_mut().enumerate() {
                let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|&(a, b)| from[(j * 2 + b) * s + i * 2 + a][k] as u32).sum();
                *v = ((sum + 2) / 4) as u8;
            }
            c
        });
        out.extend(next.iter().flatten());
        prev = next;
        s = half;
    }
    out
}

/// A ground vertex's makings from the map alone, for the ground meshes.
pub(crate) fn wild_vertex(colours: &LandColours, height: &dyn Fn(Vec2) -> f32, p: Vec2, water: f32, cover: Option<SpotCover>, cell: f32) -> (Wild, Relief) {
    colours.wild_at(height, p, SLOPE_STEP.max(cell * 0.5), water, cover, cell * 2.2)
}

impl GroundSpot {
    /// A spot that is nothing but level open ground (tests, simple grids).
    #[cfg(test)]
    pub(crate) fn plain(d: f32, wild: Wild) -> Self {
        Self { v: 0.5, d, hot: None, wild, rock: 0.0, talus: 0.0 }
    }
}
