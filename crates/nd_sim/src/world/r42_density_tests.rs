//! [r42-density] Tests of posts from floor area (`crate::posts`,
//! `World::open_posts`), podium towers (`crate::podium`,
//! `World::raise_podium`) and shops in walking reach.

use super::density_tests::{fill, street, town};
use super::*;
use crate::buildings::Occupant;
use crate::districts::Look;
use crate::estate::{Form, Pressure, PRESSURE_CELL};
use crate::world::test_util::rect;

/// An expensive, busy grid of empty `lu` plots in a town of towers.
fn downtown(lu: LandUse, value: f32) -> World {
    let mut w = town();
    w.add_road(&[Vec2::new(-500.0, 0.0), Vec2::new(500.0, 0.0)], 1, 1);
    w.add_zone(rect(-400.0, 8.0, 800.0, 36.0), lu);
    w.estate.pressure = Pressure::new(w.grid_half(PRESSURE_CELL));
    w.estate.pressure.always = true;
    let n = w.estate.pressure.value.len();
    w.estate.pressure.sample(&vec![220.0; n], &vec![0.0; n]);
    w.skyline.always = true;
    w.land_value.fill(value);
    w
}

fn plots(w: &World, lu: LandUse) -> Vec<LotId> {
    w.lots.iter().filter(|(_, l)| l.usable() && l.car_access() && l.land_use == lu).map(|(id, _)| id).collect()
}

fn office(w: &mut World, floors: u8) -> BuildingId {
    let lot = plots(w, LandUse::Commercial).into_iter().find(|l| w.lots[*l].building.is_none()).expect("a plot");
    w.build_on_as(lot, Some(BusinessKind::Office));
    let id = w.lots[lot].building.unwrap();
    w.finish_construction(id);
    let b = &mut w.buildings[id];
    b.units.clear();
    b.floors = floors;
    b.recompute_capacity();
    b.business_mut().unwrap().days_open = 5;
    id
}

fn staff(w: &mut World, id: BuildingId) {
    let n = w.buildings[id].jobs as usize;
    w.buildings[id].workers = vec![CitizenId::default(); n];
}

/// An office's posts go by its floor area: it opens sparsely and fills up,
/// a few more people a day, to a desk every 14 m2 and no further, while the
/// town has the hands; with none, not a desk.
#[test]
fn a_full_office_fills_its_floors_while_the_town_has_hands() {
    let mut w = downtown(LandUse::Commercial, 0.5);
    let id = office(&mut w, 6);
    let area = w.business_area(id);
    let real = (area / 14.0).floor() as u16;
    let opened = w.buildings[id].jobs;
    assert!((area / opened as f32 - 60.0).abs() < 6.0, "opens at a desk every 60 m2: {area} m2, {opened} posts");
    staff(&mut w, id);
    // Nobody out of work, no empty homes.
    w.economy.jobs_permanent = 2_000;
    w.open_posts();
    assert_eq!(w.buildings[id].jobs, opened, "no hands, no desks");
    // Homes stand empty: people would come for the work.
    w.economy.homes_free = 2_000;
    w.economy.households = 1_000;
    w.economy.working_age = 1_500;
    w.open_posts();
    let next = w.buildings[id].jobs;
    assert!(next > opened && next <= opened + (opened as f32 * job_growth::POSTS_STEP).ceil() as u16, "{opened} -> {next}");
    assert_eq!(w.job_growth.posts_opened_today, (next - opened) as u32);
    assert!(w.economy.posts_room > 0);
    // Not while posts stand open.
    w.open_posts();
    assert_eq!(w.buildings[id].jobs, next, "its last posts are not filled yet");
    for _ in 0..60 {
        staff(&mut w, id);
        w.open_posts();
    }
    assert_eq!(w.buildings[id].jobs, real, "a real office's staff and no more");
    // The posts survive a recount and a save.
    w.buildings[id].recompute_capacity();
    assert_eq!(w.buildings[id].jobs, real);
    assert_eq!(World::from_ron(&w.to_ron().unwrap()).unwrap().buildings[id].jobs, real);
}

