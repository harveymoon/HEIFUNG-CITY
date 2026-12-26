//! [r45-crowd] Room for every rider: nobody rides onto those ahead at a stop,
//! whoever waits for one way out holds up nobody going out by another, whoever
//! finds no room walks the bike on past the queue, and a ride keeps to its
//! line right up to the door.
use super::tests::{arm, on_path, out_of, rider, right_turn, run, shoulder, stand, town, until_red};
use super::*;
use crate::junctions::CrossingUpgrade;
use crate::world::bridge_riders_tests::{bridged_path, flat, people, ride_over};
use crate::world::test_util::{inside_each_other, more_people};

/// Who rolls along to where every place is taken gives way by two bikes'
/// lengths at the most, and rides on among the others, on nobody's place, also
/// when those have still to ride this minute (they may have to stay where they
/// are); who stands behind somebody takes no place that is taken. (With every
/// one of them closed to them a ride in DC2 took a fifth longer.)
#[test]
fn who_rolls_along_gives_way_by_two_lengths_at_the_most() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let path = shoulder(&w, center, out, 230.0, 20.0);
    let d = (path[1] - path[0]).normalize();
    let (from, end) = (path[0] + d * 20.0, path[0] + d * 40.0);
    let mut ids = more_people(&mut w, 1 + to_fill(30.0));
    let others = ids.split_off(1);
    // (One of them where the way ridden ends.)
    full(&mut w, &others, end - d * (7.0 * FOLLOW_GAP), d);
    for &o in &others {
        let c = &mut w.citizens[o];
        c.prev_pos = c.pos - d * 9.0;
    }
    let feet = w.feet_begin();
    let mut r = Rider::default();
    let legs = [r.on_leg(&mut w, &path, 1, from, feet.city)];
    r.stands_at(&w, &path, 1, end);
    let place = |rolls: bool| w.room_to_ride(ids[0], &r, &path, &[(from, 1), (end, 1)], &legs, d.to_angle(), &feet, Ending { rolls, stood: Some(0), ..Default::default() }).expect("a place");
    let (stood, rolled) = (place(false), place(true));
    assert!(stood.back > 7.0 * FOLLOW_GAP, "in among them from a stand, {:.1} m back", stood.back);
    assert!(rolled.back <= GIVE_WAY + 0.01, "rolling along, {:.1} m back", rolled.back);
    let middle = |pos: Vec2, slot: u8| pos + crate::rider_pose::abreast(slot, d);
    let at = middle(rolled.pos, rolled.slot);
    let nearest = others.iter().map(|&o| middle(w.citizens[o].pos, w.rider_slot(o)).distance(at)).fold(f32::MAX, f32::min);
    assert!(nearest >= CLOSE, "{nearest:.2} m from one who has still to ride");
}

/// A car over the bike line crawls up a queue and stops again, for ever: the
/// rider behind it waits a few minutes, and then rides past it. (One stood two
/// hours behind such a car at DC2's (-31,-570), and a hundred others behind
/// them.)
#[test]
fn a_rider_waits_behind_a_car_only_so_long() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let path = shoulder(&w, center, out, 230.0, 40.0);
    let d = (path[1] - path[0]).normalize();
    let me = more_people(&mut w, 1)[0];
    rider(&mut w, me, 7, path.clone());
    let front = path[0] + d * 50.0;
    let (seg, _, pt) = w.roads.nearest_street(front).unwrap();
    let (lane, s, _) = w.traffic.net.nearest_lane_on(seg, pt).unwrap();
    let car = w.traffic.spawn_car(CitizenId::default(), None, vec![lane], s, s + 1.0, 0);
    let c = &mut w.traffic.cars[car];
    (c.entering, c.pos, c.heading, c.s) = (false, front, d.to_angle(), s);
    let len = c.length();
    let along = |w: &World| (w.citizens[me].pos - path[0]).dot(d);
    let (mut waited, mut past) = (0, None);
    for t in 0..20 {
        w.clock.tick += 1;
        let mut feet = w.feet_begin();
        w.step_rider(me, &mut feet);
        let at = along(&w);
        assert!(!(50.0 - len - 0.6..50.6).contains(&at), "minute {t}: in the car, {at:.1} m on");
        if at > 50.0 {
            past = Some(t);
            break;
        }
        waited += (at > 50.0 - len - 3.0) as u64;
    }
    assert!(past.is_some(), "still behind it: {:.1} m on", along(&w));
    assert!((CAR_PATIENCE..CAR_PATIENCE + 3).contains(&waited), "behind it for {waited} minutes");
}

