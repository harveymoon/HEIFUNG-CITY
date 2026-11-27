//! [r19-fix3] Harvey's flags 21-22: "loiterers" stood in the middle of a
//! road at one exact point, a stack of them. They were riders out on a
//! wander whose route ended at a road node: they got off in the junction,
//! every one who came in along the same street on the same spot, and the
//! sweep that clears carriageways skipped junctions.

use super::*;
use crate::citizens::TravelMode;
use crate::roads::NodeId;

fn crossroads() -> (World, NodeId, NodeId) {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 2, 2);
    let node_at = |w: &World, p: Vec2| {
        let i = w.roads.nodes.iter().enumerate().filter(|(_, n)| !n.segments.is_empty()).min_by(|a, b| a.1.pos.distance(p).total_cmp(&b.1.pos.distance(p))).map(|(i, _)| i).unwrap();
        NodeId(i as u32)
    };
    let centre = node_at(&w, Vec2::ZERO);
    assert!(w.roads.node(centre).pos.length() < 1.0 && w.roads.streets_at(centre).count() == 4, "a crossroads");
    // The node before it on the west arm.
    let west = w.roads.neighbors(centre).map(|(n, _)| n).find(|&n| w.roads.node(n).pos.x < -1.0).unwrap();
    (w, west, centre)
}

/// A ride by the streets to a junction ends on the pavement short of it,
/// each rider on a spot of their own; the old end (the road's shoulder at
/// the node) is out in the junction's lanes.
#[test]
fn a_wander_by_the_streets_ends_on_the_pavement_not_in_the_junction() {
    let (w, west, centre) = crossroads();
    let nodes = [west, centre];
    let old_end = *w.route_path(&nodes, TravelMode::Bike).last().unwrap();
    assert!(w.in_carriageway(old_end), "the route's own end is in the junction: {old_end}");
    let mut ends: Vec<Vec2> = Vec::new();
    for seed in 0..12u64 {
        let p = w.wander_kerb_end(&nodes, seed * 7919 + 3).expect("a street end has a kerb");
        assert!(!w.in_carriageway(p), "seed {seed}: in the road at {p}");
        assert!(p.distance(w.roads.node(centre).pos) > 6.0, "seed {seed}: in the junction at {p}");
        ends.push(p);
    }
    let mut stacked = 0;
    for i in 0..ends.len() {
        for j in i + 1..ends.len() {
            if ends[i].distance(ends[j]) < 0.3 {
                stacked += 1;
            }
        }
    }
    // (All on one point before: 66 pairs.)
    assert!(stacked <= 3, "riders stand on each other: {stacked} pairs {ends:?}");
}

/// Anyone standing about in a junction's lanes (the middle of a node,
/// which the mid-block test left out) steps onto the pavement, and the
/// people moved off one point do not all land on one point.
#[test]
fn idle_people_in_a_junction_step_onto_the_pavement_apart() {
    let (mut w, _, centre) = crossroads();
    let at = w.roads.node(centre).pos + Vec2::new(0.3, -0.2);
    assert!(w.in_carriageway(at), "the middle of the crossroads is carriageway");
    let ids: Vec<CitizenId> = (0..6u64)
        .map(|k| {
            let mut c = Citizen::newcomer(format!("Rider {k}"), 4100 + k * 31, 30, None, None, at, 0);
            c.inside = None;
            c.activity = Activity::Idle;
            w.citizens.insert(c)
        })
        .collect();
    assert_eq!(w.clear_carriageways(), ids.len());
    let mut spots: Vec<Vec2> = Vec::new();
    for &id in &ids {
        let p = w.citizens[id].pos;
        assert!(!w.in_carriageway(p), "still in the road at {p}");
        if spots.iter().all(|s| s.distance(p) > 0.3) {
            spots.push(p);
        }
    }
    assert!(spots.len() >= 4, "moved onto one point: {spots:?}");
}
