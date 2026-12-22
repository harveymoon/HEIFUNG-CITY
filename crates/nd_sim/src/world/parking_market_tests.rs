//! [r18-parking] Tests of the parking market: parking near where the driver
//! went, the demand opening lots, back-lot car parks and their alleys,
//! prices by ground, car-light neighbourhoods.

use super::*;
use crate::world::test_util::{rect as square, run};

/// A high street (shops north of it, a deep block so plots lie behind the
/// ones on the street), homes south.
fn town() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.add_zone(square(-280.0, 8.0, 560.0, 120.0), LandUse::Commercial);
    w.add_zone(square(-280.0, -128.0, 560.0, 120.0), LandUse::Residential);
    run(&mut w, 12 * 60);
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
    run(&mut w, 60);
    w.economy.treasury = 500_000.0;
    w
}

/// A shop on the street with an empty plot touching it (behind if there is
/// one): the neighbours' buildings cleared to make one where needed.
fn shop_with_plot(w: &mut World, behind: bool) -> (BuildingId, LotId) {
    let shops: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.business().is_some() && !b.is_parking() && !b.is_special() && b.operating() && w.lots.get(b.lot).is_some_and(|l| l.car_segment.is_some() && !l.landlocked)).map(|(id, _)| id).collect();
    for bid in shops {
        let lot = w.buildings[bid].lot;
        let touching: Vec<LotId> = w.lots.iter().filter(|(id, l)| *id != lot && l.landlocked == behind && l.area() >= 150.0 && crate::estate::lots_touch(&w.lots[lot], l)).map(|(id, _)| id).filter(|&p| !behind || w.alley_way(bid, p).is_some()).collect();
        let Some(&plot) = touching.first() else { continue };
        if let Some(b) = w.lots[plot].building {
            w.buildings.remove(b);
            w.lots[plot].building = None;
        }
        if let Some(z) = w.buildings[bid].business_mut() {
            z.money = 50_000.0;
        }
        // Nothing of its own to park in.
        w.buildings[bid].parking_capacity = 0;
        return (bid, plot);
    }
    panic!("no shop with a plot {} it", if behind { "behind" } else { "beside" });
}

#[test]
fn a_shop_whose_people_cannot_park_buys_the_plot_beside_it_for_a_car_park() {
    let mut w = town();
    let (shop, plot) = shop_with_plot(&mut w, false);
    assert!(w.buy_back_lots_none_wanted(), "nobody missed yet: nothing bought");
    // Its visitors keep missing: the next midnight it buys.
    w.vehicles.market.missed_at.insert(shop, 5.0);
    w.buy_back_lots();
    w.end_alley_trial();
    let park = w.vehicles.market.car_park_of(shop).expect("bought a car park");
    assert_eq!(w.buildings[park].lot, plot, "on the plot next to it");
    assert!(w.buildings[park].is_parking() && w.buildings[park].parking_capacity >= 4);
    assert_eq!(w.buildings[park].parking_price, 0.0, "its own people park free");
    assert!(!w.lot_open(park), "not a lot for anyone");
    assert_eq!(w.own_space_at(shop, false), Some(park), "its visitors park there");
    assert_eq!(w.vehicles.market.stats.back_lots_total, 1);
    // Only one.
    w.vehicles.market.missed_at.insert(shop, 5.0);
    w.buy_back_lots();
    w.end_alley_trial();
    assert_eq!(w.vehicles.market.stats.back_lots_total, 1);
}

/// A block between two streets 300 m apart: shops on the plots along the
/// south street, the backland behind them zoned too (landlocked plots).
fn block_with_backland() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-200.0, 300.0), Vec2::new(200.0, 300.0)], 1, 1);
    w.add_zone(square(-200.0, -130.0, 400.0, 120.0), LandUse::Residential);
    let ids: Vec<usize> = (0..w.parcels.len()).filter(|&i| { let c = w.parcels.parcels[i].center; c.y > 0.0 && c.y < 150.0 && c.x.abs() < 190.0 }).collect();
    let (front, back): (Vec<usize>, Vec<usize>) = ids.iter().partition(|&&i| w.parcels.parcels[i].path_frontage);
    let keys: Vec<_> = back.iter().map(|&i| w.parcels.parcels[i].key).collect();
    w.project = None;
    w.paint_parcels(&front, Some(LandUse::Commercial), None);
    w.try_implement().expect("fronts zoned");
    w.project = None;
    w.add_gesture(Gesture::ParcelZone { parcels: keys, land_use: Some(LandUse::Commercial), industry: None });
    w.try_implement().expect("backland zoned");
    run(&mut w, 12 * 60);
    // A full street: every plot on it built on, only the backland empty.
    let empty: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && l.usable() && !l.landlocked && l.car_access() && l.land_use == LandUse::Commercial).map(|(id, _)| id).collect();
    for l in empty {
        w.build_on(l);
    }
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
    run(&mut w, 60);
    w
}