/// Who has walked the bike over a crosswalk gets back on where that ends, also
/// when they come past another point or two of the way in the same minute, and
/// rides on at their own pace. (It rode one minute at three times that: 136
/// jumps of up to 58 m in a day in Hong Kong.)
#[test]
fn who_walked_the_bike_rides_on_at_their_own_pace() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let path = shoulder(&w, center, out, 230.0, 20.0);
    let d = (path[1] - path[0]).normalize();
    let me = more_people(&mut w, 1)[0];
    let on = path[0] + d * 3.0;
    rider(&mut w, me, 7, vec![on, on + d * 0.5, on + d, path[1]]);
    (w.citizens[me].pos, w.citizens[me].prev_pos) = (path[0], path[0]);
    w.peds.riders.insert(me, Rider { afoot: Some(on), ..Default::default() });
    for t in 0..6 {
        let was = w.citizens[me].pos;
        run(&mut w, 1);
        let rode = w.citizens[me].pos.distance(was);
        assert!(rode <= w.config.bike_speed + 0.01, "minute {t}: {rode:.1} m");
        assert!(rode > w.config.walk_speed * 1.5 || t == 0, "minute {t}: at a walk still, {rode:.1} m");
        assert!(w.peds.riders[&me].afoot.is_none(), "minute {t}: off the bike still");
    }
}

/// Riders standing two abreast from `from` on along `d`, as close as in a
/// queue, set back there before every tick.
fn full(w: &mut World, ids: &[CitizenId], from: Vec2, d: Vec2) {
    for (row, two) in ids.chunks(2).enumerate() {
        stand(w, two, from + d * (FOLLOW_GAP * row as f32), d);
    }
}

/// How many riders it takes for `full` to be `length` long.
fn to_fill(length: f32) -> usize {
    2 * (length / FOLLOW_GAP).ceil() as usize
}

/// People standing in both places abreast from `from` on along `d`, a meter
/// apart: a queue behind them goes nowhere.
fn crowd(w: &mut World, ids: &[CitizenId], from: Vec2, d: Vec2) {
    for (k, &id) in ids.iter().enumerate() {
        let c = &mut w.citizens[id];
        (c.mode, c.activity, c.inside, c.next_decision_tick) = (TravelMode::Walk, Activity::Idle, None, u64::MAX);
        c.pos = from + d * (k / 2) as f32 + crate::rider_pose::abreast((k % 2) as u8, d);
        c.prev_pos = c.pos;
    }
}

/// Twelve riders come up to a junction with no room on its far side, for
/// forty minutes: a queue at the line, each in a place of their own. (Out of
/// patience they rode on, all to the one point at the line.)
#[test]
fn a_queue_at_the_line_never_stacks_up() {
    let mut w = town();
    let (cr, _, _, center, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, center, out);
    let path = shoulder(&w, center, out, mid_out + CROSSWALK_HALF + 60.0, -80.0);
    let d = (path[1] - path[0]).normalize();
    let far = on_path(&path, center, out, -(mid_out + CROSSWALK_HALF + 1.0));
    let mut ids = more_people(&mut w, 12 + to_fill(path[1].distance(far)));
    let ahead = ids.split_off(12);
    let mut most = 0;
    for t in 0..40 {
        if let Some(&id) = ids.get(t) {
            rider(&mut w, id, 100 + t as u64, path.clone());
        }
        full(&mut w, &ahead, far, d);
        run(&mut w, 1);
        let here = &ids[..(t + 1).min(12)];
        assert_eq!(inside_each_other(&w, here), 0, "minute {t}: one inside another");
        most = most.max(here.iter().filter(|&&id| w.citizens[id].pos == w.citizens[id].prev_pos).count());
    }
    assert!(most >= 8, "a queue: {most} stood at once");
}

/// Whoever comes up behind a queue at a stop out of patience ends up between
/// two of those in it, on nobody's place. (Where two paths and a street come
/// together at the island's (456,694) each rider who took themselves for out of
/// the line for a moment rode on in among those ahead, three on one place.)
#[test]
fn who_is_out_of_patience_gets_in_between_two_others() {
    let mut w = town();
    let (cr, _, _, center, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, center, out);
    let path = shoulder(&w, center, out, mid_out + CROSSWALK_HALF + 75.0, -80.0);
    let d = (path[1] - path[0]).normalize();
    let far = on_path(&path, center, out, -(mid_out + CROSSWALK_HALF + 1.0));
    let mut ids = more_people(&mut w, 40 + to_fill(path[1].distance(far)));
    let ahead = ids.split_off(40);
    for t in 0..40 {
        for &id in ids.iter().skip(2 * t).take(2) {
            rider(&mut w, id, 100 + t as u64, path.clone());
        }
        full(&mut w, &ahead, far, d);
        run(&mut w, 1);
    }
    let last = ids.iter().copied().max_by(|&a, &b| out_of(w.citizens[a].pos, center, out).total_cmp(&out_of(w.citizens[b].pos, center, out))).unwrap();
    let line = out_of(w.citizens[last].pos, center, out) - mid_out - CROSSWALK_HALF;
    assert!(line > w.config.bike_speed + STOP_SHORT + 3.0, "a line longer than a minute's ride: {line} m");
    for t in 0..8 {
        let r = Rider { held: QUEUE_PATIENCE + 5, queue: 0, ..w.peds.riders.get(&last).copied().unwrap_or_default() };
        w.peds.riders.insert(last, r);
        full(&mut w, &ahead, far, d);
        run(&mut w, 1);
        assert_eq!(inside_each_other(&w, &ids), 0, "minute {t}: on somebody's place");
    }
}

