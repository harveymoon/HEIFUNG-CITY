//! [tenants] Several businesses in one building (`world/tenants.rs`):
//! units from floors and street front, old saves cut into units with
//! nobody laid off, empty units let, rent by floor area to the owner,
//! tenants out when the building comes down, the books exact throughout.

use super::*;
use crate::bank::Account;
use crate::buildings::{Occupant, Unit};
use crate::mind::IdleMind;

fn plain(lu: LandUse, floors: u8, tier: Tier) -> Building {
    Building::new(LotId::default(), lu, floors, tier, 7, "Test Block".into(), 0, 0.5)
}

/// Units follow the building: a walk-up of homes is one thing, a block of
/// flats has shops along its street front (one per 14 m), an office block
/// a shopfront and its upper floors in ranges (eight at most), a
/// supertall a two-storey mall base; a forecourt or a shed is never split.
#[test]
fn units_follow_floors_and_street_front() {
    assert!(tenants::unit_layout(&plain(LandUse::Residential, 2, Tier::Mid), 30.0, 300.0).is_empty(), "a walk-up is homes only");
    let flats = tenants::unit_layout(&plain(LandUse::Residential, 5, Tier::Mid), 30.0, 300.0);
    assert_eq!(flats.len(), 2, "two shops along 30 m");
    assert!(flats.iter().all(|u| u.shopfront && u.lo == 0 && u.hi == 0 && u.vacant()));
    assert!((flats.iter().map(|u| u.area).sum::<f32>() - 300.0).abs() < 1e-3, "the ground floor between them");
    assert!(tenants::unit_layout(&plain(LandUse::Residential, 5, Tier::Mid), 0.0, 300.0).is_empty(), "no street front, no shops");
    let tower = tenants::unit_layout(&plain(LandUse::Commercial, 40, Tier::High), 20.0, 500.0);
    let floors: Vec<&Unit> = tower.iter().filter(|u| !u.shopfront).collect();
    assert!(floors.len() <= 8 && floors.len() >= 5, "offices in ranges: {}", floors.len());
    assert_eq!(floors.first().unwrap().lo, 1);
    assert_eq!(floors.last().unwrap().hi, 39, "every floor let");
    let mut mall = plain(LandUse::Residential, 60, Tier::High);
    mall.plot.tower = Some(crate::towers::Tower { height: 240.0, design: crate::towers::TowerDesign::DecoSpire, seed: 1, started_day: 0, topped_out_day: None, record_bid: false });
    let base = tenants::unit_layout(&mall, 25.0, 900.0);
    assert!(base.len() >= 4 && base.iter().all(|u| u.shopfront && u.hi == 1), "a mall base under the flats");
    let mut dealer = plain(LandUse::Commercial, 2, Tier::Mid);
    dealer.put_business(Some(Business::new(BusinessKind::CarDealer, 6)));
    assert!(tenants::unit_layout(&dealer, 30.0, 300.0).is_empty(), "a forecourt is one business");
}

/// The units' jobs: an office block's own jobs spread over its units (the
/// same total however it is let); its own business has those of its own
/// units; an office takes the floors and the shops under it are let. On a
/// save from before units its business keeps units for all its staff.
#[test]
fn the_buildings_own_business_keeps_the_units_its_kind_wants() {
    let mut b = plain(LandUse::Commercial, 4, Tier::Mid);
    // (A storey of 300 m2, as the units are cut from.)
    b.ground = 300.0 / crate::posts::BUILT_COVER;
    b.recompute_capacity();
    let all = b.jobs;
    b.units = tenants::unit_layout(&b, 28.0, 300.0);
    b.put_business(Some(Business::new(BusinessKind::Office, all)));
    b.recompute_capacity();
    tenants::assign_main(&mut b, false, 0);
    b.recompute_capacity();
    assert!(b.units.iter().filter(|u| u.shopfront).all(|u| u.vacant()), "the shops under offices are to let");
    assert!(b.units.iter().filter(|u| !u.shopfront).all(|u| u.occupant == Occupant::Main));
    let sum: u16 = b.units.iter().map(|u| u.jobs).sum();
    assert!(sum.abs_diff(all) <= b.units.len() as u16, "the units hold the building's jobs: {sum} of {all}");
    assert!(b.jobs < all, "the office has its floors only");
    let mut old = plain(LandUse::Commercial, 4, Tier::Mid);
    old.put_business(Some(Business::new(BusinessKind::Office, all)));
    old.units = tenants::unit_layout(&old, 28.0, 300.0);
    old.recompute_capacity();
    tenants::assign_main(&mut old, false, all);
    old.recompute_capacity();
    assert!(old.jobs >= all, "units enough for all its staff");
}