/// [`block_with_backland`] with few buildings standing: a shop, the plot
/// behind it and nothing else within 70 m, so an alley there re-cuts no one
/// else's plot and is cut (on a full street the trial refuses it).
fn quiet_block_with_backland() -> (World, BuildingId, LotId) {
    let mut w = block_with_backland();
    assert!(w.lots.values().any(|l| l.landlocked), "the block has plots behind");
    let (shop, plot) = shop_with_plot(&mut w, true);
    let at = w.lots[plot].center;
    let others: Vec<BuildingId> = w.buildings.iter().filter(|(id, b)| *id != shop && w.lots.get(b.lot).is_some_and(|l| l.center.distance(at) < 70.0)).map(|(id, _)| id).collect();
    for b in others {
        let l = w.buildings[b].lot;
        w.buildings.remove(b);
        if w.lots.get(l).is_some_and(|x| x.building == Some(b)) {
            w.lots[l].building = None;
        }
    }
    (w, shop, plot)
}

#[test]
fn a_car_park_on_the_plot_behind_gets_an_alley_cars_can_drive() {
    let (mut w, shop, plot) = quiet_block_with_backland();
    let at = w.lots[plot].center;
    w.vehicles.market.missed_at.insert(shop, 5.0);
    let segs = w.roads.alive_segments().count();
    let standing: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.demolition.is_none() && b.construction.is_none()).map(|(id, _)| id).collect();
    w.buy_back_lots();
    w.end_alley_trial();
    assert!(w.buildings.contains_key(shop) && w.buildings[shop].demolition.is_none() && w.buildings[shop].construction.is_none(), "the shop still stands");
    let next_door = w.vehicles.market.stats.alleys_total;
    let gone = standing.iter().filter(|b| w.buildings.get(**b).is_none_or(|x| x.demolition.is_some() || x.construction.is_some())).count();
    assert!(gone <= 1, "nothing else taken but the plot next door's building, if the alley went that way: {gone} gone ({next_door} alleys)");
    let park = w.vehicles.market.car_park_of(shop).expect("bought the plot behind");
    assert_eq!(w.vehicles.market.stats.alleys_total, 1, "an alley was cut");
    assert!(w.roads.alive_segments().count() > segs);
    // The car park now fronts a street a car can reach.
    let l = w.building_lot(park).expect("its lot");
    assert!(l.center.distance(at) < 40.0, "still where it was bought");
    let seg = l.car_segment.expect("cars reach it");
    let g = w.roads.segment(seg);
    assert!(g.is_street() && g.lanes_fwd == 1 && g.lanes_bwd == 1, "on the alley");
}

#[test]
fn misses_near_one_place_open_a_lot_there() {
    let mut w = town();
    let target = Vec2::new(100.0, 40.0);
    for b in w.buildings.values_mut().filter(|b| b.is_parking()) {
        b.parking_peak = b.parking_capacity;
    }
    for _ in 0..8 {
        w.vehicles.market.note_miss(target, None, 1.0);
    }
    w.vehicles.market.roll_day();
    w.vehicles.market.demand.insert(crate::parking_market::cell_of(target), 8.0);
    let rich = w.citizens.iter().find(|(_, c)| c.can_work()).map(|(id, _)| id).unwrap();
    match w.citizens[rich].household {
        Some(h) => w.households[h].money = 50_000.0,
        None => w.citizens[rich].savings = 50_000.0,
    }
    let k = w.config.development_interval;
    w.clock.tick = (w.clock.tick / (3 * k) + 1) * 3 * k;
    let vacant: Vec<LotId> = w.lots.iter().filter(|(id, l)| l.building.is_none() && w.site_clear(*id, SiteRule::STREET)).map(|(id, _)| id).collect();
    if vacant.is_empty() {
        return;
    }
    let before = w.vehicles.market.stats.lots_opened_total + w.vehicles.market.stats.garages_opened_total;
    assert!(w.maybe_open_parking(&vacant), "drivers missing with no circling counted: a lot opens on the demand");
    assert_eq!(w.vehicles.market.stats.lots_opened_total + w.vehicles.market.stats.garages_opened_total, before + 1);
    assert!(w.vehicles.market.demand_at(target) == 0.0, "the demand it was opened for is met for now");
}