/// Whoever has stood behind a queue longer than any light keeps one standing
/// rides on, in any minute, to the next place there is in it; who has stood there
/// for ten minutes waits their turn. (They looked for one only every now and
/// then, and seldom when there was one: in DC2's evening riders stood on one spot
/// for five hours while two hundred an hour rode past them.)
#[test]
fn who_has_stood_longest_goes_on_first() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let path = shoulder(&w, center, out, 230.0, 20.0);
    let d = (path[1] - path[0]).normalize();
    let from = path[0] + d * 40.0;
    let mut ids = more_people(&mut w, 1 + to_fill(40.0));
    let me = ids.remove(0);
    let mut goes = |stood: u64| {
        rider(&mut w, me, 7, path.clone());
        let c = &mut w.citizens[me];
        (c.pos, c.prev_pos, c.heading) = (from, from, d.to_angle());
        if let Activity::Traveling { idx, .. } = &mut c.activity {
            *idx = 1;
        }
        full(&mut w, &ids, from + d * FOLLOW_GAP, d);
        w.clock.tick += 1;
        w.peds.riders.insert(me, Rider { stood_since: w.clock.tick - stood, ..Default::default() });
        let mut feet = w.feet_begin();
        feet.may_defer = false;
        w.step_rider(me, &mut feet);
        let at = w.citizens[me].pos + crate::rider_pose::abreast(w.rider_slot(me), d);
        let nearest = ids.iter().map(|&o| (w.citizens[o].pos + crate::rider_pose::abreast(w.rider_slot(o), d)).distance(at)).fold(f32::MAX, f32::min);
        assert!(nearest >= CLOSE, "{nearest:.2} m from somebody after {stood} minutes");
        w.citizens[me].pos.distance(from)
    };
    let (ten, long) = (goes(10), goes(QUEUE_HEAD_TICKS));
    assert!(ten < 0.01, "after ten minutes, {ten:.1} m on");
    assert!(long > 9.0, "after {QUEUE_HEAD_TICKS}, {long:.1} m on");
}

/// Riders come two abreast to a corner and turn into a street where cars park:
/// there they ride one behind the other, each to a place of their own. (Both
/// abreast took the one there was.)
#[test]
fn two_abreast_go_one_behind_the_other_beside_parked_cars() {
    let mut w = town();
    let (cr, _, _, center, out) = arm(&w);
    let line = out_of(w.walk.crossings[cr as usize].mid, center, out) + CROSSWALK_HALF;
    let (way, right) = right_turn(&w, center, out, line + 60.0);
    let sid = w.roads.nearest_street(center + right * 80.0).expect("the street to the right").0;
    assert!(w.kerb_parking(sid), "cars park along it");
    let off = w.roads.segment(sid).half_width() - crate::world::trips::travel::BESIDE_PARKED;
    let beside = |s: f32| center + right * s + right.perp() * off;
    let path = vec![way[0], way[1], beside(line + 2.0), beside(200.0)];
    let mut ids = more_people(&mut w, 12 + 2 * 19);
    let block = ids.split_off(12);
    for t in 0..90 {
        for &id in ids.iter().skip(2 * t).take(2) {
            rider(&mut w, id, 100 + t as u64, path.clone());
        }
        crowd(&mut w, &block, beside(line + 45.0), right);
        run(&mut w, 1);
        let here = &ids[..(2 * t + 2).min(12)];
        assert_eq!(inside_each_other(&w, here), 0, "minute {t}: one inside another");
    }
    let there: Vec<CitizenId> = ids.iter().copied().filter(|&id| out_of(w.citizens[id].pos, center, right) > line + 4.0).collect();
    assert!(there.len() >= 8, "around the corner: {}", there.len());
    let abreast: Vec<Vec2> = there.iter().filter(|&&id| w.citizens[id].activity.is_traveling() && w.rider_slot(id) == 0 && !w.wheeling_bike(id)).map(|&id| w.citizens[id].pos).collect();
    assert!(abreast.is_empty(), "beside another, not behind: {abreast:?}");
}

