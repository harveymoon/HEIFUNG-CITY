//! [r24-edge] The edge ring follows the land owned: on a map grown out to
//! ring 4 (10.8 km) or 6 (15.6 km) no way ends in sight of anywhere the
//! camera can be, traffic still comes from elsewhere and goes there, and
//! what was under way to the old ends when the land grew goes on to the new.

use super::edge_ring::extend_path_ends;
use super::*;
use crate::landscape::{EdgeRing, LandscapeParams, LandscapePreset, Tile, GROWN_HALF, LAND_HALF, SIGHT, TILE, TUNED_HALF, VIEW_PAST, WAY_REACH};
use crate::mind::IdleMind;

fn world(preset: LandscapePreset) -> World {
    World::new(WorldConfig { emergencies: false, landscape: LandscapeParams::preset(preset, 7), ..WorldConfig::default() })
}

/// Every tile past the starting map out to ring `r`.
fn rings_to(r: i32) -> Vec<Tile> {
    let mut out = Vec::new();
    for j in -r..=r {
        for i in -r..=r {
            if i.abs().max(j.abs()) > 1 {
                out.push((i, j));
            }
        }
    }
    out
}

/// How far `p` is from the square the eye stays inside.
fn beyond(p: Vec2, eye: f32) -> f32 {
    let dx = (p.x.abs() - eye).max(0.0);
    let dy = (p.y.abs() - eye).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

#[test]
fn within_the_first_ring_the_edge_is_the_old_fixed_one() {
    assert_eq!(EdgeRing::for_owned(LAND_HALF), EdgeRing::TUNED);
    assert_eq!(EdgeRing::for_owned(TUNED_HALF), EdgeRing::TUNED);
    assert_eq!(EdgeRing::TUNED.reach, WAY_REACH);
    let w = world(LandscapePreset::Plains);
    assert_eq!(w.landscape.way_reach(), WAY_REACH);
    let g = w.landscape.with_tiles(&rings_to(2));
    assert_eq!((g.way_reach(), g.land_half()), (WAY_REACH, GROWN_HALF), "the whole first ring: as before");
    assert_eq!(g.edge_ring(), EdgeRing::TUNED);
}

#[test]
fn past_the_first_ring_the_ways_end_past_sight_from_every_eye() {
    let mut last = WAY_REACH;
    for r in 3..=crate::landscape::RING_LIMIT {
        let half = LAND_HALF + TILE * (r - 1) as f32;
        let e = EdgeRing::for_owned(half);
        assert!(e.look >= half + TILE, "ring {r}: the tiles for sale next are in view");
        assert!(e.eye >= e.look + VIEW_PAST, "ring {r}: the eye may go as far as the target");
        assert!(e.reach - e.eye > SIGHT + 150.0, "ring {r}: an end (or a lane stopping short of it) in sight of the eye");
        assert!(e.ground > e.reach && e.reach > last, "ring {r}: {e:?}");
        last = e.reach;
    }
    // Ring 4 (10.8 km across) and 6 (15.6 km).
    assert_eq!(EdgeRing::for_owned(5400.0).reach, 10400.0);
    assert_eq!(EdgeRing::for_owned(7800.0).reach, 12800.0);
}

/// A plains map grown to ring `r`: every way to elsewhere ends out of
/// sight of the eye's square, the highway still has its two ends each way.
fn check_grown(r: i32) -> World {
    let mut w = world(LandscapePreset::Plains);
    w.grant_tiles(&rings_to(r));
    let half = LAND_HALF + TILE * (r - 1) as f32;
    assert_eq!(w.landscape.owned_half(), half);
    assert_eq!(w.landscape.land_half(), half);
    let e = w.landscape.edge_ring();
    for n in w.roads.leaf_nodes().into_iter().chain(w.roads.rail_leaf_nodes()) {
        let p = w.roads.node(n).pos;
        assert!(w.landscape.is_elsewhere(p), "ring {r}: a way ends at {p:?}, short of {}", e.reach);
        assert!(beyond(p, e.eye) > SIGHT, "ring {r}: an end in sight at {p:?}");
    }
    let (entries, exits) = w.highway_ends();
    assert_eq!((entries.len(), exits.len()), (2, 2), "ring {r}");
    // The camera's look is capped where the eye's room starts.
    let (lo, hi) = w.view_extent();
    assert!(hi.x <= e.look && lo.x >= -e.look && hi.x >= half, "ring {r}: {lo} {hi} {e:?}");
    w
}

#[test]
fn a_map_grown_to_ring_4_has_no_way_end_in_sight_and_traffic_comes_and_goes() {
    let mut w = check_grown(4);
    let e = w.landscape.edge_ring();
    // A town joined to the highway: people move in from elsewhere, through
    // traffic comes and goes, all of it out of sight.
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_zone(vec![Vec2::new(-300.0, 10.0), Vec2::new(300.0, 10.0), Vec2::new(300.0, 200.0), Vec2::new(-300.0, 200.0)], LandUse::Residential);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable()).map(|(id, _)| id).take(6).collect();
    assert!(!lots.is_empty());
    for lot in lots {
        w.build_on(lot);
        if let Some(b) = w.lots[lot].building {
            w.finish_construction(b);
        }
    }
    assert!(w.link_to_highway(Vec2::new(400.0, 0.0)));
    let mut minds = IdleMind;
    let mut seen: HashMap<CarId, (Vec2, bool)> = w.traffic.cars.iter().map(|(id, c)| (id, (c.pos, World::is_through_car(c)))).collect();
    let (mut arrived, mut left) = (0, 0);
    for _ in 0..1500 {
        w.tick(&mut minds);
        for (id, c) in w.traffic.cars.iter() {
            if !seen.contains_key(&id) {
                let arriving = c.owned.is_none_or(|v| w.vehicles.cars.get(v).is_some_and(|o| o.since == w.clock.tick));
                if arriving {
                    assert!(beyond(c.pos, e.eye) > SIGHT, "a vehicle appeared in sight at {:?}", c.pos);
                    arrived += 1;
                }
            }
            seen.insert(id, (c.pos, World::is_through_car(c)));
        }
        let gone: Vec<CarId> = seen.keys().copied().filter(|id| !w.traffic.cars.contains_key(*id)).collect();
        for id in gone {
            let (p, through) = seen.remove(&id).unwrap();
            if through {
                assert!(beyond(p, e.eye) > SIGHT - 150.0, "through traffic taken off in sight at {p:?}");
                left += 1;
            }
        }
        if left > 0 && w.citizens.len() >= 4 {
            break;
        }
    }
    assert!(arrived > 0 && left > 0, "traffic from elsewhere came ({arrived}) and went ({left})");
    assert!(!w.citizens.is_empty(), "people moved in from elsewhere along the highway");
    // A lorry sent off the map finds its way out.
    let exits = w.edge_exits(Vec2::ZERO);
    assert!(!exits.is_empty(), "a way off the map");
    for (lane, _) in exits {
        let end = w.traffic.net.lanes[lane as usize].end();
        assert!(beyond(end, e.eye) > SIGHT, "an exit in sight at {end:?}");
    }
}

