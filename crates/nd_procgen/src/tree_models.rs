//! [r46-trees] Plants as instances of a few models.
//!
//! Every plant the city shows (the open land's, a park's, a garden's, a
//! street's, a hedge, the ball in a tub) is one of a few models
//! ([`ModelKey`]) standing somewhere, turned, scaled and tinted
//! ([`Instance`]). Whoever plants one calls [`crate::trees`]: in a drawing
//! shown live ([`Geometry::live_trees`]) it is kept as an instance
//! ([`Geometry::trees`]), in any other (a preview, a thumbnail, the building
//! viewer) its mesh is built in place. The renderer draws a model's mesh near
//! the camera and its pictures ([`crate::tree_pictures`]), taken of the same
//! mesh, beyond.
//!
//! A model is drawn at one size and shape ([`Class`]); a plant takes the
//! nearest of its species' and is stretched to its own measures.

use crate::color::mul;
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use crate::trees::{self, Species};
use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// A size and shape a species' models are drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Class {
    /// How tall, meters.
    pub h: f32,
    /// Its crown's radius over its height (a palm: how long its fronds are; a
    /// hedge: half its thickness).
    pub crown: f32,
    /// Pruned ([`trees::pruned`]): its crown's lowest point over its height
    /// (0: it grows as it likes), and how far its crown stands off its trunk,
    /// to +x, over the crown's radius.
    pub base: f32,
    pub shift: f32,
    /// How many builds of it there are (their lobes, limbs and lean differ).
    pub builds: u8,
}

const fn grown(h: f32, crown: f32, builds: u8) -> Class {
    Class { h, crown, base: 0.0, shift: 0.0, builds }
}

/// A street tree's crown starts over the traffic and stands out over the road
/// (`trees::street_crown`); a builder's crown lift keeps one off a roof.
const fn cut(h: f32, crown: f32, base: f32, shift: f32, builds: u8) -> Class {
    Class { h, crown, base, shift, builds }
}

/// How long a piece of a hedge of that class is, meters.
fn piece(class: &Class) -> f32 {
    (2.2 * class.h).min(2.4)
}

/// What a palm's builds lean by, a share of its height, to +x. A street palm
/// is the one that leans the most, out over the road.
const PALM_LEAN: [f32; 3] = [0.045, 0.085, 0.13];

/// The models a species is drawn from.
pub fn classes(sp: Species) -> &'static [Class] {
    use Species::*;
    // (Two of a grown tree's: the woods' crowns are 0.24 to 0.47 of the height
    // in radius. Two of a young one's: a garden's, its leaves as large as a
    // grown one's. One over a street, one over a roof.)
    const LOBED: [Class; 6] = [grown(18.0, 0.29, 3), grown(18.0, 0.38, 3), grown(6.0, 0.22, 2), grown(6.0, 0.36, 2), cut(11.0, 0.21, 0.55, 0.46, 3), cut(16.0, 0.3, 0.65, 0.0, 1)];
    match sp {
        Broadleaf | Oak | Plane | Fig | Banyan => &LOBED,
        Birch => &const { [grown(16.0, 0.2, 3), cut(9.0, 0.17, 0.6, 0.2, 3), cut(16.0, 0.2, 0.72, 0.0, 1)] },
        Pine => &const { [grown(22.0, 0.235, 3)] },
        Acacia => &const { [grown(8.0, 0.4, 2), grown(8.0, 0.6, 2), grown(8.0, 0.85, 2)] },
        Conifer => &const { [grown(22.0, 0.165, 3), grown(22.0, 0.215, 3), grown(5.0, 0.2, 2)] },
        Palm => &const { [grown(16.0, 0.24, 3), grown(5.5, 0.4, 2), grown(2.6, 0.615, 1)] },
        Yucca => &const { [grown(8.0, 0.25, 2), grown(8.0, 0.4, 2)] },
        Dead => &const { [grown(11.0, 0.0, 3)] },
        Cactus => &const { [grown(7.0, 0.03, 2), grown(7.0, 0.06, 2)] },
        Bush => &const { [grown(1.5, 0.35, 2), grown(1.5, 0.55, 3), grown(1.5, 0.8, 3), grown(0.8, 1.2, 2)] },
        Ball => &const { [grown(4.5, 0.28, 1), grown(4.5, 0.4, 1), grown(4.5, 0.55, 1)] },
        Clipped => &const { [grown(0.55, 0.7, 1)] },
        // (The last a trough's planting.)
        Hedge => &const { [grown(1.1, 0.35, 2), grown(2.2, 0.25, 2), grown(0.45, 1.0, 1)] },
    }
}