/// A building is worth its size: an office that has filled its floors with
/// people is no pricier to buy and pull down than it was half empty.
#[test]
fn a_full_office_is_worth_what_its_building_is() {
    let mut w = downtown(LandUse::Commercial, 0.5);
    let id = office(&mut w, 6);
    let price = w.sale_price(id);
    let b = &mut w.buildings[id];
    let opened = b.jobs;
    b.post_m2 = 14.0;
    b.recompute_capacity();
    assert!(b.jobs > opened * 3 && b.posts_as_opened() == opened);
    assert_eq!(w.sale_price(id), price);
}

/// Twice the plot, twice the posts (posts went by the floor: an office
/// had 4 on 5,000 m2).
#[test]
fn posts_follow_the_plot_as_well_as_the_floors() {
    let mut w = downtown(LandUse::Commercial, 0.5);
    let id = office(&mut w, 4);
    let one = w.buildings[id].jobs;
    let b = &mut w.buildings[id];
    b.ground *= 2.0;
    b.recompute_capacity();
    assert!(b.jobs.abs_diff(one * 2) <= 1, "{one} -> {}", b.jobs);
}

/// A city saved before the rule loads with the posts it had, everyone in
/// work, and keeps them through a recount.
#[test]
fn an_older_city_loads_with_the_posts_it_had() {
    let mut w = downtown(LandUse::Commercial, 0.5);
    let ids: Vec<BuildingId> = (0..4).map(|k| office(&mut w, 2 + k)).collect();
    let mut had = Vec::new();
    for (k, id) in ids.iter().enumerate() {
        let b = &mut w.buildings[*id];
        // As the old rule had it: 3 a floor, 4 a high one.
        b.jobs = b.floors as u16 * if k % 2 == 0 { 3 } else { 4 };
        b.ground = 0.0;
        b.post_m2 = 0.0;
        had.push(b.jobs);
    }
    w.version = 29;
    let mut back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    for (id, had) in ids.iter().zip(&had) {
        let b = &mut back.buildings[*id];
        assert_eq!(b.jobs, *had);
        assert!(b.ground > 0.0 && b.post_m2 > 0.0);
        b.recompute_capacity();
        assert_eq!(b.jobs, *had, "a recount keeps them");
    }
}

/// Expensive, busy land in a high-rise district builds a podium tower at once,
/// on plots joined until the site carries it; apartments hold hundreds, shops
/// fill the podium. The same land under a low look builds none.
#[test]
fn expensive_busy_land_builds_a_podium_tower_at_once() {
    let mut w = downtown(LandUse::Residential, 0.8);
    let lot = plots(&w, LandUse::Residential)[3];
    let want = w.tall_floors_at(lot).expect("land for towers");
    assert!((crate::podium::MIN_FLOORS..=crate::podium::MAX_FLOORS).contains(&want));
    // The town would fill it.
    w.economy.homes_total = 10_000;
    let mut rng = crate::rng_for(1, 1);
    let id = w.raise_podium(lot, &mut rng).expect("a tower");
    let b = &w.buildings[id];
    assert_eq!(b.plot.form, Some(Form::PodiumTower));
    assert!(b.floors >= crate::podium::MIN_FLOORS, "{} floors", b.floors);
    assert!(b.ground >= crate::podium::MIN_SITE_M2, "{} m2", b.ground);
    assert!(w.homes_wanted() < 1e6);
    w.finish_construction(id);
    let b = &w.buildings[id];
    assert!(b.homes >= 60, "{} homes on {} m2", b.homes, b.ground);
    let shops: Vec<_> = b.units.iter().filter(|u| u.shopfront).collect();
    assert!(shops.len() >= 5 && shops.iter().any(|u| u.lo == 1), "shops on two floors of the podium");
    assert!(shops.iter().map(|u| u.area).sum::<f32>() > b.ground, "over the whole plot, not a corner of it");
    // No plot of it is anyone else's.
    for l in b.plot.lots(b.lot) {
        assert_eq!(w.lots[l].building, Some(id));
    }
    assert_eq!(World::from_ron(&w.to_ron().unwrap()).unwrap().buildings[id].homes, b.homes);
    // Cheap land: no towers.
    let next = *plots(&w, LandUse::Residential).last().unwrap();
    assert!(w.tall_floors_at(next).is_some());
    w.land_value.fill(0.3);
    assert_eq!(w.tall_floors_at(next), None, "cheap land");
    w.land_value.fill(0.8);
    w.set_height_limit(Some(40.0));
    assert_eq!(w.tall_floors_at(next), None, "under a height limit");
    w.set_height_limit(None);
    w.skyline.always = false;
    assert_eq!(w.tall_floors_at(next), None, "a village");
    assert!(crate::podium::look_lift(Some(Look::Garden)).is_none());
}

