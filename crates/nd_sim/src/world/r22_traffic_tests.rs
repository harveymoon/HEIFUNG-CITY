//! [r22-traffic] Drives off either side of a quiet street, the jams and the
//! hour in the mode choice's drive estimate, and car ownership by where
//! people live and work.

use super::*;
use crate::world::test_util::TestCity;

fn cross() -> World {
    let mut w = TestCity::flat().with(|c| c.emergencies = false).build();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    let mut minds = crate::mind::IdleMind;
    w.tick(&mut minds);
    w
}

fn metres(w: &World, r: &(Vec<crate::traffic::LaneId>, f32, f32)) -> f32 {
    w.traffic.net.route_metres(&r.0, r.1, r.2, crate::traffic::LANE_CHANGE_COST)
}

#[test]
fn a_short_drive_back_along_the_street_does_not_go_round_the_block() {
    let w = cross();
    // Both ends on the north side of the east arm, the goal behind the start
    // for one of its two lanes: whichever way the near lane runs, one end
    // or the other would have had to turn round at the far junctions.
    let (a, b) = (Vec2::new(200.0, 6.0), Vec2::new(80.0, 6.0));
    let (fseg, _, fpt) = w.roads.nearest_street(a).unwrap();
    let (tseg, _, tpt) = w.roads.nearest_street(b).unwrap();
    let either = w.route_either_side_from(fseg, fpt, tseg, tpt, None).expect("a route either side");
    let m = metres(&w, &either);
    assert!(m < 2.0 * a.distance(b), "either side: {m:.0} m for {:.0} m", a.distance(b));
    // [r37-merge] The plain route as a car plans it: the near lane, else any
    // lane of the street (what `route_any_lane` was before audit #18).
    let plain = w.traffic.net.find_route(fseg, fpt, tseg, tpt).or_else(|| w.route_off_any_lane(fseg, fpt, tseg, tpt, false)).map(|r| metres(&w, &r)).expect("a plain route");
    assert!(plain + 1.0 >= m, "never longer than the plain route: {m:.0} vs {plain:.0}");
}

#[test]
fn the_parking_is_learned() {
    let mut w = cross();
    let p = Vec2::new(150.0, 20.0);
    assert_eq!(w.expected_parking(p, 6.0), 6.0, "nobody parked there yet: their own memory");
    w.learn_parking(p, 30.0);
    assert!((w.expected_parking(p, 6.0) - 18.0).abs() < 0.01);
    // [r26-traffic] An hours-long hunt counts as no more than the cap.
    let q = Vec2::new(950.0, 20.0);
    w.learn_parking(q, 600.0);
    assert!(w.expected_parking(q, 0.0) <= 0.5 * crate::world::cars::PARKING_LEARN_CAP + 0.01);
}

#[test]
fn a_far_commute_needs_a_car_more_than_a_near_one() {
    let mut w = cross();
    w.add_zone(vec![Vec2::new(10.0, 10.0), Vec2::new(200.0, 10.0), Vec2::new(200.0, 200.0), Vec2::new(10.0, 200.0)], LandUse::Residential);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.car_access()).map(|(id, _)| id).collect();
    assert!(lots.len() >= 2);
    w.build_on(lots[0]);
    w.build_on(lots[1]);
    let (home, near) = (w.lots[lots[0]].building.unwrap(), w.lots[lots[1]].building.unwrap());
    let id = w.citizens.insert(crate::citizens::Citizen::newcomer("Test".to_string(), 7, 35, Some(home), None, Vec2::ZERO, 0));
    w.citizens[id].work = Some(near);
    let close = w.car_need(id);
    let key = w.wheels_key(id);
    assert_ne!(key, 0);
    w.citizens[id].work = None;
    assert_ne!(w.wheels_key(id), key, "a new job is a new decision");
    let none = w.car_need(id);
    assert!(close < none, "a job next door needs a car less than none at all: {close} {none}");
    assert!((0.0..=1.0).contains(&close));
}