/// One of the tree models: a species in one of its [`classes`] (`shape`), one
/// of the class's builds, burnt or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModelKey {
    pub species: Species,
    pub variant: u8,
    pub shape: u8,
    pub burnt: bool,
}

impl ModelKey {
    pub fn class(self) -> &'static Class {
        let all = classes(self.species);
        &all[self.shape as usize % all.len()]
    }
}

/// A plant as an instance of a model: which, its foot, its turn about the
/// vertical (radians, from +x toward -z), its scale (along, up, across) and
/// the leaf color it is tinted to (the model's leaves are white).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub key: ModelKey,
    pub at: Vec3,
    pub turn: f32,
    pub scale: Vec3,
    pub leaf: [f32; 3],
}

/// The class nearest to what is asked, of those `may` allows: how far off its
/// height and its crown are, as shares.
fn nearest(sp: Species, h: f32, crown: f32, may: impl Fn(&Class) -> bool) -> Option<usize> {
    let off = |c: &Class| (h / c.h).max(1e-3).ln().abs() * 0.35 + if c.crown > 0.0 { ((crown.max(0.01)) / c.crown).ln().abs() } else { 0.0 };
    classes(sp).iter().enumerate().filter(|(_, c)| may(c)).min_by(|a, b| off(a.1).total_cmp(&off(b.1))).map(|(i, _)| i)
}

/// The turn that takes +x to `d` (world x, z).
fn turn_to(d: Vec2) -> f32 {
    (-d.y).atan2(d.x)
}

impl Instance {
    fn new(species: Species, shape: usize, foot: Vec3, scale: Vec3, burnt: bool, leaf: [f32; 3]) -> Self {
        // Its build and its turn are its place's.
        let p = Vec2::new(foot.x, foot.z);
        let builds = classes(species)[shape].builds;
        let variant = ((crate::hash::hash01_sin(p * 1.37 + Vec2::splat(0.31)) * builds as f32) as u8).min(builds - 1);
        let turn = crate::hash::hash01_sin(p * 0.73 + Vec2::new(5.1, 2.3)) * TAU;
        Self { key: ModelKey { species, variant, shape: shape as u8, burnt }, at: foot, turn, scale, leaf }
    }

    /// A plant that grows as it likes ([`trees::tree`]): `h` tall, its crown's
    /// radius `canopy` (0: a palm's own).
    pub fn grown(species: Species, foot: Vec3, h: f32, canopy: f32, burnt: bool, leaf: [f32; 3]) -> Self {
        let h = h.max(0.05);
        let crown = trees::crown_asked(species, h, canopy) / h;
        let shape = nearest(species, h, crown, |c| c.base == 0.0).unwrap_or(0);
        let class = classes(species)[shape];
        let up = h / class.h;
        let across = if class.crown > 0.0 { crown * h / (class.crown * class.h) } else { up };
        Self::new(species, shape, foot, Vec3::new(across, up, across), burnt, leaf)
    }

    /// A pruned tree ([`trees::pruned`]): its crown's lowest point at least
    /// `base` over its foot, its middle `shift` off its trunk. One too short
    /// for its headroom is grown until its crown clears it.
    pub fn pruned(species: Species, foot: Vec3, h: f32, canopy: f32, shift: Vec2, base: f32, leaf: [f32; 3]) -> Self {
        let off = shift.length() > 0.05;
        let of_kind = |c: &Class| c.base > 0.0 && (c.shift > 0.0) == off;
        let crown = trees::crown_asked(species, h, canopy) / h;
        let Some(shape) = nearest(species, h, crown, |c| of_kind(c) && c.base * h >= base)
            .or_else(|| (0..classes(species).len()).filter(|i| of_kind(&classes(species)[*i])).max_by(|a, b| classes(species)[*a].base.total_cmp(&classes(species)[*b].base)))
        else {
            return Self::grown(species, foot, h, canopy, false, leaf);
        };
        let class = classes(species)[shape];
        let up = h.max(base / class.base) / class.h;
        let across = crown * h / (class.crown * class.h);
        let mut me = Self::new(species, shape, foot, Vec3::new(across, up, across), false, leaf);
        if off {
            me.turn = turn_to(shift);
        }
        me
    }