#[test]
fn a_map_grown_to_ring_6_has_no_way_end_in_sight() {
    let w = check_grown(6);
    assert_eq!(w.landscape.way_reach(), 12800.0);
}

#[test]
fn ships_on_the_old_way_out_run_on_to_the_new_end() {
    // Out to the old reach and in from it: both ends run on.
    let mut path = vec![Vec2::new(300.0, -WAY_REACH), Vec2::new(300.0, -1000.0), Vec2::new(200.0, -WAY_REACH)];
    let added = extend_path_ends(&mut path, WAY_REACH, 9400.0);
    assert_eq!(path.len(), 5);
    assert!((added - 4400.0).abs() < 1.0, "{added}");
    assert!((path[0].y + 9400.0).abs() < 1.0 && (path[4].y + 9400.0).abs() < 1.0, "{path:?}");
    // A path ending inside the land is left alone.
    let mut short = vec![Vec2::new(0.0, 0.0), Vec2::new(0.0, -2000.0)];
    assert_eq!(extend_path_ends(&mut short, WAY_REACH, 9400.0), 0.0);
    assert_eq!(short.len(), 2);
}

#[test]
fn vehicles_bound_for_the_old_ends_drive_on_to_the_new_ones() {
    let mut w = world(LandscapePreset::Plains);
    let mut minds = IdleMind;
    for _ in 0..400 {
        w.tick(&mut minds);
    }
    let before = w.through_cars();
    assert!(before > 0, "through traffic on the highway");
    // Ring 3 east of the map: the highway's east end moves from 5 km out.
    let old = w.landscape.way_reach();
    w.grant_tiles(&[(2, 0), (3, 0)]);
    let new = w.landscape.way_reach();
    assert!(new > old + 1000.0, "{old} -> {new}");
    assert_eq!(w.through_cars(), before, "through traffic carried across the rebuild");
    // Every through car is bound for a new end, none for the old ones.
    let lanes = &w.traffic.net.lanes;
    let mut bound = 0;
    for c in w.traffic.cars.values().filter(|c| World::is_through_car(c)) {
        let Some(&last) = c.route.last() else { continue };
        let l = &lanes[last as usize];
        let goal = l.point_at(c.s_end).0;
        assert!(l.next.is_empty() && goal.x.abs().max(goal.y.abs()) > new - 400.0, "a through car bound for {goal:?}, short of the new end");
        bound += 1;
    }
    assert!(bound > 0, "cars bound off the map");
    // And they get there: none is taken off short of the new reach.
    let e = w.landscape.edge_ring();
    let mut seen: HashMap<CarId, Vec2> = w.traffic.cars.iter().filter(|(_, c)| World::is_through_car(c)).map(|(id, c)| (id, c.pos)).collect();
    let mut gone = 0;
    for _ in 0..900 {
        w.tick(&mut minds);
        for (id, c) in w.traffic.cars.iter() {
            if let Some(p) = seen.get_mut(&id) {
                *p = c.pos;
            }
        }
        let left: Vec<CarId> = seen.keys().copied().filter(|id| !w.traffic.cars.contains_key(*id)).collect();
        for id in left {
            let p = seen.remove(&id).unwrap();
            assert!(beyond(p, e.eye) > SIGHT - 150.0, "a car from before the purchase taken off in sight at {p:?}");
            gone += 1;
        }
    }
    assert!(gone > 0, "cars from before the purchase left the map");
}