/// One rider waits at the line for room in the street to the right, which is
/// full; the next one goes straight on, and is gone with the green.
#[test]
fn who_waits_for_one_way_out_holds_up_nobody_going_out_by_another() {
    let mut w = town();
    let (cr, k, ap, center, out) = arm(&w);
    let line = out_of(w.walk.crossings[cr as usize].mid, center, out) + CROSSWALK_HALF;
    let (way, right) = right_turn(&w, center, out, line + STOP_SHORT + 0.5);
    let corner = way[0] - out * (way[0] - way[2]).dot(out);
    let turn = vec![way[0], corner, way[3]];
    let from = way[2] + right * (line - 1.0);
    let mut ids = more_people(&mut w, 2 + to_fill(way[3].distance(from)));
    let ahead = ids.split_off(2);
    let straight = shoulder(&w, center, out, line + STOP_SHORT + 1.0 + FOLLOW_GAP, -80.0);
    // At the start of the green.
    until_red(&mut w, k, ap);
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    rider(&mut w, ids[0], 7, turn);
    rider(&mut w, ids[1], 7, straight);
    if w.rider_slot(ids[0]) != w.rider_slot(ids[1]) {
        let r = Rider { lane: 1, ..w.peds.riders.get(&ids[1]).copied().unwrap_or_default() };
        w.peds.riders.insert(ids[1], r);
    }
    assert_eq!(w.rider_slot(ids[0]), w.rider_slot(ids[1]), "one behind the other");
    let gone = (1..=60).find(|_| {
        full(&mut w, &ahead, from, right);
        run(&mut w, 1);
        out_of(w.citizens[ids[1]].pos, center, out) < -line
    });
    let minutes = gone.expect("straight on past the one who waits");
    assert!(minutes < ROOM_PATIENCE_TICKS, "at once, not when the first one gave up waiting: {minutes} minutes");
    assert!(out_of(w.citizens[ids[0]].pos, center, out) > line - 0.1, "the first one waits still");
}

/// Someone is always on a zebra: a queue before it gives way to them once,
/// not every row afresh when it gets to the front.
#[test]
fn a_queue_at_a_busy_zebra_gives_way_once() {
    let mut w = town();
    let at = w.place_crosswalk(Vec2::new(150.0, 0.0), CrossingUpgrade::None).expect("a zebra");
    let cr = w.crosswalk_at(at, 1.0).expect("its crossing");
    let mut ids = more_people(&mut w, 11);
    let walker = ids.pop().unwrap();
    let line = |x: f32| Vec2::new(x, w.roads.nearest_street(at).map(|(s, ..)| w.roads.segment(s).half_width()).unwrap() - crate::roads::SHOULDER * 0.5);
    let (stop, end) = (line(at.x - CROSSWALK_HALF - STOP_SHORT), line(280.0));
    let meets = line(at.x);
    for (row, two) in ids.chunks(2).enumerate() {
        stand(&mut w, two, stop - Vec2::X * (row as f32 * FOLLOW_GAP), Vec2::X);
        for &id in two {
            let r = w.peds.riders.get(&id).copied();
            let (seed, from) = (w.citizens[id].seed, w.citizens[id].pos);
            rider(&mut w, id, seed, vec![from, end]);
            w.peds.riders.extend(r.map(|r| (id, r)));
        }
    }
    let through = |w: &World| ids.iter().filter(|&&id| !w.citizens[id].activity.is_traveling() || w.citizens[id].pos.x > at.x).count();
    let gone = (1..=60).find(|_| {
        let c = &mut w.citizens[walker];
        (c.mode, c.pos, c.prev_pos) = (TravelMode::Walk, meets, meets);
        w.peds.walkers.insert(walker, crate::pedestrians::Walker { crossing: Some((cr, 1)), ..Default::default() });
        w.peds.occupants = vec![(cr, walker)];
        run(&mut w, 1);
        through(&w) == ids.len()
    });
    let minutes = gone.expect("all through");
    assert!(minutes >= RIDER_YIELD_PATIENCE_TICKS, "gave way first: {minutes} minutes");
    assert!(minutes < 3 * RIDER_YIELD_PATIENCE_TICKS, "five rows, {minutes} minutes: each gave way afresh");
}

/// A rider coming off a zebra stands in no queue behind those who wait to get
/// on it: they waited for the cars, the cars for the zebra to clear, and it
/// for them.
#[test]
fn who_comes_the_other_way_is_no_queue() {
    let mut w = town();
    let (cr, _, _, center, out) = arm(&w);
    let path = shoulder(&w, center, out, 60.0, -80.0);
    let d = (path[1] - path[0]).normalize();
    let ids: Vec<CitizenId> = w.citizens.keys().take(2).collect();
    rider(&mut w, ids[0], 7, path.clone());
    w.citizens[ids[0]].heading = d.to_angle();
    let tick = w.clock.tick;
    w.peds.riders.insert(ids[0], Rider { waiting: Some((cr, tick)), ..Default::default() });
    let feet = w.feet_begin();
    let at = path[0];
    assert_eq!(w.queue_right_ahead(ids[1], at - d * 1.5, d.to_angle(), &feet), 1, "behind the one at the line");
    assert_eq!(w.queue_right_ahead(ids[1], at + d * 1.5, (-d).to_angle(), &feet), 0, "face to face with them");
}

