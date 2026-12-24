//! [r39-people] One rule for the level a person is at
//! (`world/person_level.rs`): what the sim, the figure and the ring read.

use super::metro_loop_tests::street_and_viaduct;
use super::*;
use crate::citizens::{Purpose, TravelMode};
use crate::rider_pose::drawn_height;

fn person(mode: TravelMode, at: Vec2, activity: Activity) -> Citizen {
    let mut c = Citizen::newcomer("Someone".into(), 7, 30, None, None, at, 0);
    c.mode = mode;
    c.activity = activity;
    c
}

fn riding(path: Vec<Vec2>, idx: usize, at: Vec2) -> Citizen {
    person(TravelMode::Bike, at, Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx })
}

/// A street with a viaduct so close beside it that the bike line is within
/// reach of its edge: whoever rides the street is on the street, whoever rides the
/// viaduct is up there. (Only ways off the ground were looked at, so both
/// were on the viaduct; beside a tunnel's approach, riders sank into
/// their own street, and past 1.5 m down were not drawn.)
#[test]
fn a_rider_is_on_the_way_they_ride_not_the_one_beside_it() {
    let w = street_and_viaduct(12.0);
    // How far off its middle the bike line of the way at `y` is.
    let line = |y: f32| w.roads.nearest_where(Vec2::new(10.0, y), |s| s.is_street()).map(|(s, _, _)| w.roads.segment(s).half_width()).unwrap() - crate::roads::SHOULDER * 0.5;
    let on = |y: f32| riding(vec![Vec2::new(-100.0, y), Vec2::new(100.0, y)], 1, Vec2::new(10.0, y));
    let down = on(line(0.0));
    assert_eq!(w.walker_way_height(&down, down.pos), None, "on the street, not on the viaduct beside it");
    let up = on(12.0 + line(12.0));
    assert!(w.walker_way_height(&up, up.pos).is_some_and(|z| z > 7.0), "up on the viaduct");
}

/// A rider's curve through a junction is legs that run along no way: up on
/// a viaduct it is as high as the ride into it, for the figure, the ring
/// and the sim (which had them down in the street below, stopping at its
/// crossings).
#[test]
fn a_turn_up_on_a_viaduct_is_up_there() {
    let w = street_and_viaduct(24.0);
    let at = Vec2::new(0.0, 23.0);
    let path = vec![Vec2::new(-100.0, 21.5), Vec2::new(-2.0, 21.5), Vec2::new(0.0, 22.5), Vec2::new(0.0, 25.5), Vec2::new(-2.0, 26.5), Vec2::new(-100.0, 26.5)];
    let c = riding(path.clone(), 3, at);
    assert!(drawn_height(&w, &c, at) > 7.0, "drawn on the deck: {}", drawn_height(&w, &c, at));
    assert!(w.path_height(TravelMode::Bike, &path, 3, at).is_some_and(|z| z > 7.0), "and the sim has them there");
}

/// Someone on a bench under a viaduct sits on the ground under it, not on
/// the deck over their head; someone stopped up on the viaduct stands there.
#[test]
fn who_sits_under_a_viaduct_is_not_drawn_on_it() {
    let mut w = street_and_viaduct(24.0);
    let at = Vec2::new(10.0, 24.0);
    let sitting = person(TravelMode::Walk, at, Activity::Sitting { at, park: BuildingId::default() });
    assert!(drawn_height(&w, &sitting, at) < 1.0, "on the ground: {}", drawn_height(&w, &sitting, at));
    let mut idle = person(TravelMode::Walk, at, Activity::Idle);
    assert!(drawn_height(&w, &idle, at) < 1.0, "someone who stopped under it stays under it");
    // (Having come to the end of a ride up there.)
    let id = w.citizens.insert(riding(vec![Vec2::new(-100.0, 21.5), Vec2::new(10.0, 21.5)], 2, Vec2::new(10.0, 21.5)));
    w.keep_level(id);
    idle.up = w.citizens[id].up;
    assert!(drawn_height(&w, &idle, at) > 7.0, "on the deck they came along: {}", drawn_height(&w, &idle, at));
}

