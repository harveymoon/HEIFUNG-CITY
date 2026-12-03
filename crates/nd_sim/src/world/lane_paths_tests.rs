//! [r26-lanepaths] The Intersection editor's lane paths (Harvey's flag of
//! 2026-12-02) and "Footbridge all lanes".

use super::*;
use crate::junctions::CrossingUpgrade;
use crate::traffic::{LaneKind, LEFT, RIGHT, STRAIGHT};

fn flat() -> World {
    World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

/// A crossroads of two-lane-each-way streets (signals, U-turns).
fn crossroads() -> World {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 2, 2);
    w
}

/// The junction, the west arm's street and its approach index.
fn west(w: &World) -> (usize, SegmentId, usize) {
    let k = w.junction_at(Vec2::ZERO, 2.0).expect("a junction");
    let v = w.junction_view(k);
    let a = v.approaches.iter().find(|a| a.dir.x < -0.9).expect("the west arm");
    (k, a.segment, a.approach.expect("lanes arrive"))
}

/// The paths of lane `lane` of the west arm: (turn, U-turn, on).
fn paths(w: &World, lane: usize) -> Vec<(i8, bool, bool)> {
    let (_, _, ai) = west(w);
    w.traffic.net.lane_paths(ai, lane).iter().map(|p| (p.turn, p.uturn, p.on)).collect()
}

/// The exit street of the west arm's lane `lane` turning `turn`.
fn exit(w: &World, lane: usize, turn: i8, uturn: bool) -> SegmentId {
    let (_, _, ai) = west(w);
    w.traffic.net.lane_paths(ai, lane).iter().find(|p| p.turn == turn && p.uturn == uturn).expect("that path").exit
}

/// Any route from the west arm turns left at the crossroads?
fn routes_turn_left(w: &World) -> bool {
    let (from, _, _) = w.roads.nearest_where(Vec2::new(-150.0, 2.0), |s| s.is_street()).unwrap();
    let to = Vec2::new(4.0, -150.0);
    let (ts, _, _) = w.roads.nearest_where(to, |s| s.is_street()).unwrap();
    let Some((route, _, _)) = w.traffic.net.find_route(from, Vec2::new(-150.0, 4.0), ts, to) else { return false };
    let lanes = &w.traffic.net.lanes;
    route.iter().any(|&l| matches!(lanes[l as usize].kind, LaneKind::Connector { node, .. } if w.roads.node(node).pos.length() < 1.0) && lanes[l as usize].turn < 0 && !lanes[l as usize].uturn)
}

#[test]
fn the_left_lane_set_straight_only_never_gives_the_right_lane_the_left() {
    let mut w = crossroads();
    let (k, seg, ai) = west(&w);
    assert_eq!(w.traffic.net.approaches[ai].arrows, vec![LEFT, STRAIGHT | RIGHT], "the default");
    assert!(routes_turn_left(&w));
    let msg = w.set_lane_moves(k, seg, 0, STRAIGHT).expect("allowed");
    assert!(msg.contains("no one from") && msg.contains("turns left"), "{msg}");
    let ap = &w.traffic.net.approaches[ai];
    assert_eq!(ap.arrows, vec![STRAIGHT, STRAIGHT | RIGHT], "the right lane keeps its arrows: {:?}", ap.arrows);
    assert!(paths(&w, 1).iter().all(|&(t, _, on)| t >= 0 || !on), "the right lane gains no left: {:?}", paths(&w, 1));
    assert!(!routes_turn_left(&w), "nobody turns left from the west arm now");
    let v = w.junction_view(k);
    assert!(v.approaches.iter().find(|a| a.segment == seg).unwrap().no_left, "the editor shows the left banned");
    // And back: the left lane turns left again.
    let msg = w.set_lane_path(k, seg, 0, exit(&w, 0, -1, false), Some(true)).expect("allowed");
    assert!(msg.contains("again"), "{msg}");
    assert!(routes_turn_left(&w));
}

