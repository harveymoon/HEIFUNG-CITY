//! [climate] How each climate looks: ground, shore, water and ice, plants,
//! snow, steam and what falls from the sky. **One table** ([`look`]) holds
//! every number, so the climates are tuned in one place.
//!
//! The neon city keeps muted, middling ground tones: dark enough that the glow
//! carries the night, light enough that open country by day is never a flat
//! dark green carpet. The snow is a soft grey-blue that the sun brightens by
//! day, not a white sheet that drowns the lights.

use crate::buildings::parts::{mix, mul};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use glam::Vec2;
use nd_sim::Climate;

/// What grows on open ground and in streets and parks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flora {
    /// Scrub, rocks, dead trees; round street trees (the original).
    #[default]
    Dry,
    /// Leafy round trees, green bushes, grass.
    Leafy,
    /// Palms among lush round trees and dense bushes.
    Palms,
    /// Conifers, rocks, a few bare trees.
    Conifers,
    /// Moss tufts, lava rocks, the odd stunted birch.
    Moss,
}

impl Flora {
    /// [r34-trees] The climate whose plants these are (the wild tree field,
    /// `nd_sim::vegetation::WildField`, is keyed by climate).
    pub fn climate(self) -> Climate {
        match self {
            Flora::Dry => Climate::Desert,
            Flora::Leafy => Climate::Temperate,
            Flora::Palms => Climate::Tropical,
            Flora::Conifers => Climate::Arctic,
            Flora::Moss => Climate::Volcanic,
        }
    }

    /// Open-ground scatter density over the Desert's (part of the table).
    pub fn growth(self) -> f32 {
        match self {
            Flora::Dry => 1.0,
            Flora::Leafy => 1.5,
            Flora::Palms => 1.8,
            Flora::Conifers => 1.1,
            Flora::Moss => 0.8,
        }
    }
}

impl WildLook {
    /// The country's usual ground, as open lots, verges and banks wear it.
    pub fn typical(&self) -> [f32; 3] {
        mix(mix(self.green, self.dry, 0.05 + 0.5 * self.dryness), self.earth, 0.15)
    }
}

/// One climate's row of the table.
#[derive(Clone, Copy, Debug)]
pub struct ClimateLook {
    /// The strip along the water (sand, shingle, black sand, ice).
    pub shore: Option<[f32; 3]>,
    /// The tint at a hot spot's heart.
    pub hot_ground: [f32; 3],
    /// Leaves and dry leaves; `None` keeps the palette's.
    pub foliage: Option<([f32; 3], [f32; 3])>,
    /// Bare earth (scrapes, sites, yards); `None` keeps the palette's.
    pub dirt: Option<[f32; 3]>,
    /// Water: (shallow, deep), linear; `None` keeps the palette's.
    pub water: Option<([f32; 3], [f32; 3])>,
    /// Lakes and the sea's edge are frozen (a look only: still water to the sim).
    pub ice: Option<[f32; 3]>,
    /// How far out from the shore the sea ice reaches, metres.
    pub sea_ice: f32,
    pub flora: Flora,
    /// 0..1: snow on roofs, rocks and anything facing up.
    pub snow: f32,
    /// Steam plume size over the base (hot spots).
    pub steam: f32,
    /// [r43-land] What open country is made of.
    pub wild: WildLook,
}

/// [r43-land] The makings of a climate's open country (linear colors), laid
/// by `terrain::wild_ground` by slope, by the water's way down it and by how
/// dry the place is.
#[derive(Clone, Copy, Debug)]
pub struct WildLook {
    /// Ground where water stays, and where it does not (an arctic map's: old
    /// snow and wind-packed snow).
    pub green: [f32; 3],
    pub dry: [f32; 3],
    /// Bare earth on worn and steep ground.
    pub earth: [f32; 3],
    /// What gathers in the beds of gullies (brush; in the Arctic, drift snow),
    /// and the dark scrub in patches on the lower slopes.
    pub bed: [f32; 3],
    pub scrub: [f32; 3],
    /// Rock faces and the broken stone below them (an arid map's faces are
    /// banded instead, `LandColours::cliff_rgb`).
    pub rock: [f32; 3],
    /// How dry the country is, 0..1.
    pub dryness: f32,
    /// How much of the lower slopes the scrub takes, 0..1.
    pub scrubby: f32,
    /// How soon a slope shows its rock: the slope (rise over run) at which
    /// half of a crest is bare.
    pub bare_from: f32,
}

