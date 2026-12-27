//! [r5-stairs] Footbridge stairs fit their pavement: a straight flight
//! where the block is long, a switchback (down and back round a landing)
//! where it is shorter, a spiral tower where it is short. Walkers climb the
//! stairs' real walk line (its length and climb in the walk graph), riders
//! wheel their bikes over every point of it, and the stairs are laid again
//! for the room there is when their junction moves.

use super::*;
use crate::junctions::{CrossingUpgrade, FOOTBRIDGE_LEVEL};
use crate::walk::{CrossingKind, StairKind};

fn flat() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.economy.treasury = 1.0e7;
    w
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// The junction crosswalk at `at` over the leg towards `towards`.
fn crossing_towards(w: &World, at: Vec2, towards: Vec2) -> u32 {
    let n = w.roads.node_near(at, 1.0).expect("the junction");
    let want = (towards - at).normalize();
    w.walk
        .crossings
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == CrossingKind::Junction && c.node == Some(n))
        .max_by(|a, b| (a.1.mid - at).normalize().dot(want).total_cmp(&(b.1.mid - at).normalize().dot(want)))
        .map(|(k, _)| k as u32)
        .expect("a crosswalk on that leg")
}

/// A long street along x with side streets at x = 0 and x = `block`; a
/// footbridge at the x = 0 junction over the leg towards the other.
fn bridged_block(block: f32) -> World {
    let mut w = flat();
    w.add_road(&[v(-200.0, 0.0), v(200.0, 0.0)], 1, 1);
    w.add_road(&[v(0.0, -120.0), v(0.0, 120.0)], 1, 1);
    w.add_road(&[v(block, -120.0), v(block, 120.0)], 1, 1);
    let k = crossing_towards(&w, Vec2::ZERO, v(block, 0.0));
    w.set_crossing_upgrade(k, CrossingUpgrade::Footbridge).unwrap();
    assert_eq!(w.walk.footbridges.len(), 1);
    w
}

/// The walk graph's stairs are their walk line: a node at every point, at
/// its level, each piece as long as the walk along its slope.
fn stairs_walk_their_line(w: &World) {
    for f in &w.walk.footbridges {
        for (i, st) in f.stairs.iter().enumerate() {
            if f.joined[i] {
                continue;
            }
            assert_eq!(st.path[0].0, f.top[i]);
            assert_eq!(st.foot(), Some(f.foot[i]));
            assert!((st.path[0].1 - FOOTBRIDGE_LEVEL).abs() < 1e-4 && st.path.last().unwrap().1 == 0.0);
            let mut walked = 0.0;
            for p in st.path.windows(2) {
                assert!(p[1].1 <= p[0].1 + 1e-4, "always down from the top");
                let a = w.walk.nodes.iter().position(|n| n.pos == p[0].0 && (n.level - p[0].1).abs() < 1e-4).expect("a node at every point") as u32;
                let b = w.walk.nodes.iter().position(|n| n.pos == p[1].0 && (n.level - p[1].1).abs() < 1e-4).expect("a node at every point") as u32;
                let e = w.walk.adj[a as usize].iter().find(|e| e.to == b).expect("joined in order");
                assert!(e.raised);
                walked += e.len;
            }
            assert!((walked - st.walk_length()).abs() < 0.05, "the walk graph walks the stair's length: {walked} vs {}", st.walk_length());
            // Never shorter than the climb at the flights' grade.
            assert!(walked >= FOOTBRIDGE_LEVEL / crate::walk::STAIR_GRADE * 0.95, "{:?}: {walked} m", st.kind);
            for &(q, _) in &st.path {
                assert!(!w.in_carriageway(q), "{:?} out in the road at {q}", st.kind);
            }
        }
    }
}