/// A save from before units loads: every building that can be let in
/// parts is cut into units, its business keeping units for all its staff
/// (nobody is laid off, no business is lost), the rest to let; the books
/// balance, and the units survive a save.
#[test]
fn an_old_save_is_cut_into_units_and_nobody_loses_a_job() {
    let text = super::legacy_save_text();
    assert!(!text.contains("unit_of") && !text.contains("shopfront"), "the fixture is from before units");
    let w = World::from_ron(&text).expect("the old save loads");
    let cut: Vec<&Building> = w.buildings.values().filter(|b| !b.units.is_empty()).collect();
    assert!(!cut.is_empty(), "some buildings are let in parts");
    for b in w.buildings.values() {
        assert!(b.workers.len() <= b.jobs as usize || b.construction.is_some(), "{} keeps all its staff: {}/{}", b.name, b.workers.len(), b.jobs);
        assert!(!b.is_tenant(), "no tenants yet, only empty units");
    }
    for b in cut.iter().filter(|b| b.business().is_some()) {
        assert!(b.units.iter().any(|u| u.occupant == Occupant::Main), "{}: its business is still in it", b.name);
    }
    assert_eq!(w.ledger_sum(), 0);
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    let n: usize = w.buildings.values().map(|b| b.units.len()).sum();
    assert_eq!(back.buildings.values().map(|b| b.units.len()).sum::<usize>(), n);
}

/// A shop opens in an empty unit: a business of its own (account, staff,
/// books), on its host's lot, paying rent for its floor area to the
/// host's owner; twice the floor, twice the rent. When the building comes
/// down the tenant goes with it (its staff let go, its account closed) and
/// the books balance at every step.
#[test]
fn a_tenant_rents_by_floor_area_and_leaves_with_its_building() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("loads");
    let (host, i) = w
        .buildings
        .iter()
        .find_map(|(id, b)| b.units.iter().position(|u| u.vacant() && u.shopfront).filter(|_| b.operating()).map(|i| (id, i)))
        .expect("an empty shopfront");
    let tid = w.open_tenant(host, i, Business::new(BusinessKind::Bakery, 3), None).expect("opens");
    assert_eq!(w.ledger_sum(), 0);
    assert!(w.buildings[tid].is_tenant() && w.buildings[tid].lot == w.buildings[host].lot);
    assert_eq!(w.buildings[host].units[i].occupant, Occupant::Tenant(tid));
    assert_eq!(w.tenants_of(host), vec![tid]);
    assert_eq!(w.host_of(tid), host);
    assert!(w.economy.bank.has(Account::Business(tid)), "its own till");
    assert_eq!(w.buildings[tid].jobs, w.buildings[host].units[i].jobs);
    let rent = w.shop_rent(tid);
    assert!(rent > 0.0, "a tenant pays rent");
    assert!((w.business_area(tid) - w.buildings[host].units[i].area).abs() < 1e-3);
    w.buildings.get_mut(host).unwrap().units[i].area *= 2.0;
    assert!((w.shop_rent(tid) - 2.0 * rent).abs() < 1e-3 * rent.max(1.0), "rent by floor area");
    let jobless = w.citizens.iter().find(|(_, c)| c.work.is_none() && c.can_work()).map(|(id, _)| id);
    if let Some(c) = jobless {
        w.assign_job(c, tid);
        assert_eq!(w.citizens[c].work, Some(tid));
    }
    w.demolish(host);
    w.sync_tenants();
    assert!(!w.buildings.contains_key(tid), "the tenant left with its building");
    if let Some(c) = jobless {
        assert_ne!(w.citizens[c].work, Some(tid));
    }
    assert_eq!(w.reconcile_ledger(), 0);
    assert_eq!(w.ledger_sum(), 0);
    assert!(!w.economy.bank.has(Account::Business(tid)), "its account closed");
}

/// Left to run, owners let empty units and the tenants trade, hire and pay
/// rent; the books stay exact to the unit with nothing moved outside the
/// door. Deterministic: two runs from the same save let the same units.
#[test]
fn units_are_let_over_days_with_the_books_exact() {
    let run = || {
        let mut w = World::from_ron(&super::legacy_save_text()).expect("loads");
        let mut minds = IdleMind;
        for _ in 0..3 * 1440 {
            w.tick(&mut minds);
        }
        w
    };
    let mut w = run();
    assert_eq!(w.reconcile_ledger(), 0);
    assert_eq!(w.ledger_sum(), 0);
    let tenants: Vec<(BuildingId, String)> = w.buildings.iter().filter(|(_, b)| b.is_tenant()).map(|(id, b)| (id, b.name.clone())).collect();
    assert!(w.economy.market.tenants_let_total > 0, "some units were let");
    for (t, _) in &tenants {
        let host = w.buildings[*t].unit_of.unwrap();
        assert!(w.buildings[host].units.iter().any(|u| u.occupant == Occupant::Tenant(*t)), "every tenant has its unit");
    }
    let again = run();
    let tenants2: Vec<(BuildingId, String)> = again.buildings.iter().filter(|(_, b)| b.is_tenant()).map(|(id, b)| (id, b.name.clone())).collect();
    assert_eq!(tenants, tenants2, "the same units let to the same shops");
}

