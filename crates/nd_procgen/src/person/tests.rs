//! [r45-people] What must hold for everyone drawn, whatever they look like
//! and do.

use super::pose::{self, BIKE_BRACKET, BIKE_CRANK, BIKE_GRIP, BIKE_PEDAL_OUT};
use super::*;
use crate::people::{PersonKey, BENCH_SEAT, OUTFIT_SWIM, SIT_BENCH, SIT_GROUND, YEARS};
use crate::people_near::{Carry, NearExtras};
use glam::Vec3;
use nd_people::{bone, point, BONES, PARENT};

fn plain() -> NearExtras {
    NearExtras { carry: Carry::None, umbrella: false, hood_up: false, old: false }
}

/// Every outfit, hair style and build on both shapes at every age, standing,
/// sitting and riding.
fn everyone() -> Vec<PersonKey> {
    let mut out = Vec::new();
    for (i, years) in YEARS.into_iter().enumerate() {
        for woman in [false, true] {
            for outfit in [0, 1, 2, 3, 4, 5, OUTFIT_SWIM] {
                let n = i as u8 + outfit + u8::from(woman);
                let k = PersonKey { style: n % 7, outfit, build: n % 3, child: years < 12, skin: n % 10, hair: n % 9, fav: [n % 22, n % 22 * 5 % 22], wear: n % 3, woman, years, ..PersonKey::default() };
                out.push(k);
                out.push(PersonKey { sit: if n % 2 == 0 { SIT_BENCH } else { SIT_GROUND }, ..k });
                out.push(PersonKey { ride: true, bike: 38, ..k });
            }
        }
    }
    out
}

/// The bodies that differ most.
fn bodies() -> Vec<PersonKey> {
    let mut out = Vec::new();
    for years in [5, 9, 17, 31, 82] {
        for (build, woman) in [(0, true), (1, false), (2, true), (2, false)] {
            out.push(PersonKey { build, woman, years, child: years < 12, skin: build * 4, ..PersonKey::default() });
        }
    }
    out
}

fn everything_done() -> Vec<Act> {
    let mut out = Vec::new();
    for seed in [3u32, 17, 40, 95, 211] {
        for time in [0.0, 7.3, 31.0] {
            let a = Act { seed, time, ..Act::default() };
            for doing in [Doing::Up, Doing::Phone, Doing::Talk, Doing::Bench, Doing::Ground, Doing::Drive(Wheel::default()), Doing::Ride] {
                out.push(Act { doing, phase: seed as f32 / 13.0 % 1.0, ..a });
            }
            for (umbrella, bag, old, pace) in [(true, false, false, 0.0), (false, true, false, 1.0), (true, true, true, 0.6), (false, false, true, 1.0), (false, false, false, 0.12)] {
                out.push(Act { umbrella, bag, old, pace, phase: (time + seed as f32) / 7.0 % 1.0, ..a });
            }
        }
    }
    out
}