#[test]
fn stairs_fit_the_pavement_they_have() {
    for (block, want) in [(120.0, StairKind::Straight), (31.0, StairKind::Switchback), (26.0, StairKind::Spiral)] {
        let w = bridged_block(block);
        let f = &w.walk.footbridges[0];
        assert_eq!([f.stairs[0].kind, f.stairs[1].kind], [want; 2], "a {block} m block");
        stairs_walk_their_line(&w);
        // All of it on the pavement between the junctions.
        for st in &f.stairs {
            for &(q, _) in &st.path {
                assert!(q.x > 0.0 && q.x < block, "{want:?} stands off its block at {q}");
            }
        }
        // Walkers cross by it.
        let c = &w.walk.crossings[f.crossing as usize];
        let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
        let (path, nodes) = w.walk.route(a + v(2.0, 0.0), b + v(2.0, 0.0)).expect("a way over");
        assert!(nodes.iter().any(|&n| w.walk.nodes[n as usize].level >= FOOTBRIDGE_LEVEL - 0.01), "over the bridge: {path:?}");
        let up = nodes.iter().filter(|&&n| w.walk.nodes[n as usize].level > 0.0).count();
        let points = f.stairs.iter().map(|s| s.path.len()).sum::<usize>();
        assert!(up + 2 >= points, "up every point of the stairs ({up} of {points})");
    }
}

/// [r39-roads] (PT31-5) A junction as Harvey's at Cinder Circus was left by
/// their edits: an arm leaving a wide street at a sharp angle, its first
/// piece only ten meters long. The crossing over it lies on the next piece, clear of
/// the wide street ([r47-cross]; it ended on the asphalt), and the footbridge stands there,
/// every point of it off the lanes.
#[test]
fn a_footbridge_stands_clear_of_the_lanes_at_a_cut_up_junction() {
    let mut w = flat();
    w.add_road(&[v(-200.0, 0.0), v(0.0, 0.0), v(200.0, 0.0)], 2, 2);
    let arm = Vec2::from_angle(40f32.to_radians());
    w.add_road(&[v(0.0, 0.0), arm * 10.0, arm * 120.0], 2, 2);
    let k = crossing_towards(&w, Vec2::ZERO, arm * 10.0);
    let c = w.walk.crossings[k as usize].clone();
    assert!(w.roads.segment(c.segment).alive && c.segment != c.arm && c.mid.length() > 20.0, "the crossing is on the short piece: {:?}", c.mid);
    w.set_crossing_upgrade(k, CrossingUpgrade::Footbridge).unwrap();
    let f = &w.walk.footbridges[0];
    let in_lanes = |p: Vec2| {
        w.roads.alive_segments().any(|(sid, s)| {
            let (a, b) = w.roads.segment_points(sid);
            crate::geom::project_on_segment(p, a, b).1.distance(p) < s.half_width()
        })
    };
    let ends = [c.a, c.b].map(|k| w.walk.nodes[k as usize].pos);
    for q in ends.into_iter().chain(f.top).chain(f.stairs.iter().flat_map(|s| s.path.iter().map(|p| p.0))) {
        assert!(!in_lanes(q), "{q} stands in the lanes");
    }
    stairs_walk_their_line(&w);
}

/// A spiral's walk is longer than a straight flight (round and round),
/// a switchback's a little longer for its landing; both take far less of
/// the pavement.
#[test]
fn compact_stairs_take_less_pavement_and_walk_further() {
    let length = |block: f32| {
        let w = bridged_block(block);
        let f = &w.walk.footbridges[0];
        let st = &f.stairs[0];
        let reach = st.path.iter().map(|p| (p.0 - f.top[0]).dot(st.along)).fold(0.0f32, f32::max);
        (st.kind, st.walk_length(), reach)
    };
    let (k0, straight, r0) = length(120.0);
    let (k1, switchback, r1) = length(31.0);
    let (k2, spiral, r2) = length(26.0);
    assert_eq!((k0, k1, k2), (StairKind::Straight, StairKind::Switchback, StairKind::Spiral));
    assert!(switchback > straight && spiral > straight, "walks: straight {straight:.1}, switchback {switchback:.1}, spiral {spiral:.1}");
    assert!(r1 < r0 * 0.8 && r2 < r1, "reach along the pavement: {r0:.1}, {r1:.1}, {r2:.1}");
}

/// Riders wheel their bikes up the stairs and over: a cyclist's route over
/// the bridge passes every point of a spiral, and every leg of it on the
/// stairs is walked (`wheeling_bike`), so no rider is drawn climbing in the
/// air beside it.
#[test]
fn riders_wheel_their_bikes_round_a_spiral() {
    let w = bridged_block(26.0);
    let f = w.walk.footbridges[0].clone();
    assert_eq!(f.stairs[0].kind, StairKind::Spiral);
    let over = f.over_from(0);
    assert_eq!(over.len(), f.stairs[0].path.len() + f.stairs[1].path.len());
    assert_eq!(over[0], f.foot[0]);
    assert_eq!(*over.last().unwrap(), f.foot[1]);
    for leg in over.windows(2) {
        assert!(w.leg_raised(leg[0], leg[1]), "a leg on the stairs not raised: {leg:?}");
        let mid = (leg[0] + leg[1]) * 0.5;
        assert!(w.walk.level_on_leg(leg[0], leg[1], mid) > 0.0);
    }
}