/// Nobody puts up a tower of apartments in a town full of empty ones.
#[test]
fn no_tower_of_apartments_while_homes_stand_empty() {
    let mut w = downtown(LandUse::Residential, 0.8);
    let lot = plots(&w, LandUse::Residential)[3];
    w.economy.homes_total = 5_000;
    w.economy.homes_free = 2_000;
    assert_eq!(w.tower_use_at(lot), None);
    assert!(w.raise_podium(lot, &mut crate::rng_for(1, 1)).is_none());
    // Expensive apartments standing empty are no homes for the people who come.
    w.economy.homes_high = 2_100;
    w.economy.homes_high_free = 1_950;
    assert_eq!(w.economy.homes_open(), 50 + 175);
    w.economy.homes_high = 0;
    w.economy.homes_high_free = 0;
    w.economy.homes_free = 50;
    // A full town with no work to offer builds for a few movers only; one
    // with desks standing empty for the people who would come for them.
    let movers = w.homes_wanted();
    w.economy.posts_room = 3_000;
    assert!(w.homes_wanted() > movers + 1_000.0, "{movers} -> {}", w.homes_wanted());
    assert_eq!(w.tower_use_at(lot), Some(LandUse::Residential));
}

/// An empty home plot on land for towers waits ten days for the town to
/// fill one, then takes an ordinary building (it stood empty for good, and
/// the most expensive streets of a new town with it). The wait outlives a
/// save and roads laid elsewhere, and ends when something is built.
#[test]
fn a_home_plot_waits_ten_days_for_a_tower_and_no_longer() {
    let mut w = downtown(LandUse::Residential, 0.8);
    w.economy.homes_total = 5_000;
    w.economy.homes_free = 2_000;
    w.economy.demand[LandUse::Residential.index()] = 8.0;
    let day = w.clock.day();
    let homes = |w: &World| w.buildings.values().filter(|b| b.land_use == LandUse::Residential).count();
    let builders = |w: &mut World| (0..20).for_each(|_| w.develop());
    builders(&mut w);
    let waiting = w.estate.tower_waits.len();
    assert!(homes(&w) == 0 && waiting > 10, "{waiting} plots wait for a tower");
    let lot = *w.estate.tower_waits.keys().next().unwrap();
    let note = w.tower_note(lot).expect("its card says so");
    assert!(note.contains("homes and offices to spare") && note.contains(&format!("from day {}", day + 10)), "{note}");
    // Saved, and a street laid at the other end of the map.
    let mut w = World::from_ron(&w.to_ron().unwrap()).unwrap();
    w.add_road(&[Vec2::new(-500.0, -400.0), Vec2::new(500.0, -400.0)], 1, 1);
    assert_eq!(w.estate.tower_waits.len(), waiting);
    assert!(w.estate.tower_waits.iter().all(|(l, d)| *d == day && w.tall_floors_at(*l).is_some()));
    w.clock = SimClock::starting_at(day + 9, 12, 0);
    builders(&mut w);
    assert_eq!(homes(&w), 0, "nine days on they still wait");
    w.clock = SimClock::starting_at(day + 10, 12, 0);
    builders(&mut w);
    let built = homes(&w);
    assert!(built > 5, "{built} built on the tenth day");
    assert!(w.buildings.values().all(|b| b.plot.form != Some(Form::PodiumTower)), "ordinary buildings");
    w.forget_tower_waits();
    assert!(w.estate.tower_waits.keys().all(|l| w.lots[*l].building.is_none()));
    assert!(w.estate.tower_waits.len() + built >= waiting);
}

