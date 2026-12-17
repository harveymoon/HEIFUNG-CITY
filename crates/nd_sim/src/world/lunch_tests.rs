//! [lunch] Breakfast before leaving home and a lunch break near work.

use super::*;
use crate::market::{Business, BusinessKind, Resource};
use crate::mind::IdleMind;
use crate::world::test_util::square;

fn town() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_zone(square(-200.0, 10.0, 190.0), LandUse::Commercial);
    w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
    let mut minds = IdleMind;
    for _ in 0..12 * 60 {
        w.tick(&mut minds);
    }
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
    // Households move into the finished homes.
    for _ in 0..120 {
        w.tick(&mut minds);
    }
    w
}

#[test]
fn a_hungry_worker_buys_lunch_near_work_and_eats() {
    let mut w = town();
    // A bakery with bread in the shop zone, and someone at work next door.
    let shops: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Commercial).map(|(id, _)| id).collect();
    assert!(shops.len() >= 2, "two commercial buildings");
    let (bakery, work) = (shops[0], shops[1]);
    {
        let b = &mut w.buildings[bakery];
        let mut bz = Business::new(BusinessKind::Bakery, b.jobs.max(4));
        bz.add(Resource::BakedGoods, 20.0);
        b.put_business(Some(bz));
    }
    w.clock.tick = (w.clock.tick / 1440 + 1) * 1440 + 12 * 60;
    let hour = w.clock.hour() as u8;
    if !w.buildings[bakery].serves_at(hour) {
        return; // its hours do not cover noon (the look decides): nothing to test
    }
    let id = w.citizens.keys().next().expect("someone moved in");
    {
        let c = &mut w.citizens[id];
        c.work = Some(work);
        c.inside = Some(work);
        c.activity = Activity::Working;
        c.satiety = 0.2;
        c.savings = 500.0;
    }
    let stock = w.buildings[bakery].business().unwrap().stock_of(Resource::BakedGoods);
    w.lunch_breaks();
    assert!(w.citizens[id].satiety > 0.2, "fed: {}", w.citizens[id].satiety);
    assert!(w.buildings[bakery].business().unwrap().stock_of(Resource::BakedGoods) < stock, "from the bakery's shelf");
    assert_eq!(w.economy.market.food.today.lunches, 1);
    // Off for the probes' "before" runs.
    w.citizens[id].satiety = 0.2;
    w.economy.market.lunch_off = true;
    w.lunch_breaks();
    assert!((w.citizens[id].satiety - 0.2).abs() < 1e-6);
}

#[test]
fn breakfast_comes_from_the_pantry_before_leaving_hungry() {
    let mut w = town();
    let id = w.citizens.iter().find(|(_, c)| c.home.is_some() && c.household.is_some()).map(|(id, _)| id).expect("a resident");
    let (home, hid) = (w.citizens[id].home.unwrap(), w.citizens[id].household.unwrap());
    w.households[hid].groceries = 3.0;
    {
        let c = &mut w.citizens[id];
        c.inside = Some(home);
        c.activity = Activity::AtHome;
        c.satiety = 0.3;
    }
    w.breakfast(id);
    assert!(w.citizens[id].satiety > 0.7, "ate: {}", w.citizens[id].satiety);
    assert!((w.households[hid].groceries - 2.0).abs() < 1e-6);
    // Not hungry: no second breakfast.
    w.breakfast(id);
    assert!((w.households[hid].groceries - 2.0).abs() < 1e-6);
}