/// The stairs belong to their junction's crossing: moved so the block is
/// long, the spiral is laid again as a straight flight; moved back, a
/// spiral again.
#[test]
fn stairs_refit_when_the_junction_moves() {
    let mut w = bridged_block(26.0);
    assert_eq!(w.walk.footbridges[0].stairs[0].kind, StairKind::Spiral);
    let drag = |w: &mut World, from: Vec2, to: Vec2| {
        let plan = w.effective_plan().clone();
        let j = w.joint_at(&plan, from, 8.0).expect("the junction");
        w.set_gestures(w.hold(&j).moved(to), true);
        w.try_implement().expect("implemented");
    };
    drag(&mut w, Vec2::ZERO, v(-100.0, 0.0));
    assert_eq!(w.walk.footbridges.len(), 1, "the bridge went with its junction");
    let f = &w.walk.footbridges[0];
    assert!(w.walk.crossings[f.crossing as usize].node == w.roads.node_near(v(-100.0, 0.0), 0.5));
    assert_eq!(f.stairs.clone().map(|s| s.kind), [StairKind::Straight; 2], "a long block now");
    stairs_walk_their_line(&w);
    drag(&mut w, v(-100.0, 0.0), Vec2::ZERO);
    assert_eq!(w.walk.footbridges[0].stairs.clone().map(|s| s.kind), [StairKind::Spiral; 2]);
    stairs_walk_their_line(&w);
}

/// Two footbridges facing each other along a block share its pavement:
/// the second one's stairs fit in what the first leaves.
#[test]
fn two_bridges_on_one_block_share_its_pavement() {
    let mut w = bridged_block(40.0);
    let k = crossing_towards(&w, v(40.0, 0.0), Vec2::ZERO);
    w.set_crossing_upgrade(k, CrossingUpgrade::Footbridge).expect("room for a second, with compact stairs");
    assert_eq!(w.walk.footbridges.len(), 2);
    stairs_walk_their_line(&w);
    let kinds: Vec<StairKind> = w.walk.footbridges.iter().map(|f| f.stairs[0].kind).collect();
    assert!(kinds.iter().any(|k| *k != StairKind::Straight), "{kinds:?}");
    // No stair stands in another's way.
    let (a, b) = (&w.walk.footbridges[0], &w.walk.footbridges[1]);
    for sa in &a.stairs {
        for sb in &b.stairs {
            for p in &sa.path {
                for q in &sb.path {
                    assert!(p.0.distance(q.0) > 1.5 || (p.0 - q.0).dot(sa.out).abs() > 3.0, "stairs overlap at {} / {}", p.0, q.0);
                }
            }
        }
    }
}


/// [r19-photo] A straight flight is drawn from the deck's edge: a walker on
/// its leg keeps the deck's level for the deck's half width past the top
/// node, then goes down evenly to the foot.
#[test]
fn walkers_keep_the_deck_level_to_a_straight_flight_head() {
    let w = bridged_block(160.0);
    let f = &w.walk.footbridges[0];
    let Some(i) = (0..2).find(|&i| f.stairs[i].kind == StairKind::Straight) else { panic!("a straight flight on a long block") };
    let (top, foot) = (f.top[i], f.foot[i]);
    let level = |p: Vec2| w.walk.level_on_leg(top, foot, p);
    let along = (foot - top).normalize();
    assert!((level(top) - FOOTBRIDGE_LEVEL).abs() < 1e-3);
    assert!((level(top + along * (crate::walk::STRAIGHT_HEAD - 0.05)) - FOOTBRIDGE_LEVEL).abs() < 1e-3, "still on the deck");
    assert!(level(foot).abs() < 1e-3);
    let mid = top + along * ((crate::walk::STRAIGHT_HEAD + top.distance(foot)) * 0.5);
    assert!((level(mid) - FOOTBRIDGE_LEVEL * 0.5).abs() < 0.05, "half way down the flight: {}", level(mid));
    // The other way along the leg gives the same.
    assert!((w.walk.level_on_leg(foot, top, mid) - level(mid)).abs() < 1e-4);
}

