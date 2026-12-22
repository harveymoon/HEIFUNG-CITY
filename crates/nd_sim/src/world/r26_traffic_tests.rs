//! [r26-traffic] (PT31-23) Traffic truth: the drive timed by its route at
//! the roads' speeds now (no town-wide overhead), parking planned with the
//! route (a car park with room near the door is driven to straight away),
//! and walking and cycling for the trips they suit.

use super::*;
use crate::citizens::TripMode;
use crate::market::Resource;
use crate::mind::IdleMind;
use crate::vehicle::{CarEvent, CarPlace, Errand, ParkKind, VehicleId};
use crate::world::test_util::{finish_all, run, square};
use crate::world::trips::{TripQuery, WALK_FAR, WALK_RULED_OUT};

/// Two streets crossing: nothing else.
fn cross() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    let mut minds = IdleMind;
    w.tick(&mut minds);
    w
}

/// As `car_tests::town`: a main road, shops and a car park west of a cross
/// street, homes east of it; `far`: a road on east to a shop over 3 km off.
fn town(far: bool) -> (World, BuildingId, BuildingId, Option<BuildingId>) {
    let half_extent = if far { 4200.0 } else { 900.0 };
    let mut w = World::new(WorldConfig { emergencies: false, half_extent, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    if far {
        w.add_road(&[Vec2::new(400.0, 0.0), Vec2::new(3900.0, 0.0)], 1, 1);
        w.add_zone(square(3600.0, 10.0, 190.0), LandUse::Commercial);
    }
    w.add_zone(square(-200.0, 10.0, 190.0), LandUse::Commercial);
    w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Commercial && l.car_access() && l.center.x < 0.0).map(|(id, _)| id).collect();
    assert!(lots.len() >= 2);
    w.build_on(lots[0]);
    let shop = w.lots[lots[0]].building.unwrap();
    w.buildings[shop].plot.form = None;
    w.buildings[shop].floors = w.buildings[shop].floors.min(2);
    w.finish_construction(shop);
    let lot = w.build_parking(lots[1]).expect("parking lot opens");
    let far_shop = far.then(|| {
        let l = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Commercial && l.car_access() && l.center.x > 3000.0).map(|(id, _)| id).next().expect("a plot out east");
        w.build_on(l);
        let b = w.lots[l].building.unwrap();
        w.buildings[b].plot.form = None;
        w.finish_construction(b);
        b
    });
    run(&mut w, 12 * 60);
    finish_all(&mut w);
    run(&mut w, 60);
    (w, shop, lot, far_shop)
}

/// A grown-up at home with no bike and no car.
fn resident(w: &mut World) -> CitizenId {
    let id = w.citizens.iter().find(|(_, c)| c.home.is_some() && c.can_work()).map(|(id, _)| id).expect("someone moved in");
    if let Some(vid) = w.citizens[id].car {
        w.drop_car(vid, CarEvent::Sold);
    }
    let home = w.citizens[id].home.unwrap();
    let c = &mut w.citizens[id];
    c.owns_bike = false;
    c.activity = Activity::AtHome;
    c.inside = Some(home);
    c.savings = 200.0;
    c.income = 80.0;
    c.next_decision_tick = u64::MAX;
    id
}

fn no_kerbs(w: &mut World) {
    w.refresh_no_kerb();
    let all: Vec<SegmentId> = w.roads.alive_segments().map(|(id, _)| id).collect();
    w.vehicles.no_kerb.1.extend(all);
}

fn until_parked(w: &mut World, vid: VehicleId, limit: usize) -> Option<Errand> {
    let mut minds = IdleMind;
    let mut errand = None;
    for _ in 0..limit {
        w.tick(&mut minds);
        match w.vehicles.cars[vid].place {
            CarPlace::Driving(cid) => {
                errand.get_or_insert(w.traffic.cars[cid].errand);
            }
            CarPlace::Parked(_) if errand.is_some() => break,
            CarPlace::Parked(_) => {}
        }
    }
    errand
}

fn query(w: &World, c: CitizenId, to: BuildingId, purpose: Purpose) -> TripQuery {
    let home = w.citizens[c].home.unwrap();
    TripQuery { from: w.building_entrance(home).unwrap(), to: w.building_entrance(to).unwrap(), target: to, purpose, allow_transit: true, allow_car: true, allow_bike: true }
}

// ── 1. the navigation ETA ───────────────────────────────────────────────