/// The way straight on is taken by a queue thirty meters long: whoever has
/// waited for room walks the bike on along the sidewalk, past it, and gets
/// on again where there is room.
#[test]
fn who_finds_no_room_walks_the_bike_on_past_the_queue() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let next = center - out * 140.0;
    w.add_road(&[next - out.perp() * 60.0, next, next + out.perp() * 60.0], 1, 1);
    run(&mut w, 1);
    let cr = (0..w.walk.crossings.len() as u32).find(|&k| w.peds.crossings[k as usize].signal.is_some() && w.walk.crossings[k as usize].mid.distance(center + out * 8.0) < 6.0).expect("the crosswalk over that arm");
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, center, out);
    let path = shoulder(&w, center, out, mid_out + CROSSWALK_HALF + STOP_SHORT + 0.5, -120.0);
    let d = (path[1] - path[0]).normalize();
    let far = on_path(&path, center, out, -(mid_out + CROSSWALK_HALF + 1.0));
    let mut ids = more_people(&mut w, 1 + to_fill(30.0));
    let ahead = ids.split_off(1);
    rider(&mut w, ids[0], 7, path.clone());
    let mut back_on = None;
    let mut walked = 0;
    for t in 0..90 {
        full(&mut w, &ahead, far, d);
        run(&mut w, 1);
        let afoot = w.peds.riders.get(&ids[0]).is_some_and(|r| r.afoot.is_some());
        walked += afoot as u32;
        if walked > 0 && !afoot {
            back_on = Some((t, out_of(w.citizens[ids[0]].pos, center, out)));
            break;
        }
    }
    let (t, at) = back_on.expect("walked past, and got back on");
    let end = -(mid_out + CROSSWALK_HALF + 1.0 + 28.0);
    assert!(at < end, "back on {at:.0} m out after {t} minutes, past the queue's end at {end:.0} m");
}

/// Held up between two others, with no room beside them either, a rider stays
/// where they stood, in the place abreast they stood in. (Gone over to the
/// other one they stood in whoever was there, and the next to ride up took the
/// place they had left: six on one point at the island's (-144,886).)
#[test]
fn who_can_go_nowhere_keeps_their_place() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], 1, 1);
    people(&mut w);
    let mut ids = more_people(&mut w, 1 + 2 * 24);
    let queue = ids.split_off(1);
    let (path, d) = (vec![Vec2::new(-100.0, -3.0), Vec2::new(100.0, -3.0)], Vec2::X);
    let at = path[0] + d * 60.0;
    // Half a bike's length before and behind them, and so on, on both sides.
    for (row, two) in queue.chunks(2).enumerate() {
        stand(&mut w, two, at + d * FOLLOW_GAP * (2.25 - 0.5 * row as f32), d);
    }
    let feet = w.feet_begin();
    let mut r = Rider::default();
    let legs = [r.on_leg(&mut w, &path, 1, at, feet.city)];
    r.stands_at(&w, &path, 1, at);
    for slot in [0, 1] {
        let b = w.room_to_ride(ids[0], &r, &path, &[(at, 1), (at, 1)], &legs, d.to_angle(), &feet, Ending { stood: Some(slot), ..Default::default() }).expect("a place");
        assert_eq!((b.slot, b.pos), (slot, at), "stood in place {slot}");
    }
}

/// Crowded together high up on a ramp as steep as a stair, riders back off
/// each to a place of their own further down it. (They looked for one at the
/// level they stood at, and whoever stood lower down was not there: two
/// hundred ended on one point at the foot of the island's ramp (-234,866).)
#[test]
fn riders_crowded_on_a_steep_ramp_back_off_each_to_a_place_of_their_own() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], 1, 1);
    let had = w.project.take();
    let points = vec![Vec2::ZERO, Vec2::new(0.0, 26.0), Vec2::new(0.0, 160.0)];
    w.add_gesture(Gesture::Road { points, lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: RoadKind::Path, elevation: vec![0.0, 14.0, 14.0], car_only: None });
    w.implement();
    w.project = had;
    people(&mut w);
    let ids = more_people(&mut w, 8);
    let d = Vec2::Y;
    let path = [0.0, 26.0, 160.0].map(|y| d.perp() * 0.75 + d * y).to_vec();
    let at = path[0] + d * 22.0;
    let up = |w: &World, p: Vec2| w.level_over_ground(TravelMode::Bike, &path, 1, p);
    assert!(up(&w, at) - up(&w, at - d * 5.0) > 3.0, "a steep ramp: {:.1} m up, {:.1} m up five meters back", up(&w, at), up(&w, at - d * 5.0));
    let feet = w.feet_begin();
    let mut places: Vec<Vec2> = Vec::new();
    for &id in &ids {
        let mut r = Rider::default();
        let legs = [r.on_leg(&mut w, &path, 1, at, feet.city)];
        r.stands_at(&w, &path, 1, at);
        let stood = Some(bike_slot(id, r.lane));
        let b = w.room_to_ride(id, &r, &path, &[(at, 1), (at, 1)], &legs, d.to_angle(), &feet, Ending { stood, ..Default::default() }).expect("a place on the ramp");
        r.stands_at(&w, &path, 1, b.pos);
        let p = b.pos + crate::rider_pose::abreast(b.slot, d);
        w.peds.room.bike(id, p, d, p, d, r.over);
        assert!(places.iter().all(|q| q.distance(p) > 0.6), "rider {} in somebody's place {:.1} m back", places.len(), p.distance(at));
        places.push(p);
    }
}

