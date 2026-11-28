//! [bike-parking] Tests: racks worked out from the city, bikes followed
//! from home to the rack and back, full racks, poles, bike parks.

use super::*;
use crate::bike_parking::{BikeParkSize, BikeSpot, RackKind};
use crate::mind::IdleMind;
use crate::citizens::TripMode;
use crate::services::Placeable;

fn square(x0: f32, y0: f32, size: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + size, y0), Vec2::new(x0 + size, y0 + size), Vec2::new(x0, y0 + size)]
}

fn run(w: &mut World, ticks: usize) {
    let mut minds = IdleMind;
    for _ in 0..ticks {
        w.tick(&mut minds);
    }
}

/// Shops west of a cross street, homes east.
fn town() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    w.add_zone(square(-200.0, 10.0, 190.0), LandUse::Commercial);
    w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
    run(&mut w, 12 * 60);
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
    run(&mut w, 60);
    w.economy.treasury = 500_000.0;
    w.refresh_bike_racks();
    w
}

/// A resident with a bike, at home, left alone by the decisions.
fn rider(w: &mut World) -> CitizenId {
    // The one living furthest east (a ride from the shops in the west).
    let east = |w: &World, c: &Citizen| c.home.and_then(|h| w.building_entrance(h)).map_or(f32::MIN, |p| p.x);
    let id = w.citizens.iter().filter(|(_, c)| c.home.is_some()).max_by(|a, b| east(w, a.1).total_cmp(&east(w, b.1))).map(|(id, _)| id).expect("someone moved in");
    let home = w.citizens[id].home.unwrap();
    let c = &mut w.citizens[id];
    c.owns_bike = true;
    c.owns_car = false;
    c.activity = Activity::AtHome;
    c.inside = Some(home);
    c.next_decision_tick = u64::MAX;
    id
}

/// A shop with loops out front, furthest from the homes (a ride away).
fn far_shop(w: &World) -> BuildingId {
    let shops: Vec<BuildingId> = w.vehicles.bikes.racks.values().filter(|r| r.kind == RackKind::Loop).filter_map(|r| r.building).collect();
    shops.into_iter().min_by(|a, b| w.lots[w.buildings[*a].lot].center.x.total_cmp(&w.lots[w.buildings[*b].lot].center.x)).expect("a shop with loops")
}

/// Ride `id` to `to` (as `Purpose::Visit`) and on until they are inside.
fn ride_to(w: &mut World, id: CitizenId, to: BuildingId) {
    w.travel_to(id, Some(to), Purpose::Visit(LandUse::Commercial));
    for _ in 0..400 {
        if w.citizens[id].inside.is_some() || !w.citizens[id].activity.is_traveling() {
            break;
        }
        run(w, 1);
    }
    w.citizens[id].next_decision_tick = u64::MAX;
    run(w, 1);
}

#[test]
fn racks_come_from_the_shops_and_the_staff_buildings() {
    let w = town();
    let bp = &w.vehicles.bikes;
    assert!(bp.racks.values().any(|r| r.kind == RackKind::Loop), "loops out front of the shops");
    // Loops stand on the pavement: outside the shop's lot, within the
    // pavement's width of its front edge.
    for r in bp.racks.values().filter(|r| r.kind == RackKind::Loop) {
        let lot = &w.lots[w.buildings[r.building.unwrap()].lot];
        assert!(!lot.contains(r.pos), "a loop on the pavement, not in the shop: {:?}", r.pos);
        let d = crate::geom::project_on_segment(r.pos, lot.front_edge[0], lot.front_edge[1]).1.distance(r.pos);
        assert!(d < crate::zoning::SIDEWALK, "within the pavement: {d}");
    }
    // Nobody has parked yet.
    assert!(bp.racks.values().all(|r| r.used == 0));
    assert!(bp.bikes.is_empty());
}