#[test]
fn the_eta_reads_each_lane_at_its_speed_now() {
    let mut w = cross();
    let (fseg, _, fpt) = w.roads.nearest_street(Vec2::new(-250.0, 2.0)).unwrap();
    let (tseg, _, tpt) = w.roads.nearest_street(Vec2::new(250.0, 2.0)).unwrap();
    let (route, s0, s1) = w.drive_route((fseg, fpt), (tseg, tpt), false).expect("a route");
    let empty = w.traffic.route_eta_seconds(&route, s0, s1);
    let metres = w.traffic.net.route_metres(&route, s0, s1, crate::traffic::LANE_CHANGE_COST);
    let limit = w.traffic.net.lanes[route[0] as usize].speed_limit;
    // Empty streets: about free flow, and the wait at the junction.
    assert!(empty >= metres / limit && empty <= metres / (limit * 0.6) + 20.0, "{empty:.0} s for {metres:.0} m at {limit} m/s");
    // The first lane full of crawling cars: the same route takes longer now.
    let lane = route[0];
    let len = w.traffic.net.lanes[lane as usize].length;
    let mut s = 5.0;
    while s < len - 5.0 {
        let id = w.traffic.spawn_car(CitizenId::default(), None, vec![lane], s, s, 0);
        let c = &mut w.traffic.cars[id];
        c.entering = false;
        c.v = 0.5;
        if !w.traffic.net.lanes[lane as usize].cars.contains(&id) {
            w.traffic.net.lanes[lane as usize].cars.push(id);
        }
        s += 7.0;
    }
    let jammed = w.traffic.route_eta_seconds(&route, s0, s1);
    assert!(jammed > empty * 2.0, "a crawl: {jammed:.0} s against {empty:.0} s empty");
    assert!(w.traffic.lane_queue_secs(lane, 0.0) > 30.0, "a queue to wait through");
    // Moving slowly instead of standing: read at their speed.
    let ids = w.traffic.net.lanes[lane as usize].cars.clone();
    for id in ids {
        w.traffic.cars[id].v = 1.5;
    }
    assert!(w.traffic.lane_speed_now(lane) < 2.5);
    assert!(w.traffic.route_eta_seconds(&route, s0, s1) > empty * 2.0);
    assert!(w.traffic.lane_speed_now(*route.last().unwrap()) > limit * 0.8, "an empty lane at free flow");
}

#[test]
fn the_car_is_timed_by_its_route() {
    let (mut w, shop, _lot, _) = town(false);
    let c = resident(&mut w);
    let home = w.citizens[c].home.unwrap();
    w.give_car_parked(c, w.building_entrance(home).unwrap());
    let q = query(&w, c, shop, Purpose::Shop(Resource::Goods));
    let before = w.mode_options(c, &q).into_iter().find(|o| o.mode == TripMode::Car).map(|o| o.minutes).expect("the car is an option");
    assert!(before < 150.0, "a drive of a few hundred metres, parking and the walks: {before:.0} clock minutes");
}

#[test]
fn the_driver_pulls_out_on_the_route_its_eta_timed() {
    let (mut w, shop, _lot, _) = town(false);
    let c = resident(&mut w);
    let home = w.citizens[c].home.unwrap();
    let vid = w.give_car_parked(c, w.building_entrance(home).unwrap());
    let spot = *w.vehicles.cars[vid].spot().unwrap();
    let door = w.building_entrance(shop).unwrap();
    let plan = w.plan_parking(c, shop, door, true, None).expect("a plan");
    let from = w.spot_exit(&spot).unwrap();
    let planned = w.drive_route(from, plan.stop, true).expect("a route");
    w.citizens[c].inside = None;
    w.citizens[c].pos = spot.pos;
    assert!(w.start_drive(c, vid, shop, Purpose::Shop(Resource::Goods)));
    let CarPlace::Driving(cid) = w.vehicles.cars[vid].place else { panic!("driving") };
    let car = &w.traffic.cars[cid];
    assert_eq!(car.route, planned.0, "the route the ETA timed");
    let eta = w.citizens[c].commute.eta_drive;
    assert!(eta > 0.0, "set off with an ETA");
    let want = w.traffic.route_eta_seconds(&planned.0, planned.1, planned.2) / w.config.traffic_seconds_per_tick;
    assert!((eta - want).abs() < want * 0.2 + 1.0, "{eta} vs {want}");
}