/// [r33-fixes] (r32 review (b)) A tenant that leaves goes through
/// `remove_building`, which also runs `estate_building_gone` (since
/// d3dbfd80). For a tenant that is right and only does one thing: a tenant
/// with an owner (a firm's branch opened in a unit) leaves its owner's
/// books. Before, the owner kept the dead record id in its properties. The
/// host keeps its lot and its own owner's books are untouched.
#[test]
fn a_tenant_that_leaves_leaves_its_owners_books() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("loads");
    let (host, i) = w
        .buildings
        .iter()
        .find_map(|(id, b)| b.units.iter().position(|u| u.vacant() && u.shopfront).filter(|_| b.operating()).map(|i| (id, i)))
        .expect("an empty shopfront");
    let tid = w.open_tenant(host, i, Business::new(BusinessKind::Bakery, 3), None).expect("opens");
    let firm = w.new_owner("Test Bakeries".into(), crate::estate::OwnerKind::Firm { kind: BusinessKind::Bakery });
    w.give_to(tid, firm, 0.0);
    let landlord = w.new_owner("Test Landlord".into(), crate::estate::OwnerKind::Developer);
    w.give_to(host, landlord, 0.0);
    assert!(w.estate.owners[firm].properties.contains(&tid));
    let lot = w.buildings[host].lot;
    w.vacate_tenant(tid, None);
    assert!(!w.buildings.contains_key(tid));
    assert!(!w.estate.owners[firm].properties.contains(&tid), "no dead record in the firm's books");
    assert_eq!(w.estate.owners[landlord].properties, vec![host], "the host's owner is untouched");
    assert_eq!(w.lots[lot].building, Some(host), "the host keeps its lot");
    assert_eq!(w.buildings[host].units[i].occupant, Occupant::Vacant);
}

/// [r37-econ] (audit item 41) One table of letting allowances: each kind of
/// host its own allowance a day and its units a building a day, and the
/// kind read off the building (a mall form, a mega-block, the rest the
/// street).
#[test]
fn one_letting_table_for_every_kind_of_host() {
    use tenants::LetClass;
    let allowances: Vec<usize> = LetClass::ALL.iter().map(|c| c.allowance()).collect();
    assert_eq!(allowances, vec![8, 2, 5, 4]);
    assert!(LetClass::ALL.iter().all(|c| c.units_a_day() <= c.allowance()), "one building cannot take more than the day's allowance");
    let mut b = plain(LandUse::Commercial, 2, Tier::Mid);
    assert_eq!(LetClass::of(&b), LetClass::Street);
    b.plot.form = Some(crate::estate::Form::Mall);
    assert_eq!(LetClass::of(&b), LetClass::Mall);
    b.plot.form = Some(crate::estate::Form::MegaBlock);
    assert_eq!(LetClass::of(&b), LetClass::Mega);
}

/// [r39-hunt] (BH-4) A place whose own business is gone (its floors are
/// others' or to let) has no posts: its staff are let go at the day's
/// books instead of staying on, paid, for good (three office blocks in
/// Harvey's big city had 15 to 20 each). Who has a post keeps it.
#[test]
fn a_place_lets_go_of_staff_it_has_no_posts_for() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("loads");
    let host = w.buildings.iter().find(|(_, b)| !b.units.is_empty() && b.operating() && b.workers.len() >= 2).map(|(id, _)| id).expect("a block with staff");
    let staff = w.buildings[host].workers.clone();
    let keeps = w.buildings.iter().find(|(id, b)| *id != host && b.operating() && !b.workers.is_empty() && b.workers.len() <= b.jobs as usize && b.business().is_some_and(|z| !z.closed && z.broke_days == 0)).map(|(id, _)| id).expect("another employer");
    let kept = w.buildings[keeps].workers.clone();
    w.vacate_main(host);
    assert_eq!(w.buildings[host].jobs, 0, "none of its units are its own");
    w.daily_businesses();
    assert!(w.buildings[host].workers.is_empty(), "no posts, no staff");
    assert!(staff.iter().all(|c| w.citizens[*c].work.is_none()), "and they know it");
    assert_eq!(w.buildings[keeps].workers, kept);
}
