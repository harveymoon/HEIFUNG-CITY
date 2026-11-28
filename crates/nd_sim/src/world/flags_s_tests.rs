//! [r19-flagsS] Harvey's sim flags of 2026-11-27: FL14b (who settles the
//! hills) and FL15 (homes up steps are built by hand).

use super::*;
use super::crews::TRUCK_YARD_AFTER;

fn square(x0: f32, y0: f32, w: f32, h: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + w, y0), Vec2::new(x0 + w, y0 + h), Vec2::new(x0, y0 + h)]
}

fn street_town() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.economy.treasury = 1_000_000.0;
    w.add_road(&[Vec2::new(-600.0, 0.0), Vec2::new(600.0, 0.0)], 1, 1);
    w.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 300.0)]);
    w.add_zone(square(-550.0, 10.0, 400.0, 60.0), LandUse::Residential);
    let mut minds = crate::mind::IdleMind;
    for _ in 0..2 {
        w.tick(&mut minds);
    }
    w
}

/// FL15: a plot with only a footpath to its door is carried: the card says
/// from which street and how far, and the labour costs a quarter more.
#[test]
fn a_site_up_a_footpath_is_carried_by_hand_slower_and_dearer() {
    let mut w = street_town();
    let lot = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential && l.building.is_none() && l.car_access()).map(|(id, _)| id).next().expect("a free lot");
    w.build_on(lot);
    let bid = w.lots[lot].building.expect("a site");
    assert!(!w.site_carried(bid), "a plot on the street is not carried");
    assert_eq!(w.carried_site(bid), None);
    let (_, labour_street) = w.job_estimate(bid);
    // The same plot, reached only by the footpath.
    let path = w.roads.nearest_where(Vec2::new(0.0, 150.0), |s| s.kind == crate::roads::RoadKind::Path && s.alive).expect("the path").0;
    w.lots[lot].front_segment = path;
    w.lots[lot].car_segment = None;
    assert!(w.site_carried(bid), "only a footpath to the door");
    let k = w.carried_site(bid).expect("the card line");
    assert!(k.metres > 0.0, "{k:?}");
    let (_, labour_carried) = w.job_estimate(bid);
    assert!((labour_carried - labour_street / CARRY_PACE).abs() < 0.01, "a quarter more labour: {labour_street} -> {labour_carried}");
    // A car reaching it from a side street: not carried.
    w.lots[lot].car_segment = Some(path);
    assert!(!w.site_carried(bid));
}

/// FL14b: a household that can afford only cheap homes leaves out the
/// walk-ups high above their street while a flatter one is free; one that
/// can afford the best takes the higher half.
#[test]
fn the_poor_skip_steep_walk_ups_and_the_rich_take_the_views() {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-600.0, 0.0), Vec2::new(600.0, 0.0)], 1, 1);
    w.add_zone(square(-550.0, 10.0, 1100.0, 60.0), LandUse::Residential);
    let mut minds = crate::mind::IdleMind;
    w.tick(&mut minds);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential && l.building.is_none()).map(|(id, _)| id).collect();
    let homes: Vec<BuildingId> = lots.iter().filter_map(|l| {
        w.build_on(*l);
        w.lots[*l].building
    }).collect();
    assert!(homes.len() > 4, "homes to choose from");
    let climbs: Vec<f32> = homes.iter().map(|b| w.home_climb(*b)).collect();
    assert!(climbs.iter().all(|c| *c >= 0.0));
    let low = w.hill_homes(Tier::Low, homes.clone());
    if climbs.iter().any(|c| *c < super::trips::STEEP_HOME_CLIMB) {
        assert!(low.iter().all(|b| w.home_climb(*b) < super::trips::STEEP_HOME_CLIMB), "no steep walk-ups for the poor");
    } else {
        assert_eq!(low, homes, "all steep: they take what there is");
    }
    let high = w.hill_homes(Tier::High, homes.clone());
    let h = |b: &BuildingId| w.building_lot(*b).map_or(0.0, |l| w.ground_height(l.center));
    let (lo, hi) = homes.iter().map(h).fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
    if hi - lo >= super::trips::VIEW_SPREAD_M {
        assert_eq!(high.len(), (homes.len() / 2).max(4));
        let lowest_kept = high.iter().map(h).fold(f32::INFINITY, f32::min);
        assert!(homes.iter().filter(|b| !high.contains(b)).all(|b| h(b) <= lowest_kept), "the higher half");
    } else {
        assert_eq!(high, homes, "level ground: no view to pay for");
    }
    assert_eq!(w.hill_homes(Tier::Mid, homes.clone()), homes, "the middle is as before");
}

/// FL21: a firm whose lorries keep driving into its own yard (no truck lot
/// near) opens a truck yard on a free industrial plot nearby, once.
#[test]
fn a_firm_whose_lorries_vanish_home_opens_a_truck_yard() {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.economy.treasury = 1_000_000.0;
    w.add_road(&[Vec2::new(-600.0, 0.0), Vec2::new(600.0, 0.0)], 1, 1);
    w.add_zone(square(-300.0, 10.0, 250.0, 70.0), LandUse::Commercial);
    w.add_zone(square(50.0, 10.0, 400.0, 90.0), LandUse::Industrial);
    let mut minds = crate::mind::IdleMind;
    w.tick(&mut minds);
    let shop_lot = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Commercial && l.building.is_none() && l.car_access()).map(|(id, _)| id).next().expect("a shop lot");
    let firm = w.open_business(shop_lot, BusinessKind::Grocery, true).expect("opens");
    // Three lorries home: not yet.
    w.economy.crews.home_today.insert(firm, TRUCK_YARD_AFTER - 1);
    w.daily_crews();
    assert_eq!(w.truck_yard_of(firm), None);
    assert_eq!(w.economy.crews.home_yesterday.get(&firm), Some(&(TRUCK_YARD_AFTER - 1)));
    let s = w.business_story(firm).expect("a story");
    assert!(s.doing.contains("drove into its own yard yesterday"), "{}", s.doing);
    // Four: it opens a truck yard.
    w.economy.crews.home_today.insert(firm, TRUCK_YARD_AFTER);
    w.daily_crews();
    let yard = w.truck_yard_of(firm).expect("a truck yard");
    let y = &w.buildings[yard];
    assert_eq!(y.business.as_ref().map(|z| z.kind), Some(BusinessKind::FleetLot));
    assert!(y.name.ends_with("Truck Yard"), "{}", y.name);
    assert!(w.building_lot(yard).unwrap().center.distance(w.building_lot(firm).unwrap().center) <= super::crews::TRUCK_YARD_REACH);
    // Once.
    w.economy.crews.home_today.insert(firm, 9);
    let before = w.buildings.len();
    w.daily_crews();
    assert_eq!(w.buildings.len(), before, "one truck yard per firm");
    w.finish_construction(yard);
    let s = w.business_story(firm).expect("a story");
    assert!(s.doing.contains("Its lorries park at"), "{}", s.doing);
}
