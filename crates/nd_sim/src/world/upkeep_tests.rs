//! [r45-homes] What rents and takings keep standing (`world/upkeep.rs`).

use super::test_util::{lot_near, square, TestCity};
use super::upkeep::wear_a_day;
use super::*;
use crate::land_value::{Channel, LandValueBuilder};
use crate::market::{Business, BusinessKind};

/// Two blocks of cheap homes and a works on one street, nobody in yet.
fn street() -> (World, BuildingId, BuildingId, BuildingId) {
    let mut w = TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
    w.add_zone(square(-390.0, 10.0, 190.0), LandUse::Industrial);
    let ids: Vec<BuildingId> = [(40.0, LandUse::Residential), (160.0, LandUse::Residential), (-300.0, LandUse::Industrial)]
        .into_iter()
        .map(|(x, lu)| {
            let lot = lot_near(&w, Vec2::new(x, 20.0), lu);
            w.build_on(lot);
            let id = w.lots[lot].building.unwrap();
            w.finish_construction(id);
            id
        })
        .collect();
    for &b in &ids[..2] {
        let b = &mut w.buildings[b];
        b.tier = Tier::Low;
        b.floors = 4;
        b.recompute_capacity();
        b.update_rent(0.2);
        assert!(b.homes >= 8 && b.households.is_empty(), "{} homes", b.homes);
    }
    (w, ids[0], ids[1], ids[2])
}

/// `n` households with rooms in `bid` (nobody at home yet: only the rent
/// roll counts here).
fn let_to(w: &mut World, bid: BuildingId, n: usize) {
    let hid = w.households.insert(crate::citizens::Household { home: Some(bid), money: 100.0, ..Default::default() });
    w.buildings[bid].households = vec![hid; n];
}

fn days(w: &mut World, bid: BuildingId, n: u32) {
    for _ in 0..n {
        let b = &w.buildings[bid];
        let full = b.homes > 0 && b.free_homes() == 0;
        w.wear_and_repair(bid, full);
    }
}

/// The poor live in shabby houses, not in ruins: a full cheap block on poor
/// land wears down to what its rents carry and stays there, one already
/// derelict (as every cheap block of an older save) is mended to the same,
/// and only one that nobody lives in goes to ruin.
#[test]
fn a_home_people_live_in_is_never_left_to_fall_down() {
    let (mut w, home, empty, _) = street();
    let homes = w.buildings[home].homes as usize;
    let_to(&mut w, home, homes);
    let kept = w.kept_at(home).expect("let");
    assert!((0.35..0.65).contains(&kept), "shabby, not derelict: {kept}");
    w.buildings[home].condition = 1.0;
    w.buildings[empty].condition = 1.0;
    days(&mut w, home, 200);
    assert!((w.buildings[home].condition - kept).abs() < 1e-4 && !w.buildings[home].is_derelict(), "{}", w.buildings[home].condition);
    // A wreck with people in it: out of the ruins in ten days, mended to the
    // same and no further.
    w.buildings[home].condition = 0.05;
    days(&mut w, home, 10);
    assert!(!w.buildings[home].is_derelict(), "{}", w.buildings[home].condition);
    days(&mut w, home, 20);
    assert!((w.buildings[home].condition - kept).abs() < 1e-4, "{}", w.buildings[home].condition);
    // Nobody pays for the empty one.
    assert_eq!(w.kept_at(empty), None);
    let gone = (0.7 / wear_a_day(Tier::Low)).ceil() as u32;
    days(&mut w, empty, gone + 1);
    assert!(w.buildings[empty].is_derelict(), "{} after {gone} days", w.buildings[empty].condition);
    days(&mut w, empty, 100);
    assert!((w.buildings[empty].condition - 0.05).abs() < 1e-6, "no worse than a ruin");
    // Tenants bring it back.
    let_to(&mut w, empty, homes);
    days(&mut w, empty, 30);
    assert!(!w.buildings[empty].is_derelict());
}

/// More rent, more upkeep: a fuller house, dearer land and a better class
/// each keep a home in better shape; so does a heritage grant.
#[test]
fn the_rents_say_how_well_a_home_is_kept() {
    let (mut w, home, _, _) = street();
    let homes = w.buildings[home].homes as usize;
    let mut last = 0.0;
    for n in [1, homes / 2, homes] {
        let_to(&mut w, home, n);
        let k = w.kept_at(home).unwrap();
        assert!(k > last, "{n} of {homes} let: {k} after {last}");
        last = k;
    }
    // A block with one tenant left cannot be held.
    let_to(&mut w, home, 1);
    assert!(w.kept_at(home).unwrap() < 0.3);
    let_to(&mut w, home, homes);
    for (tier, at_least) in [(Tier::Low, 0.35), (Tier::Mid, 0.55), (Tier::High, 0.7)] {
        w.buildings[home].tier = tier;
        let mut last = 0.0;
        for lv in [0.1, 0.4, 0.7] {
            w.buildings[home].update_rent(lv);
            let k = w.kept_at(home).unwrap();
            assert!(k > last && k <= 1.0 && k >= at_least, "{tier:?} on land worth {lv}: {k} after {last}");
            last = k;
        }
    }
    // Its owner lives there: no rent, kept all the same.
    w.buildings[home].plot.form = Some(crate::estate::Form::McMansion);
    w.buildings[home].tier = Tier::High;
    w.buildings[home].update_rent(0.4);
    assert_eq!(w.buildings[home].rent, 0.0);
    assert!(w.kept_at(home).unwrap() > 0.75);
}

