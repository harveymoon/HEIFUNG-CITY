//! [r45-walk] How far figures walk and stand: ready-made poses they share.
//!
//! Beyond the near figures' reach nobody has bones of their own. Those on
//! their feet are drawn from the mesh as the body was made, and the graphics
//! card holds a table of poses ([`poses`]): a stride in [`STEPS`] and some
//! ways to stand ([`STANDS`]) for each kind of body. Which of them someone is
//! in is one number ([`Walker::step`], [`Walker::stand`]), so a whole city
//! walks at the cost of a number each.
//!
//! The poses are those of [`pose`], of a body of middling build: anyone of
//! its kind is within a few centimeters of their own (a pixel, where the
//! near figures end), but for the arms, which hang as far out as a jacket
//! holds them.

use super::body::{Body, Rig};
use super::{pose, Act, Bones, SLOTS};
use crate::people::{PersonKey, Stance};
use crate::people_near::OLD_AGE;
use nd_sim::looks::{CHILD_FIGURE_CROWN_M, FIGURE_CROWN_M};
use std::sync::OnceLock;

/// Poses in a stride (two steps): one every 2 cm.
pub const STEPS: u32 = 64;
/// Ways to stand.
pub const STANDS: u32 = 8;
/// The pose that leaves a mesh as it is: for those posed for good.
pub const AS_MADE: u32 = 0;

/// The bodies with poses of their own: years, a child's crown.
const YEARS: [(f32, bool); 8] = [(3.0, true), (5.0, true), (7.0, true), (9.0, true), (11.0, true), (14.0, true), (35.0, false), (78.0, false)];

/// Which body's steps someone takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Walker(u8);

impl Walker {
    /// Of someone on their feet; None: they hold themselves some other way
    /// and are posed for good.
    pub fn of(k: &PersonKey) -> Option<Walker> {
        if k.ride || k.stance != Stance::Up {
            return None;
        }
        let years = k.drawn_years();
        let row = if k.child {
            let off = |i: &usize| (YEARS[*i].0 - f32::from(years)).abs();
            (0..6).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(3)
        } else if years + 1 >= OLD_AGE {
            7
        } else {
            6
        };
        Some(Walker((row * 2 + usize::from(k.woman)) as u8))
    }

    fn row(self, i: u32) -> u32 {
        AS_MADE + 1 + u32::from(self.0) * (STEPS + STANDS) + i
    }

    /// The pose `phase` (0 to 1) of a stride on.
    pub fn step(self, phase: f32) -> u32 {
        self.row((phase.rem_euclid(1.0) * STEPS as f32) as u32 % STEPS)
    }

    /// The pose of someone who stands, theirs by `seed`.
    pub fn stand(self, seed: u32) -> u32 {
        self.row(STEPS + seed % STANDS)
    }

    /// Meters a stride covers, in the figure's space.
    pub fn stride(self) -> f32 {
        let (rig, old) = &bodies()[self.0 as usize];
        pose::stride(rig, *old, 1.0)
    }
}

fn bodies() -> &'static [(Rig, bool)] {
    static BODIES: OnceLock<Vec<(Rig, bool)>> = OnceLock::new();
    BODIES.get_or_init(|| {
        let of = |(years, child): (f32, bool), man| {
            let mix = Body { man, years, weight: 0.02, muscle: 0.0, kinds: [0.25, 0.3, 0.45] }.mix();
            (Rig::new(&mix, if child { CHILD_FIGURE_CROWN_M } else { FIGURE_CROWN_M }, &["jacket", "jeans"]), years >= f32::from(OLD_AGE))
        };
        YEARS.iter().flat_map(|y| [of(*y, true), of(*y, false)]).collect()
    })
}

