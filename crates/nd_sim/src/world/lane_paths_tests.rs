//! [r26-lanepaths] The Intersection editor's lane paths (Harvey's flag of
//! 2026-12-02) and "Footbridge all lanes".

use super::*;
use crate::world::test_util::TestCity;
use crate::junctions::CrossingUpgrade;
use crate::traffic::{LaneKind, LEFT, RIGHT, STRAIGHT};

/// A crossroads of two-lane-each-way streets (signals, U-turns).
fn crossroads() -> World {
    let mut w = TestCity::flat().quiet().build();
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
    assert!(w.traffic.set_lane_use(&w.roads, seg, node, Some(vec![STRAIGHT, LEFT | STRAIGHT | RIGHT])).is_err());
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

/// (Review of r26) A left ban set on the junction survives the street's
/// lanes being set by paths and then handed back to the automatic arrows.
#[test]
fn a_left_ban_outlives_paths_and_automatic_arrows() {
    let mut w = crossroads();
    let (k, seg, ai) = west(&w);
    let node = w.traffic.net.approaches[ai].node;
    let mut rule = w.junction_view(k).rule.clone();
    rule.set_left_forbidden(crate::traffic::exit_dir(&w.roads, seg, node), true);
    w.set_junction_rule(rule).unwrap();
    assert!(!routes_turn_left(&w), "lefts banned");
    // Paths on the right lane (no lefts anywhere).
    w.set_lane_moves(k, seg, 1, STRAIGHT).expect("allowed");
    assert!(w.traffic.net.approaches[ai].paths.is_some());
    assert!(!routes_turn_left(&w));
    // "Automatic arrows for this street".
    w.set_lane_permissions(k, seg, None).unwrap();
    assert!(w.traffic.net.approaches[ai].arrows.iter().all(|&a| a & LEFT == 0), "{:?}", w.traffic.net.approaches[ai].arrows);
    assert!(!routes_turn_left(&w), "the ban the player set is still there");
    let dir = crate::traffic::exit_dir(&w.roads, seg, node);
    assert!(w.junction_view(k).rule.left_forbidden(dir));
    w.rebuild_from_plan();
    assert!(!routes_turn_left(&w), "and after a rebuild");
    // Giving a lane its left path back lifts the ban (the player asked).
    let mut w = crossroads();
    let (k, seg, _) = west(&w);
    let mut rule = w.junction_view(k).rule.clone();
    rule.set_left_forbidden(dir, true);
    w.set_junction_rule(rule).unwrap();
    let left = exit(&w, 0, -1, false);
    w.set_lane_path(k, seg, 0, left, Some(true)).expect("allowed");
    assert!(routes_turn_left(&w));
    assert!(!w.junction_view(k).rule.left_forbidden(dir));
}

/// (Review of r26) A street added at a junction whose approach is set by
/// paths: the paths go (automatic again, the player told), so the new
/// street is not banned from that approach unasked.
#[test]
fn a_new_arm_at_a_junction_set_by_paths_drops_them_and_says_so() {
    let mut w = TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -300.0)], 2, 2);
    let (k, seg, ai) = west(&w);
    w.set_lane_moves(k, seg, 1, STRAIGHT).expect("allowed");
    assert!(w.traffic.net.approaches[ai].paths.is_some());
    w.events.clear();
    w.add_road(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 300.0)], 2, 2);
    let (_, _, ai) = west(&w);
    assert!(w.traffic.net.approaches[ai].paths.is_none(), "the paths no longer fit");
    assert!(w.traffic.lanes_set() == 0);
    assert!(w.events.iter().any(|e| matches!(e, SimEvent::LanePathsDropped { why, .. } if why.contains("exits"))), "the player is told");
    // Every exit is reached from the west arm again.
    let ap = &w.traffic.net.approaches[ai];
    let n = w.traffic.net.approach_exits(ai).iter().filter(|e| !e.1).count();
    let reached = w.traffic.net.approach_exits(ai).iter().filter(|e| !e.1).filter(|e| ap.lanes.iter().any(|&l| w.traffic.net.lanes[l as usize].next.iter().any(|&c| w.traffic.net.lanes[c as usize].permitted && w.traffic.net.exit_segment(c) == Some(e.0)))).count();
    assert_eq!((n, reached), (3, 3));
    // A rebuild that changes nothing keeps paths.
    let (k, seg, ai) = west(&w);
    w.set_lane_moves(k, seg, 1, STRAIGHT).expect("allowed");
    w.rebuild_from_plan();
    let (_, _, ai2) = west(&w);
    assert!(w.traffic.net.approaches[ai2].paths.is_some(), "{ai} {ai2}");
}

/// (Review of r26) "Footbridge all lanes" is one undo step, money and
/// all; and the money is checked after the crossings left out.
#[test]
fn footbridge_all_lanes_undoes_in_one_step_and_charges_only_what_is_built() {
    let mut w = crossroads();
    let each = CrossingUpgrade::Footbridge.cost();
    w.economy.treasury = 1.0e6;
    let k = w.junction_at(Vec2::ZERO, 2.0).unwrap();
    let before = w.economy.treasury;
    w.set_all_crossings(Vec2::ZERO, CrossingUpgrade::Footbridge).expect("bridged");
    assert!(!w.walk.footbridges.is_empty());
    let msg = w.undo_all_crossings().expect("undone");
    assert!(w.walk.footbridges.is_empty(), "{msg}");
    assert!(w.junction_view(k).crossings.iter().all(|c| c.upgrade == CrossingUpgrade::None));
    assert!((w.economy.treasury - before).abs() < 1.0, "refunded: {msg}");
    assert!(w.undo_all_crossings().is_err(), "one step");
    // Money for one and a half: one is built, the message says why not more.
    w.economy.treasury = 1.5 * each;
    let msg = w.set_all_crossings(Vec2::ZERO, CrossingUpgrade::Footbridge).expect("one built");
    assert_eq!(w.walk.footbridges.len(), 1, "{msg}");
    assert!(msg.contains("not enough money"), "{msg}");
    assert!((w.economy.treasury - 0.5 * each).abs() < 1.0);
    // A plan step after it is the newest: undo is the plan's then.
    w.add_road(&[Vec2::new(-300.0, 100.0), Vec2::new(-200.0, 100.0)], 1, 1);
    assert!(w.crossings_undo_at().is_none());
}