/// Two landlords differ, one landlord is the same everywhere, and nobody is
/// so bad that a full block on poor land falls down.
#[test]
fn landlords_differ_but_a_full_block_stands() {
    let (mut w, home, other, _) = street();
    for b in [home, other] {
        let homes = w.buildings[b].homes as usize;
        let_to(&mut w, b, homes);
        w.buildings[b].update_rent(0.0);
    }
    let mut seen: Vec<f32> = Vec::new();
    for k in 0..40 {
        let o = w.new_owner(format!("Landlord {k}"), crate::estate::OwnerKind::Developer);
        w.buildings[home].plot.owner = Some(o);
        w.buildings[other].plot.owner = Some(o);
        let k = w.kept_at(home).unwrap();
        assert!((k - w.kept_at(other).unwrap()).abs() < 1e-6, "the same landlord, the same upkeep");
        assert!(k > 0.3, "on worthless land, full: {k}");
        seen.push(k);
    }
    let (lo, hi) = seen.iter().fold((1.0f32, 0.0f32), |(a, b), k| (a.min(*k), b.max(*k)));
    assert!(hi - lo > 0.04, "{lo} to {hi}");
}

/// One wreck next door is felt, a street of them is a bad street: the land
/// round forty derelict buildings loses no more than the channel's cap.
#[test]
fn wrecks_pull_the_land_down_only_so_far() {
    let loss = |n: usize| {
        let mut lv = crate::land_value::LandValue::new(400.0, 32.0);
        let mut b = LandValueBuilder::new(&lv);
        b.channel(Channel::Wrecks);
        for i in 0..n {
            b.splat(Vec2::new((i % 8) as f32 * 12.0 - 48.0, (i / 8) as f32 * 12.0 - 30.0), 100.0, -0.12);
        }
        b.finish(0.4, &mut lv);
        0.4 - lv.raw_at(Vec2::ZERO)
    };
    let (one, three, forty) = (loss(1), loss(3), loss(40));
    assert!((0.03..0.12).contains(&one), "{one}");
    assert!(three > one * 1.8 && forty > three, "{one} {three} {forty}");
    assert!(forty <= Channel::Wrecks.cap().unwrap().0 + 1e-4, "{forty}");
}

/// A parking lot on residential land has no homes and no rents: its business
/// repairs it. It counted as homes nobody lived in and went to ruin, staffed
/// and with money in the bank.
#[test]
fn a_parking_lot_among_homes_is_kept_by_its_business() {
    let (mut w, lot, _, _) = street();
    let hand = w.citizens.insert(crate::citizens::Citizen::newcomer("Hand".into(), 900, 30, None, None, Vec2::ZERO, 0));
    let b = &mut w.buildings[lot];
    b.homes = 0;
    b.jobs = 2;
    b.put_business(Some(Business::new(BusinessKind::Parking, 2)));
    b.business_mut().unwrap().money = 10.0;
    b.workers = vec![hand];
    b.condition = 0.34;
    let note = |w: &World| w.upkeep_note(lot).unwrap();
    assert_eq!(note(&w), "its business does not have the $40 for repairs");
    days(&mut w, lot, 1);
    assert!(w.buildings[lot].condition < 0.34, "no money, no repairs");
    w.buildings[lot].business_mut().unwrap().money = 1_000.0;
    assert_eq!(note(&w), "its business pays $40 for repairs tonight");
    days(&mut w, lot, 1);
    assert!(w.buildings[lot].condition >= 0.8, "{}", w.buildings[lot].condition);
    assert_eq!(note(&w), "its business repairs it when it falls to 35%");
    w.buildings[lot].workers.clear();
    assert_eq!(note(&w), "nobody works here, so nobody pays for repairs");
}

/// A works has no customers to lose, but its staff and its machines need a
/// roof: with money in the bank it repairs its premises, and pays for it.
#[test]
fn a_works_with_money_repairs_its_premises() {
    let (mut w, _, _, works) = street();
    let jobs = w.buildings[works].jobs;
    w.buildings[works].put_business(Some(Business::new(BusinessKind::Fab, jobs)));
    let kind = w.buildings[works].business().unwrap().kind;
    assert!(kind.customers_per_job().is_none());
    w.buildings[works].condition = 0.3;
    w.buildings[works].business_mut().unwrap().money = 5_000.0;
    // Nobody works there: nobody looks after it.
    w.buildings[works].workers.clear();
    w.keep_up_premises(works);
    assert_eq!(w.buildings[works].condition, 0.3);
    let hand = w.citizens.insert(crate::citizens::Citizen::newcomer("Hand".into(), 900, 30, None, None, Vec2::ZERO, 0));
    w.buildings[works].workers = vec![hand];
    w.keep_up_premises(works);
    let b = &w.buildings[works];
    assert!(b.condition >= 0.8, "{}", b.condition);
    assert!((b.business().unwrap().money - (5_000.0 - 20.0 * jobs as f32)).abs() < 0.01, "paid for it: {}", b.business().unwrap().money);
    assert_eq!(w.economy.market.food.today.shops_repaired, 0, "not a shop");
}