/// Rule (a) of the round: nobody is ever without clothes. Everyone has a top,
/// something on the legs and shoes; skin shows only where those leave it
/// open; on a beach grown-ups wear swimwear and children a T-shirt and
/// shorts.
#[test]
fn everyone_is_dressed() {
    const TOPS: [&str; 7] = ["tee", "swimtop", "sweater", "shirt", "hoodie", "workjacket", "puffer"];
    const OPEN_TOPS: [&str; 2] = ["jacket", "coat"];
    const FRONTS: [&str; 2] = ["shirtfront", "crewfront"];
    const LEGS: [&str; 4] = ["pants", "jeans", "shorts", "skirt"];
    const SHOES: [&str; 3] = ["sneakers", "shoes", "boots"];
    // What leaves arms or shins open.
    const SHORT_SLEEVES: [&str; 3] = ["tee", "swimtop", "dress"];
    const SHORT_LEGS: [&str; 3] = ["shorts", "skirt", "dress"];
    const ON_THE_HEAD: [&str; 5] = ["cap", "beanie", "glasses", "sunglasses", "hood"];
    for k in everyone() {
        for (face, hood_up) in [(None, false), (Some(7), false), (Some(7), true)] {
            let look = match face {
                Some(face) if hood_up => Look::near(&NearKey { base: k, extras: NearExtras { hood_up, ..plain() }, face }),
                f => Look::of(&k, f),
            };
            let on = look.parts();
            let has = |list: &[&str]| on.iter().filter(|p| list.contains(p)).count();
            let dress = has(&["dress"]);
            assert_eq!(has(&TOPS) + has(&OPEN_TOPS) + dress, 1, "{k:?}: one top of {on:?}");
            assert_eq!(has(&FRONTS), has(&OPEN_TOPS), "{k:?}: something under what is open in front: {on:?}");
            assert_eq!(has(&LEGS) + dress, 1, "{k:?}: one thing on the legs of {on:?}");
            assert_eq!(has(&SHOES), 1, "{k:?}: shoes");
            assert_eq!(has(&["arms"]), has(&SHORT_SLEEVES), "{k:?}: bare arms only from short sleeves: {on:?}");
            assert_eq!(has(&["shins"]), has(&SHORT_LEGS), "{k:?}: bare shins only under short legs: {on:?}");
            assert_eq!(has(&["hands"]) + has(&["arms"]), 1);
            assert!(has(&["hood"]) <= usize::from(hood_up));
            for p in &on {
                let body = ["head", "eyes", "hands", "arms", "shins", "beard"].contains(p) || p.starts_with("hair_");
                assert!(body || dress == 1 && *p == "dress" || [&TOPS[..], &OPEN_TOPS, &FRONTS, &LEGS, &SHOES, &ON_THE_HEAD].concat().contains(p), "a new part, {p}? say above what covers it");
            }
            if k.outfit == OUTFIT_SWIM {
                assert_eq!(has(&[if k.child { "tee" } else { "swimtop" }, "shorts"]), 2, "{k:?} on a beach: {on:?}");
            }
        }
    }
}

/// The three levels are one body: as tall, as wide, as deep.
#[test]
fn near_and_far_are_one_body() {
    let size = |m: &MeshData| {
        let (lo, hi) = m.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(Vec3::from(*p)), h.max(Vec3::from(*p))));
        (lo, hi)
    };
    for k in bodies() {
        let l = Look::of(&k, None);
        let c = size(&l.mesh(Level::Closest));
        // (Loose locks stand out of the hair only from close by; bare arms far
        // away end a little short of the fingertips.)
        for (level, off) in [(Level::Near, Vec3::splat(0.02)), (Level::Far, Vec3::new(0.06, 0.025, 0.03))] {
            let o = size(&l.mesh(level));
            assert!((o.0 - c.0).abs().cmple(off).all() && (o.1 - c.1).abs().cmple(off).all(), "{k:?} {level:?}: {o:?} against {c:?}");
        }
    }
}

/// Triangles of a figure at a level: the most is someone in an outfit of many
/// pieces with a pack and an umbrella, or on a bike.
#[test]
fn the_levels_keep_to_their_budgets() {
    let mut most = [[0usize; 3]; 2];
    let mut empty_handed = [(0usize, 0usize); 3];
    for k in everyone() {
        for (carry, umbrella) in [(Carry::None, false), (Carry::Backpack, true), (Carry::Tote, false)] {
            let x = if k.ride || k.sit != 0 { plain() } else { NearExtras { carry, umbrella, ..plain() } };
            for level in [Level::Near, Level::Closest] {
                let m = mesh(&NearKey { base: k, extras: x, face: 5 }, level);
                let n = m.indices.len() / 3;
                assert!(m.positions.len() == m.aux.len() && m.positions.iter().chain(&m.normals).flatten().all(|v| v.is_finite()));
                let (i, j) = (level as usize, usize::from(k.ride));
                most[j][i] = most[j][i].max(n);
                if x == plain() && !k.ride {
                    empty_handed[i] = (empty_handed[i].0 + n, empty_handed[i].1 + 1);
                }
                let hi = [[0, 3000, 11_800], [0, 3600, 12_400]][j][i];
                assert!(([0, 1400, 6000][i]..=hi).contains(&n), "{k:?} {x:?} {level:?}: {n} triangles");
            }
        }
    }
    let mean = empty_handed.map(|(sum, n)| sum / n.max(1));
    println!("most triangles: near {}, closest {}; on a bike {} and {}; with nothing in hand {} and {} on average", most[0][1], most[0][2], most[1][1], most[1][2], mean[1], mean[2]);
    // The average is what a crowd costs.
    assert!(mean[1] <= 2500 && mean[2] <= 9500, "{mean:?}");
}