/// [r38-traffic] (refactor Step 8.6) A save from before the one store: the
/// lane rules kept apart (with their place, or only the ids they were made
/// on) join the settings of their junction, and none is lost.
#[test]
fn an_older_saves_lane_rules_join_their_junctions_settings() {
    let mut w = TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 2, 2);
    let net = &w.traffic.net;
    let node = net.approaches[west(&w).2].node;
    let arm = |dir: Vec2| net.approaches.iter().find(|a| a.node == node && w.roads.away_dir(a.segment, node).dot(dir) > 0.9).map(|a| a.segment.0).expect("an arm");
    let (west_arm, north_arm) = (arm(Vec2::NEG_X), arm(Vec2::Y));
    w.version = 24;
    let text = w.to_ron().unwrap();
    assert_eq!(text.matches("junctions: [],").count(), 1);
    let old = text.replace(
        "junctions: [],",
        &format!(
            "lane_use: [(segment: ({west_arm}), node: ({0}), arrows: [1, 6], at: Some((0.0, 0.0)), away: Some((-1.0, 0.0))), (segment: ({north_arm}), node: ({0}), arrows: [3, 6])], junction_rules: [(at: (0.0, 0.0), signal: Signals, no_left: [(1.0, 0.0)])],",
            node.0
        ),
    );
    let back = World::from_ron(&old).expect("loads");
    assert_eq!((back.traffic.junctions.len(), back.traffic.lanes_set()), (1, 2), "{:?}", back.traffic.junctions);
    let j = &back.traffic.junctions[0];
    assert_eq!((j.signal, j.no_left.len()), (crate::junctions::SignalMode::Signals, 1));
    let arrows = |w: &World, d: Vec2| w.traffic.net.approaches.iter().find(|a| w.roads.node(a.node).pos.length() < 1.0 && w.roads.away_dir(a.segment, a.node).dot(d) > 0.9).map(|a| (a.fixed, a.arrows.clone())).unwrap();
    assert_eq!(arrows(&back, Vec2::NEG_X), (true, vec![1, 6]));
    assert_eq!(arrows(&back, Vec2::Y), (true, vec![3, 6]));
    // And through a save of today's.
    let again = World::from_ron(&back.to_ron().unwrap()).unwrap();
    assert_eq!(again.traffic.junctions, back.traffic.junctions);
}

/// [r38-traffic] The editor's left bans are what the lanes do: a left taken
/// away path by path shows as banned, another setting of the junction
/// leaves it so, and allowing lefts gives it back (the switch did nothing:
/// the junction's own list never said it was closed).
#[test]
fn a_left_closed_by_paths_is_a_left_ban_the_switch_can_lift() {
    let mut w = TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 2, 2);
    let (k, seg, _) = west(&w);
    w.set_lane_moves(k, seg, 0, STRAIGHT).expect("allowed");
    let closed = |w: &World| {
        let v = w.junction_view(west(w).0);
        let a = v.approaches.iter().find(|a| a.segment == seg).unwrap().clone();
        (a.no_left, v.rule.left_forbidden(a.dir))
    };
    assert_eq!(closed(&w), (true, true));
    let mut rule = w.junction_view(k).rule;
    rule.arrow_seconds = 9.0;
    w.set_junction_rule(rule).unwrap();
    assert_eq!(closed(&w), (true, true), "another setting leaves it");
    let at = w.roads.node(w.traffic.net.intersections[k].node).pos;
    assert!(w.traffic.junction_rule(at).unwrap().no_left.is_empty(), "the paths hold it, not a second list");
    let mut rule = w.junction_view(k).rule;
    for d in rule.no_left.clone() {
        rule.set_left_forbidden(d, false);
    }
    w.set_junction_rule(rule).unwrap();
    assert_eq!(closed(&w), (false, false), "lefts allowed again");
}

/// [r38-traffic] A T-junction on a two-lane-each-way avenue: the arm with no
/// street to its left offers only the U-turn, which is no left: the editor
/// shows no ban there (and no switch for one).
#[test]
fn an_arm_with_no_street_to_its_left_shows_no_left_ban() {
    let mut w = TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 300.0)], 2, 2);
    let (k, _, ai) = west(&w);
    let exits = w.traffic.net.approach_exits(ai);
    assert!(exits.iter().any(|e| e.1), "the avenue's U-turn: {exits:?}");
    assert!(exits.iter().all(|e| e.1 || e.2 >= 0), "no street to the left: {exits:?}");
    let v = w.junction_view(k);
    assert!(v.approaches.iter().all(|a| !a.no_left), "nobody banned a left");
    let arm = |x: f32| v.approaches.iter().find(|a| a.dir.x * x > 0.9).unwrap();
    assert!(!arm(-1.0).left_possible && arm(1.0).left_possible, "only the other arm has a left to ban");
    // A real ban still shows.
    let mut rule = v.rule.clone();
    rule.set_left_forbidden(arm(1.0).dir, true);
    w.set_junction_rule(rule).unwrap();
    let banned: Vec<bool> = w.junction_view(k).approaches.iter().map(|a| a.no_left).collect();
    assert_eq!(banned.iter().filter(|b| **b).count(), 1);
}