    /// A palm leaning to `d` (out over a street): of its builds the one that
    /// leans the most.
    pub fn leaning_palm(foot: Vec3, h: f32, d: Vec2, leaf: [f32; 3]) -> Self {
        let mut me = Self::grown(Species::Palm, foot, h, 0.0, false, leaf);
        me.key.variant = me.key.class().builds - 1;
        me.turn = turn_to(d);
        me
    }

    /// The pieces of a hedge from `a` to `b` on the ground at `y`, `h` tall and
    /// `w` thick, each a little taller or thicker than the next.
    pub fn hedge(a: Vec2, b: Vec2, y: f32, h: f32, w: f32, leaf: [f32; 3]) -> impl Iterator<Item = Self> {
        let shape = nearest(Species::Hedge, h, 0.5 * w / h, |_| true).unwrap_or(0);
        let class = classes(Species::Hedge)[shape];
        let len = a.distance(b);
        let n = (len / piece(&class)).round().max(1.0);
        let d = (b - a) / len.max(0.01);
        (0..n as usize).map(move |k| {
            let p = a + d * (len * (k as f32 + 0.5) / n);
            let mut me = Self::new(Species::Hedge, shape, Vec3::new(p.x, y, p.y), Vec3::ONE, false, leaf);
            let own = |salt: f32| crate::hash::hash01_sin(p * 0.91 + Vec2::splat(salt)) - 0.5;
            me.scale = Vec3::new(len / (n * piece(&class)), h / class.h * (1.0 + 0.08 * own(1.7)), 0.5 * w / (class.crown * class.h) * (1.0 + 0.1 * own(4.3)));
            me.turn = turn_to(if own(9.1) < 0.0 { d } else { -d });
            me
        })
    }

    /// It and all its numbers into the hash `h`.
    pub fn hashed(&self, h: u64) -> u64 {
        let key = self.key.species as u64 | (self.key.variant as u64) << 8 | (self.key.shape as u64) << 16 | (self.key.burnt as u64) << 24;
        let numbers = self.at.to_array().into_iter().chain([self.turn]).chain(self.scale.to_array()).chain(self.leaf);
        numbers.fold(crate::hash::hash2(h, key), |h, v| crate::hash::hash2(h, v.to_bits() as u64))
    }

    /// How tall it stands, meters.
    pub fn height(&self) -> f32 {
        self.key.class().h * self.scale.y
    }

    /// The same plant in a drawing turned by `yaw` (its +x along (cos, sin) in
    /// world x, z) and moved to `at` (`Geometry::append_transformed`).
    pub fn moved(&self, at: Vec3, yaw: f32) -> Self {
        let p = Vec2::from_angle(yaw).rotate(Vec2::new(self.at.x, self.at.z));
        Self { at: at + Vec3::new(p.x, self.at.y, p.y), turn: self.turn - yaw, ..*self }
    }

    /// Discs over the ground its crown covers: their middles and radii.
    pub fn cover(&self) -> impl Iterator<Item = (Vec2, f32)> {
        let class = self.key.class();
        let foot = Vec2::new(self.at.x, self.at.z);
        let out = Vec2::new(self.turn.cos(), -self.turn.sin());
        let r = class.crown * class.h * self.scale.z;
        let (n, first, step) = match self.key.species {
            Species::Hedge => {
                let len = piece(class) * self.scale.x;
                let n = (len / (2.0 * r).max(0.3)).ceil().max(1.0);
                (n as usize, 0.5 * len * (1.0 / n - 1.0), len / n)
            }
            Species::Palm => (1, PALM_LEAN[self.key.variant as usize % 3] * class.h * self.scale.x, 0.0),
            _ => (1, class.shift * r, 0.0),
        };
        (0..n).map(move |k| (foot + out * (first + step * k as f32), r))
    }