/// No joint comes apart in any pose, and no hand or foot is where a limb
/// cannot reach: every bone turns about the place its parent carries it to.
#[test]
fn no_joint_ever_opens() {
    for k in bodies() {
        let rig = Look::rig_of(&k, false);
        for a in everything_done() {
            let b = pose::bones(&rig, &a);
            for i in 1..BONES {
                let gap = b[i].at(rig.joint[i]).distance(b[PARENT[i]].at(rig.joint[i]));
                assert!(gap < 1e-3, "{a:?}: bone {i} is {gap} m off its parent");
            }
            assert!(b.iter().all(|j| j.q.is_normalized() && j.t.is_finite()), "{a:?}");
        }
    }
}

/// A foot on the ground stays where it is while the body goes on over it, at
/// any pace and age, and one of the two always is: neither sinks nor floats.
#[test]
fn feet_hold_the_ground() {
    for k in bodies() {
        let rig = Look::rig_of(&k, false);
        for (old, pace) in [(false, 1.0), (false, 0.6), (true, 0.9)] {
            let long = pose::stride(&rig, old, pace);
            let at = |phase: f32| pose::bones(&rig, &Act { phase, pace, old, seed: 5, ..Act::default() });
            for s in 0..2 {
                // From the sole flat on the ground until the heel lifts.
                let ball = |t: f32| {
                    let phase = (t + 0.5 * s as f32).rem_euclid(1.0);
                    let b = at(phase);
                    b[bone::SIDE[s] + bone::FOOT].at(rig.side(s, bone::TOES)) + Vec3::X * long * t
                };
                let first = ball(0.10);
                for i in 0..=12 {
                    let slid = (ball(0.10 + 0.24 * i as f32 / 12.0) - first).length();
                    assert!(slid < 0.006, "{k:?} old {old} pace {pace}: the foot slid {slid} m");
                }
            }
            for i in 0..40 {
                let b = at(i as f32 / 40.0);
                let low = |s: usize| {
                    let o = bone::SIDE[s];
                    let sole = |p: Vec3| Vec3::new(p.x, 0.0, p.z);
                    let (heel, toe, ball) = (rig.side_point(s, point::HEEL), rig.side_point(s, point::TOETIP), rig.side(s, bone::TOES));
                    b[o + bone::FOOT].at(sole(heel)).y.min(b[o + bone::TOES].at(sole(toe)).y).min(b[o + bone::FOOT].at(sole(ball)).y)
                };
                let (l, r) = (low(0), low(1));
                assert!(l.min(r).abs() < 0.012, "{k:?} old {old} pace {pace} phase {}: feet at {l} and {r}", i as f32 / 40.0);
                assert!(l.max(r) < 0.30, "a foot at {}", l.max(r));
            }
        }
    }
}

/// Standing, both soles are flat on the ground and stay on their spot while
/// the weight goes from one leg to the other.
#[test]
fn who_stands_stands_still() {
    for k in bodies() {
        let rig = Look::rig_of(&k, false);
        for seed in [1u32, 8, 77, 300] {
            let at = |time: f32| pose::bones(&rig, &Act { seed, time, ..Act::default() });
            let first = at(0.0);
            for i in 0..60 {
                let b = at(i as f32);
                for s in 0..2 {
                    let f = bone::SIDE[s] + bone::FOOT;
                    let p = rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0);
                    let d = b[f].at(p) - first[f].at(p);
                    assert!(d.length() < 0.004 && b[f].at(p).y.abs() < 0.004, "{k:?} seed {seed}: moved {d}");
                }
            }
        }
    }
}