/// [r40-people] Someone standing on the ground beside a viaduct sets off
/// from the street at their level: the viaduct's deck was the nearest way,
/// so the ride began up there and the rider was put 8 m up in mid-air at
/// once (about a hundred a half day on Harvey's island city).
#[test]
fn a_ride_from_beside_a_viaduct_starts_on_the_ground() {
    let mut w = street_and_viaduct(24.0);
    // A step out from under the deck's pavement: the viaduct is the nearest way.
    let edge = w.roads.nearest_where(Vec2::new(10.0, 24.0), |s| s.viaduct).map(|(s, _, _)| w.roads.segment(s).half_width()).unwrap() + crate::zoning::SIDEWALK;
    let at = Vec2::new(10.0, 24.0 + edge + 2.0);
    assert!(w.ground.decks_at(at).is_empty() && w.surface_height(at) < 1.0, "on the ground, out from under the deck");
    let id = w.citizens.insert(person(TravelMode::Bike, at, Activity::Idle));
    let (sid, _, node) = w.origin_for(id).expect("somewhere to set off from");
    let s = w.roads.segment(sid);
    assert!(!s.viaduct && w.roads.node(node).level.abs() < 0.3, "from the street, not the viaduct: {:?} {:?}", s.kind, w.roads.node(node).pos);
    let end = w.roads.nearest_where(Vec2::new(300.0, 0.0), |s| s.is_street() && !s.viaduct).map(|(s, _, _)| w.roads.segment(s).b).unwrap();
    let nodes = w.bike_route(node, end).expect("a ride along the street");
    let path = w.street_path(&nodes, TravelMode::Bike, at, Vec2::new(300.0, -8.0)).unwrap();
    w.citizens[id].activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path: path.clone(), idx: 0 };
    let c = &w.citizens[id];
    assert!(drawn_height(&w, c, at) < 1.0, "drawn on the ground where they stood: {}", drawn_height(&w, c, at));
    assert!(w.path_height(TravelMode::Bike, &path, 0, at).is_some_and(|z| z < 1.0), "and the sim has them there");
    for k in 1..path.len() {
        let mid = (path[k - 1] + path[k]) * 0.5;
        assert!(w.path_height(TravelMode::Bike, &path, k, mid).is_some_and(|z| z < 1.0), "never up on the deck: leg {k} {:?}", &path[k - 1..=k]);
    }
}

/// [r45-crowd] On a street the feet are on its own asphalt and paving, at the
/// street's height, not at that of the ground raster beside it; and a
/// crosswalk's curb cut is only where one is drawn: not where two streets
/// meet end to end, and people cross without one.
#[test]
fn feet_on_a_steep_street_are_at_its_own_height() {
    use crate::walk::{CrossingKind, ASPHALT_TOP, SIDEWALK_TOP};
    let mut w = test_util::TestCity::new().quiet().build();
    // Along `u` past 60 m the street runs across a slope of 0.4.
    let (u, v) = (Vec2::new(0.8, 0.6), Vec2::new(-0.6, 0.8));
    w.landscape.reshape_for_test(|p, h| if p.length() > 500.0 { h } else { 30.0 + 0.05 * u.dot(p) + 0.4 * v.dot(p) * ((u.dot(p) - 20.0) / 40.0).clamp(0.0, 1.0) });
    w.add_road(&[u * -150.0, u * 150.0], 1, 1);
    w.add_road(&[u * -60.0, u * -60.0 + v * 120.0], 1, 1);
    let ring = u * -150.0;
    w.add_road(&[ring, ring - v * 90.0], 1, 1);
    w.add_roundabout(ring, 20.0, 1).expect("a ring");
    w.implement();
    test_util::run(&mut w, 1);
    let (sid, _, _) = w.roads.nearest_street(u * 100.0).unwrap();
    let hw = w.roads.segment(sid).half_width();
    let (a, b) = w.roads.segment_points(sid);
    let side = (b - a).normalize().perp();
    let mut apart = 0.0f32;
    for k in 4..=34 {
        let t = k as f32 / 40.0;
        for (off, top) in [(0.0, ASPHALT_TOP), (hw - 0.5, ASPHALT_TOP), (hw + 1.8, SIDEWALK_TOP), (-hw - 1.8, SIDEWALK_TOP), (hw + 3.0, SIDEWALK_TOP), (-hw - 3.0, SIDEWALK_TOP)] {
            let p = a.lerp(b, t) + side * off;
            let foot = w.ground_footing(p);
            assert!(foot.way.is_some_and(|z| (z - w.road_height(sid, t)).abs() < 0.01) && foot.top == top, "{off} m off the middle: {foot:?} on a street at {}", w.road_height(sid, t));
            apart = apart.max((w.ground_height(p) - w.road_height(sid, t)).abs());
        }
    }
    assert!(apart > 0.05, "the ground raster is off the street by {apart:.2} m at most: nothing tested");
    let mut kinds = [0; 2];
    for c in w.walk.crossings.iter().filter(|c| c.mid.length() < 400.0) {
        // (Not on the ring's island.)
        let at = [c.a, c.b].map(|n| w.walk.nodes[n as usize].pos).into_iter().max_by(|p, q| p.distance(ring).total_cmp(&q.distance(ring))).unwrap();
        let cut = SIDEWALK_TOP - w.ground_footing(at).top;
        match c.kind {
            CrossingKind::Junction => assert!(cut > 0.03, "a curb cut at a crosswalk"),
            CrossingKind::Informal => assert!(cut.abs() < 1e-3, "no cut where no crosswalk is, {cut:.2} m at {at}"),
            _ => continue,
        }
        kinds[(c.kind == CrossingKind::Informal) as usize] += 1;
    }
    assert!(kinds[0] >= 3 && kinds[1] >= 1, "{kinds:?}");
}