/// The table.
pub fn look(c: Climate) -> ClimateLook {
    match c {
        Climate::Desert => ClimateLook {
            shore: None,
            hot_ground: [0.62, 0.55, 0.22],
            foliage: None,
            dirt: None,
            water: None,
            ice: None,
            sea_ice: 0.0,
            flora: Flora::Dry,
            snow: 0.0,
            steam: 1.0,
            wild: WildLook { green: [0.125, 0.112, 0.060], dry: [0.205, 0.155, 0.098], earth: [0.200, 0.128, 0.078], bed: [0.074, 0.070, 0.038], scrub: [0.082, 0.078, 0.044], rock: [0.200, 0.150, 0.108], dryness: 0.62, scrubby: 0.30, bare_from: 0.42 },
        },
        Climate::Temperate => ClimateLook {
            shore: Some([0.20, 0.19, 0.15]),
            hot_ground: [0.55, 0.50, 0.24],
            foliage: Some(([0.08, 0.19, 0.06], [0.17, 0.19, 0.08])),
            dirt: Some([0.13, 0.15, 0.085]),
            water: Some(([0.06, 0.16, 0.17], [0.012, 0.05, 0.075])),
            ice: None,
            sea_ice: 0.0,
            flora: Flora::Leafy,
            snow: 0.0,
            steam: 1.0,
            wild: WildLook { green: [0.050, 0.074, 0.028], dry: [0.142, 0.124, 0.064], earth: [0.122, 0.090, 0.058], bed: [0.026, 0.038, 0.016], scrub: [0.030, 0.043, 0.018], rock: [0.160, 0.152, 0.138], dryness: 0.40, scrubby: 0.50, bare_from: 0.62 },
        },
        Climate::Tropical => ClimateLook {
            shore: Some([0.62, 0.58, 0.44]),
            hot_ground: [0.58, 0.52, 0.20],
            foliage: Some(([0.06, 0.30, 0.06], [0.14, 0.28, 0.06])),
            dirt: Some([0.12, 0.15, 0.07]),
            water: Some(([0.05, 0.42, 0.40], [0.006, 0.07, 0.12])),
            ice: None,
            sea_ice: 0.0,
            flora: Flora::Palms,
            snow: 0.0,
            steam: 0.8,
            wild: WildLook { green: [0.050, 0.068, 0.026], dry: [0.134, 0.116, 0.060], earth: [0.150, 0.100, 0.062], bed: [0.021, 0.034, 0.013], scrub: [0.026, 0.040, 0.016], rock: [0.172, 0.158, 0.136], dryness: 0.44, scrubby: 0.72, bare_from: 0.66 },
        },
        Climate::Arctic => ClimateLook {
            shore: Some([0.22, 0.24, 0.27]),
            hot_ground: [0.20, 0.17, 0.12],
            foliage: Some(([0.035, 0.08, 0.05], [0.10, 0.11, 0.08])),
            dirt: None,
            water: Some(([0.05, 0.11, 0.15], [0.008, 0.03, 0.06])),
            ice: Some([0.40, 0.50, 0.58]),
            sea_ice: 70.0,
            flora: Flora::Conifers,
            snow: 0.85,
            steam: 1.6,
            wild: WildLook { green: [0.35, 0.38, 0.43], dry: [0.27, 0.29, 0.32], earth: [0.115, 0.108, 0.102], bed: [0.40, 0.43, 0.48], scrub: [0.070, 0.074, 0.060], rock: [0.098, 0.098, 0.104], dryness: 0.40, scrubby: 0.34, bare_from: 0.36 },
        },
        Climate::Volcanic => ClimateLook {
            shore: Some([0.012, 0.012, 0.014]),
            hot_ground: [0.50, 0.40, 0.12],
            foliage: Some(([0.05, 0.09, 0.035], [0.075, 0.08, 0.055])),
            dirt: Some([0.075, 0.07, 0.068]),
            water: Some(([0.04, 0.16, 0.19], [0.008, 0.04, 0.07])),
            ice: None,
            sea_ice: 0.0,
            flora: Flora::Moss,
            snow: 0.0,
            steam: 2.4,
            // (Woolly fringe moss, gray-green to pale straw, over dark lava.)
            wild: WildLook { green: [0.080, 0.090, 0.045], dry: [0.126, 0.114, 0.082], earth: [0.098, 0.080, 0.066], bed: [0.050, 0.064, 0.026], scrub: [0.054, 0.066, 0.030], rock: [0.070, 0.066, 0.066], dryness: 0.46, scrubby: 0.40, bare_from: 0.42 },
        },
    }
}