#[test]
fn parking_is_dear_downtown_and_cheap_on_cheap_ground() {
    let cheap = World::parking_base_price(Tier::Low, 0.2);
    let mid = World::parking_base_price(Tier::Mid, 0.5);
    let dear = World::parking_base_price(Tier::Mid, 0.9);
    assert!(cheap < 3.0 && mid > 4.0 && dear > 15.0, "{cheap} {mid} {dear}");
}

#[test]
fn a_driver_who_finds_no_space_leaves_the_car_near_where_they_were_going() {
    let w = town();
    let target = Vec2::new(200.0, 30.0);
    let far = Vec2::new(-250.0, 0.0);
    let s = w.overflow_spot_near(target, far).expect("somewhere");
    assert!(s.pos.distance(target) < s.pos.distance(far), "near the destination, not where the circling ended: {:?}", s.pos);
    assert!(s.pos.distance(target) <= 250.0);
}

#[test]
fn going_home_without_the_car_weighs_more_than_leaving_it_elsewhere() {
    use super::cars::{LEAVE_CAR_COST, LEAVE_CAR_HOME_COST};
    assert!(LEAVE_CAR_HOME_COST > LEAVE_CAR_COST * 2.0);
}

#[test]
fn a_neighbourhood_of_paths_with_few_spaces_is_car_light() {
    let mut w = town();
    let before = w.car_light_map();
    let home = w.buildings.values().find(|b| b.homes > 0).and_then(|b| w.lots.get(b.lot)).map(|l| l.center).expect("homes");
    let k = crate::parking_market::light_cell_of(home);
    let was = before.get(&k).copied().unwrap_or(0.0);
    // Paths through the homes every 30 m.
    for i in 0..8 {
        let x = -240.0 + i as f32 * 60.0;
        w.add_path(&[Vec2::new(x, -10.0), Vec2::new(x, -125.0)]);
    }
    let after = w.car_light_map();
    let now = after.get(&crate::parking_market::light_cell_of(home)).copied().unwrap_or(0.0);
    assert!(now > was + 0.2, "{was} -> {now}");
    w.vehicles.market.light = Some((w.clock.day(), after));
    assert!(w.car_light_at(home) > 0.2);
}


impl World {
    /// Test helper: the daily pass buys nothing while nobody missed.
    fn buy_back_lots_none_wanted(&mut self) -> bool {
        let before = self.vehicles.market.stats.back_lots_total;
        self.buy_back_lots();
        self.vehicles.market.stats.back_lots_total == before
    }
}

#[test]
fn an_alley_that_would_take_a_neighbour_is_not_cut() {
    let mut w = block_with_backland();
    let (shop, _) = shop_with_plot(&mut w, true);
    w.vehicles.market.missed_at.insert(shop, 5.0);
    let standing: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.demolition.is_none() && b.construction.is_none()).map(|(id, _)| id).collect();
    w.buy_back_lots();
    w.end_alley_trial();
    // Either cut harmlessly or refused; never anyone else's building taken
    // beyond the plot next door bought for it.
    let gone = standing.iter().filter(|b| w.buildings.get(**b).is_none_or(|x| x.demolition.is_some() || x.construction.is_some())).count();
    assert!(gone <= w.vehicles.market.stats.alleys_total as usize, "{gone} taken for {} alleys", w.vehicles.market.stats.alleys_total);
    assert!(w.vehicles.market.stats.alleys_total + w.vehicles.market.stats.alleys_refused_total >= 1, "an alley was tried");
}

