//! [r26-movebugs] Walkers and riders off a tunnel set to Cars only
//! (PT31-22), deliveries that circled for days (PT31-17) and cars ordered
//! from out of town coming in as a night convoy (PT31-24).

use super::*;
use crate::vehicle::{CarEvent, CarPlace, Errand, ParkKind};
use crate::world::test_util::{finish_all, run, square};

const T: f32 = crate::roads::TUNNEL_DEPTH;

fn flat_world() -> World {
    World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::default() })
}

/// Two east-west streets 400 m apart joined by a Mixed street tunnel (as
/// `elevation_tests::walk_tunnel_town`): the only way between them (a
/// street round the east end is added by `way_round`).
fn mixed_tunnel_town() -> (World, GestureId) {
    let mut w = flat_world();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, 400.0), Vec2::new(400.0, 400.0)], 1, 1);
    let pts = vec![Vec2::new(-300.0, 0.0), Vec2::new(-300.0, -130.0), Vec2::new(0.0, -130.0), Vec2::new(0.0, 530.0), Vec2::new(150.0, 530.0), Vec2::new(150.0, 400.0)];
    let had = w.project.take();
    let id = w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: vec![0.0, T, T, T, T, 0.0], car_only: Some(false) });
    w.implement();
    w.project = had;
    (w, id)
}

fn way_round(w: &mut World) {
    w.add_road(&[Vec2::new(400.0, 0.0), Vec2::new(400.0, 400.0)], 1, 1);
}

fn set_use(w: &mut World, id: GestureId, car_only: bool) {
    let Some(Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, .. }) = w.gesture(id) else { panic!("a road") };
    let had = w.project.take();
    w.set_gesture(id, Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only: Some(car_only) }, true);
    w.implement();
    w.project = had;
}

/// On the long bore's line (x = 0 between the two streets).
fn over_bore(p: Vec2) -> bool {
    p.x.abs() < 12.0 && p.y > 40.0 && p.y < 360.0
}

fn traveller(w: &mut World, seed: u64, mode: TravelMode, path: Vec<Vec2>, idx: usize) -> CitizenId {
    let pos = path[idx - 1].lerp(path[idx], 0.5);
    let mut c = Citizen::newcomer(format!("T{seed}"), seed, 30, None, None, pos, 0);
    c.mode = mode;
    c.prev_pos = pos;
    c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx };
    c.next_decision_tick = u64::MAX;
    w.citizens.insert(c)
}