/// Riders on one point in a queue so close that there is no free place in it
/// spread out in it, each to where the others are furthest. (With each place
/// as full as the next they stayed where they were, one on the other: 26 at
/// the line of DC2's junction (-93,138), where the light lets few through.)
#[test]
fn riders_on_one_point_in_a_full_queue_spread_out() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], 1, 1);
    people(&mut w);
    let mut ids = more_people(&mut w, 6 + 2 * 24);
    let queue = ids.split_off(6);
    let (path, d) = (vec![Vec2::new(-100.0, -3.0), Vec2::new(100.0, -3.0)], Vec2::X);
    let at = path[0] + d * 60.0;
    for (row, two) in queue.chunks(2).enumerate() {
        stand(&mut w, two, at + d * (3.6 - 0.9 * row as f32), d);
    }
    let feet = w.feet_begin();
    let mut places: Vec<Vec2> = Vec::new();
    for &id in &ids {
        let mut r = Rider::default();
        let legs = [r.on_leg(&mut w, &path, 1, at, feet.city)];
        r.stands_at(&w, &path, 1, at);
        let stood = Some(bike_slot(id, r.lane));
        let b = w.room_to_ride(id, &r, &path, &[(at, 1), (at, 1)], &legs, d.to_angle(), &feet, Ending { stood, ..Default::default() }).expect("a place");
        let p = b.pos + crate::rider_pose::abreast(b.slot, d);
        w.peds.room.bike(id, p, d, p, d, r.over);
        assert!(p.distance(at) < GIVE_WAY + 1.0, "{:.1} m back in the queue", p.distance(at));
        places.push(p);
    }
    let nearest = places.iter().enumerate().flat_map(|(k, p)| places[..k].iter().map(move |q| q.distance(*p))).fold(f32::MAX, f32::min);
    assert!(nearest > 0.4, "two of them {nearest:.2} m from each other: {places:?}");
}

/// Eight people walk their bikes to one end of a crosswalk and wait for the
/// light: each in a place of their own at the curb, as everybody who waits
/// there does; and all of them get over.
#[test]
fn who_walks_a_bike_waits_at_the_curb_like_everybody() {
    let mut w = town();
    let (cr, k, ap, _, out) = arm(&w);
    let [a, b] = [w.walk.crossings[cr as usize].a, w.walk.crossings[cr as usize].b].map(|n| w.walk.nodes[n as usize].pos);
    let ids = more_people(&mut w, 8);
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    for &id in &ids {
        rider(&mut w, id, 7, vec![a + out * 4.0, a, b, b + out * 60.0]);
        w.peds.riders.insert(id, Rider { afoot: Some(b), ..Default::default() });
    }
    let mut most = 0;
    let over = (0..80).find(|t| {
        run(&mut w, 1);
        let stood: Vec<CitizenId> = ids.iter().copied().filter(|id| w.peds.riders.get(id).is_some_and(|r| r.waiting.is_some())).collect();
        most = most.max(stood.len());
        assert_eq!(inside_each_other(&w, &stood), 0, "minute {t}");
        ids.iter().all(|&id| !w.citizens[id].activity.is_traveling() || (w.citizens[id].pos - b).dot(out) > 2.0)
    });
    assert!(most >= 6, "they waited there together: {most}");
    assert!(over.is_some(), "all of them over, and on: {:?}", ids.iter().map(|&id| w.citizens[id].pos).collect::<Vec<_>>());
}

/// Twelve riders come out of one door, one a minute, to a street whose bike
/// lane is full from before the door to forty meters on: they stand by the
/// door, each in a place of their own, and then walk their bikes on past those
/// in line. (All of them stood on the point they had come out at: a hundred at
/// a station's exit at DC2's camp (771,159).)
#[test]
fn who_comes_out_to_a_full_street_waits_by_the_door() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let path = shoulder(&w, center, out, 230.0, 20.0);
    let d = (path[1] - path[0]).normalize();
    let on = path[0] + d * 40.0;
    let door = on + d.perp() * (crate::roads::SHOULDER * 0.5 + crate::zoning::SIDEWALK);
    let mut ids = more_people(&mut w, 12 + to_fill(52.0) + 2 * 19);
    let block = ids.split_off(12 + to_fill(52.0));
    let ahead = ids.split_off(12);
    let (mut most, mut by_the_door) = (0, 0);
    for t in 0..90 {
        if let Some(&id) = ids.get(t) {
            rider(&mut w, id, 100 + t as u64, vec![on, path[1]]);
            (w.citizens[id].pos, w.citizens[id].prev_pos) = (door, door);
        }
        full(&mut w, &ahead, on - d * 12.0, d);
        crowd(&mut w, &block, on + d * 40.0, d);
        run(&mut w, 1);
        let here = &ids[..(t + 1).min(12)];
        most = most.max(inside_each_other(&w, here));
        by_the_door = by_the_door.max(here.iter().filter(|&&id| w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(door) < 5.0).count());
    }
    let left: Vec<Vec2> = ids.iter().map(|&id| &w.citizens[id]).filter(|c| c.activity.is_traveling() && (c.pos - on).dot(d) < 40.0).map(|c| c.pos).collect();
    assert!(by_the_door >= 4, "they waited there together: {by_the_door}");
    assert!(left.is_empty(), "still there: {left:?}, by the door at {door}");
    assert!(most <= 1, "{most} pairs inside each other");
}