    /// Its rough body into `m`: a post and a drum (a hedge: a box). Not to be
    /// seen: for what asks where something stands ([`Geometry::plants`]).
    pub fn rough(&self, m: &mut MeshData) {
        let (sp, top, base) = (self.key.species, self.at.y + self.height(), self.at.y + self.crown_base());
        let col = [self.leaf[0], self.leaf[1], self.leaf[2], 1.0];
        if sp == Species::Hedge {
            let class = self.key.class();
            let size = Vec3::new(piece(class), class.h, 2.0 * class.crown * class.h) * self.scale;
            m.boxed(self.at + Vec3::Y * 0.5 * size.y, size, -self.turn, col);
            return;
        }
        if base > self.at.y {
            let r = trees::trunk_radius(self.height());
            m.boxed(Vec3::new(self.at.x, 0.5 * (self.at.y + base), self.at.z), Vec3::new(2.0 * r, base - self.at.y, 2.0 * r), 0.0, col);
        }
        if top - base > 0.05 {
            let tip = if sp == Species::Conifer { 0.15 } else { 1.0 };
            self.cover().for_each(|(c, r)| m.cylinder_capped(c, r, r * tip, base, top, 8, true, true, col));
        }
    }

    /// The lowest point of its crown over its foot.
    pub fn crown_base(&self) -> f32 {
        let (class, sp) = (self.key.class(), self.key.species);
        let own = if class.base > 0.0 {
            class.base * class.h
        } else if sp.is_lobed() {
            trees::crown_base(sp, class.h, class.crown * class.h)
        } else {
            match sp {
                Species::Conifer => trees::whorl_gap(class.h).0,
                Species::Palm => class.h * (1.0 - 0.5 * class.crown),
                Species::Yucca => 0.5 * class.h,
                Species::Dead => class.h,
                Species::Ball => trees::ball_base(class.h, class.crown * class.h),
                _ => 0.0,
            }
        };
        own * self.scale.y
    }
}

const BIRCH_BARK: [f32; 3] = [0.58, 0.56, 0.52];

/// The bark a species' models wear.
pub(crate) fn bark_of(pal: &Palette, sp: Species, burnt: bool) -> [f32; 3] {
    if burnt {
        return [0.07, 0.06, 0.055];
    }
    match sp {
        Species::Birch => BIRCH_BARK,
        Species::Palm => mul(pal.bark, 1.4),
        Species::Dead => mul(pal.bark, 0.8),
        _ => pal.bark,
    }
}