/// [r26-movebugs] (PT31-22) Harvey set a Mixed street tunnel to Cars only
/// on DC2 (day 53): the walkers and riders already on their way kept the
/// points they had planned along it and went on along its line over the
/// ground, through the buildings, wearing a trail (the height lookup no
/// longer found the tunnel). Now everyone whose way used it is sent on by
/// an open way (those down in it come up at its nearest portal), nobody
/// new routes through it, and nobody is ever on its line.
#[test]
fn walkers_and_riders_in_a_tunnel_set_to_cars_only_leave_its_line() {
    let (mut w, id) = mixed_tunnel_town();
    let (south, north) = (Vec2::new(-200.0, 0.0), Vec2::new(200.0, 400.0));
    // A walker on the walk graph's way through the bore, and one about to
    // enter it; a rider down in the bore.
    let (pts, _) = w.walk.route(w.walk.nodes[w.walk.nearest(south, 150.0).unwrap() as usize].pos, w.walk.nodes[w.walk.nearest(north, 150.0).unwrap() as usize].pos).expect("a walk through the tunnel");
    let in_bore = pts.windows(2).position(|l| over_bore(l[0].lerp(l[1], 0.5)) && l[0].y.min(l[1].y) < 200.0).expect("a leg in the bore") + 1;
    assert!(w.walk.level_at_node(pts[in_bore]) < 0.0, "the walk through the tunnel is down in it");
    let mut walk_path = pts.clone();
    walk_path.push(north);
    let a = traveller(&mut w, 1, TravelMode::Walk, walk_path.clone(), in_bore);
    let b = traveller(&mut w, 2, TravelMode::Walk, walk_path, 1);
    let na = w.roads.node_near(Vec2::new(-300.0, 0.0), 0.5).unwrap();
    let nb = w.roads.node_near(Vec2::new(150.0, 400.0), 0.5).unwrap();
    let nodes = w.roads.bike_path(na, nb).expect("a ride through the tunnel");
    let mut ride = w.route_path(&nodes, TravelMode::Bike);
    ride.push(north);
    let r_bore = ride.windows(2).position(|l| over_bore(l[0].lerp(l[1], 0.5)) && l[0].y.min(l[1].y) < 250.0).expect("a ride leg in the bore") + 1;
    let r = traveller(&mut w, 3, TravelMode::Bike, ride, r_bore);
    assert!(w.citizen_in_tunnel(&w.citizens[a]) && w.citizen_in_tunnel(&w.citizens[r]), "down in the Mixed tunnel");
    // A way round at the surface opens; the tunnel's walkers carry on.
    way_round(&mut w);
    assert!(w.citizen_in_tunnel(&w.citizens[a]) && w.citizen_in_tunnel(&w.citizens[r]), "still down in the Mixed tunnel");
    assert_eq!(w.peds.closed_way_reroutes_total, 0, "nobody's way closed yet: {:?} (a {a:?} b {b:?} r {r:?})", w.peds.closed_way_moves);

    set_use(&mut w, id, true);
    // Nobody new is routed through it.
    assert!(w.walk.nodes.iter().all(|n| n.level >= 0.0), "no walkway left in the bore");
    assert!(w.roads.bike_path(na, nb).is_none_or(|p| p.windows(2).all(|q| w.roads.neighbors(q[0]).all(|(n, s)| n != q[1] || !w.roads.segment(s).tunnel))), "no ride through it");
    if let Some((route, _)) = w.walk.route(south, north) {
        assert!(route.iter().all(|p| !over_bore(*p)), "the walk goes round at the surface");
    }
    // Everyone who was using it goes on by another way (or stops and
    // decides again): nobody in or over the bore, nothing ahead along it.
    let check = |w: &World, when: &str| {
        for &id in &[a, b, r] {
            let Some(c) = w.citizens.get(id) else { continue };
            let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
            assert!(!over_bore(c.pos), "{when}: {:?} {} is on the closed tunnel's line at {}", c.mode, c.name, c.pos);
            for l in path[*idx..].windows(2) {
                assert!(!over_bore(l[0].lerp(l[1], 0.5)), "{when}: {} still means to go along the closed tunnel ({} -> {})", c.name, l[0], l[1]);
            }
        }
    };
    check(&w, "right after");
    assert!(w.peds.closed_way_reroutes_total >= 3, "all three sent on ({})", w.peds.closed_way_reroutes_total);
    let mut minds = crate::mind::IdleMind;
    for t in 0..240 {
        w.tick(&mut minds);
        check(&w, &format!("tick {t}"));
    }
    // No trail worn over the bore.
    for y in (60..=340).step_by(20) {
        assert_eq!(w.foot_wear.at(Vec2::new(0.0, y as f32)), 0.0, "a trail worn over the tunnel at y {y}");
    }
}

