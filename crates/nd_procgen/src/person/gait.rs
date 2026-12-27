//! [r45-walk] How far figures walk, stand and pedal: ready-made poses they
//! share.
//!
//! Beyond the near figures' reach nobody has bones of their own. Those on
//! their feet or on a bike are drawn from the mesh as the body was made, and
//! the graphics card holds a table of poses ([`poses`]): a stride in [`STEPS`]
//! and some ways to stand ([`STANDS`]) for each kind of body, with an umbrella
//! up and without one, and a turn of the cranks in [`TURNS`]. Which of them someone is in is one number
//! ([`Walker::step`], [`Walker::rest`]), so a whole city walks at the cost of
//! a number each.
//!
//! The poses are those of [`pose`], of a body of middling build: anyone of
//! its kind is within a few centimeters of their own (a pixel, where the
//! near figures end), but for the arms, which hang as far out as a jacket
//! holds them.

use super::body::{Body, Rig};
use super::{pose, Act, Bones, Doing, SLOTS};
use crate::people::{PersonKey, Stance};
use crate::people_near::OLD_AGE;
use glam::Vec3;
use nd_sim::looks::{CHILD_FIGURE_CROWN_M, FIGURE_CROWN_M};
use std::sync::OnceLock;

/// Poses in a stride (two steps): one every 2 cm.
pub const STEPS: u32 = 64;
/// Ways to stand.
pub const STANDS: u32 = 8;
/// [r45-polish] Poses in a turn of a bike's cranks: a foot goes 3 cm from one
/// to the next.
pub const TURNS: u32 = 32;
/// Meters a turn of the cranks carries a city bike, and how many turns a
/// second a rider makes at most.
pub const TURN_GOES: f32 = 4.0;
pub const TURNS_MOST: f32 = 1.6;
/// Strides a second at most: a hurry.
pub const STRIDES_MOST: f32 = 2.0;
/// The slot of a far rider's bike, which holds still in every pose.
pub const BIKE: usize = pose::FRONT_WHEEL;
/// Where the umbrella of someone who has none up is: deep in the ground.
const OUT_OF_SIGHT: Vec3 = Vec3::new(0.0, -1000.0, 0.0);
/// The pose that leaves a mesh as it is: for those posed for good.
pub const AS_MADE: u32 = 0;

/// The bodies with poses of their own: years, a child's crown.
const YEARS: [(f32, bool); 8] = [(3.0, true), (5.0, true), (7.0, true), (9.0, true), (11.0, true), (14.0, true), (35.0, false), (78.0, false)];

/// Which body's steps someone takes, or how it pedals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Walker {
    body: u8,
    rides: bool,
    umbrella: bool,
}