/// [r45-crowd] A junction's corner, the stairs of a footbridge past it and
/// the sidewalk around them are as high as the street beside them, on a slope
/// too. (They were as high as the junction's middle: people walked a meter
/// over the sidewalk.)
#[test]
fn the_sidewalk_by_the_stairs_is_as_high_as_its_street() {
    use super::hillside_tests::{dry_spot, hilly_world, plane};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.1);
    w.add_road(&[at - v(0.0, 200.0), at + v(0.0, 200.0)], 1, 1);
    w.add_road(&[at - v(120.0, 0.0), at + v(120.0, 0.0)], 1, 1);
    let k = crossing_towards(&w, at, at - v(0.0, 60.0));
    w.set_crossing_upgrade(k, CrossingUpgrade::Footbridge).unwrap();
    let (mut looked, mut around) = (0, 0);
    for side in [-1.0, 1.0] {
        let ends = [at + v(6.0 * side, 9.0), at + v(6.0 * side, -45.0)];
        for (from, to) in [(ends[0], ends[1]), (ends[1], ends[0])] {
            let (way, nodes) = w.walk.route(from, to).expect("a way down the street");
            for leg in 1..way.len() {
                if nodes[leg - 1..=leg].iter().any(|&n| w.walk.nodes[n as usize].level > 0.0) {
                    continue;
                }
                around += w.walk.footbridges[0].foot.iter().any(|f| f.distance(way[leg]) < 4.0) as usize;
                for i in 0..=10 {
                    let p = way[leg - 1].lerp(way[leg], i as f32 / 10.0);
                    let z = |f: super::person_level::Footing| f.height().unwrap_or(w.ground_height(p) + f.top);
                    let (feet, floor) = (z(w.footing_on(TravelMode::Walk, &way, leg, p)), z(w.ground_footing(p)));
                    assert!((feet - floor).abs() < 0.1, "{:.2} m off the sidewalk at {}", feet - floor, p - at);
                    looked += 1;
                }
            }
        }
    }
    assert!(looked > 100 && around >= 2, "{looked} places, {around} by the stairs");
}

/// [r45-crowd] The sidewalk goes around the lower steps of a footbridge's
/// stairs, and so does the way back from their foot to the crossing: nobody
/// walks through the steps.
#[test]
fn the_sidewalk_goes_around_the_stairs() {
    let mut kinds: Vec<StairKind> = Vec::new();
    for block in [26.0, 30.0, 31.0, 32.0, 34.0, 44.0, 60.0, 160.0] {
        let w = bridged_block(block);
        let f = &w.walk.footbridges[0];
        let c = &w.walk.crossings[f.crossing as usize];
        for i in 0..2 {
            let st = &f.stairs[i];
            kinds.push(st.kind);
            let (from, to, half) = st.footprint().expect("steps on the sidewalk");
            let end = [c.a, c.b].into_iter().min_by(|&a, &b| w.walk.nodes[a as usize].pos.distance(f.top[i]).total_cmp(&w.walk.nodes[b as usize].pos.distance(f.top[i]))).unwrap();
            let past = w.walk.nearest(f.foot[i] + st.along * 6.0, 8.0).expect("sidewalk past the foot");
            for (a, b) in [(end, past), (past, end), (end, f.nodes[i]), (f.nodes[i], end)] {
                let way = w.walk.route_nodes(a, b).expect("a way along the sidewalk");
                for leg in way.windows(2) {
                    let (p, q) = (&w.walk.nodes[leg[0] as usize], &w.walk.nodes[leg[1] as usize]);
                    if p.level > 0.0 || q.level > 0.0 {
                        continue;
                    }
                    for k in 0..=20 {
                        let at = p.pos.lerp(q.pos, k as f32 / 20.0);
                        let on = if st.kind == StairKind::Spiral { st.center } else { crate::geom::project_on_segment(at, from, to).1 };
                        assert!(at.distance(f.foot[i]) < 1.25 || at.distance(on) > half + 0.02, "block {block}, {:?}: through the steps at {at}, {:.2} m from their middle", st.kind, at.distance(on));
                    }
                }
            }
        }
    }
    for k in [StairKind::Straight, StairKind::Switchback, StairKind::Spiral] {
        assert!(kinds.contains(&k), "{k:?} not looked at: {kinds:?}");
    }
}