/// [r47-cross] Whoever has to take another way because theirs changes farther on goes on along the
/// stretch they are on, or turns around on it; who waits at a crosswalk goes on waiting there.
/// (They went on from the nearest point of the walk graph. In a long tunnel, with none within
/// 30 m, they came up on the street overhead or stopped.)
#[test]
fn a_way_that_changes_farther_on_leaves_walkers_on_the_stretch_they_are_on() {
    let (mut w, _) = mixed_tunnel_town();
    let end = Vec2::new(390.0, 400.0);
    let (south, north) = (Vec2::new(-200.0, 0.0), w.walk.nodes[w.walk.nearest(end, 60.0).unwrap() as usize].pos);
    let (pts, _) = w.walk.route(w.walk.nodes[w.walk.nearest(south, 150.0).unwrap() as usize].pos, north).expect("a walk through the tunnel");
    let in_bore = pts.windows(2).position(|l| over_bore(l[0].lerp(l[1], 0.5))).expect("a leg in the bore") + 1;
    let crossing = pts.windows(2).position(|l| w.walk.crossing_between(l[0], l[1]).is_some()).expect("a crosswalk on the way") + 1;
    let mut path = pts.clone();
    path.push(end);
    let ids = [in_bore, crossing].map(|k| traveller(&mut w, k as u64, TravelMode::Walk, path.clone(), k));
    // (At the curb, not out on the crosswalk.)
    (w.citizens[ids[1]].pos, w.citizens[ids[1]].prev_pos) = (path[crossing - 1], path[crossing - 1]);
    let leg = |w: &World, id: CitizenId| match &w.citizens[id].activity {
        Activity::Traveling { path, idx, .. } if *idx > 0 => (path[*idx - 1], path[*idx]),
        a => panic!("not on their way: {a:?}"),
    };
    let was = ids.map(|id| (leg(&w, id), w.citizens[id].pos));
    // The end of the street they are bound for becomes a corner: on as they were.
    way_round(&mut w);
    assert_eq!(w.peds.closed_way_reroutes_total, 2, "both sent on");
    for (id, (on, pos)) in ids.into_iter().zip(was) {
        assert_eq!((leg(&w, id), w.citizens[id].pos), (on, pos), "on along their stretch");
    }
    assert!(w.citizen_in_tunnel(&w.citizens[ids[0]]), "still down in the tunnel");
    // The street they come up to is taken away as far as that corner: back through the tunnel.
    let northern = |g: &Gesture| matches!(g, Gesture::Road { points, .. } if points[0] == Vec2::new(-400.0, 400.0));
    let street = w.master.gestures.iter().find(|(_, g)| northern(g)).map(|(&id, _)| id).expect("the northern street");
    let had = w.project.take();
    assert!(w.remove_road_piece(street, 600.0, 700.0) > 0);
    w.implement();
    w.project = had;
    let ((a, b), pos) = was[0];
    assert_eq!((leg(&w, ids[0]), w.citizens[ids[0]].pos), ((b, a), pos), "turned around where they were");
    assert!(w.citizen_in_tunnel(&w.citizens[ids[0]]), "and still down in the tunnel");
}

/// [r26-movebugs] (PT31-22) Down in a Mixed tunnel a walker wears nothing
/// into the ground above.
#[test]
fn walking_through_a_tunnel_wears_no_trail_above_it() {
    let (mut w, _) = mixed_tunnel_town();
    let (south, north) = (Vec2::new(-200.0, 0.0), Vec2::new(300.0, 400.0));
    let (pts, _) = w.walk.route(w.walk.nodes[w.walk.nearest(south, 150.0).unwrap() as usize].pos, w.walk.nodes[w.walk.nearest(north, 150.0).unwrap() as usize].pos).expect("a walk through the tunnel");
    let in_bore = pts.windows(2).position(|l| over_bore(l[0].lerp(l[1], 0.5))).expect("a leg in the bore") + 1;
    let mut path = pts.clone();
    path.push(north);
    traveller(&mut w, 5, TravelMode::Walk, path, in_bore);
    let mut minds = crate::mind::IdleMind;
    for _ in 0..120 {
        w.tick(&mut minds);
    }
    for y in (60..=340).step_by(20) {
        assert_eq!(w.foot_wear.at(Vec2::new(0.0, y as f32)), 0.0, "a trail over the tunnel at y {y}");
    }
}

/// Homes along a street with kerb parking, no shop (so no dealer in town:
/// cars come from out of town).
fn home_town() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
    w.add_zone(square(-200.0, 10.0, 190.0), LandUse::Residential);
    run(&mut w, 12 * 60);
    finish_all(&mut w);
    run(&mut w, 60);
    w
}

fn carless_residents(w: &mut World, n: usize) -> Vec<CitizenId> {
    let ids: Vec<CitizenId> = w.citizens.iter().filter(|(_, c)| c.home.is_some() && c.can_work()).map(|(id, _)| id).take(n).collect();
    for &id in &ids {
        if let Some(vid) = w.citizens[id].car {
            if let CarPlace::Driving(cid) = w.vehicles.cars[vid].place {
                w.traffic.remove_car(cid);
                w.vehicles.cars[vid].place = CarPlace::Driving(crate::traffic::CarId::default());
            }
            w.drop_car(vid, CarEvent::Sold);
        }
        let home = w.citizens[id].home.unwrap();
        let c = &mut w.citizens[id];
        c.activity = Activity::AtHome;
        c.inside = Some(home);
        c.next_decision_tick = u64::MAX;
    }
    ids
}