/// The palette with the climate's ground, plants and water put in.
/// [r43-land] The ground is the open country's own mix (`WildLook::typical`),
/// so banks, verges and empty lots match the land beside them.
pub fn palette_for(base: &Palette, c: Climate) -> Palette {
    let l = look(c);
    let mut p = base.clone();
    let g = l.wild.typical();
    p.ground = mul(g, 0.9);
    p.ground_variation = mul(g, 0.2);
    p.hills = mix(g, l.wild.rock, 0.4);
    p.lot_vacant = mix(g, base.lot_vacant, 0.35);
    if let Some((f, d)) = l.foliage {
        p.foliage = f;
        p.foliage_dry = d;
    }
    if let Some(d) = l.dirt {
        p.dirt = d;
    }
    p.flora = l.flora;
    p.snow = l.snow;
    p
}

/// The colour of snow lying on a surface.
pub const SNOW: [f32; 3] = [0.62, 0.66, 0.72];

/// Lay snow on everything in `geo` that faces up (roofs, rock tops,
/// canopies, ledges), by `amount`: vertex colours are pulled towards
/// [`SNOW`]. Lamps, signs, windows and roads are left alone.
pub fn snow_cover(geo: &mut Geometry, amount: f32) {
    if amount <= 0.0 {
        return;
    }
    for (s, m) in geo.meshes_mut() {
        if matches!(s, Surface::Glow | Surface::Glass | Surface::Asphalt | Surface::Paving) {
            continue;
        }
        snow_mesh(m, amount);
    }
}

fn snow_mesh(m: &mut MeshData, amount: f32) {
    for (n, c) in m.normals.iter().zip(m.colors.iter_mut()) {
        let up = ((n[1] - 0.3) / 0.45).clamp(0.0, 1.0) * amount;
        if up > 0.0 {
            let rgb = mix([c[0], c[1], c[2]], SNOW, up);
            c[0] = rgb[0];
            c[1] = rgb[1];
            c[2] = rgb[2];
        }
    }
}

/// Can a steam vent stand at `p`: off every road and track and not under a
/// building? (Hot spots predate the city; their vents keep to open ground.)
pub fn vent_clear(world: &nd_sim::World, p: Vec2) -> bool {
    let roads = &world.roads;
    if let Some((sid, _, q)) = roads.nearest_where(p, |_| true) {
        if q.distance(p) < roads.segment(sid).half_width() + 4.0 {
            return false;
        }
    }
    !world.lots.values().any(|l| l.building.is_some() && nd_sim::geom::point_in_polygon(p, &l.polygon))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_climate_wears_its_own_ground() {
        let base = Palette::default();
        let d = palette_for(&base, Climate::Desert);
        assert!(d.ground[0] > d.ground[2] * 1.4, "the desert's ground is tan");
        let t = palette_for(&base, Climate::Tropical);
        assert!(t.ground[1] > t.ground[2] * 1.5 && t.ground[1] < 0.12, "a muted green, not a dark carpet");
        assert!(t.ground.iter().sum::<f32>() > 0.14, "nor near black");
        assert_eq!(d.foliage, base.foliage);
        assert_eq!(d.flora, Flora::Dry);
        assert_eq!(d.snow, 0.0);
        let a = palette_for(&base, Climate::Arctic);
        assert!(a.ground[0] > base.ground[0] * 3.0, "snow is pale");
        assert_eq!(a.flora, Flora::Conifers);
    }

    #[test]
    fn snow_lies_on_roofs_only() {
        let mut g = Geometry::default();
        g.part(Surface::Concrete).boxed(glam::Vec3::new(0.0, 5.0, 0.0), glam::Vec3::splat(4.0), 0.0, [0.3, 0.3, 0.3, 1.0]);
        snow_cover(&mut g, 1.0);
        let m = g.part(Surface::Concrete);
        for (n, c) in m.normals.iter().zip(&m.colors) {
            if n[1] > 0.9 {
                assert!(c[0] > 0.5, "roof snowed on");
            } else {
                assert!((c[0] - 0.3).abs() < 1e-6, "walls stay");
            }
        }
    }
}
