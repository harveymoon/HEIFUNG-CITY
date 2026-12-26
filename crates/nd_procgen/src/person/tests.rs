//! [r45-people] What must hold for everyone drawn, whatever they look like
//! and do.

use super::pose::{self, BIKE_BRACKET, BIKE_CRANK, BIKE_GRIP, BIKE_PEDAL_OUT};
use super::wardrobe::SHOES;
use super::*;
use crate::people::{Duty, PersonKey, Stance, Tilt, BENCH_SEAT, YEARS};
use crate::people_near::{Carry, NearExtras};
use glam::Vec3;
use nd_people::{bone, point, BONES, PARENT};

fn plain() -> NearExtras {
    NearExtras::NONE
}

/// Every outfit, hair style and build on both shapes at every age, standing,
/// sitting and riding; everyone on a beach, and grown-ups on every duty in
/// some stance of it.
fn everyone() -> Vec<PersonKey> {
    let mut out = Vec::new();
    for (i, years) in YEARS.into_iter().enumerate() {
        for woman in [false, true] {
            let of = |outfit: u8| {
                let n = i as u8 + outfit + u8::from(woman);
                PersonKey { style: n % 7, outfit, build: n % 3, child: years < 12, skin: n % 10, hair: n % 9, fav: [n % 22, n % 22 * 5 % 22], wear: n % 3, woman, years, ..PersonKey::default() }
            };
            for outfit in 0..6 {
                let k = of(outfit);
                out.push(k);
                out.push(PersonKey { stance: if (i as u8 + outfit) % 2 == 0 { Stance::Bench } else { Stance::Ground }, ..k });
                out.push(PersonKey { ride: true, bike: 38, ..k });
            }
            for stance in [Stance::Up, Stance::Lie, Stance::Swim, Stance::Ground] {
                out.push(PersonKey { duty: Duty::Swim, stance, ..of(i as u8 % 6) });
            }
            for (duty, stance) in Duty::ALL.into_iter().zip([Stance::Lie, Stance::Up, Stance::Levers, Stance::Hose(Tilt::LEVEL), Stance::Up, Stance::Kneel, Stance::Up, Stance::Up, Stance::Up, Stance::Cheer, Stance::Up, Stance::Bench, Stance::Cheer, Stance::Astride]).filter(|_| years >= 17) {
                out.push(PersonKey { duty, stance, ..of(i as u8 % 6) });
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
            for doing in [Doing::Up, Doing::Phone, Doing::Talk, Doing::Bench, Doing::Ground, Doing::Drive(Wheel::default()), Doing::Ride, Doing::Lie, Doing::Hose(Tilt::ALL[0]), Doing::Hose(Tilt::LEVEL), Doing::Hose(Tilt::ALL[7]), Doing::Panel, Doing::Levers, Doing::Swim, Doing::Cheer, Doing::Kneel, Doing::Astride(Saddle::default()), Doing::Haul] {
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
/// shorts, barefoot.
#[test]
fn everyone_is_dressed() {
    const TOPS: [&str; 7] = ["tee", "swimtop", "sweater", "shirt", "hoodie", "workjacket", "puffer"];
    const OPEN_TOPS: [&str; 2] = ["jacket", "coat"];
    const FRONTS: [&str; 2] = ["shirtfront", "crewfront"];
    const LEGS: [&str; 4] = ["pants", "jeans", "shorts", "skirt"];
    // What leaves arms or shins open.
    const SHORT_SLEEVES: [&str; 3] = ["tee", "swimtop", "dress"];
    const SHORT_LEGS: [&str; 3] = ["shorts", "skirt", "dress"];
    const ON_THE_HEAD: [&str; 7] = ["cap", "beanie", "hardhat", "firehelmet", "glasses", "sunglasses", "hood"];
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
            let barefoot = matches!(k.duty, Duty::Swim | Duty::Afloat);
            assert_eq!((has(&SHOES), has(&["feet"])), if barefoot { (0, 1) } else { (1, 0) }, "{k:?}: shoes: {on:?}");
            assert_eq!(has(&["arms"]), has(&SHORT_SLEEVES), "{k:?}: bare arms only from short sleeves: {on:?}");
            assert_eq!(has(&["shins"]), has(&SHORT_LEGS), "{k:?}: bare shins only under short legs: {on:?}");
            assert_eq!(has(&["hands"]) + has(&["arms"]), 1);
            assert!(has(&["hood"]) <= usize::from(hood_up || k.duty == Duty::Hooded));
            for p in &on {
                let body = ["head", "eyes", "hands", "arms", "shins", "feet", "beard"].contains(p) || p.starts_with("hair_");
                assert!(body || dress == 1 && *p == "dress" || [&TOPS[..], &OPEN_TOPS, &FRONTS, &LEGS, &SHOES, &ON_THE_HEAD].concat().contains(p), "a new part, {p}? say above what covers it");
            }
            let must: &[&str] = match k.duty {
                Duty::Own | Duty::Police | Duty::Medic | Duty::Cook => &[],
                Duty::Swim if k.child => &["tee", "shorts"],
                Duty::Swim => &["swimtop", "shorts"],
                Duty::Site => &["hardhat", "boots"],
                Duty::Fire => &["workjacket", "pants", "boots", "firehelmet"],
                Duty::Guard => &["jacket", "shirtfront", "pants", "sunglasses"],
                Duty::Hooded => &["hoodie", "hood"],
                Duty::Home | Duty::Away => &["tee", "shorts"],
                Duty::HomeFan | Duty::AwayFan => &["tee"],
                Duty::Afloat if k.child => &["tee", "shorts"],
                Duty::Afloat => &["swimtop", "shorts"],
            };
            assert_eq!(has(must), must.len(), "{k:?}: {on:?}");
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
            let x = if k.ride || k.stance != Stance::Up || k.duty != Duty::Own { plain() } else { NearExtras { carry, umbrella, ..plain() } };
            for level in [Level::Near, Level::Closest] {
                let m = mesh(&NearKey { base: k, extras: x, face: 5 }, level);
                let n = m.indices.len() / 3;
                assert!(m.positions.len() == m.aux.len() && m.positions.iter().chain(&m.normals).flatten().all(|v| v.is_finite()));
                let (i, j) = (level as usize, usize::from(k.ride));
                most[j][i] = most[j][i].max(n);
                if x == plain() && !k.ride {
                    empty_handed[i] = (empty_handed[i].0 + n, empty_handed[i].1 + 1);
                }
                let hi = [[0, 3100, 12_000], [0, 3700, 12_400]][j][i];
                assert!(([0, 1400, 6000][i]..=hi).contains(&n), "{k:?} {x:?} {level:?}: {n} triangles");
            }
        }
    }
    let mean = empty_handed.map(|(sum, n)| sum / n.max(1));
    println!("most triangles: near {}, closest {}; on a bike {} and {}; with nothing in hand {} and {} on average", most[0][1], most[0][2], most[1][1], most[1][2], mean[1], mean[2]);
    // The average is what a crowd costs.
    assert!(mean[1] <= 2500 && mean[2] <= 9500, "{mean:?}");
}

/// What is closed faces outward: the frames of glasses were tubes turned
/// inside out, black at any light. And whatever it is, it is seen from where its
/// normals point: the shader turns the normals of what is seen from behind, so
/// the top of an umbrella wound the other way around took the light of the
/// ground (black, whatever its color) and its underside that of the sky.
#[test]
fn nothing_is_inside_out() {
    let mut ids = std::collections::HashMap::new();
    let mut bad = std::collections::BTreeMap::new();
    for k in everyone().into_iter().step_by(5) {
        for (carry, umbrella) in [(Carry::Backpack, true), (Carry::ShoulderBag, false), (Carry::Tote, true), (Carry::Briefcase, false), (Carry::Phone, false)] {
            let key = NearKey { base: k, extras: NearExtras { carry, umbrella: umbrella && !k.ride && k.stance == Stance::Up, ..plain() }, face: 5 };
            for level in [Level::Near, Level::Closest] {
                let m = mesh(&key, level);
                ids.clear();
                let at: Vec<usize> = m
                    .positions
                    .iter()
                    .map(|p| {
                        let next = ids.len();
                        *ids.entry(p.map(|x| (x * 2e4).round() as i32)).or_insert(next)
                    })
                    .collect();
                // Which piece each place is of.
                let mut piece: Vec<usize> = (0..ids.len()).collect();
                fn root(piece: &mut [usize], mut a: usize) -> usize {
                    while piece[a] != a {
                        piece[a] = piece[piece[a]];
                        a = piece[a];
                    }
                    a
                }
                let faces: Vec<[usize; 3]> = m.indices.chunks_exact(3).map(|t| [t[0] as usize, t[1] as usize, t[2] as usize]).collect();
                for t in &faces {
                    let r = root(&mut piece, at[t[0]]);
                    for v in &t[1..] {
                        let q = root(&mut piece, at[*v]);
                        piece[q] = r;
                    }
                }
                let mut of: std::collections::HashMap<usize, Vec<[usize; 3]>> = std::collections::HashMap::new();
                for t in &faces {
                    of.entry(root(&mut piece, at[t[0]])).or_default().push(*t);
                }
                for f in of.values() {
                    let mut edges: std::collections::HashMap<(usize, usize), u32> = std::collections::HashMap::new();
                    for t in f {
                        for i in 0..3 {
                            let (a, b) = (at[t[i]], at[t[(i + 1) % 3]]);
                            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
                        }
                    }
                    let open = edges.values().filter(|n| **n == 1).count();
                    let p = |v: usize| Vec3::from(m.positions[v]);
                    let mid = f.iter().flatten().map(|v| p(*v)).sum::<Vec3>() / (3 * f.len()) as f32;
                    let volume: f32 = f.iter().map(|t| (p(t[0]) - mid).cross(p(t[1]) - mid).dot(p(t[2]) - mid) / 6.0).sum();
                    // (In a crease a few faces always lean away from theirs.)
                    let says = |t: &[usize; 3]| t.iter().map(|v| Vec3::from(m.normals[*v])).sum::<Vec3>();
                    let against = f.iter().filter(|t| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).dot(says(t)) < 0.0).count();
                    // (An umbrella's underside is a wide open bowl.)
                    if open * 10 < edges.len() && volume < 0.0 || against * 2 > f.len() {
                        bad.entry(format!("{carry:?} umbrella {} ride {} {level:?} {} faces by {:.2?}", key.extras.umbrella, k.ride, f.len(), mid.to_array())).or_insert(k);
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} pieces inside out, first {:#?}", bad.len(), bad.iter().take(12).collect::<Vec<_>>());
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
    // How far a hand is off the hose at the most, tilt by tilt.
    let mut hose = [[0.0f32; 2]; Tilt::ALL.len()];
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
        // Astride: the hands on the grips, the feet on their pegs, the hips on
        // the seat (a grown-up's; a child's arms are too short).
        if !k.child {
            let on = Saddle::default();
            let b = pose::bones(&rig, &Act { doing: Doing::Astride(on), ..Act::default() });
            for s in 0..2 {
                let side = Vec3::new(1.0, 1.0, s as f32 * 2.0 - 1.0);
                let ball = b[bone::SIDE[s] + bone::FOOT].at(rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0));
                assert!(palm(&b, s).distance(on.grip * side) < 0.03 && ball.distance(on.peg * side) < 0.03, "{k:?}: hand at {}, foot at {ball}", palm(&b, s));
            }
        }
        for i in 0..8 {
            let a = Act { time: i as f32 * 3.7, seed: 11 + i, ..Act::default() };
            // On one knee: that knee and both feet on the ground, a hand low
            // before them.
            let b = pose::bones(&rig, &Act { doing: Doing::Kneel, ..a });
            let knee = b[bone::SIDE[1] + bone::SHIN].at(rig.side(1, bone::SHIN));
            let soles = [0, 1].map(|s| b[bone::SIDE[s] + bone::TOES].at(rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0)).y.abs());
            assert!((0.02..0.10).contains(&knee.y) && soles[0].max(soles[1]) < 0.02 && palm(&b, 1).y < 0.42, "{k:?}: knee at {knee}, soles at {soles:?}, hand at {}", palm(&b, 1));
            // Both hands around a hose's pipe, which is where it is drawn,
            // whichever way it points (no child holds one).
            for tilt in Tilt::ALL.into_iter().filter(|_| !k.child) {
                let (from, to) = pose::hose(&rig, tilt);
                let b = pose::bones(&rig, &Act { doing: Doing::Hose(tilt), ..a });
                assert!(((to - from).y.atan2((to - from).x) - tilt.angle()).abs() < 1e-3);
                for s in 0..2 {
                    let p = palm(&b, s);
                    let along = ((p - from).dot(to - from) / (to - from).length_squared()).clamp(0.0, 1.0);
                    let off = &mut hose[Tilt::ALL.iter().position(|t| *t == tilt).unwrap()][s];
                    *off = off.max(p.distance(from.lerp(to, along)));
                }
            }
            // Hauling: both feet on the deck, the hands before the belt, and
            // not both at one place.
            let b = pose::bones(&rig, &Act { doing: Doing::Haul, ..a });
            let soles = [0, 1].map(|s| b[bone::SIDE[s] + bone::TOES].at(rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0)).y.abs());
            let hands = [0, 1].map(|s| palm(&b, s) / (rig.leg() / 0.85));
            assert!(soles[0].max(soles[1]) < 0.02 && hands.iter().all(|h| (0.24..0.66).contains(&h.x) && (0.76..1.08).contains(&h.y)), "{k:?}: soles at {soles:?}, hands at {hands:?}");
            assert!(hands[0].distance(hands[1]) > 0.10, "{k:?}: hands at {hands:?}");
            // A swimmer's face is out of the water, the shoulders are in it;
            // who lies is on the ground from the head to the heels.
            let b = pose::bones(&rig, &Act { doing: Doing::Swim, ..a });
            let (chin, sh) = (b[bone::HEAD].at(rig.joint[bone::HEAD]).y, b[bone::SIDE[0] + bone::UPPER_ARM].at(rig.side(0, bone::UPPER_ARM)).y);
            assert!(chin > 0.0 && sh < 0.0, "{k:?}: chin at {chin}, shoulder at {sh}");
            let b = pose::bones(&rig, &Act { doing: Doing::Lie, ..a });
            let (crown, heel) = (b[bone::HEAD].at(rig.point[point::CROWN]), b[bone::SIDE[0] + bone::FOOT].at(rig.side_point(0, point::HEEL)));
            assert!(crown.y < 0.32 && heel.y < 0.10 && crown.x < -0.45 && heel.x > 0.35, "{k:?}: crown {crown}, heel {heel}");
            // Fists over the crown at a game, one at least.
            let b = pose::bones(&rig, &Act { doing: Doing::Cheer, ..a });
            assert!(palm(&b, 0).y.max(palm(&b, 1).y) > b[bone::HEAD].at(rig.joint[bone::HEAD]).y, "{k:?}: hands down");
        }
        for pace in [0.0, 1.0] {
            let b = pose::bones(&rig, &Act { umbrella: true, pace, phase: 0.4, ..Act::default() });
            assert!(b[pose::UMBRELLA].t.distance(palm(&b, 1)) < 1e-4, "the umbrella is in the hand");
            let (crown, chest) = (b[bone::HEAD].at(rig.point[point::CROWN]), b[bone::CHEST].at(rig.joint[bone::CHEST]));
            assert!(b[pose::UMBRELLA].t.y > chest.y - 0.02 && b[pose::UMBRELLA].t.y < crown.y, "held at the shoulder");
        }
    }
    assert!(hose.iter().flatten().all(|off| *off < 0.05), "hands off the hose at {:?}: {hose:?}", Tilt::ALL);
}

/// Whoever is under an umbrella has its shaft beside the face, not in it,
/// whichever way they look and whatever they wear on the head, and their head
/// under the canopy.
#[test]
fn an_umbrellas_shaft_goes_up_beside_the_face() {
    let mut near = (f32::MAX, String::new());
    for (n, k) in bodies().into_iter().enumerate() {
        // (Hair styles with and without a cap or a beanie.)
        let k = PersonKey { style: n as u8 % 7, hair: n as u8 % 9, ..k };
        for hood_up in [false, true] {
            let key = NearKey { base: k, extras: NearExtras { hood_up, ..plain() }, face: 1 };
            let (rest, rig) = (Look::near(&key).mesh(Level::Near), Look::rig_of(&k, hood_up));
            let head: Vec<usize> = (0..rest.positions.len()).filter(|i| body::unpack_aux(rest.aux[*i]).0[0] == bone::HEAD).collect();
            for i in 0..24u32 {
                let a = Act { umbrella: true, pace: (i % 3) as f32 * 0.5, phase: i as f32 / 24.0, time: i as f32 * 1.7, seed: 7 + i, old: k.years > 70, ..Act::default() };
                let b = pose::bones(&rig, &a);
                let mut m = rest.clone();
                pose::bake(&mut m, &b);
                let (from, to) = (b[pose::UMBRELLA].at(Vec3::ZERO), b[pose::UMBRELLA].at(Vec3::Y * 0.80));
                for v in &head {
                    let p = Vec3::from(m.positions[*v]);
                    let along = ((p - from).dot(to - from) / (to - from).length_squared()).clamp(0.0, 1.0);
                    let d = p.distance(from.lerp(to, along));
                    if d < near.0 {
                        near = (d, format!("{k:?} hood {hood_up} act {i}: {p} by the shaft"));
                    }
                    let off = glam::Vec2::new(p.x - to.x, p.z - to.z).length();
                    assert!(off < 0.52, "{k:?}: {p} out in the rain");
                }
                for t in m.indices.chunks(3).filter(|t| t.iter().all(|v| body::unpack_aux(rest.aux[*v as usize]).0[0] == bone::HEAD)) {
                    let [p, q, r] = [0, 1, 2].map(|j| Vec3::from(m.positions[t[j] as usize]));
                    let side = |p: Vec3, q: Vec3, r: Vec3, s: Vec3| (q - p).cross(r - p).dot(s - p).signum();
                    let through = side(p, q, r, from) != side(p, q, r, to) && side(from, to, p, q) == side(from, to, q, r) && side(from, to, q, r) == side(from, to, r, p);
                    assert!(!through, "{k:?} hood {hood_up} act {i}: the shaft goes through the head at {p}");
                }
            }
        }
    }
    println!("nearest: {} m, {}", near.0, near.1);
    assert!(near.0 > 0.015, "{} m: {}", near.0, near.1);
}

/// Nothing tears or balloons: the near mesh's edges keep their length within
/// reason in every pose (skin and cloth stretch over a bent joint, most of all
/// the seat of someone who sits on the ground, but a limb that came off or
/// turned inside out would be far off).
#[test]
fn cloth_and_skin_hold_together_in_every_pose() {
    let mut most = (0.0f32, String::new());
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
            if worst.0 > most.0 {
                most = (worst.0, format!("{key:?} {a:?}: an edge {} m longer than drawn, {:?} to {:?}, bones {:?} and {:?}", worst.0, rest.positions[worst.1], rest.positions[worst.2], body::unpack_aux(rest.aux[worst.1]), body::unpack_aux(rest.aux[worst.2])));
            }
            // Shorts and a shirt still meet: no one's middle opens.
            let (lo, hi) = if a.doing == Doing::Swim { (-1.6, 0.5) } else { (-0.75, 2.35) };
            assert!(m.positions.iter().all(|p| p[1] > lo && p[1] < hi), "{a:?}");
        }
    }
    println!("{}", most.1);
    assert!(most.0 < 0.21, "{}", most.1);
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

/// Whoever sits or lies does so on their clothes: nothing they wear hangs
/// through the seat or into the ground (tops did, by up to 7 cm), and in a
/// skirt the knees are together.
#[test]
fn a_sitters_clothes_lie_on_the_seat() {
    for k in everyone() {
        let Some((_, on)) = pose::resting(k.stance).filter(|_| !k.ride) else { continue };
        assert_eq!(on, if k.stance.seated() { BENCH_SEAT } else { 0.0 });
        let key = NearKey { base: k, extras: plain(), face: 5 };
        let act = act_of(&key, 9);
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
        if rig.skirt && k.stance != Stance::Lie {
            let knee = |s: usize| bones[bone::SIDE[s] + bone::SHIN].at(rig.side(s, bone::SHIN)).z;
            assert!(knee(1) - knee(0) < 0.16, "{k:?}: knees {:.3} apart", knee(1) - knee(0));
        }
    }
}