/// [r26-movebugs] (PT31-24) Cars bought from out of town at midnight are
/// not driven in at once (a convoy of 15+ queued at one off-ramp at 04:24
/// on Harvey's DC2): they wait on order and come in during the day, each
/// in an hour of its own, a few an hour to one part of town.
#[test]
fn cars_ordered_from_out_of_town_come_in_through_the_day_not_at_night() {
    let mut w = home_town();
    assert!(w.dealer_near(Vec2::new(100.0, 100.0)).is_none(), "no dealer in town");
    let buyers = carless_residents(&mut w, 8);
    assert!(buyers.len() >= 3, "residents to buy cars ({})", buyers.len());
    // Midnight.
    while w.clock.minute_of_day() != 0 {
        w.clock.advance();
    }
    let model = crate::vehicle::VehicleModel::default();
    let on_road0 = w.traffic.cars.values().filter(|c| c.errand == Errand::Deliver).count();
    for &b in &buyers {
        w.buy_car(b, model, 300.0).expect("ordered");
        let vid = w.citizens[b].car.expect("theirs");
        assert!(w.car_on_order(vid), "on order, not on the road");
    }
    assert_eq!(w.traffic.cars.values().filter(|c| c.errand == Errand::Deliver).count(), on_road0, "none set off at midnight");
    // Overnight none comes; through the day all do, never more than the
    // cap an hour to one part of town.
    let mut by_hour: BTreeMap<u64, usize> = BTreeMap::new();
    let mut out: std::collections::HashSet<CitizenId> = Default::default();
    for _ in 0..(24 * 60) {
        run(&mut w, 1);
        for &b in &buyers {
            // (Gone: delivered and sold again, or left near the home.)
            if w.citizens[b].car.is_none_or(|vid| !w.car_on_order(vid)) && out.insert(b) {
                *by_hour.entry(w.clock.hour()).or_default() += 1;
            }
        }
    }
    assert_eq!(out.len(), buyers.len(), "all delivered within the day: {by_hour:?}");
    assert!(by_hour.keys().all(|h| (8..20).contains(h)), "only in the day: {by_hour:?}");
    // (All in one or two parts of town: at most four an hour to each.)
    assert!(by_hour.values().all(|n| *n <= 8), "spread over the hours: {by_hour:?}");
    assert!(by_hour.len() >= 2, "not all in one hour: {by_hour:?}");
}

/// [r26-movebugs] (PT31-17) A delivery that finds no space at the new
/// owner's home looks round the home (not round wherever its circuit
/// left it), its hunt counted by the car's own clock, and once overdue it
/// is left near the home and the owner told: a delivered pickup circled
/// Harvey's city for 3.7 days.
#[test]
fn an_overdue_delivery_is_left_near_the_owners_home() {
    let mut w = home_town();
    let buyer = carless_residents(&mut w, 1)[0];
    let model = crate::vehicle::VehicleModel::default();
    w.buy_car(buyer, model, 300.0).expect("ordered");
    let vid = w.citizens[buyer].car.unwrap();
    // Drive it in now, then pretend it has been out for hours, hunting.
    assert!(w.drive_order_in(vid), "a way in");
    let CarPlace::Driving(cid) = w.vehicles.cars[vid].place else { panic!("on the road") };
    // ([r45-crew] Behind whoever else comes in there just now.)
    for _ in 0..30 {
        if w.traffic.cars[cid].entering {
            w.traffic.step(1.0, 4);
        }
    }
    assert!(!w.traffic.cars[cid].entering, "it came in: {:?}", w.traffic.stop_reason(cid));
    let home = w.citizens[buyer].home.unwrap();
    assert_eq!(w.delivery_home(cid), Some(home));
    // The journey shows the home as where it is going.
    let j = w.car_journey(cid).expect("a journey");
    assert!(j.to.is_some_and(|p| p.building == Some(home)), "to the owner's home");
    // Hunting: still a delivery to that home, counted by the car's clock.
    let tick = w.clock.tick;
    {
        let c = &mut w.traffic.cars[cid];
        c.errand = Errand::Search { tries: 2 };
        c.drive.hunt_since = tick.saturating_sub(super::cars::HUNT_GIVE_UP + 5).max(1);
    }
    assert_eq!(w.delivery_home(cid), Some(home), "still the home while it looks for a space");
    assert!(w.hunted_for(&w.traffic.cars[cid], tick) > super::cars::HUNT_GIVE_UP);
    w.finish_overdue_deliveries();
    let spot = *w.vehicles.cars[vid].spot().expect("left parked");
    let at = w.building_entrance(home).unwrap();
    assert!(spot.pos.distance(at) < 300.0, "near home: {} vs {at}", spot.pos);
    assert_ne!(spot.kind, ParkKind::Dealer);
    assert!(w.citizens[buyer].memories.iter().any(|m| m.text.contains("new car came at last")), "the owner is told");
    assert_eq!(w.vehicles.stats.deliveries_left_near_home_total, 1);
}