/// Shop land takes apartments over shops while the offices have floors to
/// spare, offices once they are full; ground set aside for offices waits.
#[test]
fn shop_land_takes_homes_over_shops_until_offices_are_wanted() {
    let mut w = downtown(LandUse::Commercial, 0.8);
    let lot = plots(&w, LandUse::Commercial)[3];
    w.economy.homes_total = 10_000;
    w.economy.jobs_permanent = 4_000;
    w.economy.posts_room = 8_000;
    assert_eq!(w.tower_use_at(lot), Some(LandUse::Residential));
    let id = w.raise_podium(lot, &mut crate::rng_for(1, 1)).expect("apartments over shops");
    assert_eq!((w.buildings[id].land_use, w.lots[lot].land_use), (LandUse::Residential, LandUse::Commercial));
    w.finish_construction(id);
    assert!(w.buildings[id].homes > 0 && w.buildings[id].units.iter().any(|u| u.shopfront));
    w.economy.posts_room = 200;
    let other = *plots(&w, LandUse::Commercial).last().unwrap();
    assert_eq!(w.tower_use_at(other), Some(LandUse::Commercial));
    let id = w.raise_podium(other, &mut crate::rng_for(1, 2)).expect("offices over shops");
    w.finish_construction(id);
    let b = &w.buildings[id];
    assert!(b.business().is_some_and(|z| z.kind == BusinessKind::Office) && b.jobs > 50, "{} posts", b.jobs);
    assert!(b.units.iter().any(|u| u.shopfront && u.occupant != Occupant::Main), "its shops are to let");
    w.economy.posts_room = 8_000;
    let l = w.lots[other].polygon.clone();
    w.set_commercial_bias(l, Some(crate::commercial::CommercialSub::Offices)).unwrap();
    assert_eq!(w.tower_use_at(other), None, "the player's office ground");
}

/// A dense street of homes with no food shop in reach opens one under its
/// apartments, one for the whole street, staffed like any shop.
#[test]
fn homes_with_no_shop_in_reach_get_one() {
    let (mut w, homes) = street(6);
    for &b in &homes {
        w.plan_units(b, false);
        fill(&mut w, b, 1.0, 2);
    }
    let grocers = |w: &World| w.buildings.values().filter(|b| b.is_tenant() && b.business().is_some_and(|z| z.kind == BusinessKind::Grocery)).count();
    assert_eq!(grocers(&w), 0);
    w.let_to_the_street();
    let n = grocers(&w);
    assert!((1..=tenants::STREET_LETS_PER_DAY).contains(&n), "{n} grocers on a street of 1.2 km");
    w.let_to_the_street();
    w.let_to_the_street();
    let shops: Vec<Vec2> = w.buildings.values().filter(|b| b.is_tenant()).map(|b| w.lots[b.lot].center).collect();
    for &b in &homes {
        let p = w.lots[w.buildings[b].lot].center;
        assert!(shops.iter().any(|s| s.distance(p) <= tenants::SHOP_REACH + 1.0), "everyone within reach of a shop");
    }
    assert!(shops.len() <= 6, "and no more than it takes: {}", shops.len());
}

