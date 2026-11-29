//! [r22-traffic] Drives off either side of a quiet street, the jams and the
//! hour in the mode choice's drive estimate, and car ownership by where
//! people live and work.

use super::*;
use crate::vehicle::JamGrid;

fn cross() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    let mut minds = crate::mind::IdleMind;
    w.tick(&mut minds);
    w
}

fn metres(w: &World, r: &(Vec<crate::traffic::LaneId>, f32, f32)) -> f32 {
    let last = w.traffic.net.lanes[*r.0.last().unwrap() as usize].length;
    w.traffic.net.route_length(&r.0, r.1) - (last - r.2).max(0.0)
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
    let either = w.route_either_side(fseg, fpt, tseg, tpt).expect("a route either side");
    let m = metres(&w, &either);
    assert!(m < 2.0 * a.distance(b), "either side: {m:.0} m for {:.0} m", a.distance(b));
    let plain = w.route_any_lane(fseg, fpt, tseg, tpt).map(|r| metres(&w, &r));
    assert!(plain.is_none_or(|p| p + 1.0 >= m), "never longer than the plain route: {m:.0} vs {plain:?}");
}

#[test]
fn jams_on_the_way_scale_the_drive_estimate() {
    let mut g = JamGrid::default();
    assert_eq!(g.route_factor(Vec2::ZERO, Vec2::new(1000.0, 0.0)), 1.0, "no traffic: the town's figure");
    // A jam east of town, nothing west; the average vehicle sits in the jam.
    for x in 0..5 {
        g.cells.insert((x, 0), (30, 20));
    }
    g.town_slow = 20.0;
    let east = g.route_factor(Vec2::new(10.0, 10.0), Vec2::new(990.0, 10.0));
    let west = g.route_factor(Vec2::new(-10.0, 10.0), Vec2::new(-990.0, 10.0));
    assert!(east > 0.9 && west < 0.1, "east {east} west {west}");
    let mut w = cross();
    w.vehicles.stats.drive_overhead = 40.0;
    let h = (w.clock.minute_of_day() / 60) as usize % 24;
    w.vehicles.stats.overhead_by_hour[h] = 120.0;
    w.vehicles.stats.overhead_by_hour_n[h] = 20;
    w.vehicles.jam = g;
    let jammed = w.expected_drive_overhead(Vec2::new(10.0, 10.0), Vec2::new(990.0, 10.0));
    let quiet = w.expected_drive_overhead(Vec2::new(-10.0, 10.0), Vec2::new(-990.0, 10.0));
    // The hour's figure half trusted (20 drives): 80; a quiet route keeps the fixed share.
    assert!((jammed - 80.0).abs() < 8.0, "{jammed}");
    assert!(quiet < jammed * 0.5 && quiet >= 80.0 * 0.35 - 0.01, "{quiet}");
}

#[test]
fn the_hour_and_the_parking_are_learned() {
    let mut w = cross();
    for _ in 0..10 {
        w.learn_drive_hour(8 * 60 + 5, 90.0);
    }
    w.learn_drive_hour(14 * 60, 10.0);
    let st = &w.vehicles.stats;
    assert_eq!(st.overhead_by_hour_n[8], 10);
    assert!((st.overhead_by_hour[8] - 90.0).abs() < 0.01 && (st.overhead_by_hour[14] - 10.0).abs() < 0.01);
    let p = Vec2::new(150.0, 20.0);
    assert_eq!(w.expected_parking(p, 6.0), 6.0, "nobody parked there yet: their own memory");
    w.learn_parking(p, 30.0);
    assert!((w.expected_parking(p, 6.0) - 18.0).abs() < 0.01);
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