/// [r19-fix4] (NR3, night review 2026-11-27) A night tries at most
/// `ALLEY_TRIALS_PER_NIGHT` alleys (each a copy of the whole city and two
/// rebuilds), however many buildings want one and fail; the rest keep
/// their misses for another night.
#[test]
fn a_night_tries_only_a_few_alleys() {
    let mut w = block_with_backland();
    let shops: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.business().is_some() && !b.is_parking() && !b.is_special() && b.operating() && w.lots.get(b.lot).is_some_and(|l| l.car_segment.is_some() && !l.landlocked)).map(|(id, _)| id).collect();
    for &b in &shops {
        w.buildings[b].parking_capacity = 0;
        if let Some(z) = w.buildings[b].business_mut() {
            z.money = 50_000.0;
        }
        w.vehicles.market.missed_at.insert(b, 5.0);
    }
    let alley_wanted = shops.iter().filter(|&&b| w.back_lot_for(b).is_some_and(|l| w.lots[l].landlocked)).count();
    assert!(alley_wanted > super::parking_market::ALLEY_TRIALS_PER_NIGHT, "enough shops want an alley ({alley_wanted})");
    w.buy_back_lots();
    w.end_alley_trial();
    let s = &w.vehicles.market.stats;
    let tried = (s.alleys_total + s.alleys_refused_total) as usize;
    assert!(tried >= 1 && tried <= super::parking_market::ALLEY_TRIALS_PER_NIGHT, "{tried} alleys tried in a night");
}

/// [r19-fix4] (NR9, night review 2026-11-27) The car-light map is not
/// saved: a city just loaded has it at once, the same as before the save,
/// not empty until the next hour.
#[test]
fn a_loaded_city_knows_its_car_light_neighbourhoods_at_once() {
    let mut w = town();
    let home = w.buildings.values().find(|b| b.homes > 0).and_then(|b| w.lots.get(b.lot)).map(|l| l.center).expect("homes");
    for i in 0..8 {
        let x = -240.0 + i as f32 * 60.0;
        w.add_path(&[Vec2::new(x, -10.0), Vec2::new(x, -125.0)]);
    }
    w.vehicles.market.light = None;
    w.refresh_car_light();
    let light = w.car_light_at(home);
    assert!(light > 0.2, "car-light before the save: {light}");
    let back = World::from_ron(&w.to_save_ron().expect("saves")).expect("loads");
    assert!(back.vehicles.market.light.is_some(), "worked out on load");
    assert!((back.car_light_at(home) - light).abs() < 1e-4, "{} after the load", back.car_light_at(home));
}

/// [r19-midnight] The alley trial runs on the city itself, kept aside and
/// put back (no second copy of the city, no full rebuild on it): a refused
/// alley leaves the city exactly as it was, but for the count of refusals.
#[test]
fn a_refused_alley_leaves_the_city_exactly_as_it_was() {
    let mut w = block_with_backland();
    let (shop, plot) = shop_with_plot(&mut w, true);
    let (before, _) = w.fingerprint().expect("save");
    let segs = w.roads.alive_segments().count();
    let roads_version = w.roads.version();
    assert!(!w.cut_alley(shop, plot), "on a full street the trial refuses it");
    assert_eq!(w.vehicles.market.stats.alleys_refused_total, 1);
    w.vehicles.market.stats.alleys_refused_total = 0;
    assert_eq!(w.roads.alive_segments().count(), segs, "no alley");
    assert_eq!(w.roads.version(), roads_version, "the very roads it had");
    assert_eq!(w.fingerprint().expect("save").0, before, "the city as it was");
}

/// [r38-load] The night's alley is tried on a copy off the tick and read at
/// its minute: the same answer as tried at once; [r42-density] a save made
/// in between has it, and cuts the alley too (loading moves the plan's
/// version, not the plan); and if the player drew something meanwhile
/// nothing is cut and the misses are kept.
#[test]
fn an_alley_tried_off_the_tick_is_cut_as_if_tried_at_once() {
    let (mut w, shop, _) = quiet_block_with_backland();
    w.vehicles.market.missed_at.insert(shop, 5.0);
    let mut now = w.exact_copy();
    now.buy_back_lot(shop);
    w.buy_back_lots();
    let roads = w.roads.alive_segments().count();
    assert!(w.vehicles.market.trial.is_some(), "the trial is out");
    let mut loaded = World::from_ron(&w.to_ron().unwrap()).unwrap();
    let mut moved = w.exact_copy();
    let count = |w: &World| (w.vehicles.market.stats.alleys_total, w.vehicles.market.stats.alleys_refused_total, w.vehicles.market.stats.back_lots_total, w.roads.alive_segments().count());
    for x in [&mut w, &mut loaded] {
        x.end_alley_trial();
        assert_eq!(count(x), count(&now));
        assert!(x.vehicles.market.trial.is_none());
    }
    assert_eq!((count(&w).0, count(&w).1), (1, 0), "one alley tried, and cut");
    assert!(w.roads.alive_segments().count() > roads);
    // A field zoned across the street, far from the alley.
    let plan = moved.master.gestures.len();
    moved.add_zone(square(-200.0, 310.0, 60.0, 60.0), LandUse::Industrial);
    assert!(moved.master.gestures.len() > plan, "drawn and built");
    assert_eq!(moved.roads.alive_segments().count(), roads);
    moved.end_alley_trial();
    assert_eq!(moved.roads.alive_segments().count(), roads, "the plan changed: not cut tonight");
    assert_eq!(count(&moved).0, 0);
    assert!(moved.vehicles.market.missed_at.contains_key(&shop));
}