#[test]
fn etas_are_kept_a_few_minutes_and_saved() {
    let (mut w, shop, _lot, _) = town(false);
    let c = resident(&mut w);
    let home = w.citizens[c].home.unwrap();
    w.give_car_parked(c, w.building_entrance(home).unwrap());
    let q = query(&w, c, shop, Purpose::Shop(Resource::Goods));
    w.choose_mode(c, &q);
    assert!(!w.vehicles.eta.drives.is_empty(), "the drive's ETA is kept");
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.vehicles.eta.drives, w.vehicles.eta.drives, "and saved");
    run(&mut w, (crate::world::cars::ETA_TTL * 3) as usize);
    w.choose_mode(c, &q);
    let tick = w.clock.tick;
    assert!(w.vehicles.eta.drives.values().all(|(t, _)| tick - t < 2 * crate::world::cars::ETA_TTL), "stale ones forgotten");
}

/// [r28-hygiene] (#16) Lane times are for the lanes they were learned on.
/// [r32-ids] A loaded game keeps them; a rebuild of the same roads (new
/// ids) keeps each on its own lane.
#[test]
fn lane_times_stay_on_their_lanes_when_the_lanes_are_rebuilt() {
    let (mut w, _shop, _lot, _) = town(false);
    run(&mut w, 2);
    let n = w.traffic.net.lanes.len() as crate::traffic::LaneId;
    assert!(n > 2);
    let tick = w.clock.tick;
    let net = &w.traffic.net;
    w.vehicles.eta.lanes.for_net(net).insert(n - 1, (30.0, tick));
    w.vehicles.eta.usual.for_net(net).insert(n - 1, 30.0);
    // A load: the same lanes, laid again.
    let mut back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.vehicles.eta.usual.lane(&back.traffic.net, n - 1), Some(&30.0), "saved");
    back.clock_lanes();
    // (A car on it may have moved its time on.)
    assert!(back.vehicles.eta.usual.lane(&back.traffic.net, n - 1).is_some(), "a loaded game keeps them");
    // The same roads laid again: as many lanes, a new network.
    let way = w.traffic.net.lane_ways(&w.roads)[(n - 1) as usize];
    let roads = w.roads.clone();
    let v = w.traffic.net.version;
    w.traffic.rebuild(&roads);
    assert_ne!(w.traffic.net.version, v);
    w.follow_lanes();
    let net = &w.traffic.net;
    let at = net.lane_ways(&w.roads).iter().position(|x| *x == way).expect("the lane is built again") as crate::traffic::LaneId;
    assert_eq!(w.vehicles.eta.usual.lane(net, at), Some(&30.0), "its usual time follows it");
    assert_eq!(w.vehicles.eta.lanes.lane(net, at).map(|x| x.0), Some(30.0), "and its fresh one");
}

/// [r32-ids] (#16, rule 4) A road added on another street renumbers the lanes: a
/// street lane's learned time is read at its new id, never at the old id
/// (now some other lane's), and a lane the edit changed starts afresh.
#[test]
fn lane_times_follow_their_lanes_through_a_renumbering() {
    let (mut w, _shop, _lot, _) = town(false);
    run(&mut w, 2);
    w.follow_lanes();
    let ways = w.traffic.net.lane_ways(&w.roads);
    // Every street lane west of the crossing and on the cross street:
    // roads the edit keeps.
    let west: Vec<usize> = ways.iter().enumerate().filter(|(_, x)| matches!(x, crate::traffic::LaneWay::Road(r) if r.from.0 <= 0 && r.to.0 <= 0)).map(|(i, _)| i).collect();
    assert!(!west.is_empty());
    let tick = w.clock.tick;
    let net = &w.traffic.net;
    // Only these (and the east arm's lanes, which the edit changes).
    w.vehicles.eta.usual.for_net(net).clear();
    w.vehicles.eta.lanes.for_net(net).clear();
    let east: Vec<usize> = ways.iter().enumerate().filter(|(_, x)| matches!(x, crate::traffic::LaneWay::Road(r) if r.from.0 > 0 || r.to.0 > 0)).map(|(i, _)| i).collect();
    assert!(!east.is_empty());
    for &i in &east {
        w.vehicles.eta.usual.for_net(net).insert(i as crate::traffic::LaneId, 1.0);
    }
    for (k, &i) in west.iter().enumerate() {
        w.vehicles.eta.usual.for_net(net).insert(i as crate::traffic::LaneId, 100.0 + k as f32);
        w.vehicles.eta.lanes.for_net(net).insert(i as crate::traffic::LaneId, (100.0 + k as f32, tick));
    }
    // A side street off the east arm: it splits that piece, so the lanes
    // built after it are numbered anew.
    w.add_road(&[Vec2::new(200.0, 0.0), Vec2::new(200.0, 250.0)], 1, 1);
    w.follow_lanes();
    let net = &w.traffic.net;
    let now = net.lane_ways(&w.roads);
    let mut moved = 0;
    for (k, &i) in west.iter().enumerate() {
        let at = now.iter().position(|x| *x == ways[i]).expect("the west street is still there") as crate::traffic::LaneId;
        assert_eq!(w.vehicles.eta.usual.lane(net, at), Some(&(100.0 + k as f32)), "lane {i} read at {at}");
        moved += usize::from(at as usize != i);
    }
    assert!(moved > 0, "the edit renumbered the lanes");
    // Nothing is read at an id whose lane did not have it: the east arm's
    // lanes are new pieces now, and start afresh.
    for (l, _) in w.vehicles.eta.usual.get(net).unwrap() {
        assert!(west.iter().any(|&i| ways[i] == now[*l as usize]), "lane {l} has a time it never earned");
    }
    assert_eq!(w.vehicles.eta.usual.get(net).unwrap().len(), west.len());
}