#[test]
fn a_rider_locks_up_at_the_shop_and_rides_home_from_there() {
    let mut w = town();
    let id = rider(&mut w);
    let shop = far_shop(&w);
    let home = w.citizens[id].home.unwrap();
    assert!(w.bike_here(id, w.building_entrance(home).unwrap()), "the bike is at home");
    ride_to(&mut w, id, shop);
    assert_eq!(w.citizens[id].inside, Some(shop), "got there");
    let spot = w.vehicles.bikes.bikes.get(&id).map(|b| b.at);
    let Some(BikeSpot::Rack(k)) = spot else { panic!("locked at a rack: {spot:?}") };
    let rack = w.vehicles.bikes.racks[&k];
    assert_eq!(rack.used, 1);
    assert!(rack.pos.distance(w.building_entrance(shop).unwrap()) < 60.0, "by the door");
    assert!(w.vehicles.bikes.today.parked >= 1);
    assert!(w.bike_whereabouts(id).unwrap().starts_with("locked at the"), "{:?}", w.bike_whereabouts(id));
    // From the shop the bike is to hand; from home it is not.
    let at_shop = w.building_entrance(shop).unwrap();
    assert!(w.bike_here(id, at_shop) && w.bike_waiting_here(id, at_shop));
    // Further than a short walk back to it (the town is small: from a
    // point 400 m off), it is not to hand.
    w.citizens[id].inside = None;
    w.citizens[id].activity = Activity::Idle;
    w.citizens[id].pos = rack.pos + Vec2::new(0.0, 400.0);
    assert!(!w.bike_here(id, w.citizens[id].pos), "the bike is at the shop, not here");
    // Back at the shop, the ride home takes it from the rack and leaves it home.
    w.citizens[id].pos = at_shop;
    w.citizens[id].inside = Some(shop);
    w.citizens[id].activity = Activity::Visiting(shop);
    w.travel_to(id, Some(home), Purpose::Home);
    assert_eq!(w.citizens[id].mode, TravelMode::Bike, "rides the bike home");
    run(&mut w, 1);
    assert_eq!(w.vehicles.bikes.racks[&k].used, 0, "the rack place is free again");
    for _ in 0..400 {
        if w.citizens[id].inside == Some(home) {
            break;
        }
        run(&mut w, 1);
    }
    run(&mut w, 1);
    assert_eq!(w.citizens[id].inside, Some(home));
    assert!(!w.vehicles.bikes.bikes.contains_key(&id), "the bike is home again");
}

#[test]
fn a_full_rack_sends_the_rider_further_or_to_a_pole() {
    let mut w = town();
    let id = rider(&mut w);
    let shop = far_shop(&w);
    let door = w.building_entrance(shop).unwrap();
    // Every rack in reach is full.
    for r in w.vehicles.bikes.racks.values_mut() {
        r.used = r.capacity;
    }
    ride_to(&mut w, id, shop);
    let spot = w.vehicles.bikes.bikes.get(&id).map(|b| b.at);
    assert!(matches!(spot, Some(BikeSpot::Pole(p)) if p.distance(door) < 30.0), "locked to a pole by the door: {spot:?}");
    assert_eq!(w.vehicles.bikes.today.no_rack, 1);
    assert!(w.citizens[id].commute.pain_of(TripMode::Bike) > 0.0, "a little pain");
    let (_, poles) = w.vehicles.bikes.parked_counts();
    assert_eq!(poles, 1);
}