/// A street of many homes has many shops under them: a shop for every
/// ninety people living around it, of kinds that pay, whatever is being
/// built or stands on shelves across town.
#[test]
fn a_crowded_street_fills_its_shopfronts() {
    let (mut w, homes) = street(6);
    for &b in &homes {
        w.plan_units(b, false);
        fill(&mut w, b, 1.0, 6);
    }
    w.economy.population = 5_000;
    let opened = |w: &World| -> Vec<(Vec2, BusinessKind)> { w.buildings.values().filter(|b| b.is_tenant()).map(|b| (w.lots[b.lot].center, b.business().unwrap().kind)).collect() };
    let shops_pay = |w: &mut World, cover: f32| {
        for k in [BusinessKind::Grocery, BusinessKind::Bakery, BusinessKind::Diner, BusinessKind::NoodleBar] {
            w.economy.business_cover[k.index()] = cover;
            w.economy.business_cover_seen[k.index()] = true;
        }
    };
    shops_pay(&mut w, 0.95);
    for _ in 0..10 {
        w.let_to_the_street();
    }
    let few = opened(&w);
    assert!(few.iter().all(|s| s.1 == BusinessKind::Grocery) && few.len() <= 6, "nothing pays: only the grocers in reach, {}", few.len());
    shops_pay(&mut w, 1.3);
    w.let_to_the_street();
    assert_eq!(opened(&w).len(), few.len() + tenants::STREET_LETS_PER_DAY);
    for _ in 0..20 {
        w.let_to_the_street();
    }
    let shops = opened(&w);
    assert!(BusinessKind::ALL.iter().filter(|k| shops.iter().any(|s| s.1 == **k)).count() >= 3, "of several kinds");
    for &b in homes.iter().filter(|b| w.buildings[**b].units.iter().any(|u| u.vacant() && u.shopfront)) {
        let p = w.lots[w.buildings[b].lot].center;
        let near = shops.iter().filter(|s| s.0.distance(p) <= tenants::STREET_REACH).count();
        let people: usize = homes.iter().filter(|h| w.lots[w.buildings[**h].lot].center.distance(p) <= tenants::STREET_REACH).map(|h| w.buildings[*h].residents.len()).sum();
        assert!(people < (near + 1) * tenants::PEOPLE_A_SHOP, "{people} people and {near} shops on the street");
    }
}

/// A tower's own people keep the shops in its podium, on a street that has
/// shops enough for everyone else.
#[test]
fn a_full_tower_lets_the_shops_in_its_podium() {
    let mut w = downtown(LandUse::Commercial, 0.8);
    let lot = plots(&w, LandUse::Commercial)[3];
    w.economy.homes_total = 10_000;
    w.economy.jobs_permanent = 4_000;
    w.economy.posts_room = 8_000;
    let id = w.raise_podium(lot, &mut crate::rng_for(1, 1)).expect("apartments over shops");
    w.finish_construction(id);
    w.economy.population = 5_000;
    for k in [BusinessKind::Grocery, BusinessKind::Bakery, BusinessKind::NoodleBar] {
        w.economy.business_cover[k.index()] = 1.2;
        w.economy.business_cover_seen[k.index()] = true;
    }
    // Ten bakers across the street: shops enough by the street's count.
    let next = w.lots.keys().find(|l| *l != lot && w.lots[*l].building.is_none() && w.lots[*l].center.distance(w.lots[lot].center) < tenants::STREET_REACH).expect("a plot near it");
    for i in 0..10 {
        let mut b = Building::new(next, LandUse::Commercial, 1, Tier::Mid, i, format!("Baker {i}"), 0, 0.5);
        b.jobs = 2;
        let b = w.buildings.insert(b);
        w.set_business(b, Some(Business::new(BusinessKind::Bakery, 2)));
    }
    let shops = |w: &World| w.buildings.values().filter(|b| b.unit_of == Some(id)).count();
    w.buildings[id].residents = (0..80).map(|_| CitizenId::default()).collect();
    w.let_to_the_street();
    assert_eq!(shops(&w), 0, "eighty people and ten bakers across the street");
    w.buildings[id].residents = (0..300).map(|_| CitizenId::default()).collect();
    for _ in 0..5 {
        w.let_to_the_street();
    }
    assert_eq!(shops(&w), 300 / tenants::PEOPLE_A_SHOP, "a shop for every ninety of its own");
}

