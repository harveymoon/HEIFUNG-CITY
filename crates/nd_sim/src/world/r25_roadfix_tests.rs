//! [r25-roadfix] Harvey's Cinder Circus junction (island city, day 108) and
//! the junction review of 2026-12-01 (`docs/review/junction_editing_review_2026-12-01.md`):
//! riders over footbridges are not in the road (A1), Bulldoze takes a piece
//! of road, never the whole road by surprise (A2), small moves of a road
//! stay local (A5), and a point can be put into a road (insert point).

use super::*;
use crate::citizens::TravelMode;
use crate::junctions::CrossingUpgrade;
use crate::walk::CrossingKind;
use crate::world::test_util::run;

fn flat() -> World {
    World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

fn node_at(w: &World, p: Vec2) -> NodeId {
    w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0).map(|i| NodeId(i as u32)).expect("a road node there")
}

/// A junction of two avenues with a footbridge over each of its four
/// crosswalks: they join at the corners into a ring of decks.
fn ring_of_decks() -> World {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 2, 2);
    w.economy.treasury = 1.0e7;
    let k = w.junction_at(Vec2::ZERO, 2.0).expect("a junction");
    let arms: Vec<u32> = w.junction_view(k).crossings.iter().map(|c| c.index).collect();
    for &cr in &arms {
        w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
        run(&mut w, 1);
    }
    assert_eq!(w.walk.footbridge_links.len(), 4, "a ring of decks");
    w
}

/// Someone to ride: a citizen of a few homes off to the side.
fn rider(w: &mut World) -> CitizenId {
    if w.citizens.is_empty() {
        super::bridge_riders_tests::people(w);
    }
    w.citizens.keys().next().unwrap()
}

/// (A1) A ride fitted to the footbridges again part way along (as after a
/// load, a new bridge or any change to the walk graph: `step_rider` fits
/// the rest of the ride from where the rider is) is not spliced again.
/// Round a ring of decks the walkers' way does not pass the tops of the
/// bridge it replaces, so the ride was taken over that bridge again each
/// time: Harvey's riders at Cinder Circus went round three times, crossing
/// the street at grade between.
#[test]
fn a_ride_over_a_ring_of_decks_is_not_spliced_again_part_way_along() {
    let w = ring_of_decks();
    for f in w.walk.footbridges.iter().filter(|f| f.joined.iter().any(|j| *j)) {
        let c = &w.walk.crossings[f.crossing as usize];
        let (s0, s1) = w.roads.segment_points(c.segment);
        let across = (s1 - s0).normalize_or_zero().perp();
        let (from, to) = (c.mid + across * 25.0, c.mid - across * 25.0);
        let mut path = vec![from, to];
        w.bike_over_footbridges(&mut path);
        assert!(path.iter().any(|&p| w.walk.level_at_node(p) > 0.0), "up on the decks: {path:?}");
        // From each leg's middle on, as `step_rider` fits the rest; on a
        // leg of the walkers' way, from that leg's start.
        for k in 1..path.len() {
            let start = if w.leg_on_walk_graph(path[k - 1], path[k]) { path[k - 1] } else { path[k - 1].lerp(path[k], 0.5) };
            let mut rest: Vec<Vec2> = std::iter::once(start).chain(path[k..].iter().copied()).collect();
            let before = rest.clone();
            w.bike_over_footbridges(&mut rest);
            assert_eq!(rest, before, "fitted again from leg {k} of {path:?}");
        }
    }
}

/// (A1) A rider on the walkers' way round a footbridge (a leg of the walk
/// graph) claims no closed crossing under it: drivers there have nobody to
/// brake for.
#[test]
fn a_rider_on_the_walkers_way_claims_no_closed_crossing() {
    let mut w = ring_of_decks();
    let closed: Vec<u32> = w.walk.crossings.iter().enumerate().filter(|(_, c)| c.closed && c.mid.length() < 20.0).map(|(i, _)| i as u32).collect();
    assert!(!closed.is_empty());
    // Straight over a closed crossing at grade, from one of its kerb ends
    // (a walk node) to the other: a pavement edge cutting over a short
    // street, as at Cinder Circus.
    let c = &w.walk.crossings[closed[0] as usize];
    let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
    assert!(w.leg_on_walk_graph(a, b));
    let id = rider(&mut w);
    let mut feet = w.feet_begin();
    let mut r = crate::pedestrians::Rider::default();
    let dir = (b - a).normalize();
    let pos = a + dir * 0.5;
    let _ = w.rider_stop_for_tests(id, &mut r, pos, dir, a.distance(b), (a, b), &mut feet);
    assert!(feet.occupied.iter().all(|(cr, _)| !closed.contains(cr)), "claimed a closed crossing: {:?}", feet.occupied);
    // The same leg ridden off the walk graph (a bike's own line along the
    // road, a step aside) is in the road, and is still seen there.
    let mut feet = w.feet_begin();
    let side = dir.perp() * 0.3;
    let _ = w.rider_stop_for_tests(id, &mut r, pos + side, dir, a.distance(b), (a + side, b + side), &mut feet);
    assert!(feet.occupied.iter().any(|(cr, _)| *cr == closed[0]), "off the walk graph, out in the road: {:?}", feet.occupied);
}