#[test]
fn bike_parks_go_on_a_lot_hold_bikes_and_cost_upkeep() {
    let mut w = town();
    let lot = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Commercial && l.usable() && l.area() > 300.0).map(|(id, _)| id).next().expect("a lot");
    let before = w.economy.treasury;
    let id = w.place_on_lot(Placeable::BikePark(BikeParkSize::Large), lot).expect("placed");
    assert!(w.economy.treasury < before, "paid for");
    assert_eq!(w.placed_as(id), Some(Placeable::BikePark(BikeParkSize::Large)));
    // [QA3-4] No racks while what stood on the lot is still coming down.
    if w.buildings[id].demolition.is_some() {
        assert!(w.bike_racks_of(id).is_empty(), "no racks in a building being demolished");
        w.finish_demolition(id);
        w.refresh_bike_racks();
    }
    let racks = w.bike_racks_of(id);
    assert_eq!(racks.len(), 1);
    let r = racks[0];
    assert_eq!(r.kind, RackKind::Park(BikeParkSize::Large));
    assert!(r.capacity >= 8);
    // Every place of the block is on the plot.
    for i in 0..r.capacity {
        assert!(w.lots[lot].contains(r.slot(i)), "place {i} of {} off the plot", r.capacity);
    }
    assert!(w.buildings[id].is_city_structure(), "a road does not buy it out");
    // The midnight bill.
    let t = w.economy.treasury;
    w.daily_bikes();
    assert!((t - w.economy.treasury - BikeParkSize::Large.upkeep_per_day()).abs() < 0.01);
    // Parsed from the API's names.
    assert_eq!(Placeable::parse("bike_shelter", None), Some(Placeable::BikePark(BikeParkSize::Large)));
    assert_eq!(Placeable::parse("bike_park", None), Some(Placeable::BikePark(BikeParkSize::Small)));
}

#[test]
fn bikes_left_for_days_are_fetched_home_and_the_parking_saves() {
    let mut w = town();
    let id = rider(&mut w);
    let shop = far_shop(&w);
    ride_to(&mut w, id, shop);
    assert!(w.vehicles.bikes.parked_pos(id).is_some());
    // The book round-trips through a save.
    let text = ron::to_string(&w.vehicles.bikes).unwrap();
    let back: crate::bike_parking::BikeParking = ron::from_str(&text).unwrap();
    assert_eq!(back.bikes, w.vehicles.bikes.bikes);
    assert_eq!(back.racks.len(), w.vehicles.bikes.racks.len());
    // Older saves have none: everyone's bike is at home.
    let old: crate::vehicle::Vehicles = ron::from_str("(cars: {})").unwrap_or_default();
    assert!(old.bikes.bikes.is_empty());
    // A night away counts as left; three days and it is fetched.
    w.clock.tick += 30 * 60;
    w.daily_bikes();
    assert_eq!(w.vehicles.bikes.yesterday.left, 1);
    w.clock.tick += 3 * 1440;
    w.daily_bikes();
    assert_eq!(w.vehicles.bikes.yesterday.fetched, 1);
    assert!(!w.vehicles.bikes.bikes.contains_key(&id));
    assert!(w.vehicles.bikes.racks.values().all(|r| r.used == 0));
    // Left at the shop and home for the night on foot: it comes home too.
    let home = w.citizens[id].home.unwrap();
    w.citizens[id].inside = Some(shop);
    w.citizens[id].activity = Activity::Visiting(shop);
    w.citizens[id].pos = w.building_entrance(shop).unwrap();
    ride_to(&mut w, id, shop);
    w.vehicles.bikes.lock_at(id, *w.vehicles.bikes.racks.keys().next().unwrap(), w.clock.tick);
    w.citizens[id].inside = Some(home);
    w.citizens[id].activity = Activity::AtHome;
    w.daily_bikes();
    assert!(!w.vehicles.bikes.bikes.contains_key(&id), "home with its owner for the night");
}

#[test]
fn street_loops_keep_clear_of_footbridge_stairs() {
    let mut w = town();
    let (k, r) = w.vehicles.bikes.racks.iter().find(|(_, r)| r.kind == RackKind::Loop).map(|(k, r)| (*k, *r)).expect("a loop");
    // A stair coming down onto the pavement right where the loop stands.
    let out = Vec2::new(-r.along.y, r.along.x);
    let (top, foot) = (r.pos + out * 9.0, r.pos);
    w.walk.footbridges.push(crate::walk::Footbridge { crossing: 0, top: [top, top + r.along * 40.0], foot: [foot, top + r.along * 40.0 + out * 9.0], level: 5.4, width: 2.4, nodes: [0; 4], joined: [false; 2], path_join: None, stairs: Default::default() });
    w.refresh_bike_racks();
    match w.vehicles.bikes.racks.get(&k) {
        None => {}
        Some(moved) => {
            assert!(moved.pos.distance(r.pos) > 2.0, "slid along the kerb");
            let d = crate::geom::project_on_segment(moved.pos, top, foot).1.distance(moved.pos);
            assert!(d > 2.4, "clear of the stair: {d}");
        }
    }
}