/// Hands where they belong: on the grips, the wheel's rim, the umbrella's
/// handle; the balls of the feet on the pedals.
#[test]
fn hands_and_feet_reach_what_they_hold() {
    for k in bodies() {
        let rig = Look::rig_of(&k, false);
        let palm = |b: &Bones, s: usize| b[bone::SIDE[s] + bone::HAND].at(rig.side_point(s, point::PALM));
        for i in 0..12 {
            let a = Act { doing: Doing::Ride, phase: i as f32 / 12.0, seed: 3, ..Act::default() };
            let b = pose::bones(&rig, &a);
            for s in 0..2 {
                let out = s as f32 * 2.0 - 1.0;
                let grip = Vec3::new(BIKE_GRIP.x, BIKE_GRIP.y, out * BIKE_GRIP.z);
                let far = palm(&b, s).distance(grip);
                // (A small child's bike is drawn smaller than the rider's
                // figure needs: `bike_scale`; the reach is what counts.)
                assert!(far < 0.03, "{k:?}: a hand {far} m off its grip");
                let t = -(a.phase + 0.5 * s as f32) * std::f32::consts::TAU;
                let pedal = BIKE_BRACKET + Vec3::new(t.cos() * BIKE_CRANK, t.sin() * BIKE_CRANK, out * BIKE_PEDAL_OUT);
                let ball = b[bone::SIDE[s] + bone::FOOT].at(rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0));
                let far = ball.distance(pedal);
                assert!(far < 0.03, "{k:?} phase {}: a foot {far} m off its pedal", a.phase);
            }
        }
        if !k.child {
            for turn in [-0.6, 0.0, 0.6] {
                let w = Wheel { turn, ..Wheel::default() };
                let b = pose::bones(&rig, &Act { doing: Doing::Drive(w), ..Act::default() });
                for s in 0..2 {
                    let far = (palm(&b, s).distance(w.center) - w.radius).abs();
                    assert!(far < 0.03, "{k:?}: a hand {far} m off the wheel");
                }
                assert!(b[bone::PELVIS].at((rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5).length() < 0.02, "the hips are the origin");
            }
        }
        for pace in [0.0, 1.0] {
            let b = pose::bones(&rig, &Act { umbrella: true, pace, phase: 0.4, ..Act::default() });
            assert!(b[pose::UMBRELLA].t.distance(palm(&b, 1)) < 1e-4, "the umbrella is in the hand");
            let (crown, chest) = (b[bone::HEAD].at(rig.point[point::CROWN]), b[bone::CHEST].at(rig.joint[bone::CHEST]));
            assert!(b[pose::UMBRELLA].t.y > chest.y - 0.02 && b[pose::UMBRELLA].t.y < crown.y, "held at the shoulder");
        }
    }
}

/// Nothing tears or balloons: the near mesh's edges keep their length within
/// reason in every pose (skin and cloth stretch over a bent joint, but a limb
/// that came off or turned inside out would be far off).
#[test]
fn cloth_and_skin_hold_together_in_every_pose() {
    for k in bodies().into_iter().step_by(3) {
        let key = NearKey { base: k, extras: plain(), face: 1 };
        let rest = Look::of(&k, Some(1)).mesh(Level::Near);
        let rig = Look::rig_of(&k, false);
        for a in everything_done().into_iter().step_by(3) {
            let mut m = rest.clone();
            pose::bake(&mut m, &pose::bones(&rig, &a));
            let len = |m: &MeshData, a: u32, b: u32| Vec3::from(m.positions[a as usize]).distance(Vec3::from(m.positions[b as usize]));
            let mut worst = (0.0f32, 0, 0);
            for t in rest.indices.chunks_exact(3) {
                for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let more = len(&m, i, j) - len(&rest, i, j);
                    if more > worst.0 {
                        worst = (more, i as usize, j as usize);
                    }
                }
            }
            assert!(worst.0 < 0.11, "{key:?} {a:?}: an edge {} m longer than drawn, {:?} to {:?}, bones {:?} and {:?}", worst.0, rest.positions[worst.1], rest.positions[worst.2], body::unpack_aux(rest.aux[worst.1]), body::unpack_aux(rest.aux[worst.2]));
            // Shorts and a shirt still meet: no one's middle opens.
            assert!(m.positions.iter().all(|p| p[1] > -0.75 && p[1] < 2.0), "{a:?}");
        }
    }
}

