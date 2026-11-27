//! [r19-civic] The city's own buildings go up as building sites
//! (`world/civic_sites.rs`).

use super::*;
use crate::mind::IdleMind;
use crate::power::PowerPlantKind;
use crate::services::{Placeable, ServiceKind};

fn square(x0: f32, y0: f32, w: f32, h: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + w, y0), Vec2::new(x0 + w, y0 + h), Vec2::new(x0, y0 + h)]
}

/// An avenue with civic land north and industry south, a flat map.
fn town() -> World {
    let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), civic_sites: true, ..WorldConfig::test_town() });
    w.economy.treasury = 1_000_000.0;
    w.add_road(&[Vec2::new(-700.0, 0.0), Vec2::new(700.0, 0.0)], 1, 1);
    w.add_zone(square(-690.0, 8.0, 1380.0, 50.0), LandUse::Civic);
    w.add_zone(square(-690.0, -200.0, 1380.0, 192.0), LandUse::Industrial);
    w
}

fn lot_of(w: &World, lu: LandUse, x: f32, min_area: f32) -> LotId {
    w.lots
        .iter()
        .filter(|(_, l)| l.land_use == lu && l.usable() && l.building.is_none() && l.car_access() && l.area() >= min_area)
        .min_by(|a, b| (a.1.center.x - x).abs().total_cmp(&(b.1.center.x - x).abs()))
        .map(|(id, _)| id)
        .expect("a lot")
}

/// Tick until `done` or `days` pass; the ticks it took.
fn run_until(w: &mut World, days: u64, mut done: impl FnMut(&World) -> bool) -> u64 {
    let mut minds = IdleMind;
    for t in 0..days * 1440 {
        if done(w) {
            return t;
        }
        w.tick(&mut minds);
    }
    days * 1440
}

#[test]
fn build_times_go_by_price() {
    let clinic = Construction::civic_days(Placeable::Service(ServiceKind::Health, Tier::Low).cost());
    let coal = Construction::civic_days(Placeable::Plant(PowerPlantKind::Coal).cost());
    let nuclear = Construction::civic_days(Placeable::Plant(PowerPlantKind::Nuclear).cost());
    let stadium = Construction::civic_days(Placeable::Service(ServiceKind::Stadium, Tier::High).cost());
    assert!((1.5..4.0).contains(&clinic), "a clinic a few days: {clinic}");
    assert!(coal > clinic && coal < 7.0, "a coal plant most of a week: {coal}");
    assert!(nuclear >= 14.0 && stadium >= 10.0, "big plants and stadiums weeks: {nuclear} {stadium}");
    assert!(Construction::civic_days(1e9) <= Construction::CIVIC_DAYS.1);
}

/// A clinic placed gives no health cover, pays no upkeep and has only its
/// crew until its site is done; then it covers the street, staffed as
/// placed. The treasury pays its price once, up front: the builder's
/// instalments come out of it, not out of the treasury again.
#[test]
fn a_placed_clinic_covers_nothing_until_built_and_the_treasury_pays_once() {
    let mut w = town();
    let lot = lot_of(&w, LandUse::Civic, 0.0, 420.0);
    let at = w.lots[lot].center;
    let before = w.economy.treasury;
    let price = Placeable::Service(ServiceKind::Health, Tier::Low).cost();
    let clinic = w.build_service(lot, ServiceKind::Health, Tier::Low).expect("clinic placed");
    assert!((w.economy.treasury - (before - price)).abs() < 0.01, "the price is paid on placing");
    let after_placing = w.economy.treasury;
    let b = &w.buildings[clinic];
    let site = b.construction.as_ref().expect("a building site, not open at once");
    assert!(site.civic.is_some_and(|p| p.jobs == ServiceKind::Health.jobs(Tier::Low)), "it keeps the staff it opens with");
    assert!(!b.operating() && b.jobs <= Construction::crew(b.floors), "only the crew works there");
    assert!(w.is_civic_site(clinic) && w.civic_sites() == vec![clinic]);
    assert!(w.site_opens_day(clinic).is_some_and(|d| d >= w.clock.day() + 1));
    w.refresh_coverage();
    assert_eq!(w.coverage_at(at, ServiceKind::Health), 0.0, "no cover from a building site");
    let mut contracted = false;
    let took = run_until(&mut w, 20, |w| {
        contracted |= w.buildings[clinic].construction.as_ref().is_some_and(|c| c.contract.as_ref().is_some_and(|k| k.paid > 0.0));
        w.buildings[clinic].operating()
    });
    assert!(w.buildings[clinic].operating(), "built within 20 days");
    assert!(took > 1440, "it took more than a day: {took}");
    // The same town without the clinic, the same time on: the only
    // difference in the treasury is the price paid once (the town's own
    // road upkeep is the same in both).
    let mut twin = town();
    let mut minds = IdleMind;
    for _ in 0..took {
        twin.tick(&mut minds);
    }
    let spent = twin.economy.treasury - w.economy.treasury;
    assert!(spent <= price + 1.0 && spent >= price * 0.99, "the treasury paid {spent:.2} for a clinic priced {price:.0}: no instalment or upkeep while it was built ({after_placing:.0} after placing)");
    let b = &w.buildings[clinic];
    assert!(b.construction.is_none() && b.jobs == ServiceKind::Health.jobs(Tier::Low), "open with its staff");
    w.refresh_coverage();
    assert!(w.coverage_at(at, ServiceKind::Health) > 0.5, "and it covers its street");
    assert!(contracted, "a builder was hired and paid (out of the price paid up front)");
}