#[test]
fn a_bike_park_site_has_no_racks_until_it_opens() {
    // [QA3-4] With civic sites on (as in every game), a bike park is a
    // building site first: no racks until it opens.
    let mut w = town();
    w.config.civic_sites = true;
    let lot = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Commercial && l.usable() && l.area() > 300.0).map(|(id, _)| id).next().expect("a lot");
    let id = w.place_on_lot(Placeable::BikePark(BikeParkSize::Small), lot).expect("placed");
    assert!(w.buildings[id].construction.is_some() || w.buildings[id].demolition.is_some(), "a site");
    assert!(w.bike_racks_of(id).is_empty(), "no racks on a site");
    if w.buildings[id].demolition.is_some() {
        w.finish_demolition(id);
    }
    if w.buildings[id].construction.is_some() {
        w.finish_construction(id);
    }
    w.refresh_bike_racks();
    assert_eq!(w.bike_racks_of(id).len(), 1, "racks once open");
}

/// [r19-rf] RF5 A bike kept at home is not ridden home from 600 m off (it
/// is at home: "going home (cycling)" from a diner 420 m away, the bike
/// appearing from nowhere); by the door it is to hand.
#[test]
fn nobody_rides_home_on_the_bike_kept_at_home() {
    let mut w = town();
    let id = rider(&mut w);
    let home = w.citizens[id].home.unwrap();
    let door = w.building_entrance(home).unwrap();
    assert!(w.vehicles.bikes.bikes.get(&id).is_none(), "the bike is at home");
    assert!(!w.home_bike_away(id, door), "at home");
    w.citizens[id].inside = None;
    w.citizens[id].activity = Activity::Idle;
    w.citizens[id].pos = door + Vec2::new(20.0, 0.0);
    assert!(!w.home_bike_away(id, w.citizens[id].pos), "by the door: to hand");
    // At the far shop, a ride's length from home.
    let shop = far_shop(&w);
    let at_shop = w.building_entrance(shop).unwrap();
    assert!(at_shop.distance(door) > 150.0, "a ride away: {}", at_shop.distance(door));
    w.citizens[id].pos = at_shop;
    assert!(w.home_bike_away(id, at_shop), "the bike is at home, not here");
    w.travel_to(id, Some(home), Purpose::Home);
    assert!(w.citizens[id].activity.is_traveling(), "set off home");
    assert_ne!(w.citizens[id].mode, TravelMode::Bike, "not on the bike kept at home");
}

/// [r19-rf] RF6 Home again with the bike left in town (a lift, the metro,
/// a walk): it comes home with them then, not at a midnight round a day
/// later; a bike and ride bike at a station rack waits for the way back.
#[test]
fn a_bike_left_in_town_comes_home_when_they_do() {
    let mut w = town();
    let id = rider(&mut w);
    let shop = far_shop(&w);
    let home = w.citizens[id].home.unwrap();
    ride_to(&mut w, id, shop);
    let Some(BikeSpot::Rack(k)) = w.vehicles.bikes.bikes.get(&id).map(|b| b.at) else { panic!("locked at the shop") };
    assert_eq!(w.vehicles.bikes.racks[&k].used, 1);
    // Home some other way (a lift): at home, the bike still at the shop.
    let fetched = w.vehicles.bikes.today.fetched;
    let door = w.building_entrance(home).unwrap();
    let c = &mut w.citizens[id];
    c.inside = Some(home);
    c.activity = Activity::AtHome;
    c.pos = door;
    run(&mut w, 1);
    assert!(w.vehicles.bikes.bikes.get(&id).is_none(), "the bike came home with them: {:?}", w.bike_whereabouts(id));
    assert_eq!(w.vehicles.bikes.racks[&k].used, 0, "the rack place is free again");
    assert_eq!(w.vehicles.bikes.today.fetched, fetched + 1);
    assert!(w.bike_here(id, w.building_entrance(home).unwrap()));
}