/// Ground with buildings of some height around it is inside a dense block
/// (paved, not lawn); between bungalows, at the edge of town or as wide as
/// a park it is not.
#[test]
fn ground_inside_a_dense_block_is_known() {
    let mut w = town();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_zone(rect(-300.0, 8.0, 600.0, 36.0), LandUse::Residential);
    w.add_zone(rect(-300.0, -44.0, 600.0, 36.0), LandUse::Residential);
    let lots = plots(&w, LandUse::Residential);
    let all: Vec<BuildingId> = lots.into_iter().filter_map(|l| crate::world::test_util::built(&mut w, l)).collect();
    let mid = Vec2::new(0.0, 20.0);
    let set = |w: &mut World, floors: u8| all.iter().for_each(|b| w.buildings[*b].floors = floors);
    set(&mut w, 8);
    assert!(w.dense_ground().encloses(mid, 400.0));
    assert!(!w.dense_ground().encloses(mid, 20_000.0), "a park, not a court");
    assert!(!w.dense_ground().encloses(Vec2::new(0.0, 200.0), 400.0), "open land behind the street");
    set(&mut w, 2);
    assert!(!w.dense_ground().encloses(mid, 400.0), "bungalows keep their lawns");
}

/// The same offenses frighten a crowded street less than an empty one: each
/// of its people has the less to fear.
#[test]
fn fear_is_shared_by_the_people_on_the_street() {
    let (mut w, homes) = street(6);
    let at = w.lots[w.buildings[homes[homes.len() / 2]].lot].center;
    w.society.crime.hotspots.push(crate::crime::Hotspot { pos: at, heat: 6.0 });
    let quiet = w.fear_at(at);
    assert!((quiet - 6.0).abs() < 1e-3);
    for &b in &homes {
        fill(&mut w, b, 1.0, 4);
    }
    w.daily_density();
    let n = w.estate.pressure.residents_near(at, crate::crime::FEAR_RADIUS);
    for &b in &homes {
        fill(&mut w, b, 1.0, 40);
    }
    w.daily_density();
    let crowd = w.estate.pressure.residents_near(at, crate::crime::FEAR_RADIUS);
    assert!(n > 0.0 && crowd > 2.0 * crate::crime::FEAR_CROWD, "{n} then {crowd} people around it");
    assert!((w.fear_at(at) - 6.0 * crate::crime::FEAR_CROWD / crowd).abs() < 1e-3);
    // The bar on that street is as safe as its people feel, too.
    let bar = homes[homes.len() / 2];
    w.set_business(bar, Some(Business::new(BusinessKind::Venue, 4)));
    let crowded = w.place_character(bar).expect("a place").safety;
    for &b in &homes {
        fill(&mut w, b, 1.0, 0);
    }
    w.daily_density();
    let empty = w.place_character(bar).expect("a place").safety;
    assert!(crowded > empty + 0.1, "safety {crowded} on the crowded street, {empty} on the empty one");
}

/// The town's empty desks meet a shortage of jobs before new workplaces
/// are built for it, and never make a shortage of homes.
#[test]
fn room_in_the_offices_meets_a_job_shortage() {
    let mut e = Economy { working_age: 1_000, households: 600, jobs_permanent: 600, ..Economy::default() };
    let short = e.job_gap();
    assert!(short > 0.3);
    e.posts_room = 100;
    assert!(e.job_gap() < short && e.job_gap() > 0.0);
    e.posts_room = 5_000;
    assert_eq!(e.job_gap(), 0.0);

}