/// A power plant placed gives no megawatts until it opens; the grid says
/// what is being built and when it opens.
#[test]
fn a_placed_plant_gives_no_power_until_built() {
    let mut w = town();
    let lot = lot_of(&w, LandUse::Industrial, 0.0, 600.0);
    let coal = w.build_power(lot, PowerPlantKind::Coal).expect("coal plant placed");
    assert!(w.buildings[coal].construction.as_ref().is_some_and(|c| c.civic.is_some()));
    w.allocate_power();
    assert_eq!(w.economy.power.supply_mw, 0.0, "no megawatts from a building site");
    let (mw, opens) = w.power_under_construction();
    assert!(mw > 0.0 && opens.is_some(), "the grid knows what is coming: {mw} {opens:?}");
    w.open_civic_sites();
    assert!(w.buildings[coal].operating());
    w.allocate_power();
    assert!(w.economy.power.supply_mw > 0.0, "it feeds the grid once open");
    assert_eq!(w.power_under_construction(), (0.0, None));
}

/// A rush opens a site at once for a quarter of its price still to build.
#[test]
fn a_rush_opens_a_site_at_once_for_a_price() {
    let mut w = town();
    let lot = lot_of(&w, LandUse::Civic, 200.0, 420.0);
    let id = w.build_service(lot, ServiceKind::Police, Tier::Mid).unwrap();
    let price = w.rush_price(id).expect("a price");
    assert!((price - Placeable::Service(ServiceKind::Police, Tier::Mid).cost() * civic_sites::RUSH_SHARE).abs() < 0.01);
    let before = w.economy.treasury;
    assert_eq!(w.rush_civic_site(id), Ok(price));
    assert!((w.economy.treasury - (before - price)).abs() < 0.01);
    assert!(w.buildings[id].operating() && w.buildings[id].jobs == ServiceKind::Police.jobs(Tier::Mid));
    assert!(w.rush_civic_site(id).is_err(), "nothing left to rush");
}

/// Old saves: a structure already standing has no site and stays built; a
/// site survives a save and load with its plan.
#[test]
fn a_city_site_survives_a_save_and_standing_buildings_stay_built() {
    let mut w = town();
    let a = w.build_service(lot_of(&w, LandUse::Civic, -300.0, 420.0), ServiceKind::School, Tier::Low).unwrap();
    w.finish_construction(a);
    let b = w.build_service(lot_of(&w, LandUse::Civic, 300.0, 420.0), ServiceKind::Fire, Tier::Low).unwrap();
    let back = World::from_ron(&w.to_ron().unwrap()).expect("loads");
    assert!(back.buildings[a].operating(), "standing stays standing");
    assert_eq!(back.buildings[b].construction, w.buildings[b].construction, "the site and its plan load");
    assert!(back.is_civic_site(b));
}