/// Four riders come out of a door to a queue with no free place in it: they
/// wait a while for one, and then squeeze in, each between two others. (Those
/// in it closed up at once, and nobody beside the road ever found one: 156 of
/// them on the island at (28,531).)
#[test]
fn who_waits_by_the_door_squeezes_into_a_full_queue() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let path = shoulder(&w, center, out, 290.0, 20.0);
    let d = (path[1] - path[0]).normalize();
    let on = path[0] + d * 60.0;
    let door = on + d.perp() * (crate::roads::SHOULDER * 0.5 + crate::zoning::SIDEWALK);
    let mut ids = more_people(&mut w, 4 + to_fill(80.0));
    let queue = ids.split_off(4);
    for (k, &id) in ids.iter().enumerate() {
        rider(&mut w, id, 100 + k as u64, vec![on, path[1]]);
        (w.citizens[id].pos, w.citizens[id].prev_pos) = (door, door);
    }
    let everybody: Vec<CitizenId> = ids.iter().chain(&queue).copied().collect();
    let mut got_in = [None; 4];
    for t in 0..SQUEEZE_IN_AFTER + 4 {
        full(&mut w, &queue, on - d * 40.0, d);
        run(&mut w, 1);
        assert_eq!(inside_each_other(&w, &everybody), 0, "minute {t}: on somebody's place");
        for (n, &id) in ids.iter().enumerate() {
            if w.roads.on_asphalt(w.citizens[id].pos) {
                got_in[n].get_or_insert(t);
            }
        }
    }
    assert!(got_in.iter().all(|t| t.is_some_and(|t| t >= SQUEEZE_IN_AFTER)), "in the road after {got_in:?} minutes");
}