/// (A1) A cyclist who came over a footbridge and down its stairs still
/// counts at the ground crossing further on that they really ride over:
/// drivers there give way to them.
#[test]
fn a_rider_down_from_a_footbridge_still_counts_at_the_next_zebra() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(-300.0, -70.0), Vec2::new(300.0, -70.0)], 2, 2);
    w.add_path(&[Vec2::new(0.0, 120.0), Vec2::new(0.0, 0.0)]);
    w.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -70.0)]);
    w.add_path(&[Vec2::new(0.0, -70.0), Vec2::new(0.0, -160.0)]);
    let zebra = |w: &World, y: f32| w.walk.crossings.iter().position(|c| c.kind == CrossingKind::Zebra && c.mid.distance(Vec2::new(0.0, y)) < 3.0).expect("the path's zebra") as u32;
    let (bridged, ground) = (zebra(&w, 0.0), zebra(&w, -70.0));
    w.economy.treasury = 1.0e6;
    w.set_crossing_upgrade(bridged, CrossingUpgrade::Footbridge).unwrap();
    run(&mut w, 1);
    let id = rider(&mut w);
    let nodes = w.roads.foot_path(node_at(&w, Vec2::new(0.0, 120.0)), node_at(&w, Vec2::new(0.0, -160.0))).expect("a way along the path");
    let mut path = w.route_path(&nodes, TravelMode::Bike);
    w.bike_over_footbridges(&mut path);
    assert!(path.iter().any(|&p| w.walk.level_at_node(p) > 0.0), "over the bridge: {path:?}");
    // Ride it leg by leg as `step_rider` checks crossings, and collect what
    // the rider claims.
    let mut claimed = std::collections::BTreeSet::new();
    let mut r = crate::pedestrians::Rider::default();
    for leg in path.windows(2) {
        let (from, to) = (leg[0], leg[1]);
        if w.leg_raised(from, to) || from.distance(to) < 1e-3 {
            continue;
        }
        let dir = (to - from).normalize();
        let mut t = 0.0;
        while t < from.distance(to) {
            let mut feet = w.feet_begin();
            let _ = w.rider_stop_for_tests(id, &mut r, from + dir * t, dir, (from.distance(to) - t).min(12.0), (from, to), &mut feet);
            claimed.extend(feet.occupied.iter().map(|x| x.0));
            t += 1.0;
        }
    }
    assert!(claimed.contains(&ground), "the zebra ridden over at grade counts: {claimed:?}");
    assert!(!claimed.contains(&bridged), "the bridged one does not: {claimed:?}");
}