#[test]
fn a_u_turn_goes_off_while_the_left_stays() {
    let mut w = crossroads();
    let (k, seg, ai) = west(&w);
    assert!(w.traffic.net.intersections[k].signalized, "U-turns need signals");
    let back = exit(&w, 0, -1, true);
    assert_eq!(back, seg, "the U-turn is the path back into its own street");
    assert!(paths(&w, 0).contains(&(-1, true, true)) && paths(&w, 0).contains(&(-1, false, true)), "{:?}", paths(&w, 0));
    let msg = w.set_lane_path(k, seg, 0, back, Some(false)).expect("allowed");
    assert!(msg.contains("U-turn"), "{msg}");
    assert!(paths(&w, 0).contains(&(-1, true, false)) && paths(&w, 0).contains(&(-1, false, true)), "{:?}", paths(&w, 0));
    let lanes = &w.traffic.net.lanes;
    let l0 = w.traffic.net.approaches[ai].lanes[0];
    assert!(lanes[l0 as usize].next.iter().all(|&c| !lanes[c as usize].uturn || !lanes[c as usize].permitted), "no U-turn connector open");
    assert!(lanes[l0 as usize].next.iter().any(|&c| lanes[c as usize].turn < 0 && !lanes[c as usize].uturn && lanes[c as usize].permitted), "the left is open");
    assert_eq!(w.traffic.net.approaches[ai].arrows[0], LEFT);
    // It survives a save and load, and a rebuild of the roads.
    let w2 = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert!(paths(&w2, 0).contains(&(-1, true, false)) && paths(&w2, 0).contains(&(-1, false, true)), "{:?}", paths(&w2, 0));
    let mut w3 = w2;
    w3.rebuild_from_plan();
    assert!(paths(&w3, 0).contains(&(-1, true, false)), "{:?}", paths(&w3, 0));
    // The last path of a lane stays.
    let mut w = crossroads();
    let (k, seg, _) = west(&w);
    w.set_lane_path(k, seg, 0, back, Some(false)).unwrap();
    let left = exit(&w, 0, -1, false);
    assert!(w.set_lane_path(k, seg, 0, left, Some(false)).unwrap_err().contains("must go somewhere"));
}

#[test]
fn a_right_lane_left_across_a_straight_left_lane_is_refused() {
    let mut w = crossroads();
    let (k, seg, ai) = west(&w);
    w.set_lane_moves(k, seg, 0, STRAIGHT).unwrap();
    let left = exit(&w, 1, -1, false);
    let e = w.set_lane_path(k, seg, 1, left, Some(true)).unwrap_err();
    assert!(e.contains("cross") && e.contains("lane 2") && e.contains("lane 1"), "{e}");
    assert!(w.set_lane_moves(k, seg, 1, LEFT | STRAIGHT | RIGHT).is_err());
    assert_eq!(w.traffic.net.approaches[ai].arrows, vec![STRAIGHT, STRAIGHT | RIGHT], "nothing changed");
    // The left lane turning right across the right lane going straight on: refused too.
    let right = exit(&w, 0, 1, false);
    assert!(w.set_lane_path(k, seg, 0, right, Some(true)).unwrap_err().contains("cross"));
    // Arrows by the remote API keep the order as well.
    let node = w.traffic.net.approaches[ai].node;
    assert!(w.traffic.set_lane_use(seg, node, Some(vec![STRAIGHT, LEFT | STRAIGHT | RIGHT])).is_err());
    // Both lanes left: then the right lane may turn left.
    w.set_lane_moves(k, seg, 0, LEFT).unwrap();
    w.set_lane_path(k, seg, 1, left, Some(true)).expect("a double left");
}

#[test]
fn a_save_from_before_lane_paths_keeps_its_arrows() {
    let mut w = crossroads();
    let (k, seg, ai) = west(&w);
    w.set_lane_permissions(k, seg, Some(vec![LEFT | STRAIGHT, RIGHT])).unwrap();
    let text = w.to_ron().unwrap();
    assert!(!text.contains("paths:"), "an arrows rule saves no paths");
    let w2 = World::from_ron(&text).unwrap();
    assert_eq!(w2.traffic.net.approaches[ai].arrows, vec![LEFT | STRAIGHT, RIGHT]);
    assert!(w2.traffic.net.approaches[ai].paths.is_none());
}

#[test]
fn footbridge_all_lanes_in_one_step_and_back() {
    let mut w = crossroads();
    w.economy.treasury = 1.0e6;
    let k = w.junction_at(Vec2::ZERO, 2.0).unwrap();
    let n = w.junction_view(k).crossings.len();
    assert!(n >= 4, "{n} crosswalks");
    let before = w.economy.treasury;
    let msg = w.set_all_crossings(Vec2::ZERO, CrossingUpgrade::Footbridge).expect("bridged");
    let v = w.junction_view(k);
    let bridged = v.crossings.iter().filter(|c| c.upgrade == CrossingUpgrade::Footbridge).count();
    assert!(bridged >= 1, "{msg}");
    assert!((before - w.economy.treasury - bridged as f32 * CrossingUpgrade::Footbridge.cost()).abs() < 1.0, "one bill for all: {msg}");
    assert_eq!(w.walk.footbridges.len(), bridged);
    let msg = w.set_all_crossings(Vec2::ZERO, CrossingUpgrade::None).expect("back");
    assert!(w.walk.footbridges.is_empty(), "{msg}");
    assert!(w.junction_view(k).crossings.iter().all(|c| c.upgrade == CrossingUpgrade::None));
}