/// One rider waits by a door beside a crosswalk for the light, to go over it, and
/// nine more come out of that door; two who are on the crosswalk ride to it. They
/// get in, and those who wait stand each in a place of their own, facing the
/// crosswalk, and go when they may. (Behind the first they could not ride at all,
/// and all stood on one point, facing the way they had come by. Whoever came over
/// stood on the crosswalk behind them, the cars stood for those, and they waited
/// for the cars: eighty riders, for four hours, at blas62's (232,537).)
#[test]
fn who_waits_by_a_door_at_a_crosswalk_lets_in_who_comes_over_it() {
    let mut w = town();
    let (cr, k, ap, ..) = arm(&w);
    let c = &w.walk.crossings[cr as usize];
    let (mid, a, b) = (c.mid, w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
    let u = (a - b).normalize();
    // (The one who waits stands less than a gap from the door.)
    let (door, far) = (a + u * 0.3, b - u * 12.0);
    assert!(door.distance(far) > w.config.bike_speed, "their first point is further than a minute's ride");
    let mut ids = more_people(&mut w, 12);
    let come = ids.split_off(10);
    for walk in [true, false] {
        while w.traffic.peds.walk_shown(k, ap) != walk {
            run(&mut w, 1);
        }
    }
    let set_off = |w: &mut World, who: std::ops::Range<usize>| {
        for n in who {
            let id = ids[n];
            rider(w, id, 100 + n as u64, vec![far, far - u * 200.0]);
            let c = &mut w.citizens[id];
            (c.pos, c.prev_pos, c.heading) = (door, door, u.to_angle());
        }
    };
    set_off(&mut w, 0..1);
    let (mut all_wait, mut left) = (false, None);
    for t in 0..60 {
        if t == 1 {
            set_off(&mut w, 1..10);
            for (n, &id) in come.iter().enumerate() {
                rider(&mut w, id, 110 + n as u64, vec![mid, door]);
            }
        }
        run(&mut w, 1);
        assert!(t < 3 || come.iter().all(|&id| !w.citizens[id].activity.is_traveling()), "minute {t}: on the crosswalk still, {:?}", come.iter().map(|&id| w.citizens[id].pos).collect::<Vec<_>>());
        let here: Vec<CitizenId> = ids[..if t == 0 { 1 } else { 10 }].iter().copied().filter(|&id| (w.citizens[id].pos - mid).dot(u) > 0.0).collect();
        let back: Vec<f32> = here.iter().map(|&id| Vec2::from_angle(w.citizens[id].heading).dot(u)).collect();
        assert!(back.iter().all(|&b| b < 0.0), "minute {t}: facing the way they came: {back:.1?}");
        assert_eq!(inside_each_other(&w, &here), 0, "minute {t}: on one point by the door");
        all_wait |= here.len() == ids.len();
        if t > 0 && here.is_empty() {
            left = Some(t);
            break;
        }
    }
    assert!(all_wait && left.is_some(), "all ten waited there: {all_wait}, and left after {left:?}");
}

/// A rider sets off from a bench in a park, sixty meters from the street, and
/// two people stand right where their first minute's ride ends: they stop a
/// little short of them, and are at the street a few minutes later. (They took
/// the bench for a door by a full street, and waited there for eight hours.)
#[test]
fn who_sets_off_far_from_the_street_rides_up_to_it() {
    let mut w = town();
    let (.., center, out) = arm(&w);
    let path = shoulder(&w, center, out, 160.0, 20.0);
    let d = (path[1] - path[0]).normalize();
    let bench = path[0] + d.perp() * 60.0;
    let mut ids = more_people(&mut w, 3);
    let me = ids.remove(0);
    let set_off = |w: &mut World| {
        rider(w, me, 7, path.clone());
        (w.citizens[me].pos, w.citizens[me].prev_pos) = (bench, bench);
    };
    set_off(&mut w);
    run(&mut w, 1);
    let end = w.citizens[me].pos;
    set_off(&mut w);
    let mut there = None;
    for t in 0..8 {
        crowd(&mut w, &ids, end, -d.perp());
        run(&mut w, 1);
        let short = bench.distance(end) - bench.distance(w.citizens[me].pos);
        assert!(short < GIVE_WAY + 0.5, "minute {t}: {short:.1} m short of where the two stand");
        assert!(t > 0 || short > 1.0, "right onto the two there: {short:.1} m short");
        if w.roads.on_asphalt(w.citizens[me].pos) {
            there.get_or_insert(t);
        }
    }
    assert!(there.is_some(), "at the street: {}", w.citizens[me].pos);
}

/// Riders come down a footbridge's stairs beside an avenue whose bike lane is
/// full, from before the foot to fifty meters on: they wheel their bikes on
/// along the sidewalk and get on past the queue. (At DC2 (-179,-488) sixty of
/// them stood on the last three meters of the stairs.)
#[test]
fn who_finds_no_room_beside_the_stairs_walks_on() {
    let mut w = bridged_path();
    w.add_road(&[Vec2::new(150.0, -100.0), Vec2::new(150.0, 100.0)], 1, 1);
    run(&mut w, 1);
    let way = ride_over(&w, Vec2::new(0.0, -160.0), Vec2::new(300.0, 0.0));
    let down = way.iter().rposition(|&p| w.walk.level_at_node(p) > 0.0).unwrap();
    let k = (down + 1..way.len() - 1).find(|&k| way[k].distance(way[k + 1]) > 80.0).expect("on along the avenue");
    let (on, d) = (way[k], (way[k + 1] - way[k]).normalize());
    let mut ids = more_people(&mut w, 12 + to_fill(70.0) + 2 * 19);
    let block = ids.split_off(12 + to_fill(70.0));
    let ahead = ids.split_off(12);
    let mut most = 0;
    for t in 0..90 {
        crowd(&mut w, &block, on + d * 50.0, d);
        if let Some(&id) = ids.get(t) {
            rider(&mut w, id, 100 + t as u64, way.clone());
        }
        full(&mut w, &ahead, on - d * 20.0, d);
        run(&mut w, 1);
        most = most.max(inside_each_other(&w, &ids[..(t + 1).min(12)]));
    }
    let left: Vec<Vec2> = ids.iter().map(|&id| &w.citizens[id]).filter(|c| c.activity.is_traveling() && (c.pos - on).dot(d) < 48.0).map(|c| c.pos).collect();
    assert!(left.is_empty(), "still this side of the queue's end: {left:?}, which starts by {on}");
    assert!(most <= 1, "{most} pairs inside each other");
}

/// From a door in the middle of a block to another around the corner: along
/// both streets on the bike line, and across the sidewalk only in front of
/// the door. (From the last corner it went straight to the door, slantwise
/// through the car lane for a block.)
#[test]
fn a_ride_keeps_to_its_line_right_up_to_the_door() {
    let w = town();
    let doors = [(Vec2::new(-150.0, 9.0), Vec2::new(9.0, -150.0)), (Vec2::new(-150.0, -9.0), Vec2::new(-9.0, 220.0)), (Vec2::new(9.0, -40.0), Vec2::new(260.0, 9.0)), (Vec2::new(-250.0, -9.0), Vec2::new(-100.0, 9.0))];
    for (a, b) in doors {
        let path = w.ride_route(a, b).expect("a ride");
        let points: Vec<Vec2> = std::iter::once(a).chain(path.iter().copied()).collect();
        for z in points.windows(2) {
            let leg = z[1] - z[0];
            let slant = (leg.x.abs().min(leg.y.abs())) / leg.length().max(1e-3);
            assert!(leg.length() < 12.0 || slant < 0.02, "from {a} to {b}, slantwise from {} to {}: {points:?}", z[0], z[1]);
        }
        assert!(path.last().is_some_and(|p| p.distance(b) < 0.01), "to the door");
    }
}