#[test]
fn a_worker_walks_out_to_lunch_sits_at_the_shop_and_goes_back_to_work() {
    let mut w = town();
    let shops: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Commercial).map(|(id, _)| id).collect();
    assert!(shops.len() >= 2, "two commercial buildings");
    // [r19-feat2] Work next door (lunch walks only to a shop close to work).
    let bakery = shops[0];
    let bd = w.building_entrance(bakery).unwrap();
    let work = *shops[1..].iter().min_by(|a, b| w.building_entrance(**a).unwrap().distance(bd).total_cmp(&w.building_entrance(**b).unwrap().distance(bd))).unwrap();
    assert!(w.building_entrance(work).unwrap().distance(bd) <= lunch::LUNCH_WALK_REACH, "a shop near the bakery");
    {
        let b = &mut w.buildings[bakery];
        let mut bz = Business::new(BusinessKind::Bakery, b.jobs.max(4));
        bz.add(Resource::BakedGoods, 20.0);
        b.put_business(Some(bz));
    }
    w.clock.tick = (w.clock.tick / 1440 + 1) * 1440 + 12 * 60;
    let hour = w.clock.hour() as u8;
    if !w.buildings[bakery].serves_at(hour) {
        return;
    }
    let id = w.citizens.keys().next().expect("someone moved in");
    let door = w.building_entrance(work).unwrap();
    {
        let c = &mut w.citizens[id];
        c.work = Some(work);
        c.inside = Some(work);
        c.activity = Activity::Working;
        c.satiety = 0.2;
        c.savings = 500.0;
        c.pos = door;
    }
    w.lunch_breaks();
    assert!(w.citizens[id].satiety > 0.2, "fed");
    assert_eq!(w.lunch_place(id), Some(bakery), "out to lunch");
    assert!(w.citizens[id].activity.is_traveling(), "left work: {:?}", w.citizens[id].activity);
    assert!(w.activity_line(id).starts_with("off to lunch at"), "{}", w.activity_line(id));
    let mut minds = IdleMind;
    let mut at_shop = None;
    let mut back = None;
    for t in 0..240u64 {
        w.tick(&mut minds);
        let c = &w.citizens[id];
        if at_shop.is_none() && matches!(c.activity, Activity::Visiting(b) if b == bakery) {
            assert!(c.inside.is_none(), "drawn at the door, not inside");
            assert!(w.activity_line(id).starts_with("on lunch at"), "{}", w.activity_line(id));
            assert_eq!(w.buildings[bakery].visitors, 1, "counted in at the door");
            at_shop = Some(t);
        }
        if at_shop.is_some() && matches!(c.activity, Activity::Working) && c.inside == Some(work) {
            back = Some(t);
            break;
        }
    }
    let (s, b) = (at_shop.expect("reached the bakery"), back.expect("back at work"));
    // 10-15 minutes at the shop, plus the walk back.
    assert!(b - s >= 10, "stayed {} min", b - s);
    // [r39-hunt] (BH-1) And counted out: every lunch took a place in the
    // shop for good, till it was "packed" with nobody in it.
    assert_eq!(w.buildings[bakery].visitors, 0, "nobody is there any more");
    assert_eq!(w.lunch_place(id), None);
    // [r19-feat2] Once a day: hungry again within the day, the bite is
    // eaten at work (no second walk; a skint worker walked out every hour).
    w.citizens[id].satiety = 0.2;
    w.lunch_breaks();
    assert!(w.citizens[id].satiety > 0.2, "fed again");
    assert_eq!(w.lunch_place(id), None, "no second walk today");
    assert!(matches!(w.citizens[id].activity, Activity::Working));
}

/// [r19-fix7] SR2: a broke worker skips the bakery quietly: no hourly
/// "Couldn't afford anything" and no mood hit.
#[test]
fn a_broke_worker_skips_lunch_without_feeling_skint_every_hour() {
    let mut w = town();
    let shops: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Commercial).map(|(id, _)| id).collect();
    let (bakery, work) = (shops[0], shops[1]);
    {
        let b = &mut w.buildings[bakery];
        let mut bz = Business::new(BusinessKind::Bakery, b.jobs.max(4));
        bz.add(Resource::BakedGoods, 20.0);
        b.put_business(Some(bz));
    }
    w.clock.tick = (w.clock.tick / 1440 + 1) * 1440 + 12 * 60;
    if !w.buildings[bakery].serves_at(w.clock.hour() as u8) {
        return;
    }
    let id = w.citizens.keys().next().expect("someone moved in");
    {
        let c = &mut w.citizens[id];
        c.work = Some(work);
        c.inside = Some(work);
        c.activity = Activity::Working;
        c.satiety = 0.2;
        c.savings = crate::economy::OVERDRAFT - 10.0;
        c.mood = 0.5;
    }
    if let Some(h) = w.citizens[id].household {
        w.households[h].money = crate::economy::OVERDRAFT - 10.0;
    }
    for _ in 0..3 {
        w.lunch_breaks();
    }
    let c = &w.citizens[id];
    assert!((c.mood - 0.5).abs() < 1e-6, "no mood hit: {}", c.mood);
    assert!(!c.thought.contains("Skint"), "{}", c.thought);
}