/// Draw a model at the origin: white leaves (each instance is tinted to its
/// own), the species' bark, a solid body (a cactus's) in the species' own
/// color (it is not tinted), the palette's snow.
pub fn draw_model(pal: &Palette, key: ModelKey) -> Geometry {
    let (sp, class) = (key.species, key.class());
    let (h, canopy) = (class.h, class.crown * class.h);
    // (Every build has a place of its own: its shape is hashed from there.)
    let w = Vec2::new(5000.0 + key.variant as f32 * 37.37 + key.shape as f32 * 11.13, 3000.0 + sp as u8 as f32 * 13.71);
    let bark = bark_of(pal, sp, key.burnt);
    let white = [1.0; 3];
    let mut g = Geometry::default();
    match sp {
        _ if class.base > 0.0 => trees::pruned_tinted(&mut g, w, 0.0, sp, h, canopy, Vec2::X * class.shift * canopy, class.base * h, bark, white),
        Species::Palm => trees::leaning_palm(&mut g, w, h, class.crown, Vec2::X * PALM_LEAN[key.variant as usize % 3] * h, bark, white),
        Species::Hedge => {
            let end = Vec2::X * (0.5 * piece(class));
            trees::hedge(&mut g, w - end, w + end, 0.0, h, 2.0 * canopy, white);
        }
        Species::Clipped => trees::shrub(&mut g, w, 0.0, canopy, canopy, white),
        _ => trees::tree_tinted(&mut g, w, 0.0, sp, h, canopy, bark, white),
    }
    let body = trees::leaf_tint(sp, crate::terrain::forest::leaf_of(pal, sp, 0.5));
    for (s, m) in g.meshes_mut() {
        for p in m.positions.iter_mut() {
            p[0] -= w.x;
            p[2] -= w.y;
        }
        for a in m.aux.iter_mut() {
            a[0] -= w.x;
            a[1] -= w.y;
        }
        if s == Surface::Foliage {
            for c in m.colors.iter_mut() {
                for k in 0..3 {
                    c[k] *= body[k];
                }
            }
        }
    }
    crate::climate::snow_cover(&mut g, pal.snow);
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Species; 17] = [
        Species::Broadleaf,
        Species::Oak,
        Species::Plane,
        Species::Birch,
        Species::Fig,
        Species::Banyan,
        Species::Conifer,
        Species::Pine,
        Species::Palm,
        Species::Acacia,
        Species::Yucca,
        Species::Dead,
        Species::Cactus,
        Species::Bush,
        Species::Ball,
        Species::Clipped,
        Species::Hedge,
    ];

    /// The box of a drawn geometry, x-z about `foot`: how far it reaches from
    /// the foot, its lowest leaf and its top.
    fn measures(mut g: Geometry, foot: Vec3) -> (f32, f32, f32) {
        let mut out = (0.0f32, f32::MAX, 0.0f32);
        for (s, m) in g.meshes_mut() {
            for p in &m.positions {
                let p = Vec3::from(*p) - foot;
                out.0 = out.0.max(Vec2::new(p.x, p.z).length());
                out.2 = out.2.max(p.y);
                if s == Surface::Leaves {
                    out.1 = out.1.min(p.y);
                }
            }
        }
        out
    }

    /// An instance's model set where it stands.
    fn stood(pal: &Palette, i: &Instance) -> Geometry {
        let mut g = draw_model(pal, i.key);
        for (_, m) in g.meshes_mut() {
            for p in m.positions.iter_mut() {
                let q = Vec3::from(*p) * i.scale;
                let (s, c) = i.turn.sin_cos();
                *p = (i.at + Vec3::new(q.x * c + q.z * s, q.y, q.z * c - q.x * s)).to_array();
            }
        }
        g
    }

    /// A plant kept as an instance stands as the drawing that builds its mesh
    /// would have it: as tall, as wide, its crown as high off the ground, at
    /// every size the city plants it.
    #[test]
    fn an_instance_is_the_plant_that_was_asked_for() {
        let pal = Palette::default();
        let foot = Vec3::new(41.3, 2.0, -17.9);
        let leaf = [0.2, 0.45, 0.15];
        let mut wrong = String::new();
        for (sp, sizes) in [
            (Species::Broadleaf, &[(18.0f32, 5.0f32), (9.0, 2.6), (7.0, 1.3), (4.5, 1.2), (2.8, 0.6)][..]),
            (Species::Oak, &[(14.0, 5.0), (8.0, 2.2)]),
            (Species::Birch, &[(12.0, 2.2), (7.5, 1.6)]),
            (Species::Pine, &[(20.0, 4.5)]),
            (Species::Conifer, &[(24.0, 4.5), (9.0, 1.7), (3.0, 0.6), (4.5, 1.1)]),
            (Species::Palm, &[(12.0, 0.0), (9.0, 2.6), (6.0, 3.2), (2.6, 2.0), (5.0, 1.5)]),
            (Species::Acacia, &[(6.0, 3.2)]),
            (Species::Bush, &[(1.4, 0.8), (0.5, 0.45), (0.9, 0.6), (0.6, 0.7)]),
            (Species::Ball, &[(4.4, 1.2), (2.1, 0.55)]),
        ] {
            for &(h, canopy) in sizes {
                let i = Instance::grown(sp, foot, h, canopy, false, leaf);
                let mut g = Geometry::default();
                trees::tree(&mut g, Vec2::new(foot.x, foot.z), foot.y, sp, h, canopy, pal.bark, leaf);
                let (a, b) = (measures(stood(&pal, &i), foot), measures(g, foot));
                assert!((i.height() - h).abs() < 1e-3, "{sp:?} {h}: {}", i.height());
                if (a.2 - b.2).abs() > 0.12 * h + 0.15 || (a.0 / b.0 - 1.0).abs() > 0.3 || (a.1 - b.1).abs() > 0.16 * h + 0.1 {
                    wrong += &format!("{sp:?} {h} x {canopy} (class {:?}): {:.2} m tall, asked for {:.2}; reaches {:.2} m, asked for {:.2}; leaves from {:.2} m, asked for {:.2}\n", i.key.class(), a.2, b.2, a.0, b.0, a.1, b.1);
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
    }

    /// A street's tree and one a builder lifted over a roof keep the headroom
    /// they were asked for, and stand off the houses.
    #[test]
    fn a_pruned_instance_keeps_its_clearances() {
        let pal = Palette::default();
        let foot = Vec3::new(3.3, 0.0, 7.1);
        for sp in [Species::Broadleaf, Species::Oak, Species::Plane, Species::Fig, Species::Birch] {
            for (h, canopy) in [(9.0f32, 2.0f32), (10.5, 2.3), (12.0, 2.5)] {
                // (Birches stand a fifth lower: `trees::street_tree`.)
                let (h, canopy) = if sp == Species::Birch { (h * 0.8, canopy * 0.7) } else { (h, canopy) };
                let (rr, shift, base) = trees::street_crown(canopy, 1.1, 2.4);
                let i = Instance::pruned(sp, foot, h, rr, Vec2::new(0.0, -shift), base, [0.2, 0.5, 0.2]);
                let mut g = stood(&pal, &i);
                let (_, low, _) = measures(g.clone(), foot);
                assert!(low >= base - 0.1, "{sp:?} {h}: crown from {low:.2}, headroom {base}");
                assert!(i.height() < h * 1.25, "{sp:?} {h}: grown to {}", i.height());
                // (The houses stand to +z, 2.4 m off; the crown is asked 1 m
                // short of them, its leaves a little past its lobes.)
                let to_house = g.meshes_mut().filter(|(s, _)| *s == Surface::Leaves).flat_map(|(_, m)| m.positions.iter().map(|p| p[2] - foot.z).collect::<Vec<_>>()).fold(0.0, f32::max);
                assert!(to_house < 2.4 - 0.35, "{sp:?} {h}: {to_house:.2} m toward the house");
                for (lift, h) in [(6.0f32, 14.0f32), (9.0, 16.0), (4.0, 13.0)] {
                    let i = Instance::pruned(sp, foot, h, 4.0, Vec2::ZERO, lift, [0.2, 0.5, 0.2]);
                    let (_, low, _) = measures(stood(&pal, &i), foot);
                    assert!(low >= lift - 0.15 && i.height() < 1.1 * h, "{sp:?} {h}: lifted to {low:.2}, asked {lift}");
                }
            }
        }
    }

    /// A hedge's pieces run from its one end to the other, as tall and thick
    /// as asked, end to end.
    #[test]
    fn a_hedge_is_its_pieces_end_to_end() {
        let pal = Palette::default();
        let (a, b) = (Vec2::new(3.0, 4.0), Vec2::new(12.0, 16.0));
        for (h, w) in [(1.1f32, 0.7f32), (1.8, 0.9), (2.6, 1.1), (0.8, 0.6)] {
            let pieces: Vec<Instance> = Instance::hedge(a, b, 1.5, h, w, [0.2, 0.5, 0.2]).collect();
            assert_eq!(pieces.len(), 6);
            let d = (b - a) / a.distance(b);
            let (mut lo, mut hi, mut out, mut top) = (f32::MAX, f32::MIN, 0.0f32, 0.0f32);
            for p in &pieces {
                for (_, m) in stood(&pal, p).meshes_mut() {
                    for q in &m.positions {
                        let q3 = Vec2::new(q[0], q[2]) - a;
                        lo = lo.min(q3.dot(d));
                        hi = hi.max(q3.dot(d));
                        out = out.max(q3.perp_dot(d).abs());
                        top = top.max(q[1] - 1.5);
                    }
                }
                assert!(p.cover().all(|(c, r)| (c - a).perp_dot(d).abs() < 0.05 && (r - 0.5 * w).abs() < 0.08 * w), "{h} x {w}");
            }
            let len = a.distance(b);
            assert!(lo > -0.45 && lo < 0.1 && hi > len - 0.1 && hi < len + 0.45, "{h} x {w}: from {lo:.2} to {hi:.2} of {len}");
            assert!(out > 0.4 * w && out < 0.5 * w + 0.4, "{h} x {w}: {out:.2} m to the side");
            assert!(top > 0.9 * h && top < h + 0.45, "{h} x {w}: {top:.2} m tall");
        }
    }

    /// The leaves of a model are white, for the plant's tint, but for those
    /// with a color of their own, which say so: the tint made the dry fronds
    /// under a palm's and a yucca's crowns dark green.
    #[test]
    fn a_colored_leaf_keeps_its_color() {
        let pal = Palette::default();
        for sp in ALL {
            for shape in 0..classes(sp).len() as u8 {
                let mut g = draw_model(&pal, ModelKey { species: sp, variant: 0, shape, burnt: false });
                g.flatten_detail();
                let m = g.get(Surface::Leaves);
                let own = |i: usize| trees::LeafCell::own_color(m.uvs[i]);
                for (i, c) in m.colors.iter().enumerate() {
                    let (lo, hi) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
                    assert_eq!(hi - lo > 0.05 * hi, own(i), "{sp:?} {shape}: a leaf of {c:?}");
                }
                assert_eq!((0..m.uvs.len()).any(own), matches!(sp, Species::Palm | Species::Yucca), "{sp:?} {shape}");
            }
        }
    }

    /// A palm's head, over the end of its trunk, is of its bark and a green of
    /// its own, never of the model's white leaves: it was a pale gray knob in
    /// the middle of every crown.
    #[test]
    fn a_palms_head_is_darker_and_greener_than_its_trunk() {
        let pal = Palette::default();
        for (shape, class) in classes(Species::Palm).iter().enumerate() {
            let g = draw_model(&pal, ModelKey { species: Species::Palm, variant: 0, shape: shape as u8, burnt: false });
            let m = g.get(Surface::Bark);
            let mean = |of: &dyn Fn(f32) -> bool| {
                let of: Vec<Vec3> = m.positions.iter().zip(&m.colors).filter(|(p, _)| of(p[1] / class.h)).map(|(_, c)| Vec3::new(c[0], c[1], c[2])).collect();
                of.iter().sum::<Vec3>() / of.len() as f32
            };
            let (head, trunk) = (mean(&|up| up > 1.001), mean(&|up| up < 0.9));
            assert!(head.max_element() < 0.9 * trunk.max_element(), "{shape}: head {head}, trunk {trunk}");
            assert!(head.y / head.x > 1.15 * trunk.y / trunk.x && head.x > 1.3 * head.z, "{shape}: head {head}, trunk {trunk}");
        }
    }

    /// Moving a drawing moves its plants with it.
    #[test]
    fn a_plant_moves_with_its_drawing() {
        let mut part = Geometry::default();
        part.live_trees = true;
        trees::hedge(&mut part, Vec2::new(1.0, 0.0), Vec2::new(5.0, 2.0), 0.3, 1.1, 0.7, [0.2, 0.5, 0.2]);
        assert!(part.trees.len() == 2 && part.triangle_count() == 0);
        let (at, yaw) = (Vec3::new(30.0, 4.0, -7.0), 0.7);
        let mut g = Geometry::default();
        g.append_transformed(&part, at, yaw);
        for (i, j) in part.trees.iter().zip(&g.trees) {
            // (A point of the plant, moved by hand.)
            let point = |i: &Instance| { let (s, c) = i.turn.sin_cos(); i.at + Vec3::new(c, 0.0, -s) * i.scale.x };
            let (p, q) = (point(i), point(j));
            let r = Vec2::from_angle(yaw).rotate(Vec2::new(p.x, p.z));
            assert!((q - (at + Vec3::new(r.x, p.y, r.y))).length() < 1e-4, "{q} {r}");
        }
    }

    /// Every model there is can be drawn, stands on the ground at the origin
    /// and is as tall as its class says. (That a city's fit in the book:
    /// `nd_app`, `tree_book`.)
    #[test]
    fn every_model_draws_at_its_class() {
        let pal = Palette::default();
        for sp in ALL {
            for (shape, c) in classes(sp).iter().enumerate() {
                assert!(c.builds >= 1 && c.h > 0.0, "{sp:?} {shape}");
                for variant in 0..c.builds {
                    let key = ModelKey { species: sp, variant, shape: shape as u8, burnt: false };
                    let g = draw_model(&pal, key);
                    assert!(g.triangle_count() > 8 && g.trees.is_empty(), "{key:?}");
                    let (reach, _, top) = measures(g, Vec3::ZERO);
                    assert!(top > 0.9 * c.h && top < 1.25 * c.h + 0.5, "{key:?}: {top}");
                    assert!(reach < 15.0, "{key:?}: {reach}");
                    // Its rough body stands on the ground too (a ball wider
                    // than tall reached half a meter under it).
                    let mut rough = MeshData::default();
                    Instance { key, at: Vec3::ZERO, turn: 0.0, scale: Vec3::ONE, leaf: [1.0; 3] }.rough(&mut rough);
                    let low = rough.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
                    assert!(low > -0.01, "{key:?}: its rough body from {low}");
                }
            }
        }
    }
}