/// An avenue along y = 0 from x = -300 to 300 with two streets across it,
/// at x = 0 and x = 150: (world, avenue, the street at 0).
fn avenue_with_two_junctions() -> (World, GestureId, GestureId) {
    let mut w = flat();
    let avenue = w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    let cross = w.add_road(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
    w.add_road(&[Vec2::new(150.0, -200.0), Vec2::new(150.0, 200.0)], 1, 1);
    (w, avenue, cross)
}

/// (A2) Every built piece knows the road it was laid for, a split piece
/// too, and an older network (none known) learns it on load.
#[test]
fn built_pieces_know_their_road_and_an_old_network_learns_it() {
    let (mut w, avenue, cross) = avenue_with_two_junctions();
    let way = |w: &World, p: Vec2| w.roads.alive_segments().find(|(sid, _)| {
        let (a, b) = w.roads.segment_points(*sid);
        crate::geom::project_on_segment(p, a, b).1.distance(p) < 0.5
    }).and_then(|(_, s)| s.way);
    // The avenue was split by both streets after it was laid.
    for x in [-150.0, 75.0, 250.0] {
        assert_eq!(way(&w, Vec2::new(x, 0.0)), Some(avenue.0), "the avenue's piece at x {x}");
    }
    assert_eq!(way(&w, Vec2::new(0.0, 100.0)), Some(cross.0));
    let before: Vec<Option<u64>> = w.roads.segments.iter().map(|s| s.way).collect();
    for s in w.roads.segments.iter_mut() {
        s.way = None;
    }
    w.fill_road_ways();
    let after: Vec<Option<u64>> = w.roads.segments.iter().map(|s| s.way).collect();
    for (i, s) in w.roads.segments.iter().enumerate() {
        if s.alive {
            assert_eq!(after[i], before[i], "piece {i}");
        }
    }
    // A save round trip keeps it.
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(way(&back, Vec2::new(75.0, 0.0)), Some(avenue.0));
}

/// (A2) A Bulldoze click takes the piece of the road it is on between the
/// junctions either side, whatever other way's piece lies under the
/// pointer; inside a junction, the stretch between this road's junctions
/// either side of it; never the whole road unless it has no junction.
#[test]
fn bulldoze_takes_the_roads_own_piece_and_never_the_whole_road_by_surprise() {
    let (w, avenue, cross) = avenue_with_two_junctions();
    let street_piece = w.roads.nearest_where(Vec2::new(0.0, 30.0), |s| s.way == Some(cross.0)).map(|x| x.0);
    // On the avenue between the streets, with the cross street's piece
    // given as the one under the pointer (a ramp passing over picks so).
    let span = w.road_piece_span(avenue, street_piece, Vec2::new(75.0, 2.0)).unwrap();
    assert!((span.0 - 300.0).abs() < 1.0 && (span.1 - 450.0).abs() < 1.0, "the piece between the streets: {span:?}");
    assert!(!w.road_piece_whole(avenue, span));
    // No piece under the pointer, right in the junction at x = 0: from the
    // avenue's start to the next junction.
    let span = w.road_piece_span(avenue, None, Vec2::new(0.0, 0.0)).unwrap();
    assert!(span.0.abs() < 1.0 && (span.1 - 450.0).abs() < 1.0, "junction to junction either side: {span:?}");
    assert!(!w.road_piece_whole(avenue, span));
    // A road with no junction along it goes whole: the tools ask first.
    let mut w = w;
    let lone = w.add_road(&[Vec2::new(-300.0, 400.0), Vec2::new(300.0, 400.0)], 1, 1);
    let span = w.road_piece_span(lone, None, Vec2::new(10.0, 401.0)).unwrap();
    assert!(w.road_piece_whole(lone, span), "{span:?}");
}

/// (A2) The parts of a road left either side of a bulldozed piece keep its
/// use (Car-only stayed Car-only only by its lanes before).
#[test]
fn the_parts_left_of_a_bulldozed_road_keep_its_use() {
    let g = crate::plan::Gesture::Road { points: vec![Vec2::new(0.0, 0.0), Vec2::new(300.0, 0.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: crate::roads::RoadKind::Street, elevation: Vec::new(), car_only: Some(true) };
    let parts = g.cut_out(100.0, 150.0);
    assert_eq!(parts.len(), 2);
    for p in parts {
        assert!(matches!(p, crate::plan::Gesture::Road { car_only: Some(true), .. }));
    }
}

/// (A5) A road piece nudged less than `NUDGE_LOCAL` at its ends, of the
/// same width and kind, changed only at its ends: the lots along its
/// middle are not judged again. A piece moved further changed all along.
#[test]
fn a_piece_nudged_under_a_metre_and_a_half_changes_only_at_its_ends() {
    use crate::zoning::{CutBasis, CutPiece};
    let basis = |pieces: Vec<CutPiece>| CutBasis { pieces, degrees: Vec::new(), clip: None, shore_reach: None, water: 0, valid: true };
    let piece = |a: Vec2, b: Vec2| CutPiece { a, b, hw: 9.0, flags: 7 };
    let old = basis(vec![piece(Vec2::new(0.0, 0.0), Vec2::new(565.0, 0.0))]);
    let nudged = basis(vec![piece(Vec2::new(0.0, 0.0), Vec2::new(565.0, 1.2))]);
    let ch = old.changes_to(&nudged).unwrap();
    assert!(!ch.is_empty() && ch.iter().all(|c| !c.along && c.at.x > 560.0), "only the end that moved: {ch:?}");
    let moved = basis(vec![piece(Vec2::new(0.0, 0.0), Vec2::new(565.0, 4.0))]);
    let ch = old.changes_to(&moved).unwrap();
    assert!(ch.iter().any(|c| c.along && (c.at.x - 280.0).abs() < 10.0), "a real move changes the middle: {ch:?}");
    // Another width is another road, nudged or not.
    let wider = basis(vec![CutPiece { hw: 12.0, ..piece(Vec2::new(0.0, 0.0), Vec2::new(565.0, 1.2)) }]);
    assert!(old.changes_to(&wider).unwrap().iter().any(|c| c.along));
}