/// [r26-movebugs] (PT31-22, review) A rider at a street corner right over
/// a Cars-only tunnel, on a short leg that happens to point along the
/// bore, is on the street, not in the tunnel: a walk-graph rebuild leaves
/// them where they are. On DC2 such riders were taken for riders down in
/// the bore and moved 115-234 m to its portal on every load.
#[test]
fn a_rider_at_a_corner_over_a_cars_only_tunnel_is_not_moved_to_its_portal() {
    let (mut w, id) = mixed_tunnel_town();
    set_use(&mut w, id, true);
    // On the street at y = 400, right over the bore (x = 0), turning north.
    let path = vec![Vec2::new(-1.0, 401.0), Vec2::new(-0.5, 403.0), Vec2::new(-30.0, 403.0), Vec2::new(-200.0, 403.0)];
    let r = traveller(&mut w, 7, TravelMode::Bike, path.clone(), 1);
    let at = w.citizens[r].pos;
    let before = w.peds.closed_way_reroutes_total;
    way_round(&mut w);
    let c = &w.citizens[r];
    assert!(c.pos.distance(at) < 0.01, "not moved: {} -> {}", at, c.pos);
    assert!(matches!(&c.activity, Activity::Traveling { path: p, .. } if *p == path), "the ride kept");
    assert!(w.peds.closed_way_moves.iter().all(|m| m.id != r), "not sent on");
    // Nobody in the city was moved far by the rebuild.
    assert!(w.peds.closed_way_moves.iter().all(|m| m.from.distance(m.to) < 20.0 || m.way.is_some()), "{:?}", w.peds.closed_way_moves);
    let _ = before;
}

/// [r38-edit] (round 33 review) A rider on one leg along the bore from the
/// street at one end to the street at the other, as a ride through a
/// tunnel laid in one piece is: sent on when the tunnel closes (both ends
/// of the leg are on open streets, so the leg was taken for one up on the
/// ground).
#[test]
fn a_rider_on_one_leg_from_portal_to_portal_is_sent_on_when_the_tunnel_closes() {
    let (mut w, id) = mixed_tunnel_town();
    way_round(&mut w);
    let path = vec![Vec2::new(0.0, 0.0), Vec2::new(0.0, 400.0), Vec2::new(-200.0, 400.0)];
    let r = traveller(&mut w, 8, TravelMode::Bike, path, 1);
    assert!(w.citizen_in_tunnel(&w.citizens[r]), "down in the bore");
    set_use(&mut w, id, true);
    assert!(w.peds.closed_way_moves.iter().any(|m| m.id == r), "sent on");
    let c = &w.citizens[r];
    assert!(!over_bore(c.pos), "out of the closed bore: at {}", c.pos);
    if let Activity::Traveling { path, idx, .. } = &c.activity {
        assert!(path[*idx..].windows(2).all(|l| !over_bore(l[0].lerp(l[1], 0.5))), "nothing ahead along it: {path:?}");
    }
}