/// A vertex on one bone alone goes exactly where that bone takes it, and the
/// rig channel holds what was put in.
#[test]
fn a_vertex_goes_with_its_bone() {
    let rig = Look::rig_of(&PersonKey::default(), false);
    let b = pose::bones(&rig, &Act { pace: 1.0, phase: 0.2, ..Act::default() });
    let dual = b.map(|j| j.dual());
    for i in 0..BONES {
        let aux = body::rig_aux([i as u8, 0, 0, 0], [255, 0, 0, 0], Stuff::Hair);
        let (bones, weights, stuff) = body::unpack_aux(aux);
        assert_eq!((bones[0], stuff), (i, Stuff::Hair as u32));
        assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        let p = rig.joint[i] + Vec3::new(0.05, 0.1, -0.02);
        let (q, n) = pose::pose_vertex(p, Vec3::Z, aux, &dual);
        assert!(q.distance(b[i].at(p)) < 1e-5 && n.distance(b[i].q * Vec3::Z) < 1e-5, "bone {i}");
    }
}

/// The same key and seeds always give the same person.
#[test]
fn a_look_is_always_the_same() {
    let k = NearKey { base: PersonKey { style: 1, outfit: 3, build: 2, woman: true, years: 41, ..PersonKey::default() }, extras: NearExtras { carry: Carry::ShoulderBag, ..plain() }, face: 99 };
    let (a, b) = (mesh(&k, Level::Near), mesh(&k, Level::Near));
    assert!(a.positions == b.positions && a.colors == b.colors && a.aux == b.aux);
    let other = mesh(&NearKey { face: 100, ..k }, Level::Near);
    assert_ne!(a.positions, other.positions, "another face");
}

/// Whoever sits, sits on their clothes: nothing they wear hangs through the
/// seat or into the ground (tops did, by up to 7 cm), and in a skirt the
/// knees are together.
#[test]
fn a_sitters_clothes_lie_on_the_seat() {
    for k in everyone().into_iter().filter(|k| k.sit != 0) {
        let key = NearKey { base: k, extras: plain(), face: 5 };
        let (on, act) = (if k.sit == SIT_BENCH { BENCH_SEAT } else { 0.0 }, act_of(&key, 9));
        let rig = Look::rig_of(&k, false);
        let bones = pose::bones(&rig, &act);
        for level in [Level::Far, Level::Near, Level::Closest] {
            let m = mesh(&key, level);
            let dual = bones.map(|b| b.dual());
            for (i, p) in m.positions.iter().enumerate() {
                let (b, w, _) = body::unpack_aux(m.aux[i]);
                let hips = b.iter().zip(w).filter(|(b, _)| **b == bone::PELVIS || bone::SIDE.iter().any(|s| s + bone::THIGH == **b)).map(|(_, w)| w).sum::<f32>();
                let y = pose::pose_vertex((*p).into(), Vec3::Y, m.aux[i], &dual).0.y;
                assert!(hips < 0.8 || y > on - 0.03, "{k:?} {level:?}: {:.3} under the seat", on - y);
            }
        }
        if rig.skirt {
            let knee = |s: usize| bones[bone::SIDE[s] + bone::SHIN].at(rig.side(s, bone::SHIN)).z;
            assert!(knee(1) - knee(0) < 0.16, "{k:?}: knees {:.3} apart", knee(1) - knee(0));
        }
    }
}