/// A shop of the town with a lot of its own (`spaces`, `used` of them
/// taken), cut into a strip mall's units, one let to a bakery: the host and
/// the bakery.
fn host_and_tenant(w: &mut World, spaces: u16, used: u16) -> (BuildingId, BuildingId) {
    let host = w.buildings.iter().filter(|(_, b)| b.business().is_some() && !b.is_parking() && !b.is_special() && !b.is_tenant() && b.operating() && w.lots.get(b.lot).is_some_and(|l| l.car_segment.is_some() && !l.landlocked)).map(|(id, _)| id).next().expect("a shop");
    let b = &mut w.buildings[host];
    b.units = super::malls::mall_layout(crate::estate::Form::StripMall, 1, 40.0, 500.0);
    b.plot.form = Some(crate::estate::Form::StripMall);
    super::tenants::assign_main(b, false, 0);
    b.parking_capacity = spaces;
    b.parking_used = used;
    let i = b.units.iter().position(|u| u.vacant()).expect("a unit to let");
    let shop = w.open_tenant(host, i, crate::Business::new(crate::BusinessKind::Bakery, 3), None).expect("opens");
    (host, shop)
}

/// [r39-cars] A business renting a unit has no spaces on its own books: its
/// shoppers and staff park in its building's lot free, as the main shop's
/// do, and the plan before setting off says the same as the door. On
/// Harvey's big city 16 of the 221 who drove to a mall's rented shop stood
/// in its lot, the rest at curbs and in paid lots around it.
#[test]
fn a_tenants_people_park_in_the_buildings_own_lot() {
    let mut w = town();
    let (host, shop) = host_and_tenant(&mut w, 6, 0);
    let id = w.citizens.iter().filter(|(_, c)| c.can_work() && c.home.is_some()).map(|(id, _)| id).next().expect("a driver");
    let door = w.building_entrance(shop).unwrap();
    let plan = w.plan_parking(id, shop, door, true, None).expect("a plan");
    let hosts = w.plan_parking(id, host, w.building_entrance(host).unwrap(), true, None).unwrap();
    assert!(plan.lot.is_none() && plan.fee == 0.0, "planned in the building's own lot, free");
    assert_eq!(plan.minutes, hosts.minutes, "as long as for the main shop");
    // At the door.
    if let Some(v) = w.citizens[id].car {
        w.drop_car(v, crate::vehicle::CarEvent::Sold);
    }
    let vid = w.give_car_parked(id, Vec2::new(-200.0, 0.0));
    let car = w.drive_from_spot(vid, plan.stop.0, plan.stop.1, id, crate::vehicle::Errand::Trip).expect("on the road");
    w.citizens[id].activity = Activity::Driving { car, to: Some(shop), purpose: Purpose::Work };
    assert!(w.errand_arrived(car));
    let spot = w.vehicles.cars[vid].spot().expect("parked");
    assert_eq!((spot.kind, spot.building), (crate::vehicle::ParkKind::Building, Some(host)));
    // Full: no space there, for the tenant's people or the main shop's.
    w.buildings[host].parking_used = w.buildings[host].parking_capacity;
    assert_eq!(w.own_space_at(shop, false), None);
    assert_eq!(w.own_space_at(host, false), None);
}