/// Every pose, as [`Walker`] numbers them.
pub fn poses() -> Vec<Bones> {
    let mut out = vec![[pose::Joint::REST; SLOTS]];
    for (rig, old) in bodies() {
        let on = |act: Act| pose::bones(rig, &Act { old: *old, ..act });
        out.extend((0..STEPS).map(|i| on(Act { pace: 1.0, phase: (i as f32 + 0.5) / STEPS as f32, ..Act::default() })));
        out.extend((0..STANDS).map(|i| on(Act { seed: i * 977 + 5, time: i as f32 * 3.7, ..Act::default() })));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::{far_figure, YEARS as DRAWN};
    use crate::person::{body::unpack_aux, pose::pose_vertex, Look};
    use glam::Vec3;
    use nd_people::bone;

    fn everyone() -> impl Iterator<Item = PersonKey> {
        (0..240u32).map(|i| {
            let years = DRAWN[i as usize % DRAWN.len()];
            PersonKey { years, child: years < 15, woman: i % 3 == 0, build: (i / 7 % 3) as u8, skin: (i * 7 % 10) as u8, outfit: (i / 5 % 6) as u8, style: (i / 11 % 4) as u8, hair: (i % 6) as u8, ..PersonKey::default() }
        })
    }

    /// In a shared pose everyone's trunk, head, legs and feet are where their
    /// own would have them, but for a few centimeters; their hands hang no
    /// more than a hand's length off.
    #[test]
    fn a_shared_pose_fits_everyone_of_its_kind() {
        let table = poses();
        let (mut body, mut arms, mut off, mut n) = (0.0f32, 0.0f32, 0.0f32, 0usize);
        for (i, k) in everyone().enumerate() {
            let w = Walker::of(&k).expect("on their feet");
            let m = far_figure(&k);
            assert_eq!(m.aux.len(), m.positions.len(), "every vertex has its bones");
            let rig = Look::rig_of(&k, false);
            let phase = (i % STEPS as usize) as f32 / STEPS as f32;
            let old = k.drawn_years() + 1 >= OLD_AGE;
            let own = pose::bones(&rig, &Act { pace: 1.0, phase: phase + 0.5 / STEPS as f32, old, ..Act::default() }).map(|b| b.dual());
            let shared = table[w.step(phase) as usize].map(|b| b.dual());
            for ((p, nrm), aux) in m.positions.iter().zip(&m.normals).zip(&m.aux) {
                let at = |b| pose_vertex(Vec3::from(*p), Vec3::from(*nrm), *aux, b).0;
                let d = at(&own).distance(at(&shared));
                let (bones, weights, _) = unpack_aux(*aux);
                let arm = |b: &usize| bone::SIDE.iter().any(|s| (s + bone::UPPER_ARM..=s + bone::THUMB).contains(b));
                let worst = if bones.iter().zip(weights).any(|(b, w)| w > 0.0 && arm(b)) { &mut arms } else { &mut body };
                *worst = worst.max(d);
                (off, n) = (off + d, n + 1);
            }
        }
        assert!(off / (n as f32) < 0.015 && body < 0.035 && arms < 0.18, "{} on average, a body {body}, an arm {arms} at worst", off / n as f32);
    }

    /// The foot that carries stays where it is on the ground while the body
    /// goes on by a stride: no sliding.
    #[test]
    fn a_shared_stride_holds_the_ground() {
        let table = poses();
        for (b, (rig, _)) in bodies().iter().enumerate() {
            let w = Walker(b as u8);
            let heel = |phase: f32| {
                let at = table[w.step(phase) as usize][bone::SIDE[0] + bone::FOOT].at(rig.side(0, bone::FOOT));
                at.x + phase * w.stride()
            };
            // (Flat on the ground from a tenth to a third of the stride.)
            let slid = heel(0.32) - heel(0.10);
            assert!(slid.abs() < 0.05, "body {b} slides {slid} m");
        }
    }

    #[test]
    fn who_walks_and_whose_steps() {
        let k = PersonKey::default();
        assert!(Walker::of(&k).is_some());
        assert!(Walker::of(&PersonKey { ride: true, ..k }).is_none() && Walker::of(&PersonKey { stance: Stance::Bench, ..k }).is_none());
        let of = |years, child, woman| Walker::of(&PersonKey { years, child, woman, ..k }).unwrap();
        assert_ne!(of(31, false, true), of(31, false, false));
        assert_ne!(of(31, false, true), of(82, false, true));
        assert_ne!(of(5, true, true), of(11, true, true));
        let rows: std::collections::BTreeSet<u32> = (0..2 * YEARS.len() as u8).flat_map(|b| (0..STEPS).map(move |i| Walker(b).step((i as f32 + 0.5) / STEPS as f32)).chain((0..STANDS).map(move |i| Walker(b).stand(i)))).collect();
        assert_eq!(rows.len() + 1, poses().len(), "every pose has one number");
        assert_eq!((rows.first(), rows.last()), (Some(&1), Some(&(poses().len() as u32 - 1))));
        // A child's stride is shorter than a grown-up's, an old one's too.
        assert!(of(5, true, true).stride() < of(31, false, true).stride() && of(82, false, true).stride() < of(31, false, true).stride());
    }
}