impl Walker {
    /// Of someone on their feet or on a bike; None: they hold themselves some
    /// other way and are posed for good.
    pub fn of(k: &PersonKey) -> Option<Walker> {
        if k.stance != Stance::Up {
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
        Some(Walker { body: (row * 2 + usize::from(k.woman)) as u8, rides: k.ride, umbrella: false })
    }

    /// [r45-polish] The same with an umbrella up, or without: every walker's
    /// mesh has one, which is out of sight in the poses without.
    pub fn under(self, umbrella: bool) -> Walker {
        Walker { umbrella: umbrella && !self.rides, ..self }
    }

    fn row(self, i: u32) -> u32 {
        let on_foot = STEPS + STANDS;
        let bodies = 2 * YEARS.len() as u32;
        let before = if self.rides { 2 * bodies * on_foot + u32::from(self.body) * TURNS } else { (u32::from(self.umbrella) * bodies + u32::from(self.body)) * on_foot };
        AS_MADE + 1 + before + i
    }

    /// The pose `phase` (0 to 1) of a stride, or of a turn of the cranks, on.
    pub fn step(self, phase: f32) -> u32 {
        let n = if self.rides { TURNS } else { STEPS };
        self.row((phase.rem_euclid(1.0) * n as f32) as u32 % n)
    }

    /// The pose of someone who does not go on: one of the ways to stand,
    /// theirs by `seed`; a rider's feet stay with the cranks at `phase`.
    pub fn rest(self, phase: f32, seed: u32) -> u32 {
        if self.rides { self.step(phase) } else { self.row(STEPS + seed % STANDS) }
    }

    /// Meters a stride of a figure of `stature` covers, or a turn of the
    /// cranks.
    pub fn stride(self, stature: f32) -> f32 {
        if self.rides {
            return TURN_GOES;
        }
        let (rig, old) = &bodies()[self.body as usize];
        pose::stride(rig, *old, 1.0) * stature
    }

    /// Strides or turns a second at most.
    pub fn most(self) -> f32 {
        if self.rides { TURNS_MOST } else { STRIDES_MOST }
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
    for umbrella in [false, true] {
        for (rig, old) in bodies() {
            let on = |act: Act| {
                let mut b = pose::bones(rig, &Act { old: *old, umbrella, ..act });
                if !umbrella {
                    b[pose::UMBRELLA].t = OUT_OF_SIGHT;
                }
                b
            };
            out.extend((0..STEPS).map(|i| on(Act { pace: 1.0, phase: (i as f32 + 0.5) / STEPS as f32, ..Act::default() })));
            out.extend((0..STANDS).map(|i| on(Act { seed: i * 977 + 5, time: i as f32 * 3.7, ..Act::default() })));
        }
    }
    for (rig, old) in bodies() {
        out.extend((0..TURNS).map(|i| {
            let mut b = pose::bones(rig, &Act { doing: Doing::Ride, phase: (i as f32 + 0.5) / TURNS as f32, old: *old, ..Act::default() });
            b[BIKE] = pose::Joint::REST;
            b
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::{far_figure, YEARS as DRAWN};
    use crate::person::{body::unpack_aux, pose::pose_vertex, Look};
    use nd_people::bone;

    fn everyone() -> impl Iterator<Item = PersonKey> {
        (0..240u32).map(|i| {
            let years = DRAWN[i as usize % DRAWN.len()];
            PersonKey { years, child: years < 15, woman: i % 3 == 0, build: (i / 7 % 3) as u8, skin: (i * 7 % 10) as u8, outfit: (i / 5 % 6) as u8, style: (i / 11 % 4) as u8, hair: (i % 6) as u8, ..PersonKey::default() }
        })
    }

    /// In a shared pose everyone's trunk, head, legs and feet are where their
    /// own would have them, but for a few centimeters; their hands hang no
    /// more than a hand's length off. On a bike too.
    #[test]
    fn a_shared_pose_fits_everyone_of_its_kind() {
        for (ride, limits) in [(false, [0.015, 0.035, 0.18]), (true, [0.020, 0.060, 0.12])] {
            let [mean, body, arms] = misfit(ride);
            assert!(mean < limits[0] && body < limits[1] && arms < limits[2], "riding {ride}: {mean} on average, a body {body}, an arm {arms} at worst");
        }
    }

    /// How far a shared pose has the parts of everyone from where their own
    /// would: on average, the worst of a body, the worst of an arm (m).
    fn misfit(ride: bool) -> [f32; 3] {
        let table = poses();
        let (mut body, mut arms, mut off, mut n) = (0.0f32, 0.0f32, 0.0f32, 0usize);
        for (i, k) in everyone().enumerate() {
            let k = PersonKey { ride, bike: if ride { 38 } else { 0 }, ..k };
            let w = Walker::of(&k).expect("on their feet or on a bike");
            let m = far_figure(&k);
            assert_eq!(m.aux.len(), m.positions.len(), "every vertex has its bones");
            let rig = Look::rig_of(&k, false);
            let steps = if ride { TURNS } else { STEPS };
            let phase = (i % steps as usize) as f32 / steps as f32;
            let old = k.drawn_years() + 1 >= OLD_AGE;
            let doing = if ride { Doing::Ride } else { Doing::Up };
            let mut own = pose::bones(&rig, &Act { doing, pace: 1.0, phase: phase + 0.5 / steps as f32, old, ..Act::default() });
            if ride {
                own[BIKE] = pose::Joint::REST;
            }
            let own = own.map(|b| b.dual());
            let shared = table[w.step(phase) as usize].map(|b| b.dual());
            for ((p, nrm), aux) in m.positions.iter().zip(&m.normals).zip(&m.aux) {
                let at = |b| pose_vertex(Vec3::from(*p), Vec3::from(*nrm), *aux, b).0;
                let d = at(&own).distance(at(&shared));
                let (bones, weights, _) = unpack_aux(*aux);
                if bones[0] == pose::UMBRELLA {
                    continue; // They have none up.
                }
                let arm = |b: &usize| bone::SIDE.iter().any(|s| (s + bone::UPPER_ARM..=s + bone::THUMB).contains(b));
                let worst = if bones.iter().zip(weights).any(|(b, w)| w > 0.0 && arm(b)) { &mut arms } else { &mut body };
                *worst = worst.max(d);
                (off, n) = (off + d, n + 1);
            }
        }
        [off / n as f32, body, arms]
    }

    /// A far rider's feet go around with the cranks, one up as the other is
    /// down, and what they ride does not move under them. (Beyond the near
    /// figures the legs of everyone on a bike stood still.)
    #[test]
    fn a_far_riders_feet_go_around() {
        let table = poses();
        for woman in [false, true] {
            let k = PersonKey { ride: true, bike: 38, woman, ..PersonKey::default() };
            let w = Walker::of(&k).expect("a rider");
            let (rig, _) = &bodies()[w.body as usize];
            let at = |side: usize, i: u32| table[w.step((i as f32 + 0.5) / TURNS as f32) as usize][bone::SIDE[side] + bone::FOOT].at(rig.side(side, bone::FOOT));
            for side in 0..2 {
                let seen: Vec<Vec3> = (0..TURNS).map(|i| at(side, i)).collect();
                let reach = |of: fn(&Vec3) -> f32| seen.iter().map(of).fold(f32::MIN, f32::max) - seen.iter().map(of).fold(f32::MAX, f32::min);
                assert!((0.30..0.42).contains(&reach(|p| p.x)) && (0.30..0.42).contains(&reach(|p| p.y)), "foot {side}: {} by {}", reach(|p| p.x), reach(|p| p.y));
                let step = (0..TURNS).map(|i| at(side, i).distance(at(side, (i + 1) % TURNS))).fold(0.0, f32::max);
                assert!(step < 0.05, "foot {side} jumps {step} m");
            }
            assert!((0..TURNS).all(|i| (at(0, i).y - at(1, i).y).signum() == (at(1, (i + TURNS / 2) % TURNS).y - at(0, (i + TURNS / 2) % TURNS).y).signum()));
            assert_eq!(w.rest(0.4, 3), w.step(0.4), "stopped, the feet stay on the pedals");
            let m = far_figure(&k);
            let bike = m.aux.iter().filter(|a| unpack_aux(**a).0[0] == BIKE).count();
            assert!(bike > 100 && (0..TURNS).all(|i| table[w.step(i as f32 / TURNS as f32) as usize][BIKE] == pose::Joint::REST));
        }
    }

    /// The foot that carries stays where it is on the ground while the body
    /// goes on by a stride: no sliding.
    #[test]
    fn a_shared_stride_holds_the_ground() {
        let table = poses();
        for (b, (rig, _)) in bodies().iter().enumerate() {
            let w = Walker { body: b as u8, rides: false, umbrella: b % 2 == 1 };
            let heel = |phase: f32| {
                let at = table[w.step(phase) as usize][bone::SIDE[0] + bone::FOOT].at(rig.side(0, bone::FOOT));
                at.x + phase * w.stride(1.0)
            };
            // (Flat on the ground from a tenth to a third of the stride.)
            let slid = heel(0.32) - heel(0.10);
            assert!(slid.abs() < 0.05, "body {b} slides {slid} m");
        }
    }

    /// Every walker's far figure has an umbrella: over the head and in the
    /// hand of whoever has theirs up, and nowhere to be seen without.
    #[test]
    fn a_far_umbrella_is_over_the_head_or_gone() {
        let table: Vec<pose::Duals> = poses().iter().map(|row| row.map(|b| b.dual())).collect();
        for (woman, years, child) in [(false, 31, false), (true, 31, false), (true, 82, false), (false, 11, true)] {
            let k = PersonKey { woman, years, child, ..PersonKey::default() };
            let m = far_figure(&k);
            let w = Walker::of(&k).unwrap();
            let (canopy, body): (Vec<usize>, Vec<usize>) = (0..m.positions.len()).partition(|i| unpack_aux(m.aux[*i]).0[0] == pose::UMBRELLA);
            assert!((20..80).contains(&canopy.len()), "{} points of umbrella", canopy.len());
            let at = |i: usize, row: u32| pose_vertex(m.positions[i].into(), m.normals[i].into(), m.aux[i], &table[row as usize]).0;
            for i in 0..STEPS {
                let phase = (i as f32 + 0.5) / STEPS as f32;
                let (up, down) = (w.under(true).step(phase), w.step(phase));
                assert_ne!(up, down);
                assert!(canopy.iter().all(|v| at(*v, down).y < -500.0), "an umbrella nobody has up is seen");
                let crown = body.iter().map(|v| at(*v, up)).fold(Vec3::splat(-9.0), |a, p| if p.y > a.y { p } else { a });
                let over: Vec<Vec3> = canopy.iter().map(|v| at(*v, up)).collect();
                let (top, low) = (over.iter().map(|p| p.y).fold(f32::MIN, f32::max), over.iter().map(|p| p.y).fold(f32::MAX, f32::min));
                let mid = over.iter().filter(|p| p.y > top - 0.30).fold(Vec3::ZERO, |a, p| a + *p) / over.iter().filter(|p| p.y > top - 0.30).count() as f32;
                assert!((0.02..0.60).contains(&(top - crown.y)) && low > 0.5, "{k:?}: top {top}, crown {crown}, low {low}");
                assert!((mid - crown).with_y(0.0).length() < 0.40, "{k:?}: the canopy is at {mid}, the head at {crown}");
            }
        }
        // Nobody on a bike has one, and nothing under them is lost with it.
        let k = PersonKey { ride: true, bike: 38, ..PersonKey::default() };
        assert_eq!(Walker::of(&k).map(|w| w.under(true)), Walker::of(&k));
    }

    #[test]
    fn who_walks_and_whose_steps() {
        let k = PersonKey::default();
        assert!(Walker::of(&k).is_some());
        assert!(Walker::of(&PersonKey { ride: true, ..k }).is_some() && Walker::of(&PersonKey { stance: Stance::Bench, ..k }).is_none());
        let of = |years, child, woman| Walker::of(&PersonKey { years, child, woman, ..k }).unwrap();
        assert_ne!(of(31, false, true), of(31, false, false));
        assert_ne!(of(31, false, true), of(82, false, true));
        assert_ne!(of(5, true, true), of(11, true, true));
        let rows: std::collections::BTreeSet<u32> = (0..2 * YEARS.len() as u8)
            .flat_map(|body| {
                let on_foot = [false, true].into_iter().flat_map(move |umbrella| {
                    let w = Walker { body, rides: false, umbrella };
                    (0..STEPS).map(move |i| w.step((i as f32 + 0.5) / STEPS as f32)).chain((0..STANDS).map(move |i| w.rest(0.0, i)))
                });
                let rides = Walker { body, rides: true, umbrella: false };
                on_foot.chain((0..TURNS).map(move |i| rides.step((i as f32 + 0.5) / TURNS as f32)))
            })
            .collect();
        assert_eq!(rows.len() + 1, poses().len(), "every pose has one number");
        assert_eq!((rows.first(), rows.last()), (Some(&1), Some(&(poses().len() as u32 - 1))));
        // A child's stride is shorter than a grown-up's, an old one's too.
        assert!(of(5, true, true).stride(1.0) < of(31, false, true).stride(1.0) && of(82, false, true).stride(1.0) < of(31, false, true).stride(1.0));
    }
}