/// [r39-cars] A mall lets its spare spaces to people going somewhere near,
/// not to a neighbor parking for home: that car stood there for days.
#[test]
fn a_mall_lets_no_space_to_a_car_parked_for_home() {
    let mut w = town();
    let (host, _) = host_and_tenant(&mut w, 24, 0);
    let b = &mut w.buildings[host];
    if let Some(z) = b.business_mut() {
        z.closed = false;
    }
    assert!(w.spaces_to_let(host) > 0, "it has spaces to let");
    assert!(w.lot_takes(host, false));
    assert!(!w.lot_takes(host, true));
    let door = w.building_entrance(host).unwrap();
    let offered = |w: &World, home| w.lots_near(door, None, home).any(|o| matches!(o.place, super::cars::ParkPlace::Lot(b, _) if b == host));
    assert!(offered(&w, false) && !offered(&w, true));
    w.buildings[host].plot.form = None;
    assert!(w.lot_takes(host, true), "any other building lets to whoever comes");
}

/// [r39-cars] Sold cars nobody fetched leave town oldest first, the more
/// an hour the more of them wait. It was 12 an hour whatever waited, in no
/// order: 2,228 stood parked around Harvey's DC2, some for 62 days.
#[test]
fn sold_cars_do_not_pile_up_in_the_parking() {
    let mut w = town();
    let id = w.citizens.iter().filter(|(_, c)| c.home.is_some()).map(|(id, _)| id).next().unwrap();
    while w.clock.hour() != 0 {
        run(&mut w, 1);
    }
    run(&mut w, 5 * 1440);
    let tick = w.clock.tick;
    let spot = *{
        let v = w.give_car_parked(id, Vec2::new(-200.0, 0.0));
        w.vehicles.cars[v].spot().unwrap()
    };
    let cars: Vec<crate::VehicleId> = (0..600u64)
        .map(|k| {
            let model = crate::vehicle::VehicleModel::default();
            let v = w.new_car(CitizenId::default(), model, crate::vehicle::CarPlace::Driving(CarId::default()), crate::vehicle::CarEvent::Bought);
            let c = &mut w.vehicles.cars[v];
            c.place = crate::vehicle::CarPlace::Parked(crate::vehicle::ParkSpot { kind: crate::vehicle::ParkKind::Overflow, ..spot });
            c.dealer = Some(BuildingId::default());
            // The last in the list sold first.
            c.since = tick - 2 * 1440 - k;
            v
        })
        .collect();
    let waits = |w: &World, v: crate::VehicleId| w.vehicles.cars.get(v).is_some_and(|c| c.dealer.is_some() && c.spot().is_some());
    for h in 8..19 {
        w.clock.tick = tick + h * 60;
        w.hourly_dealers();
    }
    let left = cars.iter().filter(|v| waits(&w, **v)).count();
    assert!(left < 420, "{left} of 600 still parked after a working day (12 an hour left 468)");
    let old = cars[500..].iter().filter(|v| waits(&w, **v)).count();
    let new = cars[..100].iter().filter(|v| waits(&w, **v)).count();
    assert!(old < 10 && new > 80, "the ones sold first went first: {old} of the oldest 100 left, {new} of the newest");
}

/// [r39-cars] A lot's last spaces go to the cars already on their way: the
/// next driver picks another. Everyone around picked the same one, one got
/// in, and the rest went from full lot to full lot for hours.
#[test]
fn nobody_sets_off_for_spaces_others_are_driving_to() {
    let mut w = town();
    let (host, _) = host_and_tenant(&mut w, 24, 0);
    w.buildings[host].business_mut().unwrap().closed = false;
    let free = w.spaces_to_let(host);
    assert!(free > 1);
    let door = w.building_entrance(host).unwrap();
    let offered = |w: &World| w.lots_near(door, None, false).any(|o| matches!(o.place, super::cars::ParkPlace::Lot(b, _) if b == host));
    let (seg, _, pt) = w.roads.nearest_street(Vec2::new(-100.0, 0.0)).unwrap();
    let (lane, s0, _) = w.traffic.net.nearest_lane_on(seg, pt).unwrap();
    for _ in 0..free {
        assert!(offered(&w));
        let car = w.traffic.spawn_car(CitizenId::default(), None, vec![lane], s0, s0, 0);
        w.traffic.cars[car].errand = crate::vehicle::Errand::ToLot(host);
    }
    assert!(!offered(&w), "{free} spaces, {free} cars on their way");
    assert!(w.lot_takes(host, false), "and it still takes whoever is at its gate");
}