/// [r38-traffic] A turn's learned time is the turn's: the junction one
/// street further on gaining an arm leaves it, while the street lane that
/// runs into that junction starts afresh.
#[test]
fn a_turns_time_outlives_a_change_one_junction_on() {
    use crate::traffic::LaneWay;
    let mut w = crate::world::test_util::TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(600.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    w.add_road(&[Vec2::new(300.0, -300.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.follow_lanes();
    // From the west arm straight on, and the street it leads to.
    let find = |w: &World| {
        let ways = w.traffic.net.lane_ways(&w.roads);
        let turn = ways.iter().position(|x| matches!(x, LaneWay::Turn(a, b) if a.from == (-30000, 0) && b.from == (0, 0) && b.to == (30000, 0))).expect("the turn");
        let street = ways.iter().position(|x| matches!(x, LaneWay::Road(r) if r.from == (0, 0) && r.to == (30000, 0))).expect("the street");
        (turn as crate::traffic::LaneId, street as crate::traffic::LaneId)
    };
    let (turn, street) = find(&w);
    let usual = w.vehicles.eta.usual.for_net(&w.traffic.net);
    usual.insert(turn, 42.0);
    usual.insert(street, 24.0);
    w.add_road(&[Vec2::new(300.0, 0.0), Vec2::new(300.0, 300.0)], 1, 1);
    w.follow_lanes();
    let (turn, street) = find(&w);
    assert_eq!(w.vehicles.eta.usual.lane(&w.traffic.net, turn), Some(&42.0), "the turn is the same turn");
    assert_eq!(w.vehicles.eta.usual.lane(&w.traffic.net, street), None, "the street runs into a new junction");
}

/// [r38-traffic] A way a driver gave up on stays given up on when a road is
/// built elsewhere, at the lane's new id; a lane the edit changed is
/// forgotten. (The rebuild cleared the list before it was carried.)
#[test]
fn a_way_given_up_on_is_remembered_through_a_road_edit() {
    let mut w = crate::world::test_util::TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(0.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    let lane_from = |w: &World, at: Vec2, dir: Vec2| {
        let l = w.traffic.net.lanes.iter().position(|l| matches!(l.kind, crate::traffic::LaneKind::Road { .. }) && l.points[0].distance(at) < 25.0 && l.point_at(l.length * 0.5).1.dot(dir) > 0.9);
        l.expect("a lane") as crate::traffic::LaneId
    };
    let start = lane_from(&w, Vec2::new(-300.0, 0.0), Vec2::X);
    let (north, east) = (lane_from(&w, Vec2::ZERO, Vec2::Y), lane_from(&w, Vec2::ZERO, Vec2::X));
    let car = w.traffic.spawn_vehicle(crate::vehicle::VehicleRole::Through, CitizenId::default(), None, vec![start], 20.0, 200.0, 0);
    w.traffic.cars[car].avoided = vec![(north, 90.0), (east, 60.0)];
    let was: Vec<Vec2> = w.traffic.net.lanes[north as usize].points.clone();
    // A side street off the east arm: that piece is split, all ids move.
    w.add_road(&[Vec2::new(150.0, 0.0), Vec2::new(150.0, 250.0)], 1, 1);
    let kept = &w.traffic.cars[car].avoided;
    assert_eq!(kept.len(), 1, "the split street is a new way: {kept:?}");
    assert_eq!(kept[0].1, 90.0);
    assert_eq!(w.traffic.net.lanes[kept[0].0 as usize].points, was, "the same lane, by its new id");
}

// ── 2. parking that uses the car parks ──────────────────────────────────

#[test]
fn a_driver_plans_the_car_park_and_drives_straight_in() {
    let (mut w, shop, lot, _) = town(false);
    no_kerbs(&mut w);
    let c = resident(&mut w);
    let home = w.citizens[c].home.unwrap();
    w.buildings[shop].parking_capacity = 0;
    let vid = w.give_car_parked(c, w.building_entrance(home).unwrap());
    let door = w.building_entrance(shop).unwrap();
    let plan = w.plan_parking(c, shop, door, true, None).expect("a plan");
    assert_eq!(plan.lot, Some(lot), "the car park with room by the shop");
    w.travel_to(c, Some(shop), Purpose::Shop(Resource::Goods));
    let errand = until_parked(&mut w, vid, 900).expect("it drove");
    assert_eq!(errand, Errand::ToLot(lot), "straight to the car park");
    let spot = *w.vehicles.cars[vid].spot().expect("parked");
    assert_eq!((spot.kind, spot.building), (ParkKind::Lot, Some(lot)));
    assert_eq!(w.citizens[c].commute.searched, 0.0, "no hunt");
}

#[test]
fn a_car_park_is_planned_only_within_a_few_minutes_walk_and_after_the_own_space() {
    let (mut w, shop, lot, _) = town(false);
    let c = resident(&mut w);
    let reach = crate::world::cars::LOT_WALK;
    for (b, _) in w.buildings.iter() {
        let Some(door) = w.building_entrance(b) else { continue };
        if let Some(p) = w.plan_parking(c, b, door, true, None) {
            if let Some(l) = p.lot {
                assert!(w.lots[w.buildings[l].lot].center.distance(door) <= reach);
            }
        }
    }
    // Its own spaces first.
    w.buildings[shop].parking_capacity = 10;
    w.buildings[shop].parking_used = 0;
    let door = w.building_entrance(shop).unwrap();
    let plan = w.plan_parking(c, shop, door, true, None).unwrap();
    assert_eq!(plan.lot, None, "its own space");
    assert_eq!(plan.fee, 0.0);
    // Not on a run with a stop on the way.
    w.buildings[shop].parking_capacity = 0;
    no_kerbs(&mut w);
    assert_eq!(w.plan_parking(c, shop, door, true, None).unwrap().lot, Some(lot));
    assert_eq!(w.plan_parking(c, shop, door, false, None).unwrap().lot, None);
}

/// [r38-traffic] (Step 8.5) The car looking for a space at the door takes
/// the car park its ETA counted on, however far the walk the plan allowed
/// (at the door it looked at car parks within 180 m only).
#[test]
fn the_driver_at_the_door_picks_the_car_park_the_eta_planned() {
    let (mut w, shop, lot, _) = town(false);
    no_kerbs(&mut w);
    w.buildings[shop].parking_capacity = 0;
    let c = resident(&mut w);
    let home = w.citizens[c].home.unwrap();
    let vid = w.give_car_parked(c, w.building_entrance(home).unwrap());
    assert!(w.start_drive(c, vid, shop, Purpose::Shop(Resource::Goods)));
    let CarPlace::Driving(cid) = w.vehicles.cars[vid].place else { panic!("driving") };
    w.traffic.cars[cid].entering = false;
    let at = w.lots[w.buildings[lot].lot].center;
    for d in [60.0, 250.0, 380.0] {
        let door = at + Vec2::new(0.0, d);
        assert_eq!(w.plan_parking(c, shop, door, true, None).unwrap().lot, Some(lot), "{d} m off: planned");
        w.traffic.cars[cid].errand = Errand::Trip;
        w.look_for_space(cid, vid, c, door, 0);
        assert_eq!(w.traffic.cars[cid].errand, Errand::ToLot(lot), "{d} m off: driven to");
    }
    let door = at + Vec2::new(0.0, crate::world::cars::LOT_WALK + 5.0);
    assert_eq!(w.plan_parking(c, shop, door, true, None).unwrap().lot, None, "too far to walk");
}

// ── 3. walking and cycling for the right trips ──────────────────────────

#[test]
fn walks_fall_off_past_a_kilometre_and_are_out_past_a_few_with_another_way() {
    let (mut w, shop, _lot, _) = town(false);
    let c = resident(&mut w);
    w.citizens[c].owns_bike = true;
    w.vehicles.bikes.disabled = true;
    let door = w.building_entrance(shop).unwrap();
    let at = |d: f32, purpose: Purpose| TripQuery { from: door - Vec2::new(d, 0.0), to: door, target: shop, purpose, allow_transit: true, allow_car: false, allow_bike: true };
    let walk = |w: &World, q: &TripQuery| w.mode_options(c, q).into_iter().find(|o| o.mode == TripMode::Walk).unwrap();
    let bike = |w: &World, q: &TripQuery| w.mode_options(c, q).into_iter().find(|o| o.mode == TripMode::Bike).unwrap();
    // Per metre a 2 km walk weighs more than a 600 m one.
    let (near, mid) = (walk(&w, &at(600.0, Purpose::Work)), walk(&w, &at(2000.0, Purpose::Work)));
    assert!(mid.cost / 2000.0 > near.cost / 600.0 * 1.15, "{} vs {}", mid.cost, near.cost);
    // Past a few km, with a bike at hand, walking is out.
    let far = at(WALK_FAR + 500.0, Purpose::Work);
    assert!(walk(&w, &far).cost >= WALK_RULED_OUT);
    let ranked = w.mode_options(c, &far);
    assert_eq!(ranked.iter().min_by(|a, b| a.cost.total_cmp(&b.cost)).unwrap().mode, TripMode::Bike);
    // A stroll in the park is not, [r42-hkbugs] up to that far.
    assert!(walk(&w, &at(WALK_FAR + 500.0, Purpose::Visit(LandUse::Park))).cost >= WALK_RULED_OUT);
    let (park, work) = (walk(&w, &at(WALK_FAR - 100.0, Purpose::Visit(LandUse::Park))), walk(&w, &at(WALK_FAR - 100.0, Purpose::Work)));
    assert!(park.cost < work.cost * 0.9, "{} vs {}", park.cost, work.cost);
    // The bike falls off past 5 km.
    let (b4, b9) = (bike(&w, &at(4000.0, Purpose::Work)), bike(&w, &at(9000.0, Purpose::Work)));
    assert!(b9.cost / 9000.0 > b4.cost / 4000.0 * 1.1, "{} vs {}", b9.cost, b4.cost);
}

/// [r42-hkbugs] (B14) With no other way, nobody sets off on a walk of
/// hours, for an outing, the park or work, except to go home; two days
/// without a way to work and the job goes.
#[test]
fn with_no_other_way_nobody_walks_for_hours_except_home() {
    let (mut w, _shop, _lot, far) = town(true);
    let far = far.unwrap();
    let c = resident(&mut w);
    let home = w.citizens[c].home.unwrap();
    assert!(w.building_entrance(home).unwrap().distance(w.building_entrance(far).unwrap()) > WALK_FAR);
    for (k, purpose) in [Purpose::Visit(LandUse::Commercial), Purpose::Visit(LandUse::Park), Purpose::Shop(Resource::Groceries)].into_iter().enumerate() {
        w.travel_to(c, Some(far), purpose);
        assert!(matches!(w.citizens[c].activity, Activity::AtHome), "stays home: {:?}", w.citizens[c].activity);
        assert_eq!(w.vehicles.stats.stayed_no_way_today, k as u32 + 1);
        assert!(w.citizens[c].thought.contains("Not today"), "{}", w.citizens[c].thought);
    }
    // Work: not walked either; the second day running the job is given up.
    if let Some(old) = w.citizens[c].work {
        w.leave_job(c, old, None);
    }
    w.assign_job(c, far);
    w.travel_to(c, Some(far), Purpose::Work);
    w.travel_to(c, Some(far), Purpose::Work);
    assert!(!w.citizens[c].activity.is_traveling() && w.citizens[c].work == Some(far), "one day: the job is kept");
    w.clock.tick += 1440;
    w.travel_to(c, Some(far), Purpose::Work);
    assert_eq!(w.citizens[c].work, None, "two days running: given up");
    assert!(!w.buildings[far].workers.contains(&c));
    // Out there already, the way home is walked, and the trip card says why.
    let out = w.building_entrance(far).unwrap();
    let x = &mut w.citizens[c];
    (x.pos, x.prev_pos, x.inside, x.activity, x.next_decision_tick) = (out, out, None, Activity::Idle, u64::MAX);
    w.travel_to(c, Some(home), Purpose::Home);
    assert!(w.citizens[c].activity.is_traveling(), "walks home: {:?}", w.citizens[c].activity);
    assert_eq!(w.vehicles.stats.walked_no_other_way_today, 1);
    let t = w.travel.trips(c).last().expect("logged");
    assert!(t.modes & crate::travel_log::MODE_NO_OTHER_WAY != 0);
    assert!(w.travel_lines(c, 1).iter().any(|l| l.contains("no car, no line")), "{:?}", w.travel_lines(c, 1));
}

/// [r42-hkbugs] (B14) A town with a job 3 km out, and someone out in the
/// street by their home with no car, bike or line to it.
fn out_of_reach() -> (World, CitizenId, BuildingId, BuildingId) {
    let (mut w, _shop, _lot, far) = town(true);
    let far = far.unwrap();
    let c = resident(&mut w);
    if let Some(old) = w.citizens[c].work {
        w.leave_job(c, old, None);
    }
    w.assign_job(c, far);
    let home = w.citizens[c].home.unwrap();
    let at = w.building_entrance(home).unwrap();
    assert!(w.on_foot(at, w.building_entrance(far).unwrap()) > WALK_FAR);
    let x = &mut w.citizens[c];
    (x.pos, x.prev_pos, x.inside, x.next_decision_tick, x.mode) = (at, at, None, u64::MAX, TravelMode::Walk);
    (w, c, home, far)
}

/// [r42-hkbugs] (B14) Someone who walks to their car for the drive to work
/// and finds it gone goes home. They still counted as walking to work, and
/// a minute later they were in it, 3.7 km away.
#[test]
fn a_walk_to_a_missing_car_does_not_put_them_at_work() {
    let (mut w, c, home, far) = out_of_reach();
    let at = w.citizens[c].pos;
    let x = &mut w.citizens[c];
    x.to_car = Some(crate::citizens::ToCar { car: Default::default(), to: far, purpose: Purpose::Work });
    x.activity = Activity::Traveling { to: Some(far), purpose: Purpose::Work, path: vec![at], idx: 0 };
    let mut minds = IdleMind;
    for k in 0..10 {
        w.tick(&mut minds);
        assert_ne!(w.citizens[c].inside, Some(far), "at work after {k} minutes");
    }
    assert_eq!(w.citizens[c].inside, Some(home), "{}, {}", w.citizens[c].activity.label(), w.citizens[c].thought);
}

/// [r42-hkbugs] (B14) Someone whose bus never comes, with only a walk of
/// hours left, goes home. They stood at the stop with no ride booked, and
/// were refused the walk again every 90 minutes, for up to ten hours.
#[test]
fn a_bus_that_never_comes_leaves_nobody_at_the_stop() {
    let (mut w, c, home, far) = out_of_reach();
    let at = w.citizens[c].pos;
    let since = w.clock.tick;
    let x = &mut w.citizens[c];
    x.activity = Activity::Waiting { at };
    x.transit = Some(crate::transit::TransitTrip { leg: crate::transit::TransitLeg::Bus { route: Default::default(), board: 0, alight: 0 }, target: far, purpose: Purpose::Visit(LandUse::Commercial), since, bike: false });
    let mut minds = IdleMind;
    let mut gave_up = None;
    for k in 0..crate::transit::WAIT_GIVE_UP + 60 {
        w.tick(&mut minds);
        let x = &w.citizens[c];
        if x.transit.is_none() {
            gave_up.get_or_insert(k);
            assert!(!matches!(x.activity, Activity::Waiting { .. }), "waiting for nothing: {}", x.thought);
        }
    }
    assert!(gave_up.is_some(), "the wait has an end");
    assert_eq!(w.citizens[c].inside, Some(home), "{}, {}", w.citizens[c].activity.label(), w.citizens[c].thought);
}