/// [r26-movebugs] (PT31-17, review) A delivery with no driver that finds
/// no space at the owner's home starts its own hunt clock in
/// `look_for_space` (it used the driver's, and a delivery has none, so
/// its hunt never timed out), and once that clock passes `HUNT_GIVE_UP`
/// it is left near the home.
#[test]
fn a_driverless_delivery_hunts_by_its_own_clock_and_gives_up() {
    let mut w = home_town();
    let buyer = carless_residents(&mut w, 1)[0];
    let model = crate::vehicle::VehicleModel::default();
    w.buy_car(buyer, model, 300.0).expect("ordered");
    let vid = w.citizens[buyer].car.unwrap();
    assert!(w.drive_order_in(vid), "a way in");
    let CarPlace::Driving(cid) = w.vehicles.cars[vid].place else { panic!("on the road") };
    let home = w.citizens[buyer].home.unwrap();
    let target = w.building_entrance(home).unwrap();
    assert!(!w.citizens.contains_key(w.traffic.cars[cid].citizen), "no driver of the city's");
    assert_eq!(w.traffic.cars[cid].drive.hunt_since, 0);
    // Every kerb slot near the home taken: nothing to park in.
    w.traffic.cars[cid].errand = Errand::Search { tries: 1 };
    let t0 = w.clock.tick;
    w.look_for_space(cid, vid, w.traffic.cars[cid].citizen, target, 1);
    if let Some(c) = w.traffic.cars.get(cid) {
        assert_eq!(c.drive.hunt_since, t0.max(1), "the car's own clock starts");
        assert_eq!(w.hunted_for(c, t0), 0);
        // Still looking past the give-up time: left near the home.
        for _ in 0..(super::cars::HUNT_GIVE_UP + 2) {
            w.clock.advance();
        }
        assert!(w.hunted_for(&w.traffic.cars[cid], w.clock.tick) > super::cars::HUNT_GIVE_UP);
        let tries = match w.traffic.cars[cid].errand { Errand::Search { tries } => tries, _ => 1 };
        w.look_for_space(cid, vid, w.traffic.cars[cid].citizen, target, tries);
        if w.traffic.cars.contains_key(cid) {
            // No street corner free either: the overdue rule leaves it.
            w.finish_overdue_deliveries();
        }
    }
    assert!(!w.traffic.cars.contains_key(cid), "off the road");
    let spot = *w.vehicles.cars[vid].spot().expect("parked");
    assert!(spot.pos.distance(target) < 300.0, "near home: {} vs {target}", spot.pos);
    assert_ne!(spot.kind, ParkKind::Dealer);
}

/// [r26-movebugs] (PT31-24, review) An order out of town whose buyer has
/// no home when it comes up is cancelled and the money paid back (it was
/// scrapped, the money gone); while on order the car says so.
#[test]
fn a_cancelled_order_is_refunded_and_a_car_on_order_says_so() {
    let mut w = home_town();
    let buyer = carless_residents(&mut w, 1)[0];
    let model = crate::vehicle::VehicleModel::default();
    let purse = w.purse_of(buyer);
    let before = w.economy.bank.balance(purse);
    w.buy_car(buyer, model, 300.0).expect("ordered");
    let paid = w.vehicles.order_price.values().copied().sum::<f32>() as f64;
    assert!(paid > 0.0, "paid for");
    let vid = w.citizens[buyer].car.unwrap();
    assert!(w.car_on_order(vid));
    assert!(w.car_whereabouts(buyer).is_some_and(|s| s.contains("on order")), "{:?}", w.car_whereabouts(buyer));
    let _ = before;
    let before = w.economy.bank.balance(purse);
    w.citizens[buyer].home = None;
    assert!(!w.drive_order_in(vid));
    assert!(!w.vehicles.cars.contains_key(vid), "the order is gone");
    assert!((w.economy.bank.balance(purse) - (before + paid)).abs() < 0.01, "refunded {paid}: {before} -> {}", w.economy.bank.balance(purse));
    assert_eq!(w.vehicles.stats.events_total.get("order_cancelled"), Some(&1));
    assert!(w.vehicles.order_price.is_empty());
}