/// [r40-parking] A street short of spaces opens a parking business near it
/// the same day, even when the town as a whole has more paid spaces than
/// cars: on big82 (day 82) nothing opened on the east side where drivers
/// circled, as the town's spaces were counted against all its cars, only
/// yesterday's misses counted, and only the six worst streets were tried.
#[test]
fn a_short_street_opens_parking_there_whatever_the_rest_of_town_has() {
    let mut w = town();
    let target = Vec2::new(100.0, 40.0);
    // A plot free near the trouble.
    let near = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Commercial && l.car_segment.is_some() && l.area() >= 300.0).min_by(|a, b| a.1.center.distance(target).total_cmp(&b.1.center.distance(target))).map(|(id, _)| id).expect("a plot");
    if let Some(b) = w.lots[near].building {
        w.buildings.remove(b);
        w.lots[near].building = None;
    }
    // Plenty of paid spaces far off (more than the town has cars).
    let far = w.lots.iter().filter(|(id, l)| *id != near && l.building.is_none() && l.center.distance(target) > 300.0 && l.car_segment.is_some()).map(|(id, _)| id).next();
    let far = match far {
        Some(f) => f,
        None => {
            let f = w.lots.iter().filter(|(_, l)| l.center.distance(target) > 300.0 && l.car_segment.is_some() && l.land_use == LandUse::Commercial).map(|(id, _)| id).next().expect("a far plot");
            if let Some(b) = w.lots[f].building {
                w.buildings.remove(b);
                w.lots[f].building = None;
            }
            f
        }
    };
    let big = w.build_parking(far).expect("a lot far off");
    w.buildings[big].parking_capacity = (w.vehicles.cars.len() as u16).max(100) + 100;
    for b in w.buildings.values_mut().filter(|b| b.is_parking()) {
        b.parking_peak = b.parking_capacity;
    }
    w.buildings[big].parking_peak = 0;
    // Drivers missed near the target today (nothing rolled yet), and none
    // counted as circling.
    for _ in 0..10 {
        w.vehicles.market.note_miss(target, None, 1.0);
    }
    w.economy.parking_street_today = 0;
    w.concerns = Default::default();
    w.economy.parking_shortage_at = None;
    let rich = w.citizens.iter().find(|(_, c)| c.can_work()).map(|(id, _)| id).unwrap();
    match w.citizens[rich].household {
        Some(h) => w.households[h].money = 50_000.0,
        None => w.citizens[rich].savings = 50_000.0,
    }
    let k = w.config.development_interval;
    w.clock.tick = (w.clock.tick / (3 * k) + 1) * 3 * k;
    let before: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.is_parking()).map(|(id, _)| id).collect();
    let vacant: Vec<LotId> = w.lots.iter().filter(|(id, l)| l.building.is_none() && w.site_clear(*id, SiteRule::STREET)).map(|(id, _)| id).collect();
    assert!(w.maybe_open_parking(&vacant), "today's misses on one street open parking there");
    let new: Vec<BuildingId> = w.buildings.iter().filter(|(id, b)| b.is_parking() && !before.contains(id)).map(|(id, _)| id).collect();
    assert_eq!(new.len(), 1);
    let d = w.lots[w.buildings[new[0]].lot].center.distance(target);
    assert!(d <= 220.0, "near the trouble: {d}");
    assert_eq!(w.vehicles.market.pressure(crate::parking_market::cell_of(target)), 0.0, "today's misses there are met too");
}

/// [r40-parking] Where drivers circle hard, a plot too small (or too cheap)
/// for more than a few surface bays gets a garage of a few decks; where
/// they do not, the same plot is a surface lot as before.
#[test]
fn a_hard_pressed_street_gets_a_garage_on_a_small_or_cheap_plot() {
    let w = town();
    let small = w
        .lots
        .iter()
        .filter(|(id, l)| {
            let tier = Tier::for_land_value(w.land_value.at(l.center));
            let big_mid = (tier == Tier::Mid && l.area() > 500.0) || (tier == Tier::High && l.area() > 300.0);
            l.area() >= super::parking::PRESSING_GARAGE_AREA && !big_mid && crate::parking_layout::surface_capacity(l) < 20 && w.deck_cap(*id).is_none()
        })
        .map(|(id, _)| id)
        .next()
        .expect("a small plot");
    let calm = w.parking_plan(small, false);
    assert!(calm.clone().is_none_or(|d| d == (0..=0)), "not pressed: a surface lot (or nothing): {calm:?}");
    let pressed = w.parking_plan(small, true).expect("pressed: a garage fits");
    assert!(*pressed.start() >= 2, "pressed: decks {pressed:?}");
    let area = w.lots[small].area();
    assert!(((area / 32.0) as u16) * *pressed.start() as u16 > crate::parking_layout::surface_capacity(&w.lots[small]), "more spaces than the surface lot");
}

