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