/// [r40-parking] An apartment building that rents out shops keeps its
/// residents' share of its spaces: shoppers and staff (the main shop's and
/// the tenants' alike) park there only while more than that share is free,
/// and a resident coming home finds one. In round 39 shoppers took them
/// (big82: 192 -> 170 residents parked at home at midnight).
#[test]
fn residents_keep_their_share_of_a_shop_buildings_spaces() {
    let mut w = town();
    let (host, shop) = host_and_tenant(&mut w, 8, 0);
    let b = &mut w.buildings[host];
    b.homes = 6;
    b.jobs = 6;
    assert_eq!(w.kept_for_residents(host), 4, "the homes' half of 8 spaces");
    assert_eq!(w.own_space_at(shop, false), Some(host), "room to spare: shoppers park there");
    w.buildings[host].parking_used = 4;
    assert_eq!(w.own_space_at(shop, false), None, "the tenant's shoppers leave the residents' share");
    assert_eq!(w.own_space_at(host, false), None, "and so do the main shop's");
    assert_eq!(w.own_space_at(host, true), Some(host), "a resident parks at home");
    w.buildings[host].parking_used = 8;
    assert_eq!(w.own_space_at(host, true), None, "full is full");
    // No homes, nothing kept.
    w.buildings[host].homes = 0;
    w.buildings[host].parking_used = 7;
    assert_eq!(w.kept_for_residents(host), 0);
    assert_eq!(w.own_space_at(shop, false), Some(host));
}

/// [r40-parking] Where it presses hard, every lot near is full and the free
/// ground is all backland or parks (big82 round (375,675): five surface
/// lots of 9 to 18 spaces full all day, 33 misses a day), a full surface
/// lot is raised into a garage: its cars stay, its spaces at least double.
#[test]
fn a_full_surface_lot_where_it_presses_hard_is_raised_into_a_garage() {
    let mut w = town();
    let target = Vec2::new(100.0, 40.0);
    let plot = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Commercial && l.car_segment.is_some() && l.area() >= 300.0).min_by(|a, b| a.1.center.distance(target).total_cmp(&b.1.center.distance(target))).map(|(id, _)| id).expect("a plot");
    if let Some(b) = w.lots[plot].building {
        w.buildings.remove(b);
        w.lots[plot].building = None;
    }
    let lot = w.build_parking(plot).expect("a parking lot");
    // A surface lot, opened long ago, full all day.
    let b = &mut w.buildings[lot];
    b.floors = 0;
    b.parking_capacity = 6;
    b.parking_used = 6;
    b.parking_peak = 6;
    b.built_tick = 0;
    for b in w.buildings.values_mut().filter(|b| b.is_parking()) {
        b.parking_peak = b.parking_capacity;
    }
    let at = w.lots[plot].center;
    w.clock.tick += 3 * 1440;
    let k = w.config.development_interval;
    w.clock.tick = (w.clock.tick / (3 * k) + 1) * 3 * k;
    w.concerns = Default::default();
    w.economy.parking_shortage_at = None;
    // Mild trouble: nothing is raised.
    for _ in 0..4 {
        w.vehicles.market.note_miss(at, None, 1.0);
    }
    assert!(!w.maybe_open_parking(&[]), "not pressed hard: no garage");
    assert_eq!(w.buildings[lot].floors, 0);
    for _ in 0..10 {
        w.vehicles.market.note_miss(at, None, 1.0);
    }
    assert!(w.maybe_open_parking(&[]), "pressed hard, no free plot: the full lot is raised");
    let b = &w.buildings[lot];
    assert!(b.floors >= 2, "decks: {}", b.floors);
    assert!(b.parking_capacity >= 12, "spaces at least doubled: {}", b.parking_capacity);
    assert_eq!(b.parking_used, 6, "the cars in it stay");
    assert!(b.tier >= Tier::Mid, "a garage is a building, drawn as one");
    assert_eq!(w.vehicles.market.stats.garages_raised_total, 1);
    // Not again next to it for two days.
    for _ in 0..10 {
        w.vehicles.market.note_miss(at, None, 1.0);
    }
    w.clock.tick += 3 * k;
    assert!(!w.maybe_open_parking(&[]), "one at a time near one spot");
}
